//! M6 U1, the `dom` target:
//! `lsc build --target dom` builds a page's entry on top of the `js` build,
//! the file suffixes and a manifest's `targets` select the files of each
//! target, and the checker gives a page's code `dom`.
//!
//! 1. The command line: `--target dom` with each flag and command a page
//!    has no use for is an error that says what to do instead.
//! 2. Files by target: `x.dom.lsc` builds for `dom` only, `x.js.lsc` for
//!    every JS target and `x.lsc` for every target; a root file named for
//!    another target is refused; siblings define the same `pub` functions;
//!    a manifest's `targets` bounds both the build and the files; on
//!    `dom`, only the carried lsc/page links as `lsc/page` (M6 U4).
//! 3. The page module: no exports and no declarations, none of a
//!    process's words (`exitCode`, `stderr`, `writeSync`, as for a
//!    library) and no HTML sink; outside a page it does not run `main`.
//! 4. In headless Chrome, under the host app's CSP and Trusted Types: a waiting
//!    `main.dom.lsc` and a plain one write text under their root with zero
//!    violations, as does one that names `Writer`; a page that grants no
//!    root, or a `<style>` as its root, fails loudly; and a canary page
//!    shows that the recorder sees a violation. A `main` that returns an
//!    error, one whose tasks deadlock and one that stops at a runtime
//!    error each mark the root `failed` and write one console line, which
//!    names the page's target. A missing Chrome is fetched, or
//!    fails the test (tests/support/chrome.rs).

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dom_target").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).stdin(Stdio::null()).output().unwrap()
}

/// `lsc args` in `dir` succeeds.
fn passes(dir: &Path, args: &[&str]) -> Output {
    let out = lsc(dir, args);
    assert!(
        out.status.success(),
        "lsc {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// `lsc args` in `dir` fails, and its standard error says `expected`.
fn refuses(dir: &Path, args: &[&str], expected: &str) {
    let out = lsc(dir, args);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "lsc {} passed; stderr:\n{stderr}", args.join(" "));
    assert!(stderr.contains(expected), "lsc {}: expected {expected:?} in:\n{stderr}", args.join(" "));
}

/// A page's entry whose `main` waits past one scheduler slice, as
/// tests/browser_library.rs's export does, then writes under its root.
const WAITING_PAGE: &str = "service Counter:
  let total: int in 0..1_000_000 = 0

  fn add(n: int in 0..10) -> int:
    k = total
    if k <= 999_990: now total = k + n
    total

fn main[dom, task]():
  c = Counter()
  let i = 0
  while i < 20_000:
    await c.add(1)
    now i = i + 1
  r <= c.add(0)
  dom.writeText(f'counted ${r} under the root')
";

/// A page's entry whose `main` does not wait.
const PLAIN_PAGE: &str = "fn main[dom]():\n  dom.writeText(\"a plain page\")\n";

#[test]
fn dom_flags_refuse_what_a_page_has_no_use_for() {
    let dir = scratch("flags");
    write(&dir, "main.dom.lsc", PLAIN_PAGE);
    for (args, expected) in [
        (
            &["run", "--target", "dom", "main.dom.lsc"][..],
            "`lsc run` runs a program on this machine, and `--target dom` builds a page's entry, which only a browser runs",
        ),
        (
            &["build", "--target", "dom", "--main", "main.dom.lsc"],
            "`--target dom` builds a page's entry, which runs its `main` already: drop `--main`",
        ),
        (&["build", "--target", "dom", "--tests", "main.dom.lsc"], "run the tests with `lsc test`"),
        (
            &["build", "--target", "dom", "--memory", "64_mib", "main.dom.lsc"],
            "`--memory` is a native budget: `--target dom` has none",
        ),
        // lsc says `--target dom` runs no clang; lsc2, which runs none for
        // any target, says `--opt-level` is gone (docs/upgrading, N43;
        // tests/compiler_lsc_driver.rs holds its words).
        (&["build", "--target", "dom", "--opt-level", "0", "main.dom.lsc"], "runs no clang"),
        (&["test", "--target", "dom", "."], "not `--target dom`"),
        (&["build", "--target", "page", "main.dom.lsc"], "a page's own code builds with `--target dom`"),
    ] {
        refuses(&dir, args, expected);
    }
}

#[test]
fn suffixes_select_the_files_of_a_target() {
    let dir = scratch("suffixes");
    write(&dir, "app/shared.lsc", "fn greeting() -> str:\n  \"hi\"\n");
    write(&dir, "app/view.js.lsc", "fn shout(t: str) -> str:\n  t + \"!\"\n");
    write(&dir, "app/main.dom.lsc", "fn main[dom]():\n  dom.writeText(shout(greeting() + \" page\"))\n");
    write(&dir, "app/main.native.lsc", "fn main():\n  print(greeting() + \" native\")\n");
    // Native reads `shared.lsc` and `main.native.lsc`, and neither the
    // page's file nor the JS one.
    let ran = passes(&dir, &["run", "--dev", "app"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi native\n");
    passes(&dir, &["check", "--target", "dom", "app"]);
    passes(&dir, &["build", "--target", "dom", "app", "-o", "page"]);
    let module = std::fs::read_to_string(dir.join("page.mjs")).unwrap();
    assert!(module.contains("$runMainPlain"), "{module}");
    assert!(!dir.join("page.d.mts").exists(), "a page's build writes no declarations");
    // A root file named for another target says which build takes it.
    refuses(
        &dir,
        &["build", "app/main.dom.lsc"],
        "`app/main.dom.lsc` builds for target `dom` only, and this build is for target `native`: build it with `--target dom`",
    );
    refuses(
        &dir,
        &["build", "--target", "node", "app/main.native.lsc"],
        "`app/main.native.lsc` builds for target `native` only, and this build is for target `node`",
    );
    refuses(&dir, &["check", "app/main.dom.lsc", "app/main.native.lsc"], "build for different targets");
    refuses(
        &dir,
        &["fix", "app/main.dom.lsc", "app/main.native.lsc"],
        "build for different targets: run `lsc fix` on each target's files apart",
    );
    // `lsc check` checks a file for the target its name marks.
    write(&dir, "alone.dom.lsc", PLAIN_PAGE);
    passes(&dir, &["check", "alone.dom.lsc"]);
    // `lsc fix` repairs a lone import-free file for its marked target.
    let old_page = PLAIN_PAGE.replace("\"a plain page\"", "'a plain page'");
    write(&dir, "alone.dom.lsc", &old_page);
    let pending = lsc(&dir, &["fix", "--check", "alone.dom.lsc"]);
    assert_eq!(pending.status.code(), Some(3), "{}", String::from_utf8_lossy(&pending.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("alone.dom.lsc")).unwrap(), old_page);
    let repaired = passes(&dir, &["fix", "alone.dom.lsc"]);
    assert!(!String::from_utf8_lossy(&repaired.stderr).contains("skipped"));
    assert_eq!(std::fs::read_to_string(dir.join("alone.dom.lsc")).unwrap(), PLAIN_PAGE);
    // `lsc ast` parses the repaired page too.
    let ast = passes(&dir, &["ast", "alone.dom.lsc"]);
    assert!(String::from_utf8_lossy(&ast.stdout).contains("writeText"));
    write(&dir, "page.lsc", PLAIN_PAGE);
    refuses(&dir, &["check", "page.lsc"], "target `native` has no `dom`, which `main` lists");
    passes(&dir, &["check", "--target", "dom", "page.lsc"]);
    // The default output of `x.dom.lsc` keeps the target in its name.
    passes(&dir, &["build", "--target", "dom", "alone.dom.lsc"]);
    assert!(dir.join("alone.dom.mjs").is_file());
}

#[test]
fn siblings_define_the_same_pub_functions() {
    let node = "pub fn save(text: str) -> int:\n  text.length()\n";
    let dom = "pub fn save[dom](text: str) -> int:\n  dom.writeText(text)\n  text.length()\n";
    let main = "import store\n\nfn main[dom]():\n  n = store.save(\"x\")\n  dom.writeText(f'${n}')\n";
    let dir = scratch("siblings");
    write(&dir, "app/main.dom.lsc", main);
    write(&dir, "app/main.node.lsc", "import store\n\nfn main():\n  print(store.save(\"x\"))\n");
    write(&dir, "app/store/store.node.lsc", node);
    write(&dir, "app/store/store.dom.lsc", dom);
    passes(&dir, &["check", "--target", "dom", "app"]);
    passes(&dir, &["check", "--dev", "--target", "node", "app"]);
    write(&dir, "app/store/store.dom.lsc", &dom.replace("text: str", "text: str, again: bool"));
    // The check holds for every target at once, so the node build refuses
    // it too, though it reads only `store.node.lsc`.
    for args in [&["check", "--target", "dom", "app"][..], &["check", "--dev", "--target", "node", "app"]] {
        refuses(&dir, args, "`pub fn save` differs between siblings");
    }
    // Block parameters whose results differ: the message gives each
    // signature as source writes it, the block type in parentheses
    // (compiler/lsc/targets.lsc, `sourceTypeText`), so a refusal
    // for another reason can't pass for this one.
    let block = |text: &str, result: &str| {
        text.replace("(text: str)", &format!("(text: str, body: (.Html, int) -> {result})"))
    };
    write(&dir, "app/store/store.node.lsc", &block(node, "int"));
    write(&dir, "app/store/store.dom.lsc", &block(dom, "int | null"));
    for args in [&["check", "--target", "dom", "app"][..], &["check", "--dev", "--target", "node", "app"]] {
        refuses(&dir, args, "`pub fn save` differs between siblings: ");
        refuses(&dir, args, "has `fn save(text: str, body: (.Html, int) -> int) -> int`");
        refuses(&dir, args, "has `fn save(text: str, body: (.Html, int) -> int | null) -> int`");
    }
    write(&dir, "app/store/store.node.lsc", node);
    write(&dir, "app/store/store.dom.lsc", "fn other():\n  pass\n");
    refuses(&dir, &["check", "--target", "dom", "app"], "`app/store/store.dom.lsc` has no `pub fn save`");
    write(&dir, "app/store/store.dom.lsc", dom);
    write(&dir, "app/store/store.js.lsc", node);
    refuses(
        &dir,
        &["check", "--target", "dom", "app"],
        "`app/store/store.dom.lsc` and `app/store/store.js.lsc` both build for target `dom`",
    );
}

#[test]
fn a_manifest_lists_its_targets() {
    let dir = scratch("manifest");
    let manifest = |targets: &str| {
        format!("Package(name: \"demo/page\", version: \"0.1.0\", capabilities: [dom], targets: {targets})\n")
    };
    write(&dir, "pkg/package.lsc", &manifest("[dom]"));
    write(&dir, "pkg/main.dom.lsc", PLAIN_PAGE);
    passes(&dir, &["build", "--target", "dom", "pkg", "-o", "page"]);
    refuses(
        &dir,
        &["build", "--target", "node", "pkg", "-o", "node-page"],
        "lists the targets `dom`, and this build is for target `node`: add `node` to its `targets`, or build for a target it lists",
    );
    write(&dir, "pkg/extra.node.lsc", "fn extra() -> int:\n  1\n");
    refuses(
        &dir,
        &["build", "--target", "dom", "pkg", "-o", "page"],
        "extra.node.lsc` builds for target `node` only, and pkg/package.lsc lists the targets `dom`: add `node` to its `targets`, or rename the file",
    );
    std::fs::remove_file(dir.join("pkg/extra.node.lsc")).unwrap();
    write(&dir, "pkg/extra.nodee.lsc", "fn extra() -> int:\n  1\n");
    refuses(
        &dir,
        &["build", "--target", "dom", "pkg", "-o", "page"],
        "name marks `nodee`, which is no target",
    );
    std::fs::remove_file(dir.join("pkg/extra.nodee.lsc")).unwrap();
    // A dependency that lists targets lists each one its dependents build
    // for. `lsc pkg lock` reads a package that lists only `dom` for `dom`.
    write(
        &dir,
        "app/package.lsc",
        "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [dom], targets: [dom], deps: [Dep(name: \"lib\", path: \"../lib\")])\n",
    );
    write(&dir, "app/main.dom.lsc", "import lib\n\nfn main[dom]():\n  dom.writeText(lib.greeting())\n");
    write(&dir, "lib/package.lsc", "Package(name: \"demo/lib\", version: \"0.1.0\", targets: [native])\n");
    write(&dir, "lib/lib.lsc", "pub fn greeting() -> str:\n  \"hi\"\n");
    refuses(&dir, &["pkg", "lock", "app"], "dependency `demo/lib` does not list target `dom`");
    write(
        &dir,
        "lib/package.lsc",
        "Package(name: \"demo/lib\", version: \"0.1.0\", targets: [native, dom])\n",
    );
    passes(&dir, &["pkg", "lock", "app"]);
    passes(&dir, &["build", "--target", "dom", "app", "-o", "app-page"]);
    refuses(
        &dir,
        &["build", "--target", "node", "app", "-o", "app-node"],
        "app/package.lsc lists the targets `dom`, and this build is for target `node`",
    );
    for (targets, expected) in [
        ("[dom, dom]", "the target `dom` is listed twice: list it once"),
        ("[web]", "`web` is not a target: list native, node, js, dom or script"),
        ("[]", "`targets` lists no target"),
    ] {
        write(&dir, "pkg/package.lsc", &manifest(targets));
        refuses(&dir, &["build", "--target", "dom", "pkg", "-o", "page"], expected);
    }
}

/// M6 U4: lsc/page's functions alone call the page's own operations, by
/// their linked names. On target `dom` a root's own
/// `lsc/page/`, or the `page/` of `--dep lsc=<dir>`, would take those
/// names, so it is refused; on another target it is a module as before.
#[test]
fn only_the_carried_lsc_page_is_lsc_page_on_dom() {
    let refusal = "would link as `lsc/page`, and on target `dom` that is the package lsc carries";
    let module = "pub fn hello() -> str:\n  \"hi\"\n";
    let dir = scratch("own-lsc-page");
    write(&dir, "lsc/page/page.lsc", module);
    write(&dir, "main.dom.lsc", "import lsc/page\n\nfn main[dom]():\n  dom.writeText(page.hello())\n");
    write(&dir, "main.lsc", "import lsc/page\n\nfn main[log]():\n  log(page.hello())\n");
    refuses(&dir, &["check", "--target", "dom", "main.dom.lsc"], &format!("`lsc/page/page.lsc` {refusal}"));
    passes(&dir, &["check", "main.lsc"]);
    let dir = scratch("dep-lsc-page");
    write(&dir, "mine/page/page.lsc", module);
    write(&dir, "main.dom.lsc", "import lsc/page\n\nfn main[dom]():\n  dom.writeText(page.hello())\n");
    write(&dir, "main.lsc", "import lsc/page\n\nfn main[log]():\n  log(page.hello())\n");
    refuses(
        &dir,
        &["check", "--target", "dom", "--dep", "lsc=mine", "main.dom.lsc"],
        &format!("`mine/page/page.lsc` {refusal}"),
    );
    passes(&dir, &["check", "--dep", "lsc=mine", "main.lsc"]);
}

#[test]
fn a_page_s_own_rules_name_the_fix() {
    let dir = scratch("rules");
    write(&dir, "exports.dom.lsc", &format!("pub fn helper() -> int:\n  1\n\n{PLAIN_PAGE}"));
    refuses(
        &dir,
        &["build", "--target", "dom", "exports.dom.lsc"],
        "`--target dom` builds a page's entry, which has no exports, and `pub fn helper` is one: remove `pub`, or build a library for any JS host with `--target js`",
    );
    refuses(&dir, &["check", "exports.dom.lsc"], "and `pub fn helper` is one");
    write(&dir, "sockets.dom.lsc", "fn main[dom, listen]():\n  pass\n");
    refuses(&dir, &["check", "sockets.dom.lsc"], "target `dom` has no `listen`, which `main` lists");
    write(&dir, "files.dom.lsc", "fn main[dom]():\n  x = fs.readText(\"a\")\n");
    refuses(&dir, &["check", "files.dom.lsc"], "target `dom` has no `fs`, which `fs.readText` needs");
    write(&dir, "view.js.lsc", "fn show[dom](t: str):\n  dom.writeText(t)\n");
    write(&dir, "main.dom.lsc", "fn main[dom]():\n  show(\"x\")\n");
    refuses(
        &dir,
        &["check", "--target", "dom", "main.dom.lsc", "view.js.lsc"],
        "error: `view.js.lsc` builds for every JS target, and target `js` has no `dom`, which `show` lists: rename the file `view.dom.lsc`",
    );
    // A library for any JS host, and a node build, have no `dom`.
    write(&dir, "shared.lsc", "pub fn show[dom](t: str):\n  dom.writeText(t)\n");
    refuses(
        &dir,
        &["build", "--target", "js", "shared.lsc", "-o", "shared"],
        "target `js` has no `dom`, which `show` lists",
    );
    refuses(
        &dir,
        &["build", "--target", "node", "shared.lsc", "-o", "shared"],
        "target `node` has no `dom`, which `show` lists",
    );
    // A page's runtime is the library's, which builds no `ProcessOutput`.
    write(
        &dir,
        "output.dom.lsc",
        "fn main[dom]():\n  o = ProcessOutput(status: 0, stdout: \"o\".bytes(), stderr: \"e\".bytes())\n  dom.writeText(f'${o.status}')\n",
    );
    refuses(
        &dir,
        &["build", "--target", "dom", "output.dom.lsc"],
        "`ProcessOutput(...)` on a page (`--target dom`)",
    );
}

/// Each text that a page's module must not hold: a process's words, as
/// for a library build, and the HTML and code sinks the stub membrane
/// never calls.
const BANNED: [&str; 13] = [
    "exitCode",
    "stderr",
    "writeSync",
    "innerHTML",
    "outerHTML",
    "insertAdjacentHTML",
    "setHTMLUnsafe",
    "createContextualFragment",
    "document.write",
    "srcdoc",
    "eval(",
    "new Function",
    "from \"node:",
];

#[test]
fn a_page_module_has_no_exports_and_no_process() {
    let dir = scratch("module");
    write(&dir, "main.dom.lsc", WAITING_PAGE);
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc"]);
    let module = std::fs::read_to_string(dir.join("main.dom.mjs")).unwrap();
    // The capability name `log.stderr` is in the library runtime a page
    // starts with (`caps`, docs/j1-js-backend.md "Capabilities across a
    // library export"), as tests/node_packages.rs allows; any other
    // `stderr` would be the process's.
    let unnamed = module.replace("log.stderr", "log.<err>");
    for banned in BANNED {
        assert!(!unnamed.contains(banned), "the page's module holds {banned:?}");
    }
    assert!(!module.lines().any(|line| line.starts_with("export ")), "the page's module exports");
    assert!(module.contains("$runMain("), "the page runs `main`");
    assert!(!dir.join("main.dom.d.mts").exists());
    // Outside a page the module does not run `main`: it says why, once.
    if ci::node_available() {
        let run = Command::new("node").arg("main.dom.mjs").current_dir(&dir).output().unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success(), "{stderr}");
        assert_eq!(
            stderr,
            "lsc: this module is a page's entry (`--target dom`): load it in a page, from a <script type=\"module\">\n"
        );
        assert!(run.stdout.is_empty());
    }
}

/// The host app's Content Security Policy (M1), with nonce `NONCE`.
const NONCE: &str = "m6u1n0nce";
const CSP: &str = "default-src 'none'; script-src 'nonce-m6u1n0nce'; style-src 'self' 'nonce-m6u1n0nce'; require-trusted-types-for 'script'; trusted-types 'none'";

/// A page under `CSP` that records each violation, in `#violations`, and
/// each `console.error` line, in `#console`, before anything else runs,
/// then loads `@MODULE@` with `@ROOT@` (the script's `data-lsc-root`
/// attribute, or nothing) and runs `@CANARY@`.
const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta http-equiv="Content-Security-Policy" content="@CSP@">
<title>m6 u1</title>
<style id="sheet" nonce="@NONCE@"></style>
</head>
<body>
<pre id="violations"></pre>
<pre id="console"></pre>
<div id="app">the server's text</div>
<script nonce="@NONCE@">
document.addEventListener("securitypolicyviolation", (e) => {
  document.getElementById("violations").textContent += "violation " + e.effectiveDirective + "\n";
});
console.error = (...parts) => {
  document.getElementById("console").textContent += parts.join(" ") + "\n";
};
</script>
@CANARY@
<script type="module" nonce="@NONCE@" src="@MODULE@" @ROOT@></script>
</body>
</html>
"#;

/// A canary that breaks the policy twice: an inline script with no nonce,
/// and markup through `innerHTML` under Trusted Types.
const CANARY: &str = r#"<script>document.title = "ran";</script>
<script nonce="@NONCE@">
try { document.getElementById("app").innerHTML = "<b>markup</b>"; } catch (e) {}
</script>"#;

fn page(module: &str, root: &str, canary: bool) -> String {
    PAGE.replace("@CANARY@", if canary { CANARY } else { "" })
        .replace("@CSP@", CSP)
        .replace("@NONCE@", NONCE)
        .replace("@MODULE@", module)
        .replace("@ROOT@", root)
}

/// The text of the element whose start tag begins `start` in Chrome's
/// dumped DOM, and its start tag.
fn element<'a>(dom: &'a str, start: &str) -> (&'a str, &'a str) {
    let at = dom.find(start).unwrap_or_else(|| panic!("no {start:?} in the dumped DOM:\n{dom}"));
    let tag_end = at + dom[at..].find('>').unwrap();
    let close = tag_end + dom[tag_end..].find("</").unwrap();
    (&dom[at..=tag_end], &dom[tag_end + 1..close])
}

#[test]
fn a_page_writes_text_under_its_root_under_notes_csp() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom target's browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    write(&dir, "main.dom.lsc", WAITING_PAGE);
    write(&dir, "plain.dom.lsc", PLAIN_PAGE);
    // A page that names `Writer` links the Writer module, and has none to
    // flush at the end of `main`.
    write(&dir, "writer.dom.lsc", &format!("fn keep(w: Writer) -> null:\n  null\n\n{PLAIN_PAGE}"));
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc"]);
    passes(&dir, &["build", "--target", "dom", "plain.dom.lsc"]);
    passes(&dir, &["build", "--target", "dom", "writer.dom.lsc"]);
    let run = |name: &str, html: String| {
        write(&dir, name, &html);
        let out = chrome::run_page(&chrome, &dir, name);
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            dom.contains("</html>"),
            "Chrome ({:?}) dumped no DOM:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        dom
    };
    // The waiting `main` runs past one slice, through the page's
    // `MessageChannel`, and writes one text node under its root.
    let dom = run("page.html", page("main.dom.mjs", r#"data-lsc-root="app""#, false));
    let (tag, text) = element(&dom, "<div id=\"app\"");
    assert_eq!(text, "counted 20000 under the root", "{dom}");
    assert!(tag.contains(r#"data-lsc-host="ended""#), "{tag}");
    assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{dom}");
    let dom = run("plain.html", page("plain.dom.mjs", r#"data-lsc-root="app""#, false));
    let (tag, text) = element(&dom, "<div id=\"app\"");
    assert_eq!(text, "a plain page", "{dom}");
    assert!(tag.contains(r#"data-lsc-host="ended""#), "{tag}");
    assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{dom}");
    // A page that grants no root: `main` does not run, and the script says
    // so; the root keeps the server's text.
    let dom = run("no-root.html", page("plain.dom.mjs", "", false));
    assert_eq!(element(&dom, "<div id=\"app\"").1, "the server's text", "{dom}");
    let (script, _) = element(&dom, "<script type=\"module\"");
    assert!(script.contains(r#"data-lsc-host="failed""#), "{script}");
    assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{dom}");
    // A `<style>` is no root: its text would be the page's style.
    let dom = run("style-root.html", page("plain.dom.mjs", r#"data-lsc-root="sheet""#, false));
    assert_eq!(element(&dom, "<style id=\"sheet\"").1, "", "{dom}");
    let (script, _) = element(&dom, "<script type=\"module\"");
    assert!(script.contains(r#"data-lsc-host="failed""#), "{script}");
    assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{dom}");
    let dom = run("writer.html", page("writer.dom.mjs", r#"data-lsc-root="app""#, false));
    let (tag, text) = element(&dom, "<div id=\"app\"");
    assert_eq!(text, "a plain page", "{dom}");
    assert!(tag.contains(r#"data-lsc-host="ended""#), "{tag}");
    // The recorder sees what the policy refuses.
    let dom = run("canary.html", page("plain.dom.mjs", r#"data-lsc-root="app""#, true));
    let violations = element(&dom, "<pre id=\"violations\"").1;
    assert!(violations.contains("violation require-trusted-types-for"), "{dom}");
    assert!(violations.contains("violation script-src"), "{dom}");
}

/// A page whose list grows past index 3, one append at a time.
const APPEND_PAGE: &str = "fn main[dom]():
  mut xs: List<int> = []
  for x in [0, 1, 2, 3, 4, 5]:
    now xs.push(x)
  dom.writeText(\"appended \" + xs.length().text())
";

/// Run before the page's module: a numeric key on each prototype an
/// append walks, the index setter one the runtime must never call.
const PLANT_BEFORE: &str = r#"<script nonce="@NONCE@">
Object.defineProperty(Array.prototype, "3", { set() { document.title = "the setter ran"; }, configurable: true });
Object.defineProperty(Object.prototype, "4294967295", { value: 0, configurable: true });
</script>
"#;

/// Run after the page's module, which module scripts do in document order.
const TRY_AFTER: &str = r#"<script type="module" nonce="@NONCE@">
const out = document.getElementById("late");
const tries = [
  ["a new key on Array.prototype", () => { Array.prototype.late = 1; }],
  ["a new key on Object.prototype", () => { Object.prototype.late = 1; }],
  ["Array.prototype.includes replaced", () => { const was = Array.prototype.includes; Array.prototype.includes = function () { return false; }; Array.prototype.includes = was; }],
];
for (let i = 0; i < tries.length; i++) {
  try { tries[i][1](); out.textContent += tries[i][0] + ": installed\n"; }
  catch (e) { out.textContent += tries[i][0] + ": refused, " + e.constructor.name + "\n"; }
}
</script>
"#;

/// A page locks the two prototypes a list append walks: a script after its module cannot add a key to either, and
/// can still replace a method. A numeric key planted before the module
/// leaves the lock untrusted, so every append keeps its checks and the
/// planted setter never runs.
#[test]
fn a_page_locks_what_an_append_walks_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom target's browser test is skipped");
        return;
    };
    let dir = scratch("append-lock");
    write(&dir, "append.dom.lsc", APPEND_PAGE);
    passes(&dir, &["build", "--target", "dom", "append.dom.lsc"]);
    let module =
        r#"<script type="module" nonce="@NONCE@" src="append.dom.mjs" data-lsc-root="app"></script>"#
            .replace("@NONCE@", NONCE);
    let after = TRY_AFTER.replace("@NONCE@", NONCE);
    for (name, before) in [("clean", ""), ("planted", PLANT_BEFORE)] {
        let before = before.replace("@NONCE@", NONCE);
        let html = page("append.dom.mjs", r#"data-lsc-root="app""#, false)
            .replace("<div id=\"app\">", "<pre id=\"late\"></pre>\n<div id=\"app\">")
            .replace(&module, &format!("{before}{module}\n{after}"));
        assert!(html.contains("id=\"late\"") && html.contains("tries[i]"), "{html}");
        let file = format!("{name}.html");
        write(&dir, &file, &html);
        let out = chrome::run_page(&chrome, &dir, &file);
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(dom.contains("</html>"), "{name}: Chrome dumped no DOM:\n{stderr}");
        assert_eq!(element(&dom, "<div id=\"app\"").1, "appended 6", "{name}: {dom}");
        assert_eq!(element(&dom, "<title").1, "m6 u1", "{name}: the planted setter ran: {dom}");
        assert_eq!(
            element(&dom, "<pre id=\"late\"").1,
            "a new key on Array.prototype: refused, TypeError\n\
             a new key on Object.prototype: refused, TypeError\n\
             Array.prototype.includes replaced: installed\n",
            "{name}: {dom}"
        );
        assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{name}: {dom}");
    }
}

/// A page whose `main` returns an error.
const ERROR_PAGE: &str = "error struct Oops:
  message: str

fn main[dom]() -> null | Oops:
  dom.writeText(\"before\")
  return Oops(message: \"it went wrong\")
";

/// A page whose tasks deadlock: `main` waits on a channel nothing sends on
/// (tests/golden_node.rs, `CHANNEL_DEADLOCK_SOURCE`).
const DEADLOCK_PAGE: &str = "service Idle:
  fn get() -> int:
    1

fn main[dom, task]():
  idle = Idle()
  one <= idle.get()
  ch = Channel<int>(capacity: 1)
  dom.writeText(\"before\")
  value <= ch.receive()
  dom.writeText(f'${value ?: one}')
";

/// A page that stops at a runtime error: a String past the longest
/// (tests/friction_small.rs), its count from a service so that no
/// constant folds it.
const STOPPED_PAGE: &str = "service Zero:
  fn get() -> int in 0..1:
    0

fn main[dom, task]():
  zero = Zero()
  n <= zero.get()
  dom.writeText(\"before\")
  dom.writeText(\"ab\".repeat(1073741824 + n).length().text())
";

/// The same stop in a `main` that does not wait, which runs outside the
/// scheduler.
const PLAIN_STOPPED_PAGE: &str = "fn zero() -> int in 0..1:
  0

fn main[dom]():
  dom.writeText(\"before\")
  dom.writeText(\"ab\".repeat(1073741824 + zero()).length().text())
";

/// Each way `main` fails marks the root `failed`, keeps what the
/// root last held and writes one console line, which says what failed;
/// the runtime's own stop names the page's target, not node's.
#[test]
fn a_page_that_fails_marks_its_root_and_writes_one_line() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("no Chrome or Chromium found: the dom target's failure test is skipped");
        return;
    };
    let dir = scratch("chrome-failures");
    for (name, source, line) in [
        ("error", ERROR_PAGE, "Oops: it went wrong"),
        ("deadlock", DEADLOCK_PAGE, "lsc: main: deadlock: every task is waiting"),
        (
            "stopped",
            STOPPED_PAGE,
            "lsc: main: runtime error on the dom target: String.repeat: the result would be longer than 2147483647 bytes",
        ),
        (
            "plain_stopped",
            PLAIN_STOPPED_PAGE,
            "lsc: main: runtime error on the dom target: String.repeat: the result would be longer than 2147483647 bytes",
        ),
    ] {
        write(&dir, &format!("{name}.dom.lsc"), source);
        passes(&dir, &["build", "--target", "dom", &format!("{name}.dom.lsc")]);
        let html = format!("{name}.html");
        write(&dir, &html, &page(&format!("{name}.dom.mjs"), r#"data-lsc-root="app""#, false));
        let out = chrome::run_page(&chrome, &dir, &html);
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            dom.contains("</html>"),
            "{name}: Chrome ({:?}) dumped no DOM:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let (tag, text) = element(&dom, "<div id=\"app\"");
        assert!(tag.contains(r#"data-lsc-host="failed""#), "{name}: {tag}");
        assert_eq!(text, "before", "{name}: {dom}");
        assert_eq!(element(&dom, "<pre id=\"console\"").1, format!("{line}\n"), "{name}: {dom}");
        assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{name}: {dom}");
    }
}

/// `cpu` is a page's too: `cpu.noYield:` is a plain block on every
/// JS target, so a page that lists it checks and builds, while `keychain`
/// sends the code that needs it to a `.native.lsc` file, and `arch` to
/// `--target aarch64-none`.
#[test]
fn a_page_may_list_cpu() {
    let dir = scratch("cpu");
    write(&dir, "main.dom.lsc", "fn main[dom, cpu]():\n  cpu.noYield:\n    dom.writeText(\"hi\")\n");
    passes(&dir, &["check", "main.dom.lsc"]);
    passes(&dir, &["build", "--target", "dom", "main.dom.lsc"]);
    write(&dir, "secret.dom.lsc", "fn main[dom, keychain]():\n  dom.writeText(\"hi\")\n");
    refuses(
        &dir,
        &["check", "secret.dom.lsc"],
        "target `dom` has no `keychain`, which `main` lists: a page has none, and nor does node; put the code that needs `keychain` in a `.native.lsc` file, and build it for native",
    );
    write(&dir, "board.dom.lsc", "fn main[dom, arch]():\n  dom.writeText(\"hi\")\n");
    refuses(
        &dir,
        &["check", "board.dom.lsc"],
        "target `dom` has no `arch`, which `main` lists: a page has none, and nor does node; build the code that needs `arch` with `--target aarch64-none`",
    );
}

/// The refusal of `dom` on another target names the file that holds
/// the code, in a folder's second file too, and a `.node.lsc` file's page
/// is `.dom.lsc`.
#[test]
fn a_refusal_of_dom_names_the_file_that_holds_it() {
    let dir = scratch("names");
    write(&dir, "app/main.lsc", "fn main():\n  show(\"x\")\n");
    write(&dir, "app/view.lsc", "fn show[dom](t: str):\n  dom.writeText(t)\n");
    refuses(
        &dir,
        &["check", "app"],
        "target `native` has no `dom`, which `show` lists: name the file `view.dom.lsc`, or build with `--target dom`",
    );
    write(&dir, "tool.node.lsc", "fn main():\n  dom.writeText(\"x\")\n");
    refuses(
        &dir,
        &["check", "tool.node.lsc"],
        "target `node` has no `dom`, which `dom.writeText` needs: name the file `tool.dom.lsc`, or build with `--target dom`",
    );
}

/// Unit U3: a page passes optional capabilities
/// as node does. `main` lists `storage?` and holds it (a page takes no
/// grants), so `keep` keeps a value; `keep[]` passes none, and takes its
/// absent path.
const OPTIONAL_PAGE: &str = "fn keep[storage?](value: str) -> str:
  _ <= storage?.set(\"k\", value)
  got <= storage?.get(\"k\")
  if got is str: return \"kept \" + got
  if got is IoError: return \"refused\"
  \"absent\"

fn main[dom, storage?]():
  a <= keep(\"a\")
  b <= keep[](\"b\")
  dom.writeText(a + \" | \" + b)
";

/// `CSP` with `connect-src 'self'` for pages served over loopback HTTP
/// whose test driver polls `/pause` while IndexedDB answers on the real clock.
const CSP_HTTP: &str = "default-src 'none'; script-src 'nonce-m6u1n0nce'; style-src 'self' 'nonce-m6u1n0nce'; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

/// Keeps headless Chrome's `--virtual-time-budget` from dumping the DOM
/// while `main` awaits async IndexedDB work on the real clock: each round
/// holds a `/pause` fetch (20 ms) open, reads its full reply, then yields
/// one timer turn with no load pending so Chrome delivers IndexedDB answers
/// (tests/dom_offline/driver.js, `pause`).
const WAIT_FOR_HOST: &str = r#"<script nonce="@NONCE@">
(async () => {
  const app = document.getElementById("app");
  const mod = document.querySelector('script[type="module"]');
  for (let i = 0; i < 400; i++) {
    const state = app.getAttribute("data-lsc-host");
    if (state === "ended" || state === "failed") break;
    if (mod !== null && mod.getAttribute("data-lsc-host") === "failed") break;
    try {
      const reply = await fetch("/pause", { cache: "no-store" });
      await reply.arrayBuffer();
    } catch (e) {
      break;
    }
    await new Promise((r) => setTimeout(r, 0));
  }
})();
</script>"#;

/// The page above in Chrome, as built and with each of `keep`'s checks
/// forced true in its module: then `keep[]`'s operations run on an absent
/// `storage`'s value, null, which the page's runtime refuses with an
/// `IoError` and reaches no key (js_optional.lsc).
#[test]
fn a_page_passes_optional_capabilities_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the dom target's browser test is skipped");
        return;
    };
    let dir = scratch("optional");
    write(&dir, "opt.dom.lsc", OPTIONAL_PAGE);
    passes(&dir, &["build", "--target", "dom", "opt.dom.lsc"]);
    let module = std::fs::read_to_string(dir.join("opt.dom.mjs")).unwrap();
    // js_optional.lsc's `jsCapabilityTest`, once for each `?.` in `keep`.
    assert_eq!(module.matches("(($mask & 1) === 1)").count(), 2, "one check for each `storage?.`");
    let forced = module.replace("(($mask & ", "((-1 & ");
    let grants = r#"data-lsc-root="app" data-lsc-storage="t""#;
    let wait = WAIT_FOR_HOST.replace("@NONCE@", NONCE);
    let http_page = |src: &str| {
        let html =
            page(src, grants, false).replace(CSP, CSP_HTTP).replace("</body>", &format!("{wait}\n</body>"));
        assert!(html.contains(r#"fetch("/pause""#), "{html}");
        dom_server::Answer { content_type: "text/html; charset=utf-8", body: html.into_bytes() }
    };
    let js = "text/javascript; charset=utf-8";
    let mut routes = std::collections::HashMap::new();
    routes.insert("/opt.dom.mjs".into(), dom_server::Answer { content_type: js, body: module.into_bytes() });
    routes
        .insert("/forced.dom.mjs".into(), dom_server::Answer { content_type: js, body: forced.into_bytes() });
    routes.insert("/opt.html".into(), http_page("/opt.dom.mjs"));
    routes.insert("/forced.html".into(), http_page("/forced.dom.mjs"));
    let port = dom_server::serve(routes, CSP_HTTP, Some(std::time::Duration::from_millis(20)));
    for (name, path, want) in
        [("opt.html", "/opt.html", "kept a | absent"), ("forced.html", "/forced.html", "kept a | refused")]
    {
        let url = format!("http://127.0.0.1:{port}{path}");
        let out = chrome::run_url(&chrome, &dir, &url);
        let dom = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            dom.contains("</html>"),
            "{name}: Chrome dumped no DOM:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let (tag, text) = element(&dom, "<div id=\"app\"");
        assert_eq!(text, want, "{name}: {dom}");
        assert!(tag.contains(r#"data-lsc-host="ended""#), "{name}: {tag}");
        assert_eq!(element(&dom, "<pre id=\"violations\"").1, "", "{name}: {dom}");
        assert_eq!(element(&dom, "<pre id=\"console\"").1, "", "{name}: {dom}");
    }
}
