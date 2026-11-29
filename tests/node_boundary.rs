//! The TypeScript boundary: every exported function checks its arguments
//! before its body runs, and a malformed value throws `TypeError` rather
//! than running. This drives the built `.mjs` module directly, past
//! `1.5`, `NaN`, a mismatched-kind `5n`, a `Proxy`, and a getter object.
//! Each module is built by the lsc under test. The checks of the compile
//! errors an export meets, which asked the Rust lsc's library for its
//! diagnostic, went with the Rust lsc's sources.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A node build of one source: the module, and a library's `.d.mts`
/// declarations (empty for a program).
struct Js {
    js: String,
    dts: String,
}

/// Builds `source` with `lsc build --dev --target node`, as a program with
/// `--main` when `main` is set and as a library otherwise.
fn node_build(source: &str, main: bool) -> Js {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("node_boundary_build_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut command = lsc_bin();
    command.current_dir(&dir).args(["build", "--dev", "--target", "node"]);
    if main {
        command.arg("--main");
    }
    let build = command.args(["main.lsc", "-o", "out.mjs"]).output().unwrap();
    assert!(build.status.success(), "build failed: {}", String::from_utf8_lossy(&build.stderr));
    Js {
        js: std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
        dts: std::fs::read_to_string(dir.join("out.d.mts")).unwrap_or_default(),
    }
}

/// A library build of `source`.
fn build_js(source: &str) -> Js {
    node_build(source, false)
}

/// A program build of `source`.
fn build_js_main(source: &str) -> Js {
    node_build(source, true)
}

const SOURCE: &str = "
struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

pub fn addSmall(a: int32) -> int32:
  a.add(1, wrap)

pub fn negate(b: bool) -> bool:
  not b

pub fn shout(s: str) -> str:
  s

pub fn sumPoint(p: Point) -> int:
  p.x + p.y

fn main[log]():
  print(addSmall(1))
";

const DRIVER: &str = r#"
import * as m from "./program.mjs";

const cases = [
  ["addSmall(1.5)", () => m.addSmall(1.5)],
  ["addSmall(NaN)", () => m.addSmall(NaN)],
  ["addSmall(5n)", () => m.addSmall(5n)],
  ["negate(1)", () => m.negate(1)],
  ["shout(5)", () => m.shout(5)],
  // A lone, unpaired surrogate is not well-formed UTF-16 (native could
  // never have produced or accepted it either), so `$checkString` must
  // reject it via `isWellFormed()`, not just check `typeof`.
  ["shout(lone surrogate)", () => m.shout("\uD800")],
  ["sumPoint(Proxy)", () => m.sumPoint(new Proxy({}, {}))],
  ["sumPoint(getter object)", () => m.sumPoint({ get x() { return 1; }, y: 2 })],
  ["sumPoint({})", () => m.sumPoint({})],
];

let failed = 0;
for (const [label, thunk] of cases) {
  try {
    const v = thunk();
    console.log(`FAIL ${label}: did not throw, returned ${v}`);
    failed++;
  } catch (e) {
    if (e instanceof TypeError) {
      console.log(`PASS ${label}: ${e.message}`);
    } else {
      console.log(`FAIL ${label}: threw ${e.constructor.name} (${e.message}), not TypeError`);
      failed++;
    }
  }
}
// A well-formed call still runs normally: the checks above never leave the
// boundary itself broken.
if (m.addSmall(1) !== 2) {
  console.log(`FAIL addSmall(1): expected 2, got ${m.addSmall(1)}`);
  failed++;
} else {
  console.log("PASS addSmall(1) still runs");
}

// A struct boundary check's error names the STRUCT type expected ("Point"), not just the
// function/parameter it failed in: naming only the function leaves the caller unable to tell what
// shape was expected (the struct error names the function, not the struct).
try {
  m.sumPoint({});
  console.log("FAIL sumPoint({}) naming check: did not throw");
  failed++;
} catch (e) {
  if (e instanceof TypeError && e.message.includes("Point")) {
    console.log(`PASS sumPoint({}) error names the struct: ${e.message}`);
  } else {
    console.log(`FAIL sumPoint({}) error does not name the struct: ${e.message}`);
    failed++;
  }
}
process.exit(failed === 0 ? 0 : 1);
"#;

#[test]
fn boundary_checks_throw_type_error() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "boundary checks did not all pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

// A struct's `List` field is a value the caller keeps its own reference to
// independent of the frozen struct object (freezing `o` never freezes an
// array held *by* one of `o`'s fields). Once a struct crosses back out to
// the caller from one export, the caller can mutate that array in place and
// hand the same (now-corrupted, or getter-trapped) struct into a second
// export -- which must re-validate every list element again, never trust a
// brand check alone.
const STRUCT_LIST_SOURCE: &str = "
struct Bag:
  items: List<int in 0..10>

pub fn makeBag(x: int in 0..10) -> Bag:
  Bag(items: [x])

pub fn firstItem(b: Bag) -> int in -1..10:
  b.items.get(0) ?: -1

fn main[log]():
  print(firstItem(makeBag(5)))
";

#[test]
fn struct_list_field_is_revalidated_at_every_boundary_crossing() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(STRUCT_LIST_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_struct_list_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, STRUCT_LIST_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "struct list-field boundary checks did not all pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

// A named-width conversion call's result must carry the SAME runtime representation (`typeof ===
// "bigint"`) as its declared type promises in the emitted `.d.ts`, not just print the same digits:
// `int64(3 + 4)` was silently returning a plain JS `number` (because the coercion picked its "from"
// representation off a separately recomputed declared type for the argument, rather than off how
// the argument was actually rendered) even though the `.d.ts` said `bigint` -- a genuine
// declared-vs-actual contract violation at the export boundary, not a printable difference (`.lsc`
// `print()` cannot observe `typeof`, so this must run the compiled `.mjs` directly) (the .d.ts must
// not say bigint for a fn that returns number).
const TYPEOF_SOURCE: &str = "
pub fn helper() -> int64:
  int64(3 + 4)

fn main[log]():
  print(helper())
";

#[test]
fn conversion_call_result_matches_its_declared_bigint_representation() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(TYPEOF_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_typeof_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, TYPEOF_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "conversion-call typeof check did not pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const TYPEOF_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
const v = m.helper();
if (typeof v !== "bigint") {
  console.log(`FAIL helper(): expected typeof "bigint", got typeof ${typeof v} (value ${v})`);
  failed++;
} else if (v !== 7n) {
  console.log(`FAIL helper(): expected 7n, got ${v}`);
  failed++;
} else {
  console.log("PASS helper() returns 7n as a genuine bigint");
}
process.exit(failed === 0 ? 0 : 1);
"#;

// LightScript integers have no signed zero, so a division that
// mathematically lands on zero from the negative side (`-1 / 1000`
// truncates to `0`, not `-1`) must normalize the JS `number` result to
// plain `0`, not leave the raw `-0` a bare `Math.trunc` would produce:
// `-0` is `==`/`===` `0` and prints the same, but `1 / v` still picks up
// its sign (`-Infinity` instead of `Infinity`), which a real division
// later in the same program could observe: "half(-0) returns -0".
const NEG_ZERO_SOURCE: &str = "
pub fn i8r(a: int8) -> int8:
  a

pub fn negZero() -> int32:
  -1 / 1000

fn main[log]():
  print(negZero())
";

#[test]
fn integer_division_normalizes_negative_zero() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(NEG_ZERO_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_neg_zero_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, NEG_ZERO_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "negative-zero normalization check did not pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const NEG_ZERO_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
const v = m.negZero();
if (Object.is(v, -0)) {
  console.log(`FAIL negZero(): result is -0, not normalized`);
  failed++;
} else if (v !== 0) {
  console.log(`FAIL negZero(): expected 0, got ${v}`);
  failed++;
} else if (1 / v !== Infinity) {
  console.log(`FAIL negZero(): 1/v = ${1 / v}, expected Infinity (v carries a negative sign)`);
  failed++;
} else {
  console.log("PASS negZero() is a normalized plain 0");
}
const w = m.i8r(-0);
if (!Object.is(w, 0)) {
  console.log(`FAIL i8r(-0): an int export returned ${Object.is(w, -0) ? "-0" : w}`);
  failed++;
} else {
  console.log("PASS i8r(-0) returns a plain 0");
}
process.exit(failed === 0 ? 0 : 1);
"#;

const STRUCT_LIST_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;

// Attack 1: mutate a returned struct's list field array in place (the
// array is not frozen, only the struct object itself is), then pass it
// back into a second export expecting each element to still be a
// validated `int in 0..10`.
const b = m.makeBag(5n);
b.items[0] = "not an int";
try {
  const r = m.firstItem(b);
  console.log(`FAIL corrupted element: did not throw, returned ${JSON.stringify(r)} (typeof ${typeof r})`);
  failed++;
} catch (e) {
  if (e instanceof TypeError) {
    console.log(`PASS corrupted element: ${e.message}`);
  } else {
    console.log(`FAIL corrupted element: threw ${e.constructor.name} (${e.message}), not TypeError`);
    failed++;
  }
}

// Attack 2: install a hostile getter directly on the array's own index 0.
// The check must reject it outright (a boundary check never runs
// attacker-controlled code merely by reading a value) rather than invoke
// it, whether from inside the check or from inside the function body.
const b2 = m.makeBag(3n);
let leaked = false;
Object.defineProperty(b2.items, 0, { get() { leaked = true; return 7n; }, configurable: true });
try {
  const r2 = m.firstItem(b2);
  console.log(`FAIL getter element: did not throw, returned ${JSON.stringify(r2)}, leaked=${leaked}`);
  failed++;
} catch (e) {
  if (e instanceof TypeError && !leaked) {
    console.log(`PASS getter element: ${e.message}, leaked=${leaked}`);
  } else {
    console.log(`FAIL getter element: threw ${e.constructor.name} (${e.message}), leaked=${leaked}`);
    failed++;
  }
}

// Attack 3: overwrite the array's own index 0 directly with a plain,
// well-typed `bigint` that is inside the FULL `int` width but outside the
// field's declared `0..10` range -- the check must still enforce the
// declared range at this boundary, not just accept
// anything of the right JS type.
const b3 = m.makeBag(2n);
b3.items[0] = 999n;
try {
  const r3 = m.firstItem(b3);
  console.log(`FAIL out-of-declared-range element: did not throw, returned ${r3}`);
  failed++;
} catch (e) {
  if (e instanceof TypeError) {
    console.log(`PASS out-of-declared-range element: ${e.message}`);
  } else {
    console.log(`FAIL out-of-declared-range element: threw ${e.constructor.name} (${e.message}), not TypeError`);
    failed++;
  }
}

// Attack 4: combine a getter-trapped index with a patched `Object.prototype.value`.
// `Object.getOwnPropertyDescriptor` always returns an object with `Object.prototype` as its own prototype,
// so a plain `"value" in d` check (rather than an OWN-property check) is fooled into reading the inherited
// `5n` as though the index genuinely held it -- and `5n` is deliberately a value the field's declared
// `0..10` range would itself accept, so only rejecting the untrusted shape at all (never an own data
// property) catches this, not a downstream range check.
const b4 = m.makeBag(3n);
const origValueDesc = Object.getOwnPropertyDescriptor(Object.prototype, "value");
Object.defineProperty(Object.prototype, "value", { __proto__: null, value: 5n, configurable: true });
let leaked4 = false;
Object.defineProperty(b4.items, 0, {
  __proto__: null,
  get() {
    leaked4 = true;
    return 999n;
  },
  enumerable: true,
  configurable: true,
});
try {
  const r4 = m.firstItem(b4);
  console.log(
    `FAIL Object.prototype.value bypass: did not throw, returned ${r4} (typeof ${typeof r4}), leaked=${leaked4}`
  );
  failed++;
} catch (e) {
  if (e instanceof TypeError && !leaked4) {
    console.log(`PASS Object.prototype.value bypass: ${e.message}, leaked=${leaked4}`);
  } else {
    console.log(`FAIL Object.prototype.value bypass: threw ${e.constructor.name} (${e.message}), leaked=${leaked4}`);
    failed++;
  }
} finally {
  if (origValueDesc) Object.defineProperty(Object.prototype, "value", origValueDesc);
  else delete Object.prototype.value;
}

// Attack 5: a patched `Object.prototype.get`. The struct
// check the compiler emits rebuilds each list slot with a descriptor
// literal; without `__proto__: null` that literal inherits `get`, and
// `defineProperty` throws "Cannot both specify accessors and a value".
const b5 = m.makeBag(1n);
Object.defineProperty(Object.prototype, "get", { __proto__: null, value() { return 0n; }, configurable: true });
let r5, e5;
try {
  r5 = m.firstItem(b5);
} catch (e) {
  e5 = e;
} finally {
  delete Object.prototype.get;
}
if (e5 || r5 !== 1n) {
  console.log(`FAIL Object.prototype.get patch: ${e5 ? e5.message : `returned ${r5}`}`);
  failed++;
} else {
  console.log("PASS Object.prototype.get patch: firstItem still returns 1n");
}

// A well-formed struct still runs normally: the checks above never leave
// the boundary itself broken.
const good = m.makeBag(7n);
const v = m.firstItem(good);
if (v !== 7n) {
  console.log(`FAIL well-formed bag: expected 7n, got ${v}`);
  failed++;
} else {
  console.log("PASS well-formed bag still runs");
}

process.exit(failed === 0 ? 0 : 1);
"#;

// An export's `$checkInt` must enforce the DECLARED range (`int in 0..2`),
// not just the type's full bit width: a value inside the full width but
// outside the narrower declared range must still throw. The checker only
// proves the narrower range where it can see every call site -- an
// export's caller, driving the compiled `.mjs` directly, is exactly the
// case it cannot see, so this bypasses `.lsc`'s own compile-time range
// checking on purpose: "jsgen.rs ~360 and ~269 pass only bits/signedness to $checkInt".
const DECLARED_RANGE_SOURCE: &str = "
pub fn pick(i: int in 0..2) -> int:
  i

pub fn small(a: int8 in 0..5) -> int8:
  a

fn main[log]():
  print(pick(1))
";

#[test]
fn export_checks_enforce_the_declared_range_not_just_the_full_width() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(DECLARED_RANGE_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_declared_range_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, DECLARED_RANGE_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "declared-range boundary checks did not all pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const DECLARED_RANGE_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;

// `pick`'s parameter is `int in 0..2`: the default `int` is 64-bit
// signed, far wider than Number.isSafeInteger's range, so the export
// takes a `bigint`. `5n` is a valid, in-range bigint for the FULL `int`
// width, but outside the declared `0..2` -- must still throw.
try {
  const r = m.pick(5n);
  console.log(`FAIL pick(5n): did not throw, returned ${r}`);
  failed++;
} catch (e) {
  if (e instanceof TypeError) {
    console.log(`PASS pick(5n): ${e.message}`);
  } else {
    console.log(`FAIL pick(5n): threw ${e.constructor.name} (${e.message}), not TypeError`);
    failed++;
  }
}
if (m.pick(2n) !== 2n) {
  console.log(`FAIL pick(2n): expected 2n, got ${m.pick(2n)}`);
  failed++;
} else {
  console.log("PASS pick(2n) at the declared upper bound still runs");
}

// `small`'s parameter is `int8 in 0..5`: `int8`'s full width (-128..127)
// fits a safe `number`, so the export takes a plain `number`. `100` is a
// valid, in-range number for the FULL `int8` width, but outside the
// declared `0..5` -- must still throw.
try {
  const r = m.small(100);
  console.log(`FAIL small(100): did not throw, returned ${r}`);
  failed++;
} catch (e) {
  if (e instanceof TypeError) {
    console.log(`PASS small(100): ${e.message}`);
  } else {
    console.log(`FAIL small(100): threw ${e.constructor.name} (${e.message}), not TypeError`);
    failed++;
  }
}
if (m.small(5) !== 5) {
  console.log(`FAIL small(5): expected 5, got ${m.small(5)}`);
  failed++;
} else {
  console.log("PASS small(5) at the declared upper bound still runs");
}

process.exit(failed === 0 ? 0 : 1);
"#;

// The `.d.ts` must declare every struct type it names, including one only reachable *transitively*
// -- through another struct's field, not directly through an exported function's own signature --
// so a consumer's `tsc` never sees an undeclared type name (`Pt`, `Bag`, ...) it has to guess the
// shape of (a `.d.ts` that references Pt/Bag without declaring them). This is a pure text check on
// the generated `.d.ts`, so it needs no `node` and is never skipped.
const NESTED_STRUCT_SOURCE: &str = "
struct Pt:
  x: int in -100..100
  y: int in -100..100

struct Bag:
  center: Pt

pub fn makeBag(x: int in -100..100, y: int in -100..100) -> Bag:
  Bag(center: Pt(x: x, y: y))

fn main[log]():
  print(1)
";

#[test]
fn dts_declares_every_struct_type_it_references_including_transitively() {
    let output = build_js(NESTED_STRUCT_SOURCE);
    for name in ["Bag", "Pt"] {
        assert!(
            output.dts.contains(&format!("export declare interface {name} {{")),
            "`.d.ts` references `{name}` without declaring it:\n{}",
            output.dts
        );
    }
}

// A float crossing the boundary must be a genuine `number` primitive, and
// a float32 one must be exactly representable in float32 -- in an
// exported parameter and in a struct's list field alike. The list-field
// case used to fall through `emit_struct_check`'s pass-through arm
// unchecked: `b.xs[0] = "hello"` then printed `inf`, a `valueOf` element
// ran inside the function body, and a float32 list accepted `0.1`; the
// `.d.ts` typed both lists `unknown`.
const FLOAT_SOURCE: &str = "
struct Samples:
  xs: List<float64>
  ys: List<float32>

pub fn makeSamples() -> Samples:
  Samples(xs: [1.5], ys: [0.5])

pub fn firstX(s: Samples) -> float64:
  s.xs.get(0) ?: -1.0

pub fn firstY(s: Samples) -> float32:
  s.ys.get(0) ?: -1.0

pub fn showX(s: Samples) -> str:
  (s.xs.get(0) ?: -1.0).text()

pub fn half(x: float64) -> float64:
  x / 2.0

pub fn half32(x: float32) -> float32:
  x / 2.0

fn main[log]():
  print(half(3.0))
";

const FLOAT_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
function expectTypeError(label, thunk, extra) {
  try {
    const v = thunk();
    console.log(`FAIL ${label}: did not throw, returned ${String(v)}`);
    failed++;
  } catch (e) {
    if (e instanceof TypeError && (!extra || extra())) {
      console.log(`PASS ${label}: ${e.message}`);
    } else {
      console.log(`FAIL ${label}: threw ${e.constructor.name} (${e.message})`);
      failed++;
    }
  }
}
function expectValue(label, thunk, want) {
  let v;
  try {
    v = thunk();
  } catch (e) {
    console.log(`FAIL ${label}: threw ${e.constructor.name} (${e.message})`);
    failed++;
    return;
  }
  if (Object.is(v, want)) {
    console.log(`PASS ${label}: ${String(v)}`);
  } else {
    console.log(`FAIL ${label}: expected ${String(want)}, got ${String(v)}`);
    failed++;
  }
}

// Exported float parameters.
expectTypeError("half(\"1\")", () => m.half("1"));
expectTypeError("half(1n)", () => m.half(1n));
let leakedParam = false;
expectTypeError(
  "half(valueOf object)",
  () => m.half({ valueOf() { leakedParam = true; return 1; } }),
  () => !leakedParam
);
expectTypeError("half32(0.1)", () => m.half32(0.1));
expectValue("half(3)", () => m.half(3), 1.5);
expectValue("half32(3)", () => m.half32(3), 1.5);
expectValue("half32(NaN)", () => m.half32(NaN), NaN);
expectValue("half32(Infinity)", () => m.half32(Infinity), Infinity);

// Struct list fields: the caller can still mutate the list arrays of a
// struct it got back from `makeSamples`.
const a = m.makeSamples();
a.xs[0] = "hello";
expectTypeError("xs[0] = \"hello\" (showX)", () => m.showX(a));
const b = m.makeSamples();
let leaked = false;
b.xs[0] = { valueOf() { leaked = true; return 2; } };
expectTypeError("xs[0] = valueOf object", () => m.firstX(b), () => !leaked);
const c = m.makeSamples();
c.xs[0] = 5n;
expectTypeError("xs[0] = 5n", () => m.firstX(c));
const d = m.makeSamples();
d.ys[0] = 0.1;
expectTypeError("ys[0] = 0.1 (not a float32)", () => m.firstY(d));
const e = m.makeSamples();
e.ys[0] = NaN;
expectValue("ys[0] = NaN is a float32", () => m.firstY(e), NaN);
const f = m.makeSamples();
f.ys[0] = 0.25;
expectValue("ys[0] = 0.25", () => m.firstY(f), 0.25);
expectValue("well-formed samples", () => m.firstX(m.makeSamples()), 1.5);

process.exit(failed === 0 ? 0 : 1);
"#;

#[test]
fn float_values_are_checked_at_the_boundary() {
    let output = build_js(FLOAT_SOURCE);
    for field in ["xs: number[];", "ys: number[];"] {
        assert!(output.dts.contains(field), "`.d.ts` lacks `{field}`:\n{}", output.dts);
    }
    assert!(!output.dts.contains("unknown"), "`.d.ts` still types a field `unknown`:\n{}", output.dts);
    for decl in ["half(x: number): number;", "half32(x: number): number;"] {
        assert!(output.dts.contains(decl), "`.d.ts` lacks `{decl}`:\n{}", output.dts);
    }
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_float_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, FLOAT_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "float boundary checks did not all pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

// Slice 3: a struct check tells struct types apart. Every struct of this
// module carries the runtime brand, so the brand alone let a `Label` pass
// where a `Point` was declared; the check now also compares the struct's
// recorded type name (`$isStruct`).
const STRUCT_KIND_SOURCE: &str = "
struct Point:
  x: int in 0..10

struct Label:
  x: int in 0..10

pub fn makeLabel() -> Label:
  Label(x: 3)

pub fn makePoint() -> Point:
  Point(x: 4)

pub fn readPoint(p: Point) -> int:
  p.x

fn main[log]():
  print(readPoint(Point(x: 1)))
";

const STRUCT_KIND_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
try {
  const v = m.readPoint(m.makeLabel());
  console.log(`FAIL readPoint(Label): did not throw, returned ${v}`);
  failed++;
} catch (e) {
  if (e instanceof TypeError && e.message.includes("Point")) {
    console.log(`PASS readPoint(Label): ${e.message}`);
  } else {
    console.log(`FAIL readPoint(Label): threw ${e.constructor.name} (${e.message})`);
    failed++;
  }
}
if (m.readPoint(m.makePoint()) !== 4n) {
  console.log("FAIL readPoint(Point) did not return 4n");
  failed++;
}
process.exit(failed === 0 ? 0 : 1);
"#;

#[test]
fn struct_check_rejects_a_different_struct_type() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(STRUCT_KIND_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_struct_kind_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, STRUCT_KIND_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "struct kind boundary check did not pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

// A struct is made by the runtime's `$Struct` class, whose prototype the runtime empties and freezes
// (compiler/lsc2/carried/jsgen-runtime.js). A host must reach no constructor from a struct, so it cannot
// brand objects of its own, and it must not change the prototype chain, so a field store in `$make_Point`
// cannot reach a host's setter. Without `delete $structProto.constructor` the first checks fail; without
// `$ObjectFreeze($structProto)` the frozen and `setPrototypeOf` checks, and `readPoint`, fail.
const STRUCT_PROTO_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
const fail = (what) => { console.log(`FAIL ${what}`); failed++; };
const p = m.makePoint();
const proto = Object.getPrototypeOf(p);
if (p.constructor !== undefined) fail(`a struct's constructor is ${typeof p.constructor}`);
if (Object.getPrototypeOf(proto) !== null) fail("the struct prototype has a prototype");
// Its one key is the `$type` getter.
const keys = Reflect.ownKeys(proto);
if (keys.length !== 1 || keys[0] !== "$type") fail(`the struct prototype has keys ${String(keys)}`);
if (typeof Object.getOwnPropertyDescriptor(proto, "$type").get !== "function") fail("`$type` is no getter");
if (p.$type !== "Point") fail(`p.$type is ${p.$type}`);
if (!Object.isFrozen(proto)) fail("the struct prototype is not frozen");
try {
  Object.setPrototypeOf(proto, { __proto__: null, set x(v) {}, get x() { return 9n; } });
  fail("the host replaced the struct prototype's prototype");
} catch (e) {
  if (!(e instanceof TypeError)) fail(`setPrototypeOf threw ${e.constructor.name}`);
}
if (m.readPoint(m.makePoint()) !== 4n) fail("readPoint(makePoint()) is not 4n");
process.exit(failed === 0 ? 0 : 1);
"#;

#[test]
fn a_struct_leads_to_no_constructor_and_a_frozen_empty_prototype() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(STRUCT_KIND_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_struct_proto_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, STRUCT_PROTO_DRIVER).unwrap();

    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "struct prototype check did not pass:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// Slice T5: an export that waits, directly or through a callee, returns a `Promise`. Its wrapper
/// checks and copies every argument inside a `try` whose `catch` returns a rejected promise, then
/// starts a root call with `$runExport`; the `.d.ts` says `Promise<T>`. A plain export keeps its
/// synchronous wrapper. This replaces slice T1's `waiting_exports_cannot_cross_an_export`; the host
/// behavior is in `tests/node_waiting_exports.rs`.
#[test]
fn waiting_exports_return_promises() {
    let source = "fn one() -> int:\n  1\n\nfn g[task]() -> int:\n  (task one()).await\n\npub fn direct[task](n: int32) -> int:\n  (task one()).await\n\npub fn indirect[task](xs: List<int32>) -> int:\n  g().await\n\npub fn plain(xs: List<int32>) -> int32:\n  xs.get(0) ?: 0\n\nfn main[log]():\n  print(1)\n";
    let output = build_js(source);
    for line in [
        "export declare function direct(n: number): Promise<bigint>;",
        "export declare function indirect(xs: readonly number[]): Promise<bigint>;",
        "export declare function plain(xs: readonly number[]): number;",
    ] {
        assert!(output.dts.contains(line), "the .d.ts lacks `{line}`:\n{}", output.dts);
    }
    for text in [
        // Every statement after the wrapper's first runs inside a `try`, and the `catch` has its own, so no
        // stack overflow after entry throws. The first saves `$adopting`, which the `try` clears and its
        // `finally` restores.
        "function $e_direct($v_n) {\n  const $up = $adopting;\n  try {\n    $adopting = null;\n    $v_n = $checkInt($v_n, true, -2147483648n, 2147483647n, \"direct: n\");\n    return $runExport(\"direct\", $f_direct($v_n), null);\n  } catch ($e) {\n    try {\n      return $rejected($e);\n    } catch ($e2) {\n      return $noStack;\n    }\n  } finally {\n    $adopting = $up;\n  }\n}\n",
        "    $v_xs = $lp0;\n    return $runExport(\"indirect\", $f_indirect($v_xs), null);\n  } catch ($e) {",
        "function $e_plain($v_xs) {\n  const $up = $adopting;\n  try {\n    $adopting = null;\n    $checkList($v_xs, \"plain: xs\");\n",
        "    $v_xs = $lp0;\n    return $f_plain($v_xs);\n  } finally {\n    $adopting = $up;\n  }\n}\n",
    ] {
        assert!(output.js.contains(text), "the library lacks:\n{text}");
    }
    // A waiting library is still a library: no kill path, no listener, no
    // exit status, no standard error.
    for name in KILL_PATH_NAMES.iter().chain(EXIT_STATUS_NAMES) {
        assert!(!output.js.contains(name), "a library with waiting exports contains `{name}`");
    }
}

// Section 3.14.6 items 4.1 and 4.2: `lsc run` is the only host the runtime may kill. A module that
// another program imports must not run `main`, install a process listener, or take a kill path (a
// host that imported a `pub fn add` plus `main[log]` and threw later from a `setTimeout` died with
// SIGKILL, and its own exit handler never ran).

/// Builds `source` into `dir/program.mjs`, writes `host` beside it as
/// `host.mjs`, and runs the host under `node`, so the module is imported,
/// never the process entry.
fn run_importing_host(name: &str, source: &str, host: &str) -> std::process::Output {
    let output = build_js(source);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let host_path = dir.join("host.mjs");
    std::fs::write(&host_path, host).unwrap();
    Command::new("node").arg(&host_path).output().unwrap()
}

fn assert_exited_on_its_own(run: &std::process::Output, code: i32, label: &str) {
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(
        (run.status.code(), run.status.signal()),
        (Some(code), None),
        "{label}: expected exit status {code} and no signal\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

const LIBRARY_WITH_MAIN: &str = "
pub fn plus(a: int32, b: int32) -> int32:
  a.add(b, wrap)

fn main[log]():
  print(\"main ran\")
";

const THROWING_HOST: &str = r#"
import { writeSync } from "node:fs";
import * as m from "./program.mjs";

writeSync(1, `listeners ${process.listenerCount("uncaughtException")} ${process.listenerCount("beforeExit")}\n`);
writeSync(1, `add ${m.plus(2, 3)}\n`);
process.on("exit", (code) => writeSync(1, `host exit handler ran with ${code}\n`));
setTimeout(() => {
  throw new Error("host boom");
}, 10);
"#;

#[test]
fn an_imported_module_never_runs_main_or_kills_a_throwing_host() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let run = run_importing_host("node_import_throwing_host", LIBRARY_WITH_MAIN, THROWING_HOST);
    assert_exited_on_its_own(&run, 1, "a host that throws after importing a module with `main`");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "listeners 0 0\nadd 5\nhost exit handler ran with 1\n",
        "the import ran `main` or installed a listener, or the host's exit handler did not run"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("host boom"), "node did not report the host's own error: {stderr}");
    assert!(!stderr.contains("lsc: runtime error"), "the runtime took its abort path in a host: {stderr}");
}

const BAD_ARGUMENT_HOST: &str = r#"
import { writeSync } from "node:fs";
import * as m from "./program.mjs";

let caught = "nothing";
try {
  m.plus("2", 3);
} catch (e) {
  caught = e instanceof TypeError ? "TypeError" : `${e.constructor.name}`;
}
writeSync(1, `caught ${caught}\n`);
process.on("exit", (code) => writeSync(1, `exit ${code}\n`));
m.plus(1.5, 3);
"#;

#[test]
fn a_bad_argument_from_an_importing_host_is_a_catchable_type_error() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let run = run_importing_host("node_import_bad_argument", LIBRARY_WITH_MAIN, BAD_ARGUMENT_HOST);
    // The caught call gives a `TypeError`; the uncaught one ends the host
    // as node ends it, with exit status 1 and the host's exit handler.
    assert_exited_on_its_own(&run, 1, "an uncaught boundary TypeError");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "caught TypeError\nexit 1\n");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("TypeError"), "node did not report the TypeError: {stderr}");
    assert!(!stderr.contains("lsc: runtime error"), "the runtime took its abort path in a host: {stderr}");
}

const LIBRARY_WITH_WAITING_MAIN: &str = "
fn one() -> int in 0..10:
  1

pub fn plus(a: int32, b: int32) -> int32:
  a.add(b, wrap)

fn main[log, task]():
  h = task one()
  x <= h
  print(\"main ran \" + x.text())
";

const QUIET_HOST: &str = r#"
import { writeSync } from "node:fs";
import * as m from "./program.mjs";

writeSync(1, `listeners ${process.listenerCount("uncaughtException")} ${process.listenerCount("beforeExit")}\n`);
writeSync(1, `add ${m.plus(2, 3)}\n`);
setImmediate(() => writeSync(1, "host immediate\n"));
process.on("exit", (code) => writeSync(1, `exit ${code}\n`));
"#;

#[test]
fn importing_a_module_with_a_waiting_main_does_not_run_the_scheduler() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(LIBRARY_WITH_WAITING_MAIN);
    assert!(!output.js.contains("$f_main"), "a library build omits its unused `main`");
    let program = build_js_main(&LIBRARY_WITH_WAITING_MAIN.replace("pub fn", "fn"));
    assert!(program.js.contains("function* $f_main"), "`main` should be a waiting function here");
    let run = run_importing_host("node_import_waiting_main", LIBRARY_WITH_WAITING_MAIN, QUIET_HOST);
    assert_exited_on_its_own(&run, 0, "a host that imports a module with a waiting `main`");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "listeners 0 0\nadd 5\nhost immediate\nexit 0\n",
        "the import ran `main` on the scheduler or installed a listener"
    );
    assert_eq!(String::from_utf8_lossy(&run.stderr), "");
}

// The two build kinds (docs/j1-js-backend.md, "Slice T1"): a library build carries no kill path at all, and
// a program build arms its kill paths only as the process entry on the main thread.

/// Every name and host call that belongs to a kill path or a process
/// listener. None may appear anywhere in a library build, comments
/// included.
const KILL_PATH_NAMES: &[&str] = &[
    "$runMain",
    "$runMainPlain",
    "$installHost",
    "$dieWith",
    "$killSelf",
    "$refuseEntry",
    "process.on",
    "_kill",
    "process.kill",
    "uncaughtException",
    "beforeExit",
    "SIGKILL",
];

/// Every name that sets the exit status or writes standard error (`main`'s
/// result, docs/j1-js-backend.md "Slice 5"). None may appear in a library
/// build: a library never sets `process.exitCode` and never writes the
/// process's stderr. (An export granted `log` writes `log.err` through
/// `console.error`, docs/j1-js-backend.md "Capabilities across a library
/// export", so the capability's name `log.stderr` is in every library.)
const EXIT_STATUS_NAMES: &[&str] = &[
    "$mainResult",
    "$mainStatus",
    "$mainError",
    "$exitCodeSetter",
    "exitCode",
    "process.stderr",
    "$stderr",
    "writeSync",
];

/// A library whose `main` would return an error and so exit 1.
const LIBRARY_WITH_ERROR_MAIN: &str = "
error struct Bad:
  message: str

pub fn plus(a: int32, b: int32) -> int32:
  a.add(b, wrap)

fn main() -> null | Bad:
  Bad(message: \"main ran\")
";

/// Slice T5: a library whose exports wait, deadlock and abort. Its runtime
/// rejects the call's promise on each path and never ends the process
/// (`tests/node_waiting_exports.rs` runs it under a host).
const WAITING_LIBRARY: &str = "
fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

pub fn boom[task](n: int in 0..1000000) -> int:
  h = task deep(n)
  x <= h
  x

pub fn stuck[task]() -> int:
  ch = Channel<int in 1..100>(capacity: 1)
  let got = 0
  if v <:= ch.receive():
    now got = v
  got

fn main[log, task]():
  print(boom(3).await)
";

const REFUSED_LINE: &str = "lsc: this program must be the process entry on the main thread\n";

/// A plain recursion deeper than node's stack inside a task: as a program
/// entry, it takes the abort path (`tests/golden_node.rs`,
/// `node_step_exception_takes_the_abort_path`).
const ABORT_SOURCE: &str = "
fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

fn main[log, task]():
  print(\"before\")
  h = task deep(1000000)
  x <= h
  print(x)
";

fn lsc_bin() -> Command {
    Command::new(lsc_test_compiler::path())
}

#[test]
fn a_library_build_carries_no_kill_path() {
    for (label, source) in [
        ("plain main", LIBRARY_WITH_MAIN),
        ("waiting main", LIBRARY_WITH_WAITING_MAIN),
        ("abort", ABORT_SOURCE),
        ("error main", LIBRARY_WITH_ERROR_MAIN),
        ("waiting exports", WAITING_LIBRARY),
    ] {
        let library = build_js(source);
        for name in KILL_PATH_NAMES {
            assert!(!library.js.contains(name), "{label}: the library build contains `{name}`");
        }
        for name in EXIT_STATUS_NAMES {
            assert!(!library.js.contains(name), "{label}: the library build contains `{name}`");
        }
    }
    // The program build of the same source has them.
    let program = build_js_main(ABORT_SOURCE);
    for name in ["$runMain", "$dieWith", "$installHost", "_kill"] {
        assert!(program.js.contains(name), "the program build lacks `{name}`");
    }
    // A program build of an error-returning `main` carries the exit-status
    // path, behind `$armed`.
    let error_main = LIBRARY_WITH_ERROR_MAIN.replace("pub fn plus", "fn plus");
    let program = build_js_main(&error_main);
    for name in ["$mainResult", "$mainStatus", "$mainError", "$exitCodeSetter"] {
        assert!(program.js.contains(name), "the program build lacks `{name}`");
    }
    // `lsc build --target node` is a library by default, `--main` a program.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_build_kinds");
    // A fresh folder: an older lsc's `lib.d.ts` would fail the build (docs/upgrading/next/a-librarys-typescript-declarations-are-out-d-mts-not.md).
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("lib.lsc");
    std::fs::write(&src, LIBRARY_WITH_MAIN).unwrap();
    let out = dir.join("lib.mjs");
    let build = lsc_bin()
        .args(["build", "--dev", "--target", "node"])
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(build.status.success(), "library build failed: {}", String::from_utf8_lossy(&build.stderr));
    let text = std::fs::read_to_string(&out).unwrap();
    for name in KILL_PATH_NAMES {
        assert!(!text.contains(name), "`lsc build --target node` output contains `{name}`");
    }
    assert!(text.contains("export { $e_plus as plus };"), "the library lacks its export");
}

/// A library never runs `main`, so it needs none, and it omits an unused
/// one; a `main` that an export reaches stays, and one that only an
/// unreached function calls goes with it.
#[test]
fn a_library_build_needs_no_main_and_omits_an_unused_one() {
    let lib = build_js("pub fn plus(a: int32, b: int32) -> int32:\n  a.add(b, wrap)\n");
    assert!(lib.js.contains("export { $e_plus as plus };"));
    let with_main = build_js(LIBRARY_WITH_MAIN);
    assert!(!with_main.js.contains("$f_main"), "the library emits its unused `main`");
    let called = build_js(
        "pub fn plus(a: int32, b: int32) -> int32:\n  a.add(b, wrap)\n\npub fn again[log]():\n  main()\n\nfn main[log]():\n  print(1)\n",
    );
    assert!(called.js.contains("function $f_main"), "a called `main` was dropped");
    let unreached = build_js(
        "pub fn plus(a: int32, b: int32) -> int32:\n  a.add(b, wrap)\n\nfn again[log]():\n  main()\n\nfn main[log]():\n  print(1)\n",
    );
    assert!(!unreached.js.contains("function $f_main"), "a `main` no export reaches stayed");
    assert!(!unreached.js.contains("function $f_again"), "a function no export reaches stayed");
}

#[test]
fn a_program_build_needs_main_and_has_no_exports() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_build_kinds_cli");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("lib.lsc");
    std::fs::write(&src, LIBRARY_WITH_MAIN).unwrap();
    let build = lsc_bin()
        .args(["build", "--dev", "--target", "node", "--main"])
        .arg(&src)
        .arg("-o")
        .arg(dir.join("lib.mjs"))
        .output()
        .unwrap();
    assert!(!build.status.success(), "`lsc build --target node --main` accepted a `pub fn`");
    assert!(String::from_utf8_lossy(&build.stderr).contains("`pub fn plus`"));
    let native = lsc_bin().args(["build", "--dev", "--main"]).arg(&src).output().unwrap();
    assert!(!native.status.success(), "`--main` without `--target node` was accepted");
}

const WORKER_HOST: &str = r#"
import { Worker } from "node:worker_threads";
import { writeSync } from "node:fs";

process.on("exit", (code) => writeSync(1, `host exit handler ran with ${code}\n`));
const worker = new Worker(new URL("./program.mjs", import.meta.url));
worker.on("exit", (code) => writeSync(1, `worker exit ${code}\n`));
"#;

/// A worker's entry module also sees `import.meta.main === true`, so the
/// program build's second gate, `isMainThread`, must hold it: the program
/// does not run `main`, writes one line and sets exit code 1, and the host
/// that started the worker survives.
#[test]
fn a_program_build_in_a_worker_thread_refuses_without_killing_the_host() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let program = build_js_main(ABORT_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_worker_program");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &program.js).unwrap();
    let host = dir.join("host.mjs");
    std::fs::write(&host, WORKER_HOST).unwrap();
    let run = Command::new("node").arg(&host).output().unwrap();
    assert_exited_on_its_own(&run, 0, "a host whose worker runs a program build");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "worker exit 1\nhost exit handler ran with 0\n");
    assert_eq!(String::from_utf8_lossy(&run.stderr), REFUSED_LINE);
}

/// Only a library is for hosts, bundled or not. esbuild is not available
/// offline here, so this simulates a bundle by concatenation:
/// 1. the library inlined into the host's entry file has no kill code, and
///    a host that throws later exits as node exits it;
/// 2. a program imported directly (not bundled) refuses: `main` does not
///    run and nothing is killed. A bundled program is not safe (a bundler
///    copies `import.meta.main` into the entry), so it is never tested as
///    one: a program build must never be bundled or imported into a host.
#[test]
fn a_bundled_library_has_no_kill_path_and_an_imported_program_refuses() {
    use std::os::unix::process::ExitStatusExt;
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_bundles");
    std::fs::create_dir_all(&dir).unwrap();

    // The export `plus` is the module-scope `$e_plus` (docs/j1-js-backend.md,
    // "Slice 5"): a bundler that inlines the library binds the host's
    // `plus` to it, as this concatenation does by hand.
    let library = build_js(LIBRARY_WITH_MAIN);
    let host_code = r#"
process.on("exit", (code) => $fsWriteSyncHost(1, `host exit handler ran with ${code}\n`));
$fsWriteSyncHost(1, `plus ${$e_plus(2, 3)}\n`);
setTimeout(() => {
  throw new Error("host boom");
}, 10);
"#;
    let bundle =
        format!("{}\nimport {{ writeSync as $fsWriteSyncHost }} from \"node:fs\";\n{host_code}", library.js);
    for name in KILL_PATH_NAMES {
        assert!(!library.js.contains(name), "the bundled library contains `{name}`");
    }
    let bundle_path = dir.join("library-bundle.mjs");
    std::fs::write(&bundle_path, bundle).unwrap();
    let run = Command::new("node").arg(&bundle_path).output().unwrap();
    assert_exited_on_its_own(&run, 1, "a host bundled with the library, which throws later");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "plus 5\nhost exit handler ran with 1\n");
    assert!(String::from_utf8_lossy(&run.stderr).contains("host boom"));

    let program = build_js_main(ABORT_SOURCE);
    std::fs::write(dir.join("program.mjs"), &program.js).unwrap();
    let outer = dir.join("outer.mjs");
    std::fs::write(
        &outer,
        "import { writeSync } from \"node:fs\";\nimport \"./program.mjs\";\nprocess.on(\"exit\", (code) => writeSync(1, `host exit ${code}\\n`));\n",
    )
    .unwrap();
    let run = Command::new("node").arg(&outer).output().unwrap();
    assert_eq!(run.status.signal(), None, "the imported program killed its host");
    assert_eq!(run.status.code(), Some(1), "the refusal sets exit code 1");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "host exit 1\n", "`main` ran in an imported program");
    assert_eq!(String::from_utf8_lossy(&run.stderr), REFUSED_LINE);
}

/// A plain export's result never hands the host one of lsc's own arrays
/// (src/jsgen/objects.rs, `plain_result_out`). `Box`
/// keeps its `Inner` behind a handle across calls, and `peek` returns that
/// struct: a struct's freeze is shallow, so the host used to get the
/// handle's own `xs`. Here the host cuts each array it gets short, gives
/// it holes and an own getter, and puts a getter on `Array.prototype` at
/// an index the list's elements use, and the lists lsc still holds read as
/// before: `count` gives 3 and no getter runs. The copies are fresh each
/// call and, as before, not frozen.
const HELD_LIST_SOURCE: &str = "
struct Inner:
  xs: List<int in 0..100>

interface Holder:
  fn inner(self) -> Inner

struct Box impl Holder:
  held: Inner

  fn inner(self) -> Inner:
    self.held

pub fn make() -> Holder:
  Box(held: Inner(xs: [1, 2, 3])) as Holder

pub fn peek(h: Holder) -> Inner:
  h.inner()

pub fn maybe(h: Holder, on: bool) -> Inner | null:
  if on: return h.inner()
  null

pub fn rows(h: Holder) -> List<Inner>:
  [h.inner(), h.inner()]

pub fn count(h: Holder) -> int:
  h.inner().xs.count(x => x > 0)

pub fn total(h: Holder) -> int:
  h.inner().xs.fold(0, (a, x) => a.add(x, saturate))

fn main[log]():
  print(count(make()))
";

const HELD_LIST_DRIVER: &str = r#"
import * as m from "./program.mjs";

let failed = 0;
let ran = [];
const check = (label, ok) => {
  if (ok) {
    console.log(`PASS ${label}`);
  } else {
    console.log(`FAIL ${label}`);
    failed++;
  }
};
const spoil = (xs) => {
  xs.length = 6;
  Object.defineProperty(xs, 0, { get() { ran.push("own getter"); return 9n; }, configurable: true });
};

const h = m.make();
const a = m.peek(h);
const b = m.peek(h);
check("a fresh copy each call", a.xs !== b.xs);
check("not frozen, as before", !Object.isFrozen(a.xs));
spoil(a.xs);
const maybe = m.maybe(h, true);
spoil(maybe.xs);
const rows = m.rows(h);
spoil(rows[0].xs);
spoil(rows[1].xs);
rows.push(rows[0]);
Object.defineProperty(Array.prototype, "3", {
  get() { ran.push("Array.prototype[3] getter"); return 9n; },
  set(v) { ran.push("Array.prototype[3] setter"); },
  configurable: true,
});
let c, t;
try {
  c = m.count(h);
  t = m.total(h);
} finally {
  delete Array.prototype[3];
}
check(`count is 3 (got ${c})`, c === 3n);
check(`total is 6 (got ${t})`, t === 6n);
check(`no getter or setter ran (${ran.join(", ")})`, ran.length === 0);
check("peek still reads [1, 2, 3]", m.peek(h).xs.join(",") === "1,2,3");
check("the null member goes out as it is", m.maybe(h, false) === null);
process.exit(failed === 0 ? 0 : 1);
"#;

#[test]
fn a_plain_export_never_hands_the_host_a_list_lsc_still_holds() {
    if !node_available() {
        eprintln!("skipping node boundary tests: `node` is not on PATH");
        return;
    }
    let output = build_js(HELD_LIST_SOURCE);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_held_list_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program.mjs"), &output.js).unwrap();
    let driver_path = dir.join("driver.mjs");
    std::fs::write(&driver_path, HELD_LIST_DRIVER).unwrap();
    let run = Command::new("node").arg(&driver_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "a plain export's result shared lsc's own list:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}
