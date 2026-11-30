//! `fs.link(existing, new)` and `fs.clone(from, to)` (runtime/io.lsc,
//! `linkCall` and `fsClone` over `copyFileCall`; runtime/linux.lsc's
//! `lsc_sys_ficlone`).
//!
//! 1. `fs.link` gives the file a second name: both names have one inode,
//!    the link count is 2, and a write through one is read through the
//!    other. A link at `existing` is not followed: the new name is a
//!    second name of the link itself.
//! 2. Its refusals: something at `new` is `exists`, a missing `existing`
//!    is `notFound`, and under `fs.write.under(dir)` a path outside `dir`
//!    is `sandbox`, with nothing made.
//! 3. `fs.clone` clones where `cp --reflink=always` (Linux) or `cp -c`
//!    (macOS) clones the same file in the same folder, giving a file of its
//!    own (another inode) with the same bytes and mode, and is
//!    `unsupported`, leaving nothing at `to`, where cp can't (ext4, tmpfs):
//!    cp is the ground truth, so a FICLONE that never clones fails the
//!    test. It never copies. Something at `to` is `exists`, a missing
//!    `from` is `notFound`, and under `fs.read.under` and `fs.write.under`
//!    a `from` or a `to` outside the folder is `sandbox`, with nothing made.
//! 4. On node both are `unsupported`, with nothing made, and each error
//!    names the path native's does: `new` for fs.link, `to` for fs.clone.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs-link-clone")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory.canonicalize().unwrap()
}

/// Its arguments are the folder, then triples of an operation (`link`,
/// `clone`, `link-path` and `clone-path`, which also print the path an error
/// names, `link-under` and `clone-under`, under `fs.write.under` and
/// `fs.read.under` of the folder, or `clone-split`, under `fs.read.under`
/// of the folder's `r` and `fs.write.under` of its `w`) and two paths; each
/// line is `ok` or `error <kind>`, and for a `-path` operation a space and
/// the error's path (`-` for none) follow.
const PROGRAM: &str = concat!(
    r#"
fn shown(r: null | IoError) -> str:
  if r is IoError: return "error " + kindOf(r)
  "ok"

// The path an error names, or "-".
fn pathOf(r: null | IoError) -> str:
  if r is IoError: return r.path ?: "-"
  "-"

fn linkUnder[fs.write](a: str, b: str) -> null | IoError:
  return fs.link(a, b).await

fn cloneUnder[fs.read, fs.write](a: str, b: str) -> null | IoError:
  return fs.clone(a, b).await

fn cloneSplit[fs.read, fs.write](a: str, b: str) -> null | IoError:
  return fs.clone(a, b).await

fn main[fs, args, log]() -> null | IoError:
  all = args.list()
  dir = all.get(0) ?: return null
  let at = 1
  while at.add(2, saturate) < all.length():
    op = all.get(at) ?: ""
    a = all.get(at.add(1, saturate)) ?: ""
    b = all.get(at.add(2, saturate)) ?: ""
    now at = at.add(3, saturate)
    let got: null | IoError = null
    if op == "link" or op == "link-path":
      now got = fs.link(a, b).await
    elif op == "clone" or op == "clone-path":
      now got = fs.clone(a, b).await
    elif op == "link-under":
      now got = linkUnder[fs.write.under(dir)](a, b).await
    elif op == "clone-split":
      now got = cloneSplit[fs.read.under(dir + "/r"), fs.write.under(dir + "/w")](a, b).await
    else:
      now got = cloneUnder[fs.read.under(dir), fs.write.under(dir)](a, b).await
    _ <= log.out(if op.endsWith("-path"): shown(got) + " " + pathOf(got) else: shown(got))
  null
"#,
    kind_of!()
);

fn program(root: &Path) -> PathBuf {
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let exe = root.join("program");
    succeeded(invoke(root, &["build", "main.lsc", "-o", exe.to_str().unwrap()]));
    exe
}

fn run(exe: &Path, root: &Path, triples: &[(&str, &Path, &Path)]) -> Vec<String> {
    let mut command = Command::new(exe);
    command.arg(root);
    for (op, a, b) in triples {
        command.arg(op).arg(a).arg(b);
    }
    succeeded(command.output().unwrap()).lines().map(str::to_string).collect()
}

#[test]
fn link_gives_the_file_a_second_name_and_follows_no_link() {
    let root = scratch("link");
    let exe = program(&root);
    let (a, b) = (root.join("a"), root.join("b"));
    std::fs::write(&a, "one").unwrap();
    let real = root.join("real");
    std::fs::write(&real, "real").unwrap();
    let sym = root.join("sym");
    std::os::unix::fs::symlink(&real, &sym).unwrap();
    let sym_link = root.join("sym2");
    assert_eq!(run(&exe, &root, &[("link", &a, &b), ("link", &sym, &sym_link)]), ["ok", "ok"]);
    let (ma, mb) = (std::fs::metadata(&a).unwrap(), std::fs::metadata(&b).unwrap());
    assert_eq!((ma.ino(), ma.dev()), (mb.ino(), mb.dev()), "one inode");
    assert_eq!(ma.nlink(), 2);
    std::fs::write(&b, "two").unwrap();
    assert_eq!(
        std::fs::read_to_string(&a).unwrap(),
        "two",
        "a write through one name is read through the other"
    );
    // The link itself got the second name, not the file it names.
    let (s1, s2) = (std::fs::symlink_metadata(&sym).unwrap(), std::fs::symlink_metadata(&sym_link).unwrap());
    assert!(s2.file_type().is_symlink(), "the new name is a symbolic link");
    assert_eq!(s1.ino(), s2.ino());
    assert_eq!(std::fs::metadata(&real).unwrap().nlink(), 1, "the file the link names got no name");
}

#[test]
fn link_refuses_an_existing_name_a_missing_file_and_a_path_outside_the_narrowing() {
    let root = scratch("link-refused");
    let exe = program(&root);
    let inside = root.join("inside");
    std::fs::create_dir(&inside).unwrap();
    let outside = scratch("link-outside");
    let (a, b) = (inside.join("a"), inside.join("b"));
    std::fs::write(&a, "one").unwrap();
    std::fs::write(&b, "there").unwrap();
    let missing = inside.join("missing");
    let made = inside.join("made");
    let out_name = outside.join("o");
    std::fs::write(outside.join("x"), "x").unwrap();
    let lines = run(
        &exe,
        &inside,
        &[
            ("link", &a, &b),
            ("link", &missing, &made),
            ("link-under", &a, &out_name),
            ("link-under", &outside.join("x"), &inside.join("in")),
            ("link-under", &a, &inside.join("fine")),
        ],
    );
    assert_eq!(lines, ["error exists", "error notFound", "error sandbox", "error sandbox", "ok"]);
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "there", "the existing name is left as it was");
    assert!(!made.exists() && !out_name.exists() && !inside.join("in").exists(), "nothing made");
    assert_eq!(std::fs::metadata(inside.join("fine")).unwrap().ino(), std::fs::metadata(&a).unwrap().ino());
}

/// Whether cp clones `from` to `to` here: `cp --reflink=always` on Linux,
/// `cp -c` on macOS, which never copies instead. The probe is removed.
fn cp_clones(from: &Path, to: &Path) -> bool {
    let flag = if cfg!(target_os = "macos") { "-c" } else { "--reflink=always" };
    let cloned =
        Command::new("cp").arg(flag).arg(from).arg(to).stderr(Stdio::null()).status().unwrap().success();
    let _ = std::fs::remove_file(to);
    cloned
}

#[test]
fn clone_clones_where_cp_does_and_is_unsupported_where_it_cannot() {
    let root = scratch("clone");
    let exe = program(&root);
    let a = root.join("a");
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&a, &bytes).unwrap();
    std::fs::set_permissions(&a, std::os::unix::fs::PermissionsExt::from_mode(0o750)).unwrap();
    let expect_clone = cp_clones(&a, &root.join("probe"));
    let (b, there, missing) = (root.join("b"), root.join("there"), root.join("missing"));
    std::fs::write(&there, "there").unwrap();
    let lines =
        run(&exe, &root, &[("clone", &a, &b), ("clone", &a, &there), ("clone", &missing, &root.join("m"))]);
    assert_eq!(lines[1..], ["error exists", "error notFound"], "{lines:?}");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "there");
    assert!(!root.join("m").exists());
    if expect_clone {
        assert_eq!(lines[0], "ok", "cp clones here, fs.clone did not");
        assert_eq!(std::fs::read(&b).unwrap(), bytes, "the clone has the same bytes");
        let (ma, mb) = (std::fs::metadata(&a).unwrap(), std::fs::metadata(&b).unwrap());
        assert_ne!(ma.ino(), mb.ino(), "a clone is a file of its own");
        assert_eq!(mb.mode() & 0o777, 0o750, "with the source's mode");
        std::fs::write(&b, "changed").unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), bytes, "changing the clone leaves the source");
    } else {
        assert_eq!(lines[0], "error unsupported", "cp can't clone here, fs.clone did something else");
        assert!(!b.exists(), "an unsupported clone leaves nothing at `to`");
    }
}

#[test]
fn clone_refuses_a_path_outside_the_narrowing() {
    let root = scratch("clone-under");
    let exe = program(&root);
    let inside = root.join("inside");
    std::fs::create_dir(&inside).unwrap();
    let outside = scratch("clone-outside");
    let (a, x) = (inside.join("a"), outside.join("x"));
    std::fs::write(&a, "inside").unwrap();
    std::fs::write(&x, "outside").unwrap();
    let (made_in, made_out) = (inside.join("from-outside"), outside.join("from-inside"));
    let lines = run(&exe, &inside, &[("clone-under", &x, &made_in), ("clone-under", &a, &made_out)]);
    assert_eq!(lines, ["error sandbox", "error sandbox"]);
    assert!(!made_in.exists() && !made_out.exists(), "nothing made");
}

/// fs.read narrowed to one folder and fs.write to another: a clone from the
/// read folder into the write folder passes both checks (`ok` where cp
/// clones, else `unsupported`), and one from the write folder into the read
/// folder is `sandbox`, with nothing made. So the read and the write
/// capabilities reach the runtime in their own places.
#[test]
fn clone_checks_from_against_read_and_to_against_write() {
    let root = scratch("clone-split");
    let exe = program(&root);
    let (r, w) = (root.join("r"), root.join("w"));
    std::fs::create_dir(&r).unwrap();
    std::fs::create_dir(&w).unwrap();
    let (in_r, in_w) = (r.join("a"), w.join("b"));
    std::fs::write(&in_r, "read side").unwrap();
    std::fs::write(&in_w, "write side").unwrap();
    let expect_clone = cp_clones(&in_r, &w.join("probe"));
    let (to_w, to_r) = (w.join("from-r"), r.join("from-w"));
    let lines = run(&exe, &root, &[("clone-split", &in_r, &to_w), ("clone-split", &in_w, &to_r)]);
    let first = if expect_clone { "ok" } else { "error unsupported" };
    assert_eq!(lines, [first, "error sandbox"], "read and write checked in their own places");
    assert_eq!(to_w.exists(), expect_clone);
    assert!(!to_r.exists(), "nothing made in the read folder");
}

#[test]
fn on_node_both_are_unsupported_and_make_nothing() {
    if !node_available() {
        return;
    }
    let root = scratch("node");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let a = root.join("a");
    std::fs::write(&a, "one").unwrap();
    let (b, c) = (root.join("b"), root.join("c"));
    let out = succeeded(
        Command::new("node")
            .arg(&script)
            .arg(&root)
            .args(["link-path", a.to_str().unwrap(), b.to_str().unwrap()])
            .args(["clone-path", a.to_str().unwrap(), c.to_str().unwrap()])
            .output()
            .unwrap(),
    );
    let want = [format!("error unsupported {}", b.display()), format!("error unsupported {}", c.display())];
    assert_eq!(out.lines().collect::<Vec<_>>(), want, "each error names native's path");
    assert!(!b.exists() && !c.exists());
}
