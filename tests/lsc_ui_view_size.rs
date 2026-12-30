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

/// composer's view, in gzipped bytes. Its budget was first 2% over the 2,044 it
/// had on main 2286ff164c once each void tag takes a block that holds nothing, as its
/// `textarea` and `radio` do (a CI host, Nov 9): 3,510 there before. On main
/// e12bbd4cab it was 1,245 in the attribute-list form, 6,751 with U6's builders
/// and 3,578 with the folds and the builders' own pushes, and 3,590 on main
/// 0dbed639. Measured against the page that draws one text node instead, as the
/// sidebar is, composer went from 11,381 to 12,679 bytes when a change grew
/// lsc/page's loop by 1,285 bytes, with no change to its view; hence its own
/// baseline. The `consume` change raised it to 2,110: composer measured 2,101 with `consume: true`
/// in the carried membrane and builders, against 2,034 at merge base 0555552e.
/// +66 B to 2,176 (main measured 2,086): lib/ui refuses Consume+ in ui.onKey keys.
/// +14 B to 2,190 (measured 2,179): the onVisible re-land adds its builder to
/// the carried membrane, at the language lead's order to land it; the lead can reverse it.
/// +70 B to 2,260 (main ca8d8155eaa measured 2,177, the change 2,241): named frames
/// (`ui.framed(n, "name")`, `ui.lift("name")`) add their check and diff code to
/// the view's reach; the language lead approved the raise on Dec 4.
/// +20 B to 2,280 (Dec 7, language lead approval): shaking dead interface
/// helpers shrank both pages. At premerge caf703bfbcd6, composer was 750,219 raw /
/// 151,393 gzipped and composer-text 738,621 / 149,136 (own 2,257); after merge
/// 3412ad7213f3, composer was 590,687 / 129,462 and composer-text 579,089 /
/// 127,195 (own 2,267). Both pages lost 159,532 raw bytes, but the baseline
/// saved 10 more gzip bytes: the approximate difference rose 10 B as both shrank.
/// +580 B to 2,860 (Dec 18, the caret design's read half): composer's view
/// listens for input, so its page now carries the lazy caret runtime (the
/// selection reads and the UTF-16 to UTF-8 conversion), which its one-text
/// baseline, with no input listener, leaves out. At base 5142a3d2b66 composer
/// was 640,899 raw / 139,585 gzipped and composer-text 629,320 / 137,318 (own
/// 2,267); with the change, composer 644,495 / 140,631 and composer-text
/// 631,205 / 137,799 (own 2,832, +565). Leaner plain-page code then took 70 off
/// composer-text and 53 off composer: 644,281 / 140,578 and 630,927 / 137,729
/// (own 2,849). It needed the language lead's OK, and has it (Dec 18, 2026,
/// 4:25 PM ET); the lead can reverse it.
/// +1,050 B to 3,910 (Dec 18, the caret design's write half): the lazy caret
/// runtime composer's page carries gains the write side (the range's
/// conversion and apply, Q4's closing record, Q6's mapping, and the
/// membrane hooks that run them, which ride there so that plain pages pay
/// nothing): own 3,898, +1,049. It has the language lead's OK (Dec 18,
/// 2026, 6:15 PM ET); the lead can reverse it.
const COMPOSER_BUDGET: usize = 3_910;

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
