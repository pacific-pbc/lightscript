#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

#[test]
fn interpolation_resolves_imported_references_and_calls() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m23-interpolation-modules");
    std::fs::create_dir_all(directory.join("labels")).unwrap();
    std::fs::write(directory.join("labels/types.lsc"),
        "pub struct Label impl Text:\n  value: str\n  fn text(self) -> str: f'label:${self.value}'\n\npub fn label(value: str) -> Label: Label(value: value)\n").unwrap();
    std::fs::write(directory.join("main.lsc"),
        "import labels\nfn main[log](): print(f'${labels.label(\"ok\")} ${labels.Label(value: \"direct\")}')\n").unwrap();
    let output = Command::new(lsc_test_compiler::path())
        .current_dir(&directory)
        .args(["run", "--dev", "main.lsc"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "label:ok label:direct\n");
}

#[test]
fn fix_rewrites_calls_inside_interpolation() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m23-interpolation-fix");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("main.lsc");
    std::fs::write(&path,
        "fn read_text() -> str: \"ok\"\nfn main[log]():\n  print(f'${read_text()}')\n  print(f'${\"12345678\".bytes().u64_be(0) ?: uint64(0)}')\n  print(f'${[1].map(x -> x).get(0) ?: 0}')\n").unwrap();
    let output =
        Command::new(lsc_test_compiler::path()).args(["fix", path.to_str().unwrap()]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let fixed = std::fs::read_to_string(path).unwrap();
    assert!(fixed.contains("${readText()}"), "{fixed}");
    assert!(fixed.contains(".u64Be(0)"), "{fixed}");
    assert!(fixed.contains("x => x"), "{fixed}");
}
