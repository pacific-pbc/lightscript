//! Context packs (docs/c0-catalog.md, "Context packs"): lib/catalog_server's
//! `fillPack`, `emptyPackRefusal` and `packJson`, and its signed cursors
//! ("Serve", item 3), exercised by the package's own test program in
//! lib/catalog_server/tests through the package-aware CLI.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The test package, copied out of lib/catalog_server and locked there
/// against the library, as tests/l1_json.rs does.
fn workspace(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("catalog-pack")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/catalog_server");
    let manifest = include_str!("../lib/catalog_server/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/catalog_server/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// What the cases print: each table's count, then the total.
const OUTPUT: &str = "budgets=10620 exact=1 rules=3 utf8=4 cursors=1139\n\
                      catalog_server cases passed: 11767\n";

/// Every table in lib/catalog_server/tests/main.lsc: three frames (none,
/// an echoed query, members after `budget`) by five candidate lists (none,
/// one, a fact too long for most budgets, non-ASCII text, twelve
/// candidates) by every budget from 0 to 700 and seven larger ones, the
/// largest int among them. Each budget below the least one that holds the
/// empty pack is refused, naming that least budget; each from it on gives a
/// pack whose `tokens` is ceil(UTF-8 bytes / 4) of its own JSON and within
/// the budget, with facts in rank order, then pointers, then the counts, no
/// fact after a fact that did not fit and nothing after a pointer that did
/// not fit. Then one pack byte for byte, the three order rules on lists
/// built for each, and a non-ASCII fact whose edge budget is set by its
/// bytes, not its characters. Then cursors: eight int and String
/// positions, the empty String and non-ASCII text among them, each opened
/// with its type; every one-character change to each cursor, another key and
/// another operation are `invalid_cursor`; other filters are
/// `cursor_mismatch`; a day later is `cursor_expired`; and a String position
/// of 673 bytes makes a cursor of 1,024 characters, the most, and 674 none.
#[test]
fn packs_within_budget_in_rank_order() {
    let directory = workspace("cases");
    assert_eq!(succeeded(invoke(&directory, &["run", "."])), OUTPUT);
}
