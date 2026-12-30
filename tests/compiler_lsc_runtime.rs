//! lsc's checker for the runtime's own units (compiler/lsc/runtime_check.lsc): `Addr`, its methods, `rt.*` and `@export`.
//!
//! 1. A program is never a runtime unit: lsc2 refuses `Addr`, `rt.*` and
//!    `@export` in one with lsc's error, and writes nothing; where the
//!    program's own `Addr` or `rt` may be meant, with N5's refusal.
//! 2. `lsc --check-unit` types each of runtime/'s units in full.
//! 3. At a form lsc does not check yet, it stands aside, never with an
//!    error of its own.
//!
//! Its comparisons with the Rust lsc's checks of a unit, and its read of
//! the units in src/runtime_units.rs, went with the Rust lsc's sources.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-runtime")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn succeeded(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `lsc args...`, run in `directory`.
fn run_lsc(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc()).current_dir(directory).args(args).checked_output()
}

/// Each runtime-only form in a program: lsc2 fails with lsc's error line
/// and writes nothing. That holds where N7's checker stands aside before the form too: at a
/// doc comment, a `pub fn`, a tuple. A program that imports is out of
/// reach: N5 compiles none, and lsc refuses the import first.
#[test]
fn programs_cannot_use_the_runtime_primitives() {
    const RT: &str = "`rt.null` is a runtime primitive: only the runtime's own files (runtime/) use it";
    const EXPORT: &str = "`@export` goes only in the runtime's own files (runtime/)";
    const SCOPE: &str = "scope `orders` has class `bogus`; a class is `read`, `sensitive` or `write`";
    const TARGET: &str = "`@target` goes only in the runtime's own files (runtime/)";
    let programs = [
        ("addr", "fn f(a: Addr) -> int:\n  1\n\nfn main[log]():\n  print(0)\n", "unknown type `Addr`"),
        ("rt", "fn main[log]():\n  x = rt.null()\n  print(0)\n", RT),
        ("export", "@export(\"f\")\nfn f() -> int:\n  1\n\nfn main[log]():\n  print(f())\n", EXPORT),
        (
            "doc-addr",
            "/// Reads one word.\nfn f(a: Addr) -> int:\n  1\n\nfn main[log]():\n  print(0)\n",
            "unknown type `Addr`",
        ),
        ("doc-rt", "/// Doc.\nfn main[log]():\n  x = rt.null()\n  print(0)\n", RT),
        ("pub-rt", "pub fn g() -> int:\n  1\n\nfn main[log]():\n  x = rt.null()\n  print(0)\n", RT),
        ("tuple-rt", "fn main[log]():\n  t = (1, 2) == (1, 2)\n  x = rt.null()\n  print(0)\n", RT),
        (
            "interface-export",
            "interface I:\n  @export(\"f\")\n  fn f(self) -> int\n\nfn main[log]():\n  print(0)\n",
            EXPORT,
        ),
        (
            "rt-copy-block",
            "/// Doc.\nfn main[log]():\n  print(1)\n  rt.copyBlock(0, 0)\n",
            "`rt.copyBlock` is a runtime primitive: only the runtime's own files (runtime/) use it",
        ),
        ("rt-unknown", "fn main[log]():\n  x = rt.nope()\n  print(0)\n", "unknown name `rt`"),
        ("doc-rt-field", "/// Doc.\nfn main[log]():\n  f = rt.null\n  print(0)\n", "unknown name `rt`"),
        // A function that binds `rt` stands aside at its own `rt.<op>`; the
        // sweep goes on to the next function.
        (
            "rt-after-aside",
            "/// Doc.\nfn f() -> int:\n  rt = 5\n  rt.add(1, wrap)\n\nfn main[log]():\n  print(f())\n  x = rt.null()\n",
            RT,
        ),
        (
            "scopes",
            "scopes:\n  Scope(\"orders\", class: bogus)\n\n@export(\"f\")\nfn f() -> int:\n  1\n\nfn main[log]():\n  print(f())\n",
            SCOPE,
        ),
        // `@target` comes before `@export`, in whatever order they are
        // written (src/catalog.rs).
        (
            "target",
            "@target(\"linux-x86_64\")\nfn f() -> int:\n  1\n\nfn main[log]():\n  print(f())\n",
            TARGET,
        ),
        (
            "export-target",
            "@export(\"f\")\n@target(\"linux-x86_64\")\nfn f() -> int:\n  1\n\nfn main[log]():\n  print(f())\n",
            TARGET,
        ),
        (
            "doc-target",
            "/// Doc.\nfn g() -> int:\n  1\n\n@target(\"linux-x86_64\")\nfn f() -> int:\n  1\n\nfn main[log]():\n  print(g())\n",
            TARGET,
        ),
    ];
    let directory = scratch("programs");
    for (name, text, message) in programs {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let expected = format!(": error: {message}\n");
        let out = directory.join(name);
        let output = run_lsc(&directory, &["--dev", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc accepted the {name} program:\n{stderr}");
        assert!(stderr.ends_with(&expected), "the {name} program: expected {expected:?}, got {stderr:?}");
        assert!(!out.exists(), "lsc wrote {} for the {name} program", out.display());
    }
}

/// Where the program's own `Addr` may be meant, lsc2 gives no runtime-only
/// error: a struct's type parameter or a service named `Addr`, which lsc
/// passes, N9's typed path builds. And `rt.<op>` in a function that binds
/// `rt` after the call, or in an inner block, is lsc's runtime-only error
/// at the call: N7's checker types the program, doc and all, and
/// the binding is not in scope there.
#[test]
fn the_programs_own_addr_and_rt_bindings() {
    const RT_NULL: &str = "`rt.null` is a runtime primitive: only the runtime's own files (runtime/) use it";
    // Each program, and lsc's error, its place and message, or none where
    // lsc builds it.
    type Program<'a> = (&'a str, &'a str, Option<(&'a str, &'a str)>);
    let programs: [Program; 4] = [
        ("tparam", "/// Doc.\nfn main[log]():\n  print(0)\n\nstruct Box<Addr>:\n  x: Addr\n", None),
        (
            "service",
            "/// Doc.\nfn main[log]():\n  print(0)\n\nservice Addr:\n  let n: int = 0\n\n  fn get() -> int:\n    n\n\nfn take(a: Addr) -> int:\n  1\n",
            None,
        ),
        (
            "rt-late",
            "/// Doc.\nfn main[log]():\n  x = rt.null()\n  rt = 1\n  print(rt)\n",
            Some(("3:9", RT_NULL)),
        ),
        (
            "rt-inner",
            "/// Doc.\nfn main[log]():\n  if true:\n    rt = 1\n    print(rt)\n  x = rt.null()\n  print(0)\n",
            Some(("6:9", RT_NULL)),
        ),
    ];
    let directory = scratch("own");
    for (name, text, refused) in programs {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let out = directory.join(name);
        // In the checkout, as lsc is run: a program with `main` links
        // runtime/stdio-status.lsc for its exit status, which lsc
        // reads from there.
        let output = run_lsc(&root(), &["--dev", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let Some((place, error)) = refused else {
            assert!(output.status.success(), "lsc refused the {name} program:\n{stderr}");
            assert!(out.exists(), "lsc wrote no {} for the {name} program", out.display());
            continue;
        };
        assert!(!output.status.success(), "lsc accepted the {name} program:\n{stderr}");
        let message = format!("{name}.lsc:{place}: error: {error}\n");
        assert!(stderr.ends_with(&message), "the {name} program: expected {message:?}, got {stderr:?}");
        assert!(!out.exists(), "lsc wrote {} for the {name} program", out.display());
    }
}

/// lsc's name for the host's target, such as `x86_64-linux`: the tests'
/// shared word for it (tests/support/lsc_build.rs, `HOST_TARGET`), which
/// names x86_64 Linux, arm64 Linux and Apple Silicon. An Intel Mac, which
/// the shared word reads as `x86_64-linux`, keeps `x86_64-macos` here, as
/// this suite gave it before.
fn host_target() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-macos"
    } else {
        shared_lsc::HOST_TARGET
    }
}

/// `lsc --check-unit`'s first arguments, for the host's target.
fn check_unit_args() -> Vec<String> {
    vec!["--check-unit".to_string(), "--target".to_string(), host_target().to_string()]
}

/// The runtime's hosted units, each with its files in order: lsc's
/// checker types each in full.
#[test]
fn the_runtime_units_check() {
    let units: [&[&str]; 7] = [
        &["runtime/strings.lsc", "runtime/numbers.lsc", "runtime/unicode-tables.lsc"],
        &["runtime/maps.lsc"],
        &["runtime/sequences.lsc"],
        &["runtime/bytes.lsc"],
        &["runtime/linux.lsc"],
        &["runtime/darwin.lsc"],
        &["runtime/worker.lsc"],
    ];
    for files in units {
        let first = check_unit_args();
        let mut args: Vec<&str> = first.iter().map(String::as_str).collect();
        args.extend_from_slice(files);
        let output = run_lsc(&root(), &args);
        succeeded(&format!("lsc --check-unit {}", files.join(" ")), &output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout, format!("{}: passes\n", files.join(" ")));
    }
}

/// The freestanding build's platform unit (runtime/freestanding.lsc) is
/// compiled for bare-metal arm64, lsc's `arm64-none` since plan item
/// 5.8.1, whatever the host.
#[test]
fn the_platform_unit_checks_for_arm64() {
    let files = "runtime/freestanding.lsc";
    let output = run_lsc(&root(), &["--check-unit", "--target", "arm64-none", files]);
    succeeded(&format!("lsc --check-unit {files}"), &output);
    assert_eq!(String::from_utf8_lossy(&output.stdout), format!("{files}: passes\n"));
}

/// `--check-unit --target` takes the targets a unit's `@target` names
/// (`unitTargets()`, runtime_check.lsc), in lsc's spelling: the accepted
/// list derives, so a unit target is accepted here when it lands there
/// (the help-prose follow-up's `--check-unit` item).
#[test]
fn check_unit_takes_each_target_a_unit_names() {
    let source = "@op(\"a.b\")\nfn f(a: Addr) -> int:\n  1\n";
    for target in ["x86_64-linux", "arm64-linux", "x86_64-macos", "arm64-macos", "arm64-none"] {
        let directory = scratch("unit-targets");
        std::fs::create_dir_all(directory.join("runtime")).unwrap();
        std::fs::write(directory.join("runtime/test.lsc"), source).unwrap();
        let output = run_lsc(&directory, &["--check-unit", "--target", target, "runtime/test.lsc"]);
        succeeded(&format!("lsc --check-unit --target {target}"), &output);
    }
    // A target no unit names is refused with the usage, which names none.
    let directory = scratch("unit-targets");
    std::fs::create_dir_all(directory.join("runtime")).unwrap();
    std::fs::write(directory.join("runtime/test.lsc"), source).unwrap();
    let output = run_lsc(&directory, &["--check-unit", "--target", "x86_64-windows", "runtime/test.lsc"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).starts_with("usage:"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The tasks unit (runtime/tasks.lsc) for bare metal: lsc keeps its
/// `@target("none-arm64")` functions, and passes the unit or stands aside.
#[test]
fn the_tasks_unit_checks_for_bare_metal() {
    let path = "runtime/tasks.lsc";
    let output = run_lsc(&root(), &["--check-unit", "--target", "arm64-none", path]);
    let got =
        format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let aside = got.starts_with(&format!("{path}: stands aside: "));
    assert!(output.status.success() && (aside || got == format!("{path}: passes\n")), "lsc: {got:?}");
}

/// Unit `files`, written in a fresh directory, checked for the host: what
/// `lsc --check-unit` prints, with whether it exited 0.
fn reports(name: &str, files: &[(&str, &str)]) -> (String, bool) {
    let directory = scratch(name);
    std::fs::create_dir_all(directory.join("runtime")).unwrap();
    let first = check_unit_args();
    let mut args: Vec<&str> = first.iter().map(String::as_str).collect();
    for (path, text) in files {
        std::fs::write(directory.join(path), text).unwrap();
        args.push(path);
    }
    let output = run_lsc(&directory, &args);
    let got =
        format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    (got, output.status.success())
}

/// Where the Rust lsc had an error that lsc2's checker does not check yet,
/// the unit's annotations other than `@export`, `@extern` and `@noinline`,
/// lsc says it stands aside, and exits 0.
#[test]
fn lsc_stands_aside_in_a_unit_where_it_does_not_check() {
    let source = "@op(\"a.b\")\nfn f(a: Addr) -> int:\n  1\n";
    let (got, passed) = reports("aside-0", &[("runtime/test.lsc", source)]);
    assert_eq!(got, "runtime/test.lsc: stands aside: annotations\n", "{source:?}");
    assert!(passed, "{source:?}: lsc exited non-zero");
}

/// A doc, `///` or a `'''` docstring, never makes lsc stand aside in a
/// unit: its sections are checked as a program's are, and the rest of the
/// unit is checked too, so the flag day's docstrings can't turn the
/// runtime's checks off.
#[test]
fn lsc_checks_a_unit_with_docs() {
    let (got, passed) = reports(
        "docs-sections",
        &[("runtime/test.lsc", "/// One.\n///\n/// when: a\n/// when: b\nfn f(a: Addr) -> int:\n  1\n")],
    );
    assert!(got.contains("two `when:` sections"), "{got}");
    assert!(!passed, "{got}");
    // A doc on one function no longer hides a bad `@export` on the next.
    let (got, passed) = reports(
        "docs-export",
        &[(
            "runtime/test.lsc",
            "/// Doc.\nfn f(a: Addr) -> int:\n  1\n\n@export(\"9x\")\nfn g(a: Addr) -> int:\n  1\n",
        )],
    );
    assert!(!got.contains("stands aside"), "{got}");
    assert!(!passed, "{got}");
    let (got, passed) =
        reports("docs-fine", &[("runtime/test.lsc", "'''One.'''\nfn f(a: Addr) -> int:\n  1\n")]);
    assert!(!got.contains("stands aside"), "{got}");
    assert!(passed, "{got}");
}

/// The forms lsc2's checker does not port yet (runtime_check.lsc's head):
/// lsc stands aside at each, and exits 0, never with an error of its own.
#[test]
fn lsc_stands_aside_at_the_forms_it_does_not_port() {
    let sources = [("fn f(a: Addr, b: Addr):\n  rt.copyBlock(a, b)\n", "`rt.copyBlock`")];
    for (index, (source, form)) in sources.into_iter().enumerate() {
        let (got, passed) = reports(&format!("unported-{index}"), &[("runtime/test.lsc", source)]);
        assert_eq!(got, format!("runtime/test.lsc: stands aside: {form}\n"), "{source:?}");
        assert!(passed, "{source:?}: lsc exited non-zero");
    }
}

/// A map of 262,144 entries or more grows a step at a time (runtime/maps.lsc,
/// `growth`), so no insert pays for a whole rebuild. The program
/// fills a fresh map with 1,048,577 `int` keys, three times, and prints, for
/// each of the two inserts that double the map (at 524,288 and at 1,048,576
/// entries), the fastest of its three times. A whole rebuild there takes
/// milliseconds that grow with the size (about 11 to 15 and 30 to 37 ms on
/// a bench host, Nov 22; a later fill's rebuild, on warm memory, about 6.7
/// and 20.6 ms at best on a PR build host, Nov 26), and a step under 0.3 ms. The test fails only when
/// both fastest times are a rebuild's (4 ms and 8 ms or more), as when the
/// steps are switched off (`incrementalFrom` raised, or `startGrowth`
/// refusing): then every one of the six inserts rebuilds. A busy host's
/// pause would have to land on all three fills' insert at one size and all
/// three at the other to fail it; with one fill, a pause on each of the two
/// inserts failed it on our CI three times in a day (quarantined Nov 26).
#[test]
fn a_large_map_grows_a_step_at_a_time() {
    const PROGRAM: &str = "fn fill[clock]() -> (int, int, int):
  mut m = Map<int, int>()
  let half = 0
  let whole = 0
  let i = 0
  while i <= 1_048_576:
    t = clock.monoNs()
    now m[i] = i
    took = clock.monoNs().sub(t, saturate)
    if i == 524_288: now half = took
    if i == 1_048_576: now whole = took
    now i = i.add(1, wrap)
  (half, whole, m.length())

fn main[log, clock]():
  let half = -1
  let whole = -1
  let size = 0
  let round = 0
  while round < 3:
    (h, w, n) = fill()
    if half < 0 or h < half: now half = h
    if whole < 0 or w < whole: now whole = w
    now size = n
    now round = round.add(1, saturate)
  log(\"524288 \" + half.text())
  log(\"1048576 \" + whole.text())
  log(size.text())
";
    let directory = scratch("growth");
    let source = directory.join("grow.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("grow");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc grow.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("grow", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "grow printed:\n{text}");
    assert_eq!(lines[2], "1048577", "grow printed:\n{text}");
    let ns = |line: &str, size: &str| -> u64 {
        let (at, took) = line.split_once(' ').unwrap_or_else(|| panic!("grow printed:\n{text}"));
        assert_eq!(at, size, "grow printed:\n{text}");
        took.parse().unwrap_or_else(|_| panic!("grow printed:\n{text}"))
    };
    let half = ns(lines[0], "524288");
    let whole = ns(lines[1], "1048576");
    assert!(
        half < 4_000_000 || whole < 8_000_000,
        "the inserts that double the map took at best {half} ns at 524,288 entries and {whole} ns at 1,048,576, \
         over three fills: a whole rebuild's, so growth no longer goes a step at a time"
    );
}

/// `reserve` during a step-wise growth rebuilds nothing (runtime/maps.lsc,
/// `endingCapacity`): the capacity a growth ends at already covers
/// the room asked for, so `now m.reserve(1)` right after the insert that
/// starts a growth returns at once. The program inserts 1,048,577 `int`
/// keys and prints how long `reserve(1)` took right after the inserts that
/// double the map at 524,288 and at 1,048,576 entries. Measured against the
/// capacity the map has before the growth ends, it would rebuild the whole
/// map there, which takes milliseconds that grow with the size (see
/// `a_large_map_grows_a_step_at_a_time`). The test fails only when both
/// are a rebuild's (4 ms and 8 ms or more), so a busy host's pause can't
/// fail it alone.
#[test]
fn a_reserve_during_a_growth_rebuilds_nothing() {
    const PROGRAM: &str = "fn main[log, clock]():
  mut m = Map<int, int>()
  let i = 0
  while i <= 1_048_576:
    now m[i] = i
    if i == 524_288 or i == 1_048_576:
      t = clock.monoNs()
      now m.reserve(1)
      took = clock.monoNs().sub(t, saturate)
      log(i.text() + \" \" + took.text())
    now i = i.add(1, wrap)
  log(m.length().text())
";
    let directory = scratch("reserve-growth");
    let source = directory.join("reserve.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("reserve");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc reserve.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("reserve", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "reserve printed:\n{text}");
    assert_eq!(lines[2], "1048577", "reserve printed:\n{text}");
    let ns = |line: &str, size: &str| -> u64 {
        let (at, took) = line.split_once(' ').unwrap_or_else(|| panic!("reserve printed:\n{text}"));
        assert_eq!(at, size, "reserve printed:\n{text}");
        took.parse().unwrap_or_else(|_| panic!("reserve printed:\n{text}"))
    };
    let half = ns(lines[0], "524288");
    let whole = ns(lines[1], "1048576");
    assert!(
        half < 4_000_000 || whole < 8_000_000,
        "reserve(1) took {half} ns at 524,288 entries and {whole} ns at 1,048,576, mid-growth: \
         a whole rebuild's, so reserve no longer counts the capacity the growth ends at"
    );
}

/// A large map that churns compacts a step at a time (runtime/maps.lsc,
/// `growth`, phases 3 and 4), so no insert or removal pays for
/// a whole compaction. The program holds 700,000 `int` keys, then takes
/// 3,000,000 steps that each remove the oldest key and insert a new one, as
/// a queue does, and notes each step that took 15 ms or more. A whole
/// compaction there takes tens of milliseconds, and main's runtime made 4
/// such steps (about 50 ms each on a bench host, Nov 22); in steps, none
/// (the slowest under 0.4 ms).
///
/// It runs the churn twice, each from a new map, and the test counts the
/// steps slow in both runs. The churn is the same each time, so a whole
/// compaction falls on the same steps in both; a pause of the host's (a
/// loaded our CI shard made 3, 6 and 27 slow steps in three single runs of the old test, Nov 25
/// to 26) falls on any step, and hardly ever on the same one twice. The test
/// fails at 3 or more steps slow in both.
#[test]
fn a_churning_map_compacts_a_step_at_a_time() {
    const PROGRAM: &str = "fn churn[clock]() -> List<int>:
  held = 700_000
  mut m = Map<int, int>()
  let i = 0
  while i < held:
    now m[i] = i
    now i = i.add(1, wrap)
  mut slow: List<int> = []
  let step = 0
  while step < 3_000_000:
    t = clock.monoNs()
    now m.remove(step)
    now m[step.add(held, wrap)] = step
    if clock.monoNs().sub(t, saturate) >= 15_000_000: now slow.push(step)
    now step = step.add(1, wrap)
  if m.length() != held: now slow.push(-1)
  slow

fn main[log, clock]():
  first = churn()
  second = churn()
  if first.contains(-1) or second.contains(-1):
    log(\"held wrong\")
    return
  let both = 0
  for s in first:
    if second.contains(s): now both = both.add(1, wrap)
  log(both.text() + \" \" + first.length().text() + \" \" + second.length().text())
";
    let directory = scratch("churn");
    let source = directory.join("churn.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("churn");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc churn.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("churn", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let counts: Vec<u64> = text
        .split_whitespace()
        .map(|n| n.parse().unwrap_or_else(|_| panic!("churn printed:\n{text}")))
        .collect();
    let [both, first, second] = counts[..] else { panic!("churn printed:\n{text}") };
    eprintln!("slow steps: {first} in the first run, {second} in the second, {both} in both");
    assert!(
        both < 3,
        "{both} churn steps took 15 ms or more in both runs ({first} and {second} in each): \
         whole compactions, not steps"
    );
}

/// A large map that only drains never grows: the
/// program loads 250,000 `int` keys, removes them all, and prints the heap
/// taken (`mem.taken()`) after the load and the most it reached during the
/// removals. A removal that doubled the map, as a first cut of part B's
/// compaction did, took 3.5 times the loaded heap (a bench host, Nov 22);
/// main's whole rebuild 1.7 times, and part B's compaction, which keeps the
/// capacity and rebuilds the map smaller once it drains below 131,072, 1.6.
/// The test fails above 2.
#[test]
fn a_draining_map_never_grows() {
    const PROGRAM: &str = "fn main[log, mem]():
  mut m = Map<int, int>()
  let i = 0
  while i < 250_000:
    now m[i] = i
    now i = i.add(1, wrap)
  loaded = mem.taken()
  let peak = loaded
  let j = 0
  while j < 250_000:
    now m.remove(j)
    if j % 1000 == 0:
      t = mem.taken()
      if t > peak: now peak = t
    now j = j.add(1, wrap)
  log(loaded.text() + \" \" + peak.text() + \" \" + m.length().text())
";
    let directory = scratch("drain");
    let source = directory.join("drain.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("drain");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc drain.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("drain", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let words: Vec<u64> = text
        .split_whitespace()
        .map(|w| w.parse().unwrap_or_else(|_| panic!("drain printed:\n{text}")))
        .collect();
    assert_eq!(words.len(), 3, "drain printed:\n{text}");
    let (loaded, peak, left) = (words[0], words[1], words[2]);
    assert_eq!(left, 0, "drain printed:\n{text}");
    assert!(
        peak <= loaded * 2,
        "draining took the heap from {loaded} bytes to {peak}: the map grew while it only lost keys"
    );
}

// A list that alone holds a large buffer grows by moving it (heap.lsc,
// `growOps`: `extend`, an mremap with no copy) to a quarter more than its
// capacity, on whole pages. A data limit counts the whole mapping,
// so the program reads its own VmData (/proc/self/status) before the pushes
// and after them: 10,000,000 ints are 80 MB, and the growth is at most a
// quarter past that, plus a few MB for the steps below 1 MiB, which copy
// (their freed blocks stay in the heap's chunks). Doubling grew VmData by
// about 145 MiB for them. Every step past 1 MiB moves, so no large old
// buffer is freed and kept for reuse (`mem.kept()` stays near 0). Only
// x86_64 Linux moves (`extends`).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_large_list_grows_by_moves_of_a_quarter() {
    const PROGRAM: &str = "fn vmData[fs]() -> str:
  text <= fs.readTextStrict(\"/proc/self/status\")
  if text is str:
    for line in text.split(\"\\n\"):
      if line.startsWith(\"VmData:\"):
        return line.fields().get(1) ?: \"none\"
  \"none\"

fn main[fs, log, mem]():
  before <= vmData()
  mut xs: List<int> = []
  let i = 0
  while i < 10_000_000:
    now xs.push(i)
    now i = i.add(1, wrap)
  after <= vmData()
  log(before + \" \" + after + \" \" + mem.kept().text() + \" \" + xs.length().text())
";
    let directory = scratch("grow-moves");
    let source = directory.join("grow.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("grow");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc grow.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("grow", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let words: Vec<u64> = text
        .split_whitespace()
        .map(|w| w.parse().unwrap_or_else(|_| panic!("grow printed:\n{text}")))
        .collect();
    assert_eq!(words.len(), 4, "grow printed:\n{text}");
    let (before_kib, after_kib, kept, length) = (words[0], words[1], words[2], words[3]);
    assert_eq!(length, 10_000_000, "grow printed:\n{text}");
    const MB: u64 = 1 << 20;
    assert!(
        kept < MB,
        "{kept} bytes kept for reuse: a growth past 1 MiB copied the list rather than moving it"
    );
    let grew = after_kib.saturating_sub(before_kib) * 1024;
    let bytes = length * 8;
    assert!(
        grew <= bytes + bytes / 4 + 4 * MB,
        "VmData grew {grew} bytes for a list of {bytes}: its mapping holds more than a quarter's room past it"
    );
}

/// A large map that drains gives its entries buffer's room back, and a
/// dropped map gives back all it held. The
/// program loads 1,000,000 `int` keys, removes all but 140,000, then drops
/// the map, and prints the heap's bytes that are the program's own, taken
/// less kept (`mem.taken() - mem.kept()`: the heap keeps freed blocks of
/// 1 MiB or more for reuse, heap.lsc's `largeKeepOps`) at each point.
/// At 140,000 keys the map's index has shrunk from 1,048,576 to 524,288
/// in steps; its entries buffer, kept at the million's room before this
/// fix, is cut to the smaller index's room in place (runtime/maps.lsc,
/// `trimEntries`): 23 MB against 35 MB on a bench host, Nov 22. The test
/// fails above 28 MB there, and above 4 MB once the map is dropped (2 MB),
/// which a leak of the map's buffers would exceed.
// Only x86_64 Linux cuts a buffer in place: the other targets have no
// mremap (heap.lsc, `extends`), and keep the room as before.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_drained_map_gives_back_its_entries_room() {
    const PROGRAM: &str = "fn main[log, mem]():
  let mut m = Map<int, int>()
  let i = 0
  while i < 1_000_000:
    now m[i] = i
    now i = i.add(1, wrap)
  let j = 0
  while m.length() > 140_000:
    now m.remove(j)
    now j = j.add(1, wrap)
  drained = mem.taken() - mem.kept()
  now m = Map<int, int>()
  log(drained.text() + \" \" + (mem.taken() - mem.kept()).text())
";
    let directory = scratch("trim");
    let source = directory.join("trim.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("trim");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc trim.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("trim", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let words: Vec<u64> = text
        .split_whitespace()
        .map(|w| w.parse().unwrap_or_else(|_| panic!("trim printed:\n{text}")))
        .collect();
    assert_eq!(words.len(), 2, "trim printed:\n{text}");
    let (drained, dropped) = (words[0], words[1]);
    const MB: u64 = 1 << 20;
    assert!(
        drained <= 28 * MB,
        "a map drained to 140,000 keys holds {drained} bytes: its entries buffer kept the million's room"
    );
    assert!(dropped <= 4 * MB, "{dropped} bytes stay the program's own after the map is dropped");
}

/// `now xs.truncate(n)` gives a large list buffer's tail back
/// (compiler/lsc/lower_lists.lsc, `listTruncate`, calling heap.lsc's
/// `shrink`). The program builds 1,000,000 ints (8 MB), truncates them to
/// 500,000 and prints how many bytes its resident memory fell, then to
/// 1,000 (under the 1 MiB that `shrink` cuts to, so the room stays) and
/// pushes past the old length again, checking the elements; and does the
/// same cut for 1,000,000 Strings, to 600,000. The test fails below 3 MiB
/// for the ints and below 2 MiB for the Strings.
///
/// Only x86_64 Linux cuts a buffer in place, and only in the default
/// build: under `--memory` or `--checked-heap`, and on the other targets,
/// the list keeps its room, so the program is not one of tests/programs,
/// which also run checked and must print the same lines there.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_truncated_list_gives_back_its_tail() {
    const PROGRAM: &str = "fn resident[mem]() -> int | IoError:
  r <= mem.resident()
  r!.bytes

fn ints[log, mem]() -> null | IoError:
  mut xs: List<int> = []
  for i in 0.until(1000000):
    now xs.push(i)
  before <= resident[mem]()
  cut = now xs.truncate(500000)
  after <= resident[mem]()
  now xs.truncate(1000)
  intact = cut and xs.length() == 1000 and xs.sum(saturate) == 499500
  log(f'ints ${intact} ${before!.sub(after!, saturate)}')
  for i in 1000.until(1500000):
    now xs.push(i)
  let again = xs.length() == 1500000
  let i = 0
  while i < xs.length():
    if (xs.get(i) ?: -1) != i: now again = false
    now i = i + 4097
  last = xs.get(1499999) ?: -1
  log(f'regrown ${again and last == 1499999}')
  null

fn texts[log, mem]() -> null | IoError:
  mut xs: List<str> = []
  for i in 0.until(1000000):
    now xs.push(f'text ${i}')
  before <= resident[mem]()
  cut = now xs.truncate(600000)
  after <= resident[mem]()
  intact = cut and xs.length() == 600000 and (xs.get(599999) ?: \"\") == \"text 599999\"
  log(f'texts ${intact} ${before!.sub(after!, saturate)}')
  null

fn main[log, mem]() -> null | IoError:
  await ints[log, mem]()!
  await texts[log, mem]()!
  null
";
    let directory = scratch("truncate-room");
    let source = directory.join("truncate_room.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join("truncate_room");
    let built = run_lsc(&root(), &[source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    succeeded("lsc truncate_room.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded("truncate_room", &ran);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let lines: Vec<Vec<&str>> = text.lines().map(|line| line.split_whitespace().collect()).collect();
    assert_eq!(lines.len(), 3, "truncate_room printed:\n{text}");
    const MIB: u64 = 1 << 20;
    let fell = |line: &Vec<&str>| -> u64 {
        assert_eq!(line.get(1), Some(&"true"), "truncate_room printed:\n{text}");
        line.get(2).and_then(|w| w.parse().ok()).unwrap_or_else(|| panic!("truncate_room printed:\n{text}"))
    };
    let ints = fell(&lines[0]);
    assert!(ints >= 3 * MIB, "1,000,000 ints cut to 500,000 gave back {ints} bytes of resident memory");
    assert_eq!(lines[1], ["regrown", "true"], "truncate_room printed:\n{text}");
    let texts = fell(&lines[2]);
    assert!(texts >= 2 * MIB, "1,000,000 Strings cut to 600,000 gave back {texts} bytes of resident memory");
}
