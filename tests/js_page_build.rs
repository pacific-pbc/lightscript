//! Page builds (frontend M5, part 2; docs/j1-js-backend.md,
//! "Page builds"): `lsc build --target js
//! --page <dir> <lib>...` builds several libraries into one `lsc-page.mjs`,
//! with one runtime, and writes a facade `<lib>.mjs` for each.
//!
//! 1. Two libraries that share a `shapes` package: a `Point` that one
//!    makes, the other takes, under node and in headless Chrome, and a
//!    `Greeter` handle and a capability object likewise.
//! 2. A value of one library still cannot forge another library's type: a
//!    struct of another declaration, a plain object, one with a `$type`, a
//!    `Proxy` and an heir of a real `Point` are each refused.
//! 3. Two runtimes on one page: a second page build's struct, handle and
//!    capability object are refused with the multi-build hint, and a facade beside the
//!    page module of another build throws at load.
//! 4. The page module exports no runtime internal, and `$build` is the
//!    hash of its text without that export.
//! 5. Libraries `123` and `lsc` (one exporting `build`) build and load.
//! 6. Builds that fail: two exported structs of one shown name, from the
//!    libraries' roots or from two packages; a `pub fn Point` beside the
//!    constructor of a reached `pub struct Point`; libraries `Ot`
//!    and `ot`; a library whose name is no JS name; two selections of one
//!    package; an export of a hidden module's `Rng`, as a lone build
//!    refuses it. A library's files are read for the target
//!    (`here.js.lsc`, not `here.native.lsc`).
//! 7. `tsc --strict` takes the page's declarations, and a `Pair` where a
//!    `Point` goes fails.
//! 8. The page carries one shaken runtime: under M2-size's 15 KB budget,
//!    and smaller than the two libraries built alone.
//! 9. The follow-ups of the first page-build change: a page leaves out each library's `main`
//!    unless other code calls it; a library named `lsc` beside an `lsc/`
//!    import fails the build; a declaration file linked to another fails
//!    it, in lsc and lsc2; and a library's `targets` and its `.js.lsc`
//!    files' `dom` are checked as a lone build checks them, and so are
//!    each library's read overrides, against its own list.

#[path = "support/chrome.rs"]
mod chrome;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/lsc2.rs"]
mod shared_lsc2;
#[path = "support/tsc.rs"]
mod tsc;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SHAPES: &str = "pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

pub interface Greeter:
  fn greet(self, name: str) -> str

pub struct Plain impl Greeter:
  prefix: str

  fn greet(self, name: str) -> str:
    self.prefix + name
";

const DRAW: &str = r#"import shapes

struct Pair:
  x: int in -1000..1000
  y: int in -1000..1000

pub fn point(x: int in -1000..1000, y: int in -1000..1000) -> shapes.Point:
  shapes.Point(x: x, y: y)

pub fn pair(x: int in -1000..1000, y: int in -1000..1000) -> Pair:
  Pair(x: x, y: y)

pub fn label(p: shapes.Point) -> str:
  "(" + p.x.text() + ", " + p.y.text() + ")"

pub fn greeter(prefix: str) -> shapes.Greeter:
  shapes.Plain(prefix: prefix) as shapes.Greeter

pub fn stamp[clock](label: str) -> str:
  f'${label} ${clock.nowMs() > 1_700_000_000_000}'

pub fn delete(s: str) -> str:
  s + "!"
"#;

const MEASURE: &str = r#"import shapes

pub fn sum(p: shapes.Point) -> int in -2000..2000:
  p.x + p.y

pub fn swapped(p: shapes.Point) -> shapes.Point:
  shapes.Point(x: p.y, y: p.x)

pub fn hello(g: shapes.Greeter) -> str:
  g.greet("x")

pub fn when[clock]() -> bool:
  clock.nowMs() > 1_700_000_000_000
"#;

/// The multi-build hint, which a brand miss at an export adds.
const HINT: &str = "; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`";

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A directory of the test's own, holding `files`.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("js_page_build").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

/// The `shapes`, `draw` and `measure` sources.
fn shapes_workspace(name: &str) -> PathBuf {
    workspace(
        name,
        &[("shapes/shapes.lsc", SHAPES), ("draw/draw.lsc", DRAW), ("measure/measure.lsc", MEASURE)],
    )
}

/// `lsc build --target <target> --dep shapes=shapes --page <out> draw
/// measure`, which must pass.
fn build_page(dir: &Path, target: &str, out: &str) {
    let built =
        lsc(dir, &["build", "--target", target, "--dep", "shapes=shapes", "--page", out, "draw", "measure"]);
    assert!(
        built.status.success(),
        "the page did not build:\n{}{}",
        text(&built.stdout),
        text(&built.stderr)
    );
}

/// A build that must fail, and its standard error.
fn refused(dir: &Path, args: &[&str]) -> String {
    let built = lsc(dir, args);
    assert!(!built.status.success(), "{args:?} built:\n{}", text(&built.stdout));
    assert_eq!(text(&built.stdout), "");
    text(&built.stderr)
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// Runs `script` as `host.mjs` in `dir` under node: its standard output,
/// after a check that it wrote nothing to standard error and exited 0.
fn node(dir: &Path, script: &str) -> String {
    std::fs::write(dir.join("host.mjs"), script).unwrap();
    let run = Command::new("node").arg("host.mjs").current_dir(dir).output().unwrap();
    assert_eq!(text(&run.stderr), "", "stdout:\n{}", text(&run.stdout));
    assert!(run.status.success(), "node exited with {:?}", run.status);
    text(&run.stdout)
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The host's body, shared by node and Chrome: `out(line)` records a line,
/// and `draw` and `measure` are the two facades.
const SHARE_BODY: &str = r#"const p = draw.point(3n, 4n);
out(p.$type + " " + measure.sum(p) + " " + draw.label(measure.swapped(p)));
out(draw.label(measure.Point({ x: 1n, y: 2n })) + " " + (draw.Point === measure.Point));
out(measure.hello(draw.greeter("hi ")) + " " + measure.hello({ greet: (n) => "js " + n }));
const c = draw.caps({ clock: true });
out(draw.stamp(c, "a") + " " + measure.when(c) + " " + (draw.caps === measure.caps));
out(draw.delete("x"));
"#;

const SHARE_EXPECTED: &str = "Point 7 (4, 3)
(1, 2) true
hi x js x
a true true true
x!
";

/// Acceptance: a struct, an interface handle and a capability object that
/// one library makes cross into the other's exports, under node, for each
/// target a page builds for. The page directory holds the page module, its
/// map and declarations, and a facade and declarations per library.
#[test]
fn values_cross_between_two_libraries_of_one_page_under_node() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    for target in ["js", "node"] {
        let dir = shapes_workspace(&format!("share_{target}"));
        build_page(&dir, target, "out");
        assert_eq!(
            names(&dir.join("out")),
            [
                "draw.d.mts",
                "draw.mjs",
                "lsc-page.d.mts",
                "lsc-page.mjs",
                "lsc-page.mjs.map",
                "measure.d.mts",
                "measure.mjs"
            ]
        );
        let host = format!(
            "import * as draw from \"./out/draw.mjs\";\nimport * as measure from \"./out/measure.mjs\";\nconst out = (line) => process.stdout.write(line + \"\\n\");\n{SHARE_BODY}"
        );
        assert_eq!(node(&dir, &host), SHARE_EXPECTED, "--target {target}");
    }
}

/// The page's one runtime keeps today's brand: a value that one
/// library could make or a host could write is refused where the other's
/// export takes a `Point`, with the multi-build hint, since a brand miss cannot tell
/// another build's value from any other object.
#[test]
fn a_value_cannot_forge_another_librarys_type() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = shapes_workspace("forge");
    build_page(&dir, "js", "out");
    let host = r#"import * as draw from "./out/draw.mjs";
import * as measure from "./out/measure.mjs";
const p = draw.point(3n, 4n);
const values = [
  ["pair", draw.pair(1n, 2n)],
  ["object", { x: 1n, y: 2n }],
  ["typed", { $type: "Point", x: 1n, y: 2n }],
  ["proxy", new Proxy(p, {})],
  ["heir", Object.create(p)],
];
for (const [what, v] of values) {
  try {
    console.log(what + " took " + measure.sum(v));
  } catch (e) {
    console.log(what + " " + e.constructor.name + " " + e.message);
  }
}
"#;
    let refusal = |what: &str| format!("{what} TypeError sum: p: expected a Point value{HINT}\n");
    let expected: String = ["pair", "object", "typed", "proxy", "heir"].iter().map(|w| refusal(w)).collect();
    assert_eq!(node(&dir, host), expected);
}

/// Two page builds are two runtimes. The second's exports refuse the
/// first's struct, handle and capability object with the hint, while a
/// primitive and a JS object still cross.
#[test]
fn a_second_page_builds_values_are_refused_with_the_hint() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = shapes_workspace("two_runtimes");
    build_page(&dir, "js", "out");
    build_page(&dir, "js", "out2");
    let host = r#"import * as draw from "./out/draw.mjs";
import * as other from "./out2/measure.mjs";
const tries = [
  ["struct", () => other.sum(draw.point(1n, 2n))],
  ["handle", () => other.hello(draw.greeter("a"))],
  ["caps", () => other.when(draw.caps({ clock: true }))],
  ["object", () => other.hello({ greet: (n) => "js " + n })],
  ["own", () => other.sum(other.Point({ x: 1n, y: 2n }))],
];
for (const [what, f] of tries) {
  try {
    console.log(what + " took " + f());
  } catch (e) {
    console.log(what + " " + e.constructor.name + " " + e.message);
  }
}
"#;
    let expected = format!(
        "struct TypeError sum: p: expected a Point value{HINT}
handle TypeError hello: g: expected a Greeter handle; a handle works only in the copy of the library that made it{HINT}
caps TypeError when: caps: expected a capability object from this library's `caps`; one works only in the copy of the library that made it{HINT}
object took js x
own took 3
"
    );
    assert_eq!(node(&dir, host), expected);
}

/// A facade checks the page module's `$build` at load, so a
/// facade of one build beside the page module of another (a stale file, or
/// two versions of the runtime) throws, even where every name it imports is
/// there.
#[test]
fn a_facade_beside_another_builds_page_module_throws_at_load() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = shapes_workspace("stale_facade");
    build_page(&dir, "js", "out");
    std::fs::write(dir.join("measure/measure.lsc"), format!("{MEASURE}\npub fn zero() -> int:\n  0\n"))
        .unwrap();
    build_page(&dir, "js", "v2");
    let page = std::fs::read_to_string(dir.join("out/lsc-page.mjs")).unwrap();
    let v2 = std::fs::read_to_string(dir.join("v2/lsc-page.mjs")).unwrap();
    assert_ne!(page, v2);
    // The first build's facade of the library that did not change, beside
    // the second build's page module.
    std::fs::copy(dir.join("out/draw.mjs"), dir.join("v2/draw.mjs")).unwrap();
    let host = r#"try {
  await import("./v2/measure.mjs");
  console.log("measure loads");
  await import("./v2/draw.mjs");
  console.log("draw loads");
} catch (e) {
  console.log(e.constructor.name + " " + e.message);
}
"#;
    assert_eq!(
        node(&dir, host),
        "measure loads\nError draw.mjs and lsc-page.mjs are from different builds: build them together\n"
    );
}

/// The page module exports each library's exports as
/// `$<lib>$<name>`, one `caps` and `$build`, and no runtime internal.
/// `$build` is the first 16 hex digits of the SHA-256 of the module's text
/// without its own line, which comes just before the map's comment.
#[test]
fn the_page_module_exports_no_runtime_internal() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = shapes_workspace("exports");
    build_page(&dir, "js", "out");
    let host = r#"import * as page from "./out/lsc-page.mjs";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
console.log(Object.keys(page).sort().join(" "));
const text = readFileSync("./out/lsc-page.mjs", "utf8");
const line = `export const $build = "${page.$build}";\n`;
const hash = createHash("sha256").update(text.replace(line, "")).digest("hex").slice(0, 16);
console.log(/^[0-9a-f]{16}$/.test(page.$build) + " " + (hash === page.$build));
console.log(text.endsWith(line + "//# sourceMappingURL=lsc-page.mjs.map\n"));
"#;
    assert_eq!(
        node(&dir, host),
        "$build $draw$Point $draw$delete $draw$greeter $draw$label $draw$pair $draw$point $draw$stamp \
         $measure$Point $measure$hello $measure$sum $measure$swapped $measure$when caps\ntrue true\ntrue\n"
    );
    let facade = std::fs::read_to_string(dir.join("out/draw.mjs")).unwrap();
    let build = facade.split('"').nth(3).unwrap();
    assert_eq!(
        facade,
        format!(
            "import {{ $build }} from \"./lsc-page.mjs\";\nif ($build !== \"{build}\") throw new Error(\"draw.mjs and lsc-page.mjs are from different builds: build them together\");\nexport {{ $draw$point as point, $draw$pair as pair, $draw$label as label, $draw$greeter as greeter, $draw$stamp as stamp, $draw$delete as delete, $draw$Point as Point, caps }} from \"./lsc-page.mjs\";\n"
        )
    );
}

/// A library `123` is `$123$greet` in the page module, and a library
/// `lsc` may export `build`, since no page export name has one `$`.
#[test]
fn libraries_named_123_and_lsc_build_and_load() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = workspace(
        "names",
        &[
            ("p/123.lsc", "pub fn greet(name: str) -> str:\n  \"hi \" + name\n"),
            ("p/lsc.lsc", "pub fn build(n: int in 0..10) -> int:\n  n + 1\n"),
        ],
    );
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "p/123.lsc", "p/lsc.lsc"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let host = r#"import { greet } from "./out/123.mjs";
import { build } from "./out/lsc.mjs";
import * as page from "./out/lsc-page.mjs";
console.log(greet("a") + " " + build(1n) + " " + Object.keys(page).sort().join(" "));
"#;
    assert_eq!(node(&dir, host), "hi a 2 $123$greet $build $lsc$build\n");
}

/// Two exported types of one shown name fail the build, as `$type` and
/// TypeScript could not tell them apart, whether the libraries' roots or
/// two packages declare them.
#[test]
fn two_exported_structs_of_one_name_fail_the_build() {
    let point = "pub struct Point:\n  x: int in 0..10\n";
    let roots = workspace(
        "same_name_roots",
        &[
            ("a/a.lsc", &format!("{point}\npub fn make() -> Point:\n  Point(x: 1)\n")),
            ("b/b.lsc", &format!("{point}\npub fn make() -> Point:\n  Point(x: 2)\n")),
        ],
    );
    let stderr = refused(&roots, &["build", "--target", "js", "--page", "out", "a", "b"]);
    // The worklist takes the last struct named first.
    let shared =
        "which share the name `Point` on the page: rename one, or move it to a package both libraries import";
    assert!(
        stderr.starts_with(&format!(
            "a/a.lsc:4:5: error: exporting structs `b.Point` and `a.Point`, {shared}\n"
        )),
        "{stderr}"
    );
    assert!(!roots.join("out").exists(), "a refused build wrote its directory");
    let packages = workspace(
        "same_name_packages",
        &[
            ("p1/p1.lsc", point),
            ("p2/p2.lsc", point),
            ("a/a.lsc", "import p1\n\npub fn make() -> p1.Point:\n  p1.Point(x: 1)\n"),
            ("b/b.lsc", "import p2\n\npub fn take(p: p2.Point) -> int:\n  p.x\n"),
        ],
    );
    let stderr = refused(
        &packages,
        &["build", "--target", "js", "--dep", "p1=p1", "--dep", "p2=p2", "--page", "out", "a", "b"],
    );
    assert!(
        stderr.contains(&format!(": error: exporting structs `p2.Point` and `p1.Point`, {shared}\n")),
        "{stderr}"
    );
}

/// A library's name is letters, digits and `_`, and no two differ only
/// in case, since each names a facade file.
#[test]
fn library_names_that_cannot_be_facades_fail_the_build() {
    let lib = "pub fn one() -> int:\n  1\n";
    let dir = workspace("bad_names", &[("x/Ot.lsc", lib), ("y/ot.lsc", lib), ("my-lib.lsc", lib)]);
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "x/Ot.lsc", "y/ot.lsc"]);
    assert_eq!(
        stderr,
        "error: the libraries `x/Ot.lsc` and `y/ot.lsc` would be `Ot` and `ot` on the page, one name without case: each has a facade `<name>.mjs`, and on macOS and Windows one would overwrite the other; rename one\n"
    );
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "my-lib.lsc"]);
    assert_eq!(
        stderr,
        "error: the library `my-lib.lsc` would be `my-lib` on the page, and a library's name there is letters, digits and `_`, since it names `my-lib.mjs` and its exports: rename the file or directory\n"
    );
    assert!(!dir.join("out").exists());
}

/// A library's `pub fn Point` beside the constructor of a `pub
/// struct Point` its exports reach, from a package, would both be
/// `$draw$Point` in the page module and `Point` in the facade, and node
/// refuses a module that exports a name twice. So the build fails and
/// names both; with the function renamed the page builds and loads.
#[test]
fn a_function_named_as_a_reached_constructor_fails_the_build() {
    let shapes = "pub struct Point:\n  x: int in 0..10\n";
    let draw = |name: &str| {
        format!("import shapes\n\npub fn {name}(x: int in 0..10) -> shapes.Point:\n  shapes.Point(x: x)\n")
    };
    let dir = workspace(
        "fn_and_constructor",
        &[("shapes/shapes.lsc", shapes), ("draw/draw.lsc", &draw("Point")), ("ok/draw.lsc", &draw("point"))],
    );
    let stderr =
        refused(&dir, &["build", "--target", "js", "--dep", "shapes=shapes", "--page", "out", "draw"]);
    assert!(
        stderr.starts_with(
            "draw/draw.lsc:3:5: error: `pub fn Point` and the constructor of the struct `shapes.Point` would both be `Point` in `draw.mjs`: rename the function\n"
        ),
        "{stderr}"
    );
    assert!(!dir.join("out").exists(), "a refused build wrote its directory");
    let built =
        lsc(&dir, &["build", "--target", "js", "--dep", "shapes=shapes", "--page", "out", "ok/draw.lsc"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    if !node_available() {
        eprintln!("skipping the load: `node` is not on PATH");
        return;
    }
    let host = r#"import { point, Point } from "./out/draw.mjs";
console.log(point(1n).x + " " + Point({ x: 2n }).x);
"#;
    assert_eq!(node(&dir, host), "1 2\n");
}

/// A package two libraries reach is linked once, so both must select
/// one package by its name: two directories under one name fail the build.
#[test]
fn two_selections_of_one_package_fail_the_build() {
    let manifest = |name: &str, deps: &str| {
        format!("Package(\n  name: \"pacific/{name}\"\n  version: \"0.1.0\"\n{deps})\n")
    };
    let dep = "  deps: [Dep(name: \"shapes\", path: \"../{}\")]\n";
    let dir = workspace(
        "two_selections",
        &[
            ("a/package.lsc", &manifest("alpha", &dep.replace("{}", "s1"))),
            ("a/a.lsc", "import shapes\n\npub fn one() -> int:\n  shapes.one()\n"),
            ("b/package.lsc", &manifest("beta", &dep.replace("{}", "s2"))),
            ("b/b.lsc", "import shapes\n\npub fn one() -> int:\n  shapes.one()\n"),
            ("s1/package.lsc", &manifest("shapes", "")),
            ("s1/shapes.lsc", "pub fn one() -> int:\n  1\n"),
            ("s2/package.lsc", &manifest("shapes", "")),
            ("s2/shapes.lsc", "pub fn one() -> int:\n  2\n"),
        ],
    );
    for lib in ["a", "b"] {
        let locked = lsc(&dir, &["pkg", "lock", lib]);
        assert!(locked.status.success(), "lsc pkg lock {lib}: {}", text(&locked.stderr));
    }
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "a", "b"]);
    let canonical = |d: &str| std::fs::canonicalize(dir.join(d)).unwrap().display().to_string();
    assert_eq!(
        stderr,
        format!(
            "error: the libraries `a` and `b` both reach a package `pacific/shapes`, the first in `{}` and the second in `{}`: a page build links each package once, so make both use one\n",
            canonical("s1"),
            canonical("s2")
        )
    );
}

/// A page reads each library as a lone build of its target does: M6 U1's
/// `here.js.lsc`, not `here.native.lsc`, for `--target js` and `node`.
#[test]
fn a_page_build_reads_each_librarys_files_for_its_target() {
    let dir = workspace(
        "targets",
        &[
            ("pick/pick.lsc", "pub fn where() -> str:\n  here()\n"),
            ("pick/here.js.lsc", "fn here() -> str:\n  \"js\"\n"),
            ("pick/here.native.lsc", "fn here() -> str:\n  \"native\"\n"),
        ],
    );
    for target in ["js", "node"] {
        let out = format!("out-{target}");
        let built = lsc(&dir, &["build", "--target", target, "--page", &out, "pick"]);
        assert!(built.status.success(), "{target}: {}", text(&built.stderr));
        if node_available() {
            let host = format!("import * as pick from \"./{out}/pick.mjs\";\nconsole.log(pick.where());\n");
            assert_eq!(node(&dir, &host), "js\n", "{target}");
        }
    }
}

/// A library whose `trail()` gives an error's trace, its places, so its
/// page module holds the places of `name`'s file (the error-trace design).
fn trail_library(name: &str) -> String {
    let oops = format!("{}Oops", name[..1].to_uppercase() + &name[1..]);
    format!(
        "error struct {oops}:\n  message: str\n\nfn fails() -> null | {oops}:\n  {oops}(message: \"{name}\")\n\n\
         fn passes() -> null | {oops}:\n  fails()!\n  null\n\npub fn trail() -> List<str>:\n  r = passes()\n  \
         if r is {oops}: return r.trace()\n  []\n"
    )
}

/// A page of several libraries has no one program folder, so its traces
/// name every file as written, whatever the libraries' order; a page of
/// one library names its files from that library's folder, as its lone
/// build does (the error-trace design; docs/reference.md, "Error
/// traces", item 1).
#[test]
fn a_page_names_its_files_whatever_the_libraries_order() {
    let dir = workspace(
        "trace-places",
        &[("alpha/alpha.lsc", &trail_library("alpha")), ("beta/beta.lsc", &trail_library("beta"))],
    );
    for (out, libs) in [("out-ab", ["alpha", "beta"]), ("out-ba", ["beta", "alpha"])] {
        let built = lsc(&dir, &["build", "--target", "node", "--page", out, libs[0], libs[1]]);
        assert!(built.status.success(), "{libs:?}: {}", text(&built.stderr));
        let module = std::fs::read_to_string(dir.join(out).join("lsc-page.mjs")).unwrap();
        for file in ["alpha/alpha.lsc:", "beta/beta.lsc:"] {
            assert!(module.contains(&format!("({file}")), "{libs:?}: the page names no `({file}`");
        }
        for file in ["(alpha.lsc:", "(beta.lsc:"] {
            assert!(!module.contains(file), "{libs:?}: the page names `{file}`, from one library's folder");
        }
        if node_available() {
            let host = format!(
                "import * as alpha from \"./{out}/alpha.mjs\";\nimport * as beta from \"./{out}/beta.mjs\";\n\
                 console.log(alpha.trail().join(\" \"));\nconsole.log(beta.trail().join(\" \"));\n"
            );
            let shown = node(&dir, &host);
            assert!(
                shown.contains("(alpha/alpha.lsc:") && shown.contains("(beta/beta.lsc:"),
                "{libs:?}: {shown}"
            );
        }
    }
    let built = lsc(&dir, &["build", "--target", "node", "--page", "out-a", "alpha"]);
    assert!(built.status.success(), "alpha alone: {}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("out-a").join("lsc-page.mjs")).unwrap();
    assert!(module.contains("(alpha.lsc:"), "alpha alone: the page names no `(alpha.lsc:`");
}

/// A page of several libraries names a folder dependency given by an
/// absolute path by its name, `gamma/gamma.lsc`, never by the host path
/// (node_build.lsc, `callerFiles`). `--absolute-source-paths` is
/// a native build's: a JS target refuses it by name.
#[test]
fn a_page_names_an_absolute_dep_by_its_name() {
    let dir = workspace(
        "absolute-dep-places",
        &[
            ("elsewhere/gamma/gamma.lsc", &trail_library("gamma")),
            ("alpha/alpha.lsc", "import gamma\n\npub fn trail() -> List<str>:\n  gamma.trail()\n"),
            ("beta/beta.lsc", &trail_library("beta")),
        ],
    );
    let dep = format!("gamma={}", dir.join("elsewhere/gamma").display());
    let built = lsc(&dir, &["build", "--target", "node", "--dep", &dep, "--page", "out", "alpha", "beta"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("out").join("lsc-page.mjs")).unwrap();
    assert!(module.contains("(gamma/gamma.lsc:"), "the page names no `(gamma/gamma.lsc:`");
    let host = dir.join("elsewhere").display().to_string();
    assert!(!module.contains(&host), "the page holds the host path {host}");
    let stderr =
        refused(&dir, &["build", "--target", "node", "--absolute-source-paths", "--page", "out2", "beta"]);
    assert!(
        stderr.contains("`--absolute-source-paths` keeps a folder dependency's host paths in a native build"),
        "{stderr}"
    );
}

/// The first line of `stderr`.
fn first_line(stderr: &str) -> &str {
    stderr.lines().next().unwrap_or("")
}

/// A catalog's read-overrides list that lists `op` as `read`.
fn listing(op: &str) -> String {
    format!(
        "[[override]]\nop = \"{op}\"\neffects = \"read\"\nreview = \"https://forge.example.com/org/repo/pulls/1\"\n"
    )
}

/// A page checks each
/// library's read overrides as its lone build does, against its own
/// list, in its words. `rates`, a package that `d`, `e`, `f` and `g` (a
/// directory) import, has a read override, so each of their lists must
/// list `rates.rate`, and its own lists `rate` when it is a page library;
/// `b`'s lists one it does not reach. `quotes`, which `c` imports, has an
/// override that names a scope only `rates` declares: on the page the
/// catalog's checks pass, but `c` alone fails them, and so does the page.
#[test]
fn a_page_checks_each_librarys_read_overrides_as_its_lone_build_does() {
    let rated = "scopes:\n  Scope(\"orders:read\", class: read)\n\n/// A shipping rate from the carrier.\n/// when: You need a rate before the customer confirms the cart.\n@op(scope: \"orders:read\", effects: read, reviewed: \"calls one fixed carrier host with GET only\")\npub fn rate[net](sku: str) -> int:\n  sku.length()\n";
    let rates = format!("{rated}\npub fn label() -> str:\n  \"rates\"\n");
    let quotes = "/// A quote from the carrier.\n/// when: You need a quote before the customer confirms the cart.\n@op(scope: \"orders:read\", effects: read, reviewed: \"calls one fixed carrier host with GET only\")\npub fn quote[net](sku: str) -> int:\n  sku.length()\n\npub fn hello() -> str:\n  \"quotes\"\n";
    let user = |name: &str, package: &str, call: &str| {
        format!("import {package}\n\npub fn {name}Label() -> str:\n  {package}.{call}()\n")
    };
    let (d, e, f, c) = (
        user("d", "rates", "label"),
        user("e", "rates", "label"),
        user("f", "rates", "label"),
        user("c", "quotes", "hello"),
    );
    let (rates_listed, quotes_listed) = (listing("rates.rate"), listing("quotes.quote"));
    let dir = workspace(
        "overrides",
        &[
            ("r/rated.lsc", rated),
            ("rates/rates.lsc", &rates),
            ("quotes/quotes.lsc", quotes),
            ("d/d.lsc", &d),
            ("d/catalog-read-overrides.toml", &rates_listed),
            ("e/e.lsc", &e),
            ("f/f.lsc", &f),
            ("f/catalog-read-overrides.toml", &rates_listed),
            ("b/b.lsc", "pub fn two() -> int:\n  2\n"),
            ("b/catalog-read-overrides.toml", &listing("rate")),
            ("c/c.lsc", &c),
            ("c/catalog-read-overrides.toml", &quotes_listed),
            ("rates/catalog-read-overrides.toml", &listing("rate")),
            ("g/g.lsc", &user("g", "rates", "label")),
            ("g/catalog-read-overrides.toml", &rates_listed),
        ],
    );
    // `rates` as a page library, named another way than `e`'s `--dep`
    // names it: the page links it once, and checks `e` too.
    let rates_dir = dir.join("rates").display().to_string();
    let deps = ["--dep", "rates=rates", "--dep", "quotes=quotes"];
    let page = |out: &str, libs: &[&str]| {
        let mut args = vec!["build", "--target", "js"];
        args.extend(deps);
        args.extend(["--page", out]);
        args.extend(libs);
        args.into_iter().map(String::from).collect::<Vec<_>>()
    };
    let alone = |lib: &str| {
        let mut args = vec!["build", "--target", "js"];
        args.extend(deps);
        args.extend(["-o", "alone/lib", lib]);
        args.into_iter().map(String::from).collect::<Vec<_>>()
    };
    fn strs(args: &[String]) -> Vec<&str> {
        args.iter().map(String::as_str).collect()
    }
    // Each library whose lone build fails fails the page with the lone
    // build's first line: a root override with no list; `e`, which
    // reaches `rates.rate` and has no list; `b`, whose list names an
    // override it does not reach; `c`, whose override's scope only
    // `rates` declares; `e` beside `rates` as a page library, which
    // passes its own list.
    for (libs, lib, wanted) in [
        (
            &["r/rated.lsc"][..],
            "r/rated.lsc",
            "has a read override, and `r/catalog-read-overrides.toml` does not list it",
        ),
        (
            &["d/d.lsc", "e/e.lsc"][..],
            "e/e.lsc",
            "has a read override, and `e/catalog-read-overrides.toml` does not list it",
        ),
        (
            &["f/f.lsc", "b/b.lsc"][..],
            "b/b.lsc",
            "b/catalog-read-overrides.toml:1: `rate` has no read override in the program: remove the entry",
        ),
        (
            &["d/d.lsc", "c/c.lsc"][..],
            "c/c.lsc",
            "names scope `orders:read`, which no `scopes:` block declares",
        ),
        (
            &[rates_dir.as_str(), "e/e.lsc"][..],
            "e/e.lsc",
            "has a read override, and `e/catalog-read-overrides.toml` does not list it",
        ),
    ] {
        let lone = refused(&dir, &strs(&alone(lib)));
        assert!(first_line(&lone).contains(wanted), "{lib} alone: {lone}");
        let stderr = refused(&dir, &strs(&page("out", libs)));
        assert_eq!(first_line(&stderr), first_line(&lone), "{libs:?}: {stderr}");
        assert!(!dir.join("out").exists(), "{libs:?}");
    }
    // Where each list lists what its library reaches, the page builds, and
    // so does each library alone.
    std::fs::create_dir_all(dir.join("alone")).unwrap();
    for lib in ["d/d.lsc", "f/f.lsc", "g"] {
        let built = lsc(&dir, &strs(&alone(lib)));
        assert!(built.status.success(), "{lib} alone: {}", text(&built.stderr));
    }
    let built = lsc(&dir, &strs(&page("out", &["d/d.lsc", "f/f.lsc", "g"])));
    assert!(built.status.success(), "{}", text(&built.stderr));
    if node_available() {
        let host = "import * as d from \"./out/d.mjs\";\nimport * as f from \"./out/f.mjs\";\nimport * as g from \"./out/g.mjs\";\nconsole.log(d.dLabel(), f.fLabel(), g.gLabel());\n";
        assert_eq!(node(&dir, host), "rates rates rates\n");
    }
}

/// What a lone build refuses, a page build refuses: an export of a hidden
/// module's struct (`Rng`), whose fields only its own module reads or
/// writes.
#[test]
fn a_page_build_refuses_a_hidden_modules_struct() {
    let roll = "pub fn roll(seed: int) -> Rng:\n  random.seeded(seed)\n";
    let dir = workspace("refusals", &[("roll.lsc", roll)]);
    let alone = refused(&dir, &["build", "--target", "js", "-o", "alone/roll", "roll.lsc"]);
    assert!(alone.contains("from another module"), "{alone}");
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "roll.lsc"]);
    assert!(stderr.contains("from another module"), "{stderr}");
    assert!(!dir.join("out").exists());
}

/// The flags a page build refuses, each saying what to write instead.
#[test]
fn a_page_build_refuses_what_it_cannot_write() {
    let dir = workspace("flags", &[("a.lsc", "pub fn one() -> int:\n  1\n")]);
    let cases: [(&[&str], &str); 5] = [
        (
            &["build", "--page", "out", "a.lsc"],
            "`--page` builds JS libraries for one page: use it with `--target js` (or `--target node`)",
        ),
        (
            &["build", "--target", "js", "--page", "out", "a.lsc", "-o", "x"],
            "a page build writes `lsc-page.mjs` and each library's `<lib>.mjs` into its `--page` directory: remove `-o`",
        ),
        (
            &["build", "--target", "node", "--main", "--page", "out", "a.lsc"],
            "`--page` builds libraries for one page, which never run `main`: remove `--main`",
        ),
        (
            &["build", "--target", "js", "--page", "out"],
            "a page build needs its libraries: `lsc build --target js --page <dir> <lib>...`",
        ),
        (&["build", "--target", "js", "--page", "a", "--page", "b", "a.lsc"], "`--page` is given twice"),
    ];
    for (args, message) in cases {
        assert_eq!(refused(&dir, args), format!("error: {message}\n"), "{args:?}");
    }
}

/// The acceptance of the declarations: `tsc --strict` takes a host that
/// passes `draw`'s `Point` to `measure` and reads `$type`, in node's module
/// resolution and a bundler's, and refuses `draw`'s `Pair` where `measure`
/// takes a `Point`.
#[test]
fn typescript_checks_a_host_of_the_page() {
    let Some(tsc) = tsc::tsc() else {
        return;
    };
    let dir = shapes_workspace("tsc");
    build_page(&dir, "js", "out");
    std::fs::write(
        dir.join("app.mts"),
        r#"import { point, label, greeter, stamp, caps, Point, type Greeter } from "./out/draw.mjs";
import { sum, swapped, hello, when, type Point as MPoint } from "./out/measure.mjs";
const p: Point = point(3n, 4n);
const q: MPoint = swapped(p);
const s: bigint = sum(q);
const t: string = label(Point({ x: 1n, y: 2n }));
const k: "Point" = p.$type;
const g: Greeter = greeter("a");
const h: string = hello(g) + hello({ greet: (n: string) => n });
const w: boolean = when(caps({ clock: true })) && stamp(caps({ clock: true }), "b") !== "";
export { s, t, k, h, w };
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("bad.mts"),
        "import { pair } from \"./out/draw.mjs\";\nimport { sum } from \"./out/measure.mjs\";\nsum(pair(1n, 2n));\n",
    )
    .unwrap();
    let run = |module: &[&str], file: &str| {
        Command::new(&tsc)
            .args(["--strict", "--noEmit", "--target", "es2022"])
            .args(module)
            .arg(file)
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    for module in [&["--module", "nodenext"][..], &["--module", "esnext", "--moduleResolution", "bundler"]] {
        let good = run(module, "app.mts");
        assert!(good.status.success(), "{module:?}: {}{}", text(&good.stdout), text(&good.stderr));
        let bad = run(module, "bad.mts");
        assert!(!bad.status.success(), "{module:?}: tsc took a `Pair` for a `Point`");
        assert!(text(&bad.stdout).contains("error TS2345"), "{module:?}: {}", text(&bad.stdout));
    }
}

/// In Chrome: the body's lines go into the DOM as the hex of their UTF-8
/// bytes (tests/support/chrome.rs, `page_output`).
const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>two libraries on one page</title>
<pre id="out">lsc-none</pre>
<script type="module">
import * as draw from "./out/draw.mjs";
import * as measure from "./out/measure.mjs";
const lines = [];
const out = (line) => lines.push(line);
const done = (marker, text) => {
  document.getElementById("out").textContent = marker + text + ":lsc-end";
};
try {
@BODY@  let hex = "";
  for (const b of new TextEncoder().encode(lines.join("\n") + "\n")) {
    hex += b.toString(16).padStart(2, "0");
  }
  done("lsc-out:", hex);
} catch (e) {
  done("lsc-error:", lines.join("\n") + "\n" + String((e && e.stack) || e));
}
</script>
"#;

/// The acceptance test in a browser: the page imports both facades, and
/// `draw`'s values cross into `measure`'s exports, as under node.
#[test]
fn values_cross_between_two_libraries_of_one_page_in_headless_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the page build's browser test is skipped");
        return;
    };
    let dir = shapes_workspace("chrome");
    build_page(&dir, "js", "out");
    std::fs::write(dir.join("page.html"), PAGE.replace("@BODY@", SHARE_BODY)).unwrap();
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = text(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!("Chrome ({:?}) gave no output: {e}\nstderr:\n{}", run.status, text(&run.stderr))
    });
    assert_eq!(String::from_utf8(output).unwrap(), SHARE_EXPECTED);
}

/// `bytes` gzipped as `gzip -9` gzips it.
fn gzipped(bytes: &[u8]) -> usize {
    let mut child = Command::new("gzip")
        .args(["-9", "-c", "-n"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("gzip runs");
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    out.stdout.len()
}

/// The page carries one runtime, shaken once over both
/// libraries' code, so two small libraries' page stays within M2-size's
/// 15 KB budget for one small library (tests/node_library_size.rs), and is
/// smaller than the two built alone. The sizes are printed
/// (`--nocapture`).
#[test]
fn the_page_carries_one_shaken_runtime() {
    const BUDGET: usize = 15_000;
    let dir = workspace(
        "size",
        &[
            ("add/add.lsc", "pub fn add(a: int in 0..1000, b: int in 0..1000) -> int:\n  a + b\n"),
            (
                "shout/shout.lsc",
                "pub fn shout(s: str) -> str:\n  s + \"!\"\n\npub fn twice(s: str) -> List<str>:\n  [s, s]\n",
            ),
        ],
    );
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "add", "shout"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    std::fs::create_dir_all(dir.join("alone")).unwrap();
    let mut alone = 0;
    for lib in ["add", "shout"] {
        let built = lsc(&dir, &["build", "--target", "js", lib, "-o", &format!("alone/{lib}")]);
        assert!(built.status.success(), "{lib}: {}", text(&built.stderr));
        alone += gzipped(&std::fs::read(dir.join(format!("alone/{lib}.mjs"))).unwrap());
    }
    let page = std::fs::read(dir.join("out/lsc-page.mjs")).unwrap();
    let gz = gzipped(&page);
    println!(
        "page: {} bytes raw, {gz} bytes gzipped; the two libraries alone: {alone} bytes gzipped",
        page.len()
    );
    assert!(gz <= BUDGET, "the page is {gz} bytes gzipped, over the {BUDGET}-byte budget");
    assert!(gz < alone, "the page ({gz} bytes gzipped) is no smaller than the two libraries alone ({alone})");
}

/// A page never runs a library's `main`, so it leaves each
/// one out, as a lone library build does, unless other code calls it: `a`'s
/// is gone, and `b`'s stays for its export `run`.
#[test]
fn a_page_leaves_out_each_librarys_main() {
    let dir = workspace(
        "mains",
        &[
            ("a.lsc", "pub fn one() -> int:\n  1\n\nfn main[log]():\n  _ <= log.out(\"a main ran\")\n"),
            ("b.lsc", "pub fn run() -> int:\n  main()\n  2\n\nfn main():\n  x = 1\n"),
        ],
    );
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "a.lsc", "b.lsc"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let page = std::fs::read_to_string(dir.join("out/lsc-page.mjs")).unwrap();
    assert!(!page.contains("a main ran") && !page.contains("$f_a_mmain"), "a's main is on the page:\n{page}");
    assert!(
        page.contains("function $f_b_mmain("),
        "b's main, which `run` calls, is not on the page:\n{page}"
    );
    if !node_available() {
        eprintln!("skipping the load: `node` is not on PATH");
        return;
    }
    let host = r#"import { one } from "./out/a.mjs";
import { run } from "./out/b.mjs";
console.log(one() + " " + run());
"#;
    assert_eq!(node(&dir, host), "1 2\n");
}

/// A library without a package.lsc links as the package of
/// its name, and `lsc/` imports name the package `lsc`, so a library named
/// `lsc` beside one fails the build and says what to rename. Alone it
/// builds (`libraries_named_123_and_lsc_build_and_load`).
#[test]
fn a_library_named_lsc_beside_an_lsc_import_fails_the_build() {
    let user = "import lsc/sha256\n\npub fn digest(s: str) -> str:\n  sha256.sha256Hex(s.bytes())\n";
    let dir = workspace(
        "lsc_beside_lsc",
        &[("p/lsc.lsc", "pub fn build(n: int in 0..10) -> int:\n  n + 1\n"), ("q/user.lsc", user)],
    );
    let expected = |by: &str| {
        format!(
            "error: the library `p/lsc.lsc` would be the package `lsc` on the page, which `lsc/` imports name, and `{by}` has one: rename the file or directory\n"
        )
    };
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "p/lsc.lsc", "q/user.lsc"]);
    assert_eq!(stderr, expected("q/user.lsc"));
    let stderr = refused(&dir, &["build", "--target", "js", "--page", "out", "q/user.lsc", "p/lsc.lsc"]);
    assert_eq!(stderr, expected("q/user.lsc"));
    assert!(!dir.join("out").exists());
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "q/user.lsc"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
}

/// A page writes several declaration files, so it reads them
/// back as it reads back its modules and map. Here `draw.d.mts` is a link
/// to `lsc-page.d.mts`, dangling before the build, so the facade's
/// declarations replace the page's: lsc and lsc2 both fail the build.
#[test]
fn a_declaration_file_linked_to_another_fails_the_build() {
    let dir = shapes_workspace("linked_dts");
    let compilers =
        [("lsc", PathBuf::from(lsc_test_compiler::path())), ("lsc2", shared_lsc2::lsc2().to_path_buf())];
    for (name, compiler) in compilers {
        let out = dir.join("out");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        std::os::unix::fs::symlink("lsc-page.d.mts", out.join("draw.d.mts")).unwrap();
        let run = Command::new(compiler)
            .args(["build", "--target", "js", "--dep", "shapes=shapes", "--page", "out", "draw", "measure"])
            .current_dir(&dir)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .output()
            .unwrap();
        assert!(!run.status.success(), "{name} wrote a facade's declarations over the page's and passed");
        assert_eq!(
            text(&run.stderr),
            "error: out/lsc-page.d.mts is not what this build wrote: two of its outputs (`.mjs`, `.mjs.map`, `.d.mts`) are links to one file; remove the link, or pass another `--page` directory\n",
            "{name}"
        );
    }
}

/// A page output the build writes but cannot read back is a read
/// error, not two linked outputs. Here `out/lsc-page.d.mts` is write-only
/// (mode 0200) before the build, in lsc and lsc2. Skipped where the mode
/// does not stop a read (as root).
#[test]
fn a_page_output_that_cannot_be_read_back_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let dir = shapes_workspace("write_only_dts");
    let compilers =
        [("lsc", PathBuf::from(lsc_test_compiler::path())), ("lsc2", shared_lsc2::lsc2().to_path_buf())];
    for (name, compiler) in compilers {
        let out = dir.join("out");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let dts = out.join("lsc-page.d.mts");
        std::fs::write(&dts, "").unwrap();
        std::fs::set_permissions(&dts, std::fs::Permissions::from_mode(0o200)).unwrap();
        if std::fs::read(&dts).is_ok() {
            eprintln!("skipping: a write-only file reads here");
            return;
        }
        let run = Command::new(compiler)
            .args(["build", "--target", "js", "--dep", "shapes=shapes", "--page", "out", "draw", "measure"])
            .current_dir(&dir)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .output()
            .unwrap();
        let stderr = text(&run.stderr);
        assert!(!run.status.success(), "{name} passed without reading out/lsc-page.d.mts back");
        assert!(
            stderr.starts_with("error: cannot read back out/lsc-page.d.mts: "),
            "{name} failed otherwise:\n{stderr}"
        );
        assert!(!stderr.contains("is not what this build wrote"), "{name} blamed a link:\n{stderr}");
        let mode = std::fs::metadata(&dts).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o200, "{name} replaced out/lsc-page.d.mts");
    }
}

/// A library's files and its package.lsc's `targets` are
/// checked in a page as in a lone build. A `.js.lsc` file that lists `dom`
/// is refused for every JS target; a package that lists `targets: [js]`
/// builds into a `--target js` page and loads, and a `--target node` page
/// refuses it.
#[test]
fn a_page_checks_each_librarys_targets_and_dom() {
    let dir = workspace(
        "targets_and_dom",
        &[
            ("app/app.lsc", "pub fn one() -> int:\n  1\n"),
            ("app/view.js.lsc", "fn show[dom](t: str):\n  dom.writeText(t)\n"),
            ("pkg/package.lsc", "Package(name: \"demo/pkg\", version: \"0.1.0\", targets: [js])\n"),
            ("pkg/pkg.lsc", "pub fn two() -> int:\n  2\n"),
        ],
    );
    for target in ["js", "node"] {
        let stderr = refused(&dir, &["build", "--target", target, "--page", "out", "app"]);
        assert!(
            stderr.starts_with(
                "app/view.js.lsc:1:1: error: `view.js.lsc` builds for every JS target, and target `js` has no `dom`, which `show` lists: rename the file `view.dom.lsc`"
            ),
            "--target {target}: {stderr}"
        );
    }
    assert!(!dir.join("out").exists());
    let stderr = refused(&dir, &["build", "--target", "node", "--page", "out", "pkg"]);
    assert_eq!(
        stderr,
        "error: pkg/package.lsc lists the targets `js`, and this build is for target `node`: add `node` to its `targets`, or build for a target it lists\n"
    );
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "pkg"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(
        names(&dir.join("out")),
        ["lsc-page.d.mts", "lsc-page.mjs", "lsc-page.mjs.map", "pkg.d.mts", "pkg.mjs"]
    );
    if !node_available() {
        eprintln!("skipping the load: `node` is not on PATH");
        return;
    }
    assert_eq!(node(&dir, "import { two } from \"./out/pkg.mjs\";\nconsole.log(String(two()));\n"), "2\n");
}

/// On a page build: the
/// page takes each package's withheld capabilities from its own package
/// set (page.lsc, `withPackageFacts`). A library whose dependency
/// declares `log?` and is granted none calls it, holding `log` itself:
/// the dependency's check reads absent; granted `log?`, present. Under
/// node, for each target a page builds for.
#[test]
fn a_page_librarys_dependency_never_given_an_optional_capability_holds_none() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let cases = [("withheld", "", "absent\n"), ("granted", ", grant: [log?]", "present\n")];
    for (name, grant, want) in cases {
        let manifest = OPTIONAL_APP_MANIFEST.replace("@GRANT@", grant);
        for target in ["js", "node"] {
            let dir = workspace(
                &format!("optional_{name}_{target}"),
                &[
                    ("app/package.lsc", &manifest),
                    ("app/app.lsc", OPTIONAL_APP),
                    ("store/package.lsc", OPTIONAL_STORE_MANIFEST),
                    ("store/store.lsc", OPTIONAL_STORE),
                ],
            );
            let lock = lsc(&dir, &["pkg", "lock", "app"]);
            assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
            let built = lsc(&dir, &["build", "--target", target, "--page", "out", "app"]);
            assert!(
                built.status.success(),
                "{name} {target}: {}{}",
                text(&built.stdout),
                text(&built.stderr)
            );
            assert_eq!(node(&dir, OPTIONAL_HOST), want, "{name}, --target {target}");
        }
    }
}

/// The page test's sources: `@GRANT@` is the app's grant to `store`.
const OPTIONAL_APP_MANIFEST: &str = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"store\", path: \"../store\"@GRANT@)]
)
";

const OPTIONAL_APP: &str = "import store

pub fn probe[log]() -> str:
  store.say()
";

const OPTIONAL_STORE_MANIFEST: &str = "Package(
  name: \"pacific/store\"
  version: \"0.1.0\"
  capabilities: [log?]
)
";

const OPTIONAL_STORE: &str = "pub fn say[log?]() -> str:
  if log != null: return \"present\"
  \"absent\"
";

const OPTIONAL_HOST: &str = "import * as app from \"./out/app.mjs\";
process.stdout.write(app.probe(app.caps({ log: true })) + \"\\n\");
";
