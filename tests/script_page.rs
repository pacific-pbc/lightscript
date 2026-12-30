//! `dom.page`, a classic script's reach into its page (the classic script build target,
//! Q2 Option 1), built by `lsc build --target script`:
//!
//! 1. Each compile-time refusal says why: a computed selector, a wide grant (`*`, a tag alone, a
//!    long selector), an ungranted name, an `href` write, `<=`, an event that lists more than `main`,
//!    a bad `event`, and `dom.page` in a file that is not a `.script.lsc`.
//! 2. A drafts-like script (tests/script_target/drafts.script.lsc), built twice in two folders, has the
//!    same bytes, holds no module syntax, and stays within its gzipped size budget (`--nocapture`
//!    prints it).
//! 3. In headless Chrome under CSP: typing then sending leaves the draft storage empty; typing then
//!    leaving the page keeps the draft and the next page restores it; the script's own `dispatch` is
//!    not delivered to its `event`; events that arrive while `event` runs wait their turn in order;
//!    more than 64 waiting end the script with a `ScriptError`; a throw ends it with a
//!    `ScriptError` and the page goes on; a script that writes the attribute, `hidden` or style it
//!    observes is not called for its own write (and, with the page's change made first in the same
//!    task, is still called for the page's), so the page does not freeze.

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn scratch(name: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("script_page").join(format!(
        "{name}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/script_target").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `source` built as `x.js` in `dir`, which is the output of the build, or its error text.
fn build(dir: &Path, name: &str, source: &str, target: &str) -> Result<String, String> {
    std::fs::write(dir.join(name), source).unwrap();
    let out = lsc(dir, &["build", "--target", target, name, "-o", "x"]);
    if !out.status.success() {
        return Err(format!("{}{}", text(&out.stdout), text(&out.stderr)));
    }
    Ok(std::fs::read_to_string(dir.join("x.js")).unwrap())
}

/// A script whose grants are `grants` (one per line) and whose `main` is `body`.
fn script(grants: &[&str], caps: &str, body: &str) -> String {
    let list: Vec<String> = grants.iter().map(|g| format!("  \"{g}\"")).collect();
    format!("const page_grants: List<str> = [\n{}\n]\n\nfn main[{caps}]():\n{body}\n", list.join("\n"))
}

fn refused(name: &str, source: &str, want: &str) {
    let dir = scratch(name);
    match build(&dir, "a.script.lsc", source, "script") {
        Ok(_) => panic!("{name} was not refused"),
        Err(all) => assert!(all.contains(want), "{name}: want {want:?} in:\n{all}"),
    }
}

#[test]
fn a_computed_selector_is_refused() {
    refused(
        "computed",
        &script(
            &["select form.composer"],
            "dom.page",
            "  part = \"form\"\n  _ = dom.page.select(part + \".composer\")",
        ),
        "written in the source",
    );
}

#[test]
fn a_wide_grant_is_refused() {
    let long = format!("select form.{}", "a".repeat(140));
    for (name, grant, want) in [
        ("star", "select *", "reaches every element"),
        ("tag", "select form", "a tag alone"),
        ("descendant", "select body form", "a tag alone"),
        ("child", "select div.box > a", "a tag alone"),
        ("list", "select form.a, input", "a tag alone"),
        ("next", "select div.a + p", "a tag alone"),
        ("later", "select .a ~ p", "a tag alone"),
        ("tab", "select [lang]\\tform", "a tag alone"),
        ("newline", "select div.box\\nform", "a tag alone"),
        ("not", "select a:not(.x)", "a tag alone"),
        ("has", "select div:has(.y)", "a tag alone"),
        ("not-in-list", "select form.a, a:not(.x)", "a tag alone"),
        ("trailing-comma", "select a.b,", "an empty part"),
        ("double-comma", "select a.b,,c.d", "an empty part"),
        ("open-bracket", "select [title", "unclosed or stray"),
        ("open-paren", "select .a:not(.b", "unclosed or stray"),
        ("stray-paren", "select .a)", "unclosed or stray"),
        ("open-quote", "select [title='a]", "unclosed or stray"),
        ("comment", "select a/*.x*/", "a CSS comment"),
        ("comment-in-not", "select .a:not(b/*.x*/)", "a CSS comment"),
        ("long", long.as_str(), "1 to 128 characters"),
    ] {
        refused(name, &script(&[grant], "dom.page", "  _ = dom.page.select(\"form\")"), want);
    }
    refused(
        "href",
        &script(&["select form.a", "write attr href"], "dom.page", "  _ = dom.page.select(\"form.a\")"),
        "never writable",
    );
    refused(
        "href-capitals",
        &script(&["select form.a", "write attr HREF"], "dom.page", "  _ = dom.page.select(\"form.a\")"),
        "never writable",
    );
    refused(
        "onclick-capitals",
        &script(&["select form.a", "write attr OnClick"], "dom.page", "  _ = dom.page.select(\"form.a\")"),
        "never writable",
    );
    // `write attr` is an allow-list: an SVG attribute that takes a URL, an id and the page's own
    // `data-lsc-*` grants are refused like `href`.
    // So are the `data-*` names the page frameworks we know of (htmx, Turbo, Rails UJS, Stimulus,
    // Unpoly, Knockout and Bootstrap 5) load a URL or run code for, in any case. The list is not a
    // proof: another framework's names are not covered.
    for name in [
        "fill",
        "filter",
        "clip-path",
        "cursor",
        "id",
        "data-lsc-host",
        "xlink:href",
        "data-hx-get",
        "DATA-HX-POST",
        "data-turbo",
        "data-turbo-frame",
        "data-method",
        "data-remote",
        "data-url",
        "data-params",
        "data-confirm",
        "data-disable-with",
        "data-controller",
        "data-action",
        "data-up-target",
        "data-loader-url-value",
        "data-cart-id-param",
        "data-chat-result-outlet",
        "data-search-target",
        "data-admin--users-name-value",
        "data-bind",
        "data-bs-toggle",
    ] {
        refused(
            &format!("write-{}", name.replace(':', "-")),
            &script(
                &["select form.a", &format!("write attr {name}")],
                "dom.page",
                "  _ = dom.page.select(\"form.a\")",
            ),
            "never writable",
        );
    }
    refused(
        "space-inside",
        &script(&["select  form.a"], "dom.page", "  _ = dom.page.select(\" form.a\")"),
        "no space before or after",
    );
    refused(
        "space-after",
        &script(&["select form.a "], "dom.page", "  _ = dom.page.select(\"form.a \")"),
        "no space before or after",
    );
    refused(
        "storage-prefix-itself",
        &script(&["storage app.draft."], "storage.local", "  _ = storage.local.get(\"app.draft.\")"),
        "granted",
    );
    refused(
        "onclick",
        &script(&["select form.a", "write attr onclick"], "dom.page", "  _ = dom.page.select(\"form.a\")"),
        "never writable",
    );
    refused(
        "make-script",
        &script(&["select form.a", "make script"], "dom.page", "  _ = dom.page.select(\"form.a\")"),
        "a script may not make",
    );
}

#[test]
fn an_ungranted_name_is_refused() {
    refused(
        "select",
        &script(&["select form.a"], "dom.page", "  _ = dom.page.select(\"form.b\")"),
        "is not granted",
    );
    refused(
        "attr",
        &script(
            &["select form.a"],
            "dom.page",
            "  forms = dom.page.select(\"form.a\")\n  n = forms.get(0) ?: return\n  _ = dom.page.attr(n, \"title\")",
        ),
        "is not granted",
    );
    refused(
        "style",
        &script(
            &["select form.a"],
            "dom.page",
            "  forms = dom.page.select(\"form.a\")\n  n = forms.get(0) ?: return\n  dom.page.setStyle(n, \"color\", \"red\")",
        ),
        "is not granted",
    );
    refused(
        "value",
        &script(
            &["select form.a"],
            "dom.page",
            "  forms = dom.page.select(\"form.a\")\n  n = forms.get(0) ?: return\n  _ = dom.page.value(n)",
        ),
        "needs the grant",
    );
    refused(
        "storage",
        &script(&["storage app.draft."], "storage.local", "  _ = storage.local.get(\"other.key\")"),
        "granted",
    );
    refused("no-cap", &script(&["select form.a"], "clock", "  _ = dom.page.select(\"form.a\")"), "dom.page");
}

#[test]
fn a_script_may_not_wait_or_list_more_than_main() {
    refused(
        "wait",
        &script(
            &["storage app.draft."],
            "storage.local",
            "  v <= storage.local.get(\"app.draft.a\")\n  _ = v",
        ),
        "may not wait",
    );
    let header = "const page_grants: List<str> = [\n  \"select form.a\"\n  \"listen input\"\n]\n\nstruct State:\n  n: int = 0\n\n";
    refused(
        "event-caps",
        &format!(
            "{header}fn main[dom.page]() -> State:\n  State()\n\npub fn event[dom.page, storage.local](mut s: State, e: script.Event):\n  now s.n = 1\n"
        ),
        "`event` lists",
    );
    refused(
        "event-clock",
        &format!(
            "{header}fn main[dom.page, clock]() -> State:\n  State()\n\npub fn event[dom.page, clock](mut s: State, e: script.Event):\n  now s.n = 1\n"
        ),
        "only `dom.page` and `storage.local`",
    );
    refused(
        "event-shape",
        &format!(
            "{header}fn main[dom.page]() -> State:\n  State()\n\npub fn event[dom.page](mut s: State, e: str):\n  now s.n = 1\n"
        ),
        "script.Event",
    );
    refused(
        "main-state",
        &format!(
            "{header}fn main[dom.page]():\n  pass\n\npub fn event[dom.page](mut s: State, e: script.Event):\n  now s.n = 1\n"
        ),
        "returns its `State`",
    );
}

#[test]
fn dom_page_is_for_classic_scripts() {
    let source = script(&["select form.a"], "dom.page", "  _ = dom.page.select(\"form.a\")");
    let dir = scratch("elsewhere");
    for (name, target, want) in [("a.js.lsc", "js", "x.script.lsc"), ("a.dom.lsc", "dom", "x.script.lsc")] {
        match build(&dir, name, &source, target) {
            Ok(_) => panic!("{name} built"),
            Err(all) => assert!(all.contains(want), "{name}: want {want:?} in:\n{all}"),
        }
    }
}

#[test]
fn a_js_lsc_file_a_script_imports_may_not_list_dom_page() {
    let dir = scratch("js-import");
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/two.js.lsc"), "pub fn two[dom.page]() -> int:\n  2\n").unwrap();
    let source = "import util\n\nfn main[dom.page]():\n  _ = util.two()\n";
    match build(&dir, "entry.script.lsc", source, "script") {
        Ok(_) => panic!("a .js.lsc file listing dom.page was imported"),
        Err(all) => assert!(
            all.contains("lists `dom.page`, which a `.js.lsc` file may not"),
            "want the imported-file refusal in:\n{all}"
        ),
    }
}

#[test]
fn a_script_listing_dom_or_storage_is_pointed_at_the_page_capabilities() {
    for caps in ["dom", "storage"] {
        let source = script(&["select form.a"], caps, "  _ = 1");
        let dir = scratch(&format!("lists-{caps}"));
        match build(&dir, "a.script.lsc", &source, "script") {
            Ok(_) => panic!("a script listing {caps} built"),
            Err(all) => {
                for want in ["a script reaches its page with `dom.page`", "`dom.page` and `storage.local`"] {
                    assert!(all.contains(want), "{caps}: want {want:?} in:\n{all}");
                }
            }
        }
    }
}

fn gzipped(bytes: &[u8]) -> usize {
    let mut child = Command::new("gzip")
        .args(["-9", "-c"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("gzip");
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap().stdout.len()
}

/// The drafts-like script's gzipped budget, in bytes: 7,850, 25% over the 6,278 measured (22,298 raw) on Dec 3, 2026 (recorded with
/// its measured size). A budget that trips is a decision to make, not a number to raise.
const DRAFTS_BUDGET: usize = 7_850;

#[test]
fn the_drafts_like_script_builds_the_same_in_two_folders_and_fits_its_budget() {
    let source = fixture("drafts.script.lsc");
    let (one, two) = (scratch("drafts-one"), scratch("drafts-two/deeper"));
    let js_one = build(&one, "drafts.script.lsc", &source, "script").unwrap_or_else(|e| panic!("{e}"));
    let js_two = build(&two, "drafts.script.lsc", &source, "script").unwrap_or_else(|e| panic!("{e}"));
    assert!(js_one == js_two, "the bytes differ between folders");
    assert!(
        std::fs::read(one.join("x.script.sha256")).unwrap()
            == std::fs::read(two.join("x.script.sha256")).unwrap()
    );
    for line in js_one.lines() {
        assert!(!line.starts_with("import ") && !line.starts_with("export "), "module syntax: {line}");
    }
    assert!(!js_one.contains("eval(") && !js_one.contains("Function("));
    let gz = gzipped(js_one.as_bytes());
    println!("drafts.script.lsc: {} bytes raw, {gz} bytes gzipped (budget {DRAFTS_BUDGET})", js_one.len());
    assert!(gz <= DRAFTS_BUDGET, "{gz} gzipped bytes is over {DRAFTS_BUDGET}");
}

// ---- headless Chrome ----

/// The probe: first on the page, it records `console.error` and `console.log` lines as
/// `data-log` on the root, and lets a test hook the page's own `value` setter.
const PROBE: &str = r#"(function () {
  var r = document.documentElement;
  function log() {
    r.setAttribute('data-log', (r.getAttribute('data-log') || '') + Array.prototype.join.call(arguments, ' ') + ';');
  }
  console.log = function () { log.apply(null, arguments); };
  console.error = function () { log.apply(null, ['E:' + Array.prototype.join.call(arguments, ' ')]); };
  window.addEventListener('error', function (e) { log('window-error ' + e.message); });
  var n = Number(r.getAttribute('data-burst') || '0');
  if (n > 0) {
    var d = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value');
    Object.defineProperty(HTMLTextAreaElement.prototype, 'value', {
      configurable: true,
      get: d.get,
      set: function (v) {
        d.set.call(this, v);
        if (v === 'trigger') for (var i = 0; i < n; i++) this.dispatchEvent(new Event('input', { bubbles: true }));
      },
    });
  }
})();
"#;

fn run_chrome(dir: &Path, page: &str) -> Option<String> {
    let chrome_path = chrome::chrome()?;
    let run = chrome::retry_output_without_sandbox(|sandbox| {
        chrome::chrome_dump_page_with(&chrome_path, dir, page, sandbox, &["--virtual-time-budget=5000"])
    });
    let out = text(&run.stdout);
    let stderr = text(&run.stderr);
    assert!(run.status.success() || !out.is_empty(), "chrome failed:\n{stderr}");
    Some(out)
}

/// A page with CSP `script-src 'self'`, the probe, `x.js` deferred, and `driver.js` (the test's
/// own actions, run at DOMContentLoaded's end) over `body`.
fn page(root_attrs: &str, body: &str, driver: &str) -> (String, String) {
    let html = format!(
        "<!doctype html>\n<html {root_attrs}><head><meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'self'\">\n<script src=\"probe.js\"></script>\n<script src=\"x.js\" defer></script>\n<script src=\"driver.js\" defer></script>\n</head><body>{body}</body></html>\n"
    );
    (html, driver.to_string())
}

/// Builds `source`, writes the page and runs it. None where Chrome is skipped.
fn dumped(name: &str, source: &str, root_attrs: &str, body: &str, driver: &str) -> Option<String> {
    let dir = scratch(name);
    build(&dir, "x.script.lsc", source, "script").unwrap_or_else(|e| panic!("build failed:\n{e}"));
    std::fs::write(dir.join("probe.js"), PROBE).unwrap();
    let (html, driver) = page(root_attrs, body, driver);
    std::fs::write(dir.join("page.html"), html).unwrap();
    std::fs::write(dir.join("driver.js"), driver).unwrap();
    let out = run_chrome(&dir, "page.html");
    if out.is_none() {
        eprintln!("LSC_SKIP_CHROME=1: the dom.page Chrome test is skipped");
    }
    out
}

const COMPOSER: &str = "<form class=\"composer\" onsubmit=\"return false\"><textarea class=\"composer-input\"></textarea></form>\n<div id=\"out\"></div>";

const TYPE: &str = r#"
var box = document.querySelector('textarea');
function type(t) { box.value = t; box.dispatchEvent(new Event('input', { bubbles: true })); }
function keys() {
  var out = [];
  for (var i = 0; i < localStorage.length; i++) out.push(localStorage.key(i));
  return out.join(',');
}
"#;

#[test]
fn typing_then_sending_leaves_no_draft_in_storage() {
    let driver = format!(
        "{TYPE}\nlocalStorage.clear(); type('hello'); var kept = localStorage.getItem('app.draft.main');\n\
         document.querySelector('form').dispatchEvent(new Event('submit', {{ bubbles: true, cancelable: true }}));\n\
         console.log('kept=' + kept + ' after=[' + keys() + ']');"
    );
    let Some(dom) = dumped("send", &fixture("drafts.script.lsc"), "", COMPOSER, &driver) else { return };
    assert!(dom.contains("kept=hello after=[]"), "{dom}");
}

#[test]
fn typing_then_leaving_keeps_the_draft_and_the_next_page_restores_it() {
    let Some(chrome_path) = chrome::chrome() else { return };
    let dir = scratch("navigate");
    build(&dir, "x.script.lsc", &fixture("drafts.script.lsc"), "script").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("probe.js"), PROBE).unwrap();
    let first = format!(
        "{TYPE}\ntype('half a sentence'); setTimeout(function () {{ location.href = 'page2.html'; }}, 50);"
    );
    let second = format!("{TYPE}\nconsole.log('restored=' + box.value);");
    let (html, _) = page("", COMPOSER, "");
    std::fs::write(dir.join("page.html"), html.replace("driver.js", "first.js")).unwrap();
    std::fs::write(dir.join("page2.html"), html.replace("driver.js", "second.js")).unwrap();
    std::fs::write(dir.join("first.js"), first).unwrap();
    std::fs::write(dir.join("second.js"), second).unwrap();
    let _ = chrome_path;
    let dom = run_chrome(&dir, "page.html").unwrap();
    assert!(dom.contains("restored=half a sentence"), "{dom}");
}

/// A script that counts the `input` events it is given in `#out`, and asks for one of its own
/// with `dispatch` on the first.
const COUNTER_HEAD: &str = "const page_grants: List<str> = [\n  \"select textarea.composer-input\"\n  \"select #out\"\n  \"listen input\"\n  \"dispatch input\"\n  \"read text\"\n  \"write text\"\n  \"write value\"\n]\n\nstruct State:\n  box: int = -1\n  out: int = -1\n  n: int = 0\n\nfn main[dom.page]() -> State:\n  boxes = dom.page.select(\"textarea.composer-input\")\n  outs = dom.page.select(\"#out\")\n  box = boxes.get(0) ?: return State()\n  out = outs.get(0) ?: return State()\n  dom.page.listen(box, \"input\")\n  State(box: box, out: out)\n\n";

#[test]
fn the_scripts_own_dispatch_is_not_delivered_to_its_event() {
    let source = format!(
        "{COUNTER_HEAD}pub fn event[dom.page](mut s: State, e: script.Event):\n  now s.n = s.n.add(1, saturate)\n  dom.page.dispatch(s.box, \"input\")\n  dom.page.setText(s.out, f'n=${{s.n}} trusted=${{e.trusted}}')\n"
    );
    let driver =
        format!("{TYPE}\ntype('x'); console.log('out=' + document.getElementById('out').textContent);");
    let Some(dom) = dumped("self", &source, "", COMPOSER, &driver) else { return };
    // The page's own `input` is delivered (n=1) and the script's dispatch is not (never n=2); a
    // script event is not trusted.
    assert!(dom.contains("out=n=1 trusted=false"), "{dom}");
}

fn ordered_source() -> String {
    format!(
        "{COUNTER_HEAD}pub fn event[dom.page](mut s: State, e: script.Event):\n  now s.n = s.n.add(1, saturate)\n  n = s.n\n  dom.page.setText(s.out, dom.page.text(s.out) + f'start${{n}} ')\n  if n == 1:\n    dom.page.setValue(s.box, \"trigger\")\n  dom.page.setText(s.out, dom.page.text(s.out) + f'end${{n}} ')\n"
    )
}

#[test]
fn events_that_arrive_during_a_call_wait_their_turn_in_order() {
    let driver =
        format!("{TYPE}\ntype('x'); console.log('out=' + document.getElementById('out').textContent);");
    let Some(dom) = dumped("queue", &ordered_source(), "data-burst=\"2\"", COMPOSER, &driver) else { return };
    assert!(dom.contains("out=start1 end1 start2 end2 start3 end3 "), "{dom}");
}

#[test]
fn sixty_four_waiting_events_are_delivered() {
    let driver =
        format!("{TYPE}\ntype('x'); console.log('out=' + document.getElementById('out').textContent);");
    let Some(dom) = dumped("burst-64", &ordered_source(), "data-burst=\"64\"", COMPOSER, &driver) else {
        return;
    };
    assert!(!dom.contains("ScriptError"), "{dom}");
    // The first input and the 64 it caused: 65 calls in order.
    assert!(dom.contains("start65 end65 "), "{dom}");
}

#[test]
fn the_sixty_fifth_waiting_event_ends_the_script() {
    let driver =
        format!("{TYPE}\ntype('x'); console.log('out=' + document.getElementById('out').textContent);");
    let Some(dom) = dumped("burst-65", &ordered_source(), "data-burst=\"65\"", COMPOSER, &driver) else {
        return;
    };
    assert!(dom.contains("E:ScriptError: "), "{dom}");
    assert!(dom.contains("event queue"), "{dom}");
    // The call that was running finished; the waiting events were dropped.
    assert!(dom.contains("start1 end1 "), "{dom}");
    assert!(!dom.contains("start2 "), "{dom}");
}

#[test]
fn a_throw_in_event_ends_the_instance_and_the_page_goes_on() {
    let source = format!(
        "{COUNTER_HEAD}pub fn event[dom.page](mut s: State, e: script.Event):\n  now s.n = s.n.add(1, saturate)\n  dom.page.setText(s.out, f'n=${{s.n}}')\n  if s.n == 2:\n    print(f'${{deep(2000000000)}}')\n\nfn deep(n: int in 0..2000000000) -> int:\n  if n == 0: return 0\n  deep(n - 1).add(1, saturate)\n"
    );
    let driver = format!(
        "{TYPE}\ntype('a'); type('b'); type('c'); document.title = 'page-went-on';\n\
         console.log('out=' + document.getElementById('out').textContent);"
    );
    let Some(dom) = dumped("throw", &source, "", COMPOSER, &driver) else { return };
    assert!(dom.contains("E:ScriptError: "), "{dom}");
    // The third input is not delivered: the instance ended at the second.
    assert!(dom.contains("out=n=2"), "{dom}");
    assert!(dom.contains("page-went-on"), "{dom}");
}

/// Builds `source`, replaces `from` with `to` in the built `x.js` (a run-time edit of a grant),
/// and runs the page. None where Chrome is skipped.
fn dumped_edited(name: &str, source: &str, from: &str, to: &str, body: &str, driver: &str) -> Option<String> {
    let dir = scratch(name);
    let js = build(&dir, "x.script.lsc", source, "script").unwrap_or_else(|e| panic!("build failed:\n{e}"));
    assert!(js.contains(from), "the built script holds {from}");
    std::fs::write(dir.join("x.js"), js.replace(from, to)).unwrap();
    std::fs::write(dir.join("probe.js"), PROBE).unwrap();
    let (html, driver) = page("", body, driver);
    std::fs::write(dir.join("page.html"), html).unwrap();
    std::fs::write(dir.join("driver.js"), driver).unwrap();
    run_chrome(&dir, "page.html")
}

const OPS_BODY: &str = "<div id=\"out\"><span class=\"mark\" data-k=\"v\">m</span></div>";

fn ops_source() -> String {
    "const page_grants: List<str> = [\n  \"select #out\"\n  \"within span.mark\"\n  \"read attr data-k\"\n  \"write attr title\"\n  \"write hidden\"\n  \"write style flex\"\n  \"write text\"\n  \"make strong\"\n  \"make #text\"\n  \"observe aria-busy\"\n]\n\nstruct State:\n  out: int = -1\n\nfn main[dom.page]() -> State:\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return State()\n  marks = dom.page.within(out, \"span.mark\")\n  mark = marks.get(0) ?: return State()\n  k = dom.page.attr(mark, \"data-k\") ?: \"none\"\n  dom.page.setAttr(mark, \"title\", f'k=${k}')\n  near = dom.page.closest(mark, \"span.mark\") ?: -1\n  dom.page.setHidden(near, true)\n  dom.page.setStyle(out, \"flex\", \"1\")\n  strong = dom.page.make(\"strong\", \"bold\")\n  dom.page.append(out, strong)\n  tail = dom.page.make(\"#text\", \"!tail\")\n  dom.page.append(out, tail)\n  _ = dom.page.observe(out, \"aria-busy\")\n  State(out: out)\n\npub fn event[dom.page](mut s: State, e: script.Event):\n  dom.page.setText(s.out, f'seen ${e.kind} ${e.name} trusted=${e.trusted}')\n".to_string()
}

#[test]
fn closest_attr_setattr_sethidden_setstyle_make_append_and_observe_run() {
    let driver = "var out = document.getElementById('out'); var mark = out.querySelector('span.mark');\n\
        console.log('title=' + mark.title + ' hidden=' + mark.hidden + ' flex=' + (out.style.flex !== '') + ' tail=' + out.lastChild.textContent + ' strong=' + out.querySelector('strong').textContent);\n\
        out.setAttribute('aria-busy', 'true');\n\
        setTimeout(function () { console.log('after=' + out.textContent); }, 50);";
    let Some(dom) = dumped("ops", &ops_source(), "", OPS_BODY, driver) else { return };
    assert!(!dom.contains("ScriptError"), "{dom}");
    assert!(dom.contains("title=k=v hidden=true flex=true tail=!tail strong=bold"), "{dom}");
    assert!(dom.contains("after=seen attribute aria-busy trusted=true"), "{dom}");
}

#[test]
fn a_script_that_writes_the_attribute_it_observes_is_not_called_for_its_own_write() {
    let source = "const page_grants: List<str> = [\n  \"select #out\"\n  \"observe aria-busy\"\n  \"write attr aria-busy\"\n  \"write text\"\n]\n\nstruct State:\n  out: int = -1\n  n: int = 0\n\nfn main[dom.page]() -> State:\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return State()\n  _ = dom.page.observe(out, \"aria-busy\")\n  State(out: out)\n\npub fn event[dom.page](mut s: State, e: script.Event):\n  now s.n = s.n.add(1, saturate)\n  dom.page.setAttr(s.out, \"aria-busy\", \"seen\")\n  dom.page.setText(s.out, f'calls=${s.n}')\n".to_string();
    let driver = "var out = document.getElementById('out');\n\
        out.setAttribute('aria-busy', 'true');\n\
        setTimeout(function () { console.log('after=' + out.textContent + ' busy=' + out.getAttribute('aria-busy')); }, 100);";
    let Some(dom) = dumped("own-write", &source, "", OPS_BODY, driver) else { return };
    assert!(!dom.contains("ScriptError"), "{dom}");
    assert!(dom.contains("after=calls=1 busy=seen"), "{dom}");
}

/// A script that listens for `input`, observes `watched` on `#out`, logs each event's kind into
/// `#out`, and on `input` makes the `write` of its own to what it observes. Run with a change of the
/// page's own, made in the same task as the `input`: the page's record is delivered, the script's is
/// not.
fn own_write_then_page_record(name: &str, watched: &str, write_grant: &str, write: &str, page: &str) {
    let source = "const page_grants: List<str> = [\n  \"select textarea.composer-input\"\n  \"select #out\"\n  \"listen input\"\n  \"observe WATCHED\"\n  \"read text\"\n  \"write text\"\n  \"WRITE_GRANT\"\n]\n\nstruct State:\n  box: int = -1\n  out: int = -1\n\nfn main[dom.page]() -> State:\n  boxes = dom.page.select(\"textarea.composer-input\")\n  outs = dom.page.select(\"#out\")\n  box = boxes.get(0) ?: return State()\n  out = outs.get(0) ?: return State()\n  dom.page.listen(box, \"input\")\n  _ = dom.page.observe(out, \"WATCHED\")\n  State(box: box, out: out)\n\npub fn event[dom.page](mut s: State, e: script.Event):\n  dom.page.setText(s.out, dom.page.text(s.out) + f'${e.kind},')\n  if e.kind == \"input\":\n    WRITE\n"
        .replace("WATCHED", watched)
        .replace("WRITE_GRANT", write_grant)
        .replace("WRITE", write);
    let driver = format!(
        "{TYPE}\nvar out = document.getElementById('out');\n{page}\ntype('x');\n\
         setTimeout(function () {{ console.log('log=' + out.textContent); }}, 100);"
    );
    let Some(dom) = dumped(name, &source, "", COMPOSER, &driver) else { return };
    assert!(!dom.contains("ScriptError"), "{dom}");
    assert!(dom.contains("log=input,attribute,"), "{dom}");
    assert!(!dom.contains("attribute,attribute"), "{dom}");
}

#[test]
fn an_own_attr_write_drops_its_record_but_not_the_pages_earlier_one() {
    own_write_then_page_record(
        "own-attr",
        "aria-busy",
        "write attr aria-busy",
        "dom.page.setAttr(s.out, \"aria-busy\", \"seen\")",
        "out.setAttribute('aria-busy', 'page');",
    );
}

#[test]
fn an_own_hidden_write_drops_its_record_but_not_the_pages_earlier_one() {
    own_write_then_page_record(
        "own-hidden",
        "hidden",
        "write hidden",
        "dom.page.setHidden(s.out, true)",
        "out.hidden = true;",
    );
}

#[test]
fn an_own_style_write_drops_its_record_but_not_the_pages_earlier_one() {
    own_write_then_page_record(
        "own-style",
        "style",
        "write style flex",
        "dom.page.setStyle(s.out, \"flex\", \"2\")",
        "out.style.flex = '1';",
    );
}

#[test]
fn a_membrane_call_that_the_grants_refuse_is_a_sandbox_error() {
    // The grants are baked into the file: a run-time edit of one in the built script is refused by
    // the membrane, which checks again what the compiler checked.
    let Some(dom) =
        dumped_edited("sandbox", &ops_source(), "select: [\"#out\"]", "select: [\"#zzz\"]", OPS_BODY, "")
    else {
        return;
    };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("select #out is not granted"), "{dom}");
}

#[test]
fn a_query_over_512_matches_is_a_sandbox_error_that_names_the_count() {
    let source = "const page_grants: List<str> = [\n  \"select li.row\"\n]\n\nfn main[dom.page]():\n  rows = dom.page.select(\"li.row\")\n  print(f'rows=${rows.length()}')\n".to_string();
    let rows = |n: usize| format!("<ul>{}</ul>", "<li class=\"row\"></li>".repeat(n));
    let Some(dom) = dumped("rows-512", &source, "", &rows(512), "") else { return };
    assert!(dom.contains("rows=512"), "{dom}");
    assert!(!dom.contains("ScriptError"), "{dom}");
    let Some(dom) = dumped("rows-513", &source, "", &rows(513), "") else { return };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("select li.row matches 513 elements"), "{dom}");
}

/// What the allow-list and the selector rule still take: a selector whose last compound has a
/// class, an id or an attribute, `within` by a tag alone, and the allowed attribute names.
#[test]
fn narrow_selectors_and_allowed_attributes_build() {
    let dir = scratch("narrow-ok");
    let source = script(
        &[
            "select body form.a",
            "select div > [data-slot]",
            "select #main input.x, form#f",
            "select [title='a b']",
            "select [class~=x]",
            "select a[title='x > y, z']",
            "select .a:not(.b)",
            "select :is(.a, .b) p.c",
            "select form.a , input.b",
            "within input",
            "write attr class",
            "write attr aria-label",
            "write attr data-draft-mark",
            "write attr tabindex",
            "write attr data-history",
            "write attr data-hint",
            "write attr data-upper",
            "write attr data-valued",
            "write attr data-binder",
            "write attr data-value",
            "write attr data-param",
            "write attr data-outlet",
            "write attr data-target",
            "write attr data-x-value",
        ],
        "dom.page",
        "  _ = dom.page.select(\"body form.a\")",
    );
    if let Err(e) = build(&dir, "a.script.lsc", &source, "script") {
        panic!("a narrow script was refused:\n{e}");
    }
}

/// The membrane holds the same allow-list at run time: a built script whose baked grant is edited
/// to `attr:fill` still cannot write `fill`.
#[test]
fn the_membrane_refuses_an_attribute_outside_the_allow_list_whatever_the_grants() {
    let source = "const page_grants: List<str> = [\n  \"select #out\"\n  \"write attr data-zq\"\n]\n\nfn main[dom.page]():\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return\n  dom.page.setAttr(out, \"data-zq\", \"url(#x)\")\n".to_string();
    let Some(dom) = dumped_edited("membrane-fill", &source, "data-zq", "fill", "<p id=\"out\">x</p>", "")
    else {
        return;
    };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("writing attribute fill is not granted"), "{dom}");
    assert!(!dom.contains("fill=\""), "{dom}");
}

/// The membrane's `data-` branch: a built script whose grant and call are edited to the page's own
/// `data-lsc-*`, to a `data-` name with a byte outside `a-z 0-9 -`, or to a name htmx or Stimulus
/// acts on (`data-action`, a value attribute), still cannot write it.
#[test]
fn the_membrane_refuses_a_data_lsc_or_odd_data_name_whatever_the_grants() {
    let source = "const page_grants: List<str> = [\n  \"select #out\"\n  \"write attr data-zq\"\n]\n\nfn main[dom.page]():\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return\n  dom.page.setAttr(out, \"data-zq\", \"x\")\n".to_string();
    for (i, name) in [
        "data-lsc-zq",
        "data-z_q",
        "data-hx-get",
        "data-action",
        "data-loader-url-value",
        "data-search-target",
    ]
    .iter()
    .enumerate()
    {
        let Some(dom) =
            dumped_edited(&format!("membrane-data-{i}"), &source, "data-zq", name, "<p id=\"out\">x</p>", "")
        else {
            return;
        };
        assert!(dom.contains("E:ScriptError: SandboxError"), "{name}: {dom}");
        assert!(dom.contains(&format!("writing attribute {name} is not granted")), "{name}: {dom}");
        assert!(!dom.contains(&format!("{name}=\"")), "{name}: {dom}");
    }
}

/// A `<style>` or `<script>` runs its text, so no script writes text into one: `setText` on the
/// page's own `<style>` and `append` of a made text node into it are sandbox errors, and the style
/// keeps its text.
#[test]
fn set_text_and_append_write_nothing_into_a_style_element() {
    let page = "<style id=\"theme\">p{color:green}</style><p id=\"out\">x</p>";
    let set = "const page_grants: List<str> = [\n  \"select style#theme\"\n  \"write text\"\n]\n\nfn main[dom.page]():\n  styles = dom.page.select(\"style#theme\")\n  s = styles.get(0) ?: return\n  dom.page.setText(s, \"p{display:none}\")\n".to_string();
    let Some(dom) = dumped("style-settext", &set, "", page, "") else { return };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("setText writes no text into a style or script element"), "{dom}");
    assert!(!dom.contains("display:none"), "{dom}");
    assert!(dom.contains("p{color:green}"), "{dom}");
    let append = "const page_grants: List<str> = [\n  \"select style#theme\"\n  \"make #text\"\n]\n\nfn main[dom.page]():\n  styles = dom.page.select(\"style#theme\")\n  s = styles.get(0) ?: return\n  t = dom.page.make(\"#text\", \"p{display:none}\")\n  dom.page.append(s, t)\n".to_string();
    let Some(dom) = dumped("style-append", &append, "", page, "") else { return };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("append puts nothing into a style or script element"), "{dom}");
    assert!(!dom.contains("display:none"), "{dom}");
    assert!(dom.contains("p{color:green}"), "{dom}");
}

/// `setText` on a text node the script holds is refused once the page has moved that node into a
/// `<style>`: the membrane looks at the text node's parent at the time of the write.
#[test]
fn set_text_on_a_held_text_node_moved_into_a_style_is_refused() {
    let page =
        "<style id=\"theme\">p{color:green}</style><p id=\"out\">x</p><textarea class=\"box\"></textarea>";
    let source = "const page_grants: List<str> = [\n  \"select #out\"\n  \"select textarea.box\"\n  \"listen input\"\n  \"make #text\"\n  \"write text\"\n]\n\nstruct State:\n  t: int = -1\n\nfn main[dom.page]() -> State:\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return State()\n  boxes = dom.page.select(\"textarea.box\")\n  box = boxes.get(0) ?: return State()\n  dom.page.listen(box, \"input\")\n  t = dom.page.make(\"#text\", \"held\")\n  dom.page.append(out, t)\n  State(t: t)\n\npub fn event[dom.page](mut s: State, e: script.Event):\n  dom.page.setText(s.t, \"p{display:none}\")\n".to_string();
    let driver = "document.getElementById('theme').appendChild(document.getElementById('out').lastChild);\n\
                  document.querySelector('textarea.box').dispatchEvent(new Event('input', { bubbles: true }));";
    let Some(dom) = dumped("style-moved-text", &source, "", page, driver) else { return };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("setText writes no text into a style or script element"), "{dom}");
    assert!(!dom.contains("display:none"), "{dom}");
}

/// A page `<script>` runs its text too: `setText` on one is refused like a `<style>`.
#[test]
fn set_text_writes_nothing_into_a_script_element() {
    let page = "<script id=\"data\" type=\"text/plain\">kept</script><p id=\"out\">x</p>";
    let source = "const page_grants: List<str> = [\n  \"select script#data\"\n  \"write text\"\n]\n\nfn main[dom.page]():\n  found = dom.page.select(\"script#data\")\n  n = found.get(0) ?: return\n  dom.page.setText(n, \"alert(1)\")\n".to_string();
    let Some(dom) = dumped("script-settext", &source, "", page, "") else { return };
    assert!(dom.contains("E:ScriptError: SandboxError"), "{dom}");
    assert!(dom.contains("setText writes no text into a style or script element"), "{dom}");
    assert!(dom.contains("kept"), "{dom}");
}

/// A style value that could load something is a sandbox error, whatever the granted property:
/// `url()` and the other functions that take a URL, in any case, and a backslash, which CSS reads
/// as an escape.
#[test]
fn set_style_refuses_a_value_that_loads_a_url() {
    for (i, value) in
        ["url(https://evil.test/a.png)", "IMAGE-SET(\\\"a.png\\\" 1x)", "\\\\75 rl(a.png)"].iter().enumerate()
    {
        let source = format!(
            "const page_grants: List<str> = [\n  \"select #out\"\n  \"write style background-image\"\n]\n\nfn main[dom.page]():\n  outs = dom.page.select(\"#out\")\n  out = outs.get(0) ?: return\n  dom.page.setStyle(out, \"background-image\", \"{value}\")\n"
        );
        let Some(dom) = dumped(&format!("style-url-{i}"), &source, "", "<p id=\"out\">x</p>", "") else {
            return;
        };
        assert!(dom.contains("E:ScriptError: SandboxError"), "{value}: {dom}");
        assert!(dom.contains("a style value loads nothing"), "{value}: {dom}");
    }
}
