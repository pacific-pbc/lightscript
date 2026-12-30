//! Foreign values across a node library export. A `js.Value` crosses both ways as the JS value it is, so it
//! keeps its identity; an interface read from JS may hold a JS function in
//! a field, which LightScript calls with no capability and passes on as a
//! `js.Value`. Only a JS-target program holds either, and LightScript
//! cannot read, compare or print a `js.Value`.
//!
//! These forms are lsc2's: the Rust `lsc` refuses them (lsc2 is becoming the `lsc`). So the tests
//! run `LSC_TEST_COMPILER` when it is set, and otherwise the lsc that tests/support/lsc.rs builds
//! once per run. The host runs plain and under `tests/golden_node.rs`'s poisoned prelude.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc.rs"]
mod shared_lsc;

#[path = "support/tsc.rs"]
mod tsc;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The compiler under test: `LSC_TEST_COMPILER` when it is set, else lsc.
fn lsc() -> Command {
    match std::env::var_os("LSC_TEST_COMPILER") {
        Some(named) if !named.is_empty() => Command::new(lsc_test_compiler::path()),
        _ => Command::new(shared_lsc::lsc()),
    }
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that a
/// new probe there reaches this test too.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

/// `js.Value` through exports, a struct, a list, a union and a JS method;
/// a props interface whose fields hold JS functions, one of them beside
/// `null`; and `view.Node`, an alias of `js.Value` in a module of the
/// program's own, as a UI framework's node type may be.
const LIBRARY: &str = r#"import view

pub interface Props:
  label: str
  on_change: (bool) -> null
  on_name: ((str) -> str) | null
  mark: view.Node | null
  count: (int32, str) -> int32

struct Held:
  value: js.Value
  tag: str

pub struct Box:
  n: int32

pub fn same(v: js.Value) -> js.Value:
  v

pub fn maybe(v: js.Value | null) -> str:
  if v == null: return "null"
  "value"

pub fn pick(a: js.Value, b: js.Value, first: bool) -> js.Value:
  if first: return a
  b

pub fn keep(v: js.Value) -> List<js.Value>:
  [v, v]

pub fn held(v: js.Value) -> js.Value:
  h = Held(value: v, tag: "t")
  h.value

pub fn either(v: js.Value | Box) -> str:
  if v is Box: return "box " + v.n.text()
  "js"

pub fn box() -> Box:
  Box(n: 7)

// A props callback called, three ways, and passed on.
pub fn fire(p: Props) -> str:
  p.on_change(true)
  f = p.on_change
  f(false)
  let named = "none"
  if g := p.on_name:
    now named = g(p.label)
  c = p.count(2, "xyz")
  named + " " + c.text()

pub fn handler(p: Props) -> js.Value:
  p.on_change

pub fn markOf(p: Props) -> view.Node | null:
  p.mark

pub interface Echo:
  fn echo(self, v: js.Value) -> js.Value

pub fn echoed(e: Echo, v: js.Value) -> js.Value:
  e.echo(v)
"#;

/// The program's own `view` module, whose `Node` is an alias of `js.Value`.
const VIEW: &str = "pub type Node = js.Value\n";

/// The host. It runs under the poisoned prelude too, so after its imports
/// it calls no built-in the prelude poisons: no array spread or `push`, and
/// output through `pre.mjs`'s `out`, which captured its own.
const HOST: &str = r#"import { out } from "./pre.mjs";
import * as lib from "./library.mjs";
const t = (label, f) => {
  let shown;
  try {
    shown = f();
  } catch (e) {
    shown = "throws " + e.constructor.name + ": " + e.message;
  }
  out(label + ": " + shown);
};
const o = { a: 1 };
const f = () => 1;
const s = Symbol("s");
t("same object", () => lib.same(o) === o);
t("same function", () => lib.same(f) === f);
t("same symbol", () => lib.same(s) === s);
t("same primitives", () => (lib.same("x") === "x") + " " + (lib.same(0) === 0) + " " + (lib.same(false) === false));
t("same null", () => lib.same(null));
t("same undefined", () => lib.same(undefined));
t("maybe", () => lib.maybe(null) + " " + lib.maybe(undefined) + " " + lib.maybe(0) + " " + lib.maybe(o));
t("pick", () => (lib.pick(o, f, true) === o) + " " + (lib.pick(o, f, false) === f));
t("keep", () => {
  const k = lib.keep(o);
  return k.length + " " + (k[0] === o) + " " + (k[1] === o);
});
t("held", () => lib.held(o) === o);
t("either", () => lib.either(o) + ", " + lib.either(lib.box()) + ", " + lib.either("s"));
let calls = "";
// Spreads, not `in` tests: the poisoned prelude plants getters on
// `Object.prototype`, which `in` would find.
const fields = {
  label: "Ada",
  on_change: (v) => {
    calls = calls + v + ";";
    return 42;
  },
  on_name: (n) => "hi " + n,
  mark: o,
  count: (n, s) => n + s.length,
};
const props = (over) => ({ ...fields, ...over });
t("fire", () => lib.fire(props({})) + " after " + calls);
t("fire without on_name", () => lib.fire(props({ on_name: null })));
// R1: an absent or `undefined` field that admits `null` reads as `null`.
t("fire with on_name undefined", () => lib.fire(props({ on_name: undefined })));
t("fire with on_name left out", () => {
  const q = props({});
  delete q.on_name;
  return lib.fire(q);
});
const p = props({});
t("handler", () => lib.handler(p) === p.on_change);
t("mark", () => (lib.markOf(p) === o) + " " + lib.markOf(props({ mark: null })) + " " + lib.markOf(props({ mark: undefined })));
t("not a function", () => lib.fire(props({ on_change: 3 })));
t("bad result", () => lib.fire(props({ count: () => "s" })));
t("throws", () => lib.fire(props({ on_change: () => { throw new TypeError("boom"); } })));
const echo = { echo: (v) => v };
t("echo", () => (lib.echoed(echo, o) === o) + " " + (lib.echoed(echo, f) === f));
t("echo null", () => lib.echoed({ echo: () => null }, o));
"#;

const EXPECTED: &str = "\
same object: true
same function: true
same symbol: true
same primitives: true true true
same null: throws TypeError: same: v: expected a JS value, not null or undefined
same undefined: throws TypeError: same: v: expected a JS value, not null or undefined
maybe: null null value value
pick: true true
keep: 2 true true
held: true
either: js, box 7, js
fire: hi Ada 5 after true;false;
fire without on_name: none 5
fire with on_name undefined: none 5
fire with on_name left out: none 5
handler: true
mark: true null null
not a function: throws TypeError: fire: p.on_change: expected a function
bad result: throws TypeError: Props.count: result: expected an integer number
throws: throws TypeError: boom
echo: true true
echo null: throws TypeError: Echo.echo: result: expected a JS value, not null or undefined
";

/// A TypeScript host: the `.d.mts` types a `js.Value` as any value but
/// `null` and `undefined`, and a function field as a function type.
const TS_HOST: &str = r#"import * as lib from "./library.mjs";
const o: object = { a: 1 };
const v: NonNullable<unknown> = lib.same(o);
const n: string = lib.maybe(null);
const a: string = lib.fire({
  label: "a",
  on_change: (b: boolean) => {},
  on_name: null,
  mark: null,
  count: (n: number, s: string) => n + s.length,
});
const b: string = lib.fire({
  label: "a",
  on_change: (b: boolean) => {},
  on_name: (s: string) => s,
  mark: o,
  count: (n: number) => n,
});
// R1: a field that admits `null` may be left out.
const c: string = lib.fire({ label: "a", on_change: () => {}, count: () => 0 });
const h: NonNullable<unknown> = lib.handler({ label: "a", on_change: () => {}, on_name: null, mark: 1, count: () => 0 });
const m: NonNullable<unknown> | null = lib.markOf({ label: "a", on_change: () => {}, on_name: null, mark: null, count: () => 0 });
// @ts-expect-error: a `js.Value` is never null.
lib.same(null);
// @ts-expect-error: `on_change` is a function.
lib.fire({ label: "a", on_change: 3, on_name: null, mark: null, count: () => 0 });
void v; void n; void a; void b; void c; void h; void m;
"#;

/// Loads before the library: the clock pin of
/// tests/node_interface_objects.rs's `PRE`, so the poisoned run ends each
/// call in the slices it runs, and an `out` that captured its built-ins.
const PRE: &str = r#"import { writeSync } from "node:fs";
performance.now = () => 0;
export const out = (s) => writeSync(1, s + "\n");
"#;

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

/// Builds the library and its `view` module into `dir/library.mjs` and
/// `dir/library.d.mts`, with a poisoned copy and `pre.mjs` beside them.
fn build(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(&src.join("library.lsc"), LIBRARY);
    write(&src.join("view/node.lsc"), VIEW);
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(
        run.status.success(),
        "the build failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let js = std::fs::read_to_string(&out).unwrap();
    let marker = "// --- runtime ready ---";
    let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
    write(&dir.join("library.poisoned.mjs"), &format!("{head}{marker}\n{}\n{tail}", poison_prelude()));
    write(&dir.join("pre.mjs"), PRE);
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    dir
}

/// Runs `HOST` beside the library: the poisoned copy in mode "poisoned".
fn run_host(dir: &Path, mode: &str) -> (String, String) {
    let sub = dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let library = if mode == "poisoned" { "library.poisoned.mjs" } else { "library.mjs" };
    std::fs::copy(dir.join(library), sub.join("library.mjs")).unwrap();
    std::fs::copy(dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
    std::fs::copy(dir.join("package.json"), sub.join("package.json")).unwrap();
    let path = sub.join("host.mjs");
    write(&path, HOST);
    let run = Command::new("node").arg(&path).output().unwrap();
    (String::from_utf8_lossy(&run.stdout).into_owned(), String::from_utf8_lossy(&run.stderr).into_owned())
}

/// Identity through an export, a struct, a list and a JS method; a props
/// callback called and passed on; `null` and `undefined` refused, or read
/// as `null` where the type has it.
#[test]
fn foreign_values_cross_unchanged() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = build("node_js_values");
    for mode in ["plain", "poisoned"] {
        let (stdout, stderr) = run_host(&dir, mode);
        for (i, (want, got)) in EXPECTED.lines().zip(stdout.lines()).enumerate() {
            assert_eq!(got, want, "{mode} run, line {}; stderr:\n{stderr}", i + 1);
        }
        assert_eq!(stdout, EXPECTED, "{mode} run; stderr:\n{stderr}");
        assert_eq!(stderr, "", "{mode} run");
    }
}

/// The error a host gets for a wrong value in `on_name`, a function or `null`, names the function type with
/// the string type spelled `str`.
#[test]
fn a_union_check_names_the_function_type_with_str() {
    let dir = build("node_js_values_union_text");
    let js = std::fs::read_to_string(dir.join("library.mjs")).unwrap();
    assert!(
        js.contains(".on_name\" + \": expected a `(str) -> str` or null\")"),
        "the check of `on_name` in library.mjs:\n{}",
        js.lines().filter(|l| l.contains("on_name")).collect::<Vec<_>>().join("\n")
    );
}

/// The reason a host gets when an interface takes no JS object names the
/// method's parameter type with the string type spelled `str`: `$handleIn` throws it at run time.
#[test]
fn an_adopt_refusal_names_the_type_with_str() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_adopt_text");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface I:\n  fn put(self, xss: List<List<str>>) -> int\n\npub fn keep(x: I) -> I:\n  x\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    let js = std::fs::read_to_string(&out).unwrap();
    assert!(js.contains("takes `xss: List<List<str>>`"), "library.mjs:\n{js}");
}

/// A module named `str` stays in a type's path in that reason, as `str::Item`.
#[test]
fn an_adopt_refusal_keeps_a_module_named_str() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_adopt_module");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(&src.join("str/items.lsc"), "pub struct Item:\n  n: int\n");
    write(
        &src.join("library.lsc"),
        "import str as u\n\npub interface I:\n  fn put(self, xss: List<List<u.Item>>) -> int\n\npub fn keep(x: I) -> I:\n  x\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    let js = std::fs::read_to_string(&out).unwrap();
    assert!(js.contains("takes `xss: List<List<str::Item>>`"), "library.mjs:\n{js}");
}

/// The `.d.mts` lines, and a TypeScript host under `tsc --strict`.
#[test]
fn the_dts_types_foreign_values() {
    let dir = build("node_js_values_dts");
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for line in [
        "export declare function same(v: NonNullable<unknown>): NonNullable<unknown>;",
        "export declare function maybe(v: NonNullable<unknown> | null): string;",
        "readonly on_change: (a0: boolean) => void",
        "readonly on_name?: ((a0: string) => string) | null",
        "readonly count: (a0: number, a1: string) => number",
    ] {
        assert!(dts.contains(line), "the .d.mts lacks `{line}`:\n{dts}");
    }
    let Some(tsc) = tsc::tsc() else {
        return;
    };
    write(&dir.join("host.mts"), TS_HOST);
    let run = Command::new(tsc)
        .current_dir(&dir)
        .args(["--strict", "--noEmit", "--target", "es2022", "--module", "nodenext"])
        .args(["--moduleResolution", "nodenext", "host.mts"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "tsc --strict refused the host:\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

/// What a printing or comparing refusal says to write instead.
const COMPARE_HELP: &str = "so `==` cannot compare one: test it against `null`, as in `v == null`, or compare the LightScript values it was made from";
const PRINT_HELP: &str =
    "so it has no printed form: print the LightScript values it was made from, or log it on the JS side";
const READ_HELP: &str = "LightScript cannot read a `js.Value`: pass it on, test it against `null`, or declare an interface with the fields and methods you need and take the value as that interface";
const KEY_HELP: &str =
    "so it cannot hash or compare one: key the map by a LightScript value that stands for it, such as an id";
const NATIVE: &str =
    "and target `native` has none: name the file `<name>.js.lsc`, or build with `--target js`";
const UNION_HELP: &str = "a JS value could pass for the other type, or be copied as one and lose its identity: wrap the other value in a struct, or take the whole value as `js.Value`";
const NATIVE_HELP: &str = "only code built for a JS target (`js`, `node` or `dom`) holds JS values: a `.js.lsc` file builds for each of them";

/// Each program fails `lsc check --dev --lib` with its error and its help
/// line (an empty help: any). A file named `x.js.lsc` is checked for the
/// `js` target, `x.lsc` for native.
#[test]
fn refusals_say_what_to_write() {
    let props = "interface Props:\n  on_change: (bool) -> null\n\n";
    let cases: Vec<(&str, String, String, &str)> = vec![
        // Only a JS target holds a JS value or calls a JS function.
        (
            "native-value.lsc",
            "pub fn same(v: js.Value) -> js.Value:\n  v\n".into(),
            format!("1:16: error: `js.Value` is a JS value, {NATIVE}"),
            NATIVE_HELP,
        ),
        (
            "native-field.lsc",
            format!("{props}pub fn fire(p: Props):\n  p.on_change(true)\n"),
            format!("2:3: error: field `on_change` holds a JS function, {NATIVE}"),
            NATIVE_HELP,
        ),
        // `==` compares a `js.Value` only with `null`.
        (
            "eq.js.lsc",
            "pub fn same(a: js.Value, b: js.Value) -> bool:\n  a == b\n".into(),
            "2:3: error: cannot compare values of type `js.Value`".into(),
            COMPARE_HELP,
        ),
        (
            "eq-union.js.lsc",
            "pub fn same(a: js.Value | null, b: js.Value | null) -> bool:\n  a == b\n".into(),
            "2:3: error: cannot compare values of type `js.Value | null`".into(),
            COMPARE_HELP,
        ),
        (
            "eq-struct.js.lsc",
            "struct P:\n  v: js.Value\n\npub fn same(a: P, b: P) -> bool:\n  a == b\n".into(),
            "5:3: error: cannot compare values of type `P`".into(),
            COMPARE_HELP,
        ),
        // Nothing prints one.
        ("print.js.lsc", "pub fn show(v: js.Value):\n  print(v)\n".into(), "2:9: error: cannot print a value of type `js.Value`".into(), PRINT_HELP),
        (
            "log.js.lsc",
            "pub fn show[log](v: js.Value):\n  log(v)\n".into(),
            "2:7: error: cannot print a value of type `js.Value`".into(),
            PRINT_HELP,
        ),
        (
            "debugtext.js.lsc",
            "pub fn shown(v: js.Value) -> str:\n  debugText(v)\n".into(),
            "2:13: error: `debugText` cannot show a value of type `js.Value`".into(),
            PRINT_HELP,
        ),
        (
            "interp.js.lsc",
            "pub fn shown(v: js.Value) -> str:\n  f'v is ${v}'\n".into(),
            "2:12: error: `js.Value` does not impl `Text`".into(),
            PRINT_HELP,
        ),
        // Nor reads it.
        (
            "field.js.lsc",
            "pub fn read(v: js.Value) -> int:\n  v.length\n".into(),
            "2:3: error: a value of type `js.Value` has no fields".into(),
            READ_HELP,
        ),
        (
            "method.js.lsc",
            "pub fn call(v: js.Value) -> js.Value:\n  v.toString()\n".into(),
            "2:4: error: unknown method `toString` for `js.Value`".into(),
            READ_HELP,
        ),
        (
            "order.js.lsc",
            "pub fn less(a: js.Value, b: js.Value) -> bool:\n  a < b\n".into(),
            "2:3: error: expected `int`, found `js.Value`".into(),
            READ_HELP,
        ),
        (
            "map-key.js.lsc",
            "pub fn take(m: Map<js.Value, int>) -> int:\n  1\n".into(),
            "1:20: error: a map key must fit `Key`".into(),
            KEY_HELP,
        ),
        (
            "set.js.lsc",
            "pub fn take(s: Set<js.Value>) -> int:\n  1\n".into(),
            "1:20: error: a set's element must fit `Key`, and `js.Value` does not".into(),
            KEY_HELP,
        ),
        // Beside a `js.Value`, only `null`, structs and interfaces.
        (
            "union-string.js.lsc",
            "pub fn take(v: js.Value | str) -> int:\n  1\n".into(),
            "1:16: error: `js.Value` cannot share a union with `str`: beside it a union holds only `null`, structs and interfaces".into(),
            UNION_HELP,
        ),
        // Nor from an array: a union with a container copies one.
        (
            "union-map.js.lsc",
            "pub fn take(v: js.Value | Map<str, int>) -> int:\n  1\n".into(),
            "1:16: error: `js.Value` cannot share a union with `Map<str, int>`".into(),
            UNION_HELP,
        ),
        // A module bound as `js` never silently changes `js.Value`.
        (
            "js-import.js.lsc",
            "import js\n\npub fn f(v: js.Value) -> int:\n  1\n".into(),
            "3:13: error: `js.Value` is the built-in JS value, and this module also imports a module as `js`".into(),
            "rename the import, as `import m as m_js`, and write `m_js.Value` for that module's type",
        ),
        // A function field: where it may stand, and its calls.
        (
            "field-union.js.lsc",
            "interface Props:\n  on_change: ((bool) -> null) | str\n".into(),
            "2:3: error: a function type shares a field's union only with `null`, not `str`".into(),
            "write the field as `name: ((A) -> R) | null`",
        ),
        (
            "args.js.lsc",
            format!("{props}pub fn fire(p: Props):\n  p.on_change(true, 2)\n"),
            "5:4: error: the JS function `on_change` takes 1 argument, found 2".into(),
            "",
        ),
        (
            "arg-type.js.lsc",
            format!("{props}pub fn fire(p: Props):\n  p.on_change(\"yes\")\n"),
            "5:15: error: expected `bool`, found `str`".into(),
            "",
        ),
        // The earlier rule stands outside an interface's field.
        (
            "struct-function.js.lsc",
            "struct S:\n  f: (int) -> int\n".into(),
            "2:6: error: a function type is only allowed as a function's last parameter".into(),
            "a function takes code only as a block",
        ),
    ];
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_errors");
    let _ = std::fs::remove_dir_all(&dir);
    // The module `js-import.js.lsc` binds as `js`.
    write(&dir.join("js/value.lsc"), "pub struct Value:\n  n: int\n");
    let mut failures = Vec::new();
    for (name, source, error, help) in &cases {
        write(&dir.join(name), source);
        let run = lsc().current_dir(&dir).args(["check", "--dev", "--lib", name]).output().unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
        if run.status.success() || !said.contains(&format!("{name}:{error}")) || !said.contains(help) {
            failures.push(format!("{name}: expected `{error}` with `{help}`, got {:?}:\n{said}", run.status));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Narrowing `js.Value | null`, `?:` on it, and `!=` against `null` check,
/// and so does a bare `js.Value` against `null`, which the design (R2)
/// allows though the type has no `null` member.
#[test]
fn null_tests_check() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_ok");
    let _ = std::fs::remove_dir_all(&dir);
    write(
        &dir.join("ok.js.lsc"),
        "pub fn known(v: js.Value | null) -> bool:\n  v != null\n\npub fn present(v: js.Value) -> bool:\n  v != null\n\npub fn other(v: js.Value | null, w: js.Value) -> js.Value:\n  v ?: w\n\npub fn first(v: js.Value | null, w: js.Value) -> js.Value:\n  if x := v: return x\n  w\n",
    );
    let run = lsc().current_dir(&dir).args(["check", "--lib", "ok.js.lsc"]).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert!(run.status.success(), "{said}");
}

/// JS functions held in an interface's fields and called in a generic
/// function's instances (`ForeignCall|<ty>` read under the instance's
/// substitution): each argument crosses as its own type, a `str` as a JS
/// string and an `int32` as a number, in each instance.
#[test]
fn a_foreign_call_in_a_generic_function_crosses_each_argument_as_its_type() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_generic_foreign_call");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface Cb:\n  on: (str) -> null\n  count: (int32) -> null\n\n\
         fn call<T>(c: Cb, v: T) -> T:\n  f = c.on\n  f(\"x\")\n  g = c.count\n  g(7)\n  v\n\n\
         pub fn fire(c: Cb) -> str:\n  call(c, 1)\n  call(c, \"a\")\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(
        run.status.success(),
        "the build failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    let host = dir.join("host.mjs");
    write(
        &host,
        "import * as lib from \"./library.mjs\";\n\
         const seen = [];\n\
         const on = (v) => { seen.push(typeof v + \" \" + String(v)); };\n\
         const back = lib.fire({ on, count: on });\n\
         console.log(seen.join(\", \") + \"; \" + back);\n",
    );
    let ran = Command::new("node").arg(&host).output().unwrap();
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(stdout, "string x, number 7, string x, number 7; a\n", "stderr:\n{stderr}");
}

/// A JS object passed where an export takes an instance of a generic
/// interface (`Cb<str>`, `Cb<int32>`) is adopted as the non-generic
/// `Props` is: the JS function in its field is called with each argument
/// crossing as the instance's type, a `str` as a JS string and an `int32`
/// as a number, and a JS method's result is checked as the instance's
/// type. The `.d.mts` types each instance's object with its own types,
/// and the comment above a generic interface's brand says its instances
/// take an object, or why none does (`Acc`, a `mut` parameter).
#[test]
fn a_js_object_crosses_as_a_generic_interface_instance() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_generic_adopt");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface Cb<T>:\n  on: (T) -> null\n\n\
         fn call<T>(c: Cb<T>, v: T):\n  f = c.on\n  f(v)\n\n\
         pub fn fireText(c: Cb<str>):\n  call(c, \"x\")\n\n\
         pub fn fireCount(c: Cb<int32>):\n  call(c, 7)\n\n\
         pub interface Src<T>:\n  fn get(self) -> T\n\n\
         pub fn readText(s: Src<str>) -> str:\n  s.get()\n\n\
         pub fn readCount(s: Src<int32>) -> int32:\n  s.get()\n\n\
         pub interface Acc<T>:\n  fn fill(self, mut xs: List<T>)\n\n\
         pub fn keepAcc(a: Acc<str>) -> Acc<str>:\n  a\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(
        run.status.success(),
        "the build failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for line in [
        "export declare function fireText(c: Cb | { readonly on: (a0: string) => void }): void;",
        "export declare function fireCount(c: Cb | { readonly on: (a0: number) => void }): void;",
        "export declare function readText(s: Src | { get(): string }): string;",
        "export declare function readCount(s: Src | { get(): number }): number;",
        "export declare function keepAcc(a: Acc): Acc;",
    ] {
        assert!(dts.contains(line), "the .d.mts lacks `{line}`:\n{dts}");
    }
    // The comment above each generic interface's brand: its instances
    // each take an object, typed for the instance, unless a method's shape
    // keeps every instance's object out.
    let lines: Vec<&str> = dts.lines().collect();
    let comment = |name: &str| -> &str {
        let at = lines
            .iter()
            .position(|l| l.starts_with(&format!("export declare interface {name} ")))
            .unwrap_or_else(|| panic!("no brand for {name}:\n{dts}"));
        lines[at - 1]
    };
    let takes = "A parameter of an instance of this type also takes an object with its fields and methods, \
                 typed for that instance, where the parameter's own type lists one.";
    for name in ["Cb", "Src"] {
        let said = comment(name);
        assert!(said.contains(takes), "{name}'s comment: {said}");
        assert!(!said.contains("takes no object"), "{name}'s comment: {said}");
    }
    let said = comment("Acc");
    assert!(
        said.contains("A parameter of this type takes no object: `Acc.fill` takes the `mut` parameter `xs`."),
        "Acc's comment: {said}"
    );
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    let host = dir.join("host.mjs");
    write(
        &host,
        "import * as lib from \"./library.mjs\";\n\
         const seen = [];\n\
         const t = (f) => { try { const r = f(); if (r !== undefined) seen.push(String(r)); } \
         catch (e) { seen.push(e.constructor.name + \" \" + e.message); } };\n\
         const on = (v) => { seen.push(typeof v + \" \" + String(v)); };\n\
         t(() => lib.fireText({ on }));\n\
         t(() => lib.fireCount({ on }));\n\
         t(() => lib.fireText({ on: 1 }));\n\
         t(() => lib.readText({ get: () => \"a\" }));\n\
         t(() => lib.readCount({ get: () => 3 }));\n\
         t(() => lib.readCount({ get: () => \"3\" }));\n\
         console.log(seen.join(\"; \"));\n",
    );
    let ran = Command::new("node").arg(&host).output().unwrap();
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(
        stdout,
        "string x; number 7; TypeError fireText: c.on: expected a function; a; 3; \
         TypeError Src.get: result: expected an integer number\n",
        "stderr:\n{stderr}"
    );
}

/// An instance of a generic interface crosses as a JS object where it is
/// one member of a union (`Cb<str> | null`, the optional callback of a
/// props-style export) and where a JS method, a JS function field or a
/// JS method that lists `task` returns it: each adopts the object for the
/// instance, so its function is called with the instance's type, and the
/// `.d.mts` types the object for the instance in each place. (The `task`
/// method's result is adopted in place, so its binding is a `let`.) An
/// adopted object is stamped as its instance, `Cb[String]`, as a value the
/// program makes is, so `r is IoError` tells it from the error; and a
/// handle the library made as `Src<str>` crosses back, while one made as
/// `Src<int32>` is refused where a `Src<str>` is wanted. Where the
/// parameter is `Src<str> | js.Value`, the `Src<str>` handle takes the
/// `Src` branch, and a `Src<int32>` handle or a plain object the
/// `js.Value` one.
#[test]
fn a_generic_interface_instance_crosses_in_a_union_and_as_a_js_result() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_generic_union_result");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface Cb<T>:\n  on: (T) -> null\n\n\
         pub fn maybeFire(c: Cb<str> | null) -> bool:\n  if x := c:\n    f = x.on\n    f(\"u\")\n    return true\n  false\n\n\
         pub interface Make:\n  fn make(self) -> Cb<str>\n  fn maybe(self) -> Cb<int32> | null\n\n\
         pub fn fireMade(m: Make):\n  c = m.make()\n  f = c.on\n  f(\"m\")\n  if d := m.maybe():\n    g = d.on\n    g(9)\n\n\
         pub interface Maker:\n  mk: () -> Cb<int32>\n\n\
         pub fn fireField(m: Maker):\n  h = m.mk\n  c = h()\n  f = c.on\n  f(5)\n\n\
         pub interface Later:\n  fn make[task](self) -> Cb<str> | IoError\n\n\
         pub fn fireLater[task](l: Later) -> bool:\n  r <= l.make()\n  if r is IoError: return false\n  f = r.on\n  f(\"l\")\n  true\n\n\
         pub interface Src<T>:\n  fn get(self) -> T\n\n\
         struct Cell<T> impl Src<T>:\n  value: T\n\n  fn get(self) -> T:\n    self.value\n\n\
         pub fn textSrc() -> Src<str>:\n  c: Cell<str> = Cell(value: \"h\")\n  c as Src<str>\n\n\
         pub fn countSrc() -> Src<int32>:\n  c: Cell<int32> = Cell(value: 4)\n  c as Src<int32>\n\n\
         pub fn readText(s: Src<str> | null) -> str:\n  if x := s: return x.get()\n  \"none\"\n\n\
         pub fn which(s: Src<str> | js.Value) -> str:\n  if s is Src<str>: return \"src \" + s.get()\n  \"js\"\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(
        run.status.success(),
        "the build failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    let text = "Cb | { readonly on: (a0: string) => void }";
    let count = "Cb | { readonly on: (a0: number) => void }";
    for line in [
        format!("export declare function maybeFire(c: {text} | null): boolean;"),
        format!(
            "export declare function fireMade(m: Make | {{ make(): {text}; maybe(): {count} | null }}): void;"
        ),
        format!("export declare function fireField(m: Maker | {{ readonly mk: () => {count} }}): void;"),
        format!(
            "export declare function fireLater(l: Later | {{ make(): {text} | Promise<{text}> }}): Promise<boolean>;"
        ),
    ] {
        assert!(dts.contains(&line), "the .d.mts lacks `{line}`:\n{dts}");
    }
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    let host = dir.join("host.mjs");
    write(
        &host,
        "import * as lib from \"./library.mjs\";\n\
         const seen = [];\n\
         const t = async (f) => { try { const r = await f(); if (r !== undefined) seen.push(String(r)); } \
         catch (e) { seen.push(e.constructor.name + \" \" + e.message); } };\n\
         const on = (v) => { seen.push(typeof v + \" \" + String(v)); };\n\
         await t(() => lib.maybeFire({ on }));\n\
         await t(() => lib.maybeFire(null));\n\
         await t(() => lib.maybeFire({ on: 1 }));\n\
         await t(() => lib.fireMade({ make: () => ({ on }), maybe: () => ({ on }) }));\n\
         await t(() => lib.fireMade({ make: () => ({ on }), maybe: () => null }));\n\
         await t(() => lib.fireMade({ make: () => ({ on: 1 }), maybe: () => null }));\n\
         await t(() => lib.fireField({ mk: () => ({ on }) }));\n\
         await t(() => lib.fireLater({ make: async () => ({ on }) }));\n\
         await t(() => lib.readText(lib.textSrc()));\n\
         await t(() => lib.readText({ get: () => \"o\" }));\n\
         await t(() => lib.readText(lib.countSrc()));\n\
         await t(() => lib.which(lib.textSrc()));\n\
         await t(() => lib.which(lib.countSrc()));\n\
         await t(() => lib.which({ get: () => \"o\" }));\n\
         console.log(seen.join(\"; \"));\n",
    );
    let ran = Command::new("node").arg(&host).output().unwrap();
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(
        stdout,
        "string u; true; false; TypeError maybeFire: c.on: expected a function; \
         string m; number 9; string m; TypeError Make.make: result.on: expected a function; \
         number 5; string l; true; h; o; \
         TypeError readText: s: expected a Src handle, not a Src[int32] handle; \
         src h; js; js\n",
        "stderr:\n{stderr}"
    );
}

/// A generic interface's instance whose method takes what no export can
/// take refuses a JS object with the reason for that instance, its type
/// argument in place: `$handleIn` throws it at run time.
#[test]
fn an_adopt_refusal_names_a_generic_instance_type() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_adopt_generic");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface I<T>:\n  fn put(self, xss: T) -> int\n\n\
         pub fn keep(x: I<List<List<str>>>) -> I<List<List<str>>>:\n  x\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    let js = std::fs::read_to_string(&out).unwrap();
    assert!(js.contains("takes `xss: List<List<str>>`"), "library.mjs:\n{js}");
}

/// L1: `p.finish(1, 2)` calls the JS function the field `finish` of the
/// interface `Props` holds, which shares its name with two methods of the
/// program: `Status.finish`, whose third parameter has a default, and
/// `Plain.finish`, which takes two arguments. The linker fills a call by
/// the method's name for the methods that leave an argument out, so the
/// call is filled for `Status.finish`; the field's function is no method,
/// so the call takes its two arguments as written, as it did before.
#[test]
fn a_js_function_field_takes_its_arguments_as_written_beside_a_method_that_fills_a_default() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_js_values_field_beside_default");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    write(
        &src.join("library.lsc"),
        "pub interface Props:\n  finish: (int32, int32) -> str\n\n\
         struct Status:\n  code: int32\n\n  \
         fn finish(self, a: int32, b: int32, cause: str = \"reply_rejected\") -> str:\n    \
         f'status ${a} ${b} ${cause}'\n\n\
         struct Plain:\n  n: int32\n\n  \
         fn finish(self, a: int32, b: int32) -> str:\n    f'plain ${a} ${b}'\n\n\
         pub fn fire(p: Props) -> str:\n  p.finish(1, 2)\n\n\
         pub fn plain() -> str:\n  Plain(n: 0).finish(3, 4)\n\n\
         pub fn status() -> str:\n  Status(code: 0).finish(5, 6, cause: \"set\")\n",
    );
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(
        run.status.success(),
        "the build failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    let host = dir.join("host.mjs");
    write(
        &host,
        "import * as lib from \"./library.mjs\";\n\
         const back = lib.fire({ finish: (...xs) => \"js \" + xs.join(\" \") });\n\
         console.log(back + \"; \" + lib.plain() + \"; \" + lib.status());\n",
    );
    let ran = Command::new("node").arg(&host).output().unwrap();
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    // Each argument the JS function got: a filled `cause` would show.
    assert_eq!(stdout, "js 1 2; plain 3 4; status 5 6 set\n", "stderr:\n{stderr}");
}
