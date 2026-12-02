//! lsc's code generator below the syntax tree (`compiler/codegen`): programs written directly as ops, with no front end, in
//! `compiler/codegen/tests`. They reach what lsc's N5 programs do not:
//! arguments past the registers, saturating and checked arithmetic at the
//! limits, unsigned division by constants (which x86_64 multiplies by),
//! `Select`, an op that reads the value it writes, values that are not
//! live across a call, an odd count of words in a frame that makes a call, the
//! bitwise, shift and unsigned ops, the memory ops that the runtime units
//! need (docs/runtime-in-lightscript.md, section 2), Linux system calls,
//! as `Syscall` ops and as the `Asm` ops of a runtime unit's `asm` blocks,
//! thread-local items, as `ThreadAddr` ops, the checked entries' tests of
//! the stack, as `StackCheck` ops, and the `asm` lines of the runtime's
//! task switch and thread start, with their numeric
//! local labels; and the inlining of small leaf functions
//! (compiler/codegen/inline.lsc), each program with its leaves inlined and
//! as it is (`-off`).
//!
//! 1. Everywhere: the package builds, writes each program's x86_64 Linux
//!    and arm64 Linux executables, each with lsc's register allocator and
//!    without it, and prints each target's refusal of each op that has
//!    an op name no target has code for, and what inlining made of each of
//!    its programs. Only the programs with thread-locals have a PT_PHDR and
//!    a PT_TLS. The allocator's live ranges, registers and parallel moves
//!    of hand-written ops are as this file states, each op's code writes
//!    only what its target declares, and each arm64 function, for Linux
//!    and macOS, saves what it changes of x19 to x28 and restores it before
//!    each return.
//! 2. On x86_64 Linux: each x86_64 executable, with the allocator and
//!    without it, prints what this file states, each random program prints
//!    the same with the allocator as without it, and every frame keeps rsp
//!    16-byte aligned.
//! 3. On Linux where arm64 code runs, natively or through QEMU: each arm64
//!    executable, with the allocator and without it, prints what this file
//!    states, and each arm64 random program prints the same with the
//!    allocator as without it, and as its seed's x86_64 program.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

mod cpu_limit;

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-codegen")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn succeeded(what: &str, output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// The heap the test package is built with. It writes `budget-words` and
/// `budget-nodes` in it, functions whose allocation would take gigabytes
/// without the allocator's budgets, so a build that lost them stops here
/// (`functions_past_the_allocator_budgets_stay_in_their_slots`). With
/// them, the package peaks at about 150 MB.
const MEMORY: &str = "256_mib";

/// The directory the test package wrote its executables into, and what it
/// printed: built and run once for every test.
fn written() -> &'static (PathBuf, String) {
    static WRITTEN: OnceLock<(PathBuf, String)> = OnceLock::new();
    WRITTEN.get_or_init(|| {
        let directory = scratch("programs");
        let tests = directory.join("codegen-tests");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "compiler/codegen/tests", "--memory", MEMORY, "-o"])
            .arg(&tests)
            .output()
            .unwrap();
        succeeded("lsc build compiler/codegen/tests", output);
        let printed =
            succeeded("compiler/codegen/tests", Command::new(&tests).arg(&directory).output().unwrap());
        (directory, String::from_utf8(printed).unwrap())
    })
}

/// Each target refuses each op whose op name no target has code for, by
/// name.
#[test]
fn ops_with_unknown_names_are_refused() {
    assert_eq!(
        written().1.lines().filter(|line| !line.starts_with("inline ")).collect::<Vec<_>>(),
        [
            "x86_64 arithmetic: lsc has no `**` arithmetic op",
            "arm64 arithmetic: lsc has no `**` arithmetic op",
            "x86_64 comparison: lsc has no `<>` comparison op",
            "arm64 comparison: lsc has no `<>` comparison op",
            "x86_64 checked: lsc has no `div` checked op",
            "arm64 checked: lsc has no `div` checked op",
            "x86_64 unary: lsc has no `~` unary op",
            "arm64 unary: lsc has no `~` unary op",
            "x86_64 load: lsc has no 3-byte load",
            "arm64 load: lsc has no 3-byte load",
            "x86_64 store: lsc has no 16-byte store",
            "arm64 store: lsc has no 16-byte store",
            "x86_64 atomic load: lsc has no 3-byte atomic load",
            "arm64 atomic load: lsc has no 3-byte atomic load",
            "x86_64 atomic store: lsc has no 16-byte atomic store",
            "arm64 atomic store: lsc has no 16-byte atomic store",
            "x86_64 compare-and-swap: lsc has no 3-byte compare-and-swap",
            "arm64 compare-and-swap: lsc has no 3-byte compare-and-swap",
            "x86_64 atomic update: lsc has no `*` atomic update op",
            "arm64 atomic update: lsc has no `*` atomic update op",
            "x86_64 atomic update width: lsc has no 16-byte atomic update",
            "arm64 atomic update width: lsc has no 16-byte atomic update",
            "x86_64 float arithmetic: lsc has no `%` float arithmetic op",
            "arm64 float arithmetic: lsc has no `%` float arithmetic op",
            "x86_64 float comparison: lsc has no `<>` float comparison op",
            "arm64 float comparison: lsc has no `<>` float comparison op",
            "x86_64 float conversion: lsc has no `f64>f16` float conversion op",
            "arm64 float conversion: lsc has no `f64>f16` float conversion op",
            "x86_64 float width: lsc has no 2-byte float",
            "arm64 float width: lsc has no 2-byte float",
            "x86_64 system call: lsc has no system call with 7 arguments",
            "arm64 system call: lsc has no system call with 7 arguments",
            "x86_64 asm line: lsc has no x86_64 code for the `asm` line `hlt`",
            "arm64 asm line: lsc has no arm64 code for the `asm` line `hlt`",
            "x86_64 asm register: lsc has no x86_64 register `x9` for an `asm` block",
            "arm64 asm register: lsc keeps values in x9 to x15, so an `asm` block has no use or result in `x9`",
            "x86_64 asm result: lsc has no x86_64 register `rsp` for an `asm` block",
            "arm64 asm result: lsc has no arm64 register `rsp` for an `asm` block",
            "x86_64 asm forward label: lsc found no `1:` after the `asm` line `jnz 1f`",
            "arm64 asm forward label: lsc has no arm64 code for the `asm` line `jnz 1f`",
            "x86_64 asm backward label: lsc has no x86_64 code for the `asm` line `cbnz x0, 1b`",
            "arm64 asm backward label: lsc found no `1:` before the `asm` line `cbnz x0, 1b`",
            "x86_64 asm operand: lsc has no x86_64 code for the `asm` line `ldp x1, x1, [sp], #16`",
            "arm64 asm operand: the arm64 encoder refuses an operand: ldp loads x1 twice, which is unpredictable",
            "x86_64 asm rsp index: lsc has no x86_64 code for the `asm` line `movzbq (%rdi,%rsp), %rdx`",
            "arm64 asm rsp index: lsc has no arm64 code for the `asm` line `movzbq (%rdi,%rsp), %rdx`",
            "x86_64 asm addq kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm addq kept: lsc has no arm64 code for the `asm` line `addq %rax, %rbx`",
            "x86_64 asm shlq kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm shlq kept: lsc has no arm64 code for the `asm` line `shlq $1, %rbx`",
            "x86_64 asm movzbq kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm movzbq kept: lsc has no arm64 code for the `asm` line `movzbq (%rdi), %rbx`",
            "x86_64 asm movslq kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm movslq kept: lsc has no arm64 code for the `asm` line `movslq (%rdi), %rbx`",
            "x86_64 asm notq kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm notq kept: lsc has no arm64 code for the `asm` line `notq %rbx`",
            "x86_64 asm ldrb kept: lsc has no x86_64 code for the `asm` line `ldrb w19, [x0, x1]`",
            "arm64 asm ldrb kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm ldrsw kept: lsc has no x86_64 code for the `asm` line `ldrsw x19, [x0]`",
            "arm64 asm ldrsw kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm mvn kept: lsc has no x86_64 code for the `asm` line `mvn x19, x0`",
            "arm64 asm mvn kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm add kept: lsc has no x86_64 code for the `asm` line `add x19, x0, x1`",
            "arm64 asm add kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm lsl kept: lsc has no x86_64 code for the `asm` line `lsl x19, x0, #1`",
            "arm64 asm lsl kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            // The SHA-256 forms': `cpuid` writes rbx, and a
            // post-indexed `ld1` or `st1` its base.
            "x86_64 asm cpuid kept: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            "arm64 asm cpuid kept: lsc has no arm64 code for the `asm` line `cpuid`",
            "x86_64 asm ld1 post kept: lsc has no x86_64 code for the `asm` line `ld1 {v0.4s}, [x19], #16`",
            "arm64 asm ld1 post kept: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm st1 post kept: lsc has no x86_64 code for the `asm` line `st1 {v0.4s}, [x20], #16`",
            "arm64 asm st1 post kept: lsc found an `asm` block that writes x20 with no `clobber` line that names it",
            "x86_64 asm fourth field: lsc has no x86_64 code for the `asm` line `movzbq (%rdi,%rcx,4,1), %rdx`",
            "arm64 asm fourth field: lsc has no arm64 code for the `asm` line `movzbq (%rdi,%rcx,4,1), %rdx`",
            "x86_64 asm bad scale: lsc has no x86_64 code for the `asm` line `movzbq (%rdi,%rcx,3), %rdx`",
            "arm64 asm bad scale: lsc has no arm64 code for the `asm` line `movzbq (%rdi,%rcx,3), %rdx`",
            "x86_64 asm shlq past 63: lsc has no x86_64 code for the `asm` line `shlq $64, %rax`",
            "arm64 asm shlq past 63: lsc has no arm64 code for the `asm` line `shlq $64, %rax`",
            "x86_64 asm ldrsw unaligned: lsc has no x86_64 code for the `asm` line `ldrsw x2, [x0, #2]`",
            "arm64 asm ldrsw unaligned: lsc has no arm64 code for the `asm` line `ldrsw x2, [x0, #2]`",
            "x86_64 asm ldrsw below: lsc has no x86_64 code for the `asm` line `ldrsw x2, [x0, #-4]`",
            "arm64 asm ldrsw below: lsc has no arm64 code for the `asm` line `ldrsw x2, [x0, #-4]`",
            "x86_64 asm lsl past 63: lsc has no x86_64 code for the `asm` line `lsl x2, x0, #64`",
            "arm64 asm lsl past 63: lsc has no arm64 code for the `asm` line `lsl x2, x0, #64`",
            "x86_64 asm ldrsw pre-index: lsc has no x86_64 code for the `asm` line `ldrsw x2, [x0, #4]!`",
            "arm64 asm ldrsw pre-index: lsc has no arm64 code for the `asm` line `ldrsw x2, [x0, #4]!`",
            "x86_64 asm ldrsw far: lsc has no x86_64 code for the `asm` line `ldrsw x2, [x0, #16384]`",
            "arm64 asm ldrsw far: lsc has no arm64 code for the `asm` line `ldrsw x2, [x0, #16384]`",
            "x86_64 asm system register: lsc has no x86_64 code for the `asm` line `mrs x0, s1_0_c0_c0_0`",
            "arm64 asm system register: lsc has no arm64 code for the `asm` line `mrs x0, s1_0_c0_c0_0`",
            "x86_64 asm condition: lsc has no x86_64 code for the `asm` line `cset x0, al`",
            "arm64 asm condition: lsc has no arm64 code for the `asm` line `cset x0, al`",
            // The SHA-256 forms' operands, each refused as it
            // would encode: not xmm0 first, an immediate past 255, a
            // post-index not 16 bytes a register, an offset, a pre-index,
            // a list of five.
            "x86_64 asm sha256rnds2 not xmm0: lsc has no x86_64 code for the `asm` line `sha256rnds2 %xmm1, %xmm2, %xmm3`",
            "arm64 asm sha256rnds2 not xmm0: lsc has no arm64 code for the `asm` line `sha256rnds2 %xmm1, %xmm2, %xmm3`",
            "x86_64 asm palignr past 255: lsc has no x86_64 code for the `asm` line `palignr $256, %xmm1, %xmm2`",
            "arm64 asm palignr past 255: lsc has no arm64 code for the `asm` line `palignr $256, %xmm1, %xmm2`",
            // x86_64's `.balign` takes one power of two up to 64.
            "x86_64 asm balign 128: lsc has no x86_64 code for the `asm` line `.balign 128`: `.balign` takes one power of two from 1 to 64",
            "arm64 asm balign 128: lsc has no arm64 code for the `asm` line `.balign 128`",
            "x86_64 asm balign 3: lsc has no x86_64 code for the `asm` line `.balign 3`: `.balign` takes one power of two from 1 to 64",
            "arm64 asm balign 3: lsc has no arm64 code for the `asm` line `.balign 3`",
            "x86_64 asm ld1 post-index: lsc has no x86_64 code for the `asm` line `ld1 {v0.4s}, [x1], #32`",
            "arm64 asm ld1 post-index: lsc has no arm64 code for the `asm` line `ld1 {v0.4s}, [x1], #32`",
            "x86_64 asm ld1 offset: lsc has no x86_64 code for the `asm` line `ld1 {v0.4s}, [x1, #16]`",
            "arm64 asm ld1 offset: lsc has no arm64 code for the `asm` line `ld1 {v0.4s}, [x1, #16]`",
            "x86_64 asm st1 pre-index: lsc has no x86_64 code for the `asm` line `st1 {v0.4s}, [x1, #16]!`",
            "arm64 asm st1 pre-index: lsc has no arm64 code for the `asm` line `st1 {v0.4s}, [x1, #16]!`",
            "x86_64 asm ld1 five: lsc has no x86_64 code for the `asm` line `ld1 {v0.4s-v4.4s}, [x1]`",
            "arm64 asm ld1 five: lsc has no arm64 code for the `asm` line `ld1 {v0.4s-v4.4s}, [x1]`",
            "x86_64 asm unnamed write: lsc found an `asm` block that writes rbx with no `clobber` line that names it",
            // arm64's guard reads the lines before the registers.
            "arm64 asm unnamed write: lsc has no arm64 code for the `asm` line `movl $1, %ebx`",
            "x86_64 asm frameless write: lsc found an `asm` block that changes rbx or r12 to r15 in function 0, which has no frame to save it in",
            "arm64 asm frameless write: lsc has no arm64 code for the `asm` line `movl $1, %ebx`",
            "x86_64 asm arm64 unnamed write: lsc has no x86_64 code for the `asm` line `mov x19, #1`",
            "arm64 asm arm64 unnamed write: lsc found an `asm` block that writes x19 with no `clobber` line that names it",
            "x86_64 asm arm64 frameless write: lsc has no x86_64 code for the `asm` line `mov x20, #1`",
            "arm64 asm arm64 frameless write: lsc found an `asm` block that changes x19 to x28 in function 0, which has no frame to save it in",
            // The task switch's jump through a register counts as writing
            // every register a call keeps.
            "x86_64 asm switch: lsc found an `asm` block that writes rbx, r12, r13, r14, r15 with no `clobber` line that names it",
            "arm64 asm switch: lsc has no arm64 code for the `asm` line `subq $128, %rsp`",
            "x86_64 asm arm64 switch: lsc has no x86_64 code for the `asm` line `sub sp, sp, #128`",
            "arm64 asm arm64 switch: lsc found an `asm` block that writes x19, x20, x21, x22, x23, x24, x25, x26, x27, x28 with no `clobber` line that names it",
            // A vector register written and not named, with the allocator
            // or without it; a call that comes back into its block may
            // change every one.
            "x86_64 asm vector write: lsc found an `asm` block that writes xmm3 with no `clobber` line that names it: add `clobber xmm3`",
            "arm64 asm vector write: lsc has no arm64 code for the `asm` line `pxor %xmm3, %xmm3`",
            "x86_64 asm arm64 vector write: lsc has no x86_64 code for the `asm` line `mov v9.d[1], xzr`",
            "arm64 asm arm64 vector write: lsc found an `asm` block that writes v9 with no `clobber` line that names it: add `clobber v9`",
            // The SHA-256 forms', each a register only another
            // operand, or a list's last, names.
            "x86_64 asm sha256rnds2 vector write: lsc found an `asm` block that writes xmm5 with no `clobber` line that names it: add `clobber xmm5`",
            "arm64 asm sha256rnds2 vector write: lsc has no arm64 code for the `asm` line `sha256rnds2 %xmm0, %xmm1, %xmm5`",
            "x86_64 asm palignr vector write: lsc found an `asm` block that writes xmm6 with no `clobber` line that names it: add `clobber xmm6`",
            "arm64 asm palignr vector write: lsc has no arm64 code for the `asm` line `palignr $4, %xmm1, %xmm6`",
            "x86_64 asm sha256h vector write: lsc has no x86_64 code for the `asm` line `sha256h q17, q1, v2.4s`",
            "arm64 asm sha256h vector write: lsc found an `asm` block that writes v17 with no `clobber` line that names it: add `clobber v17`",
            "x86_64 asm ld1 vector write: lsc has no x86_64 code for the `asm` line `ld1 {v0.4s-v3.4s}, [x1]`",
            "arm64 asm ld1 vector write: lsc found an `asm` block that writes v3 with no `clobber` line that names it: add `clobber v3`",
            // The byte scan's forms (`byteScan`).
            "x86_64 asm cmeq vector write: lsc has no x86_64 code for the `asm` line `cmeq v9.16b, v1.16b, v2.16b`",
            "arm64 asm cmeq vector write: lsc found an `asm` block that writes v9 with no `clobber` line that names it: add `clobber v9`",
            "x86_64 asm dup vector write: lsc has no x86_64 code for the `asm` line `dup v9.2d, x3`",
            "arm64 asm dup vector write: lsc found an `asm` block that writes v9 with no `clobber` line that names it: add `clobber v9`",
            "x86_64 asm fmov kept write: lsc has no x86_64 code for the `asm` line `fmov x19, d1`",
            "arm64 asm fmov kept write: lsc found an `asm` block that changes x19 to x28 in function 0, which has no frame to save it in",
            concat!(
                "x86_64 asm vector call: lsc found an `asm` block that writes xmm0, xmm1, xmm2, xmm3, xmm4, ",
                "xmm5, xmm6, xmm7, xmm8, xmm9, xmm10, xmm11, xmm12, xmm13, xmm14, xmm15 with no `clobber` line ",
                "that names them: add `clobber xmm0, xmm1, xmm2, xmm3, xmm4, xmm5, xmm6, xmm7, xmm8, xmm9, ",
                "xmm10, xmm11, xmm12, xmm13, xmm14, xmm15`"
            ),
            "arm64 asm vector call: lsc has no arm64 code for the `asm` line `callq *%rax`",
            "x86_64 asm arm64 vector call: lsc has no x86_64 code for the `asm` line `blr x16`",
            concat!(
                "arm64 asm arm64 vector call: lsc found an `asm` block that writes v0, v1, v2, v3, v4, v5, v6, ",
                "v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v25, ",
                "v26, v27, v28, v29, v30, v31 with no `clobber` line that names them: add `clobber v0, v1, v2, ",
                "v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, ",
                "v23, v24, v25, v26, v27, v28, v29, v30, v31`"
            ),
            // A block that takes its own label's address
            // writes every register, as a jump through a register does.
            "x86_64 asm label kept: lsc found an `asm` block that writes rbx, r12, r13, r14, r15 with no `clobber` line that names it",
            "arm64 asm label kept: lsc has no arm64 code for the `asm` line `leaq 1f(%rip), %rax`",
            concat!(
                "x86_64 asm label vector: lsc found an `asm` block that writes xmm0, xmm1, xmm2, xmm3, xmm4, ",
                "xmm5, xmm6, xmm7, xmm8, xmm9, xmm10, xmm11, xmm12, xmm13, xmm14, xmm15 with no `clobber` line ",
                "that names them: add `clobber xmm0, xmm1, xmm2, xmm3, xmm4, xmm5, xmm6, xmm7, xmm8, xmm9, ",
                "xmm10, xmm11, xmm12, xmm13, xmm14, xmm15`"
            ),
            "arm64 asm label vector: lsc has no arm64 code for the `asm` line `leaq 1f(%rip), %rax`",
            "x86_64 asm arm64 label kept: lsc has no x86_64 code for the `asm` line `adr x2, 1f`",
            concat!(
                "arm64 asm arm64 label kept: lsc found an `asm` block that writes x19, x20, x21, x22, x23, ",
                "x24, x25, x26, x27, x28 with no `clobber` line that names it"
            ),
            "x86_64 asm arm64 label vector: lsc has no x86_64 code for the `asm` line `adr x2, 1f`",
            concat!(
                "arm64 asm arm64 label vector: lsc found an `asm` block that writes v0, v1, v2, v3, v4, v5, v6, ",
                "v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v25, ",
                "v26, v27, v28, v29, v30, v31 with no `clobber` line that names them: add `clobber v0, v1, v2, ",
                "v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, ",
                "v23, v24, v25, v26, v27, v28, v29, v30, v31`"
            ),
            // A trap ends the block only as its last
            // line.
            "x86_64 asm trap last: accepted",
            "arm64 asm trap last: lsc has no arm64 code for the `asm` line `callq *%rax`",
            concat!(
                "x86_64 asm trap not last: lsc found an `asm` block that writes xmm0, xmm1, xmm2, xmm3, xmm4, ",
                "xmm5, xmm6, xmm7, xmm8, xmm9, xmm10, xmm11, xmm12, xmm13, xmm14, xmm15 with no `clobber` line ",
                "that names them: add `clobber xmm0, xmm1, xmm2, xmm3, xmm4, xmm5, xmm6, xmm7, xmm8, xmm9, ",
                "xmm10, xmm11, xmm12, xmm13, xmm14, xmm15`"
            ),
            "arm64 asm trap not last: lsc has no arm64 code for the `asm` line `callq *%rax`",
            "x86_64 asm arm64 brk last: lsc has no x86_64 code for the `asm` line `blr x16`",
            "arm64 asm arm64 brk last: accepted",
            "x86_64 asm arm64 brk not last: lsc has no x86_64 code for the `asm` line `blr x16`",
            concat!(
                "arm64 asm arm64 brk not last: lsc found an `asm` block that writes v0, v1, v2, v3, v4, v5, v6, ",
                "v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v25, ",
                "v26, v27, v28, v29, v30, v31 with no `clobber` line that names them: add `clobber v0, v1, v2, ",
                "v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, ",
                "v23, v24, v25, v26, v27, v28, v29, v30, v31`"
            ),
            "x86_64 asm arm64 udf not last: lsc has no x86_64 code for the `asm` line `blr x16`",
            concat!(
                "arm64 asm arm64 udf not last: lsc found an `asm` block that writes v0, v1, v2, v3, v4, v5, v6, ",
                "v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v25, ",
                "v26, v27, v28, v29, v30, v31 with no `clobber` line that names them: add `clobber v0, v1, v2, ",
                "v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, ",
                "v23, v24, v25, v26, v27, v28, v29, v30, v31`"
            ),
            // The write rules take only the shapes the
            // assemblers build, and refuse the rest with their errors.
            "x86_64 asm movdqu between: lsc has no x86_64 code for the `asm` line `movdqu %xmm1, %xmm0`",
            "arm64 asm movdqu between: lsc has no arm64 code for the `asm` line `movdqu %xmm1, %xmm0`",
            "x86_64 asm movdqu store: accepted",
            "arm64 asm movdqu store: lsc has no arm64 code for the `asm` line `movdqu %xmm0, (%rdi)`",
            "x86_64 asm arm64 ldr q: lsc has no x86_64 code for the `asm` line `ldr q0, [x1]`",
            "arm64 asm arm64 ldr q: lsc has no arm64 code for the `asm` line `ldr q0, [x1]`",
            "x86_64 asm arm64 ldr d: lsc has no x86_64 code for the `asm` line `ldr d7, [x1]`",
            "arm64 asm arm64 ldr d: lsc has no arm64 code for the `asm` line `ldr d7, [x1]`",
            "x86_64 asm arm64 ldp q: lsc has no x86_64 code for the `asm` line `ldp q0, q1, [x1]`",
            "arm64 asm arm64 ldp q: lsc has no arm64 code for the `asm` line `ldp q0, q1, [x1]`",
            "x86_64 asm arm64 ldp w kept: lsc has no x86_64 code for the `asm` line `ldp w19, w20, [x0]`",
            "arm64 asm arm64 ldp w kept: lsc has no arm64 code for the `asm` line `ldp w19, w20, [x0]`",
            "x86_64 asm arm64 ldr pre kept: lsc has no x86_64 code for the `asm` line `ldr x0, [x19, #8]!`",
            "arm64 asm arm64 ldr pre kept: lsc has no arm64 code for the `asm` line `ldr x0, [x19, #8]!`",
            "x86_64 asm arm64 fmov kept: lsc has no x86_64 code for the `asm` line `fmov x19, x20`",
            "arm64 asm arm64 fmov kept: lsc has no arm64 code for the `asm` line `fmov x19, x20`",
            "x86_64 asm arm64 mov vector: lsc has no x86_64 code for the `asm` line `mov v0.4s, x1`",
            "arm64 asm arm64 mov vector: lsc has no arm64 code for the `asm` line `mov v0.4s, x1`",
            "x86_64 thread-local: lsc found no label for a thread-local item",
            "arm64 thread-local: lsc found no label for a thread-local item",
            "arm64 macOS thread-locals: lsc's thread-locals start at 0 on macOS: a new thread's block is zeroed memory",
            // A checked body whose frame is larger than the bound its
            // entry tests.
            concat!(
                "x86_64 frame over bound: internal error: lsc gave function 2 a frame of 328 bytes, more than ",
                "the 64 bytes its checked entry tests for, so it stops rather than build a program that writes ",
                "past its stack segment; this is a bug in lsc"
            ),
            concat!(
                "arm64 frame over bound: internal error: lsc gave function 2 a frame of 336 bytes, more than ",
                "the 64 bytes its checked entry tests for, so it stops rather than build a program that writes ",
                "past its stack segment; this is a bug in lsc"
            ),
        ]
    );
}

/// What inlining made of each inlining program: its labels before and
/// after, and each function's values and the calls left in it.
/// 1. `inline-returns`: each of `clamp`'s three copies takes fresh copies
///    of its two labels and one after it, and `main` grows by `clamp`'s two
///    values.
/// 2. `inline-params`: `main`'s three values grow by `sub`'s three, the
///    most of its two leaves, not by their sum.
/// 3. `inline-args`: `pick`'s three copies, each with fresh copies of its
///    label and one after it, read `main`'s values in place of copies of
///    them (inline.lsc, `takenArguments`), and `main` grows by `pick`'s four
///    values. `inline-nested`: `inner` goes into `outer` (two copies of its
///    label), which is then a leaf, and `outer` into `main` (two copies of
///    those).
/// 4. `inline-literals`: `rotr`'s three copies go into `main`. The two
///    with a literal count lose their compares and selects, so
///    `main` keeps the one by a value's 2 compares and 4 selects, the
///    leaf's own.
/// 5. `inline-literal-ops`: each of the 29 leaves of an op that the fold
///    works out goes into `main`, whose 7 values grow by the largest
///    leaf's 3. `main` then holds 1,944 compares, 4,608 ariths, 88
///    unaries and 1,304 literal operands: its own 1,304 compares and
///    3,912 ariths, 1,304 of them by the literal 31; the copies called
///    with values, 640 compares, 576 ariths and 88 unaries; and, of the
///    copies called with literals, only the 120 shifts by a count past 63
///    or below 0, reading values. No copy gains a select or a branch.
/// 6. `inline-literals-kept`: each of the 21 leaves of an op that the fold
///    leaves goes into `main`, whose one value grows by the largest leaf's
///    4. `main` keeps all 21 ops, 11 ariths, a `not` and 9 `Checked` and
///    float ops, with no literal operand, and gains no select or branch.
/// 7. `inline-literals-rewrite`: `rewritten` goes into `main`, whose two
///    values grow by its six.
/// 8. `inline-literals-unsafe`, never built or run: the copies of `/` and
///    `%` by 0 and of `int`'s minimum by -1, and of `/u` and `%u` by 0,
///    keep all 6 ops, with no literal operand.
/// 9. `inline-noinline`: the `noinline` leaf stays a call.
/// 10. `inline-recursive`: no function's call of itself is inlined.
///     `odd`, a stub, goes into `even` (two labels), whose two values grow
///     by `odd`'s two, and whose call of itself stays.
/// 11. `inline-ops`: each of the nine leaves, one for each other kind of
///     op a leaf may have, goes into `main`, whose 13 values grow by the
///     largest leaf's 7.
/// 12. `inline-threads`: `threads`' functions 1 and 2, leaves of
///     `ThreadAddr`s and loads, go into `main`, whose five values grow by
///     the larger's four.
/// 13. `inline-entries`: code whose checked entries are made is refused.
/// 14. `inline-stubs`: `stub` goes into `outer` and `main`, and `outer`,
///     then a stub, into `main`, whose two values grow by `outer`'s five;
///     the three calls of `p` stay. With a site for `main`
///     (`inline-stubs-sites`) only `outer` takes `stub`; with one for
///     `stub` (`inline-stubs-site`), or with an `Asm` op in `p`
///     (`inline-stubs-asm`), `stub` is no stub, and `outer`, which calls
///     it, goes into `main`.
/// 15. `inline-stubs-wide`: `stub` (4 ops) and `wide` (8 ops, two
///     parameters, `Enter.kept` 1) go into `main`, whose two values grow
///     by `wide`'s four, the larger copy's, not by the sum; the three calls
///     of `p` stay.
#[test]
fn inlining_copies_leaves_into_their_callers() {
    assert_eq!(
        written().1.lines().filter(|line| line.starts_with("inline ")).collect::<Vec<_>>(),
        [
            "inline inline-returns: labels 2 -> 11; f0 values 3 calls 0; f1 values 2 calls 0",
            "inline inline-keeps: labels 0 -> 0; f0 values 2 calls 0; f1 values 1 calls 0",
            "inline inline-params: labels 0 -> 0; f0 values 6 calls 0; f1 values 3 calls 0; f2 values 1 calls 0",
            "inline inline-args: labels 1 -> 7; f0 values 6 calls 0; f1 values 4 calls 0",
            "inline inline-nested: labels 1 -> 7; f0 values 7 calls 0; f1 values 5 calls 0; f2 values 2 calls 0",
            "inline inline-literals: labels 0 -> 0; f0 values 10 calls 0; f1 values 7 calls 0",
            concat!(
                "inline inline-literal-ops: labels 0 -> 0; f0 values 10 calls 0; f1 values 3 calls 0; ",
                "f2 values 3 calls 0; f3 values 3 calls 0; f4 values 3 calls 0; f5 values 3 calls 0; ",
                "f6 values 3 calls 0; f7 values 3 calls 0; f8 values 3 calls 0; f9 values 3 calls 0; ",
                "f10 values 3 calls 0; f11 values 3 calls 0; f12 values 3 calls 0; f13 values 3 calls 0; ",
                "f14 values 3 calls 0; f15 values 3 calls 0; f16 values 3 calls 0; f17 values 3 calls 0; ",
                "f18 values 3 calls 0; f19 values 3 calls 0; f20 values 2 calls 0; f21 values 2 calls 0; ",
                "f22 values 2 calls 0; f23 values 2 calls 0; f24 values 2 calls 0; f25 values 2 calls 0; ",
                "f26 values 2 calls 0; f27 values 2 calls 0; f28 values 2 calls 0; f29 values 2 calls 0"
            ),
            concat!(
                "inline inline-literals-kept: labels 0 -> 0; f0 values 5 calls 0; f1 values 3 calls 0; ",
                "f2 values 3 calls 0; f3 values 3 calls 0; f4 values 3 calls 0; f5 values 3 calls 0; ",
                "f6 values 3 calls 0; f7 values 3 calls 0; f8 values 3 calls 0; f9 values 3 calls 0; ",
                "f10 values 3 calls 0; f11 values 3 calls 0; f12 values 4 calls 0; f13 values 4 calls 0; ",
                "f14 values 4 calls 0; f15 values 4 calls 0; f16 values 2 calls 0; f17 values 3 calls 0; ",
                "f18 values 3 calls 0; f19 values 3 calls 0; f20 values 2 calls 0; f21 values 2 calls 0"
            ),
            "inline inline-literals-rewrite: labels 0 -> 0; f0 values 8 calls 0; f1 values 6 calls 0",
            "inline inline-noinline: labels 0 -> 0; f0 values 2 calls 1; f1 values 1 calls 0; f2 values 1 calls 0",
            "inline inline-recursive: labels 3 -> 5; f0 values 1 calls 2; f1 values 2 calls 1; f2 values 4 calls 1; f3 values 2 calls 1",
            "inline inline-stubs: labels 0 -> 0; f0 values 7 calls 3; f1 values 3 calls 1; f2 values 2 calls 0; f3 values 5 calls 1",
            "inline inline-stubs-sites: labels 0 -> 0; f0 values 2 calls 3; f1 values 3 calls 1; f2 values 2 calls 0; f3 values 5 calls 1",
            "inline inline-stubs-site: labels 0 -> 0; f0 values 4 calls 3; f1 values 3 calls 1; f2 values 2 calls 0; f3 values 2 calls 1",
            "inline inline-stubs-asm: labels 0 -> 0; f0 values 4 calls 3; f1 values 3 calls 1; f2 values 2 calls 0; f3 values 2 calls 1",
            "inline inline-stubs-wide: labels 0 -> 0; f0 values 6 calls 3; f1 values 3 calls 1; f2 values 2 calls 0; f3 values 4 calls 1",
            concat!(
                "inline inline-ops: labels 2 -> 4; f0 values 20 calls 0; f1 values 5 calls 0; ",
                "f2 values 5 calls 0; f3 values 5 calls 0; f4 values 4 calls 0; f5 values 2 calls 0; ",
                "f6 values 7 calls 0; f7 values 1 calls 0; f8 values 2 calls 0; f9 values 3 calls 0"
            ),
            "inline inline-threads: labels 0 -> 0; f0 values 9 calls 0; f1 values 4 calls 0; f2 values 3 calls 0",
            "inline inline-literals-off: f1 compares 2 selects 4",
            "inline inline-literals: f0 compares 2 selects 4",
            concat!(
                "inline inline-literal-ops: f0 compares 1944 ariths 4608 unaries 88 others 0 literals 1304 ",
                "selects 0 branches 0"
            ),
            concat!(
                "inline inline-literals-kept: f0 compares 0 ariths 11 unaries 1 others 9 literals 0 ",
                "selects 0 branches 0"
            ),
            concat!(
                "inline inline-literals-unsafe: f0 compares 0 ariths 6 unaries 0 others 0 literals 0 ",
                "selects 0 branches 0"
            ),
            concat!(
                "inline inline-entries: lsc inlines leaves only before it makes the checked entries, ",
                "so each entry's bound counts its body's values"
            ),
        ]
    );
}

/// The programs compiler/codegen/tests writes for both targets. `kept`
/// keeps values in the registers a call keeps across a task switch and a
/// stack segment switch: five, in rbx and r12 to r15, on x86_64, and ten, in
/// x19 to x28, on arm64 (`arm64_expected`).
const PROGRAMS: [&str; 74] = [
    "arguments",
    "in-place",
    "zx32-fused",
    "limits",
    "aligned",
    "bits",
    "fused-flags",
    "thread-branches",
    "divisions",
    "signed-divisions",
    "constant-divisions",
    "saturations",
    "memory",
    "system",
    "asm",
    "asm-forms",
    "floats",
    "threads",
    "thread-loads",
    "stack-check",
    "stack-check-far",
    "tasks",
    "copies",
    "overlaps",
    "equal-bytes",
    "equal-guarded",
    "kept",
    "keeps",
    "split",
    "split-cold",
    "split-pairs",
    "indexing",
    "constant-branches",
    "inline-returns",
    "inline-returns-off",
    "inline-keeps",
    "inline-keeps-off",
    "inline-params",
    "inline-params-off",
    "inline-args",
    "inline-args-off",
    "inline-nested",
    "inline-nested-off",
    "inline-literals",
    "inline-literals-off",
    "inline-literal-ops",
    "inline-literal-ops-off",
    "inline-literals-kept",
    "inline-literals-kept-off",
    "inline-literals-rewrite",
    "inline-literals-rewrite-off",
    "inline-noinline",
    "inline-noinline-off",
    "inline-recursive",
    "inline-recursive-off",
    "inline-stubs",
    "inline-stubs-off",
    "inline-stubs-sites",
    "inline-stubs-sites-off",
    "inline-stubs-site",
    "inline-stubs-site-off",
    "inline-stubs-asm",
    "inline-stubs-asm-off",
    "inline-stubs-wide",
    "inline-stubs-wide-off",
    "inline-ops",
    "inline-ops-off",
    "inline-threads",
    "inline-threads-off",
    "budget-words",
    "budget-nodes",
    "cold-returns",
    "cold-loops",
    "cold-next",
];

/// The programs compiler/codegen/tests writes for x86_64 alone: `cycles`,
/// the parallel moves of fixed-register ops in cycles, holds x86_64 Linux
/// system calls and `asm` lines; `nine` is an `asm` block that uses all
/// nine registers a call may change, which builds without the allocator as
/// it did before it, and with it; `split-past-kept` and `split-saves` are
/// about x86_64's splitting around calls, which arm64 does not do, and
/// `rebuilt-frame` about x86_64's rebuilt frame addresses.
const X86_ONLY: [&str; 5] = ["cycles", "nine", "split-past-kept", "split-saves", "rebuilt-frame"];

/// The x86_64 executables: each program with the register allocator, as
/// lsc builds by default, and without it (`<name>.off`).
fn x86_executables() -> Vec<String> {
    PROGRAMS.iter().chain(&X86_ONLY).flat_map(|name| [name.to_string(), format!("{name}.off")]).collect()
}

/// The program compiler/codegen/tests writes for arm64 alone: `swaps`,
/// the parallel moves of fixed-register ops through x5 to x7, which hold
/// a value and take an argument, in cycles, with arm64 Linux system calls
/// and `asm` lines.
const ARM64_ONLY: [&str; 1] = ["swaps"];

/// The arm64 executables, each named for its program: with the register
/// allocator (`<name>.arm64`) and without it (`<name>.arm64.off`).
fn arm64_executables() -> Vec<(String, &'static str)> {
    PROGRAMS
        .iter()
        .chain(&ARM64_ONLY)
        .flat_map(|name| [(format!("{name}.arm64"), *name), (format!("{name}.arm64.off"), *name)])
        .collect()
}

/// What each program prints, with the register allocator and without it
/// (`.off`); an inlining program prints the same as it is (`-off`).
fn expected(name: &str) -> &'static str {
    let name = name.strip_suffix(".off").unwrap_or(name);
    match name.strip_suffix("-off").unwrap_or(name) {
        // `reversed(1, ..., 8)`, `rotated(1, ..., 8)` and `swapped(1, ...,
        // 8)`, the weighted sums 120, 201 and 203; `write`'s bytes and its
        // 6; the two words `swapped copy` copies; `swapped asm(1, ...,
        // 8)`; `call through(weigh, 1, ..., 7)`; `swapped cas`'s 1 and the
        // word it wrote, 9; `update from x2`'s 9 and the word, 13; and
        // `ordered`.
        "swaps" => "120\n201\n203\ncycle\n6\n11\n22\n76\n200\n1\n9\n9\n13\nordered\n",
        // `reversed(1, ..., 6)` and `rotated(1, ..., 6)`, the weighted sums
        // 56 and 73; `write`'s bytes and its 6; the two words `swapped
        // copy` copies; `swapped asm(3, 4)`; `double(21)` through its
        // address; and `ordered`.
        "cycles" => "56\n73\ncycle\n6\n11\n22\n34\n42\nordered\n",
        // The nine registers' values after the block's uses, rax, rcx, rdx,
        // rdi, rsi, r8, r9, r10 and r11, as digits.
        "nine" => "178256934\n",
        // The five values that a task switch, into a context that writes junk
        // into rbx and r12 to r15, left as they were; 300 + 4 on a stack
        // segment, across a call that writes the junk; then the five, plus 1,
        // after the segment switch. On arm64, `arm64_expected`.
        "kept" => "11\n22\n33\n44\n55\n304\n12\n23\n34\n45\n56\n",
        // Ten values around a loop whose one call keeps, of a function
        // that writes junk into every register: each (k + 1) * 11 + 3,
        // times k + 1, summed (callee_saved.lsc, `keeping`).
        "keeps" => "4400\n",
        // Eight values around a loop whose call writes junk into every
        // register a value may be in: 0 + 1 + ... + 7, plus 8 * 40
        // (main.lsc, `splitting`).
        "split" => "348\n",
        // `splitting`'s loop with an `if` body that ends in a return, emitted
        // after the function: a second call there, which the split values
        // live across, then their sum, each k + 40, plus 1 (`splittingCold`).
        "split-cold" => "349\n",
        // The eight values across a system call in a function whose
        // `Enter.kept` is 0, none reloaded (`splittingPastKept`).
        "split-past-kept" => "348\n",
        // Values split around a loop's call, three stored at their one
        // write before the loop and the counter and the sum just before
        // each call, then a call out of line that the sum and the values
        // live across: 41 passes of 1 + (1 + ... + 8) (`splittingSaves`).
        "split-saves" => "1517\n",
        // A frame address in its slot, read by a load and a store at offset 8
        // and a stack argument, each rebuilt, and a register argument from
        // the slot, compared in the callee (`rebuiltFrame`): the word's sum
        // of 0 to 39, then the sum of k(k + 1)/2 for k from 0 to 39.
        "rebuilt-frame" => "780\n10660\n",
        // 2,900 values across 2,900 calls, past the pair budget, where no
        // web is reloaded: 3 + ... + 2,902 (`pastPairs`).
        "split-pairs" => "4212250\n",
        // Words and bytes at element addresses, which x86_64 folds into
        // one memory operand: 140 at scale 8, 140 by bytes, 17 at a stride
        // of 24; then a store of an address into itself (16) and an address
        // read again after its load (33), which it must not fold (main.lsc,
        // `indexing`).
        "indexing" => "140\n140\n17\n16\n33\n",
        // Branches on 0 and 1, `when` true and false: only (0, true) and
        // (1, false) fall through to their prints (`constantBranches`).
        "constant-branches" => "1\n4\n",
        // `coldReturns`: two early returns emitted after their function on
        // x86_64 (`coldRegion`), one with its saturating add's clamp.
        "cold-returns" => "905135\n",
        // `coldLoops`: an early return emitted after its function on x86_64
        // that holds a loop with a clamp and a safe point.
        "cold-loops" => "1007955\n",
        // `coldNext`: a rare path after a `Jump` marked `cold_next`, emitted
        // after its function on x86_64 (`coldNext`) and in line on arm64.
        "cold-next" => "1004050\n",
        // `pastBudget(n)`: 1 + ... + n, plus the multiples of 3 up to n
        // again, for n = 25,000 and 5,000.
        "budget-words" => "416683333\n",
        "budget-nodes" => "16668333\n",
        "arguments" => "385\n",
        "in-place" => "5\n26\n677\n",
        // `zx32Fused()`: each fused op at its 32-bit wrap, then `<< 32`
        // (0), then a `zx32` of another value and that value whole.
        "zx32-fused" => concat!(
            "1\n4294967295\n1\n4294967295\n2\n4294967294\n",
            "2\n2147483648\n2147483648\n4\n",
            // A difference with a constant, sums and differences with a
            // negative one, and `&`, `|` and `^` with a 32-bit logical
            // immediate, each at its wrap; then a shift by 32 (0).
            "4294967295\n4294967295\n1\n4278255360\n255\n4042322160\n0\n",
            "1\n4294967297\n",
            // A fused sum passed to a call (1), and a fused product live
            // across a call (1), then that call's result (7).
            "1\n1\n7\n",
        ),
        "limits" => concat!(
            // +sat and -sat: max + 1, min + -1, -5 + 3, min - 1, max - -1, 5 - 7.
            "9223372036854775807\n-9223372036854775808\n-2\n",
            "-9223372036854775808\n9223372036854775807\n-2\n",
            // Checked: max * 2, 3 * -4, max + 1, min - 1, 0 - min.
            "-2\ntrue\n-12\nfalse\n-9223372036854775808\ntrue\n",
            "9223372036854775807\ntrue\n-9223372036854775808\ntrue\n",
            // Select on 1, then on 0.
            "10\n20\n"
        ),
        // `divisions`: no quotient or remainder by a constant differs from
        // the one by the divisor in a value; then (2^64 - 1) /u 10 and %u 10,
        // /u 7 and %u 7, 1,000,000,007 /u 1,000 and %u 1,000,
        // (2^64 - 1) /u (2^63 - 1), and (2^62 + 7) %u 2^31.
        "divisions" => {
            concat!("0\n", "1844674407370955161\n5\n2635249153387078802\n1\n", "1000000\n7\n2\n7\n")
        }
        // `signed-divisions`: no `/` or `%` by a constant, into a third value
        // or in place, differs from the one by the divisor in a value; then,
        // each `/` and `%`, -7 by 2, 7 by -2, -7 by -2, `int`'s minimum by 2
        // and by 7, its maximum by -3, -1,000,000,007 by 1,000, 5 by -1, and
        // -1 and `int`'s minimum by `int`'s minimum: truncated toward zero,
        // the remainder with the dividend's sign.
        "signed-divisions" => concat!(
            "0\n",
            "-3\n-1\n-3\n1\n3\n-1\n",
            "-4611686018427387904\n0\n-1317624576693539401\n-1\n-3074457345618258602\n1\n",
            "-1000000\n-7\n-5\n0\n0\n-1\n1\n0\n"
        ),
        // `constant-divisions`: the wrapped sum of each quotient and remainder
        // of three dividends by its constants.
        "constant-divisions" => "-939760902942440764\n",
        // `saturations`: no `+sat` or `-sat`, with its operands and result in
        // values, constants and each other's values, differs from the wrapped
        // result, its overflow flag and the limit from `a`'s sign.
        "saturations" => "0\n",
        // `fusedFlags`: a constant compared with a value from the value's
        // side on x86_64 (1 < -1, 1 <u -1, 1 > -1, 1 >u -1, 5 <= 5, 5 >= 6,
        // -1 <=u 1, -1 >=u 1, 7 == 7, 7 != 7), then as a branch's condition
        // (1 < -1, 1 <u -1, -3 >= -3, 0 >u -1); a `Select` on the compare
        // before it, of 10 or 20, of values 30 or 40, of a value in place or
        // 50, and of the condition itself or 9, for 1 < 2, 2 < 1, -1 >=u 1
        // and 3 == 4; shifts by a value into another value, in place and
        // with the count in the result (3 << 4, -64 >> 3, -1 >>> 60, rotl 1
        // by 64, rotl32 0x8000_0001 by 1); products by 8 in place, by 2^30
        // into another value, -3 by 2, (2^62 + 1) by 4 (wrapped) and by 3;
        // and constants copied into a value.
        "fused-flags" => concat!(
            "false\ntrue\ntrue\nfalse\ntrue\nfalse\nfalse\ntrue\ntrue\nfalse\n",
            "0\n1\n1\n0\n",
            "10\n30\n30\n1\n20\n40\n50\n9\n10\n30\n30\n1\n20\n40\n50\n9\n",
            "48\n48\n48\n-8\n-8\n-8\n15\n15\n15\n1\n1\n1\n3\n3\n3\n",
            "40\n42949672960\n-6\n4\n12\n",
            "-5\n2147483647\n-2147483648\n2147483648\n"
        ),
        // `threadBranches`: branches on items 0 (7), 2's second word (0) and
        // 3 (99), loaded through fs.
        "thread-branches" => "1\n0\n1\n",
        // `threadLoads`: item 1's second word, item 0 twice, item 3, and the
        // branch past the load at -2^31.
        "thread-loads" => "13\n14\n99\n5\n",
        "bits" => concat!(
            // & | << << >> >>> /u %u /u: 12 & 10, 12 | 10, 1 << 63, 3 << 65,
            // -16 >> 2, -16 >>> 60, -1 /u 2, -1 %u 10, 7 /u 2.
            "8\n14\n-9223372036854775808\n6\n-4\n15\n9223372036854775807\n5\n3\n",
            // rotl by constants: 0x8000_0000_0000_0001 by 1, 1 by 63,
            // 0xffff_ffff by 32, -16 by 0, 1 by 65 (mod 64, 1).
            "3\n-9223372036854775808\n-4294967296\n-16\n2\n",
            // rotl32 by constants, the low 32 bits rotated and the high 32
            // cleared: 0x8000_0001 by 1, 1 by 31, -1 by 4, 0x1_2345_6789
            // by 8 (0x4567_8923), -16 by 0 (0xffff_fff0), 1 by 33 (mod 32,
            // 1).
            "3\n2147483648\n4294967295\n1164413219\n4294967280\n2\n",
            // The same ops by a count in a value: 3 << 4, -64 >> 3,
            // -1 >>> 60, rotl 0x8000_0000_0000_0001 by 1, 1 by 64 (0) and
            // 1 by -1 (63); rotl32 0x8000_0001 by 1, 1 by 32 (0), 1 by -1
            // (31) and -16 by 0.
            "48\n-8\n15\n3\n1\n-9223372036854775808\n",
            "3\n1\n2147483648\n4294967280\n",
            // 1 <u -1, 1 < -1, -1 >=u 1, 5 <=u 5, 0 >u -1.
            "true\nfalse\ntrue\ntrue\nfalse\n",
            // zx8 and sx8 of 0x1_0000_00ff, zx16 of -1, sx16 of 0x8000, zx32
            // of -1, sx32 of 0x8000_0000.
            "255\n-1\n65535\n-32768\n4294967295\n-2147483648\n",
            // ctz, then clz, of 0, 1, 12, int's minimum, -1 and 2^32, each
            // as a constant and then from a value: 64 for 0.
            "64\n64\n0\n0\n2\n2\n63\n63\n0\n0\n32\n32\n",
            "64\n64\n63\n63\n60\n60\n0\n0\n0\n0\n31\n31\n",
            // ctznz, of the same numbers but 0, as a constant and from a value.
            "0\n0\n2\n2\n63\n63\n0\n0\n32\n32\n"
        ),
        "memory" => concat!(
            // The area is zeros each time; the count survives the stores.
            "0\n0\n2\n",
            // -1 with 0x1234 in its low 2 bytes: 8 bytes, byte 1, byte 0
            // signed, bytes 2-3 signed and not, bytes 0-3 signed and not.
            "-60876\n18\n52\n-1\n65535\n-60876\n4294906420\n",
            // Byte 7 becomes 0x7f; word 1's low 4 bytes become -2.
            "9223372036854714932\n4294967294\n",
            // The same word, then word 1 written, through an offset of 2^33.
            "9223372036854714932\n77\n",
            // Both data items on 16 bytes; the table's byte 3 and its second
            // 8 bytes, 0x100f0e0d0c0b0a09; the cell, written.
            "0\n0\n4\n1157159078456920585\n42\n",
            // CompareSwap 42 to 7, LoadAcquire, CompareSwap 42 to 9 (fails),
            // StoreRelease 99, LoadAcquire.
            "true\n7\nfalse\n99\n",
            // The cell -1: acquiring loads of 1, 2 and 4 bytes.
            "255\n65535\n4294967295\n",
            // Its low 2 bytes 0x1234: loads of 1, 2, 4 and 8 bytes.
            "52\n4660\n4294906420\n-60876\n",
            // CompareSwap of 2 bytes, 0x1234 to 0x5678, each with a 1 above
            // them that plays no part; the 2 bytes. Then of 1 byte, 0x78 to
            // 1 (expected 0x5678, whose low byte it is); the 4 bytes,
            // 0xffff5601. Then of 4 bytes, 0x5601 (fails).
            "true\n22136\ntrue\n4294923777\nfalse\n",
            // swap of 4 bytes to 0x11223344, old 0xffff5601; + 0xff to the
            // byte 0x44 with a 1 above it, and - 0x100 from the 2 bytes
            // 0x3343 with a 1 above it, which wrap in their bytes; + -1 to
            // the 4 bytes 0x11223243; - -1 from the 8, 0xffffffff11223242;
            // swap to 5.
            "4294923777\n68\n13123\n287453763\n-4007513534\n-4007513533\n",
            // A releasing store of 0x1ff's low byte, then of -2's low 4
            // bytes, each read back whole; swap of 1 byte to 0x1ab, old
            // 0xfe; of 2 bytes to 0x10002, old 0xffab; + 0xffff to the 2
            // bytes 0x0002; + 2^32 to the 8, 0xffff0001; - 2 from the byte
            // 0x01; - 0x100 from the 4 bytes 0xffff00ff; the cell.
            "255\n4294967294\n254\n65451\n2\n4294901761\n1\n4294902015\n8589869055\n",
            // The table copied into the area; the call through an address;
            // the area again after it.
            "1\n36\n1157159078456920585\n"
        ),
        "system" => concat!(
            // A page from mmap, its last word written and read; munmap.
            "42\n0\n",
            // write of the data item, then what it returned; getpid > 0.
            "bytes\n6\ntrue\n",
            // PrintBytes of the item's first 5 bytes, then its line feed.
            "bytes\n"
        ),
        // seven(1, ..., 7), then main's value across the call.
        "aligned" => "28\n5\n",
        // `Asm` ops: write of the data item, then what it returned;
        // getpid > 0; 7 into a register a call keeps and back.
        "asm" => "bytes\n6\ntrue\n7\n",
        // The scan loop's `asm` forms: the sum of "bytes\n", then -3 from a
        // scaled index, complemented, shifted and added to (17); 7
        // complemented through a register a call keeps, with its `clobber`
        // line (-8); the table at displacements with an index (x86_64: 7 +
        // 255 + 255 + 7).
        "asm-forms" => "561\n17\n-8\n524\n",
        // The counting block with local labels, from 0 and from 5; then 1
        // before the task switch, 2 on the new stack, 3 back on main's.
        "tasks" => "101\n6\n1\n2\n3\n",
        "floats" => concat!(
            // float64 1.5 + 2.25, 0.1 + 0.2, 1 / 3, 1 / 0, 2 - 3.5, 1e308 * 10,
            // and two NaNs added: the first's bits.
            "4615626668101337088\n4599075939470750516\n4599676419421066581\n",
            "9218868437227405312\n-4613937818241073152\n9218868437227405312\n",
            "9221120237041090561\n",
            // float32 1.5 + 2.25, 0.1 + 0.2, 1 / 3, 2 - 3.5.
            "1081081856\n1050253722\n1051372203\n3217031168\n",
            // 1 < 2, 2 < 1, NaN < 1, NaN == NaN, NaN != NaN, 1 == 1, -0 == 0,
            // 1 <= 1, NaN >= 1, 2 > 1, 1 != 1, 2 >= 1, 1 > NaN; float32 1.5 <
            // 2.5, NaN == NaN, 1.5 >= 2.5.
            "true\nfalse\nfalse\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\n",
            "true\nfalse\nfalse\n",
            // sqrt of 2.0 and of 2.0 as float32; 0.1 widened and narrowed.
            "4609047870845172685\n1068827891\n4591870180174331904\n1036831949\n",
            // -3, 2^53 + 1 and 2^24 + 1 rounded; 2^64 - 1 and 2^63 + 1025 as
            // unsigned, to float64 and float32 (2^63 + 2^39 + 1 for float32).
            "-4609434218613702656\n4845873199050653696\n1266679808\n",
            "4895412794951729152\n4890909195324358657\n1602224128\n1593835521\n",
            // To int: 2.9, -2.9, 1e19, -1e19, NaN, inf, 2^63, -2^63; float32
            // 3.5, NaN, 1e19.
            "2\n-2\n9223372036854775807\n-9223372036854775808\n0\n",
            "9223372036854775807\n9223372036854775807\n-9223372036854775808\n",
            "3\n0\n9223372036854775807\n",
            // To uint64, printed as int: 2.9, -2.9, 1.8e19, 1e20, NaN, -0.5,
            // -inf, 2^63; float32 1e19, inf.
            "2\n0\n-432345564227567616\n-1\n0\n0\n0\n-9223372036854775808\n",
            "-8446744093203103744\n-1\n"
        ),
        // A checked entry's test (`StackCheck`): the body's weighed sum, or
        // the slow path's, 1,000,000 more, as compiler/codegen/tests lists
        // the calls. Then each of five bounds at its two edges: room of
        // exactly the bound takes the slow path, and one byte more runs
        // the body. `stack-check-far` the same, with the worker word past
        // 40 KiB of thread-locals, which arm64 reads through x17.
        "stack-check" | "stack-check-far" => concat!(
            "385\n385\n1000385\n385\n1000385\n385\n385\n1000385\n",
            "1000385\n385\n1000385\n385\n1000385\n385\n1000385\n385\n1000385\n385\n"
        ),
        "threads" | "inline-threads" => concat!(
            // Items 0, 1 (two words) and 3 as they start; then, after 42,
            // -5 and 100 are written, their sum, read by another function,
            // and again by a third, whose each load reads its item through
            // fs on x86_64.
            "7\n11\n13\n99\n137\n137\n",
            // The items again; item 1 is 8 bytes and item 3 4120 bytes past
            // item 0; each is on 8 bytes.
            "42\n11\n-5\n100\ntrue\ntrue\n0\n"
        ),
        // Every count from 0 to 80 copied down by every distance from 1 to
        // 80 within one buffer, as a constant and in a value: no trial's
        // bytes differ from a copy of one byte at a time.
        "overlaps" => "0\n0\n",
        // Every length and start `equalities` tries gives what it must (0
        // wrong), 0 bytes are equal, and 16 that differ in the last are not.
        "equal-bytes" => "0\n1\n0\n",
        // No load past either end of a page with nothing mapped beside it.
        "equal-guarded" => "0\n",
        "copies" => concat!(
            // Constant counts 0, 1, 7, 8, 9, 15, 255, 256 and 257: each
            // copied byte right, and each byte past them untouched.
            "-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n",
            // Counts 0, 37 and 257 in a value, then 7, 8, 24, 31, 32, 33,
            // 39, 40, 63, 64, 65, 100 and 288, each side of the loop's
            // 32-byte blocks and its words.
            "-1\n-1\n-1\n",
            "-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n",
            // 9, 13, 256, 64, 100 and 287 bytes down by 3, 3, 5, 16, 17
            // and 1 within one buffer, constant and not.
            "-1\n-1\n-1\n-1\n-1\n-1\n",
            "-1\n-1\n-1\n-1\n-1\n-1\n",
            // Areas of 32, 33, 63, 64, 65, 3, 1 and 0 words are zeros on
            // each of two passes, and the nine words around them keep their
            // -1.
            "0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n",
            "-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n-1\n"
        ),
        // clamp(-5), clamp(50), clamp(500).
        "inline-returns" => "0\n50\n100\n",
        // A call that keeps writes no result, inlined or not: main's 7.
        "inline-keeps" => "7\n",
        // An mmap of 2^60 bytes: ENOMEM (wasm32 only).
        "huge-map" => "-12\n",
        // A frame word through a base 2^31 - 1 below it and the offset
        // back (wasm32 only).
        "far-offsets" => "42\n43\n",
        // The wasm32 target's control flow (wasm32 only): nested loops summing
        // i * j below 3; adjacent labels; crossing forward spans; a jump into a
        // loop's middle counting to 3; two crossing loops.
        "flow-nested" => "9\n",
        "flow-adjacent" => "5\n",
        "flow-crossing-forward" => "1\n",
        "flow-middle-entry" => "3\n",
        "flow-crossing-loops" => "2\n5\n",
        // A loop's two exits from blocks past its head: the first taken at
        // i = 3, then the second at i = 4; the fall-through of an elided
        // jump; 600 forward jumps, none adding. Then a loop's early exit
        // to a farther label, taken at i = 3, and its later exit to a
        // nearer one, taken at i = 4, whose target adds 10.
        "flow-break-first" => "1\n3\n",
        "flow-break-second" => "2\n4\n",
        "flow-break-far" => "1\n3\n",
        "flow-break-near" => "12\n4\n",
        "flow-fall" => "1\n",
        "flow-wide" => "0\n",
        // write(2) and getrandom(2) at the edges of memory: EFAULT four
        // times, then across memory's end, then 4 bytes ending there, then
        // no bytes at 2^40 twice (wasm32 only).
        "sys-lengths" => "-14\n-14\n-14\n-14\n-14\n4\n0\n0\n",
        // sub(3, 7); sub(7, 3) into main's 7; main's 3 untouched by sub's
        // writes; twice(3) in place; main's 4.
        "inline-params" => "-4\n4\n3\n6\n4\n",
        // x = pick(x, x) from 7, twice: 7 + 7, then 14 (not below 10);
        // pick(3, 14); main's 3 untouched.
        "inline-args" => "14\n14\n17\n3\n",
        // outer(5) = 50 + 60, outer(-3) = 30 + 20.
        "inline-nested" => "110\n50\n",
        // rotr(x, 14), rotr(x, 18) and rotr(x, 64), which is x, for x
        // 0x0123456789abcdef.
        "inline-literals" => "4016089971707225775\n-901915881375145366\n81985529216486895\n",
        // No literal call's result differs from the same call's with values,
        // and the sum of the literal calls' results is the same with no
        // copy folded (`-off`): the fold's evaluator gives what each
        // target's instructions give.
        "inline-literal-ops" => "0\n7975988854093253951\n",
        // -7 / 2, -7 % 2, -1 /u 2, -1 %u 10, max +sat 1, min -sat 1,
        // 1 rotl 65, 3 << 65, -16 >> 64, -1 >>> -1 and 1 << -1, each count
        // mod 64; the overflow flags of max add 1, min sub 1, 3 mul -4 and
        // max mul 2; not 1; the bits of 1.5 + 2.25 = 3.75 and -0.0 * 1.0 =
        // -0.0; 1.5 < 2.25; the bits of sqrt(4.0) = 2.0; and NaN to int, 0.
        "inline-literals-kept" => concat!(
            "-3\n-1\n9223372036854775807\n5\n9223372036854775807\n-9223372036854775808\n2\n6\n-16\n1\n",
            "-9223372036854775808\n1\n1\n0\n1\n0\n4615626668101337088\n-9223372036854775808\n1\n",
            "4611686018427387904\n0\n"
        ),
        // rewritten(7, 9) and rewritten(max, 9).
        "inline-literals-rewrite" => "118\n-2305843009213692916\n",
        "inline-noinline" => "21\n22\n",
        // fact(5), even(7).
        "inline-recursive" => "120\n0\n",
        // stub(5) prints p's 15 and gives 16 + 5; stub(1000) prints 3000
        // and gives 3001 + 1000; outer(7) prints 21 and gives (22 + 7) * 2;
        // then main's 1000, which no copy overwrote.
        "inline-stubs" | "inline-stubs-sites" | "inline-stubs-site" | "inline-stubs-asm" => {
            "15\n21\n3000\n4001\n21\n58\n1000\n"
        }
        // stub(5) as above; wide(4, 5) prints p's 3 * 4 + 5 - 1 and gives
        // (17 + 5) * 4 - 5; wide(1000, 3) prints 3002 and gives (3003 + 3)
        // * 1000 - 3; then main's 1000. Under `--regalloc off` (`.off`), a
        // copy of `wide` whose `y` were past `main`'s `Enter.kept` would
        // read it from the red zone that the call of `p` writes.
        "inline-stubs-wide" => "15\n21\n16\n83\n3002\n3005997\n1000\n",
        // Each leaf's result: 103 * 4; max * 2 overflows; -2 + 65534; the
        // atomics' 0 + 10 + 700 + 12000; the copied word; EBADF; 10 * 7 +
        // 1; function 7's address; data item 0; 5 * 3 in a loop. Then main's
        // eight values, which no leaf's values overwrote.
        "inline-ops" => concat!(
            "412\n-1\n65532\n12710\n-2\n-9\n71\ntrue\n42\n15\n",
            "100\n101\n102\n103\n104\n105\n106\n107\n"
        ),
        _ => panic!("no expected output for {name}"),
    }
}

/// What each arm64 program prints: as `expected`, except for the
/// architecture-specific outputs of `asm-forms`, `kept` and `keeps`.
fn arm64_expected(name: &str) -> &'static str {
    match name {
        // As x86_64's, but the fourth block reads two words, 7 + -3.
        "asm-forms" => "561\n17\n-8\n4\n",
        "kept" => concat!(
            "11\n22\n33\n44\n55\n66\n77\n88\n99\n110\n304\n",
            "12\n23\n34\n45\n56\n67\n78\n89\n100\n111\n"
        ),
        // Thirteen values, which with the counter fill x2 to x15
        // (callee_saved.lsc, `keeping`).
        "keeps" => "9282\n",
        _ => expected(name),
    }
}

/// One program header of an ELF64 file.
struct Header {
    kind: u32,
    offset: u64,
    addr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
}

/// The program headers of the ELF64 file `bytes`.
fn headers(bytes: &[u8]) -> Vec<Header> {
    let u16_at = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let first = usize::try_from(u64_at(32)).unwrap();
    (0..usize::from(u16_at(56)))
        .map(|i| first + i * 56)
        .map(|at| Header {
            kind: u32_at(at),
            offset: u64_at(at + 8),
            addr: u64_at(at + 16),
            filesz: u64_at(at + 32),
            memsz: u64_at(at + 40),
            align: u64_at(at + 48),
        })
        .collect()
}

/// `threads`, and `inline-threads` with its leaf inlined and not, on each
/// target, has five program headers: PT_PHDR first, as the gABI asks, over
/// the 280 bytes of headers at 0x400040; the two PT_LOADs; PT_TLS, on 16
/// bytes inside the data, whose image is the four items as they start (7;
/// 11 and 13; 4096 zeros; 99), 4128 bytes; and PT_GNU_STACK. So do the
/// other programs with thread-locals, `stack-check-far`'s third item
/// 40,960 zeros, so 40,992 bytes. Every other program has three, and
/// neither of the new ones.
#[test]
fn only_thread_locals_add_pt_phdr_and_pt_tls() {
    const PT_LOAD: u32 = 1;
    const PT_PHDR: u32 = 6;
    const PT_TLS: u32 = 7;
    const PT_GNU_STACK: u32 = 0x6474e551;
    let (directory, _) = written();
    for name in PROGRAMS {
        for file in [name.to_string(), format!("{name}.arm64")] {
            let bytes = std::fs::read(directory.join(&file)).unwrap();
            let found = headers(&bytes);
            let kinds: Vec<u32> = found.iter().map(|header| header.kind).collect();
            if ![
                "threads",
                "thread-branches",
                "thread-loads",
                "stack-check",
                "stack-check-far",
                "inline-threads",
                "inline-threads-off",
            ]
            .contains(&name)
            {
                assert_eq!(kinds, [PT_LOAD, PT_LOAD, PT_GNU_STACK], "{file}");
                continue;
            }
            assert_eq!(kinds, [PT_PHDR, PT_LOAD, PT_LOAD, PT_TLS, PT_GNU_STACK], "{file}");
            let (phdr, data, tls) = (&found[0], &found[2], &found[3]);
            assert_eq!(
                (phdr.offset, phdr.addr, phdr.filesz, phdr.memsz, phdr.align),
                (64, 0x400040, 280, 280, 8),
                "{file}"
            );
            let size = if name == "stack-check-far" { 40992 } else { 4128 };
            assert_eq!((tls.filesz, tls.memsz, tls.align, tls.addr % 16), (size, size, 16, 0), "{file}");
            assert_eq!(tls.addr - data.addr, tls.offset - data.offset, "{file}");
            assert!(
                tls.offset >= data.offset && tls.offset + tls.filesz <= data.offset + data.filesz,
                "{file}"
            );
            let start = usize::try_from(tls.offset).unwrap();
            let size = usize::try_from(size).unwrap();
            let image = &bytes[start..start + size];
            let word = |at: usize| u64::from_le_bytes(image[at..at + 8].try_into().unwrap());
            assert_eq!([word(0), word(8), word(16), word(size - 8)], [7, 11, 13, 99], "{file}");
            assert!(image[24..size - 8].iter().all(|&byte| byte == 0), "{file}");
        }
    }
}

/// What needs an x86_64 Linux machine: running the executables.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn each_x86_64_program_prints_what_it_should() {
    let (directory, _) = written();
    for name in x86_executables() {
        let output = Command::new(directory.join(&name)).output().unwrap();
        let stdout = String::from_utf8(succeeded(&name, output)).unwrap();
        assert_eq!(stdout, expected(&name), "{name}");
    }
}

/// The random programs compiler/codegen/tests writes (`callee_saved.lsc`,
/// `randomProgram`): random functions of every op kind but floats,
/// threads and system calls, with branches, some on the `Compare` or
/// `Checked` just before them, loops, calls and values live across them,
/// stores of 1 to 8 bytes and atomics on frame words, constants at the
/// edges of 32 and 64 bits, returns from inside a branch, values that no
/// call-like op is between the write and the read of (`Enter.kept`), and a
/// function that writes junk into every register a value may be in. Each
/// seed's x86_64 and arm64 programs make the same draws and differ only in
/// their `asm` lines.
const RANDOM_PROGRAMS: usize = 32;

/// `random.txt` or `random.arm64.txt`: a line for each random program with
/// how many webs its `main` has, how many are in registers and how many in
/// registers a call keeps, then how many webs of all its functions are in
/// the registers that were each op's scratch before the two-address forms
/// (`Saving.freed`: rcx and rdx on x86_64, x2 to x4 on arm64). `main`'s six values span every
/// call, so at least `kept` of them are in those; and at least `freed`
/// webs of the 32 programs are in the scratch registers given out.
fn check_random_facts(directory: &std::path::Path, file: &str, kept: usize, freed: usize) {
    let facts = std::fs::read_to_string(directory.join(file)).unwrap();
    assert_eq!(facts.lines().count(), RANDOM_PROGRAMS, "{file}: {facts}");
    let mut in_freed = 0;
    for line in facts.lines() {
        let count = |n: usize| -> usize {
            line.split(", ").nth(n).and_then(|part| part.split(' ').next()).unwrap().parse().unwrap()
        };
        assert!(count(2) >= kept, "{file}: {line}");
        in_freed += count(3);
    }
    assert!(in_freed >= freed, "{file}: {in_freed} webs in the freed registers, under {freed}: {facts}");
}

/// Each random program prints the same with the register allocator as
/// without it: a line for each of its six calls, then `main`'s six values.
/// Five of `main`'s webs, at
/// least, are in rbx and r12 to r15.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn random_programs_print_the_same_with_the_allocator_and_without_it() {
    let (directory, _) = written();
    check_random_facts(directory, "random.txt", 5, 100);
    for n in 0..RANDOM_PROGRAMS {
        let name = format!("random-{n}");
        let on = succeeded(&name, Command::new(directory.join(&name)).output().unwrap());
        let off_name = format!("{name}.off");
        let off = succeeded(&off_name, Command::new(directory.join(&off_name)).output().unwrap());
        let on = String::from_utf8(on).unwrap();
        assert_eq!(on, String::from_utf8(off).unwrap(), "{name}");
        assert_eq!(on.lines().count(), 12, "{name}: {on}");
    }
}

/// Runs arm64 Linux executable `file` of `directory`, natively or through
/// QEMU where binfmt_misc hands it arm64 code; null where the kernel
/// refuses arm64 code (ENOEXEC, os error 8), unless `LSC_ARM64_RUNS` is
/// set, as on a build host, where that fails, as any other error does.
#[cfg(target_os = "linux")]
fn run_arm64(directory: &std::path::Path, file: &str) -> Option<Output> {
    match Command::new(directory.join(file)).output() {
        Ok(output) => Some(output),
        Err(error) if error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none() => {
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            None
        }
        Err(error) => panic!("running {file}: {error}"),
    }
}

/// The arm64 random programs (`random-<n>.arm64`), where arm64 code runs,
/// as `run_arm64` says: each prints the same with the allocator as without
/// it, and, on x86_64, as its seed's x86_64 program, without the allocator.
/// `main`'s six
/// values are in x19 to x28, and at least 100 webs of the 32 programs in
/// x2 to x4.
#[cfg(target_os = "linux")]
#[test]
fn arm64_random_programs_print_the_same_with_the_allocator_and_without_it() {
    let (directory, _) = written();
    check_random_facts(directory, "random.arm64.txt", 6, 100);
    for n in 0..RANDOM_PROGRAMS {
        let name = format!("random-{n}.arm64");
        let Some(on) = run_arm64(directory, &name) else { return };
        let on = String::from_utf8(succeeded(&name, on)).unwrap();
        let off_name = format!("{name}.off");
        let off = run_arm64(directory, &off_name).unwrap();
        assert_eq!(on, String::from_utf8(succeeded(&off_name, off)).unwrap(), "{name}");
        assert_eq!(on.lines().count(), 12, "{name}: {on}");
        if cfg!(target_arch = "x86_64") {
            let x86 = format!("random-{n}.off");
            let x86_output = succeeded(&x86, Command::new(directory.join(&x86)).output().unwrap());
            assert_eq!(on, String::from_utf8(x86_output).unwrap(), "{name} against {x86}");
        }
    }
}

/// Each arm64 executable, with the allocator and without it, prints what
/// it should, where arm64 code runs (`run_arm64`).
#[cfg(target_os = "linux")]
#[test]
fn each_arm64_program_prints_what_it_should() {
    let (directory, _) = written();
    for (file, name) in arm64_executables() {
        let Some(output) = run_arm64(directory, &file) else { return };
        let stdout = String::from_utf8(succeeded(&file, output)).unwrap();
        assert_eq!(stdout, arm64_expected(name), "{file}");
    }
}

/// The programs compiler/codegen/tests writes as wasm32 modules too
/// (`<name>.wasm`): each that holds no code of one
/// machine's own, and the inlining programs as they are. The two
/// `budget-` programs are not among them: V8 takes up to 99 s to compile
/// `budget-nodes`' one function of 5,001 blocks (node 22, a build host, Nov 13),
/// and runs out of memory on `budget-words`', both measured on the
/// dispatch loop, which each still gets: their jump targets pass the
/// stackifier's 512 (compiler/codegen/target_wasm32.lsc, `planLimit`).
const WASM_PROGRAMS: [&str; 42] = [
    "flow-break-first",
    "flow-break-second",
    "flow-break-far",
    "flow-break-near",
    "flow-fall",
    "flow-wide",
    "flow-nested",
    "flow-adjacent",
    "flow-crossing-forward",
    "flow-middle-entry",
    "flow-crossing-loops",
    "huge-map",
    "far-offsets",
    "sys-lengths",
    "arguments",
    "limits",
    "in-place",
    "zx32-fused",
    "bits",
    "fused-flags",
    "divisions",
    "signed-divisions",
    "constant-divisions",
    "saturations",
    "aligned",
    "memory",
    "floats",
    "threads",
    "copies",
    "overlaps",
    "equal-bytes",
    "inline-returns",
    "inline-keeps",
    "inline-params",
    "inline-args",
    "inline-nested",
    "inline-literals",
    "inline-literal-ops",
    "inline-literals-kept",
    "inline-literals-rewrite",
    "inline-noinline",
    "inline-recursive",
];

/// Whether `node` runs here: a `node` that isn't there skips the wasm32
/// tests off CI and fails them with `CI` set; any other failure to start it
/// fails them.
fn node_available() -> bool {
    match Command::new("node").arg("--version").output() {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
            eprintln!("compiler_codegen: `node` is not on PATH, so the wasm32 modules are skipped");
            false
        }
        Err(error) => panic!("`node --version` did not start: {error}"),
    }
}

/// `node <host> <module>`'s output, under tests/cpu_limit's limit on CPU
/// time, which a loaded host does not trip, so a module that loops for
/// good stops its test.
fn node_within(host: &std::path::Path, module: &std::path::Path) -> Output {
    cpu_limit::run(Command::new("node").arg(host).arg(module), std::time::Duration::from_secs(20))
        .unwrap_or_else(|error| panic!("{}: {error}", module.display()))
}

/// Each wasm32 module prints under node what the program prints natively,
/// and the target refused none of them (`wasm.txt`). Skipped where `node`
/// is not on PATH, except on CI.
#[test]
fn each_wasm32_module_prints_what_it_should() {
    if !node_available() {
        return;
    }
    let (directory, _) = written();
    // The target refuses `huge-frame`, whose 4 GiB frame would wrap, and the
    // two lsc bugs `bad-arity` and `bad-value`, and nothing else.
    let refused = std::fs::read_to_string(directory.join("wasm.txt")).unwrap();
    let lines: Vec<&str> = refused.lines().collect();
    assert_eq!(lines.len(), 3, "the wasm32 target's refusals: {refused}");
    assert!(
        lines[0].contains("huge-frame.wasm: ")
            && lines[0].contains("a frame of 4294967312 bytes, more than the shadow stack"),
        "{refused}"
    );
    assert!(
        lines[1].contains("bad-arity.wasm: ")
            && lines[1].contains("called function 1 with 1 arguments in function 0, where it takes 2"),
        "{refused}"
    );
    assert!(
        lines[2].contains("bad-value.wasm: ")
            && lines[2].contains("named value 5 in function 0, which has 2"),
        "{refused}"
    );
    let host = root().join("tests/wasm/host.mjs");
    for name in WASM_PROGRAMS {
        let module = directory.join(format!("{name}.wasm"));
        let output = node_within(&host, &module);
        let stdout = String::from_utf8(succeeded(&format!("{name}.wasm"), output)).unwrap();
        assert_eq!(stdout, expected(name), "{name}.wasm");
    }
}

/// A caller's negative to `wasm.uleb`, here a load's memory offset of -1,
/// makes a module the engine refuses at load (`negative-offset.wasm`),
/// never one that loads with the valid offset 2^32 - 1.
#[test]
fn a_negative_leb_makes_a_module_that_does_not_load() {
    if !node_available() {
        return;
    }
    let (directory, _) = written();
    let host = root().join("tests/wasm/host.mjs");
    let output = node_within(&host, &directory.join("negative-offset.wasm"));
    assert_eq!(output.status.code(), Some(125), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("host.mjs: the module did not load: "));
}

/// The functions of a wasm module's code section that hold the dispatch
/// loop's header, `block`, `local.get <pc>`, `br_table` (02 40 20 xx 0e),
/// which only the dispatch path writes, and the count of all functions.
/// The pattern takes `pc`'s index as one LEB128 byte, so it finds the
/// header only where that local's index is below 128, as in every program
/// these tests build.
fn dispatch_functions(module: &[u8]) -> (usize, usize) {
    fn uleb(bytes: &[u8], mut at: usize) -> (usize, usize) {
        let (mut n, mut shift) = (0usize, 0);
        loop {
            let b = bytes[at];
            at += 1;
            n |= usize::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                return (n, at);
            }
        }
    }
    let (mut at, mut dispatch, mut all) = (8, 0, 0);
    while at < module.len() {
        let id = module[at];
        let (size, start) = uleb(module, at + 1);
        if id == 10 {
            let (count, mut p) = uleb(module, start);
            for _ in 0..count {
                let (len, body_at) = uleb(module, p);
                let body = &module[body_at..body_at + len];
                all += 1;
                if body.windows(5).any(|w| w[0] == 0x02 && w[1] == 0x40 && w[2] == 0x20 && w[4] == 0x0e) {
                    dispatch += 1;
                }
                p = body_at + len;
            }
        }
        at = start + size;
    }
    (dispatch, all)
}

/// The wasm32 target writes a function whose jumps nest as `block` and
/// `loop` with no dispatch loop (`flow-nested`, `flow-adjacent`,
/// `flow-fall`, `flow-crossing-forward`, and `flow-break-first` and
/// `-second`, whose exits' `block` moves out to the loop's start, as do
/// `flow-break-far` and `-near`'s, the later of which crosses the loop
/// from inside it), and
/// keeps the dispatch loop for one whose jumps don't (`flow-middle-entry`,
/// a jump into a loop's middle, and `flow-crossing-loops`) or that has
/// more jump targets than the planner takes (`flow-wide`, 600). Each module
/// holds the program's function and the target's own routines, which have
/// no labels.
#[test]
fn wasm32_nests_what_nests_and_dispatches_the_rest() {
    let (directory, _) = written();
    for (name, dispatched) in [
        ("flow-nested", 0),
        ("flow-adjacent", 0),
        ("flow-crossing-forward", 0),
        ("flow-middle-entry", 1),
        ("flow-crossing-loops", 1),
        ("flow-break-first", 0),
        ("flow-break-second", 0),
        ("flow-break-far", 0),
        ("flow-break-near", 0),
        ("flow-fall", 0),
        ("flow-wide", 1),
    ] {
        let module = std::fs::read(directory.join(format!("{name}.wasm"))).unwrap();
        let (dispatch, all) = dispatch_functions(&module);
        assert!(all > 1, "{name}: {all} functions");
        assert_eq!(dispatch, dispatched, "{name}: functions with the dispatch loop");
    }
}

/// A wasm32 module traps at exit(2) and exit_group(2), which never return,
/// rather than run on: `exit-60` and `exit-231` print 7 after the call,
/// and nothing is printed.
#[test]
fn wasm32_exit_calls_trap() {
    if !node_available() {
        return;
    }
    let (directory, _) = written();
    let host = root().join("tests/wasm/host.mjs");
    for name in ["exit-60", "exit-231"] {
        let output = node_within(&host, &directory.join(format!("{name}.wasm")));
        assert_eq!(output.status.code(), Some(134), "{name}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{name}");
        assert!(
            String::from_utf8_lossy(&output.stderr).starts_with("host.mjs: the module trapped: "),
            "{name}"
        );
    }
}

/// rsp is 16-byte aligned at every call: each frame that `Enter` makes, and
/// each helper's, is a multiple of 16 bytes below the saved rbp and the
/// return address. `aligned`'s `main` has an odd count of words, two values
/// and one stack argument, so its frame rounds up. Read with objdump, which
/// CI has; elsewhere the test is skipped without it.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn every_frame_keeps_rsp_16_byte_aligned() {
    let found = Command::new("objdump").arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(found || std::env::var_os("CI").is_none(), "`objdump` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping the frame check: `objdump` is not on PATH");
        return;
    }
    let (directory, _) = written();
    for name in x86_executables() {
        let output =
            Command::new("objdump").args(["-d", "-M", "intel"]).arg(directory.join(&name)).output().unwrap();
        let listing = String::from_utf8(succeeded("objdump", output)).unwrap();
        let frames: Vec<u64> = listing
            .lines()
            .filter_map(|line| line.split("sub    rsp,0x").nth(1))
            .map(|hex| u64::from_str_radix(hex.trim(), 16).unwrap())
            .collect();
        assert!(!frames.is_empty(), "{name}: no frame in:\n{listing}");
        for frame in frames {
            assert_eq!(frame % 16, 0, "{name}: a frame of {frame:#x} bytes");
        }
    }
}

/// A division by a constant divides with no divide instruction but by -1 and
/// by `int`'s minimum (compiler/codegen/divide.lsc, `divisorOf`), on both
/// native targets, with the allocator and without it. `constant-divisions`
/// keeps 10 such signed divides, and `PrintInt`'s helper divides by 10 with
/// one more; no unsigned one is left. x86_64's code is read with objdump,
/// as the frame check reads it; arm64's as its 4-byte words, which is all
/// that program's image holds past its headers: `sdiv` and `udiv` of 64 bits.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn x86_64_divides_by_a_constant_without_a_divide() {
    let found = Command::new("objdump").arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(found || std::env::var_os("CI").is_none(), "`objdump` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping the divide check: `objdump` is not on PATH");
        return;
    }
    let (directory, _) = written();
    for name in ["constant-divisions", "constant-divisions.off"] {
        let output = Command::new("objdump")
            .args(["-d", "-M", "intel", "--no-show-raw-insn"])
            .arg(directory.join(name))
            .output()
            .unwrap();
        let text = String::from_utf8(succeeded("objdump", output)).unwrap();
        let count = |wanted: &str| {
            text.lines()
                .filter_map(|line| line.split('\t').nth(1))
                .filter(|insn| insn.split_whitespace().next() == Some(wanted))
                .count()
        };
        assert_eq!(count("idiv"), 11, "{name}: the signed divides");
        assert_eq!(count("div"), 0, "{name}: the unsigned divides");
    }
}

/// arm64's half of `x86_64_divides_by_a_constant_without_a_divide`.
#[test]
fn arm64_divides_by_a_constant_without_a_divide() {
    let (directory, _) = written();
    for name in ["constant-divisions.arm64", "constant-divisions.arm64.off"] {
        let image = std::fs::read(directory.join(name)).unwrap();
        let words: Vec<u32> = image.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
        let sdiv = words.iter().filter(|&&w| w & 0xFFE0_FC00 == 0x9AC0_0C00).count();
        let udiv = words.iter().filter(|&&w| w & 0xFFE0_FC00 == 0x9AC0_0800).count();
        assert_eq!(sdiv, 11, "{name}: the signed divides");
        assert_eq!(udiv, 0, "{name}: the unsigned divides");
    }
}

/// The x86_64 emitter's short forms (compiler/codegen/target_x86_64.lsc)
/// show in the code, read with objdump as the frame check reads it, so a
/// rewrite that stops firing fails here even where the output stays right:
/// 1. `fused-flags`: no compare loads a constant into rax to compare it
///    (`mirrored`); a `cmov` takes the flags of the `cmp` before it, with
///    no `test` (`Select`, `fusedCc`); and a shift by a value shifts in a
///    register other than rax (`emitShiftBy`).
/// 2. `fused-flags.off`, with every value in its slot: a constant goes into
///    a slot as an immediate (`Copy`), and a product by 2^k is `shl`
///    (`emitArithIn`).
/// 3. `thread-branches`: each branch on a thread item compares it in
///    memory (`fsTested`, `testCond`); without the allocator, none does.
/// 4. `thread-loads`: only its function 1's load, whose address
///    only it reads, is one `mov` from fs at the item's displacement
///    (`threadLoad`); an address read again, a label between, and a sum
///    past int32 each keep the address's `mov r, fs:[0]`, so the build
///    with the allocator has one such `mov` fewer than the build without
///    it, which has no load at a displacement.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn x86_64_short_forms_show_in_the_code() {
    let found = Command::new("objdump").arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(found || std::env::var_os("CI").is_none(), "`objdump` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping the short-form check: `objdump` is not on PATH");
        return;
    }
    let (directory, _) = written();
    // Each instruction as (mnemonic, operands), in order.
    let listing = |name: &str| -> Vec<(String, String)> {
        let output = Command::new("objdump")
            .args(["-d", "-M", "intel", "--no-show-raw-insn"])
            .arg(directory.join(name))
            .output()
            .unwrap();
        let text = String::from_utf8(succeeded("objdump", output)).unwrap();
        text.lines()
            .filter_map(|line| line.split('\t').nth(1))
            .map(|insn| {
                let mut parts = insn.trim().splitn(2, char::is_whitespace);
                let mnemonic = parts.next().unwrap_or("").to_string();
                (mnemonic, parts.next().unwrap_or("").trim().to_string())
            })
            .collect()
    };
    let on = listing("fused-flags");
    let constant_compares = on
        .windows(2)
        .filter(|w| {
            w[0].0 == "mov" && w[0].1.starts_with("rax,0x") && w[1].0 == "cmp" && w[1].1.starts_with("rax,")
        })
        .count();
    assert_eq!(constant_compares, 0, "fused-flags: a constant compared from rax");
    let mut fused = 0;
    for (k, (mnemonic, _)) in on.iter().enumerate() {
        if !mnemonic.starts_with("cmov") {
            continue;
        }
        let before = on[..k].iter().rev().find(|(m, _)| !m.starts_with("mov") && !m.starts_with("cmov"));
        if before.is_some_and(|(m, _)| m == "cmp") {
            fused += 1;
        }
    }
    assert!(fused > 0, "fused-flags: no cmov on a cmp's flags");
    let shifted = on
        .iter()
        .filter(|(m, operands)| {
            ["shl", "sar", "shr", "rol"].contains(&m.as_str())
                && operands.ends_with(",cl")
                && !operands.starts_with("rax,")
                && !operands.starts_with("eax,")
        })
        .count();
    assert!(shifted > 0, "fused-flags: every shift by a value shifts rax");
    let off = listing("fused-flags.off");
    let immediates = off
        .iter()
        .filter(|(m, operands)| {
            m == "mov" && operands.starts_with("QWORD PTR [rbp") && operands.contains("],0x")
        })
        .count();
    assert!(immediates > 0, "fused-flags.off: no constant stored as an immediate");
    let products = off.iter().filter(|(m, operands)| m == "shl" && operands.contains(",0x")).count();
    assert!(products > 0, "fused-flags.off: no product by 2^k as shl");
    let in_memory = |name: &str| {
        listing(name)
            .iter()
            .filter(|(m, operands)| m == "cmp" && operands.starts_with("QWORD PTR fs:"))
            .count()
    };
    assert!(in_memory("thread-branches") >= 3, "thread-branches: a branch on a thread item loads it first");
    assert_eq!(
        in_memory("thread-branches.off"),
        0,
        "thread-branches.off: an item compared in memory without webs"
    );
    // The `mov`s from fs: (at fs:[0], at a displacement).
    let fs_moves = |name: &str| {
        let moves: Vec<String> = listing(name)
            .into_iter()
            .filter(|(m, operands)| m == "mov" && operands.contains("PTR fs:"))
            .map(|(_, operands)| operands)
            .collect();
        let base = moves.iter().filter(|operands| operands.ends_with("fs:0x0")).count();
        (base, moves.len() - base)
    };
    let (base_on, displaced_on) = fs_moves("thread-loads");
    let (base_off, displaced_off) = fs_moves("thread-loads.off");
    assert_eq!(displaced_on, 1, "thread-loads: one load through fs at its displacement");
    assert_eq!(displaced_off, 0, "thread-loads.off: a load through fs without webs");
    assert_eq!(base_off, base_on + 1, "thread-loads: only function 1's address takes no code");
}

/// A function past the allocator's budgets (compiler/codegen/allocate.lsc,
/// `liveWords` and `liveNodes`) gets no webs: its values stay in their
/// frame slots, and the rest of the program is allocated as before.
/// compiler/codegen/tests' `pastBudget` with 25,000 values has 50,001
/// blocks, whose sets of values would take 470 MB, and with 5,000 values
/// about 12.5 million nodes, 100 MB of them. The package writes both, with
/// the allocator and without it and for both targets, within a heap of
/// `MEMORY`, and each prints its sum
/// (`each_x86_64_program_prints_what_it_should` and its arm64 twin).
/// Then the pair budget: `pairBudget`'s
/// value 0 is dead at the calls its interval covers, so below
/// `liveNodes()` (value, call) pairs it counts none; with 2,900 values
/// live across 2,900 calls, past the budget, every web counts the calls in
/// its interval, as before.
#[test]
fn functions_past_the_allocator_budgets_stay_in_their_slots() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("budget.txt")).unwrap();
    assert_eq!(
        text,
        concat!(
            "25000: in slots true, 0 webs, 0 blocks\n",
            "5000: in slots true, 0 webs, 0 blocks\n",
            "pairs 10 x 10: value 0 calls 0, value 3 calls 10\n",
            "pairs 2900 x 2900: value 0 calls 2900, value 3 calls 2900\n",
        )
    );
}

/// `codegen.liveIntoLabels` (compiler/codegen/allocate.lsc), which
/// compiler/lsc/lower_generators.lsc asks for the values live at each
/// `yield`'s resume, on compiler/codegen/tests' `liveIntoText` cases: each
/// label's values in the order the labels are asked for, with a value live
/// into one resume and dead at the next; and null for a label no `Place`
/// holds, a jump to one, a value past the `Enter`'s count, and a function
/// past `liveWords()`.
#[test]
fn values_live_into_labels() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("live-into.txt")).unwrap();
    assert_eq!(
        text,
        concat!(
            "resumes: [ 0 2 3 ] [ 0 1 2 3 ] [ 0 3 ]\n",
            "loop: [ 0 1 ] [ 1 ]\n",
            "back edge: [ 0 2 ]\n",
            "missing label: null\n",
            "no label: null\n",
            "no value: null\n",
            "past liveWords: null\n",
        )
    );
}

/// `rebuilt-frame`'s value 11 stays in its slot and is rebuilt from frame
/// area word 1 (compiler/codegen/tests' `rebuiltFrameText`), so its run
/// above takes the rebuilt reads, and its output there changes if a
/// rebuilt address differs from the slot's.
#[test]
fn a_frame_address_in_its_slot_is_rebuilt() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("rebuilt-frame.txt")).unwrap();
    assert_eq!(text, "rebuilt frame: register -1, rebuilt from word 1\n");
}

/// `Jump.cold_next` moves its region on x86_64 (`coldNext`): the marked
/// program and the same without the mark encode to code of one length but
/// different bytes (compiler/codegen/tests' `coldNextText`).
#[test]
fn a_cold_next_region_goes_out_of_line() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("cold-next.txt")).unwrap();
    assert_eq!(text, "cold next moves its region: true\n");
}

/// lsc's x86_64 code alignment (compiler/codegen/target_x86_64.lsc,
/// `alignCode`): in compiler/codegen/tests' programs with loops
/// (`alignText`), with the allocator and without it, each function's
/// entry loads at a multiple of 32, or 16 past one where a site marker
/// (`siteMarker`, 16 bytes) comes before it, each loop's top at a
/// multiple of 32, and each small loop's top (`smallLoopOps`) at a multiple
/// of 64, inline or out of line: `two backs`' loop, whose last
/// back edge is long, is not small though a `continue` is short
/// (`smallTops`), so its function starts no part of its own; and `checked
/// small`'s checked entry pads its body, which its test falls into and
/// which has no site marker of its own, to 32 only: its test ends 5 bytes
/// past a 64-byte line, so at most 31 NOP bytes come before the body,
/// where a pad to 64 would put 59 (with that pad, the check fails). Partitioning requests 2, 3 and
/// c.funcs jobs; the actual part count can be lower, a unit with a small
/// loop starts a part of its own, and each joined image must match
/// x86Image byte for byte.
#[test]
fn x86_64_functions_and_loop_tops_start_on_32_bytes() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("align.txt")).unwrap();
    let mut want = String::new();
    for (name, entries, on, phase, tops, small, parts) in [
        ("divisions", 2, 2, 0, 1, 1, "1 same 1 same 1 same"),
        ("divisions marked", 2, 2, 16, 1, 1, "1 same 1 same 1 same"),
        ("memory", 2, 2, 0, 1, 1, "2 same 2 same 2 same"),
        ("copies", 4, 4, 0, 2, 1, "2 same 2 same 2 same"),
        ("inline", 10, 10, 0, 1, 1, "3 same 4 same 6 same"),
        ("random", 7, 7, 0, 5, 4, "4 same 5 same 6 same"),
        ("cold returns", 2, 2, 0, 1, 1, "2 same 2 same 2 same"),
        ("cold next", 2, 2, 0, 1, 1, "2 same 2 same 2 same"),
        ("cold loops", 3, 3, 0, 2, 2, "3 same 3 same 3 same"),
        ("two backs", 2, 2, 0, 1, 0, "1 same 1 same 1 same"),
        ("checked small", 4, 3, 16, 1, 1, "3 same 3 same 3 same"),
    ] {
        for mode in ["on", "off"] {
            want.push_str(&format!(
                "{name} {mode}: {entries} entries, {on} at {phase} past 32; {tops} loop tops, {tops} on 32, {small} small, {small} on 64; joined: {parts}\n"
            ));
        }
    }
    for mode in ["on", "off"] {
        want.push_str(&format!("checked small {mode}: at most 31 NOP bytes before its body: true\n"));
    }
    assert_eq!(text, want);
}

/// An x86_64 `asm` block's `.balign 64` (compiler/codegen/target_x86_64.lsc,
/// `asmLines`, `startAlign`), as runtime/strings.lsc's scan loops write it:
/// in compiler/codegen/tests' `balignProgram`, wherever the function before
/// moves it, the line after it loads on 64 bytes, with no NOP run before it
/// (the padding goes before the function's entry: `startPhase`), with the
/// allocator and without it; the
/// function starts a part of its own (`x86Parts`) even for one job, and the
/// image joined from parts is `x86Image`'s for 1, 2, 3 and 4 jobs.
#[test]
fn x86_64_asm_balign_puts_its_line_on_64_bytes() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("balign.txt")).unwrap();
    let mut want = String::new();
    for (pad, parts) in [
        (0, "2 same 2 same 3 same 4 same"),
        (1, "2 same 2 same 3 same 3 same"),
        (2, "2 same 2 same 3 same 3 same"),
        (3, "2 same 2 same 3 same 3 same"),
        (5, "2 same 2 same 2 same 3 same"),
        (8, "2 same 2 same 2 same 3 same"),
    ] {
        for mode in ["on", "off"] {
            want.push_str(&format!(
                "pad {pad} {mode}: pause 0 past 64, no NOP before it true, own part true; joined: {parts}\n"
            ));
        }
    }
    assert_eq!(text, want);
}

/// lsc's x86_64 out-of-line return bodies (compiler/codegen/target_x86_64.lsc,
/// `coldRegion`): `coldLoops`' body, which holds a loop, a clamp and a safe
/// point, goes after its function's last inline op and before the next
/// function's entry, with the allocator and without it; and a body of 400
/// ops, `coldRegionLimit()`, goes out of line, one of 401 not (`coldText`).
#[test]
fn x86_64_cold_bodies_follow_their_function() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("cold.txt")).unwrap();
    assert_eq!(
        text,
        concat!(
            "cold 400 ops: out of line\n",
            "cold 401 ops: in line\n",
            "cold loops on: last inline op, body, next function in order\n",
            "cold loops off: last inline op, body, next function in order\n",
        )
    );
}

/// `codegen.liveRanges` (compiler/codegen/allocate.lsc) on the hand-written
/// functions of compiler/codegen/tests (`rangeCases`): each block as its
/// first op and its loop depth; each def-use web, with its value, its
/// interval (op k reads at position 2k and writes at 2k + 1), its spill
/// weight (its block's weight, 10^depth or 1 in a cold region, for each
/// read and write) and the call-like ops it spans; and the web of each read and of each write, in op order.
#[test]
fn live_ranges_of_hand_written_ops() {
    let (directory, _) = written();
    let ranges = std::fs::read_to_string(directory.join("ranges.txt")).unwrap();
    assert_eq!(
        ranges,
        concat!(
            // A counting loop, blocks 1 and 2: the count (v0) and the sum (v1)
            // run to the loop's back edge, the end of op 8; the sum on to the
            // return. Each of the count's writes reaches the compare at the
            // loop's top, so both are one web.
            "loop: blocks 0/0 3/1 6/1 9/0\n",
            "loop: web 0 v0 3..17 weight 41 calls 0\n",
            "loop: web 1 v1 5..20 weight 22 calls 0\n",
            "loop: web 2 v2 9..10 weight 20 calls 0\n",
            "loop: read webs 0 2 1 0 0 1\n",
            "loop: write webs 0 1 2 1 0\n",
            // A temporary (v1) written and read in three statements is three
            // webs, none across a print; the parameter (v0) spans both prints.
            "reused: blocks 0/0\n",
            "reused: web 0 v0 1..12 weight 4 calls 2\n",
            "reused: web 1 v1 3..4 weight 2 calls 0\n",
            "reused: web 2 v1 7..8 weight 2 calls 0\n",
            "reused: web 3 v1 11..12 weight 2 calls 0\n",
            "reused: web 4 v2 13..14 weight 2 calls 0\n",
            "reused: read webs 0 1 0 2 3 0 4\n",
            "reused: write webs 0 1 2 3 4\n",
            // v0, read by the call and after it, spans it; the call's result
            // and the sum written over it are two webs, and neither spans it.
            "call: blocks 0/0\n",
            "call: web 0 v0 3..6 weight 3 calls 1\n",
            "call: web 1 v1 5..6 weight 2 calls 0\n",
            "call: web 2 v1 7..8 weight 2 calls 0\n",
            "call: read webs 0 1 0 2\n",
            "call: write webs 0 1 2\n",
            // The callee, from its own `Enter`: its parameter's web starts at
            // the `Enter`'s write.
            "callee: blocks 0/0\n",
            "callee: web 0 v0 1..2 weight 2 calls 0\n",
            "callee: read webs 0\n",
            "callee: write webs 0\n",
            // v0's interval covers the call in the first branch, where v0 is
            // dead, so it counts no call;
            // v1 lives across the call and counts it.
            "sibling call: blocks 0/0 5/0 8/0 10/0\n",
            "sibling call: web 0 v0 3..18 weight 2 calls 0\n",
            "sibling call: web 1 v1 5..18 weight 4 calls 1\n",
            "sibling call: web 2 v2 7..8 weight 2 calls 0\n",
            "sibling call: web 3 v3 11..12 weight 2 calls 0\n",
            "sibling call: web 4 v3 13..22 weight 3 calls 0\n",
            "sibling call: read webs 1 2 3 1 0 1 4\n",
            "sibling call: write webs 0 1 2 3 4 4\n",
            // v1 is carried around the loop but written again after the call
            // in its middle, so dead at the call its interval covers: it
            // counts no call; v0, the counter, counts it.
            "dead in loop: blocks 0/0 3/1 10/0\n",
            "dead in loop: web 0 v0 3..19 weight 41 calls 1\n",
            "dead in loop: web 1 v1 5..20 weight 22 calls 0\n",
            "dead in loop: web 2 v2 9..10 weight 20 calls 0\n",
            "dead in loop: web 3 v3 11..12 weight 20 calls 0\n",
            "dead in loop: web 4 v2 17..18 weight 20 calls 0\n",
            "dead in loop: read webs 1 0 2 3 0 0 4 1\n",
            "dead in loop: write webs 0 1 2 3 1 0 4\n",
            // Two webs of v1 (the sharing): the outer one is dead at the
            // call and counts none; the inner one lives across it.
            "shared across call: blocks 0/0 2/1 9/0\n",
            "shared across call: web 0 v1 3..18 weight 22 calls 0\n",
            "shared across call: web 1 v2 7..16 weight 20 calls 1\n",
            "shared across call: web 2 v1 9..12 weight 20 calls 1\n",
            "shared across call: web 3 v3 11..12 weight 20 calls 0\n",
            "shared across call: web 4 v4 13..14 weight 20 calls 0\n",
            "shared across call: read webs 0 2 3 4 1 0\n",
            "shared across call: write webs 0 1 2 3 4 0\n",
            // v2, written before the loop and read after it, covers the whole
            // loop; v0's write at the loop's bottom reaches its read at the
            // top around the back edge, one web; its write after the loop is
            // another.
            "back edge: blocks 0/0 3/1 7/0\n",
            "back edge: web 0 v0 3..14 weight 32 calls 0\n",
            "back edge: web 1 v2 5..14 weight 2 calls 0\n",
            "back edge: web 2 v1 11..12 weight 20 calls 0\n",
            "back edge: web 3 v0 15..16 weight 2 calls 0\n",
            "back edge: read webs 0 0 2 0 1 3\n",
            "back edge: write webs 0 1 0 2 3\n",
            // An inner loop (block 2, depth 2) inside an outer one (blocks 1
            // to 3): the inner count weighs 100 a read or write there.
            "nested: blocks 0/0 2/1 4/2 8/1 11/0\n",
            "nested: web 0 v0 3..22 weight 32 calls 0\n",
            "nested: web 1 v1 7..16 weight 320 calls 0\n",
            "nested: web 2 v2 13..14 weight 200 calls 0\n",
            "nested: web 3 v2 19..20 weight 20 calls 0\n",
            "nested: read webs 1 1 2 0 1 0 3 0\n",
            "nested: write webs 0 1 1 2 0 3\n",
            // Values 63 and 64, either side of a word of a bit set, live
            // around the loop (block 1) and out of it.
            "wide: blocks 0/0 3/1 7/0\n",
            "wide: web 0 v63 3..14 weight 32 calls 0\n",
            "wide: web 1 v64 5..14 weight 12 calls 0\n",
            "wide: web 2 v65 11..12 weight 20 calls 0\n",
            "wide: web 3 v0 15..16 weight 2 calls 0\n",
            "wide: read webs 0 1 0 2 0 1 3\n",
            "wide: write webs 0 1 0 2 3\n",
            // The `if`'s two writes of v2 (ops 3 and 6) reach one read, so
            // are one web, from the first to the read where the paths meet.
            "merge: blocks 0/0 3/0 5/0 7/0\n",
            "merge: web 0 v0 1..16 weight 3 calls 0\n",
            "merge: web 1 v1 3..4 weight 2 calls 0\n",
            "merge: web 2 v2 7..16 weight 3 calls 0\n",
            "merge: web 3 v2 17..18 weight 2 calls 0\n",
            "merge: read webs 0 1 2 0 3\n",
            "merge: write webs 0 1 2 2 3\n",
            // v0, read before any write, is live into the `Enter`'s block:
            // its web starts at 0. Its write after is another web.
            "entry: blocks 0/0\n",
            "entry: web 0 v0 0..2 weight 1 calls 0\n",
            "entry: web 1 v1 3..6 weight 2 calls 0\n",
            "entry: web 2 v0 5..6 weight 2 calls 0\n",
            "entry: web 3 v2 7..8 weight 2 calls 0\n",
            "entry: read webs 0 2 1 3\n",
            "entry: write webs 1 2 3\n",
            // The call ends block 0: v0, its argument, spans it into block
            // 1; its result starts at its write and does not.
            "call before place: blocks 0/0 3/0\n",
            "call before place: web 0 v0 3..8 weight 3 calls 1\n",
            "call before place: web 1 v1 5..8 weight 2 calls 0\n",
            "call before place: web 2 v2 9..10 weight 2 calls 0\n",
            "call before place: read webs 0 1 0 2\n",
            "call before place: write webs 0 1 2\n",
            // The `Enter`'s three writes, the `Checked`'s result and flag,
            // which span the `Asm` op, and its two results, each a web of
            // its own, in the order the op names them.
            "writes: blocks 0/0\n",
            "writes: web 0 v0 1..2 weight 2 calls 0\n",
            "writes: web 1 v1 1..2 weight 2 calls 0\n",
            "writes: web 2 v2 1..4 weight 2 calls 0\n",
            "writes: web 3 v3 3..6 weight 2 calls 1\n",
            "writes: web 4 v4 3..6 weight 2 calls 1\n",
            "writes: web 5 v5 5..8 weight 2 calls 0\n",
            "writes: web 6 v6 5..8 weight 2 calls 0\n",
            "writes: web 7 v3 7..10 weight 2 calls 0\n",
            "writes: web 8 v5 9..10 weight 2 calls 0\n",
            "writes: web 9 v3 11..12 weight 2 calls 0\n",
            "writes: read webs 0 1 2 3 4 5 6 7 8 9\n",
            "writes: write webs 0 1 2 3 4 5 6 7 8 9\n",
            // The block after the `Return` has no predecessor; its read of
            // v0 is a web of its own, from the block's start.
            "unreachable: blocks 0/0 3/0\n",
            "unreachable: web 0 v0 3..4 weight 2 calls 0\n",
            "unreachable: web 1 v0 6..6 weight 1 calls 0\n",
            "unreachable: web 2 v1 7..8 weight 2 calls 0\n",
            "unreachable: read webs 0 1 2\n",
            "unreachable: write webs 0 2\n",
            "no label: error lsc found no label for label 5\n",
            "no value: error lsc found value 3 outside the 3 values of function 0\n",
        )
    );
}

/// `codegen.x86Allocation` (compiler/codegen/target_x86_64.lsc) on the
/// range cases above that have no gap, and three more (`allocationCases`):
/// the register of each web, in web order, from r10, r11, r8, r9, rsi,
/// rdi, rdx, rcx, rbx and r12 to r15 in that order, or `slot`, then the
/// registers the function saves, if any. A web that spans a call takes
/// one of rbx and r12 to r15, which a call keeps and the function saves,
/// or, with none of them free, one a call changes, stored to its slot at
/// each call or each write (`split_webs_are_saved_at_calls_where_their_writes_weigh_enough`)
/// and reloaded after each call, where its reads and writes weigh more
/// than those reloads (`split`);
/// a web live into the `Enter`'s block keeps its slot; a parameter
/// prefers the register it arrives in, and an argument the one it goes to.
#[test]
fn registers_of_hand_written_ops() {
    let (directory, _) = written();
    let registers = std::fs::read_to_string(directory.join("allocation.txt")).unwrap();
    assert_eq!(
        registers,
        concat!(
            "loop: registers r10 r11 r8\n",
            // v0 spans both prints, so it is in rbx; each temporary takes r10
            // again once the one before it ends.
            "reused: registers rbx r10 r10 r10 r10, saved rbx\n",
            "call: registers rbx r10 r10, saved rbx\n",
            "callee: registers rdi\n",
            // v0, dead at the call, in a register a call changes; v1, live
            // across it, in rbx.
            "sibling call: registers r10 rbx r11 r11 r11, saved rbx\n",
            "dead in loop: registers rbx r10 rdi r11 r11, saved rbx\n",
            // The outer web of v1, dead at the call, in r10; the inner one,
            // live across it, inside the outer's interval but not in r10.
            "shared across call: registers r10 rbx r12 r11 r11, saved rbx r12\n",
            "back edge: registers r10 r11 r8 r10\n",
            "nested: registers r10 r11 r8 r11\n",
            "wide: registers r10 r11 r8 r10\n",
            "merge: registers rdi r10 r10 r10\n",
            // The stale read's web keeps its slot.
            "entry: registers slot r10 r11 r10\n",
            "call before place: registers rbx r10 r10, saved rbx\n",
            // v2 stays in rdx, where it arrives, and v6 in rdx, where the
            // `Asm` op leaves it; the `Checked`'s result and flag span the
            // `Asm` op, which names neither rbx nor r12.
            "writes: registers rdi rsi rdx rbx r12 r10 rdx r11 r10 r10, saved rbx r12\n",
            "unreachable: registers r10 r10 r10\n",
            // Thirteen values live at once past the loop. v0 to v12 take the
            // thirteen registers, rbx and r12 to r15 last, which the function
            // then saves; the loop's condition (web 13, weight 20) then takes
            // r15 from v12 (weight 2), which ends last of the lightest.
            "pressure: registers r10 r11 r8 r9 rsi rdi rdx rcx rbx r12 r13 r14 slot r15 r10 r10 r10 r10 r10 r10 r10 r10 r10 r10 r10, saved rbx r12 r13 r14 r15\n",
            // Thirteen values carried around a loop, each updated through a
            // short temporary: the temporaries (webs 15 to 28), as dense as
            // anything in the loop, keep r15, and two carried values (v0 and
            // v12) go to their slots. Spilling by total weight put all
            // fourteen temporaries in slots instead.
            "dense temps: registers slot r11 r8 r9 rsi rdi rdx rcx rbx r12 r13 r14 slot r10 r15 r15 r15 r15 r15 r15 r15 r15 r15 r15 r15 r15 r15 r15 r10 r10 r10 r10 r10 r10 r10 r10 r10 r10 r10 r10, saved rbx r12 r13 r14 r15\n",
            // The `CopyBytes` reads its addresses from rdi and rsi, as it
            // copies through them; v2 lives across it, so not in either.
            "copy: registers rdi rsi r10 r10\n",
            // `splitting`'s `main`: eight values around a loop that calls on
            // every pass, and its counter. Five take rbx and r12 to r15; the
            // other three and the counter (webs 5 to 8, read and written
            // more than they are reloaded) take registers a call changes,
            // each stored to its slot just before the call and loaded back
            // after it. Before, they were in slots.
            "split: registers rbx r12 r13 r14 r15 r10 r11 r8 r9 rsi rsi r9 r9 r9 r9 r10 r10 r10, saved rbx r12 r13 r14 r15\n",
            // `splittingCold`: as `split`, the second call's result in rsi and
            // the region's sum in rbx, which the loop's first value left.
            "split cold: registers rbx r12 r13 r14 r15 r10 r11 r8 r9 rsi rsi rsi rbx rbx rbx rbx rbx rbx rbx rbx, saved rbx r12 r13 r14 r15\n",
            // `splittingPastKept`: `Enter.kept` is 0, so no value is
            // reloaded after the system call: four values and the counter
            // take r12 to r15 and rbx, and the other four values stay in
            // their slots.
            "split past kept: registers slot r12 r13 r14 r15 slot slot slot rbx r10 r10 r10 r10 r10 r10 r10 r10 r10, saved rbx r12 r13 r14 r15\n",
            // `splittingSaves`: v0 to v7, the counter (web 8) and the sum (web
            // 9) live across the loop's call; five take rbx and r12 to r15,
            // the rest registers a call changes, split around it (which of
            // them is saved at the call: `saves.txt`).
            "split saves: registers rbx r12 r13 r14 r15 r10 r11 r8 r9 rsi rdi rsi rsi rsi rsi rsi rsi rsi rsi rdi r9 r9 r9 r9 r9 r9 r9 r9 r10 r10 r10, saved rbx r12 r13 r14 r15\n",
            // `kept`'s `main`: the frame's address (web 3) spans the
            // `saveControl` block in rbx; the five values (webs 7 to 11)
            // span the task switch in rbx and r12 to r15, and again, plus 1
            // (webs 14 to 18), the stack segment switch.
            "kept: registers r10 r10 r10 rbx rdi rdi r10 rbx r12 r13 r14 r15 rsi r10 rbx r12 r13 r14 r15 r10 r10 rdi r10 r10, saved rbx r12 r13 r14 r15\n",
            // `keeping`'s `main`: its loop's one call keeps, so the ten values and the counter take
            // the eight registers a call changes first, then rbx and r12
            // to r14, and none is in a slot. As a plain call, it left them
            // rbx and r12 to r15 and slots.
            "keeps: registers r10 r11 r8 r9 rsi rdi rdx rcx rbx r12 r13 r14 r13 r10 r10 r11 r10 r11 r10 r11 r10 r11 r10 r11 r10 r11 r10 r11 r10 r11 r10 r11 r10, saved rbx r12 r13 r14\n",
        )
    );
}

/// Where a web split around calls on x86_64 keeps its slot current
/// (compiler/codegen/allocate.lsc, `savedAtCalls`), for each case of
/// `registers_of_hand_written_ops` with a split web: the values of those
/// stored just before each call they are live across, whose writes, times
/// 8, weigh at least those calls, then of those stored at each write, in
/// web order (compiler/codegen/tests' `savesText`).
#[test]
fn split_webs_are_saved_at_calls_where_their_writes_weigh_enough() {
    let (directory, _) = written();
    let text = std::fs::read_to_string(directory.join("saves.txt")).unwrap();
    assert_eq!(
        text,
        concat!(
            // `splitting`: each value and the counter is written once a
            // pass of the loop, which calls once (11 against 10).
            "split: at calls v5 v6 v7 v10; at writes none\n",
            // `splittingCold`: the values also live across the call of the
            // `if` body inside the loop, which weighs as much as the loop's
            // own (11 times 8 against 20); the counter does not.
            "split cold: at calls v5 v6 v7 v10; at writes none\n",
            // `splittingSaves`: v5 to v7 are written once, before the loop
            // (1 times 8 against 11); the counter and the sum on every pass.
            "split saves: at calls v10 v11; at writes v5 v6 v7\n",
        )
    );
}

/// The stores that keep a split web's slot current on x86_64
/// (compiler/codegen/target_x86_64.lsc, `emitSaves` and `emitSplits`), in
/// `main` with the allocator: each store of a register a call may change
/// that a value may be in (rsi, rdi, rdx, rcx, r8 to r11) to a slot below
/// rbp, counted as just before a call (past more such stores, the next
/// instruction is a `call`) or elsewhere. `split`'s four split webs are
/// saved just before the loop's one call, where write-through stored each
/// after its write, twice each.
/// `split-saves` stores v5 to v7 at their one write and the
/// counter and the sum just before the loop's call, and the sum again just
/// before the call out of line. `main` is what `_start`'s first `call`
/// calls, up to the next `push rbp`, the next function's, which holds its
/// code out of line. Read with llvm-objdump; without it the test fails.
#[test]
fn split_webs_are_stored_just_before_their_calls() {
    let objdump = llvm_objdump();
    let (directory, _) = written();
    let changed = ["rsi", "rdi", "rdx", "rcx", "r8", "r9", "r10", "r11"];
    let store = |i: &Instruction| {
        i.mnemonic == "mov"
            && i.operands.len() == 2
            && i.operands[0].starts_with("qword ptr [rbp - ")
            && changed.contains(&i.operands[1].as_str())
    };
    let mut failures = Vec::new();
    for (program, want) in [("split", (4, 0)), ("split-saves", (3, 3))] {
        let instructions = disassemble(&objdump, &directory.join(program), Machine::X86);
        let call = instructions.iter().find(|i| i.mnemonic == "call").expect("a `call` in `_start`");
        let target = call.operands[0].split_whitespace().next().unwrap_or("");
        let target = u64::from_str_radix(target.trim_start_matches("0x"), 16).unwrap();
        let main = instructions.iter().position(|i| i.address == target).expect("`main`");
        let end = (main + 1..instructions.len())
            .find(|&at| instructions[at].text == "push rbp")
            .expect("a function after `main`");
        let (mut before_calls, mut elsewhere) = (0, 0);
        let mut listing = String::new();
        for at in main..end {
            listing.push_str(&format!("{:#x}: {}\n", instructions[at].address, instructions[at].text));
            if !store(&instructions[at]) {
                continue;
            }
            let next = (at + 1..end).find(|&k| !store(&instructions[k]));
            if next.is_some_and(|k| instructions[k].mnemonic == "call") {
                before_calls += 1;
            } else {
                elsewhere += 1;
            }
        }
        if (before_calls, elsewhere) != want {
            failures.push(format!(
                "{program}: {before_calls} stores just before a call and {elsewhere} elsewhere, not {} and {}, in:\n{listing}",
                want.0, want.1
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `codegen.sequenced` (compiler/codegen/allocate.lsc), the parallel move:
/// on every move into the first one to five of rsi, rdi and r8 to r11, each
/// from any of the six or a constant, and on every permutation of all six,
/// run move by move on registers that start as their own numbers, every
/// target gets what its move names and every other register but the
/// scratch, rax, keeps its own: 7 + 49 + 343 + 2401 + 16807 + 720 cases.
/// With no scratch (-1, an `asm` block that uses all nine registers a call
/// may change), the same cases: those with no cycle come out right with
/// every register checked, and each with a cycle is refused. With n
/// targets, k = 8 - n choices end a chain (a register that is no target,
/// a constant, or the move's own register), so the rooted forests,
/// k * (k + n)^(n - 1) = k * 8^(n - 1), have no cycle: 7 + 48 + 320 +
/// 2048 + 12288, and of the permutations only the identity, 1. Then a
/// swap, a rotation of three and a mix, in the order it gives them, and
/// two refusals: two moves into one register, and a swap with no scratch.
#[test]
fn parallel_moves_keep_every_source_until_it_is_read() {
    let (directory, _) = written();
    let moves = std::fs::read_to_string(directory.join("moves.txt")).unwrap();
    assert_eq!(
        moves,
        concat!(
            "parallel moves: 20327 right\n",
            "with no scratch: 14712 right, 5615 cycles refused\n",
            "swap: rax<-rsi rsi<-rdi rdi<-rax\n",
            "rotation: rax<-rdi rdi<-r8 r8<-rsi rsi<-rax\n",
            // r10 reads r9 before the swap of r8 and r9 writes it; the
            // constant goes last.
            "mixed: r10<-r9 rax<-r9 r9<-r8 r8<-rax r11<-5\n",
            "twice: lsc found two moves into register 7\n",
            "swap with no scratch: lsc found moves in a cycle and no register free to break it\n",
        )
    );
}

/// The parameters of `cycles`'s functions stay in the registers they
/// arrive in, rdi, rsi, rdx, rcx, r8 and r9, so that its calls, system
/// call, `CopyBytes`, `Asm` op and print move values between those
/// registers in cycles (the allocator gives out rdx and rcx). The program's output, with the
/// allocator and without it, is checked with the others.
#[test]
fn cycles_keeps_parameters_in_their_registers() {
    let (directory, _) = written();
    let cycles = std::fs::read_to_string(directory.join("cycles.txt")).unwrap();
    assert_eq!(
        cycles,
        concat!(
            "weigh: parameters rdi rsi rdx rcx r8 r9\n",
            "reversed: parameters rdi rsi rdx rcx r8 r9\n",
            "rotated: parameters rdi rsi rdx rcx r8 r9\n",
            "swapped write: parameters rdi rsi rdx\n",
            "swapped copy: parameters rdi rsi\n",
            "swapped asm: parameters rdi rsi\n",
            "call through: parameters rdi rsi\n",
            "double: parameters rdi\n",
            "ordered print: parameters rdi rsi\n",
        )
    );
}

/// `codegen.arm64Allocation` (compiler/codegen/target_arm64.lsc) on the
/// cases of `registers_of_hand_written_ops`: the register of each web, in
/// web order, from x9 to x15, x8, x7, x6, x5, x2, x3 and x4 in that order,
/// then x19 to x28, or `slot`; and the registers the function saves. A web
/// that spans a call is in x19 to x28, which a call keeps and
/// the function saves; a web live into the `Enter`'s block keeps its slot;
/// and a parameter prefers the register it arrives in where a value may be
/// in it, x2 to x7.
#[test]
fn arm64_registers_of_hand_written_ops() {
    let (directory, _) = written();
    let registers = std::fs::read_to_string(directory.join("allocation.arm64.txt")).unwrap();
    assert_eq!(
        registers,
        concat!(
            "loop: registers x9 x10 x11\n",
            // v0 spans both prints, so it is in x19, which the function saves.
            "reused: registers x19 x9 x9 x9 x9, saved x19\n",
            "call: registers x19 x9 x9, saved x19\n",
            "callee: registers x9\n",
            "sibling call: registers x9 x19 x10 x10 x10, saved x19\n",
            "dead in loop: registers x19 x9 x10 x10 x10, saved x19\n",
            "shared across call: registers x9 x19 x20 x10 x10, saved x19 x20\n",
            "back edge: registers x9 x10 x11 x9\n",
            "nested: registers x9 x10 x11 x10\n",
            "wide: registers x9 x10 x11 x9\n",
            "merge: registers x9 x10 x10 x9\n",
            "entry: registers slot x9 x10 x9\n",
            "call before place: registers x19 x9 x9, saved x19\n",
            // Web 2, the third parameter, arrives in x2 and stays there.
            "writes: registers x9 x10 x2 x19 x20 x9 x10 x11 x9 x9, saved x19 x20\n",
            "unreachable: registers x9 x9 x9\n",
            // The fourteen registers a call may change that a value may be
            // in: no web is left in its slot, and none needs x19 to x28.
            "pressure: registers x9 x10 x11 x12 x13 x14 x15 x8 x7 x6 x5 x2 x3 x4 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9\n",
            "dense temps: registers x9 x10 x11 x12 x13 x14 x15 x8 x7 x6 x5 x2 x3 x4 x19 x19 x19 x19 x19 x19 x19 x19 x19 x19 x19 x19 x19 x19 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9, saved x19\n",
            "copy: registers x9 x10 x11 x9\n",
            // `splitting`'s `main`: the eight values and the counter take x19
            // to x27, which a call keeps; arm64 reloads none.
            "split: registers x19 x20 x21 x22 x23 x24 x25 x26 x27 x9 x9 x9 x9 x9 x9 x9 x9 x9, saved x19 x20 x21 x22 x23 x24 x25 x26 x27\n",
            "split cold: registers x19 x20 x21 x22 x23 x24 x25 x26 x27 x9 x9 x9 x19 x19 x19 x19 x19 x19 x19 x19, saved x19 x20 x21 x22 x23 x24 x25 x26 x27\n",
            "split past kept: registers x19 x20 x21 x22 x23 x24 x25 x26 x27 x9 x9 x9 x9 x9 x9 x9 x9 x9, saved x19 x20 x21 x22 x23 x24 x25 x26 x27\n",
            // `splittingSaves`: its ten values live across calls take x19 to
            // x28.
            "split saves: registers x19 x20 x21 x22 x23 x24 x25 x26 x27 x28 x9 x28 x28 x28 x28 x28 x28 x28 x28 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9 x9, saved x19 x20 x21 x22 x23 x24 x25 x26 x27 x28\n",
            // `kept`'s `main`: the frame area's address (web 3) spans the
            // `saveControl` block in x19; the ten values (webs 7 to 16) span
            // the task switch in x19 to x28, and again, plus 1 (webs 19 to
            // 28), the stack segment switch.
            "kept: registers x9 x9 x9 x19 x9 x9 x10 x19 x20 x21 x22 x23 x24 x25 x26 x27 x28 x10 x9 x19 x20 x21 x22 x23 x24 x25 x26 x27 x28 x9 x9 x9 x10 x9, saved x19 x20 x21 x22 x23 x24 x25 x26 x27 x28\n",
            // `keeping`'s `main`: every value in x2 to x15, which a plain
            // call would change, and none saved.
            "keeps: registers x9 x10 x11 x12 x13 x14 x15 x8 x7 x6 x5 x2 x3 x4 x19 x4 x9 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9 x10 x9, saved x19\n",
        )
    );
}

/// The parameters of `swaps`'s functions: those that arrive in x2 to x7
/// stay there unless an argument's hint took the register first, so that
/// its calls, `CallAddr` and `Asm` op move values between x2 to x7 in
/// cycles, its system call and `reversed`'s `Enter` in chains, and its
/// `CompareSwap` and `AtomicUpdate` load x1 to x3 from x2 to x4 in a
/// cycle and a chain. The program's output, with the allocator and
/// without it, is checked with the others.
#[test]
fn swaps_keeps_parameters_in_their_registers() {
    let (directory, _) = written();
    let swaps = std::fs::read_to_string(directory.join("swaps.txt")).unwrap();
    assert_eq!(
        swaps,
        concat!(
            "weigh: parameters x9 x10 x2 x3 x4 x5 x6 x7\n",
            "reversed: parameters x7 x6 x2 x3 x4 x5 x9 x10\n",
            "rotated: parameters x9 x10 x2 x3 x4 x5 x6 x7\n",
            "swapped: parameters x9 x10 x2 x3 x4 x5 x6 x7\n",
            "swapped write: parameters x5 x9 x2 x3 x4 x10\n",
            "swapped copy: parameters x9 x10\n",
            "swapped asm: parameters x9 x10 x2 x3 x4 x5 x6 x7\n",
            "call through: parameters x9 x10 x2 x3 x4 x5 x6 x7\n",
            "ordered print: parameters x9 x10\n",
            "swapped cas: parameters x9 x10 x2 x3 x4\n",
            "update from x2: parameters x9 x10 x2 x3\n",
        )
    );
}

/// The llvm-objdump that disassembles the clobber programs: `LSC_OBJDUMP`,
/// else the one of clang (`CC`, else `clang`). A missing tool fails the
/// test.
fn llvm_objdump() -> String {
    let objdump = match std::env::var("LSC_OBJDUMP") {
        Ok(path) => path,
        Err(_) => {
            let clang = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
            let output = Command::new(&clang).arg("-print-prog-name=llvm-objdump").output().unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
    };
    let runs = Command::new(&objdump).arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(runs, "`{objdump}`, clang's llvm-objdump, does not run; set LSC_OBJDUMP");
    objdump
}

/// A clobber program's target: x86_64 Linux, or arm64 on Linux or macOS.
#[derive(Clone, Copy, PartialEq)]
enum Machine {
    X86,
    Arm64Linux,
    Arm64Macos,
}

/// One disassembled instruction: its address, its text, its mnemonic after
/// any `lock` or `rep` prefix, and its operands, split at the commas outside
/// brackets.
struct Instruction {
    address: u64,
    text: String,
    mnemonic: String,
    operands: Vec<String>,
}

/// The instructions of `path`'s text, in address order. Runs of zeros are
/// shown (`-z`), as arm64's `udf #0` is a zero word.
fn disassemble(objdump: &str, path: &std::path::Path, machine: Machine) -> Vec<Instruction> {
    let mut command = Command::new(objdump);
    command.args(["-d", "-z", "--no-show-raw-insn"]);
    if machine == Machine::X86 {
        command.args(["-M", "intel"]);
    }
    let listing = String::from_utf8(succeeded("llvm-objdump", command.arg(path).output().unwrap())).unwrap();
    let mut instructions = Vec::new();
    for line in listing.lines() {
        let Some((address, rest)) = line.trim_start().split_once(':') else { continue };
        if address.is_empty() || !address.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        // A comment: `# 0x405040` on x86_64, `// =0x40` or `; =1` on arm64.
        let code =
            if machine == Machine::X86 { rest.split('#').next() } else { rest.split(['/', ';']).next() };
        let text = code.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let mut words = text.splitn(2, ' ');
        let mut mnemonic = words.next().unwrap_or("").to_string();
        let mut operands = words.next().unwrap_or("").to_string();
        if (mnemonic == "lock" || mnemonic == "rep") && !operands.is_empty() {
            let mut inner = operands.splitn(2, ' ');
            mnemonic = inner.next().unwrap_or("").to_string();
            operands = inner.next().unwrap_or("").to_string();
        }
        if mnemonic.is_empty() {
            continue;
        }
        let mut split = Vec::new();
        let (mut depth, mut from) = (0, 0);
        for (at, c) in operands.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                ',' if depth == 0 => {
                    split.push(operands[from..at].trim().to_string());
                    from = at + 1;
                }
                _ => {}
            }
        }
        if !operands.trim().is_empty() {
            split.push(operands[from..].trim().to_string());
        }
        let address = u64::from_str_radix(address, 16).unwrap();
        instructions.push(Instruction { address, text, mnemonic, operands: split });
    }
    instructions
}

/// The register an x86_64 operand names, by its number (rax 0 to r15 15),
/// whatever its width; null for memory, an immediate or an xmm register.
fn x86_register(operand: &str) -> Option<u32> {
    const NAMES: [[&str; 4]; 16] = [
        ["rax", "eax", "ax", "al"],
        ["rcx", "ecx", "cx", "cl"],
        ["rdx", "edx", "dx", "dl"],
        ["rbx", "ebx", "bx", "bl"],
        ["rsp", "esp", "sp", "spl"],
        ["rbp", "ebp", "bp", "bpl"],
        ["rsi", "esi", "si", "sil"],
        ["rdi", "edi", "di", "dil"],
        ["r8", "r8d", "r8w", "r8b"],
        ["r9", "r9d", "r9w", "r9b"],
        ["r10", "r10d", "r10w", "r10b"],
        ["r11", "r11d", "r11w", "r11b"],
        ["r12", "r12d", "r12w", "r12b"],
        ["r13", "r13d", "r13w", "r13b"],
        ["r14", "r14d", "r14w", "r14b"],
        ["r15", "r15d", "r15w", "r15b"],
    ];
    let high = ["ah", "ch", "dh", "bh"].iter().position(|name| *name == operand);
    let found = NAMES.iter().position(|names| names.contains(&operand));
    found.or(high).map(|n| u32::try_from(n).unwrap())
}

/// The register an arm64 operand names (`x5` or `w5`), by its number; null
/// for sp, xzr, a float register, memory or an immediate.
fn arm64_register(operand: &str) -> Option<u32> {
    let digits = operand.strip_prefix('x').or_else(|| operand.strip_prefix('w'))?;
    digits.parse::<u32>().ok().filter(|n| *n <= 30)
}

/// The registers a call may change, as each target's clobber functions
/// declare them (`x86CallerSaved` and `armCallerSaved`).
fn caller_saved(machine: Machine) -> u64 {
    match machine {
        Machine::X86 => [0, 1, 2, 6, 7, 8, 9, 10, 11].iter().map(|n| 1u64 << n).sum(),
        Machine::Arm64Linux => ((1u64 << 19) - 1) | 1 << 30,
        Machine::Arm64Macos => ((1u64 << 18) - 1) | 1 << 30,
    }
}

/// The registers `instruction` writes, as a set (bit n for register n),
/// or why no rule here says. A call writes every caller-saved register.
/// The frame's registers, rsp and rbp or sp and x29, are left out.
fn writes(machine: Machine, instruction: &Instruction) -> Result<u64, String> {
    let bit = |n: Option<u32>| n.map_or(0, |n| 1u64 << n);
    let m = instruction.mnemonic.as_str();
    let operands = &instruction.operands;
    let written = if machine == Machine::X86 {
        let reg = |i: usize| bit(operands.get(i).and_then(|o| x86_register(o)));
        match m {
            "cmp" | "test" | "ucomisd" | "ucomiss" | "ret" | "ud2" | "pause" | "push" | "lock"
            | "stmxcsr" | "ldmxcsr" | "fnstcw" | "fldcw" | "nop" => 0,
            _ if m.starts_with('j') => 0,
            "xchg" | "xadd" => reg(0) | reg(1),
            "cmpxchg" => 1 | reg(0),
            "cqo" => 1 << 2,
            "div" | "idiv" => 1 | 1 << 2,
            "imul" if operands.len() == 1 => 1 | 1 << 2,
            "syscall" => 1 | 1 << 1 | 1 << 11,
            "stosq" => 1 << 7 | 1 << 1,
            "call" => caller_saved(machine),
            "mov" | "movabs" | "movzx" | "movsx" | "movsxd" | "lea" | "add" | "sub" | "and" | "or"
            | "xor" | "imul" | "neg" | "not" | "shl" | "shr" | "sar" | "rol" | "pop" | "movq" | "movd"
            | "cvttsd2si" | "cvttss2si" | "addsd" | "subsd" | "mulsd" | "divsd" | "addss" | "subss"
            | "mulss" | "divss" | "sqrtsd" | "sqrtss" | "cvtss2sd" | "cvtsd2ss" | "cvtsi2sd" | "cvtsi2ss"
            | "movdqu" | "pxor" | "pcmpeqb" | "pand" | "pmovmskb" | "bsf" | "bsr" => reg(0),
            _ if m.starts_with("set") || m.starts_with("cmov") => reg(0),
            _ => return Err(format!("no rule here says what `{}` writes", instruction.text)),
        }
    } else {
        let reg = |i: usize| bit(operands.get(i).and_then(|o| arm64_register(o)));
        // A pre-indexed address (`[sp, #-0x10]!`) or a post-indexed one
        // (`[x1], #0x8`) writes its base.
        let mut base = 0;
        for (i, operand) in operands.iter().enumerate() {
            let inner =
                operand.strip_prefix('[').and_then(|o| o.strip_suffix("]!").or_else(|| o.strip_suffix(']')));
            let post = operands.get(i + 1).is_some_and(|next| next.starts_with('#'));
            if let Some(inner) = inner
                && (operand.ends_with('!') || post && !inner.contains(','))
            {
                base |= bit(arm64_register(inner.split(',').next().unwrap_or("").trim()));
            }
        }
        base | match m {
            "str" | "strb" | "strh" | "stur" | "stp" | "stlr" | "stlrb" | "stlrh" | "cmp" | "cmn" | "tst"
            | "fcmp" | "b" | "br" | "cbz" | "cbnz" | "ret" | "udf" | "brk" | "isb" | "yield" | "clrex"
            | "msr" => 0,
            _ if m.starts_with("b.") => 0,
            "stlxr" | "stlxrb" | "stlxrh" => reg(0),
            // LSE (arm64 macOS's atomics): `ldaddal` and `swpal` write the
            // old bytes into their second register, `casal` into its first.
            "ldaddal" | "ldaddalb" | "ldaddalh" | "swpal" | "swpalb" | "swpalh" => reg(1),
            "casal" | "casalb" | "casalh" => reg(0),
            "ldp" => reg(0) | reg(1),
            "bl" | "blr" => caller_saved(machine),
            // Linux's system call writes x0; Darwin's x0 and x1, and x16 and
            // x17 as target_arm64.lsc's `emitSvc` says.
            "svc" if operands.first().is_some_and(|o| o == "#0x80") => 1 | 1 << 1 | 1 << 16 | 1 << 17,
            "svc" => 1,
            "mov" | "movz" | "movk" | "movn" | "add" | "adds" | "sub" | "subs" | "and" | "ands" | "orr"
            | "eor" | "mul" | "smulh" | "umulh" | "sdiv" | "udiv" | "msub" | "madd" | "neg" | "lsl"
            | "lsr" | "asr" | "ror" | "cset" | "csel" | "uxtb" | "uxth" | "sxtb" | "sxth" | "sxtw"
            | "adr" | "adrp" | "ldr" | "ldur" | "ldrb" | "ldrh" | "ldrsb" | "ldrsh" | "ldrsw" | "ldar"
            | "ldarb" | "ldarh" | "ldaxr" | "ldaxrb" | "ldaxrh" | "mrs" | "fmov" | "fadd" | "fsub"
            | "fmul" | "fdiv" | "fsqrt" | "fcvt" | "scvtf" | "ucvtf" | "fcvtzs" | "fcvtzu" | "rbit"
            | "clz" => reg(0),
            _ => return Err(format!("no rule here says what `{}` writes", instruction.text)),
        }
    };
    let frame = if machine == Machine::X86 { 1 << 4 | 1 << 5 } else { 1 << 29 };
    Ok(written & !frame)
}

/// The clobber check's rule maps `movdqu` and `pxor` to the
/// register their first operand names, and a store's first operand is
/// memory, as an xmm register is no general register: so a `movdqu` store,
/// a `movdqu` load into xmm0 and `pxor` write none. Written out, then read
/// from `copies`' code, whose 16-byte zeroing and copy loop store with
/// `movdqu`.
#[test]
fn movdqu_stores_write_no_general_register() {
    let instruction = |mnemonic: &str, operands: &[&str]| Instruction {
        address: 0,
        text: format!("{mnemonic} {}", operands.join(", ")),
        mnemonic: mnemonic.to_string(),
        operands: operands.iter().map(|o| o.to_string()).collect(),
    };
    for (mnemonic, operands) in [
        ("movdqu", vec!["xmmword ptr [rbp - 0x110]", "xmm0"]),
        ("movdqu", vec!["xmmword ptr [rdi + rcx]", "xmm1"]),
        ("movdqu", vec!["xmm0", "xmmword ptr [rsi]"]),
        ("pxor", vec!["xmm0", "xmm0"]),
    ] {
        let written = writes(Machine::X86, &instruction(mnemonic, &operands));
        assert_eq!(written, Ok(0), "{mnemonic} {}", operands.join(", "));
    }
    let objdump = llvm_objdump();
    let (directory, _) = written();
    let instructions = disassemble(&objdump, &directory.join("copies"), Machine::X86);
    let stores: Vec<&Instruction> = instructions
        .iter()
        .filter(|i| i.mnemonic == "movdqu" && i.operands.first().is_some_and(|o| o.contains('[')))
        .collect();
    assert!(!stores.is_empty(), "copies: no movdqu store");
    for store in stores {
        assert_eq!(writes(Machine::X86, store), Ok(0), "copies: `{}`", store.text);
    }
}

/// The names of the registers in `set`.
fn register_names(machine: Machine, set: u64) -> String {
    const X86: [&str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
        "r14", "r15",
    ];
    let name = |n: usize| match machine {
        Machine::X86 => X86.get(n).map_or(format!("register {n}"), |name| name.to_string()),
        _ => format!("x{n}"),
    };
    (0..31).filter(|n| set & 1 << n != 0).map(name).collect::<Vec<_>>().join(", ")
}

/// A `ctznz`, whose operand its maker proved is not 0 (compiler/codegen/ops.lsc),
/// is `bsf` alone on x86_64, with no zero fill after it: no `cmov`, no
/// jump and no `mov` of 64, where a `ctz` has one (target_x86_64.lsc,
/// `emitBitScan`). Read from the clobber programs' stretches for `unary
/// ctznz` and `unary ctz`, without the allocator (the result in rax, where
/// a `ctz` fills by a `jne` over a `mov`) and with it (a `cmove`).
#[test]
fn ctznz_is_bsf_alone_on_x86_64() {
    let objdump = llvm_objdump();
    let (directory, _) = written();
    for (program, sets) in [("clobbers", "clobbers.x86_64.txt"), ("clobbers-on", "clobbers-on.x86_64.txt")] {
        let names: Vec<String> = std::fs::read_to_string(directory.join(sets))
            .unwrap()
            .lines()
            .map(|line| line.split_once(' ').unwrap().1.to_string())
            .collect();
        let instructions = disassemble(&objdump, &directory.join(program), Machine::X86);
        let markers: Vec<usize> =
            (0..instructions.len()).filter(|&at| instructions[at].mnemonic == "ud2").collect();
        assert_eq!(markers.len(), names.len(), "{program}: markers against declared sets");
        let stretch = |name: &str| -> &[Instruction] {
            let k = names.iter().position(|n| n == name).unwrap_or_else(|| panic!("{program}: no `{name}`"));
            let end = markers.get(k + 1).copied().unwrap_or(instructions.len());
            &instructions[markers[k] + 1..end]
        };
        let texts = |code: &[Instruction]| code.iter().map(|i| i.text.clone()).collect::<Vec<_>>();
        let scans = |code: &[Instruction]| code.iter().any(|i| i.mnemonic == "bsf");
        let fills = |code: &[Instruction]| {
            code.iter().any(|i| {
                i.mnemonic.starts_with("cmov")
                    || i.mnemonic.starts_with('j')
                    || (i.mnemonic == "mov" && i.operands.last().is_some_and(|o| o == "0x40"))
            })
        };
        let nonzero = stretch("unary ctznz");
        assert!(scans(nonzero), "{program}: ctznz has no bsf: {:?}", texts(nonzero));
        assert!(!fills(nonzero), "{program}: ctznz fills a 64 after its bsf: {:?}", texts(nonzero));
        let zero = stretch("unary ctz");
        assert!(scans(zero), "{program}: ctz has no bsf: {:?}", texts(zero));
        assert!(fills(zero), "{program}: ctz has no zero fill: {:?}", texts(zero));
    }
}

/// Each op's code writes only registers that its target's clobber function
/// declares (`x86Clobbers` beside `emitOp`, `arm64Clobbers` beside
/// `emitArm64Op`): the register allocator relies on it (the register
/// allocation notes). compiler/codegen/tests writes, for
/// x86_64 Linux and arm64 Linux and macOS, a program of every op kind and
/// form, each between two trap markers, and the set declared for each
/// stretch between two markers; this reads each instruction's destinations
/// from llvm-objdump. A call counts as writing every caller-saved register,
/// so `_start` and the print helpers, the only code before the first
/// marker but `main`'s `Enter`, must write only those. On macOS no code
/// writes x18, which Darwin keeps. Each program is built twice: without
/// the register allocator, every value in its slot, and with it
/// (`clobbers-on`), each case's values written just before its op so it
/// reads them from registers, where the set adds the registers each op's
/// writes go into. The macOS ones are Mach-O files, which llvm-objdump
/// reads on any host. The stretch from one function's return to the next
/// one's `Enter` has the two sets ORed, so it checks less than each alone.
/// A saturating op's clamp on x86_64 sits after its function's code
/// (`emitColdStubs`), and counts for the stretch of the `jo` that jumps
/// to it. Without llvm-objdump the test fails.
#[test]
fn each_op_writes_only_the_registers_its_target_declares() {
    let objdump = llvm_objdump();
    let (directory, _) = written();
    let mut failures = Vec::new();
    for (machine, program, sets) in [
        (Machine::X86, "clobbers", "clobbers.x86_64.txt"),
        (Machine::X86, "clobbers-on", "clobbers-on.x86_64.txt"),
        (Machine::Arm64Linux, "clobbers.arm64", "clobbers.arm64.txt"),
        (Machine::Arm64Linux, "clobbers-on.arm64", "clobbers-on.arm64.txt"),
        (Machine::Arm64Macos, "clobbers.macos", "clobbers.macos.txt"),
        (Machine::Arm64Macos, "clobbers-on.macos", "clobbers-on.macos.txt"),
    ] {
        let declared: Vec<(u64, String)> = std::fs::read_to_string(directory.join(sets))
            .unwrap()
            .lines()
            .map(|line| {
                let (set, name) = line.split_once(' ').unwrap();
                (set.parse().unwrap(), name.to_string())
            })
            .collect();
        let instructions = disassemble(&objdump, &directory.join(program), machine);
        let marker = |i: &Instruction| match machine {
            Machine::X86 => i.mnemonic == "ud2",
            _ => i.mnemonic == "brk" && i.operands == ["#0x1"],
        };
        let markers: Vec<usize> = (0..instructions.len()).filter(|&at| marker(&instructions[at])).collect();
        assert_eq!(markers.len(), declared.len(), "{program}: markers against declared sets");
        let mut stretches =
            vec![(caller_saved(machine), "_start and the print helpers".to_string(), 0, markers[0])];
        for (k, (set, name)) in declared.into_iter().enumerate() {
            let end = markers.get(k + 1).copied().unwrap_or(instructions.len());
            stretches.push((set, name, markers[k] + 1, end));
        }
        // Each instruction's stretch: the one it lies in, but for a stub
        // out of line on x86_64 (target_x86_64.lsc, `emitColdStubs`),
        // placed after its function's code, whose instructions belong to
        // the stretch of the jump that reaches it: a saturating op's clamp
        // (`jo` to `movabs`, `js`, `movabs`, `jmp`, both jumps back to the
        // instruction after the `jo`) or a safe point's call (`jne` to
        // `call`, `jmp` back to the instruction after the `jne`). Only a
        // stub of exactly that shape moves, and none twice. The markers
        // belong to no stretch, as before.
        let mut owner = vec![usize::MAX; instructions.len()];
        for (k, &(_, _, from, to)) in stretches.iter().enumerate() {
            for slot in owner.iter_mut().take(to).skip(from) {
                *slot = k;
            }
        }
        if machine == Machine::X86 {
            let target_of = |i: &Instruction| {
                i.operands.first().and_then(|operand| {
                    let hex = operand.split_whitespace().next().unwrap_or("");
                    u64::from_str_radix(hex.trim_start_matches("0x"), 16).ok()
                })
            };
            let lies_in = owner.clone();
            let mut moved = vec![false; instructions.len()];
            for (at, instruction) in instructions.iter().enumerate() {
                let shape: &[&str] = match instruction.mnemonic.as_str() {
                    "jo" => &["movabs", "js", "movabs", "jmp"],
                    "jne" => &["call", "jmp"],
                    _ => continue,
                };
                let Some(after) = instructions.get(at + 1).map(|i| i.address) else { continue };
                let Some(stub) =
                    target_of(instruction).and_then(|t| instructions.iter().position(|i| i.address == t))
                else {
                    failures.push(format!("{program}: `{}` jumps to no instruction", instruction.text));
                    continue;
                };
                let Some(body) = instructions.get(stub..stub + shape.len()) else { continue };
                let same_shape = body.iter().zip(shape).all(|(i, m)| i.mnemonic == *m);
                let back =
                    body.iter().filter(|i| i.mnemonic.starts_with('j')).all(|i| target_of(i) == Some(after));
                if !same_shape || !back {
                    continue;
                }
                for k in stub..stub + shape.len() {
                    if moved[k] {
                        failures
                            .push(format!("{program}: the stub at {:#x} is reached twice", body[0].address));
                    }
                    moved[k] = true;
                    owner[k] = lies_in[at];
                }
            }
        }
        for (k, (set, name, _, _)) in stretches.iter().enumerate() {
            let (set, name) = (*set, name.as_str());
            for (_, instruction) in instructions.iter().enumerate().filter(|&(at, _)| owner[at] == k) {
                match writes(machine, instruction) {
                    Err(why) => failures.push(format!("{program}: {name}: {why}")),
                    Ok(written) => {
                        let darwin = if machine == Machine::Arm64Macos { 1 << 18 } else { 0 };
                        let wrong = written & (!set | darwin);
                        if wrong != 0 {
                            failures.push(format!(
                                "{program}: {name}: `{}` writes {}, which its set ({}) leaves out",
                                instruction.text,
                                register_names(machine, wrong),
                                register_names(machine, set)
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A save or restore of registers a call keeps below arm64's frame record:
/// `stp`, `stur`, `ldp` or `ldur` at a negative offset from x29, as
/// `armSaves` (compiler/codegen/target_arm64.lsc) writes them. Each register
/// with the offset of its word.
fn arm64_saved_at(instruction: &Instruction, load: bool) -> Option<Vec<(u32, i64)>> {
    let mnemonics = if load { ["ldp", "ldur"] } else { ["stp", "stur"] };
    if !mnemonics.contains(&instruction.mnemonic.as_str()) {
        return None;
    }
    let (address, registers) = instruction.operands.split_last()?;
    let offset = address.strip_prefix("[x29, #-0x")?.strip_suffix(']')?;
    let offset = -i64::from_str_radix(offset, 16).ok()?;
    let mut found = Vec::new();
    for (k, register) in registers.iter().enumerate() {
        let n = arm64_register(register).filter(|n| (19..=28).contains(n))?;
        found.push((n, offset + 8 * i64::try_from(k).unwrap()));
    }
    Some(found)
}

/// Each function of `kept` and of the random programs, for arm64 Linux and
/// macOS with the allocator, saves what it changes of x19 to x28, which a
/// call keeps, and restores it before each return: read from llvm-objdump, each function
/// starts `stp x29, x30, [sp, #-0x10]!`; it stores each register of x19 to
/// x28 that any instruction in it writes below x29, before the first such
/// write; and each `ret` comes after loads of the same registers from the
/// same words, `mov sp, x29` and `ldp x29, x30, [sp], #0x10`. A call counts
/// as writing the registers a call may change, as in
/// `each_op_writes_only_the_registers_its_target_declares`. The functions
/// are `main`, which `_start`'s first `bl` calls, and those after it;
/// before it are `_start` and the print helpers, which that test checks.
#[test]
fn arm64_functions_save_what_they_change_of_x19_to_x28() {
    let objdump = llvm_objdump();
    let (directory, _) = written();
    let callee: u64 = (19..=28).map(|n| 1u64 << n).sum();
    let mut programs = vec![(Machine::Arm64Linux, "kept.arm64".to_string())];
    programs.push((Machine::Arm64Macos, "kept.macos".to_string()));
    for n in 0..RANDOM_PROGRAMS {
        programs.push((Machine::Arm64Linux, format!("random-{n}.arm64")));
        programs.push((Machine::Arm64Macos, format!("random-{n}.macos")));
    }
    let mut failures = Vec::new();
    let (mut functions, mut saving) = (0, 0);
    for (machine, program) in programs {
        let instructions = disassemble(&objdump, &directory.join(&program), machine);
        // `_start`'s first `bl` calls `main`, the first function.
        let call = instructions.iter().find(|i| i.mnemonic == "bl").expect("a `bl` in `_start`");
        let target = call.operands[0].strip_prefix("0x").and_then(|o| o.split(' ').next()).unwrap();
        let target = u64::from_str_radix(target, 16).unwrap();
        let main = instructions.iter().position(|i| i.address == target).expect("`main`");
        let mut starts: Vec<usize> = (main..instructions.len())
            .filter(|&at| instructions[at].text == "stp x29, x30, [sp, #-0x10]!")
            .collect();
        assert_eq!(starts.first(), Some(&main), "{program}: `main` starts with its frame record");
        assert!(!starts.is_empty(), "{program}: no function");
        starts.push(instructions.len());
        for (k, pair) in starts.windows(2).enumerate() {
            let body = &instructions[pair[0]..pair[1]];
            let name = format!("{program}: function {k} (instruction {})", pair[0]);
            functions += 1;
            let mut saved: Vec<(u32, i64)> = Vec::new();
            let mut first_write = None;
            let mut written = 0u64;
            for (at, instruction) in body.iter().enumerate() {
                if let Some(found) = arm64_saved_at(instruction, false) {
                    if first_write.is_some() {
                        failures.push(format!("{name}: `{}` after a write", instruction.text));
                    }
                    saved.extend(found);
                    continue;
                }
                if arm64_saved_at(instruction, true).is_some() {
                    continue;
                }
                match writes(machine, instruction) {
                    Err(why) => failures.push(format!("{name}: {why}")),
                    Ok(set) if set & callee != 0 => {
                        first_write.get_or_insert(at);
                        written |= set & callee;
                    }
                    Ok(_) => {}
                }
            }
            let saved_set: u64 = saved.iter().map(|(n, _)| 1u64 << n).sum();
            if saved_set != 0 {
                saving += 1;
            }
            if written & !saved_set != 0 {
                failures.push(format!(
                    "{name}: writes {} and saves {}",
                    register_names(machine, written),
                    register_names(machine, saved_set)
                ));
            }
            for (at, instruction) in body.iter().enumerate().filter(|(_, i)| i.mnemonic == "ret") {
                let tail: Vec<&str> = body[..at].iter().rev().take(2).map(|i| i.text.as_str()).collect();
                if tail != ["ldp x29, x30, [sp], #0x10", "mov sp, x29"] {
                    failures.push(format!("{name}: `{}` at {at} after {tail:?}", instruction.text));
                    continue;
                }
                let mut restored: Vec<(u32, i64)> = Vec::new();
                for before in body[..at - 2].iter().rev() {
                    let Some(found) = arm64_saved_at(before, true) else { break };
                    restored.extend(found);
                }
                restored.sort_unstable();
                let mut wanted = saved.clone();
                wanted.sort_unstable();
                if restored != wanted {
                    failures.push(format!("{name}: the `ret` at {at} restores {restored:?}, not {wanted:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // `kept`'s `main` and task switch, on each target, save all ten.
    assert!(saving >= 4, "{saving} of {functions} functions save a register");
}

/// The `asm` forms of `asm-forms` (compiler/codegen/tests, `asmForms`):
/// the bytes of each line, as lsc encodes it, in its target's
/// executable. Most match GNU as and LLVM's assembler. The conditional
/// jumps are lsc's rel32 forms, `0f 8x` and a 32-bit offset, where an
/// assembler would pick rel8 for these short jumps; the run of twelve
/// pins each condition's opcode and offset. `addq` and `cmpq` of two
/// registers have two encodings each, so the program's output holds them
/// instead (`expected`). The SHA-256 forms, which the program
/// jumps over, are here too, as GNU as and llvm-mc encode them.
#[test]
fn the_scan_loops_asm_forms_encode_as_the_assemblers_do() {
    let (directory, _) = written();
    let x86 = std::fs::read(directory.join("asm-forms")).unwrap();
    let arm = std::fs::read(directory.join("asm-forms.arm64")).unwrap();
    let holds = |code: &[u8], bytes: &[u8]| code.windows(bytes.len()).any(|w| w == bytes);
    for (line, bytes) in [
        ("movzbq (%rdi,%rcx), %rdx", &[0x48, 0x0f, 0xb6, 0x14, 0x0f][..]),
        ("movslq (%rdi,%rcx,4), %rax", &[0x48, 0x63, 0x04, 0x8f][..]),
        ("notq %rax", &[0x48, 0xf7, 0xd0][..]),
        ("shlq $3, %rax", &[0x48, 0xc1, 0xe0, 0x03][..]),
        ("movslq 4(%rdi,%rcx,4), %rax", &[0x48, 0x63, 0x44, 0x8f, 0x04][..]),
        ("movzbq 3(%rdi,%rcx,2), %rdx", &[0x48, 0x0f, 0xb6, 0x54, 0x4f, 0x03][..]),
        ("movzbq -1(%rdi,%rcx,8), %rdx", &[0x48, 0x0f, 0xb6, 0x54, 0xcf, 0xff][..]),
        ("movzbq 7(%rdi,%rcx,1), %rdx", &[0x48, 0x0f, 0xb6, 0x54, 0x0f, 0x07][..]),
    ] {
        assert!(holds(&x86, bytes), "x86_64 `{line}`: {bytes:02x?} not in the executable");
    }
    // je, jne, jl, jge, jle, jg, jb, jae, jbe, ja, js, jns, each to the
    // label after the twelfth: 6 bytes each, so the k-th's offset is
    // (11 - k) * 6.
    let mut jumps = Vec::new();
    for (k, cc) in
        [0x84u8, 0x85, 0x8c, 0x8d, 0x8e, 0x8f, 0x82, 0x83, 0x86, 0x87, 0x88, 0x89].iter().enumerate()
    {
        jumps.extend_from_slice(&[0x0f, *cc]);
        jumps.extend_from_slice(&(((11 - k) * 6) as u32).to_le_bytes());
    }
    assert!(holds(&x86, &jumps), "x86_64's twelve jumps: {jumps:02x?} not in the executable");
    for (line, word) in [
        ("ldrb w4, [x0, x3]", 0x3863_6804u32),
        ("ldrsw x2, [x4]", 0xb980_0082),
        ("ldrsw x2, [x0, #8]", 0xb980_0802),
        ("ldrsw x3, [x0, #4]", 0xb980_0403),
        ("mvn x2, x2", 0xaa22_03e2),
        ("lsl x2, x2, #3", 0xd37d_f042),
        ("add x2, x2, x4", 0x8b04_0042),
        ("add x2, x2, xzr", 0x8b1f_0042),
        // Five instructions after its label: -5 words.
        ("b 1b", 0x17ff_fffb),
        ("b 1f", 0x1400_0001),
    ] {
        assert!(holds(&arm, &word.to_le_bytes()), "arm64 `{line}`: {word:08x} not in the executable");
    }
    // The forms of SHA-256 in hardware, jumped over: the bytes
    // GNU as (binutils 2.42) and llvm-mc-19 (`-mattr=+sha2`) give.
    for (line, bytes) in [
        ("sha256rnds2 %xmm0, %xmm1, %xmm2", &[0x0f, 0x38, 0xcb, 0xd1][..]),
        ("sha256rnds2 %xmm9, %xmm15", &[0x45, 0x0f, 0x38, 0xcb, 0xf9][..]),
        ("sha256msg1 %xmm11, %xmm12", &[0x45, 0x0f, 0x38, 0xcc, 0xe3][..]),
        ("sha256msg2 %xmm3, %xmm4", &[0x0f, 0x38, 0xcd, 0xe3][..]),
        ("pshufb %xmm9, %xmm2", &[0x66, 0x41, 0x0f, 0x38, 0x00, 0xd1][..]),
        ("pshufb 16(%r9), %xmm12", &[0x66, 0x45, 0x0f, 0x38, 0x00, 0x61, 0x10][..]),
        ("paddd %xmm13, %xmm2", &[0x66, 0x41, 0x0f, 0xfe, 0xd5][..]),
        ("palignr $8, %xmm9, %xmm10", &[0x66, 0x45, 0x0f, 0x3a, 0x0f, 0xd1, 0x08][..]),
        ("pshufd $177, %xmm8, %xmm3", &[0x66, 0x41, 0x0f, 0x70, 0xd8, 0xb1][..]),
        ("pblendw $15, %xmm2, %xmm11", &[0x66, 0x44, 0x0f, 0x3a, 0x0e, 0xda, 0x0f][..]),
        ("movdqa %xmm1, (%rdi)", &[0x66, 0x0f, 0x7f, 0x0f][..]),
        ("movdqa (%rsi), %xmm9", &[0x66, 0x44, 0x0f, 0x6f, 0x0e][..]),
        ("cpuid", &[0x0f, 0xa2][..]),
    ] {
        assert!(holds(&x86, bytes), "x86_64 `{line}`: {bytes:02x?} not in the executable");
    }
    for (line, word) in [
        ("sha256h q0, q1, v2.4s", 0x5e02_4020u32),
        ("sha256h2 q17, q8, v31.4s", 0x5e1f_5111),
        ("sha256su0 v31.4s, v16.4s", 0x5e28_2a1f),
        ("sha256su1 v19.4s, v27.4s, v5.4s", 0x5e05_6373),
        ("rev32 v31.16b, v15.16b", 0x6e20_09ff),
        ("mov v31.16b, v17.16b", 0x4eb1_1e3f),
        ("add v0.4s, v1.4s, v2.4s", 0x4ea2_8420),
        ("ld1 {v0.16b-v3.16b}, [x1], #64", 0x4cdf_2020),
        ("ld1 {v4.4s}, [x2]", 0x4c40_7844),
        ("st1 {v0.4s-v3.4s}, [x1], #64", 0x4c9f_2820),
        ("st1 {v4.4s}, [x2]", 0x4c00_7844),
        ("dup v5.2d, x3", 0x4e08_0c65),
        ("cmeq v6.16b, v1.16b, v2.16b", 0x6e22_8c26),
        ("and v7.16b, v1.16b, v2.16b", 0x4e22_1c27),
        ("addp v8.16b, v1.16b, v2.16b", 0x4e22_bc28),
        ("fmov x2, d1", 0x9e66_0022),
        ("and x2, x2, #255", 0x9240_1c42),
    ] {
        assert!(holds(&arm, &word.to_le_bytes()), "arm64 `{line}`: {word:08x} not in the executable");
    }
}
