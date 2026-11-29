//! `clock`, `random` and `log` across a library export (docs/j1-js-backend.md,
//! "Capabilities across a library export"). An export that
//! lists one takes a capability object first, which the library's `caps`
//! makes; the export checks it before anything else. An ES-module host
//! imports a library build and calls the exports: plain, and under
//! `tests/golden_node.rs`'s poisoned prelude, where node runs no timer
//! callback, so that run holds only calls that never sleep.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_library_caps").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A library build: the module and its `.d.mts` declarations.
struct Library {
    js: String,
    dts: String,
}

/// Builds `source` as a node library with the lsc under test, in
/// `scratch(name)`.
fn build_library(name: &str, source: &str) -> Library {
    let dir = scratch(name);
    let src = dir.join("lib.lsc");
    std::fs::write(&src, source).unwrap();
    let out = dir.join("lib.mjs");
    let build = lsc().args(["build", "--target", "node"]).arg(&src).arg("-o").arg(&out).output().unwrap();
    assert!(build.status.success(), "library build failed: {}", text(&build.stderr));
    Library {
        js: std::fs::read_to_string(&out).unwrap(),
        dts: std::fs::read_to_string(dir.join("lib.d.mts")).unwrap(),
    }
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that a
/// new probe there reaches this test too.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

/// The library. tests/compiler_lsc2_n13/libraries/caps-library.lsc is a
/// copy, so lsc2 writes the same module.
const LIBRARY: &str = "
pub interface Pinger:
  fn ping(self) -> int

pub fn stamp[clock, random](label: str) -> str:
  n <= random.int(0, 9)
  ok = n is int and n >= 0 and n <= 9
  late = clock.nowMs() > 1_700_000_000_000
  f'${label} ${late} ${ok}'

pub fn when[clock]() -> bool:
  clock.nowMs() > 1_700_000_000_000 and clock.monoNs() >= 0

pub fn token[random]() -> bool:
  t <= random.token(bytes: 16)
  h <= random.hex(bytes: 4)
  t is str and h is str and t.length() == 22 and h.length() == 8

pub fn say[log.stdout](s: str):
  _ <= log.out(s)

pub fn warn[log](s: str):
  _ <= log.err(s)

pub fn nap[clock](ms: int in 0..1000) -> bool:
  start = clock.monoMs()
  await clock.sleepMs(ms)
  clock.monoMs().sub(start, saturate) >= ms

fn slow[clock](ms: int in 0..100_000) -> str:
  await clock.sleepMs(ms)
  \"late\"

pub fn bounded[clock, task](ms: int in 0..100_000) -> str:
  r <= within(ms: 20, slow(ms))
  if r is TimedOutError: return \"timed out\"
  r

fn sleeper[clock](ms: int in 0..100_000) -> int:
  await clock.sleepMs(ms)
  1

fn pinger(p: Pinger) -> int:
  p.ping()

pub fn faulty[clock, task](p: Pinger) -> int:
  a = task sleeper(60_000)
  b = task pinger(p)
  x <= b
  y <= a
  x.add(y, saturate)

fn listen[clock](ch: Channel<int>) -> int:
  v <= ch.receive(timeout_ms: 60_000)
  if v is TimedOutError: return -1
  v ?: -2

pub fn faultyReceive[clock, task](p: Pinger) -> int:
  ch = Channel<int>(capacity: 1)
  a = task listen(ch)
  b = task pinger(p)
  x <= b
  y <= a
  x.add(y, saturate)

pub fn waits[clock, task]() -> int:
  ch = Channel<int>(capacity: 1)
  a = task sleeper(60_000)
  b = task listen(ch)
  x <= a
  y <= b
  x.add(y, saturate)

fn deep(n: int in 0..1_000_000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

pub fn boom[task](n: int in 0..1_000_000) -> int:
  h = task deep(n)
  x <= h
  x
";

/// Loaded first by the host: it captures what the host needs before the
/// library's module body (and so the poisoned prelude) runs.
const PRE: &str = r#"
import { writeSync } from "node:fs";
const S = String;
const TE = TypeError;
const isFrozen = Object.isFrozen;
const getProto = Object.getPrototypeOf;
const ownKeys = Reflect.ownKeys;
export const out = (s) => writeSync(1, s + "\n");
const failure = (e) => (e instanceof TE ? "TypeError " : "Error ") + e.message;
export const show = (label, f) => {
  try {
    out(label + " ok " + S(f()));
  } catch (e) {
    out(label + " threw " + failure(e));
  }
};
export const settle = async (label, p) => {
  try {
    out(label + " ok " + S(await p));
  } catch (e) {
    out(label + " rejected " + failure(e));
  }
};
// A frozen, null-prototype object with no own property.
export const opaque = (o) => isFrozen(o) && getProto(o) === null && ownKeys(o).length === 0;
"#;

/// The host. `MODE` is "plain" or "poisoned". Each line names a call and
/// what it gave; a throw shows its class and message. `copy.mjs` is
/// another copy of the library, loaded before the poisoned prelude runs.
const HOST: &str = r#"
import { show, settle, opaque } from "./pre.mjs";
import * as other from "./copy.mjs";
import * as m from "./library.mjs";

const MODE = "@MODE@";
const all = m.caps({ clock: true, random: true, log: true });
show("shape", () => opaque(all));
show("stamp", () => (MODE === "plain" ? m.stamp(all, "a") : "skipped"));
show("when", () => m.when(m.caps({ clock: true })));
show("token", () => (MODE === "plain" ? m.token(m.caps({ random: true })) : "skipped"));
show("say", () => m.say(m.caps({ "log.stdout": true }), "hello"));
show("say with log", () => m.say(all, "hello again"));
show("too little", () => m.stamp(m.caps({ clock: true }), "a"));
show("no object", () => m.stamp({}, "a"));
show("nothing", () => m.when());
show("another copy's", () => other.when(m.caps({ clock: true })));
show("streams only", () => m.warn(m.caps({ "log.stdout": true, "log.stderr": true }), "x"));
show("fs", () => m.caps({ fs: true }));
show("dom", () => m.caps({ dom: true }));
show("task", () => m.caps({ task: true }));
show("not true", () => m.caps({ clock: 1 }));
show("unknown", () => m.caps({ bogus: true }));
show("not an object", () => m.caps(null));
show("a getter", () => m.caps({ get clock() { return true; } }));
await settle("nap too little", m.nap(m.caps({ random: true }), 1n));
if (MODE === "plain") {
  m.warn(all, "to stderr");
  await settle("nap", m.nap(m.caps({ clock: true }), 30n));
  await settle("bounded", m.bounded(m.caps({ clock: true }), 60000n));
  await settle("in time", m.bounded(m.caps({ clock: true }), 1n));
  await settle("faulty", m.faulty(m.caps({ clock: true }), { ping() { throw new Error("no ping"); } }));
  await settle("after the fault", m.nap(m.caps({ clock: true }), 1n));
  await settle("faulty receive", m.faultyReceive(m.caps({ clock: true }), { ping() { throw new Error("no ping"); } }));
  // Last: an abort stops the runtime. The pending call's sleep and timed
  // receive must not keep node alive after it rejects.
  const pending = m.waits(m.caps({ clock: true }));
  pending.then(null, () => {});
  await settle("abort", m.boom(1000000n));
  await settle("pending at the abort", pending);
}
"#;

const ANOTHER_COPY: &str = "expected a capability object from this library's `caps`; one works only in the copy of the library that made it; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`";

/// How every pending call rejects once a stack overflow stopped the runtime.
const ABORT: &str = "runtime error on the node target: Maximum call stack size exceeded";

/// How a `log` write fails when the host's console throws.
const CONSOLE_FAILED: &str = "Error log: the host's console.log failed: ";

fn expected(mode: &str) -> String {
    let plain = mode == "plain";
    let mut lines = vec![
        "shape ok true".to_string(),
        format!("stamp ok {}", if plain { "a true true" } else { "skipped" }),
        "when ok true".to_string(),
        format!("token ok {}", if plain { "true" } else { "skipped" }),
    ];
    if plain {
        lines.extend([
            "hello".to_string(),
            "say ok undefined".to_string(),
            "hello again".to_string(),
            "say with log ok undefined".to_string(),
        ]);
    } else {
        lines.extend([
            format!("say threw {CONSOLE_FAILED}..."),
            format!("say with log threw {CONSOLE_FAILED}..."),
        ]);
    }
    lines.extend([
        "too little threw TypeError stamp: caps: the capability object does not grant `random`".to_string(),
        format!("no object threw TypeError stamp: caps: {ANOTHER_COPY}"),
        format!("nothing threw TypeError when: caps: {ANOTHER_COPY}"),
        format!("another copy's threw TypeError when: caps: {ANOTHER_COPY}"),
        "streams only threw TypeError warn: caps: the capability object does not grant `log`".to_string(),
        "fs threw TypeError caps: `fs` cannot cross a library export yet".to_string(),
        "dom threw TypeError caps: `dom` is a page's, and no library export takes it".to_string(),
        "task threw TypeError caps: `task` needs no grant: an export starts tasks on this library's own scheduler"
            .to_string(),
        "not true threw TypeError caps: `clock` must be `true`".to_string(),
        "unknown threw TypeError caps: unknown capability `bogus`".to_string(),
        "not an object threw TypeError caps: expected an object that names each capability, such as { clock: true }"
            .to_string(),
        "a getter threw TypeError caps: `clock` must be `true`".to_string(),
        "nap too little rejected TypeError nap: caps: the capability object does not grant `clock`".to_string(),
    ]);
    if plain {
        lines.extend([
            "nap ok true".to_string(),
            "bounded ok timed out".to_string(),
            "in time ok late".to_string(),
            "faulty rejected Error no ping".to_string(),
            "after the fault ok true".to_string(),
            "faulty receive rejected Error no ping".to_string(),
            format!("abort rejected Error boom: {ABORT}"),
            format!("pending at the abort rejected Error boom: {ABORT}"),
        ]);
    }
    lines.join("\n") + "\n"
}

fn run_host(dir: &std::path::Path, js: &str, mode: &str) -> (std::process::Output, Duration) {
    let sub = dir.join(mode);
    std::fs::create_dir_all(&sub).unwrap();
    let poisoned = if mode == "plain" {
        js.to_string()
    } else {
        let marker = "// --- runtime ready ---";
        let (head, tail) = js.split_once(marker).expect("the runtime-ready marker");
        format!("{head}{marker}\n{}\n{tail}", poison_prelude())
    };
    std::fs::write(sub.join("library.mjs"), poisoned).unwrap();
    std::fs::write(sub.join("copy.mjs"), js).unwrap();
    std::fs::write(sub.join("pre.mjs"), PRE).unwrap();
    let host = sub.join("host.mjs");
    std::fs::write(&host, HOST.replace("@MODE@", mode)).unwrap();
    let start = Instant::now();
    let out = Command::new("node").arg(&host).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap();
    (out, start.elapsed())
}

/// Each export takes the capability object first and refuses one that
/// grants too little, or that another copy of the library made; `caps`
/// refuses what it cannot grant. The operations work: a sleep, a `within`
/// that stops a 60 s sleep, and a call whose JS method throws while
/// another of its tasks sleeps 60 s or waits 60 s to receive, and a call
/// that sleeps and waits to receive when a stack overflow stops the
/// runtime. No such wait keeps the host alive.
#[test]
fn exports_take_clock_random_and_log_from_a_capability_object() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = scratch("exports");
    let output = build_library("exports-build", LIBRARY);
    for mode in ["plain", "poisoned"] {
        let (run, took) = run_host(&dir, &output.js, mode);
        let stdout = text(&run.stdout);
        let stderr = text(&run.stderr);
        assert!(run.status.success(), "{mode}: the host failed\nstdout:\n{stdout}\nstderr:\n{stderr}");
        // Under the poisoned prelude node's own console throws, on a
        // built-in the prelude poisoned: the write fails its call alone,
        // and the next call runs on. Which built-in it hits is node's.
        let stdout: String = stdout
            .lines()
            .map(|l| match l.find(CONSOLE_FAILED) {
                Some(at) if mode == "poisoned" => format!("{}{CONSOLE_FAILED}...\n", &l[..at]),
                _ => format!("{l}\n"),
            })
            .collect();
        assert_eq!(stdout, expected(mode), "{mode}: stdout differs\nstderr:\n{stderr}");
        let err = if mode == "plain" { "to stderr\n" } else { "" };
        assert_eq!(stderr, err, "{mode}: stderr differs");
        // No timer outlives its call: the 60 s sleeps were stopped or
        // dropped, so node exits once the host's own work is done.
        assert!(took < Duration::from_secs(20), "{mode}: the host took {took:?}");
    }
}

/// The `.d.ts` names the capability object first, with the capabilities
/// the export lists, and declares `caps` and `Caps` once.
#[test]
fn the_dts_names_each_exports_capabilities() {
    let output = build_library("dts", LIBRARY);
    let dts = &output.dts;
    for line in [
        "export declare function stamp(caps: Caps<\"clock\" | \"random\">, label: string): string;",
        "export declare function say(caps: Caps<\"log.stdout\">, s: string): void;",
        "export declare function nap(caps: Caps<\"clock\">, ms: bigint): Promise<boolean>;",
        "export declare interface Caps<K extends string> { readonly [$Caps]: { readonly [P in K]: true } }",
    ] {
        assert!(dts.contains(line), "the .d.ts lacks {line}:\n{dts}");
    }
    assert_eq!(dts.matches("export declare function caps<").count(), 1, "{dts}");
    assert!(output.js.contains("export { $caps as caps };"));
    assert!(output.js.contains("function $e_stamp($capsObject, $v_label) {"));
    assert!(output.js.contains("$capsIn($capsObject, \"stamp: caps\", [\"clock\", \"random\"]);"));
}

/// A library whose exports take no capability exports no `caps`.
#[test]
fn a_library_with_no_capability_exports_no_caps() {
    let output = build_library("no-caps", "pub fn plus(a: int32, b: int32) -> int32:\n  a.add(b, wrap)\n");
    assert!(!output.js.contains("as caps }"));
    assert!(!output.dts.contains("Caps"));
}

/// The build fails, with what to do, when a capability cannot cross yet,
/// or a name of the library's own takes `caps` or `Caps`. A parameter of
/// the export's own named `caps` keeps its name, and the object's is
/// `$caps` in the `.d.ts`.
#[test]
fn what_cannot_cross_and_the_names_caps_takes() {
    for (source, error) in [
        (
            "pub fn home[env]() -> bool:\n  (env.get(\"HOME\") catch null) == null\n",
            "exporting `home`, which takes the capability `env` (only `clock`, `random`, `log` and `task` cross a library export yet)",
        ),
        (
            "pub fn caps() -> int32:\n  1\n\npub fn when[clock]() -> bool:\n  clock.nowMs() > 0\n",
            "exporting `caps` beside an export that takes capabilities, which the library's own `caps` makes (rename the function)",
        ),
        (
            "struct Caps:\n  n: int32\n\npub fn make[clock]() -> Caps:\n  Caps(n: if clock.nowMs() > 0: 1 else: 2)\n",
            "exporting a type named `Caps` beside an export that takes capabilities, whose `.d.mts` type is `Caps` (rename the type)",
        ),
    ] {
        let dir = scratch("refused");
        let src = dir.join("lib.lsc");
        std::fs::write(&src, source).unwrap();
        let out = lsc()
            .args(["build", "--target", "node"])
            .arg(&src)
            .arg("-o")
            .arg(dir.join("lib.mjs"))
            .output()
            .unwrap();
        assert!(!out.status.success(), "{source}");
        assert!(text(&out.stderr).contains(error), "{source}: {}", text(&out.stderr));
    }
    let output = build_library(
        "caps-parameter",
        "pub fn label[clock](caps: str) -> str:\n  f'${caps} ${clock.nowMs() > 0}'\n",
    );
    assert!(
        output.dts.contains("export declare function label($caps: Caps<\"clock\">, caps: string): string;")
    );
}
