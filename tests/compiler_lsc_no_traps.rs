//! lsc's `--no-traps` (the corpus runner's design), the
//! lsc twin of tests/golden.rs's `generated_code_has_no_traps`: design
//! goal 7, "never crashes apart from SIGKILL", for the code lsc makes.
//!
//! 1. lsc2 as lsc2 builds itself, the compiler that ships as `lsc`
//!    (`lsc_stage_2`), builds every program in tests/programs with `build
//!    --dev --no-traps`, for x86_64 Linux, arm64 Linux and arm64 macOS,
//!    the last cross-built here, so no test needs a Mac. lsc's own check
//!    (compiler/lsc/no_traps.lsc) refuses none of them, but those
//!    `KNOWN` lists, each with its issue. A program lsc refuses for
//!    another reason is left out here, but only one that
//!    tests/compiler_lsc/unmatched lists, the programs lsc did not build
//!    as the Rust lsc did, and any other refusal, such as one of the symbol
//!    table's errors, fails this test.
//! 2. The check lives inside the compiler it checks, so this test also
//!    reads each executable from outside. A build with `--no-traps` has a
//!    symbol table, one symbol per function (compiler/codegen/ops.lsc,
//!    `textSymbols`): an ELF's symbols have sizes (compiler/elf,
//!    `withSymbols`), and a Mach-O's only starts, so each of its
//!    functions ends where the next one's marker or start begins
//!    (compiler/macho, `withSymbols`). The symbols cover the text but for
//!    the 16-byte marker before a function (`siteMarker`), and
//!    llvm-objdump finds no trap or halt instruction, no call into a
//!    hypervisor, secure monitor or debug state, and no bytes that are no
//!    instruction, in any function but those that hold an `asm` block
//!    (`asm:` before the name), whose hand-written code is the runtime's
//!    authors' to answer for.
//! 3. `--plant-trap <kind>`, a switch of lsc's own command line for this
//!    test only, adds a function that nothing calls and that holds one
//!    thing of `kind`: a trap instruction, a call of `lsc_sys_exit`,
//!    exit_group(2) (on macOS, exit(2)), or a kill(2) of SIGABRT.
//!    `inline-error` plants nothing: it makes lsc fail where the leaves are
//!    inlined (`a_planted_inlining_failure_ends_the_build`). With
//!    `--no-traps` lsc refuses each, for each target; without it, the
//!    outside scan finds the planted trap instruction in that function.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc::{cpu_limit, lsc_stage_2};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// The programs whose builds `--no-traps` refuses today, with the issue
/// that tracks each, as `(target, path, issue)`. A listed program that
/// lsc now builds fails the test until its line is deleted.
const KNOWN: &[(&str, &str, &str)] = &[];

/// The programs lsc2 did not build as the Rust lsc did, the only ones part
/// 1 may leave out.
const UNMATCHED: &str = "tests/compiler_lsc/unmatched";

/// The targets part 1 builds for, their machines and their files' format.
const TARGETS: [(&str, Machine, Format); 3] = [
    ("x86_64-linux", Machine::X86, Format::Elf),
    ("arm64-linux", Machine::Arm64, Format::Elf),
    ("arm64-macos", Machine::Arm64, Format::MachO),
];

/// The magic at the start of every function's 16-byte marker
/// (compiler/codegen/ops.lsc, `siteMagic`), as the text holds it.
const SITE_MAGIC: u64 = 0x7A3C_51E2_D96B_48F1;

/// The CPU time one build may take.
const RUN_LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Machine {
    X86,
    Arm64,
}

impl Machine {
    /// The mnemonics, as llvm-objdump prints them, that stop a program: a
    /// trap, a halt, a software interrupt (x86_64's `int n`; a system call
    /// is `syscall` there and arm64's `svc`), a call into a hypervisor, a
    /// secure monitor or debug state (arm64's `hvc`, `smc` and `dcps1` to
    /// `dcps3`), or bytes that are no instruction.
    fn stops(self) -> &'static [&'static str] {
        match self {
            Machine::X86 => &["ud0", "ud1", "ud2", "int3", "int1", "int", "hlt", "(bad)", "<unknown>"],
            Machine::Arm64 => &["brk", "udf", "hlt", "hvc", "smc", "dcps1", "dcps2", "dcps3", "<unknown>"],
        }
    }
}

/// An executable's format: ELF64 for Linux (compiler/elf), Mach-O 64 for
/// macOS (compiler/macho).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Format {
    Elf,
    MachO,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory =
        target_tmpdir().join("compiler-lsc-no-traps").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The `.lsc` files of tests/programs, relative to the repository, sorted.
fn programs() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(root().join("tests/programs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "lsc"))
        .map(|path| format!("tests/programs/{}", path.file_name().unwrap().to_str().unwrap()))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in tests/programs");
    files
}

/// The paths `UNMATCHED` names, but for blank lines and `#` comments.
fn unmatched() -> Vec<String> {
    let text = std::fs::read_to_string(root().join(UNMATCHED)).unwrap();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The flags of the `// build:` lines of `path`, such as `--memory 8_mib`.
fn build_flags(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    text.lines()
        .filter_map(|line| comments::directive(line, " build:"))
        .flat_map(|flags| flags.split_whitespace().map(str::to_string))
        .collect()
}

/// Stage 2 of lsc, run in the repository with no stdin, as itself: a
/// refusal stands, never handed to the Rust lsc (compiler/lsc/front.lsc).
/// `cache` is the build's cache directory.
fn stage_2(cache: &Path) -> Command {
    let mut command = Command::new(lsc_stage_2());
    command
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_FRONT_DOOR", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", cache);
    command
}

fn within_limit(command: &mut Command, what: &str) -> Output {
    cpu_limit::run(command, RUN_LIMIT).unwrap_or_else(|error| panic!("{what} {error}"))
}

/// Runs `failure` on each of `items` on a worker pool sized to the box (at
/// most 16, and no more than the jobs the host reserved:
/// `shared_lsc::reserved_jobs`), and returns each failure it gives, in the
/// order of `items`.
fn failures_of<T, F>(items: &[T], failure: F) -> Vec<String>
where
    T: Sync,
    F: Fn(&T) -> Option<String> + Sync,
{
    let workers = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(shared_lsc::reserved_jobs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let _slot = shared_lsc::run_slot();
                    if let Some(failure) = failure(item) {
                        results.lock().unwrap().push((index, failure));
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, failure)| failure).collect()
}

/// The llvm-objdump that reads the executables: `LSC_OBJDUMP`, else the
/// one beside clang (`CC`, else `clang` on `PATH`). A missing tool fails
/// the test.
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

/// A function's symbol: its name, address and size.
#[derive(Debug, Clone)]
struct Symbol {
    name: String,
    address: u64,
    size: u64,
}

/// What `symbols` reads of an executable: its text's address and bytes,
/// and the symbols in it, in address order.
struct Text {
    address: u64,
    bytes: Vec<u8>,
    symbols: Vec<Symbol>,
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    let slice = bytes.get(at..at + 2).ok_or(format!("the file ends before byte {at}"))?;
    Ok(u16::from_le_bytes(slice.try_into().unwrap()))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    let slice = bytes.get(at..at + 4).ok_or(format!("the file ends before byte {at}"))?;
    Ok(u32::from_le_bytes(slice.try_into().unwrap()))
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64, String> {
    let slice = bytes.get(at..at + 8).ok_or(format!("the file ends before byte {at}"))?;
    Ok(u64::from_le_bytes(slice.try_into().unwrap()))
}

/// The NUL-ended name at `at` in `table`.
fn name_at(table: &[u8], at: usize) -> Result<String, String> {
    let rest = table.get(at..).ok_or(format!("name {at} is past its table"))?;
    let end = rest.iter().position(|&b| b == 0).ok_or(format!("name {at} has no end"))?;
    Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// The text and function symbols of the executable `file`, in `format`.
fn symbols(file: &[u8], format: Format) -> Result<Text, String> {
    match format {
        Format::Elf => elf_symbols(file),
        Format::MachO => macho_symbols(file),
    }
}

/// The text and function symbols of the ELF64 executable `file`, read
/// from its section headers: the one executable section, and the
/// function symbols of the symbol table in it.
fn elf_symbols(file: &[u8]) -> Result<Text, String> {
    if file.get(0..4) != Some(b"\x7fELF".as_slice()) || file.get(4) != Some(&2) {
        return Err("not an ELF64 file".to_string());
    }
    let shoff = u64_at(file, 0x28)? as usize;
    let shentsize = u16_at(file, 0x3a)? as usize;
    let shnum = u16_at(file, 0x3c)? as usize;
    if shentsize != 64 {
        return Err(format!("section headers of {shentsize} bytes"));
    }
    let header = |i: usize| shoff + i * 64;
    let mut text = None;
    let mut table = None;
    for i in 0..shnum {
        let at = header(i);
        let kind = u32_at(file, at + 4)?;
        let flags = u64_at(file, at + 8)?;
        if kind == 1 && flags & 4 != 0 {
            if text.is_some() {
                return Err("two executable sections".to_string());
            }
            text = Some(i);
        }
        if kind == 2 {
            if table.is_some() {
                return Err("two symbol tables".to_string());
            }
            table = Some(i);
        }
    }
    let text = text.ok_or("no executable section")?;
    let table = table.ok_or("no symbol table")?;
    let section = |i: usize| -> Result<&[u8], String> {
        let offset = u64_at(file, header(i) + 24)? as usize;
        let size = u64_at(file, header(i) + 32)? as usize;
        file.get(offset..offset + size).ok_or(format!("section {i} runs past the file"))
    };
    let address = u64_at(file, header(text) + 16)?;
    let bytes = section(text)?.to_vec();
    let entries = section(table)?;
    let names = section(u32_at(file, header(table) + 40)? as usize)?;
    let mut found = Vec::new();
    for entry in entries.chunks(24).skip(1) {
        if entry.len() != 24 {
            return Err("a symbol table of part of an entry".to_string());
        }
        let info = entry[4];
        let shndx = u16_at(entry, 6)? as usize;
        if info & 0xf != 2 || shndx != text {
            continue;
        }
        found.push(Symbol {
            name: name_at(names, u32_at(entry, 0)? as usize)?,
            address: u64_at(entry, 8)?,
            size: u64_at(entry, 16)?,
        });
    }
    found.sort_by_key(|symbol| symbol.address);
    Ok(Text { address, bytes, symbols: found })
}

/// The 16-byte name field at `at`, less its NUL padding.
fn name16_at(file: &[u8], at: usize) -> Result<String, String> {
    let field = file.get(at..at + 16).ok_or(format!("the file ends before byte {at}"))?;
    let end = field.iter().position(|&b| b == 0).unwrap_or(16);
    Ok(String::from_utf8_lossy(&field[..end]).into_owned())
}

/// The text and function symbols of the 64-bit Mach-O executable `file`,
/// read from its load commands: the one section of code, and the symbols
/// of LC_SYMTAB in it, but debug (N_STAB) ones. A Mach-O symbol has no
/// size (compiler/macho, `Symbol`), so each function here ends where the
/// next symbol starts, or the 16-byte marker before it (`SITE_MAGIC`), or
/// the text ends.
fn macho_symbols(file: &[u8]) -> Result<Text, String> {
    if u32_at(file, 0)? != 0xfeed_facf {
        return Err("not a 64-bit Mach-O file".to_string());
    }
    let commands = u32_at(file, 16)? as usize;
    // The code's section: its address, size and file offset, and its
    // number, counting every segment's sections from 1, as n_sect does.
    let mut text = None;
    let mut table = None;
    let mut number = 0u8;
    let mut at = 32;
    for _ in 0..commands {
        let kind = u32_at(file, at)?;
        let size = u32_at(file, at + 4)? as usize;
        if size < 8 {
            return Err(format!("a load command of {size} bytes at {at}"));
        }
        if kind == 0x19 {
            // LC_SEGMENT_64, then its section_64 headers, 80 bytes each.
            for k in 0..u32_at(file, at + 64)? as usize {
                let section = at + 72 + 80 * k;
                number = number.checked_add(1).ok_or("over 255 sections")?;
                let flags = u32_at(file, section + 64)?;
                // S_ATTR_PURE_INSTRUCTIONS or S_ATTR_SOME_INSTRUCTIONS.
                if flags & 0x8000_0400 != 0 {
                    if text.is_some() {
                        return Err("two sections of code".to_string());
                    }
                    let name = format!("{},{}", name16_at(file, section + 16)?, name16_at(file, section)?);
                    let address = u64_at(file, section + 32)?;
                    let size = u64_at(file, section + 40)? as usize;
                    let offset = u32_at(file, section + 48)? as usize;
                    text = Some((name, address, size, offset, number));
                }
            }
        }
        if kind == 0x2 {
            // LC_SYMTAB: symoff, nsyms, stroff, strsize.
            if table.is_some() {
                return Err("two symbol tables".to_string());
            }
            let fields: Vec<usize> =
                (0..4).map(|k| u32_at(file, at + 8 + 4 * k).map(|v| v as usize)).collect::<Result<_, _>>()?;
            table = Some((fields[0], fields[1], fields[2], fields[3]));
        }
        at += size;
    }
    let (name, address, size, offset, number) = text.ok_or("no section of code")?;
    if name != "__TEXT,__text" {
        return Err(format!("the code is in `{name}`, not `__TEXT,__text`"));
    }
    let (symoff, nsyms, stroff, strsize) = table.ok_or("no symbol table")?;
    let bytes = file.get(offset..offset + size).ok_or("the text runs past the file")?.to_vec();
    let entries = file.get(symoff..symoff + 16 * nsyms).ok_or("the symbols run past the file")?;
    let names = file.get(stroff..stroff + strsize).ok_or("the symbol names run past the file")?;
    let mut starts = Vec::new();
    for entry in entries.chunks(16) {
        let kind = entry[4];
        // Not N_STAB, and N_SECT in the code's section.
        if kind & 0xe0 != 0 || kind & 0x0e != 0x0e || entry[5] != number {
            continue;
        }
        starts.push((u64_at(entry, 8)?, name_at(names, u32_at(entry, 0)? as usize)?));
    }
    starts.sort();
    let end = address + bytes.len() as u64;
    let mut found = Vec::new();
    for (i, (start, name)) in starts.iter().enumerate() {
        let next = starts.get(i + 1).map_or(end, |(next, _)| *next);
        let mut size = next.saturating_sub(*start);
        // The marker before the next function is in neither (`gaps`).
        if i + 1 < starts.len() && size >= 16 {
            let marker = (next - 16).checked_sub(address).map(|at| at as usize);
            let magic = marker
                .and_then(|at| bytes.get(at..at + 8))
                .map(|b| u64::from_le_bytes(b.try_into().unwrap()));
            if magic == Some(SITE_MAGIC) {
                size -= 16;
            }
        }
        found.push(Symbol { name: name.clone(), address: *start, size });
    }
    Ok(Text { address, bytes, symbols: found })
}

/// Where `text`'s symbols leave a byte of it out, or overlap: every byte is
/// in one function, but the 16-byte marker that may stand before each.
fn gaps(text: &Text) -> Vec<String> {
    let mut found = Vec::new();
    let end = text.address + text.bytes.len() as u64;
    let mut at = text.address;
    for symbol in &text.symbols {
        if symbol.address < at {
            found.push(format!("`{}` at {:#x} overlaps the symbol before it", symbol.name, symbol.address));
        } else if symbol.address > at {
            let start = (at - text.address) as usize;
            let magic = text.bytes.get(start..start + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
            if symbol.address - at != 16 || magic != Some(SITE_MAGIC) {
                found.push(format!(
                    "{} bytes at {at:#x}, before `{}`, are in no symbol and are no marker",
                    symbol.address - at,
                    symbol.name
                ));
            }
        }
        at = at.max(symbol.address + symbol.size);
    }
    if at != end {
        found.push(format!("the symbols end at {at:#x}, the text at {end:#x}"));
    }
    if text.symbols.is_empty() {
        found.push("no function symbols".to_string());
    }
    found
}

/// What stops a program in the functions of `path` that hold no `asm`
/// block, as llvm-objdump reads them: `<function>: <address>: <text>`.
fn stops(objdump: &str, path: &Path, text: &Text, machine: Machine) -> Result<Vec<String>, String> {
    let mut command = Command::new(objdump);
    command.args(["-d", "-z", "--no-show-raw-insn"]);
    if machine == Machine::X86 {
        command.args(["-M", "intel"]);
    }
    let output = command.arg(path).output().map_err(|error| format!("llvm-objdump: {error}"))?;
    if !output.status.success() {
        return Err(format!("llvm-objdump: {}", String::from_utf8_lossy(&output.stderr)));
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let mut found = Vec::new();
    let mut read = 0;
    for line in listing.lines() {
        let Some((address, rest)) = line.trim_start().split_once(':') else { continue };
        if address.is_empty() || !address.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(address) = u64::from_str_radix(address, 16) else { continue };
        let code = rest.trim();
        let mnemonic = code.split_whitespace().next().unwrap_or("");
        if mnemonic.is_empty() {
            continue;
        }
        // The function the instruction is in, if any: a marker's bytes
        // are in none (`gaps`).
        let at = text.symbols.partition_point(|symbol| symbol.address <= address);
        let Some(symbol) = at.checked_sub(1).map(|i| &text.symbols[i]) else { continue };
        if address >= symbol.address + symbol.size {
            continue;
        }
        read += 1;
        let stop = machine.stops().contains(&mnemonic) || code.starts_with("<unknown>");
        if stop && !symbol.name.starts_with("asm:") {
            found.push(format!("`{}`: {address:#x}: {code}", symbol.name));
        }
    }
    if read == 0 {
        return Err("llvm-objdump read no instruction in any function".to_string());
    }
    Ok(found)
}

/// What is wrong with the executable at `path`, built by lsc with
/// `--no-traps` or `--plant-trap`, read from outside: where its symbols
/// leave its text, and each trap in a function with no `asm` block.
fn scan(objdump: &str, path: &Path, machine: Machine, format: Format) -> Result<Vec<String>, String> {
    let file = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let text = symbols(&file, format)?;
    let mut found = gaps(&text);
    found.extend(stops(objdump, path, &text, machine)?);
    Ok(found)
}

/// Part 1 and 2 for `target`: every program, built by stage 2 with `build
/// --dev --no-traps`, and its executable read from outside.
fn every_program_has_no_traps(target: &str, machine: Machine, format: Format) {
    let objdump = llvm_objdump();
    let directory = scratch(target);
    // One cache for every build, so most builds read the runtime's units
    // back from it (compiler/lsc/units_cache.lsc), whose `asm` blocks
    // must stay blocks there.
    let cache = directory.join("cache");
    let known: BTreeMap<&str, &str> =
        KNOWN.iter().filter(|(t, _, _)| *t == target).map(|(_, path, issue)| (*path, *issue)).collect();
    let paths = programs();
    let unmatched = unmatched();
    let built = std::sync::atomic::AtomicUsize::new(0);
    let refused = std::sync::Mutex::new(Vec::new());
    let failures = failures_of(&paths, |path| {
        let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
        let out = directory.join(name);
        let output = within_limit(
            stage_2(&cache)
                .args(["build", "--dev", "--no-traps", "--target", target])
                .args(build_flags(path))
                .arg(path)
                .arg("-o")
                .arg(&out),
            &format!("lsc build --dev --no-traps --target {target} {path}"),
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let issue = known.get(path.as_str());
        if !output.status.success() {
            if !stderr.contains("--no-traps: ") {
                if !unmatched.contains(path) {
                    return Some(format!(
                        "{path}: lsc refuses it, and {UNMATCHED} does not list it:\n{}",
                        stderr.trim_end()
                    ));
                }
                refused.lock().unwrap().push(path.clone());
                return None;
            }
            return issue
                .is_none()
                .then(|| format!("{path}: `--no-traps` refuses it:\n{}", stderr.trim_end()));
        }
        built.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(issue) = issue {
            return Some(format!(
                "{path}: lsc builds it with `--no-traps` now; delete its `KNOWN` line ({issue})"
            ));
        }
        let found = scan(&objdump, &out, machine, format);
        let _ = std::fs::remove_file(&out);
        match found {
            Err(why) => Some(format!("{path}: {why}")),
            Ok(found) if found.is_empty() => None,
            Ok(found) => Some(format!("{path}, read from outside:\n{}", found.join("\n"))),
        }
    });
    let built = built.into_inner();
    let refused = refused.into_inner().unwrap();
    eprintln!(
        "{target}: lsc built {built} of {} programs with `--no-traps`; {} it refuses for other reasons: {}",
        paths.len(),
        refused.len(),
        refused.join(" ")
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    // Most programs build: a broken stage 2, or a `--no-traps` that every
    // build refused for some other reason, would leave nothing checked.
    assert!(built * 2 > paths.len(), "{target}: lsc built only {built} of {} programs", paths.len());
    // A run that passes keeps none of its files: each build's executable
    // is in the build cache too.
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn every_program_has_no_traps_on_x86_64() {
    let (target, machine, format) = TARGETS[0];
    every_program_has_no_traps(target, machine, format);
}

#[test]
fn every_program_has_no_traps_on_arm64() {
    let (target, machine, format) = TARGETS[1];
    every_program_has_no_traps(target, machine, format);
}

/// arm64 macOS, cross-built on any machine: the Mach-O's symbol table
/// gives each function's start (compiler/macho, `withSymbols`).
#[test]
fn every_program_has_no_traps_on_arm64_macos() {
    let (target, machine, format) = TARGETS[2];
    every_program_has_no_traps(target, machine, format);
}

/// The trap instructions `--plant-trap` takes for `machine`, and the
/// mnemonic llvm-objdump prints for each.
fn trap_kinds(machine: Machine) -> [&'static str; 2] {
    match machine {
        Machine::X86 => ["ud2", "int3"],
        Machine::Arm64 => ["brk", "udf"],
    }
}

/// Each finding `--no-traps` gives a planted `kind` on `target`: the
/// function, and what the finding says it does. On macOS, which has no
/// exit_group(2), `exit-group` plants exit(2).
fn planted_finding(kind: &str, target: &str) -> String {
    let what = match kind {
        "exit" => "calls `lsc_sys_exit`".to_string(),
        "exit-group" if target == "arm64-macos" => "makes the system call exit (".to_string(),
        "exit-group" => "makes the system call exit_group".to_string(),
        "kill" => "may send a signal other than SIGKILL".to_string(),
        trap => format!("holds `{trap}`, a trap instruction, outside an `asm` block"),
    };
    format!("`lsc.own.plant.{kind}` {what}")
}

/// Part 3: each kind `--plant-trap` takes, planted in a small program,
/// for each target, arm64 macOS among them. With `--no-traps`, lsc
/// refuses the build and names the planted function; without it, a
/// planted trap instruction builds, and the outside scan finds it in that
/// function and nowhere else.
#[test]
fn no_traps_refuses_each_planted_kind() {
    let objdump = llvm_objdump();
    let directory = scratch("planted");
    let cache = directory.join("cache");
    let small = directory.join("small.lsc");
    std::fs::write(&small, "fn main():\n  print(42)\n").unwrap();
    // On macOS only the processes unit calls `lsc_sys_exit`, for a forked
    // child whose exec fails (runtime/processes.lsc), so the `exit` plant
    // needs a program that starts one; on Linux the start unit calls it.
    let starts = directory.join("starts.lsc");
    std::fs::write(
        &starts,
        "fn main[proc]():\n  started <= proc.start(\"/usr/bin/true\", args: [])\n  if started is IoError: return\n  _ <= started.wait()\n  print(42)\n",
    )
    .unwrap();
    let mut cases = Vec::new();
    for (target, machine, format) in TARGETS {
        for kind in trap_kinds(machine).into_iter().chain(["exit", "exit-group", "kill"]) {
            cases.push((target, machine, format, kind));
        }
    }
    let failures = failures_of(&cases, |&(target, machine, format, kind)| {
        let program = if format == Format::MachO { &starts } else { &small };
        let out = directory.join(format!("{target}-{kind}"));
        let build = |no_traps: bool| {
            let mut command = stage_2(&cache);
            // A dev build: the programs print, which lsc's own form, a
            // prod build without `--dev`, refuses.
            command.args(["--dev", "--plant-trap", kind]);
            if no_traps {
                command.arg("--no-traps");
            }
            command.args(["--target", target]).arg(program).arg("-o").arg(&out);
            within_limit(&mut command, &format!("lsc --plant-trap {kind} --target {target}"))
        };
        let refused = build(true);
        let stderr = String::from_utf8_lossy(&refused.stderr);
        if refused.status.success() {
            return Some(format!("{target}, {kind}: `--no-traps` builds a planted {kind}"));
        }
        let finding = planted_finding(kind, target);
        if !stderr.contains("--no-traps: ") || !stderr.contains(&finding) {
            return Some(format!(
                "{target}, {kind}: the refusal does not say {finding}:\n{}",
                stderr.trim_end()
            ));
        }
        if !trap_kinds(machine).contains(&kind) {
            return None;
        }
        let built = build(false);
        if !built.status.success() {
            return Some(format!(
                "{target}, {kind}: without `--no-traps`, lsc refuses the plant:\n{}",
                String::from_utf8_lossy(&built.stderr).trim_end()
            ));
        }
        let found = match scan(&objdump, &out, machine, format) {
            Ok(found) => found,
            Err(why) => return Some(format!("{target}, {kind}: {why}")),
        };
        let planted = format!("`lsc.own.plant.{kind}`: ");
        let ok = found.len() == 1 && found[0].starts_with(&planted) && found[0].contains(kind);
        if !ok {
            return Some(format!(
                "{target}, {kind}: the scan finds, where it should find one {kind}:\n{}",
                found.join("\n")
            ));
        }
        // The program's own functions go by their names: `main`, or a
        // checked entry `main.entry` and its body `main`.
        let text = symbols(&std::fs::read(&out).unwrap(), format).unwrap();
        let named = text.symbols.iter().any(|symbol| symbol.name == "main");
        (!named).then(|| {
            let names: Vec<&str> = text.symbols.iter().map(|symbol| symbol.name.as_str()).collect();
            format!("{target}, {kind}: no function is named `main`: {}", names.join(" "))
        })
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    let _ = std::fs::remove_dir_all(&directory);
}

/// `--plant-trap` takes only the kinds of the target's own, and each
/// switch comes once.
#[test]
fn plant_trap_refuses_another_targets_kind() {
    let directory = scratch("refusals");
    let cache = directory.join("cache");
    let program = directory.join("small.lsc");
    std::fs::write(&program, "fn main():\n  print(42)\n").unwrap();
    let out = directory.join("out");
    for (words, expected) in [
        (vec!["--plant-trap", "brk"], "`--plant-trap` takes one of ud2, int3, exit, exit-group, kill"),
        (vec!["--plant-trap", "ud2", "--target", "arm64-linux"], "not `ud2`"),
        (vec!["--plant-trap", "int3", "--target", "arm64-macos"], "for arm64-macos, not `int3`"),
        (vec!["--no-traps", "--no-traps"], "`--no-traps` is given twice"),
    ] {
        let output = within_limit(
            stage_2(&cache).args(&words).arg(&program).arg("-o").arg(&out),
            &format!("lsc {}", words.join(" ")),
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc {} builds", words.join(" "));
        assert!(stderr.contains(expected), "lsc {}: {stderr}", words.join(" "));
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// Whether `name`, a function's symbol, is a runtime unit's by number,
/// `<unit>.<k>` (with `asm:` before it or `.entry` after it), as every
/// unit's own functions were named before their names went with the
/// unit's code (compiler/lsc/units.lsc, `ownNames`). lsc's own
/// functions are `lsc.own.<helper>`, `lsc.own.<kind>.<type>` or `lsc.own.<index>`
/// (compiler/lsc/lower.lsc, `madeNames`), and a program's closures
/// `fn.<n>`, as the program names them.
fn named_by_number(name: &str) -> bool {
    let name = name.strip_prefix("asm:").unwrap_or(name);
    let name = name.strip_suffix(".entry").unwrap_or(name);
    match name.split_once('.') {
        Some((unit, k)) => {
            unit != "lsc" && unit != "fn" && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

/// A runtime unit's functions have their own names in a `--no-traps`
/// build's symbol table, `<unit>.<name>`, so a profile of a program reads
/// `tasks.taskCreate`, not `tasks.222`; and a build that reads the units
/// back from the unit cache (compiler/lsc/units_cache.lsc) writes the
/// same bytes as one that lowered them. The second program differs from
/// the first only by a comment, so its build is no executable-cache hit
/// but takes the same units: its unit cache log must say it hit, and the
/// fresh build's that it missed, so the warm build's names came from the
/// cached units' code, not from their plans.
#[test]
fn runtime_functions_have_their_own_names() {
    let (target, _, format) = TARGETS[0];
    let directory = scratch("own-names");
    let source = root().join("bench/efficiency/then.lsc");
    let text = std::fs::read_to_string(&source).unwrap();
    let copy = directory.join("then-again.lsc");
    std::fs::write(&copy, format!("// The same program again.\n{text}")).unwrap();
    let build = |cache: &Path, path: &Path, out: &Path| {
        let output = within_limit(
            stage_2(cache)
                .env("LSC_BUILD_CACHE_LOG", "1")
                .args(["build", "--dev", "--no-traps", "--target", target])
                .arg(path)
                .arg("-o")
                .arg(out),
            &format!("lsc build --dev --no-traps --target {target} {}", path.display()),
        );
        assert!(
            output.status.success(),
            "lsc build --no-traps {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        (std::fs::read(out).unwrap(), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    let (fresh, fresh_said) = build(&directory.join("fresh"), &copy, &directory.join("fresh-out"));
    assert!(fresh_said.contains("units cache miss"), "the fresh build lowered its units:\n{fresh_said}");
    let warm_cache = directory.join("warm");
    build(&warm_cache, &source, &directory.join("first-out"));
    let (warm, warm_said) = build(&warm_cache, &copy, &directory.join("warm-out"));
    assert!(warm_said.contains("units cache hit"), "the warm build read its units back:\n{warm_said}");
    assert!(fresh == warm, "a build that read the units from the cache wrote other bytes");
    let names: Vec<String> = symbols(&warm, format).unwrap().symbols.into_iter().map(|s| s.name).collect();
    for wanted in ["tasks.taskCreate", "tasks.workerMain"] {
        assert!(names.iter().any(|name| name == wanted), "no symbol `{wanted}` among {names:?}");
    }
    let numbered: Vec<&String> = names.iter().filter(|name| named_by_number(name)).collect();
    assert!(numbered.is_empty(), "runtime functions named by number: {numbered:?}");
    let _ = std::fs::remove_dir_all(&directory);
}

/// `lsc build --symbols` keeps the symbol table in a build without
/// `--no-traps` (compiler/lsc/heap.lsc, `Budgets.symbols`), so a profile
/// of the program names its functions: for each target, the executable's
/// symbols name `main`, and one built without the flag names none. The
/// flag comes once, and a build that writes no executable refuses it.
#[test]
fn symbols_keeps_the_symbol_table_without_no_traps() {
    let directory = scratch("symbols");
    let cache = directory.join("cache");
    let program = directory.join("small.lsc");
    std::fs::write(&program, "fn main():\n  print(42)\n").unwrap();
    let failures = failures_of(&TARGETS, |&(target, _, format)| {
        let build = |symbols: bool| {
            let out = directory.join(format!("{target}-{}", if symbols { "symbols" } else { "plain" }));
            let mut command = stage_2(&cache);
            command.args(["build", "--dev"]);
            if symbols {
                command.arg("--symbols");
            }
            command.args(["--target", target]).arg(&program).arg("-o").arg(&out);
            let what = format!("lsc build (--symbols {symbols}) --target {target}");
            let output = within_limit(&mut command, &what);
            if !output.status.success() {
                return Err(format!(
                    "{target}: lsc build (--symbols {symbols}) fails:\n{}",
                    String::from_utf8_lossy(&output.stderr).trim_end()
                ));
            }
            Ok(std::fs::read(&out).unwrap())
        };
        let names = |file: &[u8]| -> Result<Vec<String>, String> {
            symbols(file, format).map(|text| text.symbols.into_iter().map(|s| s.name).collect())
        };
        let named = match build(true).and_then(|file| {
            names(&file)
                .map_err(|why| format!("{target}: with --symbols, the symbol table does not read: {why}"))
        }) {
            Ok(named) => named,
            Err(why) => return Some(why),
        };
        if !named.iter().any(|name| name == "main") {
            let names = named.join(" ");
            return Some(format!("{target}: with --symbols, no function is named `main`: {names}"));
        }
        let plain = match build(false) {
            // A plain build may have no table to read at all, which passes.
            Ok(file) => names(&file).unwrap_or_default(),
            Err(why) => return Some(why),
        };
        let names = plain.join(" ");
        plain
            .iter()
            .any(|name| name == "main")
            .then(|| format!("{target}: without --symbols, a function is named `main`: {names}"))
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    let out = directory.join("refused");
    for (words, expected) in [
        (vec!["--symbols", "--symbols"], "`--symbols` is given twice"),
        (vec!["--symbols", "--target", "node"], "`--target node` writes none"),
        (vec!["--symbols", "--target", "wasm32"], "`--target wasm32` writes none"),
        (vec!["--symbols", "--target", "aarch64-none"], "`--target aarch64-none` writes none"),
    ] {
        let output = within_limit(
            stage_2(&cache).args(["build", "--dev"]).args(&words).arg(&program).arg("-o").arg(&out),
            &format!("lsc build {}", words.join(" ")),
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc build {} builds", words.join(" "));
        assert!(stderr.contains(expected), "lsc build {}: {stderr}", words.join(" "));
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// An x86_64 Linux build lays heap.lsc's helpers and the runtime units'
/// functions before the program's own in its text (compiler/lsc/units.lsc,
/// `RuntimeFirst`) under `LSC_RUNTIME_FIRST=on`, so an edit to the program
/// moves none of them, with inlining on or off (`--inline off`); by
/// default (unset; `off` reads the same, runtime_first.test.lsc), the program comes first. Each is built
/// plain and with `--checked-heap`, whose drops check and heap stop read the code's bounds for the order
/// (compiler/lsc/heap.lsc, `StopPlace`), and each runs.
#[test]
fn runtime_comes_first_in_x86_64_linux_text() {
    let (target, _, format) = TARGETS[0];
    let directory = scratch("runtime-first");
    let cache = directory.join("cache");
    let program = directory.join("small.lsc");
    std::fs::write(
        &program,
        "struct Pair:\n  a: str\n  b: List<str>\n\nfn main():\n  mut pairs: List<Pair> = []\n  for i in 0.until(50):\n    now pairs.push(Pair(a: i.text(), b: [i.text(), \"x\"]))\n  print(pairs.length())\n",
    )
    .unwrap();
    // lsc's own form, which takes `--inline` and `--checked-heap` as
    // tests/compiler_lsc_checked_heap.rs builds with them.
    let build = |name: &str, first: Option<&str>, inline_off: bool, checked: bool| -> Vec<u8> {
        let out = directory.join(name);
        let mut command = stage_2(&cache);
        // Unset is the default: clear it, so a caller's own exported value doesn't make the default case.
        match first {
            Some(value) => command.env("LSC_RUNTIME_FIRST", value),
            None => command.env_remove("LSC_RUNTIME_FIRST"),
        };
        command.args(["--scheduled", "--dev"]);
        if inline_off {
            command.args(["--inline", "off"]);
        }
        command.args(["--target", target, "--symbols"]);
        if checked {
            command.arg("--checked-heap");
        }
        command.arg(&program).arg("-o").arg(&out);
        let output = within_limit(&mut command, &format!("lsc build {name}"));
        assert!(output.status.success(), "lsc build {name}: {}", String::from_utf8_lossy(&output.stderr));
        let ran = within_limit(Command::new(&out).stdin(Stdio::null()), &format!("{name}'s run"));
        assert!(
            ran.status.success() && String::from_utf8_lossy(&ran.stdout) == "50\n",
            "{name} ran: {:?}\n{}{}",
            ran.status,
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        std::fs::read(&out).unwrap()
    };
    let order = |file: &[u8]| -> [u64; 3] {
        let text = symbols(file, format).unwrap();
        ["lsc.own.alloc", "tasks.workerMain", "main"].map(|wanted| {
            let found = text.symbols.iter().find(|s| s.name == wanted).map(|s| s.address);
            found.unwrap_or_else(|| panic!("no symbol `{wanted}`"))
        })
    };
    for inline_off in [false, true] {
        for checked in [false, true] {
            let name = format!("first-{inline_off}-{checked}");
            let [alloc, worker, main] = order(&build(&name, Some("on"), inline_off, checked));
            assert!(
                alloc < worker && worker < main,
                "{name}: alloc {alloc:#x}, tasks.workerMain {worker:#x}, main {main:#x}"
            );
            let name = format!("last-{inline_off}-{checked}");
            let [alloc, worker, main] = order(&build(&name, None, inline_off, checked));
            assert!(
                main < alloc && alloc < worker,
                "{name}: main {main:#x}, alloc {alloc:#x}, tasks.workerMain {worker:#x}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// `--plant-trap inline-error` takes `lowerDone`'s failure path
/// where the leaves are inlined (units.lsc). The build ends with that
/// failure, exit 1, writes nothing and does not hang: the task that frees
/// the units' ops is waited for, and the ops' own task, made only where its
/// value is sent, was never started. With the frees off the path
/// (`LSC_FREE_OFF_PATH` unset) and on it (`off`), each on a cache of its
/// own so the units are lowered.
#[test]
fn a_planted_inlining_failure_ends_the_build() {
    let directory = scratch("inline-error");
    let program = directory.join("small.lsc");
    std::fs::write(&program, "fn main():\n  print(42)\n").unwrap();
    for free in ["", "off"] {
        let cache = directory.join(format!("cache-{free}"));
        let out = directory.join(format!("out-{free}"));
        let mut command = stage_2(&cache);
        if free.is_empty() {
            command.env_remove("LSC_FREE_OFF_PATH");
        } else {
            command.env("LSC_FREE_OFF_PATH", free);
        }
        command.args(["--dev", "--plant-trap", "inline-error"]).arg(&program).arg("-o").arg(&out);
        let output = within_limit(&mut command, &format!("lsc --plant-trap inline-error ({free:?})"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "LSC_FREE_OFF_PATH={free:?}: {stderr}");
        assert!(
            stderr.contains("lsc planted the inlining's failure (--plant-trap inline-error)"),
            "LSC_FREE_OFF_PATH={free:?}: not the planted failure: {stderr}"
        );
        assert!(!stderr.contains("deadlock"), "LSC_FREE_OFF_PATH={free:?}: a task never ended: {stderr}");
        assert!(!out.exists(), "LSC_FREE_OFF_PATH={free:?}: the failed build wrote {}", out.display());
    }
}
