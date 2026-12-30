//! End-to-end CLI tests for opt-in `lsc fix --waits`
//! (compiler/lsc/fix_waits_sig.lsc).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_waits")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn fix_waits_annotates_package_idempotently_and_stays_formatted() {
    let dir = workspace("package");
    std::fs::create_dir_all(dir.join("store")).unwrap();
    let store_src = "\
pub interface Store:
  fn read[fs](self, path: str) -> str | IoError
  fn label(self) -> str

pub struct DiskStore impl Store:
  root: str

  fn read[fs](self, path: str) -> str | IoError:
    text <= fs.readTextStrict(path)
    text

  fn label(self) -> str:
    self.root
";
    let main_src = "\
import store

// Leading comment before generic waiting helper.
fn fetchFrom<T: store.Store>[fs](
  // Store instance.
  s: T
  path: str
) -> str | IoError:  // trailing comment
  out <= s.read(path)
  out

fn already[fs](p: str) waits -> str | IoError:
  out <= fs.readTextStrict(p)
  out

fn pure(x: int) -> int:
  x.add(1, saturate)

gpu fn kernel(i: uint32, mut out: GpuBuffer<int32>):
  now out.set(i, 1)

fn main[fs]():
  d = store.DiskStore(root: \".\")
  _ = pure(1)
  _ = d.label()
  _ <= fetchFrom(d, \"a.txt\")
  _ <= already(\"b.txt\")
";
    std::fs::write(dir.join("store/store.lsc"), store_src).unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();

    // Plain `lsc fix --check` does not run `--waits` (opt-in only).
    let plain = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(plain.status.success(), "plain lsc fix should leave waits untouched:\n{}", said(&plain));

    // `--check` reports all 4 waiting signatures and writes nothing.
    let dry = lsc(&dir, &["fix", "--waits", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    assert!(
        dry_text.contains("lsc fix --waits: 4 would be annotated"),
        "expected 4 sites in --check:\n{dry_text}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main_src);
    assert_eq!(std::fs::read_to_string(dir.join("store/store.lsc")).unwrap(), store_src);

    // Apply `--waits --exit-changed`: annotates all 4 and exits 3.
    let apply = lsc(&dir, &["fix", "--waits", "--exit-changed", "main.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3 with --exit-changed:\n{}", said(&apply));
    let apply_text = said(&apply);
    assert!(apply_text.contains("lsc fix --waits: 4 annotated"), "expected 4 annotated:\n{apply_text}");

    let fixed_store = std::fs::read_to_string(dir.join("store/store.lsc")).unwrap();
    let fixed_main = std::fs::read_to_string(dir.join("main.lsc")).unwrap();

    assert!(
        fixed_store.contains("  fn read[fs](self, path: str) waits -> str | IoError\n"),
        "Store.read missing waits:\n{fixed_store}"
    );
    assert!(
        fixed_store.contains("  fn label(self) -> str\n"),
        "Store.label should stay untouched:\n{fixed_store}"
    );
    assert!(
        fixed_store.contains("  fn read[fs](self, path: str) waits -> str | IoError:\n"),
        "DiskStore.read missing waits:\n{fixed_store}"
    );
    assert!(
        fixed_main.contains(") waits -> str | IoError:  // trailing comment\n"),
        "fetchFrom missing waits or dropped comment:\n{fixed_main}"
    );
    assert!(
        fixed_main.contains("fn already[fs](p: str) waits -> str | IoError:\n"),
        "already should stay single waits:\n{fixed_main}"
    );
    assert!(fixed_main.contains("fn pure(x: int) -> int:\n"), "pure should stay untouched:\n{fixed_main}");
    assert!(
        fixed_main.contains("gpu fn kernel(i: uint32, mut out: GpuBuffer<int32>):\n"),
        "gpu fn should stay untouched:\n{fixed_main}"
    );
    assert!(fixed_main.contains("fn main[fs]() waits:\n"), "main missing waits:\n{fixed_main}");

    // Output passes `lsc fmt --check` and `lsc check --no-fix` cleanly.
    let fmt = lsc(&dir, &["fmt", "--check", "main.lsc", "store/store.lsc"]);
    assert!(fmt.status.success(), "lsc fmt --check failed:\n{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));

    // Idempotency: second run makes 0 edits and exits 0 even with --check / --exit-changed.
    let second_check = lsc(&dir, &["fix", "--waits", "--check", "main.lsc"]);
    assert!(second_check.status.success(), "second --check should exit 0:\n{}", said(&second_check));
    assert!(said(&second_check).contains("lsc fix --waits: 0 would be annotated"), "{}", said(&second_check));

    let second_apply = lsc(&dir, &["fix", "--waits", "--exit-changed", "main.lsc"]);
    assert!(
        second_apply.status.success(),
        "second apply with --exit-changed should exit 0:\n{}",
        said(&second_apply)
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), fixed_main);
    assert_eq!(std::fs::read_to_string(dir.join("store/store.lsc")).unwrap(), fixed_store);
}

#[test]
fn fix_waits_refuses_mixing_with_other_fix_modes() {
    let dir = workspace("refuse-mix");
    std::fs::write(dir.join("a.lsc"), "fn main():\n  pass\n").unwrap();

    for other in [
        "--prod",
        "--fmt",
        "--fluent",
        "--flag-catch",
        "--hand-json",
        "--docstrings",
        "--str",
        "--inline-contracts",
        "--generic-bounds",
        "--tighten-exports",
        "--saturate",
        "--errors-only",
        "--prod-prints",
        "--automatic",
    ] {
        let out = lsc(&dir, &["fix", "--waits", other, "a.lsc"]);
        assert!(!out.status.success(), "`lsc fix --waits {other}` should fail:\n{}", said(&out));
        let text = said(&out);
        assert!(text.contains("does not mix"), "`lsc fix --waits {other}` should explain refusal:\n{text}");
    }

    let pkg_only = lsc(&dir, &["fix", "--waits", "--rule", "package-only", "a.lsc"]);
    assert!(!pkg_only.status.success(), "{}", said(&pkg_only));
    assert!(said(&pkg_only).contains("does not mix"), "{}", said(&pkg_only));
}

#[test]
fn fix_waits_tests_flag_annotates_colocated_test_files() {
    let dir = workspace("colocated-tests");
    let pkg = dir.join("pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("package.lsc"),
        "Package(name: \"acme/pkg\", version: \"0.1.0\", capabilities: [fs.read])\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("lib.lsc"),
        r#"pub fn readOne[fs.read](p: str) -> str | IoError:
  out <= fs.readTextStrict(p)
  out
"#,
    )
    .unwrap();
    std::fs::write(
        pkg.join("main.lsc"),
        r#"fn main[fs.read]():
  _ <= readOne("pkg/package.lsc")
"#,
    )
    .unwrap();
    std::fs::write(
        pkg.join("lib.test.lsc"),
        r#"error struct CheckError:
  message: str

fn checkContains(got: str) -> null | CheckError:
  if not got.contains("acme/pkg"): return CheckError(message: "mismatch")
  null

fn helperRead[fs.read](p: str) -> str | IoError:
  out <= readOne(p)
  out

fn pureHelper(x: int) -> int:
  x.add(1, saturate)

describe "pkg" [fs.read]:
  it "reads through helper":
    got <= helperRead("pkg/package.lsc")!
    checkContains(got)!
"#,
    )
    .unwrap();

    // Without `--tests`, only `lib.lsc` and `main.lsc` are scanned (`lib.test.lsc` stays untouched).
    let no_tests = lsc(&dir, &["fix", "--waits", "--check", "pkg"]);
    assert_eq!(no_tests.status.code(), Some(3), "{}", said(&no_tests));
    assert!(said(&no_tests).contains("lsc fix --waits: 2 would be annotated"), "{}", said(&no_tests));

    // `--tests` without `--waits` is refused cleanly.
    let lone_tests = lsc(&dir, &["fix", "--tests", "pkg"]);
    assert!(!lone_tests.status.success(), "{}", said(&lone_tests));
    assert!(said(&lone_tests).contains("--waits"), "{}", said(&lone_tests));

    // `--waits --tests --check` finds `readOne`, real `main` (renamed internally to
    // `main$program` in test builds, displayed as `main`), and `helperRead`, while
    // skipping synthetic `testMain` (`writtenLines()`) and `describe`/`it` blocks.
    let dry = lsc(&dir, &["fix", "--waits", "--tests", "--check", "pkg"]);
    let dry_text = said(&dry);
    assert_eq!(dry.status.code(), Some(3), "{dry_text}");
    assert!(dry_text.contains("lsc fix --waits: 3 would be annotated"), "{dry_text}");
    assert!(dry_text.contains("pkg/main.lsc:1: note: `main` would gain `waits`"), "{dry_text}");
    assert!(!dry_text.contains("main$program"), "note leaked internal programMain:\n{dry_text}");
    assert!(!dry_text.contains("not repaired"), "unexpected unplaced site:\n{dry_text}");

    // Apply `--waits --tests --exit-changed`: annotates all 3 and exits 3.
    let apply = lsc(&dir, &["fix", "--waits", "--tests", "--exit-changed", "pkg"]);
    let apply_text = said(&apply);
    assert_eq!(apply.status.code(), Some(3), "{apply_text}");
    assert!(apply_text.contains("lsc fix --waits: 3 annotated"), "{apply_text}");
    assert!(!apply_text.contains("not repaired"), "unexpected unplaced site:\n{apply_text}");

    let fixed_lib = std::fs::read_to_string(pkg.join("lib.lsc")).unwrap();
    let fixed_main = std::fs::read_to_string(pkg.join("main.lsc")).unwrap();
    let fixed_test = std::fs::read_to_string(pkg.join("lib.test.lsc")).unwrap();
    assert!(fixed_lib.contains("pub fn readOne[fs.read](p: str) waits -> str | IoError:\n"));
    assert!(fixed_main.contains("fn main[fs.read]() waits:\n"));
    assert!(fixed_test.contains("fn helperRead[fs.read](p: str) waits -> str | IoError:\n"));
    assert!(fixed_test.contains("fn pureHelper(x: int) -> int:\n"));
    assert!(fixed_test.contains("describe \"pkg\" [fs.read]:\n"));
    assert!(fixed_test.contains("  it \"reads through helper\":\n"));

    // Output passes `lsc fmt --check`, `lsc test`, and is idempotent.
    let fmt = lsc(&dir, &["fmt", "--check", "pkg/lib.lsc", "pkg/main.lsc", "pkg/lib.test.lsc"]);
    assert!(fmt.status.success(), "{}", said(&fmt));
    let tested = lsc(&dir, &["test", "pkg"]);
    assert!(tested.status.success(), "{}", said(&tested));
    let second = lsc(&dir, &["fix", "--waits", "--tests", "--check", "pkg"]);
    assert!(second.status.success(), "{}", said(&second));
    assert!(said(&second).contains("lsc fix --waits: 0 would be annotated"), "{}", said(&second));
}

#[test]
fn fix_waits_reads_dom_package_manifest_target() {
    let dir = workspace("dom-manifest");
    let pkg = dir.join("pagepkg");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("package.lsc"),
        "Package(name: \"acme/pagepkg\", version: \"0.1.0\", targets: [dom], capabilities: [storage])\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("page.lsc"),
        r#"pub interface Store:
  fn get[storage](self, key: str) -> str | null | IoError

pub struct BrowserStore impl Store:
  prefix: str

  fn get[storage](self, key: str) -> str | null | IoError:
    out <= storage.get(f'${self.prefix}:${key}')
    out

pub fn load[storage](s: Store, key: str) -> str | null | IoError:
  out <= s.get(key)
  out

pub fn label(name: str) -> str:
  name
"#,
    )
    .unwrap();

    // `--tests` on a `dom`-manifest package refuses with the standard `--target dom` message.
    let bad_tests = lsc(&dir, &["fix", "--waits", "--tests", "pagepkg"]);
    assert!(!bad_tests.status.success(), "{}", said(&bad_tests));
    assert!(said(&bad_tests).contains("--target dom"), "{}", said(&bad_tests));

    // Plain `lsc fix --waits pagepkg` reads `targets: [dom]` from `package.lsc`.
    let dry = lsc(&dir, &["fix", "--waits", "--check", "pagepkg"]);
    assert_eq!(dry.status.code(), Some(3), "{}", said(&dry));
    assert!(said(&dry).contains("lsc fix --waits: 3 would be annotated"), "{}", said(&dry));

    let apply = lsc(&dir, &["fix", "--waits", "--exit-changed", "pagepkg"]);
    assert_eq!(apply.status.code(), Some(3), "{}", said(&apply));
    assert!(said(&apply).contains("lsc fix --waits: 3 annotated"), "{}", said(&apply));

    let fixed = std::fs::read_to_string(pkg.join("page.lsc")).unwrap();
    assert!(fixed.contains("  fn get[storage](self, key: str) waits -> str | null | IoError\n"));
    assert!(fixed.contains("  fn get[storage](self, key: str) waits -> str | null | IoError:\n"));
    assert!(fixed.contains("pub fn load[storage](s: Store, key: str) waits -> str | null | IoError:\n"));
    assert!(fixed.contains("pub fn label(name: str) -> str:\n"));

    let fmt = lsc(&dir, &["fmt", "--check", "pagepkg/page.lsc"]);
    assert!(fmt.status.success(), "{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "--target", "dom", "--lib", "pagepkg"]);
    assert!(chk.status.success(), "{}", said(&chk));
    let second = lsc(&dir, &["fix", "--waits", "--check", "pagepkg"]);
    assert!(second.status.success(), "{}", said(&second));
    assert!(said(&second).contains("lsc fix --waits: 0 would be annotated"), "{}", said(&second));
}

/// `lsc fix --waits --runtime --check` (compiler/lsc/fix_waits_sig.lsc,
/// `waitsRuntimeTool`): `--runtime` without `--waits --check`, or with a flag
/// that needs a checked program, is refused; a file it can't read or parse
/// fails the run, named, and is never counted as a unit with no wait.
#[test]
fn fix_waits_runtime_refuses_other_forms_and_fails_on_unread_files() {
    let dir = workspace("runtime");
    std::fs::write(dir.join("quiet.lsc"), "fn quiet():\n  z = f()\n").unwrap();
    std::fs::write(dir.join("broken.lsc"), "fn broken(:\n").unwrap();
    std::fs::write(dir.join("bytes.lsc"), [0xff, 0xfe, b'\n']).unwrap();

    for args in [
        &["fix", "--runtime", "quiet.lsc"][..],
        &["fix", "--waits", "--runtime", "quiet.lsc"][..],
        &["fix", "--runtime", "--check", "quiet.lsc"][..],
    ] {
        let out = lsc(&dir, args);
        let text = said(&out);
        assert!(!out.status.success(), "`lsc {}` should be refused:\n{text}", args.join(" "));
        assert!(
            text.contains("`--runtime` checks the runtime's own units"),
            "`lsc {}` should say `--runtime` only checks:\n{text}",
            args.join(" ")
        );
    }

    for extra in [
        &["--tests"][..],
        &["--exit-changed"][..],
        &["--root-only"][..],
        &["--target", "node"][..],
        &["--dep", "other=."][..],
    ] {
        let mut args = vec!["fix", "--waits", "--runtime", "--check"];
        args.extend_from_slice(extra);
        args.push("quiet.lsc");
        let out = lsc(&dir, &args);
        let text = said(&out);
        assert!(!out.status.success(), "`lsc {}` should be refused:\n{text}", args.join(" "));
        assert!(
            text.contains("`--waits --runtime` parses each file alone"),
            "`lsc {}` should name what `--runtime` takes:\n{text}",
            args.join(" ")
        );
    }

    let quiet = lsc(&dir, &["fix", "--waits", "--runtime", "--check", "quiet.lsc"]);
    assert_eq!(quiet.status.code(), Some(0), "{}", said(&quiet));
    assert!(
        said(&quiet).contains("lsc fix --waits --runtime: 0 waiting functions in 1 file"),
        "{}",
        said(&quiet)
    );

    for (file, named) in [
        ("broken.lsc", "broken.lsc:1:"),
        ("bytes.lsc", "cannot read bytes.lsc"),
        ("missing.lsc", "cannot read missing.lsc"),
    ] {
        let out = lsc(&dir, &["fix", "--waits", "--runtime", "--check", "quiet.lsc", file]);
        let text = said(&out);
        assert_eq!(out.status.code(), Some(1), "`{file}` should fail the run:\n{text}");
        assert!(text.contains(named), "`{file}` should be named ({named}):\n{text}");
        assert!(
            text.contains("lsc fix --waits --runtime: 0 waiting functions in 2 files"),
            "the summary should still count both files:\n{text}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fix_waits_calls_preserves_waited_bindings_and_migrates_nested_arguments() {
    let dir = workspace("waited-bindings");
    let source = "\
fn read(n: int) waits -> int:
  n

fn maybe(n: int) waits -> int | null:
  n

fn main[task, clock]() waits:
  [first, last] <= [read(read(1)), read(2)]
  _ <= within(ms: read(100), read(read(6)))
  h = task within(ms: read(200), read(read(7)))
  _ <= h
  if x <:= maybe(read(3)): _ = x
  while y <:= maybe(4):
    _ = y
    break
  if z := maybe(5): _ = z
  _ = first.add(last, saturate)
";
    let expected = source
        .replace("read(read(1))", "read(read(1).await)")
        .replace("maybe(read(3))", "maybe(read(3).await)")
        .replace("z := maybe(5)", "z := maybe(5).await")
        .replace("read(100)", "read(100).await")
        .replace("read(200)", "read(200).await")
        .replace("read(6)", "read(6).await")
        .replace("read(7)", "read(7).await");
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let first = lsc(&dir, &["fix", "--waits", "--calls", "main.lsc"]);
    assert!(first.status.success(), "{}", said(&first));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected);
    let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(check.status.success(), "{}", said(&check));
    let second = lsc(&dir, &["fix", "--waits", "--calls", "--check", "main.lsc"]);
    assert!(second.status.success(), "{}", said(&second));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), expected);
}
