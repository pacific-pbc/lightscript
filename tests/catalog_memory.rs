//! Catalog C1a task 7 (design 1290, section 6 item 7): the memory module's
//! signatures (tests/catalog/memory) served end to end. `lsc catalog
//! --serve` writes the dispatch; a host narrows `fs.read` and `fs.write` to
//! a scratch data directory and serves it over MCP stdio. The stub bodies
//! read and write plain files there: `MEMORY.md` and one file per memory.
//!
//! Write operations go through `call_write` with an idempotency key; the
//! host keeps an `idempotencyStore()`, so a retry replays the first result.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};

/// The tool for `memory.learn` and `memory.flag_stale`.
const WRITE_TOOL: &str = "call_write";

const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("catalog_memory").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ok(out: Output) -> Output {
    assert!(out.status.success(), "{}", text(&out));
    out
}

/// The host: it takes the data directory as its one argument, narrows
/// `fs.read` and `fs.write` to it, and runs each call through the
/// generated dispatch with that directory as `data`.
const MEMORY_HOST: &str = r#"import lsc/catalog_server.{Call, CallResult, Namespace, Server, begin, buildCatalog, drawKey, finishCall, idempotencyStore, lineReader, respond}
import dispatch

fn serve[stdio, fs.read, fs.write, log.stderr, random, clock](dir: str, key: Bytes) -> null | IoError:
  ops = dispatch.ops()
  server = Server(
    name: "memory"
    version: "0.1.0"
    instructions: "Read the catalog tool first."
    example_path: "memory.read_index"
    read_title: "Call a read operation"
    read_description: "Run an operation whose effects are read."
    sensitive_title: "Call a sensitive operation"
    sensitive_description: "Run an operation whose effects are sensitive."
    catalog: buildCatalog("1.0.0", Namespace(path: "", summary: "A clip's memory.", when: "Read it first.", why: "It lists the operations.", how: "Read a namespace."), [], ops)
    ops: ops
    key: key
  )
  mut store = idempotencyStore()
  mut reader = lineReader()
  let open = true
  while open:
    chunk <= stdio.input.read(max: 65536)
    let bytes = Bytes.withCapacity(0)
    if chunk is null:
      now open = false
      now bytes = "\n".bytes()
    else:
      now bytes = chunk!
    frames = now reader.feed(bytes)
    for frame in frames:
      if frame.refusal != "":
        await respond(frame.refusal)!
        continue
      step <= begin(server, frame.text, frame.bytes, clock.nowMs())
      let out = step.line
      call = step.call
      if call is Call:
        replayed = store.replay(call)
        if replayed is CallResult:
          now out <= finishCall(server, call, replayed)
        else:
          result <= dispatch.dispatch(server, call, dir)
          now store.keep(call, result)
          now out <= finishCall(server, call, result)
      if out != "": await respond(out)!
  null

scopes:
  Scope("memory:read", class: read)
  Scope("memory:sensitive", class: sensitive)
  Scope("memory:write", class: write)

fn main[stdio, fs.read, fs.write, args, log.stderr, random, clock]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  if dir == "":
    _ <= log.err("usage: lsc run . -- <data dir>")
    return OtherIoError(message: "usage")
  key <= drawKey()!
  await serve[stdio, fs.read.under(dir), fs.write.under(dir), log.stderr, random, clock](dir, key)
"#;

/// A scratch tree: `host` (the generated dispatch, the module and the
/// host), `data` (the served directory, seeded) and `outside` (a sibling
/// the server must never touch).
struct Tree {
    host: PathBuf,
    data: PathBuf,
    outside: PathBuf,
}

const INDEX: &str = "# Memory Index\n## Placeholders\n- [alpha-note.md](alpha-note.md) — The first placeholder memory.\n- [beta-note.md](beta-note.md) — The second placeholder memory.\n";

fn tree(name: &str) -> Tree {
    let base = scratch(name);
    let (host, data, outside) = (base.join("host"), base.join("data"), base.join("outside"));
    for dir in [&host, &data, &outside] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let out = lsc()
        .arg("catalog")
        .arg("--serve")
        .arg(host.join("dispatch"))
        .arg("--data")
        .arg(root().join("tests/catalog/memory"))
        .output()
        .unwrap();
    ok(out);
    std::fs::create_dir_all(host.join("memory")).unwrap();
    std::fs::copy(root().join("tests/catalog/memory/memory/memory.lsc"), host.join("memory/memory.lsc"))
        .unwrap();
    std::fs::write(host.join("main.lsc"), MEMORY_HOST).unwrap();
    std::fs::write(
        host.join("package.lsc"),
        "Package(\n  name: \"lsc/memory_host\"\n  version: \"0.1.0\"\n  capabilities: [stdio, fs.read, fs.write, args, log.stderr, random, clock]\n  deps: []\n)\n",
    )
    .unwrap();
    ok(lsc().args(["pkg", "lock", "."]).current_dir(&host).output().unwrap());
    std::fs::write(data.join("MEMORY.md"), INDEX).unwrap();
    std::fs::write(data.join("alpha-note.md"), "Placeholder text one.\nThe word lantern appears here.\n")
        .unwrap();
    std::fs::write(data.join("beta-note.md"), "Placeholder text two.\nNo match on this line.\n").unwrap();
    Tree { host, data, outside }
}

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u32,
}

impl Server {
    fn start(tree: &Tree) -> Server {
        let mut child = lsc()
            .args(["run", "."])
            .arg("--")
            .arg(&tree.data)
            .current_dir(&tree.host)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, stdout, next_id: 1 }
    }

    /// One `tools/call`; returns the response line.
    fn call(&mut self, tool: &str, arguments: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments},{META}}}}}"#
        );
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut out = String::new();
        self.stdout.read_line(&mut out).unwrap();
        if !out.ends_with('\n') {
            let mut err = String::new();
            let _ = std::io::Read::read_to_string(self.child.stderr.as_mut().unwrap(), &mut err);
            panic!("no response line for {line}; got {out:?}; stderr:\n{err}");
        }
        out
    }

    /// A `memory.learn` with a fresh idempotency key.
    fn learn(&mut self, file: &str, body: &str) -> String {
        let key = format!("learn-{}", self.next_id);
        self.call(
            WRITE_TOOL,
            &format!(
                r#"{{"path":"memory.learn","args":{{"file":"{file}","hook":"A placeholder hook.","section":"Placeholders","body":"{body}","idempotency_key":"{key}"}}}}"#
            ),
        )
    }

    fn finish(mut self) {
        drop(self.stdin.take());
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut self.stdout, &mut rest).unwrap();
        let mut err = String::new();
        std::io::Read::read_to_string(self.child.stderr.as_mut().unwrap(), &mut err).unwrap();
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the server exits 0 at end of input; stderr: {err}");
        assert_eq!(rest, "");
    }
}

/// The string value of the first `"key":"..."` in `json`.
fn string_field(json: &str, key: &str) -> Option<String> {
    let start = json.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let len = json[start..].find('"')?;
    Some(json[start..start + len].to_string())
}

fn has(out: &str, part: &str) {
    assert!(out.contains(part), "missing {part}\n{out}");
}

/// Every file under `dir`, relative, sorted.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn memory_four_ops_answer() {
    let t = tree("four");
    let mut s = Server::start(&t);

    let out = s.call("call_read", r#"{"path":"memory.read_index"}"#);
    has(&out, r#""isError":false"#);
    has(&out, r#""file":"alpha-note.md""#);
    has(&out, r#""hook":"The first placeholder memory.""#);
    has(&out, r#""section":"Placeholders""#);
    has(&out, r#""file":"beta-note.md""#);

    let out = s.learn("gamma-note.md", "Placeholder text three, with lantern.");
    has(&out, r#""isError":false"#);
    has(&out, r#""file":"gamma-note.md""#);
    has(&out, r#""bytes":37"#);

    let out = s.call("call_sensitive", r#"{"path":"memory.search","args":{"query":"lantern"}}"#);
    has(&out, r#""isError":false"#);
    has(&out, r#""file":"alpha-note.md","line":2,"text":"The word lantern appears here.""#);
    has(&out, r#""file":"gamma-note.md","line":1"#);
    has(&out, r#""next_cursor":null"#);
    // A sensitive operation through call_read is the wrong tool.
    let out = s.call("call_read", r#"{"path":"memory.search","args":{"query":"lantern"}}"#);
    has(&out, r#""code":"wrong_tool""#);

    let out = s.call(
        WRITE_TOOL,
        r#"{"path":"memory.flag_stale","args":{"file":"alpha-note.md","reason":"A newer placeholder replaced it.","idempotency_key":"f1"}}"#,
    );
    has(&out, r#""isError":false"#);
    has(&out, r#""file":"alpha-note.md""#);

    let out = s.call("call_read", r#"{"path":"memory.read_index"}"#);
    has(&out, r#""file":"gamma-note.md""#);
    has(&out, "(stale: A newer placeholder replaced it.)");

    // The error member of each write operation.
    let out = s.call(
        WRITE_TOOL,
        r#"{"path":"memory.flag_stale","args":{"file":"missing.md","reason":"x","idempotency_key":"f2"}}"#,
    );
    has(&out, r#""isError":true"#);
    has(&out, r#""type":"MemoryRefused""#);
    has(&out, r#""code":"not_found""#);
    let out = s.learn("gamma-note.md", "again");
    has(&out, r#""code":"name_taken""#);
    // A retry with the first key replays the first result, not name_taken.
    let out = s.call(
        WRITE_TOOL,
        r#"{"path":"memory.flag_stale","args":{"file":"alpha-note.md","reason":"A newer placeholder replaced it.","idempotency_key":"f1"}}"#,
    );
    has(&out, r#""isError":false"#);
    has(&out, r#""file":"alpha-note.md""#);
    // The first learn was call 2, so its key is `learn-2`.
    let gamma = r#"{"path":"memory.learn","args":{"file":"gamma-note.md","hook":"A placeholder hook.","section":"Placeholders","body":"Placeholder text three, with lantern.","idempotency_key":"learn-2"}}"#;
    let out = s.call(WRITE_TOOL, gamma);
    has(&out, r#""isError":false"#);
    has(&out, r#""bytes":37"#);
    // The same key with other arguments is a conflict.
    let out = s.call(
        WRITE_TOOL,
        r#"{"path":"memory.flag_stale","args":{"file":"beta-note.md","reason":"x","idempotency_key":"f1"}}"#,
    );
    has(&out, r#""code":"idempotency_conflict""#);
    // A write operation through call_read is the wrong tool, and writes nothing.
    let out =
        s.call("call_read", &gamma.replace("gamma-note.md", "epsilon-note.md").replace("learn-2", "r1"));
    has(&out, r#""code":"wrong_tool""#);
    assert!(!t.data.join("epsilon-note.md").exists());
    let out = s.learn("no-suffix", "x");
    has(&out, r#""code":"bad_name""#);
    // A missing field is a typed problem with the field's @hint.
    let out = s.call(
        WRITE_TOOL,
        r#"{"path":"memory.learn","args":{"hook":"h","section":"s","body":"b","idempotency_key":"k"}}"#,
    );
    has(&out, r#""code":"missing_field""#);
    has(&out, r#""path":"/args/file""#);
    has(&out, "Use a name like `check-x-before-y.md`.");
    s.finish();

    let index = std::fs::read_to_string(t.data.join("MEMORY.md")).unwrap();
    assert!(index.contains("- [gamma-note.md](gamma-note.md) — A placeholder hook.\n"), "{index}");
    assert!(
        index.contains("- [alpha-note.md](alpha-note.md) — The first placeholder memory. (stale: A newer placeholder replaced it.)\n"),
        "{index}"
    );
}

#[test]
fn memory_learn_writes_only_under_data_dir() {
    let t = tree("only-data");
    let host_before = files_under(&t.host);
    let mut s = Server::start(&t);
    let out = s.learn("delta-note.md", "Placeholder text four.");
    has(&out, r#""isError":false"#);
    s.finish();

    assert_eq!(
        files_under(&t.data),
        ["MEMORY.md", "alpha-note.md", "beta-note.md", "delta-note.md"],
        "the new memory and the index, and no `.next` file left"
    );
    assert_eq!(std::fs::read_to_string(t.data.join("delta-note.md")).unwrap(), "Placeholder text four.");
    let index = std::fs::read_to_string(t.data.join("MEMORY.md")).unwrap();
    assert!(index.starts_with(INDEX), "the old lines stay first:\n{index}");
    assert!(index.ends_with("- [delta-note.md](delta-note.md) — A placeholder hook.\n"), "{index}");
    assert!(files_under(&t.outside).is_empty());
    // `lsc run` may cache a build in the host; the operation adds nothing
    // there beside it.
    let host_after: Vec<String> =
        files_under(&t.host).into_iter().filter(|f| !host_before.contains(f)).collect();
    assert!(host_after.iter().all(|f| !f.ends_with(".md")), "{host_after:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["delta-note.md", "MEMORY.md"] {
            let mode = std::fs::metadata(t.data.join(name)).unwrap().permissions().mode() & 0o777;
            // MEMORY.md is rewritten through `.next` with mode 0o600.
            assert_eq!(mode, 0o600, "{name}");
        }
    }
}

#[test]
fn memory_path_escape_is_permission_denied() {
    let t = tree("escape");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&t.outside, t.data.join("link")).unwrap();
    let absolute = t.outside.join("abs-note.md");
    let mut s = Server::start(&t);
    for file in [
        "../x.md".to_string(),
        "../outside/y.md".to_string(),
        absolute.display().to_string(),
        "link/z.md".to_string(),
    ] {
        if file.starts_with("link/") && !cfg!(unix) {
            continue;
        }
        let out = s.learn(&file, "Placeholder text that must not land.");
        has(&out, r#""isError":true"#);
        has(&out, r#""type":"MemoryRefused""#);
        assert!(out.contains(r#""code":"permission_denied""#), "{file}: {out}");
    }
    s.finish();

    assert!(files_under(&t.outside).is_empty(), "{:?}", files_under(&t.outside));
    assert!(!t.data.parent().unwrap().join("x.md").exists());
    // A refused name leaves the index unchanged.
    assert_eq!(std::fs::read_to_string(t.data.join("MEMORY.md")).unwrap(), INDEX);
}

#[test]
fn memory_search_pages_with_a_cursor() {
    let t = tree("pages");
    let lines: String = (1..=5).map(|i| format!("Placeholder needle line {i}.\n")).collect();
    std::fs::write(t.data.join("epsilon-note.md"), lines).unwrap();
    let mut s = Server::start(&t);
    let search = |s: &mut Server, args: &str| {
        s.call("call_sensitive", &format!(r#"{{"path":"memory.search","args":{{{args}}}}}"#))
    };

    let first = search(&mut s, r#""query":"needle","page_size":2"#);
    has(&first, r#""line":1,"text":"Placeholder needle line 1.""#);
    has(&first, r#""line":2,"#);
    assert!(!first.contains(r#""line":3,"#), "{first}");
    let cursor = string_field(&first, "next_cursor").expect("a second page");

    let second = search(&mut s, &format!(r#""query":"needle","page_size":2,"cursor":"{cursor}""#));
    has(&second, r#""line":3,"#);
    has(&second, r#""line":4,"#);
    assert!(!second.contains(r#""line":2,"#), "{second}");
    let cursor2 = string_field(&second, "next_cursor").expect("a third page");

    let third = search(&mut s, &format!(r#""query":"needle","page_size":2,"cursor":"{cursor2}""#));
    has(&third, r#""line":5,"#);
    has(&third, r#""next_cursor":null"#);

    // The cursor binds the query.
    let out = search(&mut s, &format!(r#""query":"lantern","page_size":2,"cursor":"{cursor}""#));
    has(&out, r#""code":"cursor_mismatch""#);
    // A tampered cursor is refused.
    let mut bytes = cursor.clone().into_bytes();
    let mid = bytes.len() / 2;
    bytes[mid] = if bytes[mid] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(bytes).unwrap();
    let out = search(&mut s, &format!(r#""query":"needle","cursor":"{tampered}""#));
    has(&out, r#""code":"invalid_cursor""#);
    s.finish();
}
