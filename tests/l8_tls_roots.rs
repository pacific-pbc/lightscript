//! The root store of lib/tls (docs/l8-tls.md, part 7): `tls.parseRoots`,
//! which reads the CERTIFICATE blocks of PEM text, and the `lsc/tls_roots`
//! package, whose `systemPem` reads the system's CA bundle as Go does.
//!
//! `parseRoots` runs in an internal entry, as tests/l8_tls_x509.rs runs
//! the certificate checks: lib/tls's own files, the part 5 harness's
//! build.lsc and stub.lsc, and lib/tls/harness/roots/main.lsc, which reads
//! each root's key. Every program runs natively, then on node, plain and
//! under tests/golden_node.rs's poisoned prelude; node's output must be
//! native's, byte for byte. The tests:
//!
//! 1. PEM built around handmade certificates: junk between blocks, each
//!    kind of white space and line end, blocks of other labels, and each
//!    kind of bad block, which is left out and named;
//! 2. the bounds: 16 MiB of PEM and 4,096 roots, at the bound and past it;
//!    16 MiB of each kind of line under a fixed memory budget, natively
//!    and on node, in time in proportion to the length;
//! 3. the roots of lib/tls/distrust.lsc: the list follows a copy of
//!    CCADB's reports (tests/l8_tls_roots/ccadb.tsv); each certificate of
//!    tests/l8_tls_roots/distrusted.pem is on it and left out, from a PEM
//!    and from a `Roots` made by hand, and so is each one issued again
//!    with another serial number;
//! 4. the system's own bundle, through `lsc/tls_roots`: every block must
//!    be a root, a copy of one, or a distrusted root, with the reason it
//!    gives; the count of roots by kind of key is printed, and checked
//!    against `openssl x509 -text` when `openssl` is on PATH. On macOS,
//!    each root it trusts must be in Apple's store or Mozilla's, and
//!    neither removed by Mozilla nor distrusted by date by Mozilla or
//!    Apple;
//! 5. the system's roots again, in a bundle with junk between the blocks,
//!    copies, and bad blocks built here;
//! 6. `systemPem` under each setting of SSL_CERT_FILE and SSL_CERT_DIR,
//!    each file one PEM, so that a root cut across two files is no root.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

mod cpu_limit;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    lsc().current_dir(directory).args(arguments).output().unwrap()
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

/// A scratch directory for one test.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls-roots")
        .join(format!("{name}-{}", std::process::id()));
    if directory.exists() {
        make_writable(&directory);
        std::fs::remove_dir_all(&directory).unwrap();
    }
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Gives back the owner's permissions under `directory`, which a case took
/// away, so that a later run can remove it.
fn make_writable(directory: &Path) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).unwrap();
        if meta.file_type().is_symlink() {
            continue;
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        if meta.is_dir() {
            make_writable(&path);
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    sha256::hex(&sha256::digest(bytes))
}

/// The environment variables that pick the bundle, which no run inherits.
const BUNDLE_VARIABLES: [&str; 2] = ["SSL_CERT_FILE", "SSL_CERT_DIR"];

/// A program, and how to start it natively and on node.
struct Program {
    directory: PathBuf,
    native: PathBuf,
    node: Option<PathBuf>,
}

impl Program {
    /// Builds the package in `directory` natively and for node.
    fn build(directory: PathBuf) -> Program {
        Program::build_with(directory, &[])
    }

    /// Builds the package in `directory` natively, with `options` such as
    /// a memory budget, and for node.
    fn build_with(directory: PathBuf, options: &[&str]) -> Program {
        let native = directory.join("program");
        let mut arguments = vec!["build", "--dev"];
        arguments.extend_from_slice(options);
        arguments.extend_from_slice(&[".", "-o", native.to_str().unwrap()]);
        succeeded(invoke(&directory, &arguments));
        let node = node_available().then(|| {
            let script = directory.join("program.mjs");
            succeeded(invoke(
                &directory,
                &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
            ));
            script
        });
        Program { directory, native, node }
    }

    fn command(
        &self,
        program: &Path,
        node: bool,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> Command {
        let mut command = if node {
            let mut c = Command::new("node");
            c.arg(program);
            c
        } else {
            Command::new(program)
        };
        command.current_dir(&self.directory).args(arguments);
        for name in BUNDLE_VARIABLES {
            command.env_remove(name);
        }
        for (name, value) in environment {
            command.env(name, value);
        }
        command
    }

    /// Runs the program natively, then on node, plain and, when `poison`,
    /// poisoned: each run must succeed and print native's output. Gives
    /// native's.
    fn run(&self, arguments: &[&str], environment: &[(&str, &str)], poison: bool) -> String {
        let native = succeeded(self.command(&self.native, false, arguments, environment).output().unwrap());
        let Some(script) = &self.node else {
            eprintln!("skipping the node runs: `node` is not on PATH");
            return native;
        };
        let mut scripts = vec![script.clone()];
        if poison {
            scripts.push(poisoned(script));
        }
        for script in scripts {
            let node = succeeded(self.command(&script, true, arguments, environment).output().unwrap());
            assert_eq!(node, native, "{} {arguments:?} {environment:?}: standard output", script.display());
        }
        native
    }
}

/// The roots program: lib/tls's sources as one program, `pub` dropped (a
/// program has no exports), with the part 5 harness's stub.lsc beside
/// signature.lsc, whose `verify` and `checkServerKey` it renames
/// `realVerify` and `realCheckServerKey` (so the handmade chains' test
/// signatures verify, as tests/l8_tls_x509.rs builds it), its build.lsc,
/// lib/tls/harness/roots/main.lsc, and a manifest with lib/tls's
/// dependencies and lib/tls_roots, granted what it declares.
fn roots_program(name: &str) -> Program {
    roots_program_with(name, &[])
}

/// The roots program, built natively with `options`.
fn roots_program_with(name: &str, options: &[&str]) -> Program {
    let directory = scratch(name);
    let library = root().join("lib/tls");
    for entry in std::fs::read_dir(&library).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap().to_string();
        if !file.ends_with(".lsc") || file == "package.lsc" || file == "signature.lsc" {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let source = format!("\n{source}").replace("\npub ", "\n");
        std::fs::write(directory.join(&file), &source[1..]).unwrap();
    }
    let x509 = library.join("harness/x509");
    let signature = std::fs::read_to_string(library.join("signature.lsc")).unwrap();
    let signature = format!("\n{signature}").replace("\npub ", "\n");
    let signature = signature
        .replace("\nfn verify(", "\nfn realVerify(")
        .replace("\nfn checkServerKey(", "\nfn realCheckServerKey(");
    std::fs::write(directory.join("signature.lsc"), &signature[1..]).unwrap();
    std::fs::copy(x509.join("stub.lsc"), directory.join("stub.lsc")).unwrap();
    std::fs::copy(x509.join("build.lsc"), directory.join("build.lsc")).unwrap();
    std::fs::copy(library.join("harness/roots/main.lsc"), directory.join("main.lsc")).unwrap();
    // lib/tls's manifest, as a program's, with its dependencies' paths
    // made absolute, and lib/tls_roots.
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    let mut manifest = manifest
        .replace("name: \"lsc/tls\"", "name: \"lsc/tls_roots_test\"")
        .replace("capabilities: []", "capabilities: [log, fs.read, env, args]");
    while let Some(at) = manifest.find("path: \"../") {
        let from = at + "path: \"".len();
        let end = from + manifest[from..].find('"').unwrap();
        let absolute = library.join(&manifest[from..end]).canonicalize().unwrap();
        manifest.replace_range(from..end, absolute.to_str().unwrap());
    }
    let roots = root().join("lib/tls_roots");
    let last = manifest.rfind(")]").expect("lib/tls's manifest ends its deps with `)]`");
    manifest.insert_str(
        last + 1,
        &format!(", Dep(name: \"tls_roots\", path: \"{}\", grant: [fs.read, env])", roots.display()),
    );
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    Program::build_with(directory, options)
}

#[test]
fn pem_cases_on_native_and_node() {
    let program = roots_program("cases");
    let output = program.run(&["cases"], &[], true);
    let mismatches: Vec<&str> = output.lines().filter(|line| line.contains("MISMATCH")).collect();
    assert!(mismatches.is_empty(), "PEM cases:\n{}", mismatches.join("\n"));
    // 70: the integration took out "chain parsed-swapped", since `Roots`
    // holds no parsed form to swap (docs/l8-tls.md, "Integration").
    assert!(output.lines().any(|line| line == "cases: 70"), "the count of cases:\n{output}");
}

/// 16 MiB of PEM, about 2.4 million lines, 4,096 roots and 8,192
/// CERTIFICATE blocks: each at the bound gives roots, and one past it the
/// `TlsError`, also when several PEMs together pass it.
#[test]
fn pem_bounds_on_native_and_node() {
    let program = roots_program("bounds");
    let output = program.run(&["bounds"], &[], false);
    let want = [
        "bound pem-at-16-MiB ok",
        "bound pem-past-16-MiB ok",
        "bound 4096-roots ok",
        "bound 4097-roots ok",
        "bound 4096-roots-and-a-copy ok",
        "bound pems-past-16-MiB ok",
        "bound 4097-roots-in-two-pems ok",
        "bound 8192-blocks ok",
        "bound 8193-blocks ok",
    ];
    assert_eq!(output.lines().collect::<Vec<_>>(), want, "bounds:\n{output}");
}

/// The kinds of line of lib/tls/harness/roots/main.lsc's `lineCase`, each
/// filling 16 MiB before root A, with what the program writes after
/// `lines <name> `: the roots, the count of blocks left out and the first
/// one's line, or the error.
const LINE_CASES: &[(&str, &str)] = &[
    ("lf", "roots 1 skipped 0 -"),
    ("cr", "roots 1 skipped 0 -"),
    ("crlf", "roots 1 skipped 0 -"),
    ("ff-lf", "roots 1 skipped 0 -"),
    ("junk", "roots 1 skipped 0 -"),
    ("dash-lines", "roots 1 skipped 0 -"),
    ("other-blocks", "roots 1 skipped 0 -"),
    (
        "dash-lines-in-a-block",
        "roots 1 skipped 1 block 1 at line 1: more than 87380 base64 characters, a certificate longer than 65535 bytes",
    ),
    (
        "spaces-in-a-block",
        "roots 1 skipped 1 block 1 at line 1: malformed certificate: a missing element at byte 0",
    ),
    (
        "one-line-in-a-block",
        "roots 1 skipped 1 block 1 at line 1: more than 87380 base64 characters, a certificate longer than 65535 bytes",
    ),
    (
        "long-end-label",
        "roots 1 skipped 1 block 1 at line 1: it ends with the line -----END AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA...",
    ),
    ("empty-blocks", "error the PEM holds more than 8192 CERTIFICATE blocks"),
    ("begins", "error the PEM holds more than 8192 CERTIFICATE blocks"),
    ("bad-blocks", "error the PEM holds more than 8192 CERTIFICATE blocks"),
];

/// 16 MiB of each kind of line: a program built with a budget of 256 MiB
/// natively, and run under `--max-old-space-size=256` on node, reads each
/// and gives the same output. The first build made a list of every line,
/// about 90 times the PEM: 1.5 GB natively, and node ran out of heap.
#[test]
fn pem_lines_in_bounded_memory_on_native_and_node() {
    let program = roots_program_with("lines", &["--memory", "256_mib"]);
    let mut arguments = vec!["lines"];
    arguments.extend(LINE_CASES.iter().map(|(name, _)| *name));
    arguments.push("16");
    let native = succeeded(program.command(&program.native, false, &arguments, &[]).output().unwrap());
    let want: Vec<String> = LINE_CASES.iter().map(|(name, rest)| format!("lines {name} {rest}")).collect();
    assert_eq!(native.lines().collect::<Vec<_>>(), want, "native, under --memory 256_mib");
    if let Some(script) = &program.node {
        let output = Command::new("node")
            .arg("--max-old-space-size=256")
            .arg(script)
            .args(&arguments)
            .current_dir(&program.directory)
            .output()
            .unwrap();
        assert_eq!(succeeded(output), native, "node, under --max-old-space-size=256");
    } else {
        eprintln!("skipping the node run: `node` is not on PATH");
    }
}

/// The least of 3 runs' CPU time of the native program, which the tests
/// that run beside it do not change (tests/cpu_limit/mod.rs, `run_timed`).
fn least_time(program: &Program, arguments: &[&str]) -> std::time::Duration {
    (0..3)
        .map(|_| {
            let mut command = program.command(&program.native, false, arguments, &[]);
            let (output, time) = cpu_limit::run_timed(&mut command, std::time::Duration::from_secs(120))
                .unwrap_or_else(|e| panic!("{e}"));
            succeeded(output);
            time
        })
        .min()
        .unwrap()
}

/// `parseRoots` takes time in proportion to the PEM: 16 MiB of short lines
/// takes at most 16 times the CPU time of 2 MiB, 8 times the bytes. The
/// first build took 88 times as long (lines of dashes: 0.135 s for 2 MiB,
/// 11.9 s for 16 MiB on the Mac). By the clock, a loaded box gave a short
/// run a whole core and a long one a share: 21 times at load 100 on the
/// Mac (Nov 5), where CPU time gave 7.
#[test]
fn pem_lines_in_time_in_proportion() {
    let program = roots_program("lines-time");
    for name in ["dash-lines", "lf", "spaces-in-a-block"] {
        let small = least_time(&program, &["lines", name, "2"]);
        let large = least_time(&program, &["lines", name, "16"]);
        let ratio = large.as_secs_f64() / small.as_secs_f64();
        eprintln!("{name}: 2 MiB {small:?}, 16 MiB {large:?}, {ratio:.1} times");
        assert!(
            ratio < 16.0,
            "{name}: 16 MiB took {ratio:.1} times as long as 2 MiB ({large:?} against {small:?})"
        );
    }
}

// ---------------------------------------------------------------------
// The distrusted roots.

/// A root of lib/tls/distrust.lsc's list.
#[derive(Clone, Debug)]
struct Distrusted {
    /// The SHA-256 of its DER.
    der: String,
    /// The SHA-256 of its subject and SubjectPublicKeyInfo.
    key: String,
    name: String,
    why: String,
}

/// lib/tls/distrust.lsc's list, in order, each reason read from the
/// variable it names when it names one.
fn distrust_list() -> Vec<Distrusted> {
    let text = std::fs::read_to_string(root().join("lib/tls/distrust.lsc")).unwrap();
    let mut reasons = BTreeMap::new();
    let mut out: Vec<Distrusted> = Vec::new();
    let quoted = |text: &str| -> (String, String) {
        let rest = text.strip_prefix('"').unwrap_or_else(|| panic!("a string at {text}"));
        let (value, rest) = rest.split_once('"').unwrap();
        (value.to_string(), rest.to_string())
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some((name, value)) = line.split_once(" = \"") {
            if !name.contains(' ') && value.ends_with('"') {
                reasons.insert(name.to_string(), value.trim_end_matches('"').to_string());
            }
            continue;
        }
        let Some(rest) = line.strip_prefix("distrust(") else {
            continue;
        };
        let (der, rest) = quoted(rest);
        let (key, rest) = quoted(rest.strip_prefix(", ").unwrap());
        let (name, rest) = quoted(rest.strip_prefix(", ").unwrap());
        let rest = rest.strip_prefix(", ").unwrap().strip_suffix(')').unwrap();
        let why = if rest.starts_with('"') {
            quoted(rest).0
        } else {
            reasons.get(rest).unwrap_or_else(|| panic!("no reason `{rest}`")).clone()
        };
        assert_eq!((der.len(), key.len()), (64, 64), "{line}");
        assert!(!out.iter().any(|d| d.der == der), "{der} is on the list twice");
        out.push(Distrusted { der, key, name, why });
    }
    out
}

/// The list's roots by the SHA-256 of their DER and by that of their
/// subject and key, each the first so listed.
fn distrust_index() -> (BTreeMap<String, Distrusted>, BTreeMap<String, Distrusted>) {
    let mut by_der = BTreeMap::new();
    let mut by_key = BTreeMap::new();
    for d in distrust_list() {
        by_der.insert(d.der.clone(), d.clone());
        by_key.entry(d.key.clone()).or_insert(d);
    }
    (by_der, by_key)
}

/// The header of the DER element at `at`: its tag, where its body starts,
/// and where it ends.
fn der_element(der: &[u8], at: usize) -> (u8, usize, usize) {
    let first = der[at + 1];
    let (length, body) = if first < 0x80 {
        (first as usize, at + 2)
    } else {
        let n = (first & 0x7f) as usize;
        (der[at + 2..at + 2 + n].iter().fold(0usize, |l, &b| (l << 8) | b as usize), at + 2 + n)
    };
    (der[at], body, body + length)
}

/// The elements in `start..end`: each one's start, tag, body and end.
fn der_children(der: &[u8], start: usize, end: usize) -> Vec<(usize, u8, usize, usize)> {
    let mut out = Vec::new();
    let mut at = start;
    while at < end {
        let (tag, body, next) = der_element(der, at);
        out.push((at, tag, body, next));
        at = next;
    }
    out
}

/// A certificate's subject and SubjectPublicKeyInfo, each as encoded, and
/// the place of its serial number's last byte.
fn certificate_parts(der: &[u8]) -> (Vec<u8>, Vec<u8>, usize) {
    let (_, body, end) = der_element(der, 0);
    let (_, _, tbs_body, tbs_end) = der_children(der, body, end)[0];
    let fields = der_children(der, tbs_body, tbs_end);
    let skip = usize::from(fields[0].1 == 0xa0);
    let serial = fields[skip];
    let subject = fields[skip + 4];
    let spki = fields[skip + 5];
    (der[subject.0..subject.3].to_vec(), der[spki.0..spki.3].to_vec(), serial.3 - 1)
}

/// The SHA-256 of a certificate's subject and SubjectPublicKeyInfo, as
/// CCADB's "Subject + SPKI SHA256" and lib/tls/distrust.lsc's `key`.
fn subject_key_hash(der: &[u8]) -> String {
    let (subject, spki, _) = certificate_parts(der);
    sha256_hex(&[subject, spki].concat())
}

/// The certificate `der` issued again: its serial number's last byte
/// changed, the rest as it was, as a CA could issue its root again under
/// the same name and key.
fn reserialed(der: &[u8]) -> Vec<u8> {
    let (_, _, last) = certificate_parts(der);
    let (_, serial_body, _) = {
        let (_, body, end) = der_element(der, 0);
        let (_, _, tbs_body, tbs_end) = der_children(der, body, end)[0];
        let fields = der_children(der, tbs_body, tbs_end);
        let serial = fields[usize::from(fields[0].1 == 0xa0)];
        (serial.1, serial.2, serial.3)
    };
    let mut out = der.to_vec();
    out[last] ^= 1;
    // A one-byte serial number must stay positive and not zero.
    if last == serial_body && out[last] == 0 {
        out[last] = 2;
    }
    out
}

/// A row of tests/l8_tls_roots/ccadb.tsv, a copy of CCADB's reports of
/// Mozilla's removed and included roots, read Nov 5 2026.
struct CcadbRow {
    removed: bool,
    name: String,
    der: String,
    key: String,
    /// The trust bits of an included root, or the NSS release and bug of a
    /// removed one.
    detail: String,
    /// The date after which Mozilla distrusts the TLS certificates an
    /// included root issued, as (year, month, day), if any.
    distrust_after: Option<(i32, u32, u32)>,
}

fn ccadb_rows() -> Vec<CcadbRow> {
    let text = std::fs::read_to_string(root().join("tests/l8_tls_roots/ccadb.tsv")).unwrap();
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "{line}");
        let distrust_after = (!fields[5].is_empty()).then(|| {
            let parts: Vec<&str> = fields[5].split('.').collect();
            (parts[0].parse().unwrap(), parts[1].parse().unwrap(), parts[2].parse().unwrap())
        });
        out.push(CcadbRow {
            removed: fields[0] == "removed",
            name: fields[1].to_string(),
            der: fields[2].to_string(),
            key: fields[3].to_string(),
            detail: fields[4].to_string(),
            distrust_after,
        });
    }
    out
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The longest a TLS certificate lasts (the CA/Browser Forum's Baseline
/// Requirements, from Sep 2020 to Mar 2026), in days: once this long has
/// passed since a root program's distrust date, every certificate it
/// still accepts under the root has expired.
const LONGEST_CERTIFICATE_DAYS: i64 = 398;

/// The day CCADB's reports in tests/l8_tls_roots/ccadb.tsv were read.
fn ccadb_read_day() -> i64 {
    days_from_civil(2026, 11, 5)
}

/// Amazon Root CA 3, a root of both Apple's store and Mozilla's, as
/// docs/reference.md's example holds it.
const AMAZON_ROOT_CA_3: &str = "-----BEGIN CERTIFICATE-----
MIIBtjCCAVugAwIBAgITBmyf1XSXNmY/Owua2eiedgPySjAKBggqhkjOPQQDAjA5
MQswCQYDVQQGEwJVUzEPMA0GA1UEChMGQW1hem9uMRkwFwYDVQQDExBBbWF6b24g
Um9vdCBDQSAzMB4XDTE1MDUyNjAwMDAwMFoXDTQwMDUyNjAwMDAwMFowOTELMAkG
A1UEBhMCVVMxDzANBgNVBAoTBkFtYXpvbjEZMBcGA1UEAxMQQW1hem9uIFJvb3Qg
Q0EgMzBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABCmXp8ZBf8ANm+gBG1bG8lKl
ui2yEujSLtf6ycXYqm0fc4E7O5hrOXwzpcVOho6AF2hiRVd9RFgdszflZwjrZt6j
QjBAMA8GA1UdEwEB/wQFMAMBAf8wDgYDVR0PAQH/BAQDAgGGMB0GA1UdDgQWBBSr
ttvXBp43rDCGB5Fwx5zEGbF4wDAKBggqhkjOPQQDAgNJADBGAiEA4IWSoxe3jfkr
BqWTrBqYaGFy+uGh0PsceGCmQ5nFuMQCIQCcAu/xlJyzlvnrxir4tiz+OpAUFteM
YyRIHN8wfdVoOw==
-----END CERTIFICATE-----
";

/// Amazon Root CA 4, another root of both stores.
const AMAZON_ROOT_CA_4: &str = "-----BEGIN CERTIFICATE-----
MIIB8jCCAXigAwIBAgITBmyf18G7EEwpQ+Vxe3ssyBrBDjAKBggqhkjOPQQDAzA5
MQswCQYDVQQGEwJVUzEPMA0GA1UEChMGQW1hem9uMRkwFwYDVQQDExBBbWF6b24g
Um9vdCBDQSA0MB4XDTE1MDUyNjAwMDAwMFoXDTQwMDUyNjAwMDAwMFowOTELMAkG
A1UEBhMCVVMxDzANBgNVBAoTBkFtYXpvbjEZMBcGA1UEAxMQQW1hem9uIFJvb3Qg
Q0EgNDB2MBAGByqGSM49AgEGBSuBBAAiA2IABNKrijdPo1MN/sGKe0uoe0ZLY7Bi
9i0b2whxIdIA6GO9mif78DluXeo9pcmBqqNbIJhFXRbb/egQbeOc4OO9X4Ri83Bk
M6DLJC9wuoihKqB1+IGuYgbEgds5bimwHvouXKNCMEAwDwYDVR0TAQH/BAUwAwEB
/zAOBgNVHQ8BAf8EBAMCAYYwHQYDVR0OBBYEFNPsxzplbszh2naaVvuc84ZtV+WB
MAoGCCqGSM49BAMDA2gAMGUCMDqLIfG9fhGt0O9Yli/W651+kI0rz2ZVwyzjKKlw
CkcO8DdZEv8tmZQoTipPNU0zWgIxAOp1AE47xDqUEpHJWEadIRNyp4iciuRMStuW
1KyLa2tJElMzrdfkviT8tQp21KW8EA==
-----END CERTIFICATE-----
";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// lib/tls/distrust.lsc's list follows tests/l8_tls_roots/ccadb.tsv, a
/// copy of CCADB's reports of the roots Mozilla removed and includes:
///
/// 1. each removed root is on it, by its DER and by its subject and key,
///    unless Mozilla includes a root of the same subject and key (GTS Root
///    R1 to R4, GlobalSign and Firmaprofesional issued theirs again);
/// 2. each included root whose TLS certificates Mozilla distrusts after a
///    date is on it once that date and 398 days have passed (Entrust's);
///    Izenpe.com, distrusted after Apr 15 2026, is not yet;
/// 3. no root Mozilla includes for TLS is on it, by DER or by subject and
///    key, unless Apple distrusts it by date (NetLock Arany, which the
///    macOS test holds to Apple's own list);
/// 4. each root on it is there for one of these reasons, or is a root of
///    neither store, named in the test.
///
/// Each entry's key is its DER's: CCADB's for the roots it lists, and
/// computed here from the DER for the fixture's.
#[test]
fn the_distrust_list_follows_ccadb() {
    let list = distrust_list();
    let rows = ccadb_rows();
    assert_eq!(list.len(), 108, "the roots of lib/tls/distrust.lsc");
    assert_eq!(rows.iter().filter(|r| r.removed).count(), 106);
    let listed_der: BTreeMap<&str, &Distrusted> = list.iter().map(|d| (d.der.as_str(), d)).collect();
    let listed_key: BTreeSet<&str> = list.iter().map(|d| d.key.as_str()).collect();
    let included: Vec<&CcadbRow> = rows.iter().filter(|r| !r.removed).collect();
    let included_key: BTreeSet<&str> = included.iter().map(|r| r.key.as_str()).collect();
    let past = |row: &CcadbRow| {
        row.distrust_after
            .is_some_and(|(y, m, d)| days_from_civil(y, m, d) + LONGEST_CERTIFICATE_DAYS < ccadb_read_day())
    };
    let mut problems = Vec::new();
    let mut replaced = Vec::new();
    for row in rows.iter().filter(|r| r.removed) {
        if included_key.contains(row.key.as_str()) {
            replaced.push(row.name.as_str());
            if listed_der.contains_key(row.der.as_str()) {
                problems.push(format!("{}: removed, but issued again under the same subject and key, which Mozilla includes; listing it distrusts that one too", row.name));
            }
            continue;
        }
        match listed_der.get(row.der.as_str()) {
            None => problems.push(format!(
                "{} ({}): removed by Mozilla ({}), not on the list",
                row.name, row.der, row.detail
            )),
            Some(d) if d.key != row.key => {
                problems.push(format!("{}: its key on the list is {}, CCADB's {}", row.name, d.key, row.key))
            }
            Some(_) => {}
        }
    }
    assert_eq!(replaced.len(), 6, "the removed roots issued again: {replaced:?}");
    let mut dated = Vec::new();
    for row in &included {
        let on = listed_der.get(row.der.as_str());
        if past(row) {
            dated.push(row.name.as_str());
            match on {
                None => problems.push(format!("{} ({}): Mozilla distrusts it after {:?}, more than 398 days ago, and it is not on the list", row.name, row.der, row.distrust_after)),
                Some(d) if d.key != row.key => problems.push(format!("{}: its key on the list is {}, CCADB's {}", row.name, d.key, row.key)),
                Some(_) => {}
            }
            continue;
        }
        let tls = row.detail.split(';').any(|bit| bit == "Websites");
        match on {
            Some(d) if tls && !d.why.contains("by Apple") => {
                problems.push(format!(
                    "{}: on the list, but Mozilla includes it for TLS ({}): {}",
                    row.name, row.detail, d.why
                ));
            }
            Some(d) if !tls && !d.why.starts_with("in neither") => {
                problems.push(format!(
                    "{}: on the list, but Mozilla includes it ({}): {}",
                    row.name, row.detail, d.why
                ));
            }
            Some(_) => {}
            None if tls && listed_key.contains(row.key.as_str()) => {
                problems.push(format!(
                    "{}: Mozilla includes it for TLS, but its subject and key are on the list",
                    row.name
                ));
            }
            None => {}
        }
    }
    assert_eq!(dated.len(), 4, "the included roots distrusted by date long enough ago: {dated:?}");
    let izenpe = included.iter().find(|r| r.name == "Izenpe.com").expect("Izenpe.com in ccadb.tsv");
    assert_eq!(izenpe.distrust_after, Some((2026, 4, 15)));
    assert!(!listed_der.contains_key(izenpe.der.as_str()), "Izenpe.com is trusted until May 18 2027");
    // Each root on the list is removed, distrusted by date, or one of
    // these, which neither of CCADB's reports names.
    let unlisted = [
        // Expired in Mar 2023, before Mozilla removed the E-Tugra roots
        // that CCADB names, so its report no longer does.
        ("E-Tugra Certification Authority", "removed for cause by Mozilla and Google in 2023"),
        // Not in Mozilla's store (CCADB names Apple's dates in no report).
        ("ComSign Global Root CA", "distrusted by Apple for certificates issued after Jun 2024"),
    ];
    let in_ccadb: BTreeSet<&str> = rows.iter().map(|r| r.der.as_str()).collect();
    for d in &list {
        if !in_ccadb.contains(d.der.as_str()) && !unlisted.contains(&(d.name.as_str(), d.why.as_str())) {
            problems.push(format!(
                "{} ({}): on the list, but in neither of CCADB's reports: {}",
                d.name, d.der, d.why
            ));
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// Each certificate of tests/l8_tls_roots/distrusted.pem, copied from
/// macOS's /etc/ssl/cert.pem, Apple's store, node's or a Linux build host's bundle, is
/// on lib/tls/distrust.lsc's list under its name, by its DER and by its
/// subject and key, and `parseRoots` leaves each out and names it: alone
/// they are no root at all, and before Amazon Root CA 3 they leave that one
/// root. A `Roots` made by hand that holds one is refused. Each one issued
/// again, its serial number changed, is left out by its subject and key:
/// named as distrusted, or, for the four whose own DER part 5 refuses, for
/// that. Natively and on node.
#[test]
fn distrusted_roots_are_left_out() {
    let (by_der, by_key) = distrust_index();
    let path = root().join("tests/l8_tls_roots/distrusted.pem");
    let fixture = std::fs::read(&path).unwrap();
    let text = String::from_utf8(fixture.clone()).unwrap();
    // Each block's name, from the comment `# <name>` before its hash.
    let names: Vec<&str> = text
        .lines()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|w| w[1].starts_with("# SHA-256 "))
        .map(|w| w[0].strip_prefix("# ").unwrap())
        .collect();
    let blocks = bundle_blocks(&fixture);
    assert_eq!(blocks.len(), 40);
    assert_eq!(names.len(), blocks.len());
    for (der, name) in blocks.iter().zip(&names) {
        let hash = sha256_hex(der);
        let listed = by_der.get(&hash).unwrap_or_else(|| panic!("{name}: {hash} is not on the list"));
        assert_eq!(listed.name, *name, "{hash}");
        assert_eq!(listed.key, subject_key_hash(der), "{name}: the SHA-256 of its subject and key");
        assert!(text.contains(&format!("# SHA-256 {hash}\n")), "{name}: its comment names its hash");
    }
    let first_begin = text.lines().position(|l| l == "-----BEGIN CERTIFICATE-----").unwrap() + 1;

    let program = roots_program("distrusted");
    let alone = program.run(&["file", path.to_str().unwrap()], &[], false);
    let want = format!(
        "error the PEM holds no root: each of its 40 CERTIFICATE blocks is left out (the first, block 1 at line {first_begin}: distrusted: {} ({}))",
        names[0],
        by_der[&sha256_hex(&blocks[0])].why
    );
    assert_eq!(alone.lines().nth(1), Some(want.as_str()), "{alone}");

    let directory = scratch("distrusted-and-a-root");
    let file = directory.join("with-a-root.pem");
    std::fs::write(&file, [fixture.clone(), AMAZON_ROOT_CA_3.as_bytes().to_vec()].concat()).unwrap();
    let got = report(&program.run(&["file", file.to_str().unwrap()], &[], true));
    let amazon = bundle_blocks(AMAZON_ROOT_CA_3.as_bytes()).remove(0);
    assert_eq!(got.roots, vec![(sha256_hex(&amazon), "p256".to_string())]);
    assert_eq!(got.skipped.len(), 40);
    for (i, (number, why)) in got.skipped.iter().enumerate() {
        assert_eq!(*number, i + 1);
        assert!(why.starts_with(&format!("distrusted: {} (", names[i])), "block {number}: {why}");
    }

    assert_eq!(program.run(&["handmade", &hex(&amazon)], &[], false), "trusted 1\n");
    for (der, name) in blocks.iter().zip(&names) {
        let output = program.run(&["handmade", &hex(&amazon), &hex(der)], &[], false);
        let want = format!("error 80 root 2 of Roots.certificates is not trusted: distrusted: {name} (");
        assert!(output.starts_with(&want), "{name}: {output}");
    }

    // Each root issued again with another serial number: a DER on no list,
    // under a subject and key that are.
    let variants: Vec<Vec<u8>> = blocks.iter().map(|der| reserialed(der)).collect();
    let mut pem = String::new();
    for (der, name) in variants.iter().zip(&names) {
        assert!(!by_der.contains_key(&sha256_hex(der)), "{name}: issued again, its DER is on the list");
        assert!(
            by_key.contains_key(&subject_key_hash(der)),
            "{name}: issued again, its subject and key are not on the list"
        );
        pem.push_str(&format!("# {name}, issued again\n-----BEGIN CERTIFICATE-----\n"));
        for line in base64_encode(der).as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).unwrap());
            pem.push('\n');
        }
        pem.push_str("-----END CERTIFICATE-----\n");
    }
    pem.push_str(AMAZON_ROOT_CA_3);
    let file = directory.join("issued-again.pem");
    std::fs::write(&file, &pem).unwrap();
    let output = program.run(&["file", file.to_str().unwrap()], &[], false);
    let got = report(&output);
    assert_eq!(got.roots, vec![(sha256_hex(&amazon), "p256".to_string())], "{output}");
    assert_eq!(got.skipped.len(), 40, "{output}");
    // Part 5 refuses these four roots' own DER (EC-ACC's serial number is
    // negative, Hellenic Academic 2011 constrains dNSNames to ".gr",
    // which is no domain, and the two Trustwave ECC roots' keyUsage, 03 03
    // 07 06 00, has trailing 0 bits, which DER leaves out: docs/l8-tls.md,
    // "Integration", decision 16), so the list holds them by their DER
    // alone.
    let refused_as_der = [
        "EC-ACC",
        "Hellenic Academic and Research Institutions RootCA 2011",
        "Trustwave Global ECC P256 Certification Authority",
        "Trustwave Global ECC P384 Certification Authority",
    ];
    let mut by_subject_and_key = 0;
    for ((number, why), name) in got.skipped.iter().zip(&names) {
        if refused_as_der.contains(name) {
            eprintln!("{name}, issued again: {why}");
            assert!(!why.starts_with("distrusted: "), "{name}, issued again: {why}");
            continue;
        }
        assert!(
            why.starts_with(&format!(
                "distrusted: {} (",
                by_key[&subject_key_hash(&variants[*number - 1])].name
            )),
            "{name}, issued again: block {number}: {why}"
        );
        by_subject_and_key += 1;
    }
    assert_eq!(by_subject_and_key, 36);
    for (der, name) in variants.iter().zip(&names) {
        let output = program.run(&["handmade", &hex(&amazon), &hex(der)], &[], false);
        assert!(
            output.starts_with("error 80 root 2 of Roots.certificates is not trusted: "),
            "{name}, issued again: {output}"
        );
    }
}

/// On macOS, each root the system's bundle gives that has not expired is
/// one that Apple's store or Mozilla's holds today, by its DER or by its
/// subject and key (a root issued again, as GTS Root R1 was, keeps both):
/// /etc/ssl/cert.pem is a stale copy, and lib/tls/distrust.lsc must leave
/// out the rest. An expired root anchors no chain (part
/// 5). Apple's store is `security`'s SystemRootCertificates.keychain;
/// Mozilla's is node's `tls.rootCertificates`.
///
/// And no root it gives, expired or not, is one that Mozilla removed
/// (tests/l8_tls_roots/ccadb.tsv) unless Mozilla includes it issued
/// again, or one whose TLS certificates Mozilla or Apple distrusts after a
/// date that and 398 days have passed: Mozilla's dates
/// from ccadb.tsv, Apple's from the dates table of trustd's valid
/// database, the live one or the copy in Certificates.bundle. The roots the
/// list names as distrusted by Apple must be in that table.
#[test]
fn the_macos_roots_are_ones_apple_or_mozilla_holds() {
    if !cfg!(target_os = "macos") {
        eprintln!("not macOS: skipped");
        return;
    }
    if system_bundle().is_none() || !node_available() {
        eprintln!("no system CA bundle, or no node: skipped");
        return;
    }
    let program = roots_program("held");
    let apple = Command::new("security")
        .args(["find-certificate", "-a", "-p", "/System/Library/Keychains/SystemRootCertificates.keychain"])
        .output()
        .unwrap();
    let apple = succeeded(apple);
    let mozilla = succeeded(
        Command::new("node")
            .args(["-e", "process.stdout.write(require('tls').rootCertificates.join('\\n') + '\\n')"])
            .output()
            .unwrap(),
    );
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    // The DER's and the subject and key's SHA-256 of each root that has
    // not expired.
    let identities = |output: &str| -> Vec<(String, String)> {
        output
            .lines()
            .filter_map(|l| l.strip_prefix("identity "))
            .filter_map(|l| {
                let parts: Vec<&str> = l.split(' ').collect();
                let not_after: i64 = parts[2].parse().unwrap();
                (not_after > now).then(|| (parts[0].to_string(), parts[1].to_string()))
            })
            .collect()
    };
    let mut held_der = BTreeSet::new();
    let mut held_id = BTreeSet::new();
    for (name, pem) in [("apple", &apple), ("mozilla", &mozilla)] {
        let file = program.directory.join(format!("{name}.pem"));
        std::fs::write(&file, pem).unwrap();
        let output = succeeded(
            program.command(&program.native, false, &["file", file.to_str().unwrap()], &[]).output().unwrap(),
        );
        let found = identities(&output);
        eprintln!("{name}: {} roots", found.len());
        assert!(found.len() >= 100, "{name}: {output}");
        for (der, id) in found {
            held_der.insert(der);
            held_id.insert(id);
        }
    }
    let output = succeeded(program.command(&program.native, false, &["system"], &[]).output().unwrap());
    let system = identities(&output);
    let mut reissued = 0;
    let mut strays = Vec::new();
    for (der, id) in &system {
        if held_der.contains(der) {
            continue;
        }
        if held_id.contains(id) {
            reissued += 1;
            continue;
        }
        strays.push(der.clone());
    }
    eprintln!(
        "the bundle: {} roots not expired, {reissued} of them held under the same subject and key",
        system.len()
    );
    assert!(strays.is_empty(), "roots neither Apple's store nor Mozilla's holds: {strays:?}");

    // Every root the bundle gives, expired or not.
    let kept: Vec<(String, String)> = output
        .lines()
        .filter_map(|l| l.strip_prefix("identity "))
        .map(|l| {
            let parts: Vec<&str> = l.split(' ').collect();
            (parts[0].to_string(), parts[1].to_string())
        })
        .collect();
    let today = now.div_euclid(86_400);
    let rows = ccadb_rows();
    let included_key: BTreeSet<&str> = rows.iter().filter(|r| !r.removed).map(|r| r.key.as_str()).collect();
    let mut problems = Vec::new();
    let mut issued_again = 0;
    for (der, key) in &kept {
        for row in rows.iter().filter(|r| r.der == *der) {
            if row.removed && included_key.contains(key.as_str()) {
                issued_again += 1;
            } else if row.removed {
                problems.push(format!("{} ({der}): removed by Mozilla ({})", row.name, row.detail));
            } else if let Some((y, m, d)) = row.distrust_after
                && days_from_civil(y, m, d) + LONGEST_CERTIFICATE_DAYS < today
            {
                problems.push(format!("{} ({der}): Mozilla distrusts its TLS certificates after {y}-{m}-{d}, more than 398 days ago", row.name));
            }
        }
    }
    eprintln!(
        "  {} roots kept, {issued_again} of them removed by Mozilla but included issued again",
        kept.len()
    );
    match apple_dates() {
        Some((source, dates)) => {
            for (der, _) in &kept {
                if let Some(not_after) = dates.get(der)
                    && not_after.div_euclid(86_400) + LONGEST_CERTIFICATE_DAYS < today
                {
                    problems.push(format!("{der}: Apple distrusts the certificates it issued after {not_after}, more than 398 days ago"));
                }
            }
            for d in distrust_list().iter().filter(|d| d.why.contains("by Apple")) {
                match dates.get(&d.der) {
                    Some(not_after) if not_after.div_euclid(86_400) + LONGEST_CERTIFICATE_DAYS < today => {}
                    other => problems.push(format!(
                        "{}: the list says Apple distrusts it, but its date in {source} is {other:?}",
                        d.name
                    )),
                }
            }
            eprintln!("  Apple's dates from {source}: {} roots", dates.len());
        }
        None => eprintln!(
            "  neither of Apple's valid databases reads, or no sqlite3: Apple's dates are not checked"
        ),
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// The date after which Apple distrusts the certificates each root issued,
/// in seconds since 1970, by the SHA-256 of the root's DER, from the dates
/// table of trustd's valid database: the live one, else the copy in
/// Certificates.bundle. Its times count from 2001, as Core Foundation's
/// do. A date of 3000 or later is none. And where it was read.
fn apple_dates() -> Option<(String, BTreeMap<String, i64>)> {
    let databases = [
        "/private/var/protected/trustd/valid.sqlite3",
        "/System/Library/Security/Certificates.bundle/Contents/Resources/ValidProduction/valid.sqlite",
    ];
    let query = "select lower(hex(i.issuer_hash)), cast(d.notafter + 978307200 as integer) from dates d join issuers i on i.groupid = d.groupid";
    for database in databases {
        let Ok(output) = Command::new("sqlite3").args(["-readonly", database, query]).output() else {
            return None;
        };
        if !output.status.success() {
            continue;
        }
        let mut out = BTreeMap::new();
        for line in String::from_utf8(output.stdout).unwrap().lines() {
            let (hash, not_after) = line.split_once('|').unwrap();
            let not_after: i64 = not_after.parse().unwrap();
            if not_after < days_from_civil(3000, 1, 1) * 86_400 {
                out.insert(hash.to_string(), not_after);
            }
        }
        if !out.is_empty() {
            return Some((database.to_string(), out));
        }
    }
    None
}

// ---------------------------------------------------------------------
// The system's bundle.

/// The bundle `systemPem` reads with neither SSL_CERT_FILE nor
/// SSL_CERT_DIR set: the first of lib/tls_roots's `bundlePaths()` that
/// reads.
fn system_bundle() -> Option<(PathBuf, Vec<u8>)> {
    let paths: &[&str] = if cfg!(target_os = "macos") {
        &["/etc/ssl/cert.pem"]
    } else {
        &[
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/etc/ssl/ca-bundle.pem",
            "/etc/pki/tls/cacert.pem",
            "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
            "/etc/ssl/cert.pem",
        ]
    };
    paths.iter().find_map(|p| std::fs::read(p).ok().map(|b| (PathBuf::from(p), b)))
}

/// Standard base64, white space skipped.
fn base64_decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for &c in text {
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

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let group = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((group >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The DER of each CERTIFICATE block of a bundle as OpenSSL writes one:
/// each boundary alone on its line.
fn bundle_blocks(bundle: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut body: Option<Vec<u8>> = None;
    for line in bundle.split(|&b| b == b'\n') {
        let line = line.trim_ascii();
        if line == b"-----BEGIN CERTIFICATE-----" {
            body = Some(Vec::new());
        } else if line == b"-----END CERTIFICATE-----" {
            out.push(base64_decode(&body.take().expect("an END line after a BEGIN line")));
        } else if let Some(body) = &mut body {
            body.extend_from_slice(line);
        }
    }
    out
}

/// What the program reports for a bundle (lib/tls/harness/roots/main.lsc,
/// `report`).
#[derive(Debug, Default, PartialEq)]
struct Report {
    roots: Vec<(String, String)>,
    skipped: Vec<(usize, String)>,
    keys: BTreeMap<String, usize>,
}

fn report(output: &str) -> Report {
    let mut out = Report::default();
    for line in output.lines() {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        match kind {
            "root" => {
                let (hash, key) = rest.split_once(' ').unwrap();
                out.roots.push((hash.to_string(), key.to_string()));
            }
            "skip" => {
                // `file <n>, ` when the roots came from several PEMs.
                let rest = match rest.strip_prefix("file ") {
                    Some(rest) => rest.split_once(", ").unwrap().1,
                    None => rest,
                };
                let rest = rest.strip_prefix("block ").unwrap();
                let (number, rest) = rest.split_once(" at line ").unwrap();
                let (_, why) = rest.split_once(": ").unwrap();
                out.skipped.push((number.parse().unwrap(), why.to_string()));
            }
            "key" => {
                let (key, count) = rest.rsplit_once(' ').unwrap();
                out.keys.insert(key.to_string(), count.parse().unwrap());
            }
            "error" => panic!("parseRoots refused the bundle: {rest}"),
            _ => {}
        }
    }
    let count = |name: &str| -> usize {
        let line = output.lines().find_map(|l| l.strip_prefix(&format!("{name} "))).unwrap();
        line.parse().unwrap()
    };
    assert_eq!(count("roots"), out.roots.len(), "{output}");
    assert_eq!(count("skipped"), out.skipped.len(), "{output}");
    out
}

/// Holds a report of `blocks` to them: each block is a root, a copy of an
/// earlier one, or left out, and each one left out is on
/// lib/tls/distrust.lsc's list, by its DER or by its subject and key, and
/// so named, or in `planted`, the bad blocks a test put in, by number.
fn check_report(got: &Report, blocks: &[Vec<u8>], planted: &BTreeMap<usize, String>) {
    let (by_der, by_key) = distrust_index();
    let mut want_roots = Vec::new();
    let mut seen = BTreeSet::new();
    let skipped: BTreeMap<usize, &String> = got.skipped.iter().map(|(n, why)| (*n, why)).collect();
    for (i, der) in blocks.iter().enumerate() {
        let number = i + 1;
        let hash = sha256_hex(der);
        if let Some(why) = planted.get(&number) {
            let got_why = skipped
                .get(&number)
                .unwrap_or_else(|| panic!("block {number} was planted bad but not left out"));
            assert!(got_why.starts_with(why.as_str()), "block {number}: left out for {got_why}, want {why}");
            continue;
        }
        if let Some(why) = skipped.get(&number) {
            let listed = by_der
                .get(&hash)
                .or_else(|| by_key.get(&subject_key_hash(der)))
                .unwrap_or_else(|| panic!("block {number} ({hash}) is left out: {why}"));
            assert!(
                why.starts_with(&format!("distrusted: {} (", listed.name)),
                "{}: left out for {why}",
                listed.name
            );
            continue;
        }
        if seen.insert(hash.clone()) {
            want_roots.push(hash);
        }
    }
    let got_roots: Vec<&String> = got.roots.iter().map(|(h, _)| h).collect();
    assert_eq!(got_roots, want_roots.iter().collect::<Vec<_>>(), "the roots, in order");
    for number in skipped.keys() {
        assert!(*number >= 1 && *number <= blocks.len(), "block {number} is left out, of {}", blocks.len());
    }
}

/// The kind of key `openssl x509 -text` names for each DER, as the
/// program names it, or None when `openssl` is not on PATH.
fn openssl_kinds(blocks: &[Vec<u8>]) -> Option<BTreeMap<String, String>> {
    if Command::new("openssl").arg("version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        return None;
    }
    let mut out = BTreeMap::new();
    for der in blocks {
        let mut child = Command::new("openssl")
            .args(["x509", "-inform", "DER", "-noout", "-text"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(der).unwrap();
        let output = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let field =
            |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_string()));
        let algorithm = field("Public Key Algorithm:").unwrap_or_default();
        let kind = if algorithm == "rsaEncryption" {
            let size = field("Public-Key:").or_else(|| field("RSA Public-Key:")).unwrap_or_default();
            format!("rsa{}", size.trim_start_matches('(').split(' ').next().unwrap_or(""))
        } else if algorithm == "id-ecPublicKey" {
            match field("ASN1 OID:").as_deref() {
                Some("prime256v1") => "p256".to_string(),
                Some("secp384r1") => "p384".to_string(),
                Some("secp521r1") => "p521".to_string(),
                other => format!("ec {other:?}"),
            }
        } else if algorithm == "ED25519" {
            "ed25519".to_string()
        } else {
            format!("other {algorithm}")
        };
        out.insert(sha256_hex(der), kind);
    }
    Some(out)
}

/// The system's bundle, through `tls_roots.systemPem()`: every block is a
/// root, a copy, or a distrusted root, natively and on node. The counts by
/// kind of key are printed, and each root's kind is `openssl`'s.
#[test]
fn the_system_bundle_parses_completely() {
    let Some((path, bundle)) = system_bundle() else {
        eprintln!("no system CA bundle: skipped");
        return;
    };
    let program = roots_program("system");
    let output = program.run(&["system"], &[], true);
    assert_eq!(output.lines().next(), Some(format!("pem {}", bundle.len()).as_str()), "{output}");
    let got = report(&output);
    let blocks = bundle_blocks(&bundle);
    check_report(&got, &blocks, &BTreeMap::new());
    // macOS's cert.pem of Sep 3 2026 gives 92 of its 128 (the rest are on
    // lib/tls/distrust.lsc's list), a build host's ca-certificates 117 of 120.
    assert!(got.roots.len() >= 80, "only {} roots in {}", got.roots.len(), path.display());
    eprintln!(
        "{}: {} bytes, {} CERTIFICATE blocks: {} roots, {} copies, {} left out",
        path.display(),
        bundle.len(),
        blocks.len(),
        got.roots.len(),
        blocks.len() - got.roots.len() - got.skipped.len(),
        got.skipped.len()
    );
    for (n, why) in &got.skipped {
        eprintln!("  left out: block {n}: {why}");
    }
    for (kind, count) in &got.keys {
        eprintln!("  {kind}: {count}");
    }
    match openssl_kinds(&blocks) {
        Some(kinds) => {
            for (hash, kind) in &got.roots {
                assert_eq!(Some(kind), kinds.get(hash), "the key of root {hash}");
            }
            eprintln!("  each root's key is the one `openssl x509 -text` names");
        }
        None => eprintln!("  `openssl` is not on PATH: the kinds of key are not checked"),
    }
}

/// `n` bytes that are not UTF-8, and a line end.
fn binary_junk(n: usize) -> Vec<u8> {
    let mut out: Vec<u8> = (0..n).map(|i| [0xff, 0xfe, 0xe9, 0x80, 0x00, b'-'][i % 6]).collect();
    out.push(b'\n');
    out
}

/// A PEM block of `der`, written in one of 6 ways by `style`, each with
/// its own white space and line ends.
fn styled_block(label: &str, der: &[u8], style: usize) -> Vec<u8> {
    let text = base64_encode(der);
    let lines = |width: usize| -> Vec<String> {
        text.as_bytes().chunks(width).map(|c| String::from_utf8(c.to_vec()).unwrap()).collect()
    };
    let (begin, end) = (format!("-----BEGIN {label}-----"), format!("-----END {label}-----"));
    let joined = |parts: Vec<String>, eol: &str| -> Vec<u8> { (parts.join(eol) + eol).into_bytes() };
    match style % 6 {
        // CR LF line ends.
        0 => joined([vec![begin], lines(64), vec![end]].concat(), "\r\n"),
        // Lines of 76, as MIME writes them, with trailing white space.
        1 => joined(
            [vec![begin + "  "], lines(76).into_iter().map(|l| l + " \t").collect(), vec![end + "\t"]]
                .concat(),
            "\n",
        ),
        // One line.
        2 => joined(vec![begin, text.clone(), end], "\n"),
        // Indented, with blank lines inside.
        3 => joined(
            [
                vec![format!("  {begin}"), String::new()],
                lines(64).into_iter().map(|l| format!("\t{l}")).collect(),
                vec![String::new(), format!("    {end}")],
            ]
            .concat(),
            "\n",
        ),
        // CR line ends.
        4 => joined([vec![begin], lines(64), vec![end]].concat(), "\r"),
        // As OpenSSL writes it.
        _ => joined([vec![begin], lines(64), vec![end]].concat(), "\n"),
    }
}

/// The system's roots in a bundle with junk between blocks: comments,
/// `openssl x509 -text`'s text, bytes that are not UTF-8, blocks of other
/// labels (one of them a root's own DER as a TRUSTED CERTIFICATE), lines
/// that look like boundaries, each block written in one of 6 ways, a copy
/// of an earlier block, and three bad blocks: one that is not base64, one
/// with no END line, and one whose END line names another label. The roots
/// must be the clean bundle's, in order, and the bad blocks left out.
#[test]
fn the_system_roots_with_junk_between_blocks() {
    let Some((_, bundle)) = system_bundle() else {
        eprintln!("no system CA bundle: skipped");
        return;
    };
    let clean = bundle_blocks(&bundle);
    let mut pem: Vec<u8> = b"# A bundle with junk between its blocks\n".to_vec();
    // Each CERTIFICATE block written, in order, and the planted bad ones.
    let mut written: Vec<Vec<u8>> = Vec::new();
    let mut planted = BTreeMap::new();
    for (i, der) in clean.iter().enumerate() {
        match i % 8 {
            0 => pem.extend_from_slice(b"### a comment\n=== /CN=a name\n"),
            1 => pem.extend_from_slice(b"Certificate:\n    Data:\n        Version: 3 (0x2)\n        Signature Algorithm: sha256WithRSAEncryption\n            -----\n"),
            2 => pem.extend(binary_junk(40)),
            3 => pem.extend(styled_block("TRUSTED CERTIFICATE", der, 5)),
            4 => pem.extend_from_slice(b"\n\n\t \n-----END CERTIFICATE-----\nx -----BEGIN CERTIFICATE-----\n"),
            5 => pem.extend(styled_block("PRIVATE KEY", b"0\x03\x02\x01\x00", 5)),
            6 => pem.extend(styled_block("X509 CRL", b"0\x00", 0)),
            _ => {}
        }
        if i == 3 {
            // A copy of the first block.
            pem.extend(styled_block("CERTIFICATE", &clean[0], 2));
            written.push(clean[0].clone());
        }
        if i == 5 {
            // The second block, with a character that is not base64.
            let text = String::from_utf8(styled_block("CERTIFICATE", &clean[1], 5)).unwrap();
            let at = text.find('\n').unwrap() + 10;
            pem.extend_from_slice(format!("{}*{}", &text[..at], &text[at + 1..]).as_bytes());
            written.push(Vec::new());
            planted.insert(written.len(), "not base64: not a base64 character".to_string());
        }
        if i == 7 {
            // The third block with no END line, then one whose END line
            // names another label.
            let text = String::from_utf8(styled_block("CERTIFICATE", &clean[2], 5)).unwrap();
            let cut = text.rfind("-----END").unwrap();
            pem.extend_from_slice(&text.as_bytes()[..cut]);
            written.push(Vec::new());
            planted.insert(written.len(), "no END line before the BEGIN line".to_string());
            pem.extend_from_slice(&text.as_bytes()[..cut]);
            pem.extend_from_slice(b"-----END PRIVATE KEY-----\n");
            written.push(Vec::new());
            planted.insert(written.len(), "it ends with the line -----END PRIVATE KEY-----".to_string());
        }
        pem.extend(styled_block("CERTIFICATE", der, i));
        written.push(der.clone());
    }
    pem.extend_from_slice(b"trailing junk with no line end");
    let directory = scratch("junk-bundle");
    let file = directory.join("junk.pem");
    std::fs::write(&file, &pem).unwrap();

    let program = roots_program("junk");
    let output = program.run(&["file", file.to_str().unwrap()], &[], false);
    let got = report(&output);
    check_report(&got, &written, &planted);
    let clean_report = report(&program.run(&["system"], &[], false));
    assert_eq!(got.roots, clean_report.roots, "the roots of the junk bundle are the clean bundle's");
    assert_eq!(got.skipped.len(), clean_report.skipped.len() + planted.len(), "{output}");
}

/// Each file `systemPem` reads is a PEM of its own, as Go
/// reads each with AppendCertsFromPEM: a root whose block is cut across
/// two files of SSL_CERT_DIR is no root, though the files together would
/// make one. Through `systemPem` and `parseRoots`, natively and on node.
#[test]
fn a_root_cut_across_two_files_is_no_root() {
    let directory = scratch("cut-across-files-pems");
    let bundle = directory.join("bundle.pem");
    std::fs::write(&bundle, AMAZON_ROOT_CA_4).unwrap();
    let halves = directory.join("halves");
    std::fs::create_dir_all(&halves).unwrap();
    let amazon = AMAZON_ROOT_CA_3.as_bytes();
    // The cut falls in the base64, after the BEGIN line and four lines.
    let cut = 28 + 65 * 4;
    std::fs::write(halves.join("a.pem"), &amazon[..cut]).unwrap();
    std::fs::write(halves.join("b.pem"), &amazon[cut..]).unwrap();
    let program = roots_program("cut-across-files");
    let environment =
        [("SSL_CERT_FILE", bundle.to_str().unwrap()), ("SSL_CERT_DIR", halves.to_str().unwrap())];
    let output = program.run(&["system"], &environment, false);
    let four = bundle_blocks(AMAZON_ROOT_CA_4.as_bytes()).remove(0);
    let got = report(&output);
    assert_eq!(got.roots, vec![(sha256_hex(&four), "p384".to_string())], "{output}");
    assert!(output.lines().any(|l| l == "skip file 2, block 1 at line 1: no END line"), "{output}");
    assert!(output.lines().any(|l| l == "skipped 1"), "{output}");
    // Together, in one file, they are a root.
    std::fs::write(halves.join("a.pem"), amazon).unwrap();
    std::fs::write(halves.join("b.pem"), b"").unwrap();
    let got = report(&program.run(&["system"], &environment, false));
    assert_eq!(got.roots.len(), 2);
    assert!(got.skipped.is_empty());
}

// ---------------------------------------------------------------------
// lsc/tls_roots.

/// lib/tls_roots/harness, built against lib/tls_roots.
fn tls_roots_program() -> Program {
    let directory = scratch("tls-roots");
    let library = root().join("lib/tls_roots");
    let manifest = std::fs::read_to_string(library.join("harness/package.lsc"))
        .unwrap()
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::copy(library.join("harness/main.lsc"), directory.join("main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    Program::build(directory)
}

/// What the harness prints for `files`, the PEMs `systemPem` gives: their
/// count and size in all, and each one's SHA-256.
fn read_as(files: &[Vec<u8>]) -> String {
    let hashes: Vec<String> = files.iter().map(|f| sha256_hex(f)).collect();
    format!("ok {} {} {}", files.len(), files.iter().map(Vec::len).sum::<usize>(), hashes.join(" "))
}

/// One case of `systemPem`: its name, the environment it sets, and what
/// it must read.
type RootsCase = (&'static str, Vec<(&'static str, String)>, String);

/// `systemPem` reads as docs/l8-tls.md's "The root store" says, the same
/// natively and on node: SSL_CERT_FILE alone, else the first bundle path
/// that reads; then each file of each SSL_CERT_DIR directory, in order of
/// name, each file a PEM of its own, as it is. A path that does not read
/// is passed over, a FIFO or a device too, through a link or not, with no
/// hang; a directory named again is read once; a bound is an error.
#[test]
fn system_pem_reads_the_bundle_as_go_does() {
    let program = tls_roots_program();
    let base = program.directory.join("files");
    std::fs::create_dir_all(&base).unwrap();
    let write = |name: &str, text: &[u8]| -> PathBuf {
        let path = base.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    let bundle = write(
        "bundle.pem",
        b"# the bundle\n-----BEGIN CERTIFICATE-----\nMAMCAQE=\n-----END CERTIFICATE-----\n",
    );
    let not_utf8 = write("latin1.pem", b"# Fran\xe7ois\n");
    let a = write("one/a.pem", b"a: no line end");
    let b = write("one/b.crt", b"b\n");
    std::fs::create_dir_all(base.join("one/subdirectory")).unwrap();
    symlink("a.pem", base.join("one/c-hash.0")).unwrap();
    symlink(&bundle, base.join("one/d-link.pem")).unwrap();
    symlink("nothing-here", base.join("one/e-dangling.pem")).unwrap();
    let fifo = base.join("one/f-fifo");
    succeeded(Command::new("mkfifo").arg(&fifo).output().unwrap());
    let c = write("two/c.pem", b"c\n");
    let link = base.join("bundle-link.pem");
    symlink(&bundle, &link).unwrap();
    let fifo_link = base.join("fifo-link.pem");
    symlink(&fifo, &fifo_link).unwrap();
    let zero_link = base.join("zero-link.pem");
    symlink("/dev/zero", &zero_link).unwrap();
    let path_text = |p: &Path| p.to_str().unwrap().to_string();
    let one = path_text(&base.join("one"));
    let two = path_text(&base.join("two"));
    let read = |p: &Path| std::fs::read(p).unwrap();
    let paths = system_bundle().map(|(p, _)| p);
    let default = system_bundle().map(|(_, b)| b);

    let mut cases: Vec<RootsCase> = vec![
        ("SSL_CERT_FILE alone", vec![("SSL_CERT_FILE", path_text(&bundle))], read_as(&[read(&bundle)])),
        ("a link is followed", vec![("SSL_CERT_FILE", path_text(&link))], read_as(&[read(&bundle)])),
        (
            "a byte that is not UTF-8 comes back as it is",
            vec![("SSL_CERT_FILE", path_text(&not_utf8))],
            read_as(&[read(&not_utf8)]),
        ),
        (
            "a missing SSL_CERT_FILE falls back to nothing",
            vec![("SSL_CERT_FILE", path_text(&base.join("missing.pem")))],
            format!("error notFound {0} no CA bundle: {0}: not found; set SSL_CERT_FILE to a PEM bundle", path_text(&base.join("missing.pem"))),
        ),
        (
            "SSL_CERT_FILE names a directory",
            vec![("SSL_CERT_FILE", one.clone())],
            format!("error isDir {one} no CA bundle: {one}: is a directory; set SSL_CERT_FILE to a PEM bundle"),
        ),
        (
            "SSL_CERT_FILE names a FIFO, which is not opened",
            vec![("SSL_CERT_FILE", path_text(&fifo))],
            format!("error invalid {0} no CA bundle: {0}: not a regular file; set SSL_CERT_FILE to a PEM bundle", path_text(&fifo)),
        ),
        (
            "a link to a FIFO, which would hang a read",
            vec![("SSL_CERT_FILE", path_text(&fifo_link))],
            format!("error invalid {0} no CA bundle: {0}: not a regular file; set SSL_CERT_FILE to a PEM bundle", path_text(&fifo_link)),
        ),
        (
            "a device, which never ends",
            vec![("SSL_CERT_FILE", "/dev/zero".to_string())],
            "error invalid /dev/zero no CA bundle: /dev/zero: not a regular file; set SSL_CERT_FILE to a PEM bundle".to_string(),
        ),
        (
            "a link to a device",
            vec![("SSL_CERT_FILE", path_text(&zero_link))],
            format!("error invalid {0} no CA bundle: {0}: not a regular file; set SSL_CERT_FILE to a PEM bundle", path_text(&zero_link)),
        ),
        (
            "SSL_CERT_FILE and SSL_CERT_DIR",
            vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", format!(":{one}/::{two}:"))],
            // one/: a.pem, b.crt, the hash link to a.pem, the link to the
            // bundle; the subdirectory, the dangling link and the FIFO are
            // passed over. Then two/.
            read_as(&[read(&bundle), read(&a), read(&b), read(&a), read(&bundle), read(&c)]),
        ),
        (
            "a missing SSL_CERT_DIR directory is passed over",
            vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", format!("{}:{two}", path_text(&base.join("gone"))))],
            read_as(&[read(&bundle), read(&c)]),
        ),
        (
            "nothing reads",
            vec![("SSL_CERT_FILE", path_text(&base.join("missing.pem"))), ("SSL_CERT_DIR", path_text(&base.join("gone")))],
            format!(
                "error notFound null no CA bundle: {0}: not found; {1}: not found; set SSL_CERT_FILE to a PEM bundle",
                path_text(&base.join("missing.pem")),
                path_text(&base.join("gone"))
            ),
        ),
    ];
    // A name that is not UTF-8 names no file a program can open, so it is
    // passed over, and the directory's other files still read (Linux only:
    // APFS refuses such a name).
    if cfg!(target_os = "linux") {
        use std::os::unix::ffi::OsStrExt;
        let g = write("three/g.pem", b"g\n");
        std::fs::write(base.join("three").join(std::ffi::OsStr::from_bytes(b"bad\xff.pem")), b"bad\n")
            .unwrap();
        cases.push((
            "a name that is not UTF-8 is passed over alone",
            vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", path_text(&base.join("three")))],
            read_as(&[read(&bundle), read(&g)]),
        ));
    }
    if let Some(default) = &default {
        let first = paths.clone().unwrap();
        cases.push((
            "neither: the first bundle path that reads",
            vec![],
            read_as(std::slice::from_ref(default)),
        ));
        cases.push((
            "SSL_CERT_FILE empty is not set",
            vec![("SSL_CERT_FILE", String::new())],
            read_as(std::slice::from_ref(default)),
        ));
        cases.push((
            "SSL_CERT_DIR alone adds to the bundle",
            vec![("SSL_CERT_DIR", two.clone())],
            read_as(&[default.clone(), read(&c)]),
        ));
        eprintln!("the default bundle: {}", first.display());
    }
    // A file the program may not read, unless the test runs as root.
    let locked = write("locked.pem", b"locked\n");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&locked).is_err() {
        cases.push((
            "a file that may not be read",
            vec![("SSL_CERT_FILE", path_text(&locked))],
            format!("error permission {0} no CA bundle: {0}: permission denied; set SSL_CERT_FILE to a PEM bundle", path_text(&locked)),
        ));
    }
    // The bounds: 16 MiB in all, 10,000 names in all, and 64 directories.
    let big = write("big.pem", &vec![b'#'; 16 * 1024 * 1024 + 1]);
    cases.push((
        "a bundle past 16 MiB",
        vec![("SSL_CERT_FILE", path_text(&big))],
        format!("error tooLarge {0} {0} holds 16777217 bytes, which would take the roots past 16777216 bytes, the most lsc/tls's parseRoots reads", path_text(&big)),
    ));
    // 16 MiB less a byte, and c.pem's 2: one byte past, with no line end
    // between files.
    let nearly = write("nearly.pem", &vec![b'#'; 16 * 1024 * 1024 - 1]);
    cases.push((
        "a directory's file past 16 MiB in all",
        vec![("SSL_CERT_FILE", path_text(&nearly)), ("SSL_CERT_DIR", two.clone())],
        format!("error tooLarge {0}/c.pem {0}/c.pem holds 2 bytes, which would take the roots past 16777216 bytes, the most lsc/tls's parseRoots reads", two),
    ));
    // 7 names in one/ and 9,995 in crowded/: each under the bound of
    // 10,000 names, but past it together.
    let crowded = base.join("crowded");
    std::fs::create_dir_all(&crowded).unwrap();
    for i in 0..9_995 {
        std::fs::write(crowded.join(format!("{i:05}.pem")), b"").unwrap();
    }
    cases.push((
        "directories of more than 10,000 names in all",
        vec![
            ("SSL_CERT_FILE", path_text(&bundle)),
            ("SSL_CERT_DIR", format!("{one}:{}", path_text(&crowded))),
        ],
        format!(
            "error tooLarge {0} SSL_CERT_DIR's directories hold more than 10000 names, 9995 of them in {0}",
            path_text(&crowded)
        ),
    ));
    // A directory named again is read once, so a long SSL_CERT_DIR of one
    // directory costs no more than the directory.
    // A root cut across two files: two PEMs, each as it is.
    let amazon = AMAZON_ROOT_CA_3.as_bytes();
    let cut = amazon.len() / 2;
    let first_half = write("cut/first.pem", &amazon[..cut]);
    write("halves/second.pem", &amazon[cut..]);
    cases.push((
        "a file cut in two is two PEMs",
        vec![("SSL_CERT_FILE", path_text(&first_half)), ("SSL_CERT_DIR", path_text(&base.join("halves")))],
        read_as(&[amazon[..cut].to_vec(), amazon[cut..].to_vec()]),
    ));
    cases.push((
        "a directory named again is read once",
        vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", format!("{two}:{two}/:{two}:{two}"))],
        read_as(&[read(&bundle), read(&c)]),
    ));
    let many: Vec<String> = (0..65).map(|i| path_text(&base.join(format!("gone-{i}")))).collect();
    cases.push((
        "more than 64 directories",
        vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", many.join(":"))],
        "error tooLarge null SSL_CERT_DIR names more than 64 directories".to_string(),
    ));
    let sixty_four = many[..64].join(":");
    cases.push((
        "64 directories, none there",
        vec![("SSL_CERT_FILE", path_text(&bundle)), ("SSL_CERT_DIR", format!("{sixty_four}:{}", many[0]))],
        read_as(&[read(&bundle)]),
    ));

    let mut problems = Vec::new();
    for (i, (name, environment, want)) in cases.iter().enumerate() {
        let environment: Vec<(&str, &str)> = environment.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let output = program.run(&[], &environment, i == 0);
        let first = output.lines().next().unwrap_or("");
        if first != want {
            problems.push(format!("{name}:\n  got  {first}\n  want {want}"));
        }
        let paths_line = output.lines().nth(1).unwrap_or("");
        let want_paths = if cfg!(target_os = "macos") {
            "paths /etc/ssl/cert.pem".to_string()
        } else {
            "paths /etc/ssl/certs/ca-certificates.crt /etc/pki/tls/certs/ca-bundle.crt /etc/ssl/ca-bundle.pem /etc/pki/tls/cacert.pem /etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem /etc/ssl/cert.pem".to_string()
        };
        assert_eq!(paths_line, want_paths, "{name}");
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
    // A setting that is not UTF-8 is an `InvalidDataError`, never the
    // system bundle in its place, which would trust more than the setting
    // asked for. Linux only, where node reads the bytes.
    if cfg!(target_os = "linux") {
        use std::os::unix::ffi::OsStrExt;
        let odd = std::ffi::OsStr::from_bytes(b"/etc/ssl/\xff.pem");
        let mut runs = vec![(program.native.clone(), false)];
        if let Some(script) = &program.node {
            runs.push((script.clone(), true));
        }
        for name in BUNDLE_VARIABLES {
            let want = format!("error invalidData null the value of {name} is not UTF-8");
            for (path, node) in &runs {
                let mut command = program.command(path, *node, &[], &[]);
                command.env(name, odd);
                let output = succeeded(command.output().unwrap());
                let first = output.lines().next().unwrap_or("");
                if first != want {
                    problems.push(format!("{name} not UTF-8 (node {node}):\n  got  {first}\n  want {want}"));
                }
            }
        }
        // On node, an SSL_CERT_FILE that a `--require` preload sets is the
        // bundle, as `env.get` reads the environment the program loaded with.
        if let Some(script) = &program.node {
            let preload = base.join("preload.cjs");
            std::fs::write(&preload, format!("process.env.SSL_CERT_FILE = {:?};\n", path_text(&bundle)))
                .unwrap();
            let mut command = Command::new("node");
            command.current_dir(&program.directory).arg("--require").arg(&preload).arg(script);
            for name in BUNDLE_VARIABLES {
                command.env_remove(name);
            }
            let output = succeeded(command.output().unwrap());
            let first = output.lines().next().unwrap_or("").to_string();
            let want = read_as(&[read(&bundle)]);
            if first != want {
                problems
                    .push(format!("SSL_CERT_FILE set by a preload (node):\n  got  {first}\n  want {want}"));
            }
        }
    }
    assert!(problems.is_empty(), "{} of {} cases:\n{}", problems.len(), cases.len(), problems.join("\n"));
}
