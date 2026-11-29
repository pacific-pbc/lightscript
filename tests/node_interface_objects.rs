//! A JS object as an interface value across a node library export
//! (docs/j1-js-backend.md, "A JS object as an interface value"). An export
//! parameter of interface type takes a handle, or a JS object with the interface's
//! fields and methods. The export reads each field and method once, when
//! the call starts. Each call from lsc code sends its arguments out as an
//! export's result goes, and checks the method's result as an export
//! checks an argument. An interface with a `mut self` method takes a handle
//! only.
//!
//! The host runs plain and under `tests/golden_node.rs`'s poisoned prelude.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/tsc.rs"]
mod tsc;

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

/// lsc/ot's `StatementVerifier`; a `Greeter` with a field and a list
/// parameter; a `Fetcher` whose dispatch set waits, since `Slow.fetch`
/// waits; and a `Counter` with a `mut self` method.
const LIBRARY: &str = "
pub interface StatementVerifier:
  fn verify(self, server_key: str, bytes: str, sig: str) -> bool

pub interface Greeter:
  name: str
  fn greet(self, who: str) -> str
  fn count(self, xs: List<int32>) -> int32 in 0..1000

pub interface Fetcher:
  fn fetch[task](self, key: str) -> str | IoError

struct Slow impl Fetcher:
  base: str

  fn fetch[task](self, key: str) -> str:
    h = task one(3)
    n <= h
    self.base + key + n.text()

pub interface Counter:
  fn bump(mut self)
  fn total(self) -> int

pub interface Logger:
  fn log(self, line: str)

pub interface Wrapper:
  fn wrap(self, g: Greeter) -> Greeter

pub struct Point:
  x: int32
  y: int32

pub interface Mover:
  fn shift(self, p: Point) -> Point

pub interface Labeled:
  fn toString(self) -> str

pub struct Batch:
  items: List<int32>

pub struct Bag:
  batch: Batch
  tag: str

pub interface Sink:
  fn take(self, b: Batch) -> int32
  fn takeAll(self, bs: List<Batch>) -> int32
  fn takeBag(self, bag: Bag) -> int32

pub interface Loop:
  next: Loop
  fn n(self) -> int32

pub interface Pair:
  a: Labeled
  b: Labeled

pub interface Odd:
  o: str
  g_x: str
  fn m_x(self) -> str

pub interface Tag {}

pub interface Holder:
  t: Tag

pub interface Maker:
  fn make(self) -> Tag

pub interface Named:
  name: str

pub interface Owned:
  name: str
  owner: Named

pub struct Node:
  kids: List<Node>

service Box:
  let n: int in 0..10 = 0

  fn get() -> int:
    n

fn one(v: int in 0..100) -> int in 0..100:
  v

pub fn check(v: StatementVerifier, key: str) -> bool:
  v.verify(key, \"bytes\", \"sig\")

pub fn hello(g: Greeter) -> str:
  g.greet(\"x\") + \" \" + g.name + \" \" + g.count([1, 2, 3]).text()

pub fn twice(g: Greeter) -> str:
  g.greet(\"a\") + g.greet(\"b\")

pub fn keep(g: Greeter) -> Greeter:
  g

pub fn helloLater[task](g: Greeter) -> str:
  h = task one(1)
  n <= h
  g.greet(n.text())

pub fn slow(base: str) -> Fetcher:
  Slow(base: base) as Fetcher

pub fn fetchBoth[task](a: Fetcher, b: Fetcher) -> str:
  x <= a.fetch(\"k\")
  y <= b.fetch(\"k\")
  if x is IoError: return \"failed: \" + x.message
  if y is IoError: return \"failed: \" + y.message
  x + \" \" + y

pub fn tally(c: Counter) -> int:
  c.total()

pub fn logTwice(l: Logger, line: str) -> int32:
  l.log(line)
  l.log(line + \"!\")
  2

pub fn rewrap(w: Wrapper, g: Greeter) -> str:
  w.wrap(g).greet(\"w\")

pub fn point(x: int32, y: int32) -> Point:
  Point(x: x, y: y)

pub fn shifted(m: Mover) -> int32:
  m.shift(Point(x: 1, y: 2)).y

pub fn label(l: Labeled) -> str:
  l.toString()

pub fn feed(s: Sink) -> str:
  b = Batch(items: [1, 2, 3])
  took = s.take(b)
  tookAll = s.takeAll([b, b])
  let shown = \"\"
  for x in b.items:
    now shown = shown + x.text()
  took.text() + \" \" + tookAll.text() + \" \" + shown

pub fn feedBag(s: Sink) -> str:
  bag = Bag(batch: Batch(items: [4, 5]), tag: \"t\")
  took = s.takeBag(bag)
  let shown = \"\"
  for x in bag.batch.items:
    now shown = shown + x.text()
  took.text() + \" \" + shown

pub fn batchLater[task]() -> Bag:
  h = task one(1)
  n <= h
  Bag(batch: Batch(items: [1, 2]), tag: n.text())

pub fn loopN(l: Loop) -> int32:
  l.next.n()

pub fn both(p: Pair) -> str:
  p.a.toString() + p.b.toString()

pub fn odd(v: Odd) -> str:
  v.o + v.g_x + v.m_x()

pub fn retag(t: Tag) -> Tag:
  t

pub fn held(h: Holder) -> Tag:
  h.t

pub fn remake(m: Maker) -> Tag:
  m.make()

pub fn ownerName(o: Owned) -> str:
  o.owner.name

pub fn nodeLater[task](depth: int in 0..1000000) -> Node:
  h = task one(1)
  n <= h
  let node = Node(kids: [])
  let i = 0
  while i < depth:
    now node = Node(kids: [node])
    now i = i + n
  node

pub fn greetThenWait[task](g: Greeter) -> str:
  s = g.greet(\"hi\")
  b = Box()
  v <= b.get()
  s + \" r\" + v.text()

pub fn boxed[task]() -> int32:
  b = Box()
  7

fn greetOf(g: Greeter, who: str) -> str:
  g.greet(who)

pub fn greetTask[task](g: Greeter) -> str:
  h = task greetOf(g, \"t\")
  s <= h
  s

pub fn greetBoth[task](g: Greeter) -> str:
  h = task greetOf(g, \"first\")
  s = g.greet(\"second\")
  t <= h
  s + t

fn spinBox[task](b: Box, n: int in 0..10_000) -> int in 0..10_000:
  let i = 0
  while i < n:
    await b.get()
    now i = i + 1
  n

pub fn spinGreet[task](g: Greeter, n: int in 0..10_000) -> str:
  b = Box()
  s = g.greet(\"spun \")
  tasks.all:
    task spinBox(b, n)
    task spinBox(b, n)
  s + n.text()
";

/// Loaded before the library, so before the poisoned prelude runs: it
/// captures every built-in the host uses, and it pins the clock that the
/// library captures for its slices.
const PRE: &str = r#"
import { writeSync } from "node:fs";
import { runInNewContext } from "node:vm";
// The clock of a slice's 5 ms budget (`$now`, compiler/lsc2/carried/jsgen-runtime-tasks.js),
// which the library captures at load: it never moves, so a slice ends only
// at its 1,000-step cap. The poisoned run needs each call's work to end in
// the slices that run inside the calls: under the poisoned prelude, node's
// own `processImmediate` throws through the poisoned `Array.prototype`
// index setters before a `setImmediate` callback runs. With the real clock,
// a loaded host could pass 5 ms by a slice's 64th step, where the runtime
// first reads it (`spinGreet`'s first slice takes 89 steps), and that throw
// ended the host. The same clock sets the deadlines of
// `clock.sleepMs` and the runtime's timers (compiler/lsc2/carried/jsgen-runtime-caps.js), so
// a library in this file that sleeps would never wake: give such a test a
// host of its own, without this line.
performance.now = () => 0;
const S = String;
const TE = TypeError;
const isFrozen = Object.isFrozen;
const freezeFn = Object.freeze;
const OP = Object.prototype;
const B = Boolean;
const resolveFn = Promise.resolve.bind(Promise);
const rejectFn = Promise.reject.bind(Promise);
// Another realm's `Promise`, which the poisoned prelude never reaches.
const Elsewhere = runInNewContext("Promise");
const rejectElsewhereFn = Elsewhere.reject.bind(Elsewhere);
const define = Object.defineProperty;
const FP = Function.prototype;
const apply = Reflect.apply;
const push = Array.prototype.push;
export const out = (s) => writeSync(1, s + "\n");
export const text = (v) => S(v);
export const frozen = (v) => isFrozen(v);
export const freeze = (v) => freezeFn(v);
export const boxedFalse = () => new B(false);
export const resolved = (v) => resolveFn(v);
export const rejected = (e) => rejectFn(e);
export const rejectedElsewhere = (e) => rejectElsewhereFn(e);
// Plants a data member, or a getter, on the realm's `Object.prototype`, and
// removes it.
export const plant = (key, value) => {
  OP[key] = value;
};
export const plantGetter = (key, value) => {
  define(OP, key, { __proto__: null, get: () => value, configurable: true });
};
export const unplant = (key) => {
  delete OP[key];
};
// An object whose prototype is the realm's `Function.prototype`, with
// `members` as its own. A spread defines them, so no setter that the
// poisoned prelude put on `Object.prototype` runs.
export const functionProto = (members) => ({ __proto__: FP, ...members });
// Whether writing into `xs`, then pushing onto it, took.
const took = (f) => {
  try {
    f();
    return "took";
  } catch (e) {
    return "refused";
  }
};
export const tryWrite = (xs) =>
  "write " + took(() => { xs[0] = 100; }) + ", push " + took(() => apply(push, xs, [9]));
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
// Whether `p` rejects with `value` itself.
export const rejectsWith = async (label, p, value) => {
  try {
    await p;
    return label + " resolved";
  } catch (e) {
    return label + " rejected with " + (e === value ? "the thrown value" : "another value");
  }
};
"#;

/// The host, for the plain and the poisoned run.
const HOST: &str = r#"
import {
  out, text, frozen, freeze, boxedFalse, resolved, rejected, rejectedElsewhere, plant, plantGetter, unplant,
  functionProto, tryWrite, tryCall, show,
} from "./pre.mjs";
import * as m from "./library.mjs";

// lsc/ot's verifier, from JS.
let seen = "";
const verifier = {
  verify(key, bytes, sig) {
    seen = key + " " + bytes + " " + sig;
    return key === "k1";
  },
};
out("verify " + text(m.check(verifier, "k1")) + " " + text(m.check(verifier, "k2")) + " " + seen);

// A class instance: `this` is the object, and the list argument is frozen.
class Gee {
  constructor(prefix) {
    this.name = "gee";
    this.prefix = prefix;
    this.listFrozen = false;
  }
  greet(who) {
    return this.prefix + who;
  }
  count(xs) {
    this.listFrozen = frozen(xs);
    return xs.length + xs[0];
  }
}
const g = new Gee("hi ");
out("hello " + m.hello(g) + " " + text(g.listFrozen));

// Each method is read once per export call: a getter counts the reads, and
// a method that replaces itself changes nothing in the same call.
let reads = 0;
const counted = {
  name: "c",
  get greet() {
    reads = reads + 1;
    return function (who) {
      return who;
    };
  },
  count() {
    return 0;
  },
};
out("twice " + m.twice(counted) + " reads " + text(reads));
const swapper = {
  name: "s",
  greet(who) {
    this.greet = () => "swapped";
    return who;
  },
  count() {
    return 0;
  },
};
out("swap " + m.twice(swapper) + " then " + m.twice(swapper));
// lsc caches no result: each call from lsc code calls the method again.
let calls = 0;
const counting = {
  name: "c",
  greet(who) {
    calls = calls + 1;
    return who;
  },
  count() {
    return 0;
  },
};
out("calls " + m.twice(counting) + " " + text(calls));

// An object comes back as a handle, which works as one.
const kept = m.keep(g);
out("kept " + text(kept !== g) + " " + m.hello(kept));
// The read lasts as long as the value: a stored value keeps the method it
// read, with `this` still the object, after the host replaces it.
const g2 = new Gee("yo ");
const kept2 = m.keep(g2);
g2.greet = () => "replaced";
out("stored " + m.hello(kept2) + " / fresh " + m.hello(g2));

// A frozen object works, and a class instance's methods are on its
// prototype (above). A field or method that the object gets from the
// realm's own `Object.prototype` or `Function.prototype` is no
// implementation, built in or planted, data member or getter; nor is a
// function.
out("frozen " + text(m.check(freeze({ verify() { return true; } }), "k1")));
out(tryCall("built-in toString", () => m.label({})));
out(tryCall("Function.prototype toString", () => m.label(functionProto({}))));
out("own toString " + m.label({ toString() { return "mine"; } }));
plant("verify", () => true);
out(tryCall("planted verify", () => m.check({}, "k1")));
unplant("verify");
plantGetter("verify", () => true);
out(tryCall("planted getter verify", () => m.check({}, "k1")));
unplant("verify");
const nameless = { greet(who) { return who; }, count() { return 0; } };
plant("name", "planted");
out(tryCall("planted name", () => m.hello(nameless)));
unplant("name");
plantGetter("name", "planted");
out(tryCall("planted getter name", () => m.hello(nameless)));
unplant("name");
out(tryCall("Function.prototype name", () => m.hello(functionProto(nameless))));
const fn = function () {};
out(tryCall("function", () => m.hello(fn)));

// A Proxy around a handle is an object: the adapter reads through its
// traps, and a handle has no fields or methods.
let traps = 0;
const trap = () => {
  traps = traps + 1;
  return undefined;
};
const spy = new Proxy(kept, {
  get: trap,
  has: trap,
  getOwnPropertyDescriptor: trap,
  getPrototypeOf: trap,
  ownKeys: trap,
});
out(tryCall("Proxy", () => m.hello(spy)));
out("traps " + text(traps));

// Refusals: at the entry, and of a method's result.
out(tryCall("no greet", () => m.hello({ name: "n", count() { return 0; } })));
out(tryCall("bad field", () => m.hello({ name: 5, greet() { return ""; }, count() { return 0; } })));
out(tryCall("null", () => m.hello(null)));
out(tryCall("number", () => m.hello(5)));
out(tryCall("bad result", () => m.hello({ name: "n", greet() { return 5; }, count() { return 0; } })));
out(tryCall("out of range", () => m.hello({ name: "n", greet() { return ""; }, count() { return 5000; } })));
out(tryCall("bad bool", () => m.check({ verify() { return "yes"; } }, "k1")));
// The `bool` check never turns a non-answer into `true`, and reads no
// `then`.
let thenReads = 0;
const thenable = {
  get then() {
    thenReads = thenReads + 1;
    return undefined;
  },
};
out(tryCall("bool 1", () => m.check({ verify() { return 1; } }, "k1")));
out(tryCall("bool Boolean", () => m.check({ verify() { return boxedFalse(); } }, "k1")));
out(tryCall("bool promise", () => m.check({ verify() { return resolved(true); } }, "k1")));
out(tryCall("bool thenable", () => m.check({ verify() { return thenable; } }, "k1")));
out("then reads " + text(thenReads));
const thrown = new Error("verifier down");
let same = false;
try {
  m.check({ verify() { throw thrown; } }, "k1");
} catch (e) {
  same = e === thrown;
}
out("throw passes through " + text(same));
// A `mut self` method: the interface takes a handle only.
out(tryCall("Counter object", () => m.tally({ bump() {}, total() { return 1n; } })));

// A method may call an export of the same library.
const reentrant = {
  name: "r",
  greet(who) {
    return who + "[" + m.hello(g) + "]";
  },
  count() {
    return 0;
  },
};
out("reentry " + m.hello(reentrant));
// A getter that calls an export with its own object, while the adapter of
// another export call reads that object, gets it adopted afresh: the outer
// call's adoption is no cycle of the inner one.
let reentered = "";
const again = {
  get name() {
    if (reentered === "") {
      reentered = "pending";
      reentered = m.hello(again);
    }
    return "n";
  },
  greet(who) {
    return who;
  },
  count() {
    return 0;
  },
};
out("adopted again " + m.hello(again) + " / " + reentered);
// The same through a waiting export, whose wrapper clears the chain too:
// without the clear, `helloLater` would find `againLater` in the chain of
// `hello`'s adapter, and reject with "the object holds itself".
let reenteredLater = null;
const againLater = {
  get name() {
    if (reenteredLater === null) {
      reenteredLater = "pending";
      reenteredLater = m.helloLater(againLater);
    }
    return "n";
  },
  greet(who) {
    return who;
  },
  count() {
    return 0;
  },
};
out("adopted again, waiting " + m.hello(againLater));
out(await show("adopted again, the waiting call", reenteredLater));

// A method with no result must return `undefined`: not a value, and not
// an `async` method's promise.
let logged = "";
const logger = {
  log(line) {
    logged = logged + line + ";";
  },
};
out("logTwice " + text(m.logTwice(logger, "a")) + " " + logged);
out(tryCall("log value", () => m.logTwice({ log() { return 5; } }, "a")));
out(tryCall("log async", () => m.logTwice({ async log() {} }, "a")));
// A refused `async` method that rejects leaves no unhandled rejection: node
// would report it, or stop the process.
out(tryCall("log async throws", () => m.logTwice({ async log() { throw new Error("late"); } }, "a")));
out(tryCall("verify async throws", () => m.check({ async verify() { throw new Error("late"); } }, "k1")));
// The same for a struct result and an interface result.
out(tryCall("shift async throws", () => m.shifted({ async shift(p) { throw new Error("late"); } })));
out(tryCall("wrap async throws", () => m.rewrap({ async wrap(h) { throw new Error("late"); } }, g)));
// `Tag` has no fields or methods to miss, and takes no promise either.
out(tryCall("make async throws", () => m.remake({ async make() { throw new Error("late"); } })));
out(tryCall("make promise", () => m.remake({ make() { return resolved({}); } })));
out("make object " + text(typeof m.remake({ make() { return {}; } })));

// An interface value goes out to a method as a handle, and a method's
// result comes back as a handle or a JS object.
let gotHandle = false;
const passThrough = {
  wrap(h) {
    gotHandle = h !== g;
    return h;
  },
};
out("rewrap " + m.rewrap(passThrough, g) + " " + text(gotHandle));
const fresh = {
  wrap(h) {
    return { name: "n", greet(who) { return "new " + who; }, count() { return 0; } };
  },
};
out("rewrap fresh " + m.rewrap(fresh, g));
out(tryCall("rewrap bad", () => m.rewrap({ wrap() { return 5; } }, g)));

// A struct of scalars goes out as it is, and a method's result must be this
// module's own struct.
out("shifted " + text(m.shifted({ shift(p) { return p; } })));
out("shifted made " + text(m.shifted({ shift(p) { return m.point(7, 8); } })));
out(tryCall("shifted plain", () => m.shifted({ shift(p) { return { x: 5, y: 6 }; } })));
// A struct that holds a list goes out as a copy whose lists are frozen
// copies, at any depth, so the host cannot write into or push onto a list
// that lsc still holds: `feed` shows `b.items` after both calls.
let fed = "";
const sink = {
  take(b) {
    fed = fed + text(frozen(b)) + " " + text(frozen(b.items)) + " " + tryWrite(b.items) + "; ";
    return b.items.length;
  },
  takeAll(bs) {
    fed = fed + text(frozen(bs)) + " " + text(frozen(bs[0].items)) + " " + tryWrite(bs[1].items);
    return bs.length;
  },
  takeBag(bag) {
    const items = bag.batch.items;
    fed = text(frozen(bag)) + " " + text(frozen(bag.batch)) + " " + text(frozen(items)) + " " + tryWrite(items);
    return items.length;
  },
};
out("feed " + m.feed(sink) + " / " + fed);
// A struct inside a struct, whose list is two levels down.
out("feedBag " + m.feedBag(sink) + " / " + fed);

// An object that holds itself through an interface field is refused, not
// read until the stack overflows; one object reached on two paths passes.
const cyc = { next: null, n() { return 1; } };
cyc.next = cyc;
out(tryCall("cycle", () => m.loopN(cyc)));
// An export that a getter calls puts the chain back as it returns, so the
// cycle is still found at `l.next`. Without the plain or the waiting
// wrapper's restore, each call would empty the chain, and the cycle would
// be found only once the getter stops calling, at the sixth `next`.
const callingCycle = (call) => {
  let calls = 0;
  const o = {
    get next() {
      if (calls < 5) {
        calls = calls + 1;
        call();
      }
      return o;
    },
    n() {
      return 1;
    },
  };
  return o;
};
out(tryCall("cycle calling a plain export", () => m.loopN(callingCycle(() => m.retag({})))));
out(tryCall("cycle calling a waiting export", () => m.loopN(callingCycle(() => m.helloLater(g)))));
// One object reached again as another interface is no cycle: `Named`'s
// adapter reads only `name`.
const root = { name: "r", owner: null };
root.owner = root;
out("ownerName " + m.ownerName(root));
const x = { toString() { return "x"; } };
out("pair " + m.both({ a: x, b: x }));
// Field and method names that look like the adapter's record keys.
out("odd " + m.odd({ o: "1", g_x: "2", m_x() { return "3"; } }));
// An interface with no fields and no methods takes any object.
out("retag " + text(typeof m.retag({})));
// A promise of any realm is no interface value, as a parameter or as a
// field: an lsc value has no pending state. The refusal gives the
// rejection a handler, so node reports none.
out(tryCall("retag promise", () => m.retag(rejected(new Error("late")))));
out(tryCall("retag promise of another realm", () => m.retag(rejectedElsewhere(new Error("late")))));
out(tryCall("held promise", () => m.held({ t: rejected(new Error("late")) })));

// A waiting export takes an object too. A waiting export that a method
// calls during a slice joins the queue.
out(await show("helloLater", m.helloLater(g)));
// A waiting export's struct result goes out as a fresh struct whose lists
// are frozen copies, as a JS method's struct argument does.
const later = await m.batchLater();
out("batchLater " + text(frozen(later.batch)) + " " + text(frozen(later.batch.items)) + " " + later.tag);
// A recursive struct's result: each level's list is a frozen copy. A
// result too deep to copy rejects only its own call, and the library
// goes on.
const tree = await m.nodeLater(2n);
const leaf = tree.kids[0].kids;
out("nodeLater " + text(frozen(tree)) + " " + text(frozen(tree.kids)) + " " + text(frozen(leaf)) + " " + tryWrite(leaf));
out(await show("nodeLater deep", m.nodeLater(200000n)));
out(await show("after deep", m.helloLater(g)));
// After a JS method returns, its task is current again: a service made in
// the same step gets a runner, so the wait for its method ends.
const echo = { name: "e", greet(who) { return who; }, count() { return 0; } };
out(await show("greetThenWait", m.greetThenWait(echo)));
let inner = null;
const starter = {
  name: "s",
  greet(who) {
    inner = m.helloLater(g);
    return who;
  },
  count() {
    return 0;
  },
};
out(await show("outer", m.helloLater(starter)));
out(await show("inner", inner));
// A plain export that a method calls during a slice runs as a host call
// does: no lsc task is current, so the service it makes gets no runner.
const maker = {
  name: "m",
  greet(who) {
    return who + text(m.boxed());
  },
  count() {
    return 0;
  },
};
out(await show("service", m.helloLater(maker)));
// A getter that throws during the adapter's reads rejects only that call,
// before any slice runs.
const badGetter = {
  get name() {
    throw new Error("getter down");
  },
  greet(who) {
    return who;
  },
  count() {
    return 0;
  },
};
out(await show("getter", m.helloLater(badGetter)));
out(await show("after getter", m.helloLater(g)));

// A JS object beside a waiting implementation: its entry in the waiting
// dispatch set is a generator.
out(await show("fetchBoth", m.fetchBoth(m.slow("s"), { fetch(key) { return "js" + key; } })));
"#;

const EXPECTED: &str = "verify true false k2 bytes sig
hello hi x gee 4 true
twice ab reads 1
swap ab then swappedswapped
calls ab 2
kept true hi x gee 4
stored yo x gee 4 / fresh replaced gee 4
frozen true
built-in toString refused TypeError label: l.toString: expected a method of the object, not a built-in one
Function.prototype toString refused TypeError label: l.toString: expected a method of the object, not a built-in one
own toString mine
planted verify refused TypeError check: v.verify: expected a method of the object, not a built-in one
planted getter verify refused TypeError check: v.verify: expected a method of the object, not a built-in one
planted name refused TypeError hello: g.name: expected a field of the object, not a built-in one
planted getter name refused TypeError hello: g.name: expected a field of the object, not a built-in one
Function.prototype name refused TypeError hello: g.name: expected a field of the object, not a built-in one
function refused TypeError hello: g: expected a Greeter handle or an object with its fields and methods
Proxy refused TypeError hello: g.name: expected a string
traps 2
no greet refused TypeError hello: g.greet: expected a function
bad field refused TypeError hello: g.name: expected a string
null refused TypeError hello: g: expected a Greeter handle or an object with its fields and methods
number refused TypeError hello: g: expected a Greeter handle or an object with its fields and methods
bad result refused TypeError Greeter.greet: result: expected a string
out of range refused TypeError Greeter.count: result: out of range
bad bool refused TypeError StatementVerifier.verify: result: expected a boolean
bool 1 refused TypeError StatementVerifier.verify: result: expected a boolean
bool Boolean refused TypeError StatementVerifier.verify: result: expected a boolean, not an object; a JS method must not wait, so it cannot return a promise
bool promise refused TypeError StatementVerifier.verify: result: expected a boolean, not an object; a JS method must not wait, so it cannot return a promise
bool thenable refused TypeError StatementVerifier.verify: result: expected a boolean, not an object; a JS method must not wait, so it cannot return a promise
then reads 0
throw passes through true
Counter object refused TypeError tally: c: expected a Counter handle; a handle works only in the copy of the library that made it, and Counter takes no JS object: `Counter.bump` takes `mut self`; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
reentry x[hi x gee 4] r 0
adopted again x n 0 / x n 0
adopted again, waiting x n 0
adopted again, the waiting call ok 1
logTwice 2 a;a!;
log value refused TypeError Logger.log: result: expected undefined; a JS method with no result must not return a value or wait
log async refused TypeError Logger.log: result: expected undefined; a JS method with no result must not return a value or wait
log async throws refused TypeError Logger.log: result: expected undefined; a JS method with no result must not return a value or wait
verify async throws refused TypeError StatementVerifier.verify: result: expected a boolean, not an object; a JS method must not wait, so it cannot return a promise
shift async throws refused TypeError Mover.shift: result: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
wrap async throws refused TypeError Wrapper.wrap: result: expected a Greeter handle or an object with its fields and methods, not a promise; a JS method must not wait, so it cannot return a promise
make async throws refused TypeError Maker.make: result: expected a Tag handle or an object, not a promise; a JS method must not wait, so it cannot return a promise
make promise refused TypeError Maker.make: result: expected a Tag handle or an object, not a promise; a JS method must not wait, so it cannot return a promise
make object object
rewrap hi w true
rewrap fresh new w
rewrap bad refused TypeError Wrapper.wrap: result: expected a Greeter handle or an object with its fields and methods
shifted 2
shifted made 8
shifted plain refused TypeError Mover.shift: result: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
feed 3 2 123 / true true write refused, push refused; true true write refused, push refused
feedBag 2 45 / true true true write refused, push refused
cycle refused TypeError loopN: l.next: the object holds itself; an lsc value cannot
cycle calling a plain export refused TypeError loopN: l.next: the object holds itself; an lsc value cannot
cycle calling a waiting export refused TypeError loopN: l.next: the object holds itself; an lsc value cannot
ownerName r
pair xx
odd 123
retag object
retag promise refused TypeError retag: t: expected a Tag handle or an object, not a promise; an lsc value cannot wait for one
retag promise of another realm refused TypeError retag: t: expected a Tag handle or an object, not a promise; an lsc value cannot wait for one
held promise refused TypeError held: h.t: expected a Tag handle or an object, not a promise; an lsc value cannot wait for one
helloLater ok hi 1
batchLater true true 1
nodeLater true true true write refused, push refused
nodeLater deep rejected Error nodeLater: the result cannot go out: Maximum call stack size exceeded
after deep ok hi 1
greetThenWait ok hi r0
outer ok 1
inner ok hi 1
service ok 17
getter rejected Error getter down
after getter ok hi 1
fetchBoth ok sk3 jsk
";

/// A handle from another module instance, passed where an interface that
/// takes a JS object is expected: the adapter refuses it, and the error
/// keeps #10's hint. Plain only: a second poisoned instance would run the
/// prelude twice.
const HOST_OTHERS: &str = r#"
import { out, tryCall } from "./pre.mjs";
import * as a from "./library.mjs";
import * as b from "./library.mjs?instance=b";

const g = { name: "a", greet(who) { return who; }, count() { return 0; } };
out(tryCall("other instance", () => b.hello(a.keep(g))));
out(tryCall("own", () => a.hello(a.keep(g))));
// An interface with no fields and no methods would take any object, so
// the handle check runs before its adapter.
out(tryCall("other instance Tag", () => b.retag(a.retag({}))));
"#;

/// A method that throws inside a waiting export rejects only the call
/// whose task called it, with the value it threw, as a plain export throws
/// it (design item 6). The call's tasks are dropped; other calls run on.
/// `starter` starts the failing call from inside `spinGreet`'s first
/// step, so the two calls share one slice, which the poisoned run needs
/// (`PRE` pins the clock, so the slice ends at its step cap, never on a
/// loaded host's clock): `spinGreet`'s tasks are queued when the throw
/// comes, and its task block joins its two tasks after it. `greetTask`
/// calls the method in a plain task that its wait runs at once
/// (`$waitTask`). `fetchBoth` calls `fetch`, a requirement that lists
/// `task`, whose JS entry is a generator: a throw there comes back as its
/// `IoError` (the "waiting entry" line), not as a rejection.
const HOST_THROW: &str = r#"
import { out, show, rejectsWith } from "./pre.mjs";
import * as m from "./library.mjs";

const thrown = new Error("greeter down");
const bad = { name: "b", greet() { throw thrown; }, count() { return 0; } };
const good = { name: "g", greet(who) { return who; }, count() { return 0; } };
let failing = null;
const starter = {
  name: "s",
  greet(who) {
    failing = m.helloLater(bad);
    return who;
  },
  count() {
    return 0;
  },
};
const spinning = m.spinGreet(starter, 20n);
out(await show("throwing", failing));
out(await rejectsWith("again", m.helloLater(bad), thrown));
out(await show("concurrent", spinning));
out(await show("after", m.helloLater(good)));
out(await show("in a task", m.greetTask(bad)));
out(await show("after the task", m.spinGreet(good, 10n)));
// The failed call's queued task never runs, so it never calls the method.
let seen = "";
const counting = {
  name: "c",
  greet(who) {
    seen = seen + who + ";";
    throw thrown;
  },
  count() {
    return 0;
  },
};
out(await show("beside a task", m.greetBoth(counting)));
out("seen " + seen);
out(await show("waiting entry", m.fetchBoth(m.slow("s"), { fetch(key) { throw thrown; } })));
out(await show("after the entry", m.fetchBoth(m.slow("s"), { fetch(key) { return "js" + key; } })));
out("plain " + m.hello(good));
"#;

/// A result that fails its check inside a waiting export rejects only that
/// call the same way, with the check's `TypeError`.
const HOST_RESULT: &str = r#"
import { out, show } from "./pre.mjs";
import * as m from "./library.mjs";

const bad = { name: "b", greet() { return 5; }, count() { return 0; } };
const good = { name: "g", greet(who) { return who; }, count() { return 0; } };
let failing = null;
const starter = {
  name: "s",
  greet(who) {
    failing = m.helloLater(bad);
    return who;
  },
  count() {
    return 0;
  },
};
const spinning = m.spinGreet(starter, 20n);
out(await show("bad result", failing));
out(await show("concurrent", spinning));
out(await show("after", m.helloLater(good)));
out(await show("in a task", m.greetTask(bad)));
out(await show("after the task", m.spinGreet(good, 10n)));
out("plain " + m.hello(good));
"#;

/// A host's promise hook runs inside the resolve call of a waiting
/// export's promise, inside the root task's last step. An export that the
/// hook calls runs as a host call does, so a JS method that it calls throws
/// to the hook as it is, never wrapped (`$rootDone` clears `$current`).
/// Plain only: under the poisoned prelude, node's own `createHook().enable()`
/// pushes onto an array through the poisoned `Array.prototype`.
const HOST_HOOK: &str = r#"
import { out, show } from "./pre.mjs";
import { createHook } from "node:async_hooks";
import * as m from "./library.mjs";

const thrown = new Error("greeter down");
const bad = { name: "b", greet() { throw thrown; }, count() { return 0; } };
const good = { name: "g", greet(who) { return who; }, count() { return 0; } };
let armed = false;
let saw = "nothing";
const hook = createHook({
  promiseResolve() {
    if (!armed) return;
    armed = false;
    try {
      m.hello(bad);
      saw = "no throw";
    } catch (e) {
      saw = e === thrown ? "the thrown value" : "another value";
    }
  },
});
hook.enable();
armed = true;
const p = m.helloLater(good);
armed = false;
hook.disable();
out("hook saw " + saw);
out(await show("helloLater", p));
"#;

/// A props interface, as a React component takes one. A field that admits `null` reads as
/// `null` when the JS object leaves it out or holds `undefined`; a field
/// with no `null`, an export's own parameter and a struct field are still
/// refused when `undefined`.
const PROPS_LIBRARY: &str = "
pub interface SwitchProps:
  id: str
  checked: bool
  label: str
  sub: str | null
  disabled: bool | null
  fn onCheckedChange(self, checked: bool)

pub interface Card:
  props: SwitchProps
  note: str | null
  extra: SwitchProps | null

pub interface Maker:
  fn make(self) -> SwitchProps

pub struct Line:
  note: str | null

pub fn describe(p: SwitchProps) -> str:
  state = if p.checked: \"on\" else: \"off\"
  disabled = p.disabled ?: false
  shown = if disabled: \"disabled\" else: \"enabled\"
  p.id + \" \" + state + \" \" + p.label + \" \" + (p.sub ?: \"-\") + \" \" + shown

pub fn toggle(p: SwitchProps) -> str:
  p.onCheckedChange(not p.checked)
  p.id

pub fn card(c: Card) -> str:
  let extra = \"-\"
  if e := c.extra: now extra = describe(e)
  describe(c.props) + \" / \" + (c.note ?: \"-\") + \" / \" + extra

pub fn made(mk: Maker) -> str:
  describe(mk.make())

pub fn either(x: str | null) -> str:
  x ?: \"none\"

pub fn noted(l: Line) -> str:
  l.note ?: \"none\"
";

const PROPS_HOST: &str = r#"
import { out, text, plant, unplant, tryCall } from "./pre.mjs";
import * as m from "./library.mjs";

let seen = "";
const change = (checked) => {
  seen = seen + text(checked) + ";";
};
out(tryCall("all given", () => m.describe({ id: "a", checked: true, label: "x", sub: "s", disabled: true, onCheckedChange: change })));
out(tryCall("left out", () => m.describe({ id: "a", checked: true, label: "x", onCheckedChange: change })));
out(tryCall("undefined", () => m.describe({ id: "a", checked: false, label: "x", sub: undefined, disabled: undefined, onCheckedChange: change })));
out(tryCall("null", () => m.describe({ id: "a", checked: false, label: "x", sub: null, disabled: null, onCheckedChange: change })));
out(tryCall("required left out", () => m.describe({ id: "a", checked: true, onCheckedChange: change })));
out(tryCall("required undefined", () => m.describe({ id: "a", checked: true, label: undefined, onCheckedChange: change })));
out(tryCall("wrong type", () => m.describe({ id: "a", checked: true, label: "x", sub: 5, onCheckedChange: change })));
out(tryCall("method left out", () => m.describe({ id: "a", checked: true, label: "x" })));
out(tryCall("toggle", () => m.toggle({ id: "a", checked: true, label: "x", onCheckedChange: change })) + " " + seen);

// A getter that gives `undefined` reads as `null` too.
class Props {
  constructor() {
    this.id = "c";
    this.checked = true;
    this.label = "x";
  }
  get sub() {
    return undefined;
  }
  onCheckedChange() {}
}
out(tryCall("getter undefined", () => m.describe(new Props())));
out(tryCall("nested left out", () => m.card({ props: { id: "a", checked: true, label: "x", onCheckedChange: change } })));
out(tryCall("nested required left out", () => m.card({ props: { id: "a", checked: true, onCheckedChange: change } })));
out(tryCall("nested extra given", () => m.card({ props: { id: "a", checked: true, label: "x", onCheckedChange: change }, extra: { id: "b", checked: false, label: "y", sub: "z", onCheckedChange: change } })));
out(tryCall("nested extra undefined", () => m.card({ props: { id: "a", checked: true, label: "x", onCheckedChange: change }, note: "n", extra: undefined })));
// A JS method's interface result is read the same way.
out(tryCall("method result left out", () => m.made({ make: () => ({ id: "r", checked: true, label: "x", onCheckedChange: change }) })));
out(tryCall("method result required left out", () => m.made({ make: () => ({ id: "r", checked: true, onCheckedChange: change }) })));

// A field the object gets from `Object.prototype` is still refused, even
// `undefined` there.
plant("sub", "planted");
out(tryCall("planted", () => m.describe({ id: "a", checked: true, label: "x", onCheckedChange: change })));
unplant("sub");
plant("sub", undefined);
out(tryCall("planted undefined", () => m.describe({ id: "a", checked: true, label: "x", onCheckedChange: change })));
unplant("sub");

// An export's own parameter, and a struct's field, keep refusing `undefined`.
out(tryCall("parameter null", () => m.either(null)));
out(tryCall("parameter undefined", () => m.either(undefined)));
out(tryCall("struct null", () => m.noted(m.Line({ note: null }))));
out(tryCall("struct left out", () => m.noted(m.Line({}))));
out(tryCall("struct undefined", () => m.noted(m.Line({ note: undefined }))));
"#;

const PROPS_EXPECTED: &str = "all given ok a on x s disabled
left out ok a on x - enabled
undefined ok a off x - enabled
null ok a off x - enabled
required left out refused TypeError describe: p.label: expected a string
required undefined refused TypeError describe: p.label: expected a string
wrong type refused TypeError describe: p.sub: expected a string or null
method left out refused TypeError describe: p.onCheckedChange: expected a function
toggle ok a false;
getter undefined ok c on x - enabled
nested left out ok a on x - enabled / - / -
nested required left out refused TypeError card: c.props.label: expected a string
nested extra given ok a on x - enabled / - / b off y z enabled
nested extra undefined ok a on x - enabled / n / -
method result left out ok r on x - enabled
method result required left out refused TypeError Maker.make: result.label: expected a string
planted refused TypeError describe: p.sub: expected a field of the object, not a built-in one
planted undefined refused TypeError describe: p.sub: expected a field of the object, not a built-in one
parameter null ok none
parameter undefined refused TypeError either: x: expected a string or null
struct null ok none
struct left out refused TypeError Line.note: expected a string or null
struct undefined refused TypeError Line.note: expected a string or null
";

/// A React component that takes `SwitchProps`, checked under `tsc
/// --strict` with no React types: the props a caller leaves out are the
/// fields that admit `null`.
const PROPS_TSX: &str = r#"import * as m from "./library.mjs";
declare global {
  namespace JSX {
    interface Element {}
    interface IntrinsicElements {}
  }
}
type Props = Parameters<typeof m.describe>[0];
const Switch = (p: Props): JSX.Element => {
  m.describe(p);
  return {};
};
const f = (checked: boolean) => {};
export const a = <Switch id="a" checked label="x" onCheckedChange={f} />;
export const b = <Switch id="b" checked={false} label="y" sub="z" disabled onCheckedChange={f} />;
export const c = <Switch id="c" checked label="x" sub={null} disabled={undefined} onCheckedChange={f} />;
// @ts-expect-error: `label` has no `null`, so it is required
export const d = <Switch id="d" checked onCheckedChange={f} />;
// @ts-expect-error: a struct's field stays required
export const e = m.Line({});
"#;

struct Built {
    dir: PathBuf,
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// Builds the library with the CLI, as Note does, into `dir/library.mjs`
/// and `dir/library.d.mts`.
fn build_library(dir: &Path) -> String {
    build_library_of(dir, LIBRARY)
}

/// Builds `source` as `build_library` builds `LIBRARY`.
fn build_library_of(dir: &Path, source: &str) -> String {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let src = dir.join("library.lsc");
    write(&src, source);
    let out = dir.join("library.mjs");
    let run = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    std::fs::read_to_string(&out).unwrap()
}

/// The library, its poisoned copy, and `pre.mjs`.
fn build(name: &str) -> Built {
    build_of(name, LIBRARY)
}

/// `source` built as `build` builds `LIBRARY`.
fn build_of(name: &str, source: &str) -> Built {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let js = build_library_of(&dir, source);
    let marker = "// --- runtime ready ---";
    let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
    write(&dir.join("library.poisoned.mjs"), &format!("{head}{marker}\n{}\n{tail}", poison_prelude()));
    write(&dir.join("pre.mjs"), PRE);
    Built { dir }
}

/// Runs `host` beside the library: the poisoned copy in mode "poisoned".
fn run_host(built: &Built, mode: &str, host: &str) -> (String, String) {
    let sub = built.dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let library = if mode == "poisoned" { "library.poisoned.mjs" } else { "library.mjs" };
    std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
    std::fs::copy(built.dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
    let path = sub.join("host.mjs");
    write(&path, host);
    let run = Command::new("node").arg(&path).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
    (String::from_utf8_lossy(&run.stdout).into_owned(), String::from_utf8_lossy(&run.stderr).into_owned())
}

#[test]
fn a_js_object_with_the_methods_is_an_interface_value() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_interface_objects");
    for mode in ["plain", "poisoned"] {
        let (stdout, stderr) = run_host(&built, mode, HOST);
        assert_eq!(stdout, EXPECTED, "{mode} run; stderr:\n{stderr}");
        assert_eq!(stderr, "", "{mode} run");
    }
}

#[test]
fn a_throwing_method_in_a_waiting_export_rejects_only_that_call() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    for (name, host, expected) in [
        (
            "node_interface_objects_throw",
            HOST_THROW,
            "throwing rejected Error greeter down
again rejected with the thrown value
concurrent ok spun 20
after ok 1
in a task rejected Error greeter down
after the task ok spun 10
beside a task rejected Error greeter down
seen second;
waiting entry ok failed: greeter down
after the entry ok sk3 jsk
plain x g 0
",
        ),
        (
            "node_interface_objects_result",
            HOST_RESULT,
            "bad result rejected TypeError Greeter.greet: result: expected a string
concurrent ok spun 20
after ok 1
in a task rejected TypeError Greeter.greet: result: expected a string
after the task ok spun 10
plain x g 0
",
        ),
    ] {
        let built = build(name);
        for mode in ["plain", "poisoned"] {
            let (stdout, stderr) = run_host(&built, mode, host);
            assert_eq!(stdout, expected, "{name}, {mode} run; stderr:\n{stderr}");
            assert_eq!(stderr, "", "{name}, {mode} run");
        }
    }
}

#[test]
fn a_promise_hook_inside_a_step_calls_an_export_as_a_host_call() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_interface_objects_hook");
    let (stdout, stderr) = run_host(&built, "plain", HOST_HOOK);
    assert_eq!(stdout, "hook saw the thrown value\nhelloLater ok 1\n", "stderr:\n{stderr}");
    assert_eq!(stderr, "");
}

#[test]
fn a_handle_from_another_instance_keeps_its_hint() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_interface_objects_others");
    let (stdout, stderr) = run_host(&built, "plain", HOST_OTHERS);
    assert_eq!(
        stdout,
        "other instance refused TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
own ok x a 0
other instance Tag refused TypeError retag: t: expected a Tag handle; a handle works only in the copy of the library that made it; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
",
        "stderr:\n{stderr}"
    );
    assert_eq!(stderr, "");
}

/// A parameter of an interface that takes a JS object names the fields and
/// methods in the `.d.ts`; a `mut self` interface's stays a handle, and so
/// does every result. Each interface's JSDoc says which, and why.
#[test]
fn the_dts_offers_an_object_type_beside_the_handle() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_objects_dts");
    build_library(&dir);
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for (name, says) in [
        (
            "Greeter",
            "A parameter of this type also takes an object with its fields and methods. Each method must return a value of its result type, and never wait. A throw or a refused result fails only that call: a plain export throws it, and a waiting export rejects with it. */",
        ),
        ("Counter", "A parameter of this type takes no object: `Counter.bump` takes `mut self`. */"),
    ] {
        let declaration = format!("export declare interface {name} {{");
        let at = dts.find(&declaration).unwrap_or_else(|| panic!("no `{declaration}`:\n{dts}"));
        let doc = dts[..at].lines().last().unwrap_or("");
        assert!(doc.starts_with("/** An opaque lsc value.") && doc.ends_with(says), "{name}'s JSDoc: {doc}");
    }
    let greeter = "Greeter | { readonly name: string; greet(who: string): string; count(xs: readonly number[]): number }";
    let fetcher = "Fetcher | { fetch(key: string): string | Promise<string> }";
    for line in [
        "export declare function check(v: StatementVerifier | { verify(server_key: string, bytes: string, sig: string): boolean }, key: string): boolean;".to_string(),
        format!("export declare function hello(g: {greeter}): string;"),
        format!("export declare function keep(g: {greeter}): Greeter;"),
        format!("export declare function fetchBoth(a: {fetcher}, b: {fetcher}): Promise<string>;"),
        "export declare function slow(base: string): Fetcher;".to_string(),
        "export declare function tally(c: Counter): bigint;".to_string(),
        "export declare function logTwice(l: Logger | { log(line: string): void }, line: string): number;"
            .to_string(),
        format!("export declare function rewrap(w: Wrapper | {{ wrap(g: Greeter): {greeter} }}, g: {greeter}): string;"),
        "export declare function shifted(m: Mover | { shift(p: Point): Point }): number;".to_string(),
        "export declare function feed(s: Sink | { take(b: Batch): number; takeAll(bs: readonly Batch[]): number; takeBag(bag: Bag): number }): string;".to_string(),
    ] {
        assert!(dts.contains(&line), "the .d.ts lacks `{line}`:\n{dts}");
    }
}

/// Each reason that an interface takes no JS object, in the interface's
/// `.d.ts` JSDoc, and its
/// parameter takes a handle only. Three reasons have no case, since no
/// program reaches them: "has no signature"; "has a type parameter",
/// which the checker refuses in an interface; and "takes or returns
/// `Self`", since the checker refuses such an interface as a value type.
#[test]
fn each_refusal_reason_is_in_the_dts() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_objects_refusals");
    for (case, (decl, says)) in [
        ("pub interface I:\n  data: Bytes\n  fn size(self) -> int32\n", "field `I.data` is a `Bytes`"),
        (
            "pub interface I:\n  fn fill(self, mut xs: List<int32>)\n",
            "`I.fill` takes the `mut` parameter `xs`",
        ),
        ("pub interface I:\n  fn read[fs](self) -> str\n", "`I.read` takes the capability `fs`"),
        ("pub interface I:\n  fn put(self, b: Bytes) -> int32\n", "`I.put` takes `b: Bytes`"),
        // A union whose members JS cannot tell apart; `int | null` now
        // crosses.
        (
            "pub interface I:\n  fn put(self, x: int32 | float64) -> int32\n",
            "`I.put` takes `x: float64 | int32`",
        ),
        (
            "pub interface I:\n  fn put(self, xss: List<List<int32>>) -> int32\n",
            "`I.put` takes `xss: List<List<int32>>`",
        ),
        (
            "pub struct Raw:\n  data: Bytes\n\npub interface I:\n  fn put(self, r: Raw) -> int32\n",
            "`I.put` takes `r: Raw`",
        ),
        ("pub interface I:\n  fn get(self) -> Bytes\n", "`I.get` returns a `Bytes`"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("{decl}\npub fn keep(x: I) -> I:\n  x\n");
        let dir = root.join(case.to_string());
        build_library_of(&dir, &source);
        let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
        let head = "export declare interface I {";
        let at = dts.find(head).unwrap_or_else(|| panic!("{says}: no `{head}`:\n{dts}"));
        let doc = dts[..at].lines().last().unwrap_or("");
        let reason = format!("A parameter of this type takes no object: {says}. */");
        assert!(doc.ends_with(&reason), "{says}: the JSDoc is {doc}");
        assert!(dts.contains("export declare function keep(x: I): I;"), "{says}:\n{dts}");
    }
}

/// A dependency package's interface, whose linked name differs from its
/// `.d.ts` name.
const SHAPES: &str = "pub interface Shape:
  fn area(self) -> int32

pub struct Sq impl Shape:
  side: int32

  fn area(self) -> int32: 4
";

const APP_MANIFEST: &str = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  deps: [Dep(name: \"shapes\", path: \"../shapes\")]
)
";

const APP: &str = "import shapes

pub interface Named:
  fn name(self) -> str

struct Me impl Named:
  n: str

  fn name(self) -> str: self.n

pub fn named() -> Named:
  Me(n: \"me\") as Named

pub fn square() -> shapes.Shape:
  shapes.Sq(side: 2) as shapes.Shape

pub fn area(s: shapes.Shape) -> int32:
  s.area()

pub fn nameOf(n: Named) -> str:
  n.name()
";

const HOST_DEP: &str = r#"
import { out, tryCall } from "./pre.mjs";
import * as m from "./library.mjs";

out(tryCall("area", () => m.area(m.square())));
out(tryCall("area object", () => m.area({ area() { return 9; } })));
out(tryCall("area of Named", () => m.area(m.named())));
out(tryCall("nameOf Shape", () => m.nameOf(m.square())));
"#;

/// A dependency's interface takes a JS object too. A handle of the wrong
/// interface names the parameter's type by its `.d.ts` name and the held
/// value's by its linked name, so two interfaces named alike in two
/// packages still differ in the message. Plain only.
#[test]
fn a_dependency_interface_keeps_its_names() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_objects_dep");
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in [
        ("shapes/package.lsc", "Package(name: \"pacific/shapes\", version: \"0.1.0\")\n"),
        ("shapes/shapes.lsc", SHAPES),
        ("app/package.lsc", APP_MANIFEST),
        ("app/main.lsc", APP),
        ("pre.mjs", PRE),
        ("host.mjs", HOST_DEP),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, body);
    }
    let lock = lsc().current_dir(&dir).args(["pkg", "lock", "app"]).output().unwrap();
    assert!(lock.status.success(), "pkg lock: {}", String::from_utf8_lossy(&lock.stderr));
    let build = lsc()
        .current_dir(&dir)
        .args(["build", "--target", "node", "app", "-o", "library.mjs"])
        .output()
        .unwrap();
    assert!(build.status.success(), "the build failed: {}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new("node").arg(dir.join("host.mjs")).output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert_eq!(
        stdout,
        "area ok 4
area object ok 9
area of Named refused TypeError area: s: expected a Shape handle, not a Named handle
nameOf Shape refused TypeError nameOf: n: expected a Named handle, not a pacific/shapes::Shape handle
",
        "stderr:\n{stderr}"
    );
    assert_eq!(stderr, "");
}

/// A JS object's absent or
/// `undefined` field reads as `null` when the field admits `null`, plain
/// and under the poisoned prelude.
#[test]
fn an_absent_field_that_admits_null_reads_as_null() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build_of("node_interface_objects_props", PROPS_LIBRARY);
    for mode in ["plain", "poisoned"] {
        let (stdout, stderr) = run_host(&built, mode, PROPS_HOST);
        assert_eq!(stdout, PROPS_EXPECTED, "{mode} run; stderr:\n{stderr}");
        assert_eq!(stderr, "", "{mode} run");
    }
}

/// R1: the `.d.mts` makes a field that admits `null` optional, so `tsc
/// --strict` takes a component call that leaves it out, and still wants
/// the others.
#[test]
fn a_field_that_admits_null_is_optional_in_the_dts() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_interface_objects_props_dts");
    build_library_of(&dir, PROPS_LIBRARY);
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    let props = "SwitchProps | { readonly id: string; readonly checked: boolean; readonly label: string; readonly sub?: string | null; readonly disabled?: boolean | null; onCheckedChange(checked: boolean): void }";
    for line in [
        format!("export declare function describe(p: {props}): string;"),
        format!(
            "export declare function card(c: Card | {{ readonly props: {props}; readonly note?: string | null; readonly extra?: {props} | null }}): string;"
        ),
        "export declare function either(x: string | null): string;".to_string(),
    ] {
        assert!(dts.contains(&line), "the .d.ts lacks `{line}`:\n{dts}");
    }
    let Some(tsc) = tsc::tsc() else {
        return;
    };
    write(&dir.join("package.json"), "{ \"type\": \"module\" }\n");
    write(&dir.join("host.tsx"), PROPS_TSX);
    let run = Command::new(tsc)
        .current_dir(&dir)
        .args(["--strict", "--noEmit", "--target", "es2022", "--module", "nodenext"])
        .args(["--moduleResolution", "nodenext", "--jsx", "preserve", "host.tsx"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "tsc --strict refused the host:\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}
