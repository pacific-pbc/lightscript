//! File replacement and line-ending guarantees of `lsc fmt --write`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct SourceFile {
    directory: PathBuf,
    path: PathBuf,
}

impl SourceFile {
    fn new(name: &str, source: &str) -> Self {
        let directory =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-cli-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("source.lsc");
        std::fs::write(&path, source).unwrap();
        Self { directory, path }
    }

    fn format(&self, mode: &str) -> Output {
        let mut command = Command::new(lsc_test_compiler::path());
        command.arg("fmt");
        if !mode.is_empty() {
            command.arg(mode);
        }
        command.arg(&self.path).output().unwrap()
    }
}

impl Drop for SourceFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[cfg(unix)]
#[test]
fn write_preserves_the_original_file_mode() {
    use std::os::unix::fs::PermissionsExt;

    let source = "fn main[log](){print(1)}\n";
    let file = SourceFile::new("permissions", source);
    std::fs::set_permissions(&file.path, std::fs::Permissions::from_mode(0o751)).unwrap();
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::fs::read_to_string(&file.path).unwrap(), "fn main[log]():\n  print(1)\n");
    assert_eq!(std::fs::metadata(&file.path).unwrap().permissions().mode() & 0o7777, 0o751);
    assert_eq!(std::fs::read_dir(&file.directory).unwrap().count(), 1);
}

#[test]
fn write_check_and_stdout_preserve_crlf() {
    let source = "fn main[log](){\r\nprint(1)\r\n}\r\n";
    let formatted = b"fn main[log]():\r\n  print(1)\r\n";
    let file = SourceFile::new("crlf", source);
    let output = file.format("");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, formatted);
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::fs::read(&file.path).unwrap(), formatted);
    assert!(file.format("--check").status.success());
}

/// `--write` checks the file's syntax tree, not the program it belongs to
/// (friction log, toolchain 12): a file with a type error is formatted, as
/// `--check` and plain `lsc fmt` take it, and a file that does not parse is
/// left as it was.
#[test]
fn write_formats_a_file_that_does_not_type_check_and_refuses_one_that_does_not_parse() {
    let file = SourceFile::new("type-error", "fn main[log](){print(missing)}\n");
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::fs::read_to_string(&file.path).unwrap(), "fn main[log]():\n  print(missing)\n");
    let source = "fn main[log](){print(1)\n";
    let file = SourceFile::new("parse-error", source);
    let output = file.format("--write");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains(": error: "));
    assert_eq!(std::fs::read(&file.path).unwrap(), source.as_bytes());
    assert_eq!(std::fs::read_dir(&file.directory).unwrap().count(), 1);
}

#[test]
fn write_preserves_bubble_before_await_and_the_program_still_compiles() {
    let source = include_str!("programs/m17-await-bubbled-task.lsc");
    let file = SourceFile::new("bubble-before-await", source);
    let output = file.format("");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, source.as_bytes());
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let formatted = std::fs::read_to_string(&file.path).unwrap();
    assert_eq!(formatted, source);

    let executable = file.directory.join("program");
    let build = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&file.path)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&executable).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(run.stdout, b"42\nfailed\n");
}

/// A directory of `files` under the test's temporary directory, removed
/// first if a run left it.
fn directory(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    for (file, text) in files {
        let path = directory.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    directory
}

fn fmt(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(lsc_test_compiler::path()).arg("fmt").args(args).output().unwrap()
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A library has no `fn main`. `--write` checks its syntax tree before and
/// after, and writes it. Before, it failed with "no
/// `fn main()` found".
#[test]
fn write_formats_a_library_file() {
    let file = SourceFile::new("library", "pub fn answer( )->int{\n42}\n");
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read(&file.path), "pub fn answer() -> int:\n  42\n");
    assert_eq!(std::fs::read_dir(&file.directory).unwrap().count(), 1);
    // The check is the file's own (friction log, toolchain 12): a library
    // with a type error is formatted as `--check` sees it, and one that does
    // not parse is refused and left as it was.
    let typed = SourceFile::new("typed-library", "pub fn answer( )->int{\nmissing}\n");
    let output = typed.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read(&typed.path), "pub fn answer() -> int:\n  missing\n");
    let source = "pub fn answer( )->int{\n42\n";
    let bad = SourceFile::new("bad-library", source);
    let output = bad.format("--write");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains(": error: "));
    assert_eq!(read(&bad.path), source);
}

/// One file of a module that its directory forms, whose types are in
/// another file there: it is formatted on its own, and only it is written.
/// Before, it failed with "unknown type `Point`".
#[test]
fn write_formats_one_file_of_a_module_directory() {
    let types = "pub struct Point:\n  x: int in 0..100\n  y: int in 0..100\n";
    let other = "pub fn twice( p:Point )->int{\n2*p.x}\n";
    let dir = directory(
        "module",
        &[
            ("geometry/types.lsc", types),
            ("geometry/sum.lsc", "pub fn sum( p:Point )->int{\np.x+p.y}\n"),
            ("geometry/twice.lsc", other),
        ],
    );
    let output = fmt(&["--write".as_ref(), dir.join("geometry/sum.lsc").as_os_str()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read(&dir.join("geometry/sum.lsc")), "pub fn sum(p: Point) -> int:\n  p.x + p.y\n");
    assert_eq!(read(&dir.join("geometry/types.lsc")), types);
    assert_eq!(read(&dir.join("geometry/twice.lsc")), other, "a file not named is not written");
    // The whole directory, a library module with no `fn main`, is written too.
    let output = fmt(&["--write".as_ref(), dir.join("geometry").as_os_str()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read(&dir.join("geometry/twice.lsc")), "pub fn twice(p: Point) -> int:\n  2 * p.x\n");
    // An error in another file of the module does not stop it (friction
    // log, toolchain 12): that file is not read.
    let bad = "pub fn wrong( p:Point )->int{\np.z}\n";
    std::fs::write(dir.join("geometry/bad.lsc"), bad).unwrap();
    std::fs::write(dir.join("geometry/sum.lsc"), "pub fn sum( p:Point )->int{\np.x+p.y}\n").unwrap();
    let output = fmt(&["--write".as_ref(), dir.join("geometry/sum.lsc").as_os_str()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read(&dir.join("geometry/sum.lsc")), "pub fn sum(p: Point) -> int:\n  p.x + p.y\n");
    assert_eq!(read(&dir.join("geometry/bad.lsc")), bad);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file of a package, whose directory holds package.lsc, and which
/// imports a module of its own package: it is formatted on its own, and
/// only it is written.
#[test]
fn write_formats_one_file_of_a_package_with_imports() {
    let manifest =
        "Package(\n  name: \"pacific/geometry\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let shapes = "pub struct Point:\n  x: int in 0..100\n  y: int in 0..100\n";
    let dir = directory(
        "package",
        &[
            ("geometry/package.lsc", manifest),
            ("geometry/shapes/point.lsc", shapes),
            ("geometry/types.lsc", "pub type Total = int\n"),
            ("geometry/sum.lsc", "import shapes\n\npub fn sum( p:shapes.Point )->Total{\np.x+p.y}\n"),
        ],
    );
    let output = fmt(&["--write".as_ref(), dir.join("geometry/sum.lsc").as_os_str()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        read(&dir.join("geometry/sum.lsc")),
        "import shapes\n\npub fn sum(p: shapes.Point) -> Total:\n  p.x + p.y\n"
    );
    assert_eq!(read(&dir.join("geometry/shapes/point.lsc")), shapes);
    assert_eq!(read(&dir.join("geometry/package.lsc")), manifest);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A plain `"..."` containing `${` (such as literal shell parameter expansion)
/// is a compile error, not a safe formatter rewrite: `lsc fmt`, `lsc fmt
/// --check`, and `lsc fmt --write` must refuse it and leave the file bytes
/// untouched rather than turning it into an `f'...'` or altering bytes inside
/// `${...}`.
#[test]
fn write_refuses_plain_string_dollar_brace_without_rewriting_to_f_string() {
    let source = "fn main():\n  a = \"case \\\"${ORIGIN#https://}\\\" in x\"\n  b = \"x ${ORIGIN#https://} y\"\n  c = \"x ${T}op y\"\n  print(a + b + c)\n";
    let file = SourceFile::new("plain-dollar-brace", source);
    for mode in ["", "--check", "--write"] {
        let output = file.format(mode);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "mode `{mode}` should refuse");
        assert!(err.contains("a plain `\"...\"` does not interpolate"), "mode `{mode}`: {err}");
        assert!(!err.contains("lsc fmt --write"), "mode `{mode}`: {err}");
        assert_eq!(std::fs::read(&file.path).unwrap(), source.as_bytes(), "mode `{mode}`");
        assert_eq!(std::fs::read_dir(&file.directory).unwrap().count(), 1, "mode `{mode}`");
    }

    let escaped = "fn main():\n  a = \"case \\\"\\${ORIGIN#https://}\\\" in x\"\n  b = \"x \\${ORIGIN#https://} y\"\n  c = \"x \\${T}op y\"\n  print(a + b + c)\n";
    let file = SourceFile::new("escaped-dollar-brace", escaped);
    let output = file.format("--write");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::fs::read(&file.path).unwrap(), escaped.as_bytes());
    assert!(file.format("--check").status.success());
}

/// Real `f'...'` strings containing comments (`#`, `//`, `###`, `'''`, `#!`)
/// inside `${...}` must be refused rather than having `lsc fmt --write`
/// rewrite `${a#b}` to `${a  #b}` while the syntax-tree check discards the
/// comment.
#[test]
fn write_refuses_comments_inside_f_string_interpolations() {
    for (name, source) in [
        ("hash-comment", "fn main():\n  a = \"x\"\n  print(f'${a#b}')\n"),
        ("slash-comment", "fn main():\n  x = 10\n  print(f'${x // 2}')\n"),
        ("block-comment-after-code", "fn main():\n  a = \"x\"\n  print(f'${a ### b ###}')\n"),
        ("docstring-comment", "fn main():\n  print(f'${'''doc'''}')\n"),
        ("shebang-comment", "fn main():\n  a = \"x\"\n  print(f'${a#!b}')\n"),
    ] {
        let file = SourceFile::new(name, source);
        for mode in ["", "--check", "--write"] {
            let output = file.format(mode);
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success(), "{name} mode `{mode}` should refuse");
            assert!(err.contains("comments are not allowed inside `${...}`"), "{name} mode `{mode}`: {err}");
            assert_eq!(std::fs::read(&file.path).unwrap(), source.as_bytes(), "{name} mode `{mode}`");
            assert_eq!(std::fs::read_dir(&file.directory).unwrap().count(), 1, "{name} mode `{mode}`");
        }
    }
}
