//! The pure LightScript URL package, lsc/url (docs/lib-url.md), through the
//! package-aware CLI natively and on node, plain and under
//! tests/golden_node.rs's poisoned prelude: its own test program with the
//! web-platform-tests vectors of lib/url/tests/wpt, and a script that
//! imports the embedded `lsc/url` with no manifest.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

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

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-url")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of lib/url, its relative dependency paths are pointed at the
/// libraries, and it is locked there, as tests/l7_sha1_base64.rs does.
fn test_package() -> PathBuf {
    let directory = scratch("tests");
    let mut manifest = include_str!("../lib/url/tests/package.lsc").to_string();
    for (relative, library) in [("..", "lib/url"), ("../../json", "lib/json")] {
        let absolute = root().join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/url/tests/main.lsc")).unwrap();
    std::fs::write(directory.join("wpt.lsc"), include_str!("../lib/url/tests/wpt.lsc")).unwrap();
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

/// Runs `program` (`.` for a package, or a file) in `directory` natively,
/// then builds it for node and runs it plain and poisoned, each with
/// `arguments`. Every run must succeed, and node's standard output must be
/// native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path, program: &str, dev: bool, arguments: &[&str]) -> String {
    let mut run = vec!["run"];
    if dev {
        run.push("--dev");
    }
    run.push(program);
    if !arguments.is_empty() {
        run.push("--");
        run.extend(arguments);
    }
    let native = succeeded(invoke(directory, &run));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    let mut build = vec!["build"];
    if dev {
        build.push("--dev");
    }
    build.extend(["--target", "node", "--main", program, "-o", script.to_str().unwrap()]);
    succeeded(invoke(directory, &build));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(
            Command::new("node").arg(&script).args(arguments).current_dir(directory).output().unwrap(),
        );
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// The hand-written cases (encoders, decoders, the form codec, queries,
/// accessors, RFC 3986 section 5.4's resolution examples, builders,
/// refusals with offsets and messages, round trips), then every case of
/// WPT's urltestdata.json, toascii.json and IdnaTestV2.json.
#[test]
fn url_cases_and_web_platform_tests_on_native_and_node() {
    let directory = test_package();
    let wpt = root().join("lib/url/tests/wpt");
    assert_eq!(
        same_on_native_and_node(&directory, ".", true, &[wpt.to_str().unwrap()]),
        "url cases passed\n\
         urltestdata: 896 passed, 0 failed\n\
         toascii: 87 passed, 0 failed\n\
         IdnaTestV2: 2670 passed, 0 failed\n"
    );
}

const SCRIPT: &str = "import lsc/url

fn main[log]():
  u = url.parse(\"https://user@Example.COM:8443/a/../b c?q=1&q=2#top\")
  if u is ParseError:
    _ <= log.out(u.message)
    return
  _ <= log.out(u.text())
  _ <= log.out(u.host ?: \"\")
  _ <= log.out((u.portOrDefault()?.number ?: 0).text())
  for v in url.allValues(u.queryPairs(), \"q\"):
    _ <= log.out(v)
  _ <= log.out(url.encodeComponent(\"a b&c/d\"))
  _ <= log.out(url.encodeForm([(\"name\", \"Ada Lovelace\"), (\"x\", \"1+1=2\")]))
  bad = url.parse(\"example.com/x\")
  if bad is ParseError: _ <= log.out(bad.at.text() + \": \" + bad.message)
";

/// A prod script imports the embedded package by its name, with no
/// manifest, and gets the same answers on both targets.
#[test]
fn a_script_imports_lsc_url_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    assert_eq!(
        same_on_native_and_node(&directory, "main.lsc", false, &[]),
        "https://user@example.com:8443/b%20c?q=1&q=2#top\n\
         example.com\n\
         8443\n\
         1\n\
         2\n\
         a%20b%26c%2Fd\n\
         name=Ada+Lovelace&x=1%2B1%3D2\n\
         0: `example.com/x` has no scheme: write a whole URL, as in `https://example.com/`, \
         or resolve it against one with `base.resolve(text)`\n"
    );
}
