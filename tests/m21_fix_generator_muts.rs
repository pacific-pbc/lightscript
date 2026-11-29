//! A generator takes no parameter `mut`, `self` included, since it
//! always ran on its own copy of each argument and its writes never
//! reached the caller. `lsc fix` writes what the error says
//! (src/fix/generator_muts.rs): each such parameter loses its `mut`, a body
//! that changes it changes a `mut xs_copy = xs` of its own, and each
//! call's `mut ys` or `now c.items()` loses its mark. The copy's line is a
//! line more, so every other line of every file must stay where it was.
//!
//! The fixed program prints what the program printed before that change, under
//! the lsc of 2572fcc3df, which took it: the callers' values keep what they
//! had.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

/// A project of its own: its `.git` makes it the root `lsc fix` logs in.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m21-fix-generator-muts")
        .join(format!("{}-{name}", std::process::id()));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (file, text) in files {
        let path = dir.join(file);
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

const MAIN: &str = "import gen

struct Count:
  n: int in 0..100

  fn ticks(mut self) -> Seq<int>:
    n = self.n
    if n < 100: now self.n = n + 1
    yield self.n

fn main[log]():
  mut xs = [1]
  mut seen = Set<int>()
  for n in gen.merged(mut xs, mut seen):
    _ <= log.out(n)
  _ <= log.out(f'${xs.length()} ${seen.length()}')
  mut t = gen.Tally(tally: 1)
  for s in gen.counted(mut t):
    _ <= log.out(s)
  _ <= log.out(t.tally)
  for n in gen.doubled(mut xs):
    _ <= log.out(n)
  for n in gen.sizes(mut xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
  mut c = Count(n: 0)
  for n in now c.ticks():
    _ <= log.out(n)
  _ <= log.out(c.n)
";

const GEN: &str = "pub struct Tally:
  tally: int in 0..100

// Both parameters change: each gets a copy, in the order they come.
pub fn merged(mut xs: List<int>, mut seen: Set<int>) -> Seq<int>:
  for x in [3, 1, 3]:
    if not seen.has(x):
      now seen.add(x)
      now xs.push(x)
  yield xs.length()
  yield seen.length()

// A field and a label that take the parameter's name are not uses of it.
pub fn counted(mut tally: Tally) -> Seq<str>:
  now tally.tally = 5
  again = Tally(tally: tally.tally)
  yield f'${tally.tally} ${again.tally}'

// The body names `xs_copy` already.
pub fn doubled(mut xs: List<int>) -> Seq<int>:
  xs_copy = xs.length()
  now xs.push(xs_copy)
  yield xs.length()

// Only read: the parameter loses its `mut` and nothing else.
pub fn sizes(mut xs: List<int>) -> Seq<int>: yield xs.length()
";

const MAIN_FIXED: &str = "import gen

struct Count:
  n: int in 0..100

  fn ticks(self) -> Seq<int>:
    mut self_copy = self
    n = self_copy.n
    if n < 100: now self_copy.n = n + 1
    yield self_copy.n

fn main[log]():
  mut xs = [1]
  mut seen = Set<int>()
  for n in gen.merged(xs, seen):
    _ <= log.out(n)
  _ <= log.out(f'${xs.length()} ${seen.length()}')
  mut t = gen.Tally(tally: 1)
  for s in gen.counted(t):
    _ <= log.out(s)
  _ <= log.out(t.tally)
  for n in gen.doubled(xs):
    _ <= log.out(n)
  for n in gen.sizes(xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
  mut c = Count(n: 0)
  for n in c.ticks():
    _ <= log.out(n)
  _ <= log.out(c.n)
";

const GEN_FIXED: &str = "pub struct Tally:
  tally: int in 0..100

// Both parameters change: each gets a copy, in the order they come.
pub fn merged(xs: List<int>, seen: Set<int>) -> Seq<int>:
  mut xs_copy = xs
  mut seen_copy = seen
  for x in [3, 1, 3]:
    if not seen_copy.has(x):
      now seen_copy.add(x)
      now xs_copy.push(x)
  yield xs_copy.length()
  yield seen_copy.length()

// A field and a label that take the parameter's name are not uses of it.
pub fn counted(tally: Tally) -> Seq<str>:
  mut tally_copy = tally
  now tally_copy.tally = 5
  again = Tally(tally: tally_copy.tally)
  yield f'${tally_copy.tally} ${again.tally}'

// The body names `xs_copy` already.
pub fn doubled(xs: List<int>) -> Seq<int>:
  mut xs_copy2 = xs
  xs_copy = xs_copy2.length()
  now xs_copy2.push(xs_copy)
  yield xs_copy2.length()

// Only read: the parameter loses its `mut` and nothing else.
pub fn sizes(xs: List<int>) -> Seq<int>: yield xs.length()
";

/// What `MAIN` printed under the lsc of 2572fcc3df, before that change.
const PRINTED: &str = "3\n2\n1 0\n5 5\n1\n2\n1\n1\n1\n0\n";

#[test]
fn lsc_fix_copies_what_a_generator_changed_in_every_module() {
    let dir = workspace("modules", &[("main.lsc", MAIN), ("gen/gen.lsc", GEN)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "the generators are refused");
    let err = text(&check.stderr);
    assert!(
        err.contains(
            "error: a generator cannot take a `mut` parameter: its writes to `self` would not reach the caller"
        ),
        "{err}"
    );
    let would = lsc(&dir, &["fix", "--check", "main.lsc"]);
    // `lsc fix --check` exits 3 where it would change a file.
    assert_eq!(would.status.code(), Some(3), "{}", text(&would.stderr));
    assert_eq!(read(&dir, "main.lsc"), MAIN, "--check writes nothing");
    assert_eq!(read(&dir, "gen/gen.lsc"), GEN, "--check writes nothing");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let said = text(&fixed.stderr);
    assert!(said.contains("lsc fix: generator-mut-copy at "), "{said}");
    // Every edit, the copies the program's own pass made and the marks the
    // repairs took out at the calls, names `generator-mut-copy`.
    let main_heads = edit_heads(&said, "main.lsc");
    let gen_heads = edit_heads(&said, "gen/gen.lsc");
    assert_eq!((main_heads.len(), gen_heads.len()), (6, 9), "{said}");
    for head in main_heads.iter().chain(&gen_heads) {
        assert!(
            head.ends_with(":  [generator-mut-copy]") || head.ends_with("`  [generator-mut-copy]"),
            "{said}"
        );
    }
    assert!(
        gen_heads.contains(
            &"gen/gen.lsc:9: `if not seen.has(x):` -> `if not seen_copy.has(x):`  [generator-mut-copy]"
        ),
        "{said}"
    );
    assert!(main_heads.contains(&"main.lsc:15: `for n in gen.merged(mut xs, mut seen):` -> `for n in gen.merged(xs, seen):`  [generator-mut-copy]"), "{said}");
    assert_eq!(read(&dir, "main.lsc"), MAIN_FIXED);
    assert_eq!(read(&dir, "gen/gen.lsc"), GEN_FIXED);
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), PRINTED);
}

/// A body on its signature's line that changes the parameter goes on lines
/// of its own, under the signature, in a lone file.
#[test]
fn a_body_on_its_signature_line_goes_on_lines_of_its_own() {
    let source = "fn drained(mut xs: List<int>) -> Seq<int>: yield (now xs.pop()) ?: 0

fn main[log]():
  mut xs = [1, 2]
  for n in drained(mut xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
";
    let dir = workspace("inline", &[("main.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    // The lone file's copy and the call's mark both name their rule.
    assert_eq!(
        edit_heads(&text(&fixed.stderr), "main.lsc"),
        [
            "main.lsc:1:  [generator-mut-copy]",
            "main.lsc:7: `for n in drained(mut xs):` -> `for n in drained(xs):`  [generator-mut-copy]",
        ],
        "{}",
        text(&fixed.stderr)
    );
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn drained(xs: List<int>) -> Seq<int>:
  mut xs_copy = xs
  yield (now xs_copy.pop()) ?: 0

fn main[log]():
  mut xs = [1, 2]
  for n in drained(xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
"
    );
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    // As under the lsc of 2572fcc3df: the caller's list keeps both items.
    assert_eq!(text(&run.stdout), "2\n2\n");
}

/// A body that passes the parameter on as `mut`, `helper(mut xs)`, changes
/// it: the copy is what it passes.
#[test]
fn a_parameter_passed_on_as_mut_is_copied() {
    let source = "fn helper(mut xs: List<int>):
  now xs.push(9)

fn grown(mut xs: List<int>) -> Seq<int>:
  helper(mut xs)
  yield xs.length()

fn main[log]():
  mut xs = [1]
  for n in grown(mut xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
";
    let dir = workspace("passed-on", &[("main.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn helper(mut xs: List<int>):
  now xs.push(9)

fn grown(xs: List<int>) -> Seq<int>:
  mut xs_copy = xs
  helper(mut xs_copy)
  yield xs_copy.length()

fn main[log]():
  mut xs = [1]
  for n in grown(xs):
    _ <= log.out(n)
  _ <= log.out(xs.length())
"
    );
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "2\n1\n");
}

/// In a CRLF file the copy's line ends in `\r\n` too, so the file keeps
/// one kind of line ending.
#[test]
fn a_crlf_file_keeps_its_line_endings() {
    let source = "fn drained(mut xs: List<int>) -> Seq<int>:\r\n  now xs.push(1)\r\n  yield xs.length()\r\n\r\nfn main[log]():\r\n  mut xs = [1, 2]\r\n  for n in drained(mut xs):\r\n    _ <= log.out(n)\r\n  _ <= log.out(xs.length())\r\n";
    let dir = workspace("crlf", &[("main.lsc", source)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn drained(xs: List<int>) -> Seq<int>:\r\n  mut xs_copy = xs\r\n  now xs_copy.push(1)\r\n  yield xs_copy.length()\r\n\r\nfn main[log]():\r\n  mut xs = [1, 2]\r\n  for n in drained(xs):\r\n    _ <= log.out(n)\r\n  _ <= log.out(xs.length())\r\n"
    );
}

/// tests/errors/generator-map-mut.lsc's entry says `lsc fix` repairs it:
/// an index write, `now m["a"] = 1`, writes the copy, and
/// the caller's map keeps what it had, as before.
#[test]
fn lsc_fix_repairs_the_generator_map_mut_error() {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/errors/generator-map-mut.lsc"),
    )
    .unwrap();
    let dir = workspace("map-mut", &[("main.lsc", &source)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let expected = source
        .replace(
            "fn fill(mut m: Map<str, int>) -> Seq<int>:\n",
            "fn fill(m: Map<str, int>) -> Seq<int>:\n  mut m_copy = m\n",
        )
        .replace("now m[\"a\"] = 1", "now m_copy[\"a\"] = 1")
        .replace("now m[\"b\"] = 2", "now m_copy[\"b\"] = 2")
        .replace("fill(mut m)", "fill(m)");
    assert_ne!(expected, source);
    assert_eq!(read(&dir, "main.lsc"), expected);
    let run = lsc(&dir, &["run", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1\n2\n0\n");
}
