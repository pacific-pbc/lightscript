//! `lsc fix` of one file of a folder program, where that file names what a
//! source beside it declares, fixes the folder instead, and says so first
//! (fix.lsc, `fxAloneFolder`; driver.lsc, `withAloneHelpFor`). On a build host,
//! Nov 22 2026, an agent ran `lsc fix` on one file, ready.lsc, of a folder
//! program six times in two minutes, each time "unknown type `PrRef`",
//! where the folder's main file beside it declares `PrRef`, then fixed by hand over ten minutes what
//! `lsc fix` of the folder repairs: a capability an interface method
//! gained, held up its callers.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(dir: &PathBuf, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_alone_help")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The incident's shape: an interface method that needs `log`, and
/// `ready`, in a file of its own, that calls it without holding it.
const MAIN: &str = "interface Inbox:\n  fn send[log](self, s: str)\n\nstruct Po impl Inbox:\n  n: int\n\n  fn send[log](self, s: str):\n    _ <= log.out(s)\n\nfn main[log]():\n  ready(Po(n: 1) as Inbox)\n";
const READY: &str = "fn ready(i: Inbox):\n  i.send(\"hi\")\n";

#[test]
fn lsc_fix_of_one_file_of_a_folder_fixes_the_folder() {
    let dir = workspace("chain");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), MAIN).unwrap();
    std::fs::write(dir.join("app/ready.lsc"), READY).unwrap();

    let checked = lsc(&dir, &["check", "app/"]);
    assert!(
        stderr(&checked).contains("`Inbox.send` needs `log`; `ready` does not hold it"),
        "{}",
        stderr(&checked)
    );

    let fixed = lsc(&dir, &["fix", "app/ready.lsc"]);
    let said = stderr(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(
        said.lines().next(),
        Some("lsc fix: `ready.lsc` needs its folder; fixing `app/` instead"),
        "{said}"
    );
    assert!(said.lines().any(|l| l == "lsc fix: changed app/ready.lsc"), "{said}");
    let ready = std::fs::read_to_string(dir.join("app/ready.lsc")).unwrap();
    assert!(ready.starts_with("fn ready[log](i: Inbox):"), "{ready}");
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), MAIN);
    let after = lsc(&dir, &["check", "app/"]);
    assert!(after.status.success(), "{}", stderr(&after));
}

/// With `--check`, the folder's fix says what it would change and writes
/// nothing.
#[test]
fn lsc_fix_check_of_one_file_of_a_folder_writes_nothing() {
    let dir = workspace("check");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), MAIN).unwrap();
    std::fs::write(dir.join("app/ready.lsc"), READY).unwrap();

    let would = lsc(&dir, &["fix", "--check", "app/ready.lsc"]);
    let said = stderr(&would);
    assert_eq!(would.status.code(), Some(3), "--check with changes exits 3:\n{said}");
    assert_eq!(
        said.lines().next(),
        Some("lsc fix: `ready.lsc` needs its folder; fixing `app/` instead"),
        "{said}"
    );
    assert!(said.lines().any(|l| l == "lsc fix: would change app/ready.lsc"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("app/ready.lsc")).unwrap(), READY);
}

/// A file with nothing beside it is fixed alone, as before: no folder line.
#[test]
fn lsc_fix_of_a_lone_file_fixes_that_file() {
    let dir = workspace("lone");
    std::fs::create_dir_all(dir.join("solo")).unwrap();
    let source = "fn helper():\n  _ <= log.out(\"x\")\n\nfn main[log]():\n  helper()\n";
    std::fs::write(dir.join("solo/one.lsc"), source).unwrap();

    let fixed = lsc(&dir, &["fix", "solo/one.lsc"]);
    let said = stderr(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert!(!said.contains("needs its folder"), "{said}");
    let text = std::fs::read_to_string(dir.join("solo/one.lsc")).unwrap();
    assert!(text.starts_with("fn helper[log]():"), "{text}");
}

/// Where the folder's fix fails too, it fails: a nonzero exit, and the
/// sources beside the file are left as they were.
#[test]
fn a_folder_fix_that_fails_still_fails() {
    let dir = workspace("folder-fails");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let other = "fn other() -> int:\n  \"not an int\"\n";
    std::fs::write(dir.join("app/main.lsc"), MAIN).unwrap();
    std::fs::write(dir.join("app/ready.lsc"), READY).unwrap();
    std::fs::write(dir.join("app/other.lsc"), other).unwrap();

    let fixed = lsc(&dir, &["fix", "app/ready.lsc"]);
    let said = stderr(&fixed);
    assert!(!fixed.status.success(), "{said}");
    assert_eq!(
        said.lines().next(),
        Some("lsc fix: `ready.lsc` needs its folder; fixing `app/` instead"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), MAIN);
    assert_eq!(std::fs::read_to_string(dir.join("app/other.lsc")).unwrap(), other);
}

/// A file with sources beside it whose error is not about them (a type no
/// source declares) still fails alone: no folder line, and nothing beside
/// it is written.
#[test]
fn another_failure_of_one_file_stays_a_failure() {
    let dir = workspace("not-siblings");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let main = "fn main[log]():\n  _ <= log.out(\"hi\")\n";
    let odd = "fn odd(x: Missing) -> int:\n  1\n";
    std::fs::write(dir.join("app/main.lsc"), main).unwrap();
    std::fs::write(dir.join("app/odd.lsc"), odd).unwrap();

    let fixed = lsc(&dir, &["fix", "app/odd.lsc"]);
    let said = stderr(&fixed);
    assert!(!fixed.status.success(), "{said}");
    assert!(said.contains("unknown type `Missing`"), "{said}");
    assert!(!said.contains("needs its folder"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
    assert_eq!(std::fs::read_to_string(dir.join("app/odd.lsc")).unwrap(), odd);
}

/// A test file whose `...` copies a struct the file beside it declares:
/// named alone, its link stands aside at "`...` copies the fields of a
/// struct, and `Ask` is not one" rather than failing, and `lsc fix` exited
/// 1 with nothing repaired (two of a consumer's test files, Nov 29 2026,
/// 28 dropped values left for a hand edit). It fixes the folder
/// instead, as for any error that the sources beside the file answer.
#[test]
fn lsc_fix_of_a_test_file_that_copies_a_folder_struct_fixes_the_folder() {
    let dir = workspace("struct-copy");
    std::fs::create_dir_all(dir.join("ops")).unwrap();
    let ask = "struct Ask:\n  a: int\n  b: int\n";
    let test = "import lsc/testing\n\ndescribe \"ask\":\n  it \"copies\":\n    x = Ask(...Ask(a: 1, b: 2), b: 3)\n    testing.expect(x.b == 3, \"b\")!\n    null\n";
    std::fs::write(dir.join("ops/ask.lsc"), ask).unwrap();
    std::fs::write(dir.join("ops/ask.test.lsc"), test).unwrap();

    let fixed = lsc(&dir, &["fix", "ops/ask.test.lsc"]);
    let said = stderr(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(
        said.lines().next(),
        Some("lsc fix: `ask.test.lsc` needs its folder; fixing `ops/` instead"),
        "{said}"
    );
    assert!(said.lines().any(|l| l == "lsc fix: changed ops/ask.test.lsc"), "{said}");
    let text = std::fs::read_to_string(dir.join("ops/ask.test.lsc")).unwrap();
    assert_eq!(text, test.replace("    null\n", ""), "the dropped `null` goes");
    assert_eq!(std::fs::read_to_string(dir.join("ops/ask.lsc")).unwrap(), ask);
    let after = lsc(&dir, &["test", "ops/"]);
    assert!(after.status.success(), "{}", stderr(&after));
}

/// The same copy in a test file that also names a renamed library item
/// (`json.Writer()`, now `jsonWriter()`): the run then stands aside at the
/// built-in rename's link ("a name of your own that takes a built-in name,
/// which `lsc fix` cannot rename here yet; ...: `...` copies the fields of
/// a struct, and `Ask` is not one"), the consumer files' shape, and that
/// stand-aside fixes the folder too, with both repairs made.
#[test]
fn a_rename_link_stand_aside_at_a_folder_struct_copy_fixes_the_folder() {
    let dir = workspace("struct-copy-rename");
    std::fs::create_dir_all(dir.join("ops")).unwrap();
    let ask = "struct Ask:\n  a: int\n  b: int\n";
    let test = "import lsc/json\nimport lsc/testing\n\ndescribe \"ask\":\n  it \"copies\":\n    x = Ask(...Ask(a: 1, b: 2), b: 3)\n    w = json.Writer()\n    testing.expect(x.b == 3, \"b\")!\n    null\n";
    std::fs::write(dir.join("ops/ask.lsc"), ask).unwrap();
    std::fs::write(dir.join("ops/ask.test.lsc"), test).unwrap();

    let fixed = lsc(&dir, &["fix", "ops/ask.test.lsc"]);
    let said = stderr(&fixed);
    assert!(fixed.status.success(), "{said}");
    assert_eq!(
        said.lines().next(),
        Some("lsc fix: `ask.test.lsc` needs its folder; fixing `ops/` instead"),
        "{said}"
    );
    let text = std::fs::read_to_string(dir.join("ops/ask.test.lsc")).unwrap();
    let want = test.replace("    null\n", "").replace("json.Writer()", "json.jsonWriter()");
    assert_eq!(text, want, "the rename and the dropped `null` both made");
    assert_eq!(std::fs::read_to_string(dir.join("ops/ask.lsc")).unwrap(), ask);
}

/// A lone file's stand-aside that quotes a place in it the folder does not
/// answer (a `...` of `Ghost`, which no source declares) stays a
/// stand-aside: no folder line, a failed run, and the source beside it
/// unchanged; only the named file may change.
#[test]
fn a_stand_aside_the_folder_does_not_answer_stays_one() {
    let dir = workspace("struct-copy-ghost");
    std::fs::create_dir_all(dir.join("ops")).unwrap();
    let ask = "struct Ask:\n  a: int\n  b: int\n";
    let test = "import lsc/testing\n\ndescribe \"ask\":\n  it \"copies\":\n    x = Ghost(...Ghost(a: 1, b: 2), b: 3)\n    testing.expect(x.b == 3, \"b\")!\n    null\n";
    std::fs::write(dir.join("ops/ask.lsc"), ask).unwrap();
    std::fs::write(dir.join("ops/ask.test.lsc"), test).unwrap();

    let fixed = lsc(&dir, &["fix", "ops/ask.test.lsc"]);
    // The stand-aside's line is on standard output from this binary (the
    // `lsc` front makes it its error), so both streams are read.
    let said = format!("{}{}", String::from_utf8_lossy(&fixed.stdout), stderr(&fixed));
    assert!(!fixed.status.success(), "{said}");
    assert!(!said.contains("needs its folder"), "{said}");
    assert!(said.contains("`...` copies the fields of a struct, and `Ghost` is not one"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("ops/ask.lsc")).unwrap(), ask);
    // The named file may take the source-level edits a stand-aside still
    // writes (its dropped `null`); its copy of `Ghost` stays for a hand edit.
    let text = std::fs::read_to_string(dir.join("ops/ask.test.lsc")).unwrap();
    assert!(text.contains("x = Ghost(...Ghost(a: 1, b: 2), b: 3)"), "{text}");
}
