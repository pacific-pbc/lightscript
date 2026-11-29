//! M22: nominal and structural interfaces, interface values, and modules.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m22-modules").join(name);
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

const ANIMALS: &str = "pub interface Animal:
  name: str
  fn describe(self) -> str

pub struct Dog impl Animal:
  name: str

  fn describe(self) -> str: self.name + \" dog\"

pub fn describePet<T: Animal>(pet: T) -> str: pet.describe()

pub fn describeFit<T fits Animal>(pet: T) -> str: pet.describe()
";

#[test]
fn interfaces_cross_packages_in_impl_bounds_casts_and_signatures() {
    let dir = workspace(
        "packages",
        &[
            (
                "app/main.lsc",
                "import animals as a
import animals.{Animal, describePet}

struct Alien:
  name: str

  fn describe(self) -> str: self.name + \" alien\"

struct Cat impl a.Animal:
  name: str

  fn describe(self) -> str: self.name + \" cat\"

fn readName(pet: Animal) -> str: pet.name

fn main[log]():
  dog = a.Dog(name: \"spot\")
  print(dog is a.Animal)
  print(Alien(name: \"hi\") fits a.Animal)
  print(describePet(dog))
  print(a.describeFit(Alien(name: \"hi\")))
  print(describePet(Cat(name: \"kit\")))
  pet = Alien(name: \"visitor\") as a.Animal
  print(readName(pet))
  print(describePet(pet))
",
            ),
            ("animals/types.lsc", ANIMALS),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "animals=animals"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true\ntrue\nspot dog\nhi alien\nkit cat\nvisitor\nvisitor alien\n"
    );
    // `lsc fmt` takes each file on its own, so it needs no `--dep`, and
    // refuses one (friction log, toolchain 12).
    let output = lsc(&dir, &["fmt", "--write", "app", "--dep", "animals=animals"]);
    assert!(stderr(&output).contains("error: `lsc fmt` formats each file on its own"), "{}", stderr(&output));
    let output = lsc(&dir, &["fmt", "--write", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "animals=animals"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true\ntrue\nspot dog\nhi alien\nkit cat\nvisitor\nvisitor alien\n"
    );
}

#[test]
fn private_interface_of_a_dependency_is_refused() {
    let dir = workspace(
        "private",
        &[
            (
                "app/main.lsc",
                "import animals\n\nfn name(pet: animals.Hidden) -> str: pet.name\n\nfn main(): pass\n",
            ),
            ("animals/types.lsc", "interface Hidden:\n  name: str\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "app", "--dep", "animals=animals"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("`Hidden` in module `animals` is not `pub`"), "{}", stderr(&output));
}

/// `a.Dog` implements `a.Animal`, not `b.Animal` of the same shape: a test
/// for the second is never true, which is an error (the release after
/// 2026-11; docs/reference.md, "Optional values, unions and errors", item
/// 6), and `fits` still sees the shape.
#[test]
fn same_named_interfaces_in_different_modules_remain_nominal() {
    let b = ("b/types.lsc", "pub interface Animal:\n  name: str\n  fn describe(self) -> str\n");
    let dir = workspace(
        "distinct",
        &[
            (
                "main.lsc",
                "import a\nimport b\n\nfn main[log]():\n  pet = a.Dog(name: \"spot\")\n  print(pet is a.Animal)\n  print(pet fits b.Animal)\n",
            ),
            ("a/types.lsc", ANIMALS),
            b,
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\ntrue\n");
    let dir = workspace(
        "distinct-is",
        &[
            (
                "main.lsc",
                "import a\nimport b\n\nfn main[log]():\n  pet = a.Dog(name: \"spot\")\n  print(pet is b.Animal)\n",
            ),
            ("a/types.lsc", ANIMALS),
            b,
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains(
            "main.lsc:6:13: error: this test is never true: `b.Animal` is not a member of `a.Dog`; delete the test"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn derived_keys_and_order_cross_package_boundaries() {
    let dir = workspace(
        "keys",
        &[
            (
                "app/main.lsc",
                "import ids\n\nfn main[log]():\n  mut values = Map<ids.UserId, str>()\n  now values[ids.UserId(org: 1, seq: 2)] = \"found\"\n  print(values.get(ids.UserId(org: 1, seq: 2)) ?: \"missing\")\n  keys = [ids.UserId(org: 2, seq: 1), ids.UserId(org: 1, seq: 3)]\n  for key in keys.sortedBy(k => k): print(key.org)\n",
            ),
            ("ids/types.lsc", "pub struct UserId impl Key, Order:\n  org: int\n  seq: int\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "app", "--dep", "ids=ids"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "found\n1\n2\n");
}
