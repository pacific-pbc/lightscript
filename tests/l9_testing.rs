//! The `lsc/testing` package and the language features it stands on
//! (stdlib S1-27, docs/l9-testing.md), natively and on node, plain and
//! under tests/golden_node.rs's poisoned prelude:
//!
//! 1. its own test program, lib/testing/tests/main.lsc, which checks each
//!    failure `expect` and `expectEqual` give, field by field, and the
//!    message's cut around the first difference of a long value;
//! 2. a failed check ends `main` with an error that prints every field,
//!    `at` the line of the check, byte for byte the same on both targets,
//!    and a field with no printed form (a channel, a key) is left out;
//! 3. `callerLocation()` names each file of a program of several files as
//!    lsc was given it, and a node library's export hides its parameter;
//! 4. `debugText` works in a prod build, with no capability;
//! 5. each program in tests/l9_testing/, `callerLocation()` at work, prints
//!    its `// expect:` lines.
//!
//! That program is not in tests/programs: lsc's node target stands aside
//! at `callerLocation` for now. `debugText`
//! and the `Equal` bound, which lsc builds, are tests/programs/
//! debug-text.lsc and equal-bound.lsc, which golden.rs and golden_node.rs
//! run. tests/errors/ and tests/help/ hold the features' misuses, and
//! tests/lsc_test.rs and node_lsc_test.rs the line `lsc test` prints under
//! a failed check.
#[path = "support/comments.rs"]
mod comments;

#[path = "support/ci.rs"]
mod ci;
#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/line_in.rs"]
mod line_in;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use line_in::line_in;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(arguments)
        .env("LSC_RUN_CACHE", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l9-testing")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn write(directory: &Path, path: &str, source: &str) {
    let path = directory.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, source).unwrap();
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs `program` (a file or a folder, from `directory`) natively, prod or
/// dev, then builds it for node and runs it plain and poisoned. Each run
/// must exit as native did and write the same bytes to standard output and
/// to standard error. Returns native's run.
fn same_on_native_and_node(directory: &Path, program: &str, dev: bool) -> Output {
    let mut run = vec!["run"];
    if dev {
        run.push("--dev");
    }
    run.push(program);
    let native = invoke(directory, &run);
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return native;
    }
    let script = directory.join("program.mjs");
    let mut build = vec!["build"];
    if dev {
        build.push("--dev");
    }
    build.extend(["--target", "node", "--main", program, "-o", script.to_str().unwrap()]);
    succeeded(invoke(directory, &build));
    for script in [script.clone(), poisoned(&script)] {
        let node = Command::new("node").arg(&script).current_dir(directory).output().unwrap();
        let shown = script.display();
        assert_eq!(node.status.code(), native.status.code(), "{shown}: exit status");
        assert_eq!(text(&node.stdout), text(&native.stdout), "{shown}: standard output");
        assert_eq!(text(&node.stderr), text(&native.stderr), "{shown}: standard error");
    }
    native
}

/// Each `// expect:` line of `source`, in order.
fn expected(source: &str) -> String {
    source
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// tests/l9_testing/*.lsc, each run from a directory of its own by its file
/// name, as a location names it: its standard output is its `// expect:`
/// lines, natively and on node.
#[test]
fn each_feature_program_prints_its_expected_lines_on_native_and_node() {
    let mut programs: Vec<PathBuf> = std::fs::read_dir(root().join("tests/l9_testing"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "lsc"))
        .collect();
    programs.sort();
    assert_eq!(programs.len(), 1, "{programs:?}");
    for program in programs {
        let name = program.file_name().unwrap().to_str().unwrap();
        let source = std::fs::read_to_string(&program).unwrap();
        let directory = scratch(program.file_stem().unwrap().to_str().unwrap());
        write(&directory, name, &source);
        let run = same_on_native_and_node(&directory, name, true);
        assert_eq!(succeeded(run), expected(&source), "{name}");
    }
}

/// lib/testing/tests: each failure `expect` and `expectEqual` give, field
/// by field. A package hash covers nested test files, so the test package
/// is copied out of the library, its dependency pointed at lib/testing,
/// and locked there, as tests/l8_path.rs does.
#[test]
fn the_testing_package_passes_its_own_checks_on_native_and_node() {
    let directory = scratch("own");
    let library = root().join("lib/testing");
    let manifest = include_str!("../lib/testing/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    write(&directory, "package.lsc", &manifest);
    write(&directory, "main.lsc", include_str!("../lib/testing/tests/main.lsc"));
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let run = same_on_native_and_node(&directory, ".", true);
    assert_eq!(succeeded(run), "lsc/testing checks passed\n");
}

const PORTS: &str = "import testing

fn main[log, listen, random]() -> null | testing.Failure | IoError:
  first <= testing.listenFree()
  (l1, p1) = first!
  testing.expect(p1.number >= 20000 and p1.number <= 25999, \"below the ephemeral range\")!
  second <= testing.listenFree()
  (l2, p2) = second!
  testing.expect(p2.number != p1.number, \"a second free port is another\")!
  again <= listen.tcp(p1)
  testing.expect(again is AddressInUseError, \"the first listener holds its port\")!
  let a = l1
  now a.close()
  let b = l2
  now b.close()
  freed <= testing.freePort()
  p3 = freed!
  testing.expect(p3.number >= 20000 and p3.number <= 25999, \"freePort below the ephemeral range\")!
  bound <= listen.tcp(p3)
  testing.expect(bound is Listener, \"freePort's port can be listened on\")!
  if bound is Listener:
    let c = bound
    now c.close()
  log(\"free ports ok\")
  null
";

/// `listenFree` and `freePort` (lib/testing/ports.lsc): a free port
/// on 127.0.0.1 drawn from 20000 to 25999, below the ephemeral range; a
/// second is another; the first listener holds its port; `freePort`'s port
/// can be listened on again. An importer grants the package `listen` and
/// `random`. Native, and on node when it is on PATH (no poisoned prelude:
/// these are the runtime's sockets, which l8_listen tests on node).
#[test]
fn the_free_port_helpers_bind_below_the_ephemeral_range() {
    let directory = scratch("ports");
    let library = root().join("lib/testing");
    write(
        &directory,
        "package.lsc",
        &format!(
            "Package(\n  name: \"lsc/testing_ports\"\n  version: \"0.1.0\"\n  capabilities: [log, listen, random]\n  deps: [Dep(name: \"testing\", path: \"{}\", grant: [listen, random])]\n)\n",
            library.display()
        ),
    );
    write(&directory, "main.lsc", PORTS);
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    assert_eq!(succeeded(invoke(&directory, &["run", "--dev", "."])), "free ports ok\n");
    if node_available() {
        let script = directory.join("ports.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        let node = Command::new("node").arg(&script).current_dir(&directory).output().unwrap();
        assert_eq!(node.status.code(), Some(0), "node: {}", text(&node.stderr));
        assert_eq!(text(&node.stdout), "free ports ok\n");
    }
}

const FAILING: &str = "import lsc/testing

fn main[log]() -> null | testing.Failure:
  log(\"checking\")
  testing.expectEqual(2 + 2, 4)!
  testing.expectEqual([\"a\", \"b\\tc\"], [\"a\", \"b c\"])!
  log(\"not reached\")
  null
";

/// A failed check ends `main` with its error, which prints its name and
/// message, then `at`, `expected` and `actual` on lines of their own, each
/// value as `debugText` gives it, then its trace (L3.3), and exits 1, in a
/// prod build: the same bytes on node. The trace's line in testing.lsc is
/// read from that file, since a docstring above `expectEqual` moves it.
#[test]
fn a_failed_check_ends_main_with_every_field_on_native_and_node() {
    let directory = scratch("failing");
    write(&directory, "test_sum.lsc", FAILING);
    let run = same_on_native_and_node(&directory, "test_sum.lsc", false);
    assert_eq!(run.status.code(), Some(1));
    assert_eq!(text(&run.stdout), "checking\n");
    let testing = std::fs::read_to_string(root().join("lib/testing/testing.lsc")).unwrap();
    let line = line_in(&testing, "pub fn expectEqual<", "  NotEqual(");
    assert_eq!(
        text(&run.stderr),
        format!(
            "lsc::testing::NotEqual: expected [\"a\", \"b c\"], actual [\"a\", \"b\\tc\"]\n  \
             at: test_sum.lsc:6\n  expected: [\"a\", \"b c\"]\n  actual: [\"a\", \"b\\tc\"]\n  \
             at lsc::testing::expectEqual (lsc/testing/testing.lsc:{line})\n  at main (test_sum.lsc:6)\n"
        )
    );
}

/// Any error struct prints every field but its `message`, in order, each
/// value as `log.debug` shows it: a String as itself, with its control
/// bytes escaped, a nested String in quotes, and `null`.
#[test]
fn main_prints_each_field_of_its_error_on_native_and_node() {
    let directory = scratch("fields");
    write(
        &directory,
        "main.lsc",
        "error struct Refused:
  message: str
  at: str
  expected: List<int>
  actual: str | null
  note: str

fn main() -> null | Refused:
  Refused(message: \"bad\\tthing\", at: \"t.lsc:3\", expected: [1, 2], actual: null, note: \"a\\u{1b}[31mb\")
",
    );
    let run = same_on_native_and_node(&directory, "main.lsc", false);
    assert_eq!(run.status.code(), Some(1));
    assert_eq!(
        text(&run.stderr),
        "Refused: bad\\tthing\n  at: t.lsc:3\n  expected: [1, 2]\n  actual: null\n  note: a\\x1b[31mb\n  \
         at main (main.lsc:9)\n"
    );
}

/// A field that `print` cannot show is left out of the report: a channel,
/// an `Ed25519Key`, and a struct that holds a channel. The checker takes
/// any struct as `main`'s error, so such a program builds and reports the
/// rest of its fields. A field whose text is empty ends at its colon.
#[test]
fn main_leaves_out_fields_with_no_printed_form_on_native_and_node() {
    let directory = scratch("unprintable");
    write(
        &directory,
        "main.lsc",
        "struct Inner:
  ch: Channel<int>

error struct Held:
  message: str
  ch: Channel<int>
  count: int
  key: Ed25519Key
  inner: Inner
  ok: bool
  at: str
  note: str | null

fn main() -> null | Held:
  seed = Bytes.fromHex(\"9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60\") ?: Bytes.withCapacity(0)
  key = ed25519.key(seed)
  if key is Ed25519Error: return null
  Held(
    message: \"held\"
    ch: Channel<int>(capacity: 1)
    count: 3
    key: key
    inner: Inner(ch: Channel<int>(capacity: 1))
    ok: true
    at: \"\"
    note: \"\"
  )
",
    );
    let run = same_on_native_and_node(&directory, "main.lsc", false);
    assert_eq!(run.status.code(), Some(1));
    assert_eq!(
        text(&run.stderr),
        "Held: held\n  count: 3\n  ok: true\n  at:\n  note:\n  at main (main.lsc:18)\n"
    );
}

/// A node library export of a function that calls `callerLocation()`
/// takes its visible parameters only, as its `.d.ts` says, and gives
/// `(JavaScript)` as the place of a call from JavaScript. A call from
/// LightScript in the library still passes its own place.
#[test]
fn a_node_export_hides_the_caller_location_parameter() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let directory = scratch("export");
    write(
        &directory,
        "here.lsc",
        "pub fn here(x: int) -> str:
  f'${x} at ${callerLocation()}'

pub fn twice(x: int) -> str:
  here(x) + \" / \" + here(x, callerLocation())
",
    );
    succeeded(invoke(&directory, &["build", "--target", "node", "here.lsc", "-o", "here.mjs"]));
    let declarations = std::fs::read_to_string(directory.join("here.d.mts")).unwrap();
    assert!(declarations.contains("export declare function here(x: bigint): string;"), "{declarations}");
    assert!(declarations.contains("export declare function twice(x: bigint): string;"), "{declarations}");
    write(
        &directory,
        "use.mjs",
        "import { here, twice } from \"./here.mjs\";\nconsole.log(here(3n));\nconsole.log(twice(4n));\n",
    );
    let node = Command::new("node").arg("use.mjs").current_dir(&directory).output().unwrap();
    assert_eq!(succeeded(node), "3 at (JavaScript)\n4 at here.lsc:5 / 4 at (JavaScript)\n");
}

/// `callerLocation()` names the file of each call as lsc was given it, in
/// a program of several files: a module's check, called from the root
/// module and from the module itself.
#[test]
fn caller_locations_name_each_file_of_a_program_on_native_and_node() {
    let directory = scratch("files");
    write(
        &directory,
        "app/main.lsc",
        "import checks

fn main[log]():
  log(checks.place())
  log(checks.inner())
",
    );
    write(
        &directory,
        "app/checks/place.lsc",
        "pub fn place() -> str:
  callerLocation()

pub fn inner() -> str:
  place()
",
    );
    let run = same_on_native_and_node(&directory, "app", false);
    assert_eq!(succeeded(run), "app/main.lsc:4\napp/checks/place.lsc:5\n");
}

/// `debugText` needs no dev build and no capability: a prod build of a
/// function with none uses it.
#[test]
fn debug_text_builds_for_prod_with_no_capability_on_native_and_node() {
    let directory = scratch("prod");
    write(
        &directory,
        "main.lsc",
        "struct Point:
  x: int
  tags: List<str>

fn describe(p: Point) -> str:
  \"point \" + debugText(p)

fn main[log]():
  log(describe(Point(x: 3, tags: [\"a\"])))
",
    );
    let run = same_on_native_and_node(&directory, "main.lsc", false);
    assert_eq!(succeeded(run), "point Point(x: 3, tags: [\"a\"])\n");
}

/// `testing.onCi()` (lib/testing/ci.lsc) returns true when either `CI` or
/// `LSC_CI_HOME` is set and non-empty, and false when neither is set or
/// both are empty, on native and on node.
#[test]
fn on_ci_detects_ci_and_lsc_ci_home_on_native_and_node() {
    let directory = scratch("on-ci");
    write(
        &directory,
        "main.lsc",
        "import lsc/testing

fn main[log, env]():
  log(if testing.onCi(): \"true\" else: \"false\")
",
    );
    let bin = directory.join("on-ci");
    succeeded(invoke(&directory, &["build", "main.lsc", "-o", bin.to_str().unwrap()]));
    let cases: &[(&str, Option<&str>, Option<&str>, &str)] = &[
        ("neither set", None, None, "false\n"),
        ("both empty", Some(""), Some(""), "false\n"),
        ("CI empty, LSC_CI_HOME unset", Some(""), None, "false\n"),
        ("CI unset, LSC_CI_HOME empty", None, Some(""), "false\n"),
        ("CI=1", Some("1"), None, "true\n"),
        ("LSC_CI_HOME=/tmp/ci", None, Some("/tmp/ci"), "true\n"),
        ("both set", Some("1"), Some("/tmp/ci"), "true\n"),
    ];
    for &(name, ci_val, ci_home_val, want) in cases {
        assert_eq!(
            ci::on_ci_from(ci_val.map(OsStr::new), ci_home_val.map(OsStr::new)),
            want == "true\n",
            "tests/support/ci.rs disagrees with testing.onCi() on {name}"
        );
    }
    let run_cases = |mut make_cmd: Box<dyn FnMut() -> Command>, label: &str| {
        for &(name, ci, ci_home, want) in cases {
            let mut cmd = make_cmd();
            cmd.current_dir(&directory).env_remove("CI").env_remove("LSC_CI_HOME");
            if let Some(val) = ci {
                cmd.env("CI", val);
            }
            if let Some(val) = ci_home {
                cmd.env("LSC_CI_HOME", val);
            }
            let out = cmd.output().unwrap();
            assert_eq!(succeeded(out), want, "{label}: {name}");
        }
    };
    let bin_for_native = bin.clone();
    run_cases(Box::new(move || Command::new(&bin_for_native)), "native");
    // In the inherited process environment, `ci::on_ci()` must agree with
    // `testing.onCi()` running in a child that inherits the same environment.
    let inherited = Command::new(&bin).current_dir(&directory).output().unwrap();
    assert_eq!(
        succeeded(inherited) == "true\n",
        ci::on_ci(),
        "ci::on_ci() disagrees with testing.onCi() in the inherited environment"
    );
    if node_available() {
        let script = directory.join("on-ci.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
        let script_for_node = script.clone();
        run_cases(
            Box::new(move || {
                let mut c = Command::new("node");
                c.arg(&script_for_node);
                c
            }),
            "node",
        );
    }
}

/// `tests/support/ci.rs` matches `testing.onCi()` (`lib/testing/ci.lsc`):
/// unset or empty `CI` / `LSC_CI_HOME` is non-CI, and any non-empty value
/// (including non-UTF-8 bytes on Unix) is CI.
#[test]
fn rust_ci_helper_matches_testing_on_ci() {
    assert!(!ci::non_empty(None));
    assert!(!ci::non_empty(Some(OsStr::new(""))));
    assert!(ci::non_empty(Some(OsStr::new("1"))));

    assert!(!ci::on_ci_from(None, None));
    assert!(!ci::on_ci_from(Some(OsStr::new("")), Some(OsStr::new(""))));
    assert!(!ci::on_ci_from(Some(OsStr::new("")), None));
    assert!(!ci::on_ci_from(None, Some(OsStr::new(""))));

    assert!(ci::on_ci_from(Some(OsStr::new("1")), None));
    assert!(ci::on_ci_from(None, Some(OsStr::new("/tmp/ci"))));
    assert!(ci::on_ci_from(Some(OsStr::new("1")), Some(OsStr::new("/tmp/ci"))));
    assert!(ci::on_ci_from(Some(OsStr::new("1")), Some(OsStr::new(""))));
    assert!(ci::on_ci_from(Some(OsStr::new("")), Some(OsStr::new("/tmp/ci"))));

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        assert!(ci::on_ci_from(Some(OsStr::from_bytes(&[0xff])), None));
        assert!(ci::on_ci_from(None, Some(OsStr::from_bytes(&[0xfe]))));
    }
}
