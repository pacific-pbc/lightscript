//! The OS sandbox for grants (runtime/sandbox.lsc; settled Oct 1 2026): a capability the grants leave out
//! fails at the OS too, not only in the language. Each test builds real programs with the lsc under test,
//! then starts them under the rules (`Launch`) through LightScript's own start, `proc.start(confine:)`, in
//! a small launcher built with the same lsc, or through `lsc run --os-sandbox`. Their launch through the
//! Rust lsc's `os_sandbox::confine` went with the Rust lsc's sources. A program run under fewer grants than
//! its `main` lists stands for a patched binary or a runtime bug: the language would let it act, and the OS
//! refuses. Linux only, where the kernel has Landlock (5.13 or later) and seccomp: elsewhere each test says
//! why it ran nothing.
#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use patched_runtime::{Change, patched_lsc};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("os-sandbox").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(cache_of(&dir));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Prints each of `proc.sandboxWarnings`' lines for grants with `fs`, so
/// with `fs.write`: none where the kernel has Landlock and seccomp and its
/// Landlock lets a file move into another folder (ABI 2, Linux 5.19).
const SANDBOX_PROBE: &str = "fn main[proc, log]() -> null | IoError:\n  grants = proc.grantsOf([\"fs\"], best_effort: true)!\n  for warning in proc.sandboxWarnings(grants):\n    log(warning)\n  null\n";

/// `SANDBOX_PROBE`'s lines on this kernel, built with the lsc under test
/// and run once per process.
fn sandbox_warnings() -> &'static [String] {
    static WARNINGS: OnceLock<Vec<String>> = OnceLock::new();
    WARNINGS.get_or_init(|| {
        let dir = workspace(&format!("sandbox-probe-{}", std::process::id()));
        let probe = build(&dir, "probe", SANDBOX_PROBE);
        let out = Command::new(&probe).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "the sandbox probe: {}", text(&out.stderr));
        text(&out.stdout).lines().map(str::to_string).collect()
    })
}

/// Whether this test runs in CI: `CI` (Bazel's tests and our CI's steps set it), `LSC_CI_RUN` (our CI's
/// nextest parts, `runKindVar`) or `LSC_CI_SLICE` (every CI step, its reruns
/// included, `laneEnv`), so a case that can't run there fails instead of skipping, on its rerun too.
fn in_ci() -> bool {
    ["CI", "LSC_CI_RUN", "LSC_CI_SLICE"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// Whether this kernel can hold the tests' rules; else says why not. The
/// one warning it may give is for a move into another folder before
/// Landlock ABI 2.
fn sandbox_here(test: &str) -> bool {
    let missing: Vec<&String> = sandbox_warnings().iter().filter(|w| !w.contains("(EXDEV)")).collect();
    if !missing.is_empty() {
        // In CI a skip would pass silently (nextest hides a passing
        // test's stderr), so a host without Landlock or seccomp fails
        // instead: CI is the probe of its lanes' kernels.
        if in_ci() {
            panic!("{test}: this CI lane can't hold the OS sandbox's rules: {missing:?}");
        }
        eprintln!("{test}: skipped: {missing:?}");
        return false;
    }
    true
}

/// `source` built as `dir/<name>` with the lsc under test.
fn build(dir: &Path, name: &str, source: &str) -> PathBuf {
    build_with(Path::new(lsc_test_compiler::path()), dir, name, source)
}

/// `build`, with the lsc at `compiler`.
fn build_with(compiler: &Path, dir: &Path, name: &str, source: &str) -> PathBuf {
    let file = dir.join(format!("{name}.lsc"));
    std::fs::write(&file, source).unwrap();
    let out = dir.join(name);
    let built = Command::new(compiler)
        .args(["build", file.to_str().unwrap(), "-o", out.to_str().unwrap()])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "lsc build {name}: {}", text(&built.stderr));
    out
}

/// How a case starts its program under the rules for its capabilities.
#[derive(Clone, Copy, Debug)]
enum Launch {
    /// `proc.start(confine:)`, in `LAUNCHER`.
    LightScript,
}

const LAUNCHES: [Launch; 1] = [Launch::LightScript];

/// The launcher: its first argument is the capabilities, comma-separated,
/// with a leading `+` for `best_effort: true` and then a leading `^` for
/// `keep_out_starter`, which leaves the launcher's own folder out of
/// `fs.write`; its second the program;
/// the rest the program's arguments. It prints each of
/// `proc.sandboxWarnings`' lines on stderr, then starts the program under
/// `confine:` with this process's environment (`inherit: true`, which the
/// cut without `env` narrows), working directory and standard streams
/// (`terminal: true`), and exits with its status. A start that fails is
/// main's error: its line on stderr, and status 1.
const LAUNCHER: &str = "fn main[proc, args, env, stdio, log]() -> int in 0..255 | IoError:
  words = args.list()
  let spec = words.get(0) ?: \"\"
  best = spec.startsWith(\"+\")
  if best: now spec = spec.slice(1, spec.length()) ?: \"\"
  starter = spec.startsWith(\"^\")
  if starter: now spec = spec.slice(1, spec.length()) ?: \"\"
  mut names: List<str> = []
  for name in spec.split(\",\"):
    if name != \"\": now names.push(name)
  mut grants = proc.grantsOf(names, best_effort: best)!
  now grants.keep_out_starter = starter
  for warning in proc.sandboxWarnings(grants):
    log.error(\"warning: \" + warning)
  program = words.get(1) ?: \"\"
  rest = words.slice(2, words.length()) ?: []
  started <= proc.start(program, args: rest, inherit: true, terminal: true, confine: grants)
  child = started!
  code <= child.wait()
  status = code!
  if status >= 0 and status <= 255: return status
  1
";

/// `LAUNCHER`, built in `dir` the first time a case there needs it.
fn launcher(dir: &Path) -> PathBuf {
    let built = dir.join("launcher");
    if built.exists() { built } else { build(dir, "launcher", LAUNCHER) }
}

/// The workspace of case `name` for `launch`.
fn workspace_for(name: &str, launch: Launch) -> PathBuf {
    workspace(&format!("{name}-{launch:?}"))
}

/// `program` with `args`, in `dir`, under the OS rules for `capabilities`.
fn run_confined(launch: Launch, program: &Path, args: &[&str], dir: &Path, capabilities: &[&str]) -> Output {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir);
    confined(launch, command, capabilities, None)
}

/// `command`, which starts its program in its working directory, with
/// `stdin` where one is given, under the OS rules for `capabilities`, as
/// `launch` starts it. The one warning a kernel with Landlock and seccomp
/// gives is for a move into another folder before Landlock ABI 2.
fn confined(launch: Launch, command: Command, capabilities: &[&str], stdin: Option<std::fs::File>) -> Output {
    match launch {
        Launch::LightScript => {
            let dir = command.get_current_dir().expect("a case's working directory").to_path_buf();
            let mut through = launched(&dir, &command, &capabilities.join(","));
            if let Some(stdin) = stdin {
                through.stdin(stdin);
            }
            let out = through.output().unwrap();
            let said = text(&out.stderr);
            let unexpected: Vec<&str> =
                said.lines().filter(|l| l.starts_with("warning: ") && !l.contains("(EXDEV)")).collect();
            assert!(unexpected.is_empty(), "{unexpected:?}");
            out
        }
    }
}

/// `LAUNCHER` in `dir`, starting `command`'s program with its arguments,
/// working directory and environment, under `spec` (`LAUNCHER`'s first
/// argument).
fn launched(dir: &Path, command: &Command, spec: &str) -> Command {
    launched_by(&launcher(dir), dir, command, spec)
}

/// `launched`, through the launcher at `launcher`.
fn launched_by(launcher: &Path, dir: &Path, command: &Command, spec: &str) -> Command {
    let mut through = Command::new(launcher);
    through.arg(spec).arg(command.get_program()).args(command.get_args()).current_dir(dir);
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => through.env(name, value),
            None => through.env_remove(name),
        };
    }
    through
}

/// bash running `script` in `dir`, under the OS rules for `capabilities`,
/// which need `fs.read` and `proc`: bash is linked dynamically, and the
/// kernel opens its loader to `exec` it. `None` where there is no bash.
fn bash(
    launch: Launch,
    script: &str,
    dir: &Path,
    capabilities: &[&str],
    env: &[(&str, &str)],
) -> Option<Output> {
    let command = bash_command(script, dir, env)?;
    Some(confined(launch, command, capabilities, None))
}

fn bash_command(script: &str, dir: &Path, env: &[(&str, &str)]) -> Option<Command> {
    if !Path::new("/bin/bash").exists() {
        eprintln!("skipped: no /bin/bash");
        return None;
    }
    let mut command = Command::new("/bin/bash");
    command.args(["-c", script]).current_dir(dir).envs(env.iter().copied());
    Some(command)
}

const WRITE: &str = "fn main[fs, log]() -> null | IoError:\n  await fs.writeText(\"out.txt\", \"x\")!\n  log(\"wrote\")\n  null\n";

const CONNECT: &str = "fn main[net, log]() -> null | IoError:\n  stream <= net.connect(\"127.0.0.1\", Port(9))\n  stream!\n  log(\"connected\")\n  null\n";

const START: &str = "fn main[proc, log]() -> null | IoError:\n  child <= proc.start(\"/bin/echo\", args: [\"started\"])\n  code <= child!.wait()\n  log(code!)\n  null\n";

const LISTEN_UNIX: &str = "fn main[listen, log]() -> null | IoError:\n  server <= listen.unix(\"s.sock\")\n  server!\n  log(\"listening\")\n  null\n";

const READ_STDIN: &str = "fn main[fs.read, log]() -> null | IoError:\n  text <= fs.readTextStrict(\"/proc/self/fd/0\")\n  log(text!.trim())\n  null\n";

/// Prints the text of the file its first argument names.
const READ_ARG: &str = "fn main[fs.read, args, log]() -> null | IoError:\n  path = args.list().get(0) ?: \"\"\n  text <= fs.readTextStrict(path)\n  log(text!.trim())\n  null\n";

/// Appends a line, "more", to the file its first argument names.
const APPEND_ARG: &str = "fn main[fs.write, args]() -> null | IoError:\n  path = args.list().get(0) ?: \"\"\n  await fs.appendText(path, \"more\\n\")!\n  null\n";

const MOVE: &str = "fn main[fs, log]() -> null | IoError:\n  await fs.writeText(\"a/x\", \"x\")!\n  await fs.rename(\"a/x\", \"b/x\")!\n  log(\"moved\")\n  null\n";

/// Starts the program its first argument names, with `proc` and `fs.read`
/// but no `fs.write`, and prints whether it exists and its exit code.
const PARENT: &str = "fn main[proc, fs.read, log, args]() -> null | IoError:\n  path = args.list().get(0) ?: \"missing\"\n  found <= fs.exists(path)\n  log(found!)\n  child <= proc.start(path, args: [])\n  code <= child!.wait()\n  log(code!)\n  null\n";

/// A program does all it did before under the rules for its own `main`:
/// threads, a file read, the account's name from /etc/passwd, the CPU count
/// from its cgroup, and output; and one with no file grant at all still
/// starts, since the rules leave it its own file, /dev/null and /proc/<pid>.
#[test]
fn a_program_runs_as_before_under_the_rules_for_its_own_grants() {
    if !sandbox_here("a_program_runs_as_before_under_the_rules_for_its_own_grants") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("own-grants", launch);
        let hello = build(&dir, "hello", "fn main[log]():\n  log(\"hello\")\n");
        let out = run_confined(launch, &hello, &[], &dir, &["log"]);
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "hello\n", "{launch:?}");

        std::fs::write(dir.join("in.txt"), "read me\n").unwrap();
        let busy = build(
            &dir,
            "busy",
            "fn main[fs.read, log, env, task]() -> null | IoError:\n  t = task env.cpuCount()\n  n <= t\n  text <= fs.readTextStrict(\"in.txt\")\n  log(text!.trim())\n  log(env.userName() != null)\n  log(n > 0)\n  null\n",
        );
        let free = Command::new(&busy).current_dir(&dir).output().unwrap();
        assert!(free.status.success(), "{}", text(&free.stderr));
        let confined = run_confined(launch, &busy, &[], &dir, &["fs.read", "log", "env", "task"]);
        assert!(confined.status.success(), "{launch:?}: {}", text(&confined.stderr));
        assert_eq!(text(&confined.stdout), text(&free.stdout), "{launch:?}");
        assert!(text(&confined.stdout).starts_with("read me\n"), "{launch:?}: {}", text(&confined.stdout));
    }
}

/// A denied path: a program that writes a file, run under rules that grant
/// no `fs`, gets EACCES from the kernel (a `PermissionError`) and writes
/// nothing. Under rules that
/// grant `fs` it writes.
#[test]
fn a_write_the_grants_leave_out_fails_at_the_os() {
    if !sandbox_here("a_write_the_grants_leave_out_fails_at_the_os") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("write", launch);
        let write = build(&dir, "write", WRITE);
        let denied = run_confined(launch, &write, &[], &dir, &["log"]);
        assert!(!denied.status.success(), "{launch:?}");
        assert!(
            text(&denied.stderr).starts_with("PermissionError: "),
            "{launch:?}: {}",
            text(&denied.stderr)
        );
        assert!(!dir.join("out.txt").exists(), "{launch:?}");

        let granted = run_confined(launch, &write, &[], &dir, &["fs", "log"]);
        assert!(granted.status.success(), "{launch:?}: {}", text(&granted.stderr));
        assert_eq!(text(&granted.stdout), "wrote\n", "{launch:?}");
        assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), "x", "{launch:?}");

        // `fs.read` alone reads but does not write.
        std::fs::remove_file(dir.join("out.txt")).unwrap();
        let read_only = run_confined(launch, &write, &[], &dir, &["fs.read", "log"]);
        assert!(
            text(&read_only.stderr).starts_with("PermissionError: "),
            "{launch:?}: {}",
            text(&read_only.stderr)
        );
        assert!(!dir.join("out.txt").exists(), "{launch:?}");
    }
}

/// A denied system call: a program that connects, run under rules that
/// grant neither `net` nor `listen`, gets EPERM from `socket` itself, so it
/// never reaches the network. Under rules that grant `net` it reaches the
/// port (refused or not, it is no longer EPERM).
#[test]
fn a_socket_the_grants_leave_out_fails_at_the_os() {
    if !sandbox_here("a_socket_the_grants_leave_out_fails_at_the_os") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("socket", launch);
        let connect = build(&dir, "connect", CONNECT);
        let denied = run_confined(launch, &connect, &[], &dir, &["log"]);
        assert!(!denied.status.success(), "{launch:?}");
        assert!(
            text(&denied.stderr).contains("operation not permitted (EPERM)"),
            "{launch:?}: {}",
            text(&denied.stderr)
        );

        let granted = run_confined(launch, &connect, &[], &dir, &["net", "log"]);
        let said = text(&granted.stdout) + &text(&granted.stderr);
        assert!(!said.contains("EPERM") && !said.contains("EACCES"), "{launch:?}: {said}");
    }
}

/// Starting a program: without `proc`, the rules let the program `exec`
/// only its own file, so `proc.start` gets EACCES; below Landlock ABI 6
/// the filter refuses the start's `clone` first (limit 6), so it gets
/// EPERM. With `proc` it starts.
#[test]
fn a_start_the_grants_leave_out_fails_at_the_os() {
    if !sandbox_here("a_start_the_grants_leave_out_fails_at_the_os") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("start", launch);
        let start = build(&dir, "start", START);
        let denied = run_confined(launch, &start, &[], &dir, &["log"]);
        assert!(!denied.status.success(), "{launch:?}");
        let refusal =
            if landlock_abi() < 6 { "operation not permitted (EPERM)" } else { "permission denied (EACCES)" };
        assert!(text(&denied.stderr).contains(refusal), "{launch:?}: {}", text(&denied.stderr));

        let granted = run_confined(launch, &start, &[], &dir, &["proc", "log"]);
        assert!(granted.status.success(), "{launch:?}: {}", text(&granted.stderr));
        assert_eq!(text(&granted.stdout), "0\n", "{launch:?}");
    }
}

/// The widest grants that still narrow the file system, `fs.write`,
/// `proc`, `net`, `env` and `env.host` without `fs.read`, maximize the
/// fixed Landlock rule count, up to 19 of the block's 20 depending on
/// available paths (runtime/sandbox.lsc, `ruleCapacity`; 17 on a host
/// without /libx32 whose cgroup2 mount is /sys/fs/cgroup). This smoke test
/// exercises representative operations: the child writes, starts
/// /bin/echo, reads its user's name (the same name an unconfined run reads), the
/// host's memory, load and boot time and its cgroup's limits, resolves
/// localhost and connects to the test's listener. It does not
/// show each rule alone (with `proc`, the /etc rule also covers the
/// resolver files and /etc/passwd), and it does not fill a table;
/// `a_full_sandbox_table_fails_the_start_by_name` does that.
const WIDEST: &str = "fn main[fs.write, proc, net, env, env.host, args, log]() -> null | IoError:
  await fs.writeText(\"out.txt\", \"written\")!
  child <= proc.start(\"/bin/echo\", args: [\"started\"])
  code <= child!.wait()
  log(f'start ${code!}')
  log(f'user ${env.userName() ?: \"none\"}')
  m <= env.memory()
  l <= env.load()
  b <= env.bootMs()
  c <= env.limits()
  if m is IoError: log(f'memory ${m.message}')
  if c is IoError: log(f'limits ${c.message}')
  log(f'host ${m is HostMemory} ${l is LoadAverages} ${b is int} ${c is HostLimits}')
  n = int.parse(args.list().get(0) ?: \"\")
  if n is int and n >= 1 and n <= 65535:
    s <= net.connect(\"localhost\", Port(n))
    if s is IoError:
      log(f'connect ${s.message}')
    else:
      log(\"connect ok\")
  null
";

#[test]
fn the_widest_grants_that_still_narrow_fit_and_work() {
    if !sandbox_here("the_widest_grants_that_still_narrow_fit_and_work") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("widest", launch);
        let widest = build(&dir, "widest", WIDEST);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let free = Command::new(&widest).arg(&port).current_dir(&dir).output().unwrap();
        assert!(free.status.success(), "{}", text(&free.stderr));
        let user = text(&free.stdout).lines().find(|l| l.starts_with("user ")).unwrap().to_string();
        let out = run_confined(
            launch,
            &widest,
            &[&port],
            &dir,
            &["fs.write", "proc", "net", "env", "env.host", "args", "log"],
        );
        let said = text(&out.stdout);
        assert!(out.status.success(), "{launch:?}: {said}{}", text(&out.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), "written", "{launch:?}");
        assert!(said.contains("start 0\n"), "{launch:?}: {said}");
        assert!(said.contains(&format!("{user}\n")), "{launch:?}: {said}");
        assert!(said.contains("host true true true true\n"), "{launch:?}: {said}");
        assert!(said.contains("connect ok\n"), "{launch:?}: {said}");
    }
}

/// The host's target, for lsc's stage 1, whose bare form builds for
/// x86_64 Linux unless told: the tests' shared word for it
/// (tests/support/lsc_build.rs, `HOST_TARGET`).
use shared_lsc::HOST_TARGET;

/// Started with its own build path, this program starts itself confined
/// to `log` with argument `child`, on which it only says `child ran`. The
/// fixed plan attempts rules for /dev/null, /sys/fs/cgroup and the
/// executable; its filter needs 30 denied calls and 80 instructions on
/// x86_64, or 24 denied calls and 73 instructions on arm64, at Landlock
/// ABI 6 and later (`capacity_needs`). Then it says
/// how the start ended: `started`, or whether
/// the error is an `OtherIoError`, its message, and whether this process
/// holds the same number of descriptors as before the start, so the failed
/// start closed what it opened.
const CONFINED_START: &str = "fn fds[fs.read]() -> int:
  listed <= fs.list(\"/proc/self/fd\")
  if listed is IoError: return -1
  listed.length()

fn main[proc, args, fs.read, stdio, log]():
  words = args.list()
  me = words.get(0) ?: \"\"
  if me == \"child\":
    print(\"child ran\")
    return
  g = proc.grantsOf([\"log\"], best_effort: false)
  if g is IoError:
    print(f'grants ${g.message}')
    return
  before <= fds()
  started <= proc.start(me, args: [\"child\"], terminal: true, confine: g)
  if started is IoError:
    print(f'other ${started is OtherIoError}')
    print(started.message)
    after <= fds()
    print(f'fds kept ${before == after and before > 0}')
  else:
    s <= started.wait()
    print(\"started\")
";

/// What `CONFINED_START` needs of `deniedCapacity` and `filterCapacity` on this target and kernel:
/// x86_64 denies 30 calls in 80 instructions, arm64, which lacks six of the metadata calls
/// (runtime/sandbox.lsc, `metadataNumber`) and the x32 check, 24 in 73, the 18 IPC jumps included;
/// below Landlock ABI 6 the signal checks and limit 6 add 1 denied call (3 on x86_64, with fork and
/// vfork) and 22 instructions (24 on x86_64). The test sets each capacity to exactly that, which
/// starts the child, and to one below, which refuses it.
fn capacity_needs() -> (u32, u32) {
    let below_six = landlock_abi() < 6;
    let (denied, filter) = if cfg!(target_arch = "aarch64") { (24, 55) } else { (30, 62) };
    // And, without `proc`, the System V IPC and message queue checks: 18
    // jumps on every ABI (limit 7). Below ABI 6, limit 6's checks too: 2
    // jumps and 2 instructions, and x86_64's fork and vfork denied.
    let forks = if cfg!(target_arch = "aarch64") { 0 } else { 2 };
    (denied + if below_six { 1 + forks } else { 0 }, filter + 18 + if below_six { 18 + 4 + forks } else { 0 })
}

/// `fn <name>() -> int:` returning `value`, as runtime/sandbox.lsc writes
/// a capacity, for a `Change`'s replacement.
fn capacity_text(name: &str, value: u32) -> &'static str {
    Box::leak(format!("fn {name}() -> int:\n  {value}\n").into_boxed_str())
}

/// `CONFINED_START` built by `compiler` in `dir` and run with its own
/// path: its output and its errors.
fn confined_start_with(dir: &Path, compiler: &Path) -> String {
    std::fs::write(dir.join("main.lsc"), CONFINED_START).unwrap();
    let built = Command::new(compiler)
        .args(["--dev", "--target", HOST_TARGET, "main.lsc", "-o", "main"])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let main = dir.join("main");
    let out = Command::new(&main).arg(&main).current_dir(dir).output().unwrap();
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

/// A sandbox table that is full fails the start with a named
/// error, never a silent drop. No grant set fills a table today, so each
/// case lowers one capacity in a patched runtime below what
/// `CONFINED_START` needs on the selected target: the start must fail with
/// that table's message, as an `OtherIoError`.
/// Before a fix, a full rule table dropped the rule (the child's start was
/// refused as a bare EACCES) and a full denied-call list dropped the
/// denial, so the call was allowed. The unpatched runtime starts it.
#[test]
fn a_full_sandbox_table_fails_the_start_by_name() {
    if !sandbox_here("a_full_sandbox_table_fails_the_start_by_name") {
        return;
    }
    let rules = "confine: the grants need more Landlock rules than the sandbox holds (20), so the child is not started rather than started without one";
    let filter = "confine: the grants need more denied calls (40) or filter instructions (128) than the seccomp filter holds, so the child is not started rather than started with a call allowed";
    let (denied_need, filter_need) = capacity_needs();
    let cases: [(&str, Change, &str); 4] = [
        (
            "rules",
            Change {
                file: "sandbox.lsc",
                old: "fn ruleCapacity() -> int:\n  20\n",
                new: "fn ruleCapacity() -> int:\n  0\n",
            },
            rules,
        ),
        (
            "denied",
            Change {
                file: "sandbox.lsc",
                old: "fn deniedCapacity() -> int:\n  40\n",
                new: capacity_text("deniedCapacity", denied_need - 1),
            },
            filter,
        ),
        // Full after the second call: each later one must keep the -1.
        (
            "denied-early",
            Change {
                file: "sandbox.lsc",
                old: "fn deniedCapacity() -> int:\n  40\n",
                new: "fn deniedCapacity() -> int:\n  2\n",
            },
            filter,
        ),
        (
            "filter",
            Change {
                file: "sandbox.lsc",
                old: "fn filterCapacity() -> int:\n  128\n",
                new: capacity_text("filterCapacity", filter_need - 1),
            },
            filter,
        ),
    ];
    let dir = workspace("full-plain");
    let plain = patched_lsc(&dir, &[]);
    assert_eq!(confined_start_with(&dir, &plain), "child ran\nstarted\n");
    for (name, change, message) in cases {
        let dir = workspace(&format!("full-{name}"));
        let compiler = patched_lsc(&dir, &[&change]);
        let said = confined_start_with(&dir, &compiler);
        assert!(said.starts_with("other true\n"), "{name}: {said}");
        assert!(said.contains(message), "{name}: {said}");
        assert!(!said.contains("child ran"), "{name}: the child ran: {said}");
        assert!(said.ends_with("fds kept true\n"), "{name}: {said}");
    }
    // At exactly what the start needs, it starts: the edge is the need,
    // not one past it.
    for (name, old, value) in [
        ("denied-edge", "fn deniedCapacity() -> int:\n  40\n", capacity_text("deniedCapacity", denied_need)),
        ("filter-edge", "fn filterCapacity() -> int:\n  128\n", capacity_text("filterCapacity", filter_need)),
    ] {
        let dir = workspace(&format!("full-{name}"));
        let compiler = patched_lsc(&dir, &[&Change { file: "sandbox.lsc", old, new: value }]);
        assert_eq!(confined_start_with(&dir, &compiler), "child ran\nstarted\n", "{name}");
    }
}

/// A child inherits the rules: a program granted `proc` and `fs.read`
/// starts the writer, which lists `fs` in its own `main`, and the kernel
/// still refuses the child's write. Run with no sandbox, the same child
/// writes.
#[test]
fn a_child_the_program_starts_gets_no_more_than_the_program() {
    if !sandbox_here("a_child_the_program_starts_gets_no_more_than_the_program") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("child", launch);
        let write = build(&dir, "write", WRITE);
        let parent = build(&dir, "parent", PARENT);
        let writer = write.to_str().unwrap();
        let confined = run_confined(launch, &parent, &[writer], &dir, &["proc", "fs.read", "log", "args"]);
        assert!(confined.status.success(), "{launch:?}: {}", text(&confined.stderr));
        assert_eq!(text(&confined.stdout), "true\n1\n", "{launch:?}: the child's write fails");
        assert!(!dir.join("out.txt").exists(), "{launch:?}");

        let free = Command::new(&parent).arg(writer).current_dir(&dir).output().unwrap();
        assert!(free.status.success(), "{}", text(&free.stderr));
        assert_eq!(text(&free.stdout), "true\n0\n");
        assert!(dir.join("out.txt").exists());
    }
}

/// The cache home of `lsc` in `dir`: beside it, not in it, since a
/// confined program's `fs.write` leaves out lsc's folder and the folders
/// on the way to it, where it can make no new file (runtime/sandbox.lsc,
/// `sandboxBeside`).
fn cache_of(dir: &Path) -> PathBuf {
    PathBuf::from(format!("{}.cache", dir.display()))
}

/// `lsc` in `dir`, with a cache of its own (`cache_of`).
fn lsc(dir: &Path, args: &[&str]) -> Output {
    lsc_with(dir, args, &[])
}

/// `lsc` in `dir`, with a cache of its own and `env` set.
fn lsc_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", cache_of(dir))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

/// `lsc run --os-sandbox` holds the program to the capabilities its own `main` lists, and each
/// child it starts too: the parent, with `fs.read` but no `fs.write`, starts the writer, whose
/// write the kernel refuses. Without the flag the same child writes. The writer run with the flag
/// has its own `fs`, and writes. lsc runs it itself: its build child writes `main`'s grants, and
/// the run starts the program with `proc.start`'s `confine:`.
#[test]
fn lsc_run_with_the_flag_holds_the_program_and_its_children_to_main() {
    if !sandbox_here("lsc_run_with_the_flag_holds_the_program_and_its_children_to_main") {
        return;
    }
    let dir = workspace("lsc-run");
    let write = build(&dir, "write", WRITE);
    let writer = write.to_str().unwrap();
    std::fs::write(dir.join("parent.lsc"), PARENT).unwrap();
    let confined = lsc(&dir, &["run", "--os-sandbox", "parent.lsc", "--", writer]);
    assert!(confined.status.success(), "{}", text(&confined.stderr));
    assert!(!text(&confined.stderr).contains("--os-sandbox"), "{}", text(&confined.stderr));
    assert_eq!(text(&confined.stdout), "true\n1\n", "the child's write fails");
    assert!(!dir.join("out.txt").exists());

    let free = lsc(&dir, &["run", "parent.lsc", "--", writer]);
    assert!(free.status.success(), "{}", text(&free.stderr));
    assert_eq!(text(&free.stdout), "true\n0\n");
    assert!(dir.join("out.txt").exists());

    std::fs::remove_file(dir.join("out.txt")).unwrap();
    let own = lsc(&dir, &["run", "--os-sandbox", "write.lsc"]);
    assert!(own.status.success(), "{}", text(&own.stderr));
    assert_eq!(text(&own.stdout), "wrote\n");
}

/// Lists `fs.read` as optional, prints whether it holds it, then starts the program its first
/// argument names with the rest, and prints the child's exit code.
const OPTIONAL_PARENT: &str = "fn main[proc, log, args, fs.read?]() -> null | IoError:\n  if fs.read != null:\n    log(\"present\")\n  else:\n    log(\"absent\")\n  words = args.list()\n  child <= proc.start(words.get(0) ?: \"missing\", args: words.slice(1, words.length()) ?: [])\n  code <= child!.wait()\n  log(code!)\n  null\n";

/// An optional capability of `main` that no `--grant` gives is absent, and gets no OS rule either.
/// `lsc run --os-sandbox` of a `main[proc, log, args, fs.read?]` granted only `proc`, `log` and
/// `args` starts a child that the kernel refuses a file read, as for a `main[proc, log, args]`,
/// both on the run that builds it (the build's `--main-grants` file) and on the next, a cache hit
/// (the rules from the sources the run read). Granted `fs.read` too, or with no grants, where
/// `fs.read?` is present, the child reads. The child is `head -c 0 <file>`, which opens the file
/// and prints nothing: a system program `proc` may start, where a program in the test's folder
/// could not be started without a file rule.
#[test]
fn lsc_run_with_the_flag_gives_a_left_out_optional_capability_no_os_rule() {
    if !sandbox_here("lsc_run_with_the_flag_gives_a_left_out_optional_capability_no_os_rule") {
        return;
    }
    let dir = workspace("lsc-run-optional");
    std::fs::write(dir.join("in.txt"), "read me\n").unwrap();
    let file = dir.join("in.txt");
    let file = file.to_str().unwrap();
    let reader = "/usr/bin/head";
    std::fs::write(dir.join("parent.lsc"), OPTIONAL_PARENT).unwrap();
    let env = [("LSC_RUN_CACHE_LOG", "1")];
    let grants = ["--grant", "proc", "--grant", "log", "--grant", "args"];
    let mut absent = vec!["run", "--os-sandbox"];
    absent.extend(grants);
    absent.extend(["parent.lsc", "--", reader, "-c", "0", file]);
    for (round, hit) in [("fresh", false), ("cached", true)] {
        let out = lsc_with(&dir, &absent, &env);
        assert!(out.status.success(), "{round}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "absent\n1\n",
            "{round}: the child's read fails: {}",
            text(&out.stderr)
        );
        assert_eq!(text(&out.stderr).contains("lsc run: cache hit\n"), hit, "{round}: {}", text(&out.stderr));
    }

    let mut present = vec!["run", "--os-sandbox", "--grant", "fs.read"];
    present.extend(grants);
    present.extend(["parent.lsc", "--", reader, "-c", "0", file]);
    for round in ["fresh", "cached"] {
        let out = lsc_with(&dir, &present, &env);
        assert!(out.status.success(), "{round}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "present\n0\n", "{round}: {}", text(&out.stderr));
    }

    for round in ["fresh", "cached"] {
        let free = ["run", "--os-sandbox", "parent.lsc", "--", reader, "-c", "0", file];
        let out = lsc_with(&dir, &free, &env);
        assert!(out.status.success(), "{round}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "present\n0\n", "{round}: no grants: {}", text(&out.stderr));
    }
}

/// Writes `planted` to each path its arguments name and prints, a line
/// each, `refused` (a `PermissionError`), `wrote`, or `other: ` and the
/// error. `metas:<folder>` tries each `.meta` file in the folder, and
/// `dirs:<folder>` the file `main-grants` in each entry of the folder, or
/// prints `none` where there is none. `remove:<path>` removes the path
/// instead, and prints `removed` where it could. `move:<from>><to>`
/// renames, and prints `moved` where it could. `mkdirs:<path>` makes the
/// folder and those above it, and prints `made` where it could.
const PROBE: &str = "fn removal[fs.write, log](path: str) -> null:
  removed <= fs.remove(path)
  if removed is PermissionError:
    log(\"refused\")
  elif removed is IoError:
    log(\"other: \" + removed.message)
  else:
    log(\"removed\")
  null

fn attempt[fs.write, log](path: str) -> null:
  wrote <= fs.writeText(path, \"planted\")
  if wrote is PermissionError:
    log(\"refused\")
  elif wrote is IoError:
    log(\"other: \" + wrote.message)
  else:
    log(\"wrote\")
  null

fn main[fs, args, log]() -> null | IoError:
  for word in args.list():
    metas = word.startsWith(\"metas:\")
    if metas or word.startsWith(\"dirs:\"):
      folder = word.slice(if metas: 6 else: 5, word.length()) ?: \"\"
      listed <= fs.list(folder)
      let tried = 0
      for name in listed!:
        if metas and name.endsWith(\".meta\"):
          await attempt(folder + \"/\" + name)
          now tried = tried.add(1, saturate)
        elif not metas:
          await attempt(folder + \"/\" + name + \"/main-grants\")
          now tried = tried.add(1, saturate)
      if tried == 0:
        log(\"none\")
    elif word.startsWith(\"remove:\"):
      await removal(word.slice(7, word.length()) ?: \"\")
    elif word.startsWith(\"mkdirs:\"):
      made <= fs.makeDirs(word.slice(7, word.length()) ?: \"\")
      if made is PermissionError:
        log(\"refused\")
      elif made is IoError:
        log(\"other: \" + made.message)
      else:
        log(\"made\")
    elif word.startsWith(\"move:\"):
      pair = (word.slice(5, word.length()) ?: \"\").split(\">\")
      moved <= fs.rename(pair.get(0) ?: \"\", pair.get(1) ?: \"\")
      if moved is PermissionError:
        log(\"refused\")
      elif moved is IoError:
        log(\"other: \" + moved.message)
      else:
        log(\"moved\")
    else:
      await attempt(word)
  null
";

/// `fs.write` leaves out lsc's own folder, `${XDG_CACHE_HOME:-$HOME/.cache}/lsc`: a confined
/// program granted `fs` or `fs.write` cannot write in it, nor make a file in a folder on the way to
/// it, and writes everywhere beside them. With `keep_out_starter`, the starter's own folder is left
/// out too. The launcher finds lsc's folder from `XDG_CACHE_HOME`, as lsc2's `lsc run` does.
#[test]
fn fs_write_leaves_out_lscs_folder_and_the_starters_folder() {
    if !sandbox_here("fs_write_leaves_out_lscs_folder_and_the_starters_folder") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("kept-out", launch);
        let probe = build(&dir, "probe", PROBE);
        let cache = dir.join("home-cache");
        for folder in [cache.join("lsc/run"), cache.join("other"), dir.join("work")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        for capabilities in [&["fs", "args", "log"][..], &["fs.write", "args", "log"][..]] {
            for planted in ["work/planted", "home-cache/other/planted"] {
                let _ = std::fs::remove_file(dir.join(planted));
            }
            let targets = [
                shown(cache.join("lsc/run/planted")),
                shown(cache.join("lsc/planted")),
                shown(cache.join("planted")),
                shown(cache.join("other/planted")),
                shown(dir.join("work/planted")),
            ];
            let mut command = Command::new(&probe);
            command.args(&targets).current_dir(&dir).env("XDG_CACHE_HOME", &cache);
            let out = launched(&dir, &command, &capabilities.join(",")).output().unwrap();
            assert!(out.status.success(), "{launch:?}, {capabilities:?}: {}", text(&out.stderr));
            assert_eq!(
                text(&out.stdout),
                "refused\nrefused\nrefused\nwrote\nwrote\n",
                "{launch:?}, {capabilities:?}: {}",
                text(&out.stderr)
            );
            assert!(!cache.join("lsc/run/planted").exists() && !cache.join("planted").exists(), "{launch:?}");
        }

        // The starter's own folder: the launcher's, `dir`.
        let _ = std::fs::remove_file(dir.join("work/planted"));
        let beside_starter = dir.join("work/planted");
        let mut command = Command::new(&probe);
        command.arg(&beside_starter).current_dir(&dir);
        let out = launched(&dir, &command, "^fs,args,log").output().unwrap();
        let wrote = beside_starter.exists();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "refused\n", "{launch:?}: {}", text(&out.stderr));
        assert!(!wrote, "{launch:?}");
    }
}

/// A folder removed in lsc's folder while a start walks it (runtime/sandbox.lsc, `removeSecondNames`,
/// which removes files with a second name there) fails no start. Our CI's lanes share one lsc folder, whose
/// builds add and remove folders all the time, and a folder removed between its open and its listing read
/// as ENOENT and failed the start ("confine: a Landlock rule could not be made ready"):
/// `fs_write_leaves_out_the_folders_lsc_confine_keep_out_names` was quarantined for it on Nov 24 (13 of 40
/// runs on a build host with this churn, before the fix). Here a thread makes and removes nested folders in
/// lsc's folder (`XDG_CACHE_HOME/lsc`) while 60 confined starts run: each starts and writes beside it.
#[test]
fn a_folder_removed_while_a_start_walks_lscs_folder_fails_no_start() {
    if !sandbox_here("a_folder_removed_while_a_start_walks_lscs_folder_fails_no_start") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("lsc-folder-churn", launch);
        let probe = build(&dir, "probe", PROBE);
        let cache = dir.join("home-cache");
        let lscs = cache.join("lsc");
        std::fs::create_dir_all(&lscs).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let churn = {
            let lscs = lscs.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    for i in 0..40 {
                        let deep = lscs.join(format!("d{i}/e/f"));
                        let _ = std::fs::create_dir_all(&deep);
                        let _ = std::fs::write(deep.join("x"), "x");
                    }
                    for i in 0..40 {
                        let _ = std::fs::remove_dir_all(lscs.join(format!("d{i}")));
                    }
                }
            })
        };
        let mut failed = Vec::new();
        for round in 0..60 {
            let target = dir.join("elsewhere/planted");
            let _ = std::fs::remove_file(&target);
            let mut command = Command::new(&probe);
            command.arg(&target).current_dir(&dir).env("XDG_CACHE_HOME", &cache);
            let out = launched(&dir, &command, "fs,args,log").output().unwrap();
            if !out.status.success() || text(&out.stdout) != "wrote\n" {
                failed.push(format!("round {round}: {}", text(&out.stderr)));
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        churn.join().unwrap();
        assert!(failed.is_empty(), "{launch:?}: {} of 60 starts failed: {}", failed.len(), failed.join("; "));
    }
}

/// `LSC_CONFINE_KEEP_OUT` in the starter's environment: each absolute
/// folder it names, ':'-separated, is left out of `fs.write` as lsc's
/// folder is (runtime/sandbox.lsc, `keepOutFolders`). A confined program
/// granted `fs` can't write in them, nor remove an entry of a folder on the
/// way to them, and still writes beside them; with the variable unset it writes there as before.
#[test]
fn fs_write_leaves_out_the_folders_lsc_confine_keep_out_names() {
    if !sandbox_here("fs_write_leaves_out_the_folders_lsc_confine_keep_out_names") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("keep-out-env", launch);
        let probe = build(&dir, "probe", PROBE);
        for folder in ["store/sessions/one", "store/artifacts", "store/work", "elsewhere"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("store/existing"), "kept").unwrap();
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let kept = format!("{}::{}", shown(dir.join("store/sessions")), shown(dir.join("store/artifacts")));
        let targets = [
            shown(dir.join("store/sessions/one/journal")),
            shown(dir.join("store/artifacts/blob")),
            format!("remove:{}", shown(dir.join("store/existing"))),
            shown(dir.join("store/planted")),
            shown(dir.join("store/work/planted")),
            shown(dir.join("elsewhere/planted")),
        ];
        let mut command = Command::new(&probe);
        command.args(&targets).current_dir(&dir).env("LSC_CONFINE_KEEP_OUT", &kept);
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "refused\nrefused\nrefused\nrefused\nwrote\nwrote\n",
            "{launch:?}: {}",
            text(&out.stderr)
        );
        assert!(!dir.join("store/sessions/one/journal").exists(), "{launch:?}");
        assert!(dir.join("store/existing").exists() && dir.join("store/sessions").is_dir(), "{launch:?}");

        // Unset: the same writes go through.
        let mut open = Command::new(&probe);
        open.arg(shown(dir.join("store/sessions/one/journal")))
            .current_dir(&dir)
            .env_remove("LSC_CONFINE_KEEP_OUT");
        let out = launched(&dir, &open, "fs,args,log").output().unwrap();
        assert_eq!(text(&out.stdout), "wrote\n", "{launch:?}: {}", text(&out.stderr));

        // A value the start refuses fails it, naming the variable, and
        // nothing runs: a part that is not absolute, a part of exactly
        // 4,096 bytes (the first length refused), more than 16 folders, and folders whose routes need
        // more slots than there are (symlinks on the way).
        let long = format!("/{}", "a".repeat(4095));
        let many = (0..17).map(|n| shown(dir.join(format!("many/{n}")))).collect::<Vec<_>>().join(":");
        std::fs::create_dir_all(dir.join("links")).unwrap();
        let mut chained = Vec::new();
        for folder in 0..16 {
            // A chain of 8 symlinks to each folder: 9 slots each.
            let target = dir.join(format!("chain/{folder}"));
            std::fs::create_dir_all(&target).unwrap();
            let mut previous = target.clone();
            for step in 0..8 {
                let link = dir.join(format!("links/{folder}-{step}"));
                std::os::unix::fs::symlink(&previous, &link).unwrap();
                previous = link;
            }
            chained.push(shown(previous));
        }
        let chained = chained.join(":");
        for (value, what) in [
            ("store/sessions", "a relative part"),
            (long.as_str(), "a part of exactly 4,096 bytes"),
            (many.as_str(), "17 folders"),
            (chained.as_str(), "routes past the slots"),
        ] {
            let mut refused = Command::new(&probe);
            refused
                .arg(shown(dir.join("elsewhere/second")))
                .current_dir(&dir)
                .env("LSC_CONFINE_KEEP_OUT", value);
            let out = launched(&dir, &refused, "fs,args,log").output().unwrap();
            assert!(!out.status.success(), "{launch:?}: {what} started the program");
            assert!(
                text(&out.stderr)
                    .contains("confine: LSC_CONFINE_KEEP_OUT must name at most 16 absolute folders")
                    && text(&out.stderr).contains("to fit the sandbox's slots"),
                "{launch:?}: {what}: {}",
                text(&out.stderr)
            );
            assert!(!dir.join("elsewhere/second").exists(), "{launch:?}: {what}");
        }
    }
}

/// /sys/fs/cgroup is left out of `fs.write` (runtime/sandbox.lsc, `cgroupKeptOut`, limit 5): a
/// confined program granted `fs` without `proc` can't make a cgroup in the user's own delegated
/// cgroups, where it could otherwise write `cgroup.kill` or `cgroup.freeze`, nor with the switch at
/// any value but "1"; with the starter's `LSC_CONFINE_CGROUP_WRITE=1` (the kill switch) it can, as
/// before, and so can one granted `proc` too, which already signals any process of the user and
/// whose `contain: true` writes cgroups. Where this user owns no cgroup folder (no systemd user
/// manager delegating one), it says so and checks nothing.
#[test]
fn fs_write_leaves_out_sys_fs_cgroup() {
    if !sandbox_here("fs_write_leaves_out_sys_fs_cgroup") {
        return;
    }
    let uid = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("Uid:").map(|r| r.split_whitespace().next().unwrap().to_string()))
        .unwrap();
    let owned = PathBuf::from(format!("/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service"));
    let name = format!("lsc-test-{}", std::process::id());
    let candidate = owned.join(&name);
    if std::fs::create_dir(&candidate).is_err() {
        eprintln!(
            "fs_write_leaves_out_sys_fs_cgroup: {} is not this user's to write; nothing checked",
            owned.display()
        );
        return;
    }
    std::fs::remove_dir(&candidate).unwrap();
    for launch in LAUNCHES {
        let dir = workspace_for("cgroup-kept-out", launch);
        let probe = build(&dir, "probe", PROBE);
        let target = format!("mkdirs:{}", candidate.display());
        let mut command = Command::new(&probe);
        command.arg(&target).arg(format!("{}", dir.join("beside").display())).current_dir(&dir);
        command.env_remove("LSC_CONFINE_CGROUP_WRITE");
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        let made = candidate.is_dir();
        if made {
            std::fs::remove_dir(&candidate).unwrap();
        }
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "refused\nwrote\n", "{launch:?}: {}", text(&out.stderr));
        assert!(!made, "{launch:?}: the confined program made {}", candidate.display());

        // Fail-closed: only "1" opens the switch.
        for value in ["0", "true", "", "1 "] {
            let mut closed = Command::new(&probe);
            closed.arg(&target).current_dir(&dir).env("LSC_CONFINE_CGROUP_WRITE", value);
            let out = launched(&dir, &closed, "fs,args,log").output().unwrap();
            let made = candidate.is_dir();
            if made {
                std::fs::remove_dir(&candidate).unwrap();
            }
            assert_eq!(text(&out.stdout), "refused\n", "{launch:?}: {value:?}: {}", text(&out.stderr));
            assert!(!made, "{launch:?}: {value:?} opened the switch");
        }

        // The kill switch, and `proc`: the same cgroup is made, as before.
        for (spec, switch) in [("fs,args,log", Some("1")), ("fs,proc,args,log", None)] {
            let mut open = Command::new(&probe);
            open.arg(&target).current_dir(&dir);
            match switch {
                Some(value) => open.env("LSC_CONFINE_CGROUP_WRITE", value),
                None => open.env_remove("LSC_CONFINE_CGROUP_WRITE"),
            };
            let out = launched(&dir, &open, spec).output().unwrap();
            let made = candidate.is_dir();
            if made {
                std::fs::remove_dir(&candidate).unwrap();
            }
            assert_eq!(text(&out.stdout), "made\n", "{launch:?}: {spec}: {}", text(&out.stderr));
            assert!(made, "{launch:?}: {spec}");
        }
    }
}

/// The stdio rules (runtime/sandbox.lsc, `stdioRule`; docs/reference.md,
/// `proc.start`'s item 5.6): a confined child keeps path access to the
/// files behind its own stdin, stdout and stderr, with the access each was
/// opened for, even in a folder `LSC_CONFINE_KEEP_OUT` leaves out. Its
/// stdout file there takes appends by its path, `/dev/stdout` and
/// `/proc/self/fd/1`; its stdin file there reads but takes no write; a
/// new file there is refused. With a pipe for stdout, the same file is out
/// of reach.
#[test]
fn a_kept_out_child_reaches_the_files_behind_its_own_stdio_and_no_other() {
    if !sandbox_here("a_kept_out_child_reaches_the_files_behind_its_own_stdio_and_no_other") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("keep-out-stdio", launch);
        let kept = dir.join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        let out_log = kept.join("out.log");
        let input = kept.join("in.txt");
        std::fs::write(&input, "given\n").unwrap();
        let k = kept.to_str().unwrap();
        let script = format!(
            "echo viapath >> {k}/out.log; echo viadev >> /dev/stdout; echo viaproc >> /proc/self/fd/1; \
             read line < {k}/in.txt && echo \"read:$line\" >&2; \
             if echo x >> {k}/in.txt; then echo in-wrote >&2; else echo in-refused >&2; fi; \
             if echo x > {k}/other.log; then echo other-wrote >&2; else echo other-refused >&2; fi"
        );
        let Some(command) = bash_command(&script, &dir, &[("LSC_CONFINE_KEEP_OUT", k)]) else {
            return;
        };
        // The launcher starts bash with its own descriptors
        // (`terminal: true`): stdin and stdout are the files in the kept
        // folder.
        let mut through = launched(&dir, &command, "fs,proc");
        through.stdin(std::fs::File::open(&input).unwrap()).stdout(std::fs::File::create(&out_log).unwrap());
        let out = through.output().unwrap();
        let said = text(&out.stderr);
        assert!(out.status.success(), "{launch:?}: {said}");
        let wrote = std::fs::read_to_string(&out_log).unwrap();
        assert_eq!(wrote, "viapath\nviadev\nviaproc\n", "{launch:?}: {said}");
        assert!(said.contains("read:given\n"), "{launch:?}: {said}");
        assert!(said.contains("in-refused\n") && said.contains("other-refused\n"), "{launch:?}: {said}");
        assert!(!said.contains("-wrote"), "{launch:?}: {said}");
        assert_eq!(std::fs::read_to_string(&input).unwrap(), "given\n", "{launch:?}");
        assert!(!kept.join("other.log").exists(), "{launch:?}");

        // A pipe for stdout: no rule, so out.log is out of reach.
        let pipe = format!("if echo x >> {k}/out.log; then echo out-wrote; else echo out-refused; fi");
        let Some(command) = bash_command(&pipe, &dir, &[("LSC_CONFINE_KEEP_OUT", k)]) else {
            return;
        };
        let out = launched(&dir, &command, "fs,proc").output().unwrap();
        assert_eq!(text(&out.stdout), "out-refused\n", "{launch:?}: {}", text(&out.stderr));
        assert_eq!(std::fs::read_to_string(&out_log).unwrap(), "viapath\nviadev\nviaproc\n", "{launch:?}");
    }
}

/// The edges the docs promise for `LSC_CONFINE_KEEP_OUT`: a kept folder
/// that doesn't exist yet can't be made, a symlink naming a kept folder
/// keeps out the folder it leads to, a sibling whose name starts with a
/// kept folder's stays writable, and nothing can be moved into a kept
/// folder.
#[test]
fn lsc_confine_keep_out_holds_at_its_edges() {
    if !sandbox_here("lsc_confine_keep_out_holds_at_its_edges") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("keep-out-edges", launch);
        let probe = build(&dir, "probe", PROBE);
        for folder in ["data/sessions", "data/sessions2", "data/real", "data/work"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::os::unix::fs::symlink(dir.join("data/real"), dir.join("data/alias")).unwrap();
        std::fs::write(dir.join("data/work/file"), "x").unwrap();
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let kept = [dir.join("data/sessions"), dir.join("data/missing"), dir.join("data/alias")]
            .into_iter()
            .map(shown)
            .collect::<Vec<_>>()
            .join(":");
        let targets = [
            format!("mkdirs:{}", shown(dir.join("data/missing/inner"))),
            shown(dir.join("data/real/planted")),
            shown(dir.join("data/sessions2/planted")),
            format!("move:{}>{}", shown(dir.join("data/work/file")), shown(dir.join("data/sessions/file"))),
            shown(dir.join("data/work/planted")),
        ];
        let mut command = Command::new(&probe);
        command.args(&targets).current_dir(&dir).env("LSC_CONFINE_KEEP_OUT", &kept);
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        let said = text(&out.stdout);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 5, "{launch:?}: {said}");
        assert_eq!(lines[0], "refused", "{launch:?}: a missing kept folder was made: {said}");
        assert_eq!(lines[1], "refused", "{launch:?}: through a symlink: {said}");
        assert_eq!(lines[2], "wrote", "{launch:?}: a name-prefix sibling: {said}");
        assert!(lines[3] != "moved", "{launch:?}: a move into a kept folder: {said}");
        assert_eq!(lines[4], "wrote", "{launch:?}: beside: {said}");
        assert!(!dir.join("data/missing").exists() && !dir.join("data/sessions/file").exists(), "{launch:?}");
    }
}

/// The rules are the child's own, so what it starts inherits them: a
/// confined bash, granted `fs` and `proc` and started with
/// `LSC_CONFINE_KEEP_OUT` set, starts a shell with the variable unset (the
/// cut without `env` drops it anyway), and that grandchild still can't
/// write in the folder, while it writes beside it.
#[test]
fn a_grandchild_started_without_lsc_confine_keep_out_is_still_kept_out() {
    if !sandbox_here("a_grandchild_started_without_lsc_confine_keep_out_is_still_kept_out") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("keep-out-grandchild", launch);
        for folder in ["kept", "work"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let kept = dir.join("kept");
        let script = "env -u LSC_CONFINE_KEEP_OUT /bin/sh -c \
            '(echo x > kept/planted) 2>/dev/null && echo wrote || echo refused; \
             (echo x > work/planted) 2>/dev/null && echo wrote || echo refused'";
        let Some(out) =
            bash(launch, script, &dir, &["fs", "proc"], &[("LSC_CONFINE_KEEP_OUT", kept.to_str().unwrap())])
        else {
            return;
        };
        assert_eq!(text(&out.stdout), "refused\nwrote\n", "{launch:?}: {}", text(&out.stderr));
        assert!(!kept.join("planted").exists(), "{launch:?}");
    }
}

/// A symlink on the way to lsc's folder is left out too, where it is: a
/// confined program granted `fs` can neither remove it nor make a file
/// beside it, so it cannot send a later run's lookup of lsc's folder to a
/// folder of its own. lsc's folder, where the symlink leads, stays out of
/// reach, and the program writes beside the folders on both ways.
#[test]
fn fs_write_leaves_out_each_symlink_on_the_way_to_lscs_folder() {
    if !sandbox_here("fs_write_leaves_out_each_symlink_on_the_way_to_lscs_folder") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("kept-symlink", launch);
        let probe = build(&dir, "probe", PROBE);
        for folder in ["work", "real/cache/lsc/run", "real/other", "elsewhere"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let link = dir.join("work/cachelink");
        std::os::unix::fs::symlink("../real/cache", &link).unwrap();
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let targets = [
            format!("remove:{}", shown(link.clone())),
            shown(link.join("lsc/run/planted")),
            shown(dir.join("real/cache/lsc/planted")),
            shown(dir.join("work/planted")),
            shown(dir.join("real/other/planted")),
            shown(dir.join("elsewhere/planted")),
        ];
        let mut command = Command::new(&probe);
        command.args(&targets).current_dir(&dir).env("XDG_CACHE_HOME", &link);
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "refused\nrefused\nrefused\nrefused\nwrote\nwrote\n",
            "{launch:?}: {}",
            text(&out.stderr)
        );
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "{launch:?}");
    }
}

/// A folder a `..` leaves on the way to lsc's folder is left out too: the
/// kernel looks the `..` up in it, so a confined program granted `fs`
/// that could replace it, here `b/c` in `work/b/c/../../cache`, could send
/// a later run's lookup of lsc's folder to a folder of its own. It can
/// write in neither `b/c` nor `b`, and still writes beside them.
#[test]
fn fs_write_leaves_out_each_folder_a_dotdot_leaves_on_the_way_to_lscs_folder() {
    if !sandbox_here("fs_write_leaves_out_each_folder_a_dotdot_leaves_on_the_way_to_lscs_folder") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("kept-dotdot", launch);
        let probe = build(&dir, "probe", PROBE);
        for folder in ["work/b/c", "work/cache/lsc", "work/other", "elsewhere"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let cache = dir.join("work/b/c/../../cache");
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let targets = [
            shown(dir.join("work/b/c/planted")),
            shown(dir.join("work/b/planted")),
            shown(dir.join("work/cache/lsc/planted")),
            shown(dir.join("work/other/planted")),
            shown(dir.join("elsewhere/planted")),
        ];
        let mut command = Command::new(&probe);
        command.args(&targets).current_dir(&dir).env("XDG_CACHE_HOME", &cache);
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "refused\nrefused\nrefused\nwrote\nwrote\n",
            "{launch:?}: {}",
            text(&out.stderr)
        );
    }
}

/// Landlock checks a write by the path it is made through, so a hard link to a file in lsc's
/// folder, made earlier where a confined program may write, would write the file left out. Before a
/// confined start with `fs.write`, each file in lsc's folder that has a second name is removed,
/// however deep, so the program's writes through the links reach files of their own and no file lsc
/// reads. A file with one name stays, and so does a symlink, which is not followed to the file with
/// two names it leads to. Nor can the program make a new link: the kernel refuses a link from lsc's
/// folder. The launcher finds lsc's folder from `XDG_CACHE_HOME`.
#[test]
fn a_file_in_lscs_folder_with_a_second_name_is_removed_before_a_confined_start() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("a_file_in_lscs_folder_with_a_second_name_is_removed_before_a_confined_start") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("second-names", launch);
        let probe = build(&dir, "probe", PROBE);
        let cache = dir.join("home-cache");
        // `pin/`, a folder the walk still walks; `run/`, `build/` and the
        // others it leaves out (`secondNamesSkipped`) have their own test.
        let run = cache.join("lsc/pin");
        for folder in [run.join("a/b"), dir.join("work")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        for (kept, alias) in [("entry", "alias"), ("a/b/deep", "deep-alias")] {
            std::fs::write(run.join(kept), "kept").unwrap();
            std::fs::hard_link(run.join(kept), dir.join("work").join(alias)).unwrap();
        }
        std::fs::write(run.join("single"), "kept").unwrap();
        std::fs::write(dir.join("work/outside"), "outside").unwrap();
        std::fs::hard_link(dir.join("work/outside"), dir.join("work/outside-too")).unwrap();
        std::os::unix::fs::symlink(dir.join("work/outside"), run.join("to-outside")).unwrap();
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let mut command = Command::new(&probe);
        command
            .args([shown(dir.join("work/alias")), shown(dir.join("work/deep-alias"))])
            .current_dir(&dir)
            .env("XDG_CACHE_HOME", &cache);
        let out = launched(&dir, &command, "fs,args,log").output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "wrote\nwrote\n", "{launch:?}: {}", text(&out.stderr));
        for (kept, alias) in [("entry", "alias"), ("a/b/deep", "deep-alias")] {
            assert!(!run.join(kept).exists(), "{launch:?}: {kept} was left in lsc's folder");
            let alias = dir.join("work").join(alias);
            assert_eq!(std::fs::read_to_string(&alias).unwrap(), "planted", "{launch:?}");
            assert_eq!(alias.metadata().unwrap().nlink(), 1, "{launch:?}");
        }
        assert_eq!(std::fs::read_to_string(run.join("single")).unwrap(), "kept", "{launch:?}");
        assert!(run.join("to-outside").symlink_metadata().is_ok(), "{launch:?}: the symlink was removed");
        assert_eq!(dir.join("work/outside").metadata().unwrap().nlink(), 2, "{launch:?}: followed a symlink");

        // A new link from lsc's folder to where the program may write.
        let Some(command) = bash_command(
            "ln home-cache/lsc/pin/single work/again 2>/dev/null && echo linked || echo refused",
            &dir,
            &[("XDG_CACHE_HOME", cache.to_str().unwrap())],
        ) else {
            continue;
        };
        let out = launched(&dir, &command, "fs,proc").output().unwrap();
        assert_eq!(text(&out.stdout), "refused\n", "{launch:?}: {}", text(&out.stderr));
        assert!(!dir.join("work/again").exists(), "{launch:?}");
        assert_eq!(run.join("single").metadata().unwrap().nlink(), 1, "{launch:?}");
    }
}

/// Links, made by an earlier program with the user's whole authority, to
/// each file of `lsc run`'s cache (the kept program, its meta file, its
/// lock and flight files, the run's manifest): a confined start no longer
/// walks `run/` on Linux (runtime/sandbox.lsc, `secondNamesSkipped`), so
/// they stay, and `lsc run --os-sandbox` finds the kept program's status
/// change time moved since its install (a link sets it), builds it again
/// and keeps it, with its meta file, under new files; the program it runs
/// writes "planted" through every link. What lsc runs or trusts is never
/// what it wrote: the kept program and its meta file are new files, and
/// the manifest it wrote is refused by its seal (`manifestKey`), so a plain
/// run after it loads its sources and runs the program it kept. The lock
/// and flight files keep the planted bytes: they steer when lsc waits or
/// prunes, never what runs.
#[test]
fn lsc_run_with_the_flag_never_runs_or_trusts_what_a_link_to_its_files_wrote() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("lsc_run_with_the_flag_never_runs_or_trusts_what_a_link_to_its_files_wrote") {
        return;
    }
    let dir = workspace("lsc-run-second-names");
    let run = cache_of(&dir).join("lsc/run");
    std::fs::write(dir.join("probe.lsc"), PROBE).unwrap();
    // A kept entry for the probe.
    let warm = lsc(&dir, &["run", "probe.lsc"]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    let mut links = Vec::new();
    let mut folders = vec![run.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let kept = entry.unwrap().path();
            let meta = kept.symlink_metadata().unwrap();
            if meta.is_dir() {
                folders.push(kept);
            } else if meta.is_file() {
                let alias = dir.join(format!("alias-{}", links.len()));
                std::fs::hard_link(&kept, &alias).unwrap();
                links.push((kept, alias));
            }
        }
    }
    assert!(links.len() >= 2, "the kept program and its meta file: {links:?}");
    let aliases: Vec<String> = links.iter().map(|(_, alias)| alias.to_str().unwrap().to_string()).collect();
    let mut words = vec!["run", "--os-sandbox", "probe.lsc", "--"];
    words.extend(aliases.iter().map(String::as_str));
    let logged = [("LSC_RUN_CACHE_LOG", "2")];
    let out = lsc_with(&dir, &words, &logged);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let said = text(&out.stderr);
    assert!(said.contains("lsc run: cache miss"), "the linked program was a hit: {said}");
    assert_eq!(text(&out.stdout), "wrote\n".repeat(links.len()), "{}", text(&out.stderr));
    let mut replaced = 0;
    for (kept, alias) in &links {
        assert_eq!(std::fs::read_to_string(alias).unwrap(), "planted", "{alias:?}");
        let name = kept.file_name().unwrap().to_str().unwrap();
        let in_key_folder = kept.parent().unwrap() != run;
        if in_key_folder || name.ends_with(".meta") {
            // The kept program and its meta file: new files, which the
            // links no longer reach.
            let alias = alias.metadata().unwrap();
            assert_eq!(alias.nlink(), 1, "{kept:?}");
            let kept_now = kept.metadata().unwrap();
            assert_ne!(kept_now.ino(), alias.ino(), "{kept:?} still has the planted file");
            replaced += 1;
        }
    }
    assert!(replaced >= 2, "the kept program and its meta file: {links:?}");
    // The manifest the probe wrote is refused, and the run loads its
    // sources and runs what it kept.
    let plain = lsc_with(&dir, &["run", "probe.lsc"], &logged);
    let said = text(&plain.stderr);
    assert!(plain.status.success(), "{said}");
    assert!(!said.contains("manifest hit"), "the planted manifest was a hit: {said}");
    assert!(said.contains("lsc run: cache hit"), "{said}");
}

/// `lsc run --os-sandbox` takes the run cache's lease too
/// (compiler/lsc/cache.lsc, `cacheLease`), and the lock file and the kept
/// program keep one name each, so the confined run is a hit and nothing it
/// keeps is removed (on Linux the sweep leaves `run/` out,
/// runtime/sandbox.lsc `secondNamesSkipped`). The previous test holds the other half: a kept program given a
/// second name elsewhere is a miss, and that run builds again.
#[test]
fn a_confined_run_takes_the_lease_and_the_sweep_finds_no_second_name() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("a_confined_run_takes_the_lease_and_the_sweep_finds_no_second_name") {
        return;
    }
    let dir = workspace("lsc-run-lease-one-name");
    let run = cache_of(&dir).join("lsc/run");
    std::fs::write(dir.join("probe.lsc"), PROBE).unwrap();
    let env = [("LSC_RUN_CACHE_LOG", "1")];
    let warm = lsc_with(&dir, &["run", "probe.lsc"], &env);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    let confined = lsc_with(&dir, &["run", "--os-sandbox", "probe.lsc"], &env);
    assert!(confined.status.success(), "{}", text(&confined.stderr));
    assert!(text(&confined.stderr).contains("lsc run: cache hit\n"), "{}", text(&confined.stderr));
    let mut locks = Vec::new();
    let mut programs = Vec::new();
    for entry in std::fs::read_dir(&run).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name.len() == 64 && path.is_dir() {
            for program in std::fs::read_dir(&path).unwrap() {
                programs.push(program.unwrap().path());
            }
        } else if name.len() == 69 && name.ends_with(".lock") {
            locks.push(path);
        }
    }
    assert_eq!(locks.len(), 1, "the entry's lock file: {locks:?}, {programs:?}");
    assert_eq!(programs.len(), 1, "the kept program: {locks:?}, {programs:?}");
    for kept in locks.iter().chain(programs.iter()) {
        assert_eq!(kept.metadata().unwrap().nlink(), 1, "{kept:?}");
    }
}

/// A small program for the tests below of `-o` and the build cache.
const HELLO: &str = "fn main[log]():\n  log(\"hello\")\n";

/// `lsc build main.lsc -o <out>` in `dir`, with `cache_of(dir)` as its
/// cache home, the build cache's log on (`lsc build: cache hit`, `output
/// linked from the entry`), `LSC_CHILD_WAIT=on` (lsc returns once the build
/// has left `out` whole) and `LSC_OUTPUT_LINK` set to `link`, or unset to
/// take the switch's default (compiler/lsc/driver.lsc, `outputLinkOn`).
fn build_to(dir: &Path, out: &Path, link: Option<&str>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(["build", "main.lsc", "-o", out.to_str().unwrap()])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", cache_of(dir))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_CHILD_WAIT", "on");
    for name in [
        "LSC_OUTPUT_LINK",
        "LSC_OUTPUT_FROM_ENTRY",
        "LSC_OUTPUT_EXCHANGE",
        "LSC_BUILD_CACHE",
        "LSC_BUILD_CACHE_MAX_BYTES",
    ] {
        command.env_remove(name);
    }
    if let Some(link) = link {
        command.env("LSC_OUTPUT_LINK", link);
    }
    let built = command.output().unwrap();
    assert!(built.status.success(), "lsc build -o {}: {}", out.display(), text(&built.stderr));
    built
}

/// How a build made `-o`, from its build cache log: `linked`, `cloned`,
/// `copied` or `written`.
fn made_how(built: &Output) -> &'static str {
    let said = text(&built.stderr);
    ["linked", "cloned", "copied"]
        .into_iter()
        .find(|how| said.contains(&format!("output {how} from the entry")))
        .unwrap_or("written")
}

/// Whether the file at `path` holds `bytes` (compared here, not by
/// `assert_eq!`, which would print a program's bytes).
fn holds(path: &Path, bytes: &[u8]) -> bool {
    std::fs::read(path).is_ok_and(|held| held == bytes)
}

/// Each regular file under `folder`, however deep, with its inode, in
/// order.
fn files_under(folder: &Path) -> Vec<(PathBuf, u64)> {
    use std::os::unix::fs::MetadataExt;
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries {
            let path = entry.unwrap().path();
            let Ok(meta) = path.symlink_metadata() else { continue };
            if meta.is_dir() {
                folders.push(path);
            } else if meta.is_file() {
                found.push((path, meta.ino()));
            }
        }
    }
    found.sort();
    found
}

/// The build cache's entry for `program`: the one file in `dir`'s cache
/// (`cache_of`) holding its bytes.
fn entry_of(dir: &Path, program: &[u8]) -> PathBuf {
    let held: Vec<PathBuf> = files_under(&cache_of(dir))
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| {
            path.metadata().is_ok_and(|m| m.len() == program.len() as u64)
                && std::fs::read(path).is_ok_and(|bytes| bytes == program)
        })
        .collect();
    assert_eq!(held.len(), 1, "the build cache's entry: {held:?}");
    held[0].clone()
}

/// The grants of the confined child in the tests below: `fs.read`,
/// `fs.write` beneath `inside` only, and `proc`, with which bash starts
/// the tools it runs.
fn writer_spec(inside: &Path) -> String {
    format!("fs.read,fs.write.under={},proc", inside.display())
}

/// bash with `XDG_CACHE_HOME` naming `dir`'s cache (`cache_of`), so the
/// confined start walks that lsc folder for second names
/// (runtime/sandbox.lsc, `removeSecondNames`), running `script` in
/// `inside`. `None` where there is no bash.
fn bash_in(dir: &Path, inside: &Path, script: &str) -> Option<Command> {
    let script = format!("set -e\ncd '{}'\n{script}", inside.display());
    bash_command(&script, dir, &[("XDG_CACHE_HOME", cache_of(dir).to_str().unwrap())])
}

/// `bash_in` a child that writes `waiting`, waits up to 30 s for `go`,
/// then changes `out` in place as a confined program with `fs.write` where
/// `out` is may: `chmod u+w`, its last 4 bytes written over (the same
/// size), its mtime set back (`touch -r`, utimensat) and `chmod 0555`, the
/// mode and mtime a build cache hit checks (compiler/lsc/cache.lsc,
/// `cacheHitAt`); and prints `poisoned`.
fn poisoner(dir: &Path, inside: &Path) -> Option<Command> {
    bash_in(
        dir,
        inside,
        ": > waiting
for i in $(seq 600); do [ -e go ] && break; sleep 0.05; done
[ -e go ] || { echo 'no go' >&2; exit 3; }
touch -r out .times
chmod u+w out
size=$(stat -c %s out)
printf XXXX | dd of=out bs=1 seek=$((size - 4)) conv=notrunc status=none
touch -r .times out
chmod 0555 out
echo poisoned
",
    )
}

/// A confined start with `fs.write` beneath `inside` (`writer_spec`) of a
/// child that does nothing, with `dir`'s cache as lsc's folder; false
/// where there is no bash.
fn confined_start(dir: &Path, inside: &Path) -> bool {
    let Some(command) = bash_in(dir, inside, ":") else { return false };
    let ran = launched(dir, &command, &writer_spec(inside)).output().unwrap();
    assert!(ran.status.success(), "the confined start: {}", text(&ran.stderr));
    true
}

/// Waits up to 60 s for `path`, which `child` makes; fails where the child
/// ends first.
fn wait_for(path: &Path, child: &mut std::process::Child) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !path.exists() {
        if let Some(status) = child.try_wait().unwrap() {
            let mut said = String::new();
            if let Some(mut err) = child.stderr.take() {
                use std::io::Read;
                let _ = err.read_to_string(&mut said);
            }
            panic!("the child ended ({status}) before it made {}: {said}", path.display());
        }
        assert!(std::time::Instant::now() < until, "no {} after 60 s", path.display());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// `-o` made a hard link of the build cache's entry (`LSC_OUTPUT_LINK=on`)
/// before a confined start with `fs.write` where `-o` is: the start leaves
/// `build/` out of its walk (runtime/sandbox.lsc, `secondNamesSkipped`), so
/// the child's change to `-o` in place, with the size, mode and mtime set
/// back, is a change of the entry itself; it sets the entry's status
/// change time, which a hit checks (compiler/lsc/cache.lsc,
/// `programIdentity`), so the next build of the same sources is a miss
/// that gives the clean program, never the child's bytes. Where the file
/// system clones (btrfs, xfs) `-o` is a file of its own anyway.
#[test]
fn a_linked_output_changed_by_a_confined_child_never_reaches_the_cache() {
    if !sandbox_here("a_linked_output_changed_by_a_confined_child_never_reaches_the_cache") {
        return;
    }
    let dir = workspace("output-link-at-start");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let out = inside.join("out");
    let built = build_to(&dir, &out, Some("on"));
    let how = made_how(&built);
    eprintln!("a_linked_output_changed_by_a_confined_child_never_reaches_the_cache: `-o` {how}");
    let program = std::fs::read(&out).unwrap();
    std::fs::write(inside.join("go"), "").unwrap();
    let Some(command) = poisoner(&dir, &inside) else { return };
    let ran = launched(&dir, &command, &writer_spec(&inside)).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "poisoned\n", "{}", text(&ran.stderr));
    assert!(!holds(&out, &program), "the child did not change `out`");
    let again = build_to(&dir, &inside.join("out2"), None);
    if how == "linked" {
        assert!(
            text(&again.stderr).contains("lsc build: cache miss"),
            "the entry the child changed through `-o` was a hit: {}",
            text(&again.stderr)
        );
    }
    assert!(
        holds(&inside.join("out2"), &program),
        "the build served the bytes a confined child wrote through `-o` ({how}): {}",
        text(&again.stderr)
    );
}

/// `-o` made while a confined child with `fs.write` where `-o` is already
/// runs, so the walk at its start (`removeSecondNames`) came before `-o`.
/// With `LSC_OUTPUT_LINK=on`, where no clone can be made (ext4), `-o` is
/// the entry's own file, which the child may `chmod u+w`, write in place
/// and set back (size, mode and mtime): the write sets the entry's status
/// change time, which a hit checks (compiler/lsc/cache.lsc,
/// `programIdentity`; before it did not, and the next build gave the
/// child's bytes), so the next build is a miss that gives the clean
/// program. With the default (off) `-o` is a clone or a copy, a file of
/// its own, and the entry stays the clean program.
#[test]
fn an_output_made_while_a_confined_child_runs_leaves_it_no_way_into_the_cache() {
    if !sandbox_here("an_output_made_while_a_confined_child_runs_leaves_it_no_way_into_the_cache") {
        return;
    }
    for link in [None, Some("on")] {
        let dir = workspace(&format!("output-link-during-{}", link.unwrap_or("default")));
        let inside = granted_folder(&dir);
        std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
        let Some(command) = poisoner(&dir, &inside) else { return };
        let mut child = launched(&dir, &command, &writer_spec(&inside))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        wait_for(&inside.join("waiting"), &mut child);
        let out = inside.join("out");
        let built = build_to(&dir, &out, link);
        let how = made_how(&built);
        eprintln!("an_output_made_while_a_confined_child_runs: {link:?}: `-o` {how}");
        let program = std::fs::read(&out).unwrap();
        std::fs::write(inside.join("go"), "").unwrap();
        let ran = child.wait_with_output().unwrap();
        assert!(ran.status.success(), "{link:?}: {}", text(&ran.stderr));
        assert_eq!(text(&ran.stdout), "poisoned\n", "{link:?}: {}", text(&ran.stderr));
        assert!(!holds(&out, &program), "{link:?}: the child did not change `out`");
        let again = build_to(&dir, &inside.join("out2"), None);
        if how == "linked" {
            assert!(
                text(&again.stderr).contains("lsc build: cache miss"),
                "{link:?}: the entry the child changed through `-o` was a hit: {}",
                text(&again.stderr)
            );
        }
        assert!(
            holds(&inside.join("out2"), &program),
            "the build cache served the bytes a confined child wrote through `-o` ({link:?}, {how}): {}",
            text(&again.stderr)
        );
    }
}

/// A build's entry survives a confined start with `fs.write` where `-o`
/// is, and a build of the same sources to another `-o` after it is a hit:
/// with the default switches, and with `LSC_OUTPUT_LINK=on` where no clone
/// can be made (ext4), where `-o` is a second name of the entry. Before,
/// the start's walk removed that entry, so the build was a miss; now the
/// walk leaves `build/` out (runtime/sandbox.lsc, `secondNamesSkipped`),
/// and lsc records the entry's identity again after the link
/// (compiler/lsc/cache.lsc, `cacheEntryRelinked`), as the link and the
/// rename over `-o` set its status change time.
#[test]
fn a_build_after_a_confined_start_is_a_hit_with_the_default_switches() {
    if !sandbox_here("a_build_after_a_confined_start_is_a_hit_with_the_default_switches") {
        return;
    }
    for link in [None, Some("on")] {
        let dir = workspace(&format!("output-default-hit-{}", link.unwrap_or("default")));
        let inside = granted_folder(&dir);
        std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
        let built = build_to(&dir, &inside.join("out"), link);
        eprintln!(
            "a_build_after_a_confined_start_is_a_hit_with_the_default_switches: {link:?}: `-o` {}",
            made_how(&built)
        );
        if !confined_start(&dir, &inside) {
            return;
        }
        let again = build_to(&dir, &inside.join("out2"), link);
        assert!(text(&again.stderr).contains("lsc build: cache hit"), "{link:?}: {}", text(&again.stderr));
        assert!(holds(&inside.join("out2"), &std::fs::read(inside.join("out")).unwrap()), "{link:?}");
    }
}

/// A second name of a build cache entry made by another tool (here a plain
/// hard link, as `ln` makes, not lsc) where a confined child may write
/// survives the confined start: the walk leaves `build/` out
/// (runtime/sandbox.lsc, `secondNamesSkipped`). The child writes through
/// it in place, keeping the size and setting the mtime and mode back; the
/// link and the write set the entry's status change time, which a hit
/// checks (compiler/lsc/cache.lsc, `programIdentity`), so the next build of
/// the same sources is a miss that gives the clean program, never the
/// child's bytes.
#[test]
fn an_outside_link_of_a_build_cache_entry_survives_a_confined_start_and_is_never_served() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("an_outside_link_of_a_build_cache_entry_survives_a_confined_start_and_is_never_served") {
        return;
    }
    let dir = workspace("output-outside-link");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    build_to(&dir, &inside.join("out"), None);
    let program = std::fs::read(inside.join("out")).unwrap();
    let entry = entry_of(&dir, &program);
    let planted = inside.join("planted");
    std::fs::hard_link(&entry, &planted).unwrap();
    let Some(command) = bash_in(
        &dir,
        &inside,
        "touch -r planted .times
chmod u+w planted
size=$(stat -c %s planted)
printf XXXX | dd of=planted bs=1 seek=$((size - 4)) conv=notrunc status=none
touch -r .times planted
chmod 0700 planted
echo poisoned
",
    ) else {
        return;
    };
    let ran = launched(&dir, &command, &writer_spec(&inside)).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "poisoned\n", "{}", text(&ran.stderr));
    assert!(entry.exists(), "the confined start removed the build cache's entry");
    assert_eq!(entry.metadata().unwrap().ino(), planted.metadata().unwrap().ino(), "not one file");
    assert!(!holds(&entry, &program), "the child's write did not reach the entry");
    let again = build_to(&dir, &inside.join("out2"), None);
    assert!(text(&again.stderr).contains("lsc build: cache miss"), "{}", text(&again.stderr));
    assert!(holds(&inside.join("out2"), &program), "the build served the child's bytes");
}

/// Hard links made before a confined start to both a build cache entry's
/// program and its meta file (`<key>.meta`) survive it, as the walk leaves
/// `build/` out. The child writes the program in place at the same size,
/// reads its new size, inode, mtime and status change time through its
/// link, and writes that identity into the meta file through the other
/// link, so the status change time alone would match. A meta file with a
/// second name is a miss (compiler/lsc/cache.lsc, `cacheRecordServes`): the
/// next build is a `cache miss` that gives the clean program.
#[test]
fn a_meta_file_forged_through_a_link_is_never_served() {
    if !sandbox_here("a_meta_file_forged_through_a_link_is_never_served") {
        return;
    }
    let dir = workspace("meta-forged");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    build_to(&dir, &inside.join("out"), None);
    let program = std::fs::read(inside.join("out")).unwrap();
    let entry = entry_of(&dir, &program);
    let meta = PathBuf::from(format!("{}.meta", entry.display()));
    assert!(meta.is_file(), "no meta file at {}", meta.display());
    std::fs::hard_link(&entry, inside.join("prog")).unwrap();
    std::fs::hard_link(&meta, inside.join("meta")).unwrap();
    let Some(command) = bash_in(
        &dir,
        &inside,
        "size=$(stat -c %s prog)
printf XXXX | dd of=prog bs=1 seek=$((size - 4)) conv=notrunc status=none
id=\"$(stat -c '%s %i' prog) $(stat -c %.9Y prog | tr -d .) $(stat -c %.9Z prog | tr -d .)\"
{ head -n 1 meta; printf '%s\\n' \"$id\"; tail -n +3 meta; } > .meta.new
cat .meta.new > meta
echo forged
",
    ) else {
        return;
    };
    let ran = launched(&dir, &command, &writer_spec(&inside)).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "forged\n", "{}", text(&ran.stderr));
    assert!(!holds(&entry, &program), "the child's write did not reach the entry");
    let again = build_to(&dir, &inside.join("out2"), None);
    assert!(
        text(&again.stderr).contains("lsc build: cache miss"),
        "the entry with a forged meta file was a hit: {}",
        text(&again.stderr)
    );
    assert!(holds(&inside.join("out2"), &program), "the build served the child's bytes");
}

/// As `a_meta_file_forged_through_a_link_is_never_served`, but the child
/// brings each file's count of names back to one before it writes: it
/// opens its links to the entry and to its `<key>.meta` to read and write,
/// removes the links (its own names, outside lsc's folder), then writes
/// the entry and the meta file through the descriptors it holds. One name
/// each (`cacheRecordServes`) no longer says that nothing outside lsc's
/// folder can write them.
#[test]
fn a_meta_file_forged_through_a_held_descriptor_is_never_served() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("a_meta_file_forged_through_a_held_descriptor_is_never_served") {
        return;
    }
    let dir = workspace("meta-forged-held");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    build_to(&dir, &inside.join("out"), None);
    let program = std::fs::read(inside.join("out")).unwrap();
    let entry = entry_of(&dir, &program);
    let meta = PathBuf::from(format!("{}.meta", entry.display()));
    assert!(meta.is_file(), "no meta file at {}", meta.display());
    std::fs::hard_link(&entry, inside.join("prog")).unwrap();
    std::fs::hard_link(&meta, inside.join("meta")).unwrap();
    let Some(command) = bash_in(
        &dir,
        &inside,
        "exec 3<>prog 4<>meta
rm prog meta
cat /proc/self/fd/3 > .copy
size=$(stat -L -c %s /proc/self/fd/3)
printf XXXX | dd of=.copy bs=1 seek=$((size - 4)) conv=notrunc status=none
cat .copy >&3
id=\"$(stat -L -c '%s %i' /proc/self/fd/3) $(stat -L -c %.9Y /proc/self/fd/3 | tr -d .) $(stat -L -c %.9Z /proc/self/fd/3 | tr -d .)\"
{ head -n 1 /proc/self/fd/4; printf '%s\\n' \"$id\"; tail -n +3 /proc/self/fd/4; } > .meta.new
cat .meta.new >&4
exec 3>&- 4>&-
echo forged
",
    ) else {
        return;
    };
    let ran = launched(&dir, &command, &writer_spec(&inside)).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "forged\n", "{}", text(&ran.stderr));
    assert_eq!(entry.metadata().unwrap().nlink(), 1, "the entry has a second name");
    assert_eq!(meta.metadata().unwrap().nlink(), 1, "the meta file has a second name");
    assert!(!holds(&entry, &program), "the child's write did not reach the entry");
    let again = build_to(&dir, &inside.join("out2"), None);
    assert!(
        text(&again.stderr).contains("lsc build: cache miss"),
        "the entry with a meta file forged through a held descriptor was a hit: {}",
        text(&again.stderr)
    );
    assert!(holds(&inside.join("out2"), &program), "the build served the child's bytes");
}

/// A kept program of the run cache, `run/<key>/<name>`, written by a
/// confined child through a descriptor it opened on a hard link to it, made
/// outside lsc's folder before the child's start, after which it removed
/// the link, so the program has one name again. A confined start no longer
/// walks `run/` on Linux (runtime/sandbox.lsc, `secondNamesSkipped`), so the
/// program and the child's write survive its start; the next `lsc run`
/// finds the program's status change time moved since its install
/// (compiler/lsc/cache.lsc, `cacheHitAt`), a miss, and keeps and runs the
/// program built again: the child's bytes never run.
#[test]
fn a_kept_program_written_through_a_held_descriptor_never_runs() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("a_kept_program_written_through_a_held_descriptor_never_runs") {
        return;
    }
    let dir = workspace("kept-held");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("hello.lsc"), HELLO).unwrap();
    let logged = [("LSC_RUN_CACHE_LOG", "1")];
    let first = lsc_with(&dir, &["run", "hello.lsc"], &logged);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let run = cache_of(&dir).join("lsc").join("run");
    let kept: Vec<PathBuf> = std::fs::read_dir(&run)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir() && path.file_name().is_some_and(|n| n.len() == 64))
        .flat_map(|folder| std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()))
        .collect();
    assert_eq!(kept.len(), 1, "the kept program: {kept:?}");
    let program = kept[0].clone();
    let clean = std::fs::read(&program).unwrap();
    std::fs::hard_link(&program, inside.join("prog")).unwrap();
    let Some(command) = bash_in(
        &dir,
        &inside,
        "exec 3<>prog
rm prog
cat /proc/self/fd/3 > .copy
size=$(stat -L -c %s /proc/self/fd/3)
printf XXXX | dd of=.copy bs=1 seek=$((size - 4)) conv=notrunc status=none
cat .copy >&3
exec 3>&-
echo written
",
    ) else {
        return;
    };
    let ran = launched(&dir, &command, &writer_spec(&inside)).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "written\n", "{}", text(&ran.stderr));
    assert!(program.exists(), "the confined start removed the kept program: run/ was walked");
    assert_eq!(program.metadata().unwrap().nlink(), 1, "the kept program has a second name");
    assert!(!holds(&program, &clean), "the child's write did not reach the kept program");
    let again = lsc_with(&dir, &["run", "hello.lsc"], &logged);
    let said = text(&again.stderr);
    assert!(again.status.success(), "{said}");
    assert!(said.contains("lsc run: cache miss"), "the written program was a hit: {said}");
    assert!(holds(&program, &clean), "the run left the child's bytes as the kept program");
    assert_eq!(text(&again.stdout), text(&first.stdout), "{said}");
}

/// The walk for second names at a confined start with `fs.write`
/// (runtime/sandbox.lsc, `removeSecondNames`) leaves out the folders
/// directly in lsc's folder whose files lsc checks as it reads them
/// (`secondNamesSkipped`: `build`, `tmp`, `pkg`, `seeds`, and on Linux
/// `run`), by their exact names there only: a file with a second name
/// outside lsc's folder keeps both names there, a kept program and a
/// folder of a skipped name in `run/` among them. Everywhere else it
/// removes the name in lsc's folder: in `pin/` (binaries run by their
/// path, unchecked), `hand-json/`, `test-facts/`, a folder it doesn't know,
/// one whose name only starts as a skipped one's does (`builds/`, `runs/`),
/// and a folder of a skipped name deeper down (`pin/build/`).
#[test]
fn the_walk_leaves_out_only_the_checked_folders_directly_in_lscs_folder() {
    use std::os::unix::fs::MetadataExt;
    if !sandbox_here("the_walk_leaves_out_only_the_checked_folders_directly_in_lscs_folder") {
        return;
    }
    let dir = workspace("walk-skips");
    let inside = granted_folder(&dir);
    let lsc_folder = cache_of(&dir).join("lsc");
    let skipped = [
        "build/entry",
        "tmp/scratch/out",
        "pkg/tree/file",
        "seeds/seed",
        "run/k/prog",
        "run/k.meta",
        "run/build/entry",
    ];
    let walked = [
        "pin/lsc",
        "hand-json/facts",
        "test-facts/facts",
        "unknown/file",
        "pin/build/entry",
        "builds/entry",
        "runs/entry",
    ];
    for (at, name) in skipped.iter().chain(walked.iter()).enumerate() {
        let file = lsc_folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, name).unwrap();
        std::fs::hard_link(&file, inside.join(format!("alias-{at}"))).unwrap();
    }
    if !confined_start(&dir, &inside) {
        return;
    }
    for name in skipped {
        let file = lsc_folder.join(name);
        assert!(file.exists(), "{name} was removed");
        assert_eq!(file.metadata().unwrap().nlink(), 2, "{name}");
    }
    for name in walked {
        assert!(!lsc_folder.join(name).exists(), "{name} kept its second name");
    }
    for at in 0..skipped.len() + walked.len() {
        assert!(inside.join(format!("alias-{at}")).exists(), "alias-{at}");
    }
}

/// With the default switches a confined start with `fs.write` where `-o`
/// is unlinks nothing in lsc's folder: each file there before it is there
/// after it, with the same inode.
#[test]
fn a_confined_start_unlinks_nothing_in_lscs_folder_with_the_default_switches() {
    if !sandbox_here("a_confined_start_unlinks_nothing_in_lscs_folder_with_the_default_switches") {
        return;
    }
    let dir = workspace("output-default-unlinks-nothing");
    let inside = granted_folder(&dir);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let built = build_to(&dir, &inside.join("out"), None);
    eprintln!(
        "a_confined_start_unlinks_nothing_in_lscs_folder_with_the_default_switches: `-o` {}",
        made_how(&built)
    );
    let before = files_under(&cache_of(&dir));
    assert!(!before.is_empty(), "no build cache entries");
    if !confined_start(&dir, &inside) {
        return;
    }
    assert_eq!(files_under(&cache_of(&dir)), before, "the confined start removed files of lsc's folder");
}

/// What the walk for second names (`removeSecondNames`) costs a confined
/// start with `fs.write`: 15 rounds, after one to warm, each one start of
/// each case in turn, so drift on the host reaches every case alike. The
/// cases: a start without `fs.write` (`fs.read,proc`), which walks
/// nothing; and starts with it (`fs,proc`) against an lsc folder of K
/// synthetic files of one name each, 100 to a folder, for K = 0, 1,000 and
/// 20,000 in `build/`, and 20,000 in `run/`, both of which the walk leaves
/// out on Linux (`secondNamesSkipped`), so they cost nothing, and 20,000 in
/// `pin/`, which it walks. Each start
/// with `fs.write` also walks the account's own lsc
/// folder and `/var/tmp/lsc-<uid>`, which K = 0 over the start without
/// `fs.write` shows. Printed as the median and the least per start and,
/// over K = 0, per file. With `LSC_WALK_COST_BEFORE` naming another lsc,
/// such as main's, each start is made through a launcher that lsc built too,
/// in turn with this one's, so one run compares the two runtimes' walks
/// round by round. A measurement, not an assertion, since hosts
/// differ, and about 20 s of confined starts, so it is left out of the
/// suite: run it with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn a_confined_starts_walk_of_lscs_folder_costs_by_its_files() {
    if !sandbox_here("a_confined_starts_walk_of_lscs_folder_costs_by_its_files") {
        return;
    }
    let dir = workspace("walk-cost");
    let rounds = 15;
    let mut launchers: Vec<(String, PathBuf)> = vec![("this lsc".to_string(), launcher(&dir))];
    if let Some(before) = std::env::var_os("LSC_WALK_COST_BEFORE").filter(|v| !v.is_empty()) {
        let built = build_with(Path::new(&before), &dir, "launcher-before", LAUNCHER);
        launchers.push((format!("before ({})", Path::new(&before).display()), built));
    }
    let mut cases: Vec<(String, &str, usize, Command)> = Vec::new();
    for (label, spec, files, folder) in [
        ("no fs.write", "fs.read,proc", 0usize, "build"),
        ("fs.write, 0 files", "fs,proc", 0, "build"),
        ("fs.write, 1000 files in build/", "fs,proc", 1_000, "build"),
        ("fs.write, 20000 files in build/", "fs,proc", 20_000, "build"),
        ("fs.write, 20000 files in run/", "fs,proc", 20_000, "run"),
        ("fs.write, 20000 files in pin/", "fs,proc", 20_000, "pin"),
    ] {
        let home = dir.join(format!("home-{}", cases.len()));
        let build = home.join("lsc").join(folder);
        std::fs::create_dir_all(&build).unwrap();
        for i in 0..files {
            let folder = build.join(format!("{:03}", i / 100));
            if i % 100 == 0 {
                std::fs::create_dir_all(&folder).unwrap();
            }
            std::fs::write(folder.join(i.to_string()), b"x").unwrap();
        }
        let Some(command) = bash_command(":", &dir, &[("XDG_CACHE_HOME", home.to_str().unwrap())]) else {
            return;
        };
        cases.push((label.to_string(), spec, files, command));
    }
    // Each launcher's times of each case.
    let mut times: Vec<Vec<Vec<std::time::Duration>>> = vec![vec![Vec::new(); cases.len()]; launchers.len()];
    for round in 0..=rounds {
        for (at, (label, spec, _, command)) in cases.iter().enumerate() {
            for (by, (who, through)) in launchers.iter().enumerate() {
                let started = std::time::Instant::now();
                let ran = launched_by(through, &dir, command, spec).output().unwrap();
                let took = started.elapsed();
                assert!(ran.status.success(), "{who}, {label}: {}", text(&ran.stderr));
                if round > 0 {
                    times[by][at].push(took);
                }
            }
        }
    }
    for (at, (_, _, files, _)) in cases.iter().enumerate() {
        let home = dir.join(format!("home-{at}"));
        assert_eq!(files_under(&home).len(), *files, "the walk removed a file of one name");
    }
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
    for ((who, _), by_case) in launchers.iter().zip(times.iter_mut()) {
        let stats: Vec<(f64, f64)> = by_case
            .iter_mut()
            .map(|t| {
                t.sort();
                (ms(t[t.len() / 2]), ms(t[0]))
            })
            .collect();
        let (base_median, base_least) = stats[1];
        for ((label, _, files, _), (median, least)) in cases.iter().zip(&stats) {
            let per_file = |over: f64| if *files > 0 { over * 1e3 / *files as f64 } else { 0.0 };
            println!(
                "confined start walk cost, {who}: {label}: median {median:.2} ms, least {least:.2} ms a start ({rounds} rounds); over fs.write with 0 files: median {:.2} ms ({:.3} us a file), least {:.2} ms ({:.3} us a file)",
                median - base_median,
                per_file(median - base_median),
                least - base_least,
                per_file(least - base_least)
            );
        }
    }
}

/// `lsc run --os-sandbox` leaves lsc's own files out of the
/// program's `fs.write`, with the cache on and off: its kept programs and
/// their meta files, the folder of an uncached build and the grants file
/// lsc2 writes in it, lsc's folder and the folder of the lsc binary. So a
/// confined program cannot change what a later run starts. It still
/// writes beside them.
#[test]
fn lsc_run_with_the_flag_leaves_lscs_own_files_out_of_fs_write() {
    if !sandbox_here("lsc_run_with_the_flag_leaves_lscs_own_files_out_of_fs_write") {
        return;
    }
    let dir = workspace("lsc-run-kept");
    let lsc_folder = cache_of(&dir).join("lsc");
    std::fs::write(dir.join("probe.lsc"), PROBE).unwrap();
    // A kept entry for the probe.
    let warm = lsc(&dir, &["run", "probe.lsc"]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    let beside_lsc = Path::new(lsc_test_compiler::path())
        .canonicalize()
        .unwrap()
        .with_file_name(format!("os-sandbox-probe-{}", std::process::id()));
    let shown = |path: &Path| path.to_str().unwrap().to_string();
    for cache in ["on", "off"] {
        let _ = std::fs::remove_file(dir.join("planted"));
        let listed = if cache == "on" {
            format!("metas:{}", shown(&lsc_folder.join("run")))
        } else {
            format!("dirs:{}", shown(&lsc_folder.join("tmp")))
        };
        let words = [
            "run".to_string(),
            "--os-sandbox".to_string(),
            "probe.lsc".to_string(),
            "--".to_string(),
            shown(&lsc_folder.join("run/planted")),
            listed,
            shown(&lsc_folder.join("planted")),
            shown(&beside_lsc),
            shown(&dir.join("planted")),
        ];
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let out = lsc_with(&dir, &words, &[("LSC_RUN_CACHE", cache)]);
        let wrote_beside_lsc = beside_lsc.exists();
        if wrote_beside_lsc {
            let _ = std::fs::remove_file(&beside_lsc);
        }
        assert!(out.status.success(), "{cache}: {}", text(&out.stderr));
        let said = text(&out.stdout);
        let lines: Vec<&str> = said.lines().collect();
        assert!(lines.len() >= 5, "{cache}: {said}");
        assert_eq!(lines[0], "refused", "{cache}: the run cache: {said}");
        // Each kept meta file, or each uncached build's grants file.
        for line in &lines[1..lines.len() - 3] {
            assert_eq!(*line, "refused", "{cache}: {said}");
        }
        assert_eq!(lines[lines.len() - 3..], ["refused", "refused", "wrote"], "{cache}: {said}");
        assert!(!wrote_beside_lsc, "{cache}");
        assert!(!lsc_folder.join("run/planted").exists(), "{cache}");
        assert_eq!(std::fs::read_to_string(dir.join("planted")).unwrap(), "planted", "{cache}");
    }
}

/// `/var/tmp/lsc-<uid>` for this process's real uid: where a confined
/// `lsc run` builds when it can't use the account's lsc folder
/// (compiler/lsc/run.lsc, `confinedScratchRoot`), and which every
/// confined start makes where missing and leaves out where it is this
/// uid's, mode 0700 (runtime/sandbox.lsc, `confinedScratchReady`).
fn confined_scratch_root() -> PathBuf {
    let uid = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("Uid:").map(|r| r.split_whitespace().next().unwrap().to_string()))
        .unwrap();
    PathBuf::from(format!("/var/tmp/lsc-{uid}"))
}

/// `lsc run --os-sandbox` never builds where the environment names (`TMPDIR`)
/// while `/var/tmp/lsc-<uid>` can be made (where it can't, see
/// compiler_lsc_run.rs, `a_fixed_folder_that_cannot_be_made_builds_once_in_tmpdir`), where a program confined beside the build could rewrite the
/// program or its grants before it starts. Where lsc's folder cannot be used (here
/// it is a file), the run builds in a fresh folder in `/var/tmp/lsc-<uid>`,
/// which it removes, with the cache on and off, and the program it starts
/// can't write there, while it writes beside it. Before this change such a run
/// refused; at its first commit it built in `TMPDIR`. Without the
/// flag the build goes to `TMPDIR`, as before.
#[test]
fn lsc_run_with_the_flag_never_builds_outside_lscs_folder() {
    if !sandbox_here("lsc_run_with_the_flag_never_builds_outside_lscs_folder") {
        return;
    }
    let dir = workspace("lsc-run-no-tmp");
    std::fs::write(dir.join("probe.lsc"), PROBE).unwrap();
    let cache = cache_of(&dir);
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("lsc"), "not a folder").unwrap();
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let root = confined_scratch_root();
    let in_root = root.join(format!("planted-{}", std::process::id()));
    let planted = dir.join("planted");
    let targets = [in_root.to_str().unwrap(), planted.to_str().unwrap()];
    for mode in ["on", "off"] {
        let _ = std::fs::remove_file(&planted);
        let mut words = vec!["run", "--os-sandbox", "probe.lsc", "--"];
        words.extend(targets);
        let out = lsc_with(&dir, &words, &[("LSC_RUN_CACHE", mode), ("TMPDIR", tmp.to_str().unwrap())]);
        assert!(out.status.success(), "{mode}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "refused\nwrote\n", "{mode}: {}", text(&out.stderr));
        assert!(!text(&out.stderr).contains("`--os-sandbox` builds in"), "{mode}: {}", text(&out.stderr));
        assert!(!in_root.exists(), "{mode}");
        let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(left.is_empty(), "{mode}: the run built in TMPDIR: {left:?}");
    }
    let free =
        lsc_with(&dir, &["run", "probe.lsc", "--", planted.to_str().unwrap()], &[("LSC_RUN_CACHE", "off")]);
    assert!(free.status.success(), "{}", text(&free.stderr));
    assert_eq!(text(&free.stdout), "wrote\n");
}

/// Every confined start makes `/var/tmp/lsc-<uid>` where it is missing, mode 0700, and leaves it out
/// (runtime/sandbox.lsc, `confinedScratchReady`): a concurrent confined program granted all of `fs`, all of
/// `fs.write`, or `fs.write.under=/var/tmp`, can't make a file in it, so it can't rewrite a confined run's
/// program or grants built there before they start. It still makes a new file directly in /tmp, as before
/// (the folder is in /var/tmp so that /tmp keeps its new entries); with `fs.write.under=/var/tmp`, /tmp is
/// outside its grant. After a confined start the folder is there, a folder of this uid's with mode 0700, so
/// a confined program never finds it missing and makes it first. The folder is shared by every test on the
/// host, so the test never removes it. On main each write is "wrote".
#[test]
fn a_confined_program_cannot_write_in_var_tmp_lsc_uid() {
    if !sandbox_here("a_confined_program_cannot_write_in_var_tmp_lsc_uid") {
        return;
    }
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    for launch in LAUNCHES {
        let dir = workspace_for("var-tmp-lsc-uid", launch);
        let probe = build(&dir, "probe", PROBE);
        let root = confined_scratch_root();
        let id = std::process::id();
        let in_root = root.join(format!("planted-{id}"));
        let in_tmp = PathBuf::from(format!("/tmp/lsc-sandbox-new-{id}"));
        for (spec, said) in [
            ("fs,args,log", "refused\nwrote\n"),
            ("fs.write,args,log", "refused\nwrote\n"),
            ("fs.write.under=/var/tmp,args,log", "refused\nrefused\n"),
        ] {
            let _ = std::fs::remove_file(&in_tmp);
            let mut command = Command::new(&probe);
            command.arg(&in_root).arg(&in_tmp).current_dir(&dir);
            let out = launched(&dir, &command, spec).output().unwrap();
            let wrote_in_tmp = in_tmp.exists();
            let _ = std::fs::remove_file(&in_tmp);
            assert!(out.status.success(), "{launch:?}, {spec}: {}", text(&out.stderr));
            assert_eq!(text(&out.stdout), said, "{launch:?}, {spec}: {}", text(&out.stderr));
            assert_eq!(wrote_in_tmp, said.ends_with("wrote\n"), "{launch:?}, {spec}");
            assert!(!in_root.exists(), "{launch:?}, {spec}");
            let info = std::fs::symlink_metadata(&root).unwrap();
            assert!(info.is_dir(), "{launch:?}, {spec}: {} is a folder", root.display());
            assert_eq!(info.permissions().mode() & 0o7777, 0o700, "{launch:?}, {spec}");
            assert_eq!(info.uid(), std::fs::metadata(&dir).unwrap().uid(), "{launch:?}, {spec}");
        }
    }
}

/// The flag confines a native run: `build`, `--target` and a second flag
/// are errors that say so, before anything is built.
#[test]
fn the_flag_is_for_a_native_run_only() {
    let dir = workspace("flag-errors");
    std::fs::write(dir.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    for (args, said) in [
        (&["build", "--os-sandbox", "a.lsc"][..], "`--os-sandbox` works only with `run`, not `build`"),
        (
            &["run", "--target", "node", "--os-sandbox", "a.lsc"][..],
            "`--os-sandbox` confines a native program",
        ),
        (&["run", "--os-sandbox", "--os-sandbox", "a.lsc"][..], "`--os-sandbox` is given twice"),
    ] {
        let out = lsc(&dir, args);
        assert!(!out.status.success(), "{args:?}");
        assert!(text(&out.stderr).contains(said), "{args:?}: {}", text(&out.stderr));
    }
    // After the first source, the flag is the program's own argument.
    let out = lsc(&dir, &["run", "a.lsc", "--os-sandbox"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "a\n");
}

/// Writes `x` to each path its arguments name and prints, a line each,
/// `wrote`, `refused` (a `PermissionError`) or `other: ` and the error.
const WRITE_EACH: &str = "fn main[fs, args, log]() -> null:
  for path in args.list():
    wrote <= fs.writeText(path, \"x\")
    if wrote is PermissionError:
      log(\"refused\")
    elif wrote is IoError:
      log(\"other: \" + wrote.message)
    else:
      log(\"wrote\")
  null
";

/// Prints the text of each file its arguments name, or `refused` (a
/// `PermissionError`) or `other: ` and the error, a line each.
const READ_EACH: &str = "fn main[fs.read, args, log]() -> null:
  for path in args.list():
    text <= fs.readTextStrict(path)
    if text is PermissionError:
      log(\"refused\")
    elif text is IoError:
      log(\"other: \" + text.message)
    else:
      log(text.trim())
  null
";

/// A case's folder for a grant's path, `inside`, made in `dir`, as the
/// start takes it: absolute, with no symlink on the way (the workspace may
/// sit under one), so the start does not refuse it (runtime/sandbox.lsc,
/// `confinePathsCheck`).
fn granted_folder(dir: &Path) -> PathBuf {
    let inside = dir.join("inside");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::canonicalize(&inside).unwrap()
}

/// A program granted `fs.under=<dir>` writes beneath `<dir>` and gets the sandbox's refusal (a
/// `PermissionError`) writing in a folder beside the workspace. On main `proc.grantsOf` refuses
/// `fs.under=<dir>` as no capability, so the launch fails; under `lsc run --os-sandbox` the path
/// dropped to plain `fs`, rooted at /. `fs.read` beside `fs.write.under=<dir>` holds writes the
/// same way. A plain `fs` grant still writes outside, as before.
#[test]
fn fs_under_confines_writes_to_its_folder() {
    if !sandbox_here("fs_under_confines_writes_to_its_folder") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-write", launch);
        let inside = granted_folder(&dir);
        let outside = workspace_for("fs-under-write-outside", launch);
        let write = build(&dir, "write", WRITE_EACH);
        let inner = inside.join("a.txt");
        let outer = outside.join("b.txt");
        let paths = [inner.to_str().unwrap(), outer.to_str().unwrap()];
        let under = format!("fs.under={}", inside.display());
        let write_under = format!("fs.write.under={}", inside.display());
        for capabilities in
            [vec![under.as_str(), "args", "log"], vec!["fs.read", write_under.as_str(), "args", "log"]]
        {
            let _ = std::fs::remove_file(&inner);
            let out = run_confined(launch, &write, &paths, &dir, &capabilities);
            assert!(
                out.status.success(),
                "{launch:?}, {capabilities:?}: on main the launch fails at `proc.grantsOf`: {}",
                text(&out.stderr)
            );
            assert_eq!(
                text(&out.stdout),
                "wrote\nrefused\n",
                "{launch:?}, {capabilities:?}: {}",
                text(&out.stderr)
            );
            assert_eq!(std::fs::read_to_string(&inner).unwrap(), "x", "{launch:?}");
            assert!(!outer.exists(), "{launch:?}, {capabilities:?}");
        }

        let whole = run_confined(launch, &write, &paths, &dir, &["fs", "args", "log"]);
        assert!(whole.status.success(), "{launch:?}: {}", text(&whole.stderr));
        assert_eq!(text(&whole.stdout), "wrote\nwrote\n", "{launch:?}: plain `fs` writes outside, as before");
        assert_eq!(std::fs::read_to_string(&outer).unwrap(), "x", "{launch:?}");
    }
}

/// A program granted `fs.read.under=<dir>` reads beneath `<dir>` and gets the sandbox's refusal
/// reading a file in a folder beside the workspace. On main `proc.grantsOf` refuses
/// `fs.read.under=<dir>` as no capability, so the launch fails; under `lsc run --os-sandbox` the
/// path dropped to plain `fs.read`, rooted at /. Plain `fs.read` still reads it.
#[test]
fn fs_read_under_confines_reads_to_its_folder() {
    if !sandbox_here("fs_read_under_confines_reads_to_its_folder") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-read", launch);
        let inside = granted_folder(&dir);
        let outside = workspace_for("fs-under-read-outside", launch);
        std::fs::write(inside.join("a.txt"), "in\n").unwrap();
        std::fs::write(outside.join("b.txt"), "out\n").unwrap();
        let read = build(&dir, "read", READ_EACH);
        let inner = inside.join("a.txt");
        let outer = outside.join("b.txt");
        let paths = [inner.to_str().unwrap(), outer.to_str().unwrap()];
        let under = format!("fs.read.under={}", inside.display());
        let out = run_confined(launch, &read, &paths, &dir, &[under.as_str(), "args", "log"]);
        assert!(
            out.status.success(),
            "{launch:?}: on main the launch fails at `proc.grantsOf`: {}",
            text(&out.stderr)
        );
        assert_eq!(text(&out.stdout), "in\nrefused\n", "{launch:?}: {}", text(&out.stderr));

        let whole = run_confined(launch, &read, &paths, &dir, &["fs.read", "args", "log"]);
        assert!(whole.status.success(), "{launch:?}: {}", text(&whole.stderr));
        assert_eq!(text(&whole.stdout), "in\nout\n", "{launch:?}: plain `fs.read` reads outside, as before");
    }
}

/// A grant's path the start refuses fails it of kind `invalid`, and runs
/// nothing (runtime/sandbox.lsc, `confinePathsInvalid`): one with a `..`
/// part, an empty part (`/a//b`) or a `.` part (`/a/./b`), whose text is
/// not the one name the paths left out are compared by, and one with a
/// symlink on the way, which a rule would follow to another folder than
/// the one named.
#[test]
fn a_grant_path_with_a_dotdot_or_a_symlink_fails_the_start() {
    if !sandbox_here("a_grant_path_with_a_dotdot_or_a_symlink_fails_the_start") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-refused", launch);
        let inside = granted_folder(&dir);
        let link = dir.join("link");
        std::os::unix::fs::symlink(&inside, &link).unwrap();
        let link = std::fs::canonicalize(&dir).unwrap().join("link");
        let write = build(&dir, "write", WRITE_EACH);
        let canonical = std::fs::canonicalize(&dir).unwrap();
        for path in [
            format!("{}/../inside", inside.display()),
            format!("{}//inside", canonical.display()),
            format!("{}/./inside", canonical.display()),
            link.display().to_string(),
        ] {
            let under = format!("fs.under={path}");
            let out = run_confined(launch, &write, &[], &dir, &[under.as_str(), "args", "log"]);
            assert!(!out.status.success(), "{launch:?}, {path}");
            assert!(
                text(&out.stderr).contains("no symlink on the way"),
                "{launch:?}, {path}: {}",
                text(&out.stderr)
            );
            assert_eq!(text(&out.stdout), "", "{launch:?}, {path}");
        }
    }
}

/// Under writes (runtime/sandbox.lsc, `underWrites`): `fs.write.under=<dir>` where `<dir>` holds lsc's
/// folder (here `XDG_CACHE_HOME`, beneath it) and a folder `LSC_CONFINE_KEEP_OUT` names. Beneath `<dir>`
/// the child writes beside them (the records beside the route that are beneath `<dir>` stay), but not in
/// lsc's folder or the kept folder, nor directly in `<dir>`, a folder on the way to them (it gets listings
/// only), nor outside `<dir>`. A write path beneath lsc's folder gets no rule at all. On main
/// `proc.grantsOf` refuses `fs.write.under=<dir>` as no capability, so the launch fails.
#[test]
fn fs_write_under_a_folder_holding_lscs_folder_still_leaves_it_out() {
    if !sandbox_here("fs_write_under_a_folder_holding_lscs_folder_still_leaves_it_out") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-kept", launch);
        let outside = workspace_for("fs-under-kept-outside", launch);
        let probe = build(&dir, "probe", PROBE);
        let granted = std::fs::canonicalize(&dir).unwrap();
        let cache = granted.join("home-cache");
        let kept = granted.join("kept");
        for folder in [cache.join("lsc/run"), cache.join("other"), granted.join("work"), kept.clone()] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let shown = |path: PathBuf| path.to_str().unwrap().to_string();
        let targets = [
            shown(cache.join("lsc/run/planted")),
            shown(cache.join("other/planted")),
            shown(granted.join("work/planted")),
            shown(kept.join("planted")),
            shown(granted.join("planted")),
            shown(outside.join("planted")),
        ];
        let spec = format!("fs.write.under={},args,log", granted.display());
        let mut command = Command::new(&probe);
        command
            .args(&targets)
            .current_dir(&dir)
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_CONFINE_KEEP_OUT", &kept);
        let out = launched(&dir, &command, &spec).output().unwrap();
        assert!(
            out.status.success(),
            "{launch:?}: on main the launch fails at `proc.grantsOf`: {}",
            text(&out.stderr)
        );
        assert_eq!(
            text(&out.stdout),
            "refused\nwrote\nwrote\nrefused\nrefused\nrefused\n",
            "{launch:?}: {}",
            text(&out.stderr)
        );
        assert!(!cache.join("lsc/run/planted").exists() && !kept.join("planted").exists(), "{launch:?}");

        // A write path beneath lsc's folder: no rule, so refused there too.
        let spec = format!("fs.write.under={},args,log", cache.join("lsc/run").display());
        let mut command = Command::new(&probe);
        command.arg(cache.join("lsc/run/planted")).current_dir(&dir).env("XDG_CACHE_HOME", &cache);
        let out = launched(&dir, &command, &spec).output().unwrap();
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "refused\n", "{launch:?}: {}", text(&out.stderr));
    }
}

/// The start takes at most 64 grant paths (runtime/sandbox.lsc,
/// `confinePathLimit`): 64 start the child, and a 65th fails the start of
/// kind `invalid`, naming the limit, and runs nothing.
#[test]
fn more_than_64_grant_paths_fail_the_start() {
    if !sandbox_here("more_than_64_grant_paths_fail_the_start") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-limit", launch);
        let inside = granted_folder(&dir);
        let write = build(&dir, "write", WRITE_EACH);
        let under = format!("fs.read.under={}", inside.display());
        let mut capabilities = vec!["args", "log"];
        capabilities.extend(std::iter::repeat_n(under.as_str(), 64));
        let out = run_confined(launch, &write, &[], &dir, &capabilities);
        assert!(out.status.success(), "{launch:?}: 64 paths: {}", text(&out.stderr));

        capabilities.push(under.as_str());
        let out = run_confined(launch, &write, &[], &dir, &capabilities);
        assert!(!out.status.success(), "{launch:?}: 65 paths");
        assert!(text(&out.stderr).contains("at most 64 of them"), "{launch:?}: {}", text(&out.stderr));
    }
}

/// Write paths narrow writes, not `listen`: a program granted `listen` and
/// `fs.write.under=<dir>` makes its unix socket's file outside `<dir>`, as
/// one without `fs.write` does, with `fs.read` whole beside them or not
/// (runtime/sandbox.lsc, `landlockPrepare`). On main `proc.grantsOf`
/// refuses `fs.write.under=<dir>` as no capability, so the launch fails.
#[test]
fn listen_with_write_paths_makes_a_socket_outside_them() {
    if !sandbox_here("listen_with_write_paths_makes_a_socket_outside_them") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("fs-under-listen", launch);
        let inside = granted_folder(&dir);
        let listen = build(&dir, "listen", LISTEN_UNIX);
        let under = format!("fs.write.under={}", inside.display());
        for capabilities in
            [vec!["listen", under.as_str(), "log"], vec!["listen", "fs.read", under.as_str(), "log"]]
        {
            let _ = std::fs::remove_file(dir.join("s.sock"));
            let out = run_confined(launch, &listen, &[], &dir, &capabilities);
            assert!(
                out.status.success(),
                "{launch:?}, {capabilities:?}: on main the launch fails at `proc.grantsOf`: {}",
                text(&out.stderr)
            );
            assert_eq!(text(&out.stdout), "listening\n", "{launch:?}, {capabilities:?}");
            assert!(dir.join("s.sock").exists(), "{launch:?}, {capabilities:?}");
        }
    }
}

/// `proc.grantsOf` takes `fs.under=<path>`, `fs.read.under=<path>` and
/// `fs.write.under=<path>` into `fs_read_under` and `fs_write_under`
/// (compiler/lsc/carried/proc_grants.lsc); a whole grant of the same
/// capability beside a path wins; and a path that is not absolute is an
/// `InvalidError`.
#[test]
fn grants_of_takes_a_path_for_fs() {
    let dir = workspace("grants-of-paths");
    let probe = build(
        &dir,
        "probe",
        "fn show[proc, log](names: List<str>) -> null:
  made = proc.grantsOf(names, best_effort: false)
  if made is IoError:
    log(made.message)
    return null
  log(f'${made.fs_read} ${made.fs_write} [${made.fs_read_under.join(\",\")}] [${made.fs_write_under.join(\",\")}]')
  null

fn main[proc, log]():
  await show([\"fs.under=/a\", \"fs.read.under=/b\"])
  await show([\"fs.write.under=/c\", \"fs.read\", \"fs.read.under=/b\"])
  await show([\"fs\", \"fs.under=/a\"])
  await show([\"fs.under=data\"])
",
    );
    let out = Command::new(&probe).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "true true [/a,/b] [/a]\n\
         true true [] [/c]\n\
         true true [] []\n\
         `fs.under=data`: `proc.grantsOf` takes an absolute path with no NUL byte after `fs.under=`; `fs.realPath` gives one\n"
    );
}

/// Starts the program its first argument names with the rest, and prints
/// its exit code. It lists `fs` so that `--grant fs.under=<dir>` narrows
/// it, and uses it only through the child, which holds the OS rules the
/// run gives it.
const SPAWN: &str = "fn main[proc, fs, args, log]() -> null | IoError:
  words = args.list()
  child <= proc.start(words.get(0) ?: \"missing\", args: words.slice(1, words.length()) ?: [])
  code <= child!.wait()
  log(code!)
  null
";

/// `lsc run --os-sandbox --grant fs.under=inside` gives the program rules beneath `inside` only,
/// resolved once at the start (compiler/lsc/run.lsc, `osPathNames`), on the run that builds it and
/// on a cache hit. The language holds the program's own calls to the narrowing already, so the
/// child it starts, `touch`, stands for code that gets past the language: it makes a file in
/// `inside` and is refused one in a folder beside the workspace. On main the outside `touch`
/// succeeds (exit 0), as the grant gave plain `fs`, rooted at /. With `--grant fs`, it still does.
#[test]
fn lsc_run_with_the_flag_holds_a_path_grant_to_its_folder() {
    if !sandbox_here("lsc_run_with_the_flag_holds_a_path_grant_to_its_folder") {
        return;
    }
    let touch = "/usr/bin/touch";
    if !Path::new(touch).exists() {
        eprintln!("lsc_run_with_the_flag_holds_a_path_grant_to_its_folder: skipped: no {touch}");
        return;
    }
    let dir = workspace("lsc-run-fs-under");
    granted_folder(&dir);
    let outside = workspace("lsc-run-fs-under-outside");
    let outer = outside.join("b.txt");
    std::fs::write(dir.join("spawn.lsc"), SPAWN).unwrap();
    let grants = ["--grant", "proc", "--grant", "args", "--grant", "log"];
    let env = [("LSC_RUN_CACHE_LOG", "1")];
    let mut under = vec!["run", "--os-sandbox", "--grant", "fs.under=inside"];
    under.extend(grants);
    under.extend(["spawn.lsc", "--", touch]);
    for (round, hit) in [("fresh", false), ("cached", true)] {
        let _ = std::fs::remove_file(dir.join("inside/a.txt"));
        let mut words = under.clone();
        words.extend(["inside/a.txt"]);
        let out = lsc_with(&dir, &words, &env);
        assert!(out.status.success(), "{round}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "0\n", "{round}: {}", text(&out.stderr));
        assert!(dir.join("inside/a.txt").exists(), "{round}");
        assert_eq!(text(&out.stderr).contains("lsc run: cache hit\n"), hit, "{round}: {}", text(&out.stderr));

        let mut words = under.clone();
        words.push(outer.to_str().unwrap());
        let out = lsc_with(&dir, &words, &env);
        assert!(out.status.success(), "{round}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "1\n",
            "{round}: on main the outside touch succeeds: {}",
            text(&out.stderr)
        );
        assert!(!outer.exists(), "{round}");
    }

    let mut whole = vec!["run", "--os-sandbox", "--grant", "fs"];
    whole.extend(grants);
    whole.extend(["spawn.lsc", "--", touch, outer.to_str().unwrap()]);
    let out = lsc_with(&dir, &whole, &env);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "0\n", "plain `fs` writes outside, as before: {}", text(&out.stderr));
    assert!(outer.exists());
}

/// A program that may listen but not connect: its listener's socket file
/// is made, and its `connect` fails at the OS (a stream socket of its own,
/// so a unix socket such as a container daemon's is out of reach too).
#[test]
fn a_program_that_may_only_listen_listens_but_connects_nowhere() {
    if !sandbox_here("a_program_that_may_only_listen_listens_but_connects_nowhere") {
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("listen-only", launch);
        let listen = build(&dir, "listen", LISTEN_UNIX);
        let out = run_confined(launch, &listen, &[], &dir, &["listen", "log"]);
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "listening\n", "{launch:?}");
        assert!(dir.join("s.sock").exists(), "{launch:?}");

        let connect = build(&dir, "connect", CONNECT);
        let denied = run_confined(launch, &connect, &[], &dir, &["listen", "log"]);
        assert!(!denied.status.success(), "{launch:?}");
        assert!(
            text(&denied.stderr).contains("operation not permitted (EPERM)"),
            "{launch:?}: {}",
            text(&denied.stderr)
        );
    }
}

/// Moving a file into another folder works under `fs` and under
/// `fs.write`: a Landlock domain refuses it (EXDEV) unless a rule allows it.
#[test]
fn a_move_into_another_folder_works_with_fs() {
    if !sandbox_here("a_move_into_another_folder_works_with_fs") {
        return;
    }
    if sandbox_warnings().iter().any(|w| w.contains("(EXDEV)")) {
        eprintln!(
            "a_move_into_another_folder_works_with_fs: skipped: Landlock ABI 1 refuses every such move"
        );
        return;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("move", launch);
        let moves = build(&dir, "move", MOVE);
        for capabilities in [&["fs", "log"][..], &["fs.write", "log"][..]] {
            for folder in ["a", "b"] {
                let _ = std::fs::remove_dir_all(dir.join(folder));
                std::fs::create_dir(dir.join(folder)).unwrap();
            }
            let out = run_confined(launch, &moves, &[], &dir, capabilities);
            assert!(out.status.success(), "{launch:?}, {capabilities:?}: {}", text(&out.stderr));
            assert_eq!(text(&out.stdout), "moved\n", "{launch:?}");
            assert!(dir.join("b/x").exists() && !dir.join("a/x").exists(), "{launch:?}");
        }
    }
}

/// Without `fs.write`, changing a file's mode fails at the OS too, though
/// Landlock does not cover it.
#[test]
fn a_mode_change_the_grants_leave_out_fails_at_the_os() {
    if !sandbox_here("a_mode_change_the_grants_leave_out_fails_at_the_os") {
        return;
    }
    let mode = |file: &Path| {
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(file).unwrap().permissions())
    };
    for launch in LAUNCHES {
        let dir = workspace_for("chmod", launch);
        let file = dir.join("f");
        std::fs::write(&file, "x").unwrap();
        let before = mode(&file);
        let Some(denied) = bash(launch, "chmod 600 f", &dir, &["fs.read", "proc"], &[]) else { return };
        assert!(!denied.status.success(), "{launch:?}");
        assert!(
            text(&denied.stderr).contains("Operation not permitted"),
            "{launch:?}: {}",
            text(&denied.stderr)
        );
        assert_eq!(mode(&file), before, "{launch:?}");

        let granted = bash(launch, "chmod 600 f", &dir, &["fs.read", "fs.write", "proc"], &[]).unwrap();
        assert!(granted.status.success(), "{launch:?}: {}", text(&granted.stderr));
        assert_eq!(mode(&file) & 0o777, 0o600, "{launch:?}");
    }
}

/// Without `env`, the program starts with only the variables the runtime
/// reads for itself, so a secret in the launcher's environment is not in
/// its memory.
#[test]
fn the_environment_without_env_holds_only_the_runtimes_variables() {
    if !sandbox_here("the_environment_without_env_holds_only_the_runtimes_variables") {
        return;
    }
    // bash sets a PATH of its own when it has none, so HOME stands for
    // the rest.
    let script = "echo \"${LSC_TEST_SECRET:-absent} ${LSC_CPU_WORKERS:-none} ${HOME:-nohome}\"";
    let env = [("LSC_TEST_SECRET", "s3cret"), ("LSC_CPU_WORKERS", "3"), ("HOME", "/home/someone")];
    for launch in LAUNCHES {
        let dir = workspace_for("env", launch);
        let Some(cleared) = bash(launch, script, &dir, &["fs.read", "proc"], &env) else { return };
        assert!(cleared.status.success(), "{launch:?}: {}", text(&cleared.stderr));
        assert_eq!(text(&cleared.stdout), "absent 3 nohome\n", "{launch:?}");

        let kept = bash(launch, script, &dir, &["fs.read", "proc", "env"], &env).unwrap();
        assert_eq!(text(&kept.stdout), "s3cret 3 /home/someone\n", "{launch:?}");
    }
}

/// A descriptor the launcher inherited without close-on-exec is closed in
/// the program, since no rule holds an open file. Run without the rules,
/// the same script writes through it. Through LightScript's start, the
/// runtime's own pass before the clone marks it close-on-exec too, so this
/// case holds either step; the child's own pass covers a descriptor that
/// another thread opens between the two.
#[test]
fn a_descriptor_the_launcher_leaks_closes_at_exec() {
    if !sandbox_here("a_descriptor_the_launcher_leaks_closes_at_exec") {
        return;
    }
    unsafe extern "C" {
        fn fcntl(fd: i32, command: i32, ...) -> i32;
        fn close(fd: i32) -> i32;
    }
    const F_DUPFD: i32 = 0;
    for launch in LAUNCHES {
        let dir = workspace_for("leak", launch);
        let target = std::fs::File::create(dir.join("leaked.txt")).unwrap();
        // SAFETY: a copy of a descriptor this test owns, at 200 or above, so
        // that it is none of bash's own (it saves descriptors from 10); the
        // copy has no close-on-exec, as a careless launcher's would, and is
        // closed below.
        let leaked = unsafe { fcntl(std::os::fd::AsRawFd::as_raw_fd(&target), F_DUPFD, 200i32) };
        assert!(leaked >= 200);
        let script = format!("{{ echo through >&{leaked}; }} 2>/dev/null && echo wrote || echo closed");
        let Some(sandboxed) = bash(launch, &script, &dir, &["fs.read", "proc"], &[]) else {
            unsafe { close(leaked) };
            return;
        };
        let free = Command::new("/bin/bash").args(["-c", &script]).current_dir(&dir).output().unwrap();
        // SAFETY: closed once.
        unsafe { close(leaked) };
        assert_eq!(text(&sandboxed.stdout), "closed\n", "{launch:?}: {}", text(&sandboxed.stderr));
        assert_eq!(text(&free.stdout), "wrote\n");
        assert_eq!(std::fs::read_to_string(dir.join("leaked.txt")).unwrap(), "through\n");
    }
}

/// With `proc`, which bash needs to start (see `bash`), a program can
/// signal a process outside its rules, here the test itself: from Linux
/// 6.12 (Landlock ABI 6) the rules scope signals only for a program without
/// `proc` (runtime/sandbox.lsc, `landlockPrepare`). No LightScript program
/// can signal a process it did not start (`proc.alive` reads EPERM as
/// alive), so the scope itself has no case here. Its case through the Rust
/// lsc's own plan went with the Rust lsc's sources.
#[test]
fn a_signal_with_proc_reaches_a_process_outside_the_rules() {
    if !sandbox_here("a_signal_with_proc_reaches_a_process_outside_the_rules") {
        return;
    }
    let dir = workspace("signal");
    let script = format!(
        "kill -0 $$ && {{ kill -0 {} 2>/dev/null && echo sent || echo refused; }}",
        std::process::id()
    );
    for launch in LAUNCHES {
        let Some(granted) = bash(launch, &script, &dir, &["fs.read", "proc"], &[]) else { return };
        assert_eq!(text(&granted.stdout), "sent\n", "{launch:?}: {}", text(&granted.stderr));
    }
}

/// A static C program that tries each signal call `signalsOwnOnly`
/// (runtime/sandbox.lsc) holds, and the calls that name where a
/// descriptor's SIGIO goes: to the process its first argument names
/// (signal 0, then SIGCONT, which changes nothing for a running process),
/// its process group, and itself (SIGUSR1). It prints `sent` (the call
/// returned 0), `refused` (EPERM) or `other` for each, then how many
/// SIGUSR1s it took.
const SIGNALLER_C: &str = r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <pthread.h>
#include <linux/sched.h>
#include <unistd.h>
static volatile sig_atomic_t got;
/* A fork's answer: the child ends at once; `sent` once the parent has
   reaped it. */
static const char *forked(long r) {
  if (r == 0) _exit(0);
  if (r > 0) { waitpid((pid_t)r, NULL, 0); return "sent"; }
  return errno == EPERM ? "refused" : errno == ENOSYS ? "nosys" : "other";
}
static void *idle(void *x) { return x; }
static void took(int s) { (void)s; got++; }
static const char *tried(long r) {
  return r == 0 ? "sent" : r > 0 ? "other" : errno == EPERM ? "refused" : errno == ENOSYS ? "nosys" : "other";
}
int main(int argc, char **argv) {
  if (argc < 2) return 2;
  pid_t other = atoi(argv[1]);
  pid_t me = getpid();
  signal(SIGUSR1, took);
  printf("%s\n", tried(kill(other, 0)));
  printf("%s\n", tried(kill(other, SIGCONT)));
  printf("%s\n", tried(kill(0, SIGCONT)));
  printf("%s\n", tried(syscall(SYS_tkill, other, SIGCONT)));
  printf("%s\n", tried(syscall(SYS_tgkill, other, other, SIGCONT)));
  printf("%s\n", tried(kill(me, SIGUSR1)));
  printf("%s\n", tried(syscall(SYS_tgkill, me, me, SIGUSR1)));
  printf("%s\n", tried(syscall(SYS_tkill, me, SIGUSR1)));
  printf("%d\n", (int)got);
  int p[2];
  if (pipe(p) != 0) return 3;
  printf("%s\n", tried(fcntl(p[0], F_SETOWN, other)));
  printf("%s\n", tried(fcntl(p[0], F_SETOWN, me)));
  struct f_owner_ex ex = { F_OWNER_PID, other };
  printf("%s\n", tried(fcntl(p[0], F_SETOWN_EX, &ex)));
  int owner = other;
  printf("%s\n", tried(ioctl(p[0], 0x8901 /* FIOSETOWN */, &owner)));
  struct rlimit lim;
  printf("%s\n", tried(prlimit(other, RLIMIT_NOFILE, NULL, &lim)));
  printf("%s\n", tried(prlimit(0, RLIMIT_NOFILE, NULL, &lim)));
  errno = 0;
  int nice = getpriority(PRIO_PROCESS, other);
  printf("%s\n", errno ? "other" : tried(setpriority(PRIO_PROCESS, other, nice)));
  printf("%s\n", tried(setpriority(PRIO_PROCESS, 0, getpriority(PRIO_PROCESS, 0))));
  /* KEYCTL_GET_KEYRING_ID (0) of the session keyring (-3): its id, which
     is not 0, unconfined. */
  printf("%s\n", tried(syscall(SYS_keyctl, 0, -3, 0)));
  /* The rest of the filter's entries. Where a call would change the other
     process, its arguments are ones the kernel rejects after letting the
     call through (EINVAL, EFAULT or ESRCH: `other`), so nothing changes
     unconfined, and the filter's refusal (`refused`, or `nosys` for the
     keyrings) shows apart. */
  siginfo_t si;
  memset(&si, 0, sizeof si);
  si.si_code = SI_QUEUE;
  si.si_pid = me;
  si.si_uid = getuid();
  printf("%s\n", tried(syscall(SYS_rt_sigqueueinfo, other, 0, &si)));
  printf("%s\n", tried(syscall(SYS_rt_tgsigqueueinfo, other, other, 0, &si)));
  long pfd = syscall(SYS_pidfd_open, other, 0);
  printf("%s\n", pfd < 0 ? "other" : tried(syscall(SYS_pidfd_send_signal, pfd, 0, NULL, 0)));
  printf("%s\n", tried(ioctl(p[0], 0x8902 /* SIOCSPGRP */, &owner)));
  printf("%s\n", tried(syscall(SYS_sched_setaffinity, other, 0, NULL)));
  printf("%s\n", tried(syscall(SYS_sched_setscheduler, other, 0, NULL)));
  printf("%s\n", tried(syscall(SYS_sched_setparam, other, NULL)));
  printf("%s\n", tried(syscall(SYS_sched_setattr, other, NULL, 0)));
  printf("%s\n", tried(syscall(SYS_ioprio_set, 1 /* IOPRIO_WHO_PROCESS */, other, -1)));
  printf("%s\n", tried(setpriority(PRIO_PGRP, -1, 0)));
  printf("%s\n", tried(setpriority(PRIO_USER, -1, 0)));
  printf("%s\n", tried(syscall(SYS_add_key, "", "x", NULL, 0, -3)));
  printf("%s\n", tried(syscall(SYS_request_key, "", "x", NULL, 0)));
  /* Limit 6: a new process (glibc's fork, clone without CLONE_THREAD;
     clone3; on x86_64 the fork and vfork calls) and a thread
     (pthread_create, which tries clone3 and falls back to clone with
     CLONE_THREAD). */
  printf("%s\n", forked(fork()));
  struct clone_args ca;
  memset(&ca, 0, sizeof ca);
  ca.exit_signal = SIGCHLD;
  printf("%s\n", forked(syscall(SYS_clone3, &ca, sizeof ca)));
#ifdef SYS_fork
  printf("%s\n", forked(syscall(SYS_fork)));
#endif
#ifdef SYS_vfork
  { pid_t v = vfork(); if (v == 0) _exit(0); printf("%s\n", forked(v)); }
#endif
  pthread_t t;
  printf("%s\n", pthread_create(&t, NULL, idle, NULL) == 0 && pthread_join(t, NULL) == 0 ? "sent" : "other");
  /* System V IPC and POSIX message queues (limit 7): each with arguments
     the kernel rejects (EINVAL, ENOENT or EBADF: `other`) unconfined, so
     nothing is made or changed, and the filter's ENOSYS (`nosys`) shows
     apart. */
  printf("%s\n", tried(syscall(SYS_shmget, 0 /* IPC_PRIVATE */, 0, 0)));
  printf("%s\n", tried(syscall(SYS_shmat, -1, NULL, 0)));
  printf("%s\n", tried(syscall(SYS_shmctl, -1, 2 /* IPC_STAT */, NULL)));
  printf("%s\n", tried(syscall(SYS_shmdt, (void *)1)));
  printf("%s\n", tried(syscall(SYS_semget, 0 /* IPC_PRIVATE */, -1, 0)));
  printf("%s\n", tried(syscall(SYS_semop, -1, NULL, 0)));
  printf("%s\n", tried(syscall(SYS_semctl, -1, 0, 2 /* IPC_STAT */, NULL)));
  printf("%s\n", tried(syscall(SYS_semtimedop, -1, NULL, 0, NULL)));
  printf("%s\n", tried(syscall(SYS_msgget, 0x7ffffff1, 0)));
  printf("%s\n", tried(syscall(SYS_msgsnd, -1, NULL, 0, 0)));
  printf("%s\n", tried(syscall(SYS_msgrcv, -1, NULL, 0, 0, 0)));
  printf("%s\n", tried(syscall(SYS_msgctl, -1, 2 /* IPC_STAT */, NULL)));
  printf("%s\n", tried(syscall(SYS_mq_open, "lcju-none", 0, 0, NULL)));
  printf("%s\n", tried(syscall(SYS_mq_unlink, "lcju-none")));
  printf("%s\n", tried(syscall(SYS_mq_timedsend, -1, "", 0, 0, NULL)));
  printf("%s\n", tried(syscall(SYS_mq_timedreceive, -1, NULL, 0, NULL, NULL)));
  printf("%s\n", tried(syscall(SYS_mq_notify, -1, NULL)));
  printf("%s\n", tried(syscall(SYS_mq_getsetattr, -1, NULL, NULL)));
  return 0;
}
"#;

/// Without `proc`, a program signals only its own process, on every kernel the tests run on: from
/// Landlock ABI 6 by Landlock's signal scope, before it by the filter's signal checks
/// (runtime/sandbox.lsc, `signalsOwnOnly`), which this case covers on Linux 6.8. No LightScript
/// program can signal without `proc`, and a dynamically linked program needs `proc` to start, so
/// the child is a static C program (`SIGNALLER_C`, built with `cc -static`; the case is skipped,
/// saying so, where that can't be built), started by `proc.start(confine:)` as `lsc run
/// --os-sandbox` starts a program:
/// 1. signal 0 to another process goes through the filter (it sends
///    nothing, and `proc.alive` reads its answer); from ABI 6 Landlock's
///    scope answers EPERM for a live one, which `proc.alive` reads as
///    alive too;
/// 2. a signal to another process is refused, by kill, tkill and tgkill;
///    to its process group it is refused by the filter, and from ABI 6
///    reaches the program alone, which the kernel reports as sent;
/// 3. signals to itself, and to its own thread, are delivered;
/// 4. below ABI 6, naming another process as a descriptor's SIGIO owner
///    (F_SETOWN, F_SETOWN_EX, FIOSETOWN) is refused, and naming itself is
///    allowed; from ABI 6 Landlock lets the call through and holds the
///    signal when it would be sent;
/// 5. on every ABI, reading or setting another process's limits
///    (prlimit64, whose RLIMIT_CPU could kill it) and priority is
///    refused, and its own are not;
/// 6. on every ABI, the keyrings (keyctl, add_key, request_key) answer
///    ENOSYS, as a kernel without keyrings does;
/// 7. the rest of the filter's entries each refuse another process:
///    rt_sigqueueinfo, rt_tgsigqueueinfo and pidfd_send_signal (by the
///    filter below ABI 6, by Landlock's scope from it), SIOCSPGRP (below
///    ABI 6), and on every ABI the sched_set calls, ioprio_set and
///    setpriority on a process group or a user;
/// 8. below ABI 6, a new process is refused: glibc's fork (clone without CLONE_THREAD) and x86_64's
///    fork and vfork calls EPERM, clone3 ENOSYS, while a thread still
///    starts; from
///    ABI 6 both start, as Landlock's scope holds the child's signals.
#[test]
fn without_proc_a_signal_reaches_only_the_programs_own_process() {
    let name = "without_proc_a_signal_reaches_only_the_programs_own_process";
    if !sandbox_here(name) {
        return;
    }
    let dir = workspace("signal-own");
    std::fs::write(dir.join("signaller.c"), SIGNALLER_C).unwrap();
    let built = Command::new("cc")
        .args(["-static", "-O0", "-pthread", "-o", "signaller", "signaller.c"])
        .current_dir(&dir)
        .output();
    match built {
        Ok(out) if out.status.success() => {}
        // Only a toolchain without a static libc skips; an error in the
        // program itself fails the case.
        Ok(out) if text(&out.stderr).contains("cannot find -l") => {
            assert!(!in_ci(), "{name}: this CI lane has no static libc to build SIGNALLER_C");
            eprintln!("{name}: skipped: no static libc: {}", text(&out.stderr));
            return;
        }
        Ok(out) => panic!("`cc -static` failed on SIGNALLER_C: {}", text(&out.stderr)),
        Err(e) => {
            assert!(!in_ci(), "{name}: this CI lane has no cc: {e}");
            eprintln!("{name}: skipped: no cc: {e}");
            return;
        }
    }
    let me = std::process::id().to_string();
    let scoped = landlock_abi() >= 6;
    // A pipe takes no FIOSETOWN (an error other than EPERM), so that line
    // is `other` where the filter does not refuse it first.
    let (zero, group, owner, ioctl_owner) =
        if scoped { ("refused", "sent", "sent", "other") } else { ("sent", "refused", "refused", "refused") };
    // Without `proc`, the IPC calls are ENOSYS, as from a kernel without
    // System V IPC or POSIX message queues (limit 7).
    let ipc = "nosys\n".repeat(18);
    // Limit 6: below ABI 6 a new process is refused (clone3 ENOSYS) and a
    // thread starts; from ABI 6 Landlock's scope holds a forked child's
    // signals, so both start. The fork and vfork calls are x86_64's
    // alone.
    let fork_call = cfg!(target_arch = "x86_64");
    let forks = if scoped {
        format!("sent\nsent\n{}sent\n", if fork_call { "sent\nsent\n" } else { "" })
    } else {
        format!("refused\nnosys\n{}sent\n", if fork_call { "refused\nrefused\n" } else { "" })
    };
    for launch in LAUNCHES {
        let mut command = Command::new(dir.join("signaller"));
        command.arg(&me).current_dir(&dir);
        let out = confined(launch, command, &["log"], None);
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            format!(
                "{zero}\nrefused\n{group}\nrefused\nrefused\nsent\nsent\nsent\n3\n{owner}\nsent\n{owner}\n{ioctl_owner}\nrefused\nsent\nrefused\nsent\nnosys\nrefused\nrefused\nrefused\n{ioctl_owner}\nrefused\nrefused\nrefused\nrefused\nrefused\nrefused\nrefused\nnosys\nnosys\n{forks}{ipc}"
            ),
            "{launch:?}: {}",
            text(&out.stderr)
        );
    }
    // Unconfined, the same program reaches the test.
    let free = Command::new(dir.join("signaller")).arg(&me).current_dir(&dir).output().unwrap();
    assert_eq!(
        text(&free.stdout),
        "sent\nsent\nsent\nsent\nsent\nsent\nsent\nsent\n3\nsent\nsent\nsent\nother\nsent\nsent\nsent\nsent\nother\nsent\nsent\nsent\nother\nother\nother\nother\nother\nother\nother\nother\nother\nother\n".to_string()
            + &"sent\n".repeat(if cfg!(target_arch = "x86_64") { 5 } else { 3 })
            + &"other\n".repeat(18),
        "{}",
        text(&free.stderr)
    );
    // With `proc`, the IPC calls reach the kernel as they do unconfined.
    for launch in LAUNCHES {
        let mut command = Command::new(dir.join("signaller"));
        command.arg(&me).current_dir(&dir);
        let out = confined(launch, command, &["log", "proc"], None);
        assert!(out.status.success(), "{launch:?}: {}", text(&out.stderr));
        let said = text(&out.stdout);
        let last: Vec<&str> = said.lines().rev().take(18).collect();
        assert_eq!(last, vec!["other"; 18], "{launch:?}: with proc, IPC as unconfined: {said}");
    }
}

/// `lsc run --os-sandbox` refuses on a kernel without Landlock (here, one whose
/// landlock_create_ruleset gives ENOSYS), before the program starts: status 1, the reason and the
/// way back on stderr, and nothing written. Without the flag the program runs.
#[test]
fn lsc_run_with_the_flag_refuses_without_landlock() {
    if !sandbox_here("lsc_run_with_the_flag_refuses_without_landlock") {
        return;
    }
    let dir = workspace("lsc-run-no-landlock");
    std::fs::write(dir.join("write.lsc"), WRITE).unwrap();
    let mut confined_run = Command::new(lsc_test_compiler::path());
    confined_run
        .args(["run", "--os-sandbox", "write.lsc"])
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", cache_of(&dir))
        .env("LSC_DIAGNOSTICS_LOG", "off");
    let refused = refusing(confined_run, 444, 38).output().unwrap();
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused.stderr));
    let said = text(&refused.stderr);
    assert!(said.contains("error: `--os-sandbox`: this kernel has no Landlock"), "{said}");
    assert!(said.contains("run without `--os-sandbox` to rely on the language's checks alone"), "{said}");
    assert!(!said.contains("warning: "), "{said}");
    assert_eq!(text(&refused.stdout), "");
    assert!(!dir.join("out.txt").exists(), "the program ran");

    let mut plain_run = Command::new(lsc_test_compiler::path());
    plain_run
        .args(["run", "write.lsc"])
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", cache_of(&dir))
        .env("LSC_DIAGNOSTICS_LOG", "off");
    let plain = refusing(plain_run, 444, 38).output().unwrap();
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    assert_eq!(text(&plain.stdout), "wrote\n");
}

/// The rules let the program open again the file behind its stdin as that
/// descriptor allows (the runtime opens stderr again for an abort's line),
/// and no more: a file given read-only reads, and one given as an O_PATH
/// handle, which reads nothing, stays out of reach without `fs.read`; a
/// folder given as stdin opens nothing in it; and a stdout file given
/// write-only does not read.
#[test]
fn the_file_behind_stdin_opens_again_only_as_the_descriptor_allows() {
    if !sandbox_here("the_file_behind_stdin_opens_again_only_as_the_descriptor_allows") {
        return;
    }
    use std::os::unix::fs::OpenOptionsExt;
    const O_PATH: i32 = 0o10_000_000;
    for launch in LAUNCHES {
        let dir = workspace_for("stdin", launch);
        let secret = dir.join("secret.txt");
        std::fs::write(&secret, "secret\n").unwrap();
        let reader = build(&dir, "reader", READ_STDIN);
        let run_with = |stdin: std::fs::File, capabilities: &[&str]| {
            let mut command = Command::new(&reader);
            command.current_dir(&dir);
            confined(launch, command, capabilities, Some(stdin))
        };
        let read_only = run_with(std::fs::File::open(&secret).unwrap(), &["log"]);
        assert!(read_only.status.success(), "{launch:?}: {}", text(&read_only.stderr));
        assert_eq!(text(&read_only.stdout), "secret\n", "{launch:?}");

        let path_only = || std::fs::OpenOptions::new().read(true).custom_flags(O_PATH).open(&secret).unwrap();
        let denied = run_with(path_only(), &["log"]);
        assert!(!denied.status.success(), "{launch:?}");
        assert!(
            text(&denied.stderr).starts_with("PermissionError: "),
            "{launch:?}: {}",
            text(&denied.stderr)
        );
        assert!(!text(&denied.stdout).contains("secret"), "{launch:?}");

        let granted = run_with(path_only(), &["fs.read", "log"]);
        assert_eq!(text(&granted.stdout), "secret\n", "{launch:?}: {}", text(&granted.stderr));

        // A folder given as stdin gets no rule (`stdioRule` takes only a
        // regular file, a character device or a named pipe), so a file in
        // it stays out of reach without `fs.read`.
        let folder = dir.join("folder");
        std::fs::create_dir_all(&folder).unwrap();
        let inside = folder.join("secret.txt");
        std::fs::write(&inside, "secret\n").unwrap();
        let arg_reader = build(&dir, "arg-reader", READ_ARG);
        let mut command = Command::new(&arg_reader);
        command.arg(&inside).current_dir(&dir);
        let folder_in = confined(launch, command, &["log"], Some(std::fs::File::open(&folder).unwrap()));
        assert!(!folder_in.status.success(), "{launch:?}: {}", text(&folder_in.stdout));
        assert!(
            text(&folder_in.stderr).starts_with("PermissionError: "),
            "{launch:?}: {}",
            text(&folder_in.stderr)
        );
        assert!(!text(&folder_in.stdout).contains("secret"), "{launch:?}");

        // A stdout file opened only to write gets a write rule, not a
        // read one: reading it again by its path is refused.
        let out_file = dir.join("out.txt");
        std::fs::write(&out_file, "secret\n").unwrap();
        let mut command = Command::new(&arg_reader);
        command.arg("/proc/self/fd/1").current_dir(&dir);
        let mut through = launched(&dir, &command, "log");
        through.stdout(std::fs::OpenOptions::new().write(true).open(&out_file).unwrap());
        let write_only = through.output().unwrap();
        assert!(!write_only.status.success(), "{launch:?}: {}", text(&write_only.stderr));
        assert!(
            text(&write_only.stderr).starts_with("PermissionError: "),
            "{launch:?}: {}",
            text(&write_only.stderr)
        );
        assert_eq!(std::fs::read_to_string(&out_file).unwrap(), "secret\n", "{launch:?}");
    }
}

/// The rest of `stdioRule`'s kinds and modes (runtime/sandbox.lsc): a
/// character device and a named pipe behind stdout get a write rule, as a
/// regular file does, and a file opened to read and write gets both
/// rights. Under grants without `fs.write`, bash opens /proc/self/fd/1
/// again for writing only through such a rule; a program under `log` alone
/// reads its read-write stdout file again, then appends to it by its path.
/// No stdio rule grants TRUNCATE: from Landlock ABI 3 a write-only stdout
/// file opens again to append, never to truncate.
#[test]
fn the_stdio_rules_hold_a_character_device_a_named_pipe_and_a_read_write_file() {
    if !sandbox_here("the_stdio_rules_hold_a_character_device_a_named_pipe_and_a_read_write_file") {
        return;
    }
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000;
    unsafe extern "C" {
        fn mkfifo(path: *const std::ffi::c_char, mode: u32) -> i32;
    }
    for launch in LAUNCHES {
        let dir = workspace_for("stdio-kinds", launch);
        let reopen = "if true >> /proc/self/fd/1; then echo reopened >&2; else echo refused >&2; fi";
        let Some(command) = bash_command(reopen, &dir, &[]) else {
            return;
        };

        // A character device that no other rule reaches: /dev/zero.
        let mut through = launched(&dir, &command, "fs.read,proc");
        through.stdout(std::fs::OpenOptions::new().write(true).open("/dev/zero").unwrap());
        let device = through.output().unwrap();
        assert!(text(&device.stderr).ends_with("reopened\n"), "{launch:?}: {}", text(&device.stderr));

        // A named pipe in the workspace, its reader held here so that the
        // writer's open does not wait.
        let fifo = dir.join("fifo");
        let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { mkfifo(name.as_ptr(), 0o600) }, 0, "{launch:?}");
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&fifo).unwrap();
        let mut through = launched(&dir, &command, "fs.read,proc");
        through.stdout(std::fs::OpenOptions::new().write(true).open(&fifo).unwrap());
        let piped = through.output().unwrap();
        drop(reader);
        assert!(text(&piped.stderr).ends_with("reopened\n"), "{launch:?}: {}", text(&piped.stderr));

        // A file opened to read and write: read again through
        // /proc/self/fd/1, then appended to by its own path (`fs.appendText`
        // follows no symlink, which /proc/self/fd/1 is).
        let both = dir.join("both.txt");
        std::fs::write(&both, "secret\n").unwrap();
        let arg_reader = build(&dir, "arg-reader", READ_ARG);
        let appender = build(&dir, "appender", APPEND_ARG);
        let by_path = both.to_str().unwrap();
        for (program, path, what) in
            [(&arg_reader, "/proc/self/fd/1", "read"), (&appender, by_path, "append")]
        {
            let mut command = Command::new(program);
            command.arg(path).current_dir(&dir);
            let mut through = launched(&dir, &command, "log");
            through.stdout(std::fs::OpenOptions::new().read(true).write(true).open(&both).unwrap());
            let out = through.output().unwrap();
            assert!(out.status.success(), "{launch:?}: {what}: {}", text(&out.stderr));
        }
        assert_eq!(std::fs::read_to_string(&both).unwrap(), "secret\nmore\n", "{launch:?}");

        // A stdio rule never grants TRUNCATE: from Landlock ABI 3 (Linux
        // 6.2), which handles truncating, a write-only stdout file opens
        // again to append but not to truncate (`: >`'s O_TRUNC).
        let abi = landlock_abi();
        if abi >= 3 {
            let kept = dir.join("kept.txt");
            for (shell, expect) in [
                (
                    "if true >> /proc/self/fd/1; then echo reopened >&2; else echo refused >&2; fi",
                    "reopened\n",
                ),
                ("if : > /proc/self/fd/1; then echo reopened >&2; else echo refused >&2; fi", "refused\n"),
            ] {
                std::fs::write(&kept, "secret\n").unwrap();
                let Some(command) = bash_command(shell, &dir, &[]) else {
                    return;
                };
                let mut through = launched(&dir, &command, "fs.read,proc");
                through.stdout(std::fs::OpenOptions::new().write(true).open(&kept).unwrap());
                let out = through.output().unwrap();
                assert!(text(&out.stderr).ends_with(expect), "{launch:?}: {shell}: {}", text(&out.stderr));
                assert_eq!(std::fs::read_to_string(&kept).unwrap(), "secret\n", "{launch:?}: {shell}");
            }
        }
    }
}

/// `command` with a seccomp filter of its own, set before it starts, that
/// fails system call `call` with `errno`, as a kernel without that call
/// (ENOSYS) or a policy that refuses it (EPERM) would. The filter stays on
/// the launcher and everything it starts. Calls 444 to 446, Landlock's,
/// have the same numbers on x86_64 and arm64.
fn refusing(mut command: Command, call: u32, errno: u32) -> Command {
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    let filter = [
        // The call's number; that call fails with `errno`, every other runs.
        SockFilter { code: 0x20, jt: 0, jf: 0, k: 0 },
        SockFilter { code: 0x15, jt: 0, jf: 1, k: call },
        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x0005_0000 | errno },
        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x7fff_0000 },
    ];
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // two prctl calls on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            // PR_SET_NO_NEW_PRIVS, then PR_SET_SECCOMP with a filter.
            if prctl(38, 1u64, 0u64, 0u64, 0u64) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let program = SockFprog { len: filter.len() as u16, filter: filter.as_ptr() };
            if prctl(22, 2u64, &program as *const SockFprog) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// `confine:` fails closed: where the kernel has no Landlock (here, one
/// whose landlock_create_ruleset gives ENOSYS), the start fails with what
/// this system lacks and starts nothing, unless the grants say
/// `best_effort`: then the child runs with the layers there are, and
/// `proc.sandboxWarnings` says what is missing, in lsc's words.
#[test]
fn confine_without_best_effort_fails_where_a_layer_is_missing() {
    if !sandbox_here("confine_without_best_effort_fails_where_a_layer_is_missing") {
        return;
    }
    let dir = workspace("missing-layer");
    let write = build(&dir, "write", WRITE);
    let mut plain = Command::new(&write);
    plain.current_dir(&dir);
    let strict = refusing(launched(&dir, &plain, "fs,log"), 444, 38).output().unwrap();
    assert!(!strict.status.success());
    let said = text(&strict.stderr);
    assert!(said.contains("confine: this kernel has no Landlock"), "{said}");
    assert!(!said.contains("warning: ") || said.contains("warning: this kernel has no Landlock"), "{said}");
    assert!(!dir.join("out.txt").exists(), "the child ran");

    let best = refusing(launched(&dir, &plain, "+fs,log"), 444, 38).output().unwrap();
    assert!(best.status.success(), "{}", text(&best.stderr));
    assert_eq!(text(&best.stdout), "wrote\n");
    assert!(text(&best.stderr).contains("warning: this kernel has no Landlock"), "{}", text(&best.stderr));
    assert!(dir.join("out.txt").exists());
}

/// A child step that fails fails the start, and no program runs: here the
/// child's landlock_restrict_self is refused (EPERM), after the parent's
/// trial ruleset was made.
#[test]
fn a_failed_child_step_fails_the_start_and_runs_nothing() {
    if !sandbox_here("a_failed_child_step_fails_the_start_and_runs_nothing") {
        return;
    }
    let dir = workspace("child-step");
    let write = build(&dir, "write", WRITE);
    let mut plain = Command::new(&write);
    plain.current_dir(&dir);
    let out = refusing(launched(&dir, &plain, "fs,log"), 446, 1).output().unwrap();
    assert!(!out.status.success());
    let said = text(&out.stderr);
    assert!(said.contains("PermissionError"), "{said}");
    assert!(
        said.contains("confine: the child could not apply its Landlock or seccomp rules, so it ran nothing"),
        "{said}"
    );
    assert_eq!(text(&out.stdout), "");
    assert!(!dir.join("out.txt").exists(), "the child ran");
}

/// Without `env`, an `env:` entry the cut would drop fails the start,
/// never dropped silently; a kept variable passes.
#[test]
fn an_env_entry_the_cut_would_drop_fails_the_start() {
    if !sandbox_here("an_env_entry_the_cut_would_drop_fails_the_start") {
        return;
    }
    let dir = workspace("env-entry");
    let source = "fn main[proc, log, args, stdio]() -> null | IoError:
  grants = proc.grantsOf([\"fs.read\", \"proc\"], best_effort: false)!
  entry = args.list().get(0) ?: \"\"
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"echo $LSC_CPU_WORKERS\"], env: [entry], terminal: true, confine: grants)
  if p is IoError:
    log(p.message)
    return null
  code <= p.wait()
  log(code!)
  null
";
    let starter = build(&dir, "starter", source);
    let kept = Command::new(&starter).arg("LSC_CPU_WORKERS=2").current_dir(&dir).output().unwrap();
    assert_eq!(text(&kept.stdout), "2\n0\n", "{}", text(&kept.stderr));
    let dropped = Command::new(&starter).arg("TOKEN=x").current_dir(&dir).output().unwrap();
    assert!(
        text(&dropped.stdout)
            .contains("confine: `env:` sets a variable that a child without the `env` grant does not keep"),
        "{}{}",
        text(&dropped.stdout),
        text(&dropped.stderr)
    );
}

unsafe extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
    fn syscall(number: i64, ...) -> i64;
}

/// The running kernel's Landlock ABI: landlock_create_ruleset (444 on
/// x86_64 and arm64) with LANDLOCK_CREATE_RULESET_VERSION, or 0 where the
/// kernel has none.
fn landlock_abi() -> i64 {
    // SAFETY: the version query reads no memory (a null attribute of size
    // 0) and creates nothing; call 444 on x86_64 and arm64.
    let version = unsafe { syscall(444, std::ptr::null::<u8>(), 0usize, 1u32) };
    version.max(0)
}

/// A new pty from /dev/ptmx: its master, and its slave opened read-write,
/// both O_NOCTTY. TIOCSPTLCK unlocks the slave and TIOCGPTN names it; both
/// numbers are the same on x86_64 and arm64.
fn pty_pair() -> (std::fs::File, std::fs::File) {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    const O_NOCTTY: i32 = 0o400;
    let open = |path: &str| {
        std::fs::OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(path).unwrap()
    };
    let master = open("/dev/ptmx");
    let mut unlock: i32 = 0;
    let mut number: u32 = 0;
    // SAFETY (both calls): TIOCSPTLCK reads an int and TIOCGPTN writes a
    // u32, each a local this call owns, on a ptmx descriptor this test holds.
    assert_eq!(unsafe { ioctl(master.as_raw_fd(), 0x4004_5431, &mut unlock as *mut i32) }, 0, "TIOCSPTLCK");
    assert_eq!(unsafe { ioctl(master.as_raw_fd(), 0x8004_5430, &mut number as *mut u32) }, 0, "TIOCGPTN");
    let slave = open(&format!("/dev/pts/{number}"));
    (master, slave)
}

/// Runs `command` with a new pty's slave for stdout and /dev/null for
/// stdin, and gives its output and everything the pty's master read. The
/// slave is closed here before the read ends, so the master sees EIO once
/// the child and its children have closed theirs.
fn on_a_terminal(mut command: Command) -> (Output, String) {
    let (mut master, slave) = pty_pair();
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut seen = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = master.read(&mut buf) {
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
        }
        seen
    });
    command.stdout(slave.try_clone().unwrap()).stdin(std::process::Stdio::null());
    let out = command.output().unwrap();
    drop(command);
    drop(slave);
    let seen = text(&reader.join().unwrap());
    (out, seen)
}

/// The stdio rules with a terminal behind stdout (runtime/sandbox.lsc, `stdioRule`: a terminal gets the
/// access its descriptor was opened for, never IOCTL_DEV), in a child whose `LSC_CONFINE_KEEP_OUT` is
/// /dev/pts, so the stdio rule is the only one that grants writes or ioctls on the terminal. Without that,
/// `fs.write`'s own rule covers /dev/pts, IOCTL_DEV included, and a reopen keeps its ioctls at every ABI
/// ("where the grants give no other access to the file").
/// 1. `> /dev/stdout` and `>> /dev/stdout` both reach the terminal: the
///    kernel truncates no terminal, so the missing TRUNCATE right refuses
///    nothing.
/// 2. An ioctl through the inherited descriptor works (Landlock checks a
///    file's rights at its open, and the test opened this one, outside any
///    domain, before the launcher inherited it).
/// 3. An ioctl through a reopen (`stty -F /dev/stdout`, and by
///    /proc/self/fd/1) is refused from Landlock ABI 5 (Linux 6.10), which
///    handles IOCTL_DEV, and works below it.
/// 4. A read-only reopen with no ioctl (`: < /dev/stdout`, and by
///    /proc/self/fd/1), as `stty -F` opens, works at every ABI, so a
///    refused `stty -F` is its ioctl's refusal, not its open's.
///
/// The same script unconfined shows each reopen's ioctl works on this
/// terminal, so a refusal confined is the rule's. `stty -F` writes the
/// settings to stdout, the terminal itself: a `>` on it would make
/// /dev/stdout another file.
#[test]
fn a_kept_out_child_on_a_terminal_writes_to_it_but_reopens_it_without_ioctls() {
    if !sandbox_here("a_kept_out_child_on_a_terminal_writes_to_it_but_reopens_it_without_ioctls") {
        return;
    }
    let abi = landlock_abi();
    let script = "if : < /dev/stdout; then echo reopen-read-ok >&2; else echo reopen-read-refused >&2; fi; \
         if : < /proc/self/fd/1; then echo procfd-read-ok >&2; else echo procfd-read-refused >&2; fi; \
         if stty -F /dev/stdout 2>/dev/null; then echo reopen-ioctl-ok >&2; else echo reopen-ioctl-refused >&2; fi; \
         if stty -F /proc/self/fd/1 2>/dev/null; then echo procfd-ioctl-ok >&2; else echo procfd-ioctl-refused >&2; fi; \
         if stty <&1 >/dev/null 2>&1; then echo inherited-ioctl-ok >&2; else echo inherited-ioctl-refused >&2; fi; \
         if echo viatrunc > /dev/stdout; then echo trunc-ok >&2; else echo trunc-refused >&2; fi; \
         if echo viaappend >> /dev/stdout; then echo append-ok >&2; else echo append-refused >&2; fi";
    for launch in LAUNCHES {
        let dir = workspace_for("terminal-stdio", launch);
        // /dev/pts kept out: only the stdio rule grants writes or ioctls on
        // the terminal.
        let k = "/dev/pts";
        let Some(plain) = bash_command(script, &dir, &[]) else {
            return;
        };
        let (out, _) = on_a_terminal(plain);
        let said = text(&out.stderr);
        assert!(
            said.contains("reopen-ioctl-ok\n") && said.contains("procfd-ioctl-ok\n"),
            "unconfined: {said}"
        );
        assert!(said.contains("reopen-read-ok\n") && said.contains("procfd-read-ok\n"), "unconfined: {said}");

        let Some(command) = bash_command(script, &dir, &[("LSC_CONFINE_KEEP_OUT", k)]) else {
            return;
        };
        let (out, seen) = on_a_terminal(launched(&dir, &command, "fs,proc"));
        let said = text(&out.stderr);
        let what = format!("{launch:?}, Landlock ABI {abi}: {said}");
        assert!(out.status.success(), "{what}");
        assert!(said.contains("inherited-ioctl-ok\n"), "{what}");
        assert!(said.contains("reopen-read-ok\n") && said.contains("procfd-read-ok\n"), "{what}");
        assert!(said.contains("trunc-ok\n") && said.contains("append-ok\n"), "{what}");
        assert!(seen.contains("viatrunc\r\nviaappend\r\n"), "{what}; the terminal saw {seen:?}");
        if abi >= 5 {
            eprintln!("Landlock ABI {abi}, 5 or later: IOCTL_DEV handled, so a reopen's ioctl is refused");
            assert!(
                said.contains("reopen-ioctl-refused\n") && said.contains("procfd-ioctl-refused\n"),
                "{what}"
            );
        } else {
            eprintln!("Landlock ABI {abi}, below 5: no IOCTL_DEV, so a reopen's ioctl works");
            assert!(said.contains("reopen-ioctl-ok\n") && said.contains("procfd-ioctl-ok\n"), "{what}");
        }
    }
}

/// The confine block's size is written twice: runtime/sandbox.lsc's
/// `sandboxBlockWords`, from which every offset in it is laid out, and the
/// literal runtime/processes.lsc gives `rt.scratch` (which takes no call).
/// A block that grew in one place and not the other wrote past its buffer
/// (the System V IPC change's first run, Nov 24 2026: the records at 1440
/// past a 163-word scratch). They must agree.
#[test]
fn the_confine_block_is_one_size_in_both_places() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let sandbox = std::fs::read_to_string(root.join("runtime/sandbox.lsc")).unwrap();
    let processes = std::fs::read_to_string(root.join("runtime/processes.lsc")).unwrap();
    let words = sandbox
        .split("fn sandboxBlockWords() -> int:\n  ")
        .nth(1)
        .and_then(|rest| rest.lines().next())
        .and_then(|n| n.trim().parse::<u32>().ok())
        .expect("runtime/sandbox.lsc names sandboxBlockWords");
    let scratch = processes
        .split("block = rt.scratch(uint64, ")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .and_then(|n| n.trim().parse::<u32>().ok())
        .expect("runtime/processes.lsc makes the confine block with rt.scratch");
    assert_eq!(scratch, words, "runtime/processes.lsc's block is {scratch} words, sandboxBlockWords {words}");
}

/// An `lsc run --os-sandbox` whose own process already has no-new-privileges
/// and a seccomp filter (as under a systemd unit with `NoNewPrivileges=yes`
/// and a filter option) is refused the start from its checked bytes by the
/// runtime (`proc_image_confined`), and starts by path instead, saying so
/// once (the design's one case). The filter here
/// refuses only a call number no kernel has, so nothing lsc needs fails.
#[test]
fn lsc_run_under_a_confined_parent_starts_by_path_and_says_so() {
    if !sandbox_here("lsc_run_under_a_confined_parent_starts_by_path_and_says_so") {
        return;
    }
    let dir = workspace("lsc-run-confined-parent");
    std::fs::write(dir.join("write.lsc"), WRITE).unwrap();
    let mut confined_run = Command::new(lsc_test_compiler::path());
    confined_run
        .args(["run", "--os-sandbox", "write.lsc"])
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", cache_of(&dir))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_RUN_CACHE", "off")
        .env_remove("LSC_RUN_START_IMAGE");
    let ran = refusing(confined_run, 0xffff, 38).output().unwrap();
    let said = text(&ran.stderr);
    assert!(ran.status.success(), "{said}");
    assert_eq!(text(&ran.stdout), "wrote\n", "{said}");
    assert_eq!(
        said.matches("lsc run: starting the program by path, not from its checked bytes").count(),
        1,
        "{said}"
    );
    assert!(said.contains("a start from bytes is refused in a process that is already confined"), "{said}");
}

/// A `confine:` failure in the start from the checked bytes, here a part of
/// `LSC_CONFINE_KEEP_OUT` that is not absolute, is worded as a start by
/// path's would be (`startChosen` hands it back): it names the variable, and
/// neither names the kill switch nor starts by path (only the runtime's `image:` refusals do either).
#[test]
fn a_confine_failure_in_the_image_start_is_worded_as_a_path_starts() {
    if !sandbox_here("a_confine_failure_in_the_image_start_is_worded_as_a_path_starts") {
        return;
    }
    let dir = workspace("lsc-run-image-confine-failure");
    std::fs::write(dir.join("write.lsc"), WRITE).unwrap();
    let ran = Command::new(lsc_test_compiler::path())
        .args(["run", "--os-sandbox", "write.lsc"])
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", cache_of(&dir))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_RUN_CACHE", "off")
        .env("LSC_CONFINE_KEEP_OUT", "relative/part")
        .env_remove("LSC_RUN_START_IMAGE")
        .output()
        .unwrap();
    let said = text(&ran.stderr);
    assert_eq!(ran.status.code(), Some(1), "{said}");
    assert_eq!(text(&ran.stdout), "", "{said}");
    assert!(said.contains("LSC_CONFINE_KEEP_OUT"), "{said}");
    assert!(!said.contains("LSC_RUN_START_IMAGE"), "{said}");
    assert!(!said.contains("starting the program by path"), "{said}");
    assert!(!dir.join("out.txt").exists(), "the program ran");
}

/// run.lsc's `imageRefusalMark`, `imageConfinedWords` and `imageNoExecWords`
/// match the runtime's refusal text (compiler/lsc/lower_io.lsc,
/// `proc_image_confined` and `proc_image_noexec`), so a rewording there
/// can't leave `startChosen` without one of its two cases that start by path.
#[test]
fn run_lsc_holds_the_runtimes_image_refusal_words() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let lower = std::fs::read_to_string(root.join("compiler/lsc/lower_io.lsc")).unwrap();
    let run = std::fs::read_to_string(root.join("compiler/lsc/run.lsc")).unwrap();
    let words = "a start from bytes is refused in a process that is already confined";
    assert!(lower.contains(&format!("\"\\\": image: {words}")), "lower_io.lsc's proc_image_confined changed");
    assert!(run.contains(&format!("\"{words}\"")), "run.lsc's imageConfinedWords changed");
    let noexec = "this system refuses to execute a memory file";
    assert!(
        lower.contains(&format!("\"\\\": image: {noexec} (")),
        "lower_io.lsc's proc_image_noexec changed"
    );
    assert!(run.contains(&format!("\"{noexec}\"")), "run.lsc's imageNoExecWords changed");
    assert!(run.contains("\"\\\": image: \""), "run.lsc's imageRefusalMark changed");
}
