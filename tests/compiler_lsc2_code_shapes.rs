//! The shape of the code lsc2 makes for small programs whose speed rests on
//! it, read from outside with llvm-objdump (the lsc2 speed work). Each
//! case builds one program with lsc2's stage 1 and `--no-traps`, which
//! gives every function a symbol (compiler/codegen/ops.lsc, `textSymbols`),
//! disassembles one function, and checks what its instructions hold. A
//! case fails when lsc2 makes the slower shape again, which the program's
//! output alone would not show.
//!
//! 1. An index into bytes is not multiplied by their size, 1: no `imul`
//!    in a byte-scanning loop (a note on the JSON string scan:
//!    lsc2 multiplied each index by 1).
//! 2. An `if c: break` or `if c: continue` in a fused generator's loop is
//!    one conditional jump, with no `jmp` right after it: the jump cleanup
//!    (compiler/codegen/jumps.lsc, `cleanJumps`, run last in lower.lsc's
//!    `lowerFunctionCode`) turns each branch over a jump into one branch
//!    the other way. Without it, each such `if` was a `jne` over a `jmp`
//!    to a pad that jumped again (bench/efficiency/generator_nested.lsc).
//! 3. A byte read at an index is one load from buffer + index + header.
//! 4. A push with room counts its element in line; a missing, shared or
//!    full buffer calls `growRest`.
//! 5. A word read or written at an index is one memory operand at scale 8.
//! 6. A branch on a constant tests nothing.
//! 7. A byte read through a buffer spilled to a stack slot is one load
//!    through %rax.

#![cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), allow(dead_code, unused_imports))]

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::PathBuf;
use std::process::{Command, Stdio};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-code-shapes")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The llvm-objdump that reads the executables: `LSC_OBJDUMP`, else the
/// one beside clang (`CC`, else `clang` on `PATH`), as
/// tests/compiler_lsc2_no_traps.rs finds it. A missing tool fails the test.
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

/// Builds `source` as `name` with lsc2 and `--no-traps`, runs it, checks
/// that it prints `expected`, and returns the mnemonics of function
/// `function`'s instructions, in order.
fn mnemonics(name: &str, source: &str, expected: &str, function: &str) -> Vec<String> {
    instructions(name, source, expected, function)
        .iter()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

/// `mnemonics`, with each instruction's operands: the mnemonic and its
/// operands as llvm-objdump prints them, joined by single spaces.
fn instructions(name: &str, source: &str, expected: &str, function: &str) -> Vec<String> {
    let directory = scratch(name);
    let path = directory.join(format!("{name}.lsc"));
    std::fs::write(&path, source).unwrap();
    let executable = directory.join(name);
    let build = Command::new(lsc2())
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_COMPILER", "lsc2")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .args(["build", "--no-traps"])
        .arg(&path)
        .arg("-o")
        .arg(&executable)
        .checked_output();
    assert!(build.status.success(), "{name}: {}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&executable).stdin(Stdio::null()).checked_output();
    assert!(run.status.success(), "{name}: {:?}", run.status);
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{name}");
    let mut objdump = Command::new(llvm_objdump());
    objdump
        .arg("--syms")
        .arg(format!("--disassemble-symbols={function}"))
        .arg("--no-show-raw-insn")
        .arg(&executable);
    let dump = objdump.output().unwrap();
    assert!(dump.status.success(), "{name}: {}", String::from_utf8_lossy(&dump.stderr));
    let text = String::from_utf8_lossy(&dump.stdout).into_owned();
    // The function's symbol: `<address> <flags> F .text <size> <name>`. Its
    // instructions are those from its address up to the address plus its
    // size, so neither the next function's site marker nor its code counts.
    let (start, size) = text
        .lines()
        .find_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.last() != Some(&function) || !words.contains(&".text") {
                return None;
            }
            let start = u64::from_str_radix(words.first()?, 16).ok()?;
            let size = u64::from_str_radix(words.get(words.len().checked_sub(2)?)?, 16).ok()?;
            Some((start, size))
        })
        .unwrap_or_else(|| panic!("{name}: no symbol `{function}` in\n{text}"));
    // An instruction's line is `  <hex address>:<spaces>\t<mnemonic>\t...`.
    let found: Vec<String> = text
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter_map(|(address, rest)| Some((u64::from_str_radix(address.trim(), 16).ok()?, rest)))
        .filter(|(address, _)| *address >= start && *address < start.saturating_add(size))
        .map(|(_, rest)| rest.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    assert!(!found.is_empty(), "{name}: no instructions of `{function}` in\n{text}");
    found
}

const SCAN: &str = r#"
fn scan(bytes: Bytes, start: int) -> int:
  let at = start
  let n = 0
  while at < bytes.length():
    c = int(bytes.get(at) ?: 0)
    if c == 34: return at
    now n = n.add(c, wrap)
    now at = at.add(1, saturate)
  n

fn main[log]():
  mut b = Bytes.withCapacity(1000)
  let i = 0
  while i < 1000:
    now b.push(97)
    now i = i + 1
  _ <= log.out(scan(b, 0).text())
"#;

#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_byte_index_is_not_multiplied_by_one() {
    let found = mnemonics("scan", SCAN, "97000\n", "scan");
    assert!(!found.iter().any(|m| m.starts_with("imul")), "`scan` multiplies: {found:?}");
}

/// 3. A byte read at an index is one load whose memory operand adds the
///    buffer, the index and the header (target_x86_64.lsc,
///    `elementAddress`): `movzbl 0x28(%r?,%r?)`, not a move, two adds and
///    a load from the sum.
#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_byte_index_is_one_memory_operand() {
    let found = instructions("scan-indexed", SCAN, "97000\n", "scan");
    let indexed =
        |line: &&String| line.starts_with("movz") && line.contains("0x28(%r") && line.contains(",%r");
    assert!(
        found.iter().any(|line| indexed(&line)),
        "`scan` loads no byte at buffer + index + 0x28: {found:?}"
    );
    let header = |line: &&String| line.starts_with("add") && line.contains("$0x28");
    assert!(!found.iter().any(|line| header(&line)), "`scan` adds the header: {found:?}");
}

const SPILL: &str = r#"
fn spill(bytes: Bytes) -> int:
  let a0 = 0
  let a1 = 0
  let a2 = 0
  let a3 = 0
  let a4 = 0
  let a5 = 0
  let a6 = 0
  let a7 = 0
  let a8 = 0
  let a9 = 0
  let a10 = 0
  let a11 = 0
  let a12 = 0
  let a13 = 0
  let at = 0
  while at < bytes.length():
    c = int(bytes.get(at) ?: 0)
    now a0 = a0.add(c * 1, wrap)
    now a1 = a1.add(c * 2, wrap)
    now a2 = a2.add(c * 3, wrap)
    now a3 = a3.add(c * 4, wrap)
    now a4 = a4.add(c * 5, wrap)
    now a5 = a5.add(c * 6, wrap)
    now a6 = a6.add(c * 7, wrap)
    now a7 = a7.add(c * 8, wrap)
    now a8 = a8.add(c * 9, wrap)
    now a9 = a9.add(c * 10, wrap)
    now a10 = a10.add(c * 11, wrap)
    now a11 = a11.add(c * 12, wrap)
    now a12 = a12.add(c * 13, wrap)
    now a13 = a13.add(c * 14, wrap)
    now at = at.add(1, saturate)
  a0.add(a1, wrap).add(a2, wrap).add(a3, wrap).add(a4, wrap).add(a5, wrap).add(a6, wrap).add(a7, wrap).add(a8, wrap).add(a9, wrap).add(a10, wrap).add(a11, wrap).add(a12, wrap).add(a13, wrap)

fn main[log]():
  mut b = Bytes.withCapacity(1000)
  let i = 0
  while i < 1000:
    now b.push(1)
    now i = i + 1
  _ <= log.out(spill(b).text())
"#;

/// 7. A byte read at an index whose buffer is spilled to a stack slot (a
///    loop with more live values than registers, as jsonTape is) is still
///    one load at buffer + index + header: the buffer is moved from its
///    slot into `%rax` once, and the load folds `0x28(%rax,%r?)`
///    (target_x86_64.lsc, `elementAddress`, `spilled`), with no add into
///    `%rax` between them. Without the fold, jsonbench's Ir was +1.3% over
///    main.
#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_spilled_buffer_folds_into_one_memory_operand() {
    let found = instructions("spill-indexed", SPILL, "105000\n", "spill");
    // One move of the buffer from its slot into %rax, then, with nothing
    // added to %rax in between, the byte load at %rax + index + 0x28. (The
    // function's spilled accumulators add into their own slots, so a test
    // for any add of a slot would refuse good code.)
    let from_slot = |line: &String| {
        line.starts_with("mov")
            && (line.contains("(%rbp)") || line.contains("(%rsp)"))
            && line.ends_with("%rax")
    };
    let folded = found.iter().enumerate().any(|(i, line)| {
        if !from_slot(line) {
            return false;
        }
        for next in found[i + 1..].iter().take(4) {
            if next.starts_with("add") && next.ends_with("%rax") {
                return false;
            }
            if next.starts_with("movz") && next.contains("0x28(%rax,%r") {
                return true;
            }
        }
        false
    });
    assert!(folded, "`spill` folds no spilled buffer through %rax into a byte load: {found:?}");
}

/// The operand an instruction writes, as llvm-objdump prints it: the last,
/// after `, `.
fn destination(line: &str) -> &str {
    line.rsplit(", ").next().unwrap_or("")
}

/// Whether `operand` is memory at the buffer's header past a base and an
/// index register scaled by 8: `0x28(%r?,%r?,8)`.
fn scaled_by_eight(operand: &str) -> bool {
    operand.starts_with("0x28(%r") && operand.ends_with(",8)")
}

const PUSH: &str = r#"
fn fill(n: int) -> int:
  mut xs: List<int> = []
  let i = 0
  while i < n:
    now xs.push(i)
    now i = i + 1
  let sum = 0
  for x in xs:
    now sum = sum.add(x, wrap)
  sum

fn main[log]():
  _ <= log.out(fill(1000).text())
"#;

/// 4. A push with room counts its element in line: `fill` stores the new
///    length into its buffer's header itself (offset 0x20, heap.lsc's
///    `growFrontOps` as lower_lists.lsc's `growInLine` spells it), where
///    the push used to call `grow`'s front for it.
#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_push_with_room_counts_in_line() {
    let found = instructions("push-in-line", PUSH, "499500\n", "fill");
    let counted = |line: &&String| {
        let to = destination(line);
        line.starts_with("mov") && to.starts_with("0x20(%r") && !to.contains("sp)") && !to.contains("bp)")
    };
    assert!(found.iter().any(|line| counted(&line)), "`fill` stores no buffer length at 0x20: {found:?}");
}

const SQUARES: &str = r#"
fn squares(n: int) -> int:
  mut xs: List<int> = []
  let i = 0
  while i < n:
    now xs.push(0)
    now i = i + 1
  now i = 0
  while i < xs.length():
    now xs[i] = i.mul(i, wrap)
    now i = i + 1
  let sum = 0
  for x in xs:
    now sum = sum.add(x, wrap)
  sum

fn main[log]():
  _ <= log.out(squares(10).text())
"#;

/// 5. A word read or written at an index is one memory operand at scale 8
///    (`elementAddress`): `squares` stores `xs[i]` to `0x28(%r?,%r?,8)` and
///    its sum loads from one.
#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_word_index_is_one_memory_operand() {
    let found = instructions("squares", SQUARES, "285\n", "squares");
    let stored = |line: &&String| line.starts_with("mov") && scaled_by_eight(destination(line));
    assert!(found.iter().any(|line| stored(&line)), "`squares` stores no word at 0x28(_,_,8): {found:?}");
    let loaded = |line: &&String| {
        let operands = line.split_once(' ').map_or("", |(_, operands)| operands);
        let source = operands.split(", ").next().unwrap_or("");
        line.starts_with("mov") && scaled_by_eight(source)
    };
    assert!(found.iter().any(|line| loaded(&line)), "`squares` loads no word at 0x28(_,_,8): {found:?}");
}

const COUNT: &str = r#"
fn count(n: int) -> int:
  let i = 0
  while true:
    now i = i.add(1, wrap)
    if i >= n: break
  i

fn main[log]():
  _ <= log.out(count(1000).text())
"#;

/// 6. A branch on a constant is a jump or nothing (target_x86_64.lsc,
///    `Branch`): `while true` moves no 1 into a register to test it.
#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_constant_branch_tests_nothing() {
    let found = instructions("count", COUNT, "1000\n", "count");
    let tested = found.windows(2).any(|pair| {
        let register = pair[0].strip_prefix("movq $0x1, ").or_else(|| pair[0].strip_prefix("movl $0x1, "));
        register.is_some_and(|r| pair[1].starts_with("test") && pair[1].contains(r))
    });
    assert!(!tested, "`count` tests a constant 1: {found:?}");
}

const BREAK_CONTINUE: &str = r#"
fn upTo(limit: int in 0..100000) -> Seq<int>:
  let i = 0
  while i < limit:
    yield i
    now i = i + 1

fn sumSkip(limit: int in 0..100000) -> int:
  let total = 0
  for x in upTo(limit):
    if x == 777: break
    if x == limit.sub(5, saturate): continue
    now total = total.add(x, saturate)
  total

fn main[log]():
  _ <= log.out(sumSkip(1000).text())
"#;

#[test]
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore = "reads x86_64 Linux code")]
fn a_break_or_continue_is_one_conditional_jump() {
    let found = mnemonics("break_continue", BREAK_CONTINUE, "301476\n", "sumSkip");
    // A conditional jump on a compare (`jne`, `je`, `jl`, ...) with a
    // `jmp` right after it is a branch over a jump the cleanup should have
    // inverted. A `jo` to an overflow stub may be followed by any jump,
    // such as a loop's back edge, so it doesn't count; the stubs after the
    // function (`js`, `movabs`, `jmp`) have no such pair.
    let pairs: Vec<String> = found
        .windows(2)
        .filter(|w| w[0].starts_with('j') && w[0] != "jmp" && w[0] != "jo" && w[1] == "jmp")
        .map(|w| format!("{} {}", w[0], w[1]))
        .collect();
    assert!(pairs.is_empty(), "`sumSkip` branches over jumps: {pairs:?} in {found:?}");
}
