//! `lsc pkg witness-status` and `lsc pkg report-fork` on a registry, cosignatures and fork reports
//! that the Rust lsc and `ssh-keygen` made, against what the Rust lsc
//! printed for each command. The suites that reach these commands
//! (tests/serving.rs, `a_witness_cosigns_a_served_log`) also need `lsc pkg
//! publish` (tested in lsc by tests/compiler_lsc_pkg_writers.rs); this is
//! their proof, and it tests lsc2 with the Rust lsc gone: each case carries
//! what it must print.
//!
//! tests/compiler_lsc_pkg_registry/ holds the fixtures, made once by the
//! Rust lsc (`lsc pkg registry init`, `owner add` and `witness`) and by
//! `ssh-keygen -Y sign` for the cosignatures dated by hand, with only the
//! public keys kept (cases.txt's comment says how), and cases.txt, the
//! cases:
//!
//! ```text
//! -- case <name> --
//! <the arguments after `lsc`, split at spaces; `$DIR` is the fixtures' folder>
//! -- status <exit status> --
//! -- stdout --                (or `-- stdout is <file> --`: that file's bytes)
//! <lines>
//! -- stderr --
//! <lines>
//! ```
//!
//! A section left out is empty. Each command runs in the fixtures'
//! folder, and only reads it. A count of seconds, which depends on when
//! the test runs, is `<N>` in both texts, and what `ssh-keygen` says of a
//! signature that does not verify, which depends on its version, is cut
//! (`masked`).
//!
//! `lsc_as_lsc_prints_what_each_case_records` runs the cases through
//! lsc2's front door, lsc2 started as `lsc`, as users run it.
//!
//! The record is what the Rust lsc printed (2b5f20c7, cases.txt's
//! comment), held to it by a test of its own until the Rust
//! lsc was deleted. That test went with it. With `LSC_PKG_REGISTRY_RECORD=1`,
//! `lsc_prints_what_each_case_records` writes cases.txt again from lsc2's
//! output instead, for a deliberate change of what lsc2 prints; the diff
//! of cases.txt is then that change, for its review to read.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_pkg_registry")
}

/// What a command printed, and its exit status.
#[derive(Debug, PartialEq)]
struct Printed {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// One case of cases.txt.
struct Case {
    name: String,
    args: String,
    status: i32,
    stdout: Vec<u8>,
    /// The file whose bytes standard output must be, for `stdout is`.
    stdout_file: Option<String>,
    stderr: Vec<u8>,
}

/// The comment before the first case, and the cases of `text`.
fn parse(text: &str) -> (String, Vec<Case>) {
    let mut comment = String::new();
    let mut cases: Vec<Case> = Vec::new();
    let mut section = "";
    let mut args_read = false;
    for line in text.split_inclusive('\n') {
        let header = line.trim_end_matches('\n').strip_prefix("-- ").and_then(|l| l.strip_suffix(" --"));
        if let Some(header) = header {
            if let Some(name) = header.strip_prefix("case ") {
                cases.push(Case {
                    name: name.to_string(),
                    args: String::new(),
                    status: 0,
                    stdout: Vec::new(),
                    stdout_file: None,
                    stderr: Vec::new(),
                });
                section = "args";
                args_read = false;
                continue;
            }
            let case = cases.last_mut().expect("a section before the first case");
            if let Some(status) = header.strip_prefix("status ") {
                case.status = status.parse().expect("a status is a number");
                section = "";
            } else if let Some(file) = header.strip_prefix("stdout is ") {
                case.stdout_file = Some(file.to_string());
                section = "";
            } else if header == "stdout" || header == "stderr" {
                section = if header == "stdout" { "stdout" } else { "stderr" };
            } else {
                panic!("cases.txt: unknown section `{header}`");
            }
            continue;
        }
        match (cases.last_mut(), section) {
            (None, _) => comment.push_str(line),
            (Some(case), "args") if !args_read => {
                case.args = line.trim_end_matches('\n').to_string();
                args_read = true;
            }
            (Some(case), "stdout") => case.stdout.extend_from_slice(line.as_bytes()),
            (Some(case), "stderr") => case.stderr.extend_from_slice(line.as_bytes()),
            (Some(_), _) if line.trim().is_empty() => {}
            (Some(case), s) => {
                panic!("cases.txt: case `{}`: a line out of place in `{s}`: {line}", case.name)
            }
        }
    }
    (comment, cases)
}

/// The cases of cases.txt.
fn cases() -> (String, Vec<Case>) {
    let text = std::fs::read_to_string(fixtures().join("cases.txt")).unwrap();
    parse(&text)
}

/// What the Rust lsc says before `ssh-keygen`'s own words about a signature
/// that does not verify, which differ between its versions. They are one
/// line on the hosts the cases were recorded on.
const UNVERIFIED: &str = "a signature does not verify: ";

/// `bytes` with each run of digits right before ` seconds` written `<N>`,
/// and the rest of the line after `UNVERIFIED` written `<ssh-keygen's
/// words>`.
fn masked(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut rest: &str = &text;
    while let Some(at) = rest.find(" seconds") {
        let before = &rest[..at];
        let digits = before.bytes().rev().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            out.push_str(&before[..before.len() - digits]);
            out.push_str("<N>");
        } else {
            out.push_str(before);
        }
        out.push_str(" seconds");
        rest = &rest[at + " seconds".len()..];
    }
    out.push_str(rest);
    if let Some(at) = out.find(UNVERIFIED) {
        let from = at + UNVERIFIED.len();
        let to = out[from..].find('\n').map_or(out.len(), |n| from + n);
        out.replace_range(from..to, "<ssh-keygen's words>");
    }
    out.into_bytes()
}

/// `case`'s command, run by `program` in the fixtures' folder, with no
/// compiler switch set, and any hand-off logged in `door`'s folder.
fn run(program: &Path, case: &Case, door: Option<&Path>) -> Printed {
    let dir = fixtures();
    let args: Vec<String> = case.args.split(' ').map(|a| a.replace("$DIR", &dir.to_string_lossy())).collect();
    let mut command = Command::new(program);
    command
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_FIX_LOG")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .args(&args);
    if let Some(door) = door {
        command.env("LSC_HAND_OFF_LOG", door.join("hand-offs.jsonl"));
    }
    let output = command.checked_output();
    Printed { status: output.status.code(), stdout: output.stdout, stderr: output.stderr }
}

/// How `got` differs from what `case` records, or nothing. Standard
/// output that is a file's bytes must be them exactly, as a report that
/// is not UTF-8 is.
fn difference(case: &Case, got: &Printed) -> Option<String> {
    let stdout = match &case.stdout_file {
        Some(file) => std::fs::read(fixtures().join(file)).unwrap(),
        None => case.stdout.clone(),
    };
    let show = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    let differs = match &case.stdout_file {
        Some(_) => got.stdout != stdout,
        None => masked(&got.stdout) != masked(&stdout),
    };
    if differs {
        return Some(format!(
            "{}: `{}`: standard output:\n  want: {:?}\n  got:  {:?}",
            case.name,
            case.args,
            show(&stdout),
            show(&got.stdout)
        ));
    }
    if masked(&got.stderr) != masked(&case.stderr) {
        return Some(format!(
            "{}: `{}`: standard error:\n  want: {:?}\n  got:  {:?}",
            case.name,
            case.args,
            show(&case.stderr),
            show(&got.stderr)
        ));
    }
    (got.status != Some(case.status))
        .then(|| format!("{}: `{}`: exit status {:?}, not {}", case.name, case.args, got.status, case.status))
}

/// Each case's differences under `program`.
fn failures(program: &Path, door: Option<&Path>) -> Vec<String> {
    let (_, cases) = cases();
    assert!(cases.len() >= 20, "cases.txt holds {} cases", cases.len());
    cases.iter().filter_map(|case| difference(case, &run(program, case, door))).collect()
}

/// lsc2 prints, on each stream, what the Rust lsc printed for each case,
/// and exits as it did. With `LSC_PKG_REGISTRY_RECORD=1`, cases.txt is
/// written again from lsc's output (`record`).
#[test]
fn lsc_prints_what_each_case_records() {
    if std::env::var_os("LSC_PKG_REGISTRY_RECORD").is_some() {
        record(lsc());
        return;
    }
    let failed = failures(lsc(), None);
    assert!(failed.is_empty(), "\n{}", failed.join("\n\n"));
}

/// lsc2 started as `lsc`, the front door (compiler/lsc/front.lsc), prints
/// what each case records too, with a stand-in Rust lsc beside it and with
/// none, as every user's lsc is after R-day: it does these commands
/// itself, never in a child whose output it holds as text, which would
/// drop a report that is not UTF-8, and never hands one over.
#[test]
fn lsc_as_lsc_prints_what_each_case_records() {
    for rust in [true, false] {
        let dir = shared_lsc::homed_scratch(if rust { "pkg-registry-door" } else { "pkg-registry-bare" });
        std::fs::copy(lsc(), dir.join("lsc")).unwrap();
        if rust {
            let fake = dir.join("lsc-rust");
            std::fs::write(
                &fake,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$(dirname \"$0\")/rust.calls\"\nprintf 'rust-lsc %s\\n' \"$*\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let failed = failures(&dir.join("lsc"), Some(&dir));
        assert!(failed.is_empty(), "as `lsc`, Rust lsc beside it: {rust}:\n{}", failed.join("\n\n"));
        assert!(!dir.join("rust.calls").exists(), "the Rust lsc was started");
        assert!(!dir.join("hand-offs.jsonl").exists(), "a command was handed off");
    }
}

/// cases.txt written again from what `program` prints for each case,
/// keeping its comment and its cases' order. Standard output that is the
/// bytes of the file a case names last is recorded as `stdout is` that
/// file.
fn record(program: &Path) {
    let (comment, cases) = cases();
    let mut out = comment;
    for case in &cases {
        let got = run(program, case, None);
        out.push_str(&format!("-- case {} --\n{}\n", case.name, case.args));
        out.push_str(&format!("-- status {} --\n", got.status.unwrap_or(-1)));
        let file = case.args.rsplit(' ').next().unwrap_or("");
        let stored = std::fs::read(fixtures().join(file)).ok();
        if !got.stdout.is_empty() && stored.as_deref() == Some(got.stdout.as_slice()) {
            out.push_str(&format!("-- stdout is {file} --\n"));
        } else if !got.stdout.is_empty() {
            out.push_str("-- stdout --\n");
            out.push_str(&String::from_utf8(masked(&got.stdout)).unwrap());
        }
        if !got.stderr.is_empty() {
            out.push_str("-- stderr --\n");
            out.push_str(&String::from_utf8(masked(&got.stderr)).unwrap());
        }
    }
    std::fs::write(fixtures().join("cases.txt"), out).unwrap();
}
