//! `lsc check --each <source>...` checks each source as a program of its
//! own, side by side, in one command (compiler/lsc2/check_each.lsc), where
//! a shell loop of `lsc check` checked them one after another. Each
//! program's output is printed whole, in the order named; the last line
//! counts the programs and names each that failed; the exit status is 1
//! where any failed. Without `--each`, several sources are one program,
//! and where they each declare `main`, the error's help names `--each`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A directory of its own under the system's temporary one, with each of
/// `files` (name, text) written in it.
fn scratch(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-check-each-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, body) in files {
        std::fs::write(dir.join(file), body).unwrap();
    }
    dir
}

const PASSES: &str = "fn main[log]():\n  _ <= log.out(\"hi\")\n";
const FAILS: &str = "fn main[log]():\n  _ <= log.out(\"hi\".lenght())\n";
// A naming warning: the program passes with it.
const WARNS: &str = "fn main[log]():\n  badName = 1\n  _ <= log.out(badName)\n";

#[test]
fn each_source_is_a_program_of_its_own() {
    let dir = scratch("pass", &[("a.lsc", PASSES), ("b.lsc", PASSES), ("c.lsc", PASSES)]);
    let out = lsc_in(&dir, &["check", "--each", "a.lsc", "b.lsc", "c.lsc"]);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(stderr, "lsc check --each: 3 programs, 3 passed, 0 failed\n");
    assert_eq!(text(&out.stdout), "");
    // Without `--each` they are one program, which defines `main` three
    // times; the help names `--each`.
    let one = lsc_in(&dir, &["check", "a.lsc", "b.lsc", "c.lsc"]);
    let said = text(&one.stderr);
    assert_eq!(one.status.code(), Some(1), "{said}");
    assert!(said.contains("error: function `main` is defined twice"), "{said}");
    assert!(
        said.contains(
            "  help: several sources are one program; to check each as a program of its own, write `lsc check --each a.lsc b.lsc c.lsc`, with the same other flags"
        ),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failure_fails_the_command_and_each_output_stays_in_order() {
    let dir = scratch(
        "fail",
        &[("a.lsc", WARNS), ("b.lsc", FAILS), ("c.lsc", PASSES), ("d.lsc", WARNS), ("e.lsc", FAILS)],
    );
    // One at a time and five at once print the same, in the order named.
    for jobs in ["1", "5"] {
        let out =
            lsc_in(&dir, &["check", "--each", "--jobs", jobs, "a.lsc", "b.lsc", "c.lsc", "d.lsc", "e.lsc"]);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "--jobs {jobs}: {stderr}");
        let at = |needle: &str| {
            stderr.find(needle).unwrap_or_else(|| panic!("--jobs {jobs}: no `{needle}` in {stderr}"))
        };
        let a = at("a.lsc:2:3: warning: ");
        let b = at("b.lsc:2:");
        let d = at("d.lsc:2:3: warning: ");
        let e = at("e.lsc:2:");
        assert!(a < b && b < d && d < e, "--jobs {jobs}: out of order: {stderr}");
        assert!(stderr.contains("unknown method `lenght`"), "{stderr}");
        assert!(!stderr.contains("c.lsc"), "c passes quietly: {stderr}");
        let last = stderr.lines().last().unwrap_or("");
        assert_eq!(last, "lsc check --each: 5 programs, 3 passed, 2 failed: b.lsc, e.lsc", "{stderr}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn flags_go_to_each_program() {
    // `--dev` allows `print` in each program; a prod check refuses it.
    let printing = "fn main():\n  print(1)\n";
    let dir = scratch("flags", &[("a.lsc", printing), ("b.lsc", printing)]);
    let prod = lsc_in(&dir, &["check", "--each", "a.lsc", "b.lsc"]);
    assert_eq!(prod.status.code(), Some(1), "{}", text(&prod.stderr));
    assert!(
        text(&prod.stderr).ends_with("2 programs, 0 passed, 2 failed: a.lsc, b.lsc\n"),
        "{}",
        text(&prod.stderr)
    );
    let dev = lsc_in(&dir, &["check", "--dev", "--each", "a.lsc", "b.lsc"]);
    assert!(dev.status.success(), "{}", text(&dev.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn jobs_needs_each_and_a_count() {
    let dir = scratch("jobs", &[("a.lsc", PASSES)]);
    let alone = lsc_in(&dir, &["check", "--jobs", "2", "a.lsc"]);
    assert_eq!(alone.status.code(), Some(1));
    assert!(
        text(&alone.stderr)
            .contains("`--jobs` sets how many programs `lsc check --each` checks at once: give `--each` too"),
        "{}",
        text(&alone.stderr)
    );
    let zero = lsc_in(&dir, &["check", "--each", "--jobs", "0", "a.lsc"]);
    assert_eq!(zero.status.code(), Some(1));
    assert!(
        text(&zero.stderr).contains("`--jobs` takes a whole number from 1 to 256"),
        "{}",
        text(&zero.stderr)
    );
    let joined = lsc_in(&dir, &["check", "--each", "--jobs=2", "a.lsc"]);
    assert!(joined.status.success(), "{}", text(&joined.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn help_names_each() {
    let dir = scratch("help", &[]);
    let out = lsc_in(&dir, &["check", "--help"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let help = text(&out.stdout);
    assert!(help.starts_with("usage: lsc check [<flag>...] <source>...\n"), "{help}");
    assert!(help.contains("  --each "), "{help}");
    assert!(help.contains("`lsc check --each tools/*.lsc`"), "{help}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `lsc` in `dir` with the diagnostics log at `log`.
fn lsc_logged(dir: &Path, log: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", log)
        .env_remove("LSC_DIAGNOSTICS_LOG_MAX_BYTES")
        .output()
        .unwrap()
}

/// The records in the diagnostics log at `log`, one a line.
fn records(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

#[test]
fn a_stand_aside_relays_its_standard_output_and_exits_2() {
    // A folder whose source is not UTF-8: lsc2 stands aside, on standard
    // output, with status 2 (tests/compiler_lsc2_front.rs, `write_asides`).
    let dir = scratch("aside", &[("a.lsc", PASSES)]);
    std::fs::create_dir_all(dir.join("bad")).unwrap();
    std::fs::write(dir.join("bad/main.lsc"), b"fn main[log]():\n  _ <= log.out(\"\xff\")\n").unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["check", "--each", "a.lsc", "bad"])
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_COMPILER", "lsc2")
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stdout}{stderr}");
    assert!(stdout.starts_with("bad: stands aside: "), "{stdout}");
    assert_eq!(stderr, "lsc check --each: 2 programs, 1 passed, 1 stood aside, 0 failed\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn each_flag_reaches_each_program() {
    let dir = scratch(
        "forward",
        &[
            ("lib.lsc", "pub fn one() -> int:\n  1\n"),
            ("reader.lsc", "fn main[log]():\n  _ <= log.out(\"x\")\n"),
        ],
    );
    // `app` imports `util`, a folder beside it, which only `--dep` names
    // (tests/dev_prod.rs).
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import util\n\nfn main[log]():\n  _ <= log.out(util.two())\n")
        .unwrap();
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/util.lsc"), "pub fn two() -> int:\n  2\n").unwrap();
    std::fs::create_dir_all(dir.join("suite")).unwrap();
    std::fs::write(dir.join("suite/main.lsc"), PASSES).unwrap();
    std::fs::write(dir.join("suite/main.test.lsc"), "describe \"d\":\n  it \"x\":\n    \"a\".lenght()\n")
        .unwrap();
    // A gap of the node target (tests/node_gap_warnings.rs, `PLAIN`).
    // `--stamp` changes no check's outcome, so only the unit test
    // (`eachWords`) holds it.
    std::fs::write(
        dir.join("gapped.lsc"),
        "fn pick(a: bool, b: bool, c: int) -> bool:\n  s = a and b and [c, 0.5] == [4, 0.5]\n  return s\n\nfn main[log]():\n  _ <= log.out(pick(true, true, 4))\n",
    )
    .unwrap();
    // Each pair: the words that fail without the flag, and pass with it, or
    // the other way round.
    let cases: &[(&[&str], &[&str], bool)] = &[
        (&["app", "app"], &["--dep", "util=util"], true),
        (&["lib.lsc", "lib.lsc"], &["--lib"], true),
        (&["suite", "suite"], &["--tests"], false),
        (&["reader.lsc", "reader.lsc"], &["--grant", "net"], false),
        (&["gapped.lsc", "gapped.lsc"], &["--target", "node"], false),
    ];
    for (sources, flag, passes_with) in cases {
        let plain = lsc_in(&dir, &[&["check", "--each"][..], sources].concat());
        let flagged = lsc_in(&dir, &[&["check", "--each"][..], flag, sources].concat());
        assert_eq!(plain.status.success(), !passes_with, "{flag:?} absent: {}", text(&plain.stderr));
        assert_eq!(flagged.status.success(), *passes_with, "{flag:?}: {}", text(&flagged.stderr));
        // Each of the two programs got the flag.
        let failed = if *passes_with { &plain } else { &flagged };
        let last = format!("2 programs, 0 passed, 2 failed: {}, {}\n", sources[0], sources[1]);
        assert!(text(&failed.stderr).ends_with(&last), "{flag:?}: {}", text(&failed.stderr));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refusals_name_the_flag() {
    let dir = scratch("refusals", &[("a.lsc", PASSES)]);
    for (words, said) in [
        (&["check", "--each", "--each", "a.lsc"][..], "`--each` is given twice"),
        (&["check", "--each", "--jobs", "2", "--jobs", "3", "a.lsc"][..], "`--jobs` is given twice"),
        (&["check", "--each", "a.lsc", "--jobs"][..], "`--jobs` needs a number, such as `--jobs 4`"),
    ] {
        let out = lsc_in(&dir, words);
        assert_eq!(out.status.code(), Some(1), "{words:?}");
        assert!(text(&out.stderr).contains(said), "{words:?}: {}", text(&out.stderr));
    }
    let short = lsc_in(&dir, &["check", "-h"]);
    assert!(short.status.success(), "{}", text(&short.stderr));
    assert!(
        text(&short.stdout).starts_with("usage: lsc check [<flag>...] <source>...\n"),
        "{}",
        text(&short.stdout)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn each_child_logs_its_record_and_the_parent_none_but_a_refusal() {
    let dir = scratch("log", &[("a.lsc", FAILS), ("b.lsc", FAILS)]);
    // lsc makes each log's folder, mode 0700, as it must be for a named
    // log (compiler/lsc2/diag_log.lsc, `diagPrivateDir`).
    let alone = dir.join("alone/log.jsonl");
    lsc_logged(&dir, &alone, &["check", "a.lsc"]);
    lsc_logged(&dir, &alone, &["check", "b.lsc"]);
    let each = dir.join("each/log.jsonl");
    let out = lsc_logged(&dir, &each, &["check", "--each", "a.lsc", "b.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(!records(&alone).is_empty());
    assert_eq!(records(&each).len(), records(&alone).len(), "{:?}", records(&each));
    // The invalid --jobs refusal is logged before dispatch.
    let refused = dir.join("refused/log.jsonl");
    let out = lsc_logged(&dir, &refused, &["check", "--each", "--jobs", "0", "a.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(records(&refused).len(), 1, "{:?}", records(&refused));
    // So is a scratch folder it cannot make, before any child starts.
    let scratchless = dir.join("scratchless/log.jsonl");
    let out = Command::new(lsc_test_compiler::path())
        .args(["check", "--each", "a.lsc"])
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", &scratchless)
        .env("TMPDIR", dir.join("no-such-folder"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("lsc check --each needs a scratch folder"), "{}", text(&out.stderr));
    assert_eq!(records(&scratchless).len(), 1, "{:?}", records(&scratchless));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Once dispatch begins, the parent writes no diagnostics record of its own: a
/// failure logged for the parent's own words (a refusal) is not marked
/// fixed by a passing `--each` of the same sources, whose passing children
/// log nothing of theirs. And help checks nothing: `check --help` beside a
/// failing source leaves its failure unresolved.
#[test]
fn neither_a_passing_batch_nor_help_resolves_a_logged_failure() {
    let dir = scratch("log-resolve", &[("a.lsc", PASSES), ("b.lsc", PASSES), ("broken.lsc", FAILS)]);
    let log = dir.join("log/log.jsonl");
    let out = lsc_logged(&dir, &log, &["check", "--each", "--each", "a.lsc", "b.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    let seeded = records(&log);
    assert_eq!(seeded.len(), 1, "{seeded:?}");
    let out = lsc_logged(&dir, &log, &["check", "--each", "a.lsc", "b.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(records(&log), seeded, "a passing batch wrote a record of the parent's");
    let out = lsc_logged(&dir, &log, &["check", "broken.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    let failed = records(&log);
    assert_eq!(failed.len(), 2, "{failed:?}");
    for words in [
        &["check", "--help", "broken.lsc"][..],
        &["check", "-h", "broken.lsc"],
        &["check", "--each", "--help", "broken.lsc"],
    ] {
        let out = lsc_logged(&dir, &log, words);
        assert!(out.status.success(), "{words:?}: {}", text(&out.stderr));
        assert_eq!(records(&log), failed, "{words:?} wrote a record");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The test compiler copied to `<dir>/bin/lsc`, so that it starts as
/// `lsc`, the name it ships under, behind the front door
/// (compiler/lsc2/front.lsc), where a stand-aside is the user's error.
fn as_lsc(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let lsc = bin.join("lsc");
    std::fs::copy(lsc_test_compiler::path(), &lsc).unwrap();
    lsc
}

/// `program` in `dir` with `args`: behind the front door where `front`
/// holds (the compiler-selection overrides unset), else as lsc2 itself
/// (`LSC_COMPILER=lsc2`, which keeps the front door out).
fn started(program: &Path, dir: &Path, args: &[&str], front: bool) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST");
    if front {
        command.env_remove("LSC_COMPILER");
    } else {
        command.env("LSC_COMPILER", "lsc2");
    }
    command
}

#[test]
fn behind_the_front_door_each_stand_aside_is_an_error_in_its_place() {
    let dir = scratch("front", &[("b.lsc", FAILS)]);
    std::fs::create_dir_all(dir.join("bad")).unwrap();
    std::fs::write(dir.join("bad/main.lsc"), b"fn main[log]():\n  _ <= log.out(\"\xff\")\n").unwrap();
    let lsc = as_lsc(&dir);
    let out = started(&lsc, &dir, &["check", "--each", "bad", "b.lsc"], true).output().unwrap();
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert_eq!(text(&out.stdout), "", "{stderr}");
    let bad = stderr
        .find("error: bad: lsc does not support a source that is not UTF-8 yet\n")
        .unwrap_or_else(|| panic!("{stderr}"));
    let b = stderr.find("b.lsc:2:").unwrap_or_else(|| panic!("{stderr}"));
    assert!(bad < b, "{stderr}");
    assert!(stderr.ends_with("lsc check --each: 2 programs, 0 passed, 2 failed: bad, b.lsc\n"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The tests that watch `check --each`'s children through Linux's /proc:
/// each child waits on a named pipe as its source, which nothing writes
/// until the test does.
#[cfg(target_os = "linux")]
mod children {
    use super::*;
    use std::io::Write;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Child, ExitStatus, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// Timeout for the child-start poll, child-exit poll and FIFO-open
    /// handshake.
    const DEADLINE: Duration = Duration::from_secs(120);

    /// Timeout for each child-exit poll in gone, measured from that call.
    const GONE: Duration = Duration::from_secs(30);

    const SIGKILL: i32 = 9;
    const SIGTERM: i32 = 15;

    /// Linux's 64-bit siginfo_t layout, matching tests/cpu_limit/mod.rs so
    /// the two waitid declarations have compatible signatures under
    /// clashing_extern_declarations. For an ended child, si_status is
    /// `rest[1]`, after si_uid.
    #[repr(C, align(8))]
    #[derive(Default)]
    struct SigInfo {
        signal: i32,
        error: i32,
        code: i32,
        padding: i32,
        pid: i32,
        rest: [i32; 27],
    }

    const _: () = assert!(std::mem::size_of::<SigInfo>() == 128);

    /// struct pollfd, for poll(2) on a process's handle.
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }

    unsafe extern "C" {
        safe fn kill(pid: i32, signum: i32) -> i32;
        fn waitid(idtype: i32, id: u32, info: *mut SigInfo, options: i32) -> i32;
        fn poll(fds: *mut PollFd, count: u64, timeout_ms: i32) -> i32;
        fn syscall(number: std::ffi::c_long, ...) -> std::ffi::c_long;
    }

    /// The `lsc` a test started, in a process group of its own, which its
    /// children join. Started keeps lsc unreaped until cleanup has
    /// signalled its process group, then reaps lsc: `exited` and `wait`
    /// read its end with waitid's WNOWAIT, so while the test checks that
    /// lsc's children are gone, lsc's pid, which is the group's id, names
    /// no other process. On drop, a panic included, it sends SIGKILL to
    /// the group and reaps lsc. Its output goes to files in the test's
    /// folder.
    struct Started {
        child: Child,
        out: PathBuf,
        err: PathBuf,
    }

    impl Started {
        fn pid(&self) -> u32 {
            self.child.id()
        }

        /// `lsc`'s exit status once it has ended, without reaping it: waitid
        /// with P_PID (1), WEXITED (4), WNOHANG (1) and WNOWAIT; None while
        /// it runs.
        fn exited(&self) -> Option<ExitStatus> {
            let mut info = SigInfo::default();
            // SAFETY: waitid writes at most a siginfo_t into `info`, which
            // has its size and alignment.
            let r = unsafe { waitid(1, self.child.id(), &mut info, 4 | 1 | 0x0100_0000) };
            assert_eq!(r, 0, "waitid on lsc: {}", std::io::Error::last_os_error());
            let (code, status) = (info.code, info.rest[1]);
            if info.pid == 0 {
                return None;
            }
            // CLD_EXITED (1), CLD_KILLED (2) or CLD_DUMPED (3), as a wait
            // status.
            Some(ExitStatus::from_raw(match code {
                1 => (status & 0xff) << 8,
                2 => status,
                3 => status | 0x80,
                other => panic!("waitid gave lsc's end as si_code {other}"),
            }))
        }

        /// `lsc`'s exit status, waiting at most `DEADLINE`, still unreaped.
        fn wait(&mut self) -> ExitStatus {
            let start = Instant::now();
            loop {
                if let Some(status) = self.exited() {
                    return status;
                }
                assert!(start.elapsed() < DEADLINE, "lsc did not end in {DEADLINE:?}: {}", self.said());
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        /// What `lsc` wrote so far: standard output, then standard error.
        fn said(&self) -> String {
            let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
            format!("{}{}", read(&self.out), read(&self.err))
        }

        fn stderr(&self) -> String {
            std::fs::read_to_string(&self.err).unwrap_or_default()
        }
    }

    impl Drop for Started {
        fn drop(&mut self) {
            // Nothing reaped lsc yet, so the group's id is still its own.
            if let Ok(group) = i32::try_from(self.child.id()) {
                let _ = kill(-group, SIGKILL);
            }
            let _ = self.child.wait();
        }
    }

    /// A handle on one process (pidfd_open(2)): a signal or a poll through
    /// it reaches that process alone, never one that takes its pid after
    /// its reap.
    struct Handle(std::os::fd::OwnedFd);

    impl Handle {
        /// A handle on `pid` where /proc/<pid>/stat's field `field` after
        /// the name (1, the parent's pid; 2, the process group) is `want`,
        /// else None. The handle comes first, then /proc's check, then a
        /// signal 0 through the handle finds its process not yet reaped; a
        /// pid isn't given out again before its process is reaped, so the
        /// process /proc spoke of was the handle's (tests/compiler_lsc2_run.rs,
        /// `child_handle`).
        fn of(pid: i32, field: usize, want: u32) -> Option<Handle> {
            let flags: std::ffi::c_long = 0;
            // SAFETY: pidfd_open (434) takes a pid and flags 0, and returns
            // a new descriptor or -1.
            let fd = unsafe { syscall(434, std::ffi::c_long::from(pid), flags) };
            let fd = i32::try_from(fd).ok().filter(|fd| *fd >= 0)?;
            // SAFETY: the descriptor is new, and this handle alone owns it.
            let handle = Handle(unsafe { std::os::fd::FromRawFd::from_raw_fd(fd) });
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let got: u32 = stat.rsplit_once(')')?.1.split_whitespace().nth(field)?.parse().ok()?;
            (got == want && handle.signal(0)).then_some(handle)
        }

        /// pidfd_send_signal(2) (424): `signal` to the handle's process;
        /// false once it has been reaped.
        fn signal(&self, signal: i32) -> bool {
            let fd = std::os::fd::AsRawFd::as_raw_fd(&self.0);
            let flags: std::ffi::c_long = 0;
            // SAFETY: pidfd_send_signal takes the descriptor, a signal, no
            // info and flags 0.
            unsafe {
                syscall(
                    424,
                    std::ffi::c_long::from(fd),
                    std::ffi::c_long::from(signal),
                    std::ptr::null::<u8>(),
                    flags,
                ) == 0
            }
        }

        /// Whether the process ended within `timeout`: its handle polls
        /// readable once it has, reaped or not.
        fn ended_within(&self, timeout: Duration) -> bool {
            let mut fds = PollFd { fd: std::os::fd::AsRawFd::as_raw_fd(&self.0), events: 1, revents: 0 };
            let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
            // SAFETY: one pollfd, which `fds` is.
            let r = unsafe { poll(&mut fds, 1, ms) };
            r == 1
        }
    }

    /// The pids of `pid`'s children, from each of its threads.
    fn children(pid: u32) -> Vec<String> {
        let mut out = Vec::new();
        for task in std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten() {
            let listed = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
            out.extend(listed.split_whitespace().map(String::from));
        }
        out
    }

    /// The pids of `pid`'s children that check one of the named pipes: a
    /// command line with `wait` in it and no `--each`, which a child has
    /// between fork and exec.
    fn checking(pid: u32) -> Vec<String> {
        children(pid)
            .into_iter()
            .filter(|kid| {
                let line = text(&std::fs::read(format!("/proc/{kid}/cmdline")).unwrap_or_default());
                line.contains("wait") && !line.contains("--each")
            })
            .collect()
    }

    fn fifo(dir: &Path, name: &str) {
        let made = Command::new("mkfifo").arg(dir.join(name)).status().unwrap();
        assert!(made.success());
    }

    /// `command` started in a process group of its own, its output in
    /// files in `dir`.
    fn spawned(command: &mut Command, dir: &Path) -> Started {
        let out = dir.join("lsc.out");
        let err = dir.join("lsc.err");
        let child = command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap())
            .spawn()
            .unwrap();
        Started { child, out, err }
    }

    /// Waits until `lsc` has `count` children checking, at most
    /// `DEADLINE`, and gives a handle on each (`Handle`), taken while it is
    /// still `lsc`'s child.
    fn until_checking(lsc: &mut Started, count: usize) -> Vec<(String, Handle)> {
        let start = Instant::now();
        loop {
            assert!(lsc.exited().is_none(), "lsc ended first: {}", lsc.said());
            let kids: Vec<(String, Handle)> = checking(lsc.pid())
                .into_iter()
                .filter_map(|kid| Some((kid.clone(), Handle::of(kid.parse().ok()?, 1, lsc.pid())?)))
                .collect();
            if kids.len() >= count {
                return kids;
            }
            let pids: Vec<&String> = kids.iter().map(|(pid, _)| pid).collect();
            assert!(start.elapsed() < DEADLINE, "{count} children never ran at once: {pids:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Fails unless the child `pid`, through its handle, ends within
    /// `GONE`; one that outlived it, the bug the caller looks for, is
    /// killed first, through the same handle, so it does not outlive the
    /// test.
    fn gone(pid: &str, kid: &Handle) {
        if !kid.ended_within(GONE) {
            let _ = kid.signal(SIGKILL);
            panic!("the child {pid} did not finish its exit check within {GONE:?}");
        }
    }

    /// `--each --jobs 2` over three sources that never finish: two children
    /// run at once, never three; then SIGTERM to `program` stops every
    /// child and ends it by the same signal, as `lsc test` does
    /// (tests/lsc_test.rs, `a_stop_signal_reaches_the_running_tests_and_ends_lsc`),
    /// as lsc2 itself and behind the front door (`front`).
    fn two_at_once_then_a_stop_signal(program: &Path, dir: &Path, front: bool) {
        for name in ["wait1.lsc", "wait2.lsc", "wait3.lsc"] {
            fifo(dir, name);
        }
        let words = ["check", "--each", "--jobs", "2", "wait1.lsc", "wait2.lsc", "wait3.lsc"];
        let mut lsc = spawned(&mut started(program, dir, &words, front), dir);
        let kids = until_checking(&mut lsc, 2);
        // The bound: a third never starts while the two wait.
        let held = Instant::now();
        while held.elapsed() < Duration::from_secs(1) {
            let now = checking(lsc.pid());
            assert!(now.len() <= 2, "more than --jobs 2 at once: {now:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        // Send SIGTERM to lsc alone. Started has not reaped it, so its PID
        // cannot name another process.
        assert_eq!(kill(i32::try_from(lsc.pid()).unwrap(), SIGTERM), 0, "SIGTERM did not reach lsc");
        // Still unreaped, so the group's id stays lsc's while the children
        // are checked, and only then does `Started`'s drop signal it.
        let status = lsc.wait();
        assert_eq!(status.signal(), Some(15), "{status:?}: {}", lsc.said());
        for (pid, kid) in &kids {
            gone(pid, kid);
        }
    }

    #[test]
    fn jobs_bound_the_children_and_a_stop_signal_stops_them() {
        let dir = scratch("signal", &[]);
        two_at_once_then_a_stop_signal(Path::new(lsc_test_compiler::path()), &dir, false);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn behind_the_front_door_a_stop_signal_ends_lsc_by_it() {
        let dir = scratch("front-signal", &[]);
        let lsc = as_lsc(&dir);
        two_at_once_then_a_stop_signal(&lsc, &dir, true);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The pipe at `path` opened for writing, which completes only once a
    /// reader has it open: at most `DEADLINE`, in a thread of its own, since
    /// the open itself has no timeout. A thread whose open never completes
    /// ends with the test binary.
    fn writer_once_read(path: &Path) -> std::fs::File {
        let (sent, got) = mpsc::channel();
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = sent.send(std::fs::OpenOptions::new().write(true).open(&path));
        });
        got.recv_timeout(DEADLINE).expect("no reader opened the pipe").unwrap()
    }

    /// The parent's check of a child's identity (run.lsc, `childAckRefusal`): Linux's /proc/self/exe prevents the
    /// executable-replacement race, but changing the acknowledgement while
    /// the child waits on its source exercises the parent's refusal. The
    /// handshake: the child writes its acknowledgement as it starts
    /// (main.lsc, `parentIdentityCheck`), before it opens its source, so
    /// once the test's writer of the pipe opens, which needs the child's
    /// reader, the acknowledgement is complete. The test then changes it,
    /// renames a plain copy of the source over the pipe's name, for any
    /// later read, and only then writes the program into the pipe and
    /// closes it, with no second writer. The child passes, and the parent
    /// fails it.
    #[test]
    fn a_child_whose_acknowledgement_changed_fails() {
        let dir = scratch("ack", &[]);
        let tmp = dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        fifo(&dir, "wait.lsc");
        let mut lsc = spawned(
            started(Path::new(lsc_test_compiler::path()), &dir, &["check", "--each", "wait.lsc"], false)
                .env("TMPDIR", &tmp),
            &dir,
        );
        let mut pipe = writer_once_read(&dir.join("wait.lsc"));
        let ack = std::fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .map(|entry| entry.path().join("0.identity"))
            .find(|path| path.exists())
            .unwrap_or_else(|| panic!("no acknowledgement under {}", tmp.display()));
        let acknowledged = std::fs::read_to_string(&ack).unwrap();
        assert!(!acknowledged.is_empty() && acknowledged != "code another", "{acknowledged:?}");
        std::fs::write(&ack, "code another").unwrap();
        std::fs::write(dir.join("plain.lsc"), PASSES).unwrap();
        std::fs::rename(dir.join("plain.lsc"), dir.join("wait.lsc")).unwrap();
        pipe.write_all(PASSES.as_bytes()).unwrap();
        drop(pipe);
        let status = lsc.wait();
        let stderr = lsc.stderr();
        assert_eq!(status.code(), Some(1), "{}", lsc.said());
        assert!(stderr.contains("error: lsc2 was replaced while it ran"), "{stderr}");
        assert!(stderr.ends_with("1 program, 0 passed, 1 failed: wait.lsc\n"), "{stderr}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `Started`'s own guarantee, which the tests above lean on: once its
    /// process has ended, `wait` gives the status and leaves it unreaped,
    /// so its pid, the group's id, is still its own; a process of the group
    /// that outlived it is reached by the drop's SIGKILL of the group; and
    /// the drop then reaps it. The shell leaves a `sleep` behind in its
    /// group and exits 3.
    #[test]
    fn started_keeps_its_process_unreaped_until_the_drop_kills_the_group() {
        let dir = scratch("unreaped", &[]);
        let mut shell = spawned(Command::new("/bin/sh").args(["-c", "sleep 300 & echo $!; exit 3"]), &dir);
        let status = shell.wait();
        assert_eq!(status.code(), Some(3), "{status:?}: {}", shell.said());
        let pid = shell.pid();
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let state = stat.rsplit_once(')').unwrap().1.split_whitespace().next();
        assert_eq!(state, Some("Z"), "not left a zombie: {stat}");
        assert_eq!(shell.exited().and_then(|again| again.code()), Some(3), "a second look reaped it");
        let said = shell.said();
        let left: i32 = said.trim().parse().unwrap_or_else(|_| panic!("no pid of sleep: {said:?}"));
        // The sleep is in the shell's group. Keeping the shell unreaped
        // reserves its PID through cleanup, even if sleep exits before the
        // group signal.
        let sleep = Handle::of(left, 2, pid).unwrap_or_else(|| panic!("sleep {left} is not in group {pid}"));
        assert!(!sleep.ended_within(Duration::from_millis(100)), "sleep {left} ended by itself");
        drop(shell);
        if !sleep.ended_within(GONE) {
            // Killed through its own handle first, so a missed group kill,
            // the failure this looks for, leaves no sleep behind.
            let _ = sleep.signal(SIGKILL);
            let _ = sleep.ended_within(GONE);
            panic!("the drop's SIGKILL of the group missed sleep {left}");
        }
        let mut info = SigInfo::default();
        // SAFETY: waitid writes at most a siginfo_t into `info`, which has
        // its size and alignment.
        let r = unsafe { waitid(1, pid, &mut info, 4 | 1 | 0x0100_0000) };
        let error = std::io::Error::last_os_error();
        assert_eq!(
            (r, error.raw_os_error()),
            (-1, Some(10)),
            "the drop left {pid} unreaped (ECHILD expected)"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
