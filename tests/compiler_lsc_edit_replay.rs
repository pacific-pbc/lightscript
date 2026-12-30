//! Integration tests for `tools/edit-replay`, the deterministic edit-replay
//! byte-parity and timing harness.
//!
//! 1. Synthetic mode (`--mode synthetic --served on --verify on`): runs all
//!    edit classes (body-only leaf/mid string & arithmetic, ID-growth locals,
//!    private fn, module growth, added module, cross-boundary inline/generic/
//!    waits contracts, and type/waits/syntax compile errors with recovery)
//!    against a self-contained multi-module fixture that also includes
//!    unrelated/broken `.lsc` files outside the program closure and a stdlib
//!    import (`import lsc/json`), asserting exit 0, 100% executable byte-parity
//!    and normalized diagnostic parity across cold, unserved cached, and served
//!    resident arms, target selection strictly within the program closure,
//!    untouched caller `--tree`, Linux `actually_served: true` on every step
//!    including error-recovery steps, and schema-valid JSONL output.
//! 2. Commits mode (`--mode commits --commits 3 --served on --verify on`):
//!    replays a 3-commit linear git repository sequentially without mutating
//!    the source repo, asserting exit 0, 100% byte-parity, and valid JSONL.
//! 3. Merge-commit first-parent mode (`--mode commits --commits 3 --served on
//!    --verify on`): replays a repository whose `main` history lands changes as
//!    `git merge --no-ff` commits (including an interleaved docs-only merge),
//!    asserting all 3 `.lsc`-touching first-parent commits replay with 100%
//!    parity.

mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cpu_limit::CheckedOutput;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("lsc-edit-replay-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

fn write_fixture(tree: &Path) {
    write_file(
        &tree.join("leaf/leaf.lsc"),
        "import lsc/json\n\npub fn greeting() -> str:\n  _ = json.encode<str>(\"leaf\")\n  \"hello-leaf\"\n\npub fn scale(n: int) -> int:\n  n.add(5, saturate)\n",
    );
    write_file(
        &tree.join("mid/mid.lsc"),
        "import leaf\n\npub fn render(n: int) -> str:\n  prefix = \"mid-prefix\"\n  f'${prefix}:${leaf.greeting()}:${leaf.scale(n)}'\n",
    );
    write_file(&tree.join("main.lsc"), "import mid\n\nfn main[log]():\n  log(mid.render(7))\n");
}

fn run_git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "edit-replay-test")
        .env("GIT_AUTHOR_EMAIL", "edit-replay-test@example.com")
        .env("GIT_COMMITTER_NAME", "edit-replay-test")
        .env("GIT_COMMITTER_EMAIL", "edit-replay-test@example.com")
        .checked_output();
    assert!(
        out.status.success(),
        "git {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_jsonl_row_has_schema(line: &str) {
    assert!(line.starts_with('{') && line.ends_with('}'), "not a JSON object: {line}");
    for key in [
        "\"step\":",
        "\"kind\":",
        "\"file\":",
        "\"cold_ms\":",
        "\"unserved_ms\":",
        "\"served_ms\":",
        "\"actually_served\":",
        "\"cold_rss_mb\":",
        "\"unserved_rss_mb\":",
        "\"served_client_rss_mb\":",
        "\"phase_ms\":{",
        "\"bin_sha256\":",
        "\"parity_ok\":true",
        "\"diag_ok\":true",
        "\"mismatch_detail\":\"\"",
    ] {
        assert!(line.contains(key), "JSONL line missing {key}: {line}");
    }
}

#[test]
fn synthetic_mode_three_arm_byte_parity_and_error_recovery() {
    let scratch = ScratchDir::new("synthetic");
    let tree = scratch.path.join("fixture");
    let work = scratch.path.join("work");
    let report = scratch.path.join("report.jsonl");
    write_fixture(&tree);
    // Unrelated `.lsc` files outside the program's module closure (including a
    // syntactically invalid file and a file that sorts ahead of `leaf/`):
    // target discovery via `lsc sources` must ignore all of them.
    write_file(&tree.join("aaa_unrelated/extra.lsc"), "pub fn unused() -> str:\n  \"ignored\"\n");
    write_file(&tree.join("aaa_broken/broken.lsc"), "fn doesNotParse(:\n  1\n");

    let orig_main = std::fs::read_to_string(tree.join("main.lsc")).unwrap();
    let orig_mid = std::fs::read_to_string(tree.join("mid/mid.lsc")).unwrap();
    let orig_leaf = std::fs::read_to_string(tree.join("leaf/leaf.lsc")).unwrap();

    let lsc = lsc_test_compiler::path();
    let out = Command::new(lsc)
        .current_dir(root())
        .args([
            "run",
            "tools/edit-replay",
            "--",
            "--lsc",
            lsc,
            "--tree",
            tree.to_str().unwrap(),
            "--program",
            "main.lsc",
            "--work",
            work.to_str().unwrap(),
            "--mode",
            "synthetic",
            "--served",
            "on",
            "--verify",
            "on",
            "--out",
            report.to_str().unwrap(),
        ])
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "edit-replay synthetic failed:\nstdout:\n{stdout}\nstderr:\n{stderr}");

    // Caller's --tree checkout must remain completely untouched.
    assert_eq!(std::fs::read_to_string(tree.join("main.lsc")).unwrap(), orig_main);
    assert_eq!(std::fs::read_to_string(tree.join("mid/mid.lsc")).unwrap(), orig_mid);
    assert_eq!(std::fs::read_to_string(tree.join("leaf/leaf.lsc")).unwrap(), orig_leaf);
    assert!(!tree.join("editreplayadded").exists(), "synthetic mode leaked added module into --tree");
    assert!(!tree.join("editreplaycontract").exists(), "synthetic mode leaked contract module into --tree");

    let jsonl = std::fs::read_to_string(&report).expect("read synthetic report.jsonl");
    let lines: Vec<&str> = jsonl.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 19, "expected 19 synthetic steps, got {}:\n{jsonl}", lines.len());

    let expected_kinds = [
        "baseline",
        "body-string-leaf",
        "body-arith-leaf",
        "body-string-mid",
        "id-local-bindings",
        "id-private-fn",
        "id-grow-module",
        "id-add-module",
        "contract-setup",
        "contract-inline-body",
        "contract-generic-body",
        "contract-waits-to-wait",
        "contract-waits-to-sync",
        "error-type",
        "error-type-recover",
        "error-waits",
        "error-waits-recover",
        "error-syntax",
        "error-syntax-recover",
    ];
    let live_caller_kinds = [
        "id-add-module",
        "contract-setup",
        "contract-inline-body",
        "contract-generic-body",
        "contract-waits-to-wait",
        "contract-waits-to-sync",
    ];
    let mut baseline_sha = String::new();
    let mut prev_ok_sha = String::new();
    for (line, kind) in lines.iter().zip(expected_kinds.iter()) {
        assert_jsonl_row_has_schema(line);
        assert!(line.contains(&format!("\"kind\":\"{kind}\"")), "expected kind {kind} in {line}");
        assert!(
            !line.contains("\"file\":\"aaa_unrelated/") && !line.contains("\"file\":\"aaa_broken/"),
            "target discovery leaked outside program module closure: {line}"
        );
        if cfg!(target_os = "linux") {
            assert!(
                line.contains("\"actually_served\":true"),
                "expected resident server to serve {kind} on Linux: {line}"
            );
        }
        let sha = extract_bin_sha256(line);
        if *kind == "baseline" {
            assert_eq!(sha.len(), 64, "baseline missing 64-hex bin_sha256: {line}");
            baseline_sha = sha.to_string();
        }
        if live_caller_kinds.contains(kind) {
            assert_eq!(sha.len(), 64, "step {kind} missing 64-hex bin_sha256: {line}");
            assert_ne!(
                sha, prev_ok_sha,
                "synthetic step {kind} produced identical binary SHA-256 to prior valid step \
                 (caller may be dead-code eliminated)"
            );
            if *kind == "id-add-module" {
                assert_ne!(
                    sha, baseline_sha,
                    "synthetic step id-add-module matched baseline binary SHA-256 \
                     (added-module caller may be dead-code eliminated)"
                );
            }
        }
        if !sha.is_empty() {
            prev_ok_sha = sha.to_string();
        }
    }
}

#[test]
fn commits_mode_replays_git_sequence_with_three_arm_parity() {
    let scratch = ScratchDir::new("commits");
    let repo = scratch.path.join("repo");
    let work = scratch.path.join("work");
    let report = scratch.path.join("commits.jsonl");
    std::fs::create_dir_all(&repo).unwrap();

    run_git(&repo, &["init", "--quiet"]);
    write_fixture(&repo);
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "--quiet", "-m", "commit 1: initial fixture"]);

    write_file(
        &repo.join("leaf/leaf.lsc"),
        "pub fn greeting() -> str:\n  \"hello-commit-2\"\n\npub fn scale(n: int) -> int:\n  n.add(9, saturate)\n",
    );
    run_git(&repo, &["add", "leaf/leaf.lsc"]);
    run_git(&repo, &["commit", "--quiet", "-m", "commit 2: edit leaf body"]);

    write_file(
        &repo.join("mid/mid.lsc"),
        "import leaf\n\nfn tag() -> str:\n  \"c3\"\n\npub fn render(n: int) -> str:\n  f'${tag()}:${leaf.greeting()}:${leaf.scale(n)}'\n",
    );
    run_git(&repo, &["add", "mid/mid.lsc"]);
    run_git(&repo, &["commit", "--quiet", "-m", "commit 3: add helper in mid"]);

    let head_before = Command::new("git").current_dir(&repo).args(["rev-parse", "HEAD"]).checked_output();
    let head_before_sha = String::from_utf8_lossy(&head_before.stdout).trim().to_string();

    let lsc = lsc_test_compiler::path();
    let out = Command::new(lsc)
        .current_dir(root())
        .args([
            "run",
            "tools/edit-replay",
            "--",
            "--lsc",
            lsc,
            "--tree",
            repo.to_str().unwrap(),
            "--program",
            "main.lsc",
            "--work",
            work.to_str().unwrap(),
            "--mode",
            "commits",
            "--commits",
            "3",
            "--served",
            "on",
            "--verify",
            "on",
            "--out",
            report.to_str().unwrap(),
        ])
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "edit-replay commits failed:\nstdout:\n{stdout}\nstderr:\n{stderr}");

    let head_after = Command::new("git").current_dir(&repo).args(["rev-parse", "HEAD"]).checked_output();
    assert_eq!(String::from_utf8_lossy(&head_after.stdout).trim(), head_before_sha);

    let jsonl = std::fs::read_to_string(&report).expect("read commits.jsonl");
    let lines: Vec<&str> = jsonl.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 3, "expected 3 commit steps, got {}:\n{jsonl}", lines.len());
    for (idx, line) in lines.iter().enumerate() {
        assert_jsonl_row_has_schema(line);
        let prefix = if idx == 0 { "\"kind\":\"commit-base:" } else { "\"kind\":\"commit:" };
        assert!(line.contains(prefix), "expected {prefix} in {line}");
        if cfg!(target_os = "linux") {
            assert!(
                line.contains("\"actually_served\":true"),
                "expected served commit step {idx} on Linux: {line}"
            );
        }
    }
}

#[test]
fn commits_mode_replays_merge_commit_first_parent_history() {
    let scratch = ScratchDir::new("commits-merges");
    let repo = scratch.path.join("repo");
    let work = scratch.path.join("work");
    let report = scratch.path.join("merges.jsonl");
    std::fs::create_dir_all(&repo).unwrap();

    run_git(&repo, &["init", "-b", "main", "--quiet"]);
    write_fixture(&repo);
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "--quiet", "-m", "commit 1: initial fixture"]);

    // Land PR 1 as a merge commit touching `leaf/leaf.lsc`.
    run_git(&repo, &["checkout", "--quiet", "-b", "pr-1"]);
    write_file(
        &repo.join("leaf/leaf.lsc"),
        "import lsc/json\n\npub fn greeting() -> str:\n  _ = json.encode<str>(\"pr-1\")\n  \"hello-merge-1\"\n\npub fn scale(n: int) -> int:\n  n.add(11, saturate)\n",
    );
    run_git(&repo, &["add", "leaf/leaf.lsc"]);
    run_git(&repo, &["commit", "--quiet", "-m", "pr-1: edit leaf"]);
    run_git(&repo, &["checkout", "--quiet", "main"]);
    run_git(&repo, &["merge", "--quiet", "--no-ff", "pr-1", "-m", "Merge PR 1"]);

    // Land PR 2 as a docs-only merge commit (should be skipped by `*.lsc` filter).
    run_git(&repo, &["checkout", "--quiet", "-b", "pr-2-docs"]);
    write_file(&repo.join("README.md"), "docs only\n");
    run_git(&repo, &["add", "README.md"]);
    run_git(&repo, &["commit", "--quiet", "-m", "pr-2: docs"]);
    run_git(&repo, &["checkout", "--quiet", "main"]);
    run_git(&repo, &["merge", "--quiet", "--no-ff", "pr-2-docs", "-m", "Merge PR 2 (docs)"]);

    // Land PR 3 as a merge commit touching `mid/mid.lsc`.
    run_git(&repo, &["checkout", "--quiet", "-b", "pr-3"]);
    write_file(
        &repo.join("mid/mid.lsc"),
        "import leaf\n\nfn tag() -> str:\n  \"m3\"\n\npub fn render(n: int) -> str:\n  f'${tag()}:${leaf.greeting()}:${leaf.scale(n)}'\n",
    );
    run_git(&repo, &["add", "mid/mid.lsc"]);
    run_git(&repo, &["commit", "--quiet", "-m", "pr-3: edit mid"]);
    run_git(&repo, &["checkout", "--quiet", "main"]);
    run_git(&repo, &["merge", "--quiet", "--no-ff", "pr-3", "-m", "Merge PR 3"]);

    let lsc = lsc_test_compiler::path();
    let out = Command::new(lsc)
        .current_dir(root())
        .args([
            "run",
            "tools/edit-replay",
            "--",
            "--lsc",
            lsc,
            "--tree",
            repo.to_str().unwrap(),
            "--program",
            "main.lsc",
            "--work",
            work.to_str().unwrap(),
            "--mode",
            "commits",
            "--commits",
            "3",
            "--served",
            "on",
            "--verify",
            "on",
            "--out",
            report.to_str().unwrap(),
        ])
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "edit-replay merge commits failed:\nstdout:\n{stdout}\nstderr:\n{stderr}");

    let jsonl = std::fs::read_to_string(&report).expect("read merges.jsonl");
    let lines: Vec<&str> = jsonl.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        3,
        "expected 3 first-parent .lsc commits (base + 2 merges), got {}:\n{jsonl}",
        lines.len()
    );
    assert!(
        lines[1].contains("\"file\":\"leaf/leaf.lsc\""),
        "merge 1 should report leaf/leaf.lsc: {}",
        lines[1]
    );
    assert!(lines[2].contains("\"file\":\"mid/mid.lsc\""), "merge 2 should report mid/mid.lsc: {}", lines[2]);
    for (idx, line) in lines.iter().enumerate() {
        assert_jsonl_row_has_schema(line);
        let prefix = if idx == 0 { "\"kind\":\"commit-base:" } else { "\"kind\":\"commit:" };
        assert!(line.contains(prefix), "expected {prefix} in {line}");
        if cfg!(target_os = "linux") {
            assert!(
                line.contains("\"actually_served\":true"),
                "expected served merge commit step {idx} on Linux: {line}"
            );
        }
    }
}

fn extract_bin_sha256(line: &str) -> &str {
    let marker = "\"bin_sha256\":\"";
    let start = line.find(marker).expect("missing bin_sha256") + marker.len();
    let end = line[start..].find('"').expect("unterminated bin_sha256") + start;
    &line[start..end]
}

#[test]
fn semantic_mode_gate0_all_mutation_classes_three_arm_parity() {
    let scratch = ScratchDir::new("semantic-gate0");
    let tree = scratch.path.join("fixture");
    let work = scratch.path.join("work");
    let report = scratch.path.join("semantic.jsonl");
    write_fixture(&tree);

    let orig_main = std::fs::read_to_string(tree.join("main.lsc")).unwrap();
    let orig_mid = std::fs::read_to_string(tree.join("mid/mid.lsc")).unwrap();
    let orig_leaf = std::fs::read_to_string(tree.join("leaf/leaf.lsc")).unwrap();

    let lsc = lsc_test_compiler::path();
    let out = Command::new(lsc)
        .current_dir(root())
        .args([
            "run",
            "tools/edit-replay",
            "--",
            "--lsc",
            lsc,
            "--tree",
            tree.to_str().unwrap(),
            "--program",
            "main.lsc",
            "--work",
            work.to_str().unwrap(),
            "--mode",
            "semantic",
            "--served",
            "on",
            "--verify",
            "on",
            "--out",
            report.to_str().unwrap(),
        ])
        .env("LSC_FIX", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "edit-replay semantic (Gate 0) failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    // Caller's --tree checkout must remain completely untouched.
    assert_eq!(std::fs::read_to_string(tree.join("main.lsc")).unwrap(), orig_main);
    assert_eq!(std::fs::read_to_string(tree.join("mid/mid.lsc")).unwrap(), orig_mid);
    assert_eq!(std::fs::read_to_string(tree.join("leaf/leaf.lsc")).unwrap(), orig_leaf);
    assert!(!tree.join("ersem").exists(), "semantic mode leaked ersem into --tree");
    assert!(!tree.join("ersem_ext").exists(), "semantic mode leaked ersem_ext into --tree");
    assert!(!tree.join("ersem_shard").exists(), "semantic mode leaked ersem_shard into --tree");

    let jsonl = std::fs::read_to_string(&report).expect("read semantic.jsonl");
    let lines: Vec<&str> = jsonl.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 41, "expected 41 semantic steps, got {}:\n{jsonl}", lines.len());

    let expected_kinds = [
        "sem-baseline",
        "sem-body-leaf",
        "sem-body-mid",
        "sem-id-insert-before",
        "sem-id-remove-before",
        "sem-sibling-alias",
        "sem-sibling-struct-default",
        "sem-sibling-param-default",
        "sem-sibling-shadow-error",
        "sem-sibling-shadow-resolve",
        "sem-sibling-shadow-restore",
        "sem-sibling-moved-once-on",
        "sem-sibling-moved-once-off",
        "sem-sibling-mut-field-write",
        "sem-sibling-leaf-grow",
        "sem-sibling-leaf-shrink",
        "sem-nested-gen-exported",
        "sem-nested-gen-private",
        "sem-nested-inline-exported",
        "sem-nested-inline-private",
        "sem-gen-private-plain-moved-once-on",
        "sem-gen-private-plain-moved-once-off",
        "sem-gen-tiny-plain-helper",
        "sem-gen-struct-type-arg-field",
        "sem-bound-method-non-inline",
        "sem-bound-method-inline",
        "sem-bound-method-nested-inline",
        "sem-shard-32-to-33",
        "sem-shard-33-to-32",
        "sem-waits-to-wait",
        "sem-waits-missing-error",
        "sem-waits-to-sync",
        "sem-inline-attr-add",
        "sem-inline-attr-body",
        "sem-inline-attr-remove",
        "sem-gen-body-moved-once-on",
        "sem-gen-body-moved-once-off",
        "sem-error-type",
        "sem-error-type-recover",
        "sem-error-syntax",
        "sem-error-syntax-recover",
    ];
    let error_kinds =
        ["sem-sibling-shadow-error", "sem-waits-missing-error", "sem-error-type", "sem-error-syntax"];
    // Steps that only add or remove `@inline` on an already small function body
    // may produce identical native codegen; every other valid mutation step must
    // genuinely change the compiled executable SHA-256 so dead-code elimination
    // cannot hide a stale-cache bug.
    let allow_same_sha = ["sem-inline-attr-add", "sem-inline-attr-remove"];
    let shard_boundary_kinds = ["sem-shard-32-to-33", "sem-shard-33-to-32"];
    let mut prev_ok_sha = String::new();
    for (line, kind) in lines.iter().zip(expected_kinds.iter()) {
        assert_jsonl_row_has_schema(line);
        assert!(line.contains(&format!("\"kind\":\"{kind}\"")), "expected kind {kind} in {line}");
        if cfg!(target_os = "linux") {
            assert!(
                line.contains("\"actually_served\":true"),
                "expected resident server to serve {kind} on Linux: {line}"
            );
        }
        if shard_boundary_kinds.contains(kind) {
            assert!(
                line.contains("\"cold_diag\":\"\""),
                "expected zero compiler/annotation diagnostics on {kind}: {line}"
            );
            assert!(
                line.contains("\"unserved_check_rechecks\":1"),
                "expected 0 downstream re-checks (only ersem_shard = 1) in unserved arm on {kind}: {line}"
            );
            assert!(
                line.contains("\"served_check_rechecks\":1"),
                "expected 0 downstream re-checks (only ersem_shard = 1) in served arm on {kind}: {line}"
            );
        }
        let sha = extract_bin_sha256(line);
        if error_kinds.contains(kind) {
            assert!(sha.is_empty(), "error step {kind} should have empty bin_sha256: {line}");
        } else {
            assert_eq!(sha.len(), 64, "valid step {kind} missing 64-hex bin_sha256: {line}");
            if !prev_ok_sha.is_empty() && !allow_same_sha.contains(kind) {
                assert_ne!(
                    sha, prev_ok_sha,
                    "semantic mutation {kind} produced identical binary SHA-256 to prior valid step \
                     (mutation may be dead-code eliminated or ineffective)"
                );
            }
            prev_ok_sha = sha.to_string();
        }
    }
}
