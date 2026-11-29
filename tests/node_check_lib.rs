//! `lsc check --lib --target node` (stdlib S2-19) checks a library for
//! node as tests/check_lib.rs checks it natively: lsc's packages pass, a
//! library's error and its help lines are the native check's, and a
//! library with no `main`, which plain `lsc check --target node` refuses,
//! builds with `lsc build --target node`, as the refusal's help says.
//! Off CI the node run skips when `node` is not on PATH.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).env("LSC_DIAGNOSTICS_LOG", "off").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-node-check-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `--target node` changes nothing in `lsc check --lib`: what node cannot
/// export yet is the build's to report (docs/reference.md, "Commands" item
/// 12), since a program that imports the library exports nothing of it.
#[test]
fn a_library_checks_on_node_as_natively_and_only_the_build_reports_exports() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for package in ["json", "path", "flags"] {
        let dir = root.join("lib").join(package);
        let dir = dir.to_str().unwrap();
        let out = lsc(&["check", "--lib", "--target", "node", dir]);
        assert!(out.status.success(), "lsc check --lib --target node lib/{package}: {}", text(&out.stderr));
        let plain = lsc(&["check", "--target", "node", dir]);
        assert!(!plain.status.success());
        assert_eq!(plain.stderr, lsc(&["check", dir]).stderr, "lib/{package}");
    }
    // lib/testing exports the generic `expectEqual`, which node cannot
    // export yet. (lib/path's exports all cross since #971 let unions and
    // `null` cross.)
    let built = scratch("exports");
    let out = built.join("testing");
    let testing = root.join("lib").join("testing");
    let build = lsc(&["build", "--target", "node", testing.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(!build.status.success());
    assert!(text(&build.stderr).contains(": not yet on the node target"), "{}", text(&build.stderr));
    std::fs::remove_dir_all(&built).unwrap();
    let dir = scratch("errors");
    let lib = dir.join("lib.lsc");
    let lib = lib.to_str().unwrap();
    std::fs::write(lib, "pub fn count(xs: List<int>) -> int:\n  xs.lenght()\n").unwrap();
    let native = lsc(&["check", "--lib", lib]);
    let node = lsc(&["check", "--lib", "--target", "node", lib]);
    assert!(!node.status.success());
    assert_eq!(text(&node.stderr), text(&native.stderr));
    assert!(text(&node.stderr).contains("  help: did you mean `length`?\n"), "{}", text(&node.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_checked_library_builds_and_runs_on_node() {
    if !node_available() {
        return;
    }
    let dir = scratch("build");
    let lib = dir.join("lib.lsc");
    std::fs::write(&lib, "pub fn count(xs: List<int>) -> int:\n  xs.length()\n").unwrap();
    let lib = lib.to_str().unwrap();
    assert!(lsc(&["check", "--lib", "--target", "node", lib]).status.success());
    let out = dir.join("lib.mjs");
    let build = lsc(&["build", "--target", "node", lib, "-o", out.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let script = format!(
        "import {{ count }} from {:?}; console.log(String(count([1n, 2n, 3n])));",
        out.to_str().unwrap()
    );
    let run = Command::new("node").args(["--input-type=module", "-e", &script]).output().unwrap();
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "3\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An error family crosses no node export (☑️, error families, Q8): a
/// parameter of one is refused at the build, and an interface that holds
/// one takes only a handle, never a JS object, which would be no member.
#[test]
fn an_error_family_crosses_no_node_export() {
    let family =
        "error interface Failure:\n  message: str\n\nerror struct Missing impl Failure:\n  message: str\n\n";
    let dir = scratch("family-param");
    let lib = dir.join("lib.lsc");
    std::fs::write(&lib, format!("{family}pub fn readMessage(x: Failure) -> str:\n  x.message\n")).unwrap();
    let out = dir.join("lib.mjs");
    let build = lsc(&["build", "--target", "node", lib.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    let stderr = text(&build.stderr);
    assert!(!build.status.success(), "{stderr}");
    assert!(stderr.contains("exporting a `Failure` value: not yet on the node target"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
    // A union that holds a family crosses no more than the family does,
    // though a union with an interface member does.
    let union_param = "pub fn readMessage(x: str | Failure) -> str:\n  if x is str: return x\n  x.message\n";
    let union_result =
        "pub fn find(n: int) -> str | Failure:\n  if n > 0: return \"found\"\n  Missing(message: \"none\")\n";
    // The parameter's check names the member it refuses, `Failure`, and
    // the result's the whole union, `Failure | String`.
    for (name, source, refused) in [
        ("family-union-param", union_param, "`Failure`"),
        ("family-union-result", union_result, "`Failure | str`"),
    ] {
        let dir = scratch(name);
        let lib = dir.join("lib.lsc");
        std::fs::write(&lib, format!("{family}{source}")).unwrap();
        let out = dir.join("lib.mjs");
        let build = lsc(&["build", "--target", "node", lib.to_str().unwrap(), "-o", out.to_str().unwrap()]);
        let stderr = text(&build.stderr);
        assert!(!build.status.success(), "{name}: {stderr}");
        assert!(
            stderr.contains(refused) && stderr.contains("not yet on the node target"),
            "{name}: {stderr}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
    if !node_available() {
        return;
    }
    let dir = scratch("family-field");
    let lib = dir.join("lib.lsc");
    let envelope = "interface Envelope:\n  failure: Failure\n\npub fn readMessage(x: Envelope) -> str:\n  x.failure.message\n";
    std::fs::write(&lib, format!("{family}{envelope}")).unwrap();
    let out = dir.join("lib.mjs");
    let build = lsc(&["build", "--target", "node", lib.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let script = format!(
        "import {{ readMessage }} from {:?}; console.log(readMessage({{ failure: {{ message: \"m\" }} }}));",
        out.to_str().unwrap()
    );
    let run = Command::new("node").args(["--input-type=module", "-e", &script]).output().unwrap();
    let stderr = text(&run.stderr);
    assert!(!run.status.success(), "a JS object took a family's place: {}", text(&run.stdout));
    assert!(stderr.contains("field `Envelope.failure` is a `Failure`"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}
