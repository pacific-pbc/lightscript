//! For children that tests crash deliberately, `guard` clears the inherited environment,
//! adds PATH, and sets core limits; `no_cores` generates checks that the
//! script must execute successfully before its deliberate signal. The
//! checks read Linux's /proc. tests/runtime_read_bytes_limit.rs and
//! tests/shared_build_tries.rs use it.
#![allow(dead_code)]

use std::os::unix::process::CommandExt;
use std::process::Command;

/// RLIMIT_CORE on Linux.
const RLIMIT_CORE: i32 = 4;

/// `struct rlimit`, as tests/cpu_limit/mod.rs declares it. That module is
/// in the same crates, and its `setrlimit` must have this one's signature:
/// two for one C function fail clippy's `clashing_extern_declarations`
/// (tests/compiler_lsc2_run.rs, `Rlimit`).
#[repr(C)]
struct Rlimit {
    cur: u64,
    max: u64,
}

unsafe extern "C" {
    fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
}

/// The kernel's core pattern: a path, or `|` and a helper that cores are
/// piped to.
pub const CORE_PATTERN: &str = "/proc/sys/kernel/core_pattern";

/// `command` with an empty environment but PATH, and RLIMIT_CORE of 1
/// byte, soft and hard, which the exec keeps: no core file fits in 1 byte,
/// and the kernel aborts a core piped to a helper (apport,
/// systemd-coredump) when the limit is exactly 1 (docs/reference.md,
/// `proc.disableCoreDumps`). Where the hard limit is 0 already (the PR job runner's
/// sandbox), it can't be raised to 1, so it stays 0, soft and hard: no
/// core file, but no stop to a piped core. A failed getrlimit or
/// setrlimit fails the spawn. The script must execute
/// `no_cores(CORE_PATTERN)` successfully before sending its deliberate
/// signal.
pub fn guard(command: &mut Command) {
    command.env_clear().env("PATH", "/usr/bin:/bin");
    // SAFETY: getrlimit(2) and setrlimit(2) touch only `now` and `limit`, on
    // the child's own stack, and each is one system call whose libc wrapper
    // takes no lock and allocates nothing, so they are safe between fork and
    // exec, though POSIX's async-signal-safe list names neither.
    unsafe {
        command.pre_exec(|| {
            let mut now = Rlimit { cur: 0, max: 0 };
            if getrlimit(RLIMIT_CORE, &mut now) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let limit = if now.max == 0 { Rlimit { cur: 0, max: 0 } } else { Rlimit { cur: 1, max: 1 } };
            if setrlimit(RLIMIT_CORE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// `command` with core limits of 0, soft and hard, which lowering always
/// sets: for a test of `no_cores`'s pattern branch.
pub fn zero_limits(command: &mut Command) {
    // SAFETY: as in `guard`.
    unsafe {
        command.pre_exec(|| {
            if setrlimit(RLIMIT_CORE, &Rlimit { cur: 0, max: 0 }) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Shell checks to execute before a guarded script's deliberate signal,
/// reading the core pattern from `pattern`. The script permits its
/// deliberate signal only after verifying both core limits are 1, or both
/// are 0 and a successful core_pattern read identifies a file pattern;
/// otherwise it exits 3. A pattern that cannot be read, or is empty, is no
/// file pattern. `pattern` goes into the script single-quoted, each `'`
/// in it as `'\''`.
pub fn no_cores(pattern: &str) -> String {
    let pattern = pattern.replace('\'', r"'\''");
    format!(
        "safe=0
grep -Eq '^Max core file size +1 +1 +bytes' /proc/$$/limits && safe=1
if [ $safe = 0 ] && grep -Eq '^Max core file size +0 +0 +bytes' /proc/$$/limits \\
    && read -r pattern < '{pattern}'; then
  case $pattern in
    ''|'|'*) ;;
    *) safe=1 ;;
  esac
fi
[ $safe = 1 ] || {{ echo 'no core protection: refusing to crash' >&2; exit 3; }}
"
    )
}
