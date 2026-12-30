//! The additive 18MENT API: one bool-or-case containment label, forwarded
//! through wrappers, with an inspectable, nullable, read-only backend name.
//! These tests need no cgroup or Mach privileges; runtime containment lives
//! in proc_contain.rs and runtime/tests/proc_contain.test.lsc.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn source(name: &str, text: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "proc-contain-api-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.lsc"));
    std::fs::write(&path, text).unwrap();
    path
}

fn check(name: &str, text: &str, target: Option<&str>) -> Output {
    let path = source(name, text);
    let mut command = Command::new(lsc_test_compiler::path());
    command.arg("check").arg("--no-fix");
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    command.arg(path);
    command.output().unwrap()
}

fn diagnostic(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn contain_is_a_public_forwardable_bool_or_case_type() {
    let output = check(
        "forward",
        r#"fn start[proc](contain: proc.Contain = false) waits -> Process | IoError:
  p <= proc.start("/bin/true", args: [], contain: contain)
  p
fn output[proc](contain: proc.Contain = false) waits -> ProcessOutput | IoError:
  result <= proc.output("/bin/true", args: [], timeout_ms: 1000, contain: contain)
  result
fn main[proc]() waits:
  modes: List<proc.Contain> = [false, true, .tracked]
  for mode in modes:
    p <= start(mode)
    if p is IoError: continue
    name: str | null = p.containKind
    maybe: Process | null = p
    optional: str | null = maybe?.containKind
    if name == optional: now p.close()
    result <= output(mode)
    if result is IoError: continue
"#,
        None,
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn optional_start_links_containment_without_other_hidden_grants_references() {
    let output = check(
        "optional_start",
        r#"fn main[proc?]() waits:
  p <= proc?.start("/bin/true", args: [], contain: .tracked)
  _ = p
"#,
        None,
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn contain_type_is_available_without_a_start_or_output_call() {
    let output = check(
        "type_only",
        r#"fn enabled(value: proc.Contain) -> bool:
  if value is bool: return value
  true
fn main():
  if enabled(.tracked): pass
"#,
        None,
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn contain_rejects_unrelated_cases_and_values_with_public_types() {
    for (operation, value) in [("start", ".strict"), ("start", "1"), ("output", ".strict"), ("output", "1")] {
        let deadline = if operation == "output" { ", timeout_ms: 1000" } else { "" };
        let program = format!(
            "fn main[proc]() waits:\n  result <= proc.{operation}(\"/bin/true\", args: []{deadline}, contain: {value})\n  if result is IoError: return\n"
        );
        let output = check("bad_contain", &program, None);
        assert!(!output.status.success());
        let text = diagnostic(&output);
        assert!(text.contains("proc.Contain"), "{operation} {value}: {text}");
        assert!(!text.contains("lsc-builtin::"), "{operation} {value}: {text}");
    }
}

#[test]
fn contain_kind_cannot_be_written() {
    let output = check(
        "read_only",
        r#"fn main[proc]() waits:
  p <= proc.start("/bin/true", args: [])
  if p is IoError: return
  now p.containKind = "cgroup"
  now p.close()
"#,
        None,
    );
    assert!(!output.status.success());
}

#[test]
fn node_refuses_tracked_and_computed_containment_at_the_user_call() {
    for (name, body) in [
        (
            "tracked_start",
            "p <= proc.start(\"/bin/true\", args: [], contain: .tracked)\n  if p is IoError: return\n  now p.close()",
        ),
        (
            "computed_start",
            "mode: proc.Contain = false\n  p <= proc.start(\"/bin/true\", args: [], contain: mode)\n  if p is IoError: return\n  now p.close()",
        ),
        (
            "tracked_output",
            "result <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, contain: .tracked)\n  if result is IoError: return",
        ),
        (
            "computed_output",
            "mode: proc.Contain = false\n  result <= proc.output(\"/bin/true\", args: [], timeout_ms: 1000, contain: mode)\n  if result is IoError: return",
        ),
    ] {
        let program = format!("fn main[proc]() waits:\n  {body}\n");
        let path = source(name, &program);
        let output = Command::new(lsc_test_compiler::path())
            .args(["build", "--target", "node", "--no-fix"])
            .arg(&path)
            .arg("-o")
            .arg(path.with_extension("js"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{name}: accepted containment on node");
        let text = diagnostic(&output);
        let operation = if name.ends_with("_output") { "output" } else { "start" };
        let refusal = format!("`proc.{operation}` with `contain:` is native only");
        assert!(text.contains(refusal.as_str()), "{name}: {text}");
        assert!(!text.contains("proc_output.lsc:"), "{name}: {text}");
        assert!(!text.contains("lsc-builtin::"), "{name}: {text}");
    }
}
