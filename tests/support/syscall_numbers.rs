//! Linux system call numbers on x86_64 and arm64, for the tests that make
//! one call fail under a seccomp filter (tests/support/seccomp_filter.rs),
//! trace one (tests/env_host.rs's tracer, tests/wait_clock.rs) or make one
//! directly (tests/proc_*.rs). One place for them, so a test names the call
//! and not two numbers. Each
//! is a `const fn`, so a test's own `const` may hold one. arm64 uses the generic table, which
//! has no plain open, rename or unlink, so those are openat, renameat2 and
//! unlinkat everywhere here.
#![allow(dead_code)]

// Only these two tables are here: on any other architecture, a test that
// names a call by number fails to build rather than make the wrong call.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("tests/support/syscall_numbers.rs knows x86_64 and arm64 only");

const fn pick(arm64: u32, x86_64: u32) -> u32 {
    if cfg!(target_arch = "aarch64") { arm64 } else { x86_64 }
}

pub const fn close() -> u32 {
    pick(57, 3)
}

pub const fn preadv2() -> u32 {
    pick(286, 327)
}

pub const fn socket() -> u32 {
    pick(198, 41)
}

pub const fn write() -> u32 {
    pick(64, 1)
}

pub const fn fstat() -> u32 {
    pick(80, 5)
}

pub const fn pwrite64() -> u32 {
    pick(68, 18)
}

pub const fn fcntl() -> u32 {
    pick(25, 72)
}

pub const fn getsockopt() -> u32 {
    pick(209, 55)
}

pub const fn getuid() -> u32 {
    pick(174, 102)
}

pub const fn getgroups() -> u32 {
    pick(158, 115)
}

pub const fn openat() -> u32 {
    pick(56, 257)
}

pub const fn mkdirat() -> u32 {
    pick(34, 258)
}

pub const fn unlinkat() -> u32 {
    pick(35, 263)
}

pub const fn readlinkat() -> u32 {
    pick(78, 267)
}

pub const fn renameat2() -> u32 {
    pick(276, 316)
}

pub const fn fchmod() -> u32 {
    pick(52, 91)
}

pub const fn fchmodat2() -> u32 {
    452
}

pub const fn read() -> u32 {
    pick(63, 0)
}

pub const fn waitid() -> u32 {
    pick(95, 247)
}

pub const fn prctl() -> u32 {
    pick(167, 157)
}

pub const fn exit() -> u32 {
    pick(93, 60)
}

pub const fn tgkill() -> u32 {
    pick(131, 234)
}
