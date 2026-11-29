//! A node program locks `Object.prototype`, `Function.prototype` and `Array.prototype` before any
//! generated code runs (compiler/lsc2/carried/jsgen-runtime-freeze.js), so a poison put there later
//! cannot install. Each own key is non-configurable and no key can be added, so `Object.isFrozen`
//! is true; an object still overrides an inherited name by assignment. A node library leaves the
//! three alone: its host owns the realm (docs/j1-js-backend.md, "Node's own objects"). A page locks
//! only `Array.prototype` and `Object.prototype` against new keys, the path of a list append. Each
//! module is built by the lsc under test (tests/support/lsc_test_compiler.rs), with `lsc build
//! --target node` or `--target dom`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node-frozen-intrinsics")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node(script: &PathBuf) -> Output {
    Command::new("node").arg(script).output().unwrap()
}

/// How a module is built: a node program (`--main`), a node library, or a
/// page's entry (`--target dom`).
#[derive(Clone, Copy)]
enum Kind {
    Program,
    Library,
    Page,
}

/// `source` built by the lsc under test in `dir` as `<name>.mjs`, as
/// `kind`, with `harness` after the generated code; the module's text.
/// The harness is JS that reads the runtime's own names, put at the
/// module's end as the Rust lsc's test builds put it.
fn build(dir: &Path, name: &str, source: &str, kind: Kind, harness: &str) -> String {
    let file = format!("{name}.lsc");
    std::fs::write(dir.join(&file), source).unwrap();
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).env("XDG_CACHE_HOME", dir.join("cache")).arg("build");
    match kind {
        // A dev build: `PROGRAM` prints.
        Kind::Program => command.args(["--dev", "--target", "node", "--main"]),
        Kind::Library => command.args(["--target", "node"]),
        Kind::Page => command.args(["--target", "dom"]),
    };
    let out = command.arg(&file).args(["-o", name]).output().unwrap();
    assert!(out.status.success(), "the build of {name}: {}{}", text(&out.stdout), text(&out.stderr));
    let module = dir.join(format!("{name}.mjs"));
    let mut js = std::fs::read_to_string(&module).unwrap();
    if !harness.is_empty() {
        js.push_str(harness);
        std::fs::write(&module, &js).unwrap();
    }
    js
}

const PROGRAM: &str = "
struct Pair:
  a: int
  b: str

fn main[log]():
  mut doubled: List<int> = []
  for x in [1, 2, 3]:
    now doubled.push(x.add(x, saturate))
  p = Pair(a: 1, b: \"one\")
  print(doubled.length().text() + \" \" + p.b)
";

/// Run after the program has locked the three prototypes. Each try is a
/// poison an earlier test found, or one of its kind. Module code is
/// strict, so each refusal is a `TypeError`.
const PROBE: &str = r#"{
  const say = (line) => process.getBuiltinModule("node:fs").writeSync(2, line + "\n");
  say("frozen: " + [Object.prototype, Function.prototype, Array.prototype].map(Object.isFrozen).join(" "));
  const tries = [
    ["a new key on Object.prototype", () => { Object.prototype.write = function (chunk, encoding, cb) { cb(); }; }],
    ["an accessor on Object.prototype", () => { Object.defineProperty(Object.prototype, "mode", { get() { return 0o100644n; } }); }],
    ["Object.prototype.toString replaced", () => { Object.prototype.toString = function () { return "x"; }; }],
    ["Object.prototype.valueOf deleted", () => { delete Object.prototype.valueOf; }],
    ["a new key on Array.prototype", () => { Array.prototype.write = 1; }],
    ["Array.prototype.push replaced", () => { Array.prototype.push = function () { return 0; }; }],
    ["Array.prototype[Symbol.iterator] replaced", () => { Array.prototype[Symbol.iterator] = function* () {}; }],
    ["a new key on Function.prototype", () => { Function.prototype.write = 1; }],
  ];
  for (const [name, poison] of tries) {
    try {
      poison();
      say(name + ": installed");
    } catch (e) {
      say(name + ": refused, " + e.constructor.name);
    }
  }
  const own = {};
  own.toString = () => "own";
  const list = [];
  list.push = 5;
  say("overrides: " + String(own) + " " + list.push);
}"#;

const REFUSALS: &str = "frozen: true true true
a new key on Object.prototype: refused, TypeError
an accessor on Object.prototype: refused, TypeError
Object.prototype.toString replaced: refused, TypeError
Object.prototype.valueOf deleted: refused, TypeError
a new key on Array.prototype: refused, TypeError
Array.prototype.push replaced: refused, TypeError
Array.prototype[Symbol.iterator] replaced: refused, TypeError
a new key on Function.prototype: refused, TypeError
overrides: own 5
";

#[test]
fn a_poison_after_the_lock_never_installs_in_a_program() {
    if !node_available() {
        return;
    }
    const MARKER: &str = "// --- intrinsics frozen ---";
    let dir = scratch("program");
    let js = build(&dir, "program", PROGRAM, Kind::Program, "");
    let plain = dir.join("program.mjs");
    let out = node(&plain);
    assert_eq!(text(&out.stdout), "3 one\n", "plain: {}", text(&out.stderr));
    assert!(out.status.success(), "plain: {}", text(&out.stderr));
    let (before, after) = js.split_once(MARKER).expect("a program build has the frozen marker");
    let probed = dir.join("probed.mjs");
    std::fs::write(&probed, format!("{before}{MARKER}\n{PROBE}\n{after}")).unwrap();
    let out = node(&probed);
    assert_eq!(text(&out.stderr), REFUSALS);
    assert_eq!(text(&out.stdout), "3 one\n");
    assert!(out.status.success());
}

/// A page (`--target dom`) locks only what a list append walks: `Array.prototype` and
/// `Object.prototype` take no new key and no new prototype, while their
/// existing keys, and `Function.prototype`, stay open to the page's other
/// scripts. Run after the page module has loaded, from a host module, so
/// strict code: each refusal is a `TypeError`.
const PAGE_PROBE: &str = r#"
const say = (line) => console.log(line);
say("extensible: " + [Object.prototype, Function.prototype, Array.prototype].map(Object.isExtensible).join(" "));
const tries = [
  ["a new key on Object.prototype", () => { Object.prototype.write = 1; }],
  ["an index setter on Object.prototype", () => { Object.defineProperty(Object.prototype, "4", { set() {} }); }],
  ["a new key on Array.prototype", () => { Array.prototype.write = 1; }],
  ["an index setter on Array.prototype", () => { Object.defineProperty(Array.prototype, "4", { set() {} }); }],
  ["Array.prototype's prototype replaced", () => { Object.setPrototypeOf(Array.prototype, { __proto__: Object.prototype }); }],
  ["Array.prototype.includes replaced", () => { const was = Array.prototype.includes; Array.prototype.includes = function () { return false; }; Array.prototype.includes = was; }],
  ["a new key on Function.prototype", () => { Function.prototype.write = 1; delete Function.prototype.write; }],
];
for (const [name, poison] of tries) {
  try {
    poison();
    say(name + ": installed");
  } catch (e) {
    say(name + ": refused, " + e.constructor.name);
  }
}
"#;

const PAGE_REFUSALS: &str = "extensible: false true false
a new key on Object.prototype: refused, TypeError
an index setter on Object.prototype: refused, TypeError
a new key on Array.prototype: refused, TypeError
an index setter on Array.prototype: refused, TypeError
Array.prototype's prototype replaced: refused, TypeError
Array.prototype.includes replaced: installed
a new key on Function.prototype: installed
";

/// Outside a page, a page's module says so once and runs no `main`
/// (tests/dom_target.rs); its lock runs all the same.
const NOT_A_PAGE: &str = "lsc: this module is a page's entry (`--target dom`): load it in a page, from a <script type=\"module\">\n";

#[test]
fn a_page_locks_only_what_an_append_walks() {
    if !node_available() {
        return;
    }
    const MARKER: &str = "$lockAppendChain();\n// --- append chain locked ---\n";
    let dir = scratch("page");
    let js = build(&dir, "page", "fn main[dom]():\n  dom.writeText(\"x\")\n", Kind::Page, "");
    assert!(js.contains(MARKER), "a page build locks the append chain");
    assert!(!js.contains("$freezeIntrinsics"), "a page build runs no program's lock");
    let host = dir.join("host.mjs");
    std::fs::write(&host, format!("import \"./page.mjs\";\n{PAGE_PROBE}")).unwrap();
    let out = node(&host);
    assert_eq!(text(&out.stderr), NOT_A_PAGE);
    assert_eq!(text(&out.stdout), PAGE_REFUSALS);
    assert!(out.status.success());
}

/// `$chainLocked`, which lets a list append skip the prototype checks, is true after a clean lock,
/// and false when a script put a numeric key on the path before the lock ran: then every append
/// keeps the checks (fail closed). `"4294967295"` is no array index, but a list of that length
/// would append there, so it counts too. The harness reads it after the generated code.
#[test]
fn the_append_chain_is_trusted_only_after_a_clean_lock() {
    if !node_available() {
        return;
    }
    const READY: &str = "// --- runtime ready ---\n";
    const PLANTS: [(&str, &str, &str); 3] = [
        ("clean", "", "true"),
        (
            "index",
            "Object.defineProperty(Array.prototype, \"2\", { set() {}, configurable: true });\n",
            "false",
        ),
        (
            "past",
            "Object.defineProperty(Object.prototype, \"4294967295\", { value: 0, configurable: true });\n",
            "false",
        ),
    ];
    let harness = "console.log(\"chain locked: \" + $chainLocked);\n";
    let dir = scratch("chain");
    let program = build(&dir, "program", PROGRAM, Kind::Program, harness);
    let page = build(&dir, "page", "fn main[dom]():\n  dom.writeText(\"x\")\n", Kind::Page, harness);
    for (name, js, before) in [("program", &program, "3 one\n"), ("page", &page, "")] {
        assert!(js.contains(READY), "{name}: a build has the runtime's ready marker");
        for (planted, plant, locked) in PLANTS {
            let file = dir.join(format!("{name}-{planted}.mjs"));
            let js = js.replacen(READY, &format!("{READY}{plant}"), 1);
            std::fs::write(&file, js).unwrap();
            let out = node(&file);
            let stdout = text(&out.stdout);
            assert!(out.status.success(), "{name}, planted {planted}: {}", text(&out.stderr));
            assert!(
                stdout.contains(&format!("chain locked: {locked}\n")),
                "{name}, planted {planted}: {stdout}"
            );
            // A program's third append still lands at the planted index
            // 2: the checks send it to `defineProperty`, where a bracket
            // write would call the setter and leave the list at 2.
            assert!(stdout.contains(before), "{name}, planted {planted}: {stdout}");
        }
    }
}

#[test]
fn a_library_leaves_the_intrinsics_to_its_host() {
    if !node_available() {
        return;
    }
    let dir = scratch("library");
    let js = build(&dir, "lib", "pub fn twice(n: int32) -> int32:\n  n.add(n, wrap)\n", Kind::Library, "");
    assert!(!js.contains("// --- intrinsics frozen ---"), "a library build has no lock");
    let host = dir.join("host.mjs");
    std::fs::write(
        &host,
        "import { twice } from \"./lib.mjs\";\n\
         console.log(twice(2), [Object.prototype, Function.prototype, Array.prototype].map(Object.isFrozen).join(\" \"));\n",
    )
    .unwrap();
    let out = node(&host);
    assert_eq!(text(&out.stdout), "4 false false false\n", "host: {}", text(&out.stderr));
}
