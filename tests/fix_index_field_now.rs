//! `lsc fix`'s `index-field-now` rule (compiler/lsc/parser.lsc,
//! `indexFieldRoot`; fix_syntax.lsc): an assignment to an index or a field
//! written without `now`, as `m[k] = v` or `p.x = 1`, is the parse error
//! "expected a new line, found `=`", whose help says to start it with
//! `now`; `lsc fix` writes the `now` where the line then parses (a tuning
//! replay of main 34e720c0's fix arm: about 80 of 171 rows stopped at that
//! error had this shape; the maintainers' spec).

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
        .join("index-field-now")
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

fn source_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("main.lsc")).unwrap()
}

const PROMISE: &str = "`lsc fix` makes this edit: it writes `now` before";

/// Each shape the rule repairs: the check says to start the assignment
/// with `now` and promises the edit, `lsc fix` writes exactly it under its
/// rule, and the program runs.
#[test]
fn lsc_fix_writes_now_before_an_index_or_a_field() {
    let cases = [
        (
            "map-index",
            "fn main():\n  mut obj = Map<str, int>()\n  col_name = \"a\"\n  obj[col_name] = 3\n  print(obj.get(\"a\") ?: 0)\n",
            "fn main():\n  mut obj = Map<str, int>()\n  col_name = \"a\"\n  now obj[col_name] = 3\n  print(obj.get(\"a\") ?: 0)\n",
            "`now obj[col_name] = ...`",
            "3\n",
        ),
        (
            "index-call-value",
            "fn main():\n  jobs = [1, 2, 3]\n  mut name_to_index = Map<str, int>()\n  name = \"build\"\n  name_to_index[name] = jobs.length()\n  print(name_to_index.get(name) ?: 0)\n",
            "fn main():\n  jobs = [1, 2, 3]\n  mut name_to_index = Map<str, int>()\n  name = \"build\"\n  now name_to_index[name] = jobs.length()\n  print(name_to_index.get(name) ?: 0)\n",
            "`now name_to_index[name] = ...`",
            "3\n",
        ),
        (
            "struct-value",
            "struct Item:\n  code: str\n  price: int\n\nfn main():\n  mut items = Map<str, Item>()\n  code = \"x\"\n  price = 2\n  items[code] = Item(code: code, price: price)\n  print(items.length())\n",
            "struct Item:\n  code: str\n  price: int\n\nfn main():\n  mut items = Map<str, Item>()\n  code = \"x\"\n  price = 2\n  now items[code] = Item(code: code, price: price)\n  print(items.length())\n",
            "`now items[code] = ...`",
            "1\n",
        ),
        (
            "field",
            "struct Flags:\n  mut sort_keys: bool\n\nfn main():\n  mut flags = Flags(sort_keys: false)\n  flags.sort_keys = true\n  print(flags.sort_keys)\n",
            "struct Flags:\n  mut sort_keys: bool\n\nfn main():\n  mut flags = Flags(sort_keys: false)\n  now flags.sort_keys = true\n  print(flags.sort_keys)\n",
            "`now flags.sort_keys = ...`",
            "true\n",
        ),
        (
            "after-a-head",
            "fn main():\n  mut days_in_month = [31, 28, 31]\n  year = 2024\n  if year % 4 == 0: days_in_month[1] = 29\n  print(days_in_month[1])\n",
            "fn main():\n  mut days_in_month = [31, 28, 31]\n  year = 2024\n  if year % 4 == 0: now days_in_month[1] = 29\n  print(days_in_month[1])\n",
            "`now days_in_month[1] = ...`",
            "29\n",
        ),
        (
            "in-a-loop",
            "fn main():\n  mut counts = Map<str, int>()\n  for name in [\"ab\", \"cde\"]:\n    counts[name] = name.length()\n  print(counts.get(\"cde\") ?: 0)\n",
            "fn main():\n  mut counts = Map<str, int>()\n  for name in [\"ab\", \"cde\"]:\n    now counts[name] = name.length()\n  print(counts.get(\"cde\") ?: 0)\n",
            "`now counts[name] = ...`",
            "3\n",
        ),
        (
            "mixed",
            "struct Range:\n  mut start: int\n\nfn main():\n  mut ranges = [Range(start: 4)]\n  if 0 < ranges.length():\n    ranges[0].start = ranges[0].start.min(2)\n  print(ranges[0].start)\n",
            "struct Range:\n  mut start: int\n\nfn main():\n  mut ranges = [Range(start: 4)]\n  if 0 < ranges.length():\n    now ranges[0].start = ranges[0].start.min(2)\n  print(ranges[0].start)\n",
            "`now ranges[0].start = ...`",
            "2\n",
        ),
        (
            "nested",
            "struct Config:\n  mut sections: Map<str, Map<str, str>>\n\nfn main():\n  mut config = Config(sections: Map<str, Map<str, str>>())\n  section_map = Map(\"k\": \"v\")\n  config.sections[\"global\"] = section_map\n  print(config.sections.length())\n",
            "struct Config:\n  mut sections: Map<str, Map<str, str>>\n\nfn main():\n  mut config = Config(sections: Map<str, Map<str, str>>())\n  section_map = Map(\"k\": \"v\")\n  now config.sections[\"global\"] = section_map\n  print(config.sections.length())\n",
            "`now config.sections[\"global\"] = ...`",
            "1\n",
        ),
    ];
    for (name, before, after, written, printed) in cases {
        let dir = workspace(name, before);
        let said = checked(&dir);
        assert!(said.contains("expected a new line, found `=`"), "{name}: {said}");
        assert!(said.contains("an assignment to an index or a field starts with `now`"), "{name}: {said}");
        assert!(said.contains(written), "{name}: {said}");
        assert!(said.contains(PROMISE), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("index-field-now"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), after, "{name}");
        assert_eq!(ran(&dir), printed, "{name}");
    }
}

/// A failed build's own fix (`--errors-only`) makes the edit too: the
/// rule is in `fxBuildRules` (compiler/lsc/fix_on_build.lsc).
#[test]
fn errors_only_fix_writes_the_now() {
    let source = "fn main():\n  mut obj = Map<str, int>()\n  obj[\"a\"] = 3\n  print(obj.get(\"a\") ?: 0)\n";
    let dir = workspace("errors-only", source);
    let fix = lsc(&dir, &["fix", "--errors-only", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main():\n  mut obj = Map<str, int>()\n  now obj[\"a\"] = 3\n  print(obj.get(\"a\") ?: 0)\n"
    );
    assert_eq!(ran(&dir), "3\n");
}

/// A parameter's root gets its `now` and no guessed `mut`: the checker's
/// own error then says what to write.
#[test]
fn lsc_fix_writes_now_and_the_checker_says_what_is_left() {
    let cases = [(
        "parameter",
        "fn bump(counts: Map<str, int>, k: str):\n  counts[k] = 1\n\nfn main():\n  mut m = Map<str, int>()\n  bump(m, \"a\")\n  print(m.length())\n",
        "  now counts[k] = 1\n",
        "`counts` is not a `mut` binding",
    )];
    for (name, before, line, left) in cases {
        let dir = workspace(name, before);
        let said = checked(&dir);
        assert!(said.contains(PROMISE), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fix_said = text(&fix.stderr);
        assert!(fix_said.contains("index-field-now"), "{name}: {fix_said}");
        let fixed = source_of(&dir);
        assert!(fixed.contains(line), "{name}: {fixed}");
        assert!(!fixed.contains("mut counts"), "{name}: {fixed}");
        let after = checked(&dir);
        assert!(after.contains(left), "{name}: {after}\n{fixed}");
        assert!(after.contains("help:"), "{name}: {after}");
    }
}

/// Where the line still fails with the `now`, the check names `now`, says
/// what the line then gives (with its help lines), promises no edit, and
/// `lsc fix` leaves the text, as for a line with a stray token after its value.
#[test]
fn lsc_fix_leaves_a_line_that_does_not_parse_with_now() {
    let cases = [(
        "stray",
        "fn main():\n  mut obj = Map<str, int>()\n  obj[\"a\"] = 1 2\n  print(obj.length())\n",
        "with `now`, this line still fails: expected a new line",
    )];
    for (name, source, still) in cases {
        let dir = workspace(name, source);
        let said = checked(&dir);
        assert!(said.contains("an assignment to an index or a field starts with `now`"), "{name}: {said}");
        assert!(said.contains(still), "{name}: {said}");
        assert!(!said.contains("`lsc fix` makes this edit"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("index-field-now"), "{name}: {}", text(&fix.stderr));
        assert_eq!(source_of(&dir), source, "{name}");
    }
}

/// The shape inside a string or a comment is no assignment: only the real
/// one gets its `now`.
#[test]
fn lsc_fix_leaves_a_target_in_a_string_or_a_comment() {
    let source = "fn main():\n  mut totals = Map<str, int>()\n  // totals[k] = v\n  print(\"totals[k] = v\")\n  totals[\"a\"] = 1\n  print(totals.length())\n";
    let dir = workspace("string", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("index-field-now at 1 place"), "{}", text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main():\n  mut totals = Map<str, int>()\n  // totals[k] = v\n  print(\"totals[k] = v\")\n  now totals[\"a\"] = 1\n  print(totals.length())\n"
    );
    assert_eq!(ran(&dir), "totals[k] = v\n1\n");
}

/// A list destructure, `[a, b] = parts`, is not this rule's: no `now`
/// help, no promise, and `lsc fix` writes no `now` there.
#[test]
fn lsc_fix_leaves_a_list_destructure() {
    let source = "fn main():\n  parts = [1, 2]\n  [a, b] = parts\n  print(a)\n";
    let dir = workspace("destructure", source);
    let said = checked(&dir);
    assert!(!said.contains("an assignment to an index or a field"), "{said}");
    assert!(!said.contains(PROMISE), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("index-field-now"), "{}", text(&fix.stderr));
    assert!(!source_of(&dir).contains("now [a, b]"), "{}", source_of(&dir));
}

/// Two such lines in one function: the first line's error carries the
/// promise (the parser's trial reads the second line's failure as past
/// its line), `lsc fix` writes both in one run, and the program runs.
#[test]
fn lsc_fix_writes_now_on_two_lines_in_one_run() {
    let source =
        "fn main():\n  mut m = Map<str, int>()\n  m[\"a\"] = 1\n  m[\"b\"] = 2\n  print(m.length())\n";
    let dir = workspace("two-lines", source);
    let said = checked(&dir);
    assert!(said.contains("main.lsc:3:"), "{said}");
    assert!(said.contains("`lsc fix` makes this edit: it writes `now` before `m[\"a\"]`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("index-field-now at 2 places"), "{}", text(&fix.stderr));
    assert_eq!(
        source_of(&dir),
        "fn main():\n  mut m = Map<str, int>()\n  now m[\"a\"] = 1\n  now m[\"b\"] = 2\n  print(m.length())\n"
    );
    assert_eq!(ran(&dir), "2\n");
}

/// A collection's item is no statement: `a[0] = 1` as an item of a
/// multi-line list gets no `now` help, and no edit.
#[test]
fn a_list_item_gets_no_now_help() {
    let source = "fn main():\n  a = [0]\n  xs = [\n    a[0] = 1\n  ]\n  print(xs.length())\n";
    let dir = workspace("list-item", source);
    let said = checked(&dir);
    assert!(said.contains("expected `,` or a new line, found `=`"), "{said}");
    assert!(!said.contains("starts with `now`"), "{said}");
    assert!(!said.contains(PROMISE), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("index-field-now"), "{}", text(&fix.stderr));
    assert_eq!(source_of(&dir), source);
}
