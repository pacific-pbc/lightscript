//! Native whole-file locks: same-process independence, aliases and crash release.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
fn fresh() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "lsc-file-lock-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    path
}
fn build(dir: &Path, name: &str, source: &str) -> PathBuf {
    let src = dir.join(format!("{name}.lsc"));
    let exe = dir.join(name);
    std::fs::write(&src, source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    exe
}
fn probe(exe: &Path, path: &Path) -> String {
    let out = Command::new(exe).arg(path).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}
const PROBE: &str = r#"fn main[args, fs.write]():
  a = args.list()
  if a.length() == 0: return
  lock <= fs.tryLock(a[0])
  if lock is IoError: print("error: " + lock.message)
  elif lock is null: print("busy")
  else:
    print("taken")
    now lock.close()
"#;
#[test]
fn process_exit_releases_lock_and_unrelated_close_does_not() {
    let dir = fresh();
    let path = dir.join("journal.lock");
    let probe_exe = build(&dir, "probe", PROBE);
    let owner = build(
        &dir,
        "owner",
        r#"fn main[args, fs.read, fs.write, clock]():
  a = args.list()
  if a.length() == 0: return
  path = a[0]
  lock <= fs.tryLock(path)
  if lock is IoError: return print(lock.message)
  if lock is null: return print("unexpected busy")
  alias = lock
  other <= fs.tryLock(path)
  if other is FileLock:
    now other.close()
    return print("same process wrongly acquired")
  if other is IoError: return print(other.message)
  read <= fs.readTextStrict(path)
  print("held")
  <= clock.sleepMs(60000)
  now alias.close()
"#,
    );
    let mut child = Command::new(owner).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "held\n");
    assert_eq!(probe(&probe_exe, &path), "busy\n");
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(probe(&probe_exe, &path), "taken\n");
    assert!(path.is_file(), "closing never unlinks the lock inode");
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn closing_an_alias_once_releases_and_old_alias_cannot_close_new_lock() {
    let dir = fresh();
    let path = dir.join("journal.lock");
    let exe = build(
        &dir,
        "aliases",
        r#"fn main[args, fs.write]():
  a = args.list()
  if a.length() == 0: return
  path = a[0]
  first <= fs.tryLock(path)
  if first is IoError: return print(first.message)
  if first is null: return print("unexpected busy")
  alias = first
  now alias.close()
  second <= fs.tryLock(path)
  if second is IoError: return print(second.message)
  if second is null: return print("close did not release")
  now first.close()
  third <= fs.tryLock(path)
  if third is FileLock:
    now third.close()
    return print("stale alias closed new descriptor")
  if third is IoError: return print(third.message)
  now second.close()
  print("okay")
"#,
    );
    assert_eq!(probe(&exe, &path), "okay\n");
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn refuses_node_and_link_or_nonregular_paths() {
    let dir = fresh();
    let exe = build(&dir, "probe", PROBE);
    let src = dir.join("probe.lsc");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--target", "node", "--main"])
        .arg(src)
        .arg("-o")
        .arg(dir.join("probe.mjs"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("native"));
    for (name, source) in [
        ("type-test", "fn isLock(v: FileLock | null) -> bool: v is FileLock\nfn main(): pass\n"),
        ("nested-type", "pub fn accepts(v: List<FileLock>) -> int: v.length()\n"),
    ] {
        let source_path = dir.join(format!("{name}.lsc"));
        std::fs::write(&source_path, source).unwrap();
        let out = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", "--target", "node"])
            .arg(source_path)
            .arg("-o")
            .arg(dir.join(format!("{name}.mjs")))
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("native"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let file = dir.join("file");
    std::fs::write(&file, "unchanged").unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(probe(&exe, &link).starts_with("error:"));
    assert!(probe(&exe, &dir).starts_with("error:"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "unchanged");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(target_os = "linux")]
fn flock_close_and_failed_attempt_preserve_posix_locks() {
    let dir = fresh();
    let path = dir.join("journal.lock");
    let posix_probe = build(
        &dir,
        "posix-probe",
        r#"fn main[args, fs.read, fs.write]():
  a = args.list()
  if a.length() == 0: return
  f <= fs.open(a[0], write: true, create: true)
  if f is IoError: return print(f.message)
  got <= f.lock(0, 1, shared: false)
  if got is IoError: print(got.message)
  else: print(if got: "taken" else: "busy")
  now f.close()
"#,
    );
    let owner = build(
        &dir,
        "posix-owner",
        r#"fn main[args, fs.read, fs.write, clock]():
  a = args.list()
  if a.length() == 0: return
  path = a[0]
  f <= fs.open(path, write: true, create: true)
  if f is IoError: return print(f.message)
  got <= f.lock(0, 1, shared: false)
  if got is IoError: return print(got.message)
  if not got: return print("unexpected posix busy")
  first <= fs.tryLock(path)
  if first is IoError: return print(first.message)
  if first is null: return print("unexpected busy")
  failed <= fs.tryLock(path)
  if failed is FileLock: return print("unexpected second lock")
  if failed is IoError: return print(failed.message)
  now first.close()
  second <= fs.tryLock(path)
  if second is IoError: return print(second.message)
  if second is null: return print("flock stayed locked")
  now second.close()
  print("held")
  <= clock.sleepMs(60000)
  free <= f.unlock(0, 1)
  now f.close()
"#,
    );
    let mut child = Command::new(owner).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "held\n");
    assert_eq!(probe(&posix_probe, &path), "busy\n");
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(probe(&posix_probe, &path), "taken\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The pids whose parent is `parent`, from /proc/<pid>/stat's fourth field.
#[cfg(target_os = "linux")]
fn children_of(parent: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap() {
        let name = entry.unwrap().file_name();
        let Some(pid) = name.to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let Some(after) = stat.rfind(')').map(|at| &stat[at + 1..]) else { continue };
        if after.split_whitespace().nth(1).and_then(|p| p.parse::<u32>().ok()) == Some(parent) {
            found.push(pid);
        }
    }
    found
}

/// A child from `proc.start` never holds the lock: the descriptor is
/// close-on-exec, so once the owner dies a successor takes the lock while
/// the exec'd child still runs.
#[test]
#[cfg(target_os = "linux")]
fn exec_child_does_not_keep_the_lock() {
    let dir = fresh();
    let path = dir.join("journal.lock");
    let probe_exe = build(&dir, "probe", PROBE);
    let owner = build(
        &dir,
        "spawner",
        r#"fn main[args, fs.write, proc, clock]():
  a = args.list()
  if a.length() == 0: return
  lock <= fs.tryLock(a[0])
  if lock is IoError: return print(lock.message)
  if lock is null: return print("unexpected busy")
  child <= proc.start("/bin/sleep", args: ["60"])
  if child is IoError: return print(child.message)
  print("held")
  <= clock.sleepMs(60000)
  now lock.close()
"#,
    );
    let mut parent = Command::new(owner).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "held\n");
    let children = children_of(parent.id());
    assert_eq!(children.len(), 1, "one child: {children:?}");
    let child = children[0];
    assert_eq!(probe(&probe_exe, &path), "busy\n");
    parent.kill().unwrap();
    parent.wait().unwrap();
    let alive = std::fs::read_to_string(format!("/proc/{child}/cmdline")).unwrap_or_default();
    let taken = probe(&probe_exe, &path);
    let _ = Command::new("kill").arg("-9").arg(child.to_string()).status();
    assert_eq!(alive, "/bin/sleep\u{0}60\u{0}", "the child still runs");
    assert_eq!(taken, "taken\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The lock's own descriptor is close-on-exec from its open, so no exec in
/// another task can inherit it between proc.start's close-on-exec pass and
/// its spawn; and the open keeps the file's bytes (docs/file-lock.md).
#[test]
#[cfg(target_os = "linux")]
fn lock_descriptor_is_close_on_exec_and_open_keeps_the_bytes() {
    let dir = fresh();
    let path = dir.join("journal.lock");
    let bytes = b"keep 13 bytes";
    std::fs::write(&path, bytes).unwrap();
    let owner = build(
        &dir,
        "holder",
        r#"fn main[args, fs.write, clock]():
  a = args.list()
  if a.length() == 0: return
  lock <= fs.tryLock(a[0])
  if lock is IoError: return print(lock.message)
  if lock is null: return print("unexpected busy")
  print("held")
  <= clock.sleepMs(60000)
  now lock.close()
"#,
    );
    let mut child = Command::new(owner).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "held\n");
    let target = std::fs::canonicalize(&path).unwrap();
    let mut flags = Vec::new();
    for entry in std::fs::read_dir(format!("/proc/{}/fd", child.id())).unwrap() {
        let entry = entry.unwrap();
        if std::fs::read_link(entry.path()).ok().as_deref() != Some(target.as_path()) {
            continue;
        }
        let fd = entry.file_name().into_string().unwrap();
        let info = std::fs::read_to_string(format!("/proc/{}/fdinfo/{fd}", child.id())).unwrap();
        let field = info.lines().find_map(|l| l.strip_prefix("flags:")).unwrap().trim();
        flags.push(u32::from_str_radix(field, 8).unwrap());
    }
    let held = std::fs::read(&path).unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(flags.len(), 1, "one descriptor links to the lock: {flags:?}");
    assert_ne!(flags[0] & 0o2000000, 0, "O_CLOEXEC missing from flags {:o}", flags[0]);
    assert_eq!(held, bytes, "the open truncated the lock file");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A new lock file is 0600, and a FIFO or a device is refused at once,
/// without waiting for a writer.
#[test]
fn new_file_is_private_and_fifo_or_device_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh();
    let exe = build(&dir, "probe", PROBE);
    let path = dir.join("new.lock");
    assert_eq!(probe(&exe, &path), "taken\n");
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    assert_eq!(probe(&exe, &fifo), "error: not a regular file\n");
    assert_eq!(probe(&exe, Path::new("/dev/null")), "error: not a regular file\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Without a narrowing, a path the check cannot resolve names its cause in
/// the error's kind, as fs.open and fs.writeText do (S1-01); under one, the
/// check's refusal and a refused folder of the walk are `sandbox`, so a
/// narrowed program learns nothing outside, while a path missing inside each
/// narrowing fails as with none and the lock file's own open names its cause.
#[test]
fn unnarrowed_errors_name_their_cause() {
    let dir = fresh();
    let exe = build(&dir, "kind", KIND_PROBE);
    std::fs::write(dir.join("file"), "x").unwrap();
    assert_eq!(probe(&exe, &dir.join("missing/journal.lock")), "error: notFound\n");
    assert_eq!(probe(&exe, &dir.join("file/journal.lock")), "error: notFound\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A lock whose open fails with an errno no kind names says which call
/// failed, on which path, and the errno by its shared text, not a bare
/// "I/O failed": here EMFILE, with the process's open-file limit lowered under the
/// descriptors it already holds, the cause suspected for our CI's mirror
/// lock on a build host on Nov 23 2026. Its kind stays other.
#[test]
fn a_lock_call_that_fails_names_the_call_the_path_and_the_errno() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh();
    let exe = build(&dir, "probe", PROBE);
    let kind = build(&dir, "kind", KIND_PROBE);
    let path = dir.join("journal.lock");
    let want = format!(
        "error: I/O failed: open {}: too many open files (EMFILE)\n",
        std::fs::canonicalize(&dir).unwrap().join("journal.lock").display()
    );
    // The lowest limit at which the runtime starts and the lock's open is
    // refused: the program's own descriptors take the first few.
    let run = |exe: &Path, limit: u32| {
        let out = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("ulimit -n {limit} && exec \"$0\" \"$1\""))
            .arg(exe)
            .arg(&path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let mut seen = Vec::new();
    let mut found = None;
    for limit in 3..64 {
        let got = run(&exe, limit);
        if got == want {
            found = Some(limit);
            break;
        }
        assert_ne!(got, "error: I/O failed\n", "a bare I/O failed at limit {limit}");
        seen.push((limit, got));
    }
    let limit = found.unwrap_or_else(|| panic!("no limit gave {want:?}: {seen:?}"));
    assert_eq!(run(&kind, limit), "error: other\n");
    assert!(!path.exists() || std::fs::metadata(&path).unwrap().len() == 0);
    assert_eq!(probe(&exe, &path), "taken\n", "with the usual limit the lock is taken");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A lock call that fails with an errno that has no shared text says it
/// by number: here ENAMETOOLONG (36 on Linux), from a lock file name of
/// 256 bytes, one more than a name may have (a review's follow-up: nothing
/// reached `failCall`'s "errno <n>" fallback).
#[test]
fn a_lock_call_whose_errno_has_no_text_names_it_by_number() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh();
    let exe = build(&dir, "probe", PROBE);
    let kind = build(&dir, "kind", KIND_PROBE);
    let name = format!("{}.lock", "n".repeat(251));
    let path = dir.join(&name);
    let want = format!(
        "error: I/O failed: open {}: errno 36\n",
        std::fs::canonicalize(&dir).unwrap().join(&name).display()
    );
    assert_eq!(probe(&exe, &path), want);
    assert_eq!(probe(&kind, &path), "error: other\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// PROBE, printing the error's kind instead of its message.
const KIND_PROBE: &str = concat!(
    r#"fn main[args, fs.write]():
  a = args.list()
  if a.length() == 0: return
  lock <= fs.tryLock(a[0])
  if lock is IoError: print("error: " + kindOf(lock))
  elif lock is null: print("busy")
  else:
    print("taken")
    now lock.close()
"#,
    kind_of!()
);

#[test]
fn final_drop_releases_and_narrowing_refuses_outside_paths() {
    let dir = fresh();
    let jail = dir.join("jail");
    std::fs::create_dir(&jail).unwrap();
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, jail.join("escape")).unwrap();
    let exe = build(
        &dir,
        "narrow",
        r#"fn dropLock[fs.write](path: str):
  lock <= fs.tryLock(path)
  if lock is IoError: print("error: " + lock.message)
  elif lock is null: print("unexpected busy")

fn tryPath[fs.write](path: str):
  lock <= fs.tryLock(path)
  if lock is IoError: print("refused")
  elif lock is null: print("busy")
  else:
    print("taken")
    now lock.close()

fn main[args, fs.write]():
  a = args.list()
  if a.length() == 0: return
  root = a[0]
  jail = root + "/jail"
  <= dropLock(jail + "/lock")
  <= tryPath[fs.write.under(jail)](jail + "/lock")
  <= tryPath[fs.write.under(jail)](root + "/outside/lock")
  <= tryPath[fs.write.under(jail)](jail + "/escape/lock")
"#,
    );
    assert_eq!(probe(&exe, &dir), "taken\nrefused\nrefused\n");
    assert!(!outside.join("lock").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// `fs.lock` and `fs.tryLock` on its first argument, then `fs.list` of its
/// second, each saying what it got.
const SEARCH_PROBE: &str = r#"fn main[args, fs]():
  a = args.list()
  if a.length() < 2: return
  locked <= fs.lock(a[0], timeout_ms: 1000)
  if locked is IoError: print("lock: " + locked.message)
  else:
    print("lock: taken")
    now locked.close()
  tried <= fs.tryLock(a[0])
  if tried is IoError: print("tryLock: " + tried.message)
  elif tried is null: print("tryLock: busy")
  else:
    print("tryLock: taken")
    now tried.close()
  names <= fs.list(a[1])
  if names is IoError: print("list: " + names.message)
  else: print("list: listed")
"#;

/// A folder above the lock file that may be searched but not listed (mode
/// 0111) is walked, as open(2) walks it: the walk opens each folder for
/// search only, `O_PATH` on Linux and `O_SEARCH` on macOS. Before,
/// macOS's walk opened each folder to read, and such a folder refused the
/// lock with `permission denied`. A user who may list any folder (root)
/// passes either way, and the probe's listing says which this run is.
#[test]
fn a_folder_that_may_be_searched_and_not_listed_is_walked() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh();
    let exe = build(&dir, "probe", SEARCH_PROBE);
    let shut = dir.join("search-only");
    let inner = shut.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o111)).unwrap();
    let listed = std::fs::read_dir(&shut).is_ok();
    let out = Command::new(&exe).arg(inner.join("held.lock")).arg(&shut).output().unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let list = if listed { "list: listed" } else { "list: permission denied" };
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("lock: taken\ntryLock: taken\n{list}\n"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// `fs.lock` and `fs.tryLock` on its first argument, first through the
/// program's own `fs`, then narrowed to its second argument, each printing
/// the error's kind.
const WALK_KIND_PROBE: &str = concat!(
    r#"fn tryBoth[fs](path: str, label: str):
  locked <= fs.lock(path, timeout_ms: 1000)
  if locked is IoError: print(label + " lock: " + kindOf(locked))
  else:
    print(label + " lock: taken")
    now locked.close()
  tried <= fs.tryLock(path)
  if tried is IoError: print(label + " tryLock: " + kindOf(tried))
  elif tried is null: print(label + " tryLock: busy")
  else:
    print(label + " tryLock: taken")
    now tried.close()

fn main[args, fs]():
  a = args.list()
  if a.length() < 2: return
  <= tryBoth(a[0], "plain")
  <= tryBoth[fs.under(a[1])](a[0], "narrowed")
"#,
    kind_of!()
);

/// A lock file whose own folder may be listed but not searched (mode 0600)
/// is refused with `permission denied`, and the member says where. macOS's
/// `O_SEARCH` walk is refused at that folder, so under a narrowing the
/// refusal is the walk's, `sandbox`, where the read-only walk used before the search-only walk
/// reached the lock file's own open, `permission`; with no narrowing it is
/// `permission` either way. Linux's `O_PATH` walk opens the folder with no
/// right on it, so the lock file's own open is refused, `permission`,
/// narrowed or not (docs/upgrading/next/fs-lock-walks-search-only-folders-on-macos.md). A user who may search
/// any folder (root) takes the lock.
#[test]
fn a_folder_that_may_be_listed_and_not_searched_refuses_with_its_kind() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh();
    let exe = build(&dir, "walkkind", WALK_KIND_PROBE);
    let jail = dir.join("jail");
    let shut = jail.join("list-only");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o600)).unwrap();
    let lock = shut.join("held.lock");
    let searched = match std::fs::symlink_metadata(&lock) {
        Err(e) => e.kind() != std::io::ErrorKind::PermissionDenied,
        Ok(_) => true,
    };
    let out = Command::new(&exe).arg(&lock).arg(&jail).output().unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let refused = if cfg!(target_os = "macos") { "sandbox" } else { "permission" };
    let (plain, narrowed) = if searched { ("taken", "taken") } else { ("permission", refused) };
    let want = format!(
        "plain lock: {plain}\nplain tryLock: {plain}\nnarrowed lock: {narrowed}\nnarrowed tryLock: {narrowed}\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), want);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A macOS sandbox profile that lets the program stat every folder but list or
/// read only `/`, the system's folders, its own executable and `own`, which it
/// may also write: the shape our macOS CI host's run.sb had in the past, which
/// allowed `file-read-metadata` and not `file-read-data` on the folders above a
/// run's own but `/`; a later change lets a run list the four above its HOME and
/// TMPDIR until that host runs an lsc with the search-only walk. dyld reads `/`
/// to start any program (on macOS 27 it stops with SIGABRT without it), and
/// run.sb allows it too.
#[cfg(target_os = "macos")]
fn metadata_only_above(own: &Path, exe: &Path) -> String {
    format!(
        r#"(version 1)
(deny default)
(allow process-exec* process-fork)
(allow sysctl-read)
(allow file-read-metadata)
(allow file-read* (literal "/") (subpath "/usr") (subpath "/System") (subpath "/dev") (literal "{exe}"))
(allow file-read* file-write* (subpath "{own}"))
"#,
        exe = exe.display(),
        own = own.display()
    )
}

/// macOS: under a sandbox that lets a program stat the folders above its own
/// and not list them but `/`, as our macOS CI host's run.sb did before it let a run list the folders above
/// its HOME, `fs.lock` and `fs.tryLock` take a lock in the program's own folder.
/// The walk opens each folder from `/` with `O_SEARCH`, which the sandbox
/// allows with `file-read-metadata`; opened to read, as before, the walk passed
/// `/`, which the profile lets it read, and the first folder below it refused
/// it (`file-read-data`), and every lock there was `permission denied`. The
/// probe's listing of the folder above its own shows that the profile refuses
/// `file-read-data` there. sandbox-exec cannot apply a profile inside another
/// sandbox, such as a macOS CI run: there the test says so and passes.
#[cfg(target_os = "macos")]
#[test]
fn a_sandbox_that_lists_no_folder_above_still_takes_the_lock() {
    let dir = fresh().canonicalize().unwrap();
    let exe = build(&dir, "probe", SEARCH_PROBE);
    let own = dir.join("own");
    std::fs::create_dir(&own).unwrap();
    let trial = Command::new("/usr/bin/sandbox-exec")
        .args(["-p", "(version 1) (allow default)", "/usr/bin/true"])
        .output()
        .unwrap();
    if !trial.status.success() {
        eprintln!(
            "skipped: sandbox-exec cannot apply a profile here: {}",
            String::from_utf8_lossy(&trial.stderr).trim()
        );
        std::fs::remove_dir_all(dir).unwrap();
        return;
    }
    let profile = dir.join("profile.sb");
    std::fs::write(&profile, metadata_only_above(&own, &exe)).unwrap();
    let out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile)
        .arg(&exe)
        .arg(own.join("held.lock"))
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "lock: taken\ntryLock: taken\nlist: permission denied\n"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Tasks of one process that race `fs.lock` on a new lock file exclude each
/// other, and none gets `not found`: each of 20 rounds starts 4 tasks on a
/// lock file none has made yet, each holding the lock 2 ms. macOS's openat
/// with O_CREAT gave one of two racing creates ENOENT, so a task's first
/// try said `not found` where it should have waited (an app's report,
/// Nov 12 2026). runtime/darwin.lsc's `lsc_sys_openat` tries such a create
/// again (docs/file-handle.md, "Creates that race").
#[test]
fn tasks_racing_for_a_new_lock_file_exclude_each_other() {
    let dir = fresh();
    let exe = build(&dir, "race", RACE_PROBE);
    assert_eq!(probe(&exe, &dir), "okay\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The first argument is a folder to make the lock files in.
const RACE_PROBE: &str = r#"struct Held:
  start: int
  end: int

fn hold[fs, clock](path: str) -> Held | IoError:
  got <= fs.lock(path, timeout_ms: 20000)
  lock = got!
  start = clock.monoNs()
  await clock.sleepMs(2)
  end = clock.monoNs()
  now lock.close()
  Held(start: start, end: end)

fn main[args, fs, clock, task]():
  a = args.list()
  if a.length() == 0: return
  let round = 0
  while round < 20:
    path = a[0] + f'/race-${round}.lock'
    t1 = task hold(path)
    t2 = task hold(path)
    t3 = task hold(path)
    t4 = task hold(path)
    r1 <= t1
    r2 <= t2
    r3 <= t3
    r4 <= t4
    got = [r1, r2, r3, r4]
    for g in got:
      if g is IoError: return print(f'round ${round}: ${g.message}')
    // Two holds overlap when each starts before the other ends; equal
    // starts overlap too. Each pair of distinct tasks, by place.
    let i = 0
    for x in got:
      let j = 0
      for y in got:
        if i != j and x is Held and y is Held and x.start < y.end and y.start < x.end:
          return print(f'round ${round}: two tasks held the lock at once')
        now j = j + 1
      now i = i + 1
    now round = round + 1
  print("okay")
"#;

/// A held lock's own text (lsc/store's holder name): `writeText` puts the
/// text alone in the lock file in place, a shorter text after a longer one
/// leaving nothing of the longer; `readText` reads it back on the held
/// descriptor; the inode never changes, so a second open still meets the
/// lock; bytes that are not UTF-8 read as an error; and after `close` both
/// fail with "the file lock is closed".
#[test]
fn a_held_lock_reads_and_writes_its_own_text_in_place() {
    let dir = fresh();
    let path = dir.join("store.lock");
    let probe_exe = build(&dir, "probe", PROBE);
    let holder = build(
        &dir,
        "holder",
        r#"fn main[args, fs.read, fs.write, clock]() -> null | IoError:
  a = args.list()
  if a.length() < 2: return null
  lock <= fs.tryLock(a[0])
  if lock is IoError: return lock
  if lock is null:
    print("busy")
    return null
  if a[1] == "bad":
    got <= lock.readText()
    if got is IoError: print("error: " + got.message)
    else: print("read: " + got)
    now lock.close()
    return null
  first <= lock.readText()
  print("first: [" + (first!) + "]")
  await lock.writeText("pid 4242 on host-a, a long holder name")!
  await lock.writeText("pid 7")!
  again <= lock.readText()
  print("again: [" + (again!) + "]")
  print("ready")
  // Held until the test makes `<lock>.go`.
  let going = false
  while not going:
    <= clock.sleepMs(10)
    seen <= fs.exists(a[0] + ".go")
    now going = seen!
  now lock.close()
  after <= lock.readText()
  if after is ClosedError: print("closed read: " + after.message)
  wrote <= lock.writeText("x")
  if wrote is ClosedError: print("closed write: " + wrote.message)
  null
"#,
    );
    std::fs::write(&path, b"").unwrap();
    let inode = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&path).unwrap());
    let mut child = Command::new(&holder).arg(&path).arg("hold").stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if out.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let done = line.trim() == "ready";
        lines.push(line.trim().to_string());
        if done {
            break;
        }
    }
    assert_eq!(lines, ["first: []", "again: [pid 7]", "ready"]);
    // The file holds the short text alone, on the same inode, and the lock
    // still holds: another open finds it busy.
    assert_eq!(std::fs::read(&path).unwrap(), b"pid 7");
    assert_eq!(std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&path).unwrap()), inode);
    assert_eq!(probe(&probe_exe, &path), "busy\n");
    std::fs::write(dir.join("store.lock.go"), b"").unwrap();
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut out, &mut rest).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(rest, "closed read: the file lock is closed\nclosed write: the file lock is closed\n");
    assert_eq!(probe(&probe_exe, &path), "taken\n");
    // Bytes that are not UTF-8 read as an error, as `fs.readTextStrict`'s do.
    std::fs::write(&path, [0x68, 0x69, 0xff]).unwrap();
    let out = Command::new(&holder).arg(&path).arg("bad").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.starts_with("error: "), "{said}");
    assert!(said.contains("UTF-8"), "{said}");
}

/// A close while a `writeText` runs on another task: the close returns at
/// once, the running write ends (null, or "the file lock is closed"), the
/// next fails, and once it has ended the descriptor, and the lock, are
/// released, while the process still runs, so another process takes it.
#[test]
fn a_close_during_a_running_write_releases_the_lock_when_it_ends() {
    let dir = fresh();
    let path = dir.join("busy.lock");
    let probe_exe = build(&dir, "probe", PROBE);
    let closer = build(
        &dir,
        "closer",
        r#"fn writer(lock: FileLock, text: str) -> str:
  let n = 0
  while n < 100000:
    r <= lock.writeText(text)
    if r is ClosedError: return "closed"
    if r is IoError: return "other: " + r.message
    now n = n.add(1, saturate)
  "never closed"

fn main[args, fs.read, fs.write, clock, task]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  lock <= fs.tryLock(a[0])
  if lock is IoError: return lock
  if lock is null:
    print("busy")
    return null
  let big = "holder "
  for i in 0.until(20):
    now big = big + big
  h = task writer(lock, big)
  <= clock.sleepMs(30)
  now lock.close()
  said <= h
  print(said)
  print("ended")
  let going = false
  while not going:
    <= clock.sleepMs(10)
    seen <= fs.exists(a[0] + ".go")
    now going = seen!
  null
"#,
    );
    let mut child = Command::new(&closer).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if out.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let done = line.trim() == "ended";
        lines.push(line.trim().to_string());
        if done {
            break;
        }
    }
    assert_eq!(lines, ["closed", "ended"]);
    // The process still runs, and the lock is free.
    assert_eq!(probe(&probe_exe, &path), "taken\n");
    std::fs::write(dir.join("busy.lock.go"), b"").unwrap();
    assert!(child.wait().unwrap().success());
}

/// Two tasks' `writeText` on one lock never mix: one write runs at a time, so after both end the file holds
/// one text whole, never the short text over the long one's tail. Each of
/// 300 rounds starts a long and a short write at once, waits for both, and
/// reads the file back.
#[test]
fn two_tasks_writing_one_lock_s_text_never_mix() {
    let dir = fresh();
    let path = dir.join("mixed.lock");
    let exe = build(
        &dir,
        "mixer",
        r#"fn put(lock: FileLock, text: str) -> str:
  r <= lock.writeText(text)
  if r is IoError: return r.message
  "ok"

fn main[args, fs.write, task]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  lock <= fs.tryLock(a[0])
  if lock is IoError: return lock
  if lock is null:
    print("busy")
    return null
  let long = "long holder "
  for i in 0.until(14):
    now long = long + long
  short = "short"
  let mixed = 0
  for round in 0.until(300):
    one = task put(lock, long)
    two = task put(lock, short)
    first <= one
    second <= two
    if first != "ok" or second != "ok":
      print("write failed: " + first + " " + second)
      return null
    text <= lock.readText()
    if text! != long and text! != short: now mixed = mixed.add(1, saturate)
  print("mixed " + mixed.text())
  now lock.close()
  null
"#,
    );
    assert_eq!(probe(&exe, &path), "mixed 0\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A `writeText` waiting its turn behind another gives up when its task is
/// asked to stop, and writes nothing. In each of 5
/// rounds a 128 MiB write starts, a second task's short write starts 1 ms
/// later, and that task is cancelled 2 ms after that, long before the big
/// write can end. Whatever the order the two took the writer flag in, the
/// file must then hold the long text: the short one only lands after the
/// long one if the cancelled waiter still wrote. The file's size, read
/// with `fs.info`, says which.
#[test]
fn a_cancelled_write_text_waiting_its_turn_writes_nothing() {
    let dir = fresh();
    let path = dir.join("cancel.lock");
    let exe = build(
        &dir,
        "canceller",
        r#"fn put(lock: FileLock, text: str) -> str:
  r <= lock.writeText(text)
  if r is IoError: return r.message
  "wrote"

fn main[args, fs, clock, task]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  lock <= fs.tryLock(a[0])
  if lock is IoError: return lock
  if lock is null:
    print("busy")
    return null
  let long = "long holder name"
  for i in 0.until(23):
    now long = long + long
  let short_last = 0
  for round in 0.until(5):
    first = task put(lock, long)
    <= clock.sleepMs(1)
    second = task put(lock, "short")
    <= clock.sleepMs(2)
    _ <= second.cancel()
    done <= first
    if done != "wrote": print("first: " + done)
    info <= fs.info(a[0])
    if info!.size != long.length(): now short_last = short_last.add(1, saturate)
  print("short text last in " + short_last.text() + " rounds")
  now lock.close()
  null
"#,
    );
    assert_eq!(probe(&exe, &path), "short text last in 0 rounds\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// `readText`'s limit, a String's (2147483647 bytes), read at its boundary: a `--test-clock-hook` build takes
/// the limit from LSC_TEST_READTEXT_LIMIT, so a file of a few bytes stands
/// for 2 GiB. A file of exactly the limit reads whole; one byte more is "out
/// of memory budget". The limits are 10, and 4096, the size of the first
/// buffer, where the read grows it by one byte to see the end. A build
/// without the flag ignores the variable.
#[test]
fn read_text_reads_a_file_of_exactly_its_limit_and_refuses_one_byte_more() {
    let dir = fresh();
    let src = dir.join("limit.lsc");
    std::fs::write(
        &src,
        r#"fn main[args, fs.write]():
  a = args.list()
  if a.length() < 2: return
  lock <= fs.tryLock(a[0])
  if lock is FileLock:
    parsed = int.parse(a[1])
    n = if parsed is int: parsed else: 0
    let text = ""
    for i in 0.until(n):
      now text = text + "x"
    _ <= lock.writeText(text)
    got <= lock.readText()
    if got is IoError: print(got.message)
    else: print(got.length().text())
    now lock.close()
"#,
    )
    .unwrap();
    let exe = dir.join("limit");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let path = dir.join("limit.lock");
    let read = |limit: &str, n: usize| {
        let out = Command::new(&exe)
            .arg(&path)
            .arg(n.to_string())
            .env("LSC_TEST_READTEXT_LIMIT", limit)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(read("10", 10), "10\n");
    assert_eq!(read("10", 11), "out of memory budget\n");
    assert_eq!(read("4096", 4096), "4096\n");
    assert_eq!(read("4096", 4097), "out of memory budget\n");
    // Not a number: the String's limit stands.
    assert_eq!(read("ten", 11), "11\n");
    // A build without the flag ignores the variable: 11 bytes read at "10".
    let plain = dir.join("limit-plain");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&plain)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out =
        Command::new(&plain).arg(&path).arg("11").env("LSC_TEST_READTEXT_LIMIT", "10").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "11\n", "a plain build ignores LSC_TEST_READTEXT_LIMIT");
    std::fs::remove_dir_all(dir).unwrap();
}

/// `readText` and `writeText` are new `FileLock` methods: beside the root
/// module's own function of the name that takes a `FileLock`, a call is an
/// error that names both, never a silent change of which one runs.
#[test]
fn an_own_write_text_beside_the_lock_s_is_an_error_naming_both() {
    let dir = fresh();
    let src = dir.join("own.lsc");
    std::fs::write(
        &src,
        "fn writeText(l: FileLock, s: str) -> int:\n  s.length()\n\nfn main[args, fs.write]() -> null | IoError:\n  lock <= fs.tryLock(\"/tmp/x\")\n  if lock is FileLock:\n    n = lock.writeText(\"a\")\n    print(n.text())\n  null\n",
    )
    .unwrap();
    let out = Command::new(lsc_test_compiler::path()).args(["check", "--dev"]).arg(&src).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "checks: {said}");
    assert!(
        said.contains("`FileLock`'s built-in method `writeText`, not your function `writeText`"),
        "{said}"
    );
    assert!(said.contains("`lsc migrate` does not rewrite it"), "{said}");
}

/// `fs.lockHeld` refuses as `fs.tryLock` does and answers `false` past a
/// missing folder: a directory is an error saying so, a link at the last
/// name is an error, a missing parent folder is `false`, a narrowed
/// `fs.read` refuses a path outside its folder or through a link out of it
/// and answers inside it, and node refuses to build a call of it.
#[test]
fn lock_held_refuses_as_try_lock_does_and_is_false_past_a_missing_folder() {
    let dir = fresh();
    let jail = dir.join("jail");
    std::fs::create_dir(&jail).unwrap();
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("lock"), b"").unwrap();
    std::os::unix::fs::symlink(&outside, jail.join("escape")).unwrap();
    std::fs::write(jail.join("lock"), b"").unwrap();
    let file = dir.join("file");
    std::fs::write(&file, b"").unwrap();
    std::os::unix::fs::symlink(&file, dir.join("link")).unwrap();
    let source = r#"fn say(held: bool | IoError):
  if held is IoError: print("error: " + held.message)
  elif held: print("held")
  else: print("free")

fn ask[fs.read](path: str):
  held <= fs.lockHeld(path)
  say(held)

fn main[args, fs.read]():
  a = args.list()
  if a.length() == 0: return
  root = a[0]
  jail = root + "/jail"
  <= ask(root)
  <= ask(root + "/link")
  <= ask(root + "/no-folder/lock")
  <= ask[fs.read.under(jail)](jail + "/lock")
  <= ask[fs.read.under(jail)](root + "/outside/lock")
  <= ask[fs.read.under(jail)](jail + "/escape/lock")
"#;
    let exe = build(&dir, "refusals", source);
    let said = probe(&exe, &dir);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 6, "{said}");
    assert!(lines[0].starts_with("error: ") && lines[0].contains("is a directory"), "{said}");
    assert!(lines[1].starts_with("error: "), "{said}");
    assert_eq!(lines[2], "free", "{said}");
    assert_eq!(lines[3], "free", "{said}");
    assert!(lines[4].starts_with("error: "), "{said}");
    assert!(lines[5].starts_with("error: "), "{said}");
    let src = dir.join("refusals.lsc");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--target", "node", "--main"])
        .arg(&src)
        .arg("-o")
        .arg(dir.join("refusals.mjs"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("`fs.lockHeld`"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// `fs.lockHeld(path)` (lsc/store's status read) tells whether an open
/// holds `fs.tryLock`'s lock without taking it, with `fs.read` alone: false
/// for a path that names nothing and for a free lock file; true while
/// another process holds it and while this process does; false again once
/// it is released; and a check leaves the lock free to take, so a take
/// after it succeeds.
#[test]
fn lock_held_tells_without_taking_the_lock() {
    let dir = fresh();
    let path = dir.join("held.lock");
    let probe_exe = build(&dir, "probe", PROBE);
    let asker = build(
        &dir,
        "asker",
        r#"fn main[args, fs.read]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  held <= fs.lockHeld(a[0])
  print(if held!: "held" else: "free")
  null
"#,
    );
    let mine = build(
        &dir,
        "mine",
        r#"fn main[args, fs.read, fs.write]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  before <= fs.lockHeld(a[0])
  lock <= fs.tryLock(a[0])
  if lock is FileLock:
    during <= fs.lockHeld(a[0])
    now lock.close()
    after <= fs.lockHeld(a[0])
    print([before!, during!, after!].map(b => if b: "held" else: "free").join(" "))
  null
"#,
    );
    let ask = || {
        let out = Command::new(&asker).arg(&path).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(ask(), "free\n", "no file yet");
    std::fs::write(&path, b"").unwrap();
    assert_eq!(ask(), "free\n");
    let owner = build(
        &dir,
        "owner",
        r#"fn main[args, fs.write, clock]():
  a = args.list()
  if a.length() == 0: return
  lock <= fs.tryLock(a[0])
  if lock is FileLock:
    print("held")
    <= clock.sleepMs(60000)
    now lock.close()
"#,
    );
    let mut child = Command::new(owner).arg(&path).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line, "held\n");
    assert_eq!(ask(), "held\n");
    // The holder still holds the lock: another open's take is busy.
    assert_eq!(probe(&probe_exe, &path), "busy\n");
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(ask(), "free\n");
    assert_eq!(probe(&probe_exe, &path), "taken\n");
    let out = Command::new(&mine).arg(&path).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "free held free\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Multiple in-process `FileLock`s held at once (closing head, middle and
/// tail, dropping without explicit `close`, and replacing an unlinked lock
/// path with a new inode) all report accurately through `fs.lockHeld`.
#[test]
fn lock_held_tracks_multiple_in_process_locks_and_releases() {
    let dir = fresh();
    let exe = build(
        &dir,
        "multi",
        r#"fn holdAndDrop[fs.read, fs.write](path: str) -> str | IoError:
  lock <= fs.tryLock(path)
  if lock is IoError: return lock
  if lock is null: return "busy"
  during <= fs.lockHeld(path)
  if during!: "held" else: "free"

fn main[args, fs.read, fs.write]() -> null | IoError:
  a = args.list()
  if a.length() == 0: return null
  root = a[0]
  p1 = root + "/l1.lock"
  p2 = root + "/l2.lock"
  p3 = root + "/l3.lock"
  p4 = root + "/l4.lock"
  p5 = root + "/l5.lock"
  l1 <= fs.tryLock(p1)
  l2 <= fs.tryLock(p2)
  l3 <= fs.tryLock(p3)
  if l1 is FileLock and l2 is FileLock and l3 is FileLock:
    h1 <= fs.lockHeld(p1)
    h2 <= fs.lockHeld(p2)
    h3 <= fs.lockHeld(p3)
    print("all: " + [h1!, h2!, h3!].map(b => if b: "1" else: "0").join(" "))
    // Close middle (l2), then head (l3), then tail (l1).
    now l2.close()
    m1 <= fs.lockHeld(p1)
    m2 <= fs.lockHeld(p2)
    m3 <= fs.lockHeld(p3)
    print("mid: " + [m1!, m2!, m3!].map(b => if b: "1" else: "0").join(" "))
    now l3.close()
    t1 <= fs.lockHeld(p1)
    t2 <= fs.lockHeld(p2)
    t3 <= fs.lockHeld(p3)
    print("head: " + [t1!, t2!, t3!].map(b => if b: "1" else: "0").join(" "))
    now l1.close()
    e1 <= fs.lockHeld(p1)
    e2 <= fs.lockHeld(p2)
    e3 <= fs.lockHeld(p3)
    print("tail: " + [e1!, e2!, e3!].map(b => if b: "1" else: "0").join(" "))
  // Drop without explicit close releases tracking too.
  dropped <= holdAndDrop(p4)
  after_drop <= fs.lockHeld(p4)
  print("drop: " + (dropped!) + " " + (if after_drop!: "held" else: "free"))
  // Unlinking the lock path and creating a new file at the same path gives a
  // new inode that is not locked even while the old `FileLock` stays open.
  old <= fs.tryLock(p5)
  if old is FileLock:
    before_rm <= fs.lockHeld(p5)
    await fs.remove(p5)!
    await fs.writeText(p5, "new")!
    after_replace <= fs.lockHeld(p5)
    print("replace: " + (if before_rm!: "1" else: "0") + " " + (if after_replace!: "1" else: "0"))
    now old.close()
  null
"#,
    );
    assert_eq!(
        probe(&exe, &dir),
        "all: 1 1 1\nmid: 1 0 1\nhead: 1 0 0\ntail: 0 0 0\ndrop: held free\nreplace: 1 0\n"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Linux: under multi-page `/proc/locks` churn (800 other flocks rapidly
/// unlocked and relocked across 4 threads), `fs.lockHeld` does not return a
/// false negative on a held lock — neither for cross-process holders past the
/// first `/proc/locks` `seq_file` page (the two closest to a page start and
/// the two deepest, which exercises bounded multi-pass `/proc/locks` re-reads)
/// nor for a lock held by the same process.
#[cfg(target_os = "linux")]
#[test]
fn lock_held_survives_multi_page_proc_locks_churn() {
    use std::fs::OpenOptions;
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct ChurnGuard {
        stop: Arc<AtomicBool>,
        handles: Vec<std::thread::JoinHandle<()>>,
    }

    impl Drop for ChurnGuard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            for h in self.handles.drain(..) {
                let _ = h.join();
            }
        }
    }

    let dir = fresh();
    let same = dir.join("same.lock");

    // Build the test binary before starting the busy-spinning churn threads
    // so compilation runs cleanly and does not contend with 800 churning locks.
    let exe = build(
        &dir,
        "churn_check",
        r#"fn main[args, fs.read, fs.write]() -> null | IoError:
  a = args.list()
  if a.length() < 4: return null
  same = a[0]
  cross_n = int.parse(a[1])
  same_n = int.parse(a[2])
  cn = if cross_n is int: cross_n else: 2500
  sn = if same_n is int: same_n else: 2000
  let cross_misses = 0
  let k = 3
  while k < a.length():
    path = a[k]
    let i = 0
    while i < cn:
      held <= fs.lockHeld(path)
      if not (held!): now cross_misses = cross_misses.add(1, saturate)
      now i = i.add(1, saturate)
    now k = k.add(1, saturate)
  lock <= fs.tryLock(same)
  if lock is IoError: return lock
  if lock is null:
    print("busy")
    return null
  let same_misses = 0
  let j = 0
  while j < sn:
    held <= fs.lockHeld(same)
    if not (held!): now same_misses = same_misses.add(1, saturate)
    now j = j.add(1, saturate)
  now lock.close()
  after <= fs.lockHeld(same)
  print("cross misses=" + cross_misses.text())
  print("same misses=" + same_misses.text() + " after=" + (if after!: "held" else: "free"))
  null
"#,
    );

    const THREADS: usize = 4;
    const PER_THREAD: usize = 200;
    let mut slices = Vec::with_capacity(THREADS);
    for t in 0..THREADS {
        let mut group = Vec::with_capacity(PER_THREAD);
        for k in 0..PER_THREAD {
            let f = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join(format!("c-{t}-{k}")))
                .unwrap();
            f.lock().unwrap();
            group.push(f);
        }
        slices.push(group);
    }

    // Start the 4 churn threads first so their 800 locks migrate onto the
    // churn threads' own CPUs before we sample target positions in `/proc/locks`.
    let stop = Arc::new(AtomicBool::new(false));
    let mut churn_guard = ChurnGuard { stop: Arc::clone(&stop), handles: Vec::with_capacity(THREADS) };
    for group in slices {
        let stop = Arc::clone(&stop);
        churn_guard.handles.push(std::thread::spawn(move || {
            let mut idx = 0usize;
            while !stop.load(Ordering::Relaxed) {
                let f = &group[idx];
                f.unlock().unwrap();
                f.lock().unwrap();
                idx = (idx + 1) % group.len();
            }
        }));
    }
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Hold 64 candidate target locks across 8 threads so they land across
    // multiple CPUs and `/proc/locks` pages.
    let mut target_threads = Vec::with_capacity(8);
    for t in 0..8usize {
        let d = dir.clone();
        target_threads.push(std::thread::spawn(move || {
            let mut out = Vec::with_capacity(8);
            for j in 0..8usize {
                let p = d.join(format!("t-{t}-{j}.lock"));
                let f =
                    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&p).unwrap();
                f.lock().unwrap();
                let ino = f.metadata().unwrap().ino();
                out.push((p, f, ino));
            }
            out
        }));
    }
    let mut targets = Vec::new();
    for h in target_threads {
        targets.extend(h.join().unwrap());
    }

    // Read `/proc/locks` in actual kernel seq_file chunks while churn runs,
    // then pick 4 distinct targets past page 0: the 2 closest to a page start
    // and the 2 deepest in `/proc/locks` (highest CPU buckets, strictly after
    // the churn threads' locks).
    let mut proc_file = std::fs::File::open("/proc/locks").unwrap();
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let n = proc_file.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        chunks.push(buf[..n].to_vec());
    }
    assert!(chunks.len() > 1, "expected multi-page /proc/locks, got {} chunk(s)", chunks.len());

    let mut positioned: Vec<(usize, usize, usize)> = Vec::new(); // (global_off, line_in_chunk, target_idx)
    for (ti, (_, _, ino)) in targets.iter().enumerate() {
        let needle = format!(":{ino} ");
        let mut global = 0usize;
        for (ci, chunk) in chunks.iter().enumerate() {
            if ci > 0 {
                let text = String::from_utf8_lossy(chunk);
                if let Some(pos) = text.find(&needle) {
                    let line_start = text[..pos].rfind('\n').map_or(0, |n| n + 1);
                    positioned.push((global + line_start, line_start, ti));
                    break;
                }
            }
            global += chunk.len();
        }
    }
    let mut chosen: Vec<usize> = Vec::new();
    // 2 closest to a page start (smallest line_in_chunk, deepest tie-break).
    positioned.sort_by_key(|&(g, l, _)| (l, usize::MAX - g));
    for &(_, _, ti) in positioned.iter().take(2) {
        chosen.push(ti);
    }
    // 2 deepest in /proc/locks (largest global_off).
    positioned.sort_by_key(|&(g, _, _)| usize::MAX - g);
    for &(_, _, ti) in &positioned {
        if chosen.len() >= 4 {
            break;
        }
        if !chosen.contains(&ti) {
            chosen.push(ti);
        }
    }
    if chosen.is_empty() {
        chosen.push(targets.len() - 1);
    }

    let mut cmd = Command::new(&exe);
    cmd.arg(&same).arg("2500").arg("2000");
    for &ti in &chosen {
        cmd.arg(&targets[ti].0);
    }
    let out = cmd.output().unwrap();

    drop(churn_guard);
    drop(targets);
    std::fs::remove_dir_all(dir).unwrap();

    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "cross misses=0\nsame misses=0 after=free\n");
}
