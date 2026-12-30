//! Headless Chrome driven over the DevTools protocol on
//! `--remote-debugging-pipe`, for the tests that need Chrome's real clock
//! (tests/browser_real_time.rs) or trusted input, the keys and presses a
//! script's synthetic events cannot stand for (tests/dom_layers.rs).
#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Chrome on `--remote-debugging-pipe`: it reads the protocol's messages,
/// each ending in a NUL byte, from its fd 3 and writes its own to fd 4. A
/// `sh` moves the child's piped stdin and stdout there before it runs
/// Chrome, so no `unsafe` `pre_exec` is needed.
pub struct Cdp {
    child: Child,
    to: ChildStdin,
    from: Receiver<String>,
    stderr: Option<JoinHandle<Vec<u8>>>,
    stopped: bool,
    /// Messages read while waiting for another: events, mostly.
    backlog: Vec<String>,
    next: u32,
    deadline: Instant,
    /// Chrome's profile and TMPDIR, removed once Chrome has stopped.
    _profile: crate::chrome::ShortFolder,
}

impl Cdp {
    /// Starts Chrome with a fresh profile in `directory`, each wait in
    /// this run bounded by `deadline`.
    pub fn start(chrome: &Path, directory: &Path, sandbox: bool, deadline: Instant) -> Cdp {
        Self::start_with(chrome, directory, sandbox, deadline, &[])
    }

    /// Like [`Cdp::start`], passing `extra` Chrome command-line flags.
    pub fn start_with(
        chrome: &Path,
        directory: &Path,
        sandbox: bool,
        deadline: Instant,
        extra: &[&str],
    ) -> Cdp {
        let mut command = Command::new("sh");
        command.arg("-c").arg("exec \"$0\" \"$@\" 3<&0 4>&1 </dev/null 1>&2").arg(chrome);
        command.args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--allow-file-access-from-files",
            "--remote-debugging-pipe",
            // As Puppeteer does: a fresh profile never asks the macOS keychain.
            "--use-mock-keychain",
        ]);
        command.args(extra);
        // As in tests/support/chrome.rs: a short folder for the profile and
        // TMPDIR, so Chrome's socket path fits.
        let profile = crate::chrome::ShortFolder::new();
        profile.give(&mut command);
        // As in tests/support/chrome.rs: a home for Chrome's crash database.
        let home = directory.join("chrome-home");
        std::fs::create_dir_all(&home).unwrap();
        command.env("HOME", &home);
        if !sandbox {
            command.arg("--no-sandbox");
        }
        command.arg("about:blank");
        let mut child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let to = child.stdin.take().unwrap();
        let mut pipe = child.stdout.take().unwrap();
        let (send, from) = channel();
        std::thread::spawn(move || {
            let mut pending = Vec::new();
            let mut chunk = [0u8; 65536];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                pending.extend_from_slice(&chunk[..n]);
                while let Some(end) = pending.iter().position(|&b| b == 0) {
                    let message = String::from_utf8_lossy(&pending[..end]).into_owned();
                    pending.drain(..=end);
                    if send.send(message).is_err() {
                        return;
                    }
                }
            }
        });
        let mut pipe = child.stderr.take().unwrap();
        let stderr = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        });
        Cdp {
            child,
            to,
            from,
            stderr: Some(stderr),
            stopped: false,
            backlog: Vec::new(),
            next: 0,
            deadline,
            _profile: profile,
        }
    }

    /// Runs `work` against a fresh Chrome over CDP, starting sandboxed and
    /// retrying once without the sandbox if Chrome's stderr reports
    /// [`crate::chrome::NO_USABLE_SANDBOX`]. Chrome is always stopped before
    /// returning, even if `work` panics. Returns `(value, stderr)` on success.
    pub fn run_with_stderr<T>(
        chrome: &Path,
        directory: &Path,
        deadline: Instant,
        work: impl FnMut(&mut Cdp) -> Result<T, String>,
    ) -> Result<(T, String), String> {
        Self::run_with_args(chrome, directory, deadline, &[], work)
    }

    /// Like [`Cdp::run_with_stderr`], passing `extra` Chrome command-line flags.
    pub fn run_with_args<T>(
        chrome: &Path,
        directory: &Path,
        deadline: Instant,
        extra: &[&str],
        mut work: impl FnMut(&mut Cdp) -> Result<T, String>,
    ) -> Result<(T, String), String> {
        crate::chrome::retry_without_sandbox(|sandbox| {
            let mut cdp = Cdp::start_with(chrome, directory, sandbox, deadline, extra);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut cdp)));
            let stderr = cdp.stop();
            match outcome {
                Ok(result) => (result, stderr),
                Err(panicked) => std::panic::resume_unwind(panicked),
            }
        })
    }

    /// Like [`Cdp::run_with_stderr`], discarding Chrome's stderr on success.
    pub fn run<T>(
        chrome: &Path,
        directory: &Path,
        deadline: Instant,
        work: impl FnMut(&mut Cdp) -> Result<T, String>,
    ) -> Result<T, String> {
        Cdp::run_with_stderr(chrome, directory, deadline, work).map(|(value, _stderr)| value)
    }

    /// The next message from Chrome, by the deadline.
    fn receive(&mut self) -> Result<String, String> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        self.from
            .recv_timeout(left)
            .map_err(|e| format!("no message from Chrome ({e}) by the run's deadline"))
    }

    /// Sends a command (to the page's session, if `session`) and returns its
    /// response, or `Err` with the error response.
    pub fn call(&mut self, session: Option<&str>, method: &str, params: &str) -> Result<String, String> {
        self.next += 1;
        let id = self.next;
        let session = session.map(|s| format!(",\"sessionId\":\"{s}\"")).unwrap_or_default();
        let message = format!("{{\"id\":{id}{session},\"method\":\"{method}\",\"params\":{params}}}\0");
        self.to
            .write_all(message.as_bytes())
            .and_then(|()| self.to.flush())
            .map_err(|e| format!("{method}: {e}"))?;
        // A response has the command's `id` and, unlike an event, no `method`.
        let ids = [format!("\"id\":{id},"), format!("\"id\":{id}}}")];
        loop {
            let message = self.receive().map_err(|e| format!("{method}: {e}"))?;
            if !message.contains("\"method\"") && ids.iter().any(|tag| message.contains(tag.as_str())) {
                if failed(&message, id) {
                    return Err(format!("{method}: {message}"));
                }
                return Ok(message);
            }
            // Only events a test waits for are kept: a long run's others
            // would pile up.
            if message.contains("\"Page.loadEventFired\"") {
                self.backlog.push(message);
            }
        }
    }

    /// Forgets the events read so far.
    pub fn clear_backlog(&mut self) {
        self.backlog.clear();
    }

    /// Waits for the event `method` on `session`.
    pub fn event(&mut self, session: &str, method: &str) -> Result<(), String> {
        let wanted = |m: &str| m.contains(&format!("\"method\":\"{method}\"")) && m.contains(session);
        if let Some(at) = self.backlog.iter().position(|m| wanted(m)) {
            self.backlog.remove(at);
            return Ok(());
        }
        loop {
            let message = self.receive().map_err(|e| format!("waiting for {method}: {e}"))?;
            if wanted(&message) {
                return Ok(());
            }
        }
    }

    /// Opens a new tab on `url`, and waits for its load event: the tab's
    /// session.
    pub fn open(&mut self, url: &str) -> Result<String, String> {
        let target = self.call(None, "Target.createTarget", r#"{"url":"about:blank"}"#)?;
        let target = field(&target, "targetId")?.to_string();
        let attached = self.call(
            None,
            "Target.attachToTarget",
            &format!("{{\"targetId\":\"{target}\",\"flatten\":true}}"),
        )?;
        let session = field(&attached, "sessionId")?.to_string();
        self.call(Some(&session), "Page.enable", "{}")?;
        // A load event of about:blank must not stand for the page's.
        self.clear_backlog();
        self.call(Some(&session), "Page.navigate", &format!("{{\"url\":{}}}", json_string(url)))?;
        self.event(&session, "Page.loadEventFired")?;
        Ok(session)
    }

    /// Evaluates `expression` in the tab, awaiting a promise: the string it
    /// gives, which must hold no quote or backslash.
    pub fn evaluate(&mut self, session: &str, expression: &str) -> Result<String, String> {
        let params = format!(
            "{{\"expression\":{},\"awaitPromise\":true,\"returnByValue\":true}}",
            json_string(expression)
        );
        let done = self.call(Some(session), "Runtime.evaluate", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("{expression}: {done}"));
        }
        Ok(field(&done, "value")?.to_string())
    }

    /// An isolated world of the tab's main frame, named `name`: its
    /// execution context id (`Page.createIsolatedWorld`, which gives page
    /// scripts no way to its globals or its copies of the DOM's prototypes).
    pub fn isolated_world(&mut self, session: &str, name: &str) -> Result<i64, String> {
        let tree = self.call(Some(session), "Page.getFrameTree", "{}")?;
        let frame = field(&tree, "id")?.to_string();
        let params = format!(
            "{{\"frameId\":{},\"worldName\":{},\"grantUniveralAccess\":false}}",
            json_string(&frame),
            json_string(name)
        );
        let made = self.call(Some(session), "Page.createIsolatedWorld", &params)?;
        Ok(number(&made, "executionContextId")? as i64)
    }

    /// Calls the function declaration `function_text` in the execution
    /// context `context` with the by-value string arguments `arguments`, as
    /// `Runtime.callFunctionOn` does for a callable (`returnByValue`, no
    /// `awaitPromise`): the string it returns.
    pub fn call_function(
        &mut self,
        session: &str,
        context: i64,
        function_text: &str,
        arguments: &[&str],
    ) -> Result<String, String> {
        let args: Vec<String> =
            arguments.iter().map(|a| format!("{{\"value\":{}}}", json_string(a))).collect();
        let params = format!(
            "{{\"functionDeclaration\":{},\"executionContextId\":{context},\"arguments\":[{}],\"returnByValue\":true,\"awaitPromise\":false}}",
            json_string(function_text),
            args.join(",")
        );
        let done = self.call(Some(session), "Runtime.callFunctionOn", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("callFunctionOn threw: {done}"));
        }
        string_value(&done)
    }

    /// The `objectId` of the first element matching `selector`, resolved by
    /// `DOM.resolveNode` into the execution context `context`, or into the
    /// page's main world where `context` is `None`: what a browser driver does with a
    /// control's backend node.
    pub fn resolve_node(
        &mut self,
        session: &str,
        selector: &str,
        context: Option<i64>,
    ) -> Result<String, String> {
        let root = self.call(Some(session), "DOM.getDocument", r#"{"depth":0}"#)?;
        let root = number(&root, "nodeId")? as i64;
        let found = self.call(
            Some(session),
            "DOM.querySelector",
            &format!("{{\"nodeId\":{root},\"selector\":{}}}", json_string(selector)),
        )?;
        let node = number(&found, "nodeId")? as i64;
        if node == 0 {
            return Err(format!("no element matches {selector}"));
        }
        let described = self.call(Some(session), "DOM.describeNode", &format!("{{\"nodeId\":{node}}}"))?;
        let backend = number(&described, "backendNodeId")? as i64;
        let with = context.map(|c| format!(",\"executionContextId\":{c}")).unwrap_or_default();
        let resolved =
            self.call(Some(session), "DOM.resolveNode", &format!("{{\"backendNodeId\":{backend}{with}}}"))?;
        Ok(field(&resolved, "objectId")?.to_string())
    }

    /// The `backendNodeId` of the first element matching `selector`.
    pub fn backend_node(&mut self, session: &str, selector: &str) -> Result<i64, String> {
        let root = self.call(Some(session), "DOM.getDocument", r#"{"depth":0}"#)?;
        let root = number(&root, "nodeId")? as i64;
        let found = self.call(
            Some(session),
            "DOM.querySelector",
            &format!("{{\"nodeId\":{root},\"selector\":{}}}", json_string(selector)),
        )?;
        let node = number(&found, "nodeId")? as i64;
        if node == 0 {
            return Err(format!("no element matches {selector}"));
        }
        let described = self.call(Some(session), "DOM.describeNode", &format!("{{\"nodeId\":{node}}}"))?;
        Ok(number(&described, "backendNodeId")? as i64)
    }

    /// `DOM.resolveNode` of `backend` into `context` (or the main world): its `objectId`, or
    /// the error CDP gave.
    pub fn resolve_backend(
        &mut self,
        session: &str,
        backend: i64,
        context: Option<i64>,
    ) -> Result<String, String> {
        let with = context.map(|c| format!(",\"executionContextId\":{c}")).unwrap_or_default();
        let resolved =
            self.call(Some(session), "DOM.resolveNode", &format!("{{\"backendNodeId\":{backend}{with}}}"))?;
        Ok(field(&resolved, "objectId")?.to_string())
    }

    /// `Runtime.releaseObject`.
    pub fn release_object(&mut self, session: &str, object_id: &str) -> Result<(), String> {
        self.call(
            Some(session),
            "Runtime.releaseObject",
            &format!("{{\"objectId\":{}}}", json_string(object_id)),
        )?;
        Ok(())
    }

    /// `Runtime.callFunctionOn` with `object_id` as the target (`this`) and, where given, an
    /// `executionContextId` too: the string it returns, or the error CDP gave.
    pub fn call_function_this(
        &mut self,
        session: &str,
        context: Option<i64>,
        function_text: &str,
        object_id: &str,
    ) -> Result<String, String> {
        let with = context.map(|c| format!(",\"executionContextId\":{c}")).unwrap_or_default();
        let params = format!(
            "{{\"functionDeclaration\":{},\"objectId\":{}{with},\"returnByValue\":true,\"awaitPromise\":false}}",
            json_string(function_text),
            json_string(object_id)
        );
        let done = self.call(Some(session), "Runtime.callFunctionOn", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("callFunctionOn threw: {done}"));
        }
        string_value(&done)
    }

    /// The `objectId` of the object `expression` gives in the execution
    /// context `context` (not by value).
    pub fn evaluate_object(
        &mut self,
        session: &str,
        context: i64,
        expression: &str,
    ) -> Result<String, String> {
        let params = format!("{{\"expression\":{},\"contextId\":{context}}}", json_string(expression));
        let done = self.call(Some(session), "Runtime.evaluate", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("{expression}: {done}"));
        }
        Ok(field(&done, "objectId")?.to_string())
    }

    /// `call_function` with a third argument, the object `object_id`, as a driver
    /// passes a bound node: the string it returns, or the error CDP gave.
    pub fn call_function_node(
        &mut self,
        session: &str,
        context: i64,
        function_text: &str,
        arguments: &[&str],
        object_id: &str,
    ) -> Result<String, String> {
        let mut args: Vec<String> =
            arguments.iter().map(|a| format!("{{\"value\":{}}}", json_string(a))).collect();
        args.push(format!("{{\"objectId\":{}}}", json_string(object_id)));
        let params = format!(
            "{{\"functionDeclaration\":{},\"executionContextId\":{context},\"arguments\":[{}],\"returnByValue\":true,\"awaitPromise\":false}}",
            json_string(function_text),
            args.join(",")
        );
        let done = self.call(Some(session), "Runtime.callFunctionOn", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("callFunctionOn threw: {done}"));
        }
        string_value(&done)
    }

    /// Evaluates `expression` in the execution context `context` (an isolated
    /// world's): the string it gives, JSON escapes undone.
    pub fn evaluate_in(&mut self, session: &str, context: i64, expression: &str) -> Result<String, String> {
        let params = format!(
            "{{\"expression\":{},\"contextId\":{context},\"returnByValue\":true}}",
            json_string(expression)
        );
        let done = self.call(Some(session), "Runtime.evaluate", &params)?;
        if done.contains("\"exceptionDetails\"") {
            return Err(format!("{expression}: {done}"));
        }
        string_value(&done)
    }

    /// A trusted click at (`x`, `y`) in the tab: `Input.dispatchMouseEvent`
    /// presses and releases the left button, as a person's would.
    pub fn click(&mut self, session: &str, x: i32, y: i32) -> Result<(), String> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            let params = format!(
                "{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"left\",\"buttons\":1,\"clickCount\":1}}"
            );
            self.call(Some(session), "Input.dispatchMouseEvent", &params)?;
        }
        Ok(())
    }

    /// Asks Chrome to close, gives it 5 s, then kills it; its stderr.
    pub fn stop(mut self) -> String {
        let id = self.next + 1;
        let _ = self
            .to
            .write_all(format!("{{\"id\":{id},\"method\":\"Browser.close\",\"params\":{{}}}}\0").as_bytes());
        let _ = self.to.flush();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if self.child.try_wait().unwrap().is_some() {
                self.stopped = true;
                break;
            }
            if Instant::now() > until {
                self.child.kill().ok();
                self.child.wait().ok();
                self.stopped = true;
                // Chrome's helpers can hold stderr open after a kill.
                return "(killed 5 s after Browser.close)".to_string();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let stderr = self.stderr.take().unwrap().join().unwrap_or_default();
        String::from_utf8_lossy(&stderr).into_owned()
    }
}

impl Drop for Cdp {
    fn drop(&mut self) {
        if !self.stopped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Whether the response to command `id` is a failure. Chrome writes a
/// response as `{"id":N,"result":…}` or `{"id":N,"error":…}`, so an
/// `"error"` inside a result (a profiled function named `error`, a page's
/// own text) is not one; a response with no result at all and an error
/// is, whatever its order.
fn failed(message: &str, id: u32) -> bool {
    message.contains(&format!("{{\"id\":{id},\"error\":"))
        || (!message.contains("\"result\":") && message.contains("\"error\":"))
}

#[test]
fn a_result_that_names_an_error_is_not_a_failure() {
    assert!(failed(r#"{"id":7,"error":{"code":-32000,"message":"No target"}}"#, 7));
    assert!(failed(r#"{"error":{"code":-32601},"id":7}"#, 7));
    assert!(!failed(
        r#"{"id":7,"result":{"profile":{"nodes":[{"id":3,"callFrame":{"functionName":"error"}}]}}}"#,
        7
    ));
    assert!(!failed(
        r#"{"id":7,"result":{"result":{"type":"string","value":"\"error\": none"}},"sessionId":"S"}"#,
        7
    ));
}

/// The value of the string field `name` in a protocol message. The fields
/// read here (ids and the page's line) hold no quote or backslash.
pub fn field<'a>(message: &'a str, name: &str) -> Result<&'a str, String> {
    let key = format!("\"{name}\":\"");
    let start = message.find(&key).ok_or_else(|| format!("no {name} in {message}"))? + key.len();
    let end = message[start..].find('"').ok_or_else(|| format!("no end of {name} in {message}"))?;
    Ok(&message[start..start + end])
}

/// The value of the number field `name` in a protocol message.
pub fn number(message: &str, name: &str) -> Result<f64, String> {
    let key = format!("\"{name}\":");
    let start = message.find(&key).ok_or_else(|| format!("no {name} in {message}"))? + key.len();
    let text: String =
        message[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
    text.parse().map_err(|e| format!("{name} in {message}: {e}"))
}

/// A JSON string of `text`.
pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The string a `Runtime.callFunctionOn` or `Runtime.evaluate` response gives
/// by value, with its JSON escapes undone.
pub fn string_value(message: &str) -> Result<String, String> {
    let key = "\"value\":\"";
    let start = message.find(key).ok_or_else(|| format!("no string value in {message}"))? + key.len();
    let mut out = String::new();
    let mut chars = message[start..].chars();
    loop {
        match chars.next() {
            None => return Err(format!("no end of the value in {message}")),
            Some('"') => return Ok(out),
            Some('\\') => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let unit = u32::from_str_radix(&hex, 16).map_err(|e| format!("\\u{hex}: {e}"))?;
                    out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                }
                Some(c) => out.push(c),
                None => return Err(format!("a lone backslash in {message}")),
            },
            Some(c) => out.push(c),
        }
    }
}

#[test]
fn a_string_value_is_unescaped() {
    assert_eq!(
        string_value(r#"{"id":3,"result":{"result":{"type":"string","value":"{\"ok\":{\"n\":1}}\n"}}}"#)
            .unwrap(),
        "{\"ok\":{\"n\":1}}\n"
    );
}
