//! The 500-row update in headless Chrome, with the DOM work in it.
//! lib/ui/tests/partsbench times the diff of 500 component rows on node;
//! here tests/dom_rows/rows.dom.lsc runs the same sidebar in lsc/page's loop, in Chrome on its real clock, driven
//! over the DevTools protocol (tests/support/cdp.rs).
//!
//! The page's own script, which runs before the module, waits for the 500
//! rows, then clicks, `ROUNDS` times after `WARM` rounds to warm up:
//!
//! 1. row 250's button, the row's own update (`page.next` routes it and
//!    applies the list that draws that row again), and
//! 2. the app's rename button, one row's props changed (the app's view of
//!    500 rows, `page.render`'s diff and its list).
//!
//! Each round is timed from the click to the end of the first task that
//! changed the root (a `MutationObserver` fires once the list has
//! applied), plus a forced layout: the loop's scheduling, the update, the
//! diff, the membrane's patches and style and layout, but not paint. A
//! list applies in one task today; one applied across several would be
//! timed to its first. It runs once on the host's CPU and once under
//! `Emulation.setCPUThrottlingRate` 4, about a mid-range phone, and
//! prints the median, 90th percentile and slowest of each, against a
//! 16 ms frame.
//!
//! Bounds, for loaded hosts: each median on the host's CPU is under
//! 100 ms, so only a regression of about ten times fails; the figures are
//! printed for the record. After the rounds row
//! 250 is not selected (an even number of flips) and its title names the
//! last round, and the console holds no error.
//!
//! A missing Chrome is fetched, or fails the test
//! (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::Cdp;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Rounds to warm up, then rounds timed, for each kind of update.
const WARM: u32 = 20;
const ROUNDS: u32 = 100;

/// The page. `window.lscReady` is a promise of the rows' mount; each
/// `window.lscTime()` runs the rounds, and gives a promise of one line of
/// `key=value` fields, or of `lsc-error: ...`.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>500 rows</title>
<style>.row { display: flex; gap: 4px; width: 100% } .selected { font-weight: bold } .badge { color: gray }</style>
<div id="app"></div>
<script>
window.lscConsole = [];
const lscError = console.error;
console.error = (...a) => {
  window.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscRows = () => document.querySelectorAll("#app li");
window.lscReady = (async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    if (lscRows().length === 500) return "mount_ms=" + performance.now().toFixed(1);
    await lscSleep(10);
  }
  const said = window.lscConsole.join(" / ").replaceAll('"', "'").replaceAll("\\", "/");
  return "lsc-error: " + lscRows().length + " rows after 60 s, console: " + said;
})();
// The time from `act()` to the end of the first task that changes the
// root, plus a forced layout.
const lscTimed = (act) =>
  new Promise((resolve) => {
    const root = document.getElementById("app");
    let t0 = 0;
    const seen = new MutationObserver(() => {
      seen.disconnect();
      void root.offsetHeight;
      resolve(performance.now() - t0);
    });
    seen.observe(root, { subtree: true, childList: true, characterData: true, attributes: true });
    t0 = performance.now();
    act();
  });
const lscStats = (name, xs) => {
  const sorted = xs.slice().sort((a, b) => a - b);
  const at = (q) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
  return [name + "_median=" + at(0.5).toFixed(2), name + "_p90=" + at(0.9).toFixed(2), name + "_max=" + at(1).toFixed(2)].join(" ");
};
window.lscTime = async () => {
  try {
    const row = lscRows()[250].querySelector("button");
    const rename = document.querySelector("#app > div > button");
    const own = [];
    const props = [];
    for (let i = 0; i < @WARM@ + @ROUNDS@; i++) {
      const a = await lscTimed(() => lscRows()[250].querySelector("button").click());
      const b = await lscTimed(() => rename.click());
      if (i >= @WARM@) {
        own.push(a);
        props.push(b);
      }
      // Let the loop settle between rounds.
      await lscSleep(5);
    }
    const now = lscRows()[250].querySelector("button");
    const title = now.querySelector(".title").textContent;
    return [
      lscStats("own", own),
      lscStats("props", props),
      "selected=" + now.classList.contains("selected"),
      "round=" + title.replace("Chat 250, round ", ""),
      "same_row=" + (now === row),
      "errors=" + window.lscConsole.length,
    ].join(" ");
  } catch (e) {
    return "lsc-error: " + String((e && e.stack) || e).replaceAll('"', "'").replaceAll("\\", "/");
  }
};
</script>
<script type="module" src="rows.dom.mjs" data-lsc-root="app"></script>
"##;

/// The whole run's wall-clock limit: Chrome's start, the build's page and
/// both runs of the rounds, which take seconds, and many more under the
/// throttle on a loaded host.
const LIMIT: Duration = Duration::from_secs(300);

/// Builds the page into a directory of the test's own.
fn build(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rows.dom.lsc"), include_str!("dom_rows/rows.dom.lsc")).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "dom", "-o", "rows.dom.mjs", "rows.dom.lsc"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the rows page did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let page = PAGE.replace("@WARM@", &WARM.to_string()).replace("@ROUNDS@", &ROUNDS.to_string());
    std::fs::write(dir.join("page.html"), page).unwrap();
    dir
}

/// What one run in Chrome gives: the mount's line, then the rounds' on the
/// host's CPU and under the throttle.
struct Lines {
    mount: String,
    host: String,
    throttled: String,
}

fn checked(line: String) -> Result<String, String> {
    if line.starts_with("lsc-error:") { Err(line) } else { Ok(line) }
}

/// Opens the page, waits for its rows, then runs the rounds twice.
fn drive(cdp: &mut Cdp, url: &str) -> Result<Lines, String> {
    let session = cdp.open(url)?;
    let mount = checked(cdp.evaluate(&session, "window.lscReady")?)?;
    let host = checked(cdp.evaluate(&session, "window.lscTime()")?)?;
    cdp.call(Some(&session), "Emulation.setCPUThrottlingRate", r#"{"rate":4}"#)?;
    let throttled = checked(cdp.evaluate(&session, "window.lscTime()")?)?;
    Ok(Lines { mount, host, throttled })
}

/// Runs the page in Chrome: its lines, or why there are none (with
/// Chrome's stderr). Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/browser_real_time.rs does.
fn run(chrome: &Path, directory: &Path) -> Result<Lines, String> {
    let deadline = Instant::now() + LIMIT;
    let url = format!("file://{}", directory.join("page.html").display());
    let mut last = String::new();
    for sandbox in [true, false] {
        let mut cdp = Cdp::start(chrome, directory, sandbox, deadline);
        let lines = drive(&mut cdp, &url);
        let stderr = cdp.stop();
        match lines {
            Ok(lines) => return Ok(lines),
            Err(e) if sandbox && stderr.contains("No usable sandbox") => {
                last = format!("{e}\nstderr:\n{stderr}")
            }
            Err(e) => return Err(format!("{e}\nstderr:\n{stderr}")),
        }
    }
    Err(last)
}

/// The value of the field `key=` of a line.
fn value<'a>(line: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    line.split(' ')
        .find_map(|f| f.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no {key} in the page's line: {line}"))
}

fn number(line: &str, key: &str) -> f64 {
    value(line, key).parse().unwrap_or_else(|_| panic!("{key} is no number in the page's line: {line}"))
}

#[test]
fn five_hundred_component_rows_update_in_chrome_with_the_dom_work() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the 500-row Chrome timing is skipped");
        return;
    };
    let dir = build("dom_rows");
    let lines = run(&chrome, &dir).unwrap_or_else(|e| panic!("the rows page gave no result: {e}"));
    eprintln!("mount: {}", lines.mount);
    eprintln!("host CPU: {}", lines.host);
    eprintln!("4x throttled: {}", lines.throttled);
    let rounds = 2 * (WARM + ROUNDS);
    for (name, line) in [("host CPU", &lines.host), ("4x throttled", &lines.throttled)] {
        assert_eq!(value(line, "errors"), "0", "{name}: the console holds errors: {line}");
        assert_eq!(value(line, "same_row"), "true", "{name}: row 250's button was drawn again whole: {line}");
        assert_eq!(
            value(line, "selected"),
            "false",
            "{name}: an even number of flips left row 250 selected: {line}"
        );
    }
    assert_eq!(
        value(&lines.throttled, "round"),
        rounds.to_string(),
        "the last round's title: {}",
        lines.throttled
    );
    for key in ["own_median", "props_median"] {
        let ms = number(&lines.host, key);
        assert!(
            ms < 100.0,
            "{key} took {ms} ms on the host's CPU, a regression of about ten times: {}",
            lines.host
        );
    }
}
