//! Packages, modules and `main`'s exit status on `--target node`
//! (docs/j1-js-backend.md, "Slice 5"). Each program runs natively and on
//! node; standard output, standard error and the exit status must match
//! byte for byte, plain and under `tests/golden_node.rs`'s poisoned prelude.
//! Only the root module's own `pub fn`s are JS exports.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/line_in.rs"]
mod line_in;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use line_in::line_in;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// How much CPU time one run of node may take, or of the shell that runs
/// it. In a full run on a build host, a poisoned node script hung 17 minutes
/// in futex_wait, with no limit at all.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs `command` with no stdin, as `Command::output` does, failing the
/// test if it takes more than `LIMIT` of CPU time, or
/// `cpu_limit::wall_limit` of that by the clock (tests/cpu_limit/).
fn within_limit(command: &mut Command) -> Output {
    let what = format!("{command:?}");
    cpu_limit::run(command.stdin(Stdio::null()), LIMIT).unwrap_or_else(|error| panic!("{what} {error}"))
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh folder for one test's program, which is its own repository's
/// root: lsc names files beside a program's folder from the repository's
/// root, so with the checkout as the root a trace would read
/// `target/tmp/node_packages/<name>/greet/greet.lsc` where these tests
/// expect `greet/greet.lsc` (Nov 25 2026: the
/// parity test failed whenever the checkout was a git repo). A `.git` at
/// the top makes the root the workspace, as the uses-json test already
/// did, and the folder stays under target/, overwritten each run.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_packages").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// both tests poison exactly the same built-ins.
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

/// What `index_poisoned` adds after the poisoned prelude: a getter and a
/// setter at every index 0 to 15 of `Array.prototype` and
/// `Object.prototype`, so a read or write of an index that an array or a
/// tuple does not hold runs one, and poisoned `toSpliced`, `toReversed`
/// and `Array.prototype.constructor`, which the runtime captured at load
/// or never reads. Template literals, not the poisoned `String`, name
/// each index, and indexed loops walk the arrays, whose iterator the
/// prelude poisoned.
const INDEX_POISON: &str = r#"
const $indexProtos = [Array.prototype, Object.prototype];
const $indexNames = ["Array", "Object"];
for (let $k = 0; $k < 16; $k++) {
  for (let $p = 0; $p < 2; $p++) {
    Object.defineProperty($indexProtos[$p], `${$k}`, {
      __proto__: null,
      get: $poisoned(`${$indexNames[$p]}.prototype[${$k}] getter`),
      set: $poisoned(`${$indexNames[$p]}.prototype[${$k}] setter`),
      configurable: true,
    });
  }
}
Object.defineProperty(Array.prototype, "toSpliced", {
  __proto__: null,
  value: $poisoned("Array.prototype.toSpliced"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "toReversed", {
  __proto__: null,
  value: $poisoned("Array.prototype.toReversed"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "constructor", {
  __proto__: null,
  get: $poisoned("Array.prototype.constructor getter"),
  configurable: true,
});
"#;

/// `script` with the poisoned prelude and then `INDEX_POISON`.
fn index_poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("index-poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{INDEX_POISON}\n{after}", poison_prelude())).unwrap();
    out
}

/// Builds `target` (a file or a package directory, relative to `dir`) both
/// ways and checks that node matches native, plain and poisoned. Returns
/// native's output.
fn same_on_node(dir: &Path, target: &str) -> Output {
    let native = lsc(dir, &["run", "--dev", target]);
    let script = dir.join("out.mjs");
    let build =
        lsc(dir, &["build", "--dev", "--target", "node", "--main", target, "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "node build of {target}: {}", text(&build.stderr));
    for script in [script.clone(), poisoned(&script)] {
        let node = within_limit(Command::new("node").arg(&script).current_dir(dir));
        let label = script.display();
        assert_eq!(text(&node.stdout), text(&native.stdout), "{label}: standard output");
        // Native's build prints its warnings on standard error first.
        let native_err = text(&native.stderr);
        let native_err: String =
            native_err.lines().filter(|l| !l.contains(": warning: ")).map(|l| format!("{l}\n")).collect();
        assert_eq!(node.stderr, native_err.as_bytes(), "{label}: standard error");
        assert_eq!(node.status.code(), native.status.code(), "{label}: exit status");
    }
    native
}

const APP_MANIFEST: &str = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"greet\", path: \"../greet\")]
)
";

/// The root module calls a dependency's functions, struct methods and
/// error-returning `pub fn` (the shape of lib/json's `jcs`), a module of
/// the dependency, and two root modules whose linked names collide under a
/// non-injective spelling: `a::b_c` and `a_b::c`.
const APP: &str = "import greet
import a
import a_b

pub fn double(n: int in 0..100) -> int: n * 2

fn main[log]() -> null | greet.Oops:
  print(a.b_c())
  print(a_b.c())
  box = greet.Box(n: 4)
  print(box.twice())
  print(greet.twice(4))
  print(double(5))
  print(greet.risky(2)!)
  print(greet.shout(\"hi\"))
  greet.risky(5)!
  print(\"never\")
  null
";

const GREET: &str = "import util

pub error struct Oops:
  message: str

pub struct Box:
  n: int in 0..100

  fn twice(self) -> int: self.n * 2

pub fn twice(n: int in 0..100) -> int: n * 2

pub fn risky(n: int in 0..10) -> int | Oops:
  if n > 3: return Oops(message: \"too big:\\n\" + n.text())
  n

pub fn shout(s: str) -> str: util.loud(s)
";

fn app(name: &str) -> PathBuf {
    let dir = workspace(
        name,
        &[
            ("app/package.lsc", APP_MANIFEST),
            ("app/main.lsc", APP),
            ("app/a/a.lsc", "pub fn b_c() -> int: 1\n"),
            ("app/a_b/a_b.lsc", "pub fn c() -> int: 2\n"),
            ("greet/package.lsc", "Package(name: \"pacific/greet_kit\", version: \"0.1.0\")\n"),
            ("greet/greet.lsc", GREET),
            ("greet/util/util.lsc", "pub fn loud(s: str) -> str: s + \"!\"\n"),
        ],
    );
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    dir
}

#[test]
fn a_program_of_packages_and_modules_matches_native() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = app("parity");
    // A program build has no exports, so `double` is not `pub` here.
    std::fs::write(dir.join("app/main.lsc"), APP.replace("pub fn double", "fn double")).unwrap();
    let native = same_on_node(&dir, "app");
    assert_eq!(text(&native.stdout), "1\n2\n8\n8\n10\n2\nhi!\n");
    // Native names the error by its linked name (`src/codegen/entry.rs`),
    // and each function of its trace as messages show it (L3.3).
    assert!(
        text(&native.stderr).ends_with(
            "pacific/greet_kit::Oops: too big:\\n5\n  at pacific/greet_kit::risky (greet/greet.lsc:14)\n  \
             at main (main.lsc:16)\n"
        ),
        "{}",
        text(&native.stderr)
    );
    assert_eq!(native.status.code(), Some(1));
}

/// A dependency's `pub fn`s, and a root module's, are internal functions:
/// only the root module's own `pub fn double` is exported, checked, and
/// declared in the `.d.ts`.
#[test]
fn only_the_root_modules_pub_fns_are_exports() {
    let dir = app("exports");
    let script = dir.join("exports.mjs");
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "app", "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let js = std::fs::read_to_string(&script).unwrap();
    let exports: Vec<&str> = js.lines().filter(|l| l.starts_with("export ")).collect();
    // The wrapper has no user name at module scope; the export alias does.
    assert_eq!(exports, ["export { $e_double as double };"]);
    assert!(js.contains("\nfunction $e_double($v_n) {\n"), "the wrapper is `$e_double`");
    assert!(js.contains("$checkInt($v_n, false, 0n, 100n, \"double: n\")"), "the export checks its argument");
    let dts = std::fs::read_to_string(script.with_extension("d.mts")).unwrap();
    assert_eq!(
        dts.lines().filter(|l| !l.starts_with("//")).collect::<Vec<_>>(),
        ["export declare function double(n: bigint): bigint;", "export {};"]
    );
    let linked =
        ["$f_a_mb__c", "$f_a__b_mc", "$f_pacific_sgreet__kit_mBox_dtwice", "$make_pacific_sgreet__kit_mOops"];
    // Only `main` reaches these, and a library build leaves `main` out, and
    // with it what nothing else reaches.
    for name in linked {
        assert!(!js.contains(&format!("function {name}(")), "the library keeps {name}");
    }
    // A program build of the same modules defines each by its linked name.
    std::fs::write(dir.join("app/main.lsc"), APP.replace("pub fn double", "fn double")).unwrap();
    let program = dir.join("program.mjs");
    let build =
        lsc(&dir, &["build", "--dev", "--target", "node", "--main", "app", "-o", program.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let js = std::fs::read_to_string(&program).unwrap();
    for name in linked {
        assert!(js.contains(&format!("function {name}(")), "{name} is defined");
    }
}

/// A root export whose signature names another module's type has no `.d.ts`
/// name or boundary check for it: a compile error that names the type.
#[test]
fn exporting_another_modules_type_is_a_named_error() {
    let dir = app("foreign-type");
    let main = format!("{APP}\npub fn boxed(n: int in 0..100) -> greet.Box: greet.Box(n: n)\n");
    std::fs::write(dir.join("app/main.lsc"), main).unwrap();
    let script = dir.join("boxed.mjs");
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "app", "-o", script.to_str().unwrap()]);
    assert!(!build.status.success());
    let err = text(&build.stderr);
    assert!(
        err.trim_end()
            .ends_with("exporting a `greet.Box` value from another module: not yet on the node target"),
        "{err}"
    );
}

/// `main`'s result becomes the exit status as native's: an error struct
/// with a `message: String` writes `Name: message` with control bytes
/// escaped, one without writes `Name`, an int is the status, and `null` is 0.
#[test]
fn main_results_match_native_status_and_standard_error() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let programs: &[(&str, &str, i32)] = &[
        (
            "message",
            "error struct Bad:\n  message: str\n\nfn main[log]() -> null | Bad:\n  print(\"out\")\n  Bad(message: \"a\\tb\\nc \\\\ \\u{1b}[0m\\u{7f}\\u{0} \u{e9}\u{1F600}\")\n",
            1,
        ),
        (
            "no-message",
            "error struct Halt:\n  code: int in 0..9\n\nfn main() -> null | Halt:\n  Halt(code: 4)\n",
            1,
        ),
        (
            "number-message",
            "error struct Odd:\n  message: int in 0..9\n\nfn main() -> null | Odd:\n  Odd(message: 4)\n",
            1,
        ),
        ("status", "fn main() -> int in 0..255:\n  42\n", 42),
        ("zero", "fn main() -> int in 0..255:\n  0\n", 0),
        ("null", "fn main() -> null:\n  null\n", 0),
        (
            "waiting-error",
            "error struct Bad:\n  message: str\n\nfn one() -> int: 1\n\nfn main[log, task]() -> null | Bad:\n  results = [task one()].await\n  print(results.get(0) ?: 0)\n  Bad(message: \"after a wait\")\n",
            1,
        ),
        (
            "waiting-status",
            "fn one() -> int in 0..9: 1\n\nfn main[task]() -> int in 0..255:\n  results = [task one()].await\n  n = results.get(0) ?: 0\n  n + 40\n",
            41,
        ),
        (
            "union",
            "error struct Bad:\n  message: str\n\nfn pick(n: int in 0..9) -> int in 0..255 | Bad | null:\n  if n == 1: return null\n  if n == 2: return Bad(message: \"two\")\n  n\n\nfn main() -> int in 0..255 | Bad | null:\n  pick(2)\n",
            1,
        ),
    ];
    for (name, source, status) in programs {
        let file = format!("{name}.lsc");
        let dir = workspace(&format!("main-{name}"), &[(&file, source)]);
        let native = same_on_node(&dir, &file);
        assert_eq!(native.status.code(), Some(*status), "{name}: {}", text(&native.stderr));
    }
}

/// `main` returns an error or an int while a service it made still runs
/// (slice T2 closes services when `$mainFrame` ends, after `$mainResult`).
/// Standard output, standard error and the status match native, plain and
/// poisoned. A copy of the error program that prints 20,000 lines first
/// also runs, plain, with both streams on one pipe that a slow reader
/// drains: native's `Bad: done` and its trace come after every line of
/// output, and so must node's, although node may still hold output for the
/// full pipe when `main` returns. Before `$mainError` waited for standard
/// output to drain, node wrote `Bad: done` before the held output.
#[test]
fn main_results_with_live_services_keep_natives_order() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let service = "service Echo:\n  let calls: int in 0..1000 = 0\n\n  fn echo(n: int in 0..100) -> int in 0..100:\n    if calls < 1000: now calls = calls + 1\n    n\n\n";
    let error = |lines: u32| {
        format!(
            "error struct Bad:\n  message: str\n\n{service}fn main[log]() -> null | Bad:\n  e = Echo()\n  r <= e.echo(1)\n  let i = 0\n  while i < {lines}:\n    now i = i + 1\n    print(\"line of output \" + i.text())\n  print(\"main got \" + r.text())\n  Bad(message: \"done\")\n"
        )
    };
    let status = format!(
        "{service}fn main[log]() -> int in 0..255:\n  e = Echo()\n  r <= e.echo(2)\n  print(\"main got \" + r.text())\n  r + 40\n"
    );
    let dir = workspace(
        "main-services",
        &[("error.lsc", &error(20)), ("flood.lsc", &error(20000)), ("status.lsc", &status)],
    );
    let native = same_on_node(&dir, "error.lsc");
    assert_eq!(native.status.code(), Some(1));
    assert_eq!(text(&native.stderr), "Bad: done\n  at main (error.lsc:19)\n");
    let native = same_on_node(&dir, "status.lsc");
    assert_eq!(native.status.code(), Some(42));
    assert_eq!(text(&native.stdout), "main got 2\n");

    let exe = dir.join("flood-native");
    let build = lsc(&dir, &["build", "--dev", "flood.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let script = dir.join("flood.mjs");
    let build = lsc(
        &dir,
        &["build", "--dev", "--target", "node", "--main", "flood.lsc", "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    let one_pipe = |cmd: String| {
        let out = within_limit(Command::new("sh").arg("-c").arg(format!("({cmd}) 2>&1 | (sleep 1; cat)")));
        text(&out.stdout)
    };
    let expected = one_pipe(format!("'{}'", exe.display()));
    assert!(
        expected.ends_with("line of output 20000\nmain got 1\nBad: done\n  at main (flood.lsc:19)\n"),
        "native: {}",
        &expected[expected.len() - 80..]
    );
    // Plain only: once a pipe is full, node's own `Writable` buffers the
    // write with `Array.prototype.push`, which the poisoned prelude
    // poisons, so a poisoned run cannot buffer output at all.
    let got = one_pipe(format!("node '{}'", script.display()));
    assert!(got == expected, "node: {}", &got[got.len().saturating_sub(80)..]);
}

/// lib/json's own tests on node: they build as a program and pass as they
/// do natively, plain and poisoned.
#[test]
fn lib_json_tests_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json/tests");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_packages").join("json-tests.mjs");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let build =
        lsc(&tests, &["build", "--dev", "--target", "node", "--main", ".", "-o", out.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    for script in [out.clone(), poisoned(&out)] {
        let run = within_limit(Command::new("node").arg(&script));
        assert_eq!(text(&run.stdout), "json cases passed\n", "{}", text(&run.stderr));
        assert_eq!(run.status.code(), Some(0));
    }
}

/// A capability-free program that imports lib/json: `main` bubbles a
/// `json.JsonError` out, so the error line and status are native's.
#[test]
fn a_capability_free_program_imports_lib_json() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let json = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    let manifest = format!(
        "Package(\n  name: \"pacific/uses_json\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"json\", path: \"{}\")]\n)\n",
        json.display()
    );
    let main = "import json\n\nfn main() -> int in 0..255 | json.JsonError:\n  doc = json.parse(\"[1, 2, 3]\")!\n  if doc.len(0) != 3: return 2\n  json.parse(\"[1,]\")!\n  0\n";
    let dir = workspace("uses-json", &[("app/package.lsc", &manifest), ("app/main.lsc", main)]);
    // A repository's root above the app, which lib/json is outside of, so
    // the trace names it by its real path, wherever target/ is (amended Nov 25 2026).
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    let script = dir.join("probe.mjs");
    let build =
        lsc(&dir, &["build", "--dev", "--target", "node", "--main", "app", "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let native = same_on_node(&dir, "app");
    assert_eq!(native.status.code(), Some(1));
    // `JsonError`'s `path` (S1-21) is a field `main`'s error prints too,
    // and its trace names the dependency's file by its path (L3.3), at the
    // line read from parse.lsc, since a docstring above `jsonPlaced` moves it.
    let parse = std::fs::read_to_string(json.join("parse.lsc")).unwrap();
    let line = line_in(&parse, "fn jsonPlaced(", "  JsonError(");
    assert_eq!(
        text(&native.stderr),
        format!(
            "lsc/json::JsonError: expected a JSON value\n  at: 3\n  path: $[1]\n  \
             at lsc/json::jsonPlaced ({}/parse.lsc:{line})\n  at main (main.lsc:6)\n",
            std::fs::canonicalize(&json).unwrap().display()
        )
    );
}

/// A library build (the default) never runs `main`: whatever `main` would
/// return, a host that imports it sees no standard error and keeps its own
/// exit status. A `null` or `0` result must not clobber a status the host
/// set before the import.
#[test]
fn an_imported_librarys_main_never_touches_the_hosts_stderr_or_status() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let lib = "pub fn double(n: int in 0..100) -> int: n * 2\n\n";
    let host = "process.exitCode = 3;\nconst m = await import(\"./lib.mjs\");\nprocess.stdout.write(\"host \" + process.exitCode + \" \" + m.double(2n) + \"\\n\");\n";
    for (name, main) in MAINS {
        let source = format!("{lib}{main}");
        let dir = workspace(&format!("imported-{name}"), &[("lib.lsc", &source), ("host.mjs", host)]);
        let script = dir.join("lib.mjs");
        let build =
            lsc(&dir, &["build", "--dev", "--target", "node", "lib.lsc", "-o", script.to_str().unwrap()]);
        assert!(build.status.success(), "{name}: {}", text(&build.stderr));
        let js = std::fs::read_to_string(&script).unwrap();
        // The capability name `log.stderr` is in every library's runtime
        // (`caps`, docs/j1-js-backend.md "Capabilities across a library
        // export"); any other `stderr` would be the process's.
        let js = js.replace("log.stderr", "log.<err>");
        for absent in ["$mainResult", "$mainStatus", "$mainError", "exitCode", "stderr"] {
            assert!(!js.contains(absent), "{name}: the library build contains `{absent}`");
        }
        let run = within_limit(Command::new("node").arg("host.mjs").current_dir(&dir));
        assert_eq!(text(&run.stdout), "host 3 4\n", "{name}: {}", text(&run.stderr));
        assert_eq!(text(&run.stderr), "", "{name}: no standard error from the library");
        assert_eq!(run.status.code(), Some(3), "{name}: the host keeps its exit status");
    }
}

/// `main` results for the library and worker tests.
const MAINS: &[(&str, &str)] = &[
    (
        "error",
        "error struct Bad:\n  message: str\n\nfn main() -> null | Bad:\n  Bad(message: \"main ran\")\n",
    ),
    ("null", "fn main() -> null:\n  null\n"),
    ("zero", "fn main() -> int in 0..255:\n  0\n"),
    ("status", "fn main() -> int in 0..255:\n  42\n"),
];

/// A program build (`--main`) run in a worker thread is not armed
/// (`isMainThread` is false), so `main` does not run: its result never
/// reaches standard error or an exit status. The worker ends with the
/// refusal's own status 1, and the host that started it keeps status 3.
#[test]
fn a_program_in_a_worker_never_sets_the_hosts_status() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let host = "import { Worker } from \"node:worker_threads\";\nprocess.exitCode = 3;\nconst w = new Worker(new URL(\"./program.mjs\", import.meta.url));\nw.on(\"exit\", (code) => process.stdout.write(\"worker \" + code + \" host \" + process.exitCode + \"\\n\"));\n";
    for (name, main) in MAINS {
        let dir = workspace(&format!("worker-{name}"), &[("program.lsc", main), ("host.mjs", host)]);
        let script = dir.join("program.mjs");
        let build = lsc(
            &dir,
            &["build", "--dev", "--target", "node", "--main", "program.lsc", "-o", script.to_str().unwrap()],
        );
        assert!(build.status.success(), "{name}: {}", text(&build.stderr));
        // As the process entry, the program does set the status, as native.
        let entry = within_limit(Command::new("node").arg(&script).current_dir(&dir));
        let native = lsc(&dir, &["run", "--dev", "program.lsc"]);
        assert_eq!(entry.status.code(), native.status.code(), "{name}: entry status");
        assert_eq!(entry.stderr, native.stderr, "{name}: entry standard error");
        let run = within_limit(Command::new("node").arg("host.mjs").current_dir(&dir));
        assert_eq!(text(&run.stdout), "worker 1 host 3\n", "{name}: {}", text(&run.stderr));
        assert_eq!(
            text(&run.stderr),
            "lsc: this program must be the process entry on the main thread\n",
            "{name}: only the refusal line, never `main`'s result"
        );
        assert_eq!(run.status.code(), Some(3), "{name}: the host keeps its exit status");
    }
}

/// Exports named after the globals the runtime captures. Each wrapper is
/// `$e_<name>` at module scope, exported under its LightScript name, so no
/// user name shadows `Math`, `process` or `undefined` for the runtime. A
/// host imports the library build and calls every export, and `probe`,
/// which exercises float math, strings, `Bytes` (`DataView`, `Uint8Array`),
/// lists and `.bits()`; the lines must match a native `main` that makes
/// the same calls.
#[test]
fn exports_named_after_runtime_globals_shadow_nothing() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let names = [
        "Math",
        "process",
        "Object",
        "Reflect",
        "globalThis",
        "Array",
        "DataView",
        "Uint8Array",
        "undefined",
    ];
    let mut exports = String::new();
    for (i, name) in names.iter().enumerate() {
        exports += &format!("pub fn {name}(n: int in 0..100) -> int: n + {i}\n\n");
    }
    exports += "pub fn probe() -> str:\n  x = 2.5\n  b = Bytes.fromU32Be(uint32(258))\n  r = (x * x).floor().text() + \" \" + (\"ab\" + \"cd\") + \" \" + b.hex() + \" \" + [3, 1, 2].length().text() + \" \" + 1.5.bits().text()\n  r\n";
    let mut main = String::from("\nfn main[log]():\n");
    for name in names {
        main += &format!("  print({name}(1))\n");
    }
    main += "  print(probe())\n";
    let dir = workspace(
        "global-names",
        &[
            ("globals.lsc", &format!("{exports}{main}")),
            ("lib.lsc", &format!("{exports}\nfn main() -> null:\n  null\n")),
        ],
    );
    let native = lsc(&dir, &["run", "--dev", "globals.lsc"]);
    assert!(native.status.success(), "{}", text(&native.stderr));
    let script = dir.join("lib.mjs");
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "lib.lsc", "-o", script.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let mut host = String::from("const m = await import(\"./lib.mjs\");\n");
    for name in names {
        host += &format!("process.stdout.write(m[\"{name}\"](1n) + \"\\n\");\n");
    }
    host += "process.stdout.write(m.probe() + \"\\n\");\n";
    std::fs::write(dir.join("host.mjs"), &host).unwrap();
    let run = within_limit(Command::new("node").arg("host.mjs").current_dir(&dir));
    assert_eq!(text(&run.stdout), text(&native.stdout), "{}", text(&run.stderr));
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    // `String` is a built-in name, so no function can take it, on either
    // target.
    let string = workspace("global-string", &[("s.lsc", "pub fn String() -> int: 1\n")]);
    let refused = lsc(&string, &["build", "--dev", "--target", "node", "s.lsc", "-o", "s.mjs"]);
    assert!(
        text(&refused.stderr).contains("`String` is a built-in name, so your `fn String` cannot take it"),
        "{}",
        text(&refused.stderr)
    );
}

/// An export named `then` would make the module namespace a thenable, so
/// `await import()` would call it: it is a compile error. An export named
/// with a JS reserved word is an `export { $e_delete as delete }` alias,
/// which a host reaches as `m.delete`.
#[test]
fn a_then_export_is_refused_and_reserved_words_are_aliases() {
    let dir = workspace(
        "then-export",
        &[
            ("then.lsc", "pub fn then(n: int in 0..9) -> int: n\n\nfn main() -> null:\n  null\n"),
            ("delete.lsc", "pub fn delete(n: int in 0..9) -> int: n + 1\n\nfn main() -> null:\n  null\n"),
        ],
    );
    let refused = lsc(&dir, &["build", "--dev", "--target", "node", "then.lsc", "-o", "then.mjs"]);
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr)
            .contains("`pub fn then` cannot be a node export: `await import()` would call it"),
        "{}",
        text(&refused.stderr)
    );
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "delete.lsc", "-o", "delete.mjs"]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let dts = std::fs::read_to_string(dir.join("delete.d.mts")).unwrap();
    assert!(
        dts.contains("declare function $e_delete(n: bigint): bigint;\nexport { $e_delete as delete };\n"),
        "{dts}"
    );
    if !node_available() {
        return;
    }
    std::fs::write(
        dir.join("host.mjs"),
        "const m = await import(\"./delete.mjs\");\nprocess.stdout.write(m.delete(2n) + \"\\n\");\n",
    )
    .unwrap();
    let run = within_limit(Command::new("node").arg("host.mjs").current_dir(&dir));
    assert_eq!(text(&run.stdout), "3\n", "{}", text(&run.stderr));
}

/// Pins where `.bits()` of a signaling NaN differs from native
/// (docs/j1-js-backend.md, "Slice 5", float `.bits()`). Native keeps every
/// payload. On node:
/// 1. a float32 signaling NaN comes back quiet: V8 sets the quiet bit when
///    it widens a float32 to the float64 that every JS number is, so
///    `0x7f800001` reads back as `0x7fc00001`;
/// 2. a float64 signaling NaN keeps its payload through `fromBits`, a call,
///    a struct field and a `Bytes` codec (typed-array stores, never an
///    argument array);
/// 3. a float64 NaN stored in a `List` is V8's canonical NaN
///    (`0x7ff8000000000000`): a JS array of doubles does not keep payloads.
///
/// A change on either side fails here, so the documented gap stays true.
#[test]
fn signaling_nan_bits_differ_from_native_only_where_documented() {
    signaling_nan_bits("snan", "", "");
}

/// The same, after V8 optimizes the float64 `.bits()` and `Bytes` paths
/// (`WARM64`, 200,000 iterations): an argument array canonicalizes a NaN
/// only in optimized code.
#[test]
fn signaling_nan_bits_differ_from_native_only_where_documented_warm() {
    signaling_nan_bits("snan-warm", WARM64, "  if warm64() != 0: print(9)\n");
}

fn signaling_nan_bits(name: &str, before: &str, first: &str) {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let body = "  print(float32.fromBits(0x7F800001).bits())\n  print(float32.fromBits(0x7FC00001).bits())\n  x = float64.fromBits(0x7FF0000000000001)\n  print(x.bits())\n  print(id(x).bits())\n  print(Box(v: x).v.bits())\n  mut b = Bytes.withCapacity(8)\n  now b.pushF64Be(x)\n  print((b.f64Be(0) ?: 0.0).bits())\n  xs = [x]\n  print((xs.get(0) ?: 0.0).bits())\n";
    // The List helpers that build a new list from a copy (`toSpliced`,
    // `toReversed`) write each NaN again, as `$listSet` writes one, so
    // each element is the canonical NaN, as the copy of `[x]` above is.
    let helpers = "  print(([x].take(1).get(0) ?: 0.0).bits())\n  print(([x].drop(0).get(0) ?: 0.0).bits())\n  print(([x].reversed().get(0) ?: 0.0).bits())\n  print(([x].map(v => v).get(0) ?: 0.0).bits())\n  print(([x].concat([x]).get(0) ?: 0.0).bits())\n  print(([x].concat([x]).get(1) ?: 0.0).bits())\n  print(([x, x].slice(1)?.get(0) ?: 0.0).bits())\n  print(([x, x].slice(0, 1)?.get(0) ?: 0.0).bits())\n  print(([x, x, x].slice(1, 2)?.get(0) ?: 0.0).bits())\n";
    let body = format!("{body}{helpers}");
    let source = format!(
        "{before}struct Box:\n  v: float64\n\nfn id(x: float64) -> float64: x\n\nfn main[log]():\n{first}{body}"
    );
    let dir = workspace(name, &[("snan.lsc", &source)]);
    let native = lsc(&dir, &["run", "--dev", "snan.lsc"]);
    assert!(native.status.success(), "{}", text(&native.stderr));
    let node = lsc(&dir, &["run", "--dev", "--target", "node", "snan.lsc"]);
    assert!(node.status.success(), "{}", text(&node.stderr));
    let f32_signaling = format!("{}", 0x7F80_0001u32);
    let f32_quieted = format!("{}", 0x7FC0_0001u32);
    let f64_signaling = format!("{}", 0x7FF0_0000_0000_0001u64);
    let f64_canonical = format!("{}", 0x7FF8_0000_0000_0000u64);
    let native_lines = [
        &f32_signaling,
        &f32_quieted,
        &f64_signaling,
        &f64_signaling,
        &f64_signaling,
        &f64_signaling,
        &f64_signaling,
    ];
    let node_lines = [
        &f32_quieted,
        &f32_quieted,
        &f64_signaling,
        &f64_signaling,
        &f64_signaling,
        &f64_signaling,
        &f64_canonical,
    ];
    let helpers = helpers.lines().count();
    let native_lines: Vec<&String> =
        native_lines.into_iter().chain(std::iter::repeat_n(&f64_signaling, helpers)).collect();
    let node_lines: Vec<&String> =
        node_lines.into_iter().chain(std::iter::repeat_n(&f64_canonical, helpers)).collect();
    assert_eq!(text(&native.stdout).lines().collect::<Vec<_>>(), native_lines, "native");
    assert_eq!(text(&node.stdout).lines().collect::<Vec<_>>(), node_lines, "node");
}

/// Every List helper the runtime has, and `Map(pairs)`, `Set(xs)` and
/// `Bytes(xs)`, on lists of up to 10 elements.
const LIST_HELPERS: &str = "fn main[log]():
  xs: List<int in 0..100> = [5, 3, 9, 1, 7]
  ws = [\"a\", \"b\", \"c\", \"d\"]
  fs: List<float64> = [1.5, 2.5, 0.25]
  print(xs.filter(x => x > 3))
  print(xs.find(x => x > 6))
  print(xs.findIndex(x => x == 9))
  print(xs.any(x => x == 1))
  print(xs.all(x => x > 0))
  print(xs.count(x => x % 2 == 1))
  print(xs.last())
  print(ws.join(\"-\"))
  print(xs.fold(0, (a, x) => a.add(x, saturate)))
  print(xs.sum())
  print(fs.sum())
  print(xs.min())
  print(xs.max())
  print(xs.enumerate())
  print(xs.zip(ws))
  print(ws.zip(xs))
  print(xs.reversed())
  print(xs.take(2))
  print(xs.drop(2))
  print(xs.take(9))
  print(xs.drop(9))
  print(xs.repeat(2))
  print(xs.slice(0, 2))
  print(xs.slice(1, 3))
  print(xs.slice(3))
  print(xs.slice(0))
  print(xs.slice(4, 9))
  print(xs.concat([2, 4]))
  print(xs.map(x => x * 2))
  print(fs.map(x => x * 2.0))
  mut ys = xs
  now ys.insert(0, 4)
  now ys.insert(3, 8)
  now ys.insert(ys.length(), 2)
  print(ys)
  if ys.length() > 1: print(now ys.remove(1))
  print(now ys.pop())
  print(ys)
  print(Map([(\"a\", 1), (\"b\", 2), (\"a\", 3)]))
  print(Set([\"b\", \"a\", \"b\"]).length())
  print(Map([((\"x\", 1), 1), ((\"y\", 2), 2), ((\"x\", 1), 3)]).length())
  small: List<uint8> = [1, 2, 255]
  print(Bytes(small).hex())
  print(xs)
";

/// The List helpers read a list the runtime made with a plain `arr[i]`,
/// and build a new list from one `toSpliced` or `toReversed` copy
/// (jsgen-runtime.js, "Reading a list this runtime made"). Each prints
/// what native prints, plain and poisoned, and under `INDEX_POISON` too:
/// a getter and a setter at each index of `Array.prototype` and
/// `Object.prototype` that the lists use, and `toSpliced` and `toReversed`
/// poisoned after the runtime captured them. A read or write that reached
/// a prototype, or a call of the patched copies, would throw its poison.
#[test]
fn list_helpers_run_no_prototype_code_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = workspace("list-helpers", &[("helpers.lsc", LIST_HELPERS)]);
    let native = same_on_node(&dir, "helpers.lsc");
    let expected = text(&native.stdout);
    for line in
        ["[(0, 5), (1, 3), (2, 9), (3, 1), (4, 7)]", "[7, 1, 9, 3, 5]", "[1, 7]", "[4, 3, 8, 9, 1, 7]"]
    {
        assert!(expected.lines().any(|l| l == line), "native printed no `{line}`:\n{expected}");
    }
    let tampered = index_poisoned(&dir.join("out.mjs"));
    let run = within_limit(Command::new("node").arg(&tampered).current_dir(&dir));
    assert_eq!(text(&run.stdout), expected, "{}", text(&run.stderr));
    assert_eq!(text(&run.stderr), "");
    assert_eq!(run.status.code(), Some(0));
}

/// Each runtime helper that builds a list with `$madePush`: the `String`
/// methods that return a list, `graphemes`, `Map`'s `keys`, `values` and
/// `entries` with `String` and with tuple keys, a `Set`'s list (its map's
/// keys), and `Bytes.split`. Every string a list holds carries a snowman,
/// and `codePoints` lists the snowman's own code point: the marks
/// `CHAIN_POISON` looks for, with tuples and `Bytes` values.
const MADE_LISTS: &str = "fn main[log]():
  print(\"☃a,☃b,☃c\".split(\",\"))
  print(\"☃a,☃b,☃c\".split(\",\", limit: 2))
  print(\"☃é\".chars())
  print(\"☃é\".codePoints())
  print(\"☃one\\n☃two\\n\".lines())
  print(\" ☃a  ☃b \".fields())
  print(\"☃Zoë\".graphemes())
  m = Map([(\"☃a\", \"☃1\"), (\"☃b\", \"☃2\")])
  print(m.keys())
  print(m.values())
  print(m.entries())
  t = Map([((\"☃x\", 1), \"☃3\"), ((\"☃y\", 2), \"☃4\")])
  print(t.keys())
  print(t.values())
  print(t.entries())
  print(Set([\"☃b\", \"☃a\", \"☃b\"]).toList())
  print(Set([(\"☃b\", 1), (\"☃a\", 2)]).toList())
  whole: List<uint8> = [1, 0, 2, 0, 3]
  sep: List<uint8> = [0]
  print(Bytes(whole).split(Bytes(sep)).map(b => b.hex()))
  none: List<uint8> = []
  print(Bytes(whole).split(Bytes(none)).length())
";

/// What `chain_poisoned` adds after the runtime is ready: a proxy as
/// `Array.prototype`'s prototype, whose `set` trap throws for a value
/// `MADE_LISTS`'s lists hold (a string with its snowman, the snowman's code
/// point, or a frozen object whose prototype chain is one object or none
/// long, as a tuple's and a `Bytes` value's are) and passes any other write
/// on. A helper that appended with a plain `out[k] = v` once the chain is
/// no longer plain would reach the trap: `$madePush` must send each append
/// to `$listSet`, whose `$listSetSlow` defines the index on the list
/// itself.
const CHAIN_POISON: &str = r#"
const $chainSet = Reflect.set;
const $chainProto = Object.getPrototypeOf;
const $chainFrozen = Object.isFrozen;
const $chainMarked = (v) =>
  (typeof v === "string" && v.includes("☃")) ||
  v === 0x2603 ||
  (typeof v === "object" && v !== null && $chainFrozen(v) &&
    ($chainProto(v) === null || $chainProto($chainProto(v)) === null));
Object.setPrototypeOf(Array.prototype, new Proxy(Object.prototype, {
  __proto__: null,
  set(target, key, value, receiver) {
    if ($chainMarked(value)) throw new Error(`poisoned: a write of ${String(key)} through Array.prototype's prototype`);
    return $chainSet(target, key, value, receiver);
  },
}));
"#;

/// `script` with `CHAIN_POISON` after the runtime-ready marker.
fn chain_poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("chain-poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{CHAIN_POISON}\n{after}")).unwrap();
    out
}

/// The helpers that append to their own new list with `$madePush`
/// (jsgen-runtime.js) print what native prints, plain and poisoned, under
/// `INDEX_POISON`, where each append's `k in $ArrayProto` sends it to
/// `$listSet`, and under `CHAIN_POISON`, where the chain check each helper
/// makes once before its loop does.
#[test]
fn made_list_helpers_keep_their_checks_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = workspace("made-lists", &[("made.lsc", MADE_LISTS)]);
    let native = same_on_node(&dir, "made.lsc");
    let expected = text(&native.stdout);
    for line in ["[\"☃a\", \"☃b\", \"☃c\"]", "[\"01\", \"02\", \"03\"]"] {
        assert!(expected.lines().any(|l| l == line), "native printed no `{line}`:\n{expected}");
    }
    for tampered in [index_poisoned(&dir.join("out.mjs")), chain_poisoned(&dir.join("out.mjs"))] {
        let run = within_limit(Command::new("node").arg(&tampered).current_dir(&dir));
        let label = tampered.display();
        assert_eq!(text(&run.stdout), expected, "{label}: {}", text(&run.stderr));
        assert_eq!(text(&run.stderr), "", "{label}");
        assert_eq!(run.status.code(), Some(0), "{label}");
    }
}

/// A module that reads a float32 from `Bytes` and no int carries the
/// narrow read, `$bytesReadNarrow`, and no `$bytesReadInt`:
/// `$bytesReadFloat` once called `$bytesReadInt` for 4 bytes, so the
/// shaker kept it. The value read back is the one pushed.
#[test]
fn a_float_read_carries_no_int_read() {
    let source = "fn main():\n  y = float32.fromBits(0x3FC00000)\n  mut b = Bytes.withCapacity(4)\n  \
                  now b.pushF32Le(y)\n  print((b.f32Le(0) ?: y).bits())\n";
    let dir = workspace("float-read", &[("float.lsc", source)]);
    let script = dir.join("float.mjs");
    let build = lsc(
        &dir,
        &["build", "--dev", "--target", "node", "--main", "float.lsc", "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    let js = std::fs::read_to_string(&script).unwrap();
    assert!(js.contains("function $bytesReadFloat("), "no float read in the module");
    assert!(js.contains("function $bytesReadNarrow("), "no narrow read in the module");
    assert!(!js.contains("function $bytesReadInt("), "a float read carried `$bytesReadInt`");
    if !node_available() {
        eprintln!("skipping the node run: `node` does not run here");
        return;
    }
    let node = within_limit(Command::new("node").arg(&script).current_dir(&dir));
    assert!(node.status.success(), "{}", text(&node.stderr));
    assert_eq!(text(&node.stdout), format!("{}\n", 0x3FC0_0000u32));
}

/// Runs the float64 `.bits()` and `Bytes` codec paths 200,000 times, so
/// that V8 optimizes them.
const WARM64: &str = "fn warm64() -> int:\n  let i = 0\n  let hits = 0\n  while i < 200000:\n    now i = i + 1\n    if (1.5 * 3.0).bits() == 0: now hits = 1\n    mut b = Bytes.withCapacity(8)\n    now b.pushF64Be(4.5)\n    if (b.f64Be(0) ?: 0.0).bits() == 0: now hits = 1\n  hits\n\n";

/// The float32 paths, 200,000 times.
const WARM32: &str = "fn warm32() -> int:\n  let i = 0\n  let hits = 0\n  while i < 200000:\n    now i = i + 1\n    y = float32.fromBits(0x3FC00000)\n    if y.bits() == 0: now hits = 1\n    mut b = Bytes.withCapacity(4)\n    now b.pushF32Le(y)\n    if (b.f32Le(0) ?: y).bits() == 0: now hits = 1\n  hits\n\n";

/// Float32 NaN payloads after V8 optimizes the float paths
/// (docs/j1-js-backend.md, "Slice 5", float `.bits()`). The same float32
/// lines run after the float64 paths are warm, then again after the
/// float32 paths are warm. Every line matches native except a float32
/// signaling NaN (`0x7f800001`), which node reads back quiet
/// (`0x7fc00001`). With the old `DataView` calls through `$apply`, the
/// first block printed `2143289344` for `0x7fc00001` and `0x7fc0beef`.
#[test]
fn float32_nan_payloads_survive_optimized_code() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let lines = "fn wire(v: float32) -> str:\n  mut c = Bytes.withCapacity(8)\n  now c.pushF32Le(v)\n  now c.pushF32Be(v)\n  c.hex()\n\nfn lines[log]():\n  print(float32.fromBits(0x7FC00001).bits())\n  print(float32.fromBits(0x7FC0BEEF).bits())\n  print(float32.fromBits(0xFFFFFFFF).bits())\n  print(float32.fromBits(0x7F800001).bits())\n  print(wire(float32.fromBits(0x7FC0BEEF)))\n  print(wire(float32.fromBits(0xFFFFFFFF)))\n  print(wire(float32.fromBits(0x7FC00001)))\n  mut d = Bytes.withCapacity(4)\n  now d.pushF32Be(float32.fromBits(0x7FC0BEEF))\n  print((d.f32Be(0) ?: 0.0).bits())\n\n";
    let main = "fn main[log]():\n  print(warm64())\n  lines()\n  print(warm32())\n  lines()\n";
    let source = format!("{WARM64}{WARM32}{lines}{main}");
    let dir = workspace("f32-warm", &[("warm.lsc", &source)]);
    let native = lsc(&dir, &["run", "--dev", "warm.lsc"]);
    assert!(native.status.success(), "{}", text(&native.stderr));
    let block = |signaling: u32| {
        vec![
            "0".to_string(),
            format!("{}", 0x7FC0_0001u32),
            format!("{}", 0x7FC0_BEEFu32),
            format!("{}", 0xFFFF_FFFFu32),
            format!("{signaling}"),
            "efbec07f7fc0beef".to_string(),
            "ffffffffffffffff".to_string(),
            "0100c07f7fc00001".to_string(),
            format!("{}", 0x7FC0_BEEFu32),
        ]
    };
    let native_lines = [block(0x7F80_0001), block(0x7F80_0001)].concat();
    let node_lines = [block(0x7FC0_0001), block(0x7FC0_0001)].concat();
    assert_eq!(text(&native.stdout).lines().collect::<Vec<_>>(), native_lines, "native");
    let script = dir.join("warm.mjs");
    let build = lsc(
        &dir,
        &["build", "--dev", "--target", "node", "--main", "warm.lsc", "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    for script in [script.clone(), poisoned(&script)] {
        let node = within_limit(Command::new("node").arg(&script).current_dir(&dir));
        assert!(node.status.success(), "{}: {}", script.display(), text(&node.stderr));
        assert_eq!(text(&node.stdout).lines().collect::<Vec<_>>(), node_lines, "{}", script.display());
    }
}

/// Channels and services cannot cross a library export (slice T2, until
/// T5), also when they come from another package. A dependency with a
/// `pub service` and a `pub fn` that returns a `Channel`:
/// 1. the root may use both internally, in a library or a program build;
///    a dependency's `pub service` is not an export of the root;
/// 2. a root `pub fn` that passes the dependency's channel or service on
///    is refused at the library boundary, by name.
#[test]
fn another_packages_channels_and_services_stay_behind_the_boundary() {
    let dep = "pub service Counter:\n  let count: int in 0..1000 = 0\n\n  fn bump() -> int:\n    k = count\n    if k <= 998: now count = k + 1\n    count\n\npub fn pipe() -> Channel<int in 0..9>:\n  Channel<int in 0..9>(capacity: 1)\n";
    let manifest = "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, task]\n  deps: [Dep(name: \"kit\", path: \"../kit\")]\n)\n";
    let inner = "import kit\n\npub fn one() -> int: 1\n\nfn main[log, task]():\n  c = kit.Counter()\n  n <= c.bump()\n  print(n)\n  ch = kit.pipe()\n  _ <= ch.send(3)\n  v <= ch.receive()\n  print(v ?: 0)\n";
    let refused: &[(&str, &str, &str)] = &[
        ("channel", "pub fn relay() -> Channel<int in 0..9>: kit.pipe()\n", "exporting a `Channel<"),
        (
            "service",
            "pub fn counter[task]() -> kit.Counter: kit.Counter()\n",
            "exporting a `kit.Counter` value",
        ),
    ];
    let files = |main: &str| {
        vec![
            ("app/package.lsc".to_string(), manifest.to_string()),
            ("app/main.lsc".to_string(), main.to_string()),
            (
                "kit/package.lsc".to_string(),
                "Package(name: \"pacific/kit\", version: \"0.1.0\")\n".to_string(),
            ),
            ("kit/kit.lsc".to_string(), dep.to_string()),
        ]
    };
    let build = |name: &str, main: &str, args: &[&str]| {
        let owned = files(main);
        let refs: Vec<(&str, &str)> = owned.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect();
        let dir = workspace(name, &refs);
        let lock = lsc(&dir, &["pkg", "lock", "app"]);
        assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
        let out = dir.join("out.mjs");
        let mut all = vec!["build", "--dev", "--target", "node"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["app", "-o", out.to_str().unwrap()]);
        lsc(&dir, &all)
    };
    let library = build("kit-library", inner, &[]);
    assert!(library.status.success(), "library: {}", text(&library.stderr));
    let program = build("kit-program", &inner.replace("pub fn one", "fn one"), &["--main"]);
    assert!(program.status.success(), "program: {}", text(&program.stderr));
    for (name, export, message) in refused {
        let out = build(&format!("kit-{name}"), &format!("{inner}\n{export}"), &[]);
        assert!(!out.status.success(), "{name}: the export built");
        let err = text(&out.stderr);
        assert!(
            err.contains(message) && err.trim_end().ends_with("not yet on the node target"),
            "{name}: {err}"
        );
    }
}

/// A package whose package.lsc declares `fs?` and whose importer grants it nothing never holds
/// `fs`, so on node, as natively, each of its checks is absent whatever its caller holds: `fs !=
/// null` is false, `fs is null` true, and `fs?.op(...)` and `task fs?.op(...)` give null and write
/// nothing. With `grant: [fs?]` it holds what its caller holds.
const STORE: &str = "pub fn save[fs?](path: str) -> str:
  if fs != null:
    wrote <= fs.writeText(path, \"x\")
    if wrote is IoError: return \"error\"
    return \"wrote\"
  \"absent\"

pub fn early[fs?]() -> str:
  if fs is null: return \"absent\"
  \"present\"

pub fn maybe[fs?](path: str) -> str:
  got <= fs?.readTextStrict(path)
  if got is null: return \"absent\"
  if got is str: return \"read\"
  \"error\"

pub fn spawned[fs?, task](path: str) -> str:
  h = task fs?.readTextStrict(path)
  got <= h
  if got is null: return \"absent\"
  if got is str: return \"read\"
  \"error\"
";

const STORE_MANIFEST: &str = "Package(
  name: \"pacific/store\"
  version: \"0.1.0\"
  capabilities: [fs?, task]
)
";

const STORE_MAIN: &str = "import store

fn main[fs, task, log]():
  a <= store.save(\"a.txt\")
  print(\"save: \" + a)
  e <= store.early()
  print(\"early: \" + e)
  b <= store.maybe(\"app/main.lsc\")
  print(\"maybe: \" + b)
  c <= store.spawned(\"app/main.lsc\")
  print(\"task: \" + c)
";

fn store_app(name: &str, grant: &str) -> PathBuf {
    let manifest = format!(
        "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [fs, task, log]
  deps: [Dep(name: \"store\", path: \"../store\"{grant})]
)
"
    );
    let dir = workspace(
        name,
        &[
            ("app/package.lsc", &manifest),
            ("app/main.lsc", STORE_MAIN),
            ("store/package.lsc", STORE_MANIFEST),
            ("store/store.lsc", STORE),
        ],
    );
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    dir
}

#[test]
fn a_package_never_given_fs_holds_none_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    // `task` is granted, `fs?` is not: `fs` is withheld from `store`.
    let dir = store_app("optional-withheld", ", grant: [task]");
    let native = same_on_node(&dir, "app");
    assert_eq!(text(&native.stdout), "save: absent\nearly: absent\nmaybe: absent\ntask: absent\n");
    assert!(!dir.join("a.txt").exists(), "a.txt was written where `fs` is withheld");
    // Granted `fs?`, the package holds the caller's `fs`.
    let dir = store_app("optional-granted", ", grant: [fs?, task]");
    let native = same_on_node(&dir, "app");
    assert_eq!(text(&native.stdout), "save: wrote\nearly: present\nmaybe: read\ntask: read\n");
    assert!(dir.join("a.txt").exists(), "a.txt was not written where `fs?` is granted");
}

/// A dead, nongeneric imported function still gets codegenerated, including
/// its interface table. That table must not root the dead method, its generic
/// instantiation, string/bytes caches, or runtime. The live conversion proves
/// the inverse on both JS targets. The DOM module is executed under node by
/// calling its generated main directly (no browser/grant emulation).
#[test]
fn dead_imported_vtables_drop_their_methods_on_node_and_dom() {
    if !node_available() {
        return;
    }
    let source = r#"import payload

fn main() -> int in 0..255:
  if payload.liveBox() == "live:ok": return 0
  1
"#;
    let payload = r#"interface Voice:
  label: str
  fn say(self) -> str

struct DeadVoice impl Voice:
  label: str

  fn say(self) -> str:
    deadIdentity("JSSHAKE_DEAD_VTABLE_SENTINEL".bytes().hex())

struct LiveVoice impl Voice:
  label: str

  fn say(self) -> str:
    "ok"

fn deadIdentity<T>(v: T) -> T:
  v

pub fn unusedBox() -> str:
  voice: Voice = DeadVoice(label: "dead:") as Voice
  voice.label + voice.say()

pub fn liveBox() -> str:
  voice: Voice = LiveVoice(label: "live:") as Voice
  voice.label + voice.say()
"#;
    let dir = workspace("shake-vtables", &[("app/main.lsc", source), ("app/payload/payload.lsc", payload)]);
    for target in ["node", "dom"] {
        let out = format!("{target}.mjs");
        let mut args = vec!["build", "--target", target];
        if target == "node" {
            args.push("--main");
        }
        args.extend(["app", "-o", &out]);
        let build = lsc(&dir, &args);
        assert!(build.status.success(), "{target}: {}", text(&build.stderr));
        let script = dir.join(out);
        let js = std::fs::read_to_string(&script).unwrap();
        for dead in [
            "DeadVoice",
            "unusedBox",
            "deadIdentity",
            "JSSHAKE_DEAD_VTABLE_SENTINEL",
            "$literalBytes",
            "function $bytesHex(",
        ] {
            assert!(!js.contains(dead), "{target} retained {dead}");
        }
        assert!(js.contains("LiveVoice"), "{target} dropped the live table marker");
        assert!(js.contains("m_say: "), "{target} dropped the live method entry");
        assert!(js.contains("g_label: (p) => p.label"), "{target} dropped the live getter");
        assert_eq!(js.matches(" = $vtable(").count(), 1, "{target}: live table only");
        if target == "dom" {
            // The normal DOM boot cannot open a browser grant in node. The
            // generated main still exercises the actual table/getter/method.
            std::fs::write(&script, format!("{js}\nif ($f_main() !== 0n) throw new Error('live boxed dispatch failed');\nconsole.log('live boxed dispatch');\n")).unwrap();
        }
        let run = within_limit(Command::new("node").arg(&script).current_dir(&dir));
        assert!(run.status.success(), "{target}: {}", text(&run.stderr));
        let want = if target == "dom" { "live boxed dispatch\n" } else { "" };
        assert_eq!(text(&run.stdout), want, "{target}");
    }
}
