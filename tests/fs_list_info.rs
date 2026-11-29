//! `fs.listInfo` is one call to the I/O threads (the friction log's
//! Runtime 3): compiler/lsc2/carried/fs_listing.lsc reads the hidden `fs.listStats`, which
//! lists a directory and lstats each name in it, natively
//! (`lsc_fs_list_stats`) and on node (`$fsOpListStats`). Its entries must
//! be what `fs.list` and an `fs.info` of each path give, field for field,
//! for every kind of entry, a name that is not UTF-8 included, and for a
//! directory large enough to grow the reply many times.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[path = "support/socket_link.rs"]
mod socket_link;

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
        .join("fs-list-info")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

const PROGRAM: &str = concat!(
    r#"
fn shown(i: FileInfo) -> str:
  i.kind + " " + i.mode.text() + " " + i.mine.text() + " " + i.size.text() + " " + i.modified.text() + " " + i.device.text() + " " + i.inode.text() + " " + i.rootOwned.text() + " " + i.modifiedNs.text()

fn main[fs.read, args, log]() -> null | IoError:
  for dir in args.list():
    entries <= fs.listInfo(dir)
    if entries is IoError:
      _ <= log.out(dir + ": " + kindOf(entries) + ": " + entries.message)
      continue
    names <= fs.list(dir)
    if names is IoError: return names
    let differ = 0
    if entries.length() != names.length():
      _ <= log.out(dir + ": " + entries.length().text() + " entries, " + names.length().text() + " names")
      now differ = differ + 1
    let i = 0
    for e in entries:
      if e.name != (names.get(i) ?: ""):
        _ <= log.out(dir + ": entry " + i.text() + " is " + e.name)
        now differ = differ + 1
      info <= fs.info(e.path)
      if info is IoError: return info
      if shown(e.info) != shown(info):
        _ <= log.out(e.name + ": listInfo " + shown(e.info) + ", info " + shown(info))
        now differ = differ + 1
      now i = i + 1
    _ <= log.out(dir + ": " + entries.length().text() + " entries, " + differ.text() + " differ")
  null
"#,
    kind_of!()
);

/// A socket at `dir`/sock, bound through a short symbolic link to `dir`
/// (in TMPDIR where the bind fits, else /tmp: tests/support/socket_link.rs;
/// a macOS CI host refuses /tmp), which goes once the socket is bound: a socket's path must be
/// shorter than `SUN_LEN`, 104 bytes on macOS, and a checkout's
/// `CARGO_TARGET_TMPDIR` can be longer (a scratch clone).
fn bind_socket(dir: &Path) -> std::os::unix::net::UnixListener {
    let link = socket_link::short_link(&format!("lsc-fs-list-info-{}", std::process::id()), "sock");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(dir, &link).unwrap();
    let bound = std::os::unix::net::UnixListener::bind(link.join("sock"));
    std::fs::remove_file(&link).unwrap();
    bound.unwrap()
}

/// A directory with each kind of entry: files of several modes and sizes,
/// a directory, links to a file, to a directory and to nothing, a socket
/// and a FIFO.
fn varied(root: &Path) -> usize {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join("varied");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for (name, mode, size) in
        [("a.txt", 0o644, 5), ("secret", 0o600, 0), ("tool", 0o4755, 1000), ("ro", 0o444, 3)]
    {
        let path = dir.join(name);
        std::fs::write(&path, "x".repeat(size)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    std::os::unix::fs::symlink("a.txt", dir.join("link")).unwrap();
    std::os::unix::fs::symlink("sub", dir.join("dirlink")).unwrap();
    std::os::unix::fs::symlink("nowhere", dir.join("dangling")).unwrap();
    let _socket = bind_socket(&dir);
    let mut count = 9;
    if Command::new("mkfifo").arg(dir.join("fifo")).status().is_ok_and(|s| s.success()) {
        count += 1;
    }
    count
}

#[test]
fn list_info_is_list_and_info() {
    let root = scratch("cases");
    let kinds = varied(&root);
    let many = root.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for n in 0..3000 {
        std::fs::write(many.join(format!("file-with-a-longer-name-{n:05}.txt")), "m").unwrap();
    }
    // A name that is not UTF-8 (Linux allows one; macOS refuses it) fails
    // the listing with an `InvalidDataError`, as it fails `fs.list`.
    #[allow(unused_mut)]
    let mut dirs = vec!["varied", "many"];
    #[allow(unused_mut)]
    let mut want = format!("varied: {kinds} entries, 0 differ\nmany: 3000 entries, 0 differ\n");
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        std::fs::create_dir_all(root.join("bad")).unwrap();
        std::fs::write(root.join("bad/fine.txt"), "f").unwrap();
        std::fs::write(root.join("bad").join(std::ffi::OsStr::from_bytes(b"bad\xffname")), "b").unwrap();
        dirs.push("bad");
        want.push_str("bad: invalidData: a name is not UTF-8\n");
        // On node each maximal subpart of a bad sequence (each byte, in
        // this test's run of 0xff) took U+FFFD's 3 bytes in
        // `fs.listStats`'s reply. A long such name, sorted last, once ran
        // past the reply's end, and its cut-off entry read as one more
        // name, the directory's own, where native gave the error. Now
        // both fail before any reply.
        std::fs::create_dir_all(root.join("long-bad")).unwrap();
        std::fs::write(root.join("long-bad/fine.txt"), "f").unwrap();
        std::fs::write(root.join("long-bad").join(std::ffi::OsStr::from_bytes(&[0xff; 60])), "b").unwrap();
        dirs.push("long-bad");
        want.push_str("long-bad: invalidData: a name is not UTF-8\n");
    }
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let mut arguments = vec!["run", "main.lsc", "--"];
    arguments.extend(&dirs);
    let native = succeeded(invoke(&root, &arguments));
    assert_eq!(native, want);
    if !node_available() {
        return;
    }
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let node = succeeded(Command::new("node").arg(&script).args(&dirs).current_dir(&root).output().unwrap());
    assert_eq!(node, want);
}

/// A `fs.listStats` reply shorter than its entries say is
/// an error naming the directory, not one more entry read with defaults
/// (compiler/lsc2/carried/fs_listing.lsc, `listInfo`). The test cuts node's
/// reply in the built module, at `$fsStatsBytes`'s last line: one byte
/// short ends inside the last entry's fourteen words, and four bytes
/// leave less than an entry's length word.
#[test]
fn a_cut_off_listing_reply_is_an_error() {
    if !node_available() {
        return;
    }
    let root = scratch("cut-off");
    std::fs::create_dir_all(root.join("one")).unwrap();
    std::fs::write(root.join("one/a"), "a").unwrap();
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let js = std::fs::read_to_string(&script).unwrap();
    let line = "return $bytesMake(buf, total);";
    assert!(js.contains(line), "`$fsStatsBytes` no longer ends the reply this way");
    for cut in ["total - 1", "4"] {
        std::fs::write(&script, js.replace(line, &format!("return $bytesMake(buf, {cut});"))).unwrap();
        let node =
            succeeded(Command::new("node").arg(&script).arg("one").current_dir(&root).output().unwrap());
        assert_eq!(node, "one: invalidData: the listing's reply was cut off\n", "cut to {cut}");
    }
}
