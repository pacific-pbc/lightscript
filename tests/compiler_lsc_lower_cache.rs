//! lsc's lowering cache (compiler/lsc/lower_cache.lsc): a build
//! that misses the executable keeps each module's lowering, keyed by
//! everything the module's job reads, and lowers again only the modules
//! whose key changed.
//!
//! 1. Each field of the state a job reads has a line in the audit at the
//!    end of lower_cache.lsc that says which part of the key holds it, so
//!    a new field is classified before it can reach a job unkeyed.
//! 2. An edit of one module keeps the other modules' lowering, and the
//!    log names each module, hit or miss.
//! 3. Each kind of edit gives the bytes and the warnings a build without
//!    the cache gives, for Linux on x86_64 and arm64 and for macOS on
//!    arm64, and `LSC_LOWER_CACHE=verify` finds every kept module the same
//!    as lowering it again.
//! 4. `LSC_LOWER_CACHE=off` builds without the lowering cache, and keeps
//!    and looks up no executable either.
//! 5. Under verify, a kept module that differs fails the build and names
//!    the module; a damaged entry is a miss.
//! 6. An `LSC_LOWER_CACHE` other than `off`, `verify` and `on` is refused,
//!    with the build cache on or off.
//! 7. An edit to a callee's optional capabilities misses each caller whose
//!    masks it changes.
//! 8. A statement added in an earlier module, with or without a copy that
//!    a pass appends past the slots, keeps the later module's link, check
//!    and lowering.
//! 9. A statement above a closure in its own function, in an earlier
//!    module, one that binds a local the closure captures and one that
//!    binds none, above an unannotated closure and above a block call,
//!    keeps the later module's lowering: G holds a closure type's literal
//!    by its module, and each run whose nodes reach the type holds where
//!    it sits, its frame and whether it waits.
//! 10. The module keys (`LSC_MODULE_KEYS`, the switch
//!     lightscript/module-keys): an edit that makes a function wait moves
//!     only the module keys of the runs that read its name, or whether a
//!     generator waits; `verify` fails the build where a new-key-only hit
//!     holds other code than the fresh lowering; and its three modes, its
//!     default and its refusal. The lowering reads `Waiting`'s names and
//!     generators through `readsWait` alone. No module key holds a place
//!     in the joined program: a run's waits part is the same where its
//!     module sits at another slot offset. A new method moves only its own
//!     module's key, a struct that comes to fit an interface moves the runs
//!     that look inside one for it, and a run's methods part is the same
//!     where its module sits elsewhere.

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/comments.rs"]
mod comments;
#[path = "support/docstrings.rs"]
mod docstrings;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

fn source(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// The lines of the top-level item that starts with `header`, up to the
/// next line at column 0 that is neither blank nor a comment.
fn item<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with(header));
    let first = lines.next().unwrap_or_else(|| panic!("no `{header}`"));
    let mut out = vec![first];
    out.extend(
        lines.take_while(|line| line.is_empty() || line.starts_with(' ') || comments::is_comment(line)),
    );
    out
}

/// The fields of `struct <name>:` in `file`, `mut` or not.
fn fields(file: &str, name: &str) -> Vec<String> {
    // A docstring's bare lines are prose, never fields.
    let text = docstrings::blank_docstrings(&source(file));
    let fields: Vec<String> = item(&text, &format!("struct {name}:"))
        .iter()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|rest| !rest.starts_with(' ') && !comments::is_comment(rest) && !rest.starts_with("fn "))
        .map(|rest| rest.strip_prefix("mut ").unwrap_or(rest))
        .filter_map(|rest| rest.split_once(':').map(|(field, _)| field.to_string()))
        .filter(|field| {
            !field.is_empty()
                && field.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect();
    assert!(fields.len() >= 4, "found only {fields:?} in `struct {name}` ({file})");
    fields
}

/// The state a lowering job reads, and where each struct is declared.
const AUDITED: [(&str, &str); 7] = [
    ("Lowering", "compiler/lsc/lower.lsc"),
    ("Checked", "compiler/lsc/check.lsc"),
    ("TypeFacts", "compiler/lsc/lower_typed.lsc"),
    ("Waiting", "compiler/lsc/lower_cancel.lsc"),
    ("Traces", "compiler/lsc/lower_traces.lsc"),
    ("Program", "compiler/lsc/parser.lsc"),
    ("Env", "compiler/lsc/types.lsc"),
];

/// How the audit may classify a field (lower_cache.lsc, at its end).
const CLASSES: [&str; 5] = ["L", "G", "L G", "scratch", "none"];

#[test]
fn each_field_a_job_reads_has_an_audit_line() {
    let cache = source("compiler/lsc/lower_cache.lsc");
    let mut lines: Vec<(String, String, String)> = Vec::new();
    for line in cache.lines() {
        let Some(rest) = comments::directive(line, " audit ") else { continue };
        let (name, class) =
            rest.split_once(": ").unwrap_or_else(|| panic!("an audit line with no class: {line}"));
        let (owner, field) =
            name.split_once('.').unwrap_or_else(|| panic!("an audit line with no struct: {line}"));
        let class = class.split(" (").next().unwrap().trim().to_string();
        assert!(CLASSES.contains(&class.as_str()), "`{line}`: the class is one of {CLASSES:?}");
        lines.push((owner.to_string(), field.to_string(), class));
    }
    let mut missing = Vec::new();
    let mut twice = Vec::new();
    for (owner, file) in AUDITED {
        for field in fields(file, owner) {
            match lines.iter().filter(|(o, f, _)| o == owner && *f == field).count() {
                0 => missing.push(format!("{owner}.{field}")),
                1 => {}
                _ => twice.push(format!("{owner}.{field}")),
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{missing:?} have no `// audit` line at the end of compiler/lsc/lower_cache.lsc. A lowering job \
         may read them, and the lowering cache keeps a module's lowering by a key of what its job \
         reads: say which part of the key holds each one (L, G, L G), or that it is a job's own \
         (scratch) or that no job reads it (none), and put it in `localDigest` or `globalDigest` \
         where it is L or G. Where unsure, G"
    );
    assert!(twice.is_empty(), "{twice:?} have more than one audit line");
    let gone: Vec<String> = lines
        .iter()
        .filter(|(owner, field, _)| {
            let Some((_, file)) = AUDITED.iter().find(|(o, _)| o == owner) else { return true };
            !fields(file, owner).contains(field)
        })
        .map(|(owner, field, _)| format!("{owner}.{field}"))
        .collect();
    assert!(gone.is_empty(), "the audit lists {gone:?}, which are no field of the structs it audits");
    // A scratch field of `Lowering` is a job's own only where the job sets
    // it before it reads it: `startFunction` resets it, or `mergeJob`
    // renumbers what the job made (tests/compiler_lsc_lower_fields.rs).
    let jobs = source("compiler/lsc/lower_jobs.lsc");
    let start = item(&jobs, "fn startFunction(");
    let mut unset = Vec::new();
    for (owner, field, class) in &lines {
        if owner != "Lowering" || class != "scratch" {
            continue;
        }
        let target = format!("now l.{field} =");
        if !start.iter().any(|line| line.trim_start().starts_with(&target)) && field != "ops" {
            unset.push(field.clone());
        }
    }
    assert!(
        unset.is_empty(),
        "the audit calls `Lowering`'s {unset:?} scratch, but lower_jobs.lsc's `startFunction` does not reset \
         them, so a job may read what the stage's start held: classify them L or G"
    );
}

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-lower-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended. A copy of lsc that another
/// test thread has just written can be busy for a moment (ETXTBSY), so
/// that is tried again.
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// lsc run in `directory` with `args`, its caches in `directory/cache`,
/// the cache's log on, and `vars` set.
fn build_with(directory: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    build_in(directory, &directory.join("cache"), args, vars)
}

/// `build_with`, its caches in `cache`, which other folders' builds may
/// share.
fn build_in(directory: &Path, cache: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        // The keys' memo takes its default too (on, or verify in
        // LightScript's CI); a test that needs a mode sets it.
        .env_remove("LSC_LOWER_KEY_MEMO")
        // The module keys too (unset: verify in CI and on our runners, on elsewhere).
        .env_remove("LSC_MODULE_KEYS")
        // The check cache too, so a developer's `LSC_CHECK_CACHE` doesn't
        // change what these builds exercise: it takes its default.
        .env_remove("LSC_CHECK_CACHE")
        // The encode cache stays on (its default), so these edit cases
        // check its splice too.
        .env_remove("LSC_ENCODE_CACHE")
        // lsc's own limits, not one CI's test parts pass on: the tests
        // here count on the entries a build keeps; `vars` may set one.
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(args))
}

/// The bytes `args` build and what the build printed, apart from the
/// cache's log.
fn outcome(directory: &Path, args: &[&str], vars: &[(&str, &str)]) -> (Vec<u8>, String, Output) {
    outcome_in(directory, &directory.join("cache"), args, vars)
}

/// `outcome`, its caches in `cache` (`build_in`).
fn outcome_in(
    directory: &Path,
    cache: &Path,
    args: &[&str],
    vars: &[(&str, &str)],
) -> (Vec<u8>, String, Output) {
    let output = build_in(directory, cache, args, vars);
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build ({vars:?}) failed: {err}");
    let printed: Vec<&str> = err.lines().filter(|line| !line.starts_with("lsc build: ")).collect();
    let bytes = std::fs::read(directory.join("out")).unwrap();
    (bytes, printed.join("\n") + &text(&output.stdout), output)
}

/// What the lowering cache said of each module: `hit <module>` or
/// `miss <module>`, in the order of the modules; not of the instances' and
/// codecs' runs (`(instances)`, lower_instance_runs.lsc), which
/// `instances_said` gives.
fn modules_said(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering cache "))
        .filter(|rest| rest.starts_with("hit ") || rest.starts_with("miss "))
        .filter(|rest| !rest.ends_with(" (instances)"))
        .map(str::to_string)
        .collect()
}

/// The runs that missed, each as "<module> <first function>", in the order
/// the build logged them (`lowering cache run miss <module> <first
/// function>`, which `LSC_BUILD_CACHE_LOG=1` prints).
fn runs_missed(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering cache run miss "))
        .map(str::to_string)
        .collect()
}

/// The runs the lowering cache kept and the runs it keyed, from its
/// summary line (`N of M runs kept`).
fn runs_kept(output: &Output) -> (usize, usize) {
    let err = text(&output.stderr);
    let line =
        err.lines().find(|line| line.contains(" runs kept (")).unwrap_or_else(|| panic!("no summary: {err}"));
    let before = &line[..line.find(" runs kept (").unwrap()];
    let mut words = before.rsplit(' ');
    let total = words.next().unwrap().parse().unwrap();
    assert_eq!(words.next(), Some("of"), "{line}");
    let kept = words.next().unwrap().parse().unwrap();
    (kept, total)
}

/// How many type names a build took from the memo and made
/// (`lowering cache types: ... (N names from the memo, M made; memo read ...)`).
fn names_from_memo(output: &Output) -> (usize, usize) {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find(|line| line.contains(" names from the memo, "))
        .unwrap_or_else(|| panic!("no memo line: {err}"));
    let inside = &line[line.rfind('(').unwrap() + 1..];
    let mut numbers = inside.split(|c: char| !c.is_ascii_digit()).filter(|piece| !piece.is_empty());
    let hits = numbers.next().unwrap().parse().unwrap();
    let made = numbers.next().unwrap().parse().unwrap();
    (hits, made)
}

/// Whether the build stored the type-name memo (`... memo read ... ms of N
/// names, stored K names in S ms` or `..., not stored`).
fn memo_stored(output: &Output) -> bool {
    let err = text(&output.stderr);
    let line = err
        .lines()
        .find(|line| line.contains(" names from the memo, "))
        .unwrap_or_else(|| panic!("no memo line: {err}"));
    if line.contains(", not stored)") {
        false
    } else {
        assert!(line.contains(", stored "), "{line}");
        true
    }
}

/// How many runs the build left out for a type of a name another type has
/// (`lowering runs skipped for an ambiguous type: N`), 0 where it says none.
fn runs_left_out(output: &Output) -> usize {
    text(&output.stderr)
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering runs skipped for an ambiguous type: "))
        .map(|n| n.parse().unwrap())
        .unwrap_or(0)
}

/// The runs the build named as left out, one line each.
fn left_out_named(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering run left out for an ambiguous type: "))
        .map(str::to_string)
        .collect()
}

/// How many times the build warned that G holds an id form.
fn g_warnings(output: &Output) -> usize {
    text(&output.stderr).lines().filter(|line| line.contains("warning: G holds an id form")).count()
}

/// A program for the tests of types that share a name: `program`, with an
/// interface and a struct that implements it (which G holds), and two structs
/// in util that code uses, so the last two declarations are types some runs
/// reach (`LSC_LOWER_TEST_TWIN`).
fn twin_program(directory: &Path) {
    program(directory);
    let append = |file: &str, text: &str| {
        let path = directory.join(file);
        let mut source = std::fs::read_to_string(&path).unwrap();
        source.push_str(text);
        std::fs::write(&path, source).unwrap();
    };
    append(
        "shapes/shapes.lsc",
        "\npub interface Area:\n  fn area(self) -> int\n\npub struct Sq impl Area:\n  side: int\n\n  fn area(self) -> int:\n    self.side.mul(self.side, saturate)\n\npub fn areaOf(s: Sq) -> int:\n  s.area()\n",
    );
    append(
        "util/util.lsc",
        "\npub struct Marker:\n  m: int\n\npub struct Other:\n  o: int\n\npub fn mark() -> int:\n  Marker(m: 1).m.add(Other(o: 2).o, saturate)\n",
    );
    edit(
        directory,
        "main.lsc",
        "  log(util.twice(3))\n",
        "  log(util.twice(3))\n  log(util.mark())\n  log(shapes.areaOf(shapes.Sq(side: 2)))\n",
    );
}

/// What the lowering cache said of the instances' and codecs' runs, one
/// line for all of them: `hit (instances)` where every one was kept, else
/// `miss (instances)`, or nothing where the program has none.
fn instances_said(output: &Output) -> Option<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering cache "))
        .find(|rest| rest.ends_with(" (instances)"))
        .map(str::to_string)
}

/// The lowering cache's entries in `directory/cache` (lower_cache.lsc,
/// `lowerCacheVersion`).
fn lower_entries(directory: &Path) -> Vec<PathBuf> {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-lower-cache 1")
        })
        .collect();
    out.sort();
    out
}

const MAIN: &str = "import shapes
import util

fn main[log]():
  log(util.greeting())
  p = shapes.Point(x: 1)
  log(shapes.describe(p))
  log(util.twice(3))
  log(util.firstOf([\"a\", \"b\"]) ?: \"\")
  base = 10
  addBase = x => x.add(base, saturate)
  log(addBase(1))
  log(p.sum())
  applied = shapes.applied(3): n => n.add(1, saturate)
  log(applied)
";

const UTIL: &str = "pub fn greeting() -> str:
  \"hello\"

pub fn twice(n: int in 0..1000) -> int:
  n * 2

pub fn firstOf<T>(xs: List<T>) -> T | null:
  xs.get(0)
";

const SHAPES: &str = "pub fn applied(n: int in 0..1000, f: (int) -> int) -> int:
  f(n)

pub struct Point:
  x: int
  y: int = 2

  fn sum(self) -> int:
    self.x.add(self.y, saturate)

pub fn describe(p: Point) -> str:
  f'${p.x},${p.y}'
";

/// A program of three modules: the root, shapes and util. It has a
/// generic's instance and a field default, whose copies sit after every
/// module, a closure, and a block function of shapes that the root's
/// call inlines, keeping the block function's own lines.
fn program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), UTIL).unwrap();
    std::fs::create_dir_all(directory.join("shapes")).unwrap();
    std::fs::write(directory.join("shapes/shapes.lsc"), SHAPES).unwrap();
}

/// `old` in `file`, found exactly once, becomes `new`.
fn edit(directory: &Path, file: &str, old: &str, new: &str) {
    let path = directory.join(file);
    let was = std::fs::read_to_string(&path).unwrap();
    assert_eq!(was.matches(old).count(), 1, "`{old}` in {file}");
    std::fs::write(&path, was.replace(old, new)).unwrap();
}

/// `LSC_REFUSAL_SCANS=old` and `=verify` reach a build that a kept executable
/// could serve, as the lowering cache's kill switches do: the build skips the
/// executable's lookup (a kept executable skips the refusal scans) and says
/// so, and `fast` still takes the kept executable.
#[test]
fn the_refusal_scans_switch_skips_the_executable_lookup() {
    let directory = scratch("refusal-scans");
    program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let (cold_bytes, _, _) = outcome(&directory, &args, &[]);
    let skipped = |mode: &str| format!("lsc build: cache lookup skipped: LSC_REFUSAL_SCANS={mode}");
    let (_, _, fast) = outcome(&directory, &args, &[]);
    let fast_err = text(&fast.stderr);
    assert!(!fast_err.contains("LSC_REFUSAL_SCANS"), "fast skipped the lookup: {fast_err}");
    assert!(
        fast_err.lines().any(|line| line == "lsc build: cache hit"),
        "fast did not take the kept executable: {fast_err}"
    );
    for mode in ["old", "verify"] {
        let (bytes, _, built) = outcome(&directory, &args, &[("LSC_REFUSAL_SCANS", mode)]);
        let err = text(&built.stderr);
        assert!(err.lines().any(|line| line == skipped(mode)), "{mode}: {err}");
        assert_eq!(bytes, cold_bytes, "{mode} built other bytes");
    }
}

/// The targets each test builds for: one of each machine lsc writes.
const TARGETS: [&str; 3] = ["x86_64-linux", "arm64-linux", "arm64-macos"];

/// With `LSC_LOWER_FORMS` unset, a CI with no `LSC_CI_RUN_KIND`
/// (LightScript's own) is keyed apart from one that sets a run kind
/// (another repo's, steps mode), so a build in the one misses entries the
/// other kept. It sets both variables itself, so it shows the switch reads
/// the run kind, not what the CI's own environment holds; `formsModes`
/// (lower_forms.test.lsc) pins which mode each gets.
#[test]
fn lower_forms_is_verify_in_lightscripts_ci_and_off_in_steps_ci() {
    let directory = scratch("forms-ci-default");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    // Both builds in a CI, since a CI also turns other checks on, which
    // the keys hold: the first in steps CI, so the switch is off.
    let steps = [("LSC_LOWER_FORMS", ""), ("CI", "1"), ("LSC_CI_RUN_KIND", "pull")];
    let (_, _, kept) = outcome(&directory, &args, &steps);
    assert_eq!(modules_said(&kept), ["miss (root)", "miss shapes", "miss util"]);
    edit(&directory, "util/util.lsc", "\"hello\"", "\"hello, world\"");
    let (_, _, other_ci) = outcome(&directory, &args, &steps);
    assert_eq!(
        modules_said(&other_ci),
        ["hit (root)", "hit shapes", "miss util"],
        "steps CI did not hit its own entries"
    );
    edit(&directory, "util/util.lsc", "\"hello, world\"", "\"hello\"");
    let own = [("LSC_LOWER_FORMS", ""), ("CI", "1"), ("LSC_CI_RUN_KIND", "")];
    let (_, _, own_ci) = outcome(&directory, &args, &own);
    assert_eq!(
        modules_said(&own_ci),
        ["miss (root)", "miss shapes", "miss util"],
        "LightScript's CI did not check the facts"
    );
}

/// An entry kept with `LSC_LOWER_FORMS=off` holds no form facts, so a
/// build that checks them (`verify`) keys every module afresh, rather than
/// reading an entry with none (lower_cache.lsc's G holds whether the switch
/// is on), and the build passes; after an edit, the modules it leaves alone
/// hit the entries `verify` kept.
#[test]
fn entries_kept_with_lower_forms_off_are_not_read_under_verify() {
    let directory = scratch("forms-off-then-verify");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let (off_bytes, _, off) = outcome(&directory, &args, &[("LSC_LOWER_FORMS", "off")]);
    assert_eq!(modules_said(&off), ["miss (root)", "miss shapes", "miss util"]);
    let (bytes, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_FORMS", "verify")]);
    assert_eq!(modules_said(&verify), ["miss (root)", "miss shapes", "miss util"]);
    assert!(bytes == off_bytes, "verify gave other bytes than off");
    // An edit, so the build lowers again rather than keeping the whole
    // build: the two modules it leaves alone hit their verify entries.
    edit(&directory, "util/util.lsc", "\"hello\"", "\"hello, world\"");
    let (_, _, again) = outcome(&directory, &args, &[("LSC_LOWER_FORMS", "verify")]);
    assert_eq!(modules_said(&again), ["hit (root)", "hit shapes", "miss util"]);
}

/// `LSC_LOWER_FREE` changes only how long the decoded hits live (freed
/// once the program is lowered, or kept to the process's end with `off`),
/// never the code: for each target, a warm build that keeps two modules'
/// lowering gives the bytes and the lines a build with no cache gives,
/// with the switch on and with it off. A value it does not take stops lsc
/// before any work.
#[test]
fn lower_free_on_and_off_build_the_same_bytes() {
    for target in TARGETS {
        let directory = scratch(&format!("lower-free-{target}"));
        program(&directory);
        let args = ["build", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss shapes", "miss util"]);
        let mut was = "\"hello\"".to_string();
        for mode in ["on", "off"] {
            // An edit for each build, so each lowers again from the kept
            // hits rather than keeping the whole executable.
            let now = format!("\"hello, {mode}\"");
            edit(&directory, "util/util.lsc", &was, &now);
            was = now;
            let (bytes, printed, warm) = outcome(&directory, &args, &[("LSC_LOWER_FREE", mode)]);
            assert_eq!(modules_said(&warm), ["hit (root)", "hit shapes", "miss util"], "{target} {mode}");
            // The free path runs with `on` and not with `off`.
            let freed = text(&warm.stderr).contains("decoded hits go to the lowering alone");
            assert_eq!(freed, mode == "on", "{target} {mode}: the free path's log line");
            let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
            assert!(
                bytes == fresh,
                "{target}: LSC_LOWER_FREE={mode} gave other bytes than a build with no cache"
            );
            assert_eq!(printed, fresh_printed, "{target} {mode}");
        }
    }
    let directory = scratch("lower-free-refused");
    program(&directory);
    let refused = build_with(&directory, &["build", "main.lsc", "-o", "out"], &[("LSC_LOWER_FREE", "yes")]);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(
        text(&refused.stderr),
        "error: LSC_LOWER_FREE=yes is not a mode of lsc's lowering: write on or off, or leave it unset for on\n"
    );
}

/// `LSC_LOWER_KEEP_EARLY` changes only when the fresh runs are kept (in a
/// task before the inlining, or after the lowering with `off`), never the
/// code or what the cache keeps: for each target, a build that lowers two
/// modules afresh gives the bytes and the lines a build with no cache gives,
/// with the switch on and with it off, and the next build, which edits one of
/// them, finds the other kept. A value it does not take stops lsc before any
/// work.
#[test]
fn lower_keep_early_on_and_off_build_the_same_bytes_and_keep_the_runs() {
    for target in TARGETS {
        let directory = scratch(&format!("lower-keep-early-{target}"));
        program(&directory);
        let args = ["build", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss shapes", "miss util"]);
        let mut util_was = "\"hello\"".to_string();
        let mut shapes_was = "${p.x},${p.y}".to_string();
        for mode in ["on", "off"] {
            let util_now = format!("\"hello, {mode}\"");
            edit(&directory, "util/util.lsc", &util_was, &util_now);
            util_was = util_now;
            let shapes_now = format!("${{p.x}}-{mode}-${{p.y}}");
            edit(&directory, "shapes/shapes.lsc", &shapes_was, &shapes_now);
            shapes_was = shapes_now;
            let (bytes, printed, built) = outcome(&directory, &args, &[("LSC_LOWER_KEEP_EARLY", mode)]);
            assert_eq!(modules_said(&built), ["hit (root)", "miss shapes", "miss util"], "{target} {mode}");
            // The early keep runs with `on` and not with `off`.
            let early = text(&built.stderr).contains("fresh runs kept before the inlining");
            assert_eq!(early, mode == "on", "{target} {mode}: the early keep's log line");
            let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
            assert!(
                bytes == fresh,
                "{target}: LSC_LOWER_KEEP_EARLY={mode} gave other bytes than a build with no cache"
            );
            assert_eq!(printed, fresh_printed, "{target} {mode}");
            // What that build kept: shapes' fresh run, which an edit to util
            // alone finds.
            let util_next = format!("\"hello again, {mode}\"");
            edit(&directory, "util/util.lsc", &util_was, &util_next);
            util_was = util_next;
            let (_, _, next) = outcome(&directory, &args, &[]);
            assert_eq!(
                modules_said(&next),
                ["hit (root)", "hit shapes", "miss util"],
                "{target} {mode}: kept"
            );
        }
    }
    let directory = scratch("lower-keep-early-refused");
    program(&directory);
    let refused =
        build_with(&directory, &["build", "main.lsc", "-o", "out"], &[("LSC_LOWER_KEEP_EARLY", "yes")]);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(
        text(&refused.stderr),
        "error: LSC_LOWER_KEEP_EARLY=yes is not a mode of lsc's lowering: write on or off, or leave it unset for on\n"
    );
}

/// The fresh runs' bytes are made in tasks of 64 runs (lower_cache.lsc,
/// `keptRunBytesIn`) and joined back by index: a cold build of a program of
/// more modules than one task holds keeps each module's lowering under its
/// own key, which a warm build under `LSC_LOWER_CACHE=verify` confirms by
/// comparing every kept run with that module lowered again; with the early
/// keep on and off.
#[test]
fn runs_kept_in_tasks_hold_each_modules_own_lowering() {
    let count = 70;
    for mode in ["on", "off"] {
        let directory = scratch(&format!("many-runs-{mode}"));
        let mut main = String::new();
        for n in 0..count {
            main.push_str(&format!("import m{n}\n"));
            std::fs::create_dir_all(directory.join(format!("m{n}"))).unwrap();
            std::fs::write(
                directory.join(format!("m{n}/m{n}.lsc")),
                format!("pub fn value() -> str:\n  \"module {n}\"\n"),
            )
            .unwrap();
        }
        main.push_str("\nfn main[log]():\n");
        for n in 0..count {
            main.push_str(&format!("  log(m{n}.value())\n"));
        }
        std::fs::write(directory.join("main.lsc"), &main).unwrap();
        let args = ["build", "main.lsc", "-o", "out"];
        let cold = build_with(&directory, &args, &[("LSC_LOWER_KEEP_EARLY", mode)]);
        assert!(cold.status.success(), "{mode}: the cold build failed: {}", text(&cold.stderr));
        // An edit to one module: each other module's kept run is read back,
        // and verify lowers it again and compares the two.
        edit(&directory, "m0/m0.lsc", "\"module 0\"", "\"module 0, again\"");
        let verify = build_with(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
        let err = text(&verify.stderr);
        assert!(verify.status.success(), "{mode}: verify found a kept run that differs: {err}");
        let matched: usize = err
            .lines()
            .find_map(|line| {
                line.split("lowering cache verify: ").nth(1)?.strip_suffix(" kept runs match")?.parse().ok()
            })
            .unwrap_or_else(|| panic!("{mode}: no `kept runs match` line in: {err}"));
        assert!(
            matched >= count - 1,
            "{mode}: verify compared {matched} kept runs, fewer than {}: {err}",
            count - 1
        );
    }
}

#[test]
fn an_edit_keeps_the_other_modules_lowering() {
    for target in TARGETS {
        let directory = scratch(&format!("keeps-{target}"));
        program(&directory);
        let args = ["build", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss shapes", "miss util"]);
        // The three modules' runs and the instances' one.
        assert_eq!(lower_entries(&directory).len(), 4);
        edit(&directory, "util/util.lsc", "\"hello\"", "\"hello, world\"");
        let (bytes, printed, warm) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&warm), ["hit (root)", "hit shapes", "miss util"]);
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{target}: a build that kept two modules' lowering gave other bytes");
        assert_eq!(printed, fresh_printed);
        assert_eq!(lower_entries(&directory).len(), 5);
    }
}

/// The type-name memo is kept per target in a shared cache: after another
/// target is built in it, an edit that interns no type takes the first target's
/// names from its memo, makes only the names of types with no short key
/// (`LSC_LOWER_TEST_TWIN=later`), and stores nothing.
#[test]
fn the_type_name_memo_is_kept_per_target_in_a_shared_cache() {
    let directory = scratch("memo-per-target");
    program(&directory);
    let build = |target: &str| ["build", "--target", target, "main.lsc", "-o", "out"].map(String::from);
    let run = |target: &str| {
        let args = build(target);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        // `later` adds a type whose part is interned after it: its name has no
        // short key, so a build makes it every time (a miss) and is still not
        // reason to write the memo.
        outcome(&directory, &refs, &[("LSC_LOWER_TEST_TWIN", "later")]).2
    };
    let cold = run(TARGETS[0]);
    assert_eq!(names_from_memo(&cold).0, 0, "a cold build took names from no memo");
    assert!(memo_stored(&cold), "the cold build did not store the memo");
    run(TARGETS[1]);
    edit(&directory, "util/util.lsc", "\"hello\"", "\"hello, world\"");
    let warm = run(TARGETS[0]);
    let (hits, made) = names_from_memo(&warm);
    assert!(hits > 0, "hits {hits}, made {made}: the first target's memo was replaced");
    assert!(made > 0, "no type lacked a short key, so the test proves nothing");
    assert!(!memo_stored(&warm), "a build that made no keyed name stored the memo");
}

/// Two programs built for one target in one cache each keep their own type
/// names: after the other is built, an edit that interns no type takes every
/// name from the memo and makes none. The programs differ by a file, which
/// the memo's key holds.
#[test]
fn two_programs_in_one_cache_keep_their_own_type_names() {
    let args = ["build", "--target", TARGETS[0], "main.lsc", "-o", "out"];
    let one = scratch("memo-two-a");
    let two = scratch("memo-two-b");
    program(&one);
    program(&two);
    let add = |directory: &Path, text: &str| {
        let util = directory.join("util/util.lsc");
        let mut source = std::fs::read_to_string(&util).unwrap();
        source.push_str(text);
        std::fs::write(&util, source).unwrap();
    };
    add(&one, "\nstruct OnlyOne:\n  one: int\n\nfn only_one() -> int:\n  [OnlyOne(one: 1)].length()\n");
    std::fs::create_dir_all(two.join("other")).unwrap();
    std::fs::write(
        two.join("other/other.lsc"),
        "pub struct OnlyTwo:\n  two: int\n\npub fn onlyTwo() -> int:\n  [OnlyTwo(two: 2)].length()\n",
    )
    .unwrap();
    edit(&two, "main.lsc", "import util\n", "import util\nimport other\n");
    edit(&two, "main.lsc", "  log(util.twice(3))\n", "  log(util.twice(3))\n  log(other.onlyTwo())\n");
    let cache = one.join("cache");
    outcome_in(&one, &cache, &args, &[]);
    outcome_in(&two, &cache, &args, &[]);
    edit(&one, "util/util.lsc", "\"hello\"", "\"hello, world\"");
    let (hits, made) = names_from_memo(&outcome_in(&one, &cache, &args, &[]).2);
    assert!(hits > 0 && made == 0, "hits {hits}, made {made}: the other program's build replaced the memo");
}

/// A type of a name another type has, in G: the build lowers under ids and
/// warns once, and after a comment edit the next build misses only the edited
/// module's run.
#[test]
fn a_twin_in_g_lowers_under_ids_and_the_next_build_hits() {
    let directory = scratch("twin-g");
    twin_program(&directory);
    let args = ["build", "--target", TARGETS[0], "main.lsc", "-o", "out"];
    let twin = [("LSC_LOWER_TEST_TWIN", "g")];
    let (cold_bytes, _, cold) = outcome(&directory, &args, &twin);
    assert_eq!(g_warnings(&cold), 1, "{}", text(&cold.stderr));
    // The runs left out are counted whichever way the build is keyed.
    assert!(text(&cold.stderr).contains("lowering runs skipped for an ambiguous type: "));
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(cold_bytes == fresh, "the build under ids gave other bytes");
    // Under id keys, a comment after the last item moves only its own
    // module's run's key.
    edit(&directory, "util/util.lsc", "xs.get(0)\n", "xs.get(0)\n// after the last item\n");
    let (warm_bytes, _, warm) = outcome(&directory, &args, &twin);
    assert_eq!(g_warnings(&warm), 1, "one warning a build");
    let (fresh_after, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(warm_bytes == fresh_after);
    let (kept, total) = runs_kept(&warm);
    assert_eq!(runs_left_out(&warm), 0);
    assert_eq!(runs_missed(&warm), ["util greeting"], "{}", text(&warm.stderr));
    assert_eq!(kept + 1, total);
}

/// A run whose key holds a type of a shared name has no key: nothing is read
/// for it and nothing is stored under it, so the build lowers it afresh each
/// time, and its name is logged.
#[test]
fn a_run_holding_a_twin_reads_and_stores_nothing() {
    let directory = scratch("twin-run");
    twin_program(&directory);
    let args = ["build", "--target", TARGETS[0], "main.lsc", "-o", "out"];
    let twin = [("LSC_LOWER_TEST_TWIN", "last")];
    let (_, _, cold) = outcome(&directory, &args, &twin);
    let (_, total) = runs_kept(&cold);
    let left_out = runs_left_out(&cold);
    assert!(left_out > 0, "no run held the twin: {}", text(&cold.stderr));
    assert_eq!(left_out_named(&cold).len(), left_out);
    assert_eq!(lower_entries(&directory).len(), total - left_out, "an entry was stored for a held run");
    edit(&directory, "util/util.lsc", "xs.get(0)\n", "xs.get(0)\n// after the last item\n");
    let (_, _, warm) = outcome(&directory, &args, &twin);
    assert_eq!(runs_kept(&warm), (total - left_out, total), "{}", text(&warm.stderr));
    assert_eq!(lower_entries(&directory).len(), total - left_out, "a held run was stored by the next build");
}

/// Under the G fallback, a run that holds a pair outside G is still left out:
/// named in the log, with no entry stored; and a second build in the same
/// cache with another pair outside G, verified against fresh lowerings, replays
/// nothing wrong.
#[test]
fn under_the_g_fallback_a_run_holding_a_pair_outside_g_is_left_out() {
    let directory = scratch("twin-g-and-run");
    twin_program(&directory);
    let args = ["build", "--target", TARGETS[0], "main.lsc", "-o", "out"];
    let (_, _, first) = outcome(&directory, &args, &[("LSC_LOWER_TEST_TWIN", "g+last")]);
    assert_eq!(g_warnings(&first), 1, "{}", text(&first.stderr));
    let (_, total) = runs_kept(&first);
    let held_first = runs_left_out(&first);
    assert!(held_first > 0, "no run held the pair outside G: {}", text(&first.stderr));
    assert_eq!(left_out_named(&first).len(), held_first);
    assert_eq!(lower_entries(&directory).len(), total - held_first, "a held run was stored");
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    let vars = [("LSC_LOWER_TEST_TWIN", "g+before_last"), ("LSC_LOWER_CACHE", "verify")];
    let (bytes, _, second) = outcome(&directory, &args, &vars);
    assert!(bytes == fresh, "the verified build gave other bytes");
    assert_eq!(g_warnings(&second), 1);
    let held_second = runs_left_out(&second);
    assert!(held_second > 0, "{}", text(&second.stderr));
    assert_eq!(left_out_named(&second).len(), held_second);
}

/// A pair outside G across two builds that share a cache, as another type
/// shares its name in each: no kept run replays for a run that holds the
/// pair (verify compares each kept run with a fresh lowering).
#[test]
fn a_twin_outside_g_across_two_builds_gives_no_wrong_hit() {
    let directory = scratch("twin-swap");
    twin_program(&directory);
    let args = ["build", "--target", TARGETS[0], "main.lsc", "-o", "out"];
    let (_, _, first) = outcome(&directory, &args, &[("LSC_LOWER_TEST_TWIN", "last")]);
    let (_, total) = runs_kept(&first);
    let held_first = runs_left_out(&first);
    assert_eq!(g_warnings(&first), 0, "{}", text(&first.stderr));
    assert_eq!(lower_entries(&directory).len(), total - held_first, "the first build stored a held run");
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    let second_vars = [("LSC_LOWER_TEST_TWIN", "before_last"), ("LSC_LOWER_CACHE", "verify")];
    let (bytes, _, second) = outcome(&directory, &args, &second_vars);
    assert!(bytes == fresh, "the verified build gave other bytes");
    assert_eq!(g_warnings(&second), 0);
    let held_second = runs_left_out(&second);
    assert!(held_first > 0 && held_second > 0, "{held_first} and {held_second} runs held a twin");
    assert_eq!(left_out_named(&second).len(), held_second);
    let (kept, _) = runs_kept(&second);
    assert!(kept + held_second <= total, "{kept} kept and {held_second} held of {total}");
}

/// Under `--reached-only` (reach.lsc), an edit to what the cut leaves out
/// keeps the modules it doesn't touch: renaming a function nothing reaches,
/// then calling one that nothing reached before. G leaves out the
/// signatures of the functions the cut dropped (lower_cache.lsc,
/// `globalDigest`; `Program.reach_dropped`), as it does a lowered plain
/// function's; before, each such edit moved G, and every module missed.
#[test]
fn a_reached_only_edit_to_what_the_cut_drops_keeps_the_other_modules() {
    for target in TARGETS {
        let directory = scratch(&format!("reached-keeps-{target}"));
        program(&directory);
        // `other` stays unreached throughout so the cut skips a body on both
        // builds.
        edit(
            &directory,
            "util/util.lsc",
            "pub fn twice(",
            "pub fn spare() -> int:\n  7\n\npub fn other() -> int:\n  8\n\npub fn twice(",
        );
        let args = ["build", "--reached-only", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss shapes", "miss util"]);
        // Renamed, `spare` is still left out: util's nodes moved, the
        // others' keys did not.
        edit(&directory, "util/util.lsc", "pub fn spare()", "pub fn spared()");
        let (bytes, printed, renamed) = outcome(&directory, &args, &[]);
        // util hits too: the renamed function is reached by no run, so no run's key holds it.
        assert_eq!(modules_said(&renamed), ["hit (root)", "hit shapes", "hit util"], "{target}: rename");
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{target}: a reached-only build that kept two modules gave other bytes");
        assert_eq!(printed, fresh_printed);
        // Called, `spared` joins the reached set: the root's nodes and
        // util's functions moved, shapes' key did not.
        edit(&directory, "main.lsc", "  log(p.sum())\n", "  log(p.sum())\n  log(util.spared())\n");
        let (bytes, printed, reached) = outcome(&directory, &args, &[]);
        assert_eq!(
            modules_said(&reached),
            ["miss (root)", "hit shapes", "miss util"],
            "{target}: newly reached"
        );
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{target}: a reached-only build that kept shapes gave other bytes");
        assert_eq!(printed, fresh_printed);
    }
}

/// A stamp is a constant of the build that the module calling `build.get`
/// lowers into its code (lower_typed.lsc, `BuildStamp`), through the
/// method the typer gives that call (TypeFacts.methods, in L): a build
/// with another stamp misses that module and keeps the others.
#[test]
fn another_stamp_misses_the_module_that_reads_it() {
    for target in TARGETS {
        let directory = scratch(&format!("stamp-{target}"));
        program(&directory);
        edit(&directory, "util/util.lsc", "\"hello\"", "build.get(\"commit\") ?: \"hello\"");
        let first = ["build", "--stamp", "commit=aaa", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &first, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss shapes", "miss util"]);
        let second = ["build", "--stamp", "commit=bbb", "--target", target, "main.lsc", "-o", "out"];
        let (bytes, printed, warm) = outcome(&directory, &second, &[]);
        assert_eq!(
            modules_said(&warm),
            ["hit (root)", "hit shapes", "miss util"],
            "{target}: {}",
            text(&warm.stderr)
        );
        let (fresh, fresh_printed, _) = outcome(&directory, &second, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{target}: a build with another stamp gave other bytes");
        assert_eq!(printed, fresh_printed);
    }
}

/// A module of optional capabilities: a
/// check, a `?.` and a call that forwards one, so its lowering reads
/// `TypeFacts.capability_checks` and `capability_masks` (tags 25 and 26
/// in `digNodeFacts`).
const OPT: &str = "pub fn probe[env?]() -> str:
  if env != null: \"env present\" else: \"env absent\"

pub fn peek[fs.read?](path: str) -> str:
  got <= fs?.readTextStrict(path)
  if got is str: return \"read\"
  if got is IoError: return \"missing\"
  \"absent\"

pub fn relay[fs.read?](path: str) -> str:
  got <= peek(path)
  got
";

const OPT_MAIN: &str = "import opt

fn main[log, env, fs.read]():
  log(opt.probe())
  seen <= opt.relay(\"/lsc-optional-no-such-file\")
  log(seen)
  none <= opt.relay[](\"/lsc-optional-no-such-file\")
  log(none)
";

/// An edit to a callee's optional list, adding one and then reordering
/// them, changes each caller's mask and the callee's checks: the root's
/// lowering misses with its masks, and each warm build gives the bytes of
/// a build with no cache. An edit to the root's body alone
/// keeps `opt`'s lowering, its checks and masks with it.
#[test]
fn an_edit_to_an_optional_list_misses_each_caller() {
    for target in TARGETS {
        let directory = scratch(&format!("optional-{target}"));
        std::fs::write(directory.join("main.lsc"), OPT_MAIN).unwrap();
        std::fs::create_dir_all(directory.join("opt")).unwrap();
        std::fs::write(directory.join("opt/opt.lsc"), OPT).unwrap();
        let args = ["build", "--target", target, "main.lsc", "-o", "out"];
        let (_, _, cold) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&cold), ["miss (root)", "miss opt"], "{target}");
        let same = |what: &str| {
            let (bytes, printed, _) = outcome(&directory, &args, &[]);
            let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
            assert!(bytes == fresh, "{target}: {what}: a warm build gave other bytes");
            assert_eq!(printed, fresh_printed, "{target}: {what}");
        };
        edit(
            &directory,
            "opt/opt.lsc",
            "probe[env?]() -> str:\n  if env",
            "probe[log?, env?]() -> str:\n  if log != null: return \"log\"\n  if env",
        );
        let (_, _, added) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&added), ["miss (root)", "miss opt"], "{target}: {}", text(&added.stderr));
        same("a capability added");
        edit(&directory, "opt/opt.lsc", "probe[log?, env?]", "probe[env?, log?]");
        same("the list reordered");
        edit(&directory, "main.lsc", "log(none)", "log(none + \"!\")");
        let (_, _, body) = outcome(&directory, &args, &[]);
        assert_eq!(modules_said(&body), ["miss (root)", "hit opt"], "{target}: {}", text(&body.stderr));
        same("an edit to the root's body");
    }
}

/// shapes' `describe` as a chain of `count` statements, one a line, each
/// adding to the string before it, as a measured edit of a large program does, with no new
/// function, string the program prints or warning: 130 take shapes past
/// a step of its node slot and of its line slot, inside 2048 of each;
/// 600 take its node slot past 2048.
fn chain(count: usize) -> String {
    let mut out = String::from("  s0 = f'${p.x},${p.y}'\n");
    for i in 1..count {
        out.push_str(&format!("  s{i} = s{} + \".\"\n", i - 1));
    }
    out.push_str(&format!("  s{}\n", count - 1));
    out
}

/// shapes' `describe` as it is, then 2100 lines of comments, which take
/// its line slot past 2048 and add no node.
fn comment_lines() -> String {
    let mut out = String::from("  f'${p.x},${p.y}'\n");
    for i in 0..2100 {
        out.push_str(&format!("// line {i}\n"));
    }
    out
}

/// What `edits()` puts in shapes' `describe` for "slot step", "past 2048
/// nodes" and "past 2048 lines".
static STEP: LazyLock<String> = LazyLock::new(|| chain(130));
static PAST_NODES: LazyLock<String> = LazyLock::new(|| chain(600));
static PAST_LINES: LazyLock<String> = LazyLock::new(comment_lines);

/// An edit: its name, the file, the text it replaces, what replaces it,
/// and the modules that hit.
type Edit = (&'static str, &'static str, &'static str, &'static str, &'static [&'static str]);

/// The edits `each_edit_shard_*` checks, each from the program as
/// `program` writes it.
fn edits() -> [Edit; 22] {
    // An edit that moves a node id that G holds (a generic's instance past
    // the last slot, a closure type) misses every module until G writes
    // those relative to their declarations; one that
    // moves a function's index keeps the other modules, whose kept ops are
    // placed where the build has their callees, and whose keys hold each
    // callee by name with its facts; a module's copies past
    // the slots, as a field default's, are in its own L, not G. Lines are out of G: an edit that only moves lines misses its own
    // module and those that hold a copy of what it moved. The lists say
    // which modules hit today, so a change that loses a hit fails here.
    //
    // "slot step" takes shapes, the middle module, across steps of its
    // slot of node ids and of lines, as that edit's third round does to a large program's model; util, after it, starts where it did, since every slot is a
    // whole number of 2048s (modules.lsc, `moduleSlot`). "past 2048 nodes" takes a slot across a multiple
    // of 2048, which moves util's ids and the slots' end: the keys write
    // node ids by their places in their slots (lower_cache.lsc,
    // `NodePlaces`) and G no count of them, so only shapes misses; "past
    // 2048 lines" moves util's lines alone, and the keys hold lines from
    // their file's start (`fileLine`), so every module hits.
    let step = STEP.as_str();
    let past_nodes = PAST_NODES.as_str();
    let past_lines = PAST_LINES.as_str();
    [
        ("string", "util/util.lsc", "\"hello\"", "\"hello, world\"", &["(root)", "shapes"]),
        ("statement", "util/util.lsc", "  n * 2\n", "  m = n * 2\n  m\n", &["(root)", "shapes"]),
        // Lines that move util's places, its instance's lines and its
        // signatures' lines, none of which another module's lowering
        // reads.
        (
            "lines",
            "util/util.lsc",
            "pub fn greeting",
            "// a line\n// and another\npub fn greeting",
            &["(root)", "shapes"],
        ),
        (
            "lines above a generic",
            "util/util.lsc",
            "pub fn firstOf",
            "// a line\npub fn firstOf",
            // util keeps its run too: a run's key holds the nodes its functions reach, and
            // none of util's reaches the generic, whose body is lowered in an instance run.
            &["(root)", "shapes", "util"],
        ),
        // The root holds a copy of `Point`'s field default, made at the
        // call's own place, so a line above the default moves nothing the
        // root reads; the root's inlined copy of `applied` keeps
        // `applied`'s own lines, so a line above it misses the root too.
        (
            "lines above a field default",
            "shapes/shapes.lsc",
            "pub struct Point:",
            "// a line\npub struct Point:",
            &["(root)", "util"],
        ),
        (
            "lines above a block function",
            "shapes/shapes.lsc",
            "pub fn applied",
            "// a line\npub fn applied",
            &["util"],
        ),
        // The body of a block function that the root's call inlines while
        // it lowers: the root's copy sits past the slots, which the keys'
        // memo never keeps (lower_key_memo.lsc, the outer part), so the
        // root misses though its link and check keys hold still.
        ("block function body", "shapes/shapes.lsc", "  f(n)\n", "  f(n.add(1, saturate))\n", &["util"]),
        // The root holds its own copy of the default, made at its call;
        // util reads none of shapes' copies (G holds no module's copies).
        // shapes' own runs reach no copy of the default, so they hit as well (a run's key
        // holds what its functions reach, not its module's slot).
        ("field default", "shapes/shapes.lsc", "y: int = 2", "y: int = 5", &["shapes", "util"]),
        // G holds no declarations: util, which reaches no Point, keeps its
        // run (lower_types_key.lsc, `digDefinition`).
        ("field", "shapes/shapes.lsc", "  y: int = 2\n", "  y: int = 2\n  z: int = 3\n", &["util"]),
        (
            "callee's type",
            "util/util.lsc",
            "pub fn twice(n: int in 0..1000) -> int:\n  n * 2",
            "pub fn twice(n: int in 0..1000) -> str:\n  (n * 2).text()",
            &["shapes"],
        ),
        // Under `LSC_MODULE_KEYS=on` (unset outside CI and our runners), each run
        // keys only the methods its own module reaches, so adding a method on
        // `Point` in `shapes` misses only `shapes`; `(root)` and `util` hit.
        // Under `verify` (unset in CI) every module misses (`each_edit_of_shard`).
        (
            "method",
            "shapes/shapes.lsc",
            "  fn sum",
            "  fn diff(self) -> int:\n    self.x.sub(self.y, saturate)\n\n  fn sum",
            &["(root)", "util"],
        ),
        ("warning", "util/util.lsc", "  n * 2\n", "  unused = 1\n  n * 2\n", &["(root)", "shapes"]),
        // An edit to a generic's body moves only its own module's key: G
        // leaves the instances out (lower_cache.lsc, `noModuleRanges`).
        // util hits too: its own functions reach no node of the generic's body.
        ("generic", "util/util.lsc", "xs.get(0)", "xs.get(1)", &["(root)", "shapes", "util"]),
        // It interns a closure type in the root, which moved every later
        // type's id; types by name keep the other modules (lower_types_key.lsc).
        (
            "closure",
            "main.lsc",
            "x.add(base, saturate)",
            "x.add(base.add(1, saturate), saturate)",
            &["shapes", "util"],
        ),
        (
            "appended",
            "util/util.lsc",
            "  xs.get(0)\n",
            "  xs.get(0)\n\npub fn extra() -> int:\n  1\n",
            &["(root)", "shapes"],
        ),
        // A function added above `twice` moves the index of every function
        // after it, `twice` among them, which the root calls: the root's
        // kept ops are placed where this build has them (lower_jobs.lsc,
        // `JobCallees`).
        (
            "function above a callee",
            "util/util.lsc",
            "pub fn twice",
            "pub fn spare() -> int:\n  1\n\npub fn twice",
            &["(root)", "shapes"],
        ),
        ("root string", "main.lsc", "[\"a\", \"b\"]", "[\"c\", \"b\"]", &["shapes", "util"]),
        ("shapes string", "shapes/shapes.lsc", "${p.x},${p.y}", "${p.x};${p.y}", &["(root)", "util"]),
        ("slot step", "shapes/shapes.lsc", "  f'${p.x},${p.y}'\n", step, &["(root)", "util"]),
        ("past 2048 nodes", "shapes/shapes.lsc", "  f'${p.x},${p.y}'\n", past_nodes, &["(root)", "util"]),
        // The comment lines come after shapes' last node, so they move none
        // of its lines; util's lines move with shapes' line slot, and its
        // keys hold each line from its file's start, so util hits too
        // (cross-program reuse).
        (
            "past 2048 lines",
            "shapes/shapes.lsc",
            "  f'${p.x},${p.y}'\n",
            past_lines,
            &["(root)", "shapes", "util"],
        ),
        // A comment line at the top of shapes moves each of its lines by
        // one in its file: shapes misses, and so does the root, which holds
        // the lines of shapes' block function that its call inlines; util,
        // whose lines move in the joined program but not in its file,
        // hits (cross-program reuse).
        ("top comment", "shapes/shapes.lsc", "pub fn applied", "// a comment\npub fn applied", &["util"]),
    ]
}

/// Each of `edits()` for each of TARGETS, as the target and the edit's
/// place in `edits()`: target by target, in the order that the one test
/// before the shards took them.
fn edit_runs() -> Vec<(&'static str, usize)> {
    let count = edits().len();
    TARGETS.into_iter().flat_map(|target| (0..count).map(move |at| (target, at))).collect()
}

/// How many tests share `edit_runs()`, so that nextest runs them at once:
/// as one test, `each_edit_gives_the_bytes_a_build_without_the_cache_gives`,
/// it took 263 s in CI's run of main 1379bffb on Nov 7 2026, and its
/// saved time was 289 s, the longest lsc test outside n9. Each run builds
/// four times in a cache of its own, so none waits on another. On a quiet
/// build host at 32 jobs the one test took 151 s: a Linux run about 3.7 s and a
/// macOS run about 1.8 s, most of each the cold build and the build
/// without the cache. Every third of the 48 runs gives each shard 16, 10
/// or 11 of them Linux; there the shards took 45 to 47 s. Each
/// `each_edit_shard_*` test below takes one shard; there are `SHARDS` of
/// them.
const SHARDS: usize = 3;

/// Every `SHARDS`th of `edit_runs()` from the `shard`th: the runs that
/// `each_edit_of_shard` takes, and that `the_shards_take_each_edit_once`
/// counts.
fn shard_runs(shard: usize) -> Vec<(&'static str, usize)> {
    edit_runs().into_iter().skip(shard).step_by(SHARDS).collect()
}

/// For each of `shard_runs(shard)`: the edit, built
/// for the target with the lowering cache, hits and misses as its list
/// says, gives the bytes and the warnings a build without the cache
/// gives, and under `LSC_LOWER_CACHE=verify` gives those bytes and finds
/// the 4 kept runs the same.
fn each_edit_of_shard(shard: usize) {
    let edits = edits();
    // Each edit whose hits are not its list's, so one run names them all.
    let mut wrong: Vec<String> = Vec::new();
    for (target, at) in shard_runs(shard) {
        let (name, file, old, new, hits) = edits[at];
        // Whole (`--all-functions`): the edits' lists name what a build that
        // lowers every function keeps, an edit to a function nothing calls
        // among them, which a plain build, cut to what it reaches, never lowers.
        let args = ["build", "--all-functions", "--target", target, "main.lsc", "-o", "out"];
        // A cache of its own: an earlier edit that moved the same ids
        // would have stored the other modules under this edit's keys.
        let directory = scratch(&format!("edits-{target}-{at}"));
        program(&directory);
        outcome(&directory, &args, &[]);
        edit(&directory, file, old, new);
        let (kept, kept_printed, said) = outcome(&directory, &args, &[]);
        // Under CI and our runners, unset `LSC_MODULE_KEYS` defaults to `verify`
        // (today's G decides reuse, so adding a method misses all modules);
        // outside CI, unset defaults to `on` (`(root)` and `util` hit).
        let hits: &[&str] = if name == "method" && module_keys_said(&said).is_some() { &[] } else { hits };
        let expected: Vec<String> = ["(root)", "shapes", "util"]
            .iter()
            .map(|module| format!("{} {module}", if hits.contains(module) { "hit" } else { "miss" }))
            .collect();
        let got = modules_said(&said);
        if got != expected {
            wrong.push(format!("{target}, {name}: {got:?}, not {expected:?}"));
        }
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{target}, {name}: the lowering cache gave other bytes");
        assert_eq!(kept_printed, fresh_printed, "{target}, {name}: other warnings");
        let (verified, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
        assert!(verified == fresh, "{target}, {name}: verify gave other bytes");
        let err = text(&verify.stderr);
        assert!(
            err.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_LOWER_CACHE=verify"),
            "{target}, {name}: {err}"
        );
        assert!(
            // The three modules' runs and the instances' one (lower_instance_runs.lsc).
            err.lines().any(|line| line == "lsc build: lowering cache verify: 4 kept runs match"),
            "{target}, {name}: {err}"
        );
    }
    assert!(wrong.is_empty(), "edits whose hits differ from their lists:\n{}", wrong.join("\n"));
}

macro_rules! each_edit_shards {
    ($($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that an `each_edit_shard_*` test takes.
        const EDIT_SHARDS: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                each_edit_of_shard($shard);
            }
        )*
    };
}

each_edit_shards!(
    each_edit_shard_0: 0,
    each_edit_shard_1: 1,
    each_edit_shard_2: 2,
);

/// The `each_edit_shard_*` tests take each edit for each target once: one
/// test for each shard of `0..SHARDS`, those shards hold each of
/// `edit_runs()` once, and `edit_runs()` holds each of `edits()` for each
/// of TARGETS.
#[test]
fn the_shards_take_each_edit_once() {
    assert_eq!(EDIT_SHARDS, (0..SHARDS).collect::<Vec<_>>());
    let mut taken: Vec<(&str, usize)> = EDIT_SHARDS.iter().flat_map(|&shard| shard_runs(shard)).collect();
    taken.sort_unstable();
    let mut all: Vec<(&str, usize)> = Vec::new();
    for target in TARGETS {
        for at in 0..edits().len() {
            all.push((target, at));
        }
    }
    all.sort_unstable();
    assert_eq!(taken, all);
}

#[test]
fn off_builds_without_the_lowering_cache() {
    let directory = scratch("off");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let off = [("LSC_LOWER_CACHE", "off")];
    let (bytes, printed, first) = outcome(&directory, &args, &off);
    let err = text(&first.stderr);
    assert!(err.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_LOWER_CACHE=off"), "{err}");
    assert!(err.lines().any(|line| line == "lsc build: not stored: LSC_LOWER_CACHE=off"), "{err}");
    assert!(!err.contains("lowering cache"), "{err}");
    assert!(lower_entries(&directory).is_empty());
    // Nor does it take the executable a build with the cache stored.
    outcome(&directory, &args, &[]);
    let (again, again_printed, second) = outcome(&directory, &args, &off);
    assert!(!text(&second.stderr).lines().any(|line| line == "lsc build: cache hit"));
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh && again == fresh, "LSC_LOWER_CACHE=off gave other bytes");
    assert_eq!(printed, fresh_printed);
    assert_eq!(again_printed, fresh_printed);
}

/// A misspelt mode is refused rather than taken as `on`, so a build meant
/// to verify never builds unchecked; `on` is the default's.
#[test]
fn an_unknown_mode_is_refused() {
    let directory = scratch("modes");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    for vars in
        [&[("LSC_LOWER_CACHE", "verfy")][..], &[("LSC_LOWER_CACHE", "verfy"), ("LSC_BUILD_CACHE", "off")][..]]
    {
        let output = build_with(&directory, &args, vars);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "{vars:?}: {err}");
        assert!(err.contains("LSC_LOWER_CACHE=verfy is not a mode"), "{vars:?}: {err}");
    }
    assert!(lower_entries(&directory).is_empty());
    let (on, _, said) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "on")]);
    assert_eq!(modules_said(&said), ["miss (root)", "miss shapes", "miss util"]);
    // The default finds the executable `on` stored: the same build.
    let (default, _, again) = outcome(&directory, &args, &[]);
    assert!(
        text(&again.stderr).lines().any(|line| line == "lsc build: cache hit"),
        "{}",
        text(&again.stderr)
    );
    assert!(on == default, "LSC_LOWER_CACHE=on gave other bytes");
}

/// `bytes` as the entry at `path`, with its meta file naming the new file
/// (cache.lsc, `programIdentity`: its size, inode, modification time and
/// status change time) and sealed again (`cacheSealedWrite`), so the cache
/// reads it as whole and only its decoding or verify can tell.
fn rewrite_entry(path: &Path, bytes: &[u8]) {
    use std::os::unix::fs::MetadataExt;
    std::fs::write(path, bytes).unwrap();
    let info = std::fs::metadata(path).unwrap();
    let identity = format!(
        "{} {} {} {}",
        info.len(),
        info.ino(),
        info.mtime() as i128 * 1_000_000_000 + info.mtime_nsec() as i128,
        info.ctime() as i128 * 1_000_000_000 + info.ctime_nsec() as i128
    );
    let meta = path.with_extension("meta");
    let was = std::fs::read_to_string(&meta).unwrap();
    let mut lines: Vec<&str> = was.splitn(3, '\n').collect();
    assert!(lines.len() == 3, "a meta file of three parts: {was:?}");
    lines[1] = &identity;
    std::fs::write(&meta, lines.join("\n")).unwrap();
    cache_seal::reseal_meta(&meta);
}

#[test]
fn verify_names_a_kept_module_that_differs() {
    let directory = scratch("verify");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    outcome(&directory, &args, &[]);
    // util's entry holds its string's bytes: one letter of them changed is
    // an entry that reads back whole and gives other code.
    let util: Vec<PathBuf> = lower_entries(&directory)
        .into_iter()
        .filter(|path| std::fs::read(path).unwrap().windows(5).any(|w| w == b"hello"))
        .collect();
    assert_eq!(util.len(), 1, "one entry holds `hello`");
    let mut bytes = std::fs::read(&util[0]).unwrap();
    let at = bytes.windows(5).position(|w| w == b"hello").unwrap();
    bytes[at] = b'j';
    rewrite_entry(&util[0], &bytes);
    let verify = build_with(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    assert!(!verify.status.success(), "verify passed a kept module that differs: {err}");
    assert!(err.contains("the module `util`"), "{err}");
    // A damaged entry is a miss, never an error: the edit is in shapes, so
    // only util's damaged entry and shapes miss.
    rewrite_entry(&util[0], &bytes[..bytes.len() / 2]);
    edit(&directory, "shapes/shapes.lsc", "f'${p.x},${p.y}'", "f'${p.x};${p.y}'");
    let (kept, _, said) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&said), ["hit (root)", "miss shapes", "miss util"]);
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "a damaged entry gave other bytes");
}

const SITE_MAIN: &str = "import early
import fill

fn main[log]():
  log(\"started\")
  log(early.count(3))
  log(fill.fill())
";

/// Line 3 allocates `xs`'s copy. The test's edit makes line 4 allocate
/// one too, so the module's job gains a location, line 4's, with the same
/// nodes, types and methods, which leaves G as it was (lower_cache.lsc,
/// `globalDigest`).
const SITE_EARLY: &str = "pub fn count(n: int) -> int:
  xs: List<int> = [1, 2]
  a = xs.concat(xs).length()
  b = xs.length().max(n)
  a.max(b).max(n)
";

const SITE_FILL: &str = "pub fn small(n: int in 0..1000) -> int:
  n * 2

pub fn fill() -> int:
  mut xs: List<int> = []
  let i = 0
  while i < 100000000:
    now xs.push(i)
    now i = i + 1
  xs.length()
";

/// The program's line on stderr, once it printed `stdout` and ended by
/// SIGKILL.
fn stop_line(directory: &Path, stdout: &str) -> String {
    use std::os::unix::process::ExitStatusExt;
    let output = Command::new(directory.join("out")).current_dir(directory).checked_output();
    assert_eq!(output.status.signal(), Some(9), "{:?}: {}", output.status, text(&output.stderr));
    assert_eq!(text(&output.stdout), stdout);
    text(&output.stderr)
}

/// The site an allocation passes heap.lsc's `alloc` is a
/// location of the job that lowered it, which the merge places in the
/// program's table (lower_jobs.lsc, `placedSite`), and a module whose
/// lowering the cache kept carries the site as that job left it. The push
/// in `fill`, a module lowered in a job of its own, runs out of a 1 MiB
/// budget and names its own line, 8, cold. An edit of `early`, whose job
/// the merge places before `fill`'s, gives it one more location and keeps
/// `fill` and the root, so `fill`'s kept site lands one place further on
/// in the table: the stop still names line 8, not early's new line, and
/// the program is the bytes a build with no cache makes.
#[test]
fn a_kept_modules_allocation_names_its_own_line() {
    let directory = scratch("site");
    std::fs::write(directory.join("main.lsc"), SITE_MAIN).unwrap();
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), SITE_EARLY).unwrap();
    std::fs::create_dir_all(directory.join("fill")).unwrap();
    std::fs::write(directory.join("fill/fill.lsc"), SITE_FILL).unwrap();
    let args = ["build", "--memory", "1_mib", "main.lsc", "-o", "out"];
    let (cold_bytes, _, cold) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&cold), ["miss (root)", "miss early", "miss fill"]);
    let new_place = b"early::count (early/early.lsc:4)";
    assert!(!cold_bytes.windows(new_place.len()).any(|w| w == new_place));
    let line = stop_line(&directory, "started\n4\n");
    assert_eq!(
        line,
        "lsc: out of memory: the heap budget (1 MiB) ran out in fill::fill (fill/fill.lsc:8); build with a \
         larger --memory\n"
    );
    edit(&directory, "early/early.lsc", "b = xs.length().max(n)", "b = xs.concat(xs).length()");
    let (bytes, _, kept) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&kept), ["hit (root)", "miss early", "hit fill"]);
    assert!(bytes.windows(new_place.len()).any(|w| w == new_place), "the edit gave `early` no new location");
    assert_eq!(stop_line(&directory, "started\n4\n"), line);
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "a build that kept `fill`'s lowering gave other bytes");
}

/// An earlier module of the program the statement edits build: a struct
/// with a field default, a spread, a call with rest arguments, a block
/// call, a `for` over a generator and a loop that `unswitchLoops`
/// unswitches, each of which a pass copies past the slots; and, after
/// `run`, a parameter's default that is a case, which the link's P holds
/// by its own node (`fieldDefault`), so each edit moves it; an
/// unannotated closure that captures locals, defined where the flow has
/// an ended fact, whose definition the check's cross digest holds with
/// its type variable and local ids; a generic with a bound (`Sig.bounds`,
/// which G holds by node) whose instance copies a field read, with its
/// expression id, past the slots; and a function whose closure waits,
/// which the root calls (`Waiting.closures`, which G holds by node).
const STATEMENT_EARLY: &str = "type Effect = .read | .write

interface Tagged:
  fn tagText(self) -> str

struct Label impl Tagged:
  s: str

  fn tagText(self) -> str:
    self.s

pub struct Point:
  x: int
  y: int = 2

pub struct A:
  n: int

pub struct B:
  s: str

pub type AB = A | B

fn listed(tag: str, ...xs: List<int>) -> str:
  let out = tag
  for x in xs:
    now out = out + \" \" + x.text()
  out

fn twice(body: (int) -> unit):
  body(1)
  body(2)

fn three() -> Seq<int>:
  yield 0
  yield 1

fn count(u: AB, times: int) -> int:
  let total = 0
  let i = 0
  while i < times:
    if u is A: now total = total.add(u.n, saturate)
    now i = i + 1
  total

pub fn run() -> str:
  p = Point(x: 1)
  q = Point(...p, x: 5)
  twice(): _ => pass
  let s = listed(\"a\", 1, 2)
  for x in three():
    now s = s + x.text()
  s + count(A(n: 2), 3).text() + p.y.text() + q.y.text() + shade().text() + scaled([1, 2]).text() + yOf(p, Label(s: \"t\")).text()

fn shade(e: Effect = .read) -> int:
  if e == .read: 1 else: 2

fn scaled(xs: List<int>) -> int:
  let ys = xs
  i = 0
  if i < ys.length():
    now ys = [3]
    addI = y => y.add(i, saturate)
    return addI(ys.length())
  0

fn yOf<T: Tagged>(p: Point, tag: T) -> int:
  p.y

pub fn halved[task](n: int in 0..100) -> int:
  f = v => (task lowered(v)).await
  f(n)

fn lowered(v: int in 0..100) -> int:
  v.add(1, saturate)
";

/// The edits: each adds a statement to the earlier module, or one more of
/// a kind of copy.
const STATEMENT_EDITS: [(&str, &str, &str); 7] = [
    ("statement", "  p = Point(x: 1)\n", "  base = 1\n  p = Point(x: base)\n"),
    ("field default", "  p = Point(x: 1)\n", "  r = Point(x: 7)\n  p = Point(x: r.y)\n"),
    ("spread", "  q = Point(...p, x: 5)\n", "  t = Point(...p, x: 6)\n  q = Point(...t, x: 5)\n"),
    ("rest list", "  let s = listed(\"a\", 1, 2)\n", "  let s = listed(\"a\", 1, 2) + listed(\"b\", 3)\n"),
    (
        "fused loop",
        "  for x in three():\n",
        "  for z in three():\n    now s = s + z.text()\n  for x in three():\n",
    ),
    (
        "unswitched loop",
        "    now i = i + 1\n  total\n",
        "    now i = i + 1\n  let j = 0\n  while j < times:\n    if u is A: now total = total.add(u.n, saturate)\n    now j = j + 1\n  total\n",
    ),
    (
        "block call",
        "  let s = listed(\"a\", 1, 2)\n",
        "  twice(): _ => pass\n  let s = listed(\"a\", 1, 2)\n",
    ),
];

/// What a cache said of each module, `hit <module>` or `miss <module>`,
/// in the log's order, from its lines that start `prefix`.
fn said_by(output: &Output, prefix: &str) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .filter(|rest| rest.starts_with("hit ") || rest.starts_with("miss "))
        .map(str::to_string)
        .collect()
}

/// A statement added in an
/// earlier module, alone or with one more copy that a pass appends past
/// the slots (a field default's, a spread's, a rest list, a block call's,
/// a fused loop's or an unswitched loop's), moves no id the later
/// module's keys hold: the link keeps the later module (its P writes ids
/// where they sit), the check keeps it (D(first) writes each node where it
/// sits, and each module's appended nodes take a section of their own),
/// and the lowering keeps it (G holds no module's appended nodes; each
/// module's L holds those it reaches), and the root's check keeps it (a
/// spread helper's expression ids follow its own module's). Each gives
/// the bytes a build without the caches gives, and each cache's `verify`
/// agrees. On main before part 3, the lowering kept no module for any of
/// these, the check missed the later module for the field default,
/// spread and rest list, and the link missed it for each (P held the
/// case default by its node id). Before part 3b, the check missed it for
/// each (the closure's type variable, `closure<N>`, named by an
/// expression count, and its captured locals, by their function's node
/// id), and so did the lowering (G held the closure's type key, the
/// instance's expression id, the bound's node and the waiting closure's).
#[test]
fn a_statement_in_an_earlier_module_keeps_the_later_one_in_each_cache() {
    let late = STATEMENT_EARLY.replace("pub fn run() -> str:", "pub fn later() -> str:");
    // The root spreads a call, which `expandSpreads` gives a helper whose
    // expression ids follow the root's own.
    let main = "import early\nimport late\n\nfn main[log, task]():\n  w = early.Point(...early.Point(x: 3), x: 4)\n  \
                log(early.run())\n  log(late.later())\n  log(w.y.text())\n  \
                h <= early.halved(3)\n  log(h.text())\n";
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    for (name, old, new) in STATEMENT_EDITS {
        let directory = scratch(&format!("statement-{}", name.replace(' ', "-")));
        std::fs::create_dir_all(directory.join("early")).unwrap();
        std::fs::create_dir_all(directory.join("late")).unwrap();
        std::fs::write(directory.join("early/early.lsc"), STATEMENT_EARLY).unwrap();
        std::fs::write(directory.join("late/late.lsc"), &late).unwrap();
        std::fs::write(directory.join("main.lsc"), main).unwrap();
        outcome(&directory, &args, &[]);
        edit(&directory, "early/early.lsc", old, new);
        let (kept, printed, said) = outcome(&directory, &args, &[]);
        let log = text(&said.stderr);
        assert_eq!(
            said_by(&said, "lsc build: link cache "),
            ["hit main.lsc", "miss early", "hit late"],
            "{name}, the link: {log}"
        );
        assert_eq!(
            said_by(&said, "lsc build: check "),
            ["hit main.lsc", "miss early", "hit late"],
            "{name}, the check: {log}"
        );
        assert_eq!(
            modules_said(&said),
            ["hit (root)", "miss early", "hit late"],
            "{name}, the lowering: {log}"
        );
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{name}: the caches gave other bytes");
        assert_eq!(printed, fresh_printed, "{name}: other warnings");
        let verify =
            [("LSC_LINK_CACHE", "verify"), ("LSC_CHECK_CACHE", "verify"), ("LSC_LOWER_CACHE", "verify")];
        let (verified, _, _) = outcome(&directory, &args, &verify);
        assert!(verified == fresh, "{name}: verify gave other bytes");
    }
}

/// util with a function whose f-string allocates, so its lowering
/// records an allocation site: a trace text that names its file and line
/// (lower_traces.lsc, `allocSite`, `locationOf`), which the bytes hold.
const UTIL_LABEL: &str = "pub fn label(n: int in 0..1000) -> str:\n  f'n=${n}'\n";

/// The program of `program`, with util's `label` (`UTIL_LABEL`) in a file
/// of util's own, `zlabel.lsc`, after util.lsc (modules.lsc,
/// `moduleFiles`, by name), and the root printing `util.label(5)`.
fn labelled_program(directory: &Path) {
    program(directory);
    std::fs::write(directory.join("util/zlabel.lsc"), UTIL_LABEL).unwrap();
    edit(directory, "main.lsc", "  log(util.twice(3))\n", "  log(util.twice(3))\n  log(util.label(5))\n");
}

/// The build after an edit, built again without the cache and under
/// `LSC_LOWER_CACHE=verify`: the same bytes and warnings, and verify finds
/// the kept runs the same; the verify build is under
/// `LSC_LOWER_KEY_MEMO=verify` too, so every key a memo gives is checked
/// against the key worked out whole (lower_key_memo.lsc). What the cached
/// build said.
fn same_as_fresh(directory: &Path, args: &[&str], name: &str) -> Output {
    let (kept, printed, said) = outcome(directory, args, &[]);
    let (fresh, fresh_printed, _) = outcome(directory, args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "{name}: the lowering cache gave other bytes");
    assert_eq!(printed, fresh_printed, "{name}: other warnings");
    let (verified, _, verify) =
        outcome(directory, args, &[("LSC_LOWER_CACHE", "verify"), ("LSC_LOWER_KEY_MEMO", "verify")]);
    assert!(verified == fresh, "{name}: verify gave other bytes");
    let err = text(&verify.stderr);
    assert!(memo_said(&verify).is_some_and(|(mode, _)| mode == "verify"), "{name}: {err}");
    assert!(err.lines().any(|line| line.ends_with(" kept runs match")), "{name}: {err}");
    // Under `verify` alone, the build says how often an accessor's
    // parameter took the joined program's line (units_cache.lsc,
    // `cachedLowerPlanned`; cases.lsc, `accessorFallbacks`).
    assert!(
        err.lines().any(|line| {
            line.strip_prefix("lsc build: lowering cache: accessorParam fell back for ")
                .and_then(|rest| rest.split_once(" of "))
                .is_some_and(|(fell, rest)| {
                    fell.parse::<u64>().is_ok()
                        && rest.split_once(" accessors").is_some_and(|(seen, _)| seen.parse::<u64>().is_ok())
                })
        }),
        "{name}: verify did not count accessorParam's fallbacks of the accessors it looked at: {err}"
    );
    assert!(
        !text(&said.stderr).contains("accessorParam fell back"),
        "{name}: a build outside verify counted accessorParam's fallbacks"
    );
    said
}

/// The fields of the struct `P` that `accessors_module` writes, and so its accessors' names.
const ACCESSOR_FIELDS: usize = 10;

/// How many accessors `accessors_module` writes: two over each field.
const ACCESSORS: usize = 2 * ACCESSOR_FIELDS;

/// A module of `ACCESSORS` accessors, each one `.f<k>` of a struct with
/// `ACCESSOR_FIELDS` fields, each beside a block call, so its check holds
/// regions and lowering writes each accessor's parameter
/// (lower_regions.lsc, `regionsProgramInSteps`).
fn accessors_module() -> String {
    let mut out = String::from("pub struct P:\n");
    for k in 0..ACCESSOR_FIELDS {
        out.push_str(&format!("  f{k}: int\n"));
    }
    out.push_str("\npub fn sums(ps: List<P>) -> int:\n  let total = 0\n");
    for k in 0..ACCESSORS {
        out.push_str(&format!(
            "  got{k} = ps.map(.f{})\n  got{k}.each(): x =>\n    now total = total.add(x, saturate)\n",
            k % ACCESSOR_FIELDS
        ));
    }
    out.push_str("  total\n");
    out
}

/// The root that calls `accessors_module`'s `sums`, after `above` comment
/// lines, which move the module's first line in the joined program.
fn accessors_root(above: usize) -> String {
    let mut out = String::from("import acc\n\n");
    for i in 0..above {
        out.push_str(&format!("// above {i}\n"));
    }
    let fields: Vec<String> = (0..ACCESSOR_FIELDS).map(|k| format!("f{k}: {k}")).collect();
    out.push_str(&format!(
        "fn main[log]():\n  ps = [acc.P({})]\n  log(acc.sums(ps).text())\n",
        fields.join(", ")
    ));
    out
}

/// The lowering cache's verify line (units_cache.lsc, `cachedLowerPlanned`):
/// how many accessors' parameters took the joined line, of how many.
fn accessor_counts(output: &Output) -> Option<(u64, u64)> {
    text(&output.stderr).lines().find_map(|line| {
        let rest = line.strip_prefix("lsc build: lowering cache: accessorParam fell back for ")?;
        let (fell, rest) = rest.split_once(" of ")?;
        let (seen, _) = rest.split_once(" accessors")?;
        Some((fell.parse().ok()?, seen.parse().ok()?))
    })
}

/// A two-module program with `ACCESSORS` accessors in its second module
/// gives the verify line a real denominator: each is looked at, and none
/// takes the joined line, with the module at either place in the joined
/// program (2100 lines above it, as a measure of cross-program reuse moves a module).
#[test]
fn verify_looks_at_each_accessor_of_a_second_module() {
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    for above in [0, 2100] {
        let directory = scratch(&format!("many-accessors-{above}"));
        std::fs::write(directory.join("main.lsc"), accessors_root(above)).unwrap();
        std::fs::create_dir_all(directory.join("acc")).unwrap();
        std::fs::write(directory.join("acc/acc.lsc"), accessors_module()).unwrap();
        let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
        let err = text(&verify.stderr);
        let (fell, seen) = accessor_counts(&verify)
            .unwrap_or_else(|| panic!("{above} lines above: verify gave no accessor line: {err}"));
        assert!(
            seen >= ACCESSORS as u64,
            "{above} lines above: verify looked at {seen} accessors, not the module's {ACCESSORS}: {err}"
        );
        assert_eq!(fell, 0, "{above} lines above: {fell} of {seen} accessors took the joined line: {err}");
        eprintln!("many accessors, {above} lines above: {fell} of {seen} accessors fell back");
    }
}

/// A one-file program, `accessors_module`'s struct and `sums` with a
/// `main` and no imports, builds through `compile` (compile.lsc), not
/// `buildLinked`: under `LSC_LOWER_CACHE=verify` it too looks at each of
/// its `ACCESSORS` accessors, so the lowering mode `compile` passes to
/// `accessorFallbacksUnder` is the build's; outside verify it logs no
/// accessor line.
#[test]
fn verify_looks_at_each_accessor_of_a_one_file_program() {
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let directory = scratch("one-file-accessors");
    let fields: Vec<String> = (0..ACCESSOR_FIELDS).map(|k| format!("f{k}: {k}")).collect();
    let file = format!(
        "{}\nfn main[log]():\n  ps = [P({})]\n  log(sums(ps).text())\n",
        accessors_module().replace("pub ", ""),
        fields.join(", ")
    );
    std::fs::write(directory.join("main.lsc"), file).unwrap();
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let (fell, seen) =
        accessor_counts(&verify).unwrap_or_else(|| panic!("one file: verify gave no accessor line: {err}"));
    assert!(
        seen >= ACCESSORS as u64,
        "one file: verify looked at {seen} accessors, not the file's {ACCESSORS}: {err}"
    );
    assert_eq!(fell, 0, "one file: {fell} of {seen} accessors took the joined line: {err}");
    let (_, _, on) = outcome(&directory, &args, &[]);
    assert!(
        !text(&on.stderr).contains("accessorParam fell back"),
        "one file: a build outside verify counted accessorParam's fallbacks: {}",
        text(&on.stderr)
    );
    eprintln!("one file: {fell} of {seen} accessors fell back");
}

/// Cross-program reuse: 10 lines added above
/// shapes' code and 2100 after it take util's lines 2048 further on.
/// util's runs, whose keys hold each line from its file's start, are kept
/// (on main before cross-program reuse, util missed), with `label`'s allocation site,
/// whose trace text names its file and line. Then `label`'s file renamed,
/// `zlabel.lsc` to `zlabel2.lsc`, which sorts in the same place: util's
/// functions, nodes and lines stay as they were and only the file's path
/// differs, which the key holds, so the bytes name the new file (with the
/// path left out of `digPlace`, util is kept with `zlabel.lsc` in its
/// trace text, and the bytes differ from an uncached build's). Each build
/// gives the
/// bytes and warnings a build without the cache gives, and `verify` finds
/// the kept runs the same. Not yet across two programs: G's exports,
/// `waiting`, signatures and the nodes after the modules differ between
/// programs (the sub-digests), so no run's key matches there.
#[test]
fn lines_above_an_earlier_module_keep_the_later_modules_runs() {
    let directory = scratch("moved-lines");
    labelled_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    outcome(&directory, &args, &[]);
    let above: String = (0..10).map(|i| format!("// above {i}\n")).collect();
    edit(&directory, "shapes/shapes.lsc", "pub fn applied", &format!("{above}pub fn applied"));
    edit(&directory, "shapes/shapes.lsc", "  f'${p.x},${p.y}'\n", PAST_LINES.as_str());
    let said = same_as_fresh(&directory, &args, "past a slot");
    let log = text(&said.stderr);
    assert!(modules_said(&said).contains(&"hit util".to_string()), "util's runs: {log}");
    let (runs, of) = runs_kept(&said);
    assert!(runs > 0 && runs < of, "{runs} of {of} runs kept: {log}");
    // `label`'s file under another name, in the same place among util's.
    std::fs::rename(directory.join("util/zlabel.lsc"), directory.join("util/zlabel2.lsc")).unwrap();
    let said = same_as_fresh(&directory, &args, "another file");
    let (runs, of) = runs_kept(&said);
    assert!(runs > 0, "{runs} of {of} runs kept: {}", text(&said.stderr));
}

/// The cache's G line names each stretch of G's first part once, in the
/// order `globalDigest` writes them (lower_cache.lsc, `GMark`), and the
/// last, the slots' end and node count, is never empty. With node ids as
/// they are, an edit that adds nodes moves `ends`, and not `sigs`, which
/// held the count before `ends` was in its place.
#[test]
fn the_g_line_names_each_stretch_of_the_first_part() {
    let directory = scratch("g-line");
    program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let stretches = |output: &Output| -> Vec<(String, String)> {
        let err = text(&output.stderr);
        let line = err
            .lines()
            .find_map(|line| line.strip_prefix("lsc build: lowering cache G: flags and start "))
            .unwrap_or_else(|| panic!("no G line: {err}"));
        let inner = &line[line.find(" (").unwrap() + 2..line.find("), per type").unwrap()];
        inner
            .split(", ")
            .map(|part| {
                let (name, digest) = part.rsplit_once(' ').unwrap();
                (name.to_string(), digest.to_string())
            })
            .collect()
    };
    let (_, _, first) = outcome(&directory, &args, &[]);
    let was = stretches(&first);
    let names: Vec<&str> = was.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "target",
            "budgets",
            "switches",
            "heap",
            "tests",
            "helpers and types",
            "frees",
            "carried",
            "runtime unit",
            "prod",
            "fix",
            "splits memory",
            "env values",
            "grants",
            "exports",
            "labels",
            "data",
            "tls",
            "named",
            "threads",
            "made",
            "traces",
            "kinds",
            "waiting",
            "main waits",
            "closures wait",
            "waiting names",
            "generators",
            "builtins",
            "callees",
            "sigs",
            "ends",
        ]
    );
    // sha256 of no bytes: `ends` always holds a count.
    let ends = &was.last().unwrap().1;
    assert_ne!(ends, "e3b0c442", "{was:?}");
    // With node ids as they are (`LSC_LOWER_RELOCATE=off`), `ends` holds
    // the slots' end and the program's node count, which shapes' slot
    // taken past 2048 nodes moves ("past 2048 nodes" in `edits()`).
    let strict = [("LSC_LOWER_RELOCATE", "off")];
    let (_, _, before) = outcome(&directory, &args, &strict);
    let was = stretches(&before);
    edit(&directory, "shapes/shapes.lsc", "  f'${p.x},${p.y}'\n", PAST_NODES.as_str());
    let (_, _, second) = outcome(&directory, &args, &strict);
    let now = stretches(&second);
    let moved: Vec<&str> =
        was.iter().zip(&now).filter(|(a, b)| a.1 != b.1).map(|(a, _)| a.0.as_str()).collect();
    assert!(moved.contains(&"ends"), "{moved:?}: {was:?} then {now:?}");
    assert!(!moved.contains(&"sigs"), "{moved:?}: {was:?} then {now:?}");
}

/// A first module whose functions hold closures, an unannotated one and a
/// block call's, each in a function of its own, and a later module that
/// calls them and holds closures of its own.
const CLOSURES_EARLY: &str = "pub fn labels(xs: List<str>) -> List<str>:
  xs.map(s => \"PR: \" + s)

pub fn walk(xs: List<int>) -> int:
  xs.each(): _ => pass
  xs.length()

pub fn spare() -> int:
  1
";

const CLOSURES_LATE: &str = "import early

pub fn later() -> str:
  n = early.labels([\"a\"]).length()
  m = early.walk([1, 2])
  shown = [n, m].map(v => v.text())
  f'later ${shown.length()} ${n} ${m}'
";

const CLOSURES_MAIN: &str = "import early
import late

fn main[log]():
  log(early.spare())
  log(late.later())
";

/// The edits: each a statement above a closure in its own function in the
/// earlier module, from the program as it was.
const CLOSURE_EDITS: [(&str, &str, &str); 3] = [
    (
        "a local bound above an unannotated closure that captures it",
        "  xs.map(s => \"PR: \" + s)\n",
        "  prefix = \"PR\"\n  xs.map(s => prefix + \": \" + s)\n",
    ),
    (
        "a statement above an unannotated closure",
        "  xs.map(s => \"PR: \" + s)\n",
        "  if xs.length() > 9: pass\n  xs.map(s => \"PR: \" + s)\n",
    ),
    (
        "a statement above a block call",
        "  xs.each(): _ => pass\n",
        "  if xs.length() > 9: pass\n  xs.each(): _ => pass\n",
    ),
];

/// A statement above a
/// closure in its own function moves the literal's place, its body's, and,
/// where it binds a local the closure captures, its frame. G held each
/// closure type's literal where it sat and its frame, and each waiting
/// literal, so every module's lowering missed. G now holds a closure
/// type's literal by its module, and each run whose nodes reach the type
/// holds the rest (`digReachedClosures`), so the later module's lowering
/// is kept. Each build gives the bytes a build without the caches gives,
/// and `LSC_LOWER_CACHE=verify` agrees. (The check's half is in tests/compiler_lsc_check_cache.rs.)
#[test]
fn a_statement_above_a_closure_keeps_the_later_lowering() {
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    for (name, old, new) in CLOSURE_EDITS {
        let directory = scratch(&format!("closure-{}", name.replace(' ', "-")));
        std::fs::create_dir_all(directory.join("early")).unwrap();
        std::fs::create_dir_all(directory.join("late")).unwrap();
        std::fs::write(directory.join("early/early.lsc"), CLOSURES_EARLY).unwrap();
        std::fs::write(directory.join("late/late.lsc"), CLOSURES_LATE).unwrap();
        std::fs::write(directory.join("main.lsc"), CLOSURES_MAIN).unwrap();
        outcome(&directory, &args, &[]);
        edit(&directory, "early/early.lsc", old, new);
        let (kept, printed, said) = outcome(&directory, &args, &[]);
        let log = text(&said.stderr);
        assert_eq!(
            modules_said(&said),
            ["hit (root)", "miss early", "hit late"],
            "{name}, the lowering: {log}"
        );
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{name}: the caches gave other bytes");
        assert_eq!(printed, fresh_printed, "{name}: other warnings");
        let (verified, _, _) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
        assert!(verified == fresh, "{name}: verify gave other bytes");
    }
}

/// A later module whose kept lowering holds what an added function in an
/// earlier module moves: calls across
/// modules, a closure that calls one, its own functions' `Enter`s, a
/// service's method, a generator and a computed constant, whose made
/// functions hold the index of the function they are made for
/// (lower_jobs.lsc, `madeOfFunction`).
const RELOCATED_LATE: &str = "import early

const table: List<int> = squares()

fn squares() -> List<int>:
  [early.base(), 4, 9]

service Counter:
  let n: int = 0

  fn bump(by: int) -> int:
    now n = n.add(by, saturate)
    n

fn evens() -> Seq<int>:
  yield early.base()
  yield 4

fn doubled(x: int in 0..1000) -> int:
  x.add(x, saturate)

pub fn run() -> str:
  c = Counter()
  got <= c.bump(early.base())
  let s = got.text()
  for x in evens():
    now s = s + \" \" + x.text()
  f = y => doubled(y)
  s + \" \" + f(3).text() + \" \" + table.length().text()
";

/// A function added at the top of `early` moves the index of every
/// function of `late` and the root. Both keep their lowering, placed where
/// the build has their callees; the build gives the bytes a build without
/// the caches gives and the program prints what it did, and under
/// `LSC_LOWER_CACHE=verify`, after another such add, the kept runs match
/// lowering them again.
#[test]
fn a_function_added_in_an_earlier_module_keeps_the_later_ones_lowering() {
    let directory = scratch("relocated");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), "pub fn base() -> int:\n  2\n").unwrap();
    std::fs::write(directory.join("late/late.lsc"), RELOCATED_LATE).unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  said <= late.run()\n  log(said)\n",
    )
    .unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    outcome(&directory, &args, &[]);
    let ran = |dir: &Path| text(&Command::new(dir.join("out")).current_dir(dir).checked_output().stdout);
    let printed = ran(&directory);
    assert_eq!(printed, "2 2 4 6 3\n");
    edit(&directory, "early/early.lsc", "pub fn base", "pub fn spare() -> int:\n  1\n\npub fn base");
    let (kept, _, said) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&said), ["hit (root)", "miss early", "hit late"], "{}", text(&said.stderr));
    assert!(!text(&said.stderr).contains("lowering cache refused"), "{}", text(&said.stderr));
    assert_eq!(ran(&directory), printed);
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the relocated lowering gave other bytes");
    edit(&directory, "early/early.lsc", "pub fn spare()", "pub fn spare() -> int:\n  1\n\npub fn more()");
    let (verified, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(matched.is_some_and(|n| n >= 2), "the root's and late's kept runs were not compared: {err}");
    let (fresh_more, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(verified == fresh_more, "verify gave other bytes");
}

const GEN: &str = "pub fn label() -> str:
  \"gen\"

pub fn firstOf<T>(xs: List<T>) -> T | null:
  xs.get(0)

pub fn countOf<T>(xs: List<T>) -> int:
  xs.length()
";

const GEN_USER: &str = "pub fn names() -> List<str>:
  [\"ann\", \"bo\"]

pub fn ints() -> List<int>:
  [4, 5]

pub fn total() -> int:
  ints().length().add(ints().get(1) ?: 0, saturate)
";

const GEN_MAIN: &str = "import gen
import user

fn main[log]():
  log(gen.label())
  log(gen.firstOf(user.names()) ?: \"none\")
  log(gen.countOf(user.names()))
  log(user.ints().get(0) ?: 0)
  log(user.total())
";

/// The instances' nodes are in a section of their own, which the lowering
/// cache's G leaves out (lower_cache.lsc, `noModuleRanges`): an edit to a generic's body, and a new
/// instance of types the program already has, miss only the edited
/// module and keep the others, each build giving the bytes and output of
/// a build with no cache, and `LSC_LOWER_CACHE=verify` matching the kept
/// runs. With `LSC_LOWER_INSTANCES_IN_G=on`, the kill switch, G holds the
/// instances again, so the generic's edit misses every module.
#[test]
fn an_edit_to_a_generic_keeps_the_other_modules_lowering() {
    let directory = scratch("generic");
    std::fs::create_dir_all(directory.join("gen")).unwrap();
    std::fs::create_dir_all(directory.join("user")).unwrap();
    std::fs::write(directory.join("gen/gen.lsc"), GEN).unwrap();
    std::fs::write(directory.join("user/user.lsc"), GEN_USER).unwrap();
    std::fs::write(directory.join("main.lsc"), GEN_MAIN).unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let ran = |dir: &Path| text(&Command::new(dir.join("out")).current_dir(dir).checked_output().stdout);
    let (_, _, cold) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&cold), ["miss (root)", "miss gen", "miss user"]);
    assert_eq!(ran(&directory), "gen\nann\n2\n4\n7\n");
    let same = |what: &str, vars: &[(&str, &str)]| {
        let (bytes, printed, said) = outcome(&directory, &args, vars);
        let output = ran(&directory);
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{what}: a warm build gave other bytes");
        assert_eq!(printed, fresh_printed, "{what}");
        assert_eq!(ran(&directory), output, "{what}");
        said
    };
    // A generic's body: no module misses, as its lowering is in the instances' run,
    // which does (a run's key holds what its functions reach, not its module's slot).
    edit(&directory, "gen/gen.lsc", "  xs.get(0)\n", "  if xs.length() > 9: return xs.get(1)\n  xs.get(0)\n");
    let body = same("a generic's body", &[]);
    assert_eq!(modules_said(&body), ["hit (root)", "hit gen", "hit user"], "{}", text(&body.stderr));
    // The instances' run's miss line names its first function without its
    // module, with its type arguments whole (`shortRunName`).
    let missed = runs_missed(&body);
    assert!(
        missed.iter().all(|run| run.starts_with("(instances) ")
            && run.contains('<')
            && !run["(instances) ".len()..].split('<').next().unwrap().contains("::")),
        "{missed:?}"
    );
    assert!(!missed.is_empty(), "{}", text(&body.stderr));
    // A new instance, of a list and a result the program already has: only
    // the module that calls it misses.
    edit(
        &directory,
        "main.lsc",
        "  log(user.total())\n",
        "  log(user.total())\n  log(gen.firstOf(user.ints()) ?: 0)\n",
    );
    let added = same("a new instance", &[]);
    assert_eq!(modules_said(&added), ["miss (root)", "hit gen", "hit user"], "{}", text(&added.stderr));
    assert_eq!(ran(&directory), "gen\nann\n2\n4\n7\n4\n");
    // Under `verify`, after another edit to the generic, the kept runs
    // match lowering them again.
    edit(&directory, "gen/gen.lsc", "xs.length() > 9", "xs.length() > 8");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(matched.is_some_and(|n| n >= 2), "the root's and user's kept runs were not compared: {err}");
    // The kill switch: G holds the instances, so the generic's edit misses
    // every module (its first build keys every run anew).
    let held = [("LSC_LOWER_INSTANCES_IN_G", "on")];
    outcome(&directory, &args, &held);
    edit(&directory, "gen/gen.lsc", "xs.length() > 8", "xs.length() > 7");
    let switched = same("a generic's body under the kill switch", &held);
    assert_eq!(
        modules_said(&switched),
        ["miss (root)", "miss gen", "miss user"],
        "{}",
        text(&switched.stderr)
    );
}

const TYPES_EARLY: &str = "pub fn base() -> int:
  2

pub struct Box:
  value: int
";

const TYPES_LATE: &str = "import early

pub struct Pair:
  left: str
  right: List<int>

pub fn run() -> str:
  p = Pair(left: \"a\", right: [early.base(), 3])
  kept = p.right.map(x => x.add(1, saturate))
  same = p == Pair(left: \"a\", right: [2, 3])
  distinct = p.right.unique()
  f'${p.left} ${kept.length()} ${same} ${distinct.length()}'
";

/// Types by what they are (lower_types_key.lsc): an edit that interns new
/// types in an earlier module, which moves the id of every type interned
/// after them, keeps the later module's lowering, its made functions
/// placed where this build has the same types; the bytes and output are a
/// build's without the cache, and `LSC_LOWER_CACHE=verify` matches the
/// kept run. A struct a run reaches that gains a field misses that run.
/// With `LSC_LOWER_TYPES=ids`, the kill switch, the first edit misses
/// every module.
#[test]
fn a_type_interned_in_an_earlier_module_keeps_the_later_ones_lowering() {
    let directory = scratch("types");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), TYPES_EARLY).unwrap();
    std::fs::write(directory.join("late/late.lsc"), TYPES_LATE).unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  said = late.run()\n  log(said)\n",
    )
    .unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let ran = |dir: &Path| text(&Command::new(dir.join("out")).current_dir(dir).checked_output().stdout);
    let (_, _, cold) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&cold), ["miss (root)", "miss early", "miss late"]);
    let printed = ran(&directory);
    assert_eq!(printed, "a 2 true 2\n");
    let same = |what: &str, vars: &[(&str, &str)]| {
        let (bytes, printed, said) = outcome(&directory, &args, vars);
        let output = ran(&directory);
        let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{what}: a warm build gave other bytes");
        assert_eq!(printed, fresh_printed, "{what}");
        assert_eq!(ran(&directory), output, "{what}");
        said
    };
    // New types in early: a literal range and a list of a struct.
    edit(
        &directory,
        "early/early.lsc",
        "pub fn base() -> int:\n  2\n",
        "pub fn base() -> int:\n  boxes: List<Box> = [Box(value: 9 + 1)]\n  boxes.length().add(1, saturate)\n",
    );
    let interned = same("types interned in early", &[]);
    assert_eq!(
        modules_said(&interned),
        ["hit (root)", "miss early", "hit late"],
        "{}",
        text(&interned.stderr)
    );
    assert!(!text(&interned.stderr).contains("lowering cache refused"), "{}", text(&interned.stderr));
    assert_eq!(ran(&directory), printed);
    // Under verify, after another such edit, the kept runs match.
    edit(&directory, "early/early.lsc", "9 + 1", "9 + 2");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(matched.is_some_and(|n| n >= 2), "the root's and late's kept runs were not compared: {err}");
    // A struct late reaches gains a field: late misses.
    edit(&directory, "late/late.lsc", "  right: List<int>\n", "  right: List<int>\n  extra: int = 0\n");
    let shaped = same("a field added to a struct late reaches", &[]);
    assert!(modules_said(&shaped).contains(&"miss late".to_string()), "{}", text(&shaped.stderr));
    // The kill switch: types by id, so a new type in early (`List<List<Box>>`)
    // misses every module.
    let ids = [("LSC_LOWER_TYPES", "ids")];
    outcome(&directory, &args, &ids);
    edit(
        &directory,
        "early/early.lsc",
        "  boxes.length().add(1, saturate)\n",
        "  nested: List<List<Box>> = [boxes]\n  nested.length().add(1, saturate)\n",
    );
    let switched = same("types interned under the kill switch", &ids);
    assert_eq!(
        modules_said(&switched),
        ["miss (root)", "miss early", "miss late"],
        "{}",
        text(&switched.stderr)
    );
}

/// A struct's field that changes type: G no longer holds the declarations, and each run holds the
/// declaration of each type it reaches, so the edit misses the struct's
/// module and the module that reads a field off a value of it, though that
/// module never writes the struct's name, and keeps the others; the bytes
/// are a build's without the cache, and verify matches.
#[test]
fn a_struct_field_retyped_misses_only_the_modules_that_reach_it() {
    let directory = scratch("struct-field");
    for dir in ["rules", "reader", "other"] {
        std::fs::create_dir_all(directory.join(dir)).unwrap();
    }
    std::fs::write(
        directory.join("rules/rules.lsc"),
        "pub struct Rule:\n  rank: int = 1\n  weight: int\n\npub fn pick() -> Rule:\n  Rule(weight: 3)\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("reader/reader.lsc"),
        "import rules\n\npub fn weightOf() -> int:\n  rules.pick().weight\n",
    )
    .unwrap();
    std::fs::write(directory.join("other/other.lsc"), "pub fn five() -> int:\n  5\n").unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import reader\nimport other\n\nfn main[log]():\n  log(reader.weightOf().add(other.five(), saturate))\n",
    )
    .unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let ran = |dir: &Path| text(&Command::new(dir.join("out")).current_dir(dir).checked_output().stdout);
    outcome(&directory, &args, &[]);
    assert_eq!(ran(&directory), "8\n");
    // A field's type changes, so its struct's shape does, with no node
    // added: a node more could outgrow a small module's slot, which moves
    // every module after it.
    edit(&directory, "rules/rules.lsc", "  rank: int = 1\n", "  rank: bool = true\n");
    let (bytes, printed, said) = outcome(&directory, &args, &[]);
    assert_eq!(
        modules_said(&said),
        ["hit (root)", "miss reader", "hit other", "miss rules"],
        "{}",
        text(&said.stderr)
    );
    assert_eq!(ran(&directory), "8\n");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "a struct's field retyped: a warm build gave other bytes");
    assert_eq!(printed, fresh_printed);
    edit(&directory, "rules/rules.lsc", "  rank: bool = true\n", "  rank: int = 2\n");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(matched.is_some_and(|n| n >= 1), "verify compared no kept run: {err}");
}

/// The instances' and codecs' own runs (lower_instance_runs.lsc): an edit to a module that makes
/// no instance keeps the instances' lowering, placed where this build's
/// walk has their nodes; the bytes are a build's without the cache, verify
/// matches, and `LSC_LOWER_INSTANCE_RUNS=off` lowers them afresh.
#[test]
fn an_edit_elsewhere_keeps_the_instances_lowering() {
    let directory = scratch("instance-runs");
    std::fs::create_dir_all(directory.join("gen")).unwrap();
    std::fs::create_dir_all(directory.join("user")).unwrap();
    std::fs::write(directory.join("gen/gen.lsc"), GEN).unwrap();
    std::fs::write(directory.join("user/user.lsc"), GEN_USER).unwrap();
    std::fs::write(directory.join("main.lsc"), GEN_MAIN).unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let (_, _, cold) = outcome(&directory, &args, &[]);
    assert_eq!(instances_said(&cold).as_deref(), Some("miss (instances)"), "{}", text(&cold.stderr));
    edit(&directory, "user/user.lsc", "[4, 5]", "[4, 5, 6]");
    let (bytes, printed, warm) = outcome(&directory, &args, &[]);
    assert_eq!(instances_said(&warm).as_deref(), Some("hit (instances)"), "{}", text(&warm.stderr));
    assert!(!text(&warm.stderr).contains("lowering cache refused"), "{}", text(&warm.stderr));
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "a kept instance run gave other bytes");
    assert_eq!(printed, fresh_printed);
    edit(&directory, "user/user.lsc", "[4, 5, 6]", "[4, 5, 6, 7]");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(matched.is_some_and(|n| n >= 2), "verify compared too few runs: {err}");
    let off = [("LSC_LOWER_INSTANCE_RUNS", "off")];
    let (_, _, switched) = outcome(&directory, &args, &off);
    assert_eq!(instances_said(&switched), None, "{}", text(&switched.stderr));
}

/// The generic whose instance comes first, in a module of its own, so an
/// edit to it moves no node of the other generics' declarations. The
/// instances' section holds the instances last made first, so its one use
/// is the program's last.
const FIRST_GEN: &str = "pub fn g0<T>(xs: List<T>) -> int:
  let n = 0
  for x in xs:
    now n = n.add(1, saturate)
  n
";

/// Fifteen more generics (one instance each, for `int`), and one with a
/// closure in its body instantiated for four types after them: with
/// `FIRST_GEN`'s, more than one instances' run.
fn many_gen() -> String {
    let mut out = String::new();
    for i in 1..16 {
        out += &format!(
            "pub fn g{i}<T>(xs: List<T>) -> int:\n  let n = {i}\n  for x in xs:\n    now n = n.add(1, saturate)\n  n\n\n"
        );
    }
    out += "pub fn countAll<T>(xs: List<T>) -> int:\n  xs.map(x => 1).length()\n";
    out
}

fn many_user() -> String {
    let mut out = String::from("import gen\n\npub fn firsts() -> int:\n  let n = 0\n");
    for i in 1..16 {
        out += &format!("  now n = n.add(gen.g{i}([{i}]), saturate)\n");
    }
    out + "  n\n"
}

fn many_main() -> String {
    let mut out =
        String::from("import first\nimport gen\nimport user\n\nfn main[log]():\n  log(user.firsts())\n");
    for value in ["1", "\"a\"", "true", "1.5"] {
        out += &format!("  log(gen.countAll([{value}]))\n");
    }
    out + "  log(first.g0([0]))\n"
}

/// Kept instances whose node ids move: an edit that grows the first generic's body (in a
/// module of its own: an edit moves the later declarations of its own
/// module, which a copy points back to, and so misses their runs) moves
/// every later instance's copy, so a later instances' run is kept only by
/// placing its nodes, its closures' made functions among them, where
/// this build's walk has them (`placedNodes`). The edited generic's runs
/// miss and a later one hits; the bytes and output are a build's with no
/// cache, and verify matches the kept runs.
#[test]
fn a_kept_instance_run_is_placed_where_its_nodes_moved() {
    let directory = scratch("instance-moved");
    std::fs::create_dir_all(directory.join("gen")).unwrap();
    std::fs::create_dir_all(directory.join("user")).unwrap();
    std::fs::create_dir_all(directory.join("first")).unwrap();
    std::fs::write(directory.join("first/first.lsc"), FIRST_GEN).unwrap();
    std::fs::write(directory.join("gen/gen.lsc"), many_gen()).unwrap();
    std::fs::write(directory.join("user/user.lsc"), many_user()).unwrap();
    std::fs::write(directory.join("main.lsc"), many_main()).unwrap();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let (_, _, cold) = outcome(&directory, &args, &[]);
    let (_, cold_runs) = runs_kept(&cold);
    assert!(cold_runs >= 4, "too few runs (two instances' runs wanted): {}", text(&cold.stderr));
    edit(
        &directory,
        "first/first.lsc",
        "  let n = 0\n",
        "  let n = 0\n  now n = n.add(xs.length(), saturate)\n",
    );
    let (bytes, printed, warm) = outcome(&directory, &args, &[]);
    let err = text(&warm.stderr);
    // The modules hit, and of the instances' runs only the edited one
    // misses: the one after it was kept with its nodes placed.
    assert_eq!(modules_said(&warm), ["hit (root)", "hit user"], "{err}");
    assert_eq!(instances_said(&warm).as_deref(), Some("miss (instances)"), "{err}");
    assert_eq!(runs_kept(&warm), (cold_runs - 1, cold_runs), "{err}");
    assert!(!err.contains("lowering cache refused"), "{err}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "a placed instance run gave other bytes");
    assert_eq!(printed, fresh_printed);
    edit(&directory, "first/first.lsc", "  let n = 0\n", "  let n = 0\n  now n = n.add(2, saturate)\n");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    // Every run but the edited instances' one, the moved one among them.
    assert_eq!(matched, Some(cold_runs - 1), "verify compared other runs: {err}");
}

/// The tree `a_module_grown_past_its_slot_keeps_the_others_lowering` and
/// its kill switch's test build: `grow`, small, then `later`, with a
/// closure and a service (whose fields' nodes its run's head names), then
/// the root.
fn slot_grown_tree(name: &str) -> PathBuf {
    let directory = scratch(name);
    for module in ["grow", "later"] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
    }
    std::fs::write(directory.join("grow/grow.lsc"), "pub fn small() -> int:\n  let n = 1\n  n\n").unwrap();
    std::fs::write(
        directory.join("later/later.lsc"),
        "pub fn doubled(xs: List<int>) -> List<int>:\n  xs.map(x => x.add(x, saturate))\n\nservice Counter:\n  let n: int = 0\n\n  fn bump(by: int) -> int:\n    now n = n.add(by, saturate)\n    n\n\npub fn label() -> str:\n  c = Counter()\n  got <= c.bump(2)\n  \"later \" + got.text()\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import grow\nimport later\n\nfn main[log]():\n  log(grow.small())\n  log(later.doubled([1, 2]).length())\n  label <= later.label()\n  log(label)\n",
    )
    .unwrap();
    directory
}

/// 600 statements in `grow`, past its slot's spare room.
fn slot_growth() -> String {
    let mut big = String::from("  let n = 1\n");
    for i in 0..600 {
        big += &format!("  now n = n.add({i}, saturate).sub(1, saturate)\n");
    }
    big
}

/// A module that grows past its slot's spare room moves every later
/// slot and the passes' sections (G's node count): the other modules' runs keep their lowering, their node ids
/// placed where this build has their slots (`placedSlot`), a closure's made
/// function among them; the bytes and output are a build's with no cache,
/// and verify compares every kept run. The kill switch is
/// `relocate_off_keys_node_ids_as_they_are`'s.
#[test]
fn a_module_grown_past_its_slot_keeps_the_others_lowering() {
    let directory = slot_grown_tree("slot-grown");
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let (_, _, cold) = outcome(&directory, &args, &[]);
    assert_eq!(modules_said(&cold), ["miss (root)", "miss grow", "miss later"], "{}", text(&cold.stderr));
    edit(&directory, "grow/grow.lsc", "  let n = 1\n", &slot_growth());
    let (bytes, printed, warm) = outcome(&directory, &args, &[]);
    let err = text(&warm.stderr);
    let said = modules_said(&warm);
    assert!(said.contains(&"miss grow".to_string()), "{err}");
    assert!(said.contains(&"hit later".to_string()), "the later module missed: {err}");
    assert!(!err.contains("lowering cache refused"), "{err}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "a kept run placed by its slot gave other bytes");
    assert_eq!(printed, fresh_printed);
    edit(&directory, "grow/grow.lsc", "  let n = 1\n", "  let n = 2\n");
    let (_, _, verify) = outcome(&directory, &args, &[("LSC_LOWER_CACHE", "verify")]);
    let err = text(&verify.stderr);
    let (kept, _) = runs_kept(&verify);
    let matched = err
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: lowering cache verify: "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    assert!(kept >= 1 && matched == Some(kept), "verify compared other runs: {err}");
}

/// The kill switch, `LSC_LOWER_RELOCATE=off`: keys write node ids as they
/// are and keep no slot, so growing `grow` past its slot misses `later`
/// too, and the bytes are a build's with no cache.
#[test]
fn relocate_off_keys_node_ids_as_they_are() {
    let directory = slot_grown_tree("slot-grown-off");
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let off = [("LSC_LOWER_RELOCATE", "off")];
    let (_, _, cold) = outcome(&directory, &args, &off);
    assert_eq!(modules_said(&cold), ["miss (root)", "miss grow", "miss later"], "{}", text(&cold.stderr));
    edit(&directory, "grow/grow.lsc", "  let n = 1\n", &slot_growth());
    let (bytes, printed, grown) = outcome(&directory, &args, &off);
    let err = text(&grown.stderr);
    assert!(
        modules_said(&grown).contains(&"miss later".to_string()),
        "later kept its run with the switch off: {err}"
    );
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(bytes == fresh, "the switch off gave other bytes");
    assert_eq!(printed, fresh_printed);
}

/// Module `m` of two files for the file-keyed runs (decision note "key
/// each lowering run by what its functions reach", Nov 27): b.lsc calls
/// a.lsc's functions, one with a default, builds a.lsc's struct and holds a
/// string literal.
const FK_A: &str = "pub struct Point:
  x: int
  y: int

pub fn base() -> int:
  40

pub fn helper(x: int, y: int = 2) -> int:
  x.add(y, saturate)
";

const FK_B: &str = "pub fn useB() -> int:
  base().add(helper(1), saturate)

pub fn textB() -> str:
  \"b text\"

pub fn pointB() -> int:
  Point(x: 1, y: 2).x
";

const FK_MAIN: &str = "import m

fn main[log]():
  log(f'${m.useB()} ${m.textB()} ${m.pointB()}')
";

fn file_keyed_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), FK_MAIN).unwrap();
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(directory.join("m/a.lsc"), FK_A).unwrap();
    std::fs::write(directory.join("m/b.lsc"), FK_B).unwrap();
}

/// The metamorphic guard of the file-keyed lowering runs: a run's key holds
/// what its functions reach, not its module's whole slot, so each edit to
/// a.lsc below is built, built again without the cache, and built under
/// `LSC_LOWER_CACHE=verify` (`same_as_fresh`): every run whose key the edit
/// left as it was must lower to the same `JobDone` fresh. The build logs
/// each run that missed with its module and first function (`lowering cache
/// run miss m base`), and each edit names the runs it misses, exactly:
/// m's runs are `m base`, which starts a.lsc's, and `m useB`, which starts
/// b.lsc's, with the root's `(root) main`.
///
/// An edit inside a.lsc's own functions (a literal, a statement, a small
/// function, a string or a list literal) misses a.lsc's run alone. The
/// default `y: int = 2` that b.lsc's `helper(1)` leaves out misses b.lsc's
/// run alone, not a.lsc's: the link copies the default literal into b's call
/// (`leftOutArg`, `copyLiteralAt`), and the reach walk follows that copy
/// into b's key, while a.lsc's functions read no default of their own, so
/// a.lsc's run is kept and verify finds it equal to a fresh lowering. A
/// field added to the struct b builds misses every run, as it did under the
/// slot key. Under `LSC_LOWER_KEY=slot`, the kill switch, m is one run, so
/// an edit to a.lsc misses it, b.lsc's functions with it, and the build
/// skips the executable's lookup and stores none.
#[test]
fn an_edit_to_one_file_keeps_its_modules_other_files_runs() {
    let directory = scratch("file-keyed");
    file_keyed_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    // Under the kill switch m is one run, as before; keyed by file it is
    // two, one a file.
    let slot = [("LSC_LOWER_KEY", "slot")];
    let (_, _, slot_cold) = outcome(&directory, &args, &slot);
    let (_, slot_total) = runs_kept(&slot_cold);
    let slot_err = text(&slot_cold.stderr);
    assert!(
        slot_err.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_LOWER_KEY=slot"),
        "{slot_err}"
    );
    assert!(slot_err.lines().any(|line| line == "lsc build: not stored: LSC_LOWER_KEY=slot"), "{slot_err}");
    assert_eq!(runs_missed(&slot_cold), ["(root) main", "m base"], "{slot_err}");
    let (_, _, cold) = outcome(&directory, &args, &[]);
    let (_, total) = runs_kept(&cold);
    assert_eq!(total, slot_total + 1, "m's runs not cut at its files: {}", text(&cold.stderr));
    assert_eq!(runs_missed(&cold), ["(root) main", "m base", "m useB"], "{}", text(&cold.stderr));
    // Each edit to a.lsc, the runs it misses, and what it shows.
    let a_alone: &[&str] = &["m base"];
    let edits: [(&str, &str, &[&str], &str); 7] = [
        ("  40\n", "  41\n", a_alone, "a literal"),
        (
            "pub fn base() -> int:\n  41\n",
            "pub fn base() -> int:\n  let z = 2\n  41.add(z, saturate)\n",
            a_alone,
            "a statement",
        ),
        ("pub fn helper(", "pub fn tiny() -> int:\n  1\n\npub fn helper(", a_alone, "a small function"),
        ("y: int = 2", "y: int = 3", &["m useB"], "the default b's call copies"),
        (
            "  y: int\n\n",
            "  y: int\n  z: int = 0\n\n",
            &["(root) main", "m base", "m useB"],
            "a field of the struct b builds",
        ),
        (
            "  x.add(y, saturate)\n",
            "  x.add(y, saturate).add(\"ab\".length(), saturate)\n",
            a_alone,
            "a string literal b's run doesn't reach",
        ),
        ("  1\n\npub fn helper", "  [1, 2].length()\n\npub fn helper", a_alone, "a list literal"),
    ];
    for (old, new, missed, what) in edits {
        edit(&directory, "m/a.lsc", old, new);
        let said = same_as_fresh(&directory, &args, what);
        assert_eq!(runs_missed(&said), missed, "{what}: {}", text(&said.stderr));
        let (kept, keyed) = runs_kept(&said);
        assert_eq!((kept, keyed), (total - missed.len(), total), "{what}: {}", text(&said.stderr));
    }
    // The kill switch: each run keyed by its module's whole slot again, so
    // a.lsc's literal misses b.lsc's functions with it, in m's one run.
    let _ = outcome(&directory, &args, &slot);
    edit(&directory, "m/a.lsc", "  41.add(z, saturate)\n", "  42.add(z, saturate)\n");
    let (_, _, off) = outcome(&directory, &args, &slot);
    assert_eq!(runs_missed(&off), ["m base"], "LSC_LOWER_KEY=slot kept m's run: {}", text(&off.stderr));
    let (kept, keyed) = runs_kept(&off);
    assert_eq!((kept, keyed), (slot_total - 1, slot_total), "{}", text(&off.stderr));
}

const FK_REWRITE_A: &str = "pub fn other() -> int:
  1
";

const FK_REWRITE_B: &str = "fn envFor(v: str) -> List<str>:
  [\"A=\" + v]

pub fn runB[proc, env](po: str) -> int:
  o <= proc.output(
    po
    args: [\"send\"]
    inherit: true
    env: envFor(env.getRaw(\"K\")?.textLossy() ?: \"\")
    unset: [\"K\"]
    timeout_ms: 15_000
  )
  if o is IoError: return 1
  0
";

const FK_REWRITE_MAIN: &str = "import m

fn main[log, proc, env]():
  r <= m.runB(\"po\")
  log(f'${r}')
";

/// A call that the link rewrites (`proc.output(..., env: x?.textLossy() ?:
/// "")`, as a large program's function makes it) takes its arguments from nodes
/// made after the slots (an `OutputCall` literal), whose kids point back to
/// the slot's own nodes; a run's reach holds those nodes and the types they
/// name (`runClosure`), or `LSC_LOWER_CACHE=verify` finds that the run reads
/// a type its key leaves out (`str | null`, the optional `textLossy` gives:
/// a large program's core module, Nov 27).
#[test]
fn a_rewritten_call_keeps_the_types_its_slot_nodes_name() {
    let directory = scratch("file-keyed-rewrite");
    std::fs::write(directory.join("main.lsc"), FK_REWRITE_MAIN).unwrap();
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(directory.join("m/a.lsc"), FK_REWRITE_A).unwrap();
    std::fs::write(directory.join("m/b.lsc"), FK_REWRITE_B).unwrap();
    // Whole (`--all-functions`), so every run of `m` is lowered and kept.
    let args = ["build", "--all-functions", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let (_, _, cold) = outcome(&directory, &args, &[]);
    let (_, total) = runs_kept(&cold);
    edit(&directory, "m/a.lsc", "pub fn other() -> int:\n  1\n", "pub fn other() -> int:\n  2\n");
    let said = same_as_fresh(&directory, &args, "an edit to a.lsc");
    let (kept, keyed) = runs_kept(&said);
    assert_eq!((kept, keyed), (total - 1, total), "b.lsc's run was not kept: {}", text(&said.stderr));
}

/// What the lowering keys' memo said (`key memo <mode>: <n> hits`): its
/// mode and how many runs took their own part from it (under `verify`,
/// were compared with it).
fn memo_said(output: &Output) -> Option<(String, usize)> {
    let err = text(&output.stderr);
    let line = err.lines().find(|line| line.contains("; key memo "))?;
    let rest = &line[line.find("; key memo ").unwrap() + "; key memo ".len()..];
    let (mode, rest) = rest.split_once(": ")?;
    let hits = rest.split(' ').next()?.parse().ok()?;
    Some((mode.to_string(), hits))
}

/// The check's content reuse line under `mode` (check_cache.lsc: `check
/// digest reuse: <mode>, <n> of <groups> groups reused, <c> compared, <d>
/// differ`): how many groups it reused, of how many, and how many of those
/// it compared differed.
fn digest_reuse_said(output: &Output, mode: &str) -> Option<(usize, usize, usize)> {
    let err = text(&output.stderr);
    let head = format!("check digest reuse: {mode}, ");
    let line = err.lines().find(|line| line.contains(&head))?;
    let rest = &line[line.find(&head).unwrap() + head.len()..];
    let words: Vec<&str> = rest.split(' ').collect();
    // "<n> of <groups> groups reused, <c> compared, <d> differ"
    let reused = words.first()?.parse().ok()?;
    let groups = words.get(2)?.parse().ok()?;
    let differ = words.get(7)?.parse().ok()?;
    Some((reused, groups, differ))
}

/// The runs whose module's key part was known but whose memo was missing
/// or no longer held, each as "<module> <first function>".
fn memo_missed(output: &Output) -> Vec<String> {
    memo_missed_why(output).into_iter().map(|(run, _)| run).collect()
}

/// `memo_missed`, each with why (`lowering key memo miss <run>: <why>`).
fn memo_missed_why(output: &Output) -> Vec<(String, String)> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering key memo miss "))
        .map(|rest| {
            let (run, why) = rest.split_once(": ").unwrap_or((rest, ""));
            (run.to_string(), why.to_string())
        })
        .collect()
}

/// The modules with a run that read no memo because the module's link or
/// check was not kept this build, each as `<module> ` (the summary line
/// `lowering key memo unkeyed: <n> runs in <m> modules (...): <names>`,
/// lower_cache.lsc's `keyMemoUnkeyedSaid`).
fn memo_unkeyed(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering key memo unkeyed: "))
        .flat_map(|rest| {
            let names = rest.split_once("): ").map(|(_, names)| names).unwrap_or("");
            names
                .split(", ")
                .filter(|name| !name.is_empty() && !name.starts_with("and "))
                .map(|name| format!("{name} "))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `module`'s run took its memo (under `verify`, was compared with
/// it): it was keyed and no line says it missed.
fn memo_took(output: &Output, module: &str) -> bool {
    let prefix = format!("{module} ");
    !memo_missed(output).iter().any(|run| run.starts_with(&prefix))
        && !memo_unkeyed(output).iter().any(|run| run.starts_with(&prefix))
}

/// The keys' memo's pack in `directory/cache` (lower_key_memo.lsc,
/// `keyMemoVersion`), if any.
fn memo_pack(directory: &Path) -> Option<PathBuf> {
    let dir = directory.join("cache/lsc/build");
    let listed = std::fs::read_dir(&dir).ok()?;
    let mut found: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_none())
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-lower-key-memo 1")
        })
        .collect();
    assert!(found.len() <= 1, "one pack for one program: {found:?}");
    found.pop()
}

/// The keys' memo's packs in `cache` (`memo_pack`), one a program.
fn memo_packs(cache: &Path) -> Vec<PathBuf> {
    let Ok(listed) = std::fs::read_dir(cache.join("lsc/build")) else { return Vec::new() };
    listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_none())
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-lower-key-memo 1")
        })
        .collect()
}

/// An lsc int at `at` of `bytes` (units_cache.lsc, `putInt`: a varint of
/// twice it), and where it ends.
fn take_int(bytes: &[u8], mut at: usize) -> (u64, usize) {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        let b = bytes[at];
        at += 1;
        value |= u64::from(b & 0x7f) << shift;
        if b < 0x80 {
            break;
        }
        shift += 7;
    }
    assert_eq!(value & 1, 0, "a small int");
    (value / 2, at)
}

/// Where the first memo's own part's digest starts in a pack
/// (lower_key_memo.lsc, `encodeKeyMemoPack`, `encodeKeyMemo`).
fn first_memo_own(pack: &[u8]) -> usize {
    // The pack's and memo's on-disk magics (lower_key_memo.lsc) keep their lsc2 names.
    let magic = b"lsc2 key memo pack\n";
    assert!(pack.starts_with(magic), "a pack");
    let (_, at) = take_int(pack, magic.len());
    let (count, at) = take_int(pack, at);
    assert!(count > 0, "an empty pack");
    let (key_len, at) = take_int(pack, at);
    let (_, at) = take_int(pack, at + key_len as usize);
    let memo = b"lsc2 key memo\n";
    assert!(pack[at..].starts_with(memo), "a memo");
    let (_, at) = take_int(pack, at + memo.len());
    let (own_len, at) = take_int(pack, at);
    assert_eq!(own_len, 32);
    at
}

/// An lsc int as `putInt` writes it.
fn put_int(out: &mut Vec<u8>, n: u64) {
    let mut v = n * 2;
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn take_bytes(bytes: &[u8], at: usize) -> (Vec<u8>, usize) {
    let (n, at) = take_int(bytes, at);
    (bytes[at..at + n as usize].to_vec(), at + n as usize)
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_int(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// A memo as lower_key_memo.lsc's `encodeKeyMemo` writes it.
struct Memo {
    own: Vec<u8>,
    own_us: u64,
    named: Vec<Vec<u8>>,
    met: Vec<Vec<u8>>,
    edges: Vec<u64>,
    reentries: Vec<u64>,
    framed: Vec<u64>,
    framed_names: Vec<Vec<u8>>,
}

/// compiler/lsc/lower_key_memo.lsc's own file magics, which keep their old name.
const MEMO_MAGIC: &[u8] = b"lsc2 key memo\n";
const PACK_MAGIC: &[u8] = b"lsc2 key memo pack\n";

fn decode_memo(bytes: &[u8]) -> Memo {
    assert!(bytes.starts_with(MEMO_MAGIC), "a memo");
    let (_, at) = take_int(bytes, MEMO_MAGIC.len());
    let (own, at) = take_bytes(bytes, at);
    let (own_us, mut at) = take_int(bytes, at);
    let mut lists: Vec<Vec<Vec<u8>>> = Vec::new();
    for _ in 0..2 {
        let (n, next) = take_int(bytes, at);
        at = next;
        let mut list = Vec::new();
        for _ in 0..n {
            let (name, next) = take_bytes(bytes, at);
            at = next;
            list.push(name);
        }
        lists.push(list);
    }
    let mut ints: Vec<Vec<u64>> = Vec::new();
    for _ in 0..3 {
        let (n, next) = take_int(bytes, at);
        at = next;
        let mut list = Vec::new();
        for _ in 0..n {
            let (v, next) = take_int(bytes, at);
            at = next;
            list.push(v);
        }
        ints.push(list);
    }
    let (n, mut at) = take_int(bytes, at);
    let mut framed_names = Vec::new();
    for _ in 0..n {
        let (name, next) = take_bytes(bytes, at);
        at = next;
        framed_names.push(name);
    }
    assert_eq!(at, bytes.len(), "a whole memo");
    let met = lists.pop().unwrap();
    let named = lists.pop().unwrap();
    let framed = ints.pop().unwrap();
    let reentries = ints.pop().unwrap();
    let edges = ints.pop().unwrap();
    Memo { own, own_us, named, met, edges, reentries, framed, framed_names }
}

fn encode_memo(m: &Memo) -> Vec<u8> {
    let mut out = MEMO_MAGIC.to_vec();
    put_int(&mut out, 2);
    put_bytes(&mut out, &m.own);
    put_int(&mut out, m.own_us);
    for list in [&m.named, &m.met] {
        put_int(&mut out, list.len() as u64);
        for name in list {
            put_bytes(&mut out, name);
        }
    }
    for list in [&m.edges, &m.reentries, &m.framed] {
        put_int(&mut out, list.len() as u64);
        for v in list {
            put_int(&mut out, *v);
        }
    }
    put_int(&mut out, m.framed_names.len() as u64);
    for name in &m.framed_names {
        put_bytes(&mut out, name);
    }
    out
}

/// Each memo of the pack at `path` changed by `change`, written back whole
/// (`rewrite_entry`), so only the memo's guards can tell.
fn rewrite_memos(path: &Path, change: impl Fn(&mut Memo)) {
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(PACK_MAGIC), "a pack");
    let (format, at) = take_int(&bytes, PACK_MAGIC.len());
    let (count, mut at) = take_int(&bytes, at);
    let mut out = PACK_MAGIC.to_vec();
    put_int(&mut out, format);
    put_int(&mut out, count);
    for _ in 0..count {
        let (key, next) = take_bytes(&bytes, at);
        let (memo, next) = take_bytes(&bytes, next);
        at = next;
        let mut m = decode_memo(&memo);
        assert!(encode_memo(&m) == memo, "a memo read and written again is the same");
        change(&mut m);
        put_bytes(&mut out, &key);
        put_bytes(&mut out, &encode_memo(&m));
    }
    assert_eq!(at, bytes.len(), "a whole pack");
    rewrite_entry(path, &out);
}

const MEMO_LIB: &str = "pub struct Box:
  w: int
  h: int = 2

  fn area(self) -> int:
    self.w.mul(self.h, saturate)

pub fn scale(n: int in 0..1000) -> int:
  n * 3

pub fn count(xs: List<int>) -> int:
  xs.length()

pub fn applied(n: int in 0..1000, f: (int) -> int) -> int:
  f(n)
";

const MEMO_USER: &str = "import lib

pub fn useScale() -> int:
  lib.scale(4).add(lib.count([1, 2]), saturate)

pub fn useBox() -> int:
  lib.Box(w: 3).area()

pub fn useApplied() -> int:
  lib.applied(5): n => n.add(1, saturate)

pub fn useText() -> str:
  f'${lib.Box(w: 1).w}'
";

const MEMO_EARLY: &str = "import lib

pub fn early() -> int:
  lib.scale(1)
";

const MEMO_PLAIN: &str = "pub fn plain() -> int:
  11
";

const MEMO_MAIN: &str = "import early
import user
import plain

fn main[log]():
  log(\"zero\")
  log(f'${early.early()} ${user.useScale()} ${user.useBox()} ${user.useApplied()}')
  log(f'${user.useText()} ${plain.plain()}')
";

/// Four modules and the root: `user` reaches `lib`'s callee, struct
/// default, block function and struct type; `early`, linked before `user`,
/// is where an edit moves the nodes past the slots; `plain` reaches
/// nothing of `lib`.
fn memo_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), MEMO_MAIN).unwrap();
    for (name, body) in [("lib", MEMO_LIB), ("user", MEMO_USER), ("early", MEMO_EARLY), ("plain", MEMO_PLAIN)]
    {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
    }
}

/// Two modules with typed routes, for `memo_program`, shaped as a large
/// program's are: `rdefs` declares a `@route` struct, and `routes`, which
/// imports it, makes the routes' table (`web.routeTable`). The link then
/// keeps `link_after` marked (check_digest_reuse.lsc, `linkAfterRouted`).
const MEMO_RDEFS: &str = "pub struct Note:
  id: str

@route(post: \"/v1/notes\", reply: Note, auth: \"any\")
pub struct NewNote:
  title: str
";

const MEMO_ROUTES: &str = "import lsc/web
import rdefs

pub fn routes() -> int:
  let n = 0
  for row in web.routeTable<rdefs.NewNote>():
    now n = n.add(row.pattern.length(), saturate)
  n
";

/// The keys' memo keys a program whose link makes typed routes: before,
/// the link left `link_after` empty for it, so no run was keyed (a large
/// program's warm builds: none keyed). Two neutral edits to the root's
/// text (the first keeps the memos, the second takes them); then under
/// `on`, `user`, `plain`, `early` and `rdefs`, which declares a route but
/// makes no table, take their memos, and `routes`, which records a route
/// call and is never kept by the link, reads none. Then the route's path
/// changes in `rdefs`, between a build that kept every memo and the next.
/// Under `verify` every key is worked out whole and compared with the
/// memo's, failing the build where one differs; the check's content reuse
/// (`LSC_CHECK_DIGEST_REUSE`) runs in the same mode, and under `verify`
/// works out every group it reused and fails the check where one differs.
/// The check's content reuse keys the groups of the modules the link kept
/// and works out the others (`routes`, the edited root) afresh
/// (check_digest_reuse.lsc, `linkAfterReusableAt`). The warm build after
/// the neutral edits, and the build after the route's path changes, each
/// give the bytes of a build without the cache.
#[test]
fn the_key_memo_keys_a_program_with_typed_routes() {
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    for mode in ["on", "verify"] {
        let directory = scratch(&format!("memo-routes-{mode}"));
        memo_program(&directory);
        for (name, body) in [("rdefs", MEMO_RDEFS), ("routes", MEMO_ROUTES)] {
            std::fs::create_dir_all(directory.join(name)).unwrap();
            std::fs::write(directory.join(format!("{name}/{name}.lsc")), body).unwrap();
        }
        let main = MEMO_MAIN
            .replace("import plain\n", "import plain\nimport routes\n")
            .replace("  log(\"zero\")\n", "  log(\"zero\")\n  log(routes.routes().text())\n");
        std::fs::write(directory.join("main.lsc"), main).unwrap();
        let vars =
            [("LSC_LOWER_KEY_MEMO", mode), ("LSC_CHECK_RELOCATE", "on"), ("LSC_CHECK_DIGEST_REUSE", mode)];
        let same_as_fresh = |when: &str, kept: &[u8], printed: &str| {
            let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
            assert!(kept == fresh.as_slice(), "{mode}, {when}: other bytes than a build without the cache");
            assert_eq!(printed, fresh_printed, "{mode}, {when}");
        };
        let (_, _, cold) = outcome(&directory, &args, &vars);
        assert!(cold.status.success(), "{mode}: {}", text(&cold.stderr));
        // The first warm build keeps each kept module's memo; the second
        // takes them.
        edit(&directory, "main.lsc", "log(\"zero\")", "log(\"one\")");
        outcome(&directory, &args, &vars);
        edit(&directory, "main.lsc", "log(\"one\")", "log(\"two\")");
        let (kept, printed, warm) = outcome(&directory, &args, &vars);
        let err = text(&warm.stderr);
        let (said_mode, hits) = memo_said(&warm).unwrap_or_else(|| panic!("{mode}: no memo line: {err}"));
        assert_eq!(said_mode, mode, "{err}");
        assert!(hits > 0, "{mode}: no run took its memo: {err}");
        for module in ["user", "plain", "early", "rdefs"] {
            assert!(memo_took(&warm, module), "{mode}: {module} took no memo: {err}");
        }
        assert!(memo_unkeyed(&warm).iter().any(|m| m == "routes "), "{mode}: routes was keyed: {err}");
        assert!(
            err.contains("check digest reuse: the link made typed routes: the groups of its "),
            "{mode}: the check's content reuse did not say it keyed a routed link's kept modules: {err}"
        );
        let (reused, groups, differ) = digest_reuse_said(&warm, mode)
            .unwrap_or_else(|| panic!("{mode}: no check digest reuse line: {err}"));
        assert!(reused > 0, "{mode}: the check's content reuse took no group of a kept module: {err}");
        assert!(reused < groups, "{mode}: the check's content reuse took every group, routes' too: {err}");
        assert_eq!(differ, 0, "{mode}: a reused group differs from working it out: {err}");
        same_as_fresh("a neutral edit", &kept, &printed);
        // A route's path changes, after a build that kept every memo.
        edit(&directory, "main.lsc", "log(\"two\")", "log(\"three\")");
        outcome(&directory, &args, &vars);
        edit(&directory, "rdefs/rdefs.lsc", "\"/v1/notes\"", "\"/v1/notes/new\"");
        let (kept, printed, changed) = outcome(&directory, &args, &vars);
        assert!(changed.status.success(), "{mode}: {}", text(&changed.stderr));
        same_as_fresh("a route's path changed", &kept, &printed);
    }
}

/// The keys' memo gives the keys a fresh walk gives. One program is built
/// in three folders in lockstep, under `LSC_LOWER_KEY_MEMO=on`, `off` (each
/// key worked out whole) and `verify` (each worked out whole and checked
/// against what a memo gives, failing the build where it differs). Before
/// each kind of edit a neutral build (an edit to the root's text) keeps a
/// memo for every module the edit will leave kept; then one edit of each
/// kind of read outside `user`'s slot. In each step the three folders miss
/// the same runs and build the bytes a build without the cache builds, and
/// `user`, whose run reaches the edit, misses.
///
/// Where the edit leaves `user`'s check kept, `user`'s run takes its memo
/// under `on` (and `verify` compares it), so its key's outer part, from
/// the memo's edges, is what moved it:
/// - a callee's facts its caller reads (`digCallee`): `count` comes to own
///   its parameter (lower_moves.lsc), a body edit, so `user`'s check
///   stays; an edit to the signature's text reruns `user`'s check (its
///   key holds the signatures it looks up), so no memo is read there;
/// - a block function's body, whose copy in `user`'s section sits past the
///   slots;
/// - a parent outside the closure: the block called twice, so the copies
///   past the slots that list `user`'s call's nodes differ;
/// - nodes past the slots moved by an earlier module's block call (`early`),
///   with every run missing (the edit moves G).
///
/// Two kinds cannot leave `user`'s check kept, so no memo is read for
/// `user` (the test asserts it is unkeyed, and its key worked out whole
/// gives the same misses): a struct default that `user`'s literal leaves
/// out, whose copy the link makes in `user`'s call, which `user`'s check
/// key holds; and a method the lowering looks up by a struct's name
/// (`digBuiltNames`) added on the struct, a declaration, which every
/// check's key holds.
#[test]
fn the_key_memo_gives_the_keys_a_fresh_walk_gives() {
    let modes = ["on", "off", "verify"];
    let dirs: Vec<PathBuf> = modes.iter().map(|mode| scratch(&format!("memo-keys-{mode}"))).collect();
    for dir in &dirs {
        memo_program(dir);
    }
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let build_all = |name: &str| -> (Vec<Vec<String>>, Vec<Output>) {
        let mut missed: Vec<Vec<String>> = Vec::new();
        let mut built: Vec<Vec<u8>> = Vec::new();
        let mut said: Vec<Output> = Vec::new();
        for (dir, mode) in dirs.iter().zip(modes) {
            let (bytes, _, output) = outcome(dir, &args, &[("LSC_LOWER_KEY_MEMO", mode)]);
            assert_eq!(
                memo_said(&output).map(|(m, _)| m),
                Some(mode.to_string()),
                "{name}: {}",
                text(&output.stderr)
            );
            missed.push(runs_missed(&output));
            built.push(bytes);
            said.push(output);
        }
        assert_eq!(
            missed[0],
            missed[1],
            "{name}: the memo's keys miss other runs than keys worked out whole: {}",
            text(&said[0].stderr)
        );
        assert_eq!(missed[2], missed[1], "{name}: {}", text(&said[2].stderr));
        let (fresh, _, _) = outcome(&dirs[1], &args, &[("LSC_BUILD_CACHE", "off")]);
        for (bytes, mode) in built.iter().zip(modes) {
            assert!(*bytes == fresh, "{name}: {mode} gave other bytes than a build without the cache");
        }
        // `off` reads and keeps no memo.
        assert_eq!(memo_said(&said[1]).map(|(_, h)| h), Some(0), "{name}");
        assert!(memo_pack(&dirs[1]).is_none(), "{name}: off kept a memo");
        (missed, said)
    };
    let edit_all = |file: &str, old: &str, new: &str| {
        for dir in &dirs {
            edit(dir, file, old, new);
        }
    };
    build_all("cold");
    // Each kind: its name, its edit (file, old, new), and how `user`'s run
    // reads its memo: "took" or "unkeyed".
    type Kind = (&'static str, &'static str, &'static str, &'static str, &'static str);
    let kinds: [Kind; 6] = [
        (
            "a callee's facts its caller reads",
            "lib/lib.lsc",
            "  xs.length()\n",
            "  mut ys = xs\n  ys.length()\n",
            "took",
        ),
        ("a struct default", "lib/lib.lsc", "h: int = 2", "h: int = 4", "unkeyed"),
        ("a block function's body", "lib/lib.lsc", "  f(n)\n", "  f(n).add(1, saturate)\n", "took"),
        (
            "a built method",
            "lib/lib.lsc",
            "    self.w.mul(self.h, saturate)\n",
            "    self.w.mul(self.h, saturate)\n\n  fn text(self) -> str:\n    \"box\"\n",
            "unkeyed",
        ),
        (
            "a parent outside the closure",
            "lib/lib.lsc",
            "  f(n).add(1, saturate)\n",
            "  f(n).add(f(1), saturate)\n",
            "took",
        ),
        (
            "nodes past the slots moved",
            "early/early.lsc",
            "  lib.scale(1)\n",
            "  lib.applied(7): n => n.add(2, saturate)\n",
            "took",
        ),
    ];
    let mut word = "zero".to_string();
    for (at, (name, file, old, new, how)) in kinds.into_iter().enumerate() {
        // The neutral build: the root's text alone, so every other module
        // is kept and keeps its memo.
        let next = format!("text{at}");
        edit_all("main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
        word = next;
        let (missed, said) = build_all(&format!("before {name}"));
        assert_eq!(missed[0], ["(root) main"], "before {name}: {}", text(&said[0].stderr));
        edit_all(file, old, new);
        let (missed, said) = build_all(name);
        eprintln!(
            "{name}: missed {:?}; memo on: {:?} missed {:?} unkeyed {:?}",
            missed[0],
            memo_said(&said[0]),
            memo_missed_why(&said[0]),
            memo_unkeyed(&said[0])
        );
        assert!(
            missed[0].iter().any(|run| run.starts_with("user ")),
            "{name}: user's run reaches the edit: {:?}",
            missed[0]
        );
        for (output, mode) in [(&said[0], "on"), (&said[2], "verify")] {
            let err = text(&output.stderr);
            match how {
                "took" => {
                    assert!(
                        memo_took(output, "user"),
                        "{name}, {mode}: user's run did not take its memo: {err}"
                    );
                    // `plain` reaches nothing of `lib`'s or `early`'s.
                    assert!(memo_took(output, "plain"), "{name}, {mode}: {err}");
                }
                _ => {
                    assert_eq!(how, "unkeyed", "{name}");
                    assert!(
                        memo_unkeyed(output).iter().any(|run| run.starts_with("user ")),
                        "{name}, {mode}: {err}"
                    );
                }
            }
        }
    }
}

/// A guard's name, the reason its failure logs, and how a memo is changed
/// to fail it.
type Guard = (&'static str, &'static str, fn(&mut Memo));

/// Two of the guards a memo must pass to be taken, each in turn failed on
/// purpose by rewriting every memo of the pack (`rewrite_memos`): the slot
/// nodes that the nodes past the slots lead back to (`KeyMemo.reentries`),
/// as an edit to a copy past the slots would move them, and each type name
/// it holds naming one type alone (`KeyMemo.named`; `TypeNames.ids`
/// leaves out a name two types share), as a type of the same name added
/// elsewhere would (the third, a closure frame's type ids, is
/// `two_programs_share_a_frame_type_name`'s, on a real move). Each time every kept module's run, `user`'s among
/// them, is a memo miss that says why, its key is worked out whole, the
/// build misses no run but the root's, and its bytes are a build's without
/// the cache; then, with the memos kept again whole, a `verify` build
/// compares them and passes.
#[test]
fn a_key_memo_whose_guards_fail_is_not_taken() {
    let directory = scratch("memo-guards");
    memo_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    outcome(&directory, &args, &on);
    let guards: [Guard; 2] = [
        ("reentries", "the nodes past the slots lead back to other nodes of its slot", |m| {
            m.reentries.push(1_000_000)
        }),
        ("types", "a type name it holds names no one type now", |m| {
            if let Some(name) = m.named.first_mut() {
                *name = b"ffffffffffffffffffffffffffffffff".to_vec();
            }
        }),
    ];
    let mut word = "zero".to_string();
    for (at, (name, why, change)) in guards.into_iter().enumerate() {
        // A build that keeps a memo for every kept module.
        let next = format!("kept{at}");
        edit(&directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
        word = next;
        let (_, _, kept) = outcome(&directory, &args, &on);
        assert!(memo_took(&kept, "user") || at == 0, "{name}: {}", text(&kept.stderr));
        let pack = memo_pack(&directory).expect("a pack after a warm build");
        rewrite_memos(&pack, change);
        let next = format!("changed{at}");
        edit(&directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
        word = next;
        let (bytes, _, said) = outcome(&directory, &args, &on);
        let err = text(&said.stderr);
        assert!(
            memo_missed_why(&said).iter().any(|(run, w)| run.starts_with("user ") && w == why),
            "{name}: user's memo was taken: {err}"
        );
        assert_eq!(runs_missed(&said), ["(root) main"], "{name}: {err}");
        let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(bytes == fresh, "{name}: other bytes than a build without the cache");
        // The memos kept again whole: `verify` compares them and passes.
        let next = format!("verified{at}");
        edit(&directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
        word = next;
        let (_, _, verified) = outcome(&directory, &args, &[("LSC_LOWER_KEY_MEMO", "verify")]);
        assert!(memo_took(&verified, "user"), "{name}: {}", text(&verified.stderr));
    }
}

/// One program built for two targets in turn against one cache keeps a
/// pack each (`keyMemoPackKey`), so each build takes its memos rather than
/// finding the other target's.
#[test]
fn two_targets_in_turn_each_take_their_memos() {
    let directory = scratch("memo-targets");
    memo_program(&directory);
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    let targets = ["x86_64-linux", "arm64-linux"];
    let mut word = "zero".to_string();
    for round in 0..3 {
        let next = format!("round{round}");
        if round > 0 {
            edit(&directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
            word = next;
        }
        for target in targets {
            let args = ["build", "--target", target, "main.lsc", "-o", "out"];
            let (_, _, said) = outcome(&directory, &args, &on);
            if round == 2 {
                assert!(memo_took(&said, "user"), "{target}, round {round}: {}", text(&said.stderr));
                assert!(memo_said(&said).is_some_and(|(_, hits)| hits > 0), "{target}");
            }
        }
    }
}

/// The memos in the packs in `directory/cache` (lower_key_memo.lsc,
/// `keyMemoVersion`), by pack.
fn memo_pack_counts(directory: &Path) -> Vec<u64> {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in listed {
        let path = entry.unwrap().path();
        if path.extension().is_some() {
            continue;
        }
        let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
        if text(&meta).lines().next() != Some("lsc2-lower-key-memo 1") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(PACK_MAGIC), "a pack");
        let (_, at) = take_int(&bytes, PACK_MAGIC.len());
        out.push(take_int(&bytes, at).0);
    }
    out.sort();
    out
}

/// How many runs the build keyed for the memo (`N runs keyed`).
fn memo_keyed(output: &Output) -> u64 {
    let err = text(&output.stderr);
    let line = err.lines().find(|line| line.contains(" runs keyed, ")).unwrap_or_else(|| panic!("{err}"));
    let before = &line[..line.find(" runs keyed, ").unwrap()];
    before.rsplit('(').next().unwrap().parse().unwrap()
}

/// Two sets of flags of one program and target in turn against one cache
/// (a plain build and a `--dev` one, whose check's kept jobs' D differs)
/// keep a pack each (`keyMemoPackKey`), so each build takes its memos.
#[test]
fn two_sets_of_flags_in_turn_each_take_their_memos() {
    let directory = scratch("memo-flags");
    memo_program(&directory);
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    let flag_sets: [&[&str]; 2] = [&[], &["--dev"]];
    let mut word = "zero".to_string();
    for round in 0..3 {
        if round > 0 {
            let next = format!("round{round}");
            edit(&directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
            word = next;
        }
        for flags in flag_sets {
            let mut args = vec!["build", "--target", "x86_64-linux"];
            args.extend_from_slice(flags);
            args.extend_from_slice(&["main.lsc", "-o", "out"]);
            let (_, _, said) = outcome(&directory, &args, &on);
            if round == 2 {
                assert!(memo_took(&said, "user"), "{flags:?}, round {round}: {}", text(&said.stderr));
                assert!(memo_said(&said).is_some_and(|(_, hits)| hits > 0), "{flags:?}");
            }
        }
    }
    assert_eq!(memo_pack_counts(&directory).len(), 2, "a pack for each set of flags");
}

/// The pack holds the live memos alone: after several edits, some to a
/// module's bodies (whose memo keys then change) and some to the root's
/// text, the one pack holds as many memos as the last build keyed runs.
#[test]
fn the_key_memo_pack_holds_the_live_memos_alone() {
    let directory = scratch("memo-live");
    memo_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    outcome(&directory, &args, &on);
    let edits = [
        ("main.lsc", "\"zero\"", "\"one\""),
        ("lib/lib.lsc", "  n * 3\n", "  n * 4\n"),
        ("main.lsc", "\"one\"", "\"two\""),
        ("plain/plain.lsc", "  11\n", "  12\n"),
        ("lib/lib.lsc", "  n * 4\n", "  n * 5\n"),
        ("main.lsc", "\"two\"", "\"three\""),
    ];
    let mut last = None;
    for (file, old, new) in edits {
        edit(&directory, file, old, new);
        let (_, _, said) = outcome(&directory, &args, &on);
        last = Some(said);
    }
    let said = last.unwrap();
    let keyed = memo_keyed(&said);
    assert!(keyed > 0, "{}", text(&said.stderr));
    assert_eq!(memo_pack_counts(&directory), [keyed], "{}", text(&said.stderr));
}

/// A damaged pack of the keys' memo is a miss, never an error: the build
/// works every key out whole, gives the bytes a build without the cache
/// gives, and keeps the pack again.
#[test]
fn a_damaged_key_memo_is_a_miss() {
    let directory = scratch("memo-damaged");
    memo_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    outcome(&directory, &args, &on);
    edit(&directory, "main.lsc", "\"zero\"", "\"one\"");
    outcome(&directory, &args, &on);
    let pack = memo_pack(&directory).expect("a pack after a warm build");
    let bytes = std::fs::read(&pack).unwrap();
    rewrite_entry(&pack, &bytes[..bytes.len() / 2]);
    edit(&directory, "main.lsc", "\"one\"", "\"two\"");
    let (kept, _, said) = outcome(&directory, &args, &on);
    let err = text(&said.stderr);
    assert_eq!(memo_said(&said), Some(("on".to_string(), 0)), "{err}");
    assert!(err.contains(" 0 in the pack, "), "{err}");
    assert_eq!(runs_missed(&said), ["(root) main"], "{err}");
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "a damaged memo gave other bytes");
    // Kept again whole: the next edit takes it.
    edit(&directory, "main.lsc", "\"two\"", "\"three\"");
    let (_, _, again) = outcome(&directory, &args, &on);
    assert!(memo_said(&again).is_some_and(|(_, hits)| hits > 0), "{}", text(&again.stderr));
}

/// Under `LSC_LOWER_KEY_MEMO=verify`, a memo that reads back whole but
/// gives another key (its own part's digest changed) fails the build,
/// naming the run.
#[test]
fn verify_fails_on_a_key_memo_that_differs() {
    let directory = scratch("memo-verify");
    memo_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let on = [("LSC_LOWER_KEY_MEMO", "on")];
    outcome(&directory, &args, &on);
    edit(&directory, "main.lsc", "\"zero\"", "\"one\"");
    outcome(&directory, &args, &on);
    let pack = memo_pack(&directory).expect("a pack after a warm build");
    let mut bytes = std::fs::read(&pack).unwrap();
    let own = first_memo_own(&bytes);
    bytes[own] ^= 0xff;
    rewrite_entry(&pack, &bytes);
    edit(&directory, "main.lsc", "\"one\"", "\"two\"");
    let failed = build_with(&directory, &args, &[("LSC_LOWER_KEY_MEMO", "verify")]);
    let err = text(&failed.stderr);
    assert!(!failed.status.success(), "verify passed a memo that differs: {err}");
    assert!(err.contains("lowering keys' memo gave another key for the run of "), "{err}");
    assert!(err.contains("LSC_LOWER_KEY_MEMO=verify"), "{err}");
}

/// The program of `a_dependency_whose_file_names_change_takes_no_memo_of_them`,
/// in app/, with `MEMO_LIB` as the dependency `util` beside it, in lib/.
const MEMO_BESIDE_MAIN: &str = "import util

fn main[log]():
  log(f'${util.scale(4)} ${util.count([1, 2])} ${util.Box(w: 3).area()} mark-a')
";

/// A dependency beside the program's folder has its files named from the
/// repository's root above them, or, with none, from the dependency's name
/// (modules.lsc, `besideName`): the same tree built where a `.git` above
/// it appears or goes keeps the dependency's link and check, and names its
/// files otherwise. The memo's own part writes those names (`digPlace`), so
/// the memo's key holds them (lower_key_memo.lsc, `slotPlaces`). Without
/// that, verify failed on the memo's key, as LightScript's CI did for
/// lsc2/lscinstall on Nov 30 2026, where a test builds lsc in a folder of
/// its own under the checkout each run; and `on` took the other names'
/// lowering.
#[test]
fn a_dependency_whose_file_names_change_takes_no_memo_of_them() {
    let root = scratch("memo-beside-names");
    let tree = root.join("w/tree");
    let app = tree.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(tree.join("lib")).unwrap();
    std::fs::write(app.join("main.lsc"), MEMO_BESIDE_MAIN).unwrap();
    std::fs::write(app.join("deps.lsc"), "[Dep(name: \"util\", path: \"../lib\")]\n").unwrap();
    std::fs::write(tree.join("lib/lib.lsc"), MEMO_LIB).unwrap();
    let cache = root.join("cache");
    let git = root.join("w/.git");
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let verify = [("LSC_LOWER_KEY_MEMO", "verify")];
    // Cold, then warm: util's runs keep memos under today's names. Each
    // build after an edit of main.lsc, so it lowers rather than take a kept
    // executable, and util's link and check are kept.
    outcome_in(&app, &cache, &args, &verify);
    edit(&app, "main.lsc", "mark-a", "mark-b");
    let (_, _, stored) = outcome_in(&app, &cache, &args, &verify);
    let stored_err = text(&stored.stderr);
    assert!(
        stored_err.contains("; key memo verify: ") && !stored_err.contains(", 0 bytes stored"),
        "no key memo kept: {stored_err}"
    );
    // A root just above the tree: util's files get other names, and verify
    // finds no memo that gives another key (`outcome_in` fails the test on
    // a failed build). util's runs miss; the built-in modules' still hit.
    std::fs::create_dir_all(&git).unwrap();
    edit(&app, "main.lsc", "mark-b", "mark-c");
    let (_, _, renamed) = outcome_in(&app, &cache, &args, &verify);
    let renamed_hits = memo_said(&renamed).map(|(_, hits)| hits).unwrap_or(0);
    // The same names again: the memos kept under them are taken, util's too.
    edit(&app, "main.lsc", "mark-c", "mark-d");
    let (_, _, again) = outcome_in(&app, &cache, &args, &verify);
    let again_hits = memo_said(&again).map(|(_, hits)| hits).unwrap_or(0);
    assert!(
        again_hits > renamed_hits,
        "util's runs took no memo under the names they were kept with ({again_hits} hits, {renamed_hits} after the names changed): {}",
        text(&again.stderr)
    );
    // The root gone again, under `on`: the bytes of a build without the
    // cache, not those of a memo kept under the root's names.
    std::fs::remove_dir(&git).unwrap();
    edit(&app, "main.lsc", "mark-d", "mark-e");
    let (kept, _, said) = outcome_in(&app, &cache, &args, &[("LSC_LOWER_KEY_MEMO", "on")]);
    let (fresh, _, _) = outcome_in(&app, &cache, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(
        kept == fresh,
        "the memo gave other bytes than a build without the cache: {}",
        text(&said.stderr)
    );
}

/// `LSC_LOWER_KEY_MEMO`: `off` keeps and reads no memo and works out every
/// key whole; a value that is not a mode is refused; unset, it is `verify`
/// in LightScript's own CI (no `LSC_CI_RUN_KIND`) and `on` elsewhere,
/// steps-mode CI included (lower_key_memo.lsc, `lowerKeyMemoModeOf`).
#[test]
fn the_key_memo_modes_and_its_ci_default() {
    let directory = scratch("memo-modes");
    memo_program(&directory);
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let refused = build_with(&directory, &args, &[("LSC_LOWER_KEY_MEMO", "onn")]);
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "{err}");
    assert!(err.contains("LSC_LOWER_KEY_MEMO=onn is not a mode"), "{err}");
    let off = [("LSC_LOWER_KEY_MEMO", "off")];
    outcome(&directory, &args, &off);
    edit(&directory, "main.lsc", "\"zero\"", "\"one\"");
    let (_, _, said) = outcome(&directory, &args, &off);
    assert_eq!(memo_said(&said), Some(("off".to_string(), 0)), "{}", text(&said.stderr));
    assert!(text(&said.stderr).contains("(0 runs keyed, "), "{}", text(&said.stderr));
    assert!(memo_pack(&directory).is_none(), "off kept a memo");
    // Each build after an edit of its own, so it lowers rather than take
    // a kept executable.
    for (run_kind, want, was, now) in [("", "verify", "one", "two"), ("pull", "on", "two", "three")] {
        edit(&directory, "main.lsc", &format!("\"{was}\""), &format!("\"{now}\""));
        let vars = [("LSC_LOWER_KEY_MEMO", ""), ("CI", "1"), ("LSC_CI_RUN_KIND", run_kind)];
        let (_, _, said) = outcome(&directory, &args, &vars);
        assert_eq!(
            memo_said(&said).map(|(m, _)| m),
            Some(want.to_string()),
            "run kind {run_kind:?}: {}",
            text(&said.stderr)
        );
    }
}

/// `Frame` in each program of `two_programs_share_a_frame_type_name`: one
/// name, two types (a type's name in the lowering's keys is its kind and
/// its name, not its fields: lower_types_key.lsc, `typeNameOf`).
const FRAME_A: &str = "pub struct Frame:
  a: int
  b: int = 2

pub fn make() -> Frame:
  seed = 7
  Frame(a: seed)

pub fn show(f: Frame) -> str:
  f'${f.a} ${f.b}'
";

const FRAME_B: &str = "pub struct Frame:
  a: str
  b: List<str> = []

pub fn make() -> Frame:
  seed = 7
  Frame(a: f'${seed}', b: [\"x\"])

pub fn show(f: Frame) -> str:
  f'${f.a} ${f.b.length()}'
";

/// `user` in both programs, the same text: each closure's frame holds a
/// `Frame`, as a parameter (`kept`'s) or a capture (`held`'s), and
/// `held`'s a `List<Frame>`, a type `user`'s body interns, after
/// `frames`' bodies' types.
const FRAME_USER: &str = "import frames

pub fn run() -> str:
  start = frames.make()
  all = [start, frames.make()]
  kept = f => frames.show(f)
  held = => f'${all.length()} ${frames.show(start)}'
  f'${kept(start)} ${held()}'
";

/// The root of both programs, the same text, with a statement of its own
/// to edit (`\"one\"`).
const FRAME_MAIN: &str = "import user

fn main[log]():
  log(\"one\")
  log(user.run())
";

/// Two programs whose closures' frames hold a type of one name, `Frame`,
/// a different struct in each, built in turn against one cache home under
/// one lsc (one cache identity: build_cache.lsc, `buildIdentity`), as a
/// shared cache sees many programs and states (the suspected cause of a
/// fixed-point failure: the run key writing a frame's types by name).
/// Every build is the bytes a build without the cache gives: the first
/// builds of each; three builds of each after edits to the root's own
/// text, where `user`'s run takes its memo the last time (its frame's type
/// ids unmoved); a build after each memo's frame type ids are moved by
/// hand, where `user`'s run reads its memo and does not take it
/// (`framesStill`); a build after a body edit in `frames` interns types
/// before `user`'s, and under `verify`; and each once more after the
/// other's builds.
#[test]
fn two_programs_share_a_frame_type_name() {
    let root = scratch("frame-type-name");
    let cache = root.join("cache");
    let folders: Vec<(PathBuf, &str)> = [("a", FRAME_A), ("b", FRAME_B)]
        .iter()
        .map(|(name, frames)| {
            let directory = root.join(name);
            for (module, body) in [("frames", *frames), ("user", FRAME_USER)] {
                std::fs::create_dir_all(directory.join(module)).unwrap();
                std::fs::write(directory.join(format!("{module}/{module}.lsc")), body).unwrap();
            }
            std::fs::write(directory.join("main.lsc"), FRAME_MAIN).unwrap();
            (directory, *name)
        })
        .collect();
    let args = ["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"];
    let same = |directory: &Path, step: &str| -> Output {
        let (kept, printed, said) = outcome_in(directory, &cache, &args, &[]);
        let (fresh, fresh_printed, _) = outcome_in(directory, &cache, &args, &[("LSC_BUILD_CACHE", "off")]);
        let err = text(&said.stderr);
        assert!(kept == fresh, "{step}: the shared cache gave other bytes than a build without it: {err}");
        assert_eq!(printed, fresh_printed, "{step}: other warnings");
        said
    };
    let verified = |directory: &Path, step: &str| {
        let (bytes, _, said) = outcome_in(
            directory,
            &cache,
            &args,
            &[("LSC_LOWER_CACHE", "verify"), ("LSC_LOWER_KEY_MEMO", "verify")],
        );
        let (fresh, _, _) = outcome_in(directory, &cache, &args, &[("LSC_BUILD_CACHE", "off")]);
        let err = text(&said.stderr);
        assert!(bytes == fresh, "{step}: verify gave other bytes: {err}");
        assert!(memo_said(&said).is_some_and(|(mode, _)| mode == "verify"), "{step}: {err}");
        assert!(err.lines().any(|line| line.ends_with(" kept runs match")), "{step}: {err}");
    };
    let frame_moved = |said: &Output| {
        memo_missed_why(said)
            .iter()
            .any(|(run, why)| run.starts_with("user ") && why == "a closure frame's type has another id now")
    };
    for (directory, name) in &folders {
        same(directory, &format!("{name}, cold"));
    }
    // In each program in turn: the root's text edited three times, and
    // the last time `user`'s run takes its memo (the first follows the
    // other program's build, which the link cache keeps in place of this
    // one's; the second keeps the memo). Then each memo's frame type ids
    // moved, as types interned before them would move them, with `user`'s
    // link and check kept: `user`'s run reads its memo and does not take
    // it (`framesStill`).
    for (directory, name) in &folders {
        for (word, next) in [("one", "two"), ("two", "three"), ("three", "four")] {
            edit(directory, "main.lsc", &format!("\"{word}\""), &format!("\"{next}\""));
            let step = format!("{name}, root edited to {next}");
            let said = same(directory, &step);
            if next == "four" {
                assert!(memo_took(&said, "user"), "{step}: {}", text(&said.stderr));
            }
        }
        for pack in memo_packs(&cache) {
            rewrite_memos(&pack, |m| {
                for id in m.framed.iter_mut() {
                    *id += 1;
                }
            });
        }
        edit(directory, "main.lsc", "\"four\"", "\"five\"");
        let step = format!("{name}, frame type ids moved");
        let said = same(directory, &step);
        assert!(frame_moved(&said), "{step}: {}", text(&said.stderr));
    }
    // Types interned in `frames`' body, before `user`'s, in each program:
    // the ids of the types `user`'s body interns move.
    for (directory, name) in &folders {
        edit(
            directory,
            "frames/frames.lsc",
            "  seed = 7\n",
            "  wide: List<int in 0..77> = [7, 70]\n  seed = wide.length()\n",
        );
        let step = format!("{name}, types interned before user's");
        same(directory, &step);
        verified(directory, &step);
    }
    // Each program once more, after the other's builds.
    for (directory, name) in &folders {
        edit(directory, "main.lsc", "\"five\"", "\"six\"");
        let step = format!("{name}, last");
        same(directory, &step);
        verified(directory, &step);
    }
}

/// The lines, by index, of each function of `text` whose header starts
/// with one of `headers`: from its `fn` line up to the next top-level
/// `fn`.
fn function_lines(text: &str, headers: &[&str]) -> Vec<std::ops::Range<usize>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for header in headers {
        let start =
            lines.iter().position(|line| line.starts_with(header)).unwrap_or_else(|| panic!("no `{header}`"));
        let end = lines[start + 1..]
            .iter()
            .position(|line| line.starts_with("fn ") || line.starts_with("pub fn "))
            .map_or(lines.len(), |at| start + 1 + at);
        out.push(start..end);
    }
    out
}

/// Where `files`, each a compiler/lsc file's name and text, read `Waiting`
/// by name other than as the module keys hold it (lower_cancel.lsc,
/// `WaitReads`): `Waiting`'s names or generators outside lower_cancel.lsc's
/// `readsWait` and lower_cache.lsc's `globalDigest`, `lowerRunKeys` and
/// `digWaitReads`; a `readsWait` call that asks of anything but
/// `nodeCallReads` or `nodeResumeReads`; and those two called anywhere but
/// as `readsWait`'s argument or in lower_cancel.lsc's `nodeWaitReads`. Each
/// allowed function is matched by its lines in that file, not by text.
fn wait_reads_stray(files: &[(String, String)]) -> Vec<String> {
    let mut stray = Vec::new();
    for (name, text) in files {
        let (reads_at, node_at) = if name == "lower_cancel.lsc" {
            (function_lines(text, &["fn readsWait("]), function_lines(text, &["fn nodeWaitReads("]))
        } else if name == "lower_cache.lsc" {
            (function_lines(text, &["fn globalDigest(", "fn lowerRunKeys[", "fn digWaitReads("]), Vec::new())
        } else {
            (Vec::new(), Vec::new())
        };
        let within = |ranges: &[std::ops::Range<usize>], at: usize| ranges.iter().any(|r| r.contains(&at));
        for (at, line) in text.lines().enumerate() {
            if comments::is_comment(line.trim_start()) {
                continue;
            }
            let place = format!("{name}:{}: {}", at + 1, line.trim());
            if (line.contains("waiting.names") || line.contains("waiting.generators"))
                && !within(&reads_at, at)
            {
                stray.push(format!("{place} (reads Waiting's names or generators)"));
            }
            for (pos, _) in line.match_indices("readsWait(") {
                let before = &line[..pos];
                let after = &line[pos + "readsWait(".len()..];
                let arg = after.split_once(", ").map(|(_, rest)| rest).unwrap_or("");
                if !before.ends_with("fn ")
                    && !arg.starts_with("nodeCallReads(")
                    && !arg.starts_with("nodeResumeReads(")
                {
                    stray.push(format!("{place} (asks readsWait of other reads)"));
                }
            }
            for called in ["nodeCallReads(", "nodeResumeReads("] {
                for (pos, _) in line.match_indices(called) {
                    let before = line[..pos].trim_end();
                    let fine = before.ends_with("fn")
                        || (before.ends_with(',') && before.contains("readsWait("))
                        || within(&node_at, at);
                    if !fine {
                        stray.push(format!("{place} (calls {called}) outside readsWait and nodeWaitReads)"));
                    }
                }
            }
        }
    }
    stray
}

/// What the lowering reads of `Waiting` by name is what the module keys
/// hold (lower_cancel.lsc, `WaitReads`): it reads `Waiting`'s names and
/// generators in `readsWait` alone (and the keys in lower_cache.lsc's
/// `globalDigest`, `lowerRunKeys` and `digWaitReads`); every `readsWait`
/// call asks what `nodeCallReads` or `nodeResumeReads` give for a node; and
/// those two are called only as `readsWait`'s argument or in
/// `nodeWaitReads`, which the keys read (`digWaitReads`). Each allowed
/// function is matched by its lines in the file, so a line copied into
/// another function is found: a copy of lower_cancel.lsc with
/// `readsWait`'s read of the names pasted into another function fails.
#[test]
fn the_lowering_reads_waits_by_name_through_reads_wait_alone() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name.ends_with(".lsc") && !name.ends_with(".test.lsc") {
            files.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
    let stray = wait_reads_stray(&files);
    assert!(
        stray.is_empty(),
        "{stray:?}: the lowering reads `Waiting` by name only through `readsWait(l, nodeCallReads(...))` \
         or `readsWait(l, nodeResumeReads(...))`, of the node it lowers, so that each read is one \
         `nodeWaitReads` gives and each run's module key holds it (lower_cancel.lsc, `WaitReads`)"
    );
    // The same line, pasted into another function of the file, is found.
    let cancel = source("compiler/lsc/lower_cancel.lsc");
    let copied = "    if waitsAs(l.waiting.names, name): return true";
    assert!(cancel.contains(&format!("{copied}\n")), "readsWait no longer holds `{copied}`");
    let header = "fn noWaitReads() -> WaitReads:\n";
    assert!(cancel.contains(header), "no `noWaitReads`");
    let pasted = cancel.replacen(header, &format!("{header}  for name in [\"x\"]:\n{copied}\n"), 1);
    let found = wait_reads_stray(&[("lower_cancel.lsc".to_string(), pasted)]);
    assert!(
        found.iter().any(|line| line.contains("waiting.names") && line.contains("reads Waiting")),
        "a read of `Waiting`'s names pasted into `noWaitReads` was not found: {found:?}"
    );
}

/// A program of four modules for the module keys: `a`'s interface, whose
/// method `area` does not wait yet; `b`, whose `measure` waits and calls
/// `area` through the interface, so it reads whether a function named
/// `area` waits; `c`, which reads no such name; and the root.
const WAITS_MAIN: &str = "import a
import b
import c

fn main[log]():
  s = a.Sq(side: 3) as a.Shape
  measured <= b.measure(s)
  log(measured)
  log(c.label())
";

const WAITS_A: &str = "pub interface Shape:
  fn area(self) -> int

pub struct Sq impl Shape:
  side: int in 0..100

  fn area(self) -> int:
    self.side * self.side
";

/// `measure` waits on its own, so it waits before and after the edit, and
/// only the unwind check after `s.area()` tells the two lowerings apart.
const WAITS_B: &str = "import a

pub fn measure(s: a.Shape) -> int:
  ch = Channel<int>(capacity: 1)
  _ <= ch.send(1)
  _ <= ch.receive()
  s.area()
";

const WAITS_C: &str = "pub fn label() -> str:
  let out = \"c-label\"
  for x in [1, 2]:
    now out = out + x.text()
  out
";

/// The edit that makes `a`'s `Sq.area` wait.
const AREA_WAITS: (&str, &str) = (
    "    self.side * self.side\n",
    "    ch = Channel<int>(capacity: 1)\n    _ <= ch.send(1)\n    _ <= ch.receive()\n    self.side * self.side\n",
);

fn waits_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), WAITS_MAIN).unwrap();
    for (module, text) in [("a", WAITS_A), ("b", WAITS_B), ("c", WAITS_C)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
}

/// The same four modules where `a`'s generator `evens` starts to wait and
/// `b`'s `sum`, which waits on its own, resumes a `Seq` it is given: `b`
/// reads whether a generator's code waits, and `c` does not.
const GENERATORS_MAIN: &str = "import a
import b
import c

fn main[log]():
  summed <= b.sum(a.evens())
  log(summed)
  log(c.label())
";

const GENERATORS_A: &str = "pub fn evens() -> Seq<int>:
  yield 0
  yield 2
";

const GENERATORS_B: &str = "pub fn sum(xs: Seq<int>) -> int:
  ch = Channel<int>(capacity: 1)
  _ <= ch.send(1)
  _ <= ch.receive()
  let total = 0
  for x in xs:
    now total = total.add(x, saturate)
  total
";

const EVENS_WAITS: (&str, &str) =
    ("  yield 0\n", "  ch = Channel<int>(capacity: 1)\n  _ <= ch.send(1)\n  _ <= ch.receive()\n  yield 0\n");

fn generators_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), GENERATORS_MAIN).unwrap();
    for (module, text) in [("a", GENERATORS_A), ("b", GENERATORS_B), ("c", WAITS_C)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
}

/// The module keys' verify line: new-key-only hits, op differences and
/// lost reuse (lower_cache.lsc, `keepRuns`), or none.
fn module_keys_said(output: &Output) -> Option<(usize, usize, usize)> {
    let err = text(&output.stderr);
    let line = err.lines().find_map(|line| line.strip_prefix("lsc build: lowering module keys verify: "))?;
    let numbers: Vec<usize> =
        line.split(", ").map(|part| part.split(' ').next().unwrap().parse().unwrap()).collect();
    Some((numbers[0], numbers[1], numbers[2]))
}

/// The runs only the module key hit, each "<module> <first function>".
fn module_keys_new_only(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering module keys new-key-only hit "))
        .map(str::to_string)
        .collect()
}

/// The module keys' entries in `directory/cache` (lower_cache.lsc,
/// `moduleAliasVersion`).
fn module_key_entries(directory: &Path) -> usize {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return 0 };
    listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "meta"))
        .filter(|path| {
            text(&std::fs::read(path).unwrap_or_default()).lines().next() == Some("lsc2-lower-module-key 1")
        })
        .count()
}

/// `vars` with the module keys in `mode`, outside a CI, so the other
/// switches take the same defaults in every build here.
fn module_vars(mode: &str) -> [(&'static str, String); 3] {
    [("LSC_MODULE_KEYS", mode.to_string()), ("CI", "false".to_string()), ("LSC_CI_RUN_KIND", String::new())]
}

fn as_vars<'a>(vars: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    vars.iter().map(|(name, value)| (*name, value.as_str())).collect()
}

/// An edit that makes a function of `a` wait moves the module key of `a`'s
/// run and of `b`'s, whose interface call reads whether a function named
/// `area` waits, and not `c`'s, which reads no such name: under `on`, `c`
/// keeps its lowering and the build gives the bytes a build without the
/// cache gives; under `verify`, today's key decides, every module misses,
/// and `c` is a new-key-only hit whose entry matches its fresh lowering.
#[test]
fn a_function_made_to_wait_moves_only_the_module_keys_that_read_its_name() {
    let args = ["build", "main.lsc", "-o", "out"];
    let on = module_vars("on");
    let directory = scratch("module-keys-waits-on");
    waits_program(&directory);
    let (_, _, cold) = outcome(&directory, &args, &as_vars(&on));
    assert_eq!(modules_said(&cold), ["miss (root)", "miss a", "miss b", "miss c"]);
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let (kept, printed, warm) = outcome(&directory, &args, &as_vars(&on));
    let said = modules_said(&warm);
    assert!(said.contains(&"miss a".to_string()), "{said:?}");
    assert!(said.contains(&"miss b".to_string()), "b reads `area`'s wait: {said:?}");
    assert!(said.contains(&"hit c".to_string()), "c reads no name that waits: {said:?}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "LSC_MODULE_KEYS=on gave other bytes");
    assert_eq!(printed, fresh_printed);

    let verify = module_vars("verify");
    let directory = scratch("module-keys-waits-verify");
    waits_program(&directory);
    outcome(&directory, &args, &as_vars(&verify));
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let (_, _, checked) = outcome(&directory, &args, &as_vars(&verify));
    let err = text(&checked.stderr);
    assert!(modules_said(&checked).contains(&"miss c".to_string()), "today's key decides: {err}");
    let new_only = module_keys_new_only(&checked);
    assert!(new_only.iter().any(|run| run.starts_with("c ")), "{new_only:?}: {err}");
    assert!(!new_only.iter().any(|run| run.starts_with("a ") || run.starts_with("b ")), "{new_only:?}");
    let (hits, differences, _) =
        module_keys_said(&checked).unwrap_or_else(|| panic!("no verify line: {err}"));
    assert_eq!((hits, differences), (new_only.len(), 0), "{err}");
    // Each new-key-only hit was compared with its fresh lowering.
    assert!(err.contains(&format!("{hits} new-key-only hits ({hits} compared)")), "{err}");
}

/// A generator that starts to wait moves the module key of each run that
/// resumes a `Seq` (`b`), and not of one that reads no wait (`c`).
#[test]
fn a_generator_made_to_wait_moves_the_module_keys_of_its_resumers() {
    let args = ["build", "main.lsc", "-o", "out"];
    let on = module_vars("on");
    let directory = scratch("module-keys-generators");
    generators_program(&directory);
    outcome(&directory, &args, &as_vars(&on));
    edit(&directory, "a/a.lsc", EVENS_WAITS.0, EVENS_WAITS.1);
    let (kept, _, warm) = outcome(&directory, &args, &as_vars(&on));
    let said = modules_said(&warm);
    assert!(said.contains(&"miss b".to_string()), "b resumes a sequence: {said:?}");
    assert!(said.contains(&"hit c".to_string()), "{said:?}");
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "LSC_MODULE_KEYS=on gave other bytes");
}

/// Under `verify` in a CI, a new-key-only hit whose entry holds other code
/// than its fresh lowering fails the build and names its module: `c`'s
/// entry, which its module key names after `a` is made to wait, with one
/// letter of its string changed.
#[test]
fn verify_fails_on_a_module_key_that_hits_other_code() {
    let args = ["build", "main.lsc", "-o", "out"];
    let ci = [("LSC_MODULE_KEYS", "verify"), ("CI", "1"), ("LSC_CI_RUN_KIND", "")];
    let directory = scratch("module-keys-differ");
    waits_program(&directory);
    outcome(&directory, &args, &ci);
    assert!(module_key_entries(&directory) > 0, "verify kept no module key");
    let c: Vec<PathBuf> = lower_entries(&directory)
        .into_iter()
        .filter(|path| std::fs::read(path).unwrap().windows(7).any(|w| w == b"c-label"))
        .collect();
    assert_eq!(c.len(), 1, "one entry holds `c-label`");
    let mut bytes = std::fs::read(&c[0]).unwrap();
    let at = bytes.windows(7).position(|w| w == b"c-label").unwrap();
    bytes[at] = b'j';
    rewrite_entry(&c[0], &bytes);
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let output = build_with(&directory, &args, &ci);
    let err = text(&output.stderr);
    assert!(!output.status.success(), "verify passed a module key that hit other code: {err}");
    assert!(err.contains("LSC_MODULE_KEYS=verify"), "{err}");
    assert!(err.contains("op difference c "), "{err}");
}

/// `c` as `WAITS_C`, with an element local that `LSC_BORROW_ELEMENTS=check`
/// copies and checks: its stop line, a data item of `c`'s run, names where
/// the local is (borrow_fields.lsc, `checkElement`).
const CHECKED_C: &str = "struct E:
  name: str

pub fn label() -> str:
  xs = [E(name: \"c-label\")]
  e = xs.get(0) ?: return \"\"
  e.name
";

/// Another file of `c`, before `c.lsc` in its module's joined text.
const CHECKED_C_FIRST: &str = "pub fn first() -> int:
  1
";

/// 300 lines put after `c/aa.lsc`'s code: past its spare lines
/// (modules.lsc, `fileLineSlot`), so `c.lsc`'s lines in the joined program
/// move, and none of its lines in its own file, nor any node of `aa.lsc`.
fn many_comment_lines() -> String {
    (0..300).map(|i| format!("// line {i}\n")).collect()
}

/// A borrow check's stop line, a data item of its run, names the line in
/// its file, which every lowering key holds, never the joined program's
/// line, which none does (borrow_fields.lsc, `borrowCheckPlace`). Under
/// CI's verify, `a` is made to wait (so today's key misses every module)
/// and 300 comment lines end `c`'s other file, moving `c.lsc`'s lines in
/// the joined program; `c`'s module key hits the first build's entry, and its
/// fresh lowering must hold the same data. Before the fix its stop line
/// said `line <joined line>`, and verify failed with "op difference c
/// label: its data", as CI did once for a module whose other file grew.
#[test]
fn a_borrow_check_line_moved_by_another_file_keeps_its_module_key_entry() {
    let args = ["build", "main.lsc", "-o", "out"];
    let ci = [
        ("LSC_MODULE_KEYS", "verify"),
        ("CI", "1"),
        ("LSC_CI_RUN_KIND", ""),
        ("LSC_BORROW_ELEMENTS", "check"),
    ];
    let directory = scratch("module-keys-borrow-line");
    waits_program(&directory);
    std::fs::write(directory.join("c/c.lsc"), CHECKED_C).unwrap();
    std::fs::write(directory.join("c/aa.lsc"), CHECKED_C_FIRST).unwrap();
    outcome(&directory, &args, &ci);
    let c: Vec<PathBuf> = lower_entries(&directory)
        .into_iter()
        .filter(|path| std::fs::read(path).unwrap().windows(25).any(|w| w == b"changed under its borrowe"))
        .collect();
    assert_eq!(c.len(), 1, "one entry holds `c`'s borrow check stop line");
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    std::fs::write(directory.join("c/aa.lsc"), format!("{CHECKED_C_FIRST}{}", many_comment_lines())).unwrap();
    let output = build_with(&directory, &args, &ci);
    let err = text(&output.stderr);
    assert!(output.status.success(), "verify refused `c`'s kept entry: {err}");
    let new_only = module_keys_new_only(&output);
    assert!(new_only.iter().any(|run| run.starts_with("c ")), "{new_only:?}: {err}");
    let (hits, differences, _) = module_keys_said(&output).unwrap_or_else(|| panic!("no verify line: {err}"));
    assert_eq!((hits, differences), (new_only.len(), 0), "{err}");
}

/// `off` keeps no module key and says nothing of them; `verify` keeps them
/// and says what it found, with today's key deciding; `on` lets the module
/// key decide. Unset, the switch is `verify` wherever a build fails as in CI
/// (any CI and our runners) and `off` in a user's build; a value it does
/// not take stops lsc.
#[test]
fn the_module_keys_modes() {
    let args = ["build", "main.lsc", "-o", "out"];
    let directory = scratch("module-keys-off");
    waits_program(&directory);
    let (off_bytes, _, off) = outcome(&directory, &args, &as_vars(&module_vars("off")));
    assert!(module_keys_said(&off).is_none(), "{}", text(&off.stderr));
    assert_eq!(module_key_entries(&directory), 0);
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let (_, _, off_warm) = outcome(&directory, &args, &as_vars(&module_vars("off")));
    assert!(modules_said(&off_warm).contains(&"miss c".to_string()));
    assert!(module_keys_said(&off_warm).is_none());

    let directory = scratch("module-keys-verify");
    waits_program(&directory);
    let (verify_bytes, _, verify) = outcome(&directory, &args, &as_vars(&module_vars("verify")));
    assert!(verify_bytes == off_bytes, "verify gave other bytes than off");
    assert!(module_keys_said(&verify).is_some(), "{}", text(&verify.stderr));
    assert!(module_key_entries(&directory) > 0);
    // An edit to `c` alone: it misses under both keys, and every other run
    // hits under both, so no reuse is lost.
    edit(&directory, "c/c.lsc", "\"c-label\"", "\"c-label!\"");
    let (_, _, again) = outcome(&directory, &args, &as_vars(&module_vars("verify")));
    assert_eq!(
        module_keys_said(&again).map(|(_, d, lost)| (d, lost)),
        Some((0, 0)),
        "{}",
        text(&again.stderr)
    );

    let directory = scratch("module-keys-on");
    waits_program(&directory);
    let (on_bytes, _, on) = outcome(&directory, &args, &as_vars(&module_vars("on")));
    assert!(on_bytes == off_bytes, "on gave other bytes than off");
    assert!(module_keys_said(&on).is_none());
    assert!(!lower_entries(&directory).is_empty(), "on kept no lowering");

    // Unset: `verify` in CI and on our runners (`fixInCi`) and `on` in a user's
    // build (switches.jsonl, lightscript/module-keys). Each build edits `c`
    // first, so it lowers again rather than keep the build.
    let directory = scratch("module-keys-default");
    waits_program(&directory);
    // Not a runner: none of the variables that make one (fix_on_build.lsc,
    // `fixOnOurRunnerOf`).
    let user = [
        ("USER", "tester"),
        ("MAC_CI_SANDBOX", ""),
        ("LSC_RESERVED_HOST", ""),
        ("PICK_HOST", ""),
        ("LSC_STRICT_RUNNER", ""),
        ("JENKINS_URL", ""),
        ("TF_BUILD", ""),
        ("TEAMCITY_VERSION", ""),
    ];
    let cases = [
        ("LightScript's CI", [&[("CI", "1"), ("LSC_CI_RUN_KIND", "")][..], &user[..]].concat(), true),
        ("a step's CI", [&[("CI", "1"), ("LSC_CI_RUN_KIND", "step")][..], &user[..]].concat(), true),
        (
            "a runner",
            [&user[..], &[("CI", "false"), ("LSC_CI_RUN_KIND", ""), ("LSC_STRICT_RUNNER", "1")][..]].concat(),
            true,
        ),
        ("a user's build", [&[("CI", "false"), ("LSC_CI_RUN_KIND", "")][..], &user[..]].concat(), false),
    ];
    for (at, (name, vars, verify)) in cases.iter().enumerate() {
        let before = if at == 0 { "\"c-label\"".to_string() } else { format!("\"c-label{}\"", at - 1) };
        edit(&directory, "c/c.lsc", &before, &format!("\"c-label{at}\""));
        let (_, _, said) = outcome(&directory, &args, vars);
        assert_eq!(module_keys_said(&said).is_some(), *verify, "{name}: {}", text(&said.stderr));
    }
    // Making `a` wait in a user's build (unset -> `on`) must keep `c` hitting.
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let (_, _, default_warm) = outcome(&directory, &args, &cases[3].1);
    assert!(
        modules_said(&default_warm).contains(&"hit c".to_string()),
        "unset default outside CI did not use module keys: {}",
        text(&default_warm.stderr)
    );

    let refused = build_with(&directory, &args, &[("LSC_MODULE_KEYS", "maybe")]);
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "{err}");
    assert!(err.contains("LSC_MODULE_KEYS=maybe is not a mode"), "{err}");
}

/// Each run's `waitsPart` as the log gives it (`lowering module keys
/// waits <module> <first function> <hex>`), by "<module> <first function>".
fn module_waits_said(output: &Output) -> Vec<(String, String)> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering module keys waits "))
        .map(|rest| {
            let (run, hex) = rest.rsplit_once(' ').unwrap();
            (run.to_string(), hex.to_string())
        })
        .collect()
}

/// The waits program with a module `aaa` before every other, so `a`, `b`
/// and `c` sit at other slot offsets in the joined program.
fn waits_program_shifted(directory: &Path) {
    waits_program(directory);
    let main = WAITS_MAIN
        .replace("import a\n", "import aaa\nimport a\n")
        .replace("fn main[log]():\n", "fn main[log]():\n  log(aaa.extra())\n");
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::create_dir_all(directory.join("aaa")).unwrap();
    let extra = "pub fn extra() -> str:\n  let out = \"extra\"\n  for x in [1, 2, 3]:\n    now out = out + x.text()\n  out\n";
    std::fs::write(directory.join("aaa/aaa.lsc"), extra).unwrap();
}

/// No module key holds a place in the joined program: the part a run's
/// module key holds of what left G, its sorted (method name, waits) pairs
/// (lower_cache.lsc, `waitsPart`), is the
/// same for `b`, whose interface call reads `area`, whether or not another
/// module sits before it, under `on` and under `verify`, before and after
/// `area` comes to wait; and it differs once `area` waits.
#[test]
fn a_runs_waits_part_is_the_same_where_its_module_sits_elsewhere() {
    let args = ["build", "main.lsc", "-o", "out"];
    for mode in ["on", "verify"] {
        let vars = module_vars(mode);
        let plain = scratch(&format!("module-keys-place-{mode}"));
        waits_program(&plain);
        let shifted = scratch(&format!("module-keys-place-shifted-{mode}"));
        waits_program_shifted(&shifted);
        let b_of = |directory: &Path| -> (String, Output) {
            let (_, _, said) = outcome(directory, &args, &as_vars(&vars));
            let waits = module_waits_said(&said);
            let b: Vec<&(String, String)> = waits.iter().filter(|(run, _)| run.starts_with("b ")).collect();
            assert_eq!(b.len(), 1, "{mode}: one run of b: {waits:?}: {}", text(&said.stderr));
            (b[0].1.clone(), said)
        };
        let (before, _) = b_of(&plain);
        let (before_shifted, said) = b_of(&shifted);
        assert!(modules_said(&said).contains(&"miss aaa".to_string()), "{mode}: aaa is a module of its own");
        assert_eq!(before, before_shifted, "{mode}: b's waits part moved with its place");
        for directory in [&plain, &shifted] {
            edit(directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
        }
        let (after, _) = b_of(&plain);
        let (after_shifted, _) = b_of(&shifted);
        assert_eq!(after, after_shifted, "{mode}: b's waits part moved with its place once `area` waits");
        assert_ne!(before, after, "{mode}: b's waits part did not hold that `area` came to wait");
    }
}

/// Four modules for the methods' part of the module keys
/// (lower_cache.lsc, `methodsPart`): `a` declares the interface `Shape`,
/// the struct `Sq` that implements it and the struct `Tri` that does not
/// fit it; `b` calls `area` through a `Shape`; `c` reads no method; `d`
/// looks inside a `Shape` for an `Sq` or a `Tri`, which reads which of the
/// two fit `Shape` (lower_interfaces.lsc, `heldTargets`); `main` boxes an
/// `Sq` as a `Shape`.
const METHODS_MAIN: &str = "import a
import b
import c
import d

fn main[log]():
  s = a.Sq(side: 3) as a.Shape
  log(b.measure(s))
  log(c.label())
  log(d.held(s))
";

const METHODS_A: &str = "pub interface Shape:
  fn area(self) -> int

pub struct Sq impl Shape:
  side: int in 0..100

  fn area(self) -> int:
    self.side * self.side

pub struct Tri:
  base: int in 0..100

  fn half(self) -> int:
    self.base / 2
";

const METHODS_B: &str = "import a

pub fn measure(s: a.Shape) -> int:
  s.area()
";

const METHODS_D: &str = "import a

pub fn held(s: a.Shape) -> int:
  if s is a.Sq | a.Tri: return 1
  0
";

/// A new method of `Sq` that nothing calls and no interface names.
const NEW_METHOD: (&str, &str) = (
    "    self.side * self.side\n",
    "    self.side * self.side\n\n  fn perimeter(self) -> int:\n    self.side * 4\n",
);

/// `Tri` gains `area`, so it comes to fit `Shape`: `d`'s look inside a
/// `Shape` then tests for a `Tri` too.
const TRI_FITS: (&str, &str) =
    ("    self.base / 2\n", "    self.base / 2\n\n  fn area(self) -> int:\n    self.base\n");

fn methods_program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), METHODS_MAIN).unwrap();
    for (module, text) in [("a", METHODS_A), ("b", METHODS_B), ("c", WAITS_C), ("d", METHODS_D)] {
        std::fs::create_dir_all(directory.join(module)).unwrap();
        std::fs::write(directory.join(format!("{module}/{module}.lsc")), text).unwrap();
    }
}

/// The modules' "hit" or "miss" lines that missed.
fn missed(said: &[String]) -> Vec<String> {
    said.iter().filter(|line| line.starts_with("miss ")).cloned().collect()
}

/// A new method that nothing calls (edit kind 8) moves no module key but
/// its own module's: under `on`, `b`, `c`, `d` and `main`'s run keep their
/// lowering, though `main` boxes an `Sq` and `d` looks inside a `Shape`
/// for one, and the build gives the bytes of a build without the cache.
/// Before the methods' signatures left G, every run missed: 5 of 5 here.
/// Under `verify`, today's key decides, so every run misses, and `b`, `c`,
/// `d` and the root are new-key-only hits whose entries match their fresh
/// lowering.
#[test]
fn a_new_method_moves_only_its_own_modules_key() {
    // Whole (`--all-functions`): a plain build, cut to what it reaches,
    // never lowers the new method, so no key moves there at all.
    let args = ["build", "--all-functions", "main.lsc", "-o", "out"];
    let on = module_vars("on");
    let directory = scratch("module-keys-new-method-on");
    methods_program(&directory);
    let (_, _, cold) = outcome(&directory, &args, &as_vars(&on));
    assert_eq!(missed(&modules_said(&cold)).len(), 5, "{:?}", modules_said(&cold));
    edit(&directory, "a/a.lsc", NEW_METHOD.0, NEW_METHOD.1);
    let (kept, printed, warm) = outcome(&directory, &args, &as_vars(&on));
    let said = modules_said(&warm);
    assert_eq!(missed(&said), ["miss a"], "only `a` moved: {said:?}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "LSC_MODULE_KEYS=on gave other bytes");
    assert_eq!(printed, fresh_printed);

    let verify = module_vars("verify");
    let directory = scratch("module-keys-new-method-verify");
    methods_program(&directory);
    outcome(&directory, &args, &as_vars(&verify));
    edit(&directory, "a/a.lsc", NEW_METHOD.0, NEW_METHOD.1);
    let (_, _, checked) = outcome(&directory, &args, &as_vars(&verify));
    let err = text(&checked.stderr);
    assert_eq!(missed(&modules_said(&checked)).len(), 5, "today's key decides: {err}");
    let new_only = module_keys_new_only(&checked);
    for module in ["b ", "c ", "d "] {
        assert!(new_only.iter().any(|run| run.starts_with(module)), "{module}: {new_only:?}: {err}");
    }
    assert!(!new_only.iter().any(|run| run.starts_with("a ")), "{new_only:?}");
    let (hits, differences, _) =
        module_keys_said(&checked).unwrap_or_else(|| panic!("no verify line: {err}"));
    assert_eq!((hits, differences), (new_only.len(), 0), "{err}");
}

/// A method that makes a struct fit an interface moves the module key of
/// each run that reaches both, as `d`'s look inside a `Shape` for a `Tri`
/// reads whether `Tri` fits: under `on`, `d` misses and the build gives
/// the bytes of a build without the cache; `b`, which reaches `Shape` and
/// not `Tri`, and `c` keep theirs. Without the methods' part of the module
/// keys (`methodsPart`) `d` keeps its lowering, which tests for an `Sq`
/// alone, and the bytes differ.
#[test]
fn a_struct_that_comes_to_fit_moves_the_runs_that_look_inside() {
    let args = ["build", "main.lsc", "-o", "out"];
    let on = module_vars("on");
    let directory = scratch("module-keys-comes-to-fit");
    methods_program(&directory);
    outcome(&directory, &args, &as_vars(&on));
    edit(&directory, "a/a.lsc", TRI_FITS.0, TRI_FITS.1);
    let (kept, printed, warm) = outcome(&directory, &args, &as_vars(&on));
    let said = modules_said(&warm);
    assert!(said.contains(&"miss d".to_string()), "d reads whether `Tri` fits: {said:?}");
    assert!(said.contains(&"hit b".to_string()), "{said:?}");
    assert!(said.contains(&"hit c".to_string()), "{said:?}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "LSC_MODULE_KEYS=on gave other bytes");
    assert_eq!(printed, fresh_printed);
}

/// `a_struct_that_comes_to_fit_moves_the_runs_that_look_inside` for a
/// generic struct: `a` declares `Box<T>`, and `d` looks inside a `Shape`
/// for an `a.Box<int>`. `Box` gains `area`, so `Box<int>` comes to fit
/// `Shape`: under `on`, `d` misses, and the build gives the bytes of a
/// build without the cache. A methods part that named the instance one way
/// and its signatures another would write none for both and keep `d`.
#[test]
fn a_generic_struct_that_comes_to_fit_moves_the_runs_that_look_inside() {
    let args = ["build", "main.lsc", "-o", "out"];
    let on = module_vars("on");
    let directory = scratch("module-keys-generic-comes-to-fit");
    methods_program(&directory);
    edit(
        &directory,
        "a/a.lsc",
        "pub struct Tri:\n",
        "pub struct Box<T>:\n  v: T\n\n  fn half(self) -> int:\n    1\n\npub struct Tri:\n",
    );
    edit(
        &directory,
        "d/d.lsc",
        "if s is a.Sq | a.Tri: return 1\n",
        "if s is a.Sq | a.Tri | a.Box<int>: return 1\n",
    );
    outcome(&directory, &args, &as_vars(&on));
    edit(
        &directory,
        "a/a.lsc",
        "  fn half(self) -> int:\n    1\n",
        "  fn half(self) -> int:\n    1\n\n  fn area(self) -> int:\n    2\n",
    );
    let (kept, printed, warm) = outcome(&directory, &args, &as_vars(&on));
    let said = modules_said(&warm);
    assert!(said.contains(&"miss d".to_string()), "d reads whether `Box<int>` fits: {said:?}");
    assert!(said.contains(&"hit c".to_string()), "{said:?}");
    let (fresh, fresh_printed, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "LSC_MODULE_KEYS=on gave other bytes");
    assert_eq!(printed, fresh_printed);
}

/// Each run's methods part as the log gives it (`lowering module keys
/// methods <module> <first function> <hex>`), by "<module> <first function>".
fn module_methods_said(output: &Output) -> Vec<(String, String)> {
    text(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: lowering module keys methods "))
        .map(|rest| {
            let (run, hex) = rest.rsplit_once(' ').unwrap();
            (run.to_string(), hex.to_string())
        })
        .collect()
}

/// The methods program with a module `aaa` before every other, whose
/// struct and lists intern types the others do not, so `a` to `d` sit at
/// other slot offsets and every later type at another id.
fn methods_program_shifted(directory: &Path) {
    methods_program(directory);
    let main = METHODS_MAIN
        .replace("import a\n", "import aaa\nimport a\n")
        .replace("fn main[log]():\n", "fn main[log]():\n  log(aaa.extra())\n");
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::create_dir_all(directory.join("aaa")).unwrap();
    let extra = "pub struct Extra:\n  n: int\n\npub fn extra() -> str:\n  xs = [Extra(n: 1), Extra(n: 2)]\n  let out = \"extra\"\n  for x in xs:\n    now out = out + x.n.text()\n  out\n";
    std::fs::write(directory.join("aaa/aaa.lsc"), extra).unwrap();
}

/// No module key's methods part holds a place in the joined program:
/// `d`'s is the same whether or not a module that interns other types
/// sits before it, under `on` and under `verify`, before and after `Tri`
/// comes to fit `Shape`; and it differs once `Tri` fits.
#[test]
fn a_runs_methods_part_is_the_same_where_its_module_sits_elsewhere() {
    let args = ["build", "main.lsc", "-o", "out"];
    for mode in ["on", "verify"] {
        let vars = module_vars(mode);
        let plain = scratch(&format!("module-keys-methods-place-{mode}"));
        methods_program(&plain);
        let shifted = scratch(&format!("module-keys-methods-place-shifted-{mode}"));
        methods_program_shifted(&shifted);
        let d_of = |directory: &Path| -> (String, Output) {
            let (_, _, said) = outcome(directory, &args, &as_vars(&vars));
            let parts = module_methods_said(&said);
            let d: Vec<&(String, String)> = parts.iter().filter(|(run, _)| run.starts_with("d ")).collect();
            assert_eq!(d.len(), 1, "{mode}: one run of d: {parts:?}: {}", text(&said.stderr));
            (d[0].1.clone(), said)
        };
        let (before, _) = d_of(&plain);
        let (before_shifted, said) = d_of(&shifted);
        assert!(modules_said(&said).contains(&"miss aaa".to_string()), "{mode}: aaa is a module of its own");
        assert_eq!(before, before_shifted, "{mode}: d's methods part moved with its place");
        for directory in [&plain, &shifted] {
            edit(directory, "a/a.lsc", TRI_FITS.0, TRI_FITS.1);
        }
        let (after, _) = d_of(&plain);
        let (after_shifted, _) = d_of(&shifted);
        assert_eq!(after, after_shifted, "{mode}: d's methods part moved with its place once `Tri` fits");
        assert_ne!(before, after, "{mode}: d's methods part did not hold that `Tri` came to fit");
    }
}

/// With node ids as they are (`LSC_LOWER_RELOCATE=off`) a run's module key
/// is today's key, and its verify entry (lower_cache.lsc,
/// `moduleAliasKey`) is kept under a key of its own: it never takes the
/// place of the lowering entry. A build, an edit of `c`, a build, another
/// edit of `c` and a build: the third keeps every run but `c`'s, and every
/// lowering entry reads back whole.
#[test]
fn a_module_keys_entry_never_takes_a_lowering_entrys_place() {
    let args = ["build", "main.lsc", "-o", "out"];
    let vars = [("LSC_LOWER_RELOCATE", "off"), ("LSC_MODULE_KEYS", "verify"), ("CI", "false")];
    let directory = scratch("module-keys-relocate-off");
    waits_program(&directory);
    outcome(&directory, &args, &vars);
    edit(&directory, "c/c.lsc", "\"c-label\"", "\"c-label1\"");
    let (_, _, second) = outcome(&directory, &args, &vars);
    assert_eq!(modules_said(&second), ["hit (root)", "hit a", "hit b", "miss c"], "{}", text(&second.stderr));
    edit(&directory, "c/c.lsc", "\"c-label1\"", "\"c-label2\"");
    let (kept, _, third) = outcome(&directory, &args, &vars);
    let err = text(&third.stderr);
    assert_eq!(modules_said(&third), ["hit (root)", "hit a", "hit b", "miss c"], "{err}");
    assert!(module_key_entries(&directory) > 0, "verify kept no module key");
    for entry in lower_entries(&directory) {
        let bytes = std::fs::read(&entry).unwrap();
        assert!(bytes.len() > 64, "{}: a lowering entry of {} bytes", entry.display(), bytes.len());
    }
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the kept runs gave other bytes");
}

/// A split lowering that fails and lowers again as one job keeps no fresh
/// runs, so verify compares none of the new-key-only hits: in a CI, where an
/// op difference fails the build, the build still passes, and the verify line
/// says how many it found and that none was compared, with a line for the
/// uncompared ones (lower_cache.lsc, `moduleVerifyUncompared`). The split
/// fails through the test-only `LSC_TEST_LOWER_SPLIT_FAIL=1` (lower.lsc,
/// `lowerSplitTestFail`).
#[test]
fn verify_logs_the_new_key_only_hits_a_one_job_lowering_left_uncompared() {
    let args = ["build", "main.lsc", "-o", "out"];
    let ci = [("LSC_MODULE_KEYS", "verify"), ("CI", "1"), ("LSC_CI_RUN_KIND", "")];
    let directory = scratch("module-keys-one-job");
    waits_program(&directory);
    outcome(&directory, &args, &ci);
    edit(&directory, "a/a.lsc", AREA_WAITS.0, AREA_WAITS.1);
    let forced = [&ci[..], &[("LSC_TEST_LOWER_SPLIT_FAIL", "1")][..]].concat();
    let (kept, _, output) = outcome(&directory, &args, &forced);
    let err = text(&output.stderr);
    let new_only = module_keys_new_only(&output);
    assert!(new_only.iter().any(|run| run.starts_with("c ")), "{new_only:?}: {err}");
    let n = new_only.len();
    assert!(err.contains(&format!("{n} new-key-only hits (0 compared), 0 op differences")), "{err}");
    assert!(err.contains(&format!("lowering module keys uncompared: {n} of {n} new-key-only hits")), "{err}");
    let (fresh, _, _) = outcome(&directory, &args, &[("LSC_BUILD_CACHE", "off")]);
    assert!(kept == fresh, "the one-job lowering gave other bytes");
}

/// The line a build says under `LSC_BUILD_CACHE_LOG=1` where the split
/// lowering lsc picked failed and the program lowered again as one job
/// (units_cache.lsc, `cachedLowerPlanned`).
const SPLIT_RETRIED: &str =
    "lsc build: lowering: the split lsc picked failed, so the program lowered again as one job";

/// The start of the line a build says where a runtime unit's split
/// lowering failed and the unit lowered again as one job; the units' names
/// follow.
const UNITS_SPLIT_RETRIED: &str = "lsc build: lowering: the split lsc picked failed for runtime units ";

/// `build_with` with no cache home: no `XDG_CACHE_HOME` and no `HOME`, as
/// a sandboxed build action runs it, its temporary folder `directory/tmp`.
fn build_without_home(directory: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let tmp = directory.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env_remove("XDG_CACHE_HOME")
        .env_remove("HOME")
        .env("TMPDIR", &tmp)
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        // The keys' memo and the module keys take their defaults, as in
        // `build_in`.
        .env_remove("LSC_LOWER_KEY_MEMO")
        .env_remove("LSC_MODULE_KEYS")
        .env_remove("LSC_CHECK_CACHE");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(args))
}

/// A split lowering of the program that fails and lowers again as one job
/// says so, with a store and without one (no cache home, or the build cache
/// off), and gives the bytes a build whose split did not fail gives; that
/// build says nothing of it. The split fails through the test-only
/// `LSC_TEST_LOWER_SPLIT_FAIL=1` (lower.lsc, `lowerSplitTestFail`).
#[test]
fn a_split_lowering_that_lowers_again_as_one_job_says_so() {
    let args = ["build", "main.lsc", "-o", "out"];
    let directory = scratch("split-retried-line");
    waits_program(&directory);
    let forced = ("LSC_TEST_LOWER_SPLIT_FAIL", "1");
    let (plain, _, unforced) = outcome(&directory, &args, &[]);
    let err = text(&unforced.stderr);
    assert!(!err.contains(SPLIT_RETRIED), "a split that did not fail was retried: {err}");
    assert!(!err.contains(UNITS_SPLIT_RETRIED), "a unit's split that did not fail was retried: {err}");
    let (cold, _, with_store) = outcome_in(&directory, &directory.join("cache-forced"), &args, &[forced]);
    let (off, _, cache_off) = outcome(&directory, &args, &[forced, ("LSC_BUILD_CACHE", "off")]);
    let no_home = build_without_home(&directory, &args, &[forced]);
    let no_home_err = text(&no_home.stderr);
    assert!(no_home.status.success(), "the build with no cache home failed: {no_home_err}");
    let homeless = std::fs::read(directory.join("out")).unwrap();
    for (way, output) in
        [("a cold store", &with_store), ("the cache off", &cache_off), ("no cache home", &no_home)]
    {
        let err = text(&output.stderr);
        assert!(err.contains(SPLIT_RETRIED), "with {way}, the retried split was not said: {err}");
    }
    assert!(cold == plain, "the one-job lowering with a store gave other bytes");
    assert!(off == plain, "the one-job lowering with the cache off gave other bytes");
    assert!(homeless == plain, "the one-job lowering with no cache home gave other bytes");
}

/// A runtime unit's split lowering that fails and lowers again as one job
/// says so, naming the unit, apart from the program's line, with no cache
/// home and with a cold store (a warm one reads the units back), and gives
/// the same bytes. The units' splits alone fail through the test-only
/// `LSC_TEST_LOWER_SPLIT_FAIL=units` (lower.lsc, `lowerUnitSplitTestFail`).
#[test]
fn a_runtime_units_split_lowering_that_lowers_again_as_one_job_says_so() {
    let args = ["build", "main.lsc", "-o", "out"];
    let directory = scratch("units-split-retried-line");
    waits_program(&directory);
    let forced = ("LSC_TEST_LOWER_SPLIT_FAIL", "units");
    let (plain, _, _) = outcome(&directory, &args, &[]);
    let (cold, _, with_store) = outcome_in(&directory, &directory.join("cache-units"), &args, &[forced]);
    let no_home = build_without_home(&directory, &args, &[forced]);
    let no_home_err = text(&no_home.stderr);
    assert!(no_home.status.success(), "the build with no cache home failed: {no_home_err}");
    let homeless = std::fs::read(directory.join("out")).unwrap();
    for (way, output) in [("a cold store", &with_store), ("no cache home", &no_home)] {
        let err = text(&output.stderr);
        let line = err.lines().find(|l| l.starts_with(UNITS_SPLIT_RETRIED));
        let line =
            line.unwrap_or_else(|| panic!("with {way}, the units' retried splits were not said: {err}"));
        let names = line[UNITS_SPLIT_RETRIED.len()..].split(", so each").next().unwrap();
        assert!(!names.is_empty(), "with {way}, the line named no unit: {line}");
        assert!(!err.contains(SPLIT_RETRIED), "with {way}, the program's split was said to fail: {err}");
    }
    assert!(cold == plain, "the units' one-job lowerings with a store gave other bytes");
    assert!(homeless == plain, "the units' one-job lowerings with no cache home gave other bytes");
}

/// A module that calls a flow-narrowed closure (`Held<T>` `:=` and optional
/// union `!= null`) hashes `ClosureCall|<ty>` by type name rather than raw
/// type id (`lower_cache.lsc`, `lower_key_memo.lsc`):
/// 1. Interning a new type in an earlier module shifts type ids without
///    missing the untouched later module's lowering, matching an uncached
///    build and passing both `LSC_LOWER_CACHE=verify` and
///    `LSC_LOWER_KEY_MEMO=verify`.
/// 2. Changing only the closure's body or signature in the later module
///    misses its lowering and rebuilds an executable with the new behavior.
#[test]
fn a_narrowed_closure_call_lower_cache_hits_on_id_shift_and_misses_on_closure_edit() {
    let args = ["build", "main.lsc", "-o", "out"];
    let directory = scratch("narrowed-closure-call");
    std::fs::create_dir_all(directory.join("early")).unwrap();
    std::fs::create_dir_all(directory.join("late")).unwrap();
    std::fs::write(directory.join("early/early.lsc"), "pub fn seed() -> int:\n  1\n").unwrap();
    std::fs::write(
        directory.join("late/late.lsc"),
        "struct Held<T>:\n  value: T | null\n\npub fn run(x: int) -> str:\n  inc = n => n.add(1, saturate).text()\n  held = Held(value: inc)\n  let a = \"\"\n  if cb := held.value: now a = cb(x)\n  opt = if x > 0: inc else: null\n  let b = \"\"\n  if opt != null: now b = opt(x)\n  a + \" \" + b\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import early\nimport late\n\nfn main[log]():\n  log(f'${early.seed()} ${late.run(3)}')\n",
    )
    .unwrap();
    let run_out = |dir: &Path| -> String {
        let out = output_of(&mut Command::new(dir.join("out")));
        assert!(out.status.success(), "out failed: {}", text(&out.stderr));
        text(&out.stdout).trim().to_string()
    };
    let verify_same = |dir: &Path, step: &str, kept: &[u8], printed: &str| {
        let (fresh, fresh_printed, _) = outcome(dir, &args, &[("LSC_BUILD_CACHE", "off")]);
        assert!(kept == fresh, "{step}: lower cache gave other bytes than uncached build");
        assert_eq!(printed, fresh_printed, "{step}: other warnings");
        let (verified, _, vsaid) =
            outcome(dir, &args, &[("LSC_LOWER_CACHE", "verify"), ("LSC_LOWER_KEY_MEMO", "verify")]);
        assert!(verified == fresh, "{step}: verify gave other bytes: {}", text(&vsaid.stderr));
    };

    // Cold build.
    let (cold, cold_printed, _) = outcome(&directory, &args, &[]);
    assert_eq!(run_out(&directory), "1 4 4");
    verify_same(&directory, "cold", &cold, &cold_printed);

    // 1. Shift type ids in `early` without touching `late`: `late` must hit.
    edit(&directory, "early/early.lsc", "  1\n", "  xs: List<bool> = [true]\n  xs.length()\n");
    let (shifted, shifted_printed, shifted_said) = outcome(&directory, &args, &[]);
    let log = text(&shifted_said.stderr);
    assert_eq!(
        modules_said(&shifted_said),
        ["hit (root)", "miss early", "hit late"],
        "id shift should keep late's lowering: {log}"
    );
    assert_eq!(run_out(&directory), "1 4 4");
    verify_same(&directory, "id shift", &shifted, &shifted_printed);

    // 2. Edit only the narrowed closure's body in `late`: `late` must miss and rebuild.
    edit(
        &directory,
        "late/late.lsc",
        "  inc = n => n.add(1, saturate).text()\n",
        "  inc = n => n.add(10, saturate).text()\n",
    );
    let (body_edit, body_printed, body_said) = outcome(&directory, &args, &[]);
    let log = text(&body_said.stderr);
    assert_eq!(
        modules_said(&body_said),
        ["hit (root)", "hit early", "miss late"],
        "closure body edit must miss late: {log}"
    );
    assert_eq!(run_out(&directory), "1 13 13");
    verify_same(&directory, "closure body edit", &body_edit, &body_printed);

    // 3. Edit the narrowed closure's signature (parameter type int -> str) in `late`.
    edit(
        &directory,
        "late/late.lsc",
        "  inc = n => n.add(10, saturate).text()\n",
        "  inc = s => \"v\" + s\n",
    );
    edit(&directory, "late/late.lsc", "now a = cb(x)", "now a = cb(x.text())");
    edit(&directory, "late/late.lsc", "now b = opt(x)", "now b = opt(x.text())");
    let (sig_edit, sig_printed, sig_said) = outcome(&directory, &args, &[]);
    let log = text(&sig_said.stderr);
    assert_eq!(
        modules_said(&sig_said),
        ["hit (root)", "hit early", "miss late"],
        "closure signature edit must miss late: {log}"
    );
    assert_eq!(run_out(&directory), "1 v3 v3");
    verify_same(&directory, "closure signature edit", &sig_edit, &sig_printed);
}
