//! M6 U2, the membrane: the one part of a page's runtime that
//! touches the DOM, at the end of compiler/lsc/carried/jsgen-runtime-dom.js.
//!
//! 1. In headless Chrome, under the host app's CSP and Trusted Types, served over
//!    loopback HTTP so that images load as they do in the host app: the patch
//!    lists of lib/ui/tests/membrane, made natively by `lsc/ui`'s keyed
//!    diff, applied by the membrane, with tests/dom_membrane/driver.js
//!    playing the app and the user, on a page with the Popover API, one
//!    without it, one whose grant is not canonical and one whose root is
//!    in a form. Each of the driver's checks passes; no page records a
//!    CSP violation, though a canary page shows that the recorder sees
//!    one; the server sees only the pages' own requests, and never the
//!    target of a declared image path that redirects. The server's first
//!    paint writes each declared image path's `src` (`ui.html`): under the
//!    host app's `img-src blob: data:` the browser refuses those (the only
//!    violations allowed) and the membrane loads them through `fetch`;
//!    under a CSP that allows 'self' (`painted`), the mounted page shows
//!    the images the paint loaded, or still loads, at their paths, each
//!    asked for once, and loads the one the paint could not show through
//!    `fetch`. The event records
//!    the membrane gave are printed. A missing Chrome is fetched, or fails
//!    the test (tests/support/chrome.rs). Each page is built by the lsc
//!    under test (`lsc build --target dom`, tests/support/lsc_test_compiler.rs),
//!    the driver after its code (`PAGE_SOURCE`).
//! 2. The sink grep: the membrane's source names no HTML or code sink,
//!    comments included, and `location` only where F23 captures
//!    its `assign`, before the membrane.
//! 3. The membrane's size as a page ships it, without its comments,
//!    gzipped, within its budget.

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/style_values.rs"]
mod style_values;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use dom_server::Reply;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_membrane")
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

/// lib/ui/tests/membrane's output, run natively: one JSON object, copied
/// out of lib/ui with its manifest pointed at the library and locked there,
/// as tests/lib_ui.rs runs lib/ui's own tests.
fn scenes(dir: &Path) -> String {
    let package = dir.join("scenes");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/membrane/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    write(&package, "package.lsc", &manifest);
    write(&package, "main.lsc", include_str!("../lib/ui/tests/membrane/main.lsc"));
    passes(&package, &["pkg", "lock", "."]);
    passes(&package, &["run", "."]).trim_end().to_string()
}

/// The page the driver runs in. Its `main` does nothing on the test's
/// pages, none of which is at `/lsc-membrane-never`: a page keeps only the
/// runtime its code reaches, and the Rust lsc's library put the
/// driver in before that pass, which lsc builds have no way to, so the
/// code past the check names what the driver calls. lsc/page's loop
/// (`page.render` and `page.next`) patches, takes, focuses and resets,
/// reaching `$domPatch`, `$pageTake`, `$pageKnown`, `$pageFocus`,
/// `$pagePatch` and `$pageReset` (the drivers take records through
/// `$pageTake` and `$pageKnown`, `lscDomTake`, as U2's `$domTake`, which
/// no page reaches, gave them); where `READ` is in the page, a read
/// (`net.get`) reaches
/// `$pageReply`; and `dom.writeText`, `$domWriteText`.
const PAGE_SOURCE: &str = "import lsc/ui
import lsc/page

fn view(n: int) -> ui.Node<int>:
  ui.p(f'${n}', id: \"n\")

fn read[net](path: str) -> str:
  got <= net.get(path)
  if got is str: return got
  got.message

fn main[dom, net]():
  if dom.links.path() != \"/lsc-membrane-never\": return
  s: page.Screen<int> = page.screen(1)
  let mut shown: page.Shown<int> = page.empty()
  now shown = page.render(s, shown, view(0))
  e <= page.next(s, mut shown)
  if e is null: dom.writeText(\"none\")
  READ
";

/// `PAGE_SOURCE`'s read, and its stand-in where the page reads nothing.
const READ: &str = "got <= read[net.page()](\"/api/x\")\n  dom.writeText(got)";
const NO_READ: &str = "dom.writeText(\"x\")";

/// `source`, a page's `main.dom.lsc`, built by the lsc under test with
/// `lsc build --target dom` in a fresh directory named for `name`; the
/// page's module.
fn page_module(name: &str, source: &str) -> String {
    let dir = scratch(name);
    write(&dir, "main.dom.lsc", source);
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc", "-o", "page"]);
    std::fs::read_to_string(dir.join("page.mjs")).unwrap()
}

/// `PAGE_SOURCE`, with its read where `read` holds, built; with `driver` after its
/// code. The driver calls the membrane's `$domPatch` and `$domTake` as
/// U4's loop calls them.
fn page_with_driver(name: &str, read: bool, driver: &str) -> String {
    let source = PAGE_SOURCE.replace("READ", if read { READ } else { NO_READ });
    page_module(name, &source) + driver
}

/// `PAGE_SOURCE`'s view as a drag (`ui.drag`) that also observes
/// (`ui.onVisible`), which its `main` never shows, so that the page carries
/// the drag runtime (compiler/lsc/carried/jsgen-runtime-drag.js), which a
/// build carries only for a page whose code makes a `ui.Drag`, and the
/// visibility runtime (jsgen-runtime-visible.js), which it carries only for
/// a page that references `ui.onVisible` or `ui.scrollRoot`. It also pulls in the
/// hint and paste runtimes (jsgen-runtime-hint.js, jsgen-runtime-paste.js),
/// carried only for a page that references `ui.hintFor` or `ui.onPasteOnly`, and
/// the exit runtime (jsgen-runtime-exit.js), carried only for a page that
/// references `ui.exitMotion` or `ui.onExited`, the geometry runtime
/// (jsgen-runtime-geometry.js), carried only for a page that references
/// `ui.svgAttr`, so that the driver can try a long `d` and `points`, the image runtime
/// (jsgen-runtime-imgload.js), carried only for a page that makes a
/// `ui.ImageLoad` (`ui.imgLoad`, an image's `on_load:` value), and the paint
/// runtime (jsgen-runtime-painted.js), carried only for a page that references
/// `ui.onPainted`, and the caret runtime (jsgen-runtime-caret.js), carried only
/// for a page that references `ui.onInput`, so that the driver's input records
/// carry their selection, and the first-field runtime
/// (jsgen-runtime-firstfield.js), carried only for a page that references
/// `ui.focusFirstField` or `ui.focusFirstFieldIn`.
const DRAG_VIEW: &str = "fn snaps() -> List<ui.Snap<int>>:
  [ui.snap(\"0px\", 1), ui.snap(\"100%\", 2)]

fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_painted: ui.painted(\"scene\", 9), drag: ui.drag(.y, at: 0, snaps: snaps()), attrs: [...ui.onVisible(3, 4), ui.hintFor(\"t\"), ui.onPasteOnly(5, [.url, .files]), ui.exitMotion(), ui.svgAttr(\"d\", \"M0 0\"), ui.onInput(10), ui.focusFirstField(n > 0)]):
    .p(f'${n}')
    .img(src: \"data:image/gif;base64,R0lGODlhAQABAAAAACw=\", on_load: ui.imgLoad(7, 8), alt: \"\")
";

/// `PAGE_SOURCE`'s view, which `DRAG_VIEW` replaces.
const PLAIN_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.p(f'${n}', id: \"n\")
";

/// `page_with_driver`'s page, its view a drag (`DRAG_VIEW`).
fn drag_page_with_driver(name: &str, read: bool, driver: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    let source =
        PAGE_SOURCE.replace(PLAIN_VIEW, DRAG_VIEW).replace("READ", if read { READ } else { NO_READ });
    page_module(name, &source) + driver
}

/// `drag_page_with_driver`'s page, its read in, whose `main`, past its check,
/// also calls lib/page's `page.focus`, so that the page keeps it; the driver
/// after its code, with `PAGE_FOCUS` naming the built `page.focus` for the
/// driver's `firstfield` mode, which calls it as a page's loop does.
fn focus_page_with_driver(name: &str, driver: &str) -> String {
    const RENDER: &str = "  now shown = page.render(s, shown, view(0))\n";
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    assert!(PAGE_SOURCE.contains(RENDER), "PAGE_SOURCE's render moved");
    let source = PAGE_SOURCE
        .replace(PLAIN_VIEW, DRAG_VIEW)
        .replace(RENDER, &format!("  page.focus(s, \"n\")\n{RENDER}"))
        .replace("READ", READ);
    let module = page_module(name, &source);
    let start = "function $f_lsc_mpage_mfocus";
    let at = module.find(start).unwrap_or_else(|| panic!("the page keeps no `page.focus` ({start:?})")) + 9;
    let end = at + module[at..].find('(').unwrap();
    format!("{module}\nconst PAGE_FOCUS = {};\n{driver}", &module[at..end])
}

/// `PAGE_SOURCE`'s view as a scroller (`ui.anchorEnd`, `ui.scrolled`,
/// `ui.scrollTo`), which its `main` never shows, so that the page carries the
/// scroll runtime (compiler/lsc/carried/jsgen-runtime-scroll.js), which a build
/// carries only for a page whose code makes a `ui.Scrolled`, `ui.AnchorEnd` or
/// `ui.ScrollTo`.
const SCROLL_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_scroll: ui.scrolled(1), anchor_end: ui.anchorEnd(48, 2), scroll_to: ui.jumpToEnd(1)): .p(f'${n}')
";

/// A view that makes the same seam through the public `Attr` builders, as
/// `attrs: [ui.onScroll(ui.scrolled(..))]`, not the builders' labels.
const SCROLL_DIRECT_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.onScroll(ui.scrolled(1)), ui.onAnchorEnd(ui.anchorEnd(48, 2)), ui.onScrollTo(ui.jumpToEnd(1))]): .p(f'${n}')
";

/// `page_with_driver`'s page, its view a scroller (`SCROLL_VIEW`).
fn scroll_page_with_driver(name: &str, read: bool, driver: &str) -> String {
    scroll_view_page(name, SCROLL_VIEW, read, driver)
}

fn scroll_view_page(name: &str, view: &str, read: bool, driver: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    let source = PAGE_SOURCE.replace(PLAIN_VIEW, view).replace("READ", if read { READ } else { NO_READ });
    page_module(name, &source) + driver
}

/// The text of the JSON string at `"key":` in `json`, which escapes only
/// `\`, `"` and newlines (lib/ui/tests/membrane's `jsonText`).
fn json_text(json: &str, key: &str) -> String {
    let start = format!("\"{key}\":\"");
    let at = json.find(&start).unwrap_or_else(|| panic!("no {key:?} in {json}")) + start.len();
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
    panic!("{key:?} does not end in {json}");
}

/// The host app's Content Security Policy (M1) as a script page gets it, with
/// nonce `NONCE`: `img-src blob: data:`, as U7 gives the host app, and `connect-src 'self'` for the image fetches.
const NONCE: &str = "m6u2n0nce";
const CSP: &str = "default-src 'none'; script-src 'nonce-m6u2n0nce'; style-src 'self' 'nonce-m6u2n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// `CSP` with `'self'` in `img-src`, as a page that paints declared image
/// paths sends it (lib/ui/html.lsc): the `painted` page's.
const CSP_SELF: &str = "default-src 'none'; script-src 'nonce-m6u2n0nce'; style-src 'self' 'nonce-m6u2n0nce'; img-src 'self' blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// The page grants of lib/ui/tests/membrane's `grants()`, with
/// `data-lsc-form-posts` for driver.js's posting form and a
/// `data-lsc-posts` path it must refuse as a form action (the page holds
/// no `net`, so that grant is only named, never read).
const GRANTS: &str = r#"data-lsc-reads="/api/*" data-lsc-images="/img/*.png" data-lsc-links="/app /app?c=* /files/*" data-lsc-saves="/files/*" data-lsc-form-posts="/memory" data-lsc-posts="/api/send" data-lsc-outbound="example.com""#;

/// A page that records each CSP violation in `#violations` before anything
/// else runs, holds the server's first paint `@HTML@` under the root,
/// types into its draft before the module loads (or, with `lscUntyped`
/// set, puts the focus there), and then loads the module with `@GRANTS@`.
/// `@SETUP@` runs first, and `@MODE@` names the page for the driver.
/// Outside the root the page has its own checked radio, a button just
/// above the root, a class, `cover`, that fixes an element over the whole
/// page, and rules that would take the root's box away once it is empty or
/// holds a `flatten`, give it a shadow, an outline and a filter that paint
/// outside it once it holds a `project`, and a filter and a clip margin
/// that would fade out over a minute after mount; `@OPEN@` and `@CLOSE@`
/// put the root in an element.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>m6 u2</title>
<style nonce="@NONCE@">.cover { position: fixed; inset: 0; } #app:empty, #app:has(.flatten) { display: contents; } #app { filter: drop-shadow(200px 0 0 red); overflow-clip-margin: 300px; transition: filter 60s linear, overflow-clip-margin 60s linear; } #app:has(.project) { filter: drop-shadow(200px 0 0 red); box-shadow: 200px 0 0 red; outline: 50px solid red; outline-offset: 100px; }</style>
</head>
<body>
<pre id="violations"></pre>
<script nonce="@NONCE@">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + " " + e.blockedURI + "\n";
});
</script>
<input type="radio" name="choice" id="host-choice" aria-label="the page's choice" checked>
<button id="outside">outside</button>
@OPEN@<div id="app">@HTML@</div>@CLOSE@
<pre id="report"></pre>
<script nonce="@NONCE@">
@SETUP@
globalThis.lscTestMode = "@MODE@";
if (globalThis.lscUntyped) document.getElementById("lsc-app-draft").focus();
else document.getElementById("lsc-app-draft").value = "typed before mount";
</script>
<script type="module" nonce="@NONCE@" src="/membrane.mjs" data-lsc-root="app" @GRANTS@></script>
</body>
</html>
"#;

/// Takes the Popover API away, as in a browser from before it.
const NO_POPOVER: &str = "delete HTMLElement.prototype.showPopover;\n\
delete HTMLElement.prototype.hidePopover;\n\
delete HTMLElement.prototype.togglePopover;";

/// Takes requestAnimationFrame and cancelAnimationFrame away, as in a browser
/// without them.
const NO_RAF: &str = "delete globalThis.requestAnimationFrame; delete globalThis.cancelAnimationFrame;";

/// Takes the IntersectionObserver away, as in a browser without it.
const NO_OBSERVER: &str = "delete globalThis.IntersectionObserver;";
/// Takes `Element.checkVisibility` away, as in a browser from before it
/// (Safari before 17.4), where `$mVisible` judges a node from its boxes
/// and its computed `visibility`.
const NO_VIS: &str = "delete Element.prototype.checkVisibility;";

/// Names the page's own radio with the root's prefix.
const BAD_NAME: &str = "document.getElementById(\"host-choice\").name = \"lsc-app-choice\";";

/// Turns the root to `display: contents` with a minute's transition, which
/// shows a block for its first half (CSSOM rules need no nonce).
const TRANSIT: &str = "const sheet = document.styleSheets[0];\n\
const app = document.getElementById(\"app\");\n\
sheet.insertRule(\"#app.transit { display: contents; transition: display 60s allow-discrete; }\", sheet.cssRules.length);\n\
getComputedStyle(app).display;\n\
app.classList.add(\"transit\");\n\
getComputedStyle(app).display;";

/// The server's draft asks for a one-time code, as a server's page may
/// draw one, before the user types into it.
const SECRET_FILL: &str =
    "document.getElementById(\"lsc-app-draft\").setAttribute(\"autocomplete\", \"one-time-code\");";

/// Text typed into the instance's field of the first paint, before mount.
const TYPED_PART: &str = "document.getElementById(\"lsc-app-1-note\").value = \"typed in a part\";";

/// Values typed into the typed fields of the first paint, before mount,
/// the time's field left focused. Each of the carry's two
/// checks has a case that only it stops:
/// - the kind match: the paint's `slot` is made a text field holding a
///   value the app's date-and-time field would take, which it must not,
///   being another kind of field;
/// - the read-back: the paint's `mail` is made a text field holding an
///   address with spaces, which the app's email field (a text kind too)
///   trims, so the app is not told it and the field shows what the app
///   drew.
///
/// The spare number gets a default the browser cleans to nothing, which
/// no one typed.
const TYPED_FIELDS: &str = "const set = (id, v) => { document.getElementById(\"lsc-app-\" + id).value = v; };\n\
document.getElementById(\"lsc-app-spare\").setAttribute(\"value\", \"+1\");\n\
document.getElementById(\"lsc-app-slot\").type = \"text\";\n\
document.getElementById(\"lsc-app-mail\").type = \"text\";\n\
set(\"mail\", \" a@b.c \");\n\
set(\"count\", \"12\");\n\
set(\"day\", \"2026-11-30\");\n\
set(\"month\", \"2026-12\");\n\
set(\"slot\", \"2026-11-30T09:30\");\n\
set(\"at\", \"09:30\");\n\
document.getElementById(\"lsc-app-at\").focus();";

/// An image from another origin, which `img-src blob: data:` refuses.
const CANARY: &str = "const probe = document.createElement(\"img\");\n\
probe.src = \"https://other.test/canary.png\";\n\
document.body.append(probe);";

/// A 1x1 PNG.
const PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31,
    21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 100, 248, 207, 80, 15, 0, 3, 134, 1, 128, 90,
    52, 125, 107, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn answer(content_type: &'static str, body: Vec<u8>) -> Reply {
    Reply::ok(content_type, body)
}

/// Serves `routes` on a loopback port via `tests/support/dom_server.rs`,
/// recording every path asked for in order.
fn serve(routes: HashMap<String, Reply>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let port = dom_server::serve_replies(
        routes,
        dom_server::Options { log: Some(Arc::clone(&log)), ..Default::default() },
    );
    (port, log)
}

/// The text of the element whose start tag begins `start` in Chrome's
/// dumped DOM.
fn element_text<'a>(dom: &'a str, start: &str) -> &'a str {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    &dom[tag_end + 1..close]
}

#[test]
fn the_membrane_applies_lsc_ui_patches_under_notes_csp() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the membrane's browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    let scenes = scenes(&dir);
    let first_paint = json_text(&scenes, "html");
    // The first paint of a page that places an instance with a field,
    // for the `parts` and `partsother` pages.
    let parts_paint = json_text(&scenes, "partsHtml");
    // The first paint of a page with typed fields, for `carry`.
    let carry_paint = json_text(&scenes, "carryHtml");
    // The first paint of a page with three declared image paths, for
    // `painted`.
    let painted_paint = json_text(&scenes, "paintedHtml");
    // The page's `main` does nothing: the driver, after the module's code,
    // applies the patch lists as U4's `ui.render` does. The page's code
    // keeps the membrane it calls (`PAGE_SOURCE`), and its view is a drag,
    // so it carries the drag, visibility, hint, paste, exit and geometry runtimes, whose checks the driver tries
    // (`DRAG_VIEW`); its `main` also keeps lib/page's `page.focus` for the
    // `firstfield` mode (`focus_page_with_driver`). The `nodrag` page's module is `PAGE_SOURCE` as it is,
    // with none of those runtimes (so a `d` over 1024 bytes is refused there).
    // The shared style-value parity table: the same rows tests/lib_ui.rs runs
    // through check.lsc, run here through the membrane's own grammars.
    let mut style_values = Vec::new();
    for row in style_values::read() {
        style_values.push(format!("[\"{}\", \"{}\", {}]", row.property, row.value, row.ok));
    }
    let driver = format!(
        "\nconst SCENES = {scenes};\nconst STYLE_VALUES = [{}];\n{}",
        style_values.join(", "),
        include_str!("dom_membrane/driver.js")
    );
    let module = focus_page_with_driver("chrome-page", &driver);
    let nodrag_module = page_with_driver("chrome-nodrag", true, &driver);
    let page = |mode: &str, grants: &str, setup: &str| {
        let (open, close) = if mode == "badplace" { ("<form>", "</form>") } else { ("", "") };
        let paint = if mode.starts_with("parts") {
            &parts_paint
        } else if mode == "carry" {
            &carry_paint
        } else if mode == "painted" {
            &painted_paint
        } else {
            &first_paint
        };
        PAGE.replace("@NONCE@", NONCE)
            .replace("@OPEN@", open)
            .replace("@CLOSE@", close)
            .replace("@HTML@", paint)
            .replace("@SETUP@", setup)
            .replace("@MODE@", mode)
            .replace("@GRANTS@", grants)
    };
    let html_under = |text: String, csp: &str| {
        Reply::ok("text/html; charset=utf-8", text.into_bytes()).header("Content-Security-Policy", csp)
    };
    let html = |text: String| html_under(text, CSP);
    let mut routes = HashMap::new();
    routes.insert("/main.html".to_string(), html(page("main", GRANTS, "")));
    routes.insert("/fallback.html".to_string(), html(page("fallback", GRANTS, NO_POPOVER)));
    routes.insert("/noraf.html".to_string(), html(page("noraf", GRANTS, NO_RAF)));
    routes.insert("/noobserver.html".to_string(), html(page("noobserver", GRANTS, NO_OBSERVER)));
    routes.insert("/novis.html".to_string(), html(page("novis", GRANTS, NO_VIS)));
    // A grant that is not canonical: `main` does not run, and no patch
    // list applies.
    let bad = GRANTS.replace(r#"data-lsc-reads="/api/*""#, r#"data-lsc-reads="/a/../b""#);
    routes.insert("/badgrant.html".to_string(), html(page("badgrant", &bad, "")));
    // An outbound grant of any other host: a link to one must
    // hold a URL that a reply from a link source held whole.
    let any = GRANTS.replace(
        r#"data-lsc-outbound="example.com""#,
        r#"data-lsc-outbound="example.com *" data-lsc-outbound-from="/api/links/*""#,
    );
    routes.insert("/anyhost.html".to_string(), html(page("anyhost", &any, "")));
    // `*` without a link source, and a link source without `*`: `main`
    // does not run.
    let any_alone =
        GRANTS.replace(r#"data-lsc-outbound="example.com""#, r#"data-lsc-outbound="example.com *""#);
    routes.insert("/badany.html".to_string(), html(page("badany", &any_alone, "")));
    let from_alone = GRANTS.replace(
        r#"data-lsc-outbound="example.com""#,
        r#"data-lsc-outbound="example.com" data-lsc-outbound-from="/api/links/*""#,
    );
    routes.insert("/badfrom.html".to_string(), html(page("badfrom", &from_alone, "")));
    // A root inside a form, whose submit the root never sees.
    routes.insert("/badplace.html".to_string(), html(page("badplace", GRANTS, "")));
    // A page radio named with the root's prefix, whose group a view's radio
    // would join.
    routes.insert("/badname.html".to_string(), html(page("badname", GRANTS, BAD_NAME)));
    // The user is in the server's draft and has typed nothing yet.
    routes
        .insert("/untyped.html".to_string(), html(page("untyped", GRANTS, "globalThis.lscUntyped = true;")));
    // Text typed into a first-paint field that asks for a one-time code
    // never reaches the app (jsgen-runtime-dom.js's `$mMount`).
    routes.insert("/secretfill.html".to_string(), html(page("secretfill", GRANTS, SECRET_FILL)));
    // The root is a block only while a transition to `contents` runs.
    routes.insert("/transit.html".to_string(), html(page("transit", GRANTS, TRANSIT)));
    // The page's own script loads an image the policy refuses: the
    // recorder must see it, or its silence elsewhere would prove nothing.
    routes.insert("/canary.html".to_string(), html(page("canary", GRANTS, CANARY)));
    // Text typed into an instance's field in the first paint, before the
    // mount: a first list with the paint's print of its instances, and
    // one whose mount 1 is another component.
    // A print anywhere but first in the page's first list, on the root with
    // only a value, is refused, after a reset too.
    routes.insert("/parts.html".to_string(), html(page("parts", GRANTS, TYPED_PART)));
    routes.insert("/partsother.html".to_string(), html(page("partsother", GRANTS, TYPED_PART)));
    // Values typed into a first paint's date, number, month, time and
    // date-and-time fields before mount move into the app's.
    routes.insert("/carry.html".to_string(), html(page("carry", GRANTS, TYPED_FIELDS)));
    // A first paint with declared image paths, under a CSP that allows
    // 'self': the mounted page shows them from the paint's loads.
    routes.insert("/painted.html".to_string(), html_under(page("painted", GRANTS, ""), CSP_SELF));
    // `ui.onPainted`'s observation, on divs and svgs the driver makes.
    routes.insert("/paintobs.html".to_string(), html(page("paintobs", GRANTS, "")));
    // `ui.onImageLoad`'s outcomes, on data images and granted paths.
    routes.insert("/imgload.html".to_string(), html(page("imgload", GRANTS, "")));
    // `ui.focusFirstFieldIn` and `ui.focusFirstField`, on containers the driver makes.
    routes.insert("/firstfield.html".to_string(), html(page("firstfield", GRANTS, "")));
    // `/pause` answers after 20 ms of the real clock (the driver's `pause`).
    routes
        .insert("/pause".to_string(), answer("text/plain", b"ok".to_vec()).delay(Duration::from_millis(20)));
    routes.insert("/membrane.mjs".to_string(), answer("text/javascript; charset=utf-8", module.into_bytes()));
    // A page whose module carries no drag runtime.
    routes.insert(
        "/nodrag.html".to_string(),
        html(page("nodrag", GRANTS, "").replace("src=\"/membrane.mjs\"", "src=\"/nodrag.mjs\"")),
    );
    routes.insert(
        "/nodrag.mjs".to_string(),
        answer("text/javascript; charset=utf-8", nodrag_module.into_bytes()),
    );
    // A page whose field gives `selection:` and listens only for `change`:
    // its module carries the caret runtime, and its range is put.
    routes.insert(
        "/selonly.html".to_string(),
        html(page("selonly", GRANTS, "").replace("src=\"/membrane.mjs\"", "src=\"/selonly.mjs\"")),
    );
    routes.insert(
        "/selonly.mjs".to_string(),
        answer("text/javascript; charset=utf-8", (selection_page("chrome-selonly") + &driver).into_bytes()),
    );
    routes.insert("/img/ok.png".to_string(), answer("image/png", PNG.to_vec()));
    routes.insert("/img/painted.png".to_string(), answer("image/png", PNG.to_vec()));
    // `/img/slow.png` answers late, so the `painted` page mounts while the
    // paint's image still loads.
    routes.insert(
        "/img/slow.png".to_string(),
        answer("image/png", PNG.to_vec()).delay(Duration::from_millis(1500)),
    );
    routes.insert(
        "/img/moved.png".to_string(),
        Reply::bare("302 Found", vec![("Location".into(), "/secret/x.png".into())], Vec::new()),
    );
    routes.insert("/secret/x.png".to_string(), answer("image/png", PNG.to_vec()));
    routes
        .insert("/img/text.png".to_string(), answer("text/html; charset=utf-8", b"<b>no image</b>".to_vec()));
    let (port, log) = serve(routes);

    let mut failures = Vec::new();
    for mode in [
        "main",
        "fallback",
        "noobserver",
        "novis",
        "noraf",
        "badgrant",
        "anyhost",
        "badany",
        "badfrom",
        "badplace",
        "badname",
        "untyped",
        "secretfill",
        "transit",
        "canary",
        "parts",
        "partsother",
        "carry",
        "painted",
        "paintobs",
        "imgload",
        "firstfield",
        "nodrag",
        "selonly",
    ] {
        let profile = dir.join(format!("chrome-{mode}"));
        std::fs::create_dir_all(&profile).unwrap();
        let out = chrome::run_url(&chrome, &profile, &format!("http://127.0.0.1:{port}/{mode}.html"));
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            dom.contains("</html>"),
            "{mode}: Chrome ({:?}) dumped no DOM:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let report = chrome::page_output(&dom).unwrap_or_else(|e| panic!("{mode}: the driver stopped: {e}"));
        let report = String::from_utf8(report).unwrap();
        let mut checks = 0;
        for line in report.lines() {
            if let Some(record) = line.strip_prefix("record ") {
                eprintln!("{mode}: record {record}");
            } else if line.ends_with(": ok") {
                checks += 1;
            } else {
                failures.push(format!("{mode}: {line}"));
            }
        }
        eprintln!("{mode}: {checks} checks passed");
        assert!(checks > 0, "{mode}: the driver checked nothing:\n{report}");
        let violations = element_text(&dom, "<pre id=\"violations\"");
        // The first paint's declared image paths, which the host app's
        // `img-src blob: data:` refuses in the paint. The mounted page loads
        // them through `fetch`, as the paint did not show them.
        let paint_images = [
            format!("violation img-src http://127.0.0.1:{port}/img/ok.png"),
            format!("violation img-src http://127.0.0.1:{port}/img/moved.png"),
        ];
        let paints_images = !mode.starts_with("parts") && mode != "carry" && mode != "painted";
        let others: Vec<&str> = violations
            .lines()
            .filter(|line| !(paints_images && paint_images.iter().any(|p| p == line)))
            .collect();
        if mode == "canary" {
            if !violations.contains("violation img-src https://other.test/canary.png") {
                failures.push(format!("canary: the recorder missed the violation: {violations:?}"));
            }
        } else if !others.is_empty() {
            failures.push(format!("{mode}: CSP violations:\n{}", others.join("\n")));
        }
        // Chrome may report the paint's refusal twice (its preload scanner's
        // request and the element's); that the mounted page adds none is the
        // driver's check ("mount tries no path the paint could not show").
        if mode == "main" && !violations.lines().any(|line| line == paint_images[0]) {
            failures.push(format!(
                "main: the paint's image was not refused by img-src blob: data:: {violations:?}"
            ));
        }
    }
    let asked = log.lock().unwrap().clone();
    let pages = [
        "/main.html",
        "/fallback.html",
        "/noobserver.html",
        "/novis.html",
        "/noraf.html",
        "/badgrant.html",
        "/anyhost.html",
        "/badany.html",
        "/badfrom.html",
        "/badplace.html",
        "/badname.html",
        "/untyped.html",
        "/secretfill.html",
        "/transit.html",
        "/canary.html",
        "/parts.html",
        "/partsother.html",
        "/carry.html",
        "/painted.html",
        "/paintobs.html",
        "/imgload.html",
        "/firstfield.html",
        "/nodrag.html",
        "/selonly.html",
        "/membrane.mjs",
        "/nodrag.mjs",
        "/selonly.mjs",
        "/pause",
        "/favicon.ico",
    ];
    let images = [
        "/img/ok.png",
        "/img/moved.png",
        "/img/text.png",
        "/img/painted.png",
        "/img/slow.png",
        "/img/missing.png",
    ];
    for path in &asked {
        if !pages.contains(&path.as_str()) && !images.contains(&path.as_str()) {
            failures.push(format!("the server was asked for {path}, which no page names"));
        }
    }
    for path in images {
        if !asked.iter().any(|p| p == path) {
            failures.push(format!("the membrane never fetched {path}"));
        }
    }
    // Only the `painted` page names these: its paint loads each once, and
    // the mounted page shows it from that load, with no second request,
    // even when a late `error` follows the app moving `painted.png` to
    // another path or clearing `slow.png`'s `src` (the driver's checks);
    // the one that answers 404 is asked for by the paint (Chrome's preload
    // scanner and the element may each ask for a failed image) and once by
    // the mounted page's `fetch`, never natively again (the driver checks
    // that the mount gives it no native `src`).
    for path in ["/img/painted.png", "/img/slow.png"] {
        let count = asked.iter().filter(|p| *p == path).count();
        if count != 1 {
            failures.push(format!("the server was asked for {path} {count} times, not once"));
        }
    }
    let missing = asked.iter().filter(|p| *p == "/img/missing.png").count();
    if !(2..=3).contains(&missing) {
        failures.push(format!("the server was asked for /img/missing.png {missing} times, not the paint's one or two and one `fetch`"));
    }
    assert!(failures.is_empty(), "{}\n\nrequests: {asked:?}", failures.join("\n"));
}

/// The texts the membrane's source must not hold, comments included: the
/// HTML and code sinks of tests/dom_target.rs's list and the others a DOM
/// membrane could reach for, the URL and message sinks it has no use for,
/// and a process's words. `location` is `LOCATION_LINES`'s alone.
const SINKS: [&str; 27] = [
    "innerHTML",
    "outerHTML",
    "insertAdjacentHTML",
    "setHTMLUnsafe",
    "parseHTMLUnsafe",
    "createContextualFragment",
    "document.write",
    "DOMParser",
    "srcdoc",
    "eval(",
    "new Function",
    "Function(",
    "import(",
    "cssText",
    "insertRule",
    "setAttributeNS",
    "javascript:",
    "postMessage",
    "XMLHttpRequest",
    "WebSocket",
    "sendBeacon",
    "execCommand",
    "setTimeout",
    "exitCode",
    "stderr",
    "writeSync",
    "from \"node:",
];

/// The lines of compiler/lsc/carried/jsgen-runtime-dom.js that may name `location`, each
/// once and before the membrane's header: F23 captures `Location`'s `assign` at load for
/// `dom.links.load` and `dom.links.leave`, the page's only full loads.
const LOCATION_LINES: [&str; 1] = ["const $loadPlace = globalThis.location;"];

/// The sinks the page's offline part (compiler/lsc/carried/jsgen-runtime-offline.js)
/// may name, each for one reason: its service worker's network wait races
/// a timer (`setTimeout`), and a sign-out tells the origin's other pages
/// on a `BroadcastChannel` with a fixed word (`postMessage`).
const OFFLINE_SINKS_ALLOWED: [&str; 2] = ["setTimeout", "postMessage"];

#[test]
fn the_offline_part_names_no_sink_but_its_own_two() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-offline.js");
    for sink in SINKS {
        if OFFLINE_SINKS_ALLOWED.contains(&sink) {
            continue;
        }
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-offline.js holds {sink:?}");
    }
    // The page side reads its location as the page tail captured it.
    for line in source.lines().filter(|l| l.contains("globalThis.location")) {
        assert!(
            line.contains("const origin = globalThis.location.origin;"),
            "a page-side read of location: {line}"
        );
    }
}

/// The drag runtime is the membrane's code, under its sink rules: it names
/// no sink and no `location`.
#[test]
fn the_drag_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-drag.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-drag.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-drag.js names location");
}

/// The scroll runtime is the membrane's code, under its sink rules too.
#[test]
fn the_scroll_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-scroll.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-scroll.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-scroll.js names location");
}

/// The only sink the page's RTC part (compiler/lsc/carried/jsgen-runtime-rtc.js)
/// may name: the captured `$setTimeout` (with a function callback, never a
/// string sink) for `dom.rtc.createOffer`'s bounded 2,000 ms ICE-gathering
/// fallback timer.
const RTC_SINKS_ALLOWED: [&str; 1] = ["setTimeout"];

/// The RTC runtime is a lazy page runtime, under the same sink rules.
#[test]
fn the_rtc_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-rtc.js");
    for sink in SINKS {
        if RTC_SINKS_ALLOWED.contains(&sink) {
            continue;
        }
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-rtc.js holds {sink:?}");
    }
    let timer_lines: Vec<&str> = source.lines().filter(|l| l.contains("setTimeout")).collect();
    assert_eq!(
        timer_lines.len(),
        1,
        "expected exactly one captured $setTimeout call in jsgen-runtime-rtc.js, got: {timer_lines:?}"
    );
    assert!(
        timer_lines[0].trim() == "timer = $apply($setTimeout, $mGlobal, [finish, $rtcIceTimeoutMs]);",
        "unexpected setTimeout use in jsgen-runtime-rtc.js: {:?}",
        timer_lines[0]
    );
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-rtc.js names location");
}

/// A page build carries the RTC runtime only when the page's code calls
/// `dom.rtc.*` (`compiler/lsc/js.lsc`'s `jsLazyPageRuntimes()`, part `"rtc"`):
/// a page without it ships none of its declarations.
#[test]
fn only_a_page_that_calls_rtc_carries_the_rtc_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-rtc.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 10, "the rtc runtime declares only {declared:?}");
    let plain = page_with_driver("rtc-none", true, "");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page without dom.rtc kept the rtc runtime's {held:?}");
    let dir = scratch("rtc-call");
    write(&dir, "main.dom.lsc", "fn main[dom.rtc]() -> null:\n  _ = dom.rtc.state()\n  null\n");
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc"]);
    let with_rtc = std::fs::read_to_string(dir.join("main.dom.mjs")).unwrap();
    let kept = kept_declarations(&with_rtc);
    assert!(kept.contains("$rtcState"), "a page calling dom.rtc.state() dropped $rtcState");
}

#[test]
fn the_membrane_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-dom.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-dom.js holds {sink:?}");
    }
    let membrane = source.find("// The membrane (M6 U2").expect("the membrane's header");
    let mut seen = [0usize; LOCATION_LINES.len()];
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        if line.contains("location") {
            let allowed = LOCATION_LINES.iter().position(|l| line.trim() == *l);
            let Some(k) = allowed else {
                panic!(
                    "compiler/lsc/carried/jsgen-runtime-dom.js names location outside F23's capture: {line:?}"
                );
            };
            assert!(at < membrane, "the membrane names location: {line:?}");
            seen[k] += 1;
        }
        at += line.len();
    }
    for (k, line) in LOCATION_LINES.iter().enumerate() {
        assert_eq!(
            seen[k], 1,
            "compiler/lsc/carried/jsgen-runtime-dom.js holds {line:?} {} times, not once",
            seen[k]
        );
    }
}

/// The name a line of runtime JS declares at the top level: `function $x(`,
/// `function* $x(`, `async function $x(`, `async function* $x(`,
/// `class $x`, `const $x =`, `let $x =` or `var $x =` at its start: the
/// forms of src/jsgen/shake.rs, without its checks for `=` or
/// `;` after the name and for a comma at depth 0.
fn declared_on(line: &str) -> Option<&str> {
    let starts = [
        "function ",
        "function* ",
        "async function* ",
        "async function ",
        "class ",
        "const ",
        "let ",
        "var ",
    ];
    let rest = starts.iter().find_map(|start| line.strip_prefix(start))?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Each top-level name the membrane declares: from its header to the end
/// of compiler/lsc/carried/jsgen-runtime-dom.js.
fn membrane_declarations() -> Vec<&'static str> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-dom.js");
    let at = source.find("// The membrane (M6 U2").expect("the membrane's header");
    source[at..].lines().filter_map(declared_on).collect()
}

/// The lazy page runtimes declared by the canonical registry `jsLazyPageRuntimes()`
/// in `compiler/lsc/js.lsc`: `(part, requires)` pairs in registry order.
fn lazy_page_runtimes_from_js_lsc() -> Vec<(String, Vec<String>)> {
    let js = std::fs::read_to_string(root().join("compiler/lsc/js.lsc")).unwrap();
    let header = "fn jsLazyPageRuntimes() -> List<JsLazyPageRuntime>:";
    let from = js.find(header).expect("js.lsc's jsLazyPageRuntimes");
    let body = &js[from + header.len()..];
    let to = body.find("\nfn ").expect("function after jsLazyPageRuntimes");
    let section = &body[..to];
    let mut parts = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for record in section.split("JsLazyPageRuntime(").skip(1) {
        let part_marker = "part: \"";
        let part_start =
            record.find(part_marker).expect("JsLazyPageRuntime record missing `part:`") + part_marker.len();
        let part_end =
            record[part_start..].find('"').expect("JsLazyPageRuntime `part:` missing closing quote");
        let part = record[part_start..part_start + part_end].to_string();
        assert!(!part.is_empty(), "empty part in jsLazyPageRuntimes()");
        assert!(seen.insert(part.clone()), "duplicate part {part:?} in jsLazyPageRuntimes()");
        let mut requires = Vec::new();
        if let Some(req_at) = record.find("requires:") {
            let after_req = &record[req_at..];
            let open = after_req.find('[').expect("requires missing `[`");
            let close = after_req[open + 1..].find(']').expect("requires missing `]`");
            let inner = &after_req[open + 1..open + 1 + close];
            let mut rest = inner;
            while let Some(q1) = rest.find('"') {
                let after_q1 = &rest[q1 + 1..];
                let q2 = after_q1.find('"').expect("unterminated string in requires");
                let dep = after_q1[..q2].to_string();
                assert!(
                    seen.contains(&dep),
                    "jsLazyPageRuntimes(): `{part}` requires `{dep}`, which is not declared earlier"
                );
                requires.push(dep);
                rest = &after_q1[q2 + 1..];
            }
        }
        parts.push((part, requires));
    }
    assert!(!parts.is_empty(), "jsLazyPageRuntimes() parsed 0 entries");
    parts
}

/// A page module holds jsgen-runtime-dom.js and any of the lazy runtimes
/// after it, as one ES module, so a top-level name two of them declare is a
/// `SyntaxError` that stops the page before its first line runs (a
/// `const $mStopProp` in the membrane beside the hint runtime's own did that
/// to every page with a hint). Each name is declared in one of these files
/// only.
#[test]
fn the_page_runtimes_declare_each_name_once() {
    let dir = root().join("compiler/lsc/carried");
    let mut files = vec![(
        "jsgen-runtime-dom.js".to_string(),
        std::fs::read_to_string(dir.join("jsgen-runtime-dom.js")).unwrap(),
    )];
    for (part, _) in lazy_page_runtimes_from_js_lsc() {
        let name = runtime_file(&part);
        let source =
            std::fs::read_to_string(dir.join(&name)).unwrap_or_else(|e| panic!("reading {name}: {e}"));
        files.push((name, source));
    }
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut twice = Vec::new();
    for (file, source) in &files {
        for name in source.lines().filter_map(declared_on) {
            if let Some(first) = seen.insert(name.to_string(), file.clone()) {
                twice.push(format!("{name} in {first} and {file}"));
            }
        }
    }
    assert!(twice.is_empty(), "declared twice in one page's runtime: {twice:?}");
}

/// Each `$`-name `source` reads outside its `//` comment lines: a `$`
/// that no name character, `.`, quote or backtick comes before, then a
/// letter or `_`, then letters, digits and `_`.
fn dollar_names(source: &str) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let after_name = i > 0 && {
                let b = chars[i - 1];
                b.is_ascii_alphanumeric() || matches!(b, '_' | '$' | '.' | '"' | '\'' | '`')
            };
            let starts = i + 1 < chars.len() && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_');
            if chars[i] == '$' && !after_name && starts {
                let mut end = i + 1;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                    end += 1;
                }
                names.insert(chars[i..end].iter().collect());
                i = end;
            } else {
                i += 1;
            }
        }
    }
    names
}

/// The runtime files every DOM page carries, by their name after
/// `jsgen-runtime` ("" is jsgen-runtime.js): the ones compiler/lsc/js.lsc's
/// `jsLibraryRuntimeFiles` and `jsPageRuntimeFiles` name.
const EVERY_PAGE: [&str; 9] =
    ["", "values", "bytes", "strings", "tasks", "timers", "library", "dom", "offline"];

/// The other carried runtime files that are no lazy part: a page holds one
/// only when its code reaches it (compiler/lsc/node_build.lsc), or only a
/// program or a library build carries it. A lazy part may not read their names.
const NOT_EVERY_PAGE: [&str; 20] = [
    "caps",
    "crypto",
    "crypto-library",
    "crypto-program",
    "domread",
    "ed25519",
    "ed25519-library",
    "ed25519-program",
    "freeze",
    "fs",
    "hash",
    "hash-library",
    "hash-program",
    "host",
    "math",
    "net",
    "page",
    "proc",
    "unicode",
    "watch",
];

/// A carried runtime file's name: "" is jsgen-runtime.js, "dom" jsgen-runtime-dom.js.
fn runtime_file(part: &str) -> String {
    if part.is_empty() { "jsgen-runtime.js".to_string() } else { format!("jsgen-runtime-{part}.js") }
}

/// A lazy part reads only names that the runtime files every page carries
/// declare (`EVERY_PAGE`: the membrane and the shared runtime), that it
/// declares itself, or that a part it rides with (`requires` in
/// `jsLazyPageRuntimes()`) declares. A name only another lazy
/// part declares is a `ReferenceError` on a page that carries this part
/// without that one: main's drag runtime read the hint runtime's
/// `$mStopProp`, so a drag page with no hint threw at its swallowed click.
#[test]
fn each_lazy_part_reads_only_names_every_page_or_the_part_declares() {
    let dir = root().join("compiler/lsc/carried");
    let read = |part: &str| {
        let path = dir.join(runtime_file(part));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
    };
    let js = std::fs::read_to_string(root().join("compiler/lsc/js.lsc")).unwrap();
    let from = js.find("fn jsLibraryRuntimeFiles()").expect("js.lsc's jsLibraryRuntimeFiles");
    let to = from + js[from..].find("\nstruct JsLazyPageRuntime:").expect("js.lsc's JsLazyPageRuntime");
    let mut named: Vec<&str> =
        js[from..to].split('"').filter_map(|s| s.strip_prefix("compiler/lsc/carried/")).collect();
    named.sort();
    named.dedup();
    let mut listed: Vec<String> = EVERY_PAGE.iter().map(|&p| runtime_file(p)).collect();
    listed.sort();
    assert_eq!(
        named, listed,
        "EVERY_PAGE is not the files js.lsc's jsLibraryRuntimeFiles and jsPageRuntimeFiles name"
    );
    let lazy = lazy_page_runtimes_from_js_lsc();
    let node_build = std::fs::read_to_string(root().join("compiler/lsc/node_build.lsc")).unwrap();
    assert!(
        node_build.contains("jsNeededLazyPageRuntimePaths(") && !node_build.contains("want_drag"),
        "node_build.lsc must select lazy page runtimes from jsLazyPageRuntimes() via jsNeededLazyPageRuntimePaths"
    );
    let js_reach = std::fs::read_to_string(root().join("compiler/lsc/js_reach.test.lsc")).unwrap();
    assert!(js_reach.contains("jsLazyPageRuntimes()"), "js_reach.test.lsc must iterate jsLazyPageRuntimes()");
    let every_files: std::collections::HashSet<String> =
        EVERY_PAGE.iter().map(|&p| runtime_file(p)).collect();
    let lazy_files: std::collections::HashSet<String> = lazy.iter().map(|(p, _)| runtime_file(p)).collect();
    let not_every_files: std::collections::HashSet<String> =
        NOT_EVERY_PAGE.iter().map(|&p| runtime_file(p)).collect();
    for file in &lazy_files {
        assert!(
            !every_files.contains(file) && !not_every_files.contains(file),
            "{file} is listed in jsLazyPageRuntimes() and also in EVERY_PAGE or NOT_EVERY_PAGE"
        );
        assert!(dir.join(file).is_file(), "{file} in jsLazyPageRuntimes() does not exist in carried/");
    }
    for entry in std::fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.starts_with("jsgen-runtime") || !name.ends_with(".js") {
            continue;
        }
        assert!(
            every_files.contains(&name) || lazy_files.contains(&name) || not_every_files.contains(&name),
            "{name} is in none of EVERY_PAGE, jsLazyPageRuntimes() and NOT_EVERY_PAGE: add it to the one it belongs to"
        );
    }
    let mut every_page = std::collections::HashSet::new();
    for part in EVERY_PAGE {
        let source = std::fs::read_to_string(dir.join(runtime_file(part))).unwrap();
        every_page.extend(source.lines().filter_map(declared_on).map(str::to_string));
    }
    assert!(
        every_page.contains("$apply") && every_page.contains("$mStack"),
        "the runtime files were not read"
    );
    let req_map: HashMap<&str, &[String]> =
        lazy.iter().map(|(p, reqs)| (p.as_str(), reqs.as_slice())).collect();
    let mut unknown = Vec::new();
    for (part, _) in &lazy {
        let source = read(part);
        let mut known: std::collections::HashSet<String> =
            source.lines().filter_map(declared_on).map(str::to_string).collect();
        let mut pending: Vec<&str> = req_map[part.as_str()].iter().map(String::as_str).collect();
        let mut visited = std::collections::HashSet::new();
        while let Some(dep) = pending.pop() {
            if !visited.insert(dep) {
                continue;
            }
            known.extend(read(dep).lines().filter_map(declared_on).map(str::to_string));
            if let Some(more) = req_map.get(dep) {
                pending.extend(more.iter().map(String::as_str));
            }
        }
        let mut names: Vec<String> = dollar_names(&source)
            .into_iter()
            .filter(|n| !known.contains(n) && !every_page.contains(n))
            .collect();
        names.sort();
        if !names.is_empty() {
            unknown.push(format!("jsgen-runtime-{part}.js reads {}", names.join(", ")));
        }
    }
    assert!(
        unknown.is_empty(),
        "a lazy part reads a name that neither every page nor the part declares: {unknown:?}"
    );
}

/// The page operations that reach into the membrane, each a root of the
/// pass when a page's code names it, and the membrane declarations that only it reaches: `$domPatch`
/// and `dom.take` (`$pageTake`) reach every check, table, listener and
/// layer; lsc/page's reply to a `net.get` (`$pageReply`) reaches
/// `$mSawReply`, which notes the URLs an outbound link source's reply held,
/// and what only it uses; and `dom.writeText` (`$domWriteText`),
/// as lsc/page's `$pageReset` does, reaches `$mUnmount`, which forgets what
/// the membrane mounted. `$mIndexOf` is not `$pageReply`'s alone: a click
/// reaches it through F19's Copy hook (`$copyClick`, then `$textFits`).
/// `PAGE_SOURCE` names every root through LightScript: its loop reaches
/// `$domPatch` and `$pageTake` (and `$pageReset`, so `$mUnmount`), its
/// read `$pageReply`, and its `dom.writeText` `$domWriteText`.
const MEMBRANE_ROOTS: [(&str, &[&str]); 4] = [
    ("$domPatch", &[]),
    ("$pageTake", &[]),
    ("$pageReply", &["$mSawReply", "$mProse"]),
    ("$domWriteText", &["$mUnmount"]),
];

/// The membrane declarations no page's code reaches, which every page
/// drops: U2's `$domTake`, which lsc/page's `dom.take` (`$pageTake`) and
/// `dom.known` (`$pageKnown`) replaced, and `$mFreeze`, which only it
/// uses. The Rust lsc's library let this test name `$domTake` as a root;
/// the drivers take records through lsc/page's two (`lscDomTake`).
const UNREACHED: [&str; 2] = ["$mFreeze", "$domTake"];

/// The names the page's module declares before its ready marker.
fn kept_declarations(module: &str) -> std::collections::HashSet<&str> {
    let runtime = &module[..module.find("\n// --- runtime ready ---\n").expect("the ready marker")];
    runtime.lines().filter_map(declared_on).collect()
}

/// A page keeps only the runtime its code reaches, so a check that
/// only a dropped function names goes with it. A page that can patch keeps
/// the whole membrane but what `MEMBRANE_ROOTS` says only a root it does
/// not reach reaches, and a page that names every root keeps all of it; a
/// page that only writes text keeps none of its checks. If a membrane
/// declaration is ever reached some other way, this fails, and
/// `MEMBRANE_ROOTS` says how. Each page is `PAGE_SOURCE`, built by the lsc under
/// test: with its read, it names every root; without, all but
/// `$pageReply`.
#[test]
fn a_page_that_can_patch_keeps_the_whole_membrane() {
    let names = membrane_declarations();
    assert!(names.len() > 100, "found {} membrane declarations", names.len());
    let module = page_with_driver("keep-every", true, "");
    let kept = kept_declarations(&module);
    for (root, _) in MEMBRANE_ROOTS {
        assert!(kept.contains(root), "the page that names every root does not reach {root}");
    }
    let dropped: Vec<&str> = names.iter().copied().filter(|name| !kept.contains(name)).collect();
    assert_eq!(dropped, UNREACHED, "a page that names every root dropped these membrane declarations");
    // The membrane's source keeps its comments; the page's module, none.
    assert!(!module.contains("// The membrane (M6 U2"), "the page kept the runtime's comments");
    let patching = page_with_driver("keep-loop", false, "");
    let kept = kept_declarations(&patching);
    assert!(kept.contains("$domPatch") && kept.contains("$pageTake"), "the page that patches does not");
    let mut dropped: Vec<&str> = names.iter().copied().filter(|name| !kept.contains(name)).collect();
    let mut only_others: Vec<&str> = MEMBRANE_ROOTS
        .iter()
        .filter(|(root, _)| !kept.contains(root))
        .flat_map(|(_, only)| only.iter().copied())
        .collect();
    assert_eq!(only_others, ["$mSawReply", "$mProse"], "the page without a read reaches {kept:?}");
    only_others.extend(UNREACHED);
    dropped.sort();
    only_others.sort();
    assert_eq!(dropped, only_others, "a page that patches and takes dropped other membrane declarations");
    let plain = page_module("keep-plain", "fn main[dom]():\n  dom.writeText(\"x\")\n");
    for name in ["$domPatch", "$domTake", "$mRead", "$mAttrProblem", "$mMount"] {
        assert!(!plain.contains(&format!("function {name}(")), "a page that only writes text kept {name}");
    }
}

/// The membrane's size budget, gzipped. The design set
/// 4 KB as a first budget "to measure, not promises", and a review
/// asked U2 to measure and reset it: the membrane's source, from its header
/// to the end of compiler/lsc/carried/jsgen-runtime-dom.js, comments included, was 22,037
/// bytes gzipped at U2 (74,653 bytes) after its reviews, where
/// browser host v2's host.mjs is 28,991. Growth past the budget is then a
/// decision, not a drift. U5's layers (kinds, the stack, sheets, the scroll lock, placement, Escape, presses,
/// typeahead and moves) took it to 32,299 (112,280 bytes, GNU gzip -9),
/// and reset it to 34 KB, which leaves U4 about 1.7 KB. U4
/// took it to about 33.7 KB, and the outbound check past 34 KB, so it is 35 KB.
/// Punctuation keys, the typing controls they skip and the page's
/// shortcuts with focus on nothing (F29)
/// add about 430 bytes and took it to about 35.2 KB, so it is 36 KB.
/// Ids scoped to a component instance fit within it. Punctuation keys on macOS and full
/// loads took it to 35,982 (main b4ccd44c, GNU gzip -9), so the
/// header's rules moved to docs/j1-js-backend.md ("The membrane"),
/// leaving a pointer: 34,034.
/// Until Nov 9 the measure counted those comments, which no page ships.
/// Since then it counts the membrane as a page ships it
/// (`shipped_membrane`): on main c3f49dfd
/// that was 92,575 bytes and 23,268 gzipped, where the source with its
/// comments was 122,493 and 35,303. 36 KB of the source held about 24 KB
/// of shipped code, so 36 KB shipped would be a raise of about half;
/// the budget is 28 KB, about 4.7 KB of room.
/// It counts from the membrane's header on: the sections above that
/// header in jsgen-runtime-dom.js (F27, F25, F27b, F19) ship too but are
/// not counted here. Raised to 28,200 when several islands' rules (the
/// scroll lock counted over a page's islands, Escape by the order layers
/// opened in) took the shipped membrane to 28,048: about 150 bytes of room.
/// `ui.drag`'s runtime (a sheet that follows the thumb, swipe rows),
/// the membrane's first new behaviour of that size since layers, adds
/// about 3.8 KB more: the budget is 33 KB, a decision made with that
/// change (Nov 29 2026) because the feature needs the runtime on the page.
/// The same day the drag moved to its own file, which only a page that
/// makes a drag carries (compiler/lsc/carried/jsgen-runtime-drag.js, with
/// its own budget, `DRAG_BUDGET_GZIPPED`): the membrane shipped 28,311
/// gzipped, and the budget is 29 KB, about 700 bytes of room for the
/// islands work in flight.
/// Raised to 30,500 on Dec 3, 2026 for the `on_animation_end` and `on_visible` blocks.
/// `ui.onVisible`'s observation then moved to its own carried file, which
/// only a page that calls it carries (jsgen-runtime-visible.js, with its own
/// budget, `VISIBLE_BUDGET_GZIPPED`), as the drag did: only its hook stays here.
///
/// With the hint runtime (a delay, four sides, a controlled open and
/// `data-side`) the membrane measured 31,364 gzipped, over the 30,500
/// budget. Raised to 31,600 for the tooltip PR on Dec 3, 2026 by the
/// language lead (about 235 bytes of room). The next feature past it moves
/// its code into a lazy runtime file (the jsgen-runtime-drag.js pattern)
/// instead of raising this line.
///
/// Raised to 31,700 for the onVisible re-land on Dec 3, 2026, at the language
/// lead's order to land it: main after the indeterminate merge plus the `$vRun`
/// hook measured 31,642. The lead can reverse it.
///
/// Raised to 31,800 for the scroll seam on Dec 3, 2026, by its author, for the
/// language lead (who can reverse it): the
/// seam's two hooks measure 31,706 (6 over): main at cc0d7abce1d with the two
/// hooks, which add about 58 bytes of it. The scroll code itself is in its own file; the next feature past 31,800 moves its code
/// into a lazy runtime file instead of raising this line.
///
/// The hint runtime then moved to its own carried file, which only a page that
/// calls `ui.hintFor` carries (jsgen-runtime-hint.js, with its own budget,
/// `HINT_BUDGET_GZIPPED`), as the drag did: only its hook stays here. The
/// membrane measured 29,677 gzipped, and the budget is 30,000 on Dec 4, 2026
/// (about 320 bytes of room). The accepting paste's hook then took it to about
/// 29,920 (about 80 bytes of room); its logic rides in jsgen-runtime-paste.js.
///
/// Raised to 30,200 on Dec 4, 2026 for the give-back fix (a layer whose
/// opener is hidden or unusable gives focus to its `ui.returnFocusTo` target
/// or the opener's nearest focusable ancestor), by its author for the language
/// lead, who approved it and can reverse it: it runs on every layer's close,
/// so it stays in the membrane. It measured 30,134 with this fix (branch
/// commit 708154ca). A change
/// that would take the membrane past 30,200 asks the language lead first.
///
/// Raised to 30,250 on Dec 5, 2026 for the unanchored flow popover (its
/// `ui.popoverTarget` trigger is not an outside press, and a press outside
/// that lands on nothing that takes focus gives focus back to its opener at
/// its release, for a popover in the flow with no anchor only):
/// it measured 30,236 with the change on its branch (approved at 30,250 by
/// the language lead on Dec 5, 2026), then 30,276 with main merged and the
/// two gates the review asked for (the trigger exclusion and the give-back
/// only for a popover in the flow with no anchor).
///
/// Raised to 30,280 on Dec 5, 2026 for this change, approved by the language
/// lead at 5:41 PM ET ("approved raising MEMBRANE_BUDGET_GZIPPED to 30,280";
/// measured 30,276 gzipped, 119,818 bytes), who can reverse it. A change that would
/// take the membrane past 30,280 asks the language lead first.
///
/// Raised to 30,380 on Dec 6, 2026 for mounted file inputs (the files
/// runtime's hooks, measured 30,370 gzipped, 120,213 bytes; the files code
/// itself is the lazy jsgen-runtime-files.js), approved by the language lead
/// at 1:39 AM ET (the lazy split and the +91 gz of hooks "exactly right"),
/// who can reverse it. A change that would take the
/// membrane past 30,380 asks the language lead first.
///
/// Raised to 30,391 on Dec 7, 2026 for SVG geometry's hook (`$kRun`, the call
/// that checks an SVG attribute's value, which the lazy jsgen-runtime-geometry.js
/// replaces; the geometry code itself is that lazy file). Measured 30,391
/// gzipped, 120,225 bytes: +11 over the 30,380 above, after the hook was cut
/// from 30,395 to its present form. Approved by the language lead at 3:35 AM ET
/// on Dec 7, 2026, who wrote "Approved — you have language-lead approval to
/// raise MEMBRANE_BUDGET_GZIPPED in tests/dom_membrane.rs from 30,380 to 30,391
/// (+11 gzipped bytes)" for this change (the whole reply is in the PR file).
/// The language lead can reverse it. A change that would take the membrane past 30,391 asks
/// the language lead first.
///
/// Raised to 30,720 on Dec 7, 2026 for popover boundaries (`boundary:` on
/// `ui.anchor`, `ui.popupOf` and `ui.hintFor`, `data-side` on a bounded
/// popover, and the `placed` event behind `ui.onPlaced`). Measured 30,704
/// gzipped, 121,582 bytes: +313 over the 30,391 above. This is a budget
/// decision that needed the language lead's OK, and has it (on the PR,
/// comment 1205883, Dec 7, 2026, approving 30_720 for this change with no
/// lazy-file move; the whole reply is in the PR file); the lead can
/// reverse it. A change that would take the
/// membrane past 30,720 asks the language lead first.
///
/// Raised to 30,960 on Dec 7, 2026 for `ui.onPageKey` (a `Page+` key binding on
/// a nested node: `$mKeySpec`'s page flag, the `$mPages` registry, `$mOnKey`'s
/// taken result, and `$mOnPageKey`'s document-order walk). Measured 30,953
/// gzipped, 122,442 bytes: +249 over the 30,704 above. The language lead
/// approved it ("set MEMBRANE_BUDGET_GZIPPED tightly above your exact measured
/// size, up to at most 31_000", Dec 7, 2026, 4:59 PM ET); the lead can
/// reverse it. A change that would take the membrane past 30,960 asks the
/// language lead first.
///
/// Raised to 31,020 on Dec 7, 2026 for `$mVisible` without `checkVisibility`
/// (a node's client rects and computed `visibility`, with `getClientRects`
/// and DOMRectList's `length` in `$mReady`). Measured 31,015 gzipped,
/// 122,753 bytes: +62 over the 30,953 above. The language lead approved
/// 31,020 for this change on Dec 7, 2026; the lead can reverse it. A change
/// that would take the membrane past 31,020 asks the language lead first.
///
/// Raised to 31,120 on Dec 7, 2026 for the render stamp of a layer's `placed`
/// record (`$mWait`, `$mWaitOpen`: the record of a list's own open waits for
/// the list's render to count, so the queue stays in the order of its renders).
/// Measured 31,114 gzipped, 123,105 bytes: +99 over the 31,015 above.
/// The language lead approved it ("approved to raise `MEMBRANE_BUDGET_GZIPPED`
/// from `31,020` to `31,120` (for the measured `31,114 B` gz, +99 B)", Dec 7,
/// 2026, 11:50 PM ET); the lead can reverse it. A change that would take the
/// membrane past 31,120 asks the language lead first.
///
/// Raised to 31,225 on Dec 8, 2026 for `ui.noImplicitSubmit()` (the
/// membrane's `noSubmit` mark on an element, and `$mNoSubmit`, which takes
/// the browser's implicit submission from Enter in a one-line field under it,
/// held key included). Measured 31,220 gzipped, 123,594 bytes: +106 over the
/// 31,114 above, after reusing `$mCarried`'s input types. The language lead
/// approved it ("Approved raising `MEMBRANE_BUDGET_GZIPPED` from `31,120` to
/// `31,225`", Dec 8, 2026, 2:46 AM ET); the lead can reverse it. A change that
/// would take the membrane past 31,225 asks the language lead first.
///
/// Raised to 31,240 for `ui.onKeyCopy(chord, text, msg)` (`$keyCopy`, which
/// writes a key's text through `$copyDo`, the code `ui.onCopy`'s click
/// already ran). Measured 31,238 gzipped, 123,695 bytes: +18 over the
/// 31,220 above. The language lead approved it ("Approved: raising
/// `MEMBRANE_BUDGET_GZIPPED` from `31,225` to `31,240`", Dec 8, 2026, 6:00 AM
/// ET); the lead can reverse it. A change that would take the membrane past
/// 31,240 asks the language lead first.
///
/// Raised to 31,295 for Enter on a nested link, button or summary staying the
/// control's (`$mOnKey`'s `own`). Measured 31,291 gzipped, 123,886 bytes: +53
/// over the 31,238 above. The language lead approved it ("Approved: raising
/// `MEMBRANE_BUDGET_GZIPPED` from `31,240` to `31,295` (measured `31,291`)",
/// Dec 8, 2026, 9:21 AM ET); the lead can reverse it. A change that would take
/// the membrane past 31,295 asks the language lead first.
///
/// Raised to 31,300 for the review's fix on that change: the skip is for a bare
/// Enter only, so a chord binding on the container still sends. Measured
/// 31,298 gzipped, 123,942 bytes: +7 over 31,291, +3 over the 31,295 above.
/// The language lead approved it ("approved to raise MEMBRANE_BUDGET_GZIPPED
/// to 31,300 (measured 31,298 gzipped)", Dec 8, 2026, 9:41 AM ET); the lead can
/// reverse it. A change that would take the membrane past 31,300 asks the
/// language lead first.
/// Raised to 31,335 for a render writing the model's value back over a value
/// the page set with no event (`$mSetValue`). Measured 31,330 gzipped, 124,091
/// bytes: +32 over the 31,298 above. The language lead approved it ("Raise
/// `MEMBRANE_BUDGET_GZIPPED` from `31,300` to `31,335` (measured `31,330`
/// gzipped, `124,091` bytes)", Dec 8, 2026, 10:37 AM ET); the lead can reverse
/// it. A change that would take the membrane past 31,335 asks the language lead
/// first.
///
/// Raised to 31,340 for the review's fix on that change: `seen` is set to what
/// the field shows after the write, so a value the field cleans is written
/// once. Measured 31,336 gzipped, 124,105 bytes: +6 over 31,330, +1 over the
/// 31,335 above. The language lead approved it ("to raise
/// `MEMBRANE_BUDGET_GZIPPED` to `31,340` (measured `31,336` gzipped / `124,105`
/// bytes)", Dec 8, 2026, 10:47 AM ET); the lead can reverse it. A change that
/// would take the membrane past 31,340 asks the language lead first.
///
/// Raised to 31,390 for a path link's `#id` fragment: `$mHrefProblem`
/// matches `links` on the path and query before the first `#` and takes the
/// fragment only as one unscoped id. Measured 31,385 gzipped, 124,173 bytes:
/// +49 over the 31,336 above, after the check was cut from +103. The language
/// lead approved it ("OK to raise MEMBRANE_BUDGET_GZIPPED from 31,340 to
/// 31,390", Dec 9, 2026, 4:16 AM ET); the lead can
/// reverse it. A change that would take the membrane past 31,390 asks the
/// language lead first.
///
/// Raised to 31,568 for the page sheet (`ui.sheet(page: true)`): the
/// membrane keeps a layer's page flag, its check of a page sheet's tag, and
/// the calls into the page sheet runtime (`$qRun`), which a page carries
/// only when it calls `ui.sheet` (`PAGE_SHEET_BUDGET_GZIPPED` below holds
/// that part). Measured 31,568 gzipped, 124,961 bytes: +183 over the 31,385
/// above. The language lead approved it ("If [the path link's change] lands
/// first (at `31,390`): raise to `31,570` in [the page sheet's] after
/// re-measuring against updated `main`", Dec 9, 2026, 4:29 AM ET); the lead
/// can reverse it. A change that would take the membrane past 31,568 asks the
/// language lead first.
///
/// Raised to 31,660 for split-owner `ui.popupOf(..., place_at: str = "")`:
/// `$mPlacement` parses an optional trailing `^<id>` on `popupof`, `$mPlace`
/// resolves both owner and `place_at` (closing and reporting if either is
/// missing, and forcing the measured path when `place_at` is set),
/// `$mHintSide` writes `data-side` when `place_at` is set (and `$mSetAttr` /
/// `$mClearAttr` remove it when both `boundary` and `place_at` go),
/// `$mOpened` sets `L.back` to an active focusable descendant inside the
/// owner or else the owner itself so Escape returns focus reliably on user
/// and programmatic opens, and `$mOnFocusOut` checks owner subtree
/// containment. Measured 31,655 gzipped, 125,237 bytes: +87 over the 31,568
/// above. The language lead pre-authorized it ("if measured gzipped size
/// exceeds `31_568`, you are authorized to raise `MEMBRANE_BUDGET_GZIPPED`
/// tightly to `measured + <= 10 B` up to at most `31_700`", Dec 13, 2026,
/// ~4:18 AM ET); the lead can reverse it. A change that would take the
/// membrane past 31,660 asks the language lead first.
///
/// Raised to 32,900 for `object-fit` / `object-position` value checks
/// (follow-up of the object-fit values issue): the membrane now mirrors check.lsc's value
/// grammars for these properties (`$mObjectFitOk` / `$mObjectPositionOk`
/// with the shared `$mCallOk`, `$mLenPctOk` and split-token helpers) so the
/// browser-side check refuses the same values check.lsc refuses, instead of
/// only recognizing the property names. Measured 32,827 gzipped, 129,742
/// bytes: +1,167 over the 31,660 above.
///
/// The language lead authorized the raise (waiver
/// relayed Dec 16, 2026, 10:23 AM ET: "a modest raise (~1.2 KB gz measured)
/// is fine to include in the same PR"); the language lead can reverse it. A
/// change that would take the membrane past 32,900 asks the language lead
/// first.
///
/// Raised to 33,040 on Dec 16, 2026 for `$mTouchActionOk`, the membrane
/// mirror of `check.lsc`'s `touchActionOk` (the touch-action values
/// follow-up). Measured 33,037 gzipped, 130,635 bytes: +210 over the
/// 32,827 above. The language lead approved it ("Approved ... raising
/// `MEMBRANE_BUDGET_GZIPPED` ... from `32,900` to `33,040` (tightly matching
/// the `33,037` gz measurement for `$mTouchActionOk` parity with
/// `check.lsc`)", Dec 16, 2026, 10:22 PM ET); the lead can reverse it. A
/// change that would take the membrane past 33,040 asks the language lead
/// first.
///
/// Raised to 33,240 on Dec 17, 2026 for focus-neutral release when clearing
/// `popover` on an open non-hidden manual popover (`$mDropLayer` / `$mShut` /
/// `$mShutNow` / `$mRefocus`): removing `popover` directly without
/// `hidePopover()` or opener give-back preserves DOM node identity and
/// `document.activeElement` inside a kept element returning to inline flow.
/// Measured 33,234 gzipped, 130,981 bytes: +197 over the 33,037 above. The
/// language lead pre-approved it ("raising `MEMBRANE_BUDGET_GZIPPED` in
/// `tests/dom_membrane.rs` tightly to the measured value (up to 33,250, with
/// the usual history comment)", Dec 17, 2026, ~2:45 AM ET); the lead can
/// reverse it. A change that would take the membrane past 33,240 asks the
/// language lead first.
///
/// Raised to 33,320 on Dec 18, 2026 for the caret read API (the caret
/// design's read half): an input record's selection and `inputType` pass
/// through the membrane (`$cRun`, `$mEnqueue`'s `sel`, `$mRebase`'s move
/// hook), while the reads, the move and the conversion to bytes ride in the
/// caret runtime (jsgen-runtime-caret.js, `CARET_BUDGET_GZIPPED`), which
/// only a page that listens for input carries. Base 33,230 gzipped, 131,555
/// bytes (main merged at 5142a3d2b66); measured 33,328 gzipped, 131,777
/// bytes: +98, then 33,311 (+81) once the caret runtime made the input check
/// itself. The same reads kept in the membrane measured 33,558 (+328).
/// The standard library's lead asked for the lazy part (pay for what you
/// use). This is a budget decision that needed the language lead's OK, and
/// has it (Dec 18, 2026, 4:25 PM ET: 33,320, trimmed from the 33,340
/// asked, with the caret runtime at 820 and composer at 2,860; the
/// +81 membrane and the plain page's +406 are "the right trade-off"); the
/// lead can reverse it. A change that would take the membrane past 33,320
/// asks the language lead first.
///
/// Raised to 34,195 on Dec 19, 2026 for mounted native form POST navigation,
/// unprefixed non-radio control names, and in-place `formdata` radio-name
/// rewriting (`$mFormPostOk` and `$mOnFormData` in `$mHandle`, `info.rn` and
/// dynamic `<input type="radio">` rooting in `$mSetAttr` / `$mClearAttr`):
/// post-#41174 base 33,293 gzipped; measured 34,184 gzipped, 135,855 bytes
/// (+891 gz: ~+142 gz for unprefixed non-radio control names with dynamic
/// radio isolation, ~+340 gz for fail-closed `SubmitEvent`/submitter/`data-lsc-form-posts`
/// validation, and ~+409 gz for order-preserving `$mOnFormData` radio-name
/// rewriting on `formdata`). The language lead approved keeping the budget
/// tight (~10-15 bytes slack over measured, up to 34,250) on Dec 19, 2026;
/// the lead can reverse it. A change that would take the membrane past 34,195
/// asks the language lead first.
/// Raised to 34,235 on Dec 20, 2026 for native availability suppression in
/// event dispatch (`$mOff` shared with `$mDrawn`, plus the `live` parameter in
/// `$mUp` for click, key, typeahead, and copy events): base 34,184 gzipped;
/// measured 34,222 gzipped, 135,944 bytes (+38 gz, 13 bytes slack). The
/// language lead approved the raise on Dec 20, 2026; the lead can reverse it.
/// A change that would take the membrane past 34,235 asks the language lead
/// first.
const MEMBRANE_BUDGET_GZIPPED: usize = 34_235;

/// The membrane as a page ships it: the module of a page that names every
/// root (`MEMBRANE_ROOTS`; `PAGE_SOURCE` with its read), so that it keeps the
/// whole membrane, from the membrane's first declaration to the first
/// declaration that is not the membrane's, or else the ready marker. The
/// pass that drops the runtime nothing calls (compiler/lsc/js_shake.lsc)
/// writes it without its comments and blank lines, and the membrane ends
/// a page's own runtime (compiler/lsc/js.lsc's `jsPageRuntimeFiles`). A
/// page that uses Unicode, hashes, ed25519, crypto or math has that
/// runtime after it (compiler/lsc/node_build.lsc), as this page has
/// Unicode's for lsc/ui; no membrane declaration may follow it.
fn shipped_membrane() -> String {
    let module = page_with_driver("shipped", true, "");
    let end = module.find("\n// --- runtime ready ---\n").expect("the ready marker") + 1;
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-dom.js");
    let header = source.find("// The membrane (M6 U2").expect("the membrane's header");
    let first =
        source[header..].lines().find(|line| declared_on(line).is_some()).expect("a membrane declaration");
    assert!(!first.contains("//"), "the membrane's first declaration has a comment on its line: {first:?}");
    let start = module[..end]
        .find(&format!("\n{first}\n"))
        .unwrap_or_else(|| panic!("the page does not hold the membrane's first line, {first:?}"))
        + 1;
    let names: std::collections::HashSet<&str> = membrane_declarations().into_iter().collect();
    let mut cut = end;
    let mut at = start;
    for line in module[start..end].split_inclusive('\n') {
        if declared_on(line).is_some_and(|name| !names.contains(name)) {
            cut = at;
            break;
        }
        at += line.len();
    }
    for name in module[cut..end].lines().filter_map(declared_on) {
        assert!(
            !names.contains(name),
            "the page's runtime after the membrane declares the membrane's {name}"
        );
    }
    module[start..cut].to_string()
}

/// `bytes` gzipped by `gzip -9`, or `None` where no `gzip` runs (never on
/// CI).
fn gzipped(bytes: &[u8]) -> Option<usize> {
    let child = Command::new("gzip").arg("-9c").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let Ok(mut child) = child else {
        let ci = ci::on_ci();
        assert!(!ci, "no `gzip` on PATH on CI");
        return None;
    };
    let mut stdin = child.stdin.take().unwrap();
    let bytes = bytes.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(out.status.success(), "gzip failed");
    Some(out.stdout.len())
}

/// The drag runtime's code as a page ships it: from its first declaration
/// to its last statement, which sets the membrane's `$gRun`
/// (compiler/lsc/carried/jsgen-runtime-drag.js), in `module`, or `None` where the
/// page carries none of it.
fn shipped_drag(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-drag.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("a drag declaration");
    assert!(
        !first.contains("//"),
        "the drag runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..].find("\n$gRun = {").expect("the drag runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$gRun`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// A page build carries the drag runtime only when the page's code makes a
/// `ui.Drag`, by `ui.drag` or by the struct itself (compiler/lsc/js.lsc's
/// `jsLazyPageRuntimes()`, part `"drag"`): a page with no drag ships none of its code, and
/// still has the membrane's `$gRun`, null, so a patch that listens for a
/// drag is refused (driver.js's `nodrag` page).
#[test]
fn only_a_page_that_makes_a_drag_carries_the_drag_runtime() {
    // Every top-level declaration of the drag runtime: a page that makes a
    // drag keeps them all (its last statement, `$gRun = {...}`, reaches
    // each through its five entries), and a page with no drag keeps none.
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-drag.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 40, "the drag runtime declares only {declared:?}");
    let plain = page_with_driver("drag-none", true, "");
    assert!(shipped_drag(&plain).is_none(), "a page with no drag carries the drag runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no drag kept the drag runtime's {held:?}");
    assert!(plain.contains("\nlet $gRun = null;\n"), "a page with no drag lost the membrane's `$gRun`");
    let by_call = drag_page_with_driver("drag-call", true, "");
    assert!(shipped_drag(&by_call).is_some(), "a page that calls ui.drag carries no drag runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that makes a drag dropped the drag runtime's {dropped:?}");
    let literal = DRAG_VIEW.replace("ui.drag(.y, ", "ui.Drag(axis: .y, ");
    let source = PAGE_SOURCE.replace(PLAIN_VIEW, &literal).replace("READ", NO_READ);
    let by_struct = page_module("drag-struct", &source);
    assert!(shipped_drag(&by_struct).is_some(), "a page that makes a ui.Drag itself carries no drag runtime");
    // A page that only names the factory in a string carries none.
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$make_lsc_mui_mDrag()\")");
    assert!(shipped_drag(&page_module("drag-string", &named)).is_none(), "a string carried the drag runtime");
}

/// `PAGE_SOURCE`'s view as a text field that listens for input, which its
/// `main` never shows, so that the page carries the caret runtime
/// (compiler/lsc/carried/jsgen-runtime-caret.js), which a build carries only
/// for a page whose code references `ui.onInput`, as every builder's
/// `on_input:` does.
const INPUT_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .input(id: \"t\", on_input: 6, label: \"Phone\")
    .p(f'${n}')
";

/// `page_with_driver`'s page, its view a text field with `on_input:`
/// (`INPUT_VIEW`).
fn input_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, INPUT_VIEW).replace("READ", READ))
}

/// A view whose text field gives `selection:` and listens only for
/// `change`: no `on_input:`, so the caret runtime comes only by the caret
/// part's `selectionAs` entry (compiler/lsc/js.lsc).
const SELECTION_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .telInput(id: \"t\", selection: ui.TextRange(start: 0, end: 1), value: f'${n}', on_change: 6, label: \"Phone\")
    .p(f'${n}')
";

/// `PAGE_SOURCE`'s page, its read in, its view `SELECTION_VIEW`.
fn selection_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, SELECTION_VIEW).replace("READ", READ))
}

/// The caret runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_caret(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-caret.js"),
        "caret",
        "$cRun = {",
    )
}

/// The caret runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`, and reaches the page only through the membrane's
/// captured copies, since a page's script may replace prototype methods. It
/// reads a field's selection and an edit's kind from the DOM; it converts
/// the offsets against the value the membrane already queued (`take`), and
/// those the app gives against the value the app gave. Since it carries the
/// write side's hooks, wrapping the membrane's own functions, it reads a
/// field's value too, but only through the membrane's `$mValueOf`, never
/// the DOM's `value` itself (the write half changed this: the read half's
/// runtime read no value at all). It writes a selection only after a focus
/// check, through the membrane's captured setters.
#[test]
fn the_caret_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-caret.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-caret.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-caret.js names location");
    for method in [
        ".addEventListener(",
        ".getAttribute(",
        ".setSelectionRange(",
        ".split(",
        ".slice(",
        ".indexOf(",
        ".push(",
        ".selectionStart",
        ".selectionEnd",
        ".selectionDirection",
        ".inputType",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-caret.js calls or reads {method} directly");
    }
    for read in ["\"value\"", "$mInValue"] {
        assert!(!source.contains(read), "jsgen-runtime-caret.js reads {read}");
    }
}

/// A page build carries the caret runtime only when the page's code
/// references `ui.onInput` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part
/// `"caret"`), as every builder's `on_input:` does: a page without it ships
/// none of its code and keeps the membrane's `$cRun`, null, so its records
/// carry no selection (it has no input listener to send one).
#[test]
fn only_a_page_that_listens_for_input_carries_the_caret_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-caret.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() >= 4, "the caret runtime declares only {declared:?}");
    let plain = page_with_driver("caret-none", true, "");
    assert!(shipped_caret(&plain).is_none(), "a page with no input listener carries the caret runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no input listener kept the caret runtime's {held:?}");
    assert!(
        plain.contains("\nlet $cRun = null;\n"),
        "a page with no input listener lost the membrane's `$cRun`"
    );
    let by_call = input_page("caret-call");
    assert!(shipped_caret(&by_call).is_some(), "a page with an input listener carries no caret runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with an input listener dropped the caret runtime's {dropped:?}");
}

/// A page whose field gives `selection:` but has no `on_input:` (only
/// `on_change:`, as the design's Q8 tells such apps to listen) carries the
/// caret runtime whole: without it the membrane refuses the field's `range`
/// patch. The Chrome test's `selonly` page puts one.
#[test]
fn a_page_that_gives_a_selection_without_an_input_listener_carries_the_caret_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-caret.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(!SELECTION_VIEW.contains("on_input"), "the selection page listens for input after all");
    let module = selection_page("caret-selection");
    assert!(
        shipped_caret(&module).is_some(),
        "a page with `selection:` and no input listener carries no caret runtime"
    );
    let kept = kept_declarations(&module);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(
        dropped.is_empty(),
        "a page with `selection:` and no input listener dropped the caret runtime's {dropped:?}"
    );
}

/// The caret runtime's budget, gzipped, as a page with an input listener
/// ships it (`shipped_caret`). Set with its move out of the membrane (Dec 18,
/// 2026, the caret design's read half) at its measured size plus about
/// 8% (measured 451 gzipped, 935 bytes, alone): pages with no input listener
/// pay none of it, and growth past it is a decision, as the membrane's is.
/// Raised to 820 the same day, when the UTF-16 to UTF-8 conversion and Q1's
/// snap moved here from lib/ui's `rangeOf` and `byteAt`, which every lsc/ui
/// page carried (about 340 gzipped there, plain pages included): measured
/// 776 gzipped, 1,711 bytes, alone (+325); then 802, 1,775 bytes, once it made
/// the membrane's input check itself (the membrane fell 17). The write half's caret code
/// (Q4's replay, Q6's mapping) lands here (below). It needed the language
/// lead's OK, and has it (Dec 18, 2026, 4:25 PM ET); the lead can reverse
/// it.
/// Raised to 1,910 the same day for the write half, which rides here whole
/// so that the membrane gains nothing: the range's conversion from bytes
/// with Q1's snap (`$cAt`, one converter for both ways now), its check
/// (`$cRange`) and its apply after the value, Q4's closing record and
/// composing flag, Q6's mapping, and the wrappers of the membrane's
/// `$mApply`, `$mSetValue`, `$mRebase`, `$mOnInput`, `$mOnComposition` and
/// `$mEmailValue` that run them: measured 1,898 gzipped, 5,210 bytes
/// (+1,096). Pages with no input listener and no `selection:` still pay
/// none of it. It has the language lead's OK (Dec 18, 2026, 6:15 PM
/// ET); the lead can reverse it.
const CARET_BUDGET_GZIPPED: usize = 1_910;

/// Also logs what a page pays for the caret runtime where it ships, inside
/// the page's own module: the input page's whole module, gzipped, beside the
/// same page with a plain view.
#[test]
fn the_caret_runtime_stays_within_its_budget() {
    let module = input_page("caret-shipped");
    let caret = shipped_caret(&module).expect("the input page's caret runtime");
    let Some(gz) = gzipped(caret.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the caret runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the caret runtime as a page ships it: {} bytes, {gz} gzipped (budget {CARET_BUDGET_GZIPPED})",
        caret.len()
    );
    let plain = page_with_driver("caret-plain-page", true, "");
    if let (Some(a), Some(b)) = (gzipped(plain.as_bytes()), gzipped(module.as_bytes())) {
        eprintln!(
            "whole page modules: plain view {} bytes, {a} gzipped; input view {} bytes, {b} gzipped",
            plain.len(),
            module.len()
        );
    }
    assert!(
        gz <= CARET_BUDGET_GZIPPED,
        "the caret runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {CARET_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The drag runtime's budget, gzipped, as a page that makes a drag ships it
/// (`shipped_drag`). Set with its move out of the membrane (Nov 29
/// 2026), when it shipped 17,728 bytes, 4,780 gzipped: pages with no drag
/// pay none of it, and growth past it is a decision, as the membrane's is.
const DRAG_BUDGET_GZIPPED: usize = 5_000;

#[test]
fn the_drag_runtime_stays_within_its_budget() {
    let module = drag_page_with_driver("drag-shipped", true, "");
    let drag = shipped_drag(&module).expect("the drag page's drag runtime");
    let Some(gz) = gzipped(drag.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the drag runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the drag runtime as a page ships it: {} bytes, {gz} gzipped (budget {DRAG_BUDGET_GZIPPED})",
        drag.len()
    );
    assert!(
        gz <= DRAG_BUDGET_GZIPPED,
        "the drag runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {DRAG_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The scroll runtime's code as a page ships it, from its first declaration to
/// its last statement, which sets the membrane's `$sRun`, in `module`, or `None`
/// where the page carries none of it.
fn shipped_scroll(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-scroll.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("a scroll declaration");
    assert!(
        !first.contains("//"),
        "the scroll runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..].find("\n$sRun = {").expect("the scroll runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$sRun`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// A page build carries the scroll runtime only when the page's code makes a
/// `ui.Scrolled`, `ui.AnchorEnd` or `ui.ScrollTo` (js.lsc's `jsLazyPageRuntimes()`, part `"scroll"`):
/// a page with none ships none of its code, and still has the membrane's
/// `$sRun`, null, so a patch that listens for a scroll is refused.
#[test]
fn only_a_page_that_uses_the_scroll_seam_carries_the_scroll_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-scroll.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 20, "the scroll runtime declares only {declared:?}");
    let plain = page_with_driver("scroll-none", true, "");
    assert!(shipped_scroll(&plain).is_none(), "a page with no scroller carries the scroll runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no scroller kept the scroll runtime's {held:?}");
    assert!(plain.contains("\nlet $sRun = null;\n"), "a page with no scroller lost the membrane's `$sRun`");
    let used = scroll_page_with_driver("scroll-call", true, "");
    assert!(shipped_scroll(&used).is_some(), "a page that uses the scroll seam carries no scroll runtime");
    let kept = kept_declarations(&used);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that uses the scroll seam dropped the scroll runtime's {dropped:?}");
    let direct = scroll_view_page("scroll-direct", SCROLL_DIRECT_VIEW, true, "");
    assert!(
        shipped_scroll(&direct).is_some(),
        "a page that uses ui.onScroll directly carries no scroll runtime"
    );
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$make_lsc_mui_mScrolled()\")");
    assert!(
        shipped_scroll(&page_module("scroll-string", &named)).is_none(),
        "a string carried the scroll runtime"
    );
}

/// The scroll runtime's budget, gzipped, as a page that uses the seam ships it
/// (`shipped_scroll`). Set at its first measure plus about 10% (Dec 3 2026:
/// it shipped 6,877 bytes, 2,081 gzipped): pages that use none of its seams pay none of it, and
/// growth past it is a decision, as the membrane's is. `ui.lengthOf` and `ui.landed` are not in it:
/// they ride in their own lazy file (`OBSERVE_BUDGET_GZIPPED`), so a page that only scrolls ships what main
/// shipped (7,879 bytes, 2,291 gzipped with the jump repair) and the membrane's own budget did not move.
/// Raised 2,300 to 2,400 on Dec 4 2026 for the observe runtime's hook in this file (8,246 bytes, 2,386 gzipped, +95 over main).
/// Raised 2,400 to 2,620 for slotEach/scrollToChild (PR 38980): the child state and logic live in the
/// lazy child file; what stays here is the hook (`$sKd`), the spec branch and the check names
/// (9,112 bytes, 2,612 gzipped, +226 over main's 2,386). Lead's earlier OK was 2,700.
const SCROLL_BUDGET_GZIPPED: usize = 2_620;

#[test]
fn the_scroll_runtime_stays_within_its_budget() {
    let module = scroll_page_with_driver("scroll-shipped", true, "");
    let scroll = shipped_scroll(&module).expect("the scroll page's scroll runtime");
    let Some(gz) = gzipped(scroll.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the scroll runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the scroll runtime as a page ships it: {} bytes, {gz} gzipped (budget {SCROLL_BUDGET_GZIPPED})",
        scroll.len()
    );
    assert!(
        gz <= SCROLL_BUDGET_GZIPPED,
        "the scroll runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {SCROLL_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The observe runtime is the membrane's code, under its sink rules too.
#[test]
fn the_observe_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-observe.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-observe.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-observe.js names location");
}

/// A scroller that also reports a computed length and landed items
/// (`ui.lengthOf`, `ui.landed`): the page then carries the observe runtime
/// (compiler/lsc/carried/jsgen-runtime-observe.js) after the scroll runtime.
const OBSERVE_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_scroll: ui.scrolled(1), on_length: ui.lengthOf(\"--u\", 2), on_landed: ui.landed(\"data-body\", \"data-voice\", 3)): .p(f'${n}')
";

/// A view that only reports a length, and one that only reports landed items,
/// with no other scroll seam: each page carries the observe runtime, and the
/// scroll runtime it rides on.
const LENGTH_ONLY_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_length: ui.lengthOf(\"--u\", 2)): .p(f'${n}')
";
const LANDED_ONLY_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_landed: ui.landed(\"data-body\", \"data-voice\", 3)): .p(f'${n}')
";

/// The observe runtime's code as a page ships it, from its first declaration
/// to its last statement, which sets the scroll runtime's `$sObs`, or `None`.
fn shipped_observe(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-observe.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("an observe declaration");
    assert!(
        !first.contains("//"),
        "the observe runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..].find("\n$sObs = {").expect("the observe runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$sObs`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// Only a page whose code makes a `ui.LengthOf` or `ui.Landed` carries the
/// observe runtime (js.lsc's `jsLazyPageRuntimes()`, part `"observe"`): a page that only scrolls
/// ships the scroll runtime and none of the observe code.
#[test]
fn only_a_page_that_observes_lengths_or_landings_carries_the_observe_runtime() {
    let scrolls = scroll_page_with_driver("observe-none", true, "");
    assert!(shipped_scroll(&scrolls).is_some(), "the scrolling page carries no scroll runtime");
    assert!(shipped_observe(&scrolls).is_none(), "a page that only scrolls carries the observe runtime");
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-observe.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    let kept = kept_declarations(&scrolls);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page that only scrolls kept the observe runtime's {held:?}");
    let observes = scroll_view_page("observe-call", OBSERVE_VIEW, true, "");
    assert!(shipped_scroll(&observes).is_some(), "an observing page carries no scroll runtime");
    assert!(shipped_observe(&observes).is_some(), "an observing page carries no observe runtime");
    for (name, view) in [("observe-length-only", LENGTH_ONLY_VIEW), ("observe-landed-only", LANDED_ONLY_VIEW)]
    {
        let page = scroll_view_page(name, view, true, "");
        assert!(
            shipped_scroll(&page).is_some(),
            "{name}: no scroll runtime, for the observe runtime to ride on"
        );
        assert!(shipped_observe(&page).is_some(), "{name}: no observe runtime");
    }
    let kept = kept_declarations(&observes);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "an observing page dropped the observe runtime's {dropped:?}");
}

/// The observe runtime's budget, gzipped, as a page that uses it ships it
/// (`shipped_observe`), beside the scroll runtime's own. Dec 4 2026: set at its
/// first measure plus about 10%.
const OBSERVE_BUDGET_GZIPPED: usize = 2_300;

#[test]
fn the_observe_runtime_stays_within_its_budget() {
    let module = scroll_view_page("observe-shipped", OBSERVE_VIEW, true, "");
    let observe = shipped_observe(&module).expect("the observing page's observe runtime");
    let Some(gz) = gzipped(observe.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the observe runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the observe runtime as a page ships it: {} bytes, {gz} gzipped (budget {OBSERVE_BUDGET_GZIPPED})",
        observe.len()
    );
    assert!(
        gz <= OBSERVE_BUDGET_GZIPPED,
        "the observe runtime as a page ships it is {gz} bytes gzipped, past its budget of {OBSERVE_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The child runtime is the membrane's code, under its sink rules too.
#[test]
fn the_child_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-child.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-child.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-child.js names location");
}

/// A scroller held by child and one that is told its child
/// (`ui.scrollToChild`, `ui.childAt`): each page then carries the child runtime
/// (compiler/lsc/carried/jsgen-runtime-child.js) after the scroll runtime.
const CHILD_TO_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", scroll_to: ui.scrollToChild(.x, 1, 1)): .p(f'${n}')
";
const CHILD_AT_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.onChildAt(ui.childAt(.x, .start, 2))]): .p(f'${n}')
";

/// The child runtime's code as a page ships it, from its first declaration to
/// its last statement, which sets the scroll runtime's `$sKd`, or `None`.
fn shipped_child(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-child.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("a child declaration");
    assert!(
        !first.contains("//"),
        "the child runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..].find("\n$sKd = {").expect("the child runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$sKd`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// Only a page whose code calls `ui.scrollToChild` or makes a `ui.ChildAt`
/// carries the child runtime (js.lsc's `jsLazyPageRuntimes()`, part `"child"`): a page that scrolls
/// by pixels or observes lengths ships the scroll runtime and none of it.
#[test]
fn only_a_page_that_scrolls_by_child_carries_the_child_runtime() {
    let scrolls = scroll_page_with_driver("child-none", true, "");
    assert!(shipped_scroll(&scrolls).is_some(), "the scrolling page carries no scroll runtime");
    assert!(shipped_child(&scrolls).is_none(), "a page that only scrolls carries the child runtime");
    let observes = scroll_view_page("child-observe", OBSERVE_VIEW, true, "");
    assert!(shipped_child(&observes).is_none(), "an observing page carries the child runtime");
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-child.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    let kept = kept_declarations(&scrolls);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page that only scrolls kept the child runtime's {held:?}");
    for (name, view) in [("child-to", CHILD_TO_VIEW), ("child-at", CHILD_AT_VIEW)] {
        let page = scroll_view_page(name, view, true, "");
        assert!(
            shipped_scroll(&page).is_some(),
            "{name}: no scroll runtime, for the child runtime to ride on"
        );
        assert!(shipped_child(&page).is_some(), "{name}: no child runtime");
        let kept = kept_declarations(&page);
        let dropped: Vec<&&str> = declared.iter().filter(|d| !kept.contains(*d)).collect();
        assert!(dropped.is_empty(), "{name}: dropped the child runtime's {dropped:?}");
    }
}

/// The child runtime's budget, gzipped, as a page that uses it ships it
/// (`shipped_child`), beside the scroll runtime's own. Dec 4 2026: set about 5% over its
/// measure at PR 38980's head (6,970 bytes, 2,101 gzipped; see the line the test prints).
const CHILD_BUDGET_GZIPPED: usize = 2_200;

#[test]
fn the_child_runtime_stays_within_its_budget() {
    let module = scroll_view_page("child-shipped", CHILD_TO_VIEW, true, "");
    let child = shipped_child(&module).expect("the child page's child runtime");
    let Some(gz) = gzipped(child.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the child runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the child runtime as a page ships it: {} bytes, {gz} gzipped (budget {CHILD_BUDGET_GZIPPED})",
        child.len()
    );
    assert!(
        gz <= CHILD_BUDGET_GZIPPED,
        "the child runtime as a page ships it is {gz} bytes gzipped, past its budget of {CHILD_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The visibility runtime is the membrane's code, under its sink rules: it
/// names no sink and no `location`.
#[test]
fn the_visibility_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-visible.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-visible.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-visible.js names location");
}

/// The visibility runtime's code as a page ships it: from its first
/// declaration to its last statement, which sets the membrane's `$vRun`
/// (compiler/lsc/carried/jsgen-runtime-visible.js), in `module`, or `None`
/// where the page carries none of it.
fn shipped_visible(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-visible.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("a visibility declaration");
    assert!(
        !first.contains("//"),
        "the visibility runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end =
        module[start..].find("\n$vRun = {").expect("the visibility runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$vRun`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// A page build carries the visibility runtime only when the page's code
/// calls `ui.onVisible` or `ui.scrollRoot` (compiler/lsc/js.lsc's
/// `jsLazyPageRuntimes()`, part `"visible"`): a page with neither ships none of its code, and
/// still has the membrane's `$vRun`, null, so a patch that listens for
/// visibility is refused (driver.js's `nodrag` page).
#[test]
fn only_a_page_that_calls_on_visible_carries_the_visibility_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-visible.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 20, "the visibility runtime declares only {declared:?}");
    let plain = page_with_driver("visible-none", true, "");
    assert!(shipped_visible(&plain).is_none(), "a page with no on_visible carries the visibility runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no on_visible kept the visibility runtime's {held:?}");
    assert!(plain.contains("\nlet $vRun = null;\n"), "a page with no on_visible lost the membrane's `$vRun`");
    let by_call = drag_page_with_driver("visible-call", true, "");
    assert!(
        shipped_visible(&by_call).is_some(),
        "a page that calls ui.onVisible carries no visibility runtime"
    );
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(
        dropped.is_empty(),
        "a page that calls ui.onVisible dropped the visibility runtime's {dropped:?}"
    );
    // `ui.scrollRoot` alone carries it too, and a string that names the
    // builder carries none.
    let root_view =
        "fn view(n: int) -> ui.Node<int>:\n  ui.div(id: \"n\", attrs: [ui.scrollRoot()]): .p(f'${n}')\n";
    let source = PAGE_SOURCE.replace(PLAIN_VIEW, root_view).replace("READ", NO_READ);
    assert!(
        shipped_visible(&page_module("visible-root", &source)).is_some(),
        "a page that calls ui.scrollRoot carries no visibility runtime"
    );
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$f_lsc_mui_monVisible$$1()\")");
    assert!(
        shipped_visible(&page_module("visible-string", &named)).is_none(),
        "a string carried the visibility runtime"
    );
}

/// The visibility runtime's budget, gzipped, as a page that calls
/// `ui.onVisible` ships it (`shipped_visible`). Set with its move out of the
/// membrane (Dec 3, 2026) at 2,350: its measured size then (2,135 gzipped, 6,621
/// bytes) plus about 10%. Raised to 2,560 for `ui.onVisible`'s `root_id:` and
/// `root:` and `viewport:`, whose named-root lookup
/// measured 2,516 gzipped, 8,017 bytes. Pages with no `ui.onVisible` pay none of
/// it, and growth past it is a decision, as the membrane's is.
const VISIBLE_BUDGET_GZIPPED: usize = 2_560;

#[test]
fn the_visibility_runtime_stays_within_its_budget() {
    let module = drag_page_with_driver("visible-shipped", true, "");
    let visible = shipped_visible(&module).expect("the page's visibility runtime");
    let Some(gz) = gzipped(visible.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the visibility runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the visibility runtime as a page ships it: {} bytes, {gz} gzipped (budget {VISIBLE_BUDGET_GZIPPED})",
        visible.len()
    );
    assert!(
        gz <= VISIBLE_BUDGET_GZIPPED,
        "the visibility runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {VISIBLE_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with a reading-motion listener (`ui.onVisibleMotion`),
/// which its `main` never shows, so that the page carries the visibility
/// motion runtime (compiler/lsc/carried/jsgen-runtime-visible-motion.js) after
/// the visibility runtime, which a build carries only for a page whose code
/// references `ui.onVisibleMotion`.
const VISIBLE_MOTION_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.onVisibleMotion(1)]): .p(f'${n}')
";

/// `page_with_driver`'s page, its view a reading-motion listener (`VISIBLE_MOTION_VIEW`).
fn visible_motion_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, VISIBLE_MOTION_VIEW).replace("READ", READ))
}

/// The visibility motion runtime's code as a page ships it, or `None` where
/// the page carries none of it.
fn shipped_visible_motion(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-visible-motion.js"),
        "visible-motion",
        "$vRun = {",
    )
}

/// The visibility motion runtime is the membrane's code, under its sink rules:
/// it names no sink and no `location`, and reaches the page only through the
/// membrane's captured copies.
#[test]
fn the_visible_motion_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-visible-motion.js");
    for sink in SINKS {
        assert!(
            !source.contains(sink),
            "compiler/lsc/carried/jsgen-runtime-visible-motion.js holds {sink:?}"
        );
    }
    assert!(
        !source.contains("location"),
        "compiler/lsc/carried/jsgen-runtime-visible-motion.js names location"
    );
    for method in [
        ".addEventListener(",
        ".removeEventListener(",
        ".getBoundingClientRect(",
        ".getAttribute(",
        ".closest(",
        ".split(",
        ".slice(",
        ".startsWith(",
        ".charCodeAt(",
        "requestAnimationFrame(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-visible-motion.js calls {method} directly");
    }
}

/// A page build carries the visibility motion runtime only when the page's code
/// calls `ui.onVisibleMotion` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"visible-motion"`):
/// a plain page or one that only calls `ui.onVisible` ships none of its code,
/// while a page that calls `ui.onVisibleMotion` ships both the visibility
/// runtime and the visibility motion runtime.
#[test]
fn only_a_page_that_calls_on_visible_motion_carries_the_visible_motion_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-visible-motion.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 20, "the visibility motion runtime declares only {declared:?}");
    let plain = page_with_driver("visible-motion-none", true, "");
    assert!(
        shipped_visible_motion(&plain).is_none(),
        "a page with no onVisibleMotion carries the visibility motion runtime"
    );
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no onVisibleMotion kept the visibility motion runtime's {held:?}");
    let visible_only = drag_page_with_driver("visible-motion-visible-only", true, "");
    assert!(
        shipped_visible(&visible_only).is_some(),
        "a page that calls ui.onVisible carries no visibility runtime"
    );
    assert!(
        shipped_visible_motion(&visible_only).is_none(),
        "a page that only calls ui.onVisible carries the visibility motion runtime"
    );
    let by_call = visible_motion_page("visible-motion-call");
    assert!(
        shipped_visible(&by_call).is_some(),
        "a page that calls ui.onVisibleMotion carries no visibility runtime"
    );
    assert!(
        shipped_visible_motion(&by_call).is_some(),
        "a page that calls ui.onVisibleMotion carries no visibility motion runtime"
    );
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(
        dropped.is_empty(),
        "a page that calls ui.onVisibleMotion dropped the visibility motion runtime's {dropped:?}"
    );
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$f_lsc_mui_monVisibleMotion$$1()\")");
    assert!(
        shipped_visible_motion(&page_module("visible-motion-string", &named)).is_none(),
        "a string carried the visibility motion runtime"
    );
}

/// The visibility motion runtime's budget, gzipped, as a page that calls
/// `ui.onVisibleMotion` ships it (`shipped_visible_motion`). Pages with no
/// `ui.onVisibleMotion` pay none of it, and growth past it is a decision, as
/// the membrane's is.
const VISIBLE_MOTION_BUDGET_GZIPPED: usize = 4_300;

#[test]
fn the_visible_motion_runtime_stays_within_its_budget() {
    let module = visible_motion_page("visible-motion-shipped");
    let motion = shipped_visible_motion(&module).expect("the page's visibility motion runtime");
    let Some(gz) = gzipped(motion.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the visibility motion runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the visibility motion runtime as a page ships it: {} bytes, {gz} gzipped (budget {VISIBLE_MOTION_BUDGET_GZIPPED})",
        motion.len()
    );
    assert!(
        gz <= VISIBLE_MOTION_BUDGET_GZIPPED,
        "the visibility motion runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {VISIBLE_MOTION_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with a hint (`ui.hintFor`), which its `main` never
/// shows, so that the page carries the hint runtime
/// (compiler/lsc/carried/jsgen-runtime-hint.js), which a build carries only
/// for a page whose code references `ui.hintFor`.
const HINT_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.popover(), ui.hintFor(\"t\")]): .p(f'${n}')
";

/// `page_with_driver`'s page, its view a hint (`HINT_VIEW`).
fn hint_page_with_driver(name: &str, read: bool, driver: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    let source =
        PAGE_SOURCE.replace(PLAIN_VIEW, HINT_VIEW).replace("READ", if read { READ } else { NO_READ });
    page_module(name, &source) + driver
}

/// The hint runtime is the membrane's code, under its sink rules: it names
/// no sink and no `location`.
#[test]
fn the_hint_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-hint.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-hint.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-hint.js names location");
}

/// The hint runtime's code as a page ships it: from its first declaration to
/// its last statement, which sets the membrane's `$hRun`
/// (compiler/lsc/carried/jsgen-runtime-hint.js), in `module`, or `None` where
/// the page carries none of it.
fn shipped_hint(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-hint.js");
    let first = source.lines().find(|line| declared_on(line).is_some()).expect("a hint declaration");
    assert!(
        !first.contains("//"),
        "the hint runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..].find("\n$hRun = {").expect("the hint runtime's last statement") + start + 1;
    let close = module[end..].find("\n};\n").expect("the end of `$hRun`'s record") + end + 4;
    Some(module[start..close].to_string())
}

/// A page build carries the hint runtime only when the page's code references
/// `ui.hintFor` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"hint"`): a page with no hint
/// ships none of its code, and still has the membrane's `$hRun`, null, so a
/// patch that sets `hintfor` is refused.
#[test]
fn only_a_page_that_calls_hint_for_carries_the_hint_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-hint.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 20, "the hint runtime declares only {declared:?}");
    let plain = page_with_driver("hint-none", true, "");
    assert!(shipped_hint(&plain).is_none(), "a page with no hint carries the hint runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no hint kept the hint runtime's {held:?}");
    assert!(plain.contains("\nlet $hRun = null;\n"), "a page with no hint lost the membrane's `$hRun`");
    let by_call = hint_page_with_driver("hint-call", true, "");
    assert!(shipped_hint(&by_call).is_some(), "a page that calls ui.hintFor carries no hint runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that calls ui.hintFor dropped the hint runtime's {dropped:?}");
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$f_lsc_mui_mhintFor$$1()\")");
    assert!(shipped_hint(&page_module("hint-string", &named)).is_none(), "a string carried the hint runtime");
}

/// A supported `task` call passes its builder as a bare function reference
/// to `$spawnCall*`; it must carry the same runtime as a direct call. Bare
/// named functions are not source values: this tests the actual lowering.
#[test]
fn task_builders_carry_their_lazy_page_runtimes() {
    let cases = [
        ("hint-task", "ui.hintFor(\"t\")", "$hRun = {", "$f_lsc_mui_mhintFor$$"),
        ("visible-task", "ui.scrollRoot()", "$vRun = {", "$f_lsc_mui_mscrollRoot$$"),
        ("paste-task", "ui.onPasteOnly(1, [.url])", "$pRun = {", "$f_lsc_mui_monPasteOnly$$"),
    ];
    // `ui.onPointer` gives a list, so its task's result is spread.
    let source = PAGE_SOURCE
        .replace("fn main[dom, net]():", "fn main[dom, net, task]():")
        .replace(
            "  s: page.Screen<int>",
            "  h: Task<List<ui.Attr<int>>> = task ui.onPointer(1, capture: true)\n  attrs <= h\n  s: page.Screen<int>",
        )
        .replace("view(0))", "ui.div(attrs: attrs): .p(\"hi\"))")
        .replace("READ", NO_READ);
    let module = page_module("pointer-task", &source);
    assert!(
        module.lines().any(|line| line.contains("$spawnCall") && line.contains("$f_lsc_mui_monPointer$$")),
        "pointer-task: fixture no longer passes the builder to the task runtime"
    );
    assert!(module.contains("$uRun = {"), "pointer-task: task builder lost $uRun = {{");
    for (name, call, runtime, entry) in cases {
        let source = PAGE_SOURCE
            .replace("fn main[dom, net]():", "fn main[dom, net, task]():")
            .replace(
                "  s: page.Screen<int>",
                &format!("  h: Task<ui.Attr<int>> = task {call}\n  attr <= h\n  s: page.Screen<int>"),
            )
            .replace("view(0))", "ui.div(attrs: [attr]): .p(\"hi\"))")
            .replace("READ", NO_READ);
        let module = page_module(name, &source);
        assert!(
            module.lines().any(|line| line.contains("$spawnCall") && line.contains(entry)),
            "{name}: fixture no longer passes the builder to the task runtime"
        );
        assert!(module.contains(runtime), "{name}: task builder lost {runtime}");
    }
}

/// The paste runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`.
#[test]
fn the_paste_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-paste.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-paste.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-paste.js names location");
    // A page's script may replace prototype methods, so the part reads text
    // only through the membrane's captured copies ($mStarts, $mLower, ...).
    for method in [
        ".startsWith(",
        ".endsWith(",
        ".trim(",
        ".split(",
        ".slice(",
        ".toLowerCase(",
        ".charAt(",
        ".charCodeAt(",
        ".indexOf(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-paste.js calls {method} directly");
    }
}

/// A page build carries the paste runtime
/// (compiler/lsc/carried/jsgen-runtime-paste.js) only when the page's code calls
/// `ui.onPasteOnly` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"paste"`): a page without
/// the call has none of its code and a null `$pRun`, so a patch that listens
/// for an accepting paste is refused (driver.js, mode `nodrag`).
#[test]
fn only_a_page_that_calls_on_paste_only_carries_the_paste_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-paste.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() >= 2, "the paste runtime declares only {declared:?}");
    let plain = page_with_driver("paste-none", true, "");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no accepting paste kept the paste runtime's {held:?}");
    assert!(
        plain.contains("\nlet $pRun = null;\n"),
        "a page with no accepting paste lost the membrane's `$pRun`"
    );
    let by_call = drag_page_with_driver("paste-call", true, "");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that calls ui.onPasteOnly dropped the paste runtime's {dropped:?}");
    assert!(by_call.contains("\n$pRun = {"), "a page that calls ui.onPasteOnly sets no `$pRun`");
}

/// `PAGE_SOURCE`'s view with a pointer listener (`ui.onPointer`) that
/// captures, which its `main` never shows, so that the page carries the
/// pointer runtime (compiler/lsc/carried/jsgen-runtime-pointer.js), which a
/// build carries only for a page whose code references `ui.onPointer`.
const POINTER_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", style: Map(\"touch-action\": \"none\"), attrs: ui.onPointer(1, move: 2, up: 3, cancel: 4, capture: true)): .p(f'${n}')
";

/// `page_with_driver`'s page, its view a pointer listener (`POINTER_VIEW`).
fn pointer_page_with_driver(name: &str, read: bool, driver: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    let source =
        PAGE_SOURCE.replace(PLAIN_VIEW, POINTER_VIEW).replace("READ", if read { READ } else { NO_READ });
    page_module(name, &source) + driver
}

/// The pointer runtime is the membrane's code, under its sink rules: it names
/// no sink and no `location`, and reads text only through the membrane's
/// captured copies.
#[test]
fn the_pointer_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-pointer.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-pointer.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-pointer.js names location");
    for method in
        [".startsWith(", ".split(", ".slice(", ".toFixed(", ".addEventListener(", ".setPointerCapture("]
    {
        assert!(!source.contains(method), "jsgen-runtime-pointer.js calls {method} directly");
    }
}

/// The pointer runtime's code as a page ships it: from its first declaration
/// to its last statement, which sets the membrane's `$uRun`
/// (compiler/lsc/carried/jsgen-runtime-pointer.js), in `module`, or `None`
/// where the page carries none of it.
fn shipped_pointer(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-pointer.js"),
        "pointer",
        "$uRun = {",
    )
}

/// A page build carries the pointer runtime only when the page's code
/// references `ui.onPointer` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"pointer"`): a page
/// with none ships none of its code, and still has the membrane's `$uRun`,
/// null, so a patch that listens for a pointer event is refused (driver.js,
/// mode `nodrag`).
#[test]
fn only_a_page_that_calls_on_pointer_carries_the_pointer_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-pointer.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 10, "the pointer runtime declares only {declared:?}");
    let plain = page_with_driver("pointer-none", true, "");
    assert!(shipped_pointer(&plain).is_none(), "a page with no pointer listener carries the pointer runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no pointer listener kept the pointer runtime's {held:?}");
    assert!(
        plain.contains("\nlet $uRun = null;\n"),
        "a page with no pointer listener lost the membrane's `$uRun`"
    );
    let by_call = pointer_page_with_driver("pointer-call", true, "");
    assert!(shipped_pointer(&by_call).is_some(), "a page that calls ui.onPointer carries no pointer runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that calls ui.onPointer dropped the pointer runtime's {dropped:?}");
    let named = PAGE_SOURCE.replace("READ", "dom.writeText(\"$f_lsc_mui_monPointer$$1()\")");
    assert!(
        shipped_pointer(&page_module("pointer-string", &named)).is_none(),
        "a string carried the pointer runtime"
    );
}

/// The pointer runtime's budget, gzipped, as a page that calls `ui.onPointer`
/// ships it (`shipped_pointer`). Set with the runtime (Dec 4, 2026) at its
/// measured size plus about 10%: measured 1,710 gzipped, 5,326 bytes, with
/// moves kept per pointer and removed nodes swept by count. Pages with no
/// pointer listener pay none of it, and growth past it is a decision, as the
/// membrane's is. Raised to 2,100 on Dec 7, 2026 for `consume_context_menu`
/// (the `contextmenu` listener and its right-press note; PR 40041): about 1,930
/// gzipped after, 1,710 before, at measured plus about 10%. A budget
/// decision for the language's owner, who is asked in the PR.
const POINTER_BUDGET_GZIPPED: usize = 2_100;

#[test]
fn the_pointer_runtime_stays_within_its_budget() {
    let module = pointer_page_with_driver("pointer-shipped", true, "");
    let pointer = shipped_pointer(&module).expect("the page's pointer runtime");
    let Some(gz) = gzipped(pointer.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the pointer runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the pointer runtime as a page ships it: {} bytes, {gz} gzipped (budget {POINTER_BUDGET_GZIPPED})",
        pointer.len()
    );
    assert!(
        gz <= POINTER_BUDGET_GZIPPED,
        "the pointer runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {POINTER_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The exit runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`, and reaches the page only through the membrane's
/// captured copies.
#[test]
fn the_exit_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-exit.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-exit.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-exit.js names location");
    for method in [
        ".getAnimations(",
        ".setAttribute(",
        ".removeAttribute(",
        ".hasAttribute(",
        ".hidePopover(",
        ".getComputedTiming(",
        ".addEventListener(",
        "requestAnimationFrame(",
        "matchMedia(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-exit.js calls {method} directly");
    }
}

/// A page build carries the exit runtime (compiler/lsc/carried/jsgen-runtime-exit.js)
/// only when the page's code calls `ui.exitMotion` or `ui.onExited`
/// (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"exit"`): a page without either has none of
/// its code and a null `$xRun`, so its layers hide as they close.
#[test]
fn only_a_page_that_calls_exit_motion_carries_the_exit_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-exit.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() >= 4, "the exit runtime declares only {declared:?}");
    let plain = page_with_driver("exit-none", true, "");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no exit kept the exit runtime's {held:?}");
    assert!(plain.contains("\nlet $xRun = null;\n"), "a page with no exit lost the membrane's `$xRun`");
    let by_call = drag_page_with_driver("exit-call", true, "");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page that calls ui.exitMotion dropped the exit runtime's {dropped:?}");
    assert!(by_call.contains("\n$xRun = $xStart;\n"), "a page that calls ui.exitMotion sets no `$xRun`");
}

/// A lazy runtime's code as a page ships it: from the first declaration in
/// `source` to the end of its last statement, `last` (one line, or the head of
/// a record that ends at the next `};` line), in `module`, or `None` where the
/// page carries none of it.
fn shipped_runtime(module: &str, source: &str, name: &str, last: &str) -> Option<String> {
    let first = source
        .lines()
        .find(|line| declared_on(line).is_some())
        .unwrap_or_else(|| panic!("a {name} declaration"));
    assert!(
        !first.contains("//"),
        "the {name} runtime's first declaration has a comment on its line: {first:?}"
    );
    let start = module.find(&format!("\n{first}\n"))? + 1;
    let end = module[start..]
        .find(&format!("\n{last}"))
        .unwrap_or_else(|| panic!("the {name} runtime's last statement"))
        + start
        + 1;
    let close = if last.ends_with('{') {
        module[end..].find("\n};\n").unwrap_or_else(|| panic!("the end of the {name} runtime's record"))
            + end
            + 4
    } else {
        end + last.len() + 1
    };
    Some(module[start..close].to_string())
}

/// The exit runtime's budget, gzipped, as a page that calls `ui.exitMotion`
/// ships it (`shipped_runtime`, on the drag page, which carries it). Set with
/// its move out of the membrane (Dec 4, 2026) at its measured size plus about
/// 10% (measured 1,401 gzipped, 4,262 bytes); pages with no exit pay none of it, and growth
/// past it is a decision, as the membrane's is.
const EXIT_BUDGET_GZIPPED: usize = 1_550;

#[test]
fn the_exit_runtime_stays_within_its_budget() {
    let module = drag_page_with_driver("exit-shipped", true, "");
    let exit = shipped_runtime(
        &module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-exit.js"),
        "exit",
        "$xRun = $xStart;",
    )
    .expect("the page's exit runtime");
    let Some(gz) = gzipped(exit.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the exit runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the exit runtime as a page ships it: {} bytes, {gz} gzipped (budget {EXIT_BUDGET_GZIPPED})",
        exit.len()
    );
    assert!(
        gz <= EXIT_BUDGET_GZIPPED,
        "the exit runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {EXIT_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The exit runtime (`compiler/lsc/carried/jsgen-runtime-exit.js`) under a
/// controlled clock and mocked animations:
/// (a) when wall clock (`$pageNowMs`) reaches `t0 + 300.2 ms` while a 300 ms
///     running animation still has `localTime = 299.905 ms` (`endTime = 300`),
///     it does not hide early, and hides on the next frame once `$xLeft(n)`
///     reaches 0;
/// (b) a paused or stalled animation (400 ms remaining that never advances)
///     hides at the 1 s safety cap (`$pageNowMs() >= t0 + 1000`);
/// (c) reopening mid-exit (`$mUnhold` / `$xOpen`) cancels the exit without
///     hiding or enqueueing `lsc-exit`.
#[test]
fn the_exit_runtime_waits_for_animation_end_up_to_one_second() {
    let dir = scratch("exit-clock-race");
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-exit.js");
    let harness = format!(
        r#"let nowMs = 1000;
function $pageNowMs() {{ return nowMs; }}
const $apply = (fn, self, args) => fn.apply(self, args);
const $mGlobal = {{}};
const protos = {{
  Animation: {{ get effect() {{ return this._effect; }} }},
  AnimationEffect: {{ getComputedTiming() {{ return this._timing(); }} }},
}};
function $mProto(name) {{ return protos[name]; }}
function $mGetter(proto, prop) {{ return Object.getOwnPropertyDescriptor(proto, prop).get; }}
function $mMethod(proto, prop) {{ return proto[prop]; }}
const $mPlayState = function () {{ return this._playState; }};
const $mGetAnimations = function () {{ return this._animations; }};
const $mMatchMedia = null;
const $mMediaMatches = undefined;
const frames = [];
const $mFrame = function (cb) {{ frames.push(cb); }};
const $domSetAttribute = function (k, v) {{ this.attrs.set(k, v); }};
const $mRemoveAttr = function (k) {{ this.attrs.delete(k); }};
const $mHasAttr = function (k) {{ return this.attrs.has(k); }};
const $mHidePopover = function () {{ this.popoverOpen = false; }};
const held = [];
const unheld = [];
const enqueued = [];
const consoleLines = [];
let $mHold = function (info) {{ held.push(info.id); }};
let $mUnhold = function (info) {{ unheld.push(info.id); }};
let $mShownOpen = function (info) {{ return info.shownOpen; }};
let $mEventProblem = function () {{ return "unknown"; }};
let $xRun = null;
let $domState = 1;
let $mHead = 0;
let $mTail = 0;
function $mEnqueue(type, info) {{ enqueued.push({{ type, id: info.id }}); }}
function $mListens(info, name) {{ return info.listens.includes(name); }}
function $mNative(info) {{ return info.native; }}
function $mPopoverOpen(info) {{ return info.node.popoverOpen; }}
function $domConsoleLine(line) {{ consoleLines.push(line); }}
function $errorText(e) {{ return String(e); }}

{source}

function assert(cond, msg) {{
  if (!cond) throw new Error("FAIL: " + msg);
}}
function reset() {{
  held.length = 0;
  unheld.length = 0;
  enqueued.length = 0;
  frames.length = 0;
  consoleLines.length = 0;
  $domState = 1;
  $mHead = 0;
  $mTail = 0;
}}
function makeInfo(id, animations) {{
  return {{
    id,
    dead: false,
    native: false,
    shownOpen: true,
    listens: ["lsc-exit"],
    node: {{ attrs: new Map(), popoverOpen: false, _animations: animations }},
    layer: {{ kind: "dialog", owned: true, open: true, seq: 1, exit: undefined }},
  }};
}}
function flushFrame() {{
  assert(frames.length > 0, "expected a queued frame callback");
  const cb = frames.shift();
  cb();
}}

// (a) Wall clock reaches t0 + 300.2 ms while 300 ms animation has 0.095 ms left.
reset();
nowMs = 1000;
let localA = 0;
const animA = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: localA }}) }},
}};
const infoA = makeInfo("a", [animA]);
$mUnhold(infoA);
assert(infoA.layer.exit === 0, "a: open arms exit");
assert(infoA.node.attrs.get("data-state") === "open", "a: open sets data-state=open");

infoA.layer.open = false;
$mHold(infoA);
assert(held.length === 0, "a: close does not hide immediately while animation runs");
assert(enqueued.length === 0, "a: close does not enqueue lsc-exit immediately");
assert(infoA.node.attrs.has("inert"), "a: close marks layer inert");
assert(infoA.node.attrs.get("data-state") === "closed", "a: close sets data-state=closed");
assert(frames.length === 1, "a: close schedules tick");

nowMs = 1300.2;
localA = 299.905;
flushFrame();
assert(
  held.length === 0,
  "a: must not hide early at t0+300.2ms while animation still has localTime=299.905ms < endTime=300ms"
);
assert(enqueued.length === 0, "a: must not enqueue lsc-exit early");
assert(infoA.node.attrs.has("inert"), "a: remains inert while animation finishes");
assert(frames.length === 1, "a: reschedules next frame while animation has remaining time");

nowMs = 1316.7;
localA = 300;
flushFrame();
assert(held.length === 1 && held[0] === "a", "a: hides once animation reaches endTime");
assert(
  enqueued.length === 1 && enqueued[0].type === "lsc-exit" && enqueued[0].id === "a",
  "a: enqueues lsc-exit once hidden"
);
assert(!infoA.node.attrs.has("inert"), "a: removes inert on hide");
assert(infoA.layer.exit === undefined, "a: clears exit state on hide");
assert(frames.length === 0, "a: schedules no further ticks after hide");

// (b) Paused/stalled 400 ms animation hides at the 1 s safety cap.
reset();
nowMs = 5000;
const animB = {{
  _playState: "paused",
  _effect: {{ _timing: () => ({{ endTime: 400, localTime: 0 }}) }},
}};
const infoB = makeInfo("b", [animB]);
$mUnhold(infoB);
infoB.layer.open = false;
$mHold(infoB);
assert(held.length === 0 && frames.length === 1, "b: stalled animation starts exit");

nowMs = 5450;
flushFrame();
assert(held.length === 0 && frames.length === 1, "b: does not clamp cap to initial 400ms");

nowMs = 5999.9;
flushFrame();
assert(held.length === 0 && frames.length === 1, "b: still waiting just before 1s cap");

nowMs = 6000;
flushFrame();
assert(held.length === 1 && held[0] === "b", "b: hides at 1s safety cap");
assert(
  enqueued.length === 1 && enqueued[0].type === "lsc-exit" && enqueued[0].id === "b",
  "b: enqueues lsc-exit at 1s safety cap"
);
assert(!infoB.node.attrs.has("inert"), "b: removes inert at 1s safety cap");
assert(frames.length === 0, "b: stops ticking after 1s safety cap");

// (c) Reopening mid-exit cancels the exit without hiding or enqueueing lsc-exit.
reset();
nowMs = 9000;
let localC = 0;
const animC = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: localC }}) }},
}};
const infoC = makeInfo("c", [animC]);
$mUnhold(infoC);
infoC.layer.open = false;
$mHold(infoC);
assert(held.length === 0 && frames.length === 1, "c: starts exit");

nowMs = 9100;
localC = 100;
flushFrame();
assert(held.length === 0 && frames.length === 1, "c: still exiting mid-animation");

infoC.layer.open = true;
infoC.layer.seq += 1;
$mUnhold(infoC);
assert(held.length === 0, "c: reopen does not hide");
assert(enqueued.length === 0, "c: reopen enqueues no lsc-exit");
assert(!infoC.node.attrs.has("inert"), "c: reopen removes inert");
assert(infoC.node.attrs.get("data-state") === "open", "c: reopen restores data-state=open");
assert(infoC.layer.exit === 0, "c: reopen rearms exit");

// Stale frame callback queued before reopen is ignored even past 1 s.
nowMs = 10500;
localC = 300;
flushFrame();
assert(held.length === 0, "c: stale tick after reopen does not hide");
assert(enqueued.length === 0, "c: stale tick after reopen enqueues no lsc-exit");
assert(frames.length === 0, "c: stale tick schedules no further frames");

// (d) Native popover light-dismissed mid-exit with a queued click that reopens it:
// $xLater waits while $mHead < at even if another rAF fires before the app drains $mQueue.
reset();
nowMs = 12000;
const animD = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: 50 }}) }},
}};
const infoD = makeInfo("d", [animD]);
infoD.native = true;
infoD.layer.kind = "popover";
infoD.node.popoverOpen = true;
$mUnhold(infoD);
infoD.layer.open = false;
$mHold(infoD);
assert(held.length === 0 && frames.length === 1, "d: native popover starts exit");

// pointerup light-dismisses the popover and click enqueues a record ($mTail advances).
infoD.node.popoverOpen = false;
$mTail += 1;
nowMs = 12050;
flushFrame();
assert(held.length === 1 && held[0] === "d", "d: light-dismiss ends exit and holds popover");
assert(enqueued.length === 0 && frames.length === 1, "d: defers lsc-exit to $xLater");

// Under CPU contention, a second rAF runs before the app's wake drains $mQueue.
nowMs = 12066;
flushFrame();
assert(enqueued.length === 0, "d: must not enqueue lsc-exit while queued click is unread ($mHead < at)");
assert(frames.length === 1, "d: reschedules $xLater until queued click is taken");

// App drains the click and reopens the popover.
$mHead = $mTail;
infoD.layer.open = true;
infoD.layer.seq += 1;
infoD.node.popoverOpen = true;
$mUnhold(infoD);
nowMs = 12082;
flushFrame();
assert(enqueued.length === 0, "d: sends no lsc-exit after queued click reopens popover");
assert(frames.length === 0, "d: stops waiting once reopened");

// (e) Native popover light-dismissed with a queued click that does NOT reopen it:
// once the app drains $mQueue, $xLater enqueues lsc-exit.
reset();
nowMs = 15000;
const animE = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: 50 }}) }},
}};
const infoE = makeInfo("e", [animE]);
infoE.native = true;
infoE.layer.kind = "popover";
infoE.node.popoverOpen = true;
$mUnhold(infoE);
infoE.layer.open = false;
$mHold(infoE);
infoE.node.popoverOpen = false;
$mTail += 1;
flushFrame();
assert(enqueued.length === 0 && frames.length === 1, "e: defers lsc-exit");
flushFrame();
assert(enqueued.length === 0 && frames.length === 1, "e: waits while $mHead < at");
$mHead = $mTail;
flushFrame();
assert(
  enqueued.length === 1 && enqueued[0].type === "lsc-exit" && enqueued[0].id === "e",
  "e: enqueues lsc-exit once queued record is taken without reopening"
);
assert(frames.length === 0, "e: stops ticking after enqueue");

// (f) Normal animation completion while a record is queued also defers via $xLater.
reset();
nowMs = 18000;
let localF = 0;
const animF = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: localF }}) }},
}};
const infoF = makeInfo("f", [animF]);
$mUnhold(infoF);
infoF.layer.open = false;
$mHold(infoF);
$mTail += 1;
nowMs = 18310;
localF = 300;
flushFrame();
assert(held.length === 1 && held[0] === "f", "f: hides once animation completes");
assert(enqueued.length === 0 && frames.length === 1, "f: defers lsc-exit while a record is queued");
$mHead = $mTail;
infoF.layer.open = true;
infoF.layer.seq += 1;
$mUnhold(infoF);
flushFrame();
assert(enqueued.length === 0 && frames.length === 0, "f: sends no lsc-exit when queued record reopens");

// (g) Fixed `at` prevents starvation by later events queued after $xLater is armed.
reset();
nowMs = 21000;
const animG = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: 50 }}) }},
}};
const infoG = makeInfo("g", [animG]);
infoG.native = true;
infoG.layer.kind = "popover";
infoG.node.popoverOpen = true;
$mUnhold(infoG);
infoG.layer.open = false;
$mHold(infoG);
infoG.node.popoverOpen = false;
$mTail += 1;
const armedAtG = $mTail;
flushFrame();
assert(enqueued.length === 0 && frames.length === 1, "g: defers lsc-exit with fixed at");
// Another record arrives after $xLater was armed (e.g., pointermove).
$mTail += 1;
// App drains up to armedAtG, leaving the later record unread ($mHead === at < $mTail).
$mHead = armedAtG;
flushFrame();
assert(
  enqueued.length === 1 && enqueued[0].type === "lsc-exit" && enqueued[0].id === "g",
  "g: enqueues lsc-exit once records up to armed at are taken, even when later records arrive"
);
assert(frames.length === 0, "g: stops ticking after enqueue");

// (h) Failed app ($domState === 3) stops $xLater's frame loop without enqueueing.
reset();
nowMs = 24000;
const animH = {{
  _playState: "running",
  _effect: {{ _timing: () => ({{ endTime: 300, localTime: 50 }}) }},
}};
const infoH = makeInfo("h", [animH]);
infoH.native = true;
infoH.layer.kind = "popover";
infoH.node.popoverOpen = true;
$mUnhold(infoH);
infoH.layer.open = false;
$mHold(infoH);
infoH.node.popoverOpen = false;
$mTail += 1;
flushFrame();
assert(enqueued.length === 0 && frames.length === 1, "h: defers lsc-exit");
$domState = 3;
flushFrame();
assert(enqueued.length === 0, "h: sends no lsc-exit once app failed ($domState === 3)");
assert(frames.length === 0, "h: stops frame loop once app failed");

assert(consoleLines.length === 0, "no unexpected console errors: " + consoleLines.join("; "));
console.log("ok: exit runtime clock-race, 1s cap, reopen, and queued-record drain checks passed");
"#
    );
    write(&dir, "check.mjs", &harness);
    let out = Command::new("node")
        .arg(dir.join("check.mjs"))
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("running node: {e}"));
    assert!(
        out.status.success(),
        "exit runtime harness failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The paste runtime's budget, gzipped, as a page that calls
/// `ui.onPasteOnly` ships it (`shipped_runtime`, on the drag page, which
/// carries it). Set Dec 4, 2026, after its move out of the membrane, at its
/// measured size plus about 10% (measured 674 gzipped, 1,578 bytes); pages with no
/// accepting paste pay none of it, and growth past it is a decision, as the
/// membrane's is.
const PASTE_BUDGET_GZIPPED: usize = 750;

#[test]
fn the_paste_runtime_stays_within_its_budget() {
    let module = drag_page_with_driver("paste-shipped", true, "");
    let paste = shipped_runtime(
        &module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-paste.js"),
        "paste",
        "$pRun = {",
    )
    .expect("the page's paste runtime");
    let Some(gz) = gzipped(paste.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the paste runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the paste runtime as a page ships it: {} bytes, {gz} gzipped (budget {PASTE_BUDGET_GZIPPED})",
        paste.len()
    );
    assert!(
        gz <= PASTE_BUDGET_GZIPPED,
        "the paste runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {PASTE_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with a page sheet (`ui.sheet(page: true)`),
/// which its `main` never shows, so that the page carries the page
/// sheet runtime (compiler/lsc/carried/jsgen-runtime-pagesheet.js), which a
/// build carries only for a page whose code references `ui.sheet`.
const PAGE_SHEET_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.section(id: \"n\", attrs: [ui.sheet(page: true), ui.role(\"dialog\"), ui.label(\"s\"), ui.returnFocusTo(\"n\")]): .p(f'${n}')
";

/// The page sheet runtime's budget, gzipped, as a page that calls `ui.sheet`
/// ships it (`shipped_runtime`, on `PAGE_SHEET_VIEW`'s page). Set Dec 9, 2026,
/// with its move out of the membrane, at its size without comments
/// plus about 10% (2,308 gzipped by `gzip -9` of the source less its comment
/// lines; the test's own count is in its output); pages with no sheet pay none
/// of it, and growth past it is a decision, as the membrane's is. The language
/// lead approved it (Dec 9, 2026, 4:29 AM ET); the lead can reverse it.
///
/// Raised to 2,575 for a contained sheet that locks the page's scroll
/// (`ui.sheet(lock_scroll: true)`): this part now judges a `sheet` value the
/// membrane does not take itself (`$qRun.attr`: `page`, and a contained
/// sheet's `lock`) and takes or gives back a lock sheet's scroll lock in place
/// (`$qRun.sheet`), so that the membrane, which every page carries, shrinks
/// rather than grows: measured 2,572 gzipped, 8,924 bytes (run
/// 532bfb84f5343187), with the membrane at 31,639 in the same run (the same
/// lock kept in the membrane measured 31,677, past its 31,660). The language
/// lead approved 2,575 (Dec 14, 2026, 11:55 PM ET); the lead can reverse it,
/// and a change that would take this part past 2,575 asks the lead first.
const PAGE_SHEET_BUDGET_GZIPPED: usize = 2_575;

#[test]
fn the_page_sheet_runtime_stays_within_its_budget() {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    let source = PAGE_SOURCE.replace(PLAIN_VIEW, PAGE_SHEET_VIEW).replace("READ", NO_READ);
    let module = page_module("page-sheet-shipped", &source);
    let sheet = shipped_runtime(
        &module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-pagesheet.js"),
        "page sheet",
        "$qRun = {",
    )
    .expect("the page's page sheet runtime");
    let plain = page_with_driver("page-sheet-none", false, "");
    assert!(!plain.contains("\n$qRun = {"), "a page with no sheet carries the page sheet runtime");
    let Some(gz) = gzipped(sheet.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the page sheet runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the page sheet runtime as a page ships it: {} bytes, {gz} gzipped (budget {PAGE_SHEET_BUDGET_GZIPPED})",
        sheet.len()
    );
    assert!(
        gz <= PAGE_SHEET_BUDGET_GZIPPED,
        "the page sheet runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {PAGE_SHEET_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with a mounted file input (`ui.fileInput(on_files:)`),
/// which its `main` never shows, so that the page carries the files runtime
/// (compiler/lsc/carried/jsgen-runtime-files.js), which a build carries only
/// for a page whose code references `ui.onFiles`.
const FILES_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .fileInput(on_files: 6, label: \"Photos\")
    .p(f'${n}')
";

/// `page_with_driver`'s page, its view a mounted file input (`FILES_VIEW`).
fn files_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, FILES_VIEW).replace("READ", READ))
}

/// The files runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_files(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-files.js"),
        "files",
        "$fRun = {",
    )
}

/// The files runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`, and reaches the page only through the membrane's
/// captured copies, since a page's script may replace prototype methods. It
/// never reads an input's `value` (its fakepath names a file), nor makes an
/// object URL or reads a file's bytes.
#[test]
fn the_files_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-files.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-files.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-files.js names location");
    for method in [
        ".addEventListener(",
        ".getAttribute(",
        ".split(",
        ".slice(",
        ".startsWith(",
        ".indexOf(",
        ".toLowerCase(",
        ".charCodeAt(",
        ".push(",
        ".item(",
        ".add(",
        ".append(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-files.js calls {method} directly");
    }
    for read in
        ["createObjectURL", "FileReader", ".text(", ".arrayBuffer(", ".stream(", "\"value\"", "$mInValue"]
    {
        assert!(!source.contains(read), "jsgen-runtime-files.js reads {read}");
    }
}

/// A page build carries the files runtime only when the page's code
/// references `ui.onFiles` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"files"`): a page
/// without it ships none of its code and keeps the membrane's `$fRun`, null,
/// so an input of type file and a files listener are refused there.
#[test]
fn only_a_page_that_calls_on_files_carries_the_files_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-files.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 10, "the files runtime declares only {declared:?}");
    let plain = page_with_driver("files-none", true, "");
    assert!(shipped_files(&plain).is_none(), "a page with no file input carries the files runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no file input kept the files runtime's {held:?}");
    assert!(plain.contains("\nlet $fRun = null;\n"), "a page with no file input lost the membrane's `$fRun`");
    let by_call = files_page("files-call");
    assert!(shipped_files(&by_call).is_some(), "a page with a mounted file input carries no files runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with a mounted file input dropped the files runtime's {dropped:?}");
    assert!(by_call.contains("\n$fRun = {"), "a page with a mounted file input sets no `$fRun`");
}

/// The files runtime's budget, gzipped, as a page with a mounted file input
/// ships it (`shipped_files`). Set with the runtime (Dec 6, 2026) at its
/// measured size plus about 10% (measured 3,391 gzipped, 11,224 bytes); pages
/// with no mounted file input pay none of it, and growth past it is a
/// decision, as the membrane's is.
const FILES_BUDGET_GZIPPED: usize = 3_750;

#[test]
fn the_files_runtime_stays_within_its_budget() {
    let module = files_page("files-shipped");
    let files = shipped_files(&module).expect("the page's files runtime");
    let Some(gz) = gzipped(files.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the files runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the files runtime as a page ships it: {} bytes, {gz} gzipped (budget {FILES_BUDGET_GZIPPED})",
        files.len()
    );
    assert!(
        gz <= FILES_BUDGET_GZIPPED,
        "the files runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {FILES_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with an SVG path whose `d` is set by `ui.svgAttr`,
/// which its `main` never shows, so that the page carries the geometry runtime
/// (compiler/lsc/carried/jsgen-runtime-geometry.js), which a build carries only
/// for a page whose code references `ui.svgAttr`.
const GEOMETRY_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .svg(attrs: [ui.svgAttr(\"viewBox\", \"0 0 8 8\")]):
      .path(attrs: [ui.svgAttr(\"d\", \"M0 0L8 8\")])
    .p(f'${n}')
";

/// `page_with_driver`'s page, its view an SVG path (`GEOMETRY_VIEW`).
fn geometry_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, GEOMETRY_VIEW).replace("READ", READ))
}

/// The geometry runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_geometry(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-geometry.js"),
        "geometry",
        "$kRun = $kAttrProblem;",
    )
}

/// The geometry runtime is the membrane's code, under its sink rules: it names
/// no sink and no `location`, and no built-in method directly.
#[test]
fn the_geometry_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-geometry.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-geometry.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-geometry.js names location");
    for method in [".charCodeAt(", ".slice(", ".split(", ".indexOf(", ".startsWith(", ".push("] {
        assert!(!source.contains(method), "jsgen-runtime-geometry.js calls {method} directly");
    }
}

/// A page build carries the geometry runtime only when the page's code
/// references `ui.svgAttr` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"geometry"`): a page
/// without it ships none of its code and keeps the membrane's `$kRun`, `$mValueProblem`,
/// so a path's `d` and a polygon's `points` are held to 1024 bytes there.
#[test]
fn only_a_page_that_calls_svg_attr_carries_the_geometry_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-geometry.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() >= 2, "the geometry runtime declares only {declared:?}");
    let plain = page_with_driver("geometry-none", true, "");
    assert!(shipped_geometry(&plain).is_none(), "a page with no SVG attribute carries the geometry runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no SVG attribute kept the geometry runtime's {held:?}");
    assert!(
        plain.contains("\nlet $kRun = $mValueProblem;\n"),
        "a page with no SVG attribute lost the membrane's `$kRun`"
    );
    let by_call = geometry_page("geometry-call");
    assert!(shipped_geometry(&by_call).is_some(), "a page with an SVG path carries no geometry runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with an SVG path dropped the geometry runtime's {dropped:?}");
    assert!(by_call.contains("\n$kRun = $kAttrProblem;"), "a page with an SVG path sets no `$kRun`");
}

/// The geometry runtime's budget, gzipped, as a page with an SVG path ships it
/// (`shipped_geometry`). Set with the runtime (Dec 7, 2026) at 470, about 10%
/// over its measured size (426 gzipped, 742 bytes, on a build host); pages with no
/// `ui.svgAttr` pay none of it, and growth past it is a decision, as the
/// membrane's is.
const GEOMETRY_BUDGET_GZIPPED: usize = 470;

#[test]
fn the_geometry_runtime_stays_within_its_budget() {
    let module = geometry_page("geometry-shipped");
    let geometry = shipped_geometry(&module).expect("the page's geometry runtime");
    let Some(gz) = gzipped(geometry.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the geometry runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the geometry runtime as a page ships it: {} bytes, {gz} gzipped (budget {GEOMETRY_BUDGET_GZIPPED})",
        geometry.len()
    );
    assert!(
        gz <= GEOMETRY_BUDGET_GZIPPED,
        "the geometry runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {GEOMETRY_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with an element that asks to be observed once painted
/// (`on_painted:`), which its `main` never shows, so that the page carries the
/// paint runtime (compiler/lsc/carried/jsgen-runtime-painted.js), which a build
/// carries only for a page whose code references `ui.onPainted`.
const PAINTED_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", on_painted: ui.painted(\"scene\", 9)): .p(f'${n}')
";

/// `page_with_driver`'s page, its view an observed element (`PAINTED_VIEW`).
fn painted_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, PAINTED_VIEW).replace("READ", READ))
}

/// The paint runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_painted(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-painted.js"),
        "painted",
        "$mForget = function (node) {",
    )
}

/// The paint runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`, and reaches the page only through the membrane's
/// captured copies.
#[test]
fn the_paint_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-painted.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-painted.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-painted.js names location");
    for method in [".push(", ".indexOf(", ".splice(", "requestAnimationFrame(", "cancelAnimationFrame("] {
        assert!(!source.contains(method), "jsgen-runtime-painted.js calls {method} directly");
    }
}

/// A page build carries the paint runtime only when the page's code references
/// `ui.onPainted` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"painted"`): a page without it
/// ships none of its code, so an `lsc-painted` listener is refused there.
#[test]
fn only_a_page_that_calls_on_painted_carries_the_paint_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-painted.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 5, "the paint runtime declares only {declared:?}");
    let plain = page_with_driver("painted-none", true, "");
    assert!(shipped_painted(&plain).is_none(), "a page with no on_painted carries the paint runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no on_painted kept the paint runtime's {held:?}");
    let by_call = painted_page("painted-call");
    assert!(shipped_painted(&by_call).is_some(), "a page with on_painted carries no paint runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with on_painted dropped the paint runtime's {dropped:?}");
}

/// The paint runtime's budget, gzipped, as a page with an `on_painted:` ships
/// it (`shipped_painted`). Set with the runtime (Dec 7, 2026) at its measured size plus about 10% (measured 952 gzipped, 2,693 bytes); pages with no `on_painted:` pay
/// none of it, and growth past it is a decision, as the membrane's is.
const PAINTED_BUDGET_GZIPPED: usize = 1_050;

#[test]
fn the_paint_runtime_stays_within_its_budget() {
    let module = painted_page("painted-shipped");
    let runtime = shipped_painted(&module).expect("the page's paint runtime");
    let Some(gz) = gzipped(runtime.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the paint runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the paint runtime as a page ships it: {} bytes, {gz} gzipped (budget {PAINTED_BUDGET_GZIPPED})",
        runtime.len()
    );
    assert!(
        gz <= PAINTED_BUDGET_GZIPPED,
        "the paint runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {PAINTED_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with an element that observes its border-box size
/// (`ui.onBoxSize`), which its `main` never shows, so that the page carries
/// the boxsize runtime (compiler/lsc/carried/jsgen-runtime-boxsize.js), which
/// a build carries only for a page whose code references `ui.onBoxSize`.
const BOXSIZE_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.onBoxSize(9)]): .p(f'${n}')
";

/// `page_with_driver`'s page, its view an element with `ui.onBoxSize`.
fn boxsize_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, BOXSIZE_VIEW).replace("READ", READ))
}

/// The boxsize runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_boxsize(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-boxsize.js"),
        "boxsize",
        "$mForget = function (node) {",
    )
}

/// The boxsize runtime is the membrane's code, under its sink rules: it names
/// no sink and no `location`, and reaches the page only through the membrane's
/// captured copies.
#[test]
fn the_boxsize_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-boxsize.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-boxsize.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-boxsize.js names location");
    for method in [
        ".push(",
        ".observe(",
        ".unobserve(",
        ".disconnect(",
        ".getBoundingClientRect(",
        "getComputedStyle(",
        ".forEach(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-boxsize.js calls {method} directly");
    }
}

/// A page build carries the boxsize runtime only when the page's code
/// references `ui.onBoxSize` (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"boxsize"`): a
/// page without it ships none of its code, so an `lsc-boxsize` listener is
/// refused there.
#[test]
fn only_a_page_that_calls_on_box_size_carries_the_boxsize_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-boxsize.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 10, "the boxsize runtime declares only {declared:?}");
    let plain = page_with_driver("boxsize-none", true, "");
    assert!(shipped_boxsize(&plain).is_none(), "a page with no onBoxSize carries the boxsize runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no onBoxSize kept the boxsize runtime's {held:?}");
    let by_call = boxsize_page("boxsize-call");
    assert!(shipped_boxsize(&by_call).is_some(), "a page with onBoxSize carries no boxsize runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with onBoxSize dropped the boxsize runtime's {dropped:?}");
}

/// The boxsize runtime's budget, gzipped, as a page with `ui.onBoxSize` ships
/// it (`shipped_boxsize`). Set with the runtime (Dec 17, 2026) at its measured
/// size plus about 10% (measured 2,021 gzipped, 6,762 bytes); pages without
/// `ui.onBoxSize` pay none of it, and growth past it is a decision, as the
/// membrane's is.
const BOXSIZE_BUDGET_GZIPPED: usize = 2_250;

#[test]
fn the_boxsize_runtime_stays_within_its_budget() {
    let module = boxsize_page("boxsize-shipped");
    let runtime = shipped_boxsize(&module).expect("the page's boxsize runtime");
    let Some(gz) = gzipped(runtime.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the boxsize runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the boxsize runtime as a page ships it: {} bytes, {gz} gzipped (budget {BOXSIZE_BUDGET_GZIPPED})",
        runtime.len()
    );
    assert!(
        gz <= BOXSIZE_BUDGET_GZIPPED,
        "the boxsize runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {BOXSIZE_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// `PAGE_SOURCE`'s view with a container that asks for its first field
/// (`ui.focusFirstField`), so that the page carries the first-field runtime
/// (compiler/lsc/carried/jsgen-runtime-firstfield.js), which a build carries
/// only for a page whose code references `ui.focusFirstField` or
/// `ui.focusFirstFieldIn`.
const FIRSTFIELD_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", attrs: [ui.focusFirstField(n > 0)]): .p(f'${n}')
";

/// The same, by the effect alone: `main` reaches `ui.focusFirstFieldIn`
/// through the view, and no node asks for a first field.
const FIRSTFIELD_EFFECT_VIEW: &str = "fn asked() -> ui.Effect<int>:
  ui.focusFirstFieldIn(\"editor\")

fn view(n: int) -> ui.Node<int>:
  ui.p(f'${n} ${asked().path}', id: \"n\")
";

/// `page_with_driver`'s page, its view `view`.
fn firstfield_page(name: &str, view: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, view).replace("READ", READ))
}

/// The first-field runtime's code as a page ships it, or `None` where the
/// page carries none of it.
fn shipped_firstfield(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-firstfield.js"),
        "firstfield",
        "$pageReset = function () {",
    )
}

/// The first-field runtime is the membrane's code, under its sink rules: it
/// names no sink and no `location`, and reaches the page only through the
/// membrane's captured copies.
#[test]
fn the_firstfield_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-firstfield.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-firstfield.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-firstfield.js names location");
    for method in [
        ".push(",
        ".slice(",
        ".focus(",
        ".querySelector",
        ".contains(",
        ".matches(",
        ".closest(",
        "getElementById(",
        "getComputedStyle(",
    ] {
        assert!(!source.contains(method), "jsgen-runtime-firstfield.js calls {method} directly");
    }
}

/// A page build carries the first-field runtime only when the page's code
/// references `ui.focusFirstField` or `ui.focusFirstFieldIn`
/// (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"firstfield"`): a
/// page with neither ships none of its code, so an `lsc-firstfield` listener
/// is refused there; a page with either ships all of it.
#[test]
fn only_a_page_that_asks_for_a_first_field_carries_the_firstfield_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-firstfield.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 5, "the first-field runtime declares only {declared:?}");
    let plain = page_with_driver("firstfield-none", true, "");
    assert!(
        shipped_firstfield(&plain).is_none(),
        "a page with neither function carries the first-field runtime"
    );
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with neither function kept the first-field runtime's {held:?}");
    for (name, view) in [("firstfield-node", FIRSTFIELD_VIEW), ("firstfield-effect", FIRSTFIELD_EFFECT_VIEW)]
    {
        let by_call = firstfield_page(name, view);
        assert!(shipped_firstfield(&by_call).is_some(), "{name}: the page carries no first-field runtime");
        let kept = kept_declarations(&by_call);
        let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
        assert!(dropped.is_empty(), "{name}: the page dropped the first-field runtime's {dropped:?}");
    }
}

/// The first-field runtime's budget, gzipped, as a page with
/// `ui.focusFirstField` ships it (`shipped_firstfield`). Set with the runtime
/// (Dec 19, 2026) at its measured size plus about 10% (measured 799 gzipped,
/// 1,824 bytes, on a build host); pages with neither function pay none of it,
/// and growth past it is a decision, as the membrane's is. The membrane's own
/// budget is unchanged by it (131,730 bytes, 33,311 gzipped, before and after).
const FIRSTFIELD_BUDGET_GZIPPED: usize = 880;

#[test]
fn the_firstfield_runtime_stays_within_its_budget() {
    let module = firstfield_page("firstfield-shipped", FIRSTFIELD_VIEW);
    let runtime = shipped_firstfield(&module).expect("the page's first-field runtime");
    let Some(gz) = gzipped(runtime.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the first-field runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the first-field runtime as a page ships it: {} bytes, {gz} gzipped (budget {FIRSTFIELD_BUDGET_GZIPPED})",
        runtime.len()
    );
    assert!(
        gz <= FIRSTFIELD_BUDGET_GZIPPED,
        "the first-field runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {FIRSTFIELD_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The boxsize runtime (`compiler/lsc/carried/jsgen-runtime-boxsize.js`) under
/// mocked ResizeObserver:
/// (a) cancels an already-enqueued `lsc-boxsize` event in `$mQueue` on
///     `unlisten`, deduplicates unchanged values, ignores stale callbacks after
///     `unlisten`, and disconnects when the last observer stops;
/// (b) swaps inline/block for `writing-mode: vertical-rl`, maps empty
///     `borderBoxSize` to `0 0`, falls back to `getBoundingClientRect` for
///     fragmented boxes, cancels queued events and unobserves on `$mForget`
///     (element removal), and ignores stale callbacks after `$mForget`;
/// (c) disconnects on island shutdown (`$islandOnEnd`);
/// (d) logs once and does not throw when `ResizeObserver` is absent.
#[test]
fn the_boxsize_runtime_cancels_queued_events_and_handles_edge_cases() {
    let dir = scratch("boxsize-unit");
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-boxsize.js");
    let harness = format!(
        r#"const $apply = (fn, self, args) => fn.apply(self, args);
const $String = String;
const $isArray = Array.isArray;
const $mapForEachFn = Map.prototype.forEach;
const $mGlobal = globalThis;
const $mMap = () => new Map();
const $mGet = (m, k) => m.get(k);
const $mPut = (m, k, v) => m.set(k, v);
const $mDrop = (m, k) => m.delete(k);
const $mList = () => ({{ __proto__: null, m: new Map(), n: 0 }});
const $mAdd = (l, x) => {{ l.m.set(l.n, x); l.n++; }};
const $mStarts = (s, p) => s.startsWith(p);

let roInstances = [];
class FakeRO {{
  constructor(cb) {{
    this.cb = cb;
    this.observed = [];
    this.unobserved = [];
    this.disconnected = 0;
    roInstances.push(this);
  }}
  observe(node, opts) {{ this.observed.push({{ node, opts }}); }}
  unobserve(node) {{ this.unobserved.push(node); }}
  disconnect() {{ this.disconnected++; }}
}}
class FakeEntry {{
  constructor(target, borderBoxSize) {{ this._target = target; this._borderBoxSize = borderBoxSize; }}
  get target() {{ return this._target; }}
  get borderBoxSize() {{ return this._borderBoxSize; }}
}}
class FakeSize {{
  constructor(i, b) {{ this._i = i; this._b = b; }}
  get inlineSize() {{ return this._i; }}
  get blockSize() {{ return this._b; }}
}}
globalThis.ResizeObserver = FakeRO;
const protos = {{
  ResizeObserver: FakeRO.prototype,
  ResizeObserverEntry: FakeEntry.prototype,
  ResizeObserverSize: FakeSize.prototype,
}};
function $mProto(name) {{ return protos[name]; }}
function $mMethod(p, name) {{ return p ? p[name] : null; }}
function $mGetter(p, name) {{
  if (!p) return null;
  const d = Object.getOwnPropertyDescriptor(p, name);
  return d ? d.get : null;
}}
const $mRect = function () {{ return this._rect; }};
const $mRectLeft = function () {{ return this.left; }};
const $mRectRight = function () {{ return this.right; }};
const $mRectTop = function () {{ return this.top; }};
const $mRectBottom = function () {{ return this.bottom; }};
const $mComputed = function (node) {{ return {{ _wm: node._wm || "horizontal-tb" }}; }};
const $mGetProp = function (prop) {{ return prop === "writing-mode" ? this._wm : ""; }};

const $mById = new Map();
const $mNodeMap = new Map();
const $mQueue = new Map();
let $mHead = 0;
let $mTail = 0;
const consoleLines = [];
const endHooks = [];
function $islandOnEnd(fn) {{ endHooks.push(fn); }}
function $domConsoleLine(line) {{ consoleLines.push(line); }}
function $errorText(e) {{ return String(e); }}
function $mInfo(node) {{ return $mNodeMap.get(node) || null; }}
function $mListens(info, type) {{ return info.listens.has(type); }}
function $mEnqueue(type, info, value) {{
  $mQueue.set($mTail, {{ type, info, value }});
  $mTail++;
}}
let $mEventProblem = function () {{ return "unknown"; }};
let $mApply = function (o) {{
  const info = $mById.get(o.id);
  if (!info) return;
  if (o.op === "listen") info.listens.add(o.name);
  if (o.op === "unlisten") info.listens.delete(o.name);
}};
let $mPatchList = function (patches) {{
  for (const p of patches) $mApply(p);
  return true;
}};
let $mForget = function (node) {{
  const info = $mNodeMap.get(node);
  if (info) info.dead = true;
}};

{source}

function assert(cond, msg) {{ if (!cond) throw new Error("FAIL: " + msg); }}
function makeNode(id, wm = "horizontal-tb", rect = {{ left: 0, right: 0, top: 0, bottom: 0 }}) {{
  const node = {{ _wm: wm, _rect: rect }};
  const info = {{ id, node, dead: false, listens: new Set() }};
  $mById.set(id, info);
  $mNodeMap.set(node, info);
  return info;
}}

assert($mEventProblem("div", "lsc-boxsize", "") === "", "empty value accepted");
assert($mEventProblem("div", "lsc-boxsize", "x").includes("takes no value"), "non-empty refused");

// (a) Queue cancellation on unlisten + disconnect when last observer stops.
const a = makeNode(1);
$mPatchList([{{ op: "listen", id: 1, name: "lsc-boxsize", value: "" }}]);
assert(roInstances.length === 1, "one shared RO created");
assert(roInstances[0].observed.length === 1 && roInstances[0].observed[0].opts.box === "border-box", "observed border-box");
roInstances[0].cb([new FakeEntry(a.node, [new FakeSize(120.5, 44.25)])]);
assert($mTail === 1 && $mQueue.get(0).value === "120.5 44.25" && !$mQueue.get(0).info.dead, "initial size enqueued");
// Deduplication: same size enqueues nothing.
roInstances[0].cb([new FakeEntry(a.node, [new FakeSize(120.5, 44.25)])]);
assert($mTail === 1, "unchanged size deduplicated");
// Unlisten while event 0 is still sitting in $mQueue.
$mPatchList([{{ op: "unlisten", id: 1, name: "lsc-boxsize", value: "" }}]);
assert($mQueue.get(0).info.dead === true, "queued event invalidated on unlisten");
assert(roInstances[0].disconnected === 1, "RO disconnected when last target stopped");
// Stale callback after unlisten emits nothing.
roInstances[0].cb([new FakeEntry(a.node, [new FakeSize(200, 90)])]);
assert($mTail === 1, "stale callback after unlisten ignored");

// (b) Vertical writing-mode, empty borderBoxSize, fragmented fallback, and $mForget.
const v = makeNode(2, "vertical-rl", {{ left: 10, right: 95.5, top: 20, bottom: 80.25 }});
const s = makeNode(3);
$mPatchList([
  {{ op: "listen", id: 2, name: "lsc-boxsize", value: "" }},
  {{ op: "listen", id: 3, name: "lsc-boxsize", value: "" }},
]);
assert(roInstances.length === 2, "fresh RO created after prior disconnect");
const obs2 = roInstances[1];
obs2.cb([
  new FakeEntry(v.node, [new FakeSize(300, 50)]), // vertical-rl -> width=50, height=300
  new FakeEntry(s.node, []),                       // empty -> 0 0
]);
assert($mQueue.get(1).value === "50 300", "vertical-rl swapped inline/block: " + $mQueue.get(1).value);
assert($mQueue.get(2).value === "0 0", "empty borderBoxSize -> 0 0");
// Fragmented borderBoxSize (>1 box) falls back to getBoundingClientRect.
obs2.cb([new FakeEntry(v.node, [new FakeSize(10, 20), new FakeSize(30, 40)])]);
assert($mQueue.get(3).value === "85.5 60.25", "fragmented fallback to rect: " + $mQueue.get(3).value);
// Forget node 2 while event 3 is queued: unobserves node 2, keeps node 3 live.
$mForget(v.node);
assert($mQueue.get(3).info.dead === true, "queued event invalidated on forget");
assert(obs2.unobserved.length === 1 && obs2.unobserved[0] === v.node, "unobserved forgotten node");
assert(obs2.disconnected === 0, "kept observer alive for remaining sibling");
// Stale callback for forgotten node 2 emits nothing.
obs2.cb([new FakeEntry(v.node, [new FakeSize(1, 1)])]);
assert($mTail === 4, "stale callback after forget ignored");
// (c) Island shutdown disconnects remaining observer cleanly.
for (const fn of endHooks) fn();
assert(obs2.disconnected === 1, "island shutdown disconnected observer");
assert(consoleLines.length === 0, "no console errors: " + consoleLines.join("; "));
console.log("ok: boxsize runtime unit checks passed");
"#
    );
    write(&dir, "check.mjs", &harness);
    let out = Command::new("node")
        .arg(dir.join("check.mjs"))
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("running node: {e}"));
    assert!(
        out.status.success(),
        "boxsize runtime harness failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // (d) Missing ResizeObserver: logs one console line and does not throw.
    let no_api = format!(
        r#"const $apply = (fn, self, args) => fn.apply(self, args);
const $String = String;
const $isArray = Array.isArray;
const $mapForEachFn = Map.prototype.forEach;
const $mGlobal = globalThis;
const $mMap = () => new Map();
const $mGet = (m, k) => m.get(k);
const $mPut = (m, k, v) => m.set(k, v);
const $mDrop = (m, k) => m.delete(k);
const $mList = () => ({{ __proto__: null, m: new Map(), n: 0 }});
const $mAdd = (l, x) => {{ l.m.set(l.n, x); l.n++; }};
const $mStarts = (s, p) => s.startsWith(p);
delete globalThis.ResizeObserver;
function $mProto() {{ return null; }}
function $mMethod() {{ return null; }}
function $mGetter() {{ return null; }}
const $mRect = null, $mRectLeft = null, $mRectRight = null, $mRectTop = null, $mRectBottom = null;
const $mComputed = null, $mGetProp = null;
const $mById = new Map(), $mQueue = new Map();
let $mHead = 0, $mTail = 0;
const consoleLines = [];
function $islandOnEnd() {{}}
function $domConsoleLine(line) {{ consoleLines.push(line); }}
function $errorText(e) {{ return String(e); }}
function $mInfo() {{ return null; }}
function $mListens(info, type) {{ return info.listens.has(type); }}
function $mEnqueue() {{}}
let $mEventProblem = () => "unknown";
let $mApply = (o) => {{
  const info = $mById.get(o.id);
  if (info && o.op === "listen") info.listens.add(o.name);
}};
let $mPatchList = (patches) => {{ for (const p of patches) $mApply(p); return true; }};
let $mForget = () => {{}};
{source}
$mById.set(1, {{ id: 1, node: {{}}, dead: false, listens: new Set() }});
$mById.set(2, {{ id: 2, node: {{}}, dead: false, listens: new Set() }});
$mPatchList([
  {{ op: "listen", id: 1, name: "lsc-boxsize", value: "" }},
  {{ op: "listen", id: 2, name: "lsc-boxsize", value: "" }},
]);
if (consoleLines.length !== 1 || !consoleLines[0].includes("no ResizeObserver")) {{
  throw new Error("expected 1 missing-API console line, got: " + JSON.stringify(consoleLines));
}}
"#
    );
    write(&dir, "check_no_api.mjs", &no_api);
    let out2 = Command::new("node")
        .arg(dir.join("check_no_api.mjs"))
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("running node (no-api): {e}"));
    assert!(
        out2.status.success(),
        "boxsize missing-API harness failed:\n{}{}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
}

/// `PAGE_SOURCE`'s view with an image that reports its outcome
/// (`ui.img(on_load:)`), which its `main` never shows, so that the page carries
/// the image runtime (compiler/lsc/carried/jsgen-runtime-imgload.js), which a
/// build carries only for a page whose code makes a `ui.ImageLoad` (`ui.imgLoad`).
const IMGLOAD_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .img(src: \"data:image/gif;base64,R0lGODlhAQABAAAAACw=\", on_load: ui.imgLoad(7, 8), alt: \"\")
    .p(f'${n}')
";

/// `PAGE_SOURCE`'s view with an image that has no `on_load:`: a page that draws
/// pictures but never asks for their outcome.
const PLAIN_IMG_VIEW: &str = "fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\"):
    .img(src: \"data:image/gif;base64,R0lGODlhAQABAAAAACw=\", alt: \"\")
    .p(f'${n}')
";

/// `page_with_driver`'s page, its view an image with `on_load:`.
fn imgload_page(name: &str) -> String {
    assert!(PAGE_SOURCE.contains(PLAIN_VIEW), "PAGE_SOURCE's view moved");
    page_module(name, &PAGE_SOURCE.replace(PLAIN_VIEW, IMGLOAD_VIEW).replace("READ", READ))
}

/// The image runtime's code as a page ships it, or `None` where the page
/// carries none of it.
fn shipped_imgload(module: &str) -> Option<String> {
    shipped_runtime(
        module,
        include_str!("../compiler/lsc/carried/jsgen-runtime-imgload.js"),
        "imgload",
        "$mPatchList = function (patches) {",
    )
}

/// The image runtime is the membrane's code, under its sink rules: it names no
/// sink and no `location`, and reaches the page only through the membrane's
/// captured copies.
#[test]
fn the_image_runtime_names_no_sink() {
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-imgload.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc/carried/jsgen-runtime-imgload.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc/carried/jsgen-runtime-imgload.js names location");
    for method in [".addEventListener(", ".getAttribute(", ".decode(", ".then(", ".push("] {
        assert!(!source.contains(method), "jsgen-runtime-imgload.js calls {method} directly");
    }
}

/// A page build carries the image runtime only when the page's code makes a
/// `ui.ImageLoad` with `ui.imgLoad` (compiler/lsc/js.lsc's
/// `jsLazyPageRuntimes()`, part `"imgload"`): a page without it, one that draws images with no
/// `on_load:` included, ships none of its code, so an image's outcome listener
/// is an event the membrane does not deliver there.
#[test]
fn only_a_page_that_calls_on_load_carries_the_image_runtime() {
    let declared: Vec<&str> = include_str!("../compiler/lsc/carried/jsgen-runtime-imgload.js")
        .lines()
        .filter_map(declared_on)
        .collect();
    assert!(declared.len() > 5, "the image runtime declares only {declared:?}");
    let plain = page_with_driver("imgload-none", true, "");
    assert!(shipped_imgload(&plain).is_none(), "a page with no on_load carries the image runtime");
    let kept = kept_declarations(&plain);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with no on_load kept the image runtime's {held:?}");
    // A page that draws an image with no `on_load:` calls `ui.img`, whose
    // builder holds `onImageLoad`: it still carries none of the runtime.
    let img_source = PAGE_SOURCE.replace(PLAIN_VIEW, PLAIN_IMG_VIEW).replace("READ", READ);
    let bare_img = page_module("imgload-bare-img", &img_source);
    assert!(
        shipped_imgload(&bare_img).is_none(),
        "a page with an img and no on_load carries the image runtime"
    );
    let kept = kept_declarations(&bare_img);
    let held: Vec<&&str> = declared.iter().filter(|name| kept.contains(*name)).collect();
    assert!(held.is_empty(), "a page with an img and no on_load kept the image runtime's {held:?}");
    let by_call = imgload_page("imgload-call");
    assert!(shipped_imgload(&by_call).is_some(), "a page with on_load carries no image runtime");
    let kept = kept_declarations(&by_call);
    let dropped: Vec<&&str> = declared.iter().filter(|name| !kept.contains(*name)).collect();
    assert!(dropped.is_empty(), "a page with on_load dropped the image runtime's {dropped:?}");
}

/// The image runtime's budget, gzipped, as a page with an `on_load:` ships it
/// (`shipped_imgload`). Set with the runtime (Dec 6, 2026) at its measured size
/// plus about 7% over its measured size at review (1,341 gzipped, 4,342 bytes; it
/// was 1,230 and 3,751 when first measured); pages that make no
/// `on_load:` pay none of it, and growth past it is a decision, as the
/// membrane's is.
const IMGLOAD_BUDGET_GZIPPED: usize = 1_440;

#[test]
fn the_image_runtime_stays_within_its_budget() {
    let module = imgload_page("imgload-shipped");
    let runtime = shipped_imgload(&module).expect("the page's image runtime");
    let Some(gz) = gzipped(runtime.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the image runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the image runtime as a page ships it: {} bytes, {gz} gzipped (budget {IMGLOAD_BUDGET_GZIPPED})",
        runtime.len()
    );
    assert!(
        gz <= IMGLOAD_BUDGET_GZIPPED,
        "the image runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {IMGLOAD_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// The hint runtime's budget, gzipped, as a page that calls `ui.hintFor`
/// ships it (`shipped_hint`). Set with its move out of the membrane (Dec 4,
/// 2026) at its measured size plus about 10% (measured 2,959 gzipped, 12,102 bytes); pages with no hint pay none of
/// it, and growth past it is a decision, as the membrane's is. Raised to 3,450
/// for the Escape hold where nothing shows: main measured 3,234 gzipped (13,665 bytes),
/// with it 3,406 (14,393 bytes).
const HINT_BUDGET_GZIPPED: usize = 3_450;

#[test]
fn the_hint_runtime_stays_within_its_budget() {
    let module = hint_page_with_driver("hint-shipped", true, "");
    let hint = shipped_hint(&module).expect("the page's hint runtime");
    let Some(gz) = gzipped(hint.as_bytes()) else {
        eprintln!("no `gzip` on PATH: the hint runtime's budget is not measured");
        return;
    };
    eprintln!(
        "the hint runtime as a page ships it: {} bytes, {gz} gzipped (budget {HINT_BUDGET_GZIPPED})",
        hint.len()
    );
    assert!(
        gz <= HINT_BUDGET_GZIPPED,
        "the hint runtime as a page ships it is {gz} bytes gzipped, past its budget of \
         {HINT_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a decision"
    );
}

/// End-to-end Chromium verification of mounted native form POST navigation and
/// unprefixed non-radio control names:
/// 1. A mounted `ui.form(action: "/granted", post: true)` with no `on_submit:`,
///    containing `<input name="q" value="apx">`, `<input type="radio" name="scope" value="all" checked>`,
///    and `<button type="submit" name="go" value="1">`, stays DOM-isolated from
///    an outside host `<input type="radio" name="scope" checked>` while
///    performing a real browser-native HTTP POST navigation to `/granted` with
///    literal `q=apx&scope=all&go=1` in the request body (matching SSR with JS off).
/// 2. The same granted form WITH `on_submit:` runs the app's `on_submit`
///    handler, does not navigate, and sends zero POST requests to the server.
#[test]
fn a_mounted_form_posts_natively_to_a_granted_action_with_unprefixed_names() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: native form POST browser test is skipped");
        return;
    };
    let native_src = r#"import lsc/ui
import lsc/page

fn view() -> ui.Node<int>:
  ui.form(id: "search", action: "/granted", post: true):
    .input(id: "q", name: "q", value: "apx", label: "Search")
    .radio(id: "scope_all", name: "scope", value: "all", checked: true, label: "All")
    .radio(id: "scope_one", name: "scope", value: "one", checked: false, label: "One")
    .button("Go", id: "go", submit: true, name: "go", value: "1")

fn main[dom, task]():
  s: page.Screen<int> = page.screen(1)
  let mut shown: page.Shown<int> = page.render(s, page.empty(), view())
  tasks.all:
    task page.listen(s)
    while true:
      e <= page.next(s, mut shown)
      if e is null: break
"#;
    let onsubmit_src = r#"import lsc/ui
import lsc/page

fn view(done: bool) -> ui.Node<int>:
  ui.div():
    .form(id: "search", action: "/granted", post: true, on_submit: 1):
      .input(id: "q", name: "q", value: "apx", label: "Search")
      .radio(id: "scope_all", name: "scope", value: "all", checked: true, label: "All")
      .button("Go", id: "go", submit: true, name: "go", value: "1")
    .p(if done: "handled-by-app" else: "waiting", id: "status")

fn main[dom, task]():
  s: page.Screen<int> = page.screen(1)
  let mut shown: page.Shown<int> = page.render(s, page.empty(), view(false))
  tasks.all:
    task page.listen(s)
    while true:
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Event<int>:
        now shown = page.render(s, shown, view(true))
"#;
    let native_mjs = page_module("native-post-app", native_src);
    let onsubmit_mjs = page_module("onsubmit-post-app", onsubmit_src);

    let make_page = |script_src: &str, mode: &str| {
        format!(
            r#"<!doctype html>
<html>
<head><meta charset="utf-8"><title>{mode}</title></head>
<body>
<input type="radio" id="host-scope" name="scope" value="host" checked>
<div id="app"></div>
<pre id="note"></pre>
<script type="module" nonce="{NONCE}" src="{script_src}" data-lsc-root="app" data-lsc-form-posts="/granted"></script>
<script nonce="{NONCE}">
let tries = 0;
function go() {{
  const form = document.getElementById("lsc-app-search");
  const input = document.getElementById("lsc-app-q");
  const radio = document.getElementById("lsc-app-scope_all");
  const hostRadio = document.getElementById("host-scope");
  const btn = document.getElementById("lsc-app-go");
  const app = document.getElementById("app");
  if (!form || !input || !radio || !btn || !app || app.getAttribute("data-lsc-host") !== "running") {{
    if (++tries < 200) setTimeout(go, 10);
    else document.getElementById("note").textContent = "mount-timeout:" + (app ? app.getAttribute("data-lsc-host") : "no-app");
    return;
  }}
  document.getElementById("note").textContent = "host=" + app.getAttribute("data-lsc-host") + ";name=" + input.getAttribute("name") + ";radio=" + radio.getAttribute("name") + ";hostRadio=" + hostRadio.checked + ";btn=" + btn.getAttribute("name");
  if (radio.getAttribute("name") !== "lsc-app-scope" || !hostRadio.checked) return;
  form.requestSubmit(btn);
}}
setTimeout(go, 10);
</script>
</body>
</html>"#
        )
    };
    let native_html = Arc::new(make_page("/native-post.mjs", "native-post"));
    let onsubmit_html = Arc::new(make_page("/onsubmit-post.mjs", "onsubmit-post"));
    let native_js = Arc::new(native_mjs);
    let onsubmit_js = Arc::new(onsubmit_mjs);
    let done_html =
        Arc::new("<!doctype html><html><body><p id=\"posted\">navigated-post</p></body></html>".to_string());

    #[derive(Clone, Debug)]
    struct Seen {
        method: String,
        target: String,
        content_type: String,
        body: String,
    }
    let seen = Arc::new(Mutex::new(Vec::<Seen>::new()));
    let log = Arc::clone(&seen);
    let port = dom_server::listen(move |req, stream| {
        let content_type = req.header("content-type").unwrap_or_default().to_string();
        let body_text = String::from_utf8_lossy(&req.body).to_string();
        log.lock().unwrap().push(Seen {
            method: req.method.clone(),
            target: req.target.clone(),
            content_type,
            body: body_text,
        });
        let reply = match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/native-post.html") => {
                Reply::ok("text/html; charset=utf-8", native_html.as_bytes().to_vec())
            }
            ("GET", "/onsubmit-post.html") => {
                Reply::ok("text/html; charset=utf-8", onsubmit_html.as_bytes().to_vec())
            }
            ("GET", "/native-post.mjs") => {
                Reply::ok("text/javascript; charset=utf-8", native_js.as_bytes().to_vec())
            }
            ("GET", "/onsubmit-post.mjs") => {
                Reply::ok("text/javascript; charset=utf-8", onsubmit_js.as_bytes().to_vec())
            }
            ("POST", "/granted") => Reply::ok("text/html; charset=utf-8", done_html.as_bytes().to_vec()),
            _ => Reply::not_found(),
        };
        let _ = reply.write_to(stream, CSP);
    });

    // 1. Positive: mounted posting form without ui.onSubmit navigates via real HTTP POST.
    let dir = scratch("native-post-chrome");
    let out = chrome::run_url(&chrome, &dir, &format!("http://127.0.0.1:{port}/native-post.html"));
    let dom = String::from_utf8_lossy(&out.stdout).to_string();
    let reqs = seen.lock().unwrap().clone();
    let posts: Vec<&Seen> = reqs.iter().filter(|r| r.method == "POST").collect();
    assert_eq!(
        posts.len(),
        1,
        "expected exactly one POST to /granted, got {reqs:?}; dom:\n{dom}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(posts[0].target, "/granted");
    assert_eq!(posts[0].content_type, "application/x-www-form-urlencoded");
    assert_eq!(
        posts[0].body, "q=apx&scope=all&go=1",
        "expected literal unprefixed form body in DOM tree order including radio"
    );
    assert!(dom.contains("navigated-post"), "Chrome should navigate to the POST response:\n{dom}");

    // 2. Negative: mounted posting form WITH ui.onSubmit runs handler and never navigates.
    seen.lock().unwrap().clear();
    let dir2 = scratch("onsubmit-post-chrome");
    let out2 = chrome::run_url(&chrome, &dir2, &format!("http://127.0.0.1:{port}/onsubmit-post.html"));
    let dom2 = String::from_utf8_lossy(&out2.stdout).to_string();
    let reqs2 = seen.lock().unwrap().clone();
    let posts2: Vec<&Seen> = reqs2.iter().filter(|r| r.method == "POST").collect();
    assert!(posts2.is_empty(), "form with on_submit must not POST natively, got {posts2:?}; dom:\n{dom2}");
    assert!(dom2.contains("handled-by-app"), "on_submit handler should have run:\n{dom2}");
    assert!(
        dom2.contains("host=running;name=q;radio=lsc-app-scope;hostRadio=true;btn=go"),
        "mounted island should be running with unprefixed non-radio names and isolated radio:\n{dom2}"
    );
    assert!(!dom2.contains("navigated-post"), "form with on_submit must not navigate:\n{dom2}");
}

/// End-to-end headless Chrome proof of `ElementId.returnFocusTo`:
/// 1. Root caller `ui.placeId(key, "fallback")` + child component
///    `ui.sheet(page: true, fallback.returnFocusTo())` (with a decoy
///    `id="fallback"` inside the child component): opening the sheet, then
///    closing it while removing the opener, returns focus to the root caller's
///    `lsc-app-fallback` element.
/// 2. Component caller (`M`-scope) `ui.placeId(key, "fallback")` + child
///    component (`E`-scope) `ui.sheet(page: true, fallback.returnFocusTo())`
///    (with decoy `id="fallback"` elements in both the root and child):
///    opening the sheet, then closing it while removing the opener, returns
///    focus to the caller component's `lsc-app-1-fallback` element.
#[test]
fn element_id_return_focus_to_returns_focus_to_caller_scope_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: ElementId.returnFocusTo browser test is skipped");
        return;
    };
    let root_src = r#"import lsc/ui
import lsc/page

struct Open {}

struct Close {}

type Msg = Open | Close

struct Empty {}

fn fallbackKey() -> ui.PlaceKey<ui.ElementId>:
  key: ui.PlaceKey<ui.ElementId> = ui.placeKey("fallback")
  key

fn noKids() -> List<ui.Node<Msg>>:
  []

struct SheetReader impl ui.PlacedView<ui.ElementId, Msg>:
  open: bool

  fn view(self, fallback: ui.ElementId | null) -> ui.Node<Msg>:
    if fallback is null: return ui.p("missing")
    close_msg: Msg = Close()
    ui.section(
      attrs: [
        ui.id("sheet")
        ui.sheet(page: true)
        ui.role("dialog")
        ui.label("Root sheet")
        fallback.returnFocusTo()
        ui.open(self.open)
        ui.onClose(close_msg)
      ]
    ):
      .button("Close", id: "shut", on_click: close_msg)

struct SheetChild impl ui.Component<Empty, Msg, Msg>:
  open: bool

  fn init(self) -> ui.Step<Empty, Msg, Msg>:
    ui.Step(state: Empty(), out: [], effects: [])

  fn update(self, s: Empty, e: ui.Event<Msg>) -> ui.Step<Empty, Msg, Msg>:
    ui.Step(state: s, out: [ui.send(e.msg)], effects: [])

  fn changed(self, before: SheetChild, s: Empty) -> ui.Step<Empty, Msg, Msg>:
    _ = before
    ui.Step(state: s, out: [], effects: [])

  fn view(self, s: Empty) -> ui.Node<Msg>:
    _ = s
    ui.div():
      .button("Child decoy", id: "fallback")
      .add(ui.placedIdIn(fallbackKey(), SheetReader(open: self.open)))

fn view(open: bool, show_opener: bool) -> ui.Node<Msg>:
  open_msg: Msg = Open()
  ui.div():
    .button("Root fallback", id: "fallback", key: "fb")
    if show_opener:
      .button("Open", id: "open", key: "op", on_click: open_msg)
    .add(
      ui.component(
        SheetChild(open: open),
        [ui.key("sc"), ui.placeId(fallbackKey(), "fallback")],
        noKids()
      )
    )

fn main[dom, task]():
  s: page.Screen<Msg> = page.screen(4)
  let open = false
  let show_opener = true
  let mut shown: page.Shown<Msg> = page.render(s, page.empty(), view(open, show_opener))
  tasks.all:
    task page.listen(s)
    while true:
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Event<Msg>:
        m = e.msg
        if m:
          | is Open:
            now open = true
            now shown = page.render(s, shown, view(open, show_opener))
          | is Close:
            now open = false
            now show_opener = false
            now shown = page.render(s, shown, view(open, show_opener))
"#;
    let comp_src = r#"import lsc/ui
import lsc/page

struct Open {}

struct Close {}

type Msg = Open | Close

struct Empty {}

struct ShellState:
  open: bool
  show_opener: bool

fn fallbackKey() -> ui.PlaceKey<ui.ElementId>:
  key: ui.PlaceKey<ui.ElementId> = ui.placeKey("fallback")
  key

fn noKids() -> List<ui.Node<Msg>>:
  []

fn unkeyed() -> List<ui.Attr<Msg>>:
  []

struct SheetReader impl ui.PlacedView<ui.ElementId, Msg>:
  open: bool

  fn view(self, fallback: ui.ElementId | null) -> ui.Node<Msg>:
    if fallback is null: return ui.p("missing")
    close_msg: Msg = Close()
    ui.section(
      attrs: [
        ui.id("sheet")
        ui.sheet(page: true)
        ui.role("dialog")
        ui.label("Caller sheet")
        fallback.returnFocusTo()
        ui.open(self.open)
        ui.onClose(close_msg)
      ]
    ):
      .button("Close", id: "shut", on_click: close_msg)

struct SheetChild impl ui.Component<Empty, Msg, Msg>:
  open: bool

  fn init(self) -> ui.Step<Empty, Msg, Msg>:
    ui.Step(state: Empty(), out: [], effects: [])

  fn update(self, s: Empty, e: ui.Event<Msg>) -> ui.Step<Empty, Msg, Msg>:
    ui.Step(state: s, out: [ui.send(e.msg)], effects: [])

  fn changed(self, before: SheetChild, s: Empty) -> ui.Step<Empty, Msg, Msg>:
    _ = before
    ui.Step(state: s, out: [], effects: [])

  fn view(self, s: Empty) -> ui.Node<Msg>:
    _ = s
    ui.div():
      .button("Child decoy", id: "fallback")
      .add(ui.placedIdIn(fallbackKey(), SheetReader(open: self.open)))

struct CallerShell impl ui.Component<ShellState, Msg, Msg>:
  fn init(self) -> ui.Step<ShellState, Msg, Msg>:
    ui.Step(state: ShellState(open: false, show_opener: true), out: [], effects: [])

  fn update(self, s: ShellState, e: ui.Event<Msg>) -> ui.Step<ShellState, Msg, Msg>:
    m = e.msg
    if m:
      | is Open: ui.Step(state: ShellState(...s, open: true), out: [], effects: [])
      | is Close:
        ui.Step(state: ShellState(open: false, show_opener: false), out: [], effects: [])

  fn changed(self, before: CallerShell, s: ShellState) -> ui.Step<ShellState, Msg, Msg>:
    _ = before
    ui.Step(state: s, out: [], effects: [])

  fn view(self, s: ShellState) -> ui.Node<Msg>:
    open_msg: Msg = Open()
    ui.div():
      .button("Caller fallback", id: "fallback", key: "fb")
      if s.show_opener:
        .button("Open", id: "open", key: "op", on_click: open_msg)
      .add(
        ui.component(
          SheetChild(open: s.open),
          [ui.key("sc"), ui.placeId(fallbackKey(), "fallback")],
          noKids()
        )
      )

fn view() -> ui.Node<Msg>:
  ui.div():
    .button("Root decoy", id: "fallback")
    .add(ui.component(CallerShell(), unkeyed(), noKids()))

fn main[dom, task]():
  s: page.Screen<Msg> = page.screen(4)
  let mut shown: page.Shown<Msg> = page.render(s, page.empty(), view())
  tasks.all:
    task page.listen(s)
    while true:
      e <= page.next(s, mut shown)
      if e is null: break
"#;
    let root_mjs = Arc::new(page_module("returnfocus-root-app", root_src));
    let comp_mjs = Arc::new(page_module("returnfocus-comp-app", comp_src));

    let make_page = |script_src: &str, open_id: &str, sheet_id: &str, shut_id: &str, check_ids: &str| {
        format!(
            r#"<!doctype html>
<html>
<head><meta charset="utf-8"><title>returnFocusTo</title></head>
<body>
<div id="app"></div>
<pre id="note"></pre>
<script type="module" nonce="{NONCE}" src="{script_src}" data-lsc-root="app"></script>
<script nonce="{NONCE}">
let stage = 0;
let tries = 0;
function step() {{
  const app = document.getElementById("app");
  if (stage === 0) {{
    const openBtn = document.getElementById("{open_id}");
    if (!app || app.getAttribute("data-lsc-host") !== "running" || !openBtn) {{
      if (++tries < 200) setTimeout(step, 10);
      else document.getElementById("note").textContent = "mount-timeout";
      return;
    }}
    openBtn.focus();
    openBtn.click();
    stage = 1;
    tries = 0;
    setTimeout(step, 10);
    return;
  }}
  if (stage === 1) {{
    const sheet = document.getElementById("{sheet_id}");
    const shutBtn = document.getElementById("{shut_id}");
    if (!sheet || !shutBtn || !sheet.hasAttribute("aria-modal") || sheet.hasAttribute("hidden") || document.activeElement !== shutBtn) {{
      if (++tries < 200) setTimeout(step, 10);
      else document.getElementById("note").textContent = "open-timeout:" + (sheet ? sheet.getAttribute("aria-modal") : "no-sheet") + ":" + (document.activeElement ? document.activeElement.id : "none");
      return;
    }}
    shutBtn.click();
    stage = 2;
    tries = 0;
    setTimeout(step, 10);
    return;
  }}
  const sheet = document.getElementById("{sheet_id}");
  if (document.getElementById("{open_id}") || (sheet && (!sheet.hasAttribute("hidden") || sheet.hasAttribute("aria-modal")))) {{
    if (++tries < 200) setTimeout(step, 10);
    else document.getElementById("note").textContent = "close-timeout";
    return;
  }}
  const activeId = document.activeElement ? document.activeElement.id : "none";
  const present = [{check_ids}].map(id => id + "=" + !!document.getElementById(id)).join(";");
  document.getElementById("note").textContent = "active=" + activeId + ";" + present;
}}
setTimeout(step, 10);
</script>
</body>
</html>"#
        )
    };
    let root_html = Arc::new(make_page(
        "/root.mjs",
        "lsc-app-open",
        "lsc-app-1-sheet",
        "lsc-app-1-shut",
        r#""lsc-app-fallback","lsc-app-1-fallback""#,
    ));
    let comp_html = Arc::new(make_page(
        "/comp.mjs",
        "lsc-app-1-open",
        "lsc-app-2-sheet",
        "lsc-app-2-shut",
        r#""lsc-app-fallback","lsc-app-1-fallback","lsc-app-2-fallback""#,
    ));

    let root_html_s = Arc::clone(&root_html);
    let comp_html_s = Arc::clone(&comp_html);
    let root_js_s = Arc::clone(&root_mjs);
    let comp_js_s = Arc::clone(&comp_mjs);
    let port = dom_server::listen(move |req, stream| {
        let reply = match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/root.html") => Reply::ok("text/html; charset=utf-8", root_html_s.as_bytes().to_vec()),
            ("GET", "/comp.html") => Reply::ok("text/html; charset=utf-8", comp_html_s.as_bytes().to_vec()),
            ("GET", "/root.mjs") => {
                Reply::ok("text/javascript; charset=utf-8", root_js_s.as_bytes().to_vec())
            }
            ("GET", "/comp.mjs") => {
                Reply::ok("text/javascript; charset=utf-8", comp_js_s.as_bytes().to_vec())
            }
            _ => Reply::not_found(),
        };
        let _ = reply.write_to(stream, CSP);
    });

    // 1. Root caller fallback target.
    let dir1 = scratch("returnfocus-root-chrome");
    let out1 = chrome::run_url(&chrome, &dir1, &format!("http://127.0.0.1:{port}/root.html"));
    let dom1 = String::from_utf8_lossy(&out1.stdout).to_string();
    assert!(
        dom1.contains("active=lsc-app-fallback;lsc-app-fallback=true;lsc-app-1-fallback=true"),
        "root caller ElementId.returnFocusTo should focus lsc-app-fallback on close:\n{dom1}\nstderr:\n{}",
        String::from_utf8_lossy(&out1.stderr)
    );

    // 2. Component caller fallback target (with root and child decoys present).
    let dir2 = scratch("returnfocus-comp-chrome");
    let out2 = chrome::run_url(&chrome, &dir2, &format!("http://127.0.0.1:{port}/comp.html"));
    let dom2 = String::from_utf8_lossy(&out2.stdout).to_string();
    assert!(
        dom2.contains(
            "active=lsc-app-1-fallback;lsc-app-fallback=true;lsc-app-1-fallback=true;lsc-app-2-fallback=true"
        ),
        "component caller ElementId.returnFocusTo should focus lsc-app-1-fallback:\n{dom2}\nstderr:\n{}",
        String::from_utf8_lossy(&out2.stderr)
    );
}

/// The membrane as a page ships it, gzipped, within its budget. The source
/// with its comments is printed beside it, for scale.
#[test]
fn the_membrane_stays_within_its_budget() {
    let membrane = shipped_membrane();
    let source = include_str!("../compiler/lsc/carried/jsgen-runtime-dom.js");
    let commented = &source[source.find("// The membrane (M6 U2").expect("the membrane's header")..];
    let (Some(gz), Some(commented_gz)) = (gzipped(membrane.as_bytes()), gzipped(commented.as_bytes())) else {
        eprintln!("no `gzip` on PATH: the membrane's budget is not measured");
        return;
    };
    eprintln!(
        "the membrane as a page ships it: {} bytes, {gz} gzipped (budget {MEMBRANE_BUDGET_GZIPPED}); \
         its source with comments: {} bytes, {commented_gz} gzipped",
        membrane.len(),
        commented.len()
    );
    assert!(
        gz <= MEMBRANE_BUDGET_GZIPPED,
        "the membrane as a page ships it is {gz} bytes gzipped, past its budget of \
         {MEMBRANE_BUDGET_GZIPPED}: make it smaller, or raise the budget here, as a \
         decision"
    );
}
