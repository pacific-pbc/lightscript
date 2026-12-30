//! `lsc build --target dom --callable` (docs/j1-js-backend.md, "A callable for CDP"): a `.dom.lsc` file
//! that is a typed observer's source becomes one JavaScript function
//! expression for CDP's `Runtime.callFunctionOn`, and the sha256 of its bytes.
//!
//! 1. The files: `x.callable.js` and `x.callable.sha256`, no module, source map
//!    or comment; the text has no `import`, `export`, `import.meta`, `eval` or
//!    `Function(`; the first statement is the slot key, the sha256 of the file
//!    less that statement; the same source gives the same bytes in two folders,
//!    by `lsc build` and by lsc2's own form.
//! 2. The function, run under node in a world with no `process` (a `vm` context,
//!    as an isolated world has none), evaluated afresh for each call as CDP does:
//!    good arguments answer `{"ok": ...}`; an extra, an absent or a wrongly
//!    typed field, and text that is no JSON, answer `{"error":"bad_args"}` and
//!    the op does not run; an unknown op and `event` answer `unknown_op`; a
//!    failing op answers `failed` and ends the instance, after which only `read`
//!    and `dispose` run; the State carries across calls; another build in the
//!    same world does not answer for it; the slot is a non-enumerable,
//!    non-writable, non-configurable property.
//! 3. Each source rule of the build, each with its message, and `--callable`
//!    with another target.
//!
//! The per-call cost is printed (`cargo test --test callable_target --
//! --nocapture a_call_costs`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A fresh directory of its own: named for the test and the process and a
/// count, so that tests in one process (cargo test) and in processes of their
/// own (nextest) never share or wipe a folder.
fn scratch(name: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("callable_target").join(format!(
        "{name}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fixture's text (tests/callable_target/).
fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/callable_target").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
    path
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

/// `lsc` with `LSC_HAND_JSON=on`, which turns the baseline checks on.
fn lsc_hand(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_HAND_JSON", "on")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `lsc build --target dom --callable counter.dom.lsc -o obs` in `dir`.
fn build(dir: &Path, source: &str) -> Output {
    lsc(dir, &["build", "--target", "dom", "--callable", source, "-o", "obs"])
}

/// A build that succeeds.
fn built(dir: &Path, source: &str) {
    let out = build(dir, source);
    assert!(
        out.status.success(),
        "lsc build --callable {source} failed:\n{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A callable built from the fixture `name`, in a new folder: its path.
fn callable(name: &str, source: &str) -> PathBuf {
    let dir = scratch(name);
    write(&dir, "counter.dom.lsc", source);
    built(&dir, "counter.dom.lsc");
    dir.join("obs.callable.js")
}

/// The fixture counter, built in a folder of the test's own: its path and text.
fn counter() -> (PathBuf, String) {
    let path = callable("counter", &fixture("counter.dom.lsc"));
    let js = std::fs::read_to_string(&path).unwrap();
    (path, js)
}

/// `source` with `from` replaced by `to`, which must change it.
fn changed(source: &str, from: &str, to: &str) -> String {
    assert!(source.contains(from), "the fixture no longer holds {from:?}");
    source.replacen(from, to, 1)
}

// ---- the files ----

/// The build writes the function and its digest and nothing else: no module,
/// no source map. The digest file is the sha256 of the function's bytes and a
/// newline, the first statement binds the sha256 of the file less that
/// statement, and the text has no comment (a licence notice is the one kind a callable may carry: `a_callable_keeps_the_math_runtime_s_notices`) and none of the words a function
/// expression for CDP may not hold.
#[test]
fn the_build_writes_the_function_and_its_digest() {
    let dir = scratch("files");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    built(&dir, "counter.dom.lsc");
    assert_eq!(names(&dir), ["counter.dom.lsc", "obs.callable.js", "obs.callable.sha256"]);
    let bytes = std::fs::read(dir.join("obs.callable.js")).unwrap();
    let js = String::from_utf8(bytes.clone()).unwrap();
    let digest = std::fs::read_to_string(dir.join("obs.callable.sha256")).unwrap();
    assert_eq!(digest, format!("{}\n", sha256::hex(&sha256::digest(&bytes))), "the digest file");
    let lines: Vec<&str> = js.lines().collect();
    assert_eq!(lines[0], "function (op, args, node) {", "the frame's head");
    let key = lines[1]
        .strip_prefix("const $callableKey = \"")
        .and_then(|rest| rest.strip_suffix("\";"))
        .unwrap_or_else(|| panic!("the first statement is the slot key: {}", lines[1]));
    assert_eq!(key.len(), 64, "{key}");
    assert!(key.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{key}");
    let wrapped: String =
        std::iter::once(lines[0]).chain(lines[2..].iter().copied()).map(|l| format!("{l}\n")).collect();
    assert_eq!(
        key,
        sha256::hex(&sha256::digest(wrapped.as_bytes())),
        "the slot key is the sha256 of the file less its first statement"
    );
    assert_eq!(lines.last(), Some(&"}"));
    assert!(js.ends_with("}\n"));
    for line in &lines {
        assert!(!line.starts_with("//") && !line.contains("/*"), "a comment: {line}");
    }
    assert!(!js.contains("sourceMappingURL"), "a source map comment");
    forbidden(&js);
    // No page tail: no root, no script lookup.
    assert!(!js.contains("data-lsc-"), "the page's tail is in the callable");
}

/// The words a function expression for `Runtime.callFunctionOn` may not hold:
/// `import.meta`, `import(`, `eval(` and `Function(` where no identifier
/// character comes before them, and a line that starts `import ` or `export `.
/// Comment lines, the licence notices, are not code.
fn forbidden(js: &str) {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    for line in js.lines() {
        if line.starts_with("//") || line.starts_with("/*") || line.starts_with(" *") {
            continue;
        }
        assert!(!line.starts_with("import ") && !line.starts_with("export "), "an import or export: {line}");
        for word in ["import.meta", "import(", "eval(", "Function("] {
            for (at, _) in line.match_indices(word) {
                assert!(
                    line[..at].chars().next_back().is_some_and(ident),
                    "the callable holds {word:?}: {line}"
                );
            }
        }
    }
}

/// Build output depends on the source and the compiler alone: the same file in
/// two folders gives the same bytes and the same digest, as does lsc's own
/// command line, and `-o` names the files whatever its extension.
#[test]
fn the_same_source_gives_the_same_bytes_in_two_folders() {
    let source = fixture("counter.dom.lsc");
    let (one, two) = (scratch("same-one"), scratch("same-two/deeper"));
    for dir in [&one, &two] {
        write(dir, "counter.dom.lsc", &source);
        built(dir, "counter.dom.lsc");
    }
    for file in ["obs.callable.js", "obs.callable.sha256"] {
        assert!(
            std::fs::read(one.join(file)).unwrap() == std::fs::read(two.join(file)).unwrap(),
            "{file} differs"
        );
    }
    // lsc's form writes the same.
    let third = scratch("same-lsc");
    write(&third, "counter.dom.lsc", &source);
    let out = lsc(&third, &["--target", "dom", "--callable", "counter.dom.lsc", "-o", "obs"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for file in ["obs.callable.js", "obs.callable.sha256"] {
        assert!(
            std::fs::read(one.join(file)).unwrap() == std::fs::read(third.join(file)).unwrap(),
            "{file} differs in lsc's form"
        );
    }
    // `-o x.js` and `-o x.callable.js` name `x`, and without `-o` the file's name.
    for name in ["x.js", "x.callable.js", "x"] {
        let dir = scratch(&format!("named-{name}"));
        write(&dir, "counter.dom.lsc", &source);
        let out = lsc(&dir, &["build", "--target", "dom", "--callable", "counter.dom.lsc", "-o", name]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(names(&dir), ["counter.dom.lsc", "x.callable.js", "x.callable.sha256"], "-o {name}");
    }
    let dir = scratch("named-none");
    write(&dir, "counter.dom.lsc", &source);
    let out = lsc(&dir, &["build", "--target", "dom", "--callable", "counter.dom.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(names(&dir), ["counter.dom.callable.js", "counter.dom.callable.sha256", "counter.dom.lsc"]);
}

// ---- calls, under node ----

/// One step of a script: the callable `file` (an index) called with `op` and
/// `args` (JSON text, or a raw JavaScript value for `raw`), a look at the
/// world's own properties, or a piece of the test's own JavaScript.
enum Step<'a> {
    Call(usize, &'a str, &'a str),
    /// The callable, called with a JavaScript `op` and `args` given as source.
    Raw(usize, &'a str, &'a str),
    /// The properties of the world whose names are 64 hex digits, as
    /// `name:enumerable,writable,configurable` joined by spaces.
    Slots,
    /// The body of a JavaScript function, run in node's own context with
    /// `control` (tests/callable_target/fakedom.js: fire a page event,
    /// advance the timers, count what is installed), `win`, `document` and
    /// `callq(file, op, args)` (a call that gives its answer): its result,
    /// as text, is the step's answer.
    Js(&'a str),
}

fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Runs `steps` in one `vm` world that has no `process`, no `require` and no
/// `console`, only what an isolated world has that node's `vm` does not: a
/// small stand-in for the page (`performance`, timers that a test advances,
/// `TextEncoder`, `TextDecoder`, `crypto` and tests/callable_target/fakedom.js's
/// document, observer and event targets), and returns the answer of each step.
/// The function's text is compiled afresh for each call, as
/// `Runtime.callFunctionOn` does.
fn run(files: &[&Path], steps: &[Step]) -> Vec<String> {
    run_with(files, steps, "{}")
}

/// `run`, with the fake page's `options` (JSON text: `stickyRemove`, `noOwnerDocument`).
fn run_with(files: &[&Path], steps: &[Step], options: &str) -> Vec<String> {
    let dir = scratch("run");
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/callable_target/fakedom.js");
    let mut script = format!(
        "const vm = require('vm'); const fs = require('fs');\nconst {{ world, control, win, document }} = require({})(vm, {});\nconst texts = [];\n",
        js_string(fake.to_str().unwrap()),
        options
    );
    for file in files {
        script.push_str(&format!(
            "texts.push(fs.readFileSync({}, 'utf8'));\n",
            js_string(file.to_str().unwrap())
        ));
    }
    script.push_str(
        "function callq(i, op, args, node) {\n  const f = vm.runInContext('(' + texts[i] + ')', world);\n  return f(op, args, node);\n}\nfunction call(i, op, args) {\n  const r = callq(i, op, args);\n  console.log(typeof r === 'string' ? r : 'NOT A STRING: ' + typeof r);\n}\n",
    );
    for step in steps {
        match step {
            Step::Call(i, op, args) => {
                script.push_str(&format!("call({i}, {}, {});\n", js_string(op), js_string(args)))
            }
            Step::Raw(i, op, args) => script.push_str(&format!("call({i}, {op}, {args});\n")),
            Step::Slots => script.push_str(
                "console.log(vm.runInContext(\"Object.getOwnPropertyNames(globalThis).filter(n => /^[0-9a-f]{64}$/.test(n)).map(n => { const d = Object.getOwnPropertyDescriptor(globalThis, n); return n.slice(0, 8) + ':' + d.enumerable + ',' + d.writable + ',' + d.configurable; }).join(' ')\", world));\n",
            ),
            Step::Js(body) => script.push_str(&format!("console.log(String((function () {{\n{body}\n}})()));\n")),
        }
    }
    let path = write(&dir, "run.js", &script);
    let out = Command::new("node").arg(&path).stdin(Stdio::null()).output().unwrap_or_else(|e| {
        panic!("node must run on a host that builds LightScript (tests/support/tsc.rs's host facts): {e}")
    });
    assert!(out.status.success(), "node failed:\n{}{}", text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), steps.len(), "one answer for each step:\n{}", text(&out.stdout));
    lines
}

const ADD: &str =
    r#"{"by":5,"label":"a","tags":[{"name":"x","weight":1},{"name":"y","weight":2}],"loud":false}"#;
const READ: &str = r#"{"peek":false}"#;
const NONE: &str = r#"{"none":true}"#;

/// The file is one function expression: node compiles `(file)` as a function
/// of three parameters (the op, the arguments and the bound node), and does not run it.
#[test]
fn the_file_is_one_function_expression() {
    let (path, js) = counter();
    let dir = scratch("expression");
    let script = write(
        &dir,
        "parse.js",
        &format!(
            "const vm = require('vm'); const fs = require('fs');\nconst text = fs.readFileSync({}, 'utf8');\nconst f = new vm.Script('(' + text + ')').runInNewContext({{}});\nconsole.log(typeof f, f.length);\n// As a statement it is a syntax error: a function declaration needs a name, so it is an expression.\nlet statement = true;\ntry {{ new vm.Script(text); }} catch (e) {{ statement = e instanceof SyntaxError ? false : true; }}\nconsole.log(statement);\n",
            js_string(path.to_str().unwrap())
        ),
    );
    let out = Command::new("node").arg(&script).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "function 3\nfalse\n");
    // Not a declaration: the head has no name.
    assert!(js.starts_with("function (op, args, node) {\n"));
}

/// Good arguments answer `{"ok": receipt}`; the State is the first call's and
/// carries across calls, each evaluated afresh; the clock and a float
/// receipt answer too.
#[test]
fn a_good_call_answers_ok_and_the_state_carries_across_calls() {
    let (path, _) = counter();
    let got = run(
        &[&path],
        &[
            Step::Call(0, "add", ADD),
            Step::Call(0, "add", ADD),
            Step::Call(0, "read", READ),
            Step::Call(0, "stamp", NONE),
            Step::Call(0, "ratio", NONE),
            Step::Call(0, "dispose", r#"{"reason":"done"}"#),
            Step::Call(0, "read", READ),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"total":5,"calls":1,"label":"a","tags":2}}"#);
    assert_eq!(got[1], r#"{"ok":{"total":10,"calls":2,"label":"a","tags":2}}"#);
    assert_eq!(got[2], r#"{"ok":{"total":10,"calls":2,"label":"a","tags":0}}"#);
    let stamp = got[3]
        .strip_prefix(r#"{"ok":{"at_ms":"#)
        .and_then(|r| r.strip_suffix("}}"))
        .unwrap_or_else(|| panic!("{}", got[3]));
    let (ms, ns) = stamp.split_once(r#","at_ns":"#).unwrap_or_else(|| panic!("{stamp}"));
    let (ms, ns): (u128, u128) = (ms.parse().unwrap(), ns.parse().unwrap());
    assert!(
        ns / 1_000_000 == ms || ns / 1_000_000 == ms + 1,
        "monoMs {ms} is the floor of monoNs {ns} in ms"
    );
    assert_eq!(got[4], r#"{"ok":{"half":0.5}}"#);
    assert_eq!(got[5], r#"{"ok":{"calls":2}}"#);
    assert_eq!(got[6], r#"{"ok":{"total":0,"calls":2,"label":"a","tags":0}}"#, "dispose cleared the total");
}

/// Arguments that are not exactly the op's struct are refused with the same
/// short answer, whatever they hold, and the op does not run: `read` after
/// them shows the State untouched.
#[test]
fn bad_arguments_are_refused_and_the_op_does_not_run() {
    let (path, _) = counter();
    let bad = [
        // an extra field
        r#"{"by":5,"label":"a","tags":[],"loud":false,"extra":1}"#,
        // an absent field, and an absent nullable one
        r#"{"by":5,"label":"a","tags":[]}"#,
        r#"{"by":5,"tags":[],"loud":false}"#,
        // a wrong type, a value out of its range, a nullable sent as 0
        r#"{"by":"5","label":"a","tags":[],"loud":false}"#,
        r#"{"by":5000,"label":"a","tags":[],"loud":false}"#,
        r#"{"by":5,"label":0,"tags":[],"loud":false}"#,
        // a nested struct with an extra or an absent field
        r#"{"by":5,"label":"a","tags":[{"name":"x","weight":1,"more":2}],"loud":false}"#,
        r#"{"by":5,"label":"a","tags":[{"name":"x"}],"loud":false}"#,
        // not an object, not JSON, empty, and a secret that must not come back
        "[]",
        "5",
        "not json",
        "",
        r#"{"by":5,"label":"SECRET-xyz","tags":[],"loud":"SECRET-xyz"}"#,
    ];
    let mut steps: Vec<Step> = bad.iter().map(|args| Step::Call(0, "add", args)).collect();
    steps.push(Step::Raw(0, "'add'", "undefined"));
    steps.push(Step::Raw(0, "'add'", "{ by: 5 }"));
    steps.push(Step::Call(0, "read", READ));
    let got = run(&[&path], &steps);
    for (i, answer) in got[..bad.len() + 2].iter().enumerate() {
        assert_eq!(answer, r#"{"error":"bad_args"}"#, "case {i}");
    }
    assert_eq!(got.last().unwrap(), r#"{"ok":{"total":0,"calls":0,"label":null,"tags":0}}"#, "an op ran");
}

/// An op that is not one of the file's `pub fn`s, `event` among them, is
/// `unknown_op`, even with arguments that would not decode; a call with a
/// value that is no string is refused the same way.
#[test]
fn an_unknown_op_and_event_are_unknown_op() {
    let (path, _) = counter();
    let got = run(
        &[&path],
        &[
            Step::Call(0, "nope", ADD),
            Step::Call(0, "event", NONE),
            Step::Call(0, "event", "not json"),
            Step::Call(0, "", ""),
            Step::Call(0, "Add", ADD),
            Step::Call(0, "__proto__", NONE),
            Step::Call(0, "constructor", NONE),
            Step::Call(0, "deep", NONE),
            Step::Raw(0, "5", "''"),
            Step::Raw(0, "undefined", "undefined"),
            Step::Call(0, "read", READ),
        ],
    );
    for (i, answer) in got[..got.len() - 1].iter().enumerate() {
        assert_eq!(answer, r#"{"error":"unknown_op"}"#, "case {i}");
    }
}

/// An op that fails answers `failed` and ends the instance: after it, `read`
/// and `dispose` still answer and every other op answers `ended`. A failure
/// in `read` after the ending answers `failed` again and ends nothing more.
/// No answer holds a stack, the page's text or the argument.
#[test]
fn a_failing_op_ends_the_instance() {
    let (path, _) = counter();
    let got = run(
        &[&path],
        &[
            Step::Call(0, "add", ADD),
            Step::Call(0, "boom", r#"{"depth":2000000000}"#),
            Step::Call(0, "add", ADD),
            Step::Call(0, "stamp", NONE),
            Step::Call(0, "ratio", NONE),
            Step::Call(0, "boom", r#"{"depth":2000000000}"#),
            Step::Call(0, "nope", NONE),
            Step::Call(0, "add", "not json"),
            Step::Call(0, "read", READ),
            Step::Call(0, "read", r#"{"peek":true}"#),
            Step::Call(0, "read", READ),
            Step::Call(0, "dispose", r#"{"reason":"done"}"#),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"total":5,"calls":1,"label":"a","tags":2}}"#);
    assert_eq!(got[1], r#"{"error":"failed"}"#);
    for i in [2, 3, 4, 5, 7] {
        assert_eq!(got[i], r#"{"error":"ended"}"#, "case {i}");
    }
    assert_eq!(got[6], r#"{"error":"unknown_op"}"#);
    assert_eq!(got[8], r#"{"ok":{"total":5,"calls":1,"label":"a","tags":0}}"#, "read after the ending");
    assert_eq!(got[9], r#"{"error":"failed"}"#, "a failure in read after the ending");
    assert_eq!(got[10], r#"{"ok":{"total":5,"calls":1,"label":"a","tags":0}}"#, "read still answers");
    assert_eq!(got[11], r#"{"ok":{"calls":1}}"#, "dispose still answers");
}

/// A failure in `read` before any ending is a failing op: it ends the
/// instance, so a later op answers `ended`.
#[test]
fn a_failure_in_read_ends_the_instance() {
    let (path, _) = counter();
    let got = run(
        &[&path],
        &[Step::Call(0, "read", r#"{"peek":true}"#), Step::Call(0, "add", ADD), Step::Call(0, "read", READ)],
    );
    assert_eq!(got[0], r#"{"error":"failed"}"#);
    assert_eq!(got[1], r#"{"error":"ended"}"#);
    assert_eq!(got[2], r#"{"ok":{"total":0,"calls":0,"label":null,"tags":0}}"#);
}

/// A second build in the same world has a slot of its own and does not answer
/// for the first, and the first does not answer for it; each slot is a
/// non-enumerable, non-writable, non-configurable property of the world.
#[test]
fn another_build_in_the_same_world_does_not_share_the_state() {
    let (path, _) = counter();
    let dir = scratch("other");
    write(&dir, "counter.dom.lsc", &fixture("other.dom.lsc"));
    built(&dir, "counter.dom.lsc");
    let other = dir.join("obs.callable.js");
    assert_ne!(
        std::fs::read_to_string(&path).unwrap().lines().nth(1),
        std::fs::read_to_string(&other).unwrap().lines().nth(1),
        "two builds that differ share a slot key"
    );
    let got = run(
        &[&path, &other],
        &[
            Step::Slots,
            Step::Call(0, "add", ADD),
            Step::Call(1, "add", ADD),
            Step::Call(0, "add", ADD),
            Step::Call(1, "read", READ),
            Step::Call(0, "read", READ),
            Step::Slots,
        ],
    );
    assert_eq!(got[0], "");
    assert_eq!(got[1], r#"{"ok":{"total":5,"calls":1,"label":"a","tags":2}}"#);
    assert_eq!(
        got[2], r#"{"ok":{"total":1005,"calls":1,"label":"a","tags":2}}"#,
        "the other build has a State of its own"
    );
    assert_eq!(got[3], r#"{"ok":{"total":10,"calls":2,"label":"a","tags":2}}"#);
    assert_eq!(got[4], r#"{"ok":{"total":1005,"calls":1,"label":"a","tags":0}}"#);
    assert_eq!(got[5], r#"{"ok":{"total":10,"calls":2,"label":"a","tags":0}}"#);
    let slots: Vec<&str> = got[6].split(' ').collect();
    assert_eq!(slots.len(), 2, "{}", got[6]);
    for slot in slots {
        assert!(slot.ends_with(":false,false,false"), "{slot}");
    }
}

/// The cost of a call: the function's text
/// compiled afresh in each call (as `Runtime.callFunctionOn` compiles it; V8's
/// in-isolate compilation cache is warm after the first), and the same function
/// object called again. Printed; the assertion is only that each p99 is under
/// 100 ms.
#[test]
fn a_call_costs() {
    let (path, js) = counter();
    let dir = scratch("cost");
    let script = write(
        &dir,
        "cost.js",
        &format!(
            "const vm = require('vm'); const fs = require('fs');\nconst text = '(' + fs.readFileSync({}, 'utf8') + ')';\nconst world = vm.createContext({{ performance, TextEncoder, TextDecoder, crypto, setTimeout() {{ return 1; }}, clearTimeout() {{}} }});\nconst args = {};\nfunction pct(a, p) {{ a.sort((x, y) => x - y); return a[Math.min(a.length - 1, Math.floor(a.length * p))]; }}\nconst fresh = [], same = [];\nconst f0 = vm.runInContext(text, world); f0('add', args);\nfor (let i = 0; i < 300; i++) {{ const t = performance.now(); const f = vm.runInContext(text, world); f('read', '{{\"peek\":false}}'); fresh.push(performance.now() - t); }}\nfor (let i = 0; i < 300; i++) {{ const t = performance.now(); f0('read', '{{\"peek\":false}}'); same.push(performance.now() - t); }}\nconsole.log(JSON.stringify({{ fresh_p50: pct(fresh, 0.5), fresh_p99: pct(fresh, 0.99), same_p50: pct(same, 0.5), same_p99: pct(same, 0.99) }}));\n",
            js_string(path.to_str().unwrap()),
            js_string(ADD)
        ),
    );
    let out = Command::new("node").arg(&script).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let line = text(&out.stdout);
    println!("callable of {} bytes, per call in ms: {}", js.len(), line.trim());
    for key in ["fresh_p99", "same_p99"] {
        let at = line.find(key).unwrap() + key.len() + 2;
        let value: f64 = line[at..].split([',', '}']).next().unwrap().parse().unwrap();
        assert!(value < 100.0, "{key} = {value} ms");
    }
}

// ---- the source rules ----

/// Builds `source` as counter.dom.lsc, which must fail with exit status 1, no
/// output file, and `expected` in its message.
fn refuses(name: &str, source: &str, expected: &str) {
    let dir = scratch(name);
    write(&dir, "counter.dom.lsc", source);
    let out = build(&dir, "counter.dom.lsc");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{name} built:\n{stderr}");
    assert!(stderr.contains(expected), "{name}: expected {expected:?} in:\n{stderr}");
    assert_eq!(names(&dir), ["counter.dom.lsc"], "{name} wrote a file");
}

const WIRE: &str = "@wire(unknown: reject, absent: reject)\n";

#[test]
fn a_callable_has_no_main() {
    let source = fixture("counter.dom.lsc") + "\nfn main():\n  pass\n";
    refuses("main", &source, "a callable has no `main`");
}

#[test]
fn a_callable_has_no_service() {
    let source = fixture("counter.dom.lsc") + "\nservice Cache:\n  let n: int = 0\n";
    refuses("service", &source, "a callable has no `service`, and `Cache` is one");
}

#[test]
fn a_callable_needs_a_pub_state_with_defaults() {
    let source = fixture("counter.dom.lsc");
    refuses("no-state", &changed(&source, "pub struct State:", "pub struct Statee:"), "has none");
    refuses("state-not-pub", &changed(&source, "pub struct State:", "struct State:"), "`State` is not `pub`");
    refuses(
        "state-default",
        &changed(&source, "  calls: int = 0\n  label", "  calls: int\n  label"),
        "`State.calls` has no default",
    );
}

#[test]
fn a_callable_needs_read_and_dispose() {
    let source = fixture("counter.dom.lsc");
    refuses(
        "no-read",
        &changed(&source, "pub fn read(", "fn read("),
        "a callable exports `read`, and this file has no `pub fn read`",
    );
    refuses(
        "no-dispose",
        &changed(&source, "pub fn dispose(", "fn dispose("),
        "a callable exports `dispose`, and this file has no `pub fn dispose`",
    );
}

#[test]
fn every_other_pub_fn_is_an_op_of_the_stated_shape() {
    let source = fixture("counter.dom.lsc");
    let stamp = "pub fn stamp[clock](mut s: State, a: NoArgs) -> Stamp:";
    refuses(
        "state-not-mut",
        &changed(&source, stamp, "pub fn stamp[clock](s: State, a: NoArgs) -> Stamp:"),
        "the first parameter of op `stamp` is `mut s: State`",
    );
    refuses(
        "arg-not-struct",
        &changed(&source, stamp, "pub fn stamp[clock](mut s: State, a: int) -> Stamp:"),
        "the second parameter of op `stamp` is a struct declared in this file",
    );
    refuses(
        "one-parameter",
        &changed(&source, stamp, "pub fn stamp[clock](mut s: State) -> Stamp:"),
        "`pub fn stamp` is not an op: it takes two parameters",
    );
    refuses(
        "receipt-not-struct",
        &changed(&source, stamp, "pub fn stamp[clock](mut s: State, a: NoArgs) -> int:"),
        "op `stamp` returns one struct declared in this file",
    );
    // `event` is the page events' handler, of one shape, and never an op.
    let event = "\npub fn event(mut s: State, a: NoArgs) -> Disposed:\n  Disposed(calls: 0)\n";
    refuses("event", &(source.clone() + event), "the second parameter of `event` is a `dom.read.Event`");
    refuses(
        "event-one-parameter",
        &(source.clone() + "\npub fn event(mut s: State) -> null:\n  null\n"),
        "`pub fn event` takes two parameters, the State and a `dom.read.Event`",
    );
    refuses(
        "event-not-mut",
        &(source.clone() + "\npub fn event(s: State, e: dom.read.Event) -> null:\n  null\n"),
        "the first parameter of `event` is `mut s: State`",
    );
    refuses(
        "event-returns",
        &(source.clone() + "\npub fn event(mut s: State, e: dom.read.Event) -> int:\n  0\n"),
        "`pub fn event` returns `null`",
    );
    // A helper without `pub` is no op, and a `pub` one that is not one is refused.
    refuses("pub-helper", &changed(&source, "fn deep(", "pub fn deep("), "`pub fn deep` is not an op");
}

#[test]
fn an_op_may_not_wait_and_lists_clock_dom_read_and_dom_status_only() {
    let source = fixture("counter.dom.lsc");
    refuses(
        "wait",
        &changed(&source, "  Stamp(at_ms", "  await clock.sleepMs(1)\n  Stamp(at_ms"),
        "a callable's functions may not wait",
    );
    refuses(
        "wait-arrow",
        &changed(&source, "  Stamp(at_ms", "  later <= clock.sleepMs(1)\n  Stamp(at_ms"),
        "a callable's functions may not wait",
    );
    for (list, expected) in [
        ("[clock, log]", "`stamp` lists `log`, and a callable may list `clock`"),
        ("[clock, dom]", "`stamp` lists `dom`, and a callable may list `clock`"),
        ("[clock, dom.tree]", "`stamp` lists `dom.tree`, and a callable may list `clock`"),
        ("[clock, net]", "`stamp` lists `net`, and a callable may list `clock`"),
        ("[clock, storage]", "`stamp` lists `storage`, and a callable may list `clock`"),
        ("[clock, random]", "`stamp` lists `random`, and a callable may list `clock`"),
        ("[clock, cpu]", "`stamp` lists `cpu`, and a callable may list `clock`"),
        ("[clock, task]", "`stamp` lists `task`, and a callable may not start or wait for a task"),
    ] {
        refuses(
            &format!("caps-{}", list.trim_matches(|c| c == '[' || c == ']').replace([',', ' ', '.'], "-")),
            &changed(&source, "pub fn stamp[clock](", &format!("pub fn stamp{list}(")),
            expected,
        );
    }
}

/// Every struct an argument reaches, nested ones and those behind a `List`,
/// a `| null` or a union included, needs `@wire(unknown: reject, absent:
/// reject)` and none of the labels that loosen a decode.
#[test]
fn an_argument_struct_must_refuse_what_does_not_match() {
    let source = fixture("counter.dom.lsc");
    // The top struct, a nested one, and one mark only.
    refuses(
        "wire-top",
        &changed(&source, &format!("{WIRE}struct AddArgs:"), "struct AddArgs:"),
        "`AddArgs` is reached by an op's argument",
    );
    refuses(
        "wire-nested",
        &changed(&source, &format!("{WIRE}struct Tag:"), "struct Tag:"),
        "`Tag` is reached by an op's argument",
    );
    refuses(
        "wire-unknown-only",
        &changed(&source, &format!("{WIRE}struct Tag:"), "@wire(unknown: reject)\nstruct Tag:"),
        "`Tag` is reached by an op's argument",
    );
    refuses(
        "wire-absent-only",
        &changed(&source, &format!("{WIRE}struct Tag:"), "@wire(absent: reject)\nstruct Tag:"),
        "`Tag` is reached by an op's argument",
    );
    // A struct no argument reaches may be written as it likes: the receipts.
    let loose = changed(&source, "struct Counted:", "@wire(absent: reject, read: lenient)\nstruct Counted:");
    callable("receipt-lenient", &loose);
    // A union alias's members, and an enum.
    let union = changed(
        &changed(&source, "  loud: bool\n", "  loud: bool\n  shape: Shape\n  kind: Kind = .big\n"),
        &format!("{WIRE}struct ReadArgs:"),
        "struct Circle:\n  r: int\n\nstruct Sq:\n  s: int\n\ntype Shape = Circle | Sq\n\ntype Kind = .big | .small\n\n@wire(unknown: reject, absent: reject)\nstruct ReadArgs:",
    );
    refuses("wire-union", &union, "`Circle` is reached by an op's argument");
    // Loosening labels, each on its own.
    refuses(
        "read-lenient",
        &changed(
            &source,
            &format!("{WIRE}struct Tag:"),
            "@wire(unknown: reject, absent: reject, read: lenient)\nstruct Tag:",
        ),
        "`Tag` says `@wire(read: lenient)`",
    );
    for (field, line, label) in [
        ("  tags: List<Tag>\n", "  @wire(nested: lenient)\n", "nested"),
        ("  tags: List<Tag>\n", "  @wire(items: lenient)\n", "items"),
        ("  loud: bool\n", "  @wire(omit: default)\n", "omit"),
        ("  by: int in 0..1000\n", "  @wire(bad: absent)\n", "bad"),
        ("  label: str | null\n", "  @wire(bad: null)\n", "bad"),
        ("  weight: int in 0..100\n", "  @wire(bad: absent)\n", "bad"),
    ] {
        refuses(
            &format!("label-{label}-{}", line.trim().replace([' ', '(', ')', ':', '@'], "")),
            &changed(&source, field, &format!("{line}{field}")),
            &format!("says `@wire({label}:)`, which loosens the decode of an argument"),
        );
    }
}

#[test]
fn argument_and_receipt_fields_are_data() {
    let source = fixture("counter.dom.lsc");
    refuses(
        "map-argument",
        &changed(&source, "  loud: bool\n", "  loud: bool\n  more: Map<str, int>\n"),
        "`Map<str, int>` is not",
    );
    refuses(
        "bytes-receipt",
        &changed(
            &source,
            "struct Disposed:\n  calls: int\n",
            "struct Disposed:\n  calls: int\n  raw: Bytes\n",
        ),
        "`Bytes` is not",
    );
    refuses(
        "unknown-type",
        &changed(&source, "  loud: bool\n", "  loud: bool\n  more: Elsewhere\n"),
        "`Elsewhere` is not",
    );
}

/// `--callable` is `--target dom`'s: with another target it is refused in `lsc build` and in lsc2's own form, and with none in `lsc build`; and it builds one file.
#[test]
fn callable_is_refused_with_another_target_and_for_a_folder() {
    let dir = scratch("elsewhere");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    write(&dir, "plain.lsc", "pub fn one() -> int:\n  1\n");
    let want = "`--callable` builds a callable for CDP's `Runtime.callFunctionOn` from a `.dom.lsc` file: use it with `--target dom`";
    for args in [
        vec!["build", "--target", "node", "--callable", "plain.lsc", "-o", "x"],
        vec!["build", "--target", "js", "--callable", "plain.lsc", "-o", "x"],
        vec!["build", "--callable", "plain.lsc", "-o", "x"],
        vec!["--target", "node", "--callable", "plain.lsc", "-o", "x"],
        vec!["--target", "js", "--callable", "plain.lsc", "-o", "x"],
    ] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert!(!out.status.success() && stderr.contains(want), "{}: {stderr}", args.join(" "));
    }
    assert_eq!(names(&dir), ["counter.dom.lsc", "plain.lsc"], "a refused build wrote a file");
    // One file, not a folder or several.
    let one = "`--callable` builds one `.dom.lsc` file, not a folder or several files";
    write(&dir, "second.dom.lsc", &fixture("other.dom.lsc"));
    for args in [
        vec!["build", "--target", "dom", "--callable", ".", "-o", "x"],
        vec!["build", "--target", "dom", "--callable", "counter.dom.lsc", "second.dom.lsc", "-o", "x"],
    ] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert!(!out.status.success() && stderr.contains(one), "{}: {stderr}", args.join(" "));
    }
    // The page build is as before: a `main`-less file is no page.
    let out = lsc(&dir, &["build", "--target", "dom", "counter.dom.lsc", "-o", "page"]);
    assert!(!out.status.success(), "a callable's source built as a page");
    assert!(text(&out.stderr).contains("no `fn main()` found"), "{}", text(&out.stderr));
}

/// A callable's source that does not type-check is refused as any program is,
/// at its own line: the dispatcher the build appends moves no line of the
/// file.
#[test]
fn a_type_error_names_the_line_in_the_file() {
    let source =
        changed(&fixture("counter.dom.lsc"), "  Disposed(calls: s.calls)", "  Disposed(calls: \"x\")");
    let line = source.lines().position(|l| l.contains("Disposed(calls: \"x\")")).unwrap() + 1;
    refuses("type-error", &source, &format!("counter.dom.lsc:{line}:"));
}

// ---- more calls ----

/// A receipt that cannot be encoded (a float that is not finite) answers
/// `failed`, as a throw does, and ends the instance: another op then answers
/// `ended` and `read` still answers.
#[test]
fn a_receipt_that_cannot_be_encoded_fails_and_ends_the_instance() {
    let (path, _) = counter();
    let got = run(
        &[&path],
        &[
            Step::Call(0, "blowup", NONE),
            Step::Call(0, "add", ADD),
            Step::Call(0, "ratio", NONE),
            Step::Call(0, "read", READ),
        ],
    );
    assert_eq!(got[0], r#"{"error":"failed"}"#);
    assert_eq!(got[1], r#"{"error":"ended"}"#);
    assert_eq!(got[2], r#"{"error":"ended"}"#);
    assert_eq!(got[3], r#"{"ok":{"total":0,"calls":0,"label":null,"tags":0}}"#);
}

/// A receipt struct with `@check` builds (its encode may fail, so the
/// dispatcher handles the error: `callableMayFail`'s `@check` arm) and answers.
#[test]
fn a_receipt_with_a_check_builds_and_answers() {
    let (path, _) = counter();
    let got = run(&[&path], &[Step::Call(0, "checked", NONE)]);
    assert_eq!(got[0], r#"{"ok":{"n":5}}"#);
}

// ---- licence notices ----

/// The `math` runtime's Sun, Arm and musl notices are `//` lines that the shake
/// keeps on purpose; a callable that calls `math.pow` keeps them, and only the
/// build's own marker lines go. The call answers.
#[test]
fn a_callable_keeps_the_math_runtime_s_notices() {
    let dir = scratch("math");
    write(&dir, "math.dom.lsc", &fixture("math.dom.lsc"));
    let out = lsc(&dir, &["build", "--target", "dom", "--callable", "math.dom.lsc", "-o", "obs"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let js = std::fs::read_to_string(dir.join("obs.callable.js")).unwrap();
    for notice in [
        "// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.",
        "// Copyright 2004 Sun Microsystems, Inc.  All Rights Reserved.",
        "// Copyright (c) 2018, Arm Limited.",
        "// Copyright (c) 2017-2018, Arm Limited.",
        "// Copyright \u{a9} 2005-2020 Rich Felker, et al.",
    ] {
        assert!(js.contains(notice), "the notice {notice:?} is gone");
    }
    assert!(!js.contains("runtime ready") && !js.contains("// ---"), "a marker line is left");
    forbidden(&js);
    let got = run(
        &[&dir.join("obs.callable.js")],
        &[Step::Call(0, "power", r#"{"x":2.0,"y":10.0}"#), Step::Call(0, "read", r#"{"none":true}"#)],
    );
    assert!(got[0].starts_with(r#"{"ok":{"value":1024"#), "{}", got[0]);
    assert_eq!(got[1], r#"{"ok":{"calls":1}}"#);
}

/// A linked package's LICENSE stays, once, as a `/*!` comment inside the frame.
#[test]
fn a_callable_keeps_a_linked_package_s_licence() {
    let dir = scratch("licensed");
    write(&dir, "licensed.dom.lsc", &fixture("licensed.dom.lsc"));
    write(&dir, "deps/acme/greet/greet.lsc", "pub fn hi() -> str: \"hi\"\n");
    write(&dir, "deps/acme/LICENSE", "Acme licence\n\nCopyright (c) Acme\n");
    let out = lsc(
        &dir,
        &[
            "build",
            "--target",
            "dom",
            "--callable",
            "--dep",
            "acme=deps/acme",
            "licensed.dom.lsc",
            "-o",
            "obs",
        ],
    );
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let js = std::fs::read_to_string(dir.join("obs.callable.js")).unwrap();
    let notice = "/*!\n * Acme licence\n *\n * Copyright (c) Acme\n */\n";
    assert_eq!(
        js.matches(notice).count(),
        1,
        "the package's licence, once:\n{}",
        &js[js.len().saturating_sub(600)..]
    );
    // Inside the function: before its last statements, and the file still ends the frame.
    assert!(js.find(notice).unwrap() < js.rfind("return $callableRun;").unwrap());
    assert!(js.ends_with("})()(op, args, node);\n}\n"));
    let got = run(&[&dir.join("obs.callable.js")], &[Step::Call(0, "hello", r#"{"none":true}"#)]);
    assert_eq!(got[0], r#"{"ok":{"text":"hi"}}"#);
}

// ---- the forbidden words ----

/// `eval(`, `Function(` and `import(` are refused as words of their own, not
/// inside a longer name: a generated `$f_retrieval(` or `toFunction(` builds.
#[test]
fn a_name_that_ends_in_eval_or_function_is_no_eval_or_function() {
    let source = changed(
        &changed(
            &fixture("counter.dom.lsc"),
            "  Ratio(half: 0.5)",
            "  Ratio(half: toFunction(retrieval(0)) + 0.5)",
        ),
        "fn deep(",
        "fn retrieval(n: int in 0..10) -> float64:\n  0.0\n\nfn toFunction(x: float64) -> float64:\n  x\n\nfn deep(",
    );
    let path = callable("boundary", &source);
    let js = std::fs::read_to_string(&path).unwrap();
    assert!(js.contains("retrieval(") && js.contains("toFunction("), "the names are gone from the text");
    let got = run(&[&path], &[Step::Call(0, "ratio", NONE)]);
    assert_eq!(got[0], r#"{"ok":{"half":0.5}}"#);
    // A string that holds the word is the word.
    let string = changed(&fixture("counter.dom.lsc"), "  now s.total = 0\n", "  now s.label = \"eval(\"\n");
    refuses("eval-string", &string, "a callable has no `eval(`");
}

// ---- more refusals ----

/// A source inside a package is refused as a folder is; `--callable` given
/// twice is refused; an output that is the source's own file is not written.
#[test]
fn a_package_a_repeated_flag_and_an_output_that_is_the_source() {
    let dir = scratch("package");
    write(
        &dir,
        "package.lsc",
        "Package(\n  name: \"acme/obs\"\n  version: \"0.1.0\"\n  capabilities: [clock]\n  deps: []\n)\n",
    );
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    let out = build(&dir, "counter.dom.lsc");
    assert!(!out.status.success(), "a package's file built");
    assert!(
        text(&out.stderr).contains("`--callable` builds one `.dom.lsc` file, not a folder or several files"),
        "{}",
        text(&out.stderr)
    );

    let dir = scratch("twice");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    let out =
        lsc(&dir, &["build", "--target", "dom", "--callable", "--callable", "counter.dom.lsc", "-o", "obs"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("`--callable` is given twice"), "{}", text(&out.stderr));
    assert_eq!(names(&dir), ["counter.dom.lsc"]);

    // The output's own name is a second name for the source file.
    let dir = scratch("overwrite");
    let source = write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    std::fs::hard_link(&source, dir.join("obs.callable.js")).unwrap();
    let out = build(&dir, "counter.dom.lsc");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("would overwrite it; pass `-o <out>`"), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("obs.callable.js")).unwrap(), fixture("counter.dom.lsc"));
}

// ---- `lsc check --callable` and `lsc migrate --callable` ----

/// `lsc check --target dom --callable <source>` in `dir`.
fn check(dir: &Path, source: &str) -> Output {
    lsc(dir, &["check", "--target", "dom", "--callable", source])
}

/// `lsc migrate`'s project: a `.git` folder, so that no record above `dir`
/// is read, and the record of a first `migrate --record`, so that no
/// migration is due.
fn migrate_project(name: &str, files: &[(&str, String)]) -> PathBuf {
    let dir = scratch(name);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (file, source) in files {
        write(&dir, file, source);
    }
    let out = lsc(&dir, &["migrate", "--record"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    dir
}

/// Each file under `dir` but `.git`, by its path under `dir`, with its bytes.
fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, at: &Path, found: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(at).unwrap().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                found.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, dir, &mut found);
    found.sort();
    found
}

/// A good callable passes `check --callable`, as it builds, with what the
/// build prints and no file written.
#[test]
fn check_passes_a_good_callable_and_writes_no_file() {
    let dir = scratch("check-good");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    let out = check(&dir, "counter.dom.lsc");
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(names(&dir), ["counter.dom.lsc"], "a check wrote a file");
    // What the build prints (its warnings) is what the check prints.
    let built = build(&dir, "counter.dom.lsc");
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(text(&out.stderr), text(&built.stderr), "the check's output is not the build's");
    // The page's check of the same file is as before.
    let out = lsc(&dir, &["check", "--target", "dom", "counter.dom.lsc"]);
    assert!(!out.status.success(), "a callable's source passed as a page");
}

/// Each refusal of the build is the check's, in the build's words: the same
/// text on standard error, and no file.
#[test]
fn check_refuses_what_build_refuses_with_the_builds_message() {
    let type_error =
        changed(&fixture("counter.dom.lsc"), "  Disposed(calls: s.calls)", "  Disposed(calls: \"x\")");
    let main = fixture("counter.dom.lsc") + "\nfn main():\n  pass\n";
    let eval = changed(&fixture("counter.dom.lsc"), "  now s.total = 0\n", "  now s.label = \"eval(\"\n");
    let no_read = changed(&fixture("counter.dom.lsc"), "pub fn read(", "fn read(");
    for (name, source, expected) in [
        ("type", type_error, "counter.dom.lsc:"),
        ("main", main, "a callable has no `main`"),
        ("eval", eval, "a callable has no `eval(`"),
        ("read", no_read, "a callable exports `read`, and this file has no `pub fn read`"),
    ] {
        let dir = scratch(&format!("check-{name}"));
        write(&dir, "counter.dom.lsc", &source);
        let built = build(&dir, "counter.dom.lsc");
        let checked = check(&dir, "counter.dom.lsc");
        assert_eq!(built.status.code(), Some(1), "{name}: build: {}", text(&built.stderr));
        assert_eq!(checked.status.code(), Some(1), "{name}: check: {}", text(&checked.stderr));
        assert!(text(&checked.stderr).contains(expected), "{name}: {}", text(&checked.stderr));
        assert_eq!(
            text(&checked.stderr),
            text(&built.stderr),
            "{name}: the check's message is not the build's"
        );
        assert_eq!(names(&dir), ["counter.dom.lsc"], "{name} wrote a file");
    }
}

/// Wrong use of `check --callable` is refused as `build --callable` is
/// refused: another target or none, a folder, several files, a package,
/// the flag twice; and with `--lib` or `--each`.
#[test]
fn check_callable_wrong_usage_is_refused_as_build_refuses_it() {
    let dir = scratch("check-usage");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    write(&dir, "second.dom.lsc", &fixture("other.dom.lsc"));
    write(&dir, "plain.lsc", "pub fn one() -> int:\n  1\n");
    let elsewhere = "`--callable` builds a callable for CDP's `Runtime.callFunctionOn` from a `.dom.lsc` file: use it with `--target dom`";
    for args in [
        vec!["check", "--callable", "plain.lsc"],
        vec!["check", "--target", "node", "--callable", "plain.lsc"],
    ] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}: {stderr}", args.join(" "));
        assert!(stderr.contains(elsewhere), "{}: {stderr}", args.join(" "));
    }
    // The same line, word for word, from the build.
    let built = lsc(&dir, &["build", "--callable", "plain.lsc", "-o", "x"]);
    let checked = lsc(&dir, &["check", "--callable", "plain.lsc"]);
    assert_eq!(text(&built.stderr), text(&checked.stderr));
    let one = "`--callable` builds one `.dom.lsc` file, not a folder or several files";
    for (args, built_args) in [
        (
            vec!["check", "--target", "dom", "--callable", "."],
            vec!["build", "--target", "dom", "--callable", ".", "-o", "x"],
        ),
        (
            vec!["check", "--target", "dom", "--callable", "counter.dom.lsc", "second.dom.lsc"],
            vec!["build", "--target", "dom", "--callable", "counter.dom.lsc", "second.dom.lsc", "-o", "x"],
        ),
    ] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}: {stderr}", args.join(" "));
        assert!(stderr.contains(one), "{}: {stderr}", args.join(" "));
        assert_eq!(stderr, text(&lsc(&dir, &built_args).stderr), "{}", args.join(" "));
    }
    for (args, expected) in [
        (
            vec!["check", "--target", "dom", "--callable", "--callable", "counter.dom.lsc"],
            "`--callable` is given twice",
        ),
        (vec!["check", "--target", "dom", "--callable", "--lib", "counter.dom.lsc"], "remove `--lib`"),
        (vec!["check", "--target", "dom", "--callable", "--each", "counter.dom.lsc"], "drop `--each`"),
    ] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}: {stderr}", args.join(" "));
        assert!(stderr.contains(expected), "{}: {stderr}", args.join(" "));
    }
    let pack = scratch("check-package");
    write(
        &pack,
        "package.lsc",
        "Package(\n  name: \"acme/obs\"\n  version: \"0.1.0\"\n  capabilities: [clock]\n  deps: []\n)\n",
    );
    write(&pack, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    let out = check(&pack, "counter.dom.lsc");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stderr), text(&build(&pack, "counter.dom.lsc").stderr));
    assert!(text(&out.stderr).contains(one), "{}", text(&out.stderr));
}

/// A callable that warns (a snake_case function): the check prints the
/// build's warnings, the same lines; `migrate --callable` fails it with the
/// snake_case refusal, as it does a normal lone file; a path that is no file
/// is refused by check and build alike, and by migrate.
#[test]
fn check_and_migrate_agree_with_build_on_a_warning_a_snake_case_function_and_a_missing_file() {
    let warns = fixture("counter.dom.lsc") + "\nfn helper_one() -> int:\n  1\n";
    let dir = scratch("check-warns");
    write(&dir, "counter.dom.lsc", &warns);
    let built = build(&dir, "counter.dom.lsc");
    let checked = check(&dir, "counter.dom.lsc");
    assert!(
        built.status.success() && checked.status.success(),
        "{}{}",
        text(&built.stderr),
        text(&checked.stderr)
    );
    assert!(
        text(&built.stderr).contains("warning: function names are camelCase: write `helperOne`"),
        "{}",
        text(&built.stderr)
    );
    assert_eq!(text(&checked.stderr), text(&built.stderr), "the check's warnings are not the build's");
    let dir = migrate_project("migrate-snake", &[("counter.dom.lsc", warns)]);
    let out = lsc(&dir, &["migrate", "--callable", "counter.dom.lsc"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("warning: function names are camelCase: write `helperOne`"), "{stderr}");
    assert!(
        stderr.contains("lsc migrate renames snake_case functions, and this lsc does not yet"),
        "{stderr}"
    );
    // No such file.
    let built = build(&dir, "missing.dom.lsc");
    let checked = check(&dir, "missing.dom.lsc");
    assert_eq!(built.status.code(), Some(1));
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(text(&checked.stderr), text(&built.stderr), "a missing file is worded differently");
    let out = lsc(&dir, &["migrate", "--callable", "missing.dom.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("missing.dom.lsc"), "{}", text(&out.stderr));
}

/// Flags the callable path would not read are refused, not dropped.
#[test]
fn check_and_migrate_callable_refuse_the_flags_they_would_drop() {
    let dir = migrate_project("callable-flags", &[("counter.dom.lsc", fixture("counter.dom.lsc"))]);
    for (flag, expected) in [("--dev", "remove `--dev`"), ("--timings", "remove `--timings`")] {
        let out = lsc(&dir, &["check", "--target", "dom", "--callable", flag, "counter.dom.lsc"]);
        assert_eq!(out.status.code(), Some(1), "{flag}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains(expected), "{flag}: {}", text(&out.stderr));
    }
    let out = lsc(&dir, &["migrate", "--prod", "--callable", "counter.dom.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("remove `--prod`"), "{}", text(&out.stderr));
}

/// `lsc sources --callable x.dom.lsc` lists the files the build reads: the
/// callable and the sibling module it imports, as `<sha256>  <path>` lines;
/// its one-file rule is the build's; `--tests` and `--lib` are refused.
#[test]
fn sources_callable_lists_the_callable_and_its_sibling_modules() {
    let dir = scratch("sources");
    let source =
        changed(&fixture("counter.dom.lsc"), "pub struct State:", "import helper\n\npub struct State:");
    let source = changed(&source, "  Disposed(calls: s.calls)", "  Disposed(calls: helper.base())");
    write(&dir, "counter.dom.lsc", &source);
    write(&dir, "helper/helper.lsc", "pub fn base() -> int in 0..10:\n  0\n");
    let built = build(&dir, "counter.dom.lsc");
    assert!(built.status.success(), "the callable with a sibling does not build:\n{}", text(&built.stderr));
    let out = lsc(&dir, &["sources", "--callable", "counter.dom.lsc"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    let files: Vec<&str> = stdout.lines().map(|l| l.split("  ").nth(1).unwrap()).collect();
    assert_eq!(files, ["counter.dom.lsc", "helper/helper.lsc"], "{stdout}");
    for line in stdout.lines() {
        let (digest, path) = line.split_once("  ").unwrap();
        assert_eq!(digest.len(), 64, "{line}");
        assert_eq!(digest, sha256::hex(&sha256::digest(&std::fs::read(dir.join(path)).unwrap())), "{line}");
    }
    // `--target dom` is given as `build` gives it; another target is refused.
    let with_target = lsc(&dir, &["sources", "--target", "dom", "--callable", "counter.dom.lsc"]);
    assert_eq!(text(&with_target.stdout), stdout);
    let out = lsc(&dir, &["sources", "--target", "node", "--callable", "counter.dom.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("use it with `--target dom`"), "{}", text(&out.stderr));
    // One file, not a folder or several: the build's words.
    let one = "`--callable` builds one `.dom.lsc` file, not a folder or several files";
    write(&dir, "second.dom.lsc", &fixture("other.dom.lsc"));
    for args in [
        vec!["sources", "--callable", "."],
        vec!["sources", "--callable", "counter.dom.lsc", "second.dom.lsc"],
    ] {
        let out = lsc(&dir, &args);
        assert_eq!(out.status.code(), Some(1), "{}", args.join(" "));
        assert!(text(&out.stderr).contains(one), "{}: {}", args.join(" "), text(&out.stderr));
    }
    for flag in ["--tests", "--lib"] {
        let out = lsc(&dir, &["sources", "--callable", flag, "counter.dom.lsc"]);
        assert_eq!(out.status.code(), Some(1), "{flag}");
        assert!(text(&out.stderr).contains("remove `--tests` or `--lib`"), "{flag}: {}", text(&out.stderr));
    }
}

/// `--site-counts` and `--baselines` are the build's: a callable's check
/// writes the file the build writes (byte for byte), and judges a baseline
/// file as the build does, a missing one refused in both and a given one
/// giving both the same answer.
#[test]
fn check_callable_takes_site_counts_and_baselines_as_build_takes_them() {
    let dir = scratch("callable-baselines");
    write(&dir, "counter.dom.lsc", &fixture("counter.dom.lsc"));
    let out = lsc(
        &dir,
        &["check", "--target", "dom", "--callable", "--site-counts", "counts.txt", "counter.dom.lsc"],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let built = lsc(
        &dir,
        &[
            "build",
            "--target",
            "dom",
            "--callable",
            "--site-counts",
            "counts2.txt",
            "counter.dom.lsc",
            "-o",
            "x",
        ],
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(dir.join("counts2.txt").exists(), "the build wrote no counts file");
    assert!(dir.join("counts.txt").exists(), "the check wrote no counts file");
    assert_eq!(
        std::fs::read(dir.join("counts.txt")).unwrap(),
        std::fs::read(dir.join("counts2.txt")).unwrap()
    );
    // With the baseline checks on, a file that is not there is refused by both.
    let missing = lsc_hand(
        &dir,
        &["check", "--target", "dom", "--callable", "--baselines", "none.txt", "counter.dom.lsc"],
    );
    let built_missing = lsc_hand(
        &dir,
        &["build", "--target", "dom", "--callable", "--baselines", "none.txt", "counter.dom.lsc", "-o", "y"],
    );
    for out in [&missing, &built_missing] {
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        assert!(text(&out.stderr).contains("cannot be read"), "{}", text(&out.stderr));
    }
    assert_eq!(text(&missing.stderr), text(&built_missing.stderr));
    // A file that is there gives check and build the same answer.
    write(&dir, "base.txt", "");
    let given = lsc_hand(
        &dir,
        &["check", "--target", "dom", "--callable", "--baselines", "base.txt", "counter.dom.lsc"],
    );
    let built_given = lsc_hand(
        &dir,
        &["build", "--target", "dom", "--callable", "--baselines", "base.txt", "counter.dom.lsc", "-o", "z"],
    );
    assert_eq!(
        given.status.code(),
        built_given.status.code(),
        "{}{}",
        text(&given.stderr),
        text(&built_given.stderr)
    );
    assert_eq!(text(&given.stderr), text(&built_given.stderr));
}

/// A module a callable imports cannot hold an old `#!` size, or any `#!` line:
/// the check refuses it (a `#!` line is the program's first file's alone), so
/// `migrate --callable` and the project walk fail it with the build's own
/// message and record nothing; the file rule `migrateFileRules` holds the
/// loaded files to is the one a normal program's modules meet first.
#[test]
fn migrate_fails_a_callable_whose_imported_module_has_a_header_line_as_the_build_does() {
    let source =
        changed(&fixture("counter.dom.lsc"), "pub struct State:", "import helper\n\npub struct State:");
    let source = changed(&source, "  Disposed(calls: s.calls)", "  Disposed(calls: helper.base())");
    let old = "#!/usr/bin/env -S lsc run --memory 64mb\npub fn base() -> int in 0..10:\n  0\n";
    let dir = migrate_project(
        "migrate-header",
        &[("obs_callable/obs.dom.lsc", source), ("obs_callable/helper/helper.lsc", old.to_string())],
    );
    let before = contents(&dir);
    let built = lsc(&dir, &["build", "--target", "dom", "--callable", "obs_callable/obs.dom.lsc", "-o", "x"]);
    let first = text(&built.stderr).lines().next().unwrap().to_string();
    assert_eq!(built.status.code(), Some(1), "{first}");
    assert!(first.contains("a `#!` line is allowed only as line 1"), "{first}");
    for args in [vec!["migrate", "--callable", "obs_callable/obs.dom.lsc"], vec!["migrate"]] {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}: {stderr}", args.join(" "));
        assert!(
            stderr.starts_with(&format!("{first}\n")),
            "{}: build said {first:?}, migrate:\n{stderr}",
            args.join(" ")
        );
        assert!(stderr.contains("recorded nothing"), "{}: {stderr}", args.join(" "));
    }
    assert_eq!(contents(&dir), before, "a failed run changed a file or the record");
}

/// `migrate --callable` migrates a good callable as `migrate` migrates a
/// normal file: it changes and records nothing (named sources never
/// record), prints what a named file prints, and the record stays.
#[test]
fn migrate_callable_migrates_as_a_normal_file_does() {
    let plain = "pub fn greeting() -> str:\n  \"hi\"\n";
    let dir = migrate_project(
        "migrate-good",
        &[("counter.dom.lsc", fixture("counter.dom.lsc")), ("plain.lsc", plain.to_string())],
    );
    let before = contents(&dir);
    let callable = lsc(&dir, &["migrate", "--callable", "counter.dom.lsc"]);
    let normal = lsc(&dir, &["migrate", "plain.lsc"]);
    assert!(callable.status.success(), "{}{}", text(&callable.stdout), text(&callable.stderr));
    assert!(normal.status.success(), "{}{}", text(&normal.stdout), text(&normal.stderr));
    assert_eq!(text(&callable.stdout), text(&normal.stdout));
    assert_eq!(text(&callable.stderr), text(&normal.stderr));
    assert!(
        text(&callable.stderr).contains("recorded nothing: sources were named"),
        "{}",
        text(&callable.stderr)
    );
    assert_eq!(contents(&dir), before, "a migrate changed a file or the record");
    let out = lsc(&dir, &["migrate", "--check", "--callable", "counter.dom.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("recorded nothing (--check)"), "{}", text(&out.stderr));
    // The record is `--record`'s: it takes no `--callable` or source.
    let out = lsc(&dir, &["migrate", "--record", "--callable"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("--record takes no other flag and no source"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(contents(&dir), before);
}

/// A callable that does not pass the build's check does not migrate: the
/// build's own message (its first line, which is what a set that does not
/// migrate shows), a set named, and nothing changed or recorded.
#[test]
fn migrate_callable_does_not_migrate_what_build_refuses() {
    let type_error =
        changed(&fixture("counter.dom.lsc"), "  Disposed(calls: s.calls)", "  Disposed(calls: \"x\")");
    let main = fixture("counter.dom.lsc") + "\nfn main():\n  pass\n";
    for (name, source, expected) in
        [("type", type_error, "counter.dom.lsc:"), ("main", main, "a callable has no `main`")]
    {
        let dir = migrate_project(&format!("migrate-{name}"), &[("counter.dom.lsc", source)]);
        let before = contents(&dir);
        let built = build(&dir, "counter.dom.lsc");
        let first = text(&built.stderr).lines().next().unwrap().to_string();
        let out = lsc(&dir, &["migrate", "--callable", "counter.dom.lsc"]);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {stderr}");
        assert!(
            stderr.starts_with(&format!("{first}\n")),
            "{name}: build said {first:?}, migrate:\n{stderr}"
        );
        assert!(stderr.contains(expected), "{name}: {stderr}");
        assert!(
            stderr.contains(&format!("lsc migrate: `counter.dom.lsc` did not migrate: {first}")),
            "{name}: {stderr}"
        );
        assert!(stderr.contains("recorded nothing"), "{name}: {stderr}");
        assert_eq!(contents(&dir), before, "{name}: a migrate changed a file or the record");
    }
}

/// `migrate --callable` names one file, and takes no `--target`.
#[test]
fn migrate_callable_names_one_file_and_takes_no_target() {
    let dir = migrate_project(
        "migrate-usage",
        &[("counter.dom.lsc", fixture("counter.dom.lsc")), ("second.dom.lsc", fixture("other.dom.lsc"))],
    );
    let one = "`--callable` builds one `.dom.lsc` file, not a folder or several files";
    for args in
        [vec!["migrate", "--callable"], vec!["migrate", "--callable", "counter.dom.lsc", "second.dom.lsc"]]
    {
        let out = lsc(&dir, &args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{}: {stderr}", args.join(" "));
        assert!(stderr.contains(one), "{}: {stderr}", args.join(" "));
    }
    let out = lsc(&dir, &["migrate", "--callable", "--callable", "counter.dom.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("unknown or repeated flag `--callable`"), "{}", text(&out.stderr));
    let out = lsc(&dir, &["migrate", "--target", "dom", "--callable", "counter.dom.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!text(&out.stderr).contains("did not migrate"), "{}", text(&out.stderr));
}

/// The project walk (`lsc migrate` with no source) finds a callable beside a
/// normal program, as an app lays them out (`obs_callable/obs.dom.lsc`),
/// and checks it as the build does: both migrate and the run records; a
/// callable with a type error fails the run with the build's message and the
/// run records nothing.
#[test]
fn migrate_walk_covers_a_callable_entry_and_records() {
    let main = "fn main[log]():\n  log(\"hi\")\n".to_string();
    let dir = migrate_project(
        "migrate-walk",
        &[("tool/main.lsc", main.clone()), ("obs_callable/obs.dom.lsc", fixture("counter.dom.lsc"))],
    );
    let record = || std::fs::read_to_string(dir.join("lightscript.migrated")).unwrap();
    std::fs::remove_file(dir.join("lightscript.migrated")).unwrap();
    // No record: every migration this lsc no longer makes is due, so record
    // first, as a consumer's projects have, then migrate the project.
    let out = lsc(&dir, &["migrate", "--record"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let before = record();
    let out = lsc(&dir, &["migrate"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stderr).contains("recorded"), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("did not migrate"), "{}", text(&out.stderr));
    assert_eq!(
        before.lines().filter(|l| l.contains('"')).count(),
        record().lines().filter(|l| l.contains('"')).count()
    );
    // The same project with a type error in the callable.
    let broken =
        changed(&fixture("counter.dom.lsc"), "  Disposed(calls: s.calls)", "  Disposed(calls: \"x\")");
    write(&dir, "obs_callable/obs.dom.lsc", &broken);
    let built = lsc(&dir, &["build", "--target", "dom", "--callable", "obs_callable/obs.dom.lsc", "-o", "x"]);
    let first = text(&built.stderr).lines().next().unwrap().to_string();
    let out = lsc(&dir, &["migrate"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(&first), "build said {first:?}; migrate:\n{stderr}");
    assert!(stderr.contains("recorded nothing: 1 source sets did not migrate"), "{stderr}");
    assert!(stderr.contains("`obs_callable/obs.dom.lsc` did not migrate"), "{stderr}");
    assert_eq!(record(), before, "a failed run changed the record");
}

// ---- dom.read ----

/// A callable whose op lists `dom.read` and calls `dom.read.all` builds
/// (switched on by `--callable`): its text carries the runtime's
/// `$domReadAll`, and passes the forbidden words. Not run here: the runtime's
/// functions need a page's `document`. A page that lists it is still refused
/// (tests/callable_domread.rs), and `dom.status` is refused in a callable.
#[test]
fn a_callable_may_list_dom_read() {
    let source = changed(
        &fixture("counter.dom.lsc"),
        "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
        "pub fn ratio[dom.read](mut s: State, a: NoArgs) -> Ratio:\n  _ = dom.read.all(\"p\")\n  Ratio(half: 0.5)",
    );
    let path = callable("domread", &source);
    let js = std::fs::read_to_string(&path).unwrap();
    assert!(js.contains("$domReadAll"), "the callable carries no dom.read runtime");
    forbidden(&js);
    // `dom.read.value(n)` is `dom.Text | null`: a source narrows the null, then reads
    // `text` and `clipped`, and the build carries `$domReadValue`.
    let value = changed(
        &fixture("counter.dom.lsc"),
        "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
        "pub fn ratio[dom.read](mut s: State, a: NoArgs) -> Ratio:\n  found = dom.read.all(\"input\")\n  for n in found.nodes:\n    v = dom.read.value(n)\n    if v is dom.Text and not v.clipped and v.text == \"x\":\n      return Ratio(half: 1.0)\n  Ratio(half: 0.5)",
    );
    let js = std::fs::read_to_string(callable("domvalue", &value)).unwrap();
    assert!(js.contains("$domReadValue"), "the callable carries no dom.read.value");
    assert!(js.contains("$readValueGetters"), "the callable carries no captured value getters");
    forbidden(&js);
    // `dom.read.visible(n)` is `str` ("yes", "no" or "unknown"): a source compares it with
    // "yes" and the build carries `$domReadVisible`; used as a bool it does not build.
    let visible = changed(
        &fixture("counter.dom.lsc"),
        "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
        "pub fn ratio[dom.read](mut s: State, a: NoArgs) -> Ratio:\n  found = dom.read.all(\"p\")\n  for n in found.nodes:\n    if dom.read.visible(n) == \"yes\":\n      return Ratio(half: 1.0)\n  Ratio(half: 0.5)",
    );
    let js = std::fs::read_to_string(callable("domvisible", &visible)).unwrap();
    assert!(js.contains("$domReadVisible"), "the callable carries no dom.read.visible");
    forbidden(&js);
    refuses(
        "dom-visible-bool",
        &changed(
            &fixture("counter.dom.lsc"),
            "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
            "pub fn ratio[dom.read](mut s: State, a: NoArgs) -> Ratio:\n  found = dom.read.all(\"p\")\n  for n in found.nodes:\n    if dom.read.visible(n):\n      return Ratio(half: 1.0)\n  Ratio(half: 0.5)",
        ),
        "expected `bool`, found `str`",
    );
    // `dom.status`'s reads build, with no page tail; `next` waits, so it does not.
    let status = changed(
        &fixture("counter.dom.lsc"),
        "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
        "pub fn ratio[dom.status](mut s: State, a: NoArgs) -> Ratio:\n  if dom.status.visible() and dom.status.focused() and dom.status.online():\n    return Ratio(half: 1.0)\n  Ratio(half: 0.5)",
    );
    let js = std::fs::read_to_string(callable("domstatus", &status)).unwrap();
    assert!(
        js.contains("$readStatusVisible") && !js.contains("$statusVisible"),
        "a callable has no page tail"
    );
    forbidden(&js);
    refuses(
        "dom-status-next",
        &changed(
            &fixture("counter.dom.lsc"),
            "pub fn ratio(mut s: State, a: NoArgs) -> Ratio:\n  Ratio(half: 0.5)",
            "pub fn ratio[dom.status](mut s: State, a: NoArgs) -> Ratio:\n  c <= dom.status.next()\n  Ratio(half: 0.5)",
        ),
        "a callable's functions may not wait",
    );
    refuses(
        "dom-tree",
        &changed(&fixture("counter.dom.lsc"), "pub fn stamp[clock](", "pub fn stamp[clock, dom.notify]("),
        "`stamp` lists `dom.notify`, and a callable may list `clock`",
    );
}

// ---- the page's events and the instance's life ----

/// The events fixture, built in a folder of the test's own: its path.
fn events(name: &str) -> PathBuf {
    let dir = scratch(name);
    write(&dir, "events.dom.lsc", &fixture("events.dom.lsc"));
    built(&dir, "events.dom.lsc");
    dir.join("obs.callable.js")
}

const NO: &str = r#"{"none":true}"#;
const PEEK: &str = r#"{"peek":false}"#;

/// The answer of `read`, as `log`'s text, wherever `log` sits in its `{"ok":{...}}`.
fn log_of(answer: &str) -> String {
    let rest = answer.split(r#""log":""#).nth(1).unwrap_or_else(|| panic!("not a read: {answer}"));
    rest.split(r#"","events""#).next().unwrap().to_string()
}

/// The page's events reach `event` in the order they came, each as the item
/// of its kind: a mutation batch, the window's focus and blur (an element's
/// focus that bubbles up to the window is not the window's), a visibility
/// change as "visible" or "hidden", `pagehide`; `at_ms` never goes back; the
/// observer and the four listeners are installed by `watch` once and are
/// gone after `unwatch`, which says 0 are left, and nothing is delivered
/// after it.
#[test]
fn page_events_reach_event_in_order_and_unwatch_removes_them() {
    let path = events("events-order");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Call(0, "watch", NO),
            Step::Js("return control.listenerCount() + '/' + control.observerCount();"),
            Step::Js(
                "control.mutate(); control.fire(win, 'focus'); control.fire(win, 'blur'); control.fire(win, 'focus', document); control.visible = 'hidden'; control.fire(document, 'visibilitychange'); control.visible = 'visible'; control.fire(document, 'visibilitychange'); control.fire(win, 'pagehide'); return 'fired';",
            ),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "unwatch", NO),
            Step::Js(
                "return control.listenerCount() + '/' + control.observerCount() + '/' + control.mutate() + '/' + control.fire(win, 'blur') + '/' + control.fire(document, 'visibilitychange');",
            ),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"n":0}}"#);
    assert_eq!(got[1], r#"{"ok":{"n":0}}"#, "a second watch changes nothing");
    assert_eq!(got[2], "4/1", "four listeners and one observer, once");
    assert_eq!(
        log_of(&got[4]),
        "mutation:::0|focused:::0|unfocused:::0|hidden:::0|visible:::0|pagehide:::0|"
    );
    assert!(got[4].contains(r#""events":6,"ordered":true,"ended":null"#), "{}", got[4]);
    assert_eq!(got[5], r#"{"ok":{"n":0}}"#, "unwatch: none left");
    assert_eq!(got[6], "0/0/0/0/0", "nothing listens once unwatched");
    assert!(got[7].contains(r#""events":6"#), "an event after unwatch: {}", got[7]);
}

/// A timer reaches `event` once, with its tag and in the order of its time;
/// a tag set again replaces the old timer; `cancel` clears one, and a timer
/// outlives `unwatch` (only `cancel` or an ending clears it).
#[test]
fn timers_reach_event_and_cancel_clears_them() {
    let path = events("events-timers");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "arm", r#"{"ms":100,"tag":"a"}"#),
            Step::Call(0, "arm", r#"{"ms":50,"tag":"b"}"#),
            Step::Call(0, "arm", r#"{"ms":70,"tag":"c"}"#),
            Step::Call(0, "arm", r#"{"ms":80,"tag":"c"}"#),
            Step::Call(0, "arm", r#"{"ms":90,"tag":"d"}"#),
            Step::Call(0, "cancel", r#"{"tag":"d"}"#),
            Step::Call(0, "cancel", r#"{"tag":"never"}"#),
            Step::Call(0, "watch", NO),
            Step::Call(0, "unwatch", NO),
            Step::Js("control.advance(49); return control.timers.size;"),
            Step::Js("control.advance(1); return control.timers.size;"),
            Step::Js("control.advance(100); return control.timers.size;"),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[9], "4", "three timers and the idle one, none fired at 49 ms");
    assert_eq!(got[10], "3", "b fired at 50 ms");
    assert_eq!(got[11], "1", "only the idle timer is left");
    assert_eq!(
        log_of(&got[12]),
        "timer:b::0|timer:c::0|timer:a::0|",
        "c was set again for 80 ms, d was cancelled"
    );
    assert!(got[12].contains(r#""ordered":true"#), "{}", got[12]);
}

/// An event that arrives while a call runs waits in a queue and reaches
/// `event` after the call returns, in order; a second call made while the
/// first runs (the page re-enters through the read) answers `busy`, and
/// doesn't disturb it. (`busy` is reachable in a page only so: the callable
/// is single-threaded, and only a synchronous event can re-enter.)
#[test]
fn an_event_during_a_call_waits_for_it_and_re_entry_is_busy() {
    let path = events("events-busy");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Js(
                "control.queryHook = () => { control.mutate(); control.fire(win, 'blur'); control.queryHook = null; globalThis.inner = callq(0, 'read', '{\"peek\":false}') + ' ' + callq(0, 'nope', '{}'); }; return 'armed';",
            ),
            Step::Call(0, "probe", NO),
            Step::Js("return globalThis.inner;"),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[2], r#"{"ok":{"n":0}}"#, "an event was delivered while the read ran");
    assert_eq!(got[3], r#"{"error":"busy"} {"error":"busy"}"#);
    assert_eq!(log_of(&got[4]), "mutation:::0|unfocused:::0|", "both arrived after the call, in order");
}

/// More than 64 events waiting behind a call end the instance with reason
/// "failed": the source gets the ending (no queued event), every listener is
/// gone, and an op then answers `ended`.
#[test]
fn a_full_queue_ends_the_instance() {
    let path = events("events-queue");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Js(
                "control.queryHook = () => { for (let i = 0; i < 65; i++) control.mutate(); control.queryHook = null; }; return 'armed';",
            ),
            Step::Call(0, "probe", NO),
            Step::Call(0, "watch", NO),
            Step::Call(0, "read", PEEK),
            Step::Js(
                "return control.listenerCount() + '/' + control.observerCount() + '/' + control.timers.size + '/' + control.mutate();",
            ),
        ],
    );
    assert_eq!(got[2], r#"{"ok":{"n":0}}"#);
    assert_eq!(got[3], r#"{"error":"ended"}"#);
    assert_eq!(log_of(&got[4]), "ended::failed:0|");
    assert!(got[4].contains(r#""events":1,"ordered":true,"ended":"failed","left":0"#), "{}", got[4]);
    assert_eq!(got[5], "0/0/0/0", "nothing is left installed");
}

/// A throw from `event` ends the instance at once with reason "failed": the
/// cleanup runs (the listeners, the observer and every timer are gone), the
/// source gets the one "ended" item, no other event reaches it after, and
/// `read` still answers while every other op says `ended`.
#[test]
fn an_event_throw_ends_the_instance_and_cleans_up() {
    let path = events("events-throw");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Call(0, "arm", r#"{"ms":1000,"tag":"later"}"#),
            Step::Call(0, "boom", r#"{"kind":"mutation"}"#),
            Step::Js(
                "control.mutate(); control.fire(win, 'blur'); return control.listenerCount() + '/' + control.observerCount() + '/' + control.timers.size;",
            ),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "arm", r#"{"ms":10,"tag":"x"}"#),
            Step::Js("control.advance(400000); return control.timers.size + '/' + control.mutate();"),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "dispose", PEEK),
        ],
    );
    assert_eq!(got[3], "0/0/0", "listeners, observer and timers after the ending");
    // The throwing call left no trace in the State (a write lands when the function returns).
    assert_eq!(log_of(&got[4]), "ended::failed:0|", "one ended item, no event after it");
    assert_eq!(got[5], r#"{"error":"ended"}"#);
    assert_eq!(got[6], "0/0");
    assert_eq!(log_of(&got[7]), "ended::failed:0|", "the backstop does not end it twice");
    assert_eq!(got[8], r#"{"ok":{"n":0}}"#);
}

/// If the "ended" item's own `event` call throws, the State cannot be trusted:
/// `read` and `dispose` answer `ended` from then on. A failure in `read`
/// after an ending (here, a peek) answers `failed` and ends nothing more: no
/// second ended item.
#[test]
fn a_throw_from_the_last_event_kills_read_and_a_later_failure_ends_nothing() {
    let path = events("events-dead");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "boom", r#"{"kind":"ended"}"#),
            Step::Call(0, "fail", NO),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "dispose", PEEK),
            Step::Call(0, "add", NO),
        ],
    );
    assert_eq!(got[1], r#"{"error":"failed"}"#);
    assert_eq!(got[2], r#"{"error":"ended"}"#);
    assert_eq!(got[3], r#"{"error":"ended"}"#);
    assert_eq!(got[4], r#"{"error":"unknown_op"}"#);

    let path = events("events-after");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "fail", NO),
            Step::Call(0, "read", r#"{"peek":true}"#),
            Step::Call(0, "read", r#"{"peek":true}"#),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[0], r#"{"error":"failed"}"#);
    assert_eq!(got[1], r#"{"error":"failed"}"#);
    assert_eq!(got[2], r#"{"error":"failed"}"#);
    assert_eq!(log_of(&got[3]), "ended::failed:0|", "one ended item for one ending");
}

/// An op that fails ends the instance with the cleanup and one ended item,
/// as an `event` throw does: the timers and listeners are gone.
#[test]
fn an_op_failure_runs_the_cleanup_and_tells_the_source() {
    let path = events("events-opfail");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Call(0, "arm", r#"{"ms":1000,"tag":"later"}"#),
            Step::Call(0, "fail", NO),
            Step::Js(
                "return control.listenerCount() + '/' + control.observerCount() + '/' + control.timers.size;",
            ),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[2], r#"{"error":"failed"}"#);
    assert_eq!(got[3], "0/0/0");
    assert_eq!(log_of(&got[4]), "ended::failed:0|");
}

/// The backstop: 300,000 ms after the last call the instance ends itself.
/// Every call restarts the wait; at the end the listeners, the observer and
/// every timer are gone, and the source gets one "ended" item with reason
/// "idle" and 0 left. A later start fails loudly (`ended`), and the State
/// still reads. The test's world injects the clock: its `setTimeout` is the
/// fake page's, which a test advances (no hook in the callable).
#[test]
fn the_idle_backstop_ends_the_instance_and_cleans_up() {
    let path = events("events-idle");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Js("control.advance(200000); return control.timers.size + '/' + control.listenerCount();"),
            Step::Call(0, "read", PEEK),
            Step::Js("control.advance(299999); return control.timers.size + '/' + control.listenerCount();"),
            Step::Call(0, "arm", r#"{"ms":100000,"tag":"before"}"#),
            Step::Js("control.advance(299999); return control.timers.size + '/' + control.listenerCount();"),
            Step::Js(
                "control.advance(1); return control.listenerCount() + '/' + control.observerCount() + '/' + control.timers.size + '/' + control.mutate();",
            ),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "watch", NO),
            Step::Js("control.advance(900000); return control.timers.size;"),
            Step::Call(0, "dispose", PEEK),
        ],
    );
    assert_eq!(got[1], "1/4", "the idle timer and four listeners");
    assert!(log_of(&got[2]).is_empty(), "nothing yet: {}", got[2]);
    assert_eq!(got[3], "1/4", "the call at 200 s restarted the wait: 299,999 ms later it is alive");
    assert_eq!(got[5], "1/4", "the source's timer fired at 100 s and the wait restarted again");
    assert_eq!(got[6], "0/0/0/0", "after 300 s idle: nothing installed");
    assert_eq!(log_of(&got[7]), "timer:before::0|ended::idle:0|");
    assert!(got[7].contains(r#""ended":"idle","left":0"#), "{}", got[7]);
    assert_eq!(got[8], r#"{"error":"ended"}"#);
    assert_eq!(got[9], "0");
    assert_eq!(got[10], r#"{"ok":{"n":0}}"#, "dispose still runs");
}

/// What is left after a cleanup is counted: where the browser will not take a
/// listener off, `unwatch` says how many stay (4, the listeners), and an
/// ending's item carries the same count in `left`.
#[test]
fn a_cleanup_counts_what_it_could_not_remove() {
    let path = events("events-sticky");
    let got = run_with(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Call(0, "unwatch", NO),
            Step::Call(0, "fail", NO),
            Step::Call(0, "read", PEEK),
        ],
        r#"{"stickyRemove":true}"#,
    );
    assert_eq!(got[1], r#"{"ok":{"n":4}}"#);
    assert_eq!(got[2], r#"{"error":"failed"}"#);
    assert!(got[3].contains(r#""ended":"failed","left":4"#), "left counts the four listeners: {}", got[3]);
}

/// At most 64 timers are live: the 65th `after` fails its call, which ends the
/// instance (with every timer cleared).
#[test]
fn at_most_sixty_four_timers_are_live() {
    let path = events("events-cap");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "many", r#"{"n":64}"#),
            Step::Js("return control.timers.size;"),
            Step::Call(0, "arm", r#"{"ms":10,"tag":"m3"}"#),
            Step::Call(0, "arm", r#"{"ms":10,"tag":"one-more"}"#),
            Step::Js("return control.timers.size;"),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"n":64}}"#);
    assert_eq!(got[1], "65", "64 timers and the idle one");
    assert_eq!(got[2], r#"{"ok":{"n":0}}"#, "a tag set again replaces its timer, so it is no 65th");
    assert_eq!(got[3], r#"{"error":"failed"}"#);
    assert_eq!(got[4], "0");
    assert!(got[5].contains(r#""ended":"failed","left":0"#), "{}", got[5]);
}

/// `dom.status`'s reads in a callable: the document's visibility and focus
/// and the navigator's `onLine`, read when the op runs.
#[test]
fn dom_status_reads_the_page() {
    let path = events("events-status");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "status", NO),
            Step::Js(
                "control.visible = 'hidden'; control.focused = false; control.online = false; return 'set';",
            ),
            Step::Call(0, "status", NO),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"visible":true,"focused":true,"online":true}}"#);
    assert_eq!(got[2], r#"{"ok":{"visible":false,"focused":false,"online":false}}"#);
}

/// A source that does not give `after` an `int in 1..300000` is refused at
/// build, and an op named `event` is `unknown_op` on the events fixture too.
#[test]
fn an_after_longer_than_five_minutes_does_not_build() {
    let source = fixture("events.dom.lsc");
    refuses(
        "after-plain-int",
        &changed(&source, "  ms: int in 1..300000\n", "  ms: int in 1..300001\n"),
        "300000",
    );
    let path = events("events-unknown");
    let got = run(&[&path], &[Step::Call(0, "event", NO)]);
    assert_eq!(got[0], r#"{"error":"unknown_op"}"#);
}

/// `dom.read.Event.trusted` is the browser's `isTrusted` of the event: a page
/// script's synthetic focus, blur, visibility change and `pagehide` arrive
/// untrusted, the browser's own trusted; a mutation batch, a timer and an
/// ending are always trusted. The fake page's event decides it, as the
/// event's own `isTrusted` getter does in a browser.
#[test]
fn trusted_is_the_events_own_is_trusted() {
    let path = events("events-trusted");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Call(0, "arm", r#"{"ms":10,"tag":"t"}"#),
            Step::Js(
                "control.fire(win, 'focus', undefined, false); control.fire(win, 'blur', undefined, true); control.visible = 'hidden'; control.fire(document, 'visibilitychange', undefined, false); control.visible = 'visible'; control.fire(document, 'visibilitychange', undefined, true); control.fire(win, 'pagehide', undefined, false); control.fire(win, 'pagehide', undefined, true); control.mutate(); control.advance(10); return 'fired';",
            ),
            Step::Call(0, "fail", NO),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(
        log_of(&got[4]),
        "focused:::0|unfocused:::0|hidden:::0|visible:::0|pagehide:::0|pagehide:::0|mutation:::0|timer:t::0|ended::failed:0|"
    );
    assert!(
        got[4].contains(r#""untrusted":"focused,hidden,pagehide,""#),
        "only the synthetic ones are untrusted: {}",
        got[4]
    );
}

/// Reading `trusted` fails closed: an event whose `isTrusted` is a plain `true`
/// value, or a getter on its prototype, is not what a browser sends (it
/// defines the getter on each event itself), and lands untrusted.
#[test]
fn an_is_trusted_that_is_not_the_events_own_getter_is_untrusted() {
    let path = events("events-failclosed");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Js(
                "control.fire(win, 'focus', undefined, 'data'); control.fire(win, 'blur', undefined, 'proto'); control.fire(win, 'pagehide', undefined, true); return 'fired';",
            ),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert_eq!(log_of(&got[2]), "focused:::0|unfocused:::0|pagehide:::0|");
    assert!(got[2].contains(r#""untrusted":"focused,unfocused,""#), "{}", got[2]);
}

/// Every int the `dom.read` runtime hands to LightScript is the representation the
/// compiler reads for its type (a `bigint`: a built-in struct's int field and a
/// capability's `int` result are never a `number`): `Event.at_ms` and `.left`, `Found.dropped`
/// and `unwatch()`'s count, each used in arithmetic in the source, in the event
/// handler and in an op. A `number` there throws on `.add` or `.sub` with a `bigint`, and
/// the instance ends `failed`.
#[test]
fn the_ints_the_runtime_makes_take_part_in_arithmetic() {
    let path = events("events-ints");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "watch", NO),
            Step::Js(
                "control.now = 1234.5; control.nodes = new Array(600).fill({}); control.mutate(); control.now = 2000.5; control.mutate(); return 'fired';",
            ),
            Step::Call(0, "read", PEEK),
            Step::Call(0, "arith", NO),
            Step::Call(0, "fail", NO),
            Step::Call(0, "read", PEEK),
        ],
    );
    assert!(got[2].contains(r#""sum":3234,"span":766"#), "the handler's arithmetic: {}", got[2]);
    assert!(got[2].contains(r#""ended":null"#), "an event ended the instance: {}", got[2]);
    assert_eq!(got[3], r#"{"ok":{"at":2001,"dropped":89,"direct":1,"unwatched":1}}"#, "an op's arithmetic");
    assert!(got[5].contains(r#""ended":"failed""#), "{}", got[5]);
}

// ---- the bound node ----

/// The bound-node fixture (tests/callable_target/bound.dom.lsc), built.
fn bound(name: &str) -> PathBuf {
    callable(name, &fixture("bound.dom.lsc"))
}

const LOOK: &str = r#"{"none":true}"#;
const BAD_NODE: &str = r#"{"error":"bad_node"}"#;

/// A node of the fake page, as a step's JavaScript: `control.make(kind, props)`.
fn look_with(make: &str, args: &str) -> String {
    format!("return callq(0, 'look', {}, {make});", js_string(args))
}

/// An op that declares a node reads it; the runtime checks it first (an element, connected,
/// of this document) and the answer for a node that fails is `bad_node`, with no op run.
#[test]
fn a_bound_node_is_read_when_it_is_an_element_of_this_document() {
    let path = bound("bound-ok");
    let look = |make: &str| look_with(make, LOOK);
    let (input, textarea, select, div) = (
        look("control.make('input', { _value: 'typed' })"),
        look("control.make('textarea', { _value: 'note' })"),
        look("control.make('select', { _value: 'b' })"),
        look("control.make('div')"),
    );
    let (text, detached, other, plain, foreign) = (
        look("control.make('text')"),
        look("control.make('input', { _connected: false })"),
        look("control.make('other')"),
        look("control.make('plain')"),
        look("control.make('foreign')"),
    );
    let got = run(
        &[&path],
        &[
            Step::Js(&input),
            Step::Js(&textarea),
            Step::Js(&select),
            Step::Js(&div),
            // Not a node, a text node, a detached element, another document's element, and an
            // input of another namespace (the right `localName`, no value getter: null, never a throw).
            Step::Js(&plain),
            Step::Js(&text),
            Step::Js(&detached),
            Step::Js(&other),
            Step::Js(&foreign),
            Step::Call(0, "read", LOOK),
        ],
    );
    assert_eq!(got[0], r#"{"ok":{"has":true,"text":"typed","clipped":false,"looks":1}}"#);
    assert_eq!(got[1], r#"{"ok":{"has":true,"text":"note","clipped":false,"looks":2}}"#);
    assert_eq!(got[2], r#"{"ok":{"has":true,"text":"b","clipped":false,"looks":3}}"#);
    assert_eq!(got[3], r#"{"ok":{"has":false,"text":"","clipped":false,"looks":4}}"#);
    for (i, what) in ["no node at all", "a text node", "a detached element", "another document's element"]
        .iter()
        .enumerate()
    {
        assert_eq!(got[4 + i], BAD_NODE, "{what}");
    }
    assert_eq!(
        got[8], r#"{"ok":{"has":false,"text":"","clipped":false,"looks":5}}"#,
        "an input of another namespace"
    );
    assert_eq!(got[9], r#"{"ok":{"looks":5}}"#, "a refused call ran an op");
}

/// The order of the answers: `unknown_op`, `busy` and `ended` come first, then `bad_node`
/// (a node given to an op that declares none, none for one that does, or one that fails
/// the check), then `bad_args`. A refusal ends nothing.
#[test]
fn bad_node_comes_after_ended_and_before_bad_args() {
    let path = bound("bound-order");
    let good = "control.make('input', { _value: 'v' })";
    let bad = "control.make('text')";
    let (a, b, c, d, e, f, g, h) = (
        format!("return callq(0, 'plain', {}, {good});", js_string(LOOK)),
        "return callq(0, 'look', '{\"none\":true}');".to_string(),
        format!("return callq(0, 'look', 'not json', {bad});"),
        format!("return callq(0, 'look', 'not json', {good});"),
        format!("return callq(0, 'nope', {}, {bad});", js_string(LOOK)),
        format!("return callq(0, 'read', {}, {good});", js_string(LOOK)),
        format!("return callq(0, 'blowup', {}, {good});", js_string(LOOK)),
        format!("return callq(0, 'look', {}, {bad});", js_string(LOOK)),
    );
    let got = run(
        &[&path],
        &[
            Step::Js(&a),
            Step::Js(&b),
            Step::Js(&c),
            Step::Js(&d),
            Step::Js(&e),
            Step::Js(&f),
            // `blowup` declares no node, so a node given to it is refused before it runs.
            Step::Js(&g),
            Step::Js(&h),
            Step::Call(0, "read", LOOK),
        ],
    );
    assert_eq!(got[0], BAD_NODE, "a node for an op that declares none");
    assert_eq!(got[1], BAD_NODE, "no node for an op that declares one");
    assert_eq!(got[2], BAD_NODE, "a bad node and bad arguments");
    assert_eq!(got[3], r#"{"error":"bad_args"}"#, "a good node and bad arguments");
    assert_eq!(got[4], r#"{"error":"unknown_op"}"#, "an unknown op with a bad node");
    assert_eq!(got[5], BAD_NODE, "`read` declares no node");
    assert_eq!(got[6], BAD_NODE, "`blowup` declares no node");
    assert_eq!(got[7], BAD_NODE, "a refusal ended nothing");
    assert_eq!(got[8], r#"{"ok":{"looks":0}}"#, "a refused call ran an op");
}

/// After an ending, an op that declares a node answers `ended` before it checks the node.
#[test]
fn a_bound_op_after_an_ending_answers_ended() {
    let path = bound("bound-ended");
    let got = run(
        &[&path],
        &[
            Step::Call(0, "blowup", LOOK),
            Step::Js("return callq(0, 'look', '{\"none\":true}', control.make('input'));"),
            Step::Js("return callq(0, 'look', '{\"none\":true}', control.make('text'));"),
            Step::Js("return callq(0, 'look', '{\"none\":true}');"),
            Step::Call(0, "read", LOOK),
        ],
    );
    assert_eq!(got[0], r#"{"error":"failed"}"#);
    for answer in &got[1..4] {
        assert_eq!(answer, r#"{"error":"ended"}"#);
    }
    assert_eq!(got[4], r#"{"ok":{"looks":0}}"#, "`read` still runs after an ending");
}

/// The bound node's source rules: one `node: dom.Node`, second after the State, used only as the
/// first argument of a `dom.read` operation, never held by `State`, and never on `event`.
#[test]
fn the_bound_node_is_used_only_by_dom_read_operations() {
    let source = fixture("bound.dom.lsc");
    let look = "  v = dom.read.value(node)\n";
    let used = "the bound node, and it may only be the first argument of a `dom.read` operation";
    for (name, body, expected) in [
        ("copy", "  copy = node\n  v = dom.read.value(copy)\n", used),
        ("compare", "  same = node == node\n  v = dom.read.value(node)\n", used),
        ("helper", "  _ = peek(node)\n  v = dom.read.value(node)\n", used),
        ("interpolate", "  label = f'${node}'\n  v = dom.read.value(node)\n", used),
        ("closure", "  later = () => node\n  v = dom.read.value(node)\n", used),
        ("rebind", "  node = 5\n  v = dom.read.value(node)\n", "no other name or binding may use it"),
        ("second-arg", "  v = dom.read.attr(\"x\", node)\n", used),
        (
            "for",
            "  for node in [1, 2]:\n    pass\n  v = dom.read.value(node)\n",
            "no other name or binding may use it",
        ),
        // Only `program.names` catches a closure's parameter: it is no name use and no decl.
        (
            "closure-param",
            "  later = (node) => 0\n  v = dom.read.value(node)\n",
            "no other name or binding may use it",
        ),
    ] {
        let source = changed(&source, look, body) + "\nfn peek(n: dom.Node) -> int:\n  0\n";
        refuses(&format!("bound-{name}"), &source, expected);
    }
    let sig = "pub fn look[dom.read](mut s: State, node: dom.Node, a: NoArgs) -> Looked:";
    refuses(
        "bound-second",
        &changed(
            &source,
            sig,
            "pub fn look[dom.read](mut s: State, node: dom.Node, other: dom.Node, a: NoArgs) -> Looked:",
        ),
        "takes one bound `dom.Node` at most: `other` is a second",
    );
    refuses(
        "bound-not-first",
        &changed(&source, sig, "pub fn look[dom.read](mut s: State, a: NoArgs, node: dom.Node) -> Looked:"),
        "the bound node of op `look` is its second parameter, right after the State",
    );
    refuses(
        "bound-mut",
        &changed(
            &source,
            sig,
            "pub fn look[dom.read](mut s: State, mut node: dom.Node, a: NoArgs) -> Looked:",
        ),
        "a plain `dom.Node` parameter: no `mut`",
    );
    refuses(
        "bound-no-args",
        &changed(&source, sig, "pub fn look[dom.read](mut s: State, node: dom.Node) -> Looked:"),
        "with a bound node it takes three parameters",
    );
    refuses(
        "bound-event",
        &(source.clone()
            + "\npub fn event(mut s: State, node: dom.Node, e: dom.read.Event) -> null:\n  null\n"),
        "`pub fn event` takes no `dom.Node`",
    );
    // No node outlives a call: a State field that reaches one, directly or inside another type.
    let state = "pub struct State:\n  looks: int = 0\n";
    for (name, field) in [
        ("near", "  near: dom.Node | null = null\n"),
        ("list", "  seen: List<dom.Node> = []\n"),
        ("holder", "  held: Holder = Holder()\n"),
        ("nested", "  held: Kept = Kept()\n"),
        ("alias", "  held: Maybe = null\n"),
    ] {
        let extra = "\nstruct Holder:\n  n: dom.Node | null = null\n\nstruct Kept:\n  inner: Holder = Holder()\n\ntype Maybe = Holder | null\n";
        refuses(
            &format!("bound-state-{name}"),
            &(changed(&source, state, &(state.to_string() + field)) + extra),
            "holds a `dom.Node`, directly or inside another type, and no node outlives a call",
        );
    }
}

/// An op that declares a node and lists `dom.read` builds, carries the three-parameter frame, and the
/// bound-node fixture's own text has no word the function may not hold.
#[test]
fn a_bound_callable_builds_with_the_three_parameter_frame() {
    let path = bound("bound-frame");
    let js = std::fs::read_to_string(&path).unwrap();
    assert!(js.starts_with("function (op, args, node) {\n"));
    assert!(js.contains("return $callableSlot(op, args, node);") && js.contains("})()(op, args, node);"));
    forbidden(&js);
}

/// If the frame cannot capture a getter it checks a node with (here the world has no
/// `Node.prototype.ownerDocument`), it fails closed: every node, a good input included, is
/// `bad_node`, and an op that takes none still runs.
#[test]
fn a_frame_that_cannot_capture_its_getters_refuses_every_node() {
    let path = bound("bound-closed");
    let got = run_with(
        &[&path],
        &[
            Step::Js("return callq(0, 'look', '{\"none\":true}', control.make('input', { _value: 'v' }));"),
            Step::Js("return callq(0, 'plain', '{\"none\":true}');"),
            Step::Call(0, "read", LOOK),
        ],
        r#"{"noOwnerDocument":true}"#,
    );
    assert_eq!(got[0], BAD_NODE, "a good input in a world the frame cannot check");
    assert_eq!(got[1], r#"{"ok":{"looks":1}}"#, "an op with no node still runs");
    assert_eq!(got[2], r#"{"ok":{"looks":1}}"#);
}

/// A named argument called `node` is no binding of the bound node: only the kinds that bind
/// names count (callable.lsc's `binders`), so a struct literal's `node:` builds.
#[test]
fn a_named_argument_called_node_is_no_binding() {
    let source = fixture("bound.dom.lsc") + "\nstruct Tagged:\n  node: str\n";
    let source = changed(
        &source,
        "  v = dom.read.value(node)\n",
        "  _ = Tagged(node: \"x\")\n  v = dom.read.value(node)\n",
    );
    callable("bound-named", &source);
}
