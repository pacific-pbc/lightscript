//! The browser scheduler on Chrome's real clock (#998). tests/browser_library.rs
//! runs its page under `--virtual-time-budget`, where `performance.now()` and
//! timers are virtual: it shows that slices run, yield and resume through
//! the `MessageChannel`, but not that the 5 ms slice limit holds by the
//! wall clock. Here Chrome runs on real time, driven over the DevTools
//! protocol on `--remote-debugging-pipe`: the test opens the page, waits
//! for its load event, then waits for the page's own completion signal
//! (`Runtime.evaluate` of `window.lscDone` with `awaitPromise`), all under
//! one wall-clock deadline, `LIMIT`.
//!
//! The page wraps, before the import, `MessagePort.prototype.postMessage`
//! and the `onmessage` setter, which the runtime takes at load: a slice's
//! length is the time from the start of the message that runs it to the
//! post that schedules the next one. Slices that end the call post nothing
//! and are not counted. The page sizes the export's work so that one step
//! costs about `STEP_US` µs (it times a plain export of the same work
//! first), so 1,000 steps take far longer than 5 ms and each full slice
//! ends on the clock, not on the step count.
//!
//! Bounds, for loaded hosts (often 3x their cores):
//! 1. The median slice is at least 4 ms and at most 25 ms. The runtime
//!    reads the clock every 64 steps, so on an idle host a slice runs 5 ms
//!    plus at most 64 steps (3.2 ms at 50 µs a step); a preempted renderer
//!    stretches that, so the upper bound leaves about 3x. A runtime that
//!    ignored the clock would run 1,000 steps a slice, about 50 ms, as
//!    both steps of a round burn: twice the bound, and still at it on a
//!    host 2x faster than calibrated. A runtime that yielded after
//!    every step would fall under the lower bound. The median, not the
//!    maximum, so a few slices that the OS stretched do not fail the test.
//! 2. At least 20 slices, so the median means something.
//! 3. The page's own `setTimeout(0)` chain ran at least 10 times while the
//!    call ran: the page stays responsive between slices on the real clock.
//!
//! A missing Chrome is fetched, or fails the test
//! (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::{Cdp, field};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// `burn(n)` does `n` units of plain work. Each of `spin`'s `count` rounds
/// burns `n` units, then waits on a service whose method burns `n` units
/// too, so the round's two steps (the caller's and the service's) each
/// burn.
const LIBRARY: &str = "service Counter:
  let total: int in 0..1_000_000 = 0

  fn add(n: int in 0..10, w: int in 0..1_000_000) -> int:
    _ = burn(w)
    k = total
    if k <= 999_990: now total = k + n
    total

fn burn(n: int in 0..1_000_000) -> int:
  let i = 0
  let x: int in 0..1_000 = 0
  while i < n:
    if x < 999:
      now x = x + 1
    else:
      now x = 0
    now i = i + 1
  x

pub fn work(n: int in 0..1_000_000) -> int:
  burn(n)

pub fn spin[task](count: int in 0..100_000, n: int in 0..1_000_000) -> int:
  c = Counter()
  let i = 0
  while i < count:
    _ = burn(n)
    await c.add(1, n)
    now i = i + 1
  r <= c.add(0, 0)
  r
";

/// The cost of one burning step the page aims for, in µs.
const STEP_US: u32 = 50;

/// The rounds of the long call: two burning steps each, about a second at
/// `STEP_US`.
const ROUNDS: u32 = 10_000;

/// The page: `window.lscDone` is a promise of one line of `key=value`
/// fields, or of `lsc-error: ...`.
const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>slices on the real clock</title>
<script type="module">
window.lscDone = (async () => {
  try {
    const post = MessagePort.prototype.postMessage;
    const listening = Object.getOwnPropertyDescriptor(MessagePort.prototype, "onmessage");
    let start = -1;
    const lengths = [];
    MessagePort.prototype.postMessage = function (message) {
      if (start >= 0) {
        lengths.push(performance.now() - start);
        start = -1;
      }
      return Reflect.apply(post, this, [message]);
    };
    Object.defineProperty(MessagePort.prototype, "onmessage", {
      get: listening.get,
      set(handler) {
        const timed =
          typeof handler === "function"
            ? function (event) {
                start = performance.now();
                try {
                  return Reflect.apply(handler, this, [event]);
                } finally {
                  start = -1;
                }
              }
            : handler;
        return Reflect.apply(listening.set, this, [timed]);
      },
      enumerable: listening.enumerable,
      configurable: true,
    });
    const m = await import("./work.mjs");
    // The cost of one unit of `burn`, once the JIT has warmed up: at least
    // 50 ms of calls.
    for (let i = 0; i < 20; i++) m.work(10000n);
    let units = 0;
    const t0 = performance.now();
    while (performance.now() - t0 < 50) {
      m.work(10000n);
      units += 10000;
    }
    const unitMs = (performance.now() - t0) / units;
    const n = Math.max(1, Math.min(1000000, Math.round(@STEP_US@ / 1000 / unitMs)));
    let ticks = 0;
    let running = true;
    const tick = () => {
      ticks += 1;
      if (running) setTimeout(tick, 0);
    };
    setTimeout(tick, 0);
    const t1 = performance.now();
    const result = await m.spin(@ROUNDS@n, BigInt(n));
    const ms = performance.now() - t1;
    running = false;
    const ticksDuring = ticks;
    const sorted = lengths.slice().sort((a, b) => a - b);
    const at = (q) => (sorted.length === 0 ? -1 : sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))]);
    return [
      "result=" + result,
      "slices=" + sorted.length,
      "median=" + at(0.5).toFixed(2),
      "p10=" + at(0.1).toFixed(2),
      "p90=" + at(0.9).toFixed(2),
      "max=" + at(1).toFixed(2),
      "ticks=" + ticksDuring,
      "call_ms=" + ms.toFixed(0),
      "unit_ns=" + (unitMs * 1e6).toFixed(2),
      "n=" + n,
    ].join(" ");
  } catch (e) {
    return "lsc-error: " + String((e && e.stack) || e);
  }
})();
</script>
"#;

/// The whole run's wall-clock limit: Chrome's start, the page and the call.
/// The call takes about a second; Chrome starts in seconds on a loaded host.
const LIMIT: Duration = Duration::from_secs(120);

/// Builds the library and writes the page into a directory of the test's
/// own.
fn build(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("work.lsc"), LIBRARY).unwrap();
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
    let page = PAGE.replace("@STEP_US@", &STEP_US.to_string()).replace("@ROUNDS@", &ROUNDS.to_string());
    std::fs::write(dir.join("page.html"), page).unwrap();
    dir
}

/// Opens the page in a new tab, waits for its load event, then for
/// `window.lscDone`: the page's line.
fn drive(cdp: &mut Cdp, url: &str) -> Result<String, String> {
    let session = cdp.open(url)?;
    let done = cdp.call(
        Some(&session),
        "Runtime.evaluate",
        r#"{"expression":"window.lscDone","awaitPromise":true,"returnByValue":true}"#,
    )?;
    if done.contains("lsc-error:") {
        return Err(done);
    }
    Ok(field(&done, "value")?.to_string())
}

/// Runs the page in Chrome on the real clock: the page's line, or why
/// there is none (with Chrome's stderr). Once more without the sandbox if
/// a Linux kernel refuses Chrome's, as `chrome::run_page` does.
fn run_real_time(chrome: &Path, directory: &Path) -> Result<String, String> {
    let deadline = Instant::now() + LIMIT;
    let url = format!("file://{}", directory.join("page.html").display());
    let mut last = String::new();
    for sandbox in [true, false] {
        let mut cdp = Cdp::start(chrome, directory, sandbox, deadline);
        let line = drive(&mut cdp, &url);
        let stderr = cdp.stop();
        match line {
            Ok(line) => return Ok(line),
            Err(e) if sandbox && stderr.contains("No usable sandbox") => {
                last = format!("{e}\nstderr:\n{stderr}")
            }
            Err(e) => return Err(format!("{e}\nstderr:\n{stderr}")),
        }
    }
    Err(last)
}

/// The number in the field `key=` of the page's line.
fn number(line: &str, key: &str) -> f64 {
    let prefix = format!("{key}=");
    line.split(' ')
        .find_map(|f| f.strip_prefix(prefix.as_str()))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no number {key} in the page's line: {line}"))
}

#[test]
fn slices_stay_near_5_ms_on_the_real_clock_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the real-time slices test is skipped");
        return;
    };
    let dir = build("browser_real_time");
    let line =
        run_real_time(&chrome, &dir).unwrap_or_else(|e| panic!("the real-time page gave no result: {e}"));
    eprintln!("page: {line}");
    assert_eq!(number(&line, "result"), f64::from(ROUNDS), "the long call's result: {line}");
    let slices = number(&line, "slices");
    let median = number(&line, "median");
    let ticks = number(&line, "ticks");
    assert!(slices >= 20.0, "only {slices} timed slices, too few for a median: {line}");
    assert!(
        (4.0..=25.0).contains(&median),
        "the median slice ran {median} ms on the real clock, not near the 5 ms limit (4 to 25 ms): {line}"
    );
    assert!(ticks >= 10.0, "the page's own timer ran only {ticks} times during the call: {line}");
}
