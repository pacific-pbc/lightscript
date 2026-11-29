//! `String.lower`, `upper`, `nfc`, `nfd` and `graphemes`
//! on `--target node` (`compiler/lsc2/carried/jsgen-runtime-unicode.js`). Each program runs
//! natively, on node, and on node under `tests/golden_node.rs`'s poisoned
//! prelude; standard output, standard error and the exit status must match
//! byte for byte. The inputs: every scalar that native's tables
//! (`runtime/unicode-tables.lsc`) map, alone; every scalar, in runs of 256;
//! Final_Sigma, Hangul, canonical reordering and composition cases, and
//! random strings over a pool of such scalars; and every case of
//! `vendor/unicode/GraphemeBreakTest-17.0.0.txt`.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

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
        .join("node_unicode")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source` built for node by the lsc under test: a program with `--main`
/// when `main` is set, else a library.
fn node_js(source: &str, main: bool) -> String {
    let dir = fresh("tables");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = dir.join("main.mjs");
    let mut args = vec!["build", "--dev", "--target", "node"];
    if main {
        args.push("--main");
    }
    args.extend([src.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    let built = lsc(&args);
    assert!(built.status.success(), "node build: {}", text(&built.stderr));
    std::fs::read_to_string(out).unwrap()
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

/// Runs `cmd` with standard output to the file `stdout`, and fails after
/// 300 seconds. A file, not a pipe: the poisoned prelude's
/// `process.stdout.write("")` makes a piped descriptor 1 non-blocking, and
/// once a loaded box leaves the pipe full, node builds the write's `EAGAIN`
/// error with a read of `message` on a plain object of its own, which the
/// prelude's `Object.prototype` getter turns into another error. The
/// runtime then drops the rest of the line as it would for `EPIPE`: the
/// poisoned run of the 32 MB `runs` lost a line at load 230 on a build host
/// (Nov 2), and loses most of it when the reader is slowed on purpose. A
/// file never fills.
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

/// The first line where `a` and `b` differ, with its number, for a
/// readable failure on a large output.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    let la: Vec<&[u8]> = a.split(|c| *c == b'\n').collect();
    let lb: Vec<&[u8]> = b.split(|c| *c == b'\n').collect();
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (la.get(i), lb.get(i));
        if x != y {
            let show = |l: Option<&&[u8]>| l.map(|l| format!("{:?}", text(l))).unwrap_or("<none>".into());
            let label =
                (0..i).rev().find_map(|j| la.get(j).filter(|l| l.starts_with(b"== ")).map(|l| text(l)));
            return format!(
                "line {} (after {}): native {} node {}",
                i + 1,
                label.unwrap_or_default(),
                show(x),
                show(y)
            );
        }
    }
    "no line differs".into()
}

/// Builds `source` natively and for node, runs it three ways, and asserts
/// that node and poisoned node print native's bytes. Returns native's
/// standard output.
fn same(name: &str, source: &str) -> Vec<u8> {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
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
    let js = std::fs::read_to_string(&node).unwrap();
    assert!(js.contains("const $uniRangeData = \""), "{name}: the node build carries the Unicode tables");
    let poisoned = poisoned(&node);
    let expected = run(Command::new(&native), &dir.join("native.out"));
    assert!(expected.status.success(), "{name}: native run: {}", text(&expected.stderr));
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

/// The numbers of the table `name` in `runtime/unicode-tables.lsc`: the
/// list literal of `fn name() -> Addr: rt.table(T, [...])`.
fn table_numbers(name: &str) -> Vec<u64> {
    let tables = include_str!("../runtime/unicode-tables.lsc");
    let head = format!("fn {name}() -> Addr:");
    let start = tables.find(&head).unwrap() + head.len();
    let start = start + tables[start..].find('[').unwrap() + 1;
    let end = start + tables[start..].find(']').unwrap();
    tables[start..end]
        .split(|c: char| !c.is_ascii_digit())
        .filter(|w| !w.is_empty())
        .map(|w| w.parse().unwrap())
        .collect()
}

/// A LightScript string literal of `s`: every character but a letter, a
/// digit or a space as a `\u{...}` escape.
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

fn int_list(codes: &[u32]) -> String {
    let items: Vec<String> = codes.iter().map(|c| c.to_string()).collect();
    format!("[{}]", items.join(", "))
}

/// `scalar(code)` (one scalar as a string, built from its UTF-8 bytes),
/// `joined(codes)`, and `show(label, s)`, which prints `== label`, then
/// each method's result on its own line, and the grapheme clusters
/// separated by `|`.
const HELPERS: &str = r#"fn scalar(code: int) -> str:
  n = code.to(uint32, checked) ?: return ""
  mut bytes = Bytes.withCapacity(4)
  if n < 128:
    now bytes.push(n.to(uint8, wrap))
  else:
    if n < 2048:
      now bytes.push(n.shiftRight(6).bitOr(192).to(uint8, wrap))
    else:
      if n < 65536:
        now bytes.push(n.shiftRight(12).bitOr(224).to(uint8, wrap))
      else:
        now bytes.push(n.shiftRight(18).bitOr(240).to(uint8, wrap))
        now bytes.push(n.shiftRight(12).bitAnd(63).bitOr(128).to(uint8, wrap))
      now bytes.push(n.shiftRight(6).bitAnd(63).bitOr(128).to(uint8, wrap))
    now bytes.push(n.bitAnd(63).bitOr(128).to(uint8, wrap))
  text = bytes.text()
  if text is str: text else: ""

fn joined(codes: List<int>) -> str:
  let out = ""
  for code in codes:
    now out = out + scalar(code)
  out

fn show[log](label: str, s: str):
  print("== " + label)
  print(s.lower())
  print(s.upper())
  print(s.nfd())
  print(s.nfc())
  print(s.nfd().nfc())
  print(s.nfc().nfd())
  let g = ""
  for part in s.graphemes():
    now g = g + "|" + part
  print(g)

"#;

#[test]
fn every_mapped_scalar_matches_native() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let mut codes: Vec<u32> = Vec::new();
    for table in ["unicodeLower", "unicodeUpper", "unicodeNfd"] {
        codes.extend(table_numbers(table).chunks(3).map(|m| m[0] as u32));
    }
    codes.sort();
    codes.dedup();
    assert!(codes.len() > 4000, "the tables map {} scalars", codes.len());
    let source = format!(
        "{HELPERS}fn main[log]():\n  codes = {}\n  for code in codes:\n    show(code.text(), scalar(code))\n",
        int_list(&codes)
    );
    same("mapped", &source);
}

#[test]
fn every_scalar_in_runs_matches_native() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let source = format!(
        "{HELPERS}fn main[log]():
  let start = 0
  while start < 1114112:
    end = start.add(256, saturate)
    let s = \"\"
    let c = start
    while c < end:
      if c < 55296 or c > 57343:
        now s = s + scalar(c)
      now c = c.add(1, saturate)
    show(start.text(), s)
    now start = end
"
    );
    same("runs", &source);
}

#[test]
fn case_normalization_and_random_strings_match_native() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let cases = [
        // Final_Sigma.
        "ΣΑΣ",
        "aΣ b",
        "Σ",
        "aΣ",
        "Σa",
        "a.Σ",
        "a'Σ'",
        "aΣ'.",
        "aΣ'b",
        "ΑΣ\u{301}",
        "ΑΣ\u{345}",
        "\u{345}Σ",
        "ΟΣ ΟΣΑ",
        "1Σ",
        "ᾼΣ",
        // Full case mappings.
        "straße",
        "ŉ",
        "ﬁ",
        "İ",
        "ǅ",
        "ᾳ",
        "ΐ",
        "\u{1f80}",
        "\u{10400}\u{10428}",
        // Hangul syllables and jamo.
        "가",
        "힣",
        "각",
        "\u{1100}\u{1161}",
        "\u{1100}\u{1161}\u{11a8}",
        "\u{ac00}\u{11a8}",
        "\u{ac01}\u{11a8}",
        "\u{1100}\u{1100}\u{1161}\u{1161}\u{11a8}\u{11a8}",
        "\u{1112}\u{1175}\u{11c2}",
        "\u{1113}\u{1161}",
        "\u{1100}\u{1176}",
        "\u{ac00}\u{11c3}",
        "\u{1100}\u{301}\u{1161}",
        // Canonical reordering and composition.
        "a\u{301}\u{316}\u{327}\u{300}",
        "\u{1e0b}\u{323}",
        "q\u{307}\u{323}",
        "d\u{307}\u{323}",
        "\u{212b}",
        "A\u{30a}",
        "\u{301}a",
        "a\u{300}\u{300}",
        "e\u{304}\u{301}",
        "\u{fb2c}",
        "\u{f73}\u{f75}\u{f81}",
        "\u{1d15e}\u{1d165}",
        "\u{2adc}",
        "\u{344}",
        "\u{1100}\u{300}\u{1161}",
        "o\u{31b}\u{323}",
        "\u{1ec7}",
        "\u{11131}\u{11127}",
        // Grapheme clusters.
        "\r\n",
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}",
        "\u{1f1fa}\u{1f1f8}\u{1f1e8}\u{1f1e6}\u{1f1e9}",
        "\u{915}\u{94d}\u{937}\u{93f}",
        "\u{915}\u{94d}\u{200d}\u{937}",
        "\u{e33}\u{e01}",
        "\u{1f44d}\u{1f3fd}",
        "",
    ];
    let pool: [u32; 56] = [
        0x41, 0x61, 0x3a3, 0x3c3, 0x2e, 0x27, 0x301, 0x300, 0x316, 0x327, 0x323, 0x307, 0x345, 0x31b, 0x1100,
        0x1161, 0x11a8, 0xac00, 0xac01, 0x1f1e6, 0x1f1e7, 0x200d, 0x1f468, 0x1f3fb, 0xd, 0xa, 0x915, 0x94d,
        0x937, 0x93f, 0xe33, 0x1e0b, 0x212b, 0xc5, 0xdf, 0x130, 0x149, 0xfb01, 0x1f00, 0x399, 0x3b9, 0x342,
        0x308, 0x1f82, 0xfe0f, 0x20, 0x5d0, 0x5b4, 0xf73, 0xf72, 0xf71, 0xf80, 0x1d15e, 0x1d165, 0x344,
        0x1112,
    ];
    let literals: Vec<String> = cases.iter().map(|s| literal(s)).collect();
    let source = format!(
        "{HELPERS}fn main[log]():
  cases = [{}]
  for s in cases:
    show(\"case\", s)
  pool = {}
  let seed = 20261009
  let k = 0
  while k < 6000:
    now seed = seed.mul(48271, wrap) % 2147483647
    let length = 1 + seed % 12
    let s = \"\"
    while length > 0:
      now seed = seed.mul(48271, wrap) % 2147483647
      code = pool.get(seed % 56) ?: 0
      now s = s + scalar(code)
      now length = length - 1
    show(k.text(), s)
    now k = k.add(1, saturate)
",
        literals.join(", "),
        int_list(&pool)
    );
    same("cases", &source);
}

#[test]
fn grapheme_break_test_matches_native_on_node() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let data = include_str!("../vendor/unicode/GraphemeBreakTest-17.0.0.txt");
    let mut lists = Vec::new();
    for line in data.lines() {
        let test = line.split('#').next().unwrap().trim();
        if test.is_empty() {
            continue;
        }
        let codes: Vec<u32> = test
            .split_whitespace()
            .filter(|f| *f != "÷" && *f != "×")
            .map(|f| u32::from_str_radix(f, 16).unwrap())
            .collect();
        lists.push(int_list(&codes));
    }
    assert_eq!(lists.len(), 766, "the pinned Unicode test count changed");
    let source = format!(
        "{HELPERS}fn main[log]():\n  tests = [{}]\n  for codes in tests:\n    show(\"break\", joined(codes))\n",
        lists.join(", ")
    );
    let out = same("breaks", &source);
    // The clusters themselves are native's, which tests/m23_strings.rs
    // checks against the expected breaks; here, a spot check that the
    // run printed them.
    assert!(text(&out).contains("|\r\n|"), "CR LF stays one cluster");
}

/// `lower()` and `upper()` on all-ASCII text, on ASCII
/// beside `É`, `ß` and a word-final `Σ`, and on text with no ASCII, print
/// native's bytes on node, plain and poisoned, and native prints the
/// fixture's expected lines (`tests/programs/m23-case-ascii.lsc`).
#[test]
fn ascii_and_mixed_case_match_native() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let source = include_str!("programs/m23-case-ascii.lsc");
    let expected: String = source
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(text(&same("ascii", source)), expected);
}

/// The tables reach only a build whose code calls one of these methods,
/// and of them only those the methods read, and sit before the
/// runtime-ready marker, so the poisoned prelude runs after their load.
/// Prints the sizes for the record.
#[test]
fn only_builds_that_call_them_carry_the_tables() {
    const MARKER: &str = "// --- runtime ready ---";
    type Build = fn(&str) -> String;
    let program: (&str, Build, &str) =
        ("program", |s| node_js(s, true), "fn main[log]():\n  print(\"Ab\".METHOD().length())\n");
    let library: (&str, Build, &str) =
        ("library", |s| node_js(s, false), "pub fn f(s: str) -> int:\n  s.METHOD().length()\n");
    for (kind, build, template) in [program, library] {
        let plain = build(&template.replace("METHOD", "trim"));
        assert!(
            !plain.contains("$uniRangeData") && !plain.contains("function $uniCase("),
            "{kind}: a build without the methods has no Unicode runtime"
        );
        for method in ["lower", "upper", "nfc", "nfd", "graphemes"] {
            let uses = build(&template.replace("METHOD", method));
            let tables = uses.find("const $uniRangeData = \"").expect("the tables");
            let marker = uses.find(MARKER).unwrap();
            assert!(tables < marker, "{kind}: the tables load before the marker");
            // Only the tables the method reads: a page that
            // lowercases text ships no normalization data, 9 KB gzipped.
            let case = method == "lower" || method == "upper";
            let normal = method == "nfc" || method == "nfd";
            for (table, wanted) in [
                ("$uniLowerData", case),
                ("$uniUpperData", case),
                ("$uniNfdData", normal),
                ("$uniCompositionData", normal),
            ] {
                assert_eq!(
                    uses.contains(&format!("const {table} = \"")),
                    wanted,
                    "{kind}: a build that calls only `{method}` carries {table}: {}",
                    if wanted { "it should" } else { "it reads none of it" }
                );
            }
            if method == "lower" {
                eprintln!(
                    "{kind}: {} bytes without the Unicode methods, {} with `lower` ({} more)",
                    plain.len(),
                    uses.len(),
                    uses.len() - plain.len()
                );
            }
        }
    }
}

/// `add_unicode` finds the calls in the generated text, so a method that
/// is called only inside a closure must still bring the tables.
#[test]
fn methods_called_only_in_closures_match_native() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let source = "fn main[log]():
  words = [\"ΟΔΟΣ\", \"STRASSE\", \"e\u{301}\u{328}\", \"\u{1100}\u{1161}\u{11a8}\", \"Ǆ\"]
  for w in words.map(w => w.lower()):
    print(w)
  for w in words.map(w => w.upper()):
    print(w)
  for w in words.map(w => w.nfc()):
    print(w)
  for w in words.map(w => w.nfd()):
    print(w)
  for w in words.map(w => w.graphemes().length().text()):
    print(w)
";
    let out = text(&same("closures", source));
    assert!(out.starts_with("οδο\u{3c2}\n"), "Final_Sigma applies in a closure: {out}");
}
