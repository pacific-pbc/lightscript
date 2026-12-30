//! A mounted file input in lsc/page's loop, in headless Chrome, driven over
//! the DevTools protocol (tests/support/cdp.rs): tests/dom_files/files.dom.lsc
//! in each of its modes.
//!
//! The app keeps one line for each files record it reads, which the page
//! reads back. Each check names what it does:
//! - a pick: `DOM.setFileInputFiles`, as the browser's own picker sets an
//!   input's files, fires its change;
//! - a drop: `Input.dispatchDragEvent` with files, a trusted drop, onto the
//!   input; files that do not fit `accept`, or past the first without
//!   `multiple`, are refused and counted;
//! - a paste: a `ClipboardEvent` whose `DataTransfer` holds files, onto the
//!   focused input, and a trusted Ctrl+V of an image on the clipboard;
//!   neither a paste while another element has focus nor one onto another
//!   element sends a record;
//! - names: a file name with U+FFFD in it arrives as it is, and a `File` a
//!   script names with a lone surrogate arrives with U+FFFD in its place
//!   (`File`'s name is a USVString), never repaired by lsc/ui;
//! - the edits: a removal, a stale clear that does nothing (each sends the
//!   list), a clear, and a new input under another key that carries the old
//!   input's clear, request and all: an edit on an input its own render made
//!   does not run, so its empty `mount` is its only record, and a pick on it
//!   stays;
//! - a disabled input: script-made drag events with files, which its page's
//!   own listener shows reach it, and a paste are left to the browser, and
//!   send no record;
//! - the first paint: files chosen in a server's painted input before the
//!   page mounts move into the mounted input, and its first record holds
//!   them;
//! - a first patch list that stops: the insert that puts the input into the
//!   page throws once, after it took effect, so the list stops there and
//!   lsc/page draws the page again from nothing in the same call. The
//!   stopped list still settles, so its input takes the painted files and
//!   hands them to the new drawing's input, whose first record holds them,
//!   and a pick on it then sends its record;
//! - privacy: no console line holds a file's name, and none is written at
//!   all on these pages but the app's line for the stopped list.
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

/// The page. `lscLog()` gives the app's lines once they have settled, each
/// quote, backslash and character past ASCII written as `<U+XXXX>`, so the
/// protocol's reader takes it as it is.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>files</title>
<div id="app"></div>
<script>
window.lscConsole = [];
for (const k of ["error", "warn", "log", "info"]) {
  const was = console[k];
  console[k] = (...a) => {
    window.lscConsole.push(a.join(" "));
    was.apply(console, a);
  };
}
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscSafe = (s) => {
  let out = "";
  for (const ch of s) {
    const c = ch.codePointAt(0);
    out += c < 32 || c > 126 || ch === '"' || ch === "\\" ? "<U+" + c.toString(16).toUpperCase().padStart(4, "0") + ">" : ch;
  }
  return out;
};
const lscRaw = () => {
  const f = document.querySelector("[data-files-fixture]");
  return f === null ? null : f.dataset.log;
};
window.lscEdit = () => {
  const f = document.querySelector("[data-files-fixture]");
  return f === null ? "<none>" : f.dataset.edit;
};
// A server's painted input, before the page mounts (mode `paint`).
window.lscPaint = () => {
  const i = document.createElement("input");
  i.type = "file";
  i.id = "lsc-app-photos";
  i.multiple = true;
  document.getElementById("app").append(i);
  return "painted";
};
// Mode `paintstop`: the insert that puts the app's file input into the page
// throws once, after it took effect, so the first patch list stops there.
// The membrane takes insertBefore when its module loads, after this script.
if (new URLSearchParams(location.search).get("mode") === "paintstop") {
  const insert = Node.prototype.insertBefore;
  let stopped = false;
  Node.prototype.insertBefore = function (node, before) {
    const r = insert.call(this, node, before);
    const input = document.getElementById("lsc-app-photos");
    if (!stopped && input !== null && node.contains(input)) {
      stopped = true;
      throw new Error("the test stopped this insert");
    }
    return r;
  };
}
window.lscGo = () => {
  const s = document.createElement("script");
  s.type = "module";
  s.src = "files.dom.mjs";
  s.dataset.lscRoot = "app";
  document.body.append(s);
  return "go";
};
window.lscReady = async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    const log = lscRaw();
    if (log !== null && log !== "") return "ready";
    await lscSleep(10);
  }
  return "lsc-error: no first record after 60 s, console: " + lscSafe(window.lscConsole.join(" / "));
};
// The log once the loop has settled: the same for 300 ms on end, read
// every 50 ms, for up to 10 s.
window.lscLog = async () => {
  let last = lscRaw();
  let still = 0;
  for (let waited = 0; waited < 10000 && still < 6; waited += 50) {
    await lscSleep(50);
    const now = lscRaw();
    still = now === last ? still + 1 : 0;
    last = now;
  }
  return lscSafe(last === null ? "<none>" : last);
};
window.lscConsoleText = () => lscSafe(window.lscConsole.join(" / "));
const lscEl = (id) => document.getElementById("lsc-app-" + id);
// The middle of an element, as "x y" in CSS px.
window.lscCenter = (id) => {
  const r = lscEl(id).getBoundingClientRect();
  return Math.round(r.left + r.width / 2) + " " + Math.round(r.top + r.height / 2);
};
window.lscFocus = (id) => {
  lscEl(id).focus();
  return document.activeElement === lscEl(id) ? "focused" : "not focused";
};
// `specs` is "name;type;text" files between "|", made by the page's own script.
const lscFiles = (specs) => {
  const dt = new DataTransfer();
  for (const spec of specs.split("|")) {
    const [name, type, text] = spec.split(";");
    dt.items.add(new File([text], name.replace("SURROGATE", "\uD800"), { type }));
  }
  return dt;
};
// A paste of files onto element `id`: whether it was taken (default prevented).
window.lscPaste = (id, specs) => {
  const e = new ClipboardEvent("paste", { clipboardData: lscFiles(specs), bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(e);
  return "prevented=" + e.defaultPrevented;
};
// A drag of text alone over and onto element `id`: whether either was taken.
window.lscTextDrag = (id) => {
  const dt = new DataTransfer();
  dt.setData("text/plain", "hello");
  const over = new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(over);
  const drop = new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(drop);
  return "over=" + over.defaultPrevented + " drop=" + drop.defaultPrevented;
};
// A drag of files over and onto element `id` from the page's own script:
// whether each reached the element at all (a listener of the page's own,
// added before), and whether either was taken.
window.lscFileDrag = (id, specs) => {
  const reached = [];
  const seen = (e) => reached.push(e.type);
  lscEl(id).addEventListener("dragover", seen);
  lscEl(id).addEventListener("drop", seen);
  const over = new DragEvent("dragover", { dataTransfer: lscFiles(specs), bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(over);
  const drop = new DragEvent("drop", { dataTransfer: lscFiles(specs), bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(drop);
  lscEl(id).removeEventListener("dragover", seen);
  lscEl(id).removeEventListener("drop", seen);
  return "reached=" + reached.join(",") + " over=" + over.defaultPrevented + " drop=" + drop.defaultPrevented;
};
// A drop of files onto element `id` from the page's own script.
window.lscFileDrop = (id, specs) => {
  const drop = new DragEvent("drop", { dataTransfer: lscFiles(specs), bubbles: true, cancelable: true });
  lscEl(id).dispatchEvent(drop);
  return "prevented=" + drop.defaultPrevented;
};
// A 2 by 2 PNG on the clipboard, as a copied image is.
window.lscCopyImage = async () => {
  const c = document.createElement("canvas");
  c.width = 2;
  c.height = 2;
  c.getContext("2d").fillRect(0, 0, 1, 1);
  const blob = await new Promise((r) => c.toBlob(r, "image/png"));
  await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
  return "copied";
};
</script>
"##;

/// The whole run's wall-clock limit: six short pages, each in a Chrome of its own.
const LIMIT: Duration = Duration::from_secs(288);

/// The files a pick or a trusted drop sends, written into the test's folder.
const FILES: [(&str, &str); 6] = [
    ("a.txt", "hello"),
    ("b.png", "png"),
    ("c.png", "cpng"),
    ("d.pdf", "pdf"),
    ("bad\u{FFFD}.txt", "bad"),
    ("e.txt", "e"),
];

/// The names no console line may hold.
const NAMES: [&str; 9] =
    ["a.txt", "b.png", "c.png", "d.pdf", "bad", "e.txt", "p.txt", "x<U+FFFD>", "image.png"];

/// Builds the page into a directory of the test's own.
fn build() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dom_files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("files.dom.lsc"), include_str!("dom_files/files.dom.lsc")).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "dom", "-o", "files.dom.mjs", "files.dom.lsc"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the files page did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::write(dir.join("page.html"), PAGE).unwrap();
    for (name, text) in FILES {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

/// One page in Chrome: its session and folder.
struct Tab<'a> {
    cdp: &'a mut Cdp,
    session: String,
    dir: &'a Path,
}

impl Tab<'_> {
    fn eval(&mut self, expression: &str) -> Result<String, String> {
        self.cdp.evaluate(&self.session, expression)
    }

    /// Polls `expression` until it returns `expected` or `limit` elapses,
    /// returning the final value read.
    fn wait_eval(&mut self, expression: &str, expected: &str, limit: Duration) -> Result<String, String> {
        let deadline = Instant::now() + limit;
        loop {
            let got = self.eval(expression)?;
            if got == expected {
                return Ok(got);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(got);
            }
            std::thread::sleep(left.min(Duration::from_millis(20)));
        }
    }

    fn log(&mut self) -> Result<String, String> {
        self.eval("window.lscLog()")
    }

    /// The app's last line.
    fn last(&mut self) -> Result<String, String> {
        let log = self.log()?;
        Ok(log.rsplit(" | ").next().unwrap_or("").to_string())
    }

    fn center(&mut self, id: &str) -> Result<(i32, i32), String> {
        let at = self.eval(&format!("window.lscCenter({})", json_string(id)))?;
        let (x, y) = at.split_once(' ').ok_or_else(|| format!("no center of {id}: {at}"))?;
        Ok((x.parse().map_err(|e| format!("{at}: {e}"))?, y.parse().map_err(|e| format!("{at}: {e}"))?))
    }

    /// A trusted click on the app's button `id`.
    fn press(&mut self, id: &str) -> Result<(), String> {
        let (x, y) = self.center(id)?;
        self.cdp.click(&self.session, x, y)
    }

    /// The browser's own way to set an input's files, as its picker does.
    fn pick(&mut self, selector: &str, names: &[&str]) -> Result<(), String> {
        let node = self.cdp.backend_node(&self.session, selector)?;
        let files: Vec<String> =
            names.iter().map(|n| json_string(&self.dir.join(n).display().to_string())).collect();
        let params = format!("{{\"files\":[{}],\"backendNodeId\":{node}}}", files.join(","));
        self.cdp.call(Some(&self.session), "DOM.setFileInputFiles", &params)?;
        Ok(())
    }

    /// A trusted drop of files from the folder onto the input.
    fn drop_files(&mut self, names: &[&str]) -> Result<(), String> {
        let (x, y) = self.center("photos")?;
        let files: Vec<String> =
            names.iter().map(|n| json_string(&self.dir.join(n).display().to_string())).collect();
        let data = format!("{{\"items\":[],\"files\":[{}],\"dragOperationsMask\":1}}", files.join(","));
        for kind in ["dragEnter", "dragOver", "drop"] {
            let params = format!("{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"data\":{data}}}");
            self.cdp.call(Some(&self.session), "Input.dispatchDragEvent", &params)?;
        }
        Ok(())
    }

    /// A trusted Ctrl+V with its paste command, as a user's.
    fn ctrl_v(&mut self) -> Result<(), String> {
        for kind in ["rawKeyDown", "keyUp"] {
            let params = format!(
                "{{\"type\":\"{kind}\",\"key\":\"v\",\"code\":\"KeyV\",\"windowsVirtualKeyCode\":86,\"modifiers\":2,\"commands\":[\"paste\"]}}"
            );
            self.cdp.call(Some(&self.session), "Input.dispatchKeyEvent", &params)?;
        }
        Ok(())
    }
}

/// Collects what is wrong: `got` against `want`, with what was done.
fn want(wrong: &mut Vec<String>, what: &str, got: &str, want: &str) {
    println!("{what}: {got}");
    if got != want {
        wrong.push(format!("{what}: got {got:?}, want {want:?}"));
    }
}

/// The `many` page: every way a list changes, and what sends nothing.
fn many(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(wrong, "many: mount", &tab.log()?, "mount 1 0 []");
    tab.pick("#lsc-app-photos", &["a.txt", "b.png"])?;
    want(wrong, "many: pick", &tab.last()?, "pick 2 0 [a.txt:5:text/plain:t,b.png:3:image/png:t]");
    tab.press("remove")?;
    want(wrong, "many: remove the first", &tab.last()?, "edit 3 0 [b.png:3:image/png:t]");
    want(wrong, "many: edit is set", &tab.eval("window.lscEdit()")?, "set");
    tab.press("drop-edit")?;
    let edit = tab.wait_eval("window.lscEdit()", "none", Duration::from_secs(5))?;
    want(wrong, "many: removing files_edit updates the DOM", &edit, "none");
    tab.press("stale")?;
    want(wrong, "many: a stale clear", &tab.last()?, "edit 4 0 [b.png:3:image/png:t]");
    tab.drop_files(&["c.png", "d.pdf"])?;
    want(wrong, "many: a trusted drop", &tab.last()?, "drop 5 1 [c.png:4:image/png:t]");
    let focused = tab.eval("window.lscFocus(\"photos\")")?;
    want(wrong, "many: focus on the input", &focused, "focused");
    let pasted =
        tab.eval("window.lscPaste(\"photos\", \"p.txt;text/plain;xy|xSURROGATE.txt;text/plain;z\")")?;
    want(wrong, "many: a paste onto the focused input is taken", &pasted, "prevented=true");
    want(
        wrong,
        "many: a paste of files",
        &tab.last()?,
        "paste 6 0 [p.txt:2:text/plain:t,x<U+FFFD>.txt:1:text/plain:t]",
    );
    // What sends nothing: the log stays as it was.
    let before = tab.log()?;
    tab.eval("window.lscFocus(\"other\")")?;
    let unfocused = tab.eval("window.lscPaste(\"photos\", \"q.txt;text/plain;q\")")?;
    want(wrong, "many: a paste onto the input while another has focus", &unfocused, "prevented=false");
    let elsewhere = tab.eval("window.lscPaste(\"other\", \"q.txt;text/plain;q\")")?;
    want(wrong, "many: a paste onto another element", &elsewhere, "prevented=false");
    let text = tab.eval("window.lscTextDrag(\"photos\")")?;
    want(wrong, "many: a drag of text alone", &text, "over=false drop=false");
    let dropped = tab.eval("window.lscFileDrop(\"other\", \"q.txt;text/plain;q\")")?;
    want(wrong, "many: a drop onto another element", &dropped, "prevented=false");
    want(wrong, "many: none of those sent a record", &tab.log()?, &before);
    tab.pick("#lsc-app-photos", &["bad\u{FFFD}.txt"])?;
    want(wrong, "many: a name with U+FFFD", &tab.last()?, "pick 7 0 [bad<U+FFFD>.txt:3:text/plain:t]");
    // A trusted Ctrl+V of a copied image onto the focused input.
    tab.cdp.call(
        None,
        "Browser.grantPermissions",
        "{\"permissions\":[\"clipboardReadWrite\",\"clipboardSanitizedWrite\"]}",
    )?;
    let write = format!(
        "{{\"expression\":{},\"awaitPromise\":true,\"userGesture\":true,\"returnByValue\":true}}",
        json_string("window.lscCopyImage()")
    );
    tab.cdp.call(Some(&tab.session), "Runtime.evaluate", &write)?;
    want(wrong, "many: focus for Ctrl+V", &tab.eval("window.lscFocus(\"photos\")")?, "focused");
    tab.ctrl_v()?;
    let image = tab.last()?;
    println!("many: Ctrl+V of an image: {image}");
    if !image.starts_with("paste 8 0 [image.png:") || !image.ends_with(":image/png:t]") {
        wrong.push(format!(
            "many: Ctrl+V of an image onto the focused input: got {image:?}, want one image.png"
        ));
    }
    tab.press("clear")?;
    want(wrong, "many: clear", &tab.last()?, "edit 9 0 []");
    // The new input carries the old one's clear, request and all. An edit on
    // an input its own render made does not run, so its `mount` is the only
    // record, and a pick on it stays.
    tab.press("rekey")?;
    let log = tab.log()?;
    let tail: Vec<&str> = log.rsplit(" | ").take(2).collect();
    want(
        wrong,
        "many: a new input under another key, with the old edit, which does not run",
        &format!("{} | {}", tail.get(1).unwrap_or(&""), tail.first().unwrap_or(&"")),
        "edit 9 0 [] | mount 10 0 []",
    );
    tab.pick("#lsc-app-photos", &["a.txt"])?;
    want(wrong, "many: a pick on the new input stays", &tab.last()?, "pick 11 0 [a.txt:5:text/plain:t]");
    Ok(())
}

/// The `one` page: an input without `multiple` takes the first file.
fn one(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(wrong, "one: mount", &tab.log()?, "mount 1 0 []");
    tab.drop_files(&["a.txt", "b.png"])?;
    want(wrong, "one: a drop of two", &tab.last()?, "drop 2 1 [a.txt:5:text/plain:t]");
    Ok(())
}

/// The `png` page: files that do not fit `accept` are refused, and a paste
/// whose files all are keeps the list.
fn png(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(wrong, "png: mount", &tab.log()?, "mount 1 0 []");
    tab.eval("window.lscFocus(\"photos\")")?;
    tab.eval("window.lscPaste(\"photos\", \"p.txt;text/plain;xy|q.png;image/png;qq\")")?;
    want(wrong, "png: a paste of a text file and an image", &tab.last()?, "paste 2 1 [q.png:2:image/png:t]");
    let refused = tab.eval("window.lscPaste(\"photos\", \"p.txt;text/plain;xy\")")?;
    want(wrong, "png: a paste of a text file alone is taken", &refused, "prevented=true");
    want(wrong, "png: and keeps the list", &tab.last()?, "paste 3 1 [q.png:2:image/png:t]");
    Ok(())
}

/// The `off` page: a disabled input takes no drop and no paste, and sends
/// nothing but its `mount`.
fn off(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(wrong, "off: mount", &tab.log()?, "mount 1 0 []");
    // Script-made drag events, as a trusted drop that is not taken would have
    // Chrome open the file in the tab; the page's own listener shows they
    // reach the input, so the files listener saw them and left them.
    let dragged = tab.eval("window.lscFileDrag(\"photos\", \"q.txt;text/plain;q\")")?;
    want(
        wrong,
        "off: a drag and drop of files onto the disabled input is the browser's",
        &dragged,
        "reached=dragover,drop over=false drop=false",
    );
    let focused = tab.eval("window.lscFocus(\"photos\")")?;
    want(wrong, "off: a disabled input takes no focus", &focused, "not focused");
    let pasted = tab.eval("window.lscPaste(\"photos\", \"q.txt;text/plain;q\")")?;
    want(wrong, "off: a paste onto it is the browser's", &pasted, "prevented=false");
    want(wrong, "off: none of those sent a record", &tab.log()?, "mount 1 0 []");
    Ok(())
}

/// The `paint` page: files chosen in the server's paint carry into the mount.
fn paint(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(
        wrong,
        "paint: the first record carries the painted input's files",
        &tab.log()?,
        "mount 1 0 [e.txt:1:text/plain:t]",
    );
    Ok(())
}

/// The line the app logs for the stopped list (lsc/page's `error`).
const STOP: &str = "the membrane stopped at patch";

/// The `paintstop` page: the first list stops with the input in the page.
/// It settles, so its input takes the paint's files and sends a `mount`
/// (generation 1) that the redrawing drops, as its node is gone; the new
/// drawing's input takes them in turn, and its `mount` is the app's first
/// record. Without that settle the paint's files were lost: `mount 1 0 []`.
fn paintstop(tab: &mut Tab, wrong: &mut Vec<String>) -> Result<(), String> {
    want(
        wrong,
        "paintstop: the first record after the stop carries the painted input's files",
        &tab.log()?,
        "mount 2 0 [e.txt:1:text/plain:t]",
    );
    tab.pick("#lsc-app-photos", &["a.txt"])?;
    want(wrong, "paintstop: a pick on the input", &tab.last()?, "pick 3 0 [a.txt:5:text/plain:t]");
    let console = tab.eval("window.lscConsoleText()")?;
    let stopped = console.contains(STOP) && console.contains("the test stopped this insert");
    want(wrong, "paintstop: the app logs the stop", if stopped { "yes" } else { "no" }, "yes");
    Ok(())
}

fn drive(cdp: &mut Cdp, dir: &Path, mode: &str, wrong: &mut Vec<String>) -> Result<(), String> {
    let url = format!("file://{}?mode={mode}", dir.join("page.html").display());
    let session = cdp.open(&url)?;
    let mut tab = Tab { cdp, session, dir };
    if mode == "paint" || mode == "paintstop" {
        tab.eval("window.lscPaint()")?;
        tab.pick("#lsc-app-photos", &["e.txt"])?;
    }
    tab.eval("window.lscGo()")?;
    let ready = tab.eval("window.lscReady()")?;
    if ready != "ready" {
        return Err(ready);
    }
    match mode {
        "many" => many(&mut tab, wrong)?,
        "one" => one(&mut tab, wrong)?,
        "png" => png(&mut tab, wrong)?,
        "off" => off(&mut tab, wrong)?,
        "paintstop" => paintstop(&mut tab, wrong)?,
        _ => paint(&mut tab, wrong)?,
    }
    let console = tab.eval("window.lscConsoleText()")?;
    for name in NAMES {
        if console.contains(name) {
            wrong.push(format!("{mode}: a console line holds the name {name:?}: {console}"));
        }
    }
    // The `paintstop` page's one line is the stop's, which `paintstop` checks.
    let others = console.split(" / ").filter(|l| !l.is_empty() && !(mode == "paintstop" && l.contains(STOP)));
    if others.count() > 0 {
        wrong.push(format!("{mode}: the page wrote console lines: {console}"));
    }
    Ok(())
}

/// Runs one mode in Chrome. Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/browser_real_time.rs does.
fn run(chrome: &Path, dir: &Path, mode: &str, deadline: Instant) -> Result<Vec<String>, String> {
    Cdp::run(chrome, dir, deadline, |cdp| {
        let mut wrong = Vec::new();
        drive(cdp, dir, mode, &mut wrong)?;
        Ok(wrong)
    })
}

#[test]
fn a_mounted_file_input_tells_its_app_its_files() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the files test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;
    let mut wrong: Vec<String> = Vec::new();
    for mode in ["many", "one", "png", "off", "paint", "paintstop"] {
        let found = run(&chrome, &dir, mode, deadline).unwrap_or_else(|e| panic!("{mode}: {e}"));
        wrong.extend(found);
    }
    assert!(wrong.is_empty(), "a mounted file input:\n{}", wrong.join("\n"));
}
