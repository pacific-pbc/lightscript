//! lsc's checker, the project plan's N7. `lsc --check <file>`
//! models a dev build, `lsc check --dev <file>`, where `print` is allowed. It
//! prints `<file>: passes`, or fails with its error lines, each
//! `<file>:<line>:<column>: error: <message>`, one for each bounds and
//! overflow proof error, with `CompileError: ` before the
//! first, or, on a form it does not hold yet, prints `<file>: stands aside:
//! <form>` and gives no verdict. The tests here hold its verdicts to fixed
//! ones: on module directories with links or unreadable files, on the
//! must-use check's paths, on the hidden modules, the `lsc` library and
//! packages, and on how its time grows with the program.
//!
//! Its comparison of every committed `.lsc` file's check with `lsc check
//! --dev`'s, held to a list of the files where they differed, and its
//! other comparisons with the Rust lsc went with the Rust lsc's sources;
//! the list went in a later step of that removal.
//!
//! lsc carries compiler/lsc/carried/ed25519.lsc and the `lsc` library, lib/, in its binary.
//! lsc2 reads them from its home, the checkout its executable sits in
//! (compiler/lsc/home.lsc), or else from the working directory, and uses a
//! file only where its sha256 is the one in `CARRIED`, which this test holds
//! to the files. The tests of the working directory run a copy of lsc
//! outside any checkout (`lsc_outside_any_checkout`), and the tests of the
//! home a copy in a home made for them (`lsc_in_a_made_home`), so where the
//! cargo target directory sits changes no result.

#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::os::raw::c_long;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::Duration;

use shared_lsc::cpu_limit::{CheckedOutput, CheckedStatus};
use shared_lsc::{cpu_limit, lsc_stage_2, lsc_unbound};

/// The table of the files lsc carries that lsc2 reads from the working
/// directory, with the sha256 of each, which lsc2 holds such a file to.
/// Its index lives at `CARRIED` and its per-package hash shards live under
/// `CARRIED_SHARDS`.
const CARRIED: &str = "compiler/lsc/carried.lsc";
const CARRIED_SHARDS: &str = "compiler/lsc/carried_shards";

/// How much CPU time one check of one file may take, unless `SLOW_FILES`
/// gives it more, on a quiet box: a loaded one stretches it, up to 5 times
/// (`cpu_stretch`).
const FILE_LIMIT: Duration = Duration::from_secs(20);

/// The files whose check may take more CPU time than `FILE_LIMIT`:
/// each path, relative to the repository, with its own limit in seconds and
/// the issue that tracks making its check fast enough to leave this list.
/// A loaded box stretches each limit as it does `FILE_LIMIT`
/// (`cpu_stretch`).
///
/// It is empty. The ReadyGo UI's screen module, the whole trip timeline
/// screen (about 30,000 lines), had 60 s: on a loaded CI host on Nov 9
/// its check took 20.3 and 20.8 s in `lsc check --dev` and 21.2 and 24.8 s
/// in `lsc --check`, before n7 stretched its limits by load. After
/// three fixes, on a CI host at a load of half a thread
/// per core, they take 3.2 to 3.4 s and 3.2 to 3.7 s, a sixth of
/// `FILE_LIMIT`.
const SLOW_FILES: &[(&str, u64, &str)] = &[];

/// The CPU time one check of `path` may take: `SLOW_FILES`'s limit for a
/// file it lists, else `FILE_LIMIT`.
fn file_limit(path: &str) -> Duration {
    SLOW_FILES
        .iter()
        .find(|(slow, _, _)| *slow == path)
        .map_or(FILE_LIMIT, |(_, seconds, _)| Duration::from_secs(*seconds))
}

/// A check that took over half its limit names itself on stderr. The test
/// harness keeps a passing test's stderr, so the lines show in a failing
/// run's output, beside the file that went over, and in any run with
/// `--nocapture` (`--no-capture` under nextest): files growing towards
/// their limit show there before they fail.
fn note_if_slow(what: &str, took: Duration, limit: Duration) {
    if took > limit / 2 {
        eprintln!("slow: {what} took {took:.1?} of CPU time, over half its {limit:?} limit");
    }
}

/// How many times its CPU limit a command may take by the clock before it is
/// killed: a loaded box gives a command less of a CPU, and a hung one uses
/// none. The clock is tests/cpu_limit/'s `Backstop`, which a loaded box
/// stretches.
const WALL_FACTOR: u32 = 10;

/// How much a loaded box stretches a check's CPU limit, for each runnable
/// thread per core (`cpu_stretch`). A loaded box stretches the CPU time of
/// the same work, not only its clock time: a thread shares its core with
/// the core's other hardware thread, the cores run at their all-core
/// clock, and the other threads take the caches. On Nov 9 2026 the n7
/// runs of one PR on a CI host took 3.4 and 4.6 times the CPU time a quieter
/// 96-core CI host took on the ReadyGo UI's screen module (then in `SLOW_FILES`), and
/// n7 for one PR failed at 14:00Z on a 48-core build host, which the host scheduler then counted 16
/// cores over full: 44 unrelated CI and team tooling files took 20 to
/// 48 s of CPU against `FILE_LIMIT`'s 20 s, files that passed on that host that
/// morning. The PR was merged past n7 with `--skip-n7`.
const CPU_STRETCH_PER_LOAD: f64 = 4.0;

/// The most a loaded box stretches a check's CPU limit: past the 4.6 times
/// seen on a loaded CI host. A check that takes more than this many times
/// its limit fails on any box.
const CPU_STRETCH_MAX: f64 = 5.0;

/// How many times its limit a check may take in CPU time at a mean load of
/// `load_per_core` runnable threads per core over its run
/// (`cpu_limit::Backstop::mean_load_per_core`): `CPU_STRETCH_PER_LOAD`
/// times the load, at least 1 and at most `CPU_STRETCH_MAX`. A box at a
/// quarter of a thread per core or less, such as the quiet CI host above
/// (load 11 to 19 on 96 cores), gives the limit itself; a box with every
/// core busy (one per core) 4 times it, and one at 1.25 per core or more 5
/// times. A check that hangs is still stopped by the clock (`WALL_FACTOR`),
/// whatever the load. It stretches the CPU limit of every command `capped`
/// runs here, the probes' builds and programs too, not only the checks.
/// The load counts n7's own workers too: 16 of them on a 48-core box are a
/// third of a thread per core, which stretches the limit 1.33 times.
fn cpu_stretch(load_per_core: f64) -> f64 {
    if load_per_core.is_nan() {
        return 1.0;
    }
    (load_per_core * CPU_STRETCH_PER_LOAD).clamp(1.0, CPU_STRETCH_MAX)
}

/// The CPU time a check whose limit is `limit` may take at a mean load of
/// `load_per_core` (`cpu_stretch`), in whole milliseconds.
fn cpu_allowance(limit: Duration, load_per_core: f64) -> Duration {
    Duration::from_millis(limit.mul_f64(cpu_stretch(load_per_core)).as_millis() as u64)
}

/// Why `what`, which took `took` of CPU time, is over its `limit` at a mean
/// load of `load_per_core` (`cpu_allowance`), or `None` when it is within
/// it. The reason starts `<what> took <time> of CPU time, over <time>`,
/// which `cpu_limit::ran_out_of_time` reads as a run out of CPU time (the
/// deleted merge queue's n7only.lsc also read it, as a run over n7's time
/// limit, `n7OverTime`).
fn over_cpu_limit(what: &str, took: Duration, limit: Duration, load_per_core: f64) -> Option<String> {
    let allowed = cpu_allowance(limit, load_per_core);
    (took > allowed).then(|| {
        format!(
            "{what} took {took:?} of CPU time, over {allowed:?} ({limit:?} times {:.2}, at a mean load of {load_per_core:.2} per core)",
            cpu_stretch(load_per_core)
        )
    })
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Runs `command` with no stdin, in the repository unless it names its own
/// directory. It fails if the command takes more than `limit` of CPU time,
/// user plus system, as the box's load over its run stretches that
/// (`cpu_allowance`), or more than `WALL_FACTOR` times `limit` by the
/// clock. A wall-clock limit alone failed on a loaded box, where the tests
/// that run beside a check slow it down; they do not count
/// against its CPU time, but they stretch it (`CPU_STRETCH_PER_LOAD`).
fn within_limit(command: &mut Command, limit: Duration, what: &str) -> Result<Output, String> {
    timed(command, limit, what).map(|(output, _)| output)
}

/// `within_limit`, with the CPU time the command took.
fn timed(command: &mut Command, limit: Duration, what: &str) -> Result<(Output, Duration), String> {
    capped(command, limit, None, what)
}

/// `step` run again while it fails with ETXTBSY (os error 26), up to 50 times
/// 20 ms apart, as `retry_busy` in tests/script_mode.rs does. On Linux a
/// program just written, such as a copy of lsc or a program lsc built, is
/// busy while a child that another test thread forked still holds the
/// writing descriptor, until that child's own exec closes it. macOS has no
/// such error.
fn retry_busy<T>(what: &str, mut step: impl FnMut() -> std::io::Result<T>) -> T {
    for _ in 0..50 {
        match step() {
            Ok(value) => return value,
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => panic!("{what}: {error}"),
        }
    }
    panic!("{what} stayed busy");
}

/// `timed`, and with `memory`, a cap in bytes on the command's resident
/// memory: the test reads it from /proc every 10 ms, and kills the command
/// past the cap. It caps resident memory rather than `RLIMIT_AS`, which
/// counts address space, and under which lsc refused to start until its
/// stages lost their heap budget (runtime/heap.lsc, `init`). The
/// peak that wait4 gives is held to the same cap once the command ends. On
/// Linux that peak includes the memory the child held before exec, which is
/// the test process's own; so it bounds the larger of the two peaks, and the
/// 10 ms poll is what measures lsc alone.
/// /proc and that peak in KiB are Linux's.
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn capped(
    command: &mut Command,
    limit: Duration,
    memory: Option<u64>,
    what: &str,
) -> Result<(Output, Duration), String> {
    if command.get_current_dir().is_none() {
        command.current_dir(root());
    }
    let mut child = retry_busy(what, || {
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
    });
    // Drain both pipes while waiting, so a child that fills one does not
    // block and look like a timeout.
    let drain = |mut pipe: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let mut backstop = cpu_limit::Backstop::new(limit * WALL_FACTOR);
    // wait4 reaps the child and gives its own CPU time, as in tests/m26.rs.
    // The pointers are aligned, initialized, and valid for the entire call.
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    loop {
        let reaped = unsafe { wait4(pid, &mut status, WNOHANG, &mut usage) };
        if reaped == pid {
            break;
        }
        assert_eq!(reaped, 0, "wait4 for {what}");
        if backstop.passed() {
            child.kill().ok();
            unsafe { wait4(pid, &mut status, 0, &mut usage) };
            return Err(format!("{what} {}", backstop.report()));
        }
        if let Some(memory) = memory
            && let Some(resident) = resident(pid)
            && resident > memory
        {
            child.kill().ok();
            unsafe { wait4(pid, &mut status, 0, &mut usage) };
            let time = seconds(&usage.user) + seconds(&usage.system);
            return Err(format!("{what} held {resident} bytes, over {memory}, after {time:?} of CPU time"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let time = seconds(&usage.user) + seconds(&usage.system);
    if let Some(why) = over_cpu_limit(what, time, limit, backstop.mean_load_per_core()) {
        return Err(why);
    }
    // ru_maxrss, the first field after the times, in KiB.
    let peak = usage.other_fields[0] as u64 * 1024;
    if let Some(memory) = memory
        && peak > memory
    {
        return Err(format!("{what} held {peak} bytes at its peak, over {memory}"));
    }
    let output = Output {
        status: ExitStatus::from_raw(status),
        stdout: stdout.join().unwrap(),
        stderr: stderr.join().unwrap(),
    };
    Ok((output, time))
}

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: c_long,
    #[cfg(target_os = "macos")]
    microseconds: i32,
    #[cfg(not(target_os = "macos"))]
    microseconds: c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [c_long; 14],
}

/// wait4's option to return at once when the child is still running, on
/// Linux and macOS.
const WNOHANG: i32 = 1;

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

fn seconds(time: &Timeval) -> Duration {
    Duration::from_secs(time.seconds as u64) + Duration::from_micros(time.microseconds as u64)
}

/// The resident memory of process `pid` in bytes, from the `VmRSS` line of
/// /proc/<pid>/status: `None` off Linux, or once the process has ended.
fn resident(pid: i32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kib * 1024)
}

/// The lines of `stderr` with an error, joined by newlines, without lsc2's
/// `CompileError: `: lsc prints one for each bounds and overflow proof error
/// it finds, and the model reads every one.
fn error_lines(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.contains(": error: "))
        .map(|line| line.strip_prefix("CompileError: ").unwrap_or(line))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// What `lsc --check` says of a file.
enum Verdict {
    Passes,
    StandsAside(String),
    Rejects(String),
    /// No verdict lsc gives on purpose: a crash, or output in no known form.
    Broken(String),
}

fn lsc_verdict(path: &str) -> Verdict {
    lsc_verdict_in(&root(), path)
}

/// What `lsc --check` says of `path`, run in `directory`.
fn lsc_verdict_in(directory: &Path, path: &str) -> Verdict {
    lsc_verdict_of(lsc_unbound(), directory, path)
}

/// A copy of lsc at `place`, made once per `place` and test process.
fn lsc_copy(place: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let copy = place.join("lsc-copy");
    if !copy.exists() {
        std::fs::create_dir_all(place).unwrap();
        let partial = place.join(format!("lsc.{}.partial", std::process::id()));
        std::fs::copy(lsc_unbound(), &partial).unwrap();
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(&partial, &copy).unwrap();
    }
    copy
}

/// The directory in the system's temporary directory where the test
/// `test` keeps its copies of lsc; it removes it when done.
fn lsc_copies(test: &str) -> PathBuf {
    // The shared build's name holds its key, so a copy left by a killed
    // run whose process id this one reuses is a copy of this same lsc.
    let build = lsc_unbound().file_name().unwrap().to_string_lossy().into_owned();
    std::env::temp_dir().join(format!("lsc-n7-{test}-{}-{build}", std::process::id()))
}

/// A copy of lsc2 in `lsc_copies(test)`, outside any checkout, so it has
/// no home and reads lsc's files from the working directory
/// (compiler/lsc/home.lsc).
fn lsc_outside_any_checkout(test: &str) -> PathBuf {
    let place = lsc_copies(test).join("outside");
    let copy = lsc_copy(&place);
    assert!(
        !place.ancestors().any(|dir| dir.join("runtime/strings.lsc").exists()),
        "{} sits in a checkout",
        place.display()
    );
    copy
}

/// A copy of lsc2 at `<home>/bin/lsc`, where `<home>` is made in
/// `lsc_copies(test)` with links to this checkout's lib/, runtime/
/// and compiler/: lsc2 finds that home above its executable and reads lsc's
/// files there, whatever the working directory (compiler/lsc/home.lsc).
fn lsc_in_a_made_home(test: &str) -> PathBuf {
    let home = lsc_copies(test).join("home");
    for part in ["lib", "runtime", "compiler"] {
        let link = home.join(part);
        if !link.exists() {
            std::fs::create_dir_all(&home).unwrap();
            std::os::unix::fs::symlink(root().join(part), &link).unwrap();
        }
    }
    lsc_copy(&home.join("bin"))
}

/// What the lsc at `binary` says of `path` with `--check`, run in
/// `directory`.
fn lsc_verdict_of(binary: &Path, directory: &Path, path: &str) -> Verdict {
    let what = format!("lsc --check {path}");
    let limit = file_limit(path);
    let output = timed(Command::new(binary).current_dir(directory).arg("--check").arg(path), limit, &what);
    let output = match output {
        Ok((output, took)) => {
            note_if_slow(&what, took, limit);
            output
        }
        Err(why) => return Verdict::Broken(why),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next().unwrap_or("");
    if output.status.success() {
        if first == format!("{path}: passes") {
            return Verdict::Passes;
        }
        if let Some(form) = first.strip_prefix(&format!("{path}: stands aside: ")) {
            return Verdict::StandsAside(form.to_string());
        }
    } else if let Some(error) = error_lines(&output.stderr) {
        return Verdict::Rejects(error);
    }
    Verdict::Broken(format!(
        "exit status {:?}\n{stdout}{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    ))
}

/// A module directory with links in it, which git does not keep. lsc reads
/// a file once by its device and inode after links are followed, and takes
/// an entry only where that is a file (src/sources.rs). A file named twice
/// is lsc's error line, in lsc2 too. Where lsc refuses a file that
/// is not UTF-8, its message is no error line, and lsc stands aside. A
/// link to a directory, or to nothing, is no source for either. A
/// dependency's linked file and linked module folder are followed, a FIFO
/// named `x.lsc` is no source, and a name that is not UTF-8 stands aside.
/// Each case runs with the loader's held folders (`LSC_LOAD_DIRS`,
/// modules.lsc's `moduleFilesHeld`) on and off, which must say the same.
#[test]
fn lsc_reads_a_module_directory_as_lsc_does() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("links-{}", std::process::id()));
    // A run with the same pid finds no tree from an earlier one.
    let _ = std::fs::remove_dir_all(&directory);
    let fa = b"pub fn fa() -> int:\n  1\n".as_slice();
    let geo = b"import geo\n\nfn main():\n  print(geo.fa())\n".as_slice();
    let both = b"import geo\nimport shape\n\nfn main():\n  print(geo.fa())\n  print(shape.fb())\n".as_slice();
    let fb = b"pub fn fb() -> int:\n  2\n".as_slice();
    // Each case: its name, its files, its links (path, target, hard), and
    // lsc's line on stdout.
    type Case<'a> = (&'a str, Vec<(&'a str, &'a [u8])>, Vec<(&'a str, &'a str, bool)>, &'a str);
    let dep_main = b"import m\nimport m/sub\n\nfn main():\n  print(m.fa())\n  print(sub.fs())\n".as_slice();
    let deps = b"[Dep(name: \"m\", path: \"lib\")]\n".as_slice();
    let fs_text = b"pub fn fs() -> int:\n  3\n".as_slice();
    let cases: [Case; 11] = [
        (
            "symbolic",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            vec![("geo/b.lsc", "a.lsc", false)],
            "error: `geo/b.lsc` is a symbolic link to `a.lsc`, and lsc reads only a package's own files: put the file itself in the package",
        ),
        (
            "hard",
            vec![("main.lsc", both), ("geo/a.lsc", fa), ("shape/s.lsc", fb)],
            vec![("geo/t.lsc", "shape/s.lsc", true)],
            "error: `shape/s.lsc` is named twice",
        ),
        (
            "directory",
            vec![("main.lsc", geo), ("geo/a.lsc", fa), ("other/o.lsc", fb)],
            vec![("geo/y.lsc", "../other", false)],
            "error: `geo/y.lsc` is a symbolic link to `../other`, and lsc reads only a package's own files: put the file itself in the package",
        ),
        (
            "dangling",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            vec![("geo/z.lsc", "nowhere.lsc", false)],
            "error: `geo/z.lsc` is a symbolic link to `nowhere.lsc`, and lsc reads only a package's own files: put the file itself in the package",
        ),
        (
            "folder",
            vec![("main.lsc", geo), ("other/a.lsc", fa)],
            vec![("geo", "other", false)],
            "error: `geo` is a symbolic link to `other`, and lsc reads only a package's own files: put the folder itself in the package, or make it a dependency",
        ),
        (
            "utf8",
            vec![("main.lsc", geo), ("geo/a.lsc", b"pub fn fa() -> int:\n  1 // \xff\n".as_slice())],
            vec![],
            "main.lsc: stands aside: a source that is not UTF-8",
        ),
        (
            // A link in the program's own module to a file outside it.
            "outside",
            vec![("main.lsc", geo), ("geo/a.lsc", fa), ("../outside-of-it/x.lsc", fb)],
            vec![("geo/x.lsc", "../../outside-of-it/x.lsc", false)],
            "error: `geo/x.lsc` is a symbolic link to `../../outside-of-it/x.lsc`, and lsc reads only a package's own files: put the file itself in the package",
        ),
        (
            // A folder dependency's linked file and linked module folder,
            // which lsc follows.
            "dependency",
            vec![
                ("main.lsc", dep_main),
                ("deps.lsc", deps),
                ("lib/a.lsc", fa),
                ("elsewhere/b.lsc", fb),
                ("elsewhere-sub/s.lsc", fs_text),
            ],
            vec![("lib/b.lsc", "../elsewhere/b.lsc", false), ("lib/sub", "../elsewhere-sub", false)],
            "main.lsc: passes",
        ),
        (
            // A FIFO named like a source (made below), which is no file.
            "fifo",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            vec![],
            "main.lsc: passes",
        ),
        (
            // A source whose name is not UTF-8 (made below).
            "name",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            vec![],
            "main.lsc: stands aside: a file name with U+FFFD, which may stand for bytes that are not UTF-8",
        ),
        (
            // A hard link to a file of the same module, which the load
            // reads through its held folder.
            "hard-within",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            vec![("geo/b.lsc", "geo/a.lsc", true)],
            "error: `geo/b.lsc` is named twice",
        ),
    ];
    for (case, files, links, expected_says) in cases {
        let project = directory.join(case);
        for (path, text) in files {
            std::fs::create_dir_all(project.join(path).parent().unwrap()).unwrap();
            std::fs::write(project.join(path), text).unwrap();
        }
        for (path, target, hard) in links {
            if hard {
                std::fs::hard_link(project.join(target), project.join(path)).unwrap();
            } else {
                std::os::unix::fs::symlink(target, project.join(path)).unwrap();
            }
        }
        if case == "fifo" {
            let made = Command::new("mkfifo").arg(project.join("geo/f.lsc")).checked_status();
            assert!(made.success(), "mkfifo");
        }
        if case == "name" {
            use std::os::unix::ffi::OsStrExt;
            let name = std::ffi::OsStr::from_bytes(b"b\xff.lsc");
            std::fs::write(project.join("geo").join(name), fb).unwrap();
        }
        for mode in ["on", "off"] {
            let lsc_unbound = within_limit(
                Command::new(lsc_unbound())
                    .current_dir(&project)
                    .env("LSC_LOAD_DIRS", mode)
                    .args(["--check", "main.lsc"]),
                FILE_LIMIT,
                "lsc",
            )
            .unwrap();
            let stdout = String::from_utf8_lossy(&lsc_unbound.stdout);
            // A refusal is lsc's own line, on standard error.
            let refusal = String::from_utf8_lossy(&lsc_unbound.stderr);
            let said = stdout.lines().next().or_else(|| {
                refusal.lines().next().map(|line| line.strip_prefix("CompileError: ").unwrap_or(line))
            });
            assert_eq!(
                said,
                Some(expected_says),
                "{case}, LSC_LOAD_DIRS={mode}: lsc_unbound says {stdout}{refusal}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// A build holds its output against every file it read (driver.lsc,
/// `overwrittenSource`), and takes a module file's identity from what the
/// loader's held folder found of it (`Loaded.facts`; `LSC_LOAD_DIRS`) in
/// place of asking the file system again. An output that is a hard link or a
/// symbolic link to a module file is refused with the same line, a miss and
/// then a hit, with the held folders on and off, and the same program is
/// built either way.
#[test]
fn lsc_never_writes_over_a_source_held_or_by_path() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("over-{}", std::process::id()));
    // A run with the same pid finds no tree from an earlier one.
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("geo")).unwrap();
    let main = "import geo\n\nfn main[log]():\n  log(f'${geo.fa()}')\n";
    let fa = "pub fn fa() -> int:\n  1\n";
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::write(directory.join("geo/a.lsc"), fa).unwrap();
    std::fs::hard_link(directory.join("geo/a.lsc"), directory.join("hard")).unwrap();
    std::os::unix::fs::symlink("geo/a.lsc", directory.join("soft")).unwrap();
    let mut built: Vec<Vec<u8>> = Vec::new();
    for mode in ["on", "off"] {
        // The first build misses, the second hits.
        for round in ["miss", "hit"] {
            for (out, over) in [("out", false), ("hard", true), ("soft", true)] {
                let got = within_limit(
                    Command::new(lsc_unbound())
                        .current_dir(&directory)
                        .env("LSC_LOAD_DIRS", mode)
                        .env("XDG_CACHE_HOME", directory.join(format!("cache-{mode}")))
                        .args(["build", "main.lsc", "-o", out]),
                    FILE_LIMIT,
                    "lsc",
                )
                .unwrap();
                let said = String::from_utf8_lossy(&got.stderr).into_owned();
                let what = format!("{mode}, {round}, -o {out}: {said}");
                if over {
                    assert_eq!(got.status.code(), Some(1), "{what}");
                    assert!(
                        said.ends_with("building geo/a.lsc would overwrite it; pass `-o <out>`\n"),
                        "{what}"
                    );
                } else {
                    assert!(got.status.success(), "{what}");
                    if round == "hit" {
                        built.push(std::fs::read(directory.join(out)).unwrap());
                    }
                }
            }
        }
    }
    // The program is the same bytes either way, and no source was written.
    assert_eq!(built.len(), 2);
    assert!(built[0] == built[1], "the held and by-path builds differ");
    assert_eq!(std::fs::read_to_string(directory.join("geo/a.lsc")).unwrap(), fa);
    let _ = std::fs::remove_dir_all(&directory);
}

/// lsc refused a source it could not read, or a module directory it could
/// not list, with the system's reason; fs.readTextStrict and fs.list give
/// one message for every failure, so lsc stands aside there.
/// Where the files stay readable
/// after `chmod 000`, as they do for root, the test has nothing to check.
#[test]
fn lsc_stands_aside_at_a_source_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("unreadable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let geo = "import geo\n\nfn main():\n  print(geo.fa())\n";
    let fa = "pub fn fa() -> int:\n  1\n";
    // Each case: its files, the path it makes unreadable, and lsc's line.
    let cases = [
        (
            "root",
            vec![("main.lsc", "fn main(): pass\n")],
            "main.lsc",
            "main.lsc: stands aside: a source that lsc cannot read",
        ),
        (
            "module-file",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            "geo/a.lsc",
            "main.lsc: stands aside: a source that lsc cannot read",
        ),
        (
            "module-directory",
            vec![("main.lsc", geo), ("geo/a.lsc", fa)],
            "geo",
            "main.lsc: stands aside: a module directory that lsc cannot list",
        ),
    ];
    for (case, files, locked, expected_says) in cases {
        let project = directory.join(case);
        for (path, text) in files {
            std::fs::create_dir_all(project.join(path).parent().unwrap()).unwrap();
            std::fs::write(project.join(path), text).unwrap();
        }
        let locked = project.join(locked);
        let mode = std::fs::metadata(&locked).unwrap().permissions().mode();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let readable =
            if locked.is_dir() { std::fs::read_dir(&locked).is_ok() } else { std::fs::read(&locked).is_ok() };
        let lsc_unbound = within_limit(
            Command::new(lsc_unbound()).current_dir(&project).args(["--check", "main.lsc"]),
            FILE_LIMIT,
            "lsc",
        )
        .unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
        if readable {
            eprintln!("{case}: skipped: the file stays readable after chmod 000");
            continue;
        }
        let stdout = String::from_utf8_lossy(&lsc_unbound.stdout);
        assert_eq!(stdout.lines().next(), Some(expected_says), "{case}: lsc_unbound says {stdout}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// A loaded box stretches a check's CPU limit by its mean load per core
/// (`cpu_stretch`): the checks that failed n7 on an overloaded build host
/// at 14:00Z on Nov 9 2026, 20 to 48 s of CPU each, pass there, while a
/// quiet box keeps `FILE_LIMIT` and a check that takes more than
/// `CPU_STRETCH_MAX` times its limit fails on any box.
#[test]
fn a_loaded_box_stretches_the_cpu_limit() {
    let what = "lsc check --dev tools/app/core/lookup.lsc";
    let starts = |why: &str, took: &str, allowed: &str| {
        let head = format!("{what} took {took} of CPU time, over {allowed} (");
        assert!(why.starts_with(&head), "{why:?} does not start {head:?}");
    };
    // A quiet box: a CI host at load 19 on its 96 cores.
    let quiet = 19.0 / 96.0;
    assert_eq!(cpu_allowance(FILE_LIMIT, quiet), FILE_LIMIT);
    assert_eq!(over_cpu_limit(what, Duration::from_secs(19), FILE_LIMIT, quiet), None);
    let why =
        over_cpu_limit(what, Duration::from_millis(20_500), FILE_LIMIT, quiet).expect("over on a quiet box");
    starts(&why, "20.5s", "20s");
    // The build host for that PR: the host scheduler counted it 16 cores over its 48, a load of
    // 64 at least.
    let overloaded = 64.0 / 48.0;
    assert_eq!(cpu_allowance(FILE_LIMIT, overloaded), Duration::from_secs(100));
    for took in [20, 33, 48] {
        assert_eq!(over_cpu_limit(what, Duration::from_secs(took), FILE_LIMIT, overloaded), None, "{took} s");
    }
    // Half the cores busy, then every core.
    assert_eq!(cpu_allowance(FILE_LIMIT, 0.5), Duration::from_secs(40));
    assert_eq!(cpu_allowance(FILE_LIMIT, 1.0), Duration::from_secs(80));
    let why = over_cpu_limit(what, Duration::from_secs(81), FILE_LIMIT, 1.0).expect("over at one per core");
    starts(&why, "81s", "80s");
    // However loaded the box, a check that takes over 5 times its limit
    // fails.
    for load in [1.25, 4.0, 1000.0, f64::INFINITY] {
        assert_eq!(cpu_allowance(FILE_LIMIT, load), FILE_LIMIT * 5, "at {load} per core");
        let why =
            over_cpu_limit(what, Duration::from_millis(100_001), FILE_LIMIT, load).expect("over 5 times");
        starts(&why, "100.001s", "100s");
    }
    // A reading that is no load gives the limit itself.
    assert_eq!(cpu_allowance(FILE_LIMIT, f64::NAN), FILE_LIMIT);
    assert_eq!(cpu_allowance(FILE_LIMIT, -1.0), FILE_LIMIT);
    // `SLOW_FILES`' limits stretch in the same way, and a file it does not
    // list stretches `FILE_LIMIT`.
    for &(path, seconds, _) in SLOW_FILES {
        assert_eq!(cpu_allowance(file_limit(path), 1.0), Duration::from_secs(seconds * 4), "{path}");
    }
    assert_eq!(cpu_allowance(file_limit("main.lsc"), 1.0), Duration::from_secs(80));
    // The backstop that `capped` reads the mean load from reads one at once.
    let mean = cpu_limit::Backstop::new(FILE_LIMIT).mean_load_per_core();
    assert!(mean.is_finite() && mean >= 0.0, "the mean load per core read {mean}");
}

/// Each probe in lsc's checker, such as the one that types a
/// method call's receiver, copied the typer's `types` and `ranges`, maps of
/// the whole program. So `--check` time grew with the square of the program:
/// on a build host, 1,000 functions of one `xs.length()` call each took 1.1 s of CPU
/// time, and 4,000 took 11.4 s. A probe now reads those maps as layers under
/// its own (typer.lsc, `probeCopy`): 0.29 s and 1.3 s. This test holds four
/// times the program to under seven times the CPU time; linear growth gives
/// four, and the old growth ten.
///
/// CPU time also grows when other processes share the cores and their caches.
/// One timing of each size failed CI on four PRs on Oct 13 that main
/// passed: 1,000 functions took 0.26 to 0.29 s, and 4,000 took 2.1 to 4.9 s.
/// So the test timed the two sizes in turn, up to three
/// times each, and compared the least time of each. But the least of the
/// short check could come from a quiet moment and the least of the long one
/// from loaded ones: in CI on Nov 6, 1,000 functions took 99 ms, then 181
/// and 185 ms, and 4,000 took 988, 882 and 889 ms, so the least of each
/// were 8.9 times apart, where two of the pairs were 4.9 and 4.8 times (on
/// Nov 5: 7.9 times, and pairs of 5.7 and 5.4). So it times `PAIRS`
/// pairs, the two sizes of each one after the other under about the same
/// load, and holds the median pair under seven times: a linear checker
/// fails only if three of the five pairs reach seven times, and a quadratic
/// one passes only if three stay under it, so it stops once three agree. On
/// a quiet build host (Nov 6), the two took 0.12 and 0.55 s, 4.5 times; with 64
/// busy loops on their 4 CPUs, 4.9 times, though each took 15 times as
/// long by the clock. lsc rebuilt with the old copying probe (`probeCopy`
/// keeping the whole `types` and `ranges`) gave pairs of 7.6 to 8.4 times,
/// quiet and loaded.
#[test]
fn lsc_checks_method_calls_in_time_linear_in_the_program() {
    let directory = std::env::temp_dir().join(format!("lsc-n7-calls-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let program = |count: usize| {
        let mut source = String::new();
        for k in 1..=count {
            source.push_str(&format!("fn f{k}(xs: List<int>) -> int:\n  xs.length()\n"));
        }
        source.push_str("fn main[log]():\n  print(f1([1]))\n");
        let path = directory.join(format!("calls-{count}.lsc"));
        std::fs::write(&path, source).unwrap();
        path
    };
    let (median, times) = median_check_ratio(lsc_unbound(), &program(1000), &program(4000));
    std::fs::remove_dir_all(&directory).ok();
    eprintln!("4,000 functions against 1,000: {median:.1} times in the median pair; each pair: {times:?}");
    assert!(
        median < 7.0,
        "4,000 functions took {median:.1} times the CPU time of 1,000 in the median pair, not under 7; each pair: {times:?}"
    );
}

/// `large`'s CPU time over `small`'s in `compiler --check`, in the median
/// of up to five pairs, the two checks of a pair one after the other under
/// about the same load, timed only until a majority of the pairs is on one
/// side of seven times
/// (`lsc_checks_method_calls_in_time_linear_in_the_program`); and each
/// pair's times.
fn median_check_ratio(compiler: &Path, small: &Path, large: &Path) -> (f64, Vec<(Duration, Duration)>) {
    const PAIRS: usize = 5;
    let time = |path: &Path| {
        let what = format!("{} --check of {}", compiler.display(), path.display());
        let (output, took) = timed(Command::new(compiler).arg("--check").arg(path), FILE_LIMIT, &what)
            .unwrap_or_else(|why| panic!("{why}"));
        assert!(output.status.success(), "{what}: {}", String::from_utf8_lossy(&output.stderr));
        took
    };
    let ratio = |(small, large): (Duration, Duration)| {
        large.as_secs_f64() / small.max(Duration::from_millis(1)).as_secs_f64()
    };
    let mut times = Vec::new();
    while times.iter().filter(|&&pair| ratio(pair) < 7.0).count() <= PAIRS / 2
        && times.iter().filter(|&&pair| ratio(pair) >= 7.0).count() <= PAIRS / 2
    {
        times.push((time(small), time(large)));
    }
    let mut ratios: Vec<f64> = times.iter().map(|&pair| ratio(pair)).collect();
    ratios.sort_by(f64::total_cmp);
    (ratios[ratios.len() / 2], times)
}

/// Each call of a function of the program's own whose wait the check
/// decides at the end (typer.lsc, `signatureArguments`, `undecided_waits`)
/// was pushed onto a copy of the list that the typer still held: the push
/// copied the whole list, and the put back freed the old one, a retain and
/// a release for each entry. So check time grew with the square of such
/// calls; in stage 2's check of a large program it was 40% of the releases. On
/// a CI host (Nov 7, under load), 4,000 and 16,000 functions of one such
/// call each took 0.23 and 2.17 s of CPU time (9.6 times); with the list
/// taken out of the typer before the push, 0.13 and 0.57 s (4.4 times).
/// Stage 1, which the Rust lsc compiled, took 0.14 and 0.59 s both before
/// and after, so only stage 2, which lsc compiled, shows the growth, and
/// this test checks with stage 2.
#[test]
fn lsc_checks_undecided_calls_in_time_linear_in_the_program() {
    let directory = std::env::temp_dir().join(format!("lsc-n7-undecided-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let program = |count: usize| {
        let mut source = String::from("fn one() -> int:\n  1\n");
        for k in 1..=count {
            source.push_str(&format!("fn f{k}() -> int:\n  one()\n"));
        }
        source.push_str("fn main[log]():\n  print(f1())\n");
        let path = directory.join(format!("undecided-{count}.lsc"));
        std::fs::write(&path, source).unwrap();
        path
    };
    let (median, times) = median_check_ratio(lsc_stage_2(), &program(4000), &program(16000));
    std::fs::remove_dir_all(&directory).ok();
    eprintln!(
        "16,000 undecided calls against 4,000: {median:.1} times in the median pair; each pair: {times:?}"
    );
    assert!(
        median < 7.0,
        "16,000 undecided calls took {median:.1} times the CPU time of 4,000 in the median pair, not under 7; each pair: {times:?}"
    );
}

/// The must-use check's message for a task that is never waited.
const UNUSED: &str = "the task is never waited: wait for it with `<=`, or start it inside a `tasks.all:` or `tasks.settle:` block";

/// One program for each shape that multiplied the must-use paths in lsc,
/// each with `n` of its parts, named for the shape: as
/// tests/m18_tasks.rs's `many_fallbacks`. lsc checks the uses of a function
/// only where it may hold a task (uses.lsc, `mayHoldTask`), so each function
/// with the parts starts a task `h`, and waits for it after them.
fn many_fallbacks(n: usize) -> Vec<(&'static str, String)> {
    let one = "fn one() -> int: 1\n";
    let main = "fn main[task, log]():\n  h = task one()\n  values = Map<str, str>()\n";
    let fallbacks: Vec<String> = (0..n).map(|i| format!("values.get(\"--{i}\") ?: \"\"")).collect();
    let both: Vec<String> =
        (0..n).map(|i| format!("values.has(\"--a{i}\") and values.has(\"--b{i}\")")).collect();
    let params: Vec<String> = (0..n).map(|i| format!("a{i}: str")).collect();
    let names: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
    let works: Vec<String> = fallbacks.iter().map(|fallback| format!("work({fallback})")).collect();
    let strings: String = (0..n).map(|i| format!("  a{i}: str\n")).collect();
    let flags: String = (0..n).map(|i| format!("  a{i}: bool\n")).collect();
    let made: Vec<String> =
        fallbacks.iter().enumerate().map(|(i, fallback)| format!("a{i}: {fallback}")).collect();
    let set: Vec<String> = both.iter().enumerate().map(|(i, both)| format!("a{i}: {both}")).collect();
    let cases: String =
        both.iter().enumerate().map(|(i, both)| format!("    | == ({both}): {i}\n")).collect();
    vec![
        (
            "constructor",
            format!(
                "{one}struct Big:\n{strings}{main}  big = Big({})\n  <= h\n  log(big.a0)\n",
                made.join(", ")
            ),
        ),
        (
            "arguments",
            format!(
                "{one}fn join({}) -> str: a0\n{main}  log(join({}))\n  <= h\n",
                params.join(", "),
                fallbacks.join(", ")
            ),
        ),
        (
            "grouped-wait",
            format!(
                "{one}fn work(text: str) -> str: text\n{main}  [{}] <= [{}]\n  <= h\n  log(a0)\n",
                names.join(", "),
                works.join(", ")
            ),
        ),
        (
            "and-fields",
            format!(
                "{one}struct Flags:\n{flags}fn flags[task](values: Map<str, str>) -> Flags:\n  \
                 h = task one()\n  made = Flags({})\n  <= h\n  made\n{main}  \
                 if flags(values).await.a0: log(\"yes\")\n  <= h\n",
                set.join(", ")
            ),
        ),
        (
            "pipe-cases",
            format!(
                "{one}fn pick[task](flag: bool, values: Map<str, str>) -> int:\n  h = task one()\n  \
                 picked = if flag:\n{cases}    | else: -1\n  <= h\n  picked\n{main}  \
                 log(pick(true, values).await.text())\n  <= h\n"
            ),
        ),
    ]
}

/// lsc2's must-use check once kept every path out of an expression, equal
/// ones too, as lsc's did. Both sides of `x ?: ""`, or of `a and
/// b`, leave the same state where no task is involved, so each such argument,
/// field, grouped-wait value or pipe case doubled the paths. On a build host, 20
/// arguments took 26 s of CPU time and 3.0 GiB to check. The paths out of
/// each expression are now deduplicated, and a check of 40 takes 0.02 s and
/// 13 MiB.
///
/// The test caps lsc's resident memory (`capped`) rather than its
/// `RLIMIT_AS` (see `capped`), at 1 GiB, and its
/// CPU time at `FILE_LIMIT`, as the box's load stretches it
/// (`cpu_allowance`): up to 5 times, so on a loaded box the memory cap is
/// what stops the paths multiplying. Before the fix, each of the five checks passed
/// 1 GiB after 7 to 20 s of CPU time. The Rust checker multiplied the paths
/// too until it was fixed.
#[cfg(target_os = "linux")]
#[test]
fn lsc_does_not_multiply_equal_must_use_paths() {
    const MEMORY: u64 = 1 << 30;
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("fallbacks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let mut failures = Vec::new();
    for (shape, source) in many_fallbacks(40) {
        let path = format!("{shape}-40.lsc");
        std::fs::write(directory.join(&path), source).unwrap();
        let what = format!("lsc --check {path}");
        let mut command = Command::new(lsc_unbound());
        command.current_dir(&directory).arg("--check").arg(&path);
        match capped(&mut command, FILE_LIMIT, Some(MEMORY), &what) {
            Ok((output, _)) if String::from_utf8_lossy(&output.stdout) == format!("{path}: passes\n") => {}
            Ok((output, _)) => failures.push(format!(
                "{what}: {}\n{}{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )),
            Err(why) => failures.push(why),
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Two paths with the same flow and different values stay apart: both arms
/// of the `if` leave the same flow, and only the value differs, `h1` or `h2`.
/// The arm that holds the task waited after it is the one with the error, so
/// a dedupe that kept one arm by its flow alone hides that error. lsc2 says
/// what lsc said of each of the 8 programs, as in tests/m18_tasks.rs's
/// `paths_that_differ_only_in_their_value_stay_apart`.
#[test]
fn lsc_keeps_must_use_paths_apart_by_their_value() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("values-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let mut count = 0;
    for (yes, no) in [("h1", "h2"), ("h2", "h1")] {
        for after in [yes, no] {
            let unwaited = if after == "h1" { 8 } else { 7 };
            for line in [
                format!("  x = if flag(): {yes} else: {no}\n  <= x\n"),
                format!("  n <= take(if flag(): {yes} else: {no})\n"),
            ] {
                count += 1;
                let path = format!("value-{count}.lsc");
                let source = format!(
                    "fn one() -> int: 1\nfn flag() -> bool: true\nfn take[task](t: Task<int>) -> int:\n  r <= t\n  r\n\
                     fn main[task]():\n  h1 = task one()\n  h2 = task one()\n{line}  <= {after}\n"
                );
                std::fs::write(directory.join(&path), &source).unwrap();
                let want = Some(format!("{path}:{unwaited}:8: error: {UNUSED}"));
                match lsc_verdict_in(&directory, &path) {
                    Verdict::Rejects(got) => assert_eq!(Some(got), want, "lsc:\n{source}"),
                    Verdict::Passes => panic!("lsc passes it, so a path drops a task:\n{source}"),
                    Verdict::StandsAside(form) => panic!("lsc stands aside: {form}\n{source}"),
                    Verdict::Broken(why) => panic!("lsc gives no verdict: {why}\n{source}"),
                }
            }
        }
    }
    assert_eq!(count, 8);
    let _ = std::fs::remove_dir_all(&directory);
}

/// The files lsc2 reads from its home that the Rust lsc carried, in byte
/// order: the hidden modules ed25519.lsc, env_host.lsc, proc_grants.lsc,
/// proc_output.lsc, rng.lsc, secret.lsc and secret_write.lsc, with the
/// `host` module's parsers, compiler/lsc/env_host_parse.lsc (outside carried/ so lsc's unit tests read them too), the
/// `fs` module's
/// fs_listing.lsc and fs_walk.lsc, the `stream` module's
/// stream_reader.lsc and stream_writer.lsc, the library
/// namespaces' crypto.lsc, hash.lsc, hkdf.lsc, hmac.lsc and uuid.lsc, the
/// node target's runtime, jsgen-runtime*.js, all in compiler/lsc/carried/,
/// its Unicode tables, runtime/unicode-tables.lsc, and each `.lsc` file
/// under lib/ but the manifests, the test files (`x.test.lsc`) and
/// `tests/` and `harness/` directories. Until the Rust lsc's sources went,
/// src/modules.rs named the hidden modules and namespaces,
/// src/jsgen/entry.rs the node runtime and build.rs the rest;
/// CI's derived-files check reads the same rules (`derivedCarriedFrom`).
/// lsc's copies in compiler/lsc/carried/ were src/'s files, which the
/// R-day freeze keeps as the Rust lsc's until they are deleted.
/// A CI test (the CI repository's `tools/ci/test_carried.lsc`) pins the shape
/// of everything from `fn carried_files` below up to `fn
/// the_carried_table_holds`, so the `carried_shard_*` helpers
/// (`carried_shard_pkg`, `carried_shard_is_plain_pkg`, `carried_shard_hex`,
/// `carried_shard_file`, `carried_shard_fn`, `carried_shard_files`) and
/// that test's doc comment and `#[test]` line too, comments included (but
/// not this function's fixed list or `carried_shard_files`'s `carried.lsc`
/// head literal): a change there makes it refuse until the CI repository's
/// `derivedCarriedShardedShapeSha` is updated to the sha256 of
/// `derivedCarriedShape` for the new shape (along with `shardedN7` in
/// `tools/ci/carriedfixture/fixture.lsc`).
fn carried_files() -> Vec<String> {
    fn collect(dir: &Path, relative: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let shown = format!("{relative}/{name}");
            if path.is_dir() {
                if name != "tests" && name != "harness" {
                    collect(&path, &shown, out);
                }
            } else if (name != "package.lsc"
                && !name.ends_with(".test.lsc")
                && path.extension().is_some_and(|ext| ext == "lsc"))
                // A package's licence, which a JS build keeps.
                || (name == "LICENSE" && relative.matches('/').count() == 1)
            {
                out.push(shown);
            }
        }
    }
    let mut files = vec![
        "compiler/lsc/carried/ed25519.lsc".to_string(),
        "compiler/lsc/carried/env_host.lsc".to_string(),
        "compiler/lsc/env_host_parse.lsc".to_string(),
        "compiler/lsc/carried/fs_acl.lsc".to_string(),
        "compiler/lsc/carried/fs_disk.lsc".to_string(),
        "compiler/lsc/carried/fs_glob.lsc".to_string(),
        "compiler/lsc/carried/fs_listing.lsc".to_string(),
        "compiler/lsc/carried/fs_walk.lsc".to_string(),
        "compiler/lsc/carried/proc_grants.lsc".to_string(),
        "compiler/lsc/carried/proc_output.lsc".to_string(),
        "compiler/lsc/carried/proc_read.lsc".to_string(),
        "compiler/lsc/carried/rng.lsc".to_string(),
        "compiler/lsc/carried/secret.lsc".to_string(),
        "compiler/lsc/carried/secret_write.lsc".to_string(),
        "compiler/lsc/carried/stream_reader.lsc".to_string(),
        "compiler/lsc/carried/stream_writer.lsc".to_string(),
        "runtime/unicode-tables.lsc".to_string(),
        "compiler/lsc/carried/crypto.lsc".to_string(),
        "compiler/lsc/carried/hash.lsc".to_string(),
        "compiler/lsc/carried/hkdf.lsc".to_string(),
        "compiler/lsc/carried/hmac.lsc".to_string(),
        "compiler/lsc/carried/uuid.lsc".to_string(),
    ];
    // The last five, the library namespaces, came from the Rust lsc's
    // `LIBRARY_NAMESPACES` until its sources went. tools/ci/core/derived.lsc's
    // `derivedCarriedRules` finds the end of the list above by the `];` that
    // closes it.
    for entry in std::fs::read_dir(root().join("compiler/lsc/carried")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("jsgen-runtime") && name.ends_with(".js") {
            files.push(format!("compiler/lsc/carried/{name}"));
        }
    }
    collect(&root().join("lib"), "lib", &mut files);
    files.sort();
    files
}

/// The top-level package name under `lib/` for `path`, or `None` for files
/// outside `lib/<pkg>/...` (which belong in `core.lsc`, including top-level
/// `lib/*.lsc` files such as `lib/test_every_package_lowers.lsc`).
fn carried_shard_pkg(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("lib/")?;
    let (pkg, _) = rest.split_once('/')?;
    Some(pkg)
}

/// Whether `pkg` is a plain snake_case identifier (`^[a-z][a-z0-9]*(_[a-z][a-z0-9]*)*$`),
/// whose PascalCase encoding is injective and free of underscores.
fn carried_shard_is_plain_pkg(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.split('_').all(|part| {
            let b = part.as_bytes();
            !b.is_empty()
                && b[0].is_ascii_lowercase()
                && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// Lowercase hex encoding of `pkg`'s UTF-8 bytes, used for non-plain package
/// directory names so filenames and function names stay collision-free.
fn carried_shard_hex(pkg: &str) -> String {
    let mut out = String::with_capacity(pkg.len() * 2);
    for byte in pkg.as_bytes() {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// The repository-relative shard file path for `lib/<pkg>/`. Plain names map
/// to `compiler/lsc/carried_shards/lib_<pkg>.lsc`; any other name maps to
/// `compiler/lsc/carried_shards/lib__<hex>.lsc`, disjoint from `core.lsc` and
/// every plain name.
fn carried_shard_file(pkg: &str) -> String {
    if carried_shard_is_plain_pkg(pkg) {
        format!("{CARRIED_SHARDS}/lib_{pkg}.lsc")
    } else {
        format!("{CARRIED_SHARDS}/lib__{}.lsc", carried_shard_hex(pkg))
    }
}

/// The exported camelCase function name in `carried_shards` for `lib/<pkg>/`.
/// Plain names map to `carriedLib<PascalCase(pkg)>` (index 10 is `A`..`Z`);
/// any other name maps to `carriedLib0<hex>` (index 10 is `0`), disjoint from
/// every plain name and free of underscores (passing `naming.lsc`).
fn carried_shard_fn(pkg: &str) -> String {
    if carried_shard_is_plain_pkg(pkg) {
        let mut out = String::from("carriedLib");
        for part in pkg.split('_') {
            let b = part.as_bytes();
            out.push((b[0] - b'a' + b'A') as char);
            out.push_str(&part[1..]);
        }
        out
    } else {
        format!("carriedLib0{}", carried_shard_hex(pkg))
    }
}

/// Every carried manifest file (`CARRIED` and every shard under
/// `CARRIED_SHARDS`) as `(rel_path, content)` pairs in byte order of
/// `rel_path`.
fn carried_shard_files() -> Vec<(String, String)> {
    let mut index = String::from(
        "// The files lsc carries that lsc2 reads from its home (home.lsc), each with the sha256 of its text:
// the hidden modules and library namespaces in compiler/lsc/carried/ (modules.lsc,
// `hiddenModules`), the `host` module's parsers, compiler/lsc/env_host_parse.lsc, the node runtime
// beside them (js.lsc), runtime/unicode-tables.lsc and lib/'s files. lsc2 uses one only where its
// text is the one lsc carries. The entries live in compiler/lsc/carried_shards/;
// tests/compiler_lsc_n7.rs writes this file and its shards and holds them to the files:
// do not edit them by hand.

import carried_shards

// A file lsc carries.
type CarriedFile = carried_shards.CarriedFile

// The files lsc carries, in byte order of path.
fn carriedFiles() -> List<CarriedFile>:
  shards: List<List<CarriedFile>> = [
    carried_shards.carriedCore()
",
    );
    let mut core: Vec<(String, String)> = Vec::new();
    let mut libs: std::collections::BTreeMap<String, Vec<(String, String)>> =
        std::collections::BTreeMap::new();
    for path in carried_files() {
        let bytes = std::fs::read(root().join(&path)).unwrap();
        let sha256 = sha256::hex(&sha256::digest(&bytes));
        if let Some(pkg) = carried_shard_pkg(&path) {
            libs.entry(pkg.to_string()).or_default().push((path, sha256));
        } else {
            core.push((path, sha256));
        }
    }
    for pkg in libs.keys() {
        let func = carried_shard_fn(pkg);
        index += &format!("    carried_shards.{func}()\n");
    }
    index += "  ]\n  mut out: List<CarriedFile> = []\n  for shard in shards:\n    for file in shard:\n      now out.push(file)\n  out.sortedBy(file => file.path)\n";

    let mut core_text = String::from(
        "// Core files lsc carries outside lib/<package>/: hidden modules and library namespaces in\n\
         // compiler/lsc/carried/, compiler/lsc/env_host_parse.lsc, the node runtime beside them,\n\
         // runtime/unicode-tables.lsc and top-level lib/ files. tests/compiler_lsc_n7.rs writes this file\n\
         // and holds it to the files: do not edit it by hand.\n\n\
         // A file lsc carries.\n\
         pub struct CarriedFile:\n  path: str\n  sha256: str\n\n\
         // The non-package files lsc carries, in byte order of path.\n\
         pub fn carriedCore() -> List<CarriedFile>:\n  [\n",
    );
    for (path, sha256) in &core {
        core_text +=
            &format!("    CarriedFile(\n      path: \"{path}\"\n      sha256: \"{sha256}\"\n    )\n");
    }
    core_text += "  ]\n";

    let mut out = Vec::with_capacity(2 + libs.len());
    out.push((CARRIED.to_string(), index));
    out.push((format!("{CARRIED_SHARDS}/core.lsc"), core_text));
    for (pkg, entries) in &libs {
        let func = carried_shard_fn(pkg);
        let mut text = format!(
            "// Carried files of lib/{pkg}/ (do not edit by hand).\n\n\
             // tests/compiler_lsc_n7.rs writes this file and holds it to the files, in byte order of path.\n\
             pub fn {func}() -> List<CarriedFile>:\n  [\n"
        );
        for (path, sha256) in entries {
            text += &format!("    CarriedFile(\n      path: \"{path}\"\n      sha256: \"{sha256}\"\n    )\n");
        }
        text += "  ]\n";
        out.push((carried_shard_file(pkg), text));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// lsc2's table of the files lsc carries is up to date. With
/// `LSC2_WRITE_CARRIED` set, this test writes it first.
#[test]
fn the_carried_table_holds_the_files_lsc_carries() {
    // The switch is `LSC_WRITE_CARRIED`. `LSC2_WRITE_CARRIED`, its old name,
    // still works: the merge tooling sets it, and without it that step would
    // compare instead of write. It goes once the merge tooling sets
    // `LSC_WRITE_CARRIED`. This note sits in the body, and the doc comment
    // above keeps its text, because CI pins the shape of everything up to
    // this function's name (`derivedCarriedShardedShapeSha`): a change there would
    // move the pin.
    let want = carried_shard_files();
    let shard_dir = root().join(CARRIED_SHARDS);
    let expected_shards: std::collections::BTreeSet<&str> =
        want.iter().filter_map(|(rel, _)| rel.strip_prefix(&format!("{CARRIED_SHARDS}/"))).collect();
    if std::env::var_os("LSC_WRITE_CARRIED").is_some() || std::env::var_os("LSC2_WRITE_CARRIED").is_some() {
        std::fs::create_dir_all(&shard_dir).unwrap();
        for (rel, text) in &want {
            std::fs::write(root().join(rel), text).unwrap();
        }
        if let Ok(entries) = std::fs::read_dir(&shard_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".lsc") && !expected_shards.contains(name.as_str()) {
                    std::fs::remove_file(entry.path()).unwrap();
                }
            }
        }
    }
    let mut diffs = Vec::new();
    for (rel, text) in &want {
        match std::fs::read_to_string(root().join(rel)) {
            Ok(got) if got == *text => {}
            Ok(_) => diffs.push(format!("{rel} differs")),
            Err(err) => diffs.push(format!("{rel} unreadable ({err})")),
        }
    }
    match std::fs::read_dir(&shard_dir) {
        Ok(entries) => {
            let mut extra: Vec<String> = entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .filter(|name| !expected_shards.contains(name.as_str()))
                .collect();
            extra.sort();
            for name in extra {
                diffs.push(format!("{CARRIED_SHARDS}/{name} is unexpected"));
            }
        }
        Err(err) => diffs.push(format!("{CARRIED_SHARDS} unreadable ({err})")),
    }
    assert!(
        diffs.is_empty(),
        "{CARRIED} and {CARRIED_SHARDS}/ do not hold the files lsc carries as they are ({}); \
         write them with `LSC_WRITE_CARRIED=1 cargo test --release --test compiler_lsc_n7 carried_table`",
        diffs.join(", ")
    );
}

#[test]
fn carried_shard_naming_is_injective_and_camel_case() {
    assert_eq!(carried_shard_pkg("compiler/lsc/carried/ed25519.lsc"), None);
    assert_eq!(carried_shard_pkg("runtime/unicode-tables.lsc"), None);
    assert_eq!(carried_shard_pkg("lib/test_every_package_lowers.lsc"), None);
    assert_eq!(carried_shard_pkg("lib/json/json.lsc"), Some("json"));
    assert_eq!(carried_shard_pkg("lib/sqlite/vm/exec.lsc"), Some("sqlite"));
    assert_eq!(carried_shard_pkg("lib/icons/LICENSE"), Some("icons"));

    assert_eq!(carried_shard_file("json"), "compiler/lsc/carried_shards/lib_json.lsc");
    assert_eq!(carried_shard_fn("json"), "carriedLibJson");
    assert_eq!(carried_shard_file("catalog_server"), "compiler/lsc/carried_shards/lib_catalog_server.lsc");
    assert_eq!(carried_shard_fn("catalog_server"), "carriedLibCatalogServer");
    assert_eq!(carried_shard_file("sha256"), "compiler/lsc/carried_shards/lib_sha256.lsc");
    assert_eq!(carried_shard_fn("sha256"), "carriedLibSha256");

    let cases = ["ab", "a_b", "a_1", "a1", "foo-bar", "foo_bar", "foo__bar", "FooBar", "x_61", "0bad"];
    let mut files = std::collections::BTreeSet::new();
    let mut funcs = std::collections::BTreeSet::new();
    for pkg in cases {
        let f = carried_shard_file(pkg);
        let g = carried_shard_fn(pkg);
        assert!(f != format!("{CARRIED_SHARDS}/core.lsc"), "{pkg}: collides with core.lsc");
        assert!(!g.contains('_'), "{pkg}: function name {g} contains underscore");
        assert!(files.insert(f.clone()), "{pkg}: duplicate file {f}");
        assert!(funcs.insert(g.clone()), "{pkg}: duplicate fn {g}");
    }
}

/// src/ is gone. The Rust lsc's frozen copies of the files lsc carries went with it:
/// lsc2 reads its own, in compiler/lsc/carried/. The release
/// keys moved to compiler/lsc/release-keys and revoked-keys, beside
/// update.lsc, which carries the same lines.
#[test]
fn src_is_gone() {
    let src = root().join("src");
    let held: Vec<String> = std::fs::read_dir(&src)
        .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    assert!(!src.exists(), "src/ is still there, holding {}", held.join(", "));
}

/// pkg/ is gone too: the Rust lsc's package code went with the Rust lsc's sources, and
/// lsc's is compiler/lsc/pkg.lsc. A branch run that brings a file back
/// under src/ or pkg/ runs this binary (CI's affected-suites rule
/// 11), so src_is_gone or this test fails it before it lands.
#[test]
fn pkg_is_gone() {
    let pkg = root().join("pkg");
    let held: Vec<String> = std::fs::read_dir(&pkg)
        .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    assert!(!pkg.exists(), "pkg/ is still there, holding {}", held.join(", "));
}

/// lsc checks a program that names `ed25519` against the module it
/// carries. lsc does so against its home's compiler/lsc/carried/ed25519.lsc, from any
/// working directory. With no home, it does so only where the working
/// directory's compiler/lsc/carried/ed25519.lsc is that module, and stands aside where the
/// file is a project's own or missing.
#[test]
fn lsc_checks_ed25519_only_against_the_module_lsc_carries() {
    const TEST: &str = "ed25519";
    let outside = lsc_outside_any_checkout(TEST);
    let homed = lsc_in_a_made_home(TEST);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("ed25519-{}", std::process::id()));
    let carried = std::fs::read_to_string(root().join("compiler/lsc/carried/ed25519.lsc")).unwrap();
    let error = "main.lsc:2:21: error: expected `Bytes`, found `int`";
    let aside = "the hidden `ed25519` module, without lsc's own compiler/lsc/carried/ed25519.lsc here";
    let cases = [
        ("carried", Some(carried.as_str())),
        ("own", Some("pub fn key(seed: int) -> int:\n  seed\n")),
        ("missing", None),
        // A FIFO, which lsc must not wait on.
        ("fifo", None),
    ];
    let _ = std::fs::remove_dir_all(&directory);
    for (case, module) in cases {
        let project = directory.join(case);
        std::fs::create_dir_all(project.join("compiler/lsc/carried")).unwrap();
        std::fs::write(project.join("main.lsc"), "fn main():\n  print(ed25519.key(5))\n").unwrap();
        if let Some(module) = module {
            std::fs::write(project.join("compiler/lsc/carried/ed25519.lsc"), module).unwrap();
        }
        if case == "fifo" {
            let made =
                Command::new("mkfifo").arg(project.join("compiler/lsc/carried/ed25519.lsc")).checked_status();
            assert!(made.success(), "mkfifo");
        }
        // In its home, lsc2 checks against the module lsc carries, as lsc
        // does, whatever the working directory holds.
        match lsc_verdict_of(&homed, &project, "main.lsc") {
            Verdict::Rejects(got) => assert_eq!(got, error, "{case}: lsc in its home"),
            Verdict::Passes => panic!("{case}: lsc in its home passes it"),
            Verdict::StandsAside(form) => panic!("{case}: lsc in its home stands aside: {form}"),
            Verdict::Broken(why) => panic!("{case}: lsc in its home gives no verdict: {why}"),
        }
        match (case, lsc_verdict_of(&outside, &project, "main.lsc")) {
            ("carried", Verdict::Rejects(got)) => assert_eq!(got, error, "{case}: lsc"),
            ("own" | "missing" | "fifo", Verdict::StandsAside(form)) => {
                assert_eq!(form, aside, "{case}: lsc")
            }
            (_, Verdict::Passes) => panic!("{case}: lsc passes it"),
            (_, Verdict::StandsAside(form)) => panic!("{case}: lsc stands aside: {form}"),
            (_, Verdict::Rejects(got)) => panic!("{case}: lsc rejects it with {got}"),
            (_, Verdict::Broken(why)) => panic!("{case}: lsc gives no verdict: {why}"),
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// In its home, lsc checks `fs.walk` and `fs.listInfo` against the hidden
/// listing modules it carries (compiler/lsc/carried/fs_listing.lsc and
/// fs_walk.lsc, read through `readCarried` as ed25519.lsc is), whatever
/// the working directory holds: none, or a project's own file of that
/// name.
#[test]
fn lsc_checks_fs_walk_against_its_home_from_anywhere() {
    const TEST: &str = "fs-walk";
    let homed = lsc_in_a_made_home(TEST);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("fs-walk-{}", std::process::id()));
    let program = "fn main[fs]():\n  for entry in fs.walk(\".\"):\n    if entry is IoError: return\n    print(entry.name)\n  listed <= fs.listInfo(\".\")\n  if listed is List<DirEntry>: print(listed.length())\n";
    let _ = std::fs::remove_dir_all(&directory);
    for (case, own) in [("missing", None), ("own", Some("pub fn walk(a: int) -> int:\n  a\n"))] {
        let project = directory.join(case);
        std::fs::create_dir_all(project.join("compiler/lsc/carried")).unwrap();
        std::fs::write(project.join("main.lsc"), program).unwrap();
        if let Some(own) = own {
            for name in ["fs_listing.lsc", "fs_walk.lsc"] {
                std::fs::write(project.join("compiler/lsc/carried").join(name), own).unwrap();
            }
        }
        match lsc_verdict_of(&homed, &project, "main.lsc") {
            Verdict::Passes => {}
            Verdict::Rejects(got) => panic!("{case}: lsc in its home rejects it with {got}"),
            Verdict::StandsAside(form) => panic!("{case}: lsc in its home stands aside: {form}"),
            Verdict::Broken(why) => panic!("{case}: lsc in its home gives no verdict: {why}"),
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// lsc runs `proc.output` through its hidden `proc` module,
/// compiler/lsc/carried/proc_output.lsc, which lsc links as it links
/// compiler/lsc/carried/ed25519.lsc (compiler/lsc/modules.lsc,
/// `hiddenModules`), now that lsc2's `IoError`
/// has the `kind` field that module reads (`linksProcOutput`): `--check`
/// passes the probe, and a call in a module the root imports, as lsc's
/// check does; a native build, scheduled or not, and a node build write
/// the program. Node's program prints what lsc's printed, `3`; so does the
/// native one on x86_64 Linux, the target lsc builds for by default.
#[test]
fn lsc_links_proc_output() {
    let probe = "tests/compiler_lsc_n7/probes/proc-output.lsc";
    match lsc_verdict(probe) {
        Verdict::Passes => {}
        Verdict::StandsAside(got) => panic!("lsc stands aside at {probe}: {got}"),
        Verdict::Rejects(got) => panic!("lsc rejects {probe} with {got}"),
        Verdict::Broken(why) => panic!("lsc gives no verdict on {probe}: {why}"),
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("proc-output-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let want = "3\n";
    let linux = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    for scheduled in [false, true] {
        let out = directory.join(if scheduled { "scheduled" } else { "plain" });
        let mut build = Command::new(lsc_unbound());
        build.current_dir(root());
        if scheduled {
            build.arg("--scheduled");
        }
        let output = within_limit(build.arg(probe).arg("-o").arg(&out), FILE_LIMIT, "lsc build").unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "lsc build (scheduled: {scheduled}): {stderr}");
        assert!(out.exists(), "lsc wrote no {}", out.display());
        if linux {
            let run = within_limit(&mut Command::new(&out), FILE_LIMIT, "lsc's program").unwrap();
            assert!(run.status.success(), "lsc's program (scheduled: {scheduled}): {run:?}");
            assert_eq!(String::from_utf8_lossy(&run.stdout), want, "lsc's program (scheduled: {scheduled})");
        }
    }
    let script = directory.join("main.mjs");
    let node = within_limit(
        Command::new(lsc_unbound())
            .current_dir(root())
            .args(["--target", "node", "--main", probe, "-o"])
            .arg(&script),
        FILE_LIMIT,
        "lsc --target node",
    )
    .unwrap();
    assert!(node.status.success(), "lsc --target node: {}", String::from_utf8_lossy(&node.stderr));
    assert!(script.exists(), "lsc --target node wrote no {}", script.display());
    let run = within_limit(Command::new("node").arg(&script), FILE_LIMIT, "node").unwrap();
    assert!(run.status.success(), "node {}: {run:?}", script.display());
    assert_eq!(String::from_utf8_lossy(&run.stdout), want, "node {}", script.display());
    // In a module that the root imports. lsc2 links the module from lsc's
    // own compiler/lsc/carried/proc_output.lsc under the directory it
    // runs in, as it does ed25519.lsc, so the project carries a copy.
    let project = directory.join("modules");
    std::fs::create_dir_all(project.join("run")).unwrap();
    std::fs::create_dir_all(project.join("compiler/lsc/carried")).unwrap();
    std::fs::copy(
        root().join("compiler/lsc/carried/proc_output.lsc"),
        project.join("compiler/lsc/carried/proc_output.lsc"),
    )
    .unwrap();
    std::fs::write(
        project.join("main.lsc"),
        "import run\n\nfn main[proc, log]():\n  log(run.status().await)\n",
    )
    .unwrap();
    std::fs::write(
        project.join("run/run.lsc"),
        "pub fn status[proc]() -> int:\n  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000)\n  if out is IoError: return -1\n  out.status\n",
    )
    .unwrap();
    match lsc_verdict_in(&project, "main.lsc") {
        Verdict::Passes => {}
        Verdict::StandsAside(got) => panic!("lsc stands aside at main.lsc: {got}"),
        Verdict::Rejects(got) => panic!("lsc rejects main.lsc with {got}"),
        Verdict::Broken(why) => panic!("lsc gives no verdict on main.lsc: {why}"),
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// Node has no `group:` or `killGroup()` yet: `lsc` links `proc.output`'s
/// hidden module unchanged across all programs, handles its forwarded fields
/// and unreachable `killGroup`/`killTree`/`waitTree` calls in node codegen
/// (`compiler/lsc/js_gen.lsc`, `isHiddenProcOutput`), and refuses a user call
/// that groups at the call (`compiler/lsc/js.lsc`, `jsFlaggedOutput`). It
/// builds the probe's node module, and for a call with `group: true` it fails
/// with lsc's error, at the operand, which checks with no error. Its
/// comparison of the probe's module with lsc's, byte for byte, went with the
/// Rust lsc.
#[test]
fn lsc_links_proc_output_for_node_as_lsc_does() {
    let probe = "tests/compiler_lsc_n7/probes/proc-output.lsc";
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("proc-output-node-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let build = |compiler: &mut Command, source: &str, out: &Path, what: &str| {
        within_limit(
            compiler.current_dir(root()).args(["--target", "node", "--main", source, "-o"]).arg(out),
            FILE_LIMIT,
            what,
        )
        .unwrap()
    };
    let got = directory.join("lsc").join("out.mjs");
    std::fs::create_dir_all(got.parent().unwrap()).unwrap();
    let lsc_out = build(&mut Command::new(lsc_unbound()), probe, &got, "lsc --target node");
    assert!(lsc_out.status.success(), "lsc --target node {probe}: {lsc_out:?}");
    assert!(got.exists(), "lsc --target node wrote no {}", got.display());
    let grouped = directory.join("grouped.lsc");
    std::fs::write(
        &grouped,
        "fn main[proc, log]():\n  out <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, group: true)\n  if out is ProcessOutput: log(out.status)\n",
    )
    .unwrap();
    let source = grouped.to_str().unwrap();
    match lsc_verdict(source) {
        Verdict::Passes => {}
        Verdict::StandsAside(got) => panic!("lsc stands aside at {source}: {got}"),
        Verdict::Rejects(got) => panic!("lsc rejects {source} with {got}"),
        Verdict::Broken(why) => panic!("lsc gives no verdict on {source}: {why}"),
    }
    let refused = format!(
        "{source}:2:70: error: `proc.output` with `group:`: not yet on the node target\n  help: node cannot start a child in a process group of its own yet: leave `group:` out on node, and redirect a background command's output (`cmd >/dev/null 2>&1 &`) so the pipes end with the child\n"
    );
    let lsc_out = build(&mut Command::new(lsc_unbound()), source, &directory.join("grouped-lsc.mjs"), "lsc");
    assert!(!lsc_out.status.success(), "lsc built {source} for node");
    let lsc_err = String::from_utf8_lossy(&lsc_out.stderr);
    assert_eq!(lsc_err, format!("CompileError: {refused}"), "lsc --target node {source}");
    let _ = std::fs::remove_dir_all(&directory);
}

/// lsc2 links `callerLocation()` as lsc does
/// (compiler/lsc/modules.lsc, `callerLocations`): each function that
/// calls it takes a hidden last parameter, and each call passes its own
/// `file:line` there. For the probe, one file, and for a program of
/// modules, whose calls are in two files, `--check` passes as lsc's check
/// does, and lsc2's native program (on x86_64 Linux, the target lsc2
/// builds for by default) and its node program print what `lsc run`
/// printed, place for place.
#[test]
fn lsc_gives_each_call_its_place_as_lsc_does() {
    let probe = "tests/compiler_lsc_n7/probes/caller-location.lsc";
    let modules = "tests/compiler_lsc_n7/modules/caller-location/main.lsc";
    let checks = "tests/compiler_lsc_n7/modules/caller-location/checks/place.lsc";
    let cases = [
        (
            probe,
            "probe",
            format!(
                "{probe}:27\n{probe}:28\nelsewhere.lsc:9\n37 at {probe}:30\n{probe}:31\n\
                 4 words at {probe}:33\n"
            ),
        ),
        (modules, "modules", format!("{modules}:4\n{checks}:5\ngiven.lsc:1\n")),
    ];
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("caller-location-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let linux = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    for (source, name, want) in cases {
        match lsc_verdict(source) {
            Verdict::Passes => {}
            Verdict::StandsAside(got) => panic!("lsc stands aside at {source}: {got}"),
            Verdict::Rejects(got) => panic!("lsc rejects {source} with {got}"),
            Verdict::Broken(why) => panic!("lsc gives no verdict on {source}: {why}"),
        }
        let out = directory.join(name);
        let built = within_limit(
            Command::new(lsc_unbound()).current_dir(root()).arg(source).arg("-o").arg(&out),
            FILE_LIMIT,
            "lsc build",
        )
        .unwrap();
        assert!(built.status.success(), "lsc {source}: {}", String::from_utf8_lossy(&built.stderr));
        if linux {
            let run = within_limit(&mut Command::new(&out), FILE_LIMIT, "lsc's program").unwrap();
            assert!(run.status.success(), "lsc's program for {source}: {run:?}");
            assert_eq!(String::from_utf8_lossy(&run.stdout), want, "lsc's program for {source}");
        }
        let script = directory.join(format!("{name}.mjs"));
        let node = within_limit(
            Command::new(lsc_unbound())
                .current_dir(root())
                .args(["--target", "node", "--main", source, "-o"])
                .arg(&script),
            FILE_LIMIT,
            "lsc --target node",
        )
        .unwrap();
        assert!(
            node.status.success(),
            "lsc --target node {source}: {}",
            String::from_utf8_lossy(&node.stderr)
        );
        let run = within_limit(Command::new("node").arg(&script), FILE_LIMIT, "node").unwrap();
        assert!(run.status.success(), "node {}: {run:?}", script.display());
        assert_eq!(String::from_utf8_lossy(&run.stdout), want, "node {}", script.display());
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// lsc runs `s.reader()` and each Reader method through its hidden
/// `stream` module, compiler/lsc/carried/stream_reader.lsc, which it carries. lsc2
/// links it as lsc does, from its home's compiler/lsc/carried/stream_reader.lsc, so the
/// probe passes in both. With
/// no home, as for `ed25519`, lsc2 links the working directory's
/// compiler/lsc/carried/stream_reader.lsc where it is that module, and stands aside where
/// the file is a project's own or missing, at the type `Reader` where a
/// signature names it first too (the "own" case, as
/// ed25519's).
#[test]
fn lsc_checks_a_stream_reader_against_the_module_lsc_carries() {
    const TEST: &str = "stream-reader";
    let outside = lsc_outside_any_checkout(TEST);
    let homed = lsc_in_a_made_home(TEST);
    let probe = "tests/compiler_lsc_n7/probes/stream-reader.lsc";
    let aside = "the hidden `stream` module, without lsc's own compiler/lsc/carried/stream_reader.lsc here";
    match lsc_verdict(probe) {
        Verdict::Passes => {}
        Verdict::StandsAside(got) => panic!("lsc stands aside at {probe}: {got}"),
        Verdict::Rejects(got) => panic!("lsc rejects {probe} with {got}"),
        Verdict::Broken(why) => panic!("lsc gives no verdict on {probe}: {why}"),
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("stream-reader-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let carried = std::fs::read_to_string(root().join("compiler/lsc/carried/stream_reader.lsc")).unwrap();
    for case in ["carried", "own", "missing"] {
        let project = directory.join(case);
        std::fs::create_dir_all(project.join("compiler/lsc/carried")).unwrap();
        std::fs::write(
            project.join("main.lsc"),
            "fn first(r: Reader) -> str:\n  line <= r.readLine()\n  if line is str: return line\n  \"\"\n\nfn main[stdio, log]():\n  log(first(stdio.input.reader()).await)\n",
        )
        .unwrap();
        if case == "carried" {
            std::fs::write(project.join("compiler/lsc/carried/stream_reader.lsc"), &carried).unwrap();
        }
        if case == "own" {
            std::fs::write(project.join("compiler/lsc/carried/stream_reader.lsc"), OWN_STREAM_FILE).unwrap();
        }
        // In its home, lsc2 links the module lsc carries, as lsc does,
        // whatever the working directory holds.
        match lsc_verdict_of(&homed, &project, "main.lsc") {
            Verdict::Passes => {}
            Verdict::StandsAside(got) => panic!("{case}: lsc in its home stands aside at {got}"),
            Verdict::Rejects(got) => panic!("{case}: lsc in its home rejects main.lsc with {got}"),
            Verdict::Broken(why) => panic!("{case}: lsc in its home gives no verdict on main.lsc: {why}"),
        }
        match (case, lsc_verdict_of(&outside, &project, "main.lsc")) {
            ("carried", Verdict::Passes) => {}
            ("own" | "missing", Verdict::StandsAside(got)) => {
                assert_eq!(got, aside, "{case}: lsc --check main.lsc")
            }
            (_, Verdict::Passes) => panic!("{case}: lsc passes main.lsc"),
            (_, Verdict::StandsAside(got)) => panic!("{case}: lsc stands aside at {got}"),
            (_, Verdict::Rejects(got)) => panic!("{case}: lsc rejects main.lsc with {got}"),
            (_, Verdict::Broken(why)) => panic!("{case}: lsc gives no verdict on main.lsc: {why}"),
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// A project's own file at the path of one of lsc's carried stream files,
/// which is not that file: lsc2 with no home must not link it.
const OWN_STREAM_FILE: &str = "pub fn other() -> int:\n  1\n";

/// lsc runs `s.writer()`, each Writer method and `stdio.prompt`
/// through its hidden `stream` module's second half,
/// compiler/lsc/carried/stream_writer.lsc. lsc2 links both halves as lsc does, from its
/// home. With no home, it links them where the working directory has
/// lsc's own files, and stands aside, naming both, where it has only the
/// first, or a project's own second half. It checks `stdio.error`, fd 2's Stream, with no hidden module,
/// as lsc does.
#[test]
fn lsc_checks_a_stream_writer_and_a_prompt_against_the_module_lsc_carries() {
    const TEST: &str = "stream-writer";
    let outside = lsc_outside_any_checkout(TEST);
    let homed = lsc_in_a_made_home(TEST);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("stream-writer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let aside = "the hidden `stream` module, without lsc's own compiler/lsc/carried/stream_reader.lsc and compiler/lsc/carried/stream_writer.lsc here";
    let cases = [
        ("call", "fn main[stdio]():\n  w = stdio.output.writer()\n  _ <= w.writeLine(\"x\")\n", true),
        (
            "type",
            "fn emit(w: Writer):\n  _ <= w.writeLine(\"x\")\n\nfn main[stdio]():\n  await emit(stdio.output.writer())\n",
            true,
        ),
        ("prompt", "fn main[stdio]():\n  line <= stdio.prompt(\"? \")\n  print(line)\n", true),
        (
            "error",
            "fn main[stdio]() -> null | IoError:\n  e = stdio.error\n  await e.write(\"x\\n\".bytes())!\n  print(e.isTerminal())\n  null\n",
            false,
        ),
    ];
    let reader = std::fs::read_to_string(root().join("compiler/lsc/carried/stream_reader.lsc")).unwrap();
    let writer = std::fs::read_to_string(root().join("compiler/lsc/carried/stream_writer.lsc")).unwrap();
    for (case, main, writes) in cases {
        for files in ["both", "reader", "own"] {
            let project = directory.join(format!("{case}-{files}"));
            std::fs::create_dir_all(project.join("compiler/lsc/carried")).unwrap();
            std::fs::write(project.join("main.lsc"), main).unwrap();
            std::fs::write(project.join("compiler/lsc/carried/stream_reader.lsc"), &reader).unwrap();
            if files == "both" {
                std::fs::write(project.join("compiler/lsc/carried/stream_writer.lsc"), &writer).unwrap();
            }
            if files == "own" {
                std::fs::write(project.join("compiler/lsc/carried/stream_writer.lsc"), OWN_STREAM_FILE)
                    .unwrap();
            }
            let at = format!("{case}, {files}");
            // In its home, lsc2 links both halves lsc carries, whatever
            // the working directory holds.
            match lsc_verdict_of(&homed, &project, "main.lsc") {
                Verdict::Passes => {}
                Verdict::StandsAside(got) => panic!("{at}: lsc in its home stands aside at {got}"),
                Verdict::Rejects(got) => panic!("{at}: lsc in its home rejects main.lsc with {got}"),
                Verdict::Broken(why) => panic!("{at}: lsc in its home gives no verdict on main.lsc: {why}"),
            }
            match (lsc_verdict_of(&outside, &project, "main.lsc"), writes && files != "both") {
                (Verdict::StandsAside(got), true) => assert_eq!(got, aside, "{at}: lsc --check main.lsc"),
                (Verdict::Passes, false) => {}
                (Verdict::Passes, true) => panic!("{at}: lsc passes main.lsc"),
                (Verdict::StandsAside(got), false) => panic!("{at}: lsc stands aside at {got}"),
                (Verdict::Rejects(got), _) => panic!("{at}: lsc rejects main.lsc with {got}"),
                (Verdict::Broken(why), _) => panic!("{at}: lsc gives no verdict on main.lsc: {why}"),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// lsc builds from any working directory: a copy in a home made for it
/// (`lsc_in_a_made_home`), run in a directory outside every checkout,
/// builds a program that imports the `lsc` library, read from its home, and on x86_64 Linux the program prints
/// what lsc's prints. Before home.lsc, lsc2 ran only from a checkout's root.
#[test]
fn lsc_builds_from_any_directory_in_its_home() {
    const TEST: &str = "anywhere";
    let homed = lsc_in_a_made_home(TEST);
    let project = lsc_copies(TEST).join("project");
    std::fs::create_dir_all(&project).unwrap();
    let main = "import lsc/sha1\n\nfn main[log]():\n  log(sha1.sha1Hex(\"abc\".bytes()))\n";
    std::fs::write(project.join("main.lsc"), main).unwrap();
    let built = within_limit(
        Command::new(&homed).current_dir(&project).args(["main.lsc", "-o", "main"]),
        FILE_LIMIT,
        "lsc main.lsc -o main, in its home",
    )
    .unwrap();
    assert!(
        built.status.success(),
        "lsc in its home did not build main.lsc: {}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let ran = retry_busy("main", || Command::new(project.join("main")).output());
        cpu_limit::check_fault(project.join("main").as_os_str(), &ran);
        assert!(ran.status.success(), "main: {}", String::from_utf8_lossy(&ran.stderr));
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "a9993e364706816aba3e25717850c26c9cd0d89d\n");
    }
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// lsc checks `import lsc/<package>` against the library it carries. lsc2
/// does so against its home's lib/, from any working directory. With no
/// home, it does so only where the working directory's lib/ holds that
/// library's files, and stands aside where they are a project's own,
/// missing, or no regular file. Its cases of a
/// package lsc does not carry and of a project's own `lsc/` that no one may
/// list, held to the Rust lsc's errors, went with the Rust
/// lsc.
#[test]
fn lsc_checks_the_lsc_library_only_against_the_one_lsc_carries() {
    const TEST: &str = "library";
    let outside = lsc_outside_any_checkout(TEST);
    let homed = lsc_in_a_made_home(TEST);
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("lib-{}", std::process::id()));
    let aside = "the `lsc` library lsc carries, without lsc's own lib/ here";
    let encode = "import lsc/sha1\n\nfn main():\n  print(sha1.sha1Hex(\"hi\".bytes()))\n";
    let cases = [
        ("own", Some(("lib/sha1/b.lsc", "pub fn sha1Hex(n: int) -> int:\n  n\n"))),
        ("other", Some(("lib/util/u.lsc", "pub fn twice(n: int) -> int:\n  n\n"))),
        ("missing", None),
        ("fifo", None),
    ];
    let _ = std::fs::remove_dir_all(&directory);
    for (case, file) in cases {
        let project = directory.join(case);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("main.lsc"), encode).unwrap();
        if let Some((path, text)) = file {
            std::fs::create_dir_all(project.join(path).parent().unwrap()).unwrap();
            std::fs::write(project.join(path), text).unwrap();
        }
        if case == "fifo" {
            std::fs::create_dir_all(project.join("lib/sha1")).unwrap();
            let made = Command::new("mkfifo").arg(project.join("lib/sha1/sha1.lsc")).checked_status();
            assert!(made.success(), "mkfifo");
        }
        let got = lsc_verdict_of(&outside, &project, "main.lsc");
        // In its home, lsc2 reads the library lsc carries, as lsc does,
        // whatever the working directory's lib/ holds.
        match lsc_verdict_of(&homed, &project, "main.lsc") {
            Verdict::Passes => {}
            Verdict::StandsAside(form) => panic!("{case}: lsc in its home stands aside: {form}"),
            Verdict::Rejects(got) => panic!("{case}: lsc in its home rejects it with {got}"),
            Verdict::Broken(why) => panic!("{case}: lsc in its home gives no verdict: {why}"),
        }
        match got {
            Verdict::StandsAside(form) => assert_eq!(form, aside, "{case}: lsc"),
            Verdict::Passes => panic!("{case}: lsc passes it"),
            Verdict::Rejects(got) => panic!("{case}: lsc rejects it with {got}"),
            Verdict::Broken(why) => panic!("{case}: lsc gives no verdict: {why}"),
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(lsc_copies(TEST));
}

/// A package in a directory, for `lsc_reads_packages_as_lsc_does`.
struct PackageCase {
    name: &'static str,
    /// Each file, by its path in the case's directory, and its text.
    files: &'static [(&'static str, &'static str)],
    /// Each symbolic link, by its path, and its target.
    links: &'static [(&'static str, &'static str)],
    /// Whether `lsc pkg lock` of `arg` writes its package.lock first.
    lock: bool,
    /// The directory lsc2 checks.
    arg: &'static str,
    /// lsc's first line on stderr, which lsc2 gives too, or "" where it
    /// accepts the package.
    lsc: &'static str,
    /// The form lsc stands aside at, where it does.
    aside: Option<&'static str>,
}

const APP: &str = "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"util\", path: \"../util\")]\n)\n";
const APP_MAIN: &str =
    "import util\nimport util/more\n\nfn main():\n  print(util.greet(\"x\") + more.twice(\"y\"))\n";
const UTIL: &str = "Package(\n  name: \"demo/util\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"base\", path: \"../base\")]\n)\n";
const UTIL_GREET: &str = "import base\n\npub fn greet(name: str) -> str:\n  base.prefix() + name\n";
const UTIL_MORE: &str = "pub fn twice(s: str) -> str:\n  s + s\n";
const BASE: &str = "Package(name: \"demo/base\", version: \"0.1.0\")\n";
const BASE_PREFIX: &str = "pub fn prefix() -> str:\n  \"hi \"\n";
const LEAF: &str = "Package(name: \"demo/util\", version: \"0.1.0\")\n";
const MAIN: &str = "fn main():\n  print(1)\n";

/// The root package `demo/app`, its dependency `util` (`demo/util`), and
/// that one's own dependency `base` (`demo/base`), with `files` added.
macro_rules! three {
    ($($file:expr),* $(,)?) => {
        &[
            ("app/package.lsc", APP),
            ("app/main.lsc", APP_MAIN),
            ("util/package.lsc", UTIL),
            ("util/greet.lsc", UTIL_GREET),
            ("util/more/more.lsc", UTIL_MORE),
            ("base/package.lsc", BASE),
            ("base/prefix.lsc", BASE_PREFIX),
            $($file),*
        ]
    };
}

/// lsc reads a directory with a package.lsc as a package, as the Rust lsc
/// did (src/sources.rs, `load_with`, cited here and below as it was at
/// 46bff09fc4): its manifest, and each `path` dependency's, recursively, so
/// that an import's first name can name a dependency; each dependency's
/// root module even where nothing imports it; then, once the program
/// links, each package's capabilities (src/modules.rs, `check_declared`) and
/// package.lock (src/pkg_lock.rs, `verify`). `lsc --check <dir>` says what
/// `lsc check --dev <dir>` said, each case's `lsc`, or stands aside at a
/// registry package. A directory without a package.lsc is
/// one root module. lsc as lsc builds itself, the compiler that ships as
/// `lsc` (`lsc_stage_2`), writes the package.lock a case asks for.
#[test]
fn lsc_reads_packages_as_lsc_does() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-n7")
        .join(format!("packages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let cases = [
        PackageCase {
            name: "imports",
            files: three!(),
            links: &[],
            lock: true,
            arg: "app",
            lsc: "",
            aside: None,
        },
        PackageCase {
            name: "error-in-dependency",
            files: three!(("base/broken.lsc", "fn broken() -> int:\n  \"no\"\n")),
            links: &[],
            lock: true,
            arg: "app",
            lsc: "base/broken.lsc:2:3: error: expected `int`, found `str`",
            aside: None,
        },
        PackageCase {
            name: "unimported",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", MAIN),
                ("util/package.lsc", LEAF),
                ("util/util.lsc", "pub fn f() -> int:\n  \"no\"\n"),
            ],
            links: &[],
            lock: true,
            arg: "app",
            lsc: "util/util.lsc:2:3: error: expected `int`, found `str`",
            aside: None,
        },
        PackageCase {
            name: "local-name",
            files: &[
                (
                    "app/package.lsc",
                    "Package(name: \"demo/app\", version: \"0.1.0\", deps: [Dep(name: \"tools\", path: \"../util\")])\n",
                ),
                ("app/main.lsc", "import tools\n\nfn main():\n  b: int = tools.Box(n: 1)\n  print(b)\n"),
                ("util/package.lsc", LEAF),
                ("util/util.lsc", "pub struct Box:\n  n: int\n"),
            ],
            links: &[],
            lock: true,
            arg: "app",
            lsc: "app/main.lsc:4:12: error: expected `int`, found `tools.Box`",
            aside: None,
        },
        PackageCase {
            name: "no-lock",
            files: three!(),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: app/package.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it",
            aside: None,
        },
        PackageCase {
            name: "dot",
            files: three!(),
            links: &[],
            lock: false,
            arg: "./app",
            lsc: "error: app/package.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it",
            aside: None,
        },
        PackageCase {
            // A package's tests in its `tests/` folder, with `path: ".."`,
            // checked from the package's root: `tests/..` is `.`, not "".
            name: "tests-of-root",
            files: &[
                ("package.lsc", LEAF),
                ("util.lsc", "pub fn u() -> int:\n  1\n"),
                (
                    "tests/package.lsc",
                    "Package(name: \"demo/tests\", version: \"0.1.0\", deps: [Dep(name: \"util\", path: \"..\")])\n",
                ),
                ("tests/main.lsc", "import util\n\nfn main():\n  print(util.u())\n"),
            ],
            links: &[],
            lock: true,
            arg: "tests",
            lsc: "",
            aside: None,
        },
        PackageCase {
            name: "lock-without-dependency",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/util path ../util\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `demo/base` is a new dependency, not in app/package.lock: run `lsc pkg lock app` and review the diff",
            aside: None,
        },
        PackageCase {
            name: "lock-capabilities",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/base path ../base\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n\ndemo/util path ../util\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   log\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `demo/util` declares nothing, but app/package.lock records log: run `lsc pkg lock app` and review the diff",
            aside: None,
        },
        PackageCase {
            name: "lock-moved",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/base path ../base\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n\ndemo/util path ../elsewhere\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `demo/util` is now in `../util`, but app/package.lock records `../elsewhere`: run `lsc pkg lock app` and review the diff",
            aside: None,
        },
        PackageCase {
            name: "lock-extra",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/base path ../base\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n\ndemo/gone path ../gone\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n\ndemo/util path ../util\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: app/package.lock lists `demo/gone`, which is no longer a dependency: run `lsc pkg lock app` and review the diff",
            aside: None,
        },
        PackageCase {
            name: "lock-field",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/base path ../base\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n  owner  demo\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: app: package.lock:6: `owner` is not a field here",
            aside: None,
        },
        // `str::lines` keeps a `\r` that no `\n` follows, so the last
        // line's tree reads `sha256:...\r`.
        PackageCase {
            name: "lock-bare-cr",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\r\n\r\ndemo/base path ../base\r\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\r\n  caps   -\r\n\r\ndemo/util path ../util\r\n  caps   -\r\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\r"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: app: package.lock:7: `demo/util` has a bad tree hash: expected sha256: and 64 hex digits",
            aside: None,
        },
        PackageCase {
            name: "lock-registry",
            files: three!((
                "app/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\nlsc/json 1.2.0\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n  owner  lsc\n  key    ssh-ed25519 AAAA\n  log    pkg.lightscript.org 1\n"
            )),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `demo/util` is a new dependency, not in app/package.lock: run `lsc pkg lock app` and review the diff",
            aside: None,
        },
        PackageCase {
            name: "missing-manifest",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", MAIN),
                ("util/util.lsc", "pub fn f() -> int:\n  1\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc:4:10: error: `../util` has no package.lsc: a path dependency is a package, with its own manifest",
            aside: None,
        },
        PackageCase {
            name: "itself",
            files: &[
                (
                    "app/package.lsc",
                    "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"me\", path: \".\")]\n)\n",
                ),
                ("app/main.lsc", MAIN),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc:4:10: error: `demo/app` would depend on itself through this dependency: remove the cycle",
            aside: None,
        },
        // A copy of a package lsc removed (src/retired.rs), as a vendored
        // lib/base64 is.
        PackageCase {
            name: "removed",
            files: &[
                (
                    "app/package.lsc",
                    "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"b64\", path: \"../base64\")]\n)\n",
                ),
                ("app/main.lsc", MAIN),
                ("base64/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
                ("base64/base64.lsc", "pub fn encode(data: Bytes) -> str:\n  data.base64()\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc:4:10: error: the dependency `b64` is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`",
            aside: None,
        },
        PackageCase {
            name: "cycle",
            files: &[
                (
                    "app/package.lsc",
                    "Package(name: \"demo/app\", version: \"0.1.0\", deps: [Dep(name: \"a\", path: \"../a\")])\n",
                ),
                ("app/main.lsc", MAIN),
                (
                    "a/package.lsc",
                    "Package(name: \"demo/aa\", version: \"0.1.0\", deps: [Dep(name: \"b\", path: \"../b\")])\n",
                ),
                ("a/a.lsc", "pub fn a() -> int:\n  1\n"),
                (
                    "b/package.lsc",
                    "Package(name: \"demo/bb\", version: \"0.1.0\", deps: [Dep(name: \"a\", path: \"../a\")])\n",
                ),
                ("b/b.lsc", "pub fn b() -> int:\n  2\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: packages depend on each other in a cycle, `demo/aa` -> `demo/bb` -> `demo/aa`: move the shared code into a package that both depend on",
            aside: None,
        },
        PackageCase {
            name: "same-name",
            files: &[
                (
                    "app/package.lsc",
                    "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"one\", path: \"../one\"), Dep(name: \"two\", path: \"../two\")]\n)\n",
                ),
                ("app/main.lsc", MAIN),
                ("one/package.lsc", "Package(name: \"demo/same\", version: \"0.1.0\")\n"),
                ("two/package.lsc", "Package(name: \"demo/same\", version: \"0.2.0\")\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: two packages are named `demo/same`, in `one` and `two`: rename one in its package.lsc",
            aside: None,
        },
        PackageCase {
            name: "folder-and-dependency",
            files: three!(("app/util/u.lsc", "pub fn u() -> int:\n  1\n")),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: the directory `util/` and the dependency `util` share a name: rename the directory or the dependency",
            aside: None,
        },
        PackageCase {
            name: "symbolic-link",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", "import util/linked\n\nfn main():\n  print(linked.f())\n"),
                ("util/package.lsc", LEAF),
                ("util/util.lsc", "pub fn u() -> int:\n  1\n"),
                ("elsewhere/e.lsc", "pub fn f() -> int:\n  1\n"),
            ],
            links: &[("util/linked", "../elsewhere")],
            lock: false,
            arg: "app",
            lsc: "error: `util/linked` is a symbolic link, and `lsc pkg lock` refuses one in a package: put the folder itself in `demo/util`",
            aside: None,
        },
        PackageCase {
            // A linked `.lsc` in a path dependency's root module.
            name: "dependency-source-link",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", "import util\n\nfn main():\n  print(util.u())\n"),
                ("util/package.lsc", LEAF),
                ("util/util.lsc", "pub fn u() -> int:\n  1\n"),
                ("elsewhere/x.lsc", "pub fn g() -> int:\n  2\n"),
            ],
            links: &[("util/x.lsc", "../elsewhere/x.lsc")],
            lock: false,
            arg: "app",
            lsc: "error: `util/x.lsc` is a symbolic link to `../elsewhere/x.lsc`, and lsc reads only a package's own files: put the file itself in the package",
            aside: None,
        },
        PackageCase {
            // A linked `.lsc` in a directory without a package.lsc, which
            // `loadDirectory` reads.
            name: "directory-source-link",
            files: &[
                ("app/main.lsc", "fn main():\n  print(1)\n"),
                ("outside/x.lsc", "fn g() -> int:\n  2\n"),
            ],
            links: &[("app/x.lsc", "../outside/x.lsc")],
            lock: false,
            arg: "app",
            lsc: "error: `app/x.lsc` is a symbolic link to `../outside/x.lsc`, and lsc reads only a package's own files: put the file itself in the package",
            aside: None,
        },
        PackageCase {
            name: "nested-package",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", "import util/inner\n\nfn main():\n  print(inner.f())\n"),
                ("util/package.lsc", LEAF),
                ("util/util.lsc", "pub fn u() -> int:\n  1\n"),
                ("util/inner/package.lsc", "Package(name: \"demo/inner\", version: \"0.1.0\")\n"),
                ("util/inner/i.lsc", "pub fn f() -> int:\n  1\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `util/inner` has its own package.lsc, so it is a separate package and not a module of `demo/util`: `lsc pkg lock` leaves it out of that package's hash; move it under `deps/` and make it a dependency in package.lsc, then import it by that name",
            aside: None,
        },
        PackageCase {
            name: "no-module",
            files: three!(("app/other.lsc", "import nothing\n")),
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/other.lsc:1:1: error: `import nothing` names no module: add the directory, or a dependency named `nothing`",
            aside: None,
        },
        // A package whose package.lsc names no `lsc/...` registry
        // dependency sees the packages lsc carries.
        PackageCase {
            name: "library",
            files: &[
                ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
                ("app/main.lsc", "import lsc/sha1\n\nfn main[log]():\n  log(sha1.sha1Hex(\"hi\".bytes()))\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "",
            aside: None,
        },
        PackageCase {
            name: "manifest-field",
            files: &[
                ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", colour: \"red\")\n"),
                ("app/main.lsc", MAIN),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc:1:45: error: `colour` is not a field of `Package`: use name, version, capabilities, deps, registry, accept, advisories, audits, reviewers, require_review, targets and test_parallel",
            aside: None,
        },
        PackageCase {
            name: "dependency-manifest",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", MAIN),
                ("util/package.lsc", "Package(name: \"demo/util\", version: \"1.0\")\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "util/package.lsc:1:37: error: `1.0` is not a version: write major.minor.patch, such as 0.1.0",
            aside: None,
        },
        PackageCase {
            name: "registry",
            files: &[
                (
                    "app/package.lsc",
                    "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")]\n)\n",
                ),
                ("app/main.lsc", MAIN),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: app/package.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it",
            aside: None,
        },
        PackageCase {
            name: "undeclared",
            files: &[
                ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\")\n"),
                ("app/main.lsc", "fn main[log]():\n  log(\"hi\")\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/main.lsc:1:1: error: `demo/app` uses `log` in `main`, which its package.lsc does not declare: add `log` to capabilities in app/package.lsc",
            aside: None,
        },
        PackageCase {
            name: "unused",
            files: &[
                ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
                ("app/main.lsc", MAIN),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc: error: `demo/app` declares `log`, which no function uses: remove `log` from capabilities in package.lsc, or use it",
            aside: None,
        },
        PackageCase {
            name: "not-granted",
            files: &[
                ("app/package.lsc", APP),
                ("app/main.lsc", MAIN),
                (
                    "util/package.lsc",
                    "Package(name: \"demo/util\", version: \"0.1.0\", capabilities: [log])\n",
                ),
                ("util/util.lsc", "pub fn say[log]():\n  log(\"hi\")\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/package.lsc: error: the dependency `util` declares `log`, which its grant does not allow: add `log` to its grant in package.lsc, or remove the dependency",
            aside: None,
        },
        PackageCase {
            name: "granted",
            files: &[
                (
                    "app/package.lsc",
                    "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"util\", path: \"../util\", grant: [log])]\n)\n",
                ),
                ("app/main.lsc", "import util\n\nfn main[log]():\n  util.say()\n"),
                (
                    "util/package.lsc",
                    "Package(name: \"demo/util\", version: \"0.1.0\", capabilities: [log])\n",
                ),
                ("util/util.lsc", "pub fn say[log]():\n  log(\"hi\")\n"),
            ],
            links: &[],
            lock: true,
            arg: "app",
            lsc: "",
            aside: None,
        },
        PackageCase {
            name: "no-sources",
            files: &[("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\")\n")],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "error: `app` has no .lsc files",
            aside: None,
        },
        PackageCase {
            name: "directory",
            files: &[
                ("app/a.lsc", "fn main():\n  print(helper())\n"),
                ("app/b.lsc", "fn helper() -> int:\n  \"x\"\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "app/b.lsc:2:3: error: expected `int`, found `str`",
            aside: None,
        },
        PackageCase {
            name: "directory-passes",
            files: &[
                ("app/a.lsc", "fn main():\n  print(helper())\n"),
                ("app/b.lsc", "fn helper() -> int:\n  1\n"),
            ],
            links: &[],
            lock: false,
            arg: "app",
            lsc: "",
            aside: None,
        },
    ];
    let mut failures = Vec::new();
    for case in &cases {
        let project = directory.join(case.name);
        for (path, text) in case.files {
            std::fs::create_dir_all(project.join(path).parent().unwrap()).unwrap();
            std::fs::write(project.join(path), text).unwrap();
        }
        for (path, target) in case.links {
            std::os::unix::fs::symlink(target, project.join(path)).unwrap();
        }
        if case.lock {
            let locked = Command::new(lsc_stage_2())
                .current_dir(&project)
                .args(["pkg", "lock", case.arg])
                .checked_output();
            assert!(
                locked.status.success(),
                "{}: lsc pkg lock: {}",
                case.name,
                String::from_utf8_lossy(&locked.stderr)
            );
        }
        let lsc_says = case.lsc;
        let lsc_unbound = within_limit(
            Command::new(lsc_unbound()).current_dir(&project).args(["--check", case.arg]),
            FILE_LIMIT,
            "lsc",
        )
        .unwrap();
        let stdout = String::from_utf8_lossy(&lsc_unbound.stdout);
        let stderr = String::from_utf8_lossy(&lsc_unbound.stderr);
        let first = stdout.lines().next().unwrap_or("");
        let (want, got) = match case.aside {
            Some(form) => (format!("{}: stands aside: {form}", case.arg), first.to_string()),
            None if lsc_says.is_empty() => (format!("{}: passes", case.arg), first.to_string()),
            None => (
                lsc_says.to_string(),
                stderr
                    .lines()
                    .next()
                    .map(|line| line.strip_prefix("CompileError: ").unwrap_or(line))
                    .unwrap_or("")
                    .to_string(),
            ),
        };
        if want != got || lsc_unbound.status.success() != (case.aside.is_some() || lsc_says.is_empty()) {
            failures.push(format!("{}: lsc says {got:?}, not {want:?}\n{stdout}{stderr}", case.name));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    let _ = std::fs::remove_dir_all(&directory);
}
