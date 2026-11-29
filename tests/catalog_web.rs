//! The `lsc/catalog_web` package (docs/l11-catalog-web.md): Catalog's
//! versions, deprecation and cost-based rate limits as `lsc/web`
//! middleware, and the meter's events. Its unit cases serve requests in
//! memory through a `web.App`, natively and on node.
mod cpu_limit;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// Runs `lsc` in `directory`, killed after two minutes of a quiet box's
/// time (tests/cpu_limit/'s `Backstop`), as tests/web.rs does.
fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    let mut child = Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut backstop = cpu_limit::Backstop::new(Duration::from_secs(120));
    while child.try_wait().unwrap().is_none() {
        if backstop.passed() {
            child.kill().unwrap();
            eprintln!("lsc {arguments:?} {}", backstop.report());
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The unit-case package, copied out of `lib/catalog_web/tests` with its
/// dependencies' paths made absolute, and locked.
fn unit_workspace(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("catalog_web")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let lib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib");
    let manifest = include_str!("../lib/catalog_web/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", lib.join("catalog_web").display()))
        .replace("path: \"../../", &format!("path: \"{}/", lib.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/catalog_web/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// What the unit cases print: each table's count, then the total.
const UNIT_OUTPUT: &str = "versions=13 limits=20 meter=2 release=45\ncatalog_web unit cases passed: 80\n";

/// Versions and deprecation (refused setups, `Catalog-Version`, the RFC
/// 9745 and 8594 headers, the MCP notice, 410 at the sunset), rate limits
/// (refill, 429 and `Retry-After`, MCP tool errors, `over_quota`, the
/// `RateLimit` headers for the caller's own bucket, global, per-operation
/// and tenant buckets, the bucket bound), the meter's events, and the
/// release check (one case for each row of the Catalog standard's table
/// in section 6.2, the 90-day sunset, refused inputs).
#[test]
fn catalog_web_cases_over_requests_in_memory() {
    let directory = unit_workspace("cases");
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(output, UNIT_OUTPUT);
}

#[test]
fn the_same_catalog_web_cases_pass_on_node() {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let directory = unit_workspace("node");
    let script = directory.join("catalog_web.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    let output = succeeded(Command::new("node").arg(&script).output().unwrap());
    assert_eq!(output, UNIT_OUTPUT);
}
