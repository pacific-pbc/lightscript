//! Each program in tests/help/ fails `lsc check` with its `// error:`
//! message and exactly its `// help:` lines, in order (`// help: none` for
//! no line); with `// whole: error`, the error line's message is exactly
//! its `// error:` text. Its `.fixed.lsc` twin applies a fix that the help names, and
//! must run and print its `// expect:` lines, so a help line never names code that does not
//! compile.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

/// The job scheduler's reservation's shares: `failures`' pool keeps to it.
#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

/// A fresh, empty folder for one run of a `.fixed.lsc` twin, named for the
/// twin and `target` (`native`, `node`), under this binary's scratch
/// folder. A twin's run starts there, never in the repository's folder:
/// `method-stream-read-text`'s `stdout: "pipe"` names a file, and run in
/// the repository's folder it left `pipe` beside the sources, where compiler_lsc2_check_jobs's
/// `kept_apart_errors_match_the_serial_loop_with_jobs`, which lists that
/// folder before and after, would see it.
fn run_folder(fixed: &Path, target: &str) -> PathBuf {
    let stem = fixed.file_name().unwrap().to_string_lossy().replace(".fixed.lsc", "");
    let dir = target_tmpdir().join("help-runs").join(format!("{target}-{stem}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether every "`lsc fix" mention in `help` is a past rename ("which
/// `lsc fix` renamed from", "`lsc fix` may have renamed"), which promises
/// no edit (compiler/lsc2/tool_output.lsc, `fixPromiseAt`).
fn only_past_renames(help: &str) -> bool {
    let mut rest = help;
    let mut any = false;
    while let Some(at) = rest.find("`lsc fix") {
        any = true;
        let after = &rest[at + 1..];
        let Some(tick) = after.find('`') else { return false };
        let tail = &after[tick + 1..];
        if !(tail.starts_with(" renamed") || tail.starts_with(" may have")) {
            return false;
        }
        rest = &rest[at + 1..];
    }
    any
}

fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}: ");
    source.lines().filter_map(|l| comments::directive(l, &key)).map(str::to_string).collect()
}

fn programs() -> Vec<PathBuf> {
    // Absolute: each fixed program runs from its own folder (`run_folder`),
    // so a relative path, as a CARGO_MANIFEST_DIR of "." gives under Bazel,
    // would no longer name the file.
    let dir = std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help")).unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
        .filter(|p| !p.to_string_lossy().ends_with(".fixed.lsc"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in {}", dir.display());
    files
}

/// The failure that `test` finds in each of `programs`, in their order. Each
/// program is one `lsc` process, so up to four threads run them: one at a
/// time, the fixed programs took 304 s on a build host. Under a
/// job scheduler's reservation each program holds one of the run's slots
/// (tests/support/pick_jobs.rs, `run_slot`).
fn failures(programs: &[PathBuf], test: impl Fn(&Path) -> Option<String> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let workers =
        std::thread::available_parallelism().map_or(1, |n| n.get()).min(4).min(pick_jobs::reserved_jobs());
    let mut found: Vec<(usize, String)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = programs.get(i) else { return found };
                        let _slot = pick_jobs::run_slot();
                        if let Some(failure) = test(path) {
                            found.push((i, failure));
                        }
                    }
                })
            })
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    found.sort();
    found.into_iter().map(|(_, failure)| failure).collect()
}

#[test]
fn errors_print_their_help_lines() {
    let mut failures = Vec::new();
    for path in programs() {
        let source = std::fs::read_to_string(&path).unwrap();
        let error = directive(&source, "error");
        assert_eq!(error.len(), 1, "{}: one `// error:` line", path.display());
        let mut help = directive(&source, "help");
        assert!(!help.is_empty(), "{}: at least one `// help:` line", path.display());
        // `// help: none` where a help line would be wrong, as for `x.to(uint8)`
        // on a value that may not fit: `uint8(x)` would not compile.
        if help == ["none"] {
            help.clear();
        }
        // `// whole: error` makes `// error:` the error line's whole message,
        // so nothing may follow it, as a repair the line must not name;
        // without it, `// error:` is a part of the line.
        let whole = directive(&source, "whole") == ["error"];
        let check = lsc().arg("check").arg("--dev").arg(&path).output().unwrap();
        let stderr = String::from_utf8_lossy(&check.stderr);
        let printed: Vec<&str> = stderr.lines().filter_map(|l| l.strip_prefix("  help: ")).collect();
        // What a writer reads names no compiler internal: not lsc2, not the
        // Rust lsc (the language lead; a release replay of
        // lsc-3b079823 found 42 failed builds whose stand-aside named lsc2).
        if let Some(word) = internal_name(&stderr) {
            failures.push(format!("{}: stderr names `{word}`:\n{stderr}", path.display()));
        }
        let found = if whole {
            let message = format!("error: {}", error[0]);
            stderr.lines().any(|l| l.ends_with(&message))
        } else {
            stderr.contains(&error[0])
        };
        // A failed check whose error `lsc fix` repairs, by a help line that
        // names it (compiler/lsc2/tool_output.lsc, `fixRepairsHelp`), says
        // so on its first line, and one that names it in no help line
        // doesn't.
        let names_fix = help.iter().any(|h| {
            h.contains("lsc fix")
                && !h.contains("lsc fix --")
                && !h.contains("lsc fix` leaves")
                && !h.contains("cannot choose")
                && !h.contains("then `lsc fix`")
                && !h.contains("only where")
                && !h.ends_with("`lsc fix` wraps an integer literal")
                && !only_past_renames(h)
        });
        let first_names_fix = stderr.lines().next().is_some_and(|l| l.starts_with("`lsc fix "));
        if names_fix != first_names_fix {
            failures.push(format!(
                "{}: its help {} `lsc fix`, but the first line of stderr {}:\n{stderr}",
                path.display(),
                if names_fix { "names" } else { "doesn't name" },
                if first_names_fix { "does" } else { "doesn't" }
            ));
        }
        if check.status.success() || !found || printed != help {
            failures.push(format!(
                "{}: expected error {:?} with help {help:#?}, got status {:?}, stderr:\n{stderr}",
                path.display(),
                error[0],
                check.status.code()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// How many tests share the runs of the fixed programs, so that nextest
/// runs them at once: as one test they took 499 s in our CI's main run of
/// 1379bffb on Nov 7 2026, the longest test of its runner's slice. Each
/// `each_fix_runs_shard_*` test below takes one shard; there are `SHARDS`
/// of them.
const SHARDS: usize = 4;

/// Every `SHARDS`th program from the `shard`th.
fn programs_of_shard(shard: usize) -> Vec<PathBuf> {
    programs().into_iter().skip(shard).step_by(SHARDS).collect()
}

/// Every `SHARDS`th program from the `shard`th has a `.fixed.lsc` twin,
/// which runs and prints exactly its `// expect:` lines.
fn each_fix_in_shard_runs(shard: usize) {
    let programs = programs_of_shard(shard);
    assert!(!programs.is_empty(), "shard {shard} of {SHARDS} holds no programs");
    let failures = failures(&programs, |path| {
        let fixed = path.with_extension("fixed.lsc");
        let Ok(source) = std::fs::read_to_string(&fixed) else {
            return Some(format!("{}: no {}", path.display(), fixed.display()));
        };
        let expected = directive(&source, "expect");
        let run = lsc()
            .arg("run")
            .arg("--dev")
            .arg(&fixed)
            .current_dir(run_folder(&fixed, "native"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        (!run.status.success() || lines != expected).then(|| {
            format!(
                "{}: expected {expected:?}, got status {:?}, stdout {lines:?}, stderr:\n{}",
                fixed.display(),
                run.status.code(),
                String::from_utf8_lossy(&run.stderr)
            )
        })
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

macro_rules! each_fix_runs_shards {
    ($($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that an `each_fix_runs_shard_*` test runs.
        const FIX_SHARDS: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                each_fix_in_shard_runs($shard);
            }
        )*
    };
}

each_fix_runs_shards!(
    each_fix_runs_shard_0: 0,
    each_fix_runs_shard_1: 1,
    each_fix_runs_shard_2: 2,
    each_fix_runs_shard_3: 3,
);

/// The `each_fix_runs_shard_*` tests take each program once: one test for
/// each shard of `0..SHARDS`, and those shards hold each program once.
#[test]
fn the_shards_take_each_program_once() {
    assert_eq!(FIX_SHARDS, (0..SHARDS).collect::<Vec<_>>());
    let mut taken: Vec<PathBuf> = FIX_SHARDS.iter().flat_map(|&shard| programs_of_shard(shard)).collect();
    taken.sort_unstable();
    assert_eq!(taken, programs());
}

fn node_available() -> bool {
    let found = Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// An integer type's name called as another language calls its reader or
/// writer of text, as `int.parseInt(s)` or `int.toString(n)`, has the same
/// help lines and `lsc doc` line for the node target as for native, and
/// its fix runs there too: `int.toString` once named `int.parse`, the
/// opposite way.
#[test]
fn an_integer_type_s_text_helpers_read_the_same_on_node() {
    let programs: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("int-name-"))
        .collect();
    assert_eq!(programs.len(), 4, "{programs:?}");
    let mut failures = Vec::new();
    for path in &programs {
        let native = lsc().arg("check").arg("--dev").arg(path).output().unwrap();
        let node = lsc().args(["check", "--dev", "--target", "node"]).arg(path).output().unwrap();
        if native.status.success() || node.stderr != native.stderr {
            failures.push(format!(
                "{}: native printed\n{}\nnode printed\n{}",
                path.display(),
                String::from_utf8_lossy(&native.stderr),
                String::from_utf8_lossy(&node.stderr)
            ));
        }
        if !node_available() {
            continue;
        }
        let fixed = path.with_extension("fixed.lsc");
        let expected = directive(&std::fs::read_to_string(&fixed).unwrap(), "expect");
        let run = lsc()
            .args(["run", "--dev", "--target", "node"])
            .arg(&fixed)
            .current_dir(run_folder(&fixed, "node"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        if !run.status.success() || stdout.lines().collect::<Vec<_>>() != expected {
            failures.push(format!(
                "{} on node: expected {expected:?}, got {:?}, stdout {stdout:?}, stderr:\n{}",
                fixed.display(),
                run.status.code(),
                String::from_utf8_lossy(&run.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// In a program of modules, the capability help names each caller up the
/// chain as messages write it, with its module (`core.act`), and leaves
/// out one that lists the capability (compiler/lsc2/typer_waits.lsc,
/// `callersLacking`).
#[test]
fn a_capability_chain_in_a_module_names_its_callers_with_their_module() {
    let dir = target_tmpdir().join("capability-chain-module");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("core")).unwrap();
    std::fs::write(dir.join("main.lsc"), "import core\n\nfn main[clock]():\n  core.tick()\n").unwrap();
    std::fs::write(
        dir.join("core/keep.lsc"),
        "pub fn tick():\n  act()\n\nfn act():\n  resume()\n\nfn resume():\n  how()\n\nfn how[clock]():\n  _ = clock.nowMs()\n\nfn other[clock]():\n  resume()\n",
    )
    .unwrap();
    let check = lsc().current_dir(&dir).args(["check", "."]).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "and in each caller up the chain that lacks it: `core.act`, `core.tick` (found by direct calls"
        ),
        "{stderr}"
    );
}

/// An imported module whose only plain quote is inside an f-string's
/// `${...}`: its help shows the module's whole line, as the root file's
/// does, not the expression alone (compiler/lsc2/link.lsc,
/// `moduleFileError`, which parses the file alone with `syntax`;
/// sources.lsc, `quoteLinesWhole`).
#[test]
fn an_imported_module_s_quote_in_an_interpolation_shows_its_whole_line() {
    let dir = target_tmpdir().join("quote-in-module-interpolation");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("core")).unwrap();
    std::fs::write(dir.join("main.lsc"), "import core\n\nfn main():\n  print(core.pad(7))\n").unwrap();
    std::fs::write(
        dir.join("core/core.lsc"),
        "pub fn pad(n: int) -> str:\n  f'${n.text(width: 2, fill: '0')}'\n",
    )
    .unwrap();
    let check = lsc().current_dir(&dir).args(["check", "--dev", "main.lsc"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(stderr.contains("a plain `'...'` is reserved"), "{stderr}");
    assert!(
        stderr.contains("line 2, if the value is a one-character `str` (as `s.chars()` gives): `f'${n.text(width: 2, fill: \"0\")}'`"),
        "{stderr}"
    );
}

/// In a test build, the folder's own `fn main` is linked as `main$program`
/// (compiler/lsc2/test_blocks.lsc, `programMain`). It is still a written
/// declaration, so the capability help names it, as `main`, while a test
/// block's body (`test$N`) is generated and left out.
#[test]
fn a_capability_chain_in_a_test_build_names_the_folder_main() {
    let dir = target_tmpdir().join("capability-chain-tests");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "fn inner[clock]() -> int:\n  clock.nowMs()\n\nfn middle() -> int:\n  inner()\n\nfn main():\n  print(middle() > 0)\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.test.lsc"), "describe \"middle\":\n  it \"runs\":\n    _ = middle()\n")
        .unwrap();
    let check = lsc().current_dir(&dir).args(["check", "--dev", ".", "--tests"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(
        stderr.contains("and in each caller up the chain that lacks it: `main` (found by direct calls"),
        "{stderr}"
    );
}

/// Where a dependency's own `lsc/` folder turns lsc's carried packages off
/// and the root has no `lsc/` of its own, an import from the root does not
/// resolve in that folder, so `import lsc/strings` still gets the
/// no-package help even though the dependency's `lsc/` holds a `strings`
/// (compiler/lsc2/modules.lsc, `importHelped`, scope "unresolved"). A name with no such help gets none.
#[test]
fn an_import_the_dependency_lsc_folder_cannot_serve_gets_the_no_package_help() {
    let dir = target_tmpdir().join("import-unresolved-dependency");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::create_dir_all(dir.join("dep/lsc/strings")).unwrap();
    std::fs::write(dir.join("dep/lsc/strings/a.lsc"), "pub fn up(s: str) -> str:\n  s\n").unwrap();
    std::fs::write(dir.join("dep/x.lsc"), "pub fn f() -> int:\n  1\n").unwrap();
    let cases = [
        (
            "lsc/strings",
            Some(
                "  help: there is no `strings` package: text, Bytes, List, Map and Set methods are built in, as `s.split(\",\")` and `xs.sorted()`, with no import (`lsc doc strings`, `lsc doc lists`)",
            ),
        ),
        ("lsc/mine", None),
    ];
    for (path, help) in cases {
        std::fs::write(dir.join("app/main.lsc"), format!("import {path}\n\nfn main():\n  print(1)\n"))
            .unwrap();
        let check = lsc()
            .current_dir(&dir)
            .args(["check", "--dev", "--dep", "d=dep", "app/main.lsc"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&check.stderr);
        assert!(!check.status.success(), "{path}: {stderr}");
        assert!(stderr.contains(&format!("`import {path}` names no module")), "{path}: {stderr}");
        match help {
            Some(line) => assert!(stderr.lines().any(|l| l == line), "{path}: {stderr}"),
            None => assert!(!stderr.contains("there is no `"), "{path}: {stderr}"),
        }
    }
}

/// A name set in a block, in a function of a folder's later file: the
/// scope help gives that file's own line numbers, not the joined text's
/// (compiler/lsc2/typer_calls.lsc, `outOfScopeHelp`, through
/// `declarationPlace`).
#[test]
fn a_name_set_in_a_block_of_a_later_file_gets_that_files_lines() {
    let dir = target_tmpdir().join("out-of-scope-later-file");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "fn main():\n  print(1)\n  print(2)\n  print(3)\n  print(4)\n  print(last([5]))\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pick.lsc"),
        "fn last(xs: List<int>) -> int:\n  for x in xs:\n    seen = x\n    print(seen)\n  seen\n",
    )
    .unwrap();
    let check = lsc().current_dir(&dir).args(["check", "--dev", "."]).output().unwrap();
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(
        stderr.lines().any(|l| l
            == "  help: `seen` is set at line 3, inside the `for` at line 2, and a name set in a block ends with it: declare it before the `for`, as `let seen = ...`, and set it inside with `now seen = ...`"),
        "{stderr}"
    );
}

/// One case of `one_file_of_a_folder_is_told_to_check_the_folder`: its
/// name, its files (name and text), the file checked alone, the help line
/// it must print, and the command that line names.
type AloneCase = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// `lsc check` of one file of a folder, whose missing name is declared in a
/// source beside it, prints a help line naming that source and the folder
/// to check (compiler/lsc2/driver.lsc, `withAloneHelp`), and the command it
/// names passes: a struct literal's `...` of a struct in `main.lsc`, from
/// a test file, the tooling sweep's costliest case (Nov 15); and a
/// library's file, with no `main` anywhere, whose folder takes `--lib`.
#[test]
fn one_file_of_a_folder_is_told_to_check_the_folder() {
    let root = target_tmpdir().join("check-alone-help");
    let _ = std::fs::remove_dir_all(&root);
    let cases: [AloneCase; 2] = [
        (
            "program",
            &[
                ("main.lsc", "struct Opts:\n  a: int\n  b: int\n\nfn main():\n  pass\n"),
                ("main.test.lsc", "fn bumped(o: Opts) -> Opts:\n  Opts(...o, b: 3)\n"),
            ],
            "main.test.lsc",
            "  help: `Opts` is declared in `main.lsc`, which this check left out: naming one source does not bring the sources beside it. Check the folder, with the flags you gave: `lsc check . --tests`",
            &["check", ".", "--tests"],
        ),
        (
            "library",
            &[
                ("opts.lsc", "pub struct Opts:\n  a: int\n"),
                ("make.lsc", "pub fn made() -> Opts:\n  Opts(a: 1)\n"),
            ],
            "make.lsc",
            "  help: `Opts` is declared in `opts.lsc`, which this check left out: naming one source does not bring the sources beside it. Check the folder, with the flags you gave: `lsc check --lib .`",
            &["check", "--lib", "."],
        ),
    ];
    for (name, files, checked, help, fixed) in cases {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in files {
            std::fs::write(dir.join(file), text).unwrap();
        }
        let alone = lsc().current_dir(&dir).args(["check", checked]).output().unwrap();
        let stderr = String::from_utf8_lossy(&alone.stderr);
        assert!(!alone.status.success(), "{name}: {stderr}");
        assert!(stderr.lines().any(|l| l == help), "{name}: {stderr}");
        let folder = lsc().current_dir(&dir).args(fixed).output().unwrap();
        assert!(folder.status.success(), "{name}: {}", String::from_utf8_lossy(&folder.stderr));
    }
}

/// Each program here whose expected help names `lsc fix` checks clean once
/// `lsc fix` has run on it, so a help line that sends an agent to `lsc fix`
/// is true: the fix makes an edit that compiles. A new error whose help
/// names `lsc fix`, but which lsc2's `fix` reads as one it can't repair
/// (compiler/lsc2/fix_repairs.lsc, `fxUnrepaired`), fails here by name
/// rather than standing aside quietly, as the held-capability and wait
/// lines did on Nov 21 (the language lead). Its result need not
/// be the `.fixed.lsc` twin's text. `meant_to_stay` names the programs
/// whose help names `lsc fix` but which `lsc fix` alone can't make check
/// clean: those whose help says it leaves a choice to you, and those with
/// an error `lsc fix` can't yet reach. Each must still fail after `lsc
/// fix`, so an entry that is no longer needed fails here by name.
#[test]
fn programs_whose_help_names_lsc_fix_check_clean_after_it() {
    // (program, why `lsc fix` leaves its error)
    let meant_to_stay: &[(&str, &str)] = &[
        (
            "optional-capability-call.lsc",
            "an optional capability needs a check or an optional list item, a choice its help says `lsc fix` leaves to you",
        ),
        (
            "keyword-in-expression.lsc",
            "its `service` is read but never declared, so the rename leaves the new name unknown; a program that declares it too gets it renamed everywhere in its function",
        ),
        (
            "import-capability-alias.lsc",
            "`import stdio as io` binds a name the program's uses read, so its help says `lsc fix` leaves the import",
        ),
        (
            "import-capability-lsc-path.lsc",
            "`import lsc/stdio/x` binds a name the program's uses read, so its help says `lsc fix` leaves the import",
        ),
        (
            "bubble-in-generator.lsc",
            "`lsc fix` gives the helper its error (main-signature, case 4), and its caller then holds the error in the value it uses, which is an error of its own for the next round to name",
        ),
        (
            "bubble-helper-module-type.lsc",
            "`lsc fix` gives the helper the module's error (main-signature, case 5), and its caller then holds the error in the value it prints, which is an error of its own for the next round to name",
        ),
        (
            "bubble-in-helper.lsc",
            "`lsc fix` gives the helper its error (main-signature, case 4), and its caller then holds the error in the value it uses, which is an error of its own for the next round to name",
        ),
        (
            "bubble-pub-helper.lsc",
            "`lsc fix` gives the `pub fn` helper its error (main-signature, case 4), and its caller then holds the error in the value it uses, which is an error of its own for the next round to name",
        ),
        (
            "bubble-two-errors.lsc",
            "`lsc fix` gives the helper its error (main-signature, case 4), and its caller then holds the error in the value it uses, which is an error of its own for the next round to name",
        ),
        (
            "foreign-string-index-code-loop-left.lsc",
            "its help says `lsc fix` leaves this loop, whose last line steps `i` by two, so its code point read keeps its error",
        ),
        (
            "block-chain-wait.lsc",
            "its `.join` needless wait is on a block call's result, which fxNoWait does not walk back to (wait-error survey)",
        ),
    ];
    let named: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(p).unwrap();
            let names_fix = directive(&text, "help").iter().any(|h| h.contains("lsc fix"));
            names_fix && !meant_to_stay.iter().any(|(n, _)| *n == name)
        })
        .collect();
    assert!(named.len() >= 40, "only {} programs here name `lsc fix` in their help", named.len());
    let mut found = Vec::new();
    for (name, why) in meant_to_stay {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help").join(name);
        assert!(path.exists(), "{name} is named as meant to stay but is not in tests/help");
        if fix_left_error(&path).is_none() {
            found.push(format!(
                "{name} now checks clean after `lsc fix`: drop it from meant_to_stay (it was there because {why})"
            ));
        }
    }
    found.extend(failures(&named, |path| {
        fix_left_error(path).map(|(fixed, checked, text)| {
            format!(
                "{}: its help names `lsc fix`, but after `lsc fix` ({}: {}), `lsc check --dev` still fails:\n{}{}\nthe text lsc fix left:\n{text}",
                path.display(),
                fixed.status,
                String::from_utf8_lossy(&fixed.stderr).trim(),
                String::from_utf8_lossy(&checked.stderr),
                String::from_utf8_lossy(&checked.stdout)
            )
        })
    }));
    assert!(found.is_empty(), "{}", found.join("\n\n"));
}

/// Runs `lsc fix` and then `lsc check --dev` on a copy of `path`: `None`
/// where the check passes, else the two outputs and the text `lsc fix` left.
fn fix_left_error(path: &Path) -> Option<(Output, Output, String)> {
    let dir = std::env::temp_dir().join(format!(
        "lsc-fix-named-{}-{}",
        std::process::id(),
        path.file_stem().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("program.lsc");
    std::fs::copy(path, &copy).unwrap();
    // A help line that names `lsc fix --saturate` is that flag's edit
    // (fix_saturate.lsc, `fxSaturateHelped`).
    let source = std::fs::read_to_string(path).unwrap();
    let saturate = directive(&source, "help").iter().any(|h| h.contains("lsc fix --saturate"));
    let mut fix = lsc();
    fix.arg("fix");
    if saturate {
        fix.arg("--saturate");
    }
    let fixed = fix.arg(&copy).output().unwrap();
    let checked = lsc().args(["check", "--dev"]).arg(&copy).output().unwrap();
    let text = std::fs::read_to_string(&copy).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    if checked.status.success() { None } else { Some((fixed, checked, text)) }
}

/// Each missing-wait and needless-wait program here (`wait-*` and
/// `friction-wait-*`) checks clean once `lsc fix` has run on it: each is
/// an error that `lsc fix` repairs, so the fix must make an edit that
/// compiles. Its result need not be the `.fixed.lsc` twin's text: `lsc fix`
/// may write `if f().await is T:` where the twin binds a name first
/// (Nov 21 survey of the wait errors).
#[test]
fn wait_programs_check_clean_after_lsc_fix() {
    let waits: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            name.starts_with("wait-") || name.starts_with("friction-wait-")
        })
        .collect();
    assert!(waits.len() >= 24, "only {} wait programs in tests/help", waits.len());
    let found = failures(&waits, |path| {
        let dir = std::env::temp_dir().join(format!(
            "lsc-fix-wait-{}-{}",
            std::process::id(),
            path.file_stem().unwrap().to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("program.lsc");
        std::fs::copy(path, &copy).unwrap();
        let fixed = lsc().arg("fix").arg(&copy).output().unwrap();
        let checked = lsc().args(["check", "--dev"]).arg(&copy).output().unwrap();
        let text = std::fs::read_to_string(&copy).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        if checked.status.success() {
            return None;
        }
        Some(format!(
            "{}: after `lsc fix` ({}: {}), `lsc check --dev` still fails:\n{}{}\nthe text lsc fix left:\n{text}",
            path.display(),
            fixed.status,
            String::from_utf8_lossy(&fixed.stderr).trim(),
            String::from_utf8_lossy(&checked.stderr),
            String::from_utf8_lossy(&checked.stdout)
        ))
    });
    assert!(found.is_empty(), "{}", found.join("\n\n"));
}

/// A help line that says `lsc fix <file>` adds the wait is true: for each
/// program in tests/help and tests/errors whose check says it, once `lsc
/// fix` has run on it, no error left says it (compiler/lsc2/typer_waits.lsc,
/// `fixAddsWait`). It reads what `lsc check` prints, not the `// help:`
/// lines, so a program that gains the line where `lsc fix` writes nothing
/// fails it too. Only a wait error can carry the line (`missingWait` adds
/// it after `missesWait`, which reads " waits for "), so it checks only the
/// programs with an error line that says " waits for " or a help line that
/// is the fix line. That is exact for tests/help, whose help lines must
/// list every help line the check prints, and for tests/errors a sweep of
/// all tests/help and tests/errors programs found 27
/// that say the line, all among the 37 in the two folders with such an
/// error line.
#[test]
fn the_lsc_fix_wait_line_is_kept() {
    let says = |text: &str| text.contains("`lsc fix <file>` adds the wait");
    let errors = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/errors");
    let mut all = programs();
    for entry in std::fs::read_dir(&errors).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "lsc") && !p.to_string_lossy().ends_with(".fixed.lsc") {
            all.push(p);
        }
    }
    all.retain(|p| {
        let source = std::fs::read_to_string(p).unwrap_or_default();
        directive(&source, "error").iter().any(|e| e.contains(" waits for "))
            || directive(&source, "help").iter().any(|h| says(h))
    });
    all.sort();
    let saying = AtomicUsize::new(0);
    let found = failures(&all, |path| {
        let before = lsc().args(["check", "--dev"]).arg(path).output().unwrap();
        if !says(&String::from_utf8_lossy(&before.stderr)) {
            return None;
        }
        saying.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lsc-fix-wait-line-{}-{}",
            std::process::id(),
            path.file_stem().unwrap().to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("program.lsc");
        std::fs::copy(path, &copy).unwrap();
        let _ = lsc().arg("fix").arg(&copy).output().unwrap();
        let checked = lsc().args(["check", "--dev"]).arg(&copy).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let left = String::from_utf8_lossy(&checked.stderr).into_owned();
        says(&left).then(|| {
            format!("{}: after `lsc fix`, an error still says it adds the wait:\n{left}", path.display())
        })
    });
    assert!(found.is_empty(), "{}", found.join("\n\n"));
    assert!(
        saying.load(Ordering::Relaxed) >= 20,
        "only {} programs say the line",
        saying.load(Ordering::Relaxed)
    );
}

/// `lsc fix` reads "`fs` in `fs.IoError` is a capability, not a module" as
/// the link error it can't repair, and leaves the file as it was; main's
/// "is not an imported module" of a package lsc carries it now repairs
/// with the import (`missing-import`, compiler/lsc2/fix_missing_import.lsc).
#[test]
fn lsc_fix_leaves_a_capability_qualifier_and_imports_a_carried_package() {
    let run = |name: &str| {
        let dir = std::env::temp_dir().join(format!("lsc-fix-qualifier-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let source =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help").join(name))
                .unwrap();
        std::fs::write(dir.join("main.lsc"), &source).unwrap();
        let fixed = lsc().arg("fix").arg("main.lsc").current_dir(&dir).output().unwrap();
        let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        (source, after, fixed)
    };
    let (source, after, fixed) = run("not-imported-capability-type.lsc");
    assert_eq!(after, source, "`lsc fix` changed the file:\n{}", String::from_utf8_lossy(&fixed.stderr));
    assert!(!fixed.status.success(), "{}", String::from_utf8_lossy(&fixed.stderr));
    let (_, after, fixed) = run("not-imported-testing.lsc");
    assert!(fixed.status.success(), "{}", String::from_utf8_lossy(&fixed.stderr));
    assert!(after.contains("import lsc/testing\n\nfn main() -> null | testing.Failure:"), "{after}");
}

/// The first compiler-internal name in `text`, if any: `lsc2` as a word
/// (not inside a path such as compiler/lsc2/), or "Rust lsc".
fn internal_name(text: &str) -> Option<&'static str> {
    if text.contains("Rust lsc") {
        return Some("Rust lsc");
    }
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find("lsc2") {
        let i = from + at;
        let before = if i == 0 { b' ' } else { bytes[i - 1] };
        let after = bytes.get(i + 4).copied().unwrap_or(b' ');
        if before != b'/'
            && after != b'/'
            && !before.is_ascii_alphanumeric()
            && !after.is_ascii_alphanumeric()
            && before != b'_'
            && before != b'='
        {
            return Some("lsc2");
        }
        from = i + 4;
    }
    None
}

/// Every reason `lsc fix` gives for standing aside, in compiler/lsc2/fix*.lsc
/// and fmt_write.lsc,
/// names no compiler internal: such a reason reaches a program's writer as
/// "lsc does not support <reason> yet" (front.lsc, `errorOfAside`), and the
/// writer can do nothing with "lsc2". Read as text: a line that is no comment
/// and holds a string literal.
#[test]
fn fix_reasons_name_no_compiler_internals() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc2");
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("read compiler/lsc2") {
        let path = entry.expect("dir entry").path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // fmt_write.lsc holds `setuidAside`, which `lsc fix` gives. Target-marked files are now skipped, so sources.lsc
        // and targets.lsc no longer contain their former fix stand-asides.
        let scanned = name.starts_with("fix") || name == "fmt_write.lsc";
        if !scanned || !name.ends_with(".lsc") || name.ends_with(".test.lsc") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read a fix file");
        scan_reason_lines(&name, text.lines().enumerate(), &mut failures);
    }
    assert!(failures.is_empty(), "fix reasons that name a compiler internal:\n{}", failures.join("\n"));
}

/// Each line of `lines` (index from 0, text) that is no comment and holds a
/// string literal naming a compiler internal, pushed to `failures`.
fn scan_reason_lines<'a>(
    file: &str,
    lines: impl Iterator<Item = (usize, &'a str)>,
    failures: &mut Vec<String>,
) {
    for (n, line) in lines {
        let code = line.trim_start();
        if code.starts_with("//") || !(code.contains('"') || code.contains('\'')) {
            continue;
        }
        if let Some(word) = internal_name(code) {
            failures.push(format!("{file}:{}: names `{word}`: {code}", n + 1));
        }
    }
}

/// Each `lsc run` in this file starts in a folder of its own
/// (`run_folder`), never the repository's: every statement that holds
/// `"run"` as an argument to `lsc()` also sets `.current_dir(`. A twin run
/// in the repository's folder left its files there.
#[test]
fn each_run_of_a_twin_starts_in_its_own_folder() {
    let bare = runs_without_a_folder(include_str!("help_lines.rs"));
    assert!(bare.is_empty(), "`lsc run` in the repository's folder:\n{}", bare.join("\n"));
    let caught = concat!("fn a() {\n    let run = ", "lsc().arg(\"run\").arg(&f).output().unwrap();\n}\n");
    assert_eq!(runs_without_a_folder(caught).len(), 1, "a run with no folder passed");
    let kept = concat!(
        "fn a() {\n    let run = ",
        "lsc()\n        .args([\"run\"])\n        .current_dir(d)\n        .output();\n}\n"
    );
    assert!(runs_without_a_folder(kept).is_empty(), "a run given its folder was caught");
    let split =
        concat!("fn a() {\n    let mut c = ", "lsc();\n    c.arg(\"run\");\n    c.output().unwrap();\n}\n");
    assert_eq!(runs_without_a_folder(split).len(), 1, "a split builder's run with no folder passed");
    let split_kept = concat!(
        "fn a() {\n    let mut c = ",
        "lsc();\n    c.args([\"run\"]);\n    c.current_dir(d);\n    c.output().unwrap();\n}\n"
    );
    assert!(runs_without_a_folder(split_kept).is_empty(), "a split builder given its folder was caught");
    let other_fn = concat!(
        "fn a() {\n    let mut c = ",
        "lsc();\n    c.arg(\"fix\");\n}\n\nfn b() {\n    c.arg(\"run\");\n}\n"
    );
    assert!(runs_without_a_folder(other_fn).is_empty(), "a later function's statements were read");
    let other_name =
        concat!("fn a() {\n    let mut c = ", "lsc();\n    c.arg(\"fix\");\n    rc.arg(\"run\");\n}\n");
    assert!(runs_without_a_folder(other_name).is_empty(), "another name ending in the builder's was read");
}

/// Each statement of `source` that starts with `lsc()`'s call and passes
/// `"run"` (read to its first `;`), and sets no `.current_dir(`: its line.
/// A builder bound with `let mut c = lsc();` is read together with the
/// later statements of its function that use `c.`, so `c.arg("run")` in
/// a statement of its own is caught too.
fn runs_without_a_folder(source: &str) -> Vec<String> {
    let opener = concat!("lsc", "()");
    let mut bare = Vec::new();
    for (at, _) in source.match_indices(opener) {
        let line_start = source[..at].rfind('\n').map_or(0, |n| n + 1);
        if source[line_start..].trim_start().starts_with("//") {
            continue;
        }
        let end = source[at..].find(';').map_or(source.len(), |n| at + n);
        let statement = builder_statements(source, line_start, at, end);
        let runs =
            statement.contains(concat!("arg(\"", "run\")")) || statement.contains(concat!("[\"", "run\""));
        if runs && !statement.contains(".current_dir(") {
            let number = source[..at].matches('\n').count() + 1;
            bare.push(format!(
                "tests/help_lines.rs:{number}: {}",
                source[line_start..].lines().next().unwrap_or("").trim()
            ));
        }
    }
    bare
}

/// The text of the statement at `at..end`, and, where that statement binds
/// `lsc()` to a `let mut` name, every later statement of the same function
/// that names it (`name.`), up to the function's closing `}` at column 0.
fn builder_statements(source: &str, line_start: usize, at: usize, end: usize) -> String {
    let mut text = source[at..end].to_string();
    let head = source[line_start..at].trim();
    let Some(name) = head.strip_prefix("let mut ").and_then(|h| h.strip_suffix('=')).map(str::trim) else {
        return text;
    };
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return text;
    }
    let body_end = source[end..].find("\n}").map_or(source.len(), |n| end + n);
    let use_of = format!("{name}.");
    for later in source[end..body_end].split(';') {
        let named = later
            .match_indices(&use_of)
            .any(|(i, _)| later[..i].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_')));
        if named {
            text.push_str(later);
        }
    }
    text
}
