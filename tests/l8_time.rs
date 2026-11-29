//! The pure LightScript RFC 3339 package `lsc/time` (docs/l8-time.md),
//! exercised through the package-aware CLI natively and on node, plain and
//! under tests/golden_node.rs's poisoned prelude: the package's own test
//! program, a differential test against JavaScript's `Date`, and
//! `import lsc/time` from a script with no manifest.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-time")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of its library, its relative dependency path is pointed at the
/// library, and it is locked there, as tests/l7_sha1_base64.rs does.
fn workspace(name: &str, manifest: &str, source: &str) -> PathBuf {
    let directory = scratch(name);
    let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/time");
    let manifest = manifest.replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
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

/// Runs the package in `directory` natively, then builds it for node and
/// runs it plain and poisoned. Every run must succeed, and node's standard
/// output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "."]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// `lib/time/tests/main.lsc`: JavaScript's and Java's texts for known
/// instants, the ends of an int, offsets, fractions, leap years, the
/// calendar of every year 0000 to 9999 and every day of 1896 to 2104,
/// leap seconds, letter case, 55 refusals with their offsets and messages,
/// 3,000 pseudo-random round trips, and 3,742 probe inputs, each parsed or
/// refused, never a crash. The counts pin which probes parse.
#[test]
fn time_cases_on_native_and_node() {
    let directory = workspace(
        "cases",
        include_str!("../lib/time/tests/package.lsc"),
        include_str!("../lib/time/tests/main.lsc"),
    );
    assert_eq!(
        same_on_native_and_node(&directory),
        "calendar: 116336 days checked\nround trips: 3000 instants\n\
         never crashes: 170 parsed, 3572 refused\ntime cases passed\n"
    );
}

/// A 64-bit linear congruential generator (Knuth's MMIX constants), so the
/// differential inputs are the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 1
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn month_length(year: u64, month: u64) -> u64 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// JavaScript's `Date` holds the milliseconds within 8.64e15 of 1970.
const JS_LIMIT: i64 = 8_640_000_000_000_000;

/// Milliseconds JavaScript's `Date` holds: the edges of its range and of
/// RFC 3339's, the days around 1970, and pseudo-random instants across
/// both ranges.
fn instants(random: &mut Lcg) -> Vec<i64> {
    let mut out = vec![
        0,
        -1,
        1,
        JS_LIMIT,
        -JS_LIMIT,
        -62_167_219_200_000,
        -62_167_219_200_001,
        253_402_300_799_999,
        253_402_300_800_000,
    ];
    for _ in 0..600 {
        out.push(random.below(2 * JS_LIMIT as u64 + 1) as i64 - JS_LIMIT);
    }
    for _ in 0..600 {
        out.push(random.below(315_569_520_000_000) as i64 - 62_167_219_200_000);
    }
    for _ in 0..200 {
        out.push(random.below(2_000_000_000_000) as i64 - 1_000_000_000_000);
    }
    out
}

/// Valid RFC 3339 texts with pseudo-random fields: any year 0000 to 9999,
/// any day of its month, a fraction of 0 to 9 digits, `Z`, `z` or any
/// offset, and now and then a lower-case `t`. No second 60: JavaScript
/// refuses leap seconds. No fraction past 9 digits: node 26's `Date.parse`
/// misreads one of 10 or more digits that starts with 0, so
/// `.0677683302` reads as 677 ms, not 67 (lib/time/tests/main.lsc checks
/// those fractions).
fn texts(random: &mut Lcg) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..1200 {
        let year = random.below(10_000);
        let month = random.below(12) + 1;
        let day = random.below(month_length(year, month)) + 1;
        let separator = if random.below(8) == 0 { 't' } else { 'T' };
        let mut text = format!(
            "{year:04}-{month:02}-{day:02}{separator}{:02}:{:02}:{:02}",
            random.below(24),
            random.below(60),
            random.below(60)
        );
        let digits = random.below(10);
        if digits > 0 {
            text.push('.');
            for _ in 0..digits {
                text.push(char::from(b'0' + random.below(10) as u8));
            }
        }
        match random.below(4) {
            0 => text.push('Z'),
            1 => text.push('z'),
            _ => {
                let sign = if random.below(2) == 0 { '+' } else { '-' };
                text.push_str(&format!("{sign}{:02}:{:02}", random.below(24), random.below(60)));
            }
        }
        out.push(text);
    }
    out
}

/// `formatMs` writes what `new Date(ms).toISOString()` writes, expanded
/// years included, and `parseMs` reads what `Date.parse` reads from valid
/// RFC 3339 text, at any offset and with fractions of up to 9 digits,
/// natively and on node.
#[test]
fn format_and_parse_match_javascript_date() {
    let mut random = Lcg(0x5eed_1a7e_2026_1102);
    let instants = instants(&mut random);
    let texts = texts(&mut random);
    let ms_list = instants.iter().map(|ms| ms.to_string()).collect::<Vec<_>>().join(", ");
    let text_list = texts.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
    let source = format!(
        "import time\n\n\
         fn main[log]() -> null | ParseError:\n  \
         for ms in [{ms_list}]:\n    _ <= log.out(time.formatMs(ms))\n  \
         for text in [{text_list}]:\n    _ <= log.out(time.parseMs(text)!)\n  \
         null\n"
    );
    let manifest = "Package(\n  name: \"lsc/time_differential\"\n  version: \"0.1.0\"\n  \
                    capabilities: [log]\n  deps: [Dep(name: \"time\", path: \"..\")]\n)\n";
    let directory = workspace("differential", manifest, &source);
    let lightscript = same_on_native_and_node(&directory);
    assert_eq!(lightscript.lines().count(), instants.len() + texts.len());
    if !node_available() {
        eprintln!("skipping the comparison with JavaScript's Date: `node` is not on PATH");
        return;
    }
    let script = directory.join("date.mjs");
    let texts_json = texts.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
    std::fs::write(
        &script,
        format!(
            "for (const ms of [{ms_list}]) console.log(new Date(ms).toISOString());\n\
             for (const text of [{texts_json}]) console.log(String(Date.parse(text)));\n"
        ),
    )
    .unwrap();
    let javascript = succeeded(Command::new("node").arg(&script).output().unwrap());
    for (index, (got, want)) in lightscript.lines().zip(javascript.lines()).enumerate() {
        let input = if index < instants.len() {
            instants[index].to_string()
        } else {
            texts[index - instants.len()].clone()
        };
        assert_eq!(got, want, "input {index}, {input}: lsc/time and JavaScript's Date differ");
    }
    assert_eq!(lightscript, javascript);
}

const SCRIPT: &str = "import lsc/time

fn main[log]() -> null | ParseError:
  _ <= log.out(time.formatMs(1762095845123))
  t = time.parse(\"2025-11-02T10:04:05.5-05:00\")!
  _ <= log.out(t.ms)
  _ <= log.out(time.Timestamp(...t, offset_minutes: 60).format(0))
  _ <= log.out(time.formatNs(time.parseNs(\"2025-11-02T15:04:05.123456789Z\")!))
  bad = time.parseMs(\"2025-02-29T00:00:00Z\")
  if bad is ParseError: _ <= log.out(bad.at.text() + \": \" + bad.message)
  null
";

const SCRIPT_OUTPUT: &str = "2025-11-02T15:04:05.123Z
1762095845500
2025-11-02T16:04:05+01:00
2025-11-02T15:04:05.123456789Z
8: day 29 is out of range: February 2025 has 28 days
";

/// A script with no manifest imports the package lsc carries as
/// `lsc/time`, natively and on node, with no capability.
#[test]
fn a_script_imports_lsc_time_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    assert_eq!(succeeded(invoke(&directory, &["run", "main.lsc"])), SCRIPT_OUTPUT);
    if !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    assert_eq!(succeeded(invoke(&directory, &["run", "--target", "node", "main.lsc"])), SCRIPT_OUTPUT);
}

/// A returned `ParseError` (the built-in error, S1-01) prints its name,
/// message and `at` from `main` (S1-27), and the program exits with 1, on
/// both targets.
#[test]
fn a_refused_timestamp_returned_from_main_names_the_fault() {
    let directory = scratch("refused");
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/time\n\nfn main[log]() -> null | ParseError:\n  \
         _ <= log.out(time.parseMs(\"2025-11-02T15:04:05\")!)\n  null\n",
    )
    .unwrap();
    let want = "ParseError: expected `Z` or an offset such as `+01:00` or `-08:00`: RFC 3339 has no time without one\n  at: 19\n";
    let mut targets = vec![vec!["run", "main.lsc"]];
    if node_available() {
        targets.push(vec!["run", "--target", "node", "main.lsc"]);
    }
    for arguments in targets {
        let output = invoke(&directory, &arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
        // L3.3: the report ends with the error's trace. Its places in
        // lsc/time move with that file, so only `main`'s is checked.
        let stderr = String::from_utf8_lossy(&output.stderr);
        let trace = stderr.strip_prefix(want).unwrap_or_else(|| panic!("{arguments:?}: {stderr}"));
        assert!(trace.lines().all(|line| line.starts_with("  at ")), "{arguments:?}: {stderr}");
        assert!(trace.ends_with("  at main (main.lsc:4)\n"), "{arguments:?}: {stderr}");
    }
}

/// A guessed name names what the package has, and the failure line points
/// at `lsc doc time` (S2-13; `lsc doc libraries` before it): `time.now`
/// (the package reads no clock), and `time.ParseError` (the error is the
/// built-in `ParseError`).
#[test]
fn a_missing_item_of_lsc_time_lists_the_package_items() {
    let directory = scratch("misuse");
    let items = "  help: module `lsc/time` has `Civil`, `Date`, `Timestamp`, `Zone`, `civil`, \
                 `formatDurationMs`, `formatMs`, `formatNs`, `fromEpochDay`, `fromMs`, `fromNs`, \
                 `parse`, `parseDate`, `parseDurationMs`, `parseMs`, `parseNs`, `parseZone`, `zone` \
                 and `zoneDataVersion`\n\
                 the language reference on this error: `lsc doc time`; all topics: `lsc doc`\n";
    let cases = [
        (
            "import lsc/time\n\nfn main[clock, log]():\n  _ <= log.out(time.now())\n",
            "main.lsc:4:20: error: module `lsc/time` has no item `now`: check the name, or import another module\n",
        ),
        (
            "import lsc/time\n\nfn f(r: int | time.ParseError) -> int: 0\n\nfn main(): pass\n",
            "main.lsc:3:15: error: module `lsc/time` has no item `ParseError`: check the name, or import another module\n",
        ),
    ];
    for (source, error) in cases {
        std::fs::write(directory.join("main.lsc"), source).unwrap();
        let output = invoke(&directory, &["check", "main.lsc"]);
        assert!(!output.status.success(), "{source}");
        let want = if error.contains("`now`") {
            format!("{error}{items}")
        } else {
            let types = "  help: `ParseError` is built in: write `ParseError`, without `time.`\n\
                         the language reference on this error: `lsc doc time`; all topics: `lsc doc`\n";
            format!("{error}{types}")
        };
        assert_eq!(String::from_utf8_lossy(&output.stderr), want, "{source}");
    }
}
