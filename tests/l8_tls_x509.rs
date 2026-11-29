//! lib/tls's certificate checks (docs/l8-tls.md, part 5): the strict DER
//! reader, the X.509 v3 parser, path building, the RFC 5280 checks and the
//! RFC 9525 host check, through `verifyServerChain`, with part 6's real
//! signature checks.
//!
//! The package's public API never turns a check off, so the test builds an
//! internal entry: lib/tls's own files, with lib/tls/harness/x509/stub.lsc
//! beside signature.lsc, whose `verify` and `checkServerKey` it renames
//! `realVerify` and `realCheckServerKey`, and lib/tls/harness/x509/main.lsc.
//! The stub checks the 32-byte test signatures of main.lsc's handmade
//! certificates itself and gives every other signature, each x509-limbo
//! case's among them, to the real `verify`.
//!
//! The program runs natively, then on node, plain and under
//! tests/golden_node.rs's poisoned prelude; every output must be native's,
//! byte for byte. It runs in `SHARDS` tests at once, `certificates_shard_*`,
//! each taking every `SHARDS`th case of each part below, and together
//! they run each case once (`the_shards_take_each_case_once`). It runs:
//! 1. every x509-limbo case of tests/x509-limbo/limbo.json except the ones
//!    tests/x509-limbo/skipped.txt leaves out of scope; each verdict must
//!    be the case's expected result, except for the cases the list marks
//!    as deviations, which must still deviate;
//! 2. the handmade cases, malformed DER and each check, which must all
//!    give what they expect;
//! 3. 600 mutations of a good certificate, which must each end in a value
//!    or a `TlsError`.
//!
//! A second program, lib/tls/harness/x509/bounds.lsc, builds the worst
//! chains within the bounds of docs/l8-tls.md, and the test holds the CPU
//! time of each, natively and on node, to a multiple of a baseline's.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "crdt/json.rs"]
#[allow(dead_code)]
mod json;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::os::raw::c_long;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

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

/// tests/golden_node.rs's poisoned prelude, read from that file so that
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of a PEM certificate (RFC 7468): standard base64 between the
/// BEGIN and END lines.
fn pem_der(pem: &str) -> Vec<u8> {
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let mut out = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for c in body.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            other => panic!("byte {other} in a PEM body"),
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

/// Milliseconds since 1970 of an RFC 3339 time at UTC, as x509-limbo
/// writes `validation_time`: `2024-03-01T00:00:00.999+00:00`.
fn rfc3339_ms(text: &str) -> i64 {
    let (date, rest) = text.split_once('T').unwrap();
    let mut ymd = date.split('-').map(|p| p.parse::<i64>().unwrap());
    let (y, m, d) = (ymd.next().unwrap(), ymd.next().unwrap(), ymd.next().unwrap());
    let time = rest.trim_end_matches("+00:00").trim_end_matches('Z');
    assert!(!time.contains('+') && !time.contains('-'), "{text} is not at UTC");
    let (hms, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut parts = hms.split(':').map(|p| p.parse::<i64>().unwrap());
    let (hh, mm, ss) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
    let ms: i64 = format!("{fraction:0<3}")[..3].parse().unwrap();
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    ((days * 24 + hh) * 60 + mm) * 60_000 + ss * 1000 + ms
}

/// x509-limbo's cases with no `validation_time` hold certificates valid
/// from 1970 to 2969; they run at 2026-11-02T00:00:00Z, the day of the
/// vendored commit.
const DEFAULT_TIME: &str = "2026-11-02T00:00:00Z";

/// How tests/x509-limbo/skipped.txt treats a case.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Skip {
    /// Out of lsc/tls's scope: not run.
    Scope,
    /// lsc/tls decides otherwise, on purpose: run, and its verdict must
    /// still differ from the expected one.
    Deviation,
}

/// The most lines tests/x509-limbo/skipped.txt may hold. The list may
/// only shrink: lower this when a line goes.
const MAX_SKIPPED: usize = 68;

fn skipped() -> BTreeMap<String, (Skip, String)> {
    let text = std::fs::read_to_string(root().join("tests/x509-limbo/skipped.txt")).unwrap();
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, ' ');
        let id = parts.next().unwrap().to_string();
        let kind = match parts.next().unwrap() {
            "scope" => Skip::Scope,
            "deviation" => Skip::Deviation,
            other => panic!("skipped.txt: {id}: unknown kind {other}"),
        };
        let reason = parts.next().unwrap_or("").to_string();
        assert!(!reason.is_empty(), "skipped.txt: {id} gives no reason");
        assert!(out.insert(id.clone(), (kind, reason)).is_none(), "skipped.txt lists {id} twice");
    }
    out
}

/// One x509-limbo case, as the program reads it.
struct LimboCase {
    id: String,
    success: bool,
    /// The case's lines of cases.txt (`write_cases`).
    lines: String,
}

/// Why a case is outside lsc/tls's scope by what it asks of the
/// validator, or None: a client certificate check, no host or an IP
/// address host, a maximum chain depth the caller sets, an ML-DSA
/// signature, or a CRL (docs/l8-tls.md, "Certificates (part 5)").
fn out_of_scope(case: &json::Json) -> Option<&'static str> {
    if case.field("validation_kind").str() != "SERVER" {
        return Some("a client certificate check");
    }
    match case.field("expected_peer_name") {
        json::Json::Null => return Some("no peer name"),
        name if name.field("kind").str() != "DNS" => return Some("a peer that is not a DNS name"),
        _ => {}
    }
    if !matches!(case.field("max_chain_depth"), json::Json::Null) {
        return Some("a caller-set maximum chain depth");
    }
    if case.field("features").list().iter().any(|f| f.str() == "has-mldsa") {
        return Some("an ML-DSA signature");
    }
    if !case.field("crls").list().is_empty() {
        return Some("a certificate revocation list");
    }
    None
}

/// The vendored x509-limbo file.
fn limbo_json() -> PathBuf {
    root().join("tests/x509-limbo/limbo.json")
}

/// Each case the x509-limbo file `suite` holds, in its order: every case
/// but those skipped.txt leaves out of scope. With `listed`, skipped.txt
/// must list each case `out_of_scope` names, and only cases the file
/// holds; without it (a run of the whole upstream file), those cases are
/// left out unlisted. `write_cases` writes them for the program.
fn limbo_cases(suite: &Path, skips: &BTreeMap<String, (Skip, String)>, listed: bool) -> Vec<LimboCase> {
    let text = std::fs::read_to_string(suite).unwrap();
    let suite = json::parse(&text).unwrap();
    let mut ids = BTreeSet::new();
    let mut cases = Vec::new();
    for case in suite.field("testcases").list() {
        let id = case.field("id").str().to_string();
        assert!(ids.insert(id.clone()), "limbo.json holds {id} twice");
        let scope = matches!(skips.get(&id), Some((Skip::Scope, _)));
        if let Some(why) = out_of_scope(case) {
            assert!(scope || !listed, "{id}: {why}: skipped.txt must list it as scope");
            continue;
        }
        if scope {
            continue;
        }
        let host = case.field("expected_peer_name").field("value").str().to_string();
        let time = match case.field("validation_time") {
            json::Json::Null => DEFAULT_TIME,
            t => t.str(),
        };
        let mut lines = format!("case {id} {} {host}\n", rfc3339_ms(time));
        for pem in case.field("trusted_certs").list() {
            lines.push_str(&format!("root {}\n", hex(&pem_der(pem.str()))));
        }
        lines.push_str(&format!("chain {}\n", hex(&pem_der(case.field("peer_certificate").str()))));
        for pem in case.field("untrusted_intermediates").list() {
            lines.push_str(&format!("chain {}\n", hex(&pem_der(pem.str()))));
        }
        lines.push_str("end\n");
        let success = match case.field("expected_result").str() {
            "SUCCESS" => true,
            "FAILURE" => false,
            other => panic!("{id}: expected_result {other}"),
        };
        cases.push(LimboCase { id, success, lines });
    }
    for id in skips.keys() {
        assert!(ids.contains(id) || !listed, "skipped.txt lists {id}, which limbo.json does not hold");
    }
    cases
}

/// Writes `cases` into cases.txt in `directory`, for the program.
fn write_cases(directory: &Path, cases: &[LimboCase]) {
    let lines: String = cases.iter().map(|case| case.lines.as_str()).collect();
    std::fs::write(directory.join("cases.txt"), lines).unwrap();
}

/// Writes shard.txt in `directory`: the harness's main.lsc takes every
/// `count`th handmade case and mutation from the `index`th.
fn write_shard(directory: &Path, index: usize, count: usize) {
    std::fs::write(directory.join("shard.txt"), format!("{index} {count}\n")).unwrap();
}

/// The program's directory: lib/tls's sources as one program, `pub`
/// dropped (a program has no exports), with stub.lsc beside signature.lsc
/// (`stubbed_signature`), the harness's build.lsc and `main` (a file of
/// lib/tls/harness/x509) as main.lsc, and a manifest with lib/tls's
/// dependencies and `capabilities`.
fn program(name: &str, main: &str, capabilities: &str) -> PathBuf {
    let directory = library_program(name, false, capabilities);
    let harness = root().join("lib/tls/harness/x509");
    stubbed_signature(&directory);
    std::fs::copy(harness.join("build.lsc"), directory.join("build.lsc")).unwrap();
    std::fs::copy(harness.join(main), directory.join("main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// Writes lib/tls/signature.lsc into `directory` with its `verify` named
/// `realVerify` and its `checkServerKey` named `realCheckServerKey`, and
/// lib/tls/harness/x509/stub.lsc beside it, whose `verify` checks the
/// handmade certificates' test signatures and gives every other signature
/// to `realVerify`.
fn stubbed_signature(directory: &Path) {
    let library = root().join("lib/tls");
    let source = std::fs::read_to_string(library.join("signature.lsc")).unwrap();
    let source = format!("\n{source}").replace("\npub ", "\n");
    assert_eq!(source.matches("\nfn verify(").count(), 1, "signature.lsc defines `verify` once");
    assert_eq!(
        source.matches("\nfn checkServerKey(").count(),
        1,
        "signature.lsc defines `checkServerKey` once"
    );
    let source = source
        .replace("\nfn verify(", "\nfn realVerify(")
        .replace("\nfn checkServerKey(", "\nfn realCheckServerKey(");
    std::fs::write(directory.join("signature.lsc"), &source[1..]).unwrap();
    std::fs::copy(library.join("harness/x509/stub.lsc"), directory.join("stub.lsc")).unwrap();
}

/// A directory with lib/tls's sources as one program, `pub` dropped, and
/// its manifest, which declares `capabilities`; `signature` keeps lib/tls's
/// own signature.lsc. The caller adds main.lsc and locks it.
fn library_program(name: &str, signature: bool, capabilities: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls-x509")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let library = root().join("lib/tls");
    for entry in std::fs::read_dir(&library).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if !file.ends_with(".lsc") || file == "package.lsc" || (file == "signature.lsc" && !signature) {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let source = format!("\n{source}").replace("\npub ", "\n");
        std::fs::write(directory.join(&file), &source[1..]).unwrap();
    }
    // lib/tls's manifest, as a program's, with its dependencies' paths
    // made absolute.
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    let mut manifest = manifest
        .replace("name: \"lsc/tls\"", "name: \"lsc/tls_x509_test\"")
        .replace("capabilities: []", &format!("capabilities: [{capabilities}]"));
    while let Some(at) = manifest.find("path: \"../") {
        let from = at + "path: \"".len();
        let end = from + manifest[from..].find('"').unwrap();
        let absolute = library.join(&manifest[from..end]).canonicalize().unwrap();
        manifest.replace_range(from..end, absolute.to_str().unwrap());
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    directory
}

/// Runs the program natively, then on node, plain and poisoned: every run
/// must succeed and print native's output. Gives native's.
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

/// The verdict of L8's default for nameConstraints (docs/l8-tls.md, open
/// question 4): a constraint on a form other than dNSName or iPAddress
/// fails the path.
const OTHER_FORM: &str = "constrains a form of name other than dNSName or iPAddress";

/// Holds the program's verdicts on `cases` to x509-limbo's, as
/// skipped.txt allows, and gives the counts: as expected, and deviations.
/// With `by_rule` (a run of the whole upstream file,
/// whose cases skipped.txt does not list), a case that fails by
/// `OTHER_FORM` where limbo expects success is a deviation too.
fn judge(
    output: &str,
    cases: &[LimboCase],
    skips: &BTreeMap<String, (Skip, String)>,
    by_rule: bool,
) -> (usize, usize) {
    let mut verdicts = BTreeMap::new();
    for line in output.lines().filter_map(|line| line.strip_prefix("limbo ")) {
        let (id, rest) = line.split_once(' ').unwrap();
        verdicts.insert(id.to_string(), rest.to_string());
    }
    let mut problems = Vec::new();
    let (mut passed, mut deviations) = (0, 0);
    for case in cases {
        let verdict = verdicts.get(&case.id).unwrap_or_else(|| panic!("no verdict for {}", case.id));
        let agrees = (verdict == "ok") == case.success;
        let want = if case.success { "SUCCESS" } else { "FAILURE" };
        match skips.get(&case.id).map(|(kind, _)| *kind) {
            None if agrees => passed += 1,
            None if by_rule && case.success && verdict.contains(OTHER_FORM) => deviations += 1,
            None => problems.push(format!("{}: want {want}, got {verdict}", case.id)),
            Some(Skip::Deviation) if !agrees => deviations += 1,
            Some(Skip::Deviation) => problems.push(format!(
                "{}: now gives {want}, as limbo expects: take it out of skipped.txt and lower MAX_SKIPPED",
                case.id
            )),
            Some(Skip::Scope) => unreachable!(),
        }
    }
    assert!(problems.is_empty(), "x509-limbo, {} problems:\n{}", problems.len(), problems.join("\n"));
    assert_eq!(verdicts.len(), cases.len(), "one verdict per case");
    (passed, deviations)
}

/// How many tests share the run of the harness's main.lsc, so that nextest
/// runs them at once: as one test, `certificates_on_native_and_node`, it
/// took 518 s in our CI's run of main 1379bffb on Nov 7 2026, under load,
/// the longest test of the longest Rust slice (787 s; the others took 480
/// to 550), and it was among the last 10 tests of its slice to end in 135
/// of 162 such runs. On a CI host the two node runs of the x509-limbo cases
/// took 88% of it, and the native build, which each shard makes, 12%; the
/// handmade cases and the mutations took 0.3 s on node. The slow limbo
/// cases sit together in limbo.json, so 7 shards balance better than 5,
/// 6 or 8: each shard's limbo cases take 0.85 to 1.1 times the mean.
/// Each `certificates_shard_*` test below takes one shard of the
/// x509-limbo cases, of the handmade cases and of the mutations
/// (`shard_of`); there are `SHARDS` of them. Node runs only its shard's
/// limbo cases in each process, so no run of the harness on node takes
/// every case: `lib_tls_as_it_ships_gives_the_harness_verdicts` runs all
/// of them, natively only.
const SHARDS: usize = 7;

/// The handmade cases the harness's main.lsc builds, and the mutations it
/// runs: each shard runs its share of them (`shard_of`).
const HANDMADE: usize = 266;
const MUTATIONS: usize = 600;

/// Every `SHARDS`th item from the `shard`th: the share of x509-limbo's
/// cases, or of the places of the handmade cases or the mutations, that
/// shard `shard` takes. The harness takes the place `i` when `i % count`
/// is its index (main.lsc's `takes`), the same share.
fn shard_of<T>(items: impl IntoIterator<Item = T>, shard: usize) -> Vec<T> {
    items.into_iter().skip(shard).step_by(SHARDS).collect()
}

/// The harness's main.lsc for shard `shard`, natively and on node, with
/// its share of x509-limbo's cases in cases.txt and the shard in
/// shard.txt. Every verdict is as skipped.txt allows (`judge`); none of
/// the shard's handmade cases mismatches, and the program counts the
/// shard's share of `HANDMADE`; and each of the shard's share of the
/// `MUTATIONS` ends in a value or a `TlsError`. The shards together check
/// each case and mutation once (`the_shards_take_each_case_once`).
fn certificates_shard(shard: usize) {
    let skips = skipped();
    assert!(
        skips.len() <= MAX_SKIPPED,
        "tests/x509-limbo/skipped.txt has {} lines, more than {MAX_SKIPPED}: the list may only shrink",
        skips.len()
    );
    let directory = program(&format!("certificates-{shard}"), "main.lsc", "fs.read, log");
    let cases = shard_of(limbo_cases(&limbo_json(), &skips, true), shard);
    write_cases(&directory, &cases);
    write_shard(&directory, shard, SHARDS);
    let output = same_on_native_and_node(&directory);
    let first = format!("shard {shard} of {SHARDS}");
    assert_eq!(output.lines().next(), Some(first.as_str()), "the shard the program ran:\n{output}");

    // x509-limbo: one verdict for each of the shard's cases.
    let (passed, deviations) = judge(&output, &cases, &skips, false);
    eprintln!("x509-limbo, shard {shard}: {passed} as expected, {deviations} deviations");

    // The handmade cases: the shard's share, each `handmade <place> <name>
    // <outcome>`, then the count of the shard's share and of them all.
    let handmade: Vec<&str> = output.lines().filter(|line| line.starts_with("handmade ")).collect();
    let mismatches: Vec<&&str> = handmade.iter().filter(|line| line.contains("MISMATCH")).collect();
    assert!(
        mismatches.is_empty(),
        "handmade cases:\n{}",
        mismatches.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n")
    );
    let taken = shard_of(0..HANDMADE, shard);
    let count = format!("handmade cases: {} of {HANDMADE}", taken.len());
    assert!(handmade.contains(&count.as_str()), "the count of handmade cases:\n{}", handmade.join("\n"));
    let places: Vec<usize> = handmade
        .iter()
        .filter(|line| **line != count)
        .map(|line| {
            let place = line.strip_prefix("handmade ").unwrap().split(' ').next().unwrap();
            place.parse().unwrap_or_else(|_| panic!("{line}: no place"))
        })
        .collect();
    assert_eq!(places, taken, "the places of the handmade cases:\n{}", handmade.join("\n"));

    // The mutations: each of the shard's share ended.
    let rounds: Vec<usize> = output
        .lines()
        .filter_map(|line| line.strip_prefix("fuzz "))
        .map(|line| {
            let (round, outcome) = line.split_once(' ').unwrap();
            assert!(outcome == "verified" || outcome.starts_with("alert "), "fuzz {line}");
            round.parse().unwrap()
        })
        .collect();
    assert_eq!(rounds, shard_of(0..MUTATIONS, shard), "fuzz lines:\n{output}");
}

macro_rules! certificate_shards {
    ($($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that a `certificates_shard_*` test runs.
        const CERTIFICATE_SHARDS: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                certificates_shard($shard);
            }
        )*
    };
}

certificate_shards!(
    certificates_shard_0: 0,
    certificates_shard_1: 1,
    certificates_shard_2: 2,
    certificates_shard_3: 3,
    certificates_shard_4: 4,
    certificates_shard_5: 5,
    certificates_shard_6: 6,
);

/// The `certificates_shard_*` tests take each x509-limbo case, handmade
/// case and mutation once: one test for each shard of `0..SHARDS`, and
/// those shards hold each case once, so together they check them all, as
/// one run of the harness did. Where each piece is proved: that
/// `CERTIFICATE_SHARDS` is `0..SHARDS` is the first assert here; this test
/// then checks that `shard_of` partitions the limbo cases of the vendored
/// files (`limbo_cases`), the handmade cases and the mutations. That
/// partition check reads only `shard_of`, not the program: it catches a
/// `shard_of` that drops or repeats a case, but not a program that runs
/// another share. What shows that a shard's program ran its share is in
/// `certificates_shard`, the verdict of each of its limbo cases (`judge`),
/// the `places` assert for the handmade cases and the `rounds` assert for
/// the mutations, each against what the program printed.
#[test]
fn the_shards_take_each_case_once() {
    assert_eq!(CERTIFICATE_SHARDS, (0..SHARDS).collect::<Vec<_>>());
    let ids: Vec<String> =
        limbo_cases(&limbo_json(), &skipped(), true).into_iter().map(|case| case.id).collect();
    let mut taken: Vec<&String> =
        CERTIFICATE_SHARDS.iter().flat_map(|&shard| shard_of(&ids, shard)).collect();
    taken.sort_unstable();
    let mut all: Vec<&String> = ids.iter().collect();
    all.sort_unstable();
    assert_eq!(taken, all, "x509-limbo's cases");
    for (count, what) in [(HANDMADE, "handmade cases"), (MUTATIONS, "mutations")] {
        let mut places: Vec<usize> =
            CERTIFICATE_SHARDS.iter().flat_map(|&shard| shard_of(0..count, shard)).collect();
        places.sort_unstable();
        assert_eq!(places, (0..count).collect::<Vec<_>>(), "the {what}");
    }
}

/// The vendored x509-limbo files are the ones tests/x509-limbo/README.md
/// describes: the subset of upstream's limbo.json, and the license as
/// upstream has it.
#[test]
fn vendored_limbo_files_are_as_recorded() {
    let sha256 = |file: &str| {
        let bytes = std::fs::read(root().join("tests/x509-limbo").join(file)).unwrap();
        sha256::hex(&sha256::digest(&bytes))
    };
    assert_eq!(sha256("limbo.json"), "a1352a8ef7bf1209bd553cbd581cf77130c1cdf624efc331e2e2a4b146024a8f");
    assert_eq!(sha256("LICENSE"), "aac73b3148f6d1d7111dbca32099f68d26c644c6813ae1e4f05f6579aa2663fe");
}

/// lib/tls as it ships, its own signature.lsc and no stub, with only a
/// main.lsc added that decides each x509-limbo case as `serverKey` does
/// (`verifyServerChain`, then `checkServerKey`), gives the harness's
/// verdict, message and all, for every case: the stub hands each limbo
/// signature to the real `verify`, and changes nothing else. Natively.
#[test]
fn lib_tls_as_it_ships_gives_the_harness_verdicts() {
    let skips = skipped();
    let shipped = library_program("as-shipped", true, "fs.read, log");
    std::fs::write(shipped.join("main.lsc"), AS_SHIPPED_MAIN).unwrap();
    succeeded(invoke(&shipped, &["pkg", "lock", "."]));
    let cases = limbo_cases(&limbo_json(), &skips, true);
    write_cases(&shipped, &cases);
    let output = succeeded(invoke(&shipped, &["run", "--dev", "."]));
    assert_eq!(output.lines().count(), cases.len(), "one verdict per case:\n{output}");
    let harness = program("as-shipped-harness", "main.lsc", "fs.read, log");
    write_cases(&harness, &cases);
    write_shard(&harness, 0, 1);
    let stubbed = succeeded(invoke(&harness, &["run", "--dev", "."]));
    let stubbed: Vec<&str> = stubbed.lines().filter(|line| line.starts_with("limbo ")).collect();
    assert_eq!(output.lines().collect::<Vec<_>>(), stubbed, "lib/tls as it ships against the harness");
    let pinned = pinned_leaves(&limbo_json());
    let verified = output.lines().filter(|line| line.ends_with(" ok")).count();
    assert!(verified > pinned.len() + 50, "only {verified} cases verify:\n{output}");
}

/// The certificates of the fixes of Nov 5 2026
/// (docs/l8-tls.md, decisions 15 to 17), each signed for real by Python's
/// `cryptography` (a script wrote cases.txt and expect.txt; the repo keeps
/// no Python tooling, so `git show 1e66f9c7:tests/x509-audit/gen.py` has
/// it): RSA algorithms with absent parameters, keyUsage in DER and
/// not, and ECDSA with a hash other than the key's curve's. lib/tls as it
/// ships decides each as `serverKey` does, natively and on node, plain
/// and poisoned, and each verdict is expect.txt's: `ok`, or `fail` and
/// the alert.
#[test]
fn audit_certificates_as_lib_tls_ships() {
    let audit = root().join("tests/x509-audit");
    let shipped = library_program("audit", true, "fs.read, log");
    std::fs::write(shipped.join("main.lsc"), AS_SHIPPED_MAIN).unwrap();
    std::fs::copy(audit.join("cases.txt"), shipped.join("cases.txt")).unwrap();
    succeeded(invoke(&shipped, &["pkg", "lock", "."]));
    let output = same_on_native_and_node(&shipped);
    let mut verdicts = BTreeMap::new();
    for line in output.lines() {
        let (id, verdict) = line.strip_prefix("limbo ").unwrap().split_once(' ').unwrap();
        assert!(verdicts.insert(id, verdict).is_none(), "two verdicts for {id}");
    }
    let expected = std::fs::read_to_string(audit.join("expect.txt")).unwrap();
    let mut problems = Vec::new();
    for line in expected.lines() {
        let (id, want) = line.split_once(' ').unwrap();
        let got = verdicts.remove(id).unwrap_or("no verdict");
        let agrees = if want == "ok" { got == "ok" } else { got.starts_with(&format!("{want} ")) };
        if !agrees {
            problems.push(format!("{id}: want {want}, got {got}"));
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
    assert!(verdicts.is_empty(), "verdicts for cases expect.txt does not list: {verdicts:?}");
    assert_eq!(expected.lines().count(), 27, "the count of cases");
}

/// Exact copies of a certificate cost the path search nothing
/// (lib/tls/chain.lsc, bound 6): the fuzz campaign's
/// tests/l8_tls_fuzz/repeated-cas.txt, x509-limbo's
/// pathological::intermediate-cycle-same-logical-ca with its two CAs sent
/// 10 and 9 times, spent the whole budget of 100 signature checks, 0.42 s
/// natively and 37 s on node on a CI host. As lib/tls ships, natively and on
/// node, it gets the verdict of the same chain with one copy of each, and
/// so does that chain with its root listed 20 times: a signature that
/// does not verify (42), never the end of the budget.
#[test]
fn exact_copies_of_certificates_cost_the_search_nothing() {
    let saved = std::fs::read_to_string(root().join("tests/l8_tls_fuzz/repeated-cas.txt")).unwrap();
    let text = |hex: &str| -> String {
        let bytes: Vec<u8> =
            (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        String::from_utf8(bytes).unwrap()
    };
    let (mut host, mut now, mut roots, mut chain) = (String::new(), String::new(), Vec::new(), Vec::new());
    for line in saved.lines() {
        let (kind, field) = line.split_once(' ').unwrap();
        match kind {
            "target" => assert_eq!(text(field), "limbo"),
            "host" => host = text(field),
            "now" => now = text(field),
            "root" => roots.push(field.to_string()),
            "chain" => chain.push(field.to_string()),
            other => panic!("{other}: a line repeated-cas.txt does not hold"),
        }
    }
    let mut seen = BTreeSet::new();
    let once: Vec<String> = chain.iter().filter(|der| seen.insert(der.to_string())).cloned().collect();
    assert_eq!((chain.len(), once.len(), roots.len()), (20, 3, 1), "the leaf and the copies of two CAs");
    let case = |id: &str, roots: &[String], chain: &[String]| -> String {
        let mut out = format!("case {id} {now} {host}\n");
        out.extend(roots.iter().map(|der| format!("root {der}\n")));
        out.extend(chain.iter().map(|der| format!("chain {der}\n")));
        out + "end\n"
    };
    let cases = case("copies", &roots, &chain)
        + &case("once", &roots, &once)
        + &case("roots-copied", &vec![roots[0].clone(); 20], &once);
    let shipped = library_program("copies", true, "fs.read, log");
    std::fs::write(shipped.join("main.lsc"), AS_SHIPPED_MAIN).unwrap();
    std::fs::write(shipped.join("cases.txt"), cases).unwrap();
    succeeded(invoke(&shipped, &["pkg", "lock", "."]));
    let output = same_on_native_and_node(&shipped);
    let verdicts: Vec<(&str, &str)> =
        output.lines().map(|line| line.strip_prefix("limbo ").unwrap().split_once(' ').unwrap()).collect();
    let ids: Vec<&str> = verdicts.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, ["copies", "once", "roots-copied"], "{output}");
    let once_verdict = verdicts[1].1;
    assert!(once_verdict.starts_with("fail 42 a certificate's signature does not verify"), "{output}");
    for (id, verdict) in &verdicts {
        assert_eq!(*verdict, once_verdict, "{id}: the verdict differs from the chain with one copy of each");
    }
}

/// The ids of the x509-limbo cases whose server certificate is one of
/// their trusted roots.
fn pinned_leaves(suite: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(suite).unwrap();
    let suite = json::parse(&text).unwrap();
    let mut out = BTreeSet::new();
    for case in suite.field("testcases").list() {
        let leaf = pem_der(case.field("peer_certificate").str());
        if case.field("trusted_certs").list().iter().any(|pem| pem_der(pem.str()) == leaf) {
            out.insert(case.field("id").str().to_string());
        }
    }
    out
}

/// The program for `lib_tls_as_it_ships_gives_the_harness_verdicts`: each
/// case of cases.txt as lib/tls/harness/x509/main.lsc's `limbo` decides
/// it, with lib/tls's own `verify` and `checkServerKey`.
const AS_SHIPPED_MAIN: &str = r#"fn main[fs.read, log]() -> null | IoError:
  read <= fs.readTextStrict("cases.txt")
  text = read!
  let id = ""
  let host = ""
  let now_ms = 0
  let mut chain: List<Bytes> = []
  let mut roots: List<Certificate> = []
  for line in text.split("\n"):
    parts = line.split(" ")
    kind = parts.get(0) ?: ""
    field = parts.get(1) ?: ""
    if kind == "case":
      now id = field
      when = int.parse(parts.get(2) ?: "0")
      now now_ms = if when is int: when else: 0
      now host = parts.get(3) ?: ""
      now chain = []
      now roots = []
    elif kind == "root":
      root = parseCertificate(Bytes.fromHex(field) ?: Bytes.withCapacity(0))
      if root is Certificate: now roots.push(root)
    elif kind == "chain":
      now chain.push(Bytes.fromHex(field) ?: Bytes.withCapacity(0))
    elif kind == "end":
      got = verifyServerChain(chain, host, roots, now_ms)
      if got is TlsError:
        _ <= log.out("limbo " + id + " fail " + got.alert.text() + " " + got.message)
      else:
        key = checkServerKey(got.spki)
        if key is TlsError:
          _ <= log.out("limbo " + id + " fail " + key.alert.text() + " " + key.message)
        else:
          _ <= log.out("limbo " + id + " ok")
  null
"#;

/// The cases of the whole upstream x509-limbo file within this suite's
/// scope, natively. `LIMBO_JSON` names upstream's limbo.json
/// (tests/x509-limbo/README.md).
#[test]
#[ignore = "needs LIMBO_JSON (tests/x509-limbo/README.md)"]
fn whole_upstream_limbo() {
    let suite =
        PathBuf::from(std::env::var_os("LIMBO_JSON").expect("LIMBO_JSON names upstream's limbo.json"));
    let skips = skipped();
    let directory = program("whole-limbo", "main.lsc", "fs.read, log");
    let cases = limbo_cases(&suite, &skips, false);
    write_cases(&directory, &cases);
    write_shard(&directory, 0, 1);
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    let (passed, deviations) = judge(&output, &cases, &skips, true);
    eprintln!("whole x509-limbo: {passed} as expected, {deviations} deviations");
}

/// lib/tls/harness/x509/bounds.lsc's chains, each within every bound of
/// docs/l8-tls.md ("The checks", item 9), and the verdict of each: the end
/// of the program's line, after the counts. The first is the baseline.
const BOUNDS: [(&str, &str); 6] = [
    ("baseline-names", "ok"),
    ("name-constraints-unused", "ok"),
    ("extensions-unused", "ok"),
    ("constraint-comparisons", "ok"),
    ("constraint-comparisons-over", "fail 42 the name constraints take more than 250000 comparisons"),
    ("long-names-search", "fail 42 the chain needs more than 100 signature checks"),
];

/// A run of the program for one chain (its start, building the chain,
/// and 4 verifications) may take this many times the baseline run's CPU
/// time, user plus system, on the same host and target. The baseline,
/// unused leaves full of dNSNames, has always parsed in time in proportion
/// to its length, so the ratio does not depend on how fast or busy the
/// host is.
///
/// On the Mac (Nov 4 2026, load average 48), the baseline took 0.07 to
/// 0.09 s natively and 1.4 s on node, and a CI host took about three times
/// that. These are the other runs' ratios to it, after a later round of fixes
/// and before them (lib/tls at 2c8c2915: a nameConstraints
/// parse and a duplicate-extension check that took time in the square of
/// a certificate's length, and a search that read every candidate's
/// Name):
///
/// | chain | native | before | node | before |
/// | --- | --- | --- | --- | --- |
/// | name-constraints-unused | 1.0 | 59 | 0.75 | 3.7 |
/// | extensions-unused | 1.2 | 14 | 0.55 | 2.1 |
/// | constraint-comparisons | 1.2 | 16 | 0.4 | 1.2 |
/// | long-names-search | 0.4 | 1.5 | 0.65 | 1.0 |
///
/// So the native ratio catches each of the three quadratic steps, and the
/// node ratio catches only a larger blow-up: node's start and its cost per
/// element hide a factor of a few.
const NATIVE_RATIO: u32 = 5;
const NODE_RATIO: u32 = 4;

/// The most CPU time the baseline itself may take, natively and on node:
/// over ten times what that CI host takes, so that it fails only when the
/// baseline's own parse stops being linear.
const NATIVE_BASELINE_LIMIT: Duration = Duration::from_secs(4);
const NODE_BASELINE_LIMIT: Duration = Duration::from_secs(40);

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [c_long; 14],
}

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

fn seconds(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}

/// Runs `command` to the end and gives its stdout, its stderr and its own
/// CPU time, user plus system, as tests/m26.rs measures it: a wall-clock
/// bound fails on a loaded host, and wait4 counts only this child.
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn cpu_timed(mut command: Command) -> (String, String, Duration) {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        bytes
    });
    // The pointers are aligned, initialized, and valid for the entire call.
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    assert_eq!(unsafe { wait4(pid, &mut status, 0, &mut usage) }, pid);
    let time = seconds(&usage.user) + seconds(&usage.system);
    let status = ExitStatus::from_raw(status);
    let stdout = String::from_utf8(stdout.join().unwrap()).unwrap();
    let stderr = String::from_utf8(stderr.join().unwrap()).unwrap();
    assert!(status.success(), "{command:?}: {status:?}\nstdout:\n{stdout}\nstderr:\n{stderr}");
    (stdout, stderr, time)
}

/// Holds the bounds program's output for the chain `name` to `verdict`.
fn check_bound_verdict(output: &str, name: &str, verdict: &str) {
    let line = output.strip_suffix('\n').unwrap_or(output);
    assert!(!line.contains('\n'), "one line for {name}:\n{output}");
    let rest = line.strip_prefix(&format!("bound {name} ")).unwrap_or_else(|| panic!("{line}: want {name}"));
    // `<n> certificates <m> bytes <verdict>`.
    let mut words = rest.splitn(5, ' ');
    let count: usize = words.next().unwrap().parse().unwrap();
    assert_eq!(words.next(), Some("certificates"), "{line}");
    let bytes: usize = words.next().unwrap().parse().unwrap();
    assert_eq!(words.next(), Some("bytes"), "{line}");
    assert!(count <= 64 && bytes <= 262_144, "{line}: past the bounds of 64 certificates and 262,144 bytes");
    assert_eq!(words.next(), Some(verdict), "{line}");
}

/// Runs the bounds program for each chain of `BOUNDS` on one target,
/// `command` making the command for a chain: the baseline first and
/// again last. Gives each chain's output and CPU time, and the baseline's,
/// the larger of its two runs.
fn bound_runs(target: &str, command: &dyn Fn(&str) -> Command) -> (Vec<(String, Duration)>, Duration) {
    let mut runs = Vec::new();
    for (name, verdict) in BOUNDS {
        let (output, times, cpu) = cpu_timed(command(name));
        eprintln!("bounds, {target}: {name}: {cpu:?} CPU ({})", times.trim());
        check_bound_verdict(&output, name, verdict);
        runs.push((output, cpu));
    }
    let (baseline, _) = BOUNDS[0];
    let (_, times, again) = cpu_timed(command(baseline));
    eprintln!("bounds, {target}: {baseline} again: {again:?} CPU ({})", times.trim());
    let baseline = runs[0].1.max(again);
    (runs, baseline)
}

/// The worst chains within the bounds end, natively and on node, each in
/// CPU time under its ratio to the baseline (`NATIVE_RATIO`,
/// `NODE_RATIO`): no step of the checks takes time in the square of its
/// input, and the search reads no Name per candidate. The verdicts are the
/// same on both targets.
#[test]
fn the_worst_chains_in_the_bounds_end_quickly() {
    let directory = program("bounds", "bounds.lsc", "log, clock, args");
    let executable = directory.join("bounds");
    succeeded(invoke(&directory, &["build", "--dev", ".", "-o", executable.to_str().unwrap()]));
    let native = |name: &str| {
        let mut command = Command::new(&executable);
        command.arg(name).current_dir(&directory);
        command
    };
    let mut slow = Vec::new();
    let (native_runs, baseline) = bound_runs("native", &native);
    assert!(baseline < NATIVE_BASELINE_LIMIT, "the baseline took {baseline:?} of CPU natively");
    for ((name, _), (_, cpu)) in BOUNDS.iter().zip(&native_runs).skip(1) {
        if *cpu > baseline * NATIVE_RATIO {
            slow.push(format!(
                "{name}: {cpu:?} of CPU natively, more than {NATIVE_RATIO} times the baseline's {baseline:?}"
            ));
        }
    }
    if node_available() {
        let script = directory.join("bounds.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        let node = |name: &str| {
            let mut command = Command::new("node");
            command.arg(&script).arg(name).current_dir(&directory);
            command
        };
        let (node_runs, baseline) = bound_runs("node", &node);
        assert!(baseline < NODE_BASELINE_LIMIT, "the baseline took {baseline:?} of CPU on node");
        for (((name, _), (output, cpu)), (native, _)) in BOUNDS.iter().zip(&node_runs).zip(&native_runs) {
            assert_eq!(output, native, "{name}: node's verdict");
            if *cpu > baseline * NODE_RATIO {
                slow.push(format!(
                    "{name}: {cpu:?} of CPU on node, more than {NODE_RATIO} times the baseline's {baseline:?}"
                ));
            }
        }
    } else {
        eprintln!("skipping the node runs: `node` is not on PATH");
    }
    assert!(slow.is_empty(), "chains past their CPU limits:\n{}", slow.join("\n"));
}
