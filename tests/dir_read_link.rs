//! `d.readLink(name)` on a `DirHandle` (docs/file-handle.md, "Directory
//! handles"): readlinkat(2) of one name in the held directory, the link's
//! text exactly as stored, never resolved. Nothing is looked up from the
//! root again, so a directory renamed after the open is still the one read
//! (`a_link_is_read_in_the_held_directory_after_a_rename`).
//!
//! `fs.openDir(path, search: true)` and `d.openDir(name, search: true)`
//! hold a directory for search only (O_PATH on Linux, O_SEARCH on macOS),
//! so one that may be searched and not read, mode 0o111, is held and
//! walked (`a_search_handle_holds_a_directory_it_cannot_read`).
//!
//! The consumer of both is a program's credential walk, where `fs.readLink(path)` resolved the
//! path from "/" again at each step.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;

#[cfg(target_os = "linux")]
#[path = "support/strace_tool.rs"]
mod strace_tool;

#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

/// A fresh directory under this test binary's temporary directory, never
/// reused: no test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dir_read_link")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The source file `HELPERS` and `source` make, in a fresh directory.
fn source_file(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-src"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, format!("{HELPERS}{source}")).unwrap();
    src
}

/// The native program built from `HELPERS` and `source`.
fn build_native(name: &str, source: &str) -> PathBuf {
    let src = source_file(name, source);
    let binary = src.with_extension("");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", binary.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    binary
}

/// Runs `binary` with `root` as its argument and working directory, and
/// checks it ends cleanly with nothing on standard error; its standard
/// output.
fn output_at(binary: &Path, root: &Path) -> String {
    output_of(at_root(binary, root))
}

/// `binary` with `root` as its argument and working directory.
fn at_root(binary: &Path, root: &Path) -> Command {
    let mut command = Command::new(binary);
    command.arg(root).current_dir(root).env_clear().stdin(Stdio::null());
    command
}

/// Runs `command`, failing after 60 seconds, and checks it ends cleanly
/// with nothing on standard error; its standard output. This thread alone
/// owns the child: on a timeout it kills it through its own handle and
/// reaps it, so a program that never ends (a retry loop that never stops)
/// fails the test instead of hanging it; two threads drain its pipes.
fn output_of(mut command: Command) -> String {
    use std::io::Read;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program took longer than 60 seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status (signal {:?})", out.status.signal());
    text(&out.stdout)
}

const HELPERS: &str = concat!(
    r#"fn rootOf[args]() -> str:
  let root = ""
  for a in args.list():
    now root = a
  root

// What a readLink gave: the text, or the error's member and message.
fn said(r: str | IoError) -> str:
  if r:
    | is IoError: kindOf(r) + " " + r.message
    | else: "ok " + r

// What an open of a directory gave: "held", or the error's member and
// message; a link at the name is "refused" (ENOTDIR on Linux, ENOTDIR or
// ELOOP on macOS).
fn heldOr(r: DirHandle | IoError) -> str:
  if r:
    | is NotDirError: "refused"
    | is IsLinkError: "refused"
    | is IoError: kindOf(r) + " " + r.message
    | else: "held"

fn listed(r: List<str> | IoError) -> str:
  if r:
    | is IoError: kindOf(r) + " " + r.message
    | else: "ok " + r.join(",")
"#,
    kind_of!()
);

/// `top` under `root`: a file `f`, a directory `sub`, `flink`, a link to
/// `f`; `dangling`, a link to `nowhere/x`, which does not exist; `abs`, a
/// link to the absolute `/no/such/path`; and `dlink`, a link to `sub/`.
fn tree(root: &Path) {
    let top = root.join("top");
    std::fs::create_dir_all(top.join("sub")).unwrap();
    std::fs::write(top.join("f"), "f").unwrap();
    std::os::unix::fs::symlink("f", top.join("flink")).unwrap();
    std::os::unix::fs::symlink("nowhere/x", top.join("dangling")).unwrap();
    std::os::unix::fs::symlink("/no/such/path", top.join("abs")).unwrap();
    std::os::unix::fs::symlink("sub/", top.join("dlink")).unwrap();
}

/// A link's text comes back as stored, for a link to a file, a dangling
/// link, an absolute one and one to a directory. A name that is no link is
/// `not a link` (`InvalidError`, as for `fs.readLink`); a missing name is
/// `not found`; a name with "/", ".", ".." and an empty name are `not a
/// single name` (`InvalidError`), as for every other
/// name op of a `DirHandle`; a closed handle is `the directory handle is
/// closed`. A handle opened without `write: true` reads links.
#[test]
fn read_link_gives_the_text_of_one_name() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  for name in ["flink", "dangling", "abs", "dlink", "f", "sub", "missing", "sub/x", "flink/", "..", ".", ""]:
    got <= d.readLink(name)
    print(name + ": " + said(got))
  now d.close()
  after <= d.readLink("flink")
  print("after close: " + said(after))
"#;
    let binary = build_native("reads", source);
    let root = fresh("reads");
    tree(&root);
    let expected = "flink: ok f\n\
dangling: ok nowhere/x\n\
abs: ok /no/such/path\n\
dlink: ok sub/\n\
f: invalid not a link\n\
sub: invalid not a link\n\
missing: notFound not found\n\
sub/x: invalid not a single name\n\
flink/: invalid not a single name\n\
..: invalid not a single name\n\
.: invalid not a single name\n\
: invalid not a single name\n\
after close: closed the directory handle is closed\n";
    assert_eq!(output_at(&binary, &root), expected);
}

/// The proof that nothing is resolved by path: the program opens `top`,
/// then moves it to `away/moved` and puts another directory at `top`,
/// whose `flink` holds another text. The held handle still reads the link
/// in the directory it holds, `f`; `fs.readLink` of the path reads the new
/// one, `other`.
#[test]
fn a_link_is_read_in_the_held_directory_after_a_rename() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  moved <= fs.rename(root + "/top", root + "/away/moved")
  if moved is IoError:
    print("rename: " + moved.message)
    return
  swapped <= fs.rename(root + "/other", root + "/top")
  if swapped is IoError:
    print("swap: " + swapped.message)
    return
  held <= d.readLink("flink")
  print("held: " + said(held))
  by_path <= fs.readLink(root + "/top/flink")
  print("by path: " + said(by_path))
  now d.close()
"#;
    let binary = build_native("moved", source);
    let root = fresh("moved");
    tree(&root);
    std::fs::create_dir(root.join("away")).unwrap();
    std::fs::create_dir(root.join("other")).unwrap();
    std::os::unix::fs::symlink("other", root.join("other").join("flink")).unwrap();
    assert_eq!(output_at(&binary, &root), "held: ok f\nby path: ok other\n");
    assert!(root.join("away/moved/flink").symlink_metadata().unwrap().file_type().is_symlink());
}

/// Linux allows any bytes but NUL in a link's text, and up to 4095
/// of them. A text that is not UTF-8 is `the link's text is not UTF-8`
/// (`InvalidDataError`), never given with U+FFFD, which could read as
/// another path. The longest text comes back whole.
#[cfg(target_os = "linux")]
#[test]
fn a_text_that_is_not_utf8_fails_and_the_longest_reads_whole() {
    use std::os::unix::ffi::OsStrExt;
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  bad <= d.readLink("bad")
  print("bad: " + said(bad))
  long <= d.readLink("long")
  if long:
    | is IoError: print("long: " + said(long))
    | else: print(f'long: ${long.length()} ${long == "a".repeat(4095)}')
  now d.close()
"#;
    let binary = build_native("bytes", source);
    let root = fresh("bytes");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(b"a\xffb"), top.join("bad")).unwrap();
    let long = "a".repeat(4095);
    std::os::unix::fs::symlink(&long, top.join("long")).unwrap();
    assert_eq!(output_at(&binary, &root), "bad: invalidData the link's text is not UTF-8\nlong: 4095 true\n");
}

/// A held directory that may be read and not searched, mode 0o444:
/// readlinkat of a name in it is EACCES, `permission denied`
/// (`PermissionError`), the error a credential walk meets on real trees.
/// `list` is too, since it opens "." in the directory, which needs search.
/// Skipped where the test runs with the power to search any directory
/// (root).
#[test]
fn a_directory_that_cannot_be_searched_refuses_read_link() {
    use std::os::unix::fs::PermissionsExt;
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  names <= d.list()
  if names:
    | is IoError: print("list: " + kindOf(names) + " " + names.message)
    | else: print("list: " + names.join(","))
  got <= d.readLink("flink")
  print("readLink: " + said(got))
  now d.close()
"#;
    let binary = build_native("unsearchable", source);
    let root = fresh("unsearchable");
    tree(&root);
    let top = root.join("top");
    std::fs::set_permissions(&top, std::fs::Permissions::from_mode(0o444)).unwrap();
    let privileged = std::fs::symlink_metadata(top.join("flink")).is_ok();
    let output = if privileged { String::new() } else { output_at(&binary, &root) };
    std::fs::set_permissions(&top, std::fs::Permissions::from_mode(0o755)).unwrap();
    if privileged {
        eprintln!("unsearchable: skipped: this user searches a directory of mode 0o444");
        return;
    }
    assert_eq!(output, "list: permission permission denied\nreadLink: permission permission denied\n");
}

/// Linux: a seccomp filter fails every readlinkat(2) of the program with
/// one errno, and `d.readLink` says it: EINVAL `not a link`, ENOENT `not
/// found`, EACCES and EPERM `permission denied`, and EIO and EINTR named,
/// as `I/O failed: input/output error (EIO)`. EINTR,
/// failed every time, ends: the call is never tried again.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_readlinkat_says_why() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  got <= d.readLink("flink")
  print(said(got))
  now d.close()
"#;
    let binary = build_native("failed", source);
    let root = fresh("failed");
    tree(&root);
    let readlinkat = syscall_numbers::readlinkat();
    for (errno, expected) in [
        (22, "invalid not a link\n"),
        (2, "notFound not found\n"),
        (13, "permission permission denied\n"),
        (1, "permission permission denied\n"),
        (5, "other I/O failed: input/output error (EIO)\n"),
        (4, "other I/O failed: interrupted system call (EINTR)\n"),
    ] {
        let command = seccomp_filter::under_filter(
            at_root(&binary, &root),
            vec![
                (0x20, 0, 0, 0),
                (0x15, 0, 1, readlinkat),
                (0x06, 0, 0, 0x0005_0000 | errno),
                (0x06, 0, 0, 0x7fff_0000),
            ],
        );
        assert_eq!(output_of(command), expected, "readlinkat failing with errno {errno}");
    }
}

/// Linux: a seccomp filter fails every renameat2(2) and unlinkat(2) of the
/// program with EBUSY, which no kind names, and `d.rename` and `d.remove`
/// name it, as an `fs` call does, where
/// they said a bare `I/O failed`.
#[cfg(target_os = "linux")]
#[test]
fn a_held_directory_names_an_errno_no_kind_names() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top", write: true)
  if d is IoError:
    print("openDir: " + d.message)
    return
  r <= d.rename("f", "g")
  if r is IoError: print("rename: " + kindOf(r) + " " + r.message)
  else: print("rename: ok")
  m <= d.remove("f")
  if m is IoError: print("remove: " + kindOf(m) + " " + m.message)
  else: print("remove: ok")
  now d.close()
"#;
    let binary = build_native("busy", source);
    let root = fresh("busy");
    tree(&root);
    let (renameat2, unlinkat) = (syscall_numbers::renameat2(), syscall_numbers::unlinkat());
    let command = seccomp_filter::under_filter(
        at_root(&binary, &root),
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 1, renameat2),
            (0x06, 0, 0, 0x0005_0000 | 16),
            (0x15, 0, 1, unlinkat),
            (0x06, 0, 0, 0x0005_0000 | 16),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    );
    assert_eq!(
        output_of(command),
        "rename: other I/O failed: device or resource busy (EBUSY)\n\
remove: other I/O failed: device or resource busy (EBUSY)\n"
    );
    assert!(root.join("top/f").is_file(), "nothing moved");
}

/// Linux: a seccomp filter makes every pwrite64(2) of the program return 0,
/// a write of nothing, which no system call names: `f.writeAt` stays a
/// bare `I/O failed`, the runtime's own refusal (`noErrno`), never "errno
/// 4097".
#[cfg(target_os = "linux")]
#[test]
fn a_write_of_nothing_stays_a_bare_failure() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  f <= fs.open(root + "/top/f", write: true)
  if f is IoError:
    print("open: " + f.message)
    return
  w <= f.writeAt(0, "x".bytes())
  if w is IoError: print("writeAt: " + kindOf(w) + " " + w.message)
  else: print("writeAt: ok")
  now f.close()
"#;
    let binary = build_native("wrote-nothing", source);
    let root = fresh("wrote-nothing");
    tree(&root);
    let pwrite64 = syscall_numbers::pwrite64();
    let command = seccomp_filter::under_filter(
        at_root(&binary, &root),
        vec![(0x20, 0, 0, 0), (0x15, 0, 1, pwrite64), (0x06, 0, 0, 0x0005_0000), (0x06, 0, 0, 0x7fff_0000)],
    );
    assert_eq!(output_of(command), "writeAt: other I/O failed\n");
}

/// Linux: a seccomp filter makes the program's 13-byte write(2)s return 0,
/// a write of nothing: `fs.writeAtomic`, an `fs` call, stays a bare `I/O
/// failed` (runtime/io.lsc's `noErrno` through `failNumbered` and
/// `namedText`), never "errno 4097".
/// `print`'s writes are of other lengths and pass.
#[cfg(target_os = "linux")]
#[test]
fn an_fs_write_of_nothing_stays_a_bare_failure() {
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  w <= fs.writeAtomic(root + "/top/atomic", "thirteen-byte")
  if w is IoError: print("writeAtomic: " + kindOf(w) + " " + w.message)
  else: print("writeAtomic: ok")
"#;
    let binary = build_native("fs-wrote-nothing", source);
    let root = fresh("fs-wrote-nothing");
    tree(&root);
    let write = syscall_numbers::write();
    let command = seccomp_filter::under_filter(
        at_root(&binary, &root),
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, write),
            (0x20, 0, 0, 0x20),
            (0x15, 0, 1, 13),
            (0x06, 0, 0, 0x0005_0000),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    );
    assert_eq!(output_of(command), "writeAtomic: other I/O failed\n");
}

/// Linux: a seccomp filter fails, with EBUSY, each openat(2) with exactly
/// O_PATH, O_DIRECTORY, O_NOFOLLOW and O_CLOEXEC, which is how the narrowed
/// walk opens each directory below the root (the root's open has no
/// O_NOFOLLOW and passes, and the EBUSY rule does not touch openat2(2)):
/// `fs.open` under `fs.under` names it (runtime/files.lsc's `walkFailure`),
/// as node's narrowed open does. It runs twice: as the host has it, and
/// with openat2(2) refused (ENOSYS), as on a kernel before 5.6. Neither
/// `fs.under`'s pin (`narrowingPath`), `lsc.io.authorized`
/// (`authorizedPath`), nor `lsc.io.resolve_checked` (`resolveCheckedPath`)
/// calls `parentOf` (runtime/io.lsc): they call `resolve`, which uses
/// openat2(2) with `O_PATH | O_CLOEXEC` and falls back to fstatat(2) on
/// ENOSYS. So in both runs the narrowed walk is the only `openat(2)` walk
/// and both runs assert `walkFailure`'s error naming. (A seccomp filter
/// could not tell `walkChecked` apart from `parentOf` by `dirfd` or flags:
/// both open `"/"` from `AT_FDCWD` and walk each component relative to the
/// returned descriptor with those same four flags and mode 0.) Where strace
/// is usable (else it is skipped, and `LSC_REQUIRE_STRACE=1` fails it
/// instead), a pair of runs checks that `"/"` is opened with
/// `O_PATH | O_DIRECTORY` (without `O_NOFOLLOW`) exactly once in each mode,
/// and that the four-flag opens are exactly `walkChecked`'s, one per
/// directory, so any other `openat(2)` the EBUSY rule would match fails
/// this test.
#[cfg(target_os = "linux")]
#[test]
fn a_narrowed_walk_names_an_errno_no_kind_names() {
    let source = r#"fn look[fs.read, log](path: str):
  f <= fs.open(path)
  if f is IoError: print("open: " + kindOf(f) + " " + f.message)
  else:
    print("open: ok")
    now f.close()

fn main[fs, args, log]():
  root = rootOf()
  <= look[fs.under(root + "/top"), log](root + "/top/sub/x")
"#;
    let binary = build_native("walk-busy", source);
    let root = fresh("walk-busy");
    tree(&root);
    std::fs::write(root.join("top/sub/x"), "x").unwrap();
    // O_PATH 0x200000, O_CLOEXEC 0x80000; O_DIRECTORY and O_NOFOLLOW are
    // 0x10000 and 0x20000 on x86_64, 0x4000 and 0x8000 on arm64.
    let openat = syscall_numbers::openat();
    let walk: u32 = if cfg!(target_arch = "aarch64") {
        0x200000 | 0x80000 | 0x4000 | 0x8000
    } else {
        0x200000 | 0x80000 | 0x10000 | 0x20000
    };
    for no_openat2 in [false, true] {
        let mut rules = vec![(0x20, 0, 0, 0)];
        if no_openat2 {
            // openat2 gives ENOSYS (38), as a kernel before 5.6 does.
            rules.extend([(0x15, 0, 1, seccomp_filter::OPENAT2), (0x06, 0, 0, 0x0005_0000 | 38)]);
        }
        rules.extend([
            (0x15, 0, 3, openat),
            (0x20, 0, 0, 0x20),
            (0x15, 0, 1, walk),
            (0x06, 0, 0, 0x0005_0000 | 16),
            (0x06, 0, 0, 0x7fff_0000),
        ]);
        let command = seccomp_filter::under_filter(at_root(&binary, &root), rules);
        assert_eq!(
            output_of(command),
            "open: other I/O failed: device or resource busy (EBUSY)\n",
            "openat2 refused: {no_openat2}"
        );
    }
    let Some(strace) = strace_tool::usable(
        &["-qq", "-f", "-e", "trace=openat,openat2", "-e", "inject=openat2:error=ENOSYS"],
        "to confirm walkChecked is the only directory openat(2) walk",
    ) else {
        eprintln!("walk-busy trace: skipped: no usable strace");
        return;
    };
    let trace_dir = fresh("walk-busy-trace");
    let expected_walk_opens = std::fs::canonicalize(root.join("top/sub")).unwrap().components().count() - 1;
    for no_openat2 in [false, true] {
        let trace_path = trace_dir.join(format!("trace-{no_openat2}.log"));
        let mut command = Command::new(&strace);
        command.args(["-qq", "-f", "-o"]).arg(&trace_path).args(["-e", "trace=openat,openat2"]);
        if no_openat2 {
            command.args(["-e", "inject=openat2:error=ENOSYS"]);
        }
        command.arg(&binary).arg(&root).current_dir(&root).env_clear().stdin(Stdio::null());
        assert_eq!(output_of(command), "open: ok\n", "openat2 refused: {no_openat2}");
        let trace = std::fs::read_to_string(&trace_path).unwrap();
        if no_openat2 {
            assert!(trace.contains("ENOSYS"), "expected injected ENOSYS from openat2(2) in trace:\n{trace}");
        }
        let root_opens = trace
            .lines()
            .filter(|l| {
                l.contains("openat(")
                    && l.contains(", \"/\", ")
                    && l.contains("O_PATH")
                    && l.contains("O_DIRECTORY")
                    && !l.contains("O_NOFOLLOW")
            })
            .count();
        assert_eq!(
            root_opens, 1,
            "expected only walkChecked's openat(2) of / (openat2 refused: {no_openat2}):\n{trace}"
        );
        let walk_opens = trace
            .lines()
            .filter(|l| {
                l.contains("openat(")
                    && l.contains("O_PATH")
                    && l.contains("O_DIRECTORY")
                    && l.contains("O_NOFOLLOW")
                    && l.contains("O_CLOEXEC")
            })
            .count();
        assert_eq!(
            walk_opens, expected_walk_opens,
            "expected only walkChecked's directory opens (openat2 refused: {no_openat2}):\n{trace}"
        );
    }
}

/// Linux: a readlinkat that fills the 4096-byte buffer may have cut the
/// text short, so it is `I/O failed`, never a text. No link is that long,
/// so strace makes every readlinkat of the program give 4096 without
/// running it. Skipped where there is no usable strace
/// (`LSC_REQUIRE_STRACE=1` fails it instead).
#[cfg(target_os = "linux")]
#[test]
fn a_full_buffer_is_never_given_as_a_text() {
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "to fill readLink's buffer")
    else {
        eprintln!("full buffer: skipped: no usable strace");
        return;
    };
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  got <= d.readLink("flink")
  print(said(got))
  now d.close()
"#;
    let binary = build_native("full", source);
    let root = fresh("full");
    tree(&root);
    let mut command = Command::new(strace);
    command
        .args([
            "-qq",
            "-f",
            "-o",
            "/dev/null",
            "-e",
            "trace=readlinkat",
            "-e",
            "inject=readlinkat:retval=4096",
        ])
        .arg(&binary)
        .arg(&root)
        .current_dir(&root)
        .env_clear()
        .stdin(Stdio::null());
    assert_eq!(output_of(command), "other I/O failed\n");
}

/// `search: true`: `top/s`, mode 0o111, may be searched and not read. A
/// plain `fs.openDir` of it, and `d.openDir` without `search:`, are
/// `permission denied`, as before; with `search: true` it is held, and
/// `infoAt`, `open`, `readLink` and `openDir` of a known name work through
/// it, while `list` is `permission denied`, `readLink("")` is `not a
/// single name`, and (Linux) `sync` is `I/O failed`. A link at the name is
/// refused with `search: true` too (O_NOFOLLOW). A search handle of `top`
/// itself, which may be read, lists it. With `write: true` as well, a
/// handle of `top/w` (0o311, written and searched, not read) creates,
/// renames and removes a file and makes a directory in it. `top/z`, mode
/// 0o000: Linux's O_PATH holds it and refuses the first call on a name in
/// it; macOS's O_SEARCH refuses the open. Skipped where the test runs with
/// the power to read any directory (root), which the modes could not then
/// stop.
#[test]
fn a_search_handle_holds_a_directory_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let source = r#"fn main[fs, args, log]():
  root = rootOf()
  plain <= fs.openDir(root + "/top/s")
  print("plain: " + heldOr(plain))
  slink <= fs.openDir(root + "/top/slink", search: true)
  print("link: " + heldOr(slink))
  s <= fs.openDir(root + "/top/s", search: true)
  if s is IoError:
    print("search: " + s.message)
    return
  print("search: held")
  i <= s.infoAt("k")
  if i:
    | is IoError: print("infoAt: " + kindOf(i) + " " + i.message)
    | else: print("infoAt: " + i.kind)
  f <= s.open("k")
  if f:
    | is IoError: print("open: " + kindOf(f) + " " + f.message)
    | else:
      b <= f.readAt(0, 4)
      now f.close()
      if b:
        | is IoError: print("read: " + b.message)
        | else: print("open: " + b.hex())
  l <= s.readLink("l")
  print("readLink: " + said(l))
  c <= s.openDir("c")
  if c:
    | is IoError: print("openDir: " + kindOf(c) + " " + c.message)
    | else:
      inner <= c.list()
      print("openDir: " + listed(inner))
      now c.close()
  names <= s.list()
  print("list: " + listed(names))
  me <= s.info()
  if me:
    | is IoError: print("info: " + me.message)
    | else: print("info: " + me.kind)
  empty <= s.readLink("")
  print("readLink empty: " + said(empty))
  synced <= s.sync()
  if synced is IoError:
    print("sync: " + kindOf(synced) + " " + synced.message)
  else:
    print("sync: ok")
  now s.close()
  readable <= fs.openDir(root + "/top", search: true)
  if readable:
    | is IoError: print("readable: " + kindOf(readable) + " " + readable.message)
    | else:
      rl <= readable.list()
      print("readable list: " + listed(rl))
      now readable.close()
  z <= fs.openDir(root + "/top/z", search: true)
  if z:
    | is IoError: print("zero: " + kindOf(z) + " " + z.message)
    | else:
      zi <= z.infoAt("k")
      if zi:
        | is IoError: print("zero held, infoAt: " + kindOf(zi) + " " + zi.message)
        | else: print("zero held, infoAt: " + zi.kind)
      now z.close()
  top <= fs.openDir(root + "/top")
  if top is IoError:
    print("top: " + top.message)
    return
  t1 <= top.openDir("s")
  print("child: " + heldOr(t1))
  t2 <= top.openDir("s", search: true)
  print("child search: " + heldOr(t2))
  t3 <= top.openDir("slink", search: true)
  print("child link: " + heldOr(t3))
  now top.close()
  w <= fs.openDir(root + "/top/w", write: true, search: true)
  if w is IoError:
    print("write search: " + w.message)
    return
  m <= w.makeDir("m", mode: 0o755)
  print("makeDir: " + heldOr(m))
  made <= w.open("f", write: true, create: true)
  if made:
    | is IoError: print("create: " + kindOf(made) + " " + made.message)
    | else:
      now made.close()
      print("create: ok")
  moved <= w.rename("f", "g")
  if moved is IoError:
    print("rename: " + kindOf(moved) + " " + moved.message)
  else:
    print("rename: ok")
  gone <= w.remove("g")
  if gone is IoError:
    print("remove: " + kindOf(gone) + " " + gone.message)
  else:
    print("remove: ok")
  wl <= w.list()
  print("write list: " + listed(wl))
  now w.close()
"#;
    let binary = build_native("search", source);
    let root = fresh("search");
    let top = root.join("top");
    let s = top.join("s");
    std::fs::create_dir_all(s.join("c")).unwrap();
    std::fs::write(s.join("k"), "k").unwrap();
    std::fs::write(s.join("c").join("x"), "x").unwrap();
    std::os::unix::fs::symlink("k", s.join("l")).unwrap();
    std::os::unix::fs::symlink("s", top.join("slink")).unwrap();
    let w = top.join("w");
    std::fs::create_dir(&w).unwrap();
    let z = top.join("z");
    std::fs::create_dir(&z).unwrap();
    std::fs::write(z.join("k"), "k").unwrap();
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o111)).unwrap();
    std::fs::set_permissions(&w, std::fs::Permissions::from_mode(0o311)).unwrap();
    std::fs::set_permissions(&z, std::fs::Permissions::from_mode(0o000)).unwrap();
    let privileged = std::fs::read_dir(&s).is_ok();
    let output = if privileged { String::new() } else { output_at(&binary, &root) };
    for dir in [&s, &w, &z] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    if privileged {
        eprintln!("search: skipped: this user reads a directory of mode 0o111");
        return;
    }
    let expected = "plain: permission permission denied\n\
link: refused\n\
search: held\n\
infoAt: file\n\
open: 6b\n\
readLink: ok k\n\
openDir: ok x\n\
list: permission permission denied\n\
info: dir\n\
readLink empty: invalid not a single name\n\
SYNC\
readable list: ok s,slink,w,z\n\
ZERO\
child: permission permission denied\n\
child search: held\n\
child link: refused\n\
makeDir: held\n\
create: ok\n\
rename: ok\n\
remove: ok\n\
write list: permission permission denied\n";
    // Linux: an fsync of an O_PATH descriptor is EBADF, named since the
    // stage that added its names ("I/O failed: bad file descriptor (EBADF)"), and O_PATH holds a
    // 0o000 directory. macOS: O_SEARCH refuses the 0o000 open, and its sync
    // gave `ok` in the one Mac run of these programs (a macOS CI host, macOS
    // 27.2); that line is not held there until a Mac
    // run of this suite is routine, as one observation is too thin to pin.
    let expected = if cfg!(target_os = "linux") {
        expected
            .replace("SYNC", "sync: other I/O failed: bad file descriptor (EBADF)\n")
            .replace("ZERO", "zero held, infoAt: permission permission denied\n")
    } else {
        expected.replace("SYNC", "").replace("ZERO", "zero: permission permission denied\n")
    };
    let output: String = if cfg!(target_os = "linux") {
        output
    } else {
        output.lines().filter(|l| !l.starts_with("sync: ")).map(|l| format!("{l}\n")).collect()
    };
    assert_eq!(output, expected);
    assert!(w.join("m").is_dir(), "makeDir made w/m");
}

/// The checker: `readLink` takes one `String` and waits, and lists no
/// capability; a missing `<=` and a wrong argument count are compile
/// errors. The node target has no openat, so it has no `DirHandle`, and a
/// function that takes one and calls `readLink` is a compile error there,
/// with a help line, never a call that fails at run time.
#[test]
fn the_checker_holds_read_link_and_node_refuses_it() {
    let unwaited = source_file(
        "unwaited",
        r#"fn look(d: DirHandle) -> str:
  r = d.readLink("x")
  "?"

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", unwaited.to_str().unwrap()]);
    assert!(!out.status.success(), "a readLink without <= checks");
    assert!(text(&out.stderr).contains("`readLink` waits for I/O"), "{}", text(&out.stderr));

    let arity = source_file(
        "arity",
        r#"fn look(d: DirHandle) -> str:
  r <= d.readLink("x", "y")
  said(r)

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", arity.to_str().unwrap()]);
    assert!(!out.status.success(), "readLink with two arguments checks");
    assert!(text(&out.stderr).contains("`readLink` takes 1"), "{}", text(&out.stderr));

    let fine = r#"fn look(d: DirHandle) -> str:
  r <= d.readLink("x")
  said(r)

fn main[fs, args, log]():
  pass
"#;
    let checked = source_file("fine", fine);
    let out = lsc(&["check", checked.to_str().unwrap()]);
    assert!(out.status.success(), "a waited readLink checks: {}", text(&out.stderr));

    let unwritten = source_file(
        "unwritten",
        r#"fn look(d: DirHandle, s: bool) -> str:
  _ <= d.openDir("x", search: s)
  "?"

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", unwritten.to_str().unwrap()]);
    assert!(!out.status.success(), "d.openDir with a search: variable checks");
    assert!(
        text(&out.stderr).contains("`search:` must be `true` or `false`, written out"),
        "{}",
        text(&out.stderr)
    );

    let unwritten_fs = source_file(
        "unwritten-fs",
        r#"fn main[fs, args, log]():
  s = args.list().length() > 3
  _ <= fs.openDir("/", search: s)
"#,
    );
    let out = lsc(&["check", unwritten_fs.to_str().unwrap()]);
    assert!(!out.status.success(), "fs.openDir with a search: variable checks");
    assert!(
        text(&out.stderr).contains("`search:` must be `true` or `false`, written out"),
        "{}",
        text(&out.stderr)
    );

    let searched = source_file(
        "searched",
        r#"fn look(d: DirHandle) -> str:
  _ <= d.openDir("x", search: true)
  "?"

fn main[fs, args, log]():
  _ <= fs.openDir("/", write: false, search: true)
"#,
    );
    let out = lsc(&["check", searched.to_str().unwrap()]);
    assert!(out.status.success(), "search: true checks: {}", text(&out.stderr));

    let no_name = source_file(
        "no-name",
        r#"fn look(d: DirHandle) -> str:
  _ <= d.openDir()
  "?"

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", no_name.to_str().unwrap()]);
    assert!(!out.status.success(), "d.openDir() checks");
    assert!(text(&out.stderr).contains("`openDir` takes the name, then `search:`"), "{}", text(&out.stderr));

    let three = source_file(
        "three",
        r#"fn look(d: DirHandle) -> str:
  _ <= d.openDir("x", search: true, "y")
  "?"

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", three.to_str().unwrap()]);
    assert!(!out.status.success(), "d.openDir with three arguments checks");
    assert!(text(&out.stderr).contains("`openDir` takes the name, then `search:`"), "{}", text(&out.stderr));

    let unlabeled = source_file(
        "unlabeled",
        r#"fn look(d: DirHandle) -> str:
  _ <= d.openDir("x", true)
  "?"

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", unlabeled.to_str().unwrap()]);
    assert!(!out.status.success(), "d.openDir(name, true) checks");
    assert!(text(&out.stderr).contains("`openDir` requires the `search:` label"), "{}", text(&out.stderr));

    // A break docs/upgrading/next/dir-read-link-and-open-dir-search.md
    // names: a program's own `readLink` with a default left out compiles on
    // main and not here. Its own `openDir` with a label of its own the
    // built-in doesn't have checks since it was added.
    let own_read_link = source_file(
        "own-read-link",
        r#"struct Shelf:
  base: str

  fn readLink(self, name: str = "x") -> str:
    self.base + name

fn shelved(r: Shelf) -> str:
  r.readLink()

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", own_read_link.to_str().unwrap()]);
    eprintln!("own readLink: {}", text(&out.stderr));
    assert!(!out.status.success(), "an own readLink with a default left out checks");
    assert!(
        text(&out.stderr).contains("`.readLink` leaves out `name`, whose default this call cannot get"),
        "{}",
        text(&out.stderr)
    );

    let own_open_dir = source_file(
        "own-open-dir",
        r#"struct Tree:
  base: str

  fn openDir(self, name: str, deep: bool) -> str:
    self.base + name

fn opened(t: Tree) -> str:
  t.openDir("b", deep: true)

fn main[fs, args, log]():
  pass
"#,
    );
    let out = lsc(&["check", own_open_dir.to_str().unwrap()]);
    assert!(out.status.success(), "an own openDir with its own label: {}", text(&out.stderr));

    // An own one-name `openDir` called with its name labelled, and the
    // migration the entry gives: the name written without its label.
    let labelled_name = r#"struct Tree:
  base: str

  fn openDir(self, name: str) -> str:
    self.base + name

fn opened(t: Tree) -> str:
  t.openDir(NAME)

fn main[fs, args, log]():
  pass
"#;
    let labelled = source_file("labelled-name", &labelled_name.replace("NAME", "name: \"b\""));
    let out = lsc(&["check", labelled.to_str().unwrap()]);
    assert!(out.status.success(), "an own openDir with its name labelled: {}", text(&out.stderr));
    let migrated = source_file("migrated-name", &labelled_name.replace("NAME", "\"b\""));
    let out = lsc(&["check", migrated.to_str().unwrap()]);
    assert!(out.status.success(), "an own openDir with its name unlabelled: {}", text(&out.stderr));

    // The new calls build for macOS arm64 and Linux arm64 too,
    // cross-built here: a short probe of its own, one `fs.openDir` with
    // `search: true`, one `readLink` and one `d.openDir` with `search:
    // true`. No macOS program runs in this test.
    let probe = source_file(
        "probe",
        r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root, search: true)
  if d is IoError:
    print(d.message)
    return
  got <= d.readLink("l")
  print(said(got))
  c <= d.openDir("c", search: true)
  print(heldOr(c))
  now d.close()
"#,
    );
    for target in ["arm64-macos", "arm64-linux"] {
        let binary = probe.with_extension(target);
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            target,
            probe.to_str().unwrap(),
            "-o",
            binary.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "{target} build: {}", text(&out.stderr));
    }

    // The node source holds no helper but its own: the node target
    // stands aside at a pipe-case on a `DirHandle | IoError`, which
    // `heldOr` has.
    let node = fresh("node-src").join("node.lsc");
    std::fs::write(
        &node,
        r#"fn look(d: DirHandle) -> str:
  r <= d.readLink("x")
  if r is IoError: return r.message
  r

fn main[fs, args, log]():
  pass
"#,
    )
    .unwrap();
    let js = node.with_extension("js");
    let out =
        lsc(&["build", "--dev", "--target", "node", node.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    let err = text(&out.stderr);
    assert!(!out.status.success(), "the node target builds a readLink");
    assert!(err.contains("`d.readLink` is native only"), "{err}");
    assert!(err.contains("help: "), "{err}");
}

/// `d.listRaw()` lists the held directory by its descriptor, each
/// name as its bytes, sorted bytewise as `d.list()` sorts, so a name that
/// is not UTF-8 is listed and not a failure of the whole listing. The
/// program then moves the directory away and puts another at its path:
/// the handle still lists the directory it holds, where `fs.listRaw` of the
/// path lists the new one. A closed handle is `the directory handle is
/// closed`. Linux only: APFS refuses a name that is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn list_raw_gives_every_name_of_the_held_directory_as_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let source = r#"fn rawNames(r: List<Bytes> | IoError) -> str:
  if r:
    | is IoError: kindOf(r) + " " + r.message
    | else: "ok " + r.map(b => b.hex()).join(",")

fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  first <= d.listRaw()
  print("first: " + rawNames(first))
  text <= d.list()
  print("list: " + listed(text))
  moved <= fs.rename(root + "/top", root + "/away")
  if moved is IoError:
    print("rename: " + moved.message)
    return
  swapped <= fs.rename(root + "/other", root + "/top")
  if swapped is IoError:
    print("swap: " + swapped.message)
    return
  held <= d.listRaw()
  print("held: " + rawNames(held))
  by_path <= fs.listRaw(root + "/top")
  print("by path: " + rawNames(by_path))
  now d.close()
  after <= d.listRaw()
  print("after close: " + rawNames(after))
"#;
    let binary = build_native("listraw", source);
    let root = fresh("listraw");
    let top = root.join("top");
    std::fs::create_dir(&top).unwrap();
    for name in [&b"b"[..], b"\xff", b"a", b"\xc3\xa9", b"B"] {
        std::fs::write(top.join(std::ffi::OsStr::from_bytes(name)), "x").unwrap();
    }
    std::fs::create_dir(top.join("sub")).unwrap();
    let other = root.join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("new"), "x").unwrap();
    let expected = "first: ok 42,61,62,737562,c3a9,ff\n\
list: invalidData a name is not UTF-8\n\
held: ok 42,61,62,737562,c3a9,ff\n\
by path: ok 6e6577\n\
after close: closed the directory handle is closed\n";
    assert_eq!(output_at(&binary, &root), expected);
}

/// `d.open(name, write: true, create: true, exclusive: e,
/// createMode: 0o666)` asks openat for 0o666 and changes nothing after, so
/// the kernel's umask narrows it exactly as it narrows `fs.appendText`'s
/// create in the same directory, with `exclusive:` true or false. Without
/// a mode a create still asks for 0o644, and an existing file keeps its
/// mode. Under umasks 022, 002 and 077.
#[test]
fn create_mode_is_narrowed_by_the_umask_as_ordinary_creation_is() {
    for mask in [0o022u32, 0o002, 0o077] {
        let binary = build_native(&format!("createmode-{mask:03o}"), &create_mode_source(mask));
        let root = fresh(&format!("createmode-{mask:03o}"));
        let ordinary = 0o666 & !mask;
        let plain = 0o644 & !mask;
        let expected = format!(
            "umask: ok\nheld: {ordinary}\nexclusive: {ordinary}\nplain: {plain}\nordinary: {ordinary}\nkept: 384\n"
        );
        assert_eq!(output_at(&binary, &root), expected, "umask {mask:03o}");
    }
}

/// The program of `create_mode_is_narrowed_by_the_umask_as_ordinary_creation_is`
/// under `mask`: each line a file's mode, in decimal. `kept` is a file made
/// 0o600 first, which a create with `createMode:` opens and leaves alone.
fn create_mode_source(mask: u32) -> String {
    format!(
        r#"fn modeOf[fs](path: str) -> str:
  i <= fs.info(path)
  if i is IoError: return kindOf(i) + " " + i.message
  i.mode.text()

fn main[fs, args, log, proc]():
  root = rootOf()
  if proc.umask(0o{mask:03o}) >= 0: print("umask: ok")
  d <= fs.openDir(root, write: true)
  if d is IoError:
    print("openDir: " + d.message)
    return
  held <= d.open("held", write: true, create: true, exclusive: false, createMode: 0o666)
  if held is FileHandle:
    _ <= now held.close()
    held_mode <= modeOf(root + "/held")
    print("held: " + held_mode)
  else:
    print("held: " + kindOf(held) + " " + held.message)
  exclusive <= d.open("exclusive", write: true, create: true, exclusive: true, createMode: 0o666)
  if exclusive is FileHandle:
    _ <= now exclusive.close()
    exclusive_mode <= modeOf(root + "/exclusive")
    print("exclusive: " + exclusive_mode)
  else:
    print("exclusive: " + kindOf(exclusive) + " " + exclusive.message)
  plain <= d.open("plain", write: true, create: true)
  if plain is FileHandle:
    _ <= now plain.close()
    plain_mode <= modeOf(root + "/plain")
    print("plain: " + plain_mode)
  else:
    print("plain: " + kindOf(plain) + " " + plain.message)
  appended <= fs.appendText(root + "/ordinary", "x")
  if appended is IoError: print("appendText: " + appended.message)
  ordinary_mode <= modeOf(root + "/ordinary")
  print("ordinary: " + ordinary_mode)
  first <= d.open("kept", write: true, create: true, exclusive: true, mode: 0o600)
  if first is FileHandle: _ <= now first.close()
  again <= d.open("kept", write: true, create: true, exclusive: false, createMode: 0o666)
  if again is FileHandle:
    _ <= now again.close()
    kept_mode <= modeOf(root + "/kept")
    print("kept: " + kept_mode)
  else:
    print("kept: " + kindOf(again) + " " + again.message)
  now d.close()
"#
    )
}

/// `d.open` with a default ACL: in a directory whose fresh default ACL
/// (`setfacl -k`, then `setfacl -d -m u::rw,g::rw,o::r`) gives new files
/// 0o664, the kernel ignores the umask (077 here), so `createMode: 0o666`
/// and `fs.appendText` both make 0o664, and a create without a mode 0o644.
/// Skipped where setfacl is missing or the file system takes no ACL.
#[cfg(target_os = "linux")]
#[test]
fn create_mode_takes_an_inherited_default_acl_as_ordinary_creation_does() {
    let root = fresh("createmode-acl");
    let setfacl = |args: &[&str]| {
        Command::new("setfacl").args(args).arg(&root).output().map(|o| o.status.success()).unwrap_or(false)
    };
    if !setfacl(&["-k"]) || !setfacl(&["-d", "-m", "u::rw,g::rw,o::r"]) {
        eprintln!("skipped: setfacl is missing, or the file system takes no default ACL");
        return;
    }
    let binary = build_native("createmode-acl", &create_mode_source(0o077));
    let expected = "umask: ok\nheld: 436\nexclusive: 436\nplain: 420\nordinary: 436\nkept: 384\n";
    assert_eq!(output_at(&binary, &root), expected);
}

/// `createMode:` needs `create: true`, takes no `owner:` or `group:`, and
/// is in 0..0o777; an eighth argument without its label is refused: each a
/// compile error.
#[test]
fn create_mode_without_create_or_with_an_owner_is_a_compile_error() {
    for (name, call, message) in [
        (
            "nocreate",
            r#"d.open("f", write: true, create: false, exclusive: false, createMode: 0o666)"#,
            "`createMode:` needs `create: true`",
        ),
        (
            "owner",
            r#"d.open("f", write: true, create: true, exclusive: true, createMode: 0o666, owner: 0)"#,
            "`createMode:` takes no `owner:` or `group:`",
        ),
        (
            "wide",
            r#"d.open("f", write: true, create: true, exclusive: false, createMode: 0o4666)"#,
            "`createMode:` must be in 0..511 (0o777)",
        ),
        // An eighth argument without the label is never `createMode:`:
        // main's checker refuses it on a `DirHandle`, and so does this,
        // whatever `mode:`, `owner:` and `group:` say.
        (
            "eighth",
            r#"d.open("f", write: true, create: true, exclusive: true, mode: 0o600, owner: 1001, group: 1001, 0o666)"#,
            "found 8 arguments",
        ),
        (
            "eighth-shared",
            r#"d.open("f", write: true, create: true, exclusive: false, mode: 0o600, owner: 1001, group: 1001, 0o666)"#,
            "found 8 arguments",
        ),
        ("positional", r#"d.open("f", true, true, true, 0o600, 0, 0, 0o666)"#, "found 8 arguments"),
    ] {
        let source = format!(
            "fn main[fs, args, log]():\n  d <= fs.openDir(rootOf(), write: true)\n  if d is IoError: return\n  f <= {call}\n  if f is FileHandle: _ <= now f.close()\n  now d.close()\n"
        );
        let src = source_file(&format!("refused-{name}"), &source);
        let out =
            lsc(&["build", "--dev", src.to_str().unwrap(), "-o", src.with_extension("").to_str().unwrap()]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{name}: built");
        assert!(err.contains(message), "{name}: {err}");
    }
}

/// A program's own `open` of eight parameters, a struct's method or a
/// module's function, still takes eight arguments, and `createMode:` is
/// a `DirHandle`'s label only; a program's own `listRaw` method needs a
/// left-out default written, and beside the root module's own `fn
/// listRaw(d: DirHandle)` a call `d.listRaw()` is an error, not a silent
/// switch (docs/upgrading/next/dir-list-raw-method-name.md).
#[test]
fn own_open_and_list_raw_keep_their_calls_or_say_why_not() {
    let dir = fresh("own-open-list-raw");
    let check = |name: &str, files: &[(&str, &str)]| -> Output {
        let root = dir.join(name);
        for (path, body) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        lsc(&["check", root.join("main.lsc").to_str().unwrap()])
    };
    let eight =
        "fn open(self, a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int) -> int:\n    h";
    let out = check(
        "struct-open",
        &[(
            "main.lsc",
            &format!(
                "struct R:\n  n: int\n\n  {eight}\n\nfn opened(r: R) -> int:\n  r.open(1, 2, 3, 4, 5, 6, 7, 8)\n\nfn main():\n  pass\n"
            ),
        )],
    );
    assert!(out.status.success(), "an own eight-parameter open: {}", text(&out.stderr));
    let out = check(
        "module-open",
        &[
            (
                "main.lsc",
                "import util\n\nfn opened() -> int:\n  util.open(1, 2, 3, 4, 5, 6, 7, 8)\n\nfn main():\n  pass\n",
            ),
            (
                "util/util.lsc",
                "pub fn open(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int) -> int:\n  h\n",
            ),
        ],
    );
    assert!(out.status.success(), "a module's eight-parameter open: {}", text(&out.stderr));
    let out = check(
        "struct-create-mode",
        &[(
            "main.lsc",
            "struct R:\n  n: int\n\n  fn open(self, name: str, w: bool, c: bool, e: bool, m: int) -> int:\n    m\n\nfn opened(r: R) -> int:\n  r.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
        )],
    );
    assert!(!out.status.success(), "createMode: on an own open checks");
    assert!(text(&out.stderr).contains("unexpected argument label `createMode`"), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("$open"), "{}", text(&out.stderr));
    // Any other receiver, a `FileHandle` or an interface, gets the same
    // label error, which never names the parser's `$open:createMode`; a
    // `DirHandle`'s `createMode:` with `exclusive:` left out says to
    // write it. A map value under `now` and the hidden
    // library namespaces, `hash` to `ed25519`, too.
    for (name, body, said) in [
        (
            "file-handle-create-mode",
            "fn opened(f: FileHandle):\n  g = f.open(\"f\", write: true, create: true, exclusive: false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "interface-create-mode",
            "interface Opener:\n  fn open(self, name: str, w: bool, c: bool, e: bool, m: int) -> int\n\nfn opened(o: Opener) -> int:\n  o.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "math-create-mode",
            "fn opened() -> int:\n  math.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "proc-create-mode",
            "fn main[proc]():\n  x = proc.open(\"f\", true, true, false, createMode: 0o666)\n",
            "unexpected argument label `createMode`",
        ),
        (
            "storage-create-mode",
            "fn opened():\n  x = storage.local.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "map-value-create-mode",
            "fn opened():\n  mut m = Map<str, int>()\n  now m[\"k\"].open(\"f\", write: true, create: true, exclusive: false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "map-dir-value-create-mode",
            "fn opened(d: DirHandle):\n  mut m = Map<str, DirHandle>()\n  now m[\"k\"] = d\n  now m[\"k\"].open(\"f\", write: true, create: true, exclusive: false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "`now v.open(...)`",
        ),
        (
            "hash-create-mode",
            "fn opened():\n  x = hash.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "hmac-create-mode",
            "fn opened():\n  x = hmac.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "hkdf-create-mode",
            "fn opened():\n  x = hkdf.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "uuid-create-mode",
            "fn opened():\n  x = uuid.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "crypto-create-mode",
            "fn opened():\n  x = crypto.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "ed25519-create-mode",
            "fn opened():\n  x = ed25519.open(\"f\", true, true, false, createMode: 0o666)\n\nfn main():\n  pass\n",
            "unexpected argument label `createMode`",
        ),
        (
            "create-mode-no-exclusive",
            "fn opened(d: DirHandle):\n  f = d.open(\"f\", write: true, create: true, createMode: 0o666)\n\nfn main():\n  pass\n",
            "write `exclusive: false` first",
        ),
    ] {
        let out = check(name, &[("main.lsc", body)]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{name}: checks");
        assert!(err.contains(said), "{name}: {err}");
        assert!(!err.contains("$open"), "{name}: {err}");
    }
    // That help only where `createMode:` follows exactly three arguments:
    // after `mode:` (index 5), or after two (index 2), it is the bare
    // label error.
    for (name, body) in [
        (
            "create-mode-after-mode",
            "fn opened(d: DirHandle):\n  f = d.open(\"f\", write: true, create: true, exclusive: true, mode: 0o600, createMode: 0o644)\n\nfn main():\n  pass\n",
        ),
        (
            "own-create-mode-at-two",
            "struct R:\n  n: int\n\n  fn open(self, name: str, w: bool, m: int) -> int:\n    m\n\nfn opened(r: R) -> int:\n  r.open(\"f\", true, createMode: 1)\n\nfn main():\n  pass\n",
        ),
    ] {
        let out = check(name, &[("main.lsc", body)]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{name}: checks");
        assert!(err.contains("unexpected argument label `createMode`"), "{name}: {err}");
        assert!(!err.contains("exclusive: false"), "{name}: {err}");
    }
    let own_list_raw = |call: &str| -> String {
        format!(
            "struct Shelf:\n  base: str\n\n  fn listRaw(self, dir: str = \"x\") -> str:\n    self.base + dir\n\nfn shelved(r: Shelf) -> str:\n  r.listRaw({call})\n\nfn main():\n  pass\n"
        )
    };
    let out = check("own-list-raw-left-out", &[("main.lsc", &own_list_raw(""))]);
    assert!(!out.status.success(), "an own listRaw with a default left out checks");
    assert!(
        text(&out.stderr).contains("`.listRaw` leaves out `dir`, whose default this call cannot get"),
        "{}",
        text(&out.stderr)
    );
    let out = check("own-list-raw-written", &[("main.lsc", &own_list_raw("dir: \"x\""))]);
    assert!(out.status.success(), "an own listRaw with its argument written: {}", text(&out.stderr));
    let out = check(
        "root-list-raw",
        &[(
            "main.lsc",
            "fn listRaw(d: DirHandle) -> int:\n  0\n\nfn main[fs]():\n  d <= fs.openDir(\".\")\n  if d is DirHandle:\n    names <= d.listRaw()\n    if names is IoError: return\n    now d.close()\n",
        )],
    );
    assert!(!out.status.success(), "d.listRaw() beside an own fn listRaw(d: DirHandle) checks");
    let said = text(&out.stderr);
    eprintln!("root listRaw: {said}");
    assert!(
        said.contains("is `DirHandle`'s built-in method `listRaw`, not your function `listRaw`"),
        "{said}"
    );
    assert!(said.contains("`lsc migrate` does not rewrite it"), "{said}");
}
