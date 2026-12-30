//! Stage 2's machine-code layer (N5, part 1), written in
//! LightScript and built with this repository's `lsc`: the x86_64 encoder
//! with its labels and fixups (`compiler/x86_64`), and the static ELF64
//! writer (`compiler/elf`).
//!
//! 1. `compiler/x86_64/tests` prints two listings, `== encode` (every
//!    instruction form, one at a time) and `== fixups` (jumps, calls and
//!    rip-relative `lea`s to labels, forward and backward, after `link`),
//!    one `<hex bytes>\t<GNU as Intel syntax>` line per instruction. Each
//!    listing's text must be its committed assembly source,
//!    `tests/compiler_x86_64/<listing>.s`, line for line, and its bytes the
//!    bytes GNU as gives for that source, committed as `<listing>.hex`, so
//!    these tests need no binutils. Then `== errors` shows what `place`,
//!    `refer` and `link` refuse.
//! 2. Where `as` and `objdump` are on PATH, each `.hex` is made again from
//!    its `.s` and must not change. A missing `as` skips that, except in CI
//!    (`CI` or `LSC_CI_HOME` set and non-empty), where it fails.
//! 3. `compiler/examples` writes `hi`, a static ELF executable whose code
//!    makes the system calls `write(1, "hi\n", 3)` and `exit(0)`. It has the
//!    size, entry point, mode and segments stated here, it runs, and
//!    `readelf -h -l` accepts it when present.
//!
//! Running `hi` and the binutils checks (2, and the last two of 3) are only
//! on x86_64 Linux: see `on_x86_64_linux`. Everything else reads bytes and
//! runs on every platform.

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
    root().join("tests/compiler_x86_64").join(name)
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-x86_64")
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

/// `lsc build` of the package in `package` (relative to the repository),
/// to `out`.
fn build(package: &str, out: &Path) {
    let output = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .args(["build", package, "-o"])
        .arg(out)
        .output()
        .unwrap();
    succeeded(&format!("lsc build {package}"), output);
}

/// The encoder test program's output, built and run once for every test.
fn listings() -> &'static str {
    static OUTPUT: OnceLock<String> = OnceLock::new();
    OUTPUT.get_or_init(|| {
        let program = scratch("listings").join("x86_64-tests");
        build("compiler/x86_64/tests", &program);
        let output = Command::new(&program).output().unwrap();
        String::from_utf8(succeeded("compiler/x86_64/tests", output)).unwrap()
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

/// A `.s` line that is an instruction: not a directive such as `.text`. A
/// label definition, `.Ltop: nop`, comes before its instruction.
fn is_instruction(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    !(first.starts_with('.') && !first.ends_with(':'))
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
            failures.push(format!("`{text}`: the encoder gives {hex}, GNU as gives {want_hex}"));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ:\n{}", failures.len(), got.len(), failures.join("\n"));
    got.len()
}

/// Every form over every register class, on rax to r15.
///
/// N5's list: `mov` (r64 from imm64 and imm32, r64 to and from r64 and memory
/// based on any register, with no, 8-bit and 32-bit displacements), `lea`
/// (memory and rip-relative), `add`, `or`, `and`, `sub`, `xor`, `cmp` and
/// `test` (r64,r64, r64,imm32 and r64,[base+disp]), `imul`, `neg`, `cqo`,
/// `idiv`, `setcc` with all 16 conditions, `movzx` from a byte register and a
/// byte in memory, `jmp` and `jcc` with rel32 and rel8, `call`, `ret`,
/// `push`, `pop`, `syscall` and `nop`.
///
/// N9's first additions:
/// - memory as `[base + index*scale + disp]`, every base with every index;
/// - 8, 16 and 32-bit loads (`movzx`, `movsx`, `movsxd`, `mov r32`) and
///   stores, including a byte store from `spl` to `dil`;
/// - `adc` and `sbb`, every ALU operation into memory from a register or
///   an immediate, `mov` of an immediate into memory, and `imul` by an
///   immediate;
/// - `not`, `mul`, one-operand `imul` and `div`;
/// - `rol`, `ror`, `shl`, `shr` and `sar` by cl and by a count, and `shld`
///   and `shrd`;
/// - `cmovcc` with all 16 conditions;
/// - `call` and `jmp` through a register or memory;
/// - `lock` with `add`, `sub`, `xadd` and `cmpxchg`, and `xchg`, the last
///   three at 8, 4, 2 and 1 bytes, with a byte form from `spl` to `dil`;
/// - `ud2`, `int3`, `mfence`, `pause`, `rep movsb` and `rep stosb`.
///
/// N9's floats (compiler/x86_64/sse.lsc), on xmm0 to xmm15:
/// - `movsd` and `movss` between registers, from memory and to memory;
/// - `add`, `mul`, `sub`, `min`, `div`, `max` and `sqrt` of float64 (`sd`)
///   and float32 (`ss`), and the four arithmetic forms with memory;
/// - `ucomisd`, `comisd`, `ucomiss` and `comiss`;
/// - `cvtss2sd`, `cvtsd2ss`, and `cvtsi2sd`, `cvttsd2si`, `cvtsd2si` and
///   their float32 forms to and from 64-bit registers;
/// - `movq` and `movd` between xmm and general registers;
/// - `andpd`, `andnpd`, `orpd`, `xorpd`, `andps` and `xorps`;
/// - `roundsd` and `roundss` with each rounding mode.
///
/// N9's thread-local storage: `mov` from `fs:[disp]` into every register,
/// which reads the thread pointer at `fs:[0]`.
///
/// The task switch's and thread start's lines: `mov
/// r32, imm32` and `xor r32, r32`, and `stmxcsr`, `ldmxcsr`, `fnstcw` and
/// `fldcw` with memory.
///
/// Valgrind's client request (tests/compiler_lsc_secrets/ctgrind.lsc):
/// `xchg` of two registers, which takes `90+r` with rax.
///
/// The secret units' wipe and its probe (runtime/crypto.lsc, `wipeBelow`;
/// tests/compiler_lsc_secrets): `pxor` between xmm registers, and
/// `movdqu` of an xmm register to memory.
///
/// lsc's x86_64 `CopyBytes` loop: `movdqu` of memory into an xmm
/// register.
///
/// The string search's 16 offsets at a time (runtime/strings.lsc,
/// `pairScan`): `pcmpeqb`, `pand`, `por` and `punpcklqdq` between xmm
/// registers, and `pmovmskb` from an xmm register into eax to r15d.
///
/// The `rotl32` op's lines (compiler/codegen/target_x86_64.lsc, `emitArith`
/// and `emitShiftImm`): `rol r32` by cl and by a count from 1 to 31, on eax
/// to r15d.
///
/// The safe point's flag test (compiler/codegen/target_x86_64.lsc,
/// `testCond`): `cmp qword ptr fs:[disp], imm`, with an imm8 and an imm32.
///
/// SHA-256 in hardware (compiler/x86_64/sse.lsc): `sha256rnds2`,
/// `sha256msg1`, `sha256msg2`, `pshufb`, `paddd`, and `palignr`, `pshufd`
/// and `pblendw` with an immediate, between xmm registers; `pshufb` and
/// `movdqa` with memory; and `cpuid`.
///
/// The 32-bit forms a `uint32` result computes in
/// (compiler/codegen/target_x86_64.lsc, `zx32Fused`): `add`, `or`, `and`,
/// `sub` and `xor` from a register, an immediate and memory; `imul` from a
/// register, memory and with an immediate; `neg`; `shl` by 1 to 31; and
/// `lea` into a 32-bit register.
///
/// The bit scans (compiler/codegen/target_x86_64.lsc, `emitBitScan`): `bsf`
/// and `bsr` over the register pairs and with memory over every base.
#[test]
fn every_instruction_form_encodes_as_gnu_as_does() {
    let count = compare_with_fixtures("encode");
    assert_eq!(count, 7717, "the encode listing's length changed: update this count with the fixtures");
}

/// Forward and backward `jmp`, `jcc` (each condition), `call` and `lea
/// [rip + label]`; a label used before and after it is placed, one at offset
/// 0, and a jump to itself. Every rel32 lands where GNU as puts it.
#[test]
fn labels_and_fixups_land_where_gnu_as_puts_them() {
    let count = compare_with_fixtures("fixups");
    assert_eq!(count, 64, "the fixups listing's length changed: update this count with the fixtures");
}

/// `place` refuses a label placed twice and a label number these labels
/// never made; `refer` refuses that label too, through each instruction
/// that names a label, which then leaves the code as it was (one `jmp`);
/// `link` refuses a label never placed and one beyond rel32. A `call`
/// reaches exactly 2^31 - 1 bytes forward and 2^31 back from its end.
/// `memIndex` refuses rsp as an index, and takes r12.
#[test]
fn place_refer_and_link_refuse_what_they_cannot_patch() {
    assert_eq!(
        section("errors"),
        [
            "unplaced: label 0 is used but never placed",
            "placed: ok",
            "placed again: label 0 is placed twice",
            "another's label: label 1 was not made by these labels",
            "refer another's label: label 1 was not made by these labels",
            "jmp to another's label: label 1 was not made by these labels, e9 00 00 00 00",
            "je to another's label: label 1 was not made by these labels, e9 00 00 00 00",
            "call to another's label: label 1 was not made by these labels, e9 00 00 00 00",
            "lea of another's label: label 1 was not made by these labels, e9 00 00 00 00",
            "farthest forward: ok, ok, e8 ff ff ff 7f",
            "past it: ok, label 0 is 2147483648 bytes away, beyond rel32, e8 00 00 00 00",
            "farthest back: ok, ok, e8 00 00 00 80",
            "before it: ok, label 0 is -2147483649 bytes away, beyond rel32, e8 00 00 00 00",
            "rsp as an index: rsp cannot be an index",
            "r12 as an index: ok",
        ]
    );
}

/// Only `memIndex` puts a register in a `Mem`'s index, so no other package
/// can make rsp one: `lsc check` refuses a register there, and refuses
/// `x86_64.Index`, which is not `pub`.
#[test]
fn no_other_package_can_make_rsp_an_index() {
    let encoder = root().join("compiler/x86_64");
    let cases = [
        ("register", "index: x86_64.rsp()", "expected `x86_64.Index | null`, found `x86_64.Reg`"),
        (
            "made",
            "index: x86_64.Index(reg: x86_64.rsp())",
            "`Index` in module `lsc/x86_64` is not `pub`: another package can use only its `pub` items",
        ),
    ];
    for (name, field, expected) in cases {
        let package = scratch(&format!("rsp-index-{name}"));
        let manifest = format!(
            "Package(\n  name: \"probe/rsp_index_{name}\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  \
             deps: [Dep(name: \"x86_64\", path: {:?})]\n)\n",
            encoder.display().to_string()
        );
        std::fs::write(package.join("package.lsc"), manifest).unwrap();
        let source = format!(
            "import x86_64\n\nfn main[log]():\n  m = x86_64.Mem(base: x86_64.rax(), {field}, scale: 0, disp: 0)\n  \
             print(m.scale)\n"
        );
        std::fs::write(package.join("main.lsc"), source).unwrap();
        let lsc = || {
            let mut command = Command::new(lsc_test_compiler::path());
            command.current_dir(&package);
            command
        };
        // `lsc pkg lock` checks the program too, and may be the one to refuse it.
        let locked = lsc().args(["pkg", "lock", "."]).output().unwrap();
        let checked = lsc().args(["check", "."]).output().unwrap();
        let stderr = format!(
            "{}{}",
            String::from_utf8_lossy(&locked.stderr),
            String::from_utf8_lossy(&checked.stderr)
        );
        assert!(!checked.status.success(), "{name}: lsc check accepted rsp as an index");
        assert!(stderr.contains(expected), "{name}: expected {expected:?} in:\n{stderr}");
    }
}

/// The `hi` executable that `compiler/examples` writes, made once.
fn hi() -> &'static Path {
    static HI: OnceLock<PathBuf> = OnceLock::new();
    HI.get_or_init(|| {
        let directory = scratch("hi");
        let writer = directory.join("hi-writer");
        build("compiler/examples", &writer);
        let hi = directory.join("hi");
        let output = Command::new(&writer).arg(&hi).output().unwrap();
        succeeded("hi-writer", output);
        hi
    })
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// 4384 bytes: 232 of headers, 8 of padding to 16 bytes, 42 of code, zeros
/// to the page at 0x1000, the 3 bytes of `hi\n`, the 23 bytes of section
/// names, 6 bytes of padding and 4 section headers of 64 bytes. The entry
/// point is the first code byte, 0x4000f0; the mode is 0755. The text
/// segment maps the headers and the code read and execute at 0x400000; the
/// data segment maps `hi\n` read and write at 0x401000; and a PT_GNU_STACK
/// header asks for a stack that is read and write, not execute.
#[test]
fn hi_has_the_stated_size_entry_point_mode_and_segments() {
    use std::os::unix::fs::PermissionsExt;
    let bytes = std::fs::read(hi()).unwrap();
    assert_eq!(bytes.len(), 4384);
    assert_eq!(std::fs::metadata(hi()).unwrap().permissions().mode() & 0o7777, 0o755);
    assert_eq!(bytes[..8], [0x7f, b'E', b'L', b'F', 2, 1, 1, 0], "64-bit, little-endian, System V");
    assert_eq!(u16_at(&bytes, 16), 2, "ET_EXEC");
    assert_eq!(u16_at(&bytes, 18), 62, "EM_X86_64");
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
    assert_eq!(segment(64), (1, 5, 0, 0x400000, 240 + 42, 0x1000), "text: PT_LOAD, R and X");
    assert_eq!(segment(64 + 56), (1, 6, 0x1000, 0x401000, 3, 0x1000), "data: PT_LOAD, R and W");
    assert_eq!(segment(64 + 2 * 56), (0x6474e551, 6, 0, 0, 0, 16), "stack: PT_GNU_STACK, R and W");
    assert_eq!(u64_at(&bytes, 64 + 2 * 56 + 40), 0, "PT_GNU_STACK's p_memsz");
    assert_eq!(bytes[64 + 3 * 56..0xf0], [0; 8], "padding to the text's 16-byte alignment");
    assert_eq!(&bytes[0x1000..0x1003], b"hi\n");
}

/// What needs an x86_64 Linux machine: running `hi`, and GNU binutils for
/// x86_64 on PATH. Elsewhere `hi` cannot run (the lsc release follower's
/// arm64 Mac, arm64 Linux boxes), and an `as`, `objdump` or `readelf` found
/// there may be Apple's or LLVM's, which assemble for another machine or
/// print differently.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod on_x86_64_linux {
    use super::*;
    use std::process::Stdio;

    /// Whether `tool --version` runs.
    fn available(tool: &str) -> bool {
        Command::new(tool).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
    }

    /// The bytes GNU as gives for each instruction of `<name>.s`, as
    /// `objdump -d` prints them: `   1c:\t48 89 c8 \tmov rax,rcx`.
    fn gnu_as_bytes(name: &str) -> Vec<String> {
        let directory = scratch("gnu-as");
        let object = directory.join(format!("{name}.o"));
        let source = fixture(&format!("{name}.s"));
        succeeded(
            &format!("as {name}.s"),
            Command::new("as").arg("-o").arg(&object).arg(&source).output().unwrap(),
        );
        let dump = succeeded(
            &format!("objdump {name}.o"),
            Command::new("objdump")
                .args(["-d", "-M", "intel", "--insn-width=16"])
                .arg(&object)
                .output()
                .unwrap(),
        );
        String::from_utf8(dump)
            .unwrap()
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let address = fields.next()?.trim();
                let bytes = fields.next()?.trim();
                let offset = address.strip_suffix(':')?;
                (!offset.is_empty() && offset.chars().all(|c| c.is_ascii_hexdigit()))
                    .then(|| bytes.to_string())
            })
            .collect()
    }

    /// The committed `.hex` files are what GNU as gives for the committed
    /// `.s` files today. Without `as` or `objdump`, this fails in CI and
    /// skips elsewhere.
    #[test]
    fn the_expected_bytes_are_what_gnu_as_gives() {
        let found = available("as") && available("objdump");
        assert!(
            found || !crate::ci::on_ci(),
            "`as` or `objdump` is not on PATH, and `CI` or `LSC_CI_HOME` is set"
        );
        if !found {
            eprintln!("skipping the GNU as check: `as` or `objdump` is not on PATH");
            return;
        }
        for name in ["encode", "fixups"] {
            let made = gnu_as_bytes(name);
            let committed = fixture_lines(&format!("{name}.hex"));
            let texts = source(name);
            assert_eq!(made.len(), committed.len(), "GNU as gives {} instructions for {name}.s", made.len());
            let failures: Vec<String> = made
                .iter()
                .zip(&committed)
                .zip(&texts)
                .filter(|((made, committed), _)| made != committed)
                .map(|((made, committed), text)| {
                    format!("`{text}`: GNU as gives {made}, {name}.hex has {committed}")
                })
                .collect();
            assert!(failures.is_empty(), "{name}.hex is stale:\n{}", failures.join("\n"));
        }
    }

    #[test]
    fn hi_prints_hi_and_exits_0() {
        let output = Command::new(hi()).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "hi\n");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
    }

    /// `readelf -h -l` reads the file without a warning, when it is on PATH.
    #[test]
    fn readelf_accepts_hi() {
        if !available("readelf") {
            eprintln!("skipping the readelf check: `readelf` is not on PATH");
            return;
        }
        let output = Command::new("readelf").args(["-h", "-l", "-W"]).arg(hi()).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let stdout = String::from_utf8(succeeded("readelf", output)).unwrap();
        assert_eq!(stderr, "", "readelf warned");
        for expected in
            ["EXEC (Executable file)", "Advanced Micro Devices X86-64", "Entry point address:", "0x4000f0"]
        {
            assert!(stdout.contains(expected), "readelf -h -l does not show {expected:?}:\n{stdout}");
        }
        let loads: Vec<&str> = stdout.lines().filter(|line| line.trim_start().starts_with("LOAD")).collect();
        assert_eq!(loads.len(), 2, "{stdout}");
        assert!(loads[0].ends_with("R E 0x1000"), "{}", loads[0]);
        assert!(loads[1].ends_with("RW  0x1000"), "{}", loads[1]);
        let stacks: Vec<&str> =
            stdout.lines().filter(|line| line.trim_start().starts_with("GNU_STACK")).collect();
        assert_eq!(stacks.len(), 1, "{stdout}");
        assert!(stacks[0].ends_with("RW  0x10"), "{}", stacks[0]);
    }
}
