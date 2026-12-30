//! `d.openBeneath(path)` and `d.openDirBeneath(path)` on a `DirHandle`
//! (docs/file-handle.md, "Opening beneath a held directory"): a relative
//! path of several names, which Linux resolves in one openat2(2) with
//! RESOLVE_BENEATH, RESOLVE_NO_SYMLINKS and RESOLVE_NO_XDEV: never through
//! a symbolic link, never across a mount point, and never to a file whose
//! directory a concurrent rename moved out of the tree before the walk
//! ended. macOS has no such call and refuses both (`macos_refuses_both`).
//!
//! The consumer is a folder import, which must read
//! only files beneath the folder the operator picked: a walk of one
//! `d.openDir` per name could not rule out a rename that moves a held
//! child out of the tree between two steps (`a_renamed_child_never_leads_out`
//! shows that walk leading out, and RESOLVE_BENEATH refusing to).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[cfg(target_os = "linux")]
#[path = "support/strace_tool.rs"]
mod strace_tool;

#[cfg(target_os = "linux")]
#[path = "support/removed_dirs.rs"]
mod removed_dirs;

#[path = "support/socket_link.rs"]
mod socket_link;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;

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
        .join("open_beneath")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The native program built from `HELPERS` and `source`, in a fresh
/// directory.
fn build_native(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-native"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, format!("{HELPERS}{source}")).unwrap();
    let binary = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", binary.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    binary
}

/// As `build_native`, with the test-only `--test-clock-hook`, so the
/// program reads the runtime's `LSC_TEST_*` hooks.
#[cfg(target_os = "linux")]
fn build_hooked(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-hooked"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, format!("{HELPERS}{source}")).unwrap();
    let binary = dir.join(name);
    let out =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", binary.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: hooked build: {}", text(&out.stderr));
    binary
}

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Runs `command` with no input, enforcing the deadline until the child
/// and both output readers finish; panics after `seconds` (`run_within`).
fn run_for(command: Command, seconds: u64) -> Output {
    match run_within(command, Duration::from_secs(seconds)) {
        Some(out) => out,
        None => panic!("took longer than {seconds} seconds"),
    }
}

/// Runs `command` with no input, enforcing the deadline until the child
/// and both output readers finish: its output, or None once `limit` has
/// passed first. The child starts a process group of its own, which holds
/// everything it starts unless that leaves the group: a traced program's
/// strace and the program itself. This thread alone owns the child, and
/// reaps it only once both readers have ended, so until then its PID, the
/// group's ID, stays the child's, even after it exits (a zombie): a
/// descendant still holding a pipe keeps the readers going, and the
/// deadline still holds. On expiry it sends SIGKILL to that group (kill(2)
/// of minus the child's PID), reaps the child and joins both readers,
/// which end once every process in the group is gone. No signal goes to
/// any process outside the group. The child gets no environment but the
/// variables the caller set on `command` (`a_renamed_child_never_leads_out`'s
/// hook variable).
fn run_within(mut command: Command, limit: Duration) -> Option<Output> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    let set: Vec<(std::ffi::OsString, std::ffi::OsString)> = command
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_os_string(), value?.to_os_string())))
        .collect();
    command
        .env_clear()
        .envs(set)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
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
    let deadline = std::time::Instant::now() + limit;
    loop {
        if stdout.is_finished()
            && stderr.is_finished()
            && let Some(status) = child.try_wait().unwrap()
        {
            return Some(Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() });
        }
        if std::time::Instant::now() >= deadline {
            let group = i32::try_from(child.id()).unwrap();
            // SIGKILL (9) to the child's own group, before the reap: the
            // child and what it started in it, such as strace's tracee.
            unsafe { kill(-group, 9) };
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A child in a process group of its own whose standard output a thread
/// reads line by line, for a test that waits for the child's readiness
/// line with a deadline (`first_line`). Dropping it, on every exit from
/// the test, a panic too, sends SIGKILL to the child's group (kill(2) of
/// minus its PID, before the reap, so the group's ID is still the
/// child's), reaps the child and joins the reader, which ends once every
/// process in the group is gone.
struct Owned {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl Owned {
    /// Starts `command` with no input and standard error discarded.
    fn spawn(mut command: Command) -> Owned {
        use std::io::BufRead;
        use std::os::unix::process::CommandExt;
        command
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command.spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in out.lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Owned { child, lines, reader: Some(reader) }
    }

    /// The child's first line of standard output, or None if it gave none
    /// within `limit` (or closed its output first).
    fn first_line(&self, limit: Duration) -> Option<String> {
        self.lines.recv_timeout(limit).ok()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        let group = i32::try_from(self.child.id()).unwrap();
        // SIGKILL (9) to the child's own group, before the reap.
        unsafe { kill(-group, 9) };
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// A child that never gives its readiness line: `first_line` gives None
/// once its limit has passed, and dropping the child kills, reaps and
/// joins it at once, not when its 30 s sleep ends.
#[test]
fn a_missing_readiness_line_is_bounded() {
    let started = std::time::Instant::now();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exec /bin/sleep 30"]);
    let child = Owned::spawn(command);
    assert_eq!(child.first_line(Duration::from_millis(500)), None);
    drop(child);
    assert!(started.elapsed() < Duration::from_secs(10), "took {:?}", started.elapsed());
}

/// A child that exits at once while its descendant, in its group, keeps
/// both pipes open for 30 s: `run_within` still ends at its limit, kills
/// the descendant through the group and joins both readers, rather than
/// wait for the pipes to close.
#[test]
fn an_exited_leader_whose_descendant_holds_a_pipe_is_bounded() {
    let started = std::time::Instant::now();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "/bin/sleep 30 & exit 0"]);
    let out = run_within(command, Duration::from_secs(1));
    assert!(out.is_none(), "ended before its limit: {out:?}");
    assert!(started.elapsed() < Duration::from_secs(10), "took {:?}", started.elapsed());
}

/// A program that waits for `done` (the failed-fstat tests' holder, and
/// `a_renamed_child_never_leads_out`'s swapped-tree program), run by
/// `run_for` on a thread of its own: finishing it, or dropping it on any
/// exit from the test, a panic too, writes `done`, which ends the holder's wait, and joins the thread,
/// so neither the holder nor its thread outlives the test (`run_for` ends
/// the holder by the limit its caller gives, 60 s or 90 s, whatever it does).
#[cfg(target_os = "linux")]
struct Holder {
    done: PathBuf,
    thread: Option<std::thread::JoinHandle<Output>>,
}

#[cfg(target_os = "linux")]
impl Holder {
    /// Lets the holder end and gives its output.
    fn finish(&mut self) -> Output {
        std::fs::write(&self.done, "1").unwrap();
        self.thread.take().expect("the holder's thread").join().unwrap()
    }
}

#[cfg(target_os = "linux")]
impl Drop for Holder {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = std::fs::write(&self.done, "1");
            let _ = thread.join();
        }
    }
}

/// Runs command with no input, enforcing the deadline until the child and
/// both output readers finish (`run_for`, at most `seconds`), and checks it
/// ends cleanly with nothing on standard error; its standard output.
fn output_of(command: Command, seconds: u64) -> String {
    let out = run_for(command, seconds);
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status (signal {:?})", out.status.signal());
    text(&out.stdout)
}

/// `binary` with `root` as its argument and working directory.
fn at_root(binary: &Path, root: &Path) -> Command {
    let mut command = Command::new(binary);
    command.arg(root).current_dir(root);
    command
}

const HELPERS: &str = r#"fn rootOf[args]() -> str:
  let root = ""
  for a in args.list():
    now root = a
  root

// What an open gave: the file's first bytes, or the error's member and
// message.
fn read(r: FileHandle | IoError) -> str:
  if r is FileHandle:
    b <= r.readAt(0, 16)
    now r.close()
    if b:
      | is IoError: return "read: " + b.message
      | else: return "ok " + b.hex()
  if r:
    | is IoError: kindOf(r) + " " + r.message
    | else: "?"

// What an open of a directory gave: its names, or the error's member and
// message.
fn held(r: DirHandle | IoError) -> str:
  if r is DirHandle:
    n <= r.list()
    now r.close()
    if n:
      | is IoError: return "list: " + n.message
      | else: return "ok " + n.join(",")
  if r:
    | is IoError: kindOf(r) + " " + r.message
    | else: "?"
"#;

/// The tree each test starts from, under `root`:
/// top/g ("g"), top/a/b/f ("f"), top/a/b/c/, a link top/a/link to b, a
/// link top/a/b/flink to f, a link top/esc to ../out, a FIFO top/fifo, a
/// Unix socket top/sock,
/// and out/secret ("s"), beside top.
fn tree(root: &Path) {
    let top = root.join("top");
    std::fs::create_dir_all(top.join("a/b/c")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::fs::write(top.join("g"), "g").unwrap();
    std::fs::write(top.join("a/b/f"), "f").unwrap();
    std::fs::write(root.join("out/secret"), "s").unwrap();
    std::os::unix::fs::symlink("b", top.join("a/link")).unwrap();
    std::os::unix::fs::symlink("f", top.join("a/b/flink")).unwrap();
    std::os::unix::fs::symlink("../out", top.join("esc")).unwrap();
    let made = Command::new("mkfifo").arg(top.join("fifo")).status().unwrap();
    assert!(made.success(), "mkfifo top/fifo");
    // A Unix socket with no process behind it. A socket address
    // (`sun_path`) holds 108 bytes on Linux and 104 on macOS, which the
    // test's temporary folder can pass, so the bind goes through a short
    // link to `top` (tests/support/socket_link.rs), removed at once.
    static SOCKETS: AtomicUsize = AtomicUsize::new(0);
    let n = SOCKETS.fetch_add(1, Ordering::SeqCst);
    let link = socket_link::short_link(&format!("lsc-obs-{}-{n}", std::process::id()), "sock");
    std::os::unix::fs::symlink(&top, &link).unwrap();
    let bound = std::os::unix::net::UnixListener::bind(link.join("sock"));
    std::fs::remove_file(&link).unwrap();
    drop(bound.unwrap());
}

/// tests/support/socket_link.rs takes the temporary folder only where the socket's path through it fits: a
/// macOS CI host's TMPDIR and a build host's longest (48 bytes) do, and a 100-byte one does not, which
/// keeps /tmp; the socket's own name counts, and a socket with no link follows the same rule.
#[test]
fn the_socket_link_goes_where_its_bind_fits() {
    let name = "lsc-obs-4194304-17";
    let mac_ci = Path::new("/private/var/mac-ci/run/tmp");
    assert_eq!(socket_link::socket_link(mac_ci, name, "sock"), mac_ci.join(name));
    let pr_exec = PathBuf::from(format!("/{}", "p".repeat(47)));
    assert_eq!(socket_link::socket_link(&pr_exec, name, "sock"), pr_exec.join(name));
    let long = PathBuf::from(format!("/{}", "d".repeat(99)));
    assert_eq!(socket_link::socket_link(&long, name, "sock"), Path::new("/tmp").join(name));
    // The boundary: a socket path of 103 bytes fits, 104 does not.
    let fits = PathBuf::from(format!("/{}", "f".repeat(103 - 1 - name.len() - 1 - 5)));
    assert_eq!(fits.join(name).join("sock").as_os_str().len(), 103);
    assert_eq!(socket_link::socket_link(&fits, name, "sock"), fits.join(name));
    let over = PathBuf::from(format!("/{}", "f".repeat(104 - 1 - name.len() - 1 - 5)));
    assert_eq!(socket_link::socket_link(&over, name, "sock"), Path::new("/tmp").join(name));
    // The socket's own name counts: one 2 bytes longer than "sock" moves the 103-byte case over.
    assert_eq!(socket_link::socket_link(&fits, name, "s.sock"), Path::new("/tmp").join(name));
    // A socket with no link, by the same rule: short, long, and 103/104.
    assert_eq!(socket_link::socket_path_in(mac_ci, "x.sock"), mac_ci.join("x.sock"));
    assert_eq!(socket_link::socket_path_in(&long, "x.sock"), Path::new("/tmp").join("x.sock"));
    let sock = "lsc-node-net-x-1.sock";
    let direct = PathBuf::from(format!("/{}", "g".repeat(103 - 1 - 1 - sock.len())));
    assert_eq!(direct.join(sock).as_os_str().len(), 103);
    assert_eq!(socket_link::socket_path_in(&direct, sock), direct.join(sock));
    let direct_over = PathBuf::from(format!("/{}", "g".repeat(104 - 1 - 1 - sock.len())));
    assert_eq!(socket_link::socket_path_in(&direct_over, sock), Path::new("/tmp").join(sock));
}

/// Linux: a path of names opens beneath the held directory; anything that
/// would leave it, or is not such a path, is refused with an error that
/// names the rule; a FIFO is no regular file.
#[cfg(target_os = "linux")]
#[test]
fn a_path_opens_only_beneath_the_held_directory() {
    // A mount point beneath "/": procfs.
    let mounted = "proc/version";
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  top = rootOf() + "/top"
  d <= fs.openDir(top)
  if d is IoError:
    print("openDir: " + d.message)
    return
  for p in ["a/b/f", "g", "a/b", "fifo", "sock", "a/missing/f", "g/x", "a/link/f", "a/b/flink", "esc/secret", "../out/secret", "/etc/hostname", "a/../g", "./g", "a//b/f", "a/b/f/", ""]:
    r <= d.openBeneath(p)
    shown <= read(r)
    print("file " + p + ": " + shown)
  for p in ["a/b", "a", "a/b/c", "a/b/f", "g/x", "a/link", "esc", "a/..", "/"]:
    r <= d.openDirBeneath(p)
    shown <= held(r)
    print("dir " + p + ": " + shown)
  sub <= d.openDirBeneath("a/b")
  if sub is DirHandle:
    w <= sub.open("new", write: true, create: true)
    ro <= read(w)
    print("a read-only handle's child writes: " + ro)
    now sub.close()
  slash <= fs.openDir("/")
  if slash is DirHandle:
    m <= slash.openBeneath("MOUNTED")
    across <= read(m)
    print("across a mount: " + across)
    now slash.close()
  now d.close()
  after <= d.openBeneath("g")
  late <= read(after)
  print("after close: " + late)
  dw <= fs.openDir(top, write: true)
  if dw is DirHandle:
    sw <= dw.openDirBeneath("a/b/c")
    if sw is DirHandle:
      w <= sw.open("new", write: true, create: true)
      rw <= read(w)
      print("a writing handle's child writes: " + rw)
      now sw.close()
    now dw.close()
"#
        .replace("MOUNTED", mounted)
    );
    let binary = build_native("beneath", &source);
    let root = fresh("beneath");
    tree(&root);
    let got = output_of(at_root(&binary, &root), 30);
    let invalid = "invalid not a path of names beneath the directory";
    let link = "isLink a name on the path is a symbolic link";
    let expected = [
        "file a/b/f: ok 66".to_string(),
        "file g: ok 67".to_string(),
        "file a/b: isDir is a directory".to_string(),
        "file fifo: invalid not a regular file".to_string(),
        "file sock: invalid not a regular file".to_string(),
        "file a/missing/f: notFound not found".to_string(),
        "file g/x: notFound not found".to_string(),
        format!("file a/link/f: {link}"),
        format!("file a/b/flink: {link}"),
        format!("file esc/secret: {link}"),
        format!("file ../out/secret: {invalid}"),
        format!("file /etc/hostname: {invalid}"),
        format!("file a/../g: {invalid}"),
        format!("file ./g: {invalid}"),
        format!("file a//b/f: {invalid}"),
        format!("file a/b/f/: {invalid}"),
        format!("file : {invalid}"),
        "dir a/b: ok c,f,flink".to_string(),
        "dir a: ok b,link".to_string(),
        "dir a/b/c: ok ".to_string(),
        "dir a/b/f: notDir not a directory".to_string(),
        "dir g/x: notDir not a directory".to_string(),
        format!("dir a/link: {link}"),
        format!("dir esc: {link}"),
        format!("dir a/..: {invalid}"),
        format!("dir /: {invalid}"),
        "a read-only handle's child writes: invalid the directory handle is read-only".to_string(),
        "across a mount: sandbox the path leaves the directory or crosses a mount point".to_string(),
        "after close: closed the directory handle is closed".to_string(),
        "a writing handle's child writes: ok ".to_string(),
    ]
    .join("\n")
        + "\n";
    assert_eq!(got, expected);
    assert!(root.join("top/a/b/c/new").is_file(), "the writing child made its file");
    assert!(!root.join("top/a/b/new").exists(), "the read-only child made nothing");
}

/// A handle opened under an `fs.under` narrowing reaches only beneath its
/// own directory, so it can't widen the narrowing: no path of names leaves
/// it, a link out is refused, and `..` is no name. Linux.
#[cfg(target_os = "linux")]
#[test]
fn a_narrowed_handle_stays_narrowed() {
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn inside[fs.read, log](top: str):
  d <= fs.openDir(top + "/a")
  if d is IoError:
    print("openDir: " + d.message)
    return
  for p in ["b/f", "../g", "../../out/secret", "link/f"]:
    r <= d.openBeneath(p)
    shown <= read(r)
    print(p + ": " + shown)
  now d.close()

fn main[fs, args, log]():
  top = rootOf() + "/top"
  <= inside[fs.under(top + "/a"), log](top)
"#
    );
    let binary = build_native("narrowed", &source);
    let root = fresh("narrowed");
    tree(&root);
    let got = output_of(at_root(&binary, &root), 30);
    assert_eq!(
        got,
        "b/f: ok 66\n\
         ../g: invalid not a path of names beneath the directory\n\
         ../../out/secret: invalid not a path of names beneath the directory\n\
         link/f: isLink a name on the path is a symbolic link\n"
    );
}

/// Linux: the descriptors `openBeneath` and `openDirBeneath` give are
/// close-on-exec from their open, so no exec in another task can inherit
/// one between `proc.start`'s close-on-exec pass and its spawn, as for
/// `fs.lock` (tests/file_lock.rs). The program holds both open and waits;
/// the test reads each one's flags in /proc/<pid>/fdinfo, then kills it
/// through its own handle.
#[cfg(target_os = "linux")]
#[test]
fn the_new_descriptors_are_close_on_exec() {
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log, clock]():
  top = rootOf() + "/top"
  d <= fs.openDir(top)
  if d is IoError:
    print("openDir: " + d.message)
    return
  f <= d.openBeneath("a/b/f")
  s <= d.openDirBeneath("a/b/c")
  if f is FileHandle and s is DirHandle:
    print("held")
    await clock.sleepMs(60000)
  else:
    print("not held")
  if f is FileHandle: now f.close()
  if s is DirHandle: now s.close()
  now d.close()
"#
    );
    let binary = build_native("cloexec", &source);
    let root = fresh("cloexec");
    tree(&root);
    // Killed, reaped and its reader joined on every exit from the test, a
    // panic too; its readiness line waited for at most 60 s.
    let child = Owned::spawn(at_root(&binary, &root));
    assert_eq!(child.first_line(Duration::from_secs(60)).as_deref(), Some("held"));
    let pid = child.child.id();
    let top = root.join("top");
    for target in [top.join("a/b/f"), top.join("a/b/c")] {
        let mut flags = Vec::new();
        for entry in std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap() {
            let entry = entry.unwrap();
            if std::fs::read_link(entry.path()).ok().as_deref() != Some(target.as_path()) {
                continue;
            }
            let fd = entry.file_name().into_string().unwrap();
            let info = std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")).unwrap();
            let field = info.lines().find_map(|l| l.strip_prefix("flags:")).unwrap().trim();
            flags.push(u32::from_str_radix(field, 8).unwrap());
        }
        assert_eq!(flags.len(), 1, "one descriptor links to {}: {flags:?}", target.display());
        assert_ne!(
            flags[0] & 0o2000000,
            0,
            "O_CLOEXEC missing on {}: flags {:o}",
            target.display(),
            flags[0]
        );
    }
}

/// Linux: through a `search: true` handle (O_PATH) on a directory that
/// may be searched and not read (0o111), `openBeneath` and
/// `openDirBeneath` work as through any handle: openat2 resolves the path
/// from the O_PATH descriptor. The handle itself cannot list the
/// directory's names; the directory beneath it, opened for reading, can.
/// Where the test's user can read a 0o111 directory (root), the handle's
/// list succeeds, so the test expects `search list: ok` on that line and
/// checks both opens all the same.
#[cfg(target_os = "linux")]
#[test]
fn a_search_handle_opens_beneath() {
    use std::os::unix::fs::PermissionsExt;
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  top = rootOf() + "/top"
  d <= fs.openDir(top)
  if d is IoError:
    print("openDir: " + d.message)
    return
  s <= d.openDir("a", search: true)
  if s is IoError:
    print("search: " + kindOf(s) + " " + s.message)
    now d.close()
    return
  names <= s.list()
  if names is IoError:
    print("search list: " + kindOf(names))
  else:
    print("search list: ok")
  r <= s.openBeneath("b/f")
  rs <= read(r)
  print("file b/f: " + rs)
  b <= s.openDirBeneath("b")
  bs <= held(b)
  print("dir b: " + bs)
  now s.close()
  now d.close()
"#
    );
    let binary = build_native("search", &source);
    let root = fresh("search");
    tree(&root);
    let a = root.join("top/a");
    // Back to 0o755 on every exit from the test, a panic too, so the
    // folder can be removed.
    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o111)).unwrap();
    let _restore = Restore(a.clone());
    let privileged = std::fs::read_dir(&a).is_ok();
    let listed = if privileged { "ok" } else { "permission" };
    let got = output_of(at_root(&binary, &root), 30);
    assert_eq!(got, format!("search list: {listed}\nfile b/f: ok 66\ndir b: ok c,f,flink\n"));
}

/// How many `d` names deep `removed_dirs_go_when_a_test_panics` makes its
/// tree: past the 128 that a build host's clean refuses to remove.
#[cfg(target_os = "linux")]
const DEPTH: usize = 200;

/// The variable a `--test-clock-hook` build reads for `openBeneath`
/// (runtime/files.lsc, `beneathDotdotHook`): `1` skips our text check, so
/// a path with `..` reaches openat2 as it is; `2` also takes
/// RESOLVE_BENEATH out of the resolve word, the control.
#[cfg(target_os = "linux")]
const DOTDOT_HOOK: &str = "LSC_TEST_BENEATH_DOTDOT";

/// Half A's program: climbs out of the held directory with `..`, and once
/// with `..` that stays inside.
#[cfg(target_os = "linux")]
const CLIMB: &str = r#"fn main[fs, args, log]():
  root = rootOf()
  d <= fs.openDir(root + "/held")
  if d is IoError:
    print("openDir: " + d.message)
    return
  for p in ["x/../../away/theirs/f", "x/d/sub/../../../../away/theirs/f", "x/../x/d/sub/f"]:
    r <= d.openBeneath(p)
    shown <= read(r)
    print("file " + p + ": " + shown)
  w <= d.openDirBeneath("x/../../away")
  listed <= held(w)
  print("dir x/../../away: " + listed)
  now d.close()
"#;

/// Half B's program: holds `x`, waits for the test's swap, then opens
/// beneath on the swapped tree and walks one name at a time from the
/// held `x`.
#[cfg(target_os = "linux")]
const SWAPPED: &str = r#"// The one-name walk from `at` along `names`: one `openDir` per name,
// then `open("f")`.
fn walkedOn(at: DirHandle, names: List<str>, i: int) -> str:
  name = names.get(i) ?: ""
  if name == "":
    f <= at.open("f")
    now at.close()
    got <= read(f)
    return got
  next <= at.openDir(name)
  now at.close()
  if next is DirHandle:
    got <= walkedOn(next, names, i.add(1, saturate))
    return got
  "refused"

// Whether `path` came to be within 60 s.
fn waitFor[fs.read, clock](path: str) -> bool:
  let waited = 0
  while waited < 60000:
    got <= fs.info(path)
    if got is FileInfo: return true
    <= clock.sleepMs(1)
    now waited = waited.add(1, saturate)
  false

fn main[fs, args, log, clock]():
  root = rootOf()
  d <= fs.openDir(root + "/held")
  if d is IoError:
    print("openDir: " + d.message)
    return
  c <= d.openBeneath("x/../../away/theirs/f")
  climbed <= read(c)
  print("a plain build's climb: " + climbed)
  x <= d.openDir("x")
  if x is DirHandle:
    _ <= fs.writeText(root + "/at", "1")
    went <= waitFor(root + "/go")
    print("swapped: " + went.text())
    b <= d.openBeneath("x/d/sub/f")
    beneath <= read(b)
    print("beneath, on the swapped tree: " + beneath)
    walked <= walkedOn(x, ["d", "sub"], 0)
    print("the walk, on the swapped tree: " + walked)
  now d.close()
"#;

/// The rename for the folder import, on Linux, with no race. The held directory holds `x/d/sub/f` ("i");
/// `away/theirs/f` ("o") lies beside it, never beneath it, so reading "o" is reading outside the tree.
///
/// This is the only check of RESOLVE_BENEATH (the plain test above
/// refuses `..` and `/` before the kernel sees them), and the refusal is
/// the kernel's alone: `openBeneath` checks the path's text
/// (`namesChecked`), then makes one openat2 with RESOLVE_NO_XDEV,
/// RESOLVE_NO_SYMLINKS and RESOLVE_BENEATH, with no walk of its own and no
/// fallback. In fs/namei.c the bit acts at a jump to the root
/// (`nd_jump_root`), at a `..` step from the held directory
/// (`follow_dotdot`) and at the walk's end (`complete_walk`). A pause
/// before the call can't reach the last: the tree is then static for the
/// whole call, and a walk of plain names in a static tree ends beneath
/// the held directory. So the test has two halves:
///
/// 1. **The kernel's bit.** A `--test-clock-hook` build with
///    `LSC_TEST_BENEATH_DOTDOT` set to `1` skips the text check, so `..`
///    reaches openat2 with the production resolve word: two climbs out
///    and a directory's climb out are refused as `SandboxError` (EXDEV at
///    the `..` step from the held directory), and a `..` that stays
///    inside reads "i". Set to `2`, the same build also clears
///    RESOLVE_BENEATH alone, keeping NO_XDEV and NO_SYMLINKS: the same
///    climbs read "o" and list `away`, so the refusal is the bit's, not
///    a mount's or a link's. A build without the bit reads "o" in the
///    first run and fails. This proves the call carries the bit and the
///    kernel enforces it; the end check under a concurrent rename is the
///    kernel's code for the same bit (openat2(2); the kernel's own
///    selftests race it, tools/testing/selftests/openat2), which a test
///    here can't pause.
/// 2. **The swap.** A plain build holds `x`, then waits for the test,
///    which moves `held/x` out to `away/x` and puts `away/theirs` in as
///    its `d/sub`. The one-name walk from the held `x` then reads "o":
///    why `openBeneath` exists. `d.openBeneath("x/d/sub/f")` on the same
///    swapped tree resolves from the held directory at the call and finds
///    nothing ("not found"), never "o". The same plain build, run with
///    the hook's variable set to `2`, still refuses `..` as
///    `InvalidError`: only a hook build reads it.
///
/// Until Nov 26 2026 this test raced a renaming thread against a
/// 200-deep walk instead, and failed under load when the race missed; the deterministic halves replaced it.
#[cfg(target_os = "linux")]
#[test]
fn a_renamed_child_never_leads_out() {
    let root = fresh("race");
    let held = root.join("held");
    let away = root.join("away");
    std::fs::create_dir_all(held.join("x/d/sub")).unwrap();
    std::fs::create_dir_all(away.join("theirs")).unwrap();
    std::fs::write(held.join("x/d/sub/f"), "i").unwrap();
    std::fs::write(away.join("theirs/f"), "o").unwrap();

    // Half A: the kernel's bit, then the control without it.
    let climber = build_hooked("climb", &format!("{}{CLIMB}", kind_of!()));
    let climb = |value: &str| {
        let mut command = at_root(&climber, &root);
        command.env(DOTDOT_HOOK, value);
        output_of(command, 30)
    };
    let sandbox = "sandbox the path leaves the directory or crosses a mount point";
    assert_eq!(
        climb("1"),
        format!(
            "file x/../../away/theirs/f: {sandbox}\nfile x/d/sub/../../../../away/theirs/f: {sandbox}\n\
             file x/../x/d/sub/f: ok 69\ndir x/../../away: {sandbox}\n"
        ),
        "with RESOLVE_BENEATH, every climb out of the held directory is refused"
    );
    assert_eq!(
        climb("2"),
        "file x/../../away/theirs/f: ok 6f\nfile x/d/sub/../../../../away/theirs/f: ok 6f\n\
         file x/../x/d/sub/f: ok 69\ndir x/../../away: ok theirs\n",
        "the control: the same call without RESOLVE_BENEATH leads out"
    );

    // Half B: the swap, while the program holds `x`.
    let swapped = build_native("swapped", &format!("{}{SWAPPED}", kind_of!()));
    let mut command = at_root(&swapped, &root);
    command.env(DOTDOT_HOOK, "2");
    let mut paused =
        Holder { done: root.join("go"), thread: Some(std::thread::spawn(move || run_for(command, 90))) };
    let at = root.join("at");
    let started = std::time::Instant::now();
    while !at.exists() && started.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(at.exists(), "the program never reached its pause");
    std::fs::rename(held.join("x"), away.join("x")).unwrap();
    std::fs::rename(away.join("x/d/sub"), away.join("mine")).unwrap();
    std::fs::rename(away.join("theirs"), away.join("x/d/sub")).unwrap();
    let out = paused.finish();
    assert_eq!(text(&out.stderr), "", "standard error");
    assert_eq!(out.status.code(), Some(0), "exit status (signal {:?})", out.status.signal());
    assert_eq!(
        text(&out.stdout),
        "a plain build's climb: invalid not a path of names beneath the directory\nswapped: true\n\
         beneath, on the swapped tree: notFound not found\nthe walk, on the swapped tree: ok 6f\n"
    );
}

/// Whether a host that refuses unprivileged user namespaces fails
/// `a_bind_mount_beneath_is_a_crossing` instead of skipping it.
#[cfg(target_os = "linux")]
fn userns_required() -> bool {
    std::env::var_os("LSC_REQUIRE_USERNS").is_some_and(|v| v == "1")
}

/// The steps `with_bind_mount` takes in the child, in order, by name.
#[cfg(target_os = "linux")]
const BIND_STEPS: [&str; 5] = [
    "unshare(CLONE_NEWUSER | CLONE_NEWNS)",
    "write deny to /proc/self/setgroups",
    "write /proc/self/uid_map",
    "write /proc/self/gid_map",
    "mount(MS_BIND)",
];

/// `command` in a user and mount namespace of its own, made before it
/// starts: entering the new user namespace gives the child the right to
/// mount in its new mount namespace only; it maps its own user and group
/// to root there, then bind-mounts `source` on `target`. The mount goes
/// with the namespace, when its last process exits; nothing outside it
/// sees it. When one of `BIND_STEPS` fails, the child writes that step's
/// number (one byte, 1 to 5) to `report`, a descriptor the caller opened,
/// then fails the start with that step's error; -1 reports nothing.
#[cfg(target_os = "linux")]
fn with_bind_mount(mut command: Command, source: &Path, target: &Path, report: i32) -> Command {
    use std::ffi::{CString, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn unshare(flags: i32) -> i32;
        fn mount(
            source: *const c_char,
            target: *const c_char,
            kind: *const c_char,
            flags: u64,
            data: *const c_void,
        ) -> i32;
        fn open(path: *const c_char, flags: i32, ...) -> i32;
        fn write(fd: i32, bytes: *const c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
        fn getuid() -> u32;
        fn getgid() -> u32;
    }
    // Everything the child uses is made here, before the fork.
    let (uid, gid) = unsafe { (getuid(), getgid()) };
    let files = [
        (CString::new("/proc/self/setgroups").unwrap(), b"deny".to_vec()),
        (CString::new("/proc/self/uid_map").unwrap(), format!("0 {uid} 1").into_bytes()),
        (CString::new("/proc/self/gid_map").unwrap(), format!("0 {gid} 1").into_bytes()),
    ];
    let source = CString::new(source.as_os_str().as_bytes()).unwrap();
    let target = CString::new(target.as_os_str().as_bytes()).unwrap();
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // only system calls, on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            // Step `step` failed with `error`: say which, then fail the start.
            let failed = |step: u8, error: std::io::Error| {
                if report >= 0 {
                    write(report, [step].as_ptr().cast::<c_void>(), 1);
                }
                Err(error)
            };
            // CLONE_NEWUSER (0x10000000) | CLONE_NEWNS (0x00020000).
            if unshare(0x1000_0000 | 0x0002_0000) != 0 {
                return failed(1, std::io::Error::last_os_error());
            }
            for (i, (path, bytes)) in files.iter().enumerate() {
                let step = 2 + i as u8;
                // O_WRONLY (1).
                let fd = open(path.as_ptr(), 1);
                if fd < 0 {
                    return failed(step, std::io::Error::last_os_error());
                }
                let wrote = write(fd, bytes.as_ptr().cast::<c_void>(), bytes.len());
                let error = std::io::Error::last_os_error();
                close(fd);
                if wrote != bytes.len() as isize {
                    return failed(step, error);
                }
            }
            // MS_BIND (4096).
            if mount(source.as_ptr(), target.as_ptr(), std::ptr::null(), 4096, std::ptr::null()) != 0 {
                return failed(5, std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// Starts `/bin/true` under `with_bind_mount`'s setup, with `report` as the
/// child's step report (a file at `report_path`): None when it ran and
/// exited 0, else what failed. A step the child reported is named with
/// its error; with no report, the start's error is given without naming a
/// step, since a report the child could not write (a full disk, a
/// descriptor not open for writing) says nothing about which step failed.
#[cfg(target_os = "linux")]
fn bind_probe_failed(
    source: &Path,
    target: &Path,
    report: &std::fs::File,
    report_path: &Path,
) -> Option<String> {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    let probe = with_bind_mount(Command::new("/bin/true"), source, target, report.as_raw_fd())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let mut said = Vec::new();
    std::fs::File::open(report_path).unwrap().read_to_end(&mut said).unwrap();
    match (probe, said.first()) {
        (Err(e), Some(&step)) if (1..=5).contains(&step) => {
            Some(format!("step {step} of 5, {}: {e}", BIND_STEPS[usize::from(step) - 1]))
        }
        (Err(e), _) => Some(format!("starting /bin/true failed without a setup-step report: {e}")),
        (Ok(status), _) if !status.success() => Some(format!("/bin/true: {status}")),
        (Ok(_), _) => None,
    }
}

/// Linux: when the child cannot write its step report, the probe keeps
/// the setup step's own error and names no step. The mount's source is
/// missing, so a step always fails: the mount (ENOENT) where the host
/// allows the namespaces, an earlier step where it does not. The same
/// probe runs twice: once with a report open for writing, which names the
/// step, then with a second, empty report file opened read-only, so the
/// child's write of its report fails (EBADF); the start's error must be
/// the same errno, the message must name no step, and the second file
/// must stay empty.
#[cfg(target_os = "linux")]
#[test]
fn a_lost_step_report_keeps_the_setup_error() {
    let root = fresh("bind-report");
    std::fs::create_dir_all(root.join("m")).unwrap();
    let missing = root.join("missing");
    let report_path = root.join("step");
    let writable = std::fs::File::create(&report_path).unwrap();
    let named = bind_probe_failed(&missing, &root.join("m"), &writable, &report_path)
        .expect("a probe whose mount source is missing fails");
    drop(writable);
    assert!(named.starts_with("step "), "a written report names its step: {named}");
    let errno = |said: &str| said.rsplit_once("(os error ").map(|(_, n)| n.trim_end_matches(')').to_string());
    let lost_path = root.join("lost");
    std::fs::write(&lost_path, "").unwrap();
    let read_only = std::fs::File::open(&lost_path).unwrap();
    let lost = bind_probe_failed(&missing, &root.join("m"), &read_only, &lost_path)
        .expect("the same probe fails again");
    assert!(
        lost.starts_with("starting /bin/true failed without a setup-step report: "),
        "a lost report names no step: {lost}"
    );
    assert_eq!(errno(&lost), errno(&named), "the start keeps the step's own error: {lost} / {named}");
    assert_eq!(std::fs::read(&lost_path).unwrap(), b"", "nothing was written to the read-only report");
}

/// Linux: a bind mount beneath the held directory is a mount crossing, so `d.openBeneath` and
/// `d.openDirBeneath` of a path through it are refused as `SandboxError` (RESOLVE_NO_XDEV refuses any mount
/// crossing, a bind mount of the same file system too), while a plain `fs.open` of the same path reads the
/// file outside the tree. The bind mount needs a user and mount namespace (`with_bind_mount`). `/bin/true`
/// starts first under the same setup; where that start fails, as where the host refuses unprivileged user
/// namespaces (`kernel.apparmor_restrict_unprivileged_userns`, `user.max_user_namespaces` = 0, or a
/// sandbox's own filter), the test prints on standard error the reported setup step and error, or reports
/// the start error without identifying a setup step, and passes, unless `LSC_REQUIRE_USERNS=1` makes it
/// fail (`bind_probe_failed`). A failure to start the test's own program afterwards fails the test. On Nov
/// 16 2026 every PR host asked (three PR hosts and two build hosts) set
/// `kernel.apparmor_restrict_unprivileged_userns` to 1, so the test skips there; it was run, and skipped,
/// on a PR host.
#[cfg(target_os = "linux")]
#[test]
fn a_bind_mount_beneath_is_a_crossing() {
    let root = fresh("bind");
    let (top, out) = (root.join("top"), root.join("out"));
    std::fs::create_dir_all(top.join("m")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(top.join("g"), "g").unwrap();
    std::fs::write(out.join("secret"), "s").unwrap();
    let report = std::fs::File::create(root.join("step")).unwrap();
    if let Some(why) = bind_probe_failed(&out, &top.join("m"), &report, &root.join("step")) {
        assert!(
            !userns_required(),
            "no bind mount in a user namespace here: {why}; LSC_REQUIRE_USERNS=1 is set"
        );
        eprintln!(
            "a_bind_mount_beneath_is_a_crossing: skipped: needs user namespaces; PR hosts refuse them (no bind mount in a user namespace here: {why})"
        );
        return;
    }
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  top = rootOf() + "/top"
  d <= fs.openDir(top)
  if d is IoError:
    print("openDir: " + d.message)
    return
  r <= d.openBeneath("m/secret")
  rs <= read(r)
  print("file m/secret: " + rs)
  s <= d.openDirBeneath("m")
  ss <= held(s)
  print("dir m: " + ss)
  g <= d.openBeneath("g")
  gs <= read(g)
  print("file g: " + gs)
  now d.close()
  plain <= fs.open(top + "/m/secret")
  ps <= read(plain)
  print("fs.open m/secret: " + ps)
"#
    );
    let binary = build_native("bind", &source);
    let got = output_of(with_bind_mount(at_root(&binary, &root), &out, &top.join("m"), -1), 30);
    let crossing = "sandbox the path leaves the directory or crosses a mount point";
    assert_eq!(
        got,
        format!("file m/secret: {crossing}\ndir m: {crossing}\nfile g: ok 67\nfs.open m/secret: ok 73\n")
    );
}

/// `RemovedDirs` (tests/support/removed_dirs.rs) removes what a test added
/// when the test panics before its `check`: here a tree more than 128
/// directories deep that holds names that are not UTF-8, the two kinds of
/// tree found left behind, and a second directory added after it.
#[cfg(target_os = "linux")]
#[test]
fn removed_dirs_go_when_a_test_panics() {
    use std::os::unix::ffi::OsStrExt;
    let root = fresh("removed");
    let other = fresh("removed-other");
    // A fallback, kept to the end: if the setup below fails (ENOSPC, say)
    // or the value under test removes nothing, the deep tree still goes
    // when this test ends, after the asserts have judged that value.
    let fallback = removed_dirs::RemovedDirs::default();
    fallback.add(&root);
    fallback.add(&other);
    let deep = root.join(vec!["d"; DEPTH].join("/"));
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "").unwrap();
    std::fs::write(root.join(std::ffi::OsStr::from_bytes(b"top\xfe")), "").unwrap();
    let caught = std::panic::catch_unwind(|| {
        let removed = removed_dirs::RemovedDirs::default();
        removed.add(&root);
        removed.add(&other);
        panic!("a test that fails before its check");
    });
    assert!(caught.is_err(), "the closure panics");
    assert!(std::fs::symlink_metadata(&root).is_err(), "{} is still there", root.display());
    assert!(std::fs::symlink_metadata(&other).is_err(), "{} is still there", other.display());
}

/// `RemovedDirs::check` tries every directory it was given, even after a
/// removal fails, then fails the test naming each that failed: here a
/// path that is not there (`remove_dir_all` gives NotFound), then a real
/// directory, which must still go.
#[cfg(target_os = "linux")]
#[test]
fn removed_dirs_check_tries_each_and_names_what_failed() {
    let gone = fresh("check-gone");
    let real = fresh("check-real");
    // A fallback, kept to the end, as in `removed_dirs_go_when_a_test_panics`.
    let fallback = removed_dirs::RemovedDirs::default();
    fallback.add(&gone);
    fallback.add(&real);
    std::fs::remove_dir(&gone).unwrap();
    std::fs::write(real.join("f"), "f").unwrap();
    let caught = std::panic::catch_unwind(|| {
        let removed = removed_dirs::RemovedDirs::default();
        removed.add(&gone);
        removed.add(&real);
        removed.check();
    });
    let message = match caught {
        Ok(()) => panic!("check passed with a removal that failed"),
        Err(payload) => payload.downcast::<String>().map(|m| *m).unwrap_or_default(),
    };
    assert!(message.contains(&gone.display().to_string()), "the panic names the first path: {message}");
    assert!(std::fs::symlink_metadata(&real).is_err(), "{} is still there", real.display());
}

/// The system call number of fstat(2): 5 on x86_64, 80 on arm64.
#[cfg(target_os = "linux")]
fn fstat_call() -> u32 {
    syscall_numbers::fstat()
}

/// Read the descriptor of the first `openBeneath("a/b/f")` from strace's
/// openat2 log by its relative path "a/b/f"; `fs.list` can also produce
/// openat2 calls with absolute paths, and a split call's result is on its
/// PID's resumed line.
#[cfg(target_os = "linux")]
fn beneath_descriptor(log: &str) -> u32 {
    let mut lines = log.lines();
    while let Some(line) = lines.next() {
        if !(line.contains("openat2(") && line.contains("\"a/b/f\"")) {
            continue;
        }
        let pid = format!("{} ", line.split_whitespace().next().unwrap_or(""));
        let done = if line.contains("<unfinished ...>") {
            lines.find(|l| l.starts_with(&pid) && l.contains("openat2 resumed")).expect("its resumed line")
        } else {
            line
        };
        return done.rsplit("= ").next().unwrap().trim().parse().expect("openat2's descriptor");
    }
    panic!("no openat2 of a/b/f in:\n{log}");
}

/// `command` under a seccomp filter that fails fstat(2) of descriptor
/// `fd` alone with EIO, before it runs, and runs every other call.
#[cfg(target_os = "linux")]
fn fstat_fails_on(command: Command, fd: u32) -> Command {
    seccomp_filter::under_filter(
        command,
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, fstat_call()),
            // fstat's first argument, the descriptor: its low word.
            (0x20, 0, 0, 16),
            (0x15, 0, 1, fd),
            (0x06, 0, 0, 0x0005_0000 | 5),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    )
}

/// Linux: a kernel without openat2 (before 5.6, ENOSYS) is an `UnsupportedError` naming the kernel, never a
/// weaker walk; EAGAIN can arise from a conflicting file lease under O_NONBLOCK even for a fixed path of
/// names (`a_leased_file_is_eagain_on_a_stable_path`). It is retried up to 16 times, then reported as
/// OtherIoError; EINTR retries are separate (the filter fails every call, so an unbounded retry would never
/// end); EXDEV is the rule's refusal. A filter that fails openat2 with EPERM, as container profiles that
/// predate it do, fails the probe too, an openat2 of `size` 0 that the kernel itself refuses with EINVAL,
/// so it is an `UnsupportedError` naming the filter, not `permission denied` for the path.
#[cfg(target_os = "linux")]
#[test]
fn openat2_failures_are_loud() {
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  r <= d.openBeneath("a/b/f")
  rs <= read(r)
  print("file: " + rs)
  s <= d.openDirBeneath("a/b")
  ss <= held(s)
  print("dir: " + ss)
  one <= d.open("g")
  os <= read(one)
  print("a one-name open still works: " + os)
  now d.close()
"#
    );
    let binary = build_native("openat2-fails", &source);
    for (errno, message) in [
        (38, "unsupported openBeneath needs openat2: Linux 5.6 or later, not macOS"),
        (11, "other openat2 exhausted its EAGAIN retries"),
        (18, "sandbox the path leaves the directory or crosses a mount point"),
        (1, "unsupported openat2 is refused by this process's seccomp filter"),
    ] {
        let root = fresh(&format!("openat2-{errno}"));
        tree(&root);
        let got = output_of(seccomp_filter::openat2_fails(at_root(&binary, &root), errno), 30);
        assert_eq!(
            got,
            format!("file: {message}\ndir: {message}\na one-name open still works: ok 67\n"),
            "errno {errno}"
        );
    }
}

/// Linux: an EPERM on openat2 that the probe does not repeat stays `permission denied`. The filter fails
/// only openat2 calls whose `size` (the fourth argument) is 24, the open's own, with EPERM, as a security
/// module or a FUSE file system can fail the open itself, and lets the probe's `size` 0 through to the
/// kernel, which refuses it with EINVAL. Under strace, where it is usable, the log shows the probe ran for
/// both calls.
#[cfg(target_os = "linux")]
#[test]
fn an_eperm_the_probe_does_not_repeat_stays_permission_denied() {
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is IoError:
    print("openDir: " + d.message)
    return
  r <= d.openBeneath("a/b/f")
  rs <= read(r)
  print("file: " + rs)
  s <= d.openDirBeneath("a/b")
  ss <= held(s)
  print("dir: " + ss)
  one <= d.open("g")
  os <= read(one)
  print("a one-name open still works: " + os)
  now d.close()
"#
    );
    let binary = build_native("eperm-not-seccomp", &source);
    // openat2 of size 24 alone fails with EPERM; every other call runs.
    let only_the_open = || {
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, seccomp_filter::OPENAT2),
            // openat2's fourth argument, the size: its low word.
            (0x20, 0, 0, 40),
            (0x15, 0, 1, 24),
            (0x06, 0, 0, 0x0005_0000 | 1),
            (0x06, 0, 0, 0x7fff_0000),
        ]
    };
    let denied = "permission permission denied";
    let want = format!("file: {denied}\ndir: {denied}\na one-name open still works: ok 67\n");
    let root = fresh("eperm-not-seccomp");
    tree(&root);
    let got = output_of(seccomp_filter::under_filter(at_root(&binary, &root), only_the_open()), 30);
    assert_eq!(got, want);
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "for the probe's EINVAL")
    else {
        eprintln!("skipped the strace half: no usable strace");
        return;
    };
    let log = root.join("strace.log");
    let mut command = Command::new(&strace);
    command
        .args(["-qq", "-f", "-e", "trace=openat2", "-o"])
        .arg(&log)
        .arg(&binary)
        .arg(&root)
        .current_dir(&root);
    let got = output_of(seccomp_filter::under_filter(command, only_the_open()), 60);
    assert_eq!(got, want, "under strace");
    let log = std::fs::read_to_string(&log).unwrap();
    let probes = log.lines().filter(|l| l.contains("openat2") && l.contains("= -1 EINVAL")).count();
    assert_eq!(probes, 2, "one probe, refused with EINVAL, for each of the two opens:\n{log}");
}

/// The checker: each takes one path, waits, and is a `FileHandle` or a
/// `DirHandle`; the node target refuses both with a clear message, since
/// node has no openat.
#[test]
fn the_checker_and_node_hold_the_rules() {
    let dir = fresh("checker");
    let check = |name: &str, body: &str| -> String {
        let src = dir.join(format!("{name}.lsc"));
        std::fs::write(&src, body).unwrap();
        let out = lsc(&["check", src.to_str().unwrap()]);
        text(&out.stderr) + &text(&out.stdout)
    };
    let good = "fn first(d: DirHandle) -> FileHandle | IoError:\n  f <= d.openBeneath(\"a/b\")\n  f\n\n\
fn second(d: DirHandle) -> DirHandle | IoError:\n  s <= d.openDirBeneath(\"a/b\")\n  s\n\nfn main():\n  pass\n";
    let said = check("good", good);
    assert!(!said.contains("error"), "{said}");
    let said = check(
        "arity",
        "fn f(d: DirHandle) -> FileHandle | IoError:\n  f <= d.openBeneath(\"a\", \"b\")\n  f\n\nfn main():\n  pass\n",
    );
    assert!(said.contains("`openBeneath` takes 1 arguments, found 2"), "{said}");
    let said =
        check("unwaited", "fn f(d: DirHandle):\n  x = d.openDirBeneath(\"a\")\n\nfn main():\n  pass\n");
    assert!(said.contains("waits for I/O"), "{said}");
    let src = dir.join("node.lsc");
    std::fs::write(&src, good).unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        src.to_str().unwrap(),
        "-o",
        dir.join("node.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "the node build should fail");
    let said = text(&out.stderr);
    assert!(said.contains("`d.openBeneath` is native only: node has no openat"), "{said}");
}

/// `openBeneath` and `openDirBeneath` are built-in method names, so a
/// program's own method of either name, called with a defaulted
/// parameter left out, no longer compiles; written with its label, the
/// argument compiles (docs/upgrading/next/dir-open-beneath-method-names.md).
#[test]
fn own_methods_of_the_new_names_need_their_defaults_written() {
    let dir = fresh("own-methods");
    for name in ["openBeneath", "openDirBeneath"] {
        let check = |file: &str, call: &str| -> Output {
            let src = dir.join(file);
            let body = format!(
                "struct Shelf:\n  base: str\n\n  fn {name}(self, name: str = \"x\") -> str:\n    \
self.base + name\n\nfn shelved(r: Shelf) -> str:\n  r.{name}({call})\n\nfn main():\n  pass\n"
            );
            std::fs::write(&src, body).unwrap();
            lsc(&["check", src.to_str().unwrap()])
        };
        let out = check(&format!("{name}-left-out.lsc"), "");
        let said = text(&out.stderr);
        assert!(!out.status.success(), "an own {name} with a default left out checks");
        assert!(
            said.contains(&format!("`.{name}` leaves out `name`, whose default this call cannot get")),
            "{said}"
        );
        let out = check(&format!("{name}-written.lsc"), "name: \"x\"");
        assert!(out.status.success(), "an own {name} with its argument written: {}", text(&out.stderr));
    }
}

/// Both methods cross-build for Apple Silicon macOS, whose refusal our CI never runs, and for arm64
/// Linux, so each target's own code compiles on every run.
#[test]
fn both_cross_build_for_macos_and_arm64_linux() {
    let dir = fresh("cross");
    let src = dir.join("cross.lsc");
    let source = format!(
        "{HELPERS}{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf())
  if d is DirHandle:
    f <= d.openBeneath("a/b/f")
    shown <= read(f)
    print(shown)
    s <= d.openDirBeneath("a/b")
    names <= held(s)
    print(names)
    now d.close()
"#
    );
    std::fs::write(&src, source).unwrap();
    for target in ["arm64-macos", "arm64-linux"] {
        let out_path = dir.join(format!("cross-{target}"));
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            target,
            src.to_str().unwrap(),
            "-o",
            out_path.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "{target}: {}", text(&out.stderr));
        assert!(out_path.is_file(), "{target}: no program");
    }
}

/// Linux: EAGAIN is retried 16 times, then the call fails: strace injects
/// EAGAIN into every openat2 and counts them, for a file and a directory.
/// No EINTR comes here, so each open makes 17 calls; EINTR retries are
/// separate and not counted against the 16.
#[cfg(target_os = "linux")]
#[test]
fn eagain_is_tried_seventeen_times() {
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "for the EAGAIN count") else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is DirHandle:
    r <= d.openBeneath("a/b/f")
    rs <= read(r)
    print("file: " + rs)
    s <= d.openDirBeneath("a/b")
    ss <= held(s)
    print("dir: " + ss)
    now d.close()
"#
    );
    let binary = build_native("eagain", &source);
    let root = fresh("eagain");
    tree(&root);
    let log = root.join("strace.log");
    let mut command = Command::new(&strace);
    command
        .args(["-qq", "-f", "-e", "trace=openat2", "-e", "inject=openat2:error=EAGAIN", "-o"])
        .arg(&log)
        .arg(&binary)
        .arg(&root)
        .current_dir(&root);
    let got = output_of(command, 60);
    let again = "other openat2 exhausted its EAGAIN retries";
    assert_eq!(got, format!("file: {again}\ndir: {again}\n"));
    let calls = std::fs::read_to_string(&log).unwrap().lines().filter(|l| l.contains("openat2(")).count();
    assert_eq!(calls, 34, "17 openat2 calls for each of the two opens");
}

/// Linux: a regular file under another process's write lease is EAGAIN
/// (EWOULDBLOCK) to an open with O_NONBLOCK, on a path of names that never
/// changes (open(2)): `openBeneath` retries 16 times, then reports
/// `openat2 exhausted its EAGAIN retries`, and once the lease is gone the
/// same path opens. This test holds the lease (F_WRLCK on top/a/b/f, which
/// it made), with the lease-break signal set to SIGURG, ignored by
/// default, so the break the program's open starts never ends the test.
#[cfg(target_os = "linux")]
#[test]
fn a_leased_file_is_eagain_on_a_stable_path() {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_SETLEASE: i32 = 1024;
    const F_SETSIG: i32 = 10;
    const F_WRLCK: i32 = 1;
    const SIGURG: i32 = 23;
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is DirHandle:
    r <= d.openBeneath("a/b/f")
    rs <= read(r)
    print("file: " + rs)
    now d.close()
"#
    );
    let binary = build_native("lease", &source);
    let root = fresh("lease");
    tree(&root);
    let file = std::fs::OpenOptions::new().read(true).write(true).open(root.join("top/a/b/f")).unwrap();
    let fd = file.as_raw_fd();
    // SAFETY: fcntl on a descriptor this test holds open, with int arguments.
    let signal = unsafe { fcntl(fd, F_SETSIG, SIGURG) };
    assert_eq!(signal, 0, "F_SETSIG: {}", std::io::Error::last_os_error());
    // SAFETY: as above.
    if unsafe { fcntl(fd, F_SETLEASE, F_WRLCK) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(22) {
            eprintln!("skipped: this file system takes no lease ({error})");
            return;
        }
        panic!("F_SETLEASE: {error}");
    }
    assert_eq!(output_of(at_root(&binary, &root), 30), "file: other openat2 exhausted its EAGAIN retries\n");
    drop(file);
    assert_eq!(output_of(at_root(&binary, &root), 30), "file: ok 66\n", "after the lease");
}

/// macOS has no open that stays beneath a directory under a concurrent
/// rename, so both are an `UnsupportedError`, after the handle's and the
/// path's own checks.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn macos_refuses_both() {
    let source = format!(
        "{}{}",
        kind_of!(),
        r#"fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is DirHandle:
    r <= d.openBeneath("a/b/f")
    rs <= read(r)
    print("file: " + rs)
    s <= d.openDirBeneath("a/b")
    ss <= held(s)
    print("dir: " + ss)
    bad <= d.openBeneath("../out/secret")
    bs <= read(bad)
    print("dot-dot: " + bs)
    now d.close()
    late <= d.openBeneath("g")
    ls <= read(late)
    print("after close: " + ls)
"#
    );
    let binary = build_native("macos", &source);
    let root = fresh("macos");
    tree(&root);
    let got = output_of(at_root(&binary, &root), 30);
    let no = "unsupported openBeneath needs openat2: Linux 5.6 or later, not macOS";
    assert_eq!(
        got,
        format!(
            "file: {no}\ndir: {no}\ndot-dot: invalid not a path of names beneath the directory\n\
             after close: closed the directory handle is closed\n"
        )
    );
}

/// Linux: when the fstat after a successful openat2 fails (EIO here), the
/// descriptor, which has no device and inode, is held back while this
/// process holds a lock on any file and closed at once otherwise, so a
/// POSIX lock it holds on the same file through another handle survives. The holder locks the file
/// through `fs.open`, then `openBeneath`s the same file while a seccomp
/// filter fails fstat of the new descriptor alone; another process must
/// still find the file locked. A first run under strace finds the new
/// descriptor's number, which the second run gets again. After the
/// unlock the held-back descriptor closes, so the next `openBeneath` gets
/// that number again and fails the same way (with it still open, the open
/// would get another number and succeed).
#[cfg(target_os = "linux")]
#[test]
fn a_failed_fstat_keeps_the_lock() {
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "for the descriptor's number")
    else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let holder = build_native(
        "fstat-holder",
        &format!(
            "{}{}",
            kind_of!(),
            r#"fn main[fs, args, log, clock]():
  root = rootOf()
  h <= fs.open(root + "/top/a/b/f", write: true)
  if h is IoError:
    print("open: " + h.message)
    return
  if h is FileHandle:
    got <= h.lock(0, 1, shared: false)
    if got:
      | is IoError: print("lock: " + got.message)
      | else: print("locked: " + got.text())
    d <= fs.openDir(root + "/top")
    if d is DirHandle:
      r <= d.openBeneath("a/b/f")
      rs <= read(r)
      print("beneath: " + rs)
    _ <= fs.writeText(root + "/ready", "1")
    started = clock.monoMs()
    let finished = false
    while not finished and clock.monoMs() - started < 30000:
      i <= fs.info(root + "/done")
      if i is FileInfo:
        now finished = true
      else:
        <= clock.sleepMs(10)
    // The held-back descriptor closes when the last lock goes: the next
    // open gets its number again, whose fstat the filter fails.
    _ <= h.unlock(0, 1)
    if d is DirHandle:
      again <= d.openBeneath("a/b/f")
      ags <= read(again)
      print("after the unlock: " + ags)
    now h.close()
"#
        ),
    );
    let taker = build_native(
        "fstat-taker",
        &format!(
            "{}{}",
            kind_of!(),
            r#"fn main[fs, args, log]():
  h <= fs.open(rootOf() + "/top/a/b/f", write: true)
  if h is FileHandle:
    got <= h.lock(0, 1, shared: false)
    if got:
      | is IoError: print("lock: " + got.message)
      | else: print("taken: " + got.text())
    now h.close()
"#
        ),
    );
    // The first run, with nothing failing and `done` already there: the
    // descriptor openat2 gives.
    let first = fresh("fstat-first");
    tree(&first);
    std::fs::write(first.join("done"), "1").unwrap();
    let log = first.join("strace.log");
    let mut traced = Command::new(&strace);
    traced
        .args(["-qq", "-f", "-e", "trace=openat2", "-o"])
        .arg(&log)
        .arg(&holder)
        .arg(&first)
        .current_dir(&first);
    assert_eq!(output_of(traced, 60), "locked: true\nbeneath: ok 66\nafter the unlock: ok 66\n");
    let traced_log = std::fs::read_to_string(&log).unwrap();
    let fd = beneath_descriptor(&traced_log);
    // The second run: fstat of that descriptor fails, and the lock must
    // hold while the holder waits.
    let root = fresh("fstat-second");
    tree(&root);
    let mut held = Holder {
        done: root.join("done"),
        thread: Some({
            let command = fstat_fails_on(at_root(&holder, &root), fd);
            std::thread::spawn(move || run_for(command, 60))
        }),
    };
    let ready = root.join("ready");
    let started = std::time::Instant::now();
    while !ready.exists() && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let taken =
        if ready.exists() { output_of(at_root(&taker, &root), 30) } else { "not ready\n".to_string() };
    let out = held.finish();
    assert_eq!(text(&out.stderr), "", "the holder's standard error");
    assert_eq!(out.status.code(), Some(0), "the holder's exit status (signal {:?})", out.status.signal());
    assert_eq!(
        text(&out.stdout),
        "locked: true\nbeneath: other I/O failed: input/output error (EIO)\n\
after the unlock: other I/O failed: input/output error (EIO)\n",
        "fd {fd}"
    );
    assert_eq!(taken, "taken: false\n", "another process took the lock the holder holds");
}

/// Linux: a descriptor held back because its fstat failed stays open
/// while any file is locked, not only until the lock on some file goes
/// (runtime/io.lsc, `lockCount`: the held-back list drains only when no
/// locked file is left). The holder locks A (top/a/b/f) and B (top/g),
/// `openBeneath`s A while a seccomp filter fails fstat of the new
/// descriptor, then unlocks B: another process must still find A locked,
/// and the next open of A gets another number (the held descriptor is
/// still open), so it succeeds. After A's unlock the held descriptors
/// close, so the next open gets the failing number again. A first run
/// under strace finds that number.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_fstat_keeps_the_lock_when_another_file_unlocks() {
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "for the descriptor's number")
    else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let holder = build_native(
        "two-file-holder",
        &format!(
            "{}{}",
            kind_of!(),
            r#"fn main[fs, args, log, clock]():
  root = rootOf()
  a <= fs.open(root + "/top/a/b/f", write: true)
  b <= fs.open(root + "/top/g", write: true)
  if a is FileHandle:
    if b is FileHandle:
      gotA <= a.lock(0, 1, shared: false)
      if gotA:
        | is IoError: print("lock a: " + gotA.message)
        | else: print("locked a: " + gotA.text())
      gotB <= b.lock(0, 1, shared: false)
      if gotB:
        | is IoError: print("lock b: " + gotB.message)
        | else: print("locked b: " + gotB.text())
      d <= fs.openDir(root + "/top")
      if d is DirHandle:
        r <= d.openBeneath("a/b/f")
        rs <= read(r)
        print("beneath: " + rs)
        // B's last lock goes while A's stays: the held descriptor must
        // stay open, so A keeps its lock and this open gets another
        // number, whose fstat the filter lets through.
        _ <= b.unlock(0, 1)
        again <= d.openBeneath("a/b/f")
        ags <= read(again)
        print("after b's unlock: " + ags)
        _ <= fs.writeText(root + "/ready", "1")
        started = clock.monoMs()
        let finished = false
        while not finished and clock.monoMs() - started < 30000:
          i <= fs.info(root + "/done")
          if i is FileInfo:
            now finished = true
          else:
            <= clock.sleepMs(10)
        // The last lock goes: the held descriptors close, so the next
        // open gets the failing number again.
        _ <= a.unlock(0, 1)
        last <= d.openBeneath("a/b/f")
        ls <= read(last)
        print("after a's unlock: " + ls)
        now d.close()
      now b.close()
    now a.close()
"#
        ),
    );
    let taker = build_native(
        "two-file-taker",
        &format!(
            "{}{}",
            kind_of!(),
            r#"fn main[fs, args, log]():
  h <= fs.open(rootOf() + "/top/a/b/f", write: true)
  if h is FileHandle:
    got <= h.lock(0, 1, shared: false)
    if got:
      | is IoError: print("lock: " + got.message)
      | else: print("taken: " + got.text())
    now h.close()
"#
        ),
    );
    let first = fresh("two-file-first");
    tree(&first);
    std::fs::write(first.join("done"), "1").unwrap();
    let log = first.join("strace.log");
    let mut traced = Command::new(&strace);
    traced
        .args(["-qq", "-f", "-e", "trace=openat2", "-o"])
        .arg(&log)
        .arg(&holder)
        .arg(&first)
        .current_dir(&first);
    assert_eq!(
        output_of(traced, 60),
        "locked a: true\nlocked b: true\nbeneath: ok 66\nafter b's unlock: ok 66\nafter a's unlock: ok 66\n"
    );
    let traced_log = std::fs::read_to_string(&log).unwrap();
    let fd = beneath_descriptor(&traced_log);
    let root = fresh("two-file-second");
    tree(&root);
    let mut held = Holder {
        done: root.join("done"),
        thread: Some({
            let command = fstat_fails_on(at_root(&holder, &root), fd);
            std::thread::spawn(move || run_for(command, 60))
        }),
    };
    let ready = root.join("ready");
    let started = std::time::Instant::now();
    while !ready.exists() && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let taken =
        if ready.exists() { output_of(at_root(&taker, &root), 30) } else { "not ready\n".to_string() };
    let out = held.finish();
    assert_eq!(text(&out.stderr), "", "the holder's standard error");
    assert_eq!(out.status.code(), Some(0), "the holder's exit status (signal {:?})", out.status.signal());
    assert_eq!(
        text(&out.stdout),
        "locked a: true\nlocked b: true\nbeneath: other I/O failed: input/output error (EIO)\n\
after b's unlock: ok 66\nafter a's unlock: other I/O failed: input/output error (EIO)\n",
        "fd {fd}"
    );
    assert_eq!(taken, "taken: false\n", "another process took A's lock after B's unlock");
}

/// Linux: with no lock held anywhere in the process, a descriptor whose
/// fstat failed is closed at once, so failures leak nothing. A first run
/// under strace finds the descriptor openat2 gives; then a seccomp filter
/// fails fstat of that number on each of 20 tries. Each try gets the same
/// number again only if the last one was closed, so all 20 fail, and the
/// count of open descriptors (/proc/self/fd) is the same after as before.
#[cfg(target_os = "linux")]
#[test]
fn failed_fstats_leak_no_descriptor() {
    let Some(strace) = strace_tool::usable(&["-qq", "-f", "-e", "trace=none"], "for the descriptor's number")
    else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let binary = build_native(
        "fstat-no-lock",
        &format!(
            "{}{}",
            kind_of!(),
            r#"fn openCount[fs]() -> int:
  names <= fs.list("/proc/self/fd")
  if names:
    | is IoError: -1
    | else: names.length()

fn main[fs, args, log]():
  d <= fs.openDir(rootOf() + "/top")
  if d is DirHandle:
    before <= openCount()
    let failed = 0
    let i = 0
    while i < 20:
      now i = i.add(1, saturate)
      r <= d.openBeneath("a/b/f")
      if r is OtherIoError: now failed = failed.add(1, saturate)
      if r is FileHandle: now r.close()
    after <= openCount()
    print("counted: " + (before >= 0 and after >= 0).text())
    print("failed: " + failed.text())
    print("descriptors grew: " + (after > before).text())
    now d.close()
"#
        ),
    );
    let first = fresh("fstat-no-lock-first");
    tree(&first);
    let log = first.join("strace.log");
    let mut traced = Command::new(&strace);
    traced
        .args(["-qq", "-f", "-e", "trace=openat2", "-o"])
        .arg(&log)
        .arg(&binary)
        .arg(&first)
        .current_dir(&first);
    assert_eq!(output_of(traced, 60), "counted: true\nfailed: 0\ndescriptors grew: false\n");
    let traced_log = std::fs::read_to_string(&log).unwrap();
    let fd = beneath_descriptor(&traced_log);
    let root = fresh("fstat-no-lock");
    tree(&root);
    let got = output_of(fstat_fails_on(at_root(&binary, &root), fd), 60);
    assert_eq!(got, "counted: true\nfailed: 20\ndescriptors grew: false\n", "fd {fd}");
}
