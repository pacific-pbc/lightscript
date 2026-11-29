//! Seccomp filters for tests that make a system call fail without running
//! it: a child `Command` gets the filter in its `pre_exec`, after
//! PR_SET_NO_NEW_PRIVS. Moved here from tests/file_handle.rs so
//! the clip signing tests can fail a close(2) the same way. Linux only.

use std::process::Command;

/// `command` under a seccomp filter that fails every close(2) with
/// `errno` (the call does not run), as tests/os_sandbox.rs's `refusing`
/// does for one call.
pub fn closes_fail(command: Command, errno: u32) -> Command {
    let close = crate::syscall_numbers::close();
    under_filter(
        command,
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 1, close),
            (0x06, 0, 0, 0x0005_0000 | errno),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    )
}

/// `command` under the seccomp filter `filter`: each item a classic BPF
/// instruction, (code, jt, jf, k).
pub fn under_filter(mut command: Command, filter: Vec<(u16, u8, u8, u32)>) -> Command {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    let filter: Vec<SockFilter> =
        filter.into_iter().map(|(code, jt, jf, k)| SockFilter { code, jt, jf, k }).collect();
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // two prctl calls on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            if prctl(38, 1u64, 0u64, 0u64, 0u64) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let program = SockFprog { len: filter.len() as u16, filter: filter.as_ptr() };
            if prctl(22, 2u64, &program as *const SockFprog) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// The system call number of openat2(2): 437 on x86_64 and arm64 alike.
#[allow(dead_code)]
pub const OPENAT2: u32 = 437;

/// `command` under a seccomp filter that fails openat2(2) with `errno`
/// (the call does not run), as a kernel before 5.6 (ENOSYS) or a
/// container's filter does.
#[allow(dead_code)]
pub fn openat2_fails(command: Command, errno: u32) -> Command {
    under_filter(
        command,
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 1, OPENAT2),
            (0x06, 0, 0, 0x0005_0000 | errno),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    )
}

/// Whether openat2(2) works for this process: an openat2 of "/" with
/// O_PATH and RESOLVE_NO_SYMLINKS, as the runtime's no-links open makes,
/// succeeds. A kernel before 5.6 gives ENOSYS and a filter may give EPERM
/// or another error; any failure is "no".
#[allow(dead_code)]
pub fn openat2_usable() -> bool {
    unsafe extern "C" {
        fn syscall(number: std::ffi::c_long, ...) -> std::ffi::c_long;
        fn close(fd: i32) -> i32;
    }
    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }
    // O_PATH | O_CLOEXEC, the same on x86_64 and arm64; RESOLVE_NO_SYMLINKS.
    let how = OpenHow { flags: 0o10000000 | 0o2000000, mode: 0, resolve: 0x04 };
    // SAFETY: the path is a NUL-terminated literal, `how` lives across the
    // call and the size argument is its size; a descriptor it gives is
    // closed at once.
    unsafe {
        let fd = syscall(
            OPENAT2 as std::ffi::c_long,
            -100 as std::ffi::c_long,
            c"/".as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        );
        if fd < 0 {
            return false;
        }
        close(fd as i32);
    }
    true
}
