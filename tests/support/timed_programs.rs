//! Bounds the CPU time a LightScript program takes: tests/node_json_typed.rs
//! shares it. Its `Programs`, which built each program through the Rust
//! lsc's library for the tests of what the List and Set methods cost, went
//! with the Rust lsc's sources.
//!
//! A limit by the clock failed on a loaded box: on a build host on Nov 6,
//! node took 68.8 s by the clock to put a million elements through each
//! method, over a 60 s limit, where native took 1.0 s in the same run;
//! and node took 35.2 s for set-reclaimed, over 30 s. The tests that run
//! beside a child slow it by the clock, but they do not count in its own
//! CPU time, user plus system. So each limit here is on CPU time
//! (tests/cpu_limit/mod.rs, `run_timed`), with a clock backstop that
//! stretches with the load, for a child that hangs blocked.
//!
//! A test that a method takes linear time runs its program on a number of
//! elements and on `factor` times as many, and `in_proportion`
//! holds the ratio of their CPU times: about `factor` for linear time,
//! `factor` squared for quadratic.
#![allow(dead_code)]

#[path = "../cpu_limit/mod.rs"]
pub mod cpu_limit;

use std::time::Duration;

/// Holds that a program on `factor` times the elements took `large` of CPU
/// time, at most `factor` to the power 1.5 times the `small` it took on
/// the fewer. Linear time gives about `factor` times: for 8, the long-list
/// test measured 6.2 to 9.6 on a CI host (Nov 6), less where a fixed cost
/// such as node's start counts once in each run, more where the larger run
/// no longer fits the caches. Quadratic time gives `factor` squared. The
/// bound is halfway between the two on a log scale, so either run's CPU
/// time may be off by the square root of `factor` (2.8 times for 8) before
/// a linear program fails or a quadratic one passes; a quadratic part
/// fails once it is about a quarter of the smaller run. A loaded box
/// changes CPU time much less than the clock: 7 times for 8 times the
/// bytes at load 100 on the Mac, where the clock gave 21
/// (tests/cpu_limit/mod.rs, `run_timed`).
pub fn in_proportion(what: &str, factor: u32, small: Duration, large: Duration) {
    let small = small.max(Duration::from_millis(1));
    let ratio = large.as_secs_f64() / small.as_secs_f64();
    let bound = f64::from(factor).powf(1.5);
    eprintln!(
        "{what}: {small:?} of CPU time, then {large:?} for {factor} times the elements, {ratio:.1} times"
    );
    assert!(
        ratio <= bound,
        "{what}: {factor} times the elements took {ratio:.1} times the CPU time ({large:?} against \
         {small:?}), over {bound:.1}: a method takes more than linear time"
    );
}
