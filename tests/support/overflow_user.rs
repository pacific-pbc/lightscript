//! Whether this test runs as the account that holds Linux's overflow user
//! ID, for tests/proc_read.rs and tests/proc_inspect.rs.

/// Whether this test runs as the overflow user ID
/// (/proc/sys/kernel/overflowuid, 65534 by default), which no
/// `.user(name)` narrowing passes, its own name's included: a narrowing then keeps this account's
/// processes out too.
pub fn runs_as_overflow() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let out = std::process::Command::new("id").arg("-u").output().unwrap();
    let own = String::from_utf8_lossy(&out.stdout).trim().to_string();
    std::fs::read_to_string("/proc/sys/kernel/overflowuid").is_ok_and(|o| o.trim() == own)
}
