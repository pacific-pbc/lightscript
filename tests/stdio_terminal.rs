//! S1-15: `s.isTerminal()`, `x <= stdio.readSecret(prompt)` and
//! `log.debug(x)` (docs/reference.md, "Capabilities" and "Handles").
//!
//! Each program runs natively and, where `node` is on PATH, on node. A
//! secret needs a terminal, so this test opens a pty: the program's
//! standard input is its slave side, and standard output and error are
//! pipes. It runs in a process group of its own, so the signal that ^C
//! sends reaches only it. It leads no session, so it cannot take the pty as
//! its controlling terminal: macOS revokes a session leader's terminal when
//! it exits, and node took the pty that way, and the test reads the
//! settings after the program is gone.
//!
//! The test types on the master side once the prompt is on standard error,
//! which the program writes after echo is off. What the master reads back
//! is the terminal's echo, which must not hold the secret. The test holds a
//! slave descriptor of its own, which reads the terminal's settings while
//! the program reads and once it is gone: echo and canonical input are off
//! while it reads, and every setting is as it was after, also when ^C or ^\
//! ends the program.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[path = "support/lsc2.rs"]
mod shared_lsc2;
#[cfg(target_os = "linux")]
mod signal_thread;

use std::ffi::{CStr, c_char, c_int, c_void};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname(fd: c_int) -> *const c_char;
    fn tcgetattr(fd: c_int, termios: *mut c_void) -> c_int;
    fn poll(fds: *mut PollFd, count: std::ffi::c_uint, timeout: c_int) -> c_int;
    // tests/cpu_limit/mod.rs, which lsc_test_compiler.rs loads to build
    // lsc2, declares it with its own `Rlimit`: the same two words.
    #[allow(clashing_extern_declarations)]
    fn setrlimit(resource: c_int, limit: *const [u64; 2]) -> c_int;
    fn signal(signal: c_int, handler: usize) -> usize;
    fn kill(pid: c_int, signal: c_int) -> c_int;
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

const O_RDWR: c_int = 2;
#[cfg(target_os = "linux")]
const O_NOCTTY: c_int = 0o400;
#[cfg(target_os = "macos")]
const O_NOCTTY: c_int = 0x20000;
#[cfg(target_os = "linux")]
const O_NONBLOCK: c_int = 0o4000;
#[cfg(target_os = "macos")]
const O_NONBLOCK: c_int = 0x4;
const RLIMIT_CORE: c_int = 4;

/// `struct termios`: its size, where `c_lflag` sits, and how wide it is.
#[cfg(target_os = "linux")]
const TERMIOS_SIZE: usize = 60;
#[cfg(target_os = "macos")]
const TERMIOS_SIZE: usize = 72;
#[cfg(target_os = "linux")]
const LFLAG: (usize, usize) = (12, 4);
#[cfg(target_os = "macos")]
const LFLAG: (usize, usize) = (24, 8);
const ECHO: u64 = 0x8;
#[cfg(target_os = "linux")]
const ICANON: u64 = 0x2;
#[cfg(target_os = "macos")]
const ICANON: u64 = 0x100;
#[cfg(target_os = "linux")]
const ISIG: u64 = 0x1;
#[cfg(target_os = "macos")]
const ISIG: u64 = 0x80;
/// macOS's PENDIN: the kernel sets it when canonical input comes back on,
/// to retype what is pending at the next read. It is the kernel's state,
/// not a setting that the program changed. Linux has none.
#[cfg(target_os = "linux")]
const PENDIN: u64 = 0;
#[cfg(target_os = "macos")]
const PENDIN: u64 = 0x2000_0000;

/// A terminal's settings, as `tcgetattr` wrote them.
#[derive(Clone, PartialEq, Eq)]
struct Settings(Vec<u8>);

impl Settings {
    fn of(file: &File, when: &str) -> Settings {
        let mut raw = [0u64; 32];
        let done = unsafe { tcgetattr(file.as_raw_fd(), raw.as_mut_ptr().cast()) };
        assert_eq!(done, 0, "tcgetattr {when}: {}", std::io::Error::last_os_error());
        let bytes: Vec<u8> = raw.iter().flat_map(|w| w.to_ne_bytes()).take(TERMIOS_SIZE).collect();
        Settings(bytes)
    }

    fn local(&self) -> u64 {
        let (at, width) = LFLAG;
        let mut word = [0u8; 8];
        word[..width].copy_from_slice(&self.0[at..at + width]);
        u64::from_ne_bytes(word)
    }

    fn has(&self, flag: u64) -> bool {
        self.local() & flag != 0
    }

    /// The settings without the kernel's PENDIN.
    fn settled(&self) -> Settings {
        let (at, width) = LFLAG;
        let mut bytes = self.0.clone();
        let local = (self.local() & !PENDIN).to_ne_bytes();
        bytes[at..at + width].copy_from_slice(&local[..width]);
        Settings(bytes)
    }
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "lflag {:#x}, bytes {:02x?}", self.local(), self.0)
    }
}

/// A pty: the master, and the name of its slave side.
fn open_pty() -> (File, PathBuf) {
    // `ptsname` writes one static buffer.
    static NAMING: Mutex<()> = Mutex::new(());
    let fd = unsafe { posix_openpt(O_RDWR | O_NOCTTY) };
    assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
    let master = unsafe { <File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    assert_eq!(unsafe { grantpt(fd) }, 0, "grantpt");
    assert_eq!(unsafe { unlockpt(fd) }, 0, "unlockpt");
    let _naming = NAMING.lock().unwrap();
    let name = unsafe { ptsname(fd) };
    assert!(!name.is_null(), "ptsname");
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_string();
    (master, PathBuf::from(name))
}

fn open_slave(name: &Path) -> File {
    OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(name).unwrap()
}

/// Fills the terminal at `name` from its slave side until a write would
/// wait, with no one reading the master, and gives back the descriptor it
/// wrote through, which the caller keeps open until its program has ended:
/// a last close of the slave can flush what it holds (BSD ttys). The
/// kernel moves what the slave wrote on to the master's line buffer in the
/// background, which can make room again after a write would wait, so it
/// fills again after 50 ms until a pass takes nothing. A full terminal
/// before any program runs on it, whatever the host's load.
fn fill_terminal(name: &Path) -> File {
    let mut slave = OpenOptions::new().write(true).custom_flags(O_NOCTTY | O_NONBLOCK).open(name).unwrap();
    let chunk = [b'f'; 4096];
    let mut total = 0;
    loop {
        let mut taken = 0;
        loop {
            match slave.write(&chunk) {
                Ok(0) => break,
                Ok(n) => taken += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("filling the terminal: {e}"),
            }
        }
        total += taken;
        if taken == 0 && total > 0 {
            return slave;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether the terminal `slave` writes to takes no byte now: it is full.
fn terminal_full(slave: &mut File) -> bool {
    matches!(slave.write(b"f"), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory, never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("stdio_terminal")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds `source`, a prod build unless `dev`, natively and, with node, for
/// node: a command for each, by the name of its backend.
fn builds(name: &str, source: &str, dev: bool) -> Vec<(&'static str, Command)> {
    builds_for(name, source, dev, true)
}

/// `builds`, with node only when `node` is true.
fn builds_for(name: &str, source: &str, dev: bool, node: bool) -> Vec<(&'static str, Command)> {
    let mode: &[&str] = if dev { &["--dev"] } else { &[] };
    builds_full(name, source, mode, if node { Some(mode) } else { None })
}

/// A prod build, natively with the options `native`, and for node.
fn builds_with(name: &str, source: &str, native: &[&str]) -> Vec<(&'static str, Command)> {
    builds_full(name, source, native, Some(&[]))
}

/// The native build of `source` with the options `mode`, and with node's
/// options `node`, the node build.
fn builds_full(
    name: &str,
    source: &str,
    mode: &[&str],
    node: Option<&[&str]>,
) -> Vec<(&'static str, Command)> {
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let mut args = vec!["build"];
    args.extend(mode);
    args.extend([src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    let out = lsc(&args);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    let mut runs = vec![("native", Command::new(&native))];
    if let Some(mode) = node
        && node_available()
    {
        let script = dir.join(format!("{name}.mjs"));
        let mut args = vec!["build", "--target", "node", "--main"];
        args.extend(mode);
        args.extend([src.to_str().unwrap(), "-o", script.to_str().unwrap()]);
        let out = lsc(&args);
        assert!(out.status.success(), "node build of {name}: {}", text(&out.stderr));
        let mut node = Command::new("node");
        node.arg(&script);
        runs.push(("node", node));
    }
    runs
}

/// A pipe's bytes, read on a thread as they come.
fn collect(mut pipe: impl Read + Send + 'static) -> (Arc<Mutex<Vec<u8>>>, std::thread::JoinHandle<()>) {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = bytes.clone();
    let reader = std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => sink.lock().unwrap().extend_from_slice(&chunk[..n]),
            }
        }
    });
    (bytes, reader)
}

/// The master's bytes, the terminal's echo, until `stop`: a slave
/// descriptor stays open, so a read would never end on its own.
fn echo(master: &File, stop: Arc<AtomicBool>) -> (Arc<Mutex<Vec<u8>>>, std::thread::JoinHandle<()>) {
    let mut master = master.try_clone().unwrap();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = bytes.clone();
    let reader = std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while !stop.load(Ordering::SeqCst) {
            let mut fds = PollFd { fd: master.as_raw_fd(), events: 1, revents: 0 };
            if unsafe { poll(&mut fds, 1, 50) } <= 0 || fds.revents & 1 == 0 {
                continue;
            }
            match master.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => sink.lock().unwrap().extend_from_slice(&chunk[..n]),
            }
        }
    });
    (bytes, reader)
}

/// What a run on the pty gave.
struct Run {
    backend: &'static str,
    status: ExitStatus,
    stdout: String,
    stderr: String,
    echoed: Vec<u8>,
    before: Settings,
    during: Vec<Settings>,
    /// What each `Step::Sample` read.
    alive: Vec<Settings>,
    after: Settings,
    /// A `Step::Hold` found ptrace refused, so the delivery thread ran on.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    unheld: bool,
}

impl Run {
    fn context(&self) -> String {
        format!(
            "{}: status {:?}, stdout {:?}, stderr {:?}, echo {:?}",
            self.backend,
            self.status,
            self.stdout,
            self.stderr,
            text(&self.echoed)
        )
    }

    /// Echo and canonical input were off at each prompt, and every setting
    /// is back as it was.
    fn restored(&self) {
        for during in &self.during {
            assert!(!during.has(ECHO), "echo is on while the secret is read: {during:?}; {}", self.context());
            assert!(
                !during.has(ICANON),
                "canonical input is on while the secret is read; {}",
                self.context()
            );
            assert!(!during.has(ISIG), "signals are on while the secret is read; {}", self.context());
        }
        assert!(self.before.has(ECHO) && self.before.has(ICANON), "a fresh pty echoes: {:?}", self.before);
        assert_eq!(
            self.after.settled(),
            self.before.settled(),
            "the terminal's settings after the run; {}",
            self.context()
        );
    }
}

fn wait_for(what: &str, deadline: Instant, mut done: impl FnMut() -> bool) {
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn reap(child: &mut Child, deadline: Instant) -> ExitStatus {
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().unwrap();
            panic!("the program did not end in time");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// One step of a run on the pty (`on_terminal_steps`).
#[derive(Clone, Copy)]
enum Step<'a> {
    /// Waits for one more prompt on standard error, then reads the
    /// terminal's settings, which the run checks (`Run::restored`).
    Prompt,
    /// Waits until standard error holds this text.
    Await(&'a str),
    /// Types the bytes on the master side.
    Type(&'a [u8]),
    /// Reads the terminal's settings now, while the program lives
    /// (`Run::alive`).
    Sample,
    /// Sends the signal to the program's process alone, as `kill` would.
    Signal(c_int),
    /// Makes the file, which a program that waits for it (`WAIT_FOR`)
    /// takes as the go-ahead.
    Touch(&'a Path),
    /// Linux: holds the program's signal delivery thread in a ptrace stop
    /// (tests/signal_thread), so a signal sent meanwhile stays pending; a
    /// host that refuses ptrace off CI leaves it running (`Run::unheld`).
    #[cfg(target_os = "linux")]
    Hold,
    /// Linux: lets the held delivery thread run again.
    #[cfg(target_os = "linux")]
    Release,
}

/// A function that waits, a minute at most, until the file at `path`
/// exists: the test makes it (`Step::Touch`) once the program has got as
/// far as the test needs, such as a prompt on standard error.
const WAIT_FOR: &str = "fn waitFor[fs.read, clock](path: str):
  let waited = 0
  while waited < 60000:
    got <= fs.info(path)
    if got is FileInfo: return
    await clock.sleepMs(10)
    now waited = waited.add(10, saturate)
";

/// A path in a fresh folder, which `Step::Touch` makes and `WAIT_FOR`
/// waits for.
fn go_file(name: &str) -> PathBuf {
    fresh(&format!("{name}-go")).join("go")
}

/// Runs `command` with standard input on a fresh pty, `stdout_too` puts
/// standard output there as well. Before it types each of `keys`, it waits
/// for one more `prompt` on standard error.
fn on_terminal(
    backend: &'static str,
    command: Command,
    prompt: &str,
    keys: &[&[u8]],
    stdout_too: bool,
) -> Run {
    let steps: Vec<Step> = keys.iter().flat_map(|key| [Step::Prompt, Step::Type(key)]).collect();
    on_terminal_steps(backend, command, prompt, &steps, stdout_too)
}

/// A run's child and the threads that read its terminal and pipes. On an
/// unwind (a step's wait timed out, or an assertion failed) its drop kills
/// the child's whole process group, reaps the child, stops the echo reader
/// and joins every reader, so a failed run leaves nothing behind.
struct Owned {
    child: Child,
    stop: Arc<AtomicBool>,
    readers: Vec<std::thread::JoinHandle<()>>,
}

impl Owned {
    /// The normal end, once the child is reaped: the readers finish.
    fn finish(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for reader in self.readers.drain(..) {
            reader.join().unwrap();
        }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if self.readers.is_empty() {
            return;
        }
        // The group's leader is the child (`process_group(0)`).
        unsafe { kill(-(self.child.id() as c_int), 9) };
        let _ = self.child.wait();
        self.stop.store(true, Ordering::SeqCst);
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

/// `on_terminal`, with each step as given.
fn on_terminal_steps(
    backend: &'static str,
    mut command: Command,
    prompt: &str,
    steps: &[Step],
    stdout_too: bool,
) -> Run {
    let (master, name) = open_pty();
    let watcher = open_slave(&name);
    let before = Settings::of(&watcher, &format!("before the {backend} run"));
    command.stdin(open_slave(&name));
    command.stdout(if stdout_too { Stdio::from(open_slave(&name)) } else { Stdio::piped() });
    command.stderr(Stdio::piped());
    // A process group of its own, so its ^C and ^\ signal only it, and no
    // core file from ^\. SIGHUP, SIGINT, SIGQUIT and SIGTERM as a
    // terminal's program has them, the default: a shell's background job
    // starts with SIGINT and SIGQUIT ignored, and `nohup` ignores SIGHUP.
    command.process_group(0);
    unsafe {
        command.pre_exec(|| {
            setrlimit(RLIMIT_CORE, &[0, 0]);
            for number in [1, 2, 3, 15] {
                signal(number, 0);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (echoed, echo_reader) = echo(&master, stop.clone());
    let mut readers = vec![echo_reader];
    let stdout = match child.stdout.take() {
        Some(pipe) => {
            let (bytes, reader) = collect(pipe);
            readers.push(reader);
            bytes
        }
        None => Arc::new(Mutex::new(Vec::new())),
    };
    let (stderr, stderr_reader) = collect(child.stderr.take().unwrap());
    readers.push(stderr_reader);
    let mut owned = Owned { child, stop, readers };
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut during = Vec::new();
    let mut alive = Vec::new();
    let mut typing = master.try_clone().unwrap();
    let mut prompted = 0;
    #[cfg(target_os = "linux")]
    let mut held: Option<signal_thread::Held> = None;
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut unheld = false;
    for step in steps {
        match *step {
            Step::Prompt => {
                let prompts = || text(&stderr.lock().unwrap()).matches(prompt).count();
                wait_for(&format!("prompt {}", prompted + 1), deadline, || prompts() > prompted);
                prompted += 1;
                during.push(Settings::of(&watcher, &format!("at {backend}'s prompt {prompted}")));
            }
            Step::Await(line) => wait_for(&format!("{line:?} on stderr"), deadline, || {
                text(&stderr.lock().unwrap()).contains(line)
            }),
            Step::Type(chunk) => typing.write_all(chunk).unwrap(),
            Step::Sample => alive.push(Settings::of(&watcher, &format!("{backend} while it lives"))),
            Step::Signal(number) => {
                assert_eq!(unsafe { kill(owned.child.id() as c_int, number) }, 0, "kill {number}");
            }
            Step::Touch(path) => std::fs::write(path, b"go").unwrap(),
            #[cfg(target_os = "linux")]
            Step::Hold => {
                held = signal_thread::Held::hold(owned.child.id());
                unheld = held.is_none();
            }
            #[cfg(target_os = "linux")]
            Step::Release => {
                if let Some(held) = held.take() {
                    held.release();
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    drop(held);
    let status = reap(&mut owned.child, deadline);
    let after = Settings::of(&watcher, &format!("after the {backend} run"));
    owned.finish();
    let stdout = text(&stdout.lock().unwrap());
    let stderr = text(&stderr.lock().unwrap());
    let echoed = echoed.lock().unwrap().clone();
    Run { backend, status, stdout, stderr, echoed, before, during, alive, after, unheld }
}

/// Reads one secret for each argument, with that argument as its prompt,
/// and shows each: its bytes in hex, or their count past 64, or the error's
/// kind and message (S1-01: the runtime sets the kind, never the text).
const SECRETS: &str = concat!(
    "fn main[args, log, stdio]():
  for prompt in args.list():
    s <= stdio.readSecret(prompt)
    if s is IoError:
      _ <= log.out(f'error: ${kindOf(s)}: ${s.message}')
    else:
      b = s.bytes()
      if b.length() > 64:
        _ <= log.out(f'secret of ${b.length()} bytes')
      else:
        _ <= log.out(f'secret ${b.hex()}')
",
    kind_of!()
);

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn secrets(name: &str) -> Vec<(&'static str, Command)> {
    builds(name, SECRETS, false)
}

#[test]
fn a_secret_is_read_with_echo_off_and_the_terminal_restored() {
    for (backend, mut command) in secrets("plain") {
        command.arg("Password: ");
        let run = on_terminal(backend, command, "Password: ", &[b"hunter2\r"], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("hunter2")), "{}", run.context());
        // The prompt, then a newline for the Return that echo did not show.
        assert_eq!(run.stderr, "Password: \n", "{}", run.context());
        assert!(!text(&run.echoed).contains("hunter2"), "the secret was echoed; {}", run.context());
        run.restored();
    }
}

#[test]
fn line_feed_and_ctrl_d_end_the_line_too() {
    for (backend, mut command) in secrets("ends") {
        command.args(["a> ", "b> ", "c> "]);
        let run = on_terminal(backend, command, "> ", &[b"one\n", b"two\x04", b"\x04"], false);
        assert!(run.status.success(), "{}", run.context());
        let expected = format!("secret {}\nsecret {}\nerror: other: end of input\n", hex("one"), hex("two"));
        assert_eq!(run.stdout, expected, "{}", run.context());
        assert_eq!(run.stderr, "a> \nb> \nc> \n", "{}", run.context());
        run.restored();
    }
}

#[test]
fn the_editing_keys_edit_the_line() {
    // Delete erases "b"; ^U the line; ^W the word "xyz"; ^H the space;
    // ^V takes ^C as a byte; Delete erases all of "é".
    let keys: &[u8] = b"ab\x7fc\x15xyz\x17q r\x08s\x16\x03t \xc3\xa9\x7f\r";
    for (backend, mut command) in secrets("editing") {
        command.arg("Password: ");
        let run = on_terminal(backend, command, "Password: ", &[keys], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("q s\x03t ")), "{}", run.context());
        run.restored();
    }
}

#[test]
fn ctrl_c_restores_the_terminal_then_interrupts() {
    for (backend, mut command) in secrets("interrupt") {
        command.arg("Password: ");
        let run = on_terminal(backend, command, "Password: ", &[b"abc\x03"], false);
        assert_eq!(run.status.signal(), Some(2), "SIGINT ends the program; {}", run.context());
        assert_eq!(run.stdout, "", "{}", run.context());
        assert!(!text(&run.echoed).contains("abc"), "{}", run.context());
        run.restored();
    }
}

#[test]
fn ctrl_backslash_restores_the_terminal_then_quits() {
    for (backend, mut command) in secrets("quit") {
        command.arg("Password: ");
        let run = on_terminal(backend, command, "Password: ", &[b"abc\x1c"], false);
        assert_eq!(run.status.signal(), Some(3), "SIGQUIT ends the program; {}", run.context());
        run.restored();
    }
}

/// A program that holds `signals` takes SIGINT as an event, so it lives on,
/// and the read is "interrupted". Native only here.
#[test]
fn a_program_that_takes_sigint_gets_interrupted() {
    let source = "fn main[log, signals, stdio]():
  s <= stdio.readSecret(\"Password: \")
  if s is IoError: _ <= log.out(s.message)
  event <= signals.next()
  _ <= log.out(event ?: \"none\")
";
    for (backend, command) in builds_for("survive", source, false, false) {
        let run = on_terminal(backend, command, "Password: ", &[b"abc\x03"], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, "interrupted\nint\n", "{}", run.context());
        run.restored();
    }
}

#[test]
fn the_limit_is_16384_bytes() {
    let mut fits = vec![b'a'; 16384];
    fits.push(b'\r');
    let mut over = vec![b'a'; 16385];
    over.push(b'\r');
    for (backend, mut command) in secrets("limit") {
        command.args(["a> ", "b> "]);
        let run = on_terminal(backend, command, "> ", &[&fits, &over], false);
        assert!(run.status.success(), "{}", run.context());
        let expected = "secret of 16384 bytes\nerror: other: the secret is longer than 16384 bytes\n";
        assert_eq!(run.stdout, expected, "{}", run.context());
        run.restored();
    }
}

#[test]
fn a_secret_must_be_utf8() {
    for (backend, mut command) in secrets("utf8") {
        command.arg("Password: ");
        let run = on_terminal(backend, command, "Password: ", &[b"a\xff\r"], false);
        assert!(run.status.success(), "{}", run.context());
        // Of kind `invalidData`, as text that `fs.readTextStrict` reads.
        assert_eq!(run.stdout, "error: invalidData: the secret is not valid UTF-8\n", "{}", run.context());
        run.restored();
    }
}

/// The secret's read takes no byte past its line: the next read of
/// `stdio.input` gets them.
#[test]
fn input_after_the_line_is_left_for_stdio_input() {
    let source = "fn main[log, stdio]():
  s <= stdio.readSecret(\"Password: \")
  if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
  rest <= stdio.input.read(max: 100)
  if rest is Bytes: _ <= log.out(f'rest ${rest.hex()}')
";
    for (backend, command) in builds("rest", source, false) {
        let run = on_terminal(backend, command, "Password: ", &[b"pw\rrest\n"], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(
            run.stdout,
            format!("secret {}\nrest {}\n", hex("pw"), hex("rest\n")),
            "{}",
            run.context()
        );
        assert!(!text(&run.echoed).contains("pw"), "{}", run.context());
        run.restored();
    }
}

/// `task stdio.readSecret(prompt)`: the read runs as a task of its own.
#[test]
fn a_task_reads_a_secret() {
    let source = "fn main[log, stdio, task]():
  t = task stdio.readSecret(\"Password: \")
  s <= t
  if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
";
    for (backend, command) in builds("task", source, false) {
        let run = on_terminal(backend, command, "Password: ", &[b"tasked\r"], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("tasked")), "{}", run.context());
        run.restored();
    }
}

/// Not a terminal: an error of kind `unsupported`, and nothing read.
#[test]
fn a_secret_needs_a_terminal() {
    for (backend, mut command) in secrets("pipe") {
        command.arg("Password: ");
        let mut child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // The program reads nothing and may end before the write: a broken
        // pipe is its answer too.
        let _ = child.stdin.take().unwrap().write_all(b"hunter2\n");
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{backend}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "error: unsupported: standard input is not a terminal\n", "{backend}");
        assert_eq!(text(&out.stderr), "", "{backend}: no prompt");
    }
    for (backend, mut command) in secrets("null") {
        command.arg("Password: ");
        let out = command.stdin(Stdio::null()).output().unwrap();
        assert_eq!(text(&out.stdout), "error: unsupported: standard input is not a terminal\n", "{backend}");
    }
}

/// Two reads at once: one reads, and the other is an error at once, with
/// no prompt and nothing read. Before, each saved and put back its own
/// copy of the settings, so the second secret was echoed and the terminal
/// was left quiet.
#[test]
fn one_secret_read_runs_at_a_time() {
    let source = concat!(
        "fn read[log, stdio](name: str) -> str | IoError:
  s <= stdio.readSecret(f'${name}> ')
  if s is IoError: _ <= log.err(f'${name}: ${kindOf(s)}: ${s.message}')
  s

fn main[log, stdio, task]():
  a = task read(\"a\")
  b = task read(\"b\")
  x <= a
  y <= b
  for s in [x, y]:
    if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
  again <= stdio.readSecret(\"c> \")
  if again is str: _ <= log.out(f'then ${again.bytes().hex()}')
",
        kind_of!()
    );
    let steps = [
        Step::Prompt,
        Step::Await("another secret read is in progress"),
        Step::Type(b"one\r"),
        Step::Prompt,
        Step::Type(b"two\r"),
    ];
    for (backend, command) in builds("single", source, false) {
        let run = on_terminal_steps(backend, command, "> ", &steps, false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\nthen {}\n", hex("one"), hex("two")), "{}", run.context());
        // One prompt for the two at once, then the third's.
        assert_eq!(run.stderr.matches("> ").count(), 2, "{}", run.context());
        assert_eq!(
            run.stderr.matches("invalid: another secret read is in progress").count(),
            1,
            "{}",
            run.context()
        );
        let echoed = text(&run.echoed);
        assert!(!echoed.contains("one") && !echoed.contains("two"), "a secret was echoed; {}", run.context());
        run.restored();
    }
}

/// The reviewer's case: the second read starts while the first waits. It
/// starts once the test has seen the first read's prompt, which the read
/// writes once it holds the terminal.
#[test]
fn a_second_read_while_the_first_waits_is_an_error() {
    let go = go_file("staggered");
    let source = format!(
        concat!(
            "{WAIT_FOR}
fn main[log, stdio, task, clock, fs]():
  a = task stdio.readSecret(\"a> \")
  await waitFor(\"{}\")
  b <= stdio.readSecret(\"b> \")
  if b is IoError: _ <= log.err(f'b: ${{kindOf(b)}}: ${{b.message}}')
  x <= a
  if x is str: _ <= log.out(f'secret ${{x.bytes().hex()}}')
",
            kind_of!()
        ),
        go.display(),
        WAIT_FOR = WAIT_FOR
    );
    let steps = [Step::Prompt, Step::Touch(&go), Step::Await("b: "), Step::Type(b"one\r")];
    for (backend, command) in builds("staggered", &source, false) {
        let _ = std::fs::remove_file(&go);
        let run = on_terminal_steps(backend, command, "a> ", &steps, false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("one")), "{}", run.context());
        assert_eq!(run.stderr, "a> b: invalid: another secret read is in progress\n\n", "{}", run.context());
        assert!(!text(&run.echoed).contains("one"), "the secret was echoed; {}", run.context());
        run.restored();
    }
}

/// `proc.exec` while another task's secret read has the terminal quiet:
/// the exec refuses with an `InvalidError` and
/// changes nothing, the read goes on and puts the settings back, and once
/// it has, the same exec runs. Native Linux only: node refuses `proc.exec`
/// at compile time, and the exec tests run on Linux (tests/proc_exec.rs).
#[cfg(target_os = "linux")]
#[test]
fn an_exec_while_a_secret_is_read_is_refused() {
    let go = go_file("execread");
    let source = format!(
        concat!(
            "{WAIT_FOR}
fn main[log, stdio, task, clock, fs, proc]():
  a = task stdio.readSecret(\"a> \")
  await waitFor(\"{}\")
  refused <= proc.exec(\"/bin/echo\", args: [\"ran\"])
  _ <= log.err(f'exec: ${{kindOf(refused)}}: ${{refused.message}}')
  x <= a
  if x is str: _ <= log.out(f'secret ${{x.bytes().hex()}}')
  failed <= proc.exec(\"/bin/echo\", args: [\"ran\"])
  _ <= log.err(f'second exec: ${{failed.message}}')
",
            kind_of!()
        ),
        go.display(),
        WAIT_FOR = WAIT_FOR
    );
    let steps = [Step::Prompt, Step::Touch(&go), Step::Await("exec: "), Step::Type(b"one\r")];
    for (backend, command) in builds_for("execread", &source, false, false) {
        let _ = std::fs::remove_file(&go);
        let run = on_terminal_steps(backend, command, "a> ", &steps, false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\nran\n", hex("one")), "{}", run.context());
        assert_eq!(
            run.stderr,
            "a> exec: invalid: proc.exec \"/bin/echo\": a stdio.readSecret has the terminal with echo off, \
             which exec would leave off: let the read finish first\n\n",
            "{}",
            run.context()
        );
        assert!(!text(&run.echoed).contains("one"), "the secret was echoed; {}", run.context());
        run.restored();
    }
}

/// Another task runs out of its 64 MiB heap budget while the read waits:
/// the fatal stop puts the settings back before its SIGKILL
/// (`lsc.terminal_hook`). Native only: node has no heap budget. The other
/// task starts filling the heap once the test has seen the prompt and read
/// the settings.
#[test]
fn a_fatal_stop_while_the_read_waits_restores_the_terminal() {
    let go = go_file("fatal");
    let source = format!(
        "{WAIT_FOR}
fn fill[fs.read, clock](go: str) -> int:
  await waitFor(go)
  mut xs: List<str> = []
  let i = 0
  while true:
    now xs.push(f'item number ${{i}} with some padding to fill memory quickly')
    now i = i.add(1, wrap)
  0

fn main[log, stdio, task, clock, fs]():
  tasks.all:
    t = task stdio.readSecret(\"Password: \")
    b = task fill(\"{}\")
",
        go.display()
    );
    for (backend, command) in builds_full("fatal", &source, &["--memory", "64_mib"], None) {
        let _ = std::fs::remove_file(&go);
        let run = on_terminal_steps(backend, command, "Password: ", &[Step::Prompt, Step::Touch(&go)], false);
        assert_eq!(run.status.signal(), Some(9), "the stop is a SIGKILL; {}", run.context());
        assert!(run.stderr.contains("lsc: out of memory"), "{}", run.context());
        run.restored();
    }
}

/// A runtime error in another task while the read waits, on both
/// backends: native's stack budget runs out, as node's stack does, and
/// each stops with the terminal back. The error comes once the test has
/// seen the prompt and read the settings.
#[test]
fn a_runtime_error_while_the_read_waits_restores_the_terminal() {
    let go = go_file("deep");
    let source = format!(
        "{WAIT_FOR}
fn deep(n: int) -> int:
  if n == 0: return 0
  x = deep(n.sub(1, wrap))
  x.add(1, wrap)

fn boom[fs.read, clock](go: str) -> int:
  await waitFor(go)
  deep(1000000000)

fn main[log, stdio, task, clock, fs]():
  tasks.all:
    t = task stdio.readSecret(\"Password: \")
    b = task boom(\"{}\")
",
        go.display()
    );
    for (backend, command) in builds_with("deep", &source, &["--stack", "1_mib"]) {
        let _ = std::fs::remove_file(&go);
        let run = on_terminal_steps(backend, command, "Password: ", &[Step::Prompt, Step::Touch(&go)], false);
        assert!(!run.status.success(), "{}", run.context());
        run.restored();
    }
}

/// A signal from outside while the read waits: the handler (native) or
/// node puts the settings back, and the signal ends the program as its
/// default action does.
#[test]
fn a_signal_from_outside_restores_the_terminal() {
    // SIGHUP, SIGINT, SIGQUIT and SIGTERM.
    for number in [1, 2, 3, 15] {
        for (backend, mut command) in secrets(&format!("signal{number}")) {
            command.arg("Password: ");
            let run = on_terminal_steps(
                backend,
                command,
                "Password: ",
                &[Step::Prompt, Step::Signal(number)],
                false,
            );
            assert_eq!(run.status.signal(), Some(number), "signal {number}; {}", run.context());
            run.restored();
        }
    }
}

/// With `signals`, SIGTERM is the program's event: the read goes on, and
/// SIGQUIT, which `signals` takes only once asked (`signals.capture`),
/// still restores the terminal. Native only here.
#[test]
fn a_program_with_signals_keeps_its_capture() {
    let source = "fn main[log, signals, stdio, task]():
  t = task stdio.readSecret(\"Password: \")
  event <= signals.next()
  _ <= log.err(f'event ${event ?: \"none\"}')
  s <= t
  if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
";
    for (backend, command) in builds_for("capture", source, false, false) {
        let steps = [Step::Prompt, Step::Signal(15), Step::Await("event term"), Step::Type(b"pw\r")];
        let run = on_terminal_steps(backend, command, "Password: ", &steps, false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("pw")), "{}", run.context());
        run.restored();
    }
    for (backend, command) in builds_for("capture-quit", source, false, false) {
        let run = on_terminal_steps(backend, command, "Password: ", &[Step::Prompt, Step::Signal(3)], false);
        assert_eq!(run.status.signal(), Some(3), "{}", run.context());
        run.restored();
    }
}

/// A program that holds `signals` and never asks for "quit": a
/// typed ^\ puts the settings back and SIGQUIT ends it inside the read,
/// as before (the read unblocks the SIGQUIT the runtime holds for
/// `signals` before it raises it on its own thread; not run on a Mac
/// here).
#[test]
fn a_typed_quit_still_ends_a_program_that_never_asks() {
    let source = "fn main[log, signals, stdio]():
  s <= stdio.readSecret(\"Password: \")
  if s is IoError: _ <= log.out(s.message)
  event <= signals.next()
  _ <= log.out(event ?: \"none\")
";
    for (backend, command) in builds_for("quit-unasked", source, false, true) {
        let run = on_terminal(backend, command, "Password: ", &[b"abc\x1c"], false);
        assert_eq!(run.status.signal(), Some(3), "SIGQUIT ends the program; {}", run.context());
        assert_eq!(run.stdout, "", "{}", run.context());
        run.restored();
    }
}

/// With `signals.capture("quit")`, a typed ^\ puts the settings
/// back and sends SIGQUIT to the group, which is the program's event: the
/// read gives "interrupted" and the event is "quit".
#[test]
fn a_typed_quit_under_the_capture_interrupts_the_read() {
    let source = "fn main[log, signals, stdio]():
  signals.capture(\"quit\")
  s <= stdio.readSecret(\"Password: \")
  if s is IoError: _ <= log.out(s.message)
  event <= signals.next()
  _ <= log.out(event ?: \"none\")
";
    for (backend, command) in builds_for("quit-typed", source, false, true) {
        let run = on_terminal(backend, command, "Password: ", &[b"abc\x1c"], false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, "interrupted\nquit\n", "{}", run.context());
        run.restored();
    }
}

/// A read under the capture, then a `terminal:` child, then
/// `signals.stop()` while it lives: at its reap SIGQUIT goes to the read's
/// protection, so a SIGQUIT from outside restores the terminal and ends
/// the program.
#[test]
fn a_stop_during_a_terminal_child_gives_the_read_its_protection_at_the_reap() {
    let go = go_file("stop-terminal");
    let source = format!(
        "fn main[log, signals, stdio, task, proc]():
  signals.capture(\"quit\")
  t = task stdio.readSecret(\"Password: \")
  first <= signals.next()
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"end=$(($(date +%s) + 20)); while [ ! -e '{go}' ] && [ $(date +%s) -lt $end ]; do sleep 0.01; done\"], terminal: true)
  if p is Process:
    signals.stop()
    _ <= log.err(f'stopped after ${{first ?: \"none\"}}')
    _ <= p.wait()
    _ <= log.err(\"reaped\")
  s <= t
",
        go = go.display()
    );
    // Written when the test unwinds too, so a failed step never leaves the
    // terminal child waiting (it also gives up after 20 s by the clock).
    struct Release<'a>(&'a Path);
    impl Drop for Release<'_> {
        fn drop(&mut self) {
            let _ = std::fs::write(self.0, "");
        }
    }
    for (backend, command) in builds_for("stop-terminal", &source, false, true) {
        let _ = std::fs::remove_file(&go);
        let _release = Release(&go);
        let steps = [
            Step::Prompt,
            Step::Signal(15),
            Step::Await("stopped after term"),
            Step::Touch(&go),
            Step::Await("reaped"),
            Step::Signal(3),
        ];
        let run = on_terminal_steps(backend, command, "Password: ", &steps, false);
        assert_eq!(run.status.signal(), Some(3), "{}", run.context());
        run.restored();
    }
}

/// `signals.capture("quit")`, then a secret read, then
/// `signals.stop()`: the stop gives SIGQUIT its default back with the
/// read's protection, so a SIGQUIT from outside restores the terminal and
/// ends the program.
#[test]
fn a_stop_after_quit_s_capture_restores_a_read_s_protection() {
    let source = "fn main[log, signals, stdio, task]():
  signals.capture(\"quit\")
  t = task stdio.readSecret(\"Password: \")
  event <= signals.next()
  signals.stop()
  _ <= log.err(f'stopped after ${event ?: \"none\"}')
  s <= t
  if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
";
    for (backend, command) in builds_for("capture-stop", source, false, true) {
        let steps = [Step::Prompt, Step::Signal(15), Step::Await("stopped after term"), Step::Signal(3)];
        let run = on_terminal_steps(backend, command, "Password: ", &steps, false);
        assert_eq!(run.status.signal(), Some(3), "{}", run.context());
        run.restored();
    }
}

/// A secret read, then `signals.capture("quit")`: SIGQUIT is the
/// program's event from then on, as it asked, and the read goes on and
/// restores the terminal when it ends.
#[test]
fn a_capture_during_a_read_takes_quit_as_an_event() {
    let source = "fn main[log, signals, stdio, task]():
  t = task stdio.readSecret(\"Password: \")
  first <= signals.next()
  signals.capture(\"quit\")
  _ <= log.err(f'captured after ${first ?: \"none\"}')
  second <= signals.next()
  _ <= log.err(f'event ${second ?: \"none\"}')
  s <= t
  if s is str: _ <= log.out(f'secret ${s.bytes().hex()}')
";
    for (backend, command) in builds_for("read-capture", source, false, true) {
        let steps = [
            Step::Prompt,
            Step::Signal(15),
            Step::Await("captured after term"),
            Step::Signal(3),
            Step::Await("event quit"),
            Step::Type(b"pw\r"),
        ];
        let run = on_terminal_steps(backend, command, "Password: ", &steps, false);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stdout, format!("secret {}\n", hex("pw")), "{}", run.context());
        run.restored();
    }
}

const TERMINALS: &str = "fn main[log, stdio]():
  input = stdio.input
  before = input.isTerminal()
  output = stdio.output.isTerminal()
  now input.close()
  _ <= log.err(f'input ${before}, output ${output}, closed ${input.isTerminal()}')
";

#[test]
fn is_terminal_tells_a_terminal_from_a_pipe_or_a_file() {
    for (backend, command) in builds("terminals", TERMINALS, false) {
        let run = on_terminal(backend, command, "", &[], true);
        assert!(run.status.success(), "{}", run.context());
        assert_eq!(run.stderr, "input true, output true, closed false\n", "{}", run.context());
    }
    for (backend, mut command) in builds("pipes", TERMINALS, false) {
        let out = command.stdin(Stdio::piped()).output().unwrap();
        assert_eq!(text(&out.stderr), "input false, output false, closed false\n", "{backend}");
    }
    let file = fresh("file").join("input");
    std::fs::write(&file, "x").unwrap();
    for (backend, mut command) in builds("files", TERMINALS, false) {
        let out = command.stdin(File::open(&file).unwrap()).stdout(Stdio::null()).output().unwrap();
        assert_eq!(text(&out.stderr), "input false, output false, closed false\n", "{backend}");
    }
}

/// `log.debug(x)` writes what `print` would, to standard error, in a prod
/// build, where `print` is an error.
#[test]
fn log_debug_writes_any_value_to_standard_error_in_a_prod_build() {
    let source = "struct Point:
  x: int
  name: str

fn chunk(b: Bytes) -> Bytes | IoError | null:
  b

fn main[log]():
  _ <= log.debug(Point(x: 1, name: \"a\\\"b\"))
  _ <= log.debug(chunk(\"hi\".bytes()))
  _ <= log.debug(OtherIoError(message: \"boom\"))
  _ <= log.debug([1, 2, 3])
  _ <= log.debug((1, \"t\"))
  _ <= log.debug(\"plain\")
  _ <= log.debug(-7)
  _ <= log.debug(false)
  _ <= log.out(\"done\")
";
    let expected = [
        "Point(x: 1, name: \"a\\\"b\")",
        "Bytes(6869)",
        "OtherIoError(message: \"boom\", path: null)",
        "[1, 2, 3]",
        "(1, \"t\")",
        "plain",
        "-7",
        "false",
    ];
    for (backend, mut command) in builds("debug", source, false) {
        let out = command.output().unwrap();
        assert!(out.status.success(), "{backend}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "done\n", "{backend}");
        let lines: Vec<String> = text(&out.stderr).lines().map(str::to_string).collect();
        assert_eq!(lines, expected, "{backend}");
    }
}

/// The host's target, for lsc2's stage 1, whose bare form builds for
/// x86_64 Linux unless told: the tests' shared word for it
/// (tests/support/lsc2_build.rs, `HOST_TARGET`).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
use shared_lsc2::HOST_TARGET;

#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
use patched_runtime::{Change, patched_lsc};

/// A pause for the forced instants below: "~p~" on standard error, then
/// 1.5 s of spinning, long enough for the test to see the line and send
/// SIGHUP, and for the program's main task to take that event and ask for
/// the quit capture on another thread.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const PAUSE: Change = Change {
    file: "capabilities.lsc",
    old: "fn catchSignals():\n",
    new: "fn testPause():
  mark = rt.scratch(uint8, 8)
  mark.store(uint8, 126)
  mark.offset(1).store(uint8, 112)
  mark.offset(2).store(uint8, 126)
  mark.offset(3).store(uint8, 10)
  errorBytes(mark, 4)
  start = monoNs()
  while monoNs().sub(start, wrap) < 1500000000:
    pass

fn catchSignals():\n",
};

/// `source` built for `target`, prod, by lsc2's stage 1 in a home whose
/// runtime/ has `changes` made (tests/support/patched_runtime.rs): the
/// executable's path.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
fn patched_compile(name: &str, source: &str, changes: &[&Change], target: &str) -> PathBuf {
    let dir = fresh(name);
    let compiler = patched_lsc(&dir, changes);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let out = dir.join(name);
    let built = Command::new(&compiler)
        .args(["--target", target])
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "patched build of {name} for {target}: {}", text(&built.stderr));
    out
}

/// `patched_compile` for this host, as a command to run.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
fn patched_build(name: &str, source: &str, changes: &[&Change]) -> Command {
    Command::new(patched_compile(name, source, changes, HOST_TARGET))
}

// The forced instants' patches, each target's own text: Linux's and
// macOS arm64's `takeSignal`, `catchSignal` and `releaseSignal` differ
// (runtime/capabilities.lsc). Each test takes this host's; Linux also
// builds macOS's for macOS (`the_macos_race_patches_build_for_macos`);
// they run only on a Mac.

/// A pause between `takeSignal`'s look and its unblock, Linux.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LINUX_RAISE_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  if systemSignalAction(number, rt.null(), action) == 0 and action.load(Addr).isNull():\n    set = rt.frame(uint64, 1)\n    set.store(uint64, 4)\n",
    new: "  if systemSignalAction(number, rt.null(), action) == 0 and action.load(Addr).isNull():\n    testPause()\n    set = rt.frame(uint64, 1)\n    set.store(uint64, 4)\n",
};

/// The same, macOS arm64.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const MAC_RAISE_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  if systemSignalAction(number, rt.null(), action) == 0 and action.load(Addr).isNull():\n    if held:\n",
    new: "  if systemSignalAction(number, rt.null(), action) == 0 and action.load(Addr).isNull():\n    testPause()\n    if held:\n",
};

/// `takeSignal` without the lock (the bug), Linux: two changes.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LINUX_RAISE_UNLOCKED: [Change; 2] = [
    Change {
        file: "capabilities.lsc",
        old: "  if number != 3 or quitHeld().load(int32, acquire) == 0: return\n  signalActionTake()\n",
        new: "  if number != 3 or quitHeld().load(int32, acquire) == 0: return\n",
    },
    Change {
        file: "capabilities.lsc",
        old: "      linuxThreadSignalMask(2, old, rt.null())\n  signalActionGive()\n",
        new: "      linuxThreadSignalMask(2, old, rt.null())\n",
    },
];

/// The same, macOS arm64.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const MAC_RAISE_UNLOCKED: [Change; 2] = [
    Change { file: "capabilities.lsc", old: "  if held: signalActionTake()\n", new: "" },
    Change { file: "capabilities.lsc", old: "  if held: signalActionGive()\n", new: "" },
];

/// A pause in `catchSignal` between the look and the handler, Linux.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LINUX_SETUP_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  if not action.load(Addr).isNull(): return\n  action.store(Addr, rt.function(secretSignal))\n  action.offset(8).store(uint64, 2214592512)\n",
    new: "  if not action.load(Addr).isNull(): return\n  if number == 3: testPause()\n  action.store(Addr, rt.function(secretSignal))\n  action.offset(8).store(uint64, 2214592512)\n",
};

/// The same, macOS arm64 (whose look is `systemSignalAction`, where
/// macOS x86_64's is the C library's).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const MAC_SETUP_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).isNull(): return\n  action.store(Addr, rt.function(secretSignal))\n  action.offset(8).store(uint32,",
    new: "  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).isNull(): return\n  if number == 3: testPause()\n  action.store(Addr, rt.function(secretSignal))\n  action.offset(8).store(uint32,",
};

/// A pause in `releaseSignal` between the look and the default, Linux.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LINUX_TEARDOWN_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  action = rt.frame(uint64, 4)\n  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).same(rt.function(secretSignal)): return\n",
    new: "  action = rt.frame(uint64, 4)\n  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).same(rt.function(secretSignal)): return\n  if number == 3: testPause()\n",
};

/// The same, macOS arm64.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const MAC_TEARDOWN_PAUSED: Change = Change {
    file: "capabilities.lsc",
    old: "  action = rt.frame(uint64, 2)\n  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).same(rt.function(secretSignal)): return\n",
    new: "  action = rt.frame(uint64, 2)\n  if systemSignalAction(number, rt.null(), action) != 0: return\n  if not action.load(Addr).same(rt.function(secretSignal)): return\n  if number == 3: testPause()\n",
};

/// This host's patches.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const RAISE_PAUSED: &Change = if cfg!(target_os = "macos") { &MAC_RAISE_PAUSED } else { &LINUX_RAISE_PAUSED };
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const RAISE_UNLOCKED: &[Change; 2] =
    if cfg!(target_os = "macos") { &MAC_RAISE_UNLOCKED } else { &LINUX_RAISE_UNLOCKED };
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const SETUP_PAUSED: &Change = if cfg!(target_os = "macos") { &MAC_SETUP_PAUSED } else { &LINUX_SETUP_PAUSED };
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const TEARDOWN_PAUSED: &Change =
    if cfg!(target_os = "macos") { &MAC_TEARDOWN_PAUSED } else { &LINUX_TEARDOWN_PAUSED };

/// The read's kill of its group taken out (shared code), so `takeSignal`'s
/// raise is the only SIGQUIT.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const NO_KILL: Change = Change {
    file: "capabilities.lsc",
    old: "    if systemKill(0, number) == -1: systemKill(systemProcess(), number)\n    if ends:\n",
    new: "    if ends:\n",
};

/// The read's setup without the lock (the bug; shared code).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const SETUP_UNLOCKED: Change = Change {
    file: "capabilities.lsc",
    old: "  signalActionTake()\n  secretCatchHook().store(Addr, rt.function(takeOverSignal), release)\n  catchSignals()\n  signalActionGive()\n",
    new: "  secretCatchHook().store(Addr, rt.function(takeOverSignal), release)\n  catchSignals()\n",
};

/// The read's teardown without the lock (the bug; shared code).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const TEARDOWN_UNLOCKED: Change = Change {
    file: "capabilities.lsc",
    old: "  signalActionTake()\n  secretCatchHook().store(Addr, rt.null(), release)\n  releaseSignals()\n  signalActionGive()\n",
    new: "  secretCatchHook().store(Addr, rt.null(), release)\n  releaseSignals()\n",
};

/// The program of the raise race: a read in a task, and on SIGHUP the quit
/// capture, then the next event.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const CAPTURE_THEN_EVENT: &str = "fn main[log, signals, stdio, task]():
  t = task stdio.readSecret(\"Password: \")
  h <= signals.next()
  signals.capture(\"quit\")
  _ <= log.err(\"captured\")
  q <= signals.next()
  _ <= log.err(f'then ${q ?: \"none\"}')
  s <= t
";

/// Linux builds each of the macOS race tests' programs, fixed and
/// control, with macOS's patches for macOS: the patches apply once each and
/// the patched runtime compiles there. They run only on a Mac (the race
/// tests below; not run on one here).
#[cfg(target_os = "linux")]
#[test]
fn the_macos_race_patches_build_for_macos() {
    let [take, give] = &MAC_RAISE_UNLOCKED;
    let sets: [(&str, &str, Vec<&Change>); 6] = [
        ("mac-raise", CAPTURE_THEN_EVENT, vec![&PAUSE, &MAC_RAISE_PAUSED, &NO_KILL]),
        ("mac-raise-old", CAPTURE_THEN_EVENT, vec![&PAUSE, &MAC_RAISE_PAUSED, &NO_KILL, take, give]),
        ("mac-setup", CAPTURE_DURING_READ, vec![&PAUSE, &MAC_SETUP_PAUSED]),
        ("mac-setup-old", CAPTURE_DURING_READ, vec![&PAUSE, &MAC_SETUP_PAUSED, &SETUP_UNLOCKED]),
        ("mac-teardown", CAPTURE_DURING_READ, vec![&PAUSE, &MAC_TEARDOWN_PAUSED]),
        ("mac-teardown-old", CAPTURE_DURING_READ, vec![&PAUSE, &MAC_TEARDOWN_PAUSED, &TEARDOWN_UNLOCKED]),
    ];
    for (name, source, changes) in sets {
        let out = patched_compile(name, source, &changes, "arm64-macos");
        assert!(out.exists(), "{name}: no executable");
    }
}

/// A typed ^\ ends a secret read, and its own raise of
/// SIGQUIT (`takeSignal`) looks at the action, unblocks SIGQUIT on its
/// thread and raises it, all under the signal action lock. Forced: the
/// runtime pauses between the look and the unblock, and the program asks
/// for the quit capture meanwhile (on SIGHUP). The read's kill of its group
/// is taken out, so the raise is the only SIGQUIT. With the lock the
/// capture waits and the raise meets the default it looked at: SIGQUIT ends
/// the program. Without it (the bug) the capture goes in first and runs on
/// the read's thread: the program takes "quit" and goes on. Linux and
/// macOS arm64, each with its own `takeSignal`'s patches (macOS's not run
/// on a Mac here).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_capture_cannot_come_between_a_read_s_look_and_its_raise() {
    let source = CAPTURE_THEN_EVENT;
    let steps = [Step::Prompt, Step::Type(b"\x1c"), Step::Await("~p~"), Step::Signal(1)];
    let fixed = patched_build("raise-locked", source, &[&PAUSE, RAISE_PAUSED, &NO_KILL]);
    let run = on_terminal_steps("native", fixed, "Password: ", &steps, false);
    assert_eq!(run.status.signal(), Some(3), "{}", run.context());
    assert!(!run.stderr.contains("then quit"), "{}", run.context());
    run.restored();
    let [take, give] = RAISE_UNLOCKED;
    let old = patched_build("raise-unlocked", source, &[&PAUSE, RAISE_PAUSED, &NO_KILL, take, give]);
    let run = on_terminal_steps("native", old, "Password: ", &steps, false);
    assert!(
        run.stderr.contains("then quit"),
        "without the lock the capture did not come between, so this test does not reach the race; {}",
        run.context()
    );
}

/// The program of the setup and teardown races: a read in a task, and on
/// SIGHUP the quit capture; once the read has ended, a SIGQUIT from
/// outside must be the event "quit".
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
const CAPTURE_DURING_READ: &str = "fn main[log, signals, stdio, task]():
  t = task stdio.readSecret(\"Password: \")
  h <= signals.next()
  signals.capture(\"quit\")
  _ <= log.err(\"captured\")
  s <= t
  _ <= log.err(\"read\")
  q <= signals.next()
  _ <= log.err(f'then ${q ?: \"none\"}')
";

/// A read's setup looks at SIGQUIT's action and puts
/// its handler in under the signal action lock. Forced: the runtime pauses
/// between the look and the handler (`catchSignal`), and the program asks
/// for the capture meanwhile. With the lock the capture goes in after the
/// read's handler and stays past the read: the later SIGQUIT is "quit".
/// Without it (the bug) the read's handler overwrites the capture and its
/// teardown puts the default back, so the SIGQUIT ends the program.
/// Linux and macOS arm64 (macOS's not run on a Mac here).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_capture_during_a_read_s_setup_stays() {
    let steps = [
        Step::Await("~p~"),
        Step::Signal(1),
        Step::Prompt,
        Step::Await("captured"),
        Step::Type(b"pw\r"),
        Step::Await("read"),
        Step::Signal(3),
    ];
    let fixed = patched_build("setup-locked", CAPTURE_DURING_READ, &[&PAUSE, SETUP_PAUSED]);
    let run = on_terminal_steps("native", fixed, "Password: ", &steps, false);
    assert!(run.status.success(), "{}", run.context());
    assert!(run.stderr.contains("then quit"), "{}", run.context());
    run.restored();
    let old = patched_build("setup-unlocked", CAPTURE_DURING_READ, &[&PAUSE, SETUP_PAUSED, &SETUP_UNLOCKED]);
    let run = on_terminal_steps("native", old, "Password: ", &steps, false);
    assert_eq!(
        run.status.signal(),
        Some(3),
        "without the lock the capture stayed, so this test does not reach the race; {}",
        run.context()
    );
}

/// A read's teardown looks at SIGQUIT's action and
/// puts the default back only over its own handler, under the signal
/// action lock. Forced: the runtime pauses between the look and the
/// default (`releaseSignal`), and the program asks for the capture
/// meanwhile. With the lock the capture goes in after the teardown and the
/// later SIGQUIT is "quit". Without it (the bug) the teardown's default
/// overwrites the capture, so the SIGQUIT ends the program. Linux and
/// macOS arm64 (macOS's not run on a Mac here).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_capture_during_a_read_s_teardown_stays() {
    let steps = [
        Step::Prompt,
        Step::Type(b"pw\r"),
        Step::Await("~p~"),
        Step::Signal(1),
        Step::Await("read"),
        Step::Signal(3),
    ];
    let fixed = patched_build("teardown-locked", CAPTURE_DURING_READ, &[&PAUSE, TEARDOWN_PAUSED]);
    let run = on_terminal_steps("native", fixed, "Password: ", &steps, false);
    assert!(run.status.success(), "{}", run.context());
    assert!(run.stderr.contains("then quit"), "{}", run.context());
    run.restored();
    let old = patched_build(
        "teardown-unlocked",
        CAPTURE_DURING_READ,
        &[&PAUSE, TEARDOWN_PAUSED, &TEARDOWN_UNLOCKED],
    );
    let run = on_terminal_steps("native", old, "Password: ", &steps, false);
    assert_eq!(
        run.status.signal(),
        Some(3),
        "without the lock the capture stayed, so this test does not reach the race; {}",
        run.context()
    );
}

/// `signals.stop()` with "quit" captured and a secret
/// read waiting drops a SIGQUIT that came before it but that the delivery
/// thread has not taken (held in a ptrace stop, as on a loaded machine),
/// then gives SIGQUIT to the read's handler. Once the thread runs again the
/// dropped SIGQUIT must not reach that handler: the read goes on and gets
/// its line. Without the drop on that path (the bug) the SIGQUIT reaches
/// the read's handler, which ends the read and then the program.
#[cfg(target_os = "linux")]
#[test]
fn a_stop_drops_an_untaken_quit_before_the_read_s_handler_goes_in() {
    let go = go_file("held-stop");
    let source = format!(
        "{WAIT_FOR}
fn main[log, signals, stdio, task, fs.read, clock]():
  signals.capture(\"quit\")
  t = task stdio.readSecret(\"Password: \")
  await waitFor(\"{go}\")
  signals.stop()
  _ <= log.err(\"stopped\")
  s <= t
  if s is str: _ <= log.err(\"read ok\")
  else: _ <= log.err(s.message)
",
        go = go.display()
    );
    const NO_DROP: Change = Change {
        file: "signals.lsc",
        old: "      // One that came before the stop is dropped first, as for the others.\n      discardSignal(3)\n",
        new: "",
    };
    let steps = [
        Step::Prompt,
        Step::Hold,
        Step::Signal(3),
        Step::Touch(&go),
        Step::Await("stopped"),
        Step::Release,
        Step::Type(b"pw\r"),
    ];
    let fixed = patched_build("held-stop", &source, &[]);
    let run = on_terminal_steps("native", fixed, "Password: ", &steps, false);
    assert!(run.status.success(), "{}", run.context());
    assert!(run.stderr.contains("read ok"), "{}", run.context());
    run.restored();
    if run.unheld {
        // ptrace refused off CI (`signal_thread::Held::hold`): the
        // delivery thread took the SIGQUIT at once, so the control cannot
        // tell the bug apart here; CI fails at the hold instead.
        eprintln!("ptrace refused: the control of the pending SIGQUIT is skipped");
        return;
    }
    let _ = std::fs::remove_file(&go);
    let old = patched_build("held-stop-old", &source, &[&NO_DROP]);
    let run = on_terminal_steps("native", old, "Password: ", &steps, false);
    assert!(
        !run.stderr.contains("read ok"),
        "without the drop the read still got its line, so this test does not reach the pending SIGQUIT; {}",
        run.context()
    );
}

// ---------------------------------------------------------------------
// Scrub-on-write on node (of the secrets design): a secret read releases the
// held output before it reads, whatever its prompt, and counts as a
// reader, so a partial line another task writes while it waits shows at
// once; once it ends, the terminal is back and a later partial line is
// held again; and the scrub's own signal listener never keeps the read's
// SIGHUP restoration out. The switch is on in the runtime,
// so each node build here holds it on and needs no patch.

const SCRUB_SWITCH_OFF: &str = "function $scrubOn() {\n  return false;\n}";
const SCRUB_SWITCH_ON: &str = "function $scrubOn() {\n  return true;\n}";

/// The node build of `source` with the scrub's switch on, and `mutant`'s
/// `(from, to)` applied; `None` without node.
fn scrubbed_node(name: &str, source: &str, mutant: &[(&str, &str)]) -> Option<Command> {
    if !node_available() {
        return None;
    }
    let dir = fresh(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let script = dir.join(format!("{name}.mjs"));
    let out =
        lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", script.to_str().unwrap()]);
    assert!(out.status.success(), "node build of {name}: {}", text(&out.stderr));
    let mut js = std::fs::read_to_string(&script).unwrap();
    // On in the checkout (the secrets design's Rollout), so
    // the module holds it on, once, and needs no patch.
    assert_eq!(js.matches(SCRUB_SWITCH_ON).count(), 1, "{name}'s module holds the switch on once");
    assert_eq!(js.matches(SCRUB_SWITCH_OFF).count(), 0, "{name}'s module holds no switch off");
    for (from, to) in mutant {
        assert_eq!(js.matches(from).count(), 1, "{name}'s module holds {from:?} once");
        js = js.replacen(from, to, 1);
    }
    std::fs::write(&script, js).unwrap();
    let mut node = Command::new("node");
    node.arg(&script);
    Some(node)
}

/// A program's own partial-line prompt, then `readSecret("")`.
const EMPTY_PROMPT: &str = "fn main[log, stdio]():
  _ <= log.errBytes(\"my-prompt> \".bytes())
  s <= stdio.readSecret(\"\")
  if s is IoError:
    _ <= log.out(\"error\")
  else:
    _ <= log.out(\"got\")
";

#[test]
fn on_node_a_secret_read_with_an_empty_prompt_shows_the_held_prompt() {
    let Some(command) = scrubbed_node("scrub-empty-prompt", EMPTY_PROMPT, &[]) else { return };
    let steps = [Step::Await("my-prompt> "), Step::Type(b"hunter2xyz\r")];
    let run = on_terminal_steps("node", command, "my-prompt> ", &steps, false);
    assert!(run.status.success(), "{}", run.context());
    assert_eq!(run.stdout, "got\n", "{}", run.context());
    run.restored();
}

/// Another task's partial line, written while the secret read waits.
const DELAYED_PROMPT: &str = "fn late[log, clock]():
  await clock.sleepMs(300)
  _ <= log.errBytes(\"late> \".bytes())

fn main[log, stdio, clock, task]():
  h = task late()
  s <= stdio.readSecret(\"first: \")
  await h
  if s is IoError:
    _ <= log.out(\"error\")
  else:
    _ <= log.out(\"got\")
";

#[test]
fn on_node_a_partial_line_written_while_a_secret_read_waits_shows() {
    let Some(command) = scrubbed_node("scrub-delayed-prompt", DELAYED_PROMPT, &[]) else { return };
    let steps = [Step::Await("first: "), Step::Await("late> "), Step::Type(b"hunter2xyz\r")];
    let run = on_terminal_steps("node", command, "first: ", &steps, false);
    assert!(run.status.success(), "{}", run.context());
    assert_eq!(run.stdout, "got\n", "{}", run.context());
    run.restored();
}

/// A held partial line, then the rest of it, which sends it out and
/// leaves nothing held, so the scrub's listeners go; then a wait of 2 s
/// for a child, on node's event loop (a `clock.sleepMs` would block the
/// thread, and a signal would wait for it), and a line
/// that says the program lived through it.
const LINE_THEN_WAIT: &str = "fn main[log, proc]():
  _ <= log.errBytes(\"partial\".bytes())
  _ <= log.errBytes(\" line\\n\".bytes())
  p <= proc.start(\"/bin/sleep\", args: [\"2\"])
  if p is Process:
    code <= p.wait()
  _ <= log.out(\"lived\")
";

/// The hook: SIGHUP to the program itself in `$scrubSignalsFollow` as its
/// listeners go, so node's own handler takes it before they come off, as
/// a signal from outside can in that turn.
const SIGHUP_AS_LISTENERS_GO: (&str, &str) = (
    "  $scrubSignalsOn = waiting;\n",
    "  if (!waiting) $apply($processKillFn, $process, [$pid, \"SIGHUP\"]);\n  $scrubSignalsOn = waiting;\n",
);

/// `command` run with nothing on standard input: its status and standard
/// output, or `None` past 30 s.
fn ended(mut command: Command) -> Option<(ExitStatus, String)> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut out = String::new();
            child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
            return Some((status, out));
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().unwrap();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A signal node's handler took in the turn the scrub's listeners went
/// still ends the program by it: the listener retires for two turns of the
/// event loop, so it gets the signal node took (`$scrubSignalRetiring`). Before,
/// the listener came off at once and node dropped the signal with no
/// listener left: the program lived on (stdio_terminal's on_node_sighup
/// test hung 3 to 6.5% of loaded runs that way, Nov 21
/// 2026). Its mutant takes the listener off at once again.
#[test]
fn on_node_a_signal_as_the_scrubs_listeners_go_still_ends_the_program() {
    if !node_available() {
        return;
    }
    let command = scrubbed_node("scrub-retire", LINE_THEN_WAIT, &[SIGHUP_AS_LISTENERS_GO]).unwrap();
    let (status, out) = ended(command).expect("the program did not end in time");
    assert_eq!((status.signal(), out.as_str()), (Some(1), ""), "the signal as the listeners went");
    let mutant = [SIGHUP_AS_LISTENERS_GO, ("      $scrubSignalRetire(i);\n", "      $scrubSignalOff(i);\n")];
    let command = scrubbed_node("scrub-retire-mutant", LINE_THEN_WAIT, &mutant).unwrap();
    let (status, out) = ended(command).expect("the mutant did not end in time");
    assert_eq!((status.code(), out.as_str()), (Some(0), "lived\n"), "mutant retire-at-once survived");
    println!("mutant retire-at-once: caught");
}

/// The hook for a listener wanted again while it retires: at the first
/// time the scrub's listeners go, it asks node for two turns, and in the
/// second (before that retirement's own timer, which node runs after it)
/// holds a byte and releases it again, so the listener is wanted again,
/// then retires again; at that second retirement it sends the program
/// SIGHUP, which node hands on a turn after the first retirement's timer.
const SIGHUP_AS_A_REUSED_LISTENER_GOES: &[(&str, &str)] = &[
    ("function $scrubSignalsFollow() {\n", "let $scrubHookOffs = 0;\nfunction $scrubSignalsFollow() {\n"),
    (
        "  $scrubSignalsOn = waiting;\n",
        "  if (!waiting) {\n    $scrubHookOffs += 1;\n    if ($scrubHookOffs === 1) $setImmediate(() => $setImmediate(() => { $scrubbedWrite(2, new $Uint8ArrayCtor([98]), 0, 1); $scrubbedWrite(2, new $Uint8ArrayCtor([10]), 0, 1); }));\n    if ($scrubHookOffs === 2) $apply($processKillFn, $process, [$pid, \"SIGHUP\"]);\n  }\n  $scrubSignalsOn = waiting;\n",
    ),
];

/// A listener wanted again while it retired, then retired again, keeps
/// its second retirement's two turns: the first retirement's timer finds
/// itself out of date (`$scrubSignalRetireCount`), and the SIGHUP node took
/// at the second retirement ends the program. Its mutant has the timer
/// check the function alone, as the first version did (an earlier review): the first timer takes the listener off,
/// and the signal is lost.
#[test]
fn on_node_a_listener_wanted_again_while_it_retires_keeps_its_two_turns() {
    if !node_available() {
        return;
    }
    let command = scrubbed_node("scrub-reuse", LINE_THEN_WAIT, SIGHUP_AS_A_REUSED_LISTENER_GOES).unwrap();
    let (status, out) = ended(command).expect("the program did not end in time");
    assert_eq!((status.signal(), out.as_str()), (Some(1), ""), "the signal as the reused listener went");
    let mut mutant: Vec<(&str, &str)> = SIGHUP_AS_A_REUSED_LISTENER_GOES.to_vec();
    mutant.push((
        "    if ($scrubSignalRetiring[i] !== f || $scrubSignalRetireCount[i] !== mine) return;\n",
        "    if ($scrubSignalRetiring[i] !== f) return;\n",
    ));
    let command = scrubbed_node("scrub-reuse-mutant", LINE_THEN_WAIT, &mutant).unwrap();
    let (status, out) = ended(command).expect("the mutant did not end in time");
    assert_eq!((status.code(), out.as_str()), (Some(0), "lived\n"), "mutant retire-by-function survived");
    println!("mutant retire-by-function: caught");
}

/// For a mutant run of a read's listeners: "scrub-off <i>" on standard
/// error once the scrub's retiring listener for signal slot `i` has come
/// off (`$scrubSignalRetire`; 0 SIGHUP, 1 SIGINT, 2 SIGTERM, as
/// `$signalHosts`). A signal before then reaches the scrub's listener,
/// which puts a read's terminal back too, so the mutant's missing listener
/// would not show; the run waits for its own signal's slot before it sends
/// it.
const SCRUB_OFF_MARK: (&str, &str) = (
    "    $scrubSignalRetiring[i] = null;\n    $scrubSignalRemove(i, f);\n",
    "    $scrubSignalRetiring[i] = null;\n    $scrubSignalRemove(i, f);\n    $stderrWriteSync(\"scrub-off \" + i + \"\\n\");\n",
);

/// SIGHUP while the secret read waits, after the program's own partial
/// prompt (which the scrub held, with its listener on, when the read put
/// its restoration in): the terminal is put back and SIGHUP ends it. Its
/// mutant counts the scrub's listener as another's, so the read installs
/// none and the terminal stays raw.
#[test]
fn on_node_sighup_during_a_secret_read_restores_the_terminal() {
    let steps = [Step::Await("my-prompt> "), Step::Signal(1)];
    let Some(command) = scrubbed_node("scrub-sighup", EMPTY_PROMPT, &[]) else { return };
    let run = on_terminal_steps("node", command, "my-prompt> ", &steps, false);
    assert_eq!(run.status.signal(), Some(1), "{}", run.context());
    run.restored();
    let mutant = [("($scrubListensFor(name) ? 1 : 0)", "0"), SCRUB_OFF_MARK];
    let command = scrubbed_node("scrub-sighup-mutant", EMPTY_PROMPT, &mutant).unwrap();
    let late = [Step::Await("my-prompt> "), Step::Await("scrub-off 0"), Step::Signal(1)];
    let run = on_terminal_steps("node", command, "my-prompt> ", &late, false);
    assert_ne!(run.after.settled(), run.before.settled(), "mutant discount survived: {}", run.context());
    println!("mutant discount: caught");
}

/// After the read, while the program still lives (it waits for the
/// test's go file): the terminal is back, sampled then, so a fatal stop's
/// own restore can't hide a missing one; and a
/// partial line is held again (the reader count is back to 0), so the
/// fatal stop after the go file drops it, where a count left raised would
/// have written it at once.
fn after_read(go: &Path) -> String {
    format!(
        "{WAIT_FOR}
fn main[log, stdio, clock, fs]():
  s <= stdio.readSecret(\"pw: \")
  if s is IoError:
    _ <= log.out(\"error\")
  else:
    _ <= log.out(\"got\")
  _ <= log.err(\"read-done\")
  _ <= log.errBytes(\"after-read \".bytes())
  await waitFor(\"{}\")
  _ <= log.out(f'${{\"ab\".repeat(1500000000).length()}}')
",
        go.display()
    )
}

/// The completion run: its result, with `mutant` applied.
fn after_read_run(name: &str, mutant: &[(&str, &str)]) -> Run {
    let go = go_file(name);
    let command = scrubbed_node(name, &after_read(&go), mutant).unwrap();
    let steps =
        [Step::Prompt, Step::Type(b"hunter2xyz\r"), Step::Await("read-done"), Step::Sample, Step::Touch(&go)];
    on_terminal_steps("node", command, "pw: ", &steps, false)
}

#[test]
fn on_node_a_secret_read_ends_with_the_terminal_back_and_writes_held_again() {
    if !node_available() {
        return;
    }
    let run = after_read_run("scrub-after-read", &[]);
    assert!(!run.status.success(), "the fatal stop ended it: {}", run.context());
    assert!(run.stdout.starts_with("got\n"), "{}", run.context());
    assert_eq!(
        run.alive[0].settled(),
        run.before.settled(),
        "the terminal while it lives; {}",
        run.context()
    );
    assert!(!run.stderr.contains("after-read"), "a write after the read went out at once: {}", run.context());
    run.restored();
    // The restore taken out of the read's end: raw while it lives.
    let no_restore = [(
        "  }\n  $secretRestore(op);\n  $secretWrite(\"\\n\", false);",
        "  }\n  $secretWrite(\"\\n\", false);",
    )];
    let run = after_read_run("scrub-after-read-no-restore", &no_restore);
    assert_ne!(run.alive[0].settled(), run.before.settled(), "mutant no-restore survived: {}", run.context());
    println!("mutant no-restore: caught");
    // The reader count left raised at the read's end.
    let mutant = [(
        "  if (op.sReader) {\n    op.sReader = false;\n    $scrubReaders -= 1;",
        "  if (op.sReader) {\n    op.sReader = false;",
    )];
    let run = after_read_run("scrub-after-read-mutant", &mutant);
    assert!(run.stderr.contains("after-read"), "mutant reader-count survived: {}", run.context());
    println!("mutant reader-count: caught");
}

/// SIGINT and SIGTERM during a secret read, after the program's own partial
/// prompt: the scrub's listeners came and went before the read parked, so
/// node's own terminal reset is gone, and the read's own listener puts the
/// terminal back before the signal ends it. Its
/// mutant leaves the read without those two listeners.
#[test]
fn on_node_sigint_and_sigterm_during_a_secret_read_restore_the_terminal() {
    if !node_available() {
        return;
    }
    let mutant = [
        (
            "  if ($scrubOn()) {\n    $secretInt = $secretListenOne(\"SIGINT\");\n    $secretTerm = $secretListenOne(\"SIGTERM\");\n  }",
            "",
        ),
        SCRUB_OFF_MARK,
    ];
    for signal in [2, 15] {
        let steps = [Step::Await("my-prompt> "), Step::Signal(signal)];
        let command = scrubbed_node(&format!("scrub-signal-{signal}"), EMPTY_PROMPT, &[]).unwrap();
        let run = on_terminal_steps("node", command, "my-prompt> ", &steps, false);
        assert_eq!(run.status.signal(), Some(signal), "{}", run.context());
        run.restored();
        // After the scrub's listener for this signal's slot is off
        // (`SCRUB_OFF_MARK`, "scrub-off <slot>"), so only the read's own
        // listeners could put the terminal back.
        let command = scrubbed_node(&format!("scrub-signal-{signal}-mutant"), EMPTY_PROMPT, &mutant).unwrap();
        let slot = if signal == 2 { "scrub-off 1" } else { "scrub-off 2" };
        let late = [Step::Await("my-prompt> "), Step::Await(slot), Step::Signal(signal)];
        let run = on_terminal_steps("node", command, "my-prompt> ", &late, false);
        assert_ne!(
            run.after.settled(),
            run.before.settled(),
            "mutant read-listeners survived ({signal}): {}",
            run.context()
        );
        println!("mutant read-listeners ({signal}): caught");
    }
}

/// While `readSecret` waits, no drain blocks: a
/// task floods standard output, a nonblocking socket the test filled and
/// never reads, past the queue's bound; the lines over it are dropped and
/// recorded, the flood ends (`flood-done` on standard error, the
/// terminal), and SIGTERM then ends the program with the terminal's
/// settings back, echo and canonical input included, through the read's
/// restoration listener. Whether the flood ended, whether the program
/// ended within 5 s of the signal, and whether the settings after equal
/// those before. Mutant: the drain runs during the read, which blocks the
/// thread with the read's listener on.
fn restored_after_a_flood_in_a_secret_read(
    name: &str,
    mutant: &[(&str, &str)],
) -> Option<(bool, bool, bool)> {
    let source = "fn flood[log, clock]():
  await clock.sleepMs(300)
  let i = 0
  while i < 5000:
    _ <= log.out(\"a line printed while the secret read waits, padded out to about one hundred bytes\")
    now i = i + 1
  _ <= log.err(\"flood-done\")

fn main[log, stdio, task, clock]():
  h = task flood()
  s <= stdio.readSecret(\"pw> \")
  await h
";
    let mut command = scrubbed_node(name, source, mutant)?;
    let (master, slave_name) = open_pty();
    let slave = open_slave(&slave_name);
    let watcher = open_slave(&slave_name);
    let before = Settings::of(&watcher, "before the drain run");
    let (out_socket, out_writer) = std::os::unix::net::UnixStream::pair().unwrap();
    out_writer.set_nonblocking(true).unwrap();
    let block = [b'f'; 65536];
    while (&out_writer).write(&block).is_ok() {}
    let mut child = command
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(std::os::fd::OwnedFd::from(out_writer)))
        .stderr(Stdio::from(slave))
        .spawn()
        .unwrap();
    // The command holds its copies of the child's descriptors until it
    // goes: without this the socket never ends and its reader never joins.
    drop(command);
    let stop = Arc::new(AtomicBool::new(false));
    let (shown, echo_reader) = echo(&master, stop.clone());
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !String::from_utf8_lossy(&shown.lock().unwrap()).contains("flood-done")
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let flooded = String::from_utf8_lossy(&shown.lock().unwrap()).contains("flood-done");
    std::thread::sleep(Duration::from_millis(200));
    let _ = Command::new("kill").arg("-TERM").arg(child.id().to_string()).status();
    let start = Instant::now();
    let mut ended = false;
    while start.elapsed() < Duration::from_secs(5) {
        if child.try_wait().unwrap().is_some() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !ended {
        let _ = child.kill();
    }
    // Reaped on every path (a status `try_wait` already took is given again).
    child.wait().unwrap();
    let after = Settings::of(&watcher, "after the flood run");
    stop.store(true, Ordering::SeqCst);
    drop(master);
    drop(out_socket);
    let _ = echo_reader.join();
    Some((flooded, ended, after.settled() == before.settled()))
}

#[test]
fn on_node_a_flood_during_a_secret_read_is_dropped_and_sigterm_restores_the_terminal() {
    let Some((flooded, ended, restored)) = restored_after_a_flood_in_a_secret_read("scrub-read-flood", &[])
    else {
        return;
    };
    assert!(flooded, "the flood never ended: a drain blocked during the read");
    assert!(ended, "SIGTERM did not end the program within 5 s");
    assert!(restored, "the terminal's settings were not put back");
    let mutant = [("        if ($secretActive === null) {\n", "        if (true) {\n")];
    let (flooded, ended, restored) =
        restored_after_a_flood_in_a_secret_read("scrub-read-flood-mutant", &mutant).unwrap();
    assert!(!(flooded && ended && restored), "mutant drain-in-secret-read survived");
    println!("mutant drain-in-secret-read: caught");
}

/// On a terminal, a Stream's write goes through
/// node's `fs.write`, so with a partial line held on standard error (the
/// scrub listening) a large timed write to standard output, a terminal no
/// one reads, still times out, and SIGTERM still ends the program. The
/// answer is on standard error, a pipe the test reads. Whether the write
/// timed out within 5 s, and whether SIGTERM then ended the program
/// within 5 s.
fn terminal_write_keeps_its_deadline(name: &str, mutant: &[(&str, &str)]) -> Option<(bool, bool)> {
    let source = "fn main[log, stdio, clock]():
  _ <= log.errBytes(\"held \".bytes())
  r <= stdio.output.write(\"x\".repeat(1000000).bytes(), timeout_ms: 500)
  _ <= log.err(if r is IoError: \"write: \" + r.message else: \"write: done\")
  await clock.sleepMs(30000)
";
    terminal_stdout_stalls(name, source, mutant, "write: timed out")
}

/// `source`'s node build, the switch on and `mutant` applied, with
/// standard output a terminal no one reads and standard error a pipe the
/// test reads: whether `want` showed on standard error within 5 s, and
/// whether SIGTERM then ended the program within 5 s.
fn terminal_stdout_stalls(
    name: &str,
    source: &str,
    mutant: &[(&str, &str)],
    want: &str,
) -> Option<(bool, bool)> {
    let mut command = scrubbed_node(name, source, mutant)?;
    let (master, slave_name) = open_pty();
    let slave = open_slave(&slave_name);
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::from(slave)).stderr(Stdio::piped()).spawn().unwrap();
    drop(command);
    let (err, err_reader) = collect(child.stderr.take().unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !String::from_utf8_lossy(&err.lock().unwrap()).contains("write: ") {
        std::thread::sleep(Duration::from_millis(20));
    }
    let timed_out = String::from_utf8_lossy(&err.lock().unwrap()).contains(want);
    let _ = Command::new("kill").arg("-TERM").arg(child.id().to_string()).status();
    let start = Instant::now();
    let mut ended = false;
    while start.elapsed() < Duration::from_secs(5) {
        if child.try_wait().unwrap().is_some() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !ended {
        let _ = child.kill();
    }
    // Reaped on every path (a status `try_wait` already took is given again).
    child.wait().unwrap();
    drop(master);
    let _ = err_reader.join();
    Some((timed_out, ended))
}

#[test]
fn on_node_a_stream_write_to_a_stalled_terminal_keeps_its_deadline_and_sigterm() {
    let Some((timed_out, ended)) = terminal_write_keeps_its_deadline("scrub-tty-write", &[]) else { return };
    assert!(timed_out, "the write to the terminal did not time out");
    assert!(ended, "SIGTERM did not end the program");
    let mutant = [("  if ($scrubTty[slot]) op.qDirect = false;\n", "")];
    let (timed_out, ended) = terminal_write_keeps_its_deadline("scrub-tty-write-mutant", &mutant).unwrap();
    assert!(!(timed_out && ended), "mutant tty-direct survived");
    println!("mutant tty-direct: caught");
}

/// The test's hooks in a node build (as tests/secret_scan.rs's `REG:` and
/// `DIE:`): `log.errBytes` of `REG:` and a value registers the value as
/// `stdio.readSecret`'s line does, and of `DIE:` and a text takes the
/// runtime's fatal path with that text; neither writes anything itself.
const SCRUB_REGISTER: (&str, &str) = (
    "function $logErrBytes(w) {\n  $grant($capLog, \"log\");\n",
    "function $scrubTestRegister(w) {
  const rec = $bytesRecord(w);
  const u8 = rec.buf.u8;
  if (rec.len < 4 || u8[3] !== 58) return false;
  const reg = u8[0] === 82 && u8[1] === 69 && u8[2] === 71;
  const die = u8[0] === 68 && u8[1] === 73 && u8[2] === 69;
  if (!reg && !die) return false;
  let value = \"\";
  for (let i = 4; i < rec.len; i++) value += String.fromCharCode(u8[i]);
  if (reg) $secretRegister(value);
  else $abort(new Error(value));
  return true;
}
function $logErrBytes(w) {
  $grant($capLog, \"log\");
  if ($scrubTestRegister(w)) return null;
",
);

/// A Stream write to standard output, a terminal no one
/// reads, whose first chunks release 200,000 bytes of safe lines and whose
/// last line holds a registered value, so a later chunk is refused. The
/// released bytes go through node's `fs.write` on a terminal, so the
/// refusal's answer comes at once, and SIGTERM still ends the program. A
/// secret read the program never reaches links the registry.
fn terminal_refusal_answers(name: &str, mutant: &[(&str, &str)]) -> Option<(bool, bool)> {
    let key = format!("{}{}", "zq8-Kx3m", "-not-a-real-key-77");
    let source = format!(
        "fn main[log, stdio, clock, args]():
  if args.list().length() > 1000000:
    _ <= stdio.readSecret(\"never\")
  _ <= log.errBytes(\"REG:{key}\".bytes())
  r <= stdio.output.write(((\"s\".repeat(99) + \"\\n\").repeat(2000) + \"leak {key}\\n\").bytes())
  _ <= log.err(if r is IoError: \"answer: error\" else: \"answer: done\")
  await clock.sleepMs(30000)
"
    );
    let mut patches = vec![SCRUB_REGISTER];
    patches.extend_from_slice(mutant);
    terminal_stdout_stalls(name, &source, &patches, "answer: error")
}

#[test]
fn on_node_a_refused_stream_write_to_a_stalled_terminal_answers_and_sigterm_ends_it() {
    let Some((answered, ended)) = terminal_refusal_answers("scrub-tty-refusal", &[]) else { return };
    assert!(answered, "the refused write to the terminal gave no error within 5 s");
    assert!(ended, "SIGTERM did not end the program");
    let mutant = [("      if ($scrubTty[slot]) early.qDirect = false;\n", "")];
    let (answered, ended) = terminal_refusal_answers("scrub-tty-refusal-mutant", &mutant).unwrap();
    assert!(!(answered && ended), "mutant tty-refusal-direct survived");
    println!("mutant tty-refusal-direct: caught");
}

/// The fatal path with
/// standard error a terminal. With `fill`, no one reads the terminal: the
/// test fills it before the program starts (`fill_terminal`), checks that
/// it takes no byte as the program starts, and keeps its filler open until
/// the program has ended; the program's timed 1 MB Stream write then times
/// out after its 300 ms on the full terminal, the fatal line can't go out,
/// and the program must still end (its cleanups and kill) within 5 s. The
/// test fills it itself because the program's 300 ms write alone could
/// leave it short of full on a loaded host: the mutant
/// `fatal-tty-blocking`, whose write to the terminal's blocking descriptor
/// must wait, then found room and ended (our CI main runs a1880614,
/// 445424fc and 4d437523, Nov 22 2026). Without `fill`, the terminal is
/// read, and the test waits up to 5 s for the line to show before it stops
/// reading. With a readable terminal, Linux emits the line through a
/// reopened nonblocking descriptor when reopening succeeds; where it can't
/// (macOS, or `FATAL_NO_REOPEN` here), the line goes through node's
/// `fs.write`, waited for at most 100 ms.
/// Whether the program ended within 5 s, and what the terminal showed.
fn fatal_on_a_terminal(name: &str, fill: bool, mutant: &[(&str, &str)]) -> Option<(bool, String)> {
    let mut source = String::from("fn main[log, stdio, clock]():\n");
    if fill {
        source.push_str("  r <= stdio.error.write(\"x\".repeat(1000000).bytes(), timeout_ms: 300)\n");
    }
    source.push_str("  _ <= log.out(\"before-fatal\")\n");
    source.push_str("  _ <= log.errBytes(\"DIE:fatal-line-shown\".bytes())\n  await clock.sleepMs(30000)\n");
    let mut patches = vec![SCRUB_REGISTER];
    patches.extend_from_slice(mutant);
    let mut command = scrubbed_node(name, &source, &patches)?;
    let (master, slave_name) = open_pty();
    let mut filled = if fill { Some(fill_terminal(&slave_name)) } else { None };
    let slave = open_slave(&slave_name);
    if let Some(filler) = filled.as_mut() {
        assert!(terminal_full(filler), "{name}: the terminal took a byte after it was filled");
    }
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::from(slave)).spawn().unwrap();
    drop(command);
    let (out, out_reader) = collect(child.stdout.take().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let shown = if fill { None } else { Some(echo(&master, stop.clone())) };
    let start = Instant::now();
    let mut ended = false;
    while start.elapsed() < Duration::from_secs(5) {
        if child.try_wait().unwrap().is_some() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !ended {
        let _ = child.kill();
    }
    // Reaped on every path (a status `try_wait` already took is given again).
    child.wait().unwrap();
    // The filler closes only now, after the program: its close can flush.
    drop(filled);
    let _ = out_reader.join();
    assert!(String::from_utf8_lossy(&out.lock().unwrap()).contains("before-fatal"), "{name}: never ran");
    let mut text = String::new();
    if let Some((bytes, reader)) = shown {
        // The reader runs on its own: it gets until the line shows, or
        // 5 s, before it is stopped.
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline
            && !String::from_utf8_lossy(&bytes.lock().unwrap()).contains("fatal-line-shown")
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        stop.store(true, Ordering::SeqCst);
        let _ = reader.join();
        text = String::from_utf8_lossy(&bytes.lock().unwrap()).into_owned();
    }
    drop(master);
    Some((ended, text))
}

/// The test copy's fatal path with no reopen of the terminal, as on macOS
/// or for a terminal another user owns: the line goes through `fs.write`.
const FATAL_NO_REOPEN: (&str, &str) = ("  if (!$cgLinux) return -1;\n", "  return -1;\n");

/// The test copy's `fs.write` route with every write at most 7 bytes, so
/// each is short.
const FATAL_SHORT_WRITES: (&str, &str) = (
    "    $fsWrite(fd, view, at, end - at, null, (err, written) => {",
    "    $fsWrite(fd, view, at, end - at > 7 ? 7 : end - at, null, (err, written) => {",
);

#[test]
fn on_node_the_fatal_path_ends_with_a_full_terminal_and_shows_on_a_read_one() {
    // As the host is: Linux reopens the terminal, macOS writes through
    // `fs.write`; on both, the line shows on a read terminal and a full
    // one still lets the program end.
    let Some((ended, _)) = fatal_on_a_terminal("scrub-fatal-tty-full", true, &[]) else { return };
    assert!(ended, "the fatal stop never came with the terminal full");
    let (ended, shown) = fatal_on_a_terminal("scrub-fatal-tty-read", false, &[]).unwrap();
    assert!(ended, "the fatal stop never came with the terminal read");
    assert!(shown.contains("fatal-line-shown"), "the fatal line did not show on the terminal: {shown:?}");
    // With no reopen, on any host: the line still shows, and a full
    // terminal still ends within the bound.
    let (ended, _) = fatal_on_a_terminal("scrub-fatal-tty-full-later", true, &[FATAL_NO_REOPEN]).unwrap();
    assert!(ended, "the fatal stop never came with the terminal full and no reopen");
    let (ended, shown) =
        fatal_on_a_terminal("scrub-fatal-tty-read-later", false, &[FATAL_NO_REOPEN]).unwrap();
    assert!(ended, "the fatal stop never came with the terminal read and no reopen");
    assert!(shown.contains("fatal-line-shown"), "no reopen: the fatal line did not show: {shown:?}");
    // With no reopen and every `fs.write` short (7
    // bytes at most), the whole diagnostic still shows; mutant: the rest
    // dropped after the first short write.
    let line = "lsc: runtime error on the node target: fatal-line-shown";
    let (ended, shown) =
        fatal_on_a_terminal("scrub-fatal-tty-short", false, &[FATAL_NO_REOPEN, FATAL_SHORT_WRITES]).unwrap();
    assert!(ended, "the fatal stop never came with short writes");
    assert!(shown.contains(line), "short writes: the whole diagnostic did not show: {shown:?}");
    let mutant = [
        FATAL_NO_REOPEN,
        FATAL_SHORT_WRITES,
        ("      at += written;\n      stepOrFinish();\n", "      finish();\n"),
    ];
    let (_, shown) = fatal_on_a_terminal("scrub-fatal-tty-short-mutant", false, &mutant).unwrap();
    assert!(!shown.contains(line), "mutant fatal-short-write survived");
    println!("mutant fatal-short-write: caught");
    // Mutants: the terminal's own blocking descriptor; the line skipped
    // where no reopen is had; the `fs.write` route with no 100 ms bound.
    let mutant = [("  const to = $scrubFatalFd(fd);\n", "  const to = fd;\n")];
    let (ended, _) = fatal_on_a_terminal("scrub-fatal-tty-full-mutant", true, &mutant).unwrap();
    assert!(!ended, "mutant fatal-tty-blocking survived");
    println!("mutant fatal-tty-blocking: caught");
    let mutant = [
        FATAL_NO_REOPEN,
        (
            "  if (to < 0) return $scrubFatalWriteLater(fd, u8, offset, length, finish);\n",
            "  if (to < 0) return false;\n",
        ),
    ];
    let (_, shown) = fatal_on_a_terminal("scrub-fatal-tty-skip-mutant", false, &mutant).unwrap();
    assert!(!shown.contains("fatal-line-shown"), "mutant fatal-skip-silent survived");
    println!("mutant fatal-skip-silent: caught");
    // And the `fs.write` route not counted as the event loop's: the
    // scheduler blocks for the program's sleep, so neither the write's
    // callback nor the bound runs.
    let mutant = [
        FATAL_NO_REOPEN,
        ("  $loopPending += 1;\n  $setTimeout(finish, 100);\n", "  $setTimeout(finish, 100);\n"),
    ];
    let (ended, _) = fatal_on_a_terminal("scrub-fatal-tty-blocks-mutant", false, &mutant).unwrap();
    assert!(!ended, "mutant fatal-later-blocks survived");
    println!("mutant fatal-later-blocks: caught");
    let mutant = [FATAL_NO_REOPEN, ("  $setTimeout(finish, 100);\n", "")];
    let (ended, _) = fatal_on_a_terminal("scrub-fatal-tty-later-mutant", true, &mutant).unwrap();
    assert!(!ended, "mutant fatal-later-unbounded survived");
    println!("mutant fatal-later-unbounded: caught");
}
