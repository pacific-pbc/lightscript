//! Batch gzip: on node, an integer conversion of a 32-bit value (`int(i)`)
//! is rendered as the number it is wherever its range fits a number, and
//! `b.get(i)` takes its index as it is, as `xs.get(i)` does: a byte loop
//! over `int32` or `uint32` offsets makes no bigint for each index. Native
//! and node print the same, out-of-range indexes and values past 2^32
//! included.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Stdio};

const PROGRAM: &str = "fn sum(data: Bytes, xs: List<int32>) -> int32:
  let total: int32 = 0
  let i: int32 = -2
  while i < 12:
    now total = total.add(int32(data.get(int(i)) ?: 7), wrap)
    now total = total.add(xs.get(int(i)) ?: 5, wrap)
    now i = i + 1
  total

fn far(data: Bytes, u: uint32) -> int:
  int(data.get(int(u)) ?: 9) + int(u) + 1

fn main[log]():
  _ <= log.out(sum(\"hello world\".bytes(), [1, 2, 3]))
  _ <= log.out(far(\"abc\".bytes(), 4294967295))
  _ <= log.out(far(\"abc\".bytes(), 2))
";

fn lsc(directory: &PathBuf, arguments: &[&str]) -> String {
    let output =
        Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap();
    assert!(output.status.success(), "{:?}: {}", arguments, String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_conversion_of_a_32_bit_index_is_a_number_on_node() {
    let directory =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("node-int-index-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("main.lsc"), PROGRAM).unwrap();
    let native = lsc(&directory, &["run", "main.lsc"]);
    assert_eq!(native, "1198\n4294967305\n102\n");
    let script = directory.join("main.mjs");
    lsc(&directory, &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()]);
    let js = std::fs::read_to_string(&script).unwrap();
    let body = |name: &str| {
        let start =
            js.find(&format!("function $f_{name}(")).unwrap_or_else(|| panic!("{name} in the script"));
        let end = js[start..].find("\n}\n").unwrap() + start;
        js[start..end].to_string()
    };
    let sum = body("sum");
    assert!(sum.contains("$bytesGet($v_data, $v_i)"), "{sum}");
    assert!(sum.contains("$listGet($v_xs, $v_i)"), "{sum}");
    assert!(!sum.contains("$BigInt"), "{sum}");
    assert!(!body("far").contains("$BigInt($v_u)"), "{}", body("far"));
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if found {
        let output = Command::new("node").arg(&script).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8(output.stdout).unwrap(), native);
    }
}
