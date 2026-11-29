//! Automatic scope-only flags must not disable repair or leak to programs.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn workspace() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "fix-local-scope-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

fn command(dir: &std::path::Path, args: &[&str]) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(args);
    for name in [
        "CI",
        "JENKINS_URL",
        "TF_BUILD",
        "TEAMCITY_VERSION",
        "USER",
        "MAC_CI_SANDBOX",
        "PICK_HOST",
        "LSC_RESERVED_HOST",
        "LSC_STRICT_RUNNER",
        "LSC_FIX_VERIFY",
    ] {
        command.env_remove(name);
    }
    // Explicitly on even under a build runner; this fixture tests the switch,
    // not implicit CI suppression (covered by fix_on_build.rs).
    command.env("LSC_FIX", "on");
    command
}

fn lsc(dir: &std::path::Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

const BROKEN: &str = "fn main() -> int in 0..255:\n  x = 1\n  x = 2\n  x\n";

#[test]
fn root_only_keeps_root_automatic_repair_and_exit_three() {
    for each in [false, true] {
        let dir = workspace();
        std::fs::write(dir.join("main.lsc"), BROKEN).unwrap();
        let args = if each {
            vec!["check", "--each", "--fix-root-only", "main.lsc"]
        } else {
            vec!["check", "--fix-root-only", "main.lsc"]
        };
        let out = lsc(&dir, &args);
        assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
        assert_ne!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), BROKEN);
    }
}

#[test]
fn run_scope_flag_is_removed_but_program_scope_argument_remains() {
    let dir = workspace();
    std::fs::write(
        dir.join("main.lsc"),
        "fn main[args]() -> int in 0..255:\n  words = args.list()\n  if words.contains(\"--fix-root-only\"): return 7\n  0\n",
    ).unwrap();
    let out = lsc(&dir, &["run", "--fix-root-only", "main.lsc"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let out = lsc(&dir, &["run", "--fix-root-only", "main.lsc", "--fix-root-only"]);
    assert_eq!(out.status.code(), Some(7), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn duplicate_scope_flag_and_test_scope_fail_loudly() {
    let dir = workspace();
    let out = lsc(&dir, &["check", "--fix-root-only", "--fix-root-only", "main.lsc"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("`--fix-root-only` is given twice"));
    let out = lsc(&dir, &["test", "--fix-root-only", "main.lsc"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("lsc test never fixes"));
}

const DEP_BROKEN: &str = "pub fn value() -> int:\n  x = 1\n  x = 2\n  x\n";

fn dependency_workspace_at(dir: PathBuf) -> PathBuf {
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::create_dir_all(dir.join("shared")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import ext\n\nfn main() -> int in 0..255:\n  if ext.value() == 2: return 0\n  1\n",
    )
    .unwrap();
    std::fs::write(dir.join("shared/value.lsc"), DEP_BROKEN).unwrap();
    dir
}

fn dependency_workspace() -> PathBuf {
    dependency_workspace_at(workspace())
}

// Cargo's target/tmp may be inside the build checkout. Use the OS temporary
// directory so removing the fixture marker really leaves no Git ancestor.
fn no_git_dependency_workspace() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "lsc-no-git-scope-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dependency_workspace_at(dir)
}

#[test]
fn the_direct_automatic_child_never_writes_a_dependency_folder_but_manual_fix_does() {
    let dir = dependency_workspace();
    // Another checkout's folder: the direct automatic child is root-only, so it
    // neither refuses nor writes it (a build's own fix always ran `--root-only`).
    std::fs::create_dir_all(dir.join("shared/.git")).unwrap();
    let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "--dep", "ext=shared", "app/main.lsc"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("in 1 dependency file not written"), "{err}");
    assert!(!err.contains("automatic repair refuses"), "{err}");
    assert!(!err.contains("source folders to write:"), "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
    assert!(!dir.join("shared/.lightscript").exists());
    let out = lsc(&dir, &["fix", "--dep", "ext=shared", "app/main.lsc"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
}

#[cfg(unix)]
#[test]
fn a_read_only_dependency_is_left_alone_by_the_direct_automatic_child() {
    use std::os::unix::fs::PermissionsExt;
    for folder in [false, true] {
        let dir = dependency_workspace();
        let protected = dir.join(if folder { "shared" } else { "shared/value.lsc" });
        let before = std::fs::metadata(&protected).unwrap().permissions();
        std::fs::set_permissions(
            &protected,
            std::fs::Permissions::from_mode(if folder { 0o555 } else { 0o444 }),
        )
        .unwrap();
        let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "--dep", "ext=shared", "app/main.lsc"]);
        std::fs::set_permissions(&protected, before).unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert!(err.contains("in 1 dependency file not written"), "{err}");
        assert!(!err.contains("read-only source"), "{err}");
        assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
        assert!(!dir.join("shared/.lightscript").exists());
    }
}

#[test]
fn a_shared_source_directory_lock_blocks_manual_repair_until_released() {
    let dir = dependency_workspace();
    std::fs::create_dir_all(dir.join("shared/.lightscript")).unwrap();
    let holder = std::fs::File::create(dir.join("shared/.lightscript/local-fix.lock")).unwrap();
    holder.lock().unwrap();
    let mut child = command(&dir, &["fix", "--dep", "ext=shared", "app/main.lsc"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let waiting = child.try_wait().unwrap().is_none();
    let unchanged = std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap() == DEP_BROKEN;
    drop(holder);
    let out = child.wait_with_output().unwrap();
    assert!(waiting, "manual repair did not wait: {}", String::from_utf8_lossy(&out.stderr));
    assert!(unchanged, "shared source was written while another process held its lock");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.matches("waiting for it (").count(), 1, "{err}");
    assert!(err.contains("shared/.lightscript/local-fix.lock"), "{err}");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
}

#[test]
fn check_only_never_creates_source_locks() {
    let dir = dependency_workspace();
    let out = lsc(&dir, &["fix", "--check", "--dep", "ext=shared", "app/main.lsc"]);
    assert!(!out.status.success());
    assert!(!dir.join("shared/.lightscript").exists());
    assert!(!dir.join("app/.lightscript").exists());
    assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
}

#[test]
fn dependency_only_errors_are_not_repaired_by_the_automatic_fix() {
    // The build's own fix writes the program's folder only, with or without
    // `--fix-root-only`; the dependency's error stands with the hint.
    for mode in ["check", "run"] {
        for flag in [None, Some("--fix-root-only")] {
            let dir = dependency_workspace();
            let mut words = vec![mode];
            words.extend(flag);
            words.extend(["--dep", "ext=shared", "app/main.lsc"]);
            let out = lsc(&dir, &words);
            assert_eq!(out.status.code(), Some(1), "{mode}: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
            assert!(!dir.join("shared/.lightscript").exists());
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains("run `lsc fix shared`"), "{mode}: {err}");
        }
    }
}

#[cfg(unix)]
#[test]
fn clean_read_only_dependency_does_not_block_or_gain_metadata() {
    use std::os::unix::fs::PermissionsExt;
    let dir = dependency_workspace();
    std::fs::write(dir.join("shared/value.lsc"), "pub fn value() -> int:\n  2\n").unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import ext\n\nfn main() -> int in 0..255:\n  x = ext.value()\n  x = 2\n  if x == 2: return 0\n  1\n",
    )
    .unwrap();
    let protected = dir.join("shared");
    let before = std::fs::metadata(&protected).unwrap().permissions();
    std::fs::set_permissions(&protected, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = lsc(&dir, &["check", "--dep", "ext=shared", "app/main.lsc"]);
    std::fs::set_permissions(&protected, before).unwrap();
    assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!dir.join("shared/.lightscript").exists());
}

#[cfg(unix)]
#[test]
fn a_read_only_dependency_does_not_stop_the_direct_automatic_child_repairing_the_root() {
    use std::os::unix::fs::PermissionsExt;
    let dir = dependency_workspace();
    let source =
        "import ext\n\nfn main() -> int in 0..255:\n  x = ext.value()\n  x = 2\n  if x == 2: return 0\n  1\n";
    std::fs::write(dir.join("app/main.lsc"), source).unwrap();
    let protected = dir.join("shared/value.lsc");
    let before = std::fs::metadata(&protected).unwrap().permissions();
    std::fs::set_permissions(&protected, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "--dep", "ext=shared", "app/main.lsc"]);
    std::fs::set_permissions(&protected, before).unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("read-only source"), "{err}");
    assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), source, "{err}");
    assert_eq!(std::fs::read_to_string(protected).unwrap(), DEP_BROKEN);
    assert!(!dir.join("shared/.lightscript").exists());
}

#[cfg(unix)]
#[test]
fn automatic_repair_refuses_unreadable_git_identity_before_source_writes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), BROKEN).unwrap();
    let marker = dir.join(".git");
    let before = std::fs::metadata(&marker).unwrap().permissions();
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "app/main.lsc"]);
    std::fs::set_permissions(&marker, before).unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("git boundary"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
}

#[test]
fn the_direct_automatic_child_leaves_a_no_git_sibling_dependency_unwritten() {
    let dir = no_git_dependency_workspace();
    let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "--dep", "ext=shared", "app/main.lsc"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("in 1 dependency file not written"), "{err}");
    assert!(!err.contains("automatic repair refuses"), "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
    assert!(!dir.join("shared/.lightscript").exists());
}

#[cfg(unix)]
#[test]
fn named_read_only_file_keeps_existing_automatic_replacement_behavior() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace();
    let file = dir.join("main.lsc");
    std::fs::write(&file, BROKEN).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    let unchanged = std::fs::read_to_string(&file).unwrap() == BROKEN;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!unchanged);
}

#[cfg(unix)]
#[test]
fn automatic_repair_keeps_replacing_read_only_own_imported_modules() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import helper\nfn main() -> int in 0..255:\n  if helper.value() == 2: return 0\n  1\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("app/helper")).unwrap();
    let module = dir.join("app/helper/helper.lsc");
    std::fs::write(&module, DEP_BROKEN).unwrap();
    std::fs::set_permissions(&module, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = lsc(&dir, &["check", "app/main.lsc"]);
    let mode = std::fs::metadata(&module).unwrap().permissions().mode();
    std::fs::set_permissions(&module, std::fs::Permissions::from_mode(0o644)).unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{err}");
    assert_ne!(std::fs::read_to_string(&module).unwrap(), DEP_BROKEN, "{err}");
    assert!(!err.contains("refuses read-only"), "{err}");
    // The fix renames a new file over the old one, so it keeps the file's mode.
    assert_eq!(mode & 0o777, 0o444, "{err}");
}

// An own module whose folder holds its own `.git` is another checkout: the
// automatic fix refuses the whole batch before it writes any file, the named
// file in this checkout included, and a manual `lsc fix` writes both.
#[test]
fn automatic_repair_refuses_an_own_module_in_another_checkout_before_any_write() {
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app/helper/.git")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), OWN_MAIN_BROKEN).unwrap();
    std::fs::write(dir.join("app/helper/helper.lsc"), DEP_BROKEN).unwrap();
    for args in [&["fix", "--errors-only", "--automatic", "app/main.lsc"][..], &["check", "app/main.lsc"][..]]
    {
        let out = lsc(&dir, args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{args:?}: {err}");
        assert!(err.contains("automatic repair refuses source folder"), "{args:?}: {err}");
        assert!(err.contains("in another git repository"), "{args:?}: {err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
            OWN_MAIN_BROKEN,
            "{args:?}: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("app/helper/helper.lsc")).unwrap(),
            DEP_BROKEN,
            "{args:?}: {err}"
        );
    }
    let out = lsc(&dir, &["fix", "app/main.lsc"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), OWN_MAIN_BROKEN);
    assert_ne!(std::fs::read_to_string(dir.join("app/helper/helper.lsc")).unwrap(), DEP_BROKEN);
}

const OWN_MAIN_BROKEN: &str =
    "import helper\nfn main() -> int in 0..255:\n  x = helper.value()\n  x = 2\n  if x == 2: return 0\n  1\n";

#[test]
fn automatic_folder_output_is_settled_once_and_named_lone_is_the_exception() {
    // The direct automatic child's write of the program's folder: the scope
    // line comes once and first.
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), BROKEN).unwrap();
    let out = lsc(&dir, &["fix", "--errors-only", "--automatic", "app/"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(err.matches("lsc fix: source folders to write:").count(), 1, "{err}");
    assert!(err.lines().next().unwrap_or_default().starts_with("lsc fix: source folders to write:"), "{err}");
    let dir = workspace();
    std::fs::write(dir.join("main.lsc"), BROKEN).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{err}");
    assert!(!err.contains("source folders to write:"), "{err}");
}

#[test]
fn direct_automatic_child_prints_settled_scope_before_edit_details() {
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), BROKEN).unwrap();
    let out = lsc(&dir, &["fix", "--automatic", "--errors-only", "app/"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(err.lines().next().unwrap_or_default().starts_with("lsc fix: source folders to write:"), "{err}");
    assert_eq!(err.matches("lsc fix: source folders to write:").count(), 1, "{err}");
    let scope = err.find("lsc fix: source folders to write:").unwrap();
    let details = err.find("app/main.lsc:").unwrap_or_else(|| panic!("{err}"));
    assert!(scope < details, "{err}");
    assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
}

#[test]
fn automatic_folder_still_failing_prints_diagnostic_before_scope_and_details() {
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let source = "fn main[log]() -> int in 0..255:\n  x = 1\n  x = 2\n  y: int = \"s\"\n  _ <= log.out(f'x is ${x} ${y}')\n  3\n";
    std::fs::write(dir.join("app/main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "app/"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    let diagnostic = err.find(": error: ").unwrap_or_else(|| panic!("{err}"));
    let scope = err.find("lsc fix: source folders to write:").unwrap_or_else(|| panic!("{err}"));
    let details = err.find("made these edits").unwrap_or_else(|| panic!("{err}"));
    assert!(diagnostic < scope && scope < details, "{err}");
    assert_eq!(err.matches("lsc fix: source folders to write:").count(), 1, "{err}");
}

// The same durable wait report used by fix_lone_lock.rs confirms an actual
// failed OS lock acquisition. stderr can remain buffered while the task waits.
fn wait_for_source_lock(child: &mut std::process::Child, report: &std::path::Path) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        if std::fs::read_to_string(report).unwrap_or_default().contains("\"shared_waited\":\"yes\"") {
            return true;
        }
        if child.try_wait().unwrap().is_some() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

fn locked_replanning_changes(stop_after_three: bool) {
    let dir = dependency_workspace();
    // Every discovered target has a real, independently held OS lock. If the
    // implementation writes without reacquiring a changed set, bytes expose it.
    let mut holders = Vec::new();
    for i in 0..4 {
        let folder = dir.join(format!("shared{i}"));
        std::fs::create_dir_all(folder.join(".lightscript")).unwrap();
        std::fs::write(folder.join("value.lsc"), DEP_BROKEN).unwrap();
        let holder = std::fs::File::create(folder.join(".lightscript/local-fix.lock")).unwrap();
        holder.lock().unwrap();
        holders.push(Some(holder));
    }
    let declaration = |i| format!("[Dep(name: \"ext\", path: \"../shared{i}\")]\n");
    std::fs::write(dir.join("app/deps.lsc"), declaration(0)).unwrap();
    let report = dir.join("attempt.json");
    let stdout = std::fs::File::create(dir.join("fix.stdout")).unwrap();
    let stderr = std::fs::File::create(dir.join("fix.stderr")).unwrap();
    let mut child = command(&dir, &["fix", "app/main.lsc"])
        .env("LSC_FIX_ATTEMPT_REPORT", &report)
        .stdout(stdout)
        .stderr(stderr)
        .spawn()
        .unwrap();
    let attempts = if stop_after_three { 3 } else { 2 };
    let mut reached = 0;
    let changes = (|| -> std::io::Result<bool> {
        for (i, holder) in holders.iter_mut().enumerate().take(attempts) {
            if !wait_for_source_lock(&mut child, &report) {
                return Ok(false);
            }
            reached += 1;
            for j in 0..4 {
                if std::fs::read_to_string(dir.join(format!("shared{j}/value.lsc")))? != DEP_BROKEN {
                    return Ok(false);
                }
            }
            if stop_after_three || i == 0 {
                std::fs::write(dir.join("app/deps.lsc"), declaration(i + 1))?;
            }
            // Remove the completed handshake before releasing this lock, so only
            // the next call to fxLocalLocks can satisfy the next observation.
            std::fs::remove_file(&report)?;
            drop(holder.take());
        }
        Ok(true)
    })();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut exited = false;
    if matches!(changes, Ok(true)) {
        while std::time::Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                exited = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if !exited {
        let _ = child.kill();
    }
    // Bound final exit as well: a faulty fourth acquisition must fail, not hang.
    // Reap before releasing the remaining locks or allowing assertions to unwind.
    let status = child.wait().unwrap();
    drop(holders);
    let err = std::fs::read_to_string(dir.join("fix.stderr")).unwrap();
    assert!(matches!(changes, Ok(true)), "locked handshake failed after {reached} waits: {changes:?}: {err}");
    assert!(exited, "fix did not exit after {attempts} locked attempts: {err}");
    assert_eq!(reached, attempts, "never reached lock {reached}: {err}");
    assert_eq!(err.matches("waiting for it (").count(), attempts, "{err}");
    for i in 0..attempts {
        assert!(
            err.contains(&dir.join(format!("shared{i}/.lightscript/local-fix.lock")).display().to_string()),
            "{err}"
        );
    }
    if stop_after_three {
        assert_eq!(status.code(), Some(1), "{err}");
        assert!(err.contains("proposed source folders changed during 3 locked planning attempts; wrote no sources; retry the command"), "{err}");
        assert!(!dir.join(".lightscript/fix.log").exists());
        for i in 0..4 {
            assert_eq!(
                std::fs::read_to_string(dir.join(format!("shared{i}/value.lsc"))).unwrap(),
                DEP_BROKEN
            );
        }
    } else {
        assert!(status.success(), "{err}");
        assert_eq!(std::fs::read_to_string(dir.join("shared0/value.lsc")).unwrap(), DEP_BROKEN);
        assert_ne!(std::fs::read_to_string(dir.join("shared1/value.lsc")).unwrap(), DEP_BROKEN);
    }
}

#[test]
fn changed_writer_directories_are_relocked_before_repair() {
    locked_replanning_changes(false);
}

#[test]
fn three_changed_locked_plans_refuse_without_source_writes() {
    locked_replanning_changes(true);
}

#[test]
fn external_dependency_origin_records_exact_root_and_terminal_destination() {
    for log_off in [false, true] {
        let dir = dependency_workspace();
        // The initiating checkout is app, not its parent or its sibling source.
        std::fs::create_dir_all(dir.join("app/.git")).unwrap();
        let root = dir.join("app").canonicalize().unwrap();
        let folder = dir.join("shared").canonicalize().unwrap();
        let pointer = folder.join(".lightscript/fix-origin");
        std::fs::create_dir_all(pointer.parent().unwrap()).unwrap();
        std::fs::write(&pointer, "previous external repair\n").unwrap();
        let mut check = command(&root, &["fix", "--check", "--dep", "ext=../shared", "main.lsc"]);
        check.env_remove("LSC_FIX_LOG");
        let out = check.output().unwrap();
        assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(&pointer).unwrap(), "previous external repair\n");
        assert_eq!(std::fs::read_to_string(folder.join("value.lsc")).unwrap(), DEP_BROKEN);
        assert!(!root.join(".lightscript").exists());
        let mut fix = command(&root, &["fix", "--dep", "ext=../shared", "main.lsc"]);
        fix.env_remove("LSC_FIX_LOG");
        if log_off {
            fix.env("LSC_FIX_LOG", "off");
        }
        let out = fix.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        let exact = if log_off {
            "LSC_FIX_LOG=off: exact edits were printed to the initiating terminal".to_owned()
        } else {
            format!("exact edits: {}", root.join(".lightscript/fix.log").display())
        };
        assert_eq!(
            std::fs::read_to_string(&pointer).unwrap(),
            format!(
                "lsc fix initiating root: {}\n{exact}\nThis pointer describes the most recent repair from another root; the root log can later be overwritten.\n",
                root.display()
            )
        );
        let notice = format!(
            "lsc fix: repaired local source outside {}; origin notice: {}; {exact}",
            root.display(),
            pointer.display()
        );
        assert_eq!(err.lines().filter(|line| *line == notice).count(), 1, "{err}");
        assert!(!folder.join(".lightscript/fix.log").exists());
        assert_eq!(root.join(".lightscript/fix.log").exists(), !log_off);
        assert_ne!(std::fs::read_to_string(folder.join("value.lsc")).unwrap(), DEP_BROKEN);
    }
}

const OWN_AND_DEPENDENCY: &str =
    "import ext\n\nfn main() -> int in 0..255:\n  x = 1\n  x = 2\n  if ext.value() == x: return 0\n  1\n";
const DEP_CLEAN: &str = "pub fn value() -> int:\n  2\n";

fn ordinary_runs_report(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join("attempt.json")).unwrap().replace([' ', '\n'], "")
}

#[test]
fn loaded_clean_dependency_does_not_replay_an_own_only_repair() {
    for timing in [false, true] {
        for declared in [false, true] {
            let dir = dependency_workspace();
            std::fs::write(dir.join("shared/value.lsc"), DEP_CLEAN).unwrap();
            std::fs::write(dir.join("app/main.lsc"), OWN_AND_DEPENDENCY).unwrap();
            let mut args = vec!["fix", "--errors-only"];
            if declared {
                std::fs::write(dir.join("app/deps.lsc"), "[Dep(name: \"ext\", path: \"../shared\")]\n")
                    .unwrap();
            } else {
                args.extend(["--dep", "ext=shared"]);
            }
            args.push("app/");
            let mut cmd = command(&dir, &args);
            cmd.env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"));
            cmd.env_remove("LSC_FIX_TIMINGS");
            if timing {
                cmd.env("LSC_FIX_TIMINGS", "on");
            }
            let out = cmd.output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{err}");
            assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), OWN_AND_DEPENDENCY);
            assert_eq!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_CLEAN);
            let report = ordinary_runs_report(&dir);
            assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {err}");
            assert!(!dir.join("app/.lightscript/local-fix.lock").exists(), "{err}");
            assert!(!dir.join("shared/.lightscript").exists(), "{err}");
            assert!(err.contains("source folder app/"), "existing heading retained: {err}");
        }
    }
}

// One whole-program fix of the own-and-dependency fixture: its stderr, the
// attempt report and the two sources it leaves. `direct` is the default
// (`LSC_FIX_DIRECT_APPLY` unset) or `off`, the locked reload.
fn own_and_dependency_fix(direct: bool) -> (String, String, String, String) {
    own_and_dependency_fix_of(direct, OWN_AND_DEPENDENCY)
}

fn own_and_dependency_fix_of(direct: bool, own: &str) -> (String, String, String, String) {
    let dir = dependency_workspace();
    std::fs::write(dir.join("app/main.lsc"), own).unwrap();
    let mut cmd = command(&dir, &["fix", "--errors-only", "--dep", "ext=shared", "app/"]);
    cmd.env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"));
    cmd.env("LSC_FIX_TIMINGS", "on");
    cmd.env_remove("LSC_FIX_DIRECT_APPLY");
    if !direct {
        cmd.env("LSC_FIX_DIRECT_APPLY", "off");
    }
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{err}");
    assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), own);
    assert_ne!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
    assert!(dir.join("app/.lightscript/local-fix.lock").exists(), "{err}");
    assert!(dir.join("shared/.lightscript/local-fix.lock").exists(), "{err}");
    (
        ordinary_runs_report(&dir),
        err,
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(),
    )
}

#[test]
fn later_dependency_edit_keeps_the_entire_own_first_batch_locked() {
    let (report, err, _, _) = own_and_dependency_fix(false);
    assert!(report.contains("\"ordinary_runs\":\"3\""), "{report}: {err}");
}

#[test]
fn a_dependency_batch_is_written_from_the_first_pipeline_with_the_same_bytes() {
    let (report, err, own, dependency) = own_and_dependency_fix(true);
    assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {err}");
    assert!(err.contains("lsc fix: timing: direct apply: "), "no accepted-route line: {err}");
    assert!(!err.contains("direct apply refused"), "{err}");
    let (_, _, old_own, old_dependency) = own_and_dependency_fix(false);
    assert_eq!(own, old_own, "own source differs from the locked reload's");
    assert_eq!(dependency, old_dependency, "dependency source differs from the locked reload's");
}

// The own source imports one of lsc's carried libraries, which has no file on
// disk and so no folder the record could list: the batch still takes the direct
// route (a record of that folder would be unreadable and refuse every time).
const OWN_AND_DEPENDENCY_CARRIED: &str = "import ext\nimport lsc/json\n\nfn main() -> int in 0..255:\n  x = 1\n  x = 2\n  doc = json.parse(\"1\")\n  if doc is json.JsonError: return 2\n  if ext.value() == x: return 0\n  1\n";

#[test]
fn a_dependency_batch_whose_program_imports_a_carried_package_takes_the_direct_route() {
    let (report, err, _, _) = own_and_dependency_fix_of(true, OWN_AND_DEPENDENCY_CARRIED);
    assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {err}");
    assert!(err.contains("lsc fix: timing: direct apply: "), "no accepted-route line: {err}");
    assert!(!err.contains("direct apply refused"), "{err}");
}

// A program with no dependency folder never takes the direct route: no route
// line, and one pipeline as before. The test cannot see whether a record was kept.
#[test]
fn a_program_with_no_dependency_folder_prints_no_direct_route_line() {
    let dir = workspace();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "fn main() -> int in 0..255:\n  x = 1\n  x = 2\n  if x == 2: return 0\n  1\n",
    )
    .unwrap();
    let mut cmd = command(&dir, &["fix", "--errors-only", "app/"]);
    cmd.env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"));
    cmd.env("LSC_FIX_TIMINGS", "on");
    cmd.env_remove("LSC_FIX_DIRECT_APPLY");
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{err}");
    assert!(!err.contains("direct apply"), "{err}");
    let report = ordinary_runs_report(&dir);
    assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {err}");
}

// Another process holds the dependency's lock, so the checked batch waits for
// it after its check. `change` edits the workspace meanwhile. Returns the
// workspace and the run's stderr; the run must still succeed (the locked reload).
fn fix_with_change_after_the_check(change: impl Fn(&std::path::Path)) -> (PathBuf, String) {
    let dir = dependency_workspace();
    std::fs::write(dir.join("app/main.lsc"), OWN_AND_DEPENDENCY).unwrap();
    std::fs::create_dir_all(dir.join("shared/.lightscript")).unwrap();
    let holder = std::fs::File::create(dir.join("shared/.lightscript/local-fix.lock")).unwrap();
    holder.lock().unwrap();
    let report = dir.join("attempt.json");
    let stderr = std::fs::File::create(dir.join("fix.stderr")).unwrap();
    let mut child = command(&dir, &["fix", "--errors-only", "--dep", "ext=shared", "app/"])
        .env("LSC_FIX_ATTEMPT_REPORT", &report)
        .env("LSC_FIX_TIMINGS", "on")
        .env_remove("LSC_FIX_DIRECT_APPLY")
        .stderr(stderr)
        .spawn()
        .unwrap();
    let reached = wait_for_source_lock(&mut child, &report);
    change(&dir);
    drop(holder);
    let status = child.wait().unwrap();
    let err = std::fs::read_to_string(dir.join("fix.stderr")).unwrap();
    assert!(reached, "never waited for the dependency lock: {err}");
    assert!(status.success(), "{err}");
    let runs = ordinary_runs_report(&dir);
    assert!(runs.contains("\"ordinary_runs\":\"3\""), "no fallback to the locked reload: {runs}: {err}");
    assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), OWN_AND_DEPENDENCY);
    (dir, err)
}

#[test]
fn a_dependency_changed_after_the_check_falls_back_to_the_locked_reload() {
    let changed = format!("{DEP_BROKEN}\npub fn other() -> int:\n  3\n");
    let (dir, err) = fix_with_change_after_the_check(|dir| {
        std::fs::write(dir.join("shared/value.lsc"), format!("{DEP_BROKEN}\npub fn other() -> int:\n  3\n"))
            .unwrap();
    });
    assert!(
        err.contains(
            "direct apply refused, locked reload follows: shared/value.lsc changed since it was checked"
        ),
        "{err}"
    );
    let dependency = std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap();
    assert!(
        dependency.contains("pub fn other() -> int:\n  3\n"),
        "the stale candidate was written: {dependency}"
    );
    assert_ne!(dependency, changed, "the changed dependency was not repaired");
}

#[test]
fn a_file_added_to_a_dependency_folder_after_the_check_falls_back() {
    let (dir, err) = fix_with_change_after_the_check(|dir| {
        std::fs::write(dir.join("shared/extra.lsc"), "pub fn extra() -> int:\n  5\n").unwrap();
    });
    assert!(
        err.contains(
            "direct apply refused, locked reload follows: the files of shared changed since the load"
        ),
        "{err}"
    );
    assert_ne!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
}

#[test]
fn a_dependency_declaration_appearing_after_the_check_falls_back() {
    let (dir, err) = fix_with_change_after_the_check(|dir| {
        std::fs::write(dir.join("app/deps.lsc"), "[Dep(name: \"ext\", path: \"../shared\")]\n").unwrap();
    });
    assert!(
        err.contains("direct apply refused, locked reload follows: app/deps.lsc appeared since the load"),
        "{err}"
    );
    assert_ne!(std::fs::read_to_string(dir.join("shared/value.lsc")).unwrap(), DEP_BROKEN);
}
