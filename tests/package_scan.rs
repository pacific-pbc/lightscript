//! The package scan tool on two small repos: the lists it merges across
//! repos, `--only` and `--skip`, `--list`, `--plan`, and that it leaves the
//! checkouts as they were (it writes only under `--out`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("package-scan")
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `one` holds the package `lib` (its root module and a sibling `inner`) and
/// a program that uses it. `two` is another repo whose program names `shared`
/// of `one`'s `inner` through a `--dep` on `one`'s folder.
fn fixture(name: &str) -> PathBuf {
    let dir = root().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for repo in ["one", "two"] {
        std::fs::create_dir_all(dir.join(repo).join(".git")).unwrap();
    }
    write(&dir.join("one/app/main.lsc"), "import lib\n\nfn main[log](): print(lib.api())\n");
    write(
        &dir.join("one/lib/lib.lsc"),
        "import inner\n\npub fn api() -> int in 0..100: inner.sib() + inner.shared()\n",
    );
    write(
        &dir.join("one/lib/inner/i.lsc"),
        "pub fn sib() -> int in 0..10: 1\n\npub fn shared() -> int in 0..10: 2\n\npub fn lonely() -> int in 0..10: 3\n",
    );
    write(
        &dir.join("two/app/main.lsc"),
        "import lib/inner as inner\n\nfn main[log](): print(inner.shared())\n",
    );
    let one_lib = dir.join("one/lib").canonicalize().unwrap();
    write(&dir.join("two.fix"), &format!("app/main.lsc --dep lib={}\n", one_lib.display()));
    dir
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// The scan tool is private: where `.public-copy` marks the public copy, these
/// tests have nothing to run.
fn public_copy() -> bool {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(".public-copy").exists()
}

fn scan(dir: &Path, out: &str, extra: &[&str]) -> Output {
    let compiler = lsc_test_compiler::path();
    let mut command = Command::new(compiler);
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .args(["run", "tools/package-scan.lsc", "--", "--lsc", compiler, "--out"])
        .arg(dir.join(out))
        .arg("--repo")
        .arg(format!("one={}", dir.join("one").display()))
        .arg("--repo")
        .arg(format!("two={}", dir.join("two").display()))
        .arg("--fix")
        .arg(format!("two={}", dir.join("two.fix").display()))
        .args(extra);
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// The lists merge across repos (`two`'s use of `one`'s item is in `one`'s
/// list), `--plan` counts what the rule would do, and the checkouts are the
/// bytes they were.
#[test]
fn the_scan_merges_lists_across_repos_and_plans() {
    if public_copy() {
        return;
    }
    let dir = fixture("merge");
    let before = (files(&dir.join("one")), files(&dir.join("two")));
    let output = scan(&dir, "out", &["--plan"]);
    assert!(output.status.success(), "{}", said(&output));
    let list = read(&dir, "out/one/lightscript.package-uses");
    assert!(list.contains("lib/inner\tshared\ttwo:app\n"), "{list}");
    assert!(!list.contains("\tsib\t"), "{list}");
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("narrow\nlib/inner\tsib\n"), "{plan}");
    assert!(plan.contains("keep-foreign\nlib/inner\tshared\t"), "{plan}");
    assert!(!plan.contains("lonely"), "{plan}");
    let summary = read(&dir, "out/summary.txt");
    assert!(summary.contains("plan one: 1 to narrow, 1 kept pub (another package names them)"), "{summary}");
    assert_eq!(files(&dir.join("one")), before.0, "a checkout of one changed");
    assert_eq!(files(&dir.join("two")), before.1, "a checkout of two changed");
}

/// `--only` and `--skip` leave a repo's programs to another run: with `two`'s
/// program left out, its use is not in the list, and `--list` brings a list
/// made before back into it.
#[test]
fn only_skip_and_list_split_and_rejoin_the_scan() {
    if public_copy() {
        return;
    }
    let dir = fixture("split");
    let whole = scan(&dir, "whole", &[]);
    assert!(whole.status.success(), "{}", said(&whole));
    let made = read(&dir, "whole/one/lightscript.package-uses");
    assert!(made.contains("\tshared\ttwo:app\n"), "{made}");
    let skipped = scan(&dir, "skip", &["--skip", "two=app"]);
    assert!(skipped.status.success(), "{}", said(&skipped));
    assert!(!read(&dir, "skip/one/lightscript.package-uses").contains("\tshared\t"));
    assert!(read(&dir, "skip/summary.txt").contains("scan two: 0 of 0 programs scanned"));
    let only = scan(&dir, "only", &["--only", "two=nowhere"]);
    assert!(only.status.success(), "{}", said(&only));
    assert!(!read(&dir, "only/one/lightscript.package-uses").contains("\tshared\t"));
    let given = dir.join("whole/one/lightscript.package-uses");
    let rejoined =
        scan(&dir, "rejoin", &["--skip", "two=app", "--list", &format!("one={}", given.display())]);
    assert!(rejoined.status.success(), "{}", said(&rejoined));
    assert!(read(&dir, "rejoin/one/lightscript.package-uses").contains("\tshared\ttwo:app\n"));
    // The programs of a repo given a list are scanned still: `one`'s own.
    assert!(read(&dir, "rejoin/summary.txt").contains("scan one: "), "{}", read(&dir, "rejoin/summary.txt"));
}

/// `--keep` writes a `keep` line into the repo's list and the plan leaves that
/// folder's items `pub`, where the same scan without it narrows `sib`.
#[test]
fn keep_leaves_a_folder_out_of_the_plan() {
    if public_copy() {
        return;
    }
    let dir = fixture("keep");
    let plain = scan(&dir, "plain", &["--plan"]);
    assert!(plain.status.success(), "{}", said(&plain));
    assert!(read(&dir, "plain/summary.txt").contains("plan one: 1 to narrow"));
    let kept = scan(&dir, "kept", &["--plan", "--keep", "one=lib/inner"]);
    assert!(kept.status.success(), "{}", said(&kept));
    assert!(read(&dir, "kept/one/lightscript.package-uses").contains("keep\tlib/inner\n"));
    assert!(
        read(&dir, "kept/summary.txt").contains("plan one: 0 to narrow"),
        "{}",
        read(&dir, "kept/summary.txt")
    );
}
