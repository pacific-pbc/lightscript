//! On node, a range loop's
//! name whose checked range fits a JS `number` is a `number` local, as
//! js_int_locals.lsc keeps a `let` counter stepped by one, so
//! `for i in xs.indices():` reads `xs[i]` with no bigint and no
//! `$Number(i)`. A name that a closure in the body reads stays in its
//! type's representation, since the closure reads each capture by its
//! declared type, and the program still prints the same.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// The JS that `lsc build --target node --main` writes for `text`.
fn node_build(name: &str, text: &str) -> String {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("range-loops-node")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("main.lsc");
    std::fs::write(&source, text).unwrap();
    let out = directory.join("main.mjs");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "node", "--main"])
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{name}: does not build: {}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::read_to_string(&out).unwrap()
}

/// The line that binds the loop name `i`.
fn binding(js: &str) -> String {
    js.lines().find(|l| l.trim_start().starts_with("let $v_i = ")).unwrap_or("").trim().to_string()
}

#[test]
fn a_range_loop_name_is_a_number_on_node() {
    let js = node_build(
        "indices",
        "fn sum(xs: List<int>) -> int:\n  let total = 0\n  for i in xs.indices():\n    now total = total.add(xs[i], saturate)\n  total\n\nfn main[log]():\n  _ <= log.out(sum([1, 2, 3]).text())\n",
    );
    let line = binding(&js);
    assert!(line.starts_with("let $v_i = $t") && !line.contains("BigInt"), "the loop name: {line:?}");
    assert!(js.contains("$v_xs[$v_i]"), "`xs[i]` reads the number as it is");
    let js = node_build(
        "until",
        "fn count(n: int in 0..1000) -> int:\n  let total = 0\n  for i in 0.until(n):\n    now total = total.add(i, saturate)\n  total\n\nfn main[log]():\n  _ <= log.out(count(5).text())\n",
    );
    let line = binding(&js);
    assert!(line.starts_with("let $v_i = $t") && !line.contains("BigInt"), "the loop name: {line:?}");
}

#[test]
fn a_range_loop_name_a_closure_reads_keeps_its_type() {
    let js = node_build(
        "closure",
        "fn main[log]():\n  mut fs: List<int> = []\n  for i in 0.until(3):\n    f = => i\n    now fs.push(f())\n  _ <= log.out(fs.length().text())\n",
    );
    let line = binding(&js);
    assert!(line.contains("$BigInt("), "a closure reads `i` by its type: {line:?}");
}
