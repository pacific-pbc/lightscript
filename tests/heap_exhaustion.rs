//! A native program that outgrows its heap budget writes one
//! line to standard error, then stops with SIGKILL: a shell reports status
//! 137 (128 + 9), and `lsc run` exits 1, as for any death by a signal
//! (docs/m4-strings-lists.md, "The memory budget", item 6). Before, the stop
//! wrote nothing, and a program run through `lsc run` exited 1 with an empty
//! standard error. Its checks of the place a stop names in a program
//! compiled from a string, and of a runtime helper's caller as LLVM kept
//! it, used the Rust lsc's library and went with its sources
//! when it was deleted; `two_tasks_that_run_out_at_once_write_one_line`
//! checks a function's own place.
#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The program of the report (Oct 10 2026), in today's
/// interpolation syntax: it pushes strings until the heap budget runs out.
const GROW: &str = r#"fn main[log]():
  print("started")
  mut xs: List<str> = []
  let i = 0
  while i < 10000000:
    now xs.push(f'item number ${i} with some padding text')
    now i = i + 1
  print(xs.length())
"#;

/// `tryPush` until the budget refuses, so the heap allocator has refused a
/// request that the program handles.
const REFUSE: &str = r#"fn refuse() -> bool:
  mut xs: List<int> = []
  let more = true
  while more:
    pushed = now xs.tryPush(7)
    if pushed is null:
      now more = false
  return xs.length() > 0
"#;

fn workspace(name: &str, source: &str) -> (PathBuf, PathBuf) {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("heap_exhaustion").join(name);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, source).unwrap();
    (directory, file)
}

fn lsc() -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE", "off").env_remove("LSC_RUN_CACHE_LOG");
    command
}

fn build(name: &str, source: &str, memory: &str) -> PathBuf {
    let (directory, file) = workspace(name, source);
    let executable = directory.join("main");
    let built = lsc()
        .args(["build", "--dev", "--memory", memory])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    executable
}

/// The line for a stop in GROW's `main`, built from `file`, at the push on
/// its line `at` (L3.4: the line names where the budget ran out), the file
/// by its name in the program's folder.
fn line(budget: &str, file: &Path, at: usize) -> String {
    format!(
        "lsc: out of memory: the heap budget ({budget}) ran out in main ({}:{at}); build with a larger --memory\n",
        file.file_name().unwrap().to_str().unwrap()
    )
}

#[test]
fn an_exhausted_heap_writes_one_line_then_stops_with_sigkill() {
    let executable = build("grow-1mb", GROW, "1_mib");
    let output = Command::new(&executable).output().unwrap();
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "started\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        line("1 MiB", &executable.with_file_name("main.lsc"), 6)
    );
}

#[test]
fn a_shell_reports_the_stop_as_status_137() {
    let executable = build("grow-1mb-shell", GROW, "1_mib");
    // `exit $?` keeps the shell from replacing itself with the program.
    let output = Command::new("/bin/sh").arg("-c").arg("\"$0\"; exit $?").arg(&executable).output().unwrap();
    assert_eq!(output.status.code(), Some(137), "{:?}", output.status);
    // The shell may add its own report of the kill, such as bash's `Killed`.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with(&line("1 MiB", &executable.with_file_name("main.lsc"), 6)), "{stderr}");
}

/// Two tasks that grow lists until the budget runs out, on two workers:
/// one line, whole, then SIGKILL, each run. One thread claims the line; the
/// other's stop finds the claim taken and waits for the kill (lsc's
/// heap.lsc, `allocOps`, which gives the heap's lock back first;
/// runtime/heap.lsc, `heapStop`).
const TWO_TASKS: &str = r#"fn grow(tag: int) -> int:
  mut xs: List<str> = []
  let i = 0
  while i < 10000000:
    now xs.push(f'item ${tag} number ${i} with some padding text')
    now i = i + 1
  xs.length()

fn main[log, task]():
  tasks.all:
    a = task grow(1)
    b = task grow(2)
  print("done")
"#;

#[test]
fn two_tasks_that_run_out_at_once_write_one_line() {
    let executable = build("two-tasks-8mb", TWO_TASKS, "8_mib");
    let place = "ran out in grow (main.lsc:5)".to_string();
    for run in 0..5 {
        let output = Command::new(&executable).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.signal(), Some(9), "run {run}: {:?}: {stderr}", output.status);
        assert_eq!(stderr.lines().count(), 1, "run {run}: {stderr}");
        assert!(stderr.starts_with("lsc: out of memory: the heap budget (8 MiB) "), "run {run}: {stderr}");
        assert!(stderr.ends_with(&format!("{place}; build with a larger --memory\n")), "run {run}: {stderr}");
    }
}

/// An explicit 64 MiB cap still maps a death by a signal to status 1
/// (docs/script-mode.md, item 8.1).
#[test]
fn lsc_run_shows_the_line_and_exits_1() {
    let (_, file) = workspace("run-capped", GROW);
    let output = lsc().args(["run", "--dev", "--memory", "64_mib"]).arg(&file).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{:?}: {stderr}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "started\n", "{stderr}");
    assert_eq!(stderr, line("64 MiB", &file, 6));
}

/// `lsc run` takes `--memory` and `--stack` before its first
/// source; after a source, both are the program's own arguments. Before,
/// `lsc run` had no budget flags: a `--memory` after the source went to the
/// program, which kept the 64 MiB default (the fugue bench candidate's
/// "raising --memory did not fix it").
#[test]
fn lsc_run_takes_the_budgets_before_its_first_source() {
    let source =
        GROW.replace("fn main[log]():\n", "fn main[args, log]():\n  for a in args.list(): print(a)\n");
    let (directory, file) = workspace("run-budgets", &source);
    let output = lsc()
        .args(["run", "--dev", "--memory", "1_mib", "--stack", "8_mib"])
        .arg(&file)
        .args(["--memory", "2_mib"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{:?}: {stderr}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "--memory\n2_mib\nstarted\n", "{stderr}");
    assert_eq!(stderr, line("1 MiB", &file, 7));
    // A script: the budget before it is lsc's, as a `#!` header's flags are,
    // and every argument after it is the program's, `--` included.
    let script = directory.join("grow");
    std::fs::write(&script, format!("#!/usr/bin/env -S lsc run\n{source}")).unwrap();
    let output = lsc()
        .args(["run", "--dev", "--memory", "2_mib"])
        .arg(&script)
        .args(["--", "a.lsc"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{:?}: {stderr}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "--\na.lsc\nstarted\n", "{stderr}");
    assert_eq!(stderr, line("2 MiB", &script, 8));
}

/// `--memory=<size>` is one word, before `run`'s first source
/// as in `build`; after the source, it is the program's.
#[test]
fn a_budget_can_be_one_word() {
    let source =
        GROW.replace("fn main[log]():\n", "fn main[args, log]():\n  for a in args.list(): print(a)\n");
    let (directory, file) = workspace("one-word-budget", &source);
    let output = lsc()
        .args(["run", "--dev", "--memory=1_mib", "--stack=8_mib"])
        .arg(&file)
        .arg("--memory=2_mib")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "--memory=2_mib\nstarted\n", "{stderr}");
    assert_eq!(stderr, line("1 MiB", &file, 7));
    let executable = directory.join("main");
    let built = lsc()
        .arg("build")
        .arg("--dev")
        .arg(&file)
        .args(["-o"])
        .arg(&executable)
        .arg("--memory=2_mib")
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let output = Command::new(&executable).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), line("2 MiB", &file, 7));
}

/// The run cache keys on the budgets (docs/script-mode.md, "The build
/// cache", item 2.3), so a build with one budget never runs for another.
#[test]
fn the_run_cache_keeps_each_budget_apart() {
    let (directory, file) = workspace("run-budget-cache", GROW);
    let cache = directory.join("cache");
    std::fs::remove_dir_all(&cache).ok();
    let run = |memory: &str| {
        let mut command = lsc();
        // Its own limits, not an inherited one (our CI's test parts carry
        // one): the third run's hit needs the first run's entry kept.
        command
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_RUN_CACHE_MAX_BYTES")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .env("LSC_RUN_CACHE_LOG", "1")
            .env("XDG_CACHE_HOME", &cache);
        let output = command.args(["run", "--dev", "--memory", memory]).arg(&file).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{memory}: {:?}", output.status);
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    assert_eq!(run("1_mib"), format!("lsc run: cache miss\n{}", line("1 MiB", &file, 6)));
    assert_eq!(run("2_mib"), format!("lsc run: cache miss\n{}", line("2 MiB", &file, 6)));
    assert_eq!(run("1_mib"), format!("lsc run: cache hit\n{}", line("1 MiB", &file, 6)));
}

/// A refused `tryPush` is a value the program handles: no line, status 0.
#[test]
fn a_handled_refusal_writes_nothing() {
    let source = format!("{REFUSE}\nfn main[log]():\n  print(refuse())\n");
    let output = Command::new(build("refuse-1mb", &source, "1_mib")).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// `Bytes.tryWithCapacity` gives `null` where the budget
/// refuses the buffer, writes no line, and the program goes on.
#[test]
fn a_refused_try_with_capacity_gives_null() {
    let source = "fn main[log]():\n  big = Bytes.tryWithCapacity(4000000)\n  print(big is null)\n  \
                  small = Bytes.tryWithCapacity(64) ?: Bytes.withCapacity(0)\n  print(small.length())\n";
    let output = Command::new(build("try-with-capacity-1mb", source, "1_mib")).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n0\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// A deadlock after a handled refusal names only the deadlock.
#[test]
fn a_deadlock_after_a_handled_refusal_names_only_the_deadlock() {
    let source = format!(
        "{REFUSE}\nfn main[task, log]():\n  print(refuse())\n  ch = Channel<int>(capacity: 1)\n  \
         value <= ch.receive()\n  print(value ?: 0)\n"
    );
    let output = Command::new(build("refuse-deadlock-1mb", &source, "1_mib")).output().unwrap();
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "deadlock: every task is waiting\n");
}

/// The default keeps more than the former 64 MiB cap live. Reading every
/// retained buffer after the final allocation also checks earlier contents.
#[test]
fn the_default_heap_grows_beyond_64_mib() {
    let source = r#"fn main[log]():
  mut kept: List<Bytes> = []
  let i = 0
  while i < 5:
    mut block = Bytes.withCapacity(16777216)
    now block.push(i.to(uint8, wrap))
    now kept.push(block)
    now i = i + 1
  let sum = 0
  for block in kept:
    now sum = sum.add(int(block.get(0) ?: 255), wrap)
  print(kept.length())
  print(sum)
"#;
    let (_, file) = workspace("run-growable", source);
    let output = lsc().args(["run", "--dev"]).arg(&file).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n10\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// An allocation that cannot fail spends the
/// emergency reserve where the budget refuses it, so the program reaches
/// its next fallible point; there the reserve is spent, and the try form
/// gives `null`. Once the program frees memory, the next one takes a new
/// reserve and succeeds.
const SURVIVE: &str = r#"fn main[log]():
  let mut kept: List<Bytes> = []
  let going = true
  let rounds = 0
  while going and rounds < 100000:
    mut block = Bytes.withCapacity(1048576)
    now block.push(1)
    now kept.push(block)
    probe = Bytes.tryWithCapacity(16)
    if probe is null:
      now going = false
    now rounds = rounds + 1
  print(going)
  now kept = []
  again = Bytes.tryWithCapacity(16)
  print(again is null)
  mut xs: List<int> = []
  pushed = now xs.tryPush(1)
  print(pushed is null)
"#;

#[test]
fn a_capped_heap_spends_its_reserve_and_reports_it_at_the_next_try_form() {
    let output = Command::new(build("survive-64mb", SURVIVE, "64_mib")).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "false\nfalse\nfalse\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// While the heap is short, `fs.readText` reports it as an IoError, even
/// for a file that the free memory could hold, and never spends the
/// reserve; once the program frees memory, it reads again.
#[test]
fn a_short_heap_reports_itself_at_fs_read_text() {
    let source = r#"fn main[fs, log]():
  let mut kept: List<Bytes> = []
  let going = true
  let rounds = 0
  while going and rounds < 100000:
    mut block = Bytes.withCapacity(1048576)
    now block.push(1)
    now kept.push(block)
    probe = Bytes.tryWithCapacity(16)
    if probe is null:
      now going = false
    now rounds = rounds + 1
  print(going)
  short <= fs.readTextStrict("main.lsc")
  print(short is IoError)
  now kept = []
  again <= fs.readTextStrict("main.lsc")
  print(again is IoError)
"#;
    let executable = build("short-read-64mb", source, "64_mib");
    let output = Command::new(&executable).current_dir(executable.parent().unwrap()).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "false\ntrue\nfalse\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// The default heap under an address-space limit (`ulimit -v`, which Linux
/// enforces and macOS does not): where the OS refuses it more memory, the
/// reserve carries the program to its next try form, as under a cap. A
/// program with no try form still stops with the OS's line and SIGKILL.
#[cfg(target_os = "linux")]
#[test]
fn the_default_heap_survives_an_os_refusal_until_its_next_try_form() {
    let limited = |name: &str, source: &str| {
        let (directory, file) = workspace(name, source);
        let executable = directory.join("main");
        let built = lsc().args(["build", "--dev"]).arg(&file).arg("-o").arg(&executable).output().unwrap();
        assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
        Command::new("sh").arg("-c").arg("ulimit -v 1000000; exec \"$0\"").arg(&executable).output().unwrap()
    };
    let output = limited("survive-ulimit", SURVIVE);
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "false\nfalse\nfalse\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));

    let grow = r#"fn main[log]():
  print("started")
  mut kept: List<Bytes> = []
  let i = 0
  while i < 100000:
    mut block = Bytes.withCapacity(1048576)
    now block.push(1)
    now kept.push(block)
    now i = i + 1
  print(kept.length())
"#;
    let output = limited("grow-ulimit", grow);
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "started\n");
    // L3.4: `Bytes.withCapacity`'s helper is refused, so the line names its
    // caller with the line of its `fn`, on x86_64 (the heap-budget design,
    // "Known gaps").
    let place =
        if cfg!(target_arch = "x86_64") { " in main (main.lsc:1)".to_string() } else { String::new() };
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("lsc: out of memory: the operating system refused a heap allocation{place}\n")
    );
}

/// Under a budget of 16
/// MiB or more, where blocks of 8 KiB or more have size classes, a block
/// that the heap's current chunk, or a freed run, holds only at its own
/// size takes that size, as on main, where no new chunk can be mapped.
/// Under an address-space limit (`ulimit -v`, enforced by Linux) the
/// program fills the address space, gives back one 1 MiB mapping, so one
/// new chunk can be mapped and no second, sets that chunk's rest to
/// 9,104 bytes, then asks for a 9,049-byte block (its own size 9,104, its
/// class 9,216), which only `budgetChunkFitOps` fits, frees it, and asks
/// for a 9,000-byte block (its own size 9,040, its class 9,216), which
/// only a cut at its own size (`exactSizeOps`) takes from the freed run.
/// Run r10477r8 (a PR build host, Nov 17), 64 MiB budget: at limits of 80 to
/// 128 MiB the program prints `space true`, and main and this head print the
/// line below; round 5 (no chunk fit) gives `fit false cut false`, round 6
/// (classes in the cut) `cut false`. From 160 MiB the budget, not the address
/// space, runs out first, and the program prints `space false`, as it does
/// wherever less than 8 MiB of budget is left after the fill. Only a run with
/// `space true` counts, and at least one must: a limit too small to start the
/// program's threads, or one that prints `space false`, is skipped.
const FIT: &str = r#"fn main[log, mem]():
  mut held: List<Bytes> = []
  let k = 0
  while k < 1024:
    now held.push(Bytes.withCapacity(0))
    now k = k + 1
  // A block of 1 MiB, a mapping of its own, given back once the address
  // space is full.
  let big: Bytes | null = Bytes.tryWithCapacity(1048528)
  let slot = 0
  let size = 268435456
  while size >= 16:
    got = Bytes.tryWithCapacity(size)
    if got is Bytes and slot < held.length():
      now held[slot] = got
      now slot = slot + 1
    else:
      now size = size / 2
  full = slot
  // The address space, not the budget, ran out: over 8 MiB of budget is
  // left.
  space = mem.taken().add(8388608, saturate) < mem.budget()
  now big = null
  // A new chunk, with a block of 9,000 bytes at its class, 9,216 bytes;
  // then 1,030,256 bytes of blocks under 8 KiB, so the chunk has 9,104
  // bytes left.
  let ok = true
  let pad = 0
  while pad < 253:
    bytes = if pad == 0:
      9000
    else:
      if pad < 252: 4041 else: 2105
    got = Bytes.tryWithCapacity(bytes)
    if got is Bytes and slot < held.length():
      now held[slot] = got
      now slot = slot + 1
    else:
      now ok = false
    now pad = pad + 1
  // 9,049 bytes: its own size, 9,104 bytes, fits the chunk; its class
  // does not, and no chunk can be mapped.
  let fit: Bytes | null = Bytes.tryWithCapacity(9049)
  fitted = fit is Bytes
  now fit = null
  // 9,000 bytes, 9,040 at its own size, cut from the 9,104 just freed.
  cut = Bytes.tryWithCapacity(9000)
  print(f'full ${full > 0} space ${space} set ${ok} fit ${fitted} cut ${cut is Bytes}')
"#;

#[cfg(target_os = "linux")]
#[test]
fn a_budget_heap_fits_a_block_at_its_own_size_when_mapping_fails() {
    let executable = build("fit-ulimit", FIT, "64_mib");
    let mut exhausted = 0;
    for limit in [81920, 98304, 131072, 163840] {
        let output = Command::new("sh")
            .arg("-c")
            .arg(format!("ulimit -v {limit}; exec \"$0\""))
            .arg(&executable)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stderr.contains("cannot start a thread") || stdout.contains("space false") {
            continue;
        }
        exhausted += 1;
        assert!(output.status.success(), "{limit} KiB: {:?}: {stderr}", output.status);
        assert_eq!(stdout, "full true space true set true fit true cut true\n", "{limit} KiB");
    }
    assert!(exhausted > 0, "no limit ran out of address space with budget left");
}

/// Keep the original subprocess workload as a functional budget check.
/// Its pipe-read boundaries depend on scheduling even with fixed child
/// sizes, so its allocator footprint is not a stable size-class oracle.
/// The direct allocation probe below checks that property separately.
const SHIFTING_OUTPUTS: &str = r#"fn run[proc](n: int) -> int:
  out <= proc.output("/usr/bin/head", args: ["-c", n.text(), "/dev/zero"], timeout_ms: 30000)
  if out is IoError: return -1
  if out.status != 0: return -1
  out.stdout.length()

fn main[log, proc, mem]():
  // A first few calls, so that the heap's own first blocks are not counted.
  let i = 0
  while i < 20:
    _ <= run(12236)
    now i = i + 1
  start = mem.taken()
  let seed = 12345
  let failed = 0
  let j = 0
  while j < 5000:
    now seed = (seed * 1103515245 + 12345) % 2147483648
    n = 8000 + seed % 272000
    got <= run(n)
    if got != n: now failed = failed.add(1, saturate)
    now j = j + 1
  print(f'grown ${mem.taken().sub(start, saturate)} failed ${failed}')
"#;

#[test]
fn a_budget_heap_collects_shifting_subprocess_outputs() {
    let executable = build("shifting-outputs", SHIFTING_OUTPUTS, "64_mib");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    let words: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(words.len(), 4, "{stdout}");
    assert_eq!(words[3], "0", "calls failed: {stdout}");
}

/// Ascending output capacities share one mid-size class. Each round keeps
/// a larger barrier alive before dropping its output, so reclaim cannot
/// merge adjacent output holes to rescue an allocator without classes.
/// Reading the output after creating the barrier keeps their lifetimes
/// overlapping; reading all barriers at the end keeps those holes apart.
/// With a 64 MiB budget, three Dec 6 Linux runs grew 21,057,536 bytes
/// each; setting heap.lsc's `midClasses(memory)` to `memory == 0` grew
/// 37,816,320 each. Keep the original 32 MiB bound, without pipe timing.
/// This is plain/unchecked, not a tests/programs checked-heap probe.
const SHIFTING_CLASS_BLOCKS: &str = r#"fn round(n: int in 65536..69632) -> (Bytes, bool):
  mut output = Bytes.withCapacity(n)
  now output.append(Bytes([7, 8, 9]))
  mut barrier = Bytes.withCapacity(80000)
  now barrier.append(Bytes([4, 5, 6]))
  ok = output.get(0) == 7 and output.get(2) == 9
  (barrier, ok)

fn main[log, mem]():
  mut held: List<Bytes> = []
  let failed = 0
  start = mem.taken()
  for i in 0.until(256):
    (barrier, ok) = round(65536 + 16 * i)
    if not ok: now failed = failed.add(1, saturate)
    now held.push(barrier)
  for barrier in held:
    if barrier.get(0) != 4 or barrier.get(2) != 6:
      now failed = failed.add(1, saturate)
  print(f'grown ${mem.taken().sub(start, saturate)} failed ${failed}')
"#;

#[test]
fn a_budget_heap_keeps_shifting_outputs_in_size_classes() {
    let executable = build("shifting-classes", SHIFTING_CLASS_BLOCKS, "64_mib");
    let output = Command::new(&executable).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{:?}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    let words: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(words.len(), 4, "{stdout}");
    let grown: u64 = words[1].parse().unwrap();
    assert_eq!(words[3], "0", "buffer content changed: {stdout}");
    assert!(grown <= 32 << 20, "mem.taken() grew {grown} bytes over 256 rounds: {stdout}");
}

/// A program that wrote through `stdio.output`, which turns
/// the descriptor nonblocking and saves its modes (runtime/streams.lsc),
/// then ran out of memory, puts the modes back before its SIGKILL, as
/// `lsc.heap_stop` runs `lsc.stop_hook` (compiler/lsc/heap.lsc,
/// `stopHookOps`): the pipe the harness gave it as standard output is
/// blocking again afterwards. Before, the stop left it nonblocking, so
/// the next program to write to that pipe or terminal could get EAGAIN.
#[test]
fn an_exhausted_heap_puts_the_standard_streams_modes_back() {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fcntl(fd: i32, command: i32, ...) -> i32;
    }
    #[cfg(target_os = "macos")]
    const NONBLOCK: i32 = 4;
    #[cfg(target_os = "linux")]
    const NONBLOCK: i32 = 2048;
    let source = "fn main[log, stdio]():\n  _ <= stdio.output.write(\"started\\n\".bytes())\n  mut xs: List<str> = []\n  let i = 0\n  while i < 10000000:\n    now xs.push(f'item number ${i} with some padding text')\n    now i = i + 1\n  print(xs.length())\n";
    let executable = build("stream-grow", source, "1_mib");
    let (mut reader, writer) = std::io::pipe().unwrap();
    // SAFETY: `writer` keeps the descriptor open; F_GETFL (3) touches no
    // Rust memory.
    let flags = |fd: i32| unsafe { fcntl(fd, 3) };
    let fd = writer.as_raw_fd();
    assert_eq!(flags(fd) & NONBLOCK, 0, "the pipe starts blocking");
    let kept = writer.try_clone().unwrap();
    let output = Command::new(&executable)
        .stdout(std::process::Stdio::from(writer))
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("lsc: out of memory: the heap budget (1 MiB) "), "{stderr}");
    assert_eq!(flags(kept.as_raw_fd()) & NONBLOCK, 0, "the stop left standard output nonblocking");
    drop(kept);
    let mut shown = String::new();
    std::io::Read::read_to_string(&mut reader, &mut shown).unwrap();
    assert_eq!(shown, "started\n");
}
