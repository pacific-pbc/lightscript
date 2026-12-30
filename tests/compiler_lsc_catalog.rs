//! `lsc2 catalog --dump` and `--serve` (the cut-over of lsc2 as `lsc`;
//! compiler/lsc/catalog_dump.lsc and catalog_serve.lsc):
//!
//! 1. the shop example of tests/catalog, run in its directory as
//!    tests/catalog.rs runs it, dumps tests/catalog/shop.json;
//! 2. a doc line loses the spaces other than ASCII ones at its ends;
//! 3. lsc2 gives lsc's error at a missing source, with its guess where
//!    there is one, and says it stands aside at a source it cannot read
//!    for another reason and at an out directory it cannot make;
//! 4. on x86_64 Linux, lsc as lsc builds itself serves the examples of
//!    tests/catalog and each package of tests/catalog/serve/test_serve.lsc, or refuses
//!    it, as lsc's first stage does.
//!
//! Its comparisons with the Rust `lsc catalog` went with the Rust lsc's
//! sources.

// Item 4's helpers run only where its test runs.
#![cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), allow(dead_code))]

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/lsc.rs"]
mod shared_lsc;
#[path = "support/str_spelling.rs"]
mod str_spelling;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;
use str_spelling::str_spelling_of_types;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-catalog")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// What a command printed, and its exit status.
#[derive(Debug, PartialEq)]
struct Printed {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

/// `program` run with `args` in `directory`, with no diagnostics log.
fn printed(program: &Path, directory: &Path, args: &[&str]) -> Printed {
    let output = Command::new(program)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_NODE_GAPS", "off")
        .args(args)
        .checked_output();
    Printed {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

/// Where lsc's and stage 2's texts first differ: the line, and both texts of it.
fn first_difference(want: &str, got: &str) -> String {
    for (i, (w, g)) in want.lines().zip(got.lines()).enumerate() {
        if w != g {
            return format!("line {}:\n  lsc:     {w}\n  stage 2: {g}", i + 1);
        }
    }
    format!("lsc's has {} lines, stage 2's {}", want.lines().count(), got.lines().count())
}

/// How `got` differs from `want`, or nothing where they match.
fn difference(want: &Printed, got: &Printed) -> Option<String> {
    if want.stdout != got.stdout {
        return Some(format!("standard output differs at {}", first_difference(&want.stdout, &got.stdout)));
    }
    if want.stderr != got.stderr {
        return Some(format!("standard error differs at {}", first_difference(&want.stderr, &got.stderr)));
    }
    (want.status != got.status)
        .then(|| format!("lsc exits with {:?}, stage 2 with {:?}", want.status, got.status))
}

/// The shop example of tests/catalog, in its own directory, as
/// tests/catalog.rs runs it: its dump is tests/catalog/shop.json. Its
/// comparison of each example with the Rust lsc's dump went with the Rust
/// lsc.
#[test]
fn lsc_catalog_dump_prints_each_example_as_lsc_does() {
    let shop = printed(lsc(), &root().join("tests/catalog/shop"), &["catalog", "--dump", "main.lsc"]);
    // The string type in either spelling, `String` or `str` (`lsc fix --str`).
    let want = std::fs::read_to_string(root().join("tests/catalog/shop.json")).unwrap();
    assert_eq!(str_spelling_of_types(&shop.stdout), str_spelling_of_types(&want));
}

/// Doc lines that end, or whose sections start, with spaces other than
/// ASCII ones: lsc trims White_Space (Rust's `trim` and `trim_end`), and
/// so does lsc2.
#[test]
fn lsc_catalog_dump_trims_doc_lines_as_lsc_does() {
    let directory = scratch("trims");
    let source = "/// Summary\u{3000}\n///\n/// Details\u{a0}\n/// \u{2003}\n/// More\t\u{a0}\u{205f}\n///\n/// when: now\u{a0}\n/// why: \u{a0}because\u{3000}\nfn noted():\n  pass\n";
    std::fs::write(directory.join("noted.lsc"), source).unwrap();
    let got = printed(lsc(), &directory, &["catalog", "--dump", "noted.lsc"]);
    assert!(got.stdout.contains("\"details\": \"Details\\n\\nMore\""), "lsc: {got:?}");
}

/// A source whose path goes through a file: lsc said "Not a directory",
/// which lsc2's runtime cannot tell from a missing path, so lsc2 stands
/// aside.
#[test]
fn lsc_catalog_stands_aside_at_a_path_through_a_file() {
    let shop = root().join("tests/catalog/shop");
    let args = ["catalog", "--dump", "main.lsc/orders.lsc"];
    let got = printed(lsc(), &shop, &args);
    assert_eq!(
        got,
        Printed {
            status: Some(2),
            stdout: "main.lsc/orders.lsc: stands aside: a directory on its way that is a file\n".to_string(),
            stderr: String::new(),
        }
    );
}

/// A mistyped source (`mian.lsc` beside `main.lsc`) is lsc's error, with
/// the help line that names the closest path, not a stand-aside. Catalog
/// matches the complete missing-path diagnostic, with or without its
/// appended help line, preserving newlines inside the path
/// (catalog_dump.lsc).
#[test]
fn lsc_catalog_errors_at_a_mistyped_source_with_its_guess() {
    let shop = root().join("tests/catalog/shop");
    let got = printed(lsc(), &shop, &["catalog", "--dump", "mian.lsc"]);
    assert_eq!(got.status, Some(1), "lsc: {got:?}");
    assert_eq!(got.stdout, "", "lsc: {got:?}");
    assert!(
        got.stderr.starts_with("error: cannot read mian.lsc: No such file or directory (os error 2)\n"),
        "lsc: {got:?}"
    );
    assert!(got.stderr.contains("help: did you mean `main.lsc`?"), "lsc: {got:?}");
}

/// A missing source whose name holds a newline keeps the original
/// diagnostic, exit status and output stream: with no guess through
/// `--dump` and `--serve`, and with one appended through `--dump`: the match is of the whole message, never its first line.
#[test]
fn lsc_catalog_errors_at_a_missing_source_with_a_newline_in_its_name() {
    let shop = root().join("tests/catalog/shop");
    // No near name: the bare diagnostic.
    let plain = "missing\nentry.lsc";
    let want = format!("error: cannot read {plain}: No such file or directory (os error 2)\n");
    let got = printed(lsc(), &shop, &["catalog", "--dump", plain]);
    assert_eq!(got, Printed { status: Some(1), stdout: String::new(), stderr: want.clone() }, "lsc --dump");
    let out = scratch("newline-serve");
    let (got, module) = served(lsc(), &shop, &out.join("out"), plain);
    assert_eq!(got, Printed { status: Some(1), stdout: String::new(), stderr: want }, "lsc --serve");
    assert_eq!(module, None);
    // A near name (`main.lsc` for `mian\n.lsc`): the same diagnostic, then
    // its help line.
    let near = "mian\n.lsc";
    let got = printed(lsc(), &shop, &["catalog", "--dump", near]);
    assert_eq!(got.status, Some(1), "lsc: {got:?}");
    assert_eq!(got.stdout, "", "lsc: {got:?}");
    assert!(
        got.stderr.starts_with(&format!(
            "error: cannot read {near}: No such file or directory (os error 2)\n  help: "
        )),
        "lsc: {got:?}"
    );
    assert!(got.stderr.contains("did you mean `main.lsc`?"), "lsc: {got:?}");
}

/// A source lsc cannot read for a reason other than its absence: lsc
/// printed the OS's words, which lsc2's runtime does not give, so lsc2
/// stands aside.
#[test]
fn lsc_catalog_stands_aside_at_a_source_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("denied");
    let source = directory.join("denied.lsc");
    std::fs::write(&source, "/// Noted.\nfn noted():\n  pass\n").unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o000)).unwrap();
    let args = ["catalog", "--dump", "denied.lsc"];
    // As root the file is read anyway, and there is nothing to check.
    if std::fs::read(&source).is_ok() {
        return;
    }
    let got = printed(lsc(), &directory, &args);
    assert_eq!(got.status, Some(2), "lsc: {got:?}");
    assert!(got.stdout.starts_with("denied.lsc: stands aside: it cannot be read: "), "lsc: {got:?}");
    assert_eq!(got.stderr, "", "lsc: {got:?}");
}

/// What `catalog --serve <out> --data <data>` printed, run in `directory`,
/// and the module it wrote to `<out>/dispatch.lsc`, if any. `out` is
/// removed before and after, so lsc and stage 2 each write a fresh one.
fn served(program: &Path, directory: &Path, out: &Path, data: &str) -> (Printed, Option<String>) {
    let _ = std::fs::remove_dir_all(out);
    let printed = printed(program, directory, &["catalog", "--serve", out.to_str().unwrap(), "--data", data]);
    let module = std::fs::read_to_string(out.join("dispatch.lsc")).ok();
    let _ = std::fs::remove_dir_all(out);
    (printed, module)
}

/// How `got`'s `catalog --serve` differs from `want`'s, run in `directory`,
/// or nothing; and whether `want` wrote a module.
fn serve_differs(
    want: &Path,
    got: &Path,
    directory: &Path,
    out: &Path,
    data: &str,
) -> (Option<String>, bool) {
    let (want, want_module) = served(want, directory, out, data);
    let (got, got_module) = served(got, directory, out, data);
    let wrote = want_module.is_some();
    let module_difference = match (want_module, got_module) {
        (Some(w), Some(g)) if w != g => Some(format!("dispatch.lsc differs at {}", first_difference(&w, &g))),
        (Some(_), None) => Some("stage 2 wrote no dispatch.lsc".to_string()),
        (None, Some(_)) => Some("stage 2 wrote a dispatch.lsc, and lsc did not".to_string()),
        _ => None,
    };
    (difference(&want, &got).or(module_difference), wrote)
}

/// The served examples of tests/catalog, run from the repository, as
/// tests/catalog/serve/test_serve.lsc serves them: the shop, and the frozen
/// diagnostics app, whose checked-in dispatch.lsc is lsc's output.
const SERVE_EXAMPLES: [&str; 2] = ["tests/catalog/shop", "tests/catalog/diagnostics-api"];

/// An operation whose task's `stack:` and its call each call `proc.start`
/// with no `env:` list, after `SERVE_ECHO_DOC`: `serveReach`
/// (compiler/lsc/catalog_serve.lsc) walks a task's `stack:` before its
/// call (`serveVisitOrder`), as src/naming.rs's `visit_expr` did, so the
/// refusal it reports is the `stack:`'s, at `TASK_STACK_ORDER_LINE`'s first
/// `proc.start`, whose method node is at its `.`.
const TASK_STACK_ORDER: &str = "@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo[proc, task](word: str) -> int:\n  t = task(stack: (if proc.start(\"/bin/echo\", [word]).await is IoError: 4096 else: 8192)) ran(proc.start(\"/bin/echo\", [word]).await is IoError)\n  r <= t\n  r\n\nfn ran(failed: bool) -> int:\n  if failed: 0 else: 1\n";

/// `TASK_STACK_ORDER`'s line with the task, in m/m.lsc.
const TASK_STACK_ORDER_LINE: usize = 5;

/// The root module of a served package: it imports `m`, which holds the
/// operations, as tests/catalog/serve/test_serve.lsc's `package` writes it.
const SERVE_ROOT: &str =
    "import m\n\nscopes:\n  Scope(\"m:run\", class: write)\n\nfn main[log]():\n  print(1)\n";

/// The root module of tests/catalog/serve/test_serve.lsc's `@verbatim` packages: one
/// scope per class.
const SERVE_VERBATIM_ROOT: &str = "import m\n\nscopes:\n  Scope(\"m:read\", class: read)\n  Scope(\"m:sensitive\", class: sensitive)\n  Scope(\"m:write\", class: write)\n\nfn main[log]():\n  print(1)\n";

const SERVE_ECHO_DOC: &str = "/// Echo a word.\n/// when: You test the generator.\n";
const SERVE_TOKEN_DOC: &str = "/// Read the token.\n/// when: You test `@verbatim`.\n";
const SERVE_SECRET: &str = "/// A token, twice.\npub struct Credential:\n  /// Sent as stored.\n  @verbatim\n  raw: str\n  /// Redacted.\n  plain: str\n\n";

/// An operation module that cuts its own pages, as
/// tests/catalog/serve/cut-source.txt (tests/catalog/serve/test_serve.lsc's),
/// in a package linked with lib/catalog_server.
const SERVE_CUT: &str = r#"import catalog_server.{Page, PageRequest}

/// A message.
pub struct Message:
  /// The message's id.
  id: str
  /// The position the operation got.
  got: str

/// The messages after a position.
/// when: You test an operation that cuts its own pages.
@op(scope: "m:run", idempotent: true, pagination: cursor, page_default: 2)
pub fn list(prefix: str, page: PageRequest) -> Page<Message>:
  Page(items: [Message(id: prefix, got: "")], after: null)

/// The bytes of a long position.
/// when: You test a long position.
@op(scope: "m:run", idempotent: true, pagination: cursor, page_default: 1)
pub fn long(unit: str, n: int, page: PageRequest) -> Page<int>:
  Page(items: [n], after: unit)
"#;

/// The manifest of a package that imports lib/json and lib/catalog_server,
/// at absolute paths, as tests/catalog/serve/test_serve.lsc's `manifest` writes it.
fn serve_manifest(name: &str) -> String {
    let lib = root().join("lib");
    let caps = "stdio, log.stderr, random, clock";
    format!(
        "Package(\n  name: \"lsc/{name}\"\n  version: \"0.1.0\"\n  capabilities: [{caps}]\n  deps: [\n    Dep(name: \"json\", path: \"{}\")\n    Dep(name: \"catalog_server\", path: \"{}\", grant: [{caps}])\n  ]\n)\n",
        lib.join("json").display(),
        lib.join("catalog_server").display()
    )
}

/// The packages of tests/catalog/serve/test_serve.lsc, each a root module and the
/// module `m`, and whether it has a manifest that links
/// lib/catalog_server: the ones lsc serves, and one for each refusal.
fn serve_cases() -> Vec<(String, &'static str, String, bool)> {
    let e = SERVE_ECHO_DOC;
    let op = "@op(scope: \"m:run\", idempotent: true)\n";
    let mut cases: Vec<(String, &'static str, String, bool)> = Vec::new();
    let mut add = |name: &str, root: &'static str, source: String, linked: bool| {
        cases.push((name.to_string(), root, source, linked));
    };
    // Served.
    add(
        "proc-ok",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word], env: [])\n  if child is IoError: return 0\n  out <= child.wait()\n  1\n"
        ),
        false,
    );
    add(
        "proc-host",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: host)\npub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word], env: [])\n  if child is IoError: return 0\n  out <= child.wait()\n  1\n"
        ),
        false,
    );
    add(
        "log-stderr",
        SERVE_ROOT,
        format!("{e}{op}pub fn echo[log.stderr](word: str) -> int:\n  word.length()\n"),
        false,
    );
    add(
        "recursive",
        SERVE_ROOT,
        format!(
            "/// A node of a tree.\npub struct Node:\n  /// The node's name.\n  name: str\n  /// The node's children.\n  children: List<Node>\n\n{e}{op}pub fn echo(root: Node) -> Node:\n  root\n"
        ),
        false,
    );
    add("cut", SERVE_ROOT, SERVE_CUT.to_string(), true);
    add(
        "verbatim-served",
        SERVE_VERBATIM_ROOT,
        format!(
            "{SERVE_SECRET}/// A token or none.\npub struct Maybe:\n  /// Sent as stored, or left out.\n  @verbatim\n  raw: str | null\n  /// The secrets.\n  all: List<Credential>\n\n{SERVE_TOKEN_DOC}@op(scope: \"m:sensitive\", effects: sensitive)\npub fn token[fs.read](data: str, word: str) -> Maybe:\n  info <= fs.info(data)\n  if info is IoError: return Maybe(raw: null, all: [])\n  Maybe(raw: word, all: [Credential(raw: word, plain: word)])\n"
        ),
        false,
    );
    // Refused: `proc`.
    add(
        "bare-proc",
        SERVE_ROOT,
        format!(
            "{e}{op}pub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word], env: [])\n  if child is IoError: return 0\n  1\n"
        ),
        false,
    );
    add(
        "relative-proc",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: \"echo\")\npub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"echo\", [word], env: [])\n  if child is IoError: return 0\n  1\n"
        ),
        false,
    );
    add(
        "inherit",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo[proc, env](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word], env: [], inherit: true)\n  if child is IoError: return 0\n  1\n"
        ),
        false,
    );
    add(
        "no-env",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word])\n  if child is IoError: return 0\n  1\n"
        ),
        false,
    );
    add(
        "no-env-helper",
        SERVE_ROOT,
        format!(
            "fn run[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word])\n  if child is IoError: return 0\n  1\n\n{e}@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo[proc](word: str) -> int:\n  r <= run(word)\n  r\n"
        ),
        false,
    );
    add("task-stack-order", SERVE_ROOT, format!("{e}{TASK_STACK_ORDER}"), false);
    add(
        "proc-bad-word",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: nope)\npub fn echo[proc](word: str) -> int:\n  child <= proc.start(\"/bin/echo\", [word], env: [])\n  if child is IoError: return 0\n  1\n"
        ),
        false,
    );
    add(
        "proc-label-without-proc",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, proc: \"/bin/echo\")\npub fn echo(word: str) -> int:\n  word.length()\n"
        ),
        false,
    );
    // Refused: capabilities, types and labels.
    add("env", SERVE_ROOT, format!("{e}{op}pub fn echo[env](word: str) -> int:\n  word.length()\n"), false);
    add(
        "stdio",
        SERVE_ROOT,
        format!("{e}{op}pub fn echo[stdio](word: str) -> int:\n  word.length()\n"),
        false,
    );
    for cap in ["log", "log.stdout"] {
        add(
            &format!("cap-{cap}"),
            SERVE_ROOT,
            format!("{e}{op}pub fn echo[{cap}](word: str) -> int:\n  print(word)\n  1\n"),
            false,
        );
    }
    add(
        "key-in-second-param",
        SERVE_ROOT,
        format!(
            "/// Your key for a safe retry.\npub type IdempotencyKey = str\n\npub struct Purchase:\n  /// Your key for a safe retry.\n  idempotency_key: IdempotencyKey\n  /// The item.\n  sku: str\n\n{e}@op(scope: \"m:run\", idempotent: false)\npub fn place(account: str, order: Purchase) -> int:\n  1\n"
        ),
        false,
    );
    add("union", SERVE_ROOT, format!("{e}{op}pub fn echo(word: str | int) -> int:\n  1\n"), false);
    add(
        "wire-name",
        SERVE_ROOT,
        format!(
            "pub struct Item:\n  /// The item.\n  @wire(\"skuCode\")\n  sku: str\n\n{e}{op}pub fn echo(item: Item) -> int:\n  1\n"
        ),
        false,
    );
    for (name, union, member, param) in [
        ("wire-enum-tag", "@wire(tag: \"state\")\n", "", "Status"),
        ("wire-enum-value", "", "@wire(\"draft\")\n", "Status"),
        ("wire-enum-alias", "@wire(tag: \"state\")\n", "", "Phase"),
    ] {
        add(
            name,
            SERVE_ROOT,
            format!(
                "{member}pub struct Draft {{}}\n\npub struct Final {{}}\n\n/// Where it is.\n{union}pub type Status = Draft | Final\n\n/// Where it is.\npub type Phase = Status\n\n{e}{op}pub fn echo(status: {param}) -> int:\n  1\n"
            ),
            false,
        );
    }
    // A tagged enum in a struct's field and its `T | null` field, both
    // ways: the input schema's nested `T | null` takes null, the output's
    // does not.
    add(
        "wire-enum-doc",
        SERVE_ROOT,
        format!(
            "@wire(\"rough\")\npub struct Draft {{}}\n\npub struct Final {{}}\n\n/// Where it is.\n@wire(tag: \"state\")\npub type Status = Draft | Final\n\n/// What it holds.\npub struct Doc:\n  /// Where it is.\n  status: Status\n  /// Where it was.\n  before: Status | null\n\n{e}{op}pub fn echo(doc: Doc) -> Doc:\n  doc\n"
        ),
        false,
    );
    // The same `Doc` one struct down, where the schemas recurse into it.
    add(
        "wire-enum-nested",
        SERVE_ROOT,
        format!(
            "pub struct Draft {{}}\n\npub struct Final {{}}\n\n/// Where it is.\n@wire(tag: \"state\")\npub type Status = Draft | Final\n\n/// What it holds.\npub struct Doc:\n  /// Where it was.\n  before: Status | null\n  /// How many.\n  count: int | null\n\n/// What it wraps.\npub struct Wrapper:\n  /// The doc.\n  doc: Doc\n  /// The label.\n  label: str\n\n{e}{op}pub fn echo(w: Wrapper, word: str) -> Wrapper:\n  w\n"
        ),
        false,
    );
    add(
        "nullable-items",
        SERVE_ROOT,
        format!("{e}{op}pub fn echo(word: str) -> List<int | null>:\n  [null, 1]\n"),
        false,
    );
    add(
        "nullable-page",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, pagination: cursor)\npub fn echo(word: str) -> List<int | null>:\n  []\n"
        ),
        false,
    );
    add(
        "wire-enum-reject",
        SERVE_ROOT,
        format!(
            "@wire(unknown: reject)\npub struct Draft {{}}\n\npub struct Final {{}}\n\n/// Where it is.\n@wire(tag: \"state\")\npub type Status = Draft | Final\n\n{e}{op}pub fn echo(status: Status) -> int:\n  1\n"
        ),
        false,
    );
    add(
        "wire-enum-same",
        SERVE_ROOT,
        format!(
            "@wire(\"same\")\npub struct Draft {{}}\n\n@wire(\"same\")\npub struct Final {{}}\n\n/// Where it is.\npub type Status = Draft | Final\n\n{e}{op}pub fn echo(status: Status) -> int:\n  1\n"
        ),
        false,
    );
    add("no-op", SERVE_ROOT, "pub fn f() -> int:\n  1\n".to_string(), false);
    add("type-params", SERVE_ROOT, format!("{e}{op}pub fn echo<T>(word: T) -> int:\n  1\n"), false);
    add(
        "fractional-cost",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, cost: 0.5)\npub fn echo(word: str) -> int:\n  word.length()\n"
        ),
        false,
    );
    add(
        "page",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, pagination: page)\npub fn echo(word: str) -> List<int>:\n  []\n"
        ),
        false,
    );
    add(
        "page-default-over-max",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, pagination: cursor, page_max: 5, page_default: 6)\npub fn echo(word: str) -> List<int>:\n  []\n"
        ),
        false,
    );
    add(
        "paged-list-argument",
        SERVE_ROOT,
        format!(
            "{e}@op(scope: \"m:run\", idempotent: true, pagination: cursor)\npub fn echo(words: List<str>) -> List<int>:\n  []\n"
        ),
        false,
    );
    // Refused: `print`, and names that mangle alike.
    add(
        "print-op",
        SERVE_ROOT,
        format!("{e}{op}pub fn echo(word: str) -> int:\n  print(word)\n  1\n"),
        false,
    );
    add(
        "print-callee",
        SERVE_ROOT,
        format!(
            "fn shout(word: str) -> int:\n  print(word)\n  1\n\n{e}{op}pub fn echo(word: str) -> int:\n  shout(word)\n"
        ),
        false,
    );
    add(
        "same-call",
        SERVE_ROOT,
        format!(
            "{e}{op}pub fn fix_pairs(word: str) -> int:\n  1\n\n{e}{op}pub fn fixPairs(word: str) -> int:\n  2\n"
        ),
        false,
    );
    add(
        "same-type",
        SERVE_ROOT,
        format!(
            "pub struct Line_item:\n  sku: str\n\npub struct LineItem:\n  sku: str\n\n{e}{op}pub fn echo(a: Line_item, b: LineItem) -> int:\n  1\n"
        ),
        false,
    );
    // Refused: `Page` and `PageRequest` apart.
    let import = "import catalog_server.{Page, PageRequest}\n\n";
    let list_doc = "/// List words.\n/// when: You test the generator.\n";
    let cursor = "@op(scope: \"m:run\", idempotent: true, pagination: cursor)\n";
    let page = "  Page(items: [word], after: null)\n";
    for (name, label, signature, body) in [
        ("request-without-cursor", op, "word: str, page: PageRequest) -> Page<str>", page),
        ("page-without-cursor", op, "word: str) -> Page<str>", page),
        ("page-without-request", cursor, "word: str) -> Page<str>", page),
        ("request-with-a-list", cursor, "word: str, page: PageRequest) -> List<str>", "  [word]\n"),
        ("two-requests", cursor, "word: str, page: PageRequest, again: PageRequest) -> Page<str>", page),
    ] {
        add(name, SERVE_ROOT, format!("{import}{list_doc}{label}pub fn list({signature}:\n{body}"), true);
    }
    // Refused: `@verbatim`.
    let secret = "Credential(raw: \"a\", plain: \"b\")";
    let t = SERVE_TOKEN_DOC;
    add(
        "verbatim-read",
        SERVE_VERBATIM_ROOT,
        format!(
            "{SERVE_SECRET}{t}@op(scope: \"m:read\", effects: read)\npub fn token() -> Credential:\n  {secret}\n"
        ),
        false,
    );
    add(
        "verbatim-write",
        SERVE_VERBATIM_ROOT,
        format!(
            "{SERVE_SECRET}{t}@op(scope: \"m:write\", effects: write, idempotent: true)\npub fn token() -> Credential:\n  {secret}\n"
        ),
        false,
    );
    add(
        "verbatim-read-list",
        SERVE_VERBATIM_ROOT,
        format!(
            "{SERVE_SECRET}{t}@op(scope: \"m:read\", effects: read)\npub fn token() -> List<Credential>:\n  [{secret}]\n"
        ),
        false,
    );
    add(
        "verbatim-read-nested",
        SERVE_VERBATIM_ROOT,
        format!(
            "{SERVE_SECRET}/// A box.\npub struct Holder:\n  /// The secret, or none.\n  inner: Credential | null\n\n{t}@op(scope: \"m:read\", effects: read)\npub fn token() -> Holder:\n  Holder(inner: {secret})\n"
        ),
        false,
    );
    let thing = "/// A thing.\npub struct Thing:\n  /// Its name.\n  name: str\n\n";
    for (name, effects, scope, detail) in [
        ("verbatim-error-read", "read", "m:read", "Credential"),
        ("verbatim-error-write", "write, idempotent: true", "m:write", "Credential | null"),
        ("verbatim-error-list", "sensitive", "m:sensitive", "List<Credential>"),
    ] {
        add(
            name,
            SERVE_VERBATIM_ROOT,
            format!(
                "{SERVE_SECRET}{thing}/// No token.\n@status(404)\npub error struct NoToken:\n  /// Why.\n  message: str\n  /// What is behind it.\n  detail: {detail}\n\n{t}@op(scope: \"{scope}\", effects: {effects})\npub fn token() -> Thing | NoToken:\n  Thing(name: \"a\")\n"
            ),
            false,
        );
    }
    add(
        "verbatim-int",
        SERVE_VERBATIM_ROOT,
        format!(
            "/// A count.\npub struct Count:\n  /// The count.\n  @verbatim\n  n: int\n\n{t}@op(scope: \"m:sensitive\", effects: sensitive)\npub fn token() -> Count:\n  Count(n: 1)\n"
        ),
        false,
    );
    add(
        "verbatim-error",
        SERVE_VERBATIM_ROOT,
        format!(
            "/// No token.\n@status(404)\npub error struct NoToken:\n  /// Why.\n  @verbatim\n  message: str\n\n{SERVE_SECRET}{t}@op(scope: \"m:sensitive\", effects: sensitive)\npub fn token() -> Credential | NoToken:\n  Credential(raw: \"a\", plain: \"b\")\n"
        ),
        false,
    );
    cases
}

/// Each package of `serve_cases`, and one with an operation in the root
/// module, written under fresh directories named for `prefix`: each
/// package's name and directory.
fn serve_packages(prefix: &str) -> Vec<(String, PathBuf)> {
    let mut cases = serve_cases();
    cases.push(("root-module".to_string(), "", "pub fn f() -> int:\n  1\n".to_string(), false));
    let mut packages = Vec::new();
    for (name, root_source, source, linked) in cases {
        let directory = scratch(&format!("{prefix}-{name}"));
        std::fs::create_dir_all(directory.join("m")).unwrap();
        let root_text = if name == "root-module" {
            format!(
                "import m\n\nscopes:\n  Scope(\"m:run\", class: write)\n\n{SERVE_ECHO_DOC}@op(scope: \"m:run\", idempotent: true)\npub fn echo(word: str) -> int:\n  m.f()\n\nfn main[log]():\n  print(1)\n"
            )
        } else {
            root_source.to_string()
        };
        std::fs::write(directory.join("main.lsc"), root_text).unwrap();
        std::fs::write(directory.join("m/m.lsc"), source).unwrap();
        if linked {
            std::fs::write(directory.join("package.lsc"), serve_manifest(&name.replace('-', "_"))).unwrap();
        }
        packages.push((name, directory));
    }
    packages
}

/// Of two refusals in one task, `catalog --serve` reports the one
/// in its `stack:`, which the source writes first, not the one in its call
/// (`TASK_STACK_ORDER`), and writes no module.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn serve_reports_a_tasks_stack_before_its_call() {
    let (_, directory) = serve_packages("serve-order")
        .into_iter()
        .find(|(name, _)| name == "task-stack-order")
        .expect("serve_cases has task-stack-order");
    let source = std::fs::read_to_string(directory.join("m/m.lsc")).unwrap();
    let line = source.lines().nth(TASK_STACK_ORDER_LINE - 1).unwrap();
    assert!(line.contains("task(stack:"), "line {TASK_STACK_ORDER_LINE} of m/m.lsc is {line:?}");
    let stack_col = line.find("proc.start").unwrap() + 5;
    let call_col = line.rfind("proc.start").unwrap() + 5;
    assert!(stack_col < call_col);
    let (said, module) = served(lsc(), &directory, &directory.join("out"), ".");
    let all = format!("{}{}", said.stdout, said.stderr);
    assert!(module.is_none(), "a module was written: {all}");
    assert!(all.contains("with no `env:` list"), "{all}");
    assert!(
        all.contains(&format!(":{TASK_STACK_ORDER_LINE}:{stack_col}")),
        "not the `stack:`'s refusal: {all}"
    );
    assert!(!all.contains(&format!(":{TASK_STACK_ORDER_LINE}:{call_col}")), "the call's refusal: {all}");
}

/// lsc2 as lsc2 builds itself, the compiler that ships as `lsc`
/// (`lsc_stage_2`), serves each example and each package as lsc's first
/// stage (`lsc`) does: the same output, exit status and module. A
/// difference is lsc compiling its own generator wrong.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn lsc_built_by_lsc_serves_as_lsc_does() {
    let stage_2 = shared_lsc::lsc_stage_2();
    let mut failures = Vec::new();
    let out = scratch("serve-stage-2-examples").join("out");
    for data in SERVE_EXAMPLES {
        if let (Some(d), _) = serve_differs(lsc(), stage_2, &root(), &out, data) {
            failures.push(format!("{data}: {d}"));
        }
    }
    for (name, directory) in serve_packages("serve-stage-2") {
        if let (Some(d), _) = serve_differs(lsc(), stage_2, &directory, &directory.join("out"), ".") {
            failures.push(format!("{name}: {d}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// An open integer range, `int in 0..`, is served up to `int`'s largest
/// value: the dispatch decodes it as a range of 0 to 2^63 - 1.
#[test]
fn serve_takes_an_open_integer_range_up_to_the_largest_int() {
    let directory = scratch("serve-open-range");
    std::fs::create_dir_all(directory.join("m")).unwrap();
    std::fs::write(directory.join("main.lsc"), SERVE_ROOT).unwrap();
    std::fs::write(
        directory.join("m/m.lsc"),
        format!("{SERVE_ECHO_DOC}@op(scope: \"m:run\", idempotent: true)\npub fn echo(n: int in 0..) -> int:\n  n\n"),
    )
    .unwrap();
    let (said, module) = served(lsc(), &directory, &directory.join("out"), ".");
    let module = module.unwrap_or_else(|| panic!("no module was written: {said:?}"));
    assert!(module.contains(", true, 0, 9223372036854775807, "), "{module}");
    assert!(module.contains("an integer from 0 to 9223372036854775807"), "{module}");
}

/// An out directory inside a directory that cannot be written: lsc printed
/// the OS's words for EACCES, and lsc2, whose runtime gives one kind for
/// EPERM and EACCES, stands aside rather than guess which it was.
#[test]
fn lsc_catalog_serve_stands_aside_at_a_permission_error() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("serve-denied");
    let locked = directory.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    let out = locked.join("out");
    let data = root().join("tests/catalog/shop");
    let args = ["catalog", "--serve", out.to_str().unwrap(), "--data", data.to_str().unwrap()];
    // As root the directory is made anyway, and there is nothing to check.
    let as_root = std::fs::create_dir(locked.join("probe")).is_ok();
    let got = printed(lsc(), &directory, &args);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    if as_root {
        return;
    }
    assert_eq!(got.status, Some(2), "lsc: {got:?}");
    let aside = format!("{}: stands aside: cannot create it: ", out.display());
    assert!(got.stdout.starts_with(&aside), "lsc: {got:?}");
    assert_eq!(got.stderr, "", "lsc: {got:?}");
    assert!(!out.exists(), "lsc made {}", out.display());
}

/// The Catalog publishes `///` docs only: an item documented by a held
/// `'''` docstring alone is no Catalog item, so the comment flag day adds
/// none.
#[test]
fn lsc_catalog_dump_leaves_out_items_with_held_docstrings_only() {
    let directory = scratch("held");
    let source = "/// Published.\nfn published():\n  pass\n\n'''Held.'''\nfn held():\n  pass\n";
    std::fs::write(directory.join("held.lsc"), source).unwrap();
    let got = printed(lsc(), &directory, &["catalog", "--dump", "held.lsc"]);
    assert!(got.stdout.contains("\"published\""), "lsc: {got:?}");
    assert!(!got.stdout.contains("\"held\""), "lsc: {got:?}");
    assert!(!got.stdout.contains("Held."), "lsc: {got:?}");
}
