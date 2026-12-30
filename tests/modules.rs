//! P0: modules and `import`.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("modules").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

const FRAMES: &str = "pub struct Purchase:
  id: int in 0..1000
  note: str

pub fn total(a: Purchase, b: Purchase) -> int: a.id + b.id

pub fn double(o: Purchase) -> int: o.id * 2
";

const HTTP: &str = "pub fn status() -> int: helper() + 200

fn helper() -> int in 0..10: 1

pub struct Request:
  path: str

pub fn describe(r: Request) -> str: r.path
";

const ROUTER: &str = "pub fn route(n: int in 0..10) -> int: n + 1\n";

#[test]
fn modules_of_the_package_and_of_a_dependency() {
    let dir = workspace(
        "two-packages",
        &[
            (
                "app/main.lsc",
                "import frames
import frames.{Purchase}
import http
import http/router as r

fn main[log]():
  o = Purchase(id: 7, note: \"paid\")
  p = frames.Purchase(id: 8, note: \"x\")
  print(frames.total(o, p))
  print(o.double())
  print(http.status())
  print(r.route(3))
  req = http.Request(path: \"/orders\")
  print(http.describe(req))
",
            ),
            ("app/frames/order.lsc", FRAMES),
            ("http/lib.lsc", HTTP),
            ("http/router/r.lsc", ROUTER),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "http=http"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "15\n14\n201\n4\n/orders\n");
    let output = lsc(&dir, &["check", "--dev", "app", "--dep", "http=http"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn a_type_from_another_module_in_a_signature() {
    let dir = workspace(
        "types",
        &[
            (
                "main.lsc",
                "import frames

fn first(o: frames.Purchase) -> int: o.id

fn main[log]():
  xs: List<frames.Purchase> = [frames.Purchase(id: 3, note: \"a\")]
  for o in xs:
    print(first(o))
    if o is frames.Purchase:
      print(1)
",
            ),
            ("frames/order.lsc", FRAMES),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "3\n1\n");
}

#[test]
fn a_module_imports_a_module_of_its_own_package() {
    let dir = workspace(
        "nested",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.twice(4))\n"),
            ("a/a.lsc", "import b\n\npub fn twice(n: int in 0..100) -> int: b.add(n, n)\n"),
            ("b/b.lsc", "pub fn add(x: int in 0..100, y: int in 0..100) -> int: x + y\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\n");
}

fn fails(name: &str, files: &[(&str, &str)], args: &[&str], message: &str) {
    let dir = workspace(name, files);
    let output = lsc(&dir, args);
    assert!(!output.status.success(), "{name}: expected an error");
    let err = stderr(&output);
    assert!(err.contains(message), "{name}: expected `{message}` in:\n{err}");
}

/// A binding error in an imported module names the declaration's
/// line in the module's own file.
#[test]
fn a_binding_help_line_in_a_module_names_its_own_line() {
    fails(
        "binding-help",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.grown())\n"),
            ("a/a.lsc", "// padding\n\npub fn grown() -> List<int>:\n  xs = [1]\n  now xs.push(2)\n  xs\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "a/a.lsc:5:7: error: `xs` is not a `mut` binding; declare it with `mut xs = ...`\n  help: `xs` is declared at line 4: write `mut` before `xs` there\n",
    );
}

#[test]
fn a_private_item_of_another_package_is_refused() {
    let files =
        [("app/main.lsc", "import http\n\nfn main[log](): print(http.helper())\n"), ("http/lib.lsc", HTTP)];
    fails(
        "private",
        &files,
        &["check", "--dev", "app", "--dep", "http=http"],
        "app/main.lsc:3:27: error: `helper` in module `http` is not `pub`",
    );
}

/// `pub` between modules: a module
/// of the same package sees only another module's `pub` items, as another
/// package does, whichever way it names one; its error's help names
/// `lsc fix`.
#[test]
fn an_unmarked_item_is_refused_by_another_module_of_its_package() {
    let frames = "pub struct Purchase:
  id: int in 0..1000
  note: str

fn double(o: Purchase) -> int: o.id * 2

const limit = 64

type Kind = .big | .small

pub type Size = .large | .tiny
";
    let message = "error: `{}` in module `frames` is not `pub`: another module can use only its `pub` items\n  help: write `pub(package)` before it to share it with this package's modules, or `pub` to export it; `lsc fix` adds `pub(package)`";
    for (name, main, at, item) in [
        (
            "same-package-qualified",
            "import frames\n\nfn main[log](): print(frames.double(frames.Purchase(id: 2, note: \"\")))\n",
            "main.lsc:3:29:",
            "double",
        ),
        ("same-package-braces", "import frames.{double}\n\nfn main(): pass\n", "main.lsc:1:16:", "double"),
        (
            "same-package-const",
            "import frames\n\nfn main[log](): print(frames.limit)\n",
            "main.lsc:3:",
            "limit",
        ),
        (
            "same-package-type",
            "import frames\n\nfn f(k: frames.Kind) -> str: k.text()\n\nfn main(): pass\n",
            "main.lsc:3:",
            "Kind",
        ),
        (
            "same-package-case-owner",
            "import frames\n\nstruct S:\n  k: frames.Size = frames.Kind.big\n\nfn main[log](): print(S().k.text())\n",
            "main.lsc:4:",
            "Kind",
        ),
    ] {
        fails(name, &[("main.lsc", main), ("frames/f.lsc", frames)], &["check", "--dev", "main.lsc"], at);
        fails(
            name,
            &[("main.lsc", main), ("frames/f.lsc", frames)],
            &["check", "--dev", "main.lsc"],
            &message.replace("{}", item),
        );
    }
    // A method call finds a free function of the receiver type's module
    // only where it is `pub` (typer_methods.lsc).
    fails(
        "same-package-method",
        &[
            (
                "main.lsc",
                "import frames\n\nfn main[log]():\n  o = frames.Purchase(id: 2, note: \"\")\n  print(o.double())\n",
            ),
            ("frames/f.lsc", frames),
        ],
        &["check", "--dev", "main.lsc"],
        "main.lsc:5:10: error: `double` for `frames.Purchase`, in module `frames`, is not `pub`: another module can use only its `pub` items\n  help: write `pub(package)` before it to share it with this package's modules, or `pub` to export it; `lsc fix` adds `pub(package)`",
    );
    // A `pub` item, a case of a `pub` type and the module's own items stay
    // in reach.
    let dir = workspace(
        "same-package-pub",
        &[
            (
                "main.lsc",
                "import frames\n\nfn main[log]():\n  print(frames.Purchase(id: 2, note: \"\").id)\n  print(frames.Size.tiny.text())\n",
            ),
            ("frames/f.lsc", frames),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "2\ntiny\n");
}

/// A module's own item needs no `pub` in its own module: a free function
/// and a method body (`Point.scaled`) call a function that is not `pub` by
/// method syntax, and another module reaches them through `pub` ones.
#[test]
fn a_module_calls_its_own_unmarked_function_by_method_syntax() {
    let geo = "pub struct Point:
  x: int in 0..100

  fn scaled(self) -> int: self.half() * 4

fn half(p: Point) -> int in 0..50: p.x / 2

pub fn quarter(p: Point) -> int: p.half() / 2
";
    let dir = workspace(
        "own-method-syntax",
        &[
            (
                "main.lsc",
                "import geo\n\nfn main[log]():\n  p = geo.Point(x: 8)\n  print(p.scaled())\n  print(geo.quarter(p))\n",
            ),
            ("geo/g.lsc", geo),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "16\n2\n");
}

/// `lsc fix`'s `pub-between-modules` rule: `pub(package) ` goes before each
/// item another module of its package uses, on its declaration's own line, so
/// a doc comment and an attribute above it stay; a method call of such a
/// function takes it too, through the check's error; a second run changes
/// nothing.
#[test]
fn lsc_fix_declares_pub_what_another_module_uses() {
    let util = "// The purchase.
@wire(unknown: reject)
struct Purchase:
  id: int in 0..1000
  note: str

const limit = 64

/// Doubles it.
fn double(o: Purchase) -> int: o.id * 2

fn triple(o: Purchase) -> int: o.id * 3

error struct Oops:
  why: str

gpu fn half(x: float32) -> float32: x * 0.5

type Count = int in 0..100

interface Named:
  fn name(self) -> str

service Tally:
  let n: int in 0..10 = 1

  fn get() -> int: n

fn unused() -> int: 1

pub fn already() -> int: 1
";
    let main = "import util
import util.{Oops}

fn main[log]():
  o = util.Purchase(id: 2, note: \"\")
  print(util.double(o) + o.triple() + util.limit + util.already())
  print(Oops(why: \"w\").why)

fn named(x: util.Named) -> str: x.name()

fn counted(c: util.Count) -> int: c

fn tally() -> int:
  t = util.Tally()
  n <= t.get()
  n

// A `gpu` helper is the check's error here, which the fix leaves: the
// `pub` before it is the link's, and is written all the same.
fn g[log](): print(util.half(1.0))
";
    let want = "// The purchase.
@wire(unknown: reject)
pub(package) struct Purchase:
  id: int in 0..1000
  note: str

pub(package) const limit = 64

/// Doubles it.
pub(package) fn double(o: Purchase) -> int: o.id * 2

pub(package) fn triple(o: Purchase) -> int: o.id * 3

pub(package) error struct Oops:
  why: str

pub(package) gpu fn half(x: float32) -> float32: x * 0.5

pub(package) type Count = int in 0..100

pub(package) interface Named:
  fn name(self) -> str

pub(package) service Tally:
  let n: int in 0..10 = 1

  fn get() -> int: n

fn unused() -> int: 1

pub fn already() -> int: 1
";
    let dir = workspace("fix-pub", &[("main.lsc", main), ("util/u.lsc", util)]);
    let output = lsc(&dir, &["fix", "main.lsc"]);
    let err = stderr(&output);
    assert!(err.contains("pub-between-modules"), "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("util/u.lsc")).unwrap(), want, "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main);
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert_ne!(again.status.code(), Some(3), "a second fix would change a file: {}", stderr(&again));
    assert_eq!(std::fs::read_to_string(dir.join("util/u.lsc")).unwrap(), want);
}

#[test]
fn import_errors() {
    fails(
        "no-module",
        &[("main.lsc", "import nowhere\n\nfn main(): pass\n")],
        &["check", "--dev", "main.lsc"],
        "main.lsc:1:1: error: `import nowhere` names no module: add the directory, or a dependency named `nowhere`",
    );
    fails(
        "cycle",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.one())\n"),
            ("a/a.lsc", "import b\n\nfn one() -> int: 1\n"),
            ("b/b.lsc", "import a\n\nfn two() -> int: 2\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "modules import each other in a cycle, `a` -> `b` -> `a`",
    );
    fails(
        "no-item",
        &[
            ("main.lsc", "import frames\n\nfn main[log](): print(frames.triple(1))\n"),
            ("frames/f.lsc", FRAMES),
        ],
        &["check", "--dev", "main.lsc"],
        "module `frames` has no item `triple`",
    );
    fails(
        "local-clash",
        &[
            ("main.lsc", "import frames\n\nfn main[log]():\n  frames = 1\n  print(frames)\n"),
            ("frames/f.lsc", FRAMES),
        ],
        &["check", "--dev", "main.lsc"],
        "main.lsc:4:3: error: `frames` names both a local in `main` and an import of this file: rename the local",
    );
    fails(
        "root-leak",
        &[
            ("main.lsc", "import a\n\nfn helper() -> int in 0..10: 1\n\nfn main[log](): print(a.one())\n"),
            ("a/a.lsc", "pub fn one() -> int: helper()\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "a/a.lsc:1:22: error: `helper` is not defined in module `a`: it belongs to the root module",
    );
    fails(
        "not-imported",
        &[("main.lsc", "fn f(o: frames.Purchase) -> int: 1\n\nfn main(): pass\n")],
        &["check", "--dev", "main.lsc"],
        "`frames` in `frames.Purchase` is not an imported module: add `import frames`",
    );
    fails(
        "twice",
        &[
            ("main.lsc", "import frames\nimport x/frames\n\nfn main(): pass\n"),
            ("frames/f.lsc", FRAMES),
            ("x/frames/f.lsc", FRAMES),
        ],
        &["check", "--dev", "main.lsc"],
        "`frames` is already a name in this file: import it with `as` and another name",
    );
    fails(
        "capability-name",
        &[("main.lsc", "import log\n\nfn main(): pass\n"), ("log/l.lsc", "fn f() -> int: 1\n")],
        &["check", "--dev", "main.lsc"],
        "`log` is a capability's name: import it with `as` and another name",
    );
    fails(
        "dep-clash",
        &[("app/main.lsc", "fn main(): pass\n"), ("app/http/h.lsc", HTTP), ("http/lib.lsc", HTTP)],
        &["check", "--dev", "app", "--dep", "http=http"],
        "the directory `http/` and the dependency `http` share a name",
    );
}

#[test]
fn a_builtin_cannot_be_redefined_or_imported() {
    let module = ("m/m.lsc", "fn print(x: int) -> int: 99\n");
    fails(
        "builtin-item",
        &[("main.lsc", "import m\n\nfn main[log](): print(5)\n"), module],
        &["check", "--dev", "main.lsc"],
        "m/m.lsc:1:1: error: `print` is a built-in name, so your `fn print` cannot take it: rename yours",
    );
    fails(
        "builtin-import",
        &[("main.lsc", "import m.{String}\n\nfn main(): pass\n"), ("m/m.lsc", "fn f() -> int: 1\n")],
        &["check", "--dev", "main.lsc"],
        "`String` is a builtin and cannot be imported: remove it from the braces",
    );
    fails(
        "builtin-binding",
        &[("main.lsc", "import m as List\n\nfn main(): pass\n"), ("m/m.lsc", "fn f() -> int: 1\n")],
        &["check", "--dev", "main.lsc"],
        "`List` is a built-in name, so this import cannot take it after `as`: write another name",
    );
}

/// The probes of Sep 28 2026: method-call syntax resolves by
/// the receiver's type, and an unrelated function changes nothing.
#[test]
fn method_syntax_resolves_by_the_receiver_type() {
    let frames = ("frames/f.lsc", FRAMES);
    let run = |name: &str, main: &str| {
        let dir = workspace(name, &[("main.lsc", main), frames]);
        lsc(&dir, &["run", "--dev", "main.lsc"])
    };
    let base =
        "import frames\n\nfn main[log]():\n  o = frames.Purchase(id: 7, note: \"\")\n  print(o.double())\n";
    let output = run("probe-module", base);
    assert_eq!(stdout(&output), "14\n", "{}", stderr(&output));
    // A function in scope that takes an unrelated type is not a match.
    let unrelated = format!("{base}\nfn double(n: int in 0..100) -> int: n * 2\n");
    let output = run("probe-unrelated", &unrelated);
    assert_eq!(stdout(&output), "14\n", "{}", stderr(&output));
    // A function in scope that takes the receiver too is ambiguous.
    let shadow = format!("{base}\nfn double(o: frames.Purchase) -> int: 100\n");
    let output = run("probe-shadow", &shadow);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains(
            "main.lsc:5:10: error: `double` is both a function of `frames.Purchase`'s module and a function in scope that takes it"
        ),
        "{}",
        stderr(&output)
    );
}

/// The repro of Sep 28 2026: a package directory
/// `http/extra/` beside a dependency `http` would mangle like the
/// dependency's `extra/`. Any directory with a dependency's name is refused,
/// and a function's package comes from its module, not its name.
#[test]
fn a_nested_directory_named_like_a_dependency_is_refused() {
    let files = [
        (
            "app/main.lsc",
            "import http\nimport http/extra\n\nfn main[log]():\n  w = extra.Widget(x: 3)\n  print(w.process())\n",
        ),
        (
            "app/http/extra/e.lsc",
            "struct Widget:\n  x: int in 0..100\n\nfn process(w: Widget) -> int: w.x + 1\n",
        ),
        ("http/lib.lsc", "fn stub() -> int: 1\n"),
    ];
    fails(
        "nested-dep-clash",
        &files,
        &["check", "--dev", "app", "--dep", "http=http"],
        "the directory `http/` and the dependency `http` share a name: rename the directory or the dependency",
    );
    fails(
        "dep-inside",
        &[("main.lsc", "fn main(): pass\n"), ("http/lib.lsc", "fn stub() -> int: 1\n")],
        &["check", "--dev", "main.lsc", "--dep", "http=http"],
        "the dependency `http` is inside the package's own directory under the same name: move it under `deps/`",
    );
}

/// The flat command-line and root deps.lsc dependency namespace is shared
/// by every loaded package. A sibling directory unused by this package is
/// harmless only when another loaded package actually imports that name.
fn flat_transitive_workspace(name: &str) -> PathBuf {
    workspace(
        name,
        &[
            (
                "fixture_app/main.lsc",
                "import p2land as shared\n\nfn main() -> int in 0..255:\n  if shared.answer() == 7:\n    0\n  else:\n    1\n",
            ),
            ("fixture_app/deps.lsc", "[]\n"),
            ("fixture_app/testrunner/local.lsc", "pub fn local() -> int: 99\n"),
            (
                "external/p2land/lib.lsc",
                "import testrunner as shared\n\npub fn answer() -> int: shared.answer()\n",
            ),
            ("external/testrunner/lib.lsc", "pub fn answer() -> int: 7\n"),
            ("external/testrunner/foo/lib.lsc", "pub fn answer() -> int: 7\n"),
        ],
    )
}

const FLAT_TRANSITIVE_DEPS: &[&str] =
    &["--dep", "p2land=external/p2land", "--dep", "testrunner=external/testrunner"];
const TESTRUNNER_CLASH: &str = "the directory `testrunner/` and the dependency `testrunner` share a name: rename the directory or the dependency";

fn flat_transitive_lsc(dir: &Path, args: &[&str]) -> Output {
    lsc(dir, &[args, FLAT_TRANSITIVE_DEPS].concat())
}

fn assert_testrunner_clash(output: &Output) {
    assert!(!output.status.success(), "expected a dependency clash: {}", stdout(output));
    assert!(stderr(output).contains(TESTRUNNER_CLASH), "{}", stderr(output));
}

#[test]
fn a_flat_transitive_dep_does_not_claim_an_unused_sibling_directory() {
    let dir = flat_transitive_workspace("flat-transitive-cli");
    // The same spelling `shared` is a per-file alias, not evidence that
    // the root imports the colliding dependency `testrunner`.
    for args in [
        vec!["check", "fixture_app/main.lsc"],
        vec!["build", "fixture_app/main.lsc", "-o", "out"],
        vec!["migrate", "--check", "--from", "lsc-2ba86be0", "fixture_app/main.lsc"],
        vec!["sources", "fixture_app/main.lsc"],
        vec!["run", "fixture_app/main.lsc"],
    ] {
        let output = flat_transitive_lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", stderr(&output));
        if args[0] == "sources" {
            let listed = stdout(&output);
            assert!(listed.contains("external/testrunner/lib.lsc"), "{listed}");
            assert!(!listed.contains("fixture_app/testrunner/local.lsc"), "{listed}");
        }
    }
    std::fs::write(
        dir.join("fixture_app/test_flat.lsc"),
        "import p2land\n\nfn main() -> int in 0..255:\n  if p2land.answer() == 7:\n    0\n  else:\n    1\n",
    )
    .unwrap();
    let output = flat_transitive_lsc(&dir, &["test", "fixture_app/test_flat.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn an_import_free_single_file_still_refuses_an_unused_external_clash() {
    let dir = flat_transitive_workspace("flat-transitive-import-free-file");
    std::fs::write(dir.join("fixture_app/test_unused.lsc"), "fn main(): pass\n").unwrap();
    for args in [
        vec!["check", "fixture_app/test_unused.lsc"],
        vec!["build", "fixture_app/test_unused.lsc", "-o", "out"],
        vec!["migrate", "--check", "--from", "lsc-2ba86be0", "fixture_app/test_unused.lsc"],
        vec!["run", "fixture_app/test_unused.lsc"],
        vec!["test", "fixture_app/test_unused.lsc"],
    ] {
        // p2land's source mentions testrunner but no import loads p2land.
        let output = flat_transitive_lsc(&dir, &args);
        let shown = format!(
            "{args:?}: status {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            stdout(&output),
            stderr(&output)
        );
        assert!(!output.status.success(), "{shown}");
        assert!(
            stdout(&output).contains(TESTRUNNER_CLASH) || stderr(&output).contains(TESTRUNNER_CLASH),
            "{shown}"
        );
    }
}

#[test]
fn an_explicit_dependency_source_is_folded_before_sibling_clashes_are_checked() {
    let dir = flat_transitive_workspace("flat-transitive-folded-root");
    for args in [
        vec!["check", "fixture_app/main.lsc", "external/p2land/lib.lsc"],
        vec!["build", "fixture_app/main.lsc", "external/p2land/lib.lsc", "-o", "out"],
    ] {
        let output = flat_transitive_lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", stderr(&output));
    }
}

#[test]
fn several_root_sources_still_refuse_a_direct_colliding_import() {
    for (name, import) in [("plain", "testrunner"), ("nested", "testrunner/foo")] {
        let dir = flat_transitive_workspace(&format!("flat-transitive-several-roots-{name}"));
        std::fs::write(
            dir.join("fixture_app/extra.lsc"),
            format!("import {import} as local\n\nfn extra() -> int: local.answer()\n"),
        )
        .unwrap();
        // Neither source folds into a dependency. These imports are
        // deferred until namedOnce validates the settled root package.
        for args in [
            vec!["check", "fixture_app/main.lsc", "fixture_app/extra.lsc"],
            vec!["check", "fixture_app"],
            vec!["build", "fixture_app/main.lsc", "fixture_app/extra.lsc", "-o", "out"],
            vec!["run", "fixture_app/main.lsc", "fixture_app/extra.lsc"],
        ] {
            assert_testrunner_clash(&flat_transitive_lsc(&dir, &args));
        }
    }
}

#[test]
fn another_packages_nonroot_module_counts_as_a_transitive_user() {
    let dir = flat_transitive_workspace("flat-transitive-user-module");
    std::fs::create_dir_all(dir.join("external/p2land/helper")).unwrap();
    std::fs::write(
        dir.join("external/p2land/helper/lib.lsc"),
        "import testrunner\n\npub fn answer() -> int: testrunner.answer()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("external/p2land/lib.lsc"),
        "import helper\n\npub fn answer() -> int: helper.answer()\n",
    )
    .unwrap();
    let output = flat_transitive_lsc(&dir, &["check", "fixture_app/main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn a_transitive_user_does_not_excuse_a_dep_physically_inside_the_same_name_directory() {
    let dir = flat_transitive_workspace("flat-transitive-dep-inside");
    let output = lsc(
        &dir,
        &[
            "check",
            "fixture_app/main.lsc",
            "--dep",
            "p2land=external/p2land",
            "--dep",
            "testrunner=fixture_app/testrunner",
        ],
    );
    assert!(!output.status.success(), "expected a dependency inside the package error");
    assert!(
        stderr(&output).contains("the dependency `testrunner` is inside the package's own directory under the same name: move it under `deps/`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn root_deps_lsc_has_the_same_flat_transitive_namespace() {
    let dir = flat_transitive_workspace("flat-transitive-deps-lsc");
    std::fs::write(
        dir.join("fixture_app/deps.lsc"),
        "[\n  Dep(name: \"p2land\", path: \"../external/p2land\")\n  Dep(name: \"testrunner\", path: \"../external/testrunner\")\n]\n",
    )
    .unwrap();
    for args in [
        vec!["check", "fixture_app/main.lsc"],
        vec!["build", "fixture_app/main.lsc", "-o", "out"],
        vec!["migrate", "--check", "--from", "lsc-2ba86be0", "fixture_app/main.lsc"],
    ] {
        let output = lsc(&dir, &args);
        assert!(output.status.success(), "{args:?}: {}", stderr(&output));
    }
    std::fs::write(
        dir.join("fixture_app/main.lsc"),
        "import p2land\nimport testrunner\n\nfn main() -> int in 0..255:\n  if p2land.answer() == 7:\n    0\n  else:\n    1\n",
    )
    .unwrap();
    assert_testrunner_clash(&lsc(&dir, &["check", "fixture_app/main.lsc"]));
}

#[test]
fn a_manifest_scoped_transitive_dep_does_not_claim_the_roots_local_module() {
    let dir = flat_transitive_workspace("manifest-transitive-scope");
    std::fs::remove_file(dir.join("fixture_app/deps.lsc")).unwrap();
    std::fs::write(
        dir.join("fixture_app/package.lsc"),
        "Package(\n  name: \"pacific/tools\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"p2land\", path: \"../external/p2land\")]\n)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("external/p2land/package.lsc"),
        "Package(\n  name: \"pacific/p2land\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"testrunner\", path: \"../testrunner\")]\n)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("external/testrunner/package.lsc"),
        "Package(name: \"pacific/testrunner\", version: \"0.1.0\")\n",
    )
    .unwrap();
    std::fs::write(dir.join("fixture_app/testrunner/local.lsc"), "pub fn answer() -> int: 99\n").unwrap();
    std::fs::write(
        dir.join("fixture_app/main.lsc"),
        "import p2land\nimport testrunner as local\n\nfn main() -> int in 0..255:\n  if p2land.answer() == 7 and local.answer() == 99:\n    0\n  else:\n    1\n",
    )
    .unwrap();
    let output = lsc(&dir, &["pkg", "lock", "fixture_app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = lsc(&dir, &["check", "fixture_app"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn direct_imports_keep_the_clash_even_when_another_package_imports_the_dep() {
    for (name, import) in [("plain", "testrunner"), ("nested", "testrunner/foo")] {
        let dir = flat_transitive_workspace(&format!("flat-transitive-direct-{name}"));
        std::fs::write(
            dir.join("fixture_app/main.lsc"),
            format!("import p2land\nimport {import} as local\n\nfn main() -> int in 0..255:\n  if p2land.answer() == 7:\n    0\n  else:\n    1\n"),
        )
        .unwrap();
        assert_testrunner_clash(&flat_transitive_lsc(&dir, &["check", "fixture_app/main.lsc"]));
    }
    // Every loaded module in the root package counts, not just main.lsc.
    let dir = flat_transitive_workspace("flat-transitive-direct-module");
    std::fs::create_dir_all(dir.join("fixture_app/helper")).unwrap();
    std::fs::write(
        dir.join("fixture_app/helper/lib.lsc"),
        "import testrunner as local\n\npub fn answer() -> int: local.answer()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("fixture_app/main.lsc"),
        "import helper\nimport p2land\n\nfn main() -> int in 0..255:\n  if helper.answer() == p2land.answer():\n    0\n  else:\n    1\n",
    )
    .unwrap();
    assert_testrunner_clash(&flat_transitive_lsc(&dir, &["check", "fixture_app/main.lsc"]));
}

#[test]
fn only_another_loaded_packages_import_can_excuse_the_sibling_clash() {
    for (name, main) in
        [("unused", "fn main(): pass\n"), ("unimported-package", "import p2land\n\nfn main(): pass\n")]
    {
        let dir = flat_transitive_workspace(&format!("flat-transitive-{name}"));
        std::fs::write(dir.join("fixture_app/main.lsc"), main).unwrap();
        if name == "unimported-package" {
            // p2land is loaded but does not import testrunner. A CLI dep
            // whose source declares that import but is never loaded is
            // not a transitive user.
            std::fs::write(dir.join("external/p2land/lib.lsc"), "pub fn answer() -> int: 7\n").unwrap();
        }
        std::fs::create_dir_all(dir.join("external/unloaded")).unwrap();
        std::fs::write(
            dir.join("external/unloaded/lib.lsc"),
            "import testrunner\n\npub fn answer() -> int: testrunner.answer()\n",
        )
        .unwrap();
        assert_testrunner_clash(&flat_transitive_lsc(
            &dir,
            &["check", "fixture_app/main.lsc", "--dep", "unloaded=external/unloaded"],
        ));
    }
}

#[test]
fn a_loaded_dependency_can_also_have_an_unused_colliding_sibling() {
    let dir = flat_transitive_workspace("flat-transitive-nonroot-sibling");
    std::fs::create_dir_all(dir.join("external/p2land/testrunner")).unwrap();
    std::fs::write(dir.join("external/p2land/testrunner/local.lsc"), "pub fn answer() -> int: 99\n").unwrap();
    std::fs::create_dir_all(dir.join("external/worker")).unwrap();
    std::fs::write(
        dir.join("external/worker/lib.lsc"),
        "import testrunner\n\npub fn answer() -> int: testrunner.answer()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("external/p2land/lib.lsc"),
        "import worker\n\npub fn answer() -> int: worker.answer()\n",
    )
    .unwrap();
    let args = ["check", "fixture_app/main.lsc", "--dep", "worker=external/worker"];
    let output = flat_transitive_lsc(&dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    // Importing from a non-root module of that dependency makes it a
    // direct user too, so the exception no longer applies to p2land.
    std::fs::create_dir_all(dir.join("external/p2land/helper")).unwrap();
    std::fs::write(
        dir.join("external/p2land/helper/lib.lsc"),
        "import testrunner\n\npub fn answer() -> int: testrunner.answer()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("external/p2land/lib.lsc"),
        "import helper\nimport worker\n\npub fn answer() -> int: helper.answer()\n",
    )
    .unwrap();
    assert_testrunner_clash(&flat_transitive_lsc(&dir, &args));
}

#[test]
fn an_empty_or_non_lsc_folder_does_not_clash_with_a_flat_dependency() {
    let dir = workspace(
        "flat-empty-non-lsc-folder",
        &[
            (
                "fixture_app/main.lsc",
                "import legacycost\n\nfn main() -> int in 0..255:\n  if legacycost.answer() == 7:\n    0\n  else:\n    1\n",
            ),
            ("fixture_app/deps.lsc", "[]\n"),
            ("external/legacycost/lib.lsc", "pub fn answer() -> int: 7\n"),
            ("external/legacycost/models/README.md", "# model cards\n"),
            ("external/legacycost/models/catalogs/routes.json", "{}\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    // Empty folder in the root package beside a flat dep of the same name,
    // plus symlink loops within non-`.lsc` folders to confirm termination.
    std::fs::create_dir_all(dir.join("fixture_app/models")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(".", dir.join("fixture_app/models/loop")).unwrap();
        std::os::unix::fs::symlink("..", dir.join("external/legacycost/models/catalogs/loop")).unwrap();
    }
    let deps = ["--dep", "legacycost=external/legacycost", "--dep", "models=external/models"];
    for base in [
        vec!["check", "fixture_app/main.lsc"],
        vec!["build", "fixture_app/main.lsc", "-o", "out"],
        vec!["run", "fixture_app/main.lsc"],
        vec!["sources", "fixture_app/main.lsc"],
    ] {
        let output = lsc(&dir, &[&base[..], &deps[..]].concat());
        assert!(output.status.success(), "{base:?}: {}", stderr(&output));
    }
    // Directly importing `models` while `fixture_app/models/` has no `.lsc`
    // files resolves cleanly to the dependency `external/models`.
    std::fs::write(
        dir.join("fixture_app/use_models.lsc"),
        "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
    )
    .unwrap();
    let output = lsc(&dir, &[&["run", "fixture_app/use_models.lsc"][..], &deps[..]].concat());
    assert!(output.status.success(), "direct import with empty sibling: {}", stderr(&output));
    // A dependency physically inside the package under the same name is still
    // refused even when empty.
    let inside = lsc(&dir, &["check", "fixture_app/main.lsc", "--dep", "models=fixture_app/models"]);
    assert!(!inside.status.success(), "expected dep-inside refusal");
    assert!(
        stderr(&inside).contains(
            "the dependency `models` is inside the package's own directory under the same name: move it under `deps/`"
        ),
        "{}",
        stderr(&inside)
    );
    // Once a nested `.lsc` source appears inside the non-`.lsc` folder, the
    // real flat dependency clash is refused.
    std::fs::write(dir.join("external/legacycost/models/catalogs/real.lsc"), "pub fn card() -> int: 1\n")
        .unwrap();
    let clashed = lsc(&dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
    assert!(!clashed.status.success(), "expected real clash once .lsc file is added");
    assert!(
        stderr(&clashed).contains(
            "the directory `models/` and the dependency `models` share a name: rename the directory or the dependency"
        ),
        "{}",
        stderr(&clashed)
    );
}

#[test]
fn non_source_and_unreadable_folder_edge_cases_for_dependency_clashes() {
    // 1. `--dep`: hidden subdirs holding `.lsc` files and folders holding only
    // `package.lsc` / `deps.lsc` do not clash, whereas an unreadable subfolder
    // fails closed with the clash error.
    let dir = workspace(
        "dep-folder-clash-edges",
        &[
            (
                "fixture_app/main.lsc",
                "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
            ),
            ("fixture_app/deps.lsc", "[]\n"),
            ("fixture_app/models/.hidden/ignored.lsc", "pub fn ignored() -> int: 1\n"),
            ("fixture_app/models/package.lsc", "Package(name: \"ignored/pkg\", version: \"0.1.0\")\n"),
            ("fixture_app/models/deps.lsc", "[]\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    let deps = ["--dep", "models=external/models"];
    let ok = lsc(&dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
    assert!(ok.status.success(), "hidden .lsc and package.lsc/deps.lsc should not clash: {}", stderr(&ok));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = dir.join("fixture_app/models/locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let unreadable = std::fs::read_dir(&locked).is_err();
        if unreadable {
            let refused = lsc(&dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!refused.status.success(), "expected clash on unreadable subfolder");
            assert!(
                stderr(&refused).contains(
                    "the directory `models/` and the dependency `models` share a name: rename the directory or the dependency"
                ),
                "{}",
                stderr(&refused)
            );
        } else {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    // 2. `package.lsc` (`dependencyFolders`): an empty same-named folder does
    // not clash, while adding a `.lsc` source inside it is refused.
    let pkg_dir = workspace(
        "manifest-empty-folder-clash",
        &[
            (
                "fixture_app/package.lsc",
                "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"models\", path: \"../external/models\")]\n)\n",
            ),
            (
                "fixture_app/main.lsc",
                "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
            ),
            ("external/models/package.lsc", "Package(name: \"pacific/models\", version: \"0.1.0\")\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    std::fs::create_dir_all(pkg_dir.join("fixture_app/models")).unwrap();
    let locked_pkg = lsc(&pkg_dir, &["pkg", "lock", "fixture_app"]);
    assert!(locked_pkg.status.success(), "pkg lock with empty sibling: {}", stderr(&locked_pkg));
    let checked_ok = lsc(&pkg_dir, &["check", "fixture_app"]);
    assert!(checked_ok.status.success(), "check with empty sibling: {}", stderr(&checked_ok));

    std::fs::write(pkg_dir.join("fixture_app/models/local.lsc"), "pub fn local() -> int: 1\n").unwrap();
    let checked_clash = lsc(&pkg_dir, &["check", "fixture_app"]);
    assert!(!checked_clash.status.success(), "expected manifest clash after .lsc added");
    assert!(
        stderr(&checked_clash).contains(
            "the directory `models/` and the dependency `models` share a name: rename the directory or the dependency"
        ),
        "{}",
        stderr(&checked_clash)
    );
}

#[test]
fn directory_clash_walk_bound_fails_closed_for_dep_and_manifest() {
    // 1. `--dep`: a non-`.lsc` sibling folder at the 1,024-entry walk bound
    // does not clash; adding entry 1,025 fails closed with the walk-bound
    // error naming the limit, so warm `lsc run` / `lsc check` loads never
    // traverse unbounded data trees.
    let dir = workspace(
        "dep-folder-walk-bound",
        &[
            (
                "fixture_app/main.lsc",
                "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
            ),
            ("fixture_app/deps.lsc", "[]\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    let sibling = dir.join("fixture_app/models");
    std::fs::create_dir_all(&sibling).unwrap();
    for i in 0..1024 {
        std::fs::write(sibling.join(format!("item-{i:04}.txt")), "").unwrap();
    }
    let deps = ["--dep", "models=external/models"];
    let at_bound = lsc(&dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
    assert!(
        at_bound.status.success(),
        "1,024 non-.lsc entries should be within walk bound: {}",
        stderr(&at_bound)
    );

    std::fs::write(sibling.join("item-1024.txt"), "").unwrap();
    let over_bound = lsc(&dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
    assert!(!over_bound.status.success(), "1,025 non-.lsc entries should fail closed");
    assert!(
        stderr(&over_bound).contains(
            "lsc stops looking for module sources in `models/` after 1024 entries: rename the directory or the dependency"
        ),
        "{}",
        stderr(&over_bound)
    );

    // The bound sums entries across the folder and all non-hidden
    // subdirectories: 5 subdirectories x 210 files = 1,055 entries total,
    // even though no single folder exceeds 1,024 entries.
    let nested_dir = workspace(
        "dep-folder-walk-bound-nested",
        &[
            (
                "fixture_app/main.lsc",
                "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
            ),
            ("fixture_app/deps.lsc", "[]\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    for sub in 0..5 {
        let sub_dir = nested_dir.join(format!("fixture_app/models/sub-{sub}"));
        std::fs::create_dir_all(&sub_dir).unwrap();
        for i in 0..210 {
            std::fs::write(sub_dir.join(format!("item-{i:03}.txt")), "").unwrap();
        }
    }
    let nested_over = lsc(&nested_dir, &[&["check", "fixture_app/main.lsc"][..], &deps[..]].concat());
    assert!(!nested_over.status.success(), "nested total > 1,024 entries should fail closed");
    assert!(
        stderr(&nested_over).contains(
            "lsc stops looking for module sources in `models/` after 1024 entries: rename the directory or the dependency"
        ),
        "{}",
        stderr(&nested_over)
    );

    // 2. `package.lsc` (`dependencyFolders` via shared `packageDependencyClashes`):
    // same walk bound holds, and a dependency sitting physically at `<pkg>/<name>`
    // is refused even when empty.
    let pkg_dir = workspace(
        "manifest-folder-walk-bound",
        &[
            (
                "fixture_app/package.lsc",
                "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"models\", path: \"../external/models\")]\n)\n",
            ),
            (
                "fixture_app/main.lsc",
                "import models\n\nfn main() -> int in 0..255:\n  if models.answer() == 11:\n    0\n  else:\n    1\n",
            ),
            ("external/models/package.lsc", "Package(name: \"pacific/models\", version: \"0.1.0\")\n"),
            ("external/models/lib.lsc", "pub fn answer() -> int: 11\n"),
        ],
    );
    let pkg_sibling = pkg_dir.join("fixture_app/models");
    std::fs::create_dir_all(&pkg_sibling).unwrap();
    for i in 0..1024 {
        std::fs::write(pkg_sibling.join(format!("item-{i:04}.txt")), "").unwrap();
    }
    let locked_pkg = lsc(&pkg_dir, &["pkg", "lock", "fixture_app"]);
    assert!(locked_pkg.status.success(), "pkg lock at bound: {}", stderr(&locked_pkg));
    let pkg_at_bound = lsc(&pkg_dir, &["check", "fixture_app"]);
    assert!(pkg_at_bound.status.success(), "manifest check at bound: {}", stderr(&pkg_at_bound));

    std::fs::write(pkg_sibling.join("item-1024.txt"), "").unwrap();
    let pkg_over_bound = lsc(&pkg_dir, &["check", "fixture_app"]);
    assert!(!pkg_over_bound.status.success(), "manifest check over bound should fail closed");
    assert!(
        stderr(&pkg_over_bound).contains(
            "lsc stops looking for module sources in `models/` after 1024 entries: rename the directory or the dependency"
        ),
        "{}",
        stderr(&pkg_over_bound)
    );

    let inside_dir = workspace(
        "manifest-dep-inside-empty",
        &[
            (
                "fixture_app/package.lsc",
                "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"models\", path: \"models\")]\n)\n",
            ),
            ("fixture_app/main.lsc", "import models\n\nfn main() -> int in 0..255:\n  0\n"),
            ("fixture_app/models/package.lsc", "Package(name: \"pacific/models\", version: \"0.1.0\")\n"),
        ],
    );
    let inside = lsc(&inside_dir, &["check", "fixture_app"]);
    assert!(!inside.status.success(), "expected manifest dep-inside refusal");
    assert!(
        stderr(&inside).contains(
            "the dependency `models` is inside the package's own directory under the same name: move it under `deps/`"
        ),
        "{}",
        stderr(&inside)
    );
}

/// M20's tuples, tuple binds and `for k, v` across modules.
#[test]
fn tuples_across_modules() {
    let dir = workspace(
        "tuples",
        &[
            (
                "main.lsc",
                "import frames

fn main[log]():
  (k, v) = frames.pair()
  print(k)
  print(v)
  for name, n in frames.pairs():
    print(name)
    print(n)
  xs = [for _, n in frames.pairs(): n]
  for x in xs:
    print(x)
",
            ),
            (
                "frames/pairs.lsc",
                "type Entry = (str, int in 0..100)

pub fn pair() -> Entry: (\"key\", 7)

pub fn pairs() -> List<Entry>: [(\"a\", 1)]
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "key\n7\na\n1\n1\n");
}

#[test]
fn methods_and_services_of_a_module() {
    let dir = workspace(
        "methods",
        &[
            (
                "main.lsc",
                "import shapes

fn main[log]():
  p = shapes.Point(x: 3, y: 4)
  print(p.sum())
  print(p.scaled())
",
            ),
            (
                "shapes/point.lsc",
                "pub struct Point:
  x: int in 0..100
  y: int in 0..100

  fn sum(self) -> int in 0..200: self.x + self.y

pub fn scaled(p: Point) -> int: p.sum() * 10
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "7\n70\n");
}

#[test]
fn method_syntax_on_another_package_type_needs_pub() {
    fails(
        "ufcs-private",
        &[
            (
                "app/main.lsc",
                "import http\n\nfn main[log]():\n  r = http.Request(path: \"/\")\n  print(r.secret())\n",
            ),
            ("http/lib.lsc", "pub struct Request:\n  path: str\n\nfn secret(r: Request) -> str: r.path\n"),
        ],
        &["check", "--dev", "app", "--dep", "http=http"],
        "`secret` for `http.Request` is not `pub`",
    );
}

#[test]
fn fmt_keeps_imports_together_and_writes_a_module_program() {
    let source = "import frames\nimport http/router   as r\nimport frames.{Purchase,total}\n\nfn main[log]():\n  print(total(Purchase(id: 1, note: \"\"),   Purchase(id: 2, note: \"\")))\n  print(r.route(1))\n";
    let dir =
        workspace("fmt", &[("main.lsc", source), ("frames/f.lsc", FRAMES), ("http/router/r.lsc", ROUTER)]);
    let output = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let want = "import frames\nimport http/router as r\nimport frames.{Purchase, total}\n\nfn main[log]():\n  print(total(Purchase(id: 1, note: \"\"), Purchase(id: 2, note: \"\")))\n  print(r.route(1))\n";
    assert_eq!(stdout(&output), want);
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), want);
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(stdout(&output), "3\n2\n", "{}", stderr(&output));
}

/// A local, a closure's or a loop's binding, a `:=` binding and a service's
/// field may each hide an item of their own module. A report of Oct 7 2026:
/// such a module compiled as the root module but was
/// refused once another program imported it.
const SHADOW: &str = "fn step(n: int in 0..10) -> int in 1..11: n + 1

fn seven() -> int in 0..10: 7

fn maybe() -> int | null: 5

fn twice(n: int in 0..10) -> int in 0..20: n * 2

service Tally:
  let seven: int in 0..100 = seven() + 1

  fn get() -> int: seven

fn report[log]():
  before = step(1)
  inner = if before > 1:
    step = 30
    step + before
  else:
    0
  print(before)
  print(inner)
  print(step(2))
  for seven in [1, 2].map((seven) => seven.add(100, saturate)):
    print(seven)
  if seven := maybe():
    print(seven)
  picked = if:
    | step := maybe(): step
    | else: 0
  print(picked)
  twice = 4
  print(twice.twice())
  print(seven() + step(0))

fn tally[task]() -> int:
  t = Tally()
  n <= t.get()
  n
";

#[test]
fn a_local_hides_a_module_item_in_the_root_and_in_an_imported_module() {
    let dir = workspace(
        "shadow",
        &[
            ("root.lsc", "fn main[log, task]():\n  report()\n  print(tally().await)\n"),
            (
                "main.lsc",
                "import shadow\n\nfn main[log, task]():\n  shadow.report()\n  print(shadow.tally().await)\n",
            ),
            // As the root module, a program, its items take no `pub`; as an
            // imported module, the two that main.lsc calls do.
            ("flat/s.lsc", SHADOW),
            (
                "shadow/s.lsc",
                SHADOW
                    .replace("\nfn report[", "\npub fn report[")
                    .replace("\nfn tally[", "\npub fn tally[")
                    .as_str(),
            ),
        ],
    );
    let want = "2\n32\n3\n101\n102\n5\n5\n8\n8\n8\n";
    let mut targets = vec![vec!["run", "--dev"]];
    if node_available() {
        targets.push(vec!["run", "--dev", "--target", "node"]);
    }
    for target in targets {
        for sources in [vec!["flat/s.lsc", "root.lsc"], vec!["main.lsc"]] {
            let args: Vec<&str> = target.iter().chain(&sources).copied().collect();
            let output = lsc(&dir, &args);
            assert!(output.status.success(), "{args:?}: {}", stderr(&output));
            assert_eq!(stdout(&output), want, "{args:?}");
        }
    }
}

/// A local hides an item only inside its scope: after the scope ends, the
/// name is the module's item again, and a root module's item stays out of
/// reach.
#[test]
fn a_local_hides_a_module_item_only_inside_its_scope() {
    let dir = workspace(
        "shadow-scope",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.one())\n"),
            (
                "a/a.lsc",
                "fn helper() -> int in 0..10: 3\n\npub fn one() -> int:\n  x = if true:\n    helper = 2\n    helper\n  else:\n    0\n  x + helper()\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "5\n");
    fails(
        "shadow-root-leak",
        &[
            ("main.lsc", "import a\n\nfn helper() -> int in 0..10: 1\n\nfn main[log](): print(a.one())\n"),
            (
                "a/a.lsc",
                "pub fn one() -> int:\n  x = if true:\n    helper = 2\n    helper\n  else:\n    0\n  x + helper()\n",
            ),
        ],
        &["check", "--dev", "main.lsc"],
        "a/a.lsc:7:7: error: `helper` is not defined in module `a`: it belongs to the root module",
    );
}

/// A root function named after a capability stays in the root: a library
/// that uses the capability still reaches the capability (a root `fn net()` broke `import lsc/https`).
#[test]
fn a_root_function_named_after_a_capability_leaves_libraries_their_capability() {
    let lib = "pub fn three() -> int in 0..10: 3\n\npub fn here[fs](path: str) -> bool:\n  found <= fs.exists(path)\n  found is bool and found\n\npub fn dial[net]() -> bool:\n  s <= net.connect(\"localhost\", Port(1), timeout_ms: 0)\n  s is not IoError\n";
    let dir = workspace(
        "root-capability-names",
        &[
            (
                "main.lsc",
                "import a\n\nfn net() -> int in 0..10: 1\n\nfn fs() -> int in 0..10: 2\n\nfn main[log](): print(net() + fs() + a.three())\n",
            ),
            ("a/a.lsc", lib),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "6\n");
    // The root's `net` is still out of a library's reach as a function,
    // called directly or as a method's receiver (`net().text()`, a `call`
    // node that carries its callee's name as text).
    for (name, lib, message) in [
        (
            "root-capability-call",
            "pub fn one() -> int in 0..10: net()\n",
            "a/a.lsc:1:31: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-call-receiver",
            "pub fn one() -> int in 0..10:\n  net().text()\n  1\n",
            "a/a.lsc:2:3: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
    ] {
        fails(
            name,
            &[
                (
                    "main.lsc",
                    "import a\n\nfn net() -> int in 0..10: 1\n\nfn main[log](): print(net() + a.one())\n",
                ),
                ("a/a.lsc", lib),
            ],
            &["check", "--dev", "main.lsc"],
            message,
        );
    }
    // `net()` calls the module's function, and `net.connect(...)` names the
    // capability.
    let dir = workspace(
        "own-capability-names",
        &[
            (
                "main.lsc",
                "import a\n\nfn net() -> int in 0..10: 1\n\nfn main[log](): print(net() + a.one())\n",
            ),
            (
                "a/a.lsc",
                "fn net() -> int in 0..10: 4\n\npub fn one() -> int in 0..10: net()\n\npub fn dial[net]() -> bool:\n  s <= net.connect(\"localhost\", Port(1), timeout_ms: 0)\n  s is not IoError\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "5\n");
    // The library's net alias and fs interface leave capability operations
    // intact beside root functions net and fs. Its clock struct and proc
    // cases remain its own beside root functions clock and proc. Its
    // stdio.output remains its own case; this fixture has no root stdio
    // function.
    let dir = workspace(
        "own-capability-types",
        &[
            (
                "main.lsc",
                "import a\n\nfn net() -> int in 0..10: 1\n\nfn fs() -> int in 0..10: 1\n\nfn clock() -> int in 0..10: 1\n\nfn proc() -> int in 0..10: 1\n\nfn main[log]():\n  print(net() + fs() + clock() + proc() + a.one())\n  print(a.speed())\n  print(a.which())\n",
            ),
            (
                "a/a.lsc",
                "type net = int\n\ninterface fs:\n  fn label(self) -> str\n\nstruct clock:\n  n: int in 0..10\n\n  fn get(self) -> int in 0..10: self.n\n\ntype proc = .slow | .fast\n\npub fn one() -> int in 0..10: clock(n: 2).get()\n\npub fn speed() -> str: proc.fast.text()\n\ntype stdio = .input | .output\n\npub fn which() -> str: stdio.output.text()\n\npub fn dial[net]() -> bool:\n  s <= net.connect(\"localhost\", Port(1), timeout_ms: 0)\n  s is not IoError\n\npub fn here[fs](path: str) -> bool:\n  found <= fs.exists(path)\n  found is bool and found\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "6\nfast\noutput\n");
    // A capability's value fields, `env.platform` and `stdio.output`, stay
    // the capability's beside root functions of those names (lsc/https
    // reads `env.platform` in lsc/tls_roots).
    let dir = workspace(
        "root-capability-fields",
        &[
            (
                "main.lsc",
                "import a\n\nfn env() -> int in 0..10: 1\n\nfn stdio() -> int in 0..10: 1\n\nfn main[log, stdio]():\n  print(env() + a.kind().length().min(1))\n  _ <= a.say[stdio](\"hi\\n\")\n",
            ),
            (
                "a/a.lsc",
                "pub fn kind() -> str: env.platform\n\npub fn say[stdio](s: str) -> null | IoError:\n  await stdio.output.write(s.bytes())\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "2\nhi\n");
    // A capability part's receiver, `dom` in `dom.links.path()`, beside a
    // root `fn dom()`.
    let dir = workspace(
        "root-capability-part",
        &[
            (
                "main.lsc",
                "import a\n\nfn dom() -> int in 0..10: 1\n\nfn main[log](): print(dom() + a.one())\n",
            ),
            (
                "a/a.lsc",
                "pub fn one() -> int in 0..10: 1\n\npub fn where[dom.links]() -> str: dom.links.path()\n",
            ),
        ],
    );
    let output = lsc(&dir, &["check", "--target", "dom", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // A root case type, or a root alias of one, named after a capability
    // stays out of a library's reach: its qualified case is an ordinary
    // value, read directly or as a method's receiver.
    let root_cases = "import a\n\ntype Speed = .slow | .fast\n\ntype proc = .slow | .fast\n\ntype net = Speed\n\nfn main[log](): print(a.speed())\n";
    for (name, lib, message) in [
        (
            "root-capability-case",
            "pub fn speed() -> str:\n  x = proc.fast\n  x.text()\n",
            "a/a.lsc:2:7: error: `proc` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-case-receiver",
            "pub fn speed() -> str: proc.fast.text()\n",
            "a/a.lsc:1:24: error: `proc` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-alias",
            "pub fn speed() -> str:\n  x = net.fast\n  x.text()\n",
            "a/a.lsc:2:7: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-alias-receiver",
            "pub fn speed() -> str: net.fast.text()\n",
            "a/a.lsc:1:24: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
    ] {
        fails(name, &[("main.lsc", root_cases), ("a/a.lsc", lib)], &["check", "--dev", "main.lsc"], message);
    }
    // So does a root struct whose fields all have defaults, as a field's base, plain or optional,
    // and as the receiver of labeled text formatting, which the typer dispatches before capability
    // operations, even where the field is spelled like a capability's part, and as the receiver of
    // an optional call (`?.`) on a part or on `arch`, which the typer also types as a value first.
    // An optional field spelled like a capability's value field, `env?.platform`, is walked too.
    let root_structs = "import a\n\nstruct net:\n  n: int in 0..10 = 1\n\nstruct arch:\n  n: int in 0..10 = 1\n\nstruct dom:\n  links: int in 0..10 = 1\n  title: int in 0..10 = 1\n  status: int in 0..10 = 1\n  notify: int in 0..10 = 1\n  html: int in 0..10 = 1\n  rtc: int in 0..10 = 1\n\nstruct storage:\n  local: int in 0..10 = 1\n  session: int in 0..10 = 1\n\nstruct env:\n  platform: str = \"x\"\n\nfn main[log](): print(a.one())\n";
    for (name, lib, message) in [
        (
            "root-capability-optional-dom-part".to_string(),
            "pub fn one() -> str: dom.links?.path() ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `dom` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-optional-storage-part".to_string(),
            "pub fn one() -> str: storage.local?.get(\"k\") ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `storage` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-optional-arch-part".to_string(),
            "pub fn one() -> str: arch.n?.get() ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-optional-arch".to_string(),
            "pub fn one() -> str: arch?.panicRegs() ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-optional-env-field".to_string(),
            "pub fn one() -> str: env?.platform ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `env` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-struct-field".to_string(),
            "pub fn one() -> int in 0..10: net.n\n".to_string(),
            "a/a.lsc:1:31: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-struct-optional-field".to_string(),
            "pub fn one() -> int in 0..10: net?.n ?: 0\n".to_string(),
            "a/a.lsc:1:31: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-text-arch".to_string(),
            "pub fn one() -> str: arch.n.text(width: 2)\n".to_string(),
            "a/a.lsc:1:22: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-text-arch-optional".to_string(),
            "pub fn one() -> str: arch.n?.text(width: 2) ?: \"\"\n".to_string(),
            "a/a.lsc:1:22: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "root-capability-text-name".to_string(),
            "pub fn one() -> str: net.text(width: 2)\n".to_string(),
            "a/a.lsc:1:22: error: `net` is not defined in module `a`: it belongs to the root module",
        ),
    ]
    .into_iter()
    .chain(["links", "title", "status", "notify", "html", "rtc"].into_iter().map(|part| {
        (
            format!("root-capability-text-dom-{part}"),
            format!("pub fn one() -> str: dom.{part}.text(width: 2)\n"),
            "a/a.lsc:1:22: error: `dom` is not defined in module `a`: it belongs to the root module",
        )
    }))
    .chain(["local", "session"].into_iter().map(|part| {
        (
            format!("root-capability-text-storage-{part}"),
            format!("pub fn one() -> str: storage.{part}.text(width: 2)\n"),
            "a/a.lsc:1:22: error: `storage` is not defined in module `a`: it belongs to the root module",
        )
    })) {
        fails(
            &name,
            &[("main.lsc", root_structs), ("a/a.lsc", &lib)],
            &["check", "--dev", "main.lsc"],
            message,
        );
    }
    // A root struct named after a capability stays out of a library's
    // reach: an ordinary value read of it is still the root's leak.
    fails(
        "root-capability-struct",
        &[
            (
                "main.lsc",
                "import a\n\nstruct net:\n  n: int in 0..10\n\nfn main[log](): print(net(n: 1).n + a.one())\n",
            ),
            ("a/a.lsc", "pub fn one() -> int in 0..10:\n  x = net\n  x.n\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "a/a.lsc:2:7: error: `net` is not defined in module `a`: it belongs to the root module",
    );
    // Beside that root struct, a library's `net.connect(...)` is still the
    // capability's operation.
    let dir = workspace(
        "root-capability-struct-receiver",
        &[
            (
                "main.lsc",
                "import a\n\nstruct net:\n  n: int in 0..10\n\nfn main[log](): print(net(n: 1).n + a.one())\n",
            ),
            (
                "a/a.lsc",
                "pub fn one() -> int in 0..10: 1\n\npub fn dial[net]() -> bool:\n  s <= net.connect(\"localhost\", Port(1), timeout_ms: 0)\n  s is not IoError\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "2\n");
    // An optional call on the capability's own name, `fs?.exists(path)` under `[fs?]`, is still the
    // capability's operation beside a root `fn fs()`.
    let dir = workspace(
        "root-capability-optional-name",
        &[
            (
                "main.lsc",
                "import a\n\nfn fs() -> int in 0..10: 2\n\nfn main[log]():\n  print(fs() + a.one())\n  found <= a.maybe(\"main.lsc\")\n  print(found)\n",
            ),
            (
                "a/a.lsc",
                "pub fn one() -> int in 0..10: 1\n\npub fn maybe[fs?](path: str) -> str:\n  found <= fs?.exists(path)\n  if found is null: return \"absent\"\n  \"present\"\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "3\nabsent\n");
}

/// Optional-capability presence checks (`clock != null`, `fs.read is null`,
/// `task != null`) and `?.` calls stay unlinked in imported modules when the
/// root module defines an item of the same name (for example, a root `clock`
/// beside `import lsc/web`). Non-checkable roots (`arch`), unknown fields
/// (`fs.bogus`), non-null comparisons (`clock == 1`) and module-own or local
/// shadowing retain their normal linking rules.
#[test]
fn optional_capability_checks_stay_unlinked_beside_root_items() {
    // Importing built-in `lsc/web` from a root module that defines `clock` as
    // a function, a struct or a case type builds and runs.
    for (name, main, want) in [
        (
            "lsc-web-root-fn-clock",
            "import lsc/web\n\nfn clock() -> int in 0..10: 7\n\nfn main[log]():\n  reply = web.textReply(200, \"ok\")\n  print(reply.status)\n  print(clock())\n",
            "200\n7\n",
        ),
        (
            "lsc-web-root-struct-clock",
            "import lsc/web\n\nstruct clock:\n  n: int in 0..10 = 4\n\nfn main[log]():\n  reply = web.textReply(200, \"ok\")\n  print(reply.status)\n  print(clock(n: 4).n)\n",
            "200\n4\n",
        ),
        (
            "lsc-web-root-case-clock",
            "import lsc/web\n\ntype clock = .tick | .tock\n\nfn main[log]():\n  reply = web.textReply(200, \"ok\")\n  print(reply.status)\n  print(clock.tick.text())\n",
            "200\ntick\n",
        ),
    ] {
        let dir = workspace(name, &[("main.lsc", main)]);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(check.status.success(), "{name}: {}", stderr(&check));
        let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert!(run.status.success(), "{name}: {}", stderr(&run));
        assert_eq!(stdout(&run), want, "{name}");
    }

    // All six check forms plus `?.` on `clock`, all six check forms on
    // capability kinds (`fs.read`, `fs.write`), and all six check forms on
    // `task`, beside root `fn`, `struct` and case-type definitions.
    let checks_lib = "\
pub fn clockAll[clock?]() -> str:
  a = if clock != null: \"1\" else: \"0\"
  b = if clock == null: \"1\" else: \"0\"
  c = if null != clock: \"1\" else: \"0\"
  d = if null == clock: \"1\" else: \"0\"
  e = if clock is null: \"1\" else: \"0\"
  f = if clock is not null: \"1\" else: \"0\"
  g = if (clock?.monoMs()) is not null: \"1\" else: \"0\"
  a + b + c + d + e + f + g

pub fn fsKinds[fs.read?, fs.write?]() -> str:
  a = if fs.read != null: \"1\" else: \"0\"
  b = if fs.read == null: \"1\" else: \"0\"
  c = if null != fs.read: \"1\" else: \"0\"
  d = if null == fs.read: \"1\" else: \"0\"
  e = if fs.write is null: \"1\" else: \"0\"
  f = if fs.write is not null: \"1\" else: \"0\"
  a + b + c + d + e + f

pub fn taskAll[task?]() -> str:
  a = if task != null: \"1\" else: \"0\"
  b = if task == null: \"1\" else: \"0\"
  c = if null != task: \"1\" else: \"0\"
  d = if null == task: \"1\" else: \"0\"
  e = if task is null: \"1\" else: \"0\"
  f = if task is not null: \"1\" else: \"0\"
  a + b + c + d + e + f
";
    for (name, defs, call_root) in [
        (
            "optcap-checks-root-fn",
            "fn clock() -> int in 0..10: 3\n\nfn fs() -> int in 0..10: 5\n",
            "print(clock() + fs())",
        ),
        (
            "optcap-checks-root-struct",
            "struct clock:\n  n: int in 0..10 = 3\n\nstruct fs:\n  read: int in 0..10 = 5\n  write: int in 0..10 = 6\n",
            "print(clock(n: 3).n + fs(read: 5, write: 6).read)",
        ),
        (
            "optcap-checks-root-case",
            "type clock = .tick | .tock\n\ntype fs = .read | .write\n",
            "print(if clock.tick == .tick and fs.read == .read: 8 else: 0)",
        ),
    ] {
        let main = format!(
            "import a\n\n{defs}\nfn absentChecks() -> str:\n  r <= a.fsKinds()\n  a.clockAll() + \"\\n\" + r + \"\\n\" + a.taskAll()\n\nfn main[log, clock, fs.read, task]():\n  {call_root}\n  s <= absentChecks()\n  print(s)\n  print(a.clockAll[clock]())\n  r2 <= a.fsKinds[fs.read]()\n  print(r2)\n  print(a.taskAll[task]())\n"
        );
        let dir = workspace(name, &[("main.lsc", &main), ("a/a.lsc", checks_lib)]);
        let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert!(output.status.success(), "{name}: {}", stderr(&output));
        assert_eq!(stdout(&output), "8\n0101100\n010110\n010110\n1010011\n101010\n101001\n", "{name}");
    }

    // Negative / guard cases: non-checkable roots (`arch`), unknown fields
    // (`fs.bogus`), non-null comparisons (`clock == 1`, `clock is int`), and
    // bare value reads (`x = clock`) must still report root leaks.
    let root_defs = "\
import a

struct arch:
  n: int in 0..10 = 1

struct fs:
  bogus: int in 0..10 = 1

struct clock:
  n: int in 0..10 = 1

fn main[log](): print(a.one())
";
    for (name, lib, message) in [
        (
            "optcap-guard-arch-ne",
            "pub fn one() -> bool: arch != null\n",
            "a/a.lsc:1:23: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-arch-eq",
            "pub fn one() -> bool: arch == null\n",
            "a/a.lsc:1:23: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-null-ne-arch",
            "pub fn one() -> bool: null != arch\n",
            "a/a.lsc:1:31: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-arch-is-null",
            "pub fn one() -> bool: arch is null\n",
            "a/a.lsc:1:23: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-arch-is-not-null",
            "pub fn one() -> bool: arch is not null\n",
            "a/a.lsc:1:23: error: `arch` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-fs-bogus-ne",
            "pub fn one() -> bool: fs.bogus != null\n",
            "a/a.lsc:1:23: error: `fs` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-fs-bogus-is-null",
            "pub fn one() -> bool: fs.bogus is null\n",
            "a/a.lsc:1:23: error: `fs` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-clock-eq-int",
            "pub fn one() -> bool: clock == 1\n",
            "a/a.lsc:1:23: error: `clock` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-clock-is-int",
            "pub fn one() -> bool: clock is int\n",
            "a/a.lsc:1:23: error: `clock` is not defined in module `a`: it belongs to the root module",
        ),
        (
            "optcap-guard-clock-bare",
            "pub fn one() -> int in 0..10:\n  x = clock\n  x.n\n",
            "a/a.lsc:2:7: error: `clock` is not defined in module `a`: it belongs to the root module",
        ),
    ] {
        fails(name, &[("main.lsc", root_defs), ("a/a.lsc", lib)], &["check", "--dev", "main.lsc"], message);
    }

    // Shadowing inside the non-root module: locals (`clock`, `fs`) win over
    // capability checks, a module's own `struct clock` / `type fs` retains its
    // value resolution, and a module's own `fn clock()` leaves `clock != null`
    // as the optional capability check.
    let dir = workspace(
        "optcap-shadowing-in-module",
        &[
            (
                "main.lsc",
                "import a\nimport b\n\nfn clock() -> int in 0..10: 1\n\nfn fs() -> int in 0..10: 2\n\nfn absentOwnFn() -> int: a.ownFnAndCap()\n\nfn main[log, clock]():\n  print(clock() + fs())\n  print(a.localChecks[clock]())\n  print(absentOwnFn())\n  print(a.ownFnAndCap[clock]())\n  print(b.ownItems())\n",
            ),
            (
                "a/a.lsc",
                "\
struct Holder:
  read: int | null

fn clock() -> int in 0..10: 4

pub fn localChecks[clock?]() -> str:
  cap = if clock != null: \"1\" else: \"0\"
  loc = if true:
    clock: int | null = null
    fs = Holder(read: 9)
    a = if clock == null: \"1\" else: \"0\"
    b = if clock is null: \"1\" else: \"0\"
    c = if fs.read != null: \"1\" else: \"0\"
    a + b + c
  else:
    \"\"
  cap + loc

pub fn ownFnAndCap[clock?]() -> int:
  if clock != null: clock() + 10 else: clock()
",
            ),
            (
                "b/b.lsc",
                "\
struct clock:
  n: int in 0..10 = 6

type fs = .read | .write

pub fn ownItems() -> str:
  c: clock | null = clock(n: 6)
  x = if c != null: c.n else: 0
  f: fs | null = fs.read
  y = if f != null: f.text() else: \"\"
  f'${x}:${y}'
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "3\n1111\n4\n14\n6:read\n");

    // In a module that defines `struct clock`, `clock != null` still links to
    // the module's own struct rather than turning into an optional-capability
    // check.
    fails(
        "optcap-shadowing-own-struct-check",
        &[
            ("main.lsc", "import b\n\nfn main[log](): print(b.check())\n"),
            (
                "b/b.lsc",
                "struct clock:\n  n: int in 0..10\n\npub fn check[clock?]() -> bool: clock != null\n",
            ),
        ],
        &["check", "--dev", "main.lsc"],
        "b/b.lsc:4:33: error: `b.clock` needs field `n`",
    );
}

/// An import keeps one meaning in its whole file, in the root module as in
/// any other, so a local of that file may not take its name.
#[test]
fn a_local_may_not_take_an_imports_name_in_any_module() {
    let module = ("m/m.lsc", "pub fn total() -> int: 1\n");
    for (name, main, nested) in [
        ("import-clash-root", "import m.{total}\n\nfn main[log]():\n  total = 2\n  print(total)\n", None),
        (
            "import-clash-module",
            "import a\n\nfn main[log](): print(a.one())\n",
            Some(("a/a.lsc", "import m.{total}\n\npub fn one() -> int:\n  total = 2\n  total\n")),
        ),
    ] {
        let mut files = vec![("main.lsc", main), module];
        files.extend(nested);
        fails(name, &files, &["check", "--dev", "main.lsc"], "`total` names both a local in");
    }
}

/// task 1992: `link` renamed the bare mode words of `.to(int, truncate,
/// saturate)` as if they were values, so a root item of the same name leaked
/// the "belongs to the root module" error into a conversion that never named
/// a module item at all.
#[test]
fn conversion_mode_words_are_not_module_items() {
    let dir = workspace(
        "conv-mode-words",
        &[
            ("main.lsc", "import a\n\nfn truncate() -> int: 0\n\nfn main[log](): print(a.one())\n"),
            ("a/a.lsc", "pub fn one() -> int: (1.5).to(int, truncate, saturate)\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1\n");

    // The root module may declare its own `saturate`, and still read the
    // bare word in its own `.to` call as the mode, never that function.
    let dir = workspace(
        "conv-mode-words-root",
        &[(
            "main.lsc",
            "fn saturate() -> int: 0\n\nfn main[log](): print((1.5).to(int, truncate, saturate))\n",
        )],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1\n");

    // A module that declares its own `saturate` reads the overflow mode of
    // `.add` and `.mul` the same way.
    let dir = workspace(
        "conv-mode-words-arith",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.two())\n"),
            (
                "a/a.lsc",
                "fn saturate() -> int: 0\n\npub fn two() -> int: (5).add(1, saturate) + (3).mul(2, saturate)\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "12\n");
}

/// task 3106: each mode position of each builtin, in a module whose root
/// declares functions named like the words. The words stay the modes, and
/// the root's functions stay out of reach.
#[test]
fn mode_words_at_each_mode_position_of_a_module() {
    let dir = workspace(
        "mode-word-positions",
        &[
            (
                "main.lsc",
                "import a

fn wrap() -> int: 0

fn saturate() -> int: 0

fn nearest() -> int: 0

fn main[log]():
  print(a.minus())
  print(a.shifted())
  print(a.magnitude())
  print(a.narrowed())
  print(a.widened())
",
            ),
            (
                "a/a.lsc",
                "pub fn minus() -> int8:
  x: int8 = -128
  x.sub(1, wrap)

pub fn shifted() -> uint8:
  y: uint8 = 200
  y.shiftLeft(1, wrap)

pub fn magnitude() -> int8:
  z: int8 = -128
  z.abs(saturate)

pub fn narrowed() -> int8:
  n = 300
  n.to(int8, wrap)

pub fn widened() -> float64:
  n = 9007199254740993
  n.to(float64, nearest)
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "127\n144\n127\n44\n9007199254740992.0\n");

    // At a position that reads no mode, the word is a value as ever, so the
    // root's function stays out of reach.
    fails(
        "mode-word-value-position",
        &[
            ("main.lsc", "import a\n\nfn saturate() -> int: 0\n\nfn main[log](): print(a.one())\n"),
            ("a/a.lsc", "pub fn one() -> int: (5).add(saturate, wrap)\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "a/a.lsc:1:30: error: `saturate` is not defined in module `a`: it belongs to the root module",
    );
}

/// task 3106: a local named like a mode word does not change the mode. The
/// checker reads the word at a mode position by its spelling, in the root
/// module and in any other, so the local counts only where a value goes.
#[test]
fn a_local_named_like_a_mode_word_does_not_change_the_mode() {
    let dir = workspace(
        "mode-word-local",
        &[
            (
                "main.lsc",
                "import a

fn clamped() -> int8:
  saturate: int8 = 3
  big: int8 = 127
  big.add(saturate, saturate)

fn main[log]():
  print(clamped())
  print(a.clamped())
",
            ),
            (
                "a/a.lsc",
                "pub fn clamped() -> int8:\n  saturate: int8 = 3\n  big: int8 = 127\n  big.add(saturate, saturate)\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "127\n127\n");
}

/// task 3106: a word imported unqualified, `import b.{wrap}`, stays the mode
/// at a mode position. The root module renames its unqualified imports too
/// (`Scope::item`), and that rename must not reach the word.
#[test]
fn an_imported_mode_word_stays_the_mode() {
    let dir = workspace(
        "mode-word-import",
        &[
            (
                "main.lsc",
                "import a
import b.{wrap}

fn main[log]():
  x: int8 = 127
  print(x.add(1, wrap))
  print(a.wrapped())
  print(a.clamped())
",
            ),
            (
                "a/a.lsc",
                "import b.{wrap, saturate}

pub fn wrapped() -> int8:
  x: int8 = 127
  x.add(1, wrap)

pub fn clamped() -> int8:
  x: int8 = 127
  x.add(1, saturate)
",
            ),
            ("b/b.lsc", "pub fn wrap() -> int: 0\n\npub fn saturate() -> int: 0\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "-128\n-128\n127\n");
}

/// task 3106: the checker reads a bare name as a value only when it is a
/// local or a struct, so a root module's alias, interface or service named
/// like a mode word binds nothing at a mode position in module `a`.
#[test]
fn a_mode_word_binds_no_alias_interface_or_service() {
    for (name, word, item) in [
        ("mode-word-alias", "round", "type round = int\n"),
        ("mode-word-interface", "floor", "interface floor {}\n"),
        ("mode-word-service", "ceil", "service ceil:\n  let n: int in 0..10 = 1\n\n  fn get() -> int: n\n"),
    ] {
        let main = format!("import a\n\n{item}\nfn main[log](): print(a.one())\n");
        let module = format!(
            "struct Meter:\n  v: int in 0..10\n\n  fn to(self, n: int in 0..10, how: int) -> int: self.v + n\n\npub fn one() -> int:\n  m = Meter(v: 1)\n  m.to(2, {word})\n"
        );
        fails(
            name,
            &[("main.lsc", main.as_str()), ("a/a.lsc", module.as_str())],
            &["check", "--dev", "main.lsc"],
            &format!("a/a.lsc:8:11: error: unknown name `{word}`"),
        );
    }
}

/// task 3106: `link` leaves a bare mode word unrenamed at a mode position, so
/// the checker would bind a struct of that name there from any module: here
/// module `a`'s own generic `add` reads the root module's `struct saturate`.
/// No struct may take a mode word's name, in the root module or any other. A
/// function still may: the checker never reads a function's name as a value.
#[test]
fn a_struct_may_not_take_a_mode_words_name() {
    let refused = "is an overflow or conversion mode and cannot name a struct: rename the struct";
    fails(
        "mode-word-struct-root",
        &[
            ("main.lsc", "import a\n\nstruct saturate {}\n\nfn main[log](): print(a.one())\n"),
            (
                "a/a.lsc",
                "struct Meter:
  v: int in 0..10

  fn add<T>(self, n: int in 0..10, how: T) -> int: self.v + n

fn one() -> int:
  m = Meter(v: 1)
  m.add(2, saturate)
",
            ),
        ],
        &["check", "--dev", "main.lsc"],
        &format!("main.lsc:3:1: error: `saturate` {refused}"),
    );
    fails(
        "mode-word-struct-module",
        &[
            ("main.lsc", "import a\n\nfn main[log](): print(a.one())\n"),
            ("a/a.lsc", "struct round:\n  x: int in 0..10\n\nfn one() -> int: 1\n"),
        ],
        &["check", "--dev", "main.lsc"],
        &format!("a/a.lsc:1:1: error: `round` {refused}"),
    );
    fails(
        "mode-word-error-struct",
        &[("main.lsc", "error struct checked {}\n\nfn main(): pass\n")],
        &["check", "--dev", "main.lsc"],
        &format!("main.lsc:1:7: error: `checked` {refused}"),
    );
}

/// task 3106: `link` leaves a word alone only where the builtin reads that
/// word: `.add`, `.sub`, `.mul` and `.abs` read `wrap`, `saturate` and
/// `checked`; `.shiftLeft` reads `wrap` and `checked`; `.to` reads a rounding
/// or overflow mode at index 1 and `saturate` at index 2. Any other word is a
/// value as ever, so a root module's function of that name stays out of reach.
#[test]
fn each_mode_position_leaves_only_its_own_words() {
    for (name, word, call) in [
        ("mode-set-add", "round", "(5).add(1, round)"),
        ("mode-set-sub", "ceil", "(5).sub(1, ceil)"),
        ("mode-set-mul", "nearest", "(5).mul(2, nearest)"),
        ("mode-set-abs", "floor", "(-5).abs(floor)"),
        ("mode-set-shift", "saturate", "(1).shiftLeft(2, saturate)"),
        ("mode-set-shift-legacy", "saturate", "(1).shift_left(2, saturate)"),
        ("mode-set-to", "wrap", "(1.5).to(int, truncate, wrap)"),
    ] {
        let main = format!("import a\n\nfn {word}() -> int: 0\n\nfn main[log](): print(a.one())\n");
        let module = format!("pub fn one() -> int: {call}\n");
        let column = "pub fn one() -> int: ".len() + call.rfind(word).unwrap() + 1;
        fails(
            name,
            &[("main.lsc", main.as_str()), ("a/a.lsc", module.as_str())],
            &["check", "--dev", "main.lsc"],
            &format!(
                "a/a.lsc:1:{column}: error: `{word}` is not defined in module `a`: it belongs to the root module"
            ),
        );
    }
}

#[test]
fn a_rest_parameter_and_a_struct_spread_work_across_modules() {
    // `modules::link` gathers a call's rest arguments by the
    // callee's linked name, and finds a spread struct's fields by its, so
    // each way a module names a function or a struct works.
    let dir = workspace(
        "rest-params",
        &[
            (
                "app/main.lsc",
                "import dep_pkg/tally\nimport dep_pkg/tally.{count, label, Pair}\n\nfn main[log]():\n  xs = [5, 6]\n  p = tally.Pair(a: 1, b: 2)\n  q = tally.Pair(...p, b: 5)\n  r = Pair(...q, a: 0)\n  print(f'${q.a} ${q.b} ${r.a} ${r.b}')\n  print(tally.count())\n  print(tally.count(1, ...xs))\n  print(count(1, 2, 3))\n  print(\"x\".label(8, 9))\n  print(tally.label(\"n\", ...xs))\n",
            ),
            (
                "dep/tally/a.lsc",
                "pub fn count(...xs: List<int>) -> int: xs.length()\n\npub fn label(name: str, ...xs: List<int>) -> str: f'${name}${xs.length()}'\n\npub struct Pair:\n  a: int\n  b: int\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "dep_pkg=dep"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "1 5 0 5\n0\n3\n3\nx2\nn2\n");
}

#[test]
fn a_struct_spread_through_a_type_alias_works_across_modules() {
    // `modules::link` follows a type alias to its struct by linked names, so an alias of an imported struct
    // and an imported alias both spread.
    let dir = workspace(
        "spread-alias",
        &[
            (
                "app/main.lsc",
                "import dep_pkg/geo\nimport dep_pkg/geo.{Spot}\n\ntype Here = geo.Pt\n\nfn main[log]():\n  g = geo.Pt(x: 3, y: 4)\n  h = Here(...g, x: 8)\n  s = geo.Spot(...g, y: 0)\n  t = Spot(...h, y: 1)\n  print(f'${h.x} ${h.y} ${s.x} ${s.y} ${t.x} ${t.y}')\n",
            ),
            ("dep/geo/a.lsc", "pub struct Pt:\n  x: int\n  y: int\n\npub type Spot = Pt\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "dep_pkg=dep"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8 4 3 0 8 1\n");
}

#[test]
fn a_root_function_is_not_in_scope_in_an_embedded_package() {
    // Two ot-parse runs failed in `lsc/json/parse.lsc` because
    // the program's own `has` clashed there with `Map.has`. A root function
    // is in scope only in the root module, as `root_leak` says for names.
    // `to` reaches the float conversion's own check.
    for (name, function, call) in [
        ("has", "fn has(n: int) -> bool:\n  n > 0\n", "has(1)"),
        ("to", "fn to(n: int in 0..100) -> int:\n  n + 1\n", "to(1)"),
    ] {
        let main = format!(
            "import lsc/json\n\n{function}\nfn main[log]():\n  doc = json.parse(\"{{\\\"a\\\": 1.5}}\")\n  if doc is json.JsonError: return\n  print({call})\n"
        );
        let dir = workspace(&format!("root-fn-in-package-{name}"), &[("main.lsc", &main)]);
        let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert!(output.status.success(), "{name}: {}", stderr(&output));
        assert_eq!(stdout(&output), if name == "has" { "true\n" } else { "2\n" });
    }
    // In the root module, a function that does not take the receiver
    // leaves the call to the built-in method, and one that
    // takes it is an error at the program's line.
    let main = "fn has(n: int) -> bool:\n  n > 0\n\nfn probe(m: Map<str, int>) -> bool:\n  m.has(\"a\")\n\nfn main(): pass\n";
    let dir = workspace("root-fn-other", &[("main.lsc", main)]);
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let main = main
        .replace("fn has(n: int) -> bool:\n  n > 0", "fn has(m: Map<str, int>, k: str) -> bool:\n  false");
    fails(
        "root-fn-clash",
        &[("main.lsc", main.as_str())],
        &["check", "--dev", "main.lsc"],
        "main.lsc:5:4: error: `m.has(...)` is `Map<str, int>`'s built-in method `has`, not your function `has`, which takes this receiver too",
    );
    // A module's method call never reaches a root function, and the help
    // says why.
    fails(
        "root-fn-from-module",
        &[
            ("main.lsc", "import a\n\nfn isBig(n: int) -> bool: n > 9\n\nfn main[log](): print(a.big(10))\n"),
            ("a/a.lsc", "pub fn big(n: int) -> bool: n.isBig()\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "`isBig` belongs to the root module, which no module can import",
    );
}

/// In a module other than the root, a function `open` made
/// `fs.open(path)` the unknown operation `fs.disk::open`, and a function
/// `hex` made `b.hex()` a call of it.
#[test]
fn a_module_function_takes_no_capability_operation_or_builtin_method() {
    let dir = workspace(
        "module-fn-capability",
        &[
            ("main.lsc", "import disk\n\nfn main[log, fs.read]():\n  n <= disk.open(\"/\")\n  log(n)\n"),
            (
                "disk/disk.lsc",
                "pub fn open[fs.read](path: str) -> int:\n  f <= fs.open(path, write: false, create: false, noFollow: false)\n  if f is IoError:\n    return 1\n  0\n",
            ),
        ],
    );
    let output = lsc(&dir, &["check", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // `arch` is a capability root too.
    let dir = workspace(
        "module-fn-arch",
        &[
            ("main.lsc", "import k\n\nfn main[log]():\n  log(1)\n"),
            (
                "k/k.lsc",
                "fn panicRegs(s: str) -> int:\n  1\n\npub fn boom[arch](n: int) -> int:\n  arch.panicRegs(\"tree {}\", n)\n",
            ),
        ],
    );
    let output = lsc(&dir, &["check", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // As in the root module, the built-in method wins: over
    // a function of its name that takes the receiver, with an error that
    // says so, and over one that does not, with none.
    fails(
        "module-fn-builtin-method",
        &[
            ("main.lsc", "import codec\n\nfn main[log](): log(codec.open(\"ab\".bytes()))\n"),
            (
                "codec/codec.lsc",
                "fn hex(b: Bytes) -> str:\n  \"own\"\n\npub fn open(b: Bytes) -> str:\n  b.hex()\n",
            ),
        ],
        &["check", "main.lsc"],
        "codec/codec.lsc:5:4: error: `b.hex()` is `Bytes`'s built-in method `hex`, not your function `hex`, which takes this receiver too",
    );
    let dir = workspace(
        "module-fn-other-method",
        &[
            ("main.lsc", "import codec\n\nfn main[log](): log(codec.open(\"ab\".bytes()))\n"),
            (
                "codec/codec.lsc",
                "fn hex(s: str) -> Bytes:\n  s.bytes()\n\npub fn open(b: Bytes) -> str:\n  b.hex()\n",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(stdout(&output), "6162\n", "{}", stderr(&output));
}

/// A plain alias of a type of cases names its cases, as the type does,
/// from another module and in its own.
#[test]
fn a_plain_alias_of_a_type_of_cases_names_its_cases_across_modules() {
    let dir = workspace(
        "case-aliases",
        &[
            (
                "main.lsc",
                "import effects

fn main[log]():
  print(effects.E.read.text())
  print(effects.Effect.write == effects.first())
  e: effects.E = .write
  print(e)
",
            ),
            (
                "effects/effects.lsc",
                "pub type Effect = .read | .write

pub type E = Effect

pub fn first() -> Effect: E.write
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "read\ntrue\nEffect.write\n");
}

/// A case may be a parameter's or a field's default (ReadyGo UI port). `Tier.commit` in module
/// `ui`, and `ui.Tier.alt` in a module that imports it, are `ui`'s cases at each call and literal
/// in another module that leaves them out, though the root module has a `Tier` of its own.
#[test]
fn a_case_default_from_another_module() {
    let dir = workspace(
        "case-defaults",
        &[
            (
                "main.lsc",
                "import theme
import ui

type Tier = .low | .high

fn main[log]():
  print(ui.button())
  print(ui.button(tier: .alt))
  print(ui.Style())
  print(ui.labelled(\"x\"))
  print(theme.picked())
  t: Tier = .high
  print(t)
",
            ),
            (
                "ui/ui.lsc",
                "pub type Tier = .commit | .alt

pub struct Style:
  tier: Tier = Tier.alt
  other: Tier = .commit

pub fn button(tier: Tier = Tier.commit) -> str:
  tier.text()

pub fn labelled(label: str, style: Style = Style()) -> str:
  f'${label} ${style.tier}'
",
            ),
            (
                "theme/theme.lsc",
                "import ui

pub fn picked(tier: ui.Tier = ui.Tier.alt) -> str:
  f'picked ${tier}'
",
            ),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "commit\nalt\nStyle(tier: Tier.alt, other: Tier.commit)\nx alt\npicked alt\nTier.high\n"
    );
}

/// A local never changes what a case default means: a call or a literal
/// that leaves out `tier: Tier = Tier.commit` gets `Tier.commit` though a
/// local named `Tier` is in scope there, which only the root module's
/// types can meet. lsc fills a struct literal's defaults where it knows
/// no locals, so it reads the local's field there: the test leaves
/// that line unchecked until it is fixed.
#[test]
fn a_local_never_changes_a_case_default() {
    let dir = workspace(
        "case-default-local",
        &[(
            "main.lsc",
            "type Tier = .commit | .alt

struct Tiers:
  commit: Tier

struct Style:
  tier: Tier = Tier.commit

fn button(tier: Tier = Tier.commit) -> str:
  tier.text()

fn main[log]():
  Tier = Tiers(commit: .alt)
  print(button())
  print(Style().tier.text())
  print(Tier.commit.text())
",
        )],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "commit", "a call's default");
    assert_eq!(lines[2], "alt", "the local itself");
}

/// `pub const` in one module, named from another: a module's constant goes wherever a literal goes,
/// and another package sees only its `pub` ones.
#[test]
fn a_constant_from_another_module() {
    let dir = workspace(
        "constants",
        &[
            (
                "app/main.lsc",
                "import config
import limits

struct Pool:
  size: int in 0..config.workers = config.workers
  name: str = config.name

fn main[log, task]():
  p = Pool()
  ch = Channel<int>(capacity: config.workers)
  sent <= ch.send(limits.most)
  if sent != null: return
  got <= ch.receive()
  print(p.size)
  print(got ?: 0)
  print(config.twice)
  print(p.name)
",
            ),
            (
                "app/config/config.lsc",
                "/// The pool's size.\npub const workers = 8\npub const twice = workers * 2\npub const name = \"pool\"\n",
            ),
            ("limits/lib.lsc", "pub const most = 3\nconst hidden = 4\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "limits=limits"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\n3\n16\npool\n");
    std::fs::write(dir.join("app/main.lsc"), "import limits\n\nfn main[log]():\n  print(limits.hidden)\n")
        .unwrap();
    let output = lsc(&dir, &["check", "--dev", "app", "--dep", "limits=limits"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("`hidden` in module"), "{}", stderr(&output));
}

/// A module with `pub(package)` items, one of each kind a use can name, and
/// a `pub` item for contrast.
const PACKAGE_ITEMS: &str = "pub struct Purchase:
  id: int in 0..1000
  note: str

pub(package) fn double(o: Purchase) -> int: o.id * 2

pub(package) const limit = 64

pub(package) type Kind = .big | .small

pub(package) struct Hook:
  name: str

pub fn total(a: Purchase, b: Purchase) -> int: a.id + b.id
";

/// `pub(package)`: the modules of the item's own package see it, whichever
/// way they name it (qualified, by-name import, constant, type, case, a
/// struct, a method call that finds a free function of the receiver's
/// module).
#[test]
fn a_package_item_is_seen_by_modules_of_its_package() {
    let dir = workspace(
        "package-same",
        &[
            (
                "main.lsc",
                "import frames
import frames.{double}

fn main[log]():
  o = frames.Purchase(id: 2, note: \"\")
  print(double(o))
  print(o.double())
  print(frames.double(o))
  print(frames.limit)
  print(frames.Kind.big.text())
  print(frames.Hook(name: \"x\").name)
  print(frames.total(o, o))
",
            ),
            ("frames/f.lsc", PACKAGE_ITEMS),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "4\n4\n4\n64\nbig\nx\n4\n");
}

/// Another package refuses each `pub(package)` item, with the help that
/// says what it is, as it refuses an item with no mark; the `pub` item
/// beside them stays in reach.
#[test]
fn a_package_item_is_refused_by_another_package() {
    let message = "is not `pub`: another package can use only its `pub` items";
    let help = "is `pub(package)`: only the modules of its own package can use it";
    for (name, main) in [
        (
            "qualified",
            "import lib\n\nfn main[log]():\n  print(lib.double(lib.Purchase(id: 2, note: \"\")))\n",
        ),
        ("braces", "import lib.{double}\n\nfn main(): pass\n"),
        ("constant", "import lib\n\nfn main[log](): print(lib.limit)\n"),
        ("type", "import lib\n\nfn f(k: lib.Kind) -> str: k.text()\n\nfn main(): pass\n"),
        ("struct", "import lib\n\nfn main[log](): print(lib.Hook(name: \"x\").name)\n"),
        (
            "method",
            "import lib\n\nfn main[log]():\n  o = lib.Purchase(id: 2, note: \"\")\n  print(o.double())\n",
        ),
    ] {
        let dir = workspace(
            &format!("package-other-{name}"),
            &[("app/main.lsc", main), ("lib/lib.lsc", PACKAGE_ITEMS)],
        );
        let output = lsc(&dir, &["check", "--dev", "app", "--dep", "lib=lib"]);
        assert!(!output.status.success(), "{name}: expected an error");
        let err = stderr(&output);
        assert!(err.contains(message), "{name}: expected `{message}` in:\n{err}");
        assert!(err.contains(help), "{name}: expected `{help}` in:\n{err}");
    }
    let dir = workspace(
        "package-other-pub",
        &[
            (
                "app/main.lsc",
                "import lib\n\nfn main[log]():\n  o = lib.Purchase(id: 2, note: \"\")\n  print(lib.total(o, o))\n",
            ),
            ("lib/lib.lsc", PACKAGE_ITEMS),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "lib=lib"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "4\n");
}

/// The "has no item" help lists a `pub(package)` item to a module of its
/// package and not to another package (`offeredNames`).
#[test]
fn the_offered_items_hold_a_package_item_only_for_its_package() {
    let sibling = workspace(
        "package-offered-same",
        &[
            ("main.lsc", "import frames\n\nfn main[log](): print(frames.nope())\n"),
            ("frames/f.lsc", PACKAGE_ITEMS),
        ],
    );
    let output = lsc(&sibling, &["check", "--dev", "main.lsc"]);
    let err = stderr(&output);
    let offered = err.lines().find(|l| l.contains("module `frames` has `")).unwrap_or_default();
    assert!(
        offered.contains("`double`") && offered.contains("`limit`") && offered.contains("`Hook`"),
        "{err}"
    );
    let other = workspace(
        "package-offered-other",
        &[
            ("app/main.lsc", "import lib\n\nfn main[log](): print(lib.nope())\n"),
            ("lib/lib.lsc", PACKAGE_ITEMS),
        ],
    );
    let output = lsc(&other, &["check", "--dev", "app", "--dep", "lib=lib"]);
    let err = stderr(&output);
    let offered = err.lines().find(|l| l.contains("module `lib` has `")).unwrap_or_default();
    assert!(offered.contains("`total`"), "{err}");
    for hidden in ["`double`", "`limit`", "`Hook`", "`Kind`"] {
        assert!(!offered.contains(hidden), "{hidden} offered to another package: {err}");
    }
}

/// An item with no mark is still refused to a sibling, and its help names
/// `pub(package)` before `pub`.
#[test]
fn an_unmarked_item_help_names_the_package_mark() {
    fails(
        "package-unmarked-help",
        &[
            ("main.lsc", "import frames\n\nfn main[log](): print(frames.hidden())\n"),
            ("frames/f.lsc", "fn hidden() -> int: 1\n"),
        ],
        &["check", "--dev", "main.lsc"],
        "help: write `pub(package)` before it to share it with this package's modules, or `pub` to export it",
    );
}

/// A module's `pub` item may not name a `pub(package)` type: another
/// package would hold a value of a type it cannot name. The error is at the
/// declaration, and says what to write.
#[test]
fn a_pub_item_naming_a_package_type_is_refused() {
    let plain = |item: &str| {
        format!(
            "`{item}` is `pub` but names `Hook`, which is `pub(package)`\n  help: make `Hook` `pub`, or `{item}` `pub(package)`"
        )
    };
    // A method takes no mark of its own: the help names its type.
    let method = "`S.take`, a method of `pub` type `S`, names `Hook`, which is `pub(package)`\n  help: make `Hook` `pub`, or `S` `pub(package)`";
    for (name, body, expected) in [
        ("param", "pub fn f(h: Hook) -> int: 1\n", plain("f")),
        ("return", "pub fn f() -> Hook: Hook(name: \"x\")\n", plain("f")),
        ("field", "pub struct S:\n  hook: Hook\n", plain("S")),
        ("nested", "pub fn f(hooks: List<Hook>) -> int: hooks.length()\n", plain("f")),
        ("alias", "pub type U = Hook | int\n", plain("U")),
        (
            "method",
            "pub struct S:\n  id: int\n\n  fn take(self, h: Hook) -> int: self.id\n",
            method.to_string(),
        ),
    ] {
        let hook = "pub(package) struct Hook:\n  name: str\n\n";
        let file = format!("{hook}{body}");
        let dir = workspace(
            &format!("package-signature-{name}"),
            &[("main.lsc", "import lib\n\nfn main(): pass\n"), ("lib/lib.lsc", file.as_str())],
        );
        let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(!output.status.success(), "{name}: expected an error");
        let err = stderr(&output);
        assert!(err.contains(&expected), "{name}: expected `{expected}` in:\n{err}");
    }
    // Both marks the way the help says: the type `pub`, or the item
    // `pub(package)`; and a `pub(package)` item may name one.
    for body in [
        "pub struct Hook:\n  name: str\n\npub fn f(h: Hook) -> int: 1\n",
        "pub(package) struct Hook:\n  name: str\n\npub(package) fn f(h: Hook) -> int: 1\n",
        "pub(package) struct Hook:\n  name: str\n\npub(package) struct S:\n  hook: Hook\n",
        "pub(package) struct Hook:\n  name: str\n\nfn f(h: Hook) -> int: 1\n",
        "pub struct Hook:\n  name: str\n\npub struct S:\n  id: int\n\n  fn take(self, h: Hook) -> int: self.id\n",
        "pub(package) struct Hook:\n  name: str\n\npub(package) struct S:\n  id: int\n\n  fn take(self, h: Hook) -> int: self.id\n",
    ] {
        let dir = workspace(
            "package-signature-ok",
            &[("main.lsc", "import lib\n\nfn main(): pass\n"), ("lib/lib.lsc", body)],
        );
        let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(output.status.success(), "{body}: {}", stderr(&output));
    }
}

/// `pub(package)` parses before every kind of declaration `pub` takes and
/// `lsc fmt` keeps it; a mark with another audience is refused.
#[test]
fn pub_package_round_trips_through_the_formatter() {
    let text = "pub(package) fn f() -> int:
  1

pub(package) struct S:
  id: int

pub(package) error struct Oops:
  why: str

pub(package) interface Shape:
  fn area(self) -> int

pub(package) type Kind = .big | .small

pub(package) const limit = 64

pub(package) gpu fn half(x: float32) -> float32:
  x * 0.5

fn main():
  pass
";
    let dir = workspace("package-fmt", &[("main.lsc", text)]);
    let output = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(output.status.success(), "{}{}", stdout(&output), stderr(&output));
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // Spaces inside the parentheses are written back as `pub(package)`.
    std::fs::write(dir.join("main.lsc"), text.replace("pub(package) fn", "pub( package ) fn")).unwrap();
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}{}", stdout(&output), stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), text);
    fails(
        "package-other-audience",
        &[("main.lsc", "pub(crate) fn f() -> int: 1\n\nfn main(): pass\n")],
        &["check", "--dev", "main.lsc"],
        "`pub(` takes `package`",
    );
    fails(
        "package-unit",
        &[("main.lsc", "pub(package) unit Meter\n\nfn main(): pass\n")],
        &["check", "--dev", "main.lsc"],
        "a `unit` declaration is not `pub`",
    );
}

/// The switch `lightscript/package-visibility`, off
/// (`packageVisibilityOn()` false in compiler/lsc/package_visibility.lsc):
/// `pub(package)` means `pub`, so another package names the item and a
/// `pub` item may name the type. The receipt run builds lsc with the
/// switch off and runs this with `--ignored`.
#[test]
#[ignore = "run with lsc built with packageVisibilityOn() false"]
fn with_the_switch_off_a_package_item_is_pub() {
    let dir = workspace(
        "package-off",
        &[
            (
                "app/main.lsc",
                "import lib\n\nfn main[log]():\n  o = lib.Purchase(id: 2, note: \"\")\n  print(lib.double(o))\n  print(o.double())\n  print(lib.limit)\n  print(lib.Hook(name: \"x\").name)\n",
            ),
            ("lib/lib.lsc", PACKAGE_ITEMS),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "lib=lib"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "4\n4\n64\nx\n");
    std::fs::write(
        dir.join("lib/lib.lsc"),
        "pub(package) struct Hook:\n  name: str\n\npub fn f(h: Hook) -> int: 1\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import lib\n\nfn main(): pass\n").unwrap();
    let output = lsc(&dir, &["check", "--dev", "app", "--dep", "lib=lib"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn transitive_deps_lsc_multi_hop_diamond_cycle_and_commands() {
    // 1. Multi-hop transitive deps.lsc: consumer -> mid -> leaf -> core,
    //    with NO leaf/core rows in consumer/deps.lsc. Verify check, build,
    //    run, test, and sources all stay green.
    let dir = workspace(
        "transitive-deps-multi-hop",
        &[
            ("core/core.lsc", "pub fn base() -> int in 0..100: 10\n"),
            ("leaf/deps.lsc", "[\n  Dep(name: \"core\", path: \"../core\")\n]\n"),
            ("leaf/leaf.lsc", "import core\n\npub fn val() -> int in 0..200: core.base() + 5\n"),
            ("mid/deps.lsc", "[\n  Dep(name: \"leaf\", path: \"../leaf\")\n]\n"),
            ("mid/mid.lsc", "import leaf\n\npub fn compute() -> int: leaf.val() * 2\n"),
            ("consumer/deps.lsc", "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n"),
            ("consumer/main.lsc", "import mid\n\nfn main[log]():\n  log(mid.compute())\n"),
            (
                "consumer/main.test.lsc",
                "import mid\nimport lsc/testing\n\ndescribe \"transitive\":\n  it \"computes through mid -> leaf -> core\":\n    testing.expectEqual(mid.compute(), 30)!\n",
            ),
        ],
    );
    let check = lsc(&dir, &["check", "consumer/main.lsc"]);
    assert!(check.status.success(), "check: {}", stderr(&check));
    let ran = lsc(&dir, &["run", "consumer/main.lsc"]);
    assert!(ran.status.success(), "run: {}", stderr(&ran));
    assert_eq!(stdout(&ran), "30\n");
    let built = lsc(&dir, &["build", "consumer/main.lsc", "-o", "consumer/out_bin"]);
    assert!(built.status.success(), "build: {}", stderr(&built));
    let exec = std::process::Command::new(dir.join("consumer/out_bin")).output().unwrap();
    assert!(exec.status.success(), "exec: {}", stderr(&exec));
    assert_eq!(stdout(&exec), "30\n");
    // `-o` overwrite protection includes transitive deps.lsc files.
    let mid_deps_before = std::fs::read_to_string(dir.join("mid/deps.lsc")).unwrap();
    let overwrite = lsc(&dir, &["build", "consumer/main.lsc", "-o", "mid/deps.lsc"]);
    assert!(!overwrite.status.success(), "expected -o overwrite refusal on transitive deps.lsc");
    assert!(
        stderr(&overwrite).contains("building mid/deps.lsc would overwrite it; pass `-o <out>`"),
        "{}",
        stderr(&overwrite)
    );
    assert_eq!(std::fs::read_to_string(dir.join("mid/deps.lsc")).unwrap(), mid_deps_before);
    let tested = lsc(&dir, &["test", "consumer"]);
    assert!(tested.status.success(), "test: {}{}", stdout(&tested), stderr(&tested));
    let sources = lsc(&dir, &["sources", "consumer/main.lsc"]);
    assert!(sources.status.success(), "sources: {}", stderr(&sources));
    let listed = stdout(&sources);
    assert!(listed.contains("consumer/main.lsc"), "{listed}");
    assert!(listed.contains("mid/mid.lsc"), "{listed}");
    assert!(listed.contains("leaf/leaf.lsc"), "{listed}");
    assert!(listed.contains("core/core.lsc"), "{listed}");
    // `--dep mid=mid` (without consumer/deps.lsc) also traverses mid/deps.lsc.
    std::fs::remove_file(dir.join("consumer/deps.lsc")).unwrap();
    let via_flag = lsc(&dir, &["run", "--dep", "mid=mid", "consumer/main.lsc"]);
    assert!(via_flag.status.success(), "via --dep: {}", stderr(&via_flag));
    assert_eq!(stdout(&via_flag), "30\n");

    // 2. Diamond dedup (same canonical path) + explicit root duplicate.
    let diamond = workspace(
        "transitive-deps-diamond",
        &[
            ("shared/s.lsc", "pub fn tag() -> str: \"ok\"\n"),
            ("a/deps.lsc", "[\n  Dep(name: \"shared\", path: \"../shared\")\n]\n"),
            ("a/a.lsc", "import shared\n\npub fn a() -> str: \"a:\" + shared.tag()\n"),
            ("b/deps.lsc", "[\n  Dep(name: \"shared\", path: \"../shared\")\n]\n"),
            ("b/b.lsc", "import shared\n\npub fn b() -> str: \"b:\" + shared.tag()\n"),
            (
                "app/deps.lsc",
                "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n]\n",
            ),
            ("app/main.lsc", "import a\nimport b\n\nfn main[log]():\n  log(a.a() + \" \" + b.b())\n"),
        ],
    );
    let ran_diamond = lsc(&diamond, &["run", "app/main.lsc"]);
    assert!(ran_diamond.status.success(), "diamond: {}", stderr(&ran_diamond));
    assert_eq!(stdout(&ran_diamond), "a:ok b:ok\n");
    // Root also duplicating `shared` at the same canonical folder is allowed.
    std::fs::write(
        diamond.join("app/deps.lsc"),
        "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n  Dep(name: \"shared\", path: \"../shared\")\n]\n",
    )
    .unwrap();
    let ran_dup = lsc(&diamond, &["run", "app/main.lsc"]);
    assert!(ran_dup.status.success(), "diamond+root: {}", stderr(&ran_dup));
    assert_eq!(stdout(&ran_dup), "a:ok b:ok\n");

    // 3. Two sibling dependency folders may bind the same local name to
    //    different directories in their own scoped `deps.lsc`, and diamond
    //    dependencies under different local names share one compiled package
    //    (so types from that package are identical across both importers).
    std::fs::create_dir_all(diamond.join("other_shared")).unwrap();
    std::fs::write(diamond.join("other_shared/s.lsc"), "pub fn tag() -> str: \"other\"\n").unwrap();
    std::fs::write(
        diamond.join("app/deps.lsc"),
        "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n]\n",
    )
    .unwrap();
    std::fs::write(diamond.join("b/deps.lsc"), "[\n  Dep(name: \"shared\", path: \"../other_shared\")\n]\n")
        .unwrap();
    let scoped_siblings = lsc(&diamond, &["run", "app/main.lsc"]);
    assert!(scoped_siblings.status.success(), "scoped siblings: {}", stderr(&scoped_siblings));
    assert_eq!(stdout(&scoped_siblings), "a:ok b:other\n");

    // 4. Root override wins: when root (`deps.lsc` or `--dep`) binds `shared`,
    //    its binding overrides a dependency folder's `deps.lsc` binding for
    //    `shared` without even walking the overridden target path.
    std::fs::create_dir_all(diamond.join("root_shared")).unwrap();
    std::fs::write(diamond.join("root_shared/s.lsc"), "pub fn tag() -> str: \"override\"\n").unwrap();
    std::fs::write(
        diamond.join("b/deps.lsc"),
        "[\n  Dep(name: \"shared\", path: \"../does_not_exist\")\n]\n",
    )
    .unwrap();
    std::fs::write(
        diamond.join("app/deps.lsc"),
        "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n  Dep(name: \"shared\", path: \"../root_shared\")\n]\n",
    )
    .unwrap();
    let root_override = lsc(&diamond, &["run", "app/main.lsc"]);
    assert!(root_override.status.success(), "root deps.lsc override: {}", stderr(&root_override));
    assert_eq!(stdout(&root_override), "a:override b:override\n");
    std::fs::write(
        diamond.join("app/deps.lsc"),
        "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n]\n",
    )
    .unwrap();
    let flag_override = lsc(&diamond, &["run", "--dep", "shared=root_shared", "app/main.lsc"]);
    assert!(flag_override.status.success(), "--dep override: {}", stderr(&flag_override));
    assert_eq!(stdout(&flag_override), "a:override b:override\n");

    // 5. Diamond under different local names shares one compiled package (type
    //    identity across `a` and `b`), and root does not inherit transitive names.
    let alias_diamond = workspace(
        "transitive-deps-alias-diamond",
        &[
            ("shared/s.lsc", "pub struct Token:\n  n: int\n"),
            ("a/deps.lsc", "[\n  Dep(name: \"s1\", path: \"../shared\")\n]\n"),
            ("a/a.lsc", "import s1\n\npub fn make() -> s1.Token: s1.Token(n: 9)\n"),
            ("b/deps.lsc", "[\n  Dep(name: \"s2\", path: \"../shared\")\n]\n"),
            ("b/b.lsc", "import s2\n\npub fn read(t: s2.Token) -> int: t.n\n"),
            (
                "app/deps.lsc",
                "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"b\", path: \"../b\")\n]\n",
            ),
            ("app/main.lsc", "import a\nimport b\n\nfn main[log]():\n  log(b.read(a.make()))\n"),
        ],
    );
    let ran_alias = lsc(&alias_diamond, &["run", "app/main.lsc"]);
    assert!(ran_alias.status.success(), "alias diamond: {}", stderr(&ran_alias));
    assert_eq!(stdout(&ran_alias), "9\n");
    // Root cannot directly import `s1` (private to `a/deps.lsc`).
    std::fs::write(
        alias_diamond.join("app/main.lsc"),
        "import a\nimport s1\n\nfn main[log]():\n  log(a.make().n)\n",
    )
    .unwrap();
    let private_dep = lsc(&alias_diamond, &["check", "app/main.lsc"]);
    assert!(!private_dep.status.success(), "root must not inherit a/deps.lsc names");
    assert!(stderr(&private_dep).contains("`import s1` names no module"), "{}", stderr(&private_dep));

    // 6. Cycles (a -> b -> a, self-cycle a -> a, and root -> a -> b -> root)
    //    terminate cleanly.
    let cycle = workspace(
        "transitive-deps-cycle",
        &[
            ("a/deps.lsc", "[\n  Dep(name: \"b\", path: \"../b\")\n  Dep(name: \"a\", path: \".\")\n]\n"),
            ("a/a.lsc", "import b\n\npub fn hi() -> str: b.word()\n"),
            (
                "b/deps.lsc",
                "[\n  Dep(name: \"a\", path: \"../a\")\n  Dep(name: \"rootapp\", path: \"../app\")\n]\n",
            ),
            ("b/b.lsc", "pub fn word() -> str: \"cycled\"\n"),
            ("app/deps.lsc", "[\n  Dep(name: \"a\", path: \"../a\")\n]\n"),
            ("app/main.lsc", "import a\n\nfn main[log]():\n  log(a.hi())\n"),
        ],
    );
    let ran_cycle = lsc(&cycle, &["run", "app/main.lsc"]);
    assert!(ran_cycle.status.success(), "cycle: {}", stderr(&ran_cycle));
    assert_eq!(stdout(&ran_cycle), "cycled\n");
}

#[test]
fn transitive_deps_lsc_sibling_clash_mix_and_registry_rules() {
    // 1. Scoped isolation: a dependency folder's own `deps.lsc` (including a
    //    standalone test self-alias like `Dep(name: "core", path: ".")`, or a
    //    dep pointing at a sibling's subdirectory) does NOT pollute root's or
    //    an unrelated sibling's namespace.
    let isolated = workspace(
        "transitive-deps-scoped-isolation",
        &[
            ("leaf/leaf.lsc", "pub fn n() -> int in 0..100: 7\n"),
            ("mid/deps.lsc", "[\n  Dep(name: \"leaf\", path: \"../leaf\")\n]\n"),
            ("mid/mid.lsc", "import leaf\n\npub fn n() -> int in 0..100: leaf.n()\n"),
            ("svc/core/core.lsc", "pub fn v() -> int in 0..100: 3\n"),
            ("svc/svc.lsc", "import core\n\npub fn v() -> int in 0..100: core.v()\n"),
            ("phaseclient/deps.lsc", "[\n  Dep(name: \"core\", path: \".\")\n]\n"),
            ("phaseclient/core.lsc", "pub fn p() -> int in 0..100: 5\n"),
            ("parts/deps.lsc", "[\n  Dep(name: \"core\", path: \"../svc/core\")\n]\n"),
            ("parts/parts.lsc", "pub fn q() -> int in 0..100: 2\n"),
            (
                "app/deps.lsc",
                "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"svc\", path: \"../svc\")\n  Dep(name: \"phaseclient\", path: \"../phaseclient\")\n  Dep(name: \"parts\", path: \"../parts\")\n]\n",
            ),
            ("app/leaf/leaf.lsc", "pub fn local() -> int in 0..100: 1\n"),
            (
                "app/main.lsc",
                "import mid\nimport leaf\nimport svc\nimport phaseclient\nimport parts\n\nfn main[log]():\n  log(mid.n() + leaf.local() + svc.v() + phaseclient.p() + parts.q())\n",
            ),
        ],
    );
    let ok = lsc(&isolated, &["run", "app/main.lsc"]);
    assert!(ok.status.success(), "scoped sibling/root dirs should pass: {}", stderr(&ok));
    assert_eq!(stdout(&ok), "18\n");
    // A dependency folder's OWN directory sharing a name with its OWN deps.lsc
    // entry is still refused.
    std::fs::create_dir_all(isolated.join("mid/leaf")).unwrap();
    std::fs::write(isolated.join("mid/leaf/local.lsc"), "pub fn x() -> int: 0\n").unwrap();
    let own_clash = lsc(&isolated, &["check", "app/main.lsc"]);
    assert!(!own_clash.status.success(), "dep's own subdir clashing with its own deps.lsc must fail");
    assert!(
        stderr(&own_clash).contains("the directory `leaf/` and the dependency `leaf` share a name"),
        "{}",
        stderr(&own_clash)
    );

    // 2. A dependency folder with both package.lsc and deps.lsc is refused.
    let mix = workspace(
        "transitive-deps-mix",
        &[
            ("leaf/leaf.lsc", "pub fn n() -> int: 1\n"),
            ("mid/deps.lsc", "[\n  Dep(name: \"leaf\", path: \"../leaf\")\n]\n"),
            (
                "mid/package.lsc",
                "Package(\n  name: \"me/mid\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
            ),
            ("mid/mid.lsc", "pub fn n() -> int: 1\n"),
            ("app/deps.lsc", "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n"),
            ("app/main.lsc", "import mid\n\nfn main[log]():\n  log(mid.n())\n"),
        ],
    );
    let mixed = lsc(&mix, &["check", "app/main.lsc"]);
    assert!(!mixed.status.success(), "mixed package.lsc + deps.lsc in dep folder must fail");
    assert!(stderr(&mixed).contains("`mid/deps.lsc` and package.lsc do not mix"), "{}", stderr(&mixed));

    // 3. A registry row in a transitive dep's deps.lsc fails clearly when not
    //    listed in root's deps.lsc, or when root's version/package disagrees.
    let reg = workspace(
        "transitive-deps-registry",
        &[
            ("mid/deps.lsc", "[\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"1.2\")\n]\n"),
            ("mid/mid.lsc", "pub fn n() -> int: 1\n"),
            ("app/deps.lsc", "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n"),
            ("app/main.lsc", "import mid\n\nfn main[log]():\n  log(mid.n())\n"),
        ],
    );
    let missing = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!missing.status.success(), "unlisted transitive registry row must fail");
    let err = stderr(&missing);
    assert!(
        err.contains("mid/deps.lsc:")
            && err.contains("must be listed and locked in the program's root `app/deps.lsc`")
            && err.contains("Dep(name: \"ext\", pkg: \"acme/ext\", version: \"1.2\")"),
        "unexpected registry error: {err}"
    );
    // Root lists an older version (1.0 < 1.2): refused clearly before lock lookup.
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"1.0\")\n]\n",
    )
    .unwrap();
    let too_old = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!too_old.status.success(), "insufficient root version must fail");
    assert!(
        stderr(&too_old).contains("needs version `1.2` here, which `1.0` in `app/deps.lsc` does not meet"),
        "{}",
        stderr(&too_old)
    );
    // Root and dependency on different version lines (2.0 vs 1.2, and 0.2 vs 0.1):
    // refused naming both version lines without misleading "at least" advice.
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"2.0\")\n]\n",
    )
    .unwrap();
    let cross_major = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!cross_major.status.success(), "different major version lines must fail");
    let cross_major_err = stderr(&cross_major);
    assert!(
        cross_major_err
            .contains("is on version line `1.2` here and `2.0` in `app/deps.lsc` (different version lines)")
            && !cross_major_err.contains("at least"),
        "{cross_major_err}"
    );
    std::fs::write(
        reg.join("mid/deps.lsc"),
        "[\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"0.1\")\n]\n",
    )
    .unwrap();
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"0.2\")\n]\n",
    )
    .unwrap();
    let cross_zero = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!cross_zero.status.success(), "different 0.y version lines must fail");
    let cross_zero_err = stderr(&cross_zero);
    assert!(
        cross_zero_err
            .contains("is on version line `0.1` here and `0.2` in `app/deps.lsc` (different version lines)")
            && !cross_zero_err.contains("at least"),
        "{cross_zero_err}"
    );
    std::fs::write(
        reg.join("mid/deps.lsc"),
        "[\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"1.2\")\n]\n",
    )
    .unwrap();
    // Root lists a different package under the same name: refused clearly.
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", pkg: \"other/ext\", version: \"1.2\")\n]\n",
    )
    .unwrap();
    let wrong_pkg = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!wrong_pkg.status.success(), "different package under same name must fail");
    assert!(
        stderr(&wrong_pkg)
            .contains("the dependency `ext` is `acme/ext` here and `other/ext` in `app/deps.lsc`"),
        "{}",
        stderr(&wrong_pkg)
    );
    // Root lists a path dep under the same name: refused clearly.
    std::fs::create_dir_all(reg.join("local_ext")).unwrap();
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", path: \"../local_ext\")\n]\n",
    )
    .unwrap();
    let path_vs_reg = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!path_vs_reg.status.success(), "path vs registry conflict must fail");
    assert!(
        stderr(&path_vs_reg)
            .contains("is a registry package (`acme/ext`) here and `local_ext` in `app/deps.lsc`"),
        "{}",
        stderr(&path_vs_reg)
    );
    // Reverse: dependency lists a path dep under the same name as a root registry row.
    std::fs::write(reg.join("mid/deps.lsc"), "[\n  Dep(name: \"ext\", path: \"../local_ext\")\n]\n").unwrap();
    std::fs::write(
        reg.join("app/deps.lsc"),
        "[\n  Dep(name: \"mid\", path: \"../mid\")\n  Dep(name: \"ext\", pkg: \"acme/ext\", version: \"1.2\")\n]\n",
    )
    .unwrap();
    let dep_path_vs_root_reg = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!dep_path_vs_root_reg.status.success(), "dep path vs root registry conflict must fail");
    assert!(
        stderr(&dep_path_vs_root_reg).contains("here and a registry package in `app/deps.lsc`: give it once"),
        "{}",
        stderr(&dep_path_vs_root_reg)
    );
    // 4. Missing target directory and syntax errors in a dependency's `deps.lsc`
    //    are refused naming `mid/deps.lsc` with line and column.
    std::fs::write(reg.join("app/deps.lsc"), "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n").unwrap();
    std::fs::write(reg.join("mid/deps.lsc"), "[\n  Dep(name: \"missing\", path: \"../no_such_dir\")\n]\n")
        .unwrap();
    let missing_dir = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!missing_dir.status.success(), "missing transitive target dir must fail");
    let missing_err = stderr(&missing_dir);
    assert!(
        missing_err.contains("mid/deps.lsc:2:3: error:") && missing_err.contains("which is not a directory"),
        "{missing_err}"
    );
    std::fs::write(reg.join("mid/deps.lsc"), "[\n  Dep(name: \"broken\"\n]\n").unwrap();
    let bad_syntax = lsc(&reg, &["check", "app/main.lsc"]);
    assert!(!bad_syntax.status.success(), "broken transitive deps.lsc syntax must fail");
    let syntax_err = stderr(&bad_syntax);
    assert!(syntax_err.starts_with("mid/deps.lsc:") && syntax_err.contains(": error:"), "{syntax_err}");
}
