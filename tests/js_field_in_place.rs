//! Owner tokens:
//! on the JS targets a changing method on a list in a struct field changes
//! the list in place when the binding owns it, and a copy taken before the
//! push never sees it.
//!
//! 1. Value semantics: tests/programs/field-push-owned.lsc holds the cases
//!    (`let b = a`, an argument, a list element, a pure call beside a
//!    `mut` argument, a closure named like a pure function, a callee's
//!    copy, `for` over the field, a task, a grouped wait, a put-back).
//!    tests/golden.rs and tests/golden_node.rs run it on native and node;
//!    here the same functions run as a `--target js` library imported by
//!    node, and as a `--target dom` page in headless Chrome.
//! 2. No O(n²): a node program pushes n items onto a `mut` local's field
//!    and through `mut self` methods that call each other, with the
//!    runtime's `$listCopy` wrapped to count the elements it copies. The
//!    count is exact, so no load can fail the test or hide a regression;
//!    `$listOwn`'s copy goes through `$listCopy`, so it counts too.
//!
//! A missing `node` skips this file off CI and fails it on CI; a missing
//! Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("js_field_in_place").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `lsc args` in `dir`, which must succeed.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        text(&out.stdout),
        text(&out.stderr)
    );
    out
}

/// `node script` in `dir`, which must succeed.
fn node(dir: &Path, args: &[&str]) -> Output {
    let out = Command::new("node").current_dir(dir).args(args).stdin(Stdio::null()).output().unwrap();
    assert!(
        out.status.success(),
        "node {} failed:\n{}{}",
        args.join(" "),
        text(&out.stdout),
        text(&out.stderr)
    );
    out
}

/// The cases of tests/programs/field-push-owned.lsc, without its `main`.
fn cases() -> String {
    let path = root().join("tests/programs/field-push-owned.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    let (cases, _) = source.split_once("\nfn main[").expect("field-push-owned.lsc ends with its `main`");
    format!("{cases}\n")
}

/// The cases that do not wait, joined with `|`, as their `main` prints them.
const RESULTS: &str = "fn results() -> str:
  [
    bound().text()
    argument().text()
    element().text()
    pureBeside()
    methodBeside()
    shadowed().text()
    methodCopy().text()
    callee().text()
    walked().text()
    putBack().text()
    pureBetween()
    readOut()
    indexBound()
    nestedIndexBound()
    indexMethodCopy()
    disjointPure()
    leakStruct()
    leakListOfStruct()
    leakTuple()
    returnList()
    returnListUnion()
    walkedIndexWrite()
    walkedReadOnly()
    collectionForPush()
    collectionForSpread()
    structLitFieldCopy()
    structLitFieldBesideMut()
    structLitWholeStruct()
    structLitSpread()
    structLitUnionField()
    forInClosure().text()
    structLitInClosure().text()
  ].join(\"|\")
";

/// What `RESULTS` gives on native (field-push-owned.lsc's `expect:` lines).
const EXPECTED: &str = "1|1|1|1 0|1 0|1|1|2|2|0|3 3|1 4|11 22|3 4|7 8|a 2 99|1 10|1 10|1 10|1 10|1 10|30 99|3 3|2 4|1 2|1 2 1 2|1 1 2 3|1 1|c 1 2|1 1 1|1|1";

/// The same functions in a `--target js` library, imported by node, give
/// what native gives.
#[test]
fn a_js_library_keeps_value_semantics() {
    if !node_available() {
        return;
    }
    let dir = scratch("js");
    let source = format!("{}{}\npub fn exported() -> str:\n  results()\n", cases(), RESULTS);
    std::fs::write(dir.join("cases.lsc"), source).unwrap();
    lsc(&dir, &["build", "--target", "js", "cases.lsc", "-o", "cases.mjs"]);
    std::fs::write(
        dir.join("run.mjs"),
        "import { exported } from \"./cases.mjs\";\nprocess.stdout.write(exported() + \"\\n\");\n",
    )
    .unwrap();
    let out = node(&dir, &["run.mjs"]);
    assert_eq!(text(&out.stdout).trim_end(), EXPECTED);
}

/// The page that runs every case, the waiting ones too, and writes the
/// results under its root.
const PAGE_MAIN: &str = "fn main[dom, task]():
  r <= tasked()
  g <= grouped()
  dom.writeText(f'${results()}|${r}|${g}')
";

const PAGE: &str = r#"<!doctype html>
<html>
<head><meta charset="utf-8"><title>field push</title></head>
<body>
<div id="app">not run</div>
<script type="module" src="cases.dom.mjs" data-lsc-root="app"></script>
</body>
</html>
"#;

/// The same functions in a `--target dom` page, in headless Chrome, give
/// what native gives.
#[test]
fn a_dom_page_keeps_value_semantics() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom target's browser test is skipped");
        return;
    };
    let dir = scratch("dom");
    let source = format!("{}{}\n{}", cases(), RESULTS, PAGE_MAIN);
    std::fs::write(dir.join("cases.dom.lsc"), source).unwrap();
    lsc(&dir, &["build", "--target", "dom", "cases.dom.lsc"]);
    std::fs::write(dir.join("page.html"), PAGE).unwrap();
    let out = chrome::run_page(&chrome, &dir, "page.html");
    let dom = text(&out.stdout);
    let start = dom.find("<div id=\"app\"").unwrap_or_else(|| panic!("no root in the dumped DOM:\n{dom}"));
    let open = start + dom[start..].find('>').unwrap() + 1;
    let close = open + dom[open..].find("</div>").unwrap();
    assert_eq!(&dom[open..close], format!("{EXPECTED}|1|1 0"), "{dom}");
}

/// A pushing and indexed-writing program: a `mut` local's field, and `mut self`
/// methods that call each other, as a recursive-descent parser's do, between
/// pure method calls (including one returning a struct with a disjoint nested
/// list). `@N@` is the count of items.
const PUSHER: &str = "struct Bag:
  label: str
  items: List<int>

struct Entry:
  val: int
  tags: List<str>

struct Parser:
  at: int
  nodes: List<int>
  entries: List<Entry>

  fn add(mut self, v: int):
    now self.nodes.push(v)
    now self.entries.push(Entry(val: v, tags: []))

  fn setNode(mut self, i: int, v: int):
    if i >= 0 and i < self.nodes.length(): now self.nodes[i] = v

  fn entry(self, i: int) -> Entry:
    self.entries.get(i) ?: Entry(val: -1, tags: [])

  fn item(mut self, v: int):
    idx = self.nodes.length()
    now self.add(v)
    now self.nodes.push(v)
    e = self.entry(self.entries.length().sub(1, saturate))
    now self.setNode(idx, e.val)

  fn peek(self) -> int:
    self.at

fn fieldPush(n: int in 0..100000) -> int:
  mut b = Bag(label: \"b\", items: [])
  let i = 0
  while i < n:
    now b.items.push(i)
    if i < b.items.length(): now b.items[i] = i
    now i = i + 1
  b.items.length()

fn methodPush(n: int in 0..100000) -> int:
  mut p = Parser(at: 0, nodes: [], entries: [])
  let i = 0
  while i < n:
    if p.peek() >= 0: now p.item(i)
    now i = i + 1
  p.nodes.length()

fn main[log]():
  log(f'${fieldPush(@N@)} ${methodPush(@N@)}')
";

/// The definition `$listCopy` starts with in the generated module.
const LIST_COPY: &str = "function $listCopy(arr) {";

/// Builds `PUSHER` with `n` items for node, wraps `$listCopy` to count the
/// elements it copies, runs it, and gives that count.
fn copied(dir: &Path, n: usize) -> usize {
    let name = format!("push{n}");
    std::fs::write(dir.join(format!("{name}.lsc")), PUSHER.replace("@N@", &n.to_string())).unwrap();
    lsc(dir, &["build", "--target", "node", "--main", &format!("{name}.lsc"), "-o", &format!("{name}.mjs")]);
    let module = std::fs::read_to_string(dir.join(format!("{name}.mjs"))).unwrap();
    assert_eq!(module.matches(LIST_COPY).count(), 1, "one `$listCopy` in the module");
    let counted = module.replace(
        LIST_COPY,
        &format!(
            "let $copied = 0;\nprocess.on(\"exit\", () => process.stderr.write(`copied ${{$copied}}\\n`));\n{LIST_COPY}\n  $copied += arr.length;"
        ),
    );
    std::fs::write(dir.join(format!("{name}.counted.mjs")), counted).unwrap();
    let out = node(dir, &[&format!("{name}.counted.mjs")]);
    assert_eq!(text(&out.stdout), format!("{n} {}\n", 2 * n));
    let stderr = text(&out.stderr);
    let count = stderr
        .lines()
        .find_map(|l| l.strip_prefix("copied "))
        .unwrap_or_else(|| panic!("no count in:\n{stderr}"));
    count.parse().unwrap()
}

/// A pure callee's own token beside its caller's, minted past 2^53 - 1,
/// where `++` gives the same number again: `localPush` would find `example`'s stamp on `p`'s list and
/// push into it, and `example` would give 2.
const NEAR_THE_LAST_TOKEN: &str = "struct Bag:
  mut items: List<int>

fn localPush(b: Bag) -> int:
  now b.items.push(2)
  b.items.length()

fn example() -> int:
  p = Bag(items: [])
  now p.items.push(1)
  _ = localPush(p)
  p.items.length()

fn fieldPush() -> int:
  mut b = Bag(items: [])
  let i = 0
  while i < 100:
    now b.items.push(i)
    now i = i + 1
  b.items.length()

fn main[log]():
  log(f'${example()} ${example()} ${example()} ${fieldPush()}')
";

/// The runtime's counter of owner tokens, as the module declares it.
const OWN_SEQ: &str = "let $ownSeq = 0;";

/// Tokens past 2^53 - 1 match nothing, so a push copies as before owner
/// tokens and every copy keeps what it held.
#[test]
fn tokens_past_the_last_safe_integer_match_nothing() {
    if !node_available() {
        return;
    }
    let dir = scratch("last-token");
    std::fs::write(dir.join("last.lsc"), NEAR_THE_LAST_TOKEN).unwrap();
    lsc(&dir, &["build", "--target", "node", "--main", "last.lsc", "-o", "last.mjs"]);
    let module = std::fs::read_to_string(dir.join("last.mjs")).unwrap();
    assert_eq!(module.matches(OWN_SEQ).count(), 1, "one `$ownSeq` in the module:\n{module}");
    // Four below 2^53: each `example` takes two tokens, and by its third
    // call a plain `++` would hand caller and callee the same 2^53.
    let seeded = module.replace(OWN_SEQ, "let $ownSeq = 9007199254740988;");
    std::fs::write(dir.join("last.seeded.mjs"), seeded).unwrap();
    let out = node(&dir, &["last.seeded.mjs"]);
    assert_eq!(text(&out.stdout), "1 1 1 100\n");
}

/// Pushing and indexed-writing n items copies O(n) elements, not O(n²): before
/// owner tokens' fix, 1,000 items copied about 2.5 million elements here.
#[test]
fn pushes_onto_a_field_copy_linearly() {
    if !node_available() {
        return;
    }
    let dir = scratch("count");
    for n in [1000, 4000] {
        let count = copied(&dir, n);
        assert!(count <= 2 * n, "{n} pushes copied {count} elements; O(n) allows at most {}", 2 * n);
    }
}

/// `lsc/html`'s tree builder copies O(n) list elements on `--target node`, not
/// O(n²). Without owner tokens flowing across `Builder` and `Document`, 400
/// blocks copied over 230 million elements.
const HTML_PARSE: &str = "import lsc/html

fn bigPage(blocks: int) -> str:
  mut parts: List<str> = [
    \"<!DOCTYPE html><html><head><title>Big</title><script>var a = 1;</script></head><body>\"
  ]
  for i in 0.until(blocks):
    n = i.text()
    now parts.push(
      \"<div class=\\\"post\\\"><h2>Post \" + n
        + \"</h2><p>Text <a href=\\\"/p/\" + n
        + \"\\\">link</a> <b>bold</b></p><script>var x\" + n + \" = 1;</script></div>\\n\"
    )
  now parts.push(\"</body></html>\")
  parts.join(\"\")

fn main[log]():
  doc = html.parse(bigPage(@N@), scripting: true)
  log(doc.nodes.length().text())
";

fn html_parse_copied(dir: &Path, blocks: usize) -> usize {
    let name = format!("html{blocks}");
    std::fs::write(dir.join(format!("{name}.lsc")), HTML_PARSE.replace("@N@", &blocks.to_string())).unwrap();
    lsc(dir, &["build", "--target", "node", "--main", &format!("{name}.lsc"), "-o", &format!("{name}.mjs")]);
    let module = std::fs::read_to_string(dir.join(format!("{name}.mjs"))).unwrap();
    assert_eq!(module.matches(LIST_COPY).count(), 1, "one `$listCopy` in the module");
    let counted = module.replace(
        LIST_COPY,
        &format!(
            "let $copied = 0;\nprocess.on(\"exit\", () => process.stderr.write(`copied ${{$copied}}\\n`));\n{LIST_COPY}\n  $copied += arr.length;"
        ),
    );
    std::fs::write(dir.join(format!("{name}.counted.mjs")), counted).unwrap();
    let out = node(dir, &[&format!("{name}.counted.mjs")]);
    let nodes: usize = text(&out.stdout).trim().parse().unwrap();
    assert!(nodes > blocks * 10, "expected parsed nodes for {blocks} blocks, got {nodes}");
    let stderr = text(&out.stderr);
    let count = stderr
        .lines()
        .find_map(|l| l.strip_prefix("copied "))
        .unwrap_or_else(|| panic!("no count in:\n{stderr}"));
    count.parse().unwrap()
}

#[test]
fn html_parse_copies_linearly() {
    if !node_available() {
        return;
    }
    let dir = scratch("html-parse");
    let small = html_parse_copied(&dir, 100);
    let big = html_parse_copied(&dir, 400);
    assert!(
        big <= small * 6,
        "400-block html.parse copied {big} elements vs {small} for 100 blocks (ratio {:.2}x; linear is ~4x, quadratic is ~16x)",
        big as f64 / small.max(1) as f64
    );
}

/// Counts total elements copied by `$listCopy` when running `source` on node
/// and verifies its stdout equals `expected_stdout`.
fn program_copied(dir: &Path, name: &str, source: &str, expected_stdout: &str) -> usize {
    std::fs::write(dir.join(format!("{name}.lsc")), source).unwrap();
    lsc(dir, &["build", "--target", "node", "--main", &format!("{name}.lsc"), "-o", &format!("{name}.mjs")]);
    let module = std::fs::read_to_string(dir.join(format!("{name}.mjs"))).unwrap();
    assert_eq!(module.matches(LIST_COPY).count(), 1, "one `$listCopy` in the module");
    let counted = module.replace(
        LIST_COPY,
        &format!(
            "let $copied = 0;\nprocess.on(\"exit\", () => process.stderr.write(`copied ${{$copied}}\\n`));\n{LIST_COPY}\n  $copied += arr.length;"
        ),
    );
    std::fs::write(dir.join(format!("{name}.counted.mjs")), counted).unwrap();
    let out = node(dir, &[&format!("{name}.counted.mjs")]);
    assert_eq!(text(&out.stdout), expected_stdout);
    let stderr = text(&out.stderr);
    let count = stderr
        .lines()
        .find_map(|l| l.strip_prefix("copied "))
        .unwrap_or_else(|| panic!("no count in:\n{stderr}"));
    count.parse().unwrap()
}

/// `for x in r.f` and `[for x in r.f: ...]` / `[...r.f]` beside `n` pushes
/// onto `r.big` (both on a `mut` local and inside a `mut self` method) keep
/// `r`'s owner token and copy O(n) elements, not O(n²).
const FOR_FIELD_LINEAR: &str = "struct TwoLists:
  small: List<int>
  big: List<int>

  fn step(mut self, v: int) -> int:
    now self.big.push(v)
    let acc = 0
    for x in self.small:
      now acc = acc.add(x, saturate)
    ys = [for x in self.small: x]
    zs = [...self.small]
    acc.add(ys.length(), saturate).add(zs.length(), saturate)

fn localFor(n: int in 0..100000) -> int:
  mut b = TwoLists(small: [1, 2], big: [])
  let acc = 0
  let i = 0
  while i < n:
    now b.big.push(i)
    for x in b.small:
      now acc = acc.add(x, saturate)
    ys = [for x in b.small: x]
    zs = [...b.small]
    now acc = acc.add(ys.length(), saturate).add(zs.length(), saturate)
    now i = i + 1
  b.big.length()

fn methodFor(n: int in 0..100000) -> int:
  mut b = TwoLists(small: [1, 2], big: [])
  let i = 0
  while i < n:
    _ = now b.step(i)
    now i = i + 1
  b.big.length()

fn main[log]():
  log(f'${localFor(@N@)} ${methodFor(@N@)}')
";

#[test]
fn for_over_field_keeps_owner_token_linear() {
    if !node_available() {
        return;
    }
    let dir = scratch("for-field-linear");
    for n in [1000, 4000] {
        let count = program_copied(
            &dir,
            &format!("for{n}"),
            &FOR_FIELD_LINEAR.replace("@N@", &n.to_string()),
            &format!("{n} {n}\n"),
        );
        assert!(
            count <= 4 * n,
            "{n} iterations with `for x in r.f` copied {count} elements; O(n) allows at most {}",
            4 * n
        );
    }
}

/// Storing `r.f` directly into a struct literal (`Holder(items: r.f)`) beside
/// `n` pushes onto `r.big` / `r.out` (both on a `mut` local and in a `mut
/// self` method matching `lib/html`'s `emitTag` pattern) keeps `r`'s owner
/// token and copies O(n) elements, not O(n²).
const STRUCT_LIT_FIELD_LINEAR: &str = "struct Token:
  attrs: List<int>

struct Emitter:
  attrs: List<int>
  out: List<Token>

  fn emit(mut self, v: int):
    now self.attrs.push(v)
    tok = Token(attrs: self.attrs)
    now self.out.push(tok)
    now self.attrs = []

struct Holder:
  items: List<int>

struct LocalBag:
  small: List<int>
  big: List<Holder>

fn localStructLit(n: int in 0..100000) -> int:
  mut b = LocalBag(small: [1], big: [])
  let i = 0
  while i < n:
    h = Holder(items: b.small)
    now b.big.push(h)
    now i = i + 1
  b.big.length()

fn methodStructLit(n: int in 0..100000) -> int:
  mut e = Emitter(attrs: [], out: [])
  let i = 0
  while i < n:
    now e.emit(i)
    now i = i + 1
  e.out.length()

fn main[log]():
  log(f'${localStructLit(@N@)} ${methodStructLit(@N@)}')
";

#[test]
fn struct_lit_field_store_keeps_owner_token_linear() {
    if !node_available() {
        return;
    }
    let dir = scratch("struct-lit-field-linear");
    for n in [1000, 4000] {
        let count = program_copied(
            &dir,
            &format!("slit{n}"),
            &STRUCT_LIT_FIELD_LINEAR.replace("@N@", &n.to_string()),
            &format!("{n} {n}\n"),
        );
        assert!(
            count <= 4 * n,
            "{n} iterations with struct-lit `r.f` store copied {count} elements; O(n) allows at most {}",
            4 * n
        );
    }
}
