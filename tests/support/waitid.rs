//! Shared `waitid(2)` helpers for integration tests that wait on, poll, or
//! reap children (often with `WNOWAIT` so a child's pid stays reserved while
//! the test inspects `/proc` or signals its process group).

#![allow(dead_code)]

#[cfg(target_os = "linux")]
use std::os::unix::process::ExitStatusExt;
#[cfg(target_os = "linux")]
use std::process::ExitStatus;

/// `waitid(2)`'s `idtype` for one process (`P_PID`).
pub const P_PID: i32 = 1;

/// `waitid(2)`'s `idtype` for a pidfd (`P_PIDFD`, Linux 5.4+).
#[cfg(target_os = "linux")]
pub const P_PIDFD: i32 = 3;

/// `waitid(2)`'s option to report children that have ended (`WEXITED`).
pub const WEXITED: i32 = 4;

/// `waitid(2)`'s option to return immediately if no child changed state (`WNOHANG`).
pub const WNOHANG: i32 = 1;

/// `si_code` when a child exited normally (`CLD_EXITED`).
#[cfg(target_os = "linux")]
pub const CLD_EXITED: i32 = 1;

/// `waitid(2)`'s option to leave the child unreaped (`WNOWAIT`).
#[cfg(target_os = "linux")]
pub const WNOWAIT: i32 = 0x0100_0000;

/// `waitid(2)`'s option to leave the child unreaped (`WNOWAIT`) on macOS.
#[cfg(not(target_os = "linux"))]
pub const WNOWAIT: i32 = 0x20;

/// Linux's 64-bit `siginfo_t` layout (128 bytes). For an ended child,
/// `si_status` is `rest[1]`, after `si_uid`.
#[cfg(target_os = "linux")]
#[repr(C, align(8))]
#[derive(Default)]
struct SigInfo {
    signal: i32,
    error: i32,
    code: i32,
    padding: i32,
    pid: i32,
    rest: [i32; 27],
}

#[cfg(target_os = "linux")]
const _: () = assert!(std::mem::size_of::<SigInfo>() == 128);

// On 32-bit Linux `si_pid` follows `si_code` at byte 12, so `SigInfo` would
// read the wrong field.
#[cfg(target_os = "linux")]
const _: () = assert!(std::mem::size_of::<usize>() == 8, "SigInfo is 64-bit Linux's siginfo_t");

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut SigInfo, options: i32) -> i32;
}

#[cfg(not(target_os = "linux"))]
#[repr(C, align(8))]
struct RawSigInfo([u8; 256]);

#[cfg(not(target_os = "linux"))]
unsafe extern "C" {
    fn waitid(idtype: i32, id: u32, info: *mut u8, options: i32) -> i32;
}

/// Calls `waitid(P_PID, pid, ..., options)` and returns `(ret, si_pid)` (where
/// `si_pid` is 0 if no child changed state).
#[cfg(target_os = "linux")]
pub fn wait_pid(pid: u32, options: i32) -> (i32, i32) {
    let mut info = SigInfo::default();
    // SAFETY: waitid writes at most a 128-byte siginfo_t into `info`, which
    // matches its size and alignment.
    let r = unsafe { waitid(P_PID, pid, &mut info, options) };
    (r, info.pid)
}

/// Non-Linux (macOS): `waitid(P_PID, pid, ..., options)` reading `si_pid` at
/// byte offset 12 of `siginfo_t` (104 bytes on macOS).
#[cfg(not(target_os = "linux"))]
pub fn wait_pid(pid: u32, options: i32) -> (i32, i32) {
    let mut info = RawSigInfo([0u8; 256]);
    // SAFETY: `info` is 8-byte aligned and larger than macOS's 104-byte siginfo_t.
    let r = unsafe { waitid(P_PID, pid, info.0.as_mut_ptr(), options) };
    (r, i32::from_ne_bytes([info.0[12], info.0[13], info.0[14], info.0[15]]))
}

/// The pid of `pid`'s exit, still unreaped, or 0 while it runs (`WEXITED |
/// WNOHANG | WNOWAIT`).
pub fn waited_pid(pid: u32) -> i32 {
    let (r, reported) = wait_pid(pid, WEXITED | WNOHANG | WNOWAIT);
    if r == 0 { reported } else { 0 }
}

/// Whether child `pid` has ended, leaving it unreaped (`WNOWAIT`), returning
/// `Err` on `waitid(2)` failure (for example `ECHILD`).
#[cfg(target_os = "linux")]
pub fn exited_unreaped(pid: i32) -> std::io::Result<bool> {
    let (r, reported) = wait_pid(pid as u32, WEXITED | WNOHANG | WNOWAIT);
    if r != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // With WNOHANG and the child still running, waitid leaves `si_pid` 0.
    Ok(reported == pid)
}

/// Calls `waitid(idtype, id, ..., options)` on Linux and returns
/// `Ok(Some((si_code, si_status)))` if a child changed state (`si_pid != 0`),
/// `Ok(None)` if `WNOHANG` returned with no state change, or `Err` on failure
/// (for example `ECHILD`).
#[cfg(target_os = "linux")]
pub fn wait_status(idtype: i32, id: u32, options: i32) -> std::io::Result<Option<(i32, i32)>> {
    let mut info = SigInfo::default();
    // SAFETY: waitid writes at most a 128-byte siginfo_t into `info`, which
    // matches its size and alignment.
    let r = unsafe { waitid(idtype, id, &mut info, options) };
    if r != 0 {
        return Err(std::io::Error::last_os_error());
    }
    if info.pid == 0 {
        return Ok(None);
    }
    Ok(Some((info.code, info.rest[1])))
}

/// Polls child `pid`'s exit status without reaping it (`WEXITED | WNOHANG |
/// WNOWAIT`), returning `Ok(None)` while running and `Err` on `waitid(2)`
/// failure (for example `ECHILD` after the child was reaped).
#[cfg(target_os = "linux")]
pub fn poll_status_unreaped(pid: u32) -> std::io::Result<Option<ExitStatus>> {
    let Some((code, status)) = wait_status(P_PID, pid, WEXITED | WNOHANG | WNOWAIT)? else {
        return Ok(None);
    };
    // CLD_EXITED (1), CLD_KILLED (2) or CLD_DUMPED (3), as a wait status.
    Ok(Some(ExitStatus::from_raw(match code {
        1 => (status & 0xff) << 8,
        2 => status,
        3 => status | 0x80,
        other => panic!("waitid gave child's end as si_code {other}"),
    })))
}

/// Waits until child `pid` has finished exiting (whole thread group, not just
/// its leader) and is waitable as an unreaped zombie: `waitid(2)` with
/// `P_PID`, `WEXITED` and `WNOWAIT`. Checking `/proc/<pid>/stat` for `'Z'`
/// alone is not enough for a multi-threaded child: the thread group leader
/// enters `EXIT_ZOMBIE` while sibling runtime threads are still exiting, before
/// the kernel marks the pidfd readable.
#[cfg(target_os = "linux")]
pub fn wait_until_zombie(pid: u32) {
    loop {
        let mut info = SigInfo::default();
        // SAFETY: waitid writes at most a 128-byte siginfo_t into `info`.
        let r = unsafe { waitid(P_PID, pid, &mut info, WEXITED | WNOWAIT) };
        if r == 0 {
            assert_eq!(info.pid, pid as i32, "waitid returned unexpected pid");
            return;
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        panic!("waitid(P_PID, {pid}, WEXITED|WNOWAIT): {err}");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn wait_until_zombie(_pid: u32) {}
