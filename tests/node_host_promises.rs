//! A JS method that returns a promise
//! (docs/j1-js-backend.md, "A JS method that returns a promise"). In an
//! interface that takes a JS object, a requirement that lists `task` may be
//! met by a method that returns a promise: lsc code calls it with `<=`, the
//! calling task waits for the promise as for a host operation, and a
//! rejection, or a throw, comes back as the requirement's `IoError`. A
//! promise of a subclass or of another realm, or one with its own `then`,
//! fails the call, and so does a value the success type refuses. A wait
//! never counts as a deadlock, a stop ends it at once, and a failed call
//! drops it; the promise settling later changes nothing. A loop over
//! promises that are already fulfilled still lets the host's timers run.
//!
//! The host runs three times, as tests/node_waiting_exports.rs's does:
//! 1. plain;
//! 2. under `tests/golden_node.rs`'s poisoned prelude, where node runs no
//!    `setImmediate` callback, so only calls whose host methods give plain
//!    values, or throw, or give a refused value, run;
//! 3. under the same prelude, with the host putting back only the probes
//!    that break node's own callback dispatch ("callbacks"), so the waits
//!    run while `Promise.prototype.then`, `Promise.reject`, `setTimeout`
//!    and `setImmediate` stay poisoned.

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

/// tests/compiler_lsc2_n13/libraries/host-promises-library.lsc copies this.
const LIBRARY: &str = "
pub interface Host:
  fn fetch[task](self, path: str) -> str | IoError

pub interface Store:
  fn save[task](self, key: str) -> null | IoError

pub interface Pinger:
  fn ping(self) -> int32

fn fetchOf[task](host: Host, path: str) -> str | IoError:
  r <= host.fetch(path)
  r

fn shown(r: str | IoError) -> str:
  if r is IoError: return \"failed: \" + r.message
  \"got \" + r

pub fn page[task](host: Host, path: str) -> str:
  r <= host.fetch(path)
  shown(r)

pub fn store[task](s: Store, key: str) -> str:
  r <= s.save(key)
  if r is IoError: return \"failed: \" + r.message
  \"saved\"

pub fn pair[task](host: Host) -> str:
  a = task fetchOf(host, \"/1\")
  b = task fetchOf(host, \"/2\")
  x <= a
  y <= b
  shown(x) + \", \" + shown(y)

pub fn bounded[clock, task](host: Host, ms: int in 0..100_000) -> str:
  r <= within(ms: ms, fetchOf(host, \"/slow\"))
  if r is TimedOutError: return \"timed out\"
  shown(r)

pub fn spin[task](host: Host, limit: int in 0..1_000_000) -> int:
  let i = 0
  while i < limit:
    r <= host.fetch(\"/tick\")
    if r is IoError: return -1
    if r == \"fired\": return i
    now i = i.add(1, saturate)
  -1

// Pings once its own wait is over, so the other task waits by then.
fn pingLater[task](host: Host, p: Pinger) -> int32:
  r <= host.fetch(\"/first\")
  if r is IoError: return -1
  p.ping()

pub fn dropped[task](host: Host, p: Pinger) -> str:
  a = task fetchOf(host, \"/never\")
  b = task pingLater(host, p)
  y <= b
  x <= a
  shown(x) + y.text()
";

/// Loaded first by every host: it captures what the host needs before the
/// library's module body (and so the poisoned prelude) runs.
const PRE: &str = r#"
import { writeSync } from "node:fs";
import { runInNewContext } from "node:vm";
const S = String;
const TE = TypeError;
const define = Object.defineProperty;
const getProto = Object.getPrototypeOf;
const create = Object.create;
const gopd = Object.getOwnPropertyDescriptor;
const TA = getProto(Uint8Array.prototype);
const lengthGet = gopd(TA, "length").get;
const arrayFns = [];
const arrayNames = ["push", "pop", "shift", "unshift", "splice"];
for (let i = 0; i < arrayNames.length; i++) arrayFns[i] = Array.prototype[arrayNames[i]];
const timeout = setTimeout;
const resolveFn = Promise.resolve.bind(Promise);
// Another realm's `Promise`, which the poisoned prelude never reaches.
const elsewhereResolve = runInNewContext("(v) => Promise.resolve(v)");
let unhandled = 0;
process.on("unhandledRejection", () => {
  unhandled += 1;
});
export const out = (s) => writeSync(1, s + "\n");
export const show = async (label, p) => {
  try {
    const v = await p;
    return label + " ok " + S(v);
  } catch (e) {
    return label + " rejected " + (e instanceof TE ? "TypeError " : "Error ") + e.message;
  }
};
export const sleep = (ms) => new Promise((r) => timeout(r, ms));
export const after = (ms, f) => timeout(f, ms);
export const resolved = (v) => resolveFn(v);
export const elsewhere = (v) => elsewhereResolve(v);
export const unhandledCount = () => unhandled;
export const ownThen = (p) => {
  define(p, "then", { __proto__: null, value: () => {}, writable: true, configurable: true });
  return p;
};
export const ownConstructor = (p) => {
  define(p, "constructor", { __proto__: null, value: Promise, writable: true, configurable: true });
  return p;
};
// An object with no prototype: resolving a promise with it reads its
// `then`, which the prelude's `Object.prototype.then` would poison;
// `Object.create` is captured, since the prelude poisons it too.
export const bare = () => create(null);
// Mode 3: put back the probes that break node's own callback dispatch,
// and nothing else (tests/node_waiting_exports.rs, `allowHostCallbacks`).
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
/// doc). It never calls `then`, `Promise.reject` or the global timers.
const HOST: &str = r#"
import {
  out,
  show,
  sleep,
  after,
  resolved,
  elsewhere,
  unhandledCount,
  ownThen,
  ownConstructor,
  bare,
  allowHostCallbacks,
} from "./pre.mjs";
import * as m from "./library.mjs";

const MODE = "@MODE@";
if (MODE === "callbacks") allowHostCallbacks();

// Calls whose host methods never wait: each ends inside its first slice.
out(await show("plain", m.page({ fetch: (p) => "plain " + p }, "/c")));
out(await show("throw", m.page({ fetch: () => { throw new Error("threw"); } }, "/d")));
out(await show("throw junk", m.page({ fetch: () => { throw 42; } }, "/e")));
out(await show("thenable", m.page({ fetch: () => ({ then(r) { r("t"); } }) }, "/f")));
class Sub extends Promise {}
out(await show("subclass", m.page({ fetch: () => Sub.resolve("s") }, "/g")));
out(await show("elsewhere", m.page({ fetch: () => elsewhere("e") }, "/h")));
out(await show("own then", m.page({ fetch: () => ownThen(resolved("o")) }, "/i")));
out(await show("own constructor", m.page({ fetch: () => ownConstructor(resolved("o")) }, "/j")));
out(await show("store null", m.store({ save: () => null }, "k")));
out(await show("store bad", m.store({ save: () => 1 }, "k")));
out("--");
if (MODE !== "poisoned") {
  out(await show("async", m.page({ fetch: async (p) => "body of " + p }, "/a")));
  out(await show("reject", m.page({ fetch: async () => { throw new Error("404"); } }, "/b")));
  out(await show("reject junk", m.page({ fetch: async () => { throw 42; } }, "/b")));
  const getter = { get message() { return "from a getter"; } };
  out(await show("reject getter", m.page({ fetch: async () => { throw getter; } }, "/b")));
  out(await show("bad value", m.page({ fetch: async () => 5 }, "/b")));
  out(await show("object value", m.page({ fetch: async () => bare() }, "/b")));
  out(await show("store", m.store({ save: async () => {} }, "k")));
  out(await show("store reject", m.store({ save: async () => { throw new Error("disk full"); } }, "k")));
  let n = 0;
  const slowly = { fetch: (p) => { n += 1; const k = n; return new Promise((r) => after(10 * (3 - k), () => r("one " + p))); } };
  out(await show("pair", m.pair(slowly)));

  // Many calls at once, each waiting on its own promise.
  const calls = [];
  for (let i = 0; i < 20; i++) {
    calls.push(m.page({ fetch: (p) => new Promise((r) => after(20 - i, () => r("n" + i))) }, "/"));
  }
  let joined = "";
  for (let i = 0; i < calls.length; i++) joined = joined + (i === 0 ? " " : ", ") + (await calls[i]);
  out("many" + joined);

  // A wait counts as a host operation: a promise that never settles is no
  // deadlock, and the call stays pending.
  let settled = "pending";
  (async () => {
    settled = await show("never", m.page({ fetch: () => new Promise(() => {}) }, "/never"));
  })();
  await sleep(50);
  out("never " + settled);

  const clock = m.caps({ clock: true });
  // A stop ends the wait at once; the promise's later rejection is
  // handled, and changes nothing.
  out(await show("bounded", m.bounded(clock, { fetch: () => new Promise(() => {}) }, 20n)));
  const late = { fetch: () => new Promise((_, no) => after(60, () => no(new Error("late")))) };
  out(await show("bounded late", m.bounded(clock, late, 20n)));
  out(await show("bounded in time", m.bounded(clock, { fetch: async () => "soon" }, 5000n)));

  // A failed call drops its wait; the promise settling later changes
  // nothing.
  let settle;
  const held = {
    fetch: (p) => (p === "/never" ? new Promise((r) => { settle = r; }) : new Promise((r) => after(5, () => r("x")))),
  };
  out(await show("dropped", m.dropped(held, { ping: () => { throw new Error("ping down"); } })));
  settle("too late");
  await sleep(20);
  out(await show("after the drop", m.page({ fetch: async (p) => "body of " + p }, "/a")));

  // Promises that are already fulfilled still let the host's timers run.
  let fired = false;
  after(1, () => { fired = true; });
  const spun = await m.spin({ fetch: () => resolved(fired ? "fired" : "not yet") }, 1000000n);
  out("spin saw the timer " + (spun > 0n));

  await sleep(100);
}
out("unhandled " + unhandledCount());
"#;

const EXPECTED_SYNC: &str = "plain ok got plain /c
throw ok failed: threw
throw junk ok failed: the host's method threw
thenable rejected TypeError Host.fetch: result: expected a string or a promise of one, not an object
subclass rejected TypeError Host.fetch: result: expected a promise of this realm's `Promise`; return `Promise.resolve(p)`
elsewhere rejected TypeError Host.fetch: result: expected a promise of this realm's `Promise`; return `Promise.resolve(p)`
own then rejected TypeError Host.fetch: result: the promise has its own `then`
own constructor rejected TypeError Host.fetch: result: the promise has its own `constructor`
store null ok saved
store bad rejected TypeError Store.save: result: expected undefined or null, or a promise of one
--
";

const EXPECTED_WAITS: &str = "async ok got body of /a
reject ok failed: 404
reject junk ok failed: the host's promise rejected
reject getter ok failed: the host's promise rejected
bad value rejected TypeError Host.fetch: result: expected a string
object value rejected TypeError Host.fetch: result: expected a string or a promise of one, not an object
store ok saved
store reject ok failed: disk full
pair ok got one /1, got one /2
many got n0, got n1, got n2, got n3, got n4, got n5, got n6, got n7, got n8, got n9, got n10, got n11, got n12, got n13, got n14, got n15, got n16, got n17, got n18, got n19
never pending
bounded ok timed out
bounded late ok timed out
bounded in time ok got soon
dropped rejected Error ping down
after the drop ok got body of /a
spin saw the timer true
";

struct Built {
    dir: PathBuf,
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// Builds `source` with the CLI into `dir/library.mjs`.
fn build_library(dir: &Path, source: &str) -> std::process::Output {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let src = dir.join("library.lsc");
    write(&src, source);
    let out = dir.join("library.mjs");
    lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap()
}

/// The library, its poisoned copy, and `pre.mjs`.
fn build(name: &str) -> Built {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let run = build_library(&dir, LIBRARY);
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    let js = std::fs::read_to_string(dir.join("library.mjs")).unwrap();
    let marker = "// --- runtime ready ---";
    let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
    write(&dir.join("library.poisoned.mjs"), &format!("{head}{marker}\n{}\n{tail}", poison_prelude()));
    write(&dir.join("pre.mjs"), PRE);
    Built { dir }
}

/// Runs the host beside the library: the poisoned copy unless `mode` is
/// "plain".
fn run_host(built: &Built, mode: &str) -> (String, String) {
    let sub = built.dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let library = if mode == "plain" { "library.mjs" } else { "library.poisoned.mjs" };
    std::fs::copy(built.dir.join(library), sub.join("library.mjs")).unwrap();
    std::fs::copy(built.dir.join("pre.mjs"), sub.join("pre.mjs")).unwrap();
    let path = sub.join("host.mjs");
    write(&path, &HOST.replace("@MODE@", mode));
    let run = Command::new("node").arg(&path).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
    (String::from_utf8_lossy(&run.stdout).into_owned(), String::from_utf8_lossy(&run.stderr).into_owned())
}

#[test]
fn a_js_method_may_return_a_promise_that_the_task_waits_for() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let built = build("node_host_promises");
    for mode in ["plain", "poisoned", "callbacks"] {
        let (stdout, stderr) = run_host(&built, mode);
        let waits = if mode == "poisoned" { "" } else { EXPECTED_WAITS };
        assert_eq!(stdout, format!("{EXPECTED_SYNC}{waits}unhandled 0\n"), "{mode} run; stderr:\n{stderr}");
        assert_eq!(stderr, "", "{mode} run");
    }
}

#[test]
fn the_dts_offers_a_promise_of_the_success_value() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_host_promises_dts");
    let run = build_library(&dir, LIBRARY);
    assert!(run.status.success(), "the build failed: {}", String::from_utf8_lossy(&run.stderr));
    let dts = std::fs::read_to_string(dir.join("library.d.mts")).unwrap();
    for wanted in [
        "Host | { fetch(path: string): string | Promise<string> }",
        "Store | { save(key: string): void | null | Promise<void | null> }",
    ] {
        assert!(dts.contains(wanted), "no `{wanted}` in:\n{dts}");
    }
}

/// The two compile errors, each with the line to write: a call of a
/// requirement that lists `task` takes `<=`, and in an interface that takes
/// a JS object such a requirement's result has an `IoError` member.
#[test]
fn a_waiting_requirement_takes_a_wait_and_an_io_error() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_host_promises_errors");
    for (name, source, wanted) in [
        (
            "no-wait",
            "pub interface Host:
  fn fetch[task](self, path: str) -> str | IoError

pub fn page[task](host: Host, path: str) -> str:
  r = host.fetch(path)
  if r is IoError: return r.message
  r
",
            ["library.lsc:5:11: error: `Host.fetch` waits for the host; write `x <= host.fetch(...)`", ""],
        ),
        (
            "no-io-error",
            "pub interface Host:
  fn fetch[task](self, path: str) -> str
  fn save[task](self, key: str)

pub fn page[task](host: Host, path: str) -> str:
  body <= host.fetch(path)
  body
",
            [
                "library.lsc:2:3: error: `Host.fetch` can wait for a JS method, and a host's promise can fail: its result must have an `IoError` member",
                "help: write `fn fetch[task](self, path: str) -> str | IoError`",
            ],
        ),
        (
            "no-io-error-no-value",
            "pub interface Store:
  fn save[task](self, key: str)

pub fn store[task](s: Store) -> int:
  <= s.save(\"k\")
  1
",
            [
                "library.lsc:2:3: error: `Store.save` can wait for a JS method, and a host's promise can fail: its result must have an `IoError` member",
                "help: write `fn save[task](self, key: str) -> null | IoError`",
            ],
        ),
    ] {
        let run = build_library(&dir.join(name), source);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{name}: the build passed");
        for line in wanted {
            assert!(stderr.contains(line), "{name}: no `{line}` in:\n{stderr}");
        }
    }
}
