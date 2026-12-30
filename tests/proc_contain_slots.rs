//! Read-only dormant containment slot inspection, native and Node.
#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn fresh(name: &str, text: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "proc-contain-slots-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("main.lsc");
    std::fs::write(&path, text).unwrap();
    path
}

fn diagnostic(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn slot_inspection_is_a_zero_argument_proc_operation() {
    for (source, success) in [
        ("fn main[proc]():\n  slots: int | IoError = proc.containSlots()\n  _ = slots\n", true),
        ("fn main[proc?]():\n  slots: int | IoError | null = proc?.containSlots()\n  _ = slots\n", true),
        ("fn main():\n  _ = proc.containSlots()\n", false),
        ("fn main[proc]():\n  _ = proc.containSlots(1)\n", false),
    ] {
        let path = fresh("typing", source);
        let out =
            Command::new(lsc_test_compiler::path()).args(["check", "--no-fix"]).arg(path).output().unwrap();
        assert_eq!(out.status.success(), success, "{}", diagnostic(&out));
    }
}

#[test]
fn native_slot_inspection_links_with_only_the_proc_capability() {
    let path = fresh(
        "native-proc-only",
        r#"fn main[proc]() -> int in 0..255:
  slots = proc.containSlots()
  if slots is IoError: return 2
  if slots.bitAnd(528) != slots: return 3
  0
"#,
    );
    let out = Command::new(lsc_test_compiler::path()).arg("run").arg(path).output().unwrap();
    assert!(out.status.success(), "{}", diagnostic(&out));
    assert!(out.stdout.is_empty(), "{}", diagnostic(&out));
}

#[test]
fn native_slot_inspection_returns_only_the_dormant_mask_bits() {
    let path = fresh(
        "native",
        r#"fn main[proc, stdio]() waits -> int in 0..255:
  slots = proc.containSlots()
  if slots is IoError: return 2
  wrote <= stdio.output.write(f'${slots}\n'.bytes())
  if wrote is IoError: return 5
  if slots.bitAnd(528) != slots: return 3
  if env.platform != "darwin" and slots != 0: return 4
  0
"#,
    );
    let out = Command::new(lsc_test_compiler::path()).arg("run").arg(path).output().unwrap();
    assert!(out.status.success(), "{}", diagnostic(&out));
    let mask: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(mask & !528, 0);
}

const NARROWED_SLOTS: &str = r#"fn slots[proc]() -> int | IoError:
  proc.containSlots()

fn nestedSlots[proc]() -> int | IoError:
  slots[proc.only("/bin/true")]()

fn main[proc, stdio]() waits -> int in 0..255:
  root = slots()
  if root is IoError: return 2
  narrowed = slots[proc.only("/bin/false")]()
  if narrowed is IoError: return 3
  nested = nestedSlots[proc.only("/bin/false")]()
  if nested is IoError: return 4
  if root.bitAnd(528) != root: return 5
  if narrowed != root or nested != root: return 6
  wrote <= stdio.output.write(f'${root}\n${narrowed}\n${nested}\n'.bytes())
  if wrote is IoError: return 7
  0
"#;

#[test]
fn native_slot_inspection_accepts_narrowed_and_nested_proc_chains() {
    let path = fresh("native-narrowed", NARROWED_SLOTS);
    let out = Command::new(lsc_test_compiler::path()).arg("run").arg(path).output().unwrap();
    assert!(out.status.success(), "{}", diagnostic(&out));
    let masks: Vec<i32> =
        String::from_utf8_lossy(&out.stdout).lines().map(|line| line.parse().unwrap()).collect();
    assert_eq!(masks.len(), 3, "{}", diagnostic(&out));
    assert_eq!(masks[0] & !528, 0);
    assert_eq!(masks[1], masks[0]);
    assert_eq!(masks[2], masks[0]);
    if !cfg!(target_os = "macos") {
        assert_eq!(masks, vec![0, 0, 0]);
    }
}

#[test]
fn node_slot_inspection_accepts_narrowed_and_nested_proc_chains() {
    if !ci::node_available() {
        return;
    }
    let path = fresh("node-narrowed", NARROWED_SLOTS);
    let out =
        Command::new(lsc_test_compiler::path()).args(["run", "--target", "node"]).arg(path).output().unwrap();
    assert!(out.status.success(), "{}", diagnostic(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0\n0\n0\n");
}

#[test]
fn node_slot_inspection_is_zero_with_proc_chain_validation() {
    if !ci::node_available() {
        return;
    }
    let path = fresh(
        "node",
        r#"fn main[proc, stdio]() waits -> int in 0..255:
  slots = proc.containSlots()
  if slots is IoError: return 2
  wrote <= stdio.output.write(f'${slots}\n'.bytes())
  if wrote is IoError: return 5
  if slots != 0: return 3
  0
"#,
    );
    let out =
        Command::new(lsc_test_compiler::path()).args(["run", "--target", "node"]).arg(path).output().unwrap();
    assert!(out.status.success(), "{}", diagnostic(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "0");
}
