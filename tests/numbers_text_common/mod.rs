//! S1-08's programs and their expected output, shared by
//! tests/numbers_text.rs (native) and tests/node_numbers_text.rs (node), so
//! both targets run the same programs and meet the same expectations. Each
//! expectation comes from Rust: `format!("{:.*}", d, x)` for a float's
//! fixed decimals, which rounds the exact binary value half to even, and a
//! small oracle for an integer's radix text and parse, which this file
//! holds to Rust's own `from_str_radix`.
#![allow(dead_code)]

use std::fmt::Write;

/// A small deterministic generator (xorshift64*), so a failure names the
/// same value on every run.
pub struct Draws(u64);

impl Draws {
    pub fn new(seed: u64) -> Draws {
        Draws(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

/// An integer type: its name as a program writes it, its bits and whether
/// it is signed.
#[derive(Clone, Copy)]
pub struct IntType {
    pub name: &'static str,
    pub bits: u32,
    pub signed: bool,
}

impl IntType {
    /// The name the type's errors use: `int64` is `int`.
    pub fn shown(self) -> &'static str {
        if self.name == "int64" { "int" } else { self.name }
    }

    /// The largest magnitude of a negative value, and of any other.
    pub fn limits(self) -> (u128, u128) {
        if self.signed {
            let top = 1u128 << (self.bits - 1);
            (top, top - 1)
        } else {
            (0, if self.bits == 128 { u128::MAX } else { (1u128 << self.bits) - 1 })
        }
    }
}

pub const INT_TYPES: &[IntType] = &[
    IntType { name: "int", bits: 64, signed: true },
    IntType { name: "int8", bits: 8, signed: true },
    IntType { name: "int16", bits: 16, signed: true },
    IntType { name: "int32", bits: 32, signed: true },
    IntType { name: "int64", bits: 64, signed: true },
    IntType { name: "int128", bits: 128, signed: true },
    IntType { name: "uint8", bits: 8, signed: false },
    IntType { name: "uint16", bits: 16, signed: false },
    IntType { name: "uint32", bits: 32, signed: false },
    IntType { name: "uint64", bits: 64, signed: false },
    IntType { name: "uint128", bits: 128, signed: false },
];

pub const RADIXES: &[u32] = &[2, 3, 8, 10, 16, 36];

/// `magnitude` in `radix`, lowercase, after a `-` when `negative` and not
/// zero: what `n.text(radix: r)` writes.
pub fn radix_text(negative: bool, magnitude: u128, radix: u32) -> String {
    let mut digits = Vec::new();
    let mut rest = magnitude;
    loop {
        digits.push(char::from_digit((rest % u128::from(radix)) as u32, radix).unwrap());
        rest /= u128::from(radix);
        if rest == 0 {
            break;
        }
    }
    if negative && magnitude != 0 {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// What `T.parse(s, radix: r)` gives, as `print` shows it: the value, or
/// the `ParseError`. A sign comes first only for a signed type; then one
/// or more digits of the radix, in either case, and nothing else. The text
/// is read left to right, and the first byte that fails names `at`: a byte
/// that is not a digit, or the text's end when it ends too soon, is
/// "invalid"; a digit that takes the value past the type is "out of range".
pub fn parse_oracle(text: &str, radix: u32, ty: IntType) -> String {
    let bytes = text.as_bytes();
    let negative = ty.signed && bytes.first() == Some(&b'-');
    let start = usize::from(ty.signed && matches!(bytes.first(), Some(b'-' | b'+')));
    let (negative_limit, limit) = ty.limits();
    let limit = if negative { negative_limit } else { limit };
    let invalid = |at: usize| format!("ParseError(message: \"invalid {}\", at: {at})", ty.shown());
    if start == bytes.len() {
        return invalid(start);
    }
    let mut magnitude: u128 = 0;
    for (at, b) in bytes.iter().enumerate().skip(start) {
        let Some(digit) = (*b as char).to_digit(radix) else { return invalid(at) };
        let next = magnitude.checked_mul(u128::from(radix)).and_then(|m| m.checked_add(u128::from(digit)));
        match next {
            Some(next) if next <= limit => magnitude = next,
            _ => return format!("ParseError(message: \"{} out of range\", at: {at})", ty.shown()),
        }
    }
    radix_text(negative, magnitude, 10)
}

/// Rust's own parse of `text` as `ty`, where Rust and S1-08 agree: the
/// value's decimal text, or None for an error. Rust takes a `+` before an
/// unsigned value, which S1-08 refuses, so the caller leaves such text out.
pub fn rust_parse(text: &str, radix: u32, ty: IntType) -> Option<String> {
    match (ty.signed, ty.bits) {
        (true, 8) => i8::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (true, 16) => i16::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (true, 32) => i32::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (true, 64) => i64::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (true, _) => i128::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (false, 8) => u8::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (false, 16) => u16::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (false, 32) => u32::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (false, 64) => u64::from_str_radix(text, radix).ok().map(|v| v.to_string()),
        (false, _) => u128::from_str_radix(text, radix).ok().map(|v| v.to_string()),
    }
}

/// Values of `ty` to write and read back: each end, each end past by one,
/// small values, and draws, as (negative, magnitude).
pub fn int_values(ty: IntType, draws: &mut Draws) -> Vec<(bool, u128)> {
    let (negative_limit, limit) = ty.limits();
    let mut values = vec![(false, 0), (false, 1), (false, 7), (false, limit), (false, limit - 1)];
    if ty.signed {
        values.extend([(true, 1), (true, negative_limit), (true, negative_limit - 1)]);
    }
    for _ in 0..6 {
        let raw = (u128::from(draws.next()) << 64 | u128::from(draws.next())) >> (128 - ty.bits);
        let raw = raw >> (draws.next() % u64::from(ty.bits)) as u32;
        let negative = ty.signed && draws.next().is_multiple_of(2);
        values.push((negative, raw.min(if negative { negative_limit } else { limit })));
    }
    values
}

/// The texts `ty`'s parse reads in `radix`: each of `int_values`, the ends
/// past by one, the text in capitals and with a sign, and text that is not
/// a number at all.
pub fn parse_texts(ty: IntType, radix: u32, draws: &mut Draws) -> Vec<String> {
    let (negative_limit, limit) = ty.limits();
    let mut texts = Vec::new();
    for (negative, magnitude) in int_values(ty, draws) {
        texts.push(radix_text(negative, magnitude, radix));
    }
    if let Some(past) = limit.checked_add(1) {
        texts.push(radix_text(false, past, radix));
    }
    texts.push(radix_text(false, limit, radix) + "0");
    texts.push(format!("-{}", radix_text(false, negative_limit + 1, radix)));
    texts.push(radix_text(false, limit, radix).to_uppercase());
    texts.push(format!("+{}", radix_text(false, limit / 3, radix)));
    texts.push(format!("-{}", radix_text(false, 1, radix)));
    texts.push(format!("-{}", radix_text(false, 0, radix)));
    texts.push(format!("00{}", radix_text(false, limit / 5, radix)));
    texts.push(format!("{}x", radix_text(false, limit, radix)));
    let past_digit = char::from_digit(radix - 1, radix).unwrap();
    texts.push(format!("{past_digit}{past_digit}{past_digit}"));
    for bad in [
        "", "-", "+", " 1", "1 ", "1_0", "--1", "+-1", "0x1", "1.0", "\u{663}", "z", "Z", "/", ":", "@", "[",
        "`", "{",
    ] {
        texts.push(bad.to_string());
    }
    texts
}

/// A String literal of `text`, which holds no `"`, `\` or `$`.
pub fn literal(text: &str) -> String {
    assert!(!text.contains(['"', '\\', '$']), "{text:?}");
    format!("\"{text}\"")
}

/// `items` as a List literal, one per line, each after a comma, which a
/// line that starts with `-` needs.
fn list(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    format!("[\n    {}\n  ]", items.join(",\n    "))
}

/// The radixes as a List the checker knows are in 2..36.
fn radix_list() -> String {
    format!(
        "radixes: List<int in 2..36> = [{}]",
        RADIXES.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
    )
}

/// A program that parses each of `parse_texts` of each of `INT_TYPES`, in
/// each of `RADIXES` known only at run time, then in decimal with no
/// `radix:` and with a literal `radix: 16`; and the lines it must print.
pub fn parse_program() -> (String, String) {
    let mut draws = Draws::new(0x5108);
    let mut source = String::new();
    let mut expected = String::new();
    let mut calls = String::new();
    for ty in INT_TYPES {
        let name = ty.name;
        let mut texts: Vec<String> = Vec::new();
        for radix in RADIXES {
            for text in parse_texts(*ty, *radix, &mut draws) {
                if !texts.contains(&text) {
                    texts.push(text);
                }
            }
        }
        writeln!(
            source,
            "fn {name}Texts(texts: List<str>):\n  {}\n  for r in radixes:\n    for s in texts:\n      print({name}.parse(s, radix: r))\n  for s in texts:\n    print({name}.parse(s))\n    print({name}.parse(s, radix: 16))\n",
            radix_list()
        )
        .unwrap();
        writeln!(calls, "  {name}Texts({})", list(texts.iter().map(|t| literal(t)))).unwrap();
        let mut want = |text: &str, radix: u32| {
            let got = parse_oracle(text, radix, *ty);
            // Rust agrees, but for a `+` before an unsigned value.
            if ty.signed || !text.starts_with('+') {
                let ours = (!got.starts_with("ParseError")).then(|| got.clone());
                assert_eq!(ours, rust_parse(text, radix, *ty), "{name} {text:?} in radix {radix}");
            }
            writeln!(expected, "{got}").unwrap();
        };
        for radix in RADIXES {
            for text in &texts {
                want(text, *radix);
            }
        }
        for text in &texts {
            want(text, 10);
            want(text, 16);
        }
    }
    (format!("{source}fn main():\n{calls}"), expected)
}

/// `text` padded on the left with `fill` to `width` code points; a fill of
/// `0` goes after a leading `-`.
pub fn padded(text: &str, width: i64, fill: char) -> String {
    let count = text.chars().count() as i64;
    if width <= count {
        return text.to_string();
    }
    let pad: String = std::iter::repeat_n(fill, (width - count) as usize).collect();
    match text.strip_prefix('-') {
        Some(rest) if fill == '0' => format!("-{pad}{rest}"),
        _ => format!("{pad}{text}"),
    }
}

/// The fills the programs pad with: a space, `0`, `*`, and a code point of
/// two, three and four UTF-8 bytes.
pub const FILLS: &[char] = &[' ', '0', '*', 'é', '\u{2007}', '\u{1f600}'];

/// A program that writes each of `int_values` of each type: plainly, in
/// each of `RADIXES`, the radix a literal and one known only at run time,
/// and in hex padded to widths around its length with each of `FILLS`;
/// and the lines it must print.
pub fn int_text_program() -> (String, String) {
    let mut draws = Draws::new(0x7e47);
    let mut source = String::new();
    let mut expected = String::new();
    let mut calls = String::new();
    for ty in INT_TYPES {
        let name = ty.name;
        let mut body = format!(
            "fn {name}Texts(values: List<{name}>):\n  {}\n  for v in values:\n    print(v.text())\n    for r in radixes:\n      print(v.text(radix: r))\n",
            radix_list()
        );
        for radix in RADIXES {
            writeln!(body, "    print(v.text(radix: {radix}))").unwrap();
        }
        body.push_str("    hex = v.text(radix: 16).length()\n");
        for (k, fill) in FILLS.iter().enumerate() {
            // One narrower, as wide, and wider by one.
            let width = match k % 3 {
                0 => "hex - 1",
                1 => "hex",
                _ => "hex + 1",
            };
            if *fill == ' ' {
                writeln!(body, "    print(v.text(radix: 16, width: {width}))").unwrap();
            } else {
                writeln!(
                    body,
                    "    print(v.text(width: {width}, fill: {}, radix: 16))",
                    literal(&fill.to_string())
                )
                .unwrap();
            }
        }
        body.push_str(
            "    print(v.text(width: v.text().length() + 3, fill: \"0\"))\n    print(v.text(width: -1))\n",
        );
        writeln!(source, "{body}").unwrap();
        let values = int_values(*ty, &mut draws);
        writeln!(calls, "  {name}Texts({})", list(values.iter().map(|(n, m)| radix_text(*n, *m, 10))))
            .unwrap();
        for (negative, magnitude) in values {
            let decimal = radix_text(negative, magnitude, 10);
            writeln!(expected, "{decimal}").unwrap();
            for _ in 0..2 {
                for radix in RADIXES {
                    writeln!(expected, "{}", radix_text(negative, magnitude, *radix)).unwrap();
                }
            }
            let hex = radix_text(negative, magnitude, 16);
            for (k, fill) in FILLS.iter().enumerate() {
                let width = hex.len() as i64 - 1 + (k % 3) as i64;
                writeln!(expected, "{}", padded(&hex, width, *fill)).unwrap();
            }
            writeln!(expected, "{}", padded(&decimal, decimal.len() as i64 + 3, '0')).unwrap();
            writeln!(expected, "{decimal}").unwrap();
        }
    }
    (format!("{source}fn main():\n{calls}"), expected)
}

/// Floats to write with fixed decimals: zeros, ties at each place, values
/// just either side of a tie, the ends of the range, subnormals, the
/// infinities and NaN, and draws over every exponent.
pub fn float_values() -> Vec<f64> {
    let mut values = vec![
        0.0,
        -0.0,
        0.5,
        1.5,
        2.5,
        -2.5,
        0.125,
        0.375,
        -0.375,
        1.005,
        2.675,
        0.045,
        1e-7,
        123.456,
        9.995,
        99.5,
        999_999.5,
        1e15 + 0.5,
        4_503_599_627_370_495.5,
        9_007_199_254_740_993.0,
        1e21,
        1e22,
        1.7976931348623157e308,
        f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        2.225073858507201e-308,
        0.1,
        0.2,
        0.3,
        1.0 / 3.0,
        2.0 / 3.0,
        std::f64::consts::PI,
        std::f64::consts::E,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
    ];
    let mut draws = Draws::new(0xf10a7);
    for _ in 0..200 {
        values.push(f64::from_bits(draws.next()));
    }
    // Values with few digits, which land on or near ties.
    for _ in 0..100 {
        let digits = (draws.next() % 2_000_001) as f64 - 1_000_000.0;
        let scale = 10f64.powi((draws.next() % 9) as i32);
        values.push(digits / scale);
        values.push((digits + 0.5) / scale);
    }
    values
}

/// The decimals each float is written with.
pub const DECIMALS: &[usize] = &[0, 1, 2, 3, 5, 10, 17, 20, 40, 100];

/// A program that writes each of `float_values`, as a float64 and as a
/// float32, with each of `DECIMALS` known only at run time, then with a
/// literal count, padded with `0` and with a space; and the lines it must
/// print. Rust's `format!` is the oracle: it rounds the exact binary value
/// half to even, as C, Go and Python do.
pub fn float_text_program() -> (String, String) {
    let values = float_values();
    let decimals = DECIMALS.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    let source = format!(
        "fn main():\n  decimals: List<int in 0..100> = [{decimals}]\n  wide: List<uint64> = {}\n  narrow: List<uint32> = {}\n  for bits in wide:\n    x = float64.fromBits(bits)\n    for d in decimals:\n      print(x.text(decimals: d))\n    print(x.text(decimals: 2, width: 12, fill: \"0\"))\n    print(x.text(width: 9, decimals: 1))\n  for bits in narrow:\n    y = float32.fromBits(bits)\n    for d in decimals:\n      print(y.text(decimals: d))\n    print(y.text(decimals: 3))\n",
        list(values.iter().map(|v| v.to_bits().to_string())),
        list(values.iter().map(|v| (*v as f32).to_bits().to_string())),
    );
    let mut expected = String::new();
    for value in &values {
        for d in DECIMALS {
            writeln!(expected, "{:.*}", d, value).unwrap();
        }
        writeln!(expected, "{}", padded(&format!("{value:.2}"), 12, '0')).unwrap();
        writeln!(expected, "{}", padded(&format!("{value:.1}"), 9, ' ')).unwrap();
    }
    for value in &values {
        let single = *value as f32;
        for d in DECIMALS {
            writeln!(expected, "{:.*}", d, single).unwrap();
        }
        writeln!(expected, "{single:.3}").unwrap();
    }
    (source, expected)
}

/// A program of the forms around the edges: `fill:` before `width:`, a
/// width known only at run time, a receiver and labels with effects, which
/// run in the order written, a float32 in its shortest form padded, and an
/// int parse whose radix and text come from calls; and its lines.
pub const ORDER_PROGRAM: &str = r#"fn noted(word: str, n: int) -> int:
  print(word)
  n

fn radix(n: int in 2..36) -> int in 2..36:
  print("radix")
  n

fn main():
  print(noted("receiver", 255).text(width: noted("width", 6), fill: "0", radix: radix(16)))
  print(noted("receiver", -255).text(radix: radix(2), width: noted("width", 12), fill: "0"))
  half: float32 = 2.5
  print(half.text(width: 6))
  print(half.text(fill: "~", width: 6, decimals: 3))
  print(1.0e300.text(width: 3))
  print(int.parse(f'${noted("text", 42)}', radix: radix(8)))
  print(uint8.parse("  ".trim() + "ff", radix: radix(16)))
"#;

pub const ORDER_EXPECTED: &str = "receiver
width
radix
0000ff
receiver
radix
width
-00011111111
   2.5
~2.500
1e300
text
radix
34
radix
255
";
