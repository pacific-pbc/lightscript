//! A follow-up: a checked path's links
//! count toward the kernel's 40 in one tally. `authorized` resolves the
//! path's folder (runtime/io.lsc, `filePath`); eight calls, and
//! runtime/files.lsc's walk for `fs.open` under `fs.under`, then resolve the
//! whole path again, and that second pass used to start its own count at
//! 0, so a linked folder followed by 40 links (41 in all, which the kernel
//! refuses with ELOOP) got an answer. The second pass now starts at the
//! folder's count (`resolveChecked`). Each call here meets `alias/f0` or
//! `alias/d0`: `alias` a link to `real`, then a chain of 40 links in it to
//! a file or a folder. The same calls on `alias/f1` and `alias/d1`, 40 links
//! in all, still work. Linux's limit; macOS's is 32.

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;
#[cfg(target_arch = "x86_64")]
#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[cfg(target_arch = "x86_64")]
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::Command;

fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("link-count").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `root/real` with a chain `f0 -> f1 -> … -> f39 -> root/file` and the
/// same to `root/folder` from `d0`; `root/alias` is a link to `real`.
fn tree(root: &Path) {
    std::fs::write(root.join("file"), "x").unwrap();
    std::fs::create_dir(root.join("folder")).unwrap();
    std::fs::create_dir(root.join("real")).unwrap();
    std::os::unix::fs::symlink(root.join("real"), root.join("alias")).unwrap();
    for (prefix, end) in [("f", "file"), ("d", "folder")] {
        for i in 0..40 {
            let target =
                if i == 39 { root.join(end) } else { root.join("real").join(format!("{prefix}{}", i + 1)) };
            std::os::unix::fs::symlink(target, root.join("real").join(format!("{prefix}{i}"))).unwrap();
        }
    }
}

fn program(file: &str, folder: &str) -> String {
    format!(
        "{}
fn said(label: str, e: IoError | null):
  if e is IoError: print(label + \": \" + kindOf(e) + \" \" + e.message)
  else: print(label + \": ok\")

fn opened[fs.read](path: str) -> IoError | null:
  h <= fs.open(path, noFollow: false)
  if h is IoError: return h
  now h.close()
  null

fn main[fs, proc, args]():
  let root = \"\"
  for a in args.list():
    now root = a
  f = root + \"/alias/{file}\"
  d = root + \"/alias/{folder}\"
  i <= fs.info(f, follow: true)
  said(\"info\", if i is IoError: i else: null)
  l <= fs.list(d)
  said(\"list\", if l is IoError: l else: null)
  r <= fs.realPath(f)
  said(\"realPath\", if r is IoError: r else: null)
  s <= fs.diskSpace(f)
  said(\"diskSpace\", if s is IoError: s else: null)
  b <= fs.readBytes(f)
  said(\"readBytes\", if b is IoError: b else: null)
  c <= fs.copyFile(f, root + \"/copied-{file}\")
  said(\"copyFile\", c)
  m <= fs.makeDirs(d)
  said(\"makeDirs\", m)
  p <= proc.start(\"/bin/true\", args: [], stdin: f)
  if p is IoError: said(\"proc.start\", p)
  else:
    _ <= p.wait()
    said(\"proc.start\", null)
  o <= opened[fs.under(root)](f)
  said(\"fs.open under\", o)
",
        kind_of!()
    )
}

fn run(name: &str, file: &str, folder: &str) -> String {
    let root = fresh(name);
    tree(&root);
    let src = root.join("main.lsc");
    std::fs::write(&src, program(file, folder)).unwrap();
    let exe = root.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "build: {}", String::from_utf8_lossy(&out.stderr));
    let out = Command::new(&exe).arg(&root).output().unwrap();
    assert!(out.status.success(), "run: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// 41 links: each of the nine calls is refused, as the kernel refuses.
/// `fs.makeDirs` finds the name there and no folder it can reach
/// (`directoryAt` answers only yes or no), so it says "already exists";
/// before, it took the chain's end for the folder and gave `null`.
/// `proc.start` reads its stdin from the chained file, as `redirectOpen`
/// opens a read redirect: its second resolve is the one this counts. (A
/// write redirect opens the checked folder with no link followed, so it
/// never resolved twice.) `fs.open` under `fs.under`, following the last
/// name, resolves in runtime/files.lsc's walk (`walkChecked`), which gives
/// the narrowing's refusal, as the other calls give it under a narrowing;
/// before, it opened the file.
#[test]
fn a_linked_folder_and_forty_links_are_too_many_for_each_call() {
    let got = run("forty-one", "f0", "d0");
    let refused = "isLink I/O failed: too many levels of symbolic links (ELOOP)";
    let mut want: String = ["info", "list", "realPath", "diskSpace", "readBytes", "copyFile"]
        .iter()
        .map(|op| format!("{op}: {refused}\n"))
        .collect();
    want.push_str("makeDirs: exists already exists\n");
    want.push_str(&format!("proc.start: {refused}\n"));
    want.push_str("fs.open under: sandbox permission denied\n");
    assert_eq!(got, want);
}

/// 40 links: each call still gets through.
#[test]
fn a_linked_folder_and_thirty_nine_links_still_resolve() {
    let got = run("forty", "f1", "d1");
    let want: String = [
        "info",
        "list",
        "realPath",
        "diskSpace",
        "readBytes",
        "copyFile",
        "makeDirs",
        "proc.start",
        "fs.open under",
    ]
    .iter()
    .map(|op| format!("{op}: ok\n"))
    .collect();
    assert_eq!(got, want);
}

/// A follow-up: `failsInside` (runtime/io.lsc), resolving a path's
/// name again after its prefix, counts the prefix's links too. It is
/// reached for a missing name, so 41 links reach it only in a race, which
/// a probed runtime makes certain: runtime/files.lsc's narrowed walk sends
/// every failed resolve to `missing`, as if the name were missing. For
/// `alias/f0` under `fs.under(root)`, `failsInside` then resolves `alias`
/// (1 link) and `real/f0` (40 more): the narrowing's refusal, since 41 is
/// too many. Resolving `real/f0` from 0, as before, took the existing
/// name for one made since (S1-03) and said "not found", which the
/// mutant shows.
#[cfg(target_arch = "x86_64")]
#[test]
fn fails_inside_counts_the_prefixs_links() {
    const MISSING_ONLY: &str = "    elif resolved == 2 or resolved == 20:\n";
    const COUNTED: &str =
        "        if resolveFrom(real, lengthOf(real), again, prefix_links) != 0: return false\n";
    let probed = |name: &str, counted: bool| -> String {
        let root = fresh(name);
        tree(&root);
        let compiler = patched_runtime::runtime_home(&root.join("home"), |runtime| {
            let files = runtime.join("files.lsc");
            let text = std::fs::read_to_string(&files).unwrap();
            assert_eq!(
                text.matches(MISSING_ONLY).count(),
                1,
                "runtime/files.lsc has `{}` once",
                MISSING_ONLY.trim()
            );
            std::fs::write(&files, text.replace(MISSING_ONLY, "    elif true:\n")).unwrap();
            if !counted {
                let io = runtime.join("io.lsc");
                let text = std::fs::read_to_string(&io).unwrap();
                assert_eq!(text.matches(COUNTED).count(), 1, "runtime/io.lsc has `{}` once", COUNTED.trim());
                let from_zero = "        if resolve(real, lengthOf(real), again) != 0: return false\n";
                std::fs::write(&io, text.replace(COUNTED, from_zero)).unwrap();
            }
        });
        let src = root.join("main.lsc");
        std::fs::write(&src, program("f0", "d0")).unwrap();
        let exe = root.join("main");
        let out = Command::new(&compiler)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("XDG_CACHE_HOME", root.join("cache"))
            .args(["--dev", "--scheduled", "--target", shared_lsc2::HOST_TARGET])
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(out.status.success(), "build: {}", String::from_utf8_lossy(&out.stderr));
        let out = Command::new(&exe).arg(&root).output().unwrap();
        assert!(out.status.success(), "run: {}", String::from_utf8_lossy(&out.stderr));
        let said = String::from_utf8(out.stdout).unwrap();
        said.lines().find(|l| l.starts_with("fs.open under: ")).unwrap_or_default().to_string()
    };
    assert_eq!(probed("fails-inside", true), "fs.open under: sandbox permission denied");
    assert_eq!(probed("fails-inside-mutant", false), "fs.open under: notFound not found");
}

/// The same for a call that hands `failsInside` the path `authorized`
/// already resolved (`fs.info`, `fs.list`, `fs.realPath`, `fs.diskSpace`,
/// `fs.readBytes`, `fs.copyFile`): its folder's links are not in its text,
/// so they come in as `failsInside`'s `start` (`checkedLinks`). A probed
/// runtime gives those six calls' `failsInside` a missing name in place of
/// the ELOOP (`fs.copyFile`'s, which passes `read_cap`, too), and
/// `fs.info(follow: true)` and `fs.copyFile` of `alias/f0` under
/// `fs.under(root)` are each the narrowing's refusal. The mutant, which starts from 0, takes the
/// path as failing inside the narrowing, so the call gives its resolve's
/// own error, ELOOP, as it would with no narrowing.
/// `fs.info(follow: true)` and `fs.copyFile` of `alias/f0` under
/// `fs.under(root)`, each printed as `ok` or the error's kind and message.
#[cfg(target_arch = "x86_64")]
const INFO_UNDER: &str = "fn infoed[fs.read](path: str) -> IoError | null:
  i <= fs.info(path, follow: true)
  if i is IoError: return i
  null

fn copied[fs](path: str, to: str) -> IoError | null:
  c <= fs.copyFile(path, to)
  c

fn said(label: str, e: IoError | null):
  if e is IoError: print(label + \": \" + kindOf(e) + \" \" + e.message)
  else: print(label + \": ok\")

fn main[fs, args]():
  let root = \"\"
  for a in args.list():
    now root = a
  got <= infoed[fs.under(root)](root + \"/alias/f0\")
  said(\"info under\", got)
  c <= copied[fs.under(root)](root + \"/alias/f0\", root + \"/copied\")
  said(\"copy under\", c)
";

#[cfg(target_arch = "x86_64")]
#[test]
fn fails_inside_counts_a_checked_paths_folder_links() {
    const CHECKED: &str = "failsInside(cap, canonical, got, checkedLinks().loadAligned(int))";
    const COPY_CHECKED: &str = "failsInside(read_cap, canonical, got, checkedLinks().loadAligned(int))";
    let probed = |name: &str, counted: bool| -> String {
        let root = fresh(name);
        tree(&root);
        let compiler = patched_runtime::runtime_home(&root.join("home"), |runtime| {
            let io = runtime.join("io.lsc");
            let text = std::fs::read_to_string(&io).unwrap();
            assert_eq!(text.matches(CHECKED).count(), 5, "runtime/io.lsc has `{CHECKED}` five times");
            assert_eq!(text.matches(COPY_CHECKED).count(), 1, "runtime/io.lsc has `{COPY_CHECKED}` once");
            let start = if counted { "checkedLinks().loadAligned(int)" } else { "0" };
            let text = text
                .replace(CHECKED, &format!("failsInside(cap, canonical, notFound(), {start})"))
                .replace(COPY_CHECKED, &format!("failsInside(read_cap, canonical, notFound(), {start})"));
            std::fs::write(&io, text).unwrap();
        });
        let src = root.join("main.lsc");
        std::fs::write(&src, format!("{}\n{INFO_UNDER}", kind_of!())).unwrap();
        let exe = root.join("main");
        let out = Command::new(&compiler)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("XDG_CACHE_HOME", root.join("cache"))
            .args(["--dev", "--scheduled", "--target", shared_lsc2::HOST_TARGET])
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(out.status.success(), "build: {}", String::from_utf8_lossy(&out.stderr));
        let out = Command::new(&exe).arg(&root).output().unwrap();
        assert!(out.status.success(), "run: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_string()
    };
    assert_eq!(
        probed("fails-inside-checked", true),
        "info under: sandbox permission denied\ncopy under: sandbox permission denied"
    );
    assert_eq!(
        probed("fails-inside-checked-mutant", false),
        "info under: isLink I/O failed: too many levels of symbolic links (ELOOP)\ncopy under: isLink I/O failed: too many levels of symbolic links (ELOOP)"
    );
}
