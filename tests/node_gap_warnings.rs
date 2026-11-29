//! A native `lsc check` or `lsc run` of a program that declares node as a target, with a `//
//! targets: native, node` line, warns of each construct the node target does not take yet, with its
//! file, line and the node error text, and changes no exit code. A CI job runs a suite with `lsc
//! run --target node`, so without the warning an author learns of the gap only from CI. A program
//! with no such line is built for native, and gets no warning: the warnings were noise in a program
//! that only builds for native. `lsc check --target node` builds the program for node, and fails
//! where `lsc build --target node` would.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const GAP: &str = "warning: `==` on `float64 | int` values: not yet on the node target";

/// A `==` on lists that hold both an `int` and a `float64`, which the node
/// target refuses: it tells the two apart only by their JS type, which they
/// may share (tests/dev_prod.rs). Until the fix this was trellis
/// the `a ?: b ?: return c`, and until the ReadyGo port an `if`
/// expression as the right operand of `and`, both of which the node target
/// now takes (tests/node_evaluation_order.rs).
const PLAIN: &str = "fn pick(a: bool, b: bool, c: int) -> bool:
  s = a and b and [c, 0.5] == [4, 0.5]
  return s

fn main[log]():
  _ <= log.out(pick(true, true, 4))
";

/// `PLAIN` in a program that declares node as a target: the gap is on line 3.
fn gapped() -> String {
    format!("// targets: native, node\n{PLAIN}")
}

fn workspace(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("node-gap-warnings").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env_remove("LSC_RUN_CACHE_LOG")
        .env_remove("LSC_NODE_GAPS")
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn check_and_run_warn_of_a_gap_where_node_is_a_target_and_still_succeed() {
    let dir = workspace("gapped");
    std::fs::write(dir.join("gapped.lsc"), gapped()).unwrap();
    let check = lsc(&dir, &["check", "gapped.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), format!("gapped.lsc:3:28: {GAP}\n"));
    // The second run takes the cached build, which keeps the warning.
    for round in ["build", "cached"] {
        let run = lsc(&dir, &["run", "gapped.lsc"]);
        assert!(run.status.success(), "{round}: {}", stderr(&run));
        assert_eq!(run.stdout, b"true\n", "{round}");
        assert_eq!(stderr(&run), format!("gapped.lsc:3:28: {GAP}\n"), "{round}");
    }
    // The node run itself still refuses it, as an error, and so does a
    // check for node.
    for command in ["run", "check"] {
        let node = lsc(&dir, &[command, "--target", "node", "gapped.lsc"]);
        assert!(!node.status.success(), "{command}");
        assert!(
            stderr(&node).contains("gapped.lsc:3:28: error: `==` on `float64 | int` values"),
            "{command}: {}",
            stderr(&node)
        );
    }
}

/// Friction log, toolchain 6: a program with no `// targets:` line is a
/// native program, and a native check of it prints no node gap; checking
/// it for node, `lsc check --target node`, is where node's gaps are
/// errors, as they are in `lsc build --target node`.
#[test]
fn a_program_without_a_targets_line_warns_of_no_gap_and_a_check_for_node_refuses_it() {
    let dir = workspace("plain-gapped");
    std::fs::write(dir.join("gapped.lsc"), PLAIN).unwrap();
    for command in ["check", "run"] {
        let output = lsc(&dir, &[command, "gapped.lsc"]);
        assert!(output.status.success(), "{command}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{command}");
    }
    let node = lsc(&dir, &["check", "--target", "node", "gapped.lsc"]);
    assert!(!node.status.success());
    assert!(
        stderr(&node).starts_with(
            "gapped.lsc:2:28: error: `==` on `float64 | int` values: not yet on the node target\n"
        ),
        "{}",
        stderr(&node)
    );
    // Each gap is an error, after the first.
    let twice = PLAIN.replace("  return s\n", "  t = b and [c, 0.5] == [3, 0.5]\n  return s and t\n");
    std::fs::write(dir.join("twice.lsc"), twice).unwrap();
    let node = lsc(&dir, &["check", "--target", "node", "twice.lsc"]);
    assert!(!node.status.success());
    let refused = stderr(&node);
    let errors: Vec<&str> =
        refused.lines().filter_map(|line| line.split_once(": error: ").map(|(place, _)| place)).collect();
    assert_eq!(errors, ["twice.lsc:2:28", "twice.lsc:3:22"], "{refused}");
    // A library's gaps are refused too, but not its export boundary, which
    // is the build's to report (S2-19): a program that imports the library
    // exports nothing of it.
    let library = PLAIN.split("\nfn main").next().unwrap().replace("fn pick", "pub fn pick");
    std::fs::write(dir.join("gapped_library.lsc"), library).unwrap();
    let node = lsc(&dir, &["check", "--lib", "--target", "node", "gapped_library.lsc"]);
    assert!(!node.status.success());
    assert!(stderr(&node).starts_with("gapped_library.lsc:2:28: error: "), "{}", stderr(&node));
    std::fs::write(dir.join("library.lsc"), "pub fn size(chunk: Bytes) -> int:\n  return chunk.length()\n")
        .unwrap();
    let node = lsc(&dir, &["check", "--lib", "--target", "node", "library.lsc"]);
    assert!(node.status.success(), "{}", stderr(&node));
    let build = lsc(&dir, &["build", "--target", "node", "library.lsc", "-o", "library.mjs"]);
    assert!(!build.status.success());
    assert!(stderr(&build).contains("an exported parameter of type `Bytes`"), "{}", stderr(&build));
    // A program is checked as `lsc run --target node` builds it, with no
    // export boundary, but with the rule of a node program, which has no
    // exports: a root `pub fn` is refused as the run refuses it.
    let size = "fn size(chunk: Bytes) -> int:\n  return chunk.length()\n\nfn main[log]():\n  _ <= log.out(size(\"ab\".bytes()))\n";
    std::fs::write(dir.join("program.lsc"), size).unwrap();
    let node = lsc(&dir, &["check", "--target", "node", "program.lsc"]);
    assert!(node.status.success(), "{}", stderr(&node));
    std::fs::write(dir.join("exports.lsc"), format!("pub {size}")).unwrap();
    let rule = "exports.lsc:1:5: error: `--main` builds a program, which has no exports, and `pub fn size` is one: remove `pub`, or build a library without `--main`";
    for command in ["check", "run"] {
        let node = lsc(&dir, &[command, "--target", "node", "exports.lsc"]);
        assert!(!node.status.success(), "{command}");
        assert_eq!(stderr(&node).lines().next(), Some(rule), "{command}: {}", stderr(&node));
    }
    // Checked as a library, it has exports.
    let node = lsc(&dir, &["check", "--lib", "--target", "node", "exports.lsc"]);
    assert!(node.status.success(), "{}", stderr(&node));
}

/// Only the root module's `// targets:` lines say whether a native check
/// warns of node's gaps: a module, or a dependency, that declares node as
/// its own target does not make the program that imports it one.
#[test]
fn only_the_root_modules_targets_line_counts() {
    let dir = workspace("module-targets");
    let library = PLAIN.split("\nfn main").next().unwrap().replace("fn pick", "pub fn pick");
    std::fs::create_dir_all(dir.join("m/util")).unwrap();
    std::fs::write(dir.join("m/util/u.lsc"), format!("// targets: native, node\n{library}")).unwrap();
    let main = "import util\n\nfn main[log]():\n  _ <= log.out(util.pick(true, true, 4))\n";
    std::fs::write(dir.join("m/main.lsc"), main).unwrap();
    let check = lsc(&dir, &["check", "m/main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), "");
    std::fs::write(dir.join("m/main.lsc"), format!("// targets: native, node\n{main}")).unwrap();
    let check = lsc(&dir, &["check", "m/main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), format!("m/util/u.lsc:3:28: {GAP}\n"));
}

#[test]
fn the_warning_names_the_file_and_line_of_a_linked_program() {
    let dir = workspace("linked");
    let library = gapped();
    let library = library.split("\nfn main").next().unwrap();
    std::fs::write(dir.join("library.lsc"), format!("// The gap is on line 4.\n{library}")).unwrap();
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  _ <= log.out(pick(true, false, 4))\n").unwrap();
    let check = lsc(&dir, &["check", "library.lsc", "main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), format!("library.lsc:4:28: {GAP}\n"));
    let run = lsc(&dir, &["run", "library.lsc", "main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(run.stdout, b"false\n");
    assert_eq!(stderr(&run), format!("library.lsc:4:28: {GAP}\n"));
}

#[test]
fn a_native_only_program_and_a_program_node_takes_print_no_warning() {
    let dir = workspace("quiet");
    std::fs::write(dir.join("native.lsc"), format!("// targets: native\n{PLAIN}")).unwrap();
    std::fs::write(dir.join("plain.lsc"), "fn main[log]():\n  _ <= log.out(1 + 2)\n").unwrap();
    for file in ["native.lsc", "plain.lsc"] {
        for command in ["check", "run"] {
            let output = lsc(&dir, &[command, file]);
            assert!(output.status.success(), "{command} {file}: {}", stderr(&output));
            assert_eq!(stderr(&output), "", "{command} {file}");
        }
    }
}

#[test]
fn a_construct_used_twice_warns_once_per_site() {
    let dir = workspace("twice");
    let twice = gapped().replace("  return s\n", "  t = b and [c, 0.5] == [3, 0.5]\n  return s and t\n");
    std::fs::write(dir.join("twice.lsc"), twice).unwrap();
    let check = lsc(&dir, &["check", "twice.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert_eq!(stderr(&check), format!("twice.lsc:3:28: {GAP}\ntwice.lsc:4:22: {GAP}\n"));
}

/// `check` and `run` need `main`, so a program is planned as a node run,
/// which has no export boundary: a `pub fn` that takes `Bytes`, as
/// trellis-evals' sha256 template has, is no gap there. A library build
/// (`lsc build --target node`, no `main`) still refuses it. The node run
/// (`lsc run --target node`) refuses this program too, by the program
/// rule that it has no exports (`entry::check`): that is a rule of the
/// build, which its error names, not a gap, so no warning names it.
#[test]
fn an_exported_bytes_parameter_is_no_gap_in_a_program() {
    let dir = workspace("exports");
    let library = "pub fn size(chunk: Bytes) -> int:\n  return chunk.length()\n";
    std::fs::write(
        dir.join("program.lsc"),
        format!(
            "// targets: native, node\n{library}\nfn main[log]():\n  _ <= log.out(size(\"ab\".bytes()))\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("library.lsc"), library).unwrap();
    for command in ["check", "run"] {
        let output = lsc(&dir, &[command, "program.lsc"]);
        assert!(output.status.success(), "{command}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{command}");
    }
    let build = lsc(&dir, &["build", "--target", "node", "library.lsc", "-o", "library.mjs"]);
    assert!(!build.status.success());
    assert!(stderr(&build).contains("an exported parameter of type `Bytes`"), "{}", stderr(&build));
}

#[test]
fn lsc_node_gaps_off_turns_the_warnings_off() {
    let dir = workspace("off");
    std::fs::write(dir.join("gapped.lsc"), gapped()).unwrap();
    for command in ["check", "run"] {
        let mut output = Command::new(lsc_test_compiler::path());
        output.current_dir(&dir).env("XDG_CACHE_HOME", dir.join("cache")).env("LSC_NODE_GAPS", "off");
        let output = output.args([command, "gapped.lsc"]).output().unwrap();
        assert!(output.status.success(), "{command}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{command}");
    }
    // The cached build of the quiet run is not the warned one's.
    let run = lsc(&dir, &["run", "gapped.lsc"]);
    assert_eq!(stderr(&run), format!("gapped.lsc:3:28: {GAP}\n"));
}
