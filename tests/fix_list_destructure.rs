//! `lsc fix`'s `list-destructure` rule (compiler/lsc2/parser.lsc,
//! `listDestructureAt`; fix_syntax.lsc): Python's list destructure,
//! `[a, b] = parts`, is the parse error "expected a new line, found `=`",
//! whose help gives LightScript's list pattern, `if [a, b] := parts: ...`;
//! `lsc fix` writes it on the line: a tuple of the reads after a length test
//! above that proves them, else `(a, b) = if [a, b] := parts: (a, b) else:
//! return OutOfRange()` with str-index's signature chain (a tuning fix arm
//! of an earlier replay: 16 rows stopped there, 14 of which this rule fires
//! in).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("list-destructure")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What `lsc check main.lsc` in `dir` says.
fn checked(dir: &Path) -> String {
    let check = lsc(dir, &["check", "main.lsc"]);
    text(&check.stderr) + &text(&check.stdout)
}

/// What the program in `dir`'s main.lsc prints under `lsc run --dev`.
fn ran(dir: &Path) -> String {
    let run = lsc(dir, &["run", "--dev", "main.lsc"]);
    assert!(run.status.success(), "run: {}", text(&run.stderr));
    text(&run.stdout)
}

/// `lsc run --dev main.lsc` in `dir` with a build's own fix on, as
/// tests/fix_on_build.rs runs it: no CI variable, and `LSC_FIX=on`, which a
/// CI host's runner would otherwise turn off; `LSC_FIX_RUN_WRITES=on`, so
/// the run fixes its source in place rather than a copy, for the test to
/// read.
fn run_with_build_fix(dir: &Path) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(["run", "--dev", "main.lsc"]);
    for name in [
        "CI",
        "JENKINS_URL",
        "TF_BUILD",
        "TEAMCITY_VERSION",
        "USER",
        "MAC_CI_SANDBOX",
        "PICK_HOST",
        "LSC_RESERVED_HOST",
        "LSC_STRICT_RUNNER",
        "LSC_FIX_VERIFY",
    ] {
        command.env_remove(name);
    }
    command
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "on")
        .env("LSC_FIX_RUN_WRITES", "on")
        .output()
        .unwrap()
}

fn source_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("main.lsc")).unwrap()
}

const HELP: &str = "a list destructure binds in an `if`, as `if [";

/// Each shape the rule repairs: the check gives the list pattern, `lsc fix`
/// writes exactly the line (a tuple of the reads after a length test that
/// proves them, else the pattern with the signature chain) under its rule,
/// and the program runs.
#[test]
fn lsc_fix_writes_the_pattern_or_the_reads() {
    let cases = [
        (
            "two-names",
            "fn route(line: str) -> str:\n  parts = line.split(\" \")\n  [method, raw_path] = parts\n  method + \":\" + raw_path\n\nfn main():\n  print(route(\"GET /x\"))\n",
            "fn route(line: str) -> str | OutOfRange:\n  parts = line.split(\" \")\n  (method, raw_path) = if [method, raw_path] := parts: (method, raw_path) else: return OutOfRange()\n  method + \":\" + raw_path\n\nfn main() -> null | OutOfRange:\n  print(route(\"GET /x\")!)\n",
            "`(method, raw_path) = if [method, raw_path] := parts: (method, raw_path) else: return OutOfRange()`",
            "GET:/x\n",
        ),
        (
            "in-main-with-a-drop",
            "fn main():\n  parts = \"2024-01-05\".split(\"-\")\n  [year, _, day] = parts\n  print(year + day)\n",
            "fn main() -> null | OutOfRange:\n  parts = \"2024-01-05\".split(\"-\")\n  (year, day) = if [year, _, day] := parts: (year, day) else: return OutOfRange()\n  print(year + day)\n",
            "`(year, day) = if [year, _, day] := parts: (year, day) else: return OutOfRange()`",
            "202405\n",
        ),
        (
            "one-name-in-a-loop",
            "fn main():\n  for line in [\"a\", \"b\"]:\n    fields = line.split(\",\")\n    [only] = fields\n    print(only)\n",
            "fn main() -> null | OutOfRange:\n  for line in [\"a\", \"b\"]:\n    fields = line.split(\",\")\n    only = if [only] := fields: only else: return OutOfRange()\n    print(only)\n",
            "`only = if [only] := fields: only else: return OutOfRange()`",
            "a\nb\n",
        ),
        (
            "call-value",
            "fn main():\n  [dollars, cents] = \"12.50\".split(\".\")\n  print(dollars + cents)\n",
            "fn main() -> null | OutOfRange:\n  (dollars, cents) = if [dollars, cents] := \"12.50\".split(\".\"): (dollars, cents) else: return OutOfRange()\n  print(dollars + cents)\n",
            "`(dollars, cents) = if [dollars, cents] := \"12.50\".split(\".\"): (dollars, cents) else: return OutOfRange()`",
            "1250\n",
        ),
        (
            "length-tested-above",
            "error struct Bad:\n  message: str\n\nfn pair(s: str) -> str | Bad:\n  parts = s.split(\":\")\n  if parts.length() != 2:\n    return Bad(message: \"two parts\")\n  [a, b] = parts\n  a + b\n\nfn main():\n  r = pair(\"x:y\")\n  if r is str: print(r)\n",
            "error struct Bad:\n  message: str\n\nfn pair(s: str) -> str | Bad:\n  parts = s.split(\":\")\n  if parts.length() != 2:\n    return Bad(message: \"two parts\")\n  (a, b) = (parts[0], parts[1])\n  a + b\n\nfn main():\n  r = pair(\"x:y\")\n  if r is str: print(r)\n",
            "read them: `(a, b) = (parts[0], parts[1])`",
            "xy\n",
        ),
        (
            "length-tested-in-a-loop",
            "fn main():\n  for line in [\"GET /a\", \"bad\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2:\n      print(\"400\")\n      continue\n    [method, path] = parts\n    print(method + path)\n",
            "fn main():\n  for line in [\"GET /a\", \"bad\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2:\n      print(\"400\")\n      continue\n    (method, path) = (parts[0], parts[1])\n    print(method + path)\n",
            "read them: `(method, path) = (parts[0], parts[1])`",
            "GET/a\n400\n",
        ),
        (
            "inside-a-length-block",
            "fn main():\n  parts = \"a b\".split(\" \")\n  if parts.length() == 2:\n    [a, b] = parts\n    print(b + a)\n",
            "fn main():\n  parts = \"a b\".split(\" \")\n  if parts.length() == 2:\n    (a, b) = (parts[0], parts[1])\n    print(b + a)\n",
            "read them: `(a, b) = (parts[0], parts[1])`",
            "ba\n",
        ),
    ];
    for (name, before, after, written, printed) in cases {
        let dir = workspace(name, before);
        let said = checked(&dir);
        assert!(said.contains("expected a new line, found `=`"), "{name}: {said}");
        assert!(said.contains(HELP), "{name}: {said}");
        assert!(said.contains(written), "{name}: {said}");
        // The reads, where a length test above proves them, are promised,
        // so a failed build's own fix makes them; the pattern's path, whose
        // chain only the whole file decides, promises nothing.
        if written.starts_with("read them:") {
            assert!(said.contains("`lsc fix` makes this edit: it writes `("), "{name}: the promise: {said}");
        } else {
            assert!(!said.contains("`lsc fix`"), "{name}: no promise: {said}");
        }
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("list-destructure"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), after, "{name}");
        assert_eq!(ran(&dir), printed, "{name}");
    }
}

/// A length test that does not prove the reads (another comparison, another
/// number, the destructure in its `else`, an exit only in a block nested in
/// its own, the list changed after it, by `now` or a `mut` argument) gets the
/// pattern and the chain, not
/// a bare tuple of reads the checker would refuse.
#[test]
fn a_length_test_that_proves_nothing_gets_the_pattern() {
    let cases = [
        (
            "another-test-above",
            "fn main():\n  parts = \"a b\".split(\" \")\n  if parts.length() > 0: print(parts[0])\n  [a, b] = parts\n  print(a + b)\n",
            "fn main() -> null | OutOfRange:\n  parts = \"a b\".split(\" \")\n  if parts.length() > 0: print(parts[0])\n  (a, b) = if [a, b] := parts: (a, b) else: return OutOfRange()\n  print(a + b)\n",
            "",
            "a\nab\n",
        ),
        (
            "another-number",
            "fn main():\n  for line in [\"a b c\"]:\n    parts = line.split(\" \")\n    if parts.length() < 2: continue\n    [a, b, c] = parts\n    print(c + b + a)\n",
            "fn main() -> null | OutOfRange:\n  for line in [\"a b c\"]:\n    parts = line.split(\" \")\n    if parts.length() < 2: continue\n    (a, b, c) = if [a, b, c] := parts: (a, b, c) else: return OutOfRange()\n    print(c + b + a)\n",
            "",
            "cba\n",
        ),
        (
            "in-the-else",
            "fn main():\n  parts = \"a b\".split(\" \")\n  if parts.length() == 2:\n    print(\"two\")\n  else:\n    [a, b] = parts\n    print(a + b)\n",
            "fn main() -> null | OutOfRange:\n  parts = \"a b\".split(\" \")\n  if parts.length() == 2:\n    print(\"two\")\n  else:\n    (a, b) = if [a, b] := parts: (a, b) else: return OutOfRange()\n    print(a + b)\n",
            "",
            "two\n",
        ),
        (
            "exit-only-in-a-nested-block",
            "fn main():\n  verbose = false\n  for line in [\"a b\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2:\n      if verbose:\n        continue\n    [a, b] = parts\n    print(a + b)\n",
            "fn main() -> null | OutOfRange:\n  verbose = false\n  for line in [\"a b\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2:\n      if verbose:\n        continue\n    (a, b) = if [a, b] := parts: (a, b) else: return OutOfRange()\n    print(a + b)\n",
            "",
            "ab\n",
        ),
        (
            "changed-after-the-test",
            "fn main():\n  for line in [\"a b\"]:\n    let parts = line.split(\" \")\n    if parts.length() != 2: continue\n    now parts = \"c d\".split(\" \")\n    [a, b] = parts\n    print(a + b)\n",
            "fn main() -> null | OutOfRange:\n  for line in [\"a b\"]:\n    let parts = line.split(\" \")\n    if parts.length() != 2: continue\n    now parts = \"c d\".split(\" \")\n    (a, b) = if [a, b] := parts: (a, b) else: return OutOfRange()\n    print(a + b)\n",
            "",
            "cd\n",
        ),
        (
            "changed-through-a-mut-argument",
            "fn shrink(mut xs: List<str>):\n  if xs.length() > 0: now xs[0] = \"c\"\n\nfn main():\n  for line in [\"a b\"]:\n    mut parts = line.split(\" \")\n    if parts.length() != 2: continue\n    shrink(mut parts)\n    [a, b] = parts\n    print(a + b)\n",
            "fn shrink(mut xs: List<str>):\n  if xs.length() > 0: now xs[0] = \"c\"\n\nfn main() -> null | OutOfRange:\n  for line in [\"a b\"]:\n    mut parts = line.split(\" \")\n    if parts.length() != 2: continue\n    shrink(mut parts)\n    (a, b) = if [a, b] := parts: (a, b) else: return OutOfRange()\n    print(a + b)\n",
            "",
            "cb\n",
        ),
    ];
    for (name, before, after, _, printed) in cases {
        let dir = workspace(name, before);
        // A test that proves nothing promises nothing.
        let said = checked(&dir);
        assert!(!said.contains("`lsc fix`"), "{name}: no promise: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("list-destructure"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), after, "{name}");
        assert_eq!(ran(&dir), printed, "{name}");
    }
}

/// Two destructures in one file are written in one run, one by each path.
#[test]
fn lsc_fix_writes_two_in_one_run() {
    let before = "fn main():\n  for line in [\"a b\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2: continue\n    [x, y] = parts\n    print(y + x)\n  [p, q] = \"1 2\".split(\" \")\n  print(p + q)\n";
    let dir = workspace("two", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("list-destructure at 2 places"), "{}", text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main() -> null | OutOfRange:\n  for line in [\"a b\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2: continue\n    (x, y) = (parts[0], parts[1])\n    print(y + x)\n  (p, q) = if [p, q] := \"1 2\".split(\" \"): (p, q) else: return OutOfRange()\n  print(p + q)\n"
    );
    assert_eq!(ran(&dir), "ba\n12\n");
}

/// A list written out with one item per name binds as a tuple of those
/// items, with no check and no chain (a tuning row session-durations#1|2).
#[test]
fn lsc_fix_binds_items_written_out_as_a_tuple() {
    let before = "fn main():\n  parts = \"a b c\".split(\" \")\n  if parts.length() == 3:\n    [x, y, z] = [parts[0], parts[1], parts[2]]\n    print(x + y + z)\n";
    let dir = workspace("items", before);
    let said = checked(&dir);
    assert!(said.contains("with the items written out, bind a tuple of them: `(x, y, z) = (...)`"), "{said}");
    assert!(said.contains("`lsc fix` makes this edit: it writes `(x, y, z) = (...)`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("list-destructure"), "{}", text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main():\n  parts = \"a b c\".split(\" \")\n  if parts.length() == 3:\n    (x, y, z) = (parts[0], parts[1], parts[2])\n    print(x + y + z)\n"
    );
    assert_eq!(ran(&dir), "abc\n");
}

/// A failed build's own fix (`--errors-only`) makes the edit too: the
/// rule is in `fxBuildRules` (compiler/lsc2/fix_on_build.lsc).
#[test]
fn errors_only_fix_writes_the_pattern() {
    let source = "fn main():\n  parts = \"k=v\".split(\"=\")\n  [k, v] = parts\n  print(k + v)\n";
    let dir = workspace("errors-only", source);
    let fix = lsc(&dir, &["fix", "--errors-only", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main() -> null | OutOfRange:\n  parts = \"k=v\".split(\"=\")\n  (k, v) = if [k, v] := parts: (k, v) else: return OutOfRange()\n  print(k + v)\n"
    );
    assert_eq!(ran(&dir), "kv\n");
}

/// What the rule leaves, with the source as written, where no length test
/// above proves the reads: a destructure in a closure (whose `return` is the
/// closure's), a file without `main` (whose functions another module may
/// call), a function whose caller tests its errors itself (a `!` there
/// would leave the test dead), and a function with no return type
/// holding a bare `return`, which `-> null | OutOfRange` would make an error.
#[test]
fn lsc_fix_leaves_what_it_cannot_write() {
    let cases = [
        (
            "in-a-closure",
            "fn each(xs: List<str>, body: (str) -> unit):\n  for x in xs:\n    body(x)\n\nfn main():\n  each([\"a b\"]): line =>\n    parts = line.split(\" \")\n    [a, b] = parts\n    print(a + b)\n",
        ),
        ("no-main", "fn pair(line: str) -> str:\n  parts = line.split(\" \")\n  [a, b] = parts\n  a + b\n"),
        (
            "caller-tests-errors",
            "error struct BadLine:\n  line: str\n\nfn pair(line: str) -> str | BadLine:\n  if line == \"\": return BadLine(line: line)\n  parts = line.split(\" \")\n  [a, b] = parts\n  a + b\n\nfn main():\n  r = pair(\"a b\")\n  if r is BadLine: print(\"bad\")\n  else: print(r)\n",
        ),
        (
            "a-bare-return",
            "fn main():\n  parts = \"a b\".split(\" \")\n  if parts.length() == 0: return\n  [a, b] = parts\n  print(a + b)\n",
        ),
    ];
    for (name, source) in cases {
        let dir = workspace(name, source);
        let said = checked(&dir);
        assert!(said.contains("expected a new line, found `=`"), "{name}: {said}");
        assert!(said.contains(HELP), "{name}: {said}");
        assert!(!said.contains("`lsc fix`"), "{name}: no promise: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("list-destructure"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), source, "{name}");
    }
}

/// A failed build's own fix runs the rule where the help promises it (the
/// reads after a length test above): `lsc run` rewrites the line and the
/// program runs (the language lead, after a replay: 3 auto-arm rows
/// stood aside with no promise).
#[test]
fn a_builds_own_fix_writes_the_promised_reads() {
    let source = "fn main():\n  for line in [\"GET /a\", \"bad\"]:\n    parts = line.split(\" \")\n    if parts.length() != 2:\n      continue\n    [method, path] = parts\n    print(method + path)\n";
    let dir = workspace("builds-own-fix", source);
    let run = run_with_build_fix(&dir);
    assert!(run.status.success(), "{}{}", text(&run.stdout), text(&run.stderr));
    assert_eq!(text(&run.stdout), "GET/a\n");
    assert!(source_of(&dir).contains("(method, path) = (parts[0], parts[1])"), "{}", source_of(&dir));
}

/// A failed build's own fix runs the rule on items written out too, which
/// the help promises (`[x, y] = [a, b]` binds `(x, y) = (a, b)`): `lsc run`
/// rewrites the line and the program runs.
#[test]
fn a_builds_own_fix_writes_the_promised_items() {
    let source = "fn main():\n  parts = \"a b c\".split(\" \")\n  if parts.length() == 3:\n    [x, y, z] = [parts[0], parts[1], parts[2]]\n    print(x + y + z)\n";
    let dir = workspace("builds-own-fix-items", source);
    let run = run_with_build_fix(&dir);
    assert!(run.status.success(), "{}{}", text(&run.stdout), text(&run.stderr));
    assert_eq!(text(&run.stdout), "abc\n");
    assert!(source_of(&dir).contains("(x, y, z) = (parts[0], parts[1], parts[2])"), "{}", source_of(&dir));
}
