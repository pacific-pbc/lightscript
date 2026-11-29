//! tests/support/pick_jobs.rs, which keeps a test to the cores the host scheduler
//! reserved for its run (`PICK_JOBS`): under a reservation the test
//! process gives each LightScript process it starts its share of the
//! pick's cores as CPU workers (`LSC_CPU_WORKERS`, at least 2) and each
//! lsc2 compile one check job (`LSC_CHECK_JOBS=1`), unless its run set
//! them, and all the pools of a run share `PICK_JOBS` slots (`run_slot`),
//! less the tests running where the cargo runner registered them
//! (`take_share`). Without `PICK_JOBS` nothing changes. The bound on a
//! pool's workers is tested in tests/support_workers.rs, and the runner
//! in tests/cargo_runner.rs.

#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::ffi::OsStr;
use std::process::Command;

/// The variables `shares_in_a_process` sets or removes in the process it
/// starts, in its arguments' order.
const SHARE_INPUTS: [&str; 6] = [
    "PICK_JOBS",
    "LSC_CPU_WORKERS",
    "LSC_CHECK_JOBS",
    "NEXTEST_TEST_THREADS",
    "RUST_TEST_THREADS",
    "PICK_SHARED_WORKERS",
];

/// What `prints_its_shares` prints, run in a process of this test binary
/// of its own, with `PICK_JOBS`, `LSC_CPU_WORKERS` and `LSC_CHECK_JOBS`
/// set as given (None: removed) and the threads and runner mark removed:
/// each as `<name>=<value>`, or `<name> unset`, joined by spaces, then
/// `set=<whether set_cpu_workers>`. A new process, since the environment
/// this one started with decided its own.
fn shares_in_a_process(pick: Option<&str>, workers: Option<&str>, check: Option<&str>) -> String {
    shares_with(&[pick, workers, check, None, None, None])
}

/// `shares_in_a_process` with each of `SHARE_INPUTS` set as `values`
/// gives (None: removed).
fn shares_with(values: &[Option<&str>; 6]) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "prints_its_shares", "--ignored", "--nocapture", "--test-threads", "1"]);
    for (name, value) in SHARE_INPUTS.into_iter().zip(values) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{command:?} failed: {}\n{stdout}", output.status);
    // The harness writes `test prints_its_shares ... ` first, on the same
    // line.
    let said = stdout.lines().find_map(|line| Some(line.split_once("shares: ")?.1.trim()));
    said.unwrap_or_else(|| panic!("{command:?} printed no shares line:\n{stdout}")).to_string()
}

/// Prints `LSC_CPU_WORKERS` and `LSC_CHECK_JOBS` as this process holds
/// them, for `a_reservation_shares_itself_unless_the_run_says_otherwise`.
#[test]
#[ignore = "run by a_reservation_shares_itself_unless_the_run_says_otherwise, in a process of its own"]
fn prints_its_shares() {
    let shown: Vec<String> = ["LSC_CPU_WORKERS", "LSC_CHECK_JOBS"]
        .into_iter()
        .map(|name| match std::env::var(name) {
            Ok(value) => format!("{name}={value}"),
            Err(_) => format!("{name} unset"),
        })
        .collect();
    println!("shares: {} set={}", shown.join(" "), pick_jobs::set_cpu_workers());
}

/// The test process sets `LSC_CPU_WORKERS=2` and `LSC_CHECK_JOBS=1`
/// before `main` under a reservation whose test threads are at least half
/// its cores, so every process it starts inherits them, and leaves a value
/// its run gives, and the environment without a reservation, as they are.
#[test]
fn a_reservation_shares_itself_unless_the_run_says_otherwise() {
    let cases = [
        (Some("16"), None, None, "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=1 set=true"),
        (Some("4"), Some(""), Some(""), "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=1 set=true"),
        (Some("16"), Some("8"), None, "LSC_CPU_WORKERS=8 LSC_CHECK_JOBS=1 set=false"),
        (Some("16"), None, Some("6"), "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=6 set=true"),
        (None, None, None, "LSC_CPU_WORKERS unset LSC_CHECK_JOBS unset set=false"),
        (None, Some("8"), Some("6"), "LSC_CPU_WORKERS=8 LSC_CHECK_JOBS=6 set=false"),
        (Some("0"), None, None, "LSC_CPU_WORKERS unset LSC_CHECK_JOBS unset set=false"),
        (Some("many"), None, None, "LSC_CPU_WORKERS unset LSC_CHECK_JOBS unset set=false"),
    ];
    for (pick, workers, check, want) in cases {
        let got = shares_in_a_process(pick, workers, check);
        assert_eq!(got, want, "PICK_JOBS={pick:?} LSC_CPU_WORKERS={workers:?} LSC_CHECK_JOBS={check:?}");
    }
}

/// With fewer test threads than half the pick's cores, each test's CPU
/// workers are the cores over the threads (momentum audit 1553Z, F3):
/// `NEXTEST_TEST_THREADS` first, then `RUST_TEST_THREADS`. A value the
/// cargo runner set (`PICK_SHARED_WORKERS` naming it) counts as the
/// share, for the stage-2 build to give back; one the run gave doesn't.
#[test]
fn the_share_is_the_cores_over_the_test_threads() {
    let cases: [([Option<&str>; 6], &str); 7] = [
        ([Some("16"), None, None, Some("4"), None, None], "LSC_CPU_WORKERS=4 LSC_CHECK_JOBS=1 set=true"),
        ([Some("16"), None, None, Some("8"), None, None], "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=1 set=true"),
        ([Some("64"), None, None, None, Some("4"), None], "LSC_CPU_WORKERS=16 LSC_CHECK_JOBS=1 set=true"),
        (
            [Some("64"), None, None, Some("32"), Some("4"), None],
            "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=1 set=true",
        ),
        (
            [Some("64"), None, None, Some("lots"), Some("4"), None],
            "LSC_CPU_WORKERS=16 LSC_CHECK_JOBS=1 set=true",
        ),
        (
            [Some("16"), Some("2"), Some("1"), Some("16"), None, Some("2")],
            "LSC_CPU_WORKERS=2 LSC_CHECK_JOBS=1 set=true",
        ),
        (
            [Some("16"), Some("3"), Some("1"), Some("16"), None, Some("2")],
            "LSC_CPU_WORKERS=3 LSC_CHECK_JOBS=1 set=false",
        ),
    ];
    for (values, want) in cases {
        assert_eq!(shares_with(&values), want, "{SHARE_INPUTS:?} = {values:?}");
    }
}

#[test]
fn inner_share_keeps_threads_times_share_to_the_cores() {
    assert_eq!(pick_jobs::inner_share(31, 31), 1);
    assert_eq!(pick_jobs::inner_share(16, 8), 1);
    assert_eq!(pick_jobs::inner_share(16, 7), 2);
    assert_eq!(pick_jobs::inner_share(16, 4), 4);
    assert_eq!(pick_jobs::inner_share(16, 1), 16);
    assert_eq!(pick_jobs::inner_share(16, 0), 16);
    assert_eq!(pick_jobs::inner_share(4, 32), 1);
    for cores in 1..=96 {
        for threads in 1..=96 {
            let share = pick_jobs::inner_share(cores, threads);
            assert!(share >= 1, "{cores} cores, {threads} threads");
            assert!(threads * share <= cores.max(threads), "{cores} cores, {threads} threads: {share}");
        }
    }
    assert_eq!(pick_jobs::cpu_workers(1), 2);
    assert_eq!(pick_jobs::cpu_workers(5), 5);
    assert_eq!(pick_jobs::cpu_workers(100_000), 8192);
    let share = |pick: &str, nextest: Option<&str>, rust: Option<&str>| {
        pick_jobs::share_of(Some(OsStr::new(pick)), nextest.map(OsStr::new), rust.map(OsStr::new))
    };
    assert_eq!(share("16", None, None), Some(1));
    assert_eq!(share("16", Some("2"), Some("8")), Some(8));
    assert_eq!(share("16", None, Some("8")), Some(1));
    assert_eq!(share("0", Some("2"), None), None);
}

#[test]
fn reserved_jobs_reads_a_count_of_one_or_more() {
    let count = |value: Option<&str>| pick_jobs::count(value.map(OsStr::new));
    assert_eq!(count(Some("16")), Some(16));
    assert_eq!(count(Some(" 3 ")), Some(3));
    assert_eq!(count(Some("0")), None);
    assert_eq!(count(Some("")), None);
    assert_eq!(count(Some("-2")), None);
    assert_eq!(count(Some("lots")), None);
    assert_eq!(count(None), None);
}

/// A run's slots (`take_slot`): no more holders at once than its
/// jobs, a holder waits while every slot is held, and a slot comes back
/// when its holder drops it.
#[test]
fn a_run_holds_no_more_slots_at_once_than_its_jobs() {
    use std::time::Duration;
    let dir = std::env::temp_dir().join(format!("lsc-pick-jobs-test-{}", std::process::id()));
    let first = pick_jobs::take_slot(&dir, 2);
    let second = pick_jobs::take_slot(&dir, 2);
    assert!(first.held() && second.held(), "two slots of two");
    let (sender, taken) = std::sync::mpsc::channel();
    let waiter_dir = dir.clone();
    let waiter = std::thread::spawn(move || {
        let third = pick_jobs::take_slot(&waiter_dir, 2);
        sender.send(third.held()).unwrap();
        third
    });
    assert!(taken.recv_timeout(Duration::from_millis(500)).is_err(), "a third slot while both are held");
    drop(first);
    assert_eq!(taken.recv_timeout(Duration::from_secs(60)), Ok(true), "the slot the first gave back");
    drop(waiter.join().unwrap());
    drop(second);
    std::fs::remove_dir_all(&dir).unwrap();
    // Where the folder can't be made, the case runs without a slot rather
    // than wait.
    assert!(!pick_jobs::take_slot(std::path::Path::new("/dev/null/slots"), 2).held());
}

/// A registered test process (item 4 of tests/support/pick_jobs.rs): its
/// first case at a time runs on its own share, and more cases at once take
/// slots of the jobs less the tests running, whose ended ones go. Linux
/// only, as the runner that registers them and /proc are.
#[cfg(target_os = "linux")]
#[test]
fn the_running_tests_count_against_a_runs_slots() {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    static OWN: AtomicBool = AtomicBool::new(false);
    let dir = std::env::temp_dir().join(format!("lsc-pick-jobs-share-test-{}", std::process::id()));
    // An earlier run with this pid may have stopped before its cleanup.
    let _ = std::fs::remove_dir_all(&dir);
    let tests = pick_jobs::tests_dir(&dir);
    std::fs::create_dir_all(&tests).unwrap();
    let me = std::process::id();
    assert!(!pick_jobs::registered(&dir, me));
    std::fs::write(tests.join(me.to_string()), "").unwrap();
    assert!(pick_jobs::registered(&dir, me));
    // A pid past any pid_max: its process has ended, so its file goes.
    std::fs::write(tests.join("4294967295"), "").unwrap();
    std::fs::write(tests.join("not-a-pid"), "").unwrap();
    assert_eq!(pick_jobs::live_tests(&dir), 1);
    assert!(!tests.join("4294967295").exists(), "an ended test's file stays");
    // Of 3 jobs, this test runs: its own share, then 2 slots.
    let own = pick_jobs::take_share(&dir, 3, &OWN);
    assert!(own.held() && own.own(), "the first case runs on the process's own share");
    let second = pick_jobs::take_share(&dir, 3, &OWN);
    let third = pick_jobs::take_share(&dir, 3, &OWN);
    assert!(second.held() && !second.own() && third.held() && !third.own(), "two slots of 3 less 1 test");
    // Another running test (this test's parent) leaves 1 slot, which is
    // held, so a fourth case waits until the own share comes back.
    let parent = std::os::unix::process::parent_id();
    std::fs::write(tests.join(parent.to_string()), "").unwrap();
    assert_eq!(pick_jobs::live_tests(&dir), 2);
    let (sender, taken) = std::sync::mpsc::channel();
    let waiter_dir = dir.clone();
    let waiter = std::thread::spawn(move || {
        let fourth = pick_jobs::take_share(&waiter_dir, 3, &OWN);
        sender.send(fourth.own()).unwrap();
        fourth
    });
    assert!(
        taken.recv_timeout(Duration::from_millis(500)).is_err(),
        "a fourth case while 2 tests run and 1 slot"
    );
    drop(own);
    assert_eq!(taken.recv_timeout(Duration::from_secs(60)), Ok(true), "the own share given back");
    drop(waiter.join().unwrap());
    drop((second, third));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What `prints_its_slot` prints, run in a process of this test binary of
/// its own, with `PICK_JOBS` and `NEXTEST_RUN_ID` set as given (None:
/// removed): `held` or `none`, a space, and the folder of its run's slots.
fn slot_in_a_process(pick: Option<&str>, run: Option<&str>) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "prints_its_slot", "--ignored", "--nocapture", "--test-threads", "1"]);
    for (name, value) in [("PICK_JOBS", pick), ("NEXTEST_RUN_ID", run)] {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{command:?} failed: {}\n{stdout}", output.status);
    let said = stdout.lines().find_map(|line| Some(line.split_once("slot: ")?.1.trim()));
    said.unwrap_or_else(|| panic!("{command:?} printed no slot line:\n{stdout}")).to_string()
}

/// Prints whether `run_slot` held a slot, and the run's folder, for
/// `a_reservation_takes_a_slot_in_its_runs_folder`.
#[test]
#[ignore = "run by a_reservation_takes_a_slot_in_its_runs_folder, in a process of its own"]
fn prints_its_slot() {
    let slot = pick_jobs::run_slot();
    let held = if slot.held() { "held" } else { "none" };
    println!("slot: {held} {}", pick_jobs::run_slots_dir().display());
}

/// Under a reservation a case takes a slot in a folder of its nextest
/// run's own (`NEXTEST_RUN_ID`), or of its process's, in the target
/// directory, where there is no run id or the id isn't a plain name;
/// without one it takes none.
#[test]
fn a_reservation_takes_a_slot_in_its_runs_folder() {
    let run = format!("support-pick-jobs-{}", std::process::id());
    let folder = std::env::temp_dir().join(format!("lsc-pick-jobs-{run}"));
    let shown = folder.display().to_string();
    assert_eq!(slot_in_a_process(Some("4"), Some(&run)), format!("held {shown}"));
    assert_eq!(slot_in_a_process(None, Some(&run)), format!("none {shown}"));
    std::fs::remove_dir_all(&folder).unwrap();
    let own =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsc-pick-jobs-pid-").display().to_string();
    for (pick, run, held) in [(Some("4"), None, "held"), (None, Some("../up"), "none")] {
        let said = slot_in_a_process(pick, run);
        let dir = said.strip_prefix(&format!("{held} ")).unwrap_or_else(|| panic!("{said}"));
        assert!(dir.starts_with(&own), "{said}: not a folder of the process's own");
        if held == "held" {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
