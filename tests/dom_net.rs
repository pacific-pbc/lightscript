//! A page's `net` beyond `net.get` and `net.post`: tests/dom_net/send.dom.lsc, built with `lsc build
//! --target dom`, run in headless Chrome under the host app's CSP and Trusted
//! Types against a loopback server that logs each request it gets.
//!
//! 1. F26: lsc/page's `page.send` posts a form, exactly as the host app's send
//!    takes it, and JSON; sets the headers the page declares; and gives
//!    every HTTP answer as a `Reply` with its status (203, 401 and 403,
//!    409 with its body, 204), its body and the reply headers the page
//!    declares, and none it does not.
//! 2. It refuses, with no request, a header, path or method the page does
//!    not declare, a body on a `GET`, a value with a line break or a space
//!    at an end, a header named twice, a form field named `_method`; a
//!    redirect is never followed; a declared reply header whose value is
//!    not ASCII is an error; `net.get` keeps its meaning. A form's
//!    line breaks go out as CRLF, as a browser's form submission writes
//!    them. A stop of a task that waits on `page.send` gives
//!    `CancelledError` and aborts the request: the server sees the client
//!    close the connection before the body's end (`CLOSED`).
//! 3. A page whose script declares a header no page may send or read
//!    does not start `main`, and the console says why.
//! 4. Checker: `net.request` is lsc/page's alone, and `page.send` is a
//!    page's alone.
//! 5. F20 (tests/dom_net/methods.dom.lsc): `PATCH` and `DELETE` reach the
//!    paths the page's `data-lsc-patches` and `data-lsc-deletes` declare,
//!    and no other method's; a `DELETE` carries no body; a method name is
//!    exact; a page that grants only those two starts `main`, and one that
//!    grants no path at all does not.
//! 6. F11 (tests/dom_net/stream.dom.lsc): `page.stream` gives a reply's
//!    status and declared headers first; `page.text` reads a 409's body;
//!    `page.events` reads a 2xx event stream in 64 KiB pieces, split
//!    inside a character too, refuses any other reply and a second
//!    reader, and ends with an `IoError` on bad UTF-8, a line over 1 MiB,
//!    a close, or the end of the task that opened it; a page holds 16
//!    open bodies. `page.close`, and a stop of the task that reads a
//!    body, abort its request: the server sees the client close the
//!    connection before the body's end (`CLOSED`).
//! 7. tests/dom_net/send_bytes.dom.lsc: `page.sendBytes` gives a reply's
//!    body as `Bytes`, exactly as it came (0x00 0xFF 0x80, and a body over
//!    64 KiB), and every status as a `BytesReply`; a body over 16 MiB is
//!    `tooLarge`; it keeps `page.send`'s grants, refusals and redirect
//!    rule, through the same membrane code; and a stop of its task gives
//!    `CancelledError` and aborts the request: the server sees the client
//!    close the connection before the body's end (`CLOSED`).
//!
//! No page records a CSP violation. Skipped where there is no Chrome,
//! except on a CI runner (tests/support/chrome.rs).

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
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_net")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

fn passes(dir: &Path, args: &[&str]) {
    let out = lsc(dir, args);
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn refuses(dir: &Path, args: &[&str], expected: &str) {
    let out = lsc(dir, args);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "lsc {} passed, and should refuse:\n{text}", args.join(" "));
    assert!(text.contains(expected), "lsc {}: no {expected:?} in:\n{text}", args.join(" "));
}

/// The most a `page.events` read gives at once (`$pageStreamPiece`,
/// compiler/lsc/carried/jsgen-runtime-dom.js).
const STREAM_PIECE: usize = 65536;

/// The host app's Content Security Policy as a script page gets it (tests/dom_membrane.rs).
const CSP: &str = "default-src 'none'; script-src 'nonce-f26n0nce'; style-src 'self' 'nonce-f26n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// The page: it records each CSP violation and each console error line in
/// the document before anything else runs, then loads the module with
/// `@GRANTS@`.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>f26</title>
</head>
<body>
<pre id="violations"></pre>
<pre id="console"></pre>
<script nonce="f26n0nce">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + " " + e.blockedURI + "\n";
});
const lscError = console.error;
console.error = (...a) => {
  document.getElementById("console").textContent += a.join(" ") + "\n";
  lscError.apply(console, a);
};
// A throw the page does not catch, at load or later, shows too.
window.addEventListener("error", (e) => console.error("uncaught: " + e.message));
window.addEventListener("unhandledrejection", (e) => console.error("unhandled: " + e.reason));
</script>
<div id="app">server paint</div>
<script type="module" nonce="f26n0nce" src="@SRC@" data-lsc-root="app" @GRANTS@></script>
</body>
</html>
"#;

/// What the page's script grants when `main` runs.
const GRANTS: &str = r#"data-lsc-reads="/api/fields /api/me401 /api/me403 /api/moved /api/utf8 /api/slowsend /api/closed/api/slowsend" data-lsc-posts="/api/send?discussion=msg_* /api/json /api/scan" data-lsc-headers="Accept LSC-Fields" data-lsc-reply-headers="LSC-Account""#;

struct Answer {
    status: &'static str,
    headers: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    /// F11: pieces written after `body`, each after its wait in ms, with
    /// no Content-Length, then the connection closes: a body held open,
    /// which a page under virtual time must not wait on.
    then: Vec<(u64, Vec<u8>)>,
}

fn answer(status: &'static str, headers: &'static str, body: &[u8]) -> Answer {
    Answer { status, headers, content_type: "application/json", body: body.to_vec(), then: Vec::new() }
}

/// One request as the server saw it.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: String,
    /// For an answer with `then` pieces: how many ms after its head the
    /// client closed the connection, as a fetch's abort does, before the
    /// pieces were all sent.
    closed_ms: Option<u128>,
}

/// A request for `CLOSED` followed by another path, as
/// `/api/closed/api/slowtile`, is answered `closed` once the client has
/// closed the connection of that path's request before its `then` pieces
/// were all sent, or `open` if it has not after 5 s: a page asks it to
/// see whether a stop aborted its fetch.
const CLOSED: &str = "/api/closed";

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Serves `routes` by path (the query left off) on a loopback port via
/// `tests/support/dom_server.rs` and logs each request.
fn serve(routes: HashMap<String, Answer>) -> (u16, Arc<Mutex<Vec<Seen>>>) {
    let routes = Arc::new(routes);
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&log);
    let missing = Answer {
        status: "404 Not Found",
        headers: "",
        content_type: "text/plain",
        body: b"no".to_vec(),
        then: Vec::new(),
    };
    let port = dom_server::listen(move |req, stream| {
        let index = {
            let mut seen = seen.lock().unwrap();
            seen.push(Seen {
                method: req.method,
                target: req.target,
                headers: req.headers,
                body: String::from_utf8_lossy(&req.body).to_string(),
                closed_ms: None,
            });
            seen.len() - 1
        };
        if let Some(of) = req.path.strip_prefix(CLOSED) {
            let body = if closed_by_client(&seen, of, Duration::from_secs(5)) { "closed" } else { "open" };
            let _ = Reply::ok("text/plain", body.as_bytes()).write_to(stream, "");
            return;
        }
        let found = routes.get(&req.path).unwrap_or(&missing);
        let mut reply =
            Reply::status(found.status, found.content_type, found.body.as_slice()).raw_headers(found.headers);
        reply.send_length = found.then.is_empty();
        let _ = reply.write_to(stream, CSP);
        let head_sent = Instant::now();
        for (wait, piece) in &found.then {
            if client_closed(stream, Duration::from_millis(*wait)) {
                seen.lock().unwrap()[index].closed_ms = Some(head_sent.elapsed().as_millis());
                return;
            }
            if stream.write_all(piece).is_err() {
                break;
            }
        }
    });
    (port, log)
}

/// Waits `wait` for the client to close the connection: whether it did.
/// Anything the client sends meanwhile is dropped.
fn client_closed(stream: &mut TcpStream, wait: Duration) -> bool {
    use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    let end = Instant::now() + wait;
    let mut chunk = [0u8; 4096];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        stream.set_read_timeout(Some(left)).ok();
        match stream.read(&mut chunk) {
            Ok(0) => return true,
            Ok(_) => {}
            // The wait ran out (or a signal came): wait again.
            Err(e) if matches!(e.kind(), WouldBlock | TimedOut | Interrupted) => {}
            Err(_) => return true,
        }
    }
}

/// Whether, within `within`, the client closed the connection of a
/// request for `path` before its `then` pieces were all sent.
fn closed_by_client(log: &Mutex<Vec<Seen>>, path: &str, within: Duration) -> bool {
    let end = Instant::now() + within;
    loop {
        let closed = log
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.target.split('?').next() == Some(path) && s.closed_ms.is_some());
        if closed {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The test page, whose module is `src` and whose script grants `grants`.
fn page_answer(src: &str, grants: &str) -> Answer {
    Answer {
        status: "200 OK",
        headers: "",
        content_type: "text/html; charset=utf-8",
        body: PAGE.replace("@SRC@", src).replace("@GRANTS@", grants).into_bytes(),
        then: Vec::new(),
    }
}

fn element_text<'a>(dom: &'a str, start: &str) -> &'a str {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    &dom[tag_end + 1..close]
}

/// The page at `path`, run to its end in Chrome: its root's text, its
/// console lines and the root's start tag.
fn run_page(chrome: &Path, dir: &Path, port: u16, path: &str) -> (String, String, String) {
    let profile = dir.join(format!("chrome{}", path.replace('/', "-")));
    std::fs::create_dir_all(&profile).unwrap();
    let out = chrome::run_url(chrome, &profile, &format!("http://127.0.0.1:{port}{path}"));
    let dom = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        dom.contains("</html>"),
        "{path}: Chrome ({:?}) dumped no DOM:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let violations = element_text(&dom, "<pre id=\"violations\"");
    assert!(violations.is_empty(), "{path}: CSP violations:\n{violations}");
    let root_at = dom.find("<div id=\"app\"").unwrap();
    let root_tag = dom[root_at..root_at + dom[root_at..].find('>').unwrap() + 1].to_string();
    let root =
        element_text(&dom, "<div id=\"app\"").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">");
    let console = element_text(&dom, "<pre id=\"console\"")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    (root, console, root_tag)
}

#[test]
fn page_send_posts_forms_sets_declared_headers_and_reads_every_status_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: page.send's browser test is skipped");
        return;
    };
    let dir = scratch("send");
    std::fs::write(dir.join("send.dom.lsc"), include_str!("dom_net/send.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "send.dom.mjs", "send.dom.lsc"]);
    let module = std::fs::read(dir.join("send.dom.mjs")).unwrap();
    let page = |grants: &str| page_answer("/send.mjs", grants);
    let mut routes = HashMap::new();
    routes.insert("/send".to_string(), page(GRANTS));
    // Each grant no page may hold: `main` does not start.
    let refusals = [
        (
            "/cookie",
            r#"data-lsc-posts="/api/send" data-lsc-headers="Cookie""#,
            "data-lsc-headers holds \"Cookie\", which the browser sets itself and a page cannot",
        ),
        (
            "/override",
            r#"data-lsc-posts="/api/send" data-lsc-headers="X-HTTP-Method-Override""#,
            "which would send a method the page does not declare",
        ),
        (
            "/forwarded",
            r#"data-lsc-posts="/api/send" data-lsc-headers="X-Forwarded-Host""#,
            "which some servers route by",
        ),
        (
            "/type",
            r#"data-lsc-posts="/api/send" data-lsc-headers="Content-Type""#,
            "which the body sets: page.Json or page.Form",
        ),
        (
            "/setcookie",
            r#"data-lsc-posts="/api/send" data-lsc-reply-headers="Set-Cookie""#,
            "data-lsc-reply-headers holds \"Set-Cookie\", which the browser never shows a page",
        ),
        ("/token", r#"data-lsc-posts="/api/send" data-lsc-headers="Bad/Name""#, "which is not a header name"),
        (
            "/twice",
            r#"data-lsc-posts="/api/send" data-lsc-headers="Accept accept""#,
            "data-lsc-headers holds \"accept\" twice",
        ),
    ];
    for (path, grants, _) in &refusals {
        routes.insert(path.to_string(), page(grants));
    }
    routes.insert(
        "/send.mjs".to_string(),
        Answer {
            status: "200 OK",
            headers: "",
            content_type: "text/javascript; charset=utf-8",
            body: module,
            then: Vec::new(),
        },
    );
    routes.insert(
        "/api/send".to_string(),
        answer("200 OK", "LSC-Account: pat\r\nX-Hidden: secret\r\n", br#"{"ok":1}"#),
    );
    routes.insert(
        "/api/fields".to_string(),
        answer("203 Non-Authoritative Information", "LSC-Account: pat\r\n", b"cached"),
    );
    routes.insert("/api/json".to_string(), answer("409 Conflict", "", br#"{"run":"r1"}"#));
    routes.insert("/api/me401".to_string(), answer("401 Unauthorized", "", b"no"));
    routes.insert("/api/me403".to_string(), answer("403 Forbidden", "", b"no"));
    routes.insert("/api/scan".to_string(), answer("204 No Content", "", b""));
    routes.insert("/api/moved".to_string(), answer("302 Found", "Location: /api/fields\r\n", b""));
    routes.insert("/api/utf8".to_string(), answer("200 OK", "LSC-Account: h\u{e9}llo\r\n", b"ok"));
    // A head at once, then a body that ends only after 5 s: the page stops
    // the task that waits for it long before, and the stop's abort closes
    // the connection, which the server logs (`closed_ms`) and the page
    // then reads through `/api/closed/api/slowsend`.
    routes.insert(
        "/api/slowsend".to_string(),
        Answer { then: vec![(5000, b"}".to_vec())], ..answer("200 OK", "", b"{") },
    );
    let (port, log) = serve(routes);

    let (root, console, _) = run_page(&chrome, &dir, port, "/send");
    let want = [
        r#"form: 200 {"ok":1} account=pat hidden=- headers=1"#,
        "saved: 203 cached account=pat hidden=- headers=1",
        r#"json: 409 {"run":"r1"} account=- hidden=- headers=0"#,
        "401: 401 no account=- hidden=- headers=0",
        "403: 403 no account=- hidden=- headers=0",
        "204: 204  account=- hidden=- headers=0",
        "utf8 header: error invalidData page.send /api/utf8: reply header LSC-Account's value holds more than printable ASCII, space and tab",
        "undeclared header: error sandbox page.send /api/send?discussion=msg_1: header X-Other is not one the page declares in data-lsc-headers",
        "undeclared path: error sandbox page.send: GET /api/secret is not a path the page declares in data-lsc-reads",
        "put: error sandbox page.send: PUT is not a method a page sends: GET (data-lsc-reads), POST (data-lsc-posts), PATCH (data-lsc-patches) or DELETE (data-lsc-deletes)",
        "post to a read: error sandbox page.send: POST /api/fields is not a path the page declares in data-lsc-posts",
        "get body: error invalid page.send: a GET of /api/fields carries no body",
        "newline: error invalid page.send /api/fields: header Accept's value holds more than printable ASCII, space and tab",
        "twice: error invalid page.send /api/fields: the request names header accept twice",
        "padded: error invalid page.send /api/fields: header Accept's value starts or ends with a space or tab, which fetch would strip",
        "_method: error sandbox page.send /api/send?discussion=msg_1: a form field named _method would send a method the page does not declare",
        "redirect: error sandbox page.send /api/moved: the server redirected, which a page's net never follows",
        "net.get: error permission",
        "stopped: cancelled cancelled",
        "abort: closed",
        "done",
    ];
    let got: Vec<&str> = root.lines().collect();
    assert_eq!(got, want, "the page's report (console: {console})");

    let seen = log.lock().unwrap().clone();
    let api: Vec<&Seen> = seen.iter().filter(|s| s.target.starts_with("/api/")).collect();
    let calls: Vec<String> = api.iter().map(|s| format!("{} {}", s.method, s.target)).collect();
    // Each refused request made none: only the answered ones reached the server.
    assert_eq!(
        calls,
        [
            "POST /api/send?discussion=msg_1",
            "GET /api/fields",
            "POST /api/json",
            "GET /api/me401",
            "GET /api/me403",
            "POST /api/scan",
            "GET /api/utf8",
            "GET /api/moved",
            "GET /api/me403",
            "GET /api/slowsend",
            "GET /api/closed/api/slowsend",
        ],
        "the requests the server saw"
    );
    // The stop aborted the fetch: the client closed the slow reply's
    // connection before its 5 s piece was due. Without the abort, the
    // page's `/api/closed` read holds Chrome open past that piece, and the
    // line is `abort: open`.
    let slow = api[9];
    assert!(slow.closed_ms.is_some_and(|ms| ms < 5000), "the stopped send's connection: {slow:?}");
    let send = api[0];
    assert_eq!(send.header("content-type"), Some("application/x-www-form-urlencoded"), "{send:?}");
    // Each line break as CRLF, as a browser's form submission writes it.
    assert_eq!(
        send.body, "csrfToken=t0k&text=h%C3%A9llo+w%C3%B6rld+%26+co%3D1%0D%0Ab%0D%0Ac%0D%0Ad",
        "{send:?}"
    );
    assert_eq!(send.header("accept"), Some("application/json"), "{send:?}");
    assert_eq!(send.header("sec-fetch-mode"), Some("same-origin"), "{send:?}");
    assert_eq!(send.header("origin"), Some(format!("http://127.0.0.1:{port}").as_str()), "{send:?}");
    let renew = api[1];
    assert_eq!(renew.header("lsc-fields"), Some("renew"), "{renew:?}");
    assert_eq!(renew.header("content-type"), None, "{renew:?}");
    assert_eq!(renew.body, "", "{renew:?}");
    let json = api[2];
    assert_eq!(json.header("content-type"), Some("application/json"), "{json:?}");
    assert_eq!(json.body, r#"{"a":1}"#, "{json:?}");
    let scan = api[5];
    assert_eq!(scan.header("content-type"), None, "a POST with no body names no type: {scan:?}");
    assert!(api.iter().all(|s| s.header("x-other").is_none() && s.header("x-evil").is_none()), "{api:?}");

    for (path, _, why) in &refusals {
        let (root, console, tag) = run_page(&chrome, &dir, port, path);
        assert_eq!(root, "server paint", "{path}: main ran (console: {console})");
        assert!(tag.contains("data-lsc-host=\"failed\""), "{path}: the root is not marked failed: {tag}");
        assert!(console.contains(why), "{path}: the console does not say {why:?}:\n{console}");
    }
}

#[test]
fn page_send_patches_and_deletes_only_declared_paths_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: page.send's PATCH and DELETE test is skipped");
        return;
    };
    let dir = scratch("methods");
    std::fs::write(dir.join("methods.dom.lsc"), include_str!("dom_net/methods.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "methods.dom.mjs", "methods.dom.lsc"]);
    let module = std::fs::read(dir.join("methods.dom.mjs")).unwrap();
    let page = |grants: &str| page_answer("/methods.mjs", grants);
    let mut routes = HashMap::new();
    // Only patches and deletes: `main` starts.
    routes.insert(
        "/methods".to_string(),
        page(r#"data-lsc-patches="/api/items/* /api/flags/*" data-lsc-deletes="/api/items/* /api/gone""#),
    );
    let refusals = [
        (
            "/none",
            "",
            "the page grants it no path: give this module's script data-lsc-reads=\"<paths>\", data-lsc-posts, data-lsc-patches or data-lsc-deletes",
        ),
        (
            "/badpatch",
            r#"data-lsc-patches="/api/../x""#,
            "data-lsc-patches holds \"/api/../x\", which is not a canonical same-origin path or pattern",
        ),
        (
            "/baddelete",
            r#"data-lsc-deletes="//elsewhere.example/x""#,
            "data-lsc-deletes holds \"//elsewhere.example/x\", which is not a canonical same-origin path or pattern",
        ),
    ];
    for (path, grants, _) in &refusals {
        routes.insert(path.to_string(), page(grants));
    }
    routes.insert(
        "/methods.mjs".to_string(),
        Answer {
            status: "200 OK",
            headers: "",
            content_type: "text/javascript; charset=utf-8",
            body: module,
            then: Vec::new(),
        },
    );
    routes.insert("/api/items/a1".to_string(), answer("200 OK", "", b"patched"));
    routes.insert("/api/items/a2".to_string(), answer("409 Conflict", "", br#"{"stale":1}"#));
    routes.insert("/api/gone".to_string(), answer("204 No Content", "", b""));
    let (port, log) = serve(routes);

    let (root, console, _) = run_page(&chrome, &dir, port, "/methods");
    let want = [
        "patch form: 200 patched",
        r#"patch json: 409 {"stale":1}"#,
        "delete: 200 patched",
        "delete body: error invalid page.send: a DELETE of /api/items/a1 carries no body",
        "patch a delete path: error sandbox page.send: PATCH /api/gone is not a path the page declares in data-lsc-patches",
        "delete a patch path: error sandbox page.send: DELETE /api/flags/f1 is not a path the page declares in data-lsc-deletes",
        "post a patch path: error sandbox page.send: POST /api/items/a1 is not a path the page declares in data-lsc-posts",
        "delete an empty form: error invalid page.send: a DELETE of /api/items/a1 carries no body",
        "get a patch path: error sandbox page.send: GET /api/items/a1 is not a path the page declares in data-lsc-reads",
        "lowercase: error sandbox page.send: patch is not a method a page sends: GET (data-lsc-reads), POST (data-lsc-posts), PATCH (data-lsc-patches) or DELETE (data-lsc-deletes)",
        "put: error sandbox page.send: PUT is not a method a page sends: GET (data-lsc-reads), POST (data-lsc-posts), PATCH (data-lsc-patches) or DELETE (data-lsc-deletes)",
        "net.post: error sandbox net.post: /api/items/a1 is not a path the page declares in data-lsc-posts",
        "done",
    ];
    let got: Vec<&str> = root.lines().collect();
    assert_eq!(got, want, "the page's report (console: {console})");

    let seen = log.lock().unwrap().clone();
    let api: Vec<&Seen> = seen.iter().filter(|s| s.target.starts_with("/api/")).collect();
    let calls: Vec<String> = api.iter().map(|s| format!("{} {}", s.method, s.target)).collect();
    // Each refused request made none.
    assert_eq!(
        calls,
        ["PATCH /api/items/a1", "PATCH /api/items/a2", "DELETE /api/items/a1"],
        "the requests the server saw"
    );
    let form = api[0];
    assert_eq!(form.header("content-type"), Some("application/x-www-form-urlencoded"), "{form:?}");
    assert_eq!(form.body, "enabled=true", "{form:?}");
    assert_eq!(form.header("sec-fetch-mode"), Some("same-origin"), "{form:?}");
    let json = api[1];
    assert_eq!(json.header("content-type"), Some("application/json"), "{json:?}");
    assert_eq!(json.body, r#"{"enabled":false}"#, "{json:?}");
    let gone = api[2];
    assert_eq!(gone.header("content-type"), None, "{gone:?}");
    assert_eq!(gone.body, "", "{gone:?}");

    for (path, _, why) in &refusals {
        let (root, console, tag) = run_page(&chrome, &dir, port, path);
        assert_eq!(root, "server paint", "{path}: main ran (console: {console})");
        assert!(tag.contains("data-lsc-host=\"failed\""), "{path}: the root is not marked failed: {tag}");
        assert!(console.contains(why), "{path}: the console does not say {why:?}:\n{console}");
    }
}

#[test]
fn page_stream_reads_events_as_asked_and_ends_with_its_task_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: page.stream's browser test is skipped");
        return;
    };
    let dir = scratch("stream");
    std::fs::write(dir.join("stream.dom.lsc"), include_str!("dom_net/stream.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "stream.dom.mjs", "stream.dom.lsc"]);
    let module = std::fs::read(dir.join("stream.dom.mjs")).unwrap();
    let mut routes = HashMap::new();
    routes.insert(
        "/stream".to_string(),
        page_answer(
            "/stream.mjs",
            r#"data-lsc-reads="/api/scan/* /api/plain /api/badutf8 /api/long /api/slow /api/slowread /api/short /api/closed/api/slow /api/closed/api/slowread" data-lsc-posts="/api/scan" data-lsc-headers="Accept Last-Event-ID" data-lsc-reply-headers="LSC-Run""#,
        ),
    );
    routes.insert(
        "/stream.mjs".to_string(),
        Answer {
            status: "200 OK",
            headers: "",
            content_type: "text/javascript; charset=utf-8",
            body: module,
            then: Vec::new(),
        },
    );
    let events = |headers: &'static str, body: &[u8], then: Vec<(u64, Vec<u8>)>| Answer {
        status: "200 OK",
        headers,
        content_type: "text/event-stream; charset=utf-8",
        body: body.to_vec(),
        then,
    };
    routes.insert("/api/scan".to_string(), answer("409 Conflict", "", br#"{"run":"r1"}"#));
    // The whole body at once: under Chrome's virtual time a page may not
    // wait on a body's later pieces by the clock (a pending head stops
    // virtual time, and with it the scheduler's messages; a body arriving
    // does not). A body over 64 KiB comes in 64 KiB pieces, and the "ö" of
    // "örld" sits across the first boundary; an id-only block follows.
    let mut r1 = b"event: progress\ndata: 1\n\ndata: ".to_vec();
    r1.resize(STREAM_PIECE - 1, b'x');
    r1.extend_from_slice("\u{f6}rld\nid: 7\n\nretry: 1500\n\nid: 8\n\ndata: dropped".as_bytes());
    assert_eq!(&r1[STREAM_PIECE - 1..STREAM_PIECE + 1], "\u{f6}".as_bytes());
    let big = STREAM_PIECE - 1 - b"event: progress\ndata: 1\n\ndata: ".len() + "\u{f6}rld".len();
    routes.insert("/api/scan/r1".to_string(), events("LSC-Run: r1\r\n", &r1, Vec::new()));
    routes.insert(
        "/api/plain".to_string(),
        Answer { content_type: "text/plain", ..answer("200 OK", "", b"hi") },
    );
    routes.insert("/api/badutf8".to_string(), events("", b"data: a\xff\n\n", Vec::new()));
    let mut long = b"data: ".to_vec();
    long.resize(1_200_000, b'x');
    routes.insert("/api/long".to_string(), events("", &long, Vec::new()));
    routes.insert(
        "/api/slow".to_string(),
        events("", b"data: hi\n\n", vec![(3000, b"data: late\n\n".to_vec())]),
    );
    // The stopped reader's stream: its own route, so that only the
    // reader's stop can close it, and a late piece after 5 s.
    routes.insert(
        "/api/slowread".to_string(),
        events("", b"data: hi\n\n", vec![(5000, b"data: late\n\n".to_vec())]),
    );
    routes.insert("/api/short".to_string(), events("", b"short", Vec::new()));
    let (port, log) = serve(routes);

    let (root, console, _) = run_page(&chrome, &dir, port, "/stream");
    let big = format!("event [message|{big} bytes, ending x\u{f6}rld: true|7|-]");
    let want = [
        "409 events: error invalidData page.events: the reply is a 409, not a 2xx event stream",
        r#"409 text: 409 {"run":"r1"}"#,
        "text again: error invalid page.text: this reply's body is taken already, or closed",
        "attach: 200 ok=true run=r1",
        "events twice: error invalid page.events: this reply's body is taken already, or closed",
        "event [progress|1||-]",
        big.as_str(),
        "event end",
        "last id 8 retry 1500 resume 8",
        "after the end: end",
        "plain: error invalidData page.events: the reply is \"text/plain\", not text/event-stream",
        "/api/badutf8: error invalidData page.events: the stream is not UTF-8: ",
        "/api/long: error tooLarge lsc/sse: a line is over 1 MiB",
        "slow first: hi",
        "close: true again false",
        "after close: error invalid page.events: the body is closed, or ended with the task that opened it",
        "after close again: error invalid page.events: the body is closed, or ended with the task that opened it",
        "close abort: closed",
        "opener ended: error invalid page.events: this reply's body is taken already, or closed",
        "reader stopped: close false",
        "reader abort: closed",
        "name: b and 32 hex digits of 32",
        "guessed: close false, events error invalid page.events: this reply's body is taken already, or closed",
        "forged: error invalid page.events: no reader took this body: read it with page.events or page.text",
        "then page.text: short",
        "open 16, 17th: error sandbox page.stream /api/short: the page has 16 bodies open, the most it holds: close one with page.close, or end the task that opened it",
        "after closing: short",
        "done",
    ];
    let got: Vec<&str> = root.lines().collect();
    assert_eq!(got.len(), want.len(), "the page's report:\n{root}\n(console: {console})");
    for (g, w) in got.iter().zip(want.iter()) {
        // The decoder's own words follow the bad UTF-8 line's prefix.
        let same = if w.ends_with("not UTF-8: ") { g.starts_with(w) } else { g == w };
        assert!(same, "got {g:?}, want {w:?}, in the page's report:\n{root}\n(console: {console})");
    }

    let seen = log.lock().unwrap().clone();
    let api: Vec<String> = seen
        .iter()
        .filter(|s| s.target.starts_with("/api/"))
        .map(|s| format!("{} {}", s.method, s.target))
        .collect();
    // The attach carried its declared headers; the 17th open made no request
    // (19: the opener that ended, the forged case's, 16, and after closing).
    let attach = seen.iter().find(|s| s.target == "/api/scan/r1").unwrap();
    assert_eq!(attach.header("last-event-id"), Some("6"), "{attach:?}");
    assert_eq!(attach.header("accept"), Some("text/event-stream"), "{attach:?}");
    assert_eq!(api.iter().filter(|c| c.as_str() == "GET /api/short").count(), 19, "{api:?}");
    // `page.close` and the reader's stop each aborted their fetch: the
    // client closed the connection before the late piece was due, as the
    // page's `close abort` and `reader abort` lines read back.
    for (path, due) in [("/api/slow", 3000), ("/api/slowread", 5000)] {
        let got: Vec<&Seen> = seen.iter().filter(|s| s.target == path).collect();
        assert_eq!(got.len(), 1, "{path}: {api:?}");
        assert!(got[0].closed_ms.is_some_and(|ms| ms < due), "{path}'s connection: {:?}", got[0]);
    }
}

#[test]
fn page_send_bytes_reads_binary_bodies_and_every_status_under_send_s_rules_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: page.sendBytes's browser test is skipped");
        return;
    };
    let dir = scratch("send-bytes");
    std::fs::write(dir.join("send_bytes.dom.lsc"), include_str!("dom_net/send_bytes.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "send_bytes.dom.mjs", "send_bytes.dom.lsc"]);
    let module = std::fs::read(dir.join("send_bytes.dom.mjs")).unwrap();
    let mut routes = HashMap::new();
    routes.insert(
        "/bytes".to_string(),
        page_answer(
            "/bytes.mjs",
            r#"data-lsc-reads="/api/tile /api/long /api/missing /api/broken /api/big /api/moved /api/oddheader /api/slowtile /api/closed/api/slowtile" data-lsc-posts="/api/tiles /api/tiles/none" data-lsc-headers="Accept" data-lsc-reply-headers="LSC-Account""#,
        ),
    );
    routes.insert(
        "/bytes.mjs".to_string(),
        Answer {
            status: "200 OK",
            headers: "",
            content_type: "text/javascript; charset=utf-8",
            body: module,
            then: Vec::new(),
        },
    );
    let tile = |status: &'static str, headers: &'static str, body: &[u8]| Answer {
        content_type: "application/x-protobuf",
        ..answer(status, headers, body)
    };
    // Bytes that are not UTF-8: a lone NUL, 0xFF and a stray continuation byte.
    routes.insert(
        "/api/tile".to_string(),
        tile("200 OK", "LSC-Account: pat\r\nX-Hidden: secret\r\n", b"\x00\xff\x80"),
    );
    // Over 64 KiB, so the browser hands it over in pieces.
    let long: Vec<u8> = (0..200_000usize).map(|i| ((i * 7) % 256) as u8).collect();
    routes.insert("/api/long".to_string(), tile("200 OK", "", &long));
    routes.insert("/api/tiles".to_string(), tile("201 Created", "", b"\xc3\x28"));
    routes.insert("/api/tiles/none".to_string(), tile("204 No Content", "", b""));
    routes.insert(
        "/api/broken".to_string(),
        tile("500 Internal Server Error", "LSC-Account: pat\r\n", b"\xff"),
    );
    // One byte past 16 MiB.
    routes.insert("/api/big".to_string(), tile("200 OK", "", &vec![0u8; 16 * 1024 * 1024 + 1]));
    routes.insert("/api/moved".to_string(), tile("302 Found", "Location: /api/tile\r\n", b""));
    routes.insert("/api/oddheader".to_string(), tile("200 OK", "LSC-Account: h\u{e9}llo\r\n", b"\x00"));
    // A head at once, then a body that ends only after 5 s: the page stops
    // the task that waits for it long before, and the stop's abort closes
    // the connection, which the server logs (`closed_ms`) and the page
    // then reads through `/api/closed/api/slowtile`.
    routes.insert(
        "/api/slowtile".to_string(),
        Answer { then: vec![(5000, b"\x02".to_vec())], ..tile("200 OK", "", b"\x01") },
    );
    let (port, log) = serve(routes);

    let (root, console, _) = run_page(&chrome, &dir, port, "/bytes");
    let want = [
        "tile: 200 ok=true 00ff80 account=pat hidden=- headers=1",
        "long: 200 ok=true 200000 bytes account=- hidden=- headers=0 patterned=true",
        "post: 201 ok=true c328 account=- hidden=- headers=0",
        "204: 204 ok=true  account=- hidden=- headers=0",
        "404: 404 ok=false 6e6f account=- hidden=- headers=0",
        "500: 500 ok=false ff account=pat hidden=- headers=1",
        "big: error tooLarge page.sendBytes /api/big: the reply is over 16 MiB",
        "redirect: error sandbox page.sendBytes /api/moved: the server redirected, which a page's net never follows",
        "odd header: error invalidData page.sendBytes /api/oddheader: reply header LSC-Account's value holds more than printable ASCII, space and tab",
        "undeclared path: error sandbox page.sendBytes: GET /api/secret is not a path the page declares in data-lsc-reads",
        "undeclared header: error sandbox page.sendBytes /api/tile: header X-Other is not one the page declares in data-lsc-headers",
        "put: error sandbox page.sendBytes: PUT is not a method a page sends: GET (data-lsc-reads), POST (data-lsc-posts), PATCH (data-lsc-patches) or DELETE (data-lsc-deletes)",
        "post to a read: error sandbox page.sendBytes: POST /api/tile is not a path the page declares in data-lsc-posts",
        "get body: error invalid page.sendBytes: a GET of /api/tile carries no body",
        "stopped: cancelled cancelled",
        "abort: closed",
        "done",
    ];
    let got: Vec<&str> = root.lines().collect();
    assert_eq!(got, want, "the page's report (console: {console})");

    let seen = log.lock().unwrap().clone();
    let api: Vec<&Seen> = seen.iter().filter(|s| s.target.starts_with("/api/")).collect();
    let calls: Vec<String> = api.iter().map(|s| format!("{} {}", s.method, s.target)).collect();
    // Each refused request made none; the stopped one was sent once.
    assert_eq!(
        calls,
        [
            "GET /api/tile",
            "GET /api/long",
            "POST /api/tiles",
            "POST /api/tiles/none",
            "GET /api/missing",
            "GET /api/broken",
            "GET /api/big",
            "GET /api/moved",
            "GET /api/oddheader",
            "GET /api/slowtile",
            "GET /api/closed/api/slowtile",
        ],
        "the requests the server saw"
    );
    // The stop aborted the fetch: the client closed the tile's connection
    // before its 5 s piece was due. Without the abort, the page's
    // `/api/closed` read holds Chrome open past that piece, and the line
    // is `abort: open`.
    let slow = api[9];
    assert!(slow.closed_ms.is_some_and(|ms| ms < 5000), "the stopped tile's connection: {slow:?}");
    let first = api[0];
    assert_eq!(first.header("accept"), Some("application/x-protobuf"), "{first:?}");
    assert_eq!(first.header("sec-fetch-mode"), Some("same-origin"), "{first:?}");
    let posted = api[2];
    assert_eq!(posted.header("content-type"), Some("application/x-www-form-urlencoded"), "{posted:?}");
    assert_eq!(posted.body, "z=3", "{posted:?}");
}

/// `net.request` is lsc/page's alone, as `dom.take` is, and `page.send`
/// a page's alone.
#[test]
fn net_request_is_lsc_page_s_and_page_send_a_page_s() {
    let dir = scratch("checker");
    std::fs::write(
        dir.join("raw.dom.lsc"),
        "fn main[dom, net]():\n  got <= net.request(\"GET\", \"/a\", \"none\", \"\", [], [])\n  if got is IoError: dom.writeText(got.message)\n",
    )
    .unwrap();
    refuses(&dir, &["check", "raw.dom.lsc"], "`net.request` is lsc/page's, and `main` is not");
    refuses(&dir, &["check", "raw.dom.lsc"], "page.send(page.Request(");
    std::fs::write(
        dir.join("node.lsc"),
        "fn main[net, log]():\n  got <= net.request(\"GET\", \"/a\", \"none\", \"\", [], [])\n  if got is IoError: log(got.message)\n",
    )
    .unwrap();
    refuses(&dir, &["check", "node.lsc"], "`net.request` is a page's: target `native` has no `net.request`");
    std::fs::write(
        dir.join("ok.dom.lsc"),
        "import lsc/page\n\nfn main[dom, net]():\n  r <= page.send(page.Request(path: \"/a\"))\n  if r is IoError: dom.writeText(r.message) else: dom.writeText(f'${r.status}')\n",
    )
    .unwrap();
    passes(&dir, &["check", "ok.dom.lsc"]);
    // `page.sendBytes`'s `net.requestBytes` is lsc/page's too.
    std::fs::write(
        dir.join("raw_bytes.dom.lsc"),
        "fn main[dom, net]():\n  got <= net.requestBytes(\"GET\", \"/a\", \"none\", \"\", [], [])\n  if got is IoError: dom.writeText(got.message)\n",
    )
    .unwrap();
    refuses(&dir, &["check", "raw_bytes.dom.lsc"], "`net.requestBytes` is lsc/page's, and `main` is not");
    refuses(&dir, &["check", "raw_bytes.dom.lsc"], "page.sendBytes(page.Request(");
    std::fs::write(
        dir.join("ok_bytes.dom.lsc"),
        "import lsc/page\n\nfn main[dom, net]():\n  r <= page.sendBytes(page.Request(path: \"/a\"))\n  if r is IoError: dom.writeText(r.message) else: dom.writeText(f'${r.status} ${r.body.hex()} ${r.ok()}')\n",
    )
    .unwrap();
    passes(&dir, &["check", "ok_bytes.dom.lsc"]);
    // F11's operations are lsc/page's too.
    std::fs::write(
        dir.join("chunk.dom.lsc"),
        "fn main[dom, net]():\n  got <= net.chunk(\"b1\")\n  if got is IoError: dom.writeText(got.message)\n",
    )
    .unwrap();
    refuses(&dir, &["check", "chunk.dom.lsc"], "`net.chunk` is lsc/page's, and `main` is not");
    refuses(&dir, &["check", "chunk.dom.lsc"], "page.stream(page.Request(");
    std::fs::write(
        dir.join("close.dom.lsc"),
        "fn main[dom, net]():\n  dom.writeText(net.close(\"b1\").text())\n",
    )
    .unwrap();
    refuses(&dir, &["check", "close.dom.lsc"], "`net.close` is lsc/page's, and `main` is not");
    std::fs::write(
        dir.join("stream.dom.lsc"),
        "import lsc/page\n\nfn main[dom, net]():\n  s <= page.stream(page.Request(path: \"/a\"))\n  if s is IoError: dom.writeText(s.message) else: dom.writeText(f'${page.close(s)}')\n",
    )
    .unwrap();
    passes(&dir, &["check", "stream.dom.lsc"]);
}
