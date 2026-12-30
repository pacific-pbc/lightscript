//! Loopback HTTP server shared by the headless-Chrome browser tests
//! (tests/dom_app.rs, tests/dom_idle.rs, tests/dom_islands.rs,
//! tests/dom_layers.rs, tests/dom_membrane.rs, tests/dom_net.rs,
//! tests/dom_offline.rs, tests/dom_queue.rs, tests/dom_target.rs,
//! tests/dom_upload.rs, tests/lib_icons.rs, tests/ui_file_post.rs,
//! and the ReadyGo UI browser tests).
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A simple `200 OK` static answer for [`serve`].
pub struct Answer {
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

/// A parsed HTTP/1.1 request received by [`listen`].
pub struct Request {
    pub method: String,
    pub target: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// A full HTTP/1.1 reply with status, optional headers, per-answer delay, and
/// framing controls.
#[derive(Clone)]
pub struct Reply {
    pub status: &'static str,
    pub content_type: Option<&'static str>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
    pub cache_control: Option<&'static str>,
    pub nosniff: bool,
    pub send_length: bool,
}

impl Reply {
    pub fn ok(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self::status("200 OK", content_type, body)
    }

    pub fn status(status: &'static str, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type: Some(content_type),
            headers: Vec::new(),
            body: body.into(),
            delay: Duration::ZERO,
            cache_control: Some("no-store"),
            nosniff: true,
            send_length: true,
        }
    }

    pub fn bare(status: &'static str, headers: Vec<(String, String)>, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type: None,
            headers,
            body: body.into(),
            delay: Duration::ZERO,
            cache_control: Some("no-store"),
            nosniff: true,
            send_length: true,
        }
    }

    pub fn not_found() -> Self {
        Self::status("404 Not Found", "text/plain", b"no".to_vec())
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn raw_headers(mut self, raw: &str) -> Self {
        for line in raw.split("\r\n") {
            if let Some((name, value)) = line.split_once(':') {
                self.headers.push((name.trim().to_string(), value.trim().to_string()));
            }
        }
        self
    }

    /// Formats the HTTP/1.1 status line, headers, and blank line without the
    /// body, adding `default_csp` on `text/html*` replies that do not already
    /// carry a `Content-Security-Policy` header.
    pub fn head_bytes(&self, default_csp: &str) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {}\r\n", self.status);
        if let Some(content_type) = self.content_type {
            out.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        if self.send_length {
            out.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
        }
        if let Some(cache_control) = self.cache_control {
            out.push_str(&format!("Cache-Control: {cache_control}\r\n"));
        }
        if self.nosniff {
            out.push_str("X-Content-Type-Options: nosniff\r\n");
        }
        out.push_str("Connection: close\r\n");
        for (name, value) in &self.headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        let is_html = self.content_type.is_some_and(|ct| ct.starts_with("text/html"))
            || self
                .headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case("content-type") && v.starts_with("text/html"));
        let has_csp = self.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("content-security-policy"));
        if is_html && !default_csp.is_empty() && !has_csp {
            out.push_str(&format!("Content-Security-Policy: {default_csp}\r\n"));
        }
        out.push_str("\r\n");
        out.into_bytes()
    }

    /// Sleeps `self.delay` (if non-zero) and writes the full HTTP/1.1 response.
    pub fn write_to(&self, stream: &mut TcpStream, default_csp: &str) -> std::io::Result<()> {
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        let mut bytes = self.head_bytes(default_csp);
        bytes.extend_from_slice(&self.body);
        stream.write_all(&bytes)
    }
}

/// Optional server behaviour for [`serve_replies`].
#[derive(Default)]
pub struct Options {
    /// Sent as `Content-Security-Policy` on `text/html*` replies that do not
    /// already carry one.
    pub csp: &'static str,
    /// When `Some(delay)`, `/pause` sleeps `delay` and answers `200 OK`
    /// (`text/plain`, `"p"`), even while `down` holds.
    pub pause: Option<Duration>,
    /// Optional request-path log (one path per handled request, skipped while
    /// `down` drops connections).
    pub log: Option<Arc<Mutex<Vec<String>>>>,
    /// While `true`, closes every connection unanswered except `/pause`.
    pub down: Option<Arc<AtomicBool>>,
}

/// Binds a loopback TCP listener, spawns one thread per accepted connection,
/// parses each HTTP/1.1 request head and `Content-Length` body, and passes
/// them to `handler`.
pub fn listen<F>(handler: F) -> u16
where
    F: Fn(Request, &mut TcpStream) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handler = Arc::new(handler);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let handler = Arc::clone(&handler);
            std::thread::spawn(move || {
                if let Some(req) = read_request(&mut stream) {
                    handler(req, &mut stream);
                }
            });
        }
    });
    port
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
        if bytes.len() > 1 << 16 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]);
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut words = first.split(' ');
    let method = words.next().unwrap_or("").to_string();
    let target = words.next().unwrap_or("").to_string();
    let path = target.split('?').next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        .collect();
    let length = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(length);
    Some(Request { method, target, path, headers, body })
}

/// Serves static [`Reply`] routes on a loopback port with [`Options`]
/// (default CSP, `/pause` keep-alive, request log, `down` flag, and per-reply
/// delays).
pub fn serve_replies(routes: HashMap<String, Reply>, opts: Options) -> u16 {
    let routes = Arc::new(routes);
    let missing = Reply::not_found();
    listen(move |req, stream| {
        if opts.down.as_ref().is_some_and(|d| d.load(Ordering::SeqCst)) && req.path != "/pause" {
            return;
        }
        if let Some(log) = &opts.log {
            log.lock().unwrap().push(req.path.clone());
        }
        if let Some(delay) = opts.pause.filter(|_| req.path == "/pause") {
            let reply = Reply::ok("text/plain", b"p".to_vec()).delay(delay);
            let _ = reply.write_to(stream, opts.csp);
            return;
        }
        let reply = routes.get(&req.path).unwrap_or(&missing);
        let _ = reply.write_to(stream, opts.csp);
    })
}

/// Serves `routes` on a loopback port, sending `csp` on `text/html` replies,
/// `Cache-Control: no-store`, and `X-Content-Type-Options: nosniff`. When
/// `pause` is `Some(delay)`, `/pause` sleeps `delay` and answers `200 OK`
/// (`text/plain`, `"p"`) to hold headless Chrome's `--virtual-time-budget`
/// while real-clock work (such as IndexedDB) settles.
pub fn serve(routes: HashMap<String, Answer>, csp: &'static str, pause: Option<Duration>) -> u16 {
    let replies = routes.into_iter().map(|(k, a)| (k, Reply::ok(a.content_type, a.body))).collect();
    serve_replies(replies, Options { csp, pause, ..Options::default() })
}
