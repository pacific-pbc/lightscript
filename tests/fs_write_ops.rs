//! `fs.rename` with `noReplace:`, `createNew:` and `mode:` on
//! `fs.writeText` and `fs.writeBytes`, `fs.appendText` and `fs.appendBytes`,
//! `fs.chmod`, and `fs.makeTempDir` and `fs.makeTempFile`
//! (docs/m11-files.md). Each program runs natively and on node (plain and
//! under `tests/golden_node.rs`'s poisoned prelude), each in a fresh tree
//! under this test's own temporary directory, with a set umask. Standard
//! output, standard error and the exit status must match native's byte for
//! byte, and each tree is checked after its run: contents, links, and modes
//! from `stat`.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/readable.rs"]
mod readable;
#[path = "support/socket_link.rs"]
mod socket_link;
#[path = "support/strace_tool.rs"]
mod strace_tool;

use ci::node_available;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test binary's temporary directory, never
/// reused: no test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs_write_ops")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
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
/// The program's targets: native's executable, then, on Linux with
/// strace, the same executable with no fchmodat2, then node's scripts.
fn build(name: &str, source: &str) -> Vec<(&'static str, Vec<PathBuf>)> {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let lsc = |args: &[&str]| Command::new(lsc_test_compiler::path()).args(args).output().unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    let mut targets = vec![("native", vec![native.clone()])];
    // Linux before 6.6 has no fchmodat2 (runtime/io.lsc's mode setters).
    // strace refuses it with ENOSYS, so their other routes run.
    if let Some(strace) = strace_refusing_fchmodat2() {
        let mut command = vec![strace];
        command.extend(REFUSE_FCHMODAT2.map(PathBuf::from));
        command.push(native);
        targets.push(("no-fchmodat2", command));
    }
    if !node_available() {
        eprintln!("{name}: node is not installed; native only");
        return targets;
    }
    let script = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let node = node();
    targets.push(("node", vec![node.clone(), script.clone()]));
    targets.push(("poisoned", vec![node, poisoned(&script)]));
    targets
}

/// strace's arguments that make each fchmodat2 call fail with ENOSYS and
/// log nothing.
const REFUSE_FCHMODAT2: [&str; 8] =
    ["-f", "-qq", "-o", "/dev/null", "-e", "trace=fchmodat2", "-e", "inject=fchmodat2:error=ENOSYS"];

/// strace, where it knows fchmodat2 (tests/support/strace_tool.rs).
fn strace_refusing_fchmodat2() -> Option<PathBuf> {
    strace_tool::usable(&REFUSE_FCHMODAT2, "refuses fchmodat2")
}

/// Runs `command` (a program and its leading arguments) with `root` as its
/// last argument and working directory, under `umask`, with an empty
/// environment but `TMPDIR` = `root/tmp`; fails after 30 seconds.
fn run(command: &[PathBuf], root: &Path, umask: u32) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(format!("umask {umask:03o}; exec \"$@\""))
        .arg("sh")
        .args(command)
        .arg(root)
        .env_clear()
        .env("TMPDIR", root.join("tmp"))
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

/// Runs `source` on every target, each in a fresh tree that `fixture`
/// makes; each run's output must match native's, which must be `expected`.
/// `check` then inspects each tree.
fn same(
    name: &str,
    source: &str,
    umask: u32,
    fixture: impl Fn(&Path),
    expected: &str,
    check: impl Fn(&Path, &str),
) {
    let program = format!("{HELPERS}{source}");
    for (label, command) in build(name, &program) {
        let root = fresh(&format!("{name}-{label}"));
        // A fixture's mode-0 file and a run under umask 777 leave entries
        // their owner cannot read: readable again however the run ends.
        let _readable = readable::Readable::new(&root);
        std::fs::create_dir(root.join("tmp")).unwrap();
        fixture(&root);
        let out = run(&command, &root, umask);
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{label}: standard error");
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (signal {:?})", out.status.signal());
        check(&root, label);
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn write(path: &Path, contents: &str, bits: u32) {
    std::fs::write(path, contents).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap();
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn is_socket(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket())
}

/// A socket file at `dir/name`, with no process behind it. On macOS,
/// UnixListener::bind accepts at most 103 path bytes, leaving one byte for
/// the NUL, and `dir` can be longer, so the
/// bind goes through a short link to `dir`, removed at once: in TMPDIR
/// where the bind fits, else /tmp (tests/support/socket_link.rs; a macOS CI host
/// refuses /tmp).
fn socket_file(dir: &Path, name: &str) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let link = socket_link::short_link(&format!("lsc-fwo-{}-{n}", std::process::id()), name);
    std::os::unix::fs::symlink(dir, &link).unwrap();
    let bound = std::os::unix::net::UnixListener::bind(link.join(name));
    std::fs::remove_file(&link).unwrap();
    drop(bound.unwrap());
}

const HELPERS: &str = "fn done(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

";

/// A failure the runtime gives no kind says its error number, words first,
/// as `ioMessageKinds` spells it, and so takes that row's kind
/// (the maintainers' ruling, Nov 24): a folder renamed
/// into itself is EINVAL, "I/O failed: invalid argument (EINVAL)", kind
/// `invalid`, on native and node alike (compiler/lsc/io_errno_rows.test.lsc).
#[test]
fn a_failure_with_no_kind_names_its_errno_and_takes_its_rows_kind() {
    same(
        "errno-named",
        "fn main[fs, args, log]():
  d = rootOf()
  r <= fs.rename(d + \"/sub\", d + \"/sub/inner\")
  print(\"into itself: \" + done(r))
  if r is OtherIoError: print(\"kind: other\")
  elif r is InvalidError: print(\"kind: invalid\")
  elif r is IoError: print(\"kind: another\")
",
        0o022,
        |root| {
            std::fs::create_dir(root.join("sub")).unwrap();
        },
        "into itself: I/O failed: invalid argument (EINVAL)\nkind: invalid\n",
        |root, label| {
            assert!(root.join("sub").is_dir(), "{label}");
        },
    );
}

/// A name longer than the file system allows: ENAMETOOLONG, which no kind
/// names, so it is named, words first, on every backend. Its number differs (36 on Linux, 63 on macOS); its
/// text does not.
#[test]
fn a_name_too_long_is_named_on_every_backend() {
    same(
        "name-too-long",
        "fn main[fs, args, log]():
  d = rootOf()
  i <= fs.info(d + \"/\" + \"n\".repeat(300))
  if i is IoError: print(\"info: \" + i.message)
  else: print(\"info: found\")
  if i is OtherIoError: print(\"kind: other\")
",
        0o022,
        |_root| {},
        "info: I/O failed: file name too long (ENAMETOOLONG)\nkind: other\n",
        |_root, _label| {},
    );
}

/// `fs.removeTree` of a name longer than the file system allows:
/// ENAMETOOLONG, named as an `fs` call's is, where the tree's error said a
/// bare "I/O failed", on native and node.
#[test]
fn a_tree_with_a_name_too_long_is_named() {
    same(
        "tree-name-too-long",
        "fn main[fs, args, log]():
  d = rootOf()
  r <= fs.removeTree(d + \"/\" + \"n\".repeat(300))
  if r is TreeError: print(\"removeTree: \" + r.message)
  else: print(\"removeTree: ok\")
",
        0o022,
        |_root| {},
        "removeTree: I/O failed: file name too long (ENAMETOOLONG)\n",
        |_root, _label| {},
    );
}

#[test]
fn rename_replaces_the_target() {
    same(
        "rename",
        "fn main[fs, args, log]():
  d = rootOf()
  r <= fs.rename(d + \"/a\", d + \"/b\")
  print(\"replace: \" + done(r))
  m <= fs.rename(d + \"/missing\", d + \"/c\")
  print(\"missing: \" + done(m))
  l <= fs.rename(d + \"/link\", d + \"/moved-link\")
  print(\"link: \" + done(l))
",
        0o022,
        |root| {
            write(&root.join("a"), "new", 0o600);
            write(&root.join("b"), "old", 0o644);
            write(&root.join("target"), "target", 0o644);
            std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
        },
        "replace: ok\nmissing: not found\nlink: ok\n",
        |root, label| {
            assert!(!root.join("a").exists(), "{label}");
            assert_eq!(read(&root.join("b")), "new", "{label}");
            assert_eq!(mode(&root.join("b")), 0o600, "{label}: the moved file keeps its mode");
            assert!(is_link(&root.join("moved-link")), "{label}: a link is renamed, not followed");
            assert_eq!(read(&root.join("target")), "target", "{label}");
        },
    );
}

#[test]
fn no_replace_refuses_an_existing_target() {
    same(
        "no-replace",
        "fn main[fs, args, log]():
  d = rootOf()
  r <= fs.rename(d + \"/a\", d + \"/b\", noReplace: true)
  print(\"existing: \" + done(r))
  l <= fs.rename(d + \"/a\", d + \"/dangling\", noReplace: true)
  print(\"dangling link: \" + done(l))
  s <= fs.rename(d + \"/a\", d + \"/c\", noReplace: true)
  print(\"absent: \" + done(s))
  k <= fs.rename(d + \"/c\", d + \"/a\", noReplace: false)
  print(\"noReplace false: \" + done(k))
  q <= fs.rename(d + \"/sock\", d + \"/moved.sock\", noReplace: true)
  print(\"socket: \" + done(q))
",
        0o022,
        |root| {
            write(&root.join("a"), "new", 0o644);
            write(&root.join("b"), "old", 0o644);
            std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling")).unwrap();
            socket_file(root, "sock");
        },
        "existing: already exists\ndangling link: already exists\nabsent: ok\nnoReplace false: ok\nsocket: ok\n",
        |root, label| {
            assert_eq!(read(&root.join("b")), "old", "{label}: the target is unchanged");
            assert!(is_link(&root.join("dangling")), "{label}");
            assert!(!root.join("nowhere").exists(), "{label}");
            assert!(!root.join("c").exists(), "{label}");
            assert_eq!(read(&root.join("a")), "new", "{label}");
            assert!(!root.join("sock").exists(), "{label}");
            assert!(is_socket(&root.join("moved.sock")), "{label}: a socket moves");
        },
    );
}

/// Darwin's RENAME_EXCL alone can accept a stable same-vnode alias.
/// Both plain fs.rename and fs.under must reject it without changing even
/// the stored spelling. Probe case/Unicode aliases in each fixture only:
/// a case-sensitive volume is still supported, not a reason to gate rename.
#[cfg(target_os = "macos")]
#[test]
fn no_replace_refuses_stable_aliases_on_darwin() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;

    let source = format!(
        "{HELPERS}{}",
        r#"fn said(r: null | IoError) -> str:
  if r is ExistsError: return "ExistsError " + r.message
  if r is NotFoundError: return "NotFoundError " + r.message
  if r is IoError: return "unexpected: " + r.message
  "ok"

fn attempt[fs, log](root: str, from: str, to: str):
  entries = root + "/entries/"
  r <= fs.rename(entries + from, entries + to, noReplace: true)
  print("alias: " + said(r))
  missing <= fs.rename(entries + "missing", entries + to, noReplace: true)
  print("missing source: " + said(missing))
  both <= fs.rename(entries + "missing", entries + "absent", noReplace: true)
  print("both missing: " + said(both))

fn main[fs, args, log]():
  root = rootOf()
  from <= fs.readTextStrict(root + "/from-name")
  to <= fs.readTextStrict(root + "/to-name")
  if from is IoError: return
  if to is IoError: return
  print("plain")
  await attempt(root, from, to)
  print("narrowed")
  await attempt[fs.under(root), log](root, from, to)
  explicit <= fs.rename(root + "/controls/FalseCase", root + "/controls/falsecase", noReplace: false)
  print("false: " + said(explicit))
  defaulted <= fs.rename(root + "/controls/DefaultCase", root + "/controls/defaultcase")
  print("default: " + said(defaulted))
"#
    );
    // Native only: this regression exercises Darwin's runtime syscall path,
    // not node's independent link/unlink implementation.
    let build = fresh("no-replace-darwin-alias-build");
    let src = build.join("aliases.lsc");
    let binary = build.join("aliases");
    std::fs::write(&src, source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", binary.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    for (label, from, to) in [
        ("exact", "source", "source"),
        ("hardlink", "source", "target"),
        ("case", "MixedCase", "mixedcase"),
        ("unicode", "caf\u{e9}", "cafe\u{301}"),
    ] {
        let root = fresh(&format!("no-replace-darwin-{label}"));
        std::fs::create_dir(root.join("tmp")).unwrap();
        let entries = root.join("entries");
        std::fs::create_dir(&entries).unwrap();
        write(&entries.join(from), "original", 0o644);
        if label == "hardlink" {
            std::fs::hard_link(entries.join(from), entries.join(to)).unwrap();
        }
        let original = std::fs::symlink_metadata(entries.join(from)).unwrap();
        let alias = std::fs::symlink_metadata(entries.join(to));
        if !alias.is_ok_and(|m| (m.dev(), m.ino()) == (original.dev(), original.ino())) {
            assert!(label == "case" || label == "unicode", "{label}: the fixture must alias");
            eprintln!(
                "{label}: this fixture's filesystem treats the spellings as distinct; alias case skipped"
            );
            continue;
        }
        std::fs::write(root.join("from-name"), from).unwrap();
        std::fs::write(root.join("to-name"), to).unwrap();
        let controls = root.join("controls");
        std::fs::create_dir(&controls).unwrap();
        for name in ["FalseCase", "DefaultCase"] {
            write(&controls.join(name), name, 0o644);
            std::fs::hard_link(controls.join(name), root.join(format!("saved-{name}"))).unwrap();
        }
        let snapshot = || {
            let mut entries: Vec<_> = std::fs::read_dir(&entries)
                .unwrap()
                .map(|entry| {
                    let entry = entry.unwrap();
                    let meta = std::fs::symlink_metadata(entry.path()).unwrap();
                    (
                        entry.file_name().as_bytes().to_vec(),
                        meta.dev(),
                        meta.ino(),
                        meta.nlink(),
                        std::fs::read(entry.path()).unwrap(),
                    )
                })
                .collect();
            entries.sort();
            entries
        };
        let before = snapshot();
        let out = run(std::slice::from_ref(&binary), &root, 0o022);
        let refused = "alias: ExistsError already exists\n\
missing source: NotFoundError not found\nboth missing: NotFoundError not found\n";
        assert_eq!(
            text(&out.stdout),
            format!("plain\n{refused}narrowed\n{refused}false: ok\ndefault: ok\n"),
            "{label}: stderr: {}",
            text(&out.stderr)
        );
        assert_eq!(text(&out.stderr), "", "{label}");
        assert_eq!(out.status.code(), Some(0), "{label}");
        assert_eq!(snapshot(), before, "{label}: raw names, identity, links and content unchanged");
        let mut names: Vec<_> = std::fs::read_dir(&controls)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().as_bytes().to_vec())
            .collect();
        names.sort();
        assert_eq!(names, [b"defaultcase".to_vec(), b"falsecase".to_vec()], "{label}: controls");
        for (name, original) in [("falsecase", "FalseCase"), ("defaultcase", "DefaultCase")] {
            assert_eq!(read(&controls.join(name)), original, "{label}: {name}");
            let got = std::fs::symlink_metadata(controls.join(name)).unwrap();
            let saved = std::fs::symlink_metadata(root.join(format!("saved-{original}"))).unwrap();
            assert_eq!((got.dev(), got.ino(), got.nlink()), (saved.dev(), saved.ino(), 2), "{label}: {name}");
        }
    }
}

#[test]
fn create_new_refuses_an_existing_file() {
    same(
        "create-new",
        "fn main[fs, args, log]():
  d = rootOf()
  e <= fs.writeText(d + \"/existing\", \"replaced\", createNew: true)
  print(\"existing: \" + done(e))
  b <= fs.writeBytes(d + \"/existing\", \"replaced\".bytes(), createNew: true)
  print(\"existing bytes: \" + done(b))
  t <= fs.writeText(d + \"/made\", \"made\", createNew: true)
  print(\"new: \" + done(t))
  m <= fs.writeBytes(d + \"/bytes\", \"bytes\".bytes(), createNew: true)
  print(\"new bytes: \" + done(m))
  r <= fs.writeText(d + \"/dir\", \"x\", createNew: true)
  print(\"directory: \" + done(r))
  n <= fs.writeText(d + \"/no/such\", \"x\", createNew: true)
  print(\"no parent: \" + done(n))
  p <= fs.writeBytes(d + \"/plain\", \"plain\".bytes())
  print(\"writeBytes: \" + done(p))
",
        0o022,
        |root| {
            write(&root.join("existing"), "keep", 0o644);
            std::fs::create_dir(root.join("dir")).unwrap();
        },
        "existing: already exists\nexisting bytes: already exists\nnew: ok\nnew bytes: ok\n\
directory: already exists\nno parent: not found\nwriteBytes: ok\n",
        |root, label| {
            assert_eq!(read(&root.join("existing")), "keep", "{label}");
            assert_eq!(read(&root.join("made")), "made", "{label}");
            assert_eq!(read(&root.join("bytes")), "bytes", "{label}");
            assert_eq!(read(&root.join("plain")), "plain", "{label}");
            assert_eq!(mode(&root.join("made")), 0o644, "{label}: no mode: the umask applies");
        },
    );
}

#[test]
fn create_new_refuses_a_symbolic_link_and_does_not_follow_it() {
    same(
        "create-new-link",
        "fn main[fs, args, log]():
  d = rootOf()
  l <= fs.writeText(d + \"/link\", \"x\", createNew: true)
  print(\"link: \" + done(l))
  g <= fs.writeText(d + \"/dangling\", \"x\", createNew: true, mode: 0o600)
  print(\"dangling: \" + done(g))
  m <= fs.writeText(d + \"/link\", \"x\", mode: 0o600)
  print(\"link with mode: \" + done(m))
  a <= fs.appendText(d + \"/link\", \"x\")
  print(\"append to link: \" + done(a))
",
        0o022,
        |root| {
            write(&root.join("target"), "secret", 0o644);
            std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
            std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling")).unwrap();
        },
        "link: already exists\ndangling: already exists\nlink with mode: is a symbolic link\n\
append to link: is a symbolic link\n",
        |root, label| {
            assert_eq!(read(&root.join("target")), "secret", "{label}: the target is unchanged");
            assert_eq!(mode(&root.join("target")), 0o644, "{label}");
            assert!(is_link(&root.join("link")) && is_link(&root.join("dangling")), "{label}");
            assert!(!root.join("nowhere").exists(), "{label}: a dangling link's target is not created");
        },
    );
}

#[test]
fn mode_is_set_at_creation_whatever_the_umask() {
    for umask in [0o077, 0o777] {
        same(
            &format!("mode-{umask:o}"),
            "fn main[fs, args, log]():
  d = rootOf()
  a <= fs.writeText(d + \"/a\", \"a\", createNew: true, mode: 0o640)
  print(\"createNew: \" + done(a))
  b <= fs.writeBytes(d + \"/b\", \"b\".bytes(), mode: 0o604)
  print(\"bytes: \" + done(b))
  e <= fs.writeText(d + \"/existing\", \"new\", mode: 0o600)
  print(\"existing: \" + done(e))
  let bits = 0o750
  v <= fs.writeText(d + \"/v\", \"v\", mode: bits)
  print(\"variable: \" + done(v))
  let wide = 0o1000
  w <= fs.writeText(d + \"/w\", \"w\", mode: wide)
  print(\"out of range: \" + done(w))
",
            umask,
            |root| write(&root.join("existing"), "old contents", 0o644),
            "createNew: ok\nbytes: ok\nexisting: ok\nvariable: ok\nout of range: mode must be in 0..0o777\n",
            |root, label| {
                assert_eq!(mode(&root.join("a")), 0o640, "{label}, umask {umask:o}");
                assert_eq!(mode(&root.join("b")), 0o604, "{label}, umask {umask:o}");
                assert_eq!(mode(&root.join("v")), 0o750, "{label}, umask {umask:o}");
                assert_eq!(mode(&root.join("existing")), 0o644, "{label}: mode: applies only on creation");
                assert_eq!(read(&root.join("existing")), "new", "{label}: truncated and written");
                assert!(!root.join("w").exists(), "{label}");
            },
        );
    }
}

#[test]
fn append_adds_to_the_end_and_creates_with_the_mode() {
    same(
        "append",
        "fn main[fs, args, log]():
  d = rootOf()
  a <= fs.appendText(d + \"/log\", \"b\")
  print(\"text: \" + done(a))
  b <= fs.appendBytes(d + \"/log\", \"c\".bytes())
  print(\"bytes: \" + done(b))
  n <= fs.appendText(d + \"/new\", \"1\", mode: 0o600)
  print(\"new: \" + done(n))
  m <= fs.appendText(d + \"/new\", \"2\", mode: 0o644)
  print(\"again: \" + done(m))
  p <= fs.appendBytes(d + \"/plain\", \"p\".bytes())
  print(\"no mode: \" + done(p))
",
        0o027,
        |root| write(&root.join("log"), "a", 0o640),
        "text: ok\nbytes: ok\nnew: ok\nagain: ok\nno mode: ok\n",
        |root, label| {
            assert_eq!(read(&root.join("log")), "abc", "{label}");
            assert_eq!(mode(&root.join("log")), 0o640, "{label}");
            assert_eq!(read(&root.join("new")), "12", "{label}");
            assert_eq!(mode(&root.join("new")), 0o600, "{label}: created with mode:, kept after");
            assert_eq!(mode(&root.join("plain")), 0o640, "{label}: no mode: 0o666 less the umask");
        },
    );
}

#[test]
fn chmod_sets_the_mode_and_refuses_a_link() {
    same(
        "chmod",
        "fn main[fs, args, log]():
  d = rootOf()
  f <= fs.chmod(d + \"/file\", mode: 0o600)
  print(\"file: \" + done(f))
  s <= fs.chmod(d + \"/sub\", mode: 0o700)
  print(\"directory: \" + done(s))
  z <= fs.chmod(d + \"/zero\", mode: 0o640)
  print(\"unreadable: \" + done(z))
  l <= fs.chmod(d + \"/link\", mode: 0o600)
  print(\"link: \" + done(l))
  m <= fs.chmod(d + \"/missing\", mode: 0o600)
  print(\"missing: \" + done(m))
  k <= fs.chmod(d + \"/sock\", mode: 0o600)
  print(\"socket: \" + done(k))
",
        0o022,
        |root| {
            write(&root.join("file"), "f", 0o644);
            std::fs::create_dir(root.join("sub")).unwrap();
            write(&root.join("zero"), "z", 0o000);
            write(&root.join("target"), "t", 0o644);
            std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
            socket_file(root, "sock");
        },
        "file: ok\ndirectory: ok\nunreadable: ok\nlink: is a symbolic link\nmissing: not found\nsocket: ok\n",
        |root, label| {
            assert_eq!(mode(&root.join("file")), 0o600, "{label}");
            assert_eq!(mode(&root.join("sub")), 0o700, "{label}");
            assert_eq!(mode(&root.join("zero")), 0o640, "{label}");
            assert_eq!(mode(&root.join("target")), 0o644, "{label}: a link is never followed");
            assert!(is_socket(&root.join("sock")), "{label}");
            assert_eq!(mode(&root.join("sock")), 0o600, "{label}: a socket takes its mode");
        },
    );
}

/// From Linux 6.6, fchmodat2 with AT_SYMLINK_NOFOLLOW gives EOPNOTSUPP
/// when the name is a link: one swapped in after fs.chmod's check, or for
/// a new directory from fs.makeDir or fs.makeTempDir. That must never
/// fall back to fchmodat by name, which follows the link, even outside
/// fs.under (a maintainer's read of the code). strace gives every
/// fchmodat2 call EOPNOTSUPP and logs fchmodat2 and fchmodat: each mode
/// setter reports an error, no mode changes, and no fchmodat runs. None of
/// the names is a link, so the error is EOPNOTSUPP's, not "is a symbolic
/// link".
#[test]
fn eopnotsupp_from_fchmodat2_never_sets_a_mode_by_name() {
    let Some(strace) = strace_refusing_fchmodat2() else {
        eprintln!("skipping eopnotsupp_from_fchmodat2_never_sets_a_mode_by_name: no strace");
        return;
    };
    let source = format!(
        "{HELPERS}fn shown(r: str | IoError) -> str:
  if r:
    | is IoError: \"error \" + r.message
    | else: \"made\"

fn main[fs, args, log]():
  d = rootOf()
  f <= fs.chmod(d + \"/file\", mode: 0o600)
  print(\"file: \" + done(f))
  s <= fs.chmod(d + \"/sub\", mode: 0o700)
  print(\"directory: \" + done(s))
  z <= fs.chmod(d + \"/zero\", mode: 0o640)
  print(\"unreadable: \" + done(z))
  k <= fs.chmod(d + \"/sock\", mode: 0o600)
  print(\"socket: \" + done(k))
  m <= fs.makeDir(d + \"/made\", mode: 0o750)
  print(\"makeDir: \" + done(m))
  t <= fs.makeTempDir(\"lsc-\")
  print(\"makeTempDir: \" + shown(t))
"
    );
    let dir = fresh("eopnotsupp-build");
    let src = dir.join("eopnotsupp.lsc");
    std::fs::write(&src, source).unwrap();
    let native = dir.join("eopnotsupp");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let root = fresh("eopnotsupp");
    let readable = readable::Readable::new(&root);
    std::fs::create_dir(root.join("tmp")).unwrap();
    write(&root.join("file"), "f", 0o644);
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::set_permissions(root.join("sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
    write(&root.join("zero"), "z", 0o000);
    socket_file(&root, "sock");
    std::fs::set_permissions(root.join("sock"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Made before the run, so umask 777 leaves it readable.
    let log = dir.join("strace.log");
    std::fs::write(&log, "").unwrap();
    let command: Vec<PathBuf> = [
        strace,
        "-f".into(),
        "-qq".into(),
        "-o".into(),
        log.clone(),
        "-e".into(),
        "trace=fchmodat2,fchmodat".into(),
        "-e".into(),
        "inject=fchmodat2:error=EOPNOTSUPP".into(),
        native,
    ]
    .into();
    // Under umask 777 the new directories cannot be opened, the case where
    // the old fallback reached fchmodat by name.
    let out = run(&command, &root, 0o777);
    // EOPNOTSUPP is Linux's ENOTSUP (95), named.
    let error = "I/O failed: operation not supported (ENOTSUP)";
    assert_eq!(
        text(&out.stdout),
        format!(
            "file: {error}\ndirectory: {error}\nunreadable: {error}\nsocket: {error}\n\
             makeDir: {error}\nmakeTempDir: error {error}\n"
        ),
        "standard error: {}",
        text(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(0), "exit status (signal {:?})", out.status.signal());
    let trace = std::fs::read_to_string(&log).unwrap();
    // One fchmodat2 for each of the six calls, each refused.
    assert_eq!(trace.matches("= -1 EOPNOTSUPP").count(), 6, "the injection ran: {trace}");
    assert_eq!(trace.matches("(INJECTED)").count(), 6, "the injection ran: {trace}");
    assert!(!trace.contains("fchmodat("), "a mode was set by name: {trace}");
    assert_eq!(mode(&root.join("file")), 0o644);
    assert_eq!(mode(&root.join("sub")), 0o755);
    assert_eq!(mode(&root.join("zero")), 0o000);
    assert_eq!(mode(&root.join("sock")), 0o755);
    assert_eq!(mode(&root.join("made")), 0o000, "umask 777, and no mode set after");
    // `made`, makeTempDir's folder in tmp/ and `zero` are mode 0, inside
    // the run's target dir: give them back to their owner, as a panic
    // above does too, so no walk or removal of the target dir stops there.
    drop(readable);
    assert_eq!(readable::unreadable(&root), Vec::<PathBuf>::new(), "left unreadable");
}

#[test]
fn temporary_names_are_new_private_and_different() {
    same(
        "temp",
        "fn shown(r: str | IoError) -> str:
  if r:
    | is IoError: \"error \" + r.message
    | else: r

fn main[fs, args, log]():
  d = rootOf()
  stem = d + \"/tmp/lsc-\"
  a <= fs.makeTempDir(\"lsc-\")
  b <= fs.makeTempDir(\"lsc-\")
  f <= fs.makeTempFile(\"lsc-\")
  g <= fs.makeTempFile(\"lsc-\")
  for r in [shown(a), shown(b), shown(f), shown(g)]:
    print(if r.startsWith(stem) and r.length() == stem.length() + 16: \"named\" else: r)
  print(if shown(a) == shown(b) or shown(f) == shown(g): \"repeated\" else: \"different\")
  x <= fs.makeTempDir(\"a/b\")
  print(shown(x))
",
        0o000,
        |_| {},
        "named\nnamed\nnamed\nnamed\ndifferent\nerror a temporary name prefix cannot contain / or NUL\n",
        |root, label| {
            let mut dirs = 0;
            let mut files = 0;
            for entry in std::fs::read_dir(root.join("tmp")).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                assert!(name.starts_with("lsc-") && name.len() == 20, "{label}: {name}");
                assert!(name[4..].bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c)));
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    dirs += 1;
                    assert_eq!(mode(&entry.path()), 0o700, "{label}: umask 0 does not widen it");
                } else {
                    assert!(kind.is_file() && !kind.is_fifo(), "{label}");
                    files += 1;
                    assert_eq!(mode(&entry.path()), 0o600, "{label}");
                    assert_eq!(std::fs::metadata(entry.path()).unwrap().len(), 0, "{label}");
                }
            }
            assert_eq!((dirs, files), (2, 2), "{label}");
        },
    );
}

#[test]
fn under_refuses_paths_outside_the_narrowing() {
    same(
        "under",
        "fn made(r: str | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"made\"

fn work[fs, log](d: str):
  o <= fs.rename(d + \"/jail/a\", d + \"/outside/a\")
  print(\"rename out: \" + done(o))
  i <= fs.rename(d + \"/outside/secret\", d + \"/jail/secret\")
  print(\"rename in: \" + done(i))
  r <= fs.rename(d + \"/jail/a\", d + \"/jail/sub/b\", noReplace: true)
  print(\"rename inside: \" + done(r))
  k <= fs.rename(d + \"/jail/sub/b\", d + \"/jail/b\")
  print(\"rename up: \" + done(k))
  w <= fs.writeText(d + \"/outside/x\", \"x\", createNew: true)
  print(\"write out: \" + done(w))
  e <= fs.writeText(d + \"/jail/escape/x\", \"x\", createNew: true)
  print(\"write through a link: \" + done(e))
  c <= fs.writeText(d + \"/jail/c\", \"c\", createNew: true, mode: 0o600)
  print(\"write inside: \" + done(c))
  a <= fs.appendText(d + \"/jail/c\", \"d\")
  print(\"append inside: \" + done(a))
  h <= fs.chmod(d + \"/jail/c\", mode: 0o640)
  print(\"chmod inside: \" + done(h))
  s <= fs.chmod(d + \"/outside/secret\", mode: 0o600)
  print(\"chmod out: \" + done(s))
  t <= fs.makeTempDir(\"t\")
  print(\"temp out: \" + made(t))

fn main[fs, args, log]():
  d = rootOf()
  <= work[fs.under(d + \"/jail\"), log](d)
",
        0o022,
        |root| {
            std::fs::create_dir_all(root.join("jail/sub")).unwrap();
            std::fs::create_dir(root.join("outside")).unwrap();
            write(&root.join("jail/a"), "a", 0o644);
            write(&root.join("outside/secret"), "secret", 0o644);
            std::os::unix::fs::symlink(root.join("outside"), root.join("jail/escape")).unwrap();
        },
        "rename out: permission denied\nrename in: permission denied\nrename inside: ok\nrename up: ok\n\
write out: permission denied\nwrite through a link: permission denied\nwrite inside: ok\nappend inside: ok\n\
chmod inside: ok\nchmod out: permission denied\ntemp out: permission denied\n",
        |root, label| {
            let outside: Vec<_> =
                std::fs::read_dir(root.join("outside")).unwrap().map(|e| e.unwrap().file_name()).collect();
            assert_eq!(outside, ["secret"], "{label}");
            assert_eq!(mode(&root.join("outside/secret")), 0o644, "{label}");
            assert_eq!(read(&root.join("jail/b")), "a", "{label}");
            assert_eq!(read(&root.join("jail/c")), "cd", "{label}");
            assert_eq!(mode(&root.join("jail/c")), 0o640, "{label}");
            assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0, "{label}");
        },
    );
}

#[test]
fn mode_errors_are_compile_errors_for_literals() {
    for (source, message) in [
        ("fs.writeText(\"p\", \"t\", mode: 0o1000)", "`mode:` must be in 0..511"),
        ("fs.appendText(\"p\", \"t\", mode: -1)", "`mode:` must be in 0..511"),
        ("fs.chmod(\"p\", mode: 0o10000)", "`mode:` must be in 0..4095 (0o7777)"),
        ("fs.chmod(\"p\", 0o600)", "`fs.chmod` requires the `mode:` label"),
        ("fs.writeText(\"p\", \"t\", mode: 0o600, createNew: true)", "`createNew:` must come before `mode:`"),
        (
            "fs.writeText(\"p\", createNew: true)",
            "`fs.writeText` takes 2 arguments before its options, found 1",
        ),
        ("fs.rename(\"a\", \"b\", noreplace: true)", "unexpected argument label `noreplace`"),
        ("fs.writeBytes(\"p\", \"t\", createNew: true)", "expected `Bytes`"),
    ] {
        let dir = fresh("mode-error");
        std::fs::write(dir.join("main.lsc"), format!("fn main[fs]():\n  r <= {source}\n")).unwrap();
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["build", "--dev", "main.lsc", "-o", "main"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{source} compiled");
        let error = text(&out.stderr);
        assert!(error.contains(message), "{source}: {error}");
    }
}

/// Under node's permission model, which disables `fchmod`: a mode that the
/// umask leaves whole is made exactly; one that the umask would narrow is
/// refused, and the file is removed, as `makeDir` does there. `chmod` sets a
/// mode by path, which the model allows.
#[test]
fn node_permission_model_makes_exact_modes_or_refuses() {
    let permission = Command::new(node())
        .args(["--permission", "-e", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !node_available() || !permission {
        return;
    }
    let source = format!(
        "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  a <= fs.writeText(d + \"/a\", \"a\", createNew: true, mode: 0o640)
  print(\"kept: \" + done(a))
  b <= fs.writeText(d + \"/b\", \"b\", createNew: true, mode: 0o666)
  print(\"narrowed: \" + done(b))
  c <= fs.chmod(d + \"/a\", mode: 0o600)
  print(\"chmod: \" + done(c))
"
    );
    let targets = build("permission", &source);
    for (label, command) in targets.iter().filter(|(label, _)| matches!(*label, "node" | "poisoned")) {
        let root = fresh(&format!("permission-{label}"));
        let script = command[1].canonicalize().unwrap();
        let mut full = vec![command[0].clone()];
        full.push(format!("--allow-fs-read={}", script.display()).into());
        full.push(format!("--allow-fs-read={}", root.display()).into());
        full.push(format!("--allow-fs-write={}", root.display()).into());
        full.push("--permission".into());
        full.push(script);
        let out = run(&full, &root, 0o022);
        assert_eq!(
            text(&out.stdout),
            "kept: ok\nnarrowed: permission denied\nchmod: ok\n",
            "{label}: {}",
            text(&out.stderr)
        );
        assert_eq!(mode(&root.join("a")), 0o600, "{label}");
        assert!(!root.join("b").exists(), "{label}");
    }
}

/// `fs.swap(a, b)`: native
/// swaps the two names in one step, each file with its own mode, a link
/// swapped itself; node, which has no such call, checks the paths as
/// native does and gives `unsupported`, moving nothing. A missing name is
/// `not found`, named `a`, on both; an empty path is refused on both; a
/// name outside the narrowing, or the narrowing's root, is `permission
/// denied`.
#[test]
fn swap_exchanges_two_names() {
    let program = format!(
        "{HELPERS}fn kindOf(r: IoError) -> str:
  if r is NotFoundError: return \"notFound\"
  if r is SandboxError: return \"sandbox\"
  if r is UnsupportedError: return \"unsupported\"
  \"other\"

fn tried[fs, log](label: str, a: str, b: str):
  r <= fs.swap(a, b)
  print(label + \": \" + done(r))
  if r is IoError: print(\"  \" + kindOf(r) + \" \" + (r.path ?: \"(none)\").endsWith(\"/a\").text())

fn main[fs, args, log]():
  d = rootOf()
  <= tried(\"same\", d + \"/a\", d + \"/a\")
  <= tried(\"hard link\", d + \"/a\", d + \"/hard\")
  <= tried(\"files\", d + \"/a\", d + \"/b\")
  <= tried(\"link and directory\", d + \"/link\", d + \"/dir\")
  <= tried(\"missing\", d + \"/a\", d + \"/missing\")
  <= tried(\"through a file\", d + \"/target/x\", d + \"/b\")
  <= tried[fs.under(d), log](\"narrowed missing\", d + \"/a\", d + \"/missing\")
  <= tried[fs.under(d), log](\"narrowed same\", d + \"/b\", d + \"/b\")
  <= tried(\"empty\", \"\", d + \"/a\")
  <= tried[fs.under(d + \"/dir\"), log](\"outside\", d + \"/a\", d + \"/b\")
  <= tried[fs.under(d + \"/jail\"), log](\"root\", d + \"/jail\", d + \"/jail/x\")
"
    );
    for (label, command) in build("swap", &program) {
        let root = fresh(&format!("swap-{label}"));
        std::fs::create_dir(root.join("tmp")).unwrap();
        write(&root.join("a"), "A", 0o600);
        std::fs::hard_link(root.join("a"), root.join("hard")).unwrap();
        write(&root.join("b"), "B", 0o644);
        write(&root.join("target"), "T", 0o644);
        std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
        std::fs::create_dir(root.join("dir")).unwrap();
        std::fs::create_dir(root.join("jail")).unwrap();
        write(&root.join("jail/x"), "X", 0o644);
        let out = run(&command, &root, 0o022);
        let native = matches!(label, "native" | "no-fchmodat2");
        let unsupported = "not supported by the file system\n  unsupported true\n";
        // Node names `a` in its error, the link in the second case.
        let link_unsupported = "not supported by the file system\n  unsupported false\n";
        let expected = format!(
            "same: ok\nhard link: {}files: {}link and directory: {}missing: not found\n  notFound true\nthrough a file: not found\n  notFound false\nnarrowed missing: not found\n  notFound true\nnarrowed same: ok\nempty: the path is empty\n  notFound false\noutside: permission denied\n  sandbox true\nroot: permission denied\n  sandbox false\n",
            if native { "ok\n" } else { unsupported },
            if native { "ok\n" } else { unsupported },
            if native { "ok\n" } else { link_unsupported },
        );
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{label}: standard error");
        assert_eq!(out.status.code(), Some(0), "{label}: exit status (signal {:?})", out.status.signal());
        if native {
            assert_eq!(read(&root.join("a")), "B", "{label}");
            assert_eq!(mode(&root.join("a")), 0o644, "{label}: each file keeps its mode");
            assert_eq!(read(&root.join("b")), "A", "{label}");
            assert_eq!(mode(&root.join("b")), 0o600, "{label}");
            assert!(is_link(&root.join("dir")), "{label}: a link is swapped itself");
            assert!(root.join("link").is_dir() && !is_link(&root.join("link")), "{label}");
        } else {
            assert_eq!(read(&root.join("a")), "A", "{label}: node moves nothing");
            assert_eq!(read(&root.join("b")), "B", "{label}");
            assert!(is_link(&root.join("link")) && root.join("dir").is_dir(), "{label}");
        }
        assert_eq!(read(&root.join("target")), "T", "{label}: a link's target is never touched");
        assert_eq!(read(&root.join("hard")), "A", "{label}: its hard link keeps it");
        assert_eq!(read(&root.join("jail/x")), "X", "{label}");
    }
}

/// Where renameat2 has no RENAME_NOREPLACE (NFS, AWS EFS among
/// them, answers EINVAL), `fs.rename(noReplace: true)` links the file at
/// its new name, which fails where the name exists, then unlinks the old
/// one. The hook build (`--test-clock-hook`, `renameHookErrno`) makes the
/// no-replace renameat2 answer EINVAL where LSC_TEST_RENAME_EINVAL is
/// "1", so this runs on any file system. With it: an existing target,
/// a dangling link's name among them, is refused and nothing moves; an
/// absent one gets the file, with one name and its bytes and mode; a
/// symbolic link moves itself; a missing source is "not found"; a
/// directory moved into itself is EINVAL's "I/O failed: invalid
/// argument (EINVAL)", with no
/// fallback, as renameat2 answers it on every file system; a target that
/// already is a hard link of the source is "already exists", with both
/// names kept (the fallback's check of an NFS EEXIST takes only a link
/// count one higher than the source's as its own link); and a
/// directory, which can't be linked, is "not supported by the file
/// system" and stays, as does an empty directory at its target. The same
/// build without the variable, where renameat2 refuses itself, prints the
/// same lines for everything but the directories, which it moves or
/// refuses as "already exists".
#[test]
fn no_replace_without_renameat2_flags_links_then_unlinks() {
    use std::os::unix::fs::MetadataExt;
    let dir = fresh("no-replace-link");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        format!(
            "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  r <= fs.rename(d + \"/a\", d + \"/b\", noReplace: true)
  print(\"existing: \" + done(r))
  l <= fs.rename(d + \"/a\", d + \"/dangling\", noReplace: true)
  print(\"dangling link: \" + done(l))
  s <= fs.rename(d + \"/a\", d + \"/c\", noReplace: true)
  print(\"absent: \" + done(s))
  k <= fs.rename(d + \"/link\", d + \"/moved-link\", noReplace: true)
  print(\"link: \" + done(k))
  m <= fs.rename(d + \"/missing\", d + \"/e\", noReplace: true)
  print(\"missing: \" + done(m))
  i <= fs.rename(d + \"/sub\", d + \"/sub/inner\", noReplace: true)
  print(\"into itself: \" + done(i))
  h <= fs.rename(d + \"/h1\", d + \"/h2\", noReplace: true)
  print(\"its own hard link: \" + done(h))
  f <= fs.rename(d + \"/sub\", d + \"/full\", noReplace: true)
  print(\"directory over an empty one: \" + done(f))
  t <= fs.rename(d + \"/sub\", d + \"/moved-sub\", noReplace: true)
  print(\"directory: \" + done(t))
"
        ),
    )
    .unwrap();
    let exe = dir.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let fixture = |root: &Path| {
        std::fs::create_dir(root).unwrap();
        write(&root.join("a"), "new", 0o640);
        write(&root.join("b"), "old", 0o644);
        write(&root.join("target"), "target", 0o644);
        std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling")).unwrap();
        std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        write(&root.join("sub").join("kept"), "kept", 0o644);
        std::fs::create_dir(root.join("full")).unwrap();
        write(&root.join("h1"), "linked", 0o644);
        std::fs::hard_link(root.join("h1"), root.join("h2")).unwrap();
    };
    let hooked = dir.join("hooked");
    fixture(&hooked);
    let out = Command::new(&exe).arg(&hooked).env("LSC_TEST_RENAME_EINVAL", "1").output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let common = "existing: already exists\ndangling link: already exists\nabsent: ok\nlink: ok\nmissing: not found\ninto itself: I/O failed: invalid argument (EINVAL)\nits own hard link: already exists\n";
    // Darwin refuses an existing destination during its read-only precheck,
    // before the injected unsupported syscall can reach the directory fallback.
    let existing_directory =
        if cfg!(target_os = "macos") { "already exists" } else { "not supported by the file system" };
    assert_eq!(
        text(&out.stdout),
        format!(
            "{common}directory over an empty one: {existing_directory}\ndirectory: not supported by the file system\n"
        )
    );
    assert_eq!(read(&hooked.join("b")), "old", "the existing target is unchanged");
    assert!(is_link(&hooked.join("dangling")));
    assert!(!hooked.join("a").exists(), "the old name is gone");
    assert_eq!(read(&hooked.join("c")), "new");
    assert_eq!(mode(&hooked.join("c")), 0o640, "the moved file keeps its mode");
    assert_eq!(std::fs::metadata(hooked.join("c")).unwrap().nlink(), 1, "one name, not two");
    assert!(!hooked.join("link").exists() && is_link(&hooked.join("moved-link")), "a link moves itself");
    assert_eq!(read(&hooked.join("moved-link")), "target");
    assert_eq!(read(&hooked.join("sub").join("kept")), "kept", "the directory stays");
    assert!(!hooked.join("moved-sub").exists());
    assert!(
        hooked.join("full").is_dir() && std::fs::read_dir(hooked.join("full")).unwrap().next().is_none(),
        "the empty directory at the target is untouched"
    );
    assert_eq!(read(&hooked.join("h1")), "linked", "a hard link at the target keeps both names");
    assert_eq!(std::fs::metadata(hooked.join("h2")).unwrap().nlink(), 2);
    let plain = dir.join("plain");
    fixture(&plain);
    let out = Command::new(&exe).arg(&plain).env_remove("LSC_TEST_RENAME_EINVAL").output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!("{common}directory over an empty one: already exists\ndirectory: ok\n"),
        "for a file the fallback answers as renameat2's own no-replace does"
    );
    assert_eq!(read(&plain.join("moved-sub").join("kept")), "kept");
    assert_eq!(read(&plain.join("h1")), "linked");
    assert_eq!(std::fs::metadata(plain.join("h2")).unwrap().nlink(), 2);
}

/// The link-then-unlink fallback where the target already names the file
/// and another process links it at a third name in the moment before the
/// fallback's own link. The hook build's LSC_TEST_RENAME_LINKED makes that
/// third link (`renameRaceLink`) just before the fallback's link. Without a
/// check of the target before the link, the fallback's link would fail
/// with EEXIST and find the target with one link more than the source had,
/// which is what NFS's EEXIST for the fallback's own link looks like, and
/// the move would go on. With the check, the refusal comes first and no
/// third link is made. The move must be refused with "already exists", as
/// renameat2's own no-replace refuses it, and the source must keep its
/// name.
#[test]
fn no_replace_fallback_keeps_a_target_that_already_names_the_file() {
    use std::os::unix::fs::MetadataExt;
    let dir = fresh("no-replace-race");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        format!(
            "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  h <= fs.rename(d + \"/h1\", d + \"/h2\", noReplace: true)
  print(\"its own hard link, linked elsewhere meanwhile: \" + done(h))
"
        ),
    )
    .unwrap();
    let exe = dir.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let root = dir.join("root");
    std::fs::create_dir(&root).unwrap();
    write(&root.join("h1"), "linked", 0o644);
    std::fs::hard_link(root.join("h1"), root.join("h2")).unwrap();
    let out = Command::new(&exe)
        .arg(&root)
        .env("LSC_TEST_RENAME_EINVAL", "1")
        .env("LSC_TEST_RENAME_LINKED", root.join("h3"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "its own hard link, linked elsewhere meanwhile: already exists\n",
        "a target that already names the file is refused, as renameat2's no-replace refuses it"
    );
    assert_eq!(read(&root.join("h1")), "linked", "the source keeps its name");
    assert_eq!(read(&root.join("h2")), "linked", "the target is unchanged");
    let links = std::fs::metadata(root.join("h1")).unwrap().nlink();
    let raced = root.join("h3").exists();
    assert_eq!(links, if raced { 3 } else { 2 }, "no name of the file was removed");
}

/// ENOSYS (a kernel without renameat2)
/// and ENOTSUP (no RENAME_NOREPLACE, as macOS's renameatx_np answers) reach
/// the link-then-unlink fallback as EINVAL does; an error that says the
/// move itself failed, such as EACCES, does not, and stays the answer. The
/// hook build's LSC_TEST_RENAME_EINVAL takes the error number to fake
/// (`renameHookErrno`). Linux's numbers: the macOS ones differ.
#[test]
#[cfg(target_os = "linux")]
fn no_replace_falls_back_for_enosys_and_enotsup_and_not_for_eacces() {
    let dir = fresh("no-replace-errnos");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        format!(
            "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  s <= fs.rename(d + \"/a\", d + \"/c\", noReplace: true)
  print(\"absent: \" + done(s))
  r <= fs.rename(d + \"/b\", d + \"/c\", noReplace: true)
  print(\"existing: \" + done(r))
"
        ),
    )
    .unwrap();
    let exe = dir.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    for (errno, want) in [
        ("38", "absent: ok\nexisting: already exists\n"),
        ("95", "absent: ok\nexisting: already exists\n"),
        ("13", "absent: permission denied\nexisting: permission denied\n"),
    ] {
        let root = dir.join(format!("errno-{errno}"));
        std::fs::create_dir(&root).unwrap();
        write(&root.join("a"), "new", 0o644);
        write(&root.join("b"), "other", 0o644);
        let out = Command::new(&exe).arg(&root).env("LSC_TEST_RENAME_EINVAL", errno).output().unwrap();
        assert!(out.status.success(), "{errno}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), want, "errno {errno}");
        if errno == "13" {
            assert_eq!(read(&root.join("a")), "new", "EACCES moves nothing");
            assert!(!root.join("c").exists(), "EACCES moves nothing");
        } else {
            assert_eq!(read(&root.join("c")), "new", "errno {errno}: the fallback moved the file");
            assert!(!root.join("a").exists());
            assert_eq!(read(&root.join("b")), "other", "errno {errno}: the existing target stays");
        }
    }
}

/// An error number the runtime has no row for is
/// named by its number, "I/O failed: errno <n>", and stays `other`; one
/// with a row is named words first; a real EIO is named too, since the
/// runtime's own refusals carry `noErrno` now, not 5.
/// The hook build fakes renameat2's answer
/// (`renameHookErrno`). Linux's numbers: 133 is EHWPOISON, which has no
/// row. Node cannot be made to answer an errno by test (its `fs` calls are
/// bound before any prelude runs), so this pins native's form only.
#[test]
#[cfg(target_os = "linux")]
fn an_errno_with_no_row_is_named_by_its_number() {
    let dir = fresh("errno-no-row");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        format!(
            "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  r <= fs.rename(d + \"/a\", d + \"/c\", noReplace: true)
  print(\"rename: \" + done(r))
  if r is OtherIoError: print(\"kind: other\")
  elif r is IoError: print(\"kind: another\")
"
        ),
    )
    .unwrap();
    let exe = dir.join("main");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    for (errno, want) in [
        ("133", "rename: I/O failed: errno 133\nkind: other\n"),
        ("4", "rename: I/O failed: interrupted system call (EINTR)\nkind: other\n"),
        ("5", "rename: I/O failed: input/output error (EIO)\nkind: other\n"),
    ] {
        let root = dir.join(format!("errno-{errno}"));
        std::fs::create_dir(&root).unwrap();
        write(&root.join("a"), "new", 0o644);
        let out = Command::new(&exe).arg(&root).env("LSC_TEST_RENAME_EINVAL", errno).output().unwrap();
        assert!(out.status.success(), "{errno}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), want, "errno {errno}");
        assert_eq!(read(&root.join("a")), "new", "errno {errno}: nothing moved");
    }
}
