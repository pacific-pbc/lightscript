//! M10: one program from several files and directories.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("multi-file").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Standard error's lines that are not indented: under `lsc fmt --check`,
/// one `<file>: not formatted` line for each such file, each followed by an
/// indented line with its first difference and the fix.
fn file_lines(output: &Output) -> String {
    stderr(output).lines().filter(|line| !line.starts_with(' ')).map(|line| format!("{line}\n")).collect()
}

/// `lsc fmt --check`'s report for `fmt_checks_and_writes_the_files_of_a_program`'s
/// unformatted lib/b.lsc and one/c.lsc: the file's line, then its first
/// difference and the command that fixes it.
const B_REPORT: &str = "lib/b.lsc: not formatted\n  line 1 is `fn two()->int in 0..9:` where lsc fmt writes \
                        `fn two() -> int in 0..9:`; to format it in place: lsc fmt --write lib/b.lsc\n";
const C_REPORT: &str = "one/c.lsc: not formatted\n  line 1 is `fn c()->int in 0..9:` where lsc fmt writes \
                        `fn c() -> int in 0..9:`; to format it in place: lsc fmt --write one/c.lsc\n";

#[test]
fn a_file_without_a_final_newline_still_ends_its_last_line() {
    let dir = workspace(
        "no-newline",
        &[("a.lsc", "fn one() -> int: 1"), ("b.lsc", "fn main[log](): print(one())")],
    );
    let output = lsc(&dir, &["run", "--dev", "a.lsc", "b.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"1\n");
}

#[test]
fn diagnostics_name_the_file_and_its_own_line() {
    let dir = workspace(
        "diagnostics",
        &[
            ("lib/a.lsc", "fn one() -> int: 1\n\nfn two() -> int: 2\n"),
            ("main.lsc", "fn main[log]():\n  print(one())\n  print(three())\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "lib", "main.lsc"]);
    assert!(!output.status.success());
    assert!(stderr(&output).starts_with("main.lsc:3:"), "{}", stderr(&output));
    let dir = workspace(
        "duplicate",
        &[("a.lsc", "fn one() -> int: 1\n"), ("b.lsc", "fn main(): pass\n\nfn one() -> int: 2\n")],
    );
    let output = lsc(&dir, &["check", "--dev", "a.lsc", "b.lsc"]);
    assert!(stderr(&output).starts_with("b.lsc:3:"), "{}", stderr(&output));
    assert!(stderr(&output).contains("defined twice"), "{}", stderr(&output));
    assert!(
        stderr(&output).contains(
            "\n  help: its other definition is at a.lsc:1:1: the files of one folder are one module"
        ),
        "{}",
        stderr(&output)
    );
}

/// "defined twice" names the other definition's file and line, and the fix
/// for how agents met it (lsc-owner-sweep, Nov 16): two test files given
/// to one `lsc check`, each with its own `main`, and two files of one
/// folder's module that each define a helper.
#[test]
fn defined_twice_names_the_other_place_and_the_fix() {
    let dir = workspace(
        "twice-mains",
        &[
            ("test_a.lsc", "fn main[log]():\n  print(\"a\")\n"),
            ("test_b.lsc", "fn main[log]():\n  print(\"b\")\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "test_a.lsc", "test_b.lsc"]);
    assert!(!output.status.success());
    assert!(stderr(&output).starts_with("test_b.lsc:1:1: error: function `main` is defined twice\n  help: its other definition is at test_a.lsc:1:1: each file with its own `main` function is a program of its own, but `lsc check` and `lsc run` read all the files they are given, or all of a folder's, as one program, and when `lsc test` finds `it` blocks in a folder's `.test.lsc` files it builds that folder's sources together, each `main` function as `main$program`: if these are separate programs, check each program's source files separately with the same target, dependency and build-mode options; otherwise rename or delete one\n"), "{}", stderr(&output));
    // The fix the help gives works: each program checked alone, with the
    // same options, passes.
    for file in ["test_a.lsc", "test_b.lsc"] {
        let output = lsc(&dir, &["check", "--dev", file]);
        assert!(output.status.success(), "{file}: {}", stderr(&output));
    }
    // A constant named `main` beside a `main` function is no second
    // program: it gets the module help.
    let dir = workspace(
        "twice-const-main",
        &[("one.lsc", "const main = 8\n"), ("two.lsc", "fn main():\n  pass\n")],
    );
    let output = lsc(&dir, &["check", "--dev", "one.lsc", "two.lsc"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("`main` is defined twice\n  help: its other definition is at "),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains(": the files of one folder are one module"), "{}", stderr(&output));
    assert!(!stderr(&output).contains("is a program of its own"), "{}", stderr(&output));
    let dir = workspace(
        "twice-module",
        &[
            ("util/a.lsc", "pub fn one() -> int:\n  1\n"),
            ("util/b.lsc", "pub fn two() -> int:\n  2\n\nfn one() -> int:\n  3\n"),
            ("main.lsc", "import util\n\nfn main[log]():\n  print(util.one())\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("util/b.lsc:4:1: error: function `util.one` is defined twice\n  help: its other definition is at util/a.lsc:1:5: the files of one folder are one module"),
        "{}",
        stderr(&output)
    );
    // When `lsc test` finds `it` blocks in a folder's `.test.lsc` file, it
    // builds that folder's sources together, each ordinary `main`
    // function as `main$program`
    // (a watcher tool's tests, Nov 15).
    let dir = workspace(
        "twice-test-build",
        &[
            ("app/one.lsc", "fn main():\n  pass\n"),
            ("app/two.lsc", "fn main():\n  pass\n"),
            ("app/x.test.lsc", "it \"passes\":\n  pass\n"),
        ],
    );
    let output = lsc(&dir, &["test", "app"]);
    assert!(!output.status.success());
    // `lsc test` prints a build's failure on standard output.
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        printed.contains("app/two.lsc:1:1: error: function `main$program` is defined twice\n  help: its other definition is at app/one.lsc:1:1: "),
        "{printed}"
    );
    assert!(printed.contains("each `main` function as `main$program`: if these are separate programs, check each program's source files separately with the same target, dependency and build-mode options; otherwise rename or delete one\n"), "{printed}");
    let dir = workspace(
        "twice-struct",
        &[("main.lsc", "struct Failure:\n  why: str\n\nstruct Failure:\n  why: str\n\nfn main(): pass\n")],
    );
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(
        stderr(&output).contains("main.lsc:4:1: error: `Failure` is defined twice\n  help: its other definition is on line 1 of this file"),
        "{}",
        stderr(&output)
    );
}

/// A binding error's help line names the declaration's line in its
/// own file, not in the joined text of every file before it.
#[test]
fn a_binding_help_line_names_the_declaration_in_its_own_file() {
    let dir = workspace(
        "binding-help",
        &[
            ("lib/a.lsc", "fn one() -> int: 1\n\nfn two() -> int: 2\n"),
            ("main.lsc", "fn main():\n  xs = [one()]\n  now xs.push(two())\n  print(xs)\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "lib", "main.lsc"]);
    assert!(!output.status.success());
    let err = stderr(&output);
    // `lsc fix` writes this `mut` (`binding-keyword`), so the check says so on the line above the error
    // (compiler/lsc2/tool_output.lsc, `fixFirstLine`).
    assert!(
        err.starts_with(
            "`lsc fix lib main.lsc` repairs this error\nmain.lsc:3:7: error: `xs` is not a `mut` binding"
        ),
        "{err}"
    );
    assert!(err.contains("\n  help: `xs` is declared at line 2: write `mut` before `xs` there\n"), "{err}");
}

#[test]
fn source_lists_are_checked() {
    let dir = workspace(
        "lists",
        &[("lib/a.lsc", "fn one() -> int: 1\n"), ("empty/readme.txt", ""), ("main.lsc", "fn main(): pass\n")],
    );
    let output = lsc(&dir, &["check", "--dev", "lib", "lib/a.lsc", "main.lsc"]);
    assert!(stderr(&output).contains("`lib/a.lsc` is named twice"), "{}", stderr(&output));
    let output = lsc(&dir, &["check", "--dev", "empty", "main.lsc"]);
    assert!(stderr(&output).contains("`empty` has no .lsc files"), "{}", stderr(&output));
    let output = lsc(&dir, &["build", "--dev", "lib", "main.lsc"]);
    assert!(stderr(&output).contains("-o"), "{}", stderr(&output));
    assert!(!dir.join("main").exists());
}

#[test]
fn run_passes_program_arguments_with_or_without_a_separator() {
    let dir = workspace(
        "run-args",
        &[
            ("lib/show.lsc", "fn show[log](xs: List<str>):\n  for x in xs:\n    print(x)\n"),
            ("main.lsc", "fn main[args, log](): show[log](args.list())\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "lib", "main.lsc", "--", "lib", "x.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"lib\nx.lsc\n");
    let single = workspace(
        "run-args-single",
        &[("main.lsc", "fn main[args, log]():\n  for a in args.list():\n    print(a)\n")],
    );
    let output = lsc(&single, &["run", "--dev", "main.lsc", "one", "two"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"one\ntwo\n");
}

/// Friction log, Toolchain 14 and Runtime 8: `lsc run extract.lsc outdir`
/// reads `outdir`, a directory, as a source. When it holds no `.lsc` file
/// the error says to put the program's arguments after `--`, with the
/// command line to run; that line runs.
#[test]
fn a_folder_with_no_sources_after_the_program_says_to_use_the_separator() {
    let dir = workspace(
        "run-args-folder",
        &[
            ("extract.lsc", "fn main[args, log]():\n  for a in args.list():\n    print(a)\n"),
            ("outdir/notes.txt", "not LightScript"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "extract.lsc", "outdir", "--verbose"]);
    assert!(!output.status.success());
    assert_eq!(
        stderr(&output),
        "error: `outdir` has no .lsc files: `lsc run` reads each argument that is a directory or a `.lsc` file as a source until `--`, so put the program's arguments after `--`, as in `lsc run --dev extract.lsc -- outdir --verbose`\n"
    );
    let output = lsc(&dir, &["run", "--dev", "extract.lsc", "--", "outdir", "--verbose"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"outdir\n--verbose\n");
    // The suggested command keeps every flag, as `--target node` and a
    // `--memory` budget, and quotes an argument with a space.
    let output = lsc(&dir, &["run", "--memory", "64_mib", "--dev", "extract.lsc", "outdir", "two words"]);
    assert_eq!(
        stderr(&output),
        "error: `outdir` has no .lsc files: `lsc run` reads each argument that is a directory or a `.lsc` file as a source until `--`, so put the program's arguments after `--`, as in `lsc run --memory 64_mib --dev extract.lsc -- outdir 'two words'`\n"
    );
    let output =
        lsc(&dir, &["run", "--memory", "64_mib", "--dev", "extract.lsc", "--", "outdir", "two words"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"outdir\ntwo words\n");
    // The first source keeps the plain error, as `lsc check` does.
    let output = lsc(&dir, &["run", "--dev", "outdir", "extract.lsc"]);
    assert!(stderr(&output).starts_with("error: `outdir` has no .lsc files\n"), "{}", stderr(&output));
}

#[test]
fn a_hard_link_to_a_named_file_is_named_twice() {
    let dir = workspace("hard-link", &[("a.lsc", "fn one() -> int: 1\n"), ("main.lsc", "fn main(): pass\n")]);
    std::fs::hard_link(dir.join("a.lsc"), dir.join("b.lsc")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "a.lsc", "b.lsc", "main.lsc"]);
    assert!(stderr(&output).contains("`b.lsc` is named twice"), "{}", stderr(&output));
}

#[test]
fn fmt_checks_and_writes_the_files_of_a_program() {
    let dir = workspace(
        "fmt",
        &[
            ("lib/a.lsc", "fn one()->int in 0..9:\n  1\n"),
            ("lib/b.lsc", "fn two() -> int in 0..9:\n  2\n"),
            ("main.lsc", "fn main[log](): print(one()+two())\n"),
        ],
    );
    let output = lsc(&dir, &["fmt", "--check", "lib", "main.lsc"]);
    assert!(!output.status.success());
    assert_eq!(file_lines(&output), "lib/a.lsc: not formatted\nmain.lsc: not formatted\n");
    let said = stderr(&output);
    assert!(said.contains("; to format it in place: lsc fmt --write lib/a.lsc\n"), "{said}");
    assert!(said.contains("; to format it in place: lsc fmt --write main.lsc\n"), "{said}");
    // Each file on its own: a library folder
    // with no `main` is written, and a file named again is written once.
    let output = lsc(&dir, &["fmt", "--write", "lib", "lib/a.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("lib/a.lsc")).unwrap(), "fn one() -> int in 0..9:\n  1\n");
    let output = lsc(&dir, &["fmt", "--check", "lib", "main.lsc"]);
    assert_eq!(file_lines(&output), "main.lsc: not formatted\n");
    let output = lsc(&dir, &["fmt", "--write", "lib", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = lsc(&dir, &["fmt", "--check", "lib", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("lib/b.lsc")).unwrap(), "fn two() -> int in 0..9:\n  2\n");
    // Several paths, or any folder, with neither flag: checked as --check
    // checks them, changing nothing, and where one is not formatted the
    // last line names the --write command for the same paths (a
    // sweep, Nov 15: 43 refusals of "takes one file" in 48 h on
    // one agent host). Formatted, they pass quietly.
    let output = lsc(&dir, &["fmt", "lib", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    std::fs::write(dir.join("lib/b.lsc"), "fn two()->int in 0..9:\n  2\n").unwrap();
    let output = lsc(&dir, &["fmt", "lib", "main.lsc"]);
    assert!(!output.status.success());
    // Each file's own hint, then the command for all the paths.
    assert_eq!(stderr(&output), format!("{B_REPORT}to format them in place: lsc fmt --write lib main.lsc\n"));
    assert_eq!(
        std::fs::read_to_string(dir.join("lib/b.lsc")).unwrap(),
        "fn two()->int in 0..9:\n  2\n",
        "checking several files writes none"
    );
    // A folder alone is checked too, and so is a folder that holds one
    // file, which is not printed.
    let output = lsc(&dir, &["fmt", "lib"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert_eq!(stderr(&output), format!("{B_REPORT}to format them in place: lsc fmt --write lib\n"));
    std::fs::create_dir_all(dir.join("one")).unwrap();
    std::fs::write(dir.join("one/c.lsc"), "fn c()->int in 0..9:\n  3\n").unwrap();
    let output = lsc(&dir, &["fmt", "one"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert_eq!(stderr(&output), format!("{C_REPORT}to format them in place: lsc fmt --write one\n"));
    // The mode follows the paths typed: a file named twice, once through
    // its folder, is still two paths, and is checked, not printed.
    let output = lsc(&dir, &["fmt", "one/c.lsc", "one"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert_eq!(
        stderr(&output),
        format!("{C_REPORT}to format them in place: lsc fmt --write one/c.lsc one\n")
    );
    // A file that does not parse is its error, and with none unformatted
    // no --write command is named: writing would not help.
    std::fs::write(dir.join("broken.lsc"), "fn (\n").unwrap();
    let output = lsc(&dir, &["fmt", "broken.lsc", "lib/a.lsc"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("broken.lsc"), "{}", stderr(&output));
    assert!(!stderr(&output).contains("to format them in place"), "{}", stderr(&output));
    // One file with neither flag still prints its formatted text.
    let output = lsc(&dir, &["fmt", "lib/b.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "fn two() -> int in 0..9:\n  2\n");
    // A path a shell would split is quoted in the named command.
    std::fs::write(dir.join("two words.lsc"), "fn three()->int in 0..9:\n  3\n").unwrap();
    let output = lsc(&dir, &["fmt", "two words.lsc", "lib/a.lsc"]);
    assert!(
        stderr(&output).ends_with("to format them in place: lsc fmt --write 'two words.lsc' lib/a.lsc\n"),
        "{}",
        stderr(&output)
    );
    std::fs::write(dir.join("lib/b.lsc"), "fn two() -> int in 0..9:\n  2\n").unwrap();
    let output = lsc(&dir, &["fmt", "--check", "lib/b.lsc"]);
    assert!(output.status.success(), "a single library file checks without a main");
}
