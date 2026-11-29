//! The pure LightScript SHA-1 package and the base64 builtins of `Bytes`
//! (docs/l7-sha1-base64.md), exercised through the package-aware CLI
//! natively and on node, plain and under tests/golden_node.rs's poisoned
//! prelude: lib/sha1's own test program, the base64 one that was
//! lib/base64's until lsc removed it, and the WebSocket accept value of RFC
//! 6455 section 1.3, which needs both.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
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

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A package hash covers nested test files, so each test package is copied
/// out of its library, its relative dependency paths are pointed at the
/// libraries, and it is locked there, as tests/l3_jsonpath.rs does.
fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l7-sha1-base64")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root.join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs the package in `directory` natively, then builds it for node and
/// runs it plain and poisoned. Every run must succeed, and node's standard
/// output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "."]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// FIPS 180-2 and RFC 3174's known answers (the empty message, "abc", the
/// 448-bit and 896-bit messages, RFC 3174's test 4 and one million `a`s),
/// and the padding edges at 55, 56, 63, 64 and 65 bytes.
#[test]
fn sha1_known_answers_and_padding_edges_on_native_and_node() {
    let directory = workspace(
        "sha1",
        include_str!("../lib/sha1/tests/package.lsc"),
        include_str!("../lib/sha1/tests/main.lsc"),
        &[("..", "lib/sha1")],
    );
    assert_eq!(same_on_native_and_node(&directory), "sha1 cases passed\n");
}

/// RFC 4648 section 10's vectors both ways in both alphabets, every byte
/// value round-tripped, and refused input with its offset and message, by
/// the builtins. The counts pin which of 1,034 probe inputs decode and which
/// are refused, as they did for lib/base64.
#[test]
fn base64_vectors_and_refusals_on_native_and_node() {
    let directory = workspace(
        "base64",
        "Package(\n  name: \"lsc/base64_tests\"\n  version: \"0.1.0\"\n  capabilities: [log]\n)\n",
        include_str!("l7_sha1_base64/base64.lsc"),
        &[],
    );
    assert_eq!(
        same_on_native_and_node(&directory),
        "never crashes: 389 decoded, 645 refused\nlenient never crashes: 848 decoded, 1200 refused\nbase64 cases passed\n"
    );
}

const ACCEPT_MANIFEST: &str = "Package(
  name: \"lsc/websocket_accept\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"sha1\", path: \"../sha1\")]
)
";

const ACCEPT: &str = "import sha1

// RFC 6455 section 1.3: the server's `Sec-WebSocket-Accept` for a client's
// `Sec-WebSocket-Key` is base64(SHA-1(key + the protocol's GUID)).
fn accept(key: str) -> str:
  sha1.sha1((key + \"258EAFA5-E914-47DA-95CA-C5AB0DC85B11\").bytes()).base64()

fn main[log]():
  key = \"dGhlIHNhbXBsZSBub25jZQ==\"
  print(accept(key))
  // Section 4.2.1: a valid key decodes to 16 bytes.
  nonce = Bytes.fromBase64(key)
  if nonce is ParseError: print(nonce.message) else: print(nonce.length())
";

/// RFC 6455 section 1.3's example handshake: the key
/// `dGhlIHNhbXBsZSBub25jZQ==` gives the accept value
/// `s3pPLMBiTxaQ9kYGzzhZRbK+xOo=`.
#[test]
fn websocket_accept_of_rfc_6455_on_native_and_node() {
    let directory = workspace("accept", ACCEPT_MANIFEST, ACCEPT, &[("../sha1", "lib/sha1")]);
    assert_eq!(same_on_native_and_node(&directory), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\n16\n");
}
