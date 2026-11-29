//! `str` is the built-in string type, and
//! `String` names the same type until the flag day. `lsc fix --str`
//! (`string-is-str`) rewrites `String` to `str` in every type position: a
//! field, a parameter, a result, a type argument, an alias, an annotation,
//! a union, a range, a tuple, a function type and a `.to(String in ...)`
//! conversion. It never rewrites the text of a string literal or a
//! comment, nor a name that only starts with `String`. The fixed program
//! checks clean, prints what it printed, and a second `lsc fix --str
//! --check` changes nothing.
//!
//! Plain `lsc fix` makes the same rewrite with its `string-is-str` rule,
//! as the error's help says. This file's programs spell `String` on
//! purpose: the flag day's rewrite keeps it (`--keep`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

/// One program: its text, the text `lsc fix --str` writes, and what it
/// prints, before and after.
struct Case {
    name: &'static str,
    text: &'static str,
    fixed: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "field",
        text: "struct P:\n  name: String\n\nfn main[log]():\n  print(P(name: \"ada\").name)\n",
        fixed: "struct P:\n  name: str\n\nfn main[log]():\n  print(P(name: \"ada\").name)\n",
        prints: "ada",
    },
    Case {
        name: "parameter-and-result",
        text: "fn f(s: String) -> String:\n  s + \"!\"\n\nfn main[log]():\n  print(f(\"a\"))\n",
        fixed: "fn f(s: str) -> str:\n  s + \"!\"\n\nfn main[log]():\n  print(f(\"a\"))\n",
        prints: "a!",
    },
    Case {
        name: "generics",
        text: "fn main[log]():\n  xs: List<String> = [\"a\"]\n  mut m = Map<String, List<String>>()\n  now m[\"k\"] = xs\n  print(m)\n",
        fixed: "fn main[log]():\n  xs: List<str> = [\"a\"]\n  mut m = Map<str, List<str>>()\n  now m[\"k\"] = xs\n  print(m)\n",
        prints: "{\"k\": [\"a\"]}",
    },
    Case {
        name: "alias",
        text: "type Name = String\n\nfn main[log]():\n  n: Name = \"bo\"\n  print(n)\n",
        fixed: "type Name = str\n\nfn main[log]():\n  n: Name = \"bo\"\n  print(n)\n",
        prints: "bo",
    },
    Case {
        name: "annotation-union-and-test",
        text: "fn main[log]():\n  v: String | int = \"x\"\n  if v is String: print(v)\n",
        fixed: "fn main[log]():\n  v: str | int = \"x\"\n  if v is str: print(v)\n",
        prints: "x",
    },
    Case {
        name: "range-and-to",
        text: "fn short(s: String in 0..3) -> String:\n  s\n\nfn main[log]():\n  print(short(\"ab\".to(String in 0..3) ?: \"\"))\n",
        fixed: "fn short(s: str in 0..3) -> str:\n  s\n\nfn main[log]():\n  print(short(\"ab\".to(str in 0..3) ?: \"\"))\n",
        prints: "ab",
    },
    Case {
        name: "tuple-and-function-type",
        text: "fn apply(p: (String, int), f: (String) -> String) -> String:\n  (s, _) = p\n  f(s)\n\nfn main[log]():\n  print(apply((\"q\", 1)): s => s + \"?\")\n",
        fixed: "fn apply(p: (str, int), f: (str) -> str) -> str:\n  (s, _) = p\n  f(s)\n\nfn main[log]():\n  print(apply((\"q\", 1)): s => s + \"?\")\n",
        prints: "q?",
    },
    // A unit named `String` or `str` names the unit inside an integer type,
    // so `int<String>` stays.
    Case {
        name: "unit-named-string",
        text: "unit String\nunit str\n\nfn pairUnits<T, U>(a: T, b: U) -> List<T | U>:\n  [a, b]\n\nfn label(s: String) -> String:\n  s\n\nfn main[log]():\n  for value in pairUnits(1_String, 2_str):\n    print(value is int<String>)\n  print(label(\"x\"))\n",
        fixed: "unit String\nunit str\n\nfn pairUnits<T, U>(a: T, b: U) -> List<T | U>:\n  [a, b]\n\nfn label(s: str) -> str:\n  s\n\nfn main[log]():\n  for value in pairUnits(1_String, 2_str):\n    print(value is int<String>)\n  print(label(\"x\"))\n",
        prints: "true\nfalse\nx",
    },
    // The text of a string literal, an f-string's text and a comment stay,
    // and so does a name that only starts with `String`.
    Case {
        name: "literals-and-comments",
        text: "// a String here stays\nstruct StringBox:\n  s: String\n\nfn main[log]():\n  b = StringBox(s: \"String\")\n  print(f'${b.s} String')\n",
        fixed: "// a String here stays\nstruct StringBox:\n  s: str\n\nfn main[log]():\n  b = StringBox(s: \"String\")\n  print(f'${b.s} String')\n",
        prints: "String String",
    },
];

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("string-is-str-fix")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn run(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    Command::new(compiler).args(args).arg("main.lsc").current_dir(directory).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

fn read(directory: &Path) -> String {
    std::fs::read_to_string(directory.join("main.lsc")).unwrap()
}

/// Each case: the program is refused with the `String` error; plain
/// `lsc fix`, and `lsc fix --str` on a fresh copy, write the fixed text
/// under the `string-is-str` rule; the result runs, prints what the case
/// says, and needs no more rewriting.
#[test]
fn lsc_fix_str_rewrites_each_type_position() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, case.text);
        let before = run(lsc, &directory, &["run", "--dev"]);
        if before.status.success() || !text(&before).contains("`String` is spelled `str` now: write `str`") {
            failures.push(format!(
                "{}: the program before the fix is not refused:\n{}",
                case.name,
                text(&before)
            ));
            continue;
        }
        let plain = run(lsc, &directory, &["fix"]);
        if !plain.status.success()
            || read(&directory) != case.fixed
            || !text(&plain).contains("string-is-str")
        {
            failures.push(format!(
                "{}: plain `lsc fix` exited {:?} and wrote\n{}\nnot\n{}\n{}",
                case.name,
                plain.status.code(),
                read(&directory),
                case.fixed,
                text(&plain)
            ));
            continue;
        }
        let directory = project(&format!("{}-str", case.name), case.text);
        let fix = run(lsc, &directory, &["fix", "--str"]);
        let written = read(&directory);
        if !fix.status.success() || written != case.fixed {
            failures.push(format!(
                "{}: `lsc fix --str` exited {:?} and wrote\n{written}\nnot\n{}\n{}",
                case.name,
                fix.status.code(),
                case.fixed,
                text(&fix)
            ));
            continue;
        }
        if !text(&fix).contains("string-is-str") {
            failures.push(format!(
                "{}: `lsc fix --str` names no string-is-str rule:\n{}",
                case.name,
                text(&fix)
            ));
        }
        let ran = run(lsc, &directory, &["run", "--dev"]);
        if !ran.status.success() || String::from_utf8_lossy(&ran.stdout).trim_end() != case.prints {
            failures.push(format!(
                "{}: the fixed program exited {:?} and printed {:?}, not {:?}\n{}",
                case.name,
                ran.status.code(),
                String::from_utf8_lossy(&ran.stdout),
                case.prints,
                String::from_utf8_lossy(&ran.stderr)
            ));
        }
        let again = run(lsc, &directory, &["fix", "--str", "--check"]);
        if !again.status.success() || read(&directory) != case.fixed {
            failures.push(format!(
                "{}: a second `lsc fix --str --check` exited {:?}:\n{}",
                case.name,
                again.status.code(),
                text(&again)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// `lsc fix --str --check` writes nothing and exits 3 where it would
/// rewrite, as `lsc fix --check` does.
#[test]
fn lsc_fix_str_check_writes_nothing() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn f(s: String) -> int:\n  s.length()\n\nfn main[log]():\n  print(f(\"ab\"))\n";
    let directory = project("check", source);
    let check = run(lsc, &directory, &["fix", "--str", "--check"]);
    assert_eq!(check.status.code(), Some(3), "{}", text(&check));
    assert_eq!(read(&directory), source);
}

/// A folder holding a file whose name is not UTF-8 is a problem `lsc fix
/// --str` names and exits 1 for, `--check` too, rather than a file it
/// skips: its listed name, with U+FFFD, may
/// read as another file of the folder.
#[cfg(unix)]
#[test]
fn lsc_fix_str_names_a_file_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let lsc = Path::new(lsc_test_compiler::path());
    let directory =
        project("unclear", "fn f(s: String) -> int:\n  s.length()\n\nfn main[log]():\n  print(f(\"ab\"))\n");
    let odd = directory.join(std::ffi::OsStr::from_bytes(b"odd\xff.lsc"));
    std::fs::write(&odd, "fn g(s: String) -> String:\n  s\n").unwrap();
    for args in [&["fix", "--str", "--check", "."][..], &["fix", "--str", "."][..]] {
        let out = Command::new(lsc).args(args).current_dir(&directory).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
        assert!(text(&out).contains("U+FFFD"), "{args:?}: {}", text(&out));
    }
    assert_eq!(std::fs::read_to_string(&odd).unwrap(), "fn g(s: String) -> String:\n  s\n");
}

/// `lsc fix --str` names `string-is-str` on each edit it wrote.
#[test]
fn lsc_fix_str_names_its_rule_on_each_edit() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn f(s: String) -> int:\n  s.length()\n\nfn main[log]():\n  print(f(\"ab\"))\n";
    let directory = project("log", source);
    let fix = Command::new(lsc)
        .args(["fix", "--str", "main.lsc"])
        .env("LSC_FIX_LOG", "off")
        .current_dir(&directory)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&fix.stderr).into_owned();
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        edit_heads(&said, "main.lsc"),
        ["main.lsc:1: `fn f(s: String) -> int:` -> `fn f(s: str) -> int:`  [string-is-str]"],
        "{said}"
    );
}
