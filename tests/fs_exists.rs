//! `fs.exists(path) -> bool | IoError` (friction log, stdlib item 1;
//! docs/m11-files.md, "Whether a path exists"), native: `false` only for
//! `not found`, every other failure an `IoError`, a link at the path not
//! followed; and the compile errors for misusing it. tests/node_fs.rs runs
//! the same cases on node and compares them with native.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A per-test directory, removed when the test ends, even on failure.
struct Workspace(PathBuf);

impl std::ops::Deref for Workspace {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        // A directory the test made unsearchable must be searchable again
        // before it can be removed.
        let _ = std::fs::set_permissions(self.0.join("locked"), std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn workspace(name: &str) -> Workspace {
    let dir = std::env::temp_dir().join(format!("lsc-fs-exists-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Workspace(dir.canonicalize().unwrap())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Builds `source` (a dev build) in `dir` and runs it; returns stdout.
fn run(dir: &Path, source: &str) -> String {
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("program");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build: {}\n{source}", text(&out.stderr));
    let out = Command::new(&exe).env_clear().output().unwrap();
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    text(&out.stdout)
}

/// `lsc check` of `source`, which must fail; returns stderr.
fn check_fails(dir: &Path, source: &str) -> String {
    let src = dir.join("bad.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    assert!(!out.status.success(), "lsc check passed:\n{source}");
    text(&out.stderr)
}

const SHOW: &str = r#"
fn show[fs.read, log](label: str, path: str):
  found <= fs.exists(path)
  if found:
    | is IoError: print(label + ": " + found.message)
    | else: print(label + ": " + found.text())
"#;

/// Whether this process runs as root, which searches a mode-000 directory.
fn is_root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0")
}

/// `false` is decided by the failure's kind, `notFound` or `notDir`, never
/// by its message: the empty path's message is "the path is empty", and a
/// path under a file fails with ENOTDIR (S1-01).
#[test]
fn exists_is_false_only_for_not_found_and_does_not_follow_a_last_link() {
    let dir = workspace("kinds");
    std::fs::write(dir.join("file"), "x").unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::os::unix::fs::symlink(dir.join("file"), dir.join("link")).unwrap();
    std::os::unix::fs::symlink(dir.join("gone"), dir.join("dangling")).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(dir.join("sock")).unwrap();
    std::fs::create_dir(dir.join("locked")).unwrap();
    std::fs::write(dir.join("locked/inner"), "y").unwrap();
    std::fs::set_permissions(dir.join("locked"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let source = format!(
        r#"{SHOW}
fn main[fs, log]():
  d = "{d}"
  <= show("file", d + "/file")
  <= show("dir", d + "/sub")
  <= show("dir slash", d + "/sub/")
  <= show("link", d + "/link")
  <= show("dangling", d + "/dangling")
  <= show("socket", d + "/sock")
  <= show("missing", d + "/missing")
  <= show("under a file", d + "/file/inner")
  <= show("missing parent", d + "/missing/deeper")
  <= show("relative", "missing-here")
  <= show("locked", d + "/locked/inner")
  <= show("empty", "")
"#,
        d = dir.display()
    );
    let out = run(&dir, &source);
    let mut expected = vec![
        "file: true",
        "dir: true",
        "dir slash: true",
        "link: true",
        "dangling: true",
        "socket: true",
        "missing: false",
        "under a file: false",
        "missing parent: false",
        "relative: false",
        "locked: permission denied",
        "empty: false",
    ];
    if is_root() {
        // root searches the directory whatever its mode.
        expected[10] = "locked: true";
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), expected);
    drop(listener);
}

/// Under `fs.under`, a path outside is refused, missing or not, and a link
/// inside that points outside is reported without being followed. A path
/// missing inside, a missing parent too, is `false`, as with no narrowing:
/// its longest resolved prefix is inside (docs/m11-files.md, item 6, and
/// "Narrowing", item 3).
#[test]
fn exists_under_a_narrowing_never_reports_on_a_path_outside_it() {
    let dir = workspace("under");
    std::fs::create_dir(dir.join("jail")).unwrap();
    std::fs::write(dir.join("jail/in.txt"), "x").unwrap();
    std::fs::write(dir.join("secret"), "s").unwrap();
    std::os::unix::fs::symlink(dir.join("secret"), dir.join("jail/to-secret")).unwrap();
    std::os::unix::fs::symlink(dir.join("nothing"), dir.join("jail/to-nothing")).unwrap();
    std::os::unix::fs::symlink(&*dir, dir.join("jail/escape")).unwrap();
    let source = format!(
        r#"{SHOW}
fn probe[fs.read, log](d: str):
  <= show("inside", d + "/jail/in.txt")
  <= show("inside missing", d + "/jail/missing")
  <= show("link out", d + "/jail/to-secret")
  <= show("link out dangling", d + "/jail/to-nothing")
  <= show("outside", d + "/secret")
  <= show("outside missing", d + "/nothing")
  <= show("through a link", d + "/jail/escape/secret")
  <= show("dotdot", d + "/jail/../secret")
  <= show("missing parent", d + "/jail/missing/deeper")
  <= show("empty", "")

fn main[fs, log]():
  d = "{d}"
  <= probe[fs.read.under(d + "/jail"), log](d)
"#,
        d = dir.display()
    );
    let out = run(&dir, &source);
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            "inside: true",
            "inside missing: false",
            "link out: true",
            "link out dangling: true",
            "outside: permission denied",
            "outside missing: permission denied",
            "through a link: permission denied",
            "dotdot: permission denied",
            "missing parent: false",
            "empty: false",
        ]
    );
}

/// `!` passes the error up, `if found!:` reads the bool, and a spawned
/// `task fs.exists(p)` gives the same answer.
#[test]
fn exists_composes_with_bang_and_tasks() {
    let dir = workspace("compose");
    std::fs::write(dir.join("here"), "x").unwrap();
    let source = format!(
        r#"
fn present[fs.read](path: str) -> bool | IoError:
  found <= fs.exists(path)
  found!

fn main[fs, log, task]() -> null | IoError:
  d = "{d}"
  here <= present(d + "/here")
  if here!:
    print("here")
  gone <= present(d + "/gone")
  if not gone!:
    print("gone")
  t = task fs.exists(d + "/here")
  spawned <= t
  print(spawned!)
  null
"#,
        d = dir.display()
    );
    assert_eq!(run(&dir, &source), "here\ngone\ntrue\n");
}

#[test]
fn misusing_exists_says_what_to_write() {
    let dir = workspace("errors");
    let cases: &[(&str, &str)] = &[
        // Not waited.
        ("fn main[fs, log]():\n  if fs.exists(\"/tmp\"):\n    print(1)\n", "write `x <= fs.exists(...)`"),
        // The error not handled.
        (
            "fn main[fs, log]():\n  found <= fs.exists(\"/tmp\")\n  if found:\n    print(1)\n",
            "expected `bool`, found `IoError | bool`",
        ),
        // No `fs.read`.
        ("fn main[log]():\n  found <= fs.exists(\"/tmp\")\n  print(found)\n", "`fs.exists` needs `fs.read`"),
        // `fs.write` alone does not read.
        (
            "fn f[fs.write, log]():\n  found <= fs.exists(\"/tmp\")\n  print(found)\nfn main[fs, log](): <= f()\n",
            "`fs.exists` needs `fs.read`",
        ),
        (
            "fn main[fs, log]():\n  found <= fs.exists(\"/a\", \"/b\")\n",
            "`fs.exists` takes 1 arguments, found 2",
        ),
        ("fn main[fs, log]():\n  found <= fs.exists(1)\n", "expected `str`"),
    ];
    for (source, message) in cases {
        let stderr = check_fails(&dir, source);
        assert!(stderr.contains(message), "{message:?} not in:\n{stderr}\n{source}");
    }
    // Names from other languages point at `fs.exists`, or at `fs.info`.
    for name in ["existsSync", "fileExists", "pathExists", "isFile", "isDir", "isDirectory"] {
        let source = format!("fn main[fs, log]():\n  found <= fs.{name}(\"/tmp\")\n");
        let stderr = check_fails(&dir, &source);
        assert!(stderr.contains(&format!("unknown capability operation `fs.{name}`")), "{stderr}");
        assert!(stderr.contains("help: write `found <= fs.exists(path)`"), "{stderr}");
        assert!(stderr.contains("`lsc doc files`"), "{stderr}");
    }
    for name in ["stat", "lstat"] {
        let source = format!("fn main[fs, log]():\n  info <= fs.{name}(\"/tmp\")\n");
        let stderr = check_fails(&dir, &source);
        assert!(stderr.contains("help: write `info <= fs.info(path)`"), "{stderr}");
    }
    // Any other unknown `fs` operation still lists what `fs` has.
    let stderr = check_fails(&dir, "fn main[fs, log]():\n  x <= fs.nope(\"/tmp\")\n");
    assert!(stderr.contains("`fs.exists`") && stderr.contains("`fs.info`"), "{stderr}");
}

/// `lsc doc fs` is the files topic, which documents `fs.exists` and
/// `fs.info`.
#[test]
fn lsc_doc_fs_documents_exists_and_info() {
    let out = lsc(&["doc", "fs"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let page = text(&out.stdout);
    assert!(page.starts_with("## Files"), "{page}");
    for needle in ["fs.exists(path)", "fs.info(path)", "`bool \\| IoError`", "rootOwned", "not found"] {
        assert!(page.contains(needle), "{needle:?} not in `lsc doc fs`:\n{page}");
    }
    assert_eq!(text(&lsc(&["doc", "files"]).stdout), page);
}
