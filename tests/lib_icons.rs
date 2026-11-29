//! `lsc/icons` (unit F9): lucide's icons as data, which tools/generate-icons.lsc
//! writes into lib/icons/lucide.lsc from lucide's git repository at tag
//! 0.475.0, and `icons.draw` makes into `lsc/ui` trees.
//!
//! 1. lib/icons/tests/main.lsc, natively and on node, byte for byte: every
//!    icon passes lsc/ui's checks, and `draw` writes lucide's attributes,
//!    lets the caller's replace them and names an icon only when asked.
//! 2. In headless Chrome, under Note's CSP and Trusted Types, a `dom` page
//!    draws the icons of lib/icons/tests/lucide/ (copies of lucide's own
//!    files, under lib/icons/LICENSE) at several sizes and stroke widths,
//!    and each mounted `svg` draws exactly the pixels its file draws
//!    (tests/lib_icons/driver.js). A missing Chrome is fetched, or fails the
//!    test (tests/support/chrome.rs).
//! 3. A `dom` page that draws one icon ships that icon's shapes and no
//!    other icon's, since a JS build keeps only the generated functions its
//!    code reaches, and one icon
//!    costs a few hundred bytes gzipped over the same `svg` written by hand.
//!    Nor does a page ship an `lsc/ui` or `lsc/page` function it does not
//!    reach. Its sizes, beside the page with the `svg` written by hand and
//!    with no icon, are printed (`--nocapture`).
//! 4. The tool, run on a checkout made of those files, writes what
//!    lib/icons/lucide.lsc holds for them, with lib/icons/LICENSE in its
//!    header, and refuses a file that is not as lucide writes them.

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib_icons")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

/// `lsc args` in `dir` succeeds; its standard output.
fn passes(dir: &Path, args: &[&str]) -> String {
    let out = lsc(dir, args);
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// The copies of lucide's files in lib/icons/tests/lucide, by file name,
/// and the function lsc/icons draws each with: between them, every shape
/// and attribute form lucide.lsc writes.
const FIXTURES: [(&str, &str); 10] = [
    ("x", "x"),
    ("calendar", "calendar"),
    ("copy", "copy"),
    ("download", "download"),
    ("database", "database"),
    ("palette", "palette"),
    ("clock", "clock"),
    ("loader-circle", "loaderCircle"),
    ("tag", "tag"),
    ("fingerprint", "fingerprint"),
];

fn fixture(file: &str) -> String {
    std::fs::read_to_string(root().join(format!("lib/icons/tests/lucide/{file}.svg"))).unwrap()
}

#[test]
fn lsc_icons_draws_every_icon_the_same_on_native_and_node() {
    let directory = scratch("package");
    let manifest = include_str!("../lib/icons/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", root().join("lib/icons").display()))
        .replace("path: \"../../ui\"", &format!("path: \"{}\"", root().join("lib/ui").display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/icons/tests/main.lsc")).unwrap();
    passes(&directory, &["pkg", "lock", "."]);
    let native = passes(&directory, &["run", "--dev", "."]);
    assert_eq!(
        native,
        "every: 122 icons render, each name once, in order\n\
         drawn: paths, rects with and without ry, polylines, lines, ellipses and dots\n\
         replaced: the caller's stroke, width and stroke-width take lucide's place\n\
         named: hidden unless labelled, then an img with its label\n\
         table: icons as values in a map\n\
         icons cases passed\n"
    );
    if !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let script = directory.join("program.mjs");
    passes(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    );
    let built = std::fs::read_to_string(&script).unwrap();
    assert!(built.contains("/*!\n * ISC License\n"), "the node build lacks lucide's notice");
    let node = Command::new("node").arg(&script).current_dir(&directory).output().unwrap();
    assert!(node.status.success(), "node: {}", String::from_utf8_lossy(&node.stderr));
    assert_eq!(String::from_utf8(node.stdout).unwrap(), native, "node's standard output");
}

/// Note's Content Security Policy as a script page gets it (tests/dom_app.rs).
const CSP: &str = "default-src 'none'; script-src 'nonce-f9n0nce'; style-src 'self' 'nonce-f9n0nce'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// The page: it records each CSP violation and each console error line
/// before anything else runs, then runs the driver, then loads the module.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>lsc/icons</title>
</head>
<body>
<pre id="violations"></pre>
<pre id="console"></pre>
<script nonce="f9n0nce">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + " " + e.blockedURI + "\n";
});
const lscError = console.error;
console.error = (...a) => {
  document.getElementById("console").textContent += a.join(" ") + "\n";
  lscError.apply(console, a);
};
</script>
<div id="app"></div>
<pre id="report"></pre>
<script nonce="f9n0nce">@DRIVER@</script>
<script type="module" nonce="f9n0nce" src="/icons.mjs" data-lsc-root="app"></script>
</body>
</html>
"#;

/// A `dom` page whose view is `body`, a `ui.Node<Msg>` expression; it logs
/// a refused render.
fn dom_page(imports: &str, body: &str) -> String {
    format!(
        "import lsc/ui\nimport lsc/page\n{imports}\nstruct Idle {{}}\n\ntype Msg = Idle\n\n\
         fn view() -> ui.Node<Msg>:\n  {body}\n\n\
         fn main[dom, log]():\n  s: page.Screen<Msg> = page.screen(1)\n  \
         shown = page.render(s, page.empty(), view())\n  \
         if (refused := shown.error): _ <= log.err(refused.message)\n"
    )
}

/// Serves `routes`, path to content type and body, on a loopback port, one
/// thread per connection; HTML with Note's CSP.
fn serve(routes: HashMap<String, (&'static str, Vec<u8>)>) -> u16 {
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

fn respond(mut stream: TcpStream, routes: &HashMap<String, (&'static str, Vec<u8>)>) {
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
    let path = head.split(' ').nth(1).unwrap_or("").split('?').next().unwrap_or("").to_string();
    let missing = ("text/plain", b"no".to_vec());
    let (status, (content_type, body)) = match routes.get(&path) {
        Some(found) => ("200 OK", found),
        None => ("404 Not Found", &missing),
    };
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    if content_type.starts_with("text/html") {
        out.push_str(&format!("Content-Security-Policy: {CSP}\r\n"));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    stream.write_all(&bytes).ok();
}

fn element_text<'a>(dom: &'a str, start: &str) -> &'a str {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    &dom[tag_end + 1..close]
}

/// `text` as a JS string literal.
fn js_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '<' => out.push_str("\\u003c"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn icons_draw_the_pixels_lucide_s_files_draw_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: lsc/icons's browser test is skipped");
        return;
    };
    // Each file at lucide's size, at four times it, and twice with another
    // stroke width, as `ui.svgAttr("stroke-width", ...)` sets one.
    let mut cases: Vec<(&str, &str, u32, &str)> = Vec::new();
    for (file, function) in FIXTURES {
        cases.push((file, function, 24, "2"));
        cases.push((file, function, 96, "2"));
    }
    cases.push(("palette", "palette", 40, "1.5"));
    cases.push(("x", "x", 18, "2.4"));
    let mut spans = Vec::new();
    let mut table = Vec::new();
    for (at, (file, function, size, stroke)) in cases.iter().enumerate() {
        let attrs = if *stroke == "2" {
            "[]".to_string()
        } else {
            format!("[ui.svgAttr(\"stroke-width\", \"{stroke}\")]")
        };
        let draw = format!("icons.draw(icons.{function}(), {size}, {attrs})");
        spans.push(format!("    .span(id: \"c{at}\"): .add({draw})"));
        table.push(format!(
            "{{ id: \"c{at}\", file: \"{file}\", size: {size}, stroke: \"{stroke}\", svg: {} }}",
            js_string(&fixture(file))
        ));
    }
    let dir = scratch("chrome");
    let body = format!("ui.div():\n{}", spans.join("\n"));
    std::fs::write(dir.join("icons.dom.lsc"), dom_page("import lsc/icons\n", &body)).unwrap();
    passes(&dir, &["build", "--target", "dom", "-o", "icons.mjs", "icons.dom.lsc"]);
    let module = std::fs::read(dir.join("icons.mjs")).unwrap();
    let driver =
        include_str!("lib_icons/driver.js").replace("__CASES__", &format!("[\n{}\n]", table.join(",\n")));
    let page = PAGE.replace("@DRIVER@", &driver);
    let mut routes = HashMap::new();
    routes.insert("/icons".to_string(), ("text/html; charset=utf-8", page.into_bytes()));
    routes.insert("/icons.mjs".to_string(), ("text/javascript; charset=utf-8", module));
    let port = serve(routes);
    let out = chrome::run_url(&chrome, &dir, &format!("http://127.0.0.1:{port}/icons"));
    let dom = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        dom.contains("</html>"),
        "Chrome ({:?}) dumped no DOM:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let report = element_text(&dom, "<pre id=\"report\"");
    let mut failures = Vec::new();
    let mut checks = 0;
    let mut done = false;
    for line in report.lines() {
        if line == "done" {
            done = true;
        } else if line.ends_with(": ok") {
            checks += 1;
        } else {
            failures.push(line.to_string());
        }
    }
    eprintln!("{checks} checks passed");
    // A driver that ran fewer checks than there are cases proves less than it says.
    if done && checks != cases.len() + 2 {
        failures.push(format!("{checks} checks passed, of {} cases and 2 controls:\n{report}", cases.len()));
    }
    if !done {
        failures.push(format!("the driver did not finish:\n{report}\n{dom}"));
    }
    for (id, what) in [("violations", "CSP violations"), ("console", "console errors")] {
        let text = element_text(&dom, &format!("<pre id=\"{id}\""));
        if !text.is_empty() {
            failures.push(format!("{what}:\n{text}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `bytes` gzipped as `gzip -9` gzips it: its length.
fn gzipped(bytes: &[u8]) -> usize {
    let mut child = Command::new("gzip")
        .args(["-9", "-c"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("gzip runs");
    let mut stdin = child.stdin.take().unwrap();
    let input = bytes.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&input).unwrap());
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(out.status.success());
    out.stdout.len()
}

/// Each icon of lib/icons/lucide.lsc, by its function's name, with the
/// strings its shapes hold that are a path's data or a polyline's points:
/// text no runtime writes.
fn icon_data() -> Vec<(String, Vec<String>)> {
    let source = std::fs::read_to_string(root().join("lib/icons/lucide.lsc")).unwrap();
    let mut icons = Vec::new();
    for block in source.split("\n\n").filter(|b| comments::directive(b, " icons/").is_some()) {
        let name = block.split("pub fn ").nth(1).unwrap().split('(').next().unwrap().to_string();
        let data: Vec<String> = block
            .split('"')
            .skip(1)
            .step_by(2)
            .filter(|s| s.len() >= 8 && s.chars().any(|c| c.is_ascii_digit()) && s.contains(' '))
            .map(str::to_string)
            .collect();
        icons.push((name, data));
    }
    assert_eq!(icons.len(), 122, "lucide.lsc's icons");
    icons
}

#[test]
fn a_dom_page_ships_only_the_icons_and_functions_it_reaches() {
    let dir = scratch("size");
    let svg_attrs = "ui.svgAttr(\"width\", \"24\"), ui.svgAttr(\"height\", \"24\"), \
                     ui.svgAttr(\"viewBox\", \"0 0 24 24\"), ui.svgAttr(\"fill\", \"none\"), \
                     ui.svgAttr(\"stroke\", \"currentColor\"), ui.svgAttr(\"stroke-width\", \"2\"), \
                     ui.svgAttr(\"stroke-linecap\", \"round\"), ui.svgAttr(\"stroke-linejoin\", \"round\"), \
                     ui.aria(\"hidden\", \"true\")";
    let pages = [
        (
            "one",
            "import lsc/icons\n".to_string(),
            "ui.span(): .add(icons.draw(icons.x(), 24, []))".to_string(),
        ),
        (
            "by-hand",
            String::new(),
            format!(
                "ui.span():\n    .svg(attrs: [{svg_attrs}]):\n      \
                 .path(attrs: [ui.svgAttr(\"d\", \"M18 6 6 18\")])\n      \
                 .path(attrs: [ui.svgAttr(\"d\", \"m6 6 12 12\")])"
            ),
        ),
        ("none", String::new(), "ui.span(\"x\")".to_string()),
    ];
    let mut sizes = HashMap::new();
    let mut modules = HashMap::new();
    for (name, imports, body) in &pages {
        let source = format!("{name}.dom.lsc");
        std::fs::write(dir.join(&source), dom_page(imports, body)).unwrap();
        let out = format!("{name}.mjs");
        passes(&dir, &["build", "--target", "dom", "-o", &out, &source]);
        let js = std::fs::read_to_string(dir.join(&out)).unwrap();
        // The size of the code alone: lucide's licence, which the page must
        // carry (below), is not what this budget measures.
        let code = match js.find("/*!\n") {
            Some(at) => js[..at].to_string() + &js[at + js[at..].find(" */\n").unwrap() + 4..],
            None => js.clone(),
        };
        let gz = gzipped(code.as_bytes());
        println!("{name}: {} bytes raw, {gz} bytes gzipped, without a licence", code.len());
        sizes.insert(*name, (code.len(), gz));
        modules.insert(*name, js);
    }
    let one = &modules["one"];
    let mut shipped = Vec::new();
    // The other icons with data that only an icon's shapes hold: those
    // drawn from rects and circles alone hold none.
    let mut checked = 0;
    for (name, data) in icon_data() {
        let found: Vec<&String> = data.iter().filter(|text| one.contains(text.as_str())).collect();
        if name == "x" {
            assert_eq!(found.len(), data.len(), "the page that draws x lacks some of its data: {data:?}");
            continue;
        }
        if !data.is_empty() {
            checked += 1;
        }
        if !found.is_empty() {
            shipped.push(name);
        }
    }
    assert!(checked > 90, "only {checked} icons hold data to look for");
    let (one_raw, one_gz) = sizes["one"];
    let (hand_raw, hand_gz) = sizes["by-hand"];
    println!(
        "lsc/icons for one icon: {} bytes raw, {} gzipped, over the svg written by hand; {} other icons ship",
        one_raw as i64 - hand_raw as i64,
        one_gz as i64 - hand_gz as i64,
        shipped.len()
    );
    // A JS build keeps only the generated functions its code reaches: before,
    // the page shipped every other icon too, 8,097 bytes gzipped over the svg
    // written by hand (a CI host, main 26b4a63c); 657 after.
    assert!(
        shipped.is_empty(),
        "the page that draws only x ships {} other icons: {shipped:?}",
        shipped.len()
    );
    assert!(one_gz <= hand_gz + 1_000, "lsc/icons adds {} bytes gzipped for one icon", one_gz - hand_gz);
    // lucide's icons are under ISC, which asks that its notice go with every
    // copy: a page that links lsc/icons keeps lib/icons/LICENSE as a `/*!`
    // comment, after its code and before its source map's comment, and the
    // pages that don't link it carry none.
    let notice = "/*!\n * ISC License\n *\n * Copyright (c) for portions of Lucide are held by Cole Bemis";
    assert_eq!(one.matches(notice).count(), 1, "the page that draws x has lucide's notice not once");
    let kept = one.find(notice).unwrap();
    let map = one.rfind("//# sourceMappingURL=").expect("the page names its source map");
    assert!(
        kept < map && one[kept..map].contains("OR PERFORMANCE OF THIS SOFTWARE.\n */\n"),
        "the notice is whole and before the map's comment"
    );
    for name in ["by-hand", "none"] {
        assert!(!modules[name].contains("/*!"), "the {name} page, which links no lsc/icons, keeps a notice");
    }
    // Nor does any of the pages ship an `lsc/ui` or `lsc/page` function it
    // does not reach: neither `lsc/ui`'s keyboard models (`menuKey`,
    // `typeahead`) nor its server render's escaping (`escapeText`), which
    // every page shipped before, nor `lsc/page`'s loop (`listen`, `next`),
    // which these pages do not run. Each still ships what it reaches.
    for (name, js) in &modules {
        for absent in [
            "function $f_lsc_mui_mmenuKey(",
            "function $f_lsc_mui_mtypeahead(",
            "function $f_lsc_mui_mescapeText(",
            "function $f_lsc_mpage_mlisten",
            "function $f_lsc_mpage_mnext",
        ] {
            assert!(!js.contains(absent), "the {name} page ships `{absent}`, which it does not reach");
        }
        // `ui.span` takes a block, so it is inlined at its call, where it
        // makes its node with `made`: `made`
        // is what the page reaches.
        for present in ["function $f_lsc_mui_mmade$$", "function $f_lsc_mpage_mrender$$", "function $f_view("]
        {
            assert!(js.contains(present), "the {name} page lacks `{present}`, which it reaches");
        }
    }
}

/// A checkout of lucide made of lib/icons/tests/lucide's files, at the
/// commit the tool pins, with `changed` in place of x.svg when given.
fn checkout(name: &str, head: &str, changed: Option<&str>) -> PathBuf {
    let dir = scratch(name);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("icons")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), format!("{head}\n")).unwrap();
    std::fs::copy(root().join("lib/icons/LICENSE"), dir.join("LICENSE")).unwrap();
    for (file, _) in FIXTURES {
        std::fs::write(dir.join(format!("icons/{file}.svg")), fixture(file)).unwrap();
    }
    if let Some(text) = changed {
        std::fs::write(dir.join("icons/x.svg"), text).unwrap();
    }
    dir
}

const COMMIT: &str = "e28426a871f575b694e8403c6444afccaa404e54";

/// The tool's output and its standard error, run in the repository on
/// `dir` with `names`.
fn generate(dir: &Path, names: &[&str]) -> (bool, String, String) {
    let mut args = vec!["run", "tools/generate-icons.lsc", "--", dir.to_str().unwrap()];
    args.extend_from_slice(names);
    let out = lsc(&root(), &args);
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_tool_writes_lucide_lsc_from_lucide_s_files_and_refuses_others() {
    let names: Vec<&str> = FIXTURES.iter().map(|(file, _)| *file).collect();
    let (ok, out, err) = generate(&checkout("tool", COMMIT, None), &names);
    assert!(ok, "the tool failed:\n{err}");
    let module = std::fs::read_to_string(root().join("lib/icons/lucide.lsc")).unwrap();
    // The header, with lucide's licence as lib/icons/LICENSE has it.
    // Its comments may be `#` or `//` lines (comments::directive).
    let header = |text: &str| {
        let at = ["\n\n# Every icon", "\n\n// Every icon"]
            .iter()
            .filter_map(|mark| text.find(mark))
            .min()
            .unwrap_or(text.len());
        text[..at].to_string()
    };
    assert_eq!(header(&out), header(&module), "the header");
    let blocks: Vec<&str> =
        out.split("\n\n").filter(|b| comments::directive(b, " icons/").is_some()).collect();
    assert_eq!(blocks.len(), FIXTURES.len());
    for block in blocks {
        let block = block.trim_end();
        assert!(
            module.contains(&format!("{block}\n")),
            "lib/icons/lucide.lsc lacks, as the tool writes it:\n{block}"
        );
    }
    let x = fixture("x");
    let refusals = [
        ("another commit", "0000000000000000000000000000000000000000", None, "not lucide 0.475.0"),
        (
            "a stroke",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" stroke=\"red\" />")),
            "<path> has stroke, which lsc/icons does not draw",
        ),
        (
            "another width",
            COMMIT,
            Some(x.replace("stroke-width=\"2\"", "stroke-width=\"3\"")),
            "<svg> sets stroke-width to 3",
        ),
        (
            "a group",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<g><path d=\"M18 6 6 18\" /></g>")),
            "<g> is not a shape lsc/icons draws",
        ),
        ("an entity", COMMIT, Some(x.replace("M18 6 6 18", "M18 6&#10;6 18")), "holds a byte other than"),
        (
            "a fill",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" fill=\"red\" />")),
            "lsc/icons fills only in currentColor",
        ),
        (
            "text",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" />hi")),
            "text after",
        ),
        // Hostile input.
        (
            "a script",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<script></script>")),
            "icons/x.svg: <script> is not a shape lsc/icons draws",
        ),
        (
            "onload",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" onload=\"alert\" />")),
            "icons/x.svg: <path> has onload, which lsc/icons does not draw",
        ),
        (
            "a style",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" style=\"color\" />")),
            "icons/x.svg: <path> has style, which lsc/icons does not draw",
        ),
        (
            "an href",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" href=\"a\" />")),
            "icons/x.svg: <path> has href, which lsc/icons does not draw",
        ),
        (
            "a class",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d=\"M18 6 6 18\" class=\"a\" />")),
            "icons/x.svg: <path> has class, which lsc/icons does not draw",
        ),
        (
            "an XML prolog",
            COMMIT,
            Some(format!("<?xml version=\"1.0\"?>\n{x}")),
            "icons/x.svg: an attribute with no =\"value\": ?",
        ),
        (
            "a comment",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<!-- a -->")),
            "icons/x.svg: an attribute with no =\"value\": a --",
        ),
        (
            "single quotes",
            COMMIT,
            Some(x.replace("<path d=\"M18 6 6 18\" />", "<path d='M18 6 6 18' />")),
            "icons/x.svg: an attribute with no =\"value\": d='M18 6 6 18'",
        ),
        (
            "a value over 1024 bytes",
            COMMIT,
            Some(x.replace("M18 6 6 18", &format!("M18 6 6 18{}", " 1".repeat(510)))),
            "is longer than 1024 bytes, more than lsc/ui allows",
        ),
    ];
    for (what, head, changed, want) in refusals {
        let (ok, out, err) = generate(&checkout("refused", head, changed.as_deref()), &["x"]);
        assert!(!ok && out.is_empty(), "{what}: the tool did not refuse:\n{out}{err}");
        assert!(err.contains(want), "{what}: stderr lacks {want:?}:\n{err}");
    }
    let (ok, _, err) = generate(&checkout("name", COMMIT, None), &["X"]);
    assert!(!ok && err.contains("\"X\" is not a lucide file name"), "{err}");
}

/// With `LUCIDE_CHECKOUT` set to a clone of lucide at the tool's tag (its
/// header says how to make one), the tool regenerates every icon it lists
/// and its output is lib/icons/lucide.lsc byte for byte, as the header's
/// `cmp` checks. Unset, as on CI, which clones nothing from
/// GitHub, the test says so and passes having checked nothing.
#[test]
fn the_tool_regenerates_lucide_lsc_from_a_lucide_checkout() {
    let Some(dir) = std::env::var_os("LUCIDE_CHECKOUT") else {
        eprintln!("LUCIDE_CHECKOUT is not set, so lib/icons/lucide.lsc is not regenerated");
        return;
    };
    let dir = PathBuf::from(dir);
    let (ok, out, err) = generate(&dir, &[]);
    assert!(ok, "the tool failed on {}:\n{err}", dir.display());
    let module = std::fs::read_to_string(root().join("lib/icons/lucide.lsc")).unwrap();
    let icons =
        |text: &str| text.lines().filter(|line| comments::directive(line, " icons/").is_some()).count();
    assert_eq!(icons(&out), icons(&module), "the icons the tool wrote");
    assert!(
        out == module,
        "the tool's output differs from lib/icons/lucide.lsc; to see how:\n  lsc run tools/generate-icons.lsc -- {} > /tmp/lucide.lsc\n  diff /tmp/lucide.lsc lib/icons/lucide.lsc",
        dir.display()
    );
}
