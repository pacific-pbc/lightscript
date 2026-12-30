//! Internal unions whose members share one JS representation on `--target node`
//! and `--target dom`.
//!
//! 1. `internal_same_repr_unions_run_on_node`: builds and runs the full
//!    same-representation union suite under `--target node --main`.
//! 2. `internal_same_repr_union_sites_run_on_node`: builds and runs the
//!    adaptation-site parity suite under `--target node --main`.
//! 3. `zero_overhead_for_plain_lists_and_non_colliding_unions`: verifies that
//!    `$Union`, `$tag`, `$isTag`, `$untag`, and `$copyTagged` are completely
//!    tree-shaken out when no colliding internal union is used.
//! 4. `unit_optional_has_zero_overhead_and_unit_null_is_refused`: verifies that
//!    `x?.unitMethod()` emits no `$Union`/`$tag`/`$isTag`/`$untag`/`$copyTagged`
//!    and that `is null` on `unit | null` (from `Channel<unit>.receive()` and
//!    `Map<str, unit>.get`) keeps the loud build-time refusal.
//! 5. `internal_colliding_union_in_exported_library_and_export_refusals_hold`:
//!    verifies that an exported library may use colliding unions internally,
//!    while exporting ambiguous unions (`List<int> | List<str>`,
//!    `int32 | float64`) remains refused with the existing diagnostics, and
//!    that `$Union` values stay poison-safe under prototype tampering.
//! 6. `internal_same_repr_unions_build_on_dom`: verifies `--target dom` builds
//!    cleanly for a page using generic `List<str> | List<Node<M>>`.
//! 7. `variance_refusals_for_containers_closures_and_interface_impls`:
//!    verifies that LightScript's type checker refuses covariant widening into
//!    a colliding union inside containers (`List`, `Map`, generic struct),
//!    passing a lambda, named function, or closure variable positionally to a
//!    trailing-block `(A) -> R` parameter (`takes a block after its call`),
//!    using a named function as a value (`is a function, and a function is not
//!    a value`), and interface `impl` methods widening success return types or
//!    contravariantly widening parameter types.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_internal_unions")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn internal_same_repr_unions_run_on_node() {
    if !node_available() {
        return;
    }
    let dir = scratch("run_node");
    let source = include_str!("programs/union-same-repr.lsc");
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let build = lsc(&dir, &["build", "--dev", "main.lsc", "--target", "node", "--main", "-o", "app.mjs"]);
    assert!(
        build.status.success(),
        "node build failed:\n{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new("node").arg(dir.join("app.mjs")).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "node run failed:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let expected: String =
        source.lines().filter_map(|l| l.strip_prefix("// expect: ")).map(|l| format!("{l}\n")).collect();
    assert_eq!(stdout, expected);
}

#[test]
fn internal_same_repr_union_sites_run_on_node() {
    if !node_available() {
        return;
    }
    let dir = scratch("run_node_sites");
    let source = include_str!("programs/union-same-repr-sites.lsc");
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let build = lsc(&dir, &["build", "--dev", "main.lsc", "--target", "node", "--main", "-o", "app.mjs"]);
    assert!(
        build.status.success(),
        "node build failed:\n{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new("node").arg(dir.join("app.mjs")).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "node run failed:\n{stdout}\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let expected: String =
        source.lines().filter_map(|l| l.strip_prefix("// expect: ")).map(|l| format!("{l}\n")).collect();
    assert_eq!(stdout, expected);
}

#[test]
fn zero_overhead_for_plain_lists_and_non_colliding_unions() {
    let dir = scratch("zero_overhead");
    let source = r#"struct Sentence:
  text: str

fn classify(v: str | Sentence | null) -> str:
  if v is null: return "null"
  if v is str: return v
  v.text

fn count(xs: List<str>) -> int:
  xs.length()

fn main[log]():
  xs: List<str> = ["a", "b"]
  log(count(xs))
  log(classify("hi"))
  log(classify(Sentence(text: "ok")))
  log(classify(null))
"#;
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let build = lsc(&dir, &["build", "main.lsc", "--target", "node", "--main", "-o", "app.mjs"]);
    assert!(build.status.success(), "build failed:\n{}", String::from_utf8_lossy(&build.stderr));
    let js = std::fs::read_to_string(dir.join("app.mjs")).unwrap();
    assert!(!js.contains("class $Union"), "plain program unexpectedly kept `$Union`");
    assert!(!js.contains("function $tag("), "plain program unexpectedly kept `$tag`");
    assert!(!js.contains("function $isTag("), "plain program unexpectedly kept `$isTag`");
    assert!(!js.contains("function $untag("), "plain program unexpectedly kept `$untag`");
    assert!(!js.contains("function $copyTagged("), "plain program unexpectedly kept `$copyTagged`");
}

#[test]
fn unit_optional_has_zero_overhead_and_unit_null_is_refused() {
    let dir = scratch("unit_null");
    let opt_call = r#"struct Box:
  tag: str

  fn poke(self) -> unit:
    pass

fn main[log]():
  b1: Box | null = Box(tag: "a")
  b2: Box | null = null
  _ = b1?.poke()
  _ = b2?.poke()
  log("ok")
"#;
    std::fs::write(dir.join("opt.lsc"), opt_call).unwrap();
    let build = lsc(&dir, &["build", "opt.lsc", "--target", "node", "--main", "-o", "opt.mjs"]);
    assert!(
        build.status.success(),
        "optional unit method build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let js = std::fs::read_to_string(dir.join("opt.mjs")).unwrap();
    assert!(!js.contains("class $Union"), "`x?.unitMethod()` unexpectedly kept `$Union`");
    assert!(!js.contains("function $tag("), "`x?.unitMethod()` unexpectedly kept `$tag`");
    assert!(!js.contains("function $isTag("), "`x?.unitMethod()` unexpectedly kept `$isTag`");
    assert!(!js.contains("function $untag("), "`x?.unitMethod()` unexpectedly kept `$untag`");
    assert!(!js.contains("function $copyTagged("), "`x?.unitMethod()` unexpectedly kept `$copyTagged`");

    // `unit | null` shares `"null"` and stays refused on type tests so runtime
    // helpers returning raw JS `null` (`Channel<unit>.receive()`, `Map<str, unit>.get`)
    // cannot silently misclassify `null` as `unit`.
    let refused_cases = [
        (
            "chan_unit.lsc",
            r#"fn main[task, log]():
  ch = Channel<unit>(capacity: 1)
  now ch.close()
  v <= ch.receive()
  if v is null: log("closed") else: log("unit")
"#,
        ),
        (
            "map_unit.lsc",
            r#"fn main[log]():
  m = Map<str, unit>()
  v = m.get("missing")
  if v is null: log("missing") else: log("unit")
"#,
        ),
    ];
    for (name, src) in refused_cases {
        std::fs::write(dir.join(name), src).unwrap();
        let out = lsc(&dir, &["build", name, "--target", "node", "--main", "-o", &format!("{name}.mjs")]);
        assert!(!out.status.success(), "{name} unexpectedly built on node target");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("share one JS representation"), "unexpected error for {name}: {stderr}");
    }
}

#[test]
fn internal_colliding_union_in_exported_library_and_export_refusals_hold() {
    if !node_available() {
        return;
    }
    let dir = scratch("lib_boundary");
    // Exported function uses a colliding union internally and returns a plain string.
    let lib = r#"struct Sentence:
  text: str

fn describe(values: List<str> | List<Sentence>) -> str:
  if values is List<str>: f'str:${values.length()}' else: f'rich:${values.length()}'

pub fn runCheck(kind: str) -> str:
  empty_str: List<str> = []
  empty_rich: List<Sentence> = []
  if kind == "str": return describe(["a", "b"])
  if kind == "rich": return describe([Sentence(text: "x")])
  if kind == "estr": return describe(empty_str)
  describe(empty_rich)
"#;
    std::fs::write(dir.join("lib.lsc"), lib).unwrap();
    let build = lsc(&dir, &["build", "lib.lsc", "--target", "node", "-o", "lib"]);
    assert!(build.status.success(), "library build failed:\n{}", String::from_utf8_lossy(&build.stderr));
    // Run under Object.prototype tampering to confirm `$Union` is poison-safe.
    let host = r#"import * as L from "./lib.mjs";
Object.defineProperty(Object.prototype, "v", { get() { throw new Error("poisoned v"); }, set() { throw new Error("poisoned set v"); }, configurable: true });
Object.defineProperty(Object.prototype, "tag", { get() { throw new Error("poisoned tag"); }, configurable: true });
Object.defineProperty(Object.prototype, "length", { get() { throw new Error("poisoned length"); }, configurable: true });
const out = [
  L.runCheck("str"),
  L.runCheck("rich"),
  L.runCheck("estr"),
  L.runCheck("erich"),
];
delete Object.prototype.v;
delete Object.prototype.tag;
delete Object.prototype.length;
for (const line of out) console.log(line);
"#;
    std::fs::write(dir.join("host.mjs"), host).unwrap();
    let run = Command::new("node").arg(dir.join("host.mjs")).output().unwrap();
    assert!(
        run.status.success(),
        "poisoned host failed:\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "str:2\nrich:1\nstr:0\nrich:0\n");

    // Exporting ambiguous unions remains refused with existing diagnostics.
    let refusals = [
        (
            "pub fn bad(x: List<int> | List<str>) -> int:\n  if x is List<int>: x.length() else: x.length()\n",
            "are both a JS array (wrap one in a struct): not yet on the node target",
        ),
        (
            "pub fn bad(x: int32 | float64) -> int:\n  if x is int32: 1 else: 2\n",
            "are both a JS number (wrap one in a struct): not yet on the node target",
        ),
    ];
    for (i, (src, want)) in refusals.iter().enumerate() {
        let name = format!("bad_{i}.lsc");
        std::fs::write(dir.join(&name), src).unwrap();
        let out = lsc(&dir, &["build", &name, "--target", "node", "-o", &format!("bad_{i}")]);
        assert!(!out.status.success(), "ambiguous export {i} unexpectedly built");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(want), "unexpected error for case {i}: {stderr}");
    }
}

#[test]
fn internal_same_repr_unions_build_on_dom() {
    let dir = scratch("dom_build");
    let source = r#"struct Node<M>:
  label: str
  on_click: M

struct FormField<M>:
  errors: List<str> | List<Node<M>>

fn strForm<M>(sample: M, errs: List<str>) -> FormField<M>:
  FormField(errors: errs)

fn emptyForm<M>(sample: M) -> FormField<M>:
  empty: List<str> = []
  FormField(errors: empty)

fn describe<M>(field: FormField<M>, fire: (M) -> str) -> str:
  errors = field.errors
  if errors is List<str>:
    f'plain:${errors.length()}'
  else:
    if first := errors.get(0):
      f'rich:${fire(first.on_click)}'
    else:
      "rich:0"

fn main[dom]():
  retry = => "go"
  f1 = strForm(retry, ["bad"])
  f2 = FormField(errors: [Node(label: "x", on_click: retry)])
  f3 = emptyForm(retry)
  a = describe(f1): f => f()
  b = describe(f2): f => f()
  c = describe(f3): f => f()
  _ = a + b + c
"#;
    std::fs::write(dir.join("page.dom.lsc"), source).unwrap();
    let build = lsc(&dir, &["build", "page.dom.lsc", "--target", "dom", "-o", "page.mjs"]);
    assert!(
        build.status.success(),
        "dom build failed:\n{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
}

#[test]
fn variance_refusals_for_containers_closures_and_interface_impls() {
    let dir = scratch("variance_refusals");
    let cases = [
        (
            "list_covariant.lsc",
            r#"struct Sentence:
  text: str

fn take(xs: List<List<str> | List<Sentence>>) -> int:
  xs.length()

fn main():
  xs: List<List<str>> = [["a"]]
  _ = take(xs)
"#,
            "expected `List<List<Sentence> | List<str>>`, found `List<List<str>>`",
        ),
        (
            "map_covariant.lsc",
            r#"struct Sentence:
  text: str

fn take(m: Map<str, List<str> | List<Sentence>>) -> int:
  m.length()

fn main():
  mut m = Map<str, List<str>>()
  now m["a"] = ["x"]
  _ = take(m)
"#,
            "expected `Map<str, List<Sentence> | List<str>>`, found `Map<str, List<str>>`",
        ),
        (
            "box_covariant.lsc",
            r#"struct Sentence:
  text: str

struct Box<T>:
  val: T

fn take(b: Box<List<str> | List<Sentence>>) -> int:
  _ = b
  0

fn main():
  b = Box(val: ["x"])
  _ = take(b)
"#,
            "expected `Box<List<Sentence> | List<str>>`, found `Box<List<str>>`",
        ),
        (
            "lambda_as_block_arg.lsc",
            r#"struct Sentence:
  text: str

fn apply(g: () -> List<str> | List<Sentence>) -> int:
  u = g()
  if u is List<str>: u.length() else: u.length()

fn main():
  strings: List<str> = ["a"]
  _ = apply(=> strings)
"#,
            "`apply` takes a block after its call",
        ),
        (
            "named_fn_as_block_arg.lsc",
            r#"struct Sentence:
  text: str

fn mkStr() -> List<str>:
  ["a"]

fn apply(g: () -> List<str> | List<Sentence>) -> int:
  u = g()
  if u is List<str>: u.length() else: u.length()

fn main():
  _ = apply(mkStr)
"#,
            "`apply` takes a block after its call",
        ),
        (
            "named_fn_as_value.lsc",
            r#"fn mkStr() -> List<str>:
  ["a"]

fn main():
  f = mkStr
  _ = f
"#,
            "is a function, and a function is not a value",
        ),
        (
            "closure_var_as_block_arg.lsc",
            r#"struct Sentence:
  text: str

fn classify(u: List<str> | List<Sentence>) -> int:
  if u is List<str>: u.length() else: u.length()

fn callStr(f: (List<str>) -> int) -> int:
  f(["a"])

fn main():
  c = v => classify(v)
  _ = callStr(c)
"#,
            "`callStr` takes a block after its call",
        ),
        (
            "iface_impl_covariant_return.lsc",
            r#"struct Sentence:
  text: str

interface Source:
  fn items(self) -> List<str> | List<Sentence>

struct StrSource impl Source:
  fn items(self) -> List<str>:
    ["a"]

fn main():
  s = StrSource() as Source
  _ = s.items()
"#,
            "has a different return type from",
        ),
        (
            "iface_impl_contravariant_param.lsc",
            r#"struct Sentence:
  text: str

interface Consumer:
  fn take(self, v: List<str>) -> int

struct WideConsumer impl Consumer:
  fn take(self, v: List<str> | List<Sentence>) -> int:
    if v is List<str>: v.length() else: v.length()

fn main():
  c = WideConsumer() as Consumer
  _ = c.take(["a"])
"#,
            "has a different signature from",
        ),
    ];
    for (name, src, want) in cases {
        std::fs::write(dir.join(name), src).unwrap();
        let out = lsc(&dir, &["check", name]);
        assert!(!out.status.success(), "{name} unexpectedly passed `lsc check`");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(want), "unexpected error for {name} (wanted `{want}`):\n{stderr}");
    }
}
