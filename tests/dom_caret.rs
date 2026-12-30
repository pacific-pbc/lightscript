//! The caret design's Test plan item 1: a mounted phone field in lsc/page's
//! loop, in headless Chrome driven over the DevTools protocol
//! (tests/support/cdp.rs) as a person types, deletes, pastes and composes,
//! with the formatter in the test's own LightScript
//! (tests/dom_caret/phone.dom.lsc), so it depends on no app's code.
//! `Input.insertText` types, `Input.dispatchKeyEvent` presses Backspace,
//! Delete and Ctrl+V with their editing commands, and
//! `Input.imeSetComposition` then `Input.insertText` compose and commit, as
//! an input method does. After each step the field's text, selection,
//! country and redraw count are read once they have settled.
//!
//! One check per the caret issue's acceptance item 1 to 7, forward Delete over a
//! separator, "＋44" typed full-width (Thought experiment 7), Q8's rule (a
//! typed letter is taken back out on a field that listens for input, with
//! and without `selection:`), Q6's caret on a field with no `selection:`,
//! Thought experiment 1 (a range given on every render moves nothing on
//! an unrelated redraw), and a field drawn with `selection:` while it has
//! no focus, whose range is not kept for later (Q2 item 5).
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

/// The page. `window.lscField()` gives the field once the loop has settled,
/// as `text|start|end|country|redraws|focused|errors`.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>caret</title>
<div id="app"></div>
<script>
window.lscConsole = [];
const lscError = console.error;
console.error = (...a) => {
  window.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscPhone = () => document.querySelector("#app input");
window.lscReady = (async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    if (lscPhone() !== null) return "ready";
    await lscSleep(10);
  }
  return "lsc-error: no field after 60 s, console: " + window.lscConsole.join(" / ");
})();
// Focus on the field, `a` to `z` selected, as a click or a drag would.
window.lscPlace = (a, z) => {
  const f = lscPhone();
  f.focus();
  f.setSelectionRange(a, z);
  return f.selectionStart + " " + f.selectionEnd;
};
// The Redraw button's click, by a script, so focus stays in the field.
window.lscRedraw = () => {
  document.querySelector("#app button").dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
  return "redraw";
};
const lscLine = () => {
  const f = lscPhone();
  const fixture = document.querySelector("[data-caret-fixture]");
  return [
    f.value,
    f.selectionStart,
    f.selectionEnd,
    fixture.dataset.country,
    fixture.dataset.redraws,
    document.activeElement === f,
    window.lscConsole.length,
  ].join("|");
};
// The same line for 300 ms on end, read every 50 ms, for up to 10 s.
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
</script>
<script type="module" src="phone.dom.mjs" data-lsc-root="app"></script>
"##;

/// The whole run's wall-clock limit: four short pages, each in a Chrome of its own.
const LIMIT: Duration = Duration::from_secs(240);

/// Builds the page into a directory of the test's own.
fn build() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dom_caret-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("phone.dom.lsc"), include_str!("dom_caret/phone.dom.lsc")).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "dom", "-o", "phone.dom.mjs", "phone.dom.lsc"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the phone page did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::write(dir.join("page.html"), PAGE).unwrap();
    dir
}

/// One page in Chrome, and what went wrong on it.
struct Run<'a> {
    cdp: &'a mut Cdp,
    session: String,
    mode: &'static str,
    wrong: Vec<String>,
}

impl Run<'_> {
    fn eval(&mut self, expression: &str) -> Result<String, String> {
        self.cdp.evaluate(&self.session, expression)
    }

    /// Text typed or pasted as an input method or an emoji keyboard sends it.
    fn insert(&mut self, text: &str) -> Result<(), String> {
        let params = format!("{{\"text\":{}}}", json_string(text));
        self.cdp.call(Some(&self.session), "Input.insertText", &params)?;
        Ok(())
    }

    /// A key with its editing command (Backspace's "deleteBackward", ...).
    fn key(&mut self, key: &str, code: &str, vk: u32, modifiers: u32, command: &str) -> Result<(), String> {
        for kind in ["rawKeyDown", "keyUp"] {
            let params = format!(
                "{{\"type\":\"{kind}\",\"key\":\"{key}\",\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk},\"modifiers\":{modifiers},\"commands\":[\"{command}\"]}}"
            );
            self.cdp.call(Some(&self.session), "Input.dispatchKeyEvent", &params)?;
        }
        Ok(())
    }

    fn backspace(&mut self) -> Result<(), String> {
        self.key("Backspace", "Backspace", 8, 0, "deleteBackward")
    }

    fn delete(&mut self) -> Result<(), String> {
        self.key("Delete", "Delete", 46, 0, "deleteForward")
    }

    /// An input method's composing text, not yet committed.
    fn compose(&mut self, text: &str) -> Result<(), String> {
        let n = text.encode_utf16().count();
        let params =
            format!("{{\"text\":{},\"selectionStart\":{n},\"selectionEnd\":{n}}}", json_string(text));
        self.cdp.call(Some(&self.session), "Input.imeSetComposition", &params)?;
        Ok(())
    }

    fn place(&mut self, a: usize, z: usize) -> Result<(), String> {
        self.eval(&format!("window.lscPlace({a}, {z})"))?;
        Ok(())
    }

    /// The field, with all its text selected, given `digits` typed: the
    /// formatter's text for them.
    fn reset(&mut self, digits: &str) -> Result<(), String> {
        self.place(0, 1000)?;
        if digits.is_empty() { self.delete() } else { self.insert(digits) }
    }

    /// Checks the settled field against `want`, `text|start|end|` and as many
    /// of the later items as it names.
    fn expect(&mut self, what: &str, want: &str) -> Result<(), String> {
        let got = self.eval("window.lscField()")?;
        println!("{}: {what}: {got}", self.mode);
        if !got.starts_with(want) {
            self.wrong.push(format!("{}: {what}: got {got:?}, want it to start {want:?}", self.mode));
        }
        if !got.ends_with("|true|0") {
            self.wrong.push(format!(
                "{}: {what}: the field lost focus or the page logged an error: {got:?}",
                self.mode
            ));
        }
        Ok(())
    }
}

/// The formatted text after each digit of "4155552671" typed.
const TYPED: [&str; 10] = [
    "(4",
    "(41",
    "(415",
    "(415) 5",
    "(415) 55",
    "(415) 555",
    "(415) 555-2",
    "(415) 555-26",
    "(415) 555-267",
    "(415) 555-2671",
];

/// `format` mode: the app passes the caret it chose with `selection:`.
fn formatted(r: &mut Run) -> Result<(), String> {
    // Item 1: typing left to right, the caret at the end throughout.
    r.place(0, 0)?;
    for (digit, want) in "4155552671".chars().zip(TYPED) {
        r.insert(&digit.to_string())?;
        r.expect(&format!("typing {digit}"), &format!("{want}|{n}|{n}|US|", n = want.len()))?;
    }
    // Item 2: a digit typed between two others, and across a separator.
    r.reset("41555526")?;
    r.expect("eight digits", "(415) 555-26|12|12|")?;
    r.place(2, 2)?;
    r.insert("9")?;
    r.expect("a digit typed after the first", "(491) 555-526|3|3|")?;
    r.reset("41555526")?;
    r.place(4, 4)?;
    r.insert("9")?;
    r.expect("a digit typed before the separator moves across it", "(415) 955-526|7|7|")?;
    // Item 3: a selected range of digits replaced.
    r.reset("41555526")?;
    r.place(1, 4)?;
    r.insert("8")?;
    r.expect("three digits replaced by one", "(855) 526|2|2|")?;
    r.place(6, 9)?;
    r.insert("77")?;
    r.expect("three digits replaced by two", "(855) 77|8|8|")?;
    // Item 4: Backspace over a separator deletes the digit before it;
    // forward Delete, the digit after it.
    r.reset("41555526")?;
    r.place(10, 10)?;
    r.backspace()?;
    r.expect("Backspace over the dash", "(415) 552-6|8|8|")?;
    r.reset("41555526")?;
    r.place(9, 9)?;
    r.delete()?;
    r.expect("Delete over the dash", "(415) 555-6|9|9|")?;
    r.reset("4155")?;
    r.place(5, 5)?;
    r.backspace()?;
    // The digit before the separator is the 5 after 41: the caret after 41.
    r.expect("Backspace over the closing parenthesis", "(415|3|3|")?;
    // Item 6: a composition's text stands until it ends; its commit is
    // formatted, the caret after it.
    r.reset("4155")?;
    r.expect("four digits", "(415) 5|7|7|")?;
    r.compose("５")?;
    // The protocol gives the page's string as JSON, so the full-width 5 comes as its escape.
    r.expect("composing a full-width 5: nothing rewritten", r"(415) 5\uff15|8|8|")?;
    r.insert("５")?;
    r.expect("the commit, formatted", "(415) 55|8|8|")?;
    // Item 7 and Thought experiment 1: an unrelated redraw moves nothing.
    r.place(3, 3)?;
    r.eval("window.lscRedraw()")?;
    r.expect("a redraw with nothing changed", "(415) 55|3|3|US|1|")?;
    // Q8: a letter is taken back out, the caret where it was among the digits.
    r.place(8, 8)?;
    r.insert("a")?;
    r.expect("a letter typed", "(415) 55|8|8|")?;
    // Item 5: a pasted international number, the country following.
    r.reset("")?;
    r.expect("cleared", "|0|0||")?;
    let write = format!(
        "{{\"expression\":{},\"awaitPromise\":true,\"userGesture\":true}}",
        json_string("navigator.clipboard.writeText(\"+44 7911 123456\")")
    );
    r.cdp.call(Some(&r.session), "Runtime.evaluate", &write)?;
    r.key("v", "KeyV", 86, 2, "paste")?;
    r.expect("a pasted +44 number", "+44 7911 123456|15|15|GB|")?;
    // Thought experiment 7: "＋44" typed full-width.
    r.reset("")?;
    r.insert("＋447911123456")?;
    r.expect("a full-width ＋44 number", "+44 7911 123456|15|15|GB|")?;
    Ok(())
}

/// `plain` mode: no `selection:`, so the membrane carries the caret
/// through the app's rewrite (Q6).
fn plain(r: &mut Run) -> Result<(), String> {
    r.place(0, 0)?;
    for (digit, want) in "4155".chars().zip(TYPED) {
        r.insert(&digit.to_string())?;
        r.expect(&format!("typing {digit}"), &format!("{want}|{n}|{n}|", n = want.len()))?;
    }
    r.place(7, 7)?;
    r.insert("a")?;
    r.expect("a letter typed", "(415) 5|7|7|")?;
    Ok(())
}

/// `all` mode: the app selects the whole text on every render; a redraw
/// with nothing changed leaves the person's caret (Thought experiment 1).
fn everything(r: &mut Run) -> Result<(), String> {
    r.place(0, 0)?;
    r.insert("4")?;
    r.expect("a digit typed", "(4|0|2|")?;
    r.place(1, 1)?;
    r.eval("window.lscRedraw()")?;
    r.expect("a redraw with nothing changed", "(4|1|1|US|1|")?;
    r.insert("1")?;
    r.expect("the next digit", "(14|0|3|")?;
    Ok(())
}

/// `filled` mode: the field mounts with the app's number and its caret at
/// the end, by `selection:`, while it has no focus, so the range is not put;
/// nor is it kept for later: the person's click into the field stands
/// through the next unrelated redraw, which gives the same pair (Q2 item 5,
/// Thought experiments 1 and 4).
fn filled(r: &mut Run) -> Result<(), String> {
    r.place(3, 3)?;
    r.eval("window.lscRedraw()")?;
    r.expect("a redraw after a click into a field drawn without focus", "(415) 555-2671|3|3|US|1|")?;
    Ok(())
}

fn drive(cdp: &mut Cdp, url: &str, mode: &'static str) -> Result<Vec<String>, String> {
    let session = cdp.open(url)?;
    let ready = cdp.evaluate(&session, "window.lscReady")?;
    if ready != "ready" {
        return Err(ready);
    }
    cdp.call(
        None,
        "Browser.grantPermissions",
        "{\"permissions\":[\"clipboardReadWrite\",\"clipboardSanitizedWrite\"]}",
    )?;
    let mut r = Run { cdp, session, mode, wrong: Vec::new() };
    match mode {
        "format" => formatted(&mut r)?,
        "plain" => plain(&mut r)?,
        "filled" => filled(&mut r)?,
        _ => everything(&mut r)?,
    }
    Ok(r.wrong)
}

/// Runs one mode in Chrome. Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/dom_paste.rs does.
fn run(
    chrome: &Path,
    directory: &Path,
    mode: &'static str,
    deadline: Instant,
) -> Result<Vec<String>, String> {
    let url = format!("file://{}?mode={mode}", directory.join("page.html").display());
    Cdp::run(chrome, directory, deadline, |cdp| drive(cdp, &url, mode))
}

#[test]
fn a_phone_field_formats_as_you_type_with_its_caret_among_the_digits() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the caret test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;
    let mut wrong: Vec<String> = Vec::new();
    for mode in ["format", "plain", "all", "filled"] {
        wrong.extend(run(&chrome, &dir, mode, deadline).unwrap_or_else(|e| panic!("{mode}: {e}")));
    }
    assert!(wrong.is_empty(), "the phone field went wrong:\n{}", wrong.join("\n"));
}
