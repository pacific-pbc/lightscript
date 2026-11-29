//! M3's `lsc fix` repairs:
//! 1. a call of an interface requirement that lists `task`, through an
//!    interface value or a generic bound, takes the wait that runs the same
//!    (the `missing-wait` fix, docs/upgrading/next/
//!    a-call-of-a-task-requirement-through-an-interface-takes-a-wait.md),
//!    and so do the calls of each function that then waits (rule S9);
//! 2. in a program built for node or js, such a requirement in an
//!    interface that a library export takes as a JS object gains the
//!    `IoError` member that the library build asks for (the
//!    `host-io-error` fix, docs/upgrading/next/
//!    a-task-requirement-a-js-object-meets-has-an-io-error.md), and an
//!    implementation of one that had no result declares `-> null`; a
//!    program built for another target keeps its declarations.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m3_fix_host_waits").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

const CALLS: &str = "interface Host:
  fn fetch[task](self, path: str) -> str | IoError
  fn save[task](self, key: str) -> null | IoError

struct Local impl Host:
  base: str

  fn fetch[task](self, path: str) -> str | IoError:
    self.base + path

  fn save[task](self, key: str) -> null | IoError:
    null

fn page[task](h: Host, path: str) -> str:
  r = h.fetch(path)
  if r is IoError: return \"failed\"
  \"got \" + r

fn store[task](h: Host) -> str:
  s = h.save(\"k\")
  if s is IoError: return \"failed\"
  \"saved\"

fn bound<T: Host>[task](h: T) -> str:
  r = h.fetch(\"/d\")
  if r is IoError: return \"failed\"
  \"bound \" + r

fn main[log, task]():
  h = Local(base: \"a\") as Host
  _ <= log.out(page(h, \"/b\"))
  _ <= log.out(store(h))
  _ <= log.out(bound(Local(base: \"c\")))
";

#[test]
fn lsc_fix_writes_the_wait_a_task_requirement_call_takes() {
    let dir = workspace("calls", &[("main.lsc", CALLS)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&check.stderr);
    for want in [
        "main.lsc:15:8: error: `Host.fetch` waits for the host; write `x <= h.fetch(...)`",
        "main.lsc:20:8: error: `Host.save` waits for the host; write `x <= h.save(...)`",
        "main.lsc:25:8: error: `Host.fetch` waits for the host; write `x <= h.fetch(...)`",
    ] {
        assert!(err.contains(want), "{want}:\n{err}");
    }
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(text(&fixed.stderr).contains("lsc fix: missing-wait at "), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        CALLS
            .replace("  r = h.fetch(path)", "  r <= h.fetch(path)")
            .replace("  s = h.save(", "  s <= h.save(")
            .replace("  r = h.fetch(\"/d\")", "  r <= h.fetch(\"/d\")")
            .replace("page(h, \"/b\"))", "page(h, \"/b\").await)")
            .replace("store(h))", "store(h).await)")
            .replace("bound(Local(base: \"c\")))", "bound(Local(base: \"c\")).await)")
    );
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let want = "got a/b\nsaved\nbound c/d\n";
    let native = lsc(&dir, &["run", "main.lsc"]);
    assert!(native.status.success(), "native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "native");
    if node_available() {
        let node = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
        assert!(node.status.success(), "node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "node");
    }
}

/// A node library whose requirements' callers already take what the
/// widened results give.
const LIBRARY: &str = "// targets: node
interface Host:
  fn fetch[task](self, path: str) -> str
  fn names[task](self) -> List<str>
  fn save[task](self, key: str) -> null

fn shown(r: str | IoError) -> str:
  if r is IoError: return \"failed: \" + r.message
  \"got \" + r

fn counted(r: List<str> | IoError) -> int:
  if r is IoError: return -1
  r.length()

fn saved(r: null | IoError) -> str:
  if r is IoError: return \"failed: \" + r.message
  \"saved\"

pub fn page[task](host: Host, path: str) -> str:
  r <= host.fetch(path)
  shown(r)

pub fn count[task](host: Host) -> int:
  n <= host.names()
  counted(n)

pub fn keep[task](host: Host, key: str) -> str:
  r <= host.save(key)
  saved(r)
";

#[test]
fn lsc_fix_gives_a_node_librarys_task_requirement_its_io_error() {
    let dir = workspace("library", &[("library.lsc", LIBRARY)]);
    let refused = lsc(&dir, &["build", "--target", "node", "library.lsc", "-o", "before.mjs"]);
    assert!(
        text(&refused.stderr).contains(
            "library.lsc:3:3: error: `Host.fetch` can wait for a JS method, and a host's promise can fail: its result must have an `IoError` member"
        ),
        "{}",
        text(&refused.stderr)
    );
    let fixed = lsc(&dir, &["fix", "library.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(text(&fixed.stderr).contains("lsc fix: host-io-error at 3 places"), "{}", text(&fixed.stderr));
    // Each widened requirement names its rule.
    assert_eq!(
        edit_heads(&text(&fixed.stderr), "library.lsc"),
        [
            "library.lsc:3: `fn fetch[task](self, path: str) -> str` -> `fn fetch[task](self, path: str) -> str | IoError`  [host-io-error]",
            "library.lsc:4: `fn names[task](self) -> List<str>` -> `fn names[task](self) -> List<str> | IoError`  [host-io-error]",
            "library.lsc:5: `fn save[task](self, key: str) -> null` -> `fn save[task](self, key: str) -> null | IoError`  [host-io-error]",
        ]
    );
    assert_eq!(
        read(&dir, "library.lsc"),
        LIBRARY
            .replace("path: str) -> str\n", "path: str) -> str | IoError\n")
            .replace("-> List<str>\n", "-> List<str> | IoError\n")
            .replace("key: str) -> null\n", "key: str) -> null | IoError\n")
    );
    let again = lsc(&dir, &["fix", "--check", "library.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let built = lsc(&dir, &["build", "--target", "node", "library.lsc", "-o", "library.mjs"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let dts = read(&dir, "library.d.mts");
    assert!(dts.contains("fetch(path: string): string | Promise<string>"), "{dts}");

    // With no `// targets:` line the program is native's, which takes
    // the declarations as they are: `lsc fix` keeps them.
    let native = LIBRARY.replacen("// targets: node\n", "", 1);
    let dir = workspace("native", &[("library.lsc", &native)]);
    let kept = lsc(&dir, &["fix", "library.lsc"]);
    assert!(kept.status.success(), "{}", text(&kept.stderr));
    assert_eq!(read(&dir, "library.lsc"), native);
}

/// A source named for node is built for node too. An implementation of a
/// requirement that had no result declares `-> null`, which one of `null
/// | IoError` must; the statement that waited for the call now drops its
/// `IoError`, which is the program's to handle.
const STORE: &str = "interface Store:
  fn save[task](self, key: str)

struct Memory impl Store:
  n: int in 0..10

  fn save[task](self, key: str):
    null

pub fn keep[task](s: Store, key: str) -> str:
  <= s.save(key)
  \"kept\"

pub fn memory() -> Store:
  Memory(n: 1) as Store
";

#[test]
fn an_implementation_of_a_requirement_with_no_result_declares_null() {
    let dir = workspace("store", &[("store.node.lsc", STORE)]);
    let fixed = lsc(&dir, &["fix", "store.node.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("store.node.lsc:11:3: error: the error of `await s.save(...)` is dropped"), "{err}");
    assert!(err.contains("lsc fix: host-io-error at 2 places"), "{err}");
    // The widened requirement and the implementation's `-> null` both name their rule.
    assert_eq!(
        edit_heads(&err, "store.node.lsc"),
        [
            "store.node.lsc:2: `fn save[task](self, key: str)` -> `fn save[task](self, key: str) -> null | IoError`  [host-io-error]",
            "store.node.lsc:7: `fn save[task](self, key: str):` -> `fn save[task](self, key: str) -> null:`  [host-io-error]",
        ]
    );
    assert_eq!(
        read(&dir, "store.node.lsc"),
        STORE
            .replace(
                "  fn save[task](self, key: str)\n",
                "  fn save[task](self, key: str) -> null | IoError\n"
            )
            .replace("  fn save[task](self, key: str):\n", "  fn save[task](self, key: str) -> null:\n")
    );
}

/// `// targets:` lines that name node or js among others make the program
/// built for it; ones that name neither leave it native's. The result
/// keeps its spelling, over lines and with `->` first on its line, and
/// takes `| IoError` after it.
#[test]
fn targets_lines_choose_and_the_written_result_keeps_its_spelling() {
    let library = "TARGETS
interface Host:
  fn fetch[task](
    self,
    path: str,
  )
    -> List<str> // the pages

fn counted(r: List<str> | IoError) -> int:
  if r is IoError: return -1
  r.length()

pub fn count[task](host: Host, path: str) -> int:
  r <= host.fetch(path)
  counted(r)
";
    let widened =
        |text: &str| text.replace("    -> List<str> // the pages", "    -> List<str> | IoError // the pages");
    for (line, widens) in
        [("// targets: native, node", true), ("// targets: js", true), ("// targets: native", false)]
    {
        let source = library.replace("TARGETS", line);
        let dir = workspace("targets", &[("library.lsc", &source)]);
        let fixed = lsc(&dir, &["fix", "library.lsc"]);
        assert!(fixed.status.success(), "{line}:\n{}", text(&fixed.stderr));
        let want = if widens { widened(&source) } else { source.clone() };
        assert_eq!(read(&dir, "library.lsc"), want, "{line}");
    }
}

/// A result's type-argument list that runs over lines, and a range type's `<`, widen as a one-line result
/// does: only a line start outside the result's brackets ends it, and the `<` of `0..<10` opens no bracket.
#[test]
fn a_result_over_lines_or_with_a_range_type_widens() {
    let library = "// targets: node
interface Host:
  fn pages[task](self) -> List<
    str,
  >
  fn count[task](self) -> int in 0..<10

fn counted(r: List<str> | IoError) -> int:
  if r is IoError: return -1
  r.length()

pub fn count[task](host: Host) -> int:
  r <= host.pages()
  counted(r)

fn tallied(r: int | IoError) -> int:
  if r is IoError: return -1
  r

pub fn tally[task](host: Host) -> int:
  r <= host.count()
  tallied(r)
";
    let dir = workspace("result_over_lines", &[("library.lsc", library)]);
    let fixed = lsc(&dir, &["fix", "library.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let lines = "  fn pages[task](self) -> List<\n    str,\n  >\n";
    let want = library
        .replace(lines, "  fn pages[task](self) -> List<\n    str,\n  > | IoError\n")
        .replace("-> int in 0..<10\n", "-> int in 0..<10 | IoError\n");
    assert_eq!(read(&dir, "library.lsc"), want);
}
