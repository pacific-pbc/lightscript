//! An interface value across a node library export (docs/j1-js-backend.md,
//! "Interface values across a library export"). A `pub fn` returns
//! an interface value to JS as an opaque handle: a frozen object with a
//! `null` prototype and no own properties. JS passes the handle back to an
//! export of the same build. Every other object is refused with a
//! `TypeError`: a handle of another interface, of another module instance
//! or another build, a `Proxy` around a handle, an object made from a
//! handle, and a forged `{ v, t }` pair.
//!
//! The host runs plain and under `tests/golden_node.rs`'s poisoned prelude.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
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

/// An application's repro, plus a `mut self` method, a second interface, and two
/// waiting exports.
const LIBRARY: &str = "
pub interface Greeter:
  fn greet(self, name: str) -> str
  fn setPrefix(mut self, prefix: str)

pub struct Plain impl Greeter:
  mut prefix: str

  fn greet(self, name: str) -> str:
    self.prefix + name

  fn setPrefix(mut self, prefix: str):
    now self.prefix = prefix

pub interface Named:
  name: str

struct Dog impl Named:
  name: str

fn one(v: int in 0..100) -> int in 0..100:
  v

pub fn make(prefix: str) -> Greeter:
  Plain(prefix: prefix) as Greeter

pub fn hello(g: Greeter) -> str:
  g.greet(\"x\")

pub fn renamed(g: Greeter, prefix: str) -> Greeter:
  mut h = g
  now h.setPrefix(prefix)
  h

pub fn same(g: Greeter) -> Greeter:
  g

pub fn dog(name: str) -> Named:
  Dog(name: name) as Named

pub fn makeLater[task](prefix: str) -> Greeter:
  h = task one(1)
  n <= h
  Plain(prefix: prefix + n.text()) as Greeter

pub fn helloLater[task](g: Greeter) -> str:
  h = task one(2)
  n <= h
  g.greet(n.text())
";

/// Another library with an interface of the same name and shape.
const OTHER: &str = "
pub interface Greeter:
  fn greet(self, name: str) -> str
  fn setPrefix(mut self, prefix: str)

struct Loud impl Greeter:
  mut prefix: str

  fn greet(self, name: str) -> str:
    self.prefix + name + \"!\"

  fn setPrefix(mut self, prefix: str):
    now self.prefix = prefix

pub fn make(prefix: str) -> Greeter:
  Loud(prefix: prefix) as Greeter
";

/// Loaded before the library, so before the poisoned prelude runs: it
/// captures every built-in the host uses.
const PRE: &str = r#"
import { writeSync } from "node:fs";
const S = String;
const TE = TypeError;
const getProto = Object.getPrototypeOf;
const ownKeys = Reflect.ownKeys;
const isFrozen = Object.isFrozen;
const create = Object.create;
const clone = structuredClone;
export const cloned = (h) => clone(h);
export const out = (s) => writeSync(1, s + "\n");
export const text = (v) => S(v);
export const shape = (h) =>
  typeof h + " " + S(getProto(h) === null) + " " + S(isFrozen(h)) + " " + S(ownKeys(h).length);
export const heir = (h) => create(h);
// `f()`'s outcome: its value, or the error's kind and message.
export const tryCall = (label, f) => {
  try {
    return label + " ok " + S(f());
  } catch (e) {
    return label + " refused " + (e instanceof TE ? "TypeError " : "Error ") + e.message;
  }
};
export const show = async (label, p) => {
  try {
    return label + " ok " + S(await p);
  } catch (e) {
    return label + " rejected " + (e instanceof TE ? "TypeError " : "Error ") + e.message;
  }
};
"#;

/// The host, for the plain and the poisoned run.
const HOST: &str = r#"
import { out, text, shape, heir, cloned, tryCall, show } from "./pre.mjs";
import * as m from "./library.mjs";

const g = m.make("hi ");
out("shape " + shape(g));
out("hello " + m.hello(g));
// A `mut self` call inside an export changes a copy: `g` keeps its value.
const r = m.renamed(g, "yo ");
out("renamed " + m.hello(r) + " " + m.hello(g));
out("fresh " + text(r !== g) + " " + text(m.make("a") !== m.make("a")));
// Two handles of one `{ v, t }`: a `mut self` call through one, inside an
// export, changes neither.
const s = m.same(g);
const z = m.renamed(s, "z ");
out("shared " + text(s !== g) + " " + m.hello(s) + " " + m.hello(g) + " " + m.hello(z));

// A Proxy around a handle is refused without running any trap.
let traps = 0;
const count = () => {
  traps = traps + 1;
  return undefined;
};
const spy = new Proxy(g, {
  get: count,
  has: count,
  getOwnPropertyDescriptor: count,
  getPrototypeOf: count,
  ownKeys: count,
});
out(tryCall("Proxy", () => m.hello(spy)));
out("traps " + text(traps));
out(tryCall("heir", () => m.hello(heir(g))));
out(tryCall("Named", () => m.hello(m.dog("rex"))));
out(tryCall("forged", () => m.hello({ v: { prefix: "f" }, t: { m_greet: () => "forged" } })));
out(tryCall("empty", () => m.hello({})));
out(tryCall("null", () => m.hello(null)));
out(tryCall("string", () => m.hello("hi ")));
out(tryCall("number", () => m.hello(5)));
out(tryCall("undefined", () => m.hello(undefined)));
// A structured clone is a plain `{}`: the private field does not copy.
out(tryCall("clone", () => m.hello(cloned(g))));

// A waiting export makes the handle before its promise settles.
const later = await m.makeLater("w");
out("later " + shape(later) + " " + m.hello(later));
out(await show("helloLater", m.helloLater(g)));
out(await show("helloLater empty", m.helloLater({})));
"#;

/// Another module instance, and another build with an interface of the
/// same name, each refused. Plain only: a second poisoned instance would
/// run the prelude twice.
const HOST_OTHERS: &str = r#"
import { out, text, tryCall } from "./pre.mjs";
import * as a from "./library.mjs";
import * as b from "./library.mjs?instance=b";
import * as o from "./other.mjs";

out("two instances " + text(a !== b));
out(tryCall("own", () => b.hello(b.make("b "))));
out(tryCall("other instance", () => b.hello(a.make("a "))));
out(tryCall("other build", () => a.hello(o.make("o "))));
"#;

const EXPECTED: &str = "shape object true true 0
hello hi x
renamed yo x hi x
fresh true true
shared true hi x hi x z x
Proxy refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
traps 0
heir refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
Named refused TypeError hello: g: expected a Greeter handle, not a Named handle
forged refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
empty refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
null refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
string refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
number refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
undefined refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
clone refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
later object true true 0 w1x
helloLater ok hi 2
helloLater empty rejected TypeError helloLater: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
";

struct Built {
    dir: PathBuf,
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// Builds `source` as a node library with the CLI, as Note does, into
/// `dir/<name>.mjs` and `dir/<name>.d.mts`.
fn build_library(dir: &Path, name: &str, source: &str) -> String {
    let src = dir.join(format!("{name}.lsc"));
    write(&src, source);
    let out = dir.join(format!("{name}.mjs"));
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(run.status.success(), "{name}: the build failed: {}", String::from_utf8_lossy(&run.stderr));
    std::fs::read_to_string(&out).unwrap()
}

fn build(name: &str) -> Built {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let js = build_library(&dir, "library", LIBRARY);
    build_library(&dir, "other", OTHER);
    let marker = "// --- runtime ready ---";
    let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
    write(&dir.join("library.poisoned.mjs"), &format!("{head}{marker}\n{}\n{tail}", poison_prelude()));
    write(&dir.join("pre.mjs"), PRE);
    Built { dir }
}

/// Runs `host` beside the library: the poisoned build when `poisoned`.
fn run_host(built: &Built, mode: &str, host: &str) -> (String, String) {
    let sub = built.dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let library = if mode == "poisoned" { "library.poisoned.mjs" } else { "library.mjs" };
    std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
    for file in ["other.mjs", "pre.mjs"] {
        std::fs::copy(built.dir.join(file), sub.join(file)).unwrap();
    }
    let path = sub.join("host.mjs");
    write(&path, host);
    let run = Command::new("node").arg(&path).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
    (String::from_utf8_lossy(&run.stdout).into_owned(), String::from_utf8_lossy(&run.stderr).into_owned())
}

#[test]
fn an_interface_value_crosses_an_export_as_an_opaque_handle() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_interface_handles");
    for mode in ["plain", "poisoned"] {
        let (stdout, stderr) = run_host(&built, mode, HOST);
        assert_eq!(stdout, EXPECTED, "{mode} run; stderr:\n{stderr}");
        assert_eq!(stderr, "", "{mode} run");
    }
}

#[test]
fn a_handle_from_another_instance_or_build_is_refused() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_interface_handles_others");
    let (stdout, stderr) = run_host(&built, "plain", HOST_OTHERS);
    assert_eq!(
        stdout,
        "two instances true
own ok b x
other instance refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
other build refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it, and Greeter takes no JS object: `Greeter.setPrefix` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
",
        "stderr:\n{stderr}"
    );
    assert_eq!(stderr, "");
}

/// The `.d.ts` gives each interface a nominal type: a `unique symbol` key
/// that no object literal can have.
#[test]
fn the_dts_declares_a_nominal_type_per_interface() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_handles_dts");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build_library(&dir, "library", LIBRARY);
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for line in [
        "declare const $Greeter: unique symbol;",
        "export declare interface Greeter { readonly [$Greeter]: true }",
        "declare const $Named: unique symbol;",
        "export declare interface Named { readonly [$Named]: true }",
        "export declare function make(prefix: string): Greeter;",
        "export declare function hello(g: Greeter): string;",
        "export declare function renamed(g: Greeter, prefix: string): Greeter;",
        "export declare function same(g: Greeter): Greeter;",
        "export declare function dog(name: string): Named;",
        "export declare function makeLater(prefix: string): Promise<Greeter>;",
        "export declare function helloLater(g: Greeter): Promise<string>;",
    ] {
        assert!(dts.contains(line), "the .d.ts lacks `{line}`:\n{dts}");
    }
    assert_eq!(dts.matches("declare const $Greeter").count(), 1, "one brand per interface:\n{dts}");
    // Each brand has a note for JS users above it.
    assert_eq!(
        dts.matches("/** An opaque lsc value. Each return is a new handle: compare two through an export, never with `===`").count(),
        2,
        "{dts}"
    );
    // An `export` statement keeps the brands `$Greeter` and `$Named`
    // unexported, as the module has no such exports.
    assert!(dts.ends_with("export {};\n"), "the .d.ts has no closing `export {{}};`:\n{dts}");
}

/// A root package with a `pets` module that has its own `Greeter`.
const PETS: &str = "pub interface Greeter:
  fn greet(self) -> str

struct Cat impl Greeter:
  name: str

  fn greet(self) -> str:
    \"meow \" + self.name

pub fn make(name: str) -> Greeter:
  Cat(name: name) as Greeter
";

const MANIFEST: &str = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: []
  deps: []
)
";

/// Builds the package `app` with `main` beside `pets`: the build's exit
/// status, standard error, and `.d.ts`.
fn build_package(name: &str, main: &str) -> (bool, String, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_handles_pkg").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app/pets")).unwrap();
    write(&dir.join("app/package.lsc"), MANIFEST);
    write(&dir.join("app/main.lsc"), main);
    write(&dir.join("app/pets/pets.lsc"), PETS);
    let lock = lsc().current_dir(&dir).args(["pkg", "lock", "app"]).output().unwrap();
    assert!(lock.status.success(), "lsc pkg lock: {}", String::from_utf8_lossy(&lock.stderr));
    let out = dir.join("app.mjs");
    let args = ["build", "--target", "node", "app", "-o"];
    let run = lsc().current_dir(&dir).args(args).arg(&out).output().unwrap();
    let dts = std::fs::read_to_string(dir.join("app.d.mts")).unwrap_or_default();
    (run.status.success(), String::from_utf8_lossy(&run.stderr).into_owned(), dts)
}

/// Another module's interface keeps its last name segment in the `.d.ts`.
/// A second exported interface with that name fails the build, and the
/// error names both and the fix.
#[test]
fn two_exported_interfaces_with_one_dts_name_fail_the_build() {
    let alone = "import pets\n\npub fn theirs(name: str) -> pets.Greeter:\n  pets.make(name)\n";
    let (ok, stderr, dts) = build_package("interface-alone", alone);
    assert!(ok, "another module's interface alone: {stderr}");
    assert!(dts.contains("export declare function theirs(name: string): Greeter;"), "{dts}");
    assert!(dts.contains("export declare interface Greeter { readonly [$Greeter]: true }"), "{dts}");
    let both = format!(
        "{alone}\npub interface Greeter:\n  fn greet(self) -> str\n\nstruct Dog impl Greeter:\n  name: str\n\n  fn greet(self) -> str:\n    \"woof \" + self.name\n\npub fn mine(name: str) -> Greeter:\n  Dog(name: name) as Greeter\n"
    );
    let (ok, stderr, _) = build_package("interface-clash", &both);
    assert!(!ok, "two interfaces named `Greeter` built");
    assert!(stderr.contains("which share the `.d.mts` name `Greeter` (rename one;"), "{stderr}");
    assert!(stderr.trim_end().ends_with("not yet on the node target"), "{stderr}");
}

/// An exported interface and an exported struct with one `.d.ts` name fail
/// the build.
#[test]
fn an_exported_interface_and_struct_with_one_dts_name_fail_the_build() {
    let main = "import pets\n\npub fn theirs(name: str) -> pets.Greeter:\n  pets.make(name)\n\npub struct Greeter:\n  name: str\n\npub fn mine(name: str) -> Greeter:\n  Greeter(name: name)\n";
    let (ok, stderr, _) = build_package("interface-struct-clash", main);
    assert!(!ok, "an interface and a struct named `Greeter` built");
    assert!(stderr.contains("and struct `Greeter`, which share one `.d.mts` name"), "{stderr}");
    assert!(stderr.trim_end().ends_with("not yet on the node target"), "{stderr}");
}

/// Library state that an export cannot check, such as a struct with `Map`
/// fields, crosses as a handle:
/// JS keeps the session between calls, and each call that changes it
/// returns a new handle. The old handle keeps its value.
const SESSION: &str = "
pub interface Session:
  fn count(self) -> int
  fn get(self, key: str) -> int
  fn add(mut self, key: str, n: int in 0..1000)

struct State impl Session:
  mut counts: Map<str, int>
  mut keys: Map<int, str>

  fn count(self) -> int:
    self.counts.length()

  fn get(self, key: str) -> int:
    self.counts.get(key) ?: -1

  fn add(mut self, key: str, n: int in 0..1000):
    mut counts = self.counts
    now counts[key] = n
    now self.counts = counts
    mut keys = self.keys
    now keys[n] = key
    now self.keys = keys

pub fn open() -> Session:
  State(counts: Map<str, int>(), keys: Map<int, str>()) as Session

pub fn put(s: Session, key: str, n: int in 0..1000) -> Session:
  mut h = s
  now h.add(key, n)
  h

pub fn size(s: Session) -> int:
  s.count()

pub fn lookup(s: Session, key: str) -> int:
  s.get(key)
";

const SESSION_HOST: &str = r#"
import { writeSync } from "node:fs";
import * as m from "./session.mjs";
const out = (s) => writeSync(1, s + "\n");
let s = m.open();
for (let i = 0n; i < 5n; i++) s = m.put(s, "k" + i, i);
const before = s;
s = m.put(s, "k9", 9n);
out([m.size(s), m.lookup(s, "k3"), m.lookup(s, "k9"), m.lookup(s, "zz")].join(" "));
out([m.size(before), m.lookup(before, "k9")].join(" "));
"#;

#[test]
fn a_handle_keeps_a_struct_with_map_fields_across_calls() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_handles_session");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build_library(&dir, "session", SESSION);
    let host = dir.join("host.mjs");
    write(&host, SESSION_HOST);
    let run = Command::new("node").arg(&host).output().unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "6 3 9 -1\n5 -1\n", "stderr:\n{stderr}");
    assert_eq!(stderr, "");
}
