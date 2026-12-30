//! Shared helpers for the `lsc fix --waits --check` and
//! `lsc fix --inline-contracts --check` CI guards.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::shared_lsc::cpu_limit::CheckedOutput;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
pub fn target_tmpdir() -> PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// Which explicit-contract codemod a guard holds the tree to. Both guards
/// walk the same targets and stage them the same way; the staging builds
/// `--waits` arguments and `Contract::args` turns them into this mode's own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Contract {
    Waits,
    InlineContracts,
}

impl Contract {
    pub fn flag(self) -> &'static str {
        match self {
            Contract::Waits => "--waits",
            Contract::InlineContracts => "--inline-contracts",
        }
    }

    /// A folder-name part for this mode's scratch files: the `waits` and
    /// `inline-contracts` guards of one binary run side by side in one process
    /// and must not stage into the same folder.
    pub fn tag(self) -> &'static str {
        match self {
            Contract::Waits => "waits",
            Contract::InlineContracts => "inline-contracts",
        }
    }

    /// What the codemod would add, for the guards' failure messages.
    pub fn what(self) -> &'static str {
        match self {
            Contract::Waits => "unannotated waiting declarations",
            Contract::InlineContracts => "exported block or generator functions without `@inline`",
        }
    }

    /// `lsc fix` arguments for this mode from the `--waits` ones the staging
    /// builds. `--inline-contracts` takes no `--tests` (it checks the folder or
    /// file given, `compiler/lsc/fix_inline_contracts.lsc`).
    pub fn args(self, args: Vec<String>) -> Vec<String> {
        match self {
            Contract::Waits => args,
            Contract::InlineContracts => args
                .into_iter()
                .filter(|a| a != "--tests")
                .map(|a| if a == Contract::Waits.flag() { self.flag().to_string() } else { a })
                .collect(),
        }
    }

    pub fn checks(self, checks: Vec<(String, PathBuf, Vec<String>)>) -> Vec<(String, PathBuf, Vec<String>)> {
        checks.into_iter().map(|(label, cwd, args)| (label, cwd, self.args(args))).collect()
    }
}

pub fn run_fix_waits_check(
    lsc: &Path,
    contract: Contract,
    cwd: &Path,
    args: &[String],
    cpu_workers: Option<&str>,
) -> Result<(), String> {
    let mut cmd = Command::new(lsc);
    cmd.current_dir(cwd)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off");
    if let Some(workers) = cpu_workers {
        cmd.env("LSC_CPU_WORKERS", workers);
    }
    let out = cmd.checked_output();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    // `--inline-contracts` reads no `*.test.lsc` file (it takes no `--tests`), so
    // a folder that holds only colocated test files has nothing to check: the
    // codemod says so and exits 1. That folder is vacuously annotated.
    let only_tests = contract == Contract::InlineContracts
        && text.contains("has no .lsc files")
        && !text.contains("would gain");
    let clean = text.contains(&format!("lsc fix {}: 0 would be annotated", contract.flag()));
    if (out.status.success() && clean) || only_tests { Ok(()) } else { Err(text) }
}

pub fn run_parallel_waits_checks(
    lsc: &Path,
    contract: Contract,
    guard_name: &str,
    checks: &[(String, PathBuf, Vec<String>)],
) -> Vec<(String, String)> {
    let guard_start = std::time::Instant::now();
    let next = AtomicUsize::new(0);
    let failures: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let idx = next.fetch_add(1, Ordering::Relaxed);
                    let Some((target, cwd, args)) = checks.get(idx) else {
                        break;
                    };
                    if let Err(text) = run_fix_waits_check(lsc, contract, cwd, args, Some("2")) {
                        failures.lock().unwrap().push((target.clone(), text));
                    }
                }
            });
        }
    });
    eprintln!(
        "{guard_name} ({}): checked {} targets in {:.2}s (post-shipped)",
        contract.tag(),
        checks.len(),
        guard_start.elapsed().as_secs_f64()
    );
    let mut failed = failures.into_inner().unwrap();
    failed.sort_by(|a, b| a.0.cmp(&b.0));
    failed
}

pub fn lock_scratch_pkg(lsc: &Path, dir: &Path) {
    let out = Command::new(lsc)
        .current_dir(dir)
        .args(["pkg", "lock", "."])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_CPU_WORKERS", "2")
        .checked_output();
    assert!(
        out.status.success(),
        "`lsc pkg lock .` failed in {}:\nstdout:\n{}\nstderr:\n{}",
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

pub fn collect_lsc_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_lsc_files_recursive(&path, out);
        } else if path.is_file() && name.ends_with(".lsc") && name != "package.lsc" {
            out.push(path);
        }
    }
}

pub fn collect_package_dirs(dir: &Path, base: &Path, out: &mut BTreeSet<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    if dir.join("package.lsc").is_file() {
        let rel = dir.strip_prefix(base).unwrap().to_str().unwrap().to_string();
        out.insert(rel);
    }
    for path in entries {
        if path.is_dir() && !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')) {
            collect_package_dirs(&path, base, out);
        }
    }
}
