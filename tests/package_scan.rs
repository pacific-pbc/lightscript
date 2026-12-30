//! The package scan tool on small repos: the lists it merges across repos,
//! `--only` and `--skip`, `--list`, `--keep`, `--plan` (including
//! `demote-private`, `narrow`, `keep-foreign`, `keep-reach`, and
//! `keep-open-pr`), `LSC_TIGHTEN_EXPORTS=off`, test-caller scanning, pure
//! text-only open-PR diff checking, and org-wide repo discovery reconciliation.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::BTreeMap;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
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

const SCAN_TOOL: &str = "tools/package-scan.lsc";

fn scan_with_env(dir: &Path, out: &str, extra: &[&str], envs: &[(&str, &str)]) -> Output {
    let compiler = lsc_test_compiler::path();
    let mut command = Command::new(compiler);
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .args(["run", SCAN_TOOL, "--", "--lsc", compiler, "--out"])
        .arg(dir.join(out))
        .arg("--repo")
        .arg(format!("one={}", dir.join("one").display()))
        .arg("--repo")
        .arg(format!("two={}", dir.join("two").display()))
        .arg("--fix")
        .arg(format!("two={}", dir.join("two.fix").display()))
        .args(extra);
    for (k, v) in envs {
        command.env(k, v);
    }
    command.output().unwrap()
}

fn scan(dir: &Path, out: &str, extra: &[&str]) -> Output {
    scan_with_env(dir, out, extra, &[])
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// The lists merge across repos (`two`'s use of `one`'s item is in `one`'s
/// list), `--plan` reports grounded `demote-private`, `narrow`, `keep-foreign`,
/// `keep-reach`, and `keep-open-pr` counts plus a cross-repo total, and the
/// checkouts are the bytes they were.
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
    assert!(list.contains("lib\tapi\tone:app\n"), "{list}");
    assert!(!list.contains("\tsib\t"), "{list}");
    assert!(!list.contains("\tlonely\t"), "{list}");
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("demote-private\nlib/inner\tlonely\n"), "{plan}");
    assert!(plan.contains("narrow\nlib/inner\tsib\n"), "{plan}");
    assert!(plan.contains("keep-foreign\nlib\tapi\tone:app\nlib/inner\tshared\ttwo:app\n"), "{plan}");
    let summary = read(&dir, "out/summary.txt");
    assert!(
        summary.contains(
            "plan one: 1 to demote-private, 1 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 0 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );
    assert!(
        summary.contains(
            "plan total (2 repos): 1 to demote-private, 1 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 0 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );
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
/// folder's items `pub`, where the same scan without it demotes `lonely` and
/// narrows `sib`.
#[test]
fn keep_leaves_a_folder_out_of_the_plan() {
    if public_copy() {
        return;
    }
    let dir = fixture("keep");
    let plain = scan(&dir, "plain", &["--plan"]);
    assert!(plain.status.success(), "{}", said(&plain));
    assert!(read(&dir, "plain/summary.txt").contains("plan one: 1 to demote-private, 1 to narrow"));
    let kept = scan(&dir, "kept", &["--plan", "--keep", "one=lib/inner"]);
    assert!(kept.status.success(), "{}", said(&kept));
    assert!(read(&dir, "kept/one/lightscript.package-uses").contains("keep\tlib/inner\n"));
    assert!(
        read(&dir, "kept/summary.txt").contains("plan one: 0 to demote-private, 0 to narrow"),
        "{}",
        read(&dir, "kept/summary.txt")
    );
}

/// `LSC_TIGHTEN_EXPORTS=off` skips only `--tighten-exports` and the open-PR
/// diff check during `--plan`: Phase 1 (`lightscript.package-uses`) and the
/// `package-only` plan counts (`narrow`, `keep-foreign`, `keep-reach`) still
/// run.
#[test]
fn tighten_exports_kill_switch_disables_plan_cleanly() {
    if public_copy() {
        return;
    }
    let dir = fixture("killswitch");
    let diffs = dir.join("diffs");
    write(&diffs.join("pr_9.diff"), "+  x = sib()\n+  y = lonely()\n");
    let off_plan = scan_with_env(
        &dir,
        "off-plan",
        &["--plan", "--open-pr-diffs-dir", diffs.to_str().unwrap()],
        &[("LSC_TIGHTEN_EXPORTS", "off")],
    );
    assert!(off_plan.status.success(), "{}", said(&off_plan));
    assert!(read(&dir, "off-plan/one/lightscript.package-uses").contains("lib/inner\tshared\ttwo:app\n"));
    let plan = read(&dir, "off-plan/one/plan.txt");
    assert!(plan.contains("demote-private\n\nnarrow\nlib/inner\tsib\n"), "{plan}");
    assert!(plan.contains("keep-open-pr\n"), "{plan}");
    assert!(!plan.contains("pr_9"), "{plan}");
    let summary = read(&dir, "off-plan/summary.txt");
    assert!(
        summary.contains(
            "tighten-exports: off (LSC_TIGHTEN_EXPORTS=off); skipping --tighten-exports and open-PR diff check (package-only plan still ran)"
        ),
        "{summary}"
    );
    assert!(
        summary.contains(
            "plan one: 0 to demote-private, 1 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 0 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );
}

/// Pure text-only `--open-pr-diffs-dir` protects demotion/narrowing candidates
/// whose exact identifier appears on added (`+`, excluding `+++`) lines while
/// ignoring `+++`, deleted (`-`), context, and partial-identifier matches.
#[test]
fn open_pr_diffs_dir_keeps_matching_candidates_pub() {
    if public_copy() {
        return;
    }
    let dir = fixture("open-pr-offline");
    let diffs = dir.join("diffs");
    write(
        &diffs.join("pr_101.diff"),
        concat!(
            "diff --git a/app/main.lsc b/app/main.lsc\n",
            "--- a/sib.lsc\n",
            "+++ b/sib.lsc\n",
            "@@ -1,3 +1,5 @@ fn sib()\n",
            " sib()\n",
            "-sib()\n",
            "+  x = lonely()\n",
            "+  y = sibExtra()\n",
        ),
    );
    let output = scan(&dir, "out", &["--plan", "--open-pr-diffs-dir", diffs.to_str().unwrap()]);
    assert!(output.status.success(), "{}", said(&output));
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("demote-private\n\nnarrow\nlib/inner\tsib\n"), "{plan}");
    assert!(plan.contains("keep-open-pr\nlib/inner\tlonely\tpr_101\n"), "{plan}");
    let summary = read(&dir, "out/summary.txt");
    assert!(summary.contains("open-pr-check: 1 open PR diffs scanned (text-only)"), "{summary}");
    assert!(
        summary.contains(
            "plan one: 0 to demote-private, 1 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 1 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );
}

/// Test callers (`*.test.lsc` suites, `tests/` trees, standalone `test_*.lsc`
/// scripts) are scanned as callers so exports used only by tests stay `pub`.
#[test]
fn test_callers_are_scanned_and_protect_cross_package_exports() {
    if public_copy() {
        return;
    }
    let dir = fixture("test-callers");
    write(
        &dir.join("one/lib/inner/i.lsc"),
        concat!(
            "pub fn sib() -> int in 0..10: 1\n\n",
            "pub fn shared() -> int in 0..10: 2\n\n",
            "pub fn lonely() -> int in 0..10: 3\n\n",
            "pub fn usedBySuite() -> int in 0..10: 4\n\n",
            "pub fn usedByScript() -> int in 0..10: 5\n",
        ),
    );
    write(
        &dir.join("two/suite/check.test.lsc"),
        "import lib/inner as inner\n\ndescribe \"t\":\n  it \"uses\":\n    _ = inner.usedBySuite()\n",
    );
    write(
        &dir.join("two/tests/test_runner.lsc"),
        "import lib/inner as inner\n\npub fn main[log](): print(inner.usedByScript())\n",
    );
    let one_lib = dir.join("one/lib").canonicalize().unwrap();
    write(
        &dir.join("two.fix"),
        &format!(
            "app/main.lsc --dep lib={0}\nsuite --dep lib={0}\ntests/test_runner.lsc --dep lib={0}\n",
            one_lib.display()
        ),
    );
    let output = scan(&dir, "out", &["--plan"]);
    assert!(output.status.success(), "{}", said(&output));
    let list = read(&dir, "out/one/lightscript.package-uses");
    assert!(list.contains("lib/inner\tusedBySuite\ttwo:suite\n"), "{list}");
    assert!(list.contains("lib/inner\tusedByScript\ttwo:tests\n"), "{list}");
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("demote-private\nlib/inner\tlonely\n"), "{plan}");
    assert!(!plan.contains("demote-private\nlib/inner\tusedBySuite"), "{plan}");
    assert!(!plan.contains("demote-private\nlib/inner\tusedByScript"), "{plan}");
    assert!(plan.contains("lib/inner\tusedBySuite\ttwo:suite\n"), "{plan}");
    assert!(plan.contains("lib/inner\tusedByScript\ttwo:tests\n"), "{plan}");
}

#[cfg(unix)]
fn init_git_repo(dir: &Path) -> String {
    let _ = std::fs::remove_dir_all(dir.join(".git"));
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "test@example.invalid"][..],
        &["config", "user.name", "Test"][..],
        &["add", "."][..],
        &["commit", "-q", "-m", "init"][..],
    ] {
        let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", said(&out));
    }
    let head = Command::new("git").current_dir(dir).args(["rev-parse", "HEAD"]).output().unwrap();
    assert!(head.status.success(), "{}", said(&head));
    String::from_utf8_lossy(&head.stdout).trim().to_string()
}

/// `--all-org-repos`, `--discover-only`, truncated git-tree pagination,
/// main-branch SHA verification, `--repograph`, and `--open-pr-check` work
/// end-to-end against an offline fake `--forge` CLI.
#[cfg(unix)]
#[test]
fn all_org_repos_discovery_and_open_pr_check_via_fake_forge() {
    if public_copy() {
        return;
    }
    let dir = fixture("fake-forge");
    let sha_one = init_git_repo(&dir.join("one"));
    let sha_two = init_git_repo(&dir.join("two"));
    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        &format!(
            r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
case "$2" in
  "/api/v1/orgs/acme/repos?limit=50&page=1")
    printf '%s\n' '[{{"name":"one","archived":false,"empty":false,"default_branch":"main"}},{{"name":"two","archived":false,"empty":false,"default_branch":"main"}},{{"name":"data-store","archived":false,"empty":false,"default_branch":"main"}},{{"name":"old-repo","archived":true,"empty":false,"default_branch":"main"}},{{"name":"docs-only","archived":false,"empty":false,"default_branch":"main"}}]'
    ;;
  "/api/v1/repos/acme/one/git/trees/main?recursive=1&page=1")
    printf '%s\n' '{{"tree":[{{"path":"assets/logo.png","type":"blob"}}],"truncated":true,"page":1,"total_count":1500}}'
    ;;
  "/api/v1/repos/acme/one/git/trees/main?recursive=1&page=2")
    printf '%s\n' '{{"tree":[{{"path":"app/main.lsc","type":"blob"}}],"truncated":false,"page":2,"total_count":1500}}'
    ;;
  "/api/v1/repos/acme/two/git/trees/main?recursive=1&page=1"|"/api/v1/repos/acme/data-store/git/trees/main?recursive=1&page=1")
    printf '%s\n' '{{"tree":[{{"path":"app/main.lsc","type":"blob"}}],"truncated":false}}'
    ;;
  "/api/v1/repos/acme/docs-only/git/trees/main?recursive=1&page=1")
    printf '%s\n' '{{"tree":[{{"path":"README.md","type":"blob"}}],"truncated":false}}'
    ;;
  "/api/v1/repos/acme/one/branches/main")
    printf '%s\n' '{{"name":"main","commit":{{"id":"{sha_one}"}}}}'
    ;;
  "/api/v1/repos/acme/two/branches/main")
    printf '%s\n' '{{"name":"main","commit":{{"id":"{sha_two}"}}}}'
    ;;
  "/api/v1/repos/acme/one/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' '[]'
    ;;
  "/api/v1/repos/acme/two/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' '[{{"number":7}}]'
    ;;
  "/api/v1/repos/acme/two/pulls/7.diff")
    printf '%s\n' 'diff --git a/app/main.lsc b/app/main.lsc' '--- a/app/main.lsc' '+++ b/app/main.lsc' '+  x = lonely()'
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#
        ),
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let graph = dir.join("graph.json");
    write(
        &graph,
        r#"{"repos":[{"name":"legacy-one","aliases":["one"]},{"name":"two"},{"name":"planned-repo"},{"name":"data-store","data":true}]}"#,
    );

    let compiler = lsc_test_compiler::path();
    let disc = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .args(["run", SCAN_TOOL, "--", "--discover-only", "--org", "acme", "--forge"])
        .arg(&fake_forge)
        .arg("--repograph")
        .arg(&graph)
        .arg("--out")
        .arg(dir.join("disc"))
        .output()
        .unwrap();
    assert!(disc.status.success(), "{}", said(&disc));
    let disc_out = read(&dir, "disc/discovery.txt");
    assert!(disc_out.contains("discover: 2 active LightScript repos"), "{disc_out}");
    assert!(disc_out.contains("repo one [graph] branch=main (local: one, legacy-one)"), "{disc_out}");
    assert!(disc_out.contains("repo two [graph]"), "{disc_out}");
    assert!(disc_out.contains("excluded data repos: data-store"), "{disc_out}");
    assert!(disc_out.contains("repograph repos without active forge .lsc tree: planned-repo"), "{disc_out}");

    let run = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .args(["run", SCAN_TOOL, "--", "--lsc", compiler, "--out"])
        .arg(dir.join("org-out"))
        .args(["--all-org-repos", "--no-clone", "--org", "acme", "--forge"])
        .arg(&fake_forge)
        .arg("--repograph")
        .arg(&graph)
        .arg("--workspace")
        .arg(&dir)
        .arg("--fix")
        .arg(format!("two={}", dir.join("two.fix").display()))
        .args(["--plan", "--open-pr-check"])
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", said(&run));
    let plan = read(&dir, "org-out/one/plan.txt");
    assert!(plan.contains("keep-open-pr\nlib/inner\tlonely\ttwo#7\n"), "{plan}");
    let summary = read(&dir, "org-out/summary.txt");
    assert!(summary.contains(&format!("repo one: {sha_one} ")), "{summary}");
    assert!(summary.contains(&format!("repo two: {sha_two} ")), "{summary}");
    assert!(summary.contains("open-pr-check: 1 open PR diffs scanned (text-only)"), "{summary}");
    assert!(
        summary.contains(
            "plan one: 0 to demote-private, 1 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 1 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );

    // Explicit `--repo legacy-one=<dir>` with `--all-org-repos --open-pr-check`
    // resolves `legacy-one` to live forge name `one` purely through repograph
    // `aliases` (fake-forge rejects `/repos/acme/legacy-one/...`) without
    // adding a duplicate `one` entry.
    let alias_run = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .args(["run", SCAN_TOOL, "--", "--lsc", compiler, "--out"])
        .arg(dir.join("alias-out"))
        .arg("--repo")
        .arg(format!("legacy-one={}", dir.join("one").display()))
        .args(["--all-org-repos", "--no-clone", "--org", "acme", "--forge"])
        .arg(&fake_forge)
        .arg("--repograph")
        .arg(&graph)
        .arg("--workspace")
        .arg(&dir)
        .arg("--fix")
        .arg(format!("two={}", dir.join("two.fix").display()))
        .args(["--plan", "--open-pr-check"])
        .output()
        .unwrap();
    assert!(alias_run.status.success(), "{}", said(&alias_run));
    let alias_sum = read(&dir, "alias-out/summary.txt");
    assert!(alias_sum.contains(&format!("repo legacy-one: {sha_one} ")), "{alias_sum}");
    assert!(!alias_sum.contains(&format!("repo one: {sha_one} ")), "{alias_sum}");
    assert!(alias_sum.contains("plan total (2 repos):"), "{alias_sum}");

    // Dirty local checkout under `--no-clone` must fail closed instead of
    // silently scanning non-main code.
    write(&dir.join("one/dirty.txt"), "uncommitted\n");
    let dirty_run = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .args(["run", SCAN_TOOL, "--", "--lsc", compiler, "--out"])
        .arg(dir.join("dirty-out"))
        .args(["--all-org-repos", "--no-clone", "--org", "acme", "--forge"])
        .arg(&fake_forge)
        .arg("--repograph")
        .arg(&graph)
        .arg("--workspace")
        .arg(&dir)
        .args(["--plan"])
        .output()
        .unwrap();
    assert!(!dirty_run.status.success(), "dirty checkout must fail closed under --no-clone");
    let dirty_msg = said(&dirty_run);
    assert!(dirty_msg.contains("refusing non-main scan under --no-clone"), "{dirty_msg}");
}

#[cfg(unix)]
fn git_ok(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", said(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `--all-org-repos` clone/refresh path: fresh clone from `clone_url`, refresh
/// when origin advances, fallback to clone when workspace sits on an older
/// commit, clean wrong-HEAD refusal under `--no-clone`, and fail-closed
/// refusals when an existing clone path is dirty or has a foreign `origin`.
#[cfg(unix)]
#[test]
fn org_mode_clones_refreshes_and_refuses_dirty_or_foreign_clones() {
    if public_copy() {
        return;
    }
    let dir = fixture("clone-refresh");
    let src_one = dir.join("one");
    let sha1 = init_git_repo(&src_one);
    let bare_one = dir.join("bare-one.git");
    git_ok(&dir, &["clone", "--bare", src_one.to_str().unwrap(), bare_one.to_str().unwrap()]);
    let sha_file = dir.join("one-sha.txt");
    write(&sha_file, &format!("{sha1}\n"));

    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        &format!(
            r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
SHA="$(cat "{}")"
case "$2" in
  "/api/v1/orgs/acme/repos?limit=50&page=1")
    printf '%s\n' '[{{"name":"one","archived":false,"empty":false,"default_branch":"main","clone_url":"{}"}}]'
    ;;
  "/api/v1/repos/acme/one/git/trees/main?recursive=1&page=1")
    printf '%s\n' '{{"tree":[{{"path":"app/main.lsc","type":"blob"}}],"truncated":false}}'
    ;;
  "/api/v1/repos/acme/one/branches/main")
    printf '{{"name":"main","commit":{{"id":"%s"}}}}\n' "$SHA"
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#,
            sha_file.display(),
            bare_one.display(),
        ),
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let empty_ws = dir.join("empty-ws");
    std::fs::create_dir_all(&empty_ws).unwrap();
    let clone_dir = dir.join("clones");
    let compiler = lsc_test_compiler::path();
    let run_org = |out_name: &str, ws: &Path, extra: &[&str]| -> Output {
        Command::new(compiler)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env("LSC_FIX", "off")
            .env("LSC_SERVER", "off")
            .env_remove("LSC_TIGHTEN_EXPORTS")
            .args(["run", SCAN_TOOL, "--", "--lsc", compiler, "--out"])
            .arg(dir.join(out_name))
            .args(["--all-org-repos", "--org", "acme", "--forge"])
            .arg(&fake_forge)
            .arg("--workspace")
            .arg(ws)
            .arg("--clone-dir")
            .arg(&clone_dir)
            .args(extra)
            .output()
            .unwrap()
    };

    // 1. Fresh clone into `--clone-dir` when workspace has no checkout.
    let fresh = run_org("out-fresh", &empty_ws, &["--plan"]);
    assert!(fresh.status.success(), "{}", said(&fresh));
    let fresh_sum = read(&dir, "out-fresh/summary.txt");
    assert!(fresh_sum.contains(&format!("repo one: {sha1} ")), "{fresh_sum}");
    assert!(clone_dir.join("one/.git").exists());

    // Advance origin by one commit in `src_one` and push to `bare_one`.
    write(
        &src_one.join("lib/inner/i.lsc"),
        concat!(
            "pub fn sib() -> int in 0..10: 1\n\n",
            "pub fn shared() -> int in 0..10: 2\n\n",
            "pub fn lonely() -> int in 0..10: 3\n\n",
            "pub fn extraUnused() -> int in 0..10: 4\n",
        ),
    );
    git_ok(&src_one, &["add", "."]);
    git_ok(&src_one, &["commit", "-q", "-m", "add extraUnused"]);
    let sha2 = git_ok(&src_one, &["rev-parse", "HEAD"]);
    assert_ne!(sha1, sha2);
    git_ok(&src_one, &["push", "-q", bare_one.to_str().unwrap(), "main:main"]);
    write(&sha_file, &format!("{sha2}\n"));

    // 2. Refresh stale clone in `--clone-dir` to `sha2`.
    let refreshed = run_org("out-refreshed", &empty_ws, &["--plan"]);
    assert!(refreshed.status.success(), "{}", said(&refreshed));
    let ref_sum = read(&dir, "out-refreshed/summary.txt");
    assert!(ref_sum.contains(&format!("repo one: {sha2} ")), "{ref_sum}");
    let ref_plan = read(&dir, "out-refreshed/one/plan.txt");
    assert!(ref_plan.contains("lib/inner\textraUnused\n"), "{ref_plan}");

    // 3. Stale workspace copy at `sha1`: clean wrong-HEAD refusal under
    // `--no-clone`, and fallback to `--clone-dir` (at `sha2`) without `--no-clone`,
    // leaving the workspace checkout untouched at `sha1`.
    let stale_ws = dir.join("stale-ws");
    std::fs::create_dir_all(&stale_ws).unwrap();
    git_ok(&stale_ws, &["clone", "-q", bare_one.to_str().unwrap(), "one"]);
    git_ok(&stale_ws.join("one"), &["checkout", "-q", &sha1]);

    let wrong_head = run_org("out-wrong-head", &stale_ws, &["--no-clone", "--plan"]);
    assert!(!wrong_head.status.success(), "clean wrong-HEAD checkout must fail under --no-clone");
    let wh_msg = said(&wrong_head);
    assert!(wh_msg.contains("refusing non-main scan under --no-clone"), "{wh_msg}");
    assert!(wh_msg.contains(&sha1), "{wh_msg}");

    let fallback = run_org("out-fallback", &stale_ws, &["--plan"]);
    assert!(fallback.status.success(), "{}", said(&fallback));
    let fb_sum = read(&dir, "out-fallback/summary.txt");
    assert!(fb_sum.contains(&format!("repo one: {sha2} ")), "{fb_sum}");
    assert_eq!(git_ok(&stale_ws.join("one"), &["rev-parse", "HEAD"]), sha1);

    // 4. Dirty existing checkout at `--clone-dir/one` must fail closed without
    // discarding uncommitted edits.
    let keep_marker = clone_dir.join("one/untracked.txt");
    write(&keep_marker, "do-not-lose\n");
    let dirty_clone = run_org("out-dirty-clone", &empty_ws, &["--plan"]);
    assert!(!dirty_clone.status.success(), "dirty clone dir must fail closed");
    let dc_msg = said(&dirty_clone);
    assert!(dc_msg.contains("refusing to overwrite dirty checkout at"), "{dc_msg}");
    assert_eq!(std::fs::read_to_string(&keep_marker).unwrap(), "do-not-lose\n");
    std::fs::remove_file(&keep_marker).unwrap();

    // 5. Existing checkout at `--clone-dir/one` whose `origin` differs from
    // `clone_url` must fail closed without touching it.
    git_ok(&clone_dir.join("one"), &["remote", "set-url", "origin", "/tmp/unrelated-origin.git"]);
    let foreign_clone = run_org("out-foreign-clone", &empty_ws, &["--plan"]);
    assert!(!foreign_clone.status.success(), "foreign origin clone dir must fail closed");
    let fc_msg = said(&foreign_clone);
    assert!(fc_msg.contains("refusing to modify"), "{fc_msg}");
    assert!(fc_msg.contains("/tmp/unrelated-origin.git"), "{fc_msg}");
}

#[cfg(unix)]
fn count_tree_temp_dirs(tmp_root: &Path) -> usize {
    std::fs::read_dir(tmp_root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("package-scan-tree-"))
        .count()
}

/// When Forgejo's `/git/trees` API reports truncation beyond the API budget
/// (either `total_count > 20000` on page 1 or still truncated at the 20-page
/// cap), discovery falls back to an exact, fail-closed treeless shallow git
/// clone, verifies HEAD == forge default-branch SHA, detects both has-`.lsc`
/// and no-`.lsc` repos accurately, fails closed on SHA mismatch or clone
/// failure, and cleans up its temp dir on every path.
#[cfg(unix)]
#[test]
fn truncated_tree_falls_back_to_treeless_git_clone_and_fails_closed() {
    if public_copy() {
        return;
    }
    let dir = root().join("truncated-git-fallback");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let src_lsc = dir.join("src-big-lsc");
    write(&src_lsc.join("README.md"), "# big lsc repo\n");
    write(&src_lsc.join("sub/mod.lsc"), "pub fn hi() -> int: 1\n");
    let sha_lsc = init_git_repo(&src_lsc);
    let bare_lsc = dir.join("bare-big-lsc.git");
    git_ok(&dir, &["clone", "--bare", src_lsc.to_str().unwrap(), bare_lsc.to_str().unwrap()]);

    let src_data = dir.join("src-big-data");
    write(&src_data.join("README.md"), "# huge data repo\n");
    write(&src_data.join("notes/a.md"), "hello\n");
    write(&src_data.join("notes/not-lsc.lsc.bak"), "backup\n");
    let sha_data = init_git_repo(&src_data);
    let bare_data = dir.join("bare-big-data.git");
    git_ok(&dir, &["clone", "--bare", src_data.to_str().unwrap(), bare_data.to_str().unwrap()]);

    // Put a double quote in the sole `.lsc` path so the test proves `-z`
    // NUL-delimited `git ls-tree` handles filenames that non-`-z` quoting
    // would wrap in `"..."` even with `core.quotePath=false`.
    let src_cap = dir.join("src-big-cap");
    write(&src_cap.join("x/a\"b.lsc"), "pub fn ok() -> int: 2\n");
    let sha_cap = init_git_repo(&src_cap);
    let bare_cap = dir.join("bare-big-cap.git");
    git_ok(&dir, &["clone", "--bare", src_cap.to_str().unwrap(), bare_cap.to_str().unwrap()]);

    let data_sha_file = dir.join("data-sha.txt");
    write(&data_sha_file, &format!("{sha_data}\n"));
    let data_url_file = dir.join("data-url.txt");
    write(&data_url_file, &format!("file://{}\n", bare_data.display()));

    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        &format!(
            r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
DATA_SHA="$(cat "{data_sha_file}")"
DATA_URL="$(cat "{data_url_file}")"
case "$2" in
  "/api/v1/orgs/acme/repos?limit=50&page=1")
    printf '[{{"name":"big-lsc","archived":false,"empty":false,"default_branch":"main","clone_url":"file://{bare_lsc}"}},{{"name":"big-data","archived":false,"empty":false,"default_branch":"main","clone_url":"%s"}},{{"name":"big-cap","archived":false,"empty":false,"default_branch":"main","clone_url":"file://{bare_cap}"}}]\n' "$DATA_URL"
    ;;
  "/api/v1/repos/acme/big-lsc/git/trees/main?recursive=1&page=1"|"/api/v1/repos/acme/big-data/git/trees/main?recursive=1&page=1")
    printf '%s\n' '{{"tree":[{{"path":"README.md","type":"blob"}}],"truncated":true,"page":1,"total_count":333095}}'
    ;;
  "/api/v1/repos/acme/big-lsc/git/trees/main?recursive=1&page=2"|"/api/v1/repos/acme/big-data/git/trees/main?recursive=1&page=2")
    echo "should have fallen back immediately after page 1 when total_count > 20000" >&2
    exit 99
    ;;
  "/api/v1/repos/acme/big-cap/git/trees/main?recursive=1&page="*)
    printf '%s\n' '{{"tree":[{{"path":"README.md","type":"blob"}}],"truncated":true}}'
    ;;
  "/api/v1/repos/acme/big-lsc/branches/main")
    if [ "${{FORGE_CACHE_TTL:-}}" != "0" ]; then
      echo "expected FORGE_CACHE_TTL=0 for fresh branch head check" >&2
      exit 98
    fi
    printf '%s\n' '{{"name":"main","commit":{{"id":"{sha_lsc}"}}}}'
    ;;
  "/api/v1/repos/acme/big-data/branches/main")
    if [ "${{FORGE_CACHE_TTL:-}}" != "0" ]; then
      echo "expected FORGE_CACHE_TTL=0 for fresh branch head check" >&2
      exit 98
    fi
    printf '{{"name":"main","commit":{{"id":"%s"}}}}\n' "$DATA_SHA"
    ;;
  "/api/v1/repos/acme/big-cap/branches/main")
    if [ "${{FORGE_CACHE_TTL:-}}" != "0" ]; then
      echo "expected FORGE_CACHE_TTL=0 for fresh branch head check" >&2
      exit 98
    fi
    printf '%s\n' '{{"name":"main","commit":{{"id":"{sha_cap}"}}}}'
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#,
            data_sha_file = data_sha_file.display(),
            data_url_file = data_url_file.display(),
            bare_lsc = bare_lsc.display(),
            bare_cap = bare_cap.display(),
            sha_lsc = sha_lsc,
            sha_cap = sha_cap,
        ),
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let tmp_root = dir.join("tmpdir");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let compiler = lsc_test_compiler::path();
    let run_discover = |out_name: &str| -> Output {
        Command::new(compiler)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env("LSC_FIX", "off")
            .env("LSC_SERVER", "off")
            .env("TMPDIR", &tmp_root)
            .args(["run", SCAN_TOOL, "--", "--discover-only", "--org", "acme", "--forge"])
            .arg(&fake_forge)
            .arg("--out")
            .arg(dir.join(out_name))
            .output()
            .unwrap()
    };

    // 1. Happy path: `big-lsc` and `big-cap` are detected as `.lsc` repos; `big-data`
    //    is excluded as non-`.lsc`; zero temp dirs left behind.
    let ok = run_discover("disc-ok");
    assert!(ok.status.success(), "{}", said(&ok));
    let disc_text = read(&dir, "disc-ok/discovery.txt");
    assert!(disc_text.contains("discover: 2 active LightScript repos"), "{disc_text}");
    assert!(disc_text.contains("repo big-lsc "), "{disc_text}");
    assert!(disc_text.contains("repo big-cap "), "{disc_text}");
    assert!(!disc_text.contains("repo big-data "), "{disc_text}");
    assert_eq!(count_tree_temp_dirs(&tmp_root), 0, "temp dir leaked after success");

    // 2. SHA mismatch must fail closed and still clean up its temp dir.
    write(&data_sha_file, "0000000000000000000000000000000000000000\n");
    let bad_sha = run_discover("disc-bad-sha");
    assert!(!bad_sha.status.success(), "SHA mismatch must fail closed");
    let bad_sha_msg = said(&bad_sha);
    assert!(bad_sha_msg.contains("!= forge main head"), "{bad_sha_msg}");
    assert_eq!(count_tree_temp_dirs(&tmp_root), 0, "temp dir leaked after SHA mismatch");

    // 3. Clone failure must fail closed and still clean up its temp dir.
    write(&data_sha_file, &format!("{sha_data}\n"));
    write(&data_url_file, &format!("file://{}/does-not-exist.git\n", dir.display()));
    let bad_clone = run_discover("disc-bad-clone");
    assert!(!bad_clone.status.success(), "clone failure must fail closed");
    let bad_clone_msg = said(&bad_clone);
    assert!(bad_clone_msg.contains("treeless git clone failed"), "{bad_clone_msg}");
    assert_eq!(count_tree_temp_dirs(&tmp_root), 0, "temp dir leaked after clone failure");
}

/// Cross-repo `--open-pr-check` in explicit `--repo` mode checks open PR diffs
/// across ALL scanned repositories, so an open PR in `two` referencing `pub`
/// symbols in `one` (`lonely` and `sib`) keeps both symbols `pub` in `one`'s
/// plan even when `one` itself has no open PRs.
#[cfg(unix)]
#[test]
fn cross_repo_open_pr_check_keeps_target_repo_pub_symbols() {
    if public_copy() {
        return;
    }
    let dir = fixture("cross-repo-open-pr");
    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
case "$2" in
  "/api/v1/repos/acme/one/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' '[]'
    ;;
  "/api/v1/repos/acme/two/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' '[{"number":42}]'
    ;;
  "/api/v1/repos/acme/two/pulls/42.diff")
    printf '%s\n' 'diff --git a/app/main.lsc b/app/main.lsc' '--- a/app/main.lsc' '+++ b/app/main.lsc' '+  z = inner.lonely() + inner.sib()'
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#,
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let output = scan(
        &dir,
        "out",
        &["--plan", "--open-pr-check", "--org", "acme", "--forge", fake_forge.to_str().unwrap()],
    );
    assert!(output.status.success(), "{}", said(&output));
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("demote-private\n\nnarrow\n\nkeep-foreign\n"), "{plan}");
    assert!(plan.contains("keep-open-pr\nlib/inner\tlonely\ttwo#42\nlib/inner\tsib\ttwo#42\n"), "{plan}");
    let summary = read(&dir, "out/summary.txt");
    assert!(summary.contains("open-pr-check: 1 open PR diffs scanned (text-only)"), "{summary}");
    assert!(
        summary.contains(
            "plan one: 0 to demote-private, 0 to narrow, 2 kept pub (another package names them), 0 kept pub (a pub item names them), 2 kept pub (open PR diff names them)"
        ),
        "{summary}"
    );
}

/// When two explicit `--repo` entries map to the same canonical forge repo
/// name, `--open-pr-check` queries that forge repo's open-PR endpoint only
/// once and counts each diff once.
#[cfg(unix)]
#[test]
fn open_pr_check_deduplicates_shared_forge_name() {
    if public_copy() {
        return;
    }
    let dir = fixture("open-pr-dedup");
    let calls_log = dir.join("pulls-calls.log");
    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        &format!(
            r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
case "$2" in
  "/api/v1/repos/acme/one/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' "$2" >> "{calls_log}"
    printf '%s\n' '[{{"number":7}}]'
    ;;
  "/api/v1/repos/acme/one/pulls/7.diff")
    printf '%s\n' 'diff --git a/app/main.lsc b/app/main.lsc' '--- a/app/main.lsc' '+++ b/app/main.lsc' '+  z = inner.lonely()'
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#,
            calls_log = calls_log.display(),
        ),
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let compiler = lsc_test_compiler::path();
    let output = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .args(["run", SCAN_TOOL, "--", "--lsc"])
        .arg(compiler)
        .arg("--out")
        .arg(dir.join("out"))
        .arg("--repo")
        .arg(format!("one={}", dir.join("one").display()))
        .arg("--repo")
        .arg(format!("one={}", dir.join("one").display()))
        .args(["--plan", "--open-pr-check", "--org", "acme", "--forge", fake_forge.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
    let calls: Vec<String> =
        std::fs::read_to_string(&calls_log).unwrap().lines().map(str::to_string).collect();
    assert_eq!(calls.len(), 1, "expected open-PR list to be queried once, got: {calls:?}");
    let summary = read(&dir, "out/summary.txt");
    assert!(summary.contains("open-pr-check: 1 open PR diffs scanned (text-only)"), "{summary}");
    let plan = read(&dir, "out/one/plan.txt");
    assert!(plan.contains("keep-open-pr\nlib/inner\tlonely\tone#7\n"), "{plan}");
}

/// Without `--all-org-repos`, an explicit `--repo <old-name>=<dir>` under
/// `--plan --open-pr-check` resolves `<old-name>` to the live forge repo name
/// through `--repograph` `aliases`.
#[cfg(unix)]
#[test]
fn explicit_repo_alias_resolves_for_open_pr_check_without_all_org_repos() {
    if public_copy() {
        return;
    }
    let dir = fixture("explicit-alias-open-pr");
    let calls_log = dir.join("pulls-calls.log");
    let fake_forge = dir.join("fake-forge");
    write(
        &fake_forge,
        &format!(
            r#"#!/bin/sh
if [ "$1" != "get" ]; then
  echo "expected get" >&2
  exit 2
fi
case "$2" in
  "/api/v1/orgs/acme/repos?limit=50&page=1")
    printf '%s\n' '[{{"name":"one","archived":false,"empty":false,"default_branch":"main"}},{{"name":"two","archived":false,"empty":false,"default_branch":"main"}}]'
    ;;
  "/api/v1/repos/acme/one/issues?type=pulls&state=open&limit=50&page=1")
    printf '%s\n' "$2" >> "{calls_log}"
    printf '%s\n' '[{{"number":7}}]'
    ;;
  "/api/v1/repos/acme/one/pulls/7.diff")
    printf '%s\n' 'diff --git a/app/main.lsc b/app/main.lsc' '--- a/app/main.lsc' '+++ a/app/main.lsc' '+  z = inner.lonely()'
    ;;
  *)
    echo "unexpected endpoint: $2" >&2
    exit 1
    ;;
esac
"#,
            calls_log = calls_log.display(),
        ),
    );
    let mut perms = std::fs::metadata(&fake_forge).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_forge, perms).unwrap();

    let graph = dir.join("graph.json");
    write(&graph, r#"{"repos":[{"name":"legacy-one","aliases":["one"]},{"name":"two"}]}"#);

    let compiler = lsc_test_compiler::path();
    let output = Command::new(compiler)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LSC_FIX", "off")
        .env("LSC_SERVER", "off")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .args(["run", SCAN_TOOL, "--", "--lsc"])
        .arg(compiler)
        .arg("--out")
        .arg(dir.join("out"))
        .arg("--repo")
        .arg(format!("legacy-one={}", dir.join("one").display()))
        .arg("--repograph")
        .arg(&graph)
        .args(["--plan", "--open-pr-check", "--org", "acme", "--forge", fake_forge.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
    let calls: Vec<String> =
        std::fs::read_to_string(&calls_log).unwrap().lines().map(str::to_string).collect();
    assert_eq!(calls.len(), 1, "expected open-PR list for `one` to be queried once, got: {calls:?}");
    let plan = read(&dir, "out/legacy-one/plan.txt");
    assert!(plan.contains("keep-open-pr\nlib/inner\tlonely\tone#7\n"), "{plan}");
    let summary = read(&dir, "out/summary.txt");
    assert!(summary.contains("open-pr-check: 1 open PR diffs scanned (text-only)"), "{summary}");
}
