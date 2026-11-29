//! A narrowing's root is resolved once, when
//! the call makes the narrowing, and kept as its real path
//! (runtime/io.lsc, `narrowingPin`; node's `$fsPin`). Each check compares
//! with the kept path and never resolves the narrowing again. So a link
//! swapped in at the narrowing's name after the call made it cannot move
//! it (criterion 1); a narrowing that did not resolve when it was made
//! stays refused after its folder appears (criterion 2); and
//! `fs.removeOnExit` resolves the registered path's parent before it
//! compares, so a path written through the link the narrowing was made
//! through, a link at its last name and a folder not made yet are
//! registered as before, and a link in its middle that leads outside is
//! refused at registration (criteria 2 and 4). Each case runs natively and
//! on node, with the same output, and checks the tree after. A narrowing
//! made through a link to a folder one may search but not read resolves to
//! that folder on both targets, and an operation on
//! a narrowed folder itself needs no permission on it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A fresh directory under this test binary's temporary directory.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs_under_pin")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built natively and for node: each target's label and command.
fn targets(name: &str, source: &str) -> Vec<(&'static str, Vec<PathBuf>)> {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let lsc = |args: &[&str]| Command::new(lsc_test_compiler::path()).args(args).output().unwrap();
    let native = dir.join("main");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let mut targets: Vec<(&'static str, Vec<PathBuf>)> = vec![("native", vec![native])];
    if node_available() {
        let script = dir.join("main.mjs");
        let out = lsc(&[
            "build",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        targets.push(("node", vec![PathBuf::from("node"), script]));
    }
    targets
}

const SWAP: &str = r#"fn writes[fs.write](path: str) -> int:
  let wrote = 0
  for _ in 0.until(3000):
    r <= fs.writeText(path, "new")
    if r is null: now wrote = wrote.add(1, saturate)
  wrote

fn both[fs.write, task](ready: str, path: str) -> int:
  first <= fs.writeText(ready, "go")
  held = task writes(path)
  direct <= writes(path)
  later <= held
  if first is IoError: return 0
  direct.add(later, saturate).add(1, saturate)

fn main[fs, task, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  d = root + "/d/root"
  wrote <= both[fs.write.under(d), task](d + "/ready", d + "/f")
  _ <= log.out(wrote > 0)
  0
"#;

/// Criterion 1: the narrowing to `d/root` is made while it is a real
/// directory: the narrowed function first writes `d/root/ready`, and the
/// swapper waits for that file, so the narrowing was made before the first
/// swap. (A narrowing made while the link is there is the directory
/// outside, as a link to a directory resolves; that is no escape.) A
/// thread then swaps `d/root` for a link to a directory
/// outside and back, again and again, while the narrowed function writes
/// `d/root/f` 3,000 times directly and 3,000 times from a task that holds
/// the narrowing. A write while the link is there is refused, since the
/// narrowing is still the real directory; one racing the swap fails at the
/// walk, which follows no link. The directory outside is never written,
/// and some writes, made while the real directory was in place, succeed.
#[test]
fn a_link_swapped_in_at_the_root_after_the_narrowing_is_never_written_through() {
    for (label, command) in targets("swap", SWAP) {
        let root = fresh(&format!("swap-{label}"));
        std::fs::create_dir_all(root.join("d/root")).unwrap();
        std::fs::create_dir(root.join("outside")).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let swapper = {
            let stop = stop.clone();
            let name = root.join("d/root");
            let held = root.join("d/held");
            let outside = root.join("outside");
            let ready = root.join("d/root/ready");
            std::thread::spawn(move || {
                let mut swaps = 0u64;
                while !ready.exists() && !stop.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
                while !stop.load(Ordering::SeqCst) {
                    std::fs::rename(&name, &held).unwrap();
                    symlink(&outside, &name).unwrap();
                    std::thread::yield_now();
                    std::fs::remove_file(&name).unwrap();
                    std::fs::rename(&held, &name).unwrap();
                    // The real directory stays a while each round, so some
                    // writes meet it: without the wait the link or nothing
                    // was there for nearly every write of a run.
                    std::thread::sleep(std::time::Duration::from_micros(200));
                    swaps += 1;
                }
                swaps
            })
        };
        let out =
            Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output().unwrap();
        stop.store(true, Ordering::SeqCst);
        let swaps = swapper.join().unwrap();
        assert!(!root.join("outside/f").exists(), "{label}: written through the link");
        assert_eq!(std::fs::read_dir(root.join("outside")).unwrap().count(), 0, "{label}: outside changed");
        assert_eq!(out.status.code(), Some(0), "{label}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "true\n", "{label}: no write succeeded");
        assert!(swaps > 0, "{label}: the swapper never ran");
        assert!(
            std::fs::symlink_metadata(root.join("d/root")).unwrap().is_dir(),
            "{label}: d/root is not the directory"
        );
        assert_eq!(std::fs::read_to_string(root.join("d/root/ready")).unwrap(), "go", "{label}");
    }
}

const LATER: &str = r#"fn put[fs.write](path: str) -> str:
  r <= fs.writeText(path, "new")
  if r is null: "ok" else: "refused"

fn later[fs.write, clock](path: str) -> str:
  await clock.sleepMs(200)
  r <= put(path)
  r

fn main[fs, task, clock, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  d = root + "/a/b"
  held = task later[fs.write.under(d), clock](d + "/f")
  made <= fs.makeDirs(d)
  shown <= held
  if made is IoError: return 3
  _ <= log.out("made before its folder: " + shown)
  again <= put[fs.write.under(d)](d + "/g")
  _ <= log.out("made again: " + again)
  0
"#;

/// Criterion 2's first stated case: a narrowing made while its parent is
/// missing does not resolve, so it is the empty text and refuses every
/// call, and it stays refused after the folder appears, where on main it
/// started working. Making the narrowing again, after the folder exists,
/// works.
#[test]
fn a_narrowing_made_before_its_folder_exists_stays_refused() {
    for (label, command) in targets("later", LATER) {
        let root = fresh(&format!("later-{label}"));
        let out =
            Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output().unwrap();
        assert_eq!(
            text(&out.stdout),
            "made before its folder: refused\nmade again: ok\n",
            "{label}: stdout (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{label}: exit status");
        assert!(!root.join("a/b/f").exists(), "{label}: the old narrowing wrote");
        assert_eq!(std::fs::read_to_string(root.join("a/b/g")).unwrap(), "new", "{label}");
    }
}

const CLEANUPS: &str = r#"fn reg[fs.write](path: str) -> str:
  c = fs.removeOnExit(path)
  if c is IoError: "refused" else: "ok"

fn main[fs, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  dir = root + "/dir"
  through <= reg[fs.write.under(dir + "/lnk")](dir + "/lnk/f")
  _ <= log.out("through the link: " + through)
  current <= reg[fs.write.under(dir + "/real")](dir + "/real/current")
  _ <= log.out("last-name link: " + current)
  build <= reg[fs.write.under(dir + "/real")](dir + "/real/build/out")
  _ <= log.out("folder not made yet: " + build)
  middle <= reg[fs.write.under(dir + "/real")](dir + "/real/mid/keep")
  _ <= log.out("middle link: " + middle)
  0
"#;

/// The tree: `dir/real` with a file `f`, `dir/lnk` a link to it (as
/// `/tmp` on macOS), and in `dir/real` two links to `outside`, a
/// directory with a file `keep`: `current`, a deploy's link, and `mid`.
fn cleanup_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("dir/real")).unwrap();
    std::fs::create_dir(root.join("outside")).unwrap();
    std::fs::write(root.join("outside/keep"), "keep").unwrap();
    std::fs::write(root.join("dir/real/f"), "f").unwrap();
    symlink(root.join("dir/real"), root.join("dir/lnk")).unwrap();
    symlink(root.join("outside"), root.join("dir/real/current")).unwrap();
    symlink(root.join("outside"), root.join("dir/real/mid")).unwrap();
}

/// Criterion 4, and criterion 2's second stated case: `removeOnExit`
/// under a narrowing made through a link, of a path written through it,
/// is accepted and removes the file at the exit; a last name that is a
/// link leading outside is accepted, and the link itself is removed; a
/// path below a folder not made yet is accepted, and is no failure at
/// the exit; a path through a link in its middle that leads outside is
/// refused at registration, and nothing outside is removed.
#[test]
fn remove_on_exit_resolves_the_parent_before_it_compares() {
    for (label, command) in targets("cleanups", CLEANUPS) {
        let root = fresh(&format!("cleanups-{label}"));
        cleanup_fixture(&root);
        let out =
            Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output().unwrap();
        assert_eq!(
            text(&out.stdout),
            "through the link: ok\nlast-name link: ok\nfolder not made yet: ok\nmiddle link: refused\n",
            "{label}: stdout (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (stderr: {})", text(&out.stderr));
        assert!(std::fs::symlink_metadata(root.join("dir/real/f")).is_err(), "{label}: f was not removed");
        assert!(
            std::fs::symlink_metadata(root.join("dir/real/current")).is_err(),
            "{label}: the link was not removed"
        );
        assert!(
            std::fs::symlink_metadata(root.join("dir/real/mid")).unwrap().file_type().is_symlink(),
            "{label}: mid"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("outside/keep")).unwrap(),
            "keep",
            "{label}: outside changed"
        );
        assert!(
            std::fs::symlink_metadata(root.join("dir/lnk")).unwrap().file_type().is_symlink(),
            "{label}: lnk"
        );
    }
}

/// Whether this process runs as root, for whom a folder's mode bits do
/// not limit reading it.
fn is_root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0")
}

const SEARCH_ONLY: &str = r#"fn readIn[fs.read](path: str) -> str:
  r <= fs.readTextStrict(path)
  if r is str: r else: "refused"

fn main[fs, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  got <= readIn[fs.read.under(root + "/lnk")](root + "/lnk/f")
  _ <= log.out("through a link to a search-only folder: " + got)
  0
"#;

/// A narrowing made through a link to a directory
/// resolves to that directory however its mode is set, as native's
/// `narrowingPath` decides it with `fstatat`, which needs no permission on
/// the directory itself. Node decided it with a read-only open, which a
/// folder one may search (mode 0o111) but not read refuses, so it kept the
/// narrowing to the link itself and refused the file inside. Now node opens
/// it with O_PATH on Linux and, elsewhere, also asks `realpath` of it and
/// "/.", which needs only search permission; both targets read the file.
/// As root, mode bits do not limit reading, so the case then passes
/// without reaching the difference; the test says so on stderr.
#[test]
fn a_link_to_a_folder_one_may_search_but_not_read_resolves_on_both_targets() {
    if is_root() {
        eprintln!("running as root: mode 0o111 stops no read, so the open's permission is not tested");
    }
    for (label, command) in targets("search-only", SEARCH_ONLY) {
        let root = fresh(&format!("search-only-{label}"));
        let folder = root.join("searchonly");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("f"), "inside").unwrap();
        symlink(&folder, root.join("lnk")).unwrap();
        let mode = |bits: u32| {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(bits)).unwrap();
        };
        mode(0o111);
        let out = Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output();
        // Readable again before any assertion, so the tree can be removed.
        mode(0o755);
        let out = out.unwrap();
        assert_eq!(
            text(&out.stdout),
            "through a link to a search-only folder: inside\n",
            "{label}: stdout (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (stderr: {})", text(&out.stderr));
    }
}

const OWN_FOLDER: &str = r#"fn infoOf[fs.read](path: str) -> str:
  got <= fs.info(path)
  if got is IoError: "refused: " + got.message else: "ok"

fn main[fs, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  for name in ["none", "search", "read"]:
    d = root + "/" + name
    shown <= infoOf[fs.read.under(d)](d)
    _ <= log.out(name + ": " + shown)
  0
"#;

/// An operation on a narrowed folder itself, here
/// `fs.info`, needs no permission on that folder, natively (each operation
/// acts from the parent by name, `parentOf`) and on node. Node's walk enters
/// a folder it starts at with `chdir`, which needs search permission, so it
/// starts at the folder only when it may search it and otherwise acts from
/// the parent by name: a folder of mode 0o000 (no permission) or 0o600
/// (read, no search) is acted on from its parent, one of 0o111 (search
/// only) from itself. As root, mode bits do not limit this, so the case then
/// passes without reaching the difference; the test says so on stderr.
#[test]
fn an_operation_on_a_narrowed_folder_itself_needs_no_permission_on_it() {
    if is_root() {
        eprintln!("running as root: modes 0o000 and 0o600 stop no chdir, so the walk's root is not tested");
    }
    for (label, command) in targets("own-folder", OWN_FOLDER) {
        let root = fresh(&format!("own-folder-{label}"));
        let folders = [("none", 0o000), ("search", 0o111), ("read", 0o600)];
        let mode = |name: &str, bits: u32| {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(root.join(name), std::fs::Permissions::from_mode(bits)).unwrap();
        };
        for (name, bits) in folders {
            std::fs::create_dir(root.join(name)).unwrap();
            mode(name, bits);
        }
        let out = Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output();
        // Open again before any assertion, so the tree can be removed.
        for (name, _) in folders {
            mode(name, 0o755);
        }
        let out = out.unwrap();
        assert_eq!(
            text(&out.stdout),
            "none: ok\nsearch: ok\nread: ok\n",
            "{label}: stdout (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (stderr: {})", text(&out.stderr));
    }
}
