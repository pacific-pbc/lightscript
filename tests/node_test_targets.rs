//! lsc/push, Nov 25 2026: one test file in a
//! folder with `// targets: native` made `lsc test --target node <dir>`
//! skip the whole folder ("SKIP lib/push/tests (// targets: native)"), so
//! the 38 tests beside it that run on node were skipped too. Now that file
//! alone is left out of the folder's node build and listed as a skip, and
//! the folder's other files build and run (tester.lsc, `excludedFiles`;
//! directory.lsc, `readDirectoryAt`). A folder whose every test file is
//! native-only is still skipped whole.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node-test-targets").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env_remove("LSC_NODE_GAPS")
        .args(args)
        .output()
        .unwrap()
}

fn shown(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

const SUM: &str = "pub fn sum(a: int in 0..100, b: int in 0..100) -> int:\n  a + b\n";
const SUM_TEST: &str =
    "import lsc/testing.{expectEqual}\n\ndescribe \"sum\":\n  it \"adds\":\n    expectEqual(sum(2, 3), 5)!\n";
/// Native only: `fs.symlink` is not on the node target, so a node build of
/// this file fails; it must be left out, not just its result hidden.
const LINKS_TEST: &str = "// Native only: fs.symlink.\n// targets: native\nimport lsc/testing.{expect}\n\ndescribe \"links\":\n  it \"makes a link\" [fs]:\n    dir <= (fs.makeTempDir(\"node-targets-\"))!\n    await fs.writeText(dir + \"/real\", \"x\")!\n    await fs.symlink(dir + \"/real\", dir + \"/link\")!\n    there <= fs.exists(dir + \"/link\")\n    expect(there is bool and there, \"the link is there\")!\n    await fs.removeTree(dir)!\n";

#[test]
fn a_native_only_test_file_leaves_only_itself_out_on_node() {
    let dir = workspace(
        "one-native",
        &[("calc/calc.lsc", SUM), ("calc/sum.test.lsc", SUM_TEST), ("calc/links.test.lsc", LINKS_TEST)],
    );
    let native = lsc(&dir, &["test", "calc"]);
    assert!(native.status.success(), "{}", shown(&native));
    assert!(shown(&native).contains("2 passed, 0 failed"), "{}", shown(&native));
    if !node_available() {
        return;
    }
    let node = lsc(&dir, &["test", "--target", "node", "calc"]);
    let out = shown(&node);
    assert!(node.status.success(), "{out}");
    assert!(out.contains("SKIP calc/links.test.lsc (// targets: native)"), "{out}");
    assert!(out.contains("PASS calc ("), "{out}");
    assert!(out.contains("1 passed, 0 failed, 1 skipped"), "{out}");
    // `lsc test` lists the skip once: the loader's note is for other
    // commands (counted read 751644, blocker 1).
    assert!(!out.contains("note:"), "{out}");
    // Naming the native-only file runs nothing on node and skips it.
    let named = lsc(&dir, &["test", "--target", "node", "calc/links.test.lsc"]);
    let named_out = shown(&named);
    assert!(named.status.success(), "{named_out}");
    assert!(named_out.contains("SKIP calc/links.test.lsc (// targets: native)"), "{named_out}");
    assert!(!named_out.contains("PASS calc ("), "{named_out}");
    // Naming the folder twice, or with the left-out file, lists its skip
    // once.
    for words in [&["calc", "calc"][..], &["calc", "calc/links.test.lsc"][..]] {
        let mut args = vec!["test", "--target", "node"];
        args.extend_from_slice(words);
        let twice = lsc(&dir, &args);
        let twice_out = shown(&twice);
        assert!(twice.status.success(), "{twice_out}");
        assert_eq!(twice_out.matches("SKIP calc/links.test.lsc").count(), 1, "{twice_out}");
        assert!(twice_out.contains("1 passed, 0 failed, 1 skipped"), "{twice_out}");
    }
    // Naming the other file runs it alone, with no skip.
    let sibling = lsc(&dir, &["test", "--target", "node", "calc/sum.test.lsc"]);
    let sibling_out = shown(&sibling);
    assert!(sibling.status.success(), "{sibling_out}");
    assert!(sibling_out.contains("PASS calc ("), "{sibling_out}");
    assert!(sibling_out.contains("1 passed, 0 failed"), "{sibling_out}");
    assert!(!sibling_out.contains("SKIP"), "{sibling_out}");
    // `lsc check --tests` for node checks the rest and names the file it
    // left out.
    let check = lsc(&dir, &["check", "--target", "node", "--tests", "calc"]);
    let check_out = shown(&check);
    assert!(check.status.success(), "{check_out}");
    assert!(
        check_out.contains("note: calc/links.test.lsc is left out of this `--tests` load for target `node` (// targets: native)"),
        "{check_out}"
    );
}

/// A node-only test file is left out natively, and its `it` block, which
/// would fail if it ran, never runs (counted read 750436, blocker 2).
const NODE_ONLY_TEST: &str = "// targets: node\nimport lsc/testing.{expect}\n\ndescribe \"node only\":\n  it \"would fail natively\":\n    expect(false, \"this ran natively\")!\n";

#[test]
fn a_node_only_test_file_leaves_only_itself_out_natively() {
    let dir = workspace(
        "one-node",
        &[
            ("calc/calc.lsc", SUM),
            ("calc/sum.test.lsc", SUM_TEST),
            ("calc/nodeonly.test.lsc", NODE_ONLY_TEST),
        ],
    );
    let native = lsc(&dir, &["test", "calc"]);
    let out = shown(&native);
    assert!(native.status.success(), "{out}");
    assert!(out.contains("SKIP calc/nodeonly.test.lsc (// targets: node)"), "{out}");
    assert!(out.contains("PASS calc ("), "{out}");
    assert!(out.contains("1 passed, 0 failed, 1 skipped"), "{out}");
    assert!(!out.contains("this ran natively"), "{out}");
    assert!(!out.contains("note:"), "{out}");
}

#[test]
fn a_folder_of_native_only_test_files_is_still_skipped_whole_on_node() {
    let dir = workspace("all-native", &[("links/links.test.lsc", LINKS_TEST)]);
    if !node_available() {
        return;
    }
    let node = lsc(&dir, &["test", "--target", "node", "links"]);
    let out = shown(&node);
    assert!(node.status.success(), "{out}");
    assert!(out.contains("SKIP links (// targets: native)"), "{out}");
}
