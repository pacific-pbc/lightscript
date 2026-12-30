//! `lsc graph --interfaces --json` (compiler/lsc/graph.lsc) end to end: the
//! built command on a program of three modules prints the
//! `lsc-graph-interfaces-v1` document (modules sorted by id, each with its
//! files, deps, test deps and digests, and a dependencies-first order), the
//! same bytes every run, from a folder and from its `.lsc` entry file; a
//! body-only edit, a private signature edit, an exported signature edit and
//! a test-file edit each move exactly the digests the reference says they
//! move; and each refusal (a missing or unknown flag, a source that names
//! nothing, a file that is no `.lsc` file, a file that does not parse, an
//! import that names no module, a cycle) exits non-zero with nothing on
//! standard output.

#[path = "support/json.rs"]
mod json;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use json::Json;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("graph_interfaces")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fresh directory holding `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = scratch(name);
    for (path, body) in files {
        write(&dir, path, body);
    }
    dir
}

fn write(dir: &Path, path: &str, body: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// `lsc graph <args>` in `dir`.
fn graph(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .arg("graph")
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_TEST_COMPILER")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The document `lsc graph --interfaces --json app` prints in `dir`, and its
/// text; any other answer fails the test.
fn document(dir: &Path) -> (Json, String) {
    let out = graph(dir, &["--interfaces", "--json", "app"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{}", text(&out.stderr));
    let doc = json::parse(&stdout).unwrap_or_else(|e| panic!("{e}:\n{stdout}"));
    (doc, stdout)
}

fn strings(value: &Json) -> Vec<String> {
    value.as_array().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

fn module<'a>(doc: &'a Json, id: &str) -> &'a Json {
    doc.get("modules")
        .unwrap()
        .as_array()
        .iter()
        .find(|m| m.get("id").and_then(Json::as_str) == Some(id))
        .unwrap_or_else(|| panic!("no module `{id}`"))
}

fn digest(doc: &Json, id: &str, key: &str) -> String {
    module(doc, id).get(key).and_then(Json::as_str).unwrap().to_string()
}

fn file_sha(doc: &Json, id: &str, path: &str) -> String {
    module(doc, id)
        .get("files")
        .unwrap()
        .as_array()
        .iter()
        .find(|f| f.get("path").and_then(Json::as_str) == Some(path))
        .and_then(|f| f.get("file_header_sha"))
        .and_then(Json::as_str)
        .unwrap_or_else(|| panic!("no file `{path}` in `{id}`"))
        .to_string()
}

const MAIN: &str = "import net\nimport util\n\nfn main[log]():\n  log(f'${net.fetch(util.one())}')\n";
const NET: &str = "import util\n\npub fn fetch(n: int) -> int:\n  n + util.one()\n";
const UTIL: &str = "pub fn one() -> int:\n  1\n\nfn hidden(x: int) -> int:\n  x\n";
// The test file imports a module the program imports (`net`) and one only
// tests import (`fixtures`), which the program's load does not read.
const UTIL_TEST: &str = concat!(
    "import net\nimport fixtures\n\n",
    "describe \"one\":\n  it \"is one\":\n    assert(one() == fixtures.one() + net.fetch(0) - 1)\n",
);
const FIXTURES: &str = "pub fn one() -> int:\n  1\n";

fn program(name: &str) -> PathBuf {
    workspace(
        name,
        &[
            ("app/main.lsc", MAIN),
            ("app/net/net.lsc", NET),
            ("app/util/util.lsc", UTIL),
            ("app/util/util.test.lsc", UTIL_TEST),
            ("app/fixtures/fixtures.lsc", FIXTURES),
        ],
    )
}

#[test]
fn prints_the_schema_sorted_and_the_same_every_run() {
    let dir = program("schema");
    let (doc, first) = document(&dir);
    assert_eq!(doc.get("schema").and_then(Json::as_str), Some("lsc-graph-interfaces-v1"));
    assert_eq!(doc.get("root").and_then(Json::as_str), Some("app"));
    let ids: Vec<String> = doc
        .get("modules")
        .unwrap()
        .as_array()
        .iter()
        .map(|m| m.get("id").and_then(Json::as_str).unwrap().to_string())
        .collect();
    assert_eq!(ids, [".", "net", "util"]);
    assert_eq!(strings(module(&doc, ".").get("deps").unwrap()), ["net", "util"]);
    assert_eq!(strings(module(&doc, "net").get("deps").unwrap()), ["util"]);
    assert!(strings(module(&doc, "util").get("deps").unwrap()).is_empty());
    assert_eq!(strings(doc.get("topo_order").unwrap()), ["util", "net", "."]);
    // What the test file imports is `util`'s `test_deps`, apart from `deps`
    // and the order: `net` imports `util`, so as a dep it would be a cycle.
    // `fixtures`, which only tests import, is no module of the load, so it
    // is kept as written.
    assert_eq!(strings(module(&doc, "util").get("test_deps").unwrap()), ["net"]);
    assert_eq!(strings(module(&doc, "util").get("test_imports_unresolved").unwrap()), ["fixtures"]);
    for id in [".", "net"] {
        assert!(strings(module(&doc, id).get("test_deps").unwrap()).is_empty(), "{id}");
        assert!(strings(module(&doc, id).get("test_imports_unresolved").unwrap()).is_empty(), "{id}");
    }
    assert_eq!(module(&doc, "util").get("dir").and_then(Json::as_str), Some("app/util"));
    let files: Vec<(String, bool)> = module(&doc, "util")
        .get("files")
        .unwrap()
        .as_array()
        .iter()
        .map(|f| {
            let path = f.get("path").and_then(Json::as_str).unwrap().to_string();
            let is_test = matches!(f.get("is_test"), Some(Json::Bool(true)));
            (path, is_test)
        })
        .collect();
    assert_eq!(
        files,
        [("app/util/util.lsc".to_string(), false), ("app/util/util.test.lsc".to_string(), true)]
    );
    for id in [".", "net", "util"] {
        for key in ["module_header_sha", "lsci_sig_digest", "inline_template_digest"] {
            let d = digest(&doc, id, key);
            assert!(d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()), "{id} {key}: {d}");
        }
    }
    assert_eq!(module(&doc, "util").get("exports_count"), Some(&Json::Number("1".to_string())));
    let (_, second) = document(&dir);
    assert_eq!(first, second, "two runs printed different bytes");
}

#[test]
fn reads_a_program_from_its_entry_file() {
    let dir = program("file");
    write(&dir, "app/main.test.lsc", "import fixtures\n\ndescribe \"main\":\n  it \"runs\":\n    pass\n");
    let out = graph(&dir, &["--interfaces", "--json", "app/main.lsc"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{}", text(&out.stderr));
    let doc = json::parse(&stdout).unwrap_or_else(|e| panic!("{e}:\n{stdout}"));
    assert_eq!(doc.get("root").and_then(Json::as_str), Some("app/main.lsc"));
    let ids: Vec<String> = doc
        .get("modules")
        .unwrap()
        .as_array()
        .iter()
        .map(|m| m.get("id").and_then(Json::as_str).unwrap().to_string())
        .collect();
    assert_eq!(ids, [".", "net", "util"]);
    assert_eq!(strings(module(&doc, ".").get("deps").unwrap()), ["net", "util"]);
    assert_eq!(strings(module(&doc, "net").get("deps").unwrap()), ["util"]);
    assert_eq!(strings(doc.get("topo_order").unwrap()), ["util", "net", "."]);
    // The root module of a file is that file alone: the folder's test file
    // is not listed, so its import is no test dep.
    let root = module(&doc, ".");
    assert_eq!(root.get("dir").and_then(Json::as_str), Some("app"));
    let files: Vec<String> = root
        .get("files")
        .unwrap()
        .as_array()
        .iter()
        .map(|f| f.get("path").and_then(Json::as_str).unwrap().to_string())
        .collect();
    assert_eq!(files, ["app/main.lsc"]);
    assert!(strings(root.get("test_imports_unresolved").unwrap()).is_empty());
    // The other modules list their test files as from the folder.
    assert_eq!(strings(module(&doc, "util").get("test_deps").unwrap()), ["net"]);
    // The same digests as from the folder: the root module of each holds
    // the same non-test file.
    let (folder, _) = document(&dir);
    for id in [".", "net", "util"] {
        for key in ["module_header_sha", "lsci_sig_digest", "inline_template_digest"] {
            assert_eq!(digest(&doc, id, key), digest(&folder, id, key), "{id} {key}");
        }
    }
}

#[test]
fn each_edit_moves_only_the_digests_it_should() {
    let dir = program("cutoffs");
    let (base, _) = document(&dir);
    let util_file = "app/util/util.lsc";

    // A body-only edit, with a comment and spacing: nothing moves.
    write(&dir, util_file, "// one\npub fn one() -> int:\n  2 - 1\n\nfn hidden(x: int) -> int:\n  x  +  0\n");
    let (body, _) = document(&dir);
    assert_eq!(file_sha(&body, "util", util_file), file_sha(&base, "util", util_file));
    for key in ["module_header_sha", "lsci_sig_digest", "inline_template_digest"] {
        assert_eq!(digest(&body, "util", key), digest(&base, "util", key), "body-only: {key}");
    }

    // A private signature edit: the file and module header digests move,
    // lsci_sig_digest and inline_template_digest do not.
    write(&dir, util_file, "pub fn one() -> int:\n  1\n\nfn hidden(x: int, y: int) -> int:\n  x\n");
    let (private, _) = document(&dir);
    assert_ne!(file_sha(&private, "util", util_file), file_sha(&base, "util", util_file));
    assert_ne!(digest(&private, "util", "module_header_sha"), digest(&base, "util", "module_header_sha"));
    assert_eq!(digest(&private, "util", "lsci_sig_digest"), digest(&base, "util", "lsci_sig_digest"));
    assert_eq!(
        digest(&private, "util", "inline_template_digest"),
        digest(&base, "util", "inline_template_digest")
    );

    // An exported signature edit: the file and module header digests and
    // lsci_sig_digest move, inline_template_digest does not (no body a
    // dependent compiles moved), and the modules that import util keep
    // their own digests.
    write(&dir, util_file, "pub fn one() waits -> int:\n  1\n\nfn hidden(x: int) -> int:\n  x\n");
    let (exported, _) = document(&dir);
    assert_ne!(file_sha(&exported, "util", util_file), file_sha(&base, "util", util_file));
    assert_ne!(digest(&exported, "util", "module_header_sha"), digest(&base, "util", "module_header_sha"));
    assert_ne!(digest(&exported, "util", "lsci_sig_digest"), digest(&base, "util", "lsci_sig_digest"));
    assert_eq!(
        digest(&exported, "util", "inline_template_digest"),
        digest(&base, "util", "inline_template_digest")
    );
    for id in [".", "net"] {
        for key in ["module_header_sha", "lsci_sig_digest", "inline_template_digest"] {
            assert_eq!(digest(&exported, id, key), digest(&base, id, key), "{id} {key}");
        }
    }

    // A test-file edit: only that file's own digest moves.
    write(&dir, util_file, UTIL);
    write(
        &dir,
        "app/util/util.test.lsc",
        "fn local() -> int:\n  1\n\ndescribe \"one\":\n  it \"is one\":\n    assert(one() == local())\n",
    );
    let (tested, _) = document(&dir);
    assert_ne!(
        file_sha(&tested, "util", "app/util/util.test.lsc"),
        file_sha(&base, "util", "app/util/util.test.lsc")
    );
    for key in ["module_header_sha", "lsci_sig_digest", "inline_template_digest"] {
        assert_eq!(digest(&tested, "util", key), digest(&base, "util", key), "test edit: {key}");
    }
}

/// `args` in `dir` exits `status`, prints nothing on standard output, and
/// says `said` on standard error.
fn refused(dir: &Path, args: &[&str], status: i32, said: &str) {
    let out = graph(dir, args);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(status), "{args:?}: stderr:\n{stderr}");
    assert!(out.stdout.is_empty(), "{args:?}: stdout:\n{}", text(&out.stdout));
    assert!(stderr.contains(said), "{args:?}: expected `{said}` in:\n{stderr}");
}

#[test]
fn refuses_the_command_line_with_status_2() {
    let dir = program("flags");
    refused(&dir, &["--json", "app"], 2, "`--interfaces` is required");
    refused(&dir, &["--interfaces", "app"], 2, "`--json` is required");
    refused(&dir, &["app"], 2, "usage: lsc graph --interfaces --json");
    refused(&dir, &["--interfaces", "--json", "--dot", "app"], 2, "`--dot` is not a flag");
    refused(&dir, &["--interfaces", "--json"], 2, "name a source");
    refused(&dir, &["--interfaces", "--json", "app", "app/net"], 2, "name one source");
    refused(&dir, &["--interfaces", "--json", "missing"], 2, "`missing` is no file or folder");
    refused(&dir, &["--interfaces", "--json", "--dep", "x=missing", "app"], 2, "not a directory");
    write(&dir, "notes.txt", "not a program\n");
    refused(&dir, &["--interfaces", "--json", "notes.txt"], 2, "`notes.txt` is no `.lsc` file");
}

#[test]
fn refuses_a_broken_program_with_status_1() {
    let dir = program("syntax");
    write(&dir, "app/net/net.lsc", "import util\n\npub fn fetch(n: int -> int:\n  n\n");
    refused(&dir, &["--interfaces", "--json", "app"], 1, "app/net/net.lsc:3:");

    let dir = program("test-syntax");
    write(&dir, "app/util/util.test.lsc", "describe (:\n");
    refused(&dir, &["--interfaces", "--json", "app"], 1, "app/util/util.test.lsc:1:");

    let dir = program("cycle");
    write(&dir, "app/util/util.lsc", "import net\n\npub fn one() -> int:\n  1\n");
    refused(&dir, &["--interfaces", "--json", "app"], 1, "cycle");

    let dir = program("nowhere");
    write(&dir, "app/net/net.lsc", "import nowhere\n\npub fn fetch(n: int) -> int:\n  n\n");
    refused(&dir, &["--interfaces", "--json", "app"], 1, "names no module");
}
