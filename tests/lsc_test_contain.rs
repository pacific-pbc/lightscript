//! Live Darwin coverage of `lsc test`'s depth-aware process containment.
//! Native fixtures own every child they create. Leak controls end through
//! their own release file (with a finite lifetime as a backstop), never by
//! finding and signaling processes by a name or user. Process inventories
//! are read inside the same job, before its runner's post-run sweep.
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const NOTE: &str = "lsc test: macOS containment slot already occupied (mask ";
const LIMIT: Duration = Duration::from_secs(180);

struct Fresh(PathBuf);

impl Drop for Fresh {
    fn drop(&mut self) {
        // Release controls even when an assertion failed. Their bounded
        // backstop also applies if this harness itself is terminated.
        let _ = std::fs::write(self.0.join("release"), "done");
        // Do not immediately unlink the release file: a control orphan
        // may not have observed it yet. This run's temporary root owns
        // the scratch contents and removes them when the run ends.
    }
}

fn fresh(name: &str) -> Fresh {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let base = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let dir = base.join("lsc_test_contain").join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Fresh(dir.canonicalize().unwrap())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn shown(out: &Output) -> String {
    format!("status {}\nstdout:\n{}\nstderr:\n{}", out.status, text(&out.stdout), text(&out.stderr))
}

fn run(command: &mut Command) -> Output {
    cpu_limit::run(command, LIMIT).unwrap()
}

fn environment(command: &mut Command, dir: &Path, off: bool) {
    command
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_READ")
        .env_remove("LSC_RUN_CACHE_LOG")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_READ")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_UNIT_CACHE")
        .env_remove("LSC_CLANG_JOBS")
        .env_remove("LSC_CLANG_WAIT_SECS")
        .env_remove("LSC_TEST_CONTAIN")
        .env_remove("LSC_TEST_FILES")
        .env_remove("LSC_RUN_SCRIPT")
        .env_remove("LSC_RUN_BUILD_ONLY")
        .env_remove("LSC_REACHED_ONLY")
        .env("LSC_JOBS", "1")
        .env("LSC_CPU_WORKERS", "1");
    if off {
        command.env("LSC_TEST_CONTAIN", "off");
    }
}

fn tester(dir: &Path, suite: &Path, off: bool) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.args(["test", "--jobs", "1", "--timeout", "10s"]).arg(suite).current_dir(dir);
    environment(&mut command, dir, off);
    command
}

fn suite(dir: &Path, name: &str, count: usize, body: &str) -> PathBuf {
    let root = dir.join(name);
    std::fs::create_dir_all(&root).unwrap();
    for n in 0..count {
        // Separate programs force separate startTest/cleanup cycles.
        std::fs::write(root.join(format!("test_{n:03}.lsc")), body).unwrap();
    }
    root
}

fn expect_clean(out: &Output, count: usize) {
    assert!(out.status.success(), "{}", shown(out));
    assert!(text(&out.stdout).contains(&format!("{count} passed, 0 failed")), "{}", shown(out));
}

fn expect_note(out: &Output, mask: Option<u32>, count: usize) {
    expect_clean(out, count);
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(!stdout.contains(NOTE), "fallback note went to stdout: {}", shown(out));
    if let Some(mask) = mask {
        let note = format!(
            "{NOTE}0x{mask:x}); using process-group cleanup per test so tests keep the remaining slot"
        );
        assert_eq!(stderr.matches(NOTE).count(), 1, "{}", shown(out));
        assert_eq!(stderr.lines().next(), Some(note.as_str()), "suite-start note: {}", shown(out));
    } else {
        assert!(!stderr.contains(NOTE), "unexpected fallback note: {}", shown(out));
    }
}

const CLEAN: &str = "fn main() -> int in 0..255:\n  0\n";
const USE_REMAINING_SLOT: &str = r#"fn main[proc]() waits -> int in 0..255:
  started <= proc.start("/usr/bin/true", args: [], contain: .tracked)
  if started is IoError: return 41
  if started.containKind != "macos-tracked": return 42
  ended <= started.wait()
  if ended != 0: return 43
  settled <= started.waitTree(timeout_ms: 5000)
  if settled is IoError: return 44
  0
"#;

// This is a test-only native observer/fixture, not production code. It
// reads the same public Darwin process identities used by containment.
// It never signals a PID. The slots launcher models an inherited live
// third-party handler and inherited DEAD names without any runtime hook.
const NATIVE: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/thread_status.h>
#include <pwd.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/proc.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static uint64_t unique(pid_t pid) {
    uint64_t row[7] = {0};
    int got = proc_pidinfo(pid, 17, 1, row, sizeof(row));
    return got == sizeof(row) ? row[2] : 0;
}
static int live(pid_t pid, uint64_t identity) {
    if (!identity || unique(pid) != identity) return 0;
    int mib[4] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, pid};
    struct kinfo_proc info; size_t size = sizeof(info);
    if (sysctl(mib, 4, &info, &size, 0, 0) || !size) return 0;
    return info.kp_proc.p_stat != SZOMB;
}
static void pause_ms(unsigned ms) {
    struct timespec delay = {ms / 1000, (ms % 1000) * 1000000};
    while (nanosleep(&delay, &delay) && errno == EINTR) {}
}
static int read_owned(const char *path, pid_t *pid, uint64_t *identity) {
    FILE *f = fopen(path, "r"); if (!f) return 1;
    unsigned long long id = 0; int n = fscanf(f, "%d %llu", pid, &id); fclose(f);
    *identity = id;
    return n != 2 || *pid <= 1 || !*identity;
}
static int inventory(void) {
    int capacity = proc_listallpids(0, 0);
    if (capacity <= 0) return 81;
    capacity += 128;
    pid_t *pids = calloc((size_t)capacity, sizeof(pid_t)); if (!pids) return 82;
    int count = proc_listallpids(pids, capacity * (int)sizeof(pid_t));
    if (count < 0 || count >= capacity) { free(pids); return 83; }
    int own = 0;
    for (int i = 0; i < count; ++i) {
        int mib[4] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, pids[i]};
        struct kinfo_proc info; size_t size = sizeof(info);
        if (sysctl(mib, 4, &info, &size, 0, 0) || !size) continue;
        if (info.kp_eproc.e_ucred.cr_uid == geteuid() && info.kp_proc.p_stat != SZOMB) ++own;
    }
    free(pids);
    printf("%d\n", own);
    return 0;
}
static int leak(const char *record, const char *release) {
    int ready[2]; if (pipe(ready)) return 84;
    pid_t child = fork(); if (child < 0) return 85;
    if (child > 0) {
        close(ready[1]); char byte = 0;
        ssize_t got; do { got = read(ready[0], &byte, 1); } while (got < 0 && errno == EINTR);
        close(ready[0]);
        int status = 0; pid_t waited;
        do { waited = waitpid(child, &status, 0); } while (waited < 0 && errno == EINTR);
        if (waited != child) return 86;
        return got == 1 && byte == 'R' && WIFEXITED(status) && !WEXITSTATUS(status) ? 0 : 86;
    }
    close(ready[0]);
    if (setsid() < 0) _exit(87);
    pid_t grandchild = fork(); if (grandchild < 0) _exit(88);
    if (grandchild > 0) _exit(0);
    uint64_t identity = unique(getpid());
    FILE *f = fopen(record, "w"); if (!f || !identity) _exit(89);
    fprintf(f, "%d %llu\n", getpid(), (unsigned long long)identity); fclose(f);
    close(0); close(1); close(2);
    if (write(ready[1], "R", 1) != 1) _exit(90);
    close(ready[1]);
    for (int i = 0; i < 6000 && access(release, F_OK); ++i) pause_ms(10);
    _exit(0);
}
static int occupied(void) {
    exception_mask_t masks[EXC_TYPES_COUNT]; mach_port_t ports[EXC_TYPES_COUNT];
    exception_behavior_t behaviors[EXC_TYPES_COUNT]; thread_state_flavor_t flavors[EXC_TYPES_COUNT];
    mach_msg_type_number_t count = EXC_TYPES_COUNT;
    kern_return_t result = task_get_exception_ports(mach_task_self(), 0x210, masks, &count,
                                                    ports, behaviors, flavors);
    if (result) return -1;
    int mask = 0;
    for (unsigned i = 0; i < count; ++i) {
        if (MACH_PORT_VALID(ports[i])) { mask |= masks[i] & 0x210; mach_port_deallocate(mach_task_self(), ports[i]); }
    }
    return mask;
}
static int slots(int argc, char **argv) {
    if (argc < 6 || occupied() != 0) return 91;
    unsigned mask = (unsigned)strtoul(argv[2], 0, 0);
    if (mask & ~0x210U) return 92;
    int dead = !strcmp(argv[3], "dead");
    mach_port_t port = MACH_PORT_NULL;
    if (mask) {
        if (mach_port_allocate(mach_task_self(), MACH_PORT_RIGHT_RECEIVE, &port) ||
            mach_port_insert_right(mach_task_self(), port, port, MACH_MSG_TYPE_MAKE_SEND) ||
            task_set_exception_ports(mach_task_self(), mask, port, EXCEPTION_DEFAULT, ARM_THREAD_STATE64)) return 93;
    }
    int gate[2]; if (pipe(gate)) return 94;
    pid_t child = fork(); if (child < 0) return 95;
    if (!child) {
        close(gate[1]); char ready;
        if (read(gate[0], &ready, 1) != 1) _exit(96);
        close(gate[0]);
        int observed = occupied();
        if (observed != (dead ? 0 : (int)mask)) _exit(97);
        execv(argv[4], argv + 4); _exit(98);
    }
    close(gate[0]);
    if (mask && task_set_exception_ports(mach_task_self(), mask, MACH_PORT_NULL, EXCEPTION_DEFAULT, ARM_THREAD_STATE64)) return 99;
    if (dead && mask && mach_port_destroy(mach_task_self(), port)) return 100;
    if (write(gate[1], "R", 1) != 1) return 101;
    close(gate[1]);
    int status = 0; while (waitpid(child, &status, 0) < 0) { if (errno != EINTR) return 102; }
    if (!dead && mask) mach_port_destroy(mach_task_self(), port);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "inventory")) return inventory();
    if (argc == 2 && !strcmp(argv[1], "who")) {
        struct passwd *account = getpwuid(geteuid());
        printf("effective_uid=%u account=%s\n", (unsigned)geteuid(), account ? account->pw_name : "unknown");
        return 0;
    }
    if (argc == 4 && !strcmp(argv[1], "leak")) return leak(argv[2], argv[3]);
    if (argc == 3 && (!strcmp(argv[1], "live") || !strcmp(argv[1], "wait-gone"))) {
        pid_t pid; uint64_t identity;
        if (read_owned(argv[2], &pid, &identity)) return 103;
        if (!strcmp(argv[1], "wait-gone")) {
            for (int i = 0; i < 500 && live(pid, identity); ++i) pause_ms(10);
            if (live(pid, identity)) return 104;
        }
        printf("%d\n", live(pid, identity)); return 0;
    }
    if (argc >= 6 && !strcmp(argv[1], "slots")) return slots(argc, argv);
    return 105;
}
"#;

fn helper(dir: &Path) -> PathBuf {
    let source = dir.join("fixture.c");
    let binary = dir.join("fixture");
    std::fs::write(&source, NATIVE).unwrap();
    let out = run(Command::new("cc").args(["-O2", "-Wall", "-Wextra"]).arg(source).arg("-o").arg(&binary));
    assert!(out.status.success(), "native fixture build: {}", shown(&out));
    binary
}

fn native_count(helper: &Path, operation: &str, record: Option<&Path>) -> usize {
    let mut command = Command::new(helper);
    command.arg(operation);
    if let Some(record) = record {
        command.arg(record);
    }
    let out = run(&mut command);
    assert!(out.status.success(), "native observer {operation}: {}", shown(&out));
    text(&out.stdout).trim().parse().unwrap()
}

#[test]
fn macos_lsc_test_depth_zero_ends_setsid_orphans_before_the_job_sweep() {
    let fresh = fresh("leak");
    let dir = &fresh.0;
    let helper = helper(dir);
    let release = dir.join("release");
    let identity = run(Command::new(&helper).arg("who"));
    assert!(identity.status.success(), "{}", shown(&identity));
    println!("intra-job inventory identity: {}", text(&identity.stdout).trim());
    let mut counts = Vec::new();
    for off in [true, false] {
        let label = if off { "off" } else { "default" };
        let root = dir.join(label);
        std::fs::create_dir(&root).unwrap();
        let mut records = Vec::new();
        for n in 0..4 {
            let record = root.join(format!("child-{n}.pid"));
            let source = format!(
                "fn main[proc]() waits -> int in 0..255:\n  started <= proc.start({:?}, args: [\"leak\", {:?}, {:?}])\n  if started is IoError: return 41\n  ended <= started.wait()\n  if ended != 0: return 42\n  0\n",
                helper.to_str().unwrap(),
                record.to_str().unwrap(),
                release.to_str().unwrap()
            );
            std::fs::write(root.join(format!("test_{n}.lsc")), source).unwrap();
            records.push(record);
        }
        let before = native_count(&helper, "inventory", None);
        let out = run(&mut tester(dir, &root, off));
        expect_note(&out, None, 4);
        // Both reads occur before this Rust test / mac-ci job returns.
        let after = native_count(&helper, "inventory", None);
        let owned: usize = records.iter().map(|record| native_count(&helper, "live", Some(record))).sum();
        println!(
            "intra-job {label}: same-uid before={before} after={after}; owned live setsid orphans={owned}"
        );
        counts.push(owned);
        std::fs::write(&release, "done").unwrap();
        for record in &records {
            assert_eq!(native_count(&helper, "wait-gone", Some(record)), 0);
        }
        std::fs::remove_file(&release).unwrap();
    }
    assert_eq!(counts, [4, 0], "control must leak; default must settle before the post-run sweep");
}

#[test]
fn macos_lsc_test_checks_both_live_slots_reclaims_dead_names_and_suppresses_off_notes() {
    let fresh = fresh("slots");
    let dir = &fresh.0;
    let helper = helper(dir);
    let plain = suite(dir, "plain", 3, CLEAN);
    let containing = suite(dir, "containing", 3, USE_REMAINING_SLOT);
    for (mask, state, off, uses_slot) in [
        (0, "live", false, true),
        (0x200, "live", false, true),
        (0x10, "live", false, true),
        (0x210, "live", false, false),
        (0x200, "live", true, true),
        (0x10, "live", true, true),
        (0x210, "live", true, false),
        (0x210, "dead", false, true),
    ] {
        let mut command = Command::new(&helper);
        command
            .arg("slots")
            .arg(format!("0x{mask:x}"))
            .arg(state)
            .arg(lsc_test_compiler::path())
            .args(["test", "--jobs", "1", "--timeout", "10s"])
            .arg(if uses_slot { &containing } else { &plain })
            .current_dir(dir);
        environment(&mut command, dir, off);
        let out = run(&mut command);
        let expected = (mask != 0 && state == "live" && !off).then_some(mask);
        expect_note(&out, expected, 3);
    }
}

#[test]
fn macos_nested_lsc_test_preserves_the_remaining_slot_and_notes_once_on_stderr() {
    let fresh = fresh("nested");
    let dir = &fresh.0;
    let inner = suite(dir, "inner", 3, USE_REMAINING_SLOT);
    let stdout = dir.join("inner.stdout");
    let stderr = dir.join("inner.stderr");
    let source = format!(
        "fn main[env, proc, fs.write]() waits -> int in 0..255:\n  out <= proc.output({:?}, args: [\"test\", \"--jobs\", \"1\", \"--timeout\", \"10s\", {:?}], inherit: true, timeout_ms: 120000)\n  if out is IoError: return 41\n  wrote_out <= fs.writeText({:?}, out.stdout.textLossy())\n  if wrote_out is IoError: return 42\n  wrote_err <= fs.writeText({:?}, out.stderr.textLossy())\n  if wrote_err is IoError: return 43\n  if out.status != 0: return 44\n  0\n",
        lsc_test_compiler::path(),
        inner.to_str().unwrap(),
        stdout.to_str().unwrap(),
        stderr.to_str().unwrap()
    );
    // The outer invocation itself supplies containment; the fixture
    // launches an ordinary inner `lsc test`, not a synthetic extra slot.
    let outer = dir.join("outer");
    std::fs::create_dir(&outer).unwrap();
    std::fs::write(outer.join("test_nested.lsc"), source).unwrap();
    for off in [false, true] {
        let out = run(&mut tester(dir, &outer, off));
        expect_note(&out, None, 1);
        let observed = Output {
            status: out.status,
            stdout: std::fs::read(&stdout).unwrap(),
            stderr: std::fs::read(&stderr).unwrap(),
        };
        expect_note(&observed, if off { None } else { Some(0x200) }, 3);
    }
}

#[test]
fn macos_lsc_test_off_restores_empty_env_and_default_forwards_its_tracking_token() {
    let fresh = fresh("environment");
    let dir = &fresh.0;
    for off in [false, true] {
        let source = format!(
            r#"fn main[env, proc]() waits -> int in 0..255:
  own = env.getRaw("__LSC_CONTAIN")?.textLossy() ?: ""
  child <= proc.output("/usr/bin/env", args: [], env: [], inherit: false, timeout_ms: 10000)
  if child is IoError: return 41
  if child.status != 0: return 42
  shown = child.stdout.textLossy().trim()
  if {off}:
    if own != "" or shown != "": return 43
  else:
    if own.length() != 16: return 44
    if shown != f'__LSC_CONTAIN=${{own}}': return 45
  0
"#
        );
        let root = suite(dir, if off { "off" } else { "default" }, 1, &source);
        let out = run(&mut tester(dir, &root, off));
        expect_note(&out, None, 1);
    }
}

fn percentile(values: &[f64], fraction: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() as f64 * fraction).ceil() as usize).saturating_sub(1)]
}

/// Explicit hand-run wall-time qualification, not a functional-suite
/// slowdown. Twenty paired samples each run the actual 100-program
/// `lsc test` suite. AB/BA pairing counters order drift, and both modes
/// are warmed before measuring. The runner's per-test displayed time
/// excludes cleanup, so the measurement uses whole-suite wall time / 100.
#[test]
#[ignore = "live 100-test containment benchmark; run explicitly with --ignored --nocapture"]
fn macos_100_clean_tests_containment_overhead() {
    let fresh = fresh("benchmark");
    let dir = &fresh.0;
    let root = suite(dir, "hundred", 100, CLEAN);
    for off in [true, false] {
        expect_note(&run(&mut tester(dir, &root, off)), None, 100);
    }
    let mut off_ms = Vec::new();
    let mut default_ms = Vec::new();
    let mut added = Vec::new();
    for pair in 0..20 {
        let mut pair_off = 0.0;
        let mut pair_default = 0.0;
        for off in if pair % 2 == 0 { [true, false] } else { [false, true] } {
            let began = Instant::now();
            let out = run(&mut tester(dir, &root, off));
            let wall_ms = began.elapsed().as_secs_f64() * 1000.0;
            expect_note(&out, None, 100);
            println!("benchmark pair={pair} contain_off={off} tests=100 wall_ms={wall_ms:.6}");
            if off {
                pair_off = wall_ms;
                off_ms.push(wall_ms);
            } else {
                pair_default = wall_ms;
                default_ms.push(wall_ms);
            }
        }
        added.push((pair_default - pair_off) / 100.0);
    }
    let mut ordered = added.clone();
    ordered.sort_by(f64::total_cmp);
    let median = (ordered[9] + ordered[10]) / 2.0;
    let p95 = percentile(&added, 0.95);
    println!(
        "containment_benchmark_summary {{\"tests\":100,\"pairs\":20,\"off_suite_ms\":{off_ms:?},\"default_suite_ms\":{default_ms:?},\"added_per_test_ms\":{added:?},\"median_added_ms\":{median:.6},\"p95_added_ms\":{p95:.6},\"median_limit_ms\":15,\"p95_limit_ms\":30}}"
    );
    assert!(
        median <= 15.0 && p95 <= 30.0,
        "100-test added-per-test bar: median={median:.6} ms p95={p95:.6} ms"
    );
}
