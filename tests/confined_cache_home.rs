//! A confined start with `keep_out_starter`, as `lsc run --os-sandbox`
//! makes it, leaves the account's own lsc folder, `<home>/.cache/lsc`
//! with `<home>` from the accounts file, out of the child's writes,
//! whatever `XDG_CACHE_HOME` or `HOME` say (runtime/sandbox.lsc,
//! `accountCacheFolder`). That is where a confined `lsc run` keeps
//! its builds, kept programs and grants files (compiler/lsc2/cache.lsc,
//! `accountCacheHomeDir`), so a confined run whose environment names
//! another cache home can't write another confined run's kept programs.
//! The probe is built with a patched runtime whose accounts file
//! (`accountsFile`) is a fixture here, mapping this process's uid to a
//! temporary home, so nothing writes the CI account's own `~/.cache`.
//! lsc2's own choice of folder is tested as a function, with the
//! fixture's text (compiler/lsc2/account_home.test.lsc): a patched
//! runtime reaches only programs the stage-1 compiler builds, not lsc2.
//! Linux only, where the kernel has Landlock: elsewhere each test says
//! why it ran nothing.
#![cfg(target_os = "linux")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use patched_runtime::{Change, patched_lsc};
use shared_lsc2::HOST_TARGET;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The accounts file's function in runtime/sandbox.lsc, which the patch
/// replaces.
const ACCOUNTS_FILE: &str = "fn accountsFile() -> Addr:\n  // \"/etc/passwd\", NUL-ended.\n  rt.table(uint8, [47, 101, 116, 99, 47, 112, 97, 115, 115, 119, 100, 0])\n";

/// Started with its own build path and a target, this program starts
/// itself confined to `fs.write`, `args` and `log`, with
/// `keep_out_starter` unless its third argument is `plain`, and
/// arguments `child` and the target, or, where a fourth argument names a
/// folder, `child-make`, the target and that folder, and the child first
/// makes that folder and those on the way to it, saying `refused` or
/// `other: ` and the error where that fails; the child
/// writes the target and says `refused` (a `PermissionError`), `wrote`
/// or `other: ` and the error. Where the start fails, it says whether
/// the error is an `OtherIoError`, and its message. The grant set is
/// tests/os_sandbox.rs's `LAUNCHER`'s with `^fs.write,args,log`.
const PROBE: &str = "fn attempt[fs.write, log](path: str) -> null:
  wrote <= fs.writeText(path, \"planted\")
  if wrote is PermissionError:
    _ <= log.out(\"refused\")
  elif wrote is IoError:
    _ <= log.out(\"other: \" + wrote.message)
  else:
    _ <= log.out(\"wrote\")
  null

fn main[proc, args, fs.write, stdio, log]() -> null | IoError:
  words = args.list()
  first = words.get(0) ?: \"\"
  target = words.get(1) ?: \"\"
  if first == \"child\":
    await attempt(target)
    return null
  if first == \"child-make\":
    made <= fs.makeDirs(words.get(2) ?: \"\")
    if made is PermissionError:
      _ <= log.out(\"refused\")
    elif made is IoError:
      _ <= log.out(\"other: \" + made.message)
    else:
      await attempt(target)
    return null
  mut grants = proc.grantsOf([\"fs.write\", \"args\", \"log\"], best_effort: false)!
  now grants.keep_out_starter = (words.get(2) ?: \"\") != \"plain\"
  folder = words.get(3) ?: \"\"
  child_args = if folder != \"\": [\"child-make\", target, folder] else: [\"child\", target]
  started <= proc.start(first, args: child_args, terminal: true, confine: grants)
  if started is IoError:
    _ <= log.out(f'other ${started is OtherIoError}')
    _ <= log.out(started.message)
  else:
    _ <= started.wait()
  null
";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A new, empty workspace for case `name`.
fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("confined-cache-home").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether this test runs in CI, where a kernel that can't hold the
/// rules fails the test rather than skip it (tests/os_sandbox.rs,
/// `in_ci`).
fn in_ci() -> bool {
    ["CI", "LSC_CI_RUN", "LSC_CI_SLICE"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

unsafe extern "C" {
    fn syscall(number: std::ffi::c_long, ...) -> std::ffi::c_long;
}

/// Whether the kernel has Landlock (landlock_create_ruleset, 444 on
/// x86_64 and arm64, asked for its version); else says why the test ran
/// nothing, or fails it in CI.
fn landlock_here(test: &str) -> bool {
    // SAFETY: the version query reads no memory (a null attribute of size
    // 0) and creates nothing.
    let version = unsafe { syscall(444, std::ptr::null::<u8>(), 0usize, 1u32) };
    if version > 0 {
        return true;
    }
    if in_ci() {
        panic!("{test}: this CI host's kernel has no Landlock");
    }
    eprintln!("{test}: skipped: no Landlock");
    false
}

/// This process's real uid, from /proc/self/status, as getuid(2) gives
/// it to the probe's runtime.
fn real_uid() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("Uid:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// `accountsFile` returning `path`, NUL-ended, for a `Change`'s
/// replacement.
fn accounts_file_text(path: &Path) -> &'static str {
    let mut bytes: Vec<String> = path.to_str().unwrap().bytes().map(|b| b.to_string()).collect();
    bytes.push("0".to_string());
    let function = format!("fn accountsFile() -> Addr:\n  rt.table(uint8, [{}])\n", bytes.join(", "));
    Box::leak(function.into_boxed_str())
}

/// `PROBE` built by `compiler` as `bin/probe` in `dir`, so the starter's
/// folder, which `keep_out_starter` leaves out too, is `bin/`.
fn build_probe(dir: &Path, compiler: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("main.lsc"), PROBE).unwrap();
    let built = Command::new(compiler)
        .args(["--dev", "--target", HOST_TARGET, "main.lsc", "-o", "probe"])
        .current_dir(&bin)
        .env("XDG_CACHE_HOME", dir.join("build-cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    bin.join("probe")
}

/// `probe` run in `dir` with `target`, with `keep_out_starter` where
/// `starter` holds, under an `XDG_CACHE_HOME` of `xdg` and a `HOME` of
/// its own: its output and its errors.
fn probe_in(dir: &Path, probe: &Path, target: &Path, starter: bool, xdg: &Path) -> String {
    let out = Command::new(probe)
        .arg(probe)
        .arg(target)
        .arg(if starter { "starter" } else { "plain" })
        .current_dir(dir)
        .env("XDG_CACHE_HOME", xdg)
        .env("HOME", dir.join("env-home"))
        .output()
        .unwrap();
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

/// `probe_in` with `keep_out_starter` and an `XDG_CACHE_HOME` that names
/// a folder of its own, `dir/xdg`.
fn probe_with(dir: &Path, probe: &Path, target: &Path) -> String {
    probe_in(dir, probe, target, true, &dir.join("xdg"))
}

/// A workspace for case `name` with a passwd fixture, `dir/passwd`, that
/// gives this process's uid the home `dir/account-home`, whose
/// `.cache/lsc/run` is made, and the probe built by a runtime that reads
/// that fixture: the workspace, the fixture, the home and the probe.
fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = workspace(name);
    let passwd = dir.join("passwd");
    let home = dir.join("account-home");
    for folder in [home.join(".cache/lsc/run"), dir.join("xdg/lsc"), dir.join("env-home"), dir.join("work")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    write_account_line(&passwd, &home);
    let compiler = patched_lsc(
        &dir,
        &[&Change { file: "sandbox.lsc", old: ACCOUNTS_FILE, new: accounts_file_text(&passwd) }],
    );
    let probe = build_probe(&dir, &compiler);
    (dir, passwd, home, probe)
}

/// The fixture `passwd` with a line giving this process's uid `home`.
fn write_account_line(passwd: &Path, home: &Path) {
    let uid = real_uid();
    // This uid's line first, so a run as root takes it too.
    let lines = format!("probe:x:{uid}:{uid}::{}:/bin/sh\nroot:x:0:0:root:/root:/bin/sh\n", home.display());
    std::fs::write(passwd, lines).unwrap();
}

/// The fixture `passwd` with no line for this process's uid.
fn write_no_line(passwd: &Path) {
    let other = real_uid().wrapping_add(1);
    std::fs::write(passwd, format!("other:x:{other}:{other}::/nowhere:/bin/sh\n")).unwrap();
}

/// The child's write into the account's lsc folder, `<fixture home>/
/// .cache/lsc/run/`, is refused, though `XDG_CACHE_HOME` and `HOME` name
/// other folders. On main, before this folder was left out, the same
/// write succeeded: only the env-named folder was. The env-named folder
/// stays left out, and the child still writes beside both. With the
/// fixture giving this uid no line, the start fails, naming the accounts
/// file, and the child never runs.
#[test]
fn a_confined_start_leaves_out_the_accounts_own_lsc_folder() {
    if !landlock_here("a_confined_start_leaves_out_the_accounts_own_lsc_folder") {
        return;
    }
    let (dir, passwd, home, probe) = fixture("account");

    let planted = home.join(".cache/lsc/run/planted");
    assert_eq!(probe_with(&dir, &probe, &planted), "refused\n");
    assert!(!planted.exists());
    let env_named = dir.join("xdg/lsc/planted");
    assert_eq!(probe_with(&dir, &probe, &env_named), "refused\n");
    assert!(!env_named.exists());
    let beside = dir.join("work/planted");
    assert_eq!(probe_with(&dir, &probe, &beside), "wrote\n");
    assert!(beside.exists());

    // No line for this uid: the start fails rather than run the child with
    // the folder in reach.
    write_no_line(&passwd);
    let said = probe_with(&dir, &probe, &planted);
    assert!(said.starts_with("other true\n"), "{said}");
    assert!(
        said.contains(
            "confine: the accounts file (/etc/passwd) has no line with an absolute home for this uid"
        ),
        "{said}"
    );
    assert!(!said.contains("refused") && !said.contains("wrote"), "the child ran: {said}");
    assert!(!planted.exists());
}

/// A confined start without `keep_out_starter` leaves the account's lsc
/// folder out too, where the accounts file names a home (runtime/sandbox.lsc, `sandboxBeside`). Where it
/// names none, such a start goes on without that folder: the child runs,
/// and its write there succeeds. Only a start with `keep_out_starter`,
/// whose `lsc run` keeps its state there, fails then.
#[test]
fn a_start_without_keep_out_starter_leaves_the_folder_out_where_passwd_names_a_home() {
    if !landlock_here("a_start_without_keep_out_starter_leaves_the_folder_out_where_passwd_names_a_home") {
        return;
    }
    let (dir, passwd, home, probe) = fixture("plain");
    let planted = home.join(".cache/lsc/run/planted");
    let xdg = dir.join("xdg");
    assert_eq!(probe_in(&dir, &probe, &planted, false, &xdg), "refused\n");
    assert!(!planted.exists());

    write_no_line(&passwd);
    assert_eq!(probe_in(&dir, &probe, &planted, false, &xdg), "wrote\n");
    assert!(planted.exists());
}

/// Where `XDG_CACHE_HOME` is the account's own `<home>/.cache`, the folder
/// the environment names is the account's: it is left out once, and the
/// start goes on as before (runtime/sandbox.lsc, `sandboxBeside`). A
/// write in `.cache/lsc/run` is refused; beside it, an existing file in
/// `.cache` and a new file in another folder there are written. A new
/// entry directly in `.cache`, a folder on the way, is refused, as before.
#[test]
fn an_xdg_cache_home_that_is_the_accounts_own_is_left_out_once() {
    if !landlock_here("an_xdg_cache_home_that_is_the_accounts_own_is_left_out_once") {
        return;
    }
    let (dir, _passwd, home, probe) = fixture("same");
    let cache = home.join(".cache");
    std::fs::create_dir_all(cache.join("other")).unwrap();
    std::fs::write(cache.join("existing"), "kept").unwrap();
    let planted = cache.join("lsc/run/planted");
    assert_eq!(probe_in(&dir, &probe, &planted, true, &cache), "refused\n");
    assert!(!planted.exists());
    assert_eq!(probe_in(&dir, &probe, &cache.join("existing"), true, &cache), "wrote\n");
    assert_eq!(std::fs::read_to_string(cache.join("existing")).unwrap(), "planted");
    let beside = cache.join("other/planted");
    assert_eq!(probe_in(&dir, &probe, &beside, true, &cache), "wrote\n");
    assert!(beside.exists());
    let new_entry = cache.join("planted");
    assert_eq!(probe_in(&dir, &probe, &new_entry, true, &cache), "refused\n");
    assert!(!new_entry.exists());
}

/// `accountCacheFile` in runtime/sandbox.lsc as `lsc fmt` writes it,
/// which the patch replaces.
fn account_cache_file_old() -> &'static str {
    let mut text = String::from(
        "fn accountCacheFile() -> Addr:\n  // \"/etc/lsc/account-cache\", NUL-ended.\n  rt.table(\n    uint8,\n    [\n",
    );
    for b in "/etc/lsc/account-cache".bytes().chain(std::iter::once(0u8)) {
        text.push_str(&format!("      {b}\n"));
    }
    text.push_str("    ]\n  )\n");
    Box::leak(text.into_boxed_str())
}

/// `accountCacheFile` returning `path`, NUL-ended.
fn account_cache_file_text(path: &Path) -> &'static str {
    let mut bytes: Vec<String> = path.to_str().unwrap().bytes().map(|b| b.to_string()).collect();
    bytes.push("0".to_string());
    let function = format!("fn accountCacheFile() -> Addr:\n  rt.table(uint8, [{}])\n", bytes.join(", "));
    Box::leak(function.into_boxed_str())
}

/// A workspace whose passwd fixture has no line for this process's uid and
/// whose account-cache fixture, `dir/account-cache`, gives it the cache
/// home `dir/cache-home` (an
/// account with no home, such as a Mac CI's `pr-run`), with
/// `cache-home/lsc/run` made, and the probe built by a runtime that reads
/// both fixtures: the workspace, the account-cache fixture, the cache home
/// and the probe.
fn cache_file_fixture(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = workspace(name);
    let passwd = dir.join("passwd");
    let listed = dir.join("account-cache");
    let cache_home = dir.join("cache-home");
    for folder in [cache_home.join("lsc/run"), dir.join("xdg/lsc"), dir.join("env-home"), dir.join("work")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    write_no_line(&passwd);
    let uid = real_uid();
    std::fs::write(
        &listed,
        format!("# runner\n{} /elsewhere\n{uid} {}\n", uid.wrapping_add(1), cache_home.display()),
    )
    .unwrap();
    let compiler = patched_lsc(
        &dir,
        &[
            &Change { file: "sandbox.lsc", old: ACCOUNTS_FILE, new: accounts_file_text(&passwd) },
            &Change {
                file: "sandbox.lsc",
                old: account_cache_file_old(),
                new: account_cache_file_text(&listed),
            },
        ],
    );
    let probe = build_probe(&dir, &compiler);
    (dir, listed, cache_home, probe)
}

/// For an account the accounts file gives no home, a confined start leaves
/// out `<folder>/lsc`, the folder the account-cache file names for its uid
/// (runtime/sandbox.lsc, `accountCacheFileFolder`), where a confined `lsc
/// run` keeps its state (compiler/lsc2/cache.lsc, `accountCacheFileHome`):
/// the child's write there is refused, with `keep_out_starter` and
/// without, and the start goes on; beside it the child writes. With no
/// line for the uid in either file, a start with `keep_out_starter` fails
/// as before.
#[test]
fn the_account_cache_files_folder_is_left_out_for_an_account_with_no_home() {
    if !landlock_here("the_account_cache_files_folder_is_left_out_for_an_account_with_no_home") {
        return;
    }
    let (dir, listed, cache_home, probe) = cache_file_fixture("listed");
    let planted = cache_home.join("lsc/run/planted");
    assert_eq!(probe_with(&dir, &probe, &planted), "refused\n");
    assert!(!planted.exists());
    assert_eq!(probe_in(&dir, &probe, &planted, false, &dir.join("xdg")), "refused\n");
    assert!(!planted.exists());
    let beside = dir.join("work/planted");
    assert_eq!(probe_with(&dir, &probe, &beside), "wrote\n");
    assert!(beside.exists());

    // A file with no line for this uid: the start fails rather than run the
    // child with the folder in reach.
    std::fs::write(&listed, format!("{} /elsewhere\n", real_uid().wrapping_add(1))).unwrap();
    let said = probe_with(&dir, &probe, &planted);
    assert!(said.starts_with("other true\n"), "{said}");
    assert!(said.contains("/etc/lsc/account-cache"), "{said}");
    assert!(!said.contains("refused") && !said.contains("wrote"), "the child ran: {said}");
    assert!(!planted.exists());
}

/// `probe` with `keep_out_starter`, whose child first makes the folders
/// on the way to `target` (`child-make`), then writes it.
fn probe_making(dir: &Path, probe: &Path, target: &Path) -> String {
    let out = Command::new(probe)
        .arg(probe)
        .arg(target)
        .arg("starter")
        .arg(target.parent().unwrap())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("xdg"))
        .env("HOME", dir.join("env-home"))
        .output()
        .unwrap();
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

/// Where the account's lsc folder does not exist yet when a confined start
/// applies its keep-out, the child can't make it, or anything on the way
/// to it, and plant entries there for the next confined `lsc run`
/// (a follow-up of Nov 27): with
/// `<home>/.cache/lsc` missing, and with `<home>/.cache` missing too; and
/// with the account-cache file's `<folder>/lsc` missing. A folder beside
/// them is still made and written.
#[test]
fn a_missing_account_lsc_folder_cant_be_made_by_the_child() {
    if !landlock_here("a_missing_account_lsc_folder_cant_be_made_by_the_child") {
        return;
    }
    let (dir, _passwd, home, probe) = fixture("missing");
    std::fs::remove_dir_all(home.join(".cache/lsc")).unwrap();
    let planted = home.join(".cache/lsc/run/planted");
    assert_eq!(probe_making(&dir, &probe, &planted), "refused\n", "lsc missing");
    assert!(!home.join(".cache/lsc").exists());
    std::fs::remove_dir_all(home.join(".cache")).unwrap();
    assert_eq!(probe_making(&dir, &probe, &planted), "refused\n", ".cache missing");
    assert!(!home.join(".cache").exists());
    let beside = dir.join("work/new/planted");
    assert_eq!(probe_making(&dir, &probe, &beside), "wrote\n", "beside");

    let (dir2, _listed, cache_home, probe2) = cache_file_fixture("missing-listed");
    std::fs::remove_dir_all(cache_home.join("lsc")).unwrap();
    let planted2 = cache_home.join("lsc/run/planted");
    assert_eq!(probe_making(&dir2, &probe2, &planted2), "refused\n", "<folder>/lsc missing");
    assert!(!cache_home.join("lsc").exists());
    // The same run's control: a folder beside it is made and written.
    let beside2 = dir2.join("work/new/planted");
    assert_eq!(probe_making(&dir2, &probe2, &beside2), "wrote\n", "beside, the account-cache case");
}
