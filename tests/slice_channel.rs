//! The failure paths and the lifecycle of the `MessageChannel` slice
//! fallback (docs/j1-js-backend.md, "Slices without `setImmediate`").
//! tests/browser_library.rs covers the path where every post works; this
//! file covers what happens when the captured `postMessage` throws, and
//! counts the channels the runtime opens and the ports it closes.
//!
//! One host script runs under node and under Deno, each with `setImmediate`
//! deleted before the import (Deno 2.9 has `setImmediate`, so without the
//! delete it takes node's path and opens no channel). Before the import the
//! host wraps `MessageChannel` (a subclass that counts each channel and
//! keeps its two ports), `MessagePort.prototype.close` (counts each of
//! those ports it closes) and `MessagePort.prototype.postMessage` (counts
//! each post, notes whether it came inside the export call, and throws
//! `post refused` on the post the host names). The runtime takes the
//! wrappers at load. Each case imports a copy of the library of its own, so
//! a case that stops the runtime leaves the next one a fresh one.
//!
//! 1. Lifecycle: a long call, a second long call, a call that fits one slice,
//!    and a call woken by the host's promise. Each busy spell opens one
//!    channel and closes both its ports; a call that fits one slice opens
//!    none.
//! 2. A throwing post on the first post and on a later one, from an inline
//!    export call, from a deferred first slice (a call made with 512 to
//!    4,096 probe frames of stack left: `$runDeferred`) and from the wake of
//!    a host's promise (`$hostAwait`). Each call rejects with the documented
//!    abort error, the next call rejects at once because the runtime
//!    stopped (docs/j1-js-backend.md, "Waiting exports", the schedule's
//!    abort item), and the channel the throwing post was for is closed.
//! 3. The `setTimeout` fallback, with `MessageChannel` removed too.
//!
//! The host never calls `process.exit` or `Deno.exit`: it must end by
//! itself within `HOST_LIMIT`. A port left open and listening keeps node
//! and Deno alive, so a channel the runtime leaves open fails the test, as
//! does a call that never settles (both report an unsettled top-level
//! `await` and exit with an error).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const LIBRARY: &str = "service Counter:
  let total: int in 0..1_000_000 = 0

  fn add(n: int in 0..10) -> int:
    k = total
    if k <= 999_990: now total = k + n
    total

pub fn steps[task](n: int in 0..200_000) -> int:
  c = Counter()
  let i = 0
  while i < n:
    await c.add(1)
    now i = i + 1
  r <= c.add(0)
  r

pub interface Host:
  fn fetch[task](self, path: str) -> str | IoError

pub fn page[task](host: Host, path: str) -> str:
  r <= host.fetch(path)
  if r is IoError: return \"failed: \" + r.message
  \"got \" + r
";

/// The cases' copies of the library, each imported once.
const COPIES: &[&str] = &[
    "lifecycle",
    "inline-1",
    "inline-2",
    "wake-1",
    "deferred-1-0",
    "deferred-1-1",
    "deferred-1-2",
    "deferred-1-3",
    "deferred-1-4",
    "deferred-2-0",
    "deferred-2-1",
    "deferred-2-2",
    "deferred-2-3",
    "deferred-2-4",
    "timeout",
];

/// The host's body, after its `out` and the delete of `setImmediate`.
const BODY: &str = r#"out("setImmediate " + typeof globalThis.setImmediate);
const Channel = globalThis.MessageChannel;
const close = MessagePort.prototype.close;
const post = MessagePort.prototype.postMessage;
// The ports of each channel made since the import, until each is closed.
const live = new Set();
let opened = 0;
let closed = 0;
let posts = 0;
// The number of the post that throws, or 0 for none.
let failAt = 0;
let inCall = false;
let postsInCall = 0;
let thrownInCall = "no post threw";
globalThis.MessageChannel = class extends Channel {
  constructor() {
    super();
    opened += 1;
    live.add(this.port1);
    live.add(this.port2);
  }
};
MessagePort.prototype.close = function () {
  if (live.delete(this)) closed += 1;
  return Reflect.apply(close, this, []);
};
MessagePort.prototype.postMessage = function (message) {
  posts += 1;
  if (inCall) postsInCall += 1;
  if (posts === failAt) {
    thrownInCall = String(inCall);
    throw new Error("post refused");
  }
  return Reflect.apply(post, this, [message]);
};
const load = (name) => import("./" + name + ".mjs");
const settled = async (p) => {
  try {
    return "resolved " + (await p);
  } catch (e) {
    return "rejected " + (e instanceof Error ? e.message : String(e));
  }
};
const later = { fetch: (p) => new Promise((r) => setTimeout(() => r("later " + p), 5)) };
const channels = (o, c) =>
  "channels opened " + (opened - o) + ", ports closed " + (closed - c) + ", ports open " + live.size;

// Calls `f` at once (`depth` 0) or from `depth` frames of `down`, counting
// the posts made before it returns. `p` is `null` if the call threw (the
// host's own frames overflowed).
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
const callAt = (depth, f) => {
  const slot = { __proto__: null, p: null };
  postsInCall = 0;
  try {
    down(0, depth, () => {
      inCall = true;
      try {
        slot.p = f();
      } catch (e) {
        // The host's own call overflowed.
      }
      inCall = false;
      return 0;
    });
  } catch (e) {
    // The host's own frames overflowed.
  }
  inCall = false;
  return { p: slot.p, inside: postsInCall };
};

// 1. Lifecycle.
{
  const m = await load("lifecycle");
  const run = async (label, f) => {
    const o = opened;
    const c = closed;
    const call = callAt(0, f);
    const r = await settled(call.p);
    out(label + ": " + r + "; posts in the call " + call.inside + "; " + channels(o, c));
  };
  await run("long", () => m.steps(100000n));
  await run("again", () => m.steps(20000n));
  await run("short", () => m.steps(3n));
  await run("host promise", () => m.page(later, "/a"));
}

// 2. A throwing post. `nth` is the post that throws, counted from the call.
const report = async (label, m, call, r, o, c) => {
  failAt = 0;
  const next = await settled(m.steps(3n));
  out(
    label + ": " + r + "; posts in the call " + call.inside + ", the throwing post in the call " + thrownInCall +
      "; next call " + next + "; " + channels(o, c)
  );
};
const inline = async (label, name, nth, f) => {
  const m = await load(name);
  const o = opened;
  const c = closed;
  failAt = posts + nth;
  thrownInCall = "no post threw";
  const call = callAt(0, () => f(m));
  await report(label, m, call, await settled(call.p), o, c);
};
await inline("inline, post 1 throws", "inline-1", 1, (m) => m.steps(100000n));
await inline("inline, post 2 throws", "inline-2", 2, (m) => m.steps(100000n));
await inline("host promise, post 1 throws", "wake-1", 1, (m) => m.page(later, "/b"));

// The deferred band, scanned up from the stack's limit with every post
// working: a call there returns with no post made, and its first slice
// runs (and posts) from `$runDeferred`'s microtask. The band moves as the
// JIT warms up, so each attempt scans a fresh copy and then, at once, makes
// the failing call from the middle of the band; a call that ran inline
// after all is retried on the next copy.
const kindOf = async (call) => {
  if (call.p === null) return "threw";
  const r = await settled(call.p);
  if (r === "rejected " + TOO_LITTLE) return "refused";
  if (r !== "resolved 2000") return "bad " + r;
  return call.inside > 0 ? "inline" : "deferred";
};
const band = async (m) => {
  const limit = measure();
  let first = -1;
  let last = -1;
  for (let k = 2; k < limit; k += 8) {
    const kind = await kindOf(callAt(limit - k, () => m.steps(2000n)));
    if (kind.startsWith("bad")) return kind;
    if (kind === "deferred") {
      if (first < 0) first = k;
      last = k;
    } else if (kind === "inline" && first >= 0) break;
  }
  return first < 0 ? "no deferred band" : limit - ((first + last) >> 1);
};
const deferred = async (label, nth) => {
  let line = label + ": no deferred call in 5 attempts";
  for (let attempt = 0; attempt < 5; attempt++) {
    const m = await load("deferred-" + nth + "-" + attempt);
    const depth = await band(m);
    if (typeof depth !== "number") {
      line = label + ": " + depth;
      continue;
    }
    const o = opened;
    const c = closed;
    failAt = posts + nth;
    thrownInCall = "no post threw";
    const call = callAt(depth, () => m.steps(2000n));
    if (call.p === null || call.inside > 0) {
      failAt = 0;
      await settled(call.p);
      continue;
    }
    const r = await settled(call.p);
    if (r === "rejected " + TOO_LITTLE) {
      failAt = 0;
      continue;
    }
    await report(label, m, call, r, o, c);
    return;
  }
  out(line);
};
await deferred("deferred, post 1 throws", 1);
await deferred("deferred, post 2 throws", 2);

// 3. The `setTimeout` fallback.
globalThis.MessageChannel = undefined;
{
  const t = await load("timeout");
  const o = opened;
  const c = closed;
  const long = await settled(t.steps(5000n));
  const short = await settled(t.steps(3n));
  out("timeout: " + long + ", " + short + "; " + channels(o, c));
}
"#;

/// What both hosts print.
const EXPECTED: &str = "setImmediate undefined
long: resolved 100000; posts in the call 1; channels opened 1, ports closed 2, ports open 0
again: resolved 20000; posts in the call 1; channels opened 1, ports closed 2, ports open 0
short: resolved 3; posts in the call 0; channels opened 0, ports closed 0, ports open 0
host promise: resolved got later /a; posts in the call 0; channels opened 1, ports closed 2, ports open 0
inline, post 1 throws: rejected steps: runtime error on the node target: post refused; posts in the call 1, the throwing post in the call true; next call rejected steps: the runtime stopped after an earlier runtime error: post refused; channels opened 1, ports closed 2, ports open 0
inline, post 2 throws: rejected steps: runtime error on the node target: post refused; posts in the call 1, the throwing post in the call false; next call rejected steps: the runtime stopped after an earlier runtime error: post refused; channels opened 1, ports closed 2, ports open 0
host promise, post 1 throws: rejected lsc: runtime error on the node target: post refused; posts in the call 0, the throwing post in the call false; next call rejected steps: the runtime stopped after an earlier runtime error: post refused; channels opened 1, ports closed 2, ports open 0
deferred, post 1 throws: rejected steps: runtime error on the node target: post refused; posts in the call 0, the throwing post in the call false; next call rejected steps: the runtime stopped after an earlier runtime error: post refused; channels opened 1, ports closed 2, ports open 0
deferred, post 2 throws: rejected steps: runtime error on the node target: post refused; posts in the call 0, the throwing post in the call false; next call rejected steps: the runtime stopped after an earlier runtime error: post refused; channels opened 1, ports closed 2, ports open 0
timeout: resolved 5000, resolved 3; channels opened 0, ports closed 0, ports open 0
";

/// Node's prelude: no `process.exit`.
const NODE_HOST: &str = r#"const out = (line) => process.stdout.write(line + "\n");
delete globalThis.setImmediate;
@BODY@"#;

/// Deno's prelude: no `Deno.exit`.
const DENO_HOST: &str = r#"const out = (line) => console.log(line);
delete globalThis.setImmediate;
@BODY@"#;

/// How long a host may run. Each takes a few seconds, most of it the scan
/// for the deferred band.
const HOST_LIMIT: Duration = Duration::from_secs(120);

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// Whether every CI runner of ours has Deno, so that a missing `deno` there
/// fails the test rather than skipping it, as a missing Chrome does on
/// CI (tests/support/chrome.rs). False: no runner has Deno yet, and true would
/// make main red.
const RUNNERS_HAVE_DENO: bool = false;

/// Deno: `LSC_DENO` if set, else `deno` on `PATH`, else `~/.deno/bin/deno`
/// (where Deno's installer puts it). With none it prints a `skipped:` line
/// and the test returns, except with `LSC_REQUIRE_DENO=1`, or on a CI
/// runner (`LSC_CI_HOME`) once `RUNNERS_HAVE_DENO` is true. An `LSC_DENO`
/// that does not run always fails: it was set on purpose.
fn deno() -> Option<OsString> {
    let runs = |deno: &OsString| {
        Command::new(deno)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if let Some(deno) = std::env::var_os("LSC_DENO").filter(|v| !v.is_empty()) {
        // The host runs in the test's own directory, so a relative path is
        // made absolute here, as tests/support/tsc.rs does for `LSC_TSC`.
        let path = PathBuf::from(&deno);
        let deno = if path.components().count() > 1 && path.is_relative() {
            std::env::current_dir().unwrap().join(path).into_os_string()
        } else {
            deno
        };
        assert!(runs(&deno), "LSC_DENO={} does not run `--version`", deno.to_string_lossy());
        return Some(deno);
    }
    let installed =
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".deno/bin/deno").into_os_string());
    if let Some(found) = [Some(OsString::from("deno")), installed].into_iter().flatten().find(runs) {
        return Some(found);
    }
    let required = std::env::var_os("LSC_REQUIRE_DENO").is_some_and(|v| v == "1");
    let ci = std::env::var_os("LSC_CI_HOME").is_some() && RUNNERS_HAVE_DENO;
    assert!(
        !required && !ci,
        "no Deno runs here, and {} is set: install Deno 2 (https://docs.deno.com/runtime/getting_started/installation/) \
         or set LSC_DENO to one",
        if required { "LSC_REQUIRE_DENO=1" } else { "LSC_CI_HOME" }
    );
    eprintln!("skipped: no Deno (LSC_DENO is unset, and neither `deno` on PATH nor ~/.deno/bin/deno runs)");
    None
}

/// Runs `command`, killing it after `limit`; the output, and whether it
/// ended by itself.
fn run_within(mut command: Command, limit: Duration) -> (Output, bool) {
    use std::io::Read;
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let deadline = Instant::now() + limit;
    let (status, ended) = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break (status, true);
        }
        if Instant::now() > deadline {
            child.kill().ok();
            break (child.wait().unwrap(), false);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    (Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }, ended)
}

/// Builds the library into a directory of the test's own, with one copy of
/// the module per case (`COPIES`) and the host as `host.mjs`.
fn build(name: &str, host: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir.join("work.lsc"), LIBRARY);
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "work.lsc", "--target", "node", "-o", "work"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the library did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let module = std::fs::read_to_string(dir.join("work.mjs")).unwrap();
    for copy in COPIES {
        write(&dir.join(format!("{copy}.mjs")), &module);
    }
    write(&dir.join("host.mjs"), &host.replace("@BODY@", BODY));
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

/// Checks a host's run: the expected lines, an end by itself, and success.
fn check(host: &str, run: Output, ended: bool) {
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stdout, EXPECTED, "{host}: stderr:\n{stderr}");
    assert!(ended, "{host} did not end by itself within {HOST_LIMIT:?}: the runtime left a channel open");
    assert!(run.status.success(), "{host} exited with {:?}\nstderr:\n{stderr}", run.status);
}

#[test]
fn a_throwing_post_stops_the_runtime_and_closes_its_channel_under_node() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = build("slice_channel_node", NODE_HOST);
    let mut node = Command::new("node");
    node.arg("host.mjs").current_dir(&dir);
    let (run, ended) = run_within(node, HOST_LIMIT);
    check("node", run, ended);
}

#[test]
fn a_throwing_post_stops_the_runtime_and_closes_its_channel_under_deno() {
    let Some(deno) = deno() else { return };
    let dir = build("slice_channel_deno", DENO_HOST);
    let mut run = Command::new(deno);
    // Read access to the test's directory only, for the computed imports.
    run.args(["run", "--no-config", "--no-lock", &format!("--allow-read={}", dir.display()), "host.mjs"])
        .current_dir(&dir)
        .env("DENO_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1");
    let (run, ended) = run_within(run, HOST_LIMIT);
    check("Deno", run, ended);
}
