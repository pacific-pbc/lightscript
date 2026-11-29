//! The pure LightScript `lsc/browser` package, a completion policy's reply
//! to the browser host's typed text,
//! natively and on node, plain and under tests/golden_node.rs's poisoned
//! prelude: its own test program, lib/browser/tests/main.lsc.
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
        .join("lib-browser")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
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

/// lib/browser's own test program: replies, the item count, each field's
/// rules (control and bidi characters among them), the token's, and lengths in UTF-16 units with characters whose
/// UTF-8 bytes and code points would count otherwise. A package hash
/// covers nested test files, so the test package is copied out of
/// lib/browser, pointed at the library, and locked there, as
/// tests/s1_strict_text.rs does for lib/utf8. Node's standard output must
/// be native's byte for byte, plain and poisoned.
#[test]
fn lsc_browser_replies_keep_the_host_s_rules_on_native_and_node() {
    let directory = scratch("package");
    let library = root().join("lib/browser");
    let manifest = include_str!("../lib/browser/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/browser/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let native = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(
        native,
        "replies: suggest and convert\n\
         counts: 8 items pass, 9 fail\n\
         fields: empty, tab, newline, control and bidi refused\n\
         tokens: empty and newline refused\n\
         lengths: 256 UTF-16 units pass, 257 fail\n\
         browser cases passed\n"
    );
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
}
