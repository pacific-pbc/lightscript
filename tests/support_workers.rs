//! tests/support/workers.rs, which runs a test's cases on a bounded number
//! of threads (compiler_lsc2_fix.rs, compiler_lsc2_migrate.rs): every case
//! runs and every failing one is listed, in the cases' order, whatever
//! panics, on no more threads than the CPUs, the open-file limit
//! and the host scheduler's reservation (`PICK_JOBS`) allow.

#[path = "support/workers.rs"]
mod workers;

#[test]
fn every_failing_case_is_listed_whatever_panics() {
    let names: Vec<String> = (0..300).map(|n| format!("case-{n}")).collect();
    let number = |name: &String| name.trim_start_matches("case-").parse::<usize>().unwrap();
    // Each panic's message would go to stderr as it happens; the list
    // below says them all.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let failures = workers::failures(
        &names,
        |name| name.as_str(),
        |name| {
            let n = number(name);
            if n.is_multiple_of(7) {
                panic!("panicked at {n}");
            }
            n.is_multiple_of(5).then(|| format!("failed at {n}"))
        },
    );
    std::panic::set_hook(hook);
    let want: Vec<String> = (0..300)
        .filter_map(|n| match (n % 7, n % 5) {
            (0, _) => Some(format!("case-{n}: panicked: panicked at {n}")),
            (_, 0) => Some(format!("case-{n}: failed at {n}")),
            _ => None,
        })
        .collect();
    assert_eq!(failures, want);
}

#[test]
fn each_bounded_gives_every_result_in_order() {
    let items: Vec<u32> = (0..500).collect();
    let results = workers::each_bounded(&items, |n| n * 2);
    let want: Vec<Result<u32, String>> = (0..500).map(|n| Ok(n * 2)).collect();
    assert_eq!(results, want);
}

/// `each_bounded`'s workers: one per CPU, within the open-file limit, and
/// within the reservation's jobs where there is one.
#[test]
fn a_pool_runs_no_more_workers_than_the_reservation() {
    let plenty = Some(1_048_576);
    assert_eq!(workers::bound(48, plenty, usize::MAX), 48);
    assert_eq!(workers::bound(48, plenty, 16), 16);
    assert_eq!(workers::bound(8, plenty, 16), 8);
    // A soft limit of 1,024 holds (1,024 - 64) / 16 = 60 workers.
    assert_eq!(workers::bound(96, Some(1024), usize::MAX), 60);
    assert_eq!(workers::bound(96, Some(1024), 12), 12);
    assert_eq!(workers::bound(48, None, usize::MAX), 16);
    assert_eq!(workers::bound(48, None, 4), 4);
    assert_eq!(workers::bound(1, plenty, 16), 1);
}

/// Where setrlimit refuses an unlimited hard limit (macOS), the retry goes
/// to OPEN_MAX; a hard limit below it is used whole; a soft limit already
/// there asks for nothing.
#[test]
fn the_retry_after_a_refused_hard_limit_goes_to_open_max() {
    assert_eq!(workers::lower_target(256, u64::MAX), Some(10240));
    assert_eq!(workers::lower_target(256, 4096), Some(4096));
    assert_eq!(workers::lower_target(4096, 4096), None);
    assert_eq!(workers::lower_target(20000, u64::MAX), None);
}
