//! `fs.acl(path)`: the macOS ACL of what is at `path` itself as
//! `List<FsAclEntry> | IoError` (compiler/lsc2/carried/fs_acl.lsc over the
//! hidden `fs.aclStats`: runtime/io.lsc's `aclStatsCall` with
//! runtime/darwin.lsc's getattrlistat and fpathconf, and node's
//! `$fsOpAclStats`). Every failure to read an ACL is an error, never an
//! empty list.
//!
//! 1. tests/fs_acl/acl.lsc, natively. Off macOS (`OTHER`) every read is
//!    an `UnsupportedError`, "fs.acl reads an ACL on macOS only", a
//!    missing path's too; an empty path is the usual `NotFoundError`. On
//!    macOS (`DARWIN`) it sets ACLs with chmod(1) on files it made and
//!    reads each back: no ACL on a file or a folder; one allow entry; one
//!    deny entry; a deny and an allow in their order; an entry inherited
//!    by a file and by a folder; a link's own ACL, never its target's,
//!    with one and without; an ACL emptied by `chmod -a` and one removed
//!    by `chmod -N`; then a missing path (`NotFoundError`), a folder on
//!    the way of mode 0 (`PermissionError`, EACCES), devfs's /dev/null, a
//!    volume that keeps no ACLs (`UnsupportedError`), and a path out of a
//!    narrowing (`SandboxError`) beside one inside it. Skipped as root,
//!    who may search a folder of mode 0.
//! 2. node has no getattrlist: `unsupported` on every system (`NODE`,
//!    from `NODE_PROGRAM`).
//! 3. User code cannot call the hidden `fs.aclStats`, and `fs.acl` takes
//!    one argument.
//! 4. `FsAclEntry` is a built-in name: a program's own is refused, and
//!    `lsc fix` renames it with its uses (docs/upgrading/next/fs-acl.md).
//! 5. `macos_builds` cross-builds the program for arm64-macos. Compilers
//!    stay off the Mac, so `DARWIN` was checked by running that build on a
//!    macOS CI host (macOS 27.2, as `pr-run` in the macOS CI run sandbox), whose
//!    lines were these but devfs's: run.sb refuses /dev itself, so there
//!    /dev/null is `permission permission denied`, an error too. The devfs line
//!    was seen once on a Mac with no such sandbox. The mutant whose `aclFailed` gives an empty list gave `ok 0` for
//!    the missing path and the folder of mode 0 on that host; the one whose
//!    platform check gives an empty list gave `ok 0` on Linux.
//! 6. A filesec's length is exactly what its entry count makes, 44 + 24 *
//!    count (44 for KAUTH_FILESEC_NOACL), as XNU packs it; one longer or
//!    shorter is an `InvalidDataError`, never a list cut at the count. No kernel gives such an
//!    answer, so `FIXTURE_PROGRAM`, built with the test-only
//!    `--test-clock-hook`, reads crafted answers from the file
//!    LSC_TEST_ACL_ANSWER names (runtime/io.lsc, `aclFixture`), on the
//!    Linux and macOS native targets (node refuses on every system). With
//!    `aclEntries`' old checks (only a filesec too short for its count
//!    refused) the longer one gave `ok 1`, and NOACL and a count of 0 with
//!    an entry's bytes held gave `ok 0`. A file shorter than the length it
//!    states is an `InvalidDataError` too: read as 4,096 bytes whatever
//!    the file held (an earlier version of the hook), `answer(0, 0)` less its
//!    last 4 bytes gave `ok 0`.
//! 7. A build without the hook never reads LSC_TEST_ACL_ANSWER.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The program, with one line for each case (its header says which).
const PROGRAM: &str = include_str!("fs_acl/acl.lsc");

/// Its lines off macOS, natively.
const OTHER: &str = "platform: error unsupported fs.acl reads an ACL on macOS only
missing: error unsupported fs.acl reads an ACL on macOS only
empty path: error notFound the path is empty
";

/// node's program: its folder, a missing path and an empty one. node has
/// no `fs.symlink` yet, so `PROGRAM` doesn't build there.
const NODE_PROGRAM: &str = r#"fn main[fs, log]() -> null | IoError:
  made <= fs.makeTempDir("fs-acl-")
  dir = made!
  for path in [dir, dir + "/missing", ""]:
    r <= fs.acl(path)
    if r is UnsupportedError:
      _ <= log.out(f'unsupported ${r.message}')
    elif r is NotFoundError:
      _ <= log.out(f'notFound ${r.message}')
    elif r is IoError:
      _ <= log.out(f'other ${r.message}')
    else:
      _ <= log.out(f'ok ${r.length()}')
  await fs.removeDir(dir)!
  null
"#;

/// `NODE_PROGRAM`'s lines on node, on every system.
const NODE: &str = "unsupported fs.acl reads an ACL natively on macOS only: node has no getattrlist
unsupported fs.acl reads an ACL natively on macOS only: node has no getattrlist
notFound the path is empty
";

/// Its lines on macOS, natively, as a user other than root. `everyone`
/// is ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C and `staff`
/// ABCDEFAB-CDEF-ABCD-EFAB-CDEF00000014 on every Mac.
const DARWIN: &str = "plain file: ok 0
plain folder: ok 0
allow: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read,readattr,writesecurity,chown []
deny: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C deny write,delete,writeextattr []
deny and allow: ok 2: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C deny write []; ABCDEFAB-CDEF-ABCD-EFAB-CDEF00000014 allow read []
parent: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read,write [file_inherit,directory_inherit]
inherited by a file: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read,write [inherited]
inherited by a folder: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read,write [inherited,file_inherit,directory_inherit]
link: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C deny readattr []
link with none: ok 0
emptied: ok 0
stripped: ok 0
missing: error notFound not found
unsearchable folder: error permission permission denied
searchable again: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C deny write []
devfs: error unsupported not supported by the file system
outside the narrowing: error sandbox permission denied
inside the narrowing: ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read,readattr,writesecurity,chown []
";

/// The fixture program: the ACL of a folder it makes, as one line. Built
/// with `--test-clock-hook`, the runtime reads that answer from the file
/// LSC_TEST_ACL_ANSWER names (runtime/io.lsc, `aclFixture`).
const FIXTURE_PROGRAM: &str = r#"fn main[fs, log]() -> null | IoError:
  made <= fs.makeTempDir("fs-acl-")
  dir = made!
  r <= fs.acl(dir)
  await fs.removeDir(dir)!
  if r is InvalidDataError:
    _ <= log.out(f'invalidData ${r.message}')
  elif r is UnsupportedError:
    _ <= log.out(f'unsupported ${r.message}')
  elif r is IoError:
    _ <= log.out(f'other ${r.message}')
  elif r.length() == 0:
    _ <= log.out("ok 0")
  else:
    mut parts: List<str> = []
    for e in r:
      now parts.push(f'${e.guid} ${e.kind} ${e.rights.join(",")} [${e.flags.join(",")}]')
    _ <= log.out(f'ok ${r.length()}: ${parts.join("; ")}')
  null
"#;

/// `everyone`'s GUID, ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C, as its 16 bytes.
const EVERYONE: [u8; 16] =
    [0xab, 0xcd, 0xef, 0xab, 0xcd, 0xef, 0xab, 0xcd, 0xef, 0xab, 0xcd, 0xef, 0, 0, 0, 0x0c];

/// KAUTH_FILESEC_NOACL, the entry count of a filesec with no ACL.
const NOACL: u32 = 0xffff_ffff;

/// `FIXTURE_PROGRAM`'s line for one `everyone allow read` entry.
const ONE: &str = "ok 1: ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C allow read []";

/// Its line for an answer the runtime cannot read.
const MALFORMED: &str = "invalidData getattrlist gave a malformed ACL";

/// A getattrlist answer as getattrlistat writes it for `aclStatsCall`
/// (runtime/io.lsc, `aclEntries`): its length; the returned groups, the
/// common one ATTR_CMN_EXTENDED_SECURITY; the reference, whose filesec
/// follows it (offset 8) and whose length is the filesec's; then the
/// filesec: KAUTH_FILESEC_MAGIC, the owner's and the group's GUIDs (zero),
/// the ACL's entry count `count` and flags (zero), and `held` entries,
/// each `everyone allow read` (KAUTH_ACE_PERMIT, KAUTH_VNODE_READ_DATA).
/// XNU makes a filesec exactly 44 + 24 * count bytes, 44 for NOACL, so
/// `count` and `held` disagree only in an answer no kernel gives.
fn answer(count: u32, held: usize) -> Vec<u8> {
    let filesec = 44 + 24 * held;
    let mut out = Vec::new();
    out.extend_from_slice(&u32::try_from(32 + filesec).unwrap().to_le_bytes());
    out.extend_from_slice(&0x0040_0000u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&8i32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(filesec).unwrap().to_le_bytes());
    out.extend_from_slice(&0x012c_c16du32.to_le_bytes());
    out.extend_from_slice(&[0u8; 32]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..held {
        out.extend_from_slice(&EVERYONE);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
    }
    out
}

/// `exe`'s output with LSC_TEST_ACL_ANSWER naming a file of `bytes`.
fn read_answer(root: &Path, exe: &Path, name: &str, bytes: &[u8]) -> String {
    let file = root.join(format!("answer-{name}"));
    std::fs::write(&file, bytes).unwrap();
    succeeded(Command::new(exe).env("LSC_TEST_ACL_ANSWER", &file).current_dir(root).output().unwrap())
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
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
        .join("fs-acl")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory.canonicalize().unwrap()
}

fn root_user() -> bool {
    let out = Command::new("id").arg("-u").output().unwrap();
    text(&out.stdout).trim() == "0"
}

#[test]
fn reads_each_case_or_says_why_not() {
    if cfg!(target_os = "macos") && root_user() {
        eprintln!("skipped: root searches a folder of mode 0");
        return;
    }
    let root = scratch("native");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let got = succeeded(invoke(&root, &["run", "main.lsc"]));
    let want = if cfg!(target_os = "macos") { DARWIN } else { OTHER };
    assert_eq!(got, want);
}

#[test]
fn node_is_unsupported() {
    if !node_available() {
        return;
    }
    let root = scratch("node");
    std::fs::write(root.join("main.lsc"), NODE_PROGRAM).unwrap();
    let script = root.join("program.mjs");
    succeeded(invoke(
        &root,
        &["build", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    let got = succeeded(Command::new("node").arg(&script).current_dir(&root).output().unwrap());
    assert_eq!(got, NODE);
}

#[test]
fn the_hidden_call_is_the_modules_alone() {
    let root = scratch("hidden");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  raw <= fs.aclStats(\".\")\n  raw!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    assert!(!out.status.success(), "fs.aclStats is the hidden module's alone");
    std::fs::write(
        root.join("main.lsc"),
        "fn main[fs.read]() -> null | IoError:\n  entries <= fs.acl(\".\", \"x\")\n  entries!\n  null\n",
    )
    .unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("`fs.acl` takes 1 argument"), "{stderr}");
}

#[test]
fn fs_acl_entry_is_a_built_in_name() {
    let root = scratch("name");
    let main = "struct FsAclEntry:\n  who: str\n\nfn main[log]():\n  e = FsAclEntry(who: \"me\")\n  _ <= log.out(e.who)\n";
    std::fs::write(root.join("main.lsc"), main).unwrap();
    let out = invoke(&root, &["check", "main.lsc"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("`FsAclEntry` is a built-in name, so your `struct FsAclEntry` cannot take it"),
        "{stderr}"
    );
    succeeded(invoke(&root, &["fix", "main.lsc"]));
    let fixed = std::fs::read_to_string(root.join("main.lsc")).unwrap();
    assert!(
        fixed.contains("struct MyFsAclEntry:") && fixed.contains("e = MyFsAclEntry(who: \"me\")"),
        "{fixed}"
    );
    succeeded(invoke(&root, &["check", "main.lsc"]));
}

#[test]
fn a_filesec_s_length_is_exactly_what_its_count_makes() {
    let root = scratch("answers");
    std::fs::write(root.join("main.lsc"), FIXTURE_PROGRAM).unwrap();
    let exe = root.join("answers");
    succeeded(invoke(
        &root,
        &["build", "--dev", "--test-clock-hook", "main.lsc", "-o", exe.to_str().unwrap()],
    ));
    let mut past = answer(1, 1);
    past[0..4].copy_from_slice(&4097u32.to_le_bytes());
    let mut cut = answer(0, 0);
    cut.truncate(cut.len() - 4);
    let cases: [(&str, Vec<u8>, &str); 10] = [
        ("one entry", answer(1, 1), ONE),
        ("longer than its count", answer(1, 2), MALFORMED),
        ("shorter than its count", answer(2, 1), MALFORMED),
        ("no entry", answer(0, 0), "ok 0"),
        ("no entry, one held", answer(0, 1), MALFORMED),
        ("NOACL", answer(NOACL, 0), "ok 0"),
        ("NOACL, one held", answer(NOACL, 1), MALFORMED),
        ("a length past the buffer", past, MALFORMED),
        ("a file shorter than its length", cut, MALFORMED),
        ("a file shorter than the fixed part", answer(1, 1)[..3].to_vec(), MALFORMED),
    ];
    let mut failures = Vec::new();
    for (index, (label, bytes, want)) in cases.iter().enumerate() {
        let got = read_answer(&root, &exe, &index.to_string(), bytes);
        if got.trim_end() != *want {
            failures.push(format!("{label}: {got:?}, not {want:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Linux: an answer with no filesec (the returned-attributes bit clear)
    // reads the volume's flag next, which Linux has no call for, ENOSYS.
    // ENOSYS has no shared text, so `aclFailed` names it, where it gave a bare "I/O failed". macOS reads a real flag there.
    if cfg!(target_os = "linux") {
        let mut no_filesec = 32u32.to_le_bytes().to_vec();
        no_filesec.extend_from_slice(&[0u8; 28]);
        let got = read_answer(&root, &exe, "no-filesec", &no_filesec);
        assert_eq!(got.trim_end(), "other I/O failed: function not implemented (ENOSYS)");
    }
}

#[test]
fn a_plain_build_never_reads_the_answer_file() {
    let root = scratch("plain");
    std::fs::write(root.join("main.lsc"), FIXTURE_PROGRAM).unwrap();
    let exe = root.join("plain");
    succeeded(invoke(&root, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]));
    let got = read_answer(&root, &exe, "plain", &answer(1, 1));
    assert_ne!(got.trim_end(), ONE);
    if !cfg!(target_os = "macos") {
        assert_eq!(got, "unsupported fs.acl reads an ACL on macOS only\n");
    }
}

#[test]
fn macos_builds() {
    let root = scratch("macos");
    std::fs::write(root.join("main.lsc"), PROGRAM).unwrap();
    let exe = root.join("main-macos");
    succeeded(invoke(&root, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]));
}
