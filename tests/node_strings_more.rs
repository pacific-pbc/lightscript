//! Stdlib S2-07 on `--target node` against native: the character classes of
//! every integer from -2 to U+10FFFF + 1, and of the edges of each integer
//! type, and `lines`, `fields`, `split(sep, limit: n)`, `cut`,
//! `stripPrefix`, `stripSuffix`, `slice(from)`, `indexOf(t, from: n)` and
//! `codePoints` over strings built from a pool of awkward pieces (line
//! ends, White_Space and non-White_Space spaces, multi-byte characters).
//! Each program runs natively, on node, and on node under
//! `tests/golden_node.rs`'s poisoned prelude; standard output, standard
//! error and the exit status must match byte for byte. The ASCII classes
//! are also held to their definitions here, and `isWhitespace` to Rust's
//! `char::is_whitespace`, which is White_Space too. `length()`, which
//! counts UTF-8 bytes, is held to Rust's `str::len` on the edges of each
//! UTF-8 width and on long strings, and node's `$strLen` to `TextEncoder`
//! on lone surrogates, which only a host string (a DOM value) can hold.
//! `bytes()` is held the same way to Rust's `str::as_bytes`, and node's
//! `$stringBytes` to `TextEncoder`, around the most it encodes by hand.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test binary's temporary directory.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_strings_more")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// Runs `cmd` with standard output to the file `stdout` (a file, not a
/// pipe, as tests/node_unicode.rs explains), and fails after 300 seconds.
fn run(mut cmd: Command, stdout: &Path) -> Output {
    let file = std::fs::File::create(stdout).unwrap();
    cmd.stdin(Stdio::null()).stdout(file).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(300)) {
        Ok(mut out) => {
            out.stdout = std::fs::read(stdout).unwrap();
            out
        }
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 300 seconds");
        }
    }
}

/// The first line where `a` and `b` differ, with its number.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    let la: Vec<&[u8]> = a.split(|c| *c == b'\n').collect();
    let lb: Vec<&[u8]> = b.split(|c| *c == b'\n').collect();
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (la.get(i), lb.get(i));
        if x != y {
            let show = |l: Option<&&[u8]>| l.map(|l| format!("{:?}", text(l))).unwrap_or("<none>".into());
            return format!("line {}: native {} node {}", i + 1, show(x), show(y));
        }
    }
    "no line differs".into()
}

/// Builds `source` natively and for node, runs it three ways, and asserts
/// that node and poisoned node print native's bytes. Returns native's
/// standard output, when node is installed; else the native run's alone.
fn same(name: &str, source: &str) -> Vec<u8> {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    let expected = run(Command::new(&native), &dir.join("native.out"));
    assert!(expected.status.success(), "{name}: native run: {}", text(&expected.stderr));
    if !node_available() {
        eprintln!("{name}: node is not installed; native only");
        return expected.stdout;
    }
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let mut cmd = Command::new("node");
        cmd.arg(script);
        let out = run(cmd, &dir.join(format!("{label}.out")));
        assert_eq!(text(&out.stderr), text(&expected.stderr), "{name}: {label}: standard error");
        assert_eq!(out.status.code(), expected.status.code(), "{name}: {label}: exit status");
        assert!(
            out.stdout == expected.stdout,
            "{name}: {label}: standard output differs from native's ({} and {} bytes): {}",
            expected.stdout.len(),
            out.stdout.len(),
            first_difference(&expected.stdout, &out.stdout)
        );
    }
    eprintln!("{name}: node and poisoned node print native's {} bytes", expected.stdout.len());
    expected.stdout
}

/// The classes, in `CHAR_CLASSES` order, as one bit each.
const CLASS_MASK: &str = "fn mask(c: int) -> int:
  let m = 0
  if c.isLetter(): now m = m.bitOr(1)
  if c.isDigit(): now m = m.bitOr(2)
  if c.isUpper(): now m = m.bitOr(4)
  if c.isLower(): now m = m.bitOr(8)
  if c.isWhitespace(): now m = m.bitOr(16)
  if c.isAscii(): now m = m.bitOr(32)
  if c.isAsciiLetter(): now m = m.bitOr(64)
  if c.isAsciiDigit(): now m = m.bitOr(128)
  if c.isAsciiHexDigit(): now m = m.bitOr(256)
  if c.isAsciiAlphanumeric(): now m = m.bitOr(512)
  if c.isAsciiUpper(): now m = m.bitOr(1024)
  if c.isAsciiLower(): now m = m.bitOr(2048)
  if c.isAsciiWhitespace(): now m = m.bitOr(4096)
  if c.isAsciiPunctuation(): now m = m.bitOr(8192)
  m
";

/// Every integer from -2 to U+10FFFF + 1, as runs: each line is the first
/// integer of a run of one class mask, and the mask. Native and node must
/// print the same runs, and the ASCII classes and White_Space must be what
/// their definitions say.
#[test]
fn every_code_point_s_classes_match_native() {
    let source = format!(
        "{CLASS_MASK}
fn main[log]():
  let c = -2
  let last = -1
  while c <= 1114112:
    m = mask(c)
    if m != last:
      print(f'${{c}} ${{m}}')
      now last = m
    now c = c.add(1, saturate)
"
    );
    let out = text(&same("classes", &source));
    // The mask of each integer, from the runs.
    let runs: Vec<(i64, u32)> = out
        .lines()
        .map(|l| {
            let (c, m) = l.split_once(' ').unwrap();
            (c.parse().unwrap(), m.parse().unwrap())
        })
        .collect();
    assert!(runs.len() > 1000, "only {} runs", runs.len());
    let mask_of = |c: i64| runs.iter().rev().find(|(start, _)| *start <= c).map_or(0, |(_, m)| *m);
    let mut failures = Vec::new();
    for c in -2..=1_114_112i64 {
        let m = mask_of(c);
        let ch = u32::try_from(c).ok().and_then(char::from_u32);
        let ascii = ch.filter(char::is_ascii);
        let want = [
            (32, ascii.is_some()),
            (64, ascii.is_some_and(|a| a.is_ascii_alphabetic())),
            (128, ascii.is_some_and(|a| a.is_ascii_digit())),
            (256, ascii.is_some_and(|a| a.is_ascii_hexdigit())),
            (512, ascii.is_some_and(|a| a.is_ascii_alphanumeric())),
            (1024, ascii.is_some_and(|a| a.is_ascii_uppercase())),
            (2048, ascii.is_some_and(|a| a.is_ascii_lowercase())),
            // Rust's `is_ascii_whitespace` leaves out VT (11); White_Space,
            // and `isAsciiWhitespace`, hold it.
            (4096, ascii.is_some_and(|a| a.is_ascii_whitespace() || a == '\u{b}')),
            (8192, ascii.is_some_and(|a| a.is_ascii_punctuation())),
            (16, ch.is_some_and(char::is_whitespace)),
        ];
        for (bit, has) in want {
            if (m & bit != 0) != has {
                failures.push(format!("{c}: class bit {bit} is {}, want {has}", m & bit != 0));
            }
        }
        // A digit is no letter, and Uppercase and Lowercase never meet.
        if m & 3 == 3 || m & 12 == 12 {
            failures.push(format!("{c}: classes {m} cannot hold together"));
        }
    }
    let shown: Vec<String> = failures.iter().take(20).cloned().collect();
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), shown.join("\n"));
    // A few known code points, from the Unicode 17.0.0 UCD.
    for (c, m) in [
        (0x41, 1 | 4 | 32 | 64 | 256 | 512 | 1024),
        (0xdf, 1 | 8),
        (0x0663, 2),
        (0x2177, 8),
        (0x3000, 16),
        (0x1f600, 0),
        (0x10ffff, 0),
    ] {
        assert_eq!(mask_of(c), m, "U+{c:04X}");
    }
}

/// Each integer type's edges: a byte takes the ASCII classes, a 64-bit
/// value past `int`, or a 128-bit one past it either way, is in none.
#[test]
fn each_integer_type_s_classes_match_native() {
    let mut source = String::from(CLASS_MASK);
    source.push_str(
        "
fn ascii(b: uint8) -> str:
  f'${b.isAscii()} ${b.isAsciiLetter()} ${b.isAsciiDigit()} ${b.isAsciiWhitespace()} ${b.isAsciiPunctuation()}'

fn narrow(b: int8) -> str:
  f'${b.isAscii()} ${b.isAsciiUpper()} ${b.isAsciiHexDigit()}'

fn main[log]():
  bytes: List<uint8> = [0, 9, 11, 32, 48, 65, 95, 97, 126, 127, 128, 200, 255]
  for b in bytes:
    print(ascii(b))
  small: List<int8> = [-128, -1, 0, 70, 102, 127]
  for b in small:
    print(narrow(b))
  points: List<uint32> = [0, 65, 1114111]
  for w in points:
    print(f'${w.isLetter()} ${w.isUpper()} ${w.isAscii()}')
  huge: uint64 = 18446744073709551615
  past: uint64 = 9223372036854775808
  print(f'${huge.isLetter()} ${huge.isAscii()} ${past.isWhitespace()}')
  signed: List<int128> = [
    65,
    66 + 18446744073709551616,
    -170141183460469231731687303715884105728,
    170141183460469231731687303715884105727,
    -1,
  ]
  for v in signed:
    print(f'${v.isLetter()} ${v.isAsciiUpper()} ${v.isWhitespace()}')
  unsigned: List<uint128> = [
    32
    32 + 18446744073709551616
    340282366920938463463374607431768211455
    9223372036854775807
    9223372036854775808
  ]
  for v in unsigned:
    print(f'${v.isWhitespace()} ${v.isAscii()}')
  big: int16 = 12288
  print(big.isWhitespace())
",
    );
    let out = text(&same("types", &source));
    let want = "true false false false false
true false false true false
true false false true false
true false false true false
true false true false false
true true false false false
true false false false true
true true false false false
true false false false true
true false false false false
false false false false false
false false false false false
false false false false false
false false false
false false false
true false false
true true true
true false true
true false false
false false true
true true true
false false false
false false false
true true false
false false false
false false false
false false false
false false false
true true
false false
false false
false false
false false
true
";
    assert_eq!(out, want);
}

/// A deterministic generator, so a failure names the same strings again.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// A LightScript string literal of `s`: every character but an ASCII
/// letter, digit or space as a `\u{...}` escape.
fn literal(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == ' ' {
            out.push(c);
        } else {
            write!(out, "\\u{{{:x}}}", c as u32).unwrap();
        }
    }
    out.push('"');
    out
}

/// `lines`, `fields`, `split(sep, limit: n)`, `cut`, `stripPrefix`,
/// `stripSuffix`, `slice(from)`, `indexOf(t, from: n)` and `codePoints` of
/// 400 strings of the pool's pieces, each with a separator from the pool,
/// and every limit and offset that matters.
#[test]
fn string_methods_match_native_on_strings_of_awkward_pieces() {
    const PIECES: &[&str] = &[
        "a",
        "b",
        "=",
        "==",
        "\n",
        "\r",
        "\r\n",
        "\n\n",
        " ",
        "\t",
        "\u{b}",
        "\u{85}",
        "\u{a0}",
        "\u{2028}",
        "\u{3000}",
        "\u{200b}",
        "\u{180e}",
        "\u{feff}",
        "é",
        "e\u{301}",
        "😀",
        "ab",
        "\u{10ffff}",
        "",
    ];
    const SEPARATORS: &[&str] = &["=", "==", "\n", "\r\n", " ", "é", "😀", "ab", "a", ""];
    let mut lcg = Lcg(0x5207);
    let mut cases = Vec::new();
    for _ in 0..400 {
        let n = lcg.next(7);
        let s: String = (0..n).map(|_| PIECES[lcg.next(PIECES.len())]).collect();
        let sep = SEPARATORS[lcg.next(SEPARATORS.len())];
        cases.push(format!("  check({}, {})", literal(&s), literal(sep)));
    }
    let source = format!(
        "fn show(xs: List<str>) -> str:
  parts = xs.map(x => x.codePoints().map(c => c.text()).join(\".\"))
  f'${{xs.length()}}[' + parts.join(\"|\") + \"]\"

fn opt(s: str | null) -> str:
  if s is null: return \"null\"
  \"<\" + s.codePoints().map(c => c.text()).join(\".\") + \">\"

fn showCut(pair: (str, str) | null) -> str:
  if pair is null: return \"null\"
  (before, after) = pair
  opt(before) + opt(after)

fn check(s: str, sep: str):
  print(\"== \" + opt(s) + \" \" + opt(sep))
  print(\"lines \" + show(s.lines()))
  print(\"fields \" + show(s.fields()))
  print(\"cut \" + showCut(s.cut(sep)))
  print(\"strip \" + opt(s.stripPrefix(sep)) + \" \" + opt(s.stripSuffix(sep)))
  print(\"codePoints \" + s.codePoints().map(c => c.text()).join(\",\"))
  let n = 1
  while n <= 5:
    print(f'limit ${{n}} ' + show(s.split(sep, limit: n)))
    now n = n + 1
  let from = -1
  while from <= s.length() + 1:
    print(f'from ${{from}} ' + opt(s.slice(from)) + f' ${{s.indexOf(sep, from: from) ?: -1}}')
    now from = from + 1

fn main[log]():
{}
",
        cases.join("\n")
    );
    let out = text(&same("strings", &source));
    assert!(out.lines().count() > 4000, "{} lines", out.lines().count());
}

/// The string lengths `length_counts_utf8_bytes_as_native_does` checks at
/// run time, in UTF-16 units of ASCII: around the lengths where node's
/// `$strLen` makes its buffer (1024 units), doubles it (2048, 4096) and
/// stops using it (past 65536), then a short one after the buffer grew.
const LONG_SIZES: [usize; 13] = [1, 1023, 1024, 1025, 2049, 4097, 32768, 65535, 65536, 65537, 70000, 3, 1500];

/// `length()` counts UTF-8 bytes on node as natively, and both equal Rust's
/// `str::len`: the empty string, each width's first and last code point,
/// 300 strings of the pool's pieces, and long strings of each width, with
/// a surrogate pair at either end. Node's `$strLen` must give the same count
/// without encoding the string (a profile), so the long strings cross
/// any length where it might change how it counts.
#[test]
fn length_counts_utf8_bytes_as_native_does() {
    const PIECES: &[&str] = &[
        "a",
        "Z",
        "~",
        "\u{7f}",
        "\u{80}",
        "é",
        "\u{7ff}",
        "\u{800}",
        "€",
        "\u{d7ff}",
        "\u{e000}",
        "\u{fffd}",
        "\u{ffff}",
        "\u{10000}",
        "😀",
        "\u{10ffff}",
        " ",
        "\n",
        "日本",
        "",
    ];
    let mut strings: Vec<String> = vec![
        String::new(),
        "hello".into(),
        "é".into(),
        "€".into(),
        "😀".into(),
        "aé€😀".into(),
        "\u{7f}".into(),
        "\u{80}".into(),
        "\u{7ff}".into(),
        "\u{800}".into(),
        "\u{ffff}".into(),
        "\u{10000}".into(),
        "\u{10ffff}".into(),
    ];
    let mut lcg = Lcg(0x57a1);
    for _ in 0..300 {
        let n = lcg.next(12);
        strings.push((0..n).map(|_| PIECES[lcg.next(PIECES.len())]).collect());
    }
    let literals: Vec<String> = strings.iter().map(|s| literal(s)).collect();
    let sizes: Vec<String> = LONG_SIZES.iter().map(|k| k.to_string()).collect();
    let source = String::from("fn count(s: str) -> int:\n  s.length()\n\nfn main[log]():\n  for s in [")
        + &literals.join(", ")
        + "]:\n    print(count(s))\n  for k in ["
        + &sizes.join(", ")
        + "]:\n    a = \"a\".repeat(k)\n    e = \"\\u{e9}\".repeat(k)\n    euro = \"\\u{20ac}\".repeat(k)\n    \
           pair = \"\\u{1f600}\".repeat(k)\n    \
           print(f'${k}: ${count(a)} ${count(e)} ${count(euro)} ${count(pair)} ${count(a + \"\\u{1f600}\")} \
           ${count(\"\\u{1f600}\" + a)}')\n";
    let mut want = String::new();
    for s in &strings {
        writeln!(want, "{}", s.len()).unwrap();
    }
    for k in LONG_SIZES {
        writeln!(want, "{k}: {k} {} {} {} {} {}", 2 * k, 3 * k, 4 * k, k + 4, k + 4).unwrap();
    }
    assert_eq!(text(&same("length", &source)), want);
}

/// Node's `$strLen` counts a lone surrogate as `TextEncoder` does: U+FFFD,
/// 3 bytes. A LightScript string never holds one (an export refuses it, and
/// every literal and decoded text is UTF-8), but a string the page hands a
/// DOM program can. The check runs inside a built program's module, right
/// after the runtime, on every surrogate code unit alone and next to each
/// other kind of unit, and on long strings with one at either end.
#[test]
fn length_counts_a_lone_surrogate_as_text_encoder_does() {
    if !node_available() {
        eprintln!("node is not installed; skipped");
        return;
    }
    const MARKER: &str = "// --- runtime ready ---";
    const CHECK: &str = r#"
{
  const enc = new TextEncoder();
  const unit = String.fromCharCode;
  const cases = [];
  const long = "x".repeat(70000);
  const mid = "\u20ac".repeat(5000);
  for (let u = 0xd800; u < 0xe000; u++) {
    const c = unit(u);
    cases.push(c, "a" + c, c + "a", "\u00e9" + c + "\u20ac", c + c, c + "\ud800", c + "\udc00", "\ud800" + c, "\udc00" + c, c + "\ud83d\ude00");
  }
  for (const c of ["\ud800", "\udbff", "\udc00", "\udfff", "\ud83d", "\ude00"]) {
    cases.push(long + c, c + long, mid + c, c + mid, long + c + "\ud83d\ude00", "x".repeat(63) + c, "x".repeat(64) + c);
  }
  cases.push("\ude00\ud83d", "\ud83d\ud83d\ude00", "\ud83d\ude00\ude00", "", "\ud83d\ude00");
  const wrong = [];
  for (const s of cases) {
    const want = enc.encode(s).length;
    const safe = $strLen(s, true);
    const wide = $strLen(s, false);
    if (safe !== want || wide !== BigInt(want)) wrong.push(`${JSON.stringify(s.slice(0, 8))} (${s.length} units): ${safe} ${wide}, want ${want}`);
  }
  console.log(`lone surrogates: ${cases.length} strings, ${wrong.length} wrong`);
  for (const w of wrong.slice(0, 10)) console.log(w);
}
"#;
    let dir = fresh("lone");
    let src = dir.join("lone.lsc");
    std::fs::write(
        &src,
        "fn count(s: str) -> int:\n  s.length()\n\nfn main[log]():\n  print(count(\"ab\"))\n",
    )
    .unwrap();
    let node = dir.join("lone.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let js = std::fs::read_to_string(&node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let checked = dir.join("lone.checked.mjs");
    std::fs::write(&checked, format!("{before}{MARKER}\n{CHECK}\n{after}")).unwrap();
    let mut cmd = Command::new("node");
    cmd.arg(&checked);
    let out = run(cmd, &dir.join("checked.out"));
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status");
    // 2048 surrogate units in 10 settings each, 6 units at the ends of 7
    // longer strings, and 5 more.
    assert_eq!(text(&out.stdout), "lone surrogates: 20527 strings, 0 wrong\n2\n");
}

/// The string lengths `bytes_are_utf8_as_native_does` checks, in UTF-16
/// units of ASCII: around the most that node's `$stringBytes` encodes by
/// hand (64 units), and longer, then short ones again.
const BYTES_SIZES: [usize; 11] = [0, 1, 2, 31, 63, 64, 65, 66, 200, 3, 64];

/// `bytes()` gives the same UTF-8 bytes on node as natively, and both equal
/// Rust's `str::as_bytes`: the empty string, each width's first and last
/// code point, 300 strings of the pool's pieces, and ASCII strings around
/// 64 units with a character of each width at either end. Node's
/// `$stringBytes` encodes a short string by hand (ASCII, then `encodeInto`
/// for the rest), so every string here crosses a way it might differ.
#[test]
fn bytes_are_utf8_as_native_does() {
    const PIECES: &[&str] = &[
        "a",
        "Z",
        "~",
        "\u{7f}",
        "\u{80}",
        "é",
        "\u{7ff}",
        "\u{800}",
        "€",
        "\u{d7ff}",
        "\u{e000}",
        "\u{fffd}",
        "\u{ffff}",
        "\u{10000}",
        "😀",
        "\u{10ffff}",
        " ",
        "\n",
        "日本",
        "·",
        "→",
        "",
    ];
    let mut strings: Vec<String> = vec![
        String::new(),
        "hello".into(),
        "é".into(),
        "€".into(),
        "😀".into(),
        "aé€😀".into(),
        "\u{7f}".into(),
        "\u{80}".into(),
        "\u{7ff}".into(),
        "\u{800}".into(),
        "\u{ffff}".into(),
        "\u{10000}".into(),
        "\u{10ffff}".into(),
    ];
    let mut lcg = Lcg(0xb17e5);
    for _ in 0..300 {
        let n = lcg.next(40);
        strings.push((0..n).map(|_| PIECES[lcg.next(PIECES.len())]).collect());
    }
    for k in BYTES_SIZES {
        for c in ["\u{7f}", "é", "€", "😀"] {
            let a = "a".repeat(k);
            strings.push(format!("{a}{c}"));
            strings.push(format!("{c}{a}"));
            strings.push(a.clone() + c + &a);
        }
        strings.push("a".repeat(k));
        strings.push("€".repeat(k));
    }
    let literals: Vec<String> = strings.iter().map(|s| literal(s)).collect();
    let source = String::from("fn show(s: str) -> str:\n  b = s.bytes()\n  f'${b.length()} ${b.hex()}'\n\n")
        + "fn main[log]():\n  for s in ["
        + &literals.join(", ")
        + "]:\n    print(show(s))\n";
    let mut want = String::new();
    for s in &strings {
        let hex: String = s.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        writeln!(want, "{} {hex}", s.len()).unwrap();
    }
    assert_eq!(text(&same("bytes", &source)), want);
}

/// Node's `$stringBytes` encodes a lone surrogate as `TextEncoder` does:
/// U+FFFD, the bytes EF BF BD. A LightScript string never holds one, but a
/// string the page hands a DOM program can. The check runs inside a built
/// program's module, right after the runtime, on every surrogate code unit
/// alone and next to each other kind of unit, and on strings of 63 to 66
/// units with one at either end, which cross the most `$stringBytes`
/// encodes by hand.
#[test]
fn bytes_encode_a_lone_surrogate_as_text_encoder_does() {
    if !node_available() {
        eprintln!("node is not installed; skipped");
        return;
    }
    const MARKER: &str = "// --- runtime ready ---";
    const CHECK: &str = r#"
{
  const enc = new TextEncoder();
  const unit = String.fromCharCode;
  const cases = [];
  for (let u = 0xd800; u < 0xe000; u++) {
    const c = unit(u);
    cases.push(c, "a" + c, c + "a", "é" + c + "€", c + c, c + "\ud800", c + "\udc00", "\ud800" + c, "\udc00" + c, c + "😀");
  }
  for (const c of ["\ud800", "\udbff", "\udc00", "\udfff", "\ud83d", "\ude00"]) {
    for (const k of [62, 63, 64, 65]) cases.push("x".repeat(k) + c, c + "x".repeat(k), "€".repeat(k) + c);
  }
  cases.push("\ude00\ud83d", "\ud83d😀", "😀\ude00", "", "😀");
  const wrong = [];
  for (const s of cases) {
    const want = enc.encode(s);
    const rec = $bytesRecord($stringBytes(s));
    let same = rec.len === want.length;
    for (let i = 0; same && i < rec.len; i++) same = rec.buf.u8[i] === want[i];
    if (!same) wrong.push(`${JSON.stringify(s.slice(0, 8))} (${s.length} units): ${rec.len} bytes, want ${want.length}`);
  }
  console.log(`lone surrogates: ${cases.length} strings, ${wrong.length} wrong`);
  for (const w of wrong.slice(0, 10)) console.log(w);
}
"#;
    let dir = fresh("lone-bytes");
    let src = dir.join("lone.lsc");
    std::fs::write(
        &src,
        "fn count(s: str) -> int:\n  s.bytes().length()\n\nfn main[log]():\n  print(count(\"ab\"))\n",
    )
    .unwrap();
    let node = dir.join("lone.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let js = std::fs::read_to_string(&node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let checked = dir.join("lone.checked.mjs");
    std::fs::write(&checked, format!("{before}{MARKER}\n{CHECK}\n{after}")).unwrap();
    let mut cmd = Command::new("node");
    cmd.arg(&checked);
    let out = run(cmd, &dir.join("checked.out"));
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status");
    // 2048 surrogate units in 10 settings each, 6 units at 4 lengths in 3
    // settings, and 5 more.
    assert_eq!(text(&out.stdout), "lone surrogates: 20557 strings, 0 wrong\n2\n");
}

/// `slice(a, b)`, `slice(from)`, `indexOf`, `lastIndexOf`, `charCount` and
/// `sliceChars` of strings longer than node's 64-unit short path give
/// native's answers, each string read before and after its `bytes()` are
/// taken, and a copy of it with new content (`"q" + s`) read only after
/// its bytes are taken, so `$stringBytes` settles it before any scan: node answers an ASCII string whose bytes it holds without
/// converting offsets (`$unitAscii`), and any other string by its scan, so
/// each string here is ASCII, or ASCII with one character of each width
/// at its start, middle or end. Every end offset from -1 to past the end
/// is tried against starts around the scan's 64-character checkpoints.
#[test]
fn slices_of_long_strings_match_native_with_and_without_their_bytes() {
    let ascii = format!("{}{{\"k\": [1, 2]}}{}", "a".repeat(70), "b".repeat(60));
    let mut cases = vec![ascii.clone(), "x".repeat(65), "y".repeat(200)];
    for c in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
        cases.push(format!("{c}{ascii}"));
        cases.push(format!("{ascii}{c}"));
        cases.push(format!("{}{c}{}", &ascii[..66], &ascii[66..]));
    }
    let lines: Vec<String> = cases.iter().map(|s| format!("  check({})", literal(s))).collect();
    let source = format!(
        "fn opt(s: str | null) -> str:
  if s is null: return \"null\"
  f'<${{s}}>'

fn probe(s: str, label: str):
  n = s.length()
  print(f'== ${{label}} ${{n}} ${{s.charCount()}}')
  for a in [-1, 0, 1, 2, 63, 64, 65, 66, 67, 68, 69, n - 3, n - 2, n - 1, n, n + 1]:
    let b = -1
    while b <= n + 1:
      print(f'${{a}} ${{b}} ' + opt(s.slice(a, b)))
      now b = b + 1
    print(f'from ${{a}} ' + opt(s.slice(a)))
  for needle in [\"a\", \"b\", \"{{\", \"]\", \"\\u{{e9}}\", \"\\u{{1f600}}\", \"zz\"]:
    print(f'index ${{s.indexOf(needle) ?: -1}} ${{s.lastIndexOf(needle) ?: -1}}')
  print(\"chars \" + s.sliceChars(10, 70) + \" \" + s.sliceChars(60, 140))

fn check(s: str):
  probe(s, \"before\")
  b = s.bytes()
  print(f'bytes ${{b.length()}}')
  probe(s, \"after\")
  // New content whose bytes are taken before any lookup, so node's first
  // slice is answered by `$stringBytes`' record, not by a scan.
  t = \"q\" + s
  c = t.bytes()
  print(f'bytes first ${{c.length()}}')
  probe(t, \"bytes first\")

fn main[log]():
{}
",
        lines.join("\n")
    );
    let out = text(&same("long-slices", &source));
    assert!(out.lines().count() > 20000, "{} lines", out.lines().count());
}

/// Node's byte-offset lookups give the same answer as a plain walk of the
/// code points for a long string with a lone surrogate (which `TextEncoder`
/// writes as U+FFFD, 3 bytes), whether its `bytes()` were taken first or
/// not. With bytes taken, `$stringBytes` settles the record's ASCII flag at
/// its first lookup, before any scan; without, the flag stays unsettled
/// until a scan reaches the end. Only an ASCII string's record says ASCII. A LightScript
/// string never holds a lone surrogate, but a string the page hands a DOM
/// program can (`length_counts_a_lone_surrogate_as_text_encoder_does`).
#[test]
fn offsets_of_a_long_string_with_a_lone_surrogate_match_a_walk() {
    if !node_available() {
        eprintln!("node is not installed; skipped");
        return;
    }
    const MARKER: &str = "// --- runtime ready ---";
    const CHECK: &str = r#"
{
  const walk = (s) => {
    const m = new Map();
    let at = 0;
    for (let i = 0; i < s.length; ) {
      m.set(at, i);
      const cp = s.codePointAt(i);
      at += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
      i += cp > 0xffff ? 2 : 1;
    }
    m.set(at, s.length);
    return [m, at];
  };
  const cases = [];
  for (const c of ["\ud800", "\udbff", "\udc00", "\udfff", "\ud83d\ude00", "\u00e9", ""]) {
    for (const k of [0, 1, 63, 64, 65, 66, 130]) cases.push("x".repeat(k) + c + "y".repeat(140 - k));
  }
  const wrong = [];
  let ascii = 0;
  for (const s0 of cases) {
    for (const taken of [true, false]) {
      // Each round's record starts unsettled, since its content is new: "b"
      // or "n" before the case's text, used by no other round. The round
      // with bytes takes them before any lookup, so `$stringBytes` settles
      // the record at its first lookup, before any scan; the round without
      // stays unsettled until its scan reaches the end.
      const s = (taken ? "b" : "n") + s0;
      const name = `${JSON.stringify(s.slice(60, 70))} taken ${taken}`;
      const [m, end] = walk(s);
      const plain = end === s.length;
      if (taken) $stringBytes(s);
      $unitIndex(s, 0);
      const r = $unitFind(s);
      if (r.edgeUnit >= s.length) wrong.push(`${name}: the first lookup scanned to the end`);
      if (taken && (r.asciiKnown !== true || r.ascii !== plain)) wrong.push(`${name}: settled ${r.asciiKnown} ascii ${r.ascii} at its first lookup, want ascii ${plain}`);
      if (!taken && r.asciiKnown !== false) wrong.push(`${name}: settled before its scan reached the end`);
      for (let b = 0; b <= end + 2; b++) {
        const want = m.has(b) ? m.get(b) : -1;
        const got = $unitIndex(s, b);
        if (got !== want) wrong.push(`${name}: byte ${b} gave ${got}, want ${want}`);
      }
      for (const [b, i] of m) {
        const got = $byteIndex(s, i);
        if (got !== b) wrong.push(`${name}: unit ${i} gave ${got}, want ${b}`);
      }
      if (r.asciiKnown !== true || r.ascii !== plain) wrong.push(`${name}: settled ${r.asciiKnown} ascii ${r.ascii} after every lookup, want ascii ${plain}`);
      if (taken && r.ascii) ascii++;
    }
  }
  // A string looked up before its bytes are taken, then after: the second
  // lookup asks `$stringBytes` again, since it has added a record since.
  for (const s0 of cases) {
    const s = "a" + s0;
    const name = `${JSON.stringify(s.slice(60, 70))} bytes after a lookup`;
    const [, end] = walk(s);
    $unitIndex(s, 0);
    const r = $unitFind(s);
    if (r.asciiKnown !== false) wrong.push(`${name}: settled before its bytes were taken`);
    $stringBytes(s);
    $unitIndex(s, 1);
    if (r.edgeUnit >= s.length) wrong.push(`${name}: the lookups scanned to the end`);
    if (r.asciiKnown !== true || r.ascii !== (end === s.length)) wrong.push(`${name}: settled ${r.asciiKnown} ascii ${r.ascii} after its bytes were taken`);
  }
  console.log(`offsets: ${cases.length} strings, ${ascii} ascii, ${wrong.length} wrong`);
  for (const w of wrong.slice(0, 10)) console.log(w);
}
"#;
    let dir = fresh("lone-offsets");
    let src = dir.join("lone.lsc");
    std::fs::write(
        &src,
        // Slicing, `indexOf` and `bytes()`, so the build keeps `$unitIndex`,
        // `$byteIndex` and `$stringBytes`.
        "fn main[log]():\n  s = \"abc\"\n  print((s.slice(1, 2) ?: \"\") + f'${s.indexOf(\"c\") ?: -1}${s.bytes().length()}')\n",
    )
    .unwrap();
    let node = dir.join("lone.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let js = std::fs::read_to_string(&node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let checked = dir.join("lone.checked.mjs");
    std::fs::write(&checked, format!("{before}{MARKER}\n{CHECK}\n{after}")).unwrap();
    let mut cmd = Command::new("node");
    cmd.arg(&checked);
    let out = run(cmd, &dir.join("checked.out"));
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status");
    // 7 characters at 7 places: the empty one's 7 strings are ASCII.
    assert_eq!(text(&out.stdout), "offsets: 49 strings, 7 ascii, 0 wrong\nb23\n");
}

/// Random-access string methods are checked against Rust's UTF-8 bytes
/// and Unicode scalar values as well as LightScript's existing lists.
/// `same` also runs the JS under poisoned intrinsics.
#[test]
fn byte_at_and_char_at_match_native_utf8_and_unicode_scalars() {
    let cases = [
        String::new(),
        "abc".into(),
        "héllo".into(),
        "€10".into(),
        "a😀bé".into(),
        "\0e\u{301}😀\0".into(),
        format!("{}😀{}é", "a".repeat(65), "€".repeat(65)),
    ];
    let mut calls = Vec::new();
    let mut expected = String::new();
    for s in &cases {
        let chars: Vec<char> = s.chars().collect();
        let mut result = String::new();
        for i in [-100, -1].into_iter().chain(0..=s.len() as i64 + 1) {
            let byte = usize::try_from(i).ok().and_then(|i| s.as_bytes().get(i));
            let ch = usize::try_from(i).ok().and_then(|i| chars.get(i));
            writeln!(
                result,
                "{i}|{}|{}|true|true",
                byte.map(|b| b.to_string()).unwrap_or("null".into()),
                ch.map(|c| format!("<{c}>")).unwrap_or("null".into())
            )
            .unwrap();
        }
        calls.push(format!("  probe({})", literal(s)));
        expected.push_str(&result);
        // A nonzero native buffer offset and a JS substring both preserve
        // exactly the same indexed values.
        calls.push(format!("  probe({}.slice(2, {}) ?: \"\")", literal(&format!("XX{s}YY")), s.len() + 2));
        expected.push_str(&result);
    }
    let source = format!(
        "fn opt(s: str | null) -> str:
  if s is null: return \"null\"
  f'<${{s}}>'

fn byte(s: str, i: int) -> str:
  if b := s.byteAt(i): return f'${{b}}'
  \"null\"

fn at(s: str, i: int):
  print(f'${{i}}|${{byte(s, i)}}|${{opt(s.charAt(i))}}|${{s.byteAt(i) == s.bytes().get(i)}}|${{s.charAt(i) == s.chars().get(i)}}')

fn probe(s: str):
  at(s, -100)
  at(s, -1)
  let i = 0
  while i <= s.length().add(1, saturate):
    at(s, i)
    now i = i.add(1, saturate)

fn main[log]():
{}
",
        calls.join("\n")
    );
    assert_eq!(text(&same("indexed-string-access", &source)), expected);
}
