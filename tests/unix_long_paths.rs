//! Long native Unix socket paths use a parent directory fd on Linux, never
//! process-wide chdir. Darwin keeps a byte-counted error and TMPDIR advice.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn compile(dir: &Path, source: &str) -> PathBuf {
    let file = dir.join("main.lsc");
    let exe = dir.join("main");
    std::fs::write(&file, source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", file.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "build: {}", String::from_utf8_lossy(&out.stderr));
    exe
}

#[test]
fn deep_test_pay_paths_keep_working_without_chdir() {
    let dir = std::env::temp_dir().join(format!("lsc-unix-long-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A test_pay-shaped path: a long checkout/temp root, a per-run lt suffix,
    // a fixture directory, and the short socket filename the user chose.
    let deep = dir.join("checkout-and-temp-root-".repeat(5)).join("lt-0123456789ab").join("test_pay/fixture");
    std::fs::create_dir_all(&deep).unwrap();
    let path = deep.join("service.sock");
    assert!(path.as_os_str().len() >= 108);
    let link = deep.join("link.sock");
    let target = deep.join("keep.txt");
    std::fs::write(&target, "keep").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let oversized = deep.join("x".repeat(200));
    let non_directory = deep.join("regular-parent");
    std::fs::write(&non_directory, "not a directory").unwrap();
    let bad_parent = non_directory.join("service.sock");
    let source = format!(
        r#"fn denied[listen, net, log](path: str):
  a <= listen.unix(path)
  b <= net.unix(path, timeout_ms: 0)
  if a is IoError and b is IoError: print("narrowed refused")

fn descriptors[fs]() -> int:
  names <= fs.list("/proc/self/fd")
  if names is IoError: return -1
  names.length()

fn waiting[net](path: str) -> null | IoError:
  s <= net.unix(path, timeout_ms: 60000)
  c = s!
  now c.close()
  null

fn run[listen, net, log, task, clock, fs]() -> null | IoError:
  path = "{}"
  await denied[listen.onlyPath("other"), net.onlyPath("other"), log](path)
  bad <= listen.unix("{}")
  if bad is IoError: print("symlink refused")
  huge <= listen.unix("{}")
  if huge is IoError: print("basename: " + huge.message)
  bad_parent <= listen.unix("{}")
  if bad_parent is IoError and bad_parent is NotDirError: print("parent not a directory")
  started <= listen.unix(path, backlog: 1)
  if started is IoError:
    print("deep: " + started.message)
    return null
  listener = started
  a <= net.unix(path)!
  b <= net.unix(path)!
  // Warm up persistent timer/fs state before comparing descriptor counts.
  warm <= net.unix(path, timeout_ms: 5)
  before <= descriptors()
  let rounds = 0
  let timed = 0
  while rounds < 20:
    waited <= net.unix(path, timeout_ms: 5)
    if waited is IoError and waited is TimedOutError: now timed = timed + 1
    now rounds = rounds + 1
  stopped = task waiting(path)
  await clock.sleepMs(20)
  cancelled <= stopped.cancel()
  bounded <= within(ms: 20, waiting(path))
  after <= descriptors()
  if timed == 20 and cancelled is CancelledError and bounded is TimedOutError:
    print("deep deadlines and cancellation")
  if before > 0 and before == after: print("deep descriptors kept")
  // Linux's backlog 1 holds two connects. This timed call must retain its
  // directory fd while it sleeps and retries the full queue.
  pending = task net.unix(path, timeout_ms: 5000)
  await clock.sleepMs(50)
  accepted_result <= listener.accept(timeout_ms: 5000)
  c <= pending
  accepted = accepted_result!
  if c is IoError: return c
  print("deep connected")
  _ <= a.write("ping".bytes())!
  got <= accepted.read(max: 4, timeout_ms: 5000)!
  if got != null:
    text = got.text()
    if text is str and text == "ping": print("deep exchanged")
  now a.close()
  now b.close()
  now c.close()
  now accepted.close()
  now listener.close()
  again <= listen.unix(path)!
  now again.close()
  print("deep relistened")
  null

fn main[listen, net, log, task, clock, fs, env]():
  before = env.cwd()
  result <= run()
  if result is IoError: print("unexpected: " + result.message)
  after = env.cwd()
  if before is str and after is str and before == after: print("child cwd unchanged")
"#,
        path.display(),
        link.display(),
        oversized.display(),
        bad_parent.display(),
    );
    // Seed a stale socket using the same kernel directory-fd mechanism; no
    // chdir in this multithreaded Rust test process, either.
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let parent = std::fs::File::open(&deep).unwrap();
        let alias = format!("/proc/self/fd/{}/service.sock", parent.as_raw_fd());
        let stale = std::os::unix::net::UnixListener::bind(alias).unwrap();
        drop(stale);
    }
    let exe = compile(&dir, &source);
    let out = Command::new(exe).output().unwrap();
    assert!(out.status.success(), "run: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.starts_with("narrowed refused\nsymlink refused\nbasename: unix socket path is "),
        "{stdout}"
    );
    #[cfg(target_os = "linux")]
    assert!(
        stdout.ends_with("deep deadlines and cancellation\ndeep descriptors kept\ndeep connected\ndeep exchanged\ndeep relistened\nchild cwd unchanged\n"),
        "{stdout}"
    );
    #[cfg(target_os = "macos")]
    {
        assert!(
            stdout.contains(&format!(
                "deep: unix socket path is {} bytes; the limit is 103",
                path.as_os_str().len()
            )),
            "{stdout}"
        );
        assert!(stdout.contains("; try a shorter TMPDIR"), "{stdout}");
    }
    assert!(stdout.contains("child cwd unchanged\n"), "{stdout}");
    #[cfg(target_os = "linux")]
    assert!(stdout.contains("parent not a directory\n"), "{stdout}");
    assert!(!path.exists(), "listener close must unlink the original deep path");
    assert!(std::fs::symlink_metadata(link).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(target).unwrap(), "keep");
    std::fs::remove_dir_all(dir).unwrap();
}
