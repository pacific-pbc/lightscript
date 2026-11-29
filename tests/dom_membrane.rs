//! M6 U2, the membrane: the one part of a page's runtime that
//! touches the DOM, at the end of compiler/lsc2/carried/jsgen-runtime-dom.js.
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
//!    target of a declared image path that redirects. The event records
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

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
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

/// `PAGE_SOURCE`'s view as a drag (`ui.drag`), which its `main` never shows,
/// so that the page carries the drag runtime (compiler/lsc2/carried/jsgen-runtime-drag.js),
/// which a build carries only for a page whose code makes a `ui.Drag`.
const DRAG_VIEW: &str = "fn snaps() -> List<ui.Snap<int>>:
  [ui.snap(\"0px\", 1), ui.snap(\"100%\", 2)]

fn view(n: int) -> ui.Node<int>:
  ui.div(id: \"n\", drag: ui.drag(.y, at: 0, snaps: snaps())): .p(f'${n}')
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

/// One answer: a status line, its headers and its body.
struct Answer {
    status: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

fn answer(content_type: &str, body: Vec<u8>) -> Answer {
    Answer { status: "200 OK", headers: vec![("Content-Type", content_type.to_string())], body }
}

/// Serves `routes` on a loopback port, one thread per connection (Chrome
/// opens idle connections ahead of its requests), closing each after one
/// answer. Every path asked for goes into the log, in order.
fn serve(routes: HashMap<String, Answer>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let routes = Arc::new(routes);
    let log = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::clone(&log);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let routes = Arc::clone(&routes);
            let asked = Arc::clone(&asked);
            std::thread::spawn(move || respond(stream, &routes, &asked));
        }
    });
    (port, log)
}

fn respond(mut stream: TcpStream, routes: &HashMap<String, Answer>, log: &Mutex<Vec<String>>) {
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
    let path = target.split('?').next().unwrap_or("").to_string();
    log.lock().unwrap().push(path.clone());
    // `/pause` answers after 20 ms of the real clock (the driver's `pause`).
    if path == "/pause" {
        std::thread::sleep(Duration::from_millis(20));
    }
    let missing = Answer {
        status: "404 Not Found",
        headers: vec![("Content-Type", "text/plain".into())],
        body: b"no".to_vec(),
    };
    let found = routes.get(&path).unwrap_or(&missing);
    let mut out = format!("HTTP/1.1 {}\r\n", found.status);
    for (name, value) in &found.headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        found.body.len()
    ));
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(&found.body);
    stream.write_all(&bytes).ok();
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
    // The page's `main` does nothing: the driver, after the module's code,
    // applies the patch lists as U4's `ui.render` does. The page's code
    // keeps the membrane it calls (`PAGE_SOURCE`), and its view is a drag,
    // so it carries the drag runtime, whose checks the driver tries
    // (`DRAG_VIEW`). The `nodrag` page's module is `PAGE_SOURCE` as it is,
    // with no drag runtime.
    let driver = format!("\nconst SCENES = {scenes};\n{}", include_str!("dom_membrane/driver.js"));
    let module = drag_page_with_driver("chrome-page", true, &driver);
    let nodrag_module = page_with_driver("chrome-nodrag", true, &driver);
    let page = |mode: &str, grants: &str, setup: &str| {
        let (open, close) = if mode == "badplace" { ("<form>", "</form>") } else { ("", "") };
        let paint = if mode.starts_with("parts") {
            &parts_paint
        } else if mode == "carry" {
            &carry_paint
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
    let html = |text: String| Answer {
        status: "200 OK",
        headers: vec![
            ("Content-Type", "text/html; charset=utf-8".into()),
            ("Content-Security-Policy", CSP.into()),
        ],
        body: text.into_bytes(),
    };
    let mut routes = HashMap::new();
    routes.insert("/main.html".to_string(), html(page("main", GRANTS, "")));
    routes.insert("/fallback.html".to_string(), html(page("fallback", GRANTS, NO_POPOVER)));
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
    routes.insert("/pause".to_string(), answer("text/plain", b"ok".to_vec()));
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
    routes.insert("/img/ok.png".to_string(), answer("image/png", PNG.to_vec()));
    routes.insert(
        "/img/moved.png".to_string(),
        Answer { status: "302 Found", headers: vec![("Location", "/secret/x.png".into())], body: Vec::new() },
    );
    routes.insert("/secret/x.png".to_string(), answer("image/png", PNG.to_vec()));
    routes
        .insert("/img/text.png".to_string(), answer("text/html; charset=utf-8", b"<b>no image</b>".to_vec()));
    let (port, log) = serve(routes);

    let mut failures = Vec::new();
    for mode in [
        "main",
        "fallback",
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
        "nodrag",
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
        if mode == "canary" {
            if !violations.contains("violation img-src https://other.test/canary.png") {
                failures.push(format!("canary: the recorder missed the violation: {violations:?}"));
            }
        } else if !violations.is_empty() {
            failures.push(format!("{mode}: CSP violations:\n{violations}"));
        }
    }
    let asked = log.lock().unwrap().clone();
    let pages = [
        "/main.html",
        "/fallback.html",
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
        "/nodrag.html",
        "/membrane.mjs",
        "/nodrag.mjs",
        "/pause",
        "/favicon.ico",
    ];
    let images = ["/img/ok.png", "/img/moved.png", "/img/text.png"];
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

/// The lines of compiler/lsc2/carried/jsgen-runtime-dom.js that may name `location`, each
/// once and before the membrane's header: F23 captures `Location`'s `assign` at load for
/// `dom.links.load` and `dom.links.leave`, the page's only full loads.
const LOCATION_LINES: [&str; 1] = ["const $loadPlace = globalThis.location;"];

/// The sinks the page's offline part (compiler/lsc2/carried/jsgen-runtime-offline.js)
/// may name, each for one reason: its service worker's network wait races
/// a timer (`setTimeout`), and a sign-out tells the origin's other pages
/// on a `BroadcastChannel` with a fixed word (`postMessage`).
const OFFLINE_SINKS_ALLOWED: [&str; 2] = ["setTimeout", "postMessage"];

#[test]
fn the_offline_part_names_no_sink_but_its_own_two() {
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-offline.js");
    for sink in SINKS {
        if OFFLINE_SINKS_ALLOWED.contains(&sink) {
            continue;
        }
        assert!(!source.contains(sink), "compiler/lsc2/carried/jsgen-runtime-offline.js holds {sink:?}");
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
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-drag.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc2/carried/jsgen-runtime-drag.js holds {sink:?}");
    }
    assert!(!source.contains("location"), "compiler/lsc2/carried/jsgen-runtime-drag.js names location");
}

#[test]
fn the_membrane_names_no_sink() {
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-dom.js");
    for sink in SINKS {
        assert!(!source.contains(sink), "compiler/lsc2/carried/jsgen-runtime-dom.js holds {sink:?}");
    }
    let membrane = source.find("// The membrane (M6 U2").expect("the membrane's header");
    let mut seen = [0usize; LOCATION_LINES.len()];
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        if line.contains("location") {
            let allowed = LOCATION_LINES.iter().position(|l| line.trim() == *l);
            let Some(k) = allowed else {
                panic!(
                    "compiler/lsc2/carried/jsgen-runtime-dom.js names location outside F23's capture: {line:?}"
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
            "compiler/lsc2/carried/jsgen-runtime-dom.js holds {line:?} {} times, not once",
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
/// of compiler/lsc2/carried/jsgen-runtime-dom.js.
fn membrane_declarations() -> Vec<&'static str> {
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-dom.js");
    let at = source.find("// The membrane (M6 U2").expect("the membrane's header");
    source[at..].lines().filter_map(declared_on).collect()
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
/// 4 KB as a first budget "to measure, not promises", and the design
/// asked U2 to measure and reset it: the membrane's source, from its header
/// to the end of compiler/lsc2/carried/jsgen-runtime-dom.js, comments included, was 22,037
/// bytes gzipped at U2 (74,653 bytes) after its reviews, where
/// browser host v2's host.mjs is 28,991. Growth past the budget is then a
/// decision, not a drift. U5's layers (kinds, the stack, sheets, the scroll lock, placement, Escape, presses,
/// typeahead and moves) took it to 32,299 (112,280 bytes, GNU gzip -9),
/// and ☑️ reset it to 34 KB, which leaves U4 about 1.7 KB. U4
/// took it to about 33.7 KB, and the outbound check past 34 KB, so ☑️ it is 35 KB.
/// Punctuation keys, the typing controls they skip and the page's
/// shortcuts with focus on nothing (F29)
/// add about 430 bytes and took it to about 35.2 KB, so ☑️ it is 36 KB.
/// Ids scoped to a component instance fit within it. Punctuation keys on macOS and full
/// loads took it to 35,982 (main b4ccd44c, GNU gzip -9), so the
/// header's rules moved to docs/j1-js-backend.md ("The membrane"),
/// leaving a pointer: 34,034.
/// Until Nov 9 the measure counted those comments, which no page ships.
/// ☑️ Since then it counts the membrane as a page ships it
/// (`shipped_membrane`): on main c3f49dfd
/// that was 92,575 bytes and 23,268 gzipped, where the source with its
/// comments was 122,493 and 35,303. 36 KB of the source held about 24 KB
/// of shipped code, so 36 KB shipped would be a raise of about half; ☑️
/// the budget is 28 KB, about 4.7 KB of room.
/// It counts from the membrane's header on: the sections above that
/// header in jsgen-runtime-dom.js (F27, F25, F27b, F19) ship too but are
/// not counted here. ☑️ Raised to 28,200 when several islands' rules (the
/// scroll lock counted over a page's islands, Escape by the order layers
/// opened in) took the shipped membrane to 28,048: about 150 bytes of room.
/// ☑️ `ui.drag`'s runtime (a sheet that follows the thumb, swipe rows),
/// the membrane's first new behaviour of that size since layers, adds
/// about 3.8 KB more: the budget is 33 KB, a decision made with that
/// change (Nov 29 2026) because the feature needs the runtime on the page.
/// ☑️ The same day the drag moved to its own file, which only a page that
/// makes a drag carries (compiler/lsc2/carried/jsgen-runtime-drag.js, with
/// its own budget, `DRAG_BUDGET_GZIPPED`): the membrane shipped 28,311
/// gzipped, and the budget is 29 KB, about 700 bytes of room for the
/// islands work in flight.
const MEMBRANE_BUDGET_GZIPPED: usize = 29_000;

/// The membrane as a page ships it: the module of a page that names every
/// root (`MEMBRANE_ROOTS`; `PAGE_SOURCE` with its read), so that it keeps the
/// whole membrane, from the membrane's first declaration to the first
/// declaration that is not the membrane's, or else the ready marker. The
/// pass that drops the runtime nothing calls (compiler/lsc2/js_shake.lsc)
/// writes it without its comments and blank lines, and the membrane ends
/// a page's own runtime (compiler/lsc2/js.lsc's `jsPageRuntimeFiles`). A
/// page that uses Unicode, hashes, ed25519, crypto or math has that
/// runtime after it (compiler/lsc2/node_build.lsc), as this page has
/// Unicode's for lsc/ui; no membrane declaration may follow it.
fn shipped_membrane() -> String {
    let module = page_with_driver("shipped", true, "");
    let end = module.find("\n// --- runtime ready ---\n").expect("the ready marker") + 1;
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-dom.js");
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
        let ci = std::env::var_os("CI").is_some() || std::env::var_os("LSC_CI_HOME").is_some();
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
/// (compiler/lsc2/carried/jsgen-runtime-drag.js), in `module`, or `None` where the
/// page carries none of it.
fn shipped_drag(module: &str) -> Option<String> {
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-drag.js");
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
/// `ui.Drag`, by `ui.drag` or by the struct itself (compiler/lsc2/js.lsc's
/// `jsDragEntries`): a page with no drag ships none of its code, and
/// still has the membrane's `$gRun`, null, so a patch that listens for a
/// drag is refused (driver.js's `nodrag` page).
#[test]
fn only_a_page_that_makes_a_drag_carries_the_drag_runtime() {
    // Every top-level declaration of the drag runtime: a page that makes a
    // drag keeps them all (its last statement, `$gRun = {...}`, reaches
    // each through its five entries), and a page with no drag keeps none.
    let declared: Vec<&str> = include_str!("../compiler/lsc2/carried/jsgen-runtime-drag.js")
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

/// The drag runtime's budget, gzipped, as a page that makes a drag ships it
/// (`shipped_drag`). ☑️ Set with its move out of the membrane (Nov 29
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

/// The membrane as a page ships it, gzipped, within its budget. The source
/// with its comments is printed beside it, for scale.
#[test]
fn the_membrane_stays_within_its_budget() {
    let membrane = shipped_membrane();
    let source = include_str!("../compiler/lsc2/carried/jsgen-runtime-dom.js");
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
