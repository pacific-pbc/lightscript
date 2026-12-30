//! Execute the actual tester cleanup body against an observable Process
//! substitute. Only its signature is adapted: Process -> mut TestProcess,
//! and a log capability is added solely to record mock method calls.
//! The production statements and testTreeSettled predicate stay unchanged.
//! Live Darwin tests separately exercise real process trees and slots.

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let prefix = format!("fn {name}(");
    let start = source.find(&prefix).unwrap_or_else(|| panic!("production {name} function"));
    let tail = &source[start..];
    let signature = tail.find(":\n").expect("complete function signature") + 2;
    let mut end = signature;
    for line in tail[signature..].split_inclusive('\n') {
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        end += line.len();
    }
    assert!(end > signature, "{name} body must not be empty");
    &tail[..end]
}

fn fresh(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("lsc_test_contain_cleanup")
        .join(format!("{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const MOCK: &str = r#"
struct TestProcess:
  kill_mode: int
  wait_mode: int

  fn killTree[log](mut self, force: bool) -> null | IoError:
    log(f'killTree:${force}')
    if self.kill_mode == 1: return UnsupportedError(message: "uncontained")
    if self.kill_mode == 2: return InvalidError(message: "injected kill failure")
    null

  fn killGroup[log](mut self, force: bool):
    log(f'killGroup:${force}')

  fn waitTree[log](self, timeout_ms: int) waits -> null | IoError:
    log(f'waitTree:${timeout_ms}')
    if self.wait_mode == 1: return TimedOutError(message: "injected settlement timeout")
    if self.wait_mode == 2: return InvalidError(message: "injected settlement failure")
    null
"#;

#[test]
fn actual_test_kill_all_orders_tree_before_group_and_never_hides_a_real_kill_failure() {
    let production = include_str!("../compiler/lsc/tester.lsc");
    let body = function(production, "testKillAll");
    let signature_end = body.find(":\n").unwrap() + 2;
    let old_signature = &body[..signature_end];
    let adapted_signature = old_signature.replacen("fn testKillAll(", "fn testKillAll[log](", 1).replacen(
        "p: Process",
        "mut p: TestProcess",
        1,
    );
    assert!(adapted_signature.contains("fn testKillAll[log](mut p: TestProcess)"));
    let adapted = format!("{adapted_signature}{}", &body[signature_end..]);
    let settled = function(production, "testTreeSettled");
    let mut source = format!("{MOCK}\n{settled}\n{adapted}\nfn main[log]() waits -> int in 0..255:\n");
    let cases = [
        ("unsupported tree is the only early success", 1, 0, true, false),
        ("failed kill is false even when wait succeeds", 2, 0, false, true),
        ("failed kill still waits through timeout", 2, 1, false, true),
        ("successful kill and successful wait", 0, 0, true, true),
        ("successful kill but settlement timeout", 0, 1, false, true),
        ("successful kill but settlement IO failure", 0, 2, false, true),
    ];
    let mut expected = String::new();
    for (index, (name, kill, wait, answer, waited)) in cases.iter().enumerate() {
        source.push_str(&format!(
            "  log(\"case:{index}\")\n  mut process_{index} = TestProcess(kill_mode: {kill}, wait_mode: {wait})\n  result_{index} <= testKillAll(mut process_{index})\n  log(f'result:${{result_{index}}}')\n  if result_{index} != {answer}: return {}\n",
            index + 1
        ));
        expected.push_str(&format!("case:{index}\nkillTree:true\nkillGroup:true\n"));
        if *waited {
            expected.push_str("waitTree:5000\n");
        }
        expected.push_str(&format!("result:{answer}\n"));
        assert!(!name.is_empty());
    }
    source.push_str("  0\n");
    let output = compiled("actual-cleanup", &source);
    assert!(output.status.success(), "actual cleanup body: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "cases: {cases:?}");
}

#[test]
fn actual_unsettled_tree_reason_names_the_host_backend() {
    let production = include_str!("../compiler/lsc/tester.lsc");
    let reason = function(production, "unsettledTreeReason");
    let backend = function(production, "unsettledTreeReasonFor");
    let output = compiled(
        "actual-reason",
        &format!("{backend}\n{reason}\nfn main[log]():\n  log(unsettledTreeReason())\n"),
    );
    assert!(output.status.success(), "actual reason: {}", String::from_utf8_lossy(&output.stderr));
    let ending = if cfg!(target_os = "macos") {
        "its containment did not settle"
    } else {
        "its cgroup is left behind"
    };
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("a process the test started was still running 5 s after its kill; {ending}\n")
    );
}

fn compiled(name: &str, source: &str) -> std::process::Output {
    let dir = fresh(name);
    let input = dir.join("main.lsc");
    let binary = dir.join("main");
    std::fs::write(&input, source).unwrap();
    let built = cpu_limit::run(
        Command::new(lsc_test_compiler::path()).args(["build", "--dev"]).arg(&input).arg("-o").arg(&binary),
        std::time::Duration::from_secs(180),
    )
    .unwrap();
    assert!(
        built.status.success(),
        "build actual tester function fixture: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    cpu_limit::run(&mut Command::new(binary), std::time::Duration::from_secs(30)).unwrap()
}
