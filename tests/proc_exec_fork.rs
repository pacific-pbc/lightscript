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
#[path = "support/lsc2.rs"]
mod shared_lsc2;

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

/// The host's target, for lsc2's stage 1, whose bare form builds for
/// x86_64 Linux unless told: the tests' shared word for it
/// (tests/support/lsc2_build.rs, `HOST_TARGET`).
use shared_lsc2::HOST_TARGET;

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
fn run_program(dir: &Path, compiler: &Path, program: &str, limit: Duration) -> Option<String> {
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
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + limit;
    loop {
        if child.try_wait().unwrap().is_some() {
            let mut out = String::new();
            std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
            return Some(out);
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
// its clone's step, and sets the second right after the clone. A start's
// own steps are this checkout's, so a runtime whose clone takes no step
// fails the first test as the control does. With the step
// in place the clone waits for the exec, which runs once its wait runs
// out, and no child ever starts; with the step taken out (the mutant)
// the child is cloned while 9 holds the secret, and its probe finds 9.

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

/// The control, after `CLONE_WAITS`: the clone's step taken out.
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
/// seconds for secret.out and any child's probe, what secret.out holds
/// and each probe's descriptors.
fn clone_run(name: &str, changes: &[&Change]) -> (String, Vec<String>) {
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
            return (secret, probes);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_start_never_clones_while_an_exec_holds_its_placed_secret() {
    let (secret, probes) = clone_run("clone-held", &[]);
    assert_eq!(secret, "TOPSECRET");
    for probe in &probes {
        assert!(!probe.lines().any(|fd| fd == "9"), "a child held the secret's 9: {probe:?}");
    }
}

/// The control: without the clone's step, the child cloned in that
/// instant holds 9.
#[test]
fn without_the_clone_step_the_child_takes_the_secret() {
    let (secret, probes) = clone_run("clone-unheld", &[&CLONE_UNHELD[0], &CLONE_UNHELD[1]]);
    assert_eq!(secret, "TOPSECRET");
    assert!(
        probes.iter().any(|probe| probe.lines().any(|fd| fd == "9")),
        "no child held 9, so this test does not reach the instant: {probes:?}"
    );
}
