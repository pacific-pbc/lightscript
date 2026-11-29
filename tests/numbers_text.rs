//! S1-08: `T.parse(s, radix: r)` for each integer type, `n.text(radix:,
//! width:, fill:)` and `f.text(decimals:, width:, fill:)`, natively
//! (docs/reference.md, "Integers" and "Floats"). Each program's lines come
//! from Rust (tests/numbers_text_common): `format!` for a float's fixed
//! decimals, and an oracle held to `from_str_radix` for the integers.
//! tests/node_numbers_text.rs runs the same programs on node, so the two
//! targets write the same text, byte for byte.

mod numbers_text_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use numbers_text_common::*;
use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-numbers-text-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds `source` natively with `lsc build --dev`, runs it, and gives its
/// standard output.
fn run_native(name: &str, source: &str) -> String {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "native run of {name}: {}", text(&out.stderr));
    text(&out.stdout)
}

/// `got` is `want`, or the first line where they differ.
fn same_lines(what: &str, got: &str, want: &str) {
    for (index, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "{what}: line {} differs", index + 1);
    }
    assert_eq!(got.lines().count(), want.lines().count(), "{what}: the line counts differ");
    assert_eq!(got, want, "{what}");
}

#[test]
fn every_integer_type_parses_in_every_radix() {
    let (source, expected) = parse_program();
    same_lines("parse", &run_native("parse", &source), &expected);
}

#[test]
fn every_integer_type_writes_in_every_radix_padded() {
    let (source, expected) = int_text_program();
    same_lines("int text", &run_native("int-text", &source), &expected);
}

#[test]
fn floats_write_fixed_decimals_as_rust_does() {
    let (source, expected) = float_text_program();
    same_lines("float text", &run_native("float-text", &source), &expected);
}

#[test]
fn labels_run_in_the_order_written() {
    same_lines("order", &run_native("order", ORDER_PROGRAM), ORDER_EXPECTED);
}

/// A width past the longest String stops the program, as `a + b` past it
/// does, rather than writing a short text.
#[test]
fn a_width_past_the_longest_string_stops_the_program() {
    let dir = fresh("too-wide");
    let src = dir.join("main.lsc");
    std::fs::write(&src, "fn main():\n  print(7.text(width: 3000000000))\n").unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(!out.status.success(), "{}", text(&out.stdout));
    assert!(out.stdout.is_empty(), "{}", text(&out.stdout));
}

/// Each misuse names what to write instead: the error line, then its help.
#[test]
fn misuses_say_what_to_write_instead() {
    let cases: &[(&str, &str, &str)] = &[
        ("int.parse(s, 16)", "`int.parse` requires the `radix:` label: write `int.parse(s, radix: 16)`", ""),
        (
            "uint8.parse(s, 2)",
            "`uint8.parse` requires the `radix:` label: write `uint8.parse(s, radix: 2)`",
            "",
        ),
        ("int.parse(s, base: 16)", "unexpected argument label `base`", "`int.parse(s, radix: 16)`"),
        (
            "int.parse()",
            "`int.parse` takes the text and an optional `radix:`, found 0 arguments",
            "int.parse(s)",
        ),
        ("float64.fromText(s, radix: 16)", "unexpected argument label `radix`", "`int.parse(s, radix: 16)`"),
        ("int.parse(s, radix: 37)", "`radix:` is 2 to 36", "36 is the largest radix"),
        ("int.parse(s, radix: 1)", "`radix:` is 2 to 36", ""),
        (
            "int.parse(s, radix: r)",
            "cannot prove that the value fits in `int in 2..36`",
            "if v >= 2 and v <= 36:",
        ),
        ("n.text(16)", "`text` takes 0 arguments, found 1", "`n.text(radix: 16)`"),
        ("x.text(2)", "`text` takes 0 arguments, found 1", "`f.text(decimals: 2)`"),
        ("n.text(base: 16)", "unexpected argument label `base`: write `radix:`", "n.text(radix: 16"),
        ("n.text(pad: 4)", "unexpected argument label `pad`: write `width:`", ""),
        ("n.text(width: 4, padWith: \"0\")", "unexpected argument label `padWith`: write `fill:`", ""),
        ("x.text(precision: 2)", "unexpected argument label `precision`: write `decimals:`", ""),
        ("x.text(size: 2)", "unexpected argument label `size`: write `width:`", ""),
        ("n.text(color: 2)", "a number's `text` takes `radix:`, `width:`, `fill:` and `decimals:`", ""),
        ("n.text(width: 4, 16)", "a number's `text` takes each value after a label", ""),
        ("n.text(16, width: 4)", "unexpected argument label `width`", "`n.text(radix: 16, width: 4"),
        ("n.text(width: 3, width: 4)", "`width:` is given twice", ""),
        (
            "x.text(radix: 16)",
            "`radix:` formats an integer; a `float64`'s text is decimal",
            "f.bits().text(radix: 16)",
        ),
        (
            "n.text(decimals: 2)",
            "`decimals:` formats a float; an `int` has no fraction digits",
            "n.to(float64, nearest)",
        ),
        ("x.text(decimals: 101)", "`decimals:` is 0 to 100", ""),
        ("x.text(decimals: r)", "cannot prove that the value fits in `int in 0..100`", "v <= 100"),
        (
            "n.text(fill: \"0\")",
            "`fill:` pads to `width:`, which this call leaves out",
            "n.text(width: 4, fill: \"0\")",
        ),
        (
            "n.text(width: 3, fill: \"00\")",
            "`fill:` takes one character in quotes, as `fill: \"0\"`",
            "goes after a `-`",
        ),
        ("n.text(width: 3, fill: s)", "`fill:` takes one character in quotes", ""),
        (
            "s.text(width: 3)",
            "`text` with `width:` formats an integer or a float, not a `str`",
            "takes no arguments",
        ),
        ("m.text(radix: 16)", "formats an integer or a float, not a `int | null`", "(v ?: 0).text(...)"),
        (
            "uint8.parse(s, radix: 16).text(radix: 2)",
            "formats an integer or a float, not a `ParseError | uint8`",
            "pass it up with `v!`, as in `v!.text(...)`, or narrow it first, as in `if v is uint8:`",
        ),
        ("int.text(radix: 2)", "`int` names a type, not a value: call `text` on a number", ""),
    ];
    let dir = fresh("misuses");
    let mut failures = Vec::new();
    for (index, (call, error, help)) in cases.iter().enumerate() {
        let src = dir.join(format!("case{index}.lsc"));
        let source = format!(
            "fn f(n: int, x: float64, s: str, r: int, m: int | null) -> str:\n  f'${{{call}}}'\n\nfn main():\n  print(f(1, 1.5, \"a\", 2, null))\n"
        );
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        let first = stderr.lines().find(|line| line.contains(": error: ")).unwrap_or("");
        let helps: String = stderr.lines().filter(|line| line.trim_start().starts_with("help:")).collect();
        if out.status.success() || !first.contains(error) || !helps.contains(help) {
            failures.push(format!("{call}: want {error:?} with help {help:?}, got:\n{stderr}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
