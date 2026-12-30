//! The run cache's reader leases and their backstop, end to end through
//! `lsc run` and `lsc test` (the run cache design, Option 2
//! with Option 3a as its backstop; its "Tests first", items 1.6, 2 and 3).
//! compiler/lsc/run_lease.test.lsc holds each step of the protocol in a
//! fixed order on real files; these hold the commands to it, with a second
//! process as the second actor.
//!
//! The order is fixed, never timed. `lsc run` prints a kept entry's
//! warnings after its check and before its start (compiler/lsc/run.lsc,
//! `runTool`), each with one blocking write(2) (runtime/print.lsc). So a
//! kept entry whose meta file holds a marker and then far more warnings
//! than a pipe holds stops `lsc run` there: the test reads standard error
//! up to the marker, acts as the second actor while `lsc run` waits on the
//! full pipe, and only then reads on, which lets the run start its program.
//! `lsc test` holds a test's lease until the test ends, so a test program
//! that runs the second actor itself acts between its check and its end.

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A program that prints one line, so a run that started it says so.
const A: &str = "fn main[log]():\n  log(\"a ran\")\n";

/// Another program, whose run's miss prunes the cache.
const B: &str = "fn main[log]():\n  log(\"b ran\")\n";

/// The first warning of a padded entry (`pad_warnings`).
const MARKER: &str = "LEASE-MARKER";

/// A fresh directory, with its own cache home in it.
fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("run-cache-lease").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.lsc"), A).unwrap();
    std::fs::write(dir.join("b.lsc"), B).unwrap();
    dir
}

fn cache_home(dir: &Path) -> PathBuf {
    dir.join("cache")
}

fn run_dir(dir: &Path) -> PathBuf {
    cache_home(dir).join("lsc").join("run")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `lsc <args>` in `dir`, with its cache home, the cache log on, the
/// diagnostics log off, and `env` set.
fn lsc_command(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", cache_home(dir))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .envs(env.iter().copied());
    command
}

fn lsc(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    lsc_command(dir, args, env).output().unwrap()
}

fn shown(out: &Output) -> String {
    format!("exit {:?}\nstdout:\n{}\nstderr:\n{}", out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// The keys of the run cache's kept programs: its folders named by a key,
/// `<key>/<name>` (compiler/lsc/run.lsc, `runEntryPath`), each with the
/// names of the programs in it.
fn kept(dir: &Path) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    let Ok(listing) = std::fs::read_dir(run_dir(dir)) else {
        return found;
    };
    for entry in listing {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name.len() != 64 || !path.is_dir() {
            continue;
        }
        let mut programs: Vec<String> = std::fs::read_dir(&path)
            .unwrap()
            .map(|p| p.unwrap().file_name().to_str().unwrap().to_string())
            .collect();
        programs.sort();
        found.push((name, programs));
    }
    found.sort();
    found
}

/// The key of the one kept program named `name`.
fn key_of(dir: &Path, name: &str) -> String {
    let keys: Vec<String> = kept(dir)
        .into_iter()
        .filter(|(_, programs)| programs.iter().any(|p| p == name))
        .map(|(key, _)| key)
        .collect();
    assert_eq!(keys.len(), 1, "the entries kept for {name}: {:?}", kept(dir));
    keys[0].clone()
}

/// The meta file of `key`'s entry for `a`: line 1 the cache's version,
/// line 2 the program's identity, then each warning ended by a NUL
/// (compiler/lsc/cache.lsc). Its warnings become `MARKER` and then 512
/// lines of 1,023 bytes, far more than a pipe holds (64 KiB on Linux), so
/// `lsc run`'s hit stops on its standard error after the marker. It is
/// written under another name and moved over, as the cache moves a meta
/// file in.
fn pad_warnings(dir: &Path, key: &str) {
    let meta = run_dir(dir).join(format!("{key}.a.meta"));
    let bytes = std::fs::read(&meta).unwrap();
    let second = bytes.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(1).map(|(at, _)| at).unwrap();
    // The warnings are sets (run.lsc, `runWarningSet`): the run's sources
    // as written, which stay, then how many warnings follow.
    let word = second + 1 + bytes[second + 1..].iter().position(|b| *b == 0).unwrap();
    let mut padded = bytes[..=word].to_vec();
    padded.extend_from_slice(b"513");
    padded.push(0);
    padded.extend_from_slice(MARKER.as_bytes());
    padded.push(0);
    let line = "w".repeat(1023);
    for _ in 0..512 {
        padded.extend_from_slice(line.as_bytes());
        padded.push(0);
    }
    let staged = run_dir(dir).join(format!(".build-pad-{key}"));
    std::fs::write(&staged, &padded).unwrap();
    std::fs::rename(&staged, &meta).unwrap();
    // Sealed again, as the cache seals what it writes (cache.lsc,
    // `cacheSealedWrite`), so the hit takes the padded warnings.
    cache_seal::reseal_record(&meta);
}

/// `lsc run a.lsc` in `dir`, held after its check of A's padded entry
/// (`pad_warnings`): `between` runs once its standard error has shown the
/// marker, and `lsc run` can start A only after that, when the rest of its
/// standard error is read.
fn run_a_with_a_step_between_check_and_start(dir: &Path, between: impl FnOnce()) -> Output {
    let mut child = lsc_command(dir, &["run", "a.lsc"], &[])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let mut seen = Vec::new();
    let mut chunk = [0u8; 4096];
    while !text(&seen).contains(MARKER) {
        let n = stderr.read(&mut chunk).unwrap();
        assert!(n > 0, "lsc run ended before it printed the entry's warnings:\n{}", text(&seen));
        seen.extend_from_slice(&chunk[..n]);
    }
    between();
    stderr.read_to_end(&mut seen).unwrap();
    let mut stdout = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut stdout).unwrap();
    let status = child.wait().unwrap();
    Output { status, stdout, stderr: seen }
}

/// A kept, padded entry for A, from a first run (`pad_warnings`), and its
/// key.
fn padded_entry(dir: &Path) -> String {
    let first = lsc(dir, &["run", "a.lsc"], &[]);
    assert!(first.status.success(), "{}", shown(&first));
    assert_eq!(text(&first.stdout), "a ran\n", "{}", shown(&first));
    let key = key_of(dir, "a");
    pad_warnings(dir, &key);
    key
}

/// The phrase `lsc run` and `lsc test` say of a kept program gone before it
/// started (compiler/lsc/run.lsc, `keptRemoved`), whose last words tools
/// match.
const GONE: &str = "was removed before it started";

/// Test case 2: `lsc run` checks A under its lease; another lsc
/// prunes toward a zero-byte limit (`LSC_RUN_CACHE_MAX_BYTES=0`),
/// preserving its own entry and leased A; then the run starts A.
#[test]
fn a_prune_by_another_lsc_between_the_check_and_the_start_leaves_the_leased_program() {
    let dir = workspace("protocol-prune");
    let key = padded_entry(&dir);
    let mut pruner = None;
    let ran = run_a_with_a_step_between_check_and_start(&dir, || {
        pruner = Some(lsc(&dir, &["run", "b.lsc"], &[("LSC_RUN_CACHE_MAX_BYTES", "0")]));
    });
    let pruner = pruner.unwrap();
    assert!(pruner.status.success(), "the pruning run: {}", shown(&pruner));
    assert_eq!(text(&pruner.stdout), "b ran\n", "the pruning run: {}", shown(&pruner));
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "a ran\n", "{}", shown(&ran));
    assert!(!text(&ran.stderr).contains(GONE), "{}", shown(&ran));
    assert!(kept(&dir).iter().any(|(k, _)| *k == key), "A's entry went: {:?}", kept(&dir));
}

/// Test case 2's variant: an older release's prune takes no lock,
/// so A's files go between the check and the start. The start fails, the
/// backstop makes it a miss, the run builds A again, with the phrase in
/// the cache log, and runs it.
#[test]
fn an_older_prune_between_the_check_and_the_start_builds_again_once() {
    let dir = workspace("older-prune");
    let key = padded_entry(&dir);
    let ran = run_a_with_a_step_between_check_and_start(&dir, || {
        std::fs::remove_dir_all(run_dir(&dir).join(&key)).unwrap();
        std::fs::remove_file(run_dir(&dir).join(format!("{key}.a.meta"))).unwrap();
        let _ = std::fs::remove_file(run_dir(&dir).join(format!("{key}.a.meta.id")));
    });
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "a ran\n", "{}", shown(&ran));
    let said = text(&ran.stderr);
    let program = run_dir(&dir).join(&key).join("a");
    let line = format!("lsc run: cache miss: the kept program {} {GONE}\n", program.display());
    assert!(said.contains(&line), "no `{}` in the cache log: {}", line.trim_end(), shown(&ran));
    assert!(!said.contains("error:"), "{}", shown(&ran));
    assert!(kept(&dir).iter().any(|(k, _)| *k == key), "A was not kept again: {:?}", kept(&dir));
}

/// Test case 1.6: while a pruner holds A's lock, `lsc run`'s lease
/// is refused at its check and again at its install. Neither waits: the
/// run is a miss, builds, keeps A unleased, under the backstop, and runs
/// it. A wait would hold the run until the lock went, which here is after
/// the run.
#[test]
fn a_lease_refused_at_the_check_and_the_install_is_a_miss_that_never_waits() {
    let dir = workspace("refused-lease");
    let first = lsc(&dir, &["run", "a.lsc"], &[]);
    assert!(first.status.success(), "{}", shown(&first));
    let key = key_of(&dir, "a");
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(run_dir(&dir).join(format!("{key}.lock")))
        .unwrap();
    lock.try_lock().unwrap();
    let mut child = lsc_command(&dir, &["run", "a.lsc"], &[])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A bound on a wait that should never be, not an order: a build of A
    // takes seconds.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!("lsc run waited on the lock for 10 minutes");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let ran = child.wait_with_output().unwrap();
    drop(lock);
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "a ran\n", "{}", shown(&ran));
    assert!(
        text(&ran.stderr).contains("lsc run: cache miss: the entry's lease could not be taken\n"),
        "{}",
        shown(&ran)
    );
}

/// A test program runs the second actor itself: `lsc run` of the program
/// `LEASE_B` names, with `LSC_RUN_CACHE_MAX_BYTES=0`, whose miss removes
/// eligible unheld entries while this test's lease preserves its entry. It
/// reads each variable as `env.getRaw(name)?.textLossy()`, which
/// an lsc whose `env.get` can give an `IoError` (main since 8accceff)
/// compiles, and one whose can't; `env.get` with `is String` alone no
/// longer checks (compiler/lsc/typer_env_gets.lsc).
const PRUNING_TEST: &str = "fn main[env, proc]() -> int in 0..255:
  lsc = env.getRaw(\"LEASE_LSC\")?.textLossy()
  b = env.getRaw(\"LEASE_B\")?.textLossy()
  if lsc is str:
    if b is str:
      started <= proc.start(lsc, args: [\"run\", b], inherit: true, env: [\"LSC_RUN_CACHE_MAX_BYTES=0\"])
      if started is IoError: return 3
      status <= started.wait()
      if status is IoError: return 4
      if status != 0: return 5
      return 0
  2
";

/// Test case 3: `lsc test` holds a test's lease from its check
/// until the test ends, since its shell starts the program later. Here the
/// test itself runs another lsc whose zero-byte-limit prune preserves its
/// own entry and the test's leased entry, and the test passes.
#[test]
fn lsc_test_holds_its_lease_until_the_test_ends() {
    let dir = workspace("lsc-test");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t").join("test_prune.lsc"), PRUNING_TEST).unwrap();
    let b = dir.join("b.lsc");
    let env = [("LEASE_LSC", lsc_test_compiler::path()), ("LEASE_B", b.to_str().unwrap())];
    let tested = lsc(&dir, &["test", "--timeout", "10m", "t"], &env);
    assert!(tested.status.success(), "{}", shown(&tested));
    let entries = kept(&dir);
    assert!(
        entries.iter().any(|(_, programs)| programs.iter().any(|p| p.starts_with("test_prune"))),
        "the test's entry went while it ran: {entries:?}\n{}",
        shown(&tested)
    );
}

/// A program reproduces a PR build host's test_machine_sockets case (an earlier
/// case): it runs `lsc run` of the program `LEASE_B` names with
/// `LSC_RUN_CACHE_MAX_BYTES=0`, pruning eligible unheld entries, then
/// starts its own binary by the saved `/proc/self/exe` target with
/// `LEASE_AGAIN` set; that child exits 42 without pruning or starting
/// itself again. The children's output is not the test's: it prints its
/// path, so the test can see it ran from the run cache. Its exit status
/// says which step failed: 6 the path, 3 to 5 the prune, 7 the path gone
/// after the prune (a removed file reads as `<path> (deleted)`), 8 to 10
/// the run again. It reads each variable as `PRUNING_TEST` does.
#[cfg(target_os = "linux")]
const SELF_RUNNING: &str = "fn main[env, fs.read, proc, log]() -> int in 0..255:
  again = env.getRaw(\"LEASE_AGAIN\")?.textLossy()
  if again is str: return 42
  lsc = env.getRaw(\"LEASE_LSC\")?.textLossy()
  b = env.getRaw(\"LEASE_B\")?.textLossy()
  me <= fs.readLink(\"/proc/self/exe\")
  if me is IoError: return 6
  if lsc is str:
    if b is str:
      pruning <= proc.start(lsc, args: [\"run\", b], inherit: true, env: [\"LSC_RUN_CACHE_MAX_BYTES=0\"])
      if pruning is IoError: return 3
      pruned <= pruning.wait()
      if pruned is IoError: return 4
      if pruned != 0: return 5
      there <= fs.exists(me)
      if not (there is bool and there): return 7
      rerun <= proc.start(me, args: [], inherit: true, env: [\"LEASE_AGAIN=1\"])
      if rerun is IoError: return 8
      status <= rerun.wait()
      if status is IoError: return 9
      if status != 42: return 10
      log(f'ran from ${me}')
      return 0
  2
";

/// The end-to-end case: `lsc run` holds its lease until its
/// program exits, so a program that prunes the run cache from inside
/// itself and then runs its own path again (`SELF_RUNNING`) finds its
/// entry there, on each of `lsc run`'s three paths: a miss (round 1
/// builds it and keeps a manifest), a hit found by the sources' key
/// (round 2, which finds no manifest: round 1's prune took it, as no lease
/// holds a manifest) and a hit found by the manifest a run that prunes
/// nothing kept just before (round 3, run.lsc's fast path). Each round's
/// pruner is a new program, so its miss prunes, and each prune removes the
/// entry no run holds that the round before left: round 1's A's, round 2's
/// the first pruner's, round 3's the second's. The program's own entry
/// stays through all three. With the lease ended at the start, as it was before,
/// round 1's prune removes the running program's folder and it
/// exits 7.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_prunes_the_cache_and_runs_its_own_path_again_keeps_its_entry() {
    let dir = workspace("self-prune");
    std::fs::write(dir.join("selfrun.lsc"), SELF_RUNNING).unwrap();
    std::fs::write(dir.join("c.lsc"), "fn main[log]():\n  log(\"c ran\")\n").unwrap();
    std::fs::write(dir.join("d.lsc"), "fn main[log]():\n  log(\"d ran\")\n").unwrap();
    // Each source, and the folder that holds them, an hour old, so the
    // manifest's racy rule trusts them on a fast host (run_manifest.lsc,
    // `manifestRacyNs`), as tests/compiler_lsc_run_manifest.rs ages its own.
    // The cache home is made first, as a name made in the folder would
    // change its time.
    std::fs::create_dir_all(cache_home(&dir)).unwrap();
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for name in ["selfrun.lsc", "a.lsc", "b.lsc", "c.lsc", "d.lsc", "."] {
        std::fs::File::open(dir.join(name)).unwrap().set_modified(hour_ago).unwrap();
    }
    let a = lsc(&dir, &["run", "a.lsc"], &[]);
    assert!(a.status.success(), "{}", shown(&a));
    let a_key = key_of(&dir, "a");
    let lsc_path = lsc_test_compiler::path();
    let mut self_key = String::new();
    // Each round: its pruner, the entry its prune must remove (the name of
    // its program), and the cache log lines (`LSC_RUN_CACHE_LOG=2`) that
    // name its path and say whether it kept a manifest.
    let rounds: [(usize, &str, &str, &[&str]); 3] = [
        (1, "b", "a", &["lsc run: cache miss\n", "lsc run: manifest kept\n"]),
        (2, "c", "b", &["lsc run: manifest stale: none\nlsc run: cache hit\n", "lsc run: manifest kept\n"]),
        (3, "d", "c", &["lsc run: manifest hit\n"]),
    ];
    for (round, pruner, removed, lines) in rounds {
        let pruner_path = dir.join(format!("{pruner}.lsc"));
        let env =
            [("LEASE_LSC", lsc_path), ("LEASE_B", pruner_path.to_str().unwrap()), ("LSC_RUN_CACHE_LOG", "2")];
        if round == 3 {
            // Round 2 kept a manifest (its log says so), and its own prune
            // took it: a manifest is no kept program, and no lease holds
            // it. A run that prunes nothing, `SELF_RUNNING` with
            // `LEASE_AGAIN`, which exits 42 at once, finds none and keeps
            // one again.
            let primed =
                lsc(&dir, &["run", "selfrun.lsc"], &[("LEASE_AGAIN", "1"), ("LSC_RUN_CACHE_LOG", "2")]);
            assert_eq!(primed.status.code(), Some(42), "round 3's priming run: {}", shown(&primed));
            let said = text(&primed.stderr);
            assert!(
                said.contains("lsc run: manifest stale: none\n"),
                "round 3's priming run: {}",
                shown(&primed)
            );
            assert!(said.contains("lsc run: manifest kept\n"), "round 3's priming run: {}", shown(&primed));
        }
        let ran = lsc(&dir, &["run", "selfrun.lsc"], &env);
        assert!(ran.status.success(), "round {round}: {}", shown(&ran));
        let key = key_of(&dir, "selfrun");
        let program = run_dir(&dir).join(&key).join("selfrun");
        assert_eq!(
            text(&ran.stdout),
            format!("ran from {}\n", program.display()),
            "round {round}: the program did not run from the run cache: {}",
            shown(&ran)
        );
        assert!(program.exists(), "round {round}: its program went: {:?}", kept(&dir));
        for line in lines {
            assert!(
                text(&ran.stderr).contains(line),
                "round {round}: no `{}`: {}",
                line.trim_end(),
                shown(&ran)
            );
        }
        if round == 1 {
            self_key = key;
        } else {
            assert_eq!(key, self_key, "round {round} kept the program again: {:?}", kept(&dir));
        }
        let entries = kept(&dir);
        let has = |name: &str| entries.iter().any(|(_, programs)| programs.iter().any(|p| p == name));
        assert!(!has(removed), "round {round}: its prune left {removed}: {entries:?}");
        assert!(has(pruner), "round {round}: its pruner {pruner} was not kept: {entries:?}");
        if round == 1 {
            assert!(
                !entries.iter().any(|(k, _)| *k == a_key),
                "round 1: its prune left A's key: {entries:?}"
            );
        }
    }
}

/// A run cache that can't be written, as a cache folder made read-only is:
/// a reader can't make an entry's lock file, so it takes no lease, and
/// checks and starts the entry unleased, as lsc did before leases, and the
/// cache log says so. A run whose lease a pruner holds is a miss; this one
/// is not, since its miss would fail where no build can be kept. Where the
/// folder's mode doesn't hold this user back, as for root, there is
/// nothing to test.
#[test]
fn a_hit_in_a_run_cache_that_cannot_be_written_runs_unleased() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace("read-only-cache");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t").join("test_ok.lsc"), "fn main() -> int in 0..255:\n  0\n").unwrap();
    let first = lsc(&dir, &["run", "a.lsc"], &[]);
    assert!(first.status.success(), "{}", shown(&first));
    let first_test = lsc(&dir, &["test", "--timeout", "10m", "t"], &[]);
    assert!(first_test.status.success(), "{}", shown(&first_test));
    // The lock files the first runs made would still open for writing.
    for entry in std::fs::read_dir(run_dir(&dir)).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lock") {
            std::fs::remove_file(&path).unwrap();
        }
    }
    let run = run_dir(&dir);
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o500)).unwrap();
    let probe = run.join("probe");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).unwrap();
        eprintln!("skipped: a folder of mode 0500 does not hold this user back");
        return;
    }
    let ran = lsc(&dir, &["run", "a.lsc"], &[]);
    let tested = lsc(&dir, &["test", "--timeout", "10m", "t"], &[]);
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "a ran\n", "{}", shown(&ran));
    let said = text(&ran.stderr);
    assert!(said.contains("lsc run: no lease: cannot open the entry's lock file ("), "{}", shown(&ran));
    assert!(said.contains("lsc run: cache hit\n"), "{}", shown(&ran));
    assert!(tested.status.success(), "{}", shown(&tested));
    assert!(
        text(&tested.stderr).contains("lsc test: no lease: cannot open the entry's lock file ("),
        "{}",
        shown(&tested)
    );
}

/// A test that runs as a kept program a prune removed before the shell
/// could start it, as `lsc test` sees one: it removes its own program,
/// `LEASE_PROGRAM`, says what dash says of a program it found no file for,
/// and exits 127 (compiler/lsc/tester.lsc, `keptUnstarted`). Each run
/// adds a line to `LEASE_RUNS`. `LEASE_MODE` says when: `pass` never,
/// `lose once` on its first run, and `lose` on every run. It reads each
/// variable as `PRUNING_TEST` does.
const LOSING_TEST: &str = r#"fn main[env, fs.read, fs.write, log]() -> int in 0..255:
  runs = env.getRaw("LEASE_RUNS")?.textLossy()
  if runs is str:
    _ <= fs.appendText(runs, "ran\n")
    mode = env.getRaw("LEASE_MODE")?.textLossy()
    program = env.getRaw("LEASE_PROGRAM")?.textLossy()
    if mode is str:
      if program is str:
        if mode == "lose once":
          lost = runs + ".lost"
          there <= fs.exists(lost)
          if there is bool and there: return 0
          _ <= fs.appendText(lost, "lost\n")
        if mode == "lose once" or mode == "lose":
          _ <= fs.remove(program)
          log.error(f'sh: 1: exec: ${program}: not found')
          return 127
    return 0
  2
"#;

/// A workspace with `LOSING_TEST` as t/test_lose.lsc, kept by a first
/// `lsc test` that passes, and the path of its kept program.
fn losing_test_entry(name: &str) -> (PathBuf, PathBuf) {
    let dir = workspace(name);
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(dir.join("t").join("test_lose.lsc"), LOSING_TEST).unwrap();
    let runs = dir.join("runs");
    let first = lsc(&dir, &["test", "--timeout", "10m", "t"], &[("LEASE_RUNS", runs.to_str().unwrap())]);
    assert!(first.status.success(), "{}", shown(&first));
    let (key, programs) = kept(&dir)
        .into_iter()
        .find(|(_, programs)| programs.iter().any(|p| p.starts_with("test_lose")))
        .unwrap_or_else(|| panic!("no kept test program: {:?}\n{}", kept(&dir), shown(&first)));
    let name = programs.into_iter().find(|p| p.starts_with("test_lose")).unwrap();
    std::fs::remove_file(&runs).unwrap();
    let program = run_dir(&dir).join(key).join(name);
    (dir, program)
}

/// `lsc test` of t, with `LOSING_TEST`'s `mode`, and how many times the
/// test ran.
fn lsc_test_losing(dir: &Path, program: &Path, mode: &str) -> (Output, usize) {
    let runs = dir.join("runs");
    let env = [
        ("LEASE_RUNS", runs.to_str().unwrap()),
        ("LEASE_PROGRAM", program.to_str().unwrap()),
        ("LEASE_MODE", mode),
    ];
    let tested = lsc(dir, &["test", "--timeout", "10m", "t"], &env);
    let count = std::fs::read_to_string(&runs).map(|t| t.lines().count()).unwrap_or(0);
    (tested, count)
}

/// The `lsc test` backstop, through `oneTest`. A kept test program gone at its start is a
/// miss once: the test builds again, under a new lease, and runs, and the
/// cache log says so, as `lsc run`'s does.
#[test]
fn lsc_test_builds_a_test_whose_kept_program_went_before_it_started_again_once() {
    let (dir, program) = losing_test_entry("lsc-test-lost-once");
    let (tested, runs) = lsc_test_losing(&dir, &program, "lose once");
    assert!(tested.status.success(), "{}", shown(&tested));
    assert_eq!(runs, 2, "the test's runs, the lost one and the one built again: {}", shown(&tested));
    let line = format!("lsc test: cache miss: the kept program {} {GONE}\n", program.display());
    assert_eq!(
        text(&tested.stderr).matches(&line).count(),
        1,
        "no `{}` once: {}",
        line.trim_end(),
        shown(&tested)
    );
    assert!(program.exists(), "the test was not kept again: {}", shown(&tested));
}

/// A program that, run in place of a kept test program, says so in the
/// file `SWAPPED_RAN` names and fails.
const SWAPPED: &str = r#"fn main[env, fs.write]() -> int in 0..255:
  ran = env.getRaw("SWAPPED_RAN")?.textLossy()
  if ran is str: _ <= fs.appendText(ran, "swapped\n")
  3
"#;

/// `lsc test` checks a kept test program again just before each start
/// (tester.lsc, `testRunOnceIn`; run.lsc, `keptAsChecked`). run.lsc's test
/// hook (`LSC_TEST_RUN_TAMPER=kept`, `keptTamper`) writes another program
/// over it between its hit and that check, before each start, as a writer
/// holding a descriptor on it would: in place, at the same size, mode and
/// modified time, past the clock's tick. The test builds again once, as for
/// a program removed (`keptLost` takes `keptChanged`), and the rebuilt
/// program, written over the same way, does not start either: the test
/// fails, saying the kept program changed after its check. Neither the
/// program written over it nor lsc's own ran. A run after it, without the
/// hook, finds the written-over program changed since its install, builds
/// again and runs lsc's program.
#[test]
fn lsc_test_never_starts_a_kept_test_program_written_after_its_check() {
    let (dir, program) = losing_test_entry("lsc-test-changed");
    std::fs::write(dir.join("swapped.lsc"), SWAPPED).unwrap();
    let swapped = dir.join("swapped");
    let built = lsc(&dir, &["build", "swapped.lsc", "-o", swapped.to_str().unwrap()], &[]);
    assert!(built.status.success(), "{}", shown(&built));
    let runs = dir.join("runs");
    let marker = dir.join("swapped-ran");
    let env = [
        ("LEASE_RUNS", runs.to_str().unwrap()),
        ("SWAPPED_RAN", marker.to_str().unwrap()),
        ("LSC_TEST_COMPILER", lsc_test_compiler::path()),
        ("LSC_TEST_RUN_TAMPER", "kept"),
        ("LSC_TEST_RUN_TAMPER_WITH", swapped.to_str().unwrap()),
    ];
    let tested = lsc(&dir, &["test", "--timeout", "10m", "t"], &env);
    assert!(!marker.exists(), "the program written over the kept one ran: {}", shown(&tested));
    assert!(!runs.exists(), "a written-over program started: {}", shown(&tested));
    assert!(!tested.status.success(), "{}", shown(&tested));
    let changed = "changed after its check, before it started";
    let line = format!("lsc test: cache miss: the kept program {} {changed}\n", program.display());
    assert_eq!(
        text(&tested.stderr).matches(&line).count(),
        1,
        "no `{}` once: {}",
        line.trim_end(),
        shown(&tested)
    );
    let all = text(&tested.stdout) + &text(&tested.stderr);
    let phrase = format!("could not start: the kept program {} {changed}", program.display());
    assert!(all.contains(&phrase), "no `{phrase}`: {}", shown(&tested));
    let again = lsc(&dir, &["test", "--timeout", "10m", "t"], &[("LEASE_RUNS", runs.to_str().unwrap())]);
    assert!(again.status.success(), "{}", shown(&again));
    assert_eq!(std::fs::read_to_string(&runs).unwrap(), "ran\n", "{}", shown(&again));
    assert!(!marker.exists(), "{}", shown(&again));
}

/// The same, where the program built again goes before its start too: the
/// test fails with the earlier phrase, after one build again, not two.
#[test]
fn lsc_test_fails_a_test_whose_program_went_before_it_started_twice() {
    let (dir, program) = losing_test_entry("lsc-test-lost-twice");
    let (tested, runs) = lsc_test_losing(&dir, &program, "lose");
    assert!(!tested.status.success(), "{}", shown(&tested));
    assert_eq!(runs, 2, "the test's runs, the lost one and the one built again: {}", shown(&tested));
    let all = text(&tested.stdout) + &text(&tested.stderr);
    let phrase = format!("could not start: the kept program {} {GONE}", program.display());
    assert!(all.contains(&phrase), "no `{phrase}`: {}", shown(&tested));
    let line = format!("lsc test: cache miss: the kept program {} {GONE}\n", program.display());
    assert_eq!(
        text(&tested.stderr).matches(&line).count(),
        1,
        "no `{}` once: {}",
        line.trim_end(),
        shown(&tested)
    );
}
