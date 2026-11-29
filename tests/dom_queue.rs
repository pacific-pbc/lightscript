//! A page's send queue that waits out the network:
//! tests/dom_queue/queue.dom.lsc, built with `lsc build --target dom`, runs
//! lsc/outbox's `Queue` through lsc/page's `loadQueue`, `saveQueue` and
//! `post` in headless Chrome under the host app's CSP and Trusted Types,
//! served over loopback HTTP, with tests/dom_queue/driver.js playing the
//! user and the browser's `onLine`:
//!
//! 1. `offline`: two sends while offline show as waiting at once, are
//!    saved in the page's storage, and reach the server not at all; once
//!    the page is online they go, each once, in order, with its key in
//!    `Idempotency-Key`;
//! 2. `reload`: a send left waiting when the page goes (offline) is read
//!    back from storage by the next load (online), which sends it once;
//! 3. `page.post`'s outcomes, online, one send each: `retry`, a 503 then a
//!    200, sent after one retry under the same key; `drop`, a first
//!    attempt whose connection closes with no answer (an `IoError`, no
//!    answer the server may have), sent after one retry; `refuse`, a 422,
//!    failed and not retried; `nogrant`, a page whose script grants no
//!    `Idempotency-Key` header, whose request is never made
//!    (`SandboxError`), failed;
//! 4. `owner`: alice queues a send offline; bob, online, loads the page
//!    next, and alice's queue is dropped from storage, said on the page,
//!    and never posted.
//!
//! 5. `nobody`: alice queues a send offline; the page reloads while
//!    `/api/me` does not answer, says so, sends nothing, and leaves alice's
//!    queue in storage.
//!
//! The reload, owner and nobody pages load twice in one Chrome run: the
//! driver reloads the page, keeping its report in sessionStorage.
//! `/api/me` names who is signed in: alice, until the driver asks
//! `/api/become/bob`, or `/api/become/nobody`, after which it answers 503.
//!
//! No page records a CSP violation. The server keeps the `Idempotency-Key`
//! of each `POST /api/send`, and `/api/sends` lists them; the list is
//! cleared before each page. A missing Chrome is fetched, or fails the
//! test (tests/support/chrome.rs).
//!
//! `measure_a_save_at_the_cap_in_chrome`, ignored by default, is a
//! measurement, not a check: tests/dom_queue/measure.dom.lsc times what a
//! queue filled to `outbox.saved_max_units` (131,072) costs a page, and one
//! filled to twice that, 262,144, the cap before it, to compare, over CDP with the CPU as it is and
//! slowed 4 and 6 times: three rounds, the two caps taking turns, each line
//! printed with the host's load average. Run it with
//! `cargo nextest run --test dom_queue --run-ignored only --no-capture`.

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/cdp.rs"]
mod cdp;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_queue")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn passes(dir: &Path, args: &[&str]) {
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
}

/// The host app's Content Security Policy as a script page gets it (tests/dom_app.rs).
const CSP: &str = "default-src 'none'; script-src 'nonce-q1n0nce'; style-src 'self' 'nonce-q1n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// The page: it records each CSP violation and each console error line,
/// runs the driver, then loads the module with the queue's grants: its
/// post path, the `Idempotency-Key` header and its storage prefix.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>queue</title>
</head>
<body>
<pre id="violations"></pre>
<script nonce="q1n0nce">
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
<script nonce="q1n0nce">@DRIVER@</script>
<script type="module" nonce="q1n0nce" src="/queue.mjs" data-lsc-root="app" data-lsc-reads="/api/me" data-lsc-posts="/api/send" @HEADERS@ data-lsc-storage="q"></script>
</body>
</html>
"#;

/// The measure page: its module and nothing else, with a storage prefix.
const MEASURE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>measure</title>
</head>
<body>
<div id="app">server paint</div>
<script type="module" nonce="q1n0nce" src="/measure.mjs" data-lsc-root="app" data-lsc-storage="m"></script>
</body>
</html>
"#;

/// What the server has: the module, the measure page's module, the keys of the sends it took, the
/// mode of the page being run, which says how it answers a send, and who
/// `/api/me` says is signed in.
struct Site {
    module: Vec<u8>,
    measure: Mutex<Vec<u8>>,
    sends: Mutex<Vec<String>>,
    mode: Mutex<String>,
    me: Mutex<String>,
}

fn serve(site: Arc<Site>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let site = Arc::clone(&site);
            std::thread::spawn(move || respond(stream, &site));
        }
    });
    port
}

fn respond(mut stream: TcpStream, site: &Site) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let mut head = Vec::new();
    let mut chunk = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
        if head.len() > 1 << 16 {
            return;
        }
    }
    let head = String::from_utf8_lossy(&head).to_string();
    let mut parts = head.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("");
    let path = target.split('?').next().unwrap_or("").to_string();
    let key = head
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.trim().eq_ignore_ascii_case("idempotency-key").then(|| value.trim().to_string())
        })
        .unwrap_or_default();
    let (status, content_type, body): (&str, &str, Vec<u8>) = match (method.as_str(), path.as_str()) {
        (_, "/queue.mjs") => ("200 OK", "text/javascript; charset=utf-8", site.module.clone()),
        (_, "/measure.mjs") => {
            ("200 OK", "text/javascript; charset=utf-8", site.measure.lock().unwrap().clone())
        }
        (_, "/measure") => ("200 OK", "text/html; charset=utf-8", MEASURE.as_bytes().to_vec()),
        ("POST", "/api/send") => {
            let first = {
                let mut sends = site.sends.lock().unwrap();
                sends.push(key);
                sends.len() == 1
            };
            let mode = site.mode.lock().unwrap().clone();
            match (mode.as_str(), first) {
                ("retry", true) => ("503 Service Unavailable", "application/json", b"{}".to_vec()),
                // No answer at all: the connection closes.
                ("drop", true) => return,
                ("refuse", _) => ("422 Unprocessable Content", "application/json", b"{}".to_vec()),
                _ => ("200 OK", "application/json", b"{}".to_vec()),
            }
        }
        (_, "/api/me") => {
            let me = site.me.lock().unwrap().clone();
            if me.is_empty() {
                ("503 Service Unavailable", "text/plain", b"no session".to_vec())
            } else {
                ("200 OK", "text/plain", me.into_bytes())
            }
        }
        (_, "/api/become/bob") => {
            *site.me.lock().unwrap() = "bob".to_string();
            ("200 OK", "text/plain", b"ok".to_vec())
        }
        (_, "/api/become/nobody") => {
            site.me.lock().unwrap().clear();
            ("200 OK", "text/plain", b"ok".to_vec())
        }
        (_, "/api/sends") => ("200 OK", "text/plain", site.sends.lock().unwrap().join(" ").into_bytes()),
        (_, "/pause") => {
            std::thread::sleep(Duration::from_millis(20));
            ("200 OK", "text/plain", b"ok".to_vec())
        }
        (_, p) if p.starts_with("/page/") => {
            let mode = &p["/page/".len()..];
            let headers = if mode == "nogrant" { "" } else { r#"data-lsc-headers="Idempotency-Key""# };
            let page = PAGE
                .replace("@MODE@", mode)
                .replace("@HEADERS@", headers)
                .replace("@DRIVER@", include_str!("dom_queue/driver.js"));
            ("200 OK", "text/html; charset=utf-8", page.into_bytes())
        }
        _ => ("404 Not Found", "text/plain", b"no".to_vec()),
    };
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    if content_type.starts_with("text/html") {
        out.push_str(&format!("Content-Security-Policy: {CSP}\r\n"));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(&body);
    stream.write_all(&bytes).ok();
}

fn element_text<'a>(dom: &'a str, start: &str) -> &'a str {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    &dom[tag_end + 1..close]
}

#[test]
fn a_send_queued_offline_waits_and_goes_once_online() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the send queue's browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    std::fs::write(dir.join("queue.dom.lsc"), include_str!("dom_queue/queue.dom.lsc")).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "queue.dom.mjs", "queue.dom.lsc"]);
    let module = std::fs::read(dir.join("queue.dom.mjs")).unwrap();
    let site = Arc::new(Site {
        module,
        measure: Mutex::new(Vec::new()),
        sends: Mutex::new(Vec::new()),
        mode: Mutex::new(String::new()),
        me: Mutex::new(String::new()),
    });
    let port = serve(Arc::clone(&site));

    let mut failures = Vec::new();
    for (mode, profile, want) in [
        ("offline", "chrome-offline", 9),
        ("reload", "chrome-reload", 5),
        ("retry", "chrome-retry", 3),
        ("drop", "chrome-drop", 3),
        ("refuse", "chrome-refuse", 3),
        ("nogrant", "chrome-nogrant", 3),
        ("owner", "chrome-owner", 7),
        ("nobody", "chrome-nobody", 7),
    ] {
        site.sends.lock().unwrap().clear();
        *site.mode.lock().unwrap() = mode.to_string();
        *site.me.lock().unwrap() = "alice".to_string();
        let profile = dir.join(profile);
        std::fs::create_dir_all(&profile).unwrap();
        let out = chrome::run_url(&chrome, &profile, &format!("http://127.0.0.1:{port}/page/{mode}"));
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
    assert!(failures.is_empty(), "the send queue's page failed:\n{}", failures.join("\n"));
}

/// One measure page in a fresh tab, its CPU slowed `rate` times
/// (`Emulation.setCPUThrottlingRate`, set before the page loads): the line
/// its module writes into its root.
fn measure_once(cdp: &mut cdp::Cdp, base: &str, rate: u32) -> Result<String, String> {
    let session = cdp.open(&format!("{base}/pause"))?;
    cdp.call(Some(&session), "Emulation.setCPUThrottlingRate", &format!("{{\"rate\":{rate}}}"))?;
    cdp.clear_backlog();
    cdp.call(Some(&session), "Page.navigate", &format!("{{\"url\":\"{base}/measure\"}}"))?;
    cdp.event(&session, "Page.loadEventFired")?;
    let wait = "(async () => { for (let w = 0; w < 300000; w += 100) { const t = document.getElementById(\"app\").textContent; if (t.startsWith(\"measure\")) return t; await new Promise((r) => setTimeout(r, 100)); } return \"lsc-error: the page wrote no line in 300 s\"; })()";
    let line = cdp.evaluate(&session, wait)?;
    if line.starts_with("measure cap=") { Ok(line) } else { Err(line) }
}

/// The host's load average over the last minute, as /proc/loadavg gives it
/// ("?" where there is none).
fn load_average() -> String {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|l| l.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "?".to_string())
}

#[test]
#[ignore = "a measurement, not a check: run it with --run-ignored only"]
fn measure_a_save_at_the_cap_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the send queue's measurement is skipped");
        return;
    };
    let dir = scratch("measure");
    let source = include_str!("dom_queue/measure.dom.lsc");
    let line = "const cap = 131_072";
    assert!(source.contains(line), "measure.dom.lsc has no `{line}` line");
    let mut builds = Vec::new();
    for cap in ["131_072", "262_144"] {
        let file = format!("measure-{cap}.dom.lsc");
        let out = format!("measure-{cap}.dom.mjs");
        std::fs::write(dir.join(&file), source.replace(line, &format!("const cap = {cap}"))).unwrap();
        passes(&dir, &["build", "--target", "dom", "-o", &out, &file]);
        builds.push((cap, std::fs::read(dir.join(&out)).unwrap()));
    }
    let site = Arc::new(Site {
        module: Vec::new(),
        measure: Mutex::new(Vec::new()),
        sends: Mutex::new(Vec::new()),
        mode: Mutex::new(String::new()),
        me: Mutex::new(String::new()),
    });
    let base = format!("http://127.0.0.1:{}", serve(Arc::clone(&site)));
    let deadline = Instant::now() + Duration::from_secs(1800);
    for round in 1..=3 {
        for (cap, module) in &builds {
            *site.measure.lock().unwrap() = module.clone();
            for rate in [1, 4, 6] {
                let load = load_average();
                // Once more without the sandbox if a Linux kernel refuses
                // Chrome's, as tests/dom_islands.rs does.
                let mut got = Err(String::new());
                for sandbox in [true, false] {
                    let mut cdp = cdp::Cdp::start(&chrome, &dir, sandbox, deadline);
                    got = measure_once(&mut cdp, &base, rate);
                    let stderr = cdp.stop();
                    if !(sandbox && got.is_err() && stderr.contains("No usable sandbox")) {
                        got = got.map_err(|e| format!("{e}\nstderr:\n{stderr}"));
                        break;
                    }
                }
                match got {
                    Ok(line) => eprintln!("round {round} cap {cap} cpu {rate}x load {load}: {line}"),
                    Err(e) => panic!("round {round} cap {cap} cpu {rate}x: the measure page failed: {e}"),
                }
            }
        }
    }
}
