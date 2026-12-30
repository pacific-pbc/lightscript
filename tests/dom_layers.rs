//! M6 U5, layers:
//! dialogs, popovers, menus, listboxes, comboboxes and sheets, applied by
//! the membrane in headless Chrome under the host app's CSP, with trusted keys and
//! presses over the DevTools protocol (tests/support/cdp.rs); and
//! from a later plan's units, `ui.switch`, Radix's Switch ported
//! (F8), and punctuation key bindings, as an app's `[` (F29); and from
//! the hints design: hints, which show on a mouse's or a
//! pen's hover and on keyboard focus, and never on a touch; and a toast,
//! a manual popover (`ui.popover(manual: true)`), fixed to the
//! window's foot from a root far taller than the window.
//!
//! lib/ui/tests/layers makes, natively, every patch list each scene's model
//! can need, and tests/dom_layers/driver.js plays U4's loop with them and
//! asks this test for each key and press. Each scene runs on a page under
//! the host app's policy; the menu once more without the Popover API, the moves
//! once more without `moveBefore`, the sheet once more without
//! `checkVisibility`, and the keys and the menu once more as
//! on macOS, where `Mod+` is Meta and the layout's chord is Option: the
//! keys as Chrome reports the platform, the menu as Safari does.
//! Every check passes and no page records a CSP violation.
//!
//! On each scene's open states, tests/dom_layers/a11y.js measures the page
//! and lib/ui/tests/a11y, the accessibility checker in LightScript that
//! replaced axe-core (Nov 6: we port the npm packages we need rather than
//! import them), judges it natively: each state passes, and the same
//! state with a fault for each rule, put in the top modal or else in a box
//! fixed to the window, fails with each fault and no more. Each scene's
//! page measured at least one state, and each of the `A11Y_STATES` open
//! states four snapshots.
//! A missing Chrome is fetched, or fails the test
//! (tests/support/chrome.rs); `the_a11y_checker_judges_recorded_pages`
//! runs the checker on pages recorded from Chrome everywhere.

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::{Cdp, json_string, number};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_layers")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

/// `lsc args` in `dir` succeeds; its standard output.
fn passes(dir: &Path, args: &[&str]) -> String {
    let out: Output = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The page the driver runs in, built by the lsc under test with `lsc
/// build --target dom`, as tests/dom_membrane.rs's `PAGE_SOURCE`: its `main` does
/// nothing on the test's pages, none of which is at
/// `/lsc-membrane-never`, and the code past that check holds lsc/page's
/// loop, so the page keeps the membrane the driver calls (a page keeps
/// only the runtime its code reaches; the Rust lsc's library put
/// the driver in before that pass).
///
/// Its view, which `main` never shows, makes a drag (`ui.drag`), so the
/// page carries the drag runtime (compiler/lsc/carried/jsgen-runtime-drag.js), which a
/// build carries only for a page whose code makes a `ui.Drag`: the
/// scenes' drags come in as patch lists, which the page's code never
/// sees. It makes a scroller too (`ui.scrolled`, `ui.anchorEnd`, `ui.scrollTo`), for the
/// scroll runtime (compiler/lsc/carried/jsgen-runtime-scroll.js), on the same terms, and
/// reports a length and landed items (`ui.lengthOf`, `ui.landed`), for the observe runtime
/// (compiler/lsc/carried/jsgen-runtime-observe.js), which a build carries only for a page whose code makes them,
/// and scrolls by child (`ui.scrollToChild`, `ui.childAt`), for the child runtime
/// (compiler/lsc/carried/jsgen-runtime-child.js),
/// and a hint (`ui.hintFor`), for the hint runtime (jsgen-runtime-hint.js), and a paste
/// listener that accepts a link (`ui.onPasteOnly`), for the paste runtime
/// (jsgen-runtime-paste.js), and a pointer listener that captures
/// (`ui.onPointer`), for the pointer runtime (jsgen-runtime-pointer.js),
/// and a layer's exit (`ui.exitMotion`), for the exit
/// runtime (jsgen-runtime-exit.js), which every scene's page so carries: a
/// layer with no exit listener closes as it did without it. And a page
/// sheet (`ui.sheet(page: true)`), for the page sheet runtime
/// (jsgen-runtime-pagesheet.js), which the pagesheet scene drives.
const PAGE_SOURCE: &str = "import lsc/ui
import lsc/page

fn snaps() -> List<ui.Snap<int>>:
  [ui.snap(\"0px\", 1), ui.snap(\"100%\", 2)]

fn card(n: int) -> ui.Node<int>:
  ui.div(
    scroll_to: ui.scrollToChild(.y, 0, 1)
    attrs: [ui.onChildAt(ui.childAt(.y, .start, 4))]
  ): .p(f'${n}')

fn view(n: int) -> ui.Node<int>:
  ui.div(
    id: \"n\"
    on_scroll: ui.scrolled(1)
    anchor_end: ui.anchorEnd(48, 2)
    on_length: ui.lengthOf(\"--u\", 2)
    on_landed: ui.landed(\"data-body\", \"data-voice\", 3)
    scroll_to: ui.jumpToEnd(1)
    drag: ui.drag(.y, at: 0, snaps: snaps())
    attrs: [ui.popover(), ui.hintFor(\"t\"), ui.exitMotion()]
  ):
    .add(card(n))
    .textarea(label: \"p\", attrs: [ui.onPasteOnly(4, accept: [.url])])
    .div(attrs: ui.onPointer(5, move: 6, capture: true)): .p(\"g\")
    .section(attrs: [ui.sheet(page: true), ui.role(\"dialog\"), ui.label(\"s\"), ui.returnFocusTo(\"n\")]): .p(\"s\")

fn main[dom]():
  if dom.links.path() != \"/lsc-membrane-never\": return
  s: page.Screen<int> = page.screen(1)
  let mut shown: page.Shown<int> = page.empty()
  now shown = page.render(s, shown, view(0))
  e <= page.next(s, mut shown)
  if e is null: dom.writeText(\"none\")
";

/// lib/ui/tests/layers' output for `wanted` scenes, run natively, as
/// tests/dom_membrane.rs runs lib/ui/tests/membrane.
fn scenes(dir: &Path, wanted: &[&str]) -> String {
    let package = dir.join("scenes");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/layers/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    write(&package, "package.lsc", &manifest);
    write(&package, "main.lsc", include_str!("../lib/ui/tests/layers/main.lsc"));
    passes(&package, &["pkg", "lock", "."]);
    let mut args = vec!["run", ".", "--"];
    args.extend_from_slice(wanted);
    passes(&package, &args).trim_end().to_string()
}

/// Extracts the JSON object for `scene` from the top-level map printed by
/// lib/ui/tests/layers.
fn scene_json<'a>(json: &'a str, scene: &str) -> &'a str {
    let bytes = json.as_bytes();
    let mut i = 0;
    let skip_ws = |i: &mut usize| {
        while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
            *i += 1;
        }
    };
    let skip_str = |i: &mut usize| {
        assert_eq!(bytes.get(*i), Some(&b'"'), "expected JSON string");
        *i += 1;
        while *i < bytes.len() {
            match bytes[*i] {
                b'\\' => *i += 2,
                b'"' => {
                    *i += 1;
                    return;
                }
                _ => *i += 1,
            }
        }
        panic!("unterminated JSON string");
    };
    skip_ws(&mut i);
    assert_eq!(bytes.get(i), Some(&b'{'), "scenes JSON does not start with '{{'");
    i += 1;
    loop {
        skip_ws(&mut i);
        if bytes.get(i) == Some(&b'}') {
            panic!("no {scene:?} in the scenes");
        }
        let key_start = i + 1;
        skip_str(&mut i);
        let key = &json[key_start..i - 1];
        skip_ws(&mut i);
        assert_eq!(bytes.get(i), Some(&b':'), "missing ':' after scene key {key:?}");
        i += 1;
        skip_ws(&mut i);
        let val_start = i;
        assert_eq!(bytes.get(i), Some(&b'{'), "scene {key:?} value is not a JSON object");
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => skip_str(&mut i),
                b'{' => {
                    depth += 1;
                    i += 1;
                }
                b'}' => {
                    depth -= 1;
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => i += 1,
            }
        }
        if key == scene {
            return &json[val_start..i];
        }
        skip_ws(&mut i);
        if bytes.get(i) == Some(&b',') {
            i += 1;
        }
    }
}

/// The text of the JSON string at `{"html":"` in a single scene's JSON
/// object, which escapes only `\`, `"` and newlines (lib/ui/tests/layers'
/// `jsonText`).
fn first_paint(scene_obj: &str, scene: &str) -> String {
    const PREFIX: &str = "{\"html\":\"";
    let rest =
        scene_obj.strip_prefix(PREFIX).unwrap_or_else(|| panic!("{scene:?} does not start with {PREFIX}"));
    let mut text = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return text,
            '\\' => match chars.next() {
                Some('n') => text.push('\n'),
                Some(other) => text.push(other),
                None => break,
            },
            c => text.push(c),
        }
    }
    panic!("{scene:?}'s first paint does not end");
}

const NONCE: &str = "m6u5n0nce";

/// The host app's Content Security Policy (M1), as tests/dom_membrane.rs has it.
const CSP: &str = "default-src 'none'; script-src 'nonce-m6u5n0nce'; style-src 'self' 'nonce-m6u5n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// A page that records each CSP violation in `#violations`, holds the
/// scene's first paint `@HTML@` under the root and loads the module.
/// Outside the root are a heading, a paragraph of text and a button. Its
/// rules show every closed dialog and popover and give them transitions,
/// which the membrane's hold must outrank, but for the exit scene's (`.x`),
/// which show as the browser shows them and leave by their `data-state`; make the page tall, so that it
/// scrolls; and lay out the sheet's frame and the flow scene's boxes, one
/// scaled 2x and not positioned, and two right to left.
/// `@SETUP@` runs first, and
/// `@MODE@` names the page for the driver.
const PAGE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>m6 u5 layers</title>
<style nonce="@NONCE@">
body { margin: 8px; font: 16px sans-serif; color: #000; background: #fff; }
#outside-text { margin: 0; padding: 12px 0; }
.tall { height: 2000px; }
dialog, [popover], #lsc-app-sheet, #lsc-app-fsheet, .fmenu, .fauto { display: block !important; transition: display 5s allow-discrete, overlay 5s allow-discrete, opacity 5s; }
.frame { position: relative; height: 240px; border: 1px solid #000; }
#lsc-app-sheet { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.25); }
.panel { position: absolute; top: 0; right: 0; bottom: 0; width: 50%; background: #fff; }
.drawer { position: fixed; inset: auto 0 0 0; margin: 0; width: auto; max-width: none; border: 0; padding: 12px; background: #fff; }
.drawer::backdrop { background: rgba(0, 0, 0, 0.25); }
.active { outline: 2px solid #000; }
button { min-height: 28px; min-width: 28px; }
input[type="radio"] { width: 24px; height: 24px; margin: 4px; }
.knob { display: block; width: 20px; height: 20px; }
#lsc-app-feedback, #lsc-app-notes, #lsc-app-dfield { min-height: 28px; }
#lsc-app-lsheet { position: absolute; inset: 0; overflow: hidden; }
#lsc-app-endBtn { margin-left: 320px; }
#lsc-app-ends, #lsc-app-rtls { width: 240px; }
#lsc-app-rtls { direction: rtl; }
#lsc-app-rtlBtn { margin-left: 260px; }
.rtl, .frtl { width: 360px; }
.flowbox, .frtl { position: relative; }
.flowbox { margin-left: 320px; width: max-content; }
.ffree { background: #fff; border: 1px solid #000; padding: 4px; }
.fmenu { width: 240px; background: #fff; border: 1px solid #000; z-index: 1; }
.fauto { background: #fff; border: 1px solid #000; z-index: 1; }
.scaled { transform: scale(2); transform-origin: 0 0; width: 320px; height: 40px; margin-bottom: 48px; }
.nobox { display: contents; width: 100px; }
.gutter { overflow-y: scroll; }
#lsc-app-scBtn { margin-left: 200px; }
#lsc-app-fsheet { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.25); }
.flowfoot { position: relative; width: 300px; padding-top: 8px; }
#lsc-app-footBtn { margin-left: 180px; }
#lsc-app-edgeRight { display: block; margin-left: auto; }
#lsc-app-edgeFoot { margin-top: 600px; }
#lsc-app-rightMenuBtn { display: block; margin-left: auto; }
#lsc-app-edgeTallTip { width: min-content; }
.bnd { position: relative; width: 300px; height: 200px; margin: 120px 0 40px 200px; border: 1px solid #000; }
#lsc-app-bndBtn { position: absolute; top: 20px; right: 0; }
#lsc-app-bndRBtn { position: absolute; top: 100px; right: 0; }
#lsc-app-bndLBtn { position: absolute; top: 150px; left: 0; }
#lsc-app-bndWBtn { position: absolute; top: 60px; left: 0; }
#lsc-app-bndHBtn { position: absolute; top: 0; left: 100px; }
.bpop { width: 160px; height: 60px; background: #fff; border: 1px solid #000; box-sizing: border-box; }
.spbox { position: relative; width: 320px; height: 220px; margin: 120px 0 40px 200px; border: 1px solid #000; }
.spowner { position: absolute; bottom: 8px; right: 8px; padding: 6px; border: 1px solid #000; }
.sppin { position: absolute; top: 16px; right: 8px; width: 12px; height: 12px; background: #000; }
.sppin-alt { top: 160px; right: auto; left: 8px; }
.tips button { display: block; margin: 14px 0 14px 300px; }
.tips #lsc-app-tledge { margin-left: 0; }
.tips #lsc-app-tredge { margin-left: auto; margin-right: 0; }
.tips #lsc-app-tclamp { margin-top: 400px; }
#lsc-app-tclampTip { width: min-content; }
.hflow { position: relative; margin-top: 160px; }
#lsc-app-flowTall { height: 3000px; }
.dframe { position: relative; height: 260px; margin-top: 8px; border: 1px solid #000; overflow: hidden; }
.dpanel { position: absolute; left: 0; right: 0; bottom: 0; height: 200px; padding: 8px; box-sizing: border-box; background: #eee; border-top: 1px solid #000; transform: translateY(var(--lsc-drag, 0px)); transition: transform 200ms linear; }
.dpanel[data-lsc-at="0"] { --lsc-drag: 0px; }
.dpanel[data-lsc-at="1"] { --lsc-drag: 100%; }
.dlist { width: 200px; height: 50px; overflow-y: auto; }
.dlist p { margin: 0; height: 24px; }
.drows { margin: 0; padding: 0; list-style: none; }
.drow { height: 40px; line-height: 40px; border: 1px solid #000; background: #fff; transform: translateX(var(--lsc-drag, 0px)); transition: transform 200ms linear; }
.drow > span { display: block; }
.drow[data-lsc-at="0"] { --lsc-drag: 0px; }
.drow[data-lsc-at="1"] { --lsc-drag: -80px; }
.ttall { height: 3000px; }
@keyframes sl-pop-away { from { opacity: 1; } to { opacity: 0; } }
@keyframes sl-fade { from { color: #000; } to { color: #888; } }
.idle, .leave, .still, .nokf, .hid, .trans { padding: 8px; border: 1px solid #000; opacity: 1; }
.trans { opacity: 0.2; transition: opacity 600ms linear; }
.leave { animation: sl-pop-away 600ms linear forwards, sl-fade 100ms linear; }
.leave .kid { display: block; animation: sl-pop-away 40ms linear; }
.still { animation: none; }
.nokf { animation: sl-missing 600ms; }
.hid { display: none; animation: sl-pop-away 600ms; }
.car { display: flex; width: 300px; height: 60px; overflow-x: auto; overflow-y: hidden; }
.card { flex: 0 0 300px; height: 40px; border: 1px solid #000; box-sizing: border-box; }
.log { width: 300px; height: 200px; overflow-y: auto; margin: 0; }
.obs { --obs-unit: 1.5rem; }
.obs.wide { --obs-unit: 40px; }
.logrow { height: 40px; margin: 0; border-bottom: 1px solid #ccc; box-sizing: border-box; }
.toast { position: fixed; inset: auto 8px 0 auto; margin: 0; padding: 8px; border: 1px solid #000; background: #fff; }
.phandle { width: 120px; height: 48px; border: 1px solid #000; box-sizing: border-box; }
.prow { width: 240px; height: 40px; margin-top: 16px; border: 1px solid #000; box-sizing: border-box; }
.pfree { width: 200px; height: 60px; margin-top: 16px; border: 1px solid #000; box-sizing: border-box; }
.pmenu { width: 200px; height: 40px; margin-top: 8px; border: 1px solid #000; box-sizing: border-box; }
@keyframes x-out { from { opacity: 1; } to { opacity: 0; } }
dialog.x, [popover].x { display: revert !important; transition: none; }
.xmenu, .xpop, .xzero, .xcap { background: #fff; border: 1px solid #000; }
.xmenu[data-state="closed"] { animation: x-out 500ms linear forwards; }
.xpop[data-state="closed"] { opacity: 0; transition: opacity 300ms linear; }
.xzero[data-state="closed"] { opacity: 0; transition: opacity 0s; }
.xcap[data-state="closed"] { animation: x-out 400ms linear forwards paused; }
dialog.xdlg { transition: opacity 300ms linear, display 300ms allow-discrete, overlay 300ms allow-discrete; }
dialog.xdlg[data-state="closed"] { opacity: 0; }
.xframe { position: relative; height: 120px; border: 1px solid #000; }
.xsheet { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.25); }
.xsheet[data-state="closed"] { opacity: 0; transition: opacity 500ms linear; }
.pshead { position: sticky; top: 0; z-index: 10; height: 48px; margin: 0; background: #fff; }
.pshead p { margin: 0; }
.psmain { display: flex; }
.psread { flex: 1; height: 1800px; }
#lsc-app-pside { width: 320px; background: #fff; }
.psread button { display: block; }
#lsc-app-pside[popover] { position: fixed; inset: 0 0 0 auto; width: 260px; height: 100%; max-height: none; margin: 0; border: 0; padding: 8px; box-sizing: border-box; transition: none; }
#lsc-app-pside::backdrop { background-color: rgba(0, 0, 0, 0.5); }
#lsc-app-lsSheet, #lsc-app-lsIn { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.25); }
#lsc-app-lsPage { background: #fff; }
#lsc-app-lsPage[popover] { position: fixed; inset: 0 0 0 auto; width: 320px; height: 100%; max-height: none; margin: 0; border: 0; padding: 8px; box-sizing: border-box; transition: none; }
#lsc-app-lsPage::backdrop { background-color: rgba(0, 0, 0, 0.5); }
</style>
</head>
<body>
<h1>Layers</h1>
<pre id="violations"></pre>
<script nonce="@NONCE@">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + " " + e.blockedURI + "\n";
});
</script>
<p id="outside-text">The page's own text, outside the root.</p>
<button id="outside">outside</button>
<div id="app">@HTML@</div>
<div class="tall"></div>
<script nonce="@NONCE@">
@SETUP@
globalThis.lscTestMode = "@MODE@";
</script>
<script type="module" nonce="@NONCE@" src="/layers-@SCENE@.mjs" data-lsc-root="app"></script>
</body>
</html>
"#;

/// Takes the Popover API away, as in a browser from before it.
const NO_POPOVER: &str = "delete HTMLElement.prototype.showPopover;\n\
delete HTMLElement.prototype.hidePopover;\n\
delete HTMLElement.prototype.togglePopover;";

/// Takes `moveBefore` away, as in a browser from before Chrome 133.
const NO_MOVE: &str = "delete Element.prototype.moveBefore;";

/// Takes `checkVisibility` away, as in Safari before 17.4, so the membrane
/// judges whether the page draws an element from its boxes and its computed
/// `visibility`.
const NO_VIS: &str = "delete Element.prototype.checkVisibility;";

/// Says the engine has no CSS anchor positioning, as Safari before 26 and
/// Firefox, so the membrane measures where an anchored popover goes.
const NO_ANCHOR: &str = "{ const has = CSS.supports; CSS.supports = function (p, v) { return /^(anchor-name|position-anchor|position-area|position-try-fallbacks)$/.test(String(p)) ? false : Reflect.apply(has, CSS, arguments); }; }";

/// Makes the page macOS's before its module loads, as Chrome on a Mac
/// reports its platform: `$mOs` (compiler/lsc/carried/jsgen-runtime-dom.js) reads
/// `navigator.userAgentData.platform`, then `navigator.platform`.
const MAC: &str = "Object.defineProperty(Navigator.prototype, \"userAgentData\", { get: () => ({ platform: \"macOS\" }), configurable: true });\n\
Object.defineProperty(Navigator.prototype, \"platform\", { get: () => \"MacIntel\", configurable: true });";

/// Makes the page macOS's as Safari and Firefox report it, with no
/// `userAgentData`.
const MAC_SAFARI: &str = "Object.defineProperty(Navigator.prototype, \"userAgentData\", { get: () => undefined, configurable: true });\n\
Object.defineProperty(Navigator.prototype, \"platform\", { get: () => \"MacIntel\", configurable: true });";

/// Makes the page Windows' as Chrome on Windows reports it, where AltGr
/// comes as Ctrl and Alt and types its character.
const WIN: &str = "Object.defineProperty(Navigator.prototype, \"userAgentData\", { get: () => ({ platform: \"Windows\" }), configurable: true });\n\
Object.defineProperty(Navigator.prototype, \"platform\", { get: () => \"Win32\", configurable: true });";

/// Makes the page Apple's by `userAgentData` alone, whose platform `$mOs`
/// matches exactly against `macOS` and `iOS`: the
/// `navigator.platform` it would fall back to is Linux's.
const IOS: &str = "Object.defineProperty(Navigator.prototype, \"userAgentData\", { get: () => ({ platform: \"iOS\" }), configurable: true });\n\
Object.defineProperty(Navigator.prototype, \"platform\", { get: () => \"Linux armv8l\", configurable: true });";

/// Keeps each line the page writes with `console.error` in
/// `lscConsole`, from before the module loads, which takes `console.error`
/// as it loads: the page sheet scene reads the membrane's line about bare
/// text beside a page sheet's path.
const CONSOLE: &str = "{ const e = console.error; globalThis.lscConsole = []; console.error = function (...a) { globalThis.lscConsole.push(a.map(String).join(\" \")); return Reflect.apply(e, console, a); }; }";

/// The pages, each a scene and a variant.
const MODES: [&str; 45] = [
    "menu",
    "menu-fallback",
    "menu-safari",
    "menu-noanchor",
    "modal",
    "nested",
    "locked",
    "lockedsheet",
    "sheet",
    "sheet-novis",
    "drag",
    "popup",
    "moves",
    "moves-nomove",
    "switch",
    "keys",
    "keys-mac",
    "keys-win",
    "keys-ios",
    "flow",
    "flow-fallback",
    "hint",
    "hint-fallback",
    "hint-noanchor",
    "tip",
    "tip-escape",
    "tip-escape2",
    "toast",
    "toast-fallback",
    "anim",
    "exit",
    "exit-fallback",
    "scroll",
    "scroll-nomove",
    "scrollheld",
    "carousel",
    "observe",
    "unobserve",
    "pointer",
    "pointer-mac",
    "pagesheet",
    "splitpopup",
    "lockscroll",
    "manualdrop",
    "manualdrop-fallback",
];

struct Shard {
    modes: &'static [&'static str],
    a11y_states: usize,
}

/// The 45 modes split across 8 shards of about a minute each in headless
/// Chrome, with each scene's variants in one shard except the tip scene's,
/// whose two Escape suites run apart. `every_mode_is_in_one_shard` checks
/// that every mode in `MODES` appears in exactly one shard and that
/// `a11y_states` sums to `A11Y_STATES`.
const SHARDS: [Shard; 8] = [
    Shard { modes: &["tip-escape2"], a11y_states: 0 },
    Shard { modes: &["tip", "tip-escape"], a11y_states: 1 },
    Shard {
        modes: &["hint", "hint-noanchor", "hint-fallback", "exit", "exit-fallback", "locked"],
        a11y_states: 3,
    },
    Shard {
        modes: &[
            "menu",
            "menu-noanchor",
            "menu-fallback",
            "menu-safari",
            "pointer",
            "pointer-mac",
            "nested",
            "splitpopup",
        ],
        a11y_states: 6,
    },
    Shard { modes: &["flow", "flow-fallback", "modal", "lockedsheet"], a11y_states: 7 },
    Shard {
        modes: &[
            "sheet",
            "sheet-novis",
            "pagesheet",
            "toast",
            "toast-fallback",
            "manualdrop",
            "manualdrop-fallback",
            "switch",
            "popup",
        ],
        a11y_states: 9,
    },
    Shard { modes: &["scroll", "scroll-nomove", "scrollheld", "drag"], a11y_states: 3 },
    Shard {
        modes: &[
            "carousel",
            "observe",
            "unobserve",
            "anim",
            "lockscroll",
            "keys",
            "keys-mac",
            "keys-win",
            "keys-ios",
            "moves",
            "moves-nomove",
        ],
        a11y_states: 8,
    },
];

/// The protocol's key fields for a key name the driver asks for.
fn key_fields(name: &str) -> (String, String, u32, String) {
    let named = |key: &str, code: &str, vk: u32, text: &str| {
        (key.to_string(), code.to_string(), vk, text.to_string())
    };
    match name {
        "Tab" => named("Tab", "Tab", 9, ""),
        "Escape" => named("Escape", "Escape", 27, ""),
        "Enter" => named("Enter", "Enter", 13, "\r"),
        "Space" => named(" ", "Space", 32, " "),
        "ArrowDown" => named("ArrowDown", "ArrowDown", 40, ""),
        "ArrowUp" => named("ArrowUp", "ArrowUp", 38, ""),
        "ArrowLeft" => named("ArrowLeft", "ArrowLeft", 37, ""),
        "ArrowRight" => named("ArrowRight", "ArrowRight", 39, ""),
        "Home" => named("Home", "Home", 36, ""),
        "PageUp" => named("PageUp", "PageUp", 33, ""),
        "End" => named("End", "End", 35, ""),
        "[" => named("[", "BracketLeft", 219, "["),
        "/" => named("/", "Slash", 191, "/"),
        // A US keyboard's `?` is Shift and `/`.
        "?" => named("?", "Slash", 191, "?"),
        letter if letter.len() == 1 && letter.chars().all(|c| c.is_ascii_lowercase()) => {
            let upper = letter.to_ascii_uppercase();
            (letter.to_string(), format!("Key{upper}"), u32::from(upper.as_bytes()[0]), letter.to_string())
        }
        other => panic!("the driver asked for a key this test does not know: {other:?}"),
    }
}

/// Does one ask of the driver's; the answer to give it.
fn answer(cdp: &mut Cdp, session: &str, ask: &str) -> Result<String, String> {
    let words: Vec<&str> = ask.split(' ').collect();
    match words[0] {
        "key" => {
            let (key, code, vk, text) = key_fields(words[1]);
            let shift = words.contains(&"shift");
            let ctrl = words.contains(&"ctrl");
            let alt = words.contains(&"alt");
            // macOS's Command.
            let meta = words.contains(&"meta");
            let repeat = words.contains(&"repeat");
            // The page's platform, which the driver names: a
            // chord with Meta types nothing, and one with Ctrl types only
            // on Windows with Alt, its AltGr; macOS's Ctrl+Option and
            // Linux's Ctrl and Alt type nothing.
            let windows = words.contains(&"win");
            let text = if meta || (ctrl && !(alt && windows)) { String::new() } else { text };
            let down = if text.is_empty() { "rawKeyDown" } else { "keyDown" };
            // The DevTools protocol's modifier bits: Alt 1, Ctrl 2, Meta 4,
            // Shift 8.
            let modifiers = (if shift { 8 } else { 0 })
                + (if meta { 4 } else { 0 })
                + (if ctrl { 2 } else { 0 })
                + u32::from(alt);
            for kind in [down, "keyUp"] {
                let text = if kind == "keyDown" {
                    format!(",\"text\":{}", json_string(&text))
                } else {
                    String::new()
                };
                let params = format!(
                    "{{\"type\":\"{kind}\",\"key\":{},\"code\":\"{code}\",\"windowsVirtualKeyCode\":{vk},\"modifiers\":{},\"autoRepeat\":{repeat}{text}}}",
                    json_string(&key),
                    modifiers
                );
                cdp.call(Some(session), "Input.dispatchKeyEvent", &params)?;
            }
            Ok(String::new())
        }
        "paste" => {
            // The clipboard holds the text (a word, so one with no space), then Ctrl+V's
            // paste command goes to the focused field, which is what a user's paste does.
            cdp.call(
                None,
                "Browser.grantPermissions",
                "{\"permissions\":[\"clipboardReadWrite\",\"clipboardSanitizedWrite\"]}",
            )?;
            let write = format!(
                "{{\"expression\":{},\"awaitPromise\":true,\"userGesture\":true}}",
                json_string(&format!("navigator.clipboard.writeText({})", json_string(words[1])))
            );
            cdp.call(Some(session), "Runtime.evaluate", &write)?;
            for kind in ["rawKeyDown", "keyUp"] {
                let params = format!(
                    "{{\"type\":\"{kind}\",\"key\":\"v\",\"code\":\"KeyV\",\"windowsVirtualKeyCode\":86,\"modifiers\":2,\"commands\":[\"paste\"]}}"
                );
                cdp.call(Some(session), "Input.dispatchKeyEvent", &params)?;
            }
            Ok(String::new())
        }
        "undo" => {
            // Ctrl+Z with the undo command, as a user's undo in a field.
            for kind in ["rawKeyDown", "keyUp"] {
                let params = format!(
                    "{{\"type\":\"{kind}\",\"key\":\"z\",\"code\":\"KeyZ\",\"windowsVirtualKeyCode\":90,\"modifiers\":2,\"commands\":[\"undo\"]}}"
                );
                cdp.call(Some(session), "Input.dispatchKeyEvent", &params)?;
            }
            Ok(String::new())
        }
        "press" => {
            let (x, y) = (words[1], words[2]);
            for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
                let params = format!(
                    "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{}\",\"buttons\":{buttons},\"clickCount\":{}}}",
                    if kind == "mouseMoved" { "none" } else { "left" },
                    if kind == "mouseMoved" { 0 } else { 1 }
                );
                cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
            }
            Ok(String::new())
        }
        "rclick" => {
            // A right press and release, which Chrome answers with a
            // `contextmenu` event on the element under it.
            let (x, y) = (words[1], words[2]);
            for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 2), ("mouseReleased", 0)] {
                let params = format!(
                    "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{}\",\"buttons\":{buttons},\"clickCount\":{}}}",
                    if kind == "mouseMoved" { "none" } else { "right" },
                    if kind == "mouseMoved" { 0 } else { 1 }
                );
                cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
            }
            Ok(String::new())
        }
        "move" => {
            // A mouse, or a pen hovering:
            // the pointer's kind is the protocol's `pointerType`.
            let (x, y) = (words[1], words[2]);
            let kind = if words.contains(&"pen") { "pen" } else { "mouse" };
            let params = format!(
                "{{\"type\":\"mouseMoved\",\"x\":{x},\"y\":{y},\"button\":\"none\",\"buttons\":0,\"pointerType\":\"{kind}\"}}"
            );
            cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
            Ok(String::new())
        }
        "touch" => {
            // A tap, which the page sees as touch pointer events.
            let (x, y) = (words[1], words[2]);
            cdp.call(
                Some(session),
                "Emulation.setTouchEmulationEnabled",
                "{\"enabled\":true,\"maxTouchPoints\":1}",
            )?;
            let start = format!("{{\"type\":\"touchStart\",\"touchPoints\":[{{\"x\":{x},\"y\":{y}}}]}}");
            cdp.call(Some(session), "Input.dispatchTouchEvent", &start)?;
            cdp.call(
                Some(session),
                "Input.dispatchTouchEvent",
                "{\"type\":\"touchEnd\",\"touchPoints\":[]}",
            )?;
            Ok(String::new())
        }
        "touchdrag" | "mousedrag" => {
            // A drag from (x0, y0) to (x1, y1) in `steps` moves over `ms`
            // milliseconds: a touch's, or a mouse's with its button down.
            let p: Vec<f64> = words[1..6].iter().map(|w| w.parse().unwrap()).collect();
            let (x0, y0, x1, y1, steps) = (p[0], p[1], p[2], p[3], p[4] as u32);
            let ms: u64 = words[6].parse().unwrap();
            let touch = words[0] == "touchdrag";
            if touch {
                cdp.call(
                    Some(session),
                    "Emulation.setTouchEmulationEnabled",
                    "{\"enabled\":true,\"maxTouchPoints\":1}",
                )?;
            }
            // Each event carries the time it is meant to happen at, in seconds
            // since 1970 as the protocol takes it, laid out on the drag's own
            // schedule, so a page that handles the events late still reads
            // the speed the drag had.
            let base =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
            let step_s = ms as f64 / 1000.0 / f64::from(steps.max(1));
            let send = |cdp: &mut Cdp, kind: &str, x: f64, y: f64, at: f64| {
                let sent = if touch {
                    let points =
                        if kind == "touchEnd" { String::new() } else { format!("{{\"x\":{x},\"y\":{y}}}") };
                    cdp.call(
                        Some(session),
                        "Input.dispatchTouchEvent",
                        &format!("{{\"type\":\"{kind}\",\"touchPoints\":[{points}],\"timestamp\":{at}}}"),
                    )
                } else {
                    let (buttons, button, count) = match kind {
                        "mousePressed" => (1, "left", 1),
                        "mouseReleased" => (0, "left", 1),
                        "mouseMoved" if x != x0 || y != y0 => (1, "left", 0),
                        _ => (0, "none", 0),
                    };
                    cdp.call(
                        Some(session),
                        "Input.dispatchMouseEvent",
                        &format!(
                            "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{button}\",\"buttons\":{buttons},\"clickCount\":{count},\"timestamp\":{at}}}"
                        ),
                    )
                };
                sent.map(|_| ())
            };
            if !touch {
                send(cdp, "mouseMoved", x0, y0, base)?;
            }
            send(cdp, if touch { "touchStart" } else { "mousePressed" }, x0, y0, base)?;
            for i in 1..=steps {
                let f = f64::from(i) / f64::from(steps);
                if ms > 0 {
                    std::thread::sleep(Duration::from_millis(ms / u64::from(steps)));
                }
                send(
                    cdp,
                    if touch { "touchMove" } else { "mouseMoved" },
                    x0 + (x1 - x0) * f,
                    y0 + (y1 - y0) * f,
                    base + step_s * f64::from(i),
                )?;
            }
            send(
                cdp,
                if touch { "touchEnd" } else { "mouseReleased" },
                x1,
                y1,
                base + step_s * f64::from(steps),
            )?;
            Ok(String::new())
        }
        "mousehold" | "mouseto" | "mouseup" => {
            // A mouse's left button held down for the page to act in the
            // middle of it: down at a point (after a move there), moves with
            // the button held, and the release at a point.
            let (x, y) = (words[1], words[2]);
            let steps: &[(&str, &str, u32, u32)] = match words[0] {
                "mousehold" => &[("mouseMoved", "none", 0, 0), ("mousePressed", "left", 1, 1)],
                "mouseto" => &[("mouseMoved", "left", 1, 0)],
                _ => &[("mouseReleased", "left", 0, 1)],
            };
            for (kind, button, buttons, count) in steps {
                let params = format!(
                    "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{button}\",\"buttons\":{buttons},\"clickCount\":{count}}}"
                );
                cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
            }
            Ok(String::new())
        }
        "twohold" | "twoto" | "twoup" => {
            // Two touches at once, as a second finger on a dragged element:
            // down together, moved together in one touch event, up together.
            let kind = match words[0] {
                "twohold" => "touchStart",
                "twoto" => "touchMove",
                _ => "touchEnd",
            };
            let points = if kind == "touchEnd" {
                String::new()
            } else {
                if words.len() < 5 {
                    return Err(format!("{} takes two points", words[0]));
                }
                format!(
                    "{{\"x\":{},\"y\":{},\"id\":0}},{{\"x\":{},\"y\":{},\"id\":1}}",
                    words[1], words[2], words[3], words[4]
                )
            };
            if kind == "touchStart" {
                cdp.call(
                    Some(session),
                    "Emulation.setTouchEmulationEnabled",
                    "{\"enabled\":true,\"maxTouchPoints\":2}",
                )?;
            }
            cdp.call(
                Some(session),
                "Input.dispatchTouchEvent",
                &format!("{{\"type\":\"{kind}\",\"touchPoints\":[{points}]}}"),
            )?;
            Ok(String::new())
        }
        "touchhold" | "touchto" | "touchup" | "touchcancel" => {
            // A touch held down for the page to act in the middle of it.
            let kind = match words[0] {
                "touchhold" => "touchStart",
                "touchto" => "touchMove",
                "touchcancel" => "touchCancel",
                _ => "touchEnd",
            };
            let points = if kind == "touchEnd" || kind == "touchCancel" {
                String::new()
            } else {
                format!("{{\"x\":{},\"y\":{}}}", words[1], words[2])
            };
            if kind == "touchStart" {
                cdp.call(
                    Some(session),
                    "Emulation.setTouchEmulationEnabled",
                    "{\"enabled\":true,\"maxTouchPoints\":1}",
                )?;
            }
            // The time the event is meant to happen at, in seconds since 1970 as
            // the protocol takes it. A press stamps itself now and answers with
            // it; a move, release or cancel takes its own as its last word. One
            // with none is stamped when it is sent, so it lands as late as this
            // test's round trips make it: a drag reads its speed from those
            // times, and a gap of over 100 ms between two moves, as a loaded
            // host can make, leaves it none.
            let at = if kind == "touchStart" {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
                Some(now.as_secs_f64())
            } else {
                words.get(if kind == "touchMove" { 3 } else { 1 }).and_then(|w| w.parse::<f64>().ok())
            };
            let stamp = at.map(|t| format!(",\"timestamp\":{t}")).unwrap_or_default();
            cdp.call(
                Some(session),
                "Input.dispatchTouchEvent",
                &format!("{{\"type\":\"{kind}\",\"touchPoints\":[{points}]{stamp}}}"),
            )?;
            Ok(match (kind, at) {
                ("touchStart", Some(t)) => t.to_string(),
                _ => String::new(),
            })
        }
        "shot" => {
            // A screenshot, for a reviewer to see a hint: written only where `LSC_LAYERS_SHOTS`
            // names a folder.
            let got = cdp.call(Some(session), "Page.captureScreenshot", "{\"format\":\"png\"}")?;
            if let Some(dir) = std::env::var_os("LSC_LAYERS_SHOTS") {
                let at = got.find("\"data\":\"").ok_or("a screenshot with no data")? + 8;
                let end = got[at..].find('"').ok_or("a screenshot's data does not end")? + at;
                let png = unbase64(&got[at..end]).ok_or("a screenshot's data is not base64")?;
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(PathBuf::from(dir).join(format!("{}.png", words[1])), png)
                    .map_err(|e| e.to_string())?;
            }
            Ok(String::new())
        }
        "viewport" => {
            // The window's size in CSS pixels, as a phone's: the toast
            // scene's 390 by 844.
            let width: u32 = words[1].parse().map_err(|_| format!("viewport width {:?}", words[1]))?;
            let height: u32 = words[2].parse().map_err(|_| format!("viewport height {:?}", words[2]))?;
            cdp.call(
                Some(session),
                "Emulation.setDeviceMetricsOverride",
                &format!(
                    "{{\"width\":{width},\"height\":{height},\"deviceScaleFactor\":1,\"mobile\":false}}"
                ),
            )?;
            Ok(String::new())
        }
        "axtree" => {
            // Chrome's accessibility tree, whole, as the protocol gives it:
            // the driver reads each node's role, name, `modal` and whether
            // it is ignored.
            let _ = cdp.call(Some(session), "Accessibility.enable", "{}");
            cdp.call(Some(session), "Accessibility.getFullAXTree", "{}")
        }
        "backend" => {
            // The `backendNodeId` of the element with this id, which the
            // accessibility tree's nodes name and which stays while the
            // element does; 0 when no element has it, which the driver's
            // checks then report.
            Ok(cdp.backend_node(session, &format!("#{}", words[1])).unwrap_or(0).to_string())
        }
        "wheel" => {
            // A mouse wheel's turn at a point, `dy` pixels down.
            let params = format!(
                "{{\"type\":\"mouseWheel\",\"x\":{},\"y\":{},\"deltaX\":0,\"deltaY\":{}}}",
                words[1], words[2], words[3]
            );
            cdp.call(Some(session), "Input.dispatchMouseEvent", &params)?;
            Ok(String::new())
        }
        "motion" => {
            // The page's prefers-reduced-motion: `reduce`, or `no-preference`.
            let value = if words[1] == "reduce" { "reduce" } else { "no-preference" };
            cdp.call(
                Some(session),
                "Emulation.setEmulatedMedia",
                &format!("{{\"features\":[{{\"name\":\"prefers-reduced-motion\",\"value\":\"{value}\"}}]}}"),
            )?;
            Ok(String::new())
        }
        "counters" => {
            // A GC first, where the protocol gives one, so that the counts are
            // of what is still held.
            let _ = cdp.call(Some(session), "HeapProfiler.collectGarbage", "{}");
            let got = cdp.call(Some(session), "Memory.getDOMCounters", "{}")?;
            Ok(format!(
                "{} {} {}",
                number(&got, "documents")?,
                number(&got, "nodes")?,
                number(&got, "jsEventListeners")?
            ))
        }
        other => Err(format!("the driver asked for {other:?}, which this test does not know")),
    }
}

/// Standard base64, with `=` padding, as the protocol writes a screenshot.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let bytes: Vec<u8> = text.bytes().filter(|&c| c != b'=' && c != b'\\').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let v: Vec<u8> = chunk.iter().map(|&c| value(c)).collect::<Option<_>>()?;
        let n = v.iter().enumerate().fold(0u32, |n, (i, &x)| n | (u32::from(x) << (18 - 6 * i)));
        for k in 0..v.len().saturating_sub(1) {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    Some(out)
}

fn unhex(hex: &str) -> String {
    let bytes: Vec<u8> =
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(b'?')).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Opens `url` and serves the driver's asks until it is done: its report,
/// and the page's CSP violations.
fn drive(cdp: &mut Cdp, url: &str) -> Result<(String, String), String> {
    let session = cdp.open(url)?;
    loop {
        let ask = cdp.evaluate(&session, "lscNext()")?;
        if let Some(hex) = ask.strip_prefix("done ") {
            let violations = cdp.evaluate(
                &session,
                "[...new TextEncoder().encode(document.getElementById('violations').textContent)].map((b) => b.toString(16).padStart(2, '0')).join('')",
            )?;
            let _ = cdp.call(Some(&session), "Page.close", "{}");
            return Ok((unhex(hex), unhex(&violations)));
        }
        let reply = answer(cdp, &session, &ask)?;
        cdp.evaluate(&session, &format!("lscReply({})", json_string(&reply)))?;
    }
}

fn run_layers_shard(shard_index: usize) {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the layers' browser test is skipped");
        return;
    };
    let shard = &SHARDS[shard_index];
    let mut wanted_scenes: Vec<&str> = Vec::new();
    for &mode in shard.modes {
        let scene = mode.split_once('-').map_or(mode, |(s, _)| s);
        if !wanted_scenes.contains(&scene) {
            wanted_scenes.push(scene);
        }
    }
    let dir = scratch(&format!("chrome-shard-{shard_index}"));
    let scenes = scenes(&dir, &wanted_scenes);
    // The driver calls the membrane itself, with the a11y check it calls, after the page's code, which keeps
    // the membrane (`PAGE_SOURCE`). Each scene gets its own `/layers-<scene>.mjs`
    // module holding only that scene's JSON so tabs do not parse unrelated scenes.
    let page_dir = scratch(&format!("chrome-page-shard-{shard_index}"));
    write(&page_dir, "main.dom.lsc", PAGE_SOURCE);
    passes(&page_dir, &["build", "--target", "dom", "main.dom.lsc", "-o", "page"]);
    let page_js = std::fs::read_to_string(page_dir.join("page.mjs")).unwrap();
    let a11y_js = include_str!("dom_layers/a11y.js");
    let driver_js = include_str!("dom_layers/driver.js");
    let mut routes = HashMap::new();
    let mut scene_objs: HashMap<&str, &str> = HashMap::new();
    for &scene in &wanted_scenes {
        let body = scene_json(&scenes, scene);
        scene_objs.insert(scene, body);
        let module = format!("{page_js}\nconst SCENES = {{\"{scene}\":{body}}};\n{a11y_js}\n{driver_js}");
        routes.insert(
            format!("/layers-{scene}.mjs"),
            dom_server::Answer { content_type: "text/javascript; charset=utf-8", body: module.into_bytes() },
        );
    }
    for &mode in shard.modes {
        let (scene, variant) = mode.split_once('-').unwrap_or((mode, ""));
        let setup = match variant {
            "fallback" => NO_POPOVER,
            "nomove" => NO_MOVE,
            "novis" => NO_VIS,
            "noanchor" => NO_ANCHOR,
            "mac" => MAC,
            "safari" => MAC_SAFARI,
            "win" => WIN,
            "ios" => IOS,
            _ if scene == "pagesheet" => CONSOLE,
            _ => "",
        };
        let page = PAGE
            .replace("@NONCE@", NONCE)
            .replace("@HTML@", &first_paint(scene_objs[scene], scene))
            .replace("@SETUP@", setup)
            .replace("@MODE@", mode)
            .replace("@SCENE@", scene);
        routes.insert(
            format!("/{mode}.html"),
            dom_server::Answer { content_type: "text/html; charset=utf-8", body: page.into_bytes() },
        );
    }
    let port = dom_server::serve(routes, CSP, None);

    let deadline = Instant::now() + Duration::from_secs(900);
    let ((mut failures, snapshots), stderr) = Cdp::run_with_stderr(&chrome, &dir, deadline, |cdp| {
        let mut failures = Vec::new();
        let mut snapshots = Vec::new();
        for &mode in shard.modes {
            let url = format!("http://127.0.0.1:{port}/{mode}.html");
            let (report, violations) = drive(cdp, &url).map_err(|e| format!("{mode}: {e}"))?;
            let mut checks = 0;
            let mut measured = 0;
            for line in report.lines() {
                if let Some(record) = line.strip_prefix("record ") {
                    eprintln!("{mode}: record {record}");
                } else if let Some(snapshot) = line.strip_prefix("snapshot ") {
                    snapshots.push(snapshot.to_string());
                    measured += 1;
                } else if line.ends_with(": ok") {
                    checks += 1;
                } else {
                    failures.push(format!("{mode}: {line}"));
                }
            }
            eprintln!("{mode}: {checks} checks passed");
            if checks == 0 {
                failures.push(format!("{mode}: the driver checked nothing:\n{report}"));
            }
            if !mode.contains('-') && measured == 0 {
                failures.push(format!("{mode}: the accessibility check measured no open state"));
            }
            if !violations.is_empty() {
                failures.push(format!("{mode}: CSP violations:\n{violations}"));
            }
        }
        Ok((failures, snapshots))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    if !snapshots.is_empty() {
        let verdicts = a11y(&dir, &snapshots.join("\n"));
        eprintln!("{verdicts}");
        for line in verdicts.lines() {
            if !passed(line) {
                failures.push(format!("a11y: {line}"));
            }
        }
        if verdicts.lines().count() != snapshots.len() {
            failures.push(format!(
                "a11y: {} snapshots, {} verdicts",
                snapshots.len(),
                verdicts.lines().count()
            ));
        }
    }
    if snapshots.len() != 4 * shard.a11y_states {
        failures.push(format!(
            "a11y: {} snapshots, not 4 for each of shard {shard_index}'s {} open states (driver.js's `a11yCheck`)",
            snapshots.len(),
            shard.a11y_states
        ));
    }
    assert!(failures.is_empty(), "{}\n\nChrome's stderr:\n{stderr}", failures.join("\n"));
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_0() {
    run_layers_shard(0);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_1() {
    run_layers_shard(1);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_2() {
    run_layers_shard(2);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_3() {
    run_layers_shard(3);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_4() {
    run_layers_shard(4);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_5() {
    run_layers_shard(5);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_6() {
    run_layers_shard(6);
}

#[test]
fn layers_work_with_trusted_input_under_notes_csp_shard_7() {
    run_layers_shard(7);
}

#[test]
fn every_mode_is_in_one_shard() {
    let mut seen: Vec<&str> = Vec::new();
    for shard in &SHARDS {
        for &mode in shard.modes {
            assert!(MODES.contains(&mode), "shard mode {mode:?} is not in MODES");
            assert!(!seen.contains(&mode), "mode {mode:?} appears in more than one shard");
            seen.push(mode);
        }
    }
    for &mode in &MODES {
        assert!(seen.contains(&mode), "mode {mode:?} is missing from SHARDS");
    }
    let total_a11y: usize = SHARDS.iter().map(|s| s.a11y_states).sum();
    assert_eq!(total_a11y, A11Y_STATES, "shard a11y_states sum must equal A11Y_STATES");
}

/// The open states driver.js's `a11yCheck` measures, each four ways: as it
/// is, with its layer's faults, with the page's faults, and with a bad
/// `lang` and links in text.
const A11Y_STATES: usize = 37;

/// Whether a line of the checker's is a pass, `<name>: ok, ...`. A
/// snapshot's name holds no `": "`, so a `FAIL` line that quotes `": ok"`
/// from the page is not one.
fn passed(line: &str) -> bool {
    line.split_once(": ").is_some_and(|(_, verdict)| verdict.starts_with("ok, "))
}

/// lib/ui/tests/a11y, the accessibility checker, from a copy in `dir`, so
/// that a run writes nothing into the repo.
const A11Y: [(&str, &str); 6] = [
    ("main.lsc", include_str!("../lib/ui/tests/a11y/main.lsc")),
    ("snapshot.lsc", include_str!("../lib/ui/tests/a11y/snapshot.lsc")),
    ("page.lsc", include_str!("../lib/ui/tests/a11y/page.lsc")),
    ("aria.lsc", include_str!("../lib/ui/tests/a11y/aria.lsc")),
    ("color.lsc", include_str!("../lib/ui/tests/a11y/color.lsc")),
    ("rules.lsc", include_str!("../lib/ui/tests/a11y/rules.lsc")),
];

/// The checker's verdicts on `snapshots`, one JSON object a line, natively:
/// a line each, `<name>: ok, ...` or `<name>: FAIL ...`.
fn a11y(dir: &Path, snapshots: &str) -> String {
    let checker = dir.join("a11y");
    for (name, text) in A11Y {
        write(&checker, name, text);
    }
    let input = dir.join("a11y-snapshots.jsonl");
    std::fs::write(&input, snapshots).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&checker)
        .args(["run", "."])
        .stdin(std::fs::File::open(&input).unwrap())
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success() || stdout.contains(": FAIL"),
        "the a11y checker failed:\n{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

/// The checker on pages recorded from Chrome by a11y.js
/// (lib/ui/tests/a11y/recorded.jsonl), so that it runs where Chrome does
/// not: each open state passes, and each with faults catches exactly them.
#[test]
fn the_a11y_checker_judges_recorded_pages() {
    let dir = scratch("a11y");
    let recorded = include_str!("../lib/ui/tests/a11y/recorded.jsonl");
    let verdicts = a11y(&dir, recorded);
    let bad: Vec<&str> = verdicts.lines().filter(|l| !passed(l)).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert_eq!(verdicts.lines().count(), recorded.lines().count(), "{verdicts}");
}

/// Real `lsc/page` + `ui.Component` regression for `ui.popupOf` Tab dismissal
/// with an intervening component redraw before the outer app handles the
/// dismiss event:
/// 1. Tab leaves the open `ui.popupOf` popup for `#outside`; `$mOnFocusOut`
///    closes the popup without returning focus and enqueues `close`.
/// 2. `SearchBox` handles `close`, updates its own count, and emits `Dismiss`
///    to the outer app; `page.next` applies `SearchBox`'s redraw while
///    `self.open` is still `true`, re-emitting `showPopover` while focus is on
///    `#outside`.
/// 3. The outer app then receives `Dismiss`, sets `open = false`, and renders
///    `hidePopover`. Focus must remain on `#outside` rather than being stolen
///    back to `#q`.
const POPUP_TAB_REDRAW_SOURCE: &str = "import lsc/ui
import lsc/page

struct Dismiss {}

type AppMsg = Dismiss

struct BoxState:
  closed: int

struct Closed {}

type BoxMsg = Closed

type BoxStep = ui.Step<BoxState, BoxMsg, AppMsg>

struct SearchBox impl ui.Component<BoxState, BoxMsg, AppMsg>:
  open: bool

  fn init(self) -> BoxStep:
    BoxStep(state: BoxState(closed: 0), out: [], effects: [])

  fn update(self, s: BoxState, e: ui.Event<BoxMsg>) -> BoxStep:
    out_msg: AppMsg = Dismiss()
    BoxStep(
      state: BoxState(closed: s.closed.add(1, saturate))
      out: [ui.send(out_msg)]
      effects: []
    )

  fn changed(self, before: SearchBox, s: BoxState) -> BoxStep:
    BoxStep(state: s, out: [], effects: [])

  fn view(self, s: BoxState) -> ui.Node<BoxMsg>:
    closed_msg: BoxMsg = Closed()
    ui.div(id: \"wrap\"):
      .input(id: \"q\", label: \"Search\")
      .div(
        id: \"pop\"
        popover: true
        open: self.open
        popup_of: \"q\"
        on_close: closed_msg
      ):
        .a(\"Hit\", id: \"hit\", href: \"#hit\")
      .span(f'${s.closed}', id: \"cnt\")

fn view(open: bool, renders: int) -> ui.Node<AppMsg>:
  none: List<ui.Attr<AppMsg>> = []
  no_kids: List<ui.Node<AppMsg>> = []
  ui.div():
    .add(ui.component(SearchBox(open: open), none, no_kids))
    .button(\"Outside\", id: \"outside\")
    .span(f'${renders}', id: \"renders\")

fn main[dom, task]():
  s: page.Screen<AppMsg> = page.screen(16)
  let open = true
  let renders = 1
  let mut shown: page.Shown<AppMsg> = page.render(s, page.empty(), view(open, renders))
  tasks.all:
    task page.listen(s)
    while true:
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Request: continue
      if e is ui.Stop: continue
      if e is ui.Broken: break
      now open = false
      now renders = renders.add(1, saturate)
      now shown = page.render(s, shown, view(open, renders))
    inbox = s.inbox
    now inbox.close()
";

const POPUP_TAB_REDRAW_PAGE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Popup Tab Redraw</title>
</head>
<body>
<div id="app"></div>
<script type="module" nonce="@NONCE@" src="/app.mjs" data-lsc-root="app"></script>
</body>
</html>
"#;

#[test]
fn popup_of_tab_dismiss_with_component_redraw_keeps_outside_focus() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!(
            "LSC_SKIP_CHROME=1: popup_of_tab_dismiss_with_component_redraw_keeps_outside_focus skipped"
        );
        return;
    };
    let dir = scratch("popup-tab-redraw");
    write(&dir, "main.dom.lsc", POPUP_TAB_REDRAW_SOURCE);
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc", "-o", "app"]);
    let app_js = std::fs::read_to_string(dir.join("app.mjs")).unwrap();
    let html = POPUP_TAB_REDRAW_PAGE.replace("@NONCE@", NONCE);
    let mut routes = HashMap::new();
    routes.insert(
        "/index.html".to_string(),
        dom_server::Answer { content_type: "text/html; charset=utf-8", body: html.into_bytes() },
    );
    routes.insert(
        "/app.mjs".to_string(),
        dom_server::Answer { content_type: "text/javascript; charset=utf-8", body: app_js.into_bytes() },
    );
    let port = dom_server::serve(routes, CSP, None);
    let deadline = Instant::now() + Duration::from_secs(120);
    let url = format!("http://127.0.0.1:{port}/index.html");
    let after = Cdp::run(&chrome, &dir, deadline, |cdp| {
        let session = cdp.open(&url).map_err(|err| format!("open failed: {err}"))?;
        let ready = cdp.evaluate(
            &session,
            "(async () => { \
                const until = async (f) => { \
                    for (let i = 0; i < 200; i++) { \
                        if (f()) return true; \
                        await new Promise((r) => setTimeout(r, 15)); \
                    } \
                    return false; \
                }; \
                const ok = await until(() => { \
                    const pop = document.querySelector('[popover]'); \
                    const hit = document.querySelector('a'); \
                    const r = document.getElementById('lsc-app-renders'); \
                    return pop && pop.matches(':popover-open') && hit && r && r.textContent === '1'; \
                }); \
                if (!ok) return 'timeout-ready'; \
                const hit = document.querySelector('a'); \
                hit.focus(); \
                return document.activeElement === hit ? 'ok' : 'focus-' + (document.activeElement && document.activeElement.id); \
            })()",
        )?;
        assert_eq!(ready, "ok", "initial popup did not open or focus hit");

        answer(cdp, &session, "key Tab")?;

        let after = cdp.evaluate(
            &session,
            "(async () => { \
                const until = async (f) => { \
                    for (let i = 0; i < 200; i++) { \
                        if (f()) return true; \
                        await new Promise((r) => setTimeout(r, 15)); \
                    } \
                    return false; \
                }; \
                const ok = await until(() => { \
                    const r = document.getElementById('lsc-app-renders'); \
                    const pop = document.querySelector('[popover]'); \
                    return r && r.textContent === '2' && pop && !pop.matches(':popover-open'); \
                }); \
                const pop = document.querySelector('[popover]'); \
                const cnt = document.querySelector('span[id$=\"-cnt\"]'); \
                const act = document.activeElement; \
                return [ \
                    ok, \
                    pop ? pop.matches(':popover-open') : 'null', \
                    cnt ? cnt.textContent : 'null', \
                    act ? act.id : 'null' \
                ].join('|'); \
            })()",
        )?;
        let _ = cdp.call(Some(&session), "Page.close", "{}");
        Ok(after)
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        after, "true|false|1|lsc-app-outside",
        "Tab dismissal with intervening component redraw must leave focus on #lsc-app-outside"
    );
}
