//! The pure LightScript JSON package, exercised through the package-aware CLI.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

fn workspace(name: &str, manifest: &str, source: &str, relative_dependency: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    let manifest = manifest
        .replace(&format!("path: \"{relative_dependency}\""), &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

#[test]
fn tables_accessors_writer_and_round_trips() {
    let directory = workspace(
        "cases",
        include_str!("../lib/json/tests/package.lsc"),
        include_str!("../lib/json/tests/main.lsc"),
        "..",
    );
    assert_eq!(succeeded(invoke(&directory, &["run", "."])), "json cases passed\n");
}

/// The same cases built for node: `quote` there is quote.js.lsc's, so its
/// escapes (every control, a quote, a backslash, astral characters, a lone
/// surrogate's bytes read lossily) are held to the same reference as
/// native's quote.native.lsc.
#[test]
fn tables_accessors_writer_and_round_trips_on_node() {
    let directory = workspace(
        "cases-node",
        include_str!("../lib/json/tests/package.lsc"),
        include_str!("../lib/json/tests/main.lsc"),
        "..",
    );
    assert_eq!(succeeded(invoke(&directory, &["run", "--target", "node", "."])), "json cases passed\n");
}

/// RFC 8785 section 3.2.3: object members sort by their names' UTF-16 code
/// units. `jcs` sorts thousands of keys, drawn from characters whose UTF-8
/// byte order and UTF-16 unit order differ (U+E000 is EE 80 80 in UTF-8 but
/// the unit E000; U+1F600 is F0 9F 98 80 but the units D83D DE00), in the
/// same order as Rust's `encode_utf16` comparison, and in well under a
/// second: the selection sort it replaced took quadratic time.
#[test]
fn jcs_sorts_thousands_of_keys_by_utf16_code_units_quickly() {
    const KEYS: usize = 20_000;
    let alphabet = [
        'a',
        'b',
        'Z',
        '~',
        '\u{e9}',
        '\u{d7ff}',
        '\u{e000}',
        '\u{fb33}',
        '\u{ffff}',
        '\u{10000}',
        '\u{1f600}',
        '\u{10ffff}',
    ];
    // A fixed linear congruential generator: the same keys on every run.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize
    };
    let mut seen = std::collections::HashSet::new();
    let mut members = Vec::new();
    while members.len() < KEYS {
        let length = 1 + next() % 6;
        let key: String = (0..length).map(|_| alphabet[next() % alphabet.len()]).collect();
        if seen.insert(key.clone()) {
            members.push((key, members.len()));
        }
    }
    let input = format!(
        "{{{}}}",
        members.iter().map(|(key, value)| format!("\"{key}\":{value}")).collect::<Vec<_>>().join(",")
    );
    let mut sorted = members.clone();
    sorted.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    let expected = format!(
        "{{{}}}",
        sorted.iter().map(|(key, value)| format!("\"{key}\":{value}")).collect::<Vec<_>>().join(",")
    );
    // The two orders differ on this input, so the check below tells them apart.
    let mut by_bytes = members.clone();
    by_bytes.sort();
    assert_ne!(by_bytes, sorted, "the keys must sort differently by UTF-8 bytes");

    let directory = workspace(
        "jcs-keys",
        include_str!("../lib/json/tests/jcs-keys/package.lsc"),
        include_str!("../lib/json/tests/jcs-keys/main.lsc"),
        "../..",
    );
    std::fs::write(directory.join("input.json"), &input).unwrap();
    let output = succeeded(invoke(&directory, &["run", ".", "--", "input.json", "output.json"]));
    let jcs_ms: u64 = output.trim().strip_prefix("jcs_ms=").unwrap().parse().unwrap();
    let canonical = std::fs::read_to_string(directory.join("output.json")).unwrap();
    assert!(canonical == expected, "jcs key order differs from UTF-16 code unit order");
    eprintln!("jcs: {KEYS} keys in {jcs_ms} ms");
    assert!(jcs_ms < 5_000, "jcs took {jcs_ms} ms to sort {KEYS} keys");
}

/// An accessor's error is a fallback in a loop over a large list, as in
/// a consumer's `v = doc.getString(i, k); if v is json.JsonError: ""`, and
/// `getXOr` gives its fallback for JSON null: both stay linear in the
/// document. `tests/json_typed/fallbacks.lsc` reads 100,000 items, with
/// 400,000 fallbacks and 300,000 errors, each error with its path. When a
/// path was found by stepping through siblings from the root, 80,000
/// `getStringOr` fallbacks took 15 s; now this takes well under a second.
#[test]
fn error_fallbacks_over_a_large_list_stay_linear_quickly() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("fallbacks-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("json_typed/fallbacks.lsc")).unwrap();
    let output = succeeded(invoke(&directory, &["run", "main.lsc"]));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(
        lines.first().copied(),
        Some("400000 fallbacks, 300000 errors, the last at $[99999].id expected string, found number"),
        "{output}"
    );
    let ms: u64 = lines.get(1).and_then(|l| l.strip_prefix("ms=")).unwrap().parse().unwrap();
    eprintln!("fallbacks: 100000 items in {ms} ms");
    assert!(ms < 5_000, "100000 items of fallbacks took {ms} ms");
}

#[test]
fn ten_mebibytes_of_json_lines_round_trip_byte_for_byte() {
    let directory = workspace(
        "benchmark",
        include_str!("../lib/json/tests/benchmark/package.lsc"),
        include_str!("../lib/json/tests/benchmark/main.lsc"),
        "../..",
    );
    let mut input = String::with_capacity(10 * 1024 * 1024 + 256);
    let mut lines = 0;
    while input.len() < 10 * 1024 * 1024 {
        // Already canonical: comparison checks every byte without a JSON dependency.
        // IDs vary; nesting, UTF-8, escaped text, fractions and exponents occur on every line.
        writeln!(
            input,
            "{{\"id\":{lines},\"nested\":[[1,2],{{\"ok\":true,\"nil\":null}}],\"text\":\"line\\nquote\\\"slash\\\\ café 😀\",\"value\":-12.5,\"small\":1e-7}}"
        )
        .unwrap();
        lines += 1;
    }
    std::fs::write(directory.join("input.jsonl"), &input).unwrap();
    let output = succeeded(invoke(&directory, &["run", ".", "--", "input.jsonl", "output.jsonl"]));
    let metrics: Vec<_> = output.lines().collect();
    assert_eq!(metrics.len(), 4, "{output}");
    assert_eq!(metrics[0], format!("bytes={}", input.len()));
    assert_eq!(metrics[1], format!("lines={lines}"));
    let parse_ms: u64 = metrics[2].strip_prefix("parse_ms=").unwrap().parse().unwrap();
    let parse_write_ms: u64 = metrics[3].strip_prefix("parse_write_ms=").unwrap().parse().unwrap();
    assert_eq!(std::fs::read(directory.join("output.jsonl")).unwrap(), input.as_bytes());
    eprintln!(
        "JSON: {} bytes, {lines} lines; parse {parse_ms} ms; parse/write {parse_write_ms} ms",
        input.len()
    );
}

/// `lsc check` on a program that imports the `lsc/json` built into lsc,
/// with this body after `doc = json.parse("{}")!`: its standard error.
fn checked(name: &str, body: &str) -> String {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = format!(
        "import lsc/json\n\nfn main[log]() -> null | json.JsonError:\n  doc = json.parse(\"{{}}\")!\n{body}  null\n"
    );
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    let output = invoke(&directory, &["check", "main.lsc"]);
    assert!(!output.status.success(), "{name}: the check passed");
    String::from_utf8(output.stderr).unwrap()
}

/// `doc.getString(i, key) ?: ""` keeps the error, since `?:` replaces only
/// `null`. The error at
/// that `?:` gets a first help line that writes the call as `getStringOr`,
/// with the call's own arguments, and as `optString` with `!`.
#[test]
fn a_fallback_on_a_json_reader_names_get_or_and_opt() {
    let cases = [
        (
            "typed",
            "  name: str = doc.getString(doc.root(), \"name\") ?: \"\"\n  _ <= log.out(name)\n",
            "expected `str`, found `str | lsc/json.JsonError`",
            "`?:` replaces only `null`, and `doc.getString(doc.root(), \"name\")` is `str | lsc/json.JsonError`: write `doc.getString(doc.root(), \"name\") catch \"\"`, which replaces the error, or, for `\"\"` wherever `getString` gives an error or finds `null`, write `doc.getStringOr(doc.root(), \"name\", \"\")`; to pass up the error for a value of another kind, write `doc.optString(doc.root(), \"name\")! ?: \"\"`",
        ),
        (
            "printed",
            "  _ <= log.out(doc.getInt(0, \"n\") ?: -1)\n",
            "cannot print a value of type `int | lsc/json.JsonError`",
            "`?:` replaces only `null`, and `doc.getInt(0, \"n\")` is `int | lsc/json.JsonError`: write `doc.getInt(0, \"n\") catch -1`, which replaces the error, or, for `-1` wherever `getInt` gives an error or finds `null`, write `doc.getIntOr(0, \"n\", -1)`; to pass up the error for a value of another kind, write `doc.optInt(0, \"n\")! ?: -1`",
        ),
        (
            "optional",
            "  on: bool = doc.optBool(0, \"on\") ?: false\n  _ <= log.out(on)\n",
            "expected `bool`, found `bool | lsc/json.JsonError`",
            "`?:` replaces only `null`, and `doc.optBool(0, \"on\")` is `bool | lsc/json.JsonError | null`: pass the error up first, as in `doc.optBool(0, \"on\")! ?: false`, or write `doc.getBoolOr(0, \"on\", false)`, which gives `false` for a value of another kind too",
        ),
    ];
    for (name, body, error, help) in cases {
        let stderr = checked(name, body);
        let first = stderr.lines().next().unwrap_or("");
        assert!(first.ends_with(&format!("error: {error}")), "{name}:\n{stderr}");
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(lines.get(1).copied(), Some(format!("  help: {help}").as_str()), "{name}:\n{stderr}");
    }
    // The suggested calls compile, and `?:` on a value that can be `null`
    // and holds no error gets no such line.
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("suggested-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = "import lsc/json\n\nfn main[log]() -> null | json.JsonError:\n  doc = json.parse(\"{\\\"n\\\": 2}\")!\n  name: str = doc.getStringOr(doc.root(), \"name\", \"\")\n  _ <= log.out(name)\n  caught: str = doc.getString(doc.root(), \"name\") catch \"-\"\n  _ <= log.out(caught)\n  _ <= log.out(doc.getIntOr(0, \"n\", -1))\n  on: bool = doc.optBool(0, \"on\")! ?: false\n  _ <= log.out(on)\n  _ <= log.out(doc.get(0, \"n\") ?: -1)\n  null\n";
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    assert_eq!(succeeded(invoke(&directory, &["run", "main.lsc"])), "\n-\n2\nfalse\n1\n");
}

/// An unknown method of `json.Doc` ends with the topic that lists every
/// reader: `lsc doc json`.
#[test]
fn an_unknown_doc_method_names_lsc_doc_json() {
    let stderr = checked("unknown", "  _ <= log.out(doc.getStringOrDefault(0, \"k\", \"\"))\n");
    assert!(stderr.contains("unknown method `getStringOrDefault` for `lsc/json.Doc`"), "{stderr}");
    assert_eq!(
        stderr.lines().last(),
        Some("the language reference on this error: `lsc doc json`; all topics: `lsc doc`"),
        "{stderr}"
    );
    let topic = invoke(Path::new(env!("CARGO_MANIFEST_DIR")), &["doc", "json"]);
    let text = succeeded(topic);
    for reader in
        ["getStringOr", "getIntOr", "getFloatOr", "getBoolOr", "optString", "optInt", "optFloat", "optBool"]
    {
        assert!(text.contains(reader), "`lsc doc json` does not name `{reader}`");
    }
}

/// Reading every member of a wide object is linear through `doc.members`
/// and `doc.memberIndex`: `tests/json_typed/wide_object.lsc` reads each of a
/// 20,000-member object's members once through each, in about 28 ms on
/// a build host. The same read as a loop of `doc.getString(o, key)`, which scans,
/// took 6.8 s (a service's scheduler tick took minutes); the
/// bound is far under that.
#[test]
fn every_member_of_a_wide_object_is_read_in_linear_time() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("wide-object-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("json_typed/wide_object.lsc")).unwrap();
    let output = succeeded(invoke(&directory, &["run", "main.lsc"]));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.first().copied(), Some("40000 of 40000 found, absent true"), "{output}");
    let ms: u64 = lines.get(1).and_then(|l| l.strip_prefix("ms=")).unwrap().parse().unwrap();
    eprintln!("wide object: 20000 members read twice in {ms} ms");
    assert!(ms < 500, "reading 20000 members twice took {ms} ms");
}

/// A host string on JS can hold a lone surrogate, which no String
/// LightScript makes can: quote.js.lsc writes U+FFFD for one, as the Bytes
/// path did before it and as native would, whether or not a character to
/// escape is beside it. A node library's export refuses such a string
/// ("expected a well-formed string"), so the check reaches the built
/// `quote` itself, as a DOM value reaches it inside a page: the built
/// module, with one export added for `$f_lsc_mjson_mquote` (js_gen's name for
/// lsc/json's `quote`). It also checks that the export refuses the string.
#[test]
fn quote_on_node_writes_a_lone_surrogate_as_u_fffd() {
    if Command::new("node").arg("--version").output().is_err() {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
        return;
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l1-json")
        .join(format!("lone-surrogate-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import lsc/json\n\npub fn q(s: str) -> str:\n  json.quote(s)\n",
    )
    .unwrap();
    succeeded(invoke(&directory, &["build", "--target", "node", "main.lsc", "-o", "q.mjs"]));
    let built = std::fs::read_to_string(directory.join("q.mjs")).unwrap();
    assert!(built.contains("function $f_lsc_mjson_mquote("), "js_gen's name for json.quote moved");
    std::fs::write(
        directory.join("raw.mjs"),
        format!("{built}\nexport {{ $f_lsc_mjson_mquote as rawQuote }};\n"),
    )
    .unwrap();
    let script = r#"
import { q } from "./q.mjs";
import { rawQuote } from "./raw.mjs";
const cases = [
  ["\ud800", '"\ufffd"'],
  ["a\udc00b", '"a\ufffdb"'],
  ["\ud800\"", '"\ufffd\\\""'],
  ["\n\udfff\u0001", '"\\n\ufffd\\u0001"'],
  ["\ud83d\ude00\"", '"\ud83d\ude00\\\""'],
];
let failed = 0;
for (const [input, want] of cases) {
  let got;
  try { got = rawQuote(input); } catch (e) { got = "threw " + e; }
  if (got !== want) { failed++; console.log("case", JSON.stringify(input), "got", JSON.stringify(got), "want", JSON.stringify(want)); }
}
let refused = false;
try { q("\ud800"); } catch (e) { refused = e instanceof TypeError; }
if (!refused) { failed++; console.log("the export took a lone surrogate"); }
if (q("a\"") !== '"a\\""') { failed++; console.log("the export's quote is wrong"); }
console.log(failed === 0 ? "ok" : "failed " + failed);
"#;
    std::fs::write(directory.join("check.mjs"), script).unwrap();
    let out = Command::new("node").arg("check.mjs").current_dir(&directory).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "ok\n",
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
