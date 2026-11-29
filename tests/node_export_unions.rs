//! `T | null` and unions across a library export. A union crosses
//! untagged, as lsc holds it: JS `null` for `null`, and each other member as
//! that member crosses alone, with its own checks and copies. One test of
//! each member's runtime class picks the member of an incoming value, and a
//! union whose members JS cannot tell apart is a build error that says what
//! to write instead.
//!
//! Each library is built by the lsc under test (`lsc build --target node`).
//!
//! 1. `unions_cross_from_js`: the library in
//!    tests/compiler_lsc2_n13/libraries/unions-library.lsc, called from JS with
//!    good and bad values: parameters, results, struct fields, list
//!    elements, an interface member beside `null`, a struct and a string, a
//!    JS object's methods that take and return unions, and waiting exports.
//! 2. `the_dts_spells_each_union`: the `.d.ts` lines.
//! 3. `the_dts_type_checks_under_tsc_strict`: a TS host under
//!    `tsc --strict`, with the `tsc` of tests/support/tsc.rs (`LSC_TSC`, an
//!    installed TypeScript, the repo's own copy, or `PATH`); it skips with a
//!    line where none runs.
//! 4. `structs_cross_from_js`, `the_dts_gives_constructors_and_type` and
//!    `the_structs_dts_type_checks_under_tsc_strict`: the same for
//!    tests/compiler_lsc2_n13/libraries/structs-library.lsc, whose `pub
//!    struct`s have constructors, and whose structs have `$type` for TS to
//!    tell a union's struct members apart.
//! 5. `refusals`: each union or struct that cannot cross, and its message.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/tsc.rs"]
mod tsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const LIBRARY: &str = include_str!("compiler_lsc2_n13/libraries/unions-library.lsc");

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A fresh directory for one test, holding the built library as
/// `unions.mjs`, with its `.d.ts` as `unions.d.mts` beside it, the name
/// under which TypeScript finds the types of `import "./unions.mjs"`.
fn built(name: &str) -> (PathBuf, String) {
    built_as(name, LIBRARY, "unions")
}

/// `library` built into a fresh directory for one test, as `<stem>.mjs`
/// with its `.d.ts` as `<stem>.d.mts`.
fn built_as(name: &str, library: &str, stem: &str) -> (PathBuf, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_export_unions")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let output = node_build(&dir, library, stem);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "the library does not build: {stderr}");
    let dts = std::fs::read_to_string(dir.join(format!("{stem}.d.mts"))).unwrap();
    (dir, dts)
}

/// `lsc build --target node` of `library`, written as `<stem>.lsc` in
/// `dir`, by the lsc under test: a library, as `<stem>.mjs` with its
/// declarations as `<stem>.d.mts`.
fn node_build(dir: &Path, library: &str, stem: &str) -> Output {
    std::fs::write(dir.join(format!("{stem}.lsc")), library).unwrap();
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", &format!("{stem}.lsc"), "--target", "node", "-o", stem])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `lsc build --target node` of `source`, in a fresh directory: Ok, or
/// the build's standard error.
fn compile_to_js(source: &str) -> Result<(), String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_export_unions").join(format!(
        "refusal-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let output = node_build(&dir, source, "library");
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).into_owned())
}

/// Runs `host` beside the built library and checks its output, line by
/// line, against `expected`.
fn run_host(dir: &Path, host: &str, expected: &str) {
    std::fs::write(dir.join("host.mjs"), host).unwrap();
    let run = Command::new("node").arg(dir.join("host.mjs")).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "the host failed:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    for (i, (want, got)) in expected.lines().zip(stdout.lines()).enumerate() {
        assert_eq!(got, want, "line {}", i + 1);
    }
    assert_eq!(stdout, expected);
}

/// Type-checks `host` as `host.mts`, an ES module, beside the built library
/// under `tsc --strict`, or skips with a line when there is no `tsc`
/// (tests/support/tsc.rs).
fn type_check(dir: &Path, host: &str) {
    let Some(tsc) = tsc::tsc() else {
        return;
    };
    std::fs::write(dir.join("host.mts"), host).unwrap();
    let run = Command::new(tsc)
        .current_dir(dir)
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

const HOST: &str = r#"import * as L from "./unions.mjs";
const show = (v) => typeof v === "bigint" ? v + "n" : JSON.stringify(v, (k, x) => typeof x === "bigint" ? x + "n" : x);
const t = (label, f) => {
  try {
    console.log(`${label} => ${show(f())}`);
  } catch (e) {
    console.log(`${label} throws ${e.constructor.name}: ${e.message}`);
  }
};
const settle = async (label, p) => {
  try {
    console.log(`${label} => ${show(await p)}`);
  } catch (e) {
    console.log(`${label} rejects ${e.constructor.name}: ${e.message}`);
  }
};
t("find a", () => L.find("a"));
t("find b", () => L.find("b"));
t("find undefined", () => L.find(undefined));
t("half 4n", () => L.half(4n));
t("half null", () => L.half(null));
t("half undefined", () => L.half(undefined));
t("half 4", () => L.half(4));
t("pick 3", () => L.pick(3));
t("pick 3.5", () => L.pick(3.5));
t("pick s", () => L.pick("s"));
t("pick lone surrogate", () => L.pick("\uD800"));
t("pick true", () => L.pick(true));
t("pick null", () => L.pick(null));
t("pick 3n", () => L.pick(3n));
t("pick 2**40", () => L.pick(2 ** 40));
t("pick {}", () => L.pick({}));
t("ratio 1.5", () => L.ratio(1.5));
t("ratio null", () => L.ratio(null));
t("ratio 1n", () => L.ratio(1n));
const m = L.make(3n, "n");
t("make", () => m);
t("make 30n", () => L.make(30n, "n"));
t("make undefined", () => L.make(null, undefined));
t("read", () => L.read(m));
t("read null", () => L.read(L.make(null, null)));
t("read plain", () => L.read({ value: null, name: "x", at: null, tags: [], points: null }));
t("tagsOf", () => L.tagsOf(m));
t("tagsOf frozen", () => Object.isFrozen(m.tags));
t("origin null", () => L.origin(null));
t("origin m.at", () => L.origin(m.at));
t("origin plain", () => L.origin({ x: 1n, y: 2n }));
t("count", () => L.count([1, null, 2]));
t("count bad", () => L.count([1, "2"]));
t("count 1.5", () => L.count([1.5]));
const g = L.greeter(true);
t("greeter false", () => L.greeter(false));
t("greeter true is a handle", () => Object.getPrototypeOf(g) === null && Object.isFrozen(g));
t("use g", () => L.use(g));
t("use null", () => L.use(null));
t("use object", () => L.use({ greet: (w) => "js " + w }));
t("use undefined", () => L.use(undefined));
t("use 3", () => L.use(3));
const o = L.open(true);
const f = L.open(false);
t("open true", () => L.use(o));
t("open false", () => f);
t("either handle", () => L.either(o));
t("either string", () => L.either("x"));
t("either null", () => L.either(null));
t("either object", () => L.either({ greet: (w) => "obj " + w }));
t("either 3", () => L.either(3));
t("either struct", () => L.either(f));
t("lookup hit", () => L.lookup({ get: (k) => (k === "a" ? "A" : null), put: () => true }, "a"));
t("lookup miss", () => L.lookup({ get: () => null, put: () => true }, "b"));
t("lookup 3", () => L.lookup({ get: () => 3, put: () => true }, "b"));
t("lookup undefined", () => L.lookup({ get: () => undefined, put: () => true }, "b"));
let seen;
t("store", () => L.store({ get: () => null, put: (k, v, also) => { seen = [k, v, also, Object.isFrozen(also)]; return true; } }));
t("store saw", () => seen);
await settle("later 8n", L.later(8n));
await settle("later null", L.later(null));
await settle("later undefined", L.later(undefined));
const r = await L.later(8n);
t("later frozen", () => Object.isFrozen(r));
await settle("openLater true is a handle", L.openLater(true).then((h) => L.use(h)));
await settle("openLater false", L.openLater(false));
await settle("grid 0", L.grid(0n));
await settle("grid 2", L.grid(2n));
const gr = await L.grid(2n);
t("grid frozen", () => Object.isFrozen(gr) && Object.isFrozen(gr[1]));
t("none", () => L.none());
"#;

const EXPECTED: &str = r#"find a => "found"
find b => null
find undefined throws TypeError: find: s: expected a string
half 4n => 2n
half null => null
half undefined throws TypeError: half: x: expected a bigint or null
half 4 throws TypeError: half: x: expected a bigint or null
pick 3 => "int32"
pick 3.5 throws TypeError: pick: x: expected an integer number
pick s => "string s"
pick lone surrogate throws TypeError: pick: x: expected a well-formed string
pick true => "bool"
pick null => "null"
pick 3n throws TypeError: pick: x: expected a string, a boolean, an integer number or null
pick 2**40 throws TypeError: pick: x: out of range
pick {} throws TypeError: pick: x: expected a string, a boolean, an integer number or null
ratio 1.5 => 3
ratio null => null
ratio 1n throws TypeError: ratio: x: expected a number or null
make => {"value":"3n","name":"n","at":{"x":"1n","y":"2n"},"tags":["a",null],"points":[{"x":"3n","y":"4n"}]}
make 30n throws TypeError: make: v: out of range
make undefined throws TypeError: make: n: expected a string or null
read => "n"
read null => null
read plain throws TypeError: read: m: expected a Maybe value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
tagsOf => ["a",null]
tagsOf frozen => false
origin null => null
origin m.at => {"x":"1n","y":"2n"}
origin plain throws TypeError: origin: p: expected a Point value or null
count => 2n
count bad throws TypeError: count: xs: expected an integer number or null
count 1.5 throws TypeError: count: xs: expected an integer number
greeter false => null
greeter true is a handle => true
use g => "hi x"
use null => "none"
use object => "js x"
use undefined throws TypeError: use: g: expected null or a Greeter handle or an object with its methods
use 3 throws TypeError: use: g: expected null or a Greeter handle or an object with its methods
open true => "yo x"
open false => {"message":"no"}
either handle => "yo e"
either string => "s:x"
either null => "nil"
either object => "obj e"
either 3 throws TypeError: either: g: expected a string, null or a Greeter handle or an object with its methods
either struct throws TypeError: either: g.greet: expected a function
lookup hit => "A"
lookup miss => "missing"
lookup 3 throws TypeError: Store.get: result: expected a string or null
lookup undefined throws TypeError: Store.get: result: expected a string or null
store => true
store saw => ["k",null,["a"],true]
later 8n => ["8n"]
later null => null
later undefined rejects TypeError: later: x: expected a bigint or null
later frozen => true
openLater true is a handle => "yo x"
openLater false => {"message":"no"}
grid 0 => null
grid 2 => [["2n"],["2n","2n"]]
grid frozen => true
none => null
"#;

#[test]
fn unions_cross_from_js() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let (dir, _) = built("host");
    run_host(&dir, HOST, EXPECTED);
}

#[test]
fn the_dts_spells_each_union() {
    let (_, dts) = built("dts");
    for line in [
        "export declare function find(s: string): string | null;",
        "export declare function half(x: bigint | null): bigint | null;",
        "export declare function pick(x: string | boolean | number | null): string;",
        "export declare function ratio(x: number | null): number | null;",
        "export declare function origin(p: Point | null): Point | null;",
        "export declare function tagsOf(m: Maybe): (string | null)[];",
        "export declare function count(xs: readonly (number | null)[]): bigint;",
        "export declare function total(xs: readonly bigint[] | null): bigint;",
        "export declare function greeter(on: boolean): Greeter | null;",
        "export declare function use(g: Greeter | { greet(who: string): string } | null): string;",
        "export declare function open(ok: boolean): Greeter | OpenFailed;",
        "export declare function either(g: Greeter | { greet(who: string): string } | string | null): string;",
        "export declare function store(s: Store | { get(key: string): string | null; put(key: string, value: string | null, also: readonly string[] | null): boolean }): boolean;",
        "export declare function later(x: bigint | null): Promise<bigint[] | null>;",
        "export declare function openLater(ok: boolean): Promise<Greeter | OpenFailed>;",
        "export declare function grid(n: bigint): Promise<bigint[][] | null>;",
        "export declare function none(): null;",
        "export declare function Point(fields: { readonly x: bigint; readonly y: bigint }): Point;",
        "  readonly $type: \"Maybe\";",
        "  readonly value: bigint | null;",
        "  readonly at: Point | null;",
        "  readonly tags: (string | null)[];",
        "  readonly points: Point[] | null;",
    ] {
        assert!(dts.lines().any(|l| l == line), "no `{line}` in:\n{dts}");
    }
}

const TS_HOST: &str = r#"import * as L from "./unions.mjs";
const a: string | null = L.find("a");
const h: bigint | null = L.half(null);
const p: string = L.pick(3) + L.pick("s") + L.pick(true) + L.pick(null);
// @ts-expect-error: `undefined` is not `null`
L.half(undefined);
// @ts-expect-error: a bigint is no member of `pick`
L.pick(3n);
const r: number | null = L.ratio(1.5);
const m = L.make(3n, null);
const n: string | null = m.name;
const at = m.at;
const x: bigint = at === null ? 0n : at.x;
const tags: (string | null)[] = L.tagsOf(m);
const c: bigint = L.count([1, null]);
// A list parameter is `readonly`: the library copies it.
const held: readonly (number | null)[] = Object.freeze([1, null]);
const c2: bigint = L.count(held);
const sum: bigint = L.total(Object.freeze([1n, 2n])) + L.total(null);
const g = L.greeter(true);
const used: string = L.use(g) + L.use(null) + L.use({ greet: (w: string) => w });
const o = L.open(true);
const failed: string = "message" in o ? o.message : L.use(o);
const e: string = L.either("x") + L.either(null) + ("message" in o ? "" : L.either(o));
// @ts-expect-error: an un-narrowed result may be the error
L.either(o);
const looked: string = L.lookup({ get: (k: string) => null, put: (k: string, v: string | null, also: readonly string[] | null) => true }, "k");
const later: Promise<bigint[] | null> = L.later(1n);
const grid: Promise<bigint[][] | null> = L.grid(2n);
const opened: Promise<L.Greeter | L.OpenFailed> = L.openLater(true);
const nothing: null = L.none();
export { a, h, p, r, n, x, tags, c, c2, sum, used, failed, e, looked, later, grid, opened, nothing };
"#;

#[test]
fn the_dts_type_checks_under_tsc_strict() {
    let (dir, _) = built("tsc");
    type_check(&dir, TS_HOST);
}

const STRUCTS: &str = include_str!("compiler_lsc2_n13/libraries/structs-library.lsc");

const STRUCTS_HOST: &str = r#"import * as L from "./structs.mjs";
const show = (v) => typeof v === "bigint" ? v + "n" : JSON.stringify(v, (k, x) => typeof x === "bigint" ? x + "n" : x);
const t = (label, f) => {
  try {
    console.log(`${label} => ${show(f())}`);
  } catch (e) {
    console.log(`${label} throws ${e.constructor.name}: ${e.message}`);
  }
};
const settle = async (label, p) => {
  try {
    console.log(`${label} => ${show(await p)}`);
  } catch (e) {
    console.log(`${label} rejects ${e.constructor.name}: ${e.message}`);
  }
};
const p = L.Point({ x: 1n, y: 2n });
t("Point", () => p);
t("Point $type", () => p.$type);
t("Point frozen", () => Object.isFrozen(p));
t("Point keys", () => Object.keys(p));
t("norm Point", () => L.norm(p));
t("Point missing y", () => L.Point({ x: 1n }));
t("Point y 200n", () => L.Point({ x: 1n, y: 200n }));
t("Point y 2", () => L.Point({ x: 1n, y: 2 }));
t("Point null", () => L.Point(null));
t("Point 3", () => L.Point(3));
t("Point promise", () => L.Point(Promise.resolve({ x: 1n, y: 2n })));
t("Point extra keys", () => L.norm(L.Point({ x: 1n, y: 2n, z: 3n })));
let reads = 0;
t("Point getter", () => L.Point({ get x() { reads++; return 4n; }, y: 5n }));
t("Point getter reads", () => reads);
class XY { get x() { return 6n; } }
const xy = new XY();
xy.y = 7n;
t("Point inherited x", () => L.norm(L.Point(xy)));
Object.prototype.y = 9n;
t("Point y on Object.prototype", () => L.Point({ x: 1n }));
delete Object.prototype.y;
t("norm plain", () => L.norm({ x: 1n, y: 2n }));
t("norm spread", () => L.norm({ ...p }));
t("spread $type", () => ({ ...p }).$type);
t("$type in", () => "$type" in p);
const tags = ["a"];
const line = L.Line({ from: p, to: L.Point({ x: 5n, y: 2n }), tags, note: null });
tags.push("b");
t("Line copies tags", () => L.span(line));
t("Line tags frozen", () => Object.isFrozen(line.tags));
t("Line from plain", () => L.Line({ from: { x: 1n, y: 2n }, to: p, tags: [], note: null }));
t("Line note missing", () => L.Line({ from: p, to: p, tags: [] }));
t("Line note", () => L.Line({ from: p, to: p, tags: [], note: "n" }).note);
t("Line tags bad", () => L.Line({ from: p, to: p, tags: ["a", 1], note: null }));
t("area Circle", () => L.area(L.Circle({ r: 2n })));
t("area Square", () => L.area(L.Square({ side: 3n })));
t("area plain", () => L.area({ r: 2n }));
t("area null", () => L.area(null));
t("shape true", () => L.shape(true).$type);
t("shape false", () => L.shape(false).$type);
t("parse origin", () => [L.parse("origin").$type, L.parse("origin")]);
t("parse x", () => [L.parse("x").$type, L.parse("x")]);
t("BadPoint", () => L.BadPoint({ message: "m" }).$type);
t("MySecret constructor", () => "MySecret" in L);
t("secret", () => [L.secret().$type, L.reveal(L.secret())]);
t("MyTimedOutError", () => [L.MyTimedOutError({ ms: 5n }).$type, L.late(L.MyTimedOutError({ ms: 5n }))]);
t("Odd", () => L.odd(L.Odd({ $constructor: "yes" })));
t("Odd keys", () => Object.keys(L.Odd({ $constructor: "yes" })));
t("Odd unmangled", () => L.Odd({ constructor: "yes" }));
t("fromSource", () => L.fromSource({ point: () => L.Point({ x: 8n, y: 1n }) }));
t("fromSource null", () => L.fromSource({ point: () => null }));
t("fromSource plain", () => L.fromSource({ point: () => ({ x: 8n, y: 1n }) }));
await settle("moved", L.moved(p, 3n).then((r) => [r.$type, r]));
await settle("moved off", L.moved(L.Point({ x: 99n, y: 0n }), 3n).then((r) => [r.$type, r]));
await settle("moved plain", L.moved({ x: 1n, y: 1n }, 3n));
t("proto $type", () => Object.getPrototypeOf(p).$type);
// The getter itself, called on primitives, null and undefined, gives undefined.
const typeGetter = (() => { for (let o = p; o; o = Object.getPrototypeOf(o)) { const d = Object.getOwnPropertyDescriptor(o, "$type"); if (d) return d.get; } })();
t("$type getter on non-objects", () => [5, "x", undefined, null, 5n, true].map((v) => typeGetter.call(v) === undefined));
"#;

const STRUCTS_EXPECTED: &str = r#"Point => {"x":"1n","y":"2n"}
Point $type => "Point"
Point frozen => true
Point keys => ["x","y"]
norm Point => 3n
Point missing y throws TypeError: Point.y: expected a bigint
Point y 200n throws TypeError: Point.y: out of range
Point y 2 throws TypeError: Point.y: expected a bigint
Point null throws TypeError: Point: expected an object with the fields of Point
Point 3 throws TypeError: Point: expected an object with the fields of Point
Point promise throws TypeError: Point: expected an object with the fields of Point, not a promise; an lsc value cannot wait for one
Point extra keys => 3n
Point getter => {"x":"4n","y":"5n"}
Point getter reads => 1
Point inherited x => 13n
Point y on Object.prototype throws TypeError: Point.y: expected a field of the object, not a built-in one
norm plain throws TypeError: norm: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
norm spread throws TypeError: norm: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
spread $type => undefined
$type in => true
Line copies tags => 5n
Line tags frozen => false
Line from plain throws TypeError: Line.from: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
Line note missing throws TypeError: Line.note: expected a string or null
Line note => "n"
Line tags bad throws TypeError: Line.tags: expected a string
area Circle => 12n
area Square => 9n
area plain throws TypeError: area: s: expected a Circle value or a Square value
area null throws TypeError: area: s: expected a Circle value or a Square value
shape true => "Circle"
shape false => "Square"
parse origin => ["Point",{"x":"0n","y":"0n"}]
parse x => ["BadPoint",{"message":"bad point: x"}]
BadPoint => "BadPoint"
MySecret constructor => false
secret => ["MySecret",7]
MyTimedOutError => ["MyTimedOutError","5n"]
Odd => "yes"
Odd keys => ["$constructor"]
Odd unmangled throws TypeError: Odd.$constructor: expected a string
fromSource => 8n
fromSource null => -1n
fromSource plain throws TypeError: Source.point: result: expected a Point value or null
moved => ["Point",{"x":"4n","y":"2n"}]
moved off => ["BadPoint",{"message":"off the edge"}]
moved plain rejects TypeError: moved: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
proto $type => undefined
$type getter on non-objects => [true,true,true,true,true,true]
"#;

/// A `pub struct`'s constructor, `$type`, and unions of structs
/// (tests/compiler_lsc2_n13/libraries/structs-library.lsc), from JS.
#[test]
fn structs_cross_from_js() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let (dir, _) = built_as("structs-host", STRUCTS, "structs");
    run_host(&dir, STRUCTS_HOST, STRUCTS_EXPECTED);
}

#[test]
fn the_dts_gives_constructors_and_type() {
    let (_, dts) = built_as("structs-dts", STRUCTS, "structs");
    for line in [
        "export declare function Point(fields: { readonly x: bigint; readonly y: bigint }): Point;",
        "export declare function Line(fields: { readonly from: Point; readonly to: Point; readonly tags: readonly string[]; readonly note: string | null }): Line;",
        "export declare function Tagged(fields: { readonly tags: readonly string[] | null }): Tagged;",
        "  readonly tags: string[] | null;",
        "export declare function area(s: Circle | Square): bigint;",
        "export declare function shape(round: boolean): Circle | Square;",
        "export declare function parse(s: string): BadPoint | Point;",
        "export declare function MyTimedOutError(fields: { readonly ms: bigint }): MyTimedOutError;",
        "export declare function Odd(fields: { readonly $constructor: string }): Odd;",
        "export declare function moved(p: Point, by: bigint): Promise<BadPoint | Point>;",
        "export declare interface MySecret {",
        "  readonly $type: \"MySecret\";",
        "  readonly $type: \"MyTimedOutError\";",
        "  readonly code: number;",
    ] {
        assert!(dts.lines().any(|l| l == line), "no `{line}` in:\n{dts}");
    }
    // Only a `pub struct` has a constructor.
    assert!(!dts.contains("function MySecret("), "{dts}");
}

const STRUCTS_TS_HOST: &str = r#"import * as L from "./structs.mjs";
const p: L.Point = L.Point({ x: 1n, y: 2n });
const t: "Point" = p.$type;
const n: bigint = L.norm(p);
// @ts-expect-error: a struct is frozen, and its fields are readonly
p.x = 3n;
// @ts-expect-error: a field is missing
L.Point({ x: 1n });
// @ts-expect-error: a plain object is no `Point`: it has no `$type`
L.norm({ x: 1n, y: 2n });
// @ts-expect-error: a struct that is not `pub` has no constructor
L.MySecret;
const s = L.shape(true);
let a = 0n;
switch (s.$type) {
  case "Circle":
    a = s.r;
    break;
  case "Square":
    a = s.side;
    break;
}
const r = L.parse("x");
const m: string = r.$type === "BadPoint" ? r.message : String(r.x);
const line: L.Line = L.Line({ from: p, to: p, tags: ["a"], note: null });
const note: string | null = line.note;
// A struct's list field is `readonly` in its constructor's object: the constructor copies it.
const kept: ReadonlyArray<string> = ["b"];
const line2: L.Line = L.Line({ from: p, to: p, tags: kept, note: null });
const tagged: bigint = L.tagCount(L.Tagged({ tags: kept })) + L.tagCount(L.Tagged({ tags: null }));
const secret: L.MySecret = L.secret();
const code: number = L.reveal(secret);
const late: bigint = L.late(L.MyTimedOutError({ ms: 5n }));
const odd: string = L.odd(L.Odd({ $constructor: "yes" }));
const from: bigint = L.fromSource({ point: () => null });
const moved: Promise<L.Point | L.BadPoint> = L.moved(p, 1n);
export { t, n, a, m, note, line2, tagged, code, late, odd, from, moved };
"#;

#[test]
fn the_structs_dts_type_checks_under_tsc_strict() {
    let (dir, _) = built_as("structs-tsc", STRUCTS, "structs");
    type_check(&dir, STRUCTS_TS_HOST);
}

/// Each union that cannot cross fails the build with a message that names
/// it (tests/compiler_lsc2_n13/libraries/refuse-union-*.lsc).
#[test]
fn refusals() {
    let cases = [
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-ambiguous-number.lsc"),
            "exporting a `float64 | int32` value, whose members `float64` and `int32` are both a JS number (wrap one in a struct)",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-two-lists.lsc"),
            "exporting a `List<str> | List<int>` value, whose members `List<str>` and `List<int>` are both a JS array (wrap one in a struct)",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-two-interfaces.lsc"),
            "exporting a `G | H | null` value, whose members `G` and `H` are both interfaces, which a JS object could implement both of (return one from another export)",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-interface-field.lsc"),
            "exported struct field `Kennel.pet` of type `Named | null`",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-interface-list.lsc"),
            "an exported parameter of type `List<Named | null>`",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-nested-list-param.lsc"),
            "an exported parameter of type `List<List<int>>`",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-list-element-list.lsc"),
            "an exported parameter of type `List<List<int> | null>`",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-builtin-error.lsc"),
            "exporting the built-in `TimedOutError` (declare the library's own struct or `error struct` with the fields the host needs)",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-builtin-error-waiting.lsc"),
            "exporting the built-in `TimedOutError` (declare the library's own struct or `error struct` with the fields the host needs)",
        ),
        (
            include_str!("compiler_lsc2_n13/libraries/refuse-union-field-bytes.lsc"),
            "exported struct field `Blob.data` of type `Bytes`",
        ),
        // An exported struct named `Promise` beside a host requirement that waits, whose interface member
        // the `.d.ts` writes with `Promise<T>`.
        (
            include_str!("compiler_lsc2_n13/libraries/struct-promise-host.lsc"),
            "exporting struct `Promise` beside a waiting export or a host requirement that waits (rename the struct)",
        ),
    ];
    // The Rust lsc's library gave the message alone; lsc renders it with
    // its place, so each is looked for in the build's standard error.
    for (source, says) in cases {
        match compile_to_js(source) {
            Ok(_) => panic!("built, but must not: {says}"),
            Err(e) => {
                let message = format!("{says}: not yet on the node target");
                assert!(e.contains(&message), "{e}; expected {message}");
            }
        }
    }
    // A module namespace with a `then` export is a thenable, which
    // `await import()` would call.
    let then = include_str!("compiler_lsc2_n13/libraries/refuse-struct-then.lsc");
    match compile_to_js(then) {
        Ok(_) => panic!("`pub struct then` built"),
        Err(e) => {
            let message = "`pub struct then` cannot be a node export: its constructor would be the module's `then`, which `await import()` calls; rename the struct";
            assert!(e.contains(message), "{e}; expected {message}");
        }
    }
    // A struct with `fn new`: its exported constructor would build it from the host's fields without `new`.
    let made = include_str!("compiler_lsc2_n13/libraries/refuse-struct-new.lsc");
    match compile_to_js(made) {
        Ok(_) => panic!("`pub struct Name` with `fn new` built"),
        Err(e) => {
            let message = "`Name` has `fn new`, so a node export cannot build it from its fields: the host would skip `new`";
            assert!(e.contains(message), "{e}; expected {message}");
        }
    }
    // A struct the boundary reaches whose name TypeScript reserves, `pub`
    // or not: no `.d.mts` could declare its type.
    for (source, name) in [
        (include_str!("compiler_lsc2_n13/libraries/refuse-struct-reserved.lsc"), "delete"),
        (include_str!("compiler_lsc2_n13/libraries/refuse-struct-default.lsc"), "default"),
        (include_str!("compiler_lsc2_n13/libraries/refuse-struct-ts-type.lsc"), "string"),
    ] {
        match compile_to_js(source) {
            Ok(_) => panic!("struct `{name}` built"),
            Err(e) => {
                let message = format!(
                    "struct `{name}` cannot cross a node export: TypeScript reserves the name `{name}`, so the library's `.d.mts` could not declare its type; rename the struct"
                );
                assert!(e.contains(&message), "{e}; expected {message}");
            }
        }
    }
    // A word JS reserves only in strict mode is a name a declaration file
    // may use (`tsc --strict` 5.9.3), so `pub struct static` builds.
    let reserved = include_str!("compiler_lsc2_n13/libraries/refuse-struct-reserved.lsc");
    if let Err(e) = compile_to_js(&reserved.replace("delete", "static")) {
        panic!("`pub struct static` did not build: {e}");
    }
}
