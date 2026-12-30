//! Stage 2's arm64 encoder (N11, part 1), written in
//! LightScript and built with this repository's `lsc`: the instruction forms
//! the Apple-silicon work asked for on Oct 11, with labels and fixups (`compiler/arm64`).
//!
//! 1. `compiler/arm64/tests` prints two listings, `== encode` (every
//!    instruction form, one at a time) and `== fixups` (B, BL, B.cond and
//!    ADRP and ADD pairs to labels, forward and backward, after `link` at a
//!    fixed load address), one `<hex bytes>\t<LLVM's arm64 assembly>` line
//!    per instruction. Each listing's text must be its committed assembly
//!    source, `tests/compiler_arm64/<listing>.s`, line for line, and its
//!    bytes the bytes LLVM gives for that source, committed as
//!    `<listing>.hex`, so these tests need no LLVM tools. `== values` runs
//!    the instructions `movImm` writes for each constant, `== bitmasks`
//!    checks the encoding of every logical immediate, and `== errors` shows
//!    what `place`, `refer` and `link` refuse, how far each branch form
//!    reaches, the values the logical forms refuse, and the operands of the
//!    pair forms and the single-register write-back forms that Arm leaves
//!    unpredictable.
//! 2. Where clang assembles for arm64, each `.hex` is made again from its
//!    `.s` and must not change: `encode.hex` from the object's code, and
//!    `fixups.hex` from the code once ld.lld has linked it where the program
//!    links it. A clang that cannot assemble for arm64 skips that, except in
//!    CI (`CI` or `LSC_CI_HOME` set and non-empty), where it fails; without ld.lld, `fixups.hex` is not
//!    made again.
//! 3. Another package cannot put `sp` in a field where 31 means `xzr`,
//!    `xzr` in one where it means `sp`, or make a `Reg` numbered 31:
//!    `lsc check` refuses each.
//!
//! 4. `compiler/examples/arm64` writes `hi`, a static arm64 Linux ELF
//!    executable (`compiler/elf` for `arm64Linux()`) whose code makes the
//!    system calls `write(1, "hi\n", 3)` and `exit(0)`. Its headers and code
//!    are checked everywhere; running it needs a machine that runs arm64
//!    Linux code (arm64 Linux, or Linux with qemu-user for arm64), and is
//!    skipped where the kernel refuses it, unless `LSC_ARM64_RUNS` is set.
//! 5. From another package, `compiler/elf` lays out a machine's segments
//!    on the page the machine gives, and refuses a page that is not a
//!    power of two.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/compiler_arm64").join(name)
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-arm64")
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

/// The encoder test program's output, built and run once for every test.
fn listings() -> &'static str {
    static OUTPUT: OnceLock<String> = OnceLock::new();
    OUTPUT.get_or_init(|| {
        let program = scratch("listings").join("arm64-tests");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "--dev", "compiler/arm64/tests", "-o"])
            .arg(&program)
            .output()
            .unwrap();
        succeeded("lsc build compiler/arm64/tests", output);
        let output = Command::new(&program).output().unwrap();
        String::from_utf8(succeeded("compiler/arm64/tests", output)).unwrap()
    })
}

/// The lines of the program's output from `== name` to the next `== `.
fn section(name: &str) -> Vec<&'static str> {
    let heading = format!("== {name}");
    let lines: Vec<&str> = listings()
        .lines()
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.starts_with("== "))
        .collect();
    assert!(!lines.is_empty(), "the program printed no `{heading}` section:\n{}", listings());
    lines
}

/// The `(hex, text)` lines of one listing of the program's output.
fn listing(name: &str) -> Vec<(String, String)> {
    section(name)
        .into_iter()
        .map(|line| {
            let (hex, text) =
                line.split_once('\t').unwrap_or_else(|| panic!("not `<hex>\\t<text>`: {line:?}"));
            (hex.to_string(), text.to_string())
        })
        .collect()
}

/// The lines of a committed fixture, without comments and blank lines.
fn fixture_lines(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(fixture(name)).unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// A `.s` line that is an instruction: after its labels, if any, comes
/// something that is not a directive. `.Ltop: nop` is one; `.text` and the
/// data's `.Ld0: .space 8` are not.
fn is_instruction(line: &str) -> bool {
    let mut rest = line.trim();
    while let Some((label, after)) = rest.split_once(':') {
        if label.is_empty() || label.contains(char::is_whitespace) {
            break;
        }
        rest = after.trim_start();
    }
    !rest.is_empty() && !rest.starts_with('.')
}

/// The instructions of `<name>.s`.
fn source(name: &str) -> Vec<String> {
    fixture_lines(&format!("{name}.s")).into_iter().filter(|line| is_instruction(line)).collect()
}

/// The program's listing `name` against `<name>.s` and `<name>.hex`.
fn compare_with_fixtures(name: &str) -> usize {
    let got = listing(name);
    let texts = source(name);
    let hexes = fixture_lines(&format!("{name}.hex"));
    assert_eq!(texts.len(), hexes.len(), "{name}.s and {name}.hex have different lengths");
    assert_eq!(
        got.len(),
        texts.len(),
        "the `== {name}` listing has {} instructions, {name}.s has {}",
        got.len(),
        texts.len()
    );
    let mut failures = Vec::new();
    for (index, ((hex, text), (want_text, want_hex))) in got.iter().zip(texts.iter().zip(&hexes)).enumerate()
    {
        if text != want_text {
            failures.push(format!(
                "instruction {index}: the program prints `{text}`, {name}.s has `{want_text}`"
            ));
        } else if hex != want_hex {
            failures.push(format!("`{text}`: the encoder gives {hex}, LLVM gives {want_hex}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ:\n{}", failures.len(), got.len(), failures.join("\n"));
    got.len()
}

/// Every form over every register, the edge values of each field and every
/// condition:
/// - `movz`, `movk` and `movn` at each shift; `svc`; `udf`; `brk`; `isb`; `yield`;
///   `adrp` by pages either way, and `adr` by bytes either way;
/// - `add`, `sub` and `cmp` with a 12-bit immediate, shifted or not, and
///   between registers; `mov` between registers and to and from `sp`;
/// - `ldr` and `str` of a doubleword, and the narrow loads and stores
///   (`ldr`/`str` of a word, `ldrh`/`strh`, `ldrb`/`strb`, and the
///   sign-extending `ldrsw`, `ldrsh`, `ldrsb`), with an unsigned offset;
/// - `stp` and `ldp` with a signed offset, pre-index and post-index;
/// - `csel`, `csinc` and `cset`;
/// - `mul`, `madd`, `msub`, `smulh`, `umulh`, `sdiv` and `udiv`; the shifts by
///   a register; `and`, `orr`, `eor`, `ands`, `bic` and `orn` between
///   registers and (but `bic`, `orn`) with a logical immediate; `tst`, `mvn`,
///   `neg` and `negs`; `adds`, `subs` and `cmn`; `adc`, `adcs`, `sbc` and
///   `sbcs`; `cmp` with `asr`; `mov` of a `w` register; `ubfm`, `sbfm` and
///   their shifts and extensions; `ror` by an immediate and `extr`; `ror`
///   of `w` registers by an immediate and by a register, over the spread;
///   one doubleword pushed and popped (pre- and post-index), at an unscaled
///   offset, or at a register offset, and the byte forms; `cbz`, `cbnz`, `br`
///   and `blr`; `ldar`, `stlr`, `ldaxr` and `stlxr` of a doubleword, a word,
///   a halfword and a byte, and `clrex`; LSE's `ldaddal`, `swpal` and
///   `casal` at each size over the spread (encode.s enables the `lse`
///   extension; arm64 macOS's atomics);
///   `mrs` and `msr` of the thread pointer, `tpidr_el0`; `mrs` of
///   `cntvct_el0`, and of a register by its encoding at each field's ends
///   and at the two Apple timers that runtime/darwin.lsc reads. A form whose
///   fields another form shares goes over a spread of registers, not every
///   pair;
/// - at float64 and float32, `fadd` and `fmov` to and from a general
///   register; over the spread, `fsub`, `fmul`, `fdiv`, `fcmp`, `fsqrt`,
///   `scvtf`, `ucvtf`, `fcvtzs` and `fcvtzu`; `fcvt` either way; `stp` and
///   `ldp` of `d` registers with a signed offset, pre-index and post-index;
///   `mrs` and `msr` of `fpcr` and `fpsr`;
/// - for the secret units' wipe and its probe (runtime/crypto.lsc,
///   `wipeBelow`; tests/compiler_lsc_secrets), on v0 to v31: `movi` of a
///   byte to all 16 lanes, `mov vN.d[1]` from a general register or `xzr`,
///   and `str` of a `q` register with an unsigned offset;
/// - for SHA-256 in hardware (encode.s enables the `sha2`
///   extension), on v0 to v31: `sha256h`, `sha256h2`, `sha256su0`,
///   `sha256su1`, `rev32` of bytes, `mov` of a whole register and `add` of
///   four words; `ld1` and `st1` of one to four registers in each
///   arrangement, wrapping after v31, with and without the post-index;
/// - `b`, `bl` and `b.<cc>` either way; `ret`; `nop`;
/// - the words `movImm` writes for each constant of `== values`;
/// - for the bare-metal boot stub (tests/compiler_arm64_assemble.rs): `mrs`
///   from and `msr` to each system register the stub names, `msr` to
///   `daifset`, `daifclr` and `spsel`; `tlbi vmalle1`, `ic iallu` and `dc
///   ivac`; `dsb` and `dmb` with each option; `eret`, `wfi`, `wfe`, `hvc` and
///   `smc`; `rev` of `x` and `w` registers, `rbit` and `clz` (the codegen's
///   `ctz` and `clz`), over every pair; `tbz` and `tbnz`
///   (a `w` register below bit 32, an `x` one from it), a literal `ldr`, and
///   the `w` forms of `cbz` and `cbnz`, through every register to the edge
///   offsets; `subs` with an immediate, and `cmp` and `add` of `w` registers,
///   over the spread; `movz` and `movk` of `w` registers; `ldrb` post-index,
///   `strb` pre-index and `stxr` over the spread; and the 32-bit `add`,
///   `sub`, `mul`, `and`, `orr`, `eor`, `sub` with an immediate, `lsl` by an
///   immediate and the 32-bit logical immediates that fused `uint32`
///   arithmetic uses (`armZx32Fused`); and the forms of `splitByte`'s
///   arm64 byte scan: `dup` of a doubleword, `cmeq`, `and` and `addp` of
///   bytes, and `fmov` into a general register.
#[test]
fn every_instruction_form_encodes_as_llvm_does() {
    let count = compare_with_fixtures("encode");
    assert_eq!(count, 6712, "the encode listing's length changed: update this count with the fixtures");
}

/// Forward and backward `b`, `b.<cc>` (each condition), `cbz`, `cbnz`, `bl`,
/// `adr`, and `adrp` and `add :lo12:` pairs to data at offsets 0, 8, 4095
/// and 4096 past a page boundary and a megabyte on; a label used before and
/// after it is placed, and a branch to itself. Every field holds what ld.lld
/// puts there.
#[test]
fn labels_and_fixups_land_where_ld_lld_puts_them() {
    let count = compare_with_fixtures("fixups");
    assert_eq!(count, 81, "the fixups listing's length changed: update this count with the fixtures");
}

/// `bitmask` gives each of the 5334 logical immediates (every element size,
/// count of ones and rotation, each built without `bitmask`) the N:immr:imms
/// the architecture gives it, and refuses 0, all ones and values that are
/// not a repeated, rotated run of ones. LLVM checks a sample of them as AND,
/// ORR, EOR, ANDS and TST in `== encode`.
#[test]
fn bitmask_encodes_every_logical_immediate() {
    assert_eq!(
        section("bitmasks"),
        ["bitmask: 5334 of 5334 logical immediates round trip", "bitmask: 6 of 6 other values refused"]
    );
}

/// Each constant takes as few instructions as MOVZ or MOVN then MOVK can,
/// and running the words the program wrote gives the constant.
#[test]
fn mov_imm_loads_each_constant_in_the_fewest_instructions() {
    assert_eq!(
        section("values"),
        [
            "0: 1 instruction, ok",
            "1: 1 instruction, ok",
            "-1: 1 instruction, ok",
            "4660: 1 instruction, ok",
            "65535: 1 instruction, ok",
            "65536: 1 instruction, ok",
            "305419896: 2 instructions, ok",
            "-2: 1 instruction, ok",
            "-65536: 1 instruction, ok",
            "-65537: 1 instruction, ok",
            "281470681808895: 2 instructions, ok",
            "1311768467463790320: 4 instructions, ok",
            "-1311768467463790321: 4 instructions, ok",
            "9223372036854775807: 1 instruction, ok",
            "-9223372036854775808: 1 instruction, ok",
        ]
    );
}

/// `place` refuses a label placed twice and a label number these labels
/// never made; each instruction that names a label refuses that label too,
/// and then leaves the code as it was (one `b`); `link` refuses a label never
/// placed, a branch target that is not whole words away, and a target beyond
/// a form's reach or below address 0. From 0x10000000, B reaches 2^27 - 4
/// bytes forward and 2^27 back, B.cond, CBZ and CBNZ 2^20 - 4 and 2^20, ADR
/// 2^20 - 1 bytes forward and 2^20 back, and ADRP 2^20 - 1 pages forward and
/// back to page 0; from 0x100001000, ADRP reaches 2^20 pages back. `link`
/// clears each field before it fills it, so
/// linking again gives the words one link gives, at the same address or
/// after another. The logical forms refuse a value that no logical
/// immediate holds.
#[test]
fn place_refer_and_link_refuse_what_they_cannot_fill() {
    assert_eq!(
        section("errors"),
        [
            "unplaced: label 0 is used but never placed",
            "placed: ok",
            "placed again: label 0 is placed twice",
            "another's label: label 1 was not made by these labels",
            "b to another's label: label 1 was not made by these labels, 00 00 00 14",
            "bl to another's label: label 1 was not made by these labels, 00 00 00 14",
            "b.eq to another's label: label 1 was not made by these labels, 00 00 00 14",
            "adrp of another's label: label 1 was not made by these labels, 00 00 00 14",
            "add of another's label: label 1 was not made by these labels, 00 00 00 14",
            "adr of another's label: label 1 was not made by these labels, 00 00 00 14",
            "b by 2 bytes: ok, ok, label 0 is 2 bytes away, not a whole number of words, 00 00 00 14",
            "b farthest forward: ok, ok, ok, ff ff ff 15",
            "b past it: ok, ok, label 0 is 134217728 bytes away, beyond B's 128 MiB, 00 00 00 14",
            "b farthest back: ok, ok, ok, 00 00 00 16",
            "b before it: ok, ok, label 0 is -134217732 bytes away, beyond B's 128 MiB, 00 00 00 14",
            "b.eq farthest forward: ok, ok, ok, e0 ff 7f 54",
            "b.eq past it: ok, ok, label 0 is 1048576 bytes away, beyond B.cond's 1 MiB, 00 00 00 54",
            "b.eq farthest back: ok, ok, ok, 00 00 80 54",
            "b.eq before it: ok, ok, label 0 is -1048580 bytes away, beyond B.cond's 1 MiB, 00 00 00 54",
            "cbz x3 farthest forward: ok, ok, ok, e3 ff 7f b4",
            "cbz x3 past it: ok, ok, label 0 is 1048576 bytes away, beyond B.cond's 1 MiB, 03 00 00 b4",
            "cbnz x7 farthest back: ok, ok, ok, 07 00 80 b5",
            "cbnz x7 before it: ok, ok, label 0 is -1048580 bytes away, beyond B.cond's 1 MiB, 07 00 00 b5",
            "adrp farthest forward: ok, ok, ok, e0 ff 7f f0",
            "adrp past it: ok, ok, label 0 is 1048576 pages away, beyond ADRP's 4 GiB, 00 00 00 90",
            "adrp to address 0: ok, ok, ok, 00 00 f8 90",
            "adrp below address 0: ok, ok, label 0 is out of range, 00 00 00 90",
            "adrp farthest back: ok, ok, ok, 00 00 80 90",
            "adrp before it: ok, ok, label 0 is -1048577 pages away, beyond ADRP's 4 GiB, 00 00 00 90",
            "adr farthest forward: ok, ok, ok, e0 ff 7f 70",
            "adr past it: ok, ok, label 0 is 1048576 bytes away, beyond ADR's 1 MiB, 00 00 00 10",
            "adr farthest back: ok, ok, ok, 00 00 80 10",
            "adr before it: ok, ok, label 0 is -1048577 bytes away, beyond ADR's 1 MiB, 00 00 00 10",
            "linked again: the same words: 05 00 00 14 04 00 00 94 60 00 00 54 80 00 00 d0 00 14 0d 91 1f 20 03 d5; \
             at 0x10000800: 05 00 00 14 04 00 00 94 60 00 00 54 80 00 00 d0 00 14 2d 91 1f 20 03 d5",
            // The pair forms refuse what Arm leaves unpredictable (llvm-mc's
            // assembler or disassembler flags each), and encode the
            // neighbours it does not.
            "stp x0, x1, [x0, #-16]!: the write-back base x0 is also moved, which is unpredictable",
            "stp x0, x1, [x1], #-16: the write-back base x1 is also moved, which is unpredictable",
            "ldp x2, x3, [x2, #-16]!: the write-back base x2 is also moved, which is unpredictable",
            "ldp x2, x3, [x3], #-16: the write-back base x3 is also moved, which is unpredictable",
            "ldp x4, x4, [x5, #-16]: ldp loads x4 twice, which is unpredictable",
            "ldp xzr, xzr, [x6, #-16]!: ldp loads xzr twice, which is unpredictable",
            "ldp x7, x7, [sp], #-16: ldp loads x7 twice, which is unpredictable",
            "stp x0, x1, [x0, #-16]: 00 04 3f a9",
            "ldp x2, x3, [x2, #-16]: 42 0c 7f a9",
            "stp x4, x4, [x5, #-16]: a4 10 3f a9",
            "stp xzr, x30, [sp, #-16]!: ff 7b bf a9",
            // So do the single-register write-back forms.
            "str x0, [x0, #-16]!: the write-back base x0 is also moved, which is unpredictable",
            "str x1, [x1], #-16: the write-back base x1 is also moved, which is unpredictable",
            "ldr x2, [x2, #-16]!: the write-back base x2 is also moved, which is unpredictable",
            "ldr x3, [x3], #-16: the write-back base x3 is also moved, which is unpredictable",
            "str xzr, [sp, #-16]!: ff 0f 1f f8",
            "ldr x4, [x5], #-16: a4 04 5f f8",
            "stur x6, [x6, #-16]: c6 00 1f f8",
            // So does stlxr, as llvm-mc-18 does: "unpredictable STXR
            // instruction, status is also a source".
            "stlxr w0, x0, [x1]: the status w0 is also the stored x0, which is unpredictable, 0 bytes",
            "stlxr w1, x0, [x1]: the status w1 is also the base x1, which is unpredictable, 0 bytes",
            "stlxr wzr, xzr, [x0]: the status wzr is also the stored xzr, which is unpredictable, 0 bytes",
            "stlxr w4, x3, [x1]: 23 fc 04 c8",
            "stlxr wzr, x0, [sp]: e0 ff 1f c8",
            "stlxr w0, x1, [sp]: e1 ff 00 c8",
            // The logical forms refuse a value no logical immediate holds.
            "and x0, x1, #0: no logical immediate holds 0, 0 bytes",
            "and x0, x1, #-1: no logical immediate holds -1, 0 bytes",
            "and x0, x1, #5: no logical immediate holds 5, 0 bytes",
            "and x0, x1, #255: 20 1c 40 92",
        ]
    );
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()).into()
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn u64_at(bytes: &[u8], at: usize) -> usize {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize
}

/// The `.text` section of the 64-bit little-endian ELF file at `path`, an
/// object or an executable.
fn text_of(path: &Path) -> Vec<u8> {
    let elf = std::fs::read(path).unwrap();
    assert_eq!(
        elf[..6],
        [0x7f, b'E', b'L', b'F', 2, 1],
        "{}: not a 64-bit little-endian ELF file",
        path.display()
    );
    let (sections, size, count) = (u64_at(&elf, 0x28), u16_at(&elf, 0x3a), u16_at(&elf, 0x3c));
    let header = |index: usize| sections + index * size;
    let names = u64_at(&elf, header(u16_at(&elf, 0x3e)) + 0x18);
    (0..count)
        .map(header)
        .find(|&at| {
            let name = &elf[names + u32_at(&elf, at)..];
            name.split(|&byte| byte == 0).next() == Some(b".text")
        })
        .map(|at| {
            let offset = u64_at(&elf, at + 0x18);
            elf[offset..offset + u64_at(&elf, at + 0x20)].to_vec()
        })
        .unwrap_or_else(|| panic!("{}: no .text section", path.display()))
}

/// clang (`CC`, else `clang`) for arm64 Linux: `args`, then `-o out`. An
/// error when there is no clang to run.
fn clang(args: &[&str], inputs: &[&Path], out: &Path) -> std::io::Result<Output> {
    Command::new(std::env::var("CC").unwrap_or_else(|_| "clang".to_string()))
        .arg("--target=aarch64-linux-gnu")
        .args(args)
        .args(inputs)
        .arg("-o")
        .arg(out)
        .output()
}

/// clang's assembler on `source`, to `object`.
fn assemble(source: &Path, object: &Path) -> std::io::Result<Output> {
    clang(&["-c"], &[source], object)
}

/// ld.lld on `object`, the text at 0x1000004a8 and `.bss` at 0x100004000,
/// where `compiler/arm64/tests` links its fixups (`textAddress` and
/// `dataAddress`).
fn link(object: &Path, executable: &Path) -> std::io::Result<Output> {
    clang(
        &[
            "-nostdlib",
            "-static",
            "-fuse-ld=lld",
            "-Wl,--no-relax,-Ttext=0x1000004a8,--section-start=.bss=0x100004000",
            "-Wl,-e,0x1000004a8",
        ],
        &[object],
        executable,
    )
}

/// Whether this run writes the fixtures instead of checking them, as
///   LSC_REWRITE_FIXTURES=1 cargo test --release --test compiler_arm64 \
///     the_expected_bytes_are_what_llvm_gives
/// does: encode.s from the program's `== encode` listing, then each `.hex`
/// from what clang and ld.lld give. fixups.s is written by hand. The other
/// tests then check the program against the new files.
fn rewriting() -> bool {
    std::env::var_os("LSC_REWRITE_FIXTURES").is_some()
}

/// Writes fixture `name`: its leading comments and directives as they are,
/// then `lines`.
fn rewrite(name: &str, lines: &[String]) {
    let path = fixture(name);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut text: String = old
        .lines()
        .take_while(|line| line.starts_with('#') || !is_instruction(line))
        .map(|line| format!("{line}\n"))
        .collect();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&path, text).unwrap();
}

/// A register field's 31 is `sp` or `xzr` by the field, and each meaning is
/// its own type, so no other package can give a field the other one, or
/// make a `Reg` that is either: `lsc check` refuses each, and accepts the
/// control, which gives a load's base the `sp` it means. Nor can it give a
/// logical form a `Bitmask` it built, such as Arm's reserved N=1,
/// imms=63: the forms take the value.
#[test]
fn no_other_package_can_give_a_field_the_other_31() {
    let encoder = root().join("compiler/arm64");
    let cases = [
        ("control", "arm64.ldrImm(mut code, arm64.x0(), arm64.sp(), 0)", None),
        (
            "xzr-base",
            "arm64.ldrImm(mut code, arm64.x0(), arm64.xzr(), 0)",
            Some("expected `arm64.Reg | arm64.Sp`, found `arm64.Zr`"),
        ),
        (
            "sp-destination",
            "arm64.addReg(mut code, arm64.sp(), arm64.x0(), arm64.x1())",
            Some("expected `arm64.Reg | arm64.Zr`, found `arm64.Sp`"),
        ),
        (
            "register-31",
            "arm64.movReg(mut code, arm64.x0(), arm64.Reg(n: 31))",
            Some("cannot prove that the value fits in `int in 0..30`: it is in 31..31"),
        ),
        (
            "reserved-bitmask",
            "arm64.andImm(mut code, arm64.x0(), arm64.x1(), arm64.Bitmask(field: 4159))",
            Some("found `arm64.Bitmask`"),
        ),
    ];
    for (name, call, expected) in cases {
        let package = scratch(&format!("other-31-{name}"));
        let manifest = format!(
            "Package(\n  name: \"probe/other_31\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
             deps: [Dep(name: \"arm64\", path: {:?})]\n)\n",
            encoder.display().to_string()
        );
        std::fs::write(package.join("package.lsc"), manifest).unwrap();
        let source = format!(
            "import arm64\n\nfn main[log]():\n  mut code = Bytes.withCapacity(16)\n  {call}\n  \
             print(code.length())\n"
        );
        std::fs::write(package.join("main.lsc"), source).unwrap();
        let lsc = || {
            let mut command = Command::new(lsc_test_compiler::path());
            command.current_dir(&package);
            command
        };
        // `lsc pkg lock` checks the program too, and may be the one to refuse it.
        let locked = lsc().args(["pkg", "lock", "."]).output().unwrap();
        let checked = lsc().args(["check", "--dev", "."]).output().unwrap();
        let stderr = format!(
            "{}{}",
            String::from_utf8_lossy(&locked.stderr),
            String::from_utf8_lossy(&checked.stderr)
        );
        match expected {
            None => assert!(checked.status.success(), "{name}: lsc check refused it:\n{stderr}"),
            Some(expected) => {
                assert!(!checked.status.success(), "{name}: lsc check accepted it");
                assert!(stderr.contains(expected), "{name}: expected {expected:?} in:\n{stderr}");
            }
        }
    }
}

/// The committed `.hex` files are what clang and ld.lld give for the
/// committed `.s` files today. A clang that cannot assemble a `nop` for
/// arm64 skips this, except in CI; a missing ld.lld skips `fixups.hex`.
/// With `LSC_REWRITE_FIXTURES` set, it writes them instead (`rewriting`).
#[test]
fn the_expected_bytes_are_what_llvm_gives() {
    let directory = scratch("llvm");
    let probe = directory.join("probe.s");
    std::fs::write(&probe, ".text\nnop\n").unwrap();
    let probe_object = directory.join("probe.o");
    let assembles = assemble(&probe, &probe_object).is_ok_and(|output| output.status.success());
    assert!(
        assembles || !ci::on_ci(),
        "clang on PATH cannot assemble for arm64 (--target=aarch64-linux-gnu), and `CI` or `LSC_CI_HOME` is set"
    );
    if !assembles {
        eprintln!("skipping the LLVM check: clang on PATH cannot assemble for arm64");
        return;
    }
    let links = link(&probe_object, &directory.join("probe")).is_ok_and(|output| output.status.success());
    if !links {
        eprintln!("not making fixups.hex again: clang cannot link for arm64 with ld.lld");
    }
    assert!(
        !rewriting() || links,
        "LSC_REWRITE_FIXTURES needs clang to link for arm64 with ld.lld, to write fixups.hex"
    );
    if rewriting() {
        let texts: Vec<String> = listing("encode").into_iter().map(|(_, text)| text).collect();
        rewrite("encode.s", &texts);
    }
    let names: &[&str] = if links { &["encode", "fixups"] } else { &["encode"] };
    for &name in names {
        let object = directory.join(format!("{name}.o"));
        succeeded(&format!("clang -c {name}.s"), assemble(&fixture(&format!("{name}.s")), &object).unwrap());
        let code = if name == "fixups" {
            let executable = directory.join(name);
            succeeded(&format!("ld.lld {name}.o"), link(&object, &executable).unwrap());
            text_of(&executable)
        } else {
            text_of(&object)
        };
        let made: Vec<String> = code
            .chunks(4)
            .map(|word| word.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" "))
            .collect();
        if rewriting() {
            rewrite(&format!("{name}.hex"), &made);
            continue;
        }
        let committed = fixture_lines(&format!("{name}.hex"));
        let texts = source(name);
        assert_eq!(made.len(), committed.len(), "LLVM gives {} instructions for {name}.s", made.len());
        let failures: Vec<String> = made
            .iter()
            .zip(&committed)
            .zip(&texts)
            .filter(|((made, committed), _)| made != committed)
            .map(|((made, committed), text)| {
                format!("`{text}`: LLVM gives {made}, {name}.hex has {committed}")
            })
            .collect();
        assert!(failures.is_empty(), "{name}.hex is stale:\n{}", failures.join("\n"));
    }
}

/// The `hi` executable that `compiler/examples/arm64` writes, made once.
fn hi() -> &'static Path {
    static HI: OnceLock<PathBuf> = OnceLock::new();
    HI.get_or_init(|| {
        let directory = scratch("hi");
        let writer = directory.join("hi-writer");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "compiler/examples/arm64", "-o"])
            .arg(&writer)
            .output()
            .unwrap();
        succeeded("lsc build compiler/examples/arm64", output);
        let hi = directory.join("hi");
        let output = Command::new(&writer).arg(&hi).output().unwrap();
        succeeded("hi-writer", output);
        hi
    })
}

/// 65824 bytes: 232 of headers, 8 of padding to 16 bytes, 36 of code, zeros
/// to the 64 KiB page at 0x10000, the 3 bytes of `hi\n`, the 23 bytes of
/// section names, 6 bytes of padding and 4 section headers of 64 bytes. The
/// machine is EM_AARCH64; the entry point is the first code word, 0x4000f0;
/// the mode is 0755. The text segment maps the headers and the code read
/// and execute at 0x400000; the data segment maps `hi\n` read and write at
/// 0x410000; both align to 64 KiB, the largest arm64 Linux page. A
/// PT_GNU_STACK header asks for a stack that is read and write, not
/// execute. The code is the nine words LLVM gives for its assembly, with
/// the ADRP and ADD filled for `hi\n` at 0x410000.
#[test]
fn hi_has_the_stated_size_entry_point_mode_segments_and_code() {
    use std::os::unix::fs::PermissionsExt;
    let bytes = std::fs::read(hi()).unwrap();
    assert_eq!(bytes.len(), 65824);
    assert_eq!(std::fs::metadata(hi()).unwrap().permissions().mode() & 0o7777, 0o755);
    assert_eq!(bytes[..8], [0x7f, b'E', b'L', b'F', 2, 1, 1, 0], "64-bit, little-endian, System V");
    assert_eq!(u16_at(&bytes, 16), 2, "ET_EXEC");
    assert_eq!(u16_at(&bytes, 18), 183, "EM_AARCH64");
    assert_eq!(u64_at(&bytes, 24), 0x4000f0, "e_entry");
    assert_eq!(u64_at(&bytes, 32), 64, "e_phoff");
    assert_eq!(u16_at(&bytes, 56), 3, "e_phnum");
    // p_type, p_flags, p_offset, p_vaddr, p_filesz and p_align of each.
    let segment = |at: usize| {
        (
            u32_at(&bytes, at),
            u32_at(&bytes, at + 4),
            u64_at(&bytes, at + 8),
            u64_at(&bytes, at + 16),
            u64_at(&bytes, at + 32),
            u64_at(&bytes, at + 48),
        )
    };
    assert_eq!(segment(64), (1, 5, 0, 0x400000, 240 + 36, 0x10000), "text: PT_LOAD, R and X");
    assert_eq!(segment(64 + 56), (1, 6, 0x10000, 0x410000, 3, 0x10000), "data: PT_LOAD, R and W");
    assert_eq!(segment(64 + 2 * 56), (0x6474e551, 6, 0, 0, 0, 16), "stack: PT_GNU_STACK, R and W");
    assert_eq!(bytes[64 + 3 * 56..0xf0], [0; 8], "padding to the text's 16-byte alignment");
    let code: Vec<u32> =
        bytes[0xf0..0xf0 + 36].chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    assert_eq!(
        code,
        [
            0xd2800020, // mov x0, #0x1
            0x90000081, // adrp x1, 0x410000
            0x91000021, // add x1, x1, #0x0
            0xd2800062, // mov x2, #0x3
            0xd2800808, // mov x8, #0x40
            0xd4000001, // svc #0
            0xd2800000, // mov x0, #0x0
            0xd2800ba8, // mov x8, #0x5d
            0xd4000001, // svc #0
        ]
    );
    assert_eq!(&bytes[0x10000..0x10003], b"hi\n");
}

/// Whether starting an arm64 executable failed only because this machine
/// does not run arm64 Linux code: the kernel's ENOEXEC (os error 8). With
/// `LSC_ARM64_RUNS` set, as on a build host that runs it through qemu-user, that
/// is a failure too.
fn cannot_run_arm64(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none()
}

/// `hi` runs where arm64 Linux code runs: on arm64 Linux, or on Linux with
/// qemu-user registered for arm64 binaries (`binfmt_misc`), as on a build host.
/// Elsewhere the kernel refuses to start it, and this is skipped; any
/// other error fails.
#[cfg(target_os = "linux")]
#[test]
fn hi_prints_hi_and_exits_0_where_arm64_linux_code_runs() {
    let output = match Command::new(hi()).output() {
        Ok(output) => output,
        Err(error) if cannot_run_arm64(&error) => {
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            return;
        }
        Err(error) => panic!("running hi: {error}"),
    };
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hi\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
}

/// A program in another package that lays out a 4-byte text and a 1-byte
/// data for EM_AARCH64 on each page, and prints where the data goes and
/// the first PT_LOAD's p_align, or the error.
const PAGE_PROBE: &str = r#"import elf

fn probe[log](page: int in 4096..65536):
  machine = elf.Machine(number: 183, page: page)
  mut text = Bytes.withCapacity(4)
  now text.pushU32Le(0xd65f03c0)
  mut data = Bytes.withCapacity(1)
  now data.push(1)
  file = elf.executableFor(machine, text, data, 0)
  if file is elf.ElfError:
    log(f'${page}: ${file.message}')
    return
  layout = elf.layoutFor(machine, text.length(), data.length())
  // The first program header's p_align, at 64 + 48.
  let align = 0
  for at in [119, 118, 117, 116, 115, 114, 113, 112]:
    byte = file.get(at) ?: uint8(0)
    now align = align.mul(256, saturate).add(int(byte), saturate)
  log(f'${page}: data at ${layout.data_offset}, p_align ${align}')

fn main[log]():
  probe(4096)
  probe(16384)
  probe(65536)
  probe(5000)
"#;

/// `Machine` is `pub`, so another package can give any page in its range:
/// the data goes on that page and p_align is that page, or, for a page that
/// is not a power of two, `executableFor` refuses it.
#[test]
fn another_package_gets_the_page_it_gives_or_an_error() {
    let package = scratch("page");
    let manifest = format!(
        "Package(\n  name: \"probe/page\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
         deps: [Dep(name: \"elf\", path: {:?})]\n)\n",
        root().join("compiler/elf").display().to_string()
    );
    std::fs::write(package.join("package.lsc"), manifest).unwrap();
    std::fs::write(package.join("main.lsc"), PAGE_PROBE).unwrap();
    let lsc = |args: &[&str]| {
        Command::new(lsc_test_compiler::path()).current_dir(&package).args(args).output().unwrap()
    };
    succeeded("lsc pkg lock", lsc(&["pkg", "lock", "."]));
    let probe = package.join("probe");
    succeeded("lsc build", lsc(&["build", ".", "-o", probe.to_str().unwrap()]));
    let printed = succeeded("the page probe", Command::new(&probe).output().unwrap());
    assert_eq!(
        String::from_utf8_lossy(&printed),
        "4096: data at 4096, p_align 4096\n\
         16384: data at 16384, p_align 16384\n\
         65536: data at 65536, p_align 65536\n\
         5000: the page size 5000 is not a power of two\n"
    );
}
