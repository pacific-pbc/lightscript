//! fs.readText's one-call open (runtime/io.lsc, `openTextDirect`): an
//! unnarrowed `fs` reading a path with no link on it opens it in one
//! openat2 that refuses a link anywhere, and any other path goes the slow
//! route it always took (`textPath`, then `openResolved`). These pin what
//! a program sees on both routes, as main gave it before the change, for
//! each case where the routes part: a plain file by its absolute path and
//! by a relative one, a link in the middle of the path and at its leaf, a
//! FIFO with a writer, a missing name, a directory, a file that is not
//! UTF-8, a link that leads outside a narrowing, and a plain file outside
//! it, by absolute path and by `../`. Each is read through the whole `fs`
//! and through `fs.read.under(dir)`, which always takes the slow route.
//! `names_sort_by_bytes_and_each_length_reads` checks the 8-byte loops in
//! `before`, `cString` and `allAscii`, and
//! `paths_at_the_scratch_edge_read_on_either_route` the edge between
//! `openTextDirect`'s 256-byte scratch and `openTextLong`.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{OpenOptionsExt, symlink};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// O_NONBLOCK on Linux, so opening the FIFO's read end never waits.
fn libc_nonblock() -> i32 {
    0o4000
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const PROGRAM: &str = r#"fn readOne[fs.read](path: str) -> str:
  got <= fs.readTextStrict(path)
  if got is IoError: "error: " + got.message else: "ok " + got.length().text()

fn main[fs, log, args]() -> null | IoError:
  list = args.list()
  dir = list.get(0) ?: "."
  let i = 1
  while i < list.length():
    path = list.get(i) ?: ""
    whole <= readOne[fs.read](path)
    narrowed <= readOne[fs.read.under(dir)](path)
    _ <= log.out(path + " | whole: " + whole + " | narrowed: " + narrowed)
    now i = i + 1
  null
"#;

#[test]
fn each_case_reads_as_it_did_on_either_route() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("read_text_direct-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));

    let dir = base.join("tree");
    let outside = base.join("outside.txt");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("plain.txt"), "plain text\n").unwrap();
    std::fs::write(dir.join("sub/x.txt"), "under a link\n").unwrap();
    std::fs::write(dir.join("bad.txt"), [0x61, 0xff, 0x62]).unwrap();
    std::fs::write(&outside, "outside\n").unwrap();
    symlink("sub", dir.join("lnkdir")).unwrap();
    symlink("plain.txt", dir.join("leaf.txt")).unwrap();
    symlink(&outside, dir.join("out.txt")).unwrap();
    let fifo = dir.join("fifo");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success(), "mkfifo");
    // The FIFO's writer: a line for each read that opens it. A read that
    // never opens it (the narrowed one may refuse first) would leave the
    // writer's open waiting, so once the program ends the test opens the
    // read end itself, without blocking, until the writer is done.
    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let fifo = fifo.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                let _ = std::fs::write(&fifo, "through a fifo\n");
            }
        })
    };

    let d = dir.to_str().unwrap();
    let cases = [
        format!("{d}/plain.txt"),
        "plain.txt".to_string(),
        "./sub/../plain.txt".to_string(),
        format!("{d}/lnkdir/x.txt"),
        format!("{d}/leaf.txt"),
        format!("{d}/fifo"),
        format!("{d}/missing.txt"),
        format!("{d}/sub"),
        format!("{d}/bad.txt"),
        format!("{d}/out.txt"),
        outside.to_str().unwrap().to_string(),
        "../outside.txt".to_string(),
    ];
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&dir).arg(d);
    for case in &cases {
        cmd.arg(case);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("the reads took longer than 60 seconds");
        }
    };
    done.store(true, Ordering::SeqCst);
    while !writer.is_finished() {
        let _ = std::fs::OpenOptions::new().read(true).custom_flags(libc_nonblock()).open(&fifo);
        std::thread::sleep(Duration::from_millis(10));
    }
    writer.join().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    // The FIFO gives what its writer wrote while the read had it open: one
    // or more whole lines, so its count shows as "lines".
    let b = base.to_str().unwrap();
    let got: Vec<String> =
        stdout.lines().map(|l| fifo_lines(&l.replace(d, "<dir>").replace(b, "<base>"))).collect();
    let want = WANT.lines().map(str::to_string).collect::<Vec<_>>();
    assert_eq!(got, want, "\nwhole output:\n{stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// `line` with each "ok <n>" of the FIFO's read as "ok lines" where `n` is
/// a positive whole number of the writer's 15-byte lines.
fn fifo_lines(line: &str) -> String {
    if !line.starts_with("<dir>/fifo ") {
        return line.to_string();
    }
    line.split(" | ")
        .map(|part| match part.rsplit_once("ok ") {
            Some((head, n)) if n.parse::<usize>().is_ok_and(|n| n > 0 && n % 15 == 0) => {
                format!("{head}ok lines")
            }
            _ => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Main's output before the change (main at 661b0192bcd, Nov 25, on a PR
/// build host), with <dir> for the tree's path and <base> for its parent's,
/// which the change keeps. The links resolve as before (`resolve`). A file
/// outside `dir`, through a link or by a plain path with none (absolute, or
/// `..` from the current directory), is read whole and refused only through
/// the narrowing: a narrowed `fs` takes the slow route, whose check
/// (`underEach`) refuses it, and the one-call open never sees it (the last
/// two lines).
const WANT: &str = "\
<dir>/plain.txt | whole: ok 11 | narrowed: ok 11
plain.txt | whole: ok 11 | narrowed: ok 11
./sub/../plain.txt | whole: ok 11 | narrowed: ok 11
<dir>/lnkdir/x.txt | whole: ok 13 | narrowed: ok 13
<dir>/leaf.txt | whole: ok 11 | narrowed: ok 11
<dir>/fifo | whole: ok lines | narrowed: ok lines
<dir>/missing.txt | whole: error: file I/O failed | narrowed: error: file I/O failed
<dir>/sub | whole: error: file I/O failed | narrowed: error: file I/O failed
<dir>/bad.txt | whole: error: invalid UTF-8 at byte 1 | narrowed: error: invalid UTF-8 at byte 1
<dir>/out.txt | whole: ok 8 | narrowed: error: permission denied
<base>/outside.txt | whole: ok 8 | narrowed: error: permission denied
../outside.txt | whole: ok 8 | narrowed: error: permission denied";

const NAMES_PROGRAM: &str = r#"fn main[fs, log, args]() -> null | IoError:
  names <= fs.list(".")
  for name in names!:
    got <= fs.readTextStrict(name)
    _ <= log.out("list " + name + " | " + (if got is IoError: "error: " + got.message else: "ok " + got.length().text()))
  for pair in args.list():
    parts = pair.split("|")
    path = (parts.get(0) ?: "") + "\u{0}" + (parts.get(1) ?: "")
    got <= fs.readTextStrict(path)
    _ <= log.out("nul " + pair + " | " + (if got is IoError: "error: " + got.message else: "ok"))
  empty <= fs.readTextStrict("")
  _ <= log.out("empty | " + (if empty is IoError: "error: " + empty.message else: "ok"))
  null
"#;

/// The checks of the 8-byte loops (runtime/io.lsc, `before`,
/// `cString`, `allAscii`): `fs.list` sorts names that differ only in the
/// first byte of a word, only in its last, or just after a whole equal
/// word, and names with bytes of 0x80 and above, in the order Rust's sort
/// of their bytes gives; each name of 1, 7, 8, 9 and 15 bytes is read by
/// its relative path; a path of each of those lengths with a 0 byte at
/// each place, and the empty path ("the path is empty", as the reference
/// says of an empty path), are refused.
#[test]
fn names_sort_by_bytes_and_each_length_reads() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("read_text_names-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let src = base.join("main.lsc");
    std::fs::write(&src, NAMES_PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let dir = base.join("tree");
    std::fs::create_dir_all(&dir).unwrap();
    let lengths = ["a", "abcdefg", "abcdefgh", "abcdefghi", "abcdefghijklmno"];
    let names = [
        "Aaaaaaaa",
        "Baaaaaaa",
        "aaaaaaaA",
        "aaaaaaaB",
        "aaaaaaaaA",
        "aaaaaaaaB",
        "aaaaaaaz",
        "aaaaaaa\u{e9}",
        "aaaaaaa\u{ff}",
        "\u{e9}aaaaaaa",
        "aaaaaaaa\u{e9}b",
        "aaaaaaaa\u{e9}a",
    ];
    let mut all: Vec<&str> = lengths.iter().chain(names.iter()).copied().collect();
    for name in &all {
        std::fs::write(dir.join(name), format!("{name}\n")).unwrap();
    }
    all.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&dir);
    for name in &lengths {
        for at in 0..name.len() {
            cmd.arg(format!("{}|{}", &name[..at], &name[at + 1..]));
        }
    }
    let out = cmd.output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let mut want: Vec<String> = all.iter().map(|n| format!("list {n} | ok {}", n.len() + 1)).collect();
    for name in &lengths {
        for at in 0..name.len() {
            want.push(format!("nul {}|{} | error: file I/O failed", &name[..at], &name[at + 1..]));
        }
    }
    want.push("empty | error: the path is empty".to_string());
    let got: Vec<String> = stdout.lines().map(str::to_string).collect();
    assert_eq!(got, want, "\nwhole output:\n{stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// A relative path of exactly `length` bytes, from `root`, to a file holding
/// "plain text\n": directories of up to 200 bytes, then a file name that
/// makes up the rest (at least 20 bytes).
fn path_of_length(root: &std::path::Path, length: usize, tag: char) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut used = 0;
    while length - used > 220 {
        let dir = std::iter::repeat_n(tag, 200).collect::<String>();
        used += dir.len() + 1;
        parts.push(dir);
    }
    let name = std::iter::repeat_n(tag, length - used).collect::<String>();
    parts.push(name);
    let path = parts.join("/");
    assert_eq!(path.len(), length);
    let full = root.join(&path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, "plain text\n").unwrap();
    path
}

/// The edge between `openTextDirect`'s 256-byte scratch and `openTextLong`
/// (runtime/io.lsc): paths of 254 and 255 bytes, whose NUL lands in the
/// scratch's last two bytes, take the scratch; 256 and 257 bytes, and the
/// longest the current directory allows (about 3,900), take
/// `openTextLong`. Each is read whole and through the narrowing
/// (the slow route), from the tree as the current directory, and each reads
/// the file's 11 bytes.
#[test]
fn paths_at_the_scratch_edge_read_on_either_route() {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("read_text_edge-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let src = base.join("main.lsc");
    std::fs::write(&src, PROGRAM).unwrap();
    let exe = base.join("main");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let dir = base.join("tree");
    std::fs::create_dir_all(&dir).unwrap();
    // The longest relative path the narrowed read's slow route can still
    // join onto this current directory: it refuses once the directory, a
    // "/" and the path reach 4,096 bytes (runtime/io.lsc, `resolveFrom`),
    // less 8 for margin. Well over 256, so it still reaches `openTextLong`.
    let long = 4095 - dir.to_str().unwrap().len() - 1 - 8;
    assert!(long > 1000, "the test's directory is too deep for a long path: {}", dir.display());
    let lengths = [254usize, 255, 256, 257, long];
    let tags = ['a', 'b', 'c', 'd', 'e'];
    let paths: Vec<String> = lengths.iter().zip(tags).map(|(&n, t)| path_of_length(&dir, n, t)).collect();
    let out = Command::new(&exe).current_dir(&dir).arg(dir.to_str().unwrap()).args(&paths).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}: {stdout}{}", out.status, text(&out.stderr));
    let got: Vec<String> = stdout
        .lines()
        .map(|l| {
            l.rsplit_once(" | whole: ").map(|(p, r)| format!("{} | whole: {r}", p.len())).unwrap_or_default()
        })
        .collect();
    let want: Vec<String> = lengths.iter().map(|n| format!("{n} | whole: ok 11 | narrowed: ok 11")).collect();
    assert_eq!(got, want, "\nwhole output:\n{stdout}");
    std::fs::remove_dir_all(&base).unwrap();
}
