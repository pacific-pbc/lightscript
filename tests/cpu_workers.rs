//! The CPU workers a program starts: the CPUs it may run on, capped
//! by the cgroup v2 CPU quota of its cgroup and each ancestor, by LSC_RESERVED_JOBS
//! (else PICK_JOBS) and by a ceiling of 64, or LSC_CPU_WORKERS (runtime/tasks.lsc's
//! `workerCount`).
//!
//! The tests run the program on the host as it is: its affinity, and its
//! cgroup's quota where one is set. They read both a second way here, and
//! check the program's LSC_CPU_WORKERS_LOG line against that reading.
//! `taskset` gives a smaller CPU set where it is on PATH. Setting a quota
//! needs root or a systemd bus, so a quota smaller than the CPUs, a
//! parent's tighter quota and a fractional one were the Rust lsc's unit
//! test `the_worker_count_takes_the_tightest_cgroup_quota_and_the_override`
//! (src/runtime_units.rs, on a cgroup tree of its own), which went with its
//! sources.
//!
//! The program is built by the lsc under test. With the Rust lsc, the
//! program got a `pthread_create` of its own, spliced into its LLVM IR, which
//! wrote a line for each thread the scheduler asked for and could refuse
//! threads past a count; an lsc2 program links no C library and starts its
//! threads with clone(2) (runtime/linux.lsc, `threadCreate`), so the tests
//! no longer count thread starts, and the partial-start test
//! (`two_threads_run_the_program_whatever_the_override`) went
//! with the Rust lsc. The log line and the warnings,
//! which name the count, are still checked whole.
#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::OnceLock;

/// A thousand tasks at once, a task that sends on a channel of one slot,
/// and a file read, which runs on an I/O thread.
const SOURCE: &str = "\
fn work(i: int in 0..999) -> int in 1..1000:
  i + 1

fn produce(ch: Channel<int in 1..100>):
  let i = 1
  while i <= 100:
    _ <= ch.send(i)
    now i = i + 1
  now ch.close()

fn main[fs, log, task]():
  mut pending: List<Task<int in 1..1000>> = []
  let i = 0
  while i < 1000:
    now pending.push(task work(i))
    now i = i + 1
  let total = 0
  for value in pending.await:
    now total = total.add(value, saturate)
  print(total)
  ch = Channel<int in 1..100>(capacity: 1)
  p = task produce(ch)
  let received = 0
  while v <:= ch.receive():
    now received = received.add(v, saturate)
  await p
  print(received)
  t <= fs.readTextStrict(\"in.txt\")
  if t:
    | is IoError: print(\"error \" + t.message)
    | is str: print(\"read \" + t)
";

/// What `SOURCE` prints.
const PRINTS: &str = "500500\n5050\nread hello\n";

/// `SOURCE`, built by the lsc under test (a dev build: `print` works only
/// there), in a folder of this process that holds in.txt.
fn build() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cpu-workers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("in.txt"), "hello").unwrap();
    let source = dir.join("program.lsc");
    std::fs::write(&source, SOURCE).unwrap();
    let exe = dir.join("program");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", source.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "lsc build: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

/// The program, built once per process.
fn program() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(build)
}

/// `program` started with `cpus` (a `taskset -c` list) and `vars`, and none
/// of the sizing variables of the test's own environment (PICK_JOBS among
/// them, which the cargo runner sets under a pick).
fn start(exe: &Path, cpus: Option<&str>, vars: &[(&str, &str)]) -> Child {
    let mut command = match cpus {
        Some(list) => {
            let mut command = Command::new("taskset");
            command.args(["-c", list]).arg(exe);
            command
        }
        None => Command::new(exe),
    };
    command
        .current_dir(exe.parent().unwrap())
        .env_remove("LSC_CPU_WORKERS")
        .env_remove("LSC_CPU_WORKERS_LOG")
        .env_remove("PICK_JOBS")
        .env_remove("LSC_RESERVED_JOBS")
        .envs(vars.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.spawn().unwrap()
}

fn run(exe: &Path, cpus: Option<&str>, vars: &[(&str, &str)]) -> Output {
    start(exe, cpus, vars).wait_with_output().unwrap()
}

/// The run printed `PRINTS`, and its stderr is `stderr`. `workers`, the
/// count the run should size its pool to, shows in `stderr`'s log line
/// where the test asks for one; the thread starts are no longer counted
/// (see the top of this file).
fn ran(output: &Output, workers: usize, stderr: &str, label: &str) {
    assert!(output.status.success(), "{label}: {output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), PRINTS, "{label}");
    assert_eq!(String::from_utf8_lossy(&output.stderr), stderr, "{label}: {workers} workers");
}

unsafe extern "C" {
    fn sched_getaffinity(pid: i32, size: usize, mask: *mut u64) -> i32;
}

/// The CPUs this process may run on, by number.
fn affinity() -> Vec<usize> {
    let mut mask = [0u64; 128];
    // SAFETY: the mask is 1,024 writable bytes, as the size says.
    let got = unsafe { sched_getaffinity(0, std::mem::size_of_val(&mask), mask.as_mut_ptr()) };
    assert_eq!(got, 0, "sched_getaffinity: {}", std::io::Error::last_os_error());
    (0..mask.len() * 64).filter(|cpu| mask[cpu / 64] >> (cpu % 64) & 1 == 1).collect()
}

/// A mountinfo path as written, with each `\` and 3 octal digits read back
/// (proc(5)); None where an escape is malformed.
fn unescape(field: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = field.as_bytes();
    while let [first, tail @ ..] = rest {
        if *first == b'\\' {
            let digits = std::str::from_utf8(tail.get(..3)?).ok()?;
            bytes.push(u8::try_from(u32::from_str_radix(digits, 8).ok()?).ok()?);
            rest = &tail[3..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
}

/// The cgroup2 mount point that holds the cgroup `path`, and `path` below
/// that mount's root, with no last "/": the first line of
/// /proc/self/mountinfo whose type is cgroup2 and whose root is "/", `path`
/// or a directory above it.
fn cgroup_mount(path: &str) -> Option<(String, String)> {
    let table = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    table.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(' ').collect();
        let dash = fields.iter().position(|field| *field == "-")?;
        if fields.get(dash + 1) != Some(&"cgroup2") || fields.len() < 5 {
            return None;
        }
        let (root, mount) = (unescape(fields[3])?, unescape(fields[4])?);
        let below = if root == "/" {
            path
        } else {
            path.strip_prefix(root.as_str()).filter(|rest| rest.is_empty() || rest.starts_with('/'))?
        };
        let below = below.trim_end_matches('/');
        (!below.split('/').any(|name| name == "..")).then(|| (mount, below.to_string()))
    })
}

/// The tightest cgroup v2 CPU limit of this process's cgroup and each
/// ancestor, up to its cgroup2 mount, the deepest of equal ones:
/// ceil(quota / period), the quota, the period and the directory. The
/// program runs in the same cgroup.
fn quota() -> Option<(usize, u64, u64, String)> {
    let membership = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = membership.lines().find_map(|line| line.strip_prefix("0::"))?;
    if !path.starts_with('/') {
        return None;
    }
    let (mount, below) = cgroup_mount(path)?;
    let mut prefix = below.as_str();
    let mut tightest: Option<(usize, u64, u64, String)> = None;
    loop {
        let dir = format!("{mount}{prefix}");
        let text = std::fs::read_to_string(format!("{dir}/cpu.max")).unwrap_or_default();
        let words: Vec<&str> = text.split_whitespace().collect();
        if let [quota, period] = words[..]
            && let (Ok(quota), Ok(period)) = (quota.parse::<u64>(), period.parse::<u64>())
            && quota > 0
            && period > 0
        {
            let limit = quota.div_ceil(period) as usize;
            if tightest.as_ref().is_none_or(|(so_far, ..)| limit < *so_far) {
                tightest = Some((limit, quota, period, dir));
            }
        }
        if prefix.is_empty() {
            break;
        }
        prefix = &prefix[..prefix.rfind('/').unwrap()];
    }
    tightest
}

/// The default count for `cpus` CPUs: capped at the quota's limit and at
/// `CEILING`, but at no fewer than 2 unless the CPUs are fewer.
fn default_workers(cpus: usize) -> usize {
    workers_under(cpus, None)
}

/// runtime/tasks.lsc's `workersCeiling`.
const CEILING: usize = 64;

/// The default for `cpus` CPUs under a PICK_JOBS of `jobs`: the CPUs
/// capped by the cgroup quota, the jobs and `CEILING`, the cap at least 2.
fn workers_under(cpus: usize, jobs: Option<usize>) -> usize {
    let mut cap = CEILING;
    if let Some((limit, ..)) = quota() {
        cap = cap.min(limit);
    }
    if let Some(jobs) = jobs {
        cap = cap.min(jobs);
    }
    cpus.max(1).min(cap.max(2))
}

/// The LSC_CPU_WORKERS_LOG line for `cpus` CPUs and `override_word`.
fn log_line(workers: usize, cpus: usize, override_word: &str) -> String {
    log_line_jobs(workers, cpus, override_word, "none")
}

/// `log_line` with PICK_JOBS's word `jobs`.
fn log_line_jobs(workers: usize, cpus: usize, override_word: &str, jobs: &str) -> String {
    let (quota, period, cgroup) = match quota() {
        Some((_, quota, period, dir)) => (quota.to_string(), period.to_string(), dir),
        None => ("none".into(), "none".into(), "none".into()),
    };
    format!(
        "lsc: cpu workers={workers} affinity={cpus} quota={quota} period={period} cgroup={cgroup} override={override_word} pick_jobs={jobs} ceiling={CEILING}\n"
    )
}

/// The first two CPUs of the affinity, as a `taskset -c` list, where
/// `taskset` is on PATH and there are two.
fn two_cpus() -> Option<String> {
    let cpus = affinity();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let taskset = std::env::split_paths(&path).any(|dir| dir.join("taskset").is_file());
    if !taskset || cpus.len() < 2 {
        eprintln!("no taskset on PATH, or fewer than 2 CPUs: the CPU set case is skipped");
        return None;
    }
    Some(format!("{},{}", cpus[0], cpus[1]))
}

/// With no override, the program starts the host's default count of
/// workers, and its log line names the inputs: on a build host, 64 CPUs and no
/// quota; under CI's 16-CPU quota, 16 workers. Under `taskset` with two
/// CPUs, it starts 2.
#[test]
fn the_default_is_the_cpus_capped_by_the_cgroup_quota() {
    let cpus = affinity().len();
    let workers = default_workers(cpus);
    let output = run(program(), None, &[("LSC_CPU_WORKERS_LOG", "1")]);
    ran(&output, workers, &log_line(workers, cpus, "none"), "the host's CPUs");
    let output = run(program(), None, &[]);
    ran(&output, workers, "", "the host's CPUs, no log");
    if let Some(list) = two_cpus() {
        let workers = default_workers(2);
        let output = run(program(), Some(&list), &[("LSC_CPU_WORKERS_LOG", "1")]);
        ran(&output, workers, &log_line(workers, 2, "none"), "two CPUs");
    }
}

/// PICK_JOBS, a host reservation's jobs, caps the default, at no
/// fewer than 2 unless the CPUs are fewer; a value that is not a whole
/// number from 1 to 8192 is no cap; LSC_CPU_WORKERS still overrides it.
#[test]
fn pick_jobs_caps_the_default() {
    let cpus = affinity().len();
    for jobs in [1, 3, 8] {
        let value = jobs.to_string();
        let workers = workers_under(cpus, Some(jobs));
        let output = run(program(), None, &[("PICK_JOBS", &value), ("LSC_CPU_WORKERS_LOG", "1")]);
        ran(&output, workers, &log_line_jobs(workers, cpus, "none", &value), &format!("PICK_JOBS={value}"));
    }
    for value in ["abc", "0", "8193"] {
        let workers = default_workers(cpus);
        let output = run(program(), None, &[("PICK_JOBS", value), ("LSC_CPU_WORKERS_LOG", "1")]);
        ran(&output, workers, &log_line(workers, cpus, "none"), &format!("PICK_JOBS={value}"));
    }
    let output =
        run(program(), None, &[("PICK_JOBS", "3"), ("LSC_CPU_WORKERS", "9"), ("LSC_CPU_WORKERS_LOG", "1")]);
    ran(&output, 9, &log_line_jobs(9, cpus, "9", "3"), "PICK_JOBS=3 with LSC_CPU_WORKERS=9");
}

/// LSC_RESERVED_JOBS caps the default as PICK_JOBS does, and wins over it
/// where both are set (an invalid LSC_RESERVED_JOBS is no cap, and does not
/// fall back to PICK_JOBS); PICK_JOBS alone still caps, as an older host sets it.
#[test]
fn lsc_reserved_jobs_caps_the_default() {
    let cpus = affinity().len();
    for jobs in [1, 3, 8] {
        let value = jobs.to_string();
        let workers = workers_under(cpus, Some(jobs));
        let output = run(program(), None, &[("LSC_RESERVED_JOBS", &value), ("LSC_CPU_WORKERS_LOG", "1")]);
        ran(
            &output,
            workers,
            &log_line_jobs(workers, cpus, "none", &value),
            &format!("LSC_RESERVED_JOBS={value}"),
        );
    }
    // Both set: the new name wins, whichever is smaller.
    for (new, old) in [("3", "8"), ("8", "3")] {
        let workers = workers_under(cpus, new.parse().ok());
        let vars = [("LSC_RESERVED_JOBS", new), ("PICK_JOBS", old), ("LSC_CPU_WORKERS_LOG", "1")];
        let output = run(program(), None, &vars);
        ran(
            &output,
            workers,
            &log_line_jobs(workers, cpus, "none", new),
            &format!("LSC_RESERVED_JOBS={new} PICK_JOBS={old}"),
        );
    }
    // An empty new name is unset, so the older one holds.
    let workers = workers_under(cpus, Some(3));
    let vars = [("LSC_RESERVED_JOBS", ""), ("PICK_JOBS", "3"), ("LSC_CPU_WORKERS_LOG", "1")];
    let output = run(program(), None, &vars);
    ran(
        &output,
        workers,
        &log_line_jobs(workers, cpus, "none", "3"),
        "an empty LSC_RESERVED_JOBS, PICK_JOBS=3",
    );
    for value in ["abc", "0", "8193"] {
        let workers = default_workers(cpus);
        let output = run(program(), None, &[("LSC_RESERVED_JOBS", value), ("LSC_CPU_WORKERS_LOG", "1")]);
        ran(&output, workers, &log_line(workers, cpus, "none"), &format!("LSC_RESERVED_JOBS={value}"));
    }
    // An invalid new name beside a valid old one: still no cap, with no
    // fallback to PICK_JOBS.
    for value in ["abc", "0", "8193"] {
        let workers = default_workers(cpus);
        let vars = [("LSC_RESERVED_JOBS", value), ("PICK_JOBS", "3"), ("LSC_CPU_WORKERS_LOG", "1")];
        let output = run(program(), None, &vars);
        ran(
            &output,
            workers,
            &log_line(workers, cpus, "none"),
            &format!("LSC_RESERVED_JOBS={value} PICK_JOBS=3"),
        );
    }
}

/// LSC_CPU_WORKERS sets the count, above or below the default; with 1, a
/// thousand tasks, a channel and a file read still finish.
#[test]
fn the_override_sets_the_workers() {
    let cpus = affinity().len();
    for workers in [1, 3, 9] {
        let value = workers.to_string();
        let output = run(program(), None, &[("LSC_CPU_WORKERS", &value), ("LSC_CPU_WORKERS_LOG", "1")]);
        ran(&output, workers, &log_line(workers, cpus, &value), &format!("LSC_CPU_WORKERS={value}"));
    }
    if let Some(list) = two_cpus() {
        let output = run(program(), Some(&list), &[("LSC_CPU_WORKERS", "5")]);
        ran(&output, 5, "", "LSC_CPU_WORKERS=5 on two CPUs");
    }
}

/// An LSC_CPU_WORKERS that is not a whole number from 1 to 8192 writes one
/// line, and the default holds.
#[test]
fn an_invalid_override_says_so_and_the_default_holds() {
    let cpus = affinity().len();
    let workers = default_workers(cpus);
    for value in ["abc", "0", "8193", "-2", "2.5"] {
        let output = run(program(), None, &[("LSC_CPU_WORKERS", value)]);
        let line = format!(
            "lsc: LSC_CPU_WORKERS={value} is not a whole number from 1 to 8192; using the default, {workers}\n"
        );
        ran(&output, workers, &line, &format!("LSC_CPU_WORKERS={value}"));
    }
    // An empty value is no value.
    let output = run(program(), None, &[("LSC_CPU_WORKERS", "")]);
    ran(&output, workers, "", "LSC_CPU_WORKERS empty");
}

/// Of an LSC_CPU_WORKERS longer than 64 bytes, the warning shows the first
/// 64 and "...", so the reason and the default always show, and the
/// program runs. A value of 100,000 bytes once wrote past the warning's
/// 4,096-byte line on the stack where `put` lost its bound; the unit test's
/// log line from a 4,087-byte cgroup path now holds that bound.
#[test]
fn a_long_invalid_override_is_cut_to_64_bytes() {
    let cpus = affinity().len();
    let workers = default_workers(cpus);
    let value = "a".repeat(100_000);
    let output = run(program(), None, &[("LSC_CPU_WORKERS", &value)]);
    let line = format!(
        "lsc: LSC_CPU_WORKERS={}... is not a whole number from 1 to 8192; using the default, {workers}\n",
        "a".repeat(64)
    );
    ran(&output, workers, &line, "a 100,000-byte LSC_CPU_WORKERS");
}

/// Processes that run at once each size their own pool, from their own
/// CPU set: eight at the default, half of them under `taskset`.
#[test]
fn independent_processes_each_size_their_own_pool() {
    let cpus = affinity().len();
    let list = two_cpus();
    let children: Vec<(Child, usize)> = (0..8)
        .map(|index| match &list {
            Some(list) if index % 2 == 1 => (start(program(), Some(list), &[]), default_workers(2)),
            _ => (start(program(), None, &[]), default_workers(cpus)),
        })
        .collect();
    for (index, (child, workers)) in children.into_iter().enumerate() {
        let output = child.wait_with_output().unwrap();
        ran(&output, workers, "", &format!("process {index}"));
    }
}
