//! The attacks on a message's work in lib/ot's benchmark
//! (lib/ot/tests/benchmark), one group per test (tests/ot_lsc_common/mod.rs).
//! Each group times the calibration, the honest message that spends the
//! transform budget, in its own process, and each attack must be at or
//! under the budget it attacks and take at most three calibrations and a
//! second. tests/ot_lsc.rs runs the worst ops and the reviewer's attacks.

#[path = "support/ci.rs"]
mod ci;

#[allow(dead_code)]
mod ot;
mod ot_lsc_common;

use ot_lsc_common::run_benchmark_group;

/// Entries of no components, a big insert behind many entries, moves deep
/// and flat, and the dearest split, each a step at the transform budget.
#[test]
fn the_budget_steps_cost_at_most_three_calibrations() {
    run_benchmark_group("steps");
}

/// A block of 100,000 runs: inserts beside it, and formats over it at the
/// apply budget.
#[test]
fn the_many_runs_attacks_cost_at_most_three_calibrations() {
    run_benchmark_group("runs");
}

/// The apply budget on a long non-ASCII text, a wide body, and a churn of
/// the body's deepest block.
#[test]
fn the_apply_budget_attacks_cost_at_most_three_calibrations() {
    run_benchmark_group("applies");
}
