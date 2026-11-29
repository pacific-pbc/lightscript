//! `str` is the string type, and since the
//! str flag day a reader refuses `String` with the error that
//! names `lsc fix`. Before it the two named one type and these tests held
//! the readers to the same output for either. Each test makes an old-spelled copy of an example
//! and a copy rewritten with `lsc fix --str` (tests/string_is_str_fix.rs), and checks that the
//! reader refuses the first with the flag day's error and reads the second:
//!
//! 1. `lsc catalog --serve` writes dispatch.lsc.
//! 2. `lsc catalog --dump` gives shapes whose type text says `str`.
//! 3. `lsc schema` writes schemas whose type comments say `str`.
//!
//! Each test makes its own `String` source, whichever spelling the repo's
//! example has: the flag day rewrites the examples to `str`, so the test
//! spells each code `str` back as `String` in its copy (`old_copy`), and
//! runs each reader on that copy and on the copy `lsc fix --str` has
//! rewritten. (The repo's goldens, dispatch.lsc and
//! schemas.lsc, are still compared exactly by tests/catalog/serve/test_serve.lsc and
//! tests/json_schema.rs.) That respelling is right only for
//! fixtures whose code uses the whole words `str` and `String` for the
//! type alone; `rewritten` asserts so for each file (`old_spelled`,
//! `assert_round_trip`).

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/comments.rs"]
mod comments;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn text(out: &Output) -> String {
    format!(
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ok(out: Output) -> Output {
    assert!(out.status.success(), "{}", text(&out));
    out
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("string_is_str_readers").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Copies the folder `from` into `to`, recursively.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// `text`, a `.lsc` file, with its code's whole-word `str` spelled
/// `String`: the spelling before the flag day. It reads
/// `code_mask::mask_code(text)` to tell code from the rest, so string
/// literals of every form (over any lines), comments, `###` blocks and
/// `'''` docstrings keep their words, as `lsc fix --str` keeps them; what
/// `mask_code` can't read stops the test, naming the line.
///
/// It is not an inverse of `lsc fix --str` in general: the fix turns every
/// `String` type to `str`, and `old_spelled` turns every whole-word `str` in
/// code to `String`, type or not. The tests' comparison holds only where a
/// fixture's code uses the whole words `String` and `str` for the type
/// alone. `rewritten` checks that for each fixture (`assert_round_trip`):
/// after the fix, the copy's code spells no `String`, and `old_spelled` of
/// it gives the old copy back.
fn old_spelled(text: &str) -> String {
    respelled_code(text, "str", "String")
}

/// `text` with each whole word `old` in its code (`mask_code`'s unblanked
/// bytes, whose offsets are the text's) spelled `new`.
fn respelled_code(text: &str, old: &str, new: &str) -> String {
    let masked = code_mask::mask_code(text);
    let bytes = masked.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    let mut last = 0;
    for (at, _) in masked.match_indices(old) {
        let end = at + old.len();
        if (at == 0 || !word(bytes[at - 1])) && (end == bytes.len() || !word(bytes[end])) {
            out.push_str(&text[last..at]);
            out.push_str(new);
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

/// The fixture assumption `old_spelled`'s comparison relies on, checked on
/// one file: `old` is its old-spelled copy and `fixed` that copy after
/// `lsc fix --str`. The fix left no `String` in code, so it rewrote every
/// one, and spelling `fixed` back gives `old`, so every `str` in code is one
/// the fix wrote: the words name the type alone.
fn assert_round_trip(file: &Path, old: &str, fixed: &str) {
    assert!(
        respelled_code(fixed, "String", "str") == fixed,
        "{}: `lsc fix --str` left a whole-word `String` in code, which no reader comparison here expects:\n{fixed}",
        file.display()
    );
    assert!(
        old_spelled(fixed) == old,
        "{}: spelling the fixed file back does not give the old copy: a whole-word `str` or `String` in its \
         code names something other than the type, which old_spelled can't tell apart:\nold:\n{old}\nfixed:\n{fixed}",
        file.display()
    );
}

#[test]
fn assert_round_trip_holds_for_types_alone() {
    let file = Path::new("x.lsc");
    assert_round_trip(file, "fn f(s: String) -> String:\n  s\n", "fn f(s: str) -> str:\n  s\n");
}

/// A fixture's `str` that names no type (a parameter here): old_spelled
/// made it `String`, which the fix leaves.
#[test]
#[should_panic(expected = "left a whole-word `String` in code")]
fn assert_round_trip_refuses_a_str_that_is_no_type() {
    assert_round_trip(Path::new("x.lsc"), "fn f(String: int):\n  1\n", "fn f(String: int):\n  1\n");
}

/// A fixed file whose literal changed too does not spell back to the old
/// copy.
#[test]
#[should_panic(expected = "does not give the old copy")]
fn assert_round_trip_refuses_a_changed_literal() {
    assert_round_trip(
        Path::new("x.lsc"),
        "fn f(s: String):\n  \"a String\"\n",
        "fn f(s: str):\n  \"a str\"\n",
    );
}

#[test]
fn old_spelled_respells_code_only() {
    let text = "'''A str, or not.'''\nfn f(s: str) -> List<str>: # a str\n  # str here\n  s\n";
    assert_eq!(
        old_spelled(text),
        "'''A str, or not.'''\nfn f(s: String) -> List<String>: # a str\n  # str here\n  s\n"
    );
    assert_eq!(old_spelled(&old_spelled(text)), old_spelled(text));
    // String literals keep their words, `//` inside one starts no comment,
    // and an escaped quote does not end one.
    let text =
        "  x: str = \"a str\" + f'str \\' str' + \"https://e.com/str\" // str\n  y = raw#'str'#: str\n";
    assert_eq!(
        old_spelled(text),
        "  x: String = \"a str\" + f'str \\' str' + \"https://e.com/str\" // str\n  y = raw#'str'#: String\n"
    );
    // A raw literal's `\` is text, not an escape: `raw'\'` ends at its
    // second quote, and `raw#'...'#` only at `'#`.
    let text = "  a: str = raw'C:\\' + raw#'it's \\'#: str\n";
    assert_eq!(old_spelled(text), "  a: String = raw'C:\\' + raw#'it's \\'#: String\n");
    // A multi-line literal keeps its words on every line; an interpolation
    // is part of its literal.
    let text = "fn f():\n  s: str = \"\n    a str\n  \"\n  t = f'${g(\"str\")} str'\n";
    assert_eq!(old_spelled(text), "fn f():\n  s: String = \"\n    a str\n  \"\n  t = f'${g(\"str\")} str'\n");
}

/// What `mask_code` can't read stops the test.
#[test]
#[should_panic(expected = "a plain `'...'` is reserved")]
fn old_spelled_refuses_what_it_cannot_read() {
    old_spelled("fn f():\n  s: str = 'x'\n");
}

/// Writes `old_spelled` over each `.lsc` file under `dir`; returns how many
/// it changed.
fn respell_dir(dir: &Path) -> usize {
    let mut changed = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            changed += respell_dir(&path);
        } else if path.extension().is_some_and(|e| e == "lsc") {
            let was = std::fs::read_to_string(&path).unwrap();
            let now = old_spelled(&was);
            if now != was {
                std::fs::write(&path, now).unwrap();
                changed += 1;
            }
        }
    }
    changed
}

/// A copy of `tests/<example>` in a fresh project folder (its `.git` makes
/// it the root `lsc fix` logs in), its path dependencies on lib/ made
/// absolute, and its code spelled `String` whichever spelling the repo's
/// example has (`old_spelled`). Returns the copy's folder.
fn old_copy(name: &str, example: &str) -> PathBuf {
    let project = scratch(name);
    std::fs::create_dir_all(project.join(".git")).unwrap();
    let copy = project.join("example");
    copy_dir(&root().join("tests").join(example), &copy);
    let lib = format!("{}/", root().join("lib").display());
    for file in ["package.lsc", "package.lock"] {
        let path = copy.join(file);
        if let Ok(was) = std::fs::read_to_string(&path) {
            std::fs::write(&path, was.replace("../../../lib/", &lib)).unwrap();
        }
    }
    respell_dir(&copy);
    copy
}

/// `old_copy`, rewritten by `lsc fix --str`, which must make its
/// `string-is-str` edits there. Returns the copy's folder.
fn rewritten(name: &str, example: &str) -> PathBuf {
    let copy = old_copy(name, example);
    let project = copy.parent().unwrap().to_path_buf();
    let old = lsc_files(&copy);
    let fixed = ok(lsc().args(["fix", "--str"]).arg(&copy).current_dir(&project).output().unwrap());
    assert!(text(&fixed).contains("string-is-str"), "`lsc fix --str` made no edits:\n{}", text(&fixed));
    for (path, was) in &old {
        assert_round_trip(path, was, &std::fs::read_to_string(path).unwrap());
    }
    copy
}

/// Each `.lsc` file under `dir`, with its text.
fn lsc_files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(lsc_files(&path));
        } else if path.extension().is_some_and(|e| e == "lsc") {
            let text = std::fs::read_to_string(&path).unwrap();
            out.push((path, text));
        }
    }
    out
}

/// Since the str flag day a reader refuses a source that spells
/// a type `String`, with the error that names `lsc fix`.
fn assert_refused(out: Output, what: &str) {
    assert!(!out.status.success(), "{what} read the `String` copy:\n{}", text(&out));
    assert!(
        text(&out).contains("`String` is spelled `str` now: write `str`"),
        "{what} refused the `String` copy without the flag day's error:\n{}",
        text(&out)
    );
}

/// The Catalog server refuses the diagnostics example spelled `String`,
/// and serves it once `lsc fix --str` has rewritten it.
#[test]
fn catalog_serve_refuses_string_and_serves_str() {
    let old = old_copy("serve-old", "catalog/diagnostics-api");
    let copy = rewritten("serve", "catalog/diagnostics-api");
    let before = std::fs::read_to_string(old.join("diagnostics/diagnostics.lsc")).unwrap();
    let source = std::fs::read_to_string(copy.join("diagnostics/diagnostics.lsc")).unwrap();
    assert!(before.contains(": String"), "the old copy has no `String`:\n{before}");
    assert!(source.contains(": str") && !source.contains(": String"), "the fix left `String`:\n{source}");
    let serve = |dir: &Path| {
        lsc().arg("catalog").arg("--serve").arg(dir.join("served")).arg("--data").arg(dir).output().unwrap()
    };
    assert_refused(serve(&old), "`lsc catalog --serve`");
    ok(serve(&copy));
    assert!(copy.join("served/dispatch.lsc").is_file(), "`lsc catalog --serve` wrote no dispatch.lsc");
}

/// The Catalog dump refuses the shapes example spelled `String`, and dumps
/// it, with `str` types, once rewritten.
#[test]
fn catalog_dump_refuses_string_and_dumps_str() {
    let dump = |dir: &Path| lsc().args(["catalog", "--dump", "main.lsc"]).current_dir(dir).output().unwrap();
    assert_refused(dump(&old_copy("dump-old", "catalog/shapes")), "`lsc catalog --dump`");
    let after = String::from_utf8(ok(dump(&rewritten("dump", "catalog/shapes"))).stdout).unwrap();
    assert!(after.contains("str") && !after.contains("String"), "after:\n{after}");
}

/// `lsc schema` refuses the mixed example spelled `String`, and writes its
/// schemas once rewritten, each comment quoting the type as `str`.
#[test]
fn schema_refuses_string_and_writes_str() {
    let schema = |dir: &Path| lsc().args(["schema", "."]).current_dir(dir).output().unwrap();
    assert_refused(schema(&old_copy("schema-old", "json_schema/mixed")), "`lsc schema`");
    let written = String::from_utf8(ok(schema(&rewritten("schema", "json_schema/mixed"))).stdout).unwrap();
    for line in written.lines() {
        if comments::comment_body(line).is_some_and(|body| body.starts_with(" `")) {
            assert!(!line.contains("String"), "a schema comment still says `String`: {line}\n{written}");
        }
    }
}
