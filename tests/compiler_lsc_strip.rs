//! An lsc2-built Linux program runs after `strip` and after `objcopy
//! --strip-debug`, as the release tool strips each release binary.
//! strip and objcopy rebuild each segment from the sections in it,
//! and count only SHF_TLS sections in PT_TLS, so compiler/elf writes
//! `.tdata` where PT_TLS is. Without it they left PT_TLS empty, and the
//! stripped program faulted (exit 139).
//!
//! No two of its sections share a name, and Valgrind reads the symbols of
//! a `--symbols` build: a second `.data` after `.tdata` made Valgrind 3.22
//! drop the whole symbol table ("Can't make sense of .data section
//! mapping"), so every profile named each function `0x...`.
#![cfg(target_os = "linux")]

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

/// A program with thread-local storage: its runtime's task state is
/// thread-local, so lsc gives it a PT_TLS. It prints 30.
const PROGRAM: &str = "\
fn main[log, task]():
  xs: List<int in 0..10> = [1, 2, 3, 4]
  squares = xs.parallelMap(x => x * x)
  let total = 0
  for s in squares:
    now total = total.add(s, saturate)
  log(total)
";

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-strip")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn succeeded(what: &str, output: &Output) -> String {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    );
    text(&output.stdout)
}

/// The little-endian field of `bytes` bytes at `at`.
fn word(elf: &[u8], at: usize, bytes: usize) -> usize {
    elf[at..at + bytes].iter().rev().fold(0usize, |value, byte| value << 8 | usize::from(*byte))
}

/// PT_TLS's file offset and size, from the program headers.
fn tls_segment(exe: &Path) -> Option<(usize, usize)> {
    let elf = std::fs::read(exe).unwrap();
    let (offset, size, count) = (word(&elf, 32, 8), word(&elf, 54, 2), word(&elf, 56, 2));
    (0..count)
        .map(|i| offset + i * size)
        .find(|&at| word(&elf, at, 4) == 7)
        .map(|at| (word(&elf, at + 8, 8), word(&elf, at + 32, 8)))
}

/// Each section's name, flags, file offset and size, from the section
/// headers.
fn sections(exe: &Path) -> Vec<(String, usize, usize, usize)> {
    let elf = std::fs::read(exe).unwrap();
    let (offset, count, names) = (word(&elf, 40, 8), word(&elf, 60, 2), word(&elf, 62, 2));
    let header = |i: usize| offset + i * 64;
    let table = word(&elf, header(names) + 24, 8);
    (0..count)
        .map(|i| {
            let at = header(i);
            let name = table + word(&elf, at, 4);
            let end = elf[name..].iter().position(|&byte| byte == 0).unwrap() + name;
            let name = text(&elf[name..end]);
            (name, word(&elf, at + 8, 8), word(&elf, at + 24, 8), word(&elf, at + 32, 8))
        })
        .collect()
}

/// Asserts that no two sections in `listed` but the null one share a
/// name. Valgrind 3.22 reads a second `.data` as a mapping it can't make
/// sense of, and then drops the whole symbol table.
fn assert_unique_names(listed: &[(String, usize, usize, usize)]) {
    let mut seen = std::collections::HashSet::new();
    for (name, ..) in listed.iter().skip(1) {
        assert!(seen.insert(name.as_str()), "two sections are named {name:?}: {listed:?}");
    }
}

/// Whether a host without Valgrind fails the Valgrind half of
/// `a_symbols_build_has_unique_section_names_that_valgrind_reads` instead
/// of skipping it: with `LSC_REQUIRE_VALGRIND=1`, or on CI (`CI` or
/// `LSC_CI_HOME` set), as tests/compiler_lsc_secrets.rs's ctgrind check
/// decides. Every CI runner and build host has Valgrind 3.22.
fn valgrind_required() -> bool {
    std::env::var_os("LSC_REQUIRE_VALGRIND").is_some_and(|v| v == "1")
        || std::env::var_os("CI").is_some()
        || std::env::var_os("LSC_CI_HOME").is_some()
}

/// Whether `tool` runs here. The test skips each tool the host lacks, and
/// fails on a host with none of them: every Linux build host has binutils.
fn found(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok_and(|output| output.status.success())
}

#[test]
fn a_program_with_thread_locals_runs_after_strip_and_objcopy() {
    let directory = scratch("tls");
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let exe = directory.join("main");
    let built = Command::new(lsc()).arg("build").arg(&source).arg("-o").arg(&exe).checked_output();
    succeeded("lsc build", &built);
    assert_eq!(succeeded("the program", &Command::new(&exe).checked_output()), "30\n");

    // `.tdata` is PT_TLS's image: SHF_WRITE | SHF_ALLOC | SHF_TLS, at its
    // offset and of its size, between the data before it (`.data`) and
    // after it (`.data1`).
    let (tls_offset, tls_size) = tls_segment(&exe).expect("a PT_TLS");
    assert!(tls_size > 0, "PT_TLS is empty");
    let listed = sections(&exe);
    let tdata =
        listed.iter().find(|(name, ..)| name == ".tdata").unwrap_or_else(|| panic!("no .tdata: {listed:?}"));
    assert_eq!((tdata.1, tdata.2, tdata.3), (0x403, tls_offset, tls_size), "{listed:?}");
    let names: Vec<&str> = listed.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(names.first(), Some(&""), "{listed:?}");
    assert_eq!(names.last(), Some(&".shstrtab"), "{listed:?}");
    assert_unique_names(&listed);

    // GNU strip, as lsc-release strips on Linux; GNU objcopy; and LLVM's
    // objcopy, which rust-objcopy is, where the host has it.
    let mut ran = 0;
    for (tool, flag) in
        [("strip", "--strip-all"), ("objcopy", "--strip-debug"), ("llvm-objcopy", "--strip-all")]
    {
        if !found(tool) {
            continue;
        }
        let stripped = directory.join(format!("main-{tool}"));
        let mut command = Command::new(tool);
        command.arg(flag);
        if tool == "strip" {
            command.arg("-o").arg(&stripped).arg(&exe);
        } else {
            command.arg(&exe).arg(&stripped);
        }
        succeeded(tool, &command.output().unwrap());
        assert_eq!(tls_segment(&stripped).map(|(_, size)| size), Some(tls_size), "{tool} kept PT_TLS");
        let output = Command::new(&stripped).checked_output();
        assert_eq!(succeeded(&format!("the program after {tool}"), &output), "30\n");
        ran += 1;
    }
    assert!(ran > 0, "none of strip, objcopy and llvm-objcopy is on this host");
}

/// A `--symbols` build of the same program: its section names, `.symtab`
/// and `.strtab` among them, are unique, the data after `.tdata` is
/// `.data1` (SHF_WRITE | SHF_ALLOC), and Valgrind reads its symbols, so
/// callgrind's profile names each function it met by its symbol
/// (compiler/codegen/ops.lsc, `textSymbols`). With a second `.data` there,
/// Valgrind said "Can't make sense of .data section mapping" and named
/// every function `0x...`. The Valgrind half runs on x86_64 Linux, where
/// our hosts have Valgrind (about a second here); a host without it skips
/// that half with a line that says so, and CI fails instead
/// (`valgrind_required`).
#[test]
fn a_symbols_build_has_unique_section_names_that_valgrind_reads() {
    let directory = scratch("symbols");
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let exe = directory.join("main");
    let built =
        Command::new(lsc()).arg("build").arg("--symbols").arg(&source).arg("-o").arg(&exe).checked_output();
    succeeded("lsc build --symbols", &built);
    let listed = sections(&exe);
    assert_unique_names(&listed);
    let names: Vec<&str> = listed.iter().map(|(name, ..)| name.as_str()).collect();
    for wanted in [".text", ".tdata", ".symtab", ".strtab", ".shstrtab"] {
        assert!(names.contains(&wanted), "no {wanted}: {listed:?}");
    }
    // After `.tdata`: the data after the TLS image, then `.symtab`. PROGRAM
    // has such data (its runtime's statics follow the TLS image), so
    // `.data1` must be there; this check fails if it is not, rather than
    // skipping the name it exists to pin.
    let tdata = names.iter().position(|name| *name == ".tdata").unwrap();
    let (after, flags, ..) = &listed[tdata + 1];
    assert_eq!(
        (after.as_str(), *flags),
        (".data1", 3),
        "PROGRAM has data after its TLS image, so the section after .tdata is .data1: {listed:?}"
    );

    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        eprintln!("the Valgrind half: skipped, it runs on x86_64 Linux only");
        return;
    }
    if !found("valgrind") {
        assert!(
            !valgrind_required(),
            "Valgrind is not installed (apt-get install valgrind). LSC_REQUIRE_VALGRIND=1, CI or \
             LSC_CI_HOME is set, so this fails instead of skipping"
        );
        eprintln!(
            "the Valgrind half: skipped, valgrind is not installed (LSC_REQUIRE_VALGRIND=1 fails instead)"
        );
        return;
    }
    let profile = directory.join("callgrind.out");
    let output = Command::new("valgrind")
        .arg("-v")
        .arg("--tool=callgrind")
        .arg(format!("--callgrind-out-file={}", profile.display()))
        .arg(&exe)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("cannot run valgrind: {e}"));
    let stderr = text(&output.stderr);
    assert_eq!(succeeded("the program under callgrind", &output), "30\n");
    assert!(
        !stderr.contains("Serious error when reading debug info"),
        "Valgrind could not read the symbols:\n{stderr}"
    );
    // Each function callgrind met, by its first `fn=(<id>) <name>` line: a
    // symbol's name, never an address.
    let profile = std::fs::read_to_string(&profile).unwrap();
    let functions: Vec<&str> =
        profile.lines().filter(|line| line.starts_with("fn=(") && line.contains(") ")).collect();
    let unnamed: Vec<&&str> = functions.iter().filter(|line| line.contains(") 0x")).collect();
    assert!(!functions.is_empty(), "callgrind's profile names no function");
    assert!(
        unnamed.is_empty(),
        "callgrind named {} of {} functions by address: {:?}",
        unnamed.len(),
        functions.len(),
        &unnamed[..unnamed.len().min(12)]
    );
}

/// A `--symbols` build names the functions lsc makes: heap.lsc's helpers
/// as `lsc.own.<helper>` and each made function as `lsc.own.<kind>.<type>`
/// (compiler/lsc/lower.lsc, `madeNames`), where every one was
/// `lsc2.<index>` (lsc2 then), so a profile of `lsc check` showed its decrement, free
/// and drops as `lsc.13549`, `lsc.13552` and `lsc.13568`. A few
/// functions made after them (`main`'s wrapper and its kin) keep their
/// numbers. Every name is one function's.
#[test]
fn a_symbols_build_names_the_functions_lsc_makes() {
    let directory = scratch("made-names");
    let source = directory.join("main.lsc");
    std::fs::write(&source, PROGRAM).unwrap();
    let exe = directory.join("main");
    let built =
        Command::new(lsc()).arg("build").arg("--symbols").arg(&source).arg("-o").arg(&exe).checked_output();
    succeeded("lsc build --symbols", &built);
    let elf = std::fs::read(&exe).unwrap();
    let listed = sections(&exe);
    let (_, _, at, size) = listed.iter().find(|(name, ..)| name == ".strtab").expect("no .strtab");
    let names: Vec<String> = elf[*at..at + size]
        .split(|&byte| byte == 0)
        .map(text)
        .filter(|name| name.starts_with("lsc.own."))
        .collect();
    for wanted in ["lsc.own.alloc", "lsc.own.release", "lsc.own.releaseLast", "lsc.own.dropBlocks"] {
        assert!(names.iter().any(|name| name == wanted), "no {wanted} among {names:?}");
    }
    let made: Vec<&String> = names.iter().filter(|name| name[8..].contains('.')).collect();
    assert!(!made.is_empty(), "no made function named lsc.own.<kind>.<type> among {names:?}");
    let numbered: Vec<&String> =
        names.iter().filter(|name| name[8..].chars().all(|c| c.is_ascii_digit())).collect();
    assert!(numbered.len() <= 8, "{} functions still numbered: {numbered:?}", numbered.len());
    let mut seen = std::collections::HashSet::new();
    for name in &names {
        assert!(seen.insert(name.as_str()), "two functions are named {name:?}");
    }
}
