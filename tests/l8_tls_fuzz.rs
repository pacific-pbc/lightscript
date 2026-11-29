//! lsc/tls's fuzzer (docs/l8-tls.md, part 8): fuzz/tls, a seeded,
//! deterministic mutation fuzzer written in LightScript, of lib/tls_client's
//! handshake and session and of lib/tls's DER, X.509, path, PEM,
//! CertificateVerify and X25519 code. Each input must end in a value or a
//! `TlsError` within the step bound (no crash, and no iteration that runs
//! past `HANG`), and each target's checks must hold (fuzz/tls/main.lsc).
//!
//! The test builds the program as tests/l8_tls_handshake.rs builds its
//! internal entry: lib/tls_client's sources with `pub` dropped and its two
//! hooks renamed `realServerPublicKey` and `realVerify`, which
//! fuzz/tls/hooks.lsc wraps; lib/tls_client/harness/handshake's common.lsc,
//! trace.lsc and server.lsc; lib/tls_client/harness/real's pki.lsc; and
//! fuzz/tls's files, each but main.lsc named `fz_<name>`. It writes the
//! corpus, cases.txt: every case of tests/x509-limbo/limbo.json and each
//! real server's chain of fuzz/tls/corpus.
//!
//! 1. `fixed_count_runs_agree_on_native_and_node` runs each target a fixed
//!    number of iterations natively and on node (under tests/golden_node.rs's
//!    poisoned prelude): every run must end, report no violation, reach the
//!    deep paths, and give the same digest of every outcome on both.
//! 2. `dumped_inputs_replay` dumps inputs and replays them: the regression
//!    tests and the campaign's minimiser rest on this.
//! 3. `campaign` (ignored) runs many workers for a time and saves each
//!    crash, hang and violation, a crash or hang minimised; its settings are
//!    environment variables, read in `CampaignSettings::from_env`.
//! 4. Each `regression_*` test replays an input that a campaign found: one
//!    that still fails is ignored with the reason until the fix lands
//!    (docs/l8-tls.md, "Risks and open questions").
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "crdt/json.rs"]
#[allow(dead_code)]
mod json;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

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

/// The script under the poisoned prelude, and then the gate that lets node
/// 26's own `diffieHellman`, which lib/tls/x25519.lsc reaches through
/// `crypto.x25519`, write a key's slot (tests/l8_crypto/node-key-gate.js),
/// as tests/l8_tls.rs's `poisoned` does.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    const NODE_KEY_GATE: &str = include_str!("l8_crypto/node-key-gate.js");
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{NODE_KEY_GATE}\n{after}", poison_prelude()))
        .unwrap();
    out
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls-fuzz")
        .join(format!("{name}-{}", std::process::id()));
    if directory.exists() {
        std::fs::remove_dir_all(&directory).unwrap();
    }
    std::fs::create_dir_all(&directory).unwrap();
    directory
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
/// writes `validation_time` (tests/l8_tls_x509.rs's).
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

/// tests/l8_tls_x509.rs's time for x509-limbo's cases with no
/// `validation_time`.
const DEFAULT_TIME: &str = "2026-11-02T00:00:00Z";

/// The corpus as the program reads it (fuzz/tls/certs.lsc, `fzReadCases`):
/// a case a block of `case <id> <now_ms> <host>`, `root <hex>` lines,
/// `chain <hex>` lines (the leaf first) and `end`.
///
/// 1. Every case of tests/x509-limbo/limbo.json, out of scope or not: the
///    fuzzer reads their certificates, whatever the case asks. A case with
///    no DNS peer name takes example.com.
/// 2. Each file of fuzz/tls/corpus, sorted by name: `# host: ` and
///    `# time: ` comment lines, the chain's PEM blocks, then after a
///    `# roots` line the roots' blocks.
fn cases_text() -> String {
    let mut lines = String::new();
    let text = std::fs::read_to_string(root().join("tests/x509-limbo/limbo.json")).unwrap();
    let suite = json::parse(&text).unwrap();
    let mut count = 0;
    for case in suite.field("testcases").list() {
        let id = case.field("id").str();
        let name = case.field("expected_peer_name");
        let host = match name {
            json::Json::Null => "example.com",
            name if name.field("kind").str() == "DNS" => name.field("value").str(),
            _ => "example.com",
        };
        let time = match case.field("validation_time") {
            json::Json::Null => DEFAULT_TIME,
            t => t.str(),
        };
        lines.push_str(&format!("case limbo:{id} {} {host}\n", rfc3339_ms(time)));
        for pem in case.field("trusted_certs").list() {
            lines.push_str(&format!("root {}\n", hex(&pem_der(pem.str()))));
        }
        lines.push_str(&format!("chain {}\n", hex(&pem_der(case.field("peer_certificate").str()))));
        for pem in case.field("untrusted_intermediates").list() {
            lines.push_str(&format!("chain {}\n", hex(&pem_der(pem.str()))));
        }
        lines.push_str("end\n");
        count += 1;
    }
    assert!(count >= 200, "limbo.json holds {count} cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(root().join("fuzz/tls/corpus"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "pem"))
        .collect();
    files.sort();
    assert!(files.len() >= 10, "fuzz/tls/corpus holds {} chains", files.len());
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let (mut host, mut time) = (None, None);
        let (mut chain, mut roots) = (Vec::new(), Vec::new());
        let mut in_roots = false;
        let mut block: Option<String> = None;
        for line in text.lines() {
            if let Some(h) = line.strip_prefix("# host: ") {
                host = Some(h.to_string());
            } else if let Some(t) = line.strip_prefix("# time: ") {
                time = Some(t.parse::<i64>().unwrap());
            } else if line == "# roots" {
                in_roots = true;
            } else if line.starts_with("-----BEGIN ") {
                block = Some(String::new());
            } else if line.starts_with("-----END ") {
                let der = pem_der(&block.take().expect("an END line after a BEGIN line"));
                if in_roots { roots.push(der) } else { chain.push(der) }
            } else if let Some(b) = block.as_mut() {
                b.push_str(line);
                b.push('\n');
            }
        }
        let (host, time) = (host.expect("a `# host:` line"), time.expect("a `# time:` line"));
        assert!(!chain.is_empty() && !roots.is_empty(), "{name}: a chain and its roots");
        lines.push_str(&format!("case real:{name} {time} {host}\n"));
        for der in roots {
            lines.push_str(&format!("root {}\n", hex(&der)));
        }
        for der in chain {
            lines.push_str(&format!("chain {}\n", hex(&der)));
        }
        lines.push_str("end\n");
    }
    lines
}

/// The fuzzer, built: its directory, cases.txt, the native binary and the
/// node script (poisoned), if `node` is on PATH.
struct Program {
    directory: PathBuf,
    cases: PathBuf,
    native: PathBuf,
    node: Option<PathBuf>,
}

/// The fuzzer's capabilities: `random` and `clock` for lib/tls_client's
/// (`clock` also times the run), `fs.read` for cases.txt and the inputs it
/// replays.
const CAPABILITIES: &str = "log, args, clock, random, fs.read";

/// lib/tls_client's manifest as the fuzzer's, its dependencies' paths made
/// absolute.
fn manifest() -> String {
    let library = root().join("lib/tls_client");
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    assert!(
        manifest.contains("capabilities: [random, clock]"),
        "lib/tls_client's manifest changed: {manifest}"
    );
    let mut manifest = manifest
        .replace("name: \"lsc/tls_client\"", "name: \"lsc/tls_fuzz\"")
        .replace("capabilities: [random, clock]", &format!("capabilities: [{CAPABILITIES}]"));
    while let Some(at) = manifest.find("path: \"../") {
        let from = at + "path: \"".len();
        let end = from + manifest[from..].find('"').unwrap();
        let absolute = library.join(&manifest[from..end]).canonicalize().unwrap();
        manifest.replace_range(from..end, absolute.to_str().unwrap());
    }
    manifest
}

/// `source` with the function `name` defined once, renamed `to`.
fn renamed(source: &str, name: &str, to: &str) -> String {
    let from = format!("\nfn {name}(");
    assert_eq!(source.matches(&from).count(), 1, "the source defines `{name}` once");
    source.replace(&from, &format!("\nfn {to}("))
}

fn build(name: &str) -> Program {
    let directory = scratch(name);
    let library = root().join("lib/tls_client");
    for entry in std::fs::read_dir(&library).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if !file.ends_with(".lsc") || file == "package.lsc" {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let mut source = format!("\n{source}").replace("\npub ", "\n");
        if file == "servercert.lsc" {
            source = renamed(&source, "serverPublicKey", "realServerPublicKey");
        } else if file == "signature.lsc" {
            source = renamed(&source, "verify", "realVerify");
        }
        std::fs::write(directory.join(&file), &source[1..]).unwrap();
    }
    for file in ["common.lsc", "trace.lsc", "server.lsc"] {
        std::fs::copy(library.join("harness/handshake").join(file), directory.join(file)).unwrap();
    }
    std::fs::copy(library.join("harness/real/pki.lsc"), directory.join("pki.lsc")).unwrap();
    for entry in std::fs::read_dir(root().join("fuzz/tls")).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if !file.ends_with(".lsc") {
            continue;
        }
        let to = if file == "main.lsc" { file.clone() } else { format!("fz_{file}") };
        assert!(!directory.join(&to).exists(), "{to} is in two of the program's sources");
        std::fs::copy(&path, directory.join(&to)).unwrap();
    }
    std::fs::write(directory.join("package.lsc"), manifest()).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let cases = directory.join("cases.txt");
    std::fs::write(&cases, cases_text()).unwrap();
    let native = directory.join("fuzz");
    succeeded(invoke(&directory, &["build", ".", "-o", native.to_str().unwrap()]));
    let node = if node_available() {
        let script = directory.join("fuzz.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        Some(poisoned(&script))
    } else {
        eprintln!("skipping the node runs: `node` is not on PATH");
        None
    };
    Program { directory, cases, native, node }
}

/// The program, built once for the tests of this binary.
fn program() -> &'static Program {
    static PROGRAM: OnceLock<Program> = OnceLock::new();
    PROGRAM.get_or_init(|| build("program"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Platform {
    Native,
    Node,
}

impl Platform {
    fn name(self) -> &'static str {
        match self {
            Platform::Native => "native",
            Platform::Node => "node",
        }
    }
}

impl Program {
    fn command(&self, platform: Platform, arguments: &[String]) -> Command {
        let mut command = match platform {
            Platform::Native => Command::new(&self.native),
            Platform::Node => {
                let mut c = Command::new("node");
                c.arg(self.node.as_ref().expect("a node script"));
                c
            }
        };
        command.args(arguments).current_dir(&self.directory);
        command
    }
}

/// What a run of the program did: its exit status, or None when it ran
/// past its time and was killed.
struct Ran {
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
    elapsed: Duration,
}

impl Ran {
    fn describe(&self) -> String {
        let status = match self.status {
            Some(s) => format!("{s:?}"),
            None => format!("killed after {:?}", self.elapsed),
        };
        let tail = |t: &str| {
            t.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
        };
        format!(
            "{status}\nstdout (last lines):\n{}\nstderr (last lines):\n{}",
            tail(&self.stdout),
            tail(&self.stderr)
        )
    }
}

fn read_all(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = from.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Runs `command`, killing it (the child this function started) once it
/// runs past `limit`.
fn run_within(mut command: Command, limit: Duration) -> Ran {
    let start = Instant::now();
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stdout = read_all(child.stdout.take().unwrap());
    let stderr = read_all(child.stderr.take().unwrap());
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ran { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap(), elapsed: start.elapsed() }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// The fields of a `summary` line, by name, and its `counts` and `targets`
/// lines' entries.
struct Summary {
    fields: BTreeMap<String, String>,
    counts: BTreeMap<String, u64>,
    targets: BTreeMap<String, (u64, u64)>,
}

impl Summary {
    fn parse(stdout: &str) -> Option<Summary> {
        let line = stdout.lines().find(|l| l.starts_with("summary "))?;
        let words: Vec<&str> = line.split(' ').skip(1).collect();
        let fields =
            words.chunks(2).map(|p| (p[0].to_string(), p.get(1).unwrap_or(&"").to_string())).collect();
        let entries = |prefix: &str| -> Vec<(String, String)> {
            let line = stdout.lines().find(|l| l.starts_with(prefix)).unwrap_or("");
            line[prefix.len().min(line.len())..]
                .split(' ')
                .filter_map(|e| e.rsplit_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                .collect()
        };
        let counts = entries("counts ").into_iter().map(|(k, v)| (k, v.parse().unwrap())).collect();
        let targets = entries("targets ")
            .into_iter()
            .map(|(k, v)| {
                let (n, ms) = v.trim_end_matches("ms").split_once('/').unwrap();
                (k, (n.parse().unwrap(), ms.parse().unwrap()))
            })
            .collect();
        Some(Summary { fields, counts, targets })
    }

    fn number(&self, name: &str) -> u64 {
        self.fields.get(name).unwrap_or_else(|| panic!("the summary has {name}")).parse().unwrap()
    }

    /// The iterations whose outcome's first word starts with `prefix`, as
    /// `counts` gives them (`<target>:<word>`).
    fn outcomes(&self, target: &str, prefix: &str) -> u64 {
        let key = format!("{target}:{prefix}");
        self.counts.iter().filter(|(k, _)| k.starts_with(&key)).map(|(_, v)| v).sum()
    }
}

/// The seed of the fixed-count runs.
const CI_SEED: &str = "20261105";

/// Each target's iterations in the fixed-count runs: about 10 s each on
/// node on a loaded host, where the certificate targets' ECDSA checks take
/// a quarter of a second (docs/l8-tls.md, "Risks and open questions").
const CI_COUNTS: [(&str, u32); 8] = [
    ("hs", 200),
    ("chain", 30),
    ("limbo", 30),
    ("resign", 250),
    ("der", 400),
    ("pem", 200),
    ("cv", 60),
    ("x", 1000),
];

/// The most a fixed-count run may take before it counts as a hang.
const CI_LIMIT: Duration = Duration::from_secs(600);

/// Each target's runs reach past its first checks: some of its inputs end
/// in a value, or in the deep path its checks guard.
fn assert_reaches(target: &str, summary: &Summary, label: &str) {
    let reached = match target {
        // Some completed handshakes agreed on secp256r1.
        "hs" => {
            summary.number("handshakes_done") > 0
                && summary.number("handshakes_p256_done") > 0
                && summary.number("sessions") > 0
        }
        "chain" | "limbo" | "resign" => summary.number("chains_ok") > 0,
        "der" | "pem" => summary.outcomes(target, "R") > 0 && summary.outcomes(target, "E") > 0,
        "cv" => summary.outcomes(target, "V") > 0 && summary.outcomes(target, "E") > 0,
        "x" => summary.outcomes(target, "K") > 0 && summary.outcomes(target, "E") > 0,
        _ => unreachable!(),
    };
    assert!(reached, "{label}: {target} reaches no deep path: {:?} {:?}", summary.fields, summary.counts);
}

#[test]
fn fixed_count_runs_agree_on_native_and_node() {
    let program = program();
    let mut platforms = vec![Platform::Native];
    if program.node.is_some() {
        platforms.push(Platform::Node);
    }
    let mut handles = Vec::new();
    for (target, count) in CI_COUNTS {
        for &platform in &platforms {
            let arguments = args(&[
                "run",
                program.cases.to_str().unwrap(),
                target,
                CI_SEED,
                "0",
                &count.to_string(),
                "0",
            ]);
            let command = program.command(platform, &arguments);
            handles.push((
                target,
                count,
                platform,
                std::thread::spawn(move || run_within(command, CI_LIMIT)),
            ));
        }
    }
    let mut digests: BTreeMap<&str, Vec<(Platform, String)>> = BTreeMap::new();
    for (target, count, platform, handle) in handles {
        let ran = handle.join().unwrap();
        let label = format!("{target} on {}", platform.name());
        assert!(ran.status.is_some_and(|s| s.success()), "{label}: {}", ran.describe());
        let violations: Vec<&str> = ran.stdout.lines().filter(|l| l.starts_with("VIOLATION")).collect();
        assert!(violations.is_empty(), "{label}: {}", violations.join("\n"));
        let summary = Summary::parse(&ran.stdout).unwrap_or_else(|| panic!("{label}: no summary"));
        assert_eq!(summary.number("iterations"), u64::from(count), "{label}");
        assert_eq!(summary.number("violations"), 0, "{label}");
        assert_reaches(target, &summary, &label);
        eprintln!(
            "{label}: {count} iterations in {:?}, the slowest {} ms",
            ran.elapsed,
            summary.number("slowest_ms")
        );
        digests.entry(target).or_default().push((platform, summary.fields["digest"].clone()));
    }
    for (target, list) in digests {
        let (_, first) = &list[0];
        for (platform, digest) in &list[1..] {
            assert_eq!(digest, first, "{target}: the digest on {} differs from native's", platform.name());
        }
    }
}

/// Replays the input in `path` on `platform`.
fn replay(program: &Program, platform: Platform, path: &Path, limit: Duration) -> Ran {
    run_within(program.command(platform, &args(&["replay", path.to_str().unwrap()])), limit)
}

/// The outcome line of an input `dump` wrote (`# outcome ...`), and of a
/// replay's output (`outcome ...`).
fn outcome_of(text: &str, prefix: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("no {prefix:?} in {text}"))
        .into()
}

#[test]
fn dumped_inputs_replay() {
    let program = program();
    let directory = program.directory.join("replays");
    std::fs::create_dir_all(&directory).unwrap();
    let mut checked = 0;
    for target in ["hs", "chain", "limbo", "resign", "der", "pem", "cv", "x"] {
        for iteration in 0..6 {
            let n = iteration.to_string();
            let dumped = run_within(
                program.command(
                    Platform::Native,
                    &args(&["dump", program.cases.to_str().unwrap(), target, CI_SEED, &n]),
                ),
                CI_LIMIT,
            );
            assert!(dumped.status.is_some_and(|s| s.success()), "dump {target} {n}: {}", dumped.describe());
            let path = directory.join(format!("{target}-{n}.txt"));
            std::fs::write(&path, &dumped.stdout).unwrap();
            let expected = outcome_of(&dumped.stdout, "# outcome ");
            let ran = replay(program, Platform::Native, &path, CI_LIMIT);
            assert!(ran.status.is_some_and(|s| s.success()), "replay {target} {n}: {}", ran.describe());
            let got = outcome_of(&ran.stdout, "outcome ");
            if target == "hs" {
                // The run's outcome is labelled by the client's mode and the
                // level of mutation, and a session's by the model's verdict;
                // replay has no model. A failed handshake's alert and
                // message are the same; a completed one is completed.
                let (_, rest) = expected.split_once(' ').unwrap();
                if rest.starts_with('F') || rest.starts_with('I') {
                    assert_eq!(got, rest, "replay {target} {n}");
                } else {
                    assert!(
                        rest.starts_with('D') && got.starts_with('D'),
                        "replay {target} {n}: {expected} / {got}"
                    );
                }
            } else {
                assert_eq!(got, expected, "replay {target} {n}");
            }
            // `input` makes the same input without running it.
            let input = run_within(
                program.command(
                    Platform::Native,
                    &args(&["input", program.cases.to_str().unwrap(), target, CI_SEED, &n]),
                ),
                CI_LIMIT,
            );
            assert!(input.status.is_some_and(|s| s.success()), "input {target} {n}: {}", input.describe());
            let fields = |t: &str| -> Vec<String> {
                t.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(String::from).collect()
            };
            let (made, full) = (fields(&input.stdout), fields(&dumped.stdout));
            if target == "hs" {
                assert!(full.starts_with(&made), "input {target} {n}: the plan differs from dump's");
            } else {
                assert_eq!(made, full, "input {target} {n}");
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 48);
}

// ---------------------------------------------------------------------
// The regressions: inputs the campaigns found, in tests/l8_tls_fuzz/, each
// ignored with its reason while it fails (docs/l8-tls.md, "Risks and open
// questions").

fn saved(name: &str) -> PathBuf {
    root().join("tests/l8_tls_fuzz").join(format!("{name}.txt"))
}

/// The outcome of the input in `path` replayed natively, which must end
/// in a value or a `TlsError`.
fn replayed(program: &Program, path: &Path) -> String {
    let ran = replay(program, Platform::Native, path, CI_LIMIT);
    assert!(ran.status.is_some_and(|s| s.success()), "replay {}: {}", path.display(), ran.describe());
    outcome_of(&ran.stdout, "outcome ")
}

/// docs/l8-tls.md, "Risks and open questions", item 27: x509-limbo's
/// pathological::intermediate-cycle-same-logical-ca with its two CAs sent
/// 10 and 9 times. lsc/tls's path search took each copy as a certificate
/// of its own, so the copies spent the whole budget of 100 signature
/// checks: 0.42 s natively and 37 s on node on a build host, where the chain with
/// one copy of each fails at once. The search leaves out exact copies now
/// ("Integration", decision 21), so it gives the same verdict with and
/// without them.
#[test]
fn regression_repeated_cas_spend_the_signature_budget() {
    let program = program();
    let path = saved("repeated-cas");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut seen = BTreeSet::new();
    let once: String =
        text.lines().filter(|line| seen.insert(line.to_string())).map(|line| format!("{line}\n")).collect();
    assert!(once.len() * 3 < text.len(), "the input holds the copies");
    let once_path = program.directory.join("repeated-cas-once.txt");
    std::fs::write(&once_path, once).unwrap();
    assert_eq!(replayed(program, &path), replayed(program, &once_path));
}

// ---------------------------------------------------------------------
// The campaign.

/// The campaign's settings, from the environment:
///
/// - `LSC_TLS_FUZZ_SECONDS`: how long it runs, 3600 by default;
/// - `LSC_TLS_FUZZ_WORKERS`: its processes at once, 16 by default;
/// - `LSC_TLS_FUZZ_TARGET`: a target of fuzz/tls/main.lsc or `all`, the
///   default;
/// - `LSC_TLS_FUZZ_PLATFORM`: `native`, the default, or `node`;
/// - `LSC_TLS_FUZZ_SEED`: worker `w` runs seed `SEED * 1000 + w`, 1 by
///   default;
/// - `LSC_TLS_FUZZ_HANG`: the seconds an iteration may take before it
///   counts as a hang, 60 natively and 600 on node by default;
/// - `LSC_TLS_FUZZ_OUT`: the directory of its findings and report, a new
///   one under the target directory by default.
struct CampaignSettings {
    seconds: u64,
    workers: u64,
    target: String,
    platform: Platform,
    seed: u64,
    hang: Duration,
    out: PathBuf,
}

impl CampaignSettings {
    fn from_env() -> CampaignSettings {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let number = |name: &str, default: u64| var(name).map_or(default, |v| v.parse().unwrap());
        let platform = match var("LSC_TLS_FUZZ_PLATFORM").as_deref() {
            None | Some("native") => Platform::Native,
            Some("node") => Platform::Node,
            Some(other) => panic!("LSC_TLS_FUZZ_PLATFORM={other}: native or node"),
        };
        let hang = number("LSC_TLS_FUZZ_HANG", if platform == Platform::Node { 600 } else { 60 });
        CampaignSettings {
            seconds: number("LSC_TLS_FUZZ_SECONDS", 3600),
            workers: number("LSC_TLS_FUZZ_WORKERS", 16),
            target: var("LSC_TLS_FUZZ_TARGET").unwrap_or_else(|| "all".into()),
            platform,
            seed: number("LSC_TLS_FUZZ_SEED", 1),
            hang: Duration::from_secs(hang),
            out: var("LSC_TLS_FUZZ_OUT").map_or_else(|| scratch("campaign"), PathBuf::from),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Crash,
    Hang,
    Violation,
}

/// A failing iteration: its kind, seed and number, and what it printed.
struct Finding {
    kind: Kind,
    seed: u64,
    iteration: u64,
    detail: String,
}

#[derive(Default)]
struct WorkerReport {
    iterations: u64,
    /// Each target's iterations and milliseconds, from the processes that
    /// ended by themselves.
    targets: BTreeMap<String, (u64, u64)>,
    slowest_ms: u64,
    slowest_at: u64,
    restarts: u64,
    findings: Vec<Finding>,
}

/// One worker: runs `seed` from iteration 0 until `deadline`, restarting
/// the process after the iteration that crashed or hung it, at the next.
fn worker(program: &Program, settings: &CampaignSettings, seed: u64, deadline: Instant) -> WorkerReport {
    let mut report = WorkerReport::default();
    let mut first = 0u64;
    while Instant::now() < deadline {
        let seconds = deadline.saturating_duration_since(Instant::now()).as_secs().max(1);
        let arguments = args(&[
            "run",
            program.cases.to_str().unwrap(),
            &settings.target,
            &seed.to_string(),
            &first.to_string(),
            "0",
            &seconds.to_string(),
        ]);
        let mut child = program
            .command(settings.platform, &arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = read_all(child.stderr.take().unwrap());
        let (send, lines) = mpsc::channel();
        let stdout = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if send.send(line.unwrap_or_default()).is_err() {
                    break;
                }
            }
        });
        let mut next = first;
        let mut output = String::new();
        let hung = loop {
            match lines.recv_timeout(settings.hang) {
                Ok(line) => {
                    if let Some(rest) = line.strip_prefix("i ") {
                        let (n, ms) = rest.split_once(' ').unwrap();
                        let (n, ms): (u64, u64) = (n.parse().unwrap(), ms.parse().unwrap());
                        report.iterations += 1;
                        if ms > report.slowest_ms {
                            (report.slowest_ms, report.slowest_at) = (ms, n);
                        }
                        next = n + 1;
                    } else if let Some(rest) = line.strip_prefix("VIOLATION ") {
                        let n = rest.split(' ').next().unwrap().parse().unwrap();
                        report.findings.push(Finding {
                            kind: Kind::Violation,
                            seed,
                            iteration: n,
                            detail: line,
                        });
                    } else {
                        output.push_str(&line);
                        output.push('\n');
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break true,
                Err(mpsc::RecvTimeoutError::Disconnected) => break false,
            }
        };
        if hung {
            let _ = child.kill();
        }
        let status = child.wait().unwrap();
        let stderr = stderr.join().unwrap();
        if hung {
            let detail = format!("no iteration ended within {:?}", settings.hang);
            report.findings.push(Finding { kind: Kind::Hang, seed, iteration: next, detail });
        } else if !status.success() {
            let tail: Vec<&str> = stderr.lines().rev().take(10).collect();
            let detail = format!("{status:?}: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | "));
            report.findings.push(Finding { kind: Kind::Crash, seed, iteration: next, detail });
        } else {
            if let Some(summary) = Summary::parse(&output) {
                for (target, (n, ms)) in summary.targets {
                    let entry = report.targets.entry(target).or_default();
                    entry.0 += n;
                    entry.1 += ms;
                }
            }
            break;
        }
        report.restarts += 1;
        first = next + 1;
    }
    report
}

/// The input `mode` (`dump` or `input`) makes for iteration `n` of `seed`,
/// or None when that does not end within `limit`.
fn make_input(
    program: &Program,
    platform: Platform,
    mode: &str,
    target: &str,
    seed: u64,
    n: u64,
    limit: Duration,
) -> Option<String> {
    let arguments = args(&[mode, program.cases.to_str().unwrap(), target, &seed.to_string(), &n.to_string()]);
    let ran = run_within(program.command(platform, &arguments), limit);
    ran.status.is_some_and(|s| s.success()).then_some(ran.stdout)
}

/// Whether replaying `lines` fails as `kind` does: a crash exits with
/// failure, a hang runs past `hang`.
fn replay_fails(
    program: &Program,
    platform: Platform,
    lines: &[String],
    kind: Kind,
    hang: Duration,
    scratch: &Path,
) -> bool {
    let path = scratch.join("candidate.txt");
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let ran = replay(program, platform, &path, hang);
    match (kind, ran.status) {
        (Kind::Hang, None) => true,
        (Kind::Crash, Some(status)) => !status.success(),
        _ => false,
    }
}

/// The most replays one minimisation of a field's bytes may take.
const SHRINK_BUDGET: usize = 600;

/// `lines` (an input's fields, its `target` line first) made smaller while
/// `fails` holds: whole fields taken out (ddmin), then each field's bytes
/// cut, by halves and then by smaller pieces, each field within
/// `SHRINK_BUDGET` replays.
fn minimise(lines: Vec<String>, fails: &mut dyn FnMut(&[String]) -> bool) -> Vec<String> {
    let (head, mut body) = (lines[0].clone(), lines[1..].to_vec());
    let with = |body: &[String]| -> Vec<String> {
        std::iter::once(head.clone()).chain(body.iter().cloned()).collect()
    };
    let mut parts = 2;
    while body.len() >= 2 {
        let size = body.len().div_ceil(parts);
        let mut reduced = false;
        for start in (0..body.len()).step_by(size) {
            let mut candidate = body.clone();
            candidate.drain(start..(start + size).min(body.len()));
            if fails(&with(&candidate)) {
                body = candidate;
                parts = (parts - 1).max(2);
                reduced = true;
                break;
            }
        }
        if !reduced {
            if size == 1 {
                break;
            }
            parts = (parts * 2).min(body.len());
        }
    }
    for i in 0..body.len() {
        let (key, value) = body[i].split_once(' ').map(|(k, v)| (k.to_string(), v.to_string())).unwrap();
        let mut value = value;
        let mut piece = value.len() / 4 * 2;
        let mut tries = 0;
        while piece >= 2 && tries < SHRINK_BUDGET {
            let mut at = 0;
            while at + piece <= value.len() && tries < SHRINK_BUDGET {
                tries += 1;
                let candidate_value = format!("{}{}", &value[..at], &value[at + piece..]);
                let mut candidate = body.clone();
                candidate[i] = format!("{key} {candidate_value}");
                if fails(&with(&candidate)) {
                    value = candidate_value;
                    body = candidate;
                } else {
                    at += piece;
                }
            }
            piece = piece / 4 * 2;
        }
    }
    with(&body)
}

#[test]
#[ignore = "a long campaign: LSC_TLS_FUZZ_SECONDS and the rest, see CampaignSettings"]
fn campaign() {
    let settings = CampaignSettings::from_env();
    let program = program();
    assert!(settings.platform == Platform::Native || program.node.is_some(), "node is not on PATH");
    std::fs::create_dir_all(&settings.out).unwrap();
    let start = Instant::now();
    let deadline = start + Duration::from_secs(settings.seconds);
    let reports: Vec<(u64, WorkerReport)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..settings.workers)
            .map(|w| {
                let seed = settings.seed * 1000 + w;
                let settings = &settings;
                (seed, scope.spawn(move || worker(program, settings, seed, deadline)))
            })
            .collect();
        handles.into_iter().map(|(seed, h)| (seed, h.join().unwrap())).collect()
    });
    let elapsed = start.elapsed();
    let mut text = format!(
        "campaign: {} {} worker(s) of target {}, seeds {}..{}, {:.0} s, hang bound {:?}\n",
        settings.platform.name(),
        settings.workers,
        settings.target,
        settings.seed * 1000,
        settings.seed * 1000 + settings.workers - 1,
        elapsed.as_secs_f64(),
        settings.hang
    );
    let mut targets: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut total = 0;
    let mut findings = Vec::new();
    for (seed, report) in reports {
        text.push_str(&format!(
            "seed {seed}: {} iterations, {} restart(s), the slowest {} ms at {}\n",
            report.iterations, report.restarts, report.slowest_ms, report.slowest_at
        ));
        total += report.iterations;
        for (target, (n, ms)) in report.targets {
            let entry = targets.entry(target).or_default();
            entry.0 += n;
            entry.1 += ms;
        }
        findings.extend(report.findings);
    }
    text.push_str(&format!(
        "total: {total} iterations, {:.1} a second\n",
        total as f64 / elapsed.as_secs_f64().max(1.0)
    ));
    for (target, (n, ms)) in &targets {
        text.push_str(&format!(
            "target {target}: {n} iterations, {:.2} ms each, {:.1} a second a worker\n",
            *ms as f64 / (*n).max(1) as f64,
            *n as f64 * 1000.0 / (*ms).max(1) as f64
        ));
    }
    let work = settings.out.join("work");
    std::fs::create_dir_all(&work).unwrap();
    for f in &findings {
        let name = format!("{:?}-{}-{}", f.kind, f.seed, f.iteration).to_lowercase();
        text.push_str(&format!("finding {name}: {}\n", f.detail));
        let limit = settings.hang * 2;
        let made = match f.kind {
            Kind::Violation => {
                make_input(program, settings.platform, "dump", &settings.target, f.seed, f.iteration, limit)
            }
            _ => make_input(program, settings.platform, "dump", &settings.target, f.seed, f.iteration, limit)
                .or_else(|| {
                    make_input(
                        program,
                        settings.platform,
                        "input",
                        &settings.target,
                        f.seed,
                        f.iteration,
                        limit,
                    )
                }),
        };
        let Some(input) = made else {
            text.push_str(&format!(
                "  no input made: rerun `run <cases> {} {} {} 1 0`\n",
                settings.target, f.seed, f.iteration
            ));
            continue;
        };
        std::fs::write(settings.out.join(format!("{name}.txt")), &input).unwrap();
        if f.kind == Kind::Violation {
            continue;
        }
        let lines: Vec<String> =
            input.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(String::from).collect();
        let mut fails =
            |l: &[String]| replay_fails(program, settings.platform, l, f.kind, settings.hang, &work);
        if !fails(&lines) {
            text.push_str("  its input does not fail alone on replay\n");
            continue;
        }
        let small = minimise(lines, &mut fails);
        std::fs::write(settings.out.join(format!("{name}.min.txt")), small.join("\n") + "\n").unwrap();
        text.push_str(&format!(
            "  minimised to {} bytes: {name}.min.txt\n",
            small.iter().map(|l| l.len() / 2).sum::<usize>()
        ));
    }
    std::fs::write(settings.out.join("report.txt"), &text).unwrap();
    println!("{text}");
    println!("findings and the report are in {}", settings.out.display());
}
