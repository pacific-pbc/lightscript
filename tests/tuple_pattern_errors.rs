//! The errors around tuple patterns: a pattern narrower than the tuple is
//! a check error at its closure, and an error about a pattern parameter
//! names the pattern as written, never its hidden name.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What `lsc check main.lsc` says of `source`, and whether it passed.
fn check(name: &str, source: &str) -> (bool, String) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("tuple-pattern-errors")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["check", "main.lsc"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), said)
}

/// `((first, _))` on a 3-part tuple: the pattern takes 2 parts, so the
/// check refuses the closure on line 3, as `lsc fix`'s
/// `closure-tuple-parts` rule relies on, and the program never builds with
/// a part dropped.
#[test]
fn a_narrower_pattern_is_a_check_error_at_its_closure() {
    let (ok, said) = check(
        "narrower",
        "fn main():\n  ps = [(\"a\", 1, true)]\n  xs = ps.map(((first, _)) => first)\n  print(xs.length())\n",
    );
    assert!(!ok, "{said}");
    assert!(said.contains("main.lsc:3:"), "{said}");
    assert!(!said.contains("$arg"), "{said}");
}

/// A pattern closure nothing calls: the error names `(k, v)`, as written,
/// not the hidden `$arg<line>_<col>` the parser gives it.
#[test]
fn an_uninferred_pattern_parameter_is_named_as_written() {
    let (ok, said) = check("uninferred", "fn main[log]():\n  f = ((k, v)) => k\n  _ <= log.out(1)\n");
    assert!(!ok, "{said}");
    assert!(said.contains("cannot infer the type of closure parameter `(k, v)`"), "{said}");
    assert!(!said.contains("$arg"), "{said}");
}
