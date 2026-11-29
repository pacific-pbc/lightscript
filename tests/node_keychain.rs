//! S2-05 on `--target node`: the node target has no keychain, and does not
//! fake one (C7), so `lsc build --target node` refuses a program that
//! names `keychain`, before any code, with the same help line on every
//! host; `lsc check --target node` refuses it as the build does, and a native `lsc check` passes it.
//! tests/keychain.rs runs the keychain natively. Nothing here runs node.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::{Command, Output};

const REFUSAL: &str = "`keychain` needs native macOS: the node target has no keychain";

/// Every refusal these builds take runs the old scans too and fails where
/// they differ from the fast ones (`LSC_REFUSAL_SCANS=verify`).
fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).env("LSC_REFUSAL_SCANS", "verify").args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A program that calls the keychain is refused at its first call, and one
/// that only lists the capability at the function that lists it, both as a
/// program and as a library; no module is written.
#[test]
fn the_node_target_refuses_the_keychain() {
    let dir = std::env::temp_dir().join(format!("lsc-node-keychain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let calls = "fn token[keychain](account: str) -> Bytes | null | IoError:\n  \
                 secret <= keychain.get(\"myapp\", account)\n  \
                 secret\n\n\
                 pub fn main[keychain]() -> null | IoError:\n  \
                 t <= token(\"pat\")\n  \
                 print(t!)\n  \
                 null\n";
    let names = "fn later[keychain]():\n  pass\n\npub fn main(): pass\n";
    for (name, source, at) in [("calls", calls, "main.lsc:2:"), ("names", names, "main.lsc:1:")] {
        let src = dir.join("main.lsc");
        std::fs::write(&src, source).unwrap();
        let src = src.to_str().unwrap();
        let js = dir.join(format!("{name}.mjs"));
        for args in [
            vec!["build", "--dev", "--target", "node", "--main", src, "-o", js.to_str().unwrap()],
            vec!["build", "--dev", "--target", "node", src, "-o", js.to_str().unwrap()],
        ] {
            let out = lsc(&args);
            let stderr = text(&out.stderr);
            assert!(!out.status.success(), "{name}: {args:?} passed");
            assert!(stderr.contains(at) && stderr.contains(REFUSAL), "{name}: {args:?}: {stderr}");
            assert!(stderr.contains("help: no other target has a keychain"), "{name}: {stderr}");
            assert!(!js.exists(), "{name}: {args:?} wrote {}", js.display());
        }
        // A native `lsc check` passes the program; a check for node refuses it at the same place,
        // as it refuses each construct a node build refuses.
        let out = lsc(&["check", "--dev", src]);
        assert!(out.status.success(), "{name}: native check: {}", text(&out.stderr));
        let out = lsc(&["check", "--dev", "--target", "node", src]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: check --target node passed");
        assert!(stderr.contains(at) && stderr.contains(REFUSAL), "{name}: check --target node: {stderr}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
