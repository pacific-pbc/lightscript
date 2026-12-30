//! lsc's module interfaces in verify mode (compiler/lsc/interfaces.lsc,
//! separate compilation's second step): a native build of
//! modules under `LSC_MODULE_INTERFACES=verify` compares each module's
//! check stamp and its reads of its imports' interfaces with the last build
//! of the same program, and logs each place they disagree.
//!
//! 1. Each class through the log, on one program built edit after edit
//!    (each edit also moves the root's text, so no build is the build
//!    cache's hit): first seen; a body edit to a small `pub` function that
//!    today's inliner copies across modules (a leaf of the build's inline
//!    plan) is IFACE-ONLY for its reader, and to a large one, which no
//!    plan inlines, is no disagreement; a `pub` signature change is
//!    agreement (both moved); a grown function that is not `pub` moves the
//!    later modules' bases, a KEY-ONLY naming `base`; and a seeded record,
//!    whose stamp and `signatures` input were changed by hand, gives a
//!    KEY-ONLY naming `signatures`; and a new call of the leaf in another
//!    module moves no reader's read.
//! 2. `off`, the kill switch, works out, reads and writes nothing, and
//!    the binary is the same under `off` and `verify`.
//! 3. Two programs whose `frames` modules declare a `struct Frame` with
//!    other fields, built in turn with one cache (one home), keep records
//!    of their own and never disagree on an edit that moves only the root.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh scratch folder for one test.
fn scratch(name: &str) -> PathBuf {
    let directory = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("module-interfaces")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// What `command` printed, tried again where a copy of lsc another test
/// thread just wrote is busy (ETXTBSY).
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// `lsc build main.lsc -o out` in `directory`, with its caches in `cache`,
/// the cache's log on and `LSC_MODULE_INTERFACES` set to `mode`; its
/// stderr. It must build.
fn build(directory: &Path, cache: &Path, mode: &str) -> String {
    build_with(directory, cache, mode, &[])
}

/// `build` with `vars` set too.
fn build_with(directory: &Path, cache: &Path, mode: &str, vars: &[(&str, &str)]) -> String {
    let mut command = Command::new(lsc());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_MODULE_INTERFACES", mode)
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_LINK_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        .args(["build", "main.lsc", "-o", "out"]);
    for (name, value) in vars {
        command.env(name, value);
    }
    let output = output_of(&mut command);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "the build ({mode}) failed: {stderr}");
    stderr
}

/// The `lsc build: interfaces:` lines of a build's stderr, without the
/// prefix.
fn said(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix("lsc build: interfaces: "))
        .map(str::to_string)
        .collect()
}

/// The verify's summary line, which every build under `verify` prints.
fn summary(stderr: &str) -> String {
    said(stderr)
        .into_iter()
        .find(|line| line.starts_with("verify: "))
        .unwrap_or_else(|| panic!("no summary line in: {stderr}"))
}

/// The KEY-ONLY and IFACE-ONLY lines of a build.
fn disagreements(stderr: &str) -> Vec<String> {
    said(stderr).into_iter().filter(|line| !line.starts_with("verify: ")).collect()
}

/// `old` in `file`, found exactly once, becomes `new`.
fn edit(directory: &Path, file: &str, old: &str, new: &str) {
    let path = directory.join(file);
    let was = std::fs::read_to_string(&path).unwrap();
    assert_eq!(was.matches(old).count(), 1, "`{old}` in {file}");
    std::fs::write(&path, was.replace(old, new)).unwrap();
}

/// Writes `files`, each a path under `directory` and its text.
fn write_all(directory: &Path, files: &[(&str, &str)]) {
    for (path, body) in files {
        let path = directory.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
}

/// The records' files under `cache` (interfaces.lsc, `ifaceRecordsPath`).
fn records(cache: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![cache.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(listed) = std::fs::read_dir(&dir) else { continue };
        for entry in listed {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().unwrap().to_str().unwrap().starts_with("module-interfaces-") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

const MAIN: &str = "import api
import other
import user

fn main[log]():
  log(\"run 0\")
  log(user.run().text())
  log(other.go().text())
";

/// `api`: a struct, a small leaf (`bump`, which today's inliner copies into
/// its callers in other modules), a large function that calls (`describe`,
/// no leaf), and `scaled`, whose signature an edit changes.
const API: &str = "pub struct Frame:
  a: int in 0..1000
  b: int in 0..1000 = 2

pub fn bump(n: int in 0..1000) -> int:
  n + 1

pub fn describe(f: Frame) -> str:
  let out = \"\"
  for i in [1, 2, 3]:
    now out = out + f'${f.a}:${f.b}:${i};'
  out

pub fn scaled(n: int in 0..1000) -> int:
  n * 2

fn grows() -> int:
  1
";

const USER: &str = "import api

pub fn run() -> int:
  f = api.Frame(a: 3)
  _ = api.describe(f)
  api.bump(f.a).add(api.scaled(f.b), saturate)
";

const OTHER: &str = "import api

pub fn go() -> int:
  f = api.Frame(a: 4)
  f.a
";

/// `main.lsc`'s "run <n>": each build edits the root, so each is a real
/// build, not the build cache's hit.
fn next_run(directory: &Path, n: usize) {
    edit(directory, "main.lsc", &format!("\"run {}\"", n - 1), &format!("\"run {n}\""));
}

#[test]
fn each_class_shows_in_the_log() {
    let directory = scratch("classes");
    let cache = directory.join("cache");
    write_all(
        &directory,
        &[("main.lsc", MAIN), ("api/api.lsc", API), ("user/user.lsc", USER), ("other/other.lsc", OTHER)],
    );
    let first = build(&directory, &cache, "verify");
    assert!(summary(&first).contains(" 0 agree, 0 key-only, 0 iface-only, 0 text moved, "), "{first}");
    assert!(
        summary(&first).contains("lsc.contract_leak_count=0; lsc.lsci_changed_reason={first_seen="),
        "{first}"
    );
    assert!(disagreements(&first).is_empty(), "{first}");

    // A small leaf's body: `user` reads it through the inliner, which its
    // check stamp does not key: IFACE-ONLY, in the inline part alone (a
    // leaf's body is no part of the check part). `other` reads no `bump`.
    next_run(&directory, 1);
    edit(&directory, "api/api.lsc", "  n + 1\n", "  n + 2\n");
    let leaf = build(&directory, &cache, "verify");
    assert_eq!(
        disagreements(&leaf),
        vec!["IFACE-ONLY user (check part moved: none; inline part moved: api; stamp unchanged)".to_string()],
        "{leaf}"
    );
    assert!(summary(&leaf).contains("lsc.contract_leak_count=1;"), "{leaf}");
    assert!(summary(&leaf).contains("inline_body=1"), "{leaf}");

    // A large function's body: no plan inlines it, so no read moves.
    next_run(&directory, 2);
    edit(&directory, "api/api.lsc", "f'${f.a}:${f.b}:${i};'", "f'${f.a}/${f.b}/${i};'");
    let large = build(&directory, &cache, "verify");
    assert!(disagreements(&large).is_empty(), "{large}");
    assert!(summary(&large).contains(" 0 key-only, 0 iface-only, "), "{large}");
    assert!(summary(&large).contains("lsc.contract_leak_count=0;"), "{large}");

    // A `pub` signature `user` reads: its stamp and its read both move.
    next_run(&directory, 3);
    edit(
        &directory,
        "api/api.lsc",
        "pub fn scaled(n: int in 0..1000) -> int:",
        "pub fn scaled(n: int in 0..1000, by: int in 0..10 = 2) -> int:",
    );
    edit(&directory, "api/api.lsc", "  n * 2\n", "  n * by\n");
    let signature = build(&directory, &cache, "verify");
    assert!(disagreements(&signature).is_empty(), "{signature}");
    assert!(summary(&signature).contains("lsc.contract_leak_count=0;"), "{signature}");
    assert!(summary(&signature).contains("fn_signatures="), "{signature}");

    // A function that is not `pub` grown past `api`'s slot moves the later
    // modules' bases, which their stamps hold and no interface does.
    next_run(&directory, 4);
    let mut grown = String::from("fn grows() -> int:\n  let n = 0\n");
    for _ in 0..400 {
        grown.push_str("  now n = n.add(1, saturate)\n");
    }
    grown.push_str("  n\n");
    edit(&directory, "api/api.lsc", "fn grows() -> int:\n  1\n", &grown);
    let base = build(&directory, &cache, "verify");
    let lines = disagreements(&base);
    assert!(!lines.is_empty(), "no KEY-ONLY after a base moved: {base}");
    for line in &lines {
        assert!(line.starts_with("KEY-ONLY "), "{base}");
        assert!(line.contains("(stamp: base; imports unchanged: "), "{base}");
    }
    assert!(summary(&base).contains(&format!("lsc.contract_leak_count={};", lines.len())), "{base}");
    assert!(summary(&base).contains(&format!("private_or_body_leak={}", lines.len())), "{base}");

    // A seeded KEY-ONLY: `other`'s record's stamp and `signatures` input
    // changed by hand, as if its key had moved with nothing it reads.
    let files = records(&cache);
    assert_eq!(files.len(), 1, "{files:?}");
    let record = std::fs::read_to_string(&files[0]).unwrap();
    let mut seeded = Vec::new();
    for line in record.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() == 5 && parts[0] == "m" && parts[1] == "other::" {
            let mut inputs: Vec<String> = parts[4].split(',').map(str::to_string).collect();
            inputs[5] = "0000000000000000".to_string();
            seeded.push(format!("m\t{}\t{}\t{}\t{}", parts[1], "00", parts[3], inputs.join(",")));
        } else {
            seeded.push(line.to_string());
        }
    }
    std::fs::write(&files[0], seeded.join("\n") + "\n").unwrap();
    next_run(&directory, 5);
    let seed = build(&directory, &cache, "verify");
    assert_eq!(
        disagreements(&seed),
        vec!["KEY-ONLY other (stamp: signatures; imports unchanged: api)".to_string()],
        "{seed}"
    );
    assert!(summary(&seed).contains(" 1 key-only, 0 iface-only, "), "{seed}");
    assert!(summary(&seed).contains("lsc.contract_leak_count=1;"), "{seed}");
    assert!(summary(&seed).contains("private_or_body_leak=1"), "{seed}");

    // A new call of the leaf `bump` in `other`: whether `bump` is a leaf is
    // its own ops' property, so `user`'s read of `api` does not move.
    next_run(&directory, 6);
    edit(&directory, "other/other.lsc", "  f.a\n", "  api.bump(f.a)\n");
    let call = build(&directory, &cache, "verify");
    assert!(disagreements(&call).is_empty(), "{call}");
}

#[test]
fn off_writes_nothing_and_changes_no_binary() {
    let directory = scratch("off");
    let cache = directory.join("cache");
    write_all(
        &directory,
        &[("main.lsc", MAIN), ("api/api.lsc", API), ("user/user.lsc", USER), ("other/other.lsc", OTHER)],
    );
    let off = build(&directory, &cache, "off");
    assert!(said(&off).is_empty(), "{off}");
    next_run(&directory, 1);
    let again = build(&directory, &cache, "off");
    assert!(said(&again).is_empty(), "{again}");
    assert!(records(&cache).is_empty(), "{:?}", records(&cache));
    let off_bytes = std::fs::read(directory.join("out")).unwrap();

    // The same source under verify, from a cache of its own, gives the
    // same bytes.
    let verify_cache = directory.join("cache-verify");
    let log = directory.join("timings.jsonl");
    let verify =
        build_with(&directory, &verify_cache, "verify", &[("LSC_TIMINGS_LOG", log.to_str().unwrap())]);
    assert!(summary(&verify).starts_with("verify: "), "{verify}");
    assert_eq!(records(&verify_cache).len(), 1);
    // A verify that compared nothing (every module first seen) still says
    // so in the timings log, which a build under `off` does not.
    let logged = std::fs::read_to_string(&log).unwrap();
    assert!(logged.contains("\"iface_new\":"), "{logged}");
    assert!(logged.contains("\"lsc.contract_leak_count\":0"), "{logged}");
    assert!(logged.contains("\"lsc.lsci_changed_reason\":{\"first_seen\":"), "{logged}");
    // The record lists the loaded modules first, then the hidden ones the
    // link adds after them (interfaces.lsc, `ifaceStampTexts`).
    let record = std::fs::read_to_string(&records(&verify_cache)[0]).unwrap();
    let prefixes: Vec<&str> = record
        .lines()
        .filter_map(|line| line.strip_prefix("m\t"))
        .map(|rest| rest.split('\t').next().unwrap())
        .collect();
    let first_hidden = prefixes.iter().position(|p| p.starts_with("lsc-builtin::")).unwrap_or(prefixes.len());
    assert!(prefixes[first_hidden..].iter().all(|p| p.starts_with("lsc-builtin::")), "{prefixes:?}");
    for loaded in ["", "api::", "other::", "user::"] {
        assert!(prefixes[..first_hidden].contains(&loaded), "{prefixes:?}");
    }
    assert!(std::fs::read(directory.join("out")).unwrap() == off_bytes, "verify changed the binary");
}

const FRAMES_A: &str = "pub struct Frame:
  a: int
  b: int
";

const FRAMES_B: &str = "pub struct Frame:
  a: str
  b: List<str>
";

const FRAME_USER: &str = "import frames

pub fn keep(f: frames.Frame) -> List<frames.Frame>:
  [f, f]
";

#[test]
fn two_programs_share_a_frame_type_name() {
    let top = scratch("frames");
    let cache = top.join("cache");
    for (name, frames, make) in
        [("a", FRAMES_A, "frames.Frame(a: 1, b: 2)"), ("b", FRAMES_B, "frames.Frame(a: \"x\", b: [\"y\"])")]
    {
        let main = format!(
            "import frames\nimport user\n\nfn main[log]():\n  log(\"run 0\")\n  log(user.keep({make}).length().text())\n"
        );
        write_all(
            &top.join(name),
            &[("main.lsc", &main), ("frames/frames.lsc", frames), ("user/user.lsc", FRAME_USER)],
        );
    }
    let a = top.join("a");
    let b = top.join("b");
    for directory in [&a, &b] {
        let first = build(directory, &cache, "verify");
        assert!(disagreements(&first).is_empty(), "{first}");
        assert!(summary(&first).contains(" 0 agree, "), "{first}");
    }
    assert_eq!(records(&cache).len(), 2, "each program keeps its own records");
    for n in 1..3 {
        for directory in [&a, &b] {
            next_run(directory, n);
            let again = build(directory, &cache, "verify");
            assert!(disagreements(&again).is_empty(), "{again}");
            assert!(summary(&again).contains(" 0 first seen"), "{again}");
        }
    }
}
