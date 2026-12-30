//! S2-01: `fs.copyFile(from, to, overwrite:)`, `fs.listInfo(dir)`,
//! `fs.walk(dir, follow:)`, `fs.info(path, follow:)`, `FileInfo.modifiedNs`
//! and `fs.makeTempDir`/`fs.makeTempFile` with `dir:` (docs/m11-files.md,
//! "Listing with info and walking a tree" and "Copying a file"). The
//! `same` fixtures compare native, Node and poisoned Node (plain node and
//! under `tests/golden_node.rs`'s poisoned prelude); the changed-link test
//! runs its explicit native/Node hook configurations, and
//! the narrow-grant test runs only Node. Each `same` run gets a fresh copy
//! of the same tree under this test's own temporary directory, with umask
//! 077, so a mode that the umask would change shows; standard output,
//! standard error and the exit status must match native's byte for byte, and native's
//! must be what each test pins. Each tree is checked after its run: what a
//! copy wrote, and that nothing outside a narrowing changed. The builds
//! must not warn: `fs.listInfo` and `fs.walk` are a hidden module
//! (compiler/lsc/carried/fs_listing.lsc) whose warnings would point into the program. The
//! compile errors for misusing each are here too.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use ci::node_available;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test binary's temporary directory, never
/// reused: no test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs_more")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The real path: on macOS the temporary directory can sit under a
    // symbolic link (`/var` is `/private/var`), which the tree must not.
    dir.canonicalize().unwrap()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", &source[from..from + len])).unwrap();
    out
}

/// A program built three ways: native, node, and node under the poisoned
/// prelude. Neither build may warn.
struct Built {
    native: PathBuf,
    node: PathBuf,
    poisoned: PathBuf,
}

fn build(name: &str, source: &str) -> Built {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Runs `program` with `root` as its last argument and working directory,
/// under umask 077, with an empty environment; fails after 30 seconds.
fn run(program: &[&Path], root: &Path) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("umask 077; exec \"$@\"")
        .arg("sh")
        .args(program)
        .arg(root)
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// Runs `b` natively, on node and on node poisoned, each in a fresh tree
/// that `fixture` makes; every run must match native's, whose standard
/// output must be `expected`, line by line. `check` then inspects each tree
/// after its run.
fn same(name: &str, b: &Built, fixture: impl Fn(&Path), expected: &[String], check: impl Fn(&Path, &str)) {
    let node = node();
    let mut native_out: Option<Output> = None;
    for (label, program) in [
        ("native", vec![b.native.as_path()]),
        ("node", vec![node.as_path(), b.node.as_path()]),
        ("poisoned", vec![node.as_path(), b.poisoned.as_path()]),
    ] {
        let root = fresh(&format!("{name}-{label}"));
        fixture(&root);
        let out = run(&program, &root);
        check(&root, label);
        match &native_out {
            None => {
                assert_eq!(
                    text(&out.stdout).lines().collect::<Vec<_>>(),
                    expected,
                    "{name}: native standard output (stderr: {})",
                    text(&out.stderr)
                );
                assert!(out.status.success(), "{name}: native {:?}: {}", out.status, text(&out.stderr));
                native_out = Some(out);
            }
            Some(native) => {
                assert_eq!(
                    text(&out.stdout),
                    text(&native.stdout),
                    "{name}: {label}: standard output (stderr: {})",
                    text(&out.stderr)
                );
                assert_eq!(text(&out.stderr), text(&native.stderr), "{name}: {label}: standard error");
                assert_eq!(out.status.code(), native.status.code(), "{name}: {label}: exit status");
                assert_eq!(out.status.signal(), native.status.signal(), "{name}: {label}: signal");
            }
        }
    }
}

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    std::fs::write(path, contents).unwrap();
}

fn symlink(target: impl AsRef<Path>, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

fn mkfifo(path: &Path) {
    let st = Command::new("mkfifo").arg(path).status().unwrap();
    assert!(st.success(), "mkfifo {}", path.display());
}

/// Whether the tests run as root, who reads a directory of mode 000.
fn root_user() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|o| text(&o.stdout).trim() == "0")
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn lines(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|s| s.to_string()).collect()
}

/// The helpers each program shares: the root is the last argument, and a
/// path is shown under it, so that every run prints the same lines.
const HELPERS: &str = concat!(
    "fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

fn rel(root: str, path: str) -> str:
  if path.startsWith(root + \"/\"): path.slice(root.length() + 1, path.length()) ?: path else: path

fn failed(root: str, e: IoError) -> str:
  e.message + \" \" + kindOf(e) + \" \" + rel(root, e.path ?: \"(no path)\")

fn done(root: str, r: null | IoError) -> str:
  if r:
    | is IoError: failed(root, r)
    | else: \"ok\"

// A directory's size is the file system's own, so it is not shown.
fn sized(info: FileInfo) -> str:
  if info.kind == \"dir\": info.kind else: info.kind + \" \" + info.size.text()
",
    kind_of!()
);

/// The tree the listing program walks, under `root`:
/// 1. `jail/`, the narrowing, with `a.txt`, `b/c.txt` and `z.txt`;
/// 2. in `jail/`: `in`, a link to `b`; `b/up`, a link to `..`, which leads
///    back up to `jail`; `out` and `outfile`, links to `outside/` and
///    `outside/secret.txt`; `dangling`, a link to nothing; `locked/`, mode
///    000, with `inner.txt` (not for root, who reads it anyway);
/// 3. `outside/`, with `secret.txt`;
/// 4. `lazy/` with `a.txt` and `b/`, which the program adds to as it walks.
fn listing_tree(root: &Path) {
    let jail = root.join("jail");
    std::fs::create_dir_all(jail.join("b")).unwrap();
    write(&jail.join("a.txt"), "hello");
    write(&jail.join("b/c.txt"), "c");
    write(&jail.join("z.txt"), "zz");
    symlink("b", &jail.join("in"));
    symlink("..", &jail.join("b/up"));
    symlink("../outside", &jail.join("out"));
    symlink("../outside/secret.txt", &jail.join("outfile"));
    symlink("missing", &jail.join("dangling"));
    if !root_user() {
        std::fs::create_dir(jail.join("locked")).unwrap();
        write(&jail.join("locked/inner.txt"), "i");
        chmod(&jail.join("locked"), 0o000);
    }
    std::fs::create_dir(root.join("outside")).unwrap();
    write(&root.join("outside/secret.txt"), "secret");
    std::fs::create_dir_all(root.join("lazy/b")).unwrap();
    write(&root.join("lazy/a.txt"), "a");
}

/// `fs.walk` gives each entry in `fs.list`'s order, depth first, a link as
/// a link unless `follow:`, and goes on past an entry or a directory that
/// fails; with `follow:` a link to a directory the walk is inside is an
/// error. `fs.listInfo` is one level of that, and `fs.info(path, follow:
/// true)` is the file a link leads to. Under `fs.under`, each step is
/// checked: a link out of the narrowing is shown as a link, but following
/// it is refused. The walk is lazy: a directory is listed when the walk
/// reaches it, so what the loop adds before then is in it.
#[test]
fn listing_and_walking_match_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn walked[fs.read, log](label: str, root: str, dir: str, follow: bool):
  for e in fs.walk(dir, follow: follow):
    if e is IoError: print(label + \" error \" + failed(root, e))
    else: print(label + \" \" + rel(root, e.path) + \" \" + e.name + \" \" + e.info.kind)

fn listed[fs.read, log](label: str, root: str, dir: str):
  r <= fs.listInfo(dir)
  if r:
    | is IoError: print(label + \" listInfo error \" + failed(root, r))
    | else:
      for e in r:
        print(label + \" listInfo \" + rel(root, e.path) + \" \" + e.name + \" \" + sized(e.info))

fn followed[fs.read, log](label: str, root: str, path: str):
  r <= fs.info(path, follow: true)
  if r:
    | is IoError: print(label + \" follow \" + rel(root, path) + \" error \" + failed(root, r))
    | else: print(label + \" follow \" + rel(root, path) + \" \" + sized(r))

fn probe[fs.read, log](label: str, root: str):
  jail = root + \"/jail\"
  <= walked(label + \" walk\", root, jail, false)
  <= walked(label + \" walk-follow\", root, jail, true)
  <= walked(label + \" walk-file\", root, jail + \"/a.txt\", false)
  <= walked(label + \" walk-missing\", root, jail + \"/missing\", false)
  <= walked(label + \" walk-link\", root, jail + \"/in\", false)
  <= listed(label, root, jail + \"/\")
  <= listed(label, root, jail + \"/out\")
  <= listed(label, root, jail + \"/missing\")
  for name in [\"in\", \"out\", \"outfile\", \"dangling\", \"b/up\", \"a.txt\", \"missing\"]:
    <= followed(label, root, jail + \"/\" + name)

fn main[fs, args, log]():
  root = rootOf()
  <= probe(\"plain\", root)
  <= probe[fs.read.under(root + \"/jail\"), log](\"jail\", root)
  // Lazy: `b` is listed when the walk reaches it, after `a.txt`.
  for e in fs.walk(\"lazy\"):
    if e is IoError: print(\"lazy error \" + failed(root, e))
    else:
      print(\"lazy \" + e.path)
      if e.name == \"a.txt\": _ <= fs.writeText(\"lazy/b/new.txt\", \"n\")
      if e.name == \"new.txt\": break
  // A walk that stops early is not an error.
  let count = 0
  for e in fs.walk(root + \"/jail\"):
    now count = count + 1
    if count == 2: break
  print(\"stopped after \" + count.text())
"
    );
    let b = build("listing", &source);
    let locked = !root_user();
    let mut expected: Vec<String> = Vec::new();
    for label in ["plain", "jail"] {
        let jailed = label == "jail";
        let walk = format!("{label} walk");
        let mut entries = vec![
            format!("{walk} jail/a.txt a.txt file"),
            format!("{walk} jail/b b dir"),
            format!("{walk} jail/b/c.txt c.txt file"),
            format!("{walk} jail/b/up up link"),
            format!("{walk} jail/dangling dangling link"),
            format!("{walk} jail/in in link"),
        ];
        if locked {
            entries.push(format!("{walk} jail/locked locked dir"));
            entries.push(format!("{walk} error permission denied permission jail/locked"));
        }
        entries.extend([
            format!("{walk} jail/out out link"),
            format!("{walk} jail/outfile outfile link"),
            format!("{walk} jail/z.txt z.txt file"),
        ]);
        expected.extend(entries);
        let follow = format!("{label} walk-follow");
        let mut entries = vec![
            format!("{follow} jail/a.txt a.txt file"),
            format!("{follow} jail/b b dir"),
            format!("{follow} jail/b/c.txt c.txt file"),
            format!("{follow} jail/b/up up dir"),
            format!("{follow} error the link leads to a directory the walk is inside isLink jail/b/up"),
            // Under a narrowing, a link that leads nowhere is refused, as
            // `fs.readTextStrict` refuses it: where it leads cannot be checked.
            if jailed {
                format!("{follow} error permission denied sandbox jail/dangling")
            } else {
                format!("{follow} jail/dangling dangling link")
            },
            format!("{follow} jail/in in dir"),
            format!("{follow} jail/in/c.txt c.txt file"),
            format!("{follow} jail/in/up up dir"),
            format!("{follow} error the link leads to a directory the walk is inside isLink jail/in/up"),
        ];
        if locked {
            entries.push(format!("{follow} jail/locked locked dir"));
            entries.push(format!("{follow} error permission denied permission jail/locked"));
        }
        if jailed {
            entries.extend([
                format!("{follow} error permission denied sandbox jail/out"),
                format!("{follow} error permission denied sandbox jail/outfile"),
            ]);
        } else {
            entries.extend([
                format!("{follow} jail/out out dir"),
                format!("{follow} jail/out/secret.txt secret.txt file"),
                format!("{follow} jail/outfile outfile file"),
            ]);
        }
        entries.push(format!("{follow} jail/z.txt z.txt file"));
        expected.extend(entries);
        expected.push(format!("{label} walk-file error not a directory notDir jail/a.txt"));
        expected.push(format!("{label} walk-missing error not found notFound jail/missing"));
        expected.extend([
            format!("{label} walk-link jail/in/c.txt c.txt file"),
            format!("{label} walk-link jail/in/up up link"),
        ]);
        let list = format!("{label} listInfo");
        expected.extend([
            format!("{list} jail/a.txt a.txt file 5"),
            format!("{list} jail/b b dir"),
            format!("{list} jail/dangling dangling link 7"),
            format!("{list} jail/in in link 1"),
        ]);
        if locked {
            expected.push(format!("{list} jail/locked locked dir"));
        }
        expected.extend([
            format!("{list} jail/out out link 10"),
            format!("{list} jail/outfile outfile link 21"),
            format!("{list} jail/z.txt z.txt file 2"),
        ]);
        if jailed {
            expected.push(format!("{list} error permission denied sandbox jail/out"));
        } else {
            expected.push(format!("{list} jail/out/secret.txt secret.txt file 6"));
        }
        expected.push(format!("{list} error not found notFound jail/missing"));
        let follow = format!("{label} follow");
        expected.push(format!("{follow} jail/in dir"));
        if jailed {
            expected.extend([
                format!("{follow} jail/out error permission denied sandbox jail/out"),
                format!("{follow} jail/outfile error permission denied sandbox jail/outfile"),
            ]);
        } else {
            expected.extend([format!("{follow} jail/out dir"), format!("{follow} jail/outfile file 6")]);
        }
        expected.extend([
            if jailed {
                format!("{follow} jail/dangling error permission denied sandbox jail/dangling")
            } else {
                format!("{follow} jail/dangling error not found notFound jail/dangling")
            },
            format!("{follow} jail/b/up dir"),
            format!("{follow} jail/a.txt file 5"),
            format!("{follow} jail/missing error not found notFound jail/missing"),
        ]);
    }
    expected.extend(lines(&["lazy lazy/a.txt", "lazy lazy/b", "lazy lazy/b/new.txt", "stopped after 2"]));
    let restore = |root: &Path, label: &str| {
        if locked {
            chmod(&root.join("jail/locked"), 0o755);
        }
        assert_eq!(names(&root.join("outside")), ["secret.txt"], "{label}: outside");
        assert_eq!(names(&root.join("lazy/b")), ["new.txt"], "{label}: lazy");
    };
    same("listing", &b, listing_tree, &expected, restore);
}

/// The tree the copy program works in, under `root`:
/// 1. `src.txt`, "hello", mode 0751, which umask 077 would change, last
///    modified in 2000; `big.bin`, over 3 MB; `empty.txt`, mode 0604;
///    `suid.txt`, mode 4755; `locked.txt`, mode 000 (not for root);
///    `old.txt`, "old", mode 0640; `ro.txt`, mode 0444; `flagged.txt`,
///    last modified in 2000, with the `hidden` flag on macOS;
/// 2. `dir/`; `ro/`, mode 0555 (not for root); `fifo`, a FIFO; `sock`, a
///    socket;
/// 3. `hard.txt`, a hard link to `src.txt`; `link-src`, a link to
///    `src.txt`; `link-dst`, a link to `target.txt`; `dangling`, a link to
///    `nowhere`;
/// 4. `jail/`, the narrowing, with `in.txt`, `link-out` (to
///    `outside/secret.txt`) and `out-dir` (to `outside/`); `outside/` with
///    `secret.txt`.
fn copy_tree(root: &Path) {
    write(&root.join("src.txt"), "hello");
    chmod(&root.join("src.txt"), 0o751);
    old_time(&root.join("src.txt"));
    write(&root.join("flagged.txt"), "flagged");
    old_time(&root.join("flagged.txt"));
    #[cfg(target_os = "macos")]
    {
        let st = Command::new("chflags").arg("hidden").arg(root.join("flagged.txt")).status().unwrap();
        assert!(st.success(), "chflags hidden");
    }
    socket(&root.join("sock"));
    write(&root.join("big.bin"), big());
    write(&root.join("empty.txt"), "");
    chmod(&root.join("empty.txt"), 0o604);
    write(&root.join("suid.txt"), "s");
    chmod(&root.join("suid.txt"), 0o4755);
    write(&root.join("old.txt"), "old");
    chmod(&root.join("old.txt"), 0o640);
    write(&root.join("ro.txt"), "read only");
    chmod(&root.join("ro.txt"), 0o444);
    write(&root.join("target.txt"), "target");
    std::fs::create_dir(root.join("dir")).unwrap();
    mkfifo(&root.join("fifo"));
    std::fs::hard_link(root.join("src.txt"), root.join("hard.txt")).unwrap();
    symlink("src.txt", &root.join("link-src"));
    symlink("target.txt", &root.join("link-dst"));
    symlink("nowhere", &root.join("dangling"));
    std::fs::create_dir_all(root.join("jail")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    write(&root.join("jail/in.txt"), "in");
    write(&root.join("outside/secret.txt"), "secret");
    symlink("../outside/secret.txt", &root.join("jail/link-out"));
    symlink("../outside", &root.join("jail/out-dir"));
    if !root_user() {
        write(&root.join("locked.txt"), "locked");
        chmod(&root.join("locked.txt"), 0o000);
        std::fs::create_dir(root.join("ro")).unwrap();
        chmod(&root.join("ro"), 0o555);
    }
}

/// 2000-01-01, as `path`'s modification time: a copy's is the time it was
/// made, so the copy is newer.
fn old_time(path: &Path) {
    let time = UNIX_EPOCH + Duration::from_secs(946_684_800);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

/// A socket at `path`, bound through a link to its directory under the
/// temporary directory, since a socket's path may be only about 100 bytes
/// long and `path` may be longer.
fn socket(path: &Path) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let short = std::env::temp_dir().join(format!("lsc-fs-more-{}-{n}", std::process::id()));
    let _ = std::fs::remove_file(&short);
    symlink(path.parent().unwrap(), &short);
    let bound = std::os::unix::net::UnixListener::bind(short.join(path.file_name().unwrap()));
    std::fs::remove_file(&short).unwrap();
    drop(bound.unwrap());
    assert!(std::fs::symlink_metadata(path).is_ok(), "no socket at {}", path.display());
}

/// Over 3 MB that no two blocks of repeat, so a short or misplaced write
/// shows.
fn big() -> Vec<u8> {
    let mut state: u32 = 0x1234_5678;
    (0..3 * 1024 * 1024 + 17)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect()
}

/// Where `path`'s first block is on the device (F_LOG2PHYS_EXT, through
/// the system's perl: the tests have no libc). Two files at one offset
/// share that block, so one is a clone of the other. The file is
/// flushed first, since unwritten data has no block yet.
#[cfg(target_os = "macos")]
fn device_offset(path: &Path) -> i64 {
    std::fs::File::open(path).unwrap().sync_all().unwrap();
    let script = r#"open(my $h, "<", $ARGV[0]) or die "open: $!";
my $b = pack("l< q< q<", 0, 4096, 0);
defined(fcntl($h, 65, $b)) or die "fcntl: $!";
print((unpack("l< q< q<", $b))[2]);"#;
    let out = Command::new("/usr/bin/perl").arg("-e").arg(script).arg(path).output().unwrap();
    assert!(out.status.success(), "{}: {}", path.display(), text(&out.stderr));
    text(&out.stdout).trim().parse().unwrap()
}

/// `fs.copyFile` copies the bytes and the mode bits (never set-user-ID,
/// set-group-ID or sticky, and never less the umask), follows a link at
/// `from` and never one at `to`, refuses to write over anything unless
/// `overwrite: true`, and then refuses a directory, a link and the source
/// itself. Neither the source's times nor (macOS) its file flags are
/// copied, a macOS clone's included: the copy is modified now. A FIFO, a
/// socket and a source that cannot be read are refused. On macOS a new
/// native copy shares the source's blocks. An error names the
/// path it is about: `to` for one at the destination. Under `fs.under`
/// both paths are checked, each resolved.
#[test]
fn copy_file_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn copied[fs, log](label: str, root: str, from: str, to: str, overwrite: bool):
  r <= fs.copyFile(from, to, overwrite: overwrite)
  print(label + \": \" + done(root, r))

fn shown[fs.read, log](root: str, path: str):
  info <= fs.info(path)
  text <= fs.readTextStrict(path)
  if info is FileInfo and text is str:
    print(\"  \" + rel(root, path) + \" \" + info.kind + \" \" + info.mode.text() + \" \" + text)

// A copy is modified when it is made; its source in 2000.
fn newer[fs.read, log](root: str, from: str, path: str):
  source <= fs.info(from)
  copy <= fs.info(path)
  if source is FileInfo and copy is FileInfo:
    later = copy.modifiedNs > source.modifiedNs and copy.modified > source.modified
    print(\"  \" + rel(root, path) + \" newer than \" + rel(root, from) + \": \" + (if later: \"true\" else: \"false\"))

fn jailed[fs, log](root: str):
  jail = root + \"/jail\"
  <= copied(\"jail inside\", root, jail + \"/in.txt\", jail + \"/copy.txt\", false)
  <= copied(\"jail from outside\", root, root + \"/outside/secret.txt\", jail + \"/x.txt\", false)
  <= copied(\"jail to outside\", root, jail + \"/in.txt\", root + \"/outside/x.txt\", false)
  <= copied(\"jail from a link out\", root, jail + \"/link-out\", jail + \"/y.txt\", false)
  <= copied(\"jail through a link out\", root, jail + \"/in.txt\", jail + \"/out-dir/x.txt\", false)
  <= copied(\"jail over a link out\", root, jail + \"/in.txt\", jail + \"/link-out\", true)
  <= copied(\"jail missing\", root, jail + \"/missing\", jail + \"/z.txt\", false)
  <= copied(\"jail to a missing parent\", root, jail + \"/in.txt\", jail + \"/missing/z.txt\", false)

fn main[fs, args, log]():
  root = rootOf()
  <= copied(\"new\", root, root + \"/src.txt\", root + \"/new.txt\", false)
  <= shown(root, root + \"/new.txt\")
  <= newer(root, root + \"/src.txt\", root + \"/new.txt\")
  <= copied(\"flagged\", root, root + \"/flagged.txt\", root + \"/flagged-copy.txt\", false)
  <= newer(root, root + \"/flagged.txt\", root + \"/flagged-copy.txt\")
  <= copied(\"over without overwrite\", root, root + \"/src.txt\", root + \"/old.txt\", false)
  <= shown(root, root + \"/old.txt\")
  <= copied(\"over\", root, root + \"/src.txt\", root + \"/old.txt\", true)
  <= shown(root, root + \"/old.txt\")
  <= newer(root, root + \"/src.txt\", root + \"/old.txt\")
  <= copied(\"over read-only\", root, root + \"/src.txt\", root + \"/ro.txt\", true)
  <= copied(\"big\", root, root + \"/big.bin\", root + \"/big-copy.bin\", false)
  <= copied(\"empty\", root, root + \"/empty.txt\", root + \"/empty-copy.txt\", false)
  <= shown(root, root + \"/empty-copy.txt\")
  <= copied(\"set-user-ID\", root, root + \"/suid.txt\", root + \"/suid-copy.txt\", false)
  <= shown(root, root + \"/suid-copy.txt\")
  <= copied(\"from a link\", root, root + \"/link-src\", root + \"/from-link.txt\", false)
  <= shown(root, root + \"/from-link.txt\")
  <= copied(\"to a link\", root, root + \"/src.txt\", root + \"/link-dst\", false)
  <= copied(\"over a link\", root, root + \"/src.txt\", root + \"/link-dst\", true)
  <= copied(\"to a dangling link\", root, root + \"/src.txt\", root + \"/dangling\", false)
  <= copied(\"over a dangling link\", root, root + \"/src.txt\", root + \"/dangling\", true)
  <= copied(\"from a directory\", root, root + \"/dir\", root + \"/x.txt\", false)
  <= copied(\"to a directory\", root, root + \"/src.txt\", root + \"/dir\", false)
  <= copied(\"over a directory\", root, root + \"/src.txt\", root + \"/dir\", true)
  <= copied(\"from a FIFO\", root, root + \"/fifo\", root + \"/x.txt\", false)
  <= copied(\"over a FIFO\", root, root + \"/src.txt\", root + \"/fifo\", true)
  <= copied(\"from a socket\", root, root + \"/sock\", root + \"/x.txt\", false)
  <= copied(\"to a socket\", root, root + \"/src.txt\", root + \"/sock\", false)
  <= copied(\"over a socket\", root, root + \"/src.txt\", root + \"/sock\", true)
  <= copied(\"unreadable\", root, root + \"/locked.txt\", root + \"/x.txt\", false)
  <= copied(\"into a read-only directory\", root, root + \"/src.txt\", root + \"/ro/x.txt\", false)
  <= copied(\"onto itself\", root, root + \"/src.txt\", root + \"/src.txt\", true)
  <= copied(\"onto a hard link\", root, root + \"/src.txt\", root + \"/hard.txt\", true)
  <= copied(\"missing\", root, root + \"/missing\", root + \"/x.txt\", false)
  <= copied(\"to a missing parent\", root, root + \"/src.txt\", root + \"/missing/x.txt\", false)
  <= copied(\"under a file\", root, root + \"/src.txt\", root + \"/src.txt/x.txt\", false)
  <= copied(\"empty from\", root, \"\", root + \"/x.txt\", false)
  <= copied(\"empty to\", root, root + \"/src.txt\", \"\", false)
  <= copied(\"relative\", root, \"src.txt\", \"rel.txt\", false)
  <= shown(root, root + \"/rel.txt\")
  if args.list().length() > 99: return
  <= jailed[fs.under(root + \"/jail\"), log](root)
"
    );
    let b = build("copy", &source);
    let unprivileged = !root_user();
    let mut expected = lines(&[
        "new: ok",
        "  new.txt file 489 hello",
        "  new.txt newer than src.txt: true",
        "flagged: ok",
        "  flagged-copy.txt newer than flagged.txt: true",
        "over without overwrite: already exists exists old.txt",
        "  old.txt file 416 old",
        "over: ok",
        "  old.txt file 489 hello",
        "  old.txt newer than src.txt: true",
    ]);
    if unprivileged {
        expected.push("over read-only: permission denied permission ro.txt".into());
    } else {
        expected.push("over read-only: ok".into());
    }
    expected.extend(lines(&[
        "big: ok",
        "empty: ok",
        "  empty-copy.txt file 388 ",
        "set-user-ID: ok",
        "  suid-copy.txt file 493 s",
        "from a link: ok",
        "  from-link.txt file 489 hello",
        "to a link: already exists exists link-dst",
        "over a link: is a symbolic link isLink link-dst",
        "to a dangling link: already exists exists dangling",
        "over a dangling link: is a symbolic link isLink dangling",
        "from a directory: is a directory isDir dir",
        "to a directory: already exists exists dir",
        "over a directory: is a directory isDir dir",
        "from a FIFO: not a regular file invalid fifo",
        "over a FIFO: not a regular file invalid fifo",
        "from a socket: not a regular file invalid sock",
        "to a socket: already exists exists sock",
        "over a socket: not a regular file invalid sock",
    ]));
    if unprivileged {
        expected.extend(lines(&[
            "unreadable: permission denied permission locked.txt",
            "into a read-only directory: permission denied permission ro/x.txt",
        ]));
    } else {
        // Root's tree has neither.
        expected.extend(lines(&[
            "unreadable: not found notFound locked.txt",
            "into a read-only directory: not found notFound ro/x.txt",
        ]));
    }
    expected.extend(lines(&[
        "onto itself: the source and the destination are the same file invalid src.txt",
        "onto a hard link: the source and the destination are the same file invalid hard.txt",
        "missing: not found notFound missing",
        "to a missing parent: not found notFound missing/x.txt",
        "under a file: not found notFound src.txt/x.txt",
        "empty from: the path is empty notFound ",
        "empty to: the path is empty notFound ",
        "relative: ok",
        "  rel.txt file 489 hello",
        "jail inside: ok",
        "jail from outside: permission denied sandbox outside/secret.txt",
        "jail to outside: permission denied sandbox outside/x.txt",
        "jail from a link out: permission denied sandbox jail/link-out",
        "jail through a link out: permission denied sandbox jail/out-dir/x.txt",
        "jail over a link out: is a symbolic link isLink jail/link-out",
        "jail missing: not found notFound jail/missing",
        "jail to a missing parent: not found notFound jail/missing/z.txt",
    ]));
    let check = |root: &Path, label: &str| {
        let read =
            |name: &str| std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{label}: {name}: {e}"));
        assert_eq!(read("new.txt"), b"hello", "{label}");
        assert_eq!(mode(&root.join("new.txt")), 0o751, "{label}: the mode, not less the umask");
        assert_eq!(read("old.txt"), b"hello", "{label}");
        assert_eq!(mode(&root.join("old.txt")), 0o751, "{label}: overwrite sets the mode");
        assert!(read("big-copy.bin") == big(), "{label}: big-copy.bin differs");
        assert_eq!(mode(&root.join("suid-copy.txt")), 0o755, "{label}: no set-user-ID");
        assert!(std::fs::symlink_metadata(root.join("from-link.txt")).unwrap().is_file(), "{label}");
        assert_eq!(read("target.txt"), b"target", "{label}: a link at `to` is never followed");
        assert!(!root.join("nowhere").exists(), "{label}: a dangling link at `to` is never followed");
        assert_eq!(read("hard.txt"), b"hello", "{label}: same file");
        assert_eq!(read("src.txt"), b"hello", "{label}: same file");
        assert_eq!(names(&root.join("dir")), Vec::<String>::new(), "{label}");
        assert_eq!(names(&root.join("outside")), ["secret.txt"], "{label}: outside");
        assert_eq!(read("outside/secret.txt"), b"secret", "{label}");
        assert_eq!(names(&root.join("jail")), ["copy.txt", "in.txt", "link-out", "out-dir"], "{label}: jail");
        assert!(!root.join("x.txt").exists(), "{label}: a failed copy leaves nothing");
        assert_eq!(read("flagged-copy.txt"), b"flagged", "{label}");
        #[cfg(target_os = "macos")]
        {
            use std::os::macos::fs::MetadataExt;
            let flags = std::fs::metadata(root.join("flagged-copy.txt")).unwrap().st_flags();
            assert_eq!(flags & !0x20, 0, "{label}: the copy has the source's flags: {flags:#x}");
        }
        assert!(std::fs::symlink_metadata(root.join("fifo")).unwrap().file_type().is_fifo(), "{label}");
        assert!(std::fs::symlink_metadata(root.join("sock")).unwrap().file_type().is_socket(), "{label}");
        #[cfg(target_os = "macos")]
        if label == "native" {
            let (from, copy) = (root.join("big.bin"), root.join("big-copy.bin"));
            assert_eq!(
                device_offset(&copy),
                device_offset(&from),
                "{label}: a new copy on APFS is a clone, sharing the source's blocks"
            );
        }
        assert!(
            !names(root).iter().any(|n| n.starts_with(".lsc-copy-")),
            "{label}: a clone's name is left: {:?}",
            names(root)
        );
        if unprivileged {
            assert_eq!(read("ro.txt"), b"read only", "{label}");
            assert_eq!(names(&root.join("ro")), Vec::<String>::new(), "{label}: ro");
            chmod(&root.join("ro"), 0o755);
            chmod(&root.join("locked.txt"), 0o644);
        }
    };
    same("copy", &b, copy_tree, &expected, check);
}

/// A file flag set on the source while `fs.copyFile` runs never stays on
/// the copy: perl sets and clears
/// `hidden` (chflags, 34) as 500 new native copies are made, which without
/// the clone's own check kept it on many of them. macOS only: Linux has no
/// clone and no such flags.
#[cfg(target_os = "macos")]
#[test]
fn a_flag_set_during_a_copy_never_stays_on_it() {
    use std::os::macos::fs::MetadataExt;
    let source = r#"fn main[fs, args, log]():
  let root = ""
  for a in args.list(): now root = a
  let failed = 0
  let i = 0
  while i < 500:
    r <= fs.copyFile(root + "/src", root + f'/out/c${i}')
    if r is IoError: now failed = failed.add(1, saturate)
    now i = i.add(1, saturate)
  print(f'failed ${failed}')
"#;
    // It ends when killed, or after 60 seconds if this test dies first.
    let toggle = r#"my ($p, $end, $set) = ($ARGV[0], time + 60, 0);
while (time < $end) {
  $set = $set ? 0 : 32768;
  syscall(34, $p, $set) == 0 or die "chflags: $!";
  select(undef, undef, undef, 0.00005);
}"#;
    let b = build("flag-race", source);
    let root = fresh("flag-race");
    write(&root.join("src"), "data");
    std::fs::create_dir(root.join("out")).unwrap();
    let mut toggler =
        Command::new("/usr/bin/perl").arg("-e").arg(toggle).arg(root.join("src")).spawn().unwrap();
    // Copies made before the first change would show nothing: at 10 seconds
    // with none seen, the test fails.
    let mut changing = false;
    for _ in 0..1000 {
        if std::fs::metadata(root.join("src")).unwrap().st_flags() != 0 {
            changing = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = changing.then(|| run(&[&b.native], &root));
    let still = toggler.try_wait().unwrap().is_none();
    let _ = toggler.kill();
    let _ = toggler.wait();
    let out = out.expect("perl never set the flag");
    assert!(still, "perl stopped setting the flag while the copies ran");
    assert_eq!(text(&out.stdout), "failed 0\n", "{}", text(&out.stderr));
    let copies = names(&root.join("out"));
    assert!(!copies.iter().any(|n| n.starts_with(".lsc-copy-")), "a clone's name is left: {copies:?}");
    assert_eq!(copies.len(), 500);
    let kept = copies
        .iter()
        .filter(|n| std::fs::metadata(root.join("out").join(n)).unwrap().st_flags() & !0x20 != 0)
        .count();
    assert_eq!(kept, 0, "{kept} of 500 copies kept the flag set on the source as they were made");
}

/// `fs.makeTempDir(prefix, dir: d)` and `fs.makeTempFile(prefix, dir: d)`
/// make the new directory (0700) or file (0600) in `d`, resolved, which
/// must exist; an error names `d`. Under `fs.under`, `d` must lie inside
/// once resolved.
#[test]
fn make_temp_in_a_directory_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn made[fs, log](label: str, root: str, r: str | IoError, dir: str):
  if r:
    | is IoError: print(label + \": \" + failed(root, r))
    | else:
      info <= fs.info(r)
      if info is FileInfo:
        print(label + \": \" + r.startsWith(dir + \"/t-\").text() + \" \" + info.kind + \" \" + info.mode.text())

fn temps[fs, log](label: str, root: str, dir: str, shown: str):
  d <= fs.makeTempDir(\"t-\", dir: dir)
  <= made(label + \" dir\", root, d, shown)
  f <= fs.makeTempFile(\"t-\", dir: dir)
  <= made(label + \" file\", root, f, shown)

fn jailed[fs, log](root: str):
  <= temps(\"jail inside\", root, root + \"/jail\", root + \"/jail\")
  <= temps(\"jail outside\", root, root + \"/outside\", root + \"/outside\")
  <= temps(\"jail through a link out\", root, root + \"/jail/out\", root + \"/outside\")
  <= temps(\"jail missing\", root, root + \"/jail/missing\", \"\")

fn main[fs, args, log]():
  root = rootOf()
  <= temps(\"plain\", root, root + \"/plain\", root + \"/plain\")
  <= temps(\"relative\", root, \"plain\", root + \"/plain\")
  <= temps(\"through a link\", root, root + \"/link\", root + \"/plain\")
  <= temps(\"missing\", root, root + \"/missing\", \"\")
  <= temps(\"a file\", root, root + \"/file.txt\", \"\")
  <= temps(\"a dangling link\", root, root + \"/dangling\", \"\")
  <= temps(\"empty\", root, \"\", \"\")
  if args.list().length() > 99: return
  <= jailed[fs.under(root + \"/jail\"), log](root)
"
    );
    let b = build("temp", &source);
    let fixture = |root: &Path| {
        for dir in ["plain", "jail", "outside"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        write(&root.join("file.txt"), "f");
        symlink("plain", &root.join("link"));
        symlink("nowhere", &root.join("dangling"));
        symlink("../outside", &root.join("jail/out"));
    };
    let mut expected = Vec::new();
    for (label, ok, error) in [
        ("plain", true, ""),
        ("relative", true, ""),
        ("through a link", true, ""),
        ("missing", false, "not found notFound missing"),
        // ENOTDIR is "not found", as for every path under a file.
        ("a file", false, "not found notFound file.txt"),
        ("a dangling link", false, "not found notFound dangling"),
        ("empty", false, "the path is empty notFound "),
        ("jail inside", true, ""),
        ("jail outside", false, "permission denied sandbox outside"),
        ("jail through a link out", false, "permission denied sandbox jail/out"),
        ("jail missing", false, "not found notFound jail/missing"),
    ] {
        if ok {
            expected.push(format!("{label} dir: true dir 448"));
            expected.push(format!("{label} file: true file 384"));
        } else {
            expected.push(format!("{label} dir: {error}"));
            expected.push(format!("{label} file: {error}"));
        }
    }
    let check = |root: &Path, label: &str| {
        assert_eq!(names(&root.join("plain")).len(), 6, "{label}: plain");
        assert_eq!(names(&root.join("jail")).len(), 3, "{label}: jail");
        assert_eq!(names(&root.join("outside")), Vec::<String>::new(), "{label}: outside");
        assert!(!root.join("nowhere").exists(), "{label}: dangling");
    };
    same("temp", &b, fixture, &expected, check);
}

/// `modifiedNs` is the modification time in nanoseconds since the epoch,
/// where `modified` is whole seconds (rounded down, before 1970 too); with
/// `follow: true` it is the file a link leads to.
#[test]
fn modified_ns_matches_native() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn times[fs.read, log](root: str, name: str, follow: bool):
  r <= fs.info(root + \"/\" + name, follow: follow)
  if r:
    | is IoError: print(name + \": \" + failed(root, r))
    | else: print(name + \" \" + r.kind + \" \" + r.modified.text() + \" \" + r.modifiedNs.text())

fn main[fs, args, log]():
  root = rootOf()
  <= times(root, \"a\", false)
  <= times(root, \"b\", false)
  <= times(root, \"c\", false)
  <= times(root, \"link\", true)
"
    );
    let b = build("times", &source);
    let at = |path: &Path, time: SystemTime| {
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    };
    let fixture = |root: &Path| {
        for name in ["a", "b", "c"] {
            write(&root.join(name), name);
        }
        at(&root.join("a"), UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789));
        at(&root.join("b"), UNIX_EPOCH - Duration::from_millis(1_500));
        at(&root.join("c"), UNIX_EPOCH + Duration::from_secs(1_700_000_000));
        symlink("a", &root.join("link"));
    };
    let expected = lines(&[
        "a file 1700000000 1700000000123456789",
        "b file -2 -1500000000",
        "c file 1700000000 1700000000000000000",
        "link file 1700000000 1700000000123456789",
    ]);
    same("times", &b, fixture, &expected, |_, _| {});
}

/// Linux only, on a tmpfs, which holds any time: a time whose seconds
/// alone pass `int`'s range, but not with its nanoseconds, is exact, as
/// node's is, and one further back is `int`'s least. macOS's file systems
/// hold no such time.
#[cfg(target_os = "linux")]
#[test]
fn modified_ns_at_the_edge_of_the_range_matches_native() {
    use std::os::unix::fs::MetadataExt;
    if !node_available() || !Path::new("/dev/shm").is_dir() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  for name in [\"edge\", \"past\"]:
    r <= fs.info(root + \"/\" + name)
    if r is IoError: print(name + \": \" + failed(root, r))
    else: print(name + \" \" + r.modified.text() + \" \" + r.modifiedNs.text())
"
    );
    let b = build("edge", &source);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = PathBuf::from("/dev/shm").join(format!("lsc-fs-more-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let at = |name: &str, back: Duration| {
        write(&root.join(name), name);
        std::fs::File::options()
            .write(true)
            .open(root.join(name))
            .unwrap()
            .set_modified(UNIX_EPOCH - back)
            .unwrap();
    };
    // -9223372037 s and 200000000 ns, and -9223372038 s and 999999999 ns.
    at("edge", Duration::new(9_223_372_036, 800_000_000));
    at("past", Duration::new(9_223_372_037, 1));
    let held = std::fs::metadata(root.join("edge")).unwrap();
    if (held.mtime(), held.mtime_nsec()) != (-9_223_372_037, 200_000_000) {
        std::fs::remove_dir_all(&root).unwrap();
        eprintln!("/dev/shm does not hold the time; skipped");
        return;
    }
    let node = node();
    let mut outputs = Vec::new();
    for program in [
        vec![b.native.as_path()],
        vec![node.as_path(), b.node.as_path()],
        vec![node.as_path(), b.poisoned.as_path()],
    ] {
        let out = run(&program, &root);
        outputs.push((text(&out.stdout), text(&out.stderr), out.status.code()));
    }
    std::fs::remove_dir_all(&root).unwrap();
    let expected = "edge -9223372037 -9223372036800000000\npast -9223372038 -9223372036854775808\n";
    for (output, stderr, code) in &outputs {
        assert_eq!(output, expected, "standard error: {stderr}");
        assert_eq!(*code, Some(0), "{stderr}");
    }
}

/// A `FileInfo` literal, as a test's fake, builds natively and on node
/// with every field given; one that leaves out `modifiedNs` is an error
/// that names it (no default of 0 since the release after 2026-11). Its
/// `modifiedMs` (friction log, docs item 7) is derived from `modified`,
/// as the real one would read. One that leaves out `allocatedBytes`, as
/// every literal written before it came does, compiles and gives null,
/// not 0; one that gives it keeps it.
#[test]
fn a_file_info_literal_gives_every_field() {
    if !node_available() {
        return;
    }
    let source = "fn fake(size: int in 0..100) -> FileInfo:
  FileInfo(kind: \"file\", mode: 0o644, mine: true, size: size, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000, uid: 1000, gid: 1000, links: 1, changedNs: 0)

fn main[log]():
  old = fake(3)
  print(old.kind + \" \" + old.size.text() + \" \" + old.modified.text() + \" \" + old.modifiedNs.text())
  given = FileInfo(modifiedNs: 7, kind: \"dir\", mode: 0o700, mine: false, size: 0, modified: 0, device: 1, inode: 3, rootOwned: true, uid: 0, gid: 0, links: 2, changedNs: 7)
  print(given.kind + \" \" + given.modifiedNs.text() + \" \" + given.rootOwned.text())
  print(old == fake(3))
  print(old == given)
  print(old)
  print(old.allocatedBytes == null)
  print(old.allocatedBytes ?: -1)
  held = FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 3, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000, uid: 1000, gid: 1000, links: 1, changedNs: 0, allocatedBytes: 4096)
  print(held.allocatedBytes ?: -1)
  print(held == old)
  empty = FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 0, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000, uid: 1000, gid: 1000, links: 1, changedNs: 0, allocatedBytes: 0)
  print(empty.allocatedBytes == null)
  print(empty.allocatedBytes ?: -1)
";
    let b = build("file-info-literal", source);
    let expected = lines(&[
        "file 3 5 5000000000",
        "dir 7 true",
        "true",
        "false",
        "FileInfo(kind: \"file\", mode: 420, mine: true, size: 3, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000, modifiedMs: 5000, uid: 1000, gid: 1000, links: 1, changedNs: 0, allocatedBytes: null)",
        "true",
        "-1",
        "4096",
        "false",
        "false",
        "0",
    ]);
    same("file-info-literal", &b, |_| {}, &expected, |_, _| {});
    let stderr = rejected(
        "file-info-no-ns",
        "fn fake() -> FileInfo:\n  FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 1, modified: 5, device: 1, inode: 2, rootOwned: false)\n\nfn main[log]():\n  print(fake().size)\n",
    );
    assert!(stderr.contains("error: `FileInfo` needs field `modifiedNs`"), "{stderr}");
    assert!(stderr.contains("help: `modifiedNs` is the time of the last change in nanoseconds"), "{stderr}");
    let stderr = rejected(
        "file-info-no-uid",
        "fn fake() -> FileInfo:\n  FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 1, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000)\n\nfn main[log]():\n  print(fake().size)\n",
    );
    assert!(stderr.contains("error: `FileInfo` needs field `uid`"), "{stderr}");
    assert!(stderr.contains("help: a `FileInfo` gives the owner and group ids"), "{stderr}");
}

/// The three files `allocated_bytes_is_st_blocks_times_512` reads: `empty`,
/// with no bytes; `regular`, 64 KiB written; and `sparse`, one byte
/// written 64 MiB in, after a seek over a hole. Each is synced, so its
/// st_blocks no longer moves (ext4's delayed allocation, XFS's speculative
/// preallocation) between the program's read and the test's.
fn allocated_tree(root: &Path) {
    use std::io::{Seek, SeekFrom, Write};
    let empty = std::fs::File::create(root.join("empty")).unwrap();
    empty.sync_all().unwrap();
    let mut regular = std::fs::File::create(root.join("regular")).unwrap();
    regular.write_all(&vec![b'r'; 65536]).unwrap();
    regular.sync_all().unwrap();
    let mut sparse = std::fs::File::create(root.join("sparse")).unwrap();
    sparse.seek(SeekFrom::Start(64 << 20)).unwrap();
    sparse.write_all(b"s").unwrap();
    sparse.sync_all().unwrap();
}

/// `FileInfo.allocatedBytes` is st_blocks times 512, the same from
/// `fs.info` (lstat), `fs.info(follow: true)` (stat), `fs.listInfo`
/// (fstatat) and a held file's `f.info()` (fstat), natively, on node and
/// on node poisoned: each is the test's own `st_blocks * 512` of the same
/// file, read after the run. An empty file gives 0, not null; a regular
/// file of 64 KiB gives more than 0; and a sparse file, where the file
/// system holds the hole, gives less than its size (a file system without
/// holes is said on standard error, and its sparse file is checked only
/// against st_blocks).
#[test]
fn allocated_bytes_is_st_blocks_times_512() {
    use std::os::unix::fs::MetadataExt;
    if !node_available() {
        return;
    }
    let source = r#"fn rootOf[args]() -> str:
  let root = ""
  for a in args.list():
    now root = a
  root

fn shown(label: str, found: FileInfo | IoError) -> str:
  if found is IoError: return label + " error " + found.message
  if found.allocatedBytes == null: return label + " null"
  label + " " + (found.allocatedBytes ?: -1).text()

fn main[fs, args, log]():
  root = rootOf()
  listed <= fs.listInfo(root)
  for name in ["empty", "regular", "sparse"]:
    path = root + "/" + name
    info <= fs.info(path)
    if info is FileInfo: print(name + " size " + info.size.text())
    print(name + " " + shown("info", info))
    followed <= fs.info(path, follow: true)
    print(name + " " + shown("follow", followed))
    if listed is IoError:
      print(name + " listInfo error " + listed.message)
    else:
      for entry in listed:
        if entry.name == name: print(name + " " + shown("listInfo", entry.info))
    f <= fs.open(path)
    if f is IoError:
      print(name + " open error " + f.message)
    else:
      held <= f.info()
      print(name + " " + shown("handle", held))
      _ <= now f.close()
"#;
    let b = build("allocated-bytes", source);
    let node = node();
    for (label, program) in [
        ("native", vec![b.native.as_path()]),
        ("node", vec![node.as_path(), b.node.as_path()]),
        ("poisoned", vec![node.as_path(), b.poisoned.as_path()]),
    ] {
        let root = fresh(&format!("allocated-bytes-{label}"));
        allocated_tree(&root);
        let out = run(&program, &root);
        assert!(out.status.success(), "{label}: {:?}: {}", out.status, text(&out.stderr));
        let mut expected = Vec::new();
        let mut allocated = std::collections::HashMap::new();
        for name in ["empty", "regular", "sparse"] {
            let m = std::fs::symlink_metadata(root.join(name)).unwrap();
            let bytes = m.blocks() * 512;
            allocated.insert(name, (bytes, m.len()));
            expected.push(format!("{name} size {}", m.len()));
            for how in ["info", "follow", "listInfo", "handle"] {
                expected.push(format!("{name} {how} {bytes}"));
            }
        }
        assert_eq!(
            text(&out.stdout).lines().collect::<Vec<_>>(),
            expected,
            "{label}: standard output (stderr: {})",
            text(&out.stderr)
        );
        assert_eq!(allocated["empty"], (0, 0), "{label}: the empty file");
        assert!(allocated["regular"].0 > 0, "{label}: the regular file: {:?}", allocated["regular"]);
        let (sparse, size) = allocated["sparse"];
        assert_eq!(size, (64 << 20) + 1, "{label}: the sparse file's size");
        if sparse < size {
            assert!(sparse > 0, "{label}: the sparse file holds a byte: {sparse}");
        } else {
            eprintln!("{label}: the file system holds no hole: the sparse file gives {sparse} of {size}");
        }
    }
}

/// A local value named `fs`, as a parameter or a binding, whose own type
/// has methods named as S2-01's operations: `fs.walk(d)`, `fs.copyFile(a,
/// b)`, `fs.info(a)`, `fs.makeTempDir(a)`, `fs.makeTempFile(a)` and
/// `fs.listInfo(a)` are the `fs` capability's calls, which the parser gives
/// their options, as it gives `fs.open`'s, so each is a compile error that
/// says to rename the local, with a label or without (S2-01 called the
/// local's method instead, until the release after 2026-11). `fs.acl(a)`
/// too, which takes no option.
#[test]
fn a_local_fs_cannot_take_the_fs_operations_names() {
    let methods = "struct Tree:
  n: str

  fn walk(self, d: str) -> str: d + self.n

  fn copyFile(self, a: str, b: str) -> str: a + b

  fn info(self, a: str) -> str: a

  fn makeTempDir(self, a: str) -> str: a

  fn makeTempFile(self, a: str) -> str: a

  fn listInfo(self, a: str) -> str: a

  fn acl(self, a: str) -> str: a
";
    for (name, call) in [
        ("walk", "fs.walk(\"w\")"),
        ("copyFile", "fs.copyFile(\"c\", \"f\")"),
        ("info", "fs.info(\"i\")"),
        ("makeTempDir", "fs.makeTempDir(\"d\")"),
        ("makeTempFile", "fs.makeTempFile(\"f\")"),
        ("listInfo", "fs.listInfo(\"l\")"),
        ("acl", "fs.acl(\"a\")"),
        ("walk", "fs.walk(\"w\", follow: true)"),
    ] {
        for (shape, body) in [
            (
                "parameter",
                format!(
                    "fn show(fs: Tree) -> str:\n  {call}\n\nfn main[log]():\n  print(show(Tree(n: \"!\")))\n"
                ),
            ),
            ("binding", format!("fn main[fs, log]():\n  fs = Tree(n: \"#\")\n  print({call})\n")),
        ] {
            let stderr = rejected(&format!("local-fs-{name}-{shape}"), &format!("{methods}\n{body}"));
            assert!(
                stderr.contains(&format!(
                    "error: `fs.{name}(...)` is the `fs` capability's call, but `fs` here is a local `Tree`"
                )),
                "{call} ({shape}): {stderr}"
            );
            assert!(stderr.contains("help: rename the local, as `files`"), "{call} ({shape}): {stderr}");
        }
    }
}

/// Compiles `source` and returns its standard error; the build must fail.
fn rejected(name: &str, source: &str) -> String {
    let dir = fresh(&format!("{name}-error"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", dir.join(name).to_str().unwrap()]);
    assert!(!out.status.success(), "{name}: builds, but must not");
    text(&out.stderr)
}

/// Each misuse is a compile error that says what to write instead, and
/// names the call as the program wrote it, never the hidden module's
/// function.
#[test]
fn misuse_says_what_to_write() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "info-positional",
            "fn main[fs, log]():\n  r <= fs.info(\"/tmp\", true)\n  print(r is FileInfo)\n",
            &["`fs.info` takes 1 argument, found 2", "`fs.info(path, follow: true)`"],
        ),
        (
            "copy-replace",
            "fn main[fs, log]():\n  r <= fs.copyFile(\"/a\", \"/b\", replace: true)\n  print(r is null)\n",
            &["unexpected argument label `replace`", "write `overwrite: true`"],
        ),
        (
            "copy-mode",
            "fn main[fs, log]():\n  r <= fs.copyFile(\"/a\", \"/b\", mode: 0o600)\n  print(r is null)\n",
            &["unexpected argument label `mode`", "fs.chmod"],
        ),
        (
            "copy-one",
            "fn main[fs, log]():\n  r <= fs.copyFile(\"/a\")\n  print(r is null)\n",
            &["`fs.copyFile` takes 2 arguments", "fs.copyFile(from, to)"],
        ),
        (
            "walk-follow-links",
            "fn main[fs, log]():\n  for e in fs.walk(\"/tmp\", followLinks: true):\n    print(e is IoError)\n",
            &["unexpected argument label `followLinks`", "`follow: true`"],
        ),
        (
            "walk-depth",
            "fn main[fs, log]():\n  for e in fs.walk(\"/tmp\", maxDepth: 2):\n    print(e is IoError)\n",
            &["unexpected argument label `maxDepth`"],
        ),
        (
            "list-info-follow",
            "fn main[fs, log]():\n  r <= fs.listInfo(\"/tmp\", follow: true)\n  print(r is IoError)\n",
            &["unexpected argument label `follow`", "fs.info(entry.path, follow: true)"],
        ),
        (
            "temp-positional",
            "fn main[fs, log]():\n  r <= fs.makeTempDir(\"p-\", \"/tmp\")\n  print(r is str)\n",
            &["`fs.makeTempDir` takes 1 argument, found 2", "fs.makeTempDir(prefix, dir: d)"],
        ),
        (
            "temp-in",
            "fn main[fs, log]():\n  r <= fs.makeTempFile(\"p-\", parent: \"/tmp\")\n  print(r is str)\n",
            &["unexpected argument label `parent`", "`dir:`"],
        ),
        (
            "copy-foreign",
            "fn main[fs, log]():\n  r <= fs.copy(\"/a\", \"/b\")\n  print(r is null)\n",
            &["unknown capability operation `fs.copy`", "fs.copyFile(from, to)"],
        ),
        (
            "stat-foreign",
            "fn main[fs, log]():\n  r <= fs.stat(\"/a\")\n  print(r is null)\n",
            &["unknown capability operation `fs.stat`", "fs.info(path, follow: true)"],
        ),
        (
            "copy-read-only",
            "fn f[fs.read]():\n  r <= fs.copyFile(\"/a\", \"/b\")\n\nfn main[fs, log]():\n  <= f[fs.read]()\n",
            &["`fs.copyFile` needs `fs.write`; `f` does not hold it"],
        ),
        (
            "list-info-no-wait",
            "fn main[fs, log]():\n  r = fs.listInfo(\"/tmp\")\n  print(r is IoError)\n",
            &["`fs.listInfo` waits for I/O; write `x <= fs.listInfo(...)`"],
        ),
        (
            "walk-wait",
            "fn main[fs, log]():\n  r <= fs.walk(\"/tmp\")\n  print(r)\n",
            &["nothing to wait for: `fs.walk` gives its entries one at a time", "for entry in fs.walk(dir):"],
        ),
        (
            "walk-no-fs",
            "fn f[log]():\n  for e in fs.walk(\"/tmp\"):\n    print(e is IoError)\n\nfn main[fs, log]():\n  f()\n",
            &["`fs.walk` needs `fs.read`; `f` does not hold it"],
        ),
        (
            "list-info-none",
            "fn main[fs, log]():\n  r <= fs.listInfo()\n  print(r is IoError)\n",
            &["`fs.listInfo` takes 1 argument, found 0", "write `fs.listInfo(dir)`"],
        ),
        (
            "walk-positional",
            "fn main[fs, log]():\n  for e in fs.walk(\"/tmp\", true):\n    print(e is IoError)\n",
            &["`fs.walk` takes 1 argument, found 2", "`fs.walk(dir, follow: true)`"],
        ),
        (
            "temp-dir-int",
            "fn main[fs, log]():\n  r <= fs.makeTempFile(\"p-\", dir: 3)\n  print(r is str)\n",
            &["expected `str`, found `int`"],
        ),
    ];
    for (name, source, wanted) in cases {
        let stderr = rejected(name, source);
        for want in *wanted {
            assert!(stderr.contains(want), "{name}: no {want:?} in:\n{stderr}");
        }
        assert!(!stderr.contains("lsc-builtin"), "{name}: names the hidden module:\n{stderr}");
        // `needless-wait` leaves `fs.walk`'s wait, so its error names no
        // `lsc fix` (typer_calls.lsc).
        if *name == "walk-wait" {
            assert!(!stderr.contains("lsc fix"), "{name}: names `lsc fix`:\n{stderr}");
        }
    }
}

/// `DirEntry` is a built-in name, so a program's own struct takes
/// `MyDirEntry`, the name `lsc fix` gives it. A program with
/// that struct and its own `walk` and `listInfo` builds without a warning,
/// and `fs.walk` and `fs.listInfo` still give the built-in's.
#[test]
fn a_program_of_its_own_dir_entry_still_walks() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
struct MyDirEntry:
  label: str

fn walk(n: int in 0..10) -> int:
  n + 1

fn listInfo(s: str) -> str:
  s + \"!\"

fn main[fs, args, log]():
  root = rootOf()
  mine = MyDirEntry(label: \"mine\")
  print(mine.label + \" \" + walk(1).text() + \" \" + listInfo(\"x\"))
  for e in fs.walk(root):
    if e is IoError: print(failed(root, e))
    else: print(e.name + \" \" + e.info.kind)
  r <= fs.listInfo(root)
  if r is IoError: print(failed(root, r))
  else:
    for e in r:
      print(e.name + \" \" + e.info.size.text())
"
    );
    let b = build("shadow", &source);
    let fixture = |root: &Path| write(&root.join("a.txt"), "abc");
    same("shadow", &b, fixture, &lines(&["mine 2 x!", "a.txt file", "a.txt 3"]), |_, _| {});
}

/// Linux only (macOS refuses such names): a name that is not UTF-8 fails
/// `fs.list` of its directory, "a name is not UTF-8", an
/// `InvalidDataError` that names the directory, never a name with U+FFFD.
/// So the walk gives that error in place of the directory's entries, and
/// `fs.listInfo` fails with it: no entry is left out in silence, and none
/// is given under a name that is not its own.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_is_an_error_never_left_out() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    if !node_available() {
        return;
    }
    let source = format!(
        "{HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  for e in fs.walk(root + \"/d\"):
    if e is IoError: print(\"walk error \" + failed(root, e))
    else: print(\"walk \" + rel(root, e.path))
  r <= fs.listInfo(root + \"/d\")
  if r is IoError: print(\"listInfo error \" + failed(root, r))
"
    );
    let b = build("not-utf8", &source);
    let fixture = |root: &Path| {
        std::fs::create_dir(root.join("d")).unwrap();
        write(&root.join("d").join(OsStr::from_bytes(b"bad\xff.txt")), "b");
        write(&root.join("d/ok.txt"), "o");
    };
    let expected = lines(&[
        "walk error a name is not UTF-8 invalidData d",
        "listInfo error a name is not UTF-8 invalidData d",
    ]);
    same("not-utf8", &b, fixture, &expected, |_, _| {});
}

/// tests/fs_more/golden.lsc prints its `// expect:` lines on every target.
/// It is not in tests/programs, which tests/golden.rs and
/// tests/golden_node.rs run with lsc and lsc2: tests/programs/fs-walk.lsc,
/// fs-walk-links.lsc and fs-copy-file.lsc have its calls there.
#[test]
fn the_golden_program_prints_its_expected_lines() {
    if !node_available() {
        return;
    }
    let source = include_str!("fs_more/golden.lsc");
    let expected: Vec<String> =
        source.lines().filter_map(|l| comments::directive(l, " expect: ")).map(str::to_string).collect();
    assert!(expected.len() > 20, "{} expect lines", expected.len());
    let b = build("golden", source);
    same("golden", &b, |_| {}, &expected, |_, _| {});
}

/// Shared helpers for the changed-link test programs: a path's `fs.info` with
/// `follow: true` as its kind, inode and device (`ident`), or its kind
/// alone (`kindAt`), and its own `fs.info`'s kind (`own`). `ident` and
/// `kindAt` prefix errors with "error "; `own` uses "own error ".
#[cfg(target_os = "linux")]
const MAGIC_HELPERS: &str = "fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

fn ident[fs.read](path: str) -> str:
  r <= fs.info(path, follow: true)
  if r:
    | is IoError: \"error \" + r.message
    | else: r.kind + \" \" + r.inode.text() + \" \" + r.device.text()

fn kindAt[fs.read](path: str) -> str:
  r <= fs.info(path, follow: true)
  if r:
    | is IoError: \"error \" + r.message
    | else: r.kind

fn own[fs.read](path: str) -> str:
  r <= fs.info(path)
  if r:
    | is IoError: \"own error \" + r.message
    | else: \"own \" + r.kind
";

/// `fs.info(path, follow: true)` of a /proc link whose text is no
/// path is the object the kernel resolves it to, as stat(2) gives it,
/// where the walk gave each link's own inode, natively and on node:
/// 1. `/proc/self/ns/net` (`net:[4026531992]`) and `mnt`: kind, inode and
///    device as Rust's `std::fs::metadata` (stat, following) gives them in
///    this process, which shares the namespaces, in two reads of `net`;
/// 2. `/proc/self/fd/1`, the pipe `run` gives as standard output
///    (`pipe:[N]`): kind `pipe`, the same object as `/dev/stdout`, and
///    the other way round;
/// 3. paths that reach such a link through ordinary links: `alias`, a
///    link to `/proc/self/ns/net`, and `chain`, a relative link to
///    `alias`, are the namespace; and as natively, every link counts, those
///    on the way and the last too, so `l38`, 37 relative links followed by
///    one absolute link to `/proc/self/ns/net` (40 with `self` and `net`),
///    is the namespace, and `l39`, 41, fails as too many links do
///    ("I/O failed: too many levels of symbolic links (ELOOP)");
/// 4. as natively, the walk fails where `resolve` does: `nondir`, a link
///    to `file/../target` where `file` is a plain file and `target` a link
///    to `/proc/self/ns/net`, is no directory with more to follow, and so
///    is `/proc/self/ns/net/x` ("not found", ENOTDIR); `long`, a link to
///    `big/self/ns/net` where `big` is a link to 4,086 slashes and `proc`
///    (4,090 bytes, 4,102 with the rest), is a name too long ("I/O
///    failed: ENAMETOOLONG (file name too long)");
/// 5. under `fs.read.under("/proc/self/ns")` and
///    `fs.read.under("/proc/self/fd")` too.
///
/// For the successful direct and alias probes, the test also checks that
/// omitting `follow:` returns kind `link`. Linux only: macOS has no /proc.
#[cfg(target_os = "linux")]
#[test]
fn info_follow_crosses_proc_magic_links() {
    use std::os::unix::fs::MetadataExt;
    if !node_available() {
        return;
    }
    let source = format!(
        "{MAGIC_HELPERS}
fn show[fs.read, log](label: str, path: str):
  id <= ident(path)
  o <= own(path)
  print(label + \" \" + path + \" \" + id)
  print(label + \" \" + path + \" \" + o)

fn alike[fs.read, log](label: str, name: str, path: str, other: str):
  k <= kindAt(path)
  o <= own(path)
  a <= ident(path)
  b <= ident(other)
  print(label + \" \" + name + \" \" + k + \" \" + o)
  print(label + \" \" + name + \" same as \" + other + \" \" + (if a == b: \"yes\" else: \"no\"))

fn namespaces[fs.read, log](label: str):
  for name in [\"net\", \"mnt\", \"net\"]:
    <= show(label, \"/proc/self/ns/\" + name)

fn main[fs, args, log]():
  root = rootOf()
  <= namespaces(\"plain\")
  <= alike(\"plain\", \"fd1\", \"/proc/self/fd/1\", \"/dev/stdout\")
  <= alike(\"plain\", \"stdout\", \"/dev/stdout\", \"/proc/self/fd/1\")
  <= alike(\"plain\", \"alias\", root + \"/alias\", \"/proc/self/ns/net\")
  <= alike(\"plain\", \"chain\", root + \"/chain\", \"/proc/self/ns/net\")
  <= alike(\"plain\", \"l38\", root + \"/l38\", \"/proc/self/ns/net\")
  past <= ident(root + \"/l39\")
  print(\"plain l39 \" + past)
  for name in [\"nondir\", \"long\"]:
    r <= ident(root + \"/\" + name)
    print(\"plain \" + name + \" \" + r)
  nsx <= ident(\"/proc/self/ns/net/x\")
  print(\"plain nsx \" + nsx)
  <= namespaces[fs.read.under(\"/proc/self/ns\"), log](\"under\")
  <= alike[fs.read.under(\"/proc/self/fd\"), log](\"under\", \"fd1\", \"/proc/self/fd/1\", \"/proc/self/fd/1\")
"
    );
    let b = build("magic-links", &source);
    let net = std::fs::metadata("/proc/self/ns/net").unwrap();
    let kind_of = |meta: &std::fs::Metadata| if meta.file_type().is_file() { "file" } else { "other" };
    let net_kind = kind_of(&net);
    let mut expected = Vec::new();
    let namespaces = |label: &str, expected: &mut Vec<String>| {
        for name in ["net", "mnt", "net"] {
            let path = format!("/proc/self/ns/{name}");
            let meta = std::fs::metadata(&path).unwrap();
            expected.push(format!("{label} {path} {} {} {}", kind_of(&meta), meta.ino(), meta.dev()));
            expected.push(format!("{label} {path} own link"));
        }
    };
    namespaces("plain", &mut expected);
    expected.extend(lines(&[
        "plain fd1 pipe own link",
        "plain fd1 same as /dev/stdout yes",
        "plain stdout pipe own link",
        "plain stdout same as /proc/self/fd/1 yes",
    ]));
    expected.push(format!("plain alias {net_kind} own link"));
    expected.push("plain alias same as /proc/self/ns/net yes".to_string());
    expected.push(format!("plain chain {net_kind} own link"));
    expected.push("plain chain same as /proc/self/ns/net yes".to_string());
    expected.push(format!("plain l38 {net_kind} own link"));
    expected.push("plain l38 same as /proc/self/ns/net yes".to_string());
    expected.push("plain l39 error I/O failed: too many levels of symbolic links (ELOOP)".to_string());
    expected.extend(lines(&[
        "plain nondir error not found",
        "plain long error I/O failed: file name too long (ENAMETOOLONG)",
        "plain nsx error not found",
    ]));
    namespaces("under", &mut expected);
    expected.extend(lines(&["under fd1 pipe own link", "under fd1 same as /proc/self/fd/1 yes"]));
    let fixture = |root: &Path| {
        symlink("/proc/self/ns/net", &root.join("alias"));
        symlink("alias", &root.join("chain"));
        symlink("/proc/self/ns/net", &root.join("l1"));
        for k in 2..=39 {
            symlink(format!("l{}", k - 1), &root.join(format!("l{k}")));
        }
        write(&root.join("file"), "plain\n");
        symlink("/proc/self/ns/net", &root.join("target"));
        symlink("file/../target", &root.join("nondir"));
        symlink(format!("{}proc", "/".repeat(4086)), &root.join("big"));
        symlink("big/self/ns/net", &root.join("long"));
    };
    same("magic-links", &b, fixture, &expected, |_, _| {});
}

/// On node under its permission model with narrow grants: the
/// program, `<root>/visible`, `/proc/<pid>/ns` of this test's process
/// (which shares its namespaces), `/proc/self/fd`, for the descriptor's
/// recheck, and three paths under `<root>/hidden`, but no ancestor of
/// them, so the model refuses the lstat of `/proc` and of the temporary
/// directory's ancestors. `fs.info` with `follow: true`:
/// 1. of `/proc/<pid>/ns/net`, and of `visible/via`, a link to it, is
///    still the namespace, as `std::fs::metadata` gives it: the walk goes
///    on at the granted `/proc/<pid>/ns`, its own real path;
/// 2. of `visible/nondir`, a link to `<root>/hidden/file/` then `../` 64
///    times and `proc/<pid>/ns/net`, with `hidden/file` a granted plain
///    file, is "not found" (ENOTDIR): the walk goes on at the granted file
///    and checks it as a directory, never skipping to the `..`s;
/// 3. a granted prefix that a link leads through is never walked from, so
///    no link and no link text is skipped: `visible/v38` and `visible/v39`,
///    37 and 38 relative links to `v1`, a link to `<root>/hidden/p/ns/net`
///    where `hidden/p` is a link to `/proc/<pid>` and `hidden/p/ns` is
///    granted, give `realpath`'s errors, "not found" at 40 links and "I/O
///    failed" (ELOOP) at 41, never the namespace; so does `visible/big`, a
///    link to `<root>/hidden/big/<pid>/ns/net` where `hidden/big` is a
///    link to 4,086 slashes and `proc` and `hidden/big/<pid>/ns` is
///    granted, "not found" where native says "I/O failed: ENAMETOOLONG
///    (file name too long)".
///
/// Linux only: macOS has no /proc.
#[cfg(target_os = "linux")]
#[test]
fn info_follow_magic_link_under_narrow_node_grants() {
    use std::os::unix::fs::MetadataExt;
    if !node_available() {
        return;
    }
    let source = format!(
        "{MAGIC_HELPERS}
fn main[fs, args, log]():
  root = rootOf()
  let direct = \"\"
  for x in args.list():
    if x.startsWith(\"/proc/\"):
      now direct = x
  d <= ident(direct)
  print(\"granted direct \" + d)
  for name in [\"via\", \"nondir\", \"v38\", \"v39\", \"big\"]:
    r <= ident(root + \"/visible/\" + name)
    print(\"granted \" + name + \" \" + r)
"
    );
    let b = build("magic-granted", &source);
    let script = b.node.canonicalize().unwrap();
    let pid = std::process::id();
    let path = format!("/proc/{pid}/ns/net");
    let meta = std::fs::metadata(&path).unwrap();
    let kind = if meta.file_type().is_file() { "file" } else { "other" };
    let root = fresh("magic-granted-run");
    let visible = root.join("visible");
    let hidden = root.join("hidden");
    std::fs::create_dir(&visible).unwrap();
    std::fs::create_dir(&hidden).unwrap();
    write(&hidden.join("file"), "plain\n");
    symlink(format!("/proc/{pid}"), &hidden.join("p"));
    symlink(format!("{}proc", "/".repeat(4086)), &hidden.join("big"));
    symlink(&path, &visible.join("via"));
    symlink(
        format!("{}/file/{}proc/{pid}/ns/net", hidden.display(), "../".repeat(64)),
        &visible.join("nondir"),
    );
    symlink(format!("{}/p/ns/net", hidden.display()), &visible.join("v1"));
    for k in 2..=39 {
        symlink(format!("v{}", k - 1), &visible.join(format!("v{k}")));
    }
    symlink(format!("{}/big/{pid}/ns/net", hidden.display()), &visible.join("big"));
    let out = Command::new(node())
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", script.display()))
        .arg(format!("--allow-fs-read={}", visible.display()))
        .arg(format!("--allow-fs-read=/proc/{pid}/ns"))
        .arg("--allow-fs-read=/proc/self/fd")
        .arg(format!("--allow-fs-read={}", hidden.join("file").display()))
        .arg(format!("--allow-fs-read={}/p/ns", hidden.display()))
        .arg(format!("--allow-fs-read={}/big/{pid}/ns", hidden.display()))
        .arg(&script)
        .arg(&path)
        .arg(&root)
        .current_dir(&root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let ns = format!("{kind} {} {}", meta.ino(), meta.dev());
    let expected = [
        format!("granted direct {ns}"),
        format!("granted via {ns}"),
        "granted nondir error not found".to_string(),
        "granted v38 error not found".to_string(),
        "granted v39 error I/O failed: too many levels of symbolic links (ELOOP)".to_string(),
        "granted big error not found".to_string(),
    ];
    assert_eq!(text(&out.stdout).lines().collect::<Vec<_>>(), expected);
}

/// Runs `program` as `run` does, with `stdin` as its standard input and
/// LSC_TEST_NO_RESOLVE set where `unresolved` is.
#[cfg(target_os = "linux")]
fn run_unresolved(program: &[&Path], root: &Path, stdin: &std::fs::File, unresolved: bool) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("umask 077; exec \"$@\"")
        .arg("sh")
        .args(program)
        .arg(root)
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::from(stdin.try_clone().unwrap()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if unresolved {
        cmd.env("LSC_TEST_NO_RESOLVE", "1");
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{program:?}: {}", text(&out.stderr));
    out
}

/// The two guards on a link that changed after it was read, made
/// certain by test hooks, natively and on node:
/// 1. The opened descriptor's own /proc/self/fd link is read again, and
///    an object with a path is never stated through (ELOOP). Standard input
///    is a deleted file, so `/proc/self/fd/0`'s text is `<path> (deleted)`:
///    the walk finds nothing there ("not found"). Native's hook
///    (`infoUnresolvedHook`, a `--test-clock-hook` build with
///    LSC_TEST_NO_RESOLVE set) skips `resolve`, so the link reaches
///    `statPathless` as if it had been pathless when read; node's (injected
///    into the built script, as tests/node_fs.rs's `swap_hook`) makes the
///    first `$fsPathlessLink` of a path ending `/fd/0` say so. Each must then answer ELOOP, never the
///    deleted file's `file`.
/// 2. A followed path outside /proc is never stated through even where it is
///    a link by the time of its lstat: under `fs.read.under(<root>/jail)`,
///    `jail/x` is a link to `/proc/self/ns/net`. Without a hook that is a
///    refusal (the path resolves outside the narrowing); with native's,
///    `resolve` never saw it as a link, and the answer is the link's own
///    `link`, not the namespace outside the narrowing.
///
/// A plain build with the variable set, and the hook build without it,
/// answer as with no hook.
#[cfg(target_os = "linux")]
#[test]
fn info_follow_guards_a_changed_link() {
    if !node_available() {
        return;
    }
    let source = format!(
        "{MAGIC_HELPERS}
fn jailed[fs.read, log](root: str):
  k <= kindAt(root + \"/jail/x\")
  print(\"jail x \" + k)

fn main[fs, args, log]():
  root = rootOf()
  a <= ident(\"/proc/self/fd/0\")
  print(\"stdin \" + a)
  <= jailed[fs.read.under(root + \"/jail\"), log](root)
"
    );
    let b = build("changed-link", &source);
    let dir = fresh("changed-link-hooked");
    let src = dir.join("changed-link.lsc");
    std::fs::write(&src, &source).unwrap();
    let hooked = dir.join("changed-link");
    let out =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", hooked.to_str().unwrap()]);
    assert!(out.status.success(), "hooked build: {}", text(&out.stderr));
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(&b.node).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let hook = "
{
  const $realPathlessLink = $fsPathlessLink;
  let $hookDone = false;
  $fsPathlessLink = (path) => {
    if (!$hookDone && path.endsWith('/fd/0')) {
      $hookDone = true;
      return true;
    }
    return $realPathlessLink(path);
  };
}
";
    let node_hooked = b.node.with_extension("pathless.mjs");
    std::fs::write(&node_hooked, format!("{before}{MARKER}\n{hook}\n{after}")).unwrap();
    let gone = fresh("changed-link-stdin").join("gone");
    write(&gone, "a deleted file\n");
    let stdin = std::fs::File::open(&gone).unwrap();
    std::fs::remove_file(&gone).unwrap();
    let node = node();
    let lines_of = |label: &str, program: &[&Path], unresolved: bool| -> Vec<String> {
        let root = fresh(&format!("changed-link-{label}"));
        std::fs::create_dir(root.join("jail")).unwrap();
        symlink("/proc/self/ns/net", &root.join("jail/x"));
        let out = run_unresolved(program, &root, &stdin, unresolved);
        assert_eq!(text(&out.stderr), "", "{label}: standard error");
        text(&out.stdout).lines().map(str::to_string).collect()
    };
    let plain = lines_of("native", &[b.native.as_path()], false);
    assert_eq!(plain.len(), 2, "native: {plain:?}");
    assert!(plain[0].starts_with("stdin error "), "native: {plain:?}");
    assert!(plain[1].starts_with("jail x error "), "native: {plain:?}");
    for (label, program, unresolved) in [
        ("native-set", vec![b.native.as_path()], true),
        ("hooked-unset", vec![hooked.as_path()], false),
        ("node", vec![node.as_path(), b.node.as_path()], false),
        ("node-set", vec![node.as_path(), b.node.as_path()], true),
    ] {
        assert_eq!(lines_of(label, &program, unresolved), plain, "{label}");
    }
    let looped = lines_of("hooked", &[hooked.as_path()], true);
    assert_eq!(looped.len(), 2, "hooked: {looped:?}");
    assert!(looped[0].starts_with("stdin error "), "hooked: {looped:?}");
    assert_ne!(looped[0], plain[0], "hooked: the recheck's ELOOP, not the walk's error");
    assert_eq!(looped[1], "jail x link", "hooked: {looped:?}");
    let node_looped = lines_of("node-hooked", &[node.as_path(), node_hooked.as_path()], false);
    assert_eq!(node_looped, vec![looped[0].clone(), plain[1].clone()], "node hooked");
}

/// Reads and infos of paths under `<root>/dir`, a file, a
/// directory, a link to `dir`, a name under a file, and under
/// `fs.read.under(<root>/dir)` a file and `..` out of it. Each line is the
/// label and the answer, or the error's message.
const REFUSED: &str = "\
fn read[fs.read, log](label: str, path: str):
  b <= fs.readBytes(path)
  if b is IoError:
    log(label + \" read: \" + b.message)
    return
  log(label + \" read: \" + b.length().text() + \" bytes\")

fn info[fs.read, log](label: str, path: str):
  i <= fs.info(path)
  if i is IoError:
    log(label + \" info: \" + i.message)
    return
  log(label + \" info: \" + i.kind)

fn main[args, fs, log]():
  root = args.list().get(0) ?: \"\"
  <= read[fs.read, log](\"file\", root + \"/dir/file\")
  <= info[fs.read, log](\"file\", root + \"/dir/file\")
  <= info[fs.read, log](\"sub\", root + \"/dir/sub\")
  <= read[fs.read, log](\"link\", root + \"/link/file\")
  <= read[fs.read, log](\"under a file\", root + \"/dir/file/x\")
  <= read[fs.read.under(root + \"/dir\"), log](\"jailed\", root + \"/dir/file\")
  <= read[fs.read.under(root + \"/dir\"), log](\"jailed out\", root + \"/dir/../secret\")
";

/// A macOS sandbox refuses the fstatat of a name its profile gives
/// no read rule (EPERM), as a macOS CI host's run.sb does /dev, while it lets that
/// name be opened for search and the names under it be read. `resolve`
/// used to give that EPERM for every path under it, the allowed ones too
/// (`fs.readBytes("/dev/null")` was "permission denied"). Now it walks
/// through a refused name that one open shows is a directory with no link
/// anywhere on its path (`searchableDirectory`), and keeps the refusal for
/// anything else. The hook build (`--test-clock-hook`, `statRefusedHook`)
/// makes `resolve`'s fstatat of LSC_TEST_STAT_REFUSED's path answer EPERM
/// and, while the variable is set, turns off Linux's one-openat2 answer
/// (`quickResolve`), so every path is walked name by name on Linux as on
/// macOS and both targets give these lines:
/// 1. with `<root>/dir` refused, every line is as with nothing refused:
///    the walk goes through it, and `..` out of a narrowing of it is still
///    refused. On Linux `searchableDirectory` opens it with openat2: a
///    host without openat2 (a kernel before 5.6, or a seccomp filter that
///    refuses it) skips this check, and every Linux host checks, under a
///    filter that fails openat2 with ENOSYS, that without it the refusal
///    stands for every line;
/// 2. with `<root>/link` (a link to `dir`) refused, a path through it stays
///    "permission denied", never walked as a directory;
/// 3. with `<root>/dir/file` refused, every read whose path resolves to it
///    (directly, through `link` or under the narrowing) and a name under it
///    stay "permission denied", never walked as a directory, while its
///    `fs.info`, which states the last name from its directory's
///    descriptor and resolves only the parent, still answers;
/// 4. a build without the hook, the variable set, answers as with nothing
///    refused.
///
/// That host's run.sb itself was checked by hand for the PR (a cross-built
/// program on a macOS CI host): the hook stands in for its fstatat refusal,
/// which no Linux test host gives.
#[test]
fn a_refused_name_is_walked_only_as_a_plain_directory() {
    let root = fresh("stat-refused");
    std::fs::create_dir_all(root.join("dir/sub")).unwrap();
    std::fs::write(root.join("dir/file"), b"hello").unwrap();
    std::fs::write(root.join("secret"), b"s").unwrap();
    std::os::unix::fs::symlink(root.join("dir"), root.join("link")).unwrap();
    let dir = fresh("stat-refused-build");
    let src = dir.join("refused.lsc");
    std::fs::write(&src, REFUSED).unwrap();
    let plain = dir.join("plain");
    let hooked = dir.join("hooked");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", plain.to_str().unwrap()]);
    assert!(out.status.success(), "plain build: {}", text(&out.stderr));
    let out =
        lsc(&["build", "--dev", "--test-clock-hook", src.to_str().unwrap(), "-o", hooked.to_str().unwrap()]);
    assert!(out.status.success(), "hooked build: {}", text(&out.stderr));
    let lines = |mut command: Command, refused: Option<&Path>| -> Vec<String> {
        command.arg(&root);
        if let Some(refused) = refused {
            command.env("LSC_TEST_STAT_REFUSED", refused);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout).lines().map(str::to_string).collect()
    };
    let run = |program: &Path, refused: Option<&Path>| lines(Command::new(program), refused);
    let open = run(&plain, None);
    eprintln!("{open:#?}");
    for (label, program, refused) in [
        ("hooked, none refused", &hooked, None),
        ("plain, dir refused", &plain, Some(root.join("dir"))),
        ("plain, link refused", &plain, Some(root.join("link"))),
    ] {
        assert_eq!(run(program, refused.as_deref()), open, "{label}");
    }
    #[cfg(target_os = "linux")]
    let walks = seccomp_filter::openat2_usable();
    #[cfg(not(target_os = "linux"))]
    let walks = true;
    if walks {
        assert_eq!(run(&hooked, Some(&root.join("dir"))), open, "hooked, dir refused");
    } else {
        eprintln!("no openat2 here: hooked, dir refused, is checked only without it");
    }
    #[cfg(target_os = "linux")]
    {
        let without = seccomp_filter::openat2_fails(Command::new(&hooked), 38);
        let refused: Vec<String> = open
            .iter()
            .map(|line| format!("{}: permission denied", line.split_once(": ").expect(line).0))
            .collect();
        assert_eq!(lines(without, Some(&root.join("dir"))), refused, "hooked, dir refused, no openat2");
    }
    let mut through_link = open.clone();
    through_link[3] = "link read: permission denied".into();
    assert_eq!(run(&hooked, Some(&root.join("link"))), through_link, "hooked, link refused");
    let mut file_refused = open.clone();
    file_refused[0] = "file read: permission denied".into();
    file_refused[3] = "link read: permission denied".into();
    file_refused[4] = "under a file read: permission denied".into();
    file_refused[5] = "jailed read: permission denied".into();
    assert_eq!(run(&hooked, Some(&root.join("dir/file"))), file_refused, "hooked, file refused");
}
