//! This Linux's release as (major, minor), for the tests that skip on a
//! kernel too old for what they test, such as one before pidfs (6.9)
//! (`grep -l 'support/kernel_release.rs' tests/*.rs` lists them). (0, 0)
//! where /proc/sys/kernel/osrelease can't be read, as on macOS.
#![allow(dead_code)]

/// This Linux's (major, minor), from /proc/sys/kernel/osrelease; (0, 0)
/// where it can't be read.
pub fn kernel_release() -> (u32, u32) {
    parse_release(&std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default())
}

/// The (major, minor) at the start of a kernel release such as
/// "6.8.0-1015-aws"; 0 for a part that is missing or not a number.
pub fn parse_release(release: &str) -> (u32, u32) {
    let mut parts = release.trim().split(|c: char| !c.is_ascii_digit());
    let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor)
}
