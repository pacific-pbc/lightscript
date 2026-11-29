//! Formatter tests: each tests/fmt/<name>.in.lsc formats to
//! <name>.out.lsc; every .out.lsc is already formatted; and every program
//! in tests/programs/ keeps its IR through `lsc fmt` and is idempotent.
//! The check that formatting keeps each fixture's comments lexed them with
//! the Rust lsc's library and went with its sources when it was deleted.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::path::{Path, PathBuf};
use std::process::Command;

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

fn files(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(suffix))
        .collect();
    out.sort();
    assert!(!out.is_empty(), "no {suffix} files in {}", dir.display());
    out
}

fn fmt(path: &Path) -> String {
    let out = lsc().arg("fmt").arg(path).output().unwrap();
    assert!(
        out.status.success(),
        "{}: lsc fmt failed:\n{}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// Formats `path` in place with `lsc fmt --write`, which compares the
/// program's IR before and after with every source place the same, and
/// refuses a change: an error's trace (L3.3) and `callerLocation()`
/// (S1-27) name lines, which formatting moves. The error when it refuses.
fn write(path: &Path) -> Result<(), String> {
    let out = lsc().args(["fmt", "--write"]).arg(path).output().unwrap();
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

/// Runs `check` over `items` on a worker pool sized to the box (capped at
/// 16, and at the jobs the host reserved for the run, each case holding
/// one of the run's slots while it runs: tests/support/pick_jobs.rs), and
/// returns every failure message, in the same order `items` is in, so the
/// output is deterministic when `items` is pre-sorted by path.
fn run_in_parallel<T, F>(items: &[T], check: F) -> Vec<String>
where
    T: Sync,
    F: Fn(&T) -> Vec<String> + Sync,
{
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(pick_jobs::reserved_jobs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, Vec<String>)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let messages = {
                        let _slot = pick_jobs::run_slot();
                        check(item)
                    };
                    checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if !messages.is_empty() {
                        results.lock().unwrap().push((index, messages));
                    }
                }
            });
        }
    });
    // Every file on the list is checked exactly once. The list is the one the
    // serial loop read; a file the listing filter skips is not on it.
    assert_eq!(checked.into_inner(), items.len(), "not every corpus file was checked");
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().flat_map(|(_, messages)| messages).collect()
}

#[test]
fn inputs_format_to_expected_outputs() {
    let inputs = files(&dir("fmt"), ".in.lsc");
    let failures = run_in_parallel(&inputs, |input| {
        let mut failures = Vec::new();
        let expected_path = PathBuf::from(input.to_string_lossy().replace(".in.lsc", ".out.lsc"));
        let expected = std::fs::read_to_string(&expected_path).unwrap();
        let actual = fmt(input);
        if actual != expected {
            failures.push(format!("{}:\n--- expected\n{expected}--- actual\n{actual}", input.display()));
        }
        failures
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn outputs_are_already_formatted() {
    let outputs = files(&dir("fmt"), ".out.lsc");
    let failures = run_in_parallel(&outputs, |output| {
        let mut failures = Vec::new();
        let check = lsc().arg("fmt").arg("--check").arg(output).output().unwrap();
        if !check.status.success() {
            failures.push(format!("{}: `lsc fmt --check` failed", output.display()));
        }
        failures
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn tuples_keep_commas_when_they_span_lines() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-tuples-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let source =
        "type Pair = (str, int)\nfn pair() -> Pair:\n  (\n    \"first\", // a tuple part\n    1,\n  )\n";
    let file = tmp.join("tuples.lsc");
    std::fs::write(&file, source).unwrap();
    let formatted = fmt(&file);
    assert!(formatted.contains("\"first\",  // a tuple part\n"), "{formatted}");
    assert!(formatted.contains("    1,\n"), "{formatted}");
    std::fs::write(&file, &formatted).unwrap();
    assert_eq!(fmt(&file), formatted);
}

/// `lsc fmt --write` of a file whose formatting moves a closure's tuple
/// parameter, `((n, s)) =>`, to another line writes it: the parameter's
/// hidden name holds its place, as a `for`'s does, and the tree check
/// pairs the moved name with the old one, one to one (fmt_write.lsc,
/// `Pairing.sameName`). It refused a Bazel CI file (bazel/ci.lsc) as a changed
/// tree when a type-argument list above such a closure was joined
/// (a language-lead request).
#[test]
fn write_keeps_a_moved_closure_tuple_parameter() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fmt-moved-tuple").join("one");
    std::fs::create_dir_all(&tmp).unwrap();
    let input = dir("fmt").join("type-arguments-trailing-comma.in.lsc");
    let copy = tmp.join("moved.lsc");
    std::fs::copy(&input, &copy).unwrap();
    write(&copy).unwrap();
    let expected = std::fs::read_to_string(dir("fmt").join("type-arguments-trailing-comma.out.lsc")).unwrap();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), expected);
}

#[test]
fn programs_keep_their_ir_and_format_idempotently() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fmt");
    std::fs::create_dir_all(&tmp).unwrap();
    let programs = files(&dir("programs"), ".lsc");
    let failures = run_in_parallel(&programs, |program| {
        let mut failures = Vec::new();
        let once = fmt(program);
        // Each program's filename is unique, so its formatted copy never
        // collides with another program's running concurrently.
        let formatted = tmp.join(program.file_name().unwrap());
        std::fs::write(&formatted, &once).unwrap();
        if fmt(&formatted) != once {
            failures.push(format!("{}: formatting is not idempotent", program.display()));
        }
        // A copy alone in its own directory, so `lsc fmt --write` reads it
        // as a program of one file.
        let own = tmp.join("write").join(program.file_stem().unwrap());
        std::fs::create_dir_all(&own).unwrap();
        let copy = own.join(program.file_name().unwrap());
        std::fs::copy(program, &copy).unwrap();
        match write(&copy) {
            Ok(()) if std::fs::read_to_string(&copy).unwrap() != once => {
                failures.push(format!("{}: `lsc fmt --write` wrote other text", program.display()));
            }
            Ok(()) => {}
            Err(error) => failures.push(format!("{}: formatting changed the IR: {error}", program.display())),
        }
        failures
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// S1-27: each call of a function that calls `callerLocation()` passes its
/// own `file:line`, so moving a call's line changes the program's text.
/// `lsc fmt --write` compares the file's syntax tree, positions aside, and
/// `lsc fix --fmt` the program's IR with every such location the same, so
/// they rewrite a test that uses lsc/testing's checks, and a file whose own
/// helper reports its caller, when formatting moves their lines. A plain `lsc fix`
/// formats nothing, so it leaves both as they were.
#[test]
fn fmt_and_fix_rewrite_programs_whose_located_calls_move() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-located-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let cases = [
        (
            "checks",
            "import lsc/testing\n\n\n\nfn main() -> null | testing.Failure:\n  testing.expectEqual(\n    2 + 2, 4)!\n\n\n  testing.expect(true, \"holds\")!\n  null\n",
            "import lsc/testing\n\nfn main() -> null | testing.Failure:\n  testing.expectEqual(2 + 2, 4)!\n\n  testing.expect(true, \"holds\")!\n  null\n",
        ),
        (
            "helper",
            "fn here() -> str:\n  callerLocation()\n\n\n\nfn main[log]():\n  _ <= log.out(\n    here())\n",
            "fn here() -> str:\n  callerLocation()\n\nfn main[log]():\n  _ <= log.out(here())\n",
        ),
    ];
    for (name, source, formatted) in cases {
        let file = tmp.join(format!("test_{name}_plain_fix.lsc"));
        std::fs::write(&file, source).unwrap();
        let out = lsc().arg("fix").arg(&file).output().unwrap();
        assert!(out.status.success(), "{name}: lsc fix: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), source, "{name}: lsc fix");
        for command in [&["fmt", "--write"][..], &["fix", "--fmt"][..]] {
            let file = tmp.join(format!("test_{name}_{}.lsc", command[0]));
            std::fs::write(&file, source).unwrap();
            let out = lsc().args(command).arg(&file).output().unwrap();
            assert!(
                out.status.success(),
                "{name}: lsc {}: {}",
                command.join(" "),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(),
                formatted,
                "{name}: lsc {}",
                command.join(" ")
            );
        }
    }
}
