//! A child forked while `proc.exec` holds its steps
//! (runtime/heap.lsc, `lsc.exec_hold`) inherits that hold, which nobody in
//! the child would ever let go; on macOS the child's own dup2 is such a
//! step (runtime/darwin.lsc). The hold records its holder's pid, and a
//! step in any other process returns at once (`execStepBegin`).
//!
//! The instant is forced, on Linux, with a runtime of this checkout's
//! patched two ways: a start without `contain:` (the plain `processClone`
//! branch of `spawn`; a `contain:` start's clone3 is not patched, and
//! `PROGRAM` makes no such start) takes the hold just before it clones its
//! child and lets go after, in place of the clone's own step (which an
//! exec's hold waits for), and the child takes one step before
//! its other steps (`spawnSteps`), as macOS's child does in its dup2. The
//! clone is CLONE_VFORK, so the parent waits for the child to exec.
//!
//! 1. With this checkout's hold, a program that starts a child ends.
//! 2. With the pid check taken out (the hold as it was before the fix), the same
//!    program never ends: the child spins on the hold, the parent waits
//!    for the child. So the test reaches the deadlock it guards.

#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use patched_runtime::{Change, patched_lsc};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_exec_fork")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The two changes that force the instant (module docs).
// processes.lsc calls cleanups.lsc's `execStepBegin` and `execStepEnd`
// declarations, in the same core unit.
const FORCE: [Change; 3] = [
    Change {
        file: "processes.lsc",
        old: "fn spawnSteps(job: Addr) -> int:\n",
        new: "fn spawnSteps(job: Addr) -> int:\n  execStepBegin()\n  execStepEnd()\n",
    },
    // The clone's own step (`spawnStepBegin`, which an exec's hold waits
    // for) comes out, so the start can take the hold in its place.
    Change {
        file: "processes.lsc",
        old: "  spawnStepBegin()\n  if cgroup_dir >= 0:\n",
        new: "  if cgroup_dir >= 0:\n",
    },
    Change {
        file: "processes.lsc",
        old: "    now child = processClone(top, rt.function(spawnChild), job)\n  spawnStepEnd()\n",
        new: "    execHoldSteps()\n    now child = processClone(top, rt.function(spawnChild), job)\n    execLetGo()\n",
    },
];

/// The pid check taken out: the hold as it was before the fix.
const OLD_HOLD: Change = Change {
    file: "heap.lsc",
    old: "    if execHolder().load(int, acquire) != systemProcess():\n      return\n",
    new: "",
};

/// The host's target, for lsc's stage 1, whose bare form builds for
/// x86_64 Linux unless told: the tests' shared word for it
/// (tests/support/lsc_build.rs, `HOST_TARGET`).
use shared_lsc::HOST_TARGET;

/// Starts a child and waits for it.
const PROGRAM: &str = "fn main[proc, log]():
  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError:
    print(out.message)
  else:
    print(f'status ${out.status}')
";

/// `PROGRAM` built by `compiler` and run: its output, or None when it has
/// not ended within `limit` (then it is killed and reaped).
fn run_with(dir: &Path, compiler: &Path, limit: Duration) -> Option<String> {
    run_program(dir, compiler, PROGRAM, limit)
}

/// `program` built by `compiler` and run, as `run_with` runs `PROGRAM`.
/// Its stderr goes to `dir`/stderr.txt (`stderr_of`).
fn run_program(dir: &Path, compiler: &Path, program: &str, limit: Duration) -> Option<String> {
    run_program_status(dir, compiler, program, limit).map(|(out, _)| out)
}

/// `run_program`, with the program's exit status beside its stdout.
fn run_program_status(
    dir: &Path,
    compiler: &Path,
    program: &str,
    limit: Duration,
) -> Option<(String, std::process::ExitStatus)> {
    std::fs::write(dir.join("main.lsc"), program).unwrap();
    let built = Command::new(compiler)
        .args(["--dev", "--target", HOST_TARGET, "main.lsc", "-o", "main"])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", String::from_utf8_lossy(&built.stderr));
    let mut child: Child = Command::new(dir.join("main"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(dir.join("stderr.txt")).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut out = String::new();
            std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
            return Some((out, status));
        }
        if Instant::now() >= deadline {
            // The program's spinning children, each found by its pid in
            // the program's /proc (unreaped, so none is a stranger), then
            // the program.
            let pid = child.id();
            if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
                for task in tasks.flatten() {
                    let listed = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
                    for c in listed.split_whitespace() {
                        let _ = Command::new("kill").arg("-9").arg(c).status();
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the program `run_program` ran in `dir` wrote on stderr.
fn stderr_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("stderr.txt")).unwrap_or_default()
}

#[test]
fn a_child_forked_while_an_exec_holds_its_steps_never_waits_on_the_hold() {
    let dir = fresh("held");
    let compiler = patched_lsc(&dir, &[&FORCE[0], &FORCE[1], &FORCE[2]]);
    let out = run_with(&dir, &compiler, Duration::from_secs(20));
    assert_eq!(out.as_deref(), Some("status 0\n"), "the start hung on the hold its child inherited");
}

#[test]
fn without_the_holder_check_the_forced_instant_hangs() {
    let dir = fresh("old");
    let compiler = patched_lsc(&dir, &[&FORCE[0], &FORCE[1], &FORCE[2], &OLD_HOLD]);
    let out = run_with(&dir, &compiler, Duration::from_secs(5));
    assert_eq!(out, None, "the old hold did not hang, so this test does not reach the deadlock");
}

// `proc.exec` takes
// `stdio.readSecret`'s one-at-a-time slot (runtime/heap.lsc,
// `lsc.secret_busy`) and gives it back on each failure path. A patched
// runtime orders the first read and the exec by a rendezvous of two
// test-only flags, exported from runtime/heap.lsc: the exec, once it has
// passed its slot check (taking the slot, or in the control only checking
// it), sets the first and waits for the second; a read waits for the
// first, tries for the slot, then sets the second. So the first read
// attempts the slot after the exec announces that it has passed its slot
// check, and the exec cannot continue until that attempt finishes.
// Neither wait proceeds without its flag; if the rendezvous cannot
// complete, the parent's 60-second timeout (`slot_run`) kills and reaps
// the program, returns None, and fails the output assertion.

/// The two flags, in runtime/heap.lsc beside the slot.
const FLAGS: Change = Change {
    file: "heap.lsc",
    old: "@export(\"lsc.secret_busy\")\n",
    new: "@export(\"lsc.test_exec_has\")\nfn testExecHasSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_exec_has\")\n\n@export(\"lsc.test_read_tried\")\nfn testReadTriedSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_read_tried\")\n\n@export(\"lsc.secret_busy\")\n",
};

/// The flags declared where the exec runs.
const EXEC_FLAGS: Change = Change {
    file: "processes.lsc",
    old: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n",
    new: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n\n@extern(\"lsc.test_exec_has\")\nfn testExecHas() -> Addr\n\n@extern(\"lsc.test_read_tried\")\nfn testReadTried() -> Addr\n",
};

/// The exec, past its slot check, says so and waits, with no limit, for
/// the read's try.
const EXEC_WAITS: Change = Change {
    file: "processes.lsc",
    old: "    return\n  flushLibrary()\n  if not execCloseAbove():\n",
    new: "    return\n  testExecHas().storeRelease(int32, 1)\n  while testReadTried().loadAcquire(int32) == 0:\n    pass\n  flushLibrary()\n  if not execCloseAbove():\n",
};

/// The flags declared where the read runs.
const READ_FLAGS: Change = Change {
    file: "capabilities.lsc",
    old: "@extern(\"lsc.secret_busy\")\nfn secretBusy() -> Addr\n",
    new: "@extern(\"lsc.secret_busy\")\nfn secretBusy() -> Addr\n\n@extern(\"lsc.test_exec_has\")\nfn testExecHas() -> Addr\n\n@extern(\"lsc.test_read_tried\")\nfn testReadTried() -> Addr\n",
};

/// A read waits, with no limit, until the exec is past its slot check,
/// tries for the slot, then says so.
const READ_WAITS: Change = Change {
    file: "capabilities.lsc",
    old: "  kind.store(int, 0)\n  if not secretBusy().compareSwap(int32, 0, 1):\n",
    new: "  kind.store(int, 0)\n  while testExecHas().loadAcquire(int32) == 0:\n    pass\n  took = secretBusy().compareSwap(int32, 0, 1)\n  testReadTried().storeRelease(int32, 1)\n  if not took:\n",
};

/// Every change the rendezvous needs.
const RENDEZVOUS: [&Change; 5] = [&FLAGS, &EXEC_FLAGS, &EXEC_WAITS, &READ_FLAGS, &READ_WAITS];

/// The descriptor sweep fails, so the exec takes its first failure path
/// (every exec does, the last one too).
const CLOSE_FAILS: Change = Change {
    file: "processes.lsc",
    old: "  if not execCloseAbove():\n",
    new: "  if true or not execCloseAbove():\n",
};

/// The exec checks the slot without taking it: the mutant a
/// review named.
const SLOT_LOADED: Change = Change {
    file: "processes.lsc",
    old: "  if not secretBusy().compareSwap(int32, 0, 1):\n",
    new: "  if secretBusy().loadAcquire(int32) != 0:\n",
};

/// A read starts, then an exec that fails (the 200 ms sleep only lets
/// the read's task start; the rendezvous orders the two); once it has, a
/// read and an exec each try again. Standard input is not a terminal, so
/// a read that gets past the slot is `UnsupportedError` and one the slot
/// refuses is `InvalidError`.
const SLOT_PROGRAM: &str = "fn readNow[stdio]() -> str:
  got <= stdio.readSecret(\"b> \")
  if got is InvalidError: return \"invalid\"
  if got is UnsupportedError: return \"unsupported\"
  \"other\"

fn main[proc, clock, stdio, task, log]():
  r = task readNow()
  await clock.sleepMs(200)
  failed <= proc.exec(\"/no/such/program\", args: [])
  print(f'exec failed: ${failed is IoError}')
  during <= r
  print(f'during: ${during}')
  after <= readNow()
  print(f'after: ${after}')
  ran <= proc.exec(\"/bin/echo\", args: [\"ran\"])
  print(ran.message)
";

/// `SLOT_PROGRAM` built with the runtime changed by `RENDEZVOUS`, then by
/// `changes`, and run.
fn slot_run(name: &str, changes: &[&Change]) -> Option<String> {
    let dir = fresh(name);
    let mut all: Vec<&Change> = RENDEZVOUS.to_vec();
    all.extend_from_slice(changes);
    let compiler = patched_lsc(&dir, &all);
    run_program(&dir, &compiler, SLOT_PROGRAM, Duration::from_secs(60))
}

#[test]
fn a_read_during_a_failed_exec_is_refused_and_the_slot_comes_back() {
    let out = slot_run("slot-execve", &[]);
    assert_eq!(out.as_deref(), Some("exec failed: true\nduring: invalid\nafter: unsupported\nran\n"));
}

#[test]
fn a_failed_descriptor_sweep_gives_the_slot_back_too() {
    let out = slot_run("slot-close", &[&CLOSE_FAILS]);
    assert_eq!(out.as_deref(), Some("exec failed: true\nduring: invalid\nafter: unsupported\nI/O failed\n"));
}

/// The control: when the exec only checks the slot, the read, which
/// tries only once the exec is past its check and before the exec goes
/// on, gets past the slot.
#[test]
fn without_the_compare_and_swap_the_read_gets_in() {
    let out = slot_run("slot-loaded", &[&SLOT_LOADED]);
    assert_eq!(out.as_deref(), Some("exec failed: true\nduring: unsupported\nafter: unsupported\nran\n"));
}

// `secret_fd:`: a start's clone is a step that `proc.exec`'s
// hold waits for (runtime/processes.lsc, `spawn`), so no child cloned
// while the exec's secret sits, without close-on-exec, on its descriptor
// takes it with it. A patched runtime forces that instant with two
// test-only flags, exported from runtime/heap.lsc: the exec, once it has
// placed the secret, sets the first and waits for the second, at most
// two million yields; a start waits for the first, with no limit, before
// its clone's step, and sets the second right after the clone. Two
// layers keep 9 out of such a child: the clone's step, and the child's
// own close before its execve (`closeInheritedInChild`), which closes an
// inherited 9 too. In the first two tests the close fails (ENOSYS), as on a
// kernel without close_range (before 5.9) or under a seccomp policy that
// refuses it, so they test the step alone: with the step in place the
// clone waits for the exec, which runs once its wait runs out, and no
// child ever starts; with the step taken out (the control) the child is
// cloned while 9 holds the secret, and its probe finds 9. A runtime
// whose clone takes no step fails the first test as the control does.
// The third takes the step out and keeps the close: the child is cloned
// in that instant, and its close keeps 9 from its probe. A runtime whose
// child does not close fails it.

/// The two flags, in runtime/heap.lsc.
const PLACED_FLAGS: Change = Change {
    file: "heap.lsc",
    old: "@export(\"lsc.secret_busy\")\n",
    new: "@export(\"lsc.test_secret_placed\")\nfn testSecretPlacedSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_secret_placed\")\n\n@export(\"lsc.test_child_cloned\")\nfn testChildClonedSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_child_cloned\")\n\n@export(\"lsc.secret_busy\")\n",
};

/// The flags declared in runtime/processes.lsc, where both the exec and
/// the start run.
const PLACED_DECLARED: Change = Change {
    file: "processes.lsc",
    old: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n",
    new: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n\n@extern(\"lsc.test_secret_placed\")\nfn testSecretPlaced() -> Addr\n\n@extern(\"lsc.test_child_cloned\")\nfn testChildCloned() -> Addr\n",
};

/// The exec, its secret placed, says so and waits for the clone, at most
/// two million yields.
const PLACED_WAITS: Change = Change {
    file: "processes.lsc",
    old: "    if moved < 0: now secret_failed = moved else: now placed = true\n",
    new: "    if moved < 0: now secret_failed = moved else: now placed = true\n  if placed:\n    testSecretPlaced().storeRelease(int32, 1)\n    let spin = 0\n    while testChildCloned().loadAcquire(int32) == 0 and spin < 2000000:\n      systemYield()\n      now spin = spin.add(1, wrap)\n",
};

/// The start waits for the placed secret before its clone's step (the
/// line before it, so a mutant that takes the step out still matches),
/// then says so right after the clone.
const CLONE_WAITS: [Change; 2] = [
    Change {
        file: "processes.lsc",
        old: "  let child = 0\n",
        new: "  let child = 0\n  while testSecretPlaced().loadAcquire(int32) == 0:\n    systemYield()\n",
    },
    Change {
        file: "processes.lsc",
        old: "    now child = processClone(top, rt.function(spawnChild), job)\n",
        new: "    now child = processClone(top, rt.function(spawnChild), job)\n    testChildCloned().storeRelease(int32, 1)\n",
    },
];

/// The child's own close before its execve (`closeInheritedInChild`)
/// fails, closing nothing: each close_range it makes gives ENOSYS (38), as
/// on a kernel without close_range, or EPERM from a seccomp policy that
/// refuses it. The child reports the failure (2) and goes on to its
/// execve.
const CLOSE_GONE: Change = Change {
    file: "processes.lsc",
    old: "fn childCloseRange(first: int, last: int) -> int:\n  systemCloseRange(first.to(uint32, wrap), last.to(uint32, wrap), 0)\n",
    new: "fn childCloseRange(first: int, last: int) -> int:\n  -38\n",
};

/// After `CLONE_WAITS`, the clone's step taken out.
const CLONE_UNHELD: [Change; 2] = [
    Change {
        file: "processes.lsc",
        old: "  spawnStepBegin()\n  if cgroup_dir >= 0:\n",
        new: "  if cgroup_dir >= 0:\n",
    },
    Change {
        file: "processes.lsc",
        old: "    testChildCloned().storeRelease(int32, 1)\n  spawnStepEnd()\n",
        new: "    testChildCloned().storeRelease(int32, 1)\n",
    },
];

/// A task starts one child, whose shell writes the descriptors from 3 to
/// 16 it finds into c.<pid>.out; 200 ms later `main` execs a shell that
/// copies descriptor 9 into secret.out. Each stream of the child is
/// /dev/null, so its start makes no pipe that could sit on 9.
const CLONE_PROGRAM: &str = "fn starter[proc]():
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"f=c.$$; for g in 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do [ -e /dev/fd/$g ] && echo $g >> $f.part; done; touch $f.part && mv $f.part $f.out\"], stdin: \"/dev/null\", stdout: \"/dev/null\", stderr: \"/dev/null\")
  if p is Process: _ <= p.wait()

fn main[proc, stdio, clock, task, log]():
  h = task starter()
  await clock.sleepMs(200)
  failed <= proc.exec(\"/bin/sh\", args: [\"-c\", \"cat <&9 > secret.out\"], secret: \"TOPSECRET\".bytes(), secret_fd: 9)
  print(f'exec failed: ${failed.message}')
  await h
";

/// `CLONE_PROGRAM` built with `changes` and run; then, waiting up to 5
/// seconds for secret.out and any child's probe, what secret.out holds,
/// each probe's descriptors, and what the program wrote on stderr. Each
/// change is made after the flags and the waits.
fn clone_run(name: &str, changes: &[&Change]) -> (String, Vec<String>, String) {
    let dir = fresh(name);
    let mut all: Vec<&Change> =
        vec![&PLACED_FLAGS, &PLACED_DECLARED, &PLACED_WAITS, &CLONE_WAITS[0], &CLONE_WAITS[1]];
    all.extend_from_slice(changes);
    let compiler = patched_lsc(&dir, &all);
    let out = run_program(&dir, &compiler, CLONE_PROGRAM, Duration::from_secs(60));
    assert!(out.is_some(), "{name}: the program did not end");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut probes = Vec::new();
    loop {
        probes.clear();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            if file.starts_with("c.") && file.ends_with(".out") {
                probes.push(std::fs::read_to_string(&path).unwrap());
            }
        }
        let secret = std::fs::read_to_string(dir.join("secret.out")).unwrap_or_default();
        if (secret == "TOPSECRET" && !probes.is_empty()) || Instant::now() >= deadline {
            return (secret, probes, stderr_of(&dir));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The step alone (the child's close failing) keeps 9 from any child.
#[test]
fn a_start_never_clones_while_an_exec_holds_its_placed_secret() {
    let (secret, probes, stderr) = clone_run("clone-held", &[&CLOSE_GONE]);
    assert_eq!(secret, "TOPSECRET", "stderr: {stderr:?}");
    for probe in &probes {
        assert!(!probe.lines().any(|fd| fd == "9"), "a child held the secret's 9: {probe:?}");
    }
}

/// The control: without the clone's step (and with the child's own close
/// failing), the child cloned in that instant holds 9.
///
/// Its start then says on stderr that the child's close failed
/// (runtime/heap.lsc, `spawnCloseFailed`), the program's first scrubbed
/// write, which starts the cleanup thread (runtime/cleanups.lsc,
/// `catchStartLazy`) while `main`'s exec runs. Linux refuses that thread
/// with EAGAIN while the exec is in execve(2); before runtime/linux.lsc's
/// `threadCreate` waited for the exec, the refusal ended the program
/// (`lsc: cannot start a thread: pthread_create: EAGAIN`, status 1) in
/// place of the exec, and no secret.out came: the flake for which CI
/// quarantined this test. `a_thread_refused_during_the_execve_waits_for_it`
/// replays that instant every time.
#[test]
fn without_the_clone_step_the_child_takes_the_secret() {
    let (secret, probes, stderr) =
        clone_run("clone-unheld", &[&CLONE_UNHELD[0], &CLONE_UNHELD[1], &CLOSE_GONE]);
    assert_eq!(secret, "TOPSECRET", "stderr: {stderr:?}");
    assert!(
        probes.iter().any(|probe| probe.lines().any(|fd| fd == "9")),
        "no child held 9, so this test does not reach the instant: {probes:?}"
    );
}

// The control's instant, forced: Linux refuses a new thread (clone(2) with
// CLONE_FS) with EAGAIN while another thread of the process is in
// execve(2), from fs/exec.c's `check_unsafe_exec` until the exec ends
// (kernel/fork.c, `copy_fs`), a window of microseconds that no test can
// hold open. A patched runtime stands in for the kernel: `main`'s exec,
// just before its execve(2), sets a test-only flag, and while it is set
// every thread clone fails with EAGAIN as the kernel's would, and says
// so in a second flag. The start's report of its child's failed close
// waits for the first flag, so its write's cleanup thread is refused;
// the exec waits for the refusal (at most two million yields), then 100 ms
// more, in which a runtime that ends the program on the refusal does so.
// An execve(2) that fails clears the flag as it returns, as the kernel
// clears its mark. The exec, once a clone was refused, says `refused`
// on stderr (748834984615634290 is "refused\n", little endian), so each
// test shows that the refusal happened. The changes match this checkout's runtime and the one
// before the fix alike, so the tests fail at the old runtime every time.

/// The two flags, in runtime/heap.lsc, and the report's wait.
const EXECVE_FLAGS: Change = Change {
    file: "heap.lsc",
    old: "@export(\"lsc.spawn_close_failed\")\nfn spawnCloseFailed():\n",
    new: "@export(\"lsc.test_execve_next\")\nfn testExecveNextSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_execve_next\")\n\n@export(\"lsc.test_clone_refused\")\nfn testCloneRefusedSlot() -> Addr:\n  rt.global(int32, 1, \"lsc.heap.test_clone_refused\")\n\n@export(\"lsc.spawn_close_failed\")\nfn spawnCloseFailed():\n  while testExecveNextSlot().loadAcquire(int32) == 0:\n    pass\n",
};

/// The exec's side: the flags and the clock declared, and the wait just
/// before its execve(2).
const EXECVE_WAITS: [Change; 3] = [
    Change {
        file: "processes.lsc",
        old: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n",
        new: "@extern(\"lsc.exec_let_go\")\nfn execLetGo()\n\n@extern(\"lsc.test_execve_next\")\nfn testExecveNext() -> Addr\n\n@extern(\"lsc.test_clone_refused\")\nfn testCloneRefused() -> Addr\n\n@extern(\"lsc.clock_read\")\nfn testClock(clock: int32, time: Addr) -> int32\n\n@extern(\"lsc_sys_write\")\nfn testWrite(fd: int32, data: Addr, length: uint64) -> int\n",
    },
    Change {
        file: "processes.lsc",
        old: "fn execNow(\n",
        new: "fn testNanos(time: Addr) -> int:\n  testClock(int32(1), time)\n  time.load(int).mul(1000000000, wrap).add(time.offset(8).load(int), wrap)\n\nfn testExecve(path: Addr, argv: Addr, envp: Addr) -> int:\n  testExecveNext().storeRelease(int32, 1)\n  let spin = 0\n  while testCloneRefused().loadAcquire(int32) == 0 and spin < 2000000:\n    systemYield()\n    now spin = spin.add(1, wrap)\n  if testCloneRefused().loadAcquire(int32) != 0:\n    said = rt.frame(uint64, 1)\n    said.store(uint64, 748834984615634290)\n    testWrite(int32(2), said, uint64(8))\n  time = rt.frame(uint64, 2)\n  start = testNanos(time)\n  while testNanos(time).sub(start, wrap) < 100000000:\n    systemYield()\n  result = systemExecute(path, argv, envp)\n  testExecveNext().storeRelease(int32, 0)\n  result\n\nfn execNow(\n",
    },
    Change {
        file: "processes.lsc",
        old: "now result = systemExecute(path, argv, envp)\n",
        new: "now result = testExecve(path, argv, envp)\n",
    },
];

/// The kernel's refusal: while the exec's flag is set, each thread clone
/// fails with EAGAIN and says so.
const EXECVE_REFUSES: Change = Change {
    file: "linux.lsc",
    old: "fn cloneThread(stack: Addr, id: Addr, thread: Addr, entry: Addr, argument: Addr) -> int:\n  cloneCall(",
    new: "fn cloneThread(stack: Addr, id: Addr, thread: Addr, entry: Addr, argument: Addr) -> int:\n  if testExecveNext().loadAcquire(int32) != 0:\n    testCloneRefused().storeRelease(int32, 1)\n    return -11\n  cloneCall(",
};

/// The flags declared in runtime/linux.lsc.
const EXECVE_REFUSES_DECLARED: Change = Change {
    file: "linux.lsc",
    old: "@extern(\"lsc.lock_spin_pure\")\n",
    new: "@extern(\"lsc.test_execve_next\")\n@target(\"linux-x86_64\", \"linux-arm64\")\nfn testExecveNext() -> Addr\n\n@extern(\"lsc.test_clone_refused\")\n@target(\"linux-x86_64\", \"linux-arm64\")\nfn testCloneRefused() -> Addr\n\n@extern(\"lsc.lock_spin_pure\")\n",
};

/// The control's changes and the forced refusal.
const REFUSED: [&Change; 9] = [
    &CLONE_UNHELD[0],
    &CLONE_UNHELD[1],
    &CLOSE_GONE,
    &EXECVE_FLAGS,
    &EXECVE_WAITS[0],
    &EXECVE_WAITS[1],
    &EXECVE_WAITS[2],
    &EXECVE_REFUSES_DECLARED,
    &EXECVE_REFUSES,
];

/// `CLONE_PROGRAM` with the forced refusal.
fn refused_run(name: &str) -> (String, Vec<String>, String) {
    clone_run(name, &REFUSED)
}

/// `CLONE_PROGRAM` with an exec that fails: there is no /no/such/program.
const FAILED_EXEC_PROGRAM: &str = "fn starter[proc]():
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exit 0\"], stdin: \"/dev/null\", stdout: \"/dev/null\", stderr: \"/dev/null\")
  if p is Process: _ <= p.wait()

fn main[proc, stdio, clock, task, log]():
  h = task starter()
  await clock.sleepMs(200)
  failed <= proc.exec(\"/no/such/program\", args: [], secret: \"TOPSECRET\".bytes(), secret_fd: 9)
  print(f'exec failed: ${failed.message}')
  await h
  print(\"ended\")
";

/// `FAILED_EXEC_PROGRAM` built with the flags, the waits, the forced
/// refusal and `changes`, and run for at most `limit`: its output, or
/// None when it has not ended; and its stderr.
fn failed_exec_run(
    name: &str,
    changes: &[&Change],
    limit: Duration,
) -> (Option<(String, std::process::ExitStatus)>, String) {
    let dir = fresh(name);
    let mut all: Vec<&Change> =
        vec![&PLACED_FLAGS, &PLACED_DECLARED, &PLACED_WAITS, &CLONE_WAITS[0], &CLONE_WAITS[1]];
    all.extend_from_slice(&REFUSED);
    all.extend_from_slice(changes);
    let compiler = patched_lsc(&dir, &all);
    let out = run_program_status(&dir, &compiler, FAILED_EXEC_PROGRAM, limit);
    (out, stderr_of(&dir))
}

/// A thread start refused while an exec that then fails is in execve(2)
/// waits for it, and starts once the exec has failed: the program goes
/// on past the failed exec, the start's report (whose write needed the
/// refused cleanup thread) reaches stderr, and the program ends with 0.
#[test]
fn a_thread_refused_during_a_failed_execve_starts_after_it() {
    let (out, stderr) = failed_exec_run("failed-exec", &[], Duration::from_secs(60));
    assert!(stderr.lines().any(|line| line == "refused"), "no clone was refused: {stderr:?}");
    assert!(!stderr.contains("cannot start a thread"), "the refused start ended the program: {stderr:?}");
    let (out, status) = out.unwrap_or_else(|| panic!("the program never ended: {stderr:?}"));
    assert_eq!(out, "exec failed: proc.exec \"/no/such/program\": not found\nended\n", "stderr: {stderr:?}");
    assert_eq!(status.code(), Some(0), "stderr: {stderr:?}");
    assert!(stderr.contains("could not close_range"), "the start's report never came: {stderr:?}");
}

/// The control: with the exec's count left odd after its execve(2)
/// failed, the refused start waits for ever, so the program never ends.
/// `a_thread_refused_during_a_failed_execve_starts_after_it` reaches the
/// retry that a count going even again lets through.
#[test]
fn with_the_count_left_odd_the_refused_start_never_ends() {
    let (out, stderr) = failed_exec_run("failed-exec-odd", &[&COUNT_LEFT_ODD], Duration::from_secs(10));
    assert!(out.is_none(), "the program ended, so the test never waited on the count: {stderr:?}");
}

/// The exec's count is not taken back to even when its execve(2) fails.
const COUNT_LEFT_ODD: Change = Change {
    file: "processes.lsc",
    old: "now result = testExecve(path, argv, envp)\n    execCalls().add(int, 1, acquireRelease)\n",
    new: "now result = testExecve(path, argv, envp)\n",
};

/// Every thread clone fails with ENOMEM (12).
const CLONE_ENOMEM: Change = Change {
    file: "linux.lsc",
    old: "fn cloneThread(stack: Addr, id: Addr, thread: Addr, entry: Addr, argument: Addr) -> int:\n  cloneCall(",
    new: "fn cloneThread(stack: Addr, id: Addr, thread: Addr, entry: Addr, argument: Addr) -> int:\n  if true:\n    return -12\n  cloneCall(",
};

/// Two tasks, which want the program's first worker thread.
const TASKS_PROGRAM: &str = "fn two() -> int:
  2

fn main[task, log]():
  handles = [task two(), task two()]
  counts <= handles
  print(f'tasks: ${counts.length()}')
";

/// A thread start that fails with an error other than EAGAIN, and with no
/// exec, names its own error on stderr (the runtime before this named
/// every failed clone EAGAIN) and ends the program with status 1.
#[test]
fn a_thread_start_that_fails_otherwise_names_its_error() {
    let dir = fresh("clone-enomem");
    let compiler = patched_lsc(&dir, &[&CLONE_ENOMEM]);
    let out = run_program_status(&dir, &compiler, TASKS_PROGRAM, Duration::from_secs(60));
    let stderr = stderr_of(&dir);
    let (_, status) = out.unwrap_or_else(|| panic!("the program did not end: {stderr:?}"));
    assert!(stderr.contains("lsc: cannot start a thread: pthread_create: ENOMEM\n"), "stderr: {stderr:?}");
    assert_eq!(status.code(), Some(1), "stderr: {stderr:?}");
}

/// A thread start refused while the exec is in execve(2) waits for the
/// exec, which replaces the program: the secret reaches the new program,
/// and no thread start failure ends the old one.
#[test]
fn a_thread_refused_during_the_execve_waits_for_it() {
    let (secret, probes, stderr) = refused_run("clone-refused");
    assert!(stderr.lines().any(|line| line == "refused"), "no clone was refused: {stderr:?}");
    assert!(!stderr.contains("cannot start a thread"), "the refused start ended the program: {stderr:?}");
    assert_eq!(secret, "TOPSECRET", "stderr: {stderr:?}");
    assert!(
        probes.iter().any(|probe| probe.lines().any(|fd| fd == "9")),
        "no child held 9, so this test does not reach the instant: {probes:?}"
    );
}

/// The child's own close alone (the clone's step taken out): the child is
/// cloned while 9 holds the secret, as in the control, and closes it
/// before its execve, so its probe finds no 9.
#[test]
fn without_the_clone_step_the_childs_own_close_still_keeps_the_secret_out() {
    let (secret, probes, _) = clone_run("clone-closed", &[&CLONE_UNHELD[0], &CLONE_UNHELD[1]]);
    assert_eq!(secret, "TOPSECRET");
    assert!(!probes.is_empty(), "no child wrote its probe: {probes:?}");
    for probe in &probes {
        assert!(!probe.lines().any(|fd| fd == "9"), "a child held the secret's 9: {probe:?}");
    }
}

// A start's count for the drain of a write of a program
// (runtime/heap.lsc, `spawnCount` and `spawnDrain`), and the counts that
// say the drain's window was left open. A test program reads a runtime
// count through `proc.selfPid()`, whose runtime function
// (runtime/io.lsc, `lsc_proc_pid`) a patch makes give the count instead.
//
// 1. A child killed during its steps, before its close
//    (`closeInheritedInChild`), never stores the close's report: its exit
//    wakes the starting thread at exit_mm, before exit_files, so the start
//    waits for its end (`awaitChildEnd`, waitid WEXITED|WNOWAIT) before it
//    stops counting. A probe patched in just before the uncount asks
//    (WNOHANG|WNOWAIT) whether the child has ended, and counts each start
//    whose child still runs there. The program holds 500 descriptors, which
//    each killed child closes in its exit_files, so that window is wide.
// 2. A child whose close_range fails is counted
//    (runtime/heap.lsc, `spawnCloseFailed`), and the first one says so on
//    stderr, which a test reads with no count patched in.
// 3. A drain that returns at its bound with a start still counted is
//    counted (runtime/heap.lsc, `spawnDrain`): a start patched never to stop
//    counting holds the drain of the write that follows it. The first one
//    says so on stderr too.

/// `proc.selfPid()` gives runtime/heap.lsc's count of failed closes.
const PID_IS_CLOSE_FAILURES: Change = Change {
    file: "io.lsc",
    old: "@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  systemProcess()\n",
    new: "@extern(\"lsc.spawn_close_failures\")\nfn spawnCloseFailures() -> int\n\n@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  spawnCloseFailures()\n",
};

/// `proc.selfPid()` gives runtime/heap.lsc's count of drains that timed out.
const PID_IS_DRAIN_TIMEOUTS: Change = Change {
    file: "io.lsc",
    old: "@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  systemProcess()\n",
    new: "@extern(\"lsc.spawn_drain_timeouts\")\nfn spawnDrainTimeouts() -> int\n\n@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  spawnDrainTimeouts()\n",
};

/// `proc.selfPid()` gives the probe's count (`UNCOUNT_PROBE`).
const PID_IS_EARLY: Change = Change {
    file: "io.lsc",
    old: "@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  systemProcess()\n",
    new: "@extern(\"lsc.test_early_uncounts\")\nfn testEarlyUncounts() -> int\n\n@export(\"lsc_proc_pid\")\nfn processId() -> int:\n  testEarlyUncounts()\n",
};

/// Each start's child kills itself (SIGKILL, which its blocked mask does
/// not stop) after its other steps, just before its close.
const KILLED_BEFORE_CLOSE: Change = Change {
    file: "processes.lsc",
    old: "  // The close's report, at 44 (`spawn` reads it): the one word this\n",
    new: "  systemKill(systemProcessId(), 9)\n  // The close's report, at 44 (`spawn` reads it): the one word this\n",
};

/// The probe and its count, beside `awaitChildEnd`, and its call just
/// before a start that did not fail stops counting.
const UNCOUNT_PROBE: [Change; 2] = [
    Change {
        file: "processes.lsc",
        old: "// Waits until the start's child `child` has ended, its files closed,\n",
        new: "fn testEarlyCount() -> Addr:\n  rt.global(int, 1, \"lsc.processes.test_early_uncounts\")\n\n@export(\"lsc.test_early_uncounts\")\nfn testEarlyUncounts() -> int:\n  testEarlyCount().load(int, acquire)\n\nfn testUncountProbe(child: int32):\n  info = rt.frame(uint64, 16)\n  got = systemWaitId(child, info, 16777221)\n  if got >= 0 and info.offset(16).load(int32) == 0:\n    testEarlyCount().add(int, 1, acquireRelease)\n\n// Waits until the start's child `child` has ended, its files closed,\n",
    },
    Change {
        file: "processes.lsc",
        old: "  spawnUncount(bucket)\n  pid.store(int32, child.to(int32, wrap))\n",
        new: "  testUncountProbe(child.to(int32, wrap))\n  spawnUncount(bucket)\n  pid.store(int32, child.to(int32, wrap))\n",
    },
];

/// The wait for a killed child's end taken out: the start as it was before.
const NO_END_WAIT: Change = Change {
    file: "processes.lsc",
    old: "  if report == 3: awaitChildEnd(child.to(int32, wrap))\n",
    new: "",
};

/// The start's clone a plain fork, as QEMU's user mode makes a
/// CLONE_VFORK clone: the child shares none of this process's memory, so
/// its stores at the job's 40 and 44 never reach its parent, which goes
/// on at once while the child still runs.
const FORKED_CLONE: Change = Change {
    file: "linux.lsc",
    old: "  cloneChildCall(16657, stack, rt.null(), rt.null(), entry, argument)\n",
    new: "  cloneChildCall(17, stack, rt.null(), rt.null(), entry, argument)\n",
};

/// One start whose child writes more than a pipe holds (64 KiB on Linux):
/// it ends only once its parent reads, so a start that waits for its end
/// never returns.
const FORKED_PROGRAM: &str = "fn main[proc, log]():
  out <= proc.output(\"/usr/bin/head\", args: [\"-c\", \"300000\", \"/dev/zero\"], timeout_ms: 20000)
  if out is IoError:
    print(\"start: \" + out.message)
  else:
    print(f'big=${out.stdout.length()} status=${out.status}')
";

/// A start that did not fail never stops counting.
const NEVER_UNCOUNTED: Change = Change {
    file: "processes.lsc",
    old: "  spawnUncount(bucket)\n  pid.store(int32, child.to(int32, wrap))\n",
    new: "  pid.store(int32, child.to(int32, wrap))\n",
};

/// Holds 500 descriptors, then makes 30 starts, each child of which the
/// patch kills: how many ended with a non-zero status, and the probe's
/// count.
const KILLED_PROGRAM: &str = "fn main[fs, proc, log]():
  _ <= fs.writeText(\"held\", \"x\")
  mut held: List<FileHandle> = []
  let n = 0
  while n < 500:
    f <= fs.open(\"held\")
    if f is IoError: break
    now held.push(f)
    now n = n.add(1, saturate)
  let i = 0
  let killed = 0
  while i < 30:
    out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
    if out is IoError:
      print(\"start: \" + out.message)
    elif out.status != 0:
      now killed = killed.add(1, saturate)
    now i = i.add(1, saturate)
  print(f'held=${held.length()} killed=${killed} early=${proc.selfPid()}')
";

/// Three starts: how many ran (status 0), and the count `proc.selfPid()`
/// gives.
const THREE_STARTS: &str = "fn main[proc, log]():
  let i = 0
  let ran = 0
  while i < 3:
    out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
    if out is IoError:
      print(\"start: \" + out.message)
    elif out.status == 0:
      now ran = ran.add(1, saturate)
    now i = i.add(1, saturate)
  print(f'ran=${ran} counted=${proc.selfPid()}')
";

/// One start, then one write of a program, which drains: the count
/// `proc.selfPid()` gives.
const START_THEN_WRITE: &str = "fn main[fs, proc, log]():
  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError: print(\"start: \" + out.message)
  w <= fs.writeText(\"prog\", \"#!/bin/sh\\n\", mode: 0o755)
  if w is IoError: print(\"write: \" + w.message)
  print(f'timeouts=${proc.selfPid()}')
";

/// `program` built with the runtime changed by `changes`, and run.
fn count_run(name: &str, changes: &[&Change], program: &str) -> String {
    count_run_both(name, changes, program).0
}

/// `count_run`'s stdout, and the program's stderr.
fn count_run_both(name: &str, changes: &[&Change], program: &str) -> (String, String) {
    let dir = fresh(name);
    let compiler = patched_lsc(&dir, changes);
    let out = run_program(&dir, &compiler, program, Duration::from_secs(60))
        .unwrap_or_else(|| panic!("{name}: the program did not end"));
    (out, stderr_of(&dir))
}

/// Item 1: each killed child has ended when its start stops counting.
#[test]
fn a_child_killed_before_its_close_has_ended_when_its_start_stops_counting() {
    let out = count_run(
        "killed",
        &[&KILLED_BEFORE_CLOSE, &UNCOUNT_PROBE[0], &UNCOUNT_PROBE[1], &PID_IS_EARLY],
        KILLED_PROGRAM,
    );
    assert_eq!(out, "held=500 killed=30 early=0\n");
}

/// Item 1, the control: without the wait, a start stops counting while its
/// killed child, woken from at exit_mm, still runs, so the probe sees it.
#[test]
fn without_the_wait_a_killed_child_still_runs_when_its_start_stops_counting() {
    let out = count_run(
        "killed-unwaited",
        &[&KILLED_BEFORE_CLOSE, &UNCOUNT_PROBE[0], &UNCOUNT_PROBE[1], &PID_IS_EARLY, &NO_END_WAIT],
        KILLED_PROGRAM,
    );
    eprintln!("without the wait: {}", out.trim());
    assert!(out.starts_with("held=500 killed=30 early="), "{out:?}");
    let early: usize = out.trim().rsplit('=').next().unwrap().parse().unwrap();
    assert!(
        early > 0,
        "no start stopped counting while its child ran, so this test does not reach the window: {out:?}"
    );
}

/// Item 1 under a clone that shares no memory (QEMU's user mode, where
/// tests/programs/task-hand-up-processes.lsc hung its arm64 run): the
/// start does not wait for the end of a child whose report it never saw,
/// so a child that writes more than a pipe holds is read and ends.
#[test]
fn a_start_whose_child_shares_no_memory_does_not_wait_for_its_end() {
    let out = count_run("forked", &[&FORKED_CLONE], FORKED_PROGRAM);
    assert_eq!(out, "big=300000 status=0\n");
}

/// runtime/heap.lsc's line on stderr at a close's first failure
/// (`closeFailedLine`).
const CLOSE_LINE: &str = "lsc: a start's child could not close_range what it does not keep; it holds those files until its exec (ETXTBSY)\n";

/// runtime/heap.lsc's line on stderr at a drain's first timeout
/// (`drainTimedOutLine`).
const DRAIN_LINE: &str = "lsc: a write of a program stopped waiting after 1 s for a start whose child may hold it open (ETXTBSY)\n";

/// Item 2: each start whose child's close_range fails is counted, and
/// the child still runs.
#[test]
fn a_childs_failed_close_is_counted() {
    let out = count_run("close-failed", &[&CLOSE_GONE, &PID_IS_CLOSE_FAILURES], THREE_STARTS);
    assert_eq!(out, "ran=3 counted=3\n");
}

/// Item 2, the control: a close that succeeds is not counted, and nothing
/// is said on stderr.
#[test]
fn a_childs_close_that_succeeds_is_not_counted() {
    let (out, err) = count_run_both("close-ok", &[&PID_IS_CLOSE_FAILURES], THREE_STARTS);
    assert_eq!(out, "ran=3 counted=0\n");
    assert_eq!(err, "");
}

/// Item 2, as a user sees it, with no patch but the failing close: the
/// three failures say so on stderr once.
#[test]
fn a_childs_failed_close_says_so_once_on_stderr() {
    let (out, err) = count_run_both("close-failed-said", &[&CLOSE_GONE], THREE_STARTS);
    assert!(out.starts_with("ran=3 counted="), "{out:?}");
    assert_eq!(err, CLOSE_LINE);
}

/// Item 3: a drain held past its bound by a start that never stops
/// counting is counted.
#[test]
fn a_drain_that_times_out_is_counted() {
    let out = count_run("drain-timeout", &[&NEVER_UNCOUNTED, &PID_IS_DRAIN_TIMEOUTS], START_THEN_WRITE);
    assert_eq!(out, "timeouts=1\n");
}

/// Item 3, the control: a drain whose starts have all stopped counting is
/// not, and nothing is said on stderr.
#[test]
fn a_drain_that_empties_is_not_counted() {
    let (out, err) = count_run_both("drain-empty", &[&PID_IS_DRAIN_TIMEOUTS], START_THEN_WRITE);
    assert_eq!(out, "timeouts=0\n");
    assert_eq!(err, "");
}

/// One start, then two writes of a program, each of which drains.
const START_THEN_TWO_WRITES: &str = "fn main[fs, proc, log]():
  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError: print(\"start: \" + out.message)
  w <= fs.writeText(\"prog\", \"#!/bin/sh\\n\", mode: 0o755)
  if w is IoError: print(\"write: \" + w.message)
  again <= fs.writeText(\"prog\", \"#!/bin/sh\\n\", mode: 0o755)
  if again is IoError: print(\"write: \" + again.message)
  print(\"wrote\")
";

/// Item 3, as a user sees it, with no patch but the start that never
/// stops counting: the two drains that time out say so on stderr once.
#[test]
fn a_drain_that_times_out_says_so_once_on_stderr() {
    let (out, err) = count_run_both("drain-timeout-said", &[&NEVER_UNCOUNTED], START_THEN_TWO_WRITES);
    assert_eq!(out, "wrote\n");
    assert_eq!(err, DRAIN_LINE);
}

/// A program written and locked by a read handle, a write handle opened
/// on it, then one start (made while that handle is open), and the write
/// handle's close: the lock table holds that close back
/// (runtime/files.lsc, `closeWork`), and the descriptor closes, draining,
/// at the unlock (`lockRun`). The drains that timed out after the held
/// close, and after the unlock.
const START_THEN_HELD_CLOSE: &str = "fn main[fs, proc, log]():
  w <= fs.writeAtomic(\"prog\", \"#!/bin/sh\\n\", mode: 0o755)
  if w is IoError: print(\"write: \" + w.message)
  locker <= fs.open(\"prog\")
  if locker is IoError:
    print(\"open: \" + locker.message)
    return
  locked <= locker.lock(0, 1, shared: true)
  if locked is IoError: print(\"lock: \" + locked.message)
  h <= fs.open(\"prog\", write: true)
  if h is IoError:
    print(\"open: \" + h.message)
    return
  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError: print(\"start: \" + out.message)
  put <= h.writeAt(10, \"echo ok\\n\".bytes())
  if put is IoError: print(\"write: \" + put.message)
  now h.close()
  held = proc.selfPid()
  u <= locker.unlock(0, 1)
  if u is IoError: print(\"unlock: \" + u.message)
  now locker.close()
  print(f'held=${held} after=${proc.selfPid()}')
";

/// Item 3 at a held-back close (`closeWork`): the close
/// the lock table holds back does not drain, since the descriptor is
/// still open; the close at the unlock does. With a start that never stops
/// counting, a drain at the held close would wait out its bound and count
/// (held=1), and the unlock's drain would then wait on the other, empty
/// bucket.
#[test]
fn a_held_back_close_drains_only_when_it_closes() {
    let out = count_run("held-close", &[&NEVER_UNCOUNTED, &PID_IS_DRAIN_TIMEOUTS], START_THEN_HELD_CLOSE);
    assert_eq!(out, "held=0 after=1\n");
}

/// `program` built with `changes` and run once as the tests above run it,
/// then again with its stderr closed (`2>&-`): that run's stdout and exit
/// status.
fn closed_stderr_run(name: &str, changes: &[&Change], program: &str) -> (String, Option<i32>) {
    let dir = fresh(name);
    let compiler = patched_lsc(&dir, changes);
    run_program(&dir, &compiler, program, Duration::from_secs(60))
        .unwrap_or_else(|| panic!("{name}: the program did not end"));
    let closed = Command::new("/bin/sh")
        .args(["-c", "exec ./main 2>&-"])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .unwrap();
    (String::from_utf8_lossy(&closed.stdout).into_owned(), closed.status.code())
}

/// Items 2 and 3 with stderr closed: the line's write has nowhere to fail
/// (runtime/io.lsc's `stdioFill` puts /dev/null on a closed 2 before any
/// line), so a counted close failure or drain timeout leaves the
/// program's exit status as it was, 0.
#[test]
fn a_said_line_with_stderr_closed_leaves_the_exit_status() {
    let (out, status) = closed_stderr_run("close-failed-closed", &[&CLOSE_GONE], THREE_STARTS);
    assert!(out.starts_with("ran=3 counted="), "{out:?}");
    assert_eq!(status, Some(0), "the close line changed the exit status: {out:?}");
    let (out, status) = closed_stderr_run("drain-timeout-closed", &[&NEVER_UNCOUNTED], START_THEN_TWO_WRITES);
    assert_eq!(out, "wrote\n");
    assert_eq!(status, Some(0), "the drain line changed the exit status");
}

/// A run where nothing failed: three starts, a write of a program, a
/// write of it whose close a lock holds back and then its unlock, a copy, a
/// chmod and a run of the copy. Each drain empties, each close_range
/// succeeds, so neither count moves and neither line is written.
const CLEAN_PROGRAM: &str = "fn main[fs, proc, log]():
  let i = 0
  let ran = 0
  while i < 3:
    out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
    if out is IoError:
      print(\"start: \" + out.message)
    elif out.status == 0:
      now ran = ran.add(1, saturate)
    now i = i.add(1, saturate)
  w <= fs.writeText(\"prog\", \"#!/bin/sh\\necho ok\\n\", mode: 0o755)
  if w is IoError: print(\"write: \" + w.message)
  locker <= fs.open(\"prog\")
  if locker is IoError:
    print(\"open: \" + locker.message)
    return
  locked <= locker.lock(0, 1, shared: true)
  if locked is IoError: print(\"lock: \" + locked.message)
  h <= fs.open(\"prog\", write: true)
  if h is IoError:
    print(\"open: \" + h.message)
    return
  put <= h.writeAt(10, \"echo ok\\n\".bytes())
  if put is IoError: print(\"put: \" + put.message)
  now h.close()
  u <= locker.unlock(0, 1)
  if u is IoError: print(\"unlock: \" + u.message)
  now locker.close()
  c <= fs.copyFile(\"prog\", \"copy\")
  if c is IoError: print(\"copy: \" + c.message)
  m <= fs.chmod(\"copy\", mode: 0o755)
  if m is IoError: print(\"chmod: \" + m.message)
  r <= proc.output(\"/bin/sh\", args: [\"-c\", \"./copy\"], timeout_ms: 10000)
  if r is IoError:
    print(\"run: \" + r.message)
  else:
    print(f'ran=${ran} status=${r.status} out=${r.stdout.length()}')
";

/// The two lines go out only once a count is non-zero, so a clean
/// run's stderr stays byte-empty.
#[test]
fn a_clean_run_writes_nothing_on_stderr() {
    let (out, err) = count_run_both("clean", &[], CLEAN_PROGRAM);
    assert_eq!(out, "ran=3 status=0 out=3\n");
    assert_eq!(err, "");
}

// Item 5: the drain a held-back close of a program owes runs after
// runtime/files.lsc's `lockRun` lets go of its range guard, which every
// POSIX lock and unlock in the process takes. `GUARD_PROGRAM` writes a
// program through a handle whose close another handle's lock holds back,
// makes a start that never stops counting (`NEVER_UNCOUNTED`), and then
// unlocks: the held descriptor closes and its drain naps to its bound
// (1 s). 200 ms into that, a task locks and unlocks another file, and
// times it. With the drain inside the guard it waits out the rest of the
// drain (about 800 ms); outside, it takes microseconds.

/// The lock and unlock of another file, 200 ms after it opens: their time
/// in ms, or a negative number for a failure.
const GUARD_PROGRAM: &str = "fn other[fs, clock]() -> int:
  f <= fs.open(\"other\", write: true, create: true)
  if f is IoError: return -1
  await clock.sleepMs(200)
  before = clock.monoMs()
  l <= f.lock(0, 1, shared: false)
  u <= f.unlock(0, 1)
  took = clock.monoMs().sub(before, wrap)
  now f.close()
  if l is IoError: return -2
  if u is IoError: return -3
  took

fn main[fs, proc, clock, task, log]():
  w <= fs.writeAtomic(\"prog\", \"#!/bin/sh\\n\", mode: 0o755)
  if w is IoError: print(\"write: \" + w.message)
  locker <= fs.open(\"prog\")
  if locker is IoError:
    print(\"open: \" + locker.message)
    return
  locked <= locker.lock(0, 1, shared: true)
  if locked is IoError: print(\"lock: \" + locked.message)
  h <= fs.open(\"prog\", write: true)
  if h is IoError:
    print(\"open: \" + h.message)
    return
  put <= h.writeAt(10, \"echo ok\\n\".bytes())
  if put is IoError: print(\"put: \" + put.message)
  now h.close()
  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 10000)
  if out is IoError: print(\"start: \" + out.message)
  t = task other()
  await clock.sleepMs(20)
  before = clock.monoMs()
  u <= locker.unlock(0, 1)
  unlocked = clock.monoMs().sub(before, wrap)
  if u is IoError: print(\"unlock: \" + u.message)
  took <= t
  now locker.close()
  print(f'unlock=${unlocked} other=${took} timeouts=${proc.selfPid()}')
";

/// `GUARD_PROGRAM`'s three numbers: the unlock's ms, the other file's
/// lock and unlock's ms, and the drains that timed out.
fn guard_run(name: &str, changes: &[&Change]) -> (i64, i64, i64) {
    let out = count_run(name, changes, GUARD_PROGRAM);
    let numbers: Vec<i64> = out
        .trim()
        .split(' ')
        .map(|field| {
            field.split('=').nth(1).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{out:?}"))
        })
        .collect();
    assert_eq!(numbers.len(), 3, "{out:?}");
    (numbers[0], numbers[1], numbers[2])
}

/// Item 5: a lock of another file during that drain does not wait for it.
#[test]
fn a_held_back_close_drains_outside_the_range_guard() {
    let (unlocked, other, timeouts) = guard_run("guard", &[&NEVER_UNCOUNTED, &PID_IS_DRAIN_TIMEOUTS]);
    eprintln!("unlock={unlocked} other={other} timeouts={timeouts}");
    // The unlock's drain ran to its bound, so the other lock fell inside it.
    assert_eq!(timeouts, 1);
    assert!(unlocked >= 900, "the unlock's drain did not nap to its bound: {unlocked} ms");
    assert!((0..400).contains(&other), "the other file's lock and unlock took {other} ms");
}
