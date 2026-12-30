//! `lsc fix` where agents build: a failed `lsc build`, `check`, `run`
//! whose errors `lsc fix` repairs runs `lsc fix --errors-only --automatic`
//! on its sources, lists each edit, and builds again, outside CI only.
//! `lsc run` fixes a copy, mirrored from `/`, and runs the program
//! from it, leaving its sources as they were, unless `LSC_FIX_RUN_WRITES=on`.
//!
//! The repo's own tests run with `LSC_FIX=off` (.cargo/config.toml), so
//! each test of the default here removes it and every CI variable from its
//! child's environment, and sets back only the ones it tests: our CI runs
//! every test part with `CI=1`, and without that these would test the CI
//! path in the one place that gates main. Each works on a fresh copy of
//! its program under `CARGO_TARGET_TMPDIR`, with a `.git` of its own, so
//! the copy is the checkout whose `.lightscript` holds the log, the note's
//! mark and the lock. `LSC_FIX_LOG=off` stays, so `lsc fix` prints each
//! edit, but in the tests of the log.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The variables that turn the default off or say a CI runs it.
/// `USER`, `MAC_CI_SANDBOX` and `PICK_HOST` say a run is the PR job runner's,
/// the Mac runner's or the job scheduler's (`fixOnOurRunnerOf`), where these tests run.
/// `LSC_FIX_VERIFY`, which .cargo/config.toml turns off, goes too, so the
/// dry fix of a fix-off failure runs as it does by default
/// (`fixFlushChecked`).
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

/// `lsc` with `args` in `dir`, every CI variable and `LSC_FIX` removed,
/// then `set` given.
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

/// A fresh directory holding each `(name, text)` of `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-on-build")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (file, source) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// A reassigned plain binding, which `lsc fix` repairs (`binding-keyword`).
/// It exits 3, its own status.
const BROKEN: &str = "fn main[log]() -> int in 0..255:
  x = 1
  x = 2
  log(f'x is ${x}')
  3
";

const FIXED: &str = "fn main[log]() -> int in 0..255:
  let x = 1
  now x = 2
  log(f'x is ${x}')
  3
";

/// The line an automatic repair prints after its child finishes.
const RAN: &str = "ran `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc`";

/// `lsc build` of `BROKEN` in a fresh copy with `set`: its output, and
/// whether the source was rewritten to `FIXED` (else it is as it was).
fn build_broken(name: &str, args: &[&str], set: &[(&str, &str)]) -> (Output, bool) {
    let dir = workspace(name, &[("main.lsc", BROKEN)]);
    let mut words = vec!["build"];
    words.extend_from_slice(args);
    words.extend_from_slice(&["main.lsc", "-o", "main"]);
    let out = lsc(&dir, &words, set);
    let source = read(&dir, "main.lsc");
    assert!(source == BROKEN || source == FIXED, "{name}: an unexpected source:\n{source}");
    (out, source == FIXED)
}

/// The `.lightscript` folder of a workspace, where the build's fix keeps
/// its log, the note's mark and the lock.
fn state(dir: &Path) -> PathBuf {
    dir.join(".lightscript")
}

fn said(out: &Output) -> String {
    format!("status {:?}\nstdout:\n{}\nstderr:\n{}", out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// The line a build or check prints last when it passed only after its own
/// fix edited the source (fix_on_build.lsc, `fixedExit`).
const FIXED_EXIT: &str = "only after `lsc fix` edited the source, so it exits 3; run it again to";

/// A build or check that passed only after its own fix edited the source
/// exits 3, not 0, and says so last.
fn passed_after_fix(out: &Output) -> bool {
    out.status.code() == Some(3)
        && text(&out.stderr).trim_end().lines().last().is_some_and(|l| l.contains(FIXED_EXIT))
}

/// The default: the build fails, names `lsc fix`, runs it with each edit
/// listed and the rule named, builds again and passes; the program it
/// wrote runs.
#[test]
fn a_failed_build_runs_lsc_fix_lists_each_edit_and_builds_again() {
    let dir = workspace("build", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("lsc build: built only after `lsc fix` edited the source, so it exits 3; run it again to build the source as written"), "{err}");
    assert!(!err.contains("repairs this error"), "the repaired error is not shown: {err}");
    assert!(err.contains("lsc build: `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits for the errors the first build had, then ran the build again, which passed"), "{err}");
    assert!(err.contains("`--no-fix` or `LSC_FIX=off` turns this off"), "{err}");
    assert!(err.contains("main.lsc:2: `x = 1` -> `let x = 1`"), "{err}");
    assert!(err.contains("main.lsc:3: `x = 2` -> `now x = 2`"), "{err}");
    assert!(err.contains("lsc fix: binding-keyword at 1 place"), "{err}");
    assert!(err.contains("lsc fix: made 2 edits in 1 file"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), FIXED);
    let ran = Command::new(dir.join("main")).output().unwrap();
    assert_eq!(ran.status.code(), Some(3));
    assert_eq!(text(&ran.stdout), "x is 2\n");
    // The next build, of the source as the fix left it, exits 0.
    let again = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(again.status.success(), "{}", said(&again));
    assert!(!text(&again.stderr).contains("lsc fix"), "{}", said(&again));
}

/// `lsc check` fixes and checks again, and passes, exiting 3; the next
/// check exits 0.
#[test]
fn a_failed_check_runs_lsc_fix_and_checks_again() {
    let dir = workspace("check", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("lsc check: checked only after `lsc fix` edited the source, so it exits 3; run it again to check the source as written"), "{err}");
    let again = lsc(&dir, &["check", "main.lsc"], &[]);
    assert!(again.status.success(), "{}", said(&again));
    assert!(err.contains("lsc check: `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits for the errors the first check had, then ran the check again, which passed"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), FIXED);
}

/// `pub` between modules: a check that fails only for another module's
/// item that is not `pub` runs `lsc fix --errors-only`, whose
/// `pub-between-modules` rule declares it `pub(package)`, and passes, exiting 3.
#[test]
fn a_failed_check_declares_pub_what_another_module_uses() {
    let module = "pub struct Purchase:\n  id: int in 0..1000\n\nfn double(o: Purchase) -> int: o.id * 2\n";
    let dir = workspace(
        "check-pub",
        &[
            ("main.lsc", "import frames\n\nfn main[log]():\n  log(frames.double(frames.Purchase(id: 2)))\n"),
            ("frames/f.lsc", module),
        ],
    );
    let out = lsc(&dir, &["check", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("lsc fix: pub-between-modules at 1 place"), "{err}");
    assert_eq!(read(&dir, "frames/f.lsc"), module.replace("\nfn double", "\npub(package) fn double"));
    let again = lsc(&dir, &["check", "main.lsc"], &[]);
    assert!(again.status.success(), "{}", said(&again));
}

/// The line a run prints once its fix wrote a copy (fix_on_build.lsc,
/// `fixRunInCopy`), naming the `lsc fix` that makes the edits in place.
const IN_A_COPY: &str = "lsc run: fixed in a copy; `lsc fix --errors-only --root-only main.lsc` writes them";

/// `lsc run` fixes a copy, builds it and runs the program, which exits
/// with its own status; its standard output is the program's alone, and
/// its source is as it was. Under `LSC_FIX_RUN_WRITES=on` it fixes the
/// source in place, as before.
#[test]
fn lsc_run_after_a_repair_runs_the_program_with_its_own_status() {
    let dir = workspace("run", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["run", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(text(&out.stdout), "x is 2\n", "{}", said(&out));
    assert!(err.contains(IN_A_COPY), "{err}");
    assert!(err.contains("lsc fix: binding-keyword at 1 place"), "the edits are listed: {err}");
    assert!(err.contains("main.lsc:2: `x = 1` -> `let x = 1`"), "by their real paths: {err}");
    assert!(!err.contains("lsc-run-copy-"), "the edits name the real paths: {err}");
    assert_eq!(read(&dir, "main.lsc"), BROKEN);

    let dir = workspace("run-writes", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["run", "main.lsc"], &[("LSC_FIX_RUN_WRITES", "on")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(text(&out.stdout), "x is 2\n", "{}", said(&out));
    assert!(err.contains(&format!("lsc run: {RAN} for the errors above")), "{err}");
    assert!(!err.contains("in a copy"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), FIXED);
}

/// A run that fixes in a copy first sweeps the copies killed runs left in
/// its `TMPDIR` (fix_on_build.lsc, `fixRunCopySweep`): an old copy whose
/// lock file no process holds goes; a young one, and an old one with no
/// lock file (as an lsc from before the lock left), stay. Its own copy is
/// gone when it ends.
#[test]
fn lsc_run_that_fixes_in_a_copy_sweeps_old_unlocked_copies() {
    let dir = workspace("run-sweep", &[("main.lsc", BROKEN)]);
    let tmp = PathBuf::from(format!("{}-tmp", dir.display()));
    let _ = std::fs::remove_dir_all(&tmp);
    let old = tmp.join("lsc-run-copy-0123456789abcdef0123456789abcdef");
    let young = tmp.join("lsc-run-copy-fedcba9876543210fedcba9876543210");
    let lockless = tmp.join("lsc-run-copy-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    for copy in [&old, &young, &lockless] {
        std::fs::create_dir_all(copy.join("lib")).unwrap();
        std::fs::write(copy.join("lib/u.lsc"), "u\n").unwrap();
    }
    for copy in [&old, &young] {
        std::fs::write(copy.join(".lsc-run-copy.lock"), "").unwrap();
    }
    let two_days_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
    for copy in [&old, &lockless] {
        let folder = std::fs::File::open(copy).unwrap();
        folder.set_times(std::fs::FileTimes::new().set_modified(two_days_ago)).unwrap();
    }
    let tmpdir = tmp.to_str().unwrap();
    let out = lsc(&dir, &["run", "main.lsc"], &[("TMPDIR", tmpdir)]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(err.contains(IN_A_COPY), "{err}");
    assert!(!old.exists(), "the old unlocked copy is swept: {}", said(&out));
    assert!(young.join("lib/u.lsc").exists(), "the young copy stays");
    assert!(lockless.join("lib/u.lsc").exists(), "the copy with no lock file stays");
    assert!(!lockless.join(".lsc-run-copy.lock").exists(), "the sweep makes no lock file");
    let mut left: Vec<String> = std::fs::read_dir(&tmp)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("lsc-run-copy-"))
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["lsc-run-copy-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "lsc-run-copy-fedcba9876543210fedcba9876543210"],
        "the run's own copy is gone when it ends"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

/// A program's own `--no-fix`, after its source, is the program's: lsc
/// takes it only among its own flags, before the source.
#[test]
fn lsc_run_leaves_a_no_fix_after_the_source_to_the_program() {
    let program = "fn main[args, log]():\n  log(args.list().join(\" \"))\n";
    let dir = workspace("run-args", &[("main.lsc", program)]);
    let out = lsc(&dir, &["run", "main.lsc", "--no-fix"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "--no-fix\n", "{}", said(&out));
    let flagged = lsc(&dir, &["run", "--no-fix", "main.lsc", "a"], &[]);
    assert!(flagged.status.success(), "{}", said(&flagged));
    assert_eq!(text(&flagged.stdout), "a\n", "{}", said(&flagged));
}

/// `lsc test` tests the source as written: it never runs the fix, by
/// default or with `LSC_FIX=on`, so a test that does not build fails and
/// its file is left as it was.
#[test]
fn lsc_test_never_fixes_a_test_that_does_not_build() {
    let test = "fn main[log]() -> int in 0..255:\n  x = 1\n  x = 2\n  log(f'${x}')\n  0\n";
    for (name, set) in [("default", vec![]), ("on", vec![("LSC_FIX", "on")])] {
        let dir = workspace(&format!("test-{name}"), &[("test_a.lsc", test)]);
        let out = lsc(&dir, &["test", "test_a.lsc"], &set);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{name}: {}", said(&out));
        assert!(!err.contains("ran `lsc fix"), "{name}: {err}");
        assert!(!err.contains("made these edits"), "{name}: {err}");
        assert_eq!(read(&dir, "test_a.lsc"), test, "{name}: {}", said(&out));
        assert!(!state(&dir).join("fix-note").exists(), "{name}: {err}");
    }
}

/// A runner of the kind that builds and then runs the binary and
/// reads only the status, goes red on a source the build's fix repaired:
/// the build exits 3, so `&&` stops there, with no flag set.
#[cfg(unix)]
#[test]
fn a_runner_that_builds_then_runs_goes_red_after_a_fix() {
    let dir = workspace("runner-shape", &[("main.lsc", BROKEN)]);
    let mut command = Command::new("sh");
    command
        .current_dir(&dir)
        .arg("-c")
        .arg("\"$0\" build main.lsc -o main && ./main")
        .arg(lsc_test_compiler::path());
    for name in CI_VARIABLES {
        command.env_remove(name);
    }
    let out = command.output().unwrap();
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(text(&out.stderr).contains(FIXED_EXIT), "{}", said(&out));
    assert_eq!(text(&out.stdout), "", "the binary ran: {}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), FIXED);
}

/// The build's fix makes only the edits an error asks for: the snake_case
/// function (a warning), the old Map literal (valid code) and the unused
/// `clock` (a warning) stay, where plain `lsc fix` changes all three.
#[test]
fn a_build_fix_leaves_what_only_a_warning_asks_for_and_old_map_literals() {
    let source = "fn add_one(n: int in 0..100) -> int:
  n + 1

fn show[log, clock](m: Map<str, int>):
  log(f'${m.length()}')

fn main[log, clock]():
  m = Map([(\"a\", 1)])
  x = 1
  x = add_one(2)
  show(m)
  log(f'${x}')
";
    let dir = workspace("warnings", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let expected =
        source.replace("  x = 1\n", "  let x = 1\n").replace("  x = add_one(2)\n", "  now x = add_one(2)\n");
    assert_eq!(read(&dir, "main.lsc"), expected, "{}", said(&out));
    assert!(!text(&out.stderr).contains("camel-case-functions"), "{}", said(&out));
}

/// In a program of modules, the build's fix still makes only the edits an
/// error asks for. The loader reads each file with every rule of `lsc fix`
/// (sources.lsc, `fixRewrittenText`), `codec-direct` among them, but that
/// text is only for loading: each file the fix writes is rewritten again
/// from disk under the fix's own rules (fix_sources.lsc, `fxLoaderLeft`),
/// which under `--errors-only` leave `json.codec<T>().decode(x)`, a
/// warning's, in the module's file and the root's, even on a line whose
/// binding an error does rewrite.
#[test]
fn a_build_fix_in_a_program_of_modules_leaves_a_codec_chain() {
    let main = "import util
import lsc/json

struct Q:
  y: int

fn main[log]() -> int in 0..255:
  x = 1
  x = 2
  q = (json.codec<Q>().decode(\"{\\\"y\\\": 2}\") catch Q(y: 0))
  v = (util.first() catch 0)
  log(f'x is ${x}, v is ${v}, y is ${q.y}')
  3
";
    let value = "import lsc/json

struct P:
  x: int

pub fn first() -> int | json.DecodeError:
  p = json.codec<P>().decode(\"{\\\"x\\\": 1}\")!
  p = json.codec<P>().decode(\"{\\\"x\\\": 3}\")!
  p.x
";
    let dir = workspace("modules", &[("main.lsc", main), ("util/value.lsc", value)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let expected = main.replace("  x = 1\n", "  let x = 1\n").replace("  x = 2\n", "  now x = 2\n");
    assert_eq!(read(&dir, "main.lsc"), expected, "{}", said(&out));
    let fixed_value =
        value.replacen("  p = json", "  let p = json", 1).replacen("\n  p = json", "\n  now p = json", 1);
    assert_eq!(read(&dir, "util/value.lsc"), fixed_value, "{}", said(&out));
    assert!(!text(&out.stderr).contains("codec-direct"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).output().unwrap();
    assert_eq!(text(&ran.stdout), "x is 2, v is 3, y is 2\n");
}

/// A build that passes never runs `lsc fix`.
#[test]
fn a_passing_build_runs_no_fix() {
    let (out, fixed) = build_broken("passing-first", &[], &[]);
    assert!(passed_after_fix(&out) && fixed, "{}", said(&out));
    let dir = workspace("passing", &[("main.lsc", FIXED)]);
    let again = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(again.status.success(), "{}", said(&again));
    assert!(!text(&again.stderr).contains("lsc fix"), "{}", said(&again));
}

/// The lines of `err` that say `lsc fix` repairs an error or makes an
/// edit now: the line above the errors, and any `help:` line that names
/// `lsc fix` but not as waiting on the errors it does not repair ("once
/// the errors `lsc fix` does not repair are fixed", or "once the errors it
/// doesn't repair are fixed" after a which-clause) or as a past rename. The fix's own report ("lsc fix: ...") and the build's ("lsc
/// build: ...") are not these.
fn promises(err: &str) -> Vec<&str> {
    err.lines()
        .filter(|line| {
            (line.starts_with("`lsc fix ") && line.contains(" repairs "))
                || (line.trim_start().starts_with("help:")
                    && line.contains("lsc fix")
                    && !line.contains("once the errors `lsc fix` does not repair are fixed")
                    && !line.contains("once the errors it doesn't repair are fixed")
                    && !line.contains("renamed"))
        })
        .collect()
}

/// A JavaScript regex split and an f-string's bare `{n}` in one program:
/// the build's one `lsc fix` run writes both, `regex-split-fields` first
/// and then `f-string-placeholders` on the text it left, and the build
/// passes after it (the tuning corpus's replay: 8 rows stopped at braces
/// the same run had not escaped).
#[test]
fn one_fix_run_writes_a_regex_split_and_the_braces_after_it() {
    one_fix_run_writes_a_regex_split_and_braces(
        "fn main[log]():\n  line = \"a  b\"\n  n = line.split(/\\s+/).length()\n  log(f'{n} fields')\n",
        "split-then-braces",
    );
    // The braces above the split: only the split pass after the escapes
    // reaches it.
    one_fix_run_writes_a_regex_split_and_braces(
        "fn main[log]():\n  line = \"a  b\"\n  n = 2\n  log(f'{n} fields')\n  m = line.split(/\\s+/).length()\n  log(f'${m}')\n",
        "braces-then-split",
    );
    // Braces, then a split, then braces after the split: the splits, the
    // braces and the escapes go round until a round writes nothing, so one
    // run writes all three (the tuning corpus's vending-machine row).
    let source = "fn main[log]():\n  line = \"a  b\"\n  n = 2\n  log(f'{n} fields')\n  for w in line.split(/\\s+/):\n    log(f'word {w}')\n";
    let dir = workspace("braces-split-braces", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let fixed = read(&dir, "main.lsc");
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(fixed.contains("${n} fields"), "{fixed}");
    assert!(fixed.contains("line.fields()"), "{fixed}");
    assert!(fixed.contains("word ${w}"), "{fixed}");
}

fn one_fix_run_writes_a_regex_split_and_braces(source: &str, name: &str) {
    let dir = workspace(name, &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let fixed = read(&dir, "main.lsc");
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(fixed.contains("line.fields().length()"), "{fixed}");
    assert!(fixed.contains("${n} fields"), "{fixed}");
}

/// A plain `'...'` before a JavaScript regex split, a reassigned binding,
/// or an f-string's `{n}`: quote-next keeps the direct fix promise where
/// the fixer reaches the advertised edit. The lexical fixed point now
/// repairs quotes and braces together, even when the brace error hides
/// the quote's own fix help (`quoteFixedBefore`, `fxSyntaxRounds`). A
/// project migration record that keeps braces still suppresses that help.
#[test]
fn quote_next_keeps_or_waits_a_promise_past_a_quote() {
    let split =
        "fn main():\n  c = 'a'\n  line = \"a  b c\"\n  parts = line.split(/\\s+/)\n  print(parts.length())\n";
    let dir = workspace("quote-then-split", &[("main.lsc", split)]);
    let out = lsc(&dir, &["check", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("unexpected character `\\`"), "{}", said(&out));
    assert!(err.contains("which `split(/\\s+/)` keeps; `lsc fix <file>` makes this edit"), "{}", said(&out));
    assert!(!err.contains("once the errors `lsc fix` does not repair are fixed"), "{}", said(&out));
    let reassigned = "fn main():\n  c = 'a'\n  x = 1\n  x = 2\n  print(x)\n";
    let dir = workspace("quote-then-reassign", &[("main.lsc", reassigned)]);
    let out = lsc(&dir, &["check", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("with every plain `'...'` written as `\"...\"`, the next error"), "{}", said(&out));
    // Main's `lsc fix` rewrites every plain quote it finds (`fxPlainQuotes`), so the promise past
    // one is kept; it waits only when `quoteFixedBefore` cannot reach the next error
    // and the quote's help names no `lsc fix`.
    assert!(err.contains("`lsc fix <file>` rewrites them"), "{}", said(&out));
    assert!(!err.contains("once the errors `lsc fix` does not repair are fixed"), "{}", said(&out));
    let braced = "fn main():\n  c = 'a'\n  n = 1\n  t = f'{n}'\n  print(t)\n";
    let dir = workspace("quote-then-brace", &[("main.lsc", braced)]);
    let out = lsc(&dir, &["check", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("with every plain `'...'` written as `\"...\"`, the next error"), "{}", said(&out));
    assert!(err.contains("`lsc fix <file>` writes `${n}`"), "{}", said(&out));
    assert!(!err.contains("once the errors `lsc fix` does not repair are fixed"), "{}", said(&out));
    let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
    let after = read(&dir, "main.lsc");
    assert!(fixed.status.success(), "{}\n{after}", said(&fixed));
    assert!(after.contains("c = \"a\"") && after.contains("${n}"), "{}\n{after}", said(&fixed));
    assert!(!after.contains("c = 'a'") && !after.contains("f'{n}'"), "{}\n{after}", said(&fixed));
    let checked = lsc(&dir, &["check", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(checked.status.success(), "{}\n{after}", said(&checked));
    // A project whose lightscript.migrated predates `f-string-braces` keeps
    // its braces, so `lsc fix` never writes `${n}` there, and quote-next
    // reads that record for the user's file, not for its own copy: the
    // brace's next error comes without the line that says it does.
    let dir = workspace("quote-then-brace-kept", &[("main.lsc", braced)]);
    std::fs::write(
        dir.join("lightscript.migrated"),
        "lsc = \"lsc-2eb844b2\"\ndone = [\n  \"literal-prefixes\",\n]\n",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "--dev", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("with every plain `'...'` written as `\"...\"`, the next error"), "{}", said(&out));
    assert!(!err.contains("writes `${n}`"), "{}", said(&out));
}

/// After the build's own fix has run and the build still fails, no line
/// says `lsc fix` repairs an error the fix just left: here the retired
/// `lsc/base64` import, whose calls `lsc fix` rewrites only once the
/// function's unknown method is fixed (here `toBase64Url`, which `lsc fix`
/// does not write; the replay of hex-encode had `base64url`, which
/// it now does). The fix's own report says why.
/// Both ways out: the fix wrote nothing (the held first error), and the
/// fix wrote an edit elsewhere and the build ran again.
#[test]
fn after_the_fix_ran_no_line_promises_it_for_an_error_it_left() {
    let left = "import lsc/base64\n\nfn main[log]():\n  b = \"hi\".bytes()\n  log(base64.encode(b))\n  log(b.toBase64Url())\n";
    // Before the fix, the error promises it, where no dry fix checks the
    // promise; with the dry fix, which would write nothing, it does not
    // (`fixFlushChecked`).
    let dir = workspace("promise-before", &[("main.lsc", left)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off"), ("LSC_FIX_VERIFY", "off")]);
    assert!(!promises(&text(&out.stderr)).is_empty(), "{}", said(&out));
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert_eq!(promises(&text(&out.stderr)), Vec::<&str>::new(), "{}", said(&out));
    // The fix wrote nothing: the held error, printed above "ran ...".
    let dir = workspace("promise-none", &[("main.lsc", left)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        err.contains(
            "ran `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` for the errors above"
        ),
        "{err}"
    );
    assert!(err.contains("lsc/base64"), "{err}");
    assert_eq!(promises(&err), Vec::<&str>::new(), "{err}");
    assert!(err.contains("help: once the errors `lsc fix` does not repair are fixed, `lsc fix` rewrites each call and drops the import"), "{err}");
    // The fix wrote an edit in another function, and the build ran again.
    let edited = format!("{left}\nfn shout(s: str) -> str:\n  s.toUpperCase()\n");
    let dir = workspace("promise-edits", &[("main.lsc", &edited)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("made these edits"), "{err}");
    assert!(err.contains("lsc/base64"), "{err}");
    assert_eq!(promises(&err), Vec::<&str>::new(), "{err}");
    assert!(err.contains("help: once the errors `lsc fix` does not repair are fixed, `lsc fix` rewrites each call and drops the import"), "{err}");
}

/// `main`'s declaration, whose error's help names it and that `lsc fix`'s
/// `main-signature` rule writes, is a build rule's edit: the build runs its
/// fix and passes (in 67 of the tuning corpus's 108 programs that built only
/// after a full `lsc fix`, the build's own fix had not run, because the
/// help didn't say `lsc fix` makes the edit).
#[test]
fn a_build_fix_writes_mains_declaration_that_its_error_names() {
    let cases = [
        (
            "bubble",
            "fn main[stdio]():\n  _ <= stdio.output.write(\"hi\\n\".bytes())!\n",
            "fn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"hi\\n\".bytes())!\n",
            "lsc fix: main-signature at 1 place",
        ),
        (
            "status",
            "fn main() -> int:\n  0\n",
            "fn main() -> int in 0..255:\n  0\n",
            "lsc fix: main-signature at 1 place",
        ),
        // A `pub fn main`, whose `pub` comes first on its line.
        (
            "pub",
            "pub fn main[stdio]():\n  _ <= stdio.output.write(\"hi\\n\".bytes())!\n",
            "pub fn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"hi\\n\".bytes())!\n",
            "lsc fix: main-signature at 1 place",
        ),
    ];
    for (name, source, fixed, rule) in cases {
        let dir = workspace(&format!("main-signature-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
        let err = text(&out.stderr);
        assert!(passed_after_fix(&out), "{name}: {}", said(&out));
        assert!(
            err.contains(
                "made these edits for the errors the first build had, then ran the build again, which passed"
            ),
            "{name}: {err}"
        );
        assert!(err.contains(rule), "{name}: {err}");
        assert_eq!(read(&dir, "main.lsc"), fixed, "{name}");
    }
}

/// A `str | null` binding of a `slice` or a `split`'s `last`, whose error's
/// help promises the `?: ""` that `lsc fix`'s `null-string-default` rule
/// writes, is a build rule's edit: the build runs its fix and passes
/// (the tuning corpus's replay of release bc01a06e: 8 rows stopped there).
#[test]
fn a_build_fix_writes_a_default_after_a_slice_or_a_split_last() {
    let cases = [
        (
            "split-last",
            "fn main[log]():\n  parts = \"a.com\".split(\".\")\n  tld = parts.last()\n  log(f'${tld.length()}')\n",
            "fn main[log]():\n  parts = \"a.com\".split(\".\")\n  tld = parts.last() ?: \"\"\n  log(f'${tld.length()}')\n",
        ),
        (
            "slice",
            "fn main[log]():\n  rest = \"-5\".slice(1)\n  log(f'${rest.length()}')\n",
            "fn main[log]():\n  rest = \"-5\".slice(1) ?: \"\"\n  log(f'${rest.length()}')\n",
        ),
    ];
    for (name, source, fixed) in cases {
        let dir = workspace(&format!("null-string-default-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        let err = text(&out.stderr);
        assert!(passed_after_fix(&out), "{name}: {}", said(&out));
        assert!(err.contains("null-string-default"), "{name}: {err}");
        assert_eq!(read(&dir, "main.lsc"), fixed, "{name}");
    }
}

/// A `main` whose body is on its header's own line and ends in a value
/// needs a closing `null`, which `main-signature` does not write there, so
/// its help names no `lsc fix` and the build runs no fix.
#[test]
fn a_one_line_main_that_needs_a_closing_null_runs_no_fix() {
    // The second runs onto a later line, where its `!` anchors the
    // bubble.
    for (name, source) in [
        ("one-line", "fn main(): int.parse(\"3\")!\n"),
        ("one-line-continued", "fn main(): int.parse(\n  \"3\")!\n"),
    ] {
        let dir = workspace(&format!("main-signature-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", said(&out));
        assert!(err.contains("and the body with a line `null`"), "{name}: {err}");
        assert!(!err.contains("lsc fix"), "{name}: {err}");
        assert_eq!(read(&dir, "main.lsc"), source, "{name}");
    }
}

/// An error `lsc fix` does not repair runs no fix: the build fails as
/// before.
#[test]
fn an_error_lsc_fix_does_not_repair_runs_no_fix() {
    let source = "fn main[log]():\n  x: int = \"a\"\n  log(f'${x}')\n";
    let dir = workspace("unrepaired", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(!text(&out.stderr).contains("ran `lsc fix"), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// An error whose only `lsc fix` mention is a past rename (b07's "which
/// `lsc fix` renamed from `Text`", on the program as `lsc fix` left it,
/// `MyText` already written) promises no edit, and `lsc fix` refuses it
/// (tests/builtin_names.rs): with `LSC_FIX=on` the build runs no fix,
/// prints no "`lsc fix ... repairs`" first line, and writes nothing
/// (tool_output.lsc, `fixRepairsHelp`).
#[test]
fn a_past_rename_help_alone_runs_no_fix() {
    let source = "interface MyText:\n  fn text(self) -> str\n\nstruct Point impl MyText:\n  x: int\n\n  fn text(self) -> str: f'P${self.x}'\n\nfn main():\n  p = Point(x: 3)\n  print(f'${p}')\n";
    let dir = workspace("past-rename", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("which `lsc fix` renamed from `Text`"), "{}", said(&out));
    assert!(!err.contains("ran `lsc fix"), "{}", said(&out));
    assert!(!err.lines().any(|l| l.starts_with("`lsc fix ")), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// `--no-fix` and `LSC_FIX=off` turn it off: the build fails, naming `lsc
/// fix`, and writes nothing. `--no-fix` wins over `LSC_FIX=on`.
#[test]
fn no_fix_and_lsc_fix_off_turn_it_off() {
    for (name, args, set) in [
        ("no-fix", vec!["--no-fix"], vec![]),
        ("off", vec![], vec![("LSC_FIX", "off")]),
        ("no-fix-over-on", vec!["--no-fix"], vec![("LSC_FIX", "on")]),
    ] {
        let (out, fixed) = build_broken(name, &args, &set);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", said(&out));
        assert!(!fixed, "{name}: {}", said(&out));
        assert!(err.contains("`lsc fix main.lsc` repairs this error"), "{name}: {err}");
        assert!(!err.contains("ran `lsc fix"), "{name}: {err}");
    }
    let (twice, fixed) = build_broken("no-fix-twice", &["--no-fix", "--no-fix"], &[]);
    assert!(!twice.status.success() && !fixed, "{}", said(&twice));
    assert!(text(&twice.stderr).contains("`--no-fix` is given twice"), "{}", said(&twice));
}

/// Inside CI, each of its variables in turn, the build writes nothing and
/// fails as today; `CI=false` and an empty `CI` are outside CI; `LSC_FIX=on`
/// fixes inside CI.
#[test]
fn ci_writes_nothing_unless_lsc_fix_is_on() {
    for (name, value) in [
        ("CI", "1"),
        ("CI", "true"),
        ("CI", "0"),
        ("JENKINS_URL", "http://jenkins.example/"),
        ("TF_BUILD", "True"),
        ("TEAMCITY_VERSION", "2026.1"),
    ] {
        let (out, fixed) = build_broken(&format!("ci-{name}"), &[], &[(name, value)]);
        assert_eq!(out.status.code(), Some(1), "{name}={value}: {}", said(&out));
        assert!(!fixed, "{name}={value}: {}", said(&out));
        assert!(
            text(&out.stderr).contains("`lsc fix main.lsc` repairs this error"),
            "{name}={value}: {}",
            said(&out)
        );
        let (on, on_fixed) = build_broken(&format!("ci-on-{name}"), &[], &[(name, value), ("LSC_FIX", "on")]);
        assert!(passed_after_fix(&on) && on_fixed, "{name}={value} LSC_FIX=on: {}", said(&on));
    }
    for value in ["false", ""] {
        let (out, fixed) = build_broken("ci-outside", &[], &[("CI", value)]);
        assert!(passed_after_fix(&out) && fixed, "CI={value:?}: {}", said(&out));
    }
}

/// `LSC_FIX` takes `on` and `off`: another value is an error that names
/// them, before anything is built, and nothing is written.
#[test]
fn another_lsc_fix_value_is_an_error_naming_on_and_off() {
    for value in ["1", "yes"] {
        let (out, fixed) = build_broken(&format!("bad-{value}"), &[], &[("LSC_FIX", value)]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && !fixed, "{value}: {}", said(&out));
        assert!(
            err.contains(&format!(
                "error: LSC_FIX={value} is not a mode of lsc's fix on build: write on or off, or leave it unset for on, or off in CI"
            )),
            "{value}: {err}"
        );
        assert!(!err.contains("repairs this error"), "{value}: {err}");
    }
}

/// The first build that fixes in a checkout says once what it did and how
/// to turn it off, and marks in `.lightscript` that it said so; the next
/// one doesn't say it again.
#[test]
fn the_first_fix_in_a_checkout_says_the_note_once() {
    let dir = workspace("note", &[("main.lsc", BROKEN)]);
    let first = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&first.stderr);
    assert!(passed_after_fix(&first), "{}", said(&first));
    assert!(
        err.contains("lsc build: note: a failed lsc build, check or run now runs `lsc fix` itself"),
        "{err}"
    );
    assert!(
        err.contains("`--no-fix` on a command, or `LSC_FIX=off` in the environment, turns it off"),
        "{err}"
    );
    assert!(state(&dir).join("fix-note").is_file(), "{err}");
    assert_eq!(std::fs::read_to_string(state(&dir).join(".gitignore")).unwrap(), "*\n");
    std::fs::write(dir.join("main.lsc"), BROKEN).unwrap();
    let second = lsc(&dir, &["check", "main.lsc"], &[]);
    assert!(passed_after_fix(&second), "{}", said(&second));
    assert!(
        text(&second.stderr).contains(
            "`lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits"
        ),
        "{}",
        said(&second)
    );
    assert!(!text(&second.stderr).contains("note:"), "{}", said(&second));
    assert_eq!(read(&dir, "main.lsc"), FIXED);
}

/// A build's fix logs each edit whole in `.lightscript/fix.log`: a line
/// longer than plain `lsc fix`'s 100 characters keeps every character, and
/// under `LSC_FIX_LOG=off` the terminal gets it whole instead.
#[test]
fn a_build_fix_logs_each_edit_whole() {
    let long = "a".repeat(240);
    let source = format!("fn main[log]():\n  x = \"b\"\n  x = \"{long}\"\n  log(x)\n");
    let whole = format!("main.lsc:3: `x = \"{long}\"` -> `now x = \"{long}\"`");
    let dir = workspace("whole-log", &[("main.lsc", &source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX_LOG", "")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let log = std::fs::read_to_string(state(&dir).join("fix.log")).unwrap();
    assert!(log.contains(&whole), "{log}");
    assert!(!log.contains('…'), "{log}");
    let off = workspace("whole-terminal", &[("main.lsc", &source)]);
    let shown = lsc(&off, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(passed_after_fix(&shown), "{}", said(&shown));
    assert!(text(&shown.stderr).contains(&whole), "{}", said(&shown));
    assert!(!state(&off).join("fix.log").exists());
}

/// Two commands fixing at once take turns: while another holds the lock
/// in `.lightscript`, a failed build says it waits and fixes only once it
/// is free. The lock is the system's file lock, so one a killed command
/// held is free at once: its file left on disk holds nothing.
#[test]
fn a_second_fix_waits_for_the_lock() {
    let dir = workspace("lock", &[("main.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&dir)).unwrap();
    let lock = state(&dir).join("fix.lock");
    let holder = std::fs::File::create(&lock).unwrap();
    holder.lock().unwrap();
    let mut child = spawn_lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    // lsc's standard error reaches a pipe only as it ends, so the wait shows
    // as a build still running, its source as it was, well past the
    // second or two its check and fix take.
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(child.try_wait().unwrap().is_none(), "the build ended while another held the lock");
    assert_eq!(read(&dir, "main.lsc"), BROKEN, "the build fixed while another held the lock");
    drop(holder);
    let out = child.wait_with_output().unwrap();
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(
        err.contains("lsc build: another lsc command is fixing in this checkout; waiting for it"),
        "{err}"
    );
    assert_eq!(read(&dir, "main.lsc"), FIXED);

    // A lock file a killed command left, which no process holds.
    let left = workspace("lock-left", &[("main.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&left)).unwrap();
    std::fs::write(state(&left).join("fix.lock"), "").unwrap();
    let taken = lsc(&left, &["build", "main.lsc", "-o", "main"], &[]);
    assert!(passed_after_fix(&taken), "{}", said(&taken));
    assert!(!text(&taken.stderr).contains("waiting for it"), "{}", said(&taken));
    assert_eq!(read(&left, "main.lsc"), FIXED);
}

/// A signal while `lsc run` waits for the lock stops it: it fixes nothing
/// and runs nothing. Only a run that fixes in place takes the checkout's
/// lock (`LSC_FIX_RUN_WRITES=on`); one that fixes a copy takes the copy's.
#[cfg(unix)]
#[test]
fn a_signal_stops_a_run_waiting_for_the_lock() {
    let dir = workspace("lock-signal", &[("main.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&dir)).unwrap();
    let holder = std::fs::File::create(state(&dir).join("fix.lock")).unwrap();
    holder.lock().unwrap();
    let mut child = spawn_lsc_with(&dir, &["run", "main.lsc"], &[("LSC_FIX_RUN_WRITES", "on")]);
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(child.try_wait().unwrap().is_none(), "the run ended while another held the lock");
    let sent = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    drop(holder);
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "", "{}", said(&out));
    assert!(!text(&out.stderr).contains("building and running again\nx is"), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), BROKEN);
}

/// `lsc` with `args` in `dir`, started, every CI variable removed, its
/// output piped.
fn spawn_lsc(dir: &Path, args: &[&str]) -> std::process::Child {
    spawn_lsc_with(dir, args, &[])
}

/// `spawn_lsc`, then `set` given.
fn spawn_lsc_with(dir: &Path, args: &[&str], set: &[(&str, &str)]) -> std::process::Child {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(args);
    for name in CI_VARIABLES {
        command.env_remove(name);
    }
    for (name, value) in set {
        command.env(name, value);
    }
    command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()
}

/// A fix that stands aside writes nothing, and the build fails with its
/// first errors and the fix's own stand-aside line: a source with the
/// sticky bit, whose mode lsc's write cannot keep.
#[cfg(unix)]
#[test]
fn a_fix_that_stands_aside_leaves_the_first_failure() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("aside", &[("main.lsc", BROKEN)]);
    let path = dir.join("main.lsc");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o1755)).unwrap();
    if std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777 != 0o1755 {
        eprintln!("this host dropped the sticky bit: nothing to stand aside at");
        return;
    }
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        err.contains(
            "lsc build: ran `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` for the errors above"
        ),
        "{err}"
    );
    // The fix's stand-aside (front.lsc, `asideRefusal`).
    // `lsc` gives it as an error, a bare lsc2 as its own line.
    assert!(
        err.contains("main.lsc: lsc does not support a file with a setuid, setgid or sticky bit")
            || err.contains("main.lsc: stands aside: a file with a setuid, setgid or sticky bit"),
        "{err}"
    );
    assert!(!err.contains("note:"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), BROKEN);
    assert!(!dir.join("main").exists());
}

/// `lsc run` of a source that fails to load, an `import log` that names
/// a capability and no module, fixes it (`capability-imports`,
/// `held-capability`) in a copy, builds and runs it; in place under
/// `LSC_FIX_RUN_WRITES=on`.
#[test]
fn lsc_run_fixes_a_source_that_does_not_load() {
    let source = "import log\n\nfn main():\n  log(\"a\")\n";
    let dir = workspace("run-load", &[("main.lsc", source)]);
    let out = lsc(&dir, &["run", "main.lsc"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "a\n", "{}", said(&out));
    assert!(text(&out.stderr).contains(IN_A_COPY), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), source);

    let dir = workspace("run-load-writes", &[("main.lsc", source)]);
    let out = lsc(&dir, &["run", "main.lsc"], &[("LSC_FIX_RUN_WRITES", "on")]);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "a\n", "{}", said(&out));
    assert!(text(&out.stderr).contains(&format!("lsc run: {RAN}")), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), "\nfn main[log]():\n  log(\"a\")\n");
}

/// A build with a `--dep` passes it to its fix, which loads the
/// dependency, fixes the program's own file and leaves the dependency's.
#[test]
fn a_build_fix_carries_its_deps() {
    let main = "import ext\n\nfn main[log]() -> int in 0..255:\n  x = 1\n  x = ext.value()\n  log(f'x is ${x}')\n  3\n";
    let value = "pub fn value() -> int:\n  2\n";
    let dir = workspace("deps", &[("app/main.lsc", main), ("dep/value.lsc", value)]);
    let dep = format!("ext={}", dir.join("dep").display());
    let out = lsc(&dir, &["build", "--dep", &dep, "app/main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("`lsc fix --errors-only --automatic --root-only --prod-prints --dep ext="), "{err}");
    assert!(read(&dir, "app/main.lsc").contains("  let x = 1\n  now x = ext.value()\n"), "{err}");
    assert_eq!(read(&dir, "dep/value.lsc"), value, "{err}");
}

/// `lsc run --target node` fixes, builds again and runs the program under
/// node, where node is on PATH.
#[test]
fn lsc_run_on_node_fixes_and_runs() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("`node` is not on PATH, so the node run is skipped");
        return;
    }
    let dir = workspace("node", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["run", "--target", "node", "main.lsc"], &[]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(text(&out.stdout), "x is 2\n", "{}", said(&out));
    assert!(
        text(&out.stderr).contains(
            "lsc run: fixed in a copy; `lsc fix --errors-only --root-only --target node main.lsc` writes them"
        ),
        "{}",
        said(&out)
    );
    assert_eq!(read(&dir, "main.lsc"), BROKEN);
}

/// A source the fix can't write, in a folder it may not write in: the
/// build writes nothing, and fails with its first errors and what the fix
/// said.
#[cfg(unix)]
#[test]
fn a_source_the_fix_cannot_write_leaves_the_first_failure() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("read-only", &[("src/main.lsc", BROKEN)]);
    let src = dir.join("src");
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(src.join("probe"), "").is_ok() {
        std::fs::remove_file(src.join("probe")).unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("this user writes in a read-only folder (root): nothing to refuse");
        return;
    }
    let out = lsc(&dir, &["build", "src/main.lsc", "-o", "main"], &[]);
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        err.contains(
            "lsc build: ran `lsc fix --errors-only --automatic --root-only --prod-prints src/main.lsc` for the errors above"
        ),
        "{err}"
    );
    assert!(err.contains("`x` is already declared as an immutable binding"), "{err}");
    assert!(err.contains("cannot create source lock folder"), "{err}");
    assert!(err.contains("src/.lightscript; wrote no sources"), "{err}");
    assert!(!err.contains("note:"), "{err}");
    assert_eq!(read(&dir, "src/main.lsc"), BROKEN);
    assert!(!dir.join("main").exists());
}

/// Our own runners set no `CI`, so a build there is off by what they do
/// set: the neutral marks (`LSC_STRICT_RUNNER=1`, `LSC_RESERVED_HOST`) and
/// the older ones (the PR job runner's users, the Mac runner's
/// `MAC_CI_SANDBOX`, the job scheduler's `PICK_HOST`), alone or together,
/// each write nothing; `LSC_FIX=on` still fixes.
#[test]
fn our_runners_write_nothing() {
    let marks: [&[(&str, &str)]; 9] = [
        &[("LSC_STRICT_RUNNER", "1")],
        &[("LSC_RESERVED_HOST", "build-5")],
        &[("USER", "pr-run")],
        &[("USER", "pr-gate")],
        &[("MAC_CI_SANDBOX", "1")],
        &[("PICK_HOST", "build-5")],
        &[("LSC_STRICT_RUNNER", "1"), ("USER", "pr-run")],
        &[("LSC_RESERVED_HOST", "build-5"), ("PICK_HOST", "build-6")],
        &[("LSC_STRICT_RUNNER", "1"), ("LSC_RESERVED_HOST", "build-5"), ("PICK_HOST", "build-5")],
    ];
    for (at, set) in marks.iter().enumerate() {
        let (out, fixed) = build_broken(&format!("runner-{at}"), &[], set);
        assert!(!out.status.success() && !fixed, "{set:?}: {}", said(&out));
        let mut with_on = set.to_vec();
        with_on.push(("LSC_FIX", "on"));
        let (on, on_fixed) = build_broken(&format!("runner-on-{at}"), &[], &with_on);
        assert!(passed_after_fix(&on) && on_fixed, "{set:?} LSC_FIX=on: {}", said(&on));
    }
}

/// `LSC_STRICT_RUNNER` is a mark only at "1", and the older marks hold
/// beside it (`fixOnOurRunnerOf`): another value fixes as outside CI, and
/// does not lift `USER=pr-run` or `PICK_HOST`. An empty `LSC_RESERVED_HOST`
/// is unset, so the older `PICK_HOST` holds.
#[test]
fn the_strict_mark_is_one_and_the_old_marks_hold_beside_it() {
    for (at, value) in ["0", "yes", ""].into_iter().enumerate() {
        let (out, fixed) = build_broken(&format!("strict-other-{at}"), &[], &[("LSC_STRICT_RUNNER", value)]);
        assert!(passed_after_fix(&out) && fixed, "LSC_STRICT_RUNNER={value:?}: {}", said(&out));
    }
    let (out, fixed) =
        build_broken("strict-0-pr-run", &[], &[("LSC_STRICT_RUNNER", "0"), ("USER", "pr-run")]);
    assert!(!out.status.success() && !fixed, "LSC_STRICT_RUNNER=0 USER=pr-run: {}", said(&out));
    let (out, fixed) =
        build_broken("strict-0-build-host", &[], &[("LSC_STRICT_RUNNER", "0"), ("PICK_HOST", "build-5")]);
    assert!(!out.status.success() && !fixed, "LSC_STRICT_RUNNER=0 PICK_HOST: {}", said(&out));
    let (out, fixed) =
        build_broken("empty-host-build-host", &[], &[("LSC_RESERVED_HOST", ""), ("PICK_HOST", "build-5")]);
    assert!(!out.status.success() && !fixed, "empty LSC_RESERVED_HOST, PICK_HOST: {}", said(&out));
}

/// A rebuild after the fix that stands aside did not build: with `-o`
/// a link whose target is not UTF-8, lsc stands aside rather than write
/// through it (driver.lsc, `throughLinks`, `unclearLink`). The first build
/// fails on BROKEN's error before it writes, the fix repairs the source,
/// and the rebuild stands aside: no exit 3, no "so it exits 3" line, and
/// no "which passed".
#[cfg(unix)]
#[test]
fn a_rebuild_that_stands_aside_after_the_fix_does_not_exit_3() {
    use std::os::unix::ffi::OsStrExt;
    let dir = workspace("aside-after-fix", &[("main.lsc", BROKEN)]);
    std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(b"out-\xff\xfe"), dir.join("main")).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert!(
        err.contains(
            "`lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits"
        ),
        "the fix did not run: {}",
        said(&out)
    );
    assert_eq!(read(&dir, "main.lsc"), FIXED, "{}", said(&out));
    // Started as `lsc`, the stand-aside is lsc's error (front.lsc,
    // `asideRefusal`); as bare lsc2 it is "stands aside" and status 2.
    assert!(
        err.contains("does not support an `-o` link whose text holds U+FFFD")
            || text(&out.stdout).contains("stands aside"),
        "no stand-aside: {}",
        said(&out)
    );
    assert_ne!(out.status.code(), Some(3), "{}", said(&out));
    assert_ne!(out.status.code(), Some(0), "{}", said(&out));
    assert!(!err.contains(FIXED_EXIT), "{}", said(&out));
    assert!(!err.contains("which passed"), "{}", said(&out));
    // The stand-aside's error comes after this line, so it names no error
    // "above".
    assert!(err.contains("then ran the build again, which did not pass"), "{}", said(&out));
    assert!(!err.contains("before the error above"), "{}", said(&out));
}

/// `lsc check --each`: each program is checked in a child that fixes
/// nothing; the parent then fixes each that failed with errors `lsc fix`
/// repairs, checks it again, and counts it by that check. A batch that
/// passed only after a fix exits 3, as one check does, and the next
/// batch exits 0.
#[test]
fn check_each_fixes_each_program_that_failed_and_checks_it_again() {
    let fine = "fn main[log]():\n  log(\"ok\")\n";
    let dir = workspace("each", &[("a.lsc", BROKEN), ("b.lsc", fine)]);
    let out = lsc(&dir, &["check", "--each", "a.lsc", "b.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(
        err.contains("lsc check: ran `lsc fix --errors-only --automatic --root-only --prod-prints a.lsc`"),
        "{err}"
    );
    assert!(!err.contains("lsc fix --errors-only --automatic --root-only --prod-prints b.lsc"), "{err}");
    assert!(err.contains("2 passed"), "{err}");
    assert_eq!(read(&dir, "a.lsc"), FIXED);
    assert_eq!(read(&dir, "b.lsc"), fine);
    let again = lsc(&dir, &["check", "--each", "a.lsc", "b.lsc"], &[]);
    assert_eq!(again.status.code(), Some(0), "{}", said(&again));
    let off = workspace("each-off", &[("a.lsc", BROKEN), ("b.lsc", fine)]);
    let kept = lsc(&off, &["check", "--each", "--no-fix", "a.lsc", "b.lsc"], &[]);
    assert_eq!(kept.status.code(), Some(1), "{}", said(&kept));
    assert_eq!(read(&off, "a.lsc"), BROKEN);
}

/// A fix that writes part way: the binding's edits are written, the build
/// runs again and fails on the error `lsc fix` leaves, which it names:
/// `char-literals` writes only a comparison's operand, so `y: int = "a"`
/// keeps its error.
#[test]
fn a_fix_that_writes_part_way_keeps_its_edits_and_fails_on_what_is_left() {
    let source = "fn main[log]():\n  x = 1\n  x = 2\n  y: int = \"a\"\n  log(f'${x} ${y}')\n";
    let dir = workspace("part-way", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        err.contains(
            "lsc build: before the error above, `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits"
        ),
        "{err}"
    );
    let now_source = read(&dir, "main.lsc");
    assert!(now_source.contains("  let x = 1\n  now x = 2\n"), "{now_source}\n{err}");
    assert!(now_source.contains("  y: int = \"a\"\n"), "{now_source}");
    assert!(!dir.join("main").exists());
}

/// `--each` over two programs that import one module with a repaired
/// error: the first's fix repairs the module, and the second, whose own
/// fix then finds nothing, is checked again and passes.
#[test]
fn check_each_checks_again_a_program_an_earlier_fix_repaired() {
    let module = "pub fn first() -> int:\n  x = 1\n  x = 2\n  x\n";
    let program = "import util\n\nfn main[log]():\n  log(f'${util.first()}')\n";
    let dir = workspace("each-shared", &[("util/value.lsc", module), ("a.lsc", program), ("b.lsc", program)]);
    let out = lsc(&dir, &["check", "--each", "a.lsc", "b.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("2 passed"), "{err}");
    assert_eq!(
        read(&dir, "util/value.lsc"),
        "pub fn first() -> int:\n  let x = 1\n  now x = 2\n  x\n",
        "{err}"
    );
}

/// A signal while `--each`'s fix pass waits for the lock ends the batch by
/// that signal, with nothing fixed or checked again.
#[cfg(unix)]
#[test]
fn a_signal_stops_check_each_waiting_for_the_lock() {
    use std::os::unix::process::ExitStatusExt;
    let dir = workspace("each-signal", &[("a.lsc", BROKEN), ("b.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&dir)).unwrap();
    let holder = std::fs::File::create(state(&dir).join("fix.lock")).unwrap();
    holder.lock().unwrap();
    let mut child = spawn_lsc(&dir, &["check", "--each", "a.lsc", "b.lsc"]);
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(child.try_wait().unwrap().is_none(), "check --each ended while another held the lock");
    let sent = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    drop(holder);
    assert_eq!(out.status.signal(), Some(15), "{}", said(&out));
    assert_eq!(read(&dir, "a.lsc"), BROKEN);
    assert_eq!(read(&dir, "b.lsc"), BROKEN);
}

/// A signal while `--each`'s fix pass runs `lsc fix` ends the batch only
/// once that child is stopped: no `lsc fix` outlives lsc. The program has 3,000 repaired errors, so
/// its fix runs long enough to be seen in /proc.
#[cfg(target_os = "linux")]
#[test]
fn a_signal_during_check_each_fix_stops_the_fix_child_first() {
    use std::os::unix::process::ExitStatusExt;
    let mut source = String::from("fn main[log]():\n  log(\"ok\")\n");
    for k in 0..3000 {
        source.push_str(&format!("\nfn f{k}() -> int:\n  x = 1\n  x = 2\n  x\n"));
    }
    let dir = workspace("each-fix-signal", &[("big.lsc", &source)]);
    let mut child = spawn_lsc(&dir, &["check", "--each", "big.lsc"]);
    let parent = child.id();
    // The `lsc fix --errors-only` child: a process whose parent is lsc and
    // whose arguments hold `fix` and `--errors-only`.
    let started = std::time::Instant::now();
    let fixer = loop {
        let found = std::fs::read_dir("/proc").unwrap().filter_map(|e| e.ok()).find_map(|e| {
            let pid: u32 = e.file_name().to_string_lossy().parse().ok()?;
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let ppid: u32 = stat.rsplit(')').next()?.split_whitespace().nth(1)?.parse().ok()?;
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            let args: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
            let fixing = args.iter().any(|a| *a == b"fix") && args.iter().any(|a| *a == b"--errors-only");
            (ppid == parent && fixing).then_some(pid)
        });
        if let Some(pid) = found {
            break pid;
        }
        assert!(child.try_wait().unwrap().is_none(), "lsc ended before its fix started");
        assert!(started.elapsed().as_secs() < 120, "no lsc fix child in 120 s");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let sent = Command::new("kill").args(["-TERM", &parent.to_string()]).status().unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.signal(), Some(15), "{}", said(&out));
    // Once lsc has ended, its fix child is gone (or a zombie awaiting a
    // reaper), never still running.
    let alive = std::fs::read_to_string(format!("/proc/{fixer}/stat"))
        .map(|stat| !stat.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'))
        .unwrap_or(false);
    assert!(!alive, "lsc fix ({fixer}) outlived lsc check --each");
}

/// A one-character plain quote before a type error the quote hides: `n`
/// is a `str`, and `n + 1` needs an `int`.
const QUOTED: &str = "fn main[log]():
  sep = ','
  n = \"3\"
  log(f'${n + 1}${sep}')
";

/// A failed check or build on a plain `'...'` prints the error it hides,
/// at the file's own line, under the quote's (quote_next.lsc), and writes
/// nothing: with the fix off, and in CI. Its scratch copy goes in TMPDIR
/// and is gone after. With the fix on, `lsc fix` writes the quote as
/// `","` and the build fails on that hidden error.
#[test]
fn a_plain_quote_failure_prints_the_error_it_hides() {
    for command in ["check", "build"] {
        let dir = workspace("quote-next", &[("main.lsc", QUOTED)]);
        let tmp = dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let tmpdir = tmp.to_str().unwrap();
        for set in [vec![("TMPDIR", tmpdir), ("LSC_FIX", "off")], vec![("TMPDIR", tmpdir), ("CI", "1")]] {
            let output = lsc(&dir, &[command, "main.lsc"], &set);
            let err = text(&output.stderr);
            assert!(!output.status.success(), "{command} {set:?}: {err}");
            let quote = err
                .find("main.lsc:2:9: error: a plain `'...'` is reserved")
                .unwrap_or_else(|| panic!("{command} {set:?}: {err}"));
            let next = err
                .find("with every plain `'...'` written as `\"...\"`, the next error:")
                .unwrap_or_else(|| panic!("{command} {set:?}: {err}"));
            assert!(next > quote, "{command} {set:?}: {err}");
            let line = err[next..].lines().nth(1).unwrap();
            assert!(line.starts_with("main.lsc:4:"), "{command} {set:?}: {line}");
            assert!(line.contains(": error: "), "{command} {set:?}: {line}");
            assert_eq!(read(&dir, "main.lsc"), QUOTED, "{command} {set:?}: the file was written");
            let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
            assert!(left.is_empty(), "{command} {set:?}: TMPDIR keeps {left:?}");
        }
        let off = lsc(&dir, &[command, "main.lsc"], &[("LSC_QUOTE_NEXT", "off"), ("LSC_FIX", "off")]);
        assert!(!text(&off.stderr).contains("the next error"), "{command}: {}", text(&off.stderr));
        let fixed = lsc(&dir, &[command, "main.lsc"], &[]);
        let err = text(&fixed.stderr);
        assert!(!fixed.status.success(), "{command}: {err}");
        assert!(err.lines().next().unwrap_or("").starts_with("main.lsc:4:"), "{command}: {err}");
        assert_eq!(read(&dir, "main.lsc"), QUOTED.replace("','", "\",\""), "{command}: {err}");
    }
}

/// The next error on a line that held a quote says the quote's spelling may
/// be the cause (`'a' + 1` meant a code point); and past a respelling that
/// is longer (`'"'` is `"\""`), its column is the file's.
#[test]
fn the_next_error_on_a_quote_line_names_the_spelling() {
    let source = "fn main[log]():\n  x: int = 'a' + 1\n  log(f'${x}')\n";
    let dir = workspace("quote-next-line", &[("main.lsc", source)]);
    // The fix is off, as `lsc fix` would write `'a'` as `"a"` itself.
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    let next = err.find("the next error:").unwrap_or_else(|| panic!("{err}"));
    let after = &err[next..];
    assert!(after.lines().nth(1).unwrap().starts_with("main.lsc:2:"), "{after}");
    assert!(after.contains("this may be the quote's spelling"), "{after}");
    // `undefined` is at column 13 of the file, 14 once `'"'` is `"\""`.
    let longer = "fn main[log]():\n  _ = '\"' + undefined\n";
    let dir = workspace("quote-next-longer", &[("main.lsc", longer)]);
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    let next = err.find("the next error:").unwrap_or_else(|| panic!("{err}"));
    let line = err[next..].lines().nth(1).unwrap();
    assert!(line.starts_with("main.lsc:2:13:"), "{line}\n{err}");
}

/// A bare `import stdio`, which names no module beside the file, still
/// gets the next error: the copy fails on the same import (the tuning corpus).
#[test]
fn a_bare_capability_import_still_gets_the_next_error() {
    let source = "import stdio\n\nfn main[log]():\n  sep = ','\n  log(sep)\n";
    let dir = workspace("quote-next-bare", &[("main.lsc", source)]);
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    assert!(err.contains("a plain `'...'` is reserved"), "{err}");
    let next = err.find("the next error:").unwrap_or_else(|| panic!("{err}"));
    assert!(err[next..].lines().nth(1).unwrap().starts_with("main.lsc:1:"), "{err}");
}

/// Where another lexing error hides the quotes from the lexer (`{x}` in an
/// f-string), the line scan still finds them, and that error is the next
/// one shown.
#[test]
fn a_quote_beside_another_lexing_error_shows_that_error_next() {
    let source = "fn main[log]():\n  sep = ','\n  log(f'{sep}')\n";
    let dir = workspace("quote-next-lex", &[("main.lsc", source)]);
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    let next = err.find("the next error:").unwrap_or_else(|| panic!("{err}"));
    let line = err[next..].lines().nth(1).unwrap();
    assert!(line.starts_with("main.lsc:3:"), "{line}\n{err}");
    assert!(line.contains("prints the braces"), "{line}");
}

/// An import that is no capability may be one lsc finds near the file,
/// whose help a scratch copy would not give: such a file gets the quote's
/// error alone.
#[test]
fn an_import_that_is_no_capability_gets_the_quote_error_alone() {
    let source = "import util\n\nfn main[log]():\n  log(',')\n";
    let dir = workspace("quote-next-near", &[("main.lsc", source)]);
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    assert!(err.contains("a plain `'...'` is reserved"), "{err}");
    assert!(!err.contains("the next error"), "{err}");
}

/// `import math`, whose help lsc gives wherever the file is ("`math` is
/// built in"), still gets the next error (inventory-units, the tuning corpus).
#[test]
fn an_import_with_its_own_help_still_gets_the_next_error() {
    let source =
        "import stdio\nimport log\nimport math\n\nfn f(q: int) -> str:\n  c = 'g'\n  return f'{q}.{c} kg'\n";
    let dir = workspace("quote-next-math", &[("main.lsc", source)]);
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    assert!(err.contains("a plain `'...'` is reserved"), "{err}");
    assert!(err.contains("the next error:"), "{err}");
}

/// A program of modules gets the quote's error alone (with the fix off,
/// which would write the quote as `","`).
#[test]
fn a_program_of_modules_gets_the_quote_error_alone() {
    let dir = workspace(
        "quote-next-modules",
        &[
            ("main.lsc", "import util\n\nfn main[log]():\n  log(util.s(','))\n"),
            ("util/util.lsc", "pub fn s(x: str) -> str:\n  x\n"),
        ],
    );
    let output = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&output.stderr);
    assert!(err.contains("a plain `'...'` is reserved"), "{err}");
    assert!(!err.contains("the next error"), "{err}");
}

/// A build whose only error is one `missing-bang` or `reassign-now`
/// repairs now names `lsc fix` (compiler/lsc/typer_fix_names.lsc), so the
/// build runs it, then builds again and passes (Nov 24
/// 2026). A reassignment in a closure, which `reassign-now` refuses,
/// names no `lsc fix` and runs no fix.
#[test]
fn a_build_whose_only_error_is_a_missing_bang_or_a_reassignment_runs_the_fix() {
    let mut failures = Vec::new();
    for (name, rule, before, after) in [
        (
            "missing-bang",
            "missing-bang",
            "fn main[stdio, log]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    log(line.trim())\n",
            "fn main[stdio, log]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    log(line!.trim())\n",
        ),
        (
            "reassign-now",
            "reassign-now",
            "fn main[log]():\n  let n = 0\n  for v in [1, 2]:\n    n = v\n  log(f'n is ${n}')\n",
            "fn main[log]():\n  let n = 0\n  for v in [1, 2]:\n    now n = v\n  log(f'n is ${n}')\n",
        ),
    ] {
        let dir = workspace(name, &[("main.lsc", before)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
        let err = text(&out.stderr);
        let source = read(&dir, "main.lsc");
        if !passed_after_fix(&out)
            || err.contains("repairs this error")
            || !err.contains(
                "lsc build: `lsc fix --errors-only --automatic --root-only --prod-prints main.lsc` made these edits",
            )
            || !err.contains(&format!("lsc fix: {rule} at 1 place"))
            || source != after
        {
            failures.push(format!("{name}: {}\nsource:\n{source}", said(&out)));
        }
    }
    let closure = "fn main[log]():\n  let best = 0\n  seen = [3, 5].map(x => if x > 0: best = x else: x)\n  log(f'${seen.length()} ${best}')\n";
    let dir = workspace("reassign-in-closure", &[("main.lsc", closure)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    if out.status.success() || err.contains("lsc fix") || read(&dir, "main.lsc") != closure {
        failures.push(format!("reassign-in-closure: {}", said(&out)));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A build whose fix repaired its first error but not another opens with
/// the error that still stops it, as a plain build of the fixed file would
/// show it, and then names the edits the fix made (a reply that opened with the repaired error sent
/// the reader to the wrong line).
#[test]
fn a_fix_on_build_failure_shows_the_remaining_error_first() {
    let source = "fn main[log]() -> int in 0..255:\n  x = 1\n  x = 2\n  y: int = \"s\"\n  log(f'x is ${x} ${y}')\n  3\n";
    for command in ["build", "check"] {
        let dir = workspace("order", &[("main.lsc", source)]);
        let args: Vec<&str> = if command == "build" {
            vec!["build", "main.lsc", "-o", "main"]
        } else {
            vec!["check", "main.lsc"]
        };
        let out = lsc(&dir, &args, &[]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{command}: {err}");
        // The fixed file's own error, from a build with the fix off.
        let plain = lsc(&dir, &args, &[("LSC_FIX", "off")]);
        let plain_err = text(&plain.stderr);
        let remaining =
            plain_err.lines().find(|l| l.contains(": error: ")).unwrap_or_else(|| panic!("{plain_err}"));
        let first = err.lines().find(|l| l.contains(": error: ")).unwrap_or_else(|| panic!("{err}"));
        assert_eq!(first, remaining, "{command}: {err}");
        assert!(first.starts_with("main.lsc:4:"), "{command}: {first}");
        let edits = err.find("made these edits").unwrap_or_else(|| panic!("{command}: {err}"));
        assert!(edits > err.find(first).unwrap(), "{command}: {err}");
        assert!(err.contains("main.lsc:2: `x = 1` -> `let x = 1`"), "{command}: {err}");
    }
}

/// While another command holds the lock, a held build prints its error
/// before it waits, so the output opens with it, not the wait line; where
/// the other command's fix repaired the file and its own fix found nothing,
/// it says so, and lists no edits as its own.
#[test]
fn a_build_that_waited_for_another_fix_says_so() {
    let dir = workspace("lock-waited", &[("main.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&dir)).unwrap();
    let holder = std::fs::File::create(state(&dir).join("fix.lock")).unwrap();
    holder.lock().unwrap();
    let mut child = spawn_lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(child.try_wait().unwrap().is_none(), "the build ended while another held the lock");
    // The other command's fix.
    std::fs::write(dir.join("main.lsc"), FIXED).unwrap();
    drop(holder);
    let out = child.wait_with_output().unwrap();
    let err = text(&out.stderr);
    // The other command's fix edited the source while this one waited, so
    // it passed only after a fix: exit 3.
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(!err.lines().next().unwrap_or("").contains("waiting for it"), "{err}");
    assert!(
        err.contains("another lsc command ran `lsc fix` in shared source folders while this one waited"),
        "{err}"
    );
    assert!(err.contains("which passed"), "{err}");
    assert!(!err.contains("made these edits"), "{err}");
}

/// A signal while a held build waits for the lock ends it, and the error it
/// held is on its standard error already: it prints it before it waits.
#[cfg(unix)]
#[test]
fn a_signal_while_a_build_waits_prints_its_error() {
    let dir = workspace("lock-signal-build", &[("main.lsc", BROKEN)]);
    std::fs::create_dir_all(state(&dir)).unwrap();
    let holder = std::fs::File::create(state(&dir).join("fix.lock")).unwrap();
    holder.lock().unwrap();
    let mut child = spawn_lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(child.try_wait().unwrap().is_none(), "the build ended while another held the lock");
    let sent = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    drop(holder);
    let err = text(&out.stderr);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(err.contains("main.lsc:3:"), "the held error is printed: {err}");
    assert_eq!(read(&dir, "main.lsc"), BROKEN);
}

/// One fix-off case: its name, its files, what to build, a piece of the
/// line that says where the fix stops or of the error under it, and
/// whether a help's promise is said for after the other errors.
type FixOffCase<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str, &'a str, bool);

/// With the fix off, a failed build whose error promises an `lsc fix` edit
/// runs a dry `lsc fix --errors-only --check` first; where it would write
/// nothing, because another error stops the fix, no line promises the edit
/// and a line names where the fix stops, and the error there follows on
/// its own line (fix_on_build.lsc, `fixFlushChecked`).
/// One program for each kind the tuning corpus's
/// second-run check of an earlier binary found, a second `lsc fix` writing
/// nothing under the same promise, in a shape the fix still
/// leaves unwritten:
/// - a `mut` local whose fix stops at a `mut` parameter of a `str` in
///   another file of the program (door-lock-fsm, vending-machine,
///   archive-pack);
/// - a run that tries bare built-in names (parse-times);
/// - the removed `lsc/base64` whose rewrite stops at an unknown method
///   (hex-encode);
/// - a keyword's rename that a bad literal inside `${...}` stops
///   (bank-teller-sim).
#[test]
fn a_fix_off_failure_promises_no_edit_a_fix_run_would_not_make() {
    // One run writes a lone file's edits past a `mut` str
    // parameter, an optional capability and `main`'s exit status, so these
    // stop the fix only where the fix still writes nothing: a program of two
    // files, or one whose run tries bare built-in names. The optional
    // capability's own no longer stops it (compiler/lsc/fix_dry.test.lsc
    // keeps its stop line's shape).
    let mut_main = "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n";
    let mut_step = "fn step(mut state: str) -> str:\n  state\n";
    let bare = "error struct ParseError:\n  message: str\n\nfn check(text: str) -> int | ParseError:\n  n = text.parseInt()\n  if n is ParseError: return ParseError(message: \"bad\")\n  n\n\nfn step(mut state: str) -> str:\n  state\n\nfn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(check(\"4\"))\n  log(step(\"a\"))\n";
    // (name, files, what to build, a piece of the line that says where the
    // fix stops or the error under it, whether a help's promise is said for
    // after the other errors)
    let cases: Vec<FixOffCase> = vec![
        (
            "mut-param-two-files",
            vec![("main.lsc", mut_main), ("step.lsc", mut_step)],
            ".",
            "a `mut` parameter must be a struct",
            false,
        ),
        (
            "bare-names",
            vec![("main.lsc", bare)],
            "main.lsc",
            "it stops at main.lsc:9:13:\nmain.lsc:9:13: error: a `mut` parameter must be a struct",
            true,
        ),
        (
            "base64",
            vec![(
                "main.lsc",
                "import lsc/base64\n\nfn main[log]():\n  b = \"hi\".bytes()\n  log(base64.encode(b))\n  log(b.toBase64Url())\n",
            )],
            "main.lsc",
            "unknown method `toBase64Url`",
            true,
        ),
        (
            "keyword",
            vec![("main.lsc", "fn main[log]():\n  service = 3\n  log(f'${service} ${2.5 / 1.0:.2f}')\n")],
            "main.lsc",
            "integer literal `2f`",
            true,
        ),
    ];
    for (name, files, target, blocker, waits) in cases {
        let dir = workspace(name, &files);
        let out = lsc(&dir, &["build", target, "-o", "main"], &[("LSC_FIX", "off")]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", said(&out));
        assert!(promises(&err).is_empty(), "{name}: {:?}\n{err}", promises(&err));
        // A help's promise is reworded for after the other errors, not
        // dropped (`heldFlushFixed`).
        if waits {
            assert!(
                err.contains("once the errors `lsc fix` does not repair are fixed")
                    || err.contains("once the errors it doesn't repair are fixed"),
                "{name}: {err}"
            );
        }
        let lines = err.lines().collect::<Vec<_>>();
        let at = lines.iter().position(|l| l.contains("would write nothing here now"));
        assert!(at.is_some(), "{name}: {err}");
        assert_eq!(
            lines.iter().filter(|l| l.contains("would write nothing here now")).count(),
            1,
            "{name}: {err}"
        );
        // The blocking error is on its own line, after the one that says
        // the fix stops at its place.
        let at = at.unwrap();
        let stop = format!("{}\n{}", lines[at], lines.get(at + 1).copied().unwrap_or(""));
        assert!(stop.contains(blocker), "{name}: {err}");
        for (file, source) in &files {
            assert_eq!(read(&dir, file), *source, "{name}");
        }
        assert!(!dir.join(".lightscript").join("fix.log").exists(), "{name}");
        // A check says the same, and `LSC_FIX_VERIFY=off` keeps the
        // promise as the check gives it, running no dry fix.
        let checked = lsc(&dir, &["check", target], &[("LSC_FIX", "off")]);
        assert!(text(&checked.stderr).contains("would write nothing here now"), "{name}: {}", said(&checked));
        let unverified =
            lsc(&dir, &["build", target, "-o", "main"], &[("LSC_FIX", "off"), ("LSC_FIX_VERIFY", "off")]);
        assert!(!promises(&text(&unverified.stderr)).is_empty(), "{name}: {}", said(&unverified));
    }
}

/// With the fix off, a lone file's `mut` str parameter no longer stops the
/// fix: a run writes `let i = 0` past it, so the dry fix would
/// write and the build keeps its promise, with no line after the errors.
#[test]
fn a_fix_off_lone_mut_param_keeps_its_promise() {
    let source = "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n";
    let dir = workspace("mut-param-lone", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(!promises(&err).is_empty(), "{err}");
    assert!(!err.contains("would write nothing here now"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// With the fix off, the line that says the fix would write nothing gives
/// the blocking error a line of its own, at its own place, and says the
/// stand-aside's reason on the line above, at that place (the tuning corpus's 16 rows that
/// glued them into one sentence).
/// The same holds for a load that stops at a module that is not
/// lsc/base64, which says nothing about lsc/base64 (hex-encode#1|1).
#[test]
fn a_fix_off_dry_line_puts_the_blocking_error_on_its_own_line() {
    // (name, source, the error's place, the reason said on the line above
    // it or "" for none, a piece of the error)
    // A stand-aside that quotes its error without "error: " (capability-
    // chain-optional#1|1) is tested as a unit in compiler/lsc/fix_dry.
    // test.lsc: one run writes past that program's optional
    // capability.
    let cases: [(&str, &str, &str, &str, &str); 2] = [
        (
            // The rename's reason is about the name, not the link error
            // that stops it, so no reason is said.
            "rename-blocked",
            "error struct ParseError:\n  message: str\n\nfn check() -> null | nosuch.Failure:\n  null\n\nfn main() -> int:\n  0\n",
            "main.lsc:4:22",
            "",
            "`nosuch` in `nosuch.Failure`",
        ),
        (
            "base64url",
            "import lsc/base64\nimport lsc/base64url\n\nfn main[log]():\n  log(base64.encode(\"a\".bytes()))\n  log(base64url.encode(\"a\".bytes()))\n",
            "main.lsc:2:1",
            "`lsc fix` cannot load this program yet",
            "`import lsc/base64url` names no module",
        ),
    ];
    for (name, source, place, reason, blocker) in cases {
        let dir = workspace(name, &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
        let err = text(&out.stderr);
        let lines = err.lines().collect::<Vec<_>>();
        let at = lines.iter().position(|l| l.contains("would write nothing here now")).expect(&err);
        if reason.is_empty() {
            assert!(lines[at].ends_with(&format!("it stops at {place}:")), "{name}: {err}");
        } else {
            assert!(lines[at].contains(&format!("it stops at {place}, where ")), "{name}: {err}");
            assert!(lines[at].contains(reason), "{name}: {err}");
        }
        assert!(!lines[at].contains(": error: "), "{name}: {err}");
        assert!(!lines[at].contains("lsc does not support a program"), "{name}: {err}");
        let next = lines.get(at + 1).copied().unwrap_or("");
        assert!(next.starts_with(&format!("{place}: error: ")) && next.contains(blocker), "{name}: {err}");
        assert!(!err.contains("may import `lsc/base64` yet"), "{name}: {err}");
    }
}

/// With the fix off, a plain `'0'` inside an f-string's `${...}` (the tuning corpus's
/// session-durations#1|1 and log-error-window#1|1-2): at d40d9cdb the dry
/// fix stopped at that very error, so the help said to make the edit by
/// hand. `single-quote-strings` writes it, so the dry fix
/// would write and the promise stays, true, with no line after the
/// errors. The same-error case itself is tested as units in
/// compiler/lsc/fix_dry.test.lsc (`fixDryOf`, `fixSameParts`): no fix-off
/// build reaches it that a test can name today.
#[test]
fn a_fix_off_quote_inside_an_interpolation_keeps_its_true_promise() {
    let source = "fn main[log]():\n  m = 5\n  log(f'${m.text().padStart(2, '0')}m')\n";
    let dir = workspace("same-error", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(!err.contains("would write nothing here now"), "{err}");
    assert!(!err.contains("make this edit by hand"), "{err}");
    assert!(err.contains("`lsc fix main.lsc` repairs this error"), "{err}");
}

/// With the fix off, a dead `json.JsonError` test in a dependency folder, the
/// only error of a program that imports it (pacific-new-york-site's
/// qa/smoke.lsc, journal.lsc:125): the build's dry fix runs with
/// `--errors-only`, which leaves `dead-type-test` out (`fxBuildLeftOut`), so it
/// stops at that error although a plain `lsc fix` repairs it. The help names
/// that fix and why the build leaves it out, not "make this edit by hand".
#[test]
fn a_fix_off_dead_test_in_a_dependency_names_the_plain_fix() {
    let journal = "import lsc/json\n\npub struct Rec:\n  email: str\n\npub fn enc(r: Rec) -> str | IoError:\n  encoded = json.encode<Rec>(r)\n  if encoded is json.JsonError: return InvalidDataError(message: \"could not be encoded\")\n  encoded\n";
    let deps = "[\n  Dep(name: \"store\", path: \"../store\")\n]\n";
    let prog = "import store\n\nfn main[log]() -> null | IoError:\n  out = store.enc(store.Rec(email: \"a\"))!\n  log(out)\n";
    let dir = workspace(
        "dead-test-dependency",
        &[("store/journal.lsc", journal), ("qa/deps.lsc", deps), ("qa/prog.lsc", prog)],
    );
    let out = lsc(&dir, &["check", "qa/prog.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("this test is never true"), "{err}");
    assert!(!err.contains("make this edit by hand"), "{err}");
    // The build's own fix writes only the program's folder: the error is in the
    // dependency `store`, and the line names the plain fix to run there.
    assert!(err.contains("run `lsc fix store`"), "{err}");
}

/// With the fix off, a built-in name whose rename waits on another error
/// the build does not show, as `nosuch.Failure` (once `testing.Failure`
/// where `lsc/testing` is imported only for its items, which `missing-import`
/// now repairs), still gets the line that names where the
/// fix stops, with that error on its own line and no reason about the name
/// (the tuning corpus's duration-args#1|1-2 at 66a27c18).
#[test]
fn a_fix_off_rename_that_waits_names_the_error_it_waits_on() {
    let source = "import lsc/testing.{expectEqual}\n\nerror struct ParseError:\n  message: str\n\nfn check() -> null | nosuch.Failure:\n  expectEqual(1, 1)!\n  null\n\nfn main() -> int:\n  0\n";
    let dir = workspace("rename-waits", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(promises(&err).is_empty(), "{:?}\n{err}", promises(&err));
    let lines = err.lines().collect::<Vec<_>>();
    let at = lines.iter().position(|l| l.contains("would write nothing here now")).expect(&err);
    assert!(lines[at].ends_with("it stops at main.lsc:6:22:"), "{err}");
    let next = lines.get(at + 1).copied().unwrap_or("");
    assert!(next.starts_with("main.lsc:6:22: error: ") && next.contains("`nosuch`"), "{err}");
}

/// With the fix off, the dry fix leaves no record in the diagnostics log:
/// the user ran a build, not `lsc fix`, so the log holds the build's row
/// and no `fix` row.
#[test]
fn a_fix_off_dry_fix_writes_no_diagnostics_record() {
    // Two files: one run writes a lone file's edits past the
    // `mut` parameter, so only a program of two files stops the fix there.
    let mut_main = "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n";
    let mut_step = "fn step(mut state: str) -> str:\n  state\n";
    let dir = workspace("dry-diagnostics", &[("main.lsc", mut_main), ("step.lsc", mut_step)]);
    // The log's folder must be the user's alone, mode 0700, for a log the
    // user names (diag_log.lsc, `diagPrivateDir`).
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::set_permissions(&logs, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let log = logs.join("diagnostics.jsonl");
    let log_text = log.to_string_lossy().into_owned();
    // As tests/a2_diagnostics_log.rs runs it: no caller label and no size
    // limit from the environment.
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(&dir).args(["build", ".", "-o", "main"]);
    for name in CI_VARIABLES {
        command.env_remove(name);
    }
    for name in [
        "LSC_AGENT",
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLIP_SESSION_ID",
        "LSC_DIAGNOSTICS_LOG_MAX_BYTES",
    ] {
        command.env_remove(name);
    }
    let out = command.env("LSC_FIX", "off").env("LSC_DIAGNOSTICS_LOG", &log_text).output().unwrap();
    let err = text(&out.stderr);
    assert!(err.contains("would write nothing here now"), "{err}");
    let rows = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(rows.contains("\"command\":\"build\""), "rows: {rows}\nstderr: {err}");
    assert!(!rows.contains("\"command\":\"fix\""), "{rows}");
}

/// With the fix off, a failure the fix does repair keeps its promise: the
/// dry fix would write, so the output is as before, with no line about it.
#[test]
fn a_fix_off_failure_the_fix_repairs_keeps_its_promise() {
    let (out, fixed) = build_broken("verified-off", &[], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(!fixed, "{}", said(&out));
    assert!(err.contains("`lsc fix main.lsc` repairs this error"), "{err}");
    assert!(!err.contains("would write nothing"), "{err}");
}

/// One `lsc fix` run writes every edit it can past an error no rule
/// repairs, where that is safe, and still reports that error. One program for each
/// kind the tuning corpus's second-run check found stopping the whole run:
/// - a `mut` parameter of a `str` or `int`, a signature error no rule
///   repairs: the repairs made before it are written, in a file the fix
///   reads alone and in one it links (door-lock-fsm, vending-machine,
///   archive-pack; outline-walk's generator stops the same way);
/// - an optional capability whose help says `lsc fix` leaves the choice:
///   its function is set aside, and `main`'s exit status is still written
///   (capability-chain-optional);
/// - `main -> int | E`, `int` a member of a union, which `main-signature`
///   now writes, also after the built-in-name rename made `E`
///   `MyParseError` (parse-times).
#[test]
fn one_fix_run_writes_past_an_error_no_rule_repairs() {
    // Each program, the one edit its fix makes, from and to, and the
    // error that still stops it.
    let blocked: [(&str, &str, (&str, &str), &str); 3] = [
        (
            "mut-param-lone",
            "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n",
            ("  mut i = 0\n", "  let i = 0\n"),
            "main.lsc:6:13: error: a `mut` parameter must be a struct",
        ),
        (
            "mut-param-linked",
            "fn main[log, fs]():\n  mut i = 0\n  now i = i + 1\n  _ <= fs.exists(\"x\")\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n",
            ("  mut i = 0\n", "  let i = 0\n"),
            "main.lsc:7:13: error: a `mut` parameter must be a struct",
        ),
        (
            "optional-capability",
            "fn inner[clock]() -> int:\n  clock.nowMs()\n\nfn middle[clock]() -> int:\n  inner()\n\nfn maybe[clock?]() -> int:\n  middle()\n\nfn main[clock]() -> int:\n  maybe()\n",
            ("fn main[clock]() -> int:", "fn main[clock]() -> int in 0..255:"),
            "which is optional in `maybe`",
        ),
    ];
    for (name, source, (from, to), still) in blocked {
        let dir = workspace(name, &[("main.lsc", source)]);
        let out = lsc(&dir, &["fix", "main.lsc"], &[]);
        let err = text(&out.stderr);
        let fixed = read(&dir, "main.lsc");
        assert_eq!(out.status.code(), Some(1), "{name}: {}", said(&out));
        assert_eq!(fixed, source.replacen(from, to, 1), "{name}: {err}");
        assert!(err.contains(still), "{name}: {err}");
        // The next run stops at the same error and writes nothing more.
        let again = lsc(&dir, &["fix", "main.lsc"], &[]);
        assert_eq!(read(&dir, "main.lsc"), fixed, "{name}: {}", said(&again));
        assert!(text(&again.stderr).contains(still), "{name}: {}", said(&again));
    }
    // Where it writes nothing, as on main: a program of two files of its
    // own, whose joined text the run would have to cut back into files;
    // `--saturate`, which writes only its own rules' edits; and a program
    // whose run tries its bare built-in names, whose trials leave the
    // blocked text of a result that may not be the one chosen.
    let mut_main = "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n";
    let step = "fn step(mut state: str) -> str:\n  state\n";
    let two = workspace("two-files", &[("main.lsc", mut_main), ("step.lsc", step)]);
    let out = lsc(&two, &["fix", "."], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(text(&out.stderr).contains("a `mut` parameter must be a struct"), "{}", said(&out));
    assert_eq!(read(&two, "main.lsc"), mut_main);
    assert_eq!(read(&two, "step.lsc"), step);
    let one = format!("{mut_main}\n{step}");
    let sat = workspace("saturate", &[("main.lsc", one.as_str())]);
    let out = lsc(&sat, &["fix", "--saturate", "main.lsc"], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(read(&sat, "main.lsc"), one);
    let bare = "error struct ParseError:\n  message: str\n\nfn check(text: str) -> int | ParseError:\n  n = text.parseInt()\n  if n is ParseError: return ParseError(message: \"bad\")\n  n\n\nfn step(mut state: str) -> str:\n  state\n\nfn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(check(\"4\"))\n  log(step(\"a\"))\n";
    let dir = workspace("bare-names", &[("main.lsc", bare)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), bare);
    // `int` a member of `main`'s union, before or after the rename.
    // A nested generic's `>>` before `| int`:
    // its `List` is no exit status either, so the check promises no edit,
    // and the fix, whose edit would leave that error on the line it wrote,
    // writes none.
    let nested = "error struct Bad:\n  message: str\n\nfn main() -> List<List<Bad>> | int:\n  0\n";
    let dir = workspace("nested-member", &[("main.lsc", nested)]);
    let checked = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(!text(&checked.stderr).contains("which `lsc fix` makes"), "{}", said(&checked));
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), nested, "{}", said(&out));
    // A union in one pair of parentheses is written inside them; an alias
    // of one gets no promise and no edit, since the rule does not rewrite
    // through it.
    let paren = "error struct Bad:\n  message: str\n\nfn main() -> (int | Bad):\n  0\n";
    let dir = workspace("paren-member", &[("main.lsc", paren)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(
        read(&dir, "main.lsc"),
        paren.replace("(int | Bad)", "(int in 0..255 | Bad)"),
        "{}",
        said(&out)
    );
    // A range wider than an exit status beside an alias of error structs,
    // as the tuning corpus's parallel-squares#1|2 and #3|2 declare `main`: the rule
    // writes only a plain `int`, so the check promises no edit, and `lsc
    // fix` writes none.
    let ranged =
        "import lsc/testing\n\nfn main[args, log, task]() -> int in 0..1000000 | testing.Failure:\n  0\n";
    let dir = workspace("ranged-member", &[("main.lsc", ranged)]);
    let checked = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let said_check = text(&checked.stderr);
    assert!(said_check.contains("`main` returns an exit status"), "{said_check}");
    assert!(!said_check.contains("which `lsc fix` makes"), "{said_check}");
    assert!(!said_check.contains("repairs this error"), "{said_check}");
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), ranged, "{}", said(&out));
    let alias = "error struct Bad:\n  message: str\n\ntype Code = int | Bad\n\nfn main() -> Code:\n  0\n";
    let dir = workspace("alias-member", &[("main.lsc", alias)]);
    let checked = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(!text(&checked.stderr).contains("which `lsc fix` makes"), "{}", said(&checked));
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), alias, "{}", said(&out));
    let members: [(&str, &str, &str); 2] = [
        (
            "int-member",
            "error struct Bad:\n  message: str\n\nfn main() -> Bad | int:\n  0\n",
            "-> Bad | int in 0..255:",
        ),
        (
            "renamed-member",
            "error struct ParseError:\n  message: str\n\nfn main() -> int | ParseError:\n  0\n",
            "-> int in 0..255 | MyParseError:",
        ),
    ];
    for (name, source, written) in members {
        let dir = workspace(name, &[("main.lsc", source)]);
        let out = lsc(&dir, &["fix", "main.lsc"], &[]);
        let fixed = read(&dir, "main.lsc");
        assert_eq!(out.status.code(), Some(0), "{name}: {}", said(&out));
        assert!(fixed.contains(written), "{name}: {fixed}");
        let built = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        assert!(built.status.success(), "{name}: {}", said(&built));
    }
}

/// A blocked write is written as a fix that ends with its text writes it:
/// a line a repair emptied goes, and a step's note goes with its edit. A
/// file with its setuid bit is not written, the reason is said, and no
/// edit counts.
#[test]
fn a_blocked_write_drops_emptied_lines_keeps_notes_and_refuses_a_setuid_file() {
    let step = "\nfn step(mut state: str) -> str:\n  state\n";
    let emptied = format!(
        "fn fail() -> IoError:\n  IoError(\n    kind: \"notFound\",\n    message: \"gone\"\n  )\n{step}\nfn main[log]():\n  log(step(\"a\"))\n  e = fail()\n  log(e.message)\n"
    );
    let dir = workspace("blocked-emptied", &[("main.lsc", emptied.as_str())]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(
        read(&dir, "main.lsc"),
        emptied.replace("  IoError(\n    kind: \"notFound\",\n", "  NotFoundError(\n"),
        "{}",
        said(&out)
    );
    assert!(text(&out.stderr).contains("a `mut` parameter must be a struct"), "{}", said(&out));
    let counted = format!(
        "fn count() -> int:\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  runs\n{step}\nfn main[log]():\n  log(count())\n  log(step(\"a\"))\n"
    );
    let dir = workspace("blocked-note", &[("main.lsc", counted.as_str())]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(
        read(&dir, "main.lsc"),
        counted.replace("runs + 1", "runs.add(1, saturate)"),
        "{}",
        said(&out)
    );
    assert!(text(&out.stderr).contains("main.lsc:4: note: `runs.add(1, saturate)`"), "{}", said(&out));
    let plain = format!("fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n{step}");
    let dir = workspace("blocked-setuid", &[("main.lsc", plain.as_str())]);
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join("main.lsc"), std::fs::Permissions::from_mode(0o4644)).unwrap();
    }
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(read(&dir, "main.lsc"), plain, "{err}");
    assert!(err.contains("main.lsc: wrote none of its edits: a file with a setuid"), "{err}");
    assert!(!err.contains("made 1 edit"), "{err}");
    // `--check` plans without writing source or metadata. An unwritable
    // existing log folder must not block a dry repair.
    let dir = workspace("blocked-log-check", &[("main.lsc", plain.as_str())]);
    let logs = state(&dir);
    std::fs::create_dir_all(&logs).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o555)).unwrap();
    }
    let out = lsc(&dir, &["fix", "--check", "main.lsc"], &[("LSC_FIX_LOG", "")]);
    let err = text(&out.stderr);
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // The repair is dry, but the fixture still has the unrepairable
    // `mut str` parameter error, so failure takes precedence over changed.
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("a `mut` parameter must be a struct, not `str`"), "{err}");
    assert!(err.contains("would fix"), "{err}");
    assert!(!err.contains("wrote none of its edits"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), plain, "{err}");
    assert_eq!(std::fs::read_dir(&logs).unwrap().count(), 0, "--check wrote metadata: {err}");
}

/// The built-in-name rename keeps a type test of the built-in: in
/// `h is ParseError`, where `h` is `int.parse(text)`'s `int | ParseError`,
/// the test is the built-in's, and stays `ParseError` while the program's
/// own `error struct ParseError` becomes `MyParseError`.
#[test]
fn the_built_in_rename_keeps_a_type_test_of_the_built_in() {
    let source = "error struct ParseError:\n  message: str\n\nfn hour(text: str) -> int | ParseError:\n  h = int.parse(text)\n  if h is ParseError:\n    return ParseError(message: \"invalid hour\")\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(r)\n";
    let want = "error struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is ParseError:\n    return MyParseError(message: \"invalid hour\")\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(r)\n";
    let dir = workspace("renamed-type-test", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(read(&dir, "main.lsc"), want, "{err}");
    assert!(!err.contains("this test is never true"), "{err}");
    // A second run writes nothing more.
    let again = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), want, "{}", said(&again));
}

/// The same for a negated test: `h is not ParseError`, which the rename
/// writes `h is not MyParseError`, always true, goes back to the built-in.
#[test]
fn the_built_in_rename_keeps_a_negated_type_test_of_the_built_in() {
    let source = "error struct ParseError:\n  message: str\n\nfn hour(text: str) -> int | ParseError:\n  h = int.parse(text)\n  if h is not ParseError:\n    return h\n  ParseError(message: \"invalid hour\")\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(r)\n";
    let want = "error struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is not ParseError:\n    return h\n  MyParseError(message: \"invalid hour\")\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(r)\n";
    let dir = workspace("renamed-negated-test", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(read(&dir, "main.lsc"), want, "{err}");
    assert!(!err.contains("this test is always true"), "{err}");
}

/// A test of the program's own renamed-looking type on a value that does
/// not hold the built-in is left as it is: the repair writes a test back
/// only where the value's union holds the built-in.
#[test]
fn a_type_test_whose_value_holds_no_built_in_is_left() {
    let source = "error struct MyParseError:\n  message: str\n\nfn pick(n: int) -> int | null:\n  if n > 0:\n    return n\n  null\n\nfn main[log]():\n  h = pick(3)\n  if h is MyParseError:\n    log(\"no\")\n";
    let dir = workspace("own-type-test", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), source, "{}", said(&out));
    assert!(text(&out.stderr).contains("this test is never true"), "{}", said(&out));
}

/// A `MyParseError` the program wrote by hand, tested on a value that
/// holds the built-in `ParseError`, is the program's own dead test: the
/// rename wrote no name this run, so the repair leaves it and the check's
/// own error stands.
#[test]
fn a_hand_written_renamed_name_on_a_built_in_value_is_left() {
    let source = "error struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is MyParseError:\n    return MyParseError(message: \"invalid hour\")\n  if h is ParseError:\n    return MyParseError(message: h.message)\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(r)\n";
    let dir = workspace("hand-written-renamed-test", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), source, "{}", said(&out));
    assert!(text(&out.stderr).contains("this test is never true: `MyParseError`"), "{}", said(&out));
}

/// The same in a program of two modules: `util`'s own `ParseError` is
/// renamed to `MyParseError` in `util`, and the root's hand-written
/// `MyParseError` test on a built-in value is left, with its error: the
/// rename wrote that name in `util`, not in the root.
#[test]
fn a_hand_written_renamed_name_in_another_module_is_left() {
    let util = "error struct ParseError:\n  message: str\n\npub fn check(n: int) -> int | ParseError:\n  if n < 0:\n    return ParseError(message: \"negative\")\n  n\n";
    let main = "import util\n\nerror struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is MyParseError:\n    return MyParseError(message: \"invalid hour\")\n  if h is ParseError:\n    return MyParseError(message: h.message)\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(util.check(r))\n";
    let dir = workspace("hand-written-renamed-two-modules", &[("main.lsc", main), ("util/util.lsc", util)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(read(&dir, "util/util.lsc").contains("error struct MyParseError"), "util was not renamed: {err}");
    assert_eq!(read(&dir, "main.lsc"), main, "{err}");
    assert!(err.contains("this test is never true: `MyParseError`"), "{err}");
}

/// The same where the root also names `util`'s item qualified, as
/// `util.ParseError`: the rename writes `util.MyParseError` there, a
/// qualified use, so the root's hand-written test is still left.
#[test]
fn a_hand_written_renamed_name_beside_a_qualified_use_is_left() {
    let util = "pub error struct ParseError:\n  message: str\n\npub fn check(n: int) -> int | ParseError:\n  if n < 0:\n    return ParseError(message: \"negative\")\n  n\n";
    let main = "import util\n\nerror struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is MyParseError:\n    return MyParseError(message: \"invalid hour\")\n  if h is ParseError:\n    return MyParseError(message: h.message)\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    c = util.check(r)\n    if c is util.ParseError:\n      log(c.message)\n    else:\n      log(c)\n";
    let dir = workspace("hand-written-renamed-qualified", &[("main.lsc", main), ("util/util.lsc", util)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let err = text(&out.stderr);
    let fixed = read(&dir, "main.lsc");
    assert!(read(&dir, "util/util.lsc").contains("error struct MyParseError"), "util was not renamed: {err}");
    assert!(fixed.contains("c is util.MyParseError"), "the qualified use was not renamed:\n{fixed}\n{err}");
    assert!(fixed.contains("if h is MyParseError:"), "the hand-written test was rewritten:\n{fixed}\n{err}");
    assert!(err.contains("this test is never true: `MyParseError`"), "{err}");
}

/// The same in a module the root does not reach: the root's own
/// `ParseError` is renamed to `MyParseError`, and an unimported module's
/// hand-written `MyParseError` test on a built-in value is left, with its
/// error. Each such module is loaded as its own root, so the root's
/// record names none of its modules.
#[test]
fn a_hand_written_renamed_name_in_an_unreached_module_is_left() {
    let main = "error struct ParseError:\n  message: str\n\nfn check(n: int) -> int | ParseError:\n  if n < 0:\n    return ParseError(message: \"negative\")\n  n\n\nfn main[log]():\n  log(check(3))\n";
    let tool = "error struct MyParseError:\n  message: str\n\npub fn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is MyParseError:\n    return MyParseError(message: \"invalid hour\")\n  if h is ParseError:\n    return MyParseError(message: h.message)\n  h\n";
    let dir = workspace(
        "hand-written-renamed-unreached",
        &[
            ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
            ("app/main.lsc", main),
            ("app/tools/tool.lsc", tool),
        ],
    );
    let out = lsc(&dir, &["fix", "app"], &[]);
    let err = text(&out.stderr);
    assert!(
        read(&dir, "app/main.lsc").contains("error struct MyParseError"),
        "the root was not renamed: {err}"
    );
    assert_eq!(read(&dir, "app/tools/tool.lsc"), tool, "{err}");
    assert!(err.contains("this test is never true: `MyParseError`"), "{err}");
}

/// The same beside a `--dep` package's rename: the dependency's root
/// module has the path `[]`, as the program's does, so the record keys
/// the module by its package too, and the program's hand-written test is
/// left, with its error.
#[test]
fn a_hand_written_renamed_name_beside_a_dependency_s_rename_is_left() {
    let util = "pub error struct ParseError:\n  message: str\n\npub fn check(n: int) -> int | ParseError:\n  if n < 0:\n    return ParseError(message: \"negative\")\n  n\n";
    let main = "import util\n\nerror struct MyParseError:\n  message: str\n\nfn hour(text: str) -> int | MyParseError:\n  h = int.parse(text)\n  if h is MyParseError:\n    return MyParseError(message: \"invalid hour\")\n  if h is ParseError:\n    return MyParseError(message: h.message)\n  h\n\nfn main[log]():\n  r = hour(\"7\")\n  if r is int:\n    log(util.check(r))\n";
    let dir =
        workspace("hand-written-renamed-dependency", &[("app/main.lsc", main), ("util/util.lsc", util)]);
    let out = lsc(&dir, &["fix", "--dep", "util=util", "app/main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(
        err.contains("lsc fix renamed your `error struct ParseError` to `MyParseError`"),
        "the dependency's rename was not said: {err}"
    );
    assert!(
        read(&dir, "util/util.lsc").contains("pub error struct MyParseError:"),
        "the dependency was not repaired: {err}"
    );
    assert_eq!(read(&dir, "app/main.lsc"), main, "{err}");
    assert!(err.contains("this test is never true: `MyParseError`"), "{err}");
}

/// A plain `'0'` inside an f-string's `${...}`, as Python writes one there:
/// the build's one `lsc fix` run writes it as `"0"`, beside a plain quote
/// outside the string and where the file holds no other, so the build
/// passes after it and no next run is left to keep the quote's promise
/// (the tuning corpus's session-durations and log-error-window rows).
#[test]
fn one_fix_run_writes_the_plain_quotes_inside_an_interpolation() {
    for (name, source) in [
        (
            "quote-and-inner-quote",
            "fn main[log]():\n  label = 'time'\n  m = 5\n  log(f'${label} ${m.text(width: 2, fill: '0')}')\n",
        ),
        ("inner-quote-only", "fn main[log]():\n  m = 5\n  log(f'${m.text(width: 2, fill: '0')}')\n"),
    ] {
        let dir = workspace(name, &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        let fixed = read(&dir, "main.lsc");
        assert_eq!(out.status.code(), Some(3), "{name}: {}", said(&out));
        assert!(fixed.contains("fill: \"0\")"), "{name}: {fixed}");
    }
    // A one-character `'7'` inside `${...}` compared with a byte: written
    // `"7"` first, then `char-literals` writes `char'7'` where the checker
    // finds an integer there, in the same build.
    let source = "fn main[log]():\n  for c in \"70\".bytes():\n    log(f'${c == '7'}')\n";
    let dir = workspace("inner-quote-byte", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let fixed = read(&dir, "main.lsc");
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(fixed.contains("${c == char'7'}"), "{fixed}");
}

/// A load that stops at an import of a module lsc doesn't carry, which the
/// file reads (so `no-module-imports` leaves it), keeps its error and place: `lsc fix` stands aside with that error after its
/// reason, a build's own fix says it, and a fix-off build's dry line stops
/// at its place with the error on its own line. An import of `lsc/crypto`,
/// whose help names base64, takes the same path (the tuning corpus's
/// replay at 194a2025: 36 such rows).
#[test]
fn a_load_that_stops_at_a_missing_module_keeps_its_error_and_place() {
    let source = "import lsc/nosuch\n\nfn main[log]():\n  log(nosuch.count())\n";
    let dir = workspace("load-nosuch", &[("main.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "--check", "main.lsc"], &[]);
    let err = said(&fixed);
    assert!(
        err.contains("then does the rest: main.lsc:1:1: error: `import lsc/nosuch` names no module"),
        "{err}"
    );
    let built = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let err = said(&built);
    assert!(err.contains("main.lsc:1:1: error: `import lsc/nosuch` names no module"), "{err}");
    let crypto = "import lsc/crypto\n\nfn main[log]():\n  log(crypto.sha256(\"a\"))\n";
    let dir = workspace("load-crypto", &[("main.lsc", crypto)]);
    let out = lsc(&dir, &["fix", "--check", "main.lsc"], &[]);
    let err = said(&out);
    assert!(
        err.contains("then does the rest: main.lsc:1:1: error: `import lsc/crypto` names no module"),
        "{err}"
    );
    // With the fix off, a promise past the load (lsc/base64's waiting
    // help) starts the dry fix, which stops at the missing module.
    let both = "import lsc/base64\nimport lsc/nosuch\n\nfn main[log]():\n  log(base64.encode(\"a\".bytes()))\n  log(nosuch.count())\n";
    let dir = workspace("load-base64-nosuch", &[("main.lsc", both)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    let lines = err.lines().collect::<Vec<_>>();
    let at = lines.iter().position(|l| l.contains("would write nothing here now")).expect(&err);
    assert!(lines[at].contains("it stops at main.lsc:2:1, where "), "{err}");
    assert!(lines[at + 1].starts_with("main.lsc:2:1: error: `import lsc/nosuch` names no module"), "{err}");
}

/// A module of the program's own named `base64` loads as any other module
/// does: `lsc fix` reports its error as lsc does, as for a module named
/// `util`, and does not stand aside as for an import of lsc's removed
/// `lsc/base64` family (fix_sources.lsc, `fxBase64LoadStop`).
#[test]
fn a_module_of_the_programs_own_named_base64_loads_as_any_other() {
    for name in ["base64", "util"] {
        let main = format!("import {name}\n\nfn main[log]():\n  log({name}.two())\n");
        let module = "pub fn two() -> int:\n  x = (1\n";
        let file = format!("{name}/{name}.lsc");
        let dir = workspace(&format!("own-{name}"), &[("main.lsc", &main), (&file, module)]);
        let out = lsc(&dir, &["fix", "--check", "main.lsc"], &[]);
        let err = text(&out.stderr);
        assert!(
            err.contains(&format!("{file}:3:1: error: expected `)`, found end of file")),
            "{name}: {err}"
        );
        assert!(!err.contains("does not support"), "{name}: {err}");
    }
}

/// Python's `f"..."` with a `{expr}` that is not a bare name, as
/// `f"line has {parts.length()} parts"`, and a plain `"..."` with a `${x}`:
/// the first error's help names `lsc fix`, so the build runs its own fix,
/// which writes `f'...'` with each `${expr}`, and builds again. Before,
/// the f-string help named no `lsc fix`, so the build ran none and kept the
/// error that a plain `lsc fix` repairs (the tuning corpus's replay on main
/// 34e720c0: 40 of 75 auto-arm rows).
#[test]
fn a_build_fix_writes_a_python_f_string_and_a_plain_interpolation() {
    let cases = [
        (
            "call",
            "fn main[log]():\n  parts = [\"a\", \"b\"]\n  log(f\"line has {parts.length()} parts, not 2\")\n",
            "fn main[log]():\n  parts = [\"a\", \"b\"]\n  log(f'line has ${parts.length()} parts, not 2')\n",
            "line has 2 parts, not 2\n",
        ),
        (
            "name",
            "fn main[log]():\n  line = \"x\"\n  log(f\"unknown command: {line}\")\n",
            "fn main[log]():\n  line = \"x\"\n  log(f'unknown command: ${line}')\n",
            "unknown command: x\n",
        ),
        (
            "braces",
            "fn main[log]():\n  x = 3\n  log(f\"{{x}} is {x}\")\n",
            "fn main[log]():\n  x = 3\n  log(f'\\{x} is ${x}')\n",
            "{x} is 3\n",
        ),
        (
            "plain",
            "fn main[log]():\n  name = \"x\"\n  log(\"hello ${name}\")\n",
            "fn main[log]():\n  name = \"x\"\n  log(f'hello ${name}')\n",
            "hello x\n",
        ),
    ];
    for (name, source, fixed, output) in cases {
        let dir = workspace(&format!("python-f-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        let err = text(&out.stderr);
        assert!(passed_after_fix(&out), "{name}: {}", said(&out));
        assert!(err.contains("lsc fix: literal-prefixes at 1 place"), "{name}: {err}");
        assert_eq!(read(&dir, "main.lsc"), fixed, "{name}");
        let ran = Command::new(dir.join("main")).output().unwrap();
        assert_eq!(text(&ran.stdout), output, "{name}");
    }
}

/// A format spec, which has no clean LightScript spelling the fix can
/// prove, and a name the file never writes, keep their error: the build
/// writes nothing.
#[test]
fn a_build_fix_leaves_a_python_f_string_with_a_format_spec() {
    for (name, source) in [
        ("spec", "fn main[log]():\n  x = 3\n  log(f\"{x:.2f}\")\n"),
        ("unknown", "fn main[log]():\n  log(f\"got {len(parts)}\")\n"),
    ] {
        let dir = workspace(&format!("python-f-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", said(&out));
        assert!(text(&out.stderr).contains("an f-string is"), "{name}: {}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), source, "{name}");
    }
}

/// Shell-like plain strings containing `${...}` with an unknown variable
/// (`${T}`) or a `#` parameter expansion (`${ORIGIN#https://}`, even when
/// `ORIGIN` is declared in the file) are ambiguous with literal `\${`:
/// neither `lsc check` nor `lsc build` under `LSC_FIX=on` (nor an explicit
/// `lsc fix`) promises an edit or rewrites them to `f'...'`.
#[test]
fn a_build_fix_leaves_shell_like_plain_strings_with_dollar_brace() {
    for (name, source) in [
        ("shell-case", "fn main[log]():\n  a = \"case \\\"${ORIGIN#https://}\\\" in x\"\n  log(a)\n"),
        ("shell-hash-unknown", "fn main[log]():\n  b = \"x ${ORIGIN#https://} y\"\n  log(b)\n"),
        (
            "shell-hash-known-name",
            "fn main[log]():\n  ORIGIN = \"https://example.com\"\n  b = \"x ${ORIGIN#https://} y\"\n  log(b)\n",
        ),
        ("shell-unknown-name", "fn main[log]():\n  c = \"x ${T}op y\"\n  log(c)\n"),
    ] {
        for args in
            [&["check", "main.lsc"][..], &["build", "main.lsc", "-o", "main"][..], &["fix", "main.lsc"][..]]
        {
            let dir = workspace(&format!("plain-shell-{name}"), &[("main.lsc", source)]);
            let out = lsc(&dir, args, &[("LSC_FIX", "on")]);
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{name} {args:?}: {}", said(&out));
            assert!(err.contains("a plain `\"...\"` does not interpolate"), "{name} {args:?}: {err}");
            assert!(!err.contains("makes this edit"), "{name} {args:?}: {err}");
            assert!(!err.contains("ran `lsc fix"), "{name} {args:?}: {err}");
            assert_eq!(read(&dir, "main.lsc"), source, "{name} {args:?}");
        }
    }
}

/// Python's `f"bad lines: {bad_lines.join(", ")}"` (the tuning corpus's
/// ledger-workers#1|4): the `"` inside the braces ends the string, so the
/// rule writes nothing there. Its help names no `lsc fix` edit but says to
/// fix this one by hand, so the build runs no fix and writes nothing.
#[test]
fn a_python_f_string_the_fix_cannot_write_promises_no_edit() {
    let source = "fn main[log]():\n  bad_lines = [\"a\"]\n  log(f\"bad lines: {bad_lines.join(\", \")}\")\n";
    let dir = workspace("python-f-nested-quote", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("an f-string is"), "{err}");
    assert!(err.contains("fix this one by hand"), "{err}");
    assert!(!err.contains("makes this edit"), "{err}");
    assert!(!err.contains("ran `lsc fix"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// A built-in's calls written without their wait, as models write them
/// (the tuning corpus's replay of ca969ee6: 50 rows whose first error was this).
const NO_WAITS: &str = "fn main[fs, log]() -> int in 0..255:
  text = fs.readTextStrict(\"config.json\")
  if text is IoError:
    log.err(\"bad config\")
    return 1
  0
";

const WAITED: &str = "fn main[fs, log]() -> int in 0..255:
  text <= fs.readTextStrict(\"config.json\")
  if text is IoError:
    log.error(\"bad config\")
    return 1
  0
";

/// A build with `LSC_FIX=on` of a program whose `fs.readTextStrict` misses
/// its wait and that writes the old `log.err` fixes both and builds: the
/// checker's help says `lsc fix` adds the wait, and writes the old log
/// write as its log line, `log.error(x)` (`log-lines`, step B of
/// the infallible-log-writes design), so the build runs its fix.
#[test]
fn a_build_writes_the_wait_of_a_capability_call_and_a_log_write() {
    let dir = workspace("builtin-waits", &[("main.lsc", NO_WAITS)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("`text = fs.readTextStrict(\"config.json\")` -> `text <= fs.readTextStrict(\"config.json\")`  [missing-wait]"), "{}", said(&out));
    assert!(
        err.contains("`log.err(\"bad config\")` -> `log.error(\"bad config\")`  [log-lines]"),
        "{}",
        said(&out)
    );
    assert_eq!(read(&dir, "main.lsc"), WAITED);
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    assert!(text(&ran.stderr).contains("bad config"), "{}", said(&ran));
}

/// The help promises the edit exactly where the fix writes it: a call at a
/// site the fix writes says `lsc fix <file>` adds the wait, and the first
/// line says it repairs the errors; an old log write that is a block's
/// value, a `random` draw and a call past an `or` keep their error with no
/// promise.
#[test]
fn the_help_of_a_missing_wait_promises_only_the_waits_the_fix_writes() {
    let promised = workspace("builtin-waits-help", &[("main.lsc", NO_WAITS)]);
    let out = lsc(&promised, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs 2 of these 2 errors"), "{}", said(&out));
    assert_eq!(err.matches("help: `lsc fix <file>` adds the wait").count(), 1, "{}", said(&out));
    assert_eq!(
        err.matches("`log.err` is gone: write `log.error(...)`, a log line, which never fails or waits")
            .count(),
        1,
        "{}",
        said(&out)
    );
    assert_eq!(err.matches("help: `lsc fix <file>` makes this edit").count(), 1, "{}", said(&out));
    // The old log write, a type error too since step B, stops the check
    // before the waits, so it has a program of its own.
    let kept_log = "fn note[log](text: str) -> null | IoError:
  log.err(text)

fn main() -> null | IoError:
  null
";
    let kept = "fn roll[random]() -> int | IoError:
  n = random.int(1, 6)
  n

fn either[fs](path: str) -> bool | IoError:
  false or fs.exists(path)!

fn main() -> null | IoError:
  null
";
    for (name, source, error) in [
        ("builtin-waits-kept-log", kept_log, "`log.err` is gone: write `log.error(...)`"),
        ("builtin-waits-kept", kept, "`fs.exists` waits for I/O"),
    ] {
        let dir = workspace(name, &[("main.lsc", source)]);
        let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        let err = text(&out.stderr);
        assert!(err.contains(error), "{}", said(&out));
        assert!(!err.contains("adds the wait"), "no promise where the fix writes nothing:\n{}", said(&out));
        assert!(!err.contains("makes this edit"), "no promise where the fix writes nothing:\n{}", said(&out));
        assert!(!err.contains("lsc fix main.lsc"), "{}", said(&out));
        let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
        assert_eq!(read(&dir, "main.lsc"), source, "{}", said(&fixed));
    }
}

/// A Reader's and a Writer's call take the wait too: a Writer's statement
/// `await`, a Reader's binding `<=`.
#[test]
fn lsc_fix_writes_the_wait_of_a_readers_and_a_writers_call() {
    let source = "fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  w.writeLine(\"hi\")!
  input = stdio.input.reader().readText()!
  await w.writeLine(input)!
  null
";
    let dir = workspace("builtin-waits-streams", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    let fixed = read(&dir, "main.lsc");
    assert!(fixed.contains("  await w.writeLine(\"hi\")!\n"), "{fixed}\n{}", said(&out));
    assert!(fixed.contains("  input <= stdio.input.reader().readText()!\n"), "{fixed}\n{}", said(&out));
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(check.status.success(), "{}", said(&check));
}

/// A Reader's or a Writer's call never gets the drop form: `w.writeLine(x)`
/// in a function that returns `IoError` is not silently dropped. Where the
/// call has no `!`, `await` alone would leave "the error is dropped", so
/// `lsc fix` writes nothing and the error stays visible; with a `!` it
/// writes `await w.writeLine(x)!`. No `_ <=` is written for any Reader or
/// Writer call.
#[test]
fn a_readers_and_a_writers_call_is_never_given_the_drop_form() {
    let bare = "fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  w.writeLine(\"hi\")
  r = stdio.input.reader()
  r.readText()
  null
";
    let dir = workspace("builtin-waits-no-drop", &[("main.lsc", bare)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let fixed = read(&dir, "main.lsc");
    assert!(!fixed.contains("_ <="), "no drop form for a Reader or a Writer:\n{fixed}\n{}", said(&out));
    assert!(!out.status.success(), "the dropped error stays an error:\n{}", said(&out));
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(text(&check.stderr).contains("error"), "{}", said(&check));
    let bang = "fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  w.writeLine(\"hi\")!
  null
";
    let dir = workspace("builtin-waits-no-drop-bang", &[("main.lsc", bang)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    let fixed = read(&dir, "main.lsc");
    assert!(
        fixed.contains("  await w.writeLine(\"hi\")!\n") && !fixed.contains("_ <="),
        "{fixed}\n{}",
        said(&out)
    );
}

/// The promise a Reader's or a Writer's missing wait makes (typer_infer.lsc,
/// the `lsc-builtin` branch) and the sites that carry one: a failed check names `lsc fix` on its
/// first line and says "`lsc fix <file>` adds the wait" for a Reader's binding, a Writer's
/// statement, a built-in at an `if` head and after `return`; a Writer's
/// binding, which `lsc fix` writes only as a plain `x = w.f()`, carries none.
#[test]
fn the_help_of_a_readers_and_a_writers_missing_wait_promises_where_the_fix_writes() {
    let promised: [(&str, &str, usize); 5] = [
        (
            "writer-statement",
            "fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  w.writeLine(\"hi\")!
  null
",
            1,
        ),
        (
            "reader-binding",
            "fn main[stdio]() -> null | IoError:
  input = stdio.input.reader().readText()!
  _ <= stdio.output.writer().writeLine(input)
  null
",
            1,
        ),
        (
            "if-head",
            "fn load[fs](path: str) -> List<int> | IoError:
  if not fs.exists(path)!: return []
  [1]

fn main() -> null:
  null
",
            1,
        ),
        (
            "after-return",
            "fn read[fs](p: str) -> str | IoError:
  return fs.readTextStrict(p)

fn main() -> null:
  null
",
            1,
        ),
        (
            "reader-binding-named",
            "fn main[stdio]() -> null | IoError:
  r = stdio.input.reader()
  text = r.readText()!
  await stdio.output.writer().writeLine(text)!
  null
",
            1,
        ),
    ];
    for (name, source, waits) in promised {
        let dir = workspace(&format!("promise-{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        let err = text(&out.stderr);
        let first = err.lines().next().unwrap_or("");
        assert!(first.starts_with("`lsc fix main.lsc` repairs"), "{name}: {}", said(&out));
        assert_eq!(
            err.matches("help: `lsc fix <file>` adds the wait").count(),
            waits,
            "{name}: {}",
            said(&out)
        );
    }
    let binding = "fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  x = w.writeLine(\"hi\")
  null
";
    let dir = workspace("promise-writer-binding", &[("main.lsc", binding)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("a Writer's `writeLine` waits for I/O"), "{}", said(&out));
    assert!(!err.contains("adds the wait"), "a Writer's binding carries no promise:\n{}", said(&out));
}

/// A call in parentheses takes the wait where a bare one does: a binding, `_ =`, `return`, an `if`
/// head and a statement each say `lsc fix <file>` adds the wait, the fix writes it
/// and keeps the parentheses, and a build with `LSC_FIX=on` builds the
/// result and the program runs. A promise the fix did not keep would leave
/// an error after `lsc fix`: the second check is clean.
#[test]
fn a_parenthesized_built_ins_wait_is_promised_and_written() {
    let source = "fn read[fs](p: str) -> str | IoError:
  x = (fs.readTextStrict(p))
  x!

fn typed[fs](p: str) -> str | IoError:
  x: str | IoError = ((fs.readTextStrict(p)))
  x!

fn back[fs](p: str) -> bool | IoError:
  return (fs.exists(p))!

fn head[fs](p: str) -> bool | IoError:
  if not (fs.exists(p))!: return false
  true

fn drop[fs](p: str):
  _ = (fs.remove(p))

fn stmt[fs](p: str) -> null | IoError:
  (fs.remove(p))!
  null

fn main[fs]() -> int in 0..255 | IoError:
  path = \"paren-wait.txt\"
  await fs.writeText(path, \"hi\")!
  text <= read(path)
  if text is IoError: return 1
  ok <= head(path)
  if ok is IoError or not ok: return 2
  await drop(path)
  0
";
    let dir = workspace("paren-waits", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs 6 of these 6 errors"), "{}", said(&out));
    assert_eq!(err.matches("help: `lsc fix <file>` adds the wait").count(), 6, "{}", said(&out));
    let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
    let after = read(&dir, "main.lsc");
    for written in [
        "x <= (fs.readTextStrict(p))",
        "x: str | IoError <= ((fs.readTextStrict(p)))",
        "return await (fs.exists(p))!",
        "if not (fs.exists(p)).await!: return false",
        "_ <= (fs.remove(p))",
        "await (fs.remove(p))!",
    ] {
        assert!(after.contains(written), "{written}:\n{after}\n{}", said(&fixed));
    }
    let again = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(!text(&again.stderr).contains("waits for I/O"), "{}", said(&again));
    let built = workspace("paren-waits-build", &[("main.lsc", source)]);
    let out = lsc(&built, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let ran = Command::new(built.join("main")).current_dir(&built).output().unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
}

/// An old log write that ends in `!` keeps its error and gets no edit: a
/// log line has nothing to pass up, and dropping the `!` would change what
/// the program does, so its help says how to act on a lost line and
/// promises nothing. The same write with no `!` says `lsc fix` makes the
/// edit (step B of the infallible-log-writes design).
#[test]
fn a_log_write_with_a_bang_keeps_its_error_with_no_edit() {
    let source = "fn main[log]() -> null | IoError:
  log.err(\"x\")!
  null
";
    let dir = workspace("log-bang-help", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("`log.err` is gone: write `log.error(...)`"), "{}", said(&out));
    assert!(
        err.contains("help: `!` after a log line has nothing to pass up: a log line doesn't fail or wait: to act on a lost line, write `w <= stdio.error.write(...)` with `[stdio.error]`"),
        "{}",
        said(&out)
    );
    assert!(!err.contains("adds the wait") && !err.contains("makes this edit"), "{}", said(&out));
    let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), source, "{}", said(&fixed));
    let bare = "fn main[log]() -> null | IoError:
  log.err(\"x\")
  null
";
    let dir = workspace("log-bare-help", &[("main.lsc", bare)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(text(&out.stderr).contains("help: `lsc fix <file>` makes this edit"), "{}", said(&out));
}

/// The help of an old log write that already ends in `!` (the tuning
/// corpus's int-stats#1|3, `log.err("invalid input: " + line)!`) names the
/// `!` once, never two, and `lsc fix` leaves the line as it is.
#[test]
fn the_help_of_a_log_write_that_ends_in_a_bang_has_no_doubled_bang() {
    let source = "fn main[log]() -> int in 0..255 | ParseError:
  line = \"x\"
  if line == \"\":
    log.err(\"invalid input: \" + line)!
    return 2
  0
";
    let dir = workspace("log-bang-wording", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("help: `!` after a log line has nothing to pass up"), "{}", said(&out));
    assert!(!err.contains("!!"), "no doubled `!`:\n{}", said(&out));
    assert!(!err.contains("adds the wait") && !err.contains("makes this edit"), "{}", said(&out));
    let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert!(
        read(&dir, "main.lsc").contains("    log.err(\"invalid input: \" + line)!\n"),
        "{}",
        said(&fixed)
    );
}

/// Names from the unknown-method family (Nov 26 2026): a
/// string's `splitWhitespace`, a List's `reverse` as a statement of a `let`
/// local, and a string's `equalSecret`.
const FAMILY_NAMES: &str = "fn main[log]():
  line = \"a  b c\"
  let words = line.splitWhitespace()
  words.reverse()
  log(words.join(\",\"))
  log(line.equalSecret(\"a  b c\").text())
";

/// A build with `LSC_FIX=on` of a program with those names fixes them,
/// builds, and the program does what the original meant: the reverse is
/// in place, so the statement is the reassignment.
#[test]
fn a_build_writes_the_names_of_the_unknown_method_family() {
    let dir = workspace("family-names", &[("main.lsc", FAMILY_NAMES)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(text(&out.stderr).contains("[foreign-method-names]"), "{}", said(&out));
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn main[log]():
  line = \"a  b c\"
  let words = line.fields()
  now words = words.reversed()
  log(words.join(\",\"))
  log(line.bytes().equalSecret(\"a  b c\".bytes()).text())
"
    );
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert_eq!(text(&ran.stdout), "c,b,a\ntrue\n", "{}", said(&ran));
}

/// The help promises the edit only where the fix writes it: a `reverse`
/// statement on a plain binding, a name on another receiver and one on a
/// union keep their error, say nothing of `lsc fix`, and a build runs no
/// fix and leaves the source as it was.
#[test]
fn a_build_leaves_the_names_of_the_family_it_does_not_write() {
    for (name, source) in [
        (
            "reverse-plain",
            "fn main[log]():\n  words = [\"a\", \"b\"]\n  words.reverse()\n  log(words.join(\",\"))\n",
        ),
        ("fields-on-bytes", "fn main[log]():\n  n = \"a b\".bytes().splitWhitespace()\n  log(n.text())\n"),
        (
            "fields-on-union",
            "fn main[log]():\n  s: str | null = \"a b\"\n  log(s.splitWhitespace().text())\n",
        ),
    ] {
        let dir = workspace(name, &[("main.lsc", source)]);
        let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        let err = text(&check.stderr);
        assert!(err.contains("unknown method `"), "{name}: {}", said(&check));
        assert!(!err.contains("makes this edit"), "{name}: {}", said(&check));
        assert!(!err.contains("repairs"), "{name}: {}", said(&check));
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        assert!(!out.status.success(), "{name}: {}", said(&out));
        assert!(!text(&out.stderr).contains(RAN), "{name}: {}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), source, "{name}");
    }
}

/// An empty list written as Java writes it, `mut xs = List<int>()` (the tuning corpus's
/// replay of main 1d0f3310: 171 auto-arm rows whose first error was
/// `List<T>() is not a constructor`).
const JAVA_LIST: &str = "fn main[log]() -> int in 0..255:
  mut xs = List<int>()
  now xs.push(4)
  log(f'n ${xs.length()}')
  0
";

/// A build with `LSC_FIX=on` writes the literal and builds; the program runs
/// right. The help said so before: the first line names `lsc fix`.
#[test]
fn a_build_writes_an_empty_list_literal_for_list_t_call() {
    let dir = workspace("empty-list", &[("main.lsc", JAVA_LIST)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("  mut xs: List<int> = []\n"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 1"), "{}", said(&ran));
}

/// A `List<int>()` the fix cannot write, a call's plain argument where `[]`
/// has no type, promises nothing, and `lsc fix` leaves the file.
#[test]
fn an_empty_list_call_the_fix_cannot_write_promises_nothing() {
    let source = "fn count(xs: List<int>) -> int:
  xs.length()

fn main[log]() -> int in 0..255:
  log(f'n ${count(List<int>())}')
  0
";
    let dir = workspace("empty-list-kept", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("is not a constructor"), "{}", said(&out));
    assert!(!err.contains("makes this edit") && !err.contains("lsc fix main.lsc"), "{}", said(&out));
    let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(!text(&build.stderr).contains(RAN), "{}", said(&build));
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// A tuple part read with `.1` in a closure (the tuning corpus's replay: 101 auto-arm
/// rows); `a_build_destructures_a_bound_tuple_part` reads one in a binding.
const TUPLE_PARTS: &str = "fn main[log]() -> int in 0..255:
  pairs = [(\"a\", 1), (\"b\", 2)]
  let total = 0
  for n in pairs.map(p => p.1):
    now total = total.add(n, saturate)
  log(f'total ${total}')
  0
";

#[test]
fn a_build_destructures_a_closures_tuple_parts() {
    let dir = workspace("tuple-closure", &[("main.lsc", TUPLE_PARTS)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("((_, second)) => second"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("total 3"), "{}", said(&ran));
}

#[test]
fn a_build_destructures_a_bound_tuple_part() {
    let source = "fn main[log]() -> int in 0..255:
  result = (\"ok\", 7)
  n = result.1
  log(f'n ${n}')
  0
";
    let dir = workspace("tuple-bind", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 7"), "{}", said(&ran));
}

/// A split's parts bound as Python does, after an exact length check
/// (`list-unpack-guarded`; the tuning corpus's settle-jobs): the build writes the reads
/// by index and passes.
#[test]
fn a_build_unpacks_a_checked_list_by_index() {
    let source = "fn parse(arg: str) -> str:
  parts = arg.split(\":\")
  if parts.length() != 3:
    return \"bad\"
  name, ms, outcome = parts
  name + \"/\" + ms + \"/\" + outcome

fn main[log]() -> int in 0..255:
  log(parse(\"a:1:ok\"))
  0
";
    let dir = workspace("list-unpack", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let fixed = read(&dir, "main.lsc");
    assert!(fixed.contains("  name = parts[0]\n  ms = parts[1]\n  outcome = parts[2]\n"), "{fixed}");
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("a/1/ok"), "{}", said(&ran));
}

/// A part read inside a larger expression, `n = result.1 + 1`, is no shape
/// a rule writes: no promise, no fix run, the file as written.
#[test]
fn a_tuple_part_the_fix_cannot_write_promises_nothing() {
    let source = "fn main[log]() -> int in 0..255:
  result = (\"ok\", 7)
  kept = [result]
  n = result.1 + 1
  log(f'n ${n}')
  0
";
    let dir = workspace("tuple-kept", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("tuple parts are read by destructuring"), "{}", said(&out));
    assert!(!err.contains("makes this edit") && !err.contains("lsc fix main.lsc"), "{}", said(&out));
    let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(!text(&build.stderr).contains(RAN), "{}", said(&build));
    assert_eq!(read(&dir, "main.lsc"), source);
}

/// `r'...'`, the old spelling of `raw'...'` (the tuning corpus's replay: 48 rows).
#[test]
fn a_build_respells_an_old_raw_string() {
    let source = "fn main[log]() -> int in 0..255:
  s = r'a\\nb'
  log(f'n ${s.length()}')
  0
";
    let dir = workspace("old-raw", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("raw'a\\nb'"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 4"), "{}", said(&ran));
}

/// Where the old lexer refuses the file too, on a later line (a `;`), the fix
/// respells the lines before it, and the help promises that; on the same
/// line, it writes nothing and the help promises nothing.
#[test]
fn an_old_raw_string_beside_another_lexer_error() {
    let later = "fn main[log]() -> int in 0..255:
  s = r'a'
  t = 1;
  log(s)
  0
";
    let dir = workspace("old-raw-later", &[("main.lsc", later)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    assert!(text(&out.stderr).contains("`lsc fix <file>` makes this edit"), "{}", said(&out));
    let fixed = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert!(read(&dir, "main.lsc").contains("raw'a'"), "{}", said(&fixed));
    let same = "fn main[log]() -> int in 0..255:
  s = r'a'; t = 1
  log(s)
  0
";
    let dir = workspace("old-raw-same", &[("main.lsc", same)]);
    let out = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&out.stderr);
    assert!(err.contains("old spelling of `raw"), "{}", said(&out));
    assert!(!err.contains("makes this edit") && !err.contains("lsc fix main.lsc"), "{}", said(&out));
    let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(!text(&build.stderr).contains(RAN), "{}", said(&build));
    assert_eq!(read(&dir, "main.lsc"), same);
}

/// The label shape, a labelled argument or field, `Box(items: List<int>())`,
/// is `Box(items: [])`, whose type the label gives: promised and written.
#[test]
fn a_build_writes_an_empty_list_literal_for_a_labelled_argument() {
    let source = "struct Box:
  items: List<int>

fn main[log]() -> int in 0..255:
  b = Box(items: List<int>())
  log(f'n ${b.items.length()}')
  0
";
    let dir = workspace("empty-list-label", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("Box(items: [])"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 0"), "{}", said(&ran));
}

/// `tuple-param-parts`, the third read of the promise: a function's tuple
/// parameter read only by parts, on a body that starts on the line after
/// its `:`.
#[test]
fn a_build_destructures_a_tuple_parameter_read_only_by_parts() {
    let source = "fn second(p: (str, int)) -> int:
  p.1

fn main[log]() -> int in 0..255:
  log(f'n ${second((\"a\", 5))}')
  0
";
    let dir = workspace("tuple-param", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 5"), "{}", said(&ran));
}

/// A non-ASCII token before the `.1` on its line: the lexer counts columns in
/// characters, so the promise reads the same place (`fxTokensText`).
#[test]
fn a_tuple_part_after_a_non_ascii_token_on_its_line_is_promised_and_fixed() {
    let source = "fn main[log]() -> int in 0..255:
  pairs = [(\"a\", 1), (\"b\", 2)]
  for s in pairs.map(p => \"\u{2192} \" + p.0):
    log(s)
  0
";
    let dir = workspace("tuple-non-ascii", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("\u{2192} a"), "{}", said(&ran));
}

/// `tuple-var-parts`, the fourth read of the promise: a loop variable read
/// only by parts, one of the reads inside an f-string's `${...}` (whose
/// parser holds the expression's tokens alone, so the promise reads the
/// file's, `Parser.outer`); the build writes the destructuring in the loop's
/// head and the program prints the same.
#[test]
fn a_build_destructures_a_loop_variable_read_only_by_parts() {
    let source = "fn main[log]() -> int in 0..255:
  pairs = [(\"a\", 1), (\"b\", 2)]
  for t in pairs:
    log(f'${t.0} ${t.1}')
  0
";
    let dir = workspace("tuple-var", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.starts_with("`lsc fix main.lsc` repairs this error"), "{}", said(&check));
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("for (first_t, second_t) in pairs:"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("a 1\nb 2"), "{}", said(&ran));
}

/// A binding read only by parts, in a call's argument, promised and written,
/// beside `now x = result.0`, which `tuple-part-binds` leaves.
#[test]
fn a_build_destructures_a_binding_read_only_by_parts() {
    let source = "fn step(n: int) -> (int, str): (n.add(1, saturate), \"s\")

fn main[log]() -> int in 0..255:
  mut count = 0
  result = step(count)
  now count = result.0
  log(f'n ${count} ${result.1}')
  0
";
    let dir = workspace("tuple-var-bind", &[("main.lsc", source)]);
    let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
    let err = text(&check.stderr);
    assert!(err.contains("`lsc fix <file>` makes this edit"), "{}", said(&check));
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("(first_result, second_result) = step(count)"), "{}", said(&out));
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert!(text(&ran.stdout).contains("n 1 s"), "{}", said(&ran));
}

/// A variable read whole as well, and a name `now` writes:
/// no promise, the build runs no fix and the file is as written.
#[test]
fn a_variable_the_fix_cannot_prove_read_only_by_parts_is_not_promised() {
    let whole = "fn main[log]() -> int in 0..255:
  pairs = [(\"a\", 1)]
  mut kept: List<(str, int)> = []
  for t in pairs:
    log(f'${t.0}')
    now kept.push(t)
  0
";
    let reassigned = "fn main[log]() -> int in 0..255:
  let t = (\"a\", 1)
  now t = (\"b\", 2)
  log(t.0)
  0
";
    for (name, source) in [("tuple-var-whole", whole), ("tuple-var-now", reassigned)] {
        let dir = workspace(name, &[("main.lsc", source)]);
        let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        let err = text(&check.stderr);
        assert!(err.contains("tuple parts are read by destructuring"), "{name}: {}", said(&check));
        assert!(
            !err.contains("makes this edit") && !err.contains("lsc fix main.lsc"),
            "{name}: {}",
            said(&check)
        );
        let build = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        assert!(!text(&build.stderr).contains(RAN), "{name}: {}", said(&build));
        assert_eq!(read(&dir, "main.lsc"), source, "{name}");
    }
}

/// A string's `isAlpha`, `isWhitespace` and `padStart`, as a model writes them
/// from Python and JavaScript.
const FAMILY_SHAPES: &str = "fn main[log]():
  word = \"ab\"
  empty = \"\"
  n = 7
  log(f'${word.isAlpha().text()} ${empty.isAlpha().text()} ${n.text().padStart(3, \"0\")}')
  gap = \" \"
  log(f'${gap.isWhitespace().text()} ${word.isWhitespace().text()}')
";

/// A build with `LSC_FIX=on` writes the code-point test and the left fill,
/// builds, and the program prints what the source language would, the empty
/// string false.
#[test]
fn a_build_writes_the_string_shapes_of_the_unknown_method_family() {
    let dir = workspace("family-shapes", &[("main.lsc", FAMILY_SHAPES)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(text(&out.stderr).contains("[foreign-method-names]"), "{}", said(&out));
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn main[log]():
  word = \"ab\"
  empty = \"\"
  n = 7
  log(f'${(word.length() > 0 and word.codePoints().all(cp => cp.isLetter())).text()} ${(empty.length() > 0 and empty.codePoints().all(cp2 => cp2.isLetter())).text()} ${(\"0\".repeat(3 - n.text().utf16Count()) + n.text())}')
  gap = \" \"
  log(f'${(gap.length() > 0 and gap.codePoints().all(cp3 => cp3.isWhitespace())).text()} ${(word.length() > 0 and word.codePoints().all(cp4 => cp4.isWhitespace())).text()}')
"
    );
    let ran = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    assert_eq!(text(&ran.stdout), "true false 007\ntrue false\n", "{}", said(&ran));
}

/// The string shapes keep their error, say nothing of `lsc fix`, and a build
/// runs no fix, where the result is dropped or the receiver would run twice.
#[test]
fn a_build_leaves_the_string_shapes_it_does_not_write() {
    for (name, source) in [
        ("statement", "fn main[log]():\n  w = \"ab\"\n  w.isAlpha()\n  log(\"x\")\n"),
        ("call-receiver", "fn main[log]():\n  w = \"ab\"\n  log(w.trim().isAlpha().text())\n"),
        ("fill-two", "fn main[log]():\n  w = \"ab\"\n  log(w.padStart(5, \"01\"))\n"),
    ] {
        let dir = workspace(name, &[("main.lsc", source)]);
        let check = lsc(&dir, &["check", "main.lsc"], &[("LSC_FIX", "off")]);
        let err = text(&check.stderr);
        assert!(err.contains("unknown method `"), "{name}: {}", said(&check));
        assert!(!err.contains("makes this edit"), "{name}: {}", said(&check));
        assert!(!err.contains("repairs"), "{name}: {}", said(&check));
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
        assert!(!out.status.success(), "{name}: {}", said(&out));
        assert!(!text(&out.stderr).contains(RAN), "{name}: {}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), source, "{name}");
    }
}

/// `--each`'s fix pass caps each program's `lsc fix` child as a build does: a child still planning
/// at `LSC_BUILD_FIX_MS` (held here as
/// `sleep 120`) is ended, writes nothing, and the batch says so for each
/// program instead of waiting for it.
#[cfg(target_os = "linux")]
#[test]
fn check_each_stops_a_fix_child_past_its_limit() {
    let dir = workspace("each-limit", &[("a.lsc", BROKEN), ("b.lsc", BROKEN)]);
    let log = each_diagnostics(&dir);
    let began = std::time::Instant::now();
    let out = lsc(
        &dir,
        &["check", "--each", "a.lsc", "b.lsc"],
        &[
            ("LSC_FIX", "on"),
            ("LSC_CHILD_TEST_HOLD", "fix"),
            ("LSC_BUILD_FIX_MS", "1500"),
            ("LSC_DIAGNOSTICS_LOG", log.to_str().unwrap()),
        ],
    );
    let took = began.elapsed();
    let err = text(&out.stderr);
    assert!(!out.status.success(), "{}", said(&out));
    // Each held child sleeps 120 s: a batch that waited would take that.
    assert!(took < std::time::Duration::from_secs(60), "the batch waited {took:?} for its fixes: {err}");
    assert_eq!(err.matches("lsc fix ran past 1500 ms and wrote nothing").count(), 2, "{err}");
    assert_eq!(read(&dir, "a.lsc"), BROKEN);
    assert_eq!(read(&dir, "b.lsc"), BROKEN);
    // Each program's fix-outcomes row says the limit stopped its fix.
    let rows = std::fs::read_to_string(log.with_file_name("fix-outcomes.jsonl")).unwrap_or_default();
    assert_eq!(rows.matches("\"fix_limit\":\"hit\"").count(), 2, "{rows}");
}

/// A diagnostics log for `dir`'s `--each` runs, in a private folder of its
/// own, so their fix-outcomes rows can be read.
#[cfg(target_os = "linux")]
fn each_diagnostics(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let folder = dir.join("diagnostics");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    folder.join("diagnostics.jsonl")
}

/// `--each`'s fix child that began writing before the limit is never
/// stopped: the batch waits for it, through the stop-aware wait it
/// started with (`fixWaitStopped`), and no row says the limit stopped it.
/// Its stand-in makes the gate at once and takes 3 s.
#[cfg(target_os = "linux")]
#[test]
fn check_each_waits_for_a_fix_child_that_began_writing() {
    let dir = workspace("each-writing", &[("a.lsc", BROKEN)]);
    let log = each_diagnostics(&dir);
    let began = std::time::Instant::now();
    let out = lsc(
        &dir,
        &["check", "--each", "a.lsc"],
        &[
            ("LSC_FIX", "on"),
            ("LSC_CHILD_TEST_HOLD", "fix-writing"),
            ("LSC_BUILD_FIX_MS", "1500"),
            ("LSC_DIAGNOSTICS_LOG", log.to_str().unwrap()),
        ],
    );
    let took = began.elapsed();
    let err = text(&out.stderr);
    assert!(
        took >= std::time::Duration::from_secs(3),
        "the batch did not wait for a writing fix ({took:?}): {err}"
    );
    assert!(!err.contains("ran past"), "a writing fix was stopped: {err}");
    let rows = std::fs::read_to_string(log.with_file_name("fix-outcomes.jsonl")).unwrap_or_default();
    assert!(!rows.contains("fix_limit"), "a fix that wrote says the limit stopped it: {rows}");
}

/// A reassigned plain binding in a dependency's own file, as `BROKEN` has
/// it in a program: the error is in the dependency, and `lsc fix` on that
/// folder repairs it.
const DEP_BROKEN: &str = "pub fn value() -> int:
  y = 1
  y = 2
  y
";

/// A program that calls the dependency `ext` (`--dep ext=dep`).
const USES_DEP: &str = "import ext

fn main[log]() -> int in 0..255:
  log(f'v is ${ext.value()}')
  0
";

/// A failed build whose error is in a dependency's folder edits nothing
/// there, whatever else it does: it fails with the error and the hint to run
/// `lsc fix dep`, for each of `build`, `check` and `run`.
#[test]
fn a_dependency_error_is_not_written_and_gets_the_hint() {
    for command in ["build", "check", "run"] {
        let dir = workspace("dep-error", &[("app/main.lsc", USES_DEP), ("dep/value.lsc", DEP_BROKEN)]);
        let dep = format!("ext={}", dir.join("dep").display());
        let mut words = vec![command, "--dep", &dep, "app/main.lsc"];
        if command == "build" {
            words.extend_from_slice(&["-o", "main"]);
        }
        let out = lsc(&dir, &words, &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", said(&out));
        assert_eq!(read(&dir, "dep/value.lsc"), DEP_BROKEN, "{command}: {err}");
        assert!(!dir.join("dep/.lightscript").exists(), "{command}: {err}");
        assert!(err.contains("value.lsc"), "{command}: the error is shown: {err}");
        let folder = format!("`lsc fix {}`", dir.join("dep").display());
        assert!(
            err.contains(&folder) || err.contains("run `lsc fix dep`"),
            "{command}: the hint names the dependency's folder: {err}"
        );
        assert!(!err.contains("ran `lsc fix"), "{command}: no fix ran: {err}");
    }
}

/// The hint's own command repairs the dependency: `lsc fix dep`, as the
/// hint says, and the build then passes.
#[test]
fn the_hinted_lsc_fix_of_the_dependency_folder_repairs_it_and_the_build_passes() {
    let dir = workspace("dep-hint-run", &[("app/main.lsc", USES_DEP), ("dep/value.lsc", DEP_BROKEN)]);
    let dep = format!("ext={}", dir.join("dep").display());
    let out = lsc(&dir, &["build", "--dep", &dep, "app/main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    let hint = err.find("run `lsc fix ").unwrap_or_else(|| panic!("{err}"));
    let folder = err[hint + "run `lsc fix ".len()..].split('`').next().unwrap().to_string();
    assert!(!folder.is_empty() && !folder.contains(' '), "{err}");
    let fixed = lsc(&dir, &["fix", &folder], &[]);
    assert!(fixed.status.success(), "the hinted command failed: {}", said(&fixed));
    assert_ne!(read(&dir, "dep/value.lsc"), DEP_BROKEN, "{}", said(&fixed));
    let again = lsc(&dir, &["build", "--dep", &dep, "app/main.lsc", "-o", "main"], &[]);
    assert!(again.status.success(), "{}", said(&again));
}

/// The program's own folder still gets its fix where a dependency's file
/// holds an error of its own: the program is fixed, the dependency is not,
/// and the build fails on the dependency's error with the hint.
#[test]
fn the_programs_own_folder_is_fixed_beside_a_dependency_error() {
    let main = "import ext

fn main[log]() -> int in 0..255:
  x = 1
  x = ext.value()
  log(f'x is ${x}')
  0
";
    let dir = workspace("own-and-dep", &[("app/main.lsc", main), ("dep/value.lsc", DEP_BROKEN)]);
    let dep = format!("ext={}", dir.join("dep").display());
    let out = lsc(&dir, &["build", "--dep", &dep, "app/main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(err.contains("`lsc fix --errors-only --automatic --root-only"), "the fix ran: {err}");
    assert!(read(&dir, "app/main.lsc").contains("  let x = 1\n  now x = ext.value()\n"), "{err}");
    assert_eq!(read(&dir, "dep/value.lsc"), DEP_BROKEN, "{err}");
    assert!(err.contains("run `lsc fix "), "the hint for the dependency: {err}");
}

/// Builds `BROKEN` as `main.lsc` in `dir` (relative `rel`) with each command.
fn marker_run(dir: &Path, rel: &str, command: &str) -> Output {
    let main = format!("{rel}main.lsc");
    let mut words = vec![command, main.as_str()];
    if command == "build" {
        words.extend_from_slice(&["-o", "main"]);
    }
    lsc(dir, &words, &[])
}

/// A tree whose root holds `.lsc-no-autofix` is never written: the error
/// stands, and the line says how to repair by hand. `build`, `check` and
/// `run` alike.
#[test]
fn a_marker_tree_is_never_written() {
    for command in ["build", "check", "run"] {
        let dir = workspace("marker", &[("main.lsc", BROKEN), (".lsc-no-autofix", "")]);
        let out = marker_run(&dir, "", command);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), BROKEN, "{command}: {err}");
        assert!(!dir.join(".lightscript").exists(), "{command}: {err}");
        assert!(err.contains(".lsc-no-autofix keeps it out of this tree"), "{command}: {err}");
        // A prod command's automatic fix also rewrites a refused `print`
        // whatever its first error was, so its hand command says `--prod`.
        let hint = "run `lsc fix --prod main.lsc`";
        assert!(err.contains(hint), "{command}: {err}");
        assert!(!err.contains("ran `lsc fix"), "{command}: {err}");
    }
}

/// `check --each` under a marker writes nothing and says why the fix did
/// not run.
#[test]
fn check_each_in_a_marker_tree_says_the_fix_is_off() {
    let dir = workspace("marker-each", &[("main.lsc", BROKEN), (".lsc-no-autofix", "")]);
    let out = lsc(&dir, &["check", "--each", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), BROKEN, "{err}");
    assert!(err.contains(".lsc-no-autofix keeps it out of this tree"), "{err}");
    assert!(err.contains("run `lsc fix --prod main.lsc`"), "{err}");
    // An error `lsc fix` does not repair gets no repair line.
    let dir = workspace(
        "marker-each-type",
        &[("main.lsc", "fn main() -> int in 0..255:\n  x: int = \"s\"\n  0\n"), (".lsc-no-autofix", "")],
    );
    let out = lsc(&dir, &["check", "--each", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(!err.contains("keeps it out of this tree"), "{err}");
}

/// `check --each` over two programs, one passing and one broken, in a marker
/// tree: the line names only the broken one, and its command repairs it.
#[test]
fn check_each_in_a_marker_tree_names_only_the_failed_program() {
    let ok = "fn main() -> int in 0..255:\n  0\n";
    let dir = workspace(
        "marker-each-two",
        &[
            ("a_ok.lsc", ok),
            ("b_bad.lsc", BROKEN),
            ("c_bad.lsc", BROKEN),
            ("d_ok.lsc", ok),
            (".lsc-no-autofix", ""),
        ],
    );
    let out = lsc(&dir, &["check", "--each", "d_ok.lsc", "c_bad.lsc", "a_ok.lsc", "b_bad.lsc"], &[]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    let c = err.find("to repair by hand run `lsc fix --prod c_bad.lsc`").unwrap_or_else(|| panic!("{err}"));
    let b = err.find("to repair by hand run `lsc fix --prod b_bad.lsc`").unwrap_or_else(|| panic!("{err}"));
    assert!(c < b, "the lines follow the argument order: {err}");
    assert!(!err.contains("lsc fix a_ok.lsc") && !err.contains("lsc fix d_ok.lsc"), "{err}");
    assert!(!err.contains("lsc fix c_bad.lsc b_bad.lsc"), "{err}");
    assert_eq!(read(&dir, "b_bad.lsc"), BROKEN, "{err}");
    for bad in ["b_bad.lsc", "c_bad.lsc"] {
        let fixed = lsc(&dir, &["fix", "--prod", bad], &[]);
        assert!(fixed.status.success(), "{}", said(&fixed));
        assert_eq!(read(&dir, bad), FIXED, "{}", said(&fixed));
    }
    assert_eq!(read(&dir, "a_ok.lsc"), ok);
}

/// The printed command keeps the program's `--dep`: running it repairs the
/// program, in a marker tree, for build, check and run.
#[test]
fn the_marker_line_keeps_the_dep_flags_and_its_command_repairs_the_program() {
    let main = "import ext\n\nfn main[log]() -> int in 0..255:\n  x = 1\n  x = ext.value()\n  log(f'x is ${x}')\n  0\n";
    let value = "pub fn value() -> int:\n  2\n";
    for command in ["build", "check", "run"] {
        let dir = workspace(
            "marker-dep",
            &[("app/main.lsc", main), ("dep/value.lsc", value), (".lsc-no-autofix", "")],
        );
        let dep = format!("ext={}", dir.join("dep").display());
        let mut words = vec![command, "--dep", &dep, "app/main.lsc"];
        if command == "build" {
            words.extend_from_slice(&["-o", "main"]);
        }
        let out = lsc(&dir, &words, &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", said(&out));
        let prod = "--prod ";
        let want = format!("to repair by hand run `lsc fix {prod}--dep {dep} app/main.lsc`");
        assert!(err.contains(&want), "{command}: {err}");
        assert_eq!(read(&dir, "app/main.lsc"), main, "{command}");
        let mut fix = vec!["fix"];
        fix.extend(prod.split_whitespace());
        fix.extend(["--dep", dep.as_str(), "app/main.lsc"]);
        let fixed = lsc(&dir, &fix, &[]);
        assert!(fixed.status.success(), "{command}: {}", said(&fixed));
        assert!(read(&dir, "app/main.lsc").contains("  let x = 1\n"), "{command}");
    }
}

/// The first error is a missing `now`, and a `print` is behind it, which a
/// prod check only shows once that is fixed: the printed command repairs both
/// in one run, for build, check and run.
#[test]
fn the_marker_command_repairs_a_missing_now_and_the_print_behind_it_in_one_run() {
    let src = "fn main() -> int in 0..255:\n  x = 1\n  x = 2\n  print(x)\n  0\n";
    for command in ["build", "check", "run"] {
        let dir = workspace("marker-now-print", &[("main.lsc", src), (".lsc-no-autofix", "")]);
        let mut words = vec![command, "main.lsc"];
        if command == "build" {
            words.extend_from_slice(&["-o", "main"]);
        }
        let out = lsc(&dir, &words, &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", said(&out));
        assert!(err.contains("to repair by hand run `lsc fix --prod main.lsc`"), "{command}: {err}");
        let fixed = lsc(&dir, &["fix", "--prod", "main.lsc"], &[]);
        assert!(fixed.status.success(), "{command}: {}", said(&fixed));
        let after = read(&dir, "main.lsc");
        assert!(after.contains("let x = 1") && after.contains("now x = 2"), "{command}: {after}");
        assert!(after.contains("log(x)") && !after.contains("print("), "{command}: {after}");
        let again = lsc(&dir, &["check", "--no-fix", "main.lsc"], &[]);
        assert!(again.status.success(), "{command}: {}", said(&again));
    }
}

/// A prod build that refuses a `print`: the line says `lsc fix --prod`, which
/// makes that rewrite, and the command repairs the program.
#[test]
fn the_marker_line_says_lsc_fix_prod_for_a_print_the_prod_build_refuses() {
    let src = "fn main() -> int in 0..255:\n  print(\"hi\")\n  0\n";
    for command in ["build", "check", "run"] {
        let dir = workspace("marker-prod", &[("main.lsc", src), (".lsc-no-autofix", "")]);
        let mut words = vec![command, "main.lsc"];
        if command == "build" {
            words.extend_from_slice(&["-o", "main"]);
        }
        let out = lsc(&dir, &words, &[]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", said(&out));
        assert!(err.contains("to repair by hand run `lsc fix --prod main.lsc`"), "{command}: {err}");
        assert_eq!(read(&dir, "main.lsc"), src, "{command}");
        let fixed = lsc(&dir, &["fix", "--prod", "main.lsc"], &[]);
        assert!(fixed.status.success(), "{command}: {}", said(&fixed));
        assert!(read(&dir, "main.lsc").contains("log("), "{command}: {}", read(&dir, "main.lsc"));
    }
}

/// The marker's tree is the first ancestor of the program's folder that
/// holds it: a marker in a subfolder covers what is below it and not its
/// sibling; one above the repository root (`.git`) is another tree's.
#[test]
fn the_marker_covers_the_first_ancestor_that_holds_it_and_stops_at_the_repository() {
    let dir = workspace(
        "marker-tree",
        &[("sync/.lsc-no-autofix", ""), ("sync/deep/main.lsc", BROKEN), ("plain/main.lsc", BROKEN)],
    );
    let out = marker_run(&dir, "sync/deep/", "build");
    assert_eq!(read(&dir, "sync/deep/main.lsc"), BROKEN, "{}", said(&out));
    assert!(text(&out.stderr).contains("sync/.lsc-no-autofix keeps it out"), "{}", said(&out));
    let out = marker_run(&dir, "plain/", "build");
    assert_eq!(read(&dir, "plain/main.lsc"), FIXED, "{}", said(&out));

    // A marker above the checkout's `.git` is not this repository's.
    let outer = workspace("marker-outer", &[(".lsc-no-autofix", "")]);
    let inner = outer.join("repo");
    std::fs::create_dir_all(inner.join(".git")).unwrap();
    std::fs::write(inner.join("main.lsc"), BROKEN).unwrap();
    let out = lsc(&inner, &["build", "main.lsc", "-o", "main"], &[]);
    assert_eq!(read(&inner, "main.lsc"), FIXED, "{}", said(&out));
}

/// `LSC_FIX=on` is not a way round the marker, as it is none round
/// `--no-fix`: the marker is the tree's own.
#[test]
fn lsc_fix_on_does_not_write_a_marker_tree() {
    let dir = workspace("marker-on", &[("main.lsc", BROKEN), (".lsc-no-autofix", "")]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[("LSC_FIX", "on")]);
    assert_eq!(read(&dir, "main.lsc"), BROKEN, "{}", said(&out));
}

/// `lsc fix` with `LSC_FIX_TEST_RACE=<file>`: the fix appends a line to the
/// file after it read it, as a pull or an editor would.
fn fix_racing(dir: &Path, args: &[&str], raced: &str) -> Output {
    lsc(dir, args, &[("LSC_FIX_TEST_RACE", raced)])
}

/// A file that changed between the fix's read and its write is left as the
/// other writer made it; the line says so and the run fails. Explicit `lsc
/// fix` of one file.
#[test]
fn a_file_that_changed_since_the_fix_read_it_is_not_written() {
    let dir = workspace("race-lone", &[("main.lsc", BROKEN)]);
    let out = fix_racing(&dir, &["fix", "main.lsc"], "main.lsc");
    let err = text(&out.stderr);
    assert!(err.contains("main.lsc: changed since read, not fixed"), "{}", said(&out));
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), format!("{BROKEN}\n"), "{}", said(&out));
    // Without the change in between, the same fix writes.
    let dir = workspace("race-none", &[("main.lsc", BROKEN)]);
    let out = lsc(&dir, &["fix", "main.lsc"], &[]);
    assert_eq!(read(&dir, "main.lsc"), FIXED, "{}", said(&out));
}

/// The same for the automatic fix after a failed build: the child inherits
/// the change and writes nothing over the newer file.
#[test]
fn the_automatic_fix_does_not_write_over_a_file_that_changed_since_it_read_it() {
    let dir = workspace("race-build", &[("main.lsc", BROKEN)]);
    let out = fix_racing(&dir, &["build", "main.lsc", "-o", "main"], "main.lsc");
    let err = text(&out.stderr);
    assert!(err.contains("main.lsc: changed since read, not fixed"), "{}", said(&out));
    assert_eq!(read(&dir, "main.lsc"), format!("{BROKEN}\n"), "{}", said(&out));
    assert!(!passed_after_fix(&out), "{}", said(&out));
}

/// A program of modules: the module that changed since the read is skipped
/// and named, the others are written, and the run fails.
#[test]
fn a_module_that_changed_since_the_fix_read_it_is_skipped_and_the_others_are_written() {
    let main = "import util\n\nfn main[log]() -> int in 0..255:\n  x = 1\n  x = util.value()\n  log(f'x is ${x}')\n  0\n";
    let util = "pub fn value() -> int:\n  y = 1\n  y = 2\n  y\n";
    let dir = workspace("race-modules", &[("main.lsc", main), ("util/value.lsc", util)]);
    let out = fix_racing(&dir, &["fix", "main.lsc"], "util/value.lsc");
    let err = text(&out.stderr);
    assert!(err.contains("util/value.lsc: changed since read, not fixed"), "{}", said(&out));
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(read(&dir, "util/value.lsc"), format!("{util}\n"), "{}", said(&out));
    assert!(read(&dir, "main.lsc").contains("  let x = 1\n"), "{}", said(&out));
}

/// The root package.lsc, which a fix that drops a capability rewrites, is
/// written only while it is as the fix read it: a change in between leaves
/// it alone and names it; the program's own files are still written.
#[test]
fn a_package_lsc_that_changed_since_the_fix_read_it_is_not_written() {
    let app =
        "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log, env]\n  deps: []\n)\n";
    let main = "fn main[log, env]():\n  log(\"x\")\n";
    let dir = workspace("race-package", &[("app/package.lsc", app), ("app/main.lsc", main)]);
    let locked = lsc(&dir, &["pkg", "lock", "app"], &[]);
    assert!(locked.status.success(), "{}", said(&locked));
    let before = read(&dir, "app/package.lsc");
    let out = fix_racing(&dir, &["fix", "app"], "app/package.lsc");
    let err = text(&out.stderr);
    assert!(err.contains("app/package.lsc: changed since read, not fixed"), "{}", said(&out));
    assert!(!out.status.success(), "a skipped package.lsc write exits 0: {}", said(&out));
    assert_eq!(read(&dir, "app/package.lsc"), format!("{before}\n"), "{}", said(&out));
    assert!(!err.contains("dropped `env` from capabilities"), "{}", said(&out));
}

/// A program that uses `String` as a type, which is an error since the str
/// flag day and which `lsc fix` rewrites to `str` (`string-is-str`), as an
/// older tool's checkout holds it.
const USES_STRING: &str = "fn greet(name: String) -> String:
  \"hi \" + name

fn main[log]():
  log(greet(\"ana\"))
";

/// `git` with `args` in `dir`, as a test's own committer.
fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=fix-on-build", "-c", "user.email=fix-on-build@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .unwrap()
}

/// A fresh git repository holding each `(name, text)` of `files`,
/// committed; None where this host has no `git`.
fn git_repo(name: &str, files: &[(&str, &str)]) -> Option<PathBuf> {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("`git` is not on PATH, so the run in a git repository is skipped");
        return None;
    }
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-on-build-git")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, source) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let steps: [&[&str]; 3] = [&["init", "-q"], &["add", "-A"], &["commit", "-qm", "the tool as committed"]];
    for words in steps {
        let out = git(&dir, words);
        assert!(out.status.success(), "git {words:?}: {}", said(&out));
    }
    Some(dir)
}

/// What `git status --porcelain --ignored` says of the repository at
/// `dir`: "" where the run changed and added nothing, ignored files
/// included.
fn changed(dir: &Path) -> String {
    let out = git(dir, &["status", "--porcelain", "--ignored"]);
    assert!(out.status.success(), "{}", said(&out));
    text(&out.stdout)
}

/// `lsc run` of a committed tool that uses `String`: the fix runs on a
/// copy, the program runs and prints, and the checkout is as committed,
/// its `.lightscript` given no log, note or lock, the fix log on as by
/// default.
#[test]
fn lsc_run_fixes_a_copy_and_leaves_the_checkout_as_committed() {
    let Some(dir) = git_repo("run-copy", &[("main.lsc", USES_STRING)]) else { return };
    let out = lsc(&dir, &["run", "main.lsc"], &[("LSC_FIX_LOG", "")]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "hi ana\n", "{}", said(&out));
    assert!(err.contains(IN_A_COPY), "{err}");
    assert!(err.contains("string-is-str"), "the edits are listed: {err}");
    assert!(!err.contains("lsc-run-copy-"), "the edits name the real paths: {err}");
    assert_eq!(read(&dir, "main.lsc"), USES_STRING);
    assert_eq!(changed(&dir), "", "{err}");
    assert!(!state(&dir).exists(), "{err}");
    // The command it names makes the edits in place.
    let fixed = lsc(&dir, &["fix", "--errors-only", "--root-only", "main.lsc"], &[]);
    assert!(fixed.status.success(), "{}", said(&fixed));
    assert!(read(&dir, "main.lsc").contains("fn greet(name: str) -> str:"), "{}", said(&fixed));
}

/// The same with a dependency in a sibling folder, `--dep lib=../lib`
/// from the program's folder: the run reads it through the copy and runs,
/// and neither folder changes. A dependency that itself uses `String` is
/// never written by a build's fix (`--root-only`), so that run fails on the
/// dependency's error, and still changes nothing.
#[test]
fn lsc_run_with_a_sibling_dependency_fixes_a_copy_of_the_program_alone() {
    let main = "import lib

fn show(n: int) -> String:
  f'v is ${n}'

fn main[log]():
  log(show(lib.value()))
";
    let value = "pub fn value() -> int:\n  2\n";
    let Some(dir) = git_repo("run-copy-dep", &[("app/main.lsc", main), ("lib/value.lsc", value)]) else {
        return;
    };
    let app = dir.join("app");
    let out = lsc(&app, &["run", "--dep", "lib=../lib", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "v is 2\n", "{}", said(&out));
    assert!(err.contains("lsc run: fixed in a copy"), "{err}");
    assert_eq!(read(&dir, "app/main.lsc"), main);
    assert_eq!(read(&dir, "lib/value.lsc"), value);
    assert_eq!(changed(&dir), "", "{err}");

    let broken = "pub fn value() -> int:\n  2\n\npub fn name() -> String:\n  \"lib\"\n";
    let Some(dir) = git_repo("run-copy-dep-broken", &[("app/main.lsc", main), ("lib/value.lsc", broken)])
    else {
        return;
    };
    let out = lsc(&dir.join("app"), &["run", "--dep", "lib=../lib", "main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(!out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "", "{}", said(&out));
    assert!(err.contains("value.lsc"), "the dependency's error is shown: {err}");
    assert_eq!(read(&dir, "app/main.lsc"), main);
    assert_eq!(read(&dir, "lib/value.lsc"), broken);
    assert_eq!(changed(&dir), "", "{err}");
}

/// The kill switch: under `LSC_FIX_RUN_WRITES=on` a run fixes its source
/// in place, as before.
#[test]
fn lsc_fix_run_writes_on_rewrites_the_source() {
    let Some(dir) = git_repo("run-writes", &[("main.lsc", USES_STRING)]) else { return };
    let out = lsc(&dir, &["run", "main.lsc"], &[("LSC_FIX_RUN_WRITES", "on")]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "hi ana\n", "{}", said(&out));
    assert!(err.contains(&format!("lsc run: {RAN} for the errors above")), "{err}");
    assert!(!err.contains("in a copy"), "{err}");
    assert!(read(&dir, "main.lsc").contains("fn greet(name: str) -> str:"), "{err}");
    assert!(changed(&dir).contains("main.lsc"), "{err}");
}

/// The run of the copy shares no cache entry with the source as written:
/// with the build cache on, the source fails under `LSC_FIX=off`, the copy
/// runs, and the source then fails under `LSC_FIX=off` again, with no hit on
/// the copy's build (the run cache keys each file's text, run.lsc's `runKey`).
#[test]
fn a_run_from_the_copy_leaves_no_cache_entry_for_the_source_as_written() {
    let Some(dir) = git_repo("run-copy-cache", &[("main.lsc", USES_STRING)]) else { return };
    let cache = dir.parent().unwrap().join(format!("{}-cache", dir.file_name().unwrap().to_string_lossy()));
    let _ = std::fs::remove_dir_all(&cache);
    let home = cache.to_string_lossy().into_owned();
    let off = [("LSC_FIX", "off"), ("XDG_CACHE_HOME", home.as_str())];
    let first = lsc(&dir, &["run", "main.lsc"], &off);
    assert_eq!(first.status.code(), Some(1), "{}", said(&first));
    assert_eq!(text(&first.stdout), "", "{}", said(&first));
    let copied = lsc(&dir, &["run", "main.lsc"], &[("XDG_CACHE_HOME", home.as_str())]);
    assert!(copied.status.success(), "{}", said(&copied));
    assert_eq!(text(&copied.stdout), "hi ana\n", "{}", said(&copied));
    assert!(text(&copied.stderr).contains(IN_A_COPY), "{}", said(&copied));
    assert!(cache.exists(), "the build cache was on: {}", said(&copied));
    let again = lsc(&dir, &["run", "main.lsc"], &off);
    assert_eq!(again.status.code(), Some(1), "a stale hit ran the copy's build: {}", said(&again));
    assert_eq!(text(&again.stdout), "", "{}", said(&again));
    assert!(text(&again.stderr).contains("String"), "{}", said(&again));
    assert_eq!(read(&dir, "main.lsc"), USES_STRING);
    assert_eq!(changed(&dir), "", "{}", said(&again));
    let _ = std::fs::remove_dir_all(&cache);
}

/// A tool started by its absolute path from another folder, as our tools
/// are: `lsc run <repo>/tool/main.lsc` from `<repo>/elsewhere`. The copy
/// mirrors from `/`, so the tool's folder is fixed in the copy where it is,
/// the program runs, and the checkout is as committed.
#[test]
fn lsc_run_of_a_tool_by_its_absolute_path_from_another_folder_fixes_a_copy() {
    let files = [("tool/main.lsc", USES_STRING), ("elsewhere/notes.txt", "x\n")];
    let Some(dir) = git_repo("run-copy-abs", &files) else { return };
    let tool = dir.join("tool/main.lsc").to_string_lossy().into_owned();
    let out = lsc(&dir.join("elsewhere"), &["run", &tool], &[]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "hi ana\n", "{}", said(&out));
    assert!(err.contains("fixed in a copy"), "{err}");
    assert_eq!(read(&dir, "tool/main.lsc"), USES_STRING);
    assert_eq!(changed(&dir), "", "{err}");

    // The same tool by `../tool/main.lsc`.
    let out = lsc(&dir.join("elsewhere"), &["run", "../tool/main.lsc"], &[]);
    let err = text(&out.stderr);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(text(&out.stdout), "hi ana\n", "{}", said(&out));
    assert!(err.contains("fixed in a copy"), "{err}");
    assert_eq!(changed(&dir), "", "{err}");
}

/// The one refusal left on the way to a copy, a folder on the path that this
/// user can't list (`fixRunMirrorMake`): the run fixes nothing, exits with
/// the program's errors, names the `lsc fix` to run, and changes nothing.
#[cfg(unix)]
#[test]
fn a_run_whose_copy_cannot_be_made_fixes_nothing_and_names_lsc_fix() {
    use std::os::unix::fs::PermissionsExt;
    let files = [("shut/tool/main.lsc", USES_STRING), ("elsewhere/notes.txt", "x\n")];
    let Some(dir) = git_repo("run-copy-unlisted", &files) else { return };
    let shut = dir.join("shut");
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o111)).unwrap();
    if std::fs::read_dir(&shut).is_ok() {
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("this user lists a folder of mode 0o111 (root?): nothing to refuse");
        return;
    }
    let tool = dir.join("shut/tool/main.lsc").to_string_lossy().into_owned();
    let out = lsc(&dir.join("elsewhere"), &["run", &tool], &[]);
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(text(&out.stdout), "", "{}", said(&out));
    assert!(err.contains("String"), "the program's errors: {err}");
    assert!(err.contains("lsc run: the fix cannot run in a copy"), "{err}");
    assert!(err.contains("cannot list"), "the refusal is the folder it can't list: {err}");
    assert!(err.contains("`lsc fix --errors-only --root-only"), "the command to run: {err}");
    assert!(!err.contains("fixed in a copy"), "{err}");
    assert_eq!(read(&dir, "shut/tool/main.lsc"), USES_STRING);
    assert_eq!(changed(&dir), "", "{err}");
}

/// A reassigned binding (the build's fix repairs it) beside an `import json`
/// that a project of its own may own.
const JSON_PROGRAM: &str = "import json

fn main[log]() -> int in 0..255:
  x = 1
  x = 2
  _ <= log.out(json.quote(f'x is ${x}'))
  3
";

/// A case: name, files, the file to check, its flags, and whether the build's
/// fix repairs the other error.
type OwnedCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a [&'a str], bool);

const JSON_MODULE: &str = "pub fn quote(s: str) -> str:\n  s\n";

/// A failed build whose only error is a bare `import json`, which `lsc
/// check` answers with the package lsc carries: the build's fix writes
/// `import lsc/json` (`carried-imports`), builds again and passes.
#[test]
fn a_failed_build_with_a_bare_carried_import_writes_lsc_slash_and_builds() {
    let source = "import json\n\nfn main[log]() -> int in 0..255:\n  log(json.quote(\"a\"))\n  3\n";
    let dir = workspace("carried", &[("main.lsc", source)]);
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"], &[]);
    let err = text(&out.stderr);
    assert!(passed_after_fix(&out), "{}", said(&out));
    assert!(err.contains("carried-imports"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), source.replacen("import json", "import lsc/json", 1));
}

/// The build's fix leaves `import json` where the project owns the name: a
/// local `json/` folder and a deps.lsc row, where it still repairs the other
/// error, and a deeper file (two folders down) with `--dep json=dir`, where
/// the run stands aside at the modules link and the file must be unchanged.
/// Only the `--dep json=dir` case has been shown to fail without the run's
/// `--dep` names in the fix's rules (the fix then writes `import lsc/json`).
#[test]
fn a_build_fix_leaves_import_json_where_the_project_owns_the_name() {
    let cases: [OwnedCase; 3] = [
        (
            "dep-flag",
            &[("app/deep/main.lsc", JSON_PROGRAM), ("dep/part.lsc", JSON_MODULE)],
            "app/deep/main.lsc",
            &["--dep", "json=dep"],
            false,
        ),
        ("folder", &[("main.lsc", JSON_PROGRAM), ("json/part.lsc", JSON_MODULE)], "main.lsc", &[], true),
        (
            "deps-row",
            &[
                ("main.lsc", JSON_PROGRAM),
                ("lib/part.lsc", JSON_MODULE),
                ("deps.lsc", "[Dep(name: \"json\", path: \"lib\")]\n"),
            ],
            "main.lsc",
            &[],
            true,
        ),
    ];
    for (name, files, main, flags, repairs) in cases {
        let dir = workspace(name, files);
        let args = [&["check"], flags, &[main]].concat();
        let out = lsc(&dir, &args, &[]);
        let err = text(&out.stderr);
        assert!(!err.contains("carried-imports"), "{name}: {}", said(&out));
        let after = read(&dir, main);
        let program = files.iter().find(|(f, _)| *f == main).unwrap().1;
        if repairs {
            assert!(after.starts_with(&program[..program.find('\n').unwrap()]), "{name}: {after}");
            assert!(after.contains("let x = 1"), "{name}: the other error was not repaired:\n{}", said(&out));
        } else {
            assert_eq!(after, program, "{name}: the file changed");
        }
    }
}
