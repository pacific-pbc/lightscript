//! M6 U4, the app loop for `dom` views:
//! tests/dom_app/main.dom.lsc, composer.dom.lsc and outbound.dom.lsc,
//! built with `lsc build --target dom`, run through lsc/page's loop in
//! headless Chrome under the host app's CSP and Trusted Types, served over
//! loopback HTTP, with tests/dom_app/driver.js playing the user:
//!
//! 1. a counter, where each click gives one patch list, and keeps the
//!    count with `storage.under("counter")`;
//! 2. a list read with `net.page()`, whose stale read is dropped, and
//!    `dom.links.push`;
//! 3. Back, which `dom.links.next()` brings to the app;
//! 4. a message that ends `main` with an error: the root is marked failed,
//!    keeps its last view and takes no more lists;
//! 5. a page whose script grants `net` no path: `main` does not start,
//!    and the console says why;
//! 6. the composer's races: "hi", Enter, then "x" in one task, where
//!    Enter's keydown has the loop take "hi" first and "x" waits through
//!    the send's reset, with a `net.post`; two fast clicks on an unkeyed
//!    row's button; a radio pick the app refuses; and ArrowDown then
//!    Enter, then ArrowUp then Enter, each pair in one task, on a field
//!    that binds Enter only while an option is active, and ArrowDown then
//!    Enter again with a background task waiting, which takes no step in
//!    the keys' dispatch; and the draft's input event's selection in
//!    bytes, its direction and inputType, through `$pageTake` and
//!    lsc/page's `recordOf`;
//! 7. F27, status.dom.lsc:
//!    the title set and clipped, the page's visibility, online and focus
//!    state and their changes, and desktop notifications against a stand-in
//!    `Notification`: no prompt without a click, one ask a click, text
//!    only, 10 a minute, and a click that brings the tag to the app; and
//!    notify.dom.lsc, whose `main` names `dom.notify`, on a page that
//!    grants no `data-lsc-notify`: it does not start; and F27b:
//!    the title and a notification take text a reply from a
//!    `data-lsc-text-from` path held, or a template the page grants, and
//!    refuse other text, as typed text, without saying it;
//! 8. F25, keys.dom.lsc: attributes of `<html>` set and
//!    removed on the values the page grants, and keys of `localStorage` and
//!    `sessionStorage` outside the page's own, exact and under a prefix,
//!    with every key and value the grant does not name refused, a
//!    `storage.under` narrowing that reaches none, and a prefix's 256 keys;
//!    and parts.dom.lsc, whose `main` names `dom.html`, `storage.local`
//!    and `storage.session`: it runs on a page that grants them, and does
//!    not start on one that lacks a grant or holds a bad one;
//! 9. a page that grants `data-lsc-outbound="*"`: a transparent
//!    link over Send, with what the user typed in a URL for a host the
//!    page does not name, is written with no href, so one click there
//!    leaves for nowhere; a link whose URL a link source's reply held, in
//!    JSON with `\/` and `\u0026`, leaves;
//! 10. F19, copy.dom.lsc: Copy buttons against a stand-in
//!     `navigator.clipboard`: a text a reply from a `data-lsc-text-from`
//!     path held is written inside the click's dispatch, and the button's
//!     `ui.onCopy` message comes back with "copied", or "refused" when the
//!     browser rejects the write, while its `ui.onClick` still comes; typed
//!     text is "sandbox" and writes nothing, and the console says why
//!     without the text; a `data-lsc-clipboard` template is written; a page
//!     without `data-lsc-clipboard` writes nothing ("sandbox"), and a
//!     browser without an async clipboard gives "unsupported"; and
//!     a link a `net.post` reply from
//!     a `data-lsc-text-from-posts` path held is written, one from another
//!     post path, from a `page.send` post or from a failed post is
//!     "sandbox", as is every post's on a page with no text-from-posts,
//!     and a page whose text-from-posts path its `data-lsc-posts` does
//!     not grant does not start; and a row's `ui.onKeyCopy` chord writes
//!     inside the key press and takes the key, the nearest element whose
//!     chord matches writing, and a same-chord `ui.onKey` still gets its
//!     message, while a field, a selection, a held key and another chord
//!     are left alone;
//! 11. F23, leave.dom.lsc: full loads, which the driver
//!     stops and records through the Navigation API's `navigate` event:
//!     `dom.links.load` to a path `data-lsc-loads` names, its query
//!     included, loads, and to an undeclared path or another origin's is
//!     refused; `dom.links.leave` to a URL that a reply to a post to a
//!     `data-lsc-leave-from` path held, on a host `data-lsc-leave-to`
//!     names, loads, and with typed text added, to a host the page does
//!     not name, with a user name, a port or `http:`, or held only by a
//!     read's reply (which F22's store holds for a link) or another
//!     post's, is refused, and the console says why without the URL; once
//!     a load starts, each later load and push is refused until a
//!     `pageshow` from the back/forward cache or a `navigateerror`; a page
//!     without the grants refuses each call, and one whose grant names a
//!     pattern or a host `*`, `data-lsc-leave-to` without
//!     `data-lsc-leave-from`, or a leave-from path its posts do not
//!     grant, does not start.
//! 12. F7,
//!     components.dom.lsc: lsc/ui's components in lsc/page's loop. An
//!     instance's own click redraws it in one list with no view of the
//!     app's, and its out reaches the app; `init`'s read, named reads (only
//!     the newest reply kept), a one-shot timer, a ticker and a poll run as
//!     `ui.Request`s through the app's own loop and `page.run`, and their
//!     replies come back to the instance that asked; a `ui.focus` lands
//!     after the redraw; `ui.cancel` ends the named ticker; and the poller
//!     the app unmounts stops polling the server, each stop reaching the
//!     loop's map of stop channels. A list that stops in the middle, from
//!     the app's render or an instance's own redraw (the driver makes one
//!     insert throw), is drawn again from nothing with the typed text and
//!     every instance's state kept and nothing asked for again
//!     (acceptance 14); a list the membrane refuses drops the focus its
//!     render asked for; and the app's quit ends the loop, which stops the
//!     poller still running, and `main` returns (acceptance 13).
//! 13. media.dom.lsc: `page.media`, subscriptions to CSS media queries
//!     in lsc/page's loop. Each sends its message once as it starts, then
//!     at each change of the browser's own MediaQueryList, which the driver
//!     turns; two tasks on one query share one list, a `change` event that
//!     changes nothing sends nothing, and another query's task sends
//!     nothing for it; once the page unmounts the island, the list's
//!     `change` listener is off and a change reads and sends nothing; in a
//!     browser with no `matchMedia`, every query matches nothing and the
//!     console says so once a query.
//!
//! No page records a CSP violation, and the server sees only the pages'
//! own requests, the declared reads and the driver's. A step that waits
//! for a reply waits on the real clock (the driver's `untilReplied`): the
//! page's clock runs on while lsc/page reads a body. A missing Chrome is
//! fetched, or fails the test (tests/support/chrome.rs).
//!
//! lib/page/page.lsc's `put` copies each field of `Shown`.

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use dom_server::Reply;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_app")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn passes(dir: &Path, args: &[&str]) -> String {
    let out: Output = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The host app's Content Security Policy as a script page gets it (tests/dom_membrane.rs).
const CSP: &str = "default-src 'none'; script-src 'nonce-m6u4n0nce'; style-src 'self' 'nonce-m6u4n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// The page: it records each CSP violation and each console error line
/// before anything else runs, then runs the driver, then loads the module
/// with `@GRANTS@`. Its stylesheet stacks a `.stack`'s `.cell`s in one
/// place, as an overlay does.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>m6 u4</title>
<style nonce="m6u4n0nce">.stack { display: grid } .cell { grid-area: 1 / 1 }</style>
</head>
<body>
<pre id="violations"></pre>
<script nonce="m6u4n0nce">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + " " + e.blockedURI + "\n";
});
globalThis.lscConsole = [];
const lscError = console.error;
console.error = (...a) => {
  globalThis.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
globalThis.lscTestMode = "@MODE@";
</script>
<div id="app">server paint</div>
<pre id="report"></pre>
<script nonce="m6u4n0nce">@DRIVER@</script>
<script type="module" nonce="m6u4n0nce" src="/@MODULE@.mjs" data-lsc-root="app" @GRANTS@></script>
</body>
</html>
"#;

fn answer(content_type: &'static str, body: &[u8]) -> Reply {
    Reply::ok(content_type, body)
}

/// Serves `routes` on a loopback port via `tests/support/dom_server.rs` and
/// logs each path asked for.
fn serve(routes: HashMap<String, Reply>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let routes = Arc::new(routes);
    let log = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::clone(&log);
    let missing = Reply::not_found();
    let port = dom_server::listen(move |req, stream| {
        asked.lock().unwrap().push(req.path.clone());
        // F7's driver asks how many polls, and how many hello reads, the
        // components page has made so far.
        let counted = match req.path.as_str() {
            "/api/c/polls" => Some("/api/c/poll"),
            "/api/c/hellos" => Some("/api/c/hello"),
            _ => None,
        };
        let count = counted.map(|of| {
            let n = asked.lock().unwrap().iter().filter(|p| p.as_str() == of).count();
            Reply::ok("text/plain", n.to_string().into_bytes())
        });
        let found = count.as_ref().unwrap_or_else(|| routes.get(&req.path).unwrap_or(&missing));
        let _ = found.write_to(stream, CSP);
    });
    (port, log)
}

fn element_text<'a>(dom: &'a str, start: &str) -> &'a str {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    &dom[tag_end + 1..close]
}

#[test]
fn a_view_runs_through_lsc_page_s_loop_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the app loop's browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    std::fs::write(dir.join("main.dom.lsc"), include_str!("dom_app/main.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "main.dom.mjs", "main.dom.lsc"]);
    let module = std::fs::read(dir.join("main.dom.mjs")).unwrap();
    std::fs::write(dir.join("composer.dom.lsc"), include_str!("dom_app/composer.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "composer.dom.mjs", "composer.dom.lsc"]);
    let composer = std::fs::read(dir.join("composer.dom.mjs")).unwrap();
    std::fs::write(dir.join("status.dom.lsc"), include_str!("dom_app/status.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "status.dom.mjs", "status.dom.lsc"]);
    let status = std::fs::read(dir.join("status.dom.mjs")).unwrap();
    std::fs::write(dir.join("notify.dom.lsc"), include_str!("dom_app/notify.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "notify.dom.mjs", "notify.dom.lsc"]);
    let notify = std::fs::read(dir.join("notify.dom.mjs")).unwrap();
    std::fs::write(dir.join("keys.dom.lsc"), include_str!("dom_app/keys.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "keys.dom.mjs", "keys.dom.lsc"]);
    let keys = std::fs::read(dir.join("keys.dom.mjs")).unwrap();
    std::fs::write(dir.join("parts.dom.lsc"), include_str!("dom_app/parts.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "parts.dom.mjs", "parts.dom.lsc"]);
    let parts = std::fs::read(dir.join("parts.dom.mjs")).unwrap();
    std::fs::write(dir.join("outbound.dom.lsc"), include_str!("dom_app/outbound.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "outbound.dom.mjs", "outbound.dom.lsc"]);
    let outbound = std::fs::read(dir.join("outbound.dom.mjs")).unwrap();
    std::fs::write(dir.join("copy.dom.lsc"), include_str!("dom_app/copy.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "copy.dom.mjs", "copy.dom.lsc"]);
    let copy = std::fs::read(dir.join("copy.dom.mjs")).unwrap();
    std::fs::write(dir.join("leave.dom.lsc"), include_str!("dom_app/leave.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "leave.dom.mjs", "leave.dom.lsc"]);
    let leave = std::fs::read(dir.join("leave.dom.mjs")).unwrap();
    std::fs::write(dir.join("components.dom.lsc"), include_str!("dom_app/components.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "components.dom.mjs", "components.dom.lsc"]);
    let components = std::fs::read(dir.join("components.dom.mjs")).unwrap();
    std::fs::write(dir.join("media.dom.lsc"), include_str!("dom_app/media.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "media.dom.mjs", "media.dom.lsc"]);
    let media = std::fs::read(dir.join("media.dom.mjs")).unwrap();
    std::fs::write(dir.join("rtc.dom.lsc"), include_str!("dom_app/rtc.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "rtc.dom.mjs", "rtc.dom.lsc"]);
    let rtc = std::fs::read(dir.join("rtc.dom.mjs")).unwrap();
    std::fs::write(dir.join("rtcnogrant.dom.lsc"), include_str!("dom_app/rtcnogrant.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "rtcnogrant.dom.mjs", "rtcnogrant.dom.lsc"]);
    let rtcnogrant = std::fs::read(dir.join("rtcnogrant.dom.mjs")).unwrap();
    std::fs::write(dir.join("rtcdomwhole.dom.lsc"), include_str!("dom_app/rtcdomwhole.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "rtcdomwhole.dom.mjs", "rtcdomwhole.dom.lsc"]);
    let rtcdomwhole = std::fs::read(dir.join("rtcdomwhole.dom.mjs")).unwrap();
    let page = |mode: &str, grants: &str| {
        let module = match mode {
            "composer" => "composer",
            "status" => "status",
            "statusnogrant" => "notify",
            "keys" => "keys",
            "parts" | "partsnohtml" | "partsnokeys" | "partsbad" => "parts",
            "outbound" => "outbound",
            "copy" | "copyposts" | "copynogrant" | "copybare" | "copyunposted" | "textfromnogrant" => "copy",
            "loads" | "loadsbare" | "loadsstar" | "loadshalf" | "loadsstarto" | "loadsunposted" => "leave",
            "components" => "components",
            "media" | "medianone" => "media",
            "rtc" => "rtc",
            "rtcnogrant" | "rtcbadgrant" | "rtcunposted" => "rtcnogrant",
            "rtcdomwhole" => "rtcdomwhole",
            _ => "app",
        };
        PAGE.replace("@MODE@", mode)
            .replace("@MODULE@", module)
            .replace("@DRIVER@", include_str!("dom_app/driver.js"))
            .replace("@GRANTS@", grants)
            .into_bytes()
    };
    // The links grant's two paths are on two lines, the second indented
    // with a tab, as HTML splits an attribute's token list on any of its
    // whitespace: with a split on spaces alone, or on spaces
    // and tabs, `/app/*` would not be granted.
    let grants = "data-lsc-reads=\"/api/app/*\" data-lsc-links=\"/app\n\t/app/*\" data-lsc-storage=\"t\"";
    let mut routes = HashMap::new();
    routes.insert("/app".to_string(), answer("text/html; charset=utf-8", &page("app", grants)));
    routes.insert(
        "/nogrant".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page("nogrant", r#"data-lsc-links="/app /app/*" data-lsc-storage="t""#),
        ),
    );
    routes.insert("/app.mjs".to_string(), answer("text/javascript; charset=utf-8", &module));
    routes.insert("/composer.mjs".to_string(), answer("text/javascript; charset=utf-8", &composer));
    routes.insert(
        "/composer".to_string(),
        answer("text/html; charset=utf-8", &page("composer", r#"data-lsc-posts="/api/send""#)),
    );
    routes.insert("/api/send".to_string(), answer("application/json", b"{}"));
    routes.insert("/status.mjs".to_string(), answer("text/javascript; charset=utf-8", &status));
    routes.insert("/notify.mjs".to_string(), answer("text/javascript; charset=utf-8", &notify));
    // F27b: the texts the status page's title and notifications may
    // show, a sender's name and a text long enough to clip, and one of
    // 5,000 units, kept only for a copy, that the title refuses.
    let texts =
        format!(r#"{{"sender":"Ada Lovelace","long":"{}","huge":"{}"}}"#, "x".repeat(2000), "y".repeat(5000));
    routes.insert("/api/text".to_string(), answer("application/json", texts.as_bytes()));
    routes.insert(
        "/status".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page(
                "status",
                r#"data-lsc-links="/status /status/*" data-lsc-title="(#) status" data-lsc-notify="title #|body #" data-lsc-reads="/api/text" data-lsc-text-from="/api/text" data-lsc-clipboard="Code #""#,
            ),
        ),
    );
    // A malformed data-lsc-text-from on a page that
    // grants no title, notifications or clipboard still stops the module.
    routes.insert(
        "/textfromnogrant".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page("textfromnogrant", r#"data-lsc-reads="/api/copy" data-lsc-text-from="api/nope""#),
        ),
    );
    routes.insert(
        "/statusnogrant".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page("statusnogrant", r#"data-lsc-links="/status /status/*" data-lsc-title"#),
        ),
    );
    // F25: the grants of `<html>`'s attributes and of keys outside
    // the page's own.
    routes.insert("/keys.mjs".to_string(), answer("text/javascript; charset=utf-8", &keys));
    routes.insert("/parts.mjs".to_string(), answer("text/javascript; charset=utf-8", &parts));
    let html = r#"data-lsc-html="data-theme=light,dark data-text-size=sm,md,lg,xl,xxl""#;
    let local = "local:rg.theme local:rg.text-size local:rg.you.*";
    let shared = format!(r#"data-lsc-storage-keys="{local} session:lsc-outbox session:lsc-outbox-live""#);
    let dark = r#"data-lsc-html="data-theme=dark""#;
    let two = r#"data-lsc-storage-keys="local:rg.theme session:lsc-outbox-live""#;
    let bad = r#"data-lsc-storage-keys="local:rg.theme local:lsc:t:n""#;
    let key_pages = [
        ("keys", format!(r#"data-lsc-storage="t" {html} {shared}"#)),
        ("parts", format!("{dark} {two}")),
        ("partsnohtml", two.to_string()),
        ("partsnokeys", dark.to_string()),
        ("partsbad", format!("{dark} {bad}")),
    ];
    for (mode, grants) in &key_pages {
        routes.insert(format!("/{mode}"), answer("text/html; charset=utf-8", &page(mode, grants)));
    }
    routes.insert("/outbound.mjs".to_string(), answer("text/javascript; charset=utf-8", &outbound));
    routes.insert(
        "/outbound".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page(
                "outbound",
                r#"data-lsc-reads="/api/links" data-lsc-outbound="*" data-lsc-outbound-from="/api/links""#,
            ),
        ),
    );
    // The link, as a JSON encoder that escapes `/` and `&` writes it.
    routes.insert(
        "/api/links".to_string(),
        answer("application/json", br#"{"next":"https:\/\/elsewhere.test\/doc?id=7\u0026s=1"}"#),
    );
    // F19: Copy buttons, with and without the page's clipboard grant,
    // and in a browser with no async clipboard.
    routes.insert("/copy.mjs".to_string(), answer("text/javascript; charset=utf-8", &copy));
    // `old` comes first, then the two copied, then 30 fillers: 33 texts of over
    // 4,096 units, one more than the membrane keeps for a copy, so `old` is gone.
    let fillers: Vec<String> = (0..30).map(|i| format!("\"{i:02}{}\"", "f".repeat(4100))).collect();
    let address = format!(
        r#"{{"old":"{}","address":"fwd-7@in.readygo.test","long":"{}","max":"{}","fill":[{}]}}"#,
        "o".repeat(4100),
        "a".repeat(5000),
        "c".repeat(65536),
        fillers.join(",")
    );
    routes.insert("/api/copy".to_string(), answer("application/json", address.as_bytes()));
    // A claim link a post's reply
    // holds, from a path `data-lsc-text-from-posts` names, and one from a
    // post path it does not name, as a reply that echoes would be; a
    // `page.send` post's reply and a failed post's, from paths it names,
    // which are never read for text; and a page that names none.
    let claim = br#"{"url":"https:\/\/rg.test\/c\/abc123"}"#;
    routes.insert("/api/claim".to_string(), answer("application/json", claim));
    let echo = br#"{"url":"https://rg.test/c/echoed"}"#;
    routes.insert("/api/echo".to_string(), answer("application/json", echo));
    let sent = br#"{"url":"https://rg.test/c/sent"}"#;
    routes.insert("/api/sent".to_string(), answer("application/json", sent));
    routes.insert(
        "/api/failed".to_string(),
        Reply::status(
            "500 Internal Server Error",
            "application/json",
            br#"{"url":"https://rg.test/c/failed"}"#.as_slice(),
        ),
    );
    let posts = "/api/claim /api/echo /api/sent /api/failed";
    let copies = format!(
        r#"data-lsc-reads="/api/copy" data-lsc-posts="{posts}" data-lsc-text-from="/api/copy" data-lsc-text-from-posts="/api/claim /api/sent /api/failed" data-lsc-clipboard="Code #""#
    );
    let copy_posts = format!(
        r#"data-lsc-reads="/api/copy" data-lsc-posts="{posts}" data-lsc-text-from="/api/copy" data-lsc-clipboard="Code #""#
    );
    let copy_pages = [
        ("copy", copies.as_str()),
        ("copyposts", copy_posts.as_str()),
        ("copynogrant", r#"data-lsc-reads="/api/copy""#),
        ("copybare", copies.as_str()),
        (
            "copyunposted",
            r#"data-lsc-reads="/api/copy" data-lsc-posts="/api/echo" data-lsc-text-from-posts="/api/claim" data-lsc-clipboard="""#,
        ),
    ];
    for (mode, grants) in copy_pages {
        routes.insert(format!("/{mode}"), answer("text/html; charset=utf-8", &page(mode, grants)));
    }
    // F23: full loads. The reconnect's reply names the identity
    // provider's page, as a JSON encoder that escapes `/` and `&` writes
    // it, another host's, and three that only look like the provider's (a
    // user name before another host, a port written `0443`, and `http:`);
    // a read's reply and another post's each name a page on the
    // provider's host too. The read is also a link source (F22), so its
    // URL is one a link may name, and still no leave's.
    routes.insert("/leave.mjs".to_string(), answer("text/javascript; charset=utf-8", &leave));
    let reconnect = br#"{"url":"https:\/\/accounts.example.test\/auth?client=rg\u0026state=s1","help":"https:\/\/other.test\/consent?x=1","userinfo":"https:\/\/accounts.example.test@other.test\/x","port":"https:\/\/accounts.example.test:0443\/x","plain":"http:\/\/accounts.example.test\/x"}"#;
    routes.insert("/api/reconnect".to_string(), answer("application/json", reconnect));
    let read = br#"{"url":"https:\/\/accounts.example.test\/read"}"#;
    routes.insert("/api/read".to_string(), answer("application/json", read));
    let other = br#"{"url":"https:\/\/accounts.example.test\/other"}"#;
    routes.insert("/api/other".to_string(), answer("application/json", other));
    let net = r#"data-lsc-reads="/api/read" data-lsc-posts="/api/reconnect /api/other" data-lsc-outbound="*" data-lsc-outbound-from="/api/read""#;
    let leaves = r#"data-lsc-leave-from="/api/reconnect" data-lsc-leave-to="accounts.example.test""#;
    let load_pages = [
        (
            "loads",
            format!(r#"{net} data-lsc-loads="/signin /signin?next=/you" data-lsc-links="/you" {leaves}"#),
        ),
        ("loadsbare", net.to_string()),
        ("loadsstar", format!(r#"{net} data-lsc-loads="/signin/*""#)),
        ("loadshalf", format!(r#"{net} data-lsc-leave-to="accounts.example.test""#)),
        ("loadsstarto", format!(r#"{net} data-lsc-leave-from="/api/reconnect" data-lsc-leave-to="*""#)),
        (
            "loadsunposted",
            format!(r#"{net} data-lsc-leave-from="/api/grants" data-lsc-leave-to="accounts.example.test""#),
        ),
    ];
    for (mode, grants) in &load_pages {
        routes.insert(format!("/{mode}"), answer("text/html; charset=utf-8", &page(mode, grants)));
    }
    // F7: components in the loop. `slow` answers late, so the named read
    // that replaced it has answered first.
    routes.insert("/components.mjs".to_string(), answer("text/javascript; charset=utf-8", &components));
    routes.insert(
        "/components".to_string(),
        answer("text/html; charset=utf-8", &page("components", r#"data-lsc-reads="/api/c/*""#)),
    );
    routes.insert("/api/c/hello".to_string(), answer("text/plain", b"hello"));
    routes.insert("/api/c/slow".to_string(), answer("text/plain", b"slow").delay(Duration::from_millis(400)));
    routes.insert("/api/c/fast".to_string(), answer("text/plain", b"fast"));
    routes.insert("/api/c/poll".to_string(), answer("text/plain", b"p"));
    routes.insert(
        "/api/app/a".to_string(),
        answer("application/json", b"a1,a2,a3").delay(Duration::from_millis(400)),
    );
    routes.insert("/api/app/b".to_string(), answer("application/json", b"b1,b2"));
    // page.media: a page that names no grant beyond its root.
    routes.insert("/media.mjs".to_string(), answer("text/javascript; charset=utf-8", &media));
    for mode in ["media", "medianone"] {
        routes.insert(format!("/{mode}"), answer("text/html; charset=utf-8", &page(mode, "")));
    }
    // dom.rtc: WebRTC, mic and remote audio, gated on data-lsc-rtc (pinned to data-lsc-posts).
    routes.insert("/rtc.mjs".to_string(), answer("text/javascript; charset=utf-8", &rtc));
    routes.insert("/rtcnogrant.mjs".to_string(), answer("text/javascript; charset=utf-8", &rtcnogrant));
    routes.insert("/rtcdomwhole.mjs".to_string(), answer("text/javascript; charset=utf-8", &rtcdomwhole));
    routes.insert("/rtc/sdp".to_string(), answer("application/sdp", b"v=0\r\na=answer-ok\r\n"));
    routes.insert(
        "/rtc/sdp-json".to_string(),
        answer("application/json", br#"{"sdp":"v=0\r\na=answer-json\r\n"}"#),
    );
    routes.insert("/rtc/other".to_string(), answer("application/sdp", b"v=0\r\na=unpinned\r\n"));
    routes.insert(
        "/rtc".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page(
                "rtc",
                r#"data-lsc-posts="/rtc/sdp /rtc/sdp-json /rtc/other" data-lsc-rtc="/rtc/sdp /rtc/sdp-json""#,
            ),
        ),
    );
    routes.insert(
        "/rtcnogrant".to_string(),
        answer("text/html; charset=utf-8", &page("rtcnogrant", r#"data-lsc-posts="/rtc/sdp""#)),
    );
    routes.insert(
        "/rtcbadgrant".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page("rtcbadgrant", r#"data-lsc-posts="/rtc/sdp" data-lsc-rtc="""#),
        ),
    );
    routes.insert(
        "/rtcunposted".to_string(),
        answer(
            "text/html; charset=utf-8",
            &page("rtcunposted", r#"data-lsc-posts="/rtc/sdp" data-lsc-rtc="/rtc/unposted""#),
        ),
    );
    routes.insert("/rtcdomwhole".to_string(), answer("text/html; charset=utf-8", &page("rtcdomwhole", "")));
    // The driver's `pause`: 20 ms of the real clock, while the page's
    // clock stands still, for a step that waits for a reply's body.
    routes.insert("/pause".to_string(), answer("text/plain", b"ok").delay(Duration::from_millis(20)));
    let (port, log) = serve(routes);

    let mut failures = Vec::new();
    for (mode, path) in [
        ("app", "/app"),
        ("nogrant", "/nogrant"),
        ("composer", "/composer"),
        ("status", "/status"),
        ("statusnogrant", "/statusnogrant"),
        ("keys", "/keys"),
        ("parts", "/parts"),
        ("partsnohtml", "/partsnohtml"),
        ("partsnokeys", "/partsnokeys"),
        ("partsbad", "/partsbad"),
        ("textfromnogrant", "/textfromnogrant"),
        ("outbound", "/outbound"),
        ("copy", "/copy"),
        ("copyposts", "/copyposts"),
        ("copynogrant", "/copynogrant"),
        ("copybare", "/copybare"),
        ("copyunposted", "/copyunposted"),
        ("loads", "/loads"),
        ("loadsbare", "/loadsbare"),
        ("loadsstar", "/loadsstar"),
        ("loadshalf", "/loadshalf"),
        ("loadsstarto", "/loadsstarto"),
        ("loadsunposted", "/loadsunposted"),
        ("components", "/components"),
        ("media", "/media"),
        ("medianone", "/medianone"),
        ("rtc", "/rtc"),
        ("rtcnogrant", "/rtcnogrant"),
        ("rtcbadgrant", "/rtcbadgrant"),
        ("rtcunposted", "/rtcunposted"),
        ("rtcdomwhole", "/rtcdomwhole"),
    ] {
        let profile = dir.join(format!("chrome-{mode}"));
        std::fs::create_dir_all(&profile).unwrap();
        let out = chrome::run_url(&chrome, &profile, &format!("http://127.0.0.1:{port}{path}"));
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            dom.contains("</html>"),
            "{mode}: Chrome ({:?}) dumped no DOM:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let report = element_text(&dom, "<pre id=\"report\"");
        let mut checks = 0;
        let mut done = false;
        for line in report.lines() {
            if line == "done" {
                done = true;
            } else if line.ends_with(": ok") {
                checks += 1;
            } else {
                failures.push(format!("{mode}: {line}"));
            }
        }
        eprintln!("{mode}: {checks} checks passed");
        // A driver that ran fewer checks than it has proves less than it says.
        let want = match mode {
            "app" => 19,
            "nogrant" | "statusnogrant" => 3,
            "status" => 26,
            "keys" => 10,
            "parts" => 2,
            "partsnohtml" | "partsnokeys" | "partsbad" | "textfromnogrant" => 3,
            "outbound" => 8,
            "copy" | "copyposts" => 37,
            "copynogrant" => 5,
            "copyunposted" => 3,
            "copybare" => 3,
            "loads" => 22,
            "loadsbare" | "loadsstar" | "loadshalf" | "loadsstarto" | "loadsunposted" => 3,
            "components" => 34,
            "media" => 12,
            "medianone" => 3,
            "rtc" => 25,
            "rtcnogrant" | "rtcbadgrant" | "rtcunposted" | "rtcdomwhole" => 3,
            "composer" => 24,
            _ => 9,
        };
        if done && checks != want {
            failures.push(format!("{mode}: {checks} checks passed, and the driver has {want}:\n{report}"));
        }
        if !done {
            failures.push(format!("{mode}: the driver did not finish:\n{report}\n{dom}"));
        }
        let violations = element_text(&dom, "<pre id=\"violations\"");
        if !violations.is_empty() {
            failures.push(format!("{mode}: CSP violations:\n{violations}"));
        }
    }
    let asked = log.lock().unwrap().clone();
    let known = [
        "/app",
        "/nogrant",
        "/composer",
        "/app.mjs",
        "/composer.mjs",
        "/outbound",
        "/outbound.mjs",
        "/api/links",
        "/api/app/a",
        "/api/app/b",
        "/api/send",
        "/status",
        "/statusnogrant",
        "/status.mjs",
        "/notify.mjs",
        "/api/text",
        "/keys",
        "/parts",
        "/partsnohtml",
        "/partsnokeys",
        "/partsbad",
        "/textfromnogrant",
        "/keys.mjs",
        "/parts.mjs",
        "/copy",
        "/copynogrant",
        "/copybare",
        "/copyunposted",
        "/copyposts",
        "/copy.mjs",
        "/api/copy",
        "/api/claim",
        "/api/echo",
        "/api/sent",
        "/api/failed",
        "/loads",
        "/loadsbare",
        "/loadsstar",
        "/loadshalf",
        "/loadsstarto",
        "/loadsunposted",
        "/leave.mjs",
        "/api/read",
        "/api/reconnect",
        "/api/other",
        "/components",
        "/components.mjs",
        "/api/c/hello",
        "/api/c/slow",
        "/api/c/fast",
        "/api/c/poll",
        "/api/c/polls",
        "/api/c/hellos",
        "/media",
        "/medianone",
        "/media.mjs",
        "/rtc",
        "/rtcnogrant",
        "/rtcbadgrant",
        "/rtcunposted",
        "/rtcdomwhole",
        "/rtc.mjs",
        "/rtcnogrant.mjs",
        "/rtcdomwhole.mjs",
        "/rtc/sdp",
        "/rtc/sdp-json",
        "/rtc/other",
        "/pause",
        "/favicon.ico",
    ];
    for path in &asked {
        if !known.contains(&path.as_str()) {
            failures.push(format!("the server was asked for {path}, which no page names"));
        }
    }
    let mut reads = vec!["/api/app/a", "/api/app/b", "/api/text", "/api/copy"];
    // F23's (a post to each of the last two).
    reads.extend(["/api/read", "/api/reconnect", "/api/other"]);
    // The posts of a claim link.
    reads.extend(["/api/claim", "/api/echo", "/api/sent", "/api/failed"]);
    // F7's, each a component's request that the app's loop ran.
    reads.extend(["/api/c/hello", "/api/c/slow", "/api/c/fast", "/api/c/poll"]);
    // dom.rtc's pinned and unpinned SDP posts.
    reads.extend(["/rtc/sdp", "/rtc/sdp-json", "/rtc/other"]);
    for path in reads {
        if !asked.iter().any(|p| p == path) {
            failures.push(format!("the app never read {path}"));
        }
    }
    assert!(failures.is_empty(), "{}\n\nrequests: {asked:?}", failures.join("\n"));
}

/// Real headless-Chrome WebRTC test with ZERO JS stand-ins or prototype
/// overrides: exercises Chrome's native `RTCPeerConnection`, `getUserMedia`
/// (with `--use-fake-device-for-media-stream` and `--use-fake-ui-for-media-stream`),
/// real loopback ICE gathering, `data-lsc-rtc` `net.post` SDP pinning,
/// `RTCTrackEvent` remote `<audio>` playback, and `RTCDataChannel` text + binary
/// message delivery on the real clock over CDP.
#[test]
fn a_dom_rtc_page_connects_a_real_peer_connection_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        return;
    };
    let dir = scratch("rtc-real");
    std::fs::write(dir.join("rtcreal.dom.lsc"), include_str!("dom_app/rtcreal.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "rtcreal.dom.mjs", "rtcreal.dom.lsc"]);
    let module = Arc::new(std::fs::read(dir.join("rtcreal.dom.mjs")).unwrap());
    let html = Arc::new(
        PAGE.replace("@MODE@", "rtcreal")
            .replace("@MODULE@", "rtcreal")
            .replace("@DRIVER@", include_str!("dom_app/driver.js"))
            .replace("@GRANTS@", r#"data-lsc-posts="/rtc/real-sdp" data-lsc-rtc="/rtc/real-sdp""#)
            .into_bytes(),
    );
    #[derive(Default)]
    struct SdpRelay {
        offer: Option<Vec<u8>>,
        answer: Option<Vec<u8>>,
    }
    let relay = Arc::new((Mutex::new(SdpRelay::default()), Condvar::new()));
    let port = {
        let module = Arc::clone(&module);
        let html = Arc::clone(&html);
        let relay = Arc::clone(&relay);
        dom_server::listen(move |req, stream| {
            let reply = match req.path.as_str() {
                "/rtcreal" => Reply::ok("text/html; charset=utf-8", html.as_slice()),
                "/rtcreal.mjs" => Reply::ok("text/javascript; charset=utf-8", module.as_slice()),
                "/rtc/real-sdp" => {
                    let (lock, cvar) = &*relay;
                    let mut state = lock.lock().unwrap();
                    state.offer = Some(req.body);
                    cvar.notify_all();
                    let deadline = Instant::now() + Duration::from_secs(20);
                    while state.answer.is_none() {
                        let left = deadline.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        let (next, _) = cvar.wait_timeout(state, left).unwrap();
                        state = next;
                    }
                    match state.answer.clone() {
                        Some(ans) => Reply::ok("application/sdp", ans),
                        None => Reply::status("504 Gateway Timeout", "text/plain", b"no answer".to_vec()),
                    }
                }
                "/rtc/real-offer" => {
                    let (lock, cvar) = &*relay;
                    let mut state = lock.lock().unwrap();
                    let deadline = Instant::now() + Duration::from_secs(20);
                    while state.offer.is_none() {
                        let left = deadline.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        let (next, _) = cvar.wait_timeout(state, left).unwrap();
                        state = next;
                    }
                    match state.offer.clone() {
                        Some(off) => Reply::ok("application/sdp", off),
                        None => Reply::status("504 Gateway Timeout", "text/plain", b"no offer".to_vec()),
                    }
                }
                "/rtc/real-answer" => {
                    let (lock, cvar) = &*relay;
                    let mut state = lock.lock().unwrap();
                    state.answer = Some(req.body);
                    cvar.notify_all();
                    Reply::ok("text/plain", b"ok")
                }
                _ => Reply::not_found(),
            };
            let _ = reply.write_to(stream, CSP);
        })
    };
    let url = format!("http://127.0.0.1:{port}/rtcreal");
    let deadline = Instant::now() + Duration::from_secs(90);
    // `--allow-loopback-in-peer-connection` adds 127.0.0.1 / ::1 to Chrome's
    // ICE network list so two local RTCPeerConnections connect over loopback
    // even on CI hosts whose egress guard (`ci_pr_guard`) rejects RFC1918 and
    // tailnet destination IPs.
    let extra = [
        "--use-fake-device-for-media-stream",
        "--use-fake-ui-for-media-stream",
        "--autoplay-policy=no-user-gesture-required",
        "--allow-loopback-in-peer-connection",
    ];
    let ((report, violations), stderr) = cdp::Cdp::run_with_args(&chrome, &dir, deadline, &extra, |cdp| {
        let session = cdp.open(&url)?;
        let done = cdp.call(
            Some(&session),
            "Runtime.evaluate",
            r#"{"expression":"window.lscDone","awaitPromise":true,"returnByValue":true}"#,
        )?;
        let report = cdp::string_value(&done)?;
        let viol = cdp.call(
            Some(&session),
            "Runtime.evaluate",
            r#"{"expression":"document.getElementById('violations').textContent","returnByValue":true}"#,
        )?;
        let violations = cdp::string_value(&viol)?;
        Ok((report, violations))
    })
    .unwrap_or_else(|why| panic!("rtcreal failed: {why}"));
    let mut checks = 0;
    let mut done = false;
    let mut failures = Vec::new();
    for line in report.lines() {
        if line == "done" {
            done = true;
        } else if line.ends_with(": ok") {
            checks += 1;
        } else {
            failures.push(line.to_string());
        }
    }
    eprintln!("rtcreal: {checks} checks passed");
    if done && checks != 8 {
        failures.push(format!("rtcreal: {checks} checks passed, expected 8:\n{report}"));
    }
    if !done {
        failures.push(format!("rtcreal: driver did not finish:\n{report}"));
    }
    if !violations.is_empty() {
        failures.push(format!("rtcreal: CSP violations:\n{violations}"));
    }
    assert!(failures.is_empty(), "{}\n\nreport:\n{report}\n\nstderr:\n{stderr}", failures.join("\n"));
}

fn refuses(dir: &Path, args: &[&str], expected: &str) {
    let out: Output = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "lsc {} passed, and should refuse:\n{text}", args.join(" "));
    assert!(text.contains(expected), "lsc {}: no {expected:?} in:\n{text}", args.join(" "));
}

/// `page.media`'s query is a string literal, or a constant whose value is
/// one, in each call, labeled or not: the checker refuses one built as the
/// program runs, a helper's parameter passed on included, so a page asks
/// only the media queries its source names (typer_operations.lsc,
/// `mediaQueryCheck`). `dom.media` itself is lsc/page's alone.
#[test]
fn page_media_takes_only_a_literal_query() {
    let dir = scratch("media-literal");
    let program = |before: &str, call: &str| {
        format!(
            "import lsc/page\n\nstruct Wide:\n  n: int\n\nconst WIDE = \"(min-width: 64rem)\"\n{before}\nfn main[dom, task]():\n  s: page.Screen<Wide> = page.screen(8)\n  tasks.all:\n    task page.listen(s)\n    {call}\n"
        )
    };
    let message = "`page.media`'s query is a string literal";
    let helper =
        "\nfn follow[dom](s: page.Screen<Wide>, query: str):\n  await page.media(s, query, Wide(n: 0))\n";
    let cases = [
        ("literal", program("", "task page.media(s, \"(min-width: 64rem)\", Wide(n: 0))"), None),
        ("constant", program("", "task page.media(s, WIDE, Wide(n: 0))"), None),
        ("labeled", program("", "task page.media(s, msg: Wide(n: 0), query: \"(min-width: 64rem)\")"), None),
        ("computed", program("", "task page.media(s, f'${WIDE} and (hover)', Wide(n: 0))"), Some(message)),
        (
            "labeledcomputed",
            program("", "task page.media(s, query: f'(min-width: ${64}rem)', msg: Wide(n: 0))"),
            Some(message),
        ),
        ("helper", program(helper, "task follow(s, \"(min-width: 64rem)\")"), Some(message)),
        (
            "raw",
            program("", "task page.media(s, WIDE, Wide(n: dom.media(WIDE, -1)))"),
            Some("`dom.media` is lsc/page's, and `"),
        ),
    ];
    for (name, source, refused) in &cases {
        let file = format!("{name}.dom.lsc");
        std::fs::write(dir.join(&file), source).unwrap();
        match refused {
            None => {
                passes(&dir, &["check", &file]);
            }
            Some(expected) => refuses(&dir, &["check", &file], expected),
        }
    }
}

/// What only the browser calls:
/// a page keeps only the runtime its code reaches, and the browser reaches
/// some of the loop's and the membrane's functions only through a listener
/// the runtime registers (popstate, resize and scroll, the root's and the
/// document's events, a fetch's promises) or the module script's
/// `data-lsc-*` grants it reads at load. Each is named where it is
/// registered or read, so the shake keeps it with that code; if a page
/// that runs lsc/page's loop ever drops one, the browser calls nothing
/// there, and this fails first. The outbound state (`$mFrom`, the
/// paths data-lsc-outbound-from grants; `$mSeen` and `$mSeenSlots`, the
/// URLs their replies held; `$mProse`, the marks that end one in prose)
/// is read only when the grants are read and a reply comes back, so it
/// is held to the same.
#[test]
fn a_shaken_page_keeps_what_only_the_browser_calls() {
    const BROWSER_CALLS: [&str; 20] = [
        "$linksPopped",
        "$pageCatchUp",
        "$mPlaceAll",
        "$mHandle",
        "$mOnEscape",
        "$mOnPress",
        "$mOnRelease",
        "$mThen",
        "$pageFetched",
        "$pageReply",
        "$grantRoots",
        "$mReadGrants",
        "$mFrom",
        "$mSeen",
        "$mSeenSlots",
        "$mProse",
        "$mSee",
        "$mSawReply",
        "$mHostOf",
        "$mNamed",
    ];
    let declares = |module: &str, name: &str| {
        ["function ", "const ", "let "].iter().any(|form| {
            module.contains(&format!("{form}{name}(")) || module.contains(&format!("{form}{name} ="))
        })
    };
    let runtime_source = include_str!("../compiler/lsc/carried/jsgen-runtime-dom.js");
    let at = runtime_source.find("// The membrane (M6 U2").expect("the membrane's header");
    let membrane: Vec<&str> = runtime_source[at..].lines().filter_map(declared_on).collect();
    let dir = scratch("shaken");
    for (name, source) in [
        ("main", include_str!("dom_app/main.dom.lsc")),
        ("composer", include_str!("dom_app/composer.dom.lsc")),
        ("outbound", include_str!("dom_app/outbound.dom.lsc")),
    ] {
        std::fs::write(dir.join(format!("{name}.dom.lsc")), source).unwrap();
        let out = format!("{name}.dom.mjs");
        passes(&dir, &["build", "--target", "dom", "-o", &out, &format!("{name}.dom.lsc")]);
        let module = std::fs::read_to_string(dir.join(&out)).unwrap();
        let dropped: Vec<&str> = BROWSER_CALLS.iter().copied().filter(|f| !declares(&module, f)).collect();
        assert!(
            dropped.is_empty(),
            "{name}.dom.lsc's shaken page dropped what the browser calls: {dropped:?}"
        );
        // A page that runs lsc/page's loop keeps the whole membrane but
        // `$domTake`, which only tests' drivers call (lsc/page reads the
        // queue with `$pageTake`), and `$mFreeze`, which only it uses
        // (tests/dom_membrane.rs holds the membrane to its other roots).
        let runtime = &module[..module.find("\n// --- runtime ready ---\n").expect("the ready marker")];
        let kept: std::collections::HashSet<&str> = runtime.lines().filter_map(declared_on).collect();
        let dropped: Vec<&str> = membrane.iter().copied().filter(|d| !kept.contains(d)).collect();
        assert_eq!(
            dropped,
            ["$mFreeze", "$domTake"],
            "{name}.dom.lsc's shaken page dropped from the membrane"
        );
    }
}

/// lib/page/page.lsc's `put`, which makes the loop's `Shown` what a list
/// `next` drew, copies each field of `Shown`: LightScript assigns a `mut`
/// parameter one field at a time, never whole, so a field added to
/// `Shown` and not to `put` would keep its old value with no error.
#[test]
fn page_put_copies_every_field_of_shown() {
    // Comments and `'''` docstrings are blanked (`mask_comments`, which
    // stops the test on what it can't read), so a field's docstring names
    // no field.
    let source = &code_mask::mask_comments(include_str!("../lib/page/page.lsc"));
    let block = |head: &str| -> Vec<&str> {
        indented_block(source, head).unwrap_or_else(|| panic!("lib/page/page.lsc has no {head:?}"))
    };
    let fields: Vec<&str> = block("\npub struct Shown<M>:")
        .into_iter()
        .filter_map(|line| line.trim_start_matches("mut ").split_once(':').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    assert!(fields.len() >= 5, "found only these fields of `Shown`: {fields:?}");
    let body = block("\nfn put<M>(mut shown: Shown<M>, after: Shown<M>):");
    for field in &fields {
        let copy = format!("now shown.{field} = ");
        assert!(
            body.iter().any(|line| line.starts_with(&copy)),
            "lib/page/page.lsc's `put` does not copy `Shown`'s field `{field}`: add `now shown.{field} = after.{field}`"
        );
    }
}

/// The lines indented two spaces (and no more) below the line that ends
/// with `head` in `source`, trimmed, up to the next line at column 0. A
/// blank line, as a blanked comment or docstring line is, is read as blank
/// before its indent is, so it neither ends the block nor is an entry.
fn indented_block<'a>(source: &'a str, head: &str) -> Option<Vec<&'a str>> {
    let at = source.find(head)?;
    Some(
        source[at + head.len()..]
            .lines()
            .skip(1)
            .take_while(|line| line.trim().is_empty() || line.starts_with("  "))
            .filter(|line| !line.trim().is_empty() && line.starts_with("  ") && !line.starts_with("   "))
            .map(str::trim)
            .collect(),
    )
}

#[test]
fn indented_block_reads_blank_lines_as_blank() {
    // A blanked comment line of two spaces, and one of one space, between
    // the entries.
    let source = "\nstruct S:\n  a: int\n  \n \n  b: int\n    deeper\nfn f():\n";
    assert_eq!(indented_block(source, "\nstruct S:"), Some(vec!["a: int", "b: int"]));
}

/// The name a runtime line declares at the top level, as
/// tests/dom_membrane.rs reads it.
fn declared_on(line: &str) -> Option<&str> {
    let rest = ["function ", "function* ", "async function ", "const ", "let "]
        .iter()
        .find_map(|start| line.strip_prefix(start))?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}
