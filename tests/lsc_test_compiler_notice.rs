//! The stderr notice tests/support/lsc.rs gives once per test process
//! when a run sets `LSC_TEST_COMPILER`, which the lsc the tests run
//! never follows.

#[path = "support/lsc.rs"]
mod lsc;

/// The notice follows the variable: set and not empty says it, unset or
/// empty says nothing. Only this test mutates the process-wide variable;
/// the other test in this binary reads the environment only through
/// std's `Command`.
#[test]
fn notice_follows_the_variable() {
    // SAFETY: only this test changes the variable, and the other test in
    // this binary reads the environment only through std's `Command`, which
    // takes std's environment lock; the notice reads the variable as each
    // call leaves it.
    unsafe { std::env::remove_var("LSC_TEST_COMPILER") };
    assert_eq!(lsc::test_compiler_notice(), None, "no notice while the variable is unset");

    // SAFETY: as above.
    unsafe { std::env::set_var("LSC_TEST_COMPILER", "/elsewhere/lsc") };
    let notice = lsc::test_compiler_notice().expect("a notice while the variable names a compiler");
    assert!(notice.contains("LSC_TEST_COMPILER"), "the notice names the variable: {notice}");
    assert!(notice.contains("this checkout"), "the notice says which lsc runs: {notice}");

    // SAFETY: as above.
    unsafe { std::env::set_var("LSC_TEST_COMPILER", "") };
    assert_eq!(lsc::test_compiler_notice(), None, "no notice while the variable is empty");

    // SAFETY: as above; the run's own environment is left as it was.
    unsafe { std::env::remove_var("LSC_TEST_COMPILER") };
}

/// The hook itself, not just what it decides: this binary runs itself as
/// a child (`--exact notice_follows_the_variable`), once with the
/// variable set — the initializer prints the notice to its stderr — and
/// once without, where it says nothing. This is the check CI runs of the
/// `SAY_TEST_COMPILER` static, its sections and `say_test_compiler`.
#[test]
fn the_hook_prints_it() {
    let exe = std::env::current_exe().expect("this test binary");
    let run = |named: Option<&str>| {
        let mut command = std::process::Command::new(&exe);
        command.args(["--exact", "notice_follows_the_variable", "--test-threads", "1"]);
        match named {
            Some(value) => command.env("LSC_TEST_COMPILER", value),
            None => command.env_remove("LSC_TEST_COMPILER"),
        };
        command.output().expect("the child test run")
    };
    let with = run(Some("/elsewhere/lsc"));
    assert!(with.status.success(), "the child test run passes with the variable set");
    let stderr = String::from_utf8_lossy(&with.stderr).into_owned();
    assert!(stderr.contains(lsc::TEST_COMPILER_NOTICE), "the hook prints the notice: {stderr}");

    let without = run(None);
    assert!(without.status.success(), "the child test run passes without the variable");
    let stderr = String::from_utf8_lossy(&without.stderr).into_owned();
    assert!(!stderr.contains(lsc::TEST_COMPILER_NOTICE), "no notice while unset: {stderr}");
}
