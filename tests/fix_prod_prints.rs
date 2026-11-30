//! A failed prod build's own fix rewrites `print(x)` as `_ <= log.out(x)`
//! for a number, a bool or a string, the edit `lsc fix --prod` makes
//! (compiler/lsc2/fix_on_build.lsc, `fixProdPrintsIn`; fix_prod.lsc,
//! `FixRules.prod_prints`; the maintainers, Nov 27 2026, from a Qwen
//! tuning run on lsc 5a0b3e18). The maintainers' condition: for each of the three types,
//! the program run as `--dev` with `print(x)` and the rewritten program run
//! as a prod build write byte-identical standard output and exit with the
//! same status. A `print` of any other value stays the build's error.
//!
//! As in tests/fix_on_build.rs, each child runs with every CI variable and
//! `LSC_FIX` removed (the repo's tests set `LSC_FIX=off`), then the ones it
//! tests set back, in a fresh copy with a `.git` of its own.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The variables that turn the build's fix off or say a CI or one of our
/// runners runs it (fix_on_build.lsc, `fixInCi`), and the dry fix's switch.
const CI_VARIABLES: [&str; 11] = [
    "CI",
    "JENKINS_URL",
    "TF_BUILD",
    "TEAMCITY_VERSION",
    "LSC_FIX",
    "USER",
    "MAC_CI_SANDBOX",
    "PICK_HOST",
    "LSC_RESERVED_HOST",
    "LSC_STRICT_RUNNER",
    "LSC_FIX_VERIFY",
];

/// What a run that tests the fix's rewrite sets: a failed `lsc run` fixes
/// a copy and leaves the source as it was, unless `LSC_FIX_RUN_WRITES=on`
/// (fix_on_build.lsc, `fixRunInCopy`), which these runs set to read the
/// source the fix wrote.
const WRITES: &[(&str, &str)] = &[("LSC_FIX_RUN_WRITES", "on")];

fn lsc(dir: &Path, args: &[&str], set: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(args);
    for name in CI_VARIABLES {
        command.env_remove(name);
    }
    for (name, value) in set {
        command.env(name, value);
    }
    command.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn said(out: &Output) -> String {
    format!("status {:?}\nstdout:\n{}\nstderr:\n{}", out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// A fresh directory holding `source` as `main.lsc`, with a `.git`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-prod-prints")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// One program per type, each printing from `main` and from a function
/// `main` calls (whose `print` becomes a `log.out` that waits, so the fix's
/// second pass gives the call its wait and the functions `log`), and each
/// exiting with a status of its own.
const CASES: [(&str, &str); 5] = [
    (
        "str",
        "fn shout(s: str):\n  print(s.upper())\n\nfn main() -> int in 0..255:\n  s = \"héllo, wörld\\t!\"\n  print(s)\n  print(\"\")\n  shout(\"quiet\")\n  4\n",
    ),
    (
        "int",
        "fn twice(n: int in 0..1000):\n  print(n * 2)\n\nfn main() -> int in 0..255:\n  n = 42\n  print(n)\n  print(0)\n  twice(21)\n  0\n",
    ),
    (
        "negative-int",
        "fn show(n: int in -1000..1000):\n  print(n)\n\nfn main() -> int in 0..255:\n  n = -7\n  print(n)\n  print(-9223372036854775807)\n  show(-1000)\n  2\n",
    ),
    (
        "bool",
        "fn both(a: bool):\n  print(not a)\n\nfn main() -> int in 0..255:\n  yes = 1 < 2\n  print(yes)\n  print(false)\n  both(true)\n  1\n",
    ),
    (
        // `fxLogged` takes float32 and float64 too: whole, fractional,
        // large, negative, negative zero, NaN, infinity and a float32.
        "float",
        "fn half(x: float64):\n  print(x / 2.0)\n\nfn main() -> int in 0..255:\n  print(1.0)\n  print(0.1)\n  print(1e21)\n  print(-2.5)\n  print(-0.0)\n  z = 0.0\n  print(z / z)\n  big = 1e300\n  print(big * big)\n  f: float32 = 0.1\n  print(f)\n  half(3.0)\n  5\n",
    ),
];

/// For each type: the dev run of `print(x)`, then a prod `lsc run`, which
/// fails on `print`, fixes and runs the rewritten program, then that
/// program run again as written: the same standard output, byte for byte,
/// and the same status each time.
#[test]
fn a_prod_run_rewrites_print_and_writes_what_the_dev_run_wrote() {
    let mut failures = Vec::new();
    for (name, source) in CASES {
        let dir = workspace(name, source);
        let dev = lsc(&dir, &["run", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
        if text(&dev.stdout).is_empty() {
            failures.push(format!("{name}: the dev run wrote nothing: {}", said(&dev)));
            continue;
        }
        let prod = lsc(&dir, &["run", "main.lsc"], WRITES);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if fixed.contains("print(") || !fixed.contains("_ <= log.out(") {
            failures.push(format!("{name}: rewrote\n{fixed}\nrun said {}", said(&prod)));
            continue;
        }
        if !text(&prod.stderr).contains("prod-print at") {
            failures.push(format!("{name}: the fix names no prod-print edit: {}", said(&prod)));
        }
        if prod.stdout != dev.stdout || prod.status.code() != dev.status.code() {
            failures.push(format!("{name}: dev {}\nprod after its fix {}", said(&dev), said(&prod)));
        }
        let again = lsc(&dir, &["run", "main.lsc"], &[("LSC_FIX", "off")]);
        if again.stdout != dev.stdout || again.status.code() != dev.status.code() {
            failures.push(format!("{name}: dev {}\nthe rewritten program {}", said(&dev), said(&again)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A prod `lsc build` fixes the same way and exits 3, as any build that
/// passed only after its fix does; the binary writes what the dev run
/// wrote.
#[test]
fn a_prod_build_rewrites_print_and_exits_3() {
    let (name, source) = CASES[1];
    let dir = workspace(name, source);
    let dev = lsc(&dir, &["run", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert_eq!(build.status.code(), Some(3), "{}", said(&build));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert_eq!(text(&ran.stdout), text(&dev.stdout));
    assert_eq!(ran.status.code(), dev.status.code());
}

/// A prod build whose first failure is another error that stops the check
/// before `print`'s refusal (here a write without `now`): its fix runs with
/// `--prod-prints` all the same, so it writes the `now` and the `log.out`,
/// and the build passes, exiting 3. Before, the refusal showed only in the
/// build after the fix and stayed its error (lsc-tune's batch on e1d10ebc,
/// Nov 28 2026: 25 rows). A `--dev` build of it keeps its `print`.
#[test]
fn a_prod_build_rewrites_print_behind_another_error() {
    let source = "fn main():\n  mut xs = [1, 2]\n  xs[0] = 5\n  print(xs[0])\n";
    let dir = workspace("behind", source);
    let first = lsc(&dir, &["check", "--no-fix", "main.lsc"], &[]);
    assert!(!text(&first.stderr).contains("`print` is for dev builds"), "{}", said(&first));
    let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert_eq!(build.status.code(), Some(3), "{}", said(&build));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("now xs[0] = 5") && fixed.contains("_ <= log.out(xs[0])"), "{fixed}");
    // The command it names makes the rewrite it lists (`fixShownOf`).
    assert!(
        text(&build.stderr)
            .contains("`lsc fix --errors-only --automatic --root-only --prod-prints main.lsc`"),
        "{}",
        said(&build)
    );
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert_eq!(text(&ran.stdout), "5\n");

    let dir = workspace("behind-check", source);
    let check = lsc(&dir, &["check", "main.lsc"], &[]);
    assert_eq!(check.status.code(), Some(3), "{}", said(&check));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("_ <= log.out(xs[0])"), "{fixed}");

    // `lsc run` and `check --each` pass it the same way (run.lsc,
    // check_each.lsc).
    let dir = workspace("behind-run", source);
    let run = lsc(&dir, &["run", "main.lsc"], WRITES);
    assert_eq!(text(&run.stdout), "5\n", "{}", said(&run));
    assert!(
        text(&run.stderr).contains("`lsc fix --errors-only --automatic --root-only --prod-prints main.lsc`"),
        "{}",
        said(&run)
    );
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("_ <= log.out(xs[0])"), "{fixed}");

    let dir = workspace("behind-each", source);
    std::fs::write(dir.join("other.lsc"), source).unwrap();
    let each = lsc(&dir, &["check", "--each", "main.lsc", "other.lsc"], &[]);
    assert_eq!(each.status.code(), Some(3), "{}", said(&each));
    for file in ["main.lsc", "other.lsc"] {
        let fixed = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(fixed.contains("_ <= log.out(xs[0])"), "{file}:\n{fixed}");
    }

    // A native `--target` is a prod build too (`fixIsProd`).
    let dir = workspace("behind-target", source);
    let native = if cfg!(target_os = "macos") {
        "arm64-macos"
    } else if cfg!(target_arch = "aarch64") {
        "arm64-linux"
    } else {
        "x86_64-linux"
    };
    let target = lsc(&dir, &["build", "--target", native, "main.lsc", "-o", "main"], &[]);
    assert_eq!(target.status.code(), Some(3), "{}", said(&target));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("_ <= log.out(xs[0])"), "{fixed}");

    let dir = workspace("behind-dev", source);
    let dev = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"], &[]);
    assert_eq!(dev.status.code(), Some(3), "{}", said(&dev));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("now xs[0] = 5") && fixed.contains("print(xs[0])"), "{fixed}");
}

/// A prod build whose only error shown is `print`'s refusal, with another
/// error behind it that no prod build shows (an always-false `==` in
/// another function): the build prints the dev check's error after the
/// refusal, and `LSC_PRINT_NEXT=off` prints the refusal alone. The refusal
/// stays the error and the exit status (print_next.lsc; lsc-tune's
/// new/group-by-ext, Nov 28 2026).
#[test]
fn a_print_refusal_shows_the_errors_behind_it() {
    let source = "fn main():\n  print(f(\"a.b\"))\n\nfn f(name: str) -> int:\n  at = name.lastIndexOf(\".\")\n  if at == -1:\n    return 0\n  1\n";
    let dir = workspace("behind-other", source);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    let refused = err.find("`print` is for dev builds").expect(&err);
    let behind = err.find("the errors behind it:").expect(&err);
    assert!(refused < behind, "{err}");
    assert!(err[behind..].contains("main.lsc:6:"), "{err}");

    let off =
        lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off"), ("LSC_PRINT_NEXT", "off")]);
    assert!(!text(&off.stderr).contains("the errors behind it"), "{}", said(&off));

    let dir = workspace("behind-none", "fn main():\n  print(\"hi\")\n");
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
    assert!(text(&out.stderr).contains("the rest of the program checks"), "{}", said(&out));
}

/// Where the build's own fix ran with `--prod-prints` and took its rewrite
/// back, because another error it does not repair remains, that error
/// leads: the build prints the dev check's errors first, then the
/// refusal, then a line that the fix rewrites the `print`s once the errors
/// above are fixed, and its `ran` line names `--prod-prints` (in a model
/// eval batch, 10 of 19 next attempts took out every `print` and left the
/// real error). Both where the fix
/// wrote another edit and where it wrote none; and a `check` the same.
/// Where the dev check passes, as for a `print` of a List, the refusal
/// still leads, and no line says the fix rewrites it.
#[test]
fn the_errors_behind_a_taken_back_print_rewrite_lead() {
    let waits = "once the errors above are fixed, the build's fix rewrites each `print`";
    let edited = "fn main() -> int in 0..255:\n  print(3)\n  x = 1\n  x = 2\n  print(x)\n  0\n\nfn other() -> int:\n  \"a\"\n";
    let none = "fn main() -> int in 0..255:\n  print(3)\n  0\n\nfn other() -> int:\n  \"a\"\n";
    for (name, source, line) in [("first-edited", edited, "main.lsc:9:"), ("first-none", none, "main.lsc:6:")]
    {
        let dir = workspace(name, source);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let other = err.find(line).expect(&err);
        let refused = err.find("`print` is for dev builds").expect(&err);
        let after = err.find(waits).expect(&err);
        assert!(other < refused && refused < after, "{name}: {err}");
        assert_eq!(err.matches(line).count(), 1, "{name}: the error prints once: {err}");
        assert!(!err.contains("the errors behind it"), "{name}: {err}");
        assert!(err.contains("--prod-prints main.lsc`"), "{name}: {err}");
    }

    let check_waits = "once the errors above are fixed, the check's fix rewrites each `print`";
    for (name, source, line) in
        [("first-check-edited", edited, "main.lsc:9:"), ("first-check-none", none, "main.lsc:6:")]
    {
        let dir = workspace(name, source);
        let out = lsc(&dir, &["check", "main.lsc"], &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let other = err.find(line).expect(&err);
        let refused = err.find("`print` is for dev builds").expect(&err);
        let after = err.find(check_waits).expect(&err);
        assert!(other < refused && refused < after, "{name}: {err}");
        assert_eq!(err.matches(line).count(), 1, "{name}: the error prints once: {err}");
        assert!(!err.contains("the errors behind it"), "{name}: {err}");
        assert!(err.contains("--prod-prints main.lsc`"), "{name}: {err}");
    }

    // `LSC_PRINT_NEXT=off` keeps the refusal first and alone.
    let dir = workspace("first-off", edited);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_PRINT_NEXT", "off")]);
    let err = text(&out.stderr);
    assert!(!err.contains(waits), "{err}");
    assert!(
        !err.contains("main.lsc:9:") || err.find("main.lsc:9:") > err.find("`print` is for dev builds"),
        "{err}"
    );

    let dir = workspace("first-list", "fn main() -> int in 0..255:\n  print([1, 2])\n  print(3)\n  0\n");
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    let refused = err.find("`print` is for dev builds").expect(&err);
    let checks = err.find("the rest of the program checks").expect(&err);
    assert!(refused < checks, "{err}");
    assert!(!err.contains(waits), "{err}");
}

/// A `print` of a List stays the prod build's error: the fix rewrites the
/// `print` of the int beside it and leaves the List's, and the build fails
/// on it. Where the fix is off (here `--no-fix`), nothing is written.
#[test]
fn a_print_of_another_value_stays_the_prod_builds_error() {
    let source = "fn main() -> int in 0..255:\n  print([1, 2])\n  print(3)\n  0\n";
    let dir = workspace("list", source);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(text(&out.stderr).contains("`print` is for dev builds"), "{}", said(&out));
    assert!(fixed.contains("print([1, 2])") && fixed.contains("_ <= log.out(3)"), "{fixed}");

    let dir = workspace("no-fix", source);
    let out = lsc(&dir, &["build", "--no-fix", "main.lsc", "-o", "main"], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// A dev build never rewrites `print`: it passes, and no fix runs.
#[test]
fn a_dev_build_keeps_print() {
    let (name, source) = CASES[0];
    let dir = workspace(name, source);
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// `lsc fix --prod-prints` without `--errors-only` is refused: it is the
/// build's own flag, and `lsc fix --prod` rewrites every `print`.
#[test]
fn prod_prints_goes_only_with_errors_only() {
    let (_, source) = CASES[1];
    let dir = workspace("refused", source);
    let out = lsc(&dir, &["fix", "--prod-prints", "main.lsc"], &[]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(text(&out.stderr).contains("`--prod-prints` goes with `--errors-only`"), "{}", said(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// Where the rewritten program does not check, the build's fix keeps the
/// text from before the rewrite, and its other repairs: here `other` has
/// an error no rule repairs, so it is set aside, and `main`'s `log.out`
/// would need a `log` that a fix with a function set aside does not add.
/// The reassignment in `main`, which `--errors-only` repairs, is written;
/// every `print` stays; nothing names a `prod-print` edit (with the log
/// off, each edit goes to standard error). Without the take-back
/// (fix.lsc, `fxLonePass`) the fix ends on the rewritten program's error
/// and writes nothing, so the reassignment's assertion fails.
#[test]
fn a_rewrite_that_does_not_check_is_taken_back() {
    let source = "fn main() -> int in 0..255:\n  print(3)\n  x = 1\n  x = 2\n  print(x)\n  0\n\nfn other() -> int:\n  \"a\"\n";
    let dir = workspace("taken-back", source);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX_LOG", "off")]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(text(&out.stderr).contains("made these edits"), "the fix did not run: {}", said(&out));
    assert!(!text(&out.stderr).contains("prod-print at"), "{}", said(&out));
    let expected = source.replace("  x = 1\n", "  let x = 1\n").replace("  x = 2\n", "  now x = 2\n");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected, "{}", said(&out));
}

/// The same in a program of two modules (fix_sources.lsc): a function set
/// aside in `util`, a `print` in each file and a reassignment in `main`.
/// The reassignment is written, both `print`s stay, and nothing names a
/// `prod-print` edit; without the take-back the fix writes nothing.
#[test]
fn a_rewrite_that_does_not_check_is_taken_back_in_a_program_of_modules() {
    let main = "import util\n\nfn main() -> int in 0..255:\n  print(util.twice(2))\n  x = 1\n  x = 2\n  util.show(x > 1)\n  0\n";
    let util = "pub fn twice(n: int in 0..100) -> int:\n  n * 2\n\npub fn show(b: bool):\n  print(b)\n\nfn broken() -> int:\n  \"a\"\n";
    let dir = workspace("taken-back-modules", main);
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/util.lsc"), util).unwrap();
    let out = lsc(&dir, &["build", ".", "-o", "main"], &[("LSC_FIX_LOG", "off")]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(text(&out.stderr).contains("made these edits"), "the fix did not run: {}", said(&out));
    assert!(!text(&out.stderr).contains("prod-print at"), "{}", said(&out));
    let expected = main.replace("  x = 1\n", "  let x = 1\n").replace("  x = 2\n", "  now x = 2\n");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected, "{}", said(&out));
    assert_eq!(std::fs::read_to_string(dir.join("util/util.lsc")).unwrap(), util, "{}", said(&out));
}

/// A program of two modules: the build's fix rewrites the `print`s of both
/// files, with the waits and the `log` the change needs, and the prod run
/// writes what the dev run wrote.
#[test]
fn a_program_of_modules_rewrites_print_in_each_file() {
    let dir = workspace(
        "modules",
        "import util\n\nfn main() -> int in 0..255:\n  print(util.twice(4))\n  util.show(true)\n  6\n",
    );
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(
        dir.join("util/util.lsc"),
        "pub fn twice(n: int in 0..100) -> int:\n  n * 2\n\npub fn show(b: bool):\n  print(not b)\n",
    )
    .unwrap();
    let dev = lsc(&dir, &["run", "--dev", "."], &[("LSC_FIX", "off")]);
    assert_eq!(text(&dev.stdout), "8\nfalse\n", "{}", said(&dev));
    let prod = lsc(&dir, &["run", "."], WRITES);
    for file in ["main.lsc", "util/util.lsc"] {
        let fixed = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(
            !fixed.contains("print(") && fixed.contains("_ <= log.out("),
            "{file}:\n{fixed}\n{}",
            said(&prod)
        );
    }
    assert_eq!(prod.stdout, dev.stdout, "{}", said(&prod));
    assert_eq!(prod.status.code(), dev.status.code(), "{}", said(&prod));
}

/// A prod `lsc check` fixes the same way and exits 3; so does `lsc check
/// --each`, file by file.
#[test]
fn a_prod_check_rewrites_print_and_exits_3() {
    let (name, source) = CASES[2];
    let dir = workspace(name, source);
    let out = lsc(&dir, &["check", "main.lsc"], &[]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(!fixed.contains("print(") && fixed.contains("_ <= log.out("), "{fixed}");

    let dir = workspace("each", source);
    std::fs::write(dir.join("other.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc", "other.lsc", "--each"], &[]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    for file in ["main.lsc", "other.lsc"] {
        let fixed = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(!fixed.contains("print(") && fixed.contains("_ <= log.out("), "{file}:\n{fixed}");
    }
}

/// The take-back in a program of modules with one file of its own: a
/// folder build (`lsc build .`) of the lone take-back program goes through
/// fix_sources.lsc's pass, not `fxLonePass`. The reassignment is written,
/// both `print`s stay, and nothing names a `prod-print` edit; without the
/// take-back there the fix writes nothing.
#[test]
fn a_rewrite_that_does_not_check_is_taken_back_in_a_folder_build() {
    let source = "fn main() -> int in 0..255:\n  print(3)\n  x = 1\n  x = 2\n  print(x)\n  0\n\nfn other() -> int:\n  \"a\"\n";
    let dir = workspace("taken-back-folder", source);
    let out = lsc(&dir, &["build", ".", "-o", "main"], &[("LSC_FIX_LOG", "off")]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(text(&out.stderr).contains("made these edits"), "the fix did not run: {}", said(&out));
    assert!(!text(&out.stderr).contains("prod-print at"), "{}", said(&out));
    let expected = source.replace("  x = 1\n", "  let x = 1\n").replace("  x = 2\n", "  now x = 2\n");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected, "{}", said(&out));
}

/// A program that imports a package lsc removed: `--prod-prints` leaves its
/// `print`s (fix_sources.lsc, the linked pass), where `--prod` stands
/// aside, and the fix's other repair, the removed package's call, is
/// written. A failed native prod build reaches this with `--prod-prints`
/// whatever its first error, the import's load error here (`fixIsProd`);
/// the fix is run here as the build would run it.
#[test]
fn prod_prints_leaves_the_prints_of_a_program_that_calls_a_removed_package() {
    let source = "import lsc/base64\n\nfn main() -> int in 0..255:\n  print(base64.encode(\"hi\".bytes()))\n  print(3)\n  0\n";
    let dir = workspace("removed-package", source);
    let out = lsc(
        &dir,
        &["fix", "--errors-only", "--automatic", "--prod-prints", "main.lsc"],
        &[("LSC_FIX_LOG", "off")],
    );
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(
        fixed,
        "fn main() -> int in 0..255:\n  print(\"hi\".bytes().base64())\n  print(3)\n  0\n",
        "{}",
        said(&out)
    );
    assert!(text(&out.stderr).contains("retired-base64"), "{}", said(&out));
    assert!(!text(&out.stderr).contains("prod-print at"), "{}", said(&out));
}
