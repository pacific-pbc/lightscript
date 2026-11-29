//! Slice S2 (gap 8, the cgroup reads): the `env.host` leaf, which whole `env` holds, with
//! `env.memory()`, `env.load()`, `env.bootMs()` and `env.limits()`
//! (docs/reference.md, "Host facts", item 8).
//!
//! 1. Natively on Linux, each reading agrees with /proc/meminfo,
//!    /proc/loadavg, /proc/stat and this process's cgroup v2 files, which
//!    the test reads itself, independently of the program.
//! 2. `env.host` alone holds the host's facts and none of the
//!    environment's entries; `env` holds the leaf; `env.hostname()` and
//!    `env.cpuCount()` work under either.
//! 3. Each waits; the raw `env.hostRead` is no operation outside the
//!    hidden module; node refuses the four with a compile error.
//! 4. `--grant env.host` grants `main` the leaf, and under
//!    `--os-sandbox` the reads still work; `proc.grantsOf`
//!    takes the name.
//! 5. macOS's route, sysctl, builds for macOS arm64 everywhere
//!    (`macos_builds`); on a Mac, `it_reads_sysctl_on_macos` runs it
//!    natively and holds each reading to `sysctl` read right after.
//!
//! 6. Under a ptrace tracer that puts faults into the runtime's own reads
//!    (Linux x86_64 and arm64): a level's file that fails is the call's
//!    error and one that is absent is none; a move to another cgroup
//!    during the walk, and a /proc/self/cgroup read that fills its buffer
//!    with no `0::` line, are errors.
//!
//!    So too a `0::` line cut by the end of the read, a directory too
//!    long for the path or with no room for a file's name after it, and
//!    a membership or mount table that fails to open.
//!
//! 7. A child confined to `env.host` alone reads on each start route:
//!    plain, beside `nice:` and beside `contain: true`; one confined with
//!    `env` reads, and one confined with no grant is refused.
//!
//! Eighteen tests: seventeen run on Linux, and the Mac's one only on macOS.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("env_host")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// Each reading as lines `<name> <value>`, or `<name> error <message>`.
/// `main` lists `env` whole; `limits` is read through a function that
/// lists the leaf alone.
const READ: &str = r#"fn hostOnly[env.host]() -> HostLimits | IoError:
  l <= env.limits()
  l

fn shown(value: int | null) -> str:
  if v := value: return v.text()
  "null"

fn main[env, log]():
  m <= env.memory()
  if m is IoError:
    _ <= log.out(f'memory error ${m.message}')
  else:
    _ <= log.out(f'total ${m.totalBytes}')
    _ <= log.out(f'available ${m.availableBytes}')
    _ <= log.out(f'swap_total ${m.swapTotalBytes}')
    _ <= log.out(f'swap_used ${m.swapUsedBytes}')
    _ <= log.out(f'pressure ${m.pressure ?: "null"}')
  l <= env.load()
  if l is IoError:
    _ <= log.out(f'load error ${l.message}')
  else:
    _ <= log.out(f'load ${l.oneMinute} ${l.fiveMinutes} ${l.fifteenMinutes}')
  b <= env.bootMs()
  if b is IoError: _ <= log.out(f'boot error ${b.message}') else: _ <= log.out(f'boot ${b}')
  c <= hostOnly[env.host]()
  if c is IoError:
    _ <= log.out(f'limits error ${c.message}')
  else:
    _ <= log.out(f'memory_max ${shown(c.memoryMaxBytes)}')
    _ <= log.out(f'memory_current ${shown(c.memoryCurrentBytes)}')
    _ <= log.out(f'cpu_quota ${shown(c.cpuQuotaUs)}')
    _ <= log.out(f'cpu_period ${shown(c.cpuPeriodUs)}')
    _ <= log.out(f'pids_max ${shown(c.pidsMax)}')
  _ <= log.out(f'cpus ${env.cpuCount()}')
"#;

/// The value of the line that starts `name `.
fn value<'a>(stdout: &'a str, name: &str) -> &'a str {
    let prefix = format!("{name} ");
    stdout
        .lines()
        .find_map(|l| l.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("no `{name}` line in:\n{stdout}"))
}

fn number(stdout: &str, name: &str) -> i64 {
    let v = value(stdout, name);
    v.parse().unwrap_or_else(|_| panic!("`{name}` is `{v}`:\n{stdout}"))
}

/// /proc/meminfo's `name` line in bytes.
#[cfg(target_os = "linux")]
fn meminfo(name: &str) -> i64 {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap();
    let line = text.lines().find(|l| l.starts_with(&format!("{name}:"))).unwrap();
    let kb = line[name.len() + 1..].trim().strip_suffix(" kB").unwrap();
    kb.trim().parse::<i64>().unwrap() * 1024
}

/// The cgroup v2 limits as the reference says, read here from this process's
/// own cgroup (the program the test runs is its child, in the same
/// cgroup): /proc/self/cgroup's `0::` path under the first cgroup2 mount
/// of /proc/self/mountinfo whose root holds it; then over the levels from
/// the group up to the mount, the least memory.max and pids.max, the
/// cpu.max that gives the fewest CPUs, and the group's memory.current.
/// "max" is i64::MAX; None where no level has the file.
#[cfg(target_os = "linux")]
struct Limits {
    memory_max: Option<i64>,
    memory_current: Option<i64>,
    cpu: Option<(i64, i64)>,
    pids_max: Option<i64>,
}

/// A mountinfo field read back from the kernel's `\ooo` escapes.
#[cfg(target_os = "linux")]
fn unescaped(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&field[i + 1..i + 4], 8)
        {
            out.push(v);
            i += 4;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The directory of this process's cgroup as the mount table shows it,
/// and the mount point, or None.
#[cfg(target_os = "linux")]
fn own_cgroup_dir() -> Option<(PathBuf, PathBuf)> {
    let groups = std::fs::read_to_string("/proc/self/cgroup").unwrap();
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
    cgroup_dir_in(&groups, &mounts)
}

/// `own_cgroup_dir` on the given /proc/self/cgroup and mountinfo text: the
/// first cgroup2 mount that holds the membership path.
#[cfg(target_os = "linux")]
fn cgroup_dir_in(groups: &str, mounts: &str) -> Option<(PathBuf, PathBuf)> {
    let path = groups.lines().find_map(|l| l.strip_prefix("0::"))?.to_string();
    for line in mounts.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let Some(dash) = fields.iter().position(|f| *f == "-") else { continue };
        if fields.get(dash + 1) != Some(&"cgroup2") || fields.len() < 5 {
            continue;
        }
        let root = unescaped(fields[3]);
        let mount = PathBuf::from(unescaped(fields[4]));
        let below = if root == "/" {
            path.clone()
        } else if path == root {
            String::new()
        } else if let Some(rest) = path.strip_prefix(&format!("{root}/")) {
            format!("/{rest}")
        } else {
            continue;
        };
        let mut dir = mount.clone();
        for n in below.split('/').filter(|n| !n.is_empty()) {
            dir.push(n);
        }
        return Some((dir, mount));
    }
    None
}

#[cfg(target_os = "linux")]
fn own_limits() -> Limits {
    let mut limits = Limits { memory_max: None, memory_current: None, cpu: None, pids_max: None };
    let Some((own, mount)) = own_cgroup_dir() else { return limits };
    let limit = |t: &str| if t.trim() == "max" { i64::MAX } else { t.trim().parse::<i64>().unwrap() };
    let mut dir = own.clone();
    loop {
        if let Ok(t) = std::fs::read_to_string(dir.join("memory.max")) {
            let v = limit(&t);
            limits.memory_max = Some(limits.memory_max.map_or(v, |m| m.min(v)));
        }
        if dir == own
            && let Ok(t) = std::fs::read_to_string(dir.join("memory.current"))
        {
            limits.memory_current = Some(t.trim().parse().unwrap());
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("cpu.max")) {
            let words: Vec<&str> = t.split_whitespace().collect();
            let (q, p) = (limit(words[0]), words[1].parse::<i64>().unwrap());
            let tighter = match limits.cpu {
                None => true,
                Some((hq, hp)) => (q as i128) * (hp as i128) < (hq as i128) * (p as i128),
            };
            if tighter {
                limits.cpu = Some((q, p));
            }
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("pids.max")) {
            let v = limit(&t);
            limits.pids_max = Some(limits.pids_max.map_or(v, |m| m.min(v)));
        }
        if dir == mount || !dir.pop() {
            break;
        }
    }
    limits
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn shown(v: Option<i64>) -> String {
    v.map_or("null".to_string(), |n| n.to_string())
}

#[cfg(target_os = "linux")]
#[test]
fn it_agrees_with_proc_and_the_cgroup_files() {
    let dir = fresh("agrees");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let run = Command::new(dir.join("main")).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    assert!(!stdout.contains(" error "), "{stdout}");

    // Memory: the totals are fixed; what is available and the swap in use
    // move between the program's read and this one, so within 512 MiB.
    assert_eq!(number(&stdout, "total"), meminfo("MemTotal"), "{stdout}");
    assert_eq!(number(&stdout, "swap_total"), meminfo("SwapTotal"), "{stdout}");
    let available = number(&stdout, "available");
    assert!(available > 0 && available <= number(&stdout, "total"), "{stdout}");
    assert!((available - meminfo("MemAvailable")).abs() <= 512 << 20, "{stdout}");
    let used = meminfo("SwapTotal") - meminfo("SwapFree");
    assert!((number(&stdout, "swap_used") - used).abs() <= 512 << 20, "{stdout}");
    assert_eq!(value(&stdout, "pressure"), "null", "{stdout}");

    // Load: three averages, each within 25% (or 2) of /proc/loadavg's now.
    let loads: Vec<f64> = value(&stdout, "load").split(' ').map(|v| v.parse().unwrap()).collect();
    let file = std::fs::read_to_string("/proc/loadavg").unwrap();
    let theirs: Vec<f64> = file.split_whitespace().take(3).map(|v| v.parse().unwrap()).collect();
    assert_eq!(loads.len(), 3, "{stdout}");
    for (mine, theirs) in loads.iter().zip(&theirs) {
        assert!(*mine >= 0.0 && (mine - theirs).abs() <= (theirs * 0.25).max(2.0), "{stdout}{file}");
    }

    // Boot: /proc/stat's btime, in ms, exactly.
    let stat = std::fs::read_to_string("/proc/stat").unwrap();
    let btime: i64 = stat.lines().find_map(|l| l.strip_prefix("btime ")).unwrap().trim().parse().unwrap();
    assert_eq!(number(&stdout, "boot"), btime * 1000, "{stdout}");

    // Limits: the same rule, read here.
    let limits = own_limits();
    assert_eq!(value(&stdout, "memory_max"), shown(limits.memory_max), "{stdout}");
    assert_eq!(value(&stdout, "pids_max"), shown(limits.pids_max), "{stdout}");
    assert_eq!(value(&stdout, "cpu_quota"), shown(limits.cpu.map(|c| c.0)), "{stdout}");
    assert_eq!(value(&stdout, "cpu_period"), shown(limits.cpu.map(|c| c.1)), "{stdout}");
    match limits.memory_current {
        None => assert_eq!(value(&stdout, "memory_current"), "null", "{stdout}"),
        Some(now) => {
            let theirs = number(&stdout, "memory_current");
            assert!(theirs > 0 && (theirs - now).abs() <= 1 << 30, "{theirs} vs {now}\n{stdout}");
        }
    }
    assert!(number(&stdout, "cpus") >= 1, "{stdout}");
    eprintln!("env_host: the program read:\n{stdout}");
}

/// Under the OS sandbox with `env.host` alone granted, the reads work.
#[cfg(target_os = "linux")]
#[test]
fn it_reads_under_the_os_sandbox_with_the_leaf_alone() {
    let dir = fresh("sandbox");
    let source = "fn main[env.host, log]():\n  m <= env.memory()\n  l <= env.load()\n  b <= env.bootMs()\n  c <= env.limits()\n  ok = m is HostMemory and l is LoadAverages and b is int and c is HostLimits\n  if m is IoError: _ <= log.out(f'memory ${m.message}')\n  if l is IoError: _ <= log.out(f'load ${l.message}')\n  if b is IoError: _ <= log.out(f'boot ${b.message}')\n  if c is IoError: _ <= log.out(f'limits ${c.message}')\n  _ <= log.out(f'read ${ok} ${env.hostname() is str} ${env.cpuCount() >= 1}')\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let plain = lsc(&dir, &["run", "--grant", "env.host", "--grant", "log", "main.lsc"]);
    let stdout = text(&plain.stdout);
    assert!(plain.status.success(), "{stdout}{}", text(&plain.stderr));
    assert!(stdout.contains("read true true true\n"), "{stdout}");
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("read true true true\n"), "{stdout}{}", text(&out.stderr));
}

/// A child started with `confine:` holding `env.host` alone reads the
/// host's facts on each start route: plain, beside `nice:` (the settings
/// route) and beside `contain: true`, so each route passes bit 9 to the
/// sandbox. A child confined with whole `env` reads them too, and one
/// confined with no grant is refused them (permission denied). A failed
/// cgroup prerequisite probe (`containment_missing`) fails the test when
/// LSC_REQUIRE_CGROUP=1; otherwise the parent omits the contained start
/// and still checks the plain and nice routes. When the probe succeeds,
/// every contained start or wait error fails the test.
#[cfg(target_os = "linux")]
#[test]
fn a_confined_child_reads_on_each_start_route() {
    let missing = containment_missing();
    if let Some(why) = &missing {
        let required = std::env::var_os("LSC_REQUIRE_CGROUP").is_some_and(|v| v == "1");
        assert!(!required, "containment prerequisite probe failed ({why}), and LSC_REQUIRE_CGROUP=1 is set");
        eprintln!("the contained start is omitted because its cgroup prerequisite probe failed: {why}");
    }
    let dir = fresh("routes");
    let child_source = "fn main[env.host, log]():\n  m <= env.memory()\n  l <= env.load()\n  b <= env.bootMs()\n  if m is IoError: _ <= log.out(f'memory ${m.message}')\n  if l is IoError: _ <= log.out(f'load ${l.message}')\n  if b is IoError: _ <= log.out(f'boot ${b.message}')\n  _ <= log.out(f'read ${m is HostMemory and l is LoadAverages and b is int}')\n";
    std::fs::write(dir.join("child.lsc"), child_source).unwrap();
    let child = dir.join("child");
    let out = lsc(&dir, &["build", "child.lsc", "-o", child.to_str().unwrap()]);
    assert!(out.status.success(), "child build: {}", text(&out.stderr));
    // The contained start, only where its prerequisite probe passed.
    let contained = if missing.is_none() {
        format!(
            "  c <= proc.start(\"{child}\", args: [], confine: g, contain: true, stdout: \"{dir}/contained\")\n  await ran(\"contained\", c)\n",
            child = child.display(),
            dir = dir.display(),
        )
    } else {
        String::new()
    };
    let parent = format!(
        r#"fn ran[proc, log](name: str, started: Process | IoError):
  if started is IoError:
    _ <= log.out(f'${{name}} start ${{started.message}}')
    return
  s <= started.wait()
  if s is IoError: _ <= log.out(f'${{name}} wait ${{s.message}}')

fn main[proc, log, fs.write]():
  g = proc.grantsOf(["env.host"], best_effort: false)
  if g is IoError:
    _ <= log.out(f'grants ${{g.message}}')
    return
  a <= proc.start("{child}", args: [], confine: g, stdout: "{dir}/plain")
  await ran("plain", a)
  b <= proc.start("{child}", args: [], confine: g, nice: 19, stdout: "{dir}/niced")
  await ran("niced", b)
{contained}  whole = proc.grantsOf(["env"], best_effort: false)
  if whole is IoError:
    _ <= log.out(f'grants ${{whole.message}}')
    return
  d <= proc.start("{child}", args: [], confine: whole, stdout: "{dir}/whole")
  await ran("whole", d)
  none = proc.grantsOf([], best_effort: false)
  if none is IoError:
    _ <= log.out(f'grants ${{none.message}}')
    return
  e <= proc.start("{child}", args: [], confine: none, stdout: "{dir}/none")
  await ran("none", e)
"#,
        child = child.display(),
        dir = dir.display(),
        contained = contained,
    );
    std::fs::write(dir.join("main.lsc"), parent).unwrap();
    let out = lsc(&dir, &["run", "main.lsc"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    assert!(!stdout.contains("grants "), "{stdout}");
    for name in ["plain", "niced", "whole"] {
        assert!(!stdout.contains(&format!("{name} ")), "{stdout}");
        assert_eq!(read(name), "read true\n", "{name}:\n{stdout}");
    }
    // With no grant at all the sandbox gives the child none of the files.
    assert!(!stdout.contains("none "), "{stdout}");
    let none = read("none");
    assert!(none.ends_with("read false\n"), "none:\n{none}\n{stdout}");
    assert!(
        none.lines().any(|l| l.starts_with("memory ") && l.contains("permission denied")),
        "none:\n{none}"
    );
    if missing.is_none() {
        assert!(!stdout.contains("contained "), "{stdout}");
        assert_eq!(read("contained"), "read true\n", "contained:\n{stdout}");
    } else {
        assert!(!dir.join("contained").exists(), "the contained start ran:\n{stdout}");
    }
}

/// Checks whether a child cgroup with cgroup.kill can be created at the
/// /sys/fs/cgroup path used by containMake; a successful probe does not
/// guarantee that the subsequent start succeeds. `None` where it can, else
/// why not. As tests/proc_contain.rs's `writable_cgroup`, it probes
/// /sys/fs/cgroup plus the membership path, as runtime/processes.lsc does,
/// not the mount `own_cgroup_dir` picks from mountinfo.
#[cfg(target_os = "linux")]
fn containment_missing() -> Option<String> {
    containment_missing_at(Path::new("/sys/fs/cgroup"), Path::new("/proc/self/cgroup"))
}

/// `containment_missing` with `root` standing for /sys/fs/cgroup and
/// `groups_file` for /proc/self/cgroup. It checks `root`'s
/// cgroup.controllers before it reads `groups_file`, as
/// tests/proc_contain.rs's `own_cgroup` does, and a file it can't read is
/// a reason, not a panic.
#[cfg(target_os = "linux")]
fn containment_missing_at(root: &Path, groups_file: &Path) -> Option<String> {
    if !root.join("cgroup.controllers").is_file() {
        return Some(format!("no cgroup v2 at {}", root.display()));
    }
    let groups = match std::fs::read_to_string(groups_file) {
        Ok(text) => text,
        Err(e) => return Some(format!("{} can't be read: {e}", groups_file.display())),
    };
    let Some(own) = containment_dir_in(&groups, root) else {
        return Some(format!("no cgroup v2 membership in {}", groups_file.display()));
    };
    let probe = own.join(format!("env-host-probe-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir(&probe) {
        return Some(format!("{} takes no child cgroup from this user: {e}", own.display()));
    }
    let kill = probe.join("cgroup.kill").is_file();
    std::fs::remove_dir(&probe).unwrap();
    if !kill {
        return Some("this kernel has no cgroup.kill (Linux 5.14)".to_string());
    }
    None
}

/// The cgroup folder `contain: true` makes its child cgroup in: `root`
/// (/sys/fs/cgroup) plus the `0::` membership path, whatever the mount
/// table says (runtime/processes.lsc, containMake's parent).
#[cfg(target_os = "linux")]
fn containment_dir_in(groups: &str, root: &Path) -> Option<PathBuf> {
    let path = groups.lines().find_map(|l| l.strip_prefix("0::"))?;
    let mut dir = root.to_path_buf();
    for n in path.split('/').filter(|n| !n.is_empty()) {
        dir.push(n);
    }
    Some(dir)
}

/// The containment probe makes its child cgroup in `root` (standing for
/// /sys/fs/cgroup) plus the membership path, and reads no mount table:
/// `containment_missing_at` is run on a fresh folder as `root`, with a
/// membership file of the test's own, checked only after cgroup.controllers. On the
/// same membership `cgroup_dir_in`, the limits tests' pick, gives the
/// first cgroup2 mount that holds it (here /mnt/ro or /mnt/alt), which
/// the probe does not use.
#[cfg(target_os = "linux")]
#[test]
fn the_containment_probe_uses_containments_path() {
    let groups = "0::/user.slice/a.scope\n";
    let base = fresh("probe");
    let root = base.join("root");
    std::fs::create_dir(&root).unwrap();
    let groups_file = base.join("cgroup");
    // No cgroup.controllers under root, and no membership file either:
    // the controllers are checked first, so the answer is no cgroup v2
    // there, with no read of the membership file.
    let why = containment_missing_at(&root, &groups_file).unwrap();
    assert_eq!(why, format!("no cgroup v2 at {}", root.display()));
    // cgroup.controllers but a membership file that can't be read.
    std::fs::write(root.join("cgroup.controllers"), "").unwrap();
    let why = containment_missing_at(&root, &groups_file).unwrap();
    assert!(why.starts_with(&format!("{} can't be read: ", groups_file.display())), "{why}");
    // No membership folder: the message names root plus the membership path.
    std::fs::write(&groups_file, groups).unwrap();
    let own = root.join("user.slice").join("a.scope");
    let why = containment_missing_at(&root, &groups_file).unwrap();
    assert!(why.starts_with(&format!("{} takes no child cgroup", own.display())), "{why}");
    // The membership folder there, on a plain file system: the probe makes
    // its child in it, finds no cgroup.kill and leaves nothing behind.
    std::fs::create_dir_all(&own).unwrap();
    let why = containment_missing_at(&root, &groups_file).unwrap();
    assert_eq!(why, "this kernel has no cgroup.kill (Linux 5.14)");
    assert_eq!(std::fs::read_dir(&own).unwrap().count(), 0);
    // A membership path ending in a space keeps it, as containMake does.
    let spaced = "0::/delegated \n";
    assert_eq!(containment_dir_in(spaced, &root).unwrap(), root.join("delegated "));
    std::fs::create_dir(root.join("delegated ")).unwrap();
    std::fs::write(&groups_file, spaced).unwrap();
    let why = containment_missing_at(&root, &groups_file).unwrap();
    assert_eq!(why, "this kernel has no cgroup.kill (Linux 5.14)");
    std::fs::write(&groups_file, "1:name=systemd:/x\n").unwrap();
    assert_eq!(
        containment_missing_at(&root, &groups_file).unwrap(),
        format!("no cgroup v2 membership in {}", groups_file.display())
    );
    // The limits tests' pick differs from the probe's folder: an earlier
    // cgroup2 mount at /mnt/ro, or only an alternate writable mount.
    let first_other = "30 1 0:26 / /mnt/ro ro,relatime - cgroup2 cgroup2 ro\n\
                       31 1 0:26 / /sys/fs/cgroup rw,relatime - cgroup2 cgroup2 rw\n";
    let (limits_dir, _) = cgroup_dir_in(groups, first_other).unwrap();
    assert_eq!(limits_dir, PathBuf::from("/mnt/ro/user.slice/a.scope"));
    let alternate_only = "30 1 0:26 / /mnt/alt rw,relatime - cgroup2 cgroup2 rw\n";
    let (limits_dir, _) = cgroup_dir_in(groups, alternate_only).unwrap();
    assert_eq!(limits_dir, PathBuf::from("/mnt/alt/user.slice/a.scope"));
    assert_eq!(
        containment_dir_in(groups, Path::new("/sys/fs/cgroup")).unwrap(),
        PathBuf::from("/sys/fs/cgroup/user.slice/a.scope")
    );
}

/// `env.host` holds no entry of the environment: `env.get` under it is a
/// compile error, and so is `env.memory()` with neither `env` nor the
/// leaf.
#[test]
fn the_leaf_holds_no_entries() {
    let dir = fresh("leaf");
    std::fs::write(dir.join("main.lsc"), "fn main[env.host, log]():\n  h = env.get(\"HOME\")\n").unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`env.get` needs `env`"), "{stderr}");

    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  m <= env.memory()\n").unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("env.memory") && stderr.contains("env.host"), "{stderr}");
}

#[test]
fn each_read_waits() {
    let dir = fresh("waits");
    for call in ["env.memory()", "env.load()", "env.bootMs()", "env.limits()"] {
        let source = format!("fn main[env, log]():\n  r = {call}\n  _ <= log.out(r is IoError)\n");
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{call}: the check passed");
        let stderr = text(&out.stderr);
        assert!(stderr.contains("<="), "{call}: {stderr}");
        assert!(!stderr.contains("lsc-builtin"), "{call}: {stderr}");
    }
}

/// An error in a call names the call as written, never the hidden
/// module's linked name.
#[test]
fn an_error_names_the_call_as_written() {
    let dir = fresh("written");
    std::fs::write(dir.join("main.lsc"), "fn main[env, log]():\n  m <= env.memory(1)\n").unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`env.memory`"), "{stderr}");
    assert!(!stderr.contains("lsc-builtin"), "{stderr}");
}

/// Only the hidden module reads the raw facts.
#[test]
fn the_raw_read_is_no_operation() {
    let dir = fresh("raw");
    std::fs::write(dir.join("main.lsc"), "fn main[env, log]():\n  b <= env.hostRead(0)\n").unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "the check passed");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("env.hostRead"), "{stderr}");
}

#[test]
fn node_refuses_each_read() {
    let dir = fresh("node");
    for call in ["memory", "load", "bootMs", "limits"] {
        let source = format!("fn main[env, log]():\n  r <= env.{call}()\n  _ <= log.out(r is IoError)\n");
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
        assert!(!out.status.success(), "{call}: the node build passed");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(&format!("`env.{call}` is native only")), "{call}: {stderr}");
    }
    // The leaf's other two still build for node.
    std::fs::write(
        dir.join("main.lsc"),
        "fn main[env.host, log]():\n  _ <= log.out(env.cpuCount() >= 1)\n  _ <= log.out(env.hostname() is str)\n",
    )
    .unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
}

/// `proc.grantsOf` takes `env.host`, and `env` holds it.
#[test]
fn grants_of_takes_the_leaf() {
    let dir = fresh("grants");
    let source = "fn main[proc, log]():\n  g = proc.grantsOf([\"env.host\"], best_effort: false)\n  if g is IoError:\n    _ <= log.out(g.message)\n    return\n  _ <= log.out(f'${g.env_host} ${g.env}')\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["run", "main.lsc"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(stdout, "true false\n");
}

/// macOS's route, sysctl, builds for macOS arm64.
#[test]
fn macos_builds() {
    let dir = fresh("macos");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let exe = dir.join("main-macos");
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

/// `sysctl -n <name>`'s text, read independently of the program.
#[cfg(target_os = "macos")]
fn sysctl(name: &str) -> String {
    let out = Command::new("/usr/sbin/sysctl").args(["-n", name]).output().unwrap();
    assert!(out.status.success(), "sysctl {name}: {}", text(&out.stderr));
    text(&out.stdout).trim().to_string()
}

/// A size `sysctl vm.swapusage` writes, as `2048.00M`, in bytes.
#[cfg(target_os = "macos")]
fn swap_bytes(word: &str) -> f64 {
    let (number, unit) = word.split_at(word.len() - 1);
    let scale = match unit {
        "K" => 1024.0,
        "M" => 1024.0 * 1024.0,
        "G" => 1024.0 * 1024.0 * 1024.0,
        _ => panic!("swap size {word}"),
    };
    number.parse::<f64>().unwrap() * scale
}

/// On a Mac, natively, each reading against `sysctl` read right after:
/// hw.memsize exactly; vm.swapusage's total and used within 64 MiB (and
/// its two-decimal rounding); vm.loadavg's three averages within 25% (or
/// 2); kern.boottime's seconds and microseconds exactly, in ms;
/// kern.memorystatus_vm_pressure_level's word; an available count no
/// larger than the total and within 512 MiB of the free, purgeable and
/// file-backed page counts times hw.pagesize, read after it (as Linux's
/// MemAvailable is held, since the counts move between the two reads);
/// and every limit null.
#[cfg(target_os = "macos")]
#[test]
fn it_reads_sysctl_on_macos() {
    let dir = fresh("macos-run");
    std::fs::write(dir.join("main.lsc"), READ).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let run = Command::new(dir.join("main")).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    assert!(!stdout.contains(" error "), "{stdout}");
    eprintln!("env_host: the program read:\n{stdout}");

    let total = number(&stdout, "total");
    assert_eq!(total.to_string(), sysctl("hw.memsize"), "{stdout}");
    let available = number(&stdout, "available");
    assert!(available > 0 && available <= total, "{stdout}");
    let page: i64 = sysctl("hw.pagesize").parse().unwrap();
    let pages: i64 = ["vm.page_free_count", "vm.page_purgeable_count", "vm.page_pageable_external_count"]
        .iter()
        .map(|n| sysctl(n).parse::<i64>().unwrap())
        .sum();
    assert!(
        (available - pages * page).abs() <= 512 << 20,
        "available {available} vs {}\n{stdout}",
        pages * page
    );

    // "total = 2048.00M  used = 1024.50M  free = 1023.50M  (encrypted)"
    let swap = sysctl("vm.swapusage");
    let words: Vec<&str> = swap.split_whitespace().collect();
    let total_swap = swap_bytes(words[2]);
    let used_swap = swap_bytes(words[5]);
    let slack = 64.0 * 1024.0 * 1024.0;
    assert!((number(&stdout, "swap_total") as f64 - total_swap).abs() <= slack, "{swap}\n{stdout}");
    assert!((number(&stdout, "swap_used") as f64 - used_swap).abs() <= slack, "{swap}\n{stdout}");

    // "{ 1.23 1.45 1.67 }"
    let loads: Vec<f64> = value(&stdout, "load").split(' ').map(|v| v.parse().unwrap()).collect();
    let theirs: Vec<f64> = sysctl("vm.loadavg")
        .trim_matches(|c| c == '{' || c == '}')
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    assert_eq!(loads.len(), 3, "{stdout}");
    for (mine, theirs) in loads.iter().zip(&theirs) {
        assert!(*mine >= 0.0 && (mine - theirs).abs() <= (theirs * 0.25).max(2.0), "{stdout}{theirs:?}");
    }

    // "{ sec = 1700000000, usec = 123456 } Tue Nov 14 ..."
    let boot = sysctl("kern.boottime");
    let sec: i64 = boot.split("sec = ").nth(1).unwrap().split(',').next().unwrap().trim().parse().unwrap();
    let usec: i64 = boot.split("usec = ").nth(1).unwrap().split(' ').next().unwrap().trim().parse().unwrap();
    assert_eq!(number(&stdout, "boot"), sec * 1000 + usec / 1000, "{boot}\n{stdout}");

    let level = sysctl("kern.memorystatus_vm_pressure_level");
    let word = match level.as_str() {
        "1" => "normal",
        "2" => "warn",
        "4" => "critical",
        other => panic!("pressure level {other}"),
    };
    // The level can move between the two reads; it seldom does.
    assert_eq!(value(&stdout, "pressure"), word, "{stdout}");
    for name in ["memory_max", "memory_current", "cpu_quota", "cpu_period", "pids_max"] {
        assert_eq!(value(&stdout, name), "null", "{stdout}");
    }
}

/// `env.limits()` alone: `limits error <message>`, or its memory and
/// pids fields (the CPU ones are `READ`'s).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
const LIMITS: &str = r#"fn shown(value: int | null) -> str:
  if v := value: return v.text()
  "null"

fn main[env.host, log]():
  c <= env.limits()
  if c is IoError:
    _ <= log.out(f'limits error ${c.message}')
  else:
    _ <= log.out(f'memory_max ${shown(c.memoryMaxBytes)}')
    _ <= log.out(f'memory_current ${shown(c.memoryCurrentBytes)}')
    _ <= log.out(f'pids_max ${shown(c.pidsMax)}')
"#;

/// Faults put into the runtime's own reads by a ptrace tracer, so the
/// failure paths of `env.limits()` (runtime/io.lsc, `hostCgroupWalk` and
/// `hostFailure`; runtime/tasks.lsc, `cgroupDir`) run deterministically on
/// an ordinary host, with no cgroup only root could make. The tracer is this test's
/// thread, the program's parent, as Yama's ptrace_scope 1 requires; it
/// follows each of the program's threads (PTRACE_O_TRACECLONE) and
/// rewrites a syscall's result at its exit: the bytes a read(2) gave and
/// its return value, or an openat(2)'s return value. Linux x86_64 and
/// arm64, whose syscall numbers and register sets it knows.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
mod tracer {
    use std::collections::{HashMap, HashSet};
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{Command, Stdio};

    unsafe extern "C" {
        fn ptrace(request: i32, ...) -> i64;
        fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
        fn __errno_location() -> *mut i32;
    }

    const TRACEME: i32 = 0;
    const PEEKDATA: i32 = 2;
    const POKEDATA: i32 = 5;
    const SYSCALL: i32 = 24;
    const SETOPTIONS: i32 = 0x4200;
    const GETREGSET: i32 = 0x4204;
    const SETREGSET: i32 = 0x4205;
    const GET_SYSCALL_INFO: i32 = 0x420e;
    // PTRACE_O_TRACESYSGOOD, PTRACE_O_TRACECLONE, PTRACE_O_EXITKILL.
    const OPTIONS: usize = 1 | 8 | 0x10_0000;
    const WALL: i32 = 0x4000_0000;
    const SIGTRAP: i32 = 5;
    const SIGSTOP: i32 = 19;

    const READ: u64 = crate::syscall_numbers::read() as u64;
    const CLOSE: u64 = crate::syscall_numbers::close() as u64;
    const OPENAT: u64 = crate::syscall_numbers::openat() as u64;

    /// The fault the tracer puts in.
    #[derive(Clone, Copy, PartialEq)]
    pub enum Fault {
        /// None: the tracer only watches, so the harness itself changes
        /// nothing.
        None,
        /// Each open of a level's memory.max fails with this error number.
        LevelOpen(i64),
        /// /proc/self/cgroup names another directory once a level's
        /// memory.max has been opened, as when the process moves to
        /// another cgroup in the middle of the walk: one byte longer.
        Moved,
        /// As `Moved`, but a directory of the same length: the last
        /// byte of its path changed, so only the byte comparison, not the
        /// lengths, tells the two apart.
        MovedSameLength,
        /// /proc/self/cgroup fills the 4,096-byte read with no `0::` line,
        /// as a hybrid host's long v1 lines can.
        Full,
        /// /proc/self/cgroup fills the 4,096-byte read with v1 lines and
        /// then the `0::` line, cut short: the real path one level deeper
        /// ("b", after one "/"), and the rest past the read.
        Cut,
        /// The `0::` line alone, from the first read on, its path one
        /// level deeper: one "/" (none after the root's own) and this many
        /// "a"s. Not put in where that line would not fit the read.
        Deeper(usize),
        /// Each open of the file at this path fails with this error
        /// number.
        OpenFails(&'static [u8], i64),
    }

    /// A traced run: its exit status and standard output, whether it
    /// opened a path ending "/memory.max" (a level's file), and whether the
    /// tracer put its fault in at least once.
    pub struct Traced {
        pub status: i32,
        pub stdout: String,
        pub opened_level: bool,
        pub faulted: bool,
    }

    /// What one thread's syscall entry asked: its number and arguments.
    #[derive(Clone, Copy)]
    struct Entry {
        nr: u64,
        args: [u64; 6],
    }

    /// The program at `exe` run under the tracer with `fault`, as a
    /// `Traced`; `None` where this machine refuses
    /// ptrace (EPERM, as a sandbox may) and `CI` is not set. On CI that
    /// fails the test instead.
    pub fn run(exe: &Path, fault: Fault) -> Option<Traced> {
        let mut command = Command::new(exe);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).process_group(0);
        // SAFETY: the closure runs in the forked child before `exec` and
        // makes one ptrace call with integer arguments.
        unsafe {
            command.pre_exec(|| {
                if ptrace(TRACEME, 0i32, 0usize, 0usize) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                assert!(
                    error.raw_os_error() == Some(1) && std::env::var_os("CI").is_none(),
                    "ptrace(PTRACE_TRACEME): {error}"
                );
                eprintln!("this machine refuses ptrace ({error}): the fault is not put in");
                return None;
            }
        };
        let pid = child.id() as i32;
        let mut status = 0;
        // SAFETY: waitpid(2) into a local; the child stops at its exec.
        assert_eq!(unsafe { waitpid(pid, &mut status, WALL) }, pid);
        assert!(stopped(status) == Some(SIGTRAP), "the exec's stop: {status:#x}");
        // SAFETY: ptrace(2) with integer arguments on our stopped tracee.
        assert_eq!(
            unsafe { ptrace(SETOPTIONS, pid, 0usize, OPTIONS) },
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        resume(pid, 0);
        let mut entries: HashMap<i32, Entry> = HashMap::new();
        let mut cgroup_fds: HashSet<u64> = HashSet::new();
        let mut level_seen = false;
        let mut faulted = false;
        let mut exit_status = -1;
        loop {
            // SAFETY: as above; every tracee is in the program's process
            // group, `pid`.
            let tid = unsafe { waitpid(-pid, &mut status, WALL) };
            if tid < 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(4) {
                    continue;
                }
                break;
            }
            let low = status & 0x7f;
            if low != 0x7f {
                // Exited (0) or killed by signal `low`.
                if tid == pid {
                    exit_status = if low == 0 { (status >> 8) & 0xff } else { 128 + low };
                }
                continue;
            }
            let signal = (status >> 8) & 0xff;
            let event = (status >> 16) & 0xff;
            if signal == SIGTRAP | 0x80 {
                let info = syscall_info(tid);
                match info.0 {
                    1 => {
                        entries.insert(tid, Entry { nr: info.1, args: info.2 });
                    }
                    2 => {
                        if let Some(entry) = entries.remove(&tid) {
                            let rval = info.1 as i64;
                            exited(tid, entry, rval, fault, &mut cgroup_fds, &mut level_seen, &mut faulted);
                        }
                    }
                    _ => {}
                }
                resume(tid, 0);
            } else if signal == SIGTRAP && event != 0 {
                // PTRACE_EVENT_CLONE: the new thread is traced and stops on
                // its own SIGSTOP.
                resume(tid, 0);
            } else if signal == SIGSTOP {
                resume(tid, 0);
            } else {
                // Any other signal, such as the runtime's preemption tick:
                // delivered as it came.
                resume(tid, signal as usize);
            }
        }
        let mut stdout = String::new();
        child.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
        Some(Traced { status: exit_status, stdout, opened_level: level_seen, faulted })
    }

    /// The stop signal of a waitpid status, where it is a stop.
    fn stopped(status: i32) -> Option<i32> {
        if status & 0xff == 0x7f { Some((status >> 8) & 0xff) } else { None }
    }

    /// Continues `tid` to its next syscall stop, with `signal` (0 for none).
    fn resume(tid: i32, signal: usize) {
        // SAFETY: ptrace(2) with integer arguments on a stopped tracee; a
        // thread that has gone (ESRCH) is not an error here.
        unsafe { ptrace(SYSCALL, tid, 0usize, signal) };
    }

    /// PTRACE_GET_SYSCALL_INFO of `tid`: the op (1 entry, 2 exit), then
    /// the syscall's number at an entry or its return value at an exit,
    /// and an entry's six arguments.
    fn syscall_info(tid: i32) -> (u8, u64, [u64; 6]) {
        let mut info = [0u64; 12];
        // SAFETY: the kernel writes at most the 96 bytes given.
        let got = unsafe { ptrace(GET_SYSCALL_INFO, tid, 96usize, info.as_mut_ptr() as usize) };
        assert!(got > 0, "PTRACE_GET_SYSCALL_INFO: {}", std::io::Error::last_os_error());
        let op = (info[0] & 0xff) as u8;
        let mut args = [0u64; 6];
        args.copy_from_slice(&info[4..10]);
        (op, info[3], args)
    }

    /// The syscall that `tid` is leaving, `entry`, gave `rval`: watch the
    /// opens of /proc/self/cgroup and of a level's memory.max, and put
    /// `fault` in.
    fn exited(
        tid: i32,
        entry: Entry,
        rval: i64,
        fault: Fault,
        cgroup_fds: &mut HashSet<u64>,
        level_seen: &mut bool,
        faulted: &mut bool,
    ) {
        if entry.nr == OPENAT {
            let path = peek_text(tid, entry.args[1] as usize);
            if let Fault::OpenFails(failing, number) = fault
                && path == failing
            {
                set_result(tid, -number);
                *faulted = true;
                return;
            }
            if path == b"/proc/self/cgroup" && rval >= 0 {
                cgroup_fds.insert(rval as u64);
            }
            if path.ends_with(b"/memory.max") {
                *level_seen = true;
                if let Fault::LevelOpen(number) = fault {
                    set_result(tid, -number);
                    *faulted = true;
                }
            }
        } else if entry.nr == CLOSE {
            cgroup_fds.remove(&entry.args[0]);
        } else if entry.nr == READ && cgroup_fds.contains(&entry.args[0]) && rval > 0 {
            let buffer = entry.args[1] as usize;
            let count = entry.args[2] as usize;
            let real = peek(tid, buffer, rval as usize);
            let made = match fault {
                Fault::Moved | Fault::MovedSameLength if *level_seen => {
                    // The `0::` line's directory, one byte longer, or of
                    // the same length with its last byte changed.
                    let mut moved = Vec::new();
                    for line in real.split_inclusive(|b| *b == b'\n') {
                        if line.starts_with(b"0::") {
                            let end = if line.ends_with(b"\n") { line.len() - 1 } else { line.len() };
                            if fault == Fault::Moved {
                                moved.extend_from_slice(&line[..end]);
                                moved.extend_from_slice(b"x\n");
                            } else {
                                let last = line[end - 1];
                                assert!(last != b'/', "the cgroup is the mount's root: {line:?}");
                                moved.extend_from_slice(&line[..end - 1]);
                                moved.push(if last == b'x' { b'y' } else { b'x' });
                                moved.push(b'\n');
                            }
                        } else {
                            moved.extend_from_slice(line);
                        }
                    }
                    Some(moved)
                }
                Fault::Cut => {
                    // The real `0::` line (the test checks there is one),
                    // its path one level deeper: "b" and then the cut.
                    let Some(own) = real.split(|b| *b == b'\n').find(|l| l.starts_with(b"0::")) else {
                        return;
                    };
                    let mut tail = own.to_vec();
                    if !tail.ends_with(b"/") {
                        tail.push(b'/');
                    }
                    tail.push(b'b');
                    let room = count.min(4096);
                    // v1 lines of exactly `room - tail - 4` bytes, then the
                    // `0::` line and 4 bytes of its rest, with no newline.
                    let Some(mut left) = room.checked_sub(tail.len() + 4).filter(|left| *left >= 7) else {
                        // A read too small to stage the cut in (the
                        // scheduler's own at start-up may be): left as it
                        // is, and not counted as put in.
                        return;
                    };
                    let mut cut = Vec::new();
                    while left > 0 {
                        let take = if left > 106 { 100 } else { left };
                        let start = cut.len();
                        cut.extend_from_slice(b"1:x:/");
                        cut.resize(start + take - 1, b'a');
                        cut.push(b'\n');
                        left -= take;
                    }
                    cut.extend_from_slice(&tail);
                    cut.extend_from_slice(b"aaaa");
                    assert_eq!(cut.len(), room);
                    Some(cut)
                }
                Fault::Deeper(more) => {
                    // The `0::` line alone, so no other line can push it past
                    // the read; "/" between the path and the "a"s unless the
                    // path already ends in one (the cgroup root).
                    real.split(|b| *b == b'\n').find(|l| l.starts_with(b"0::")).and_then(|line| {
                        let mut deeper = line.to_vec();
                        if !deeper.ends_with(b"/") {
                            deeper.push(b'/');
                        }
                        deeper.resize(deeper.len() + more, b'a');
                        deeper.push(b'\n');
                        (deeper.len() <= count.min(4096)).then_some(deeper)
                    })
                }
                Fault::Full => {
                    let mut full = Vec::new();
                    while full.len() < count.min(4096) {
                        full.extend_from_slice(b"1:name=lsc-test:/");
                        full.resize(full.len() + 40, b'a');
                        full.push(b'\n');
                    }
                    full.truncate(count.min(4096));
                    Some(full)
                }
                _ => None,
            };
            if let Some(bytes) = made {
                assert!(bytes.len() <= count, "{} bytes for a read of {count}", bytes.len());
                poke(tid, buffer, &bytes);
                set_result(tid, bytes.len() as i64);
                *faulted = true;
            }
        }
    }

    /// One word of `tid`'s memory at `address`.
    fn peek_word(tid: i32, address: usize) -> u64 {
        // SAFETY: PTRACE_PEEKDATA returns the word; errno tells a word of
        // all ones from a failure.
        unsafe {
            *__errno_location() = 0;
            let word = ptrace(PEEKDATA, tid, address, 0usize);
            assert!(!(word == -1 && *__errno_location() != 0), "PEEKDATA at {address:#x}");
            word as u64
        }
    }

    /// `length` bytes of `tid`'s memory from `address`.
    fn peek(tid: i32, address: usize, length: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(length + 8);
        let mut at = 0;
        while at < length {
            bytes.extend_from_slice(&peek_word(tid, address + at).to_ne_bytes());
            at += 8;
        }
        bytes.truncate(length);
        bytes
    }

    /// The NUL-ended text at `address` in `tid`'s memory, at most 8,192
    /// bytes: past PATH_MAX, so a path written past a 4,096-byte buffer
    /// shows whole.
    fn peek_text(tid: i32, address: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        while bytes.len() < 8192 {
            for b in peek_word(tid, address + bytes.len()).to_ne_bytes() {
                if b == 0 {
                    return bytes;
                }
                bytes.push(b);
            }
        }
        bytes
    }

    /// `bytes` into `tid`'s memory at `address`, the last word read back
    /// first so the bytes past them stay as they were.
    fn poke(tid: i32, address: usize, bytes: &[u8]) {
        let mut at = 0;
        while at < bytes.len() {
            let mut word = peek_word(tid, address + at).to_ne_bytes();
            let n = (bytes.len() - at).min(8);
            word[..n].copy_from_slice(&bytes[at..at + n]);
            // SAFETY: PTRACE_POKEDATA of one word of the tracee's buffer,
            // which its read(2) was given to write.
            let done = unsafe { ptrace(POKEDATA, tid, address + at, u64::from_ne_bytes(word) as usize) };
            assert_eq!(done, 0, "POKEDATA: {}", std::io::Error::last_os_error());
            at += 8;
        }
    }

    /// `tid`'s syscall return value, at its exit stop, made `value`:
    /// x86_64's rax (word 10 of `user_regs_struct`), arm64's x0 (word 0 of
    /// `user_pt_regs`), through PTRACE_GETREGSET and PTRACE_SETREGSET of
    /// NT_PRSTATUS (1).
    fn set_result(tid: i32, value: i64) {
        let index = if cfg!(target_arch = "x86_64") { 10 } else { 0 };
        let mut regs = [0u64; 64];
        let mut got_vec = [regs.as_mut_ptr() as usize, std::mem::size_of_val(&regs)];
        // SAFETY: the kernel writes at most the iovec's length into `regs`.
        let got = unsafe { ptrace(GETREGSET, tid, 1usize, got_vec.as_mut_ptr() as usize) };
        assert_eq!(got, 0, "GETREGSET: {}", std::io::Error::last_os_error());
        // The length the kernel gave, the register set's own.
        let length = got_vec[1];
        regs[index] = value as u64;
        let mut set_vec = [regs.as_ptr() as usize, length];
        // SAFETY: the kernel reads `length` bytes of `regs`, which it wrote.
        let set = unsafe { ptrace(SETREGSET, tid, 1usize, set_vec.as_mut_ptr() as usize) };
        assert_eq!(set, 0, "SETREGSET: {}", std::io::Error::last_os_error());
    }
}

/// `LIMITS`, built once in `dir`.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn limits_program(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), LIMITS).unwrap();
    let out = lsc(dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    dir.join("main")
}

/// The traced run of `exe` with `fault`, which must exit 0 and, unless the
/// fault is `None`, have had it put in at least once: its output.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn traced(exe: &Path, fault: tracer::Fault) -> Option<String> {
    traced_levels(exe, fault).map(|(stdout, _)| stdout)
}

/// The cgroup v2 path of this process's `0::` line, which the program it
/// starts inherits, or None (cgroup v1 alone).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn membership_path() -> Option<String> {
    let groups = std::fs::read_to_string("/proc/self/cgroup").unwrap();
    groups.lines().find_map(|l| l.strip_prefix("0::")).map(str::to_string)
}

/// Whether this host can stage a fault that needs a cgroup v2 walk:
/// false, after saying so, off CI; on CI a host without one fails.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn has_walk(what: &str) -> bool {
    if own_cgroup_dir().is_some() && membership_path().is_some() {
        return true;
    }
    assert!(std::env::var_os("CI").is_none(), "CI has cgroup v2: {what}");
    eprintln!("no cgroup v2 here: {what} is not staged");
    false
}

/// `traced`, and whether the program opened a level's memory.max.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn traced_levels(exe: &Path, fault: tracer::Fault) -> Option<(String, bool)> {
    let run = tracer::run(exe, fault)?;
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(fault == tracer::Fault::None || run.faulted, "the fault was never put in:\n{}", run.stdout);
    Some((run.stdout, run.opened_level))
}

/// A level's file that is not there (ENOENT) is a missing limit, and the
/// call succeeds; one whose path went wrong (ENOTDIR) or that can't be
/// opened (EACCES) is the call's error, never a missing limit
/// (runtime/io.lsc, `hostFailure` and `hostCgroupWalk`).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_level_that_fails_is_an_error_and_one_absent_is_none() {
    let dir = fresh("level-faults");
    let exe = limits_program(&dir);
    let Some(watched) = traced(&exe, tracer::Fault::None) else { return };
    assert!(!watched.contains("limits error"), "{watched}");
    if own_cgroup_dir().is_none() {
        assert!(std::env::var_os("CI").is_none(), "CI has cgroup v2:\n{watched}");
        eprintln!("no cgroup v2 here: the walk opens no level's file");
        return;
    }
    let absent = traced(&exe, tracer::Fault::LevelOpen(2)).unwrap();
    assert!(!absent.contains("limits error"), "ENOENT at every level's memory.max:\n{absent}");
    assert_eq!(value(&absent, "memory_max"), "null", "{absent}");
    let wrong = traced(&exe, tracer::Fault::LevelOpen(20)).unwrap();
    assert!(wrong.starts_with("limits error ") && wrong.contains("not a directory"), "ENOTDIR:\n{wrong}");
    let denied = traced(&exe, tracer::Fault::LevelOpen(13)).unwrap();
    assert!(denied.starts_with("limits error ") && denied.contains("permission denied"), "EACCES:\n{denied}");
}

/// The process moves to another cgroup in the middle of the walk: the
/// call fails rather than mix two cgroups' limits (runtime/io.lsc,
/// `hostCgroupWalk`, the membership read again after the files).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_move_during_the_walk_is_an_error() {
    let dir = fresh("moved");
    let exe = limits_program(&dir);
    let Some(watched) = traced(&exe, tracer::Fault::None) else { return };
    assert!(!watched.contains("limits error"), "{watched}");
    if own_cgroup_dir().is_none() {
        assert!(std::env::var_os("CI").is_none(), "CI has cgroup v2:\n{watched}");
        eprintln!("no cgroup v2 here: there is no walk to move during");
        return;
    }
    let moved = traced(&exe, tracer::Fault::Moved).unwrap();
    assert!(moved.starts_with("limits error "), "a move during the walk:\n{moved}");
    // A move to a directory of the same length, which only the
    // comparison of the bytes catches. It needs a cgroup
    // below the mount's root, whose path has a last byte to change.
    let (own, mount) = own_cgroup_dir().unwrap();
    if own == mount {
        assert!(std::env::var_os("CI").is_none(), "CI runs below the cgroup root:\n{watched}");
        eprintln!("this process is in the cgroup root: no same-length move to stage");
        return;
    }
    let same = traced(&exe, tracer::Fault::MovedSameLength).unwrap();
    assert!(same.starts_with("limits error "), "a same-length move during the walk:\n{same}");
}

/// /proc/self/cgroup fills the 4,096-byte read with no `0::` line: the
/// call fails (ENAMETOOLONG), never "no cgroup" (runtime/tasks.lsc,
/// `cgroupDir`).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_full_membership_read_is_an_error() {
    let dir = fresh("full");
    let exe = limits_program(&dir);
    let Some(full) = traced(&exe, tracer::Fault::Full) else { return };
    assert!(full.starts_with("limits error "), "a full read with no 0:: line:\n{full}");
    assert!(!full.contains("not found"), "{full}");
}

/// /proc/self/cgroup fills its 4,096-byte read with its `0::` line cut at
/// the end: the call fails (ENAMETOOLONG), never walks the cut path as if
/// it were whole (runtime/tasks.lsc, `cgroupDir`).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_cut_membership_line_is_an_error() {
    if !has_walk("a cut membership line") {
        return;
    }
    let dir = fresh("cut");
    let exe = limits_program(&dir);
    let Some(cut) = traced(&exe, tracer::Fault::Cut) else { return };
    assert!(cut.starts_with("limits error "), "a 0:: line cut by the read's end:\n{cut}");
}

/// A cgroup directory too long for the 4,096-byte path, and one that fits
/// but leaves no room for a file's name after it: each fails, never "no
/// cgroup" or a write past the path (runtime/tasks.lsc, `cgroupMount`'s
/// -3; runtime/io.lsc, `hostCgroupWalk`).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_directory_too_long_is_an_error() {
    let dir = fresh("deep");
    let exe = limits_program(&dir);
    let Some(watched) = traced(&exe, tracer::Fault::None) else { return };
    assert!(!watched.contains("limits error"), "{watched}");
    if !has_walk("a directory too long") {
        return;
    }
    let (own, _) = own_cgroup_dir().unwrap();
    let path = membership_path().unwrap();
    // The directory as the runtime builds it: the mount point and the path
    // below its root, `total` bytes. `Deeper(n)` makes the `0::` line's
    // path that path, "/" (none after the root's own "/") and n "a"s, the
    // only line of the read, so the directory is `total + 1 + n` bytes.
    let total = own.as_os_str().len();
    // The line the tracer writes for `n`, which must fit the 4,096-byte
    // read: a cgroup2 mount whose root is longer than its mount point
    // pushes it past.
    let line = |n: usize| 3 + path.len() + usize::from(!path.ends_with('/')) + n + 1;
    if line(4091 - total) > 4096 {
        assert!(std::env::var_os("CI").is_none(), "CI's membership line fits: {path}");
        eprintln!("the membership path {path} leaves no room to stage a 4,092-byte directory");
        return;
    }
    // 4,092 bytes, past 4,087 (with "/cpu.max" and its NUL it can't fit
    // 4,096): `cgroupMount`'s -3.
    let too_long = traced(&exe, tracer::Fault::Deeper(4091 - total)).unwrap();
    assert!(too_long.starts_with("limits error "), "too-long directory:\n{too_long}");
    // 4,086 bytes: it fits, but "/memory.max" and its NUL after it don't,
    // so the walk opens no level's file at all: without the guard, the
    // name would be written past the path and opened.
    let (no_room, opened) = traced_levels(&exe, tracer::Fault::Deeper(4085 - total)).unwrap();
    assert!(no_room.starts_with("limits error "), "directory without filename room:\n{no_room}");
    assert!(!opened, "a level's memory.max was opened past the path's room:\n{no_room}");
}

/// A failed open of /proc/self/mountinfo is its own error, and a
/// /proc/self/cgroup that is not there is an error too, never "no cgroup"
/// (runtime/tasks.lsc, `cgroupDir` and `cgroupReadFailed`).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_membership_file_that_fails_to_open_is_an_error() {
    let dir = fresh("opens");
    let exe = limits_program(&dir);
    // The mount table is opened only where there is a `0::` line.
    if has_walk("a mount table that fails to open") {
        let Some(mounts) = traced(&exe, tracer::Fault::OpenFails(b"/proc/self/mountinfo", 13)) else {
            return;
        };
        assert!(
            mounts.starts_with("limits error ") && mounts.contains("permission denied"),
            "mountinfo EACCES:\n{mounts}"
        );
    }
    let Some(membership) = traced(&exe, tracer::Fault::OpenFails(b"/proc/self/cgroup", 2)) else { return };
    assert!(membership.starts_with("limits error "), "/proc/self/cgroup ENOENT:\n{membership}");
    assert!(!membership.contains("not found"), "{membership}");
}
