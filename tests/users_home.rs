//! The runtime's copy of the macOS home rule for an account with no
//! /etc/passwd line and no login session of its own: the one folder under
//! /Users the uid owns that holds a Library folder the uid owns
//! (runtime/darwin.lsc, `usersHome`, which env.homeDir() and the confined
//! start's `accountFolder` take). It runs the shared cases in
//! compiler/lsc2/account_home.test.lsc (`usersHomeCases`), which that file
//! runs against the compiler's copy (cache.lsc, `usersOwnedName` on every
//! case, `ownedUsersHome` on folders made for each), so a change to one
//! copy that the other lacks fails a test, but for the cases with another
//! owner: they need a chown only root may make, and root has an
//! /etc/passwd line, so this file never makes them (that file does, as
//! root). `the_runtime_refuses_another_uids_folder_and_library` tests the
//! runtime's owner checks instead. A runtime whose
//! "/Users" names a folder of this test's (tests/support/patched_runtime.rs)
//! builds a program that prints env.homeDir() with HOME unset; each case
//! is built as folders in that folder in turn, with the login route
//! (`sessionLoginHome`) patched out. The confined
//! start's own route to `usersHome` has a test too. macOS only, and only for a
//! uid with no /etc/passwd line, as each person's account and mac-ci's
//! pr-run are: elsewhere env.homeDir() never reaches the rule.
#![cfg(target_os = "macos")]

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use patched_runtime::{Change, patched_lsc};
use shared_lsc2::HOST_TARGET;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The shared cases' lines, between the two marker comments.
fn cases() -> Vec<String> {
    let source = include_str!("../compiler/lsc2/account_home.test.lsc");
    let start = source.find("// users-home-cases: start").expect("start marker");
    let end = source.find("// users-home-cases: end").expect("end marker");
    source[start..end]
        .lines()
        .skip(1)
        .map(|l| l.trim().trim_end_matches(',').trim_matches('"').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Whether /etc/passwd has a line for `uid`: then env.homeDir() takes
/// that line's home and never reaches the /Users rule.
fn passwd_has(uid: u32) -> bool {
    let text = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .any(|l| l.split(':').nth(2).and_then(|f| f.parse::<u32>().ok()) == Some(uid))
}

/// usersHome's "/Users" table with `path`'s bytes in its place.
fn users_table(path: &Path) -> &'static str {
    let mut bytes: Vec<String> = path.to_str().unwrap().bytes().map(|b| b.to_string()).collect();
    bytes.push("0".to_string());
    Box::leak(format!("rt.table(uint8, [{}])", bytes.join(", ")).into_boxed_str())
}

const PROGRAM: &str = "fn main[env, log]():\n  home = env.homeDir()\n  if home is IoError:\n    print(\"home -\")\n    return\n  print(f'home ${home}')\n";

/// One case's folders, built in the empty `users`; `target` is a folder
/// this uid owns, outside it, for links to name. No case with another
/// owner comes here.
fn build_case(users: &Path, target: &Path, line: &str, field: &str) {
    if field == "-" {
        return;
    }
    for spec in field.split(',') {
        let parts: Vec<&str> = spec.split(':').collect();
        assert_eq!(parts.len(), 5, "folder {spec:?} in {line:?}");
        let folder = users.join(parts[0]);
        match parts[1] {
            "dir" => std::fs::create_dir(&folder).unwrap(),
            "file" => std::fs::write(&folder, "").unwrap(),
            "link" => symlink(target, &folder).unwrap(),
            other => panic!("kind {other:?} in {line:?}"),
        }
        if parts[1] == "dir" {
            let library = folder.join("Library");
            match parts[3] {
                "dir" => std::fs::create_dir(&library).unwrap(),
                "file" => std::fs::write(&library, "").unwrap(),
                "link" => symlink(target, &library).unwrap(),
                "none" => {}
                other => panic!("library kind {other:?} in {line:?}"),
            }
        }
    }
}

/// This process's uid, or None (and why, printed) where /etc/passwd has a
/// line for it: then neither env.homeDir() nor the confined start reaches
/// the /Users rule.
fn uid_without_passwd_line(test: &str) -> Option<u32> {
    let out = Command::new("id").arg("-u").output().expect("id -u");
    let me = String::from_utf8(out.stdout).unwrap().trim().parse::<u32>().unwrap();
    if passwd_has(me) {
        eprintln!(
            "{test}: skipped: /etc/passwd has a line for uid {me}, so the /Users rule is never reached"
        );
        return None;
    }
    Some(me)
}

/// A fresh folder for `name`, by its real path (so O_NOFOLLOW on the
/// patched "/Users" holds).
fn workspace(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("lsc-users-home-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::canonicalize(&base).unwrap()
}

/// `source` built as `dir/main` by a runtime with `changes` made, in
/// `dir`'s own home.
fn build_with(dir: &Path, changes: &[&Change], source: &str) -> PathBuf {
    let compiler = patched_lsc(dir, changes);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let built = Command::new(&compiler)
        .args(["--dev", "--target", HOST_TARGET, "main.lsc", "-o", "main"])
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("build-cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "build: {}", String::from_utf8_lossy(&built.stderr));
    dir.join("main")
}

/// The patch that points usersHome's "/Users" at `users`.
fn users_change(users: &Path) -> Change {
    Change {
        file: "darwin.lsc",
        old: "rt.table(uint8, [47, 85, 115, 101, 114, 115, 0])",
        new: users_table(users),
    }
}

/// env.homeDir()'s login route goes first and would answer for a session
/// that has one: these tests are the /Users route's.
const NO_LOGIN: Change =
    Change { file: "io.lsc", old: "  length = sessionLoginHome(home)\n", new: "  length = 0\n" };

/// `exe`'s line: env.homeDir() with HOME unset.
fn home_line(exe: &Path) -> String {
    let out = Command::new(exe).env_remove("HOME").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Every shared case without another owner through env.homeDir() (the
/// module comment says why those are left out).
#[test]
fn the_runtime_holds_every_shared_case() {
    let Some(me) = uid_without_passwd_line("the_runtime_holds_every_shared_case") else { return };
    let base = workspace("cases");
    let users = base.join("users");
    let exe = build_with(&base, &[&users_change(&users), &NO_LOGIN], PROGRAM);
    let target = base.join("target");
    std::fs::create_dir_all(&target).unwrap();

    let mut ran = 0;
    for line in cases() {
        let fields: Vec<&str> = line.split(" | ").collect();
        assert_eq!(fields.len(), 3, "case line {line:?}");
        if fields[1].contains("other") {
            continue;
        }
        let _ = std::fs::remove_dir_all(&users);
        std::fs::create_dir(&users).unwrap();
        assert_eq!(std::fs::metadata(&users).unwrap().uid(), me);
        build_case(&users, &target, &line, fields[1]);
        let expected = if fields[2] == "-" {
            "home -".to_string()
        } else {
            format!("home {}/{}", users.display(), fields[2])
        };
        assert_eq!(home_line(&exe), expected, "case {:?} ({line})", fields[0]);
        ran += 1;
    }
    let _ = std::fs::remove_dir_all(&base);
    assert!(ran >= 9, "only {ran} cases ran");
}

/// The owner checks, without root: one folder with a Library, both this
/// uid's, is the home; with `usersHome`'s check of the folder, or of its
/// Library, made against another uid (this uid + 1), there is none. So a
/// dropped or wrong uid comparison on either fails here.
#[test]
fn the_runtime_refuses_another_uids_folder_and_library() {
    if uid_without_passwd_line("the_runtime_refuses_another_uids_folder_and_library").is_none() {
        return;
    }
    let base = workspace("owners");
    let users = base.join("users");
    std::fs::create_dir_all(users.join("a/Library")).unwrap();
    let to_users = users_change(&users);
    let folder_other = Change {
        file: "darwin.lsc",
        old: "ownedDirectory(fd, name, uid)",
        new: "ownedDirectory(fd, name, uid.add(1, wrap))",
    };
    let library_other = Change {
        file: "darwin.lsc",
        old: "ownedDirectory(fd, library, uid)",
        new: "ownedDirectory(fd, library, uid.add(1, wrap))",
    };
    let own = build_with(&base.join("own"), &[&to_users, &NO_LOGIN], PROGRAM);
    assert_eq!(home_line(&own), format!("home {}/a", users.display()));
    let folder = build_with(&base.join("folder"), &[&to_users, &NO_LOGIN, &folder_other], PROGRAM);
    assert_eq!(home_line(&folder), "home -", "a folder another uid owns");
    let library = build_with(&base.join("library"), &[&to_users, &NO_LOGIN, &library_other], PROGRAM);
    assert_eq!(home_line(&library), "home -", "a Library another uid owns");
    let _ = std::fs::remove_dir_all(&base);
}

/// The confined start's probe (tests/confined_cache_home.rs's, with
/// `keep_out_starter`): `main <self> <target>` starts itself confined with
/// `child <target>`, which writes the target and says `refused`, `wrote`
/// or `other: ` and why; a start that fails says `start failed: ` and why.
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
  mut grants = proc.grantsOf([\"fs.write\", \"args\", \"log\"], best_effort: false)!
  now grants.keep_out_starter = true
  started <= proc.start(first, args: [\"child\", target], terminal: true, confine: grants)
  if started is IoError:
    _ <= log.out(\"start failed: \" + started.message)
  else:
    _ <= started.wait()
  null
";

/// The confined start's /Users route (runtime/sandbox.lsc, `accountFolder`,
/// with its login-name route patched out and "/Users" pointed at a folder
/// of this test's): with no folder there, a start with `keep_out_starter`
/// fails for want of the account's folder; with one folder and its
/// Library, both this uid's, it does not fail for that. Outside a
/// sandbox, where macOS lets the start apply its profile, the child's
/// write into that folder's `.cache/lsc` is refused and one beside it is
/// not. Inside mac-ci's run.sb, macOS refuses a second profile, so the
/// start fails for that instead, after the account's folder was found.
#[test]
fn the_confined_start_takes_the_users_route() {
    if uid_without_passwd_line("the_confined_start_takes_the_users_route").is_none() {
        return;
    }
    let base = workspace("confine");
    let users = base.join("users");
    std::fs::create_dir_all(&users).unwrap();
    let no_login_name =
        Change { file: "sandbox.lsc", old: "  named = loginFolder(room)\n", new: "  named = 0\n" };
    let probe = build_with(&base, &[&users_change(&users), &no_login_name], PROBE);
    for folder in ["xdg", "env-home", "work"] {
        std::fs::create_dir_all(base.join(folder)).unwrap();
    }
    let run = |target: &Path| {
        let out = Command::new(&probe)
            .arg(&probe)
            .arg(target)
            .current_dir(&base)
            .env("XDG_CACHE_HOME", base.join("xdg"))
            .env("HOME", base.join("env-home"))
            .output()
            .unwrap();
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    let no_account = "has no line with an absolute home for this uid";

    let planted = users.join("a/.cache/lsc/planted");
    let said = run(&planted);
    assert!(said.contains("start failed") && said.contains(no_account), "no folder: {said}");

    std::fs::create_dir_all(users.join("a/Library")).unwrap();
    std::fs::create_dir_all(users.join("a/.cache/lsc")).unwrap();
    let said = run(&planted);
    assert!(!said.contains(no_account), "one folder: {said}");
    if std::env::var_os("MAC_CI_SANDBOX").is_some() {
        eprintln!("the_confined_start_takes_the_users_route: inside mac-ci's run.sb: {said}");
    } else if said.starts_with("start failed") {
        panic!("one folder, outside a sandbox: {said}");
    } else {
        assert_eq!(said, "refused\n", "the account's folder");
        assert!(!planted.exists());
        let beside = base.join("work/planted");
        assert_eq!(run(&beside), "wrote\n", "beside it");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// `accountCacheFile` in runtime/sandbox.lsc as `lsc fmt` writes it
/// (tests/confined_cache_home.rs has the same), which the patch replaces.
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

/// The confined start's last route on macOS, the folder root's
/// /etc/lsc/account-cache names for the uid (runtime/sandbox.lsc,
/// `accountFolder` then `accountCacheFileFolder`), with the login-name route patched out,
/// "/Users" pointed at an empty folder of this test's and the file at a
/// fixture of its own: with no line for the uid, a start with
/// `keep_out_starter` fails for want of the account's folder; with a line
/// naming `cache`, it does not fail for that. Outside a sandbox the
/// child's write into `cache/lsc` is refused and one beside it is not;
/// inside mac-ci's run.sb macOS refuses a second profile, so the start
/// fails for that instead, after the folder was found.
#[test]
fn the_confined_start_takes_the_account_cache_files_folder() {
    let Some(me) = uid_without_passwd_line("the_confined_start_takes_the_account_cache_files_folder") else {
        return;
    };
    let base = workspace("listed");
    let users = base.join("users");
    std::fs::create_dir_all(&users).unwrap();
    let listed = base.join("account-cache");
    std::fs::write(&listed, format!("{} /elsewhere\n", me.wrapping_add(1))).unwrap();
    let mut bytes: Vec<String> = listed.to_str().unwrap().bytes().map(|b| b.to_string()).collect();
    bytes.push("0".to_string());
    let listed_fn = format!("fn accountCacheFile() -> Addr:\n  rt.table(uint8, [{}])\n", bytes.join(", "));
    let listed_change = Change {
        file: "sandbox.lsc",
        old: account_cache_file_old(),
        new: Box::leak(listed_fn.into_boxed_str()),
    };
    let no_login_name =
        Change { file: "sandbox.lsc", old: "  named = loginFolder(room)\n", new: "  named = 0\n" };
    let probe = build_with(&base, &[&users_change(&users), &no_login_name, &listed_change], PROBE);
    for folder in ["xdg", "env-home", "work", "cache/lsc"] {
        std::fs::create_dir_all(base.join(folder)).unwrap();
    }
    let run = |target: &Path| {
        let out = Command::new(&probe)
            .arg(&probe)
            .arg(target)
            .current_dir(&base)
            .env("XDG_CACHE_HOME", base.join("xdg"))
            .env("HOME", base.join("env-home"))
            .output()
            .unwrap();
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    let no_account = "has no line with an absolute home for this uid";

    let planted = base.join("cache/lsc/planted");
    let said = run(&planted);
    assert!(said.contains("start failed") && said.contains(no_account), "no line: {said}");

    std::fs::write(&listed, format!("{me} {}\n", base.join("cache").display())).unwrap();
    let said = run(&planted);
    assert!(!said.contains(no_account), "a line: {said}");
    if std::env::var_os("MAC_CI_SANDBOX").is_some() {
        eprintln!("the_confined_start_takes_the_account_cache_files_folder: inside mac-ci's run.sb: {said}");
    } else if said.starts_with("start failed") {
        panic!("a line, outside a sandbox: {said}");
    } else {
        assert_eq!(said, "refused\n", "the listed folder's lsc");
        assert!(!planted.exists());
        assert_eq!(run(&base.join("work/planted")), "wrote\n", "beside it");
    }
    let _ = std::fs::remove_dir_all(&base);
}
