//! lsc's arm64 assembler (compiler/arm64/assemble.lsc), which turns the
//! bare-metal boot stub, runtime/boot-aarch64.s, into bytes with no clang or
//! ld.lld, checked byte for byte against them.
//!
//! 1. compiler/arm64/asm_tests assembles the stub and links it at fixed
//!    addresses (text 0x40200000, read-only data 0x40213021, bss
//!    0x40240000), with made-up addresses for the program's symbols, twice:
//!    with the stub's weak definitions standing and `lscbare_os_tables`
//!    undefined, and with a program that defines `lscbare_os_core`,
//!    `lscbare_on_irq` and `lscbare_os_tables` over them. It prints each
//!    section's size and alignment, the stub's symbols, both texts and the
//!    read-only data. Each must be what tests/compiler_arm64_assemble/boot.txt
//!    holds, so this needs no LLVM tools.
//! 2. Where clang assembles for arm64 and links with ld.lld, boot.txt is made
//!    again from the stub, with clang's assembler and ld.lld (a linker script
//!    that places the sections at the same addresses, and `--defsym` for the
//!    program's symbols), and must not change. Without them this is skipped,
//!    except in CI (`CI` or `LSC_CI_HOME` set and non-empty), where it fails. `LSC_REWRITE_FIXTURES=1`
//!    writes boot.txt instead.
//! 3. `== errors`: what the assembler and its link refuse, each naming its
//!    line, and the farthest each short branch reaches.
//!
//! The program runs through `lsc_test_compiler::path()`, and nothing here
//! reads the Rust lsc's library, so the test outlives it.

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

fn fixture() -> PathBuf {
    root().join("tests/compiler_arm64_assemble/boot.txt")
}

fn stub() -> PathBuf {
    root().join("runtime/boot-aarch64.s")
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-arm64-assemble")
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

/// The test program's output for the stub, built and run once.
fn printed() -> &'static str {
    static OUTPUT: OnceLock<String> = OnceLock::new();
    OUTPUT.get_or_init(|| {
        let program = scratch("program").join("asm-tests");
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "--dev", "compiler/arm64/asm_tests", "-o"])
            .arg(&program)
            .output()
            .unwrap();
        succeeded("lsc build compiler/arm64/asm_tests", output);
        let output = Command::new(&program).arg(stub()).output().unwrap();
        String::from_utf8(succeeded("compiler/arm64/asm_tests", output)).unwrap()
    })
}

/// The lines of `text` from `== name` to the next `== `, without blank and
/// `#` lines.
fn section_of(text: &str, name: &str) -> Vec<String> {
    let heading = format!("== {name}");
    text.lines()
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.starts_with("== "))
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn section(name: &str) -> Vec<String> {
    let lines = section_of(printed(), name);
    assert!(!lines.is_empty(), "the program printed no `== {name}` section:\n{}", printed());
    lines
}

/// The sections boot.txt holds, in its order.
const SECTIONS: [&str; 5] = ["layout", "symbols", "text weak", "text strong", "rodata"];

/// The program's section `name` against boot.txt's: the same lines, in the
/// same order, but for the symbols, which each side lists in its own order.
fn compare(name: &str) {
    let mut got = section(name);
    let committed = std::fs::read_to_string(fixture()).unwrap();
    let mut want = section_of(&committed, name);
    assert!(!want.is_empty(), "boot.txt has no `== {name}` section");
    if name == "symbols" {
        got.sort();
        want.sort();
    }
    let differences: Vec<String> = got
        .iter()
        .zip(&want)
        .enumerate()
        .filter(|(_, (got, want))| got != want)
        .take(12)
        .map(|(index, (got, want))| format!("line {index}: lsc `{got}`, clang and ld.lld `{want}`"))
        .collect();
    assert!(
        differences.is_empty() && got.len() == want.len(),
        "`== {name}`: lsc printed {} lines, boot.txt has {}; the first differences:\n{}",
        got.len(),
        want.len(),
        differences.join("\n")
    );
}

/// Each section's size and alignment: the text, `.text.boot.header` then
/// `.text.boot` at 2048, 12760 bytes; the read-only data; and the bss.
#[test]
fn the_layout_is_ld_llds() {
    compare("layout");
}

/// Every symbol the stub defines, local, global and weak, at the address
/// ld.lld gives it.
#[test]
fn every_symbol_is_where_ld_lld_puts_it() {
    compare("symbols");
}

/// The text with the stub's weak `lscbare_os_core` and `lscbare_on_*`
/// standing, and `lscbare_os_tables` undefined and weak, as ld.lld links an
/// undefined weak symbol: its ADRP gives the instruction's own page, its
/// `:lo12:` 0.
#[test]
fn the_text_is_clangs_and_ld_llds_with_the_weak_symbols() {
    compare("text weak");
}

/// The text when the program defines `lscbare_os_core`, `lscbare_on_irq` and
/// `lscbare_os_tables`: their calls and ADRPs reach the program's.
#[test]
fn the_text_is_clangs_and_ld_llds_with_the_programs_symbols() {
    compare("text strong");
}

#[test]
fn the_read_only_data_is_clangs() {
    compare("rodata");
}

/// What the assembler refuses, with the line and its text, and what the link
/// refuses: a symbol neither side defines, one both define, a branch past
/// its reach, a `:lo12:` load of an unaligned doubleword and a section off
/// its alignment. B.cond reaches 2^20 - 4 bytes forward and TBZ 2^15 - 4.
#[test]
fn errors_name_their_line() {
    assert_eq!(
        section("errors"),
        [
            "unknown mnemonic: line 2: lsc's assembler has no `frob` instruction: `frob x0, x1`",
            "unknown directive: line 2: lsc's assembler has no `.p2align` directive: `.p2align 4`",
            "bad immediate: line 3: #4097 is not 0 to 4095: `add x0, x1, #4097`",
            "bad register: line 1: `x0` and `w1` are not the same width: `mov x0, w1`",
            "sp for xzr: line 2: `sp` is not taken here, where 31 is the zero register: `add x0, x1, sp`",
            "unscaled offset: line 1: the offset #12 is not a multiple of 8 from 0 to 32760: `ldr x0, [x1, #12]`",
            "read-only register: line 1: `midr_el1` is read only: `msr midr_el1, x0`",
            "unknown register: line 1: `no_such_el1` is not a system register lsc's assembler knows: `mrs x0, no_such_el1`",
            "spsel past 1: line 1: spsel takes #0 to #1, not #2: `msr spsel, #2`",
            "no logical immediate: line 1: no logical immediate holds 5: `and x0, x1, #5`",
            "w bit past 31: line 2: `w0` has no bit 32: `tbz w0, #32, 1b`",
            "unpredictable pair: line 1: ldp loads x0 twice, which is unpredictable: `ldp x0, x0, [x1]`",
            "not a constant: line 2: `b` is not a constant: only an `.equ` name goes in an expression: `add x0, x0, #(a + b)`",
            "bad expression: line 1: expected a value in `(1 +)`: `add x0, x0, #(1 +)`",
            "division by zero: line 1: the expression divides by zero: `.equ a, 1 / 0`",
            "error directive: line 2: .error: stop here: `.error \"stop here\"`",
            "if not taken: ok: 1f2003d5",
            "open if: line 2: this `.if` has no `.endif`",
            "open macro: line 1: no `.endm` closes it: `.macro m`",
            "macro arguments: line 4: the macro `m` takes 2 arguments, not 1: `m x0`",
            "label twice: line 3: `a` is defined twice: `a:`",
            "back before any: line 1: `1b` names no `1:` before it: `b 1b`",
            "forward to none: line 2: `1f` names no label after it",
            "local never placed: line 1: `.Lnowhere` names no label after it",
            "data in bss: line 2: `.word` writes bytes, which bss does not hold: use `.space`: `.word 1`",
            "instruction in rodata: line 2: an instruction goes in a `.text` section, not in `.rodata`: `nop`",
            "unknown section: line 1: the section `.data` is not a `.text`, `.rodata` or `.bss` one: `.section \".data\", \"aw\"`",
            "bad string: line 1: `\"\\q\"` has an escape lsc's assembler does not know: `.ascii \"\\q\"`",
            "undefined symbol: line 2: `nowhere` is not defined here or by the program",
            "defined twice: line 4: `here` is defined both here and by the program",
            "b.eq farthest: ok: e0ff7f54",
            "b.eq past it: line 1: `far` is 1048580 bytes away, beyond B.cond's 1 MiB",
            "tbz farthest: ok: e0ff1b36",
            "tbz past it: line 1: `far` is 32772 bytes away, beyond TBZ's 32 KiB",
            "lo12 unaligned: line 6: `word` is at 0x40400004, not a multiple of 8 for a 8-byte load or store",
            "misaligned text: the text at 0x40200400 is not on a multiple of its alignment, 2048",
        ]
    );
}

/// The clang this machine has: `CC`, else `clang`, else the newest
/// `clang-<n>` on PATH.
fn clang() -> String {
    if let Ok(cc) = std::env::var("CC") {
        return cc;
    }
    let runs =
        |name: &str| Command::new(name).arg("--version").output().is_ok_and(|output| output.status.success());
    if runs("clang") {
        return "clang".to_string();
    }
    (14..=24)
        .rev()
        .map(|major| format!("clang-{major}"))
        .find(|name| runs(name))
        .unwrap_or_else(|| "clang".to_string())
}

/// clang for bare-metal arm64, `args`, then `-o out`. An error when there is
/// no clang to run.
fn run_clang(args: &[&str], out: &Path) -> std::io::Result<Output> {
    Command::new(clang()).arg("--target=aarch64-none-elf").args(args).arg("-o").arg(out).output()
}

/// The program's symbols, as compiler/arm64/asm_tests's `programSymbols`
/// and `strongSymbols` give them.
const PROGRAM_SYMBOLS: [(&str, u64); 6] = [
    ("lsc.entry", 0x4030_0000),
    ("__image_start", 0x4020_0000),
    ("__image_end", 0x4026_0000),
    ("__image_size", 0x6_0000),
    ("__bss_start", 0x4024_0000),
    ("__bss_end", 0x4025_60c8),
];

const STRONG_SYMBOLS: [(&str, u64); 3] =
    [("lscbare_os_core", 0x4030_1000), ("lscbare_on_irq", 0x4030_2000), ("lscbare_os_tables", 0x4040_0000)];

/// The sections where compiler/arm64/asm_tests's `addresses` puts them:
/// `.text.boot.header` and then `.text.boot` in one text.
const LINKER_SCRIPT: &str = "SECTIONS {\n  \
    .text 0x40200000 : { *(.text.boot.header) *(.text.boot) }\n  \
    .rodata 0x40213021 : { *(.rodata) }\n  \
    .bss 0x40240000 (NOLOAD) : { *(.bss) }\n}\n";

/// ld.lld on `object` with the linker script and `symbols`, to `elf`, with
/// no relaxation: the stub's ADRP and ADD pairs stay as it writes them.
fn link(object: &Path, script: &Path, symbols: &[(&str, u64)], elf: &Path) -> std::io::Result<Output> {
    let mut args = vec!["-nostdlib".to_string(), "-static".to_string(), "-fuse-ld=lld".to_string()];
    args.push(format!("-Wl,--no-relax,-T,{}", script.display()));
    for (name, address) in symbols {
        args.push(format!("-Wl,--defsym={name}={address:#x}"));
    }
    args.push(object.display().to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run_clang(&args, elf)
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()).into()
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// One section header of a 64-bit little-endian ELF file.
struct Header {
    name: String,
    kind: usize,
    address: u64,
    offset: usize,
    size: usize,
    link: usize,
    align: u64,
}

/// The section headers of the ELF file `elf`.
fn headers(elf: &[u8]) -> Vec<Header> {
    assert_eq!(elf[..6], [0x7f, b'E', b'L', b'F', 2, 1], "not a 64-bit little-endian ELF file");
    let (start, size, count) = (u64_at(elf, 0x28) as usize, u16_at(elf, 0x3a), u16_at(elf, 0x3c));
    let at = |index: usize| start + index * size;
    let names = u64_at(elf, at(u16_at(elf, 0x3e)) + 0x18) as usize;
    (0..count)
        .map(|index| {
            let header = at(index);
            let name = &elf[names + u32_at(elf, header)..];
            let name = name.split(|&byte| byte == 0).next().unwrap();
            Header {
                name: String::from_utf8_lossy(name).into_owned(),
                kind: u32_at(elf, header + 4),
                address: u64_at(elf, header + 0x10),
                offset: u64_at(elf, header + 0x18) as usize,
                size: u64_at(elf, header + 0x20) as usize,
                link: u32_at(elf, header + 0x28),
                align: u64_at(elf, header + 0x30),
            }
        })
        .collect()
}

fn header<'a>(headers: &'a [Header], name: &str) -> &'a Header {
    headers.iter().find(|header| header.name == name).unwrap_or_else(|| panic!("the ELF file has no {name}"))
}

/// `bytes`, which load at `address`, 16 to a line, as the program prints
/// them.
fn dump(bytes: &[u8], address: u64) -> Vec<String> {
    bytes
        .chunks(16)
        .enumerate()
        .map(|(index, line)| {
            let mut text = format!("{:08x}", address + 16 * index as u64);
            for (k, byte) in line.iter().enumerate() {
                if k % 4 == 0 {
                    text.push(' ');
                }
                text.push_str(&format!("{byte:02x}"));
            }
            text
        })
        .collect()
}

/// The symbols of the linked stub that it defines itself: not a section's,
/// a file's or a mapping symbol (`$x`, `$d`), not an absolute one (`.equ`
/// and `--defsym`), as `<address> <binding> <name>`.
fn symbols(elf: &[u8], headers: &[Header]) -> Vec<String> {
    let table = headers.iter().find(|header| header.kind == 2).expect("the ELF file has no symbol table");
    let strings = &headers[table.link];
    let mut out = Vec::new();
    for entry in (table.offset..table.offset + table.size).step_by(24) {
        let name = &elf[strings.offset + u32_at(elf, entry)..];
        let name = String::from_utf8_lossy(name.split(|&byte| byte == 0).next().unwrap()).into_owned();
        let (info, index) = (elf[entry + 4], u16_at(elf, entry + 6));
        let binding = match info >> 4 {
            0 => "local",
            1 => "global",
            2 => "weak",
            other => panic!("{name}: binding {other}"),
        };
        if name.is_empty()
            || name.starts_with('$')
            || index == 0
            || index >= 0xff00
            || matches!(info & 0xf, 3 | 4)
        {
            continue;
        }
        if PROGRAM_SYMBOLS.iter().any(|(program, _)| *program == name) {
            continue;
        }
        out.push(format!("{:08x} {binding} {name}", u64_at(elf, entry + 8)));
    }
    out
}

/// Whether this run writes boot.txt instead of checking it, as
///   LSC_REWRITE_FIXTURES=1 cargo nextest run --test compiler_arm64_assemble \
///     the_expected_bytes_are_what_clang_and_ld_lld_give
/// does on a machine with clang and ld.lld.
fn rewriting() -> bool {
    std::env::var_os("LSC_REWRITE_FIXTURES").is_some()
}

/// boot.txt is what clang's assembler and ld.lld make of the stub today. A
/// clang that cannot assemble and link a `nop` for bare-metal arm64 with
/// ld.lld skips this, except in CI.
#[test]
fn the_expected_bytes_are_what_clang_and_ld_lld_give() {
    let directory = scratch("llvm");
    let script = directory.join("boot.ld");
    std::fs::write(&script, LINKER_SCRIPT).unwrap();
    let probe = directory.join("probe.s");
    std::fs::write(&probe, ".section \".text.boot\", \"ax\"\nnop\n").unwrap();
    let probe_object = directory.join("probe.o");
    let works = run_clang(&["-c", probe.to_str().unwrap()], &probe_object)
        .is_ok_and(|output| output.status.success())
        && link(&probe_object, &script, &[], &directory.join("probe"))
            .is_ok_and(|output| output.status.success());
    assert!(
        works || !ci::on_ci(),
        "`{}` cannot assemble and link for aarch64-none-elf with ld.lld, and `CI` or `LSC_CI_HOME` is set",
        clang()
    );
    if !works {
        eprintln!(
            "skipping the LLVM check: `{}` cannot assemble and link for aarch64-none-elf with ld.lld",
            clang()
        );
        return;
    }
    let object = directory.join("boot.o");
    succeeded(
        "clang -c runtime/boot-aarch64.s",
        run_clang(&["-c", stub().to_str().unwrap()], &object).unwrap(),
    );
    let weak = directory.join("weak.elf");
    succeeded("ld.lld (weak)", link(&object, &script, &PROGRAM_SYMBOLS, &weak).unwrap());
    let strong = directory.join("strong.elf");
    let all: Vec<(&str, u64)> = PROGRAM_SYMBOLS.iter().chain(STRONG_SYMBOLS.iter()).copied().collect();
    succeeded("ld.lld (strong)", link(&object, &script, &all, &strong).unwrap());
    let weak = std::fs::read(weak).unwrap();
    let strong = std::fs::read(strong).unwrap();
    let (weak_headers, strong_headers) = (headers(&weak), headers(&strong));
    let mut made = String::from(
        "# The boot stub, runtime/boot-aarch64.s, as clang's assembler and ld.lld\n\
         # make it at compiler/arm64/asm_tests's addresses, with its symbols\n\
         # (tests/compiler_arm64_assemble.rs). Written by\n\
         #   LSC_REWRITE_FIXTURES=1 cargo nextest run --test compiler_arm64_assemble \\\n\
         #     the_expected_bytes_are_what_clang_and_ld_lld_give\n\
         # on a machine with clang and ld.lld: do not edit.\n",
    );
    made.push_str("== layout\n");
    for (name, shown) in [(".text", "text"), (".rodata", "rodata"), (".bss", "bss")] {
        let section = header(&weak_headers, name);
        made.push_str(&format!("{shown} {} align {}\n", section.size, section.align));
    }
    made.push_str("== symbols\n");
    let mut listed = symbols(&weak, &weak_headers);
    listed.sort();
    for line in listed {
        made.push_str(&format!("{line}\n"));
    }
    let sections = [
        ("text weak", &weak, &weak_headers, ".text"),
        ("text strong", &strong, &strong_headers, ".text"),
        ("rodata", &weak, &weak_headers, ".rodata"),
    ];
    for (title, elf, elf_headers, name) in sections {
        let section = header(elf_headers, name);
        made.push_str(&format!("== {title}\n"));
        for line in dump(&elf[section.offset..section.offset + section.size], section.address) {
            made.push_str(&format!("{line}\n"));
        }
    }
    if rewriting() {
        std::fs::write(fixture(), made).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(fixture()).unwrap();
    for name in SECTIONS {
        let (made, committed) = (section_of(&made, name), section_of(&committed, name));
        let stale: Vec<String> = made
            .iter()
            .zip(&committed)
            .filter(|(made, committed)| made != committed)
            .take(12)
            .map(|(made, committed)| format!("clang and ld.lld `{made}`, boot.txt `{committed}`"))
            .collect();
        assert!(
            stale.is_empty() && made.len() == committed.len(),
            "boot.txt's `== {name}` is stale ({} lines made, {} committed):\n{}",
            made.len(),
            committed.len(),
            stale.join("\n")
        );
    }
}
