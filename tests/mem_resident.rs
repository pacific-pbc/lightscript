//! `mem.resident()` ("own memory use"),
//! this process's resident and peak resident bytes as a `ResidentMemory`,
//! `| IoError` (docs/reference.md, "Memory budgets", item 9).
//!
//! 1. Natively on Linux, the program's reading agrees with the VmRSS and
//!    VmHWM lines of /proc/self/status that it reads itself right after,
//!    peak is at least resident, and 64 MiB the program writes shows in
//!    both.
//! 2. Under `mem.split(n)` it reports the whole process, not the split.
//! 3. Under `lsc run --os-sandbox` it still reads: the Landlock
//!    rules leave the process its own /proc/self.
//! 4. It waits: a call without `<=` is a compile error.
//! 5. On node, `process.memoryUsage().rss` and `resourceUsage().maxRSS`.
//! 6. macOS's route, Mach `task_info` (MACH_TASK_BASIC_INFO), builds for
//!    macOS arm64; it is cross-built only here.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const MIB: u64 = 1 << 20;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("mem_resident")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// Reads `mem.resident()`, then /proc/self/status (on Linux), then writes
/// 64 MiB and reads again, then reads under a `mem.split` of 1 MiB. Each
/// reading is a line `<label> <bytes> <peakBytes>`, or `<label> error
/// <message>`; the status file's text follows the first.
const READ: &str = r#"fn show[log](label: str, r: ResidentMemory | IoError) -> null | IoError:
  if r is IoError:
    shown <= log.out(f'${label} error ${r.message}')
    return shown
  shown <= log.out(f'${label} ${r.bytes} ${r.peakBytes}')
  shown

fn whole[mem]() -> ResidentMemory | IoError:
  r <= mem.resident()
  r

fn main[mem, fs, log]():
  first <= mem.resident()
  status <= fs.readTextStrict("/proc/self/status")
  _ <= show[log]("first", first)
  if status is str: _ <= log.out(status)
  big = "x".repeat(67108864)
  grown <= mem.resident()
  _ <= show[log]("grown", grown)
  split <= whole[mem.split(1048576)]()
  _ <= show[log]("split", split)
  _ <= log.out(f'length ${big.length()}')
"#;

/// The two numbers of the line that starts `label `, which must not be an
/// error.
fn reading(stdout: &str, label: &str) -> (u64, u64) {
    let line = stdout
        .lines()
        .find(|l| l.starts_with(&format!("{label} ")))
        .unwrap_or_else(|| panic!("no `{label}` line in:\n{stdout}"));
    let parts: Vec<&str> = line.split(' ').collect();
    assert_eq!(parts.len(), 3, "{line}");
    (
        parts[1].parse().unwrap_or_else(|_| panic!("{line}")),
        parts[2].parse().unwrap_or_else(|_| panic!("{line}")),
    )
}

/// The bytes of /proc/self/status's `field` line, `<field>:   <n> kB`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn status_bytes(stdout: &str, field: &str) -> u64 {
    let line = stdout
        .lines()
        .find(|l| l.starts_with(&format!("{field}:")))
        .unwrap_or_else(|| panic!("no {field} line in:\n{stdout}"));
    let rest = line[field.len() + 1..].trim();
    let kb = rest.strip_suffix(" kB").unwrap_or_else(|| panic!("{line}"));
    kb.trim().parse::<u64>().unwrap() * 1024
}

#[cfg(target_os = "linux")]
#[test]
fn it_agrees_with_proc_self_status() {
    let dir = fresh("status");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let run = Command::new(dir.join("main")).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));

    let (bytes, peak) = reading(&stdout, "first");
    let rss = status_bytes(&stdout, "VmRSS");
    let hwm = status_bytes(&stdout, "VmHWM");
    // Each a whole number of KiB, as the kernel counts them.
    assert_eq!(bytes % 1024, 0, "{stdout}");
    assert_eq!(peak % 1024, 0, "{stdout}");
    assert!(bytes > 0 && peak >= bytes, "{stdout}");
    // The file is read after `mem.resident()`, and the read itself
    // allocates, so the file's count may be a little higher; never far.
    assert!(bytes.abs_diff(rss) <= 16 * MIB, "resident {bytes} vs VmRSS {rss}\n{stdout}");
    assert!(hwm >= peak && hwm - peak <= 16 * MIB, "peak {peak} vs VmHWM {hwm}\n{stdout}");

    // 64 MiB written shows in both.
    let (grown, grown_peak) = reading(&stdout, "grown");
    assert!(grown >= bytes + 48 * MIB, "grown {grown} from {bytes}\n{stdout}");
    assert!(grown_peak >= grown, "{stdout}");

    // A `mem.split` of 1 MiB still reads the whole process.
    let (split, split_peak) = reading(&stdout, "split");
    assert!(split >= 48 * MIB, "split {split}\n{stdout}");
    assert!(split_peak >= grown_peak, "{stdout}");
    assert!(stdout.contains("length 67108864\n"), "{stdout}");
}

/// On a Mac, natively, Mach's `task_info`: a positive resident size, a
/// peak at least as large, 64 MiB written showing in both, and the whole
/// process under a `mem.split`. The cross-build in `macos_builds` runs
/// everywhere; this runs only on macOS.
#[cfg(target_os = "macos")]
#[test]
fn it_reads_task_info_on_macos() {
    let dir = fresh("macos-run");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let run = Command::new(dir.join("main")).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    let (bytes, peak) = reading(&stdout, "first");
    assert!(bytes > MIB && peak >= bytes, "{stdout}");
    let (grown, grown_peak) = reading(&stdout, "grown");
    assert!(grown >= bytes + 48 * MIB, "grown {grown} from {bytes}\n{stdout}");
    assert!(grown_peak >= grown, "{stdout}");
    let (split, _) = reading(&stdout, "split");
    assert!(split >= 48 * MIB, "split {split}\n{stdout}");
}

/// The OS sandbox leaves a process its own /proc/self, so the reading
/// works under it.
#[cfg(target_os = "linux")]
#[test]
fn it_reads_under_the_os_sandbox() {
    let dir = fresh("sandbox");
    let source = "fn main[mem, log]():\n  r <= mem.resident()\n  if r is IoError:\n    _ <= log.out(f'error ${r.message}')\n    return\n  _ <= log.out(f'read ${r.bytes} ${r.peakBytes}')\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    let (bytes, peak) = reading(&stdout, "read");
    assert!(bytes > 0 && peak >= bytes, "{stdout}");
}

#[test]
fn it_waits() {
    let dir = fresh("waits");
    let source =
        "fn main[mem, log]():\n  r = mem.resident()\n  if r is ResidentMemory: _ <= log.out(f'${r.bytes}')\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("mem.resident"), "{stderr}");
    assert!(stderr.contains("<="), "{stderr}");
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

#[test]
fn node_reads_rss_and_max_rss() {
    if !node_available() {
        eprintln!("mem_resident: no node here; skipped");
        return;
    }
    let dir = fresh("node");
    let source = "fn whole[mem]() -> ResidentMemory | IoError:\n  r <= mem.resident()\n  r\n\nfn main[mem, log]():\n  r <= mem.resident()\n  s <= whole[mem.split(1048576)]()\n  if r is ResidentMemory and s is ResidentMemory:\n    _ <= log.out(f'read ${r.bytes} ${r.peakBytes}')\n    _ <= log.out(f'split ${s.bytes} ${s.peakBytes}')\n  else:\n    _ <= log.out(\"error\")\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let run = Command::new("node").arg(dir.join("main.mjs")).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    let (bytes, peak) = reading(&stdout, "read");
    assert!(bytes > MIB && peak >= bytes, "{stdout}");
    let (split, split_peak) = reading(&stdout, "split");
    assert!(split > MIB && split_peak >= split, "{stdout}");
}

/// Opens the file its argument names until the process has no descriptor
/// left, then reads `mem.resident()`: `error <message>` or `read`, then
/// `held <n>`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const EXHAUSTED: &str = r#"fn main[mem, fs, args, log]():
  path = args.list().get(0) ?: "main.lsc"
  mut held: List<FileHandle> = []
  let opened = 0
  while opened < 100000:
    h <= fs.open(path)
    if h is IoError: break
    now held.push(h)
    now opened = opened.add(1, saturate)
  r <= mem.resident()
  if r is IoError:
    _ <= log.out(f'error ${r.message}')
  else:
    _ <= log.out(f'read ${r.bytes}')
  _ <= log.out(f'held ${held.length()}')
"#;

/// `sh -c 'ulimit -n 64; exec "$@"'` around `program`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn with_few_descriptors(program: &[&str]) -> Output {
    Command::new("sh").arg("-c").arg("ulimit -n 64 && exec \"$@\"").arg("sh").args(program).output().unwrap()
}

/// With no descriptor left (EMFILE), the call is an `IoError`, natively
/// (its open of /proc/self/status fails) and on node (libuv's RSS read
/// opens /proc/self/stat), never a crash.
#[cfg(target_os = "linux")]
#[test]
fn no_descriptor_left_is_an_io_error() {
    let dir = fresh("exhausted");
    std::fs::write(dir.join("main.lsc"), EXHAUSTED).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let exe = dir.join("main");
    let held = dir.join("main.lsc");
    let held = held.to_str().unwrap();
    let run = with_few_descriptors(&[exe.to_str().unwrap(), held]);
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    assert!(stdout.starts_with("error cannot read /proc/self/status\n"), "{stdout}");
    assert!(!stdout.contains("held 0\n"), "{stdout}");

    if !node_available() {
        eprintln!("mem_resident: no node here; skipped node's half");
        return;
    }
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let script = dir.join("main.mjs");
    let run = with_few_descriptors(&["node", script.to_str().unwrap(), held]);
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    assert!(stdout.starts_with("error "), "{stdout}{}", text(&run.stderr));
    assert!(!stdout.contains("held 0\n"), "{stdout}");
}

/// macOS's route, Mach `task_info`, builds for macOS arm64.
#[test]
fn macos_builds() {
    let dir = fresh("macos");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let exe = dir.join("main-macos");
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}
