//! Whether a tracer follows this process, as strace follows each test and
//! its children when the Bazel test tracer records the suite's
//! inputs. Each call strace stops for costs two
//! more context switches and kernel time, so a test that times or counts
//! its programs' work loosens its time limits, or skips a check of
//! switches, CPU time or a clock read, while a tracer follows it; the
//! trace still sees every file the test reads. No CI run traces a test.

/// Whether /proc/self/status names a tracer; false where there is no
/// /proc (macOS).
pub fn traced() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|line| line.strip_prefix("TracerPid:")).is_some_and(|pid| pid.trim() != "0")
}
