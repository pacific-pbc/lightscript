//! A classic script in real Chrome under a strict Content-Security-Policy
//! (the classic script build target decision, Q1 Option 1): the page is served
//! from a folder with `script-src 'self'`, so only external scripts run, and `lsc build --target
//! script` builds the script it loads two ways:
//!
//! 1. `<script src="x.js" defer>`: `main` runs once the page has parsed, before DOMContentLoaded.
//! 2. `<script src="x.js">` in the head, while the page is loading: `main` waits for
//!    DOMContentLoaded and runs after the listeners that were there before it.
//!
//! A probe script (`probe.js`, loaded first) records `console.log` lines on the root element as
//! `data-log`, with whether DOMContentLoaded had fired, so the dumped DOM shows when `main` ran.
//! A missing Chrome is fetched, or fails the test; `LSC_SKIP_CHROME=1` skips it on purpose, off CI (tests/support/chrome.rs).

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("script_chrome").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const PROBE: &str = r#"document.addEventListener('DOMContentLoaded', function () {
  document.documentElement.setAttribute('data-dcl', '1');
});
console.log = function () {
  var r = document.documentElement;
  var lines = (r.getAttribute('data-log') || '');
  r.setAttribute('data-log', lines + Array.prototype.join.call(arguments, ' ') + '|dcl=' + (r.getAttribute('data-dcl') || '0') + ';');
};
"#;

fn page(script_tag: &str) -> String {
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'self'\">\n<script src=\"probe.js\"></script>\n{script_tag}\n</head><body><p>page</p></body></html>\n"
    )
}

fn dumped(name: &str, script_tag: &str) -> Option<String> {
    let Some(chrome_path) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the script's Chrome test is skipped");
        return None;
    };
    let dir = scratch(name);
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/script_target/hello.script.lsc"),
    )
    .unwrap();
    std::fs::write(dir.join("hello.script.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(["build", "--target", "script", "hello.script.lsc", "-o", "x"])
        .output()
        .unwrap();
    assert!(out.status.success(), "build failed:\n{}", String::from_utf8_lossy(&out.stderr));
    std::fs::write(dir.join("probe.js"), PROBE).unwrap();
    std::fs::write(dir.join("page.html"), page(script_tag)).unwrap();
    let run = chrome::retry_output_without_sandbox(|sandbox| {
        chrome::chrome_dump_page_with(
            &chrome_path,
            &dir,
            "page.html",
            sandbox,
            &["--virtual-time-budget=3000"],
        )
    });
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(text.contains("</html>"), "chrome dumped no page (status {}):\n{text}\n{stderr}", run.status);
    Some(text)
}

#[test]
fn a_deferred_script_runs_main_once_before_domcontentloaded_under_csp() {
    let Some(dom) = dumped("defer", "<script src=\"x.js\" defer></script>") else {
        return;
    };
    assert!(dom.contains("data-log=\"script ran|dcl=0;\""), "{dom}");
}

#[test]
fn a_script_without_defer_waits_for_domcontentloaded_under_csp() {
    let Some(dom) = dumped("loading", "<script src=\"x.js\"></script>") else {
        return;
    };
    assert!(dom.contains("data-log=\"script ran|dcl=1;\""), "{dom}");
}
