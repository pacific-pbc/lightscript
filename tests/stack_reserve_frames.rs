//! A static backstop for the stack-call reserve check (runtime/tasks.lsc,
//! `stackReserveFill`; tests/stack_reserve.rs). That check measures, at run
//! time, how deep `lsc_stack_call` and the task-side runtime helpers go on
//! a task's segment below the stack pointer they start from, and holds each
//! to `stackReserveBudget`, 768 bytes: what the 1,024-byte reserve left
//! above the 256-byte floor before the change that made the reserve
//! 2,048 and gave the other 1,024 to a checked entry's slow path. It runs
//! only where the program
//! runs: x86_64 Linux, and arm64 Linux under QEMU. Nothing in CI runs it
//! for macOS arm64.
//!
//! This test reads the same bound from the code instead. It builds
//! tests/programs/tasks-reserve-helpers.lsc for x86_64 Linux, arm64 Linux
//! and arm64 macOS, disassembles each with llvm-objdump, takes each
//! function's frame from its prologue, and sums the frames along the
//! deepest chain of direct calls from each check site's entry. Each sum
//! must be at most the budget.
//!
//! It is a backstop with known blind spots:
//! - It sees no call through an address (`blr`, `call` through a register).
//!   `segmentCall`'s call is one of those, and it runs on another stack,
//!   so that one is right to leave out. A callback the helpers call in
//!   place would be missed.
//! - A recursive cycle counts once: the walk does not go round it again.
//! - It reads every path the code has. Some of them never run on a task's
//!   segment, and those are cut by name (`SITES`), each with its reason.
//!   A cut whose function is reached from its site on no target fails the
//!   test, so a stale cut cannot stay. A cut also hides any new call of
//!   that function from the site's task path, which only a reader of
//!   runtime/tasks.lsc would catch.
//!
//! On x86_64 each chain also counts the 128-byte red zone below the
//! deepest frame's stack pointer, where lsc2 keeps values no `Asm` block
//! outlives (compiler/codegen/target_x86_64.lsc, `zone`), as a ceiling.
//!
//! On x86_64 and arm64 Linux its figures came out above the measured ones
//! (the PR that added this test has the comparison); it errs high only as
//! far as its prologue reading counts every frame.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `stackReserveBudget` in runtime/tasks.lsc: the most a check site may use
/// under the stack pointer it starts from.
const BUDGET: u64 = 768;

/// The x86_64 red zone, below a stack pointer, that lsc2's frames may use
/// with no `sub rsp` (compiler/codegen/target_x86_64.lsc's `zone`, which
/// the compiler's own bound counts): added once to each x86_64 chain, under
/// its deepest frame, as a ceiling.
const RED_ZONE_X86: u64 = 128;

/// A check site: its name in the run-time check's lines, the symbol its
/// chain starts from, and the callees cut from its chain, each with why
/// that call never runs in the site's reserve.
struct Site {
    name: &'static str,
    entry: &'static str,
    cuts: &'static [(&'static str, &'static str)],
}

const SITES: [Site; 10] = [
    Site {
        name: "stack-call",
        entry: "lsc_stack_call",
        cuts: &[(
            "lsc_system_call_worker",
            "stackMust's stop for a frame larger than any stack (required_frame past 2^64 - 2113): it ends the task",
        )],
    },
    Site { name: "safe-point", entry: "lsc_safe_point", cuts: &[] },
    Site { name: "system-call", entry: "lsc_system_call", cuts: &[] },
    Site { name: "worker-call", entry: "lsc_system_call_worker", cuts: &[] },
    Site { name: "yield", entry: "lsc_task_yield", cuts: &[] },
    Site { name: "park", entry: "lsc_task_park", cuts: &[] },
    Site { name: "channel-turn", entry: "lsc.task_channel_turn", cuts: &[] },
    Site { name: "event-wait", entry: "lsc.event_wait_until", cuts: NO_TASK },
    Site { name: "event-wait", entry: "lsc.event_wait_any", cuts: NO_TASK },
    Site {
        name: "event-wait",
        entry: "tasks.event",
        cuts: &[
            (
                "tasks.notifyLocked",
                "a notify: the event hook has a checked entry (`tasks.event.entry`), whose bound covers it",
            ),
            (
                "lsc.mutex_lock",
                "the notify's and the no-task branch's lock: see `NO_TASK` and the notify above",
            ),
            ("lsc.condition_wait_until", NO_TASK_BRANCH),
        ],
    },
];

/// Why the event waits' no-task branch is cut: runtime/tasks.lsc's
/// `eventWaitUntil` and `eventWaitAny` take the scheduler's lock and wait
/// on its condition only where `currentTask()` is null, on a thread of its
/// own, where they also read the clock for their deadline
/// (`schedulerNow`); with a task they store what they wait for and
/// suspend, with no lock and no clock. On macOS the lock and the clock
/// reach Apple's timer through several frames, so there those chains are
/// the deepest.
const NO_TASK_BRANCH: &str =
    "the branch for a thread with no task (a component's own thread), never on a task's segment";

const NO_TASK: &[(&str, &str)] = &[
    ("lsc.mutex_lock", NO_TASK_BRANCH),
    ("lsc.condition_wait_until", NO_TASK_BRANCH),
    ("tasks.waitUntil", NO_TASK_BRANCH),
    ("tasks.schedulerNow", NO_TASK_BRANCH),
];

/// The targets, and whether x86_64's return address adds 8 bytes a call.
const TARGETS: [(&str, bool); 3] = [("x86_64-linux", true), ("arm64-linux", false), ("arm64-macos", false)];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn succeeded(what: &str, output: Output) -> Vec<u8> {
    assert!(output.status.success(), "{what}: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

/// The llvm-objdump to read the builds with: `LSC_OBJDUMP`, else clang's
/// (`CC`, else `clang`), as tests/compiler_codegen.rs finds it. A missing
/// tool fails the test.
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

/// tests/programs/tasks-reserve-helpers.lsc built for `target` with its
/// symbols: the executable's path.
fn build(target: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stack_reserve_frames");
    std::fs::create_dir_all(&directory).unwrap();
    let executable = directory.join(format!("tasks-reserve-helpers-{target}"));
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .args(["build", "--dev", "--symbols", "--target", target])
        .arg("tests/programs/tasks-reserve-helpers.lsc")
        .arg("-o")
        .arg(&executable)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "{target}: {}", String::from_utf8_lossy(&built.stderr));
    executable
}

/// A function's frame in bytes, and the functions it calls directly or
/// jumps to at their start (a tail call).
struct Function {
    frame: u64,
    callees: Vec<String>,
}

/// The number an immediate operand writes, as `0x30`, `#0x30` or `#48`.
fn immediate(text: &str) -> Option<u64> {
    let text = text.trim().trim_start_matches('#');
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// The function a direct call or jump names, as `0x401230 <name>`, or
/// None for one into the middle of a function (`<name+0x10>`) or through
/// a register.
fn target_of(operands: &str) -> Option<String> {
    let start = operands.find('<')?;
    let end = operands[start..].find('>')? + start;
    let name = &operands[start + 1..end];
    (!name.contains('+')).then(|| name.to_string())
}

/// Each function of `path`'s text, by name (`parse`).
fn functions(objdump: &str, path: &Path, x86: bool) -> HashMap<String, Function> {
    let mut command = Command::new(objdump);
    command.args(["-d", "--no-show-raw-insn"]);
    if x86 {
        command.args(["-M", "intel"]);
    }
    let listing = String::from_utf8(succeeded("llvm-objdump", command.arg(path).output().unwrap())).unwrap();
    parse(&listing, x86)
}

/// Each function of an llvm-objdump listing, by name. The frame is what the
/// prologue takes from the stack pointer in its first 24 instructions:
/// x86_64's pushes and `sub rsp`, plus the return address; arm64's
/// pre-indexed stores and `sub sp, sp`, a shifted one (`lsl #12`, as lsc2's
/// `moveSp` writes for a frame of 4 KiB or more) counted shifted. A line's
/// comment goes first, as tests/compiler_codegen.rs drops it: `#` on
/// x86_64, `//` or `;` on arm64, where llvm-objdump writes the shifted
/// immediate's value after `sub sp, sp, #0x1, lsl #12`, as `// =0x1000`.
fn parse(listing: &str, x86: bool) -> HashMap<String, Function> {
    let mut functions: HashMap<String, Function> = HashMap::new();
    let mut current: Option<String> = None;
    let mut seen = 0;
    for line in listing.lines() {
        // A function's start: `0000000000401230 <name>:`.
        if let Some(rest) = line.strip_suffix(">:")
            && let Some((address, name)) = rest.split_once(" <")
            && address.chars().all(|c| c.is_ascii_hexdigit())
        {
            functions
                .insert(name.to_string(), Function { frame: if x86 { 8 } else { 0 }, callees: Vec::new() });
            current = Some(name.to_string());
            seen = 0;
            continue;
        }
        let Some(name) = &current else { continue };
        let Some((address, rest)) = line.trim_start().split_once(':') else { continue };
        if address.is_empty() || !address.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let code = if x86 {
            rest.split('#').next()
        } else {
            rest.split("//").next().and_then(|code| code.split(';').next())
        };
        let text = code.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let (mnemonic, operands) = text.split_once(' ').unwrap_or((text.as_str(), ""));
        let function = functions.get_mut(name).unwrap();
        seen += 1;
        if seen <= 24 {
            if x86 {
                if mnemonic == "push" {
                    function.frame += 8;
                } else if mnemonic == "sub"
                    && let Some(amount) = operands.strip_prefix("rsp, ").and_then(immediate)
                {
                    function.frame += amount;
                }
            } else if (mnemonic == "stp" || mnemonic == "str")
                && operands.contains("[sp, #-")
                && operands.ends_with("]!")
            {
                let at = operands.find("[sp, #-").unwrap() + "[sp, #-".len();
                function.frame += immediate(operands[at..].trim_end_matches("]!")).unwrap_or(0);
            } else if mnemonic == "sub"
                && let Some(rest) = operands.strip_prefix("sp, sp, ")
            {
                let mut words = rest.split(", ");
                let amount = words.next().and_then(immediate).unwrap_or(0);
                let shifted = words.next().is_some_and(|shift| shift.trim() == "lsl #12");
                function.frame += if shifted { amount << 12 } else { amount };
            }
        }
        let calls = if x86 { mnemonic == "call" } else { mnemonic == "bl" };
        let jumps = if x86 { mnemonic == "jmp" } else { mnemonic == "b" };
        if (calls || jumps)
            && let Some(callee) = target_of(operands)
            && &callee != name
        {
            function.callees.push(callee);
        }
    }
    functions
}

/// The deepest chain of direct calls from `name`, with `cuts` left out: its
/// bytes, the chain, each function with its frame, and whether the walk
/// skipped a callee because it was already on `path` (a cycle). A function
/// already on the chain adds nothing. A result is kept in `memo` only when
/// nothing under it was skipped for being on the path: one that was depends
/// on the path it was reached by, and reused from another path it could
/// leave a cycle out altogether.
fn deepest(
    functions: &HashMap<String, Function>,
    name: &str,
    cuts: &HashSet<&str>,
    path: &mut Vec<String>,
    memo: &mut HashMap<String, (u64, Vec<String>)>,
) -> (u64, Vec<String>, bool) {
    if let Some((bytes, chain)) = memo.get(name) {
        return (*bytes, chain.clone(), false);
    }
    let Some(function) = functions.get(name) else { return (0, Vec::new(), false) };
    path.push(name.to_string());
    let mut best = (0, Vec::new());
    let mut skipped = false;
    for callee in &function.callees {
        if cuts.contains(callee.as_str()) {
            continue;
        }
        if path.contains(callee) {
            skipped = true;
            continue;
        }
        let below = deepest(functions, callee, cuts, path, memo);
        skipped |= below.2;
        if below.0 > best.0 {
            best = (below.0, below.1);
        }
    }
    path.pop();
    let mut chain = vec![format!("{name}:{}", function.frame)];
    chain.extend(best.1);
    let bytes = function.frame + best.0;
    if !skipped {
        memo.insert(name.to_string(), (bytes, chain.clone()));
    }
    (bytes, chain, skipped)
}

/// Whether `target` is reached from `name` by direct calls.
fn reaches(functions: &HashMap<String, Function>, name: &str, target: &str) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![name.to_string()];
    while let Some(next) = stack.pop() {
        if next == target {
            return true;
        }
        if !seen.insert(next.clone()) {
            continue;
        }
        if let Some(function) = functions.get(&next) {
            stack.extend(function.callees.iter().cloned());
        }
    }
    false
}

#[test]
fn each_check_site_fits_its_budget_by_its_frames() {
    let objdump = llvm_objdump();
    let mut failures = Vec::new();
    // Each site's cuts that some target reaches.
    let mut reached: HashSet<(usize, &str)> = HashSet::new();
    for (target, x86) in TARGETS {
        let functions = functions(&objdump, &build(target), x86);
        for (index, site) in SITES.iter().enumerate() {
            let what = format!("{target} {} ({})", site.name, site.entry);
            if !functions.contains_key(site.entry) {
                failures.push(format!("{what}: no function {} in the build", site.entry));
                continue;
            }
            for (cut, _) in site.cuts {
                if reaches(&functions, site.entry, cut) {
                    reached.insert((index, cut));
                }
            }
            let cuts: HashSet<&str> = site.cuts.iter().map(|(cut, _)| *cut).collect();
            let (mut bytes, mut chain, _) =
                deepest(&functions, site.entry, &cuts, &mut Vec::new(), &mut HashMap::new());
            if x86 {
                bytes += RED_ZONE_X86;
                chain.push(format!("red zone:{RED_ZONE_X86}"));
            }
            eprintln!("{what}: {bytes} bytes: {}", chain.join(" -> "));
            if bytes > BUDGET {
                failures.push(format!(
                    "{what}: {bytes} bytes, over the {BUDGET}-byte budget: {}",
                    chain.join(" -> ")
                ));
            }
        }
    }
    for (index, site) in SITES.iter().enumerate() {
        for (cut, _) in site.cuts {
            if !reached.contains(&(index, *cut)) {
                failures.push(format!(
                    "{} ({}): the cut {cut} is reached on no target; drop it",
                    site.name, site.entry
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A function of a made-up graph: its frame and its callees.
fn function(frame: u64, callees: &[&str]) -> Function {
    Function { frame, callees: callees.iter().map(|name| name.to_string()).collect() }
}

/// A cycle: A calls C, then B; B calls C; C calls B and D.
/// Walking C first reaches B with C on the path, so B's result then leaves
/// out B -> C -> D. Kept and reused when A calls B, it would make A's
/// deepest chain A -> C -> B, 111 bytes, where A -> B -> C -> D is 112.
#[test]
fn a_cycle_reached_by_two_paths_counts_its_deepest_walk() {
    let functions: HashMap<String, Function> = [
        ("A", function(10, &["C", "B"])),
        ("B", function(100, &["C"])),
        ("C", function(1, &["B", "D"])),
        ("D", function(1, &[])),
    ]
    .into_iter()
    .map(|(name, function)| (name.to_string(), function))
    .collect();
    let (bytes, chain, _) = deepest(&functions, "A", &HashSet::new(), &mut Vec::new(), &mut HashMap::new());
    assert_eq!((bytes, chain), (112, vec!["A:10".into(), "B:100".into(), "C:1".into(), "D:1".into()]));
}

/// Fixed listing lines in llvm-objdump's own form: the shifted `sub` that
/// lsc2's `moveSp` writes for a frame of 4 KiB or more, with the comment
/// llvm-objdump puts after it, counts its whole 4 KiB; a direct call and a
/// tail jump are callees, a call into a function's middle is not; and on
/// x86_64 a `#` comment is dropped.
#[test]
fn the_listing_reader_counts_a_shifted_frame_and_drops_comments() {
    let arm64 = "\
0000000000401000 <tasks.big>:
  401000: \tstp\tx29, x30, [sp, #-0x10]!
  401004: \tmov\tx29, sp
  401008: \tsub\tsp, sp, #0x1, lsl #12 // =0x1000
  40100c: \tsub\tsp, sp, #0x20
  401010: \tbl\t0x402000 <tasks.callee>
  401014: \tbl\t0x402010 <tasks.callee+0x10>
  401018: \tb\t0x403000 <tasks.tail>
";
    let functions = parse(arm64, false);
    let big = &functions["tasks.big"];
    assert_eq!(big.frame, 0x10 + 0x1000 + 0x20);
    assert_eq!(big.callees, vec!["tasks.callee".to_string(), "tasks.tail".to_string()]);
    let x86 = "\
0000000000401000 <tasks.small>:
  401000: \tpush\trbp
  401001: \tmov\trbp, rsp
  401004: \tsub\trsp, 0x30
  401008: \tcall\tqword ptr [rip + 0x1000]  # 0x402008 <tasks.data>
  40100f: \tcall\t0x402000 <tasks.callee>
";
    let functions = parse(x86, true);
    let small = &functions["tasks.small"];
    assert_eq!(small.frame, 8 + 8 + 0x30);
    assert_eq!(small.callees, vec!["tasks.callee".to_string()]);
}
