//! A test block that does not hold a capability its body's calls need,
//! "`note` needs `log`; `test$1` does not hold it": its help names the
//! test's own list, `it "..." [log]:`, not a `fn test$1[log](...)` no one
//! can write, and `lsc fix` writes it there (compiler/lsc2/fix_held.lsc,
//! `fxHeldTest`). A function whose callers include a test block keeps its
//! "`lsc fix <file>` makes this edit" line, since `lsc fix` writes the
//! test's list in turn (typer_waits.lsc, `chainWalk`). After release
//! lsc-c9c04210, 21 of 23 held-capability errors in the diagnostics logs
//! were this shape, on a build host, each edited by hand.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_held_tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (file, text) in files {
        std::fs::write(dir.join(file), text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const NOTE: &str = "fn note[log](s: str) -> bool:\n  _ <= log.out(s)\n  true\n\n";

const HELP: &str = "help: list it in the test's own list, after its name: `it \"...\" [log]:`, or `[..., log]` where it has one";

/// A folder program: `main.lsc` holds `ready`, which calls a method
/// through an interface, and `notes.test.lsc` calls `ready` and the
/// method itself, as another tool's tests call `ready`
/// and `Inbox.reply` on a build host.
const FOLDER_MAIN: &str = "interface Inbox:\n  fn send[log](self, to: str) -> bool\n\nstruct Box impl Inbox:\n  n: int\n\n  fn send[log](self, to: str) -> bool:\n    _ <= log.out(to)\n    true\n\nfn ready(i: Inbox) -> bool:\n  sent <= i.send(\"x\")\n  sent\n\nfn main[log]():\n  ok <= ready(Box(n: 1) as Inbox)\n  print(ok)\n";
const FOLDER_TEST: &str = "it \"readies\":\n  ok <= ready(Box(n: 1) as Inbox)\n  _ = ok\n\nit \"sends\" [clock]:\n  b = Box(n: 2)\n  ok <= b.send(\"y\")\n  _ = ok\n";

struct Case {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    check: &'static [&'static str],
    fix: &'static [&'static str],
    help: &'static str,
    /// Each file and a line `lsc fix` leaves in it.
    lines: &'static [(&'static str, &'static str)],
}

/// Each case: its files, a line of help its check gives, and the lines
/// `lsc fix` leaves, after which the program checks clean.
#[test]
fn lsc_fix_lists_a_capability_in_a_test_block() {
    let one = |name, source: String, help, lines| Case {
        name,
        files: vec![("main.test.lsc", source)],
        check: &["check", "--dev", "main.test.lsc"],
        fix: &["fix", "main.test.lsc"],
        help,
        lines,
    };
    let cases = [
        one(
            "no-list",
            format!("{NOTE}it \"notes\":\n  ok <= note(\"x\")\n  _ = ok\n"),
            HELP,
            &[("main.test.lsc", "it \"notes\" [log]:")],
        ),
        one(
            "a-list",
            format!("{NOTE}it \"notes with a clock\" [clock]:\n  ok <= note(\"x\")\n  _ = ok\n"),
            HELP,
            &[("main.test.lsc", "it \"notes with a clock\" [clock, log]:")],
        ),
        one(
            "in-describe",
            format!("{NOTE}describe \"notes\":\n  it \"once\":\n    ok <= note(\"x\")\n    _ = ok\n"),
            HELP,
            &[("main.test.lsc", "  it \"once\" [log]:")],
        ),
        // The `describe`'s list stays as it is, and the `it` takes `log`
        // alone: the help names no copy of the `describe`'s `clock`.
        one(
            "in-describe-with-a-list",
            format!("{NOTE}describe \"notes\" [clock]:\n  it \"once\":\n    ok <= note(\"x\")\n    _ = ok\n"),
            HELP,
            &[("main.test.lsc", "describe \"notes\" [clock]:"), ("main.test.lsc", "  it \"once\" [log]:")],
        ),
        one(
            "through-a-function",
            format!(
                "{NOTE}fn ready(s: str) -> bool:\n  ok <= note(s)\n  ok\n\nit \"readies\":\n  ok <= ready(\"x\")\n  _ = ok\n"
            ),
            "help: `lsc fix <file>` makes this edit",
            &[
                ("main.test.lsc", "fn ready[log](s: str) -> bool:"),
                ("main.test.lsc", "it \"readies\" [log]:"),
            ],
        ),
        Case {
            name: "a-folder",
            files: vec![("main.lsc", FOLDER_MAIN.to_string()), ("notes.test.lsc", FOLDER_TEST.to_string())],
            check: &["check", "--dev", ".", "--tests"],
            fix: &["fix", "."],
            help: "help: `lsc fix <file>` makes this edit",
            lines: &[
                ("main.lsc", "fn ready[log](i: Inbox) -> bool:"),
                ("notes.test.lsc", "it \"readies\" [log]:"),
                ("notes.test.lsc", "it \"sends\" [clock, log]:"),
            ],
        },
    ];
    for case in cases {
        let name = case.name;
        let files: Vec<(&str, &str)> = case.files.iter().map(|(f, t)| (*f, t.as_str())).collect();
        let dir = workspace(name, &files);
        let checked = lsc(&dir, case.check);
        assert!(!checked.status.success(), "{name}: checks clean before the fix");
        let said = text(&checked.stderr);
        assert!(said.contains(case.help), "{name}: no `{}` in:\n{said}", case.help);
        assert!(!said.contains("fn test$"), "{name}: names a generated function:\n{said}");
        let fixed = lsc(&dir, case.fix);
        assert!(fixed.status.success(), "{name}: {}", text(&fixed.stderr));
        for (file, line) in case.lines {
            let after = std::fs::read_to_string(dir.join(file)).unwrap();
            assert!(after.lines().any(|l| l == *line), "{name}: no line `{line}` in {file}:\n{after}");
        }
        let again = lsc(&dir, case.check);
        assert!(again.status.success(), "{name}: {}", text(&again.stderr));
    }
}

/// A check names every function that lacks a capability (typer.lsc,
/// `isHeldError`), and one `lsc fix` round lists it in all of them, so
/// the rounds are the depth of the chain, not its length (fix_repairs.lsc,
/// `fxPrepare`). From the third round `lsc fix` says so on stderr, so a
/// long repair never reads as a hang. Here `twice` and six tests lack
/// `clock`: seven edits in three rounds, where it took eight one edit a
/// round. `lsc check` names the six that lack it directly, at once.
#[test]
fn lsc_fix_says_each_round_from_the_third() {
    let mut source = String::from(
        "fn stamp[clock]() -> int:\n  clock.nowMs()\n\nfn twice() -> int:\n  stamp().add(stamp(), saturate)\n",
    );
    for k in 1..=5 {
        source.push_str(&format!("\nit \"t{k}\":\n  t = stamp()\n  _ = t\n"));
    }
    source.push_str("\nit \"t6\":\n  t = twice()\n  _ = t\n");
    let dir = workspace("rounds", &[("main.test.lsc", &source)]);
    let checked = lsc(&dir, &["check", "--dev", "main.test.lsc"]);
    let first = text(&checked.stderr);
    let named = first.lines().filter(|l| l.contains("` does not hold it")).count();
    assert_eq!(named, 6, "in:\n{first}");
    let fixed = lsc(&dir, &["fix", "main.test.lsc"]);
    let said = text(&fixed.stderr);
    assert!(fixed.status.success(), "{said}");
    let rounds: Vec<&str> = said.lines().filter(|l| l.starts_with("lsc fix: round ")).collect();
    // One round lists `clock` in `twice` and the five tests that call
    // `stamp`, all of which the check names at once; the next lists it in
    // `t6`, which calls `twice`; the third checks clean.
    assert_eq!(rounds, ["lsc fix: round 3, 7 edits so far"], "in:\n{said}");
    assert!(said.contains("held-capability at 7 places"), "{said}");
    let again = lsc(&dir, &["check", "--dev", "main.test.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
}

/// A declaration's list that ends in a comma, `fn mid[clock,]()`, takes
/// ` log` after it, not `, log`, which wrote `[clock,, log]` and stopped
/// `lsc fix` at the next parse.
#[test]
fn lsc_fix_lists_a_capability_after_a_trailing_comma() {
    let source = "fn tick[clock, log]():\n  _ <= log.out(clock.nowMs().text())\n\nfn mid[clock,]():\n  await tick()\n\nfn main[clock, log]():\n  await mid()\n";
    let dir = workspace("trailing-comma", &[("main.lsc", source)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fix.status.success(), "{}\n{fixed}", text(&fix.stderr));
    assert!(fixed.contains("fn mid[clock, log]():"), "{fixed}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}\n{fixed}", text(&check.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub(package) fn` is listed in as a `pub fn` is: the held-capability
/// edit skips the whole mark (four tokens) to reach the `fn`
/// (compiler/lsc2/fix_held.lsc, `fxPastVisibility`).
#[test]
fn lsc_fix_lists_a_capability_in_a_pub_package_fn() {
    for mark in ["pub", "pub(package)"] {
        let source = format!(
            "fn tick[clock, log]():\n  _ <= log.out(clock.nowMs().text())\n\n{mark} fn mid():\n  await tick()\n\nfn main[clock, log]():\n  await mid()\n"
        );
        let dir = workspace("pub-package", &[("main.lsc", &source)]);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(fix.status.success(), "{mark}: {}\n{fixed}", text(&fix.stderr));
        assert!(fixed.contains(&format!("{mark} fn mid[clock, log]():")), "{mark}: {fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
