//! The pure LightScript `lsc/ui` package's frontend view values, natively
//! and on node, plain and under tests/golden_node.rs's poisoned prelude: its
//! own test program, lib/ui/tests/main.lsc, diffs.lsc, layers.lsc, roving.lsc,
//! redraw.lsc (`ui.diffAt`, `ui.diffAtMany`), components.lsc, parts.lsc,
//! routes.lsc, slots.lsc, slotbind.lsc, seen.lsc, firstpaint.lsc and remount.lsc, the keyed
//! diff's 500-row budget, lib/ui/tests/bench, and the same 500 rows as
//! components, lib/ui/tests/partsbench; that no package but lsc/ui implements
//! `ui.Instance`; `ui.html`'s second check alone,
//! tests/lib_ui_paint.test.lsc.in; the diff's one walk for its open layers'
//! paths, lib/ui/tests/paths.test.lsc.in; the two phases of `ui.phased`,
//! lib/ui/tests/phased.test.lsc.in; and that lib/ui/builders.lsc is what
//! tools/ui-builders.lsc writes, and makes the old builders' nodes,
//! lib/ui/tests/builders; and fluent-builder acceptance, lib/ui/tests/sidebar and
//! lib/ui/tests/composer: the dom-views fixture's sidebar and composer, as the fixture
//! writes them, render as their attribute-list forms do; how many block-builder
//! calls one function holds against the inliner's budget; and that a void tag's
//! block holds no items.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;

#[path = "support/style_values.rs"]
mod style_values;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-ui")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A fixed piece of JavaScript for node, by which the benches here judge
/// their CPU time on a slow or busy box: maps of strings to objects, made
/// and spread into lists, as a view build and a diff make and walk them
/// (the values arrive in order, so the sort only reverses them). It prints
/// 1600000.
const YARDSTICK: &str = "let n = 0; for (let r = 0; r < 80; r++) { const m = new Map(); \
    for (let i = 0; i < 20000; i++) m.set('k' + i, { i, s: String(i * r) }); \
    n += [...m.values()].sort((x, y) => y.i - x.i).length; } console.log(n);";

/// Whether a bench's CPU time `cpu` is within its budget: under `limit`, or
/// else under `ratio` times the CPU time that node takes for `YARDSTICK` on
/// this box now, the larger of two runs. The yardstick runs only past
/// `limit`, so a quiet box pays nothing for it. The second value says what
/// the yardstick took and the bound, for a message, or is empty.
fn within_budget(cpu: Duration, limit: Duration, ratio: f64) -> (bool, String) {
    if cpu < limit {
        return (true, String::new());
    }
    let yardstick = (0..2).map(|_| yardstick_cpu()).max().unwrap();
    let bound = yardstick.mul_f64(ratio);
    let said = format!("; the yardstick took {yardstick:?}, so the bound was {ratio} times that, {bound:?}");
    (cpu < bound, said)
}

/// The CPU time that node takes for `YARDSTICK`, which must print its sum.
fn yardstick_cpu() -> Duration {
    let mut node = Command::new("node");
    node.arg("-e").arg(YARDSTICK).stdin(Stdio::null());
    let (output, cpu) = cpu_limit::run_timed(&mut node, Duration::from_secs(60))
        .unwrap_or_else(|error| panic!("node -e: {error}"));
    assert_eq!(succeeded(output), "1600000\n", "the yardstick's sum");
    cpu
}

/// `within_budget` passes a time under its limit without running the
/// yardstick, and judges one past its limit by the yardstick: 1 s is under
/// 1000 times the yardstick's CPU time, and not under 0 times it.
#[test]
fn a_bench_past_its_limit_is_judged_by_the_yardstick() {
    assert_eq!(within_budget(Duration::from_millis(10), Duration::from_secs(1), 1.0), (true, String::new()));
    if !node_available() {
        eprintln!("skipping the yardstick: `node` does not run here");
        return;
    }
    let (within, said) = within_budget(Duration::from_secs(1), Duration::ZERO, 1000.0);
    assert!(within, "1 s was not within 1000 times the yardstick{said}");
    let (within, said) = within_budget(Duration::from_secs(1), Duration::ZERO, 0.0);
    assert!(!within, "1 s was within 0 times the yardstick{said}");
    eprintln!("1 s against a bound of 0{said}");
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// lib/ui's test program, copied out of lib/ui with its manifest pointed
/// at the library and locked there, as tests/lib_browser.rs does.
/// lib/ui/tests has its own package.lsc, so it is a package of its own,
/// which `lsc pkg lock` leaves out of lsc/ui's hash: a change under
/// lib/ui/tests alone changes neither compiler/lsc/carried.lsc nor the
/// package locks. Native must print each group's line, and node's standard
/// output must be native's byte for byte, plain and poisoned.
#[test]
fn lsc_ui_renders_and_refuses_the_same_trees_on_native_and_node() {
    let directory = scratch("package");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/ui/tests/main.lsc")).unwrap();
    std::fs::write(directory.join("diffs.lsc"), include_str!("../lib/ui/tests/diffs.lsc")).unwrap();
    std::fs::write(directory.join("layers.lsc"), include_str!("../lib/ui/tests/layers.lsc")).unwrap();
    std::fs::write(directory.join("roving.lsc"), include_str!("../lib/ui/tests/roving.lsc")).unwrap();
    std::fs::write(directory.join("redraw.lsc"), include_str!("../lib/ui/tests/redraw.lsc")).unwrap();
    std::fs::write(directory.join("components.lsc"), include_str!("../lib/ui/tests/components.lsc")).unwrap();
    std::fs::write(directory.join("parts.lsc"), include_str!("../lib/ui/tests/parts.lsc")).unwrap();
    std::fs::write(directory.join("routes.lsc"), include_str!("../lib/ui/tests/routes.lsc")).unwrap();
    std::fs::write(directory.join("slots.lsc"), include_str!("../lib/ui/tests/slots.lsc")).unwrap();
    std::fs::write(directory.join("slotbind.lsc"), include_str!("../lib/ui/tests/slotbind.lsc")).unwrap();
    std::fs::write(directory.join("seen.lsc"), include_str!("../lib/ui/tests/seen.lsc")).unwrap();
    std::fs::write(directory.join("firstpaint.lsc"), include_str!("../lib/ui/tests/firstpaint.lsc")).unwrap();
    std::fs::write(directory.join("remount.lsc"), include_str!("../lib/ui/tests/remount.lsc")).unwrap();
    std::fs::write(directory.join("drags.lsc"), include_str!("../lib/ui/tests/drags.lsc")).unwrap();
    std::fs::write(directory.join("fields.lsc"), include_str!("../lib/ui/tests/fields.lsc")).unwrap();
    std::fs::write(directory.join("files.lsc"), include_str!("../lib/ui/tests/files.lsc")).unwrap();
    std::fs::write(directory.join("visibles.lsc"), include_str!("../lib/ui/tests/visibles.lsc")).unwrap();
    std::fs::write(directory.join("pointers.lsc"), include_str!("../lib/ui/tests/pointers.lsc")).unwrap();
    std::fs::write(directory.join("islands.lsc"), include_str!("../lib/ui/tests/islands.lsc")).unwrap();
    std::fs::write(directory.join("maptrees.lsc"), include_str!("../lib/ui/tests/maptrees.lsc")).unwrap();
    std::fs::write(directory.join("carets.lsc"), include_str!("../lib/ui/tests/carets.lsc")).unwrap();
    std::fs::write(directory.join("selection.lsc"), include_str!("../lib/ui/tests/selection.lsc")).unwrap();
    std::fs::write(directory.join("firstfield.lsc"), include_str!("../lib/ui/tests/firstfield.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let native = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(
        native,
        "views: sidebar rows and composer\n\
         escaping: text, attributes, textarea, rooted ids, controls\n\
         email: control type, keyboard hints and unchanged attribute boundaries\n\
         typed fields: url, tel, number, date and datetime-local\n\
         native fields: min, max, pattern, enterkeyhint, month and password, autocomplete as the standard writes it; credential fields hold no value and only on a server's page\n\
         urls: declared paths, stars, hosts and images pass; javascript:, undeclared and odd URLs fail; save and new-tab links\n\
         forms: a native POST goes only to a declared post path; cross-origin, undeclared and GET forms fail; form fields only in posting forms\n\
         files: a file picker in a multipart posting form, its accept, capture and multiple, and no value; none in a mounted page without on_files\n\
         form attributes: name, autocomplete on or off and novalidate, drawn, refused where they don't fit and patched in place when mounted\n\
         mounted files: on_files and its records, files_edit's patches, and what a mounted file input refuses\n\
         form json: edited fields only, checkboxes, lists, numbers, repeats and empty required fields\n\
         styles: allowed forms pass; escapes, quotes, comments and other functions fail\n\
         elements: tags, attributes and nesting outside the allowlists fail\n\
         key checks: repeated and mixed keys fail\n\
         errors: every problem, each with its place\n\
         copy: ui.onCopy on a button only, at most 65,536 UTF-16 units, its text in its listen patch\n\
         key copy: ui.onKeyCopy on any element but a field's, a chord with Ctrl, Meta or Mod, at most 65,536 UTF-16 units, chord and text in its listen patch\n\
         patches: one per change, none for an unchanged view or a new message\n\
         keyed: the fewest moves, and kept rows keep their ids\n\
         controls: values after options, key bindings by key, children where none may be\n\
         refused: a bad list keeps its last good children, and the rest is patched\n\
         properties: 300 random renders patch the model DOM to the view\n\
         random trees: 300 renders, 176 refused in part, each patched to the mounted tree\n\
         layer checks passed\n\
         lift checks passed\n\
         named frame checks passed\n\
         anchor checks passed\n\
         flow checks passed\n\
         manual checks passed\n\
         page sheet checks passed\n\
         lock sheet checks passed\n\
         exit checks passed\n\
         hint checks passed\n\
         layer diffs passed\n\
         layer order: several open layers, nested, side by side and shut, in tree order, with ui.check's problems\n\
         redraw: fields, boxes and open layers outside the subtree are sent again, and clash with it\n\
         redraw properties: 300 random redraws of 1 to 3 subtrees give the whole-page diff, 102 refused, 68 sending outside them, 58 at text nodes, 99 with a new key (59 not refused), 58 with two in one list (18 trading places), 151 with one under or at another\n\
         redraw many: several subtrees in one patch list give the whole-page diff, with nested, repeated and missing paths as documented\n\
         roving checks passed\n\
         switches: a button with role, state and name; hand-made switches without them fail\n\
         components: steps, outs in order, named reads, uploads, mounts, props changes, replies and stops\n\
         component ids: each instance's own, its references in its own view, scoped forms no view can write, the root's as before\n\
         parts: placements mount, keep state, skip, move and unmount in tree order, with their problems\n\
         routes: records and replies through the tree, outs in order, redrawn alone, refused changes undone\n\
         slots: kids drawn in the slot, their events and instances the parent's, redrawn when they change\n\
         slotBind: direct element binding, multi-port slotEach, mapTree, precedence, dual events, lifted kids and fail-closed checks\n\
         seen: every instance with its place, props, state, pending effects and dropped replies; replay rebuilds them\n\
         first paint: components drawn as inline, ids scoped by mount, kids in slots, no effect run, refused as the browser refuses, a print of its instances, a combobox with no list in the paint written plain, a declared image path the same in the paint and the first render\n\
         remount: a page drawn again from nothing keeps every instance, asks for nothing, and goes on\n\
         punctuation keys: bound outside fields, refused with Shift+ or on a field, as letters, Space and AltGr are\n\
         animation end: ui.onAnimationEnd on any element, a word name, one to an element, its name in its listen patch\n\
         painted: ui.onPainted on any HTML element, refused on an svg, a word token, one to an element, its token in its listen patch\n\
         box size: ui.onBoxSize on any HTML element, refused on an svg or with a value, one to an element, and ui.boxSizeRecord decodes subpixel sizes\n\
         first field: focusFirstField's listen and unlisten patches, refused on an svg or with a value, nothing in the HTML; focusFirstFieldIn in Ran.focus as *<mount>-<id> in order, with no request id, ending a pending effect of its name\n\
         image load: ui.img on_load, two messages, only an img, their listen and unlisten patches\n\
         scroll seam: scroll metrics, an end anchor with its threshold, an intent that reruns on a new request\n\
         observe: a computed length and landed items, their listen patches, decoders and refusals\n\
         consume takes Escape and Enter only\n\
         page keys: a body-only binding on a nested node; keys that never fire, Consume+ and a second Page+ are refused\n\
         paste listens on fields only\n\
         pointer listeners, capture and records\n\
         form: names a form id on a button only\n\
         drags: the drag label's events, its first paint and listen patches, and each refusal\n\
         visible cases passed\n\
         fields: read_only, on_focus and on_blur on input, textarea and dateInput, readonly apart from disabled, in the paint and the diff, and the focus and blur events with the field's value\n\
         indeterminate: a checkbox's property, nothing in the first paint, a patch on every render, and refused on anything but a checkbox\n\
         islands: ids of their own in any messages, own state, no outs, keyed moves, no slot, placedIn or placedForm, scopes above stop at them\n\
         map trees: an edit reaches a placement's kids, which keeps its state and events; post-order, once a node; readers, slotEach and islands kept; a placement's attributes checked again; a key written in them moves the node's key\n\
         color: a native color input, #rrggbb in the paint and the diff, refused written another way\n\
         optgroup: titled option groups in a select, the chosen option selected in its group, refused outside a select or with no label\n\
         carets: an input record's selection in UTF-8 bytes as the membrane gives it, its direction (forward when empty), input type and composing, from the app's view, an instance's and an instance's kids; null and \"\" without one or with half of one\n\
         selection: a field's selection: as a range patch before its value patch on every render, in bytes, the end first when backward, an end before the start at the start; nothing without a value, nothing in the HTML, a hand-built range not refused\n\
         refused links: htmlDisablingRefusedLinks disables bad hrefs with aria-disabled and reports them in tree order while keeping ui.html strict\n\
         ui cases passed\n"
    );
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
}

/// lib/ui/builders.lsc is what tools/ui-builders.lsc writes from its table:
/// edit the table and run the tool, never the file.
#[test]
fn lsc_ui_builders_are_what_the_tool_writes() {
    let written = succeeded(invoke(&root(), &["run", "tools/ui-builders.lsc"]));
    let module = std::fs::read_to_string(root().join("lib/ui/builders.lsc")).unwrap();
    assert!(
        written == module,
        "lib/ui/builders.lsc is not what tools/ui-builders.lsc writes: run\n  \
         lsc run tools/ui-builders.lsc > /tmp/builders.lsc && cp /tmp/builders.lsc lib/ui/builders.lsc"
    );
}

/// tools/ui-builders.lsc refuses a table that is wrong (`mismatch`):
/// a label `labels()` lacks, or a required label no `lead` writes, where a
/// name in a string is no write: in one with an escaped `\"` before it, or
/// in an f-string's text, though one in its `${...}` is. Each case runs a
/// copy of the tool whose textarea entry is changed.
#[test]
fn lsc_ui_builders_refuse_a_wrong_table() {
    let tool = std::fs::read_to_string(root().join("tools/ui-builders.lsc")).unwrap();
    let directory = scratch("wrong-table");
    let labels = r#"labels: common().concat(field()).concat(["rows"])"#;
    let lead = r#"lead: ["plain(\"aria-label\", label)"]"#;
    let unwritten = "`textarea` requires `label`, but no lead writes it";
    for (name, from, to, refused) in [
        (
            "unknown",
            labels,
            r#"labels: common().concat(field()).concat(["rows", "nope"])"#,
            Some("`textarea` takes `nope`, which labels() lacks"),
        ),
        ("unwritten", lead, r#"lead: ["plain(\"aria-label\", \"the name\")"]"#, Some(unwritten)),
        ("escaped", lead, r#"lead: ["plain(\"aria-label\", \"the \\\"label\\\"\")"]"#, Some(unwritten)),
        ("f-text", lead, r#"lead: ["plain(\"aria-label\", f'the label')"]"#, Some(unwritten)),
        ("f-hole", lead, r#"lead: ["plain(\"aria-label\", f'the \${label}')"]"#, None),
    ] {
        let textarea = tool.find("name: \"textarea\"").expect("the table has a textarea");
        let at = textarea + tool[textarea..].find(from).unwrap_or_else(|| panic!("{name}: no `{from}`"));
        let changed = format!("{}{to}{}", &tool[..at], &tool[at + from.len()..]);
        let path = directory.join(format!("{name}.lsc"));
        std::fs::write(&path, changed).unwrap();
        let output = invoke(&directory, &["run", path.to_str().unwrap()]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match refused {
            Some(why) => {
                assert_eq!(output.status.code(), Some(1), "{name}: exit status\nstderr:\n{stderr}");
                assert!(stderr.contains(&format!("ui-builders: {why}")), "{name}: stderr:\n{stderr}");
            }
            None => {
                succeeded(output);
            }
        }
    }
}

/// The receiver-block builders make the nodes the attribute-list builders
/// made, for a call whose list was in the labels' shared order (the
/// builders design), lib/ui/tests/builders: natively, and on node
/// byte for byte, plain and poisoned.
#[test]
fn lsc_ui_builders_make_the_nodes_of_the_old_builders() {
    let directory = scratch("builders");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/builders/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/ui/tests/builders/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let native = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(native, "builders: 24 cases, each the node of its old call\n");
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return;
    }
    let script = directory.join("builders.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
}

/// The dom-views fixture's sidebar as the fixture writes it: the code block after
/// "The sidebar, ported from" in tests/fixtures/lib_ui/dom-views.md.
fn doc_sidebar() -> String {
    let doc = include_str!("fixtures/lib_ui/dom-views.md");
    let from = doc.find("The sidebar, ported from").expect("the fixture ports the sidebar");
    let block = &doc[from..];
    let start = block.find("```lsc\n").expect("the sidebar's code block") + "```lsc\n".len();
    let len = block[start..].find("```\n").expect("the code block ends");
    block[start..start + len].to_string()
}

/// U6's acceptance (the dom-views fixture; the builders
/// design, Context & goals), lib/ui/tests/sidebar: the fixture's
/// sidebar, view/sidebar.lsc, whose text after its imports is the fixture's,
/// compiles, and in ten states that reach each of its branches gives the
/// nodes and the HTML of the same view in the attribute-list form, natively
/// and on node byte for byte, plain and poisoned.
#[test]
fn lsc_ui_renders_the_doc_s_sidebar_as_the_attribute_list_form_does() {
    let package = root().join("lib/ui/tests/sidebar");
    let sidebar = std::fs::read_to_string(package.join("view/sidebar.lsc")).unwrap();
    assert!(
        sidebar.ends_with(&format!("import model.{{Msg, Open, State, skeletonRows}}\n\n{}", doc_sidebar())),
        "lib/ui/tests/sidebar/view/sidebar.lsc, after its imports, is not the fixture's sidebar"
    );
    let directory = scratch("sidebar");
    copy_package(&package, &directory);
    let manifest = include_str!("../lib/ui/tests/sidebar/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", root().join("lib/ui").display()))
        .replace("path: \"../../../url\"", &format!("path: \"{}\"", root().join("lib/url").display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let native = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(native, "sidebar: 10 states, the same nodes and HTML as the attribute-list form\n");
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return;
    }
    let script = directory.join("sidebar.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
}

/// The inliner's budget against the builders (the builders design as built):
/// each call of a builder that takes a block, which since a later change
/// is every builder but `switch`, void tags too, costs 2 of a function's 512
/// copies (src/inline.rs, `BUDGET`), whether it is given a block or not. So one
/// function holds 256 such calls: `ui.div()` with 255 `.span` or `.br()` items
/// checks, and with 256 it is refused, with help that says what to do.
#[test]
fn a_function_holds_256_block_builder_calls() {
    for (tag, arguments) in [("span", "\"x\""), ("br", "")] {
        for calls in [255, 256] {
            let directory = scratch(&format!("budget-{tag}-{calls}"));
            let manifest = format!(
                "Package(\n  name: \"lsc/ui_budget\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
                 deps: [Dep(name: \"ui\", path: \"{}\")]\n)\n",
                root().join("lib/ui").display()
            );
            std::fs::write(directory.join("package.lsc"), manifest).unwrap();
            let items: String = (1..=calls).map(|_| format!("    .{tag}({arguments})\n")).collect();
            let program = format!(
                "import ui\n\nstruct Open:\n  id: str\n\n\
                 fn many() -> ui.Node<Open>:\n  ui.div():\n{items}\n\
                 fn main[log]():\n  log(f'${{many().children.length()}}')\n"
            );
            std::fs::write(directory.join("main.lsc"), program).unwrap();
            // Locking checks the program too, so it fails as `check` does.
            let _ = invoke(&directory, &["pkg", "lock", "."]);
            let output = invoke(&directory, &["check", "."]);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if calls == 255 {
                assert!(output.status.success(), "255 `.{tag}` items were refused:\n{stderr}");
                continue;
            }
            assert!(!output.status.success(), "256 `.{tag}` items checked");
            for want in [
                "error: the block calls in `many` copy in more than 512 blocks and block functions",
                "help: each block call copies its block function and its block in place",
            ] {
                assert!(
                    stderr.contains(want),
                    "256 `.{tag}` items were refused, but without `{want}`:\n{stderr}"
                );
            }
        }
    }
}

/// A void tag's block holds no children: its receiver, `ui.NoKids`, has no
/// methods, so a `.` item there is refused with help that says the block holds
/// no items, whether the tag is a `Kids` method in another block or a top-level
/// builder, though lsc/ui has functions of the items' names.
#[test]
fn a_void_tag_s_block_holds_no_items() {
    let cases: [(&str, &str, &[&str]); 2] = [
        (
            "nested",
            "  ui.div():\n    .input(label: \"Name\"):\n      .span(\"x\")\n",
            &[
                "error: unknown method `span` for `ui.NoKids`",
                "help: `lsc/ui.Kids.input`'s block holds no items: its receiver, `ui.NoKids`, has no methods",
                "move `.span(...)` out of `lsc/ui.Kids.input`'s block",
            ],
        ),
        (
            "top",
            "  ui.input(label: \"Name\"):\n    .text(\"x\")\n",
            &[
                "error: unknown method `text` for `ui.NoKids`",
                "help: `lsc/ui.input`'s block holds no items: its receiver, `ui.NoKids`, has no methods",
            ],
        ),
    ];
    for (name, view, wants) in cases {
        let directory = scratch(&format!("void-{name}"));
        let manifest = format!(
            "Package(\n  name: \"lsc/ui_void\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
             deps: [Dep(name: \"ui\", path: \"{}\")]\n)\n",
            root().join("lib/ui").display()
        );
        std::fs::write(directory.join("package.lsc"), manifest).unwrap();
        let program = format!(
            "import ui\n\nstruct Open:\n  id: str\n\nfn field() -> ui.Node<Open>:\n{view}\n\
             fn main[log]():\n  log(f'${{field().children.length()}}')\n"
        );
        std::fs::write(directory.join("main.lsc"), program).unwrap();
        // Locking checks the program too, so it fails as `check` does.
        let _ = invoke(&directory, &["pkg", "lock", "."]);
        let output = invoke(&directory, &["check", "."]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{name}: a `.` item in a void tag's block checked");
        for want in wants {
            assert!(
                stderr.contains(want),
                "{name}: the block's item was refused, but without `{want}`:\n{stderr}"
            );
        }
    }
}

/// The dom-views fixture's composer as the fixture writes it: the code block after
/// "The composer, written as a view" in tests/fixtures/lib_ui/dom-views.md.
fn doc_composer() -> String {
    let doc = include_str!("fixtures/lib_ui/dom-views.md");
    let from = doc.find("The composer, written as a view").expect("the fixture writes a composer");
    let block = &doc[from..];
    let start = block.find("```lsc\n").expect("the composer's code block") + "```lsc\n".len();
    let len = block[start..].find("```\n").expect("the code block ends");
    block[start..start + len].to_string()
}

/// U6's acceptance (the dom-views fixture; the builders
/// design, Context & goals), lib/ui/tests/composer: the fixture's
/// composer, view/composer.lsc, whose text after its imports is the fixture's,
/// compiles; in six states that reach each of its branches it gives the
/// nodes and the HTML of the same view in the attribute-list form; and its
/// `composerUpdate` gives each kind of event the step its arm should:
/// natively, and on node byte for byte, plain and poisoned. When lsc/ui's
/// API changes on purpose so the fixture's text no longer compiles, change the
/// fixture's code block (tests/fixtures/lib_ui/dom-views.md) and view/composer.lsc together, with a
/// line in the fixture saying why; the same goes for the sidebar's test above.
#[test]
fn lsc_ui_renders_the_doc_s_composer_as_the_attribute_list_form_does() {
    let package = root().join("lib/ui/tests/composer");
    let composer = std::fs::read_to_string(package.join("view/composer.lsc")).unwrap();
    assert!(
        composer.ends_with(&format!(
            "import model.{{Draft, Model, Msg, Retry, Send, Step, Typed, sendDraft}}\n\n{}",
            doc_composer()
        )),
        "lib/ui/tests/composer/view/composer.lsc, after its imports, is not the fixture's composer"
    );
    let directory = scratch("composer");
    copy_package(&package, &directory);
    let manifest = include_str!("../lib/ui/tests/composer/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", root().join("lib/ui").display()))
        .replace("path: \"../../../icons\"", &format!("path: \"{}\"", root().join("lib/icons").display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let native = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(
        native,
        "composer: 6 states, the same nodes and HTML as the attribute-list form\n\
         composerUpdate: 10 events, each the step its arm gives\n"
    );
    if !node_available() {
        eprintln!("skipping the node runs: `node` does not run here");
        return;
    }
    let script = directory.join("composer.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
}

/// The keyed diff's first budget (the design): a
/// 500-row sidebar where one row changed, diffed on node. The budget is 2 ms
/// on a fleet host, "to measure, not promises", so this prints what it
/// measures, and fails only far past it, as a diff that copies each list
/// it passes or walks once took 30 ms. It checks that the diff gives the
/// one patch the change needs. Then the same row is redrawn alone with
/// `ui.diffAt`, which
/// must give that one patch too, and it prints both medians.
///
/// The program's own medians are by the clock, which the tests running
/// beside it on a loaded box stretch: in CI on Nov 6 the median diff took
/// 21.6 to 32.4 ms by it. So the bound is on the node process's CPU time
/// (`BENCH_LIMIT`), and past it on that time against a yardstick's
/// (`BENCH_RATIO`).
#[test]
fn lsc_ui_diffs_a_500_row_sidebar_on_node() {
    if !node_available() {
        eprintln!("skipping the 500-row diff: `node` does not run here");
        return;
    }
    let directory = scratch("bench");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/bench/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/ui/tests/bench/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let script = directory.join("bench.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    let mut node = Command::new("node");
    node.arg(&script).current_dir(&directory).stdin(Stdio::null());
    let (output, cpu) = cpu_limit::run_timed(&mut node, BENCH_LIMIT * 10)
        .unwrap_or_else(|error| panic!("node {}: {error}", script.display()));
    let out = succeeded(output);
    eprintln!("{out}the whole run: {cpu:?} of CPU time");
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("500 rows, one changed: text 1375 \"Chat 250, round 119\""));
    let median: u64 = lines
        .next()
        .and_then(|line| line.strip_prefix("diff_us median "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|us| us.parse().ok())
        .unwrap_or_else(|| panic!("no diff_us line in:\n{out}"));
    let rest: Vec<&str> = lines.collect();
    assert!(
        rest.contains(&"one row redrawn alone: text 1375 \"Chat 250, redrawn 119\""),
        "no line for the row redrawn alone with diffAt, or another patch, in:\n{out}"
    );
    let alone: u64 = rest
        .iter()
        .find_map(|line| line.strip_prefix("diffAt_us median "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|us| us.parse().ok())
        .unwrap_or_else(|| panic!("no diffAt_us line in:\n{out}"));
    let (within, yardstick) = within_budget(cpu, BENCH_LIMIT, BENCH_RATIO);
    assert!(
        within,
        "the 500-row bench took {cpu:?} of CPU time on node, past {BENCH_LIMIT:?}{yardstick}: are its \
         120 diffs or 120 diffAt redraws slow? (the median diff took {median} us by the clock, and the \
         median diffAt {alone} us)"
    );
}

/// How many times `YARDSTICK`'s CPU time the 500-row bench may take once
/// it is past `BENCH_LIMIT`. On a 96-core CI host (load 70 to 80, Nov 7)
/// it took 1.45 to 1.75 times as long as the yardstick, the two run by
/// turns. At 4.5, a box where the bench takes 1.3 s allows it some 3.3 s
/// at the higher ratio and 4.0 s at the lower, about `BENCH_LIMIT`, and a
/// box that stretches both alike, by its speed or its load, stretches the
/// bound with them. The two failures below were on boxes with more
/// runnable threads than cores, where the ratio has not been measured; a
/// ratio that is off there only fails what fails today.
const BENCH_RATIO: f64 = 4.5;

/// The CPU time that the 500-row bench's node process may take: its 120
/// rounds, each a view build and a diff, the first mount, its 120 rounds of
/// one row built and redrawn with `diffAt` (on a loaded CI host on Nov 7, a
/// median of 0.7 ms against 2.7 ms for the whole diff), and node's start.
/// On a CI host (Nov 6) it took 1.0 s, with a median diff of 1.5 ms; with 64
/// busy loops on its 4 CPUs, 0.8 s of CPU and 8.7 s by the clock, where the
/// program's median view build took 41 ms by the clock, not 2 ms. So the
/// 120 diffs may take some 2 s more than today's before it fails: about
/// 18 ms each, nine times the budget. Diffs of 30 ms would add 3.4 s, for
/// some 4.4 s in all.
///
/// A slower or busier box stretches CPU time too, so past this the bench
/// is judged by `YARDSTICK` instead (`within_budget`, `BENCH_RATIO`).
/// main-tests failed it twice on Nov 7 with nothing slow: at 3.07 to 3.29
/// s on a CI host with 48 jobs, where the same tree took 1.36 s
/// on another host, and on a 48-core CI host at load 65, where it
/// took 1.3 s on the first.
const BENCH_LIMIT: Duration = Duration::from_secs(3);

/// `ui.Instance` is sealed: no package
/// but lsc/ui can implement it, since its methods name lsc/ui's private
/// `Counts`, `Resolved`, `Emitted`, `Within` and `Routed`. The diff trusts
/// an instance to check the view it draws, and `ui.html` writes what its
/// `html` gives, so an outside one could skip the checks and write raw
/// HTML into a server's first paint. This checks that lsc refuses one.
#[test]
fn lsc_ui_instance_is_implemented_only_by_lsc_ui() {
    let directory = scratch("sealed");
    let library = root().join("lib/ui");
    std::fs::write(
        directory.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/ui_sealed\"\n  version: \"0.1.0\"\n  capabilities: []\n  \
             deps: [Dep(name: \"ui\", path: \"{}\")]\n)\n",
            library.display()
        ),
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), SEALED).unwrap();
    // Locking checks the program too, so it fails as `check` does.
    let _ = invoke(&directory, &["pkg", "lock", "."]);
    let output = invoke(&directory, &["check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "an outside `impl ui.Instance` checked:\n{stderr}");
    assert!(
        stderr.contains("`Counts` in module `lsc/ui` is not `pub`"),
        "an outside `impl ui.Instance` was refused, but not for naming lsc/ui's private `Counts`:\n{stderr}"
    );
}

const SEALED: &str = "\
// A package outside lsc/ui that implements ui.Instance.
import ui

struct Fake impl ui.Instance<int>:
  n: int

  fn sameAs(self, old: ui.Instance<int>) -> bool:
    false

  fn resolve(self, old: ui.Instance<int> | null, c: ui.Counts, w: ui.Within, g: ui.Grants) -> ui.Resolved<int>:
    self.resolve(old, c, w, g)

fn main() -> int:
  0
";

/// `ui.Quiet`, the messages of a `ui.island`'s component, has no value
/// another package can build: its one field is lsc/ui's private
/// `QuietNever`. So an island's component has no out to send its parent,
/// which is what lets `ui.island` place it in messages that are not
/// `Equal`.
#[test]
fn lsc_ui_quiet_is_built_only_by_lsc_ui() {
    let directory = scratch("quiet");
    let library = root().join("lib/ui");
    std::fs::write(
        directory.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/ui_quiet\"\n  version: \"0.1.0\"\n  capabilities: []\n  \
             deps: [Dep(name: \"ui\", path: \"{}\")]\n)\n",
            library.display()
        ),
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), QUIET).unwrap();
    let _ = invoke(&directory, &["pkg", "lock", "."]);
    let output = invoke(&directory, &["check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "an outside `ui.Quiet` checked:\n{stderr}");
    assert!(
        stderr.contains("`QuietNever` in module `lsc/ui` is not `pub`"),
        "an outside `ui.Quiet` was refused, but not for naming lsc/ui's private `QuietNever`:\n{stderr}"
    );
}

const QUIET: &str = "\
// A package outside lsc/ui that builds a ui.Quiet, to send it from an island.
import ui

fn main() -> int:
  q = ui.Quiet(never: ui.QuietNever(never: true))
  _ = q
  0
";

/// `ui.html`'s second check alone: it checks
/// the mounted tree a render passed again, as plain nodes, so a problem a
/// path in the diff drops is refused rather than written. The test file,
/// tests/lib_ui_paint.test.lsc.in, builds such trees from lsc/ui's own
/// private types, so it runs inside a copy of lib/ui. Its package.lsc
/// grants nothing more: a test build's runner holds `log` and `args` as
/// the compiler's code, which needs no line in package.lsc
/// (compiler/lsc/packages.lsc), and these tests ask for no capability.
#[test]
fn lsc_ui_html_checks_again_what_a_render_passed() {
    let directory = scratch("inside");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    // lsc/ui depends on lsc/json (`../json`, lib/ui/fields.lsc).
    copy_package(&root().join("lib/json"), &directory.join("json"));
    std::fs::write(copy.join("html.test.lsc"), include_str!("lib_ui_paint.test.lsc.in")).unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("4 passed, 0 failed"), "{out}");
}

/// The diff's one walk for the paths of all the open layers a render sends
/// (`pathsTo`), against the walk for each id it replaced, and `layersLast`
/// against itself as it was with that walk: the same paths, patches in the
/// same order, clashes and problems, on trees and patches written out and
/// 300 random ones of each. Both are private, so the test file,
/// lib/ui/tests/paths.test.lsc.in, runs in a copy of lib/ui as the one
/// above does.
#[test]
fn lsc_ui_finds_layer_paths_in_one_walk_as_it_did_in_one_per_layer() {
    let directory = scratch("paths");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    // lsc/ui depends on lsc/json (`../json`, lib/ui/fields.lsc).
    copy_package(&root().join("lib/json"), &directory.join("json"));
    std::fs::write(copy.join("paths.test.lsc"), include_str!("../lib/ui/tests/paths.test.lsc.in")).unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("7 passed, 0 failed"), "{out}");
}

/// Whether a placement is an island comes from its way alone
/// (lib/ui/part.lsc, `KidWay.takesKids`, `Part.placedByIsland`): `partOf`
/// takes no island flag, so a `NoKidsWay` instance is an island and a
/// `WithKidsWay` one is not. `partOf` and `Part` are private, so the test
/// file, lib/ui/tests/way.test.lsc.in, runs in a copy of lib/ui as the
/// ones above do.
#[test]
fn lsc_ui_an_island_is_what_its_way_says() {
    let directory = scratch("way");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    // lsc/ui depends on lsc/json (`../json`, lib/ui/fields.lsc).
    copy_package(&root().join("lib/json"), &directory.join("json"));
    std::fs::write(copy.join("way.test.lsc"), include_str!("../lib/ui/tests/way.test.lsc.in")).unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("2 passed, 0 failed"), "{out}");
}

/// The control a label around it names for `ui.check`'s hint name rule
/// (check.lsc's `firstLabelable`) is HTML's first labelable element: a
/// hidden input is skipped, and a meter, an output or a progress counts.
/// `ui.check` refuses those before the hint check, and the function is
/// private, so lib/ui/tests/labelable.test.lsc.in runs in a copy of lib/ui
/// as paths.test.lsc.in does.
#[test]
fn lsc_ui_a_label_names_its_first_labelable_element() {
    let directory = scratch("labelable");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    copy_package(&root().join("lib/json"), &directory.join("json"));
    std::fs::write(copy.join("labelable.test.lsc"), include_str!("../lib/ui/tests/labelable.test.lsc.in"))
        .unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("5 passed, 0 failed"), "{out}");
}

/// Copies the package at `from` to `to`, its `tests` folder left out.
fn copy_package(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let path = entry.path();
        if path.is_dir() {
            if name != "tests" {
                copy_package(&path, &to.join(&name));
            }
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// The 500-row bench with rows as components (the parts bench),
/// lib/ui/tests/partsbench: on node, one row's props changed (the view built
/// and diffed), one row's own update through `ui.route`, the same view again,
/// and the first two keyed rows swapped (a `move`), on plain rows and on rows
/// with a checkbox each, plus two placement cases on 500 plain component rows
/// inside a named `"overlay"` frame with a mounted named lift (one row moved
/// and a second named lift inserted ahead of the mounted one). Its budget is
/// 5 ms for each by the clock, which this prints but, as for the plain bench
/// above, does not check: the bound is on the node process's CPU time
/// (`PARTS_BENCH_LIMIT`, and past it `PARTS_BENCH_RATIO` times the
/// yardstick's). It checks each list's patches, and that every checkbox's
/// checked state is sent again in each. The "nothing changed" diff only skips
/// each row and sends its states again, so its median on checkbox rows less
/// that on plain rows is what the 500 re-sent states cost; it prints that too,
/// along with the lifted-vs-unlifted row-move medians.
#[test]
fn lsc_ui_diffs_500_rows_as_components_on_node() {
    if !node_available() {
        eprintln!("skipping the 500 rows as components: `node` does not run here");
        return;
    }
    let directory = scratch("partsbench");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/partsbench/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/ui/tests/partsbench/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let script = directory.join("partsbench.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    let mut node = Command::new("node");
    node.arg(&script).current_dir(&directory).stdin(Stdio::null());
    let (output, cpu) = cpu_limit::run_timed(&mut node, PARTS_BENCH_LIMIT * 10)
        .unwrap_or_else(|error| panic!("node {}: {error}", script.display()));
    let out = succeeded(output);
    eprintln!("{out}the whole run: {cpu:?} of CPU time");
    let lines: Vec<&str> = out.lines().collect();
    for want in [
        "plain rows, one row's props changed: text 1375 \"Chat 250, round 119\" | states 0",
        "plain rows, one row's own update: attr 1373 class=\"row\" | states 0",
        "plain rows, nothing changed: none | states 0",
        "plain rows, one row moved: move 2746 into 2 before 2741 | states 0",
        "checkbox rows, one row's props changed: text 1624 \"Chat 250, round 119\" | states 500",
        "checkbox rows, one row's own update: attr 1622 class=\"row\" | states 500",
        "checkbox rows, nothing changed: none | states 500",
        "checkbox rows, one row moved: move 3245 into 2 before 3239 | states 500",
        "lifted rows, one row moved: move 2751 into 7 before 2746 | states 0",
        "lifted rows, lift inserted: create 2761 div; createText 2760 \"\"; create 2759 aside; createText 2758 \"First\"; insert 2758 into 2759 before 0; insert 2759 into 1 before 0; insert 2760 into 2761 before 0; insert 2761 into 2 before 3; move 2759 into 1 before 5 | states 0",
    ] {
        assert!(lines.contains(&want), "no line {want:?} in:\n{out}");
    }
    let median = |prefix: &str| -> u64 {
        lines
            .iter()
            .find_map(|line| line.strip_prefix(prefix))
            .and_then(|rest| rest.split(' ').next())
            .and_then(|us| us.parse().ok())
            .unwrap_or_else(|| panic!("no line starting {prefix:?} in:\n{out}"))
    };
    let plain = median("plain rows unchanged_us median ");
    let boxes = median("checkbox rows unchanged_us median ");
    let plain_move = median("plain rows move_us median ");
    let lifted_move = median("lifted rows move_us median ");
    let lifted_toggle = median("lifted rows lift_toggle_us median ");
    eprintln!(
        "the 500 re-sent checked states: {} us by the clock (checkbox rows' unchanged diff, {boxes} us, \
         less plain rows', {plain} us)",
        boxes.saturating_sub(plain)
    );
    eprintln!(
        "named-lift placement overhead: {} us by the clock (lifted rows' move, {lifted_move} us, \
         less plain rows' move, {plain_move} us; lift toggle {lifted_toggle} us)",
        lifted_move.saturating_sub(plain_move)
    );
    let (within, yardstick) = within_budget(cpu, PARTS_BENCH_LIMIT, PARTS_BENCH_RATIO);
    assert!(
        within,
        "the 500 rows as components took {cpu:?} of CPU time on node, past {PARTS_BENCH_LIMIT:?}\
         {yardstick}: are its diffs or routes slow? (medians by the clock: props {} and {} us, route {} \
         and {} us, move {plain_move} and {} us, lifted move {lifted_move} us, lift toggle {lifted_toggle} us)",
        median("plain rows props_us median "),
        median("checkbox rows props_us median "),
        median("plain rows route_us median "),
        median("checkbox rows route_us median "),
        median("checkbox rows move_us median ")
    );
}

/// The CPU time that the parts bench's node process may take: three mounts
/// of 500 instances, then 1,200 rounds (four cases of 120 each for plain and
/// checkbox rows: a view built and diffed, a route, a diff of the same view,
/// or a moved row; plus two cases of 120 each with a named lift mounted: a
/// moved row and a second named lift toggled ahead of the mounted one). On a
/// CI host, loaded, on Nov 7 (when the bench had 720 rounds), it took 2.1 s,
/// with medians of 1.3 to 2.0 ms each; before `withParts` took its map by
/// reference, each round copied the map once per node and the run took 10.4 s.
/// After avoiding empty `degraded` maps, unchanged-`Part` spreads, `waitingIn`
/// walks without waiting inboxes, repeated `resend` walks, and `plainOf`
/// copies in `reconcileFrames` (Dec 20, 1,200 rounds), it stays well within
/// 6 s (~3 to 4x the yardstick). A slower or busier box stretches CPU time
/// too, so past this the bench is judged by `YARDSTICK` instead
/// (`within_budget`, `PARTS_BENCH_RATIO`), as the plain bench is.
const PARTS_BENCH_LIMIT: Duration = Duration::from_secs(6);

/// How many times `YARDSTICK`'s CPU time the parts bench may take once it
/// is past `PARTS_BENCH_LIMIT`. On a 96-core CI host (load 70 to 80, Nov
/// 7) it took 5.2 to 5.9 times as long as one yardstick run, the two run
/// by turns (bench 2.09 to 2.21 s, yardstick 0.37 to 0.42 s); the gate
/// takes the larger of two runs, so it is a little looser than that. At
/// 15, about two and a half times the higher ratio, as `BENCH_RATIO` is
/// for the plain bench, the 10.4 s run before `withParts` took its map by
/// reference would still fail. As for `BENCH_RATIO`, the ratio has not
/// been measured on a box with more runnable threads than cores; a ratio
/// that is off there only fails what fails today.
const PARTS_BENCH_RATIO: f64 = 15.0;

// The membrane reads autocomplete by the grammar lib/ui/check.lsc does: the
// same field names, contact names and contact hints. Its token sets are written
// as one string of names each; check.lsc's as list literals. A name added to
// one and not the other fails here.
fn lsc_list(source: &str, function: &str) -> std::collections::BTreeSet<String> {
    let start =
        source.find(&format!("fn {function}(")).unwrap_or_else(|| panic!("check.lsc has no {function}"));
    let body = &source[start..];
    let open = body.find('[').unwrap();
    let close = body.find(']').unwrap();
    body[open + 1..close]
        .split(['\n', ','])
        .map(|t| t.trim().trim_matches('"').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn js_names(source: &str, constant: &str) -> std::collections::BTreeSet<String> {
    let start = source
        .find(&format!("const {constant} = $mNames("))
        .unwrap_or_else(|| panic!("the membrane has no {constant}"));
    let body = &source[start..];
    let end = body.find(");").unwrap();
    let mut words = String::new();
    let mut inside = false;
    for c in body[..end].chars() {
        if c == '"' {
            inside = !inside;
            if !inside {
                words.push(' ');
            }
        } else if inside {
            words.push(c);
        }
    }
    words.split_whitespace().map(str::to_string).collect()
}

#[test]
fn the_membrane_reads_autocomplete_by_check_lsc_s_grammar() {
    let check = std::fs::read_to_string(root().join("lib/ui/check.lsc")).unwrap();
    let membrane = std::fs::read_to_string(root().join("compiler/lsc/carried/jsgen-runtime-dom.js")).unwrap();
    assert_eq!(
        lsc_list(&check, "autofillField"),
        js_names(&membrane, "$mAutofillFields"),
        "the field names differ"
    );
    assert_eq!(
        lsc_list(&check, "autofillContact"),
        js_names(&membrane, "$mAutofillContacts"),
        "the contact names differ"
    );
    let hints: std::collections::BTreeSet<String> =
        ["home", "work", "mobile", "fax", "pager"].iter().map(|s| s.to_string()).collect();
    assert!(
        check.contains(r#"["home", "work", "mobile", "fax", "pager"].contains(hint)"#),
        "check.lsc's contact hints moved"
    );
    assert_eq!(hints, js_names(&membrane, "$mAutofillHints"), "the contact hints differ");
    assert!(lsc_list(&check, "autofillField").len() > 40, "check.lsc's field list was not read");
}

fn lsc_eq_names(source: &str, function: &str) -> std::collections::BTreeSet<String> {
    let start =
        source.find(&format!("fn {function}(")).unwrap_or_else(|| panic!("check.lsc has no {function}"));
    let after = &source[start..];
    let body = after[1..].find("\nfn ").map_or(after, |end| &after[..end + 1]);
    let mut out = std::collections::BTreeSet::new();
    let mut rest = body;
    while let Some(pos) = rest.find("name == \"") {
        let from = pos + "name == \"".len();
        let tail = &rest[from..];
        let close = tail.find('"').unwrap();
        out.insert(tail[..close].to_string());
        rest = &tail[close + 1..];
    }
    out
}

#[test]
fn the_membrane_allows_the_same_style_properties_as_check_lsc() {
    let check = std::fs::read_to_string(root().join("lib/ui/check.lsc")).unwrap();
    let membrane = std::fs::read_to_string(root().join("compiler/lsc/carried/jsgen-runtime-dom.js")).unwrap();
    let insets = lsc_eq_names(&check, "insetProperty");
    assert_eq!(insets, js_names(&membrane, "$mInsets"), "the inset property names differ");
    let mut props = lsc_eq_names(&check, "stylePropertyOk");
    assert!(
        check.contains("if insetProperty(name): return true"),
        "stylePropertyOk no longer delegates to insetProperty"
    );
    props.extend(insets.iter().cloned());
    assert_eq!(props, js_names(&membrane, "$mStyleProps"), "the allowed style property names differ");
    assert!(props.len() > 40, "check.lsc's style property list was not read");
    assert!(props.contains("object-fit"), "object-fit missing from stylePropertyOk");
    assert!(props.contains("object-position"), "object-position missing from stylePropertyOk");

    let inline = lsc_eq_names(&check, "inlineStylePropertyOk");
    let inline_list =
        ["object-fit", "object-position", "color", "background-color", "border-color", "opacity"];
    let want_inline: std::collections::BTreeSet<String> = inline_list.iter().map(|s| s.to_string()).collect();
    assert_eq!(inline, want_inline, "inlineStylePropertyOk changed unexpectedly");
    assert!(inline.is_subset(&props), "inlineStylePropertyOk must be a subset of stylePropertyOk");
}

/// The shared style-value table (tests/dom_membrane/style-values.txt), each
/// row judged by check (check.lsc's own style rules). The dom_membrane test
/// runs the same rows through the browser membrane, so a value one engine
/// takes and the other refuses fails one of the two: the membrane's value
/// grammars cannot drift from check.lsc's on any row of the table. It calls
/// lib/ui's own functions
/// from inside the package, so it runs in a copy of lib/ui, as the
/// labelable test above does.
const STYLE_VALUES_TEST: &str = r#"
// The shared style-value parity table (tests/dom_membrane/style-values.txt),
// written in by tests/lib_ui.rs: each row judged by `check` (check.lsc's own
// style rules); the dom_membrane test judges the same rows by the membrane. A
// value one engine takes and the other refuses fails one of the two.
error struct Mismatch:
  message: str

fn expectEqual(got: str, want: str) -> null | Mismatch:
  if got != want: return Mismatch(message: f'got "${got}", want "${want}"')
  null

fn one(p: str, v: str) -> Node<int>:
  Node(tag: "div", key: null, attrs: [style(p, v)], children: [], text: "")

fn verdict(p: str, v: str) -> str:
  result = check(one(p, v), noGrants("app"))
  if result is RenderError: return "refused"
  "ok"

describe "the shared style value table":
  it "judges each row as check.lsc's grammars do":
    rows: List<List<str>> = [/*ROWS*/]
    let bad = ""
    for row in rows:
      p = row.get(0) ?: ""
      v = row.get(1) ?: ""
      want = if (row.get(2) ?: "") == "1": "ok" else: "refused"
      got = verdict(p, v)
      if got != want: now bad = bad + f'${p} "${v}": ${got}, want ${want}; '
    expectEqual(bad, "")!
"#;

#[test]
fn check_lsc_judges_style_values_as_the_shared_table_says() {
    let directory = scratch("stylevalues");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    copy_package(&root().join("lib/json"), &directory.join("json"));
    let mut rows = String::new();
    for row in style_values::read() {
        rows.push_str(&format!("\n  [\"{}\", \"{}\", \"{}\"],", row.property, row.value, u8::from(row.ok)));
    }
    std::fs::write(copy.join("stylevalues.test.lsc"), STYLE_VALUES_TEST.replace("/*ROWS*/", &rows)).unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("1 passed, 0 failed"), "{out}");
}

/// lib/ui/tests/islandonly: a page whose one component is a `ui.island`, as
/// pui2-docs-data's JsonTree "Quiet" island is. Built for node, its bundle
/// holds neither of the kids code's struct names, `Kid` and `WithKidsWay`
/// (lib/ui/part.lsc, `KidWay`), and does hold `NoKidsWay`: an island takes
/// no kids and carries none of the kids code. The checks are struct names
/// because lsc keeps those as words in a node bundle and not function or
/// method names (`kidNode`, `withKids`, `kidSwap` appear in neither form).
/// As a control, the same component placed with `ui.component(..., [])`
/// holds both names, so neither absence check is vacuous. The island also
/// runs, mounting the page. It prints both bundles' sizes.
#[test]
fn lsc_ui_an_island_carries_no_kid_code() {
    let directory = scratch("islandonly");
    let library = root().join("lib/ui");
    let manifest = include_str!("../lib/ui/tests/islandonly/package.lsc")
        .replace("path: \"../..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/ui/tests/islandonly/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    let script = directory.join("islandonly.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    let bundle = std::fs::read_to_string(&script).unwrap();
    eprintln!("islandonly bundle: {} bytes", bundle.len());
    let names: std::collections::BTreeSet<&str> =
        bundle.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).collect();
    // The kids code's struct names: the island's bundle holds none of them,
    // and the `ui.component` control below holds every one.
    let kid_code = ["Kid", "WithKidsWay"];
    for name in kid_code {
        assert!(!names.contains(name), "the island's bundle holds `{name}`");
    }
    assert!(names.contains("NoKidsWay"), "the island's bundle lacks `NoKidsWay`");
    let control = directory.join("control");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::copy(directory.join("package.lsc"), control.join("package.lsc")).unwrap();
    let placed = include_str!("../lib/ui/tests/islandonly/main.lsc")
        .replace(
            "ui.island(Toggle(label: \"Quiet\"), [ui.key(\"q\")])",
            "ui.component(Toggle(label: \"Quiet\"), [ui.key(\"q\")], [])",
        )
        .replace("ui.Quiet", "Msg");
    assert!(placed.contains("ui.component(Toggle"), "the control's placement was not rewritten");
    std::fs::write(control.join("main.lsc"), placed).unwrap();
    succeeded(invoke(&control, &["pkg", "lock", "."]));
    let controlled = control.join("control.mjs");
    succeeded(invoke(
        &control,
        &["build", "--target", "node", "--main", ".", "-o", controlled.to_str().unwrap()],
    ));
    let control_bundle = std::fs::read_to_string(&controlled).unwrap();
    eprintln!("islandonly control (ui.component) bundle: {} bytes", control_bundle.len());
    let held: std::collections::BTreeSet<&str> =
        control_bundle.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).collect();
    for name in kid_code {
        assert!(held.contains(name), "the ui.component control's bundle lacks `{name}`");
    }
    if !node_available() {
        eprintln!("skipping the island's run: `node` does not run here");
        return;
    }
    let out = succeeded(Command::new("node").arg(&script).current_dir(&directory).output().unwrap());
    assert!(out.contains("mount "), "the island did not mount: {out}");
}

/// The two explicit input-metadata phases use the enclosing render phase,
/// including html's placed-component diff path. Private helper/check/diff
/// assertions run as LightScript in a copied package; this is not browser
/// mount or typed-value carry-over evidence.
#[test]
fn lsc_ui_phased_input_metadata_uses_the_enclosing_render_phase() {
    let directory = scratch("phased");
    let copy = directory.join("ui");
    copy_package(&root().join("lib/ui"), &copy);
    copy_package(&root().join("lib/json"), &directory.join("json"));
    std::fs::write(copy.join("phased.test.lsc"), include_str!("../lib/ui/tests/phased.test.lsc.in")).unwrap();
    let out = succeeded(invoke(&directory, &["test", "ui"]));
    assert!(out.contains("14 passed, 0 failed"), "{out}");
}
