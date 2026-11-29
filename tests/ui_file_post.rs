//! A photo upload in a real browser: `ui.fileInput` in a `multipart: true`
//! posting form (the file control and
//! upload designs). lib/ui/tests/upload's program writes a server's
//! first paint with `ui.html`; a loopback server serves it to headless
//! Chrome with a small script that picks two files, as a person's choice
//! would, and submits the form. The test checks what the server got: one
//! native POST to the form's action, `multipart/form-data`, with the
//! forgery token from `form_fields:` first, and each file under the
//! input's name with its file name, its type and its bytes as picked.
//!
//! Skipped where there is no Chrome, except on a CI runner
//! (tests/support/chrome.rs).

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("ui_file_post")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

fn succeeded(dir: &Path, args: &[&str]) -> String {
    let out = lsc(dir, args);
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The first paint lib/ui/tests/upload writes, run natively with its
/// manifest pointed at lib/ui, as tests/lib_ui.rs runs lib/ui's tests.
fn first_paint() -> String {
    let dir = scratch("paint");
    let manifest = include_str!("../lib/ui/tests/upload/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", root().join("lib/ui").display()));
    std::fs::write(dir.join("package.lsc"), manifest).unwrap();
    std::fs::write(dir.join("main.lsc"), include_str!("../lib/ui/tests/upload/main.lsc")).unwrap();
    succeeded(&dir, &["pkg", "lock", "."]);
    succeeded(&dir, &["run", "--dev", "."]).trim_end().to_string()
}

/// The bytes of the first picked file: a PNG's signature, then bytes that
/// are no text, so a body that carried only the name, or text, fails.
const PNG: &[u8] =
    &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff, 0x10, 0x80, 0x7f, 0x0d, 0x0a];

/// The page: the first paint, then a script that picks two files through
/// a `DataTransfer`, as a person's choice in the picker sets `files`, and
/// submits the form the way its button would.
const PAGE: &str = r#"<!doctype html>
<html>
<head><meta charset="utf-8"><title>upload</title></head>
<body>
<div id="app">@PAINT@</div>
<script>
const input = document.querySelector('input[type="file"]');
const picked = new DataTransfer();
picked.items.add(new File([new Uint8Array([@PNG@])], "porch.png", { type: "image/png" }));
picked.items.add(new File(["second photo"], "back door.jpg", { type: "image/jpeg" }));
input.files = picked.files;
document.querySelector("form").requestSubmit();
</script>
</body>
</html>
"#;

const DONE: &str = "<!doctype html><html><body><p id=\"done\">posted</p></body></html>";

/// One request as the server saw it, its body as bytes.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    target: String,
    content_type: String,
    body: Vec<u8>,
}

/// Serves `page` at /upload and `DONE` at any POST, on a loopback port,
/// and logs each request.
fn serve(page: String) -> (u16, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let page = Arc::new(page);
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&log);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let page = Arc::clone(&page);
            let seen = Arc::clone(&seen);
            std::thread::spawn(move || respond(stream, &page, &seen));
        }
    });
    (port, log)
}

fn respond(mut stream: TcpStream, page: &str, log: &Mutex<Vec<Seen>>) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
        if bytes.len() > 1 << 16 {
            return;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).to_string();
    let mut lines = head.split("\r\n");
    let mut words = lines.next().unwrap_or("").split(' ');
    let method = words.next().unwrap_or("").to_string();
    let target = words.next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let header = |name: &str| headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    let length = header("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    let content_type = header("content-type").unwrap_or_default();
    let reply = if method == "GET" && target == "/upload" { page } else { DONE };
    log.lock().unwrap().push(Seen { method, target, content_type, body });
    let out = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
    stream.write_all(out.as_bytes()).ok();
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn a_file_input_in_a_multipart_form_posts_the_picked_files_natively_in_chrome() {
    let paint = first_paint();
    assert_eq!(
        paint,
        "<form action=\"/jobs/j1/photos\" method=\"post\" enctype=\"multipart/form-data\">\
         <input type=\"hidden\" name=\"csrfToken\" value=\"t0k3n\">\
         <input type=\"file\" aria-label=\"Job photos\" name=\"file\" required \
         accept=\"image/png,image/jpeg\" capture=\"environment\" multiple>\
         <button type=\"submit\">Send</button></form>",
        "the first paint"
    );
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: the file upload's browser test is skipped");
        return;
    };
    let png = PNG.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", ");
    let (port, log) = serve(PAGE.replace("@PAINT@", &paint).replace("@PNG@", &png));
    let dir = scratch("chrome");
    let out = chrome::run_url(&chrome, &dir, &format!("http://127.0.0.1:{port}/upload"));
    let dom = String::from_utf8_lossy(&out.stdout).to_string();
    let seen = log.lock().unwrap().clone();
    let posts: Vec<&Seen> = seen.iter().filter(|s| s.method == "POST").collect();
    assert_eq!(
        posts.len(),
        1,
        "one POST, got {:?}; Chrome ({:?}) dumped:\n{dom}\n{}",
        seen.iter().map(|s| format!("{} {}", s.method, s.target)).collect::<Vec<_>>(),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let post = posts[0];
    assert_eq!(post.target, "/jobs/j1/photos", "the form's action");
    let boundary = post
        .content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("not multipart: {:?}", post.content_type));
    let body = &post.body;
    let part = |head: &str, value: &[u8]| -> usize {
        let mut want = format!("--{boundary}\r\n{head}\r\n\r\n").into_bytes();
        want.extend_from_slice(value);
        want.extend_from_slice(b"\r\n");
        find(body, &want).unwrap_or_else(|| {
            panic!("no part {head:?} with its bytes in the body:\n{}", String::from_utf8_lossy(body))
        })
    };
    let token = part("Content-Disposition: form-data; name=\"csrfToken\"", b"t0k3n");
    let first = part(
        "Content-Disposition: form-data; name=\"file\"; filename=\"porch.png\"\r\nContent-Type: image/png",
        PNG,
    );
    let second = part(
        "Content-Disposition: form-data; name=\"file\"; filename=\"back door.jpg\"\r\nContent-Type: image/jpeg",
        b"second photo",
    );
    assert!(token < first && first < second, "the token first, then the files as picked");
    assert!(
        body.ends_with(format!("--{boundary}--\r\n").as_bytes()),
        "the body ends with its closing boundary"
    );
    assert!(dom.contains("posted"), "Chrome showed the POST's answer:\n{dom}");
    // The evidence a reader needs that the browser ran, not the skip above
    // (`--nocapture` shows it).
    eprintln!(
        "ui_file_post: {} posted {} multipart bytes to {}: the token and both files, as picked",
        chrome.display(),
        body.len(),
        post.target
    );
}
