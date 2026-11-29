//! A narrowing that names a file not made yet, `fs.write.under(path)`
//! before the first `fs.writeText(path, ...)` (runtime/io.lsc,
//! `narrowingPath`; node's `$fsNarrowingPath`): it narrows to its parent's
//! real path and its name, so the write creates the file. A sibling and a
//! missing parent are refused. A narrowing whose last name is a link to a
//! file, or a dangling link, is the link itself (the language lead's option A):
//! a write follows the link, lands outside it and is refused. A
//! link planted at the name after the check fails at the open, which
//! takes `O_NOFOLLOW`. The race test swaps a link in and out at the name
//! while the program writes it, so a link present at a check and one
//! planted between the check and the open are both met (docs/m11-files.md,
//! "Narrowing", item 6). Each case runs natively and on node, with the
//! same output.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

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
        .join("fs_under_new_file")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

const PROGRAM: &str = r#"fn put[fs.write](path: str) -> null | IoError:
  await fs.writeText(path, "new")!
  null

fn tryPut[fs, log](label: str, narrow: str, path: str):
  r <= put[fs.write.under(narrow)](path)
  _ <= log.out(label + ": " + (if r is IoError: "refused" else: "ok"))

fn main[fs, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  d = root + "/d"
  await tryPut("new file", d + "/new.txt", d + "/new.txt")
  await tryPut("again", d + "/new.txt", d + "/new.txt")
  await tryPut("sibling", d + "/other.txt", d + "/sibling.txt")
  await tryPut("missing parent", d + "/nope/new.txt", d + "/nope/new.txt")
  await tryPut("dangling link", d + "/dangling", d + "/dangling")
  await tryPut("link out", d + "/out-link", d + "/out-link")
  await tryPut("link at the name", d, d + "/in-link")
  0
"#;

const EXPECTED: &str = "new file: ok
again: ok
sibling: refused
missing parent: refused
dangling link: refused
link out: refused
link at the name: refused
";

/// The tree each run starts from: `d`, two files outside it, and three
/// links in it that lead out: one dangling, two to the files outside. A
/// narrowing that names `d/out-link`, a link to a file, is the link's own
/// path; the write follows the link to `outside.txt`, which is not under
/// it, and is refused on both targets.
fn fixture(root: &Path) {
    std::fs::create_dir(root.join("d")).unwrap();
    std::fs::write(root.join("outside.txt"), "orig").unwrap();
    std::fs::write(root.join("outside2.txt"), "orig2").unwrap();
    symlink(root.join("missing-target"), root.join("d/dangling")).unwrap();
    symlink(root.join("outside.txt"), root.join("d/out-link")).unwrap();
    symlink(root.join("outside2.txt"), root.join("d/in-link")).unwrap();
}

/// What each run must leave: the new file written, nothing else made, and
/// the files outside as they were, each link still a link.
fn check(root: &Path, label: &str) {
    assert_eq!(std::fs::read_to_string(root.join("d/new.txt")).unwrap(), "new", "{label}");
    assert!(!root.join("d/sibling.txt").exists(), "{label}: the sibling was written");
    assert!(!root.join("d/nope").exists(), "{label}: the missing parent was made");
    assert!(
        std::fs::symlink_metadata(root.join("missing-target")).is_err(),
        "{label}: the dangling link was followed"
    );
    assert_eq!(std::fs::read_to_string(root.join("outside.txt")).unwrap(), "orig", "{label}");
    assert_eq!(std::fs::read_to_string(root.join("outside2.txt")).unwrap(), "orig2", "{label}");
    for link in ["d/dangling", "d/out-link", "d/in-link"] {
        assert!(
            std::fs::symlink_metadata(root.join(link)).unwrap().file_type().is_symlink(),
            "{label}: {link} is no longer a link"
        );
    }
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

#[test]
fn a_narrowing_may_name_a_file_not_made_yet_and_follows_no_link() {
    for (label, command) in targets("build", PROGRAM) {
        let root = fresh(label);
        fixture(&root);
        let out =
            Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output().unwrap();
        assert_eq!(text(&out.stdout), EXPECTED, "{label}: stdout (stderr: {})", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{label}: exit status");
        check(&root, label);
    }
}

const RACE: &str = r#"fn put[fs.write](path: str) -> null | IoError:
  await fs.writeText(path, "new")!
  null

fn main[fs, args, log]() -> int in 0..255:
  root = args.list().get(0) ?: return 2
  target = root + "/d/new.txt"
  let wrote = 0
  for _ in 0.until(3000):
    r <= put[fs.write.under(target)](target)
    if r is null: now wrote = wrote.add(1, saturate)
  _ <= log.out(wrote > 0)
  0
"#;

/// The lead's condition, raced: while the program writes `d/new.txt` 3,000
/// times under `fs.write.under(d/new.txt)`, a thread swaps a link to a
/// file outside in and out at that name, removing whatever is there and
/// planting the link again. A link there at the check is refused there; one
/// planted between the check and the open fails at the open (`O_NOFOLLOW`).
/// Either way the file outside never changes, natively and on node, and
/// some writes, made while the name was absent, succeed.
#[test]
fn a_link_swapped_in_at_the_name_is_never_written_through() {
    for (label, command) in targets("race", RACE) {
        let root = fresh(&format!("race-{label}"));
        std::fs::create_dir(root.join("d")).unwrap();
        std::fs::write(root.join("outside.txt"), "orig").unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let swapper = {
            let stop = stop.clone();
            let name = root.join("d/new.txt");
            let outside = root.join("outside.txt");
            std::thread::spawn(move || {
                let mut swaps = 0u64;
                while !stop.load(Ordering::SeqCst) {
                    let _ = std::fs::remove_file(&name);
                    std::thread::yield_now();
                    let _ = symlink(&outside, &name);
                    std::thread::yield_now();
                    swaps += 1;
                }
                swaps
            })
        };
        let out =
            Command::new(&command[0]).args(&command[1..]).arg(&root).current_dir(&root).output().unwrap();
        stop.store(true, Ordering::SeqCst);
        let swaps = swapper.join().unwrap();
        assert_eq!(out.status.code(), Some(0), "{label}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "true\n", "{label}: no write succeeded, so none reached the open");
        assert!(swaps > 0, "{label}: the swapper never ran");
        assert_eq!(
            std::fs::read_to_string(root.join("outside.txt")).unwrap(),
            "orig",
            "{label}: written through the link"
        );
        assert!(
            std::fs::symlink_metadata(root.join("outside.txt")).unwrap().file_type().is_file(),
            "{label}: the file outside is no longer a file"
        );
    }
}
