//! `lsc fix`'s `foreign-method-names` rule (compiler/lsc2/
//! fix_foreign_methods.lsc; tooling survey of Nov 21 2026, item 7): a
//! method a model writes from JavaScript or Python, on a built-in
//! receiver, is written as LightScript's, and the program then checks and
//! runs as the original meant.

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

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("foreign-methods")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc prints, built with `--dev`.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

const BEFORE: &str = "fn main[log]():
  s = \"  Hello  \"
  n = 42
  big: int128 = 7
  b = true
  name: str | null = \"ab\"
  mut xs = [\"a\", \"b\"]
  mut m = Map<str, int>()
  st = Set([\"a\"])
  _ <= log.out(n.toString() + b.toString() + big.toString())
  _ <= log.out(s.toUpperCase() + s.toLower() + s.toUpper() + s.toLowerCase())
  _ <= log.out(name?.toUpperCase() ?: \"\")
  _ <= log.out(s.replaceAll(\"l\", \"L\"))
  _ <= log.out(s.strip() + \"|\" + s.lstrip() + \"|\" + s.rstrip() + \"|\")
  _ <= log.out((s.trim().startswith(\"He\") and s.trim().endswith(\"lo\") and s.includes(\"ell\")).text())
  _ <= log.out((xs.includes(\"a\") and st.contains(\"a\")).text())
  xs.append(\"c\")
  m.set(\"k\", xs.size())
  m.set(\"j\", 2,)
  _ <= log.out((m.containsKey(\"k\") and m.containsKey(\"j\")).text())
  _ <= log.out((xs.len() + st.size() + st.len() + m.size() + m.len()).text())
  _ <= log.out(s.trim().take(3) + \"|\" + \"héllo\".take(2))
";

const AFTER: &str = "fn main[log]():
  s = \"  Hello  \"
  n = 42
  big: int128 = 7
  b = true
  name: str | null = \"ab\"
  mut xs = [\"a\", \"b\"]
  mut m = Map<str, int>()
  st = Set([\"a\"])
  _ <= log.out(n.text() + b.text() + big.text())
  _ <= log.out(s.upper() + s.lower() + s.upper() + s.lower())
  _ <= log.out(name?.upper() ?: \"\")
  _ <= log.out(s.replace(\"l\", \"L\"))
  _ <= log.out(s.trim() + \"|\" + s.trimStart() + \"|\" + s.trimEnd() + \"|\")
  _ <= log.out((s.trim().startsWith(\"He\") and s.trim().endsWith(\"lo\") and s.contains(\"ell\")).text())
  _ <= log.out((xs.contains(\"a\") and st.has(\"a\")).text())
  now xs.push(\"c\")
  now m[\"k\"] = xs.length()
  now m[\"j\"] = 2
  _ <= log.out((m.has(\"k\") and m.has(\"j\")).text())
  _ <= log.out((xs.length() + st.length() + st.length() + m.length() + m.length()).text())
  _ <= log.out(s.trim().takeChars(3) + \"|\" + \"héllo\".takeChars(2))
";

/// Every row of the table, a `?.` call, an `int128`, and both statements
/// (one with a trailing `,`) in one program: the
/// check refuses it and its help names `lsc fix`; `lsc fix` writes each
/// call, reports the rule, and the program runs.
#[test]
fn lsc_fix_writes_each_foreign_method_name() {
    let dir = workspace("all", BEFORE);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(!check.status.success(), "checks:\n{}", text(&check.stderr));
    let said = text(&check.stderr);
    assert!(said.contains("unknown method `toString` for `int`"), "{said}");
    assert!(said.contains("`lsc fix <file>` makes this edit: `.toString(...)` is `.text(...)`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("foreign-method-names"), "{}", text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(fixed, AFTER);
    assert_eq!(
        ran(&dir),
        "42true7\n  HELLO    hello    HELLO    hello  \nAB\n  HeLLo  \nHello|Hello  |  Hello|\ntrue\ntrue\ntrue\n9\nHel|hé\n"
    );
}

/// A call this does not write keeps its error, and `lsc fix` writes no
/// edit for it: `substring` (JavaScript counts UTF-16 units), a set's
/// `append`, and `m.set` inside an expression.
#[test]
fn lsc_fix_leaves_calls_it_does_not_know() {
    for (name, line) in [
        ("substring", "  _ <= log.out(\"abc\".substring(0, 1))"),
        ("set-append", "  st = Set([\"a\"])\n  st.append(\"b\")"),
        ("set-in-expression", "  mut m = Map<str, int>()\n  _ <= log.out(m.set(\"k\", 1).text())"),
    ] {
        let source = format!("fn main[log]():\n{line}\n");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(text(&check.stderr).contains("unknown method `"), "{name}: {}", text(&check.stderr));
        // None names an edit: `m.set` inside an expression is no statement.
        assert!(
            !text(&check.stderr).contains("`lsc fix <file>` makes this edit"),
            "{name}: {}",
            text(&check.stderr)
        );
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("foreign-method-names"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// `m.set(k, v)` and `xs.append(x)` that start a line but are no
/// statement, as a list's item or a call's argument, whose arguments go
/// on past their line, or whose receiver is a field, are left as written, with their error: the
/// function is set aside, as before this rule, and nothing is written
/// that the program's author did not.
#[test]
fn lsc_fix_writes_a_statement_only_where_the_call_is_one() {
    let shapes = [
        ("list-item", "  ys = [\n    m.set(\"k\", 1)\n  ]\n  _ = ys"),
        ("call-argument", "  _ <= log.out(\n    xs.append(\"c\")\n  )"),
        ("lines", "  m.set(\n    \"k\",\n    1\n  )"),
        ("closes-later", "  xs.append(\"b\".repeat(\n    1\n  ))"),
        ("field", "  mut box = Box(m: Map<str, int>())\n  box.m.set(\"k\", 1)"),
    ];
    for (name, body) in shapes {
        let source = format!(
            "struct Box:\n  m: Map<str, int>\n\nfn main[log]():\n  n = 1\n  mut m = Map<str, int>()\n  mut xs = [\"a\"]\n{body}\n  _ <= log.out(n.toString())\n"
        );
        let dir = workspace(name, &source);
        // The check promises no edit the fix does not make.
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(fixed.contains(body), "{name}: rewrote the shape:\n{fixed}\n{}", text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("cannot locate"), "{name}: {}", text(&fix.stderr));
        assert!(
            text(&fix.stderr).contains("unknown method `set`")
                || text(&fix.stderr).contains("unknown method `append`"),
            "{name}: {}",
            text(&fix.stderr)
        );
    }
}

/// A table method on a union, as `toUpperCase` on a `String | null`: the
/// help names no `lsc fix`, and `lsc fix` sets that function aside and
/// still fixes the rest of the file, as before this rule.
#[test]
fn lsc_fix_sets_aside_a_union_receiver_and_fixes_the_rest() {
    let source = "fn pick(k: int) -> str | null:
  if k > 0: return \"a\"
  null

fn shout() -> str:
  s = pick(1)
  s.toUpperCase()

fn main[log]():
  n = 4
  _ <= log.out(n.toString())
";
    let dir = workspace("union", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("unknown method `toUpperCase` for `str | null`"), "{said}");
    assert!(!said.contains("`lsc fix <file>` makes this edit"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    // lsc2 stands aside on standard output, with exit 2; here it sets
    // `shout` aside with its error, exit 1.
    assert!(!text(&fix.stdout).contains("stands aside"), "{}", text(&fix.stdout));
    assert_eq!(fix.status.code(), Some(1), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(fixed, source.replace("n.toString()", "n.text()"), "{}", text(&fix.stderr));
}

/// The calls written as another expression (a tuning run on
/// lsc-a8ae6bb0, Nov 24 2026): a Stream's `writeText` is its unbuffered
/// `write` of the text's bytes, a string literal alone taking `.bytes()`
/// and any other argument, an interpolated string among them, wrapped
/// first; lsc/json's `isObject` and its kin on a `Doc` named alone are a
/// test of `kind`, in parentheses (tests/help has the `Doc` help line).
/// The first error's help names the edit, and the program runs.
#[test]
fn lsc_fix_writes_stream_and_doc_calls_as_other_expressions() {
    let source = "import lsc/json

fn main[stdio]() -> int in 0..255 | IoError:
  n = 3
  _ <= stdio.output.writeText(\"a\\n\")!
  _ <= stdio.output.writeText(f'n ${n + 1}\\n')!
  _ <= stdio.output.writeText(n.text() + \"\\n\")!
  _ <= stdio.output.writeText(if n > 2: \"big\\n\" else: \"small\\n\")!
  doc = json.parse(\"[1, {}]\") catch return 1
  first = doc.items(doc.root()).get(1) ?: return 2
  print((doc.isArray(doc.root()) and doc.isObject(first) and not doc.isString(first)).text())
  print((doc.isMap(first) and doc.isList(doc.root()) and not doc.isNumber(first) and not doc.isBool(first) and not doc.isBoolean(first)).text())
  0
";
    let after = "import lsc/json

fn main[stdio]() -> int in 0..255 | IoError:
  n = 3
  _ <= stdio.output.write(\"a\\n\".bytes())!
  _ <= stdio.output.write((f'n ${n + 1}\\n').bytes())!
  _ <= stdio.output.write((n.text() + \"\\n\").bytes())!
  _ <= stdio.output.write((if n > 2: \"big\\n\" else: \"small\\n\").bytes())!
  doc = json.parse(\"[1, {}]\") catch return 1
  first = doc.items(doc.root()).get(1) ?: return 2
  print(((doc.kind(doc.root()) == \"list\") and (doc.kind(first) == \"object\") and not (doc.kind(first) == \"string\")).text())
  print(((doc.kind(first) == \"object\") and (doc.kind(doc.root()) == \"list\") and not (doc.kind(first) == \"number\") and not (doc.kind(first) == \"bool\") and not (doc.kind(first) == \"bool\")).text())
  0
";
    let dir = workspace("stream-doc", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(
        said.contains("`lsc fix <file>` makes this edit: `s.writeText(x)` is `s.write(x.bytes())`"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
    assert_eq!(ran(&dir), "a\nn 4\n3\nbig\ntrue\ntrue\n");
}

/// A `Doc` test whose receiver is not a name alone, as `box.d.isObject(i)`,
/// keeps its error: the parentheses would not hold the whole test.
#[test]
fn lsc_fix_leaves_a_doc_test_on_a_field() {
    let source = "import lsc/json

struct Box:
  d: json.Doc

fn main[log]():
  doc = json.parse(\"{}\") catch return
  box = Box(d: doc)
  _ <= log.out(box.d.isObject(0).text())
";
    let dir = workspace("doc-field", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("unknown method `isObject`"), "{said}");
    assert!(!said.contains("repairs this error"), "{said}");
    assert!(!said.contains("`lsc fix <file>` makes this edit"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("unknown method `isObject`"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// A Stream's `readAll` goes through `reader()` too, where the program
/// already makes a Reader (here in `firstLine`), so the Reader module is
/// linked: `lsc fix` writes it and the program checks.
#[test]
fn lsc_fix_writes_a_streams_read_all() {
    let source = "fn firstLine[stdio]() -> int:
  r = stdio.input.reader()
  _ = r
  1

fn main[stdio, log]() -> int in 0..255 | IoError:
  n = firstLine()
  data <= stdio.input.readAll()
  _ <= log.out(data!.length())
  _ <= log.out(n)
  0
";
    let dir = workspace("read-all", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        source.replace("stdio.input.readAll()", "stdio.input.reader().readAll()")
    );
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(check.status.success(), "{}{}", text(&check.stdout), text(&check.stderr));
}

/// A first `s.reader()`, in a program that makes no Reader elsewhere, in
/// a lone file and in a one-module folder: the check promises the edit,
/// `lsc fix` writes it with exit 0 and no "internal error: the Reader
/// module is not linked", and the program then checks. Each route relinks
/// (fix.lsc, `fxRelinkWhat`): the lone file through `fxRunLone`,
/// the folder through `fxSourcesPassWith`'s fall-through.
#[test]
fn lsc_fix_writes_a_first_reader_in_a_file_and_a_folder() {
    let source = "fn main[stdio, log]() -> int in 0..255 | IoError:
  data <= stdio.input.readAll()
  _ <= log.out(data!.length())
  0
";
    let fixed = source.replace("stdio.input.readAll()", "stdio.input.reader().readAll()");
    for (name, target) in [("first-reader-file", "main.lsc"), ("first-reader-folder", ".")] {
        let dir = workspace(name, source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(said.contains("unknown method `readAll` for `Stream`"), "{name}: {said}");
        assert!(said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", target]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("internal error"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), fixed, "{name}");
        let after = lsc(&dir, &["check", "main.lsc"]);
        assert!(after.status.success(), "{name}: {}{}", text(&after.stdout), text(&after.stderr));
    }
}

/// Where `lsc fix` leaves a call, `lsc check` promises no edit:
/// `writeText` with two arguments; `readText` with one
/// and after `?.`, each in a program that also makes a Reader elsewhere;
/// and
/// `writeText` and a `Doc` test after `?.`. Each keeps its error and its
/// text.
#[test]
fn lsc_check_promises_no_edit_the_fix_does_not_make() {
    for (name, body) in [
        (
            "write-two",
            "fn main[stdio]() -> int in 0..255 | IoError:\n  _ <= stdio.output.writeText(\"a\", \"b\")!\n  0\n",
        ),
        (
            "read-one",
            "fn lineReader[stdio]() -> int:\n  r = stdio.input.reader()\n  _ = r\n  1\n\nfn main[stdio]() -> int in 0..255 | IoError:\n  t <= stdio.input.readText(4)\n  print(t!)\n  0\n",
        ),
        (
            "read-optional",
            "fn lineReader[stdio]() -> int:\n  r = stdio.input.reader()\n  _ = r\n  1\n\nfn read(s: Stream | null) -> int in 0..255:\n  t <= s?.readText()\n  0\n\nfn main[stdio]() -> int in 0..255:\n  await read(stdio.input)\n",
        ),
        (
            "write-optional",
            "fn put(s: Stream | null) -> int in 0..255:\n  _ <= s?.writeText(\"a\")\n  0\n\nfn main[stdio]() -> int in 0..255:\n  await put(stdio.output)\n",
        ),
        (
            "doc-optional",
            "import lsc/json\n\nfn test(d: json.Doc | null) -> bool:\n  d?.isObject(0) ?: false\n\nfn main():\n  pass\n",
        ),
    ] {
        let dir = workspace(name, body);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{name}: {said}");
        assert!(said.contains("unknown method `"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), body, "{name}");
    }
}

/// A trailing `,` after a Stream's one argument, as `s.writeText(x,)`, which
/// the check counts as one argument: `lsc fix` writes the call and keeps
/// the `,`.
#[test]
fn lsc_fix_writes_a_call_with_a_trailing_comma() {
    let source =
        "fn main[stdio]() -> int in 0..255 | IoError:\n  _ <= stdio.output.writeText(\"a\\n\",)!\n  0\n";
    let dir = workspace("trailing-comma", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("`lsc fix <file>` makes this edit"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        source.replace("writeText(\"a\\n\",)", "write(\"a\\n\".bytes(),)")
    );
    assert_eq!(ran(&dir), "a\n");
}

/// One call of each rename the unknown-method family added (Nov 26 2026;
/// the tuning rows of main 1d0f3310): the same arguments, the
/// same value. The check's help promises each edit, `lsc fix` writes them
/// all, and the program then builds and runs.
const MORE_BEFORE: &str = r#"import lsc/json
import lsc/regex

fn main[stdio, log]() -> int in 0..255 | IoError | json.JsonError | regex.RegexError:
  line = "a  b\tc"
  _ <= log.out(line.splitByWhitespace().join("|"))
  _ <= log.out(line.splitWhitespace().length().text())
  _ <= log.out("hi".bytes().base64url())
  re = regex.compile("[0-9]+")!
  _ <= log.out(re.findIter("a1b22").length().text())
  doc = json.parse("\{\"a\": 1, \"b\": [2]}")!
  root = doc.root()
  _ <= log.out(doc.memberNames(root).join(","))
  _ <= log.out(doc.raw(root))
  first = doc.get(root, "a") ?: root
  _ <= log.out(doc.integer(first)!.text())
  _ <= log.out(doc.entries(root).length().text())
  x: float64 = 2.5
  _ <= log.out(x.truncate().text())
  _ <= log.out(x.toString())
  names = Set(["b", "a"])
  _ <= log.out(names.values().sorted().join(""))
  _ <= stdio.output.writeBytes("w\n".bytes())!
  0
"#;

#[test]
fn lsc_fix_writes_the_renames_of_the_unknown_method_family() {
    let dir = workspace("more-renames", MORE_BEFORE);
    let renames = vec![
        ("splitByWhitespace", "fields", "str"),
        ("splitWhitespace", "fields", "str"),
        ("base64url", "base64Url", "Bytes"),
        ("findIter", "findAll", "lsc/regex.Regex"),
        ("memberNames", "keys", "lsc/json.Doc"),
        ("raw", "text", "lsc/json.Doc"),
        ("integer", "int", "lsc/json.Doc"),
        ("entries", "members", "lsc/json.Doc"),
        ("truncate", "trunc", "float64"),
        ("toString", "text", "float64"),
        ("values", "toList", "Set<str>"),
        ("writeBytes", "write", "Stream"),
    ];
    // The check stops at its first error: each pair is seen as the earlier
    // ones are fixed, so write them one at a time into a scratch copy.
    let mut source = MORE_BEFORE.to_string();
    for (from, to, ty) in renames {
        let scratch = workspace("more-renames-one", &source);
        let check = lsc(&scratch, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(said.contains(&format!("unknown method `{from}` for `{ty}`")), "{from}: {said}");
        assert!(
            said.contains(&format!("`lsc fix <file>` makes this edit: `.{from}(...)` is `.{to}(...)`")),
            "{from}: {said}"
        );
        source = source.replacen(&format!(".{from}("), &format!(".{to}("), 1);
    }
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("foreign-method-names"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    assert_eq!(ran(&dir), "a|b|c\n3\naGk\n2\na,b\n{\"a\": 1, \"b\": [2]}\n1\n2\n2.0\n2.5\nab\nw\n");
}

/// A List's `reverse` reverses in place where it comes from: used as a
/// value it is `reversed()`, a copy; as a statement of a `let` local it is
/// the reassignment, `now xs = xs.reversed()`, so the program does what
/// the original meant.
#[test]
fn lsc_fix_writes_reverse_as_a_value_or_a_reassignment() {
    let source = "fn main[log]():
  let xs = [1, 2, 3]
  xs.reverse()
  ys = xs.reverse()
  _ <= log.out(xs.map(x => x.text()).join(\",\"))
  _ <= log.out(ys.map(x => x.text()).join(\",\"))
  _ <= log.out([\"a\", \"b\"].reverse().join(\"\"))
";
    let dir = workspace("reverse", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("unknown method `reverse` for `List<int>`"), "{said}");
    assert!(said.contains("`lsc fix <file>` makes this edit: `xs.reverse()` used as a value"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(
        fixed,
        "fn main[log]():
  let xs = [1, 2, 3]
  now xs = xs.reversed()
  ys = xs.reversed()
  _ <= log.out(xs.map(x => x.text()).join(\",\"))
  _ <= log.out(ys.map(x => x.text()).join(\",\"))
  _ <= log.out([\"a\", \"b\"].reversed().join(\"\"))
"
    );
    assert_eq!(ran(&dir), "3,2,1\n1,2,3\nba\n");
}

/// A `reverse` statement whose receiver `now x = ...` cannot set (a plain
/// binding, a `mut` list, a parameter, a field), or whose call is not alone
/// on its line, keeps its error, with no promise and no edit: renaming it
/// would throw the reversed copy away.
#[test]
fn lsc_fix_leaves_a_reverse_statement_it_cannot_reassign() {
    for (name, body) in [
        ("plain", "  xs = [1, 2, 3]\n  xs.reverse()\n"),
        ("mut", "  mut xs = [1, 2, 3]\n  xs.reverse()\n"),
        ("field", "  mut box = Box(xs: [1, 2, 3])\n  box.xs.reverse()\n"),
        ("param", "  flip([1, 2, 3])\n"),
        ("inline", "  let xs = [1, 2, 3]\n  if xs.length() > 1: xs.reverse()\n"),
    ] {
        let source = format!(
            "struct Box:\n  xs: List<int>\n\nfn flip(xs: List<int>):\n  xs.reverse()\n\nfn main[log]():\n{body}  _ <= log.out(\"done\")\n"
        );
        let source = if name == "param" {
            source
        } else {
            source.replace("fn flip(xs: List<int>):\n  xs.reverse()\n", "fn flip(xs: List<int>):\n  _ = xs\n")
        };
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{name}: {said}");
        assert!(said.contains("unknown method `reverse` for `List<int>`"), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// `collect` on a List and `bytes` on Bytes are dropped; a string's
/// `equalSecret` compares the bytes of both sides, the other side wrapped
/// where it is more than a name with its calls.
#[test]
fn lsc_fix_drops_a_call_that_gives_the_receiver_and_writes_equal_secret_on_bytes() {
    let source = "fn main[log]():
  xs = [\"a\", \"b\"].map(s => s.upper()).collect()
  _ <= log.out(xs.join(\"\"))
  _ <= log.out(\"hi\".bytes().bytes().length().text())
  a = \"abc\"
  b = \"abd\"
  _ <= log.out(a.equalSecret(a).text())
  _ <= log.out(a.equalSecret(b).text())
  _ <= log.out(a.equalSecret(\"ab\" + \"c\").text())
  _ <= log.out(a.equalSecret(\"abc\").text())
  zs: List<int | str> = [1, \"a\"]
  _ <= log.out(zs.collect().length().text())
";
    let dir = workspace("drop-secret", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("unknown method `collect` for `List<str>`"), "{said}");
    assert!(said.contains("`lsc fix <file>` makes this edit: `.collect()` is dropped"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():
  xs = [\"a\", \"b\"].map(s => s.upper())
  _ <= log.out(xs.join(\"\"))
  _ <= log.out(\"hi\".bytes().length().text())
  a = \"abc\"
  b = \"abd\"
  _ <= log.out(a.bytes().equalSecret(a.bytes()).text())
  _ <= log.out(a.bytes().equalSecret(b.bytes()).text())
  _ <= log.out(a.bytes().equalSecret((\"ab\" + \"c\").bytes()).text())
  _ <= log.out(a.bytes().equalSecret(\"abc\".bytes()).text())
  zs: List<int | str> = [1, \"a\"]
  _ <= log.out(zs.length().text())
"
    );
    assert_eq!(ran(&dir), "AB\n2\ntrue\nfalse\ntrue\ntrue\n2\n");
}

/// Each name on a receiver of another type, or on a union, is no pair of
/// the table: its error stays, `lsc check` promises no edit and `lsc fix`
/// writes none.
#[test]
fn lsc_fix_leaves_the_new_names_on_another_receiver() {
    for (name, body) in [
        ("fields-on-bytes", "  _ <= log.out(\"a b\".bytes().splitWhitespace().text())"),
        ("base64url-on-str", "  _ <= log.out(\"ab\".base64url())"),
        ("collect-on-set", "  _ <= log.out(Set([\"a\"]).collect().text())"),
        ("bytes-on-list", "  _ <= log.out(\"a\".chars().bytes().text())"),
        ("reverse-on-str", "  _ <= log.out(\"ab\".reverse())"),
        ("reverse-on-set", "  _ <= log.out(Set([\"a\"]).reverse().text())"),
        ("truncate-on-int", "  n = 3\n  _ <= log.out(n.truncate().text())"),
        ("equal-secret-on-int", "  n = 3\n  _ <= log.out(n.equalSecret(n).text())"),
        ("union", "  s: str | null = \"a b\"\n  _ <= log.out(s.splitWhitespace().text())"),
    ] {
        let source = format!("fn main[log]():\n{body}\n");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(said.contains("unknown method `"), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("foreign-method-names"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// `reverse` reverses in place where it comes from, so it is renamed only
/// where the result is used: a binding's right side,
/// `return`, a call's argument or a list's item (on a line of its own too,
/// where `now xs = ...` would not parse), a labelled argument, a closure's
/// body and an `if` condition. For each, the help promises the edit,
/// `lsc fix` writes `reversed`, and the program runs.
#[test]
fn lsc_fix_renames_a_reverse_only_where_its_result_is_used() {
    let helper = "fn same(v: List<int>) -> List<int>:\n  v\n\nfn count(items: List<int>) -> int:\n  items.length()\n\n";
    let flip = "fn flip(v: List<int>) -> List<int>:\n  return v.reverse()\n\n";
    for (name, head, body, out) in [
        (
            "binding",
            "",
            "  let xs = [1, 2, 3]\n  ys = xs.reverse()\n  _ <= log.out(ys.map(x => x.text()).join(\",\"))\n",
            "3,2,1\n",
        ),
        ("return", flip, "  _ <= log.out(flip([1, 2, 3]).map(x => x.text()).join(\",\"))\n", "3,2,1\n"),
        (
            "arg",
            helper,
            "  let xs = [1, 2, 3]\n  ys = same(xs.reverse())\n  _ <= log.out(ys.map(x => x.text()).join(\",\"))\n",
            "3,2,1\n",
        ),
        (
            "arg-lines",
            helper,
            "  let xs = [1, 2, 3]\n  ys = same(\n    xs.reverse()\n  )\n  _ <= log.out(ys.map(x => x.text()).join(\",\"))\n",
            "3,2,1\n",
        ),
        (
            "list-item",
            "",
            "  let xs = [1, 2, 3]\n  ys = [\n    xs.reverse()\n  ]\n  _ <= log.out(ys.length().text())\n",
            "1\n",
        ),
        (
            "closure",
            "",
            "  rows = [[1, 2], [3, 4]]\n  out = rows.map(r => r.reverse())\n  _ <= log.out(out.map(r => r.map(x => x.text()).join(\"\")).join(\",\"))\n",
            "21,43\n",
        ),
        (
            "if-head",
            "",
            "  let xs = [1, 2]\n  ys = [2, 1]\n  if xs.reverse() == ys:\n    _ <= log.out(\"same\")\n",
            "same\n",
        ),
        (
            "labelled",
            helper,
            "  let xs = [1, 2, 3]\n  _ <= log.out(count(items: xs.reverse()).text())\n",
            "3\n",
        ),
    ] {
        let source = format!("{head}fn main[log]():\n{body}");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(said.contains("unknown method `reverse` for `List<int>`"), "{name}: {said}");
        assert!(
            said.contains("`lsc fix <file>` makes this edit: `xs.reverse()` used as a value"),
            "{name}: {said}"
        );
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert_eq!(
            std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
            source.replace(".reverse()", ".reversed()"),
            "{name}"
        );
        assert_eq!(ran(&dir), out, "{name}");
    }
}

/// Every other place keeps its error, with no promise and no edit, so no
/// reversal is silently skipped: `now xs.reverse()`, a statement head's inline
/// body, an if-expression's branch, a block call's `=>` statement, a wrapped
/// `.reverse()` on the next line, and a call after an operator.
#[test]
fn lsc_fix_leaves_a_reverse_statement_after_now_or_a_head() {
    for (name, body) in [
        ("now", "  let xs = [1, 2, 3]\n  now xs.reverse()\n"),
        ("else", "  let xs = [1, 2, 3]\n  if xs.length() > 5:\n    pass\n  else: xs.reverse()\n"),
        ("if-expression", "  let xs = [1, 2, 3]\n  ys = if xs.length() > 1: xs.reverse() else: xs\n"),
        (
            "block-arrow",
            "  let order = [1, 2, 3]\n  let rounds = [1, 2]\n  rounds.each(): r => order.reverse()\n",
        ),
        ("wrapped", "  let xs = [1, 2, 3]\n  _ <= log.out(xs\n    .reverse().length().text())\n"),
        ("after-and", "  let xs = [1, 2, 3]\n  ok = true and xs.reverse().length() > 0\n"),
    ] {
        let source = format!("fn main[log]():\n{body}  _ <= log.out(\"done\")\n");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert_eq!(
            std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
            source,
            "{name}: {}",
            text(&fix.stderr)
        );
    }
}

/// A `reverse` statement that ends its block may be the block's value:
/// a function's last line, an if-expression's indented
/// branch. It keeps its error, with no promise and no edit; the same
/// statement mid-block is still written `now xs = xs.reversed()`.
#[test]
fn lsc_fix_leaves_a_reverse_that_ends_its_block() {
    for (name, source) in [
        (
            "function-last",
            "fn flip(v: List<int>) -> List<int>:\n  let xs = v\n  xs.reverse()\n\nfn main[log]():\n  _ <= log.out(flip([1, 2]).length().text())\n",
        ),
        (
            "if-branch",
            "fn main[log]():\n  let xs = [1, 2, 3]\n  ys = if xs.length() > 1:\n    xs.reverse()\n  else:\n    xs\n  _ <= log.out(ys.length().text())\n",
        ),
    ] {
        let dir = workspace(name, source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{name}: {said}");
        assert!(said.contains("unknown method `reverse` for `List<int>`"), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert_eq!(
            std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
            source,
            "{name}: {}",
            text(&fix.stderr)
        );
    }
    let mid = "fn flip(v: List<int>) -> List<int>:\n  let xs = v\n  xs.reverse()\n  xs\n\nfn main[log]():\n  _ <= log.out(flip([1, 2]).map(x => x.text()).join(\",\"))\n";
    let dir = workspace("mid-block", mid);
    let check = lsc(&dir, &["check", "main.lsc"]);
    assert!(text(&check.stderr).contains("`lsc fix <file>` makes this edit"), "{}", text(&check.stderr));
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        mid.replace("  xs.reverse()\n", "  now xs = xs.reversed()\n")
    );
    assert_eq!(ran(&dir), "2,1\n");
}

/// A string's `isLetter`, `isAlpha`, `isDigit` and `isDecimalDigit`
/// (Python's `isalpha` and `isdigit`, Kotlin's and Java's character tests)
/// are the code-point methods over every code point of a non-empty string:
/// the empty string is false, as in Python. The program built after the fix prints what the
/// source language would. `cp` is taken by a loop's name, so the closures'
/// parameters are `cp2` to `cp10`, one new name per fix (LightScript has no
/// shadowing).
#[test]
fn lsc_fix_writes_a_strings_character_tests_as_every_code_point_of_a_non_empty_string() {
    let source = "fn allLetters(w: str) -> bool:
  return w.isLetter()

fn main[log]():
  word = \"héllo\"
  empty = \"\"
  digits = \"123\"
  mixed = \"ab1\"
  ok = empty.isAlpha()
  _ <= log.out(f'${allLetters(word).text()} ${allLetters(mixed).text()} ${ok.text()}')
  if digits.isDigit():
    _ <= log.out(\"digits\")
  if not empty.isDigit():
    _ <= log.out(\"empty is not digits\")
  if empty.isDecimalDigit():
    _ <= log.out(\"empty is decimal\")
  elif digits.isDecimalDigit():
    _ <= log.out(\"digits are decimal\")
  for cp in \"a1\".chars():
    _ <= log.out(cp.isLetter().text())
  _ <= log.out((mixed.isDigit() or digits.isAlpha()).text())
";
    let dir = workspace("code-points", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(
        said.contains("unknown method `isLetter` for `String`")
            || said.contains("unknown method `isLetter` for `str`"),
        "{said}"
    );
    assert!(
        said.contains("`lsc fix <file>` makes this edit where the receiver is a name and the result is used"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    // Each fix names its closure's parameter anew: `cp` is a loop's name, and the
    // ones written before are in the file too.
    let all = |name: &str, class: &str, n: u32| {
        format!("{name}.length() > 0 and {name}.codePoints().all(cp{n} => cp{n}.{class}())")
    };
    let expected = format!(
        "fn allLetters(w: str) -> bool:
  return {w}

fn main[log]():
  word = \"héllo\"
  empty = \"\"
  digits = \"123\"
  mixed = \"ab1\"
  ok = {empty_alpha}
  _ <= log.out(f'${{allLetters(word).text()}} ${{allLetters(mixed).text()}} ${{ok.text()}}')
  if {digits_digit}:
    _ <= log.out(\"digits\")
  if not ({empty_digit}):
    _ <= log.out(\"empty is not digits\")
  if {empty_decimal}:
    _ <= log.out(\"empty is decimal\")
  elif {digits_decimal}:
    _ <= log.out(\"digits are decimal\")
  for cp in \"a1\".chars():
    _ <= log.out(({cp_letter}).text())
  _ <= log.out((({mixed_digit}) or ({digits_alpha})).text())
",
        w = all("w", "isLetter", 2),
        empty_alpha = all("empty", "isLetter", 3),
        digits_digit = all("digits", "isDigit", 4),
        empty_digit = all("empty", "isDigit", 5),
        empty_decimal = all("empty", "isDigit", 6),
        digits_decimal = all("digits", "isDigit", 7),
        cp_letter = all("cp", "isLetter", 8),
        mixed_digit = all("mixed", "isDigit", 9),
        digits_alpha = all("digits", "isLetter", 10),
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected);
    assert_eq!(
        ran(&dir),
        "true false false\ndigits\nempty is not digits\ndigits are decimal\ntrue\nfalse\nfalse\n"
    );
}

/// A string's `isWhitespace` is the code-point method over every code point of
/// a non-empty string (Kotlin's `isWhitespace`, Rust's `is_whitespace`:
/// Unicode White_Space, which includes the no-break space and leaves out
/// U+001F, which Python's `isspace` and Java's `isWhitespace` count).
/// It is written in an `elif` beside `isLetter` and `isDigit` (the case
/// `char-classes` programs have: each fix takes a fresh parameter name) and
/// alone in an `if`; the empty string is false.
#[test]
fn lsc_fix_writes_a_strings_is_whitespace_beside_the_other_character_tests() {
    let source = "fn kind(c: str) -> str:
  if c.isLetter():
    return \"letter\"
  elif c.isDigit():
    return \"digit\"
  elif c.isWhitespace():
    return \"space\"
  else:
    return \"other\"

fn main[log]():
  for c in \"a1 \\t!\".chars():
    _ <= log.out(kind(c))
  blank = \"\"
  nbsp = \"\\u{a0}\"
  sep = \"\\u{1f}\"
  if blank.isWhitespace():
    _ <= log.out(\"empty is space\")
  if nbsp.isWhitespace():
    _ <= log.out(\"no-break space is space\")
  if not sep.isWhitespace():
    _ <= log.out(\"unit separator is not space\")
";
    let dir = workspace("is-whitespace", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("unknown method `isLetter` for"), "{said}");
    assert!(
        said.contains("`lsc fix <file>` makes this edit where the receiver is a name and the result is used"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    // No name in the file is `cp`, so the first fix takes it and each next one the next number.
    let all = |name: &str, class: &str, n: u32| {
        let p = if n == 1 { "cp".to_string() } else { format!("cp{n}") };
        format!("{name}.length() > 0 and {name}.codePoints().all({p} => {p}.{class}())")
    };
    let expected = format!(
        "fn kind(c: str) -> str:
  if {letter}:
    return \"letter\"
  elif {digit}:
    return \"digit\"
  elif {space}:
    return \"space\"
  else:
    return \"other\"

fn main[log]():
  for c in \"a1 \\t!\".chars():
    _ <= log.out(kind(c))
  blank = \"\"
  nbsp = \"\\u{{a0}}\"
  sep = \"\\u{{1f}}\"
  if {blank}:
    _ <= log.out(\"empty is space\")
  if {nbsp}:
    _ <= log.out(\"no-break space is space\")
  if not ({sep}):
    _ <= log.out(\"unit separator is not space\")
",
        letter = all("c", "isLetter", 1),
        digit = all("c", "isDigit", 2),
        space = all("c", "isWhitespace", 3),
        blank = all("blank", "isWhitespace", 4),
        nbsp = all("nbsp", "isWhitespace", 5),
        sep = all("sep", "isWhitespace", 6),
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected);
    assert_eq!(
        ran(&dir),
        "letter\ndigit\nspace\nspace\nother\nno-break space is space\nunit separator is not space\n"
    );
}

/// `padStart` and `padLeft` of a string, with an integer-literal width and
/// a fill of one UTF-16 unit (a space left out), are the fill written out over
/// UTF-16 units, which is JavaScript's `padStart`: a negative number's `-`
/// is padded too (`"00-5"`), the empty string is all fill, a short width
/// changes nothing. The receiver is a name with `.text()` calls, written
/// twice, in a `${...}` or outside one.
#[test]
fn lsc_fix_writes_pad_start_and_pad_left_as_the_fill_in_front() {
    let source = "struct Clock:
  cents: int

fn two(n: int) -> str:
  return n.text().padStart(2, \"0\")

fn main[log]():
  cents = 5
  label = \"7\"
  neg = -5
  empty = \"\"
  c = Clock(cents: 9)
  _ <= log.out(f'1.${cents.text().padStart(2, \"0\")}')
  _ <= log.out(f'[${label.padLeft(3)}]')
  _ <= log.out(f'${c.cents.text().padStart(3, \"x\")}')
  _ <= log.out(two(-5))
  _ <= log.out(label.padStart(1, \"0\"))
  _ <= log.out(neg.text().padStart(4, \"0\"))
  _ <= log.out(label.padStart(0, \"0\"))
  _ <= log.out(empty.padStart(2, \"0\"))
";
    let dir = workspace("pad", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(
        said.contains("unknown method `padStart` for `String`")
            || said.contains("unknown method `padStart` for `str`"),
        "{said}"
    );
    assert!(
        said.contains("`lsc fix <file>` makes this edit where the receiver is a name, with `.text()` calls"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let expected = "struct Clock:
  cents: int

fn two(n: int) -> str:
  return \"0\".repeat(2 - n.text().utf16Count()) + n.text()

fn main[log]():
  cents = 5
  label = \"7\"
  neg = -5
  empty = \"\"
  c = Clock(cents: 9)
  _ <= log.out(f'1.${(\"0\".repeat(2 - cents.text().utf16Count()) + cents.text())}')
  _ <= log.out(f'[${(\" \".repeat(3 - label.utf16Count()) + label)}]')
  _ <= log.out(f'${(\"x\".repeat(3 - c.cents.text().utf16Count()) + c.cents.text())}')
  _ <= log.out(two(-5))
  _ <= log.out((\"0\".repeat(1 - label.utf16Count()) + label))
  _ <= log.out((\"0\".repeat(4 - neg.text().utf16Count()) + neg.text()))
  _ <= log.out((\"0\".repeat(0 - label.utf16Count()) + label))
  _ <= log.out((\"0\".repeat(2 - empty.utf16Count()) + empty))
";
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected);
    assert_eq!(ran(&dir), "1.05\n[  7]\nxx9\n-5\n7\n00-5\n7\n00\n");
}

/// The string shapes are left, with their error, no promise and no edit, where
/// the rewrite would not mean the same: a call whose result is dropped (a
/// statement, an inline body, a block's last line, a block call's `=>`), a
/// receiver that is not a name with fields and `.text()` calls (it would run
/// twice), a width that is not a literal, a fill of two characters, one
/// outside the Basic Multilingual Plane or a name, three arguments,
/// `isWhitespace` as a statement or after `?.`, `isDecimalDigit` after `?.`, a union, a List or a Bytes
/// receiver. Each case names the method it calls, and the check's error must
/// name it: a source that fails for another reason does not pass.
#[test]
fn lsc_fix_leaves_the_string_shapes_it_cannot_write() {
    for (name, method, head, body) in [
        ("statement", "isLetter", "", "  w = \"ab\"\n  w.isLetter()\n  _ <= log.out(\"x\")\n"),
        (
            "inline-body",
            "isDigit",
            "",
            "  w = \"ab\"\n  if w.length() > 1: w.isDigit()\n  _ <= log.out(\"x\")\n",
        ),
        (
            "block-last",
            "isAlpha",
            "fn last(w: str) -> bool:\n  w.isAlpha()\n\n",
            "  _ <= log.out(last(\"a\").text())\n",
        ),
        ("pad-statement", "padStart", "", "  w = \"ab\"\n  w.padStart(3, \"0\")\n  _ <= log.out(\"x\")\n"),
        (
            "call-receiver",
            "isLetter",
            "fn word() -> str:\n  \"ab\"\n\n",
            "  _ <= log.out(word().isLetter().text())\n",
        ),
        ("trim-receiver", "isLetter", "", "  w = \"ab\"\n  _ <= log.out(w.trim().isLetter().text())\n"),
        ("literal-receiver", "padStart", "", "  _ <= log.out(\"ab\".padStart(3, \"0\"))\n"),
        ("width-name", "padStart", "", "  w = \"ab\"\n  n = 3\n  _ <= log.out(w.padStart(n, \"0\"))\n"),
        ("fill-two", "padStart", "", "  w = \"ab\"\n  _ <= log.out(w.padStart(5, \"01\"))\n"),
        ("fill-astral", "padStart", "", "  w = \"a\"\n  _ <= log.out(w.padStart(3, \"😀\"))\n"),
        (
            "block-arrow",
            "isDigit",
            "",
            "  w = \"1\"\n  [1, 2].each(): r => w.isDigit()\n  _ <= log.out(\"x\")\n",
        ),
        ("fill-name", "padStart", "", "  w = \"ab\"\n  f = \"0\"\n  _ <= log.out(w.padStart(5, f))\n"),
        ("three-arguments", "padStart", "", "  w = \"ab\"\n  _ <= log.out(w.padStart(5, \"0\", 1))\n"),
        (
            "whitespace-statement",
            "isWhitespace",
            "",
            "  w = \" \"\n  w.isWhitespace()\n  _ <= log.out(\"x\")\n",
        ),
        (
            "whitespace-call-receiver",
            "isWhitespace",
            "",
            "  w = \" \"\n  _ <= log.out(w.trim().isWhitespace().text())\n",
        ),
        (
            "whitespace-after-optional",
            "isWhitespace",
            "",
            "  w: str | null = \" \"\n  _ <= log.out((w?.isWhitespace() == true).text())\n",
        ),
        (
            "decimal-statement",
            "isDecimalDigit",
            "",
            "  w = \"1\"\n  w.isDecimalDigit()\n  _ <= log.out(\"x\")\n",
        ),
        (
            "decimal-after-optional",
            "isDecimalDigit",
            "",
            "  w: str | null = \"1\"\n  _ <= log.out((w?.isDecimalDigit() == true).text())\n",
        ),
        ("union", "isLetter", "", "  w: str | null = \"ab\"\n  _ <= log.out(w.isLetter().text())\n"),
        ("list", "isLetter", "", "  w = [\"ab\"]\n  _ <= log.out(w.isLetter().text())\n"),
        ("bytes", "isDigit", "", "  w = \"ab\".bytes()\n  _ <= log.out(w.isDigit().text())\n"),
    ] {
        let source = format!("{head}fn main[log]():\n{body}");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{name}: {said}");
        assert!(said.contains(&format!("unknown method `{method}` for `")), "{name}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{name}: {said}");
        assert!(!said.contains("repairs this error"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert_eq!(
            std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
            source,
            "{name}: {}",
            text(&fix.stderr)
        );
    }
}

/// The help for `isDigit` and `isDecimalDigit` says the test is a decimal digit
/// (Nd): `²`, which Python's `isdigit` accepts, is not one.
#[test]
fn lsc_check_says_a_strings_is_digit_is_a_decimal_digit() {
    for method in ["isDigit", "isDecimalDigit"] {
        let source =
            format!("fn main[log]():\n  w = \"1\"\n  ok = w.{method}()\n  _ <= log.out(ok.text())\n");
        let dir = workspace(method, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(said.contains(&format!("unknown method `{method}`")), "{said}");
        assert!(
            said.contains(
                "`isDigit` here is a decimal digit, Nd: `²`, which Python's `isdigit` accepts, is not one"
            ),
            "{said}"
        );
    }
}

/// Each place `fxResultUsed` allows is written, checks and builds, and the
/// program prints what Python would: a closure's body (a rewrite inside a
/// closure), `while`, `elif`, `==` and `!=`, `and`, a list's items, and a named
/// argument; the parentheses are left off only after `if`, `elif`, `while`,
/// `=` and `return`.
#[test]
fn lsc_fix_writes_the_character_tests_in_each_place_a_result_is_used() {
    let all = |name: &str, class: &str, param: &str| {
        format!("{name}.length() > 0 and {name}.codePoints().all({param} => {param}.{class}())")
    };
    let show = "fn show(flag: bool) -> str:\n  flag.text()\n\n";
    for (name, head, body, after, out) in [
        (
            "closure",
            "",
            "  ok = \"123\".chars().all(c => c.isDigit())\n  _ <= log.out(ok.text())\n",
            format!(
                "  ok = \"123\".chars().all(c => ({}))\n  _ <= log.out(ok.text())\n",
                all("c", "isDigit", "cp")
            ),
            "true\n",
        ),
        (
            "while",
            "",
            "  let w = \"1\"\n  while w.isDigit():\n    _ <= log.out(\"loop\")\n    now w = \"x\"\n",
            format!(
                "  let w = \"1\"\n  while {}:\n    _ <= log.out(\"loop\")\n    now w = \"x\"\n",
                all("w", "isDigit", "cp")
            ),
            "loop\n",
        ),
        (
            "elif",
            "",
            "  w = \"1\"\n  if w.isLetter():\n    _ <= log.out(\"letter\")\n  elif w.isDigit():\n    _ <= log.out(\"digit\")\n",
            format!(
                "  w = \"1\"\n  if {}:\n    _ <= log.out(\"letter\")\n  elif {}:\n    _ <= log.out(\"digit\")\n",
                all("w", "isLetter", "cp"),
                all("w", "isDigit", "cp2")
            ),
            "digit\n",
        ),
        (
            "equal",
            "",
            "  w = \"1\"\n  a = true == w.isDigit()\n  b = false != w.isDigit()\n  _ <= log.out(f'${a.text()} ${b.text()}')\n",
            format!(
                "  w = \"1\"\n  a = true == ({})\n  b = false != ({})\n  _ <= log.out(f'${{a.text()}} ${{b.text()}}')\n",
                all("w", "isDigit", "cp"),
                all("w", "isDigit", "cp2")
            ),
            "true true\n",
        ),
        (
            "and",
            "",
            "  w = \"1\"\n  n = 3\n  ok = n > 0 and w.isDigit()\n  _ <= log.out(ok.text())\n",
            format!(
                "  w = \"1\"\n  n = 3\n  ok = n > 0 and ({})\n  _ <= log.out(ok.text())\n",
                all("w", "isDigit", "cp")
            ),
            "true\n",
        ),
        (
            "list-items",
            "",
            "  w = \"1\"\n  xs = [w.isDigit(), w.isLetter()]\n  _ <= log.out(xs.map(x => x.text()).join(\",\"))\n",
            format!(
                "  w = \"1\"\n  xs = [({}), ({})]\n  _ <= log.out(xs.map(x => x.text()).join(\",\"))\n",
                all("w", "isDigit", "cp"),
                all("w", "isLetter", "cp2")
            ),
            "true,false\n",
        ),
        (
            "named-argument",
            show,
            "  w = \"1\"\n  _ <= log.out(show(flag: w.isDigit()))\n",
            format!("  w = \"1\"\n  _ <= log.out(show(flag: ({})))\n", all("w", "isDigit", "cp")),
            "true\n",
        ),
    ] {
        let source = format!("{head}fn main[log]():\n{body}");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr);
        assert!(
            said.contains("`lsc fix <file>` makes this edit where the receiver is a name"),
            "{name}: {said}"
        );
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert_eq!(
            std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
            format!("{head}fn main[log]():\n{after}"),
            "{name}"
        );
        assert_eq!(ran(&dir), out, "{name}");
    }
}
