//! `time.parseMs` returns a ranged int (lib/time/time.lsc), so a test's time
//! read with it proves sums such as `launched + 300_000` with no edit (the
//! toe-stub survey of Nov 23 2026: test programs' fixture times read with
//! `parseMs` were unbounded, one overflow error per sum).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("time-parse-ranges")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn run(name: &str, text: &str, command: &str) -> (bool, String, String) {
    let directory = project(name, text);
    let output = Command::new(lsc_test_compiler::path())
        .args([command, "main.lsc"])
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

#[test]
fn a_time_read_with_parse_ms_proves_a_deadline_sum_and_a_step_back() {
    let text = "import lsc/time\n\nfn main[log]():\n  launched = time.parseMs(\"2026-11-23T12:00:00Z\") catch 0\n  deadline = launched + 300_000\n  before = launched - 1\n  late = launched + 20 * 60_000\n  _ <= log.out(f'${deadline - launched} ${launched - before} ${late - launched}')\n";
    let (ok, out, err) = run("sum", text, "run");
    assert!(ok, "{err}");
    assert_eq!(out, "300000 1 1200000\n", "{err}");
}

#[test]
fn parse_ms_reads_the_ends_of_its_range() {
    let text = "import lsc/time\n\nfn main[log]():\n  for t in [\"0000-01-01T00:00:00+23:59\", \"9999-12-31T23:59:59.999-23:59\", \"1970-01-01T00:00:00Z\"]:\n    _ <= log.out(time.parseMs(t) catch -1)\n";
    let (ok, out, err) = run("ends", text, "run");
    assert!(ok, "{err}");
    assert_eq!(out, "-62167305540000\n253402387139999\n0\n", "{err}");
}
