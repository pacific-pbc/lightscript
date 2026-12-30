//! `dom.read`, a callable's read-only view of the page's document:
//! 1. A page (`--target dom` without `--callable`) that lists `dom.read`
//!    does not build, and the error says it is for callables.
//! 2. The runtime's functions (compiler/lsc/carried/jsgen-runtime-domread.js)
//!    read a page in headless Chrome as the doc says: `$domReadAll` keeps at
//!    most 512 nodes and counts the rest in `dropped`; `$domReadText` cuts at
//!    64 Ki code units, never through a surrogate pair, and says
//!    `clipped`; `$domReadValue` reads the live `.value` of an input, a textarea
//!    and a select (not the attribute), clipped alike, and null for a div or a
//!    text node, with the value and `localName` getters replaced after load;
//!    `attr`, `matches`, `closest` (from a text node's parent
//!    up), `has` (false for a text node) and `inView` (a text node by its
//!    parent's line boxes); and a page script that, after the runtime
//!    loaded, replaces `Element.prototype.matches`,
//!    `Document.prototype.querySelectorAll`, `NodeList`'s `length`,
//!    `DOMRectReadOnly`'s getters and `Element[Symbol.hasInstance]` changes
//!    nothing it reads. The page stands in for the
//!    two runtime pieces the file uses, `$apply` and `$Struct`, and drives
//!    the functions through `Runtime.evaluate` (a callable
//!    that lists `dom.read` builds: tests/callable_target.rs).
//! 3. The parts `dom.read` has apart from `--callable`: `dom.read`'s types are the `dom`
//!    target's alone, a `dom.Node` compares with nothing, an unknown
//!    operation names the surface, and `is dom.Node` carries the runtime.
//!
//! 4. The events part: `$domReadWatch` installs one observer and four
//!    listeners (a second call changes nothing) that hand the frame each mutation
//!    batch, the window's own focus and blur (not an element's bubbling focus), a
//!    visibility change and `pagehide`; `$domReadAfter` sets timers (1 to 300,000
//!    ms, at most 64 live, a tag set again replaces its timer) and `$domReadCancel`
//!    clears one; `$domReadUnwatch` removes it all and says 0 are left, after which
//!    nothing reaches the frame; `$domReadCleanup` clears the timers too and closes
//!    the part to `watch` and `after`; and the status reads.
//!
//! The surface itself (the operations are the doc's list) is
//! compiler/lsc/domread.test.lsc's.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::Cdp;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long the page may take, start to finish, on a loaded host.
const LIMIT: Duration = Duration::from_secs(90);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_page_that_lists_dom_read_does_not_build() {
    let dir = scratch("callable_domread_page");
    std::fs::write(
        dir.join("look.dom.lsc"),
        "fn look[dom.read]() -> int:\n  found = dom.read.all(\"p\")\n  found.dropped\n\nfn main[dom.read]():\n  _ = look()\n",
    )
    .unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_FIX", "off")
        .args(["build", "look.dom.lsc", "--target", "dom", "-o", "look"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "a page that lists dom.read built:\n{stderr}");
    assert!(
        stderr.contains("dom.read is for callables (--callable)"),
        "the refusal does not say dom.read is for callables:\n{stderr}"
    );
}

/// Builds `source` as `file` for `target` in a folder of its own: the
/// build's status, stderr and, where it built, the JS it wrote.
fn build_as(name: &str, file: &str, target: &str, source: &str) -> (bool, String, String) {
    let dir = scratch(name);
    std::fs::write(dir.join(file), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_FIX", "off")
        .args(["build", "--dev", file, "--target", target, "-o", "out"])
        .output()
        .unwrap();
    let mut js = String::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "js" || ext == "mjs" {
            js.push_str(&std::fs::read_to_string(&path).unwrap());
        }
    }
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned(), js)
}

/// The parts of `dom.read` apart from a callable's own use of it: its types
/// are the `dom` target's alone, a `dom.Node`
/// compares with nothing, an unknown operation names the surface, and an
/// `is dom.Node` test carries the runtime's captured `Node` (it tests
/// `instanceof $domReadNode`, never the live global).
#[test]
fn dom_reads_types_are_the_dom_targets_and_hold_their_rules() {
    let (ok, stderr, _) = build_as(
        "domread_node_target",
        "f.lsc",
        "node",
        "fn f(n: dom.Node) -> int:\n  0\n\nfn main():\n  pass\n",
    );
    assert!(!ok, "`dom.Node` built for node:\n{stderr}");
    assert!(stderr.contains("`dom.Node` is `dom.read`'s"), "node's refusal of `dom.Node`:\n{stderr}");
    let (ok, stderr, _) = build_as(
        "domread_found_native",
        "f.lsc",
        "x86_64-linux",
        "fn f(n: dom.Found) -> int:\n  n.dropped\n\nfn main():\n  pass\n",
    );
    assert!(
        !ok && stderr.contains("`dom.Found` is `dom.read`'s"),
        "x86_64-linux's refusal of `dom.Found`:\n{stderr}"
    );
    let (ok, stderr, _) = build_as(
        "domread_compare",
        "f.dom.lsc",
        "dom",
        "fn same(a: dom.Node, b: dom.Node) -> bool:\n  a == b\n\nfn main():\n  pass\n",
    );
    assert!(!ok, "`==` on two `dom.Node`s built:\n{stderr}");
    assert!(stderr.contains("cannot compare values of type `dom.Node`"), "the `==` refusal:\n{stderr}");
    let (ok, stderr, _) = build_as(
        "domread_unknown",
        "f.dom.lsc",
        "dom",
        "fn f() -> int:\n  _ = dom.read.write(\"x\")\n  0\n\nfn main():\n  _ = f()\n",
    );
    assert!(!ok, "`dom.read.write` built:\n{stderr}");
    assert!(
        stderr.contains("unknown capability operation `dom.read.write`") && stderr.contains("`dom.read` has"),
        "the unknown operation's error and help:\n{stderr}"
    );
    let (ok, stderr, _) = build_as(
        "domread_map_key",
        "f.dom.lsc",
        "dom",
        "fn f(m: Map<dom.Node, int>) -> int:\n  m.length()\n\nfn main():\n  pass\n",
    );
    assert!(!ok && stderr.contains("a map key must fit `Key`"), "a `dom.Node` key's refusal:\n{stderr}");
    let (ok, stderr, js) = build_as(
        "domread_is_node",
        "f.dom.lsc",
        "dom",
        "fn pick(x: dom.Node | null) -> bool:\n  x is dom.Node\n\nfn main():\n  _ = pick(null)\n",
    );
    assert!(ok, "an `is dom.Node` test did not build:\n{stderr}");
    assert!(
        js.contains("$apply($readHasInstance, $domReadNode, ["),
        "the test is not on the captured `Node`"
    );
    assert!(js.contains("const $domReadNode = Node;"), "the build does not carry the runtime's `Node`");
}

/// The page: a document to read, the two runtime pieces the file uses, the
/// runtime file itself, then the checks, each a `name=value` field of the
/// line `window.lscDone` gives.
fn page(runtime: &str) -> String {
    let checks = r#"
const out = [];
const put = (k, v) => out.push(k + "=" + v);
// Replaced after the runtime took its own: it must read the real ones.
Element.prototype.matches = () => true;
Document.prototype.querySelectorAll = () => [];
Object.defineProperty(NodeList.prototype, "length", { get() { return 0; } });
for (const k of ["width", "height", "left", "top", "right", "bottom"]) {
  Object.defineProperty(DOMRectReadOnly.prototype, k, { get() { return k === "width" || k === "height" ? 0 : -1; } });
}
Object.defineProperty(Element, Symbol.hasInstance, { value: () => true });
Object.defineProperty(Node, Symbol.hasInstance, { value: () => true });
// `dom.read.value`'s getters, replaced too: the runtime must read the real ones.
for (const C of [HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement]) {
  Object.defineProperty(C.prototype, "value", { get() { return "forged"; }, configurable: true });
}
Object.defineProperty(Element.prototype, "localName", { get() { return "div"; }, configurable: true });
// `dom.read.visible`'s two, replaced too: the page script says everything is visible and connected.
Element.prototype.checkVisibility = () => true;
Object.defineProperty(Node.prototype, "isConnected", { get() { return true; }, configurable: true });
const all = $domReadAll("li.row");
put("rows", all.nodes.length);
put("dropped", all.dropped);
put("kind", $Struct.kindOf(all));
const few = $domReadAll("p.msg");
put("msgs", few.nodes.length + "/" + few.dropped);
const first = few.nodes[0];
const t = $domReadText(first);
put("text", encodeURIComponent(t.text) + "/" + t.clipped);
const big = $domReadText(document.getElementById("big"));
put("big", big.text.length + "/" + big.clipped);
const pair = $domReadText(document.getElementById("pair"));
put("pair", pair.text.length + "/" + pair.clipped);
put("attr", $domReadAttr(first, "data-who") + "/" + $domReadAttr(first, "nope"));
const readValue = (id) => {
  const v = $domReadValue(document.getElementById(id));
  return v === null ? "null" : encodeURIComponent(v.text) + "/" + v.clipped + "/" + $Struct.kindOf(v);
};
// Live, not the attribute: the script set the input's `.value`, its attribute is its default.
put("v_input", readValue("in"));
put("v_input_attr", $domReadAttr(document.getElementById("in"), "value"));
put("v_default", readValue("fresh"));
put("v_textarea", readValue("ta"));
put("v_select", readValue("sel"));
put("v_div", readValue("box"));
put("v_textnode", String($domReadValue(first.firstChild)));
// Another namespace's `input`, `textarea` and `select` have the captured `localName` of a
// control but not its prototype: the getter throws, which must read as null, not fail the call.
const svgNs = "http://www.w3.org/2000/svg";
const foreign = ["input", "textarea", "select"].map((k) => $domReadValue(document.createElementNS(svgNs, k)));
put("v_foreign", foreign.every((v) => v === null) ? "null" : "read");
const bigv = $domReadValue(document.getElementById("bigin"));
put("v_big", bigv.text.length + "/" + bigv.clipped);
const pairv = $domReadValue(document.getElementById("pairta"));
put("v_pair", pairv.text.length + "/" + pairv.clipped);
put("matches", $domReadMatches(first, ".msg") + "/" + $domReadMatches(first, ".none"));
const word = first.firstChild;
put("textnode", $domReadMatches(word, ".msg") + "/" + $domReadAttr(word, "data-who"));
const box = $domReadClosest(word, "section");
put("closest", (box === null ? "null" : box.id) + "/" + $domReadClosest(first, "table"));
put("has", $domReadHas(document.getElementById("box"), "p.msg") + "/" + $domReadHas(first, "p") + "/" + $domReadHas(word, "p"));
// `is dom.Node`, as js.lsc lowers it, after the page bent `instanceof Node`.
const isNode = (v) => $apply($readHasInstance, $domReadNode, [v]);
put("isnode", isNode(first) + "/" + isNode(null) + "/" + isNode({}));
put("inview", $domReadInView(first) + "/" + $domReadInView(document.getElementById("below")) + "/" + $domReadInView(document.getElementById("hidden")) + "/" + $domReadInView(word));
// `dom.read.visible`: CSS visibility, the page's replaced `checkVisibility` and `isConnected` unread.
const vis = (id) => $domReadVisible(document.getElementById(id));
put("visible", ["v_plain", "v_hidden", "v_override", "v_inherit", "v_opacity", "v_none", "v_cv", "v_zero", "v_far", "v_cva"].map(vis).join("/"));
put("v_far_inview", $domReadInView(document.getElementById("v_far")));
const loose = document.createElement("p");
loose.textContent = "loose";
put("v_other", $domReadVisible(loose) + "/" + $domReadVisible(document.getElementById("v_plain").firstChild) + "/" + $domReadVisible({}) + "/" + $domReadVisible(null));
// The events and timers. The page stands in for the callable's frame
// (`$callableEmit`), which only records what the runtime hands it.
$domReadWatch();
$domReadWatch();
put("installed", $readListeners.length + "/" + ($readObserver === null ? 0 : 1));
document.getElementById("box").dispatchEvent(new FocusEvent("focus", { bubbles: true }));
window.dispatchEvent(new Event("blur"));
window.dispatchEvent(new Event("focus"));
document.dispatchEvent(new Event("visibilitychange"));
window.dispatchEvent(new Event("pagehide"));
document.getElementById("list").appendChild(document.createElement("li"));
$domReadAfter(10, "quick");
$domReadAfter(100000, "later");
$domReadAfter(100000, "later");
put("timers", $readTimers.length);
put("status", $readStatusVisible() + "/" + $readStatusOnline() + "/" + typeof $readStatusFocused());
setTimeout(() => {
  // Chrome may send the window a focus of its own, so the window's two are told apart.
  // The page's own events are synthetic: untrusted, marked `!`; a mutation and a timer are trusted.
  put("emitted", emitted.filter((e) => !e.startsWith("focused:") && !e.startsWith("unfocused:")).join(","));
  put("window", emitted.includes("unfocused:!") + "/" + emitted.includes("focused:!"));
  put("unwatch", $domReadUnwatch() + "/" + $readListeners.length + "/" + ($readObserver === null ? 0 : 1));
  const before = emitted.length;
  window.dispatchEvent(new Event("blur"));
  document.dispatchEvent(new Event("visibilitychange"));
  document.getElementById("list").appendChild(document.createElement("li"));
  setTimeout(() => {
    put("quiet", emitted.length - before);
    const refused = (f) => { try { f(); return "no"; } catch (e) { return e.constructor.name; } };
    put("ms", refused(() => $domReadAfter(300001, "x")) + "/" + refused(() => $domReadAfter(0, "x")) + "/" + refused(() => $domReadAfter(300000, "x")));
    $domReadCancel("x");
    put("cancel", $readTimers.length);
    for (let i = 0; i < 63; i++) $domReadAfter(100000, "t" + i);
    put("cap", $readTimers.length + "/" + refused(() => $domReadAfter(100000, "one-more")) + "/" + $readTimers.length);
    put("replace", refused(() => $domReadAfter(100000, "t3")) + "/" + $readTimers.length);
    put("cleanup", $domReadCleanup() + "/" + $readTimers.length);
    put("closed", refused(() => $domReadAfter(10, "y")) + "/" + refused(() => $domReadWatch()) + "/" + refused(() => $domReadCancel("y")));
    window.lscDone = out.join(" ");
  }, 50);
}, 50);
"#;
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
body {{ margin: 0; }}
#below {{ position: absolute; top: 5000px; }}
#hidden {{ display: none; }}
</style></head><body>
<section id="box">
<p class="msg" data-who="ann">hello there</p>
<p class="msg" data-who="bo">second</p>
</section>
<p id="below">far down</p>
<p id="hidden">not shown</p>
<div id="vis">
<p id="v_plain">plain</p>
<p id="v_hidden" style="visibility:hidden">h</p>
<div style="visibility:hidden"><span id="v_override" style="visibility:visible">o</span><span id="v_inherit">i</span></div>
<div style="opacity:0"><span id="v_opacity">op</span></div>
<div style="display:none"><span id="v_none">n</span></div>
<div style="content-visibility:hidden;width:100px;height:100px"><span id="v_cv">c</span></div>
<div id="v_zero" style="width:0;height:0;overflow:hidden"></div>
<p id="v_far" style="position:absolute;left:-9000px;top:6000px">far</p>
<div style="content-visibility:auto;contain-intrinsic-size:auto 100px;margin-top:4000px"><span id="v_cva">cva</span></div>
</div>
<input id="in" value="attrdefault">
<input id="fresh" value="typed default">
<textarea id="ta">tadefault</textarea>
<select id="sel"><option value="a">A</option><option value="b" selected>B</option></select>
<input id="bigin">
<textarea id="pairta"></textarea>
<div id="big"></div>
<div id="pair"></div>
<ul id="list"></ul>
<script>
const ul = document.getElementById("list");
for (let i = 0; i < 600; i++) {{ const li = document.createElement("li"); li.className = "row"; ul.appendChild(li); }}
document.getElementById("big").textContent = "x".repeat(70000);
// 65535 units, then a surrogate pair across the 64 Ki line.
document.getElementById("pair").textContent = "y".repeat(65535) + "\u{{1F600}}" + "z";
document.getElementById("in").value = "live value";
document.getElementById("ta").value = "ta live";
document.getElementById("sel").value = "a";
document.getElementById("bigin").value = "x".repeat(70000);
document.getElementById("pairta").value = "y".repeat(65535) + "\u{{1F600}}" + "z";
const $apply = Reflect.apply;
// The callable's frame and runtime, which the events part of the file reaches.
const $Number = Number;
const $BigInt = BigInt;
const $setTimeout = globalThis.setTimeout;
const $clearTimeout = globalThis.clearTimeout;
const emitted = [];
function $callableEmit(kind, tag, trusted) {{ emitted.push(kind + ":" + tag + (trusted ? "" : "!")); }}
class $Struct {{
  #kind;
  constructor(kind) {{ this.#kind = kind; }}
  static kindOf(v) {{ return v !== null && typeof v === "object" && #kind in v ? v.#kind : undefined; }}
}}
{runtime}
{checks}
</script></body></html>"#
    )
}

fn drive(cdp: &mut Cdp, url: &str) -> Result<String, String> {
    let session = cdp.open(url)?;
    // The page's checks end after two timeouts: wait for `window.lscDone`.
    cdp.evaluate(
        &session,
        "new Promise(r => { const t = () => window.lscDone ? r(window.lscDone) : setTimeout(t, 20); t(); })",
    )
}

fn run(chrome: &Path, directory: &Path) -> Result<String, String> {
    let deadline = Instant::now() + LIMIT;
    let url = format!("file://{}", directory.join("page.html").display());
    Cdp::run(chrome, directory, deadline, |cdp| drive(cdp, &url))
}

#[test]
fn the_read_functions_read_a_page_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom.read runtime test is skipped");
        return;
    };
    let runtime =
        std::fs::read_to_string(root().join("compiler/lsc/carried/jsgen-runtime-domread.js")).unwrap();
    let dir = scratch("callable_domread_chrome");
    std::fs::write(dir.join("page.html"), page(&runtime)).unwrap();
    let line = run(&chrome, &dir).unwrap_or_else(|e| panic!("the page gave no result: {e}"));
    eprintln!("page: {line}");
    let want = [
        "rows=512",
        "dropped=88",
        "kind=dom.Found",
        "msgs=2/0",
        "text=hello%20there/false",
        "big=65536/true",
        "pair=65535/true",
        "attr=ann/null",
        "v_input=live%20value/false/dom.Text",
        "v_input_attr=attrdefault",
        "v_default=typed%20default/false/dom.Text",
        "v_textarea=ta%20live/false/dom.Text",
        "v_select=a/false/dom.Text",
        "v_div=null",
        "v_textnode=null",
        "v_foreign=null",
        "v_big=65536/true",
        "v_pair=65535/true",
        "matches=true/false",
        "textnode=false/null",
        "closest=box/null",
        "has=true/false/false",
        "inview=true/false/false/true",
        "isnode=true/false/false",
        // CSS visibility; the far element is visible though not in view.
        "visible=yes/no/yes/no/no/no/no/no/yes/yes",
        "v_far_inview=false",
        "v_other=no/unknown/unknown/unknown",
        // The page events, each delivered once by kind; a focus that bubbles from an
        // element is not the window's; the timer's own.
        "installed=4/1",
        "emitted=visible:!,pagehide:!,mutation:,timer:quick",
        "window=true/true",
        "timers=2",
        "status=true/true/boolean",
        "unwatch=0/0/0",
        "quiet=0",
        "ms=RangeError/RangeError/no",
        "cancel=1",
        "cap=64/RangeError/64",
        "replace=no/64",
        "cleanup=0/0",
        "closed=TypeError/TypeError/no",
    ];
    for w in want {
        assert!(line.split(' ').any(|f| f == w), "the page's line lacks `{w}`: {line}");
    }
}

/// A world whose browser has no `Element.prototype.checkVisibility` when the runtime loads answers
/// `"unknown"`, never `"yes"`, for a plain visible element; and one that has it at load keeps the
/// captured original after a page script deletes it.
#[test]
fn visible_is_unknown_where_the_browser_cannot_check() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom.read runtime test is skipped");
        return;
    };
    let runtime =
        std::fs::read_to_string(root().join("compiler/lsc/carried/jsgen-runtime-domread.js")).unwrap();
    let html = |prelude: &str, after: &str| {
        format!(
            r#"<!doctype html>
<html><head><meta charset="utf-8"></head><body><p id="p">plain</p><p id="h" style="visibility:hidden">hidden</p>
<script>
const $apply = Reflect.apply;
const $Number = Number;
const $BigInt = BigInt;
const $setTimeout = globalThis.setTimeout;
const $clearTimeout = globalThis.clearTimeout;
function $callableEmit() {{}}
class $Struct {{ constructor(kind) {{}} }}
{prelude}
{runtime}
{after}
const v = (id) => $domReadVisible(document.getElementById(id));
window.lscDone = v("p") + "/" + v("h");
</script></body></html>"#
        )
    };
    let cases = [
        ("visible_unsupported", "delete Element.prototype.checkVisibility;", "", "unknown/unknown"),
        ("visible_deleted_later", "", "delete Element.prototype.checkVisibility;", "yes/no"),
        ("visible_overridden_later", "", "Element.prototype.checkVisibility = () => true;", "yes/no"),
    ];
    for (name, prelude, after, want) in cases {
        let dir = scratch(name);
        std::fs::write(dir.join("page.html"), html(prelude, after)).unwrap();
        let line = run(&chrome, &dir).unwrap_or_else(|e| panic!("{name}: no result: {e}"));
        assert_eq!(line, want, "{name}");
    }
}
