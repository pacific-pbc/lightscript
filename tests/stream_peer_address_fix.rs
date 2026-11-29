//! A new built-in peerAddress must not silently take an older own function's
//! method calls. The error names the repair that lsc fix actually writes.
#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn fresh() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "peer-address-fix-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

#[test]
fn own_and_imported_peer_address_help_and_fix_agree() {
    // Custom labels and defaults belonged to the own function too, not the
    // new getter. The plain call must preserve them rather than select TCP.
    for (params, args, plain) in
        [("", "", "peerAddress(s)"), (", fallback: int = 7", "fallback: 9", "peerAddress(s, fallback: 9)")]
    {
        for imported in [false, true] {
            let dir = fresh();
            let own = format!("fn peerAddress(s: Stream{params}) -> int:\n  7\n");
            let declaration = if imported {
                std::fs::create_dir_all(dir.join("m")).unwrap();
                std::fs::write(dir.join("m/m.lsc"), format!("pub {own}")).unwrap();
                "import m.{peerAddress}\n".to_owned()
            } else {
                own
            };
            let source = format!(
                "{declaration}\nfn main[stdio]():\n  s = stdio.input\n  n: int = s.peerAddress({args})\n"
            );
            let src = dir.join("main.lsc");
            std::fs::write(&src, source).unwrap();
            let before = lsc(&["check", "--dev", src.to_str().unwrap()]);
            let said = String::from_utf8_lossy(&before.stderr);
            assert!(!before.status.success(), "own peerAddress unexpectedly compiled");
            assert!(said.contains("not your function `peerAddress`"), "{said}");
            assert!(said.contains("`lsc fix` writes it so"), "{said}");
            assert!(!said.contains("`lsc migrate` writes it so"), "{said}");
            let fix = lsc(&["fix", src.to_str().unwrap()]);
            let said =
                format!("{}{}", String::from_utf8_lossy(&fix.stdout), String::from_utf8_lossy(&fix.stderr));
            assert!(fix.status.success(), "lsc fix failed: {said}");
            assert!(said.contains("own-peer-address"), "{said}");
            let fixed = std::fs::read_to_string(&src).unwrap();
            assert!(fixed.contains(plain), "{fixed}");
            assert!(!fixed.contains(".peerAddress("), "{fixed}");
            let after = lsc(&["check", "--dev", src.to_str().unwrap()]);
            assert!(
                after.status.success(),
                "fixed program fails: {}",
                String::from_utf8_lossy(&after.stderr)
            );
            let again = lsc(&["fix", src.to_str().unwrap()]);
            assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
            assert_eq!(std::fs::read_to_string(&src).unwrap(), fixed);
        }
    }
}
