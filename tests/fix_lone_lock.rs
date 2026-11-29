//! The import-free fast path keeps the shared writer lock and fresh inputs.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const BROKEN: &str = "fn main[log](): print(7.bit_and(3))\n";

fn workspace() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "fix-lone-lock-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), BROKEN).unwrap();
    dir
}

fn command(dir: &Path) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).env_remove("LSC_FIX_LOG");
    command.env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"));
    command
}

#[test]
fn unchanged_lone_pass_has_no_source_metadata_and_reports_the_attempt() {
    for root_only in [false, true] {
        let dir = workspace();
        let clean = "fn main[log](): print(3)\n";
        std::fs::write(dir.join("app/main.lsc"), clean).unwrap();
        let mut cmd = command(&dir);
        cmd.arg("fix");
        if root_only {
            cmd.arg("--root-only");
        }
        let out = cmd.arg("app/main.lsc").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), clean);
        assert!(!dir.join(".lightscript").exists());
        assert!(!dir.join("app/.lightscript").exists());
        let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap();
        assert!(report.contains("\"attempted\":\"yes\""), "{report}");
    }
}

#[test]
fn waiting_lone_writer_discards_changed_source_context_and_log_destination() {
    // Each mutation happens only after the child confirms it waited on the
    // shared writer lock, not after an assumed amount of compiler startup.
    for mutation in ["source", "project", "declarations"] {
        let dir = workspace();
        std::fs::create_dir_all(dir.join("app/.lightscript")).unwrap();
        let holder = std::fs::File::create(dir.join("app/.lightscript/local-fix.lock")).unwrap();
        holder.lock().unwrap();
        let mut child = command(&dir)
            .args(["fix", "app/main.lsc"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut reached = false;
        while Instant::now() < deadline {
            let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap_or_default();
            if report.contains("\"shared_waited\":\"yes\"") {
                reached = true;
                break;
            }
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let clean = "fn main[log](): print(8)\n";
        if reached {
            match mutation {
                "source" => std::fs::write(dir.join("app/main.lsc"), clean).unwrap(),
                "project" => std::fs::write(dir.join("app/lightscript.pin"), "lsc test\n").unwrap(),
                "declarations" => {
                    std::fs::write(dir.join("app/deps.lsc"), "[Dep(name: \"missing\", path: \"absent\")]\n")
                        .unwrap()
                }
                _ => unreachable!(),
            }
        }
        drop(holder);
        let out = child.wait_with_output().unwrap();
        let diagnostic =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(reached, "{mutation}: child did not reach shared lock: {diagnostic}");
        match mutation {
            "source" => {
                assert!(out.status.success(), "{diagnostic}");
                assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), clean);
                assert!(!dir.join(".lightscript/fix.log").exists());
                assert!(!dir.join("app/.lightscript/fix.log").exists());
            }
            "project" => {
                assert!(out.status.success(), "{diagnostic}");
                assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
                assert!(dir.join("app/.lightscript/fix.log").exists(), "{diagnostic}");
                assert!(!dir.join(".lightscript/fix.log").exists());
            }
            "declarations" => {
                assert!(!out.status.success(), "{diagnostic}");
                assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
                assert!(!dir.join(".lightscript/fix.log").exists());
                assert!(!dir.join("app/.lightscript/fix.log").exists());
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn clean_folder_keeps_target_skip_notices_and_explicit_timings() {
    for timing in [false, true] {
        let dir = workspace();
        let clean = "fn main[log](): print(3)\n";
        std::fs::write(dir.join("app/main.lsc"), clean).unwrap();
        let target = "fn targetOnly(): null\n";
        std::fs::write(dir.join("app/extra.node.lsc"), target).unwrap();
        let mut cmd = command(&dir);
        cmd.env_remove("LSC_FIX_TIMINGS");
        if timing {
            cmd.env("LSC_FIX_TIMINGS", "on");
        }
        let out = cmd.args(["fix", "app/"]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        assert_eq!(
            err.matches("skipped `app/extra.node.lsc`: target-marked file; left unchanged").count(),
            1,
            "{err}"
        );
        if timing {
            assert_eq!(err.matches("lsc fix: timing: load:").count(), 1, "{err}");
            assert_eq!(err.matches("lsc fix: timing: root: pass: checks:").count(), 1, "{err}");
        }
        assert_eq!(std::fs::read_to_string(dir.join("app/extra.node.lsc")).unwrap(), target);
        assert!(!dir.join("app/.lightscript").exists(), "{err}");
        assert!(!dir.join(".lightscript").exists(), "{err}");
    }
}

/// The discarded lone candidate may already have buffered an imported target's skip;
/// its accepted folder retry must retain that notice without duplicating it.
#[test]
fn lone_folder_retry_keeps_target_skip_notice() {
    for timing in [false, true] {
        let dir = workspace();
        let main = "interface Inbox:\n  fn send[log](self, s: str)\n\nstruct Po impl Inbox:\n  n: int\n\n  fn send[log](self, s: str):\n    _ <= log.out(s)\n\nfn main[log]():\n  ready(Po(n: 1) as Inbox)\n";
        let ready = "import words\n\nfn ready(i: Inbox):\n  i.send(words.value())\n";
        let target = "pub fn value() -> str: \"hi\"\n";
        std::fs::write(dir.join("app/main.lsc"), main).unwrap();
        std::fs::write(dir.join("app/ready.lsc"), ready).unwrap();
        std::fs::create_dir_all(dir.join("app/words")).unwrap();
        std::fs::write(dir.join("app/words/value.native.lsc"), target).unwrap();
        let mut cmd = command(&dir);
        cmd.env_remove("LSC_FIX_TIMINGS");
        if timing {
            cmd.env("LSC_FIX_TIMINGS", "on");
        }
        cmd.env("LSC_FIX_LOG", "off");
        let out = cmd.args(["fix", "app/ready.lsc"]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
        assert!(said.contains("needs its folder; fixing `app/` instead"), "{said}");
        let notice = "lsc fix: skipped `app/words/value.native.lsc`: target-marked file; left unchanged";
        assert_eq!(said.matches(notice).count(), 1, "{said}");
        let skipped = said.find(notice).unwrap();
        let detail = said.find("app/ready.lsc: fixed").unwrap_or_else(|| panic!("{said}"));
        assert!(skipped < detail, "{said}");
        assert!(std::fs::read_to_string(dir.join("app/ready.lsc")).unwrap().contains("fn ready[log]"));
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
        assert_eq!(std::fs::read_to_string(dir.join("app/words/value.native.lsc")).unwrap(), target);
    }
}

#[test]
fn failing_lone_and_folder_leave_sources_and_lock_folders_alone() {
    for source in ["app/main.lsc", "app/"] {
        let dir = workspace();
        let broken = "fn main[log](): print(notDeclared())\n";
        std::fs::write(dir.join("app/main.lsc"), broken).unwrap();
        let out = command(&dir).args(["fix", source]).output().unwrap();
        assert!(!out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), broken);
        assert!(!dir.join("app/.lightscript").exists());
        assert!(!dir.join(".lightscript").exists());
    }
}

#[test]
fn writing_pass_reports_timings_once_without_planning_duplicates() {
    for source in ["app/main.lsc", "app/"] {
        let dir = workspace();
        let out = command(&dir).env("LSC_FIX_TIMINGS", "on").args(["fix", source]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{source}: {err}");
        assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
        let mut steps = std::collections::HashSet::new();
        for line in err.lines().filter_map(|line| line.strip_prefix("lsc fix: timing: ")) {
            let (step, _) = line.rsplit_once(": ").expect("a timing has a value");
            assert!(steps.insert(step), "{source}: duplicate timing {step}: {err}");
        }
        assert!(!steps.is_empty(), "{source}: {err}");
        if source.ends_with('/') {
            assert_eq!(err.matches("lsc fix: timing: load:").count(), 1, "{err}");
            assert_eq!(err.matches("lsc fix: timing: root: pass: checks:").count(), 1, "{err}");
        } else {
            assert_eq!(err.matches("lsc fix: timing: lone file: pass:").count(), 2, "{err}");
        }
    }
}

#[test]
fn own_only_folder_enters_ordinary_pipeline_once_with_or_without_timings() {
    for timing in [false, true] {
        let dir = workspace();
        let mut cmd = command(&dir);
        cmd.env_remove("LSC_FIX_TIMINGS");
        if timing {
            cmd.env("LSC_FIX_TIMINGS", "on");
        }
        let out = cmd.args(["fix", "--errors-only", "app/"]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        assert_ne!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), BROKEN);
        let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap();
        let compact = report.replace([' ', '\n'], "");
        assert!(compact.contains("\"ordinary_runs\":\"1\""), "{report}: {err}");
        assert!(compact.contains("\"attempted\":\"yes\""), "{report}: {err}");
        assert!(!dir.join("app/.lightscript/local-fix.lock").exists(), "{err}");
    }
}
