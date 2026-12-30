//! Executable examples of the documented M4 limits and their workarounds,
//! checked and built by the lsc under test.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[cfg(target_os = "linux")]
mod cpu_limit;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// `source` written to a file of its own in this process's scratch
/// folder, named for `name`, and that folder.
fn source_file(name: &str, source: &str) -> (PathBuf, PathBuf) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m4-limits");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}-{}-{n}.lsc", std::process::id()));
    std::fs::write(&file, source).unwrap();
    (dir, file)
}

/// `lsc check --dev` of `source`.
fn check(source: &str) -> Output {
    let (dir, file) = source_file("check", source);
    Command::new(lsc_test_compiler::path())
        .args(["check", "--dev", file.to_str().unwrap()])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` passes `lsc check --dev`.
fn checks(source: &str) {
    let output = check(source);
    assert!(output.status.success(), "{}\n{source}", String::from_utf8_lossy(&output.stderr));
}

/// `lsc check --dev` refuses `source` with `expected` (the Rust lsc's
/// library gave the message alone; lsc renders it with its place).
fn rejects(source: &str, expected: &str) {
    let output = check(source);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "source must be rejected: {source}");
    assert!(stderr.contains(expected), "{stderr}; expected {expected}");
}

/// `source` built as a dev program (`print` works only there) with a
/// `--memory` budget of `memory`, by the lsc under test.
fn build(name: &str, source: &str, memory: &str) -> PathBuf {
    let (dir, file) = source_file(name, source);
    let exe = file.with_extension("");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", memory, file.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "lsc build {name}: {}", String::from_utf8_lossy(&built.stderr));
    exe
}

fn prints(name: &str, source: &str, expected: &str) {
    let output = run(name, source, "4096");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

/// `source`, built with a budget of `memory`, run.
fn run(name: &str, source: &str, memory: &str) -> Output {
    Command::new(build(name, source, memory)).output().unwrap()
}

/// The Rust lsc's library built this program without the CLI's check of
/// the budget against the build machine's memory, and the test spliced a
/// stand-in for `lsc_sys_mmap` into its LLVM IR that refused any mapping
/// of 1 TiB or more, so a regression could not pre-fault an enormous
/// mapping. lsc makes no LLVM IR; a mapping of 2^63 bytes is past any
/// address space, so a runtime that mapped before it validated would get
/// ENOMEM with no page touched, and the exact stderr below still fails it.
#[test]
#[ignore = "lsc2 gap: `lsc build --memory` refuses a budget over the build machine's physical memory \
            (compiler/lsc/driver.lsc, `budgetRefusal`), so no build reaches the runtime's own check"]
fn runtime_rejects_a_budget_larger_than_physical_memory_before_mapping() {
    let output = run("physical-memory", "fn main[log](): print(123)\n", &i64::MAX.to_string());
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "user code ran before budget validation");
    assert_eq!(output.stderr, b"lsc: memory budget exceeds physical memory\n");
}

/// The Rust lsc's library let the test splice into the program's LLVM IR a
/// `main` that set RLIMIT_AS after the C library's loader started, and on
/// macOS a getrlimit stand-in (macOS refuses a small RLIMIT_AS, since dyld
/// reserves more address space than physical RAM). An lsc program on
/// Linux links no C library and has no loader, so the limit is set before
/// it starts; macOS has no such route, so the test is Linux only.
#[cfg(target_os = "linux")]
#[test]
fn runtime_rejects_a_budget_larger_than_the_address_space_limit() {
    let exe = build("address-space-limit", "fn main[log](): print(123)\n", "64_mib");
    let mut command = Command::new(exe);
    cpu_limit::limit_address_space(&mut command, 33554432);
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "user code ran before budget validation");
    assert_eq!(output.stderr, b"lsc: memory budget exceeds RLIMIT_AS\n");
}

#[cfg(unix)]
#[test]
fn budget_exhaustion_preserves_buffered_lines_through_a_pipe() {
    use std::os::unix::process::ExitStatusExt;

    // A literal allocates nothing (L2.4), so the last line makes a
    // 131-byte string at run time, which a 128-byte budget cannot hold.
    let source = format!(
        "fn main[log]():\n  print(11)\n  print(22)\n  print(33)\n  print((\"a\" + \"{}\").trim())\n",
        " ".repeat(130)
    );
    let output = run("flush-before-kill", &source, "128");
    assert_eq!(output.status.signal(), Some(9));
    assert_eq!(output.stdout, b"11\n22\n33\n");
}

#[test]
#[ignore = "lsc2 gap: the budget pins the Rust lsc's layout; lsc2's program needs 176 bytes"]
fn immutable_string_concatenation_reserves_only_the_aligned_result_length() {
    for (name, expression) in [
        ("exact-string", "print(left + right)"),
        (
            "exact-checked-string",
            "joined = left.tryConcat(right)\n  if joined is str: print(joined) else: print(0)",
        ),
    ] {
        // A literal allocates nothing (L2.4), so each operand is made at run
        // time, exactly sized, by a `+` of two literals.
        let source = format!(
            "fn main[log]():\n  left = \"abcdefghijklmno\" + \"p\"\n  right = \"!\" + \"\"\n  {expression}\n"
        );
        // Three 40-byte headers plus 16, 8, and 24 aligned data bytes fit exactly.
        // Doubling the left capacity to 32 bytes would exhaust this budget.
        let output = run(name, &source, "168");
        assert!(output.status.success(), "{name}: {:?}", output.status);
        assert_eq!(output.stdout, b"abcdefghijklmnop!\n", "{name}");
    }
}

#[test]
#[ignore = "lsc2 gap: the budget pins the Rust lsc's layout; lsc2's program needs 144 bytes"]
fn list_push_keeps_geometric_capacity_growth() {
    let source = r#"
fn main[log]():
  mut xs = [1, 2]
  now xs.push(3)
  now xs.push(4)
  for value in xs:
    print(value)
"#;
    // The original 56-byte buffer and doubled 72-byte buffer fit exactly.
    // Exact growth would require another allocation for the fourth element.
    let output = run("geometric-list", source, "128");
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(output.stdout, b"1\n2\n3\n4\n");
}

/// Friction log, Compiler 8 (Nov 4 2026): a list field of a `mut self`
/// changes in place, as a `mut` local does; it was "a changing method
/// requires a `mut` binding". A list's `insert`, whose index needs a proof
/// about a binding, still takes a local.
#[test]
fn struct_list_fields_change_in_place() {
    for (operation, expected) in [("pop()", "1\n"), ("push(3)", "3\n"), ("tryPush(3)", "3\n")] {
        prints(
            "field-in-place",
            &format!(
                "struct Basket:\n  items: List<int>\n  fn change(mut self):\n    \
                 now self.items.{operation}\n\
                 fn main[log]():\n  mut b = Basket(items: [1, 2])\n  now b.change()\n  print(b.items.length())\n"
            ),
            expected,
        );
    }
    rejects(
        "struct Basket:\n  items: List<int>\n  fn change(mut self):\n    now self.items.insert(0, 3)\n\
         fn main():\n  mut b = Basket(items: [1, 2])\n  now b.change()\n",
        "`insert` changes a binding, not a field",
    );
}

#[test]
fn struct_list_fields_can_be_replaced_after_mutating_a_local() {
    prints(
        "replace-field",
        r#"
struct Basket:
  items: List<int>
  fn removeLast(mut self):
    mut items = self.items
    now items.pop()
    now self.items = items
fn main[log]():
  mut b = Basket(items: [10, 20])
  saved = b
  now b.removeLast()
  print(b.items.length())
  print(saved.items.length())
  for item in b.items:
    print(item)
  for item in saved.items:
    print(item)
"#,
        "1\n2\n10\n10\n20\n",
    );
}

#[test]
fn struct_list_fields_allow_proven_indexing_and_calls_need_a_local() {
    prints(
        "index-field",
        r#"
struct Basket:
  items: List<int>
fn main[log]():
  b = Basket(items: [10])
  i = 0
  if i < b.items.length():
    print(b.items[i])
"#,
        "10\n",
    );
    rejects(
        r#"
struct Basket:
  items: List<int>
fn itemsOf(b: Basket) -> List<int>:
  b.items
fn main[log]():
  b = Basket(items: [10])
  i = 0
  if i < itemsOf(b).length():
    print(itemsOf(b)[i])
"#,
        "cannot prove that the list index is in bounds",
    );
}

#[test]
fn local_copies_of_struct_list_fields_allow_proven_indexing() {
    prints(
        "index-local",
        r#"
struct Basket:
  items: List<int>
fn main[log]():
  b = Basket(items: [10])
  items = b.items
  i = 0
  if i < items.length():
    print(items[i])
"#,
        "10\n",
    );
}

#[test]
fn reassigning_the_same_index_value_requires_a_fresh_proof() {
    let prefix = "fn main[log]():\n  xs = [10]\n  let i = 0\n  if i < xs.length():\n    now i = 0\n";
    rejects(&format!("{prefix}    print(xs[i])\n"), "cannot prove that `xs[i]` is in bounds");
    checks(&format!("{prefix}    if i < xs.length(): print(xs[i])\n"));
}

#[test]
fn a_constant_index_proof_does_not_extend_to_a_named_index() {
    let prefix = "fn main[log]():\n  xs = [10]\n  let k = 0\n  if xs.length() > 0:\n";
    rejects(&format!("{prefix}    print(xs[k])\n"), "cannot prove that `xs[k]` is in bounds");
    checks(&format!("{prefix}    print(xs[0])\n"));
}

#[test]
fn unrelated_writes_preserve_index_facts() {
    checks(
        r#"
fn main[log]():
  xs = [10]
  i = 0
  let other = 0
  if i < xs.length():
    now other = 1
    print(xs[i])
"#,
    );
}
