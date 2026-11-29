//! lsc/ui's receiver-block views stay about as small as the
//! attribute-list form. A
//! view's own code is its page's gzipped size less the gzipped size of the
//! same page with a one-text view, so a change to the runtime, the page
//! tail or lsc/page's loop, which both carry, moves it little (gzip and
//! the shaker make it an approximation). The test builds, with `lsc build
//! --target dom`, the dom-views sidebar
//! (tests/lsc_ui_view_size/sidebar.dom.lsc) against a page that draws one
//! text node (tests/lsc_ui_view_size/text.dom.lsc), and a copy of
//! tests/dom_app/composer.dom.lsc (tests/lsc_ui_view_size/composer.dom.lsc)
//! against itself with `ui.text(m.draft)` for its view. Each page's raw
//! and gzipped sizes are printed (`--nocapture`). A budget that trips is a
//! decision to make, not a number to raise.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The sidebar's own code, in gzipped bytes: the 7 KB the target names,
/// within 1.3× of the attribute-list form's 5.4 KB. 5,237 bytes on main
/// e12bbd4cab in the attribute-list form, 15,037 with U6's builders and
/// 6,911 with the folds and the builders' own pushes (Nov 8); 6,638 on
/// main 0dbed639.
const SIDEBAR_BUDGET: usize = 7_000;

/// composer's view, in gzipped bytes: 2% over the 2,044 it has on main
/// 2286ff164c once each void tag takes a block that holds nothing, as its
/// `textarea` and `radio` do (a CI host, Nov 9): 3,510 there before. On main
/// e12bbd4cab it was 1,245 in the attribute-list form, 6,751 with U6's builders
/// and 3,578 with the folds and the builders' own pushes, and 3,590 on main
/// 0dbed639. Measured against the page that draws one text node instead, as the
/// sidebar is, composer went from 11,381 to 12,679 bytes when a change grew
/// lsc/page's loop by 1,285 bytes, with no change to its view; hence its own
/// baseline.
const COMPOSER_BUDGET: usize = 2_085;

/// composer's call of its view, which its baseline replaces with one text.
const COMPOSER_VIEW: &str = "page.render(s, shown, view(m))";

/// `bytes` gzipped as `gzip -9` gzips it (tests/node_library_size.rs).
fn gzipped(bytes: &[u8]) -> usize {
    let mut child = Command::new("gzip")
        .args(["-9", "-c", "-n"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("gzip runs");
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    out.stdout.len()
}

/// Builds `source` as the page `name` and returns its gzipped size, after
/// printing its raw and gzipped sizes.
fn page(dir: &Path, name: &str, source: &str) -> usize {
    let file = format!("{name}.dom.lsc");
    let out = format!("{name}.dom.mjs");
    std::fs::write(dir.join(&file), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "--target", "dom", "-o", &out, &file])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "lsc build {file} failed:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let js = std::fs::read(dir.join(&out)).unwrap();
    let gz = gzipped(&js);
    println!("{name}: {} bytes raw, {gz} bytes gzipped", js.len());
    gz
}

#[test]
fn the_sidebar_and_composer_hold_their_own_code_to_a_budget() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc_ui_view_size")
        .join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let composer = include_str!("lsc_ui_view_size/composer.dom.lsc");
    assert!(composer.contains(COMPOSER_VIEW), "composer.dom.lsc no longer calls `{COMPOSER_VIEW}`");
    let composer_text = composer.replace(COMPOSER_VIEW, "page.render(s, shown, ui.text(m.draft))");
    let mut over = Vec::new();
    for (name, source, baseline, base, budget) in [
        (
            "sidebar",
            include_str!("lsc_ui_view_size/sidebar.dom.lsc"),
            "text",
            include_str!("lsc_ui_view_size/text.dom.lsc"),
            SIDEBAR_BUDGET,
        ),
        ("composer", composer, "composer-text", composer_text.as_str(), COMPOSER_BUDGET),
    ] {
        let own = page(&dir, name, source).saturating_sub(page(&dir, baseline, base));
        println!("{name}'s own code: {own} bytes gzipped (budget {budget})");
        if own > budget {
            over.push(format!("{name}'s own code is {own} bytes gzipped, over the {budget}-byte budget"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(over.is_empty(), "{}", over.join("\n"));
}
