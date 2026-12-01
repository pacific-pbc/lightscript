//! M6 U5, layers:
//! dialogs, popovers, menus, listboxes, comboboxes and sheets, applied by
//! the membrane in headless Chrome under the host app's CSP, with trusted keys and
//! presses over the DevTools protocol (tests/support/cdp.rs); and
//! from the UI-layers design, `ui.switch`, Radix's Switch ported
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
//! once more without `moveBefore`, and the keys and the menu once more as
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
//! page measured at least one state, and the ten states four snapshots
//! each.
//! A missing Chrome is fetched, or fails the test
//! (tests/support/chrome.rs); `the_a11y_checker_judges_recorded_pages`
//! runs the checker on pages recorded from Chrome everywhere.

#[path = "support/cdp.rs"]
mod cdp;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::{Cdp, json_string, number};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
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
/// sees.
const PAGE_SOURCE: &str = "import lsc/ui
import lsc/page

fn snaps() -> List<ui.Snap<int>>:
  [ui.snap(\"0px\", 1), ui.snap(\"100%\", 2)]

fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", drag: ui.drag(.y, at: 0, snaps: snaps())): .p(f'${n}')

fn main[dom]():
  if dom.links.path() != \"/lsc-membrane-never\": return
  s: page.Screen<int> = page.screen(1)
  let mut shown: page.Shown<int> = page.empty()
  now shown = page.render(s, shown, view(0))
  e <= page.next(s, mut shown)
  if e is null: dom.writeText(\"none\")
";

/// lib/ui/tests/layers' output, run natively, as tests/dom_membrane.rs
/// runs lib/ui/tests/membrane.
fn scenes(dir: &Path) -> String {
    let package = dir.join("scenes");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/layers/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    write(&package, "package.lsc", &manifest);
    write(&package, "main.lsc", include_str!("../lib/ui/tests/layers/main.lsc"));
    passes(&package, &["pkg", "lock", "."]);
    passes(&package, &["run", "."]).trim_end().to_string()
}

/// The text of the JSON string at `"<scene>":{"html":"` in `json`, which
/// escapes only `\`, `"` and newlines (lib/ui/tests/layers' `jsonText`).
fn first_paint(json: &str, scene: &str) -> String {
    let start = format!("\"{scene}\":{{\"html\":\"");
    let at = json.find(&start).unwrap_or_else(|| panic!("no {scene:?} in the scenes")) + start.len();
    let mut text = String::new();
    let mut chars = json[at..].chars();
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
/// which the membrane's hold must outrank; make the page tall, so that it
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
.toast { position: fixed; inset: auto 8px 0 auto; margin: 0; padding: 8px; border: 1px solid #000; background: #fff; }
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
<script type="module" nonce="@NONCE@" src="/layers.mjs" data-lsc-root="app"></script>
</body>
</html>
"#;

/// Takes the Popover API away, as in a browser from before it.
const NO_POPOVER: &str = "delete HTMLElement.prototype.showPopover;\n\
delete HTMLElement.prototype.hidePopover;\n\
delete HTMLElement.prototype.togglePopover;";

/// Takes `moveBefore` away, as in a browser from before Chrome 133.
const NO_MOVE: &str = "delete Element.prototype.moveBefore;";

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

/// The pages, each a scene and a variant.
const MODES: [&str; 23] = [
    "menu",
    "menu-fallback",
    "menu-safari",
    "menu-noanchor",
    "modal",
    "nested",
    "sheet",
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
    "toast",
    "toast-fallback",
];

/// Serves `routes` on a loopback port, one thread per connection, closing
/// each after one answer (tests/dom_membrane.rs's server, without its log).
fn serve(routes: HashMap<String, (String, String, Vec<u8>)>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let routes = Arc::new(routes);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let routes = Arc::clone(&routes);
            std::thread::spawn(move || respond(stream, &routes));
        }
    });
    port
}

fn respond(mut stream: TcpStream, routes: &HashMap<String, (String, String, Vec<u8>)>) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let mut head = Vec::new();
    let mut chunk = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
        if head.len() > 1 << 16 {
            return;
        }
    }
    let head = String::from_utf8_lossy(&head);
    let target = head.split(' ').nth(1).unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    let (status, extra, body) = match routes.get(path) {
        Some((kind, csp, body)) => {
            let csp =
                if csp.is_empty() { String::new() } else { format!("Content-Security-Policy: {csp}\r\n") };
            ("200 OK", format!("Content-Type: {kind}\r\n{csp}"), body.as_slice())
        }
        None => ("404 Not Found", "Content-Type: text/plain\r\n".to_string(), &b"no"[..]),
    };
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    stream.write_all(&out).ok();
}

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
            cdp.call(
                Some(session),
                "Input.dispatchTouchEvent",
                &format!("{{\"type\":\"{kind}\",\"touchPoints\":[{points}]}}"),
            )?;
            Ok(String::new())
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

#[test]
fn layers_work_with_trusted_input_under_notes_csp() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the layers' browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    let scenes = scenes(&dir);
    // The driver calls the membrane itself, with the a11y check it calls, after the page's code, which keeps
    // the membrane (`PAGE_SOURCE`).
    let driver = format!(
        "\nconst SCENES = {scenes};\n{}\n{}",
        include_str!("dom_layers/a11y.js"),
        include_str!("dom_layers/driver.js")
    );
    let page_dir = scratch("chrome-page");
    write(&page_dir, "main.dom.lsc", PAGE_SOURCE);
    passes(&page_dir, &["build", "--target", "dom", "main.dom.lsc", "-o", "page"]);
    let module = std::fs::read_to_string(page_dir.join("page.mjs")).unwrap() + &driver;
    let mut routes = HashMap::new();
    for mode in MODES {
        let (scene, variant) = mode.split_once('-').unwrap_or((mode, ""));
        let setup = match variant {
            "fallback" => NO_POPOVER,
            "nomove" => NO_MOVE,
            "noanchor" => NO_ANCHOR,
            "mac" => MAC,
            "safari" => MAC_SAFARI,
            "win" => WIN,
            "ios" => IOS,
            _ => "",
        };
        let page = PAGE
            .replace("@NONCE@", NONCE)
            .replace("@HTML@", &first_paint(&scenes, scene))
            .replace("@SETUP@", setup)
            .replace("@MODE@", mode);
        routes.insert(
            format!("/{mode}.html"),
            ("text/html; charset=utf-8".to_string(), CSP.to_string(), page.into_bytes()),
        );
    }
    routes.insert(
        "/layers.mjs".to_string(),
        ("text/javascript; charset=utf-8".to_string(), String::new(), module.into_bytes()),
    );
    let port = serve(routes);

    let deadline = Instant::now() + Duration::from_secs(900);
    let mut failures = Vec::new();
    let mut snapshots = Vec::new();
    let mut sandbox = true;
    let mut cdp = Cdp::start(&chrome, &dir, sandbox, deadline);
    for mode in MODES {
        let url = format!("http://127.0.0.1:{port}/{mode}.html");
        let mut run = drive(&mut cdp, &url);
        if run.is_err() && sandbox {
            // A Linux kernel that refuses Chrome's sandbox, as chrome.rs
            // and tests/browser_real_time.rs retry it.
            let stderr = cdp.stop();
            if !stderr.contains("No usable sandbox") {
                panic!("{mode}: {}\nstderr:\n{stderr}", run.unwrap_err());
            }
            sandbox = false;
            cdp = Cdp::start(&chrome, &dir, sandbox, deadline);
            run = drive(&mut cdp, &url);
        }
        let (report, violations) = run.unwrap_or_else(|e| panic!("{mode}: {e}"));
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
    let stderr = cdp.stop();
    let verdicts = a11y(&dir, &snapshots.join("\n"));
    eprintln!("{verdicts}");
    for line in verdicts.lines() {
        if !passed(line) {
            failures.push(format!("a11y: {line}"));
        }
    }
    if verdicts.lines().count() != snapshots.len() {
        failures.push(format!("a11y: {} snapshots, {} verdicts", snapshots.len(), verdicts.lines().count()));
    }
    if snapshots.len() != 4 * A11Y_STATES {
        failures.push(format!(
            "a11y: {} snapshots, not 4 for each of the {A11Y_STATES} open states (driver.js's `a11yCheck`)",
            snapshots.len()
        ));
    }
    assert!(failures.is_empty(), "{}\n\nChrome's stderr:\n{stderr}", failures.join("\n"));
}

/// The open states driver.js's `a11yCheck` measures, each four ways: as it
/// is, with its layer's faults, with the page's faults, and with a bad
/// `lang` and links in text.
const A11Y_STATES: usize = 21;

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
