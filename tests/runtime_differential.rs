//! The runtime units' differential corpus (docs/runtime-in-lightscript.md,
//! section 3). Each program in `tests/runtime-corpus/` drives a runtime
//! unit's exported functions through the language, and its `.out` file is
//! what the program printed when the C file the unit replaced still ran
//! (origin/main's lsc, before the deletion). This lsc's build must print
//! the same bytes, so the comparison with the C outlives the C.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn corpus(name: &str) {
    corpus_with(name, &[]);
}

/// `corpus`, with `flags` for `lsc build`, the same ones the C build took.
fn corpus_with(name: &str, flags: &[&str]) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/runtime-corpus");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runtime-differential");
    std::fs::create_dir_all(&dir).unwrap();
    let executable = dir.join(name);
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(root.join(format!("{name}.lsc")))
        .args(flags)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    let output = Command::new(&executable).output().unwrap();
    assert!(output.status.success(), "{name}: {output:?}");
    let expected = std::fs::read(root.join(format!("{name}.out"))).unwrap();
    if output.stdout != expected {
        let actual = String::from_utf8_lossy(&output.stdout);
        let expected = String::from_utf8_lossy(&expected);
        let line = actual.lines().zip(expected.lines()).position(|(a, e)| a != e);
        panic!(
            "{name}: the output differs from the C runtime's at line {}: {:?} where it printed {:?}",
            line.map_or(actual.lines().count().min(expected.lines().count()), |n| n + 1),
            line.and_then(|n| actual.lines().nth(n)),
            line.and_then(|n| expected.lines().nth(n)),
        );
    }
}

/// Every text operation over pseudo-random strings of special-case scalars
/// (`runtime/strings.lsc` against `src/runtime-strings.c`).
#[test]
fn string_operations_match_the_c_runtime() {
    corpus("strings");
}

/// Float text of edge values, powers and 200,000 pseudo-random bit
/// patterns, float parsing of random and very long texts, and int128 text
/// (`runtime/numbers.lsc` against `src/runtime-strings.c`'s snprintf and
/// strtod).
#[test]
fn number_text_matches_the_c_runtime() {
    corpus("numbers");
}

/// Float parsing of two 128 MiB texts, whose mantissas of more than 10^8
/// digits an exponent of 10^9 still outweighs: one underflows, one
/// overflows, for float64 and float32 (review 4783 on #102). They need a
/// larger budget than the default 64 MB.
#[test]
fn number_text_past_10_to_the_8_digits_matches_the_c_runtime() {
    corpus_with("numbers-huge", &["--memory", "1_gib"]);
}

/// Map insert, overwrite, remove, get, copy-on-write and `==` sequences
/// over int, text, struct and custom-hashed keys, nested maps, growth to
/// 100,000 entries and removal down to empty (`runtime/maps.lsc` against
/// `src/runtime-maps.c`).
#[test]
fn map_operations_match_the_c_runtime() {
    corpus("maps");
}

/// `float64.fromText` and `float32.fromText` take Clinger's fast path (runtime/
/// numbers.lsc, `fastBits`) for up to 2^53 (2^24) significant value and a
/// power of ten up to 22 (10), and the exact bignum path otherwise. Inputs
/// on both sides of every bound, with fractions and leading zeros, must
/// parse to the bits Rust's correctly rounded parser gives, which reads
/// S2-15's grammar too: digits alone, and a `+` first.
#[test]
fn float_parse_fast_path_rounds_as_rust_does() {
    let mut state: u64 = 0x5eed_f10a_7f00_0001;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    // (text, single)
    let mut cases: Vec<(String, bool)> = Vec::new();
    for (single, top, power) in [(false, 1u64 << 53, 22i64), (true, 1u64 << 24, 10)] {
        for &w in &[1, 9, top - 1, top, top + 1, top + 2, 99_999_999_999_999_999, 9_999_999_999_999_999_999] {
            for e in [-power - 1, -power, -1, 0, 1, power, power + 1] {
                cases.push((format!("{w}e{e}"), single));
            }
        }
        for _ in 0..1500 {
            let bits = 1 + next() % 64;
            let w = next() >> (64 - bits);
            let e = (next() % (2 * power as u64 + 5)) as i64 - power - 2;
            let digits = w.to_string();
            // S2-15: a text of digits alone, and a `+` first, parse too.
            let text = match next() % 5 {
                3 => digits.clone(),
                4 => format!("+{digits}e{e}"),
                0 => format!("{digits}e{e}"),
                1 => {
                    let cut = (next() as usize) % (digits.len() + 1);
                    let (whole, fraction) = digits.split_at(cut);
                    let whole = if whole.is_empty() { "0" } else { whole };
                    let fraction = if fraction.is_empty() { "0" } else { fraction };
                    format!("{whole}.{fraction}e{e}")
                }
                _ => format!("0.000{digits}"),
            };
            cases.push((text, single));
        }
    }
    let mut source = String::from(
        "fn double[log](text: str):\n  v = float64.fromText(text)\n  if v is float64: print(v.bits()) else: print(\"error\")\n\nfn single[log](text: str):\n  v = float32.fromText(text)\n  if v is float32: print(v.bits()) else: print(\"error\")\n\nfn main[log]():\n",
    );
    for (text, single) in &cases {
        source.push_str(&format!("  {}(\"{text}\")\n", if *single { "single" } else { "double" }));
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runtime-differential");
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("float_parse.lsc");
    std::fs::write(&program, source).unwrap();
    let executable = dir.join("float_parse");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&program)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let output = Command::new(&executable).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), cases.len(), "one line per case");
    for ((text, single), line) in cases.iter().zip(lines) {
        let expected = if *single {
            text.parse::<f32>().unwrap().to_bits().to_string()
        } else {
            text.parse::<f64>().unwrap().to_bits().to_string()
        };
        assert_eq!(line, expected, "{} parse of {text}", if *single { "float32" } else { "float64" });
    }
}
