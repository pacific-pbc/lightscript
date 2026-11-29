//! Stage 2's thin path: `compiler/lsc2`, a
//! LightScript compiler for the M1 subset (`int`, `bool`, `print`, functions,
//! `if`, `while`), written in LightScript and built with this repository's
//! `lsc`. `lsc2 <file.lsc> -o <out>` writes a static x86_64 ELF executable
//! through `compiler/x86_64` and `compiler/elf`.
//!
//! 1. Everywhere: lsc2 compiles each program of `SUBSET`, and `SPELLINGS`,
//!    to an executable file, and refuses a program that its typed path
//!    cannot lower yet. For Linux and arm64 macOS that is the typed path's
//!    error: lsc2 takes no N5 path there, since every build for them is
//!    scheduled (`what_lsc2_cannot_lower_is_refused`).
//! 2. On x86_64 Linux: lsc2's build of tests/programs/hello.lsc, and the
//!    shipped `lsc`'s (lsc2 as lsc2 builds itself), end as the design asks with a closed pipe or a closed standard output; and lsc2's temporaries fill
//!    the red zone below rsp and go no lower.
//! 3. With `--target arm64-linux` (N11): everywhere, lsc2
//!    writes an arm64 ELF executable for each program.
//! 4. With `--target arm64-macos`: everywhere, lsc2 writes
//!    an arm64 Mach-O executable for each program, through compiler/macho,
//!    whose system calls are Darwin's. The programs run on the Mac mini,
//!    not here.
//!
//! Its comparisons of each program's run with the Rust `lsc`'s build, and
//! of the `pass` errors with `lsc check`'s, went with the Rust lsc's
//! sources.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

/// Every program in tests/programs that stays inside lsc2's subset, and seven
/// of this test's own: `edges.lsc` (the edges tests/programs does not reach),
/// `status.lsc` (`main` returns an exit status), `pass.lsc` (`pass` without
/// tests/programs/pass.lsc's list closure), `operands.lsc` (a binding that
/// a later operand of the same op assigns), `deep-temporaries.lsc`
/// (100,000 frames with temporaries, at the default stack),
/// `held-across-prints.lsc` (a temporary live across each print op) and
/// `nested-temporaries.lsc` (20 temporaries live at once). Each with the
/// status it exits with.
const SUBSET: [(&str, i32); 22] = [
    ("tests/programs/arithmetic.lsc", 0),
    ("tests/programs/bindings.lsc", 0),
    ("tests/programs/comments.lsc", 0),
    ("tests/programs/conditionals.lsc", 0),
    ("tests/programs/deep-recursion.lsc", 0),
    ("tests/programs/functions.lsc", 0),
    ("tests/programs/hello.lsc", 0),
    ("tests/programs/loop-locals.lsc", 0),
    ("tests/programs/method-syntax.lsc", 0),
    ("tests/programs/multiline-signature.lsc", 0),
    ("tests/programs/node-int-repr-if-value.lsc", 0),
    ("tests/programs/node-large-int-precision.lsc", 0),
    ("tests/programs/number-bases.lsc", 0),
    ("tests/programs/range-narrowing.lsc", 0),
    ("tests/programs/tab-before-comment.lsc", 0),
    ("tests/compiler_lsc2_n5/edges.lsc", 0),
    ("tests/compiler_lsc2_n5/status.lsc", 3),
    ("tests/compiler_lsc2_n5/pass.lsc", 0),
    ("tests/compiler_lsc2_n5/operands.lsc", 0),
    ("tests/compiler_lsc2_n5/deep-temporaries.lsc", 0),
    ("tests/compiler_lsc2_n5/held-across-prints.lsc", 0),
    ("tests/compiler_lsc2_n5/nested-temporaries.lsc", 0),
];

/// Spellings that `lsc fmt` rewrites, so that no committed program keeps
/// them: braced blocks, and the escapes `\u{...}` (with U+0000 and U+007F)
/// and `\$`. It exits with status 0.
const SPELLINGS: &str = r#"fn countTo(n: int in 0..100) -> int {
  let i = 0
  let skipped = 0
  while i < n {
    now i = i + 1
    if i % 2 == 0 { continue }
    now skipped = skipped.add(1, saturate)
  }
  skipped
}

fn main[log]() {
  print(countTo(9))
  print("\u{e9}\u{1F600}\u{0}\u{7f} é")
  print("dollar \$, line\nbreak, return\r, tab\t, \"quoted\", \\")
}
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-n5")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The programs `SUBSET` lists, and `SPELLINGS` written to a file: each
/// with its name and the status it exits with.
fn programs() -> Vec<(String, PathBuf, i32)> {
    let mut programs: Vec<(String, PathBuf, i32)> = SUBSET
        .iter()
        .map(|(program, status)| {
            let name = Path::new(program).file_stem().unwrap().to_str().unwrap().to_string();
            (name, root().join(program), *status)
        })
        .collect();
    let spellings = scratch("spellings").join("spellings.lsc");
    std::fs::write(&spellings, SPELLINGS).unwrap();
    programs.push(("spellings".to_string(), spellings, 0));
    programs
}

fn succeeded(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `lsc2 --dev source -o out`, run in the repository: a dev build, since
/// the programs print, which lsc2's own form, a prod build without
/// `--dev`, refuses, and N5's path after the checker stands aside
/// is a dev build's alone (compile.lsc, `compile`).
fn run_lsc2(source: &Path, out: &Path) -> Output {
    Command::new(lsc2()).current_dir(root()).arg("--dev").arg(source).arg("-o").arg(out).checked_output()
}

/// lsc2 compiles `source` to `out`.
fn lsc2_build(source: &Path, out: &Path) {
    succeeded(&format!("lsc2 {}", source.display()), &run_lsc2(source, out));
}

/// lsc2 writes, for each program of the subset, a file with the ELF magic
/// that its owner may run.
#[test]
fn lsc2_compiles_every_subset_program() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("compiled");
    for (name, source, _) in programs() {
        let out = directory.join(&name);
        lsc2_build(&source, &out);
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(bytes[..4], [0x7f, b'E', b'L', b'F'], "{name}: lsc2 did not write an ELF file");
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o700, 0o700, "{name}: lsc2 wrote mode {mode:o}");
    }
}

/// A program that lsc2's typed path cannot lower yet, here an `int128`
/// made a float, is outside what lsc2 compiles: lsc2 says so, writes
/// nothing and fails. For Linux the refusal is the typed path's: N5's
/// path has no scheduler, so lsc2 no longer takes it there
/// (compiler/lsc2/main.lsc, `compile`). The refusal names the file, line
/// and column of the node the lowering refused at, the second `.to`, in
/// lsc's `<file>:<line>:<col>: error:` shape (compiler/lsc2/lower.lsc,
/// `placedRefusal`). (Structs, lists, maps, with `Bytes` keys last,
/// and `math.sin` were refused here until lsc2's typed path lowered them.)
#[test]
fn what_lsc2_cannot_lower_is_refused() {
    let directory = scratch("refused");
    let programs = [(
        "int128-float",
        "fn main[log]():\n  print(0.to(int128, wrap).to(float64))\n",
        "2:27",
        "lsc2 has no `int128` to a float yet [lsc2 gap]",
    )];
    for (name, text, place, message) in programs {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let out = directory.join(name);
        let output = run_lsc2(&source, &out);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let expected = format!("CompileError: {}:{place}: error: {message}\n", source.display());
        assert!(!output.status.success(), "lsc2 accepted the {name} program:\n{stderr}");
        assert!(
            before_trace(&stderr).ends_with(&expected),
            "the {name} program: expected {expected:?}, got {stderr:?}"
        );
        assert!(!out.exists(), "lsc2 wrote {} for the {name} program", out.display());
    }
}

/// `stderr` up to the trace of the error that lsc2's `main` passes up, its
/// first `  at` line whose places are in lsc2's own source. The
/// rest must be trace lines only.
fn before_trace(stderr: &str) -> &str {
    let Some(at) = stderr.find("\n  at ") else { return stderr };
    let place = |line: &str| line.starts_with("  at ") && line.ends_with(')');
    let more = |line: &str| line.starts_with("  ... ") && line.ends_with(" more");
    let trace = &stderr[at + 1..];
    assert!(trace.lines().all(|line| place(line) || more(line)), "standard error after the trace: {stderr}");
    &stderr[..=at]
}

/// What needs an x86_64 Linux machine: running what lsc2 writes.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod on_x86_64_linux {
    use super::*;
    use std::process::Stdio;

    /// `lsc build --dev source -o out`, run in the repository, with lsc2 as
    /// lsc2 builds itself, the compiler that ships as `lsc` (`lsc2_stage_2`).
    fn lsc_build(source: &Path, out: &Path) {
        let output = Command::new(shared_lsc2::lsc2_stage_2())
            .current_dir(root())
            .args(["build", "--dev"])
            .arg(source)
            .arg("-o")
            .arg(out)
            .checked_output();
        succeeded(&format!("lsc build {}", source.display()), &output);
    }

    /// Into a pipe whose reader is gone, both builds of `hello.lsc`, lsc2's
    /// and the shipped `lsc`'s (`lsc_build`), exit 141 with nothing on
    /// stderr: lsc2's program ignores SIGPIPE, as every Rust lsc program
    /// did, so its `write` gets EPIPE rather than the signal killing it, and
    /// the failed write gives the status the design asks of every write of
    /// standard output (tests/stdio_status.rs).
    #[test]
    fn a_closed_pipe_ends_neither_program_with_sigpipe() {
        let directory = scratch("closed-pipe");
        let source = root().join("tests/programs/hello.lsc");
        let shipped = directory.join("hello.stage2");
        let ours = directory.join("hello.lsc2");
        lsc_build(&source, &shipped);
        lsc2_build(&source, &ours);
        for program in [&shipped, &ours] {
            let (reader, writer) = std::io::pipe().unwrap();
            drop(reader);
            let output = Command::new(program).stdin(Stdio::null()).stdout(writer).checked_output();
            assert_eq!(output.status.code(), Some(141), "{}: {:?}", program.display(), output.status);
            assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{}", program.display());
        }
    }

    /// With standard output closed (`prog >&-`), both builds of
    /// `hello.lsc`, lsc2's and the shipped `lsc`'s (`lsc_build`), exit 0
    /// with nothing on stderr: each start opens /dev/null onto a closed
    /// descriptor 0, 1 or 2 before `main`, so its `print` writes nowhere
    /// rather than failing with EBADF, which the design makes status 1.
    /// lsc2's `hello` is not scheduled, so its `main`'s exit status function
    /// fills them (compiler/lsc2/heap.lsc, `stdioStatusOps`), as `startOps`
    /// does for a scheduled program.
    #[test]
    fn a_closed_standard_output_is_filled_in_both_programs() {
        let directory = scratch("closed-stdout");
        let source = root().join("tests/programs/hello.lsc");
        let shipped = directory.join("hello.stage2");
        let ours = directory.join("hello.lsc2");
        lsc_build(&source, &shipped);
        lsc2_build(&source, &ours);
        for program in [&shipped, &ours] {
            let output = Command::new("/bin/sh")
                .args(["-c", "exec \"$0\" >&-"])
                .arg(program)
                .stdin(Stdio::null())
                .checked_output();
            assert_eq!(output.status.code(), Some(0), "{}: {:?}", program.display(), output.status);
            assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{}", program.display());
        }
    }

    /// The same two runs of lsc2's arm64 Linux build of `hello.lsc`,
    /// through QEMU where the kernel runs arm64 code (the arm64
    /// recorder): into a pipe whose reader is gone it exits 141, and with
    /// standard output closed 0, each with nothing on stderr. Where this
    /// machine cannot run arm64 code (ENOEXEC) the test is skipped, unless
    /// `LSC_ARM64_RUNS` is set, which makes that a failure, as on a build host
    /// (tests/compiler_lsc2_cancellation.rs, `built_arm64`).
    #[test]
    fn standard_output_failures_give_the_same_status_on_arm64() {
        let directory = scratch("stdout-arm64");
        let ours = directory.join("hello.arm64");
        super::lsc2_build_arm64(&root().join("tests/programs/hello.lsc"), &ours);
        if let Err(error) = Command::new(&ours).stdin(Stdio::null()).stdout(Stdio::null()).output() {
            let skip = error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none();
            assert!(skip, "arm64 run: {error}");
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            return;
        }
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = Command::new(&ours).stdin(Stdio::null()).stdout(writer).checked_output();
        assert_eq!(output.status.code(), Some(141), "a closed pipe: {:?}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "a closed pipe");
        let output = Command::new("/bin/sh")
            .args(["-c", "exec \"$0\" >&-"])
            .arg(&ours)
            .stdin(Stdio::null())
            .checked_output();
        assert_eq!(output.status.code(), Some(0), "`>&-`: {:?}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "`>&-`");
    }

    /// A second probe: `nested-temporaries.lsc` holds 20
    /// temporaries at once, and at most 16 of them, 128 bytes, live below
    /// rsp, in the red zone that System V keeps from signal handlers
    /// (`shapeOf` in compiler/codegen/target_x86_64.lsc). Built with
    /// `--regalloc off`, which keeps every value in its slot, the lowest is
    /// at rsp - 0x80: a larger cap goes below the red zone, and a smaller
    /// one stops short. With the register allocator, which never touches
    /// the slot of a value it keeps in a register, none is lower. Read with
    /// objdump, which CI has; elsewhere the test is skipped without it.
    #[test]
    fn temporaries_below_rsp_fill_the_red_zone_and_no_more() {
        let found = Command::new("objdump").arg("--version").output().is_ok_and(|o| o.status.success());
        assert!(found || std::env::var_os("CI").is_none(), "`objdump` is not on PATH, and `CI` is set");
        if !found {
            eprintln!("skipping the red zone check: `objdump` is not on PATH");
            return;
        }
        let source = root().join("tests/compiler_lsc2_n5/nested-temporaries.lsc");
        let directory = scratch("red-zone");
        // The lowest temporary below rsp in lsc2's build of `source` with
        // `flags`, and the disassembly it was read from.
        let lowest = |flags: &[&str], name: &str| {
            let ours = directory.join(name);
            let built = Command::new(lsc2())
                .current_dir(root())
                .arg("--dev")
                .args(flags)
                .arg(&source)
                .arg("-o")
                .arg(&ours)
                .checked_output();
            succeeded(&format!("lsc2 {} {}", flags.join(" "), source.display()), &built);
            let output = Command::new("objdump").args(["-d", "-M", "intel"]).arg(&ours).output().unwrap();
            succeeded("objdump", &output);
            let listing = String::from_utf8(output.stdout).unwrap();
            let lowest = listing
                .lines()
                .filter_map(|line| line.split("[rsp-0x").nth(1))
                .map(|rest| u64::from_str_radix(rest.split(']').next().unwrap(), 16).unwrap())
                .max();
            (lowest, listing)
        };
        let (in_slots, listing) = lowest(&["--regalloc", "off"], "nested-temporaries.off");
        assert_eq!(in_slots, Some(0x80), "the lowest temporary below rsp, with `--regalloc off`:\n{listing}");
        let (allocated, listing) = lowest(&[], "nested-temporaries");
        assert!(
            allocated.is_none_or(|offset| offset <= 0x80),
            "a temporary below the red zone, with the register allocator:\n{listing}"
        );
    }
}

/// `lsc2 --dev --target target source -o out`, run in the repository, a dev
/// build as `run_lsc2`'s is.
fn lsc2_build_for(target: &str, source: &Path, out: &Path) {
    let output = Command::new(lsc2())
        .current_dir(root())
        .args(["--dev", "--target", target])
        .arg(source)
        .arg("-o")
        .arg(out)
        .checked_output();
    succeeded(&format!("lsc2 --target {target} {}", source.display()), &output);
}

/// `lsc2 --dev --target arm64-linux source -o out`, run in the repository
/// (`lsc2_build_for` gives it `--dev`).
fn lsc2_build_arm64(source: &Path, out: &Path) {
    lsc2_build_for("arm64-linux", source, out);
}

/// With `--target arm64-linux`, lsc2 writes, for each program of the
/// subset, an arm64 ELF executable (`e_machine` 183) that its owner may run.
#[test]
fn lsc2_compiles_every_subset_program_for_arm64_linux() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("compiled-arm64");
    for (name, source, _) in programs() {
        let out = directory.join(&name);
        lsc2_build_arm64(&source, &out);
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(bytes[..4], [0x7f, b'E', b'L', b'F'], "{name}: lsc2 did not write an ELF file");
        assert_eq!(u16::from_le_bytes([bytes[18], bytes[19]]), 183, "{name}: not an arm64 ELF file");
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o700, 0o700, "{name}: lsc2 wrote mode {mode:o}");
    }
}

/// With `--target arm64-macos`, lsc2 writes, for each program
/// of the subset, an arm64 macOS executable that its owner may run: a 64-bit
/// Mach-O, arm64, `MH_EXECUTE`, whose `LC_MAIN` enters at `__text`'s first
/// byte, `_start`. Each system call in the text is Darwin's: `svc #0x80`,
/// just after the `movz` that puts its number in x16 where lsc2's own code
/// makes it, or after the loads of runtime/darwin.lsc's `asm` block, and
/// none is Linux's `svc #0`. compiler/macho's test checks the layout and the signature that
/// `macho.executable` writes. Nothing here runs the programs: they run on
/// the Mac mini (lsc-apple's half of that work).
#[test]
fn lsc2_compiles_every_subset_program_for_arm64_macos() {
    use std::os::unix::fs::PermissionsExt;
    const SVC_0: u32 = 0xd400_0001;
    const SVC_0X80: u32 = 0xd400_1001;
    let directory = scratch("compiled-macos");
    for (name, source, _) in programs() {
        let out = directory.join(&name);
        lsc2_build_for("arm64-macos", &source, &out);
        let bytes = std::fs::read(&out).unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let quad = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        assert_eq!(word(0), 0xfeed_facf, "{name}: not a 64-bit Mach-O file");
        assert_eq!(word(4), 0x0100_000c, "{name}: not arm64");
        assert_eq!(word(12), 2, "{name}: not MH_EXECUTE");
        // LC_MAIN's entry, and the offset and size of __TEXT's first
        // section, __text: a segment_command_64 is 72 bytes, and its
        // section_64 has the size at 40 and the offset at 48.
        let mut entry = None;
        let mut text = None;
        let mut at = 32;
        for _ in 0..word(16) {
            if word(at) == 0x8000_0028 {
                entry = Some(quad(at + 8) as usize);
            }
            if word(at) == 0x19 && &bytes[at + 8..at + 15] == b"__TEXT\0" {
                let section = at + 72;
                assert_eq!(&bytes[section..section + 7], b"__text\0", "{name}: __TEXT's first section");
                text = Some((word(section + 48) as usize, quad(section + 40) as usize));
            }
            at += word(at + 4) as usize;
        }
        let (offset, size) = text.unwrap_or_else(|| panic!("{name}: no __TEXT segment"));
        assert_eq!(entry, Some(offset), "{name}: LC_MAIN does not enter at __text");
        let words: Vec<u32> = (offset..offset + size).step_by(4).map(word).collect();
        assert!(!words.contains(&SVC_0), "{name}: a Linux system call, `svc #0`");
        let calls =
            words.iter().enumerate().filter(|(_, w)| **w == SVC_0X80).map(|(i, _)| i).collect::<Vec<_>>();
        // lsc2's own system calls (compiler/codegen/target_arm64.lsc,
        // `emitSvc`) set x16 with the `movz` just before the `svc`, then
        // negate x0 where the carry is set: a `b.lo` past `neg x0, x0`. A
        // runtime unit's `asm` block (runtime/darwin.lsc's `systemCallN`,
        // which a program with `main` links for runtime/stdio-status.lsc's
        // exit status) reads the carry with `cset xN, hs` instead, and
        // loads x16 among its other uses, up to 8 of them, each of which
        // may take an address first: there, a `movz` or an `ldr` into x16
        // within 24 words before it will do, or, with the register
        // allocator, a `mov x16, xN` from the register its number is in.
        let movz_x16 = |w: u32| w & 0xffe0_001f == 0xd280_0010;
        let ldr_x16 = |w: u32| w & 0xffc0_001f == 0xf940_0010;
        let mov_x16 = |w: u32| w & 0xffe0_ffff == 0xaa00_03f0;
        let b_lo = |w: u32| w & 0xff00_001f == 0x5400_0003;
        let neg_x0 = 0xcb00_03e0;
        let cset_hs = |w: u32| w & 0xffff_ffe0 == 0x9a9f_37e0;
        let after = |i: usize, k: usize| words.get(i + k).copied().unwrap_or(0);
        // `_start`'s arm64 platform call, `thread_set_tsd_base` (x16
        // 0x80000000 by `movz x16, #0x8000, lsl #16`, after `movz x3, #2`),
        // which points TPIDRRO_EL0 at the main thread's block: every
        // program has thread-locals now that every Mac program is
        // scheduled (compiler/lsc2/units.lsc, `schedulesEveryProgram`).
        let platform = |i: usize| i > 1 && words[i - 1] == 0xd2b0_0010 && words[i - 2] == 0xd280_0043;
        // A Mach trap of runtime/darwin.lsc's (`machTrapN`), which the
        // scheduler's threads and clocks call: its number in x16 just
        // before the `svc`, by `movn x16, #n` (a negative number) or loaded
        // as a BSD call's is, and no carry read after it.
        let movn_x16 = |w: u32| w & 0xffe0_001f == 0x9280_0010;
        let trap =
            |i: usize| i > 0 && (movn_x16(words[i - 1]) || ldr_x16(words[i - 1]) || mov_x16(words[i - 1]));
        let mut own = 0;
        for i in calls {
            if platform(i) || (trap(i) && !cset_hs(after(i, 1))) {
                continue;
            }
            if b_lo(after(i, 1)) && after(i, 2) == neg_x0 {
                own += 1;
                assert!(
                    i > 0 && movz_x16(words[i - 1]),
                    "{name}: no `movz x16` just before lsc2's `svc` at word {i}"
                );
            } else {
                assert!(
                    cset_hs(after(i, 1)),
                    "{name}: the `svc` at word {i} is neither lsc2's nor runtime/darwin.lsc's"
                );
                assert!(
                    (1..=24)
                        .filter(|back| *back <= i)
                        .map(|back| words[i - back])
                        .any(|w| movz_x16(w) || ldr_x16(w) || mov_x16(w)),
                    "{name}: no `movz x16`, `ldr x16` or `mov x16` before runtime/darwin.lsc's `svc` at word {i}"
                );
            }
        }
        // `_start`'s sigaction and exit, and writeAll's write and poll.
        assert!(own >= 4, "{name}: {own} of lsc2's own system calls");
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o700, 0o700, "{name}: lsc2 wrote mode {mode:o}");
    }
}
