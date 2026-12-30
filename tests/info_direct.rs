//! fs.info's three-call lstat (runtime/io.lsc, `infoDirect`): an
//! unnarrowed `fs` asking for a path with no link before its last name,
//! without `follow:`, opens it with O_PATH in one openat2 that refuses a
//! link before the last name (a link at the last name is opened itself)
//! and states that descriptor; any other path goes the slow route
//! it always took (`authorized`, then `parentOf` and fstatat). These pin
//! that both routes give a program the same answer: each case is asked
//! through the whole `fs` and through `fs.read.under(dir)`, which always
//! takes the slow route, and both must equal Rust's `symlink_metadata`
//! (lstat) of the path, its trailing slashes cut, as the slow route cuts
//! them (`filePath`), or both give the same error. The cases are a plain
//! file by its absolute path and by a relative one, `..` in the middle, a
//! link in the middle of the path and at its leaf, a link to a directory
//! with a trailing slash, a FIFO (stated, never opened for reading), a
//! directory, a last name of `.` and of `..`, a missing name and a path of
//! 256 bytes or more (the slow route alone). Each is asked for the plain
//! fields (`lsc_fs_info`) and for the identity ones (`lsc_fs_info_ns`).
//!
//! `a_narrowed_fs_still_refuses_what_lies_outside` asks paths that leave the narrowing (by `..`, by an
//! absolute path, through a link to a folder outside): the whole `fs` states each, and the narrowed one
//! refuses each as main did. Were the three-call lstat taken for a narrowed `fs`, the refused ones would be
//! stated. A link at the leaf that leads outside, and a dangling link, are stated as the link on both
//! routes, as on main.
//!
//! `in_a_deep_folder_only_a_path_with_no_link_is_stated` tells the routes
//! apart by what each can do: from a current directory past the path
//! limit the slow route refuses every relative path, and the three-call
//! lstat states one. So there a path through a linked folder must still
//! give the slow route's error, and every narrowed call too: a fast path
//! taken for a link before the last name, or for a narrowed `fs`, would
//! state it instead. A link at the last name, a dangling one included, is
//! stated as the link itself (O_PATH with O_NOFOLLOW opens it), which is
//! the lstat the slow route gives; the target is never followed.
//!
//! `a_relative_path_past_the_path_limit_is_stated` tests the first of the places the routes part
//! (runtime/io.lsc, `infoDirect`, lists the other two), as fs.readText's one-call open parts from its slow route
//! (tests/read_text_direct.rs): a relative path whose current directory
//! and name together pass 4,096 bytes, which the slow route refuses as it
//! joins them, is stated whole, as Rust states it, and is still refused
//! through a narrowing.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const PROGRAM: &str = r#"fn plain[fs.read](path: str) -> str:
  got <= fs.info(path)
  if got is IoError: "error: " + got.message else: got.kind + " " + got.mode.text() + " " + got.mine.text() + " " + got.size.text()

fn identity[fs.read](path: str) -> str:
  got <= fs.info(path)
  if got is IoError:
    "error: " + got.message
  else:
    got.kind + " " + got.size.text() + " " + got.inode.text() + " " + got.uid.text() + " " + got.links.text()

fn main[fs, log, args]() -> null | IoError:
  list = args.list()
  dir = list.get(0) ?: "."
  let i = 1
  while i < list.length():
    path = list.get(i) ?: ""
    whole <= plain[fs.read](path)
    narrowed <= plain[fs.read.under(dir)](path)
    whole_id <= identity[fs.read](path)
    narrowed_id <= identity[fs.read.under(dir)](path)
    log(path + " | " + whole + " | " + narrowed + " | " + whole_id + " | " + narrowed_id)
    now i = i + 1
  null
"#;

fn build(base: &Path) -> PathBuf {
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(base)
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    exe
}

fn kind(meta: &std::fs::Metadata) -> &'static str {
    let t = meta.file_type();
    if t.is_symlink() {
        "link"
    } else if t.is_dir() {
        "dir"
    } else if t.is_file() {
        "file"
    } else {
        use std::os::unix::fs::FileTypeExt;
        if t.is_socket() {
            "socket"
        } else if t.is_fifo() {
            "pipe"
        } else {
            "other"
        }
    }
}

/// Rust's answer for `path` asked from `cwd`, in the program's two forms,
/// or None where lstat fails.
fn expected(cwd: &Path, path: &str, euid: u32) -> Option<(String, String)> {
    let trimmed = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    let full = if trimmed.starts_with('/') { PathBuf::from(trimmed) } else { cwd.join(trimmed) };
    let meta = std::fs::symlink_metadata(&full).ok()?;
    let plain = format!("{} {} {} {}", kind(&meta), meta.mode() & 0o7777, meta.uid() == euid, meta.len());
    let identity = format!("{} {} {} {} {}", kind(&meta), meta.len(), meta.ino(), meta.uid(), meta.nlink());
    Some((plain, identity))
}

fn euid() -> u32 {
    let out = Command::new("id").current_dir("/").arg("-u").output().unwrap();
    text(&out.stdout).trim().parse().unwrap()
}

#[test]
fn each_case_is_stated_alike_on_either_route() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("info_direct-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let exe = build(&base);
    let dir = base.join("tree");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("plain.txt"), "plain text\n").unwrap();
    std::fs::write(dir.join("sub/x.txt"), "under a link\n").unwrap();
    symlink("sub", dir.join("lnkdir")).unwrap();
    symlink("plain.txt", dir.join("leaf.txt")).unwrap();
    symlink("gone", dir.join("dangling")).unwrap();
    let made = Command::new("mkfifo").current_dir("/").arg(dir.join("fifo")).status().unwrap();
    assert!(made.success(), "mkfifo");
    // A name whose path from the tree is 256 bytes or more: the slow route
    // alone (`infoDirect` takes paths under 256 bytes).
    let long_dir = std::iter::repeat_n('d', 200).collect::<String>();
    let long_name = std::iter::repeat_n('n', 80).collect::<String>();
    std::fs::create_dir_all(dir.join(&long_dir)).unwrap();
    std::fs::write(dir.join(&long_dir).join(&long_name), "long\n").unwrap();

    let d = dir.to_str().unwrap();
    let cases = [
        format!("{d}/plain.txt"),
        "plain.txt".to_string(),
        "./sub/../plain.txt".to_string(),
        "sub/x.txt".to_string(),
        format!("{d}/lnkdir/x.txt"),
        "lnkdir/x.txt".to_string(),
        format!("{d}/leaf.txt"),
        format!("{d}/dangling"),
        "lnkdir/".to_string(),
        "sub/".to_string(),
        format!("{d}/fifo"),
        format!("{d}/sub"),
        "sub/.".to_string(),
        "sub/..".to_string(),
        ".".to_string(),
        format!("{d}/missing.txt"),
        "plain.txt/x".to_string(),
        format!("{long_dir}/{long_name}"),
    ];
    let out = Command::new(&exe).current_dir(&dir).arg(d).args(&cases).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), cases.len(), "\nwhole output:\n{stdout}");
    let euid = euid();
    for (case, line) in cases.iter().zip(&lines) {
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 5, "{line}");
        assert_eq!(parts[0], case.as_str(), "{line}");
        // The whole `fs` and the narrowed one (the slow route) agree.
        assert_eq!(parts[1], parts[2], "plain fields part between the routes: {line}");
        assert_eq!(parts[3], parts[4], "identity fields part between the routes: {line}");
        match expected(&dir, case, euid) {
            Some((plain, identity)) => {
                assert_eq!(parts[1], plain, "{line}");
                assert_eq!(parts[3], identity, "{line}");
            }
            None => {
                assert!(parts[1].starts_with("error: "), "{line}");
                assert!(parts[3].starts_with("error: "), "{line}");
            }
        }
    }
    // The cases whose answer the slow route spells (`filePath`): a link to
    // a directory asked with a trailing slash is the link, and `sub/..` is
    // the tree itself.
    let by_case = |c: &str| lines[cases.iter().position(|x| x == c).unwrap()];
    assert!(by_case("lnkdir/").split(" | ").nth(1).unwrap().starts_with("link "), "{stdout}");
    assert!(by_case(&format!("{d}/fifo")).split(" | ").nth(1).unwrap().starts_with("pipe "), "{stdout}");
    assert!(by_case(&format!("{d}/missing.txt")).contains("error: not found"), "{stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A current directory nested deep enough that it, a "/" and a short
/// relative name pass 4,096 bytes: the slow route refuses the joined path
/// (runtime/io.lsc, `resolveFrom`), and main gave an error for the whole
/// `fs` too; the three-call lstat states it from the current directory, as
/// Rust's lstat does. Through a narrowing it is still refused.
#[test]
fn a_relative_path_past_the_path_limit_is_stated() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("info_direct_deep-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let exe = build(&base);
    // A name of 110 bytes: with the current directory's 4,000 or more, past
    // 4,096 (and a current directory over 4,095 bytes fails getcwd on the
    // slow route, an error too).
    let file = format!("{}.txt", std::iter::repeat_n('f', 106).collect::<String>());
    let out = in_deep_folder(&base, || {
        std::fs::write(&file, "deep file\n").unwrap();
        Command::new(&exe).arg("/nowhere").arg(&file).output()
    });
    let out = out.unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let parts: Vec<&str> = stdout.trim_end().split(" | ").collect();
    assert_eq!(parts.len(), 5, "{stdout}");
    assert_eq!(parts[0], file, "{stdout}");
    assert!(parts[1].starts_with("file ") && parts[1].ends_with(" true 10"), "{stdout}");
    assert!(parts[2].starts_with("error: "), "{stdout}");
    assert!(parts[3].starts_with("file 10 "), "{stdout}");
    assert!(parts[4].starts_with("error: "), "{stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// The program's line for each path, split into its five fields.
fn fields(stdout: &str) -> Vec<Vec<String>> {
    stdout.lines().map(|l| l.split(" | ").map(str::to_string).collect()).collect()
}

#[test]
fn a_narrowed_fs_still_refuses_what_lies_outside() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("info_direct_out-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let exe = build(&base);
    let dir = base.join("tree");
    let outside = base.join("outside");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("o.txt"), "outside\n").unwrap();
    symlink(&outside, dir.join("lnkout")).unwrap();
    symlink(outside.join("o.txt"), dir.join("leafout")).unwrap();
    symlink(base.join("gone"), dir.join("dangout")).unwrap();
    let d = dir.to_str().unwrap();
    let o = outside.to_str().unwrap();
    let cases = [
        "../outside/o.txt".to_string(),
        "sub/../../outside/o.txt".to_string(),
        format!("{o}/o.txt"),
        o.to_string(),
        "lnkout/o.txt".to_string(),
        format!("{d}/lnkout/o.txt"),
        "lnkout/.".to_string(),
    ];
    let out = Command::new(&exe).current_dir(&dir).arg(d).args(&cases).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let got = fields(&stdout);
    assert_eq!(got.len(), cases.len(), "\nwhole output:\n{stdout}");
    let euid = euid();
    for (case, f) in cases.iter().zip(&got) {
        assert_eq!(&f[0], case, "{stdout}");
        let (plain, identity) = expected(&dir, case, euid).unwrap_or_else(|| panic!("{case} should exist"));
        assert_eq!(f[1], plain, "the whole fs states it: {stdout}");
        assert_eq!(f[3], identity, "the whole fs states it: {stdout}");
        assert_eq!(f[2], "error: permission denied", "the narrowing refuses it: {stdout}");
        assert_eq!(f[4], "error: permission denied", "the narrowing refuses it: {stdout}");
    }
    // Links inside the narrowing that lead outside: the link itself is
    // stated through the narrowing (an lstat does not follow it), as on
    // main; a link at the leaf is never followed by either route.
    let leaf = ["leafout", "dangout"];
    let out = Command::new(&exe).current_dir(&dir).arg(d).args(leaf).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    for f in fields(&stdout) {
        assert!(f[1].starts_with("link "), "{stdout}");
        assert_eq!(f[1], f[2], "{stdout}");
        assert_eq!(f[3], f[4], "{stdout}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// Makes and enters a current directory over 4,000 bytes long, one
/// 200-byte name at a time from `base` (no call is given a path past the
/// limit), and runs `body` there; the process goes back to where it was
/// when `body` ends, even by a panic, and one test at a time moves it. This
/// test's own process moves, as no shell's `cd` nor `Command::current_dir`
/// reaches a directory whose whole path is past the limit; every other path
/// these tests use is absolute, and every program they start outside `body` is given its
/// own current directory.
fn in_deep_folder<T>(base: &Path, body: impl FnOnce() -> T) -> T {
    // One test at a time moves the process, where the tests share one.
    static MOVED: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _held = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let name = std::iter::repeat_n('q', 200).collect::<String>();
    let depth = (4000 - base.to_str().unwrap().len()) / (name.len() + 1) + 1;
    struct Back(PathBuf);
    impl Drop for Back {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }
    let _back = Back(std::env::current_dir().unwrap());
    std::env::set_current_dir(base).unwrap();
    for _ in 0..depth {
        std::fs::create_dir(&name).unwrap();
        std::env::set_current_dir(&name).unwrap();
    }
    body()
}

#[test]
fn in_a_deep_folder_only_a_path_with_no_link_is_stated() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("info_direct_links-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let exe = build(&base);
    // Names of 100 bytes or more, so each relative path, joined to the
    // current directory's 4,000 or more, passes 4,096.
    let long = |c: char| std::iter::repeat_n(c, 100).collect::<String>();
    let (plain, folder, linked, leaf, dangling) = (long('p'), long('d'), long('l'), long('f'), long('g'));
    let out = in_deep_folder(&base, || {
        std::fs::write(&plain, "plain\n").unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(format!("{folder}/x"), "x\n").unwrap();
        symlink(&folder, &linked).unwrap();
        symlink(&plain, &leaf).unwrap();
        symlink("gone", &dangling).unwrap();
        Command::new(&exe)
            .arg(".")
            .args([
                plain.clone(),
                format!("{folder}/x"),
                format!("{linked}/x"),
                leaf.clone(),
                dangling.clone(),
            ])
            .output()
    });
    let out = out.unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let got = fields(&stdout);
    assert_eq!(got.len(), 5, "\nwhole output:\n{stdout}");
    // No link on the path: stated by the three-call lstat.
    assert!(got[0][1].starts_with("file ") && got[0][1].ends_with(" true 6"), "{stdout}");
    assert!(got[0][3].starts_with("file 6 "), "{stdout}");
    assert!(got[1][1].starts_with("file ") && got[1][1].ends_with(" true 2"), "{stdout}");
    // A linked folder before the last name: the slow route, whose joined
    // path is past the limit.
    assert!(got[2][1].starts_with("error: "), "a linked folder took the three-call lstat: {stdout}");
    assert!(got[2][3].starts_with("error: "), "a linked folder took the three-call lstat: {stdout}");
    // A link at the last name, to a file or dangling: the link itself, its
    // target never followed (a file's would say "file"); a link's size is
    // its text's length.
    for (i, size) in [(3, 100), (4, 4)] {
        assert!(got[i][1].starts_with("link ") && got[i][1].ends_with(&format!(" true {size}")), "{stdout}");
        assert!(got[i][3].starts_with(&format!("link {size} ")), "{stdout}");
    }
    // Every narrowed call takes the slow route: the narrowing's own path,
    // the current directory, does not resolve, so it refuses every call.
    for f in &got {
        assert!(f[2].starts_with("error: "), "a narrowed call took the three-call lstat: {stdout}");
        assert!(f[4].starts_with("error: "), "a narrowed call took the three-call lstat: {stdout}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}
