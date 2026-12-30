//! A trusted paste into a text area in lsc/page's loop, in headless Chrome,
//! driven over the DevTools protocol (tests/support/cdp.rs):
//! tests/dom_paste/paste.dom.lsc in each of its modes, the field in the
//! app's own view, in a component whose value the app controls through its
//! props, with and without `ui.onPasteOnly`, in one that keeps it
//! itself, and in a controlled one that sends the app a second event
//! (`typing`) before its change.
//!
//! Each mode starts at "Draft" with "raf" selected (1 to 4), puts "native"
//! on the clipboard and sends Ctrl+V's paste command, as a user's paste
//! does. The browser inserts it: "Dnativet", the caret after the pasted
//! text (7), and the app's model gets the text. A field the membrane never
//! wrote keeps the browser's undo: Ctrl+Z's undo command gives "Draft" back.
//!
//! A component's own edit goes out to the app as an event before the app
//! renders; the instance's own redraw sends its view's value again, still
//! the app's old one. The membrane must not write that old value over the
//! user's paste: a write moves the caret and drops the browser's undo.
//!
//! An app that refuses the component's edit still writes its value back,
//! and so does one whose component's list the membrane refused, at its next
//! render.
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

use cdp::{Cdp, json_string};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// The page: its field's state, as one line, from `window.lscField()`.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>paste</title>
<div id="app"></div>
<script>
window.lscConsole = [];
const lscError = console.error;
console.error = (...a) => {
  window.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscArea = () => document.querySelector("#app textarea");
window.lscReady = (async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    if (lscArea() !== null) return "ready";
    await lscSleep(10);
  }
  return "lsc-error: no field after 60 s, console: " + window.lscConsole.join(" / ");
})();
// Focus on the field, "raf" selected.
window.lscFirst = null;
window.lscSelect = () => {
  const a = lscArea();
  window.lscFirst = a;
  a.focus();
  a.setSelectionRange(1, 4);
  return a.value + " " + a.selectionStart + " " + a.selectionEnd;
};
// The field: its value, its selection, the app's count of changes, and
// whether it is the same element.
const lscLine = () => {
  const a = lscArea();
  const fixture = document.querySelector("[data-paste-fixture]");
  return [
    "value=" + a.value,
    "start=" + a.selectionStart,
    "end=" + a.selectionEnd,
    "changes=" + fixture.dataset.changes,
    "same=" + (a === window.lscFirst),
    "errors=" + window.lscConsole.length,
  ].join(" ");
};
// The field once the loop has settled: the same line for 300 ms on end,
// read every 50 ms, for up to 10 s.
window.lscField = async () => {
  let last = lscLine();
  let still = 0;
  for (let waited = 0; waited < 10000 && still < 6; waited += 50) {
    await lscSleep(50);
    const now = lscLine();
    still = now === last ? still + 1 : 0;
    last = now;
  }
  return last;
};
// A root shown inline has nothing to clip the view to, so the membrane
// refuses every list until it is a block again (as tests/dom_app's
// components page does).
window.lscRefuse = () => {
  document.getElementById("app").style.setProperty("display", "inline", "important");
  return "inline";
};
// The root a block again, and Again pressed: the app draws its view.
window.lscAgain = () => {
  document.getElementById("app").style.removeProperty("display");
  document.querySelector("#app button").click();
  return "again";
};
</script>
<script type="module" src="paste.dom.mjs" data-lsc-root="app"></script>
"##;

/// The whole run's wall-clock limit: seven short pages, each in a Chrome of its own.
const LIMIT: Duration = Duration::from_secs(240);

/// Builds the page into a directory of the test's own.
fn build() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dom_paste-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("paste.dom.lsc"), include_str!("dom_paste/paste.dom.lsc")).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "dom", "-o", "paste.dom.mjs", "paste.dom.lsc"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the paste page did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::write(dir.join("page.html"), PAGE).unwrap();
    dir
}

/// Ctrl+V or Ctrl+Z with its editing command, as a user's.
fn chord(cdp: &mut Cdp, session: &str, key: &str, code: &str, vk: u32, command: &str) -> Result<(), String> {
    for kind in ["rawKeyDown", "keyUp"] {
        let params = format!(
            "{{\"type\":\"{kind}\",\"key\":\"{key}\",\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk},\"modifiers\":2,\"commands\":[\"{command}\"]}}"
        );
        cdp.call(Some(session), "Input.dispatchKeyEvent", &params)?;
    }
    Ok(())
}

/// One mode's field after the paste, and after the undo.
struct Seen {
    pasted: String,
    undone: String,
}

fn drive(cdp: &mut Cdp, url: &str, refused: bool) -> Result<Seen, String> {
    let session = cdp.open(url)?;
    let ready = cdp.evaluate(&session, "window.lscReady")?;
    if ready != "ready" {
        return Err(ready);
    }
    let selected = cdp.evaluate(&session, "window.lscSelect()")?;
    if selected != "Draft 1 4" {
        return Err(format!("the field did not start at Draft with raf selected: {selected}"));
    }
    cdp.call(
        None,
        "Browser.grantPermissions",
        "{\"permissions\":[\"clipboardReadWrite\",\"clipboardSanitizedWrite\"]}",
    )?;
    let write = format!(
        "{{\"expression\":{},\"awaitPromise\":true,\"userGesture\":true}}",
        json_string("navigator.clipboard.writeText(\"native\")")
    );
    cdp.call(Some(&session), "Runtime.evaluate", &write)?;
    if refused {
        cdp.evaluate(&session, "window.lscRefuse()")?;
    }
    chord(cdp, &session, "v", "KeyV", 86, "paste")?;
    let mut pasted = cdp.evaluate(&session, "window.lscField()")?;
    if refused {
        cdp.evaluate(&session, "window.lscAgain()")?;
        pasted = cdp.evaluate(&session, "window.lscField()")?;
    }
    chord(cdp, &session, "z", "KeyZ", 90, "undo")?;
    let undone = cdp.evaluate(&session, "window.lscField()")?;
    Ok(Seen { pasted, undone })
}

/// Runs one mode in Chrome. Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/browser_real_time.rs does.
fn run(chrome: &Path, directory: &Path, mode: &str, deadline: Instant) -> Result<Seen, String> {
    let url = format!("file://{}?mode={mode}", directory.join("page.html").display());
    Cdp::run(chrome, directory, deadline, |cdp| drive(cdp, &url, mode == "refused-list"))
}

#[test]
fn a_trusted_paste_keeps_its_caret_and_undo_in_every_mode() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the paste test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;
    let mut wrong: Vec<String> = Vec::new();
    for mode in ["plain", "controlled", "no-membrane", "uncontrolled", "two-outs"] {
        let seen = run(&chrome, &dir, mode, deadline).unwrap_or_else(|e| panic!("{mode}: {e}"));
        println!("{mode}: pasted {}; undone {}", seen.pasted, seen.undone);
        // The app's model has the paste: one change, in each mode.
        let want = "value=Dnativet start=7 end=7 changes=1 same=true errors=0";
        if seen.pasted != want {
            wrong.push(format!("{mode}: after the paste, got {:?}, want {want:?}", seen.pasted));
        }
        if !seen.undone.starts_with("value=Draft ") || !seen.undone.ends_with(" same=true errors=0") {
            wrong.push(format!(
                "{mode}: after Ctrl+Z, got {:?}, want Draft back in the same field",
                seen.undone
            ));
        }
    }
    // An app that refuses the controlled component's edit (it keeps
    // "Draft") writes its value back: the change reached it, once.
    let seen = run(&chrome, &dir, "refuse", deadline).unwrap_or_else(|e| panic!("refuse: {e}"));
    println!("refuse: pasted {}", seen.pasted);
    if !seen.pasted.starts_with("value=Draft ") || !seen.pasted.contains(" changes=1 same=true errors=0") {
        wrong.push(format!(
            "refuse: after the paste, got {:?}, want the app's Draft written back, one change",
            seen.pasted
        ));
    }
    // A component's list the membrane refuses drops the event it queued for
    // the app: the app never gets the paste, so its next render writes
    // "Draft" back (the refusal is logged, so errors is not 0).
    let seen = run(&chrome, &dir, "refused-list", deadline).unwrap_or_else(|e| panic!("refused-list: {e}"));
    println!("refused-list: pasted, then Again {}", seen.pasted);
    if !seen.pasted.starts_with("value=Draft ") || !seen.pasted.contains(" changes=0 same=true ") {
        wrong.push(format!(
            "refused-list: after a refused list and the app's next render, got {:?}, want Draft back, no change",
            seen.pasted
        ));
    }
    assert!(wrong.is_empty(), "a paste lost its caret or its undo:\n{}", wrong.join("\n"));
}
