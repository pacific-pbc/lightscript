//! The `lsc fix` rules asked for from the `lsc fix` tuning arm
//! on lsc-d90e1eee (compiler/lsc2/fix_syntax.lsc), each on the shape the
//! arm's samples showed: a `{name}` in an f-string becomes `${name}`
//! (`f-string-placeholders`); `List<T>()` becomes `[]` with its type
//! (`empty-list-literal`); `lo < x < hi` becomes `lo < x and x < hi`
//! (`chained-comparisons`); Python's `f"...${x}"` becomes `f'...${x}'`
//! (`literal-prefixes`); and `x = Records<State>(...)` becomes
//! `x: Records<State> = Records(...)` (`typed-construction`). Each fixed
//! program then builds and runs; each shape a rule stands aside from keeps
//! its error and its text.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc-tune-fix-rules")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// `lsc fix` on `before` succeeds, names `rule`, writes `after`, and the
/// program then prints `printed`.
fn fixes(name: &str, rule: &str, before: &str, after: &str, printed: &str) {
    fixes_in(workspace(name, before), name, rule, after, printed);
}

/// `fixes`, in the workspace `dir` that holds the program already.
fn fixes_in(dir: PathBuf, name: &str, rule: &str, after: &str, printed: &str) {
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{name}: {said}");
    assert!(said.contains(rule), "{name}: the rule is not named: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
    let exe = dir.join("main");
    let build = lsc(&dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "{name}: build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(text(&out.stdout), printed, "{name}: run: {}", text(&out.stderr));
}

/// `lsc fix` on `source` fails and leaves it as it was.
fn leaves(name: &str, source: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
}

/// A workspace that is a project of its own, with no lightscript.migrated:
/// a `.git` folder stops lsc's search for a record there, so the
/// repository's own record, above this test's temporary folder, is not
/// read (fix.lsc, `fxPlaceholdersAllowed`).
fn own_project(name: &str, source: &str) -> PathBuf {
    let dir = workspace(name, source);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

/// A brace placeholder's error names `lsc fix` where `f-string-placeholders`
/// writes `${name}`: in a project with no record, or one that lists
/// `f-string-braces`. Where the record predates that break, `lsc fix` keeps
/// the brace, so neither the help line nor the line above the errors names
/// it, and a failed build's fix does not run (lexer.lsc,
/// `bracePlaceholderHelped`, `braceFixDropped`).
/// This repository's own record predates it, so tests/help's programs,
/// checked where they are, show no such line.
#[test]
fn a_brace_placeholders_lsc_fix_line_follows_the_projects_record() {
    let source = "fn main[log]():\n  line = 3\n  _ <= log.out(f'line {line}: bad')\n";
    let fix_line = "help: `lsc fix <file>` writes `${line}`, a name the file writes elsewhere";
    let dir = own_project("brace-line-no-record", source);
    for words in [&["check", "main.lsc"][..], &["build", "main.lsc", "-o", "main"][..]] {
        let said = text(&lsc(&dir, words).stderr);
        assert!(said.contains(fix_line), "{words:?}, no record: {said}");
        assert!(
            said.lines().next().unwrap_or("").ends_with("repairs this error"),
            "{words:?}, no record: {said}"
        );
    }
    let dir = own_project("brace-line-old-record", source);
    std::fs::write(
        dir.join("lightscript.migrated"),
        "lsc = \"lsc-2eb844b2\"\ndone = [\n  \"literal-prefixes\",\n]\n",
    )
    .unwrap();
    for words in
        [&["check", "main.lsc"][..], &["build", "main.lsc", "-o", "main"][..], &["run", "main.lsc"][..]]
    {
        let said = text(&lsc(&dir, words).stderr);
        assert!(said.contains("prints the braces"), "{words:?}, old record: {said}");
        assert!(!said.contains("lsc fix"), "{words:?}, old record: {said}");
    }
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

#[test]
fn a_python_placeholder_in_an_f_string_puts_in_its_value() {
    fixes_in(
        own_project("placeholder", "fn main[log]():\n  line = 3\n  _ <= log.out(f'line {line}: bad')\n"),
        "placeholder",
        "f-string-placeholders",
        "fn main[log]():\n  line = 3\n  _ <= log.out(f'line ${line}: bad')\n",
        "line 3: bad\n",
    );
    // A project whose lightscript.migrated predates `f-string-braces` keeps
    // the brace, which printed as text there, and its error; one whose
    // record lists it gets the rewrite.
    let source = "fn main[log]():\n  line = 3\n  _ <= log.out(f'line {line}: bad')\n";
    let dir = own_project("placeholder-old-record", source);
    std::fs::write(
        dir.join("lightscript.migrated"),
        "lsc = \"lsc-2eb844b2\"\ndone = [\n  \"literal-prefixes\",\n]\n",
    )
    .unwrap();
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{said}");
    assert!(said.contains("lsc migrate"), "the held brace does not name lsc migrate: {said}");
    assert!(!said.contains("writes `${"), "the held brace's error says lsc fix writes it: {said}");
    let dir = own_project("placeholder-new-record", source);
    std::fs::write(
        dir.join("lightscript.migrated"),
        "lsc = \"lsc-2eb844b2\"\ndone = [\n  \"f-string-braces\",\n]\n",
    )
    .unwrap();
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  line = 3\n  _ <= log.out(f'line ${line}: bad')\n"
    );
    // `{key}` names nothing the file writes: it may be text, so it stays.
    let source = "fn main[log]():\n  _ <= log.out(f'set {key} first')\n";
    let dir = own_project("placeholder-unknown", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

#[test]
fn an_empty_list_made_as_java_makes_one_is_the_literal_with_its_type() {
    fixes(
        "empty-list",
        "empty-list-literal",
        "struct Box:\n  items: List<int>\n\nfn main[log]():\n  mut xs = List<int>()\n  now xs.push(2)\n  mut pairs = Vec<(str, int)>()\n  now pairs.push((\"a\", 1))\n  b = Box(items: List<int>())\n  _ <= log.out(xs.length() + pairs.length() + b.items.length())\n",
        "struct Box:\n  items: List<int>\n\nfn main[log]():\n  mut xs: List<int> = []\n  now xs.push(2)\n  mut pairs: List<(str, int)> = []\n  now pairs.push((\"a\", 1))\n  b = Box(items: [])\n  _ <= log.out(xs.length() + pairs.length() + b.items.length())\n",
        "2\n",
    );
    // A module's type as the element, alone and nested in another type, as
    // `List<time.Timestamp>()` and `List<Map<str, time.Timestamp>>()`.
    fixes(
        "empty-list-module-type",
        "empty-list-literal",
        "import lsc/time\n\nfn main[log]():\n  stamps = List<time.Timestamp>()\n  by_day = List<Map<str, time.Timestamp>>()\n  _ <= log.out(stamps.length() + by_day.length())\n",
        "import lsc/time\n\nfn main[log]():\n  stamps: List<time.Timestamp> = []\n  by_day: List<Map<str, time.Timestamp>> = []\n  _ <= log.out(stamps.length() + by_day.length())\n",
        "0\n",
    );
}

/// A generic struct's literal with its type arguments written, as other
/// languages write them, `r = Records<State>(dir: "x")`, becomes the
/// binding with its type (`typed-construction`; Nov 24:
/// a store library's gap 6), with `let` or `mut` too, and nested type
/// arguments kept whole. A function's call keeps its error: the fix
/// can't see its result type. So does a literal that is no plain
/// binding's whole value, as `.dir` after it, or an argument.
#[test]
fn a_generic_struct_literal_with_type_arguments_takes_its_binding_type() {
    let head =
        "struct Records<T>:\n  dir: str\n  items: List<T> = []\n\nstruct State:\n  n: int in 0..10\n\n";
    fixes(
        "typed-construction",
        "typed-construction",
        &format!(
            "{head}fn main[log]():\n  r = Records<State>(dir: \"a\")\n  let s = Records<State>(dir: \"x\")\n  now s = Records(dir: \"b\")\n  mut t = Records<Map<str, int>>(dir: \"x\")\n  now t.dir = \"c\"\n  _ <= log.out(r.dir + s.dir + t.dir)\n"
        ),
        &format!(
            "{head}fn main[log]():\n  r: Records<State> = Records(dir: \"a\")\n  let s: Records<State> = Records(dir: \"x\")\n  now s = Records(dir: \"b\")\n  mut t: Records<Map<str, int>> = Records(dir: \"x\")\n  now t.dir = \"c\"\n  _ <= log.out(r.dir + s.dir + t.dir)\n"
        ),
        "abc\n",
    );
    leaves(
        "typed-call",
        &format!(
            "{head}fn openRecords<T>(d: str) -> Records<T>:\n  Records(dir: d)\n\nfn main[log]():\n  r = openRecords<State>(\"x\")\n  _ <= log.out(r.dir)\n"
        ),
    );
    // The literal is not the binding's whole value: `n` is a `str`, so
    // `n: Records<State>` would be wrong.
    leaves(
        "typed-field",
        &format!("{head}fn main[log]():\n  n = Records<State>(dir: \"x\").dir\n  _ <= log.out(n)\n"),
    );
    leaves(
        "typed-argument",
        &format!(
            "{head}fn dir(r: Records<State>) -> str:\n  r.dir\n\nfn main[log]():\n  _ <= log.out(dir(Records<State>(dir: \"x\")))\n"
        ),
    );
    // Money is made by multiplying, never by a call, so `x: Money<USD> =
    // Money(500)` would not check: the error stays, with one currency or two.
    leaves("typed-money", "fn main[log]():\n  x = Money<USD>(500)\n  _ <= log.out(x)\n");
    leaves("typed-money-two", "fn main[log]():\n  x = Money<USD, EUR>(500)\n  _ <= log.out(x)\n");
}

#[test]
fn a_chain_of_comparisons_is_two_joined_by_and() {
    fixes(
        "chained",
        "chained-comparisons",
        "fn inside(x: int, lo: int, hi: int) -> bool:\n  lo < x <= hi\n\nfn main[log]():\n  _ <= log.out(inside(2, 1, 3))\n",
        "fn inside(x: int, lo: int, hi: int) -> bool:\n  lo < x and x <= hi\n\nfn main[log]():\n  _ <= log.out(inside(2, 1, 3))\n",
        "true\n",
    );
    // `not` before the chain: `and` would negate only the first
    // comparison, so the error stays.
    leaves(
        "chained-not",
        "fn outside(i: int, n: int) -> bool:\n  if not 0 <= i < n: return true\n  false\n\nfn main[log]():\n  _ <= log.out(outside(5, 3))\n",
    );
    // A call in the middle would run twice: the error stays.
    leaves("chained-call", "fn f(x: int) -> int: x\n\nfn main[log]():\n  _ <= log.out(1 < f(2) < 3)\n");
}

#[test]
fn a_python_f_string_with_double_quotes_is_an_f_string() {
    fixes(
        "f-double",
        "literal-prefixes",
        "fn main[log]():\n  code = 2\n  _ <= log.out(f\"exited with ${code}\")\n",
        "fn main[log]():\n  code = 2\n  _ <= log.out(f'exited with ${code}')\n",
        "exited with 2\n",
    );
}

/// A file with one error `lsc fix` rewrites (Python's `f"...${x}"` on line
/// 3) and one it cannot (a JavaScript block closure on line 4): the edit
/// is written all the same, `lsc fix` names its rule, prints the error
/// left at its line, and exits 1 (Nov 24: the fix writes
/// the syntax edits it made even when an error it can't fix is left).
#[test]
fn the_edits_before_an_error_the_fix_cannot_rewrite_are_written() {
    let before = "fn main[log]():\n  code = 2\n  _ <= log.out(f\"exited ${code}\")\n  f = (x) => { x }\n";
    let dir = workspace("partial", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  code = 2\n  _ <= log.out(f'exited ${code}')\n  f = (x) => { x }\n",
        "{said}"
    );
    assert!(said.contains("literal-prefixes"), "the edit is not listed: {said}");
    assert!(said.contains("main.lsc:4:"), "the error left is not printed at its line: {said}");
    // `--check` writes nothing, and names the file it would fix.
    let dir = workspace("partial-check", before);
    let check = lsc(&dir, &["fix", "--check", "main.lsc"]);
    let said = text(&check.stdout) + &text(&check.stderr);
    assert_ne!(check.status.code(), Some(0), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), before, "{said}");
}

/// A one-character `'a'` beside Python's `f"...${x}"`: the `f"..."` is
/// written `f'...'`, and the `'a'`, compared with an `int`, is written
/// `char'a'` (a tuning sample: `c >= 'a'`; `char-literals`).
#[test]
fn a_one_character_quote_is_written_with_the_other_literals() {
    let before = "fn main[log]():\n  n = 2\n  _ <= log.out(f\"n is ${n}\")\n  _ <= log.out(n >= 'a')\n";
    let dir = workspace("one-char", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  n = 2\n  _ <= log.out(f'n is ${n}')\n  _ <= log.out(n >= char'a')\n",
        "{said}"
    );
}

/// A partial write keeps an earlier note: a plain `'...${x}'` written as an
/// f-string, which now interpolates, is noted at its line though another
/// error is left in the file.
#[test]
fn a_partial_write_notes_a_quote_that_now_interpolates() {
    let before = "fn main[log]():\n  name = \"Ana\"\n  _ <= log.out('Hi ${name}')\n  f = (x) => { x }\n";
    let dir = workspace("partial-note", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert!(std::fs::read_to_string(dir.join("main.lsc")).unwrap().contains("f'Hi ${name}'"), "{said}");
    assert!(said.contains("main.lsc:3: note:"), "no note at the rewritten line: {said}");
}

/// A partial write where main's `capability-imports` rule also fired: the
/// `import stdio` line, which never links, goes before the JavaScript
/// closure that `lsc fix` cannot rewrite, and the summary counts it once.
#[test]
fn a_partial_write_keeps_a_dropped_capability_import() {
    let before = "import stdio\n\nfn main[log]():\n  _ <= log.out(\"hi\")\n  f = (x) => { x }\n";
    let dir = workspace("partial-capability", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "\nfn main[log]():\n  _ <= log.out(\"hi\")\n  f = (x) => { x }\n",
        "{said}"
    );
    assert!(said.contains("capability-imports at 1 place"), "the edit is not counted once: {said}");
    assert!(said.contains("main.lsc:4:"), "the error left is not printed at its line: {said}");
}

/// A partial write where main's `closure-tuple-parts` rule fired: `p =>
/// p.0` takes its part in its parameter before the JavaScript closure that
/// `lsc fix` cannot rewrite.
#[test]
fn a_partial_write_keeps_a_closures_tuple_parts() {
    let before = "fn main[log]():\n  ps = [(\"b\", 2)]\n  names = ps.map(p => p.0)\n  f = (x) => { x }\n";
    let dir = workspace("partial-tuple-parts", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  names = ps.map(((first, _)) => first)\n  f = (x) => { x }\n",
        "{said}"
    );
    assert!(said.contains("closure-tuple-parts at 1 place"), "the edit is not counted once: {said}");
    assert!(said.contains("main.lsc:4:"), "the error left is not printed at its line: {said}");
}

/// A program whose `--dep` folder is a project of its own, with a
/// lightscript.migrated from before `f-string-braces`: the dependency's `{n}`
/// keeps its brace and its error by its own project's record, though the named
/// folder's project has none (`fxPlaceholdersAllowed` read only the first named
/// path's record). With no record in the dependency's project, the rewrite is
/// noted there.
#[test]
fn each_file_takes_the_placeholder_rule_of_its_own_project() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc-tune-fix-rules")
        .join(format!("placeholder-projects-{}", std::process::id()));
    let dep_source = "pub fn shown(n: int) -> str:\n  f'n is {n}'\n";
    for (case, record) in [("old", true), ("none", false)] {
        let dir = root.join(case);
        let _ = std::fs::remove_dir_all(&dir);
        for project in ["app", "dep"] {
            std::fs::create_dir_all(dir.join(project).join(".git")).unwrap();
        }
        std::fs::write(
            dir.join("app/main.lsc"),
            "import ext\n\nfn main[log]():\n  _ <= log.out(ext.shown(3))\n",
        )
        .unwrap();
        std::fs::write(dir.join("dep/value.lsc"), dep_source).unwrap();
        if record {
            std::fs::write(
                dir.join("dep/lightscript.migrated"),
                "lsc = \"lsc-2eb844b2\"\ndone = [\n  \"literal-prefixes\",\n]\n",
            )
            .unwrap();
        }
        let fix = lsc(&dir, &["fix", "--check", "app", "--dep", "ext=dep"]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        assert_eq!(std::fs::read_to_string(dir.join("dep/value.lsc")).unwrap(), dep_source, "{case}: {said}");
        if record {
            assert_eq!(fix.status.code(), Some(1), "{case}: {said}");
            assert!(said.contains("lsc migrate"), "{case}: the held brace does not name lsc migrate: {said}");
            assert!(
                !said.contains("writes `${"),
                "{case}: the held brace's error says lsc fix writes it: {said}"
            );
        } else {
            assert!(said.contains("f-string-placeholders"), "{case}: the rewrite is not noted: {said}");
            assert!(said.contains("dep/value.lsc: would fix"), "{case}: {said}");
        }
        // A build, check or run of the app: the dependency's brace error
        // says `lsc fix` writes `${n}` only where the dependency's project
        // lets it (main.lsc and run.lsc read the `--dep` folders'
        // records, fix.lsc `fxBraceKept`).
        for words in [
            &["check", "app", "--dep", "ext=dep"][..],
            &["build", "app", "--dep", "ext=dep", "-o", "app-bin"][..],
            &["run", "app", "--dep", "ext=dep"][..],
        ] {
            let out = lsc(&dir, words);
            let said = text(&out.stdout) + &text(&out.stderr);
            assert!(said.contains("prints the braces"), "{case} {words:?}: {said}");
            if record {
                assert!(!said.contains("writes `${"), "{case} {words:?}: {said}");
                assert!(!said.contains("lsc fix"), "{case} {words:?}: {said}");
            } else {
                assert!(
                    said.contains("writes `${n}`, a name the file writes elsewhere"),
                    "{case} {words:?}: {said}"
                );
            }
        }
        assert_eq!(std::fs::read_to_string(dir.join("dep/value.lsc")).unwrap(), dep_source, "{case}");
    }
}

/// A file where `f-string-placeholders` puts the `$` in `{n}` and then a
/// `{zzz}`, which names nothing the file writes, keeps its error before
/// any text is kept to write: nothing is written, and the summary counts
/// no edit, since the file holds none.
/// `lsc fix` printed no summary here before that fix too, since it prints
/// one only where a file changed (fix_report.lsc, `fxFinishWith`); the
/// unit tests in compiler/lsc2/fix_partial_places.test.lsc show the
/// counts `fxWritePartial` now drops.
#[test]
fn a_fix_that_writes_nothing_counts_no_edit() {
    let source = "fn main[log]():\n  n = 1\n  _ <= log.out(f'{n} {zzz}')\n";
    let dir = own_project("placeholder-unwritten", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{said}");
    assert!(!said.contains("f-string-placeholders at"), "an edit never written is counted: {said}");
}

/// Where the type is known, a
/// codec called at once is the direct call. `lsc fix` (rule
/// `codec-direct`, compiler/lsc2/codec_direct.lsc) rewrites
/// `json.codec<T>().decode(x)` to `json.decode<T>(x)` and `.encode(v)` to
/// `json.encode<T>(v)`, inside an `f'...'` string's `${...}` too, and leaves a codec bound to
/// a name, which is the codec's use. `Config` can't fail to encode, so the
/// direct call gives `str` and the same `lsc fix` drops its `!`
/// (`needless-bang`).
#[test]
fn a_codec_called_at_once_is_the_direct_call() {
    fixes(
        "codec-direct",
        "codec-direct",
        "import lsc/json\n\nstruct Config:\n  name: str\n\nfn main[log]() -> null | json.DecodeError | json.JsonError:\n  c = json.codec<Config>().decode(\"{\\\"name\\\": \\\"a\\\"}\")!\n  _ <= log.out(json.codec<List<Config>>().encode([c])!)\n  _ <= log.out(f'${json.codec<Config>().encode(c)!}')\n  configs = json.codec<Config>()\n  _ <= log.out(configs.encode(c)!)\n  null\n",
        "import lsc/json\n\nstruct Config:\n  name: str\n\nfn main[log]() -> null | json.DecodeError | json.JsonError:\n  c = json.decode<Config>(\"{\\\"name\\\": \\\"a\\\"}\")!\n  _ <= log.out(json.encode<List<Config>>([c]))\n  _ <= log.out(f'${json.encode<Config>(c)}')\n  configs = json.codec<Config>()\n  _ <= log.out(configs.encode(c)!)\n  null\n",
        "[{\"name\":\"a\"}]\n{\"name\":\"a\"}\n{\"name\":\"a\"}\n",
    );
}

/// A chain split after its empty call, `json.codec<P>()` and then
/// `.decode(x)` on the next line, is no edit `lsc fix` makes, since the
/// rewrite would join the lines: the file stays byte for byte, and
/// `lsc check` still prints the warning, for a hand edit.
#[test]
fn a_codec_chain_split_across_lines_is_left_with_its_warning() {
    let source = "import lsc/json\n\nstruct P:\n  x: int\n\nfn main[log]() -> null | json.DecodeError:\n  p = (json.codec<P>()\n    .decode(\"{\\\"x\\\": 1}\"))!\n  _ <= log.out(p.x)\n  null\n";
    let dir = workspace("codec-direct-split", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{said}");
    assert!(!said.contains("codec-direct at"), "an edit never made is counted: {said}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&check.stderr);
    assert!(check.status.success(), "{err}");
    assert!(
        err.contains("main.lsc:7:8: warning: `json.codec<P>().decode(...)` is `json.decode<P>(...)` where the type is known"),
        "{err}"
    );
}

/// A program that imports a real lsc/ module and names an item it lacks
/// (`json.foo`): lsc2's fix stands aside at the link, as before, but the
/// source-level rewrites, which read one file's text and nothing linked,
/// are written first (fix_past_stop.lsc; a tuning replay on
/// lsc-a8ae6bb0: 537 runs stood aside with no edit). The second `total =`,
/// whose binding keyword only the checked fix writes, stays as it is, and
/// so does the link's error. `--check` writes nothing and names the file.
#[test]
fn the_source_level_rewrites_are_written_past_a_stand_aside() {
    let before = "import lsc/json\n\nfn main[log]():\n  x = 3\n  _ <= log.out(f'x is {x}')\n  _ <= log.out('abc')\n  total = 0\n  total = total + x\n  _ <= log.out(json.foo(total))\n";
    let after = "import lsc/json\n\nfn main[log]():\n  x = 3\n  _ <= log.out(f'x is ${x}')\n  _ <= log.out(\"abc\")\n  total = 0\n  total = total + x\n  _ <= log.out(json.foo(total))\n";
    let dir = own_project("past-aside", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(matches!(fix.status.code(), Some(1) | Some(2)), "{said}");
    assert!(said.contains("stands aside") || said.contains("does not support"), "no stand-aside: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{said}");
    assert!(said.contains("f-string-placeholders at 1 place"), "{said}");
    assert!(said.contains("single-quote-strings at 1 place"), "{said}");
    let dir = own_project("past-aside-check", before);
    let check = lsc(&dir, &["fix", "--check", "main.lsc"]);
    let said = text(&check.stdout) + &text(&check.stderr);
    assert_ne!(check.status.code(), Some(0), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), before, "{said}");
    assert!(said.contains("main.lsc: would fix"), "{said}");
}

/// One file whose check fails outside every function (`unknown type
/// `Nope``) before the fix proper: the `{x}` it rewrote first is written,
/// then the error is printed and it exits 1, as before; it wrote nothing
/// before (fix_past_stop.lsc).
#[test]
fn the_source_level_rewrites_are_written_past_a_check_error() {
    let before = "struct A:\n  b: Nope\n\nfn main[log]():\n  x = 3\n  _ <= log.out(f'x is {x}')\n";
    let dir = own_project("past-check-error", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert!(said.contains("main.lsc:2:6: error: unknown type `Nope`"), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "struct A:\n  b: Nope\n\nfn main[log]():\n  x = 3\n  _ <= log.out(f'x is ${x}')\n",
        "{said}"
    );
}

/// Python's `f"..."`, whose `{name}` meant the value: with no `${...}` the
/// file lexed and `lsc fix` edited nothing at the parse error (the tuning arm's
/// replay on lsc-a8ae6bb0: 53 runs), and beside a `${...}` it wrote
/// `\{name}`, which prints the braces. Both now put in the value where
/// the file writes the name elsewhere.
#[test]
fn a_python_f_string_puts_the_value_in_its_placeholders() {
    fixes_in(
        own_project("python-f-plain", "fn main[log]():\n  x = 3\n  _ <= log.out(f\"it's {x}\")\n"),
        "python-f-plain",
        "f-string-placeholders",
        "fn main[log]():\n  x = 3\n  _ <= log.out(f'it\\'s ${x}')\n",
        "it's 3\n",
    );
    fixes_in(
        own_project(
            "python-f-mixed",
            "fn main[log]():\n  path = \"a\"\n  code = 2\n  _ <= log.out(f\"read {path}: ${code}\")\n",
        ),
        "python-f-mixed",
        "f-string-placeholders",
        "fn main[log]():\n  path = \"a\"\n  code = 2\n  _ <= log.out(f'read ${path}: ${code}')\n",
        "read a: 2\n",
    );
    // A format spec keeps its error and its text.
    let source = "fn main[log]():\n  x = 3\n  _ <= log.out(f\"{x:.2f}\")\n";
    let dir = own_project("python-f-spec", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// A refusal on a later line of a multiline string (`fxNameTokens`): the
/// words of the string's lines are text, not names, whether the refusal is
/// a bad escape in the body, or the closing `"` written after text, which
/// leaves the string with no closing line. Blanking the opening quote of
/// that unterminated string handed its lines to the lexer as code, and
/// `{word}` got a `$` for a `word` only the string held (a review follow-up).
#[test]
fn a_refusal_on_a_later_line_of_a_multiline_string_gives_its_words_no_names() {
    for (name, string) in [
        ("closing-after-text", "  s = \"\n    word here\"\n"),
        ("closing-after-escape", "  s = \"\n    first\n    word here\\s\"\n"),
        ("no-closing-line", "  s = \"\n    word here\n"),
        ("bad-escape-in-body", "  s = \"\n    word \\s here\n    \"\n"),
        // An earlier refusal on the opening line would blank the opening
        // quote; a later multiline string could pair with the orphaned
        // closing line.
        ("opener-after-refusal", "  s = \"\\s\" + \"\n    word here\n    \"\n  t = \"\n    other\n    \"\n"),
    ] {
        let source = format!("fn main[log]():\n  _ <= log.out(f'{{word}}')\n{string}");
        let dir = own_project(name, &source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        assert!(!said.contains("f-string-placeholders"), "{name}: {said}");
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}: {said}");
    }
    // Control: the name written in code, and the same refusal after it,
    // still reads past the refusal and gives the `$`.
    let source =
        "fn main[log]():\n  word = 1\n  _ <= log.out(f'{word}')\n  s = \"\n    word \\s here\n    \"\n";
    let dir = own_project("later-line-control", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(said.contains("f-string-placeholders"), "{said}");
    assert!(std::fs::read_to_string(dir.join("main.lsc")).unwrap().contains("f'${word}'"), "{said}");
    // Control: a closed one-line string with a bad escape at its line's end
    // is blanked from its opening quote and the rest is still read.
    let source = "fn main[log]():\n  word = 1\n  _ <= log.out(f'{word}')\n  s = \"a\\s\"\n";
    let dir = own_project("closed-at-line-end-control", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(said.contains("f-string-placeholders"), "{said}");
    assert!(std::fs::read_to_string(dir.join("main.lsc")).unwrap().contains("f'${word}'"), "{said}");
}

/// A plain `"...${x}"` before a line the old lexer refuses too (a `;`):
/// the string is written `f'...'`, the `;` keeps its error, and `lsc fix`
/// exits 1 (a tuning replay on lsc-a8ae6bb0: four such files kept every
/// `"..."`).
#[test]
fn a_plain_interpolation_before_another_lexer_error_is_respelled() {
    let before = "fn main[log]():\n  note = \"n\"\n  _ <= log.out(\"] ${note}\")\n  x = 1; y = 2\n";
    let dir = workspace("plain-before-semicolon", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  note = \"n\"\n  _ <= log.out(f'] ${note}')\n  x = 1; y = 2\n",
        "{said}"
    );
    assert!(said.contains("main.lsc:4:"), "{said}");
}

/// Interpolations that hold calls and chained fields, in Python's
/// `f"..."` and in a plain `"..."` (a tuning replay on lsc-a8ae6bb0:
/// `${parts.length()}`, `${text.message}`): each string is `f'...'` with
/// each `${...}` as written.
#[test]
fn an_interpolation_with_calls_and_fields_is_respelled() {
    fixes(
        "plain-calls",
        "literal-prefixes",
        "struct Inner:\n  name: str\n\nstruct Outer:\n  inner: Inner\n\nfn main[log]():\n  parts = [\"a\", \"b\"]\n  sep = \"-\"\n  o = Outer(inner: Inner(name: \"x\"))\n  n = 4\n  _ <= log.out(f\"got ${parts.length()}: ${o.inner.name}\")\n  _ <= log.out(\"next ${n.add(1, saturate)} of ${parts.join(sep)}\")\n",
        "struct Inner:\n  name: str\n\nstruct Outer:\n  inner: Inner\n\nfn main[log]():\n  parts = [\"a\", \"b\"]\n  sep = \"-\"\n  o = Outer(inner: Inner(name: \"x\"))\n  n = 4\n  _ <= log.out(f'got ${parts.length()}: ${o.inner.name}')\n  _ <= log.out(f'next ${n.add(1, saturate)} of ${parts.join(sep)}')\n",
        "got 2: x\nnext 5 of a-b\n",
    );
}

/// A one-character `'0'` inside an interpolation, as
/// `f"${whole}.${cents.text().padStart(2, '0')}"` (a tuning replay on
/// lsc-a8ae6bb0, row 22): the string is still written `f'...'`, with the
/// `${...}` as written, and the `'0'`, a `str` argument, is `"0"`. Before,
/// the string kept its double quotes and the first error stayed "a plain
/// `"..."` does not interpolate".
#[test]
fn a_one_character_quote_inside_an_interpolation_is_respelled_with_it() {
    let before = "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  whole = 3\n  cents = 5\n  line = f\"${whole}.${pad(cents.text(), '0')}\"\n  _ <= log.out(line)\n";
    let dir = workspace("nested-one-char", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(0), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  whole = 3\n  cents = 5\n  line = f'${whole}.${pad(cents.text(), \"0\")}'\n  _ <= log.out(line)\n",
        "{said}"
    );
}

/// A Python `'...'` of more than one character inside an interpolation,
/// as `f"${pad(n.text(), 'ab')}"`: `single-quote-strings` writes it
/// `"ab"`, escapes and all (`'a\'b'` is `"a'b"`), and the string around it
/// is `f'...'`.
#[test]
fn a_quoted_string_inside_an_interpolation_is_respelled_with_it() {
    fixes(
        "nested-multi",
        "literal-prefixes",
        "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  n = 5\n  _ <= log.out(f\"${pad(n.text(), 'ab')}\")\n  _ <= log.out(f\"${pad(n.text(), 'a\\'b')}\")\n",
        "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  n = 5\n  _ <= log.out(f'${pad(n.text(), \"ab\")}')\n  _ <= log.out(f'${pad(n.text(), \"a'b\")}')\n",
        "ab5\na'b5\n",
    );
}

/// Both inside one interpolation, `${pad(pad(s, 'ab'), '0')}`: the `'ab'`
/// is `"ab"`, the one-character `'0'` is `"0"`, and the string is `f'...'`.
#[test]
fn a_quoted_string_beside_a_one_character_quote_is_respelled() {
    let before = "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  s = \"5\"\n  line = f\"${pad(pad(s, 'ab'), '0')}\"\n  _ <= log.out(line)\n";
    let dir = workspace("nested-both", before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(0), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn pad(s: str, fill: str) -> str:\n  fill + s\n\nfn main[log]():\n  s = \"5\"\n  line = f'${pad(pad(s, \"ab\"), \"0\")}'\n  _ <= log.out(line)\n",
        "{said}"
    );
}
