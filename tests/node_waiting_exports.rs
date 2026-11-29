//! Slice T5: the TypeScript boundary for waiting code (docs/j1-js-backend.md, "Slice T5"). An ES-module host
//! imports a library build and calls its waiting exports: at once and
//! concurrently, with bad arguments, with a thenable or a `Proxy` argument,
//! into a deadlock, into an abort, and for an error result. Each export
//! returns a plain `Promise` that settles with that call's own result. The
//! host is never killed, keeps its own exit status (3) and its own
//! listeners, and never sees a `then` lookup on a value it passed.
//!
//! The host runs three times:
//! 1. plain;
//! 2. under `tests/golden_node.rs`'s poisoned prelude, plus probes for the
//!    `Promise` statics, `Promise[Symbol.species]` and
//!    `Object.prototype[Symbol.asyncIterator]`. Under it node cannot run any
//!    `setImmediate` callback (its own `processImmediate` writes array
//!    indices and calls `Array.prototype.pop` through the poisoned
//!    prototypes), so this run holds only calls whose work fits the first
//!    slice, which runs inside the call;
//! 3. under the same prelude, with the host putting back only the probes
//!    that break node's own callback dispatch (the `Array.prototype` index
//!    setters and mutators, `Object.prototype[0]`, and the
//!    `%TypedArray%.prototype.length` getter), so calls that take many
//!    slices run through the captured `setImmediate` while `setImmediate`,
//!    `Promise.prototype.then` and the rest stay poisoned.
//!
//! The results a native `main` can compute come from native: the host
//! prints them in native's format, and the test compares the lines.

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

/// Probes this slice adds, after the golden prelude. `Promise[Symbol.species]`
/// is probed by the host itself, once its imports have loaded: node's ESM
/// loader calls `then` on a module's evaluation promise, which reads it.
const EXTRA_POISON: &str = r#"
const $promiseStatics = ["resolve", "all", "allSettled", "any", "race", "withResolvers", "try"];
for (let $i = 0; $i < $promiseStatics.length; $i++) {
  const name = $promiseStatics[$i];
  Object.defineProperty(Promise, name, { __proto__: null, value: $poisoned(`Promise.${name}`), configurable: true });
}
Object.defineProperty(Object.prototype, Symbol.asyncIterator, {
  __proto__: null,
  get: $poisoned("Object.prototype[Symbol.asyncIterator]"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "then", {
  __proto__: null,
  value: $poisoned("Array.prototype.then"),
  configurable: true,
});
"#;

const LIBRARY: &str = "
struct Point:
  x: int
  y: int

error struct Bad:
  message: str

service Counter:
  let count: int in 0..1_000_000 = 0

  fn add(n: int in 0..10) -> int:
    k = count
    if k <= 999_990: now count = k + n
    count

fn one(v: int in 0..100) -> int in 0..100:
  v

pub fn point(x: int, y: int) -> Point:
  Point(x: x, y: y)

pub fn total[task](xs: List<int in 0..100>) -> int:
  let sum = 0
  for x in xs:
    h = task one(x)
    v <= h
    now sum = sum.add(v, saturate)
  sum

pub fn slow[task](n: int in 0..100_000) -> int:
  c = Counter()
  let i = 0
  while i < n:
    await c.add(1)
    now i = i + 1
  r <= c.add(0)
  r

fn waitForever[task]() -> int:
  ch = Channel<int in 1..100>(capacity: 1)
  let got = 0
  if v <:= ch.receive():
    now got = v
  got

pub fn stuck[task]() -> int:
  waitForever().await

pub fn stuckAfter[task](n: int in 0..100_000) -> int:
  r <= slow(n)
  r.add(waitForever().await, saturate)

fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

pub fn boom[task](n: int in 0..1000000) -> int:
  h = task deep(n)
  x <= h
  x

pub fn fails[task]() -> Bad:
  h = task one(1)
  x <= h
  Bad(message: \"failed after \" + x.text())

pub fn moved[task](p: Point) -> Point:
  h = task one(1)
  d <= h
  Point(x: p.x.add(d, saturate), y: p.y.sub(d, saturate))

pub fn grid[task](n: int in 0..9) -> List<List<int in 0..100>>:
  h = task one(n)
  v <= h
  [[v, v], [v]]

pub fn quiet[task](n: int in 0..100):
  h = task one(n)
  _ = h.await

fn main[log, task]():
  print(total([1, 2, 3]).await)
  print(slow(5).await)
  b <= fails()
  print(b.message)
  p <= moved(point(5, 5))
  print(p.x)
  print(p.y)
  g <= grid(4)
  print(g.length())
  print(slow(3000).await)
";

/// Loaded first by every host: it captures what the host needs before the
/// library's module body (and so the poisoned prelude) runs, sets the exit
/// status to 3, and records the listener counts.
const PRE: &str = r#"
import { writeSync } from "node:fs";
const S = String;
const TE = TypeError;
const P = Promise;
const PP = Promise.prototype;
const getProto = Object.getPrototypeOf;
const ownKeys = Reflect.ownKeys;
const isFrozen = Object.isFrozen;
const gopd = Object.getOwnPropertyDescriptor;
const hasOwn = Object.hasOwn;
const define = Object.defineProperty;
const TA = getProto(Uint8Array.prototype);
const lengthGet = gopd(TA, "length").get;
const arrayFns = [];
const arrayNames = ["push", "pop", "shift", "unshift", "splice"];
for (let i = 0; i < arrayNames.length; i++) arrayFns[i] = Array.prototype[arrayNames[i]];
const events = ["uncaughtException", "unhandledRejection", "rejectionHandled", "beforeExit", "exit", "warning"];
const count = (name) => process.listenerCount(name);
const counts = () => {
  let s = "";
  for (let i = 0; i < events.length; i++) s = s + " " + S(count(events[i]));
  return s;
};
process.exitCode = 3;
process.on("exit", (code) => writeSync(1, "exit " + S(code) + "\n"));
export const before = counts();
export const listeners = counts;
export const out = (s) => writeSync(1, s + "\n");
// Native's `print` format: an integer's digits, a string as it is.
export const text = (v) => S(v);
export const isTypeError = (e) => e instanceof TE;
export const isPlainPromise = (p) =>
  p instanceof P && getProto(p) === PP && ownKeys(p).length === 0;
export const frozen = (v) => isFrozen(v);
// An array store that reaches no poisoned index setter or `push`.
export const store = (a, i, v) =>
  define(a, i, { __proto__: null, value: v, writable: true, enumerable: true, configurable: true });
// Defines an own property with a descriptor that reaches no poisoned
// getter; returns whether the definition threw a `TypeError`.
export const defineThrows = (o, key, value) => {
  try {
    define(o, key, { __proto__: null, value, writable: true, enumerable: false, configurable: true });
    return false;
  } catch (e) {
    return e instanceof TE;
  }
};
export const hasOwnKey = (o, key) => gopd(o, key) !== undefined;
// `Promise.prototype.then` and a fulfilled promise, captured before the
// library (and so the poisoned prelude) loads.
const thenFn = PP.then;
const applyFn = Reflect.apply;
const fulfilled = P.resolve(undefined);
export const onSettle = (p, f) => applyFn(thenFn, p, [f, f]);
export const onMarker = (f) => applyFn(thenFn, fulfilled, [f]);
export const ownThen = (v) => {
  const d = gopd(v, "then");
  return d !== undefined && hasOwn(d, "value") && d.value === undefined && !d.enumerable;
};
// Mode 3: put back the probes that break node's own `setImmediate`
// dispatch, and nothing else.
export function allowHostCallbacks() {
  for (let i = 0; i < 4; i++) delete Array.prototype[i];
  delete Object.prototype[0];
  for (let i = 0; i < arrayNames.length; i++) {
    define(Array.prototype, arrayNames[i], {
      __proto__: null,
      value: arrayFns[i],
      writable: true,
      enumerable: false,
      configurable: true,
    });
  }
  define(TA, "length", { __proto__: null, get: lengthGet, enumerable: false, configurable: true });
}
"#;

/// The host. `MODE` is "plain", "poisoned" or "callbacks" (see the module
/// doc). `show` attaches its handler in the same job as the call.
const HOST: &str = r#"
import { before, listeners, out, text, isTypeError, isPlainPromise, frozen, ownThen, store, allowHostCallbacks } from "./pre.mjs";
import * as m from "./library.mjs";

const MODE = "@MODE@";
if (MODE === "callbacks") allowHostCallbacks();
if (MODE !== "plain") {
  Object.defineProperty(Promise, Symbol.species, {
    __proto__: null,
    get() {
      throw new Error("poisoned: Promise[Symbol.species]");
    },
    configurable: true,
  });
}
const many = MODE !== "poisoned";

const show = async (label, p) => {
  try {
    const v = await p;
    return label + " ok " + text(v);
  } catch (e) {
    return label + " rejected " + (isTypeError(e) ? "TypeError " : "Error ") + e.message;
  }
};

// Native's lines, from the same calls as the native `main`.
out(text(await m.total([1n, 2n, 3n])));
out(text(await m.slow(5n)));
const b = await m.fails();
out(b.message);
const p = await m.moved(m.point(5n, 5n));
out(text(p.x));
out(text(p.y));
const g = await m.grid(4n);
out(text(g.length));
if (many) out(text(await m.slow(3000n)));
out("--");

// A waiting export returns a plain promise with no own property, and its
// result is the call's own: a list result is a fresh, frozen copy with an
// own `then` of `undefined`, a struct result is frozen.
const pt = m.total([4n]);
const sp = m.stuck();
const spShown = show("stuck promise", sp);
out("promise " + text(isPlainPromise(pt)) + " " + text(isPlainPromise(sp)));
out(await show("total", pt));
out(await spShown);
out("grid copy " + text(frozen(g) && frozen(g[0]) && ownThen(g) && ownThen(g[0])));
out("struct result " + text(frozen(b) && frozen(p)));
out("no result " + text(await m.quiet(3n)));

// Bad arguments: a rejected promise with the `TypeError`, never a throw.
let threw = false;
let bad;
try {
  bad = m.total([1.5]);
} catch (e) {
  threw = true;
}
out("bad argument threw " + text(threw));
out(await show("bad element", bad));
out(await show("bad range", m.slow(-1n)));
out(await show("bad number", m.slow(5)));
out(await show("not a list", m.total({ length: 1, 0: 1n })));
out(await show("not a Point", m.moved({ x: 1n, y: 2n })));

// A thenable or a `Proxy` is never awaited, and its `then` is never read.
let thenCalls = 0;
let thenReads = 0;
let reads = 0;
const thenable = { then(resolve) { thenCalls = thenCalls + 1; resolve(1n); } };
const spy = new Proxy({}, {
  get(t, k) { reads = reads + 1; if (k === "then") thenReads = thenReads + 1; return undefined; },
  getOwnPropertyDescriptor(t, k) { reads = reads + 1; if (k === "then") thenReads = thenReads + 1; return undefined; },
  has(t, k) { reads = reads + 1; if (k === "then") thenReads = thenReads + 1; return false; },
  getPrototypeOf() { reads = reads + 1; return null; },
});
const spyList = new Proxy([1n, 2n], {
  get(t, k) { if (k === "then") thenReads = thenReads + 1; return t[k]; },
  getOwnPropertyDescriptor(t, k) {
    if (k === "then") thenReads = thenReads + 1;
    const d = Object.getOwnPropertyDescriptor(t, k);
    return d === undefined ? undefined : { __proto__: null, value: d.value, writable: d.writable, enumerable: d.enumerable, configurable: d.configurable };
  },
});
out(await show("thenable Point", m.moved(thenable)));
out(await show("thenable list", m.total(thenable)));
out(await show("thenable int", m.slow(thenable)));
out(await show("spy Point", m.moved(spy)));
out(await show("spy list", m.total(spy)));
out(await show("proxied list", m.total(spyList)));
out("then calls " + text(thenCalls) + ", then reads " + text(thenReads) + ", spy reads " + text(reads));

// Deadlocks: every task of one call waits. That call alone rejects; two
// stuck calls each reject; a call that deadlocks after many slices rejects
// while a longer call beside it still resolves.
const d1 = show("stuck one", m.stuck());
const d2 = show("stuck two", m.stuck());
const ok1 = show("beside the stuck calls", m.slow(many ? 2500n : 7n));
out(await d1);
out(await d2);
out(await ok1);
if (many) {
  const late = show("stuck after 2000", m.stuckAfter(2000n));
  const long = show("long beside it", m.slow(4000n));
  const shortOne = show("short beside it", m.slow(9n));
  out(await late);
  out(await long);
  out(await shortOne);
  // The caller's array changes while the call is parked: the call copied
  // it at entry.
  const xs = [];
  for (let i = 0; i < 1500; i++) xs[i] = 2n;
  const big = show("copied at entry", m.total(xs));
  xs[0] = 100n;
  xs.length = 1;
  out(await big);
}
out("--");

// A host that calls from a nearly full stack: it recurses to node's limit,
// then calls `slow` at each of the 3,000 levels on the way back. A call
// whose own entry overflows throws in the host, before any runtime code
// runs. Every call that ran returns a promise, and each settles: resolved,
// or rejected for too little stack. The runtime stays usable, so a fresh
// call from a shallow stack resolves.
const nearFull = [];
let nearCalls = 0;
const nearCall = () => {
  store(nearFull, nearFull.length, m.slow(3n));
};
const nearDeep = () => {
  try {
    nearDeep();
  } catch (e) {
    // The limit.
  }
  if (nearCalls < 3000) {
    nearCalls = nearCalls + 1;
    try {
      nearCall();
    } catch (e) {
      // The host's own call overflowed.
    }
  }
};
nearDeep();
let nearOk = 0;
let nearRefused = 0;
let nearOther = 0;
for (let i = 0; i < nearFull.length; i++) {
  const line = await show("near", nearFull[i]);
  if (line === "near ok 3") nearOk = nearOk + 1;
  else if (line === "near rejected Error lsc: a waiting export was called with too little stack left") nearRefused = nearRefused + 1;
  else nearOther = nearOther + 1;
}
// How many calls are refused depends on frame sizes, which change as the
// JIT warms up, so only a promise that settled some other way fails.
out("near-full stack: resolved " + text(nearOk > 0) + ", other " + text(nearOther));
if (nearRefused + nearOk !== nearFull.length) out("near-full stack: counts do not add up");
out(await show("fresh after the near-full stack", m.slow(many ? 3000n : 3n)));
out("--");

// An abort (a plain recursion past node's stack inside a task) rejects the
// call that ran it and every other pending call, and later calls reject at
// once: the runtime is unusable, and the host lives on.
const pending = many ? show("pending at the abort", m.slow(3000n)) : null;
const boom = show("abort", m.boom(1000000n));
out(await boom);
if (pending !== null) out(await pending);
out(await show("after the abort", m.total([1n])));
out("listeners" + before + " /" + listeners());
"#;

struct Built {
    dir: PathBuf,
    native: Vec<String>,
}

/// `LIBRARY` built as a node library by the lsc under test, in `dir`.
fn library_js(dir: &Path) -> String {
    let src = dir.join("library.lsc");
    std::fs::write(&src, LIBRARY).unwrap();
    let out = dir.join("library.mjs");
    let build =
        lsc().args(["build", "--dev", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(build.status.success(), "library build failed: {}", String::from_utf8_lossy(&build.stderr));
    std::fs::read_to_string(out).unwrap()
}

fn build(name: &str) -> Built {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("library.lsc");
    std::fs::write(&src, LIBRARY).unwrap();
    let native = lsc().args(["run", "--dev"]).arg(&src).output().unwrap();
    assert!(native.status.success(), "native run failed: {}", String::from_utf8_lossy(&native.stderr));
    let native = String::from_utf8_lossy(&native.stdout).lines().map(str::to_string).collect();
    let js = library_js(&dir);
    std::fs::write(dir.join("library.plain.mjs"), &js).unwrap();
    let marker = "// --- runtime ready ---";
    let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
    let poisoned = format!("{head}{marker}\n{}\n{EXTRA_POISON}\n{tail}", poison_prelude());
    std::fs::write(dir.join("library.poisoned.mjs"), poisoned).unwrap();
    std::fs::write(dir.join("pre.mjs"), PRE).unwrap();
    Built { dir, native }
}

fn run_host(built: &Built, mode: &str) -> std::process::Output {
    let sub = built.dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let library = if mode == "plain" { "library.plain.mjs" } else { "library.poisoned.mjs" };
    std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
    std::fs::copy(built.dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
    let host = sub.join("host.mjs");
    std::fs::write(&host, HOST.replace("@MODE@", mode)).unwrap();
    // A pipe for standard output, as a real host has: node writes to a file
    // through a different stream class.
    Command::new("node").arg(&host).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap()
}

fn expected(native: &[String], mode: &str) -> String {
    let many = mode != "poisoned";
    let mut lines: Vec<String> = native.to_vec();
    if !many {
        lines.pop();
    }
    let slow = |n: &str| if many { n.to_string() } else { "7".to_string() };
    let mut rest = vec![
        "--".to_string(),
        "promise true true".to_string(),
        "total ok 4".to_string(),
        "stuck promise rejected Error stuck: deadlock: every task is waiting".to_string(),
        "grid copy true".to_string(),
        "struct result true".to_string(),
        "no result undefined".to_string(),
        "bad argument threw false".to_string(),
        "bad element rejected TypeError total: xs: expected a bigint".to_string(),
        "bad range rejected TypeError slow: n: out of range".to_string(),
        "bad number rejected TypeError slow: n: expected a bigint".to_string(),
        "not a list rejected TypeError total: xs: expected a list".to_string(),
        "not a Point rejected TypeError moved: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`".to_string(),
        "thenable Point rejected TypeError moved: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`".to_string(),
        "thenable list rejected TypeError total: xs: expected a list".to_string(),
        "thenable int rejected TypeError slow: n: expected a bigint".to_string(),
        "spy Point rejected TypeError moved: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`".to_string(),
        "spy list rejected TypeError total: xs: expected a list".to_string(),
        "proxied list ok 3".to_string(),
        "then calls 0, then reads 0, spy reads 0".to_string(),
        "stuck one rejected Error stuck: deadlock: every task is waiting".to_string(),
        "stuck two rejected Error stuck: deadlock: every task is waiting".to_string(),
        format!("beside the stuck calls ok {}", slow("2500")),
    ];
    if many {
        rest.extend([
            "stuck after 2000 rejected Error stuckAfter: deadlock: every task is waiting".to_string(),
            "long beside it ok 4000".to_string(),
            "short beside it ok 9".to_string(),
            "copied at entry ok 3000".to_string(),
        ]);
    }
    rest.push("--".to_string());
    rest.push("near-full stack: resolved true, other 0".to_string());
    rest.push(format!("fresh after the near-full stack ok {}", if many { "3000" } else { "3" }));
    rest.push("--".to_string());
    let abort = "runtime error on the node target: Maximum call stack size exceeded";
    rest.push(format!("abort rejected Error boom: {abort}"));
    if many {
        rest.push(format!("pending at the abort rejected Error boom: {abort}"));
    }
    rest.push(
        "after the abort rejected Error total: the runtime stopped after an earlier runtime error: Maximum call stack size exceeded"
            .to_string(),
    );
    // Before the import and at the end: no listener added (the host's own
    // `exit` listener is the one `1`).
    rest.push("listeners 0 0 0 0 1 1 / 0 0 0 0 1 1".to_string());
    rest.push("exit 3".to_string());
    lines.extend(rest);
    lines.join("\n") + "\n"
}

fn check(built: &Built, mode: &str) {
    use std::os::unix::process::ExitStatusExt;
    let run = run_host(built, mode);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(
        (run.status.code(), run.status.signal()),
        (Some(3), None),
        "{mode}: the host did not keep its own exit status 3\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(stdout, expected(&built.native, mode), "{mode}: stdout differs\nstderr:\n{stderr}");
    assert_eq!(stderr, "", "{mode}: the host wrote to stderr");
}

#[test]
fn waiting_exports_settle_each_calls_promise_and_never_harm_the_host() {
    if !node_available() {
        eprintln!("skipping node waiting-export tests: `node` is not on PATH");
        return;
    }
    let built = build("node_waiting_exports");
    assert_eq!(built.native.len(), 7, "native main printed {:?}", built.native);
    for mode in ["plain", "poisoned", "callbacks"] {
        check(&built, mode);
    }
}

/// A slice that settles an export's promise runs from the captured
/// `setImmediate`, which a host that replaced `globalThis.setImmediate`
/// after load cannot reach, and a rejection goes through a captured
/// `then` on the runtime's own promise, which a patched
/// `Promise.prototype.then` cannot reach either.
#[test]
fn waiting_exports_use_only_captured_promise_and_timer_built_ins() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_waiting_exports_captured");
    std::fs::create_dir_all(&dir).unwrap();
    let js = library_js(&dir);
    let generated = js.split_once("// --- runtime ready ---").unwrap().1;
    for name in ["Promise", ".then(", "setImmediate", "queueMicrotask", "await ", "async "] {
        assert!(!generated.contains(name), "the generated part of the library names `{name}`");
    }
    assert!(generated.contains("return $runExport(\"total\", $f_total($v_xs), null);"));
    // `grid`'s result, two `List` levels, goes out through a helper that
    // copies and freezes both.
    let call = "return $runExport(\"grid\", $f_grid($v_n), ";
    let at = generated.find(call).expect("grid's call") + call.len();
    let helper = &generated[at..at + generated[at..].find(')').unwrap()];
    assert!(
        generated.contains(&format!("function {helper}(v) {{\n  return $copyOut(v, 2);\n}}")),
        "{helper}"
    );
    assert!(generated.contains("return $rejected($e);"));
    assert!(generated.contains("return $noStack;"));
}

/// Every call refused for lack of stack gets one promise and one error,
/// shared by all refused callers, so both are frozen: caller X cannot plant
/// a `then` or a `constructor` that caller Y's refused call would then use
/// (before the fix, Y's call resolved to 42).
/// A fresh node process makes the refusals: once the JIT has warmed up the
/// stack probe, a call near the limit may be refused by none.
const SHARED_HOST: &str = r#"
import { out, text, store, frozen, defineThrows, hasOwnKey } from "./pre.mjs";
import * as m from "./library.mjs";

const all = [];
let calls = 0;
const deep = () => {
  try {
    deep();
  } catch (e) {
    // The limit.
  }
  if (calls < 3000) {
    calls = calls + 1;
    try {
      store(all, all.length, m.slow(3n));
    } catch (e) {
      // The host's own call overflowed.
    }
  }
};
deep();
const refused = [];
for (let i = 0; i < all.length; i++) {
  try {
    await all[i];
  } catch (e) {
    if (e.message === "lsc: a waiting export was called with too little stack left") store(refused, refused.length, all[i]);
  }
}
out("refused calls " + text(refused.length >= 2) + ", one promise " + text(refused.length >= 2 && refused[0] === refused[1]));
const x = refused[0];
out("frozen " + text(frozen(x)));
out("then refused " + text(defineThrows(x, "then", (res) => res(42n))));
out("constructor refused " + text(defineThrows(x, "constructor", undefined)));
out("own then " + text(hasOwnKey(x, "then")) + ", own constructor " + text(hasOwnKey(x, "constructor")));
let error = null;
try {
  await refused[1];
} catch (e) {
  error = e;
}
out("error frozen " + text(frozen(error)) + ", message refused " + text(defineThrows(error, "message", "changed")));
out("the other caller: " + error.message);
"#;

#[test]
fn the_shared_no_stack_promise_is_frozen() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_waiting_exports_no_stack");
    for mode in ["plain", "poisoned"] {
        let sub = built.dir.join(mode);
        std::fs::create_dir_all(&sub).unwrap();
        let library = if mode == "plain" { "library.plain.mjs" } else { "library.poisoned.mjs" };
        std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
        std::fs::copy(built.dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
        let host = sub.join("shared.mjs");
        write(&host, SHARED_HOST);
        let run =
            Command::new("node").arg(&host).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert_eq!(
            stdout,
            "refused calls true, one promise true\nfrozen true\nthen refused true\nconstructor refused true\n\
             own then false, own constructor false\nerror frozen true, message refused true\n\
             the other caller: lsc: a waiting export was called with too little stack left\nexit 3\n",
            "{mode}: stderr:\n{stderr}"
        );
        assert_eq!(stderr, "", "{mode}: the host wrote to stderr");
    }
}

/// A call with 512 to 4,096 probe frames of room runs its first slice from a
/// microtask (`$runDeferred`), not inline. The host tells the two apart by
/// order alone, with nothing added to the runtime:
/// 1. an inline call's promise has settled when the call returns, so a
///    reaction the host attaches to it runs before a marker reaction
///    attached right after;
/// 2. a deferred call settles only inside `$runDeferred`'s microtask, which
///    the call queued, so its reaction runs after the marker.
///
/// The host measures its stack at run time and scans depths near the limit
/// for the band of deferred calls; the band moves as the JIT warms up, so it
/// tries up to five times. From the middle of the band:
/// 1. two calls and nothing else: both settle after the marker, so only
///    `$runDeferred` ran them;
/// 2. two more, then an inline call from a shallow stack: all three settle,
///    and the shallow one settles inline, not starved by the queued work.
///    Its slice runs the queue in FIFO order, so it may settle the two.
///
/// A broken `$runDeferred` leaves the calls of step 1 pending, and the host
/// then prints a different line. (Checked by hand: with `$runDeferred`
/// returning at once, the host printed "a deferred call did not settle".)
const DEFERRED_HOST: &str = r#"
import { out, text, store, onSettle, onMarker } from "./pre.mjs";
import * as m from "./library.mjs";

const TOO_LITTLE = "lsc: a waiting export was called with too little stack left";
let max = 0;
const down = (n, target, act) => {
  if (n > max) max = n;
  if (n < target) return down(n + 1, target, act);
  return act();
};
const measure = () => {
  max = 0;
  try {
    down(0, Infinity, () => 0);
  } catch (e) {
    // The limit.
  }
  return max;
};

// The kinds of the calls `make` makes at depth `d`, and their results. Each
// call's reaction and then the marker are attached at once, in that order.
const run = async (d, count, shallow) => {
  // At the bottom the host keeps each promise with a store to an own field
  // that already exists: that makes no call, so it cannot overflow and drop
  // a promise with no handler on it.
  const slots = { __proto__: null, p0: null, p1: null };
  try {
    down(0, d, () => {
      try {
        slots.p0 = m.slow(3n);
      } catch (e) {
        // The host's own call overflowed.
      }
      if (count > 1) {
        try {
          slots.p1 = m.slow(3n);
        } catch (e) {
          // The same.
        }
      }
      return 0;
    });
  } catch (e) {
    // The host's own frames overflowed.
  }
  const promises = [];
  store(promises, 0, slots.p0);
  if (count > 1) store(promises, 1, slots.p1);
  if (shallow) store(promises, count, m.slow(3n));
  const order = [];
  const values = [];
  for (let i = 0; i < promises.length; i++) {
    const p = promises[i];
    if (p === null || p === undefined) continue;
    onSettle(p, (v) => {
      store(order, order.length, i);
      store(values, i, v);
    });
  }
  // A block body: `store` returns the array, and a reaction that returned
  // it would resolve its derived promise with an array, which reads the
  // poisoned `Array.prototype.then`.
  onMarker(() => {
    store(order, order.length, -1);
  });
  for (let t = 0; t < 1000; t++) await undefined;
  const kinds = [];
  // For each call that settled: whether the marker ran before it.
  let seenMarker = false;
  const at = [];
  for (let i = 0; i < order.length; i++) {
    if (order[i] === -1) seenMarker = true;
    else store(at, order[i], seenMarker);
  }
  const n = shallow ? count + 1 : count;
  for (let i = 0; i < n; i++) {
    const p = promises[i];
    const v = values[i];
    let kind;
    if (p === null || p === undefined) kind = "threw";
    else if (at[i] === undefined) kind = "pending";
    else if (typeof v === "object" && v !== null && v.message === TOO_LITTLE) kind = "refused";
    else if (v !== 3n) kind = "bad";
    else kind = at[i] ? "deferred" : "inline";
    store(kinds, i, kind);
  }
  // Not the array itself: resolving the async result with an array reads
  // `then` on it, which the poisoned prelude probes.
  return { __proto__: null, kinds };
};

let result = "no deferred band found";
for (let attempt = 0; attempt < 5 && result === "no deferred band found"; attempt++) {
  const limit = measure();
  // Scan up from the limit: threw, refused, deferred, then inline.
  let first = -1;
  let last = -1;
  for (let k = 2; k < limit; k += 4) {
    const kind = (await run(limit - k, 1, false)).kinds[0];
    if (kind === "pending") {
      result = "a deferred call did not settle";
      break;
    }
    if (kind === "deferred") {
      if (first < 0) first = k;
      last = k;
    } else if (kind === "inline" && first >= 0) break;
  }
  if (result !== "no deferred band found") break;
  if (first < 0) continue;
  const depth = limit - ((first + last) >> 1);
  // Two calls in the band and nothing else: only `$runDeferred` can run
  // their first slices.
  const alone = (await run(depth, 2, false)).kinds;
  if (alone[0] !== "deferred" || alone[1] !== "deferred") {
    if (alone[0] === "pending" || alone[1] === "pending") result = "band alone " + alone[0] + " " + alone[1];
    continue;
  }
  // Two more in the band, then an inline call from a shallow stack. The
  // inline call's slice runs the queue in FIFO order, so it may settle the
  // two first; each must settle, and the shallow call must settle inline.
  const beside = (await run(depth, 2, true)).kinds;
  const settled = (k) => k === "deferred" || k === "inline";
  result =
    "band alone deferred deferred; beside a shallow call: band settled " +
    text(settled(beside[0]) && settled(beside[1])) +
    ", shallow " +
    beside[2];
}
out(result);
"#;

#[test]
fn a_call_with_little_stack_left_runs_its_first_slice_from_a_microtask() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_waiting_exports_deferred");
    for mode in ["plain", "poisoned"] {
        let sub = built.dir.join(mode);
        std::fs::create_dir_all(&sub).unwrap();
        let library = if mode == "plain" { "library.plain.mjs" } else { "library.poisoned.mjs" };
        std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
        std::fs::copy(built.dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
        let host = sub.join("deferred.mjs");
        write(&host, DEFERRED_HOST);
        let run =
            Command::new("node").arg(&host).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert_eq!(
            stdout,
            "band alone deferred deferred; beside a shallow call: band settled true, shallow inline\nexit 3\n",
            "{mode}: stderr:\n{stderr}"
        );
        assert_eq!(stderr, "", "{mode}: the host wrote to stderr");
    }
}

/// Two instances of one library (two module URLs): a struct is branded by
/// the instance that made it, so instance B refuses instance A's `Point`. A
/// list carries no brand: A's frozen result copy is a valid list for B.
#[test]
fn a_struct_from_another_library_instance_is_refused() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_waiting_exports_two_instances");
    let host = r#"
import { out, text, isTypeError } from "./pre.mjs";
import * as a from "./library.plain.mjs";
import * as b from "./library.plain.mjs?instance=b";
const show = async (label, p) => {
  try {
    return label + " ok " + text(await p);
  } catch (e) {
    return label + " rejected " + (isTypeError(e) ? "TypeError " : "Error ") + e.message;
  }
};
out("two instances " + text(a !== b));
out(await show("own Point", a.moved(a.point(1n, 2n)).then((p) => p.x)));
out(await show("other Point", b.moved(a.point(1n, 2n))));
const g = await a.grid(4n);
out(await show("other list", b.total(g[0])));
"#;
    let path = built.dir.join("two.mjs");
    write(&path, host);
    let run = Command::new("node").arg(&path).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(
        stdout,
        "two instances true\nown Point ok 2\nother Point rejected TypeError moved: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`\nother list ok 8\nexit 3\n",
        "stderr:\n{stderr}"
    );
    assert_eq!(stderr, "");
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// `lsc build --target node` writes the `.d.mts` beside the module: each
/// waiting export returns a `Promise` of its result type.
#[test]
fn the_cli_writes_promise_types_for_waiting_exports() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_waiting_exports_cli");
    // A fresh folder: an older lsc's `library.d.ts` would fail the build (docs/upgrading/next/a-librarys-typescript-declarations-are-out-d-mts-not.md).
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("library.lsc");
    write(&src, LIBRARY);
    let out = dir.join("library.mjs");
    let build =
        lsc().args(["build", "--dev", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for line in [
        "export declare function total(xs: readonly bigint[]): Promise<bigint>;",
        "export declare function slow(n: bigint): Promise<bigint>;",
        "export declare function fails(): Promise<Bad>;",
        "export declare function moved(p: Point): Promise<Point>;",
        "export declare function grid(n: bigint): Promise<bigint[][]>;",
        "export declare function quiet(n: bigint): Promise<void>;",
        "export declare function point(x: bigint, y: bigint): Point;",
    ] {
        assert!(dts.contains(line), "the .d.ts lacks `{line}`:\n{dts}");
    }
}
