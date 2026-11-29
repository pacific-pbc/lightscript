//! Signal stacks: a signal's handler runs on its thread's signal
//! stack, never on the stack segment of the task that the signal
//! interrupts. A segment is a heap block with no guard page whose checked
//! entries keep only 1 KiB below the limit (runtime/tasks.lsc,
//! `setStackLimit`), and the kernel's frame for a handler takes 1.8 to
//! 12 KB on x86_64, so on a segment it ran past the segment into the heap.
//! runtime/linux.lsc gives each thread a signal stack and adds SA_ONSTACK
//! to each handler's action.
//!
//! The program's `mem.stackBudget()` runs a probe in its place (`PROBE`),
//! added to a copy of runtime/tasks.lsc in an lsc2 home of this test's
//! own, from which lsc2 reads the runtime's units (compiler/lsc2/home.lsc).
//! On the running task's segment the probe sets a handler for SIGUSR1
//! through the system unit's rt_sigaction, fills the segment's free bytes
//! with a pattern, and sends the signal to its own thread with the stack
//! pointer 512 bytes above the segment's base: where a runtime helper's
//! frame sits in the 1 KiB a checked entry keeps. The program calls it on
//! the root task's first segment, and at the bottom of a recursion 400
//! calls deep in a task that starts on a 4 KiB segment, so on one of the
//! segments its calls grew.
//!
//! 1. On x86_64 Linux, with the stacks on their own mappings and in a
//!    1 MiB stack arena (`--stack`), and on arm64 Linux where its code
//!    runs (QEMU, through binfmt_misc), the handler runs within this
//!    thread's signal stack, and the segment's free bytes and its block's
//!    header are as they were: the program prints `root 0` and `deep 0`.
//! 2. The control: with SA_ONSTACK taken out of the copy of
//!    runtime/linux.lsc, as before signal stacks were added, the same probe finds the
//!    handler off the signal stack and the segment written, or the
//!    program dies of the kernel's fault where the frame ran off the
//!    segment's mapping. So the probe sees the frame where it lands.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc2::cpu_limit;

/// The program: each `mem.stackBudget()` is the probe's result.
const PROGRAM: &str = "\
fn deep[mem](n: int in 0..400) -> int:
  if n == 0: mem.stackBudget() else: deep(n - 1).add(0, saturate)

fn main[log, mem, task]():
  _ <= log.out(f'root ${mem.stackBudget()}')
  grown = task(stack: 4096) deep(400)
  found <= grown
  _ <= log.out(f'deep ${found}')
";

/// The probe, added to the copy of runtime/tasks.lsc, which exports it as
/// `lsc.mem_stack_budget` once the unit's own export of that name is
/// renamed. 0 when the handler ran on this thread's signal stack and left
/// the segment's free bytes and its block's 40-byte header as they were;
/// else the sum of 1 (no handler ran), 2 (it ran off the signal stack), 4
/// (the free bytes changed) and 8 (the header changed); 16 where no task
/// runs, and 32 where the action could not be set. The fill and the check
/// make no call, and the calls between them take less than the 256 bytes
/// left above the fill.
const PROBE: &str = r#"
// tests/compiler_lsc2_signal_stacks.rs's probe.
@extern("lsc_signal_return")
@target("linux-x86_64", "linux-arm64")
fn probeReturn()

fn probeSeen() -> Addr:
  rt.global(uint64, 1, "lsc.test.probe_seen")

@target("linux-x86_64", "linux-arm64")
fn probeHandler(number: int32):
  probeSeen().store(uint64, stackPointer())

@target("linux-x86_64")
fn probeCall(number: int, a: int, b: int) -> int:
  asm x86_64 -> int in rax:
    "syscall"
    use rax = number
    use rdi = a
    use rsi = b
    clobber rcx, r11, memory

@target("linux-arm64")
fn probeCall(number: int, a: int, b: int) -> int:
  asm arm64 -> int in x0:
    "svc #0"
    use x8 = number
    use x0 = a
    use x1 = b
    clobber memory

// tgkill(process, thread, SIGUSR1) with the stack pointer at `at`, then
// the stack pointer back. The kernel keeps r9 and x9 across the call, and
// the handler's return restores them.
@target("linux-x86_64")
fn probeRaise(at: uint64, process: int, thread: int) -> int:
  asm x86_64 -> int in rax:
    "movq %rsp, %r9"
    "movq %r8, %rsp"
    "syscall"
    "movq %r9, %rsp"
    use rax = 234
    use rdi = process
    use rsi = thread
    use rdx = 10
    use r8 = at
    clobber rcx, r9, r11, memory

@target("linux-arm64")
fn probeRaise(at: uint64, process: int, thread: int) -> int:
  asm arm64 -> int in x0:
    "mov x9, sp"
    "mov sp, x4"
    "svc #0"
    "mov sp, x9"
    use x8 = 131
    use x0 = process
    use x1 = thread
    use x2 = 10
    use x4 = at
    clobber x9, memory

// getpid, gettid and sigaltstack.
@target("linux-x86_64")
fn probeNumbers() -> (int, int, int):
  (39, 186, 131)

@target("linux-arm64")
fn probeNumbers() -> (int, int, int):
  (172, 178, 132)

@export("lsc.mem_stack_budget")
@target("linux-x86_64", "linux-arm64")
fn probe() -> int:
  worker = currentWorker()
  if worker.isNull(): return 16
  limit = worker.offset(104).loadAligned(uint64)
  if limit == 0: return 16
  base = limit.sub(1024, wrap)
  action = rt.frame(uint64, 4)
  action.store(Addr, rt.function(probeHandler))
  action.offset(8).store(uint64, 67108864)
  action.offset(16).store(Addr, rt.function(probeReturn))
  action.offset(24).store(uint64, 0)
  if systemSignalAction(10, action, rt.null()) != 0: return 32
  (getpid, gettid, altstack) = probeNumbers()
  process = probeCall(getpid, 0, 0)
  thread = probeCall(gettid, 0, 0)
  block = rt.address(base.sub(40, wrap))
  header = rt.frame(uint64, 5)
  rt.copy(header, block, 40)
  at = base.add(512, wrap).bitAnd(18446744073709551600)
  end = stackPointer().sub(256, wrap)
  probeSeen().store(uint64, 0)
  let word = base
  while word < end:
    rt.address(word).store(uint64, word.bitXor(6148914691236517205))
    now word = word.add(8, wrap)
  probeRaise(at, process, thread)
  let changed = false
  now word = base
  while word < end:
    if rt.address(word).load(uint64) != word.bitXor(6148914691236517205): now changed = true
    now word = word.add(8, wrap)
  let result = 0
  seen = probeSeen().load(uint64)
  if seen == 0: now result = result.add(1, wrap)
  stack = rt.frame(uint64, 3)
  probeCall(altstack, 0, stack.word().to(int, wrap))
  low = stack.load(uint64)
  high = low.add(stack.offset(16).load(uint64), wrap)
  if stack.offset(8).load(int32).bitAnd(2) != 0 or seen < low or seen >= high:
    now result = result.add(2, wrap)
  if changed: now result = result.add(4, wrap)
  let index = 0
  while index < 40:
    if header.offset(index).load(uint64) != block.offset(index).load(uint64):
      now result = result.add(8, wrap)
      break
    now index = index.add(8, wrap)
  result
"#;

/// The CPU time a run may take: natively a few milliseconds, and under
/// QEMU a second or two.
const RUN_LIMIT: Duration = Duration::from_secs(30);

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-signal-stacks")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// `text` with its one `from` made `to`.
fn replaced_once(name: &str, text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{name} has no single `{from}`");
    text.replacen(from, to, 1)
}

/// lsc2 at `bin/lsc2` in a home under `directory` (`runtime_home`,
/// tests/support/patched_runtime.rs) whose runtime/ is a copy of this
/// checkout's, with the probe in tasks.lsc and, where `on_stack` is false,
/// no SA_ONSTACK in linux.lsc's rt_sigaction.
fn compiler(directory: &Path, on_stack: bool) -> PathBuf {
    patched_runtime::runtime_home(&directory.join("home"), |runtime| {
        let tasks = runtime.join("tasks.lsc");
        let mut text = std::fs::read_to_string(&tasks).unwrap();
        text = replaced_once(
            "tasks.lsc",
            &text,
            "@export(\"lsc.mem_stack_budget\")",
            "@export(\"lsc.test.mem_stack_budget\")",
        );
        text.push_str(PROBE);
        std::fs::write(&tasks, text).unwrap();
        if !on_stack {
            let linux = runtime.join("linux.lsc");
            let text = std::fs::read_to_string(&linux).unwrap();
            std::fs::write(&linux, replaced_once("linux.lsc", &text, "bitOr(134217728)", "bitOr(0)"))
                .unwrap();
        }
    })
}

/// The program built by `compiler` for `target` with `flags`, in
/// `directory`.
fn build(compiler: &Path, directory: &Path, target: &str, flags: &[&str], name: &str) -> PathBuf {
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let out = directory.join(name);
    let mut command = Command::new(compiler);
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .args(["build", "--target", target])
        .args(flags)
        .arg(&source)
        .arg("-o")
        .arg(&out);
    let output = cpu_limit::run(&mut command, Duration::from_secs(600)).unwrap();
    assert!(
        output.status.success(),
        "lsc2 build --target {target} {flags:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

fn run(program: &Path) -> Result<Output, String> {
    cpu_limit::run(Command::new(program).stdin(Stdio::null()), RUN_LIMIT)
}

/// Whether the probe found every handler on its signal stack, the segment
/// untouched: the program printed `root 0` and `deep 0` and exited 0.
fn all_on_the_signal_stack(output: &Output) -> bool {
    output.status.success() && output.stdout == b"root 0\ndeep 0\n"
}

fn said(output: &Result<Output, String>) -> String {
    match output {
        Ok(output) => format!(
            "{:?}, stdout {:?}, stderr {:?}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
        Err(error) => error.clone(),
    }
}

/// The kernel's refusal of `program`'s code (ENOEXEC), if it refuses: a
/// spawn through `posix_spawnp` reports it, where `cpu_limit::run`'s goes
/// through `execvp`, which hands the file to /bin/sh. A program that starts
/// runs to its end, or past `cpu_limit::wall_limit(RUN_LIMIT)` by
/// `cpu_limit::Backstop`'s clock, when it is killed and the test fails: a
/// regression can hang there, as forge/main's runtime did on arm64 before signal stacks.
fn refused_by_the_kernel(program: &Path) -> Option<std::io::Error> {
    match Command::new(program).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Err(error) if error.raw_os_error() == Some(8) => Some(error),
        Err(error) => panic!("{}: {error}", program.display()),
        Ok(mut child) => {
            let mut backstop = cpu_limit::Backstop::new(cpu_limit::wall_limit(RUN_LIMIT));
            while child.try_wait().unwrap().is_none() {
                if backstop.passed() {
                    child.kill().ok();
                    child.wait().ok();
                    panic!("{}: {}", program.display(), backstop.report());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        }
    }
}

#[test]
fn each_handler_runs_on_the_signal_stack_on_x86_64() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let directory = scratch("x86_64");
    let compiler = compiler(&directory, true);
    for (flags, name) in [(&[][..], "mapped"), (&["--stack", "1_mib"][..], "arena")] {
        let program = build(&compiler, &directory, "x86_64-linux", flags, name);
        let output = run(&program);
        assert!(output.as_ref().is_ok_and(all_on_the_signal_stack), "{name}: {}", said(&output));
    }
}

#[test]
fn each_handler_runs_on_the_signal_stack_on_arm64() {
    let directory = scratch("arm64");
    let compiler = compiler(&directory, true);
    let program = build(&compiler, &directory, "arm64-linux", &[], "mapped");
    if let Some(error) = refused_by_the_kernel(&program)
        && std::env::var_os("LSC_ARM64_RUNS").is_none()
    {
        eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
        return;
    }
    let output = run(&program);
    assert!(output.as_ref().is_ok_and(all_on_the_signal_stack), "{}", said(&output));
}

/// The control's run. Without SA_ONSTACK the kernel's frame lands on the
/// segment and below it, over the heap, so the program may die by SIGSEGV
/// there, or later of what the frame wrote (on our CI it printed `root 14`
/// and then died, before or after `deep 14`). That death is what the
/// control is for, not a crash of ours, so it runs with
/// `cpu_limit::run_keeping_faults`: `run` fails a test whose child dies by
/// a fault signal (tests/cpu_limit/mod.rs, `check_fault`), as it does for
/// every other program here.
fn run_control(program: &Path) -> Result<Output, String> {
    cpu_limit::run_keeping_faults(Command::new(program).stdin(Stdio::null()), RUN_LIMIT)
}

#[test]
fn without_sa_onstack_the_probe_finds_the_frame_on_the_segment() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let directory = scratch("control");
    let compiler = compiler(&directory, false);
    let program = build(&compiler, &directory, "x86_64-linux", &[], "mapped");
    let output = run_control(&program);
    assert!(
        !output.as_ref().is_ok_and(all_on_the_signal_stack),
        "the probe found no frame on the segment without SA_ONSTACK: {}",
        said(&output)
    );
}
