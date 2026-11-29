//! `lsc fix` cuts the fixed text of a program it reads through its
//! modules (several files, an `import`, tests, a `const` and the like)
//! back into its files by line counts (compiler/lsc2/fix_sources.lsc,
//! `fxSplitFiles`). A repair that adds or drops a line break there
//! changes the count of the one file it is in (`fxSplitByEdit`), so no
//! line moves into the next file and the last is kept; one whose changed
//! lines fall in two files is still set aside. The two repairs found that
//! drop line breaks: a method call of the program's own function whose
//! receiver sits in a `( )` over several lines (`own-group-size`), whose
//! plain call keeps the receiver, not those lines; and a generator call's
//! `mut` with a line break after it, `g(mut` then `ys)`, which goes with
//! that break (`generator-mut-copy`). Before the fix of that cut, lsc2 re-read the
//! mis-cut text and ended with an unrelated error ("no `fn main()`
//! found", "module `util` has no item `answer`"); from that fix until the next one
//! it set such a repair's function aside there.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `files`.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-split-lines")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    for (path, text) in files {
        let at = directory.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    directory
}

fn fix(directory: &Path) -> Output {
    Command::new(lsc_test_compiler::path()).args(["fix", "main.lsc"]).current_dir(directory).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

fn read(directory: &Path, path: &str) -> String {
    std::fs::read_to_string(directory.join(path)).unwrap()
}

/// The own-method call over several lines, and the plain call
/// `lsc fix` writes for it.
const OWN_CALL: &str = "  (\n    p\n  ).groupSize()\n";
const PLAIN_CALL: &str = "  groupSize(p)\n";

/// `lsc fix --check` finds nothing more to fix in `directory`.
fn assert_clean(directory: &Path) {
    let again = Command::new(lsc_test_compiler::path())
        .args(["fix", "--check", "main.lsc"])
        .current_dir(directory)
        .output()
        .unwrap();
    assert!(again.status.success(), "{}", text(&again));
}

/// The own-method call over several lines, in a file with a `const`,
/// which `lsc fix` reads through its modules: the plain call is written,
/// and the file keeps every other line, its last among them.
#[test]
fn lsc_fix_writes_a_line_dropping_repair_in_a_linked_file() {
    let main = "const ANSWER = 42\n\nfn groupSize(p: Process) -> int:\n  1\n\nfn size(p: Process) -> int:\n  (\n    p\n  ).groupSize()\n\nfn main[log]():\n  _ <= log.out(ANSWER)\n// the end\n";
    let directory = project("const", &[("main.lsc", main)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(read(&directory, "main.lsc"), main.replace(OWN_CALL, PLAIN_CALL), "{said}");
    assert_clean(&directory);
}

/// The same call in a module another file imports, with comment lines
/// at the start of the importing file and the end of it, which a cut by
/// old counts would move: the module gets the plain call, and the
/// importing file keeps its text.
#[test]
fn lsc_fix_writes_a_line_dropping_repair_in_a_program_of_two_files() {
    let main =
        "// a\n// b\nimport util\n\nfn main[log]():\n  _ <= log.out(util.answer())\n// end 1\n// end 2\n";
    let util = "pub fn answer() -> int:\n  42\n\nfn groupSize(p: Process) -> int:\n  1\n\npub fn size(p: Process) -> int:\n  (\n    p\n  ).groupSize()\n";
    let directory = project("two-files", &[("main.lsc", main), ("util/util.lsc", util)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(read(&directory, "main.lsc"), main, "{said}");
    assert_eq!(read(&directory, "util/util.lsc"), util.replace(OWN_CALL, PLAIN_CALL), "{said}");
    assert_clean(&directory);
}

/// A lone file, whose text `lsc fix` writes whole, still gets the plain
/// call, its lines and all.
#[test]
fn lsc_fix_still_writes_the_plain_call_in_a_lone_file() {
    let main = "fn groupSize(p: Process) -> int:\n  1\n\nfn size(p: Process) -> int:\n  (\n    p\n  ).groupSize()\n\nfn main[log]():\n  _ <= log.out(1)\n";
    let directory = project("lone", &[("main.lsc", main)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert!(
        read(&directory, "main.lsc").contains("\n  groupSize(p)\n"),
        "{}\n{said}",
        read(&directory, "main.lsc")
    );
}

/// A generator call's `mut` with a line break after it, in a file with a
/// `const`: the mark goes with its line break, and the file keeps every
/// other line.
#[test]
fn lsc_fix_drops_a_generator_mark_over_a_line_break_in_a_linked_file() {
    let main = "const ONE = 1\n\nfn sizes(xs: List<int>) -> Seq<int>:\n  yield xs.length()\n\nfn main[log]():\n  mut ys: List<int> = [ONE]\n  now ys.push(2)\n  for n in sizes(mut\n    ys):\n    _ <= log.out(n)\n// the end\n";
    let directory = project("generator-const", &[("main.lsc", main)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(read(&directory, "main.lsc"), main.replace("sizes(mut\n    ys)", "sizes(ys)"), "{said}");
    assert_clean(&directory);
}

/// The same mark in a lone file is still taken out, with its line break.
#[test]
fn lsc_fix_still_drops_a_generator_mark_over_a_line_break_in_a_lone_file() {
    let main = "fn sizes(xs: List<int>) -> Seq<int>:\n  yield xs.length()\n\nfn main[log]():\n  mut ys: List<int> = [1]\n  now ys.push(2)\n  for n in sizes(mut\n    ys):\n    _ <= log.out(n)\n";
    let directory = project("generator-lone", &[("main.lsc", main)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(read(&directory, "main.lsc"), main.replace("sizes(mut\n    ys)", "sizes(ys)"), "{said}");
}

/// An own-method call over several lines in the first file, which drops
/// two lines, then, in the second, a counter's step with its note and a
/// closure's copy: the module's lines move up with the edit
/// (fix_repairs.lsc, `fxUnitsWithEdit`), so the copy is made in its own
/// function, and the note names the step's own line there.
#[test]
fn lsc_fix_places_later_repairs_after_a_line_dropping_repair_in_an_earlier_file() {
    let main = "import util\n\nfn groupSize(p: Process) -> int:\n  1\n\nfn size(p: Process) -> int:\n  (\n    p\n  ).groupSize()\n\nfn main[log]():\n  _ <= log.out(util.count())\n";
    let util = "pub fn count() -> int:\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  let floor = 1\n  now floor = 2\n  [1, 2, 3].filter(x => x > floor).length().add(runs, saturate)\n";
    let directory = project("after-own-method", &[("main.lsc", main), ("util/util.lsc", util)]);
    let fixed = fix(&directory);
    let said = text(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(read(&directory, "main.lsc"), main.replace(OWN_CALL, PLAIN_CALL), "{said}");
    assert_eq!(
        read(&directory, "util/util.lsc"),
        "pub fn count() -> int:\n  let runs = 0\n  while true:\n    now runs = runs.add(1, saturate)\n    if runs > 2: break\n  let floor = 1\n  now floor = 2\n  floor_now = floor\n  [1, 2, 3].filter(x => x > floor_now).length().add(runs, saturate)\n",
        "{said}"
    );
    assert!(said.contains("util/util.lsc:4: note: `runs.add(1, saturate)`"), "{said}");
    assert_clean(&directory);
    let ran = Command::new(lsc_test_compiler::path())
        .args(["run", "--dev", "main.lsc"])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "4\n", "{}", text(&ran));
}

/// The program with an own-method call over several lines in one
/// function and a counter's step in a later one of the same file, after
/// `head`.
fn own_then_step(head: &str) -> String {
    format!(
        "{head}fn groupSize(p: Process) -> int:\n  1\n\nfn size(p: Process) -> int:\n  (\n    p\n  ).groupSize()\n\nfn count() -> int:\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  runs\n\nfn main[log]():\n  _ <= log.out(count())\n"
    )
}

/// After an own-method call drops two lines, a counter's step later in
/// the same file is placed in its own function by the file's text with
/// the edit in it (fix_repairs.lsc, `fxUnitsWithEdit`), in a lone file
/// and in one `lsc fix` reads through its modules: both
/// repairs are written, and the note names the step's line after the edit.
#[test]
fn lsc_fix_places_a_later_repair_in_the_same_file_after_a_line_dropping_repair() {
    for (name, head, note_line) in [("same-file-lone", "", 10), ("same-file-const", "const ONE = 1\n\n", 12)]
    {
        let main = own_then_step(head);
        let directory = project(name, &[("main.lsc", &main)]);
        let fixed = fix(&directory);
        let said = text(&fixed);
        assert!(fixed.status.success(), "{name}: {said}");
        assert_eq!(
            read(&directory, "main.lsc"),
            main.replace(OWN_CALL, PLAIN_CALL).replace("runs + 1", "runs.add(1, saturate)"),
            "{name}: {said}"
        );
        assert!(
            said.contains(&format!("main.lsc:{note_line}: note: `runs.add(1, saturate)`")),
            "{name}: {said}"
        );
        assert_clean(&directory);
    }
}
