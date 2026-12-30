//! Offline (docs/j1-js-backend.md, "Offline"): a page module is its
//! scope's service worker, so an lsc/page page opens offline.
//!
//! Pages a, b and c (tests/dom_offline/*.dom.lsc), built with
//! `lsc build --target dom` and served over loopback HTTP under the host
//! app's CSP plus `worker-src 'self'`, `frame-src 'self'` and
//! `trusted-types lsc-offline` (in place of `'none'`), run in one
//! headless Chrome after another on one profile, so the worker, its caches
//! and `storage` carry from run to run. tests/dom_offline/driver.js writes
//! what each page saw. In order:
//!
//! 1. Online, page a: it draws, counts one visit in `storage`, reads its
//!    declared path, and a.dom.mjs, named by every page's
//!    `data-lsc-offline-worker`, comes to control it, with the shell's and
//!    the saved pages' caches.
//! 2. Online, page b, a second module with the same grant: no second
//!    registration, and no console line saying the grants differ. Then
//!    two modules with that grant on one page, under Trusted Types: the
//!    second leaves the registration to the first, with no violation;
//!    and a second module with another grant registers none, with one
//!    line.
//! 3. Offline (the server drops every connection): both pages draw from
//!    the worker's caches; page a counts its second visit and its read
//!    fails, since the worker never answers a `net` read.
//! 4. Online, page c, with page w in a frame: c's post gets a reply marked
//!    `LSC-Signed-Out: 1`; c draws the reply, its `storage.set` after it
//!    is refused, and w, in the frame, writing to `storage` every 50 ms,
//!    fails its root on the word from c and leaves no write behind.
//! 5. Offline, page a: the saved page is gone, so it does not draw.
//! 6. Online, page a: its visit count starts again, `storage` cleared.
//! 7. Online, a page under the scope with no grant at all: the worker
//!    stays.
//! 8. Online, a page whose script says `data-lsc-offline="off"`: the
//!    worker is unregistered, its caches are gone, and one console line
//!    says so.
//!
//! A second test, `storage` on IndexedDB:
//! big.dom.lsc stores 3 Mi in `storage`, now IndexedDB, and reads it
//! back on the next load; a value over 4 Mi units is refused; a key the
//! page held in `localStorage` before is read after the move, and one an
//! old tab writes to `localStorage` after the move is read at the next
//! load; a `lsc!signed-out` key left by the runtime before empties the
//! database and stops the move; a page holding the database fails its
//! root on another page's `Clear-Site-Data: "storage"`; the units cap,
//! with the move's unit count at the exact boundary, and the 4,096-key
//! cap, its keys moved in from `localStorage`; a page that unmounts its
//! island, or that signed itself out and then unmounts it, closes the
//! database before another context deletes it; and a page holding the
//! database closes it when another context opens version 2. A third test
//! holds the worker's limits.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use dom_server::Reply;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_offline")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build(dir: &Path, name: &str, source: &str) -> Vec<u8> {
    std::fs::write(dir.join(format!("{name}.dom.lsc")), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "--target", "dom", "-o", &format!("{name}.dom.mjs"), &format!("{name}.dom.lsc")])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc build {name} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(dir.join(format!("{name}.dom.mjs"))).unwrap()
}

/// The host app's CSP (tests/dom_app.rs), with the worker and the frame
/// the page's own origin serves, and the `lsc-offline` Trusted Types
/// policy the runtime registers the worker through.
const CSP: &str = "default-src 'none'; script-src 'nonce-n0nce'; style-src 'self' 'nonce-n0nce'; img-src blob: data:; connect-src 'self'; worker-src 'self'; frame-src 'self'; require-trusted-types-for 'script'; trusted-types lsc-offline";

/// Every page under the scope carries the same grant, so all of them
/// register one worker.
const OFFLINE: &str = r#"data-lsc-offline="/" data-lsc-offline-worker="/a.dom.mjs" data-lsc-offline-shell="/a.dom.mjs /b.dom.mjs /c.dom.mjs" data-lsc-offline-pages="/a /b""#;

const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>offline</title>
</head>
<body>
<script nonce="n0nce">
globalThis.lscConsole = [];
globalThis.lscViolations = [];
// What the runtime asks of the Cache API and the channel, in order, for
// a failure's report: wrapped before the module captures them.
globalThis.lscTrace = [];
// The driver closes its own connections through the unwrapped close, so
// the trace holds the runtime's calls alone.
globalThis.lscClose = IDBDatabase.prototype.close;
for (const [proto, names] of [[CacheStorage.prototype, ["keys", "delete"]], [BroadcastChannel.prototype, ["postMessage"]], [IDBDatabase.prototype, ["close"]]]) {
  for (const name of names) {
    const f = proto[name];
    proto[name] = function (...a) {
      globalThis.lscTrace.push(name + " " + String(a[0] === undefined ? "" : a[0]).slice(0, 40));
      const r = f.apply(this, a);
      if (r && typeof r.then === "function") r.then(() => globalThis.lscTrace.push(name + " done"), (e) => globalThis.lscTrace.push(name + " failed " + e));
      return r;
    };
  }
}
// The sign-out key's writes and removes, which a page's clear makes
// (`lsc:` keys are left out: the seeds and clears touch thousands).
for (const name of ["setItem", "removeItem"]) {
  const f = Storage.prototype[name];
  Storage.prototype[name] = function (...a) {
    if (String(a[0]).startsWith("lsc!")) globalThis.lscTrace.push(name + " " + a[0]);
    return f.apply(this, a);
  };
}
document.addEventListener("securitypolicyviolation", (e) => {
  globalThis.lscViolations.push(e.effectiveDirective + " " + e.blockedURI);
});
const lscError = console.error;
console.error = (...a) => {
  globalThis.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
globalThis.lscWant = "@WANT@";
</script>
<div id="app">server paint</div>
@FRAME@
<pre id="report"></pre>
<script nonce="n0nce">@DRIVER@</script>
<script type="module" nonce="n0nce" src="/@MODULE@.dom.mjs" data-lsc-root="app" @GRANTS@></script>
</body>
</html>
"#;

fn page(module: &str, want: &str, grants: &str, frame: &str) -> Vec<u8> {
    PAGE.replace("@WANT@", want)
        .replace("@FRAME@", frame)
        .replace("@DRIVER@", include_str!("dom_offline/driver.js"))
        .replace("@MODULE@", module)
        .replace("@GRANTS@", grants)
        .into_bytes()
}

#[derive(Clone)]
struct Answer {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    /// Extra header lines, each ending in CRLF.
    headers: &'static str,
    /// Milliseconds of the real clock before it answers.
    delay: u64,
}

/// The test's server: its port, its routes, which a step may change, how
/// many times each path was asked for, and, in order, each path asked for
/// and each split body's second part sent (`rest <path>`).
struct Server {
    port: u16,
    routes: Arc<Mutex<HashMap<&'static str, Answer>>>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
    log: Arc<Mutex<Vec<String>>>,
    /// How many requests to each path carried
    /// `Service-Worker-Navigation-Preload`, the browser's preload.
    preloads: Arc<Mutex<HashMap<String, usize>>>,
}

/// An answer whose headers hold this is sent with no Content-Length.
const NO_LENGTH: &str = "X-Lsc-Test: no-length\r\n";

/// An answer whose headers hold this, then a path and CRLF, answers at
/// once: its body once that path was asked for, `no` before. A page polls
/// it, since a request held open would stall the driver: headless
/// Chrome's virtual time holds every IndexedDB answer of the page while a
/// fetch is pending (measured with server timestamps: the driver's open
/// of `lsc-storage` waited out a held answer).
const AFTER: &str = "X-Lsc-Test: after ";

/// A request carrying this header gets it back on its answer, with the
/// same value. A copy the worker saves keeps the answer's headers, so the
/// driver can tell its own answer's copy from an older one
/// (driver.js, "frames").
const MARK: &str = "X-Lsc-Mark";

/// A body holding this is sent in two parts, 3 s apart, split here.
const SPLIT: &str = "<!--lsc-split-->";

impl Server {
    fn set(&self, path: &'static str, answer: Answer) {
        self.routes.lock().unwrap().insert(path, answer);
    }
    fn hits(&self, path: &str) -> usize {
        self.hits.lock().unwrap().get(path).copied().unwrap_or(0)
    }
    fn preloads(&self, path: &str) -> usize {
        self.preloads.lock().unwrap().get(path).copied().unwrap_or(0)
    }
    fn at(&self, event: &str) -> Option<usize> {
        self.log.lock().unwrap().iter().position(|e| e == event)
    }
}

/// Serves `routes` on a loopback port; while `down` holds, it closes every
/// connection unanswered except `/pause`, as a network that is gone.
/// `/pause` is the test harness's real-clock pacer (not an app route; the
/// worker does not intercept it) and stays up while `down` holds so
/// headless Chrome's `--virtual-time-budget` does not burn through all
/// driver rounds before IndexedDB answers on the real clock.
fn serve(routes: HashMap<&'static str, Answer>, down: Arc<AtomicBool>) -> Server {
    let routes = Arc::new(Mutex::new(routes));
    let hits = Arc::new(Mutex::new(HashMap::new()));
    let log = Arc::new(Mutex::new(Vec::new()));
    let preloads = Arc::new(Mutex::new(HashMap::new()));
    let (r, h, l, p) = (Arc::clone(&routes), Arc::clone(&hits), Arc::clone(&log), Arc::clone(&preloads));
    let port = dom_server::listen(move |req, stream| {
        if down.load(Ordering::SeqCst) && req.path != "/pause" {
            return;
        }
        *h.lock().unwrap().entry(req.path.clone()).or_insert(0) += 1;
        l.lock().unwrap().push(req.path.clone());
        if req.header("service-worker-navigation-preload").is_some() {
            *p.lock().unwrap().entry(req.path.clone()).or_insert(0) += 1;
        }
        let Some(mut found) = r.lock().unwrap().get(req.path.as_str()).cloned() else {
            let mut nf = Reply::not_found();
            nf.cache_control = None;
            nf.nosniff = false;
            nf.content_type = None;
            let _ = nf.write_to(stream, "");
            return;
        };
        // No status: the connection closes unanswered, as one that resets.
        if found.status.is_empty() {
            return;
        }
        // An answer gated on another path says `no` until that path was asked
        // for, so a page that polls it takes its step after the driver's own.
        if let Some(rest) = found.headers.split(AFTER).nth(1) {
            let gate = rest.split("\r\n").next().unwrap_or("");
            if h.lock().unwrap().get(gate).copied().unwrap_or(0) == 0 {
                found.body = b"no".to_vec();
            }
        }
        if found.delay > 0 {
            std::thread::sleep(Duration::from_millis(found.delay));
        }
        let mut reply =
            Reply::status(found.status, found.content_type, found.body.clone()).raw_headers(found.headers);
        reply.cache_control = None;
        reply.send_length = !found.headers.contains(NO_LENGTH);
        if let Some(mark) = req.header(MARK) {
            reply = reply.header(MARK, mark);
        }
        let split = found.body.windows(SPLIT.len()).position(|w| w == SPLIT.as_bytes());
        let Some(at) = split else {
            let _ = reply.write_to(stream, CSP);
            return;
        };
        let mut bytes = reply.head_bytes(CSP);
        bytes.extend_from_slice(&found.body[..at]);
        let _ = stream.write_all(&bytes);
        let _ = stream.flush();
        std::thread::sleep(Duration::from_millis(3000));
        l.lock().unwrap().push(format!("rest {}", req.path));
        let _ = stream.write_all(&found.body[at..]);
    });
    Server { port, routes, hits, log, preloads }
}

fn answer(content_type: &'static str, body: Vec<u8>) -> Answer {
    Answer { status: "200 OK", content_type, body, headers: "", delay: 0 }
}

/// The driver's report from the dumped DOM, one line per entry. Prints
/// each `reasked` line: a `databases()` call Chrome left unanswered, which
/// the driver asked again (driver.js, `databases`).
fn report(dom: &str) -> String {
    let Some(at) = dom.find("<pre id=\"report\">") else { return String::new() };
    let rest = &dom[at + "<pre id=\"report\">".len()..];
    let r = rest[..rest.find("</pre>").unwrap_or(rest.len())].replace("&quot;", "\"").replace("&amp;", "&");
    for l in r.lines().filter(|l| l.starts_with("reasked ")) {
        eprintln!("dom_offline: the driver {l}: Chrome left a databases() call unanswered");
    }
    r
}

/// Extracts the driver's report from Chrome's output and logs Chrome's
/// status, `data-lsc-at` step, and stderr tail whenever `done` is missing
/// (covering both empty and mid-report cut-off dumps).
fn report_output(path: &str, out: &std::process::Output) -> String {
    let dom = String::from_utf8_lossy(&out.stdout);
    let r = report(&dom);
    if !r.lines().any(|l| l == "done") {
        // Say how Chrome ended and where the driver was (driver.js, `at`),
        // for the assertion that fails on the incomplete report next.
        let step = dom.split("data-lsc-at=\"").nth(1).and_then(|s| s.split('"').next());
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.chars().skip(err.chars().count().saturating_sub(2000)).collect();
        eprintln!(
            "{path}: incomplete report: Chrome {}, {} bytes on stdout, the driver at {step:?}; its stderr ends:\n{tail}",
            out.status,
            dom.len()
        );
    }
    r
}

fn line<'a>(report: &'a str, key: &str) -> &'a str {
    report.lines().find_map(|l| l.strip_prefix(&format!("{key} "))).unwrap_or("")
}

#[test]
fn a_page_opens_offline_from_its_module_as_worker() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the offline browser test is skipped");
        return;
    };
    let dir = scratch("offline");
    let a = build(&dir, "a", include_str!("dom_offline/a.dom.lsc"));
    let b = build(&dir, "b", include_str!("dom_offline/b.dom.lsc"));
    let c = build(&dir, "c", include_str!("dom_offline/c.dom.lsc"));
    let w = build(&dir, "w", include_str!("dom_offline/w.dom.lsc"));
    let js = "text/javascript; charset=utf-8";
    let html = "text/html; charset=utf-8";
    let a_grants = format!(r#"data-lsc-reads="/api/a" data-lsc-storage="t" {OFFLINE}"#);
    let c_grants =
        format!(r#"data-lsc-reads="/api/wait" data-lsc-posts="/api/out" data-lsc-storage="t" {OFFLINE}"#);
    let mut routes = HashMap::new();
    routes.insert("/a.dom.mjs", answer(js, a));
    routes.insert("/b.dom.mjs", answer(js, b.clone()));
    routes.insert("/c.dom.mjs", answer(js, c));
    routes.insert("/a", answer(html, page("a", "controlled", &a_grants, "")));
    routes.insert("/b", answer(html, page("b", "controlled", OFFLINE, "")));
    routes.insert(
        "/c",
        answer(html, page("c", "framed", &c_grants, r#"<iframe id="frame" src="/w"></iframe>"#)),
    );
    routes.insert("/w.dom.mjs", answer(js, w));
    routes.insert("/w", answer(html, page("w", "drawn", r#"data-lsc-storage="t""#, "")));
    routes.insert("/plain", answer(html, page("b", "drawn", "", "")));
    // Two modules on one page: b again under another URL (one module
    // record a URL) on `app2`, which comes first in the page and so runs
    // first, with the page's grant, and b on `app`, with the same grant
    // or another.
    let second = |grants: &str| {
        format!(
            r#"<div id="app2"></div><script type="module" nonce="n0nce" src="/b.dom.mjs?second" data-lsc-root="app2" {grants}></script>"#
        )
    };
    routes.insert("/two", answer(html, page("b", "controlled", OFFLINE, &second(OFFLINE))));
    routes.insert(
        "/twodiffer",
        answer(
            html,
            page(
                "b",
                "controlled",
                r#"data-lsc-offline="/" data-lsc-offline-worker="/b.dom.mjs""#,
                &second(OFFLINE),
            ),
        ),
    );
    routes.insert("/off", answer(html, page("b", "gone", r#"data-lsc-offline="off""#, "")));
    routes.insert("/api/a", answer("text/plain", b"fresh".to_vec()));
    routes.insert(
        "/api/wait",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"ok".to_vec(),
            headers: "",
            delay: 1500,
        },
    );
    routes.insert(
        "/api/out",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"bye".to_vec(),
            headers: "LSC-Signed-Out: 1\r\n",
            delay: 0,
        },
    );
    routes.insert(
        "/pause",
        Answer { status: "200 OK", content_type: "text/plain", body: b"p".to_vec(), headers: "", delay: 20 },
    );
    let down = Arc::new(AtomicBool::new(false));
    let srv = serve(routes, Arc::clone(&down));
    let port = srv.port;
    let profile = chrome::ShortFolder::new();
    let load =
        |path: &str| chrome::run_url_in(&chrome, &dir, &format!("http://127.0.0.1:{port}{path}"), &profile);
    let run = |path: &str| -> String { report_output(path, &load(path)) };
    let worker = format!("http://127.0.0.1:{port}/a.dom.mjs");

    // 1. Online, page a.
    let r = run("/a");
    assert_eq!(line(&r, "text"), "page a visits x saved read fresh", "{r}");
    assert_eq!(line(&r, "host"), "ended", "{r}");
    assert_eq!(line(&r, "controller"), worker, "{r}");
    assert_eq!(line(&r, "registrations"), "1", "{r}");
    assert_eq!(line(&r, "caches"), "lsc-offline,lsc-offline-pages", "{r}");
    assert_eq!(line(&r, "console"), "[]", "{r}");
    assert_eq!(line(&r, "violations"), "[]", "{r}");

    // 2. Online, page b: the same worker, registered once.
    let r = run("/b");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    assert_eq!(line(&r, "controller"), worker, "{r}");
    assert_eq!(line(&r, "registrations"), "1", "{r}");
    assert_eq!(line(&r, "console"), "[]", "{r}");

    // Two modules with the same grant on one page: under a CSP that
    // names `lsc-offline` once, only the first makes the policy, and the
    // second leaves the registration to it.
    let r = run("/two");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    assert_eq!(line(&r, "controller"), worker, "{r}");
    assert_eq!(line(&r, "registrations"), "1", "{r}");
    assert_eq!(line(&r, "console"), "[]", "{r}");
    assert_eq!(line(&r, "violations"), "[]", "{r}");
    // A second module with another grant registers none, and says so.
    let r = run("/twodiffer");
    assert_eq!(line(&r, "controller"), worker, "{r}");
    assert_eq!(line(&r, "registrations"), "1", "{r}");
    assert!(
        line(&r, "console").contains("another LightScript module of this page registered the worker"),
        "{r}"
    );
    assert_eq!(line(&r, "violations"), "[]", "{r}");

    // 3. Offline: both open from the worker's caches.
    down.store(true, Ordering::SeqCst);
    let r = run("/a");
    assert_eq!(line(&r, "text"), "page a visits xx saved read failed", "{r}");
    assert_eq!(line(&r, "violations"), "[]", "{r}");
    assert_eq!(line(&r, "controller"), worker, "{r}");
    let r = run("/b");
    assert_eq!(line(&r, "text"), "page b", "{r}");

    // 4. Online, page c signs out with a post; w in its frame stops.
    down.store(false, Ordering::SeqCst);
    let r = run("/c");
    assert_eq!(line(&r, "text"), "signed out bye then refused", "{r}");
    assert_eq!(line(&r, "frame"), "failed", "{r}");
    // Page w, writing every 50 ms in the frame, stopped before the clear,
    // so none of its writes outlived it.
    assert_eq!(line(&r, "late"), "null none", "{r}");
    assert_eq!(line(&r, "caches"), "lsc-offline", "{r}");
    // The runtime that keeps `storage` in IndexedDB clears it itself, so
    // the key for that runtime is spent at once.
    assert_eq!(line(&r, "signedout"), "null", "{r}");

    // 5. Offline, page a: no saved page any more (no driver, so `load`).
    down.store(true, Ordering::SeqCst);
    let dom = String::from_utf8_lossy(&load("/a").stdout).into_owned();
    assert!(!dom.contains("page a visits"), "page a drew offline after the sign-out:\n{dom}");

    // 6. Online, page a: `storage` was cleared.
    down.store(false, Ordering::SeqCst);
    let r = run("/a");
    assert_eq!(line(&r, "text"), "page a visits x saved read fresh", "{r}");

    // 7. A page with no grant leaves the worker alone.
    let r = run("/plain");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    assert_eq!(line(&r, "registrations"), "1", "{r}");
    // A navigation to no declared page takes the preload and reaches the
    // server once, and a declared page's navigation is a preload too.
    assert_eq!(srv.hits("/plain"), 1, "the server saw /plain {} times", srv.hits("/plain"));
    assert_eq!(srv.preloads("/plain"), 1, "/plain came {} times as a preload", srv.preloads("/plain"));
    assert!(srv.preloads("/b") >= 1, "/b never came as a preload");

    // 8. `off` turns offline off.
    let r = run("/off");
    assert_eq!(line(&r, "registrations"), "0", "{r}");
    assert_eq!(line(&r, "caches"), "", "{r}");
    assert!(line(&r, "console").contains("is removed, with its saved pages"), "{r}");
}

#[test]
fn storage_passes_one_mi_and_keeps_what_local_storage_held() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the storage browser test is skipped");
        return;
    };
    let dir = scratch("storage");
    let big = build(&dir, "big", include_str!("dom_offline/big.dom.lsc"));
    let b = build(&dir, "b", include_str!("dom_offline/b.dom.lsc"));
    let caps = build(&dir, "caps", include_str!("dom_offline/caps.dom.lsc"));
    let keys = build(&dir, "keys", include_str!("dom_offline/keys.dom.lsc"));
    let capsdrop = build(&dir, "capsdrop", include_str!("dom_offline/capsdrop.dom.lsc"));
    let w = build(&dir, "w", include_str!("dom_offline/w.dom.lsc"));
    let hold = build(&dir, "hold", include_str!("dom_offline/hold.dom.lsc"));
    let c = build(&dir, "c", include_str!("dom_offline/c.dom.lsc"));
    let html = "text/html; charset=utf-8";
    // The driver's first script puts `lsc:t:old` in `localStorage` before
    // the module loads: what a page on the runtime before this one held,
    // and then what an old tab wrote after the move.
    let seeded = |value: &str| {
        let seed = format!(r#"<script nonce="n0nce">localStorage.setItem("lsc:t:old", "{value}");</script>"#);
        page("big", "drawn", r#"data-lsc-storage="t""#, &seed)
    };
    let mut routes = HashMap::new();
    routes.insert("/big.dom.mjs", answer("text/javascript; charset=utf-8", big));
    routes.insert("/one", answer(html, seeded("kept")));
    routes.insert("/two", answer(html, seeded("newer")));
    let signed_out = r#"<script nonce="n0nce">localStorage.setItem("lsc:t:old", "third"); localStorage.setItem("lsc!signed-out", "1");</script>"#;
    routes.insert("/three", answer(html, page("big", "drawn", r#"data-lsc-storage="t""#, signed_out)));
    routes.insert("/b.dom.mjs", answer("text/javascript; charset=utf-8", b));
    routes.insert(
        "/four",
        answer(html, page("b", "cleared", "", r#"<iframe id="frame" src="/one"></iframe>"#)),
    );
    // Page w in a frame writes `storage` every 50 ms; the driver holds a
    // write lock on `kv` so that one of its writes waits when the site's
    // storage is cleared.
    routes.insert("/w.dom.mjs", answer("text/javascript; charset=utf-8", w));
    routes.insert("/w", answer(html, page("w", "drawn", r#"data-lsc-storage="t""#, "")));
    routes.insert("/five", answer(html, page("b", "busy", "", r#"<iframe id="frame" src="/w"></iframe>"#)));
    let dropped = r#"<script nonce="n0nce">localStorage.removeItem("lsc:t:old");</script>"#;
    routes.insert("/dropped", answer(html, page("big", "drawn", r#"data-lsc-storage="t""#, dropped)));
    routes.insert("/caps.dom.mjs", answer("text/javascript; charset=utf-8", caps));
    routes.insert("/keys.dom.mjs", answer("text/javascript; charset=utf-8", keys));
    // 4,096 short keys under prefix `v`, seeded before the module loads
    // (the move copies them, applying no cap); the second page removes one.
    let seed = r#"<script nonce="n0nce">for (let i = 0; i < 4096; i++) localStorage.setItem("lsc:v:k" + i, "v");</script>"#;
    let seed_less = r#"<script nonce="n0nce">for (let i = 0; i < 4096; i++) localStorage.setItem("lsc:v:k" + i, "v"); localStorage.removeItem("lsc:v:k1");</script>"#;
    routes.insert("/keys", answer(html, page("keys", "drawn", r#"data-lsc-storage="v""#, seed)));
    routes.insert("/keys-less", answer(html, page("keys", "drawn", r#"data-lsc-storage="v""#, seed_less)));
    routes.insert("/hold.dom.mjs", answer("text/javascript; charset=utf-8", hold));
    let hold_grants = r#"data-lsc-reads="/api/wait" data-lsc-posts="/api/out" data-lsc-storage="t""#;
    // Page hold signs out only once the driver holds `kv` (it asks for
    // `/api/held` then): a fixed wait lost that race on a loaded host.
    let held_grants = r#"data-lsc-reads="/api/until-held" data-lsc-posts="/api/out" data-lsc-storage="t""#;
    routes.insert("/held", answer(html, page("hold", "held", held_grants, "")));
    routes.insert(
        "/api/until-held",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"ok".to_vec(),
            headers: "X-Lsc-Test: after /api/held\r\n",
            delay: 0,
        },
    );
    routes.insert("/api/held", answer("text/plain", b"ok".to_vec()));
    routes.insert(
        "/api/wait",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"ok".to_vec(),
            headers: "",
            delay: 1500,
        },
    );
    routes.insert(
        "/api/out",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"bye".to_vec(),
            headers: "LSC-Signed-Out: 1\r\n",
            delay: 0,
        },
    );
    routes.insert("/unmount", answer(html, page("big", "unmount", r#"data-lsc-storage="t""#, "")));
    // Page c signs itself out with a `net` post (its island runs on), then
    // the page unmounts it.
    routes.insert("/c.dom.mjs", answer("text/javascript; charset=utf-8", c));
    routes.insert("/unmount-signed", answer(html, page("c", "unmount", hold_grants, "")));
    routes.insert(
        "/deleted",
        answer(html, page("b", "deleted", "", r#"<iframe id="frame" src="/one"></iframe>"#)),
    );
    routes.insert(
        "/upgrade",
        answer(html, page("b", "upgrade", "", r#"<iframe id="frame" src="/one"></iframe>"#)),
    );
    let seed_u = r#"<script nonce="n0nce">localStorage.setItem("lsc:u:seed", "x".repeat(1000));</script>"#;
    routes.insert("/caps", answer(html, page("caps", "long", r#"data-lsc-storage="u""#, seed_u)));
    routes.insert("/capsdrop.dom.mjs", answer("text/javascript; charset=utf-8", capsdrop));
    let unseed_u = r#"<script nonce="n0nce">localStorage.removeItem("lsc:u:seed");</script>"#;
    routes
        .insert("/caps-dropped", answer(html, page("capsdrop", "long", r#"data-lsc-storage="u""#, unseed_u)));
    routes.insert(
        "/clear",
        Answer {
            status: "200 OK",
            content_type: "text/plain",
            body: b"ok".to_vec(),
            headers: "Clear-Site-Data: \"storage\"\r\n",
            delay: 0,
        },
    );
    routes.insert(
        "/pause",
        Answer { status: "200 OK", content_type: "text/plain", body: b"p".to_vec(), headers: "", delay: 20 },
    );
    let srv = serve(routes, Arc::new(AtomicBool::new(false)));
    let port = srv.port;
    let profile = chrome::ShortFolder::new();
    let run = |path: &str| -> String {
        let out = chrome::run_url_in(&chrome, &dir, &format!("http://127.0.0.1:{port}{path}"), &profile);
        report_output(path, &out)
    };
    let r = run("/one");
    assert_eq!(line(&r, "text"), "old kept had no wrote ok huge refused", "{r}");
    assert_eq!(line(&r, "console"), "[]", "{r}");
    let r = run("/two");
    assert_eq!(line(&r, "text"), "old newer had 1048576 wrote ok huge refused", "{r}");
    // Other script removed `lsc:t:old` from `localStorage`: the move drops
    // it from `storage` too.
    let r = run("/dropped");
    assert_eq!(line(&r, "text"), "old none had 1048576 wrote ok huge refused", "{r}");
    // A sign-out by the worker PR's runtime left `lsc!signed-out`: the
    // database is emptied before the first call, and the stop mark keeps
    // `localStorage`'s `lsc:t:old` out.
    let r = run("/three");
    assert_eq!(line(&r, "text"), "old none had no wrote ok huge refused", "{r}");
    assert_eq!(line(&r, "signedout"), "null", "{r}");
    // A page holding the database fails its root when another page's
    // reply carries `Clear-Site-Data: "storage"`.
    let r = run("/four");
    assert_eq!(line(&r, "frame"), "failed", "{r}");
    // ...and another page's sign-out after that reaches no one there: the
    // stopped frame closed its channel, so it neither clears again nor
    // touches `lsc!signed-out` (a later open empties the database if
    // `lsc!signed-out` is still set).
    let frame_console = line(&r, "frameconsole");
    assert!(frame_console.starts_with('['), "{r}");
    assert!(!frame_console.contains("could not clear"), "{r}");
    let heard = line(&r, "heardtrace");
    assert!(heard.starts_with('['), "{r}");
    assert!(!heard.contains("lsc!signed-out"), "{r}");
    // A storage call in flight when the browser clears the site's storage
    // (its transaction waiting on the driver's lock) is aborted before the
    // `close` comes: the frame says the sign-out alone, with no
    // "IndexedDB refused" line.
    let r = run("/five");
    assert_eq!(line(&r, "frame"), "failed", "{r}");
    assert_ne!(line(&r, "lockheld"), "0", "{r}");
    let frame_console = line(&r, "frameconsole");
    assert!(frame_console.contains("the browser closed this site's storage"), "{r}");
    assert!(!frame_console.contains("IndexedDB refused"), "{r}");
    // The caps, refused when full, with room again after a remove, and an
    // overwrite that keeps the count.
    let r = run("/caps");
    // ...and the move's unit count: with a 1,000-unit key moved in from
    // `localStorage`, a value of exactly the room left is stored and one
    // unit more is refused.
    assert_eq!(
        line(&r, "text"),
        "fill ok units refused then stored overwrite stored exact stored past refused",
        "{r}"
    );
    // ...and on drop: the seeded key gone from `localStorage`, the move
    // drops it, and its 1,004 units are room again, exactly.
    let r = run("/caps-dropped");
    assert_eq!(line(&r, "text"), "exact stored past refused", "{r}");
    // The key cap: 4,096 moved keys leave no room for a new one, an
    // overwrite still stores, and once a moved key is dropped (other
    // script removed it from `localStorage`) a new key fits.
    let r = run("/keys");
    assert_eq!(line(&r, "text"), "fresh refused k0 stored", "{r}");
    let r = run("/keys-less");
    assert_eq!(line(&r, "text"), "fresh stored k0 stored", "{r}");
    // An island holding the database lets go of it when the page unmounts
    // the island (its trace records `close`), so a delete right after
    // never waits on it.
    let r = run("/unmount");
    assert_eq!(line(&r, "host"), "unmounted", "{r}");
    // The close comes before the delete is asked: a connection left open
    // would be closed only by the delete's `versionchange`, after it.
    let trace = line(&r, "trace");
    let (closed, asked) = (trace.find("\"close \""), trace.find("\"delete asked\""));
    assert!(closed.is_some() && asked.is_some() && closed < asked, "close {closed:?}, delete {asked:?}: {r}");
    let unmounted = line(&r, "unmounted");
    assert!(unmounted == "deleted" || unmounted == "no answer", "{r}");
    // The same after the page signed itself out: its clear finished long
    // before, so the unmount still lets go at once, ahead of the delete,
    // and the stopped island logs no failure for it.
    let r = run("/unmount-signed");
    assert_eq!(line(&r, "host"), "unmounted", "{r}");
    let trace = line(&r, "trace");
    // The page's own clear ran to its end: it spent the sign-out key.
    assert!(trace.contains("\"removeItem lsc!signed-out\""), "{r}");
    let (closed, asked) = (trace.rfind("\"close \""), trace.find("\"delete asked\""));
    assert!(closed.is_some() && asked.is_some() && closed < asked, "close {closed:?}, delete {asked:?}: {r}");
    assert!(!line(&r, "console").contains("deleted or upgraded"), "{r}");
    // A page holding the database lets go when another context deletes
    // it (its trace records `close`), and fails, saying why. (As for the
    // upgrade below, the delete's own success may not arrive within the
    // wait under virtual time.)
    let r = run("/deleted");
    assert_eq!(line(&r, "frame"), "failed", "{r}");
    assert!(line(&r, "frametrace").contains("\"close \""), "{r}");
    assert!(line(&r, "frameconsole").contains("deleted or upgraded this page's storage"), "{r}");
    let deleted = line(&r, "deleted");
    assert!(deleted == "deleted" || deleted == "no answer", "{r}");
    // Last, as it leaves the database at version 2: a page holding it
    // lets go when another context opens a later version, and fails.
    let r = run("/upgrade");
    assert_eq!(line(&r, "frame"), "failed", "{r}");
    // The frame closed its connection on `versionchange` (its trace records
    // `close`), and the open at version 2 saw no `blocked`. (Under this
    // harness's virtual time the upgrade's own success may not arrive
    // within the wait, so "no answer" passes too.)
    assert!(line(&r, "frametrace").contains("\"close \""), "{r}");
    // ...and a sign-out posted after that reaches no one there: the stopped
    // frame closed its channel, so it never spends `lsc!signed-out` for an
    // upgraded database that may still hold its values.
    let frame_trace = line(&r, "frametrace");
    assert!(!frame_trace.contains("lsc!signed-out"), "{r}");
    let upgraded = line(&r, "upgraded");
    assert!(upgraded == "upgraded" || upgraded == "no answer", "{r}");
    // A sign-out's clear under way when another context opens a later
    // version (its transaction waiting behind the driver's hold) still
    // commits, writing the stop mark, before the upgrade goes ahead; the
    // page fails its root and keeps `lsc!signed-out`, since a delete in
    // its place would take the mark with the database.
    // The driver reports before the page's poll cap runs out, so a gate
    // that never opens shows on the server, not in the page's text.
    let out_before = srv.hits("/api/out");
    let r = run("/held");
    assert!(srv.hits("/api/held") >= 1, "the driver never asked /api/held: it never held `kv`: {r}");
    assert!(
        srv.hits("/api/out") > out_before,
        "the page never signed out: its gate never opened while the driver held `kv`: {r}"
    );
    assert_ne!(line(&r, "heldlock"), "0", "{r}");
    assert_eq!(line(&r, "heldqueued"), "1", "{r}");
    assert_eq!(line(&r, "host"), "failed", "{r}");
    let up = line(&r, "heldup");
    assert_eq!(up, "upgraded mark=true", "{r}");
    assert_eq!(line(&r, "heldkey"), "1", "{r}");
}

/// The grant the limits test's pages share: worker b, its own module the
/// shell, and pages under `/p/` and seven single paths.
const LIMITS: &str = r#"data-lsc-offline="/" data-lsc-offline-worker="/b.dom.mjs" data-lsc-offline-shell="/b.dom.mjs" data-lsc-offline-pages="/p/* /slow /bad /big /biglen /nostore /stream /reset""#;

#[test]
fn the_worker_keeps_its_limits_and_leaves_what_is_not_its_own() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the offline limits test is skipped");
        return;
    };
    let dir = scratch("limits");
    let b = build(&dir, "b", include_str!("dom_offline/b.dom.lsc"));
    let js = "text/javascript; charset=utf-8";
    let html = "text/html; charset=utf-8";
    let plain = |want: &str| page("b", want, LIMITS, "");
    let mut routes = HashMap::new();
    routes.insert("/b.dom.mjs", answer(js, b));
    routes.insert(
        "/pause",
        Answer { status: "200 OK", content_type: "text/plain", body: b"p".to_vec(), headers: "", delay: 20 },
    );
    for n in 0..34 {
        let path: &'static str = Box::leak(format!("/p/{n}").into_boxed_str());
        routes.insert(path, answer(html, plain(if n == 0 { "controlled" } else { "drawn" })));
    }
    for path in ["/slow", "/bad"] {
        routes.insert(path, answer(html, plain("drawn")));
    }
    // A page over 4 MiB: the paint, then a comment that pads it.
    let mut big = plain("drawn");
    big.extend_from_slice(b"<!--");
    big.resize(big.len() + 4_300_000, b'x');
    big.extend_from_slice(b"-->");
    // The same with no Content-Length (the server closes the connection
    // to end it), so the worker learns its size only as it reads.
    routes.insert(
        "/biglen",
        Answer { status: "200 OK", content_type: html, body: big.clone(), headers: NO_LENGTH, delay: 0 },
    );
    routes.insert("/big", answer(html, big));
    routes.insert("/reset", answer(html, plain("drawn")));
    routes.insert(
        "/nostore",
        Answer {
            status: "200 OK",
            content_type: html,
            body: plain("drawn"),
            headers: "Cache-Control: no-store\r\n",
            delay: 0,
        },
    );
    routes.insert("/undeclared", answer(html, plain("drawn")));
    // A declared page never saved, slower than the worker's 4 s wait, whose
    // body comes in two parts: a script early in the first part is asked
    // for before the second part is sent only if the worker streams it.
    let early = format!(r#"<script nonce="n0nce" src="/early.js"></script>{SPLIT}"#);
    routes.insert(
        "/stream",
        Answer {
            status: "200 OK",
            content_type: html,
            body: page("b", "drawn", LIMITS, &early),
            headers: "",
            delay: 5000,
        },
    );
    routes.insert("/early.js", answer(js, b"globalThis.lscEarly = true;".to_vec()));
    let frames: String = (1..34).map(|n| format!(r#"<iframe class="f" src="/p/{n}"></iframe>"#)).collect();
    routes.insert("/frames", answer(html, page("b", "frames", LIMITS, &frames)));
    routes.insert("/badgrant", answer(html, page("b", "drawn", r#"data-lsc-offline="/x""#, "")));
    // A page under Trusted Types whose CSP names no `lsc-offline`.
    let no_policy: &'static str = Box::leak(
        format!(
            "Content-Security-Policy: {}\r\n",
            CSP.replace("trusted-types lsc-offline", "trusted-types 'none'")
        )
        .into_boxed_str(),
    );
    routes.insert(
        "/nopolicy",
        Answer { status: "200 OK", content_type: html, body: plain("drawn"), headers: no_policy, delay: 0 },
    );
    routes.insert(
        "/differs",
        answer(html, page("b", "drawn", r#"data-lsc-offline="/" data-lsc-offline-worker="/b.dom.mjs" data-lsc-offline-pages="/elsewhere""#, "")),
    );
    // Another app's worker on `/other/`, registered by a page of its own
    // with no Trusted Types, and a LightScript page under it. Its script
    // answers 1 s late, as on a loaded host: the worker installs on the
    // real clock, so the page holds its dump (each round asks for
    // `/pause`, as driver.js does) until the worker is active. A dump
    // before that ends Chrome with the install unfinished, and the next
    // run finds no worker on `/other/`.
    routes.insert(
        "/other/sw.js",
        Answer {
            status: "200 OK",
            content_type: js,
            body: b"self.addEventListener('fetch', () => {});".to_vec(),
            headers: "",
            delay: 1000,
        },
    );
    routes.insert(
        "/other/reg",
        Answer {
            status: "200 OK",
            content_type: html,
            body: br#"<!doctype html><p id="r">waiting</p><script nonce="n0nce">
(async () => {
  const p = document.getElementById("r");
  let refused = null;
  navigator.serviceWorker.register("/other/sw.js", { scope: "/other/" }).catch((e) => {
    refused = e;
  });
  // A `/pause` asked for in every round, from before the register
  // answers, keeps a load pending while the script loads and the worker
  // installs; `getRegistration` alone would let the budget run out.
  for (let i = 0; i < 2000; i++) {
    const pause = fetch("/pause", { cache: "no-store" });
    if (refused !== null) {
      p.textContent = "refused " + refused;
      return;
    }
    // `/`'s worker matches `/other/` too until this one is registered.
    const reg = await navigator.serviceWorker.getRegistration("/other/");
    const w = reg === undefined || new URL(reg.scope).pathname !== "/other/" ? null : reg.active;
    if (w !== null && w.state === "activated") {
      p.textContent = "active " + new URL(w.scriptURL).pathname;
      return;
    }
    await (await pause).arrayBuffer();
  }
  p.textContent = "still installing";
})();
</script>"#.to_vec(),
            headers: "Content-Security-Policy: default-src 'none'; script-src 'nonce-n0nce'; connect-src 'self'; worker-src 'self'\r\n",
            delay: 0,
        },
    );
    routes.insert(
        "/other/page",
        answer(
            html,
            page("b", "drawn", r#"data-lsc-offline="/other/" data-lsc-offline-worker="/b.dom.mjs""#, ""),
        ),
    );
    let srv = serve(routes, Arc::new(AtomicBool::new(false)));
    let profile = chrome::ShortFolder::new();
    let load = |path: &str| {
        chrome::run_url_in(&chrome, &dir, &format!("http://127.0.0.1:{}{path}", srv.port), &profile)
    };
    // A page that runs the driver: its report is read next.
    let run = |path: &str| -> String { report_output(path, &load(path)) };

    // The worker installs from /p/0 and saves it.
    let r = run("/p/0");
    assert_eq!(line(&r, "saved"), "/p/0", "{r}");
    // Saved: three plain pages. Not saved: two over 4 MiB (one with no
    // Content-Length), one marked `no-store`. A path the grant does not name reaches the server once.
    for path in ["/slow", "/bad", "/big", "/biglen", "/nostore", "/undeclared", "/reset"] {
        let r = run(path);
        assert_eq!(line(&r, "text"), "page b", "{path}: {r}");
    }
    let r = run("/p/0");
    assert_eq!(line(&r, "saved"), "/bad,/p/0,/reset,/slow", "{r}");

    // A preload whose connection resets is not fetched again by the
    // worker (the server may have taken it): the page opens from its
    // copy, and every request for it after the reset is the browser's
    // preload (marked `Service-Worker-Navigation-Preload`), none the
    // worker's own fetch. Chrome may itself retry the preload once on a
    // connection that closed unanswered, which is the browser's, not ours.
    let (hits, preloads) = (srv.hits("/reset"), srv.preloads("/reset"));
    srv.set("/reset", Answer { status: "", content_type: html, body: Vec::new(), headers: "", delay: 0 });
    let r = run("/reset");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    let (hits, preloads) = (srv.hits("/reset") - hits, srv.preloads("/reset") - preloads);
    assert!(hits >= 1, "the server never saw /reset after the reset");
    assert_eq!(
        hits, preloads,
        "/reset after the reset: {hits} requests, {preloads} of them preloads: the worker fetched it again"
    );

    // The slow page with no copy streams through the worker: the page
    // asks for its early script before the server sends the rest.
    let r = run("/stream");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    let (early, rest) = (srv.at("/early.js"), srv.at("rest /stream"));
    assert!(
        early.is_some() && rest.is_some() && early < rest,
        "early {early:?}, rest {rest:?}: the worker held the page whole"
    );
    assert_eq!(srv.hits("/undeclared"), 1, "the server saw /undeclared {} times", srv.hits("/undeclared"));
    assert_eq!(
        srv.preloads("/undeclared"),
        1,
        "/undeclared came {} times as a preload",
        srv.preloads("/undeclared")
    );

    // A 502 and a reply slower than 4 s are answered from the copies.
    srv.set(
        "/bad",
        Answer {
            status: "502 Bad Gateway",
            content_type: html,
            body: b"proxy down".to_vec(),
            headers: "",
            delay: 0,
        },
    );
    srv.set(
        "/slow",
        Answer { status: "200 OK", content_type: html, body: b"too late".to_vec(), headers: "", delay: 6000 },
    );
    let r = run("/bad");
    assert_eq!(line(&r, "text"), "page b", "{r}");
    let r = run("/slow");
    assert_eq!(line(&r, "text"), "page b", "{r}");

    // 33 more pages, in frames: at most 32 are kept, the oldest out, so
    // the five saved before (/bad, /p/0, /reset, /slow, /stream) go
    // first. The driver waits for that (driver.js, "frames"), since the
    // saves land after the frames draw.
    let r = run("/frames");
    let saved = line(&r, "saved");
    assert_eq!(saved.split(',').count(), 32, "{r}");
    assert!(saved.split(',').all(|p| p.starts_with("/p/") && p != "/p/0"), "{r}");
    // Who answered the driver's marked `/b.dom.mjs`: the server, or the
    // worker's older copy once its 2 s wait for a shell file passed. The
    // wait holds either way (driver.js, "frames"), so this is said, not
    // asserted.
    eprintln!("/frames: the driver's /b.dom.mjs was answered by {}", line(&r, "marked"));

    // A malformed grant fails the root and says why.
    let r = run("/badgrant");
    assert_eq!(line(&r, "host"), "failed", "{r}");
    assert!(line(&r, "console").contains("which is not a same-origin path that ends in /"), "{r}");

    // Under Trusted Types with no `lsc-offline` in its CSP, the browser
    // refuses the plain URL: the line keeps the browser's error and the
    // two causes, and adds the policy's refusal.
    let r = run("/nopolicy");
    let console = line(&r, "console");
    assert!(console.contains("the browser refused the worker for /"), "{r}");
    assert!(console.contains("Service-Worker-Allowed"), "{r}");
    assert!(console.contains("and the page's Trusted Types refused the policy lsc-offline"), "{r}");

    // Another app's worker holds `/other/`: the LightScript page leaves it.
    // The element's whole text: the page's own script also holds the word.
    // Its own script, no driver, so no report: `load`, not `run`.
    let dom = String::from_utf8_lossy(&load("/other/reg").stdout).into_owned();
    assert!(dom.contains(r#"<p id="r">active /other/sw.js</p>"#), "the other worker is not active:\n{dom}");
    let r = run("/other/page");
    assert!(line(&r, "console").contains("another service worker"), "{r}");
    assert!(line(&r, "controller").ends_with("/other/sw.js"), "{r}");

    // Last, as it replaces the worker: a page whose grant differs says so.
    let r = run("/differs");
    assert!(line(&r, "console").contains("pages under one scope must declare the same offline grant"), "{r}");
}

/// The worker's bounded save (`$swSave` and its `$swBodyUpTo`), run in
/// node on the runtime's own text with the cap and `$swLine` stubbed: a
/// body with no Content-Length that never ends is dropped once it passes
/// the cap, with its line, after reading only about that much, and a
/// small one is read whole. A whole-body read, in either function, would
/// wait on the endless body until node's 5 s timer says "hung". The
/// over-cap path returns before it touches `caches`, so none is stubbed.
#[test]
fn the_worker_reads_a_copy_only_up_to_its_cap() {
    if !ci::node_available() {
        eprintln!("`node` does not run here: the bounded-read test is skipped");
        return;
    }
    let runtime = include_str!("../compiler/lsc/carried/jsgen-runtime-offline.js");
    let cut = |name: &str| -> &str {
        let at = runtime
            .find(&format!("async function {name}("))
            .unwrap_or_else(|| panic!("{name} is in the offline runtime"));
        let end = at + runtime[at..].find("\n}\n").unwrap_or_else(|| panic!("{name} ends")) + 2;
        &runtime[at..end]
    };
    let script = format!(
        r#"const $offlineBodyMost = 4194304;
const lines = [];
function $swLine(line) {{ lines.push(line); }}
{read}
{save}
const chunk = new Uint8Array(65536);
let pulls = 0;
const endless = new Response(new ReadableStream({{ async pull(c) {{ pulls++; await new Promise((ok) => setImmediate(ok)); c.enqueue(chunk); }} }}));
const hung = new Promise((ok) => setTimeout(() => ok("hung"), 5000));
const saved = await Promise.race([$swSave({{}}, "/endless", endless, true).then(() => "returned"), hung]);
const small = await $swBodyUpTo(new Response(new ReadableStream({{ start(c) {{ c.enqueue(new Uint8Array(10)); c.close(); }} }})), 4194304);
console.log(JSON.stringify({{ saved, pulls, small: small === null ? -1 : small.size, lines }}));
process.exit(0);
"#,
        read = cut("$swBodyUpTo"),
        save = cut("$swSave")
    );
    let dir = scratch("bodycap");
    let file = dir.join("cap.mjs");
    std::fs::write(&file, script).unwrap();
    let out = Command::new("node").arg(&file).output().expect("node runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "node failed: {text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains(r#""saved":"returned""#), "{text}");
    assert!(text.contains("/endless is over 4 MiB, so it is not saved"), "{text}");
    assert!(text.contains(r#""small":10"#), "{text}");
    // 4 MiB is 64 parts of 64 KiB: the 65th passes the cap. A stream keeps
    // one part queued ahead, so a few more pulls are the stream's, not ours.
    let pulls: usize = text
        .split(r#""pulls":"#)
        .nth(1)
        .and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .expect("pulls");
    assert!((65..=68).contains(&pulls), "{pulls} parts read: {text}");
}

/// The worker's saves (`$swSave` and `$swPut`), run in node on the
/// runtime's own text against a stub cache whose every call yields
/// first, as the browser's do: 33 pages saved at once, as 33 frames do,
/// onto 5 saved before. The cache never holds more than 32, not even
/// between one save's count and its put, and it ends with the 32 newest.
/// A save that counted while another was mid-put kept up to 38 for a
/// while (the limits test read 38 on CI, Dec 2026), and would keep them
/// if the browser stopped the worker then. A shell file saved after
/// them is put after every one of them, pages and shell sharing one
/// line: the limits test's driver waits for its own shell save to know
/// the frames' saves are done (driver.js, "frames").
#[test]
fn the_worker_never_keeps_more_than_32_pages_while_it_saves() {
    if !ci::node_available() {
        eprintln!("`node` does not run here: the save-order test is skipped");
        return;
    }
    let runtime = include_str!("../compiler/lsc/carried/jsgen-runtime-offline.js");
    let cut = |name: &str| -> &str {
        let at = runtime
            .find(&format!("async function {name}("))
            .unwrap_or_else(|| panic!("{name} is in the offline runtime"));
        let end = at + runtime[at..].find("\n}\n").unwrap_or_else(|| panic!("{name} ends")) + 2;
        &runtime[at..end]
    };
    let saving = runtime
        .lines()
        .find(|l| l.starts_with("let $swSaving = "))
        .expect("$swSaving is in the offline runtime");
    let script = format!(
        r#"const $offlineBodyMost = 4194304;
const $offlinePagesMost = 32;
const lines = [];
function $swLine(line) {{ lines.push(line); }}
function $swPagesCache() {{ return "pages"; }}
function $swShellCache() {{ return "shell"; }}
function $swKey(config, path) {{ return {{ url: config.origin + path }}; }}
// The browser's cache: insertion order, every call answered a turn later.
const turn = () => new Promise((ok) => setImmediate(ok));
const puts = [];
let most = 0;
const stub = (name) => {{
  const held = new Map();
  return {{
    held,
    async delete(k) {{ await turn(); return held.delete(k.url); }},
    async keys() {{ await turn(); return [...held.keys()].map((url) => ({{ url }})); }},
    async put(k, r) {{
      await turn();
      held.set(k.url, r);
      puts.push(name + " " + k.url);
      if (name === "pages") most = Math.max(most, held.size);
    }},
  }};
}};
const opened = {{ pages: stub("pages"), shell: stub("shell") }};
const held = opened.pages.held;
globalThis.caches = {{ async open(name) {{ await turn(); return opened[name]; }} }};
{saving}
{read}
{save}
{put}
const config = {{ origin: "o" }};
const page = () => new Response("p", {{ status: 200 }});
for (const p of ["/bad", "/p/0", "/reset", "/slow", "/stream"]) await $swSave(config, p, page(), true);
const frames = [];
for (let n = 1; n <= 33; n++) frames.push($swSave(config, "/p/" + n, page(), true));
// The driver's own shell file, asked for once the frames drew.
frames.push($swSave(config, "/b.dom.mjs", page(), false));
await Promise.all(frames);
const last = puts.indexOf("shell o/b.dom.mjs");
const after = puts.filter((p, i) => p.startsWith("pages ") && i > last);
console.log(JSON.stringify({{ most, kept: [...held.keys()], dropped: lines.length, pagesAfterShell: after.length, puts: puts.length }}));
process.exit(0);
"#,
        read = cut("$swBodyUpTo"),
        save = cut("$swSave"),
        put = cut("$swPut"),
    );
    let dir = scratch("saveorder");
    let file = dir.join("order.mjs");
    std::fs::write(&file, script).unwrap();
    let out = Command::new("node").arg(&file).output().expect("node runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "node failed: {text}{}", String::from_utf8_lossy(&out.stderr));
    let kept: Vec<String> = (2..=33).map(|n| format!(r#""o/p/{n}""#)).collect();
    assert!(text.contains(r#""most":32,"#), "{text}");
    assert!(text.contains(&format!(r#""kept":[{}]"#, kept.join(","))), "{text}");
    assert!(text.contains(r#""dropped":6"#), "{text}");
    assert!(text.contains(r#""pagesAfterShell":0,"puts":39"#), "{text}");
}

/// A refreshed copy stays saved while the worker saves it again
/// (`$swPut`), run in node on the runtime's own text against a
/// stub cache whose every call yields first and whose put replaces a
/// key's entry and puts it last, as the Cache API's does. With 32 pages
/// and a shell file saved, the oldest page `/p/1` is refreshed twice,
/// `/p/5` once, the shell file once, and a new `/p/33` is saved, all at
/// once. After every cache call the stub records whether `/p/1`, `/p/5`
/// and the shell file are each still there: they are at every step. A
/// delete before the put left them out until the put; a count that held
/// the refreshed page's own key would drop `/p/1`, the oldest. The cap
/// and its line are as before: never more than 32, and `/p/33` drops
/// `/p/2` alone, now the oldest.
#[test]
fn the_worker_keeps_a_refreshed_copy_while_it_saves_it_again() {
    if !ci::node_available() {
        eprintln!("`node` does not run here: the refresh test is skipped");
        return;
    }
    let runtime = include_str!("../compiler/lsc/carried/jsgen-runtime-offline.js");
    let cut = |name: &str| -> &str {
        let at = runtime
            .find(&format!("async function {name}("))
            .unwrap_or_else(|| panic!("{name} is in the offline runtime"));
        let end = at + runtime[at..].find("\n}\n").unwrap_or_else(|| panic!("{name} ends")) + 2;
        &runtime[at..end]
    };
    let saving = runtime
        .lines()
        .find(|l| l.starts_with("let $swSaving = "))
        .expect("$swSaving is in the offline runtime");
    let script = format!(
        r#"const $offlineBodyMost = 4194304;
const $offlinePagesMost = 32;
const lines = [];
function $swLine(line) {{ lines.push(line); }}
function $swPagesCache() {{ return "pages"; }}
function $swShellCache() {{ return "shell"; }}
function $swKey(config, path) {{ return {{ url: config.origin + path }}; }}
// The browser's cache: insertion order, every call answered a turn later,
// and a put that replaces a key's entry and puts it last.
const turn = () => new Promise((ok) => setImmediate(ok));
let watching = false;
let steps = 0;
const missing = [];
let most = 0;
const opened = {{}};
const watched = [["pages", "o/p/1"], ["pages", "o/p/5"], ["shell", "o/b.dom.mjs"]];
const check = (call) => {{
  if (!watching) return;
  steps++;
  for (const [name, url] of watched) {{
    if (!opened[name].held.has(url)) missing.push(call + ": " + url);
  }}
}};
const stub = (name) => {{
  const held = new Map();
  return {{
    held,
    async delete(k) {{ await turn(); const was = held.delete(k.url); check(name + " delete " + k.url); return was; }},
    async keys() {{ await turn(); const all = [...held.keys()].map((url) => ({{ url }})); check(name + " keys"); return all; }},
    async put(k, r) {{
      await turn();
      held.delete(k.url);
      held.set(k.url, r);
      if (name === "pages") most = Math.max(most, held.size);
      check(name + " put " + k.url);
    }},
  }};
}};
opened.pages = stub("pages");
opened.shell = stub("shell");
globalThis.caches = {{ async open(name) {{ await turn(); check("open " + name); return opened[name]; }} }};
{saving}
{read}
{save}
{put}
const config = {{ origin: "o" }};
const page = () => new Response("p", {{ status: 200 }});
for (let n = 1; n <= 32; n++) await $swSave(config, "/p/" + n, page(), true);
await $swSave(config, "/b.dom.mjs", page(), false);
watching = true;
await Promise.all([
  $swSave(config, "/p/1", page(), true),
  $swSave(config, "/p/33", page(), true),
  $swSave(config, "/p/5", page(), true),
  $swSave(config, "/b.dom.mjs", page(), false),
  $swSave(config, "/p/1", page(), true),
]);
console.log(JSON.stringify({{ steps, missing, most, kept: [...opened.pages.held.keys()], lines }}));
process.exit(0);
"#,
        read = cut("$swBodyUpTo"),
        save = cut("$swSave"),
        put = cut("$swPut"),
    );
    let dir = scratch("refresh");
    let file = dir.join("refresh.mjs");
    std::fs::write(&file, script).unwrap();
    let out = Command::new("node").arg(&file).output().expect("node runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "node failed: {text}{}", String::from_utf8_lossy(&out.stderr));
    // Each page save opens, counts and puts (`/p/33` also drops one); the
    // shell save opens and puts: 15 calls, none without a watched copy.
    assert!(text.contains(r#"{"steps":15,"missing":[],"most":32,"#), "{text}");
    let kept: Vec<String> = (3..=33)
        .filter(|n| *n != 5)
        .map(|n| format!(r#""o/p/{n}""#))
        .chain([r#""o/p/5""#.to_string(), r#""o/p/1""#.to_string()])
        .collect();
    assert!(text.contains(&format!(r#""kept":[{}]"#, kept.join(","))), "{text}");
    assert!(
        text.contains(
            r#""lines":["lsc: offline: o/p/2 is dropped, the oldest of more than 32 saved pages"]"#
        ),
        "{text}"
    );
}
