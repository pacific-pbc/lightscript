//! Stdlib S2: `fs.diskSpace(path)`, statfs(2) of the file
//! system that holds `path` (compiler/lsc2/carried/fs_disk.lsc over the
//! hidden `fs.diskStats`: runtime/io.lsc's `diskStatsCall` with
//! runtime/linux.lsc's and darwin.lsc's `lsc_sys_disk_space`, and node's
//! `$fsDiskStatsOp`).
//!
//! 1. On `/` and on a tmpfs, the sizes are those `df -B1` and `df -i` give
//!    for the same file system: the total exactly, the used and available
//!    bytes within what other programs may write meanwhile.
//! 2. A missing path is a `NotFoundError`; under `fs.under`, a link out of
//!    the narrowing is a `SandboxError`, and a path inside works.
//! 3. node gives the same total and inodes (on macOS, the inodes in use:
//!    APFS's total follows free space); off Linux, a narrowed call is
//!    `unsupported` on node, which has no fstatfs.
//! 4. User code cannot call the hidden `fs.diskStats`.
//! 5. The caller's own locks on the file outlive 6,000 calls, which hold
//!    no descriptor back (two processes).
//! 6. A directory swapped for a link out of the narrowing mid-call, last
//!    or in the middle of the path, natively and on node, never gives the
//!    other file system's sizes or any error but the narrowing's.
//! 7. A mode-0000 file succeeds natively and on plain node; narrowed node
//!    also succeeds on Linux using O_PATH and remains
//!    `unsupported` elsewhere. This test skips root.
//! 8. `macos_builds` cross-builds a `fs.diskSpace` program for arm64-macos
//!    (statfs64 on a parent's or a directory's descriptor), which says
//!    nothing of how it runs: on a Mac this whole file runs as it is
//!    (the change's notes say where it ran).
//! 9. On node on Linux, a last name swapped for a link after the
//!    narrowing's check, with a stats object's `mode` forged or not, is a
//!    `SandboxError`.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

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
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs-disk-space")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory.canonicalize().unwrap()
}

/// Its arguments are the program's folder, then pairs of a mode, `plain`
/// or `under` (under `fs.read.under` of that folder), and a path; each
/// line is the path's five sizes, or the error's kind.
const PROGRAM: &str = concat!(
    r#"
fn shown(r: DiskSpace | IoError) -> str:
  if r is IoError: return "error " + kindOf(r)
  all_inodes = r.inodes
  free_count = r.freeInodes
  inodes = if all_inodes is int: all_inodes.text() else: "null"
  free_inodes = if free_count is int: free_count.text() else: "null"
  f'${r.totalBytes} ${r.freeBytes} ${r.availableBytes} ${inodes} ${free_inodes}'

fn spaceUnder[fs.read](path: str) -> DiskSpace | IoError:
  return fs.diskSpace(path).await

fn main[fs.read, args, log]() -> null | IoError:
  all = args.list()
  dir = all.get(0) ?: return null
  let at = 1
  while at.add(1, saturate) < all.length():
    mode = all.get(at) ?: ""
    path = all.get(at.add(1, saturate)) ?: ""
    now at = at.add(2, saturate)
    let found: DiskSpace | IoError = OtherIoError(message: "unset")
    if mode == "plain":
      now found = fs.diskSpace(path).await
    else:
      now found = spaceUnder[fs.read.under(dir)](path).await
    _ <= log.out(shown(found))
  null
"#,
    kind_of!()
);

struct Sizes {
    total: u64,
    free: u64,
    available: u64,
    inodes: Option<u64>,
    free_inodes: Option<u64>,
}

fn parsed(line: &str) -> Sizes {
    let words: Vec<&str> = line.split(' ').collect();
    assert_eq!(words.len(), 5, "{line}");
    let count = |w: &str| if w == "null" { None } else { Some(w.parse::<u64>().unwrap()) };
    Sizes {
        total: words[0].parse().unwrap(),
        free: words[1].parse().unwrap(),
        available: words[2].parse().unwrap(),
        inodes: count(words[3]),
        free_inodes: count(words[4]),
    }
}

/// `df`'s second line for `path`, its numbers after the file system's name.
fn df(flags: &[&str], path: &str) -> Vec<u64> {
    let out = Command::new("df").args(flags).arg(path).output().unwrap();
    assert!(out.status.success(), "df {flags:?} {path}: {}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().nth(1).unwrap_or_else(|| panic!("df printed {text}"));
    line.split_whitespace().skip(1).take(3).map(|w| w.parse::<u64>().unwrap_or(0)).collect()
}

/// A tmpfs mount, from /proc/mounts: /dev/shm where it is one.
fn tmpfs() -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let mut found = None;
    for line in mounts.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() > 2 && words[2] == "tmpfs" {
            if words[1] == "/dev/shm" {
                return Some(words[1].to_string());
            }
            if found.is_none() && std::fs::metadata(words[1]).is_ok() {
                found = Some(words[1].to_string());
            }
        }
    }
    found
}

/// `got` against `df -B1` and `df -i` of `path` (GNU df, on Linux), run
/// just after. Other programs write meanwhile, so the used and available
/// bytes may move by up to `slack`. Elsewhere (macOS's BSD df, which has
/// neither flag) the oracle is POSIX `df -kP`, in KiB, so the total is
/// held to the KiB, and the inodes only to their order.
fn agrees(path: &str, got: &Sizes) {
    let slack: u64 = 256 << 20;
    assert!(
        got.available <= got.free && got.free <= got.total,
        "{path}: {} {} {}",
        got.total,
        got.free,
        got.available
    );
    if !cfg!(target_os = "linux") {
        let kib = df(&["-kP"], path);
        assert!(
            got.total.abs_diff(kib[0] * 1024) < 1024,
            "{path}: total {}, df -kP gives {kib:?}",
            got.total
        );
        assert!(got.available.abs_diff(kib[2] * 1024) <= slack, "{path}: available, df -kP gives {kib:?}");
        if let (Some(all), Some(free)) = (got.inodes, got.free_inodes) {
            assert!(free <= all, "{path}: free inodes {free} of {all}");
        }
        return;
    }
    let bytes = df(&["-B1"], path);
    let (total, used, available) = (bytes[0], bytes[1], bytes[2]);
    assert_eq!(got.total, total, "{path}: total, df -B1 gives {bytes:?}");
    let got_used = got.total - got.free;
    assert!(got_used.abs_diff(used) <= slack, "{path}: used {got_used}, df -B1 gives {used}");
    assert!(
        got.available.abs_diff(available) <= slack,
        "{path}: available {}, df gives {available}",
        got.available
    );
    let inodes = df(&["-i"], path);
    match (got.inodes, got.free_inodes) {
        (Some(all), Some(free)) => {
            assert_eq!(all, inodes[0], "{path}: inodes, df -i gives {inodes:?}");
            assert!(
                free.abs_diff(inodes[2]) <= 100_000,
                "{path}: free inodes {free}, df -i gives {inodes:?}"
            );
        }
        (None, None) => assert_eq!(inodes[0], 0, "{path}: no inodes, but df -i gives {inodes:?}"),
        other => panic!("{path}: inodes {other:?}"),
    }
}

#[test]
fn sizes_match_df() {
    let root = scratch("df");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let mut paths = vec!["/".to_string()];
    if cfg!(target_os = "linux") {
        paths.push(tmpfs().expect("no tmpfs mount on this Linux host"));
    }
    let mut arguments =
        vec!["run".to_string(), "main.lsc".to_string(), "--".to_string(), root.display().to_string()];
    for path in &paths {
        arguments.push("plain".to_string());
        arguments.push(path.clone());
    }
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let native = succeeded(invoke(&root, &words));
    let lines: Vec<&str> = native.lines().collect();
    assert_eq!(lines.len(), paths.len(), "{native}");
    for (path, line) in paths.iter().zip(&lines) {
        agrees(path, &parsed(line));
    }
    if !node_available() {
        return;
    }
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let node =
        succeeded(Command::new("node").arg(&script).args(&words[3..]).current_dir(&root).output().unwrap());
    let node_lines: Vec<&str> = node.lines().collect();
    assert_eq!(node_lines.len(), paths.len(), "{node}");
    for ((path, line), native_line) in paths.iter().zip(&node_lines).zip(&lines) {
        let (n, m) = (parsed(line), parsed(native_line));
        assert_eq!(n.total, m.total, "{path}: node {line}, native {native_line}");
        if cfg!(target_os = "linux") {
            assert_eq!(n.inodes, m.inodes, "{path}: node {line}, native {native_line}");
        } else {
            // APFS gives f_files as the files in use plus f_ffree, which
            // follows free space, so the total moves between two reads of
            // a live volume (it moved by 6,000 between node's and native's
            // on the service Mac, Nov 14); the inodes in use hold still.
            let used = |s: &Sizes| s.inodes.zip(s.free_inodes).map(|(all, free)| all.saturating_sub(free));
            let (u, v) = (used(&n), used(&m));
            assert_eq!(u.is_some(), v.is_some(), "{path}: node {line}, native {native_line}");
            if let (Some(u), Some(v)) = (u, v) {
                assert!(u.abs_diff(v) <= 100_000, "{path}: inodes in use, node {line}, native {native_line}");
            }
        }
        agrees(path, &n);
    }
}

#[test]
fn errors_and_the_narrowing() {
    let root = scratch("under");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    std::fs::create_dir_all(root.join("inside")).unwrap();
    std::os::unix::fs::symlink("/", root.join("out")).unwrap();
    std::os::unix::fs::symlink("inside", root.join("in")).unwrap();
    let pairs = [
        ("plain", "missing"),
        ("plain", ""),
        ("under", "out"),
        ("under", "out/tmp"),
        ("under", "/"),
        ("under", "missing"),
        ("under", "in"),
        ("plain", "out"),
    ];
    let shown_root = root.display().to_string();
    let mut arguments = vec!["run", "main.lsc", "--", &shown_root];
    for (mode, path) in &pairs {
        arguments.push(mode);
        arguments.push(path);
    }
    let check = |out: &str| {
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(
            &lines[..6],
            &[
                "error notFound",
                "error notFound",
                "error sandbox",
                "error sandbox",
                "error sandbox",
                "error notFound",
            ],
            "{out}"
        );
        // A link inside the narrowing works, as does the link out without one.
        assert!(!lines[6].starts_with("error"), "{out}");
        assert!(!lines[7].starts_with("error"), "{out}");
    };
    let native = succeeded(invoke(&root, &arguments));
    check(&native);
    if !node_available() {
        return;
    }
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let node = succeeded(
        Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output().unwrap(),
    );
    if cfg!(target_os = "linux") {
        check(&node);
        return;
    }
    // node has no fstatfs: off Linux, a narrowed call that passes the
    // checks is `unsupported`, never a statfs by a name that could change
    // (`$fsDiskStatsSync`). The refusals before it are as native's.
    let lines: Vec<&str> = node.lines().collect();
    assert_eq!(&lines[..6], &native.lines().collect::<Vec<_>>()[..6], "{node}");
    assert_eq!(lines[6], "error unsupported", "{node}");
    assert!(!lines[7].starts_with("error"), "{node}");
}

#[test]
fn the_hidden_call_is_the_modules_alone() {
    let root = scratch("hidden");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  stats <= fs.diskStats(\".\")\n  stats!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    assert!(!out.status.success(), "fs.diskStats is the hidden module's alone");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  space <= fs.diskSpace(\".\", \"x\")\n  space!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("`fs.diskSpace` takes 1 argument"), "{stderr}");
}

/// The caller's own locks outlive `fs.diskSpace` on the file they are on:
/// POSIX drops
/// every lock a process holds on a file at the close of any descriptor for
/// it, so `diskStatsCall` never closes one that could: Linux's O_PATH
/// close keeps them, and macOS reads a file's parent directory, opening
/// nothing for the file. Nor is any descriptor held back. The holder locks
/// a byte of `db` through a handle, asks for the disk space of `db` and of
/// its folder 3,000 times each, past macOS's usual limit of 256 open
/// descriptors and Linux's 1,024, and says so; the test counts its open
/// descriptors on Linux (/proc), and a second process then finds the byte
/// still held. Native only: node has no lock call.
#[test]
fn the_callers_locks_outlive_the_call() {
    let root = scratch("locks");
    let holder = r#"fn waitFor[fs.read, clock](path: str):
  let waited = 0
  while waited < 20000:
    got <= fs.info(path)
    if got is FileInfo: return
    <= clock.sleepMs(10)
    now waited = waited.add(10, saturate)

fn main[fs, args, log, clock]():
  d = args.list().get(0) ?: return
  a <= fs.open(d + "/db", write: true, create: true)
  if a is IoError:
    _ <= log.out("open: " + a.message)
    return
  got <= a.lock(100, 1, shared: false)
  if got is IoError:
    _ <= log.out("lock: " + got.message)
    return
  let i = 0
  while i < 3000:
    space <= fs.diskSpace(d + "/db")
    folder <= fs.diskSpace(d)
    if space is IoError:
      _ <= log.out("diskSpace failed: " + space.message)
      return
    if folder is IoError:
      _ <= log.out("diskSpace failed: " + folder.message)
      return
    now i = i.add(1, saturate)
  _ <= log.out("held " + got.text())
  <= waitFor(d + "/go")
  now a.close()
"#;
    let prober = r#"fn main[fs, args, log]():
  d = args.list().get(0) ?: return
  f <= fs.open(d + "/db", write: true)
  if f is IoError:
    _ <= log.out("open: " + f.message)
    return
  got <= f.lock(100, 1, shared: false)
  if got is IoError:
    _ <= log.out("lock: " + got.message)
    return
  if got:
    _ <= f.unlock(100, 1)
  _ <= log.out(got.text())
  now f.close()
"#;
    std::fs::write(root.join("holder.lsc"), holder).unwrap();
    std::fs::write(root.join("prober.lsc"), prober).unwrap();
    let holder_exe = root.join("holder");
    let prober_exe = root.join("prober");
    succeeded(invoke(&root, &["build", "--dev", "holder.lsc", "-o", holder_exe.to_str().unwrap()]));
    succeeded(invoke(&root, &["build", "--dev", "prober.lsc", "-o", prober_exe.to_str().unwrap()]));
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let mut child = Command::new(&holder_exe).arg(&data).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line)
        .unwrap();
    let open_now = std::fs::read_dir(format!("/proc/{}/fd", child.id())).map(|d| d.count()).ok();
    let probed = Command::new(&prober_exe).arg(&data).output().unwrap();
    std::fs::write(data.join("go"), "1").unwrap();
    let status = child.wait().unwrap();
    assert_eq!(line, "held true\n");
    if let Some(open) = open_now {
        assert!(open < 64, "the holder has {open} descriptors open after 6,000 calls");
    }
    assert!(status.success(), "holder: {status:?}");
    assert_eq!(String::from_utf8_lossy(&probed.stdout), "false\n", "the lock was dropped");
    let after = Command::new(&prober_exe).arg(&data).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&after.stdout), "true\n", "the lock outlived its holder");
}

/// Swaps `a` and `b` in one step (renameat2's RENAME_EXCHANGE on Linux,
/// renamex_np's RENAME_SWAP on macOS), so neither name is ever missing.
fn exchange(a: &Path, b: &Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(a.as_os_str().as_bytes()).unwrap();
    let to = CString::new(b.as_os_str().as_bytes()).unwrap();
    #[cfg(target_os = "linux")]
    let done = {
        unsafe extern "C" {
            fn renameat2(
                old_dir: i32,
                old: *const std::ffi::c_char,
                new_dir: i32,
                new: *const std::ffi::c_char,
                flags: u32,
            ) -> i32;
        }
        // SAFETY: two NUL-terminated paths that live across the call;
        // AT_FDCWD (-100) and RENAME_EXCHANGE (2).
        unsafe { renameat2(-100, from.as_ptr(), -100, to.as_ptr(), 2) }
    };
    #[cfg(target_os = "macos")]
    let done = {
        unsafe extern "C" {
            fn renamex_np(old: *const std::ffi::c_char, new: *const std::ffi::c_char, flags: u32) -> i32;
        }
        // SAFETY: two NUL-terminated paths that live across the call;
        // RENAME_SWAP (2).
        unsafe { renamex_np(from.as_ptr(), to.as_ptr(), 2) }
    };
    assert_eq!(done, 0, "exchange {a:?} {b:?}: {}", std::io::Error::last_os_error());
}

/// The narrowing raced: a thread
/// swaps `jail/d` and `jail/link`, a link to a directory on another file
/// system, in one step each time, so `d` is never missing, while the
/// program asks 1,000 times for the disk space of `jail/d` (the swapped
/// component last) and of `jail/d/sub` (the swapped component in the
/// middle) under `fs.read.under(jail)`, natively and on node. Each answer
/// is the jail's file system or a `SandboxError` (on node off Linux,
/// `unsupported`), never the other file system's sizes and never another
/// error: a component swapped for a link after the check is the
/// narrowing's refusal. The other file system is a folder on a tmpfs
/// (/dev/shm) on Linux where one is writable, else a folder under the
/// system's temporary folder; where its total is the jail's own, an
/// escape can't show in the sizes, and the test says so.
#[test]
fn a_directory_swapped_for_a_link_mid_call_never_leaks() {
    let root = scratch("swap");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let exe = root.join("swap");
    succeeded(invoke(&root, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]));
    let script = root.join("program.mjs");
    let node = node_available();
    if node {
        succeeded(invoke(
            &root,
            &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
        ));
    }
    let jail = root.join("jail");
    std::fs::create_dir_all(jail.join("d/sub")).unwrap();
    let base = match tmpfs() {
        Some(mount) if cfg!(target_os = "linux") => PathBuf::from(mount),
        _ => std::env::temp_dir(),
    };
    let elsewhere = base.join(format!("lsc-fs-disk-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    let elsewhere = if std::fs::create_dir_all(elsewhere.join("sub")).is_ok() {
        elsewhere
    } else {
        let fallback = std::env::temp_dir().join(format!("lsc-fs-disk-swap-{}", std::process::id()));
        std::fs::create_dir_all(fallback.join("sub")).unwrap();
        fallback
    };
    std::os::unix::fs::symlink(&elsewhere, jail.join("link")).unwrap();
    let total = |path: &Path| {
        let out = succeeded(
            Command::new(&exe)
                .args([root.to_str().unwrap(), "plain", path.to_str().unwrap()])
                .output()
                .unwrap(),
        );
        parsed(out.trim_end()).total
    };
    let (inside, outside) = (total(&jail.join("d")), total(&elsewhere));
    if inside == outside {
        eprintln!("{elsewhere:?} has the jail's total ({inside}): an escape would not show in the sizes");
    }
    for target in ["d", "d/sub"] {
        let path = jail.join(target).display().to_string();
        let mut arguments = vec![jail.display().to_string()];
        for _ in 0..1000 {
            arguments.push("under".into());
            arguments.push(path.clone());
        }
        let runners: Vec<(&str, Command)> = {
            let mut native = Command::new(&exe);
            native.args(&arguments).current_dir(&root);
            let mut list = vec![("native", native)];
            if node {
                let mut on_node = Command::new("node");
                on_node.arg(&script).args(&arguments).current_dir(&root);
                list.push(("node", on_node));
            }
            list
        };
        for (name, mut command) in runners {
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let swapper = {
                let (stop, jail) = (stop.clone(), jail.clone());
                std::thread::spawn(move || {
                    let mut swaps = 0u64;
                    while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                        exchange(&jail.join("d"), &jail.join("link"));
                        swaps += 1;
                        std::thread::sleep(std::time::Duration::from_micros(50));
                    }
                    if swaps % 2 == 1 {
                        exchange(&jail.join("d"), &jail.join("link"));
                    }
                    swaps
                })
            };
            let out = command.output().unwrap();
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            let swaps = swapper.join().unwrap();
            assert!(jail.join("d/sub").is_dir() && !jail.join("d").is_symlink(), "the swap left d as it was");
            let stdout = succeeded(out);
            let lines: Vec<&str> = stdout.lines().collect();
            assert_eq!(lines.len(), 1000, "{name} {target}: {stdout}");
            let mut refused = 0;
            for line in &lines {
                if *line == "error sandbox"
                    || (name == "node" && !cfg!(target_os = "linux") && *line == "error unsupported")
                {
                    refused += 1;
                    continue;
                }
                assert!(!line.starts_with("error"), "{name} {target}: {line}");
                assert_eq!(parsed(line).total, inside, "{name} {target}: {line}: not the jail's file system");
            }
            eprintln!("{name} {target}: 1000 calls over {swaps} swaps, {refused} refused");
        }
    }
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// The macOS route, fstatfs64 on the parent's descriptor or a directory's
/// own, builds for macOS arm64.
#[test]
fn macos_builds() {
    let root = scratch("macos");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let exe = root.join("main-macos");
    succeeded(invoke(&root, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]));
}

/// A file with mode 0000. Natively its sizes come
/// back, with and without a narrowing: Linux opens it with O_PATH, which
/// needs no read permission, and macOS reads its parent directory and
/// opens nothing for it. node reads it by name; under a narrowing node
/// opens it with O_PATH to read /proc/self/fd, which needs no read
/// permission either, as native's, on Linux, and is `unsupported`
/// elsewhere. Skipped as root, who may read it.
#[test]
fn an_unreadable_file() {
    let out = Command::new("id").arg("-u").output().unwrap();
    if String::from_utf8_lossy(&out.stdout).trim() == "0" {
        eprintln!("skipped: root reads a mode-0000 file");
        return;
    }
    let root = scratch("unreadable");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let locked = root.join("locked");
    std::fs::write(&locked, "x").unwrap();
    std::fs::set_permissions(&locked, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    let shown_root = root.display().to_string();
    let arguments = ["run", "main.lsc", "--", &shown_root, "plain", "locked", "under", "locked"];
    let native = succeeded(invoke(&root, &arguments));
    let lines: Vec<&str> = native.lines().collect();
    assert_eq!(lines.len(), 2, "{native}");
    assert!(!lines[0].starts_with("error"), "{native}");
    assert!(!lines[1].starts_with("error"), "{native}");
    if !node_available() {
        return;
    }
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let node = succeeded(
        Command::new("node").arg(&script).args(&arguments[3..]).current_dir(&root).output().unwrap(),
    );
    let lines: Vec<&str> = node.lines().collect();
    assert!(!lines[0].starts_with("error"), "{node}");
    if cfg!(target_os = "linux") {
        assert!(!lines[1].starts_with("error"), "{node}");
    } else {
        assert_eq!(lines[1], "error unsupported", "{node}");
    }
}

/// Node's narrowed call on Linux opens the last name with O_PATH and
/// O_NOFOLLOW, which opens a link itself rather than failing, so it
/// must refuse a link swapped in at the last name after the narrowing's
/// check. Two poisons on `Object.prototype` make the swap
/// itself, deterministically. Each fires at the first stats object made
/// with the walk inside `jail/sub`: the walk's `stat(".")` there, after
/// the check and before the open. It renames `jail/sub/f` away and puts a
/// link to a directory outside in its place. One poison leaves `mode` as
/// node set it; the other also forges every later `mode` as a regular
/// file's, so a check of a stats object's `mode` would pass the link. Both
/// must be a `SandboxError`: what the descriptor holds is checked by
/// `realpath`, a string from the kernel, not by a stats object. Linux only:
/// elsewhere node's narrowed call is `unsupported` before any open.
#[cfg(target_os = "linux")]
#[test]
fn a_last_name_swapped_for_a_link_is_refused_on_node() {
    if !node_available() {
        return;
    }
    let root = scratch("leaf-swap");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(&script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    for (tag, forged) in [("as-set", "v"), ("forged", "0o100644n")] {
        let case = root.join(tag);
        std::fs::create_dir_all(case.join("jail/sub")).unwrap();
        std::fs::create_dir_all(case.join("outside")).unwrap();
        std::fs::write(case.join("jail/sub/f"), "f").unwrap();
        let real = std::fs::canonicalize(&case).unwrap();
        let (jail, sub, outside) = (real.join("jail"), real.join("jail/sub"), real.join("outside"));
        let poison = format!(
            "{{
  const fs = process.getBuiltinModule(\"node:fs\");
  let swapped = false;
  Object.defineProperty(Object.prototype, \"mode\", {{ __proto__: null, configurable: true, set(v) {{
    const late = swapped;
    if (!swapped && process.cwd() === {sub:?}) {{
      swapped = true;
      fs.renameSync(\"f\", \"f-moved\");
      fs.symlinkSync({outside:?}, \"f\");
    }}
    Object.defineProperty(this, \"mode\", {{ __proto__: null, value: late ? {forged} : v, writable: true, enumerable: true, configurable: true }});
  }} }});
}}"
        );
        let poisoned = root.join(format!("program-{tag}.mjs"));
        std::fs::write(&poisoned, format!("{before}{MARKER}\n{poison}\n{after}")).unwrap();
        let target = sub.join("f").display().to_string();
        let out = Command::new("node")
            .arg(&poisoned)
            .args([jail.to_str().unwrap(), "under", &target])
            .current_dir(&root)
            .output()
            .unwrap();
        let stdout = succeeded(out);
        assert!(sub.join("f-moved").is_file(), "{tag}: the poison never swapped: {stdout}");
        assert_eq!(stdout.trim_end(), "error sandbox", "{tag}");
    }
}
