//! `lsc fix` repairs what the check's own errors direct, and fixes the rest
//! of a program that still has an error:
//! 1. A `mut` binding that the program reassigns, which the checker made
//!    an error, is declared `let mut`, in the root module, in an imported
//!    module and in a package with no `main`. note's RC2 fix-forward made the
//!    same change by hand at 7 sites in 5 files.
//! 2. A method call of the program's own function that a built-in method of
//!    the same name now makes ambiguous becomes a plain
//!    call of that function.
//! 3. A function whose body has any other error keeps its text, its error is
//!    printed, and every other old spelling is still rewritten; `lsc fix`
//!    then exits 1.
//! 4. A capability that a function needs, which the error's help says to
//!    list in its declaration, is listed there and in each caller up the
//!    chain, through modules and in `main` with a note (`held-capability`);
//!    a list across lines takes it on its last item's line, before any
//!    comment there; a call's own list is left as written.
//! 5. The keyword a binding error asks for is written at the declaration
//!    (`binding-keyword`): `let` for a reassigned plain binding or for a
//!    `mut` scalar, `mut` or `let mut` for one changed in place, and a
//!    second declaration becomes `now x = ...`, in a module too, with no
//!    line added; a parameter keeps its error.
//!
//! Each fixed program of items 1 to 3 runs natively and, where node is on
//! PATH, on node, and the two print the same, except the plain-call test's,
//! which is checked; item 4's chain test runs natively.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m21_fix_repairs").join(name);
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// `lsc run <args>` natively and, where node is on PATH, on node: each
/// prints `want` and exits 0.
fn runs_on_both(dir: &Path, args: &[&str], want: &str) {
    let native = lsc(dir, &[&["run"], args].concat());
    assert!(native.status.success(), "native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "native");
    if node_available() {
        let node = lsc(dir, &[&["run", "--target", "node"], args].concat());
        assert!(node.status.success(), "node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "node");
    }
}

const REASSIGNED: &str = "it is a `mut` binding, not `let`; use `let mut` to allow both";

#[test]
fn reassigned_mut_bindings_become_let_mut_in_every_module_and_library() {
    // note's shapes: an app's own module (apps/mail-wake/mailbox.lsc:561),
    // and a library with no `main` that a test package takes as a
    // dependency (lib/note-repo/rules.lsc:298).
    let main = "import parts\n\nfn main[log, proc]():\n  mut argv: List<str> = []\n  now argv = [\"a\", \"b\"]\n  log(argv.length())\n  log(parts.count(3))\n  log(proc.pid() > 0)\n";
    let parts = "pub fn count(n: int) -> int:\n  mut reach: List<bool> = [true]\n  if n > 1:\n    now reach = [true, false]\n  now reach.push(false)\n  reach.length()\n";
    let library =
        "pub fn reached(n: int) -> int:\n  mut pool: List<int> = []\n  now pool = [n]\n  pool.length()\n";
    let dir =
        workspace("let-mut", &[("main.lsc", main), ("parts/parts.lsc", parts), ("lib/rules.lsc", library)]);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(text(&check.stderr).contains(REASSIGNED), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("  mut argv", "  let mut argv").replace("proc.pid()", "proc.selfPid()")
    );
    assert_eq!(read(&dir, "parts/parts.lsc"), parts.replace("  mut reach", "  let mut reach"));
    // A package with no `main` is fixed as a library.
    let fixed = lsc(&dir, &["fix", "lib"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "lib/rules.lsc"), library.replace("  mut pool", "  let mut pool"));
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    runs_on_both(&dir, &["main.lsc"], "2\n3\ntrue\n");
}

/// A survey of Nov 21 2026: agents listed a needed
/// capability one function a compile. `lsc fix` lists it in the function
/// the error names, and the next round in each caller that then lacks it,
/// up to `main` and through a module (fix_held.lsc, `held-capability`).
#[test]
fn a_needed_capability_is_listed_up_the_chain_of_callers() {
    let main = "import parts\n\nfn tick[clock]() -> int:\n  clock.nowMs()\n\nfn mid() -> int:\n  tick()\n\nfn top[log]() -> int:\n  mid()\n\nfn main[log]():\n  log(top() > 0)\n  log(parts.count())\n";
    let parts =
        "pub fn count() -> int:\n  stamp()\n\nfn stamp[clock]() -> int:\n  if clock.nowMs() > 0: 1 else: 0\n";
    let dir = workspace("held-capability", &[("main.lsc", main), ("parts/parts.lsc", parts)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(
        text(&check.stderr).contains("`tick` needs `clock`; `mid` does not hold it"),
        "{}",
        text(&check.stderr)
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(text(&fixed.stderr).contains("held-capability at 4 places"), "{}", text(&fixed.stderr));
    // A capability listed in `main` gets a note of its own.
    assert!(
        text(&fixed.stderr).contains(
            "main.lsc:12: note: listed `clock` in `main`: the program now asks for `clock` when it runs"
        ),
        "{}",
        text(&fixed.stderr)
    );
    // `top` never used its `log`, so `lsc fix`'s unused-capability pass
    // takes it out, as it does in any run.
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("fn mid()", "fn mid[clock]()")
            .replace("fn top[log]()", "fn top[clock]()")
            .replace("fn main[log]()", "fn main[log, clock]()")
    );
    assert_eq!(read(&dir, "parts/parts.lsc"), parts.replace("pub fn count()", "pub fn count[clock]()"));
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "true\n1\n");
}

/// A capability list across lines with comments in it takes the
/// capability right after its last item, before a comment on that item's
/// line, and a comment on a line of its own stays where it was.
#[test]
fn a_capability_list_with_comments_takes_it_before_the_comment() {
    let main = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn mid[\n  // what mid uses\n  log // kept\n]() -> int:\n  tick()\n\nfn main[log]():\n  log(mid() > 0)\n";
    let dir = workspace("held-capability-lines-comment", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    assert!(after.contains("fn mid[\n  // what mid uses\n  log, clock // kept\n]()"), "{after}");
    assert!(after.contains("fn main[log, clock]()"), "{after}");
    assert_eq!(after.lines().count(), main.lines().count(), "{after}");
    let check = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
}

/// A list across lines takes the capability on its last item's line,
/// before a comma after it, so no line is added: here in the file before
/// a module, whose text `lsc fix` splits back out by line counts.
#[test]
fn a_capability_list_across_lines_takes_it_on_its_last_line() {
    let main = "import parts\n\nfn tick[clock]() -> int:\n  clock.nowMs()\n\nfn mid[\n  log\n]() -> int:\n  log(\"m\")\n  tick()\n\nfn top[\n  log,\n]() -> int:\n  log(\"t\")\n  mid()\n\nfn main[log]():\n  log(top() > 0)\n  log(parts.count())\n";
    let parts = "pub fn count() -> int:\n  1\n";
    let dir = workspace("held-capability-lines-module", &[("main.lsc", main), ("parts/parts.lsc", parts)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("fn mid[\n  log\n]", "fn mid[\n  log, clock\n]")
            .replace("fn top[\n  log,\n]", "fn top[\n  log, clock,\n]")
            .replace("fn main[log]()", "fn main[log, clock]()")
    );
    assert_eq!(read(&dir, "parts/parts.lsc"), parts, "the module after it keeps its lines");
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "t\nm\ntrue\n1\n");
}

/// Two items on the last line: the capability goes after the second.
#[test]
fn a_capability_goes_after_two_items_on_the_last_line() {
    let main = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn mid[\n  log, args\n]() -> int:\n  log(args.list().length())\n  tick()\n\nfn main[log, args]():\n  log(mid() > 0)\n";
    let dir = workspace("held-capability-lines-two", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("  log, args\n", "  log, args, clock\n")
            .replace("fn main[log, args]()", "fn main[log, args, clock]()")
    );
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
}

/// `main` with no list gets one, `[clock]`, and its note is printed and
/// written in the log under that edit.
#[test]
fn a_capability_listed_in_main_with_no_list_is_noted_in_the_log() {
    let main = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn main():\n  _ = tick()\n";
    let dir = workspace("held-capability-main", &[("main.lsc", main)]);
    // The log goes at the project's root: a `.git` here makes this folder
    // it, as the method-call test below does, not the repository around
    // the target folder.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    // .cargo/config.toml turns the fix log off for the tests
    // (`LSC_FIX_LOG`): this one reads it, so it turns it back on.
    let fixed = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env_remove("LSC_FIX_LOG")
        .args(["fix", "main.lsc"])
        .output()
        .unwrap();
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main.replace("fn main()", "fn main[clock]()"));
    let note = "note: listed `clock` in `main`: the program now asks for `clock` when it runs";
    assert!(text(&fixed.stderr).contains(&format!("main.lsc:4: {note}")), "{}", text(&fixed.stderr));
    let log = read(&dir, ".lightscript/fix.log");
    assert!(
        log.contains(&format!(
            "main.lsc:4: `fn main():` -> `fn main[clock]():`  [held-capability]\n  {note}"
        )),
        "{log}"
    );
}

/// A function with bounded type parameters takes its list after them.
#[test]
fn a_capability_goes_after_bounded_type_parameters() {
    let main = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn same<E: Equal>(a: E, b: E) -> bool:\n  a == b and tick() > 0\n\nfn main[log]():\n  log(same(1, 1))\n";
    let dir = workspace("held-capability-generic", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("fn same<E: Equal>(", "fn same<E: Equal>[clock](")
            .replace("fn main[log]()", "fn main[log, clock]()")
    );
}

/// A call whose own list leaves the capability out keeps it: that list is
/// what to change, and `lsc fix` lists nothing.
#[test]
fn a_call_with_its_own_list_is_left_as_written() {
    let main = "fn tick[clock, log]() -> int:\n  clock.nowMs()\n\nfn mid[log]() -> int:\n  tick[log]()\n\nfn main[log]():\n  log(mid() > 0)\n";
    let dir = workspace("held-capability-call-list", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(
        read(&dir, "main.lsc").contains("fn mid[log]() -> int:\n  tick[log]()"),
        "{}",
        read(&dir, "main.lsc")
    );
}

/// A function with another error keeps its text but for the capability,
/// and the summary says so (reference, "lsc", item 9.2).
#[test]
fn a_capability_is_listed_in_a_function_set_aside_for_another_error() {
    let main = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn mid(a: int) -> int:\n  y = a + 1\n  tick() + y\n\nfn main[log]():\n  log(mid(1) > 0)\n";
    let dir = workspace("held-capability-aside", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(
        text(&fixed.stderr)
            .contains("but listed 1 capability that a function needs in its declaration there"),
        "{}",
        text(&fixed.stderr)
    );
    assert!(read(&dir, "main.lsc").contains("fn mid[clock](a: int)"), "{}", read(&dir, "main.lsc"));
}

/// `now xs ?= v` on a `mut` binding prints `assign`'s first line, so the same `let-mut` repair
/// (fix_repairs.lsc, `fxReassigned`) declares it `let mut`.
#[test]
fn a_mut_binding_reassigned_with_coalescing_becomes_let_mut() {
    let main =
        "fn main[log]():\n  mut xs: List<int> = []\n  now xs.push(1)\n  now xs ?= [2]\n  log(xs.length())\n";
    let dir = workspace("let-mut-coalesce", &[("main.lsc", main)]);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(text(&check.stderr).contains(REASSIGNED), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main.replace("  mut xs", "  let mut xs"));
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    runs_on_both(&dir, &["main.lsc"], "1\n");
}

/// Each binding error whose first line names a keyword is repaired at the
/// declaration (`binding-keyword`), in the root module and in an imported
/// one, over as many rounds as it takes: `mut` on a scalar becomes `let`,
/// a reassigned plain binding takes `let`, one changed in place takes `mut`
/// or `let mut`, and a name declared twice takes `let` there and `now`
/// here. No line is added, so the module's text is cut back out whole.
#[test]
fn binding_errors_take_the_keyword_they_ask_for() {
    let main = "import parts\n\nfn main[log]():\n  mut asked = false\n  now asked = true\n  left = 3\n  now left = 4\n  xs = [1, 2]\n  now xs[0] = 5\n  let ys = [1]\n  now ys = [2]\n  now ys.push(3)\n  n = 1\n  n = 2\n  log(asked)\n  log(left)\n  log(xs.length())\n  log(ys.length())\n  log(n)\n  log(parts.count())\n";
    let parts = "pub fn count() -> int:\n  let mut c = 0\n  now c = c.add(1, saturate)\n  c\n";
    let dir = workspace("binding-keyword", &[("main.lsc", main), ("parts/parts.lsc", parts)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    let want = main
        .replace("  mut asked", "  let asked")
        .replace("  left = 3", "  let left = 3")
        .replace("  xs = [1, 2]", "  mut xs = [1, 2]")
        .replace("  let ys = [1]", "  let mut ys = [1]")
        .replace("  n = 1\n  n = 2", "  let n = 1\n  now n = 2");
    assert_eq!(after, want);
    assert_eq!(read(&dir, "parts/parts.lsc"), parts.replace("let mut c", "let c"));
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "true\n4\n2\n2\n2\n1\n");
}

/// A parameter reassigned keeps its error: it has no declaration to write
/// a keyword at, and its help names no `lsc fix`.
#[test]
fn a_reassigned_parameter_keeps_its_error() {
    let main = "fn f(n: int) -> int:\n  now n = 2\n  n\n\nfn main[log]():\n  log(f(1))\n";
    let dir = workspace("binding-keyword-param", &[("main.lsc", main)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!text(&check.stderr).contains("lsc fix"), "{}", text(&check.stderr));
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// A binding whose type can't be `mut`, as a `List<int> | null` that is
/// pushed to, keeps its declaration: the error asks for `mut`, but its
/// help names no `lsc fix`, so `lsc fix` writes nothing and stops at once,
/// rather than trading `mut` and `let` round after round.
#[test]
fn a_binding_whose_type_cannot_be_mut_keeps_its_declaration() {
    for (name, decl) in [
        ("binding-keyword-nullable", "  xs: List<int> | null = [5]\n"),
        ("binding-keyword-nullable-let", "  let xs: List<int> | null = [5]\n"),
    ] {
        let main = format!("fn main[log]():\n{decl}  if xs is List<int>:\n    now xs.push(1)\n  log(1)\n");
        let dir = workspace(name, &[("main.lsc", main.as_str())]);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fixed.stderr);
        assert!(!fixed.status.success(), "{name}: {said}");
        // One round: no keyword was written, so none was taken back.
        assert!(!said.contains("binding-keyword"), "{name}: {said}");
        assert_eq!(read(&dir, "main.lsc"), main, "{name}");
    }
}

/// The declaration the repair writes at is the one in scope at the error:
/// an earlier `n = 1` in a sibling `if` block is not the binding a later
/// `for n` or `:=` name reassigns, and a typed second declaration takes no
/// `now`, so each keeps its error and the earlier line is left as written.
#[test]
fn a_sibling_scope_declaration_is_left_as_written() {
    let cases = [
        (
            "binding-keyword-for",
            "fn main[log]():\n  if true:\n    n = 1\n    log(n)\n  for n in [1, 2]:\n    now n = n.add(1, saturate)\n    log(n)\n",
        ),
        (
            "binding-keyword-walrus",
            "fn f() -> int | null:\n  3\n\nfn main[log]():\n  if true:\n    n = 1\n    log(n)\n  if n := f():\n    now n = 4\n    log(n)\n",
        ),
        ("binding-keyword-typed-again", "fn main[log]():\n  n = 1\n  n: int = 2\n  log(n)\n"),
    ];
    for (name, main) in cases {
        let dir = workspace(name, &[("main.lsc", main)]);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fixed.status.success(), "{name}: {}", text(&fixed.stderr));
        assert_eq!(read(&dir, "main.lsc"), main, "{name}");
    }
}

/// Which call a method call of the program's own function means depends
/// on the lsc it was written for: `lsc fix` leaves it and names the two
/// migrations that write the plain call.
#[test]
fn lsc_fix_leaves_a_method_call_of_the_programs_own_function_to_lsc_migrate() {
    let main = "import sets\n\nfn join(xs: List<str>, sep: str) -> str:\n  let out = \"\"\n  for x in xs:\n    now out = out + x + sep\n  out\n\nfn main[log]():\n  words = [\"a\", \"b\"]\n  log(words.join(\"-\"))\n  log(f'${(words).join(\"+\")}')\n  log(sets.sizes())\n";
    let sets = "fn unique(xs: List<int>) -> int: xs.length()\n\npub fn sizes() -> int:\n  xs = [1, 1, 2]\n  xs.unique()\n";
    let dir = workspace("method-call-fix", &[("main.lsc", main), ("sets/sets.lsc", sets)]);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let left = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!left.status.success());
    let stderr = text(&left.stderr);
    assert!(
        stderr.contains("lsc fix: left code for 2 migrations, which only `lsc migrate` rewrites"),
        "{stderr}"
    );
    assert!(stderr.contains("  new-methods-plain-call, since 1f5e44d6 (2026-11-04): "), "{stderr}");
    assert!(stderr.contains("  builtin-methods-win, since unreleased: "), "{stderr}");
    assert!(stderr.contains("run `lsc migrate --from <that lsc> main.lsc`"), "{stderr}");
    assert_eq!(read(&dir, "main.lsc"), main);
    assert_eq!(read(&dir, "sets/sets.lsc"), sets);
}

#[test]
fn a_let_that_keeps_a_search_offset_is_given_its_plain_type() {
    // Since the release after 2026-11 a search's offset is
    // `int in 0..2147483647 | null`, and a `let` with no type keeps that
    // range, so `now at = -1` no longer fits (item 3.1 of
    // docs/upgrading/next/the-checker-proves-more-and-catch-is-new.md).
    // `lsc fix` writes the type the
    // error's help names, in the root module and in another, and in a
    // function it sets aside for another error, which keeps the repair.
    let main = "import util\n\nfn position(s: str, x: str) -> int:\n  let at = s.indexOf(x)\n  if at is null:\n    now at = -1\n  at ?: -1\n\nfn main[log]():\n  words = [\"abc\", \"bcd\"]\n  let found = words.findIndex(w => w == \"zz\")\n  if found is null:\n    now found = -1\n  log(f'${found ?: 0} ${position(\"abc\", \"c\")} ${position(\"abc\", \"z\")}')\n  log(util.last(\"a/b\"))\n";
    let util = "pub fn last(path: str) -> int:\n  let cut = path.lastIndexOf(\"/\")\n  if path.length() > 9:\n    now cut = -2\n  cut ?: -1\n";
    let dir = workspace("let-type", &[("main.lsc", main), ("util/util.lsc", util)]);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let err = text(&check.stderr);
    // The first error of the two modules, whichever the check reaches first.
    assert!(
        err.contains("error: cannot prove that the value fits in `int in 0..2147483647`: it is in -")
            && err.contains("` took the type `int in 0..2147483647 | null` from its first value; to store other values too, write its type, as in `let "),
        "{err}"
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("let at =", "let at: int | null =").replace("let found =", "let found: int | null =")
    );
    assert_eq!(read(&dir, "util/util.lsc"), util.replace("let cut =", "let cut: int | null ="));
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    runs_on_both(&dir, &["main.lsc"], "-1 2 -1\n1\n");
    // In a function with another error, the repair stays and is counted.
    let broken = "fn broken() -> int:\n  let at = \"ab\".indexOf(\"b\")\n  now at = -1\n  x: int = \"text\"\n  x\n\nfn main[log]():\n  log(1)\n";
    let dir = workspace("let-type-aside", &[("main.lsc", broken)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("main.lsc:4:12: error: expected `int`, found `str`\n"), "{err}");
    assert!(err.contains("but wrote the type of 1 `let` binding there,"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), broken.replace("let at =", "let at: int | null ="));
}

#[test]
fn a_function_with_an_error_keeps_its_text_and_the_rest_is_fixed() {
    let main = "import util\n\nfn broken[proc]() -> int:\n  x: int = \"text\"\n  proc.pid()\n\nfn main[log, proc]():\n  log(proc.pid() > 0)\n  log(util.twice(4))\n";
    let util = "pub fn twice(n: int) -> int:\n  mut ys: List<int> = [n]\n  now ys = [n, n]\n  ys.length()\n";
    let dir = workspace("set-aside", &[("main.lsc", main), ("util/util.lsc", util)]);
    let check = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert_eq!(check.status.code(), Some(1));
    let err = text(&check.stderr);
    assert!(err.contains("main.lsc: would fix\n") && err.contains("util/util.lsc: would fix\n"), "{err}");
    assert!(err.contains("main.lsc:4:12: error: expected `int`, found `str`\n"), "{err}");
    assert!(
        err.contains("lsc fix: 1 function has an error that lsc fix does not repair, so it would rewrite no old spelling in it and would fix the rest; fix the errors above, then run `lsc fix` again\n"),
        "{err}"
    );
    assert_eq!(read(&dir, "main.lsc"), main, "--check writes nothing");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("main.lsc:4:12: error: expected `int`, found `str`\n"), "{err}");
    assert!(err.contains("so it rewrote no old spelling in it and fixed the rest"), "{err}");
    // `broken` keeps its text, its `proc.pid()` too; `main` is fixed.
    assert_eq!(read(&dir, "main.lsc"), main.replace("log(proc.pid() > 0)", "log(proc.selfPid() > 0)"));
    assert_eq!(read(&dir, "util/util.lsc"), util.replace("  mut ys", "  let mut ys"));
    // `--fmt` formats no file of a program that does not build.
    let fmt = lsc(&dir, &["fix", "--fmt", "main.lsc"]);
    assert_eq!(fmt.status.code(), Some(1));
    assert!(text(&fmt.stderr).contains(", and formats no file until it builds;"), "{}", text(&fmt.stderr));
    // Once the error is fixed, a second run fixes the rest.
    std::fs::write(dir.join("main.lsc"), read(&dir, "main.lsc").replace("x: int = \"text\"", "x: int = 1"))
        .unwrap();
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(!read(&dir, "main.lsc").contains("proc.pid()"));
    runs_on_both(&dir, &["main.lsc"], "true\n2\n");
}

#[test]
fn an_error_outside_any_function_body_changes_no_file() {
    let main = "import util\n\nstruct S:\n  n: Missing\n\nfn main[log, proc](): log(proc.pid() > 0)\n";
    let util = "pub fn f() -> int:\n  mut ys: List<int> = []\n  now ys = [1]\n  ys.length()\n";
    let dir = workspace("declaration", &[("main.lsc", main), ("util/util.lsc", util)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1));
    assert!(text(&fixed.stderr).contains("Missing"), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
    assert_eq!(read(&dir, "util/util.lsc"), util);
}

#[test]
fn a_plain_call_is_made_only_where_it_keeps_a_meaning() {
    // `List.get` was built in at every supported pin (probes f3 and f4), and `first(xs)` would not check.
    // The program's `get` and `first` take a `Config`, not the List, so each call is the List's built-in
    // method (a `fn get` beside `xs.get(0)`): it keeps its text with no error, and lsc fix fixes the rest.
    let main = "struct Config:\n  name: str\n\nfn get(c: Config, key: str) -> str:\n  c.name + key\n\nfn first(c: Config) -> str:\n  c.name\n\nfn ids[proc]() -> int:\n  xs = [1, 2, 3]\n  mut seen = [0]\n  now seen = [1]\n  n = xs.get(0) ?: 0\n  n.add(seen.length(), saturate).add(proc.pid(), saturate)\n\nfn names() -> int:\n  xs = [1, 2]\n  xs.first() ?: 0\n\nfn main[log, proc]():\n  log(ids())\n  log(names())\n  log(proc.pid() > 0)\n";
    let dir = workspace("plain-call-refused", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(!err.contains("error"), "{err}");
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("  mut seen", "  let mut seen").replace("proc.pid()", "proc.selfPid()")
    );
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
}

/// A normal function whose last parameter is a function type (a block
/// function) set aside by `lsc fix` for an unfixable error in its body is
/// NOT an `@extern` function: `lsc fix` must not abort with
/// "an `@extern` function cannot take a block" and must still persist its
/// valid edits elsewhere, including when callers call the set-aside block
/// function with either a trailing block or a regular function argument.
#[test]
fn a_block_function_set_aside_does_not_fail_as_extern() {
    let with_trailing = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn helper() -> int:\n  tick()\n\nfn wakeAskAct(a: str, probe: (str, str) -> str) -> str:\n  bad: int = \"text\"\n  probe(a, bad.text())\n\nfn caller() -> str:\n  wakeAskAct(\"hi\"): (x, y) => x + y\n\nfn main[log]():\n  log(helper() > 0)\n  log(caller())\n";
    let dir = workspace("set-aside-block-trailing", &[("main.lsc", with_trailing)]);
    let fixed = lsc(&dir, &["fix", "--errors-only", "--root-only", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert!(!err.contains("an `@extern` function cannot take a block"), "{err}");
    assert!(err.contains("main.lsc:8:14: error: expected `int`, found `str`\n"), "{err}");
    assert!(err.contains("1 function has an error that lsc fix does not repair"), "{err}");
    let after = read(&dir, "main.lsc");
    assert_eq!(
        after,
        with_trailing
            .replace("fn helper() -> int:", "fn helper[clock]() -> int:")
            .replace("fn main[log]():", "fn main[log, clock]():"),
        "{after}"
    );

    // Calling the set-aside block function with a regular function argument
    // instead of a trailing block still gives the normal block-call error
    // without crashing or reporting the spurious `@extern` diagnostic, and
    // persists valid edits in other functions.
    let with_arg = "fn tick[clock]() -> int:\n  clock.nowMs()\n\nfn helper() -> int:\n  tick()\n\nfn wakeAskAct(a: str, probe: (str, str) -> str) -> str:\n  bad: int = \"text\"\n  probe(a, bad.text())\n\nfn badCaller() -> str:\n  wakeAskAct(\"hi\", (x, y) => x + y)\n\nfn main[log]():\n  log(helper() > 0)\n  log(badCaller())\n";
    let dir = workspace("set-aside-block-arg", &[("main.lsc", with_arg)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert!(!err.contains("an `@extern` function cannot take a block"), "{err}");
    assert!(err.contains("`wakeAskAct` takes a block after its call"), "{err}");
    assert!(err.contains("expected `int`, found `str`"), "{err}");
    let after = read(&dir, "main.lsc");
    assert_eq!(
        after,
        with_arg
            .replace("fn helper() -> int:", "fn helper[clock]() -> int:")
            .replace("fn main[log]():", "fn main[log, clock]():"),
        "{after}"
    );
}

/// A genuine `@extern` function with a trailing function parameter is still
/// refused with the `@extern` block error.
#[test]
fn a_genuine_extern_function_still_cannot_take_a_block() {
    let unit = "@extern(\"lsc.probe\")\nfn probe(a: int, body: (int) -> int) -> int\n";
    let dir = workspace("extern-block", &[("runtime/extern_block.lsc", unit)]);
    let checked = lsc(&dir, &["--check-unit", "runtime/extern_block.lsc"]);
    let err = text(&checked.stderr);
    assert!(!checked.status.success(), "{err}");
    assert!(
        err.contains("an `@extern` function cannot take a block: a block runs in its function's body"),
        "{err}"
    );
}

#[test]
fn a_library_is_checked_as_a_program_that_imports_it_checks_it() {
    // lsc-sqlite's `disk/disk.lsc:704`: in `pub fn vacuumInto(mut db:
    // api.Database, ...)`, `db.vacuumInto(into)` calls `Database`'s method,
    // as in every program that imports the library, where the linker makes
    // a method call of the library's own function only when no type has a
    // method of that name. `lsc fix disk` refused it as "both a method of
    // `sqlite/api.Database` and a function in scope", as if the library were
    // a program's root module.
    let store = "pub struct Db:\n  n: int in 0..10\n\n  fn size(self) -> int in 0..10:\n    self.n\n\npub fn make() -> Db:\n  Db(n: 2)\n\npub fn size(db: Db) -> int in 0..11:\n  db.size() + 1\n\npub fn twice(n: int in 0..100) -> int in 0..200:\n  n.double()\n\nfn double(n: int in 0..100) -> int in 0..200:\n  n + n\n\npub fn id[proc]() -> int:\n  proc.pid()\n";
    let main = "import store\n\nfn main[log, proc]():\n  log(store.size(store.make()))\n  log(store.twice(4))\n  log(store.id() > 0)\n";
    let dir = workspace("library-as-dependency", &[("main.lsc", main), ("store/store.lsc", store)]);
    let fixed = lsc(&dir, &["fix", "store"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "store/store.lsc"), store.replace("proc.pid()", "proc.selfPid()"));
    runs_on_both(&dir, &["--dev", "main.lsc"], "3\n8\ntrue\n");
}

/// `fxLetMut` declares `let mut` at the last `mut` declaration of the name before the error, with
/// no scope check. The checker refuses a `mut` binding of a name that an enclosing block already
/// declares, in a block or a block call alike ("already declared"), so the last such declaration
/// before the error is always the one in scope. These pin that: a declaration in an earlier sibling
/// block is passed over for the one in scope, each sibling block's own is taken, and a shadowing
/// one leaves the function as it is.
#[test]
fn a_reassigned_mut_binding_takes_let_mut_at_the_declaration_in_scope() {
    let siblings = "fn main[log]():\n  for i in [1]:\n    mut ys = [2]\n    now ys.push(i)\n  mut ys = [1]\n  now ys.push(1)\n  if true:\n    mut xs = [4]\n    now xs.push(5)\n  now ys = [3]\n  log(ys.length())\n";
    let dir = workspace("let-mut-siblings", &[("main.lsc", siblings)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    // The outer `ys` at line 5, not the earlier block's at line 3.
    assert_eq!(read(&dir, "main.lsc"), siblings.replace("\n  mut ys", "\n  let mut ys"));
    runs_on_both(&dir, &["main.lsc"], "1\n");

    let own_blocks = "fn main[log]():\n  if true:\n    mut xs = [1]\n    now xs.push(1)\n    now xs = [3]\n    log(xs.length())\n  for i in [1]:\n    mut xs = [2]\n    now xs.push(i)\n    now xs = [4]\n    log(xs.length())\n";
    let dir = workspace("let-mut-own-blocks", &[("main.lsc", own_blocks)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), own_blocks.replace("    mut xs", "    let mut xs"));
    runs_on_both(&dir, &["main.lsc"], "1\n1\n");

    let shadowed = "fn main[log]():\n  mut xs = [1]\n  now xs.push(1)\n  for i in [1]:\n    mut xs = [2]\n    now xs.push(i)\n  now xs = [3]\n  log(xs.length())\n";
    let dir = workspace("let-mut-shadowed", &[("main.lsc", shadowed)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success());
    assert!(
        text(&fixed.stderr).contains("main.lsc:5:9: error: `xs` is already declared as a `mut` binding"),
        "{}",
        text(&fixed.stderr)
    );
    assert_eq!(read(&dir, "main.lsc"), shadowed);
}

/// A name wait-bound twice, as tests that wait for the tracker's lock twice under one name do (a
/// survey, Nov 23: 21 such errors in six days, none repaired): where the second wait's value has
/// the first binding's type, the check says `lsc fix` makes the edit, and `lsc fix` writes `let` at
/// the first and `now free <= ...` at the second. Where the types differ, a reassignment would only
/// trade one error for another: the error, and the file, stay as they were.
#[test]
fn a_name_wait_bound_twice_is_reassigned_where_the_types_match() {
    let main = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn main[clock, log]():\n  free <= get[clock]()\n  log(f'${free}')\n  free <= get[clock]()\n  log(f'${free}')\n";
    let dir = workspace("rebind-wait", &[("main.lsc", main)]);
    let checked = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&checked.stderr);
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    assert!(
        said.contains(
            "help: `free` is declared at line 6: write `let` before `free` there, and `now free <= ...` here"
        ),
        "{said}"
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let want = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn main[clock, log]():\n  let free <= get[clock]()\n  log(f'${free}')\n  now free <= get[clock]()\n  log(f'${free}')\n";
    assert_eq!(read(&dir, "main.lsc"), want);
    let again = lsc(&dir, &["check", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));

    // The real shape: a lock waited for twice, its union narrowed with `is`
    // and closed with `now` (a test tracker's `wfree`).
    let lock = "fn take[fs](path: str) -> FileLock | IoError | null:\n  r <= fs.tryLock(path)\n  r\n\nfn main[fs, log]():\n  free <= take[fs](\"x.flock\")\n  if free is FileLock: now free.close()\n  free <= take[fs](\"x.flock\")\n  if free is FileLock: now free.close()\n  log(\"done\")\n";
    let dir = workspace("rebind-wait-lock", &[("main.lsc", lock)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        lock.replacen("  free <= take", "  let free <= take", 1).replacen(
            "\n  free <= take",
            "\n  now free <= take",
            1
        )
    );
    let again = lsc(&dir, &["check", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));

    // A closure that reads the name: after `let`, it could capture only a
    // constant, so the error stays as it was and the file is left.
    let closure = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn main[clock, log]():\n  free <= get[clock]()\n  show = => free\n  free <= get[clock]()\n  log(f'${show()}')\n";
    let dir = workspace("rebind-wait-closure", &[("main.lsc", closure)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(
        said.contains(
            "main.lsc:8:3: error: `free` is already declared, so `free <= ...` cannot bind it again"
        ),
        "{said}"
    );
    assert!(!said.contains("lsc fix"), "{said}");
    lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(read(&dir, "main.lsc"), closure);

    // A call's trailing block sees the caller's bindings directly, so a
    // second wait in one is repaired as anywhere else: `now free <= ...`
    // there reassigns the caller's `free`.
    let held = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn each(xs: List<int>, f: (int) -> int) -> int:\n  f(xs.get(0) ?: 0)\n\nfn main[clock, log]():\n  free <= get[clock]()\n  n = each([1]): k =>\n    free <= get[clock]()\n    k\n  log(f'${free} ${n}')\n";
    let dir = workspace("rebind-wait-block", &[("main.lsc", held)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(said.lines().next().unwrap_or("").ends_with("repairs this error"), "{said}");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    assert!(after.contains("\n  let free <= get[clock]()\n"), "{after}");
    assert!(after.contains("\n    now free <= get[clock]()\n"), "{after}");
    let again = lsc(&dir, &["check", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));

    // A `=>` closure whose bracketed call block holds the second wait, and
    // reads the name nowhere else: `now free <= ...` there
    // would be a capture of a mutable binding, so the error stays.
    let bracketed = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn each(xs: List<int>, f: (int) -> int) -> int:\n  f(xs.get(0) ?: 0)\n\nfn run(n: int) -> int:\n  n\n\nfn main[clock, log]():\n  free <= get[clock]()\n  later = => run(each([1]): k => free <= get[clock]())\n  log(f'${free} ${later()}')\n";
    let dir = workspace("rebind-wait-bracketed", &[("main.lsc", bracketed)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(
        said.contains(
            "main.lsc:13:34: error: `free` is already declared, so `free <= ...` cannot bind it again"
        ),
        "{said}"
    );
    assert!(!said.contains("lsc fix"), "{said}");
    lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(read(&dir, "main.lsc"), bracketed);

    // A service method is found as a function is (`checkedFunction`), so
    // the repair is offered there too.
    let service = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nservice Box:\n  fn twice[clock]() -> int:\n    free <= get[clock]()\n    free <= get[clock]()\n    free\n\nfn main[clock, log]():\n  b = Box()\n  n <= b.twice[clock]()\n  log(f'${n}')\n";
    let dir = workspace("rebind-wait-service", &[("main.lsc", service)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(
        said.contains(
            "help: `free` is declared at line 7: write `let` before `free` there, and `now free <= ...` here"
        ),
        "{said}"
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    assert!(after.contains("    let free <= get[clock]()\n    now free <= get[clock]()\n"), "{after}");

    let mismatched = "fn get[clock]() -> int:\n  await clock.sleepMs(0)\n  clock.monoMs()\n\nfn name[clock]() -> str:\n  await clock.sleepMs(0)\n  f'${clock.monoMs()}'\n\nfn main[clock, log]():\n  free <= get[clock]()\n  log(f'${free}')\n  free <= name[clock]()\n  log(free)\n";
    let dir = workspace("rebind-wait-types", &[("main.lsc", mismatched)]);
    let said = text(&lsc(&dir, &["check", "main.lsc"]).stderr);
    assert!(
        said.contains(
            "main.lsc:12:3: error: `free` is already declared, so `free <= ...` cannot bind it again"
        ),
        "{said}"
    );
    assert!(!said.contains("lsc fix"), "{said}");
    lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(read(&dir, "main.lsc"), mismatched);
}
