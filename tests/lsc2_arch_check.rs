//! Unit U4a: the checker types each operation of the `arch`
//! capability and applies the `[irq]` rules to them
//! (compiler/lsc2/typer_operations.lsc, `archOperation`;
//! compiler/lsc2/irq.lsc, `irqArchRefusal`), as the Rust lsc did
//! (src/check/arch.rs; src/check/irq.rs, `arch_refusal`; cited here and
//! below as they were at 46bff09fc4, compiler/lsc2/README.md). These are
//! the checks that the Rust lsc's tests/freestanding_image.rs made through
//! its library's `compile_to_ir_freestanding`, and src/check/irq.rs's unit
//! tests through its `check_source`, both gone with its sources
//! (14f0e75ac9), made here through the `lsc` binary under test
//! (`lsc_test_compiler::path()`).
//!
//! `lsc check` takes no target: `arch` and `[irq]` code check as native
//! (src/check/targets.rs, `Target`; compiler/lsc2/targets.lsc), and only a
//! native or node build refuses them. So each source gets `fn main(): pass`
//! after it, and is checked as a dev build (`--dev`), as the library's
//! build is, so that `print` in `[irq]` code meets the `[irq]` rule, not
//! the prod one. Each case compares lsc's error line, with its place, and
//! each help line under it. The checks that need `--target aarch64-none`
//! itself, `osMain`'s and the handlers' shapes (src/check/freestanding.rs),
//! are in tests/lsc2_freestanding.rs, which builds that target with lsc2.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// `osMain` of tests/freestanding_image.rs's `[irq]` cases.
const OS_MAIN: &str = "pub fn osMain[arch](deviceTree: int) -> int:\n  return 0\n";

/// tests/freestanding_image.rs's `OS_MAIN_RETURNS_7`.
const OS_MAIN_RETURNS_7: &str = "pub fn osMain(deviceTree: int) -> int:\n  return 7\n";

/// `osCore`'s parameters, as its shape names them.
const OS_CORE_PARAMS: &str = "index: uint64, word0: uint64, word1: uint64";

fn dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc2-arch-check");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What `lsc check --dev` says of `source` with `fn main(): pass` after
/// it, as the file `<name>.lsc`: `None` where it passes, else its first
/// error line without the file's name, `<line>:<column>: error:
/// <message>`, and each help line under it. Output with no error line,
/// such as a stand-aside, is given whole.
fn said(name: &str, source: &str) -> Option<String> {
    let file = format!("{name}.lsc");
    std::fs::write(dir().join(&file), format!("{source}\nfn main(): pass\n")).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(dir())
        .args(["check", "--dev", &file])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return None;
    }
    let mut lines = stderr.lines().skip_while(|line| !line.contains(": error: "));
    let Some(error) = lines.next() else {
        return Some(format!("{}{stderr}", String::from_utf8_lossy(&out.stdout)));
    };
    let mut kept = vec![error.strip_prefix(&format!("{file}:")).unwrap_or(error).to_string()];
    kept.extend(lines.take_while(|line| line.starts_with("  help: ")).map(str::to_string));
    Some(kept.join("\n"))
}

/// Checks each `(name, source, want)`, where `want` is what `said` must
/// give, and reports every case that differs at once, with what lsc said.
fn expect(cases: &[(String, String, Option<String>)]) {
    let mut wrong = Vec::new();
    for (name, source, want) in cases {
        let got = said(name, source);
        if &got != want {
            wrong.push(format!("{name}:\n  want: {want:?}\n  got:  {got:?}\n{source}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} cases differ:\n\n{}", wrong.len(), cases.len(), wrong.join("\n\n"));
}

/// A case that `lsc check` refuses with `want`.
fn refused(
    name: impl Into<String>,
    source: impl Into<String>,
    want: impl Into<String>,
) -> (String, String, Option<String>) {
    (name.into(), source.into(), Some(want.into()))
}

/// A case that `lsc check` passes.
fn passes(name: impl Into<String>, source: impl Into<String>) -> (String, String, Option<String>) {
    (name.into(), source.into(), None)
}

/// lsc's refusal, at `place`, of operation `name` in `function`, which
/// holds `held` (a list's inside, or "") and not `need`, with the help
/// that names the list to write (src/check/capabilities.rs,
/// `require_capabilities` and `hold_help`), and that `lsc fix` writes it.
fn needs(place: &str, name: &str, need: &str, function: &str, held: &str) -> String {
    let list = if held.is_empty() { format!("[{need}]") } else { format!("[{held}, {need}]") };
    format!(
        "{place}: error: `{name}` needs `{need}`; `{function}` does not hold it\n  help: list it in the declaration, as \
         in `fn {function}{list}(...)`; each caller of `{function}` then needs `{need}` too\n  help: `lsc fix <file>` \
         makes this edit"
    )
}

/// lsc's refusal, at `place`, of a `found` value where the operation takes
/// a `to`, with the help that names the conversions (src/check.rs).
fn narrowed(place: &str, to: &str, found: &str) -> String {
    format!(
        "{place}: error: expected `{to}`, found `{found}`\n  help: convert with `{to}(x)`, which compiles when the \
         value always fits `{to}`; otherwise name the behavior: `x.to({to}, wrap)`, `x.to({to}, saturate)`, or \
         `x.to({to}, checked)`, which yields `{to} | null`"
    )
}

/// `fn helper()` calling `call` without `arch`, which `osMain[arch]` calls.
fn in_helper(call: &str) -> String {
    format!(
        "fn helper():\n  {call}\n\npub fn osMain[arch](deviceTree: int) -> int:\n  helper()\n  return 0\n"
    )
}

/// `osMain[arch]` calling `call`.
fn in_os_main(call: &str) -> String {
    format!("pub fn osMain[arch](deviceTree: int) -> int:\n  {call}\n  return 0\n")
}

/// `onIrq[irq, arch]` calling `call`, then [OS_MAIN].
fn in_on_irq(call: &str) -> String {
    format!("pub fn onIrq[irq, arch](frame: uint64):\n  {call}\n\n{OS_MAIN}")
}

/// tests/freestanding_image.rs, `an_accessor_missing_from_the_table_is_refused_by_name`,
/// `a_caller_without_arch_is_refused_by_the_missing_capability_message`,
/// and `read_mpidr_el1_needs_arch_and_has_no_write`.
#[test]
fn sysreg_and_mmio_accessors_need_arch_and_the_table_names_each() {
    expect(&[
        refused(
            "no-write-cntfrq",
            in_os_main("arch.sysreg.writeCntfrqEl0(1)"),
            "2:14: error: unknown capability operation `arch.sysreg.writeCntfrqEl0`",
        ),
        refused(
            "read32-without-arch",
            in_helper("v = arch.mmio.read32(0x0900_0000)"),
            needs("2:16", "arch.mmio.read32", "arch", "helper", ""),
        ),
        refused(
            "mpidr-without-arch",
            in_helper("v = arch.sysreg.readMpidrEl1()"),
            needs("2:18", "arch.sysreg.readMpidrEl1", "arch", "helper", ""),
        ),
        refused(
            "no-write-mpidr",
            in_os_main("arch.sysreg.writeMpidrEl1(1)"),
            "2:14: error: unknown capability operation `arch.sysreg.writeMpidrEl1`",
        ),
        refused(
            "no-read-eoir",
            in_os_main("v = arch.sysreg.readIccEoir1El1()"),
            "2:18: error: unknown capability operation `arch.sysreg.readIccEoir1El1`",
        ),
        refused(
            "unknown-group",
            in_os_main("arch.cache.clean(1)"),
            "2:13: error: unknown capability operation `arch.cache.clean`",
        ),
        // `arch.sysreg` is a part of `arch`, not a value with methods.
        refused(
            "sysreg-case",
            in_os_main("v = arch.sysreg.readvbarEl1()"),
            "2:18: error: unknown capability operation `arch.sysreg.readvbarEl1`",
        ),
    ]);
}

/// tests/freestanding_image.rs, `panic_regs_text_and_values_are_checked`
/// (step 4, section 2.7 items 1 and 2).
#[test]
fn panic_regs_text_and_values_are_checked() {
    let long = format!("arch.panicRegs(\"{}\")", "x".repeat(161));
    expect(&[
        refused(
            "panic-text-name",
            in_os_main("t = \"x\"\n  arch.panicRegs(t)"),
            "3:18: error: `arch.panicRegs` text must be a string literal",
        ),
        refused(
            "panic-text-interpolated",
            in_os_main("arch.panicRegs(f'tree ${deviceTree}')"),
            "2:18: error: `arch.panicRegs` text must be a string literal",
        ),
        refused(
            "panic-three-holes",
            in_os_main("arch.panicRegs(\"a {} b {} c {}\", 1, 2)"),
            "2:7: error: `arch.panicRegs` text has 3 `{}` holes and 2 values",
        ),
        refused(
            "panic-no-hole",
            in_os_main("arch.panicRegs(\"a\", 1)"),
            "2:7: error: `arch.panicRegs` text has 0 `{}` holes and 1 value",
        ),
        refused(
            "panic-five-values",
            in_os_main("arch.panicRegs(\"{}{}{}{}{}\", 1, 2, 3, 4, 5)"),
            "2:7: error: `arch.panicRegs` takes a string literal and at most four values, found 6 arguments",
        ),
        refused(
            "panic-long",
            in_os_main(&long),
            "2:18: error: `arch.panicRegs` text is at most 160 bytes, found 161",
        ),
        refused(
            "panic-newline",
            in_os_main("arch.panicRegs(\"two\\nlines\")"),
            "2:18: error: `arch.panicRegs` text must be printable ASCII",
        ),
        refused(
            "panic-string-value",
            in_os_main("arch.panicRegs(\"{}\", \"s\")"),
            "2:24: error: `arch.panicRegs` prints integers of at most 64 bits, not `str`",
        ),
        refused(
            "panic-without-arch",
            "pub fn osMain(deviceTree: int) -> int:\n  arch.panicRegs(\"x\")\n",
            needs("2:7", "arch.panicRegs", "arch", "osMain", ""),
        ),
    ]);
}

/// tests/freestanding_image.rs, the refusals of
/// `preempt_request_needs_irq_and_both_lower_to_runtime_calls` (Ask 1):
/// `request` needs `irq` as well as `arch`, so task code cannot call it;
/// `count` needs `arch`. src/check/irq.rs, `preempt_request_needs_irq`:
/// `[irq]` code may call both.
#[test]
fn preempt_request_needs_irq_and_count_needs_arch() {
    expect(&[
        refused(
            "request-without-irq",
            in_os_main("arch.preempt.request()"),
            needs("2:15", "arch.preempt.request", "irq", "osMain", "arch"),
        ),
        refused(
            "count-without-arch",
            "pub fn osMain(deviceTree: int) -> int:\n  if arch.preempt.count() > 0:\n    return 1\n  return 0\n",
            needs("2:18", "arch.preempt.count", "arch", "osMain", ""),
        ),
        refused(
            "preempt-reset",
            in_os_main("arch.preempt.reset()"),
            "2:15: error: unknown capability operation `arch.preempt.reset`",
        ),
        passes("preempt-in-irq", in_on_irq("if arch.preempt.count() < 100:\n    arch.preempt.request()")),
    ]);
}

/// tests/freestanding_image.rs,
/// `cntvct_cpu_index_and_psci_need_arch_and_have_no_write` and the
/// refusals of `psci_is_refused_in_irq_code_and_cntvct_and_cpu_index_are_not`
/// whose `[irq]` code that reads the counter and the
/// core's index checks.
#[test]
fn cntvct_cpu_index_and_psci_need_arch_and_psci_is_task_code() {
    expect(&[
        refused(
            "cntvct-without-arch",
            in_helper("v = arch.sysreg.readCntvctEl0()"),
            needs("2:18", "arch.sysreg.readCntvctEl0", "arch", "helper", ""),
        ),
        refused(
            "cpu-index-without-arch",
            in_helper("v = arch.cpu.index()"),
            needs("2:15", "arch.cpu.index", "arch", "helper", ""),
        ),
        refused(
            "use-smc-without-arch",
            in_helper("arch.psci.useSmc(true)"),
            needs("2:12", "arch.psci.useSmc", "arch", "helper", ""),
        ),
        refused(
            "psci-version-without-arch",
            in_helper("v = arch.psci.version()"),
            needs("2:16", "arch.psci.version", "arch", "helper", ""),
        ),
        refused(
            "no-write-cntvct",
            in_os_main("arch.sysreg.writeCntvctEl0(1)"),
            "2:14: error: unknown capability operation `arch.sysreg.writeCntvctEl0`",
        ),
        refused(
            "no-cpu-set-index",
            in_os_main("arch.cpu.setIndex(1)"),
            "2:11: error: unknown capability operation `arch.cpu.setIndex`",
        ),
        refused(
            "no-cpu-write-index",
            in_os_main("arch.cpu.writeIndex(1)"),
            "2:11: error: unknown capability operation `arch.cpu.writeIndex`",
        ),
        refused(
            "no-psci-set-version",
            in_os_main("arch.psci.setVersion(1)"),
            "2:12: error: unknown capability operation `arch.psci.setVersion`",
        ),
        refused(
            "use-smc-in-irq",
            in_on_irq("arch.psci.useSmc(true)"),
            "2:12: error: `arch.psci.useSmc` is not allowed in `[irq]` code: set up PSCI from task code",
        ),
        refused(
            "psci-version-in-irq",
            in_on_irq("v = arch.psci.version()"),
            "2:16: error: `arch.psci.version` is not allowed in `[irq]` code: set up PSCI from task code",
        ),
        passes(
            "cntvct-and-cpu-index-in-irq",
            in_on_irq("if arch.sysreg.readCntvctEl0() > arch.cpu.index():\n    arch.preempt.request()"),
        ),
    ]);
}

/// tests/freestanding_image.rs, `smp_operations_need_arch_and_take_their_arguments`
/// and the refusal of `smp_start_core_is_refused_in_irq_code_and_core_online_is_not`
/// (M3 Stage A, PR A5).
#[test]
fn smp_operations_need_arch_and_take_their_arguments() {
    expect(&[
        refused(
            "start-core-without-arch",
            in_helper("v = arch.smp.startCore(1, 1, 0, 0)"),
            needs("2:15", "arch.smp.startCore", "arch", "helper", ""),
        ),
        refused(
            "core-online-without-arch",
            in_helper("v = arch.smp.coreOnline(1)"),
            needs("2:15", "arch.smp.coreOnline", "arch", "helper", ""),
        ),
        refused(
            "stop-core",
            in_os_main("arch.smp.stopCore(1)"),
            "2:11: error: unknown capability operation `arch.smp.stopCore`",
        ),
        refused(
            "start-core-two-arguments",
            in_os_main("v = arch.smp.startCore(1, 1)"),
            "2:15: error: `arch.smp.startCore` takes 4 arguments, found 2",
        ),
        refused(
            "core-online-no-argument",
            in_os_main("v = arch.smp.coreOnline()"),
            "2:15: error: `arch.smp.coreOnline` takes 1 arguments, found 0",
        ),
        refused(
            "start-core-in-irq",
            in_on_irq("v = arch.smp.startCore(1, 1, 0, 0)"),
            "2:15: error: `arch.smp.startCore` is not allowed in `[irq]` code: start cores from task code",
        ),
        passes("core-online-in-irq", in_on_irq("if arch.smp.coreOnline(1):\n    arch.preempt.request()")),
    ]);
}

/// tests/freestanding_image.rs, `os_core_is_checked_with_the_irq_rules` (M3
/// Stage A, PR A6): `osCore` holds `irq`, so the `[irq]` rules check it.
/// `os_core_shape_is_checked_and_its_thunk_replaces_the_weak_default`'s
/// refusals are `osCore`'s shape (src/check/freestanding.rs,
/// `handler_shapes`), which only `--target aarch64-none` checks:
/// tests/lsc2_freestanding.rs makes them, in its test of the same name.
/// Its `osCore` that calls `coreOnline` and writes MMIO checks.
#[test]
fn os_core_is_checked_with_the_irq_rules() {
    let head = format!("pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  ");
    let case = |handler: String| format!("{handler}\n{OS_MAIN_RETURNS_7}");
    expect(&[
        refused(
            "os-core-log",
            case(format!("pub fn osCore[irq, arch, log]({OS_CORE_PARAMS}): pass\n")),
            "1:5: error: an `[irq]` function cannot hold `log`: print allocates and writes the console; report a \
             fatal error with `arch.panicRegs`",
        ),
        refused(
            "os-core-print",
            case(format!("{head}print(\"core\")\n")),
            "2:3: error: an `[irq]` function cannot call `print`: print allocates and writes the console; report a \
             fatal error with `arch.panicRegs`",
        ),
        refused(
            "os-core-debug-text",
            case(format!("{head}debugText(7)\n")),
            "2:3: error: an `[irq]` function cannot call `debugText`: it allocates the string it gives; report a \
             fatal error with `arch.panicRegs`",
        ),
        refused(
            "os-core-task-capability",
            case(format!("pub fn osCore[irq, arch, task]({OS_CORE_PARAMS}): pass\n")),
            "1:5: error: an `[irq]` function holds only `irq` and `arch`: remove `task`",
        ),
        refused(
            "os-core-starts-a-task",
            case(format!("fn helper() -> int:\n  return 1\n\n{head}t = task helper()\n")),
            "5:7: error: `task` needs the `task` capability; `osCore` does not hold it\n  help: list it in the \
             declaration, as in `fn osCore[irq, arch, task](...)`; each caller of `osCore` then needs `task` too",
        ),
        refused(
            "os-core-channel",
            case(format!("{head}ch = Channel<int>(capacity: 1)\n")),
            "2:8: error: a channel is not allowed: `[irq]` code cannot start or wait on tasks",
        ),
        refused(
            "os-core-string",
            case(format!("{head}s = \"core\"\n")),
            "2:7: error: a `str` value allocates; `[irq]` code cannot allocate: an interrupt can arrive while a \
             task holds the allocator's lock",
        ),
        refused(
            "os-core-task-code",
            case(format!("fn helper(): pass\n\n{head}helper()\n")),
            "4:3: error: `helper` is not an `[irq]` function: `[irq]` code runs on the exception stack and calls \
             only `[irq]` functions and `arch` operations",
        ),
        refused(
            "os-core-irq-enable",
            case(format!("{head}arch.irq.enable()\n")),
            "2:11: error: `arch.irq.enable` is not allowed in `[irq]` code: interrupts stay masked until the \
             handler returns",
        ),
        refused(
            "os-core-start-core",
            case(format!("{head}r = arch.smp.startCore(word0, index, 0, 0)\n")),
            "2:15: error: `arch.smp.startCore` is not allowed in `[irq]` code: start cores from task code",
        ),
        passes(
            "os-core-checks",
            case(format!(
                "pub fn osCore[arch, irq]({OS_CORE_PARAMS}):\n  if arch.smp.coreOnline(index):\n    \
                 arch.mmio.write64(word1, word0)\n"
            )),
        ),
    ]);
}

/// tests/freestanding_image.rs, `mmio_8_16_and_barriers_need_arch_and_take_their_arguments`
/// and `mmio_8_16_and_barriers_are_allowed_in_irq_code`'s check (M4).
#[test]
fn mmio_8_16_and_barriers_need_arch_and_take_their_arguments() {
    let mut cases = Vec::new();
    for (call, place, name) in [
        ("v = arch.mmio.read8(0x0900_0000)", "2:16", "arch.mmio.read8"),
        ("arch.mmio.write8(0x0900_0000, 1)", "2:12", "arch.mmio.write8"),
        ("v = arch.mmio.read16(0x0900_0000)", "2:16", "arch.mmio.read16"),
        ("arch.mmio.write16(0x0900_0000, 1)", "2:12", "arch.mmio.write16"),
        ("arch.barrier.ishst()", "2:15", "arch.barrier.ishst"),
        ("arch.barrier.ishld()", "2:15", "arch.barrier.ishld"),
        ("arch.barrier.ish()", "2:15", "arch.barrier.ish"),
        ("arch.barrier.oshst()", "2:15", "arch.barrier.oshst"),
        ("arch.barrier.oshld()", "2:15", "arch.barrier.oshld"),
    ] {
        cases.push(refused(
            format!("{name}-without-arch"),
            in_helper(call),
            needs(place, name, "arch", "helper", ""),
        ));
    }
    cases.push(refused(
        "barrier-sy",
        in_os_main("arch.barrier.sy()"),
        "2:15: error: unknown capability operation `arch.barrier.sy`",
    ));
    for (call, place, name, arity, found) in [
        ("v = arch.mmio.read8()", "2:16", "arch.mmio.read8", 1, 0),
        ("arch.mmio.write16(0x0900_0000)", "2:12", "arch.mmio.write16", 2, 1),
        ("arch.barrier.ishst(1)", "2:15", "arch.barrier.ishst", 0, 1),
    ] {
        cases.push(refused(
            format!("{name}-arity"),
            in_os_main(call),
            format!("{place}: error: `{name}` takes {arity} arguments, found {found}"),
        ));
    }
    let typed = |call: &str| in_os_main(&format!("a: uint64 = 0x0900_0000\n  v: uint32 = 1\n  {call}"));
    cases.push(refused("write8-width", typed("arch.mmio.write8(a, v)"), narrowed("4:23", "uint8", "uint32")));
    cases.push(refused(
        "write16-width",
        typed("arch.mmio.write16(a, v)"),
        narrowed("4:24", "uint16", "uint32"),
    ));
    cases.push(passes(
        "mmio-8-16-types",
        in_os_main(
            "a: uint64 = 0x0900_0000\n  b: uint8 = arch.mmio.read8(a)\n  h: uint16 = arch.mmio.read16(a)\n  \
             arch.mmio.write8(a, b)\n  arch.mmio.write16(a, h)",
        ),
    ));
    cases.push(passes(
        "mmio-8-16-and-barriers-in-irq",
        in_on_irq(
            "b = arch.mmio.read8(0x0900_0018)\n  arch.mmio.write8(0x0900_0000, b)\n  h = arch.mmio.read16(0x0900_0018)\n  \
             arch.mmio.write16(0x0900_0000, h)\n  arch.barrier.ishst()\n  arch.barrier.ishld()\n  arch.barrier.ish()\n  \
             arch.barrier.oshst()\n  arch.barrier.oshld()",
        ),
    ));
    expect(&cases);
}

/// tests/freestanding_image.rs, `dma_operations_need_arch_and_take_their_arguments`,
/// `dma_accessors_are_allowed_in_irq_code`'s check and
/// `dma_reserve_and_copies_are_refused_in_irq_code` (M4 ask 2, Ask 6).
#[test]
fn dma_operations_need_arch_and_take_their_arguments() {
    let mut cases = Vec::new();
    for (call, place, name) in [
        ("s = arch.dma.size()", "2:15", "arch.dma.size"),
        ("r = arch.dma.reserve(64)", "2:15", "arch.dma.reserve"),
        ("v = arch.dma.read8(0x4000_0000)", "2:15", "arch.dma.read8"),
        ("arch.dma.write8(0x4000_0000, 1)", "2:11", "arch.dma.write8"),
        ("v = arch.dma.read16(0x4000_0000)", "2:15", "arch.dma.read16"),
        ("arch.dma.write16(0x4000_0000, 1)", "2:11", "arch.dma.write16"),
        ("v = arch.dma.read32(0x4000_0000)", "2:15", "arch.dma.read32"),
        ("arch.dma.write32(0x4000_0000, 1)", "2:11", "arch.dma.write32"),
        ("v = arch.dma.read64(0x4000_0000)", "2:15", "arch.dma.read64"),
        ("arch.dma.write64(0x4000_0000, 1)", "2:11", "arch.dma.write64"),
        ("b = arch.dma.copyIn(0x4000_0000, 4)", "2:15", "arch.dma.copyIn"),
        ("arch.dma.copyOut(0x4000_0000, \"ab\".bytes())", "2:11", "arch.dma.copyOut"),
    ] {
        cases.push(refused(
            format!("{name}-without-arch"),
            in_helper(call),
            needs(place, name, "arch", "helper", ""),
        ));
    }
    cases.push(refused(
        "dma-free",
        in_os_main("arch.dma.free(0x4000_0000)"),
        "2:11: error: unknown capability operation `arch.dma.free`",
    ));
    for (call, place, name, arity, found) in [
        ("s = arch.dma.size(1)", "3:15", "arch.dma.size", 0, 1),
        ("r = arch.dma.reserve()", "3:15", "arch.dma.reserve", 1, 0),
        ("v = arch.dma.read8()", "3:15", "arch.dma.read8", 1, 0),
        ("arch.dma.write64(a)", "3:11", "arch.dma.write64", 2, 1),
        ("b = arch.dma.copyIn(a)", "3:15", "arch.dma.copyIn", 2, 1),
        ("arch.dma.copyOut(a, a, a)", "3:11", "arch.dma.copyOut", 2, 3),
    ] {
        cases.push(refused(
            format!("{name}-arity"),
            in_os_main(&format!("a: uint64 = 0x4000_0000\n  {call}")),
            format!("{place}: error: `{name}` takes {arity} arguments, found {found}"),
        ));
    }
    let typed = |call: &str| {
        in_os_main(&format!("a: uint64 = 0x4000_0000\n  w: uint32 = 1\n  d: uint64 = 2\n  {call}"))
    };
    cases.push(refused(
        "dma-write8-width",
        typed("arch.dma.write8(a, w)"),
        narrowed("5:22", "uint8", "uint32"),
    ));
    cases.push(refused(
        "dma-write16-width",
        typed("arch.dma.write16(a, w)"),
        narrowed("5:23", "uint16", "uint32"),
    ));
    cases.push(refused(
        "dma-write32-width",
        typed("arch.dma.write32(a, d)"),
        narrowed("5:23", "uint32", "uint64"),
    ));
    cases.push(refused(
        "dma-write64-width",
        typed("arch.dma.write64(a, w)"),
        narrowed("5:23", "uint64", "uint32"),
    ));
    cases.push(refused(
        "dma-read32-address",
        typed("v = arch.dma.read32(w)"),
        narrowed("5:23", "uint64", "uint32"),
    ));
    cases.push(refused(
        "dma-reserve-bytes",
        typed("r = arch.dma.reserve(w)"),
        narrowed("5:24", "uint64", "uint32"),
    ));
    cases.push(refused(
        "dma-copy-in-length",
        typed("b = arch.dma.copyIn(a, d)"),
        narrowed("5:26", "int", "uint64"),
    ));
    cases.push(refused(
        "dma-copy-out-string",
        typed("arch.dma.copyOut(a, \"ab\")"),
        "5:23: error: expected `Bytes`, found `str`",
    ));
    cases.push(passes(
        "dma-types",
        in_os_main(
            "size: uint64 in 1048576..1048576 = arch.dma.size()\n  a: uint64 = arch.dma.reserve(size)\n  \
             b: uint8 = arch.dma.read8(a)\n  h: uint16 = arch.dma.read16(a)\n  w: uint32 = arch.dma.read32(a)\n  \
             d: uint64 = arch.dma.read64(a)\n  arch.dma.write8(a, b)\n  arch.dma.write16(a, h)\n  \
             arch.dma.write32(a, w)\n  arch.dma.write64(a, d)\n  bytes: Bytes = arch.dma.copyIn(a, 4)\n  \
             arch.dma.copyOut(a, bytes)",
        ),
    ));
    cases.push(refused(
        "dma-size-is-one-value",
        in_os_main("size: uint64 in 0..1048575 = arch.dma.size()"),
        "2:40: error: cannot prove that the value fits in `uint64 in 0..1048575`: it is in 1048576..1048576; no value it can take fits: \
         change the value or the type (lsc doc integers)",
    ));
    cases.push(passes(
        "dma-accessors-in-irq",
        in_on_irq(
            "s = arch.dma.size()\n  b = arch.dma.read8(frame)\n  arch.dma.write8(frame, b)\n  \
             h = arch.dma.read16(frame)\n  arch.dma.write16(frame, h)\n  w = arch.dma.read32(frame)\n  \
             arch.dma.write32(frame, w)\n  d = arch.dma.read64(frame)\n  arch.dma.write64(frame, d.max(s))",
        ),
    ));
    let copy = "a copy makes or takes a `Bytes`; use the `arch.dma` accessors";
    for (call, place, name, reason) in [
        ("r = arch.dma.reserve(64)", "2:15", "arch.dma.reserve", "reserve device memory from task code"),
        ("b = arch.dma.copyIn(frame, 4)", "2:15", "arch.dma.copyIn", copy),
        ("arch.dma.copyOut(frame, \"ab\".bytes())", "2:11", "arch.dma.copyOut", copy),
    ] {
        cases.push(refused(
            format!("{name}-in-irq"),
            in_on_irq(call),
            format!("{place}: error: `{name}` is not allowed in `[irq]` code: {reason}"),
        ));
    }
    expect(&cases);
}

/// src/check/irq.rs, `arch_refusal` (section 2.5 item 4.8): the thirteen
/// operations that `[irq]` code may not call, as its `irq_subset_refusals`
/// and freestanding_image.rs's cases above name some of them.
#[test]
fn irq_code_refuses_the_thirteen_operations() {
    let tables = "change the tables from task code with `arch.mmu.switchTables`";
    let masked = "interrupts stay masked until the handler returns";
    let copy = "a copy makes or takes a `Bytes`; use the `arch.dma` accessors";
    let mut cases = Vec::new();
    for (call, place, name, reason) in [
        ("arch.irq.enable()", "2:11", "arch.irq.enable", masked),
        ("arch.irq.disable()", "2:11", "arch.irq.disable", masked),
        ("arch.mmu.switchTables(frame, frame)", "2:11", "arch.mmu.switchTables", ""),
        ("arch.sysreg.writeTtbr0El1(frame)", "2:14", "arch.sysreg.writeTtbr0El1", tables),
        ("arch.sysreg.writeTcrEl1(frame)", "2:14", "arch.sysreg.writeTcrEl1", tables),
        ("arch.sysreg.writeMairEl1(frame)", "2:14", "arch.sysreg.writeMairEl1", tables),
        ("arch.sysreg.writeSctlrEl1(frame)", "2:14", "arch.sysreg.writeSctlrEl1", tables),
        ("arch.psci.useSmc(false)", "2:12", "arch.psci.useSmc", "set up PSCI from task code"),
        ("v = arch.psci.version()", "2:16", "arch.psci.version", "set up PSCI from task code"),
        (
            "v = arch.smp.startCore(frame, 1, 0, 0)",
            "2:15",
            "arch.smp.startCore",
            "start cores from task code",
        ),
        ("v = arch.dma.reserve(frame)", "2:15", "arch.dma.reserve", "reserve device memory from task code"),
        ("v = arch.dma.copyIn(frame, 8)", "2:15", "arch.dma.copyIn", copy),
        ("arch.dma.copyOut(frame, Bytes(size: 8))", "2:11", "arch.dma.copyOut", copy),
    ] {
        let reason = if reason.is_empty() { String::new() } else { format!(": {reason}") };
        cases.push(refused(
            format!("{name}-refused-in-irq"),
            in_on_irq(call),
            format!("{place}: error: `{name}` is not allowed in `[irq]` code{reason}"),
        ));
    }
    // A refusal names the call by its receiver `arch.<group>`; one in a
    // struct method too.
    cases.push(refused(
        "irq-enable-in-irq-method",
        "struct Gic:\n  base: uint64\n\n  fn unmask[irq, arch](self):\n    arch.irq.enable()\n",
        "5:13: error: `arch.irq.enable` is not allowed in `[irq]` code: interrupts stay masked until the handler \
         returns",
    ));
    expect(&cases);
}

/// src/check/irq.rs, `irq_subset_accepts_integer_code`,
/// `irq_code_may_call_panic_regs_and_read_the_vector_table` and the
/// operations `arch_refusal_follows_the_resolved_operation` allows: every
/// other `arch` operation, in an `[irq]` function and in one it calls.
#[test]
fn irq_code_may_call_every_other_operation() {
    let integer_code = "struct Pair:\n  a: uint64\n  b: uint64\n\nfn low[irq](v: uint64) -> uint64: v.bitAnd(0xff)\n\n\
        fn spin[irq, arch](n: uint64) -> uint64:\n  let i: uint64 = 0\n  let p = Pair(a: 1, b: 2)\n  while i < n:\n    \
        now i = i.add(1, saturate)\n  arch.sysreg.writeIccEoir1El1(low(i))\n  x: int | null = null\n  if x == null:\n    \
        return p.a.max(i).to(uint32, saturate).to(uint64, wrap)\n  p.b\n\npub fn onIrq[irq, arch](frame: uint64):\n  \
        spin(arch.sysreg.readIccIar1El1().bitAnd(0xff_ffff))\n";
    let methods_and_handlers = "struct Uart:\n  base: uint64\n\n  fn ready[irq, arch](self) -> bool:\n    \
        arch.mmio.read32(self.base.add(0x18, saturate)).bitAnd(32) == 0\n\n\
        fn exceptionClass[irq](esr: uint64) -> uint64: esr.shiftRight(26).bitAnd(0x3f)\n\n\
        pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  \
        u = Uart(base: 0x0900_0000)\n  if exceptionClass(esr) == 0x25 and u.ready():\n    \
        arch.mmio.write32(u.base, 33)\n\n\
        pub fn onSError[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  c = exceptionClass(esr)\n";
    let panic_and_table = "pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  \
        if far == arch.vectors.table():\n    arch.panicRegs(\"exception ESR={} ELR={} FAR={}\", esr, elr, far)\n";
    let everything = "fn readAll[irq, arch](frame: uint64) -> uint64:\n  \
        let t = arch.sysreg.readVbarEl1().max(arch.sysreg.readTtbr0El1()).max(arch.sysreg.readTcrEl1())\n  \
        now t = t.max(arch.sysreg.readMairEl1()).max(arch.sysreg.readSctlrEl1()).max(arch.sysreg.readCntfrqEl0())\n  \
        now t = t.max(arch.sysreg.readCntvCtlEl0()).max(arch.sysreg.readCntvTvalEl0())\n  \
        now t = t.max(arch.sysreg.readIccSreEl1()).max(arch.sysreg.readIccPmrEl1())\n  \
        now t = t.max(arch.sysreg.readIccIgrpen1El1()).max(arch.sysreg.readIccCtlrEl1())\n  \
        now t = t.max(arch.sysreg.readMpidrEl1()).max(arch.sysreg.readCntvctEl0())\n  \
        now t = t.max(arch.mmu.tables()).max(arch.mmu.tablesSize()).max(arch.image.start()).max(arch.image.end())\n  \
        now t = t.max(arch.vectors.table()).max(arch.preempt.count()).max(arch.cpu.index())\n  \
        now t = t.max(arch.mmio.read64(frame)).max(arch.dma.size()).max(arch.dma.read64(frame))\n  \
        t\n\n\
        pub fn onIrq[irq, arch](frame: uint64):\n  \
        arch.sysreg.writeVbarEl1(frame)\n  arch.sysreg.writeCntvCtlEl0(1)\n  arch.sysreg.writeCntvTvalEl0(frame)\n  \
        arch.sysreg.writeIccSreEl1(1)\n  arch.sysreg.writeIccPmrEl1(0xff)\n  arch.sysreg.writeIccIgrpen1El1(1)\n  \
        arch.sysreg.writeIccCtlrEl1(0)\n  arch.sysreg.writeIccEoir1El1(readAll(frame))\n  \
        arch.mmio.write32(frame, arch.mmio.read32(frame))\n  arch.mmio.write64(frame, 1)\n  \
        arch.dma.write32(frame, arch.dma.read32(frame))\n  arch.preempt.request()\n  \
        if arch.smp.coreOnline(1):\n    arch.panicRegs(\"core {} online\", arch.cpu.index())\n";
    expect(&[
        passes("irq-integer-code", integer_code),
        passes("irq-methods-and-handlers", methods_and_handlers),
        passes("irq-panic-and-table", panic_and_table),
        passes("irq-every-other-operation", everything),
    ]);
}

/// What each operation gives and takes, past freestanding_image.rs's
/// cases: a result's type and range (`arch.mmu.tablesSize()` is
/// `OS_TABLES_BYTES`, `startCore` PSCI's 32-bit status), `now` before an
/// operation, which changes no receiver, and `<=` before one, which waits
/// for nothing (src/check/arch.rs; src/check/capabilities.rs,
/// `check_wait`).
#[test]
fn each_operation_gives_its_type_and_range() {
    let all = "a: uint64 = 0x0900_0000\n  \
        v: uint64 = arch.sysreg.readVbarEl1()\n  arch.sysreg.writeVbarEl1(v)\n  \
        arch.sysreg.writeTtbr0El1(arch.sysreg.readTtbr0El1())\n  arch.sysreg.writeTcrEl1(arch.sysreg.readTcrEl1())\n  \
        arch.sysreg.writeMairEl1(arch.sysreg.readMairEl1())\n  arch.sysreg.writeSctlrEl1(arch.sysreg.readSctlrEl1())\n  \
        arch.irq.disable()\n  arch.irq.enable()\n  \
        w: uint32 = arch.mmio.read32(a)\n  arch.mmio.write32(a, w)\n  d: uint64 = arch.mmio.read64(a)\n  \
        arch.mmio.write64(a, d)\n  \
        tables: uint64 = arch.mmu.tables()\n  size: uint64 in 36864..36864 = arch.mmu.tablesSize()\n  \
        arch.mmu.switchTables(tables, size)\n  \
        start: uint64 = arch.image.start()\n  end: uint64 = arch.image.end()\n  \
        arch.psci.useSmc(start > end)\n  version: uint64 = arch.psci.version()\n  \
        status: int in -2147483648..2147483647 = arch.smp.startCore(1, 1, start, end)\n  \
        online: bool = arch.smp.coreOnline(1)\n  \
        count: uint64 = arch.preempt.count()";
    expect(&[
        passes("every-operation-types", in_os_main(all)),
        refused(
            "tables-size-is-one-value",
            in_os_main("size: uint64 in 0..36863 = arch.mmu.tablesSize()"),
            "2:38: error: cannot prove that the value fits in `uint64 in 0..36863`: it is in 36864..36864; no value it can take fits: \
             change the value or the type (lsc doc integers)",
        ),
        refused(
            "start-core-is-a-status",
            in_os_main("s: int in -32768..32767 = arch.smp.startCore(1, 1, 0, 0)"),
            "2:37: error: cannot prove that the value fits in `int in -32768..32767`: it is in \
             -2147483648..2147483647; bind it to a local name and check it first, as in \
             `if v >= -32768 and v <= 32767:` (lsc doc integers)\n  help: bind the value to a local name and check it first: `v = ...`, then \
             `if v >= -32768 and v <= 32767:`; inside it, `v` fits `int in -32768..32767`",
        ),
        refused(
            "use-smc-takes-a-bool",
            in_os_main("arch.psci.useSmc(1)"),
            "2:20: error: expected `bool`, found `int`",
        ),
        refused(
            "now-before-an-operation",
            in_os_main("now arch.sysreg.writeVbarEl1(0)"),
            "2:18: error: this method does not change its receiver; remove `now`",
        ),
        refused(
            "wait-for-an-operation",
            in_os_main("i <= arch.cpu.index()"),
            "2:16: error: nothing to wait for: `arch.cpu.index` does not do I/O\n  help: `<=` and `await` wait for a \
             call that does I/O, and `arch.cpu.index` does none: write `x = arch.cpu.index()` in place of `x <= \
             arch.cpu.index()`, or `arch.cpu.index()` alone in place of `<= arch.cpu.index()` or `await \
             arch.cpu.index()`\n  help: `lsc fix <file>` makes this edit",
        ),
    ]);
}
