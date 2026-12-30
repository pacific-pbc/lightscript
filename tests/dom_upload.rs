//! `ui.upload` in lsc/page's loop, in headless Chrome, driven over the
//! DevTools protocol (tests/support/cdp.rs): tests/dom_upload/upload.dom.lsc,
//! served with a loopback server that keeps every request it gets.
//!
//! The page holds two instances of one component, `a` and `b`, each with its
//! own file input `photos`, and a file input `photos` of the app's own. The
//! files are picked as the browser's picker sets them
//! (`DOM.setFileInputFiles`). Each check names what it does:
//! - an upload with no files makes no request and fails, naming the
//!   instance's own input, though the other instance's input and the app's
//!   hold files;
//! - an upload naming an input the view lacks, or its text field, a field
//!   that takes the input's own name or `_method`, or a path the page does
//!   not declare, makes no request and fails, with a reason that names no
//!   file;
//! - an upload sends one `multipart/form-data` POST to its path: its fields
//!   first, in order, then each file under the input's name with its name,
//!   its type and its bytes as picked; the app gets the reply's body;
//! - two instances of one component each send only their own input's files;
//! - a file `ui.filesEdit` removed is not sent: the list is read as it sends;
//! - an upload whose server answers 403 sends its body and ends in `fail`,
//!   naming the status, not in `ok`;
//! - an upload naming a file input with `on_files` but no `name`, or an input
//!   taken out of the view, makes no request and fails;
//! - privacy: no console line holds a file's name, and none is written at all;
//! - a page that calls no `on_files` (tests/dom_upload/bare.dom.lsc) carries
//!   no files runtime, and may draw no file input, so its upload makes no
//!   request and fails.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs);
//! `LSC_SKIP_CHROME=1` skips it.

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

use cdp::{Cdp, json_string};
use dom_server::Reply;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The page: the module, with the three paths it may post to. `lscLog(job)`
/// gives an instance's lines once they have settled, each quote, backslash
/// and character past ASCII written as `<U+XXXX>`, so the protocol's reader
/// takes it as it is.
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>upload</title>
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
const lscRaw = (job) => {
  const f = document.querySelector("[data-up=" + job + "]");
  return f === null ? null : f.dataset.log;
};
window.lscReady = async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    if (lscRaw("a") !== null && (lscRaw("b") !== null || location.pathname === "/bare.html")) return "ready";
    await lscSleep(10);
  }
  return "lsc-error: no instances after 60 s, console: " + lscSafe(window.lscConsole.join(" / "));
};
// An instance's log once the loop has settled: the same for 300 ms on end,
// read every 50 ms, for up to 10 s.
window.lscLog = async (job) => {
  let last = lscRaw(job);
  let still = 0;
  for (let waited = 0; waited < 10000 && still < 6; waited += 50) {
    await lscSleep(50);
    const now = lscRaw(job);
    still = now === last ? still + 1 : 0;
    last = now;
  }
  return lscSafe(last === null ? "<none>" : last);
};
// Whether no element has the id `id`, waiting up to 5 s for the view to drop it.
window.lscGone = async (id) => {
  for (let waited = 0; waited < 5000; waited += 10) {
    if (document.getElementById(id) === null) return "true";
    await lscSleep(10);
  }
  return "false";
};
window.lscConsoleText = () => lscSafe(window.lscConsole.join(" / "));
// The view id of an instance's file input, as the page writes it
// (`<mount>-photos`).
window.lscInput = (job) => {
  const id = document.querySelector("[data-up=" + job + "] input[type=file][id$='-photos']").id;
  return id.startsWith("lsc-app-") ? id.slice(8) : "unscoped " + id;
};
// The middle of an instance's button, as "x y" in CSS px.
window.lscCenter = (job, id) => {
  const el = document.querySelector("[data-up=" + job + "] button[id$='-" + id + "']");
  if (el === null) return "no button " + id + " in " + lscSafe(document.getElementById("app").innerHTML.slice(0, 3000));
  const r = el.getBoundingClientRect();
  return Math.round(r.left + r.width / 2) + " " + Math.round(r.top + r.height / 2);
};
</script>
<script type="module" src="/upload.dom.mjs" data-lsc-root="app" data-lsc-posts="/jobs/a/photos /jobs/b/photos /jobs/denied/photos"></script>
"##;

/// The whole run's wall-clock limit.
const LIMIT: Duration = Duration::from_secs(180);

/// The bytes of the first file: a PNG's signature, then bytes that are no
/// text, so a body that carried only the name, or text, fails.
const PNG: &[u8] =
    &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff, 0x10, 0x80, 0x7f, 0x0d, 0x0a];

/// The files the tests pick, written into the test's folder.
const FILES: [(&str, &[u8]); 4] = [
    ("porch.png", PNG),
    ("back door.jpg", b"second photo"),
    ("b-only.txt", b"instance b"),
    ("app-own.txt", b"the app's own"),
];

/// The names no console line may hold.
const NAMES: [&str; 4] = ["porch", "back door", "b-only", "app-own"];

/// Builds both pages into a directory of the test's own.
fn build() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dom_upload-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("upload.dom.lsc"), include_str!("dom_upload/upload.dom.lsc")).unwrap();
    std::fs::write(dir.join("bare.dom.lsc"), include_str!("dom_upload/bare.dom.lsc")).unwrap();
    for page in ["upload", "bare"] {
        let built = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["build", "--target", "dom", "-o", &format!("{page}.dom.mjs"), &format!("{page}.dom.lsc")])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "the {page} page did not build:\n{}{}",
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
    }
    for (name, bytes) in FILES {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    dir
}

/// One request as the server saw it, its body as bytes.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    target: String,
    content_type: String,
    body: Vec<u8>,
}

/// Serves both pages and their modules via `tests/support/dom_server.rs`,
/// answers a POST with "stored" and its path's job (or, to the job `denied`,
/// 403), and keeps each request.
fn serve(modules: [Vec<u8>; 2]) -> (u16, Arc<Mutex<Vec<Seen>>>) {
    let module = Arc::new(modules);
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&log);
    let port = dom_server::listen(move |req, stream| {
        let content_type = req.header("content-type").unwrap_or_default().to_string();
        let mut reply = match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/page.html") => Reply::ok("text/html; charset=utf-8", PAGE.as_bytes()),
            ("GET", "/upload.dom.mjs") => Reply::ok("text/javascript", module[0].clone()),
            ("GET", "/bare.html") => Reply::ok(
                "text/html; charset=utf-8",
                PAGE.replace("/upload.dom.mjs", "/bare.dom.mjs").into_bytes(),
            ),
            ("GET", "/bare.dom.mjs") => Reply::ok("text/javascript", module[1].clone()),
            ("POST", "/jobs/denied/photos") => {
                Reply::status("403 Forbidden", "text/plain", b"denied".as_slice())
            }
            ("POST", t) => {
                let job = t.trim_start_matches("/jobs/").split('/').next().unwrap_or("");
                Reply::ok("text/plain", format!("stored {job}").into_bytes())
            }
            _ => Reply::not_found(),
        };
        reply.nosniff = false;
        seen.lock().unwrap().push(Seen {
            method: req.method,
            target: req.target,
            content_type,
            body: req.body,
        });
        let _ = reply.write_to(stream, "");
    });
    (port, log)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The parts of a `multipart/form-data` body, in order: each part's head
/// and its bytes. `None` when it is not one.
fn parts(post: &Seen) -> Option<Vec<(String, Vec<u8>)>> {
    let boundary = post.content_type.strip_prefix("multipart/form-data; boundary=")?;
    let open = format!("--{boundary}\r\n").into_bytes();
    let close = format!("--{boundary}--\r\n").into_bytes();
    let mut body = post.body.as_slice();
    if !body.ends_with(&close) {
        return None;
    }
    body = &body[..body.len() - close.len()];
    let mut out = Vec::new();
    while !body.is_empty() {
        body = body.strip_prefix(open.as_slice())?;
        let head_end = find(body, b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&body[..head_end]).to_string();
        body = &body[head_end + 4..];
        let next = find(body, format!("\r\n--{boundary}").as_bytes()).map(|at| at + 2).unwrap_or(body.len());
        let value = body[..next].strip_suffix(b"\r\n")?.to_vec();
        out.push((head, value));
        body = &body[next..];
    }
    Some(out)
}

/// A field's part, as `parts` gives it.
fn field(name: &str, value: &str) -> (String, Vec<u8>) {
    (format!("Content-Disposition: form-data; name=\"{name}\""), value.as_bytes().to_vec())
}

/// A file's part under the input's name `photos`.
fn file(name: &str, kind: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    (
        format!(
            "Content-Disposition: form-data; name=\"photos\"; filename=\"{name}\"\r\nContent-Type: {kind}"
        ),
        bytes.to_vec(),
    )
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

    /// Instance `job`'s last line.
    fn last(&mut self, job: &str) -> Result<String, String> {
        let log = self.eval(&format!("window.lscLog({})", json_string(job)))?;
        Ok(log.rsplit(" | ").next().unwrap_or("").to_string())
    }

    /// A trusted click on instance `job`'s button `id`.
    fn press(&mut self, job: &str, id: &str) -> Result<(), String> {
        let at = self.eval(&format!("window.lscCenter({}, {})", json_string(job), json_string(id)))?;
        let (x, y) = at.split_once(' ').ok_or_else(|| format!("no center of {job} {id}: {at}"))?;
        let x = x.parse().map_err(|e| format!("{at}: {e}"))?;
        let y = y.parse().map_err(|e| format!("{at}: {e}"))?;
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
}

/// Collects what is wrong: `got` against `want`, with what was done.
fn want(wrong: &mut Vec<String>, what: &str, got: &str, want: &str) {
    println!("{what}: {got}");
    if got != want {
        wrong.push(format!("{what}: got {got:?}, want {want:?}"));
    }
}

/// The POSTs the server has had so far.
fn posts(log: &Mutex<Vec<Seen>>) -> Vec<Seen> {
    log.lock().unwrap().iter().filter(|s| s.method == "POST").cloned().collect()
}

/// Checks that the POST numbered `n` went to `target` with exactly `expected`.
fn want_post(
    wrong: &mut Vec<String>,
    log: &Mutex<Vec<Seen>>,
    n: usize,
    what: &str,
    target: &str,
    expected: &[(String, Vec<u8>)],
) {
    let all = posts(log);
    let Some(post) = all.get(n) else {
        wrong.push(format!("{what}: no POST number {n}; the server had {}", all.len()));
        return;
    };
    println!("{what}: POST {} {} ({} bytes)", post.target, post.content_type, post.body.len());
    if post.target != target {
        wrong.push(format!("{what}: posted to {}, want {target}", post.target));
    }
    match parts(post) {
        None => wrong.push(format!(
            "{what}: not a multipart body ({}):\n{}",
            post.content_type,
            String::from_utf8_lossy(&post.body)
        )),
        Some(got) if got != expected => wrong.push(format!(
            "{what}: the parts were {:?}, want {:?}",
            got.iter().map(|(h, v)| format!("{h} / {}", String::from_utf8_lossy(v))).collect::<Vec<_>>(),
            expected.iter().map(|(h, v)| format!("{h} / {}", String::from_utf8_lossy(v))).collect::<Vec<_>>()
        )),
        Some(_) => {}
    }
}

fn drive(
    cdp: &mut Cdp,
    dir: &Path,
    port: u16,
    log: &Mutex<Vec<Seen>>,
    wrong: &mut Vec<String>,
) -> Result<(), String> {
    let session = cdp.open(&format!("http://127.0.0.1:{port}/page.html"))?;
    let mut tab = Tab { cdp, session, dir };
    let ready = tab.eval("window.lscReady()")?;
    if ready != "ready" {
        return Err(ready);
    }
    let a = tab.eval("window.lscInput(\"a\")")?;
    let b = tab.eval("window.lscInput(\"b\")")?;
    println!("the instances' inputs: {a} and {b}");
    if !a.ends_with("-photos") || !b.ends_with("-photos") || a == b {
        wrong.push(format!("the instances' inputs are not each their own: {a} and {b}"));
    }
    let token = [field("csrfToken", "t0k3n")];
    // The app's own input and instance a's hold files; b's holds none.
    tab.pick("#lsc-app-photos", &["app-own.txt"])?;
    tab.pick(&format!("#lsc-app-{a}"), &["porch.png", "back door.jpg"])?;
    tab.press("b", "send")?;
    want(
        wrong,
        "b: an upload with no files",
        &tab.last("b")?,
        &format!("fail page.send /jobs/b/photos: file input <U+0022>{b}<U+0022> holds no files"),
    );
    let mount_a = a.trim_end_matches("-photos");
    tab.press("a", "ghost")?;
    want(
        wrong,
        "a: an upload naming an input its view lacks",
        &tab.last("a")?,
        &format!("fail page.send /jobs/a/photos: no file input <U+0022>{mount_a}-nope<U+0022>"),
    );
    tab.press("a", "text")?;
    want(
        wrong,
        "a: an upload naming its text field",
        &tab.last("a")?,
        &format!("fail page.send /jobs/a/photos: no file input <U+0022>{mount_a}-note<U+0022>"),
    );
    tab.press("a", "clash")?;
    want(
        wrong,
        "a: a field under the input's own name",
        &tab.last("a")?,
        "fail page.send /jobs/a/photos: an upload's field may not be named photos",
    );
    tab.press("a", "method")?;
    want(
        wrong,
        "a: a field that would send another method",
        &tab.last("a")?,
        "fail page.send /jobs/a/photos: an upload's field may not be named _Method",
    );
    tab.press("a", "stray")?;
    want(
        wrong,
        "a: a path the page does not declare",
        &tab.last("a")?,
        "fail page.send: POST /jobs/stray/photos is not a path the page declares in data-lsc-posts",
    );
    want(wrong, "none of those made a request", &posts(log).len().to_string(), "0");
    // Instance a's upload: its fields first, then its two files as picked.
    tab.press("a", "send")?;
    want(wrong, "a: an upload", &tab.last("a")?, "ok stored a");
    let mut first = vec![token[0].clone(), field("job", "a")];
    first.push(file("porch.png", "image/png", PNG));
    first.push(file("back door.jpg", "image/jpeg", b"second photo"));
    want_post(wrong, log, 0, "a: the upload's body", "/jobs/a/photos", &first);
    // Instance b's, of its own file only.
    tab.pick(&format!("#lsc-app-{b}"), &["b-only.txt"])?;
    tab.press("b", "send")?;
    want(wrong, "b: an upload", &tab.last("b")?, "ok stored b");
    let second = vec![token[0].clone(), field("job", "b"), file("b-only.txt", "text/plain", b"instance b")];
    want_post(wrong, log, 1, "b: the upload's body, its own file only", "/jobs/b/photos", &second);
    // A removal holds: the list is read as the upload sends.
    tab.press("a", "remove")?;
    tab.press("a", "send")?;
    want(wrong, "a: an upload after a removal", &tab.last("a")?, "ok stored a");
    let third =
        vec![token[0].clone(), field("job", "a"), file("back door.jpg", "image/jpeg", b"second photo")];
    want_post(wrong, log, 2, "a: the upload after removing the first file", "/jobs/a/photos", &third);
    // A 403 sends its body, then ends in `fail`, naming the status.
    tab.press("a", "denied")?;
    want(
        wrong,
        "a: an upload the server refuses",
        &tab.last("a")?,
        "fail page.run: the upload to /jobs/denied/photos got status 403",
    );
    want_post(wrong, log, 3, "a: the refused upload's body", "/jobs/denied/photos", &third);
    // An input with `on_files` and files, but no `name`.
    tab.pick(&format!("#lsc-app-{mount_a}-plain"), &["porch.png"])?;
    tab.press("a", "nameless")?;
    want(
        wrong,
        "a: an upload naming an input with no name",
        &tab.last("a")?,
        &format!("fail page.send /jobs/a/photos: file input <U+0022>{mount_a}-plain<U+0022> has no name"),
    );
    // b's input, which held a file, leaves b's view: none is there to send.
    tab.press("b", "hide")?;
    let gone = tab.eval(&format!("window.lscGone(\"lsc-app-{b}\")"))?;
    want(wrong, "b: its input has left the page", &gone, "true");
    tab.press("b", "send")?;
    want(
        wrong,
        "b: an upload after its input left the view",
        &tab.last("b")?,
        &format!("fail page.send /jobs/b/photos: no file input <U+0022>{b}<U+0022>"),
    );
    want(wrong, "four requests in all", &posts(log).len().to_string(), "4");
    for post in posts(log) {
        if find(&post.body, b"app-own").is_some() || find(&post.body, b"the app's own").is_some() {
            wrong.push(format!("an upload to {} sent the app's own input's file", post.target));
        }
    }
    let console = tab.eval("window.lscConsoleText()")?;
    for name in NAMES {
        if console.contains(name) {
            wrong.push(format!("a console line holds the name {name:?}: {console}"));
        }
    }
    if !console.is_empty() {
        wrong.push(format!("the page wrote console lines: {console}"));
    }
    // A page with no files runtime refuses a "files" body.
    tab.session = tab.cdp.open(&format!("http://127.0.0.1:{port}/bare.html"))?;
    let ready = tab.eval("window.lscReady()")?;
    if ready != "ready" {
        return Err(format!("the bare page: {ready}"));
    }
    tab.press("a", "send")?;
    want(
        wrong,
        "bare: an upload on a page with no files runtime",
        &tab.last("a")?,
        "fail page.send /jobs/a/photos: the page draws no file input",
    );
    want(wrong, "bare: it made no request", &posts(log).len().to_string(), "4");
    let console = tab.eval("window.lscConsoleText()")?;
    if !console.is_empty() {
        wrong.push(format!("the bare page wrote console lines: {console}"));
    }
    Ok(())
}

/// Runs the page in Chrome. Once more without the sandbox if a Linux kernel
/// refuses Chrome's, as tests/browser_real_time.rs does.
fn run(chrome: &Path, dir: &Path, deadline: Instant) -> Result<Vec<String>, String> {
    let modules = ["upload", "bare"].map(|page| std::fs::read(dir.join(format!("{page}.dom.mjs"))).unwrap());
    Cdp::run(chrome, dir, deadline, |cdp| {
        let (port, log) = serve(modules.clone());
        let mut wrong = Vec::new();
        drive(cdp, dir, port, &log, &mut wrong)?;
        Ok(wrong)
    })
}

#[test]
fn a_mounted_upload_sends_its_own_input_s_files() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the upload test is skipped");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;
    let wrong = run(&chrome, &dir, deadline).unwrap_or_else(|e| panic!("{e}"));
    assert!(wrong.is_empty(), "ui.upload:\n{}", wrong.join("\n"));
}
