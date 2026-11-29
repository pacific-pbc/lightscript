//! An advisory TCP port reservation for tests sharing one lock directory,
//! lasting until the returned file lock drops: a port on 127.0.0.1, for
//! `tests/node_net.rs`, `tests/l6_http.rs`, `tests/listen_backlog.rs`,
//! `tests/web.rs` and `tests/compiler_lsc2_n9.rs`. A program bakes its port
//! in, so a port from `bind(0)` was free only a moment ago: on a loaded CI
//! box another test process could pick the same port, or the kernel could
//! hand it to another socket. Here every such process of one user (any
//! checkout on the machine) locks `/var/tmp/lsc-node-net-ports-<uid>/<port>.lock`
//! (or the same folder in /tmp, then in TMPDIR, where /var/tmp refuses it:
//! `lock_dir`) before it takes the port, and the port lies outside the
//! ephemeral range. Not /tmp first: a test sandbox may give each run a /tmp
//! of its own (a private mount namespace), so locks there would keep apart
//! only one run's processes, while every run shares the machine's ports;
//! /var/tmp stays shared.
//! The kernel drops the lock when the process ends, however it ends.
//!
//! The lock directory is per user. One shared directory
//! belonged to whichever user made it first, mode 0755, so a second user
//! on the same CI host could not create a lock file in it. Across users,
//! random selection and the bind check reduce collisions but do not
//! reserve the port between the check and the test's bind.

use std::path::{Path, PathBuf};

/// The ports `free_port` picks from: below the kernel's ephemeral range,
/// so no `bind(0)` and no outgoing connection, in any process, is ever
/// given one. Linux's range starts at 32768 by default
/// (`ip_local_port_range`), macOS's at 49152. It starts at 26000, above
/// `lsc/testing`'s `listenFree` (20000 to 25999), which takes no lock and
/// could take a port locked here before the test binds it; the
/// e2e runs of our services use a `lockPortsFrom` that is the same, and
/// tests/l9_testing.rs fails if the bands meet.
pub const PORTS_FROM: u16 = 26000;

fn ports_to() -> u16 {
    let start = std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
        .ok()
        .and_then(|r| r.split_whitespace().next()?.parse::<u16>().ok());
    start.unwrap_or(32768).min(32768)
}

/// This user's lock directory, made if missing. Prefer
/// /var/tmp/lsc-node-net-ports-<uid> when a fresh probe file can be created
/// and removed there; otherwise try the same name in /tmp, then in the system's temporary directory
/// (`std::env::temp_dir()`: TMPDIR where it is set; a macOS CI host's sandbox
/// refuses writes in /tmp). Locks coordinate only processes using
/// the same directory; the bind check rejects ports already listening but
/// does not reserve them against processes using other directories.
fn lock_dir() -> PathBuf {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    // SAFETY: getuid(2) only reads the process's real user id.
    let uid = unsafe { getuid() };
    lock_dir_in(&lock_candidates(uid, &std::env::temp_dir()))
}

/// The folders `lock_dir` tries, in order, for user `uid` with the
/// temporary folder `temp`: /var/tmp/lsc-node-net-ports-<uid>, shared by
/// every checkout and every sandboxed run on the machine, then the same
/// name in /tmp, then in `temp`.
pub fn lock_candidates(uid: u32, temp: &Path) -> [PathBuf; 3] {
    let name = format!("lsc-node-net-ports-{uid}");
    [PathBuf::from("/var/tmp").join(&name), PathBuf::from("/tmp").join(&name), temp.join(&name)]
}

/// A candidate is selected only after a fresh probe file has been created
/// and removed successfully; if none is, report every candidate's error.
/// The probe is a new file (`create_new`), named for this process, the
/// time and a count of this process's probes (`probe_name`), so a lock
/// file left there earlier proves nothing, and two calls at once never
/// share a name.
pub fn lock_dir_in(dirs: &[PathBuf]) -> PathBuf {
    lock_dir_probing(dirs, probe_name, |probe| std::fs::remove_file(probe))
}

/// Probe names made so far by this process, so two calls in the same
/// nanosecond still make different names.
static PROBES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A probe file's name: `probe-<pid>-<nanoseconds>-<count>.tmp`.
pub fn probe_name() -> String {
    probe_name_at(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())
}

/// `probe_name` at the time `stamp` (nanoseconds), so a test can give two
/// calls the same time.
pub fn probe_name_at(stamp: u128) -> String {
    let count = PROBES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("probe-{}-{stamp}-{count}.tmp", std::process::id())
}

/// How many names `lock_dir_probing` tries in one folder when each is
/// already there.
const PROBE_TRIES: usize = 8;

/// This is lock_dir_in with probe naming and probe removal supplied by the
/// caller, so tests can inject name collisions and removal failures
/// deterministically. A name that is already there (`AlreadyExists`: an
/// earlier file, or another caller's probe) is never opened or removed:
/// a fresh name is tried instead, up to `PROBE_TRIES` in each folder.
pub fn lock_dir_probing(
    dirs: &[PathBuf],
    mut name: impl FnMut() -> String,
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> PathBuf {
    let mut errors = Vec::new();
    for dir in dirs {
        let made = std::fs::create_dir_all(dir).and_then(|()| {
            let mut tries = 1;
            loop {
                let probe = dir.join(name());
                match std::fs::OpenOptions::new().create_new(true).write(true).open(&probe) {
                    Ok(_) => return Ok(probe),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < PROBE_TRIES => {
                        tries += 1
                    }
                    Err(e) => return Err(e),
                }
            }
        });
        match made {
            Ok(probe) => match remove(&probe) {
                Ok(()) => return dir.clone(),
                Err(e) => errors.push(format!("{}: probe not removed: {e}", dir.display())),
            },
            Err(e) => errors.push(format!("{}: {e}", dir.display())),
        }
    }
    panic!("no port lock directory: {}", errors.join("; "));
}

pub fn free_port() -> (u16, std::fs::File) {
    let dir = lock_dir();
    let to = ports_to();
    assert!(to > PORTS_FROM + 1000, "the ephemeral range starts at {to}");
    let span = u64::from(to - PORTS_FROM);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let seed = (stamp as u64) ^ (u64::from(std::process::id()) << 20);
    for i in 0..span {
        let port = PORTS_FROM + ((seed.wrapping_add(i)) % span) as u16;
        let path = dir.join(format!("{port}.lock"));
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if lock.try_lock().is_err() {
            continue;
        }
        // Another process may already be listening on this port.
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return (port, lock);
        }
    }
    panic!("no free port in {PORTS_FROM}..{to}");
}
