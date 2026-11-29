//! The pure LightScript migrations package, lsc/migrate (lib/migrate),
//! natively and on node, plain and under tests/golden_node.rs's
//! poisoned prelude: its own test program, and a script that imports the
//! embedded `lsc/migrate` with no manifest, including what `main` prints
//! when it returns a plan's error.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-migrate")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of lib/migrate, its dependency pointed at the library, and locked
/// there, as tests/l8_flags.rs does.
fn test_package() -> PathBuf {
    let directory = scratch("cases");
    let library = root().join("lib/migrate");
    let manifest = include_str!("../lib/migrate/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/migrate/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs `program` (a source or `.`) in `directory` natively as a prod
/// build, then builds it for node and runs it plain and poisoned. Every run
/// gives the same exit status, standard output and standard error as
/// native's. Returns native's output.
fn same_on_native_and_node(directory: &Path, program: &str) -> Output {
    let native = invoke(directory, &["run", program]);
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--target", "node", "--main", program, "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = Command::new("node").arg(&script).current_dir(directory).output().unwrap();
        assert_eq!(node.status.code(), native.status.code(), "{}: exit status", script.display());
        assert_eq!(
            String::from_utf8_lossy(&node.stdout),
            String::from_utf8_lossy(&native.stdout),
            "{}: standard output",
            script.display()
        );
        assert_eq!(
            String::from_utf8_lossy(&node.stderr),
            String::from_utf8_lossy(&native.stderr),
            "{}: standard error",
            script.display()
        );
    }
    native
}

/// `lib/migrate/tests/main.lsc`: plans and every error `plan` gives, runs
/// on a `Memory` record, on a database-shaped one and on settings that keep
/// a `Memory` beside them, a step whose body or mark fails and the run after
/// its fix, a step another copy of the app made first (left out of the
/// report and of a failed run's `made`), ids with Unicode whitespace or
/// control characters, padding by characters, and a record that cannot be
/// read. It prints the reports it checks.
#[test]
fn migrate_cases_on_native_and_node() {
    let directory = test_package();
    assert_eq!(
        succeeded(same_on_native_and_node(&directory, ".")),
        "migrate: from the start, to 0002-tags: 2 of 2 steps
  0001-notes               notes table
  0002-tags                tags on notes
migrate: from 0002-tags, to 0002-tags: 0 of 2 steps
migrate: from 0002-tags, to 0003-pinned: 1 of 3 steps (check: nothing ran)
  0003-pinned              pinned notes
migrate: from 0001-notes, to 0003-pinned: 2 of 3 steps
  0002-tags                tags on notes
  0003-pinned              pinned notes
migrate: from the start, to 0003-pinned: 2 of 3 steps
  0001-notes               notes table
  0003-pinned              pinned notes
migrate cases passed: 40
"
    );
}

const SCRIPT: &str = r#"import lsc/migrate

fn steps() -> List<migrate.Step>:
  [
    migrate.Step(id: "0001-notes", summary: "notes table", body: "CREATE TABLE notes(body TEXT)")
    migrate.Step(id: "0002-tags", summary: "tags on notes", body: "ALTER TABLE notes ADD COLUMN tags TEXT")
  ]

fn main[log]() -> null | migrate.MigrateError:
  mut record = migrate.Memory(marks: [])
  _ <= log.out(migrate.run(mut record, steps(), "2026-11-05T10:00:00Z")!.text())
  _ <= log.out(migrate.run(mut record, steps(), "2026-11-05T11:00:00Z")!.text())
  renamed = [migrate.Step(id: "0001-note", summary: "notes table", body: "CREATE TABLE notes(body TEXT)")]
  third = migrate.run(mut record, renamed, "2026-11-05T12:00:00Z")!
  _ <= log.out(third.text())
  null
"#;

/// A prod script imports the embedded package with no manifest, runs its
/// steps twice, and returns the error of a run whose step was renamed:
/// `main` prints it with every field and exits 1, the same on both targets.
#[test]
fn a_script_imports_lsc_migrate_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    let output = same_on_native_and_node(&directory, "main.lsc");
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "migrate: from the start, to 0002-tags: 2 of 2 steps
  0001-notes               notes table
  0002-tags                tags on notes
migrate: from 0002-tags, to 0002-tags: 0 of 2 steps
"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in [
        "PlanError",
        "kind: unknown-done",
        "id: 0001-notes",
        "the record holds `0001-notes`, which no step has: a step that ran keeps its id and its place in the list; put it back",
    ] {
        assert!(stderr.contains(line), "expected {line:?} in\n{stderr}");
    }
}
