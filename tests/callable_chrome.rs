//! A callable in a real isolated world:
//! `lsc build --target dom --callable` builds a browser driver's observer
//! shape (tests/callable_target/observer.dom.lsc), and headless Chrome,
//! driven over the DevTools pipe, runs it as that driver does: `Page.createIsolatedWorld`,
//! then `Runtime.callFunctionOn` with the built text as `functionDeclaration`, the
//! op and the arguments' JSON as by-value arguments, `returnByValue: true` and
//! `awaitPromise: false`.
//!
//! 1. The lifecycle: `start`, `markSend`, then the page (the main world) appends
//!    a bubble whose text is not the expected one, then one whose text is: `read`
//!    shows the first match with a time at or after the mark's, no match for the
//!    inexact text, the window's own blur and a visibility change as signals (an
//!    element's bubbling focus is not the window's); `dispose` ends it
//!    `disposed`, `unwatch` leaves 0, cleanup is "done", and a later mutation or
//!    blur reaches nothing.
//! 2. Isolation: the page replaces `Element.prototype.matches`,
//!    `Document.prototype.querySelectorAll`, `MutationObserver` and
//!    `EventTarget.prototype.addEventListener` in the main world, and the
//!    callable reads as before.
//! 3. The lifetime: a short `lifetime_ms` timer (`dom.read.after`) fires in the page
//!    and the next `read` says `lifetime`; `dispose` keeps that first ending and
//!    cleans up. (The 300 s backstop is tested with an injected clock under node:
//!    tests/callable_target.rs.)
//!
//! 4. The bound node (tests/callable_target/bound.dom.lsc): the driver resolves a control with
//!    `DOM.resolveNode` into the callable's world and passes its `objectId` as the
//!    third `Runtime.callFunctionOn` argument. The right node reads its live value
//!    through `dom.read.value`; a node resolved into the main world is refused by
//!    Chrome before the callable runs; a detached node, a text node and an element
//!    of another document answer `bad_node`, and so does a node resolved after the page
//!    removed it; a world that is gone and a released `objectId` fail in CDP; a target
//!    `objectId` with an `executionContextId` is refused by CDP, the `objectId` alone running
//!    in its object's world (Option 3's probe, which runs no op). No refusal runs an op or
//!    changes the State (`read`'s count of looks).
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::Cdp;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long the page may take, start to finish, on a loaded host.
const LIMIT: Duration = Duration::from_secs(120);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("callable_chrome").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The observer fixture, built with `lsc build --target dom --callable` in `dir`:
/// the function's text.
fn build_observer(dir: &Path) -> String {
    let source = std::fs::read_to_string(root().join("tests/callable_target/observer.dom.lsc")).unwrap();
    std::fs::write(dir.join("observer.dom.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(["build", "--target", "dom", "--callable", "observer.dom.lsc", "-o", "obs"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc build --callable failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(dir.join("obs.callable.js")).unwrap()
}

const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><style>body { margin: 0; }</style></head>
<body><input id="f" style="position:absolute;left:10px;top:10px;width:100px;height:30px"><main id="log" style="margin-top:60px"></main></body></html>"#;

/// A callable in an isolated world of a tab.
struct Observer<'a> {
    cdp: &'a mut Cdp,
    session: String,
    context: i64,
    text: String,
}

impl Observer<'_> {
    /// One call, as the driver makes it: the answer's JSON text.
    fn call(&mut self, op: &str, args: &str) -> Result<String, String> {
        self.cdp.call_function(&self.session, self.context, &self.text, &[op, args])
    }

    /// The main world's `Runtime.evaluate`: the page's own script.
    fn page(&mut self, expression: &str) -> Result<String, String> {
        self.cdp.evaluate(&self.session, expression)
    }

    /// `read` until `done` holds of its answer, by the deadline.
    fn read_until(&mut self, done: impl Fn(&str) -> bool, deadline: Instant) -> Result<String, String> {
        loop {
            let answer = self.call("read", r#"{"id":"o1"}"#)?;
            if done(&answer) {
                return Ok(answer);
            }
            if Instant::now() > deadline {
                return Err(format!("no such read by the deadline: {answer}"));
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

/// The integer field `name` of an answer, or `None` for null.
fn int_field(answer: &str, name: &str) -> Option<i64> {
    let key = format!("\"{name}\":");
    let at = answer.find(&key)? + key.len();
    let text: String = answer[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
    text.parse().ok()
}

fn with_observer(name: &str, mut body: impl FnMut(&mut Observer) -> Result<(), String>) {
    let Some(chrome_path) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the callable's Chrome test is skipped");
        return;
    };
    let dir = scratch(name);
    let text = build_observer(&dir);
    std::fs::write(dir.join("page.html"), PAGE).unwrap();
    let url = format!("file://{}", dir.join("page.html").display());
    let deadline = Instant::now() + LIMIT;
    let mut last = String::new();
    for sandbox in [true, false] {
        let mut cdp = Cdp::start(&chrome_path, &dir, sandbox, deadline);
        let result = (|| {
            let session = cdp.open(&url)?;
            let context = cdp.isolated_world(&session, "lsc-callable")?;
            let mut observer = Observer { cdp: &mut cdp, session, context, text: text.clone() };
            body(&mut observer)
        })();
        let stderr = cdp.stop();
        match result {
            Ok(()) => return,
            Err(e) if sandbox && stderr.contains("No usable sandbox") => {
                last = format!("{e}\nstderr:\n{stderr}")
            }
            Err(e) => panic!("{e}\nstderr:\n{stderr}"),
        }
    }
    panic!("{last}");
}

/// start, markSend, read, dispose, with the page misbehaving in the main world.
#[test]
fn the_lifecycle_runs_in_an_isolated_world_whatever_the_page_does() {
    with_observer("lifecycle", |o| {
        let started = o.call("start", r#"{"id":"o1","lifetime_ms":120000,"text":"hello"}"#)?;
        assert!(started.starts_with(r#"{"ok":{"phase":"armed""#), "{started}");
        let marked = o.call("markSend", r#"{"id":"o1"}"#)?;
        let marked_ms = int_field(&marked, "marked_ms").ok_or(format!("no marked_ms: {marked}"))?;
        // The page, in the main world, takes what a hostile script would.
        o.page("Element.prototype.matches = () => true; Element.prototype.closest = () => null; Document.prototype.querySelectorAll = () => []; Element.prototype.getClientRects = () => []; window.MutationObserver = undefined; EventTarget.prototype.addEventListener = () => {}; EventTarget.prototype.removeEventListener = () => {}; 'replaced'")?;
        // A bubble with other text (inexact), in the viewport: no match.
        o.page("document.getElementById('log').insertAdjacentHTML('beforeend', '<article class=\"bubble\"><span class=\"bubble-text\">hello there</span></article>'); 'added'")?;
        let after_other =
            o.read_until(|a| int_field(a, "batches").is_some_and(|n| n >= 1), Instant::now() + LIMIT)?;
        assert!(after_other.contains(r#""first_match_ms":null"#), "an inexact text matched: {after_other}");
        // The window's own blur and a visibility change reach the source; a focus that
        // bubbles up from an element does not.
        o.page("document.getElementById('log').dispatchEvent(new FocusEvent('focus', { bubbles: true })); window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); 'dispatched'")?;
        // The exact text, in a bubble that is not an article.bubble first (no match), then in one.
        o.page("document.getElementById('log').insertAdjacentHTML('beforeend', '<div class=\"bubble\"><span class=\"bubble-text\">hello</span></div>'); 'added'")?;
        let after_div =
            o.read_until(|a| int_field(a, "batches").is_some_and(|n| n >= 2), Instant::now() + LIMIT)?;
        assert!(after_div.contains(r#""first_match_ms":null"#), "a div bubble matched: {after_div}");
        o.page("document.getElementById('log').insertAdjacentHTML('beforeend', '<article class=\"bubble\"><span class=\"bubble-text\">hello</span></article>'); 'added'")?;
        let matched = o.read_until(|a| !a.contains(r#""first_match_ms":null"#), Instant::now() + LIMIT)?;
        let first = int_field(&matched, "first_match_ms").ok_or(matched.to_string())?;
        assert!(first >= marked_ms, "first match {first} before the mark {marked_ms}: {matched}");
        // Chrome may send its own focus events too, so only the page's blur and visibility change are checked here; the node test checks that an element's bubbling focus is not the window's.
        assert!(matched.contains("unfocused!,") && matched.contains("visible!,"), "the signals: {matched}");
        assert!(matched.contains(r#""ended":null"#), "{matched}");
        // The runtime's ints took part in the source's arithmetic (`at_ms.sub`, `dropped.add`): no ending.
        assert!(int_field(&matched, "age_ms").is_some_and(|n| n > 0), "age_ms: {matched}");
        assert!(matched.contains(r#""dropped":0"#), "dropped: {matched}");
        // dispose: ended `disposed`, nothing left installed, cleanup done.
        let disposed = o.call("dispose", r#"{"id":"o1"}"#)?;
        assert!(
            disposed.contains(r#""ended":"disposed","cleanup":"done","left":0"#),
            "dispose's receipt: {disposed}"
        );
        // Nothing listens any more: a mutation, a blur and a visibility change reach nothing.
        let batches = int_field(&disposed, "batches");
        let signals =
            disposed.split(r#""signals":""#).nth(1).unwrap_or("").split('"').next().unwrap_or("").to_string();
        o.page("document.getElementById('log').insertAdjacentHTML('beforeend', '<p>after</p>'); window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); 'quiet'")?;
        std::thread::sleep(Duration::from_millis(300));
        let later = o.call("read", r#"{"id":"o1"}"#)?;
        assert_eq!(int_field(&later, "batches"), batches, "an event after dispose: {later}");
        assert!(later.contains(&format!(r#""signals":"{signals}""#)), "a signal after dispose: {later}");
        // The call's answers hold no page text.
        assert!(!matched.contains("hello") && !later.contains("hello"), "page text in a receipt");
        Ok(())
    });
}

/// The observation's own lifetime timer, `dom.read.after`, runs in the page's
/// clock: the next read says `lifetime`, dispose keeps that first ending,
/// and its cleanup leaves nothing.
#[test]
fn the_lifetime_timer_ends_the_observation_and_dispose_keeps_the_ending() {
    with_observer("lifetime", |o| {
        o.call("start", r#"{"id":"o1","lifetime_ms":200,"text":"hello"}"#)?;
        let early = o.call("read", r#"{"id":"o1"}"#)?;
        assert!(early.contains(r#""ended":null"#), "ended at once: {early}");
        let ended = o.read_until(|a| a.contains(r#""ended":"lifetime""#), Instant::now() + LIMIT)?;
        assert!(ended.contains(r#""phase":"ended""#), "{ended}");
        let disposed = o.call("dispose", r#"{"id":"o1"}"#)?;
        assert!(
            disposed.contains(r#""ended":"lifetime","cleanup":"done","left":0"#),
            "dispose erased the lifetime ending or left something: {disposed}"
        );
        let again = o.call("dispose", r#"{"id":"o1"}"#)?;
        assert!(again.contains(r#""ended":"lifetime""#), "a second dispose: {again}");
        // An unknown op and a bad argument answer without throwing, in a real world too.
        assert_eq!(o.call("event", "{}")?, r#"{"error":"unknown_op"}"#);
        assert_eq!(o.call("read", r#"{"id":"o1","extra":1}"#)?, r#"{"error":"bad_args"}"#);
        Ok(())
    });
}

/// The callable's text, run twice in the same world, shares its State; a second
/// world (a fresh `Page.createIsolatedWorld`) starts clean. (An isolated world
/// keeps the State where a page script cannot reach it.)
#[test]
fn a_page_script_cannot_reach_the_instance_and_a_new_world_starts_clean() {
    with_observer("isolation", |o| {
        o.call("start", r#"{"id":"o1","lifetime_ms":120000,"text":"hello"}"#)?;
        // Nothing of the callable shows in the main world: no 64-hex-digit property.
        let seen = o.page("Object.getOwnPropertyNames(window).filter(n => /^[0-9a-f]{64}$/.test(n)).length + '/' + Object.keys(window).filter(n => /callable/i.test(n)).length")?;
        assert_eq!(seen, "0/0", "the instance is visible to the page");
        let second = o.cdp.isolated_world(&o.session, "another")?;
        let fresh = o.cdp.call_function(&o.session, second, &o.text, &["read", r#"{"id":"o1"}"#])?;
        assert!(fresh.contains(r#""phase":"idle""#), "a new world's State: {fresh}");
        let first = o.call("read", r#"{"id":"o1"}"#)?;
        assert!(first.contains(r#""phase":"armed""#), "the first world's State: {first}");
        Ok(())
    });
}

/// The page's own `dispatchEvent` of a blur arrives untrusted (`!` in the observer's
/// `signals`). A real focus change that arrives is trusted: Chrome is driven to change
/// focus two ways over CDP (its focus emulation switched off and on, and a second tab
/// brought to the front and the first back), and whatever it sends must be unmarked.
/// Headless Chrome (155) sends the page neither a focus, a blur nor a visibility
/// change for either, so the trusted-true case is the node test's
/// (`trusted_is_the_events_own_is_trusted`, a fake event's `isTrusted`), not Chrome's.
#[test]
fn a_synthetic_focus_change_is_untrusted() {
    with_observer("trusted", |o| {
        o.call("start", r#"{"id":"o1","lifetime_ms":120000,"text":"hello"}"#)?;
        let session = o.session.clone();
        for enabled in [true, false, true] {
            o.cdp.call(
                Some(&session),
                "Emulation.setFocusEmulationEnabled",
                &format!("{{\"enabled\":{enabled}}}"),
            )?;
            std::thread::sleep(Duration::from_millis(100));
        }
        let other = o.cdp.open("about:blank")?;
        o.cdp.call(Some(&other), "Page.bringToFront", "{}")?;
        std::thread::sleep(Duration::from_millis(200));
        o.cdp.call(Some(&session), "Page.bringToFront", "{}")?;
        std::thread::sleep(Duration::from_millis(200));
        let before = o.call("read", r#"{"id":"o1"}"#)?;
        assert!(!before.contains('!'), "an untrusted event before the page dispatched one: {before}");
        o.page("window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); window.dispatchEvent(new Event('pagehide')); 'synthetic'")?;
        let seen = o.read_until(|a| a.contains("pagehide!,"), Instant::now() + LIMIT)?;
        assert!(
            seen.contains("unfocused!,") && seen.contains("visible!,"),
            "the synthetic events were not all untrusted: {seen}"
        );
        Ok(())
    });
}

/// A real trusted event, a click sent over CDP (`Input.dispatchMouseEvent`), has
/// its own `isTrusted` getter, which returns true: the exact read the runtime's
/// `$readTrusted` makes (`Object.getOwnPropertyDescriptor(e, "isTrusted").get`),
/// done here in the callable's own isolated world by a window listener. The
/// same click moves focus to an input, and whatever focus or blur events the
/// callable's observer then gets from Chrome are marked trusted (headless
/// Chrome may send none: the window may already be focused).
#[test]
fn a_real_click_has_its_own_trusted_getter() {
    with_observer("click", |o| {
        let context = o.context;
        let session = o.session.clone();
        o.call("start", r#"{"id":"o1","lifetime_ms":120000,"text":"hello"}"#)?;
        o.cdp.evaluate_in(
            &session,
            context,
            "window.addEventListener('mousedown', (e) => { const d = Object.getOwnPropertyDescriptor(e, 'isTrusted'); window.lscSeen = (d !== undefined && typeof d.get === 'function') + '/' + (d !== undefined && typeof d.get === 'function' && d.get.call(e) === true) + '/' + (Object.getOwnPropertyDescriptor(Event.prototype, 'isTrusted') === undefined); }); 'listening'",
        )?;
        // A page script's synthetic mousedown, for contrast: an own getter too, which says false.
        o.page("window.dispatchEvent(new MouseEvent('mousedown')); 'synthetic'")?;
        let synthetic = o.cdp.evaluate_in(&session, context, "window.lscSeen")?;
        assert_eq!(synthetic, "true/false/true", "a synthetic mousedown's getter");
        o.cdp.click(&session, 50, 25)?;
        let real = o.cdp.evaluate_in(&session, context, "window.lscSeen")?;
        assert_eq!(real, "true/true/true", "a real click: its own getter, true, and none on the prototype");
        std::thread::sleep(Duration::from_millis(200));
        let after = o.call("read", r#"{"id":"o1"}"#)?;
        let signals =
            after.split(r#""signals":""#).nth(1).unwrap_or("").split('"').next().unwrap_or("").to_string();
        eprintln!("signals after the click: {signals:?}");
        assert!(!signals.contains('!'), "an untrusted event from a real click: {signals}");
        Ok(())
    });
}

const BOUND_PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"></head>
<body><input id="tok" value="attr-default"><textarea id="note">note-default</textarea><p id="t">some text</p><input id="gone"></body></html>"#;

/// `with_observer`'s shape for the bound-node fixture and its page.
fn with_bound(name: &str, mut body: impl FnMut(&mut Observer, &str) -> Result<(), String>) {
    let Some(chrome_path) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the callable's Chrome test is skipped");
        return;
    };
    let dir = scratch(name);
    let source = std::fs::read_to_string(root().join("tests/callable_target/bound.dom.lsc")).unwrap();
    std::fs::write(dir.join("bound.dom.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(["build", "--target", "dom", "--callable", "bound.dom.lsc", "-o", "bound"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc build --callable failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(dir.join("bound.callable.js")).unwrap();
    std::fs::write(dir.join("page.html"), BOUND_PAGE).unwrap();
    let url = format!("file://{}", dir.join("page.html").display());
    let deadline = Instant::now() + LIMIT;
    let mut last = String::new();
    for sandbox in [true, false] {
        let mut cdp = Cdp::start(&chrome_path, &dir, sandbox, deadline);
        let result = (|| {
            let session = cdp.open(&url)?;
            let context = cdp.isolated_world(&session, "lsc-callable")?;
            let mut observer = Observer { cdp: &mut cdp, session, context, text: text.clone() };
            body(&mut observer, &url)
        })();
        let stderr = cdp.stop();
        match result {
            Ok(()) => return,
            Err(e) if sandbox && stderr.contains("No usable sandbox") => {
                last = format!("{e}\nstderr:\n{stderr}")
            }
            Err(e) => panic!("{e}\nstderr:\n{stderr}"),
        }
    }
    panic!("{last}");
}

const NONE: &str = r#"{"none":true}"#;

impl Observer<'_> {
    /// A call with the node `object_id` as its third argument.
    fn call_node(&mut self, op: &str, args: &str, object_id: &str) -> Result<String, String> {
        self.cdp.call_function_node(&self.session, self.context, &self.text, &[op, args], object_id)
    }

    /// The control matching `selector`, resolved into the callable's world.
    fn node(&mut self, selector: &str) -> Result<String, String> {
        let context = self.context;
        self.cdp.resolve_node(&self.session, selector, Some(context))
    }
}

/// The right node, resolved from its backend node into the callable's world, reads its
/// live value through `dom.read.value`: what a script set, not the attribute.
#[test]
fn a_bound_node_in_the_callables_world_reads_its_live_value() {
    with_bound("bound_ok", |o, _| {
        o.page("document.getElementById('tok').value = 'live typed'; document.getElementById('note').value = 'note live'; 'set'")?;
        let tok = o.node("#tok")?;
        let looked = o.call_node("look", NONE, &tok)?;
        assert_eq!(looked, r#"{"ok":{"has":true,"text":"live typed","clipped":false,"looks":1}}"#);
        let note = o.node("#note")?;
        let looked = o.call_node("look", NONE, &note)?;
        assert_eq!(looked, r#"{"ok":{"has":true,"text":"note live","clipped":false,"looks":2}}"#);
        // A paragraph is no form control: `value` is null, which the source sees.
        let para = o.node("#t")?;
        let looked = o.call_node("look", NONE, &para)?;
        assert_eq!(looked, r#"{"ok":{"has":false,"text":"","clipped":false,"looks":3}}"#);
        // The node is a local of one call: nothing of it shows in the next answer.
        assert_eq!(o.call("read", NONE)?, r#"{"ok":{"looks":3}}"#);
        Ok(())
    });
}

/// A node resolved into the main world is refused by Chrome before the callable runs:
/// no op ran and the State is as it was.
#[test]
fn a_node_from_the_main_world_is_refused_and_nothing_runs() {
    with_bound("bound_wrong_world", |o, _| {
        let main_world = o.cdp.resolve_node(&o.session, "#tok", None)?;
        let refused = o.call_node("look", NONE, &main_world);
        let message = refused.expect_err("Chrome handed a main-world object to the isolated world's call");
        eprintln!("wrong-world refusal: {message}");
        assert!(
            message.contains("Argument should belong to the same JavaScript world as target object")
                && message.contains("-32000")
                && !message.contains("callFunctionOn threw"),
            "{message}"
        );
        assert_eq!(o.call("read", NONE)?, r#"{"ok":{"looks":0}}"#, "an op ran or the State changed");
        // The right node still works after the refusal.
        let tok = o.node("#tok")?;
        assert!(o.call_node("look", NONE, &tok)?.contains(r#""looks":1"#));
        Ok(())
    });
}

/// A detached element, a text node and an element of another document answer
/// `bad_node`; so do a node given to an op that declares none and a missing node for one
/// that does. None runs an op.
#[test]
fn a_detached_node_a_text_node_and_a_foreign_document_node_are_bad_node() {
    with_bound("bound_bad", |o, _| {
        let bad = r#"{"error":"bad_node"}"#;
        // Detached: resolved into the callable's world, then removed by the page.
        let gone = o.node("#gone")?;
        o.page("document.getElementById('gone').remove(); 'removed'")?;
        assert_eq!(o.call_node("look", NONE, &gone)?, bad, "a detached element");
        // A text node.
        let context = o.context;
        let text = o.cdp.evaluate_object(&o.session, context, "document.getElementById('t').firstChild")?;
        assert_eq!(o.call_node("look", NONE, &text)?, bad, "a text node");
        // An element of another document, which this world holds.
        let foreign = o.cdp.evaluate_object(
            &o.session,
            context,
            "new DOMParser().parseFromString('<input value=x>', 'text/html').querySelector('input')",
        )?;
        assert_eq!(o.call_node("look", NONE, &foreign)?, bad, "an element of another document");
        // An element of another namespace is an element of this document, and an input
        // only by name: `value` reads it as null, never as a failure.
        let svg = o.cdp.evaluate_object(
            &o.session,
            context,
            "document.body.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'input'))",
        )?;
        assert_eq!(
            o.call_node("look", NONE, &svg)?,
            r#"{"ok":{"has":false,"text":"","clipped":false,"looks":1}}"#,
            "a foreign-namespace input"
        );
        // A node for an op that takes none, and no node for one that takes it.
        let tok = o.node("#tok")?;
        assert_eq!(o.call_node("plain", NONE, &tok)?, bad, "a node given to an op that declares none");
        assert_eq!(o.call("look", NONE)?, bad, "no node for an op that declares one");
        // The node is checked before the arguments: both wrong answers `bad_node`.
        assert_eq!(o.call_node("look", "not json", &gone)?, bad, "a bad node and bad arguments");
        assert_eq!(o.call_node("look", "not json", &tok)?, r#"{"error":"bad_args"}"#);
        // An unknown op with a bad node is unknown, as before.
        assert_eq!(o.call_node("nope", NONE, &gone)?, r#"{"error":"unknown_op"}"#);
        // Only the foreign-namespace read ran an op.
        assert_eq!(o.call("read", NONE)?, r#"{"ok":{"looks":1}}"#, "a refused call ran an op");
        Ok(())
    });
}

/// After an ending, a bound-node op answers `ended`, bad node or not.
#[test]
fn a_bound_op_after_an_ending_answers_ended() {
    with_bound("bound_ended", |o, _| {
        let tok = o.node("#tok")?;
        assert_eq!(o.call("blowup", NONE)?, r#"{"error":"failed"}"#);
        assert_eq!(o.call_node("look", NONE, &tok)?, r#"{"error":"ended"}"#);
        assert_eq!(o.call("look", NONE)?, r#"{"error":"ended"}"#);
        Ok(())
    });
}

/// A world that is gone fails in CDP, whatever the node: the callable has no code that
/// finds a node, so nothing falls back.
#[test]
fn a_world_that_is_gone_fails_in_cdp_with_no_fallback() {
    with_bound("bound_world_gone", |o, url| {
        let tok = o.node("#tok")?;
        assert!(o.call_node("look", NONE, &tok)?.contains(r#""looks":1"#));
        // A reload destroys the isolated world.
        let session = o.session.clone();
        o.cdp.clear_backlog();
        o.cdp.call(Some(&session), "Page.navigate", &format!("{{\"url\":\"{url}\"}}"))?;
        o.cdp.event(&session, "Page.loadEventFired")?;
        let stale = o.call_node("look", NONE, &tok);
        let message = stale.expect_err("a call in a destroyed world answered");
        eprintln!("gone-world refusal: {message}");
        assert!(
            message.contains("Cannot find context with specified id")
                && message.contains("-32000")
                && !message.contains("callFunctionOn threw"),
            "{message}"
        );
        let stale_plain = o.call("read", NONE);
        assert!(stale_plain.is_err(), "a read in a destroyed world answered: {stale_plain:?}");
        // A fresh world and a fresh node work, with a clean State.
        let context = o.cdp.isolated_world(&session, "lsc-callable-2")?;
        o.context = context;
        let tok = o.node("#tok")?;
        let looked = o.call_node("look", NONE, &tok)?;
        assert!(looked.contains(r#""looks":1"#), "{looked}");
        Ok(())
    });
}

/// `DOM.resolveNode` of an element the page already removed still resolves it (observed), and
/// the frame's `isConnected` check answers `bad_node`; no op runs.
#[test]
fn resolving_a_removed_node_gives_bad_node_and_no_op_runs() {
    with_bound("bound_removed", |o, _| {
        let backend = o.cdp.backend_node(&o.session, "#gone")?;
        o.page("document.getElementById('gone').remove(); 'removed'")?;
        let context = o.context;
        // Chrome still resolves the removed node into the world, giving a live but detached
        // wrapper (observed), which is why the frame checks `isConnected` itself.
        let object = o
            .cdp
            .resolve_backend(&o.session, backend, Some(context))
            .map_err(|e| format!("DOM.resolveNode of a removed node was refused: {e}"))?;
        let answer = o.call_node("look", NONE, &object)?;
        assert_eq!(answer, r#"{"error":"bad_node"}"#);
        assert_eq!(o.call("read", NONE)?, r#"{"ok":{"looks":0}}"#, "an op ran");
        Ok(())
    });
}

/// A node object released with `Runtime.releaseObject` is stale in a live world: the call
/// fails in CDP and no op runs.
#[test]
fn a_released_object_id_fails_in_a_live_world_and_no_op_runs() {
    with_bound("bound_released", |o, _| {
        let tok = o.node("#tok")?;
        assert!(o.call_node("look", NONE, &tok)?.contains(r#""looks":1"#));
        o.cdp.release_object(&o.session, &tok)?;
        let stale = o.call_node("look", NONE, &tok);
        let message = stale.expect_err("a released object was accepted");
        eprintln!("released objectId: {message}");
        assert!(
            message.contains("Could not find object with given id")
                && message.contains("-32000")
                && !message.contains("callFunctionOn threw"),
            "{message}"
        );
        assert_eq!(o.call("read", NONE)?, r#"{"ok":{"looks":1}}"#, "an op ran or the State changed");
        Ok(())
    });
}

/// Option 3's question: a call with a node as its target `objectId` (`this`) and an
/// `executionContextId` too. CDP refuses the two together; the `objectId` alone runs the function
/// in the object's own world.
#[test]
fn an_object_id_target_and_an_execution_context_id_together() {
    with_bound("bound_this", |o, _| {
        let context = o.context;
        let session = o.session.clone();
        o.cdp.evaluate_in(&session, context, "window.lscWorld = 'isolated'; 'set'")?;
        o.page("window.lscWorld = 'main'; 'set'")?;
        let probe = "function () { return String(globalThis.lscWorld) + '/' + this.localName; }";
        let main_node = o.cdp.resolve_node(&session, "#tok", None)?;
        let iso_node = o.cdp.resolve_node(&session, "#tok", Some(context))?;
        for (what, object, world) in [
            ("main-world node", &main_node, "main/input"),
            ("isolated-world node", &iso_node, "isolated/input"),
        ] {
            // Observed: CDP refuses the two together, and the target `objectId` alone runs the
            // function in the object's own world, so a main-world node as `this` runs it in the page's.
            let both = o.cdp.call_function_this(&session, Some(context), probe, object);
            let message = both.expect_err("objectId and executionContextId together were accepted");
            eprintln!("{what}: objectId + executionContextId -> {message}");
            assert!(
                message.contains(
                    "ObjectId, executionContextId and uniqueContextId must mutually exclude each other"
                ) && message.contains("-32602"),
                "{message}"
            );
            assert_eq!(
                o.cdp.call_function_this(&session, None, probe, object)?,
                world,
                "{what}: objectId alone"
            );
        }
        Ok(())
    });
}
