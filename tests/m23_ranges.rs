//! M23 byte-length refinements: fixtures precede the implementation.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

#[test]
fn refinement_conversions_resolve_local_and_imported_aliases() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m23-refinement-modules");
    std::fs::create_dir_all(directory.join("labels")).unwrap();
    std::fs::write(
        directory.join("labels/types.lsc"),
        "pub type Title = str in 1..3\npub fn check(value: str) -> Title | null: value.to(Title)\n",
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"),
        "import labels\nfn main[log]():\n  print(\"ok\".to(labels.Title) ?: \"bad\")\n  print(labels.check(\"yes\") ?: \"bad\")\n").unwrap();
    let run = || {
        Command::new(lsc_test_compiler::path())
            .current_dir(&directory)
            .args(["run", "--dev", "main.lsc"])
            .output()
            .unwrap()
    };
    let output = run();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\nyes\n");
    let formatted = Command::new(lsc_test_compiler::path())
        .current_dir(&directory)
        .args(["fmt", "--write", "main.lsc"])
        .output()
        .unwrap();
    assert!(formatted.status.success(), "{}", String::from_utf8_lossy(&formatted.stderr));
    assert_eq!(run().stdout, output.stdout);
}
