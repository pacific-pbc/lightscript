//! End-to-end CLI tests for opt-in `lsc fix --inline-contracts`
//! (compiler/lsc/fix_inline_contracts.lsc).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    lsc_with(dir, args, &[])
}

/// `lsc` with `env` set, each `(name, Some(value))`, or left out of the
/// environment, each `(name, None)`.
fn lsc_with(dir: &Path, args: &[&str], env: &[(&str, Option<&str>)]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off");
    for (name, value) in env {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command.output().unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_inline_contracts")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn fix_inline_contracts_annotates_exported_blocks_and_generators_idempotently() {
    let dir = workspace("package-blocks-gens");
    std::fs::create_dir_all(dir.join("arith")).unwrap();
    let arith_src = "\
// Leading comment before exported generic block function.
/// Runs `f` on `x`.
@prefer(\"other\")
pub fn apply<T>(x: T, f: (T) -> T) -> T:
  f(x)

'''Yields `x` twice.'''
pub(package) fn pair(x: int) -> Seq<int>:
  yield x
  yield x

@inline
pub fn already(x: int, f: (int) -> int) -> int:
  f(x)

fn privateBlock(x: int, f: (int) -> int) -> int:
  f(x)

fn privateGen(x: int) -> Seq<int>:
  yield x

pub fn ordinaryLeaf(a: int, b: int) -> int:
  a.add(b, saturate)

pub struct Counter:
  n: int

  fn get(self) -> int:
    self.n

  /// Runs `f` with `n`.
  fn withN(self, f: (int) -> int) -> int:
    f(self.n)

struct Hidden:
  v: int

  fn withV(self, f: (int) -> int) -> int:
    f(self.v)
";
    let main_src = "\
import arith

fn localBlock(x: int, f: (int) -> int) -> int:
  f(x)

gpu fn kernel(i: uint32, mut out: GpuBuffer<int32>):
  now out.set(i, 1)

fn main():
  c = arith.Counter(n: 5)
  _ = arith.apply(c.get()): v => v.add(1, saturate)
  for v in arith.pair(2):
    _ = v
  _ = arith.already(4): v => v
  _ = arith.ordinaryLeaf(1, 2)
  _ = c.get()
  _ = c.withN(): v => v
  _ = localBlock(7): v => v
";
    std::fs::write(dir.join("arith/arith.lsc"), arith_src).unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();

    // Plain `lsc fix --check` does not run `--inline-contracts` (opt-in only).
    let plain = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(plain.status.success(), "plain lsc fix should leave @inline untouched:\n{}", said(&plain));

    // `--check` reports only exported block functions and generators, not ordinary leaves.
    let dry = lsc(&dir, &["fix", "--inline-contracts", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    assert!(
        dry_text.contains("lsc fix --inline-contracts: 3 would be annotated"),
        "expected 3 sites (apply, pair, Counter.withN) in --check:\n{dry_text}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main_src);
    assert_eq!(std::fs::read_to_string(dir.join("arith/arith.lsc")).unwrap(), arith_src);

    // Apply `--inline-contracts --exit-changed`: annotates all 3 and exits 3.
    let apply = lsc(&dir, &["fix", "--inline-contracts", "--exit-changed", "main.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3 with --exit-changed:\n{}", said(&apply));
    assert!(
        said(&apply).contains("lsc fix --inline-contracts: 3 annotated"),
        "expected 3 annotated:\n{}",
        said(&apply)
    );

    let fixed_arith = std::fs::read_to_string(dir.join("arith/arith.lsc")).unwrap();
    let fixed_main = std::fs::read_to_string(dir.join("main.lsc")).unwrap();

    assert!(
        fixed_arith.contains(
            "// Leading comment before exported generic block function.\n/// Runs `f` on `x`.\n@prefer(\"other\")\n@inline\npub fn apply<T>(x: T, f: (T) -> T) -> T:\n"
        ),
        "apply missing @inline or lost comments/annotations:\n{fixed_arith}"
    );
    assert!(
        fixed_arith.contains("'''Yields `x` twice.'''\n@inline\npub(package) fn pair(x: int) -> Seq<int>:\n"),
        "pair missing @inline or lost docstring:\n{fixed_arith}"
    );
    assert!(
        fixed_arith.contains("@inline\npub fn already(x: int, f: (int) -> int) -> int:\n")
            && !fixed_arith.contains("@inline\n@inline"),
        "already should keep a single @inline:\n{fixed_arith}"
    );
    assert!(
        !fixed_arith.contains("@inline\nfn privateBlock("),
        "privateBlock should stay untouched:\n{fixed_arith}"
    );
    assert!(
        !fixed_arith.contains("@inline\nfn privateGen("),
        "privateGen should stay untouched:\n{fixed_arith}"
    );
    assert!(
        !fixed_arith.contains("@inline\npub fn ordinaryLeaf("),
        "ordinary exported leaf should stay unmarked without --hot-leaves:\n{fixed_arith}"
    );
    assert!(
        !fixed_arith.contains("@inline\n  fn get(self) -> int:"),
        "Counter.get ordinary leaf should stay unmarked without --hot-leaves:\n{fixed_arith}"
    );
    assert!(
        fixed_arith
            .contains("  /// Runs `f` with `n`.\n  @inline\n  fn withN(self, f: (int) -> int) -> int:\n"),
        "Counter.withN missing @inline:\n{fixed_arith}"
    );
    assert!(
        !fixed_arith.contains("@inline\n  fn withV(self, f: (int) -> int) -> int:"),
        "Hidden.withV should stay untouched:\n{fixed_arith}"
    );
    assert_eq!(fixed_main, main_src, "main.lsc had no exported inline contracts");

    // Output passes `lsc fmt --check` and `lsc check --no-fix` cleanly.
    let fmt = lsc(&dir, &["fmt", "--check", "main.lsc", "arith/arith.lsc"]);
    assert!(fmt.status.success(), "lsc fmt --check failed:\n{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));

    // Idempotency: second run makes 0 edits and exits 0.
    let second_check = lsc(&dir, &["fix", "--inline-contracts", "--check", "main.lsc"]);
    assert!(second_check.status.success(), "second --check should exit 0:\n{}", said(&second_check));
    assert!(
        said(&second_check).contains("lsc fix --inline-contracts: 0 would be annotated"),
        "{}",
        said(&second_check)
    );
    let second_apply = lsc(&dir, &["fix", "--inline-contracts", "--exit-changed", "main.lsc"]);
    assert!(second_apply.status.success(), "second apply should exit 0:\n{}", said(&second_apply));
    assert_eq!(std::fs::read_to_string(dir.join("arith/arith.lsc")).unwrap(), fixed_arith);
}

#[test]
fn fix_inline_contracts_marks_profiled_hot_leaves_including_generics() {
    let dir = workspace("hot-leaves");
    std::fs::create_dir_all(dir.join("arith")).unwrap();
    let arith_src = "\
pub fn plus(a: int, b: int) -> int:
  a.add(b, saturate)

pub fn cold(a: int, b: int) -> int:
  a.sub(b, saturate)

pub fn id<T>(x: T) -> T:
  x

fn helper(x: int) -> int:
  x.add(2, saturate)

pub struct Counter:
  n: int

  fn get(self) -> int:
    self.n

struct Hidden:
  v: int

  fn read(self) -> int:
    self.v

pub fn usePrivate(x: int) -> int:
  h = Hidden(v: helper(x))
  h.read()
";
    let main_src = "\
import arith

fn main():
  c = arith.Counter(n: 5)
  _ = arith.plus(1, 2)
  _ = arith.cold(3, 1)
  _ = arith.id(9)
  _ = arith.usePrivate(3)
  _ = c.get()
";
    let profile = "\
# Benchmark hot leaves
arith::plus
arith.plus
arith::id<01ab>
arith::id<02cd>
arith.Counter.get
arith::helper
arith.helper
arith::usePrivate
other::missing
";
    std::fs::write(dir.join("arith/arith.lsc"), arith_src).unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();
    std::fs::write(dir.join("hot.txt"), profile).unwrap();

    // Supports `--hot-leaves=<path>` (via shared `valueFlags` / `splitFlagValues`)
    // as well as `--hot-leaves <path>`.
    let dry = lsc(&dir, &["fix", "--inline-contracts", "--hot-leaves=hot.txt", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    assert!(
        dry_text.contains("lsc fix --inline-contracts: 3 would be annotated"),
        "expected 3 profiled hot leaves (plus, id, Counter.get):\n{dry_text}"
    );
    assert!(
        dry_text.contains("`--hot-leaves` entry `arith::helper` not annotated: private"),
        "expected private note for arith::helper in --check:\n{dry_text}"
    );
    assert!(
        dry_text.contains("`--hot-leaves` entry `arith.helper` not annotated: private"),
        "expected private note for arith.helper alias in --check:\n{dry_text}"
    );
    assert!(
        dry_text.contains(
            "`--hot-leaves` entry `arith::usePrivate` not annotated: not a leaf under native lowering for "
        ),
        "expected non-leaf note for arith::usePrivate in --check:\n{dry_text}"
    );
    assert!(
        dry_text.contains("lsc fix --inline-contracts: 1 `--hot-leaves` entry matched no owned declaration"),
        "expected unmatched count note in --check:\n{dry_text}"
    );

    let apply =
        lsc(&dir, &["fix", "--inline-contracts", "--hot-leaves", "hot.txt", "--exit-changed", "main.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3:\n{}", said(&apply));
    let apply_text = said(&apply);
    assert!(
        apply_text.contains("`--hot-leaves` entry `arith::helper` not annotated: private"),
        "expected private note in write mode:\n{apply_text}"
    );
    assert!(
        apply_text.contains("`--hot-leaves` entry `arith.helper` not annotated: private"),
        "expected private note for arith.helper alias in write mode:\n{apply_text}"
    );
    assert!(
        apply_text.contains(
            "`--hot-leaves` entry `arith::usePrivate` not annotated: not a leaf under native lowering for "
        ),
        "expected non-leaf note in write mode:\n{apply_text}"
    );
    assert!(
        apply_text
            .contains("lsc fix --inline-contracts: 1 `--hot-leaves` entry matched no owned declaration"),
        "expected unmatched count note in write mode:\n{apply_text}"
    );

    let fixed = std::fs::read_to_string(dir.join("arith/arith.lsc")).unwrap();
    assert!(fixed.contains("@inline\npub fn plus(a: int, b: int) -> int:\n"), "{fixed}");
    assert!(fixed.contains("@inline\npub fn id<T>(x: T) -> T:\n"), "{fixed}");
    assert!(fixed.contains("  @inline\n  fn get(self) -> int:\n"), "{fixed}");
    assert!(!fixed.contains("@inline\npub fn cold("), "unprofiled leaf must stay unmarked:\n{fixed}");
    assert!(!fixed.contains("@inline\nfn helper("), "profiled private leaf must stay unmarked:\n{fixed}");
    assert!(
        !fixed.contains("@inline\npub fn usePrivate("),
        "profiled non-leaf (FrameAddr) must stay unmarked:\n{fixed}"
    );

    let fmt = lsc(&dir, &["fmt", "--check", "main.lsc", "arith/arith.lsc"]);
    assert!(fmt.status.success(), "lsc fmt --check failed:\n{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));
}

/// `--hot-leaves` qualifies a leaf under the default lowering, never the
/// lowering switches in the environment (fix_inline_contracts.lsc,
/// `ficLeavesOf`): the command writes committed source, so a shell with a
/// kill switch set gives the same edits as one without. `outer` calls
/// `inner` in a sibling file, which the default `LSC_INLINE_INTRA_FILE=on`
/// never copies into it, so `outer` is no leaf, and it stays no leaf with
/// `LSC_INLINE_INTRA_FILE=off` set, though a build under that switch would
/// inline `inner`.
#[test]
fn fix_inline_contracts_qualifies_hot_leaves_under_the_default_lowering_whatever_the_environment() {
    let dir = workspace("hot-leaves-env");
    std::fs::create_dir_all(dir.join("arith")).unwrap();
    let outer = "pub fn outer(x: int) -> int:\n  inner(x).add(1, saturate)\n";
    std::fs::write(dir.join("arith/arith.lsc"), outer).unwrap();
    std::fs::write(dir.join("arith/inner.lsc"), "fn inner(x: int) -> int:\n  x.add(2, saturate)\n").unwrap();
    std::fs::write(dir.join("main.lsc"), "import arith\n\nfn main():\n  _ = arith.outer(1)\n").unwrap();
    std::fs::write(dir.join("hot.txt"), "arith::outer\n").unwrap();
    let args = ["fix", "--inline-contracts", "--hot-leaves", "hot.txt", "--check", "main.lsc"];
    let no_leaf = "`--hot-leaves` entry `arith::outer` not annotated: not a leaf under native lowering for ";

    for value in [None, Some("on"), Some("off")] {
        let out = lsc_with(&dir, &args, &[("LSC_INLINE_INTRA_FILE", value)]);
        let out_text = said(&out);
        assert!(
            out.status.success(),
            "LSC_INLINE_INTRA_FILE={value:?}: expected nothing to annotate:\n{out_text}"
        );
        assert!(
            out_text.contains(no_leaf),
            "LSC_INLINE_INTRA_FILE={value:?}: expected `outer` to be no leaf under the default lowering:\n{out_text}"
        );
        assert!(
            out_text.contains("lsc fix --inline-contracts: 0 would be annotated"),
            "LSC_INLINE_INTRA_FILE={value:?}:\n{out_text}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("arith/arith.lsc")).unwrap(),
        outer,
        "--check writes nothing"
    );
}

#[test]
fn fix_inline_contracts_handles_standalone_library_and_non_native_targets() {
    let dir = workspace("library-and-targets");
    let lib_src = "\
pub fn withVal(x: int, f: (int) -> int) -> int:
  f(x)

pub fn ordinary(x: int) -> int:
  x.add(1, saturate)
";
    std::fs::write(dir.join("lib.lsc"), lib_src).unwrap();
    std::fs::write(dir.join("page.dom.lsc"), lib_src).unwrap();
    std::fs::write(dir.join("hot.txt"), "ordinary\n").unwrap();

    // Standalone library without main: marks exported block fn, leaves ordinary leaf alone.
    let apply = lsc(&dir, &["fix", "--inline-contracts", "--exit-changed", "lib.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3:\n{}", said(&apply));
    let fixed = std::fs::read_to_string(dir.join("lib.lsc")).unwrap();
    assert!(fixed.contains("@inline\npub fn withVal(x: int, f: (int) -> int) -> int:\n"), "{fixed}");
    assert!(!fixed.contains("@inline\npub fn ordinary("), "{fixed}");

    let fmt = lsc(&dir, &["fmt", "--check", "lib.lsc"]);
    assert!(fmt.status.success(), "lsc fmt --check failed:\n{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "--lib", "lib.lsc"]);
    assert!(chk.status.success(), "lsc check --lib failed:\n{}", said(&chk));

    // `--hot-leaves` on a non-native target is refused cleanly.
    let bad_target = lsc(&dir, &["fix", "--inline-contracts", "--hot-leaves", "hot.txt", "page.dom.lsc"]);
    assert!(!bad_target.status.success(), "expected non-native refusal:\n{}", said(&bad_target));
    assert!(
        said(&bad_target).contains("applies to native targets"),
        "expected native-target refusal:\n{}",
        said(&bad_target)
    );

    // `--hot-leaves` without `--inline-contracts` is refused cleanly.
    let lone_hot = lsc(&dir, &["fix", "--hot-leaves", "hot.txt", "lib.lsc"]);
    assert!(!lone_hot.status.success(), "expected lone --hot-leaves refusal:\n{}", said(&lone_hot));
    assert!(said(&lone_hot).contains("--inline-contracts"), "{}", said(&lone_hot));

    // Missing `--hot-leaves` file is refused cleanly.
    let missing = lsc(&dir, &["fix", "--inline-contracts", "--hot-leaves", "no-such-file.txt", "lib.lsc"]);
    assert!(!missing.status.success(), "expected missing profile refusal:\n{}", said(&missing));
    assert!(said(&missing).contains("cannot read `--hot-leaves` file"), "{}", said(&missing));
}

#[test]
fn fix_inline_contracts_refuses_mixing_with_other_fix_modes() {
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
        "--waits",
        "--generic-bounds",
        "--tighten-exports",
        "--saturate",
        "--errors-only",
        "--prod-prints",
        "--automatic",
    ] {
        let out = lsc(&dir, &["fix", "--inline-contracts", other, "a.lsc"]);
        assert!(!out.status.success(), "expected refusal for --inline-contracts + {other}:\n{}", said(&out));
        assert!(
            said(&out).contains("does not mix with another mode"),
            "expected refusal message for --inline-contracts + {other}:\n{}",
            said(&out)
        );
    }

    let pkg = lsc(&dir, &["fix", "--inline-contracts", "--rule", "package-only", "a.lsc"]);
    assert!(!pkg.status.success(), "expected refusal with --rule package-only:\n{}", said(&pkg));
    assert!(said(&pkg).contains("does not mix with another mode"), "{}", said(&pkg));

    // Shared exclusive-mode table also keeps `--hand-json` from mixing with `--prod-prints`.
    let hj = lsc(&dir, &["fix", "--hand-json", "--prod-prints", "a.lsc"]);
    assert!(!hj.status.success(), "expected refusal for --hand-json + --prod-prints:\n{}", said(&hj));
    assert!(said(&hj).contains("does not mix with another mode"), "{}", said(&hj));
}
