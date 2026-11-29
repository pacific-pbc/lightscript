//! `lsc fix`'s `struct-used-as-error` rule (compiler/lsc2/fix_struct_error.lsc):
//! a plain `struct S` that the program returns in a union with its successes,
//! builds with `return S(...)` and takes with `!`, `catch` or `is S` is written
//! `error struct S` before the check's repairs, so `needless-bang` finds its
//! bangs needed (the inventory-diff rows).
//! Each other use of the struct keeps it as written: a refusal beside a fixed
//! control for each.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs in)
/// holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("struct-used-as-error-fix")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn lsc(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).current_dir(directory).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

/// `lsc fix main.lsc` on `source`: the text it wrote and what it said.
fn fixed(name: &str, source: &str) -> (PathBuf, String, String) {
    let directory = project(name, source);
    let said = text(&lsc(&directory, &["fix", "main.lsc"]));
    let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    (directory, written, said)
}

/// The shape of the inventory-diff rows (f01, f02): a struct named
/// as a built-in error, returned beside a tuple, `!`ed in a function whose
/// return type lacks it, tested with `is` in another, and its fields read.
const INVENTORY: &str = "struct ParseError:
  message: str

fn parseLine(line: str) -> (str, int) | ParseError:
  words = line.fields()
  if words.length() != 2:
    return ParseError(message: f'expected 2 words, got ${words.length()}')
  sku = words[0]
  qtyStr = words[1]
  qty = int.parse(qtyStr)
  if qty is ParseError:
    return ParseError(message: f'invalid quantity \"${qtyStr}\"')
  return (sku, qty!)

fn load(lines: List<str>) -> Map<str, int>:
  mut result = Map<str, int>()
  for line in lines:
    parsed <= parseLine(line)
    parsed!
    sku, qty = parsed!
    now result[sku] = qty
  result

fn main[log]():
  for line in [\"a 1\", \"b x\", \"c\"]:
    parsed <= parseLine(line)
    if parsed is ParseError:
      _ <= log.out(f'bad: ${parsed.message}')
      continue
    sku, qty = parsed!
    _ <= log.out(f'${sku}=${qty}')
";

/// The inventory shape: the struct is an error struct, renamed as the
/// built-in name asks (`MyParseError`), the bangs of `load` are kept (the
/// order: this rule runs before `needless-bang`), the tuple parts are bound
/// from the narrowed value, `int.parse`'s own `ParseError` test stays the
/// built-in's, and the program builds and runs.
#[test]
fn the_inventory_shape_is_fixed_and_runs() {
    let (directory, written, said) = fixed("inventory", INVENTORY);
    assert!(said.contains("struct-used-as-error at 1 place"), "{said}");
    assert!(written.starts_with("error struct MyParseError:\n  message: str\n"), "{written}\n{said}");
    assert!(written.contains("-> (str, int) | MyParseError:"), "{written}");
    assert!(written.contains("  if qty is ParseError:"), "int.parse's test stays built in:\n{written}");
    // The order: `needless-bang` left both bangs on `load`'s `parsed`.
    assert!(written.contains("    parsed!\n    (sku, qty) = parsed!\n"), "{written}");
    // A caller whose return type lacked the error took it from the existing
    // declaration repair, not from this rule.
    assert!(written.contains("fn load(lines: List<str>) -> Map<str, int> | MyParseError:"), "{written}");
    let ran = lsc(&directory, &["run", "--dev", "main.lsc"]);
    assert!(ran.status.success(), "{}", text(&ran));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "a=1\nbad: invalid quantity \"x\"\nbad: expected 2 words, got 1\n",
        "{}",
        text(&ran)
    );
}

/// The order test: with `needless-bang` in the same run, a plain struct
/// whose bangs the check calls needless today keeps them once it is an error
/// struct. The refused twin, which this rule leaves plain, loses them.
#[test]
fn the_bangs_stay_when_the_struct_becomes_an_error() {
    let base = "struct Bad:
  why: str

fn parse(s: str) -> int | Bad:
  if s == \"x\": return Bad(why: s)
  7

fn twice(s: str) -> int | Bad:
  v = parse(s)!
  v.add(v, saturate)

fn main():
  print(twice(\"a\") catch -1)
  print(twice(\"x\") catch -1)
";
    let (directory, written, said) = fixed("order", base);
    assert!(written.starts_with("error struct Bad:\n"), "{written}\n{said}");
    assert!(written.contains("  v = parse(s)!\n"), "{written}");
    assert!(written.contains("print(twice(\"x\") catch -1)"), "{written}");
    let ran = lsc(&directory, &["run", "--dev", "main.lsc"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "14\n-1\n", "{}", text(&ran));
    // Refused (the struct is also listed), the same bangs are the check's
    // needless ones and go, so the struct stays plain.
    let listed =
        base.replace("fn main():\n", "fn main():\n  bad = [Bad(why: \"q\")]\n  print(bad.length())\n");
    let (_, kept, said) = fixed("order-refused", &listed);
    assert!(kept.starts_with("struct Bad:\n"), "{kept}\n{said}");
    assert!(!kept.contains("  v = parse(s)!\n"), "{kept}");
    assert!(!said.contains("struct-used-as-error"), "{said}");
}

/// The control of each refusal below: the base shape, which is written.
const BASE: &str = "struct Bad:
  why: str

fn parse(s: str) -> int | Bad:
  if s == \"x\": return Bad(why: s)
  7

fn twice(s: str) -> int | Bad:
  v = parse(s)!
  v.add(v, saturate)

fn main():
  print(twice(\"a\") catch -1)
  r = parse(\"x\")
  if r is Bad: print(r.why)
";

/// A use of the struct that the rule does not read as an error's: the base
/// with `from` replaced by `to`, which keeps its struct plain.
const REFUSED: &[(&str, &str, &str)] = &[
    (
        "stored-in-a-variable",
        "  if s == \"x\": return Bad(why: s)\n  7\n",
        "  e = Bad(why: s)\n  if s == \"x\": return e\n  7\n",
    ),
    (
        "passed-as-an-argument",
        "fn main():\n",
        "fn show(b: Bad) -> str: b.why\n\nfn main():\n  print(show(Bad(why: \"q\")))\n",
    ),
    ("put-in-a-list", "fn main():\n", "fn main():\n  bad = [Bad(why: \"q\")]\n  print(bad.length())\n"),
    ("a-field-of-another-struct", "fn main():\n", "struct Wrap:\n  inner: Bad\n\nfn main():\n"),
    (
        "returned-as-a-success",
        "fn main():\n",
        "fn make() -> Bad:\n  Bad(why: \"q\")\n\nfn main():\n  print(make().why)\n",
    ),
    ("beside-another-error", "-> int | Bad:\n  if s", "-> int | Bad | IoError:\n  if s"),
    ("a-call-whose-value-is-used-as-it-is", "fn main():\n", "fn main():\n  print(parse(\"a\"))\n"),
    ("a-name-used-another-way", "  if r is Bad: print(r.why)\n", "  if r is Bad: print(r.why)\n  print(r)\n"),
    (
        "an-interpolated-use",
        "  if r is Bad: print(r.why)\n",
        "  if r is Bad: print(r.why)\n  print(f'${r}')\n",
    ),
];

#[test]
fn the_base_shape_is_written() {
    let (directory, written, said) = fixed("base", BASE);
    assert!(written.starts_with("error struct Bad:\n"), "{written}\n{said}");
    assert!(written.contains("  v = parse(s)!\n"), "{written}");
    let ran = lsc(&directory, &["run", "--dev", "main.lsc"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "14\nx\n", "{}", text(&ran));
}

/// Each refusal beside the written base: the struct is not an error struct,
/// and the fix names no `struct-used-as-error`.
#[test]
fn each_other_use_keeps_the_struct_as_written() {
    let mut failures = Vec::new();
    for (name, from, to) in REFUSED {
        assert!(BASE.contains(from), "{name}: the base has no `{from}`");
        let source = BASE.replacen(from, to, 1);
        let (_, written, said) = fixed(name, &source);
        if !written.starts_with("struct Bad:\n") || said.contains("struct-used-as-error") {
            failures.push(format!("{name}: wrote\n{written}\n{said}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A struct that is built and returned but never taken with `!` or `catch`
/// is a value a program may use as one: a test with `is` alone, and no
/// caller at all, keep it plain.
#[test]
fn a_struct_never_taken_with_a_bang_or_catch_stays() {
    let tested = "struct Bad:
  why: str

fn parse(s: str) -> int | Bad:
  if s == \"x\": return Bad(why: s)
  7

fn main():
  r = parse(\"x\")
  if r is Bad: print(r.why)
";
    let uncalled = "struct Bad:
  why: str

fn parse(s: str) -> int | Bad:
  if s == \"x\": return Bad(why: s)
  7

fn main():
  print(1)
";
    for (name, source) in [("is-only", tested), ("uncalled", uncalled)] {
        let (directory, written, said) = fixed(name, source);
        assert_eq!(written, source, "{name}: {said}");
        assert!(!said.contains("struct-used-as-error"), "{name}: {said}");
        let ran = lsc(&directory, &["run", "--dev", "main.lsc"]);
        assert!(ran.status.success(), "{name}: {}", text(&ran));
    }
}

/// A `pub` struct keeps its struct as written.
#[test]
fn a_pub_struct_stays() {
    let source = BASE.replace("struct Bad:", "pub struct Bad:");
    let (_, written, said) = fixed("pub", &source);
    assert!(written.starts_with("pub struct Bad:\n"), "{written}\n{said}");
    assert!(!said.contains("struct-used-as-error"), "{said}");
}

/// A program of several files of its own keeps its struct: a use in another
/// file is not read.
#[test]
fn a_program_of_several_files_keeps_its_struct() {
    let directory = project("several", BASE);
    // The other file sorts first and is named first, so the program's last
    // own file is main.lsc, whose struct qualifies: only the several-files
    // guard keeps it.
    std::fs::write(directory.join("a.lsc"), "fn other() -> int:\n  1\n").unwrap();
    let said = text(&lsc(&directory, &["fix", "a.lsc", "main.lsc"]));
    let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    assert!(written.starts_with("struct Bad:\n"), "{written}\n{said}");
    assert!(!said.contains("struct-used-as-error"), "{said}");
}

/// A struct with `impl` or with generics is no plain `struct S:`: it keeps
/// its form.
#[test]
fn an_impl_or_generic_struct_stays() {
    let source = "interface Shown:\n  fn show(self) -> str\n\n";
    for (name, from, to) in [
        (
            "impl",
            "struct Bad:\n  why: str\n",
            "struct Bad impl Shown:\n  why: str\n\n  fn show(self) -> str: self.why\n",
        ),
        ("generic", "struct Bad:\n  why: str\n", "struct Bad<T>:\n  why: T\n"),
    ] {
        let program = if name == "impl" {
            format!("{source}{}", BASE.replacen(from, to, 1))
        } else {
            BASE.replacen(from, to, 1)
        };
        let (_, written, said) = fixed(name, &program);
        assert!(!written.contains("error struct"), "{name}: {written}\n{said}");
        assert!(!said.contains("struct-used-as-error"), "{name}: {said}");
    }
}

/// Two plain structs in one union: neither is read as the error, whichever
/// is declared first.
#[test]
fn two_plain_structs_in_one_union_stay() {
    let body = "fn load(s: str) -> Config | ParseError:
  if s == \"x\": return ParseError(why: s)
  return Config(name: s)

fn run(s: str) -> str | ParseError:
  c = load(s)!
  c.name

fn main():
  print(run(\"a\") catch \"none\")
";
    let config = "struct Config:\n  name: str\n\n";
    let error = "struct ParseError:\n  why: str\n\n";
    for (name, head) in
        [("config-first", format!("{config}{error}")), ("error-first", format!("{error}{config}"))]
    {
        let (_, written, said) = fixed(name, &format!("{head}{body}"));
        assert!(!written.contains("error struct"), "{name}: {written}\n{said}");
        assert!(!said.contains("struct-used-as-error"), "{name}: {said}");
    }
}
