//! `fs.chown(path, owner: u, group: g)`, `FileInfo`'s `uid` and `gid`, and
//! `fs.chmod` with the set-user-ID, set-group-ID and sticky bits, 0..0o7777
//! (docs/m11-files.md, item 5.3 and "Owner and group"; docs/reference.md).
//!
//! 1. Natively, as a user who is not root: a group by id and by name (from
//!    /etc/group), the owner by id (the user's own) and by name, both at
//!    once, and `fs.info`'s `uid` and `gid` after. A link at the path is
//!    refused and its target keeps its group; a missing path, an id out of
//!    range and a name the file does not list are errors.
//! 2. `fs.chmod` sets 0o2775 (set-group-ID) and 0o1777 (sticky) on a
//!    directory and 0o4755 (set-user-ID) on a file, natively and on node;
//!    a mode past 0o7777 is a compile error as a literal and `mode must be
//!    in 0..0o7777` at run time.
//! 3. The checker: neither label, a literal out of range, a `bool`, and a
//!    positional id are compile errors; `fs.chown` needs `fs.write`.
//! 4. On node, `fs.chown` is a compile error that says so.
//! 5. macOS's route (fchownat, 468, with its AT_SYMLINK_NOFOLLOW) builds
//!    for macOS arm64; it is cross-built only here.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fs_chown")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `id <flag>`'s numbers: `-u` the user, `-g` the group, `-G` every group.
fn ids(flag: &str) -> Vec<u32> {
    let out = Command::new("id").arg(flag).output().unwrap();
    assert!(out.status.success(), "id {flag}");
    text(&out.stdout).split_whitespace().map(|w| w.parse().unwrap()).collect()
}

/// The first name that `file` (/etc/passwd or /etc/group) gives `id`.
fn name_of(file: &str, id: u32) -> Option<String> {
    let listed = std::fs::read_to_string(file).ok()?;
    listed.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let lead = line.chars().next()?;
        (fields.len() >= 3 && !"+-#".contains(lead) && fields[2] == id.to_string())
            .then(|| fields[0].to_string())
    })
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

fn ids[fs](path: str) -> str:
  i <= fs.info(path)
  if i:
    | is IoError: i.message
    | else: f'${i.uid} ${i.gid}'

";

/// The program's lines for `fs.chown`, with `gid` and `group` (its name)
/// the group to set, and `uid` and `user` the user's own.
fn chown_program(uid: u32, user: &str, gid: u32, group: &str) -> String {
    format!(
        "{HELPERS}fn main[fs, args, log]():
  d = rootOf()
  a <= fs.chown(d + \"/byid\", group: {gid})
  a_ids <= ids(d + \"/byid\")
  print(\"group id: \" + done(a) + \" \" + a_ids)
  b <= fs.chown(d + \"/sub\", group: \"{group}\")
  b_ids <= ids(d + \"/sub\")
  print(\"group name: \" + done(b) + \" \" + b_ids)
  o <= fs.chown(d + \"/both\", owner: {uid}, group: {gid})
  o_ids <= ids(d + \"/both\")
  print(\"both: \" + done(o) + \" \" + o_ids)
  u <= fs.chown(d + \"/byname\", owner: \"{user}\")
  u_ids <= ids(d + \"/byname\")
  print(\"owner name: \" + done(u) + \" \" + u_ids)
  l <= fs.chown(d + \"/link\", group: {gid})
  print(\"link: \" + done(l))
  m <= fs.chown(d + \"/missing\", group: {gid})
  print(\"missing: \" + done(m))
  far = 4294967295
  r <= fs.chown(d + \"/byid\", group: far)
  print(\"range: \" + done(r))
  minus = d.length().sub(d.length().add(1, saturate), saturate)
  g1 <= fs.chown(d + \"/byid\", group: minus)
  print(\"group -1: \" + done(g1))
  o1 <= fs.chown(d + \"/byid\", owner: minus, group: {gid})
  print(\"owner -1: \" + done(o1))
  n <= fs.chown(d + \"/byid\", group: \"lsc-no-such-group-x\")
  print(\"no group: \" + done(n))
  w <= fs.chown(d + \"/byid\", owner: \"lsc-no-such-user-x\")
  print(\"no user: \" + done(w))
  e <= fs.chown(d + \"/byid\", group: \"\")
  print(\"empty: \" + done(e))
"
    )
}

#[test]
fn chown_sets_the_group_and_owner_by_id_and_by_name() {
    let uid = ids("-u")[0];
    let primary = ids("-g")[0];
    // A group of this user's that /etc/group names, another than the
    // files' own where there is one, so the change shows.
    let mut groups = ids("-G");
    groups.sort_by_key(|g| *g == primary);
    let Some((gid, group)) = groups.iter().find_map(|g| name_of("/etc/group", *g).map(|n| (*g, n))) else {
        eprintln!("fs_chown: /etc/group names none of this user's groups; skipped");
        return;
    };
    let Some(user) = name_of("/etc/passwd", uid) else {
        eprintln!("fs_chown: /etc/passwd has no entry for uid {uid}; skipped");
        return;
    };
    if uid == 0 {
        eprintln!("fs_chown: running as root; the expectations are a plain user's, skipped");
        return;
    }
    let dir = fresh("chown");
    std::fs::write(dir.join("main.lsc"), chown_program(uid, &user, gid, &group)).unwrap();
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));

    let root = fresh("chown-tree");
    for name in ["byid", "both", "byname", "target"] {
        std::fs::write(root.join(name), name).unwrap();
    }
    std::fs::create_dir(root.join("sub")).unwrap();
    std::os::unix::fs::symlink("target", root.join("link")).unwrap();
    let before = std::fs::metadata(root.join("target")).unwrap().gid();
    let link_before = std::fs::symlink_metadata(root.join("link")).unwrap().gid();
    let byname = std::fs::metadata(root.join("byname")).unwrap().gid();

    let run = Command::new(dir.join("main")).arg(&root).output().unwrap();
    let stdout = text(&run.stdout);
    assert!(run.status.success(), "{stdout}{}", text(&run.stderr));
    let expected = format!(
        "group id: ok {uid} {gid}\ngroup name: ok {uid} {gid}\nboth: ok {uid} {gid}\n\
owner name: ok {uid} {byname}\nlink: is a symbolic link\nmissing: not found\n\
range: an owner or group id must be in 0..4294967294\n\
group -1: an owner or group id must be in 0..4294967294\n\
owner -1: an owner or group id must be in 0..4294967294\n\
no group: invalid group: /etc/group has no such name\n\
no user: invalid user: /etc/passwd has no such name\n\
empty: invalid group: /etc/group has no such name\n"
    );
    assert_eq!(stdout, expected);
    for name in ["byid", "sub", "both"] {
        assert_eq!(std::fs::metadata(root.join(name)).unwrap().gid(), gid, "{name}");
    }
    // Neither the link nor what it leads to changed.
    assert_eq!(std::fs::metadata(root.join("target")).unwrap().gid(), before);
    assert_eq!(std::fs::symlink_metadata(root.join("link")).unwrap().gid(), link_before);
}

/// A group this user is not in: the kernel's refusal, "permission
/// denied", and the file keeps its group. Root may set any, so not as
/// root.
#[test]
fn chown_to_a_group_the_user_is_not_in_is_refused() {
    if ids("-u")[0] == 0 {
        eprintln!("fs_chown: running as root; skipped");
        return;
    }
    let mine = ids("-G");
    let Some(other) = (0..65534u32).find(|g| !mine.contains(g)) else {
        return;
    };
    let dir = fresh("refused");
    let source = format!(
        "{HELPERS}fn main[fs, args, log]():\n  d = rootOf()\n  r <= fs.chown(d + \"/f\", group: {other})\n  print(\"other: \" + done(r))\n"
    );
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let root = fresh("refused-tree");
    std::fs::write(root.join("f"), "f").unwrap();
    let before = std::fs::metadata(root.join("f")).unwrap().gid();
    let run = Command::new(dir.join("main")).arg(&root).output().unwrap();
    assert_eq!(text(&run.stdout), "other: permission denied\n", "{}", text(&run.stderr));
    assert_eq!(std::fs::metadata(root.join("f")).unwrap().gid(), before);
}

/// Outside an `fs.under` narrowing, `fs.chown` is refused before any
/// system call: "permission denied", the file untouched.
#[test]
fn chown_holds_to_fs_under() {
    let gid = ids("-g")[0];
    let dir = fresh("under");
    let source = format!(
        "{HELPERS}fn set[fs.write](path: str) -> null | IoError:\n  r <= fs.chown(path, group: {gid})\n  r\n\nfn main[fs, args, log]():\n  d = rootOf()\n  inside <= set[fs.under(d + \"/jail\")](d + \"/jail/f\")\n  print(\"inside: \" + done(inside))\n  outside <= set[fs.under(d + \"/jail\")](d + \"/f\")\n  print(\"outside: \" + done(outside))\n"
    );
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let root = fresh("under-tree");
    std::fs::create_dir(root.join("jail")).unwrap();
    std::fs::write(root.join("jail/f"), "f").unwrap();
    std::fs::write(root.join("f"), "f").unwrap();
    let run = Command::new(dir.join("main")).arg(&root).output().unwrap();
    assert_eq!(text(&run.stdout), "inside: ok\noutside: permission denied\n", "{}", text(&run.stderr));
}

const CHMOD: &str = "fn done(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

fn main[fs, args, log]():
  d = rootOf()
  g <= fs.chmod(d + \"/shared\", mode: 0o2775)
  print(\"setgid: \" + done(g))
  t <= fs.chmod(d + \"/drop\", mode: 0o1777)
  print(\"sticky: \" + done(t))
  u <= fs.chmod(d + \"/tool\", mode: 0o4755)
  print(\"setuid: \" + done(u))
  i <= fs.info(d + \"/shared\")
  if i is FileInfo: print(f'info: ${i.mode}')
  big = 4096
  r <= fs.chmod(d + \"/tool\", mode: big)
  print(\"range: \" + done(r))
";

fn chmod_tree(label: &str) -> PathBuf {
    let root = fresh(&format!("chmod-{label}"));
    std::fs::create_dir(root.join("shared")).unwrap();
    std::fs::create_dir(root.join("drop")).unwrap();
    std::fs::write(root.join("tool"), "t").unwrap();
    root
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

fn check_chmod(root: &Path, stdout: &str, label: &str) {
    assert_eq!(
        stdout,
        format!("setgid: ok\nsticky: ok\nsetuid: ok\ninfo: {}\nrange: mode must be in 0..0o7777\n", 0o2775),
        "{label}"
    );
    assert_eq!(mode(&root.join("shared")), 0o2775, "{label}");
    assert_eq!(mode(&root.join("drop")), 0o1777, "{label}");
    assert_eq!(mode(&root.join("tool")), 0o4755, "{label}");
}

#[test]
fn chmod_sets_setgid_sticky_and_setuid() {
    let dir = fresh("chmod");
    std::fs::write(dir.join("main.lsc"), CHMOD).unwrap();
    let out = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let root = chmod_tree("native");
    let run = Command::new(dir.join("main")).arg(&root).output().unwrap();
    check_chmod(&root, &text(&run.stdout), "native");

    if !node_available() {
        eprintln!("fs_chown: no node here; native only");
        return;
    }
    let out = lsc(&dir, &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let root = chmod_tree("node");
    let run = Command::new("node").arg(dir.join("main.mjs")).arg(&root).output().unwrap();
    check_chmod(&root, &text(&run.stdout), "node");
}

#[test]
fn the_checker_refuses_bad_calls() {
    for (source, message) in [
        ("r <= fs.chown(\"p\")", "`fs.chown` needs `owner:`, `group:` or both"),
        ("r <= fs.chown(\"p\", group: -1)", "`group:` must be in 0..4294967294"),
        ("r <= fs.chown(\"p\", owner: 4294967295)", "`owner:` must be in 0..4294967294"),
        ("r <= fs.chown(\"p\", group: true)", "`group:` is an id, an `int`, or a name, a `str`"),
        ("r <= fs.chown(\"p\", gid: 20)", "the label is `group:`"),
        (
            "r <= fs.chown(\"p\", owner: null, group: 20)",
            "`owner:` takes an id (`int`) or a name (`str`), not `null`",
        ),
        (
            "g: int | null = 20\n  r <= fs.chown(\"p\", group: g)",
            "`group:` is an id, an `int`, or a name, a `str`",
        ),
        ("r <= fs.chown(\"p\", 20)", "fs.chown"),
        ("r = fs.chown(\"p\", group: 20)", "<="),
        ("r <= fs.chmod(\"p\", mode: 0o10000)", "`mode:` must be in 0..4095 (0o7777)"),
        ("r <= fs.chgrp(\"p\", \"staff\")", "fs.chown(path, group: g)"),
    ] {
        let dir = fresh("checker");
        std::fs::write(dir.join("main.lsc"), format!("fn main[fs]():\n  {source}\n")).unwrap();
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(!out.status.success(), "{source} passed the check");
        let error = text(&out.stderr);
        assert!(error.contains(message), "{source}: {error}");
    }
    // `fs.chown` needs `fs.write`: a function given only `fs.read` cannot.
    let dir = fresh("checker-cap");
    let source = "fn set[fs.read](p: str) -> null | IoError:\n  r <= fs.chown(p, group: 20)\n  r\n\nfn main[fs]():\n  r <= set[fs.read](\"p\")\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "fs.chown under fs.read passed the check");
    assert!(text(&out.stderr).contains("fs.write"), "{}", text(&out.stderr));
}

/// Under `lsc run --os-sandbox`, a `main` with only `fs.write`
/// cannot read /etc/group: a name fails with that open's own error,
/// `permission denied` of kind `permission`, never "no such name", and
/// an id still works. Where the kernel has no Landlock, skipped.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_cannot_be_read_keeps_the_read_error() {
    let gid = ids("-g")[0];
    let Some(group) = name_of("/etc/group", gid) else {
        eprintln!("fs_chown: /etc/group does not name gid {gid}; skipped");
        return;
    };
    let dir = fresh("sandbox");
    std::fs::write(dir.join("f"), "f").unwrap();
    let file = dir.join("f");
    let source = format!(
        "fn main[fs.write, log]():\n  n <= fs.chown(\"{f}\", group: \"{group}\")\n  if n is PermissionError: _ <= log.out(f'name: ${{n.message}} permission')\n  elif n is IoError: _ <= log.out(f'name: ${{n.message}} other')\n  else: _ <= log.out(\"name: ok\")\n  i <= fs.chown(\"{f}\", group: {gid})\n  if i is IoError: _ <= log.out(f'id: ${{i.message}}')\n  else: _ <= log.out(\"id: ok\")\n",
        f = file.display()
    );
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc"]);
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    if stderr.contains("Landlock") {
        eprintln!("fs_chown: no Landlock here; skipped: {stderr}");
        return;
    }
    assert!(out.status.success(), "{stdout}{stderr}");
    assert_eq!(stdout, "name: permission denied permission\nid: ok\n", "{stderr}");
}

#[test]
fn node_refuses_chown_at_compile_time() {
    let dir = fresh("node");
    std::fs::write(dir.join("main.lsc"), "fn main[fs]():\n  r <= fs.chown(\"p\", group: 20)\n").unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(!out.status.success(), "the node build passed");
    let error = text(&out.stderr);
    assert!(error.contains("`fs.chown` is native only for now"), "{error}");
}

#[test]
fn macos_builds() {
    let dir = fresh("macos");
    let source = "fn main[fs, log]():\n  r <= fs.chown(\"p\", owner: \"nobody\", group: 20)\n  if r is IoError: _ <= log.out(r.message)\n  m <= fs.chmod(\"p\", mode: 0o2775)\n  if m is IoError: _ <= log.out(m.message)\n";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", "main-macos"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}
