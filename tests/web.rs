//! The `lsc/web` package (docs/l10-web.md): its unit cases over requests in
//! memory, natively and on node; and the example service
//! `examples/web-notes`, which serves one set of handlers at `/api/v1` and
//! as MCP tools at `/mcp/v1`, natively and on node, against a scripted
//! client over TCP.
mod cpu_limit;
mod port_lock;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use port_lock::free_port;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Runs `lsc` in `directory`, killed after two minutes of a quiet box's
/// time (tests/cpu_limit/'s `Backstop`), as tests/l6_http.rs does.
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

fn scratch(name: &str) -> PathBuf {
    let directory =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("web").join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The unit-case package, copied out of `lib/web/tests` with its
/// dependencies' paths made absolute, and locked.
fn unit_workspace(name: &str) -> PathBuf {
    let directory = scratch(name);
    let lib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib");
    let manifest = include_str!("../lib/web/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", lib.join("web").display()))
        .replace("path: \"../../", &format!("path: \"{}/", lib.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/web/tests/main.lsc")).unwrap();
    // The module `routed`, whose `@route` is declared outside the root.
    std::fs::create_dir_all(directory.join("routed")).unwrap();
    std::fs::write(directory.join("routed/routed.lsc"), include_str!("../lib/web/tests/routed/routed.lsc"))
        .unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// What the unit cases print: each table's count, then the total.
const UNIT_OUTPUT: &str = "router=14 problems=9 api=39 mcp=21 same=4 middleware=4 wire=89 openapi=5 auth=19 body=15 idem=33 page=12 client=29 serve=141 multipart=5\n\
                           web unit cases passed: 439\n";

/// The router (parameters, rest, 404 and 405), RFC 9457 problems and their
/// JSON, `/api` (decode problems, 404 with `did_you_mean`, 405, 415, GET,
/// OpenAPI, routes, a refused `Origin`), `/mcp` (versions, notifications,
/// tools, tool errors, JSON-RPC errors), the same JSON on both surfaces,
/// and the middleware chain (order, notices, an early problem on each
/// surface), the typed client (requests built from `@route`, replies
/// read, and calls to the app), and the typed server (the typed server design:
/// a union's table, its decoder, `replyTo`, the policy
/// hook, fail-closed words, pages and the store's `max_reply_bytes`).
#[test]
fn web_cases_over_requests_in_memory() {
    let directory = unit_workspace("cases");
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(output, UNIT_OUTPUT);
}

#[test]
fn the_same_web_cases_pass_on_node() {
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let directory = unit_workspace("node");
    let script = directory.join("web.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    let output = succeeded(Command::new("node").arg(&script).output().unwrap());
    assert_eq!(output, UNIT_OUTPUT);
}

/// A program whose typed call passes another struct than the route's
/// request (success criterion 2 of the design).
const WRONG_REQUEST: &str = "import web

struct Acked:
  acked: int

@route(post: \"/v1/ack\", reply: Acked)
struct AckAsk:
  lane: str

struct Other:
  name: str

fn main[log, clock, net]():
  c = web.Client(host: \"127.0.0.1\", port: 8490, token: \"\")
  got <= web.call<AckAsk>(c, Other(name: \"x\"), timeout_ms: 1000)
  if got is Acked: _ <= log.out(got.acked)
";

/// A route's request type is checked at every call: `web.call<AckAsk>`
/// given an `Other` does not compile, and the error is at the call's line.
#[test]
fn a_typed_call_with_the_wrong_request_type_does_not_compile() {
    let directory = unit_workspace("wrong-request");
    std::fs::write(directory.join("main.lsc"), WRONG_REQUEST).unwrap();
    // This program listens on nothing: the unit cases' `listen` (their
    // failed sends) would be a capability no function uses.
    let manifest = std::fs::read_to_string(directory.join("package.lsc")).unwrap();
    std::fs::write(
        directory.join("package.lsc"),
        manifest.replace("[log, clock, net, listen]", "[log, clock, net]"),
    )
    .unwrap();
    let output = invoke(&directory, &["check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the wrong request type compiled:\n{stderr}");
    assert!(stderr.contains("main.lsc:15:"), "the error is not at the call:\n{stderr}");
}

/// A server that only answers its routes, through `web.replyTo<T>`: the
/// linker hands each reply's codec to `routeAnswer` alone, which only
/// encodes, so the program's codecs are encode-only (`TypedEncoder{n}`,
/// json_codec.lsc's `CodecRequest.encode_only`) and hold no decoder.
const REPLY_ONLY: &str = "import lsc/web

struct Note:
  id: str

struct Card:
  n: int

@route(post: \"/v1/notes\", reply: Note, auth: \"any\")
struct NewNote:
  title: str

@route(get: \"/v1/deck\", reply: List<Card>, paged: web.Page<Card>, auth: \"any\", max_limit: 20)
struct DeckList:
  page: web.PageAsk | null

fn shown(r: web.Reply) -> str:
  if body := r.body: return f'${r.status} ${body.text() catch \"?\"}'
  r.status.text()

fn main[log]():
  _ <= log.out(shown(web.replyTo<NewNote>(Note(id: \"x\"), status: 201)))
  _ <= log.out(shown(web.replyTo<DeckList>([Card(n: 1)])))
";

/// `REPLY_ONLY` with the typed client reading both routes' replies too,
/// which decodes them: each codec is the whole one the client reads by,
/// and `replyTo`'s encoder is that codec, not a second struct
/// (json_codec.lsc, `codecWholeValue`).
const REPLY_AND_READ: &str = "import lsc/web

struct Note:
  id: str

struct Card:
  n: int

@route(post: \"/v1/notes\", reply: Note, auth: \"any\")
struct NewNote:
  title: str

@route(get: \"/v1/deck\", reply: List<Card>, paged: web.Page<Card>, auth: \"any\", max_limit: 20)
struct DeckList:
  page: web.PageAsk | null

fn shown(r: web.Reply) -> str:
  if body := r.body: return f'${r.status} ${body.text() catch \"?\"}'
  r.status.text()

fn main[log]():
  _ <= log.out(shown(web.replyTo<NewNote>(Note(id: \"x\"))))
  read = web.reply<NewNote>(web.Answer(status: 200, headers: [], body: \"{\\\"id\\\":\\\"y\\\"}\"))
  if read is Note: _ <= log.out(read.id)
  _ <= log.out(shown(web.replyTo<DeckList>([Card(n: 1)])))
  _ = web.reply<DeckList>(web.Answer(status: 200, headers: [], body: \"[]\"))
";

/// A reply's codec writes no decoder where nothing reads the reply: a
/// `web.replyTo<T>` alone gives an encode-only codec, of a `reply:` and of
/// a `reply:` with its `paged:` alike, which answer as before; where the
/// typed client's `web.reply<T>` reads the same route, its whole codec is
/// the one both use.
#[test]
fn a_reply_only_route_writes_no_decoder() {
    let codecs_of = |name: &str, source: &str| -> (String, String) {
        let directory = scratch(name);
        std::fs::write(directory.join("main.lsc"), source).unwrap();
        let ran = succeeded(invoke(&directory, &["run", "main.lsc"]));
        let codecs = succeeded(invoke(&directory, &["expand", "main.lsc", "--target", "wire"]));
        (ran, codecs)
    };
    let (ran, codecs) = codecs_of("reply-only", REPLY_ONLY);
    assert_eq!(ran, "201 {\"id\":\"x\"}\n200 [{\"n\":1}]\n");
    assert!(codecs.contains("struct TypedEncoder0 impl Codec<"), "{codecs}");
    assert!(codecs.contains("struct TypedEither0 impl Codec<"), "{codecs}");
    assert!(!codecs.contains("struct TypedCodec"), "{codecs}");
    let decoders: Vec<&str> = codecs.lines().filter(|l| l.starts_with("fn typedDecode")).collect();
    assert!(decoders.is_empty(), "a reply-only program wrote decoders {decoders:?}");
    let (ran, codecs) = codecs_of("reply-and-read", REPLY_AND_READ);
    assert_eq!(ran, "200 {\"id\":\"x\"}\ny\n200 [{\"n\":1}]\n");
    let count = |prefix: &str| codecs.lines().filter(|l| l.starts_with(prefix)).count();
    assert_eq!(count("struct TypedCodec"), 1, "{codecs}");
    assert_eq!(count("struct TypedEither"), 1, "{codecs}");
    assert_eq!(count("struct TypedEncoder"), 0, "{codecs}");
    assert_eq!(count("fn typedEncoder0() -> Codec<"), 1, "{codecs}");
    assert!(codecs.lines().any(|l| l.starts_with("fn typedDecode")), "{codecs}");
}

/// Each program in tests/web_client_errors misuses a typed call or a
/// route, and `lsc check` refuses it with the message its first line's
/// `// error:` gives: lsc/web's typed calls' own refusals (labels, their
/// order, the arguments, `route:`, a type parameter), a struct with no
/// route or no route of the name, a path or query field of a type the
/// derive can't send, and a request whose body would go without its
/// secret.
#[test]
fn typed_call_misuses_are_refused_with_their_message() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/web_client_errors");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    assert!(!paths.is_empty());
    let directory = unit_workspace("client-errors");
    let mut failures = Vec::new();
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let want = source.lines().next().and_then(|l| l.strip_prefix("// error: ")).unwrap().to_string();
        std::fs::write(directory.join("main.lsc"), &source).unwrap();
        let output = invoke(&directory, &["check", "."]);
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if output.status.success() || !stderr.lines().any(|l| l.contains(": error: ") && l.contains(&want)) {
            failures.push(format!("{}: want {want:?}\n{stderr}", path.display()));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A running example service, killed when dropped.
struct Service {
    child: std::process::Child,
}

impl Service {
    /// Runs `command <port>` and waits for it to print `listening`.
    fn start(mut command: Command, port: u16) -> Service {
        let mut child =
            command.arg(port.to_string()).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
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
        let service = Service { child };
        let first = lines.recv_timeout(Duration::from_secs(120)).expect("the service printed nothing");
        assert_eq!(first, "listening");
        service
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_nodelay(true).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    stream
}

/// One response from `stream`, after the bytes already in `buffered`: the
/// head, then a body of its Content-Length (none for `head_only`). The
/// bytes after it stay in `buffered`.
fn read_response(stream: &mut TcpStream, buffered: &mut Vec<u8>, head_only: bool) -> String {
    let mut buffer = [0u8; 4096];
    let end = loop {
        if let Some(at) = buffered.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the service closed inside a head: {:?}", String::from_utf8_lossy(buffered));
        buffered.extend_from_slice(&buffer[..read]);
    };
    let head = String::from_utf8(buffered[..end].to_vec()).unwrap();
    let length = if head_only {
        0
    } else {
        head.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0)
    };
    while buffered.len() < end + length {
        let read = stream.read(&mut buffer).unwrap();
        assert!(read > 0, "the service closed inside a body");
        buffered.extend_from_slice(&buffer[..read]);
    }
    let response = String::from_utf8(buffered[..end + length].to_vec()).unwrap();
    buffered.drain(..end + length);
    response
}

/// Whether the service closed `stream`: a read gives 0 bytes.
fn closed(stream: &mut TcpStream) -> bool {
    let mut buffer = [0u8; 16];
    matches!(stream.read(&mut buffer), Ok(0))
}

fn post(path: &str, body: &str, extra: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: notes\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: notes\r\n\r\n")
}

fn tool_call(id: u32, tool: &str, args: &str) -> String {
    post(
        "/mcp/v1",
        &format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}","arguments":{args}}}}}"#
        ),
        "Accept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-06-18\r\n",
    )
}

fn json_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn problem_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/problem+json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// The body of a response: the bytes after its head.
fn body_of(response: &str) -> &str {
    response.split_once("\r\n\r\n").map(|(_, body)| body).unwrap()
}

/// The `structuredContent` of a `tools/call` response, as its JSON text:
/// the bytes from `"structuredContent":` to the matching brace.
fn structured(response: &str) -> String {
    let body = body_of(response);
    let key = "\"structuredContent\":";
    let start = body.find(key).unwrap_or_else(|| panic!("no structuredContent: {body}")) + key.len();
    let bytes = body.as_bytes();
    let (mut depth, mut in_string, mut escaped) = (0, false, false);
    for (offset, &c) in bytes[start..].iter().enumerate() {
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return body[start..=start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("structuredContent does not end: {body}");
}

fn notes_problem(id: &str) -> String {
    format!(
        r#"{{"type":"https://example.com/notes/problems/no_such_note","title":"Not Found","status":404,"detail":"no note has the id {id}","code":"no_such_note","id":"{id}"}}"#
    )
}

/// The scripted client: three connections against a fresh service.
fn drive(port: u16, label: &str) {
    let note1 = r#"{"id":"n1","title":"first","body":"a"}"#;
    let note2 = r#"{"id":"n2","title":"second","body":"b"}"#;
    let mut c = connect(port);
    let mut buffered = Vec::new();
    let mut ask = |c: &mut TcpStream, request: &str, head_only: bool| -> String {
        c.write_all(request.as_bytes()).unwrap();
        read_response(c, &mut buffered, head_only)
    };

    // One connection, kept alive: both surfaces call the same handlers.
    let created = ask(&mut c, &post("/api/v1/notes/create", r#"{"title":"first","body":"a"}"#, ""), false);
    assert_eq!(created, json_response(note1), "{label}: /api create");
    let made = ask(&mut c, &tool_call(1, "notes.create", r#"{"title":"second","body":"b"}"#), false);
    assert_eq!(structured(&made), note2, "{label}: /mcp create");
    let listed = ask(&mut c, &get("/api/v1/notes/list"), false);
    assert_eq!(body_of(&listed), format!(r#"{{"notes":[{note1},{note2}]}}"#), "{label}: /api list");
    let tool_listed = ask(&mut c, &tool_call(2, "notes.list", "{}"), false);
    assert_eq!(structured(&tool_listed), body_of(&listed), "{label}: the same list on both surfaces");
    let missing = ask(&mut c, &get("/api/v1/notes/get?id=n9"), false);
    assert_eq!(missing, problem_response("404 Not Found", &notes_problem("n9")), "{label}: /api problem");
    let tool_missing = ask(&mut c, &tool_call(3, "notes.get", r#"{"id":"n9"}"#), false);
    assert!(tool_missing.contains(r#""isError":true"#), "{label}: {tool_missing}");
    assert_eq!(structured(&tool_missing), body_of(&missing), "{label}: the same problem on both surfaces");
    let invalid = ask(&mut c, &post("/api/v1/notes/create", r#"{"title":"x"}"#, ""), false);
    assert!(invalid.starts_with("HTTP/1.1 422 Unprocessable Content\r\n"), "{label}: {invalid}");
    assert!(invalid.contains(r#""problems":[{"path":"/body","code":"missing_field""#), "{label}: {invalid}");
    let initialized = ask(
        &mut c,
        &post(
            "/mcp/v1",
            r#"{"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
            "",
        ),
        false,
    );
    assert!(
        initialized.contains(r#""protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"notes","version":"1.0.0"}"#),
        "{label}: {initialized}"
    );
    let note =
        ask(&mut c, &post("/mcp/v1", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, ""), false);
    assert_eq!(note, "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n", "{label}: a notification");
    let tools = ask(&mut c, &post("/mcp/v1", r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#, ""), false);
    for name in ["notes.create", "notes.get", "notes.list", "notes.delete"] {
        assert!(tools.contains(&format!(r#""name":"{name}""#)), "{label}: {name} in {tools}");
    }
    let head = ask(&mut c, "HEAD /healthz HTTP/1.1\r\nHost: notes\r\n\r\n", true);
    assert_eq!(
        head, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 3\r\n\r\n",
        "{label}: HEAD"
    );
    let openapi = ask(&mut c, &get("/api/v1/openapi.json"), false);
    let document = body_of(&openapi);
    assert!(document.starts_with(r#"{"openapi":"3.1.0","info":{"title":"notes","version":"1.0.0"}"#));
    // `lsc schema`'s `$defs` (schemas.lsc) are the document's components.
    assert!(
        document.contains(r##""items":{"$ref":"#/components/schemas/Note"}"##)
            && document.ends_with(r#","components":{"schemas":{"Note":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"body":{"type":"string"}},"required":["id","title","body"],"description":"One note."}}}}"#)
            && !document.contains("$defs"),
        "{label}: {document}"
    );
    let deleted =
        ask(&mut c, &post("/api/v1/notes/delete", r#"{"id":"n1"}"#, "Connection: close\r\n"), false);
    assert_eq!(
        deleted,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 11\r\n\r\n{\"id\":\"n1\"}",
        "{label}: delete with Connection: close"
    );
    assert!(closed(&mut c), "{label}: the service closes after Connection: close");

    // A request lsc/http refuses is answered, and the connection closes.
    let mut refused = connect(port);
    refused.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    let mut rest = Vec::new();
    let answer = read_response(&mut refused, &mut rest, false);
    assert!(answer.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{label}: {answer}");
    assert!(closed(&mut refused), "{label}: the service closes after a refusal");

    // The notes outlive a connection.
    let mut again = connect(port);
    let mut more = Vec::new();
    again.write_all(get("/api/v1/notes/list").as_bytes()).unwrap();
    let left = read_response(&mut again, &mut more, false);
    assert_eq!(body_of(&left), format!(r#"{{"notes":[{note2}]}}"#), "{label}: the store after a delete");

    // The same notes as REST routes, each declared once with `@route`
    // decoded by the derived decoder,
    // answered through `replyTo`, a create's Idempotency-Key kept.
    let mut r = connect(port);
    let mut kept = Vec::new();
    let mut route = |request: &str| -> String {
        r.write_all(request.as_bytes()).unwrap();
        read_response(&mut r, &mut kept, false)
    };
    let note3 = r#"{"id":"n3","title":"third","body":"c"}"#;
    let created = route(&post("/v1/notes", r#"{"title":"third","body":"c"}"#, "Idempotency-Key: k1\r\n"));
    assert_eq!(
        created,
        format!(
            "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{note3}",
            note3.len()
        ),
        "{label}: POST /v1/notes"
    );
    let replayed = route(&post("/v1/notes", r#"{"title":"third","body":"c"}"#, "Idempotency-Key: k1\r\n"));
    assert!(replayed.starts_with("HTTP/1.1 201 Created\r\n"), "{label}: {replayed}");
    assert!(replayed.contains("Idempotent-Replayed: true\r\n"), "{label}: a replay: {replayed}");
    assert_eq!(body_of(&replayed), note3, "{label}: the replay's body");
    let found = route(&get("/v1/notes/n3"));
    assert_eq!(found, json_response(note3), "{label}: GET /v1/notes/:id");
    let first = route(&get("/v1/notes?limit=1"));
    assert_eq!(body_of(&first), format!(r#"{{"data":[{note2}],"next_cursor":"c1.bjI"}}"#), "{label}: a page");
    let second = route(&get("/v1/notes?limit=1&cursor=c1.bjI"));
    assert_eq!(
        body_of(&second),
        format!(r#"{{"data":[{note3}],"next_cursor":null}}"#),
        "{label}: the last page"
    );
    let too_many = route(&get("/v1/notes?limit=101"));
    assert!(too_many.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{label}: {too_many}");
    assert!(too_many.contains(r#""code":"invalid_limit""#), "{label}: {too_many}");
    let missing = route(&get("/v1/notes/n9"));
    // A route's problem is the handler's own: `problem_base` types the
    // framework's and `/api`'s.
    let plain = notes_problem("n9").replace("https://example.com/notes/problems/no_such_note", "about:blank");
    assert_eq!(missing, problem_response("404 Not Found", &plain), "{label}: a route's problem");
    let bad = route(&post("/v1/notes", r#"{"title":5,"body":"x"}"#, ""));
    assert!(bad.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{label}: {bad}");
    assert!(bad.contains(r#""code":"invalid_request","field":"title""#), "{label}: {bad}");
    let gone = route("DELETE /v1/notes/n3 HTTP/1.1\r\nHost: notes\r\n\r\n");
    assert_eq!(gone, json_response(r#"{"id":"n3"}"#), "{label}: DELETE /v1/notes/:id");
}

/// The example, built natively and for node, each started on a port of
/// its own and driven by the same script.
#[test]
fn the_notes_example_serves_api_and_mcp_from_one_set_of_handlers() {
    let directory = scratch("example");
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/web-notes");
    let binary = directory.join("web-notes");
    succeeded(invoke(&directory, &["build", example.to_str().unwrap(), "-o", binary.to_str().unwrap()]));
    let (port, _lock) = free_port();
    let service = Service::start(Command::new(&binary), port);
    drive(port, "native");
    drop(service);

    if !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let script = directory.join("web-notes.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--target", "node", "--main", example.to_str().unwrap(), "-o", script.to_str().unwrap()],
    ));
    let (port, _lock) = free_port();
    let mut node = Command::new("node");
    node.arg(&script);
    let service = Service::start(node, port);
    drive(port, "node");
    drop(service);
}
