//! End-to-end CLI tests for generic bounds (release 1): the
//! opt-in `Key` and `Affine` bounds on generic type parameters and
//! `lsc fix --generic-bounds` (compiler/lsc/fix_generic_bounds.lsc).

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
        .join("fix_generic_bounds")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

const PROGRAM: &str = "\
fn count<T>(xs: List<T>) -> int:
  mut m = Map<T, int>()
  for x in xs:
    now m[x] = 1
  m.length()

fn countAll<U>(xs: List<U>) -> int:
  count(xs)

fn pairs<A, B: Equal>(a: A, b: B) -> int:
  mut m = Map<(A, B), int>()
  now m[(a, b)] = 1
  m.length()

fn first<T>(x: T) -> T:
  x

fn through<V>(x: V) -> V:
  first(x)

fn plain<W>(x: W) -> W:
  x

fn gen() -> Seq<int>:
  yield 4
  yield 5

fn main[log]():
  log(countAll([1, 2, 2]))
  log(countAll([\"a\", \"b\"]))
  log(pairs(1, \"a\"))
  for v in through(gen()):
    log(v)
  log(plain(3))
";

#[test]
fn fix_generic_bounds_adds_key_and_affine_bounds_idempotently() {
    let dir = workspace("adds");
    std::fs::write(dir.join("main.lsc"), PROGRAM).unwrap();

    let before = lsc(&dir, &["run", "main.lsc"]);
    assert!(before.status.success(), "the unannotated program runs (Release 1):\n{}", said(&before));

    // Plain `lsc fix --check` does not add bounds (opt-in only).
    let plain = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(plain.status.success(), "plain lsc fix should add no bounds:\n{}", said(&plain));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), PROGRAM);

    // `--check` notes each bound, writes nothing and exits 3.
    let dry = lsc(&dir, &["fix", "--generic-bounds", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    for note in [
        "`count` would gain `T: Key`",
        "`countAll` would gain `U: Key`",
        "`pairs` would gain `A: Key`",
        "`pairs` would gain `B: Key`",
        "`first` would gain `T: Affine`",
        "`through` would gain `V: Affine`",
        "lsc fix --generic-bounds: 6 would be annotated",
    ] {
        assert!(dry_text.contains(note), "expected `{note}` in --check:\n{dry_text}");
    }
    assert!(!dry_text.contains("`plain`"), "plain needs no bound:\n{dry_text}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), PROGRAM);

    // Writing with `--exit-changed` adds them all and exits 3.
    let apply = lsc(&dir, &["fix", "--generic-bounds", "--exit-changed", "main.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3 with --exit-changed:\n{}", said(&apply));
    assert!(said(&apply).contains("lsc fix --generic-bounds: 6 annotated"), "{}", said(&apply));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    for line in [
        "fn count<T: Key>(xs: List<T>) -> int:\n",
        "fn countAll<U: Key>(xs: List<U>) -> int:\n",
        "fn pairs<A: Key, B: Equal + Key>(a: A, b: B) -> int:\n",
        "fn first<T: Affine>(x: T) -> T:\n",
        "fn through<V: Affine>(x: V) -> V:\n",
        "fn plain<W>(x: W) -> W:\n",
    ] {
        assert!(fixed.contains(line), "expected `{line}` in the fixed program:\n{fixed}");
    }

    // The fixed program is formatted, checks, and runs as before.
    let fmt = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(fmt.status.success(), "lsc fmt --check failed:\n{}", said(&fmt));
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));
    let after = lsc(&dir, &["run", "main.lsc"]);
    assert!(after.status.success(), "the bounded program runs:\n{}", said(&after));
    assert_eq!(after.stdout, before.stdout, "the bounds change no output");

    // A second run adds nothing.
    let again = lsc(&dir, &["fix", "--generic-bounds", "--check", "main.lsc"]);
    assert!(again.status.success(), "second --check should exit 0:\n{}", said(&again));
    assert!(said(&again).contains("lsc fix --generic-bounds: 0 would be annotated"), "{}", said(&again));
    let second = lsc(&dir, &["fix", "--generic-bounds", "--exit-changed", "main.lsc"]);
    assert!(second.status.success(), "second write should exit 0:\n{}", said(&second));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), fixed);
}

#[test]
fn fix_generic_bounds_keeps_structural_keys_and_fits_parameters_checking() {
    let dir = workspace("structural");
    // `Tag` is a map key by its own `hash` and `equals`, with no
    // `impl Key`, as tests/programs/loop-invariant-keys.lsc's is: a `: Key`
    // bound takes it, so the rewritten program still checks and runs.
    let src = "\
interface Shape:
  fn area(self) -> int

struct Tag:
  n: int

  fn hash(self, mut into: Hasher):
    now into.add(self.n)

  fn equals(self, other: Tag) -> bool:
    self.n == other.n

  fn area(self) -> int:
    self.n

fn count<T>(xs: List<T>) -> int:
  mut m = Map<T, int>()
  for x in xs:
    now m[x] = 1
  m.length()

fn pairs<A>(xs: List<A>) -> int:
  mut m = Map<(A, int), int>()
  for x in xs:
    now m[(x, 1)] = 1
  m.length()

fn byShape<S fits Shape>(xs: List<S>) -> int:
  mut m = Map<S, int>()
  for x in xs:
    now m[x] = x.area()
  m.length()

fn byFits<F fits Key>(xs: List<F>) -> int:
  count(xs)

fn main[log]():
  log(count([Tag(n: 1), Tag(n: 1), Tag(n: 2)]))
  log(pairs([Tag(n: 2)]))
  log(byShape([Tag(n: 3)]))
  log(byFits([Tag(n: 4), Tag(n: 5)]))
";
    std::fs::write(dir.join("main.lsc"), src).unwrap();
    let before = lsc(&dir, &["run", "main.lsc"]);
    assert!(before.status.success(), "the unannotated program runs:\n{}", said(&before));

    let dry = lsc(&dir, &["fix", "--generic-bounds", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    for note in [
        "`count` would gain `T: Key`",
        "`pairs` would gain `A: Key`",
        "`byShape` would gain `S: Key`",
        "lsc fix --generic-bounds: 3 would be annotated",
    ] {
        assert!(said(&dry).contains(note), "expected `{note}` in --check:\n{}", said(&dry));
    }

    let apply = lsc(&dir, &["fix", "--generic-bounds", "main.lsc"]);
    assert!(apply.status.success(), "the write succeeds:\n{}", said(&apply));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    for line in [
        "fn count<T: Key>(xs: List<T>) -> int:\n",
        "fn pairs<A: Key>(xs: List<A>) -> int:\n",
        "fn byShape<S fits Shape + Key>(xs: List<S>) -> int:\n",
        "fn byFits<F fits Key>(xs: List<F>) -> int:\n",
    ] {
        assert!(fixed.contains(line), "expected `{line}` in the fixed program:\n{fixed}");
    }
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));
    let after = lsc(&dir, &["run", "main.lsc"]);
    assert!(after.status.success(), "the bounded program runs:\n{}", said(&after));
    assert_eq!(after.stdout, before.stdout, "the bounds change no output");
}

#[test]
fn generic_bounds_are_checked_where_written() {
    let dir = workspace("checked");
    // `Key` is checked at the call; `Affine` takes any type and reads a
    // value once in the body, whatever the calls pass.
    let cases: [(&str, &str, &str); 5] = [
        (
            "float-key.lsc",
            "fn keyed<K: Key>(xs: List<K>) -> int:\n  xs.length()\n\nfn main[log]():\n  log(keyed([1.5]))\n",
            "floats are not map keys",
        ),
        (
            "twice.lsc",
            "fn twice<T: Affine>(x: T) -> (T, T):\n  (x, x)\n\nfn main[log]():\n  (a, b) = twice(1)\n  log(a.add(b, saturate))\n",
            "bound by `Affine`",
        ),
        (
            "value.lsc",
            "fn f(x: Affine) -> int:\n  _ = x\n  0\n\nfn main[log]():\n  log(1)\n",
            "`Affine` is a bound, not a type a value has",
        ),
        ("own.lsc", "struct Affine:\n  x: int\n\nfn main[log]():\n  log(Affine(x: 1).x)\n", "`Affine`"),
        (
            "unbounded-caller.lsc",
            "fn keyed<K: Key>(xs: List<K>) -> int:\n  xs.length()\n\nfn outer<T>(xs: List<T>) -> int:\n  keyed(xs)\n\nfn main[log]():\n  log(outer([1]))\n",
            "does not fit `Key`",
        ),
    ];
    for (file, src, want) in cases {
        std::fs::write(dir.join(file), src).unwrap();
        let out = lsc(&dir, &["check", "--no-fix", file]);
        assert!(!out.status.success(), "{file} should not check:\n{}", said(&out));
        assert!(said(&out).contains(want), "{file}: expected `{want}`:\n{}", said(&out));
    }

    let ok = "\
fn count<T>(xs: List<T>) -> int:
  mut m = Map<T, int>()
  for x in xs:
    now m[x] = 1
  m.length()

fn keyed<K: Key>(xs: List<K>) -> int:
  count(xs)

fn id<T: Affine>(x: T) -> T:
  x

fn gen() -> Seq<int>:
  yield 7

fn main[log]():
  log(keyed([1, 1, 2]))
  log(keyed([(\"a\", true), (\"a\", true)]))
  log(id(3))
  for v in id(gen()):
    log(v)
";
    std::fs::write(dir.join("ok.lsc"), ok).unwrap();
    let run = lsc(&dir, &["run", "ok.lsc"]);
    assert!(run.status.success(), "the bounded program runs:\n{}", said(&run));
}

#[test]
fn fix_generic_bounds_refuses_mixing_with_other_fix_modes() {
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
        "--inline-contracts",
        "--tighten-exports",
        "--saturate",
        "--errors-only",
        "--prod-prints",
        "--automatic",
    ] {
        let out = lsc(&dir, &["fix", "--generic-bounds", other, "a.lsc"]);
        assert!(!out.status.success(), "expected refusal for --generic-bounds + {other}:\n{}", said(&out));
        assert!(
            said(&out).contains("does not mix with another mode"),
            "expected refusal message for --generic-bounds + {other}:\n{}",
            said(&out)
        );
    }
}

#[test]
fn is_key_stays_nominal_while_a_key_bound_is_structural() {
    let dir = workspace("is-key");
    // `Tag` is a map key by its own `hash` and `equals`, with no
    // `impl Key`: a `K: Key` bound takes it, but `v is Key` asks for the
    // declared interface, as on main, so a `Tag` takes the `else` branch.
    let src = "\
struct Tag:
  n: int

  fn hash(self, mut into: Hasher):
    now into.add(self.n)

  fn equals(self, other: Tag) -> bool:
    self.n == other.n

fn describe(v: Tag | int) -> str:
  if v is Key:
    return \"key\"
  f'tag ${v.n}'

fn keyed<K: Key>(xs: List<K>) -> int:
  xs.length()

fn main[log]():
  log(describe(Tag(n: 3)))
  log(describe(4))
  log(keyed([Tag(n: 1), Tag(n: 2)]))
";
    std::fs::write(dir.join("main.lsc"), src).unwrap();
    let native = lsc(&dir, &["run", "main.lsc"]);
    assert!(native.status.success(), "native run failed:\n{}", said(&native));
    let native_text = said(&native);
    let want = "tag 3\nkey\n2\n";
    assert!(native_text.contains(want), "native output:\n{native_text}");

    let out = dir.join("m.mjs");
    let build = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", out.to_str().unwrap()]);
    assert!(build.status.success(), "node build failed:\n{}", said(&build));
    let node = Command::new("node").arg(&out).current_dir(&dir).output().unwrap();
    assert!(node.status.success(), "node run failed:\n{}", said(&node));
    let node_text = said(&node);
    assert!(node_text.contains(want), "node output:\n{node_text}");
}

#[test]
fn fix_generic_bounds_holds_back_a_bound_a_struct_parameter_would_refuse() {
    let dir = workspace("struct-method");
    // `Bag.size` passes its struct's `E` to `count`, and no bound can go
    // on `E` from a method: `count`'s `T: Key` would refuse that call, so
    // it is reported and left out, and `countAll`'s bound is still written.
    let src = "\
fn count<T>(xs: List<T>) -> int:
  mut m = Map<T, int>()
  for x in xs:
    now m[x] = 1
  m.length()

fn countAll<U>(xs: List<U>) -> int:
  mut m = Map<U, int>()
  for x in xs:
    now m[x] = 1
  m.length()

struct Bag<E>:
  items: List<E>

  fn size(self) -> int:
    count(self.items)

fn main[log]():
  log(Bag(items: [1, 2, 2]).size())
  log(countAll([3, 3]))
";
    std::fs::write(dir.join("main.lsc"), src).unwrap();
    let before = lsc(&dir, &["run", "main.lsc"]);
    assert!(before.status.success(), "the unannotated program runs:\n{}", said(&before));

    let dry = lsc(&dir, &["fix", "--generic-bounds", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(1), "a held-back bound fails --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    assert!(dry_text.contains("`countAll` would gain `U: Key`"), "{dry_text}");
    assert!(
        dry_text.contains("on `count`: `T: Key`: a call in `") && dry_text.contains("size"),
        "count is reported, naming the call in Bag.size:\n{dry_text}"
    );
    assert!(!dry_text.contains("does not check once rewritten"), "{dry_text}");

    let apply = lsc(&dir, &["fix", "--generic-bounds", "main.lsc"]);
    assert_eq!(apply.status.code(), Some(1), "the write reports the held-back bound:\n{}", said(&apply));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("fn countAll<U: Key>(xs: List<U>) -> int:\n"), "{fixed}");
    assert!(fixed.contains("fn count<T>(xs: List<T>) -> int:\n"), "{fixed}");
    let chk = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(chk.status.success(), "lsc check failed:\n{}", said(&chk));
    let after = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(after.stdout, before.stdout, "the bounds change no output");
}
