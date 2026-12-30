//! A waiting library export whose work runs past one scheduler slice, on a
//! host with no `setImmediate` (frontend M1; docs/j1-js-backend.md, "Slices
//! without `setImmediate`"). Before M1 the runtime called the
//! `setImmediate` it captured at load, which a browser does not have: the
//! export rejected, and every later waiting call in that copy of the
//! library failed too.
//!
//! Each test builds the library with `lsc build --target node`, as a page or a
//! bundler would take it. Each host runs an export of 100,000 awaits, then a
//! second call, through each fallback: a `MessageChannel`, then, with that
//! removed too, `setTimeout`. Each fallback gets its own copy of the
//! runtime: a second import of the module under another URL.
//!
//! 1. Under node, with `setImmediate` deleted before the import. Node must
//!    then end by itself: the runtime's channel is open only while a slice
//!    is due.
//! 2. In headless Chrome, with no shim. The page also checks that a timer
//!    the page set runs between slices, before the long call settles.
//!    Chrome runs the page on virtual time (tests/support/chrome.rs,
//!    `run_page`), so this is functional coverage: it does not measure
//!    real-time slice lengths. A missing Chrome is fetched, or fails the
//!    test (tests/support/chrome.rs).
//!
//! Both hosts count the runtime's posts, and poison the channel built-ins
//! after the import, which the runtime must not look up again.
//!
//! The same two hosts also run an export that awaits a JS object's method
//! that returns a promise (frontend M3; `PROMISE_LIBRARY`), and an export whose
//! wrong-scalar list argument must throw `TypeError` before a host that never
//! throws is called (`SCALAR_LIBRARY`).

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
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

pub fn hello() -> str:
  \"hi\"
";

/// The lines both hosts print, through each fallback in turn.
const EXPECTED: &str = "setImmediate undefined
channel steps 100000, posted true, again 20000, reopened true, hello hi
timeout steps 5000, second 3
";

/// The host's body, shared by node and Chrome: `out(line)` records a line.
/// `setImmediate` is gone before it runs. The long call goes first; a
/// second one, also past one slice, must open a new channel once the first
/// call's was closed, and posts again.
///
/// Before the import the host wraps `postMessage` to count the posts; the
/// runtime takes the wrapper at load. After the import it poisons
/// `postMessage`, the `onmessage` setter and `MessageChannel`: the runtime
/// must not look any of them up again.
const BODY: &str = r#"out("setImmediate " + typeof globalThis.setImmediate);
let posts = 0;
const post = MessagePort.prototype.postMessage;
MessagePort.prototype.postMessage = function (message) {
  posts += 1;
  return Reflect.apply(post, this, [message]);
};
const m = await import("./work.mjs");
const poisoned = () => {
  throw new Error("the runtime looked up a channel built-in after load");
};
MessagePort.prototype.postMessage = poisoned;
Object.defineProperty(MessagePort.prototype, "onmessage", { get: poisoned, set: poisoned, configurable: true });
globalThis.MessageChannel = poisoned;
let settled = false;
globalThis.timerRan = "not run";
setTimeout(() => {
  globalThis.timerRan = settled ? "after the call" : "between slices";
}, 0);
const big = await m.steps(100000n);
settled = true;
const before = posts;
const again = await m.steps(20000n);
out("channel steps " + big + ", posted " + (before > 0) + ", again " + again + ", reopened " + (posts > before) + ", hello " + m.hello());
globalThis.MessageChannel = undefined;
const t = await import("./work.mjs?timeout");
out("timeout steps " + (await t.steps(5000n)) + ", second " + (await t.steps(3n)));
"#;

/// Under node: `setImmediate` deleted, then the body. The host does not
/// call `process.exit`: node must end by itself, so a port the runtime left
/// listening (which keeps node alive) fails the test.
const NODE_HOST: &str = r#"const out = (line) => process.stdout.write(line + "\n");
delete globalThis.setImmediate;
try {
@BODY@} catch (e) {
  out("threw " + String((e && e.stack) || e));
}
"#;

/// In Chrome: the body's lines go into the DOM as the hex of their UTF-8
/// bytes (tests/support/chrome.rs, `page_output`), then whether the page's
/// timer ran between slices.
const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>a waiting export past one slice</title>
<pre id="out">lsc-none</pre>
<script type="module">
const lines = [];
const out = (line) => lines.push(line);
const done = (marker, text) => {
  document.getElementById("out").textContent = marker + text + ":lsc-end";
};
try {
@BODY@  let hex = "";
  for (const b of new TextEncoder().encode(lines.join("\n") + "\ntimer " + globalThis.timerRan + "\n")) {
    hex += b.toString(16).padStart(2, "0");
  }
  done("lsc-out:", hex);
} catch (e) {
  done("lsc-error:", lines.join("\n") + "\n" + String((e && e.stack) || e));
}
</script>
"#;

/// How long the node host may run. It takes well under a second.
const NODE_LIMIT: Duration = Duration::from_secs(60);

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

/// Builds the library into a directory of the test's own, as `work.mjs`.
fn build(name: &str) -> PathBuf {
    build_library(name, LIBRARY)
}

/// Builds `library` into a directory of the test's own, as `work.mjs`.
fn build_library(name: &str, library: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir.join("work.lsc"), library);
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
    assert!(!imports_node(&module), "the library imports a node module");
    dir
}

/// Whether `module` imports a `node:` module, statically or dynamically. A
/// library may still name one in a string, as the hash runtime does for
/// `process.getBuiltinModule("node:crypto")`.
fn imports_node(module: &str) -> bool {
    ["from \"node:", "import \"node:", "import(\"node:"].iter().any(|form| module.contains(form))
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

#[test]
fn a_waiting_export_runs_past_one_slice_under_node_without_set_immediate() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = build("browser_library_node");
    write(&dir.join("host.mjs"), &NODE_HOST.replace("@BODY@", BODY));
    let mut node = Command::new("node");
    node.arg("host.mjs").current_dir(&dir);
    let (run, ended) = run_within(node, NODE_LIMIT);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stdout, EXPECTED, "stderr:\n{stderr}");
    assert!(ended, "node did not end by itself within {NODE_LIMIT:?}: the runtime left a channel open");
    assert!(run.status.success(), "node exited with {:?}\nstderr:\n{stderr}", run.status);
}

#[test]
fn a_waiting_export_runs_past_one_slice_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the browser slices test is skipped");
        return;
    };
    let dir = build("browser_library_chrome");
    write(&dir.join("page.html"), &PAGE.replace("@BODY@", BODY));
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = String::from_utf8_lossy(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let text = String::from_utf8(output).unwrap();
    assert_eq!(text, format!("{EXPECTED}timer between slices\n"));
}

/// M3 (docs/j1-js-backend.md, "A JS method that returns a promise"): an export
/// awaits a JS object's method that returns a promise, on a host with no `setImmediate`. The settlement
/// wakes the task through the next slice, so a loop over promises that are
/// already fulfilled still lets a timer the page set run.
const PROMISE_LIBRARY: &str = "pub interface Host:
  fn fetch[task](self, path: str) -> str | IoError

pub fn page[task](host: Host, path: str) -> str:
  r <= host.fetch(path)
  if r is IoError: return \"failed: \" + r.message
  \"got \" + r

pub fn spin[task](host: Host, limit: int in 0..1_000_000) -> int:
  let i = 0
  while i < limit:
    r <= host.fetch(\"/tick\")
    if r is IoError: return -1
    if r == \"fired\": return i
    now i = i + 1
  -1
";

const PROMISE_EXPECTED: &str = "setImmediate undefined
async got body of /a
later got later /b
reject failed: 404
spin saw the timer true
";

const PROMISE_BODY: &str = r#"out("setImmediate " + typeof globalThis.setImmediate);
const m = await import("./work.mjs");
out("async " + (await m.page({ fetch: async (p) => "body of " + p }, "/a")));
const later = (p) => new Promise((r) => setTimeout(() => r("later " + p), 5));
out("later " + (await m.page({ fetch: later }, "/b")));
out("reject " + (await m.page({ fetch: async () => { throw new Error("404"); } }, "/c")));
let fired = false;
setTimeout(() => {
  fired = true;
}, 0);
const spun = await m.spin({ fetch: () => Promise.resolve(fired ? "fired" : "not yet") }, 1000000n);
out("spin saw the timer " + (spun > 0n));
"#;

#[test]
fn a_host_promise_is_awaited_under_node_without_set_immediate() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = build_library("browser_library_promise_node", PROMISE_LIBRARY);
    write(&dir.join("host.mjs"), &NODE_HOST.replace("@BODY@", PROMISE_BODY));
    let mut node = Command::new("node");
    node.arg("host.mjs").current_dir(&dir);
    let (run, ended) = run_within(node, NODE_LIMIT);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stdout, PROMISE_EXPECTED, "stderr:\n{stderr}");
    assert!(ended, "node did not end by itself within {NODE_LIMIT:?}");
    assert!(run.status.success(), "node exited with {:?}\nstderr:\n{stderr}", run.status);
}

#[test]
fn a_host_promise_is_awaited_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the browser promise test is skipped");
        return;
    };
    let dir = build_library("browser_library_promise_chrome", PROMISE_LIBRARY);
    write(&dir.join("page.html"), &PAGE.replace("@BODY@", PROMISE_BODY));
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = String::from_utf8_lossy(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let text = String::from_utf8(output).unwrap();
    // The page's own line about its slice timer: this body sets none.
    assert_eq!(text, format!("{PROMISE_EXPECTED}timer undefined\n"));
}

/// A bad list element must be rejected by the generated export wrapper,
/// before LightScript can call the host. The host deliberately accepts
/// anything and always returns a valid value: a caught exception alone
/// would not prove where validation happened if the host could throw.
const SCALAR_LIBRARY: &str = "pub interface Host:
  fn echo(self, units: List<int32>) -> List<int32>

pub fn echo(host: Host, units: List<int32>) -> List<int32>:
  host.echo(units)
";

const SCALAR_EXPECTED: &str = "valid synchronous, calls 1
bigint TypeError, calls unchanged
bigint after valid element TypeError, calls unchanged
string TypeError, calls unchanged
out-of-range TypeError, calls unchanged
fractional TypeError, calls unchanged
NaN TypeError, calls unchanged
valid again synchronous, calls 2
";

const SCALAR_BODY: &str = r#"const m = await import("./work.mjs");
let calls = 0;
const host = {
  echo: (_units) => {
    calls += 1;
    return [0, 65535];
  },
};
const valid = () => {
  const before = calls;
  const result = m.echo(host, [0, 65535]);
  if (result instanceof Promise || !Array.isArray(result) ||
      result.length !== 2 || result[0] !== 0 || result[1] !== 65535 ||
      calls !== before + 1) {
    throw new Error("valid call was not synchronous or did not call the host exactly once");
  }
};
valid();
out("valid synchronous, calls " + calls);
for (const [label, units] of [
  ["bigint", [1n]],
  ["bigint after valid element", [0, 65535n]],
  ["string", ["1"]],
  ["out-of-range", [0, 2 ** 31]],
  ["fractional", [0, 1.5]],
  ["NaN", [0, NaN]],
]) {
  const before = calls;
  let refused = false;
  try {
    m.echo(host, units);
  } catch (e) {
    if (!(e instanceof TypeError)) throw e;
    refused = true;
  }
  if (calls !== before) throw new Error(label + " reached the nonthrowing host");
  if (!refused) throw new Error(label + " did not synchronously throw TypeError");
  out(label + " TypeError, calls unchanged");
}
valid();
out("valid again synchronous, calls " + calls);
"#;

#[test]
fn a_wrong_scalar_is_refused_before_a_host_call_under_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let dir = build_library("browser_library_scalar_node", SCALAR_LIBRARY);
    write(&dir.join("host.mjs"), &NODE_HOST.replace("@BODY@", SCALAR_BODY));
    let mut node = Command::new("node");
    node.arg("host.mjs").current_dir(&dir);
    let (run, ended) = run_within(node, NODE_LIMIT);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stdout, SCALAR_EXPECTED, "stderr:\n{stderr}");
    assert!(ended, "node did not end by itself within {NODE_LIMIT:?}");
    assert!(run.status.success(), "node exited with {:?}\nstderr:\n{stderr}", run.status);
}

#[test]
fn a_wrong_scalar_is_refused_before_a_host_call_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the browser scalar test is skipped");
        return;
    };
    let dir = build_library("browser_library_scalar_chrome", SCALAR_LIBRARY);
    write(&dir.join("page.html"), &PAGE.replace("@BODY@", SCALAR_BODY));
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = String::from_utf8_lossy(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let text = String::from_utf8(output).unwrap();
    assert_eq!(text, format!("{SCALAR_EXPECTED}timer undefined\n"));
}
