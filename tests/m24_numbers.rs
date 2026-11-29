//! Shortest round-trip float text and numeric lex errors from the CLI. The
//! fixture, formatting and lexer checks went with the Rust lsc's sources.
#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fmt::Write;
use std::path::PathBuf;
use std::process::Command;

fn run(name: &str, source: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m24-numbers");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.lsc"));
    std::fs::write(&path, source).unwrap();
    let output = Command::new(lsc_test_compiler::path()).args(["run", "--dev"]).arg(&path).output().unwrap();
    assert!(output.status.success(), "{name}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn significant_digits(text: &str) -> usize {
    let mantissa = text.split(['e', 'E']).next().unwrap();
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').trim_end_matches('0').len().max(1)
}

#[test]
fn ten_thousand_patterns_per_float_width_print_shortest_round_trip() {
    const COUNT: usize = 10_000;
    let mut source = String::from("fn main[log]():\n");
    // Exercise the exact decimal/exponent boundaries, subnormal endpoints, and signed zero.
    let edges64 = [
        0.0_f64,
        -0.0,
        1e-6,
        1e-7,
        1e20,
        1e21,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let edges32 = [
        0.0_f32,
        -0.0,
        0.1,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for n in edges64 {
        writeln!(source, "  print(float64.fromBits({}))", n.to_bits()).unwrap();
    }
    for n in edges32 {
        writeln!(source, "  print(float32.fromBits({}))", n.to_bits()).unwrap();
    }
    source.push_str("  let state: uint64 = 5573589319906701683\n  let index = 0\n  while index < 10000:\n    now state = state.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)\n    print(float64.fromBits(state))\n    print(float32.fromBits(state.to(uint32, wrap)))\n    now index = index + 1\n");
    let output = run("round-trip", &source);
    let mut lines = output.lines();
    let check64 = |line: &str, n: f64| {
        let parsed: f64 = line.parse().unwrap();
        if n.is_nan() {
            assert_eq!(line, "NaN");
            assert!(parsed.is_nan());
        } else {
            assert_eq!(parsed.to_bits(), n.to_bits(), "f64 {n:?}: {line}");
        }
        if n.is_finite() {
            assert!(significant_digits(line) <= significant_digits(&n.to_string()), "f64 {n:?}: {line}");
        }
    };
    let check32 = |line: &str, n: f32| {
        let parsed: f32 = line.parse().unwrap();
        if n.is_nan() {
            assert_eq!(line, "NaN");
            assert!(parsed.is_nan());
        } else {
            assert_eq!(parsed.to_bits(), n.to_bits(), "f32 {n:?}: {line}");
        }
        if n.is_finite() {
            assert!(significant_digits(line) <= significant_digits(&n.to_string()), "f32 {n:?}: {line}");
        }
    };
    for n in edges64 {
        check64(lines.next().unwrap(), n);
    }
    for n in edges32 {
        check32(lines.next().unwrap(), n);
    }
    let mut state = 5573589319906701683_u64;
    for _ in 0..COUNT {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        check64(lines.next().unwrap(), f64::from_bits(state));
        check32(lines.next().unwrap(), f32::from_bits(state as u32));
    }
    assert!(lines.next().is_none());
}

#[test]
fn cli_reports_numeric_lex_errors_without_panicking() {
    for name in ["m24-float-exponent", "m24-float-separator", "m24-float-unit", "m24-trailing-dot"] {
        let path = format!("tests/errors/{name}.lsc");
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = source.lines().find_map(|line| comments::directive(line, " error: ")).unwrap();
        let output = Command::new(lsc_test_compiler::path()).args(["check", &path]).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(expected), "{name}: {error}");
        assert!(!error.contains("panicked"), "{name}: {error}");
    }
}
