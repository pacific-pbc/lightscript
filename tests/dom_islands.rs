//! Several islands on one server page (the dom runtime's header,
//! item 5): tests/dom_islands/alpha.dom.lsc and beta.dom.lsc, each built
//! with `lsc build --target dom`, each loaded from its own
//! `<script type="module">` with its own root, run together in headless
//! Chrome under the host app's CSP and Trusted Types, served over loopback
//! HTTP, driven over the DevTools protocol (tests/support/cdp.rs) with
//! trusted keys:
//!
//! 1. both mount, and each keeps its own state: three clicks on alpha's
//!    counter and one on beta's, and the draft typed into beta, which
//!    alpha's renders leave as it is;
//! 2. history is the island's whose script has data-lsc-history: alpha's
//!    push moves the URL, and beta's is refused; alone on a page, beta's
//!    push is its own, with no data-lsc-history;
//!    Back moves alpha's subscription to /two, and beta's hears nothing;
//! 3. the modal scroll lock is counted over both, and Escape with focus on
//!    nothing goes to the island whose layer opened last: alpha's dialog,
//!    then beta's, then Escape closes beta's and the page stays locked;
//!    alpha's closed puts back what alpha's lock found;
//! 4. Escape in alpha's dialog closes it alone;
//! 5. with focus on nothing (the body) and alpha's sheet open, beta's page
//!    shortcut "n" does not fire; Escape closes alpha's sheet, though beta's
//!    toast (a manual popover, in no island's Escape order) opened after
//!    it and stays open; then "n" moves beta's counter;
//! 6. pages where neither island starts, each marking its script failed
//!    and saying why on the console:
//!    one root inside the other, both scripts naming one root, both
//!    carrying data-lsc-title, both carrying data-lsc-history, and a
//!    data-lsc-history with a value;
//! 7. a page that made its own record under the islands' key: both
//!    islands start, and each says once that it keeps its own;
//! 8. a page script that spoils the shared record while alpha's modal
//!    holds the lock (a saved overflow of the wrong shape, tops that are
//!    no object): the dialog closes, one console line says the record
//!    holds an overflow that is not lsc's (the page's overflow is left as
//!    it is, locked), and the next Escape with both modals open still
//!    goes to beta's, opened last;
//! 9. alpha fails with its sheet open: it stops (header item 6), so its
//!    sheet closes and beta's page shortcut fires again with focus on the
//!    body; alone on a page, a failed alpha keeps its last view and leaves
//!    no listener on the document, the window, its root or its script;
//! 10. the page unmounts alpha (an `lsc-unmount` event on its script) with
//!     its modal open and a ticker task in flight: its root gets back the
//!     server's paint and its own `filter`, none of the membrane's style
//!     properties stays on it, the scroll lock goes, nothing draws or
//!     speaks after the stop, and no listener of its stays, nor its open
//!     sign-out channel (`lsc-signed-out`); beside beta, beta's page shortcut then
//!     fires with focus on the body;
//! 11. a page that unmounts alpha before its module loads: a classic
//!     script after alpha's module script, which runs before any module,
//!     sets `data-lsc-unmount` on alpha's script and dispatches
//!     `lsc-unmount`, which no listener hears yet. Alpha never starts: its
//!     root keeps the server's paint, marked `unmounted`, with no view and
//!     nothing on the console. Its script's `data-lsc-history` does not
//!     count against beta's, so beta starts and its push moves the URL.
//!     Variants: alpha's script names no root, so the script is marked
//!     `unmounted`, with nothing on the console (`/earlynoroot`); an
//!     early-unmounted alpha's root holds beta's, and beta still fails on
//!     the nesting, while alpha, whose root holds another island's, marks
//!     its script instead (`/earlynest`); its mirror, an early-unmounted
//!     beta whose root sits inside alpha's, marks its script and leaves
//!     its root unmarked, and alpha fails on the nesting
//!     (`/earlyinner`); a running alpha whose script
//!     gets the attribute but no event keeps its history, so a beta added
//!     later with the same grant fails as on main (`/earlyrunning`); and a
//!     beta added later, unmounted early, whose script names the running
//!     alpha's root, marks its script, and alpha's root stays `running`
//!     (`/earlyover`); when that beta's script also carries
//!     `data-lsc-history`, a gamma added after it with the same grant and
//!     a root of its own starts, as the check reads beta's `unmounted`
//!     from its script, not alpha's `running` from the shared root
//!     (`/earlyovergrant`);
//! 12. an end hook that throws (header item 6, `$islandOnEnd`): a page
//!     whose `BroadcastChannel` `close` throws, so the sign-out channel's
//!     hook throws as alpha unmounts: one console line says so, and the
//!     hooks after it still run, so alpha's root gets back the server's
//!     paint (`/endthrows`);
//! 13. a page that unmounts island sa while its first open of
//!     `lsc-storage` is still in flight, beside island sb, both using
//!     `storage` (tests/dom_islands/sa.dom.lsc and sb.dom.lsc). A page
//!     instrument counts the connections to `lsc-storage` that are open,
//!     and unmounts sa in a microtask after sa's open is asked for, so the
//!     open's `success` comes after the stop. The end hook the open
//!     registers then is a hook registered after the stop: it runs at
//!     once and closes sa's connection, so only sb's stays open, sb's
//!     storage goes on, and nothing goes on the console (`/storagelate`);
//! 14. last, a sign-out beside a running beta and an unmounted alpha:
//!     beta hears it and stops, the sign-out key is set, and alpha stays
//!     unmounted;
//! 15. a page sheet beside a contained sheet (tests/dom_islands/pa.dom.lsc
//!     and pb.dom.lsc), pb's root slotted into a host element with a
//!     shadow root: pa's page sheet lends `inert` to that host and the
//!     host's paragraph, never to its own path, while pb's own lend stays;
//!     closed in either order (pa's first by its button, pb's first by its
//!     own timer while pa's is open), each island's lend is given back
//!     alone, and nothing is left inert (`/pagesheet`);
//! 16. a contained sheet that locks the page's scroll
//!     (`ui.sheet(lock_scroll: true)`): pb's beside
//!     pa's page sheet, closed in either order (`/pagesheet`); alpha's
//!     beside beta's modal in either order, and its flag changed in place
//!     while open (`/lockmodal`); and its lock given back when alpha fails,
//!     with beta's modal's lock kept (`/lockfail`), or the page unmounts it
//!     (`/lockunmount`). Each reads the
//!     inline overflow and the islands' shared lock count.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::Cdp;
use dom_server::Answer;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The host app's Content Security Policy, as tests/dom_app.rs serves it.
const CSP: &str = "default-src 'none'; script-src 'nonce-isl4nds0'; style-src 'self' 'nonce-isl4nds0'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// A server's page: it records each CSP violation and console error line
/// first, then holds the roots (`@ROOTS@`), the driver and the islands'
/// scripts (`@SCRIPTS@`).
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>islands</title>
</head>
<body>
<script nonce="isl4nds0">
globalThis.lscConsole = [];
document.addEventListener("securitypolicyviolation", (e) => {
  globalThis.lscConsole.push("violation " + e.effectiveDirective);
});
const lscError = console.error;
console.error = (...a) => {
  globalThis.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
</script>
@ROOTS@
<script nonce="isl4nds0">@DRIVER@</script>
@SCRIPTS@
</body>
</html>
"#;

/// An instrument the page installs before the islands load, as its
/// own code: it counts each listener added, and not yet removed, on the
/// document, the window, a root (`alpha`, `beta`) or a script, which a
/// module takes as it captures `addEventListener` and
/// `removeEventListener` at load.
const LISTENERS: &str = r#"<script nonce="isl4nds0">
globalThis.lscLive = [];
(() => {
  const add = EventTarget.prototype.addEventListener;
  const remove = EventTarget.prototype.removeEventListener;
  const counted = (t) => t === document || t === window || (t instanceof Element && (t.id === "alpha" || t.id === "beta" || t.localName === "script"));
  const capture = (o) => o === true || (o !== null && typeof o === "object" && o.capture === true);
  EventTarget.prototype.addEventListener = function (type, fn, o) {
    if (counted(this)) globalThis.lscLive.push([this, type, fn, capture(o)]);
    return add.call(this, type, fn, o);
  };
  // The sign-out channels whose handler is set and that are not yet
  // closed (jsgen-runtime-offline.js, item 3), which a module also takes
  // as it captures the setter and `close` at load.
  globalThis.lscChannels = 0;
  const channel = BroadcastChannel.prototype;
  const handler = Object.getOwnPropertyDescriptor(channel, "onmessage");
  Object.defineProperty(channel, "onmessage", {
    configurable: true,
    get: handler.get,
    set(v) {
      if (typeof v === "function" && this.name === "lsc-signed-out") globalThis.lscChannels++;
      return handler.set.call(this, v);
    },
  });
  const close = channel.close;
  channel.close = function () {
    if (this.name === "lsc-signed-out") globalThis.lscChannels--;
    return close.call(this);
  };
  EventTarget.prototype.removeEventListener = function (type, fn, o) {
    const at = globalThis.lscLive.findIndex((x) => x[0] === this && x[1] === type && x[2] === fn && x[3] === capture(o));
    if (at >= 0) globalThis.lscLive.splice(at, 1);
    return remove.call(this, type, fn, o);
  };
})();
</script>"#;

/// The page's planted `close` of a `BroadcastChannel`, installed before
/// the islands load: it closes the sign-out channel (`lsc-signed-out`),
/// then throws, so the island's end hook that closes it throws.
const THROWS: &str = r#"<script nonce="isl4nds0">
(() => {
  const close = BroadcastChannel.prototype.close;
  BroadcastChannel.prototype.close = function () {
    close.call(this);
    if (this.name === "lsc-signed-out") throw new Error("the planted close");
  };
})();
</script>"#;

/// An instrument the page installs before the islands load, as its own
/// code (the modules capture `IDBFactory`'s `open` and `IDBDatabase`'s
/// `close` at load, so they call these): `lscOpened` counts the opens of
/// `lsc-storage` that succeeded and `lscDbs` the connections still open.
/// The first open of `lsc-storage` unmounts the island whose script
/// `lscUnmountAt` names, in a microtask: before the open's `success`, a
/// task, can come.
const STORES: &str = r#"<script nonce="isl4nds0">
globalThis.lscDbs = 0;
globalThis.lscOpened = 0;
(() => {
  const open = IDBFactory.prototype.open;
  IDBFactory.prototype.open = function (name, version) {
    const request = open.call(this, name, version);
    if (name === "lsc-storage") {
      request.addEventListener("success", () => {
        globalThis.lscDbs++;
        globalThis.lscOpened++;
      });
      const at = globalThis.lscUnmountAt;
      if (typeof at === "string") {
        globalThis.lscUnmountAt = null;
        queueMicrotask(() => document.querySelector(at).dispatchEvent(new Event("lsc-unmount")));
      }
    }
    return request;
  };
  const closed = new WeakSet();
  const close = IDBDatabase.prototype.close;
  IDBDatabase.prototype.close = function () {
    if (this.name === "lsc-storage" && !closed.has(this)) {
      closed.add(this);
      globalThis.lscDbs--;
    }
    return close.call(this);
  };
})();
</script>"#;

/// Each island's script, with its root and its grants.
fn script(module: &str, root: &str, grants: &str) -> String {
    format!(
        r#"<script type="module" nonce="isl4nds0" src="/{module}.mjs" data-lsc-root="{root}" data-lsc-links="/two /two/*" {grants}></script>"#
    )
}

fn page(roots: &str, scripts: &[String]) -> Vec<u8> {
    PAGE.replace("@ROOTS@", roots)
        .replace("@DRIVER@", include_str!("dom_islands/driver.js"))
        .replace("@SCRIPTS@", &scripts.join("\n"))
        .into_bytes()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_islands")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds one island's module: its bytes.
fn build(dir: &Path, name: &str, source: &str) -> Vec<u8> {
    let file = format!("{name}.dom.lsc");
    let out = format!("{name}.dom.mjs");
    std::fs::write(dir.join(&file), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "--target", "dom", "-o", &out, &file])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{file} did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::read(dir.join(out)).unwrap()
}

/// One trusted key, down and up, with focus where the page left it.
fn key(cdp: &mut Cdp, session: &str, key: &str) -> Result<(), String> {
    let (code, vk, text) = match key {
        "Escape" => ("Escape", 27, ""),
        "n" => ("KeyN", 78, "n"),
        _ => panic!("no key {key} in this test"),
    };
    let down = if text.is_empty() { "rawKeyDown" } else { "keyDown" };
    for kind in [down, "keyUp"] {
        let text = if kind == "keyDown" { format!(",\"text\":\"{text}\"") } else { String::new() };
        let params = format!(
            "{{\"type\":\"{kind}\",\"key\":\"{key}\",\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk},\"modifiers\":0{text}}}"
        );
        cdp.call(Some(session), "Input.dispatchKeyEvent", &params)?;
    }
    Ok(())
}

/// Runs one driver step (tests/dom_islands/driver.js) and returns its line,
/// or its error. The step function is the page's inline driver's, so the
/// call first waits, at most 10 s, until the page has defined it: a page
/// with no driver (a route that answers 404, for one) then fails with a
/// line that says so rather than a TypeError.
fn step(cdp: &mut Cdp, session: &str, name: &str) -> Result<String, String> {
    let call = format!(
        "(async () => {{ for (let w = 0; typeof window.lscStep !== \"function\"; w += 20) {{ if (w >= 10000) return \"lsc-error: the page never defined its driver's lscStep\"; await new Promise((r) => setTimeout(r, 20)); }} return window.lscStep(\"{name}\"); }})()"
    );
    let line = cdp.evaluate(session, &call)?;
    if line.starts_with("lsc-error:") { Err(format!("{name}: {line}")) } else { Ok(line) }
}

/// Every page's lines, by `<page>.<step>`.
fn drive(cdp: &mut Cdp, base: &str) -> Result<HashMap<String, String>, String> {
    let mut lines = HashMap::new();
    let session = cdp.open(&format!("{base}/two"))?;
    for name in ["mounted", "state", "push", "back", "locks"] {
        lines.insert(format!("two.{name}"), step(cdp, &session, name)?);
    }
    key(cdp, &session, "Escape")?;
    lines.insert("two.escapetwo".into(), step(cdp, &session, "escapetwo")?);
    lines.insert("two.lockend".into(), step(cdp, &session, "lockend")?);
    lines.insert("two.escapeprep".into(), step(cdp, &session, "escapeprep")?);
    key(cdp, &session, "Escape")?;
    lines.insert("two.escaped".into(), step(cdp, &session, "escaped")?);
    lines.insert("two.sheetprep".into(), step(cdp, &session, "sheetprep")?);
    key(cdp, &session, "n")?;
    lines.insert("two.keyheld".into(), step(cdp, &session, "keyheld")?);
    key(cdp, &session, "Escape")?;
    lines.insert("two.sheetshut".into(), step(cdp, &session, "sheetshut")?);
    key(cdp, &session, "n")?;
    lines.insert("two.keyfree".into(), step(cdp, &session, "keyfree")?);
    lines.insert("two.console".into(), step(cdp, &session, "console")?);
    let session = cdp.open(&format!("{base}/one"))?;
    lines.insert("one.push".into(), step(cdp, &session, "onepush")?);
    let session = cdp.open(&format!("{base}/corrupt"))?;
    lines.insert("corrupt.corrupt".into(), step(cdp, &session, "corrupt")?);
    lines.insert("corrupt.prep".into(), step(cdp, &session, "corruptprep")?);
    key(cdp, &session, "Escape")?;
    lines.insert("corrupt.escape".into(), step(cdp, &session, "corruptescape")?);
    let session = cdp.open(&format!("{base}/fail"))?;
    lines.insert("fail.prep".into(), step(cdp, &session, "failprep")?);
    key(cdp, &session, "n")?;
    lines.insert("fail.key".into(), step(cdp, &session, "failkey")?);
    let session = cdp.open(&format!("{base}/unmount"))?;
    lines.insert("unmount.prep".into(), step(cdp, &session, "unmountprep")?);
    lines.insert("unmount.unmount".into(), step(cdp, &session, "unmount")?);
    let session = cdp.open(&format!("{base}/unmounttwo"))?;
    lines.insert("unmounttwo.prep".into(), step(cdp, &session, "unmounttwo")?);
    key(cdp, &session, "n")?;
    lines.insert("unmounttwo.key".into(), step(cdp, &session, "failkey")?);
    let session = cdp.open(&format!("{base}/early"))?;
    lines.insert("early.early".into(), step(cdp, &session, "early")?);
    for page in ["earlynoroot", "earlynest", "earlyinner", "earlyrunning", "earlyover", "earlyovergrant"] {
        let session = cdp.open(&format!("{base}/{page}"))?;
        lines.insert(format!("{page}.marks"), step(cdp, &session, page)?);
    }
    let session = cdp.open(&format!("{base}/failone"))?;
    lines.insert("failone.fail".into(), step(cdp, &session, "failone")?);
    let session = cdp.open(&format!("{base}/planted"))?;
    lines.insert("planted.planted".into(), step(cdp, &session, "planted")?);
    for page in ["nested", "sameroot", "titles", "histories", "badhistory"] {
        let session = cdp.open(&format!("{base}/{page}"))?;
        lines.insert(format!("{page}.failed"), step(cdp, &session, "failed")?);
    }
    let session = cdp.open(&format!("{base}/endthrows"))?;
    lines.insert("endthrows.unmount".into(), step(cdp, &session, "endthrows")?);
    let session = cdp.open(&format!("{base}/pagesheet"))?;
    lines.insert("pagesheet.both".into(), step(cdp, &session, "psboth")?);
    lines.insert("pagesheet.order".into(), step(cdp, &session, "psorder")?);
    lines.insert("pagesheet.lock".into(), step(cdp, &session, "pslock")?);
    lines.insert("pagesheet.lockorder".into(), step(cdp, &session, "pslockorder")?);
    let session = cdp.open(&format!("{base}/lockmodal"))?;
    lines.insert("lockmodal.modal".into(), step(cdp, &session, "lsmodal")?);
    let session = cdp.open(&format!("{base}/lockfail"))?;
    lines.insert("lockfail.fail".into(), step(cdp, &session, "lsfail")?);
    let session = cdp.open(&format!("{base}/lockunmount"))?;
    lines.insert("lockunmount.unmount".into(), step(cdp, &session, "lsunmount")?);
    let session = cdp.open(&format!("{base}/storagelate"))?;
    lines.insert("storagelate.late".into(), step(cdp, &session, "storagelate")?);
    // Last: a sign-out clears the origin's storage.
    let session = cdp.open(&format!("{base}/signout"))?;
    lines.insert("signout.signout".into(), step(cdp, &session, "signout")?);
    Ok(lines)
}

/// Runs the pages in Chrome: their lines, or why there are none (with
/// Chrome's stderr). Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/dom_rows.rs does.
fn run(chrome: &Path, directory: &Path, base: &str) -> Result<HashMap<String, String>, String> {
    let deadline = Instant::now() + Duration::from_secs(240);
    Cdp::run(chrome, directory, deadline, |cdp| drive(cdp, base))
}

#[test]
fn several_islands_share_one_server_page_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the islands' browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    let alpha = build(&dir, "alpha", include_str!("dom_islands/alpha.dom.lsc"));
    let beta = build(&dir, "beta", include_str!("dom_islands/beta.dom.lsc"));
    let sa = build(&dir, "sa", include_str!("dom_islands/sa.dom.lsc"));
    let sb = build(&dir, "sb", include_str!("dom_islands/sb.dom.lsc"));
    let pa = build(&dir, "pa", include_str!("dom_islands/pa.dom.lsc"));
    let pb = build(&dir, "pb", include_str!("dom_islands/pb.dom.lsc"));
    let html = |body: Vec<u8>| Answer { content_type: "text/html; charset=utf-8", body };
    let apart = r#"<div id="alpha"></div><div id="beta"></div>"#;
    let two = page(apart, &[script("alpha", "alpha", "data-lsc-history"), script("beta", "beta", "")]);
    let mut routes = HashMap::new();
    for path in [
        "/two",
        "/two/alpha",
        "/two/beta",
        "/corrupt",
        "/fail",
        "/unmounttwo",
        "/signout",
        "/lockmodal",
        "/lockfail",
    ] {
        routes.insert(path.to_string(), html(two.clone()));
    }
    routes.insert("/one".into(), html(page(r#"<div id="beta"></div>"#, &[script("beta", "beta", "")])));
    // Alpha alone, unmounted by the page with its lock sheet open.
    routes.insert(
        "/lockunmount".into(),
        html(page(r#"<div id="alpha"></div>"#, &[script("alpha", "alpha", "")])),
    );
    routes.insert(
        "/nested".into(),
        html(page(
            r#"<div id="alpha"><div id="beta"></div></div>"#,
            &[script("alpha", "alpha", ""), script("beta", "beta", "")],
        )),
    );
    routes.insert(
        "/sameroot".into(),
        html(page(r#"<div id="alpha"></div>"#, &[script("alpha", "alpha", ""), script("beta", "alpha", "")])),
    );
    routes.insert(
        "/titles".into(),
        html(page(
            apart,
            &[
                script("alpha", "alpha", r#"data-lsc-title="islands""#),
                script("beta", "beta", r#"data-lsc-title="islands""#),
            ],
        )),
    );
    // One island over a server's paint, with the page's listener count.
    // Its root has a style of its own, set through the CSSOM before the
    // module loads, as a CSP without 'unsafe-inline' allows.
    let painted = format!(
        r#"{LISTENERS}<div id="alpha"><p id="paint">server paint</p></div><script nonce="isl4nds0">document.getElementById("alpha").style.setProperty("filter", "blur(0px)");</script>"#
    );
    routes.insert("/unmount".into(), html(page(&painted, &[script("alpha", "alpha", "")])));
    // The page unmounts alpha before its module loads: it marks the
    // script, then dispatches the event no listener hears yet.
    let early = format!(
        r#"<div id="alpha"><p id="paint">server paint</p></div><div id="beta"></div>{}<script nonce="isl4nds0">{{ const s = document.querySelector('script[src="/alpha.mjs"]'); s.setAttribute("data-lsc-unmount", ""); s.dispatchEvent(new Event("lsc-unmount")); }}</script>"#,
        script("alpha", "alpha", "data-lsc-history")
    );
    routes.insert("/early".into(), html(page(&early, &[script("beta", "beta", "data-lsc-history")])));
    // Alpha's script names no root, and carries the mark from the start:
    // the script is marked, with nothing on the console.
    routes.insert(
        "/earlynoroot".into(),
        html(page(
            "",
            &[r#"<script type="module" nonce="isl4nds0" src="/alpha.mjs" data-lsc-links="/two /two/*" data-lsc-unmount></script>"#.to_string()],
        )),
    );
    // An early-unmounted alpha's root holds beta's: beta still fails.
    routes.insert(
        "/earlynest".into(),
        html(page(
            r#"<div id="alpha"><p id="paint">server paint</p><div id="beta"></div></div>"#,
            &[script("alpha", "alpha", "data-lsc-unmount"), script("beta", "beta", "")],
        )),
    );
    // A running alpha gets the mark and no event, then beta, with the same
    // history grant, joins the page: its script waits in a template, which
    // no island's check reads, until the driver adds it. Beta fails as on
    // main, and alpha keeps running.
    let late =
        format!(r#"{apart}<template id="late">{}</template>"#, script("beta", "beta", "data-lsc-history"));
    routes.insert("/earlyrunning".into(), html(page(&late, &[script("alpha", "alpha", "data-lsc-history")])));
    // The mirror: an early-unmounted beta, whose script comes first, has
    // its root inside alpha's: beta marks its script, and alpha fails on
    // the nesting.
    routes.insert(
        "/earlyinner".into(),
        html(page(
            r#"<div id="alpha"><p id="paint">server paint</p><div id="beta"></div></div>"#,
            &[script("beta", "beta", "data-lsc-unmount"), script("alpha", "alpha", "")],
        )),
    );
    // A running alpha, then a beta the page adds unmounted early whose
    // script names alpha's root: beta marks its script, and alpha's root
    // stays `running`.
    let over =
        format!(r#"{apart}<template id="late">{}</template>"#, script("beta", "alpha", "data-lsc-unmount"));
    routes.insert("/earlyover".into(), html(page(&over, &[script("alpha", "alpha", "")])));
    // The same, with history granted to beta's script, then a gamma (beta's
    // module served as gamma's, so a module of its own) with the same grant
    // and a root of its own, added once beta is marked: gamma starts.
    let grant = format!(
        r#"<div id="alpha"></div><div id="gamma"></div><template id="late">{}</template><template id="later">{}</template>"#,
        script("beta", "alpha", "data-lsc-unmount data-lsc-history"),
        script("gamma", "gamma", "data-lsc-history")
    );
    routes.insert("/earlyovergrant".into(), html(page(&grant, &[script("alpha", "alpha", "")])));
    // Alpha over a server's paint, on a page whose channel `close` throws.
    let throws = format!(r#"{THROWS}<div id="alpha"><p id="paint">server paint</p></div>"#);
    routes.insert("/endthrows".into(), html(page(&throws, &[script("alpha", "alpha", "")])));
    routes.insert(
        "/failone".into(),
        html(page(&format!(r#"{LISTENERS}<div id="alpha"></div>"#), &[script("alpha", "alpha", "")])),
    );
    routes.insert(
        "/histories".into(),
        html(page(
            apart,
            &[script("alpha", "alpha", "data-lsc-history"), script("beta", "beta", "data-lsc-history")],
        )),
    );
    // A record the page made under the islands' key before they load:
    // each island keeps its own, and says so once.
    let planted = format!(
        r#"<script nonce="isl4nds0">Object.defineProperty(document, Symbol.for("lsc.islands"), {{ value: {{ brand: "mine" }} }});</script>{apart}"#
    );
    routes.insert(
        "/planted".into(),
        html(page(&planted, &[script("alpha", "alpha", "data-lsc-history"), script("beta", "beta", "")])),
    );
    routes.insert(
        "/badhistory".into(),
        html(page(r#"<div id="alpha"></div>"#, &[script("alpha", "alpha", r#"data-lsc-history="yes""#)])),
    );
    // Sa unmounted while its first open of `lsc-storage` is in flight,
    // beside sb; sa's script comes first, so its open is the first.
    let late = format!(
        r#"{STORES}<script nonce="isl4nds0">globalThis.lscUnmountAt = 'script[src="/sa.mjs"]';</script><div id="sa"></div><div id="sb"></div>"#
    );
    routes.insert(
        "/storagelate".into(),
        html(page(
            &late,
            &[
                script("sa", "sa", r#"data-lsc-storage="isl""#),
                script("sb", "sb", r#"data-lsc-storage="isl""#),
            ],
        )),
    );
    // A page sheet in island pa beside island pb, whose root is slotted
    // into a host element (`shell`) with a shadow root of its own, made
    // through the DOM before the modules load, beside the host's own
    // paragraph.
    let sheets = r#"<div id="pa"></div><div id="shell"><div id="pb"></div></div><p id="hostp">host</p><script nonce="isl4nds0">{ const r = document.getElementById("shell").attachShadow({ mode: "open" }); const p = document.createElement("p"); p.id = "shadowp"; p.textContent = "shadow"; r.append(p, document.createElement("slot")); }</script>"#;
    routes.insert("/pagesheet".into(), html(page(sheets, &[script("pa", "pa", ""), script("pb", "pb", "")])));
    let js = "text/javascript; charset=utf-8";
    routes.insert("/alpha.mjs".into(), Answer { content_type: js, body: alpha });
    routes.insert("/gamma.mjs".into(), Answer { content_type: js, body: beta.clone() });
    routes.insert("/beta.mjs".into(), Answer { content_type: js, body: beta });
    routes.insert("/sa.mjs".into(), Answer { content_type: js, body: sa });
    routes.insert("/sb.mjs".into(), Answer { content_type: js, body: sb });
    routes.insert("/pa.mjs".into(), Answer { content_type: js, body: pa });
    routes.insert("/pb.mjs".into(), Answer { content_type: js, body: pb });
    let port = dom_server::serve(routes, CSP, None);
    let lines = run(&chrome, &dir, &format!("http://127.0.0.1:{port}"))
        .unwrap_or_else(|e| panic!("the islands' pages gave no result: {e}"));
    let line = |k: &str| lines.get(k).unwrap_or_else(|| panic!("no line {k}")).as_str();
    for (k, v) in &lines {
        eprintln!("{k}: {v}");
    }
    assert_eq!(line("two.mounted"), "alpha=running beta=running");
    assert_eq!(line("two.state"), "alpha=alpha 3 beta=beta 1 draft=hi model=draft hi");
    assert_eq!(line("two.push"), "alpha=push ok beta=push refused path=/two/alpha");
    assert_eq!(line("two.back"), "alpha=back /two beta=back none path=/two");
    assert_eq!(line("two.locks"), "o1=hidden beta_open=true o2=hidden focus=body");
    assert_eq!(line("two.escapetwo"), "alpha_open=true beta_open=false o3=hidden");
    assert_eq!(line("two.lockend"), "alpha_open=false o4=none");
    assert_eq!(line("two.escapeprep"), "alpha_open=true focus_in_alpha=true");
    assert_eq!(line("two.escaped"), "alpha_open=false beta=beta 1");
    assert_eq!(line("two.sheetprep"), "sheet_open=true toast_open=true focus=body");
    assert_eq!(line("two.keyheld"), "sheet_open=true beta=beta 1");
    assert_eq!(line("two.sheetshut"), "sheet_open=false toast_open=true focus=body");
    assert_eq!(line("two.keyfree"), "beta=beta 2");
    assert_eq!(line("two.console"), "errors=0");
    assert_eq!(line("one.push"), "beta=push ok");
    assert_eq!(line("planted.planted"), "alpha=running beta=running lines=2");
    assert_eq!(line("corrupt.corrupt"), "alpha_open=false overflow_lines=1 dropped=0 o=hidden");
    assert_eq!(line("corrupt.prep"), "both_open=true focus=body");
    assert_eq!(line("corrupt.escape"), "alpha_open=true beta_open=false");
    assert_eq!(line("fail.prep"), "alpha=failed sheet_open=false focus=body");
    assert_eq!(line("fail.key"), "beta=beta 1");
    assert_eq!(line("unmount.prep"), "live=true channels=1 o=hidden");
    assert_eq!(
        line("unmount.unmount"),
        "host=unmounted paint=server paint kids=1 view=false o=none live=0 channels=0 style=filter: blur(0px); errors=0"
    );
    assert_eq!(line("signout.signout"), "alpha=unmounted beta=failed key=none");
    assert_eq!(
        line("early.early"),
        "alpha=unmounted paint=server paint view=false beta=running pushed=true errors=0"
    );
    assert_eq!(line("earlynoroot.marks"), "script=unmounted errors=0");
    let throws = line("endthrows.unmount");
    assert!(
        throws.starts_with("host=unmounted paint=server paint view=false errors=1 said="),
        "endthrows: {throws}"
    );
    assert!(throws.contains("lsc: a part of the stopped island did not end"), "endthrows: {throws}");
    assert!(throws.contains("the planted close"), "endthrows: {throws}");
    let inner = line("earlyinner.marks");
    assert!(
        inner.starts_with("beta=none script=unmounted alpha=failed errors=1 said="),
        "earlyinner: {inner}"
    );
    assert!(
        inner.contains("this island's root holds the root of another island's script"),
        "earlyinner: {inner}"
    );
    assert_eq!(line("earlyover.marks"), "alpha=running beta=unmounted view=true errors=0");
    assert_eq!(line("earlyovergrant.marks"), "alpha=running beta=unmounted gamma=running errors=0");
    // The end hook sa's open registered after the stop ran at once: sa's
    // connection closed, sb's alone stays open, and sb's storage goes on.
    assert_eq!(
        line("pagesheet.both"),
        "pb_lent=true pa_open=true pb_open=true shell=true hostp=true pb_other=true pa_path=true | shell=false hostp=false pb_other=true pb_open=true | pb_other=false inert=0 errors=0"
    );
    assert_eq!(
        line("pagesheet.order"),
        "both=true | pa_open=true shell=true pb_other=false | shell=false inert=0 errors=0"
    );
    // A contained sheet that locks the page's scroll (`ui.sheet(lock_scroll:
    // true)`): the inline overflow and the islands' shared lock count, with a
    // modal on another island in both close orders and the flag changed in
    // place; with another island's page sheet, which closes first, then
    // last; and given back as its island unmounts or fails.
    assert_eq!(
        line("lockmodal.modal"),
        "none | hidden/1 | hidden/2 | hidden/1 | none/0 | hidden/2 | hidden/1 | none/0 | none/0 open=true focus_kept=true | hidden/1 open=true focus_kept=true | none/0 errors=0"
    );
    assert_eq!(
        line("pagesheet.lock"),
        "hidden/1 pb_other=true pb_modal=false pb_top=false | hidden/2 | hidden/1 pb_open=true | none/0"
    );
    assert_eq!(line("pagesheet.lockorder"), "hidden/2 | hidden/1 pa_open=true | none/0 inert=0 errors=0");
    assert_eq!(
        line("lockfail.fail"),
        "o1=hidden/1 o2=hidden/2 host=failed o3=hidden/1 beta_open=true beta=running o4=none/0"
    );
    assert_eq!(line("lockunmount.unmount"), "o1=hidden/1 host=unmounted o2=none/0 errors=0");
    assert_eq!(line("storagelate.late"), "sa=unmounted opened=2 open=1 sb_goes=true sb=running errors=0");
    let nest = line("earlynest.marks");
    assert!(
        nest.starts_with("alpha=none script=unmounted paint=server paint beta=failed said="),
        "earlynest: {nest}"
    );
    assert!(nest.contains("is inside the root of another island's script"), "earlynest: {nest}");
    let running = line("earlyrunning.marks");
    assert!(running.starts_with("alpha=running beta=failed said="), "earlyrunning: {running}");
    assert!(
        running.contains("data-lsc-history is granted to this island and to another island's script"),
        "earlyrunning: {running}"
    );
    assert_eq!(line("unmounttwo.prep"), "alpha=unmounted beta=running focus=body");
    assert_eq!(line("unmounttwo.key"), "beta=beta 1");
    assert_eq!(line("failone.fail"), "host=failed sheet_open=false view=alpha 0 live=0");
    let failed = |page: &str, alpha: &str, beta: &str, said: &[&str]| {
        let l = line(&format!("{page}.failed"));
        assert!(l.starts_with(&format!("alpha={alpha} beta={beta} roots_unmarked=true ")), "{page}: {l}");
        for s in said {
            assert!(l.contains(s), "{page}: the console does not say {s:?}: {l}");
        }
    };
    failed(
        "nested",
        "failed",
        "failed",
        &[
            "this island's root holds the root of another island's script",
            "this island's root is inside the root of another island's script",
        ],
    );
    failed(
        "sameroot",
        "failed",
        "failed",
        &["this island's root is also the root of another island's script"],
    );
    failed(
        "titles",
        "failed",
        "failed",
        &["data-lsc-title is granted to this island and to another island's script"],
    );
    failed(
        "histories",
        "failed",
        "failed",
        &["data-lsc-history is granted to this island and to another island's script"],
    );
    failed("badhistory", "failed", "none", &["data-lsc-history holds 'yes': it takes no value"]);
}
