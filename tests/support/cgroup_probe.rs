//! Whether `contain: true` can work for a child of this test process:
//! a cgroup v2 at /sys/fs/cgroup, this process's cgroup inside its cgroup
//! namespace and writable by this user, with its `cgroup.procs` writable,
//! and `cgroup.kill` (Linux 5.14). These are the checks
//! runtime/processes.lsc's `containMake` makes before a contained start,
//! for tests of programs that contain their children where the system
//! allows it, such as `lsc test` (compiler/lsc2/tester.lsc, `startTest`),
//! and fall back elsewhere. With `LSC_REQUIRE_CGROUP=1`, which the PR job runner sets
//! in its delegated scopes, a host that can't contain fails the test
//! instead, as tests/proc_contain.rs's `cgroup_or_skip` does, so a lost
//! delegation can't keep the contained branch untested.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// This process's cgroup v2 folder, from `/proc/self/cgroup`'s `0::` line,
/// where `/sys/fs/cgroup` is a cgroup v2 mount and the path is inside this
/// process's cgroup namespace; else why not.
fn own_cgroup() -> Result<PathBuf, String> {
    let root = Path::new("/sys/fs/cgroup");
    if !root.join("cgroup.controllers").is_file() {
        return Err("no cgroup v2 at /sys/fs/cgroup".into());
    }
    let groups =
        std::fs::read_to_string("/proc/self/cgroup").map_err(|e| format!("/proc/self/cgroup: {e}"))?;
    let line =
        groups.lines().find(|line| line.starts_with("0::")).ok_or("/proc/self/cgroup has no 0:: line")?;
    let path = &line[3..];
    if path.starts_with("/..") {
        return Err(format!("this cgroup ({path}) is outside this process's cgroup namespace"));
    }
    Ok(root.join(path.trim_start_matches('/')))
}

/// Ok where this user can make a child cgroup under this process's own,
/// write its `cgroup.procs`, and it has `cgroup.kill`; else why not.
fn probe() -> Result<(), String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if !cfg!(target_os = "linux") {
        return Err("not Linux".into());
    }
    let own = own_cgroup()?;
    // `containMake` checks the folder, then its `cgroup.procs`, for write:
    // opening it for writing writes nothing.
    std::fs::OpenOptions::new()
        .write(true)
        .open(own.join("cgroup.procs"))
        .map_err(|e| format!("this cgroup's cgroup.procs is not writable here: {e}"))?;
    let probe =
        own.join(format!("contain-probe-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir(&probe).map_err(|e| format!("{} is not writable here: {e}", own.display()))?;
    let procs = std::fs::OpenOptions::new().write(true).open(probe.join("cgroup.procs"));
    let kill = probe.join("cgroup.kill").is_file();
    let _ = std::fs::remove_dir(&probe);
    if let Err(e) = procs {
        return Err(format!("a child cgroup's cgroup.procs is not writable here: {e}"));
    }
    if !kill {
        return Err("this kernel has no cgroup.kill (Linux 5.14)".into());
    }
    Ok(())
}

/// Whether a child this process starts can be contained. Where it can't
/// and `LSC_REQUIRE_CGROUP=1` is set, `test` fails, naming why.
pub fn can_contain(test: &str) -> bool {
    match probe() {
        Ok(()) => true,
        Err(why) => {
            let required = std::env::var_os("LSC_REQUIRE_CGROUP").is_some_and(|v| v == "1");
            assert!(!required, "{test}: {why}, and LSC_REQUIRE_CGROUP=1 is set");
            eprintln!("{test}: checks the uncontained behaviour: {why}");
            false
        }
    }
}
