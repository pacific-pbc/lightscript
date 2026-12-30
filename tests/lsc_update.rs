//! `lsc update` (docs/update.md) against
//! a fake forge and a fake asset host on 127.0.0.1, with a temporary install
//! root. The releases are fake lsc binaries, built from
//! tests/lsc_update/fake_lsc.lsc: each prints `lsc <its commit>` for
//! `--version` and `ok` for `run`. One test installs the real lsc under
//! test (`lsc_test_compiler::path()`), and runs it from a fresh folder
//! outside the checkout. The fake forge and its helpers are in
//! tests/lsc_update/forge.rs, which tests/lsc_pin_upgrade.rs shares.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

#[path = "lsc_update/forge.rs"]
mod forge;
use forge::*;

/// The lsc these tests run (forge.rs, `tool`): the lsc under test here
/// (tests/support/lsc_test_compiler.rs). Unused
/// where tests/compiler_lsc_update.rs includes this file, which names lsc-bound.
#[allow(dead_code)]
fn lsc_under_test() -> PathBuf {
    PathBuf::from(lsc_test_compiler::path())
}

/// The release keys lsc carries, in compiler/lsc/release-keys's order: each
/// one's name, public key, and fingerprint as `ssh-keygen -l` prints it.
/// They are AWS KMS keys whose private halves never leave KMS: the
/// release bot's, the recovery key, then the release bot's key for public
/// releases. tests/compiler_lsc_update.rs
/// holds compiler/lsc/release-keys and lsc's copy to them.
pub(crate) const RELEASE_KEYS: [(&str, &str, &str); 3] = [
    (
        "lsc-release-20261111",
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIKfJ8aodSmbyP12iLRxuZkMCCu3Vl8TEIphLqVMh+5N7",
        "SHA256:bG9rAT+aqZTFxRFOtg76GHYLTWNiGzNxOo+TRmGwLKE",
    ),
    (
        "lsc-release-recovery-20261111",
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFbRS9rgY/pkIKnGkAR0NMiWmbDi82h/lVTXgXMHNGSr",
        "SHA256:MHnW24wqtEMPl6j7N9I1C0SDL4ghpWGmC8MLYgTBIcY",
    ),
    (
        "lsc-release-oss-20261128",
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIF0Gh2fHZfgX9So8wAXuOwVkvPA8ZzeDo4ou4iuKF1FP",
        "SHA256:vKbipdpHp1bjgXdLjST5A+8sOp8PKpdE/3jxVLXSLwc",
    ),
];

#[test]
fn check_and_dry_run_read_the_manifest_and_install_nothing() {
    let setup = Setup::new("check");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let check = succeeded(&setup.run(&["--check"]));
    for line in [
        format!("main at {MAIN}"),
        "release: lsc-a1a1a1a1 (promoted), on main".to_string(),
        format!("target {TARGET}: available, lsc-{TARGET}, {} bytes, sha256 {}", a.bytes, a.sha256),
        "target riscv64gc-unknown-linux-gnu: unavailable: no build host".to_string(),
        format!("this machine: {TARGET}"),
        "needs clang: 16 or later, for build and run".to_string(),
        "provenance source: https://forge.example.com/owner/lightscript/commit/".to_string(),
        "its line for".to_string(),
        format!("lsc update installs {A}"),
    ] {
        assert!(check.contains(&line), "--check lacks `{line}`:\n{check}");
    }
    assert_eq!(setup.asset_downloads(), 0, "--check downloaded the asset");
    assert!(!setup.root.exists(), "--check wrote the install root");

    let dry = succeeded(&setup.run(&["--dry-run"]));
    assert!(dry.contains("passed every check") && dry.contains("nothing was installed"), "{dry}");
    assert_eq!(setup.asset_downloads(), 1);
    assert!(!setup.root.exists(), "--dry-run wrote the install root");

    // The forge got the token on every request; the asset host, another
    // origin, never did.
    let header = format!("token {TOKEN}");
    assert!(setup.forge.authorizations().iter().all(|auth| auth.as_deref() == Some(header.as_str())));
    assert!(setup.assets.authorizations().iter().all(Option::is_none), "the asset host got the token");

    // Every read is at main's one commit.
    let seen = setup.forge.seen();
    assert!(
        seen.iter().filter(|t| t.contains("/raw/")).all(|t| t.ends_with(&format!("?ref={MAIN}"))),
        "{seen:?}"
    );

    // --version names a release that is not promoted.
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&a));
    let named = succeeded(&setup.run(&["--check", "--version", "lsc-b2b2b2b2"]));
    assert!(named.contains("release: lsc-b2b2b2b2 (named by --version)"), "{named}");
    let refused = failed(&setup.run(&["--check", "--version", "b2b2b2b2ffff"]));
    assert!(refused.contains("is commit b2b2b2b2"), "{refused}");
}

#[test]
fn first_install_then_upgrade_then_rollback() {
    let setup = Setup::new("install");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let first = succeeded(&setup.run(&[]));
    assert!(first.contains(&format!("installed lsc {A} (lsc-a1a1a1a1)")), "{first}");
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.previous(), None);
    assert_eq!(std::fs::read_link(setup.root.join("bin/lsc")).unwrap(), Path::new("../current/lsc"));
    let version_dir = setup.root.join("versions").join(A);
    assert_eq!(std::fs::metadata(version_dir.join("lsc")).unwrap().mode() & 0o777, 0o555);
    assert_eq!(std::fs::metadata(version_dir.join("manifest.json")).unwrap().mode() & 0o777, 0o444);
    assert_eq!(
        std::fs::read_to_string(version_dir.join("manifest.json")).unwrap(),
        a.manifest(&setup.assets)
    );
    assert_eq!(file_sha256(&version_dir.join("lsc")), a.sha256);
    assert_eq!(setup.entry_version(), format!("lsc {A}"));
    assert_eq!(setup.staging(), 0);

    // Again: current already, and no download.
    let again = succeeded(&setup.run(&[]));
    assert!(again.contains("is current already"), "{again}");
    assert_eq!(setup.asset_downloads(), 1);

    // The upgrade.
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    assert!(succeeded(&setup.run(&["--check"])).contains(&format!("update available: {A} -> {B}")));
    let upgrade = succeeded(&setup.run(&[]));
    assert!(upgrade.contains(&format!("previous: {A}")), "{upgrade}");
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));
    assert_eq!(setup.entry_version(), format!("lsc {B}"));
    assert!(succeeded(&setup.run(&["--check"])).contains(&format!("up to date: {B} is current")));

    // Rollback, and a second rollback undoes the first. Neither reads the
    // network.
    let requests = setup.forge.seen().len();
    let back = succeeded(&setup.run(&["--rollback"]));
    assert!(back.contains(&format!("rolled back to lsc {A}")), "{back}");
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(A), Some(B)));
    assert_eq!(setup.entry_version(), format!("lsc {A}"));
    succeeded(&setup.run(&["--rollback"]));
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));
    assert_eq!(setup.forge.seen().len(), requests, "--rollback read the forge");

    // --version installs an older release, from its kept folder.
    let downloads = setup.asset_downloads();
    succeeded(&setup.run(&["--version", A]));
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(A), Some(B)));
    assert_eq!(setup.asset_downloads(), downloads, "a kept version was downloaded again");
    assert_eq!(setup.versions(), [A, B]);

    // A previous binary that changed since its install is refused. The
    // switch check ran it a moment ago, so it changes by a rename over it
    // (forge.rs, `replace_file`): one byte more, mode 0755.
    let previous = setup.root.join("versions").join(B).join("lsc");
    std::fs::set_permissions(&previous, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut changed = std::fs::read(&previous).unwrap();
    changed.push(b'x');
    replace_file(&previous, &changed);
    let refused = failed(&setup.run(&["--rollback"]));
    assert!(refused.contains("does not roll back to it"), "{refused}");
    assert_eq!(setup.current().as_deref(), Some(A));
    let log = std::fs::read_to_string(setup.root.join("update.log")).unwrap();
    assert!(log.lines().last().unwrap().contains("rollback failed"), "{log}");

    // An install that finds that kept folder refuses it too, before any
    // switch: a kept binary is checked against the release's sha256.
    let refused = failed(&setup.run(&["--version", B]));
    assert!(refused.contains("holds an lsc whose sha256 is"), "{refused}");
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(A), Some(B)));
}

/// Runs setup's `lsc update <args>` through `/bin/sh` after setting the
/// requested umask, preserving its environment and working directory.
fn run_under_umask(setup: &Setup, mask: u32, args: &[&str]) -> std::process::Output {
    let inner = setup.command(args);
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg("umask \"$1\" && shift && exec \"$@\"")
        .arg("sh")
        .arg(format!("{mask:03o}"))
        .arg(inner.get_program())
        .args(inner.get_args())
        .current_dir(&setup.work)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in inner.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    finish(command.spawn().unwrap())
}

/// lsc update reads the umask it runs under (compiler/lscinstall/layout.lsc,
/// `umask`) and makes its folders and files by it: under 027 and 077 the
/// root, versions/, staging/ and bin/ are 0755 less the mask, the manifest
/// 0444 less it and update.log 0644 less it. A umask read as 0 would make
/// them 0755, 0444 and 0644 whatever the mask, which this refuses.
#[test]
fn files_and_folders_are_made_under_the_umask_lsc_runs_under() {
    for mask in [0o027u32, 0o077] {
        let setup = Setup::new(&format!("umask-{mask:03o}"));
        let a = Release::fake(A);
        setup.publish(&[&a], Some(&a));
        let first = succeeded(&run_under_umask(&setup, mask, &[]));
        assert!(first.contains(&format!("installed lsc {A} (lsc-a1a1a1a1)")), "{first}");
        let mode = |path: &Path| std::fs::symlink_metadata(path).unwrap().mode() & 0o777;
        let dirs = [
            setup.root.clone(),
            setup.root.join("versions"),
            setup.root.join("staging"),
            setup.root.join("bin"),
        ];
        for dir in dirs {
            assert_eq!(mode(&dir), 0o755 & !mask, "{} under umask {mask:03o}", dir.display());
        }
        let version_dir = setup.root.join("versions").join(A);
        assert_eq!(mode(&version_dir.join("lsc")), 0o555, "the binary under umask {mask:03o}");
        let manifest = mode(&version_dir.join("manifest.json"));
        assert_eq!(manifest, 0o444 & !mask, "the manifest under umask {mask:03o}");
        let log = mode(&setup.root.join("update.log"));
        assert_eq!(log, 0o644 & !mask, "update.log under umask {mask:03o}");
    }
}

/// What `command` printed, tried again for up to about 2 s while its
/// just-written program is busy (ETXTBSY); a program still busy then, or
/// any other error, stops the test naming it.
fn run_just_written(command: &mut Command) -> std::process::Output {
    for _ in 0..100 {
        match command.output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            Err(error) => panic!("{:?}: {error}", command.get_program()),
            Ok(output) => return output,
        }
    }
    panic!("{:?} stayed busy (ETXTBSY) for 2 s", command.get_program());
}

/// A binary that has just run can be changed at once, as the tests here
/// change a kept binary that a check of lsc update ran a moment before
/// (forge issue 5243). On Linux 6.17 and later, a program that starts
/// threads, as the fake lsc does whichever compiler builds it (forge.rs,
/// `fake_lsc`), has a private futex hash. Each resize of the hash holds a
/// reference to the program's memory, which an RCU callback drops later
/// with `mmput_async`. So the binary can still be denied for writing after
/// its parent has reaped it, and an open of it for writing fails with "Text
/// file busy" (ETXTBSY): for a few ms on an idle host, and under load past
/// the next lsc run. `replace_file` renames a new file over it instead.
/// With an in-place append in its place, this test fails only on such a
/// kernel, such as a CI host's 7.0; on an older one, such as the build hosts'
/// 6.8, it passes either way.
#[test]
fn a_binary_that_just_ran_can_be_changed_at_once() {
    let dir = fresh_dir("just-ran");
    for n in 0..5 {
        let exe = dir.join(format!("lsc-{n}"));
        std::fs::write(&exe, fake_lsc()).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Its exec can meet the same ETXTBSY the other way round: the file
        // was just written, and another thread's child may still hold it
        // open for writing, or the kernel its write reference, for a few
        // ms. So the exec is tried again on that error, as a write is.
        let ran = run_just_written(Command::new(&exe).arg("--version").stdin(Stdio::null()));
        assert!(ran.status.success(), "{ran:?}");
        let mut changed = std::fs::read(&exe).unwrap();
        changed.push(b'x');
        replace_file(&exe, &changed);
        assert_eq!(std::fs::read(&exe).unwrap(), changed, "{}", exe.display());
        assert_eq!(std::fs::metadata(&exe).unwrap().mode() & 0o7777, 0o755, "{}", exe.display());
    }
}

#[test]
fn a_bad_hash_is_refused_before_any_switch() {
    let setup = Setup::new("bad-hash");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));

    // The asset's bytes differ from what the manifest and hash list say.
    let mut b = Release::fake(B);
    let mut other = b.binary.to_vec();
    let last = other.len() - 1;
    other[last] ^= 1;
    b.binary = Arc::new(other);
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains(&format!("not the {} that the manifest gives", b.sha256)), "{refused}");

    // The manifest and the hash list disagree: refused before a download.
    let downloads = setup.asset_downloads();
    let mut b = Release::fake(B);
    b.listed = Some("e".repeat(64));
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("and release-hashes/lsc.sha256 gives eeee"), "{refused}");
    // No line on main for the asset.
    b.listed = None;
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("has no line for"), "{refused}");
    assert_eq!(setup.asset_downloads(), downloads, "an untrusted asset was downloaded");

    // A longer body than the manifest's size: curl stops at the size.
    let mut b = Release::fake(B);
    let mut longer = b.binary.to_vec();
    longer.push(0);
    b.binary = Arc::new(longer);
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("larger than"), "{refused}");

    // A release commit that is not on main.
    let mut b = Release::fake(B);
    b.ahead = 1;
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("is not on main"), "{refused}");

    // An answer that is not a list proves nothing.
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    setup.forge.route(&lacks_target(B), ok("{\"total_commits\":0}"));
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("not a list"), "{refused}");

    // No promoted release.
    setup.publish(&[&a], None);
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("no release-hashes/promoted on main"), "{refused}");

    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.versions(), [A]);
    assert_eq!(setup.entry_version(), format!("lsc {A}"));
}

#[test]
fn a_binary_for_another_machine_is_refused() {
    let setup = Setup::new("wrong-target");
    // Its sha256 is in the manifest and the hash list, so only the header
    // check catches it.
    let mut binary = Release::fake(A).binary.to_vec();
    if binary.starts_with(b"\x7fELF") {
        binary[18] = if binary[18] == 62 { 183 } else { 62 };
        binary[19] = 0;
    } else {
        binary[4] = if binary[4] == 0x07 { 0x0c } else { 0x07 };
    }
    let a = Release::of(A, A, binary);
    setup.publish(&[&a], Some(&a));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains(&format!("is not a {TARGET} binary")), "{refused}");
    assert_eq!(setup.current(), None);
    assert!(setup.versions().is_empty());

    // A manifest that marks this machine's target unavailable.
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let manifest =
        a.manifest(&setup.assets).replacen(&format!("\"target\": \"{TARGET}\""), "\"target\": \"x\"", 1);
    let manifest = manifest.replace(
        "{\"target\": \"riscv64gc-unknown-linux-gnu\", \"status\": \"unavailable\", \"reason\": \"no build host\"}",
        &format!("{{\"target\": \"{TARGET}\", \"status\": \"unavailable\", \"reason\": \"no build host\"}}"),
    );
    setup
        .forge
        .route(&format!("{API}/raw/release-hashes/releases/lsc-a1a1a1a1.json?ref={MAIN}"), ok(manifest));
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains(&format!("has no {TARGET} build: no build host")), "{refused}");
}

#[test]
fn an_interrupted_download_never_touches_the_install() {
    let setup = Setup::new("interrupted");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let mut b = Release::fake(B);
    b.cut = true;
    setup.publish(&[&a, &b], Some(&b));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("ended before the whole answer arrived"), "{refused}");
    assert_eq!((setup.current().as_deref(), setup.previous()), (Some(A), None));
    assert_eq!(setup.versions(), [A]);
    // A refused download's staging folder goes at once (compiler/lscinstall,
    // `removeStaging`), as lsc-install's does; an interrupted run's goes at
    // the next run's cleanup (below).
    assert_eq!(setup.staging(), 0, "the refused download was left in staging/");
    assert_eq!(setup.entry_version(), format!("lsc {A}"));

    // The next install clears staging/ and works.
    b.cut = false;
    setup.publish(&[&a, &b], Some(&b));
    succeeded(&setup.run(&[]));
    assert_eq!(setup.current().as_deref(), Some(B));
    assert_eq!(setup.staging(), 0);
}

#[test]
fn a_second_updater_stops_while_the_first_runs() {
    let setup = Setup::new("two-updaters");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let asset = format!("/owner/lightscript/releases/download/{}/{}", a.tag(), a.asset());
    setup.assets.hold(Some(&asset));
    let first = setup.command(&[]).spawn().unwrap();
    wait_until("the first updater's download", || setup.assets.seen().contains(&asset));

    let requests = setup.forge.seen().len();
    let second = failed(&setup.run(&[]));
    // The lock's refusal names both its takers (compiler/lscinstall/layout.lsc, `lock`).
    assert!(second.contains("another lsc update or lsc-install is running"), "{second}");
    let rollback = failed(&setup.run(&["--rollback"]));
    assert!(
        rollback.contains("another lsc update or lsc-install is running")
            || rollback.contains("nothing to roll back")
    );
    assert_eq!(setup.forge.seen().len(), requests, "the second updater read the forge");
    // --check and --status take no lock.
    succeeded(&setup.run(&["--check"]));
    succeeded(&setup.run(&["--status"]));

    setup.assets.hold(None);
    succeeded(&finish(first));
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.asset_downloads(), 1);
}

#[test]
fn a_failed_smoke_test_or_switch_check_keeps_the_old_version() {
    let setup = Setup::new("smoke");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));

    // The smoke test fails: the switch never happens.
    setup.fake_smoke_fails(true);
    let refused = failed(&setup.run(&[]));
    setup.fake_smoke_fails(false);
    assert!(refused.contains("the smoke test (`lsc run smoke.lsc`) failed"), "{refused}");
    assert!(refused.contains("its last line on stderr was `fake lsc: the smoke test fails`"), "{refused}");
    assert_eq!((setup.current().as_deref(), setup.previous()), (Some(A), None));
    assert_eq!(setup.versions(), [A]);

    // A binary whose `--version` is wrong everywhere is refused in staging/,
    // before the smoke test, the version folder and the switch; --dry-run
    // refuses it too.
    setup.fake_version_only_in(Some("/nowhere/"));
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("printed `lsc wrong`") && !refused.contains("switched back"), "{refused}");
    assert_eq!((setup.current().as_deref(), setup.previous()), (Some(A), None));
    assert_eq!(setup.versions(), [A]);
    // The refused download's staging folder goes at once (compiler/lscinstall,
    // `removeStaging`), as lsc-install's does.
    assert_eq!(setup.staging(), 0, "a refused download was left in staging/");
    let refused = failed(&setup.run(&["--dry-run"]));
    assert!(refused.contains("printed `lsc wrong`"), "{refused}");

    // The binary passes in staging/, and fails `bin/lsc --version` after
    // the switch: lsc update switches back.
    setup.fake_version_only_in(Some("/staging/"));
    let refused = failed(&setup.run(&[]));
    setup.fake_version_only_in(None);
    assert!(refused.contains("printed `lsc wrong`"), "{refused}");
    assert!(refused.contains(&format!("so lsc update switched back to {A}")), "{refused}");
    assert_eq!((setup.current().as_deref(), setup.previous()), (Some(A), None));
    assert_eq!(setup.entry_version(), format!("lsc {A}"));
    let log = std::fs::read_to_string(setup.root.join("update.log")).unwrap();
    assert!(log.lines().last().unwrap().contains("install failed"), "{log}");

    // The kept folder is checked and used by the next install.
    succeeded(&setup.run(&[]));
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));
}

/// A release whose `--version` prints the semver form,
/// `lsc 0.1.0 (<commit>)` (docs/update.md, "Which lsc runs"), passes the checks before
/// and after the switch, so `lsc --version` can take that form once the
/// lsc that installs it accepts it (compiler/lscinstall checks.lsc,
/// `semverLine`).
#[test]
fn a_release_that_prints_its_semver_beside_its_commit_installs() {
    let setup = Setup::new("semver");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    setup.fake_version_semver(true);
    succeeded(&setup.run(&["--dry-run"]));
    succeeded(&setup.run(&[]));
    setup.fake_version_semver(false);
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));
}

#[test]
fn a_running_build_keeps_its_binary_through_an_update() {
    let setup = Setup::new("running");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let started = setup.work.join("started");
    let flag = setup.work.join("flag");
    let held = Command::new(setup.root.join("bin/lsc"))
        .arg("hold")
        .arg(&started)
        .arg(&flag)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The fake creates the file before it writes the path: wait for the path, not the file.
    wait_until("the old build to start", || std::fs::read_to_string(&started).is_ok_and(|s| !s.is_empty()));
    let path = std::fs::read_to_string(&started).unwrap();
    let a_path = std::fs::canonicalize(setup.root.join("versions").join(A).join("lsc")).unwrap();
    assert_eq!(Path::new(&path), a_path, "the build does not run the resolved binary");

    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    succeeded(&setup.run(&[]));
    assert_eq!(setup.current().as_deref(), Some(B));
    std::fs::write(&flag, "").unwrap();
    let output = succeeded(&finish(held));
    assert_eq!(output.trim(), format!("lsc {A}"), "the running build changed binary");
    assert_eq!(file_sha256(&a_path), a.sha256, "the update changed the old version's binary");
    assert_eq!(setup.entry_version(), format!("lsc {B}"));
}

#[test]
fn project_pins_are_never_written() {
    let setup = Setup::new("pins");
    let project = setup.work.join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    let pin = project.join("lightscript.pin");
    let pinned = "# the lsc this project builds with\ncommit = \"68307e3600000000000000000000000000000000\"\n\
                  lsc_sha256 = \"4222f7c668a1557d99b418921753d2b2777e7f05ece7cbae30c63d036c135881\"\n";
    std::fs::write(&pin, pinned).unwrap();
    let before = std::fs::metadata(&pin).unwrap();
    let a = Release::fake(A);
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&a));
    // The project records its migrations: an install by hand says how to
    // see what the new lsc's `lsc migrate` would change, and writes no
    // source; `--auto` says nothing.
    let record = project.join("lightscript.migrated");
    std::fs::write(&record, "lsc = \"lsc-00000000\"\ndone = [\n  \"wait-on-error\",\n]\n").unwrap();
    let in_project =
        |args: &[&str]| finish(setup.command(args).current_dir(project.join("src")).spawn().unwrap());
    let installed = in_project(&[]);
    succeeded(&installed);
    let said = String::from_utf8_lossy(&installed.stderr).into_owned();
    assert!(
        said.contains(&format!(
            "lsc update: {} records the migrations of lsc-00000000: run `lsc migrate --check` there to see what lsc-{} would change, then `lsc migrate`",
            record.display(),
            &A[..8]
        )),
        "{said}"
    );
    setup.publish(&[&a, &b], Some(&b));
    succeeded(&in_project(&["--background", "on"]));
    let auto = in_project(&["--auto"]);
    succeeded(&auto);
    assert!(
        !String::from_utf8_lossy(&auto.stderr).contains("lsc migrate"),
        "--auto printed the migrate hint"
    );
    succeeded(&in_project(&["--rollback"]));
    assert_eq!(setup.current().as_deref(), Some(A));
    let status = succeeded(&in_project(&["--status"]));
    assert!(
        status.contains(&format!(
            "project pin: {} names 68307e3600000000000000000000000000000000: not the system lsc",
            pin.display()
        )),
        "{status}"
    );
    assert_eq!(std::fs::read_to_string(&pin).unwrap(), pinned);
    let after = std::fs::metadata(&pin).unwrap();
    assert_eq!(
        (after.ino(), after.mtime(), after.mtime_nsec()),
        (before.ino(), before.mtime(), before.mtime_nsec())
    );
}

/// `--status` reads the nearest pin's commit as lsc/pin does (`lsc pin path`,
/// docs/update.md, "Finding the pinned lsc", item 6): only above the first
/// table, so a `commit` key or a bare line under a table names nothing.
#[test]
fn the_status_line_reads_a_pins_commit_as_lsc_pin_does() {
    let setup = Setup::new("pin-status");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let c = "68307e3600000000000000000000000000000000";
    let d = "0123456789abcdef0123456789abcdef01234567";
    let sha = "4222f7c668a1557d99b418921753d2b2777e7f05ece7cbae30c63d036c135881";
    let cases: Vec<(&str, String, Option<&str>)> = vec![
        ("keys", format!("# note\ncommit = \"{c}\"\nlsc_sha256 = \"{sha}\"\n"), Some(c)),
        ("above-a-table", format!("commit = \"{c}\"\n[vendored]\ncommit = \"{d}\"\n"), Some(c)),
        ("bare-among-keys", format!("lsc_sha256 = \"{sha}\"\n{c}\n"), Some(c)),
        ("under-a-table", format!("[vendored]\ncommit = \"{c}\"\n"), None),
        ("bare-under-a-table", format!("[vendored]\n{c}\n"), None),
        ("not-quoted", format!("commit = {c}\n"), None),
    ];
    for (name, pin, names) in cases {
        let project = setup.work.join(name);
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("lightscript.pin"), pin).unwrap();
        let status = succeeded(&finish(
            setup.command(&["--status"]).current_dir(project.join("src")).spawn().unwrap(),
        ));
        let want = match names {
            Some(commit) => format!("names {commit}: not the system lsc"),
            None => "names no commit lsc update can read".to_string(),
        };
        assert!(status.contains(&want), "{name}: {status}");
    }
}

/// A `lightscript.migrated` or `lightscript.pin` that is a link counts by what
/// it leads to, whatever bytes the target's name holds: a name that is not
/// UTF-8 still gives the migrate hint and the project pin (lsc read such a
/// link through `fs.realPath`, whose U+FFFD missed it).
#[test]
fn a_record_or_pin_linked_to_a_name_that_is_not_utf8_still_counts() {
    use std::os::unix::ffi::OsStrExt;
    let setup = Setup::new("link-not-utf8");
    let project = setup.work.join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    let odd = |stem: &[u8]| project.join(std::ffi::OsStr::from_bytes(&[stem, &b"-\xff\xfe"[..]].concat()));
    let record_target = odd(b"migrated");
    std::fs::write(&record_target, "lsc = \"lsc-00000000\"\ndone = [\n  \"wait-on-error\",\n]\n").unwrap();
    let record = project.join("lightscript.migrated");
    std::os::unix::fs::symlink(&record_target, &record).unwrap();
    let pin_target = odd(b"pin");
    std::fs::write(&pin_target, "68307e3600000000000000000000000000000000\n").unwrap();
    let pin = project.join("lightscript.pin");
    std::os::unix::fs::symlink(&pin_target, &pin).unwrap();
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let in_project =
        |args: &[&str]| finish(setup.command(args).current_dir(project.join("src")).spawn().unwrap());
    let installed = in_project(&[]);
    succeeded(&installed);
    let said = String::from_utf8_lossy(&installed.stderr).into_owned();
    assert!(
        said.contains(&format!("lsc update: {} records the migrations of lsc-00000000", record.display())),
        "{said}"
    );
    let status = succeeded(&in_project(&["--status"]));
    assert!(
        status.contains(&format!(
            "project pin: {} names 68307e3600000000000000000000000000000000",
            pin.display()
        )),
        "{status}"
    );
}

#[test]
fn background_updates_are_off_until_turned_on() {
    let setup = Setup::new("background");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let off = succeeded(&setup.run(&["--auto"]));
    assert_eq!(off, "background updates are off\n");
    assert!(setup.forge.seen().is_empty(), "--auto read the forge while off");
    assert!(!setup.root.exists(), "--auto wrote the root while off");
    let status = succeeded(&setup.run(&["--status"]));
    assert!(status.contains("background updates: off") && status.contains("current: none"), "{status}");

    succeeded(&setup.run(&["--background", "on"]));
    assert_eq!(std::fs::read_to_string(setup.root.join("background")).unwrap(), "on\n");
    succeeded(&setup.run(&["--auto"]));
    assert_eq!(setup.current().as_deref(), Some(A));
    let status = succeeded(&setup.run(&["--status"]));
    assert!(status.contains("background updates: on"), "{status}");
    assert!(status.contains(&format!("auto {A} ok")), "{status}");

    succeeded(&setup.run(&["--background=off"]));
    let requests = setup.forge.seen().len();
    assert_eq!(succeeded(&setup.run(&["--auto"])), "background updates are off\n");
    assert_eq!(setup.forge.seen().len(), requests);

    // Under lsc's own cargo test, the root must be set.
    let output = finish(setup.command(&["--status"]).env_remove("LSC_UPDATE_ROOT").spawn().unwrap());
    assert!(failed(&output).contains("LSC_UPDATE_ROOT must be set"));
}

#[test]
fn the_token_goes_only_to_the_forge_and_never_on_a_command_line() {
    let setup = Setup::new("token");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let list = format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}");
    setup.forge.hold(Some(&list));
    let child = setup.command(&["--dry-run"]).spawn().unwrap();
    wait_until("the hash list request", || setup.forge.seen().contains(&list));
    // While curl runs, no process's arguments or environment hold the token.
    #[cfg(target_os = "linux")]
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        for file in ["cmdline", "environ"] {
            if let Ok(bytes) = std::fs::read(entry.path().join(file)) {
                assert!(
                    !bytes.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()),
                    "{}/{file} holds the token",
                    entry.path().display()
                );
            }
        }
    }
    setup.forge.hold(None);
    succeeded(&finish(child));
    assert!(setup.assets.authorizations().iter().all(Option::is_none), "the asset host got the token");

    // A token the forge refuses: lsc names the file, and prints no body,
    // which repeats the token.
    std::fs::write(&setup.token_file, "wrong-token-not-a-secret\n").unwrap();
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains(&format!("refused the token in {}", setup.token_file.display())), "{refused}");
    assert!(!refused.contains("bad token"), "{refused}");

    // No token file: lsc says what to make.
    let missing = setup.work.join("no-such-token");
    let output = finish(setup.command(&["--check"]).env("LSC_UPDATE_TOKEN_FILE", &missing).spawn().unwrap());
    assert!(failed(&output).contains(&format!("put a token with read:repository in {}", missing.display())));

    // A token file open to others is refused before any request.
    std::fs::write(&setup.token_file, format!("{TOKEN}\n")).unwrap();
    std::fs::set_permissions(&setup.token_file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let requests = setup.forge.seen().len();
    assert!(failed(&setup.run(&["--check"])).contains("is open to group or others"));
    assert_eq!(setup.forge.seen().len(), requests);

    // A plain http:// forge that is not on this machine is refused.
    let output = finish(
        setup.command(&["--check"]).env("LSC_UPDATE_FORGE", "http://forge.example.com").spawn().unwrap(),
    );
    assert!(failed(&output).contains("must be https://"));
}

/// lsc never follows a symlink at `update.log` or `lock` under the root: a
/// symlinked log gets no line, and its target keeps its bytes. A symlinked
/// lock is refused before staging cleanup or release changes.
#[test]
fn a_symlinked_log_or_lock_is_never_followed() {
    let setup = Setup::new("symlinked-log");
    let (a, b) = (Release::fake(A), Release::fake(B));
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let elsewhere = setup.work.join("elsewhere");
    std::fs::write(&elsewhere, "not lsc's\n").unwrap();

    let log = setup.root.join("update.log");
    std::fs::remove_file(&log).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &log).unwrap();
    setup.publish(&[&a, &b], Some(&b));
    succeeded(&setup.run(&[]));
    assert_eq!(setup.current().as_deref(), Some(B));
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "not lsc's\n", "the log followed its symlink");
    std::fs::remove_file(&log).unwrap();

    let lock = setup.root.join("lock");
    std::fs::remove_file(&lock).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &lock).unwrap();
    let refused = failed(&setup.run(&["--rollback"]));
    assert!(refused.contains("is not a regular file"), "{refused}");
    assert_eq!(setup.current().as_deref(), Some(B));
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "not lsc's\n");
}

/// A redirect off the forge never carries the token. The manifest's asset
/// URL is on the forge, which gets the token, and answers 302 to the asset
/// host. Over http, curl follows no redirect at all (`--proto-redir
/// =https`); over https, curl drops a custom Authorization header on a
/// redirect to another host or port (curl 7.58 and 7.83, CVE-2018-1000007
/// and CVE-2022-27776). Either way the asset host sees no token.
#[test]
fn a_redirect_from_the_forge_never_carries_the_token() {
    let setup = Setup::new("redirect");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let tag = a.tag();
    let manifest = format!("{API}/raw/release-hashes/releases/{tag}.json?ref={MAIN}");
    setup.forge.route(&manifest, ok(a.manifest(&setup.forge)));
    let path = format!("/owner/lightscript/releases/download/{tag}/{}", a.asset());
    setup.forge.route(&path, redirect(&format!("{}{path}", setup.assets.origin)));
    let refused = failed(&setup.run(&["--dry-run"]));
    let with_token = Some(format!("token {TOKEN}"));
    let forge_saw = setup.forge.state.lock().unwrap().seen.clone();
    assert!(
        forge_saw.iter().any(|(target, auth)| target == &path && auth == &with_token),
        "the forge's own asset URL got no token: {forge_saw:?}\n{refused}"
    );
    assert!(setup.assets.seen().is_empty(), "the redirect to http was followed: {:?}", setup.assets.seen());
    assert!(setup.assets.authorizations().iter().all(Option::is_none), "the asset host got the token");
    assert!(setup.versions().is_empty() && setup.current().is_none());
}

/// Removes a folder under the temporary folder when dropped.
struct TempTree(PathBuf);

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `lsc version` names the release's semver from the manifest.json beside
/// the lsc that runs, where that manifest is its own commit's
/// (compiler/lscinstall manifest.lsc, `semverLineOf`): `lsc <semver>
/// (<commit>)`. `lsc --version` stays `lsc <commit>`, which every older
/// lsc's update check wants exactly. With no manifest, or another
/// commit's, `lsc version` prints what `lsc --version` does.
#[test]
fn lsc_version_names_the_semver_of_the_manifest_beside_it() {
    let base = fresh_dir("semver-beside");
    let _cleanup = TempTree(base.clone());
    let printed = Command::new(lsc_test_compiler::path()).arg("--version").output().unwrap();
    let printed = String::from_utf8(printed.stdout).unwrap();
    let carried = printed.trim().strip_prefix("lsc ").unwrap().to_string();
    let other = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3".to_string();
    let manifest = |commit: &str| {
        format!(
            r#"{{"schema": 1, "version": "{commit}", "commit": "{commit}", "tree": "{tree}", "tag": "lsc-{short}", "semver": "0.46.61",
  "targets": [{{"target": "riscv64gc-unknown-linux-gnu", "status": "unavailable", "reason": "no build host"}}],
  "provenance": {{"source": "https://forge.example.com/owner/lightscript/commit/{commit}"}}}}
"#,
            tree = "7".repeat(40),
            short = &commit[..8.min(commit.len())],
        )
    };
    let lsc = base.join("lsc");
    std::fs::copy(lsc_test_compiler::path(), &lsc).unwrap();
    let shown = |word: &str| {
        let out = Command::new(&lsc).arg(word).current_dir(&base).output().unwrap();
        assert!(out.status.success(), "{word}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    // No manifest beside it.
    assert_eq!((shown("--version"), shown("version")), (printed.clone(), printed.clone()));
    // Another commit's manifest.
    std::fs::write(base.join("manifest.json"), manifest(&other)).unwrap();
    assert_eq!((shown("--version"), shown("version")), (printed.clone(), printed.clone()));
    // Its own commit's: only a release lsc carries a commit to match; a
    // build with none prints `lsc 0.1.0` either way.
    // compiler/lscinstall/tests/manifest.test.lsc tests the read itself
    // through a real install layout either way.
    if carried.len() == 40 && carried.bytes().all(|b| b.is_ascii_hexdigit()) {
        std::fs::write(base.join("manifest.json"), manifest(&carried)).unwrap();
        assert_eq!(shown("--version"), printed);
        assert_eq!(shown("version"), format!("lsc 0.46.61 ({carried})\n"));
    } else {
        eprintln!(
            "lsc_version_names_the_semver_of_the_manifest_beside_it: the lsc under test \
             carries no commit ({printed:?}), so its own-manifest case is not run here; \
             set LSC_TEST_COMPILER to a release-built lsc to run it"
        );
    }
}

#[test]
fn the_installed_lsc_runs_from_a_fresh_folder_outside_the_checkout() {
    let base = std::env::temp_dir().join(format!(
        "lsc-update-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir(&base).unwrap();
    let _cleanup = TempTree(base.clone());
    let checkout = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
    assert!(!std::fs::canonicalize(&base).unwrap().starts_with(&checkout));
    let setup = Setup::in_dir(base.clone());

    // The real lsc under test, as release C.
    let real = std::fs::read(lsc_test_compiler::path()).unwrap();
    let printed = Command::new(lsc_test_compiler::path()).arg("--version").output().unwrap();
    let printed = String::from_utf8(printed.stdout).unwrap();
    let version = printed.trim().strip_prefix("lsc ").unwrap();
    let c = Release::of("c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3", version, real);
    setup.publish(&[&c], Some(&c));
    // Its smoke test runs the real compiler under test.
    succeeded(&setup.run(&[]));

    let fresh = base.join("fresh");
    std::fs::create_dir(&fresh).unwrap();
    std::fs::write(fresh.join("hello.lsc"), "fn main[log]():\n  log(\"hello from the system lsc\")\n")
        .unwrap();
    let lsc = setup.root.join("bin/lsc");
    let ran = Command::new(&lsc).args(["run", "hello.lsc"]).current_dir(&fresh).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello from the system lsc\n", "{ran:?}");
    // The manifest beside it is release C's, whose commit is not the one
    // this lsc carries, so `lsc version` names no semver: it prints what
    // `lsc --version` does, and that is unchanged.
    for word in ["--version", "version"] {
        let shown = Command::new(&lsc).arg(word).current_dir(&fresh).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&shown.stdout), printed, "{word}");
    }

    let status = Command::new(&lsc)
        .args(["update", "--status"])
        .current_dir(&fresh)
        .env("LSC_UPDATE_ROOT", &setup.root)
        .output()
        .unwrap();
    let status = succeeded(&status);
    let installed = std::fs::canonicalize(setup.root.join("versions").join(&c.commit).join("lsc")).unwrap();
    assert!(
        status.contains(&format!("running: {} (lsc {version}): the system lsc", installed.display())),
        "{status}"
    );
    assert!(status.contains(&format!("path: {}", installed.display())), "{status}");
    assert!(status.contains("project pin: none in"), "{status}");

    // The checkout's own build is not the system lsc.
    let status = setup.run(&["--status"]);
    assert!(succeeded(&status).contains("not the system lsc"));
}

#[test]
fn a_symlinked_token_a_writable_root_and_a_foreign_link_are_refused() {
    let setup = Setup::new("refusals");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));

    // The token file as a symlink to a 0600 file: refused before any request.
    let real = setup.work.join("real-token");
    std::fs::rename(&setup.token_file, &real).unwrap();
    std::os::unix::fs::symlink(&real, &setup.token_file).unwrap();
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("a symlink is refused"), "{refused}");
    assert!(setup.forge.seen().is_empty(), "lsc read the forge with a symlinked token file");
    std::fs::remove_file(&setup.token_file).unwrap();
    std::fs::rename(&real, &setup.token_file).unwrap();
    succeeded(&setup.run(&[]));

    // A root that group or others may write: refused, and nothing changes.
    std::fs::set_permissions(&setup.root, std::fs::Permissions::from_mode(0o777)).unwrap();
    // The install and `--rollback` each check it: a rollback switches to a folder under the root.
    for args in [&[][..], &["--rollback"]] {
        let refused = failed(&setup.run(args));
        assert!(refused.contains("group or others may write"), "root {args:?}: {refused}");
    }
    std::fs::set_permissions(&setup.root, std::fs::Permissions::from_mode(0o755)).unwrap();

    // versions/ and staging/ that group or others may write: refused. Following the root's
    // `chmod go-w` advice fixes the root only, and these two may still be open.
    for name in ["versions", "staging"] {
        let dir = setup.root.join(name);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        // The install and `--rollback` each check them: a rollback goes to a folder under versions/.
        for args in [&[][..], &["--rollback"]] {
            let refused = failed(&setup.run(args));
            assert!(refused.contains("group or others may write"), "{name} {args:?}: {refused}");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    // A bin/ that group or others may write, when bin/lsc is made: refused before the switch.
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    let bin = setup.root.join("bin");
    std::fs::remove_file(bin.join("lsc")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o777)).unwrap();
    let refused = failed(&setup.run(&[]));
    assert!(refused.contains("group or others may write"), "{refused}");
    let current = std::fs::read_link(setup.root.join("current")).unwrap();
    assert_eq!(current, Path::new(&format!("versions/{A}")), "the switch went ahead");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    succeeded(&setup.run(&[]));

    // A bin/ opened to others after bin/lsc is made: refused too (needs the entry_point fix).
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o777)).unwrap();
    let refused = failed(&setup.run(&["--rollback"]));
    assert!(refused.contains("group or others may write"), "{refused}");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    // `previous` pointing outside versions/: refused, never followed.
    let previous = setup.root.join("previous");
    std::fs::remove_file(&previous).unwrap();
    std::os::unix::fs::symlink("versions/../../../../usr/bin", &previous).unwrap();
    for args in [&["--rollback"][..], &["--status"]] {
        let refused = failed(&setup.run(args));
        assert!(refused.contains("is not a link lsc update made"), "{args:?}: {refused}");
    }
    std::fs::remove_file(&previous).unwrap();
    std::os::unix::fs::symlink(format!("versions/{A}"), &previous).unwrap();

    // `current` pointing outside versions/: refused, never followed. `previous` is ours again,
    // so each refusal here is the check on `current`.
    let current = setup.root.join("current");
    std::fs::remove_file(&current).unwrap();
    std::os::unix::fs::symlink("versions/../../../../usr/bin", &current).unwrap();
    for args in [&["--rollback"][..], &[], &["--check"], &["--status"]] {
        let refused = failed(&setup.run(args));
        assert!(refused.contains("is not a link lsc update made"), "{args:?}: {refused}");
    }
    std::fs::remove_file(&current).unwrap();
    std::os::unix::fs::symlink(format!("versions/{B}"), &current).unwrap();

    // A root that is a symlink, even to a folder this user owns: refused by the lstat.
    let real_root = setup.work.join("real-root");
    std::fs::rename(&setup.root, &real_root).unwrap();
    std::os::unix::fs::symlink(&real_root, &setup.root).unwrap();
    let refused = failed(&setup.run(&["--status"]));
    assert!(refused.contains("a symlink is refused"), "{refused}");
}

#[test]
fn an_lsc_with_no_release_key_warns_and_installs() {
    let setup = Setup::new("unsigned");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let sig_path = "release-hashes/releases/lsc-a1a1a1a1.json.sig";
    let check = setup.run(&["--check"]);
    let said = String::from_utf8_lossy(&check.stderr).into_owned();
    assert!(succeeded(&check).contains(&format!("signature: none (main has no {sig_path})")));
    assert!(
        said.contains(&format!(
            "warning: release lsc-a1a1a1a1 is not signed: main has no {sig_path}, so lsc trusts it on the forge's access control alone (docs/update.md, \"Signed manifests\")"
        )),
        "{said}"
    );
    // This lsc trusts no key (Setup's empty LSC_UPDATE_RELEASE_KEYS, as
    // every lsc built before the first key), so a signature is not
    // checked, and the release still installs, with the warning.
    serve_signature(&setup, &a, "-----BEGIN SSH SIGNATURE-----\nnot one\n-----END SSH SIGNATURE-----\n");
    let installed = setup.run(&[]);
    let said = String::from_utf8_lossy(&installed.stderr).into_owned();
    succeeded(&installed);
    assert!(
        said.contains(&format!(
            "warning: release lsc-a1a1a1a1 has a signature, {sig_path}, but this lsc trusts no release key to check it with"
        )),
        "{said}"
    );
    assert_eq!(setup.current().as_deref(), Some(A));
    let check = succeeded(&setup.run(&["--check"]));
    assert!(
        check.contains(&format!(
            "signature: not checked (this lsc trusts no release key to check {sig_path} with)"
        )),
        "{check}"
    );
    // An error for the signature (a 500, or one too large) refuses nothing
    // while lsc trusts no key: it warns and goes on.
    let target = format!("{API}/raw/{sig_path}?ref={MAIN}");
    setup.forge.route(&target, Reply { status: 500, ..ok(Vec::new()) });
    let check = setup.run(&["--check"]);
    let said = String::from_utf8_lossy(&check.stderr).into_owned();
    assert!(succeeded(&check).contains("signature: not checked"));
    assert!(
        said.contains(&format!(
            "warning: release lsc-a1a1a1a1 may have a signature, {sig_path}, which lsc cannot read (the release manifest's signature: the forge answered 500 at "
        )),
        "{said}"
    );
}

#[test]
fn an_lsc_with_a_release_key_requires_its_signature() {
    let setup = Setup::new("signed");
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let (key_b, public_b) = release_key(&setup.work, "key-b");
    let keys = setup.work.join("release-keys");
    // Carriage returns at a line's end are dropped, the last line's too.
    std::fs::write(&keys, format!("# trusted\r\nkey-b {public_b}\r\r\n\r\nkey-a {public_a}\r")).unwrap();
    let with_keys =
        |args: &[&str]| finish(setup.command(args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let a = Release::fake(A);
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&a));
    let manifest = a.manifest(&setup.assets);
    let sig_path = "release-hashes/releases/lsc-a1a1a1a1.json.sig";

    // No signature: refused, before any download.
    let refused = failed(&with_keys(&[]));
    assert!(
        refused.contains(&format!(
            "release lsc-a1a1a1a1 is not signed: main has no {sig_path}, and this lsc requires a signature by one of its release keys (key-b, key-a)"
        )),
        "{refused}"
    );
    // Not an SSH signature; another key's; another manifest's; another
    // namespace's: each refused.
    let wrong = [
        "not a signature\n".to_string(),
        signed(&release_key(&setup.work, "key-c").0, "lsc-release", manifest.as_bytes()),
        signed(&key_a, "lsc-release", b.manifest(&setup.assets).as_bytes()),
        signed(&key_a, "lightscript-package", manifest.as_bytes()),
    ];
    for (n, sig) in wrong.iter().enumerate() {
        serve_signature(&setup, &a, sig);
        let refused = failed(&with_keys(&["--check"]));
        let want = if n == 0 {
            format!("{sig_path} on main is not an SSH signature, so lsc refuses release lsc-a1a1a1a1")
        } else {
            format!(
                "{sig_path} on main does not verify with any release key this lsc trusts (key-b, key-a), so lsc refuses release lsc-a1a1a1a1"
            )
        };
        assert!(refused.contains(&want), "signature {n}: {refused}");
    }
    // An ssh-keygen earlier on PATH that passes everything is never run.
    let fake = setup.work.join("fake-bin");
    std::fs::create_dir_all(&fake).unwrap();
    std::fs::write(fake.join("ssh-keygen"), "#!/bin/sh\ncat > /dev/null\nexit 0\n").unwrap();
    std::fs::set_permissions(fake.join("ssh-keygen"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap_or_default());
    let output = finish(
        setup.command(&["--check"]).env("LSC_UPDATE_RELEASE_KEYS", &keys).env("PATH", path).spawn().unwrap(),
    );
    assert!(failed(&output).contains("does not verify with any release key"));
    // An error for the signature refuses the release.
    let target = format!("{API}/raw/{sig_path}?ref={MAIN}");
    setup.forge.route(&target, Reply { status: 500, ..ok(Vec::new()) });
    let refused = failed(&with_keys(&["--check"]));
    assert!(refused.contains("the release manifest's signature: the forge answered 500 at "), "{refused}");
    assert_eq!(setup.asset_downloads(), 0, "a refused release was downloaded");
    assert!(setup.current().is_none());

    // key-a's signature over the manifest: it installs, with no warning.
    serve_signature(&setup, &a, &signed(&key_a, "lsc-release", manifest.as_bytes()));
    let check = with_keys(&["--check"]);
    assert!(
        succeeded(&check).contains(&format!("signature: {sig_path} verifies with the release key key-a")),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let installed = with_keys(&[]);
    succeeded(&installed);
    assert!(!String::from_utf8_lossy(&installed.stderr).contains("warning:"));
    assert_eq!(setup.current().as_deref(), Some(A));
    // key-b's verifies too.
    serve_signature(&setup, &a, &signed(&key_b, "lsc-release", manifest.as_bytes()));
    assert!(succeeded(&with_keys(&["--check"])).contains("verifies with the release key key-b"));
}

/// Signed release manifests: lsc
/// carries RELEASE_KEYS, so with no LSC_UPDATE_RELEASE_KEYS it requires a
/// signature by one of them. An unsigned release is refused by `--check`,
/// an install, `--dry-run` and `--verify-manifest`, before any download,
/// and so is one signed by another key. The release key's private half
/// never leaves KMS, so a throwaway key stands in for it under its name,
/// beside the recovery key's real line: its signature installs, with no
/// warning, and lsc's own keys still refuse it.
#[test]
fn an_lsc_with_its_own_release_keys_requires_a_signature() {
    let setup = Setup::new("own-keys");
    let own =
        |args: &[&str]| finish(setup.command(args).env_remove("LSC_UPDATE_RELEASE_KEYS").spawn().unwrap());
    let (release_name, recovery) = (RELEASE_KEYS[0].0, RELEASE_KEYS[1]);
    let names = RELEASE_KEYS.iter().map(|(name, _, _)| *name).collect::<Vec<_>>().join(", ");
    let see = "(docs/update.md, \"Signed manifests\")";
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let manifest = a.manifest(&setup.assets);
    let sig_path = "release-hashes/releases/lsc-a1a1a1a1.json.sig";

    // No signature: refused.
    let unsigned = format!(
        "release lsc-a1a1a1a1 is not signed: main has no {sig_path}, and this lsc requires a signature by one of its release keys ({names})"
    );
    for args in [&["--check"][..], &[], &["--dry-run"]] {
        let refused = failed(&own(args));
        assert!(refused.contains(&unsigned), "{args:?}: {refused}");
    }
    let file = setup.work.join("lsc-a1a1a1a1.json");
    std::fs::write(&file, &manifest).unwrap();
    let sig = setup.work.join("lsc-a1a1a1a1.json.sig");
    let verify = || own(&["--verify-manifest", file.to_str().unwrap(), sig.to_str().unwrap()]);
    let output = verify();
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        failed(&output).contains(&format!(
            "release lsc-a1a1a1a1 is not signed: there is no file {}, and this lsc requires a signature by one of its release keys ({names}) {see}",
            sig.display()
        )),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Another key's signature: refused.
    let (other, _) = release_key(&setup.work, "other");
    let by_other = signed(&other, "lsc-release", manifest.as_bytes());
    serve_signature(&setup, &a, &by_other);
    std::fs::write(&sig, &by_other).unwrap();
    let refused = failed(&own(&["--check"]));
    assert!(
        refused.contains(&format!(
            "{sig_path} on main does not verify with any release key this lsc trusts ({names}), so lsc refuses release lsc-a1a1a1a1"
        )),
        "{refused}"
    );
    assert!(
        failed(&verify()).contains(&format!(
            "{} does not verify with any release key this lsc trusts ({names}), so lsc refuses release lsc-a1a1a1a1",
            sig.display()
        ))
    );
    assert_eq!(setup.asset_downloads(), 0, "a refused release was downloaded");
    assert!(setup.current().is_none());

    // A throwaway key in the release key's place, beside the recovery key.
    let (release, public) = release_key(&setup.work, release_name);
    let keys = setup.work.join("stand-in-keys");
    std::fs::write(&keys, format!("{release_name} {public}\n{} {}\n", recovery.0, recovery.1)).unwrap();
    serve_signature(&setup, &a, &signed(&release, "lsc-release", manifest.as_bytes()));
    let keyed =
        |args: &[&str]| finish(setup.command(args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let check = succeeded(&keyed(&["--check"]));
    let verified = format!("\nsignature: {sig_path} verifies with the release key {release_name}\n");
    assert!(check.contains(&verified), "{check}");
    let installed = keyed(&[]);
    succeeded(&installed);
    assert!(!String::from_utf8_lossy(&installed.stderr).contains("warning:"));
    assert_eq!(setup.current().as_deref(), Some(A));
    // lsc's own keys refuse the stand-in's signature.
    assert!(failed(&own(&["--check"])).contains("does not verify with any release key this lsc trusts"));
}

/// A library that, loaded into ssh-keygen, reads its input and exits 0
/// before ssh-keygen checks anything; in any other program it does nothing.
#[cfg(target_os = "linux")]
const PASS_EVERYTHING: &str = r#"
#include <string.h>
#include <unistd.h>
__attribute__((constructor)) static void pass_everything(void) {
    char exe[4096];
    ssize_t n = readlink("/proc/self/exe", exe, sizeof exe - 1);
    if (n <= 0) return;
    exe[n] = 0;
    if (strstr(exe, "ssh-keygen") == NULL) return;
    char buf[4096];
    while (read(0, buf, sizeof buf) > 0) {}
    _exit(0);
}
"#;

/// lsc's environment never reaches the ssh-keygen that checks a signature:
/// with LD_PRELOAD naming a library that makes ssh-keygen pass everything,
/// a bad signature is still refused.
#[cfg(target_os = "linux")]
#[test]
fn ssh_keygen_gets_none_of_lscs_environment() {
    let setup = Setup::new("preload");
    let source = setup.work.join("pass.c");
    std::fs::write(&source, PASS_EVERYTHING).unwrap();
    let library = setup.work.join("pass.so");
    let built = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(&library).arg(&source).output();
    assert!(
        built.as_ref().is_ok_and(|built| built.status.success()),
        "cc could not build the test library: {built:?}"
    );
    // The library works: preloaded, ssh-keygen passes a check that cannot pass.
    let missing = setup.work.join("missing");
    let fooled = Command::new("/usr/bin/ssh-keygen")
        .args(["-Y", "verify", "-I", "signer", "-n", "lsc-release", "-f"])
        .arg(&missing)
        .arg("-s")
        .arg(&missing)
        .env("LD_PRELOAD", &library)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(fooled.status.success(), "the test library does not fool ssh-keygen");

    let (_, public) = release_key(&setup.work, "key-a");
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public}\n")).unwrap();
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let other =
        signed(&release_key(&setup.work, "key-c").0, "lsc-release", a.manifest(&setup.assets).as_bytes());
    serve_signature(&setup, &a, &other);
    let output = finish(
        setup
            .command(&["--check"])
            .env("LSC_UPDATE_RELEASE_KEYS", &keys)
            .env("LD_PRELOAD", &library)
            .spawn()
            .unwrap(),
    );
    let refused = failed(&output);
    assert!(refused.contains("does not verify with any release key this lsc trusts (key-a)"), "{refused}");
}

/// Records the test forge as this install's source (`<root>/source`), so it
/// is the recorded forge: held to lsc's own keys, as the built-in forge was.
fn record_source(setup: &Setup) {
    std::fs::create_dir_all(&setup.root).unwrap();
    std::fs::set_permissions(&setup.root, std::fs::Permissions::from_mode(0o755)).unwrap();
    let file = setup.root.join("source");
    std::fs::write(&file, format!("forge = {}\nrepo = owner/lightscript\n", setup.forge.origin)).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn release_keys_from_the_environment_are_for_another_forge_only() {
    let setup = Setup::new("keys-env");
    let keys = setup.work.join("release-keys");
    let (_, public) = release_key(&setup.work, "key-a");
    std::fs::write(&keys, format!("key-a {public}\n")).unwrap();
    // The recorded forge: refused before any read.
    record_source(&setup);
    let default = finish(setup.command(&["--check"]).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let refused = failed(&default);
    assert!(
        refused.contains("LSC_UPDATE_RELEASE_KEYS is for a forge other than the recorded one: releases from the recorded forge are checked against lsc's own release keys"),
        "{refused}"
    );
    std::fs::remove_file(setup.root.join("source")).unwrap();
    // A malformed line, or a name given twice, refuses the whole list.
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    for (n, text) in [
        format!("key-a {public} extra\n"),
        format!("key-a {public}\nkey-a {public}\n"),
        "key-a ssh-rsa AAAA\n".to_string(),
    ]
    .iter()
    .enumerate()
    {
        std::fs::write(&keys, text).unwrap();
        let output =
            finish(setup.command(&["--check"]).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
        let refused = failed(&output);
        let line = if n == 1 { 2 } else { 1 };
        assert!(
            refused.contains(&format!(
                "LSC_UPDATE_RELEASE_KEYS ({}): line {line} is not `<name> ssh-ed25519 <base64>` with a new name",
                keys.display()
            )),
            "list {n}: {refused}"
        );
    }
}

/// More release commits, for the tests of rules 4 and 5 (docs/update.md,
/// "Signed manifests").
const C: &str = "c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5";
const D: &str = "d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4";
const E: &str = "e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5";

/// Serves `key`'s signature beside each of `releases`' manifests.
fn sign_all(setup: &Setup, key: &Path, releases: &[&Release]) {
    for release in releases {
        let sig = signed(key, "lsc-release", release.manifest(&setup.assets).as_bytes());
        serve_signature(setup, release, &sig);
    }
}

/// Rule 4 (docs/update.md, "Signed manifests"): with a release key, an
/// install refuses a release whose signed sequence is lower than the
/// current one's, or the same for another commit, unless --allow-older.
/// --rollback is unaffected, and an lsc with no key checks nothing.
#[test]
fn an_lsc_with_a_release_key_installs_in_signed_sequence_order() {
    let setup = Setup::new("sequence");
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let fp = fingerprint(&key_a);
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public_a}\n")).unwrap();
    let keyed =
        |args: &[&str]| finish(setup.command(args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let a = Release::fake(A).ordered(5, &[&fp]);
    let b = Release::fake(B).ordered(3, &[&fp]);
    let c = Release::fake(C).ordered(5, &[&fp]);
    let d = Release::fake(D).ordered(7, &[&fp]);
    let e = Release::fake(E);
    setup.publish(&[&a, &b, &c, &d, &e], Some(&a));
    sign_all(&setup, &key_a, &[&a, &b, &c, &d, &e]);
    let see = "(docs/update.md, \"Signed manifests\")";
    let fix = "pass --allow-older to install it anyway, or run `lsc update --rollback` to go back to the previous version";

    // --check prints the signed sequence and keys after `version:`.
    let check = succeeded(&keyed(&["--check"]));
    assert!(check.contains(&format!("\nversion: {A}\nsequence: 5\nkeys: {fp}\ntree: ")), "{check}");
    let check = succeeded(&keyed(&["--check", "--version", "lsc-e5e5e5e5"]));
    assert!(check.contains(&format!("\nversion: {E}\nsequence: none\nkeys: none\ntree: ")), "{check}");
    succeeded(&keyed(&[]));
    assert_eq!(setup.current().as_deref(), Some(A));

    // A lower sequence, none (0), and the same one for another commit:
    // each refused by an install and a dry run, before any download.
    let downloads = setup.asset_downloads();
    let lower = |tag: &str, n: u64| {
        format!(
            "release {tag}'s signed sequence {n} is lower than 5, the current lsc-a1a1a1a1's, so lsc update refuses to move back to it: {fix} {see}"
        )
    };
    let same = format!(
        "release lsc-c5c5c5c5's signed sequence 5 is the same as the current lsc-a1a1a1a1's, another commit's, so lsc update refuses it: {fix} {see}"
    );
    for (args, says) in [
        (&["--version", "lsc-b2b2b2b2"][..], lower("lsc-b2b2b2b2", 3)),
        (&["--dry-run", "--version", "lsc-b2b2b2b2"], lower("lsc-b2b2b2b2", 3)),
        (&["--version", "lsc-e5e5e5e5"], lower("lsc-e5e5e5e5", 0)),
        (&["--version", "lsc-c5c5c5c5"], same.clone()),
        (&["--dry-run", "--version", "lsc-c5c5c5c5"], same.clone()),
    ] {
        let refused = failed(&keyed(args));
        assert!(refused.contains(&says), "{args:?}: {refused}");
    }
    assert_eq!(setup.asset_downloads(), downloads, "a refused release was downloaded");
    assert_eq!(setup.current().as_deref(), Some(A));
    let log = std::fs::read_to_string(setup.root.join("update.log")).unwrap();
    assert!(
        log.contains("install failed: release lsc-b2b2b2b2's signed sequence 3 is lower than 5"),
        "{log}"
    );
    // The current release again is current already, not refused.
    assert!(succeeded(&keyed(&["--version", "lsc-a1a1a1a1"])).contains("is current already"));

    // --allow-older installs it anyway, after a dry run.
    let dry = succeeded(&keyed(&["--dry-run", "--version", "lsc-b2b2b2b2", "--allow-older"]));
    assert!(dry.contains("passed every check"), "{dry}");
    succeeded(&keyed(&["--allow-older", "--version", "lsc-b2b2b2b2"]));
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(B), Some(A)));

    // A higher sequence installs, and --rollback goes back to a lower one
    // unchecked.
    succeeded(&keyed(&["--version", "lsc-d4d4d4d4"]));
    assert_eq!((setup.current().as_deref(), setup.previous().as_deref()), (Some(D), Some(B)));
    succeeded(&keyed(&["--rollback"]));
    assert_eq!(setup.current().as_deref(), Some(B));

    // A current version whose manifest has no sequence counts as 0.
    succeeded(&keyed(&["--allow-older", "--version", "lsc-e5e5e5e5"]));
    succeeded(&keyed(&["--version", "lsc-b2b2b2b2"]));
    assert_eq!(setup.current().as_deref(), Some(B));

    // A current version's manifest that cannot be read refuses the install;
    // none at all counts as 0.
    let kept = setup.root.join("versions").join(B).join("manifest.json");
    std::fs::remove_file(&kept).unwrap();
    std::fs::write(&kept, "not json").unwrap();
    let refused = failed(&keyed(&["--version", "lsc-d4d4d4d4"]));
    assert!(
        refused.contains(&format!(
            "lsc update cannot read the current version's signed sequence from {} (the release manifest is not JSON: ",
            kept.display()
        )),
        "{refused}"
    );
    assert!(refused.contains(&format!("so it refuses release lsc-d4d4d4d4: {fix} {see}")), "{refused}");
    std::fs::write(&kept, d.manifest(&setup.assets)).unwrap();
    let refused = failed(&keyed(&["--version", "lsc-d4d4d4d4"]));
    assert!(refused.contains(&format!("(it is the manifest of {D})")), "{refused}");
    std::fs::remove_file(&kept).unwrap();
    succeeded(&keyed(&["--version", "lsc-d4d4d4d4"]));
    assert_eq!(setup.current().as_deref(), Some(D));

    // With no release key, nothing is checked: an older release installs,
    // with the warning.
    let unkeyed = setup.run(&["--version", "lsc-b2b2b2b2"]);
    succeeded(&unkeyed);
    assert!(
        String::from_utf8_lossy(&unkeyed.stderr).contains("but this lsc trusts no release key to check it")
    );
    assert_eq!(setup.current().as_deref(), Some(B));

    // What --allow-older goes with; each refused before any forge read.
    let before = setup.forge.seen().len();
    let goes_with = "lsc update: --allow-older goes with an install or --dry-run";
    for (args, says) in [
        (&["--check", "--allow-older"][..], goes_with),
        (&["--allow-older", "--rollback"], goes_with),
        (&["--status", "--allow-older"], goes_with),
        (&["--auto", "--allow-older"], goes_with),
        (&["--background", "on", "--allow-older"], goes_with),
        (&["--verify-manifest", "m", "s", "--allow-older"], goes_with),
        (&["--allow-older", "--allow-older"], "lsc update: --allow-older is given twice"),
        (&["--allow-older=yes"], "lsc update: `--allow-older` takes no value"),
    ] {
        let refused = failed(&keyed(args));
        assert!(refused.contains(says), "{args:?}: {refused}");
    }
    assert_eq!(setup.forge.seen().len(), before, "a refused command read the forge");
}

/// Rule 5: with a release key, a release signed by a revoked key, or
/// whose signed `keys` lists one, is refused; an lsc with no key checks
/// nothing. A field lsc does not know is ignored, as every lsc before
/// `sequence` and `keys` ignores them.
#[test]
fn an_lsc_with_a_release_key_refuses_revoked_keys() {
    let setup = Setup::new("revoked");
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let (key_b, public_b) = release_key(&setup.work, "key-b");
    let (fp_a, fp_b) = (fingerprint(&key_a), fingerprint(&key_b));
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public_a}\nkey-b {public_b}\n")).unwrap();
    let revoked = setup.work.join("revoked-keys");
    std::fs::write(&revoked, format!("# revoked\r\nold-b {fp_b}\r\n\n")).unwrap();
    let keyed = |args: &[&str]| {
        let mut command = setup.command(args);
        command.env("LSC_UPDATE_RELEASE_KEYS", &keys).env("LSC_UPDATE_REVOKED_KEYS", &revoked);
        finish(command.spawn().unwrap())
    };
    let see = "(docs/update.md, \"Signed manifests\")";
    let a = Release::fake(A).ordered(1, &[&fp_a]);
    let listed = Release::fake(A).ordered(1, &[&fp_a, &fp_b]);
    let manifest = setup.work.join("lsc-a1a1a1a1.json");
    let sig = setup.work.join("lsc-a1a1a1a1.json.sig");
    let verify = |args: &[&str]| {
        let mut all = vec!["--verify-manifest", manifest.to_str().unwrap(), sig.to_str().unwrap()];
        all.extend(args);
        keyed(&all)
    };
    // `release`, served on main and written to the files --verify-manifest
    // reads, with `key`'s signature.
    let serve = |release: &Release, key: &Path| {
        setup.publish(&[release], Some(release));
        let text = release.manifest(&setup.assets);
        let signature = signed(key, "lsc-release", text.as_bytes());
        serve_signature(&setup, release, &signature);
        std::fs::write(&manifest, &text).unwrap();
        std::fs::write(&sig, &signature).unwrap();
    };

    // Signed by a revoked key: refused by each command that reads a release.
    serve(&a, &key_b);
    let by_revoked = format!(
        "release lsc-a1a1a1a1 is signed by the release key key-b ({fp_b}), which this lsc lists as revoked (old-b), so lsc refuses it {see}"
    );
    for args in [&["--check"][..], &[], &["--dry-run"]] {
        let refused = failed(&keyed(args));
        assert!(refused.contains(&by_revoked), "{args:?}: {refused}");
    }
    assert!(failed(&verify(&[])).contains(&by_revoked));
    // Without the revoked list, key-b's signature verifies.
    let output = finish(setup.command(&["--check"]).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    assert!(succeeded(&output).contains("verifies with the release key key-b"));

    // Signed by a key that is not revoked, but its signed `keys` lists one.
    serve(&listed, &key_a);
    let lists_revoked = format!(
        "release lsc-a1a1a1a1's signed `keys` lists {fp_b}, which this lsc lists as revoked (old-b), so lsc refuses it: no release that trusts a revoked key installs {see}"
    );
    for args in [&["--check"][..], &[], &["--dry-run"]] {
        let refused = failed(&keyed(args));
        assert!(refused.contains(&lists_revoked), "{args:?}: {refused}");
    }
    assert!(failed(&verify(&[])).contains(&lists_revoked));
    assert_eq!(setup.asset_downloads(), 0, "a refused release was downloaded");
    assert!(setup.current().is_none());

    // With no release key, the revoked list checks nothing.
    let output =
        finish(setup.command(&["--check"]).env("LSC_UPDATE_REVOKED_KEYS", &revoked).spawn().unwrap());
    assert!(succeeded(&output).contains("signature: not checked"));

    // key-a's signature, and keys that list key-a only: it installs, and
    // --check and --verify-manifest print its sequence and keys.
    serve(&a, &key_a);
    let check = succeeded(&keyed(&["--check"]));
    assert!(check.contains(&format!("\nsequence: 1\nkeys: {fp_a}\n")), "{check}");
    let signature = format!("signature: {} verifies with the release key key-a", sig.display());
    assert_eq!(succeeded(&verify(&[])), verified_lines(&a, &signature));
    succeeded(&keyed(&[]));
    assert_eq!(setup.current().as_deref(), Some(A));
    let both = Release::fake(A).ordered(9223372036854775807, &[&fp_a, &fp_a]);
    serve(&both, &key_a);
    assert_eq!(succeeded(&verify(&[])), verified_lines(&both, &signature));
    assert!(verified_lines(&both, &signature).contains(&format!("\nkeys: {fp_a} {fp_a}\n")));

    // A field this lsc does not know is ignored.
    let text = a
        .manifest(&setup.assets)
        .replace("\"schema\": 1,", "\"schema\": 1,\n  \"later\": {\"a\": [1, \"b\"]},");
    std::fs::write(&manifest, &text).unwrap();
    std::fs::write(&sig, signed(&key_a, "lsc-release", text.as_bytes())).unwrap();
    assert_eq!(succeeded(&verify(&[])), verified_lines(&a, &signature));
    // A malformed `sequence` or `keys` refuses the manifest.
    for (field, says) in [
        (
            "\"sequence\": -1,",
            "the release manifest's `sequence` is not a whole number from 0 to 9223372036854775807",
        ),
        (
            "\"sequence\": 9223372036854775808,",
            "the release manifest's `sequence` is not a whole number from 0 to 9223372036854775807",
        ),
        (
            "\"keys\": [\"MD5:00\"],",
            "the release manifest's `keys` has an entry that is not a key fingerprint, `SHA256:<base64>`",
        ),
        ("\"keys\": {},", "the release manifest's `keys` is not a list"),
    ] {
        let text = Release::fake(A)
            .manifest(&setup.assets)
            .replace("\"schema\": 1,", &format!("\"schema\": 1, {field}"));
        std::fs::write(&manifest, &text).unwrap();
        std::fs::write(&sig, signed(&key_a, "lsc-release", text.as_bytes())).unwrap();
        let refused = failed(&verify(&[]));
        assert!(refused.contains(says), "{field}: {refused}");
    }

    // The lists from the environment are for another forge only, each read
    // whole, and at most 64 KiB.
    serve(&a, &key_a);
    record_source(&setup);
    let default = finish(
        setup
            .command(&["--check"])
            .env_remove("LSC_UPDATE_RELEASE_KEYS")
            .env("LSC_UPDATE_REVOKED_KEYS", &revoked)
            .spawn()
            .unwrap(),
    );
    let refused = failed(&default);
    assert!(
        refused.contains("LSC_UPDATE_REVOKED_KEYS is for a forge other than the recorded one: releases from the recorded forge are checked against lsc's own revoked keys"),
        "{refused}"
    );
    std::fs::remove_file(setup.root.join("source")).unwrap();
    for (n, text) in [
        format!("old-b {fp_b} extra\n"),
        format!("old-b {fp_b}\nold-b {fp_a}\n"),
        format!("{fp_b}\n"),
        format!("old-b {public_b}\n"),
        "old-b SHA256:szgTUBOxTO74YP7UUJXMr71Joi6/IWCNr4P1DHIQWwJ\n".to_string(),
    ]
    .iter()
    .enumerate()
    {
        std::fs::write(&revoked, text).unwrap();
        let refused = failed(&keyed(&["--check"]));
        let line = if n == 1 { 2 } else { 1 };
        assert!(
            refused.contains(&format!(
                "LSC_UPDATE_REVOKED_KEYS ({}): line {line} is not `<name> SHA256:<base64>` with a new name",
                revoked.display()
            )),
            "list {n}: {refused}"
        );
    }
    std::fs::write(&revoked, vec![b'#'; 64 * 1024 + 1]).unwrap();
    let refused = failed(&keyed(&["--check"]));
    assert!(
        refused
            .contains(&format!("LSC_UPDATE_REVOKED_KEYS ({}) is larger than 65536 bytes", revoked.display())),
        "{refused}"
    );
    std::fs::remove_file(&revoked).unwrap();
    let refused = failed(&keyed(&["--check"]));
    assert!(
        refused.contains(&format!("cannot read LSC_UPDATE_REVOKED_KEYS ({}): ", revoked.display())),
        "{refused}"
    );
    let mut big = format!("key-a {public_a}\n").into_bytes();
    big.resize(64 * 1024 + 1, b'\n');
    std::fs::write(&keys, big).unwrap();
    let output = finish(setup.command(&["--check"]).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let refused = failed(&output);
    assert!(
        refused.contains(&format!("LSC_UPDATE_RELEASE_KEYS ({}) is larger than 65536 bytes", keys.display())),
        "{refused}"
    );
}

/// The commit of the release under the compiler's old name in the tests
/// that lsc update refuses it.
const OLD_NAME_COMMIT: &str = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";

/// A release target that is not this machine's.
fn other_target() -> &'static str {
    if TARGET == "x86_64-unknown-linux-gnu" { "aarch64-apple-darwin" } else { "x86_64-unknown-linux-gnu" }
}

/// A release under the compiler's old name, tagged `lsc2-<8 hex>` (docs/update.md),
/// which lsc update refuses: never downloaded or run.
fn old_name_release() -> Release {
    let mut release = Release::of(OLD_NAME_COMMIT, OLD_NAME_COMMIT, b"an old lsc that never runs".to_vec());
    release.stream = "lsc2";
    release
}

#[test]
fn check_target_checks_another_targets_asset() {
    let setup = Setup::new("check-target");
    let other = other_target();
    let other_sha = "c".repeat(64);
    let mut a = Release::fake(A);
    a.others = vec![(other.to_string(), other_sha.clone())];
    setup.publish(&[&a], Some(&a));

    // Another target's asset: its own url and hash-list line; every other
    // line as without --target, apart from `this machine:` and the needs.
    let plain = succeeded(&setup.run(&["--check"]));
    let named = succeeded(&setup.run(&["--check", "--version", "lsc-a1a1a1a1", "--target", other]));
    assert!(named.contains(&format!("\nchecked for: {other} (named by --target)\n")), "{named}");
    assert!(!named.contains("this machine:"), "{named}");
    assert!(named.contains(&format!(
        "\nurl: {}/owner/lightscript/releases/download/lsc-a1a1a1a1/lsc-{other}\n",
        setup.assets.origin
    )));
    assert!(named.contains(&format!(
        "\nrelease-hashes/lsc.sha256: its line for lsc-{other} of lsc-a1a1a1a1 matches the manifest\n"
    )));
    let kept = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| {
                !["this machine:", "checked for:", "url:", "needs ", "release-hashes/", "release:"]
                    .iter()
                    .any(|start| line.starts_with(start))
            })
            .map(str::to_string)
            .collect()
    };
    assert_eq!(kept(&plain), kept(&named));
    assert!(
        named.contains("\nsignature: none (main has no release-hashes/releases/lsc-a1a1a1a1.json.sig)\n")
    );
    assert!(succeeded(&setup.run(&["--check", &format!("--target={other}")])).contains("checked for:"));

    // The hash list's line for that target must match the manifest.
    let list =
        format!("{}  lsc-{TARGET}  lsc-a1a1a1a1\n{}  lsc-{other}  lsc-a1a1a1a1\n", a.sha256, "e".repeat(64));
    setup.forge.route(&format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}"), ok(list));
    let refused = failed(&setup.run(&["--check", "--target", other]));
    assert!(
        refused.contains(&format!(
            "the manifest gives lsc-{other} of lsc-a1a1a1a1 the sha256 {other_sha}, and release-hashes/lsc.sha256 gives {}",
            "e".repeat(64)
        )),
        "{refused}"
    );
    succeeded(&setup.run(&["--check"]));
    setup.publish(&[&a], Some(&a));

    // An unavailable target, and one the manifest does not list.
    let refused = failed(&setup.run(&["--check", "--target", "riscv64gc-unknown-linux-gnu"]));
    assert!(
        refused.contains("release lsc-a1a1a1a1 has no riscv64gc-unknown-linux-gnu build: no build host"),
        "{refused}"
    );
    let refused = failed(&setup.run(&["--check", "--target", "mips-unknown-linux-gnu"]));
    assert!(refused.contains("release lsc-a1a1a1a1 lists no mips-unknown-linux-gnu build"), "{refused}");

    // With a release key, --target needs a signature too.
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public_a}\n")).unwrap();
    let keyed =
        |args: &[&str]| finish(setup.command(args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let args = ["--check", "--version", "lsc-a1a1a1a1", "--target", other];
    let refused = failed(&keyed(&args));
    assert!(
        refused.contains("release lsc-a1a1a1a1 is not signed: main has no release-hashes/releases/lsc-a1a1a1a1.json.sig, and this lsc requires a signature by one of its release keys (key-a)"),
        "{refused}"
    );
    serve_signature(&setup, &a, &signed(&key_a, "lsc-release", a.manifest(&setup.assets).as_bytes()));
    let out = succeeded(&keyed(&args));
    assert!(
        out.contains(
            "\nsignature: release-hashes/releases/lsc-a1a1a1a1.json.sig verifies with the release key key-a\n"
        ),
        "{out}"
    );

    // What the flags go with; each refused before any forge read.
    let before = setup.forge.seen().len();
    // The compiler's old name, `lsc2-<8 hex>`, names no release now.
    let old_name = "lsc update: --version takes 8 to 40 lowercase hex of a commit, or a tag `lsc-<8 hex>`, not `lsc2-c3c3c3c3`";
    for (args, says) in [
        (&["--target", other][..], "lsc update: --target goes with --check only"),
        (&["--dry-run", "--target", other], "lsc update: --target goes with --check only"),
        (
            &["--check", "--target", "../x"],
            "lsc update: --target takes a release target, such as x86_64-unknown-linux-gnu, not `../x`",
        ),
        (&["--check", "--target", other, "--target", other], "lsc update: --target is given twice"),
        (&["--check", "--target"], "lsc update: --target takes a release target"),
        (&["--version", "lsc2-c3c3c3c3"], old_name),
        (&["--dry-run", "--version", "lsc2-c3c3c3c3"], old_name),
        (&["--check", "--version", "lsc2-c3c3c3c3"], old_name),
        (
            &["--check", "--version", "lsc-c3c3"],
            "lsc update: --version takes 8 to 40 lowercase hex of a commit, or a tag `lsc-<8 hex>`, not `lsc-c3c3`",
        ),
    ] {
        let refused = failed(&setup.run(args));
        assert!(refused.contains(says), "{args:?}: {refused}");
    }
    let mut pin = setup.lsc();
    pin.args(["pin", "upgrade", "--to", "lsc2-c3c3c3c3"]);
    let refused = failed(&finish(pin.spawn().unwrap()));
    assert!(
        refused.contains(
            "lsc pin upgrade: --to takes 8 to 40 lowercase hex of a commit, or a tag `lsc-<8 hex>`, not `lsc2-c3c3c3c3`"
        ),
        "{refused}"
    );
    assert_eq!(setup.forge.seen().len(), before, "a refused command read the forge");
    assert_eq!(setup.asset_downloads(), 0);
    assert!(setup.current().is_none());
}

/// What `--verify-manifest` prints for `release`, with its `signature:`
/// line.
fn verified_lines(release: &Release, signature: &str) -> String {
    let mut out = format!(
        "release: {}\ncommit: {}\nversion: {}\n{}{signature}\n",
        release.tag(),
        release.commit,
        release.version,
        order_lines(release),
    );
    out += &format!(
        "target {TARGET}: available, {}, {} bytes, sha256 {}\n",
        release.asset(),
        release.bytes,
        release.sha256
    );
    for (target, sha256) in &release.others {
        out += &format!(
            "target {target}: available, {}-{target}, {} bytes, sha256 {sha256}\n",
            release.stream, release.bytes
        );
    }
    out + "target riscv64gc-unknown-linux-gnu: unavailable: no build host\n"
}

/// The `sequence:` and `keys:` lines that `--check` and `--verify-manifest`
/// print for `release`, after its `version:` line.
fn order_lines(release: &Release) -> String {
    let sequence = release.sequence.map_or("none".to_string(), |n| n.to_string());
    let keys = match &release.keys {
        Some(keys) if !keys.is_empty() => keys.join(" "),
        _ => "none".to_string(),
    };
    format!("sequence: {sequence}\nkeys: {keys}\n")
}

#[test]
fn verify_manifest_with_no_release_key_warns_and_prints_each_target() {
    let setup = Setup::new("verify-unsigned");
    let mut a = Release::of(A, A, b"an lsc that never runs".to_vec());
    a.others = vec![(other_target().to_string(), "c".repeat(64))];
    let manifest = setup.work.join("lsc-a1a1a1a1.json");
    std::fs::write(&manifest, a.manifest(&setup.assets)).unwrap();
    let sig = setup.work.join("lsc-a1a1a1a1.json.sig");
    // Every forge read refuses a token file open to others: --verify-manifest
    // reads no token.
    std::fs::set_permissions(&setup.token_file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let verify = |manifest: &Path, sig: &Path| {
        setup.run(&["--verify-manifest", manifest.to_str().unwrap(), sig.to_str().unwrap()])
    };
    let see = "(docs/update.md, \"Signed manifests\")";

    let output = verify(&manifest, &sig);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    let signature = format!("signature: none (there is no file {})", sig.display());
    assert_eq!(succeeded(&output), verified_lines(&a, &signature));
    assert_eq!(
        said,
        format!(
            "warning: release lsc-a1a1a1a1 is not signed: there is no file {}, so only where the file came from vouches for it {see}\n",
            sig.display()
        )
    );

    // A signature, which this lsc has no key to check.
    std::fs::write(&sig, "-----BEGIN SSH SIGNATURE-----\nnot one\n-----END SSH SIGNATURE-----\n").unwrap();
    let output = verify(&manifest, &sig);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    let signature =
        format!("signature: not checked (this lsc trusts no release key to check {} with)", sig.display());
    assert_eq!(succeeded(&output), verified_lines(&a, &signature));
    assert!(
        said.contains(&format!(
            "warning: release lsc-a1a1a1a1 has a signature, {}, but this lsc trusts no release key to check it with, so only where the file came from vouches for it {see}",
            sig.display()
        )),
        "{said}"
    );

    // A signature that cannot be read.
    let folder = setup.work.join("a-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let output = verify(&manifest, &folder);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    let signature =
        format!("signature: not checked (this lsc trusts no release key to check {} with)", folder.display());
    assert_eq!(succeeded(&output), verified_lines(&a, &signature));
    assert!(
        said.contains(&format!(
            "warning: release lsc-a1a1a1a1 may have a signature, {folder}, which lsc cannot read ({folder} is not a regular file), and this lsc trusts no release key to check it with",
            folder = folder.display()
        )),
        "{said}"
    );
    // A manifest under the compiler's old name, `lsc2-<8 hex>`: refused.
    let old = old_name_release();
    let old_manifest = setup.work.join("lsc2-c3c3c3c3.json");
    std::fs::write(&old_manifest, old.manifest(&setup.assets)).unwrap();
    let refused = failed(&verify(&old_manifest, &sig));
    assert!(refused.contains("the release manifest's tag `lsc2-c3c3c3c3` is not lsc-c3c3c3c3"), "{refused}");

    // No manifest; one that is not a manifest; one too large: refused.
    let missing = setup.work.join("missing.json");
    let refused = failed(&verify(&missing, &sig));
    assert!(refused.contains(&format!("there is no file {}", missing.display())), "{refused}");
    let junk = setup.work.join("junk.json");
    std::fs::write(&junk, "{\"schema\": 1}").unwrap();
    assert!(failed(&verify(&junk, &sig)).contains("the release manifest has no string `version`"));
    std::fs::write(&junk, vec![b' '; 1024 * 1024 + 1]).unwrap();
    let refused = failed(&verify(&junk, &sig));
    assert!(refused.contains(&format!("{} is larger than 1048576 bytes", junk.display())), "{refused}");

    // What the flag goes with.
    let (m, s) = (manifest.to_str().unwrap(), sig.to_str().unwrap());
    let joined = format!("--verify-manifest={m}");
    let takes_two = "lsc update: --verify-manifest takes two files, <manifest> and <sig>";
    for (args, says) in [
        (&["--verify-manifest", m][..], takes_two.to_string()),
        (&[joined.as_str(), s], format!("{takes_two}, as two arguments")),
        (
            &["--verify-manifest", m, s, "--check"],
            "lsc update takes one of --check, --dry-run, --rollback, --status, --background, --auto and --verify-manifest".to_string(),
        ),
        (
            &["--verify-manifest", m, s, "--version", "lsc-a1a1a1a1"],
            "lsc update: --version goes with an install, --check or --dry-run".to_string(),
        ),
        (&["--verify-manifest", m, s, "--target", TARGET], "lsc update: --target goes with --check only".to_string()),
    ] {
        let refused = failed(&setup.run(args));
        assert!(refused.contains(&says), "{args:?}: {refused}");
    }
    assert_eq!(setup.forge.seen(), Vec::<String>::new(), "--verify-manifest read the forge");
    assert_eq!(setup.asset_downloads(), 0);
}

#[test]
fn verify_manifest_with_a_release_key_requires_its_signature() {
    let setup = Setup::new("verify-signed");
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public_a}\n")).unwrap();
    let verify = |manifest: &Path, sig: &Path| {
        let args = ["--verify-manifest", manifest.to_str().unwrap(), sig.to_str().unwrap()];
        finish(setup.command(&args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap())
    };
    let a = Release::of(A, A, b"an lsc that never runs".to_vec());
    let b = Release::of(B, B, b"another lsc that never runs".to_vec());
    let text = a.manifest(&setup.assets);
    let manifest = setup.work.join("lsc-a1a1a1a1.json");
    std::fs::write(&manifest, &text).unwrap();
    let sig = setup.work.join("lsc-a1a1a1a1.json.sig");
    let see = "(docs/update.md, \"Signed manifests\")";

    // No signature file: refused, with nothing on stdout.
    let output = verify(&manifest, &sig);
    let refused = failed(&output);
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        refused.contains(&format!(
            "release lsc-a1a1a1a1 is not signed: there is no file {}, and this lsc requires a signature by one of its release keys (key-a) {see}",
            sig.display()
        )),
        "{refused}"
    );
    // Not an SSH signature; another key's; another manifest's; another
    // namespace's: each refused.
    let wrong = [
        "not a signature\n".to_string(),
        signed(&release_key(&setup.work, "key-c").0, "lsc-release", text.as_bytes()),
        signed(&key_a, "lsc-release", b.manifest(&setup.assets).as_bytes()),
        signed(&key_a, "lightscript-package", text.as_bytes()),
    ];
    for (n, wrong) in wrong.iter().enumerate() {
        std::fs::write(&sig, wrong).unwrap();
        let output = verify(&manifest, &sig);
        let refused = failed(&output);
        assert!(output.stdout.is_empty());
        let want = if n == 0 {
            format!("{} is not an SSH signature, so lsc refuses release lsc-a1a1a1a1", sig.display())
        } else {
            format!(
                "{} does not verify with any release key this lsc trusts (key-a), so lsc refuses release lsc-a1a1a1a1; after a change of release keys, install the release that added the new key first {see}",
                sig.display()
            )
        };
        assert!(refused.contains(&want), "signature {n}: {refused}");
    }
    // A signature that cannot be read: refused.
    let folder = setup.work.join("a-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let refused = failed(&verify(&manifest, &folder));
    assert!(refused.contains(&format!("{} is not a regular file", folder.display())), "{refused}");

    // key-a's signature: verified, with no warning.
    std::fs::write(&sig, signed(&key_a, "lsc-release", text.as_bytes())).unwrap();
    let output = verify(&manifest, &sig);
    let signature = format!("signature: {} verifies with the release key key-a", sig.display());
    assert_eq!(succeeded(&output), verified_lines(&a, &signature));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    // The manifest changed after it was signed, by one byte: refused.
    std::fs::write(&manifest, format!("{text} ")).unwrap();
    assert!(failed(&verify(&manifest, &sig)).contains("does not verify with any release key"));
    std::fs::write(&manifest, &text).unwrap();
    // A manifest under the compiler's old name, `lsc2-<8 hex>`, signed by
    // key-a: refused all the same.
    let old = old_name_release();
    let old_text = old.manifest(&setup.assets);
    let old_manifest = setup.work.join("lsc2-c3c3c3c3.json");
    std::fs::write(&old_manifest, &old_text).unwrap();
    let old_sig = setup.work.join("lsc2-c3c3c3c3.json.sig");
    std::fs::write(&old_sig, signed(&key_a, "lsc-release", old_text.as_bytes())).unwrap();
    let refused = failed(&verify(&old_manifest, &old_sig));
    assert!(refused.contains("the release manifest's tag `lsc2-c3c3c3c3` is not lsc-c3c3c3c3"), "{refused}");

    // The recorded forge takes lsc's own keys only, here too.
    let args = ["--verify-manifest", manifest.to_str().unwrap(), sig.to_str().unwrap()];
    record_source(&setup);
    let output = finish(setup.command(&args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    assert!(failed(&output).contains("LSC_UPDATE_RELEASE_KEYS is for a forge other than the recorded one"));
    std::fs::remove_file(setup.root.join("source")).unwrap();
    assert_eq!(setup.forge.seen(), Vec::<String>::new(), "--verify-manifest read the forge");
}

/// A file whose size misleads: /proc/kallsyms gives 0 and holds megabytes.
/// `--verify-manifest` bounds the read itself, at one byte past 1 MiB, not
/// by the size the file gives, so it refuses it as too large, as a
/// manifest and as a signature.
#[cfg(target_os = "linux")]
#[test]
fn verify_manifest_bounds_a_read_whose_size_misleads() {
    let proc_file = Path::new("/proc/kallsyms");
    let given = std::fs::metadata(proc_file).map(|meta| meta.len()).ok();
    let held = std::fs::read(proc_file).map(|bytes| bytes.len()).unwrap_or(0);
    if given != Some(0) || held <= 1024 * 1024 {
        eprintln!("skipped: /proc/kallsyms gives {given:?} for {held} bytes here");
        return;
    }
    let setup = Setup::new("verify-misleads");
    let sig = setup.work.join("none.sig");
    let refused = failed(&setup.run(&["--verify-manifest", "/proc/kallsyms", sig.to_str().unwrap()]));
    assert!(refused.contains("/proc/kallsyms is larger than 1048576 bytes"), "{refused}");
    let a = Release::of(A, A, b"an lsc that never runs".to_vec());
    let manifest = setup.work.join("lsc-a1a1a1a1.json");
    std::fs::write(&manifest, a.manifest(&setup.assets)).unwrap();
    let output = setup.run(&["--verify-manifest", manifest.to_str().unwrap(), "/proc/kallsyms"]);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    succeeded(&output);
    assert!(
        said.contains("may have a signature, /proc/kallsyms, which lsc cannot read (/proc/kallsyms is larger than 1048576 bytes)"),
        "{said}"
    );
}

/// A fake aws CLI for the S3 tests (docs/update.md, "Release assets on
/// S3"): a /bin/sh script written at test time, which `lsc update` runs
/// through LSC_UPDATE_AWS. It appends its words to `aws.log`, refuses
/// (exit 93) when its environment holds an AWS key or AWS_PROFILE, and then
/// runs `body` with `$out` the file to write (aws's last word).
struct FakeS3 {
    aws: PathBuf,
    log: PathBuf,
    config: PathBuf,
}

impl FakeS3 {
    fn new(setup: &Setup, body: &str) -> FakeS3 {
        // A folder of its own, so two fakes of one test never share a
        // script or a log.
        let dir = fresh_dir(&format!("s3-{}", setup.work.file_name().unwrap().to_string_lossy()));
        let log = dir.join("aws.log");
        let aws = dir.join("aws");
        let script = format!(
            "#!/bin/sh\nfor a; do out=$a; done\necho \"$* | config=$AWS_CONFIG_FILE\" >> '{log}'\n\
             if env | grep -q -E '^(AWS_PROFILE|AWS_ACCESS_KEY_ID|AWS_SECRET_ACCESS_KEY|AWS_SESSION_TOKEN)='; then echo 'key in env' >&2; exit 93; fi\n\
             if [ \"$AWS_SHARED_CREDENTIALS_FILE\" != /dev/null ] || [ \"$BOTO_CONFIG\" != /dev/null ] || [ \"$AWS_EC2_METADATA_DISABLED\" != true ]; then echo 'another credential source is on' >&2; exit 94; fi\n\
             {body}\n",
            log = log.display()
        );
        std::fs::write(&aws, script).unwrap();
        std::fs::set_permissions(&aws, std::fs::Permissions::from_mode(0o755)).unwrap();
        let config = dir.join("aws-config");
        std::fs::write(&config, "[profile lsc-release-reader]\ncredential_process = /bin/false\n").unwrap();
        FakeS3 { aws, log, config }
    }

    /// A fake aws that writes `bytes` to its output file.
    fn serving(setup: &Setup, bytes: &[u8]) -> FakeS3 {
        let object = fresh_dir("s3-object").join("object");
        std::fs::write(&object, bytes).unwrap();
        FakeS3::new(setup, &format!("cp '{}' \"$out\"", object.display()))
    }

    /// `lsc update <args>` against the fake forge, reading S3 bucket
    /// `test-bucket` through this aws, with an AWS key and AWS_PROFILE in
    /// lsc's own environment that the aws child must not get.
    fn command(&self, setup: &Setup, args: &[&str]) -> Command {
        let mut command = setup.command(args);
        command
            .env("LSC_UPDATE_S3", "test-bucket")
            .env("LSC_UPDATE_AWS", &self.aws)
            .env("AWS_CONFIG_FILE", &self.config)
            .env("AWS_PROFILE", "not-the-reader")
            .env("AWS_ACCESS_KEY_ID", "fake-key-id");
        command
    }

    fn run(&self, setup: &Setup, args: &[&str]) -> std::process::Output {
        finish(self.command(setup, args).spawn().unwrap())
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(str::to_string).collect()
    }
}

fn stderr_of(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// An S3 hit: the asset comes from S3 and nothing from the forge's asset
/// host, and every check still runs on it (the install's --version and
/// smoke test pass on S3's bytes). aws gets the bucket, key, range,
/// region and the reader's profile, and no AWS key or AWS_PROFILE.
#[test]
fn s3_hit_installs_with_no_forge_download() {
    let setup = Setup::new("s3-hit");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let s3 = FakeS3::serving(&setup, &a.binary);
    let url = format!("s3://test-bucket/releases/lsc-a1a1a1a1/lsc-{TARGET}");

    let dry = s3.run(&setup, &["--dry-run"]);
    assert!(succeeded(&dry).contains("passed every check"));
    assert!(
        stderr_of(&dry).contains(&format!("lsc update: read {url} from S3 ({} bytes)", a.bytes)),
        "{}",
        stderr_of(&dry)
    );
    assert_eq!(setup.asset_downloads(), 0, "--dry-run downloaded from the forge on an S3 hit");

    let check = s3.run(&setup, &["--check"]);
    succeeded(&check);
    assert_eq!(s3.calls().len(), 1, "--check ran aws: {:?}", s3.calls());

    let install = s3.run(&setup, &[]);
    let said = succeeded(&install);
    assert!(said.contains(&format!("installed lsc {A} (lsc-a1a1a1a1)")), "{said}");
    assert!(!stderr_of(&install).contains("S3 MISS"), "{}", stderr_of(&install));
    assert_eq!(setup.asset_downloads(), 0, "the install downloaded from the forge on an S3 hit");
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(file_sha256(&setup.root.join("versions").join(A).join("lsc")), a.sha256);

    let calls = s3.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    let call = &calls[1];
    for words in [
        "s3api get-object --bucket test-bucket".to_string(),
        format!("--key releases/lsc-a1a1a1a1/lsc-{TARGET}"),
        format!("--range bytes=0-{}", a.bytes),
        "--region us-east-2".to_string(),
        "--profile lsc-release-reader".to_string(),
    ] {
        assert!(call.contains(&words), "aws got `{call}`, without `{words}`");
    }
    assert!(!call.contains("fake-key-id") && !call.contains(TOKEN), "{call}");
}

/// An S3 miss: one loud line on standard error, with fixed words (never
/// aws's own message, which can quote the credential helper), then the
/// forge download as before.
#[test]
fn s3_miss_falls_back_to_the_forge() {
    let setup = Setup::new("s3-miss");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let s3 = FakeS3::new(
        &setup,
        "echo 'partial' > \"$out\"\necho 'An error occurred (NoSuchKey) when calling the GetObject operation: helper said hunter2' >&2\nexit 254",
    );
    let install = s3.run(&setup, &[]);
    let said = succeeded(&install);
    assert!(said.contains(&format!("installed lsc {A}")), "{said}");
    let err = stderr_of(&install);
    let url = format!("s3://test-bucket/releases/lsc-a1a1a1a1/lsc-{TARGET}");
    assert!(
        err.contains(&format!(
            "lsc update: S3 MISS (not-found) for {url}: aws exit 254: S3 has no such object"
        )),
        "{err}"
    );
    assert!(err.contains("falling back to the forge"), "{err}");
    assert!(!err.contains("hunter2") && !err.contains("NoSuchKey"), "aws's message was copied:\n{err}");
    assert_eq!(setup.asset_downloads(), 1);
    assert_eq!(s3.calls().len(), 1);
    assert_eq!(file_sha256(&setup.root.join("versions").join(A).join("lsc")), a.sha256);
}

/// S3 bytes that are not the release's (a damaged or stale object) are
/// never installed: the update falls back to the forge, whose bytes pass
/// the same checks. Bytes of the right size but another sha256 too.
#[test]
fn wrong_s3_bytes_fall_back_to_the_forge() {
    let setup = Setup::new("s3-wrong");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let mut same_size = a.binary.to_vec();
    let last = same_size.len() - 1;
    same_size[last] ^= 0xff;
    for (name, bytes) in [("short", b"not an lsc".to_vec()), ("same size", same_size)] {
        let s3 = FakeS3::serving(&setup, &bytes);
        let dry = s3.run(&setup, &["--dry-run"]);
        let said = succeeded(&dry);
        assert!(said.contains("passed every check"), "{name}: {said}");
        let err = stderr_of(&dry);
        assert!(
            err.contains("S3 MISS (bad-bytes)") && err.contains("falling back to the forge"),
            "{name}: {err}"
        );
    }
    assert_eq!(setup.asset_downloads(), 2);
}

/// No aws installed, or no reader profile in the aws config (`AWS_CONFIG_FILE`,
/// else `$HOME/.aws/config`): a miss at once, before aws runs, and the forge
/// as before. Then a `$HOME/.aws/config` that has the profile: aws runs and
/// the asset comes from S3.
#[test]
fn no_aws_or_no_profile_falls_back_at_once() {
    let setup = Setup::new("s3-none");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let s3 = FakeS3::serving(&setup, &a.binary);

    let mut no_aws = s3.command(&setup, &["--dry-run"]);
    no_aws.env("LSC_UPDATE_AWS", setup.work.join("no-such-aws"));
    let output = finish(no_aws.spawn().unwrap());
    succeeded(&output);
    assert!(stderr_of(&output).contains("S3 MISS (no-aws)"), "{}", stderr_of(&output));

    let empty = setup.work.join("empty-aws-config");
    std::fs::write(&empty, "[profile someone-else]\nregion = us-east-2\n").unwrap();
    let mut no_profile = s3.command(&setup, &["--dry-run"]);
    no_profile.env("AWS_CONFIG_FILE", &empty);
    let output = finish(no_profile.spawn().unwrap());
    succeeded(&output);
    let err = stderr_of(&output);
    assert!(
        err.contains("S3 MISS (no-profile)") && err.contains("no aws profile lsc-release-reader"),
        "{err}"
    );

    assert_eq!(s3.calls().len(), 0, "aws ran: {:?}", s3.calls());
    assert_eq!(setup.asset_downloads(), 2);

    // A real host's path: no AWS_CONFIG_FILE, and the profile in
    // $HOME/.aws/config. A home without one misses; with one, aws runs and
    // the asset comes from S3.
    let home = setup.work.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut bare_home = s3.command(&setup, &["--dry-run"]);
    bare_home.env_remove("AWS_CONFIG_FILE").env("HOME", &home);
    let output = finish(bare_home.spawn().unwrap());
    succeeded(&output);
    assert!(stderr_of(&output).contains("S3 MISS (no-profile)"), "{}", stderr_of(&output));
    assert_eq!(s3.calls().len(), 0, "aws ran: {:?}", s3.calls());
    std::fs::create_dir_all(home.join(".aws")).unwrap();
    std::fs::copy(&s3.config, home.join(".aws/config")).unwrap();
    let mut home_config = s3.command(&setup, &["--dry-run"]);
    home_config.env_remove("AWS_CONFIG_FILE").env("HOME", &home);
    let output = finish(home_config.spawn().unwrap());
    succeeded(&output);
    assert!(stderr_of(&output).contains("from S3"), "{}", stderr_of(&output));
    assert_eq!(s3.calls().len(), 1, "{:?}", s3.calls());
    assert_eq!(setup.asset_downloads(), 3, "the bare home's miss downloads; the home config's hit does not");
}

/// LSC_UPDATE_S3=off reads the forge only, as does a forge other than the
/// default when the variable names no bucket; a bad bucket name or a
/// relative LSC_UPDATE_AWS is refused.
#[test]
fn s3_is_off_for_another_forge_and_with_off() {
    let setup = Setup::new("s3-off");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let s3 = FakeS3::serving(&setup, &a.binary);

    let mut off = s3.command(&setup, &["--dry-run"]);
    off.env("LSC_UPDATE_S3", "off");
    let output = finish(off.spawn().unwrap());
    succeeded(&output);
    assert!(!stderr_of(&output).contains("s3://"), "{}", stderr_of(&output));

    let mut unset = s3.command(&setup, &["--dry-run"]);
    unset.env_remove("LSC_UPDATE_S3");
    let output = finish(unset.spawn().unwrap());
    succeeded(&output);
    assert!(!stderr_of(&output).contains("s3://"), "{}", stderr_of(&output));
    assert_eq!(s3.calls().len(), 0, "aws ran: {:?}", s3.calls());
    assert_eq!(setup.asset_downloads(), 2);

    let mut bad = s3.command(&setup, &["--dry-run"]);
    bad.env("LSC_UPDATE_S3", "Not_A_Bucket");
    let refused = failed(&finish(bad.spawn().unwrap()));
    assert!(refused.contains("LSC_UPDATE_S3 must be `off` or an S3 bucket name"), "{refused}");
    let mut relative = s3.command(&setup, &["--dry-run"]);
    relative.env("LSC_UPDATE_AWS", "bin/aws");
    let refused = failed(&finish(relative.spawn().unwrap()));
    assert!(refused.contains("LSC_UPDATE_AWS must be an absolute path"), "{refused}");
}

/// The preflight accepts a supported subset of aws configuration and
/// rejects syntax it cannot interpret consistently with botocore before
/// starting aws. The plain reader head reads S3, from `$HOME/.aws/config`
/// and with an empty AWS_CONFIG_FILE: lsc treats an empty AWS_CONFIG_FILE
/// as unset and passes its selected path explicitly to aws, which gets
/// that path. The fake checks the selected environment variables and the
/// three credential-provider disable settings; it does not parse aws
/// configuration or resolve credentials. A profile with no
/// credential_process or another credential source, a second reader head
/// (quoted or `profileX` alias, or plain), a bare CR, U+00A0 indentation,
/// an indented line in the reader's section, and a config path holding
/// `$` or `~` (each with distinct literal and expanded files, the child's
/// USER fixed) all miss before aws runs.
#[test]
fn the_aws_config_preflight_takes_a_supported_subset() {
    let setup = Setup::new("s3-config");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let s3 = FakeS3::serving(&setup, &a.binary);
    let home = setup.work.join("config-home");
    std::fs::create_dir_all(home.join(".aws")).unwrap();
    std::fs::write(
        home.join(".aws/credentials"),
        "[lsc-release-reader]\naws_access_key_id = fake-key-id\naws_secret_access_key = fake\n",
    )
    .unwrap();
    let run_in = |config_file: Option<&str>, home: &std::path::Path, cwd: Option<&std::path::Path>| {
        let mut command = s3.command(&setup, &["--dry-run"]);
        command.env("HOME", home).env("USER", "lsc-fixture");
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        match config_file {
            Some(value) => command.env("AWS_CONFIG_FILE", value),
            None => command.env_remove("AWS_CONFIG_FILE"),
        };
        let output = finish(command.spawn().unwrap());
        succeeded(&output);
        stderr_of(&output)
    };
    let run = |config_file: Option<&str>| run_in(config_file, &home, None);
    let good = "[profile lsc-release-reader]\ncredential_process = /bin/false\n";
    let keys =
        "[profile lsc-release-reader]\naws_access_key_id = fake-key-id\naws_secret_access_key = fake\n";

    // The plain head, with white space after it, reads S3 from
    // $HOME/.aws/config and with an empty AWS_CONFIG_FILE; aws gets the
    // path lsc checked.
    let mut hits = 0;
    std::fs::write(
        home.join(".aws/config"),
        "[default]\nregion = us-east-1\n[profile lsc-release-reader]  \ncredential_process = /bin/false\nregion = us-east-2\n",
    )
    .unwrap();
    for config_file in [None, Some("")] {
        let err = run(config_file);
        assert!(err.contains("from S3"), "{config_file:?}: {err}");
        hits += 1;
        let expected = format!("config={}", home.join(".aws/config").display());
        assert!(s3.calls().last().unwrap().ends_with(&expected), "{:?}", s3.calls());
    }

    for (what, section) in [
        ("header only", "[profile lsc-release-reader]\n".to_string()),
        ("no credential_process", "[profile lsc-release-reader]\nregion = us-east-2\n".to_string()),
        ("a key beside the helper", format!("{good}aws_access_key_id = fake-key-id\n")),
        ("a role", format!("{good}role_arn = arn:aws:iam::1:role/x\n")),
        (
            "instance metadata",
            "[profile lsc-release-reader]\ncredential_source = Ec2InstanceMetadata\n".to_string(),
        ),
        ("a second plain head for the reader", format!("{good}{keys}")),
        ("a quoted name alias", format!("{good}{}", keys.replace("lsc-release-reader", "\"lsc-release-reader\""))),
        ("a partly quoted name alias", format!("{good}{}", keys.replace("reader]", "\"reader\"]"))),
        ("a profileX alias", format!("{good}{}", keys.replace("[profile ", "[profileX "))),
        ("a bare CR", format!("{good}\r{}", keys.replace('\n', "\r"))),
        (
            "U+00A0 indentation",
            format!(
                "[other]\n a = 1\n{good}\u{a0}[profile lsc-release-reader]\n\u{a0}aws_access_key_id = fake-key-id\n\u{a0}aws_secret_access_key = fake\n"
            ),
        ),
        ("a [DEFAULT] section", format!("[DEFAULT]\nregion = us-east-2\n{good}")),
        ("a nested block", format!("{good}s3 =\n  addressing_style = path\n")),
        ("a continued value", format!("{good}  aws_access_key_id = fake-key-id\n")),
        (
            "an indented key after the header",
            "[profile lsc-release-reader]\n  aws_access_key_id = fake-key-id\ncredential_process = /bin/false\n"
                .to_string(),
        ),
    ] {
        std::fs::write(home.join(".aws/config"), &section).unwrap();
        let err = run(None);
        assert!(err.contains("S3 MISS (bad-profile)"), "{what}: {err}");
    }

    // Config paths aws would expand again miss before aws runs, though the
    // literal file holds a good profile and the file aws would open holds
    // static keys for the reader.
    std::fs::write(home.join(".aws/config"), keys).unwrap();
    let cwd = setup.work.join("config-cwd");
    for literal in ["$HOME/.aws/config", "~/cfg/aws"] {
        std::fs::create_dir_all(cwd.join(literal).parent().unwrap()).unwrap();
        std::fs::write(cwd.join(literal), good).unwrap();
    }
    std::fs::create_dir_all(home.join("cfg")).unwrap();
    std::fs::write(home.join("cfg/aws"), keys).unwrap();
    let absolute = format!("{}/$HOME/.aws/config", cwd.display());
    // Expanding `absolute` replaces only `$HOME` and keeps the cwd prefix.
    let absolute_expanded = cwd.join(home.strip_prefix("/").unwrap()).join(".aws/config");
    std::fs::create_dir_all(absolute_expanded.parent().unwrap()).unwrap();
    std::fs::write(&absolute_expanded, keys).unwrap();
    for config_file in ["$HOME/.aws/config", absolute.as_str(), "~/cfg/aws"] {
        let err = run_in(Some(config_file), &home, Some(&cwd));
        assert!(err.contains("S3 MISS (bad-config)"), "{config_file}: {err}");
    }
    // A HOME holding `$` makes $HOME/.aws/config such a path too.
    let dollar_home = setup.work.join("home$USER");
    std::fs::create_dir_all(dollar_home.join(".aws")).unwrap();
    std::fs::write(dollar_home.join(".aws/config"), good).unwrap();
    // With USER fixed in the child's environment, aws would open this one.
    let dollar_expanded = setup.work.join("homelsc-fixture/.aws");
    std::fs::create_dir_all(&dollar_expanded).unwrap();
    std::fs::write(dollar_expanded.join("config"), keys).unwrap();
    let err = run_in(None, &dollar_home, None);
    assert!(err.contains("S3 MISS (bad-config)"), "HOME with $: {err}");

    assert_eq!(s3.calls().len(), hits, "aws ran for a rejected config: {:?}", s3.calls());
    assert!(!s3.calls().iter().any(|call| call.contains("fake-key-id")));
}

/// No file at the destination of an S3 read outlives a miss: while the
/// forge's download is held, after a miss whose aws wrote a partial file
/// and after S3 bytes that are not the release's, staging holds no `lsc`.
/// A destination lsc cannot remove stops the update before any forge
/// download.
#[test]
fn an_s3_miss_leaves_no_file_for_the_forge_download() {
    let setup = Setup::new("s3-clean");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let asset = format!("/owner/lightscript/releases/download/{}/{}", a.tag(), a.asset());
    let staged = || -> Vec<PathBuf> {
        std::fs::read_dir(setup.root.join("staging"))
            .map(|dir| {
                dir.flatten()
                    .flat_map(|e| [e.path().join("download"), e.path().join("lsc")])
                    .filter(|p| p.exists())
                    .collect()
            })
            .unwrap_or_default()
    };

    let partial = FakeS3::new(
        &setup,
        "echo 'partial' > \"$out\"\necho 'An error occurred (NoSuchKey) when calling the GetObject operation: x' >&2\nexit 254",
    );
    let wrong = setup.work.join("wrong-object");
    std::fs::write(&wrong, b"not the release").unwrap();
    let mut downloads = 0;
    for (what, s3) in [
        ("a miss", &partial),
        ("wrong bytes", &FakeS3::new(&setup, &format!("cp '{}' \"$out\"", wrong.display()))),
    ] {
        setup.assets.hold(Some(&asset));
        let child = s3.command(&setup, &[]).spawn().unwrap();
        downloads += 1;
        wait_until("the forge download", || setup.assets.seen().len() == downloads);
        assert_eq!(staged(), Vec::<PathBuf>::new(), "{what}: a file was left for the forge download");
        setup.assets.hold(None);
        let output = finish(child);
        succeeded(&output);
        assert!(stderr_of(&output).contains("S3 MISS"), "{what}: {}", stderr_of(&output));
        assert_eq!(setup.current().as_deref(), Some(A));
        assert_eq!(file_sha256(&setup.root.join("versions").join(A).join("lsc")), a.sha256);
        std::fs::remove_dir_all(setup.root.join("versions").join(A)).unwrap();
        std::fs::remove_file(setup.root.join("current")).unwrap();
    }

    let stuck = FakeS3::new(&setup, "mkdir \"$out\" && echo x > \"$out/x\"");
    let output = finish(stuck.command(&setup, &["--dry-run"]).spawn().unwrap());
    let refused = failed(&output);
    assert!(refused.contains("cannot remove"), "{refused}");
    assert_eq!(setup.asset_downloads(), downloads, "the forge download ran after a failed removal");
}

/// Bytes from S3 that match the manifest still pass every later check:
/// a wrong header, a wrong `--version` and a failing smoke test are
/// refused as they are for the forge's bytes, the current version stays,
/// and the forge is not tried again.
#[test]
fn an_s3_hit_still_takes_the_header_version_and_smoke_checks() {
    let setup = Setup::new("s3-checks");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&setup.run(&[]));
    let b = Release::fake(B);
    setup.publish(&[&a, &b], Some(&b));
    let s3 = FakeS3::serving(&setup, &b.binary);
    let downloads = setup.asset_downloads();

    setup.fake_smoke_fails(true);
    let refused = failed(&s3.run(&setup, &[]));
    setup.fake_smoke_fails(false);
    assert!(refused.contains("the smoke test (`lsc run smoke.lsc`) failed"), "{refused}");
    setup.fake_version_only_in(Some("/nowhere/"));
    let refused = failed(&s3.run(&setup, &[]));
    setup.fake_version_only_in(None);
    assert!(refused.contains("printed `lsc wrong`"), "{refused}");
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.versions(), [A]);

    let mut binary = Release::fake(B).binary.to_vec();
    if binary.starts_with(b"\x7fELF") {
        binary[18] = if binary[18] == 62 { 183 } else { 62 };
        binary[19] = 0;
    } else {
        binary[4] = if binary[4] == 0x07 { 0x0c } else { 0x07 };
    }
    let foreign = Release::of(B, B, binary);
    setup.publish(&[&a, &foreign], Some(&foreign));
    let s3 = FakeS3::serving(&setup, &foreign.binary);
    let refused = failed(&finish(s3.command(&setup, &[]).spawn().unwrap()));
    assert!(refused.contains(&format!("is not a {TARGET} binary")), "{refused}");
    assert_eq!(setup.current().as_deref(), Some(A));
    assert_eq!(setup.versions(), [A]);
    assert_eq!(setup.asset_downloads(), downloads, "an S3 hit that failed a check tried the forge");
}

#[test]
fn a_branch_named_like_a_commit_does_not_change_the_on_main_check() {
    // Forgejo's compare resolves a branch or tag name before an id, so a
    // forge writer could make a compare pass or fail by naming a branch like
    // the release commit. lsc asks by ids alone and never asks for a compare.
    let setup = Setup::new("branch-named-like-commit");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    // What a compare would answer if a branch named A (or MAIN) existed.
    setup.forge.route(&format!("{API}/compare/{MAIN}...{A}"), ok("{\"total_commits\":9,\"commits\":[]}"));
    let passed = setup.run(&["--check"]);
    succeeded(&passed);
    // And the reverse: a commit not on main stays refused when a compare says 0.
    let mut b = Release::fake(B);
    b.ahead = 1;
    setup.publish(&[&a, &b], Some(&b));
    setup.forge.route(&format!("{API}/compare/{MAIN}...{B}"), ok("{\"total_commits\":0,\"commits\":[]}"));
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("is not on main"), "{refused}");
    assert!(
        setup.forge.seen().iter().all(|target| !target.contains("/compare/")),
        "lsc asked the forge for a compare: {:?}",
        setup.forge.seen()
    );
}

/// With no recorded source, no installed version and no forge in the
/// environment, `lsc update --check` stops with one line, before any token
/// file is chosen, and asks the forge nothing; `--status` still runs.
#[test]
fn no_source_stops_the_forge_modes_and_reads_no_token() {
    let setup = Setup::new("no-source");
    let token = setup.work.join("forge-token");
    std::fs::write(&token, "not-read\n").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o000)).unwrap();
    let output = finish(
        setup
            .command(&["--check"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_TOKEN_FILE")
            .env("XDG_CONFIG_HOME", &setup.work)
            .spawn()
            .unwrap(),
    );
    let refused = failed(&output);
    assert!(
        refused.contains("lsc update has no source: set LSC_UPDATE_FORGE and LSC_UPDATE_REPO"),
        "{refused}"
    );
    assert!(!refused.contains("forge token"), "{refused}");
    assert_eq!(setup.forge.seen(), Vec::<String>::new(), "--check read the forge");
    let status = succeeded(&finish(
        setup
            .command(&["--status"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .spawn()
            .unwrap(),
    ));
    assert!(status.contains("source: none"), "{status}");
    // A forge without its repository is refused, as a pair.
    let half = finish(setup.command(&["--check"]).env_remove("LSC_UPDATE_REPO").spawn().unwrap());
    assert!(failed(&half).contains("LSC_UPDATE_FORGE goes with LSC_UPDATE_REPO"), "{}", failed(&half));
}

/// lsc update never writes `<root>/source`: an install from a forge the
/// environment names leaves none, and a later run with no environment takes
/// nothing from the installed version's manifest, so it stops and asks no
/// forge. Under cargo test the default token path is off, so the token rule
/// itself is checked in update_s3.test.lsc ("updateConfig's token file").
#[test]
fn an_install_writes_no_source_and_a_plain_run_takes_none_from_it() {
    let setup = Setup::new("writes-no-source");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&finish(setup.command(&[]).spawn().unwrap()));
    assert_eq!(setup.current().as_deref(), Some(A));
    assert!(!setup.root.join("source").exists(), "an install wrote <root>/source");
    let token = setup.work.join("lsc").join("forge-token");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    std::fs::write(&token, "not-read\n").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o000)).unwrap();
    let seen = setup.forge.seen().len();
    let output = finish(
        setup
            .command(&["--check"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_TOKEN_FILE")
            .env("XDG_CONFIG_HOME", &setup.work)
            .spawn()
            .unwrap(),
    );
    let refused = failed(&output);
    assert!(refused.contains("lsc update has no source"), "{refused}");
    assert!(!refused.contains("forge token"), "{refused}");
    assert_eq!(setup.forge.seen().len(), seen, "a run with no source asked the forge");
    // The same environment updates again: nothing recorded turns its own keys away.
    succeeded(&finish(setup.command(&["--check"]).spawn().unwrap()));
}

/// `<root>/source` is read only as a regular file of this user's that group
/// and others can't write, up to 4096 bytes of UTF-8.
#[test]
fn a_source_file_that_is_not_safe_to_trust_is_refused() {
    let setup = Setup::new("source-refusals");
    std::fs::create_dir_all(&setup.root).unwrap();
    std::fs::set_permissions(&setup.root, std::fs::Permissions::from_mode(0o755)).unwrap();
    let file = setup.root.join("source");
    let good = format!("forge = {}\nrepo = owner/lightscript\n", setup.forge.origin);
    let check = || {
        failed(&finish(
            setup
                .command(&["--check"])
                .env_remove("LSC_UPDATE_FORGE")
                .env_remove("LSC_UPDATE_REPO")
                .spawn()
                .unwrap(),
        ))
    };
    let elsewhere = setup.work.join("elsewhere-source");
    std::fs::write(&elsewhere, &good).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    let said = check();
    assert!(said.contains("is not a regular file (a symlink is refused)"), "{said}");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, &good).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o664)).unwrap();
    let said = check();
    assert!(said.contains("group or others may write"), "{said}");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(&file, format!("{good}{}", "#".repeat(4100))).unwrap();
    let said = check();
    assert!(said.contains("is larger than 4096 bytes"), "{said}");
    // A source lsc can't use stops only the modes that read the forge:
    // `--status` still runs and says why there is no source.
    let status = succeeded(&finish(
        setup
            .command(&["--status"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .spawn()
            .unwrap(),
    ));
    assert!(status.contains("source: none: ") && status.contains("is larger than 4096 bytes"), "{status}");
    // `--verify-manifest` needs no source: it gets past the broken file to
    // its own arguments.
    let verify = failed(&finish(
        setup
            .command(&["--verify-manifest", "no-such-manifest.json", "no-such-manifest.json.sig"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .spawn()
            .unwrap(),
    ));
    assert!(
        !verify.contains("is larger than 4096 bytes") && verify.contains("no-such-manifest.json"),
        "{verify}"
    );
    std::fs::write(&file, b"forge = https://f.example\nrepo = o/\xff\n").unwrap();
    let said = check();
    assert!(said.contains("is not UTF-8"), "{said}");
    assert!(setup.forge.seen().is_empty(), "a refused source asked the forge");
    // A forge the environment names is used, as one that is not recorded:
    // Setup's own release keys are accepted, which the recorded forge
    // refuses, and `--status` says the file was not used.
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    succeeded(&finish(setup.command(&["--check"]).spawn().unwrap()));
    let named = succeeded(&finish(setup.command(&["--status"]).spawn().unwrap()));
    assert!(named.contains("source file: not used: ") && named.contains("is not UTF-8"), "{named}");
}

/// Where this user's root has no source, the host's (LSC_UPDATE_SYSTEM_SOURCE
/// here, /etc/lsc/source outside the tests) names the forge, and is its
/// designated one; this user's own file wins over it.
#[test]
fn the_hosts_source_serves_a_root_with_none() {
    let setup = Setup::new("system-source");
    let etc = setup.work.join("etc-lsc");
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o755)).unwrap();
    let system = etc.join("source");
    std::fs::write(&system, format!("forge = {}\nrepo = owner/lightscript\n", setup.forge.origin)).unwrap();
    std::fs::set_permissions(&system, std::fs::Permissions::from_mode(0o644)).unwrap();
    // Setup names an empty release-key list (`no_keys`), which the recorded forge refuses.
    let plain = |args: &[&str]| {
        setup
            .command(args)
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_RELEASE_KEYS")
            .env_remove("LSC_UPDATE_REVOKED_KEYS")
            .env("LSC_UPDATE_SYSTEM_SOURCE", &system)
            .spawn()
            .unwrap()
    };
    let status = succeeded(&finish(plain(&["--status"])));
    assert!(status.contains(&format!("source: {}/owner/lightscript", setup.forge.origin)), "{status}");
    // The host's forge is the designated one: held to lsc's own keys.
    let keys = setup.work.join("release-keys");
    let (_, public) = release_key(&setup.work, "key-a");
    std::fs::write(&keys, format!("key-a {public}\n")).unwrap();
    let refused = failed(&finish(
        setup
            .command(&["--check"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env("LSC_UPDATE_SYSTEM_SOURCE", &system)
            .env("LSC_UPDATE_RELEASE_KEYS", &keys)
            .spawn()
            .unwrap(),
    ));
    assert!(
        refused.contains("LSC_UPDATE_RELEASE_KEYS is for a forge other than the recorded one"),
        "{refused}"
    );
    // A folder others may write is refused.
    std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o777)).unwrap();
    let open = failed(&finish(plain(&["--check"])));
    assert!(open.contains("group or others may write"), "{open}");
    std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A path that is not absolute is refused, as LSC_UPDATE_ROOT and LSC_UPDATE_AWS are.
    let relative = failed(&finish(
        setup
            .command(&["--check"])
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_RELEASE_KEYS")
            .env_remove("LSC_UPDATE_REVOKED_KEYS")
            .env("LSC_UPDATE_SYSTEM_SOURCE", "source")
            .spawn()
            .unwrap(),
    ));
    assert!(
        relative.contains("LSC_UPDATE_SYSTEM_SOURCE must be an absolute path, not `source`"),
        "{relative}"
    );
    // This user's own file wins.
    std::fs::create_dir_all(&setup.root).unwrap();
    std::fs::set_permissions(&setup.root, std::fs::Permissions::from_mode(0o755)).unwrap();
    let own = setup.root.join("source");
    std::fs::write(&own, "forge = https://mine.example\nrepo = me/lsc\n").unwrap();
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o644)).unwrap();
    let mine = succeeded(&finish(plain(&["--status"])));
    assert!(mine.contains("source: https://mine.example/me/lsc"), "{mine}");
}

/// Runs `lsc <args>` with `stdin` on its standard input, from `cwd` (else
/// Setup's folder), with `token_file` as LSC_UPDATE_TOKEN_FILE (else none),
/// so any other token comes from `--forge-token-stdin`.
fn run_with_stdin(
    setup: &Setup,
    args: &[&str],
    stdin: &str,
    env_forge: bool,
    token_file: Option<&Path>,
    cwd: Option<&Path>,
) -> std::process::Output {
    use std::io::Write;
    let mut command = setup.lsc();
    command.args(args).stdin(Stdio::piped());
    match token_file {
        Some(file) => command.env("LSC_UPDATE_TOKEN_FILE", file),
        None => command.env_remove("LSC_UPDATE_TOKEN_FILE"),
    };
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    if !env_forge {
        // The recorded forge refuses Setup's release-key list.
        command
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_RELEASE_KEYS")
            .env_remove("LSC_UPDATE_REVOKED_KEYS");
    }
    let mut child = command.spawn().unwrap();
    // A run refused before it reads standard input may be gone already: a
    // broken pipe here is that, not a failure.
    if let Err(e) = child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    finish(child)
}

unsafe extern "C" {
    fn posix_openpt(flags: std::os::raw::c_int) -> std::os::raw::c_int;
    fn grantpt(fd: std::os::raw::c_int) -> std::os::raw::c_int;
    fn unlockpt(fd: std::os::raw::c_int) -> std::os::raw::c_int;
    fn ptsname(fd: std::os::raw::c_int) -> *const std::os::raw::c_char;
}

#[cfg(target_os = "linux")]
const O_NOCTTY: std::os::raw::c_int = 0o400;
#[cfg(target_os = "macos")]
const O_NOCTTY: std::os::raw::c_int = 0x20000;

/// A fresh pty, as tests/secret_registry.rs opens one: its master (kept
/// open while the test runs) and its slave, for a child's standard input.
fn open_pty() -> (std::fs::File, std::fs::File) {
    use std::os::unix::fs::OpenOptionsExt;
    let fd = unsafe { posix_openpt(2 | O_NOCTTY) };
    assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
    let master = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    assert_eq!(unsafe { grantpt(fd) }, 0, "grantpt");
    assert_eq!(unsafe { unlockpt(fd) }, 0, "unlockpt");
    // `ptsname` writes one static buffer: a lock keeps two tests on threads
    // of this binary from reading each other's name.
    static NAMING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let name = {
        let _naming = NAMING.lock().unwrap();
        let found = unsafe { ptsname(fd) };
        assert!(!found.is_null(), "ptsname");
        unsafe { std::ffi::CStr::from_ptr(found) }.to_str().unwrap().to_string()
    };
    let slave =
        std::fs::OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(&name).unwrap();
    (master, slave)
}

/// `--forge-token-stdin` refuses a terminal rather than wait on it, and
/// refuses input past 258 bytes as it arrives, before the input ends.
#[test]
fn a_stdin_token_is_not_waited_on() {
    use std::io::Write;
    let setup = Setup::new("token-stdin-wait");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    record_source(&setup);
    let recorded_only = |command: &mut Command| {
        command
            .env_remove("LSC_UPDATE_TOKEN_FILE")
            .env_remove("LSC_UPDATE_FORGE")
            .env_remove("LSC_UPDATE_REPO")
            .env_remove("LSC_UPDATE_RELEASE_KEYS")
            .env_remove("LSC_UPDATE_REVOKED_KEYS");
    };
    // A terminal on standard input: refused at once, and the forge is not asked.
    let (_master, slave) = open_pty();
    let seen = setup.forge.seen().len();
    let mut command = setup.lsc();
    command.args(["update", "--check", "--forge-token-stdin"]).stdin(slave);
    recorded_only(&mut command);
    let child = command.spawn().unwrap();
    wait_until_exit(child, "lsc with a terminal on stdin", |said| {
        assert!(said.contains("standard input is a terminal"), "{said}");
    });
    assert_eq!(setup.forge.seen().len(), seen, "a terminal's run asked the forge");
    // 300 bytes with standard input left open: refused without waiting for
    // its end (without the bound, lsc would wait and this would time out).
    let mut command = setup.lsc();
    command.args(["update", "--check", "--forge-token-stdin"]).stdin(Stdio::piped());
    recorded_only(&mut command);
    let mut child = command.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(&[b'x'; 300]).unwrap();
    input.flush().unwrap();
    wait_until_exit(child, "lsc with 300 bytes on an open stdin", |said| {
        assert!(said.contains("--forge-token-stdin's standard input must hold one token"), "{said}");
    });
    drop(input);
    assert_eq!(setup.forge.seen().len(), seen, "an over-long token's run asked the forge");
    // A token line on a pipe that never closes, as a socket that keeps its
    // connection open: lsc reads to the line end, goes on to the forge with
    // the token, and no process's arguments or environment hold it.
    let list = format!("{API}/raw/release-hashes/promoted?ref={MAIN}");
    setup.forge.hold(Some(&list));
    let before = setup.forge.authorizations().len();
    let mut command = setup.lsc();
    command.args(["update", "--dry-run", "--forge-token-stdin"]).stdin(Stdio::piped());
    recorded_only(&mut command);
    let mut child = command.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(format!("{TOKEN}\n").as_bytes()).unwrap();
    input.flush().unwrap();
    wait_until("the promoted-list request", || setup.forge.seen().contains(&list));
    #[cfg(target_os = "linux")]
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        for file in ["cmdline", "environ"] {
            if let Ok(bytes) = std::fs::read(entry.path().join(file)) {
                assert!(
                    !bytes.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()),
                    "{}/{file} holds the token",
                    entry.path().display()
                );
            }
        }
    }
    setup.forge.hold(None);
    // The fake release is unsigned, which lsc's own keys refuse, past the
    // forge's reads; stdin is still open when lsc ends.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("lsc waited on an open stdin after the token line");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    drop(input);
    only_the_test_token_since(&setup, before, &out);
    assert!(setup.assets.authorizations().iter().all(Option::is_none), "the asset host got the token");
}

/// Waits up to two minutes for `child` to exit with a failure, then checks
/// its standard error; past that it kills the child and fails.
fn wait_until_exit(mut child: std::process::Child, what: &str, check: impl Fn(&str)) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("timed out waiting for {what}");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success(), "{what} succeeded");
    check(&String::from_utf8_lossy(&out.stderr));
}

/// Asserts that the forge was asked since `before`, every time with the
/// test token, and that lsc said nothing of sign-in.
fn only_the_test_token_since(setup: &Setup, before: usize, out: &std::process::Output) {
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!said.contains("needs sign-in") && !said.contains("refused the token"), "{said}");
    assert!(!said.contains(TOKEN), "stderr holds the token");
    assert!(!String::from_utf8_lossy(&out.stdout).contains(TOKEN), "stdout holds the token");
    let sent = setup.forge.authorizations();
    assert!(sent.len() > before, "the forge was not asked: {said}");
    assert!(
        sent[before..].iter().all(|a| a.as_deref() == Some(&format!("token {TOKEN}"))),
        "{:?}",
        &sent[before..]
    );
}

#[test]
fn a_token_from_standard_input_goes_only_to_the_recorded_forge() {
    let setup = Setup::new("token-stdin");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    record_source(&setup);
    // The forge answers only a request with the token; this fake release is
    // unsigned, which lsc's own keys refuse later, past the forge's reads.
    let stdin = format!("{TOKEN}\n");
    let before = setup.forge.authorizations().len();
    let checked =
        run_with_stdin(&setup, &["update", "--check", "--forge-token-stdin"], &stdin, false, None, None);
    only_the_test_token_since(&setup, before, &checked);
    // --dry-run is a forge mode too.
    let before = setup.forge.authorizations().len();
    let dry =
        run_with_stdin(&setup, &["update", "--dry-run", "--forge-token-stdin"], &stdin, false, None, None);
    only_the_test_token_since(&setup, before, &dry);
    // The token from standard input wins over a token file.
    let file = setup.work.join("other-token");
    std::fs::write(&file, "other-token-not-a-secret\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let before = setup.forge.authorizations().len();
    let over = run_with_stdin(
        &setup,
        &["update", "--check", "--forge-token-stdin"],
        &stdin,
        false,
        Some(&file),
        None,
    );
    only_the_test_token_since(&setup, before, &over);
    // lsc pin upgrade takes it too.
    let project = setup.work.join("pinned");
    std::fs::create_dir_all(project.join("src")).unwrap();
    let pin = project.join("lightscript.pin");
    std::fs::write(&pin, format!("{A}\n")).unwrap();
    std::fs::set_permissions(&pin, std::fs::Permissions::from_mode(0o640)).unwrap();
    let before = setup.forge.authorizations().len();
    let pinned = run_with_stdin(
        &setup,
        &["pin", "upgrade", "--dry-run", "--forge-token-stdin"],
        &stdin,
        false,
        None,
        Some(&project.join("src")),
    );
    only_the_test_token_since(&setup, before, &pinned);
    // Bytes after the token line, in the same write, are dropped: a few,
    // or more than the 258-byte bound, give the same result.
    for tail in ["more\n".to_string(), "y".repeat(300)] {
        let before = setup.forge.authorizations().len();
        let trailing = run_with_stdin(
            &setup,
            &["update", "--check", "--forge-token-stdin"],
            &format!("{TOKEN}\n{tail}"),
            false,
            None,
            None,
        );
        only_the_test_token_since(&setup, before, &trailing);
    }
    let twice = failed(&run_with_stdin(
        &setup,
        &["update", "--check", "--forge-token-stdin", "--forge-token-stdin"],
        &stdin,
        false,
        None,
        None,
    ));
    assert!(twice.contains("--forge-token-stdin is given twice"), "{twice}");
    let long = failed(&run_with_stdin(
        &setup,
        &["update", "--check", "--forge-token-stdin"],
        &"x".repeat(300),
        false,
        None,
        None,
    ));
    assert!(long.contains("--forge-token-stdin's standard input must hold one token"), "{long}");
    let refused = failed(&run_with_stdin(
        &setup,
        &["update", "--check", "--forge-token-stdin"],
        "wrong-token-not-a-secret\n",
        false,
        None,
        None,
    ));
    assert!(refused.contains("refused the token from standard input"), "{refused}");
    assert!(!refused.contains("wrong-token-not-a-secret"), "{refused}");
    let empty =
        failed(&run_with_stdin(&setup, &["update", "--check", "--forge-token-stdin"], "", false, None, None));
    assert!(empty.contains("--forge-token-stdin's standard input must hold one token"), "{empty}");
    // Setup's environment names the test forge again: with the recorded
    // source moved elsewhere, that forge is not the recorded one.
    std::fs::write(
        setup.root.join("source"),
        "forge = https://elsewhere.example\nrepo = owner/lightscript\n",
    )
    .unwrap();
    let seen = setup.forge.seen().len();
    let other = failed(&run_with_stdin(
        &setup,
        &["update", "--check", "--forge-token-stdin"],
        &stdin,
        true,
        None,
        None,
    ));
    assert!(other.contains("sends its token only to the recorded forge"), "{other}");
    assert_eq!(setup.forge.seen().len(), seen, "a refused stdin token asked the forge");
    let status = failed(&run_with_stdin(
        &setup,
        &["update", "--status", "--forge-token-stdin"],
        &stdin,
        false,
        None,
        None,
    ));
    assert!(status.contains("--forge-token-stdin goes with the modes that read the forge"), "{status}");
}

/// The tail of `a`'s own hash file's name, as lsc prints it: under the
/// release hashes' folder, `lsc/<tag>.sha256`.
fn own_name(a: &Release) -> String {
    format!("lsc/{}.sha256", a.tag())
}

/// The whole hash list at main, with `a`'s lines and `pad` lines of other
/// releases, so it can pass a size.
fn padded_list(a: &Release, pad: usize) -> String {
    let mut list = String::from("# sha256 of each asset\n");
    list += &format!("{}  {}  {}\n", a.listed.as_ref().unwrap(), a.asset(), a.tag());
    for n in 0..pad {
        list += &format!("{}  {}  lsc-{:08x}\n", "0".repeat(64), a.asset(), 0x1000_0000 + n);
    }
    list
}

/// lsc update reads no whole hash list for a manifest a carried release key
/// verifies; it reads a release's own hash file when main has one, as a
/// cross-check; and for an unsigned release it reads the whole list past
/// the old 1 MiB answer cap, up to 16 MiB (the whole list
/// passed 2.5 MB on Nov 29, 2026, and stopped `--check` on every host).
#[test]
fn the_whole_hash_list_is_read_only_for_an_unsigned_release() {
    let setup = Setup::new("hash-list");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let whole = format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}");
    let own = format!("{API}/raw/release-hashes/lsc/{}.sha256?ref={MAIN}", a.tag());
    // A list over the old cap: an unsigned release still checks out.
    let big = padded_list(&a, 11_000);
    assert!(big.len() > 1_048_576);
    setup.forge.route(&whole, ok(big));
    let said = succeeded(&setup.run(&["--check"]));
    assert!(
        said.contains(&format!(
            "/lsc.sha256: its line for {} of {} matches the manifest",
            a.asset(),
            a.tag()
        )),
        "{said}"
    );
    // A manifest a carried key verifies: the whole list is never asked for.
    let (key_a, public_a) = release_key(&setup.work, "key-a");
    let keys = setup.work.join("release-keys");
    std::fs::write(&keys, format!("key-a {public_a}\n")).unwrap();
    serve_signature(&setup, &a, &signed(&key_a, "lsc-release", a.manifest(&setup.assets).as_bytes()));
    let with_keys =
        |args: &[&str]| finish(setup.command(args).env("LSC_UPDATE_RELEASE_KEYS", &keys).spawn().unwrap());
    let before = setup.forge.seen().len();
    let said = succeeded(&with_keys(&["--check"]));
    assert!(
        said.contains(&format!(
            "hash lines: none on main for {}; the signature by key-a is the check",
            a.tag()
        )),
        "{said}"
    );
    // "/lsc.sha256" is the whole list's name; a release's own file is "/lsc-<8 hex>.sha256".
    assert!(!said.contains("/lsc.sha256"), "{said}");
    let asked = setup.forge.seen();
    assert!(!asked[before..].contains(&whole), "{:?}", &asked[before..]);
    // The dry run's summary names the same: the signature, not the list.
    let said = succeeded(&with_keys(&["--dry-run"]));
    assert!(said.contains("passed every check: on main, the signature by key-a, size"), "{said}");
    // The release's own hash file, where main has one, is a cross-check even
    // for a signed manifest: a sha256 that differs is refused, naming it.
    setup.forge.route(&own, ok(format!("{}  {}  {}\n", "1".repeat(64), a.asset(), a.tag())));
    let refused = failed(&with_keys(&["--check"]));
    assert!(refused.contains(&format!("/{} gives {}", own_name(&a), "1".repeat(64))), "{refused}");
    // A line in it for another release: the file is refused whole.
    setup.forge.route(
        &own,
        ok(format!(
            "{}  {}  {}\n{}  {}  lsc-0badc0de\n",
            a.listed.as_ref().unwrap(),
            a.asset(),
            a.tag(),
            "0".repeat(64),
            a.asset()
        )),
    );
    let refused = failed(&with_keys(&["--check"]));
    assert!(refused.contains("has a line for lsc-0badc0de, so lsc update trusts none of it"), "{refused}");
    // Its own file agreeing: checks out, and the whole list is not read, signed or not.
    setup.forge.route(&own, ok(format!("{}  {}  {}\n", a.listed.as_ref().unwrap(), a.asset(), a.tag())));
    let before = setup.forge.seen().len();
    let own_line =
        format!("{}: its line for {} of {} matches the manifest", own_name(&a), a.asset(), a.tag());
    let said = succeeded(&with_keys(&["--check"]));
    assert!(said.contains(&own_line), "{said}");
    let said = succeeded(&setup.run(&["--check"]));
    assert!(said.contains(&own_line), "{said}");
    let said = succeeded(&setup.run(&["--dry-run"]));
    assert!(
        said.contains("passed every check: on main, ") && said.contains(&format!("/{}, size", own_name(&a))),
        "{said}"
    );
    let asked = setup.forge.seen();
    assert!(!asked[before..].contains(&whole), "{:?}", &asked[before..]);
}

/// An unsigned release with no hash file of its own reads the whole list up
/// to 16 MiB, and refuses one past it with the list's name and the size.
#[test]
fn a_whole_hash_list_past_16_mib_is_refused() {
    let setup = Setup::new("hash-list-cap");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let whole = format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}");
    let huge = padded_list(&a, 160_000);
    assert!(huge.len() > 16_777_216);
    setup.forge.route(&whole, ok(huge));
    let refused = failed(&setup.run(&["--check"]));
    assert!(refused.contains("the answer is larger than 16777216 bytes"), "{refused}");
    assert!(refused.contains("/lsc.sha256"), "{refused}");
}

/// A 401 or 403 from the asset host, which never gets the forge token, is
/// named as that host's answer, not as the forge refusing the token.
#[test]
fn an_asset_host_refusal_is_not_a_token_refusal() {
    let setup = Setup::new("asset-403");
    let a = Release::fake(A);
    setup.publish(&[&a], Some(&a));
    let path = format!("/owner/lightscript/releases/download/{}/{}", a.tag(), a.asset());
    setup.assets.route(&path, Reply { status: 403, body: Arc::new(Vec::new()), cut: false, location: None });
    let refused = failed(&setup.run(&[]));
    assert!(
        refused.contains(&format!("{} answered 403 at {}{path}", setup.assets.origin, setup.assets.origin)),
        "{refused}"
    );
    assert!(refused.contains("it is not the forge, and gets no forge token"), "{refused}");
    assert!(!refused.contains("refused the token"), "{refused}");
    assert!(!refused.contains("needs sign-in"), "{refused}");
}
