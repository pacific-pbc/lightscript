//! The pure LightScript `lsc/http` package (an HTTP/1.1 streaming client, a
//! server-sent-events parser, and a server's request reader, response
//! writers and WebSocket handshake), exercised through the package-aware
//! CLI: its unit cases over bytes in memory, then the response writer's
//! cases and a small load round over loopback sockets, natively and on
//! node; the
//! client against a scripted server on 127.0.0.1 that writes each response
//! in pieces with pauses; and the server against a scripted client.
mod cpu_limit;
mod port_lock;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use port_lock::free_port;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Runs `lsc` in `directory`, killed after two minutes of a quiet box's
/// time: a client that waits forever must fail the test, not hang it. The
/// clock is tests/cpu_limit/'s `Backstop`, which a loaded box stretches:
/// in http_server_against_a_scripted_client, an `lsc` call for the server
/// was killed at a plain two minutes at load 120-240 on a build host (Nov 2),
/// where the whole test takes 67 s alone.
fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    let mut child = Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut backstop = cpu_limit::Backstop::new(Duration::from_secs(120));
    while child.try_wait().unwrap().is_none() {
        if backstop.passed() {
            child.kill().unwrap();
            eprintln!("lsc {arguments:?} {}", backstop.report());
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The test package, copied out of `lib/http` and locked there against the
/// library, as tests/l5_which.rs does. Its folder sits under a `tests`
/// folder, as its sources do in lib/http/tests/: where the target dir is
/// inside the checkout (the default for a plain `cargo test`), lsc finds
/// the checkout's lsc-baselines.txt, and hand-json exempts a file only by a
/// `tests` folder in its path (hand_json.lsc, `handJsonExemptPath`), so
/// `sseWant`'s fixture string in main.lsc would be counted against a
/// baseline of 0 there, while a target dir outside any checkout never
/// counts it.
fn workspace(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l6-http")
        .join("tests")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/http");
    let json = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    let testing = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/testing");
    let manifest = include_str!("../lib/http/tests/package.lsc")
        .replace("path: \"../../json\"", &format!("path: \"{}\"", json.display()))
        .replace("path: \"../../testing\"", &format!("path: \"{}\"", testing.display()))
        .replace("path: \"..\"", &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    for (name, text) in [
        ("main.lsc", include_str!("../lib/http/tests/main.lsc")),
        ("server.lsc", include_str!("../lib/http/tests/server.lsc")),
        ("websocket.lsc", include_str!("../lib/http/tests/websocket.lsc")),
        ("websocket_client.lsc", include_str!("../lib/http/tests/websocket_client.lsc")),
        ("writer.lsc", include_str!("../lib/http/tests/writer.lsc")),
        ("load.lsc", include_str!("../lib/http/tests/load.lsc")),
    ] {
        std::fs::write(directory.join(name), text).unwrap();
    }
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// What the no-argument run prints: each table's count, the total, then
/// the response writer's case count and the load round's pass line.
const UNIT_OUTPUT: &str = "decode=53 headers=7 interim=26 encode=22 sse=8\n\
                           leftover=2 server=76 response=53 websocket=18 frames=70\n\
                           websocket client=65 json strings=258\n\
                           http unit cases passed: 658\n\
                           http response writer cases passed: 12\n\
                           http load rounds passed: 1\n";
/// Every case table in lib/http/tests: the response head and body
/// decoder (each Content-Length and chunked case, and every split point of
/// three messages), header lookups, the response parser's interim heads
/// (the cap of 8, 101 as a final head, and the shared 1 MiB at its edge),
/// the request writer, the event-stream
/// parser (every split point of one stream), the bytes after a body, the
/// request parser (every split point of three requests, and each limit at
/// its edge), the response writer, the WebSocket handshake and frames,
/// and the client's side of both: the reader of a server's frames,
/// masking, and the handshake's request and checks; and `jsonString`'s
/// bytes against `json.quote` over every code point U+0000 to U+00FF and
/// two multi-byte texts, 258 samples. Then,
/// past bytes in memory (the test keeps its name), `responseWriter`'s
/// cases over a recording connection and over loopback sockets, and one
/// small load round on loopback (lib/http/tests/load.lsc).
#[test]
fn http_parsers_over_bytes_in_memory() {
    let directory = workspace("cases");
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(output, UNIT_OUTPUT);
}

/// `tests/node_net.rs`'s copy of a raw string constant from
/// `tests/golden_node.rs`, so that the poisoned runs poison exactly the
/// same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The poisoned copy of `script`: the prelude, then `NET_UNPOISON`, as
/// `tests/golden_node.rs` runs a program that grants `net` or `listen`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let unpoison = golden_const("NET_UNPOISON");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{unpoison}\n{after}")).unwrap();
    out
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// The test package built for node: `lsc build --target node --main`.
fn node_script(directory: &Path) -> PathBuf {
    let script = directory.join("http.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    script
}

/// The same unit cases on node (for a consumer's host layer),
/// run plain and under the poisoned prelude: each prints what the native
/// run prints.
#[test]
fn the_same_cases_pass_on_node() {
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let directory = workspace("node");
    let script = node_script(&directory);
    for script in [script.clone(), poisoned(&script)] {
        let output = succeeded(Command::new("node").arg(&script).output().unwrap());
        assert_eq!(output, UNIT_OUTPUT, "{}", script.display());
    }
}

/// One request as the server read it: the head and the body.
fn read_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let end = loop {
        if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the client closed before its request head ended");
        data.extend_from_slice(&buffer[..read]);
    };
    let head = String::from_utf8(data[..end].to_vec()).unwrap();
    let length = content_length(&head);
    let mut body = data[end..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the client closed before its request body ended");
        body.extend_from_slice(&buffer[..read]);
    }
    (head, body)
}

/// The value of the first Content-Length header in `head`, or 0.
fn content_length(head: &str) -> usize {
    head.lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0)
}

/// Writes each piece on its own, with a pause before the next, so that the
/// other side reads a line, a header or a chunk split across reads.
fn write_pieces(stream: &mut TcpStream, pieces: &[&[u8]]) {
    for (index, piece) in pieces.iter().enumerate() {
        if index > 0 {
            std::thread::sleep(Duration::from_millis(25));
        }
        stream.write_all(piece).unwrap();
        stream.flush().unwrap();
    }
}

/// `write_pieces`, with `pause` between pieces, but it stops at the first
/// write that fails: the client hangs up early when it refuses a head.
fn write_until_closed(stream: &mut TcpStream, pieces: &[&[u8]], pause: Duration) {
    for (index, piece) in pieces.iter().enumerate() {
        if index > 0 {
            std::thread::sleep(pause);
        }
        if stream.write_all(piece).and_then(|()| stream.flush()).is_err() {
            break;
        }
    }
}

/// An interim head of `size` bytes: a 100 with one header padded to fit.
fn padded_continue(size: usize) -> Vec<u8> {
    let start = b"HTTP/1.1 100 Continue\r\nX: ";
    let mut head = start.to_vec();
    head.resize(size - 4, b'p');
    head.extend_from_slice(b"\r\n\r\n");
    head
}

/// One chunk of a chunked body.
fn chunk(data: &str) -> Vec<u8> {
    format!("{:x}\r\n{data}\r\n", data.len()).into_bytes()
}

/// The events a model API streams after `message_start`.
const REST_OF_STREAM: [&str; 4] = [
    ": keep-alive\n\nevent: ping\ndata: {\"type\": \"ping\"}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel\"}}\n\n",
    "event: content_block_delta\r\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"lo\"}}\r\n\r\n",
    "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
];

/// The scripted responses, by request path. `/v1/messages` sends its first
/// event, then waits until the client requests `/ack`, then sends the rest:
/// the client can make that request only if the first event reached it
/// while the stream was still open.
fn respond(stream: &mut TcpStream, path: &str, acked: &Mutex<mpsc::Receiver<()>>, ack: &mpsc::Sender<()>) {
    match path {
        "/length" => write_pieces(
            stream,
            &[
                b"HTTP/1.1 200 OK\r\nContent-",
                b"Type: text/plain\r\nContent-Length: 11\r",
                b"\n\r\nhel",
                b"lo wor",
                b"ld",
            ],
        ),
        "/chunked" => write_pieces(
            stream,
            &[
                b"HTTP/1.1 103 Early Hints\r\nLink: </style.css>; rel=preload\r\n\r\n",
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/plain\r\n\r\n4;name=va",
                b"lue\r\nwiki\r",
                b"\n5\r\npedia\r\nD\r\n in 3 chunks.\r\n0\r\nX-Trailer: done\r\n",
                b"\r\n",
            ],
        ),
        "/close" => write_pieces(
            stream,
            &[b"HTTP/1.0 200 OK\r\nServer: scripted\r\n\r\nfirst part, ", b"second part"],
        ),
        "/short" => write_pieces(stream, &[b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\nonly ", b"ten b"]),
        "/malformed" => write_pieces(stream, &[b"HTTP/1.1 OK\r\n\r\n"]),
        "/ack" => {
            ack.send(()).unwrap();
            write_pieces(stream, &[b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"]);
        }
        "/v1/messages" => {
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\n\
                        Transfer-Encoding: chunked\r\n\r\n";
            let first = chunk(
                "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"role\":\"assistant\"}}\n\n",
            );
            let (start, end) = first.split_at(30);
            write_pieces(stream, &[head.as_bytes(), start, end]);
            let mut rest = Vec::new();
            if acked.lock().unwrap().recv_timeout(Duration::from_secs(60)).is_ok() {
                for event in REST_OF_STREAM {
                    rest.extend(chunk(event));
                }
            } else {
                rest.extend(chunk("event: error\ndata: no ack\n\n"));
            }
            rest.extend_from_slice(b"0\r\n\r\n");
            let pieces: Vec<&[u8]> = rest.chunks(37).collect();
            write_pieces(stream, &pieces);
        }
        "/large" => {
            let event = format!("event: big\ndata: {}\n\n", "abcdefghij".repeat(20_000));
            let mut body =
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n"
                    .to_vec();
            for part in event.as_bytes().chunks(10_000) {
                body.extend(format!("{:x}\r\n", part.len()).bytes());
                body.extend_from_slice(part);
                body.extend_from_slice(b"\r\n");
            }
            body.extend_from_slice(b"0\r\n\r\n");
            // A client under a limit closes the connection part way: stop
            // writing then.
            for piece in body.chunks(7_000) {
                if stream.write_all(piece).and_then(|()| stream.flush()).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        "/continue" => write_pieces(
            stream,
            &[b"HTTP/1.1 100 Continue\r\n\r\n", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhel", b"lo"],
        ),
        // Nine interim heads, one past the client's cap, each in its own
        // write; then a final head that the client never reads.
        "/interims" => {
            let mut pieces: Vec<&[u8]> = vec![b"HTTP/1.1 100 Continue\r\n\r\n"; 9];
            pieces.push(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            write_until_closed(stream, &pieces, Duration::from_millis(5));
        }
        // Two interim heads of 600,000 bytes: under the cap of 8, but past
        // the 1 MiB that every head of a response shares.
        "/interim-bytes" => {
            let mut all = padded_continue(600_000);
            all.extend(padded_continue(600_000));
            all.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            let pieces: Vec<&[u8]> = all.chunks(65_536).collect();
            write_until_closed(stream, &pieces, Duration::from_millis(1));
        }
        "/lengths" => write_pieces(
            stream,
            &[
                b"HTTP/1.1 100 Continue\r\n\r\n",
                b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Length: 4\r\n\r\nabcd",
            ],
        ),
        "/coding" => write_pieces(stream, &[b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nzz"]),
        "/chunked-length" => write_pieces(
            stream,
            &[
                b"HTTP/1.1 100 Continue\r\n\r\n",
                b"HTTP/1.1 200 OK\r\nContent-Length: 99\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
            ],
        ),
        "/head" => write_pieces(stream, &[b"HTTP/1.1 100 Continue\r\n\r\n", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n"]),
        // A 101 and a WebSocket text frame in one write, then a second frame.
        "/switching" => write_until_closed(
            stream,
            &[
                b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n\x81\x05Hello",
                b"\x81\x03bye",
            ],
            Duration::from_millis(25),
        ),
        // A head and its body a byte at a time, 50 ms apart: about 2 seconds
        // in all, each read well inside a timeout of 1000 ms.
        "/drip" => {
            let response = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
            let pieces: Vec<&[u8]> = response.chunks(1).collect();
            write_until_closed(stream, &pieces, Duration::from_millis(50));
        }
        _ => write_pieces(stream, &[b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"]),
    }
}

/// A server on 127.0.0.1 that answers each connection on its own thread
/// and records each request's head and body by path.
fn serve() -> (u16, Arc<Mutex<HashMap<String, String>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(HashMap::new()));
    let recorded = Arc::clone(&requests);
    let (ack, acked) = mpsc::channel::<()>();
    let acked = Arc::new(Mutex::new(acked));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let recorded = Arc::clone(&recorded);
            let ack = ack.clone();
            let acked = Arc::clone(&acked);
            std::thread::spawn(move || {
                stream.set_nodelay(true).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
                let (head, body) = read_request(&mut stream);
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                let text = format!("{head}{}", String::from_utf8_lossy(&body));
                recorded.lock().unwrap().insert(path.clone(), text);
                respond(&mut stream, &path, &acked, &ack);
            });
        }
    });
    (port, requests)
}

/// The client end to end: a Content-Length body, a 103 then a chunked body
/// with an extension and a trailer, a body that ends at close, a short body,
/// a malformed status line, a model API's event stream whose first event
/// arrives while the stream is open, and one event of 200,000 data bytes
/// over many reads, read whole and then under a limit of 100,000 bytes.
/// Then interim heads and the final head's checks both ways, through
/// `send` and through the response parser with `responseFrom`, which must
/// agree; a 101 with the frames after it; and a head dripped a byte at a
/// time, which a deadline on the whole head stops and a timeout on each
/// read does not.
#[test]
fn http_client_against_a_scripted_local_server() {
    let directory = workspace("e2e");
    let (port, requests) = serve();
    let output = succeeded(invoke(&directory, &["run", "--dev", ".", "--", "e2e", &port.to_string()]));
    let delta = |text: &str| {
        format!(
            "sse: content_block_delta {{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{{\"type\":\"text_delta\",\"text\":\"{text}\"}}}}"
        )
    };
    let expected = [
        "length: 200 OK text/plain hello world".to_string(),
        "chunked: 200 wikipedia in 3 chunks.".to_string(),
        "close: HTTP/1.0 200 first part, second part".to_string(),
        "short: error: the connection closed after 10 of 20 body bytes".to_string(),
        "malformed: error: malformed status line: \"HTTP/1.1 OK\"".to_string(),
        "sse: 200 text/event-stream".to_string(),
        "sse: message_start {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"role\":\"assistant\"}}"
            .to_string(),
        "ack: ok".to_string(),
        "sse: ping {\"type\": \"ping\"}".to_string(),
        delta("Hel"),
        delta("lo"),
        "sse: message_stop {\"type\":\"message_stop\"}".to_string(),
        "large: big 200000 abcdefghij".to_string(),
        "large, capped: error: an event is longer than 100000 bytes".to_string(),
    ];
    // Each case of `bothWays`: `send`'s line, then the parser's, the same.
    let both =
        |what: &str, outcome: &str| [format!("{what}: {outcome}"), format!("{what}, parsed: {outcome}")];
    let heads = [
        both("GET /continue", "200 body=hello"),
        both("GET /interims", "error: the response has more than 8 interim heads"),
        both("GET /interim-bytes", "error: the response heads, interim ones included, are longer than 1 MiB"),
        both("GET /lengths", "error: Content-Length values disagree: 3 and 4"),
        both("GET /coding", "error: unsupported Transfer-Encoding: gzip"),
        both("GET /chunked-length", "200 body=abc"),
        both("HEAD /head", "200 body="),
    ];
    let expected: Vec<String> = expected
        .into_iter()
        .chain(heads.into_iter().flatten())
        .chain(
            [
                "switching: 101 body=",
                "switching, parsed: HTTP/1.1 101 [Switching Protocols] Upgrade=websocket Connection=Upgrade \
                 then hex 810548656c6c6f8103627965",
                "drip, within 300 ms: error: timed out",
                "drip: stopped at the deadline",
                "drip, 1000 ms a read: 200 body=ok",
            ]
            .map(String::from),
        )
        .collect();
    assert_eq!(output, expected.join("\n") + "\n");
    let requests = requests.lock().unwrap();
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    assert_eq!(requests["/length"], format!("GET /length HTTP/1.1\r\n{host}Connection: close\r\n\r\n"));
    assert_eq!(
        requests["/chunked"],
        format!(
            "POST /chunked HTTP/1.1\r\n{host}Content-Type: application/json\r\nContent-Length: 7\r\n\
             Connection: close\r\n\r\n{{\"q\":1}}"
        )
    );
    assert_eq!(
        requests["/v1/messages"],
        format!(
            "POST /v1/messages HTTP/1.1\r\n{host}Accept: text/event-stream\r\nContent-Type: application/json\r\n\
             Content-Length: 15\r\nConnection: close\r\n\r\n{{\"stream\":true}}"
        )
    );
    assert_eq!(requests.len(), 17, "{:?}", requests.keys());
}

/// The test program's `serve` mode, killed if the test fails before
/// `/quit` ends it.
struct Server {
    child: std::process::Child,
    lines: mpsc::Receiver<String>,
}

impl Server {
    /// Runs `command serve <port>` and waits for it to print `listening`.
    fn start(mut command: Command, port: u16) -> Server {
        let mut child = command
            .arg("serve")
            .arg(port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let server = Server { child, lines };
        let first = server.lines.recv_timeout(Duration::from_secs(120)).expect("the server printed nothing");
        assert_eq!(first, "listening");
        server
    }

    /// Waits for the server to end, and gives what it printed after
    /// `listening`.
    fn finish(mut self) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(60);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "the server did not end after /quit");
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status:?}");
        self.lines.iter().collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_nodelay(true).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    stream
}

/// One response from `stream`, after the bytes already in `buffered`: the
/// head, then a body of its Content-Length, or none for `head_only` (an
/// answer to HEAD, or a 100). The bytes after it stay in `buffered`.
fn read_response(stream: &mut TcpStream, buffered: &mut Vec<u8>, head_only: bool) -> String {
    let mut buffer = [0u8; 4096];
    let end = loop {
        if let Some(at) = buffered.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the server closed inside a head: {:?}", String::from_utf8_lossy(buffered));
        buffered.extend_from_slice(&buffer[..read]);
    };
    let head = String::from_utf8(buffered[..end].to_vec()).unwrap();
    let whole = end + if head_only { 0 } else { content_length(&head) };
    while buffered.len() < whole {
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the server closed inside a body: {:?}", String::from_utf8_lossy(buffered));
        buffered.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8(buffered.drain(..whole).collect()).unwrap()
}

/// Everything else on the connection, to its end.
fn rest(stream: &mut TcpStream, buffered: Vec<u8>) -> String {
    String::from_utf8(rest_bytes(stream, buffered)).unwrap()
}

fn rest_bytes(stream: &mut TcpStream, buffered: Vec<u8>) -> Vec<u8> {
    let mut all = buffered;
    stream.read_to_end(&mut all).unwrap();
    all
}

/// A client's WebSocket frame: FIN and the opcode in `first`, the payload
/// masked with RFC 6455 section 5.7's key, its length in the shortest form.
fn client_frame(first: u8, payload: &[u8]) -> Vec<u8> {
    const KEY: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
    let mut frame = vec![first];
    match payload.len() {
        n @ 0..=125 => frame.push(0x80 | n as u8),
        n @ 126..=65535 => {
            frame.push(0xfe);
            frame.extend((n as u16).to_be_bytes());
        }
        n => {
            frame.push(0xff);
            frame.extend((n as u64).to_be_bytes());
        }
    }
    frame.extend(KEY);
    frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ KEY[i % 4]));
    frame
}

/// The serve mode's answer: "<method> <target> body=<body>" as text/plain.
fn answered(text: &str, close: bool) -> String {
    let connection = if close { "Connection: close\r\n" } else { "" };
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{connection}Content-Length: {}\r\n\r\n{text}",
        text.len()
    )
}

/// `http.encodeRefusal`'s answer, with `extra` header lines.
fn refusal(status: &str, extra: &str, message: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\n{extra}Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\r\n{message}\n",
        message.len() + 1
    )
}

const HANDSHAKE: &str = "GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

/// The scripted client: each connection in turn, each answer checked.
fn drive(port: u16, label: &str) {
    // One connection kept alive: a request in pieces; a Content-Length
    // body with the next request in the same write; a chunked body in
    // pieces; a HEAD; and `Connection: close`, after which the server
    // closes.
    let mut kept = connect(port);
    let mut buffered = Vec::new();
    write_pieces(&mut kept, &[b"GET /a HT", b"TP/1.1\r\nHo", b"st: x\r\n\r", b"\n"]);
    assert_eq!(read_response(&mut kept, &mut buffered, false), answered("GET /a body=", false), "{label}");
    kept.write_all(
        b"POST /b HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhelloGET /c HTTP/1.1\r\nHost: x\r\n\r\n",
    )
    .unwrap();
    assert_eq!(
        read_response(&mut kept, &mut buffered, false),
        answered("POST /b body=hello", false),
        "{label}"
    );
    assert_eq!(read_response(&mut kept, &mut buffered, false), answered("GET /c body=", false), "{label}");
    write_pieces(
        &mut kept,
        &[
            b"POST /d HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nwi",
            b"ki\r\n5;x=1\r\npedia\r\n0\r\n",
            b"\r\n",
        ],
    );
    assert_eq!(
        read_response(&mut kept, &mut buffered, false),
        answered("POST /d body=wikipedia", false),
        "{label}"
    );
    kept.write_all(b"HEAD /e HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    assert_eq!(
        read_response(&mut kept, &mut buffered, true),
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\n\r\n",
        "{label}"
    );
    kept.write_all(b"GET /f HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
    assert_eq!(read_response(&mut kept, &mut buffered, false), answered("GET /f body=", true), "{label}");
    assert_eq!(rest(&mut kept, buffered), "", "{label}: after Connection: close");
    // Expect: 100-continue: the client sends the body only after the 100.
    let mut expecting = connect(port);
    let mut buffered = Vec::new();
    expecting
        .write_all(b"POST /g HTTP/1.1\r\nHost: x\r\nExpect: 100-continue\r\nContent-Length: 2\r\nConnection: close\r\n\r\n")
        .unwrap();
    assert_eq!(
        read_response(&mut expecting, &mut buffered, true),
        "HTTP/1.1 100 Continue\r\n\r\n",
        "{label}"
    );
    expecting.write_all(b"ok").unwrap();
    assert_eq!(
        read_response(&mut expecting, &mut buffered, false),
        answered("POST /g body=ok", true),
        "{label}"
    );
    assert_eq!(rest(&mut expecting, buffered), "", "{label}: after the 100-continue body");
    // A connection closed before a request.
    drop(connect(port));
    // Refusals, each with `Connection: close`: no Host, and a head of 16,385
    // bytes that has not ended (all of it sent, so the server reads every
    // byte before it closes).
    let mut no_host = connect(port);
    no_host.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    assert_eq!(
        rest(&mut no_host, Vec::new()),
        refusal("400 Bad Request", "", "an HTTP/1.1 request needs a Host header"),
        "{label}"
    );
    let start = "GET / HTTP/1.1\r\nHost: x\r\nX: ";
    let long = format!("{start}{}", "a".repeat(16385 - start.len()));
    let mut long_head = connect(port);
    long_head.write_all(long.as_bytes()).unwrap();
    assert_eq!(
        rest(&mut long_head, Vec::new()),
        refusal("431 Request Header Fields Too Large", "", "the request head is longer than 16384 bytes"),
        "{label}"
    );
    // A WebSocket handshake with RFC 6455's example key, offering two
    // subprotocols; then one of version 8.
    let mut socket = connect(port);
    socket
        .write_all(
            format!(
                "{HANDSHAKE}Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: superchat, chat\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut buffered = Vec::new();
    assert_eq!(
        read_response(&mut socket, &mut buffered, true),
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\nSec-WebSocket-Protocol: chat\r\n\r\n",
        "{label}"
    );
    // Then frames, in pieces with pauses: a text in two fragments with a
    // ping between them, a binary of 300 bytes (a 16-bit length), and a
    // close. The server answers the ping at once, echoes each message, and
    // echoes the close's code; then the connection ends.
    let mut frames = client_frame(0x01, b"Hel");
    frames.extend(client_frame(0x89, b"p"));
    frames.extend(client_frame(0x80, b"lo"));
    frames.extend(client_frame(0x82, &[b'a'; 300]));
    frames.extend(client_frame(0x88, b"\x03\xe8bye"));
    let pieces: Vec<&[u8]> = frames.chunks(29).collect();
    write_pieces(&mut socket, &pieces);
    let mut echoed = vec![0x8a, 0x01, b'p'];
    echoed.extend(b"\x81\x05Hello");
    echoed.extend([0x82, 0x7e, 0x01, 0x2c]);
    echoed.extend([b'a'; 300]);
    echoed.extend([0x88, 0x02, 0x03, 0xe8]);
    assert_eq!(rest_bytes(&mut socket, buffered), echoed, "{label}: the frames after the 101");
    // An unmasked frame: the server answers with close 1002 and its reason.
    let mut unmasked = connect(port);
    let mut buffered = Vec::new();
    unmasked.write_all(format!("{HANDSHAKE}Sec-WebSocket-Version: 13\r\n\r\n").as_bytes()).unwrap();
    let head = read_response(&mut unmasked, &mut buffered, true);
    assert!(head.starts_with("HTTP/1.1 101 "), "{label}: {head}");
    unmasked.write_all(b"\x81\x05Hello").unwrap();
    let reason = b"a client frame is masked";
    let mut closed = vec![0x88, 2 + reason.len() as u8, 0x03, 0xea];
    closed.extend(reason);
    assert_eq!(rest_bytes(&mut unmasked, buffered), closed, "{label}: the answer to an unmasked frame");
    let mut old = connect(port);
    old.write_all(format!("{HANDSHAKE}Sec-WebSocket-Version: 8\r\n\r\n").as_bytes()).unwrap();
    assert_eq!(
        rest(&mut old, Vec::new()),
        refusal(
            "426 Upgrade Required",
            "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n",
            "Sec-WebSocket-Version: 13 is required"
        ),
        "{label}"
    );
    // The read timeout, 2 seconds in the serve mode: a head
    // that stops, a kept-alive connection with no next request, and a body
    // that stops. Each time the server closes the connection unanswered,
    // after the timeout and well before the client's own 30 seconds.
    let timed_out = |stream: &mut TcpStream, buffered: Vec<u8>, what: &str| {
        let started = Instant::now();
        let mut all = buffered;
        let read = stream.read_to_end(&mut all);
        let waited = started.elapsed();
        assert!(
            read.is_ok(),
            "{label}: {what}: the server did not close the connection in {waited:?}: {read:?}"
        );
        assert_eq!(String::from_utf8_lossy(&all), "", "{label}: {what}: an answer");
        assert!(waited >= Duration::from_millis(1500), "{label}: {what}: closed after {waited:?}");
        assert!(waited < Duration::from_secs(25), "{label}: {what}: closed after {waited:?}");
    };
    let mut slow_head = connect(port);
    slow_head.write_all(b"GET /slow HTTP/1.1\r\nHost: x\r\n").unwrap();
    timed_out(&mut slow_head, Vec::new(), "a head that stops");
    let mut idle = connect(port);
    let mut buffered = Vec::new();
    idle.write_all(b"GET /idle HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    assert_eq!(read_response(&mut idle, &mut buffered, false), answered("GET /idle body=", false), "{label}");
    timed_out(&mut idle, buffered, "no next request");
    let mut half_body = connect(port);
    half_body.write_all(b"POST /half HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\nab").unwrap();
    timed_out(&mut half_body, Vec::new(), "a body that stops");
    let mut quit = connect(port);
    quit.write_all(b"GET /quit HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    assert_eq!(rest(&mut quit, Vec::new()), answered("GET /quit body=", false), "{label}");
}

/// What the serve mode prints for `drive`'s connections.
const SERVER_LINES: [&str; 25] = [
    "request: GET /a HTTP/1.1 Host=x body=",
    "request: POST /b HTTP/1.1 Host=x Content-Length=5 body=hello",
    "request: GET /c HTTP/1.1 Host=x body=",
    "request: POST /d HTTP/1.1 Host=x Transfer-Encoding=chunked body=wikipedia",
    "request: HEAD /e HTTP/1.1 Host=x body=",
    "request: GET /f HTTP/1.1 Host=x Connection=close body=",
    "request: POST /g HTTP/1.1 Host=x Expect=100-continue Content-Length=2 Connection=close body=ok",
    "closed before a request",
    "refused 400: an HTTP/1.1 request needs a Host header",
    "refused 431: the request head is longer than 16384 bytes",
    "request: GET /ws HTTP/1.1 Host=x Upgrade=websocket Connection=Upgrade Sec-WebSocket-Key=dGhlIHNhbXBsZSBub25jZQ== \
     Sec-WebSocket-Version=13 Sec-WebSocket-Protocol=superchat, chat body=",
    "websocket: accept=s3pPLMBiTxaQ9kYGzzhZRbK+xOo= protocol=chat",
    "frame: [ping 70]",
    "frame: [text Hello]",
    "frame: [binary 300 bytes]",
    "frame: [close 1000 bye]",
    "request: GET /ws HTTP/1.1 Host=x Upgrade=websocket Connection=Upgrade Sec-WebSocket-Key=dGhlIHNhbXBsZSBub25jZQ== \
     Sec-WebSocket-Version=13 body=",
    "websocket: accept=s3pPLMBiTxaQ9kYGzzhZRbK+xOo= protocol=-",
    "frame: [fault 1002 a client frame is masked]",
    "request: GET /ws HTTP/1.1 Host=x Upgrade=websocket Connection=Upgrade Sec-WebSocket-Key=dGhlIHNhbXBsZSBub25jZQ== \
     Sec-WebSocket-Version=8 body=",
    "websocket refused 426: Sec-WebSocket-Version: 13 is required",
    "read: timed out",
    "request: GET /idle HTTP/1.1 Host=x body=",
    "read: timed out",
    "read: timed out",
];

/// The server end to end: `http.readRequest`, the writers
/// and the WebSocket handshake on `listen.tcp` connections, natively, on
/// node and on node poisoned, against `drive`'s requests: pieces with
/// pauses, a pipelined request, chunked and Content-Length bodies, HEAD,
/// `Connection: close`, `Expect: 100-continue`, a connection with no
/// request, refusals, handshakes, WebSocket frames after a 101, and three
/// connections that the read timeout closes; then `/quit` ends the
/// server.
#[test]
fn http_server_against_a_scripted_client() {
    let directory = workspace("server");
    // The built program, not `lsc run`: killing `lsc run` would leave the
    // program it started still serving.
    let native = directory.join("server");
    succeeded(invoke(&directory, &["build", "--dev", ".", "-o", native.to_str().unwrap()]));
    let mut runs = vec![("native".to_string(), Command::new(&native))];
    if node_available() {
        let script = node_script(&directory);
        for script in [script.clone(), poisoned(&script)] {
            let mut node = Command::new("node");
            node.arg(&script);
            runs.push((script.display().to_string(), node));
        }
    } else {
        eprintln!("skipping the node runs: `node` is not on PATH");
    }
    for (label, command) in runs {
        let (port, _port_lock) = free_port();
        let server = Server::start(command, port);
        drive(port, &label);
        let mut lines = server.finish();
        assert_eq!(lines.pop().as_deref(), Some("request: GET /quit HTTP/1.1 Host=x body="), "{label}");
        assert_eq!(lines, SERVER_LINES, "{label}");
    }
}

/// `req.withReadTimeout(ms)` bounds each read of the
/// response. A server that reads the request and sends nothing, and one
/// that stops after half of a Content-Length body, each give
/// `IoError("timed out")` while the server still holds the connection
/// open; an error ends the body, so the next read gives the end. The bound
/// on the wait is loose: a busy machine runs other builds.
#[test]
fn http_read_timeout_against_a_silent_server() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        // Each connection stays open, unanswered, until the test ends.
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (head, _) = read_request(&mut stream);
            if head.starts_with("GET /stall ") {
                write_pieces(&mut stream, &[b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhello"]);
            }
            held.push(stream);
        }
    });
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l6-http")
        .join(format!("timeout-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/http");
    std::fs::write(
        directory.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/http_timeout_tests\"\n  version: \"0.1.0\"\n  capabilities: [log, net, clock]\n  deps: [Dep(name: \"http\", path: \"{}\")]\n)\n",
            dependency.display()
        ),
    )
    .unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        format!(
            "import http

fn shown(r: Bytes | null | http.HttpError | IoError) -> str:
  if r:
    | is IoError: \"error: \" + r.message
    | is http.HttpError: \"http error: \" + r.message
    | is null: \"end\"
    | else:
      t = r.text()
      if t:
        | is Utf8Error: \"bad\"
        | else: t

fn open[net](host: str, port: Port, req: http.Request) -> http.Response | http.HttpError | IoError:
  s <= net.connect(host, port)
  http.send(s!, req).await

fn main[net, log, clock]():
  host = \"127.0.0.1\"
  start = clock.nowMs()
  silent <= open(host, Port({port}), http.request(\"GET\", http.authority(host, Port({port})), \"/silent\").withReadTimeout(300))
  waited = clock.nowMs().sub(start, saturate)
  if silent:
    | is IoError: print(\"silent: error: \" + silent.message)
    | is http.HttpError: print(\"silent: http error: \" + silent.message)
    | else: print(\"silent: status \" + silent.status.text())
  if waited >= 250 and waited < 20000:
    print(\"silent: waited in bounds\")
  else:
    print(\"silent: waited \" + waited.text())
  stalled <= open(host, Port({port}), http.request(\"GET\", http.authority(host, Port({port})), \"/stall\").withReadTimeout(300))
  if stalled:
    | is IoError: print(\"stall: error: \" + stalled.message)
    | is http.HttpError: print(\"stall: http error: \" + stalled.message)
    | else:
      mut body = stalled.body
      first <= now body.read()
      print(\"stall: \" + shown(first))
      second <= now body.read()
      print(\"stall: \" + shown(second))
      third <= now body.read()
      print(\"stall: \" + shown(third))
"
        ),
    )
    .unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(
        output,
        "silent: error: timed out\nsilent: waited in bounds\nstall: hello\nstall: error: timed out\nstall: end\n"
    );
}
