//! `globalThis.__lscIdle()` on the `dom` target: a page-visible idle hook
//! installed in standard `--target dom` builds that resolves at the first
//! point where LightScript's task queue is empty, no slice is scheduled or
//! running, and pending DOM writes and `$flush` have settled.
//!
//! 1. Non-DOM / Node safety: `--target node` and `--target js` libraries
//!    never define `globalThis.__lscIdle`; loading a `--target dom` module
//!    under Node fails cleanly without installing `globalThis.__lscIdle`.
//! 2. In headless Chrome under CSP and Trusted Types (loopback HTTP,
//!    driven over CDP via tests/support/cdp.rs):
//!    - already idle on both a plain `main` (`$runMainPlain`) and a
//!      waiting `lsc/page` app (`$runMain`), with non-enumerable
//!      `globalThis.__lscIdle` returning a `Promise` resolving to `undefined`;
//!    - single-slice click + DOM write;
//!    - multi-slice click (both inline yields and a spawned task posting
//!      back to the loop's inbox) with a phase-1 DOM write in slice 1 and
//!      the final phase-2 DOM write in slice 3+: `__lscIdle()` must NOT
//!      resolve after slice 1 and must resolve only once phase 2 is in
//!      the DOM;
//!    - multiple concurrent waiters + re-entrant click and `__lscIdle()`
//!      scheduled from the first waiter's `.then` callback;
//!    - timer exclusion: a 60-second `clock.sleepMs(60_000)` background
//!      task does not block `__lscIdle()`;
//!    - multiple islands on one page: waits for every mounted island, and
//!      unmounting one busy island while another is still busy lets the
//!      pending waiter finish once the remaining island settles, and a
//!      subsequent call with zero islands resolves promptly.
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs).

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/dom_server.rs"]
mod dom_server;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cdp::Cdp;
use dom_server::Answer;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CSP: &str = "default-src 'none'; script-src 'nonce-idl3h00k'; style-src 'self' 'nonce-idl3h00k'; img-src blob: data:; connect-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'";

const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>dom idle</title>
</head>
<body>
<script nonce="idl3h00k">
globalThis.lscConsole = [];
document.addEventListener("securitypolicyviolation", (e) => {
  globalThis.lscConsole.push("violation " + e.effectiveDirective);
});
const lscError = console.error;
console.error = (...a) => {
  globalThis.lscConsole.push(a.join(" "));
  lscError.apply(console, a);
};
</script>
@BODY@
</body>
</html>
"#;

const PLAIN_SOURCE: &str = r#"fn main[dom]():
  dom.writeText("plain ready")
"#;

const APP_SOURCE: &str = r#"import lsc/ui
import lsc/page

struct One:
  at: int

struct Multi:
  at: int

struct TaskMulti:
  at: int

struct TaskDone:
  at: int

struct Sleep:
  at: int

type Msg = One | Multi | TaskMulti | TaskDone | Sleep

struct Model:
  count: int
  status: str

fn view(m: Model) -> ui.Node<Msg>:
  one: Msg = One(at: 0)
  multi: Msg = Multi(at: 0)
  tmulti: Msg = TaskMulti(at: 0)
  sleep: Msg = Sleep(at: 0)
  kids: List<ui.Node<Msg>> = [
    ui.p(m.status, id: "status")
    ui.button("one", id: "one", on_click: one)
    ui.button("multi", id: "multi", on_click: multi)
    ui.button("taskmulti", id: "taskmulti", on_click: tmulti)
    ui.button("sleep", id: "sleep", on_click: sleep)
  ]
  ui.div():
    for child in kids:
      .add(child)

fn yieldMany[clock](inbox: Channel<ui.Item<Msg>>):
  let i = 0
  while i < 2_500:
    await clock.sleepMs(0)
    now i = i.add(1, saturate)
  done: Msg = TaskDone(at: 0)
  _ <= inbox.send(ui.got(done))

fn sleeper[clock]():
  await clock.sleepMs(60_000)

fn main[dom, task, log, clock]():
  s: page.Screen<Msg> = page.screen(64)
  let mut shown: page.Shown<Msg> = page.empty()
  let m = Model(count: 0, status: "ready")
  tasks.all:
    task page.listen(s)
    while true:
      now shown = page.render(s, shown, view(m))
      if (refused := shown.error): log.error(refused.message)
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Request: continue
      if e is ui.Stop: continue
      if e is ui.Broken:
        log.error(e.why)
        continue
      msg = e.msg
      if msg:
        | is One:
          c = m.count.add(1, saturate)
          now m = Model(count: c, status: f'one ${c}')
        | is Multi:
          now m = Model(...m, status: "phase1")
          now shown = page.render(s, shown, view(m))
          if (refused := shown.error): log.error(refused.message)
          let i = 0
          while i < 2_500:
            await clock.sleepMs(0)
            now i = i.add(1, saturate)
          now m = Model(...m, status: "phase2")
        | is TaskMulti:
          now m = Model(...m, status: "task1")
          task yieldMany(s.inbox)
        | is TaskDone:
          now m = Model(...m, status: "task2")
        | is Sleep:
          task sleeper()
          now m = Model(...m, status: "sleeping")
"#;

const ISLAND_ALPHA: &str = r#"import lsc/ui
import lsc/page

struct Work:
  at: int

type Msg = Work

struct Model:
  status: str

fn view(m: Model) -> ui.Node<Msg>:
  work: Msg = Work(at: 0)
  kids: List<ui.Node<Msg>> = [
    ui.p(m.status, id: "alpha-status")
    ui.button("go", id: "alpha-go", on_click: work)
  ]
  ui.div():
    for child in kids:
      .add(child)

fn main[dom, task, log, clock]():
  s: page.Screen<Msg> = page.screen(64)
  let mut shown: page.Shown<Msg> = page.empty()
  let m = Model(status: "alpha-ready")
  tasks.all:
    task page.listen(s)
    while true:
      now shown = page.render(s, shown, view(m))
      if (refused := shown.error): log.error(refused.message)
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Request: continue
      if e is ui.Stop: continue
      if e is ui.Broken:
        log.error(e.why)
        continue
      msg = e.msg
      if msg is Work:
        now m = Model(status: "alpha-phase1")
        now shown = page.render(s, shown, view(m))
        if (refused := shown.error): log.error(refused.message)
        let i = 0
        while i < 2_500:
          await clock.sleepMs(0)
          now i = i.add(1, saturate)
        now m = Model(status: "alpha-phase2")
"#;

const ISLAND_BETA: &str = r#"import lsc/ui
import lsc/page

struct Work:
  at: int

type Msg = Work

struct Model:
  status: str

fn view(m: Model) -> ui.Node<Msg>:
  work: Msg = Work(at: 0)
  kids: List<ui.Node<Msg>> = [
    ui.p(m.status, id: "beta-status")
    ui.button("go", id: "beta-go", on_click: work)
  ]
  ui.div():
    for child in kids:
      .add(child)

fn main[dom, task, log, clock]():
  s: page.Screen<Msg> = page.screen(64)
  let mut shown: page.Shown<Msg> = page.empty()
  let m = Model(status: "beta-ready")
  tasks.all:
    task page.listen(s)
    while true:
      now shown = page.render(s, shown, view(m))
      if (refused := shown.error): log.error(refused.message)
      e <= page.next(s, mut shown)
      if e is null: break
      if e is ui.Request: continue
      if e is ui.Stop: continue
      if e is ui.Broken:
        log.error(e.why)
        continue
      msg = e.msg
      if msg is Work:
        now m = Model(status: "beta-phase1")
        now shown = page.render(s, shown, view(m))
        if (refused := shown.error): log.error(refused.message)
        let i = 0
        while i < 2_500:
          await clock.sleepMs(0)
          now i = i.add(1, saturate)
        now m = Model(status: "beta-phase2")
"#;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dom_idle")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build(dir: &Path, target: &str, name: &str, source: &str) -> Vec<u8> {
    let ext = match target {
        "dom" => "dom.lsc",
        _ => "lsc",
    };
    let file = format!("{name}.{ext}");
    let out = format!("{name}.{target}.mjs");
    std::fs::write(dir.join(&file), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(["build", "--target", target, "-o", &out, &file])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{file} (--target {target}) did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::read(dir.join(out)).unwrap()
}

fn html_page(body: &str) -> Answer {
    Answer { content_type: "text/html; charset=utf-8", body: PAGE.replace("@BODY@", body).into_bytes() }
}

fn run_chrome(chrome: &Path, dir: &Path, base: &str) -> Result<HashMap<String, String>, String> {
    let deadline = Instant::now() + Duration::from_secs(120);
    Cdp::run(chrome, dir, deadline, |cdp| drive(cdp, base))
}

fn drive(cdp: &mut Cdp, base: &str) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();

    // 1. Plain `main` (`$runMainPlain`): already idle, non-enumerable hook.
    let s = cdp.open(&format!("{base}/plain"))?;
    let plain = cdp.evaluate(
        &s,
        r#"(async () => {
          const root = document.getElementById("app");
          for (let i = 0; i < 500 && root.getAttribute("data-lsc-host") !== "ended"; i++) {
            await new Promise((r) => setTimeout(r, 10));
          }
          const desc = Object.getOwnPropertyDescriptor(globalThis, "__lscIdle");
          const fnType = typeof globalThis.__lscIdle;
          if (fnType !== "function") return "missing:" + fnType;
          const p = globalThis.__lscIdle();
          const isPromise = p instanceof Promise;
          const val = await p;
          return [
            "host=" + root.getAttribute("data-lsc-host"),
            "text=" + root.textContent,
            "enum=" + (desc ? desc.enumerable : "none"),
            "promise=" + isPromise,
            "val=" + String(val),
            "console=" + globalThis.lscConsole.length
          ].join("|");
        })()"#,
    )?;
    out.insert("plain".into(), plain);

    // 2. Waiting `lsc/page` app: already idle, single slice, inline multi-slice,
    //    spawned-task multi-slice, concurrent waiters + re-entrant work, and 60s timer exclusion.
    let s = cdp.open(&format!("{base}/app"))?;
    let app = cdp.evaluate(
        &s,
        r#"(async () => {
          const el = (id) => document.getElementById("lsc-app-" + id);
          for (let i = 0; i < 500 && !el("status"); i++) {
            await new Promise((r) => setTimeout(r, 10));
          }
          if (typeof globalThis.__lscIdle !== "function") return "missing:" + typeof globalThis.__lscIdle;

          // 2a. Already idle on waiting app.
          await globalThis.__lscIdle();
          const initial = el("status").textContent;

          // 2b. Single-slice click + DOM write.
          el("one").click();
          await globalThis.__lscIdle();
          const afterOne = el("status").textContent;

          // 2c. Inline multi-slice click: phase1 renders in slice 1, phase2 in slice 3+.
          //     Track mutations before __lscIdle resolves to prove phase1 happened first
          //     and __lscIdle did NOT resolve at phase1.
          const seenInline = [];
          const statusEl = el("status");
          const mo1 = new MutationObserver(() => {
            seenInline.push(statusEl.textContent);
          });
          mo1.observe(statusEl, { childList: true, characterData: true, subtree: true });
          el("multi").click();
          await globalThis.__lscIdle();
          mo1.disconnect();
          const afterMulti = statusEl.textContent;

          // 2d. Spawned-task multi-slice click: loop renders task1 and parks in slice 1,
          //     background task yields 2,500 times across slices then sends TaskDone -> task2.
          const seenTask = [];
          const mo2 = new MutationObserver(() => {
            seenTask.push(statusEl.textContent);
          });
          mo2.observe(statusEl, { childList: true, characterData: true, subtree: true });
          el("taskmulti").click();
          await globalThis.__lscIdle();
          mo2.disconnect();
          const afterTask = statusEl.textContent;

          // 2e. Multiple concurrent waiters + re-entrant click & __lscIdle from p1.then.
          const order = [];
          let statusAtP1 = "";
          let statusAtP2 = "";
          let statusAtP3 = "";
          let p3 = null;
          el("multi").click();
          const p1 = globalThis.__lscIdle().then(() => {
            statusAtP1 = statusEl.textContent;
            order.push("p1");
            el("one").click();
            p3 = globalThis.__lscIdle().then(() => {
              statusAtP3 = statusEl.textContent;
              order.push("p3");
            });
          });
          const p2 = globalThis.__lscIdle().then(() => {
            statusAtP2 = statusEl.textContent;
            order.push("p2");
          });
          await Promise.all([p1, p2]);
          await p3;

          // 2f. Timer exclusion: 60s clock.sleepMs must NOT block __lscIdle().
          const t0 = performance.now();
          el("sleep").click();
          await globalThis.__lscIdle();
          const sleepElapsed = performance.now() - t0;
          const afterSleep = statusEl.textContent;

          return [
            "initial=" + initial,
            "afterOne=" + afterOne,
            "seenInline=" + seenInline.join(","),
            "afterMulti=" + afterMulti,
            "seenTask=" + seenTask.join(","),
            "afterTask=" + afterTask,
            "p1=" + statusAtP1,
            "p2=" + statusAtP2,
            "p3=" + statusAtP3,
            "order=" + order.join(","),
            "sleepStatus=" + afterSleep,
            "sleepFast=" + (sleepElapsed < 5000),
            "console=" + globalThis.lscConsole.length
          ].join("|");
        })()"#,
    )?;
    out.insert("app".into(), app);

    // 3. Multiple islands + unmount cleanup while busy.
    let s = cdp.open(&format!("{base}/islands"))?;
    let islands = cdp.evaluate(
        &s,
        r#"(async () => {
          const a = (id) => document.getElementById("lsc-alpha-" + id);
          const b = (id) => document.getElementById("lsc-beta-" + id);
          for (let i = 0; i < 500 && (!a("alpha-status") || !b("beta-status")); i++) {
            await new Promise((r) => setTimeout(r, 10));
          }
          if (typeof globalThis.__lscIdle !== "function") return "missing:" + typeof globalThis.__lscIdle;
          await globalThis.__lscIdle();

          // 3a. Both islands busy concurrently: __lscIdle waits for both to reach phase2.
          a("alpha-go").click();
          b("beta-go").click();
          await globalThis.__lscIdle();
          const bothA = a("alpha-status").textContent;
          const bothB = b("beta-status").textContent;

          // 3b. Both busy, unmount alpha mid-flight: waiter still waits for beta and resolves cleanly.
          a("alpha-go").click();
          b("beta-go").click();
          const p = globalThis.__lscIdle();
          document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
          await p;
          const afterUnmountA = document.getElementById("alpha").getAttribute("data-lsc-host");
          const afterUnmountB = b("beta-status").textContent;

          // 3c. Unmount beta too (zero islands left): __lscIdle still resolves promptly.
          document.querySelector('script[src="/beta.mjs"]').dispatchEvent(new Event("lsc-unmount"));
          await globalThis.__lscIdle();
          const afterBoth = document.getElementById("beta").getAttribute("data-lsc-host");

          return [
            "bothA=" + bothA,
            "bothB=" + bothB,
            "unmountA=" + afterUnmountA,
            "unmountB=" + afterUnmountB,
            "afterBoth=" + afterBoth,
            "console=" + globalThis.lscConsole.length
          ].join("|");
        })()"#,
    )?;
    out.insert("islands".into(), islands);

    Ok(out)
}

#[test]
fn non_dom_targets_and_dom_under_node_are_safe() {
    let dir = scratch("node");
    let lib_source = "pub fn sum2(a: int, b: int) -> int:\n  a.add(b, saturate)\n";
    let node_mjs = build(&dir, "node", "lib", lib_source);
    let js_mjs = build(&dir, "js", "lib", lib_source);
    let dom_mjs = build(&dir, "dom", "plain", PLAIN_SOURCE);

    let node_text = String::from_utf8_lossy(&node_mjs);
    let js_text = String::from_utf8_lossy(&js_mjs);
    assert!(!node_text.contains("__lscIdle"), "--target node must not emit __lscIdle");
    assert!(!js_text.contains("__lscIdle"), "--target js must not emit __lscIdle");
    assert!(String::from_utf8_lossy(&dom_mjs).contains("__lscIdle"), "--target dom must emit __lscIdle");

    if ci::node_available() {
        let script = r#"
import * as nodeLib from "./lib.node.mjs";
import * as jsLib from "./lib.js.mjs";
if (nodeLib.sum2(2n, 3n) !== 5n) throw new Error("node sum2 failed");
if (jsLib.sum2(4n, 5n) !== 9n) throw new Error("js sum2 failed");
if (typeof globalThis.__lscIdle !== "undefined") {
  throw new Error("non-dom targets defined __lscIdle");
}
const errors = [];
const origErr = console.error;
console.error = (...a) => errors.push(a.join(" "));
await import("./plain.dom.mjs");
console.error = origErr;
if (typeof globalThis.__lscIdle !== "undefined") {
  throw new Error("dom module under Node defined __lscIdle");
}
if (errors.length === 0) {
  throw new Error("expected dom module under Node to report page-only error");
}
console.log("ok");
"#;
        std::fs::write(dir.join("check.mjs"), script).unwrap();
        let run = Command::new("node").arg("check.mjs").current_dir(&dir).output().unwrap();
        assert!(
            run.status.success(),
            "node check failed:\n{}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "ok");
    }
}

#[test]
fn dom_idle_hook_settles_slices_and_flushes_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: dom_idle browser test is skipped");
        return;
    };
    let dir = scratch("chrome");
    let plain = build(&dir, "dom", "plain", PLAIN_SOURCE);
    let app = build(&dir, "dom", "app", APP_SOURCE);
    let alpha = build(&dir, "dom", "alpha", ISLAND_ALPHA);
    let beta = build(&dir, "dom", "beta", ISLAND_BETA);

    let mut routes = HashMap::new();
    routes.insert("/plain.mjs".into(), Answer { content_type: "text/javascript", body: plain });
    routes.insert("/app.mjs".into(), Answer { content_type: "text/javascript", body: app });
    routes.insert("/alpha.mjs".into(), Answer { content_type: "text/javascript", body: alpha });
    routes.insert("/beta.mjs".into(), Answer { content_type: "text/javascript", body: beta });
    routes.insert(
        "/plain".into(),
        html_page(
            r#"<div id="app"></div><script type="module" nonce="idl3h00k" src="/plain.mjs" data-lsc-root="app"></script>"#,
        ),
    );
    routes.insert(
        "/app".into(),
        html_page(
            r#"<div id="app"></div><script type="module" nonce="idl3h00k" src="/app.mjs" data-lsc-root="app"></script>"#,
        ),
    );
    routes.insert(
        "/islands".into(),
        html_page(
            r#"<div id="alpha"></div><div id="beta"></div>
<script type="module" nonce="idl3h00k" src="/alpha.mjs" data-lsc-root="alpha"></script>
<script type="module" nonce="idl3h00k" src="/beta.mjs" data-lsc-root="beta"></script>"#,
        ),
    );

    let port = dom_server::serve(routes, CSP, None);
    let base = format!("http://127.0.0.1:{port}");
    let results = run_chrome(&chrome, &dir, &base).unwrap_or_else(|e| panic!("chrome run failed:\n{e}"));

    assert_eq!(
        results["plain"],
        "host=ended|text=plain ready|enum=false|promise=true|val=undefined|console=0"
    );
    assert_eq!(
        results["app"],
        "initial=ready|afterOne=one 1|seenInline=phase1,phase2|afterMulti=phase2|seenTask=task1,task2|afterTask=task2|p1=phase2|p2=phase2|p3=one 2|order=p1,p2,p3|sleepStatus=sleeping|sleepFast=true|console=0"
    );
    assert_eq!(
        results["islands"],
        "bothA=alpha-phase2|bothB=beta-phase2|unmountA=unmounted|unmountB=beta-phase2|afterBoth=unmounted|console=0"
    );
}
