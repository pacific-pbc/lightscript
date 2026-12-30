//! The CLI configures the separate task-stack budget independently of the heap.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::Command;

#[test]
fn stack_option_controls_the_executable_without_consuming_its_heap() {
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-stack-cli");
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("source.lsc");
    std::fs::write(&source, "fn main[log](): print(\"separate\")\n").unwrap();
    for (name, bytes, before) in [("enough", "64_kib", true), ("exhausted", "4_kib", false)] {
        let executable = directory.join(name);
        let mut build = Command::new(lsc_test_compiler::path());
        build.args(["build", "--dev", "--memory", "48_b"]);
        if before {
            build.args(["--stack", bytes]);
        }
        build.arg(&source).arg("-o").arg(&executable);
        if !before {
            build.args(["--stack", bytes]);
        }
        let output = build.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let output = Command::new(&executable).output().unwrap();
        if name == "enough" {
            assert!(output.status.success(), "{:?}", output.status);
            assert_eq!(output.stdout, b"separate\n");
        } else {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(output.status.signal(), Some(9));
            assert!(output.stdout.is_empty());
        }
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn invalid_stack_budget_is_rejected_before_source_read_or_link() {
    for (value, expected) in [
        ("0", "invalid stack size"),
        ("18446744073709551615_gib", "invalid stack size"),
        ("9223372036854775807", "stack budget"),
    ] {
        let output = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", "missing.lsc", "--stack", value])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(diagnostic.contains(expected), "{diagnostic}");
        assert!(!diagnostic.contains("cannot read"), "{diagnostic}");
    }
}

/// The workers' spare segments (`keepSpare` in runtime/tasks.lsc) with a
/// stack arena: spares kept without their bound of 4 a worker and 1/256 of
/// the budget would fill the 16 MiB arena, whose SIGKILL ends the program.
/// The golden run builds the same programs with dynamic stacks.
#[test]
fn spare_segments_fit_a_stack_arena() {
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-stack-spares");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, expected) in [("tasks-spare-segments", "12000000\n"), ("tasks-spare-size", "300000\n1700\n")] {
        let executable = directory.join(name);
        let source = format!("{}/tests/programs/{name}.lsc", env!("CARGO_MANIFEST_DIR"));
        // With checked bounds, which `--dev` turns on: a check takes no frame
        // slot, so tasks-spare-size's 300,000 frames fit the 16 MiB arena as
        // a plain build's do.
        let output = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", "--stack", "16_mib", &source, "-o"])
            .arg(&executable)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let output = Command::new(&executable).output().unwrap();
        assert!(output.status.success(), "{name}: {:?}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{name}");
    }
    std::fs::remove_dir_all(directory).unwrap();
}
