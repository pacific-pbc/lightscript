//! `==` or `!=` between a negative literal and a value whose range has no
//! negative number is an error (compiler/lsc2/typer_fixed_compare.lsc;
//! tests/help/position-never-*.lsc and never-negative-*.lsc pin its
//! messages). This test holds the comparisons it must leave alone: a value
//! whose type has no range, as a plain `int | null`, may be any `int`,
//! negative ones included; a literal inside a range is a real test; and a
//! literal that is not negative, above a declared range or below a computed
//! one, is never checked (the language lead, Nov 24 2026).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn workspace(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fixed-compare")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

#[test]
fn comparisons_the_type_leaves_open_check_clean() {
    let mut failures = Vec::new();
    for (name, source) in [
        (
            "plain-optional-negative",
            "fn balance(n: int) -> int | null:\n  if n == 0: return null\n  n\n\nfn main():\n  b = balance(-5)\n  if b == -5: print(\"owed\")\n  if b != -1: print(\"other\")\n",
        ),
        (
            "position-zero",
            "fn main():\n  s = \"a:b\"\n  i = s.indexOf(\"a\")\n  if i == 0: print(\"first\")\n  if i != 0: print(\"later\")\n",
        ),
        (
            // A literal above the range may be a test written for a wider one.
            "declared-above",
            "fn slot(n: int) -> int in 1..10 | null:\n  if n >= 1 and n <= 10: return n\n  null\n\nfn main():\n  if slot(3) == 11: print(\"eleven\")\n",
        ),
        (
            // An if-expression's union: a value that may be negative against
            // -1, and a literal that is not negative against a computed range
            // with no negative number.
            "if-expression",
            "fn pick(c: bool, n: int) -> int | null:\n  x = if c: n else: null\n  if x == -1: print(\"minus one\")\n  if n > 0:\n    y = if c: n else: null\n    if y == 0: print(\"zero\")\n  x\n\nfn main():\n  print(pick(true, -1) ?: 0)\n",
        ),
        (
            "position-null",
            "fn main():\n  s = \"ab\"\n  i = s.indexOf(\":\")\n  if i == null: print(\"none\")\n",
        ),
    ] {
        let dir = workspace(name, source);
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["check", "--dev", "main.lsc"])
            .output()
            .unwrap();
        if !out.status.success() {
            failures.push(format!(
                "{name}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
