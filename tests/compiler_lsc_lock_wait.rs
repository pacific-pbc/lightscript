//! `lsc_lock`'s wait (runtime/heap.lsc, `spinLock` and `lockWait`):
//! - its uncontended path stays the one exchange it was, with no frame
//!   before the exchange's test, and only a contended waiter calls
//!   `heap.lockWait`;
//! - LSC_LOCK_SPIN=pure, the kill switch, takes effect at the start and no
//!   other value does: gdb reads its word at `main`, at the address
//!   `lsc.lock_spin_pure` stores to;
//! - tests/programs/lock-contended.lsc, 32 callers on one service, prints
//!   the same with the nap and with the kill switch.
//!
//! The test needs gdb and objdump; where either is missing it says so and
//! checks nothing, except on a CI runner (`CI` or `LSC_CI_HOME` set and non-empty), where a missing tool
//! fails the test instead.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use shared_lsc::cpu_limit::{CheckedOutput, CheckedStatus};
use shared_lsc::lsc_stage_2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// `objdump --no-show-raw-insn <what> <exe>`: the one run of objdump in this
/// file, which BARE_RUNS_ALLOWED (tests/cpu_limit_faults.rs) names; objdump
/// is not lsc, lsc2 or a program they built.
fn objdump(what: &str, exe: &Path) -> std::process::Output {
    Command::new("objdump").arg("--no-show-raw-insn").arg(what).arg(exe).output().expect("objdump runs")
}

/// objdump's disassembly of symbol `name` in `exe`, one instruction a line.
fn function(exe: &Path, name: &str) -> Vec<String> {
    let out = objdump(&format!("--disassemble={name}"), exe);
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.starts_with("  ") && line.contains(":\t"))
        .map(|line| line.split(":\t").nth(1).unwrap_or("").trim().to_string())
        .collect()
}

/// The address of `lsc_lock`'s kill-switch word: `lsc.lock_spin_pure`
/// stores 1 there, through the rip-relative `lea` objdump annotates.
fn switch_word(exe: &Path) -> String {
    let out = objdump("--disassemble=lsc.lock_spin_pure", exe);
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find(|line| line.contains("lea") && line.contains("(%rip)"))
        .and_then(|line| line.split('#').nth(1))
        .and_then(|rest| rest.split_whitespace().next())
        .map(|hex| format!("0x{hex}"))
        .unwrap_or_else(|| panic!("no rip-relative lea in lsc.lock_spin_pure:\n{text}"))
}

/// The kill-switch word at `main`, with LSC_LOCK_SPIN set to `value`
/// (unset when None): "1" when the switch took effect, else "0".
fn word_at_main(exe: &Path, word: &str, value: Option<&str>) -> String {
    let mut gdb = Command::new("gdb");
    gdb.args(["-batch", "-nx", "-ex", "break main", "-ex", "run", "-ex"])
        .arg(format!("x/wd {word}"))
        .arg(exe)
        .stdin(Stdio::null())
        .env_remove("LSC_LOCK_SPIN");
    if let Some(v) = value {
        gdb.env("LSC_LOCK_SPIN", v);
    }
    let out = gdb.output().expect("gdb runs");
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find(|line| line.starts_with(word))
        .and_then(|line| line.split_whitespace().last())
        .map(|value| value.to_string())
        .unwrap_or_else(|| {
            panic!("gdb read no word at {word}:\n{text}\n{}", String::from_utf8_lossy(&out.stderr))
        })
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn lsc_lock_naps_only_when_contended_and_the_kill_switch_keeps_the_spin() {
    let missing: Vec<&str> = ["gdb", "objdump"].into_iter().filter(|tool| !have(tool)).collect();
    if !missing.is_empty() {
        assert!(
            !ci::on_ci(),
            "compiler_lsc_lock_wait: {} missing on a CI runner, which must have them",
            missing.join(", ")
        );
        eprintln!("compiler_lsc_lock_wait: {} missing; nothing checked", missing.join(", "));
        return;
    }
    let dir = std::env::temp_dir().join(format!("lsc-lock-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let exe = dir.join("lock-contended");
    let source = root().join("tests/programs/lock-contended.lsc");
    let status = Command::new(lsc_stage_2())
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_FRONT_DOOR", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .args(["--dev", "--symbols"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .checked_status();
    assert!(status.success(), "lsc built {}", source.display());

    // The uncontended path: no frame and no call before the exchange's
    // test; the call of `heap.lockWait` only after it.
    let ops = function(&exe, "lsc_lock");
    let xchg = ops.iter().position(|op| op.starts_with("xchg")).expect("lsc_lock exchanges the word");
    let branch = ops.iter().position(|op| op.starts_with('j')).expect("lsc_lock tests the exchange");
    assert!(xchg < branch, "the exchange comes before the first branch: {ops:?}");
    assert!(
        ops[..branch].iter().all(|op| !op.starts_with("push") && !op.starts_with("call")),
        "no frame or call before the exchange's test: {ops:?}"
    );
    assert!(
        ops.iter().any(|op| op.starts_with("call") && op.contains("heap.lockWait")),
        "a contended waiter calls heap.lockWait: {ops:?}"
    );

    // The kill switch: only `pure` keeps the spin. `lockWait` reads this
    // word (runtime/heap.lsc, `lockPure`).
    let word = switch_word(&exe);
    assert_eq!(word_at_main(&exe, &word, None), "0", "unset, a waiter naps");
    assert_eq!(word_at_main(&exe, &word, Some("pure")), "1", "LSC_LOCK_SPIN=pure keeps the spin");
    assert_eq!(word_at_main(&exe, &word, Some("spin")), "0", "another value keeps the nap");
    assert_eq!(word_at_main(&exe, &word, Some("pure2")), "0", "a longer value keeps the nap");

    // 32 callers on one service count every call, nap or spin.
    for value in [None, Some("pure")] {
        let mut run = Command::new(&exe);
        run.env("LSC_CPU_WORKERS", "8").env_remove("LSC_LOCK_SPIN").stdin(Stdio::null());
        if let Some(v) = value {
            run.env("LSC_LOCK_SPIN", v);
        }
        let out = run.checked_output();
        assert!(out.status.success(), "lock-contended ran (LSC_LOCK_SPIN={value:?})");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "64000\n32\n", "LSC_LOCK_SPIN={value:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
