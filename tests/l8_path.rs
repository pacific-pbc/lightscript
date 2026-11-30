//! The pure LightScript `lsc/path` package (docs/l8-path.md), natively and
//! on node, plain and under tests/golden_node.rs's poisoned prelude:
//!
//! 1. its own test program, lib/path/tests/main.lsc: Go's and Node's test
//!    tables, and laws such as `join(dir(p), base(p)) == clean(p)` over
//!    every path of up to four elements from a small alphabet;
//! 2. its answers for the 1,391 inputs of tests/l8_path/corpus.txt against
//!    two oracles: Node's path.posix, run here (tests/l8_path/node.mjs), and
//!    Go's path and path/filepath, whose answers tests/l8_path/go.txt keeps
//!    (tests/l8_path/oracle.go writes it, and the last test checks it where
//!    `go` is on PATH);
//! 3. the errors that name the fix for its likely misuses.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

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
        .join("l8-path")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so a test package is copied
/// out of the library, its dependency pointed at lib/path, and locked
/// there, as tests/l7_sha1_base64.rs does.
fn workspace(name: &str, manifest: &str, source: &str) -> PathBuf {
    let directory = scratch(name);
    let library = root().join("lib/path");
    let manifest = manifest.replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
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

/// Runs the package in `directory` natively with `args`, then builds it
/// for node and runs it plain and poisoned. Every run must succeed, and
/// node's standard output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path, args: &[&str]) -> String {
    let mut run = vec!["run", "--dev", ".", "--"];
    run.extend(args);
    let native = succeeded(invoke(directory, &run));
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
        let node =
            succeeded(Command::new("node").arg(&script).args(args).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// Go's and Node's test tables for each function, and the laws they keep
/// over 4,664 paths and 64,516 pairs.
#[test]
fn path_cases_and_laws_on_native_and_node() {
    let directory = workspace(
        "cases",
        include_str!("../lib/path/tests/package.lsc"),
        include_str!("../lib/path/tests/main.lsc"),
    );
    assert_eq!(
        same_on_native_and_node(&directory, &[]),
        "path cases passed: 213\none-path laws held for 4664 paths\ntwo-path laws held for 64516 pairs\n"
    );
}

const ANSWERS_MANIFEST: &str = "Package(
  name: \"lsc/path_answers\"
  version: \"0.1.0\"
  capabilities: [log, fs, args]
  deps: [Dep(name: \"path\", path: \"..\")]
)
";

fn corpus() -> PathBuf {
    root().join("tests/l8_path/corpus.txt")
}

/// lsc/path's answers for the corpus, the same natively and on node.
fn answers() -> &'static str {
    static ANSWERS: OnceLock<String> = OnceLock::new();
    ANSWERS.get_or_init(|| {
        let directory = workspace("answers", ANSWERS_MANIFEST, include_str!("l8_path/answers.lsc"));
        same_on_native_and_node(&directory, &[corpus().to_str().unwrap()])
    })
}

/// Holds `ours` to an oracle's answers, line by line and field by field.
/// `<any>` in the oracle's line is a field it gives no answer for.
fn agree(oracle: &str, ours: &str, theirs: &str) {
    let ours: Vec<&str> = ours.lines().collect();
    let theirs: Vec<&str> = theirs.lines().collect();
    assert_eq!(ours.len(), theirs.len(), "{oracle}: the number of answers");
    assert_eq!(ours.len(), 1391, "the corpus has 1,391 inputs");
    let mut differences = Vec::new();
    for (mine, want) in ours.iter().zip(&theirs) {
        let fields: Vec<&str> = mine.split('\t').collect();
        let wanted: Vec<&str> = want.split('\t').collect();
        let same = fields.len() == wanted.len()
            && fields.iter().zip(&wanted).all(|(field, wanted)| *wanted == "<any>" || field == wanted);
        if !same {
            differences.push(format!("  lsc/path: {mine:?}\n  {oracle}: {want:?}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{} answers differ from {oracle}'s:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// Every answer for the corpus is Node's path.posix answer, moved by the
/// differences docs/l8-path.md lists (tests/l8_path/node.mjs).
#[test]
fn path_agrees_with_node_path_posix_on_the_corpus() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let oracle =
        Command::new("node").arg(root().join("tests/l8_path/node.mjs")).arg(corpus()).output().unwrap();
    agree("node", answers(), &succeeded(oracle));
}

/// Every answer for the corpus is Go's, moved by the differences
/// docs/l8-path.md lists (tests/l8_path/oracle.go), as tests/l8_path/go.txt
/// keeps them.
#[test]
fn path_agrees_with_go_on_the_corpus() {
    agree("go", answers(), include_str!("l8_path/go.txt"));
}

/// tests/l8_path/go.txt is what tests/l8_path/oracle.go prints for the
/// corpus, where `go` is on PATH.
#[test]
fn the_go_answers_are_what_go_gives() {
    let Ok(output) = Command::new("go")
        .current_dir(root())
        .args(["run", "tests/l8_path/oracle.go"])
        .stdin(std::fs::File::open(corpus()).unwrap())
        .output()
    else {
        eprintln!("skipping: `go` is not on PATH");
        return;
    };
    assert_eq!(
        succeeded(output),
        include_str!("l8_path/go.txt"),
        "write it with `go run tests/l8_path/oracle.go < tests/l8_path/corpus.txt > tests/l8_path/go.txt`"
    );
}

/// The first error and its help lines for `source`, a script with no
/// manifest, so `import lsc/path` is the package lsc carries.
fn refused(name: &str, source: &str) -> String {
    let directory = scratch(name);
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    let output = invoke(&directory, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success(), "{source}");
    String::from_utf8(output.stderr).unwrap()
}

/// A parameter named `path` beside `import lsc/path`, the likeliest
/// misuse: the error offers the import under another name.
#[test]
fn a_local_named_path_beside_the_import_names_the_alias() {
    let stderr = refused(
        "clash",
        "import lsc/path\n\nfn name(path: str) -> str:\n  path\n\nfn main[log]():\n  print(name(\"a\"))\n  print(path.clean(\"a//b\"))\n",
    );
    assert_eq!(
        stderr,
        "main.lsc:3:9: error: `path` names both a local in `name` and an import of this file: rename the local\n  \
         help: or keep the local and import the module under another name, as in `import lsc/path as paths`, then write `paths.` for `path.` in this file\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n"
    );
    // The fix compiles and runs.
    let directory = scratch("alias");
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/path as paths\n\nfn name(path: str) -> str:\n  paths.base(path)\n\nfn main[log]():\n  print(name(\"a/b.txt\"))\n",
    )
    .unwrap();
    assert_eq!(succeeded(invoke(&directory, &["run", "--dev", "main.lsc"])), "b.txt\n");
}

/// Names from Go, Node, Python and Rust for the same functions.
#[test]
fn a_name_from_another_language_names_the_function() {
    for (wrote, item) in [
        ("dirname", "dir"),
        ("basename", "base"),
        ("extname", "ext"),
        ("normalize", "clean"),
        ("isAbs", "isAbsolute"),
        ("rel", "relative"),
        ("parts", "split"),
        ("isabsolute", "isAbsolute"),
    ] {
        let stderr =
            refused(wrote, &format!("import lsc/path\n\nfn main[log]():\n  print(path.{wrote}(\"a/b\"))\n"));
        assert!(
            stderr.starts_with(&format!(
                "main.lsc:4:13: error: module `lsc/path` has no item `{wrote}`: check the name, or import another module\n  \
                 help: `lsc/path` names it `{item}`: write `path.{item}`\n"
            )),
            "{stderr}"
        );
    }
    let stderr =
        refused("braces", "import lsc/path.{basename}\n\nfn main[log]():\n  print(basename(\"a/b\"))\n");
    assert!(stderr.contains("\n  help: `lsc/path` names it `base`: import `base`\n"), "{stderr}");
    // A path method on a String names the package.
    let stderr = refused("method", "fn main[log]():\n  p = \"a/b.txt\"\n  print(p.extname())\n");
    assert!(
        stderr.contains(
            "\n  help: for a path, `import lsc/path` and write `path.ext(s)`: the extension of its last element, as `.txt`\n"
        ),
        "{stderr}"
    );
}

/// `import lsc/path.{split}` beside `String`'s `split`: the built-in method
/// wins (the maintainers' Q3), and since the imported function takes a String
/// too, the method call is an error that says which it calls.
#[test]
fn split_imported_by_name_says_the_string_method_wins() {
    let stderr = refused(
        "split",
        "import lsc/path.{split}\n\nfn main[log]():\n  print(split(\"/a/b\"))\n  print(\"a,b\".split(\",\"))\n",
    );
    assert_eq!(
        stderr,
        "main.lsc:5:14: error: `.split(...)` is `str`'s built-in method `split`, not your function `split`, which takes this receiver too\n  \
         help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `split(x, ...)`; lsc-89a37e35's `lsc migrate` wrote it so in code written for an earlier lsc\n  \
         help: or, to call `str`'s method `split` here, rename your function (`lsc doc names`, \"Methods and your own functions\")\n\
         the language reference on this error: `lsc doc names`; all topics: `lsc doc`\n"
    );
}
