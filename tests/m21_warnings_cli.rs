#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// A constant's name is snake_case, as a variable's is (docs/m21),
/// so each compile command warns of `const retryLimit` and `const DAY_MS`
/// at the constant's own file and line, lsc2 as lsc does.
#[test]
fn a_constant_whose_name_is_not_snake_case_warns_in_every_compile_command() {
    for command in ["check", "build", "run"] {
        let directory =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m21-warnings").join(format!("const-{command}"));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("limits.lsc"), "// How often to try.\n\nconst retryLimit = 3\n")
            .unwrap();
        std::fs::write(
            directory.join("main.lsc"),
            "const DAY_MS = 86400000\nconst week_ms = 604800000\n\nfn main():\n  print(retryLimit + DAY_MS + week_ms)\n",
        )
        .unwrap();
        let mut process = Command::new(lsc_test_compiler::path());
        process.current_dir(&directory).args([command, "--dev", "limits.lsc", "main.lsc"]);
        if command == "build" {
            process.args(["-o", "program"]);
        }
        let output = process.output().unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{command}: {stderr}");
        assert_eq!(
            stderr.lines().collect::<Vec<_>>(),
            [
                "limits.lsc:3:1: warning: constant names are snake_case: write `retry_limit`",
                "main.lsc:1:1: warning: constant names are snake_case: write `day_ms`",
            ],
            "{command}"
        );
    }
}
