//! End-to-end headless Chrome CDP tests for `ui.onVisibleMotion` and
//! `ui.visibleMotionRecord`:
//!
//! 1. 390px document outline end-of-document jump (`Enter` on outline
//!    button focuses target heading, closes fold, shrinks docH, moves pageY,
//!    trailing IntersectionObserver reports an earlier heading): no reading
//!    motion is emitted, and the consumer retains its explicit target.
//! 2. Subsequent real reverse wheel scroll (and forward wheel scroll) emits
//!    reading motion (`direction: .backward` / `.forward`, signed `delta_y`,
//!    `scroll_y`), releasing the explicit
//!    target so the scrollspy selects the earlier heading while the target
//!    remains visible.
//! 3. Non-reading inputs — activation (`Enter`), `Tab`, editable keys inside
//!    `<input>` and `[contenteditable]`, plain clicks, plain taps, and
//!    zero-displacement wheel at a scroll boundary — emit no reading motion.
//! 4. Native reading movement originating outside the component — mouse wheel,
//!    touch pan gesture, non-editable scroll keys (`PageUp`, `Space`), and
//!    an idle programmatic scroll standing in for a scrollbar drag — works
//!    passively without calling `preventDefault`.
//! 5. Newer jumps bump `epoch` (resetting `seq` to 1 and superseding stale
//!    records); initial observer reports and layout-only fold changes emit no
//!    reading motion.
//! 6. An element `ui.scrollRoot()` with `ui.onVisibleMotion` tracks its own
//!    scroll container identically.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs);
//! `LSC_SKIP_CHROME=1` skips it.

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/key_value.rs"]
mod key_value;

use cdp::{Cdp, json_string};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>visible motion</title>
<style>
  html, body { margin: 0; padding: 0; font-family: sans-serif; }
  #outside-bar { padding: 6px; background: #f5f5f5; border-bottom: 1px solid #ccc; }
  #outside-editable { min-height: 20px; border: 1px solid #888; padding: 2px; }
  .vm-controls { position: sticky; top: 0; padding: 6px; background: #eee; z-index: 2; }
  .vm-editable { min-height: 24px; border: 1px solid #999; }
  .vm-fold { height: 282px; background: #dde; padding: 8px; box-sizing: border-box; }
  .vm-sec-intro { height: 680px; padding: 8px; box-sizing: border-box; }
  .vm-sec-region { height: 680px; padding: 8px; box-sizing: border-box; }
  .vm-sec-rollout { height: 220px; padding: 8px; box-sizing: border-box; }
  .vm-heading { scroll-margin-top: 64px; margin-top: 0; }
  .vm-scroller { height: 260px; overflow-y: auto; border: 1px solid #333; }
  .vm-sr-sec { height: 280px; }
  .vm-sr-tail { height: 140px; }
</style>
<div id="outside-bar">
  <div id="outside-editable" contenteditable="true" tabindex="0">Outside editable</div>
</div>
<div id="app"></div>
<script>
window.lscConsole = [];
const lscErr = console.error;
console.error = (...a) => {
  window.lscConsole.push(a.join(" "));
  lscErr.apply(console, a);
};
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscFrames = async (n) => {
  for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
};
window.lscReady = (async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    if (document.querySelector("[data-vm-fixture]") !== null) {
      await lscFrames(4);
      return "ready";
    }
    await lscSleep(10);
  }
  return "lsc-error: no fixture after 60s, console: " + window.lscConsole.join(" / ");
})();
window.lscState = async (waitMs = 120) => {
  if (waitMs > 0) await lscSleep(waitMs);
  await lscFrames(3);
  const f = document.querySelector("[data-vm-fixture]");
  const sc = document.querySelector(".vm-scroller");
  const sy = sc ? Math.round(sc.scrollTop) : Math.round(window.scrollY);
  const dh = document.documentElement.scrollHeight;
  return [
    "active=" + f.dataset.active,
    "target=" + f.dataset.target,
    "epoch=" + f.dataset.epoch,
    "fold=" + (f.dataset.fold || ""),
    "motions=" + f.dataset.motions,
    "stale=" + (f.dataset.stale || "0"),
    "last=" + f.dataset.lastMotion,
    "sy=" + sy,
    "dh=" + dh,
    "vis=" + (f.dataset.vis || ""),
    "errors=" + window.lscConsole.length,
    "errtext=" + window.lscConsole.join(" / "),
  ].join("|");
};
window.lscLog = () => {
  const f = document.querySelector("[data-vm-fixture]");
  return f ? f.dataset.log || "" : "";
};
window.lscFocus = (id) => {
  const el = document.getElementById(id);
  if (!el) return "missing:" + id;
  el.focus();
  // A contenteditable gets its caret at its start here, as a user's click
  // would give it, so a key sent to it next always has a caret to move
  // rather than scrolling the page.
  if (el.isContentEditable) {
    const range = document.createRange();
    range.selectNodeContents(el);
    range.collapse(true);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  }
  return "focused:" + id;
};
window.lscBlurToBody = () => {
  if (document.activeElement && document.activeElement !== document.body) {
    document.activeElement.blur();
  }
  document.body.tabIndex = -1;
  document.body.focus();
  return "blurred";
};
window.lscCenter = (id) => {
  const el = document.getElementById(id);
  if (!el) return "missing";
  const r = el.getBoundingClientRect();
  return Math.round(r.left + r.width / 2) + " " + Math.round(r.top + r.height / 2);
};
window.lscScrollerCenter = () => {
  const el = document.querySelector(".vm-scroller");
  if (!el) return "missing";
  const r = el.getBoundingClientRect();
  return Math.round(r.left + r.width / 2) + " " + Math.round(r.top + r.height / 2);
};
window.lscSectionBounds = (id) => {
  const el = document.getElementById(id);
  if (!el) return "missing";
  const r = el.getBoundingClientRect();
  return (r.top + window.scrollY) + " " + (r.bottom + window.scrollY) + " " + window.innerHeight;
};
window.lscWaitEpoch = async (want) => {
  for (let waited = 0; waited < 5000; waited += 25) {
    const f = document.querySelector("[data-vm-fixture]");
    if (f && Number(f.dataset.epoch || "0") >= want) {
      return window.lscState(220);
    }
    await lscSleep(25);
  }
  return window.lscState(0);
};
window.lscNativeScroll = async (dy) => {
  // Wait for any prior touch fling and its final app render to settle so the
  // page is genuinely idle, then perform an idle programmatic window.scrollTo
  // with unchanged geometry (stand-in for a scrollbar drag).
  let lastY = window.scrollY;
  let still = 0;
  for (let waited = 0; waited < 4000 && still < 6; waited += 50) {
    await lscSleep(50);
    const cur = window.scrollY;
    still = cur === lastY ? still + 1 : 0;
    lastY = cur;
  }
  await lscFrames(12);
  const f = document.querySelector("[data-vm-fixture]");
  const m0 = f ? f.dataset.motions : "0";
  window.scrollTo(0, Math.max(0, window.scrollY + dy));
  await lscFrames(6);
  return String(m0);
};
</script>
<script type="module" src="scrollspy.dom.mjs" data-lsc-root="app"></script>
"##;

const LIMIT: Duration = Duration::from_secs(180);

fn build() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("dom_visible_motion-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("scrollspy.dom.lsc"), include_str!("dom_visible_motion/scrollspy.dom.lsc"))
            .unwrap();
        let built = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["build", "--target", "dom", "-o", "scrollspy.dom.mjs", "scrollspy.dom.lsc"])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "scrollspy.dom.lsc did not build:\n{}{}",
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
        std::fs::write(dir.join("page.html"), PAGE).unwrap();
        dir
    })
    .as_path()
}

fn field_val<'a>(state: &'a str, key: &str) -> &'a str {
    key_value::key_value(state.split('|'), key).unwrap_or_else(|| panic!("missing {key:?} in {state:?}"))
}

fn field_i32(state: &str, key: &str) -> i32 {
    let v = field_val(state, key);
    v.parse::<i32>().unwrap_or_else(|e| panic!("non-int {key}={v:?} in {state:?}: {e}"))
}

/// The page's state once scrollY reads the same three times in a row (each
/// read waits 100 ms and three frames), or after 60 reads (about 9 s, longer
/// under load).
fn settled(cdp: &mut Cdp, session: &str) -> Result<String, String> {
    let mut last = i32::MIN;
    let mut still = 0;
    let mut state = String::new();
    for _ in 0..60 {
        state = cdp.evaluate(session, "window.lscState(100)")?;
        let sy = field_i32(&state, "sy");
        still = if sy == last { still + 1 } else { 0 };
        last = sy;
        if still >= 2 {
            break;
        }
    }
    Ok(state)
}

fn key_press(
    cdp: &mut Cdp,
    session: &str,
    key: &str,
    code: &str,
    vk: u32,
    text: Option<&str>,
) -> Result<(), String> {
    let down_type = if text.is_some() { "keyDown" } else { "rawKeyDown" };
    let text_part = text.map(|t| format!(",\"text\":{}", json_string(t))).unwrap_or_default();
    let down = format!(
        "{{\"type\":\"{down_type}\",\"key\":{},\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk}{text_part}}}",
        json_string(key)
    );
    cdp.call(Some(session), "Input.dispatchKeyEvent", &down)?;
    let up = format!(
        "{{\"type\":\"keyUp\",\"key\":{},\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk}}}",
        json_string(key)
    );
    cdp.call(Some(session), "Input.dispatchKeyEvent", &up)?;
    Ok(())
}

fn click_at(cdp: &mut Cdp, session: &str, x: i32, y: i32) -> Result<(), String> {
    for (kind, button, buttons, count) in
        [("mouseMoved", "none", 0, 0), ("mousePressed", "left", 1, 1), ("mouseReleased", "left", 0, 1)]
    {
        let params = format!(
            "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{button}\",\"buttons\":{buttons},\"clickCount\":{count}}}"
        );
        cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
    }
    Ok(())
}

fn click_id(cdp: &mut Cdp, session: &str, id: &str) -> Result<(), String> {
    let coords = cdp.evaluate(session, &format!("window.lscCenter({})", json_string(id)))?;
    let mut parts = coords.split_whitespace();
    let x: i32 =
        parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("bad center for {id}: {coords}"))?;
    let y: i32 =
        parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("bad center for {id}: {coords}"))?;
    click_at(cdp, session, x, y)
}

fn wheel(cdp: &mut Cdp, session: &str, x: i32, y: i32, dy: i32) -> Result<(), String> {
    let params = format!("{{\"type\":\"mouseWheel\",\"x\":{x},\"y\":{y},\"deltaX\":0,\"deltaY\":{dy}}}");
    cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
    Ok(())
}

fn run_with_cdp<F, T>(chrome: &Path, dir: &Path, mode: &str, deadline: Instant, f: F) -> Result<T, String>
where
    F: Fn(&mut Cdp, &str) -> Result<T, String>,
{
    let url = format!("file://{}?mode={mode}", dir.join("page.html").display());
    Cdp::run(chrome, dir, deadline, |cdp| {
        let session = cdp.open(&url)?;
        cdp.call(
            Some(&session),
            "Emulation.setDeviceMetricsOverride",
            "{\"width\":390,\"height\":640,\"deviceScaleFactor\":1,\"mobile\":true}",
        )?;
        cdp.call(
            Some(&session),
            "Emulation.setTouchEmulationEnabled",
            "{\"enabled\":true,\"maxTouchPoints\":1}",
        )?;
        let ready = cdp.evaluate(&session, "window.lscReady")?;
        if ready != "ready" {
            return Err(ready);
        }
        f(cdp, &session)
    })
}

#[test]
fn viewport_reading_motion_preserves_jumps_and_tracks_user_scrolls() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the visible motion test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;

    run_with_cdp(&chrome, dir, "viewport", deadline, |cdp, session| {
        // 0. Initial observer reports emit NO synthetic reading motion.
        let s0 = cdp.evaluate(session, "window.lscState(150)")?;
        assert_eq!(field_val(&s0, "errors"), "0", "initial console errors: {s0}");
        assert_eq!(field_i32(&s0, "motions"), 0, "initial mount must emit no motion: {s0}");
        assert_eq!(field_val(&s0, "active"), "intro", "initial active: {s0}");
        let initial_dh = field_i32(&s0, "dh");

        // 3a. Attempted wheel up at top scroll boundary (scrollY == 0) emits NO motion.
        wheel(cdp, session, 200, 300, -160)?;
        let s_bound = cdp.evaluate(session, "window.lscState(120)")?;
        assert_eq!(field_i32(&s_bound, "sy"), 0, "boundary wheel moved scrollY: {s_bound}");
        assert_eq!(field_i32(&s_bound, "motions"), 0, "boundary wheel emitted motion: {s_bound}");

        // 3b. Plain click, Tab, editable keys (<input> and outside contenteditable;
        // no PageDown, which scrolls the page from both: see below),
        // and plain tap (no pan) emit NO motion.
        click_id(cdp, session, "lsc-app-plain-btn")?;
        key_press(cdp, session, "Tab", "Tab", 9, None)?;
        // The editable keys are the ones an editable takes itself, so none
        // moves the page: in a one-line `<input>`, and in the contenteditable
        // once ArrowDown has put its caret at its end, Chrome scrolls the page
        // a viewport for PageDown. The tap below used to cancel that animated
        // scroll before its first frame, but not under load, where the page
        // ended 440 to 710 px down and by-region showed (traced Dec 10). The
        // runtime counts no motion for such a scroll either way (editable
        // keys never count), which is what these keys are here to show.
        cdp.evaluate(session, "window.lscFocus(\"lsc-app-draft\")")?;
        key_press(cdp, session, "ArrowDown", "ArrowDown", 40, None)?;
        key_press(cdp, session, " ", "Space", 32, Some(" "))?;
        key_press(cdp, session, "End", "End", 35, None)?;
        cdp.evaluate(session, "window.lscFocus(\"outside-editable\")")?;
        key_press(cdp, session, "ArrowDown", "ArrowDown", 40, None)?;
        key_press(cdp, session, " ", "Space", 32, Some(" "))?;
        // Plain tap without drag.
        cdp.call(
            Some(session),
            "Input.dispatchTouchEvent",
            "{\"type\":\"touchStart\",\"touchPoints\":[{\"x\":180,\"y\":240}]}",
        )?;
        cdp.call(Some(session), "Input.dispatchTouchEvent", "{\"type\":\"touchEnd\",\"touchPoints\":[]}")?;
        let s_non = cdp.evaluate(session, "window.lscState(150)")?;
        assert_eq!(field_i32(&s_non, "motions"), 0, "non-reading inputs emitted motion: {s_non}");
        assert!(
            !field_val(&s_non, "vis").contains("by-region"),
            "by-region must be below viewport before Example 1 jump: {s_non}"
        );

        // 3c. PageDown in the one-line `<input>` scrolls the page itself, a
        // viewport down: a real scroll that an editable key makes, so it counts
        // no motion. PageUp there brings the page back to the top the same way
        // (an idle programmatic scrollTo would count, as 4e shows), for Example
        // 1 below. Each waits until scrollY holds still.
        cdp.evaluate(session, "window.lscFocus(\"lsc-app-draft\")")?;
        key_press(cdp, session, "PageDown", "PageDown", 34, None)?;
        let s_down = settled(cdp, session)?;
        assert!(field_i32(&s_down, "sy") > 0, "PageDown in an editable did not scroll the page: {s_down}");
        assert_eq!(field_i32(&s_down, "motions"), 0, "PageDown in an editable emitted motion: {s_down}");
        key_press(cdp, session, "PageUp", "PageUp", 33, None)?;
        let s_up = settled(cdp, session)?;
        assert_eq!(field_i32(&s_up, "sy"), 0, "PageUp in an editable did not bring the page back: {s_up}");
        assert_eq!(field_i32(&s_up, "motions"), 0, "PageUp in an editable emitted motion: {s_up}");
        assert!(
            !field_val(&s_up, "vis").contains("by-region"),
            "by-region must be below viewport again before Example 1 jump: {s_up}"
        );

        // 1. Admission Example 1: 390px end-of-document jump + fold close via Enter.
        // Focusing Rollout button and pressing Enter closes the 282px fold, shrinks
        // docH, focuses #rollout and jumps viewport down; trailing IntersectionObserver
        // reports both earlier `by-region` and `rollout`, yet motion_count stays 0 and
        // explicit target `rollout` is preserved!
        assert_eq!(
            cdp.evaluate(session, "window.lscFocus(\"lsc-app-btn-rollout\")")?,
            "focused:lsc-app-btn-rollout"
        );
        key_press(cdp, session, "Enter", "Enter", 13, Some("\r"))?;
        let s_jump = cdp.evaluate(session, "window.lscState(220)")?;
        let jump_dh = field_i32(&s_jump, "dh");
        let jump_sy = field_i32(&s_jump, "sy");
        assert_eq!(field_val(&s_jump, "fold"), "closed", "fold did not close: {s_jump}");
        assert!(jump_dh < initial_dh - 200, "docH did not shrink on fold close: {initial_dh} -> {jump_dh}");
        assert!(jump_sy > 150, "jump did not scroll viewport down: {s_jump}");
        assert_eq!(field_i32(&s_jump, "epoch"), 1, "epoch did not advance: {s_jump}");
        assert_eq!(field_i32(&s_jump, "motions"), 0, "jump + fold close misclassified as reading motion: {s_jump}");
        assert_eq!(field_val(&s_jump, "target"), "rollout", "explicit target lost after jump: {s_jump}");
        assert_eq!(field_val(&s_jump, "active"), "rollout", "active heading drifted after jump: {s_jump}");
        let log_jump = cdp.evaluate(session, "window.lscLog()")?;
        let after_jump = log_jump
            .split_once("J:1:rollout")
            .map(|(_, rest)| rest)
            .unwrap_or_else(|| panic!("expected J:1:rollout in log: {log_jump}"));
        assert!(
            after_jump.contains("V:by-region"),
            "Example 1 trigger missing: expected trailing V:by-region after J:1:rollout in {log_jump}"
        );

        // 5a. Layout-only fold toggle (open then close) emits NO reading motion.
        click_id(cdp, session, "lsc-app-toggle-fold")?;
        let s_f1 = cdp.evaluate(session, "window.lscState(140)")?;
        assert_eq!(field_i32(&s_f1, "motions"), 0, "opening fold emitted motion: {s_f1}");
        click_id(cdp, session, "lsc-app-toggle-fold")?;
        let s_f2 = cdp.evaluate(session, "window.lscState(140)")?;
        assert_eq!(field_i32(&s_f2, "motions"), 0, "closing fold emitted motion: {s_f2}");
        assert_eq!(field_val(&s_f2, "active"), "rollout", "layout toggle lost active: {s_f2}");

        // 2 & 4a. Real reverse wheel scroll from outside the component (passive):
        // releases explicit target, emits backward motion under epoch 1 seq 1, and
        // selects earlier heading `by-region` while `rollout` remains visible.
        let sy_before_rev = field_i32(&s_f2, "sy");
        wheel(cdp, session, 200, 320, -120)?;
        let s_rev = cdp.evaluate(session, "window.lscState(180)")?;
        let sy_after_rev = field_i32(&s_rev, "sy");
        assert!(
            sy_after_rev < sy_before_rev,
            "reverse wheel did not scroll viewport natively (preventDefault called?): {sy_before_rev} -> {sy_after_rev}"
        );
        let m_rev = field_i32(&s_rev, "motions");
        assert!(m_rev >= 1, "reverse wheel emitted no motion: {s_rev}");
        assert!(
            field_val(&s_rev, "last").starts_with("1 "),
            "reverse wheel had wrong epoch: {s_rev}"
        );
        assert!(
            field_val(&s_rev, "last").contains(" b "),
            "reverse wheel did not report backward direction: {s_rev}"
        );
        assert_eq!(field_val(&s_rev, "target"), "", "explicit target not released on reverse scroll: {s_rev}");
        assert_eq!(field_val(&s_rev, "active"), "by-region", "reverse scroll did not select earlier heading: {s_rev}");
        // M:1:1:b is in the event log.
        let log_rev = cdp.evaluate(session, "window.lscLog()")?;
        assert!(log_rev.contains("M:1:1:b:"), "expected M:1:1:b: in event log: {log_rev}");

        // 2 & 4b. Ordinary forward reading wheel scroll emits forward motion.
        wheel(cdp, session, 200, 320, 140)?;
        let s_fwd = cdp.evaluate(session, "window.lscState(160)")?;
        let m_fwd = field_i32(&s_fwd, "motions");
        assert!(m_fwd > m_rev, "forward wheel emitted no motion: {s_fwd}");
        assert!(
            field_val(&s_fwd, "last").contains(" f "),
            "forward wheel did not report forward direction: {s_fwd}"
        );

        // 4c. Non-editable scroll keys (PageUp, Space) work passively and emit motion.
        // Same-frame ordering guarantee: take a log mark before PageUp while `intro`
        // is strictly above the viewport; scrolling up brings `intro` back into view,
        // and the *last* `M:1:` entry before the first `V:intro` in the post-mark
        // suffix must already report a `scroll_y` where `#sec-intro` intersects the
        // viewport (proving the motion event for the exact scroll that revealed
        // `intro` arrived before `V:intro`, not just an earlier smooth-scroll frame).
        assert!(
            !field_val(&s_fwd, "vis").contains("intro"),
            "expected intro out of view before PageUp ordering check: {s_fwd}"
        );
        let bounds_raw = cdp.evaluate(session, "window.lscSectionBounds(\"lsc-app-sec-intro\")")?;
        let mut bparts = bounds_raw.split_whitespace();
        let intro_top: f64 = bparts
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("bad intro_top in {bounds_raw:?}"));
        let intro_bottom: f64 = bparts
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("bad intro_bottom in {bounds_raw:?}"));
        let viewport_h: f64 = bparts
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("bad viewport_h in {bounds_raw:?}"));
        let sy_before_key = field_i32(&s_fwd, "sy");
        assert!(
            f64::from(sy_before_key) > intro_bottom + 50.0,
            "expected viewport strictly below sec-intro before PageUp: sy={sy_before_key} intro=[{intro_top},{intro_bottom}]"
        );
        cdp.evaluate(session, "window.lscBlurToBody()")?;
        let log_before_pup = cdp.evaluate(session, "window.lscLog()")?;
        key_press(cdp, session, "PageUp", "PageUp", 33, None)?;
        let s_pup = cdp.evaluate(session, "window.lscState(180)")?;
        let m_pup = field_i32(&s_pup, "motions");
        assert!(
            field_i32(&s_pup, "sy") < sy_before_key,
            "PageUp did not scroll viewport natively: {s_pup}"
        );
        assert!(m_pup > m_fwd, "PageUp emitted no motion: {s_pup}");
        assert!(field_val(&s_pup, "last").contains(" b "), "PageUp not backward: {s_pup}");
        let log_after_pup = cdp.evaluate(session, "window.lscLog()")?;
        let pup_suffix = log_after_pup.strip_prefix(&log_before_pup).unwrap_or_else(|| {
            panic!("log did not retain pre-PageUp prefix: before={log_before_pup} after={log_after_pup}")
        });
        let pup_entries: Vec<&str> = pup_suffix.split(';').filter(|e| !e.is_empty()).collect();
        let v_intro_idx = pup_entries
            .iter()
            .position(|&e| e == "V:intro")
            .unwrap_or_else(|| panic!("expected V:intro after PageUp mark in suffix: {pup_suffix}"));
        let last_m_before_v = pup_entries[..v_intro_idx]
            .iter()
            .rev()
            .find(|&&e| e.starts_with("M:1:"))
            .copied()
            .unwrap_or_else(|| {
                panic!("expected M:1: before first V:intro in PageUp suffix: {pup_suffix}")
            });
        let m_sy: f64 = last_m_before_v
            .split(':')
            .nth(4)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("expected scroll_y in {last_m_before_v:?} (suffix: {pup_suffix})"));
        assert!(
            m_sy <= intro_bottom + 0.5 && m_sy + viewport_h >= intro_top - 0.5,
            "last M:1: before V:intro ({last_m_before_v}) had scroll_y={m_sy} where sec-intro [{intro_top}, {intro_bottom}] was not yet in viewport (vh={viewport_h}); suffix={pup_suffix}"
        );

        let sy_before_sp = field_i32(&s_pup, "sy");
        key_press(cdp, session, " ", "Space", 32, Some(" "))?;
        let s_sp = cdp.evaluate(session, "window.lscState(180)")?;
        let m_sp = field_i32(&s_sp, "motions");
        assert!(
            field_i32(&s_sp, "sy") > sy_before_sp,
            "Space did not scroll viewport natively: {s_sp}"
        );
        assert!(m_sp > m_pup, "Space emitted no motion: {s_sp}");
        assert!(field_val(&s_sp, "last").contains(" f "), "Space not forward: {s_sp}");

        // 4d. Real touch pan gesture (finger drags down y=220..420 -> viewport scrolls up).
        let sy_before_touch = field_i32(&s_sp, "sy");
        let base_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        cdp.call(
            Some(session),
            "Input.dispatchTouchEvent",
            &format!(
                "{{\"type\":\"touchStart\",\"touchPoints\":[{{\"x\":195,\"y\":220,\"id\":0}}],\"timestamp\":{base_ts}}}"
            ),
        )?;
        for step in 1..=10u32 {
            let y = 220 + (step as i32) * 20;
            let ts = base_ts + f64::from(step) * 0.016;
            cdp.call(
                Some(session),
                "Input.dispatchTouchEvent",
                &format!(
                    "{{\"type\":\"touchMove\",\"touchPoints\":[{{\"x\":195,\"y\":{y},\"id\":0}}],\"timestamp\":{ts}}}"
                ),
            )?;
            std::thread::sleep(Duration::from_millis(16));
        }
        let end_ts = base_ts + 0.176;
        cdp.call(
            Some(session),
            "Input.dispatchTouchEvent",
            &format!("{{\"type\":\"touchEnd\",\"touchPoints\":[],\"timestamp\":{end_ts}}}"),
        )?;
        let s_touch = cdp.evaluate(session, "window.lscState(220)")?;
        let m_touch = field_i32(&s_touch, "motions");
        assert!(
            field_i32(&s_touch, "sy") < sy_before_touch,
            "touch pan did not scroll viewport: {s_touch}"
        );
        assert!(m_touch > m_sp, "touch pan emitted no motion: {s_touch}");

        // 4e. Idle programmatic window.scrollTo with unchanged geometry (stand-in for a scrollbar drag).
        let m_before_bar: i32 = cdp
            .evaluate(session, "window.lscNativeScroll(120)")?
            .parse()
            .expect("lscNativeScroll should return motion count before scroll");
        let s_bar = cdp.evaluate(session, "window.lscState(160)")?;
        let m_bar = field_i32(&s_bar, "motions");
        assert!(
            m_bar > m_before_bar && m_bar > m_touch,
            "idle programmatic scroll (scrollbar stand-in) emitted no motion (before={m_before_bar}): {s_bar}"
        );
        assert!(
            field_val(&s_bar, "last").contains(" f "),
            "idle programmatic scroll (scrollbar stand-in) not forward: {s_bar}"
        );

        // 5b. Newer jump bumps epoch to 2, suppresses the jump, and resets seq to 1.
        click_id(cdp, session, "lsc-app-toggle-fold")?;
        let _ = cdp.evaluate(session, "window.lscState(100)")?;
        assert_eq!(
            cdp.evaluate(session, "window.lscFocus(\"lsc-app-btn-rollout\")")?,
            "focused:lsc-app-btn-rollout"
        );
        key_press(cdp, session, "Enter", "Enter", 13, Some("\r"))?;
        let s_j2 = cdp.evaluate(session, "window.lscState(200)")?;
        assert_eq!(field_i32(&s_j2, "epoch"), 2, "second jump epoch: {s_j2}");
        assert_eq!(field_i32(&s_j2, "motions"), m_bar, "second jump emitted spurious motion: {s_j2}");
        assert_eq!(field_val(&s_j2, "target"), "rollout", "second jump target: {s_j2}");
        wheel(cdp, session, 200, 320, -100)?;
        let s_j2_rev = cdp.evaluate(session, "window.lscState(180)")?;
        assert!(
            field_val(&s_j2_rev, "last").starts_with("2 1 b "),
            "motion after epoch 2 jump did not reset seq to 1: {s_j2_rev}"
        );
        assert_eq!(field_val(&s_j2_rev, "errors"), "0", "console errors at end: {s_j2_rev}");
        Ok(())
    })
    .unwrap_or_else(|e| panic!("viewport visible motion failed: {e}"));
}

#[test]
fn element_scroll_root_reports_reading_motion_and_ignores_jumps() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the scrollroot visible motion test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;

    run_with_cdp(&chrome, dir, "scrollroot", deadline, |cdp, session| {
        let s0 = cdp.evaluate(session, "window.lscState(150)")?;
        assert_eq!(field_val(&s0, "errors"), "0", "initial errors: {s0}");
        assert_eq!(field_i32(&s0, "motions"), 0, "initial motions: {s0}");

        // Programmatic jump inside element scrollRoot emits no reading motion.
        click_id(cdp, session, "lsc-app-btn-rollout")?;
        let s_jump = cdp.evaluate(session, "window.lscState(220)")?;
        assert!(field_i32(&s_jump, "sy") > 100, "scrollroot did not scroll on jump: {s_jump}");
        assert_eq!(field_i32(&s_jump, "motions"), 0, "scrollroot jump emitted motion: {s_jump}");
        assert_eq!(field_val(&s_jump, "target"), "rollout", "scrollroot lost target: {s_jump}");

        // Real wheel inside the scrollRoot container emits backward motion and releases target.
        let coords = cdp.evaluate(session, "window.lscCenter(\"lsc-app-scroller\")")?;
        let mut parts = coords.split_whitespace();
        let x: i32 = parts.next().unwrap().parse().unwrap();
        let y: i32 = parts.next().unwrap().parse().unwrap();
        wheel(cdp, session, x, y, -120)?;
        let s_rev = cdp.evaluate(session, "window.lscState(180)")?;
        assert!(field_i32(&s_rev, "motions") >= 1, "scrollroot wheel emitted no motion: {s_rev}");
        assert!(
            field_val(&s_rev, "last").starts_with("1 1 b "),
            "scrollroot motion record mismatch: {s_rev}"
        );
        assert_eq!(field_val(&s_rev, "target"), "", "scrollroot did not release target: {s_rev}");
        assert_eq!(field_val(&s_rev, "errors"), "0", "scrollroot errors: {s_rev}");
        Ok(())
    })
    .unwrap_or_else(|e| panic!("scrollroot visible motion failed: {e}"));
}

#[test]
fn named_scroll_roots_and_non_ancestor_refusal() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the named-root visible motion test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;

    for mode in ["scoped-root-id", "placed-root", "self-root-id"] {
        run_with_cdp(&chrome, dir, mode, deadline, |cdp, session| {
            let s0 = cdp.evaluate(session, "window.lscState(140)")?;
            assert_eq!(field_val(&s0, "errors"), "0", "{mode} initial errors: {s0}");
            assert_eq!(field_i32(&s0, "motions"), 0, "{mode} initial motions: {s0}");

            let coords = cdp.evaluate(session, "window.lscScrollerCenter()")?;
            let mut parts = coords.split_whitespace();
            let x: i32 = parts.next().unwrap().parse().unwrap();
            let y: i32 = parts.next().unwrap().parse().unwrap();
            wheel(cdp, session, x, y, 120)?;
            let s1 = cdp.evaluate(session, "window.lscState(180)")?;
            assert!(field_i32(&s1, "sy") > 0, "{mode} scroller did not scroll on wheel: {s1}");
            assert!(field_i32(&s1, "motions") >= 1, "{mode} wheel emitted no motion: {s1}");
            assert!(field_val(&s1, "last").starts_with("0 1 f "), "{mode} motion record mismatch: {s1}");
            assert_eq!(field_val(&s1, "errors"), "0", "{mode} console errors: {s1}");
            Ok(())
        })
        .unwrap_or_else(|e| panic!("named root mode {mode} failed: {e}"));
    }

    run_with_cdp(&chrome, dir, "bad-root", deadline, |cdp, session| {
        let s0 = cdp.evaluate(session, "window.lscState(140)")?;
        assert!(
            field_val(&s0, "errtext")
                .contains("ui.onVisibleMotion: root other-scroller is no ancestor, nothing is observed"),
            "bad-root missing refusal console line: {s0}"
        );
        let coords = cdp.evaluate(session, "window.lscScrollerCenter()")?;
        let mut parts = coords.split_whitespace();
        let x: i32 = parts.next().unwrap().parse().unwrap();
        let y: i32 = parts.next().unwrap().parse().unwrap();
        wheel(cdp, session, x, y, 120)?;
        let s1 = cdp.evaluate(session, "window.lscState(160)")?;
        assert!(field_i32(&s1, "sy") > 0, "bad-root scroller did not scroll: {s1}");
        assert_eq!(field_val(&s1, "motions"), "0", "bad-root must not emit motion: {s1}");
        Ok(())
    })
    .unwrap_or_else(|e| panic!("bad-root visible motion test failed: {e}"));
}

#[test]
fn epoch_bump_alone_suppresses_page_scroll_without_input_or_focus() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the epoch-only visible motion test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;

    // Timer-driven jump bumps `epoch` from 0 -> 1 and applies `ui.scrollTo` with
    // NO click, NO key, NO `page.focus`, and NO geometry change. Suppression
    // depends solely on the epoch change in `$vmListen`.
    run_with_cdp(&chrome, dir, "epoch-only-jump", deadline, |cdp, session| {
        let s_jump = cdp.evaluate(session, "window.lscWaitEpoch(1)")?;
        assert_eq!(field_val(&s_jump, "errors"), "0", "epoch-only jump errors: {s_jump}");
        assert_eq!(field_i32(&s_jump, "epoch"), 1, "epoch-only jump did not advance epoch: {s_jump}");
        assert!(field_i32(&s_jump, "sy") > 100, "epoch-only jump did not scroll container: {s_jump}");
        assert_eq!(
            field_i32(&s_jump, "motions"),
            0,
            "epoch bump alone failed to suppress page-made scroll: {s_jump}"
        );
        assert_eq!(field_val(&s_jump, "target"), "rollout", "epoch-only jump lost explicit target: {s_jump}");
        assert_eq!(field_val(&s_jump, "active"), "rollout", "epoch-only jump drifted active: {s_jump}");

        // Subsequent real wheel scroll inside `#scroller` emits `epoch=1, seq=1, dir=b`.
        let coords = cdp.evaluate(session, "window.lscCenter(\"lsc-app-scroller\")")?;
        let mut parts = coords.split_whitespace();
        let x: i32 = parts.next().unwrap().parse().unwrap();
        let y: i32 = parts.next().unwrap().parse().unwrap();
        wheel(cdp, session, x, y, -120)?;
        let s_rev = cdp.evaluate(session, "window.lscState(180)")?;
        assert!(field_i32(&s_rev, "motions") >= 1, "wheel after epoch-only jump emitted no motion: {s_rev}");
        assert!(
            field_val(&s_rev, "last").starts_with("1 1 b "),
            "wheel after epoch-only jump did not emit epoch 1 seq 1 backward: {s_rev}"
        );
        assert_eq!(field_val(&s_rev, "target"), "", "wheel did not release target: {s_rev}");
        assert_eq!(field_val(&s_rev, "errors"), "0", "console errors after wheel: {s_rev}");
        Ok(())
    })
    .unwrap_or_else(|e| panic!("epoch-only jump visible motion test failed: {e}"));
}
