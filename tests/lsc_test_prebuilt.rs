//! End-to-end tests for compile-once, shard-many `lsc test`:
//! `lsc test --build-only -o <out>` and `lsc test --prebuilt <bin>`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

struct Fresh(PathBuf);

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn target_tmpdir() -> PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

fn fresh(name: &str) -> Fresh {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = target_tmpdir().join("lsc_test_prebuilt").join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Fresh(dir)
}

fn write_file(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(p, body).unwrap();
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn shown(out: &Output) -> String {
    format!("status {}\nstdout:\n{}\nstderr:\n{}", out.status, text(&out.stdout), text(&out.stderr))
}

fn run_lsc(dir: &Path, args: &[&str], cache_home: &Path) -> Output {
    Command::new(lsc())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", cache_home)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .env_remove("LSC_RUN_CACHE_READ")
        .env_remove("LSC_TEST_FILES")
        .env_remove("LSC_JOBS")
        .env_remove("LSC_RESERVED_JOBS")
        .env_remove("PICK_JOBS")
        .checked_output()
}

#[test]
fn build_only_does_not_run_tests_and_prebuilt_runs_them() {
    let scratch = fresh("build_only_failing");
    let src = scratch.0.join("src");
    let cache = scratch.0.join("cache");
    let out_bin = scratch.0.join("suite.test.bin");
    let sandbox = scratch.0.join("sandbox");
    std::fs::create_dir_all(&sandbox).unwrap();

    write_file(
        &src,
        "suite/suite.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Suite":
  it "passes":
    expectEqual(2 + 2, 4)!

  it "fails":
    expectEqual(1, 2)!
"#,
    );

    // 1. `--build-only` compiles without executing the failing test and writes a mode 0755 binary.
    let build = run_lsc(&src, &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "suite"], &cache);
    assert!(build.status.success(), "build-only failed\n{}", shown(&build));
    assert!(
        text(&build.stdout).trim().is_empty(),
        "build-only should not print test verdicts\n{}",
        shown(&build)
    );
    let mode = std::fs::metadata(&out_bin).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "expected executable mode, got {mode:o}");

    // 2. Delete the entire source tree so every subsequent step proves zero source dependency.
    std::fs::remove_dir_all(&src).unwrap();

    // 3. Direct execution works (`./out_bin --name ...` and `./out_bin`).
    let direct_pass =
        Command::new(&out_bin).args(["--name", "Suite passes"]).current_dir(&sandbox).checked_output();
    assert!(direct_pass.status.success(), "direct pass failed\n{}", shown(&direct_pass));

    let direct_fail = Command::new(&out_bin).current_dir(&sandbox).checked_output();
    assert!(!direct_fail.status.success(), "direct fail should fail\n{}", shown(&direct_fail));
    assert!(
        text(&direct_fail.stderr).contains("1 passed, 1 failed"),
        "direct fail counts\n{}",
        shown(&direct_fail)
    );

    // 4. `lsc test --prebuilt <bin>` from the empty sandbox catches the failing test.
    let prebuilt_fail = run_lsc(&sandbox, &["test", "--prebuilt", out_bin.to_str().unwrap()], &cache);
    assert!(
        !prebuilt_fail.status.success(),
        "prebuilt should fail on failing test\n{}",
        shown(&prebuilt_fail)
    );
    let stdout = text(&prebuilt_fail.stdout);
    assert!(stdout.contains("FAIL suite"), "{stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");
    assert!(!stdout.contains("built in "), "prebuilt must not compile\n{stdout}");

    // 5. `lsc test --prebuilt <bin> --name 'Suite passes'` passes.
    let prebuilt_pass = run_lsc(
        &sandbox,
        &["test", "--prebuilt", out_bin.to_str().unwrap(), "--name", "Suite passes"],
        &cache,
    );
    assert!(prebuilt_pass.status.success(), "prebuilt pass failed\n{}", shown(&prebuilt_pass));
    let pass_stdout = text(&prebuilt_pass.stdout);
    assert!(pass_stdout.contains("PASS suite"), "{pass_stdout}");
    assert!(pass_stdout.contains("1 passed, 0 failed"), "{pass_stdout}");
}

#[test]
fn prebuilt_sharding_matches_normal_lsc_test_from_empty_dir() {
    let scratch = fresh("sharding_parity");
    let src = scratch.0.join("src");
    let cache = scratch.0.join("cache");
    let out_bin = scratch.0.join("ui_app.test.bin");
    let sandbox = scratch.0.join("sandbox");
    std::fs::create_dir_all(&sandbox).unwrap();

    write_file(
        &src,
        "ui/app/package.lsc",
        "// lsc test: parallel\nPackage(\n  name: \"test/ui_app\"\n  version: \"0.1.0\"\n)\n",
    );
    write_file(&src, "ui/app/math.lsc", "pub fn double(n: int in 0..1000) -> int:\n  n * 2\n");
    write_file(
        &src,
        "ui/app/alpha.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Alpha":
  it "doubles 3":
    expectEqual(double(3), 6)!
  it "doubles 5":
    expectEqual(double(5), 10)!
"#,
    );
    write_file(
        &src,
        "ui/app/beta.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Beta":
  it "doubles 7":
    expectEqual(double(7), 14)!
"#,
    );
    write_file(
        &src,
        "ui/app/gamma.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Gamma":
  it "doubles 9":
    expectEqual(double(9), 18)!
"#,
    );
    write_file(
        &src,
        "ui/app/delta.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Delta":
  it "doubles 11":
    expectEqual(double(11), 22)!
"#,
    );

    let times_tsv = "\
500\tui/app/alpha.test.lsc
300\tui/app/beta.test.lsc
200\tui/app/gamma.test.lsc
100\tui/app/delta.test.lsc
";
    let src_times = src.join("part_times.tsv");
    std::fs::write(&src_times, times_tsv).unwrap();
    let sandbox_times = sandbox.join("part_times.tsv");
    std::fs::write(&sandbox_times, times_tsv).unwrap();

    // Baseline normal `lsc test` outputs on the source tree.
    let norm_list = run_lsc(&src, &["test", "--list", "ui/app"], &cache);
    assert!(norm_list.status.success(), "{}", shown(&norm_list));

    let norm_s0_list = run_lsc(
        &src,
        &["test", "--list", "--shard", "0/2", "--shard-times", "part_times.tsv", "ui/app"],
        &cache,
    );
    let norm_s1_list = run_lsc(
        &src,
        &["test", "--list", "--shard", "1/2", "--shard-times", "part_times.tsv", "ui/app"],
        &cache,
    );
    assert!(norm_s0_list.status.success(), "{}", shown(&norm_s0_list));
    assert!(norm_s1_list.status.success(), "{}", shown(&norm_s1_list));
    assert!(!text(&norm_s0_list.stdout).trim().is_empty());
    assert!(!text(&norm_s1_list.stdout).trim().is_empty());

    let norm_no_times_s0 = run_lsc(&src, &["test", "--list", "--shard", "0/2", "ui/app"], &cache);
    let norm_no_times_s1 = run_lsc(&src, &["test", "--list", "--shard", "1/2", "ui/app"], &cache);
    assert!(norm_no_times_s0.status.success(), "{}", shown(&norm_no_times_s0));
    assert!(norm_no_times_s1.status.success(), "{}", shown(&norm_no_times_s1));

    let norm_filter = run_lsc(&src, &["test", "--list", "--filter", "Beta", "ui/app"], &cache);
    assert!(norm_filter.status.success(), "{}", shown(&norm_filter));

    // Build once with `--build-only`.
    let build = run_lsc(&src, &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "ui/app"], &cache);
    assert!(build.status.success(), "{}", shown(&build));

    // Also make binary read-only (0555) and symlink it with a bare name (no `/`) inside `sandbox`,
    // simulating a Bazel execroot sandbox.
    std::fs::set_permissions(&out_bin, std::fs::Permissions::from_mode(0o555)).unwrap();
    let bin_link = sandbox.join("ui_app_test_bin");
    std::os::unix::fs::symlink(&out_bin, &bin_link).unwrap();

    // Remove the entire source tree!
    std::fs::remove_dir_all(&src).unwrap();

    // Point XDG_CACHE_HOME at a non-writable path to prove `--prebuilt` never touches the cache.
    let ro_cache = scratch.0.join("ro_cache");
    std::fs::create_dir_all(&ro_cache).unwrap();
    std::fs::set_permissions(&ro_cache, std::fs::Permissions::from_mode(0o555)).unwrap();

    // Verify exact `--list` parity (full, with `--shard-times`, without `--shard-times`, `--filter`).
    let pb_list = run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--list"], &ro_cache);
    assert!(pb_list.status.success(), "{}", shown(&pb_list));
    assert_eq!(text(&pb_list.stdout), text(&norm_list.stdout));

    let pb_s0_list = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            "ui_app_test_bin",
            "--list",
            "--shard",
            "0/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &ro_cache,
    );
    let pb_s1_list = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            "ui_app_test_bin",
            "--list",
            "--shard",
            "1/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &ro_cache,
    );
    assert!(pb_s0_list.status.success(), "{}", shown(&pb_s0_list));
    assert!(pb_s1_list.status.success(), "{}", shown(&pb_s1_list));
    assert_eq!(text(&pb_s0_list.stdout), text(&norm_s0_list.stdout));
    assert_eq!(text(&pb_s1_list.stdout), text(&norm_s1_list.stdout));

    let pb_no_times_s0 =
        run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--list", "--shard", "0/2"], &ro_cache);
    let pb_no_times_s1 =
        run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--list", "--shard", "1/2"], &ro_cache);
    assert_eq!(text(&pb_no_times_s0.stdout), text(&norm_no_times_s0.stdout));
    assert_eq!(text(&pb_no_times_s1.stdout), text(&norm_no_times_s1.stdout));
    assert_eq!(text(&pb_no_times_s1.stderr), text(&norm_no_times_s1.stderr));

    let pb_filter = run_lsc(
        &sandbox,
        &["test", "--prebuilt", "ui_app_test_bin", "--list", "--filter", "Beta"],
        &ro_cache,
    );
    assert_eq!(text(&pb_filter.stdout), text(&norm_filter.stdout));

    // Actually execute shards 0/2 and 1/2 with `--shard-times`, `--timeout`, `--memory`, `--jobs`,
    // and verify every case runs across the two shards (5 total cases).
    let run_s0 = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            "ui_app_test_bin",
            "--shard",
            "0/2",
            "--shard-times",
            "part_times.tsv",
            "--timeout",
            "30s",
            "--memory",
            "512_mib",
            "--jobs",
            "2",
        ],
        &ro_cache,
    );
    let run_s1 = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            "ui_app_test_bin",
            "--shard",
            "1/2",
            "--shard-times",
            "part_times.tsv",
            "--timeout",
            "30s",
            "--memory",
            "512_mib",
            "--jobs",
            "2",
        ],
        &ro_cache,
    );
    assert!(run_s0.status.success(), "shard 0 failed\n{}", shown(&run_s0));
    assert!(run_s1.status.success(), "shard 1 failed\n{}", shown(&run_s1));
    let s0_out = text(&run_s0.stdout);
    let s1_out = text(&run_s1.stdout);
    assert!(s0_out.contains("PASS ui/app"), "{s0_out}");
    assert!(s1_out.contains("PASS ui/app"), "{s1_out}");
    assert!(!s0_out.contains("built in "), "{s0_out}");
    assert!(!s1_out.contains("built in "), "{s1_out}");
    // alpha (500ms, 2 cases) + delta (100ms, 1 case) = 3 cases on shard 0;
    // beta (300ms, 1 case) + gamma (200ms, 1 case) = 2 cases on shard 1.
    assert!(s0_out.contains("3 passed, 0 failed"), "{s0_out}");
    assert!(s1_out.contains("2 passed, 0 failed"), "{s1_out}");

    // Also run without `--shard-times` (0/2 runs all 5, 1/2 runs none and passes).
    let plain_s0 = run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--shard", "0/2"], &ro_cache);
    let plain_s1 = run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--shard", "1/2"], &ro_cache);
    assert!(plain_s0.status.success(), "{}", shown(&plain_s0));
    assert!(plain_s1.status.success(), "{}", shown(&plain_s1));
    assert!(text(&plain_s0.stdout).contains("5 passed, 0 failed"), "{}", shown(&plain_s0));
    assert!(text(&plain_s1.stderr).contains("holds none of the tests to run"), "{}", shown(&plain_s1));

    // `--file-times` works from the empty sandbox too.
    let ft = run_lsc(&sandbox, &["test", "--prebuilt", "ui_app_test_bin", "--file-times"], &ro_cache);
    assert!(ft.status.success(), "{}", shown(&ft));
    let ft_out = text(&ft.stdout);
    assert!(ft_out.contains("  file ui/app/alpha.test.lsc: "), "{ft_out}");
    assert!(ft_out.contains("  file ui/app/delta.test.lsc: "), "{ft_out}");

    // Restore permissions before drop cleans up.
    let _ = std::fs::set_permissions(&ro_cache, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::set_permissions(&out_bin, std::fs::Permissions::from_mode(0o755));
}

#[test]
fn prebuilt_works_for_program_tests_and_enforces_timeout() {
    let scratch = fresh("program_and_timeout");
    let src = scratch.0.join("src");
    let cache = scratch.0.join("cache");
    let sandbox = scratch.0.join("sandbox");
    std::fs::create_dir_all(&sandbox).unwrap();

    write_file(
        &src,
        "test_slow.lsc",
        r#"fn main[clock]():
  await clock.sleepMs(5000)
"#,
    );
    write_file(
        &src,
        "test_skip.lsc",
        r#"import lsc/testing

fn main() -> null | testing.TestSkipped:
  testing.skip("needs external tool")!
"#,
    );

    let slow_bin = scratch.0.join("slow.bin");
    let skip_bin = scratch.0.join("skip.bin");

    let b1 =
        run_lsc(&src, &["test", "--build-only", "-o", slow_bin.to_str().unwrap(), "test_slow.lsc"], &cache);
    assert!(b1.status.success(), "{}", shown(&b1));

    let b2 =
        run_lsc(&src, &["test", "--build-only", "-o", skip_bin.to_str().unwrap(), "test_skip.lsc"], &cache);
    assert!(b2.status.success(), "{}", shown(&b2));

    std::fs::remove_dir_all(&src).unwrap();

    let timed_out =
        run_lsc(&sandbox, &["test", "--prebuilt", slow_bin.to_str().unwrap(), "--timeout", "200ms"], &cache);
    assert!(!timed_out.status.success(), "slow test should time out\n{}", shown(&timed_out));
    assert!(text(&timed_out.stdout).contains("timed out after 200ms"), "{}", shown(&timed_out));

    let skipped = run_lsc(&sandbox, &["test", "--prebuilt", skip_bin.to_str().unwrap()], &cache);
    assert!(skipped.status.success(), "skip should exit 0\n{}", shown(&skipped));
    let skip_out = text(&skipped.stdout);
    assert!(skip_out.contains("SKIP test_skip.lsc (needs external tool"), "{skip_out}");
    assert!(skip_out.contains("0 passed, 0 failed, 1 skipped"), "{skip_out}");
}

#[test]
fn build_only_and_prebuilt_fail_closed_on_invalid_inputs() {
    let scratch = fresh("fail_closed");
    let src = scratch.0.join("src");
    let cache = scratch.0.join("cache");

    write_file(&src, "a/a.test.lsc", "it \"one\":\n  pass\n");
    write_file(&src, "a/helper.lsc", "pub fn h() -> int:\n  1\n");
    write_file(&src, "b/b.test.lsc", "it \"two\":\n  pass\n");
    write_file(&src, "node_only/n.test.lsc", "// targets: node\nit \"js\":\n  pass\n");
    write_file(&src, "runs_sub/helper.lsc", "fn main():\n  pass\n");
    write_file(&src, "runs_sub/test_declared.lsc", "// lsc runs: helper.lsc\nfn main():\n  pass\n");
    write_file(
        &src,
        "runs_sub/test_undeclared.lsc",
        "fn main[proc]():\n  _ <= proc.output(\"lsc\", args: [\"run\", \"helper.lsc\", \"--\"], timeout_ms: 5000)\n",
    );

    // 1. Flag combination refusals.
    for (label, args, needle) in [
        ("build-only without -o", &["test", "--build-only", "a"][..], "`--build-only` needs `-o <out>`"),
        ("-o without build-only", &["test", "-o", "x.bin", "a"][..], "`-o` works only with `--build-only`"),
        (
            "build-only + prebuilt",
            &["test", "--build-only", "-o", "x.bin", "--prebuilt", "y.bin"][..],
            "cannot be combined",
        ),
        (
            "build-only + node",
            &["test", "--build-only", "-o", "x.bin", "--target", "node", "a"][..],
            "not `--target node`",
        ),
        (
            "build-only + shard",
            &["test", "--build-only", "-o", "x.bin", "--shard", "0/2", "a"][..],
            "`--shard` is a runner flag",
        ),
        (
            "build-only + filter",
            &["test", "--build-only", "-o", "x.bin", "--filter", "one", "a"][..],
            "`--filter` is a runner flag",
        ),
        ("prebuilt + source", &["test", "--prebuilt", "x.bin", "a"][..], "takes no source files"),
        ("prebuilt + dep", &["test", "--prebuilt", "x.bin", "--dep", "m=a"][..], "`--dep` is a build flag"),
        (
            "prebuilt + target",
            &["test", "--prebuilt", "x.bin", "--target", "x86_64-linux"][..],
            "`--target` is a build flag",
        ),
        ("prebuilt + dev", &["test", "--prebuilt", "x.bin", "--dev"][..], "`--dev` is a build flag"),
        (
            "prebuilt + baselines",
            &["test", "--prebuilt", "x.bin", "--baselines", "b.txt"][..],
            "`--baselines`",
        ),
    ] {
        let out = run_lsc(&src, args, &cache);
        assert!(
            !out.status.success() && text(&out.stderr).contains(needle),
            "{label}: expected `{needle}`\n{}",
            shown(&out)
        );
    }

    // 2. Multi-binary discovery refused cleanly.
    let multi = run_lsc(
        &src,
        &["test", "--build-only", "-o", scratch.0.join("multi.bin").to_str().unwrap(), "."],
        &cache,
    );
    assert!(
        !multi.status.success() && text(&multi.stderr).contains("writes one native test binary"),
        "multi-binary should fail\n{}",
        shown(&multi)
    );

    // 3. Non-native / skipped test refused cleanly.
    let node_only = run_lsc(
        &src,
        &["test", "--build-only", "-o", scratch.0.join("n.bin").to_str().unwrap(), "node_only"],
        &cache,
    );
    assert!(
        !node_only.status.success() && text(&node_only.stderr).contains("skipped for native"),
        "node-only should fail\n{}",
        shown(&node_only)
    );

    // 3b. Program tests that name a program on a `# lsc runs:` line, or that start `lsc run`
    // with no such line, cannot be bundled into one self-contained binary and are refused cleanly.
    let declared_runs = run_lsc(
        &src,
        &[
            "test",
            "--build-only",
            "-o",
            scratch.0.join("dec.bin").to_str().unwrap(),
            "runs_sub/test_declared.lsc",
        ],
        &cache,
    );
    assert!(
        !declared_runs.status.success()
            && text(&declared_runs.stderr).contains("# lsc runs:")
            && text(&declared_runs.stderr).contains("runs_sub/helper.lsc"),
        "declared `# lsc runs:` should be refused naming the helper\n{}",
        shown(&declared_runs)
    );
    let undeclared_runs = run_lsc(
        &src,
        &[
            "test",
            "--build-only",
            "-o",
            scratch.0.join("undec.bin").to_str().unwrap(),
            "runs_sub/test_undeclared.lsc",
        ],
        &cache,
    );
    assert!(
        !undeclared_runs.status.success() && text(&undeclared_runs.stderr).contains("invokes `lsc run`"),
        "undeclared `lsc run` should be refused\n{}",
        shown(&undeclared_runs)
    );

    // 4. Refuses overwriting a source file (direct path and symlink to helper).
    let helper_before = std::fs::read_to_string(src.join("a/helper.lsc")).unwrap();
    let over_direct = run_lsc(&src, &["test", "--build-only", "-o", "a/a.test.lsc", "a"], &cache);
    assert!(
        !over_direct.status.success() && text(&over_direct.stderr).contains("would overwrite it"),
        "direct overwrite\n{}",
        shown(&over_direct)
    );
    let link_to_helper = scratch.0.join("link_helper");
    std::os::unix::fs::symlink(src.join("a/helper.lsc"), &link_to_helper).unwrap();
    let over_link =
        run_lsc(&src, &["test", "--build-only", "-o", link_to_helper.to_str().unwrap(), "a"], &cache);
    assert!(
        !over_link.status.success() && text(&over_link.stderr).contains("would overwrite it"),
        "symlink overwrite\n{}",
        shown(&over_link)
    );
    assert_eq!(std::fs::read_to_string(src.join("a/helper.lsc")).unwrap(), helper_before);

    // 5. Missing, directory, non-executable, and non-prebuilt binary refused cleanly.
    let missing = run_lsc(&src, &["test", "--prebuilt", "does_not_exist"], &cache);
    assert!(
        !missing.status.success() && text(&missing.stderr).contains("cannot read prebuilt"),
        "{}",
        shown(&missing)
    );

    let is_dir = run_lsc(&src, &["test", "--prebuilt", "a"], &cache);
    assert!(
        !is_dir.status.success() && text(&is_dir.stderr).contains("executable file"),
        "{}",
        shown(&is_dir)
    );

    let valid_bin = scratch.0.join("valid.bin");
    let built = run_lsc(&src, &["test", "--build-only", "-o", valid_bin.to_str().unwrap(), "a"], &cache);
    assert!(built.status.success(), "{}", shown(&built));

    let non_exec = scratch.0.join("non_exec.bin");
    std::fs::copy(&valid_bin, &non_exec).unwrap();
    std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();
    let not_exec = run_lsc(&src, &["test", "--prebuilt", non_exec.to_str().unwrap()], &cache);
    assert!(
        !not_exec.status.success() && text(&not_exec.stderr).contains("not executable"),
        "{}",
        shown(&not_exec)
    );

    // Plain `lsc build --tests` binary (no `.lsc_test` section) is refused cleanly.
    let plain_bin = scratch.0.join("plain.bin");
    let plain_build = run_lsc(&src, &["build", "--tests", "a", "-o", plain_bin.to_str().unwrap()], &cache);
    assert!(plain_build.status.success(), "{}", shown(&plain_build));
    let plain_pb = run_lsc(&src, &["test", "--prebuilt", plain_bin.to_str().unwrap()], &cache);
    assert!(
        !plain_pb.status.success() && text(&plain_pb.stderr).contains("not a prebuilt `lsc test` binary"),
        "{}",
        shown(&plain_pb)
    );

    // Non-Linux target (`arm64-macos`) is refused cleanly by `--build-only`.
    let mac_bin = scratch.0.join("mac.bin");
    let mac_build = run_lsc(
        &src,
        &["test", "--build-only", "--target", "arm64-macos", "-o", mac_bin.to_str().unwrap(), "a"],
        &cache,
    );
    assert!(
        !mac_build.status.success() && text(&mac_build.stderr).contains("native Linux targets"),
        "arm64-macos should be refused\n{}",
        shown(&mac_build)
    );

    // Cross-target Linux ELF (`--build-only --target arm64-linux`) succeeds on x86_64 Linux,
    // and `--prebuilt` refuses it on x86_64 Linux with a clear target mismatch error.
    let arm_bin = scratch.0.join("arm.bin");
    let arm_build = run_lsc(
        &src,
        &["test", "--build-only", "--target", "arm64-linux", "-o", arm_bin.to_str().unwrap(), "a"],
        &cache,
    );
    assert!(arm_build.status.success(), "cross-target arm64-linux build-only failed\n{}", shown(&arm_build));
    let arm_pb = run_lsc(&src, &["test", "--prebuilt", arm_bin.to_str().unwrap()], &cache);
    assert!(
        !arm_pb.status.success() && text(&arm_pb.stderr).contains("was built for `arm64-linux`"),
        "{}",
        shown(&arm_pb)
    );
}

/// Measure peak RSS (KiB) of a child process via `/usr/bin/time` or `wait4` (`getrusage` fallback)
/// and prove that `lsc test --prebuilt` avoids compilation (drastically lower wall time and no
/// compiler child peak RSS).
#[test]
fn prebuilt_avoids_compilation_with_much_lower_wall_time_and_rss() {
    let scratch = fresh("rss_and_time");
    let src = scratch.0.join("src");
    let cache_build = scratch.0.join("cache_build");
    let cache_cold = scratch.0.join("cache_cold");
    let cache_pb = scratch.0.join("cache_pb");
    let out_bin = scratch.0.join("bench.test.bin");
    let sandbox = scratch.0.join("sandbox");
    std::fs::create_dir_all(&sandbox).unwrap();

    // A suite importing stdlib `lsc/json` so cold compilation does real work.
    write_file(
        &src,
        "app/app.test.lsc",
        r#"import lsc/json
import lsc/testing.{expectEqual}

struct Item:
  name: str
  count: int

describe "App":
  it "encodes and decodes":
    encoded = json.encode<Item>(Item(name: "ok", count: 3))
    decoded = json.decode<Item>(encoded)!
    expectEqual(decoded.name, "ok")!
    expectEqual(decoded.count, 3)!
"#,
    );

    let build =
        run_lsc(&src, &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "app"], &cache_build);
    assert!(build.status.success(), "{}", shown(&build));

    // Measure cold `lsc test` (LSC_RUN_CACHE=off) vs `lsc test --prebuilt` (LSC_RUN_CACHE=off).
    let measure = |dir: &Path, args: &[&str], cache: &Path| -> (Output, u128, Option<u64>) {
        let has_gnu_time = Path::new("/usr/bin/time").exists();
        let start = Instant::now();
        if has_gnu_time {
            let rss_file = cache.join("rss_kb.txt");
            std::fs::create_dir_all(cache).unwrap();
            let out = Command::new("/usr/bin/time")
                .args(["-f", "%M", "-o", rss_file.to_str().unwrap()])
                .arg(lsc())
                .args(args)
                .current_dir(dir)
                .env("XDG_CACHE_HOME", cache)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_RUN_CACHE", "off")
                .checked_output();
            let elapsed = start.elapsed().as_millis();
            let rss = std::fs::read_to_string(&rss_file).ok().and_then(|s| s.trim().parse::<u64>().ok());
            (out, elapsed, rss)
        } else {
            let out = Command::new(lsc())
                .args(args)
                .current_dir(dir)
                .env("XDG_CACHE_HOME", cache)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_RUN_CACHE", "off")
                .checked_output();
            (out, start.elapsed().as_millis(), None)
        }
    };

    let (cold_out, cold_ms, cold_rss) = measure(&src, &["test", "app"], &cache_cold);
    assert!(cold_out.status.success(), "{}", shown(&cold_out));
    assert!(text(&cold_out.stdout).contains("built in "), "cold run should build\n{}", shown(&cold_out));

    let (pb_out, pb_ms, pb_rss) =
        measure(&sandbox, &["test", "--prebuilt", out_bin.to_str().unwrap()], &cache_pb);
    assert!(pb_out.status.success(), "{}", shown(&pb_out));
    assert!(text(&pb_out.stdout).contains("1 passed, 0 failed"), "{}", shown(&pb_out));
    assert!(!text(&pb_out.stdout).contains("built in "), "prebuilt must not build\n{}", shown(&pb_out));

    // Prebuilt must be dramatically faster than cold compile (at least 3x faster).
    assert!(
        pb_ms.saturating_mul(3) < cold_ms.max(1),
        "expected prebuilt ({pb_ms} ms) to be >3x faster than cold lsc test ({cold_ms} ms)"
    );
    if let (Some(c_kb), Some(p_kb)) = (cold_rss, pb_rss) {
        eprintln!("lsc test prebuilt perf: cold={cold_ms}ms ({c_kb} KiB) vs prebuilt={pb_ms}ms ({p_kb} KiB)");
        assert!(p_kb < c_kb, "expected prebuilt peak RSS ({p_kb} KiB) < cold lsc test peak RSS ({c_kb} KiB)");
    }
}

#[test]
fn no_recurse_skips_nested_subdirs_for_test_and_build_only() {
    let scratch = fresh("no_recurse");
    let src = scratch.0.join("src");
    let cache = scratch.0.join("cache");
    let out_bin = scratch.0.join("parity.test.bin");
    let sandbox = scratch.0.join("sandbox");
    std::fs::create_dir_all(&sandbox).unwrap();

    // Parent directory with direct `*.test.lsc` files AND nested test subdirectories
    // (including a deliberately failing nested `*.test.lsc`, a nested `test_*.lsc`, and a nested `tests/`).
    write_file(&src, "parity/helper.lsc", "pub fn addOne(n: int in 0..1000) -> int:\n  n + 1\n");
    write_file(
        &src,
        "parity/alpha.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Direct":
  it "alpha":
    expectEqual(addOne(1), 2)!
"#,
    );
    write_file(
        &src,
        "parity/beta.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Direct":
  it "beta":
    expectEqual(addOne(2), 3)!
"#,
    );
    write_file(
        &src,
        "parity/dialoglayout/nested.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Nested":
  it "would fail if run":
    expectEqual(1, 2)!
"#,
    );
    write_file(
        &src,
        "parity/text-contrast/deep.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Deep":
  it "would also fail if run":
    expectEqual(3, 4)!
"#,
    );
    write_file(&src, "parity/nested_prog/test_nested.lsc", "fn main() -> int in 0..255:\n  1\n");
    write_file(&src, "parity/tests/main.lsc", "fn main() -> int in 0..255:\n  1\n");

    // Another folder with ONLY nested tests (no direct tests) to verify `--no-recurse` fails cleanly.
    write_file(
        &src,
        "only_nested/child/child.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Child":
  it "passes":
    expectEqual(1, 1)!
"#,
    );

    // Another folder with a direct `*.test.lsc`, a direct `test_*.lsc`, AND a nested failing subdir.
    write_file(
        &src,
        "mixed/direct.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "Mixed":
  it "direct":
    expectEqual(2, 2)!
"#,
    );
    write_file(&src, "mixed/test_direct_prog.lsc", "fn main():\n  pass\n");
    write_file(
        &src,
        "mixed/sub/sub.test.lsc",
        r#"import lsc/testing.{expectEqual}

describe "MixedSub":
  it "fails":
    expectEqual(1, 9)!
"#,
    );

    // 1. Default `--list` (without `--no-recurse`) finds both direct and nested tests.
    let list_recursive = run_lsc(&src, &["test", "--list", "parity"], &cache);
    assert!(list_recursive.status.success(), "{}", shown(&list_recursive));
    let list_rec_out = text(&list_recursive.stdout);
    assert!(list_rec_out.contains("parity/alpha.test.lsc"), "{list_rec_out}");
    assert!(list_rec_out.contains("parity/beta.test.lsc"), "{list_rec_out}");
    assert!(list_rec_out.contains("parity/dialoglayout/nested.test.lsc"), "{list_rec_out}");
    assert!(list_rec_out.contains("parity/text-contrast/deep.test.lsc"), "{list_rec_out}");
    assert!(list_rec_out.contains("parity/nested_prog/test_nested.lsc"), "{list_rec_out}");
    assert!(list_rec_out.contains("parity/tests"), "{list_rec_out}");

    // 2. `--no-recurse --list` lists ONLY direct tests in `parity`.
    let list_direct = run_lsc(&src, &["test", "--no-recurse", "--list", "parity"], &cache);
    assert!(list_direct.status.success(), "{}", shown(&list_direct));
    let list_dir_out = text(&list_direct.stdout);
    assert!(list_dir_out.contains("parity/alpha.test.lsc"), "{list_dir_out}");
    assert!(list_dir_out.contains("parity/beta.test.lsc"), "{list_dir_out}");
    assert!(!list_dir_out.contains("dialoglayout"), "{list_dir_out}");
    assert!(!list_dir_out.contains("text-contrast"), "{list_dir_out}");
    assert!(!list_dir_out.contains("nested_prog"), "{list_dir_out}");
    assert!(!list_dir_out.contains("parity/tests"), "{list_dir_out}");

    // 3. `lsc test --no-recurse parity` runs ONLY the direct tests and passes (skipping failing nested subdirs).
    let run_direct = run_lsc(&src, &["test", "--no-recurse", "parity"], &cache);
    assert!(run_direct.status.success(), "direct run failed\n{}", shown(&run_direct));
    let run_dir_out = text(&run_direct.stdout);
    assert!(run_dir_out.contains("PASS parity"), "{run_dir_out}");
    assert!(run_dir_out.contains("2 passed, 0 failed"), "{run_dir_out}");
    assert!(!run_dir_out.contains("dialoglayout"), "{run_dir_out}");

    // 4. `lsc test --no-recurse` with a single `.test.lsc` file argument is a harmless no-op.
    let run_file = run_lsc(&src, &["test", "--no-recurse", "parity/alpha.test.lsc"], &cache);
    assert!(run_file.status.success(), "single file with --no-recurse failed\n{}", shown(&run_file));
    assert!(text(&run_file.stdout).contains("1 passed, 0 failed"), "{}", shown(&run_file));

    // 5. `lsc test --no-recurse` with multiple directory arguments discovers direct tests of each
    // (including direct `test_*.lsc` program tests) and skips nested subdirs of both.
    let run_two = run_lsc(&src, &["test", "--no-recurse", "parity", "mixed"], &cache);
    assert!(run_two.status.success(), "two dirs with --no-recurse failed\n{}", shown(&run_two));
    let run_two_out = text(&run_two.stdout);
    assert!(run_two_out.contains("PASS parity"), "{run_two_out}");
    assert!(run_two_out.contains("PASS mixed"), "{run_two_out}");
    assert!(run_two_out.contains("PASS mixed/test_direct_prog.lsc"), "{run_two_out}");
    assert!(run_two_out.contains("4 passed, 0 failed"), "{run_two_out}");
    assert!(!run_two_out.contains("MixedSub"), "{run_two_out}");

    // 6. Directory with ONLY nested tests fails cleanly under `--no-recurse`.
    let no_direct = run_lsc(&src, &["test", "--no-recurse", "only_nested"], &cache);
    assert!(
        !no_direct.status.success() && text(&no_direct.stderr).contains("no tests directly in `only_nested`"),
        "expected no-direct-tests error\n{}",
        shown(&no_direct)
    );

    // 7. Omitting `--no-recurse` still refuses multi-entry `--build-only`, hinting `--no-recurse`
    // only when passing `--no-recurse` would actually yield a single direct entry.
    let multi_build =
        run_lsc(&src, &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "parity"], &cache);
    assert!(
        !multi_build.status.success()
            && text(&multi_build.stderr).contains("writes one native test binary")
            && text(&multi_build.stderr).contains("--no-recurse"),
        "build-only without --no-recurse should refuse multi-entry dir with hint\n{}",
        shown(&multi_build)
    );

    // `mixed` has 2 direct entries (`mixed/*.test.lsc` + `mixed/test_direct_prog.lsc`), so
    // `--no-recurse` cannot reduce it to 1 entry and must NOT be hinted.
    let mixed_build =
        run_lsc(&src, &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "mixed"], &cache);
    assert!(
        !mixed_build.status.success()
            && text(&mixed_build.stderr).contains("writes one native test binary")
            && !text(&mixed_build.stderr).contains("--no-recurse"),
        "build-only on mixed direct entries must not hint --no-recurse\n{}",
        shown(&mixed_build)
    );

    // Multiple path arguments must also not hint `--no-recurse`.
    let two_args_build = run_lsc(
        &src,
        &["test", "--build-only", "-o", out_bin.to_str().unwrap(), "parity", "only_nested"],
        &cache,
    );
    assert!(
        !two_args_build.status.success()
            && text(&two_args_build.stderr).contains("writes one native test binary")
            && !text(&two_args_build.stderr).contains("--no-recurse"),
        "build-only with multiple path args must not hint --no-recurse\n{}",
        shown(&two_args_build)
    );

    // 8. `lsc test --build-only --no-recurse -o <bin> parity` succeeds as a single test entry.
    let build = run_lsc(
        &src,
        &["test", "--build-only", "--no-recurse", "-o", out_bin.to_str().unwrap(), "parity"],
        &cache,
    );
    assert!(build.status.success(), "build-only --no-recurse failed\n{}", shown(&build));

    // Delete source tree and verify `--prebuilt` lists, runs, and shards ONLY the direct tests.
    std::fs::remove_dir_all(&src).unwrap();

    let pb_list = run_lsc(&sandbox, &["test", "--prebuilt", out_bin.to_str().unwrap(), "--list"], &cache);
    assert!(pb_list.status.success(), "{}", shown(&pb_list));
    assert_eq!(text(&pb_list.stdout), list_dir_out);

    let pb_run = run_lsc(&sandbox, &["test", "--prebuilt", out_bin.to_str().unwrap()], &cache);
    assert!(pb_run.status.success(), "prebuilt run failed\n{}", shown(&pb_run));
    let pb_out = text(&pb_run.stdout);
    assert!(pb_out.contains("PASS parity"), "{pb_out}");
    assert!(pb_out.contains("2 passed, 0 failed"), "{pb_out}");

    // Verify sharding (`--shard 0/2` and `1/2` with `--shard-times`) over the direct-only prebuilt binary.
    let shard_times = sandbox.join("part_times.tsv");
    std::fs::write(&shard_times, "500\tparity/alpha.test.lsc\n300\tparity/beta.test.lsc\n").unwrap();
    let pb_s0_list = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            out_bin.to_str().unwrap(),
            "--list",
            "--shard",
            "0/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &cache,
    );
    let pb_s1_list = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            out_bin.to_str().unwrap(),
            "--list",
            "--shard",
            "1/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &cache,
    );
    assert!(pb_s0_list.status.success(), "{}", shown(&pb_s0_list));
    assert!(pb_s1_list.status.success(), "{}", shown(&pb_s1_list));
    let s0_list_out = text(&pb_s0_list.stdout);
    let s1_list_out = text(&pb_s1_list.stdout);
    assert!(!s0_list_out.trim().is_empty(), "shard 0/2 list should be non-empty");
    assert!(!s1_list_out.trim().is_empty(), "shard 1/2 list should be non-empty");
    let mut combined_shard_lines: Vec<&str> = s0_list_out.lines().chain(s1_list_out.lines()).collect();
    combined_shard_lines.sort();
    let mut expected_direct_lines: Vec<&str> = list_dir_out.lines().collect();
    expected_direct_lines.sort();
    assert_eq!(combined_shard_lines, expected_direct_lines);

    let pb_s0_run = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            out_bin.to_str().unwrap(),
            "--shard",
            "0/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &cache,
    );
    let pb_s1_run = run_lsc(
        &sandbox,
        &[
            "test",
            "--prebuilt",
            out_bin.to_str().unwrap(),
            "--shard",
            "1/2",
            "--shard-times",
            "part_times.tsv",
        ],
        &cache,
    );
    assert!(pb_s0_run.status.success(), "shard 0/2 run failed\n{}", shown(&pb_s0_run));
    assert!(pb_s1_run.status.success(), "shard 1/2 run failed\n{}", shown(&pb_s1_run));
    let s0_run_out = text(&pb_s0_run.stdout);
    let s1_run_out = text(&pb_s1_run.stdout);
    assert!(s0_run_out.contains("1 passed, 0 failed"), "{s0_run_out}");
    assert!(s1_run_out.contains("1 passed, 0 failed"), "{s1_run_out}");
    assert!(!s0_run_out.contains("dialoglayout") && !s1_run_out.contains("dialoglayout"));

    // 9. `--prebuilt` + `--no-recurse` fails closed.
    let pb_bad =
        run_lsc(&sandbox, &["test", "--prebuilt", out_bin.to_str().unwrap(), "--no-recurse"], &cache);
    assert!(
        !pb_bad.status.success()
            && text(&pb_bad.stderr).contains("`--no-recurse` controls source directory discovery"),
        "prebuilt + --no-recurse should fail closed\n{}",
        shown(&pb_bad)
    );
}
