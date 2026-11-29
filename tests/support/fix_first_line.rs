//! The line a failed check prints above its errors when `lsc fix` repairs
//! some of them ("`lsc fix main.lsc` repairs this error";
//! compiler/lsc2/tool_output.lsc, `fixFirstLine`), which tests/dev_prod.rs,
//! tests/help_lines.rs and the unit tests pin, for the tests that compare
//! a check's errors without it.

/// `stderr` without that line. Its command carries `--target node` on
/// node, so the two targets' errors are compared without it.
pub fn after_fix_line(stderr: &str) -> String {
    match stderr.split_once('\n') {
        Some((first, rest)) if first.starts_with("`lsc fix ") => rest.to_string(),
        _ => stderr.to_string(),
    }
}
