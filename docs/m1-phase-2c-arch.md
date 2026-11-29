# M1 phase 2c: interrupts, preemption and the `arch` capability for `--target aarch64-none`

Task 2130. Design only; written offline on Oct 8 2026, against
LightScript's `main` at c42cea1 (phase 2b steps 1 to 5 merged) and
the OS project's repository `main` (`specs/m2-boot.md`,
`specs/image-format.md`). Nothing here was built or run under QEMU. Claims
marked "checked with Apple clang 21" come from `clang -S` or `clang -c` of a
few lines of hand-written IR or assembly, with `--target=aarch64-none-elf
-O2 -mgeneral-regs-only -mstrict-align`, the code-generation flags of
program.o (`src/lib.rs` lines 221–234). Claims marked **Unverified** come
from reading. Line numbers are at c42cea1. Main moved on to a1d3147 (2b
steps 6 and 7), which shifts some of them, such as
`src/check/freestanding.rs` by one line; each step re-checks the citations
in the files it touches.

> Note, Oct 13 2026: `src/runtime-freestanding.c`, cited here by line at
> c42cea1, is gone. Its code is `runtime/freestanding.lsc`, and the data
> that the boot stub shares (`lscbare_cpu0`, `lscbare_cpus`,
> `lscbare_smp_started`) is the stub's. Read a cited line with
> `git show c42cea1:src/runtime-freestanding.c`.
>
> Note, Oct 13 2026: `src/runtime-tasks.c`, the task switch
> `src/runtime-context-none-aarch64.S` and the generated
> `src/runtime-tasks-none-aarch64.ll`, cited here by line at c42cea1, are
> gone too (plan item 5.8.1). Their code is `runtime/tasks.lsc`'s
> functions under `@target("none-arm64")`: `scheduler_lock` is
> `schedulerLock`, `lscbare_start_core` is `startCore`, and the switch is
> the bare-metal `contextSwap`, an `asm arm64` block. Read a cited line
> with `git show c42cea1:src/runtime-tasks.c`.

## Takeaways

1. 2c delivers the five interfaces that the OS's `specs/m2-boot.md`
   section 4 asks of task 2130, in the shapes that the project lead accepted.
   Five PRs, about 2,000 lines with tests.
2. Two new capabilities:
   1. `arch`: the machine. Registers, MMIO, the table switch, the image
      bounds, the preemption flag and `arch.panicRegs`. `osMain` may hold
      it: `pub fn osMain[log, task, arch](deviceTree: int) -> int`.
   2. `irq`: the interrupt context. Only the three handlers receive it from
      the runtime, and from M3 Stage A `osCore`, a started core's per-core
      step (section 2.10). An `[irq]` function calls only `[irq]`
      functions, and a call to one needs `irq`, so `[irq]` code is a closed
      set that the checker checks function by function.
   3. Native and node builds refuse both, with a message that names the
      target. `lsc check` accepts both.
   4. Both are compile-time checks inside one image, not a runtime
      isolation boundary: all code runs at EL1 in one address space. Later
      untrusted code needs EL0 and page-table permissions.
3. `[irq]` code allocates nothing, holds no `log` and no `task`, has no
   safe point and no segmented-stack check, does not recurse, and compares
   only scalars. Its functions skip the segmented-stack transform and run on
   the 16 KiB exception stack; a four-instruction prologue panics before
   that stack overflows. A build-time check on the final IR fails the
   build if anything reachable from a handler leaves `[irq]` code.
4. The vector table and entry code are hand-written assembly in
   `src/runtime-boot-aarch64.S`, beside the stub's own table. The OS installs
   the new table with `arch.sysreg.writeVbarEl1(arch.vectors.table())`.
   1. The live group is "Current EL with SP_EL0". Entry saves x0–x30,
      `SP_EL0`, `ELR_EL1` and `SPSR_EL1` in a 272-byte frame on `SP_EL1`,
      calls the handler, restores the frame and runs `eret`.
   2. Every other entry, and a live entry with no handler, prints
      `bare-metal: panic vector <n> ESR=… ELR=… FAR=…` and exits 101. An
      IRQ or FIQ slot prints `ELR=…` only (section 2.1 item 5.2).
5. A preemption request from a handler is honoured at the task's next safe
   point, as the 2b design says. `eret` always returns to the interrupted
   task.
6. Register accessors and MMIO are inline assembly in the IR, one function
   per register. MMIO cannot be a plain or `volatile` load: Apple clang 21
   paired plain loads into `ldp` and turned a `volatile` store in a loop
   into the post-index form `str w9, [x0], #4`. Both forms give
   `ESR_EL2.ISV` = 0 under KVM and HVF.
7. `lscbare_os_tables` is a 36 KiB, 4 KiB-aligned `.bss` global that the
   compiler emits from one constant. The stub's existing `.bss` clear zeroes
   it.
8. The OS can write its page tables only through `arch.mmio.write64`:
   LightScript has no other raw store (M4 adds the 8- and 16-bit forms, Ask
   4 item 8, and `arch.barrier`, Ask 4b). So ask 4 (MMIO) lands in step 1 with
   ask 3, not after it. Asks 2, 3, 4 and 5 are all in after step 4; ask 1
   comes in step 5 with the timer test.
9. The 2b scheduler needs one change for 2c, decided and built in step 5:
   one line clears the preempt word at each dispatch (Open question 2).
10. M4 ask 2 adds `arch.dma` for the virtio drivers
    ("Ask 6: device memory (M4 ask 2)"):
    1. `lscbare_os_dma`, a 1 MiB, 4 KiB-aligned `.bss` pool, emitted as
       `lscbare_os_tables` is;
    2. `reserve`, which hands out runs rounded up to 4 KiB, in order, under
       the runtime's spin lock;
    3. eight accessors, each one check and then one access in MMIO's form;
    4. `copyIn` and `copyOut`, checked against one run and copied by the
       runtime.
    5. The stub also moves the device tree to the first page past the
       image, and the heap now starts past the copy.

## Sources

1. The OS's `specs/m2-boot.md`: section 4 (the five asks),
   2.2 (vectors), 2.3 (page tables; item 6 is the table switch), 2.4
   (interrupts and the timer), 3 (order), 6 (open questions).
2. The OS's `specs/image-format.md`: section 5 (the boot
   interface), section 6 (the panic and exit lines).
3. `docs/m1-phase-2b-scheduler.md`: the per-core block, the stacks per
   exception level, `scheduler_lock`, the idle loop, the safe points, and
   every "2c" note.
4. Code at c42cea1: `src/runtime-boot-aarch64.S`, `src/runtime-freestanding.c`,
   `src/runtime-tasks.c`, `src/runtime-context-none-aarch64.S`,
   `src/codegen/safe_points.rs`, `src/codegen/stacks.rs`, `src/codegen.rs`,
   `src/check/freestanding.rs`, `src/check/capabilities.rs`,
   `src/check/gpu.rs`, `src/check/camera.rs`, `src/aarch64-none.ld`,
   `src/lib.rs`, `tests/freestanding_image.rs`.

## The `arch` and `irq` capabilities

1. Names. `src/check/capabilities.rs` `validate` (lines 76–106) accepts
   `arch` and `irq`. Neither has narrowings in 2c (Open question 3).
2. Both are static capabilities, as `log` and `task` are.
   `runtime_capability` (`src/codegen.rs` lines 53–55) stays false for
   them, so no hidden parameter carries them, and `require_capabilities`
   (`src/check/capabilities.rs` lines 262–301) records no pass for them.
3. `arch`:
   1. Any function may hold it. The ordinary rules apply: a call without
      brackets passes it from the caller's list, and a caller that does not
      hold it gets
      ``` `setupGic` needs `arch`; `osMain` does not hold it ```.
      The explicit form `f[arch](x)` is refused today for a static
      capability; 2c does not add it.
   2. `osMain` may hold it. `allowed_capability`
      (`src/check/freestanding.rs` lines 69–71) accepts `arch` beside `log`
      and `task`. The form is `pub fn osMain[log, task, arch](deviceTree:
      int) -> int`, with any subset of the three, in any order.
   3. The shape message (line 97) becomes: ``` `osMain` must read `pub fn
      osMain(deviceTree: int) -> int`, with no type parameters and no
      capability but `log`, `task` and `arch` ```.
   4. None of its operations waits, so none takes `<=` (`check_wait` with
      `waits` = false).
4. `irq`:
   1. Only the runtime grants it: the entry code calls the three handlers,
      which declare it, and from M3 Stage A a started core's entry calls
      `osCore` (section 2.10). `osMain` cannot hold it (item 3.2).
   2. A function that declares `irq` is an `[irq]` function. Its other
      capability may be `arch`, and nothing else.
   3. A call to an `[irq]` function needs `irq`, by the existing coverage
      rule (`covers`, line 117). Only `[irq]` functions hold `irq`. So
      ordinary code never calls `[irq]` code, which has no stack check
      (Ask 2, section 2.6). The message is the existing one:
      ``` `rearm` needs `irq`; `osMain` does not hold it ```.
   4. `arch.preempt.request()` needs both `arch` and `irq` (Ask 1).
5. Every other target refuses both, by the rule that `camera` follows
   (`src/check/camera.rs` lines 217–231):
   1. Native: a new `check::arch::refuse_hosted(program, "native")`, called
      from `check::refuse_build` (`src/check.rs` lines 44–47). It finds the
      first function whose list holds `arch` or `irq`, among
      `program.functions` and every service method
      (`program.services[*].methods`): service methods live
      outside `program.functions`.
   2. Node: the same function with `"node"`, called beside
      `refuse_camera_node` in `src/jsgen.rs` (lines 417–434).
   3. Messages:
      1. ``` the `arch` capability needs `--target aarch64-none`: the native
         target has no bare-metal registers ```;
      2. ``` `[irq]` needs `--target aarch64-none`: the native target takes
         no interrupts ```;
      3. the same two with "the node target".
   4. A call to an `arch` operation needs `arch` in the caller's list, so
      checking the lists is enough.
   5. `lsc check` runs no target refusal, so it accepts both, as it accepts
      `camera` off macOS. The `[irq]` subset (Ask 2, section 2.5) runs in the
      general checker, so `lsc check` reports its errors.
6. Dispatch. `resolve_method_call` (`src/check.rs` lines 3295–3315) gains
   two cases, both only when `arch` is not a local name:
   1. a receiver that is the name `arch`: `arch.panicRegs(...)`;
   2. a receiver that is a field of the name `arch`, such as `arch.sysreg`:
      `arch.<group>.<op>(...)`.
   3. Both go to a new `Checker::arch_operation` in `src/check/arch.rs`,
      which records `Method::Capability(Operation::Arch(op))`. Codegen
      handles it in `capability_operation`
      (`src/codegen/capabilities.rs` line 68), through a new
      `src/codegen/arch.rs`. jsgen gets an `unreachable!` arm: it refuses
      the program before codegen.

## Ask 1: the preemption flag

1. `arch.preempt.request()`:
   1. Lowers to `call void @lscbare_preempt_request()`
      (`src/runtime-freestanding.c` lines 92–96, added in 2b step 5). No
      change to the C.
   2. It needs `arch` and `irq`, so only `[irq]` code calls it. The
      reason: the C adds to `preempt_count` with a plain `+= 1`. If a task
      and the IRQ handler could both call it, an IRQ between the task's
      load and store would lose a count. With only handlers calling it, and
      IRQs masked in a handler, the plain add is correct on one core, as
      the 2b doc says. M3 makes it an atomic add.
   3. A task that wants to give up the core does not need it: it reaches a
      safe point at its next loop head or call.
2. `arch.preempt.count() -> uint64`:
   1. Lowers to `call i64 @lscbare_preempt_count()` (lines 100–102).
   2. Allowed anywhere that holds `arch`, `[irq]` code included.
   3. A call, not an inline load: LLVM cannot hoist a call to an unknown
      function out of a loop, so `while arch.preempt.count() < 100` reloads
      it on every iteration. program.o and platform.o are compiled
      separately, with no LTO (`src/lib.rs` lines 217–266).
   4. A task reads the count while a handler can write it. The read is one
      aligned 64-bit `ldr`, which is single-copy atomic.
3. The safe point reads and clears the word (2b, `lscbare_safe_point`,
   `src/runtime-tasks.c` lines 602–611). No change.
4. M3: a request to another core is a release store into that core's block
   plus an IPI, as the 2b doc says. 2c adds nothing for it.

## Ask 2: the vector table, the entry code and `[irq]`

### 2.1 The table

1. A new table, `lscbare_vectors`, in `src/runtime-boot-aarch64.S` after the
   stub's `vectors` (lines 747–754): `.balign 2048`, 16 slots of 128 bytes,
   `.global`.
2. The stub keeps its own table as the boot table: VBAR_EL1 points at
   `vectors` until the OS writes it. A program that never installs
   `lscbare_vectors` behaves as in 2b, byte for byte.
3. `arch.vectors.table() -> uint64` returns its address. This is the one
   function that ask 2's accepted shape does not name. The OS needs it
   because the table is runtime assembly. The OS installs it with
   `arch.sysreg.writeVbarEl1(arch.vectors.table())`, which ends in `isb`
   (Ask 3).
4. The slots:
   1. "Current EL with SP_EL0", the live group (tasks, the worker loop and
      the stub all run with `SPSel` = 0):
      1. `+ 0x000` synchronous: `b el1t_sync`;
      2. `+ 0x080` IRQ: `b el1t_irq`;
      3. `+ 0x100` FIQ: panics as vector 2;
      4. `+ 0x180` SError: `b el1t_serror`.
   2. "Current EL with SP_ELx" (`+ 0x200` to `+ 0x380`, vectors 4 to 7),
      "Lower EL, AArch64" (`+ 0x400` to `+ 0x580`, 8 to 11) and "Lower EL,
      AArch32" (`+ 0x600` to `+ 0x780`, 12 to 15): each slot is
      `mov x0, #<n>` and `b lscbare_vector_panic`.
   3. An exception taken while a handler runs comes from `SPSel` = 1, so it
      enters the SP_ELx group and panics. Nothing runs at EL0 in M2, so
      the lower-EL groups never fire.
5. `lscbare_vector_panic(x0 = n)`, new, in the same file:
   1. `msr daifset, #0xf`, then `sp` = `__exception_stack_top`, as
      `exception_panic` does (lines 582–585). The CPU is at `SPSel` = 1,
      so this resets `SP_EL1`. M3 (block v2): `sp` = this
      core's `exception_stack_top`, `[TPIDR_EL1 + 48]`, and
      `__exception_stack_top` only while `TPIDR_EL1` is 0 (section 2.9
      item 5).
   2. It prints `bare-metal: panic vector <n> ESR=0x<16 hex> ELR=0x<16 hex>
      FAR=0x<16 hex>`, through `uart_puts`, `uart_putdec` and
      `uart_puthex`, then branches to the exit tail of `panic`
      (lines 566–573, under a new label): `bare-metal: exit 101` and
      `SYSTEM_OFF`. An IRQ or FIQ slot (n mod 4 is 1 or 2) prints
      `bare-metal: panic vector <n> ELR=0x<16 hex>` only: an interrupt
      writes neither `ESR_EL1` nor `FAR_EL1`, so both would show an older
      exception's values (the code reviewer and the reviewer;
      decided Oct 9, built in step 5).
   3. `<n>` is decimal, 0 to 15: the slot number, as m2-boot section 2.2
      item 5 asks.

### 2.2 Entry and the frame

1. On an exception to EL1, the CPU sets `PSTATE.{D,A,I,F}` and selects
   `SP_EL1`. So entry runs on the 16 KiB exception stack of 2b step 1
   (`__exception_stack_bottom` to `__exception_stack_top`, lines 780–783),
   never on a task segment or on the boot stack.
2. The frame, 272 bytes, 16-byte aligned, at the new `sp`:

   | Offset | Content |
   |---|---|
   | 0, 8, …, 240 | x0 to x30: x*n* at 8 × *n* |
   | 248 | `SP_EL0` |
   | 256 | `ELR_EL1` |
   | 264 | `SPSR_EL1` |

3. No FP or SIMD state:
   1. program.o and platform.o build with `-mgeneral-regs-only`
      (`src/lib.rs` lines 227 and 259), and so does
      `runtime-tasks-none-aarch64.ll` (`tools/generate-runtime.lsc`
      line 279).
   2. The stub never sets `CPACR_EL1.FPEN`. An FP or SIMD instruction
      traps to the synchronous vector and panics; it never runs on
      unsaved state.
   3. The phase that lifts floating point grows this frame, the context
      frame and the 2b swap in one change (2b ruling 5).
4. The save, as an assembler macro `SAVE_FRAME`, 21 instructions:

   ```
   sub   sp, sp, #272
   stp   x0, x1, [sp, #0]
   stp   x2, x3, [sp, #16]
   ...                          // one stp per pair, through
   stp   x28, x29, [sp, #224]
   mrs   x0, sp_el0
   stp   x30, x0, [sp, #240]
   mrs   x0, elr_el1
   mrs   x1, spsr_el1
   stp   x0, x1, [sp, #256]
   ```

5. The three live paths:

   ```
   el1t_irq:
           SAVE_FRAME
           mov   x0, sp                 // frame
           bl    lscbare_on_irq
           b     lscbare_exception_return
   el1t_sync:
           SAVE_FRAME
           mov   x0, sp                 // frame
           mrs   x1, esr_el1
           mrs   x2, elr_el1
           mrs   x3, far_el1
           bl    lscbare_on_sync
           b     lscbare_exception_return
   el1t_serror:                         // the same, with lscbare_on_serror
   ```

6. The return, `lscbare_exception_return`:

   ```
   ldp   x0, x1, [sp, #256]
   msr   elr_el1, x0
   msr   spsr_el1, x1
   ldp   x30, x0, [sp, #240]
   msr   sp_el0, x0
   ldp   x0, x1, [sp, #0]
   ...                          // one ldp per pair, through
   ldp   x28, x29, [sp, #224]
   add   sp, sp, #272
   eret
   ```

   1. x0 and x1 are scratch until their own `ldp`, which comes after the
      three system registers.
   2. Writing `SP_EL0` back is a no-op in 2c: no handler switches tasks.
      It keeps the frame the one record of the interrupted state.
   3. `eret` restores `PSTATE` from `SPSR_EL1`, so the interrupted code
      gets back its own `DAIF`.
7. A sketch of the table, `SAVE_FRAME`, the return and the weak defaults
   assembles with Apple clang 21 (`--target=aarch64-none-elf -c`).
8. The handler gets x0 = the frame's address. 2c gives no accessor for the
   frame's words: M2's handlers read only `esr`, `elr` and `far`, which
   arrive as arguments. `arch.mmio.read64(frame + 8 * n)` works, since the
   exception stack is Normal memory, but it is not a promised interface.

### 2.3 Calling the program's handlers

1. The shapes, checked in `src/check/freestanding.rs` when a function with
   one of these names exists:
   1. `pub fn onIrq[irq](frame: uint64)`;
   2. `pub fn onSync[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64)`;
   3. `pub fn onSError[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64)`.
   4. Each may hold `arch` beside `irq`; the OS's `onIrq` needs it to
      read `ICC_IAR1_EL1`. Each returns nothing.
   5. The message names the shape: ``` `onIrq` must read `pub fn
      onIrq[irq](frame: uint64)`, and may also hold `arch` ```.
   6. M3 Stage A, step A6 adds a fourth, `osCore`, which a started core's
      entry calls, not the exception entry, and which must hold `arch`
      (section 2.10).
2. Codegen emits one external thunk per defined handler, with the C ABI,
   and roots `compact::module` at each (`src/codegen.rs` line 797, beside
   `@lsc.entry`):

   ```llvm
   define void @lscbare_on_irq(i64 %frame) {
   entry:
     call void @<onIrq's symbol>(i64 %frame)
     ret void
   }
   ```

   `lscbare_on_sync` and `lscbare_on_serror` take four `i64`s.
3. A missing handler: `src/runtime-boot-aarch64.S` defines weak defaults,
   `.weak lscbare_on_irq` and the other two, each `mov x0, #<n>` and
   `b lscbare_vector_panic`, with n = 1, 0 and 3, the live slot numbers.
   The program's thunk, a strong definition in program.o, replaces the
   weak one at link time. So an IRQ with no `onIrq` prints
   `bare-metal: panic vector 1 ELR=…` and exits 101.
4. Return:
   1. `onIrq` returns, and `eret` resumes the interrupted code.
   2. A return from `onSync` resumes at the saved `ELR_EL1`, so the
      faulting instruction runs again. That is the right behaviour for a
      handler that repairs the fault, such as a later page-fault handler.
      M2's `onSync` never returns: it ends in `arch.panicRegs`.
   3. A return from `onSError` is not allowed: an SError is an
      asynchronous abort, and resuming after it runs on corrupt state.
      `el1t_serror` calls `lscbare_vector_panic` with vector 3 if the
      handler returns.
5. Preemption. `eret` always returns to the interrupted task. A request
   that the handler set is honoured at that task's next safe point, as the
   2b design says. Why not switch tasks at `eret`:
   1. A task can be anywhere in runtime code, which has no safe points by
      design (2b, "Safe points and the preempt word", item 1.3), for
      example inside the allocator's spinlock. On one core, a switch there
      makes the next task that takes the lock spin forever: the spin loop is
      runtime code with no safe point, so the holder never runs again.
   2. A switch at `eret` would also need a second resume path in the
      scheduler, from a 272-byte exception frame, beside
      `lsc_context_swap`.
   3. The cost is latency: the switch waits for the next loop head or call
      in program code. A long `print` or a large list copy delays it.

### 2.4 The exit and panic paths

1. `panic` (line 557) starts with `msr daifset, #0xf`. A tick then cannot
   run a handler between the lines of a panic.
2. After `bl lsc.entry` returns (line 505), the stub runs
   `msr daifset, #0xf` before it prints the exit line. The timer may still
   be armed when `osMain` returns.
3. M3 Stage A, step A7: one core ends the run. Once a core is
   started, two cores can reach `panic`, `exception_panic`,
   `lscbare_vector_panic` or the exit line of item 2 at once. Each would
   print its lines, their bytes interleaved on the UART, and power off.
   1. `panic_owner`, a leaf in the stub, is the first step of those four
      paths, before any output. If `panic_owner_word` (`.bss`) is 0, it
      stores the core's `MPIDR_EL1` there with `ldaxr`/`stxr` and returns.
      `MPIDR_EL1` is never 0 (bit 31 is RES1), and each core's affinity
      differs. It also returns when the word holds the core's own value:
      `exception_panic` ends in `panic`, and a fault inside a panic's
      output panics again and prints as before.
   2. Any other core prints nothing. It masks `DAIF` and parks for good in
      a `wfi` loop, not `wfe` (plan R8), and the owner's `poweroff` ends
      the run. So the exit's `SYSTEM_OFF` still runs exactly once, on the
      owner. A pending interrupt still ends a `wfi`, so the loop may spin
      until then.
   3. Every C route reaches `panic` before it prints: `lscbare_panic`, and
      through it `lscbare_panic_regs` (which only fills its own buffer
      first), `kill`, the stack arena's refusal, the deadlock and
      `startCore`'s refusals. So does each `[irq]` bound check.
   4. Exclusives need the MMU on: with `SCTLR_EL1.M` = 0, data accesses are
      Device-nGnRnE, where an exclusive pair need not work. With M = 0,
      `panic_owner` returns at once, and the caller goes on alone, since no
      other core can run then:
      1. `startCore` runs from `osMain`, after `mmu_setup` turned the boot
         core's MMU on, and since step A6 `lscbare_check_mmu` refuses a
         start with M = 0 (section 2.9 item 4);
      2. the boot core's later M = 0 span, in `lscbare_switch_tables`,
         makes no data access with `DAIF` masked, and is refused once a
         core is started (Ask 3, item 5.10);
      3. a started core keeps `VBAR_EL1` at `park_vectors`, which reaches
         no panic path, until its MMU is on (section 2.9 item 2.1).
      4. A program that clears M itself with `writeSctlrEl1` after a start
         is outside this.
   5. It uses x9 to x12 and no stack. x0 (the reason, or the vector
      number) and x21 (the exit code) survive it, and
      `lscbare_vector_panic` calls it before it resets sp.
   6. Test: `panic_owner_lets_one_of_two_cores_end_the_run`, at `-smp 2`,
      18 QEMU runs, entered at EL1 and at EL2 in turn, under QMP and
      `-no-shutdown`. Core 1 spins in osCore on a go word that the boot
      core stores, then faults (vector 0). Right after the store, the boot
      core calls `arch.panicRegs`, faults under the stub's own vectors
      (`exception_panic`), or returns 0 (the exit line). The console must
      be one core's ending, and in at least one run of the first two cases
      the other core is at `panic_owner`'s `wfi` when the machine stops.
      On a build host, over seven runs of the test (two by the author, five in
      review), the other core was parked there in every run of the first
      two cases, and in 1 to 6 of 6 of the third, where core 1's panic
      usually powers off while the boot core is still on its way out of
      `osMain`. So the third case's count is printed, not asserted: an
      assertion would fail by chance. Mutations, tried once each on a build host:
      1. `panic_owner` returning at once: the first run's console read
         `ttrelrellis-os:lis-os: panic  panic boot core panicsvector` and so
         on. Booted by hand at `-smp 2`, the `fault` and `exit` images
         interleaved in 11 of 12 runs.
      2. Without the branch for the core's own value, the `fault` case's
         boot core parked itself in `panic` after its exception line, and
         the machine never powered off.

### 2.5 The `[irq]` subset in the checker

1. A new pass, `src/check/irq.rs`, `irq::check(program, &typed)`, runs after
   the type check, right after `gpu::check` (`src/check.rs` line 630). It
   follows `src/check/gpu.rs`, the `gpu fn` subset.
2. The set it checks is every function whose list holds `irq`. It needs no
   call-graph search, because three rules close the set:
   1. an `[irq]` function calls only `[irq]` functions (item 4.6 below);
   2. a call to an `[irq]` function needs `irq`, and only `[irq]` functions
      hold it ("The `arch` and `irq` capabilities", item 4.3);
   3. LightScript has no function values: a bare function name gets
      ``unknown name `onIrq` `` (`src/check.rs` line 2589), so no indirect
      call reaches an `[irq]` function.
   4. So the program code that `onIrq` can reach is exactly the `[irq]`
      functions it calls, transitively, and each is checked on its own.
   5. Compiler helpers are not program functions, and these three rules do
      not reach them. A structural `==` calls `@"lsc.eq.<T>"`
      (`src/codegen/equality.rs` lines 180–199), and a managed value's
      drop calls `lsc.drop.<T>`; both live in `Module::body`, so each gets
      a checked entry with a safe point and `lsc_stack_fits`. Items 4.1
      and 4.9 refuse every construct that lowers to one, and section 2.6
      item 6 checks the final IR, so a later lowering that adds a helper
      fails the build, not the handler.
   6. A service method cannot hold `irq`: it runs in its service's task,
      never on the exception stack. The pass walks `service.methods` as
      well as `program.functions` (services joined the subset), and
      refuses ``` a service method cannot hold `irq`: it runs in its
      service's task ```.
3. Per `[irq]` function, its signature:
   1. capabilities: only `irq` and `arch`. `log` gets its own message
      (item 5.1);
   2. no type parameters;
   3. no parameter or result type that allocates.
4. Per `[irq]` function, its body. The pass walks it with
   `crate::naming::visit_block`, as `Kernel::body` does, and refuses:
   1. any expression whose type is managed: codegen's
      `ownership::managed`, the predicate that decides where
      `lsc.retain`, `lsc.release` and `lsc.drop.<T>` calls go. It walks
      enum variants, so an enum with a `String` variant counts. `gpu.rs`'s
      `allocates` (lines 239–254) is not enough: it reads only
      `env.fields`, which is empty for an enum, and returns false on a
      recursive ADT. Both take the same
      `types::Env`. `managed` is `pub(super)` in
      `src/codegen/ownership.rs` (line 6 at a1d3147); step 3 makes it
      `pub(crate)`, so the checker and codegen share one predicate;
   2. a string literal, except as the first argument of `arch.panicRegs`;
   3. `task`, `<=`, `await`, `.then`, `tasks:` blocks and channels;
   4. closures and closure calls (`ExprKind::Closure`, `ExprKind::Invoke`);
   5. `for`, `yield`, and any `Seq` or `Iterator` value. LightScript's `for`
      runs over a list, a string or a generator, and each of those either
      allocates or resumes a generator through a checked entry. `[irq]`
      code uses `while`;
   6. a call (`ExprKind::Call`, or `Method::Function` and
      `Method::MutFunction` for a struct method) of a program function that
      does not hold `irq`. Integer type conversions and constructors of
      non-allocating structs are allowed, as in `Kernel::expression`
      (`gpu.rs` lines 537–544);
   7. a method other than the integer methods (`Method::Arith`, `Bit`,
      `IntMinMax`, `IntAbs`, `To`, `NumericConvert`), `[irq]` struct
      methods, and `arch` operations;
   8. seven `arch` operations: `arch.irq.enable()`, `arch.irq.disable()`,
      `arch.mmu.switchTables(...)`, and the four writes that change the
      live translation regime outside `switchTables`'s break-before-make:
      `writeTtbr0El1`, `writeTcrEl1`, `writeMairEl1` and `writeSctlrEl1`.
      M3 adds two: `arch.psci.useSmc(...)` and `arch.psci.version()` (Ask
      3, item 7). M3 Stage A, step A5 adds `arch.smp.startCore(...)` (Ask 3,
      item 8), so ten in all; `arch.smp.coreOnline(...)` stays allowed.
      M4 ask 2 adds three: `arch.dma.reserve`, `copyIn` and `copyOut` (Ask
      6, items 2.5 and 4.3), so thirteen; `arch.dma.size` and the eight
      `arch.dma` accessors stay allowed;
   9. `==`, `!=`, and a `match` arm's compare, when the operands take the
      structural walk (`check::equality::walks`, `src/check/equality.rs`
      lines 22–36): any struct, enum (even without payloads), union, or a
      tuple that holds one, and any type with a hand-written `equals`
      (`equality.rs` line 279). Integers and `bool` compare inline and
      stay allowed. Compare an enum's integer tag through a method on it,
      or keep handler state in integers.
5. Messages, exact:
   1. ``` an `[irq]` function cannot hold `log`: print allocates and writes
      the console; report a fatal error with `arch.panicRegs` ```;
   2. ``` an `[irq]` function holds only `irq` and `arch`: remove `task` ```
      (with the first other capability named);
   3. ``` an `[irq]` function cannot take type parameters ```;
   4. ``` a `String` value allocates; `[irq]` code cannot allocate: an
      interrupt can arrive while a task holds the allocator's lock ```
      (with the type named, as `gpu.rs` names it);
   5. ``` `<=` is not allowed: `[irq]` code cannot start or wait on tasks ```
      (and the same for `task`, `await`, `.then`, `tasks:` and channels);
   6. ``` closures are not allowed in `[irq]` code: a closure allocates its
      environment ```;
   7. ``` `for` is not allowed in `[irq]` code: use `while` ```, and
      ``` a generator is not allowed in `[irq]` code ```;
   8. ``` `helper` is not an `[irq]` function: `[irq]` code runs on the
      exception stack and calls only `[irq]` functions and `arch`
      operations ```;
   9. ``` `sort` is not allowed in `[irq]` code, which calls only `[irq]`
      functions, `arch` operations and integer methods ```;
   10. ``` `arch.irq.enable` is not allowed in `[irq]` code: interrupts stay
       masked until the handler returns ``` (and the same for
       `arch.irq.disable`);
   11. ``` `arch.mmu.switchTables` is not allowed in `[irq]` code ```, and
       the same for `writeTtbr0El1`, `writeTcrEl1`, `writeMairEl1` and
       `writeSctlrEl1`, with ``` : change the tables from task code with
       `arch.mmu.switchTables` ```;
   12. ``` `[irq]` functions call each other in a cycle: `onIrq` reaches
       itself; `[irq]` code runs on the fixed 16 KiB exception stack ```;
   13. ``` `==` on `Mode` is not allowed in `[irq]` code: it calls a
       compiler helper that runs a safe point; compare integers ``` (with
       the type named, and the same for `!=` and `match`);
   14. ``` `arch.psci.useSmc` is not allowed in `[irq]` code: set up PSCI
       from task code ``` (and the same for `arch.psci.version`; M3).
   15. ``` `arch.smp.startCore` is not allowed in `[irq]` code: start cores
       from task code ``` (M3 Stage A, step A5).
   16. ``` `arch.dma.reserve` is not allowed in `[irq]` code: reserve device
       memory from task code ``` (M4 ask 2).
   17. ``` `arch.dma.copyIn` is not allowed in `[irq]` code: a copy makes or
       takes a `Bytes`; use the `arch.dma` accessors ``` (and the same for
       `arch.dma.copyOut`; M4 ask 2).
6. Recursion: the pass collects each `[irq]` function's `[irq]` callees, as
   `gpu.rs` does, and refuses a cycle (`gpu.rs` `recursion`, line 957).
   Without recursion, the deepest path is fixed at compile time, and a test
   measures it (Tests, item 8).
7. Why each refusal, the harm it prevents:
   1. Allocation: the allocator takes a spinlock (`lsc.allocator_acquire`,
      `runtime/heap.lsc`). An IRQ that arrives while a task holds it, and
      then allocates, spins forever on one core.
   2. `log`: print allocates its string, and its output would split a
      task's line on the console.
   3. Safe points and checked entries: a safe point in a handler would call
      `lscbare_safe_point`, which suspends `cpu->task`, the interrupted task,
      from the exception stack. A checked entry compares `sp` (`SP_EL1`) with
      the task's segment, and its slow path takes the stack arena's lock.
      Every refused construct in items 4.3 to 4.6 lowers to code with one of
      the two.
   4. Recursion: the exception stack is 16 KiB with no guard; the boot stack
      sits right below it (boot stub lines 773–783).

### 2.6 Codegen of `[irq]` functions

1. `FnGen` gets a per-function flag, `irq`, from the function's list. The
   safe point at a loop head (`FnGen::safe_point`,
   `src/codegen/safe_points.rs` lines 66–70) checks
   `self.module.safe_points && !self.irq`.
2. `FnGen::function` (`src/codegen.rs` lines 1065–1071) writes an `[irq]`
   function into a new `Module::irq_body`, not `Module::body`.
3. `finish_freestanding` (lines 756–798) appends `irq_body` after
   `stacks::segmented_with_inlines`, as it appends `entry`. So an `[irq]`
   function gets no checked entry, no `lsc_stack_fits` call and no
   prologue safe point (`src/codegen/stacks.rs` lines 336–412).
4. The thunks of item 2.3.2 go in `irq_body` too.
5. A struct copy in `[irq]` code may lower to a `memcpy` call. The
   freestanding `memcpy` (`src/runtime-freestanding.c` lines 267–275) is a
   leaf byte loop with no lock, so that is safe.
6. A build-time check on the final IR, the backstop for section 2.5.
  After `finish_freestanding`, the build
   walks the call graph from the three thunks `lscbare_on_irq`,
   `lscbare_on_sync` and `lscbare_on_serror`, and from M3 Stage A, step A6,
   `lscbare_os_core` (section 2.10). Every `call` target that it reaches
   must be one of:
   1. a function defined in `irq_body`;
   2. inline assembly (`call ... asm`);
   3. `memcpy`, `memset`, `lscbare_preempt_request`,
      `lscbare_preempt_count`, `lscbare_panic_regs`, or `lscbare_panic`
      (the overflow path of item 7). `memset`, like `memcpy`, is a byte
      loop that calls nothing (`src/runtime-freestanding.c`), and clang's
      backend can add either one after the walk, so the walk allows both,
      directly or as `llvm.memset`. The
      freestanding runtime defines no `memmove`; the walk's error for it,
      or for `llvm.memmove`, says so. M3 Stage A, step A5 adds
      `lscbare_core_online`, the leaf behind `arch.smp.coreOnline` (Ask 3,
      item 8.2): two acquire loads, no lock and no call.
   Any other target fails the build with ``` internal error: `[irq]` code
   reaches `lsc.eq.Mode` through `lscbare_on_irq` -> `onIrq` -> `check` ```,
   with the path named from the thunk (step 4; step 3 rooted the walk at
   the `[irq]` functions, so its path started at `onIrq`). It is an
   internal error, because the checker should have refused
   the source first; the check catches a later lowering that adds a
   helper, which a source-level rule cannot see.
7. An exception-stack bound in each `[irq]` function's prologue.
  Test 8 measures only the test program. An
   overflow of the 16 KiB exception stack runs silently into the 64 KiB
   boot stack below it, which is the scheduler's (`__exception_stack_bottom`,
   `src/runtime-boot-aarch64.S` lines 775–783 at a1d3147).
   1. The prologue compares `sp` with `__exception_stack_bottom + 1024`. If
      `sp` is below it, the function calls
      `lscbare_panic("exception stack exhausted")`.
   2. The fast path is five instructions: `adrp` and `add` of the bound,
      a `mov` from `sp` (the inline asm that reads `sp`), `cmp`, `b.lo`.
      1. Step 3 measured it in test 5; this line said four until then.
      2. The module declares the symbol as
         `@__exception_stack_bottom = external dso_local global [16384 x i8]`.
      3. `src/runtime-boot-aarch64.S` marks it `.global` since step 3;
         before, it was local to the boot file and the link failed.
      4. `dso_local` makes clang address it with `adrp` and `add`, not
         through a GOT that the link script does not place.
      5. The full 16,384-byte size lets the backend fold the 1,024-byte
         offset into those two relocations. Declared as one byte, it adds a
         third instruction: an offset past the end of an object is not
         folded.
      6. M3 Stage A (per-core block v2) replaces the symbol:
         the prologue compares `sp` with `[TPIDR_EL1 + 56]`, the block's
         `exception_stack_limit`, which the boot stub fills with
         `__exception_stack_bottom + 1024` for the boot core. The fast path
         stays five instructions: `mov` from `sp`, `mrs` of `TPIDR_EL1`,
         `ldr`, `cmp`, `b.lo` (docs/m1-phase-2b-scheduler.md, "Task and
         stack layout" item 5.7).
   3. The 1 KiB below the bound is for `lscbare_panic` and
      `lscbare_panic_regs` (section 2.7 item 5.1). It holds only for a
      frame under that 1 KiB: the check reads `sp` after the machine
      prologue allocates the whole frame, and on an overflow `lscbare_panic`
      runs at that `sp`. For a frame over about 1 KiB, that `sp` can sit
      below `__exception_stack_bottom`, in the top of the boot stack; this
      is harmless, since `panic` masks DAIF, prints and powers off.
   4. The check reads no lock and runs no safe point, so it is legal in
      `[irq]` code. Every `[irq]` function runs on the exception stack:
      only the thunks and other `[irq]` functions call one (section 2.1
      item 4.3).
   5. A static deepest-path bound in `lsc build` was the other choice. It
      would need clang's stack-size remarks in every build; the prologue
      check needs no change to the build.

### 2.7 `arch.panicRegs`

1. `arch.panicRegs(text, v0, ..., vk)`, at most four values (k from 0 to
   3), one per slot of `lscbare_panic_regs`. It needs `arch`.
   Its type is `never`.
2. `text` must be a string literal: ``` `arch.panicRegs` text must be a
   string literal ```, as `random.int` took only literal bounds until
   S1-09 (`src/check/capabilities.rs`).
   1. Printable ASCII, at most 160 bytes.
   2. Each `{}` in it is a hole; the number of holes must equal the number
      of values: ``` `arch.panicRegs` text has 3 `{}` holes and 2 values ```.
   3. `${...}` interpolation is a call (`$interpolate`), not a literal, so
      it is refused by the literal rule.
3. Each value is an integer of at most 64 bits, sign- or zero-extended to
   64. Each hole prints `0x` and 16 lowercase hex digits, as `uart_puthex`
   does.
4. Lowering:

   ```llvm
   call void @lscbare_panic_regs(ptr @.str.N, i64 <holes>, i64 %v0, i64 %v1, i64 0, i64 0)
   unreachable
   ```

   1. `@.str.N` is the module's NUL-terminated constant
      (`Module::string`, `src/codegen.rs` lines 618–627). No `lsc.string`
      call, so nothing allocates.
   2. A `never`-typed call needs only `unreachable` and `terminated = true`
      in `FnGen` (step 4: `osMain` and `onSync` that end in the call build
      and run).
5. `lscbare_panic_regs`, new, in `src/runtime-freestanding.c`: it copies
   `text` into a 256-byte stack buffer, writes each hole's hex digits, and
   calls `lscbare_panic(buffer)`. 160 bytes of text plus 4 × 16 more digits
   fit in 256.
   1. Its stack need: 336 bytes, measured in step 4. Its frame is 288
      bytes (the 256-byte line, the frame record and one spill) with the
      link's flags, both with Apple clang 21 and with the build box's clang;
      `lscbare_panic`'s path adds 48 (`uart_putdec` and `uart_puthex`, one
      at a time). It calls only `lscbare_panic`.
      1. From task code it runs in the 2 KiB headroom (`stackReserve`; it was 1 KiB earlier) that `lsc_stack_fits`
         keeps free for runtime helpers (2b doc, "Task and stack layout",
         item 4.1). 336 bytes fit, so the call needs no checked entry.
         `panic_regs_fits_the_helper_reserve` measures it again with the
         clang remarks of the print test.
      2. From `[irq]` code it runs on the exception stack, under the
         bound of section 2.6 item 7.
6. Output: `bare-metal: panic <text with holes filled>`, then
   `bare-metal: exit 101`. For M2:
   `arch.panicRegs("exception ESR={} ELR={} FAR={}", esr, elr, far)` prints
   `bare-metal: panic exception ESR=0x… ELR=0x… FAR=0x…`, the line of
   m2-boot section 2.2 item 4.2.

### 2.8 M3: the stub's entry macros, the I-cache and the park table

M3 Stage A, step A4, in `src/runtime-boot-aarch64.S`. The
boot core runs as before, plus items 3 and 4.

1. `EL2_TO_EL1 target`: the EL2 steps of `boot_entry`, from the
   `VBAR_EL2` write (item 4) to the `eret`, as one macro, defined in
   `boot_entry` where the boot core expands it. It ends at EL1h
   at `target` with `DAIF` masked, and uses only x2 and x3, so x0 survives:
   M3's secondary entry runs the same steps with x0 = its block
   (`context_id`). The caller checks `CurrentEL` first; `boot_entry` does,
   since it also keeps the answer in x27.
2. The values the boot path writes, each a macro into a named register:
   `MAIR_VALUE` (0xff04), `TCR_VALUE` (0x8080_3519, with IPS from
   `ID_AA64MMFR0_EL1.PARange`, read in the macro), `SCTLR_RES1`
   (0x30d0_0800) and `SCTLR_ON` (0x30d0_1805: RES1, M, C and I). They
   expand to the stub's earlier instructions, so the values do not change.
   All five macros use only registers and link-time constants, so they run
   with the MMU off.
3. After the `SCTLR_EL1` write that turns the MMU and caches on, the boot
   core runs `isb; ic iallu; dsb nsh; isb`, as Linux's `set_sctlr` does:
   the I-cache can hold stale lines from before the MMU was on, and with
   `I` = 1 a fetch could hit one (the OS's multi-core spec 3.3 item 1.4). TCG
   models no caches, so QEMU cannot show the difference.
4. `park_vectors`: 16 slots of 128 bytes, 2 KiB aligned, each `wfe` and a
   branch back to it. `EL2_TO_EL1` points `VBAR_EL2` at it, then `isb`,
   before it writes `HCR_EL2`. Before, `VBAR_EL2` kept its reset value, 0
   under QEMU, so an HVC from EL1 looped through UNDEFINED exceptions
   there. Now the core parks at `park_vectors + 0x400`. M3's secondary
   entry points `VBAR_EL1` at it too until its MMU is on (section 2.9,
   item 2.1).
5. Tests in `tests/freestanding_image.rs`:
   1. `boot_macros_the_stub_disassembles_with_its_steps_in_order`, with
      clang's `llvm-objdump`: the instructions of items 2 and 3 in order,
      `VBAR_EL2` = `park_vectors` as the first EL2 write, and the table.
   2. `boot_macros_an_exception_taken_to_el2_parks_the_core`: `hvc #0` at
      EL1 after an EL2 entry; QEMU's `-d int` log shows one exception, to
      `park_vectors + 0x400`, and then none, and QEMU stays up.

### 2.9 M3: the secondary entry

M3 Stage A, step A5 (the OS's multi-core spec 3.3 items 1 to 3, ask
2), in `src/runtime-boot-aarch64.S`. `lscbare_secondary_entry` is where PSCI
`CPU_ON` starts a core that `arch.smp.startCore` (Ask 3, item 8) filled a
block for. x0 = that block (`context_id`). The core enters at EL2 when the
machine has EL2, else at EL1, with `DAIF` masked and its MMU and caches off.

1. The MMU-off rule, up to the label `secondary_mmu_on`: only registers and
   link-time constants (`adrp`, `adr`, `mov`). No load, no store, no stack,
   no call. With the MMU off, data accesses are Device-nGnRnE and miss the
   caches, so a load could read memory older than the boot core's cached
   copy, and a store could be lost under a dirty line. The block is read
   only once the MMU is on, with the boot core's cacheable inner-shareable
   attributes.
2. With the MMU off:
   1. `daifset #0xf`; `VBAR_EL1` = `park_vectors` (section 2.8 item 4),
      then `isb`. A fault before the MMU is on parks the core, which needs
      no stack, and the boot core's wait reports it offline.
   2. At EL2, `EL2_TO_EL1 secondary_el1` (section 2.8 item 1): this core's
      own EL2 registers, `VMPIDR_EL2` among them, then `eret` to EL1h. x0
      survives the macro.
   3. `SCTLR_EL1` = `SCTLR_RES1`, `isb`; `TPIDR_EL1` = x0.
   4. `MAIR_EL1` = `MAIR_VALUE`, `TCR_EL1` = `TCR_VALUE`, `TTBR0_EL1` =
      `lscbare_os_tables` (an `adrp`), `isb`; `tlbi vmalle1; dsb nsh; isb`,
      this core's own TLB only; `SCTLR_EL1` = `SCTLR_ON`, `isb`; then
      `ic iallu; dsb nsh; isb`, as the boot path does (section 2.8 item 3).
3. With the MMU on, from `secondary_mmu_on`:
   1. `SP_EL1` = the block's `exception_stack_top` (48), and `SP_EL0` = its
      `scheduler_stack_top` (72).
   2. `VBAR_EL1` = `lscbare_vectors`, the table that the OS installs on the
      boot core with `arch.sysreg.writeVbarEl1(arch.vectors.table())`, then
      `isb` and `daifclr #4`: SError is unmasked once a table can take it,
      as on the boot core.
   3. The block's `exception_stack_limit` (56) becomes the scheduler
      stack's bottom + 1024 for the call: osCore runs on the scheduler
      stack, and its `[irq]` prologues compare `sp` with that word. x20
      keeps the exception stack's bound, which goes back after the call.
   4. `SPSel` = 0, then `bl lscbare_os_core` with x0 = `cpu_index` (40), x1
      = `os_word0` (88) and x2 = `os_word1` (96). The stub's
      `lscbare_os_core` is weak and returns at once; since step A6 a program's
      `osCore` replaces it (section 2.10).
   5. After the call: the bound goes back; the canary 0x5afe_c0de at the
      scheduler stack's bottom is checked, else
      `panic("core scheduler stack overflow")`; `daifclr #2` unmasks IRQs;
      `stlr` of 1 into `online` (64), the release store that pairs with
      `coreOnline`'s acquire load; then `wfi` in a loop (`wfe` kept one
      host CPU busy per parked core under QEMU's TCG, plan R8). Stage B
      runs the core's worker loop there instead.
4. `lscbare_check_mmu()`, for `lscbare_start_core` on the boot core before
   `CPU_ON`: 0 if `TTBR0_EL1`'s BADDR (bits 47:1) is `lscbare_os_tables`,
   `TCR_EL1` is `TCR_VALUE`, `MAIR_EL1` is `MAIR_VALUE` and `SCTLR_EL1.M`
   is 1; else 1, 2, 3 or 4 for the first that fails, in that order. The
   M check (since step A6, from the code reviewer's note) backs
   step A7's panic owner, which assumes the MMU is on once a core is
   started. A started core loads the first three from link-time constants
   (item 2.4), so the boot core must already run on them. The values come
   from the macros, so C holds no copy. An AAPCS routine with no frame
   that uses x0 to x3.
5. `lscbare_vector_panic` (section 2.1 item 5.1) takes its `sp` from the
   block's `exception_stack_top`, so a panic on a started core runs on that
   core's own exception stack, not on the boot core's
   `__exception_stack_top`. A5 is the first change where the two differ.
6. Tests in `tests/freestanding_image.rs`:
   1. `smp_the_secondary_entry_touches_no_memory_before_its_mmu_is_on`:
      from `lscbare_secondary_entry` to `secondary_mmu_on`, no load, store,
      `sp` operand, call or return. Checked in the source with every macro
      expanded, and in the linked image's disassembly; the span ends with
      the I-cache steps.
   2. `smp_os_core_runs_with_the_block_the_boot_core_filled`, at `-smp 4`,
      entered at EL1 and at EL2. A strong `lscbare_os_core` records its
      arguments, `SPSel`, `sp`, `DAIF` (0x2c0), `VBAR_EL1`, `SCTLR_EL1`,
      and the block's bound and `online` during the call. The boot core
      checks those, and each block field once the core is online.
   3. `smp_a_vector_panic_on_a_started_core_runs_on_its_own_exception_stack`
      (item 5), at `-smp 2`, entered at EL1 and at EL2. Core 1 faults in a
      strong `lscbare_os_core`, with no `onSync`, on an address that is its
      block's `exception_stack_top` plus 0x80_0000_0000, so the panic
      line's FAR names that top. QEMU runs with QMP on stdio and
      `-no-shutdown`, so the power-off stops the machine and keeps its
      state. Core 1's `sp` at its `SYSTEM_OFF` (`info registers`) must be
      that top. The 48 bytes below `__exception_stack_top`, where a panic
      on the boot core's stack would put `uart_putdec`'s frame, must still
      be 0 (`xp`). With the stub changed to always take
      `__exception_stack_top`, both checks fail (tried once by hand).
   4. `boot_macros_the_stub_disassembles_with_its_steps_in_order` now
      counts three `SCTLR_RES1` writes through x2: the secondary entry's
      `EL2_TO_EL1` is the third.
7. The block's entry in `lscbare_cpus` (M3 Stage A, step A6;
   the code review). In A5, `lscbare_start_core`
   stored the block in `lscbare_cpus[index]` before `CPU_ON`, and on -2 or
   -4 cleared the entry and freed the block. Once a started core's
   `osCore` can call `coreOnline` (section 2.10), a call that loaded the
   pointer just before the clear could read the block's `online` word
   after the arena had handed the memory out again. Since A6:
   1. Before `CPU_ON` the entry holds `LSCBARE_CPU_STARTING`, the pointer
      value 1: the index is in use, and no block is published.
   2. After -2 or -4 the entry goes back to 0 and the block to the arena.
      No core ever loaded a pointer to it.
   3. After any other result the block stays, and the entry gets it with a
      release store, which pairs with `lscbare_core_online`'s acquire load,
      as in A5 (9c40709). So a block is published only once no path frees
      it. That is every other result, not SUCCESS alone: ON_PENDING and the
      other errors keep the block too (Ask 3, item 8.1.1.6), and a core
      that comes up on it must read as online.
   4. `lscbare_core_online` reads the sentinel as offline, with no load
      through it.
   5. The started core takes its block from `context_id` (x0, then
      `TPIDR_EL1`) and never reads the table, so its side does not change.
   6. Stage A has one caller of `startCore`, the boot core. Where more than
      one core starts cores (Stage B), the in-use check and the hold must
      become one atomic exchange.

### 2.10 M3: `osCore`

M3 Stage A, step A6 (the OS's multi-core spec 3.3 item 4 and section
4 ask 4). A started core's entry calls `lscbare_os_core(index, word0,
word1)` (section 2.9 item 3.4); a program supplies it by defining `osCore`.

1. The shape: `pub fn osCore[irq, arch](index: uint64, word0: uint64,
   word1: uint64)`, with no result, checked in `src/check/freestanding.rs`
   beside the handlers of section 2.3. It holds both `irq` and `arch`, in
   either order, and nothing else. Any other shape gets ``` `osCore` must
   read `pub fn osCore[irq, arch](index: uint64, word0: uint64, word1:
   uint64)` ```.
2. Its rules are the `[irq]` rules of section 2.5, since it holds `irq`: no
   allocation, no `log`, no task operation, no call of task code, no
   recursion, and `arch.panicRegs` for a fatal error. Among the refused
   `arch` operations, `arch.irq.enable()` keeps IRQs masked through the
   call (the entry unmasks them after it), and `arch.smp.startCore` stays
   task code, since it allocates. `arch.smp.coreOnline` is allowed.
3. Codegen: the thunk `lscbare_os_core`, built as section 2.3 item 2 builds
   the others:

   ```llvm
   define void @lscbare_os_core(i64 %index, i64 %word0, i64 %word1) {
   entry:
     call void @<osCore's symbol>(i64 %index, i64 %word0, i64 %word1)
     ret void
   }
   ```

   It goes in `irq_body`, roots the compaction, and is a root of the IR
   walk of section 2.6 item 6. As a strong definition in program.o it
   replaces the stub's weak `lscbare_os_core`, a lone `ret`.
4. A program without `osCore` links against that `ret`: its started cores
   come online and park, as in A5. The OS's multi-core spec ask 4 has the checker require
   `osCore` once a program calls `startCore`; lsc does not (the project lead,
   the A6 brief), and A5's tests start cores without one.
5. When it runs, on the started core, after its entry's MMU, stack and
   vector steps (section 2.9 item 3):
   1. the MMU and caches are on with the OS's tables, `TPIDR_EL1` holds the
      core's block, `SP_EL1` is its exception stack's top, and `VBAR_EL1`
      is `lscbare_vectors`, so a fault in osCore reaches the program's
      `onSync` on this core's exception stack;
   2. it runs at `SPSel` = 0 on the core's 64 KiB scheduler stack, with the
      block's `exception_stack_limit` set to that stack's bottom + 1024, so
      its `[irq]` prologues check the stack it runs on;
   3. `DAIF` is D, I and F: SError unmasked, IRQs and FIQs masked;
   4. `online` is still 0, so `coreOnline` of its index is false.
6. What follows its return: the bound goes back to the exception stack's;
   the canary at the scheduler stack's bottom is checked, else
   `panic("core scheduler stack overflow")`; `daifclr #2` unmasks IRQs;
   the release store of 1 into `online`; then `wfi` in a loop. A tick that
   osCore armed wakes the core and runs `onIrq` there, which returns to
   the loop.
7. What it is for: `word0` and `word1` are the OS's, its redistributor
   frame and its timer's PPI in the OS, and lsc gives them no meaning.
   The OS's osCore wakes the redistributor, enables the PPI, turns the CPU
   interface on and arms the core's own timer (the multi-core spec 3.3 item 4).
   `onIrq` needs no change: `arch.preempt.request()` writes the calling
   core's block.
8. Tests in `tests/freestanding_image.rs`:
   1. `os_core_shape_is_checked_and_its_thunk_replaces_the_weak_default`:
      each wrong shape (no `irq`, no `arch`, not `pub`, one, two or four
      parameters, an `int` or a `uint32`, a result) gets the message; the
      right one builds the thunk, which calls `osCore` with its three
      registers; in the linked image `lscbare_os_core` is the thunk, and
      without `osCore` it is the stub's `ret`.
   2. `os_core_is_checked_with_the_irq_rules`: `log` held or used, `task`
      held or used, a channel, a string, a call of task code,
      `arch.irq.enable()` and `startCore`.
   3. `os_core_receives_its_index_and_both_words_on_the_started_core`, at
      `-smp 2` and `-smp 4`, entered at EL1 and at EL2: osCore writes its
      arguments, `MPIDR_EL1`, `arch.cpu.index()` and `coreOnline` of its
      index to a mailbox at `word1`, which the boot core reads once the
      core is online. The MPIDR has the target's affinity and is not the
      boot core's.
   4. `os_core_arms_its_own_timer_and_its_ticks_count_on_that_core`, at
      `-smp 2` and `-smp 4`, entered at EL1 and at EL2: each started core's
      `arch.preempt.count()` rises by 5 within 2 s from its own 10 ms
      ticks, on its own MPIDR, and the boot core's stays 0. The least GIC
      work that QEMU's GICv3 needs is in osCore: the PPI's group and enable
      bits in the core's SGI frame, `ICC_PMR_EL1` and `ICC_IGRPEN1_EL1`.
      QEMU delivers the tick without the `GICR_WAKER` wake.
   5. `os_core_a_fault_reaches_on_sync_on_the_started_cores_exception_stack`,
      at `-smp 2`, entered at EL1 and at EL2: the frame that `onSync` gets
      is 272 bytes below the `exception_stack_top` of core 1's block, and
      is not on the boot core's exception stack.
   6. `os_core_race_a_refused_start_never_publishes_its_block` (item 2.9.7),
      at `-smp 2`, entered at EL1 and at EL2: core 1's osCore reads
      `lscbare_cpus[2]` and `coreOnline(2)` while the boot core gets -4
      from `startCore(1, 2)` at least 2,000 times. It reads the hold and
      never a block pointer, and `coreOnline(2)` is never true. With A5's
      store order put back, it reads block pointers, and the test fails.
   7. `os_core_race_a_held_index_is_offline_and_in_use`: with
      `lscbare_cpus[5]` set to the sentinel by an entry hook,
      `coreOnline(5)` is false without a fault, and `startCore` refuses
      index 5 as in use.

### 2.11 M4 ask 2: the device-tree move

M4 ask 2 (the OS's `specs/m4-virtio.md` open question
5: the stub's job), in `src/runtime-boot-aarch64.S`. The stub's boot steps,
as its comments number them:

1. Step 2 drops to EL1. Step 3 sets the two stacks and the vectors, and
   zeroes `.bss`. Step 4 walks the tree for the first /memory node's `reg`
   into x22 (base) and x23 (size). Step 5 builds the identity map and turns
   the MMU and caches on, then runs the I-cache steps of section 2.8 item 3.
2. New: the tree move. It runs after step 5 and before the heap hand-over.
3. The heap hand-over stores `lscbare_heap_base` and `lscbare_heap_size`.
   Step 6 calls `lsc.entry` with x0 = x20. Step 7 prints the exit line.

Why: the loader may put the tree anywhere in RAM. QEMU `virt` with
`-m 256M` put it at 0x4800_0000, with a `totalsize` of 1 MiB (a probe on a build host), inside the region that the stub handed to the heap. Firecracker puts
it in the last 2 MiB of RAM (the brief; not run here). So the heap, the
stack arena that the heap holds, or a DMA pool in the heap could write over
it.

1. The move, with registers:
   1. target (x1) = `round_up(__image_end, 4096)`.
   2. size (w2) = `totalsize`, the header's word at offset 4, big-endian
      (`ldr w2, [x20, #4]`, `rev w2, w2`). Step 4 already checked the
      magic, and that both blocks lie inside `totalsize`.
   3. end (x3) = target + size. If end > x22 + x23, the end of /memory, the
      stub branches to `fdt_no_room`. It panics as the stub's other boot
      panics do: `bare-metal: panic no room for the device tree after the
      image`, then `bare-metal: exit 101`.
   4. If target = x20, nothing is copied. If target > x20, the copy runs
      backward, from byte size - 1 down to byte 0; else it runs forward. A
      tree that overlaps its target is then still copied whole, as
      `memmove` does. Each step is one `ldrb` and one `strb`.
   5. `fdt_moved`: x20 = target.
2. The heap starts at `round_up(end, 4096)`; its end stays x22 + x23. Before,
   it started at `round_up(__image_end, 4096)` ("Ask 5", item 4).
3. Why there:
   1. After step 4: the size check needs the end of /memory.
   2. After step 5: the target is Normal memory inside /memory, so the copy
      runs cached. QEMU TCG models no caches, so a test cannot show it.
   3. Before the heap hand-over: the heap's start depends on the copy's end.
4. Every x20 use, checked:
   1. Written twice: `boot_entry` sets it from x0, and `fdt_moved` replaces
      it. The register comment at the top of the stub says so.
   2. Read before the move: step 4's header reads and the walk, and the
      move's own copy.
   3. Read after the move: `mov x0, x20` before `bl lsc.entry`, so
      `osMain` gets the copy.
   4. Not the tree: the secondary entry keeps the exception stack's bound
      in x20 (section 2.9 item 3.3), on another core. The vector entry
      saves and restores x20 with the rest of the frame.
   5. x25, x26 and x28 still point into the old tree after the walk.
      Nothing reads them after step 4: `lscbare_vector_panic` sets its own
      x28 before it reads it.
5. The old tree's bytes stay where they were, and the heap may write over
   them later.
6. On QEMU `virt` (TCG, `-m 256M`), the copy runs forward: the target lies
   below 0x4800_0000. **Unverified:** the backward copy and `fdt_no_room`.
   Neither runs under QEMU `virt`, and no test reaches them. Firecracker,
   where the tree is at the end of RAM, is not tested either.
7. Tests 35 and 36 ("Tests to add").

## Ask 3: the accessors

1. API shape: one function per register and direction,
   `arch.sysreg.read<Name>() -> uint64` and
   `arch.sysreg.write<Name>(v: uint64)`, with the name camelCased and
   initialisms as words (`docs/m21-lsc-fix-and-naming.md`, rules 1 and 3).
   Not a register enum:
   1. `mrs` and `msr` encode the register in the instruction, so an enum
      argument would have to be a literal at every call site;
   2. a missing function refuses a read of a write-only register, or a
      write of a read-only one, at compile time.
2. The registers:

   | Register | Read | Write | `isb` after the write |
   |---|---|---|---|
   | `VBAR_EL1` | `readVbarEl1` | `writeVbarEl1` | yes |
   | `TTBR0_EL1` | `readTtbr0El1` | `writeTtbr0El1` | no |
   | `TCR_EL1` | `readTcrEl1` | `writeTcrEl1` | no |
   | `MAIR_EL1` | `readMairEl1` | `writeMairEl1` | no |
   | `SCTLR_EL1` | `readSctlrEl1` | `writeSctlrEl1` | yes |
   | `CNTFRQ_EL0` | `readCntfrqEl0` | none | — |
   | `CNTV_CTL_EL0` | `readCntvCtlEl0` | `writeCntvCtlEl0` | no |
   | `CNTV_TVAL_EL0` | `readCntvTvalEl0` | `writeCntvTvalEl0` | no |
   | `ICC_SRE_EL1` | `readIccSreEl1` | `writeIccSreEl1` | yes |
   | `ICC_PMR_EL1` | `readIccPmrEl1` | `writeIccPmrEl1` | yes |
   | `ICC_IGRPEN1_EL1` | `readIccIgrpen1El1` | `writeIccIgrpen1El1` | yes |
   | `ICC_IAR1_EL1` | `readIccIar1El1` | none | — |
   | `ICC_EOIR1_EL1` | none | `writeIccEoir1El1` | yes |
   | `ICC_CTLR_EL1` | `readIccCtlrEl1` | `writeIccCtlrEl1` | yes |
   | `MPIDR_EL1` | `readMpidrEl1` | none | — |
   | `CNTVCT_EL0` | `readCntvctEl0` | none | — |

   1. `ICC_IAR1_EL1` is read-only, and a read acknowledges the interrupt.
      `ICC_EOIR1_EL1` is write-only (IHI 0069).
   2. `CNTFRQ_EL0` is writable only at the highest implemented exception
      level. Under KVM that is EL2, so a write at EL1 is UNDEFINED.
      Firmware sets it; the OS only reads it.
   3. `ICC_CTLR_EL1` lets the OS set `EOImode` = 0, so that a write to
      `ICC_EOIR1_EL1` also deactivates the interrupt. If firmware hands over
      with `EOImode` = 1, the timer fires once and never again; Linux writes
      the register at boot for that reason (the reviewer; not
      checked against a firmware).
   4. So 27 functions for the 16 registers.
   5. `TTBR0_EL1`, `TCR_EL1` and `MAIR_EL1` writes take effect after the
      next context synchronization. The OS changes the translation regime
      through `arch.mmu.switchTables`, not through these writes.
   6. `MPIDR_EL1` (the OS's m2-boot section 2.4, ask 6):
      the core's affinity, `mpidr & 0xff00ffffff` (Aff3 in bits 39:32,
      Aff2:Aff1:Aff0 in bits 23:0), which the OS uses to find the boot
      core's GIC redistributor.
      1. Read-only at EL1, so it has no write function.
      2. At an EL2 entry the boot stub copies `MPIDR_EL1` into
         `VMPIDR_EL2`, so an EL1 read gives the real affinity after either
         entry.
      3. A fixed identification register: the read needs no `isb`.
      4. Tests in `tests/freestanding_image.rs`:
         1. `read_mpidr_el1_lowers_to_one_mrs`: the IR line, and clang
            assembles it.
         2. `read_mpidr_el1_needs_arch_and_has_no_write`.
         3. `read_mpidr_el1_is_refused_on_native_and_node`.
         4. `read_mpidr_el1_under_qemu`: bit 31 set and affinity 0.0.0,
            booted at EL1 and at EL2.
   7. `CNTVCT_EL0` (the OS's multi-core spec section 4, ask 5):
      the virtual counter, which the OS uses to time its 5 s wait for a
      started core. `CNTFRQ_EL0` gives its rate.
      1. Read-only, so it has no write function.
      2. The one read with an `isb` before it, in the same inline assembly,
         `isb` then `mrs $0, cntvct_el0`, as Linux reads the counter
         (`__arch_counter_get_cntvct`): without it the CPU may read the
         counter ahead of the instructions before it.
         `ArchRegister::isb_before_read` names it, as `isb_after_write`
         names the last column's writes.
      3. At an EL2 entry the boot stub sets `CNTVOFF_EL2` to 0, so the
         virtual counter is the physical one after either entry.
      4. Tests in `tests/freestanding_image.rs`:
         1. `read_cntvct_el0_lowers_to_isb_then_mrs`: the IR line, and
            clang's `isb` right before `mrs x<n>, CNTVCT_EL0`.
         2. `cntvct_cpu_index_and_psci_need_arch_and_have_no_write`, and
            `cntvct_cpu_index_and_psci_are_refused_on_native_and_node`.
         3. `cntvct_and_cpu_index_under_qemu`: two reads around a loop
            grow, booted at EL1 and at EL2.
3. Lowering: inline assembly in the IR, from a table in
   `src/codegen/arch.rs`.

   ```llvm
   %v = call i64 asm sideeffect "mrs $0, icc_iar1_el1", "=r,~{memory}"()
   call void asm sideeffect "msr icc_eoir1_el1, $0\0Aisb", "r,~{memory}"(i64 %v)
   call void asm sideeffect "msr cntv_tval_el0, $0", "r,~{memory}"(i64 %v)
   ```

   1. `sideeffect`: LLVM never removes, merges or hoists a register access.
      `CNTV_TVAL_EL0` changes on its own, and an `ICC_IAR1_EL1` read has an
      effect.
   2. `~{memory}`: no memory access moves across a register access. For
      example, page-table stores stay before a `TTBR0_EL1` write.
   3. Checked with Apple clang 21: reads and writes of `VBAR_EL1`,
      `MAIR_EL1`, `CNTFRQ_EL0`, `CNTV_CTL_EL0`, `CNTV_TVAL_EL0`,
      `ICC_SRE_EL1`, `ICC_PMR_EL1`, `ICC_IGRPEN1_EL1`, `ICC_IAR1_EL1` and
      `ICC_EOIR1_EL1` assemble for `aarch64-none-elf` with no extra target
      feature. The stub already assembles `ttbr0_el1`, `tcr_el1` and
      `sctlr_el1`. **Unverified:** the same on the build box's and CI's
      clang.
      1. Step 5: the build box's clang assembles the `CNTFRQ_EL0`,
         `CNTV_CTL_EL0`, `CNTV_TVAL_EL0` and `ICC_*` accessors of test 16,
         which then runs under QEMU. CI's clang is still unchecked.
4. `arch.irq.enable()` and `arch.irq.disable()`:
   1. `call void asm sideeffect "msr daifclr, #2", "~{memory}"()` and
      `"msr daifset, #2"`. `DAIF.I` only, as asked. No `isb`: a pending IRQ
      is taken within a few instructions, as with Linux's
      `arch_local_irq_enable`.
   2. Not callable from `[irq]` code (Ask 2, section 2.5, item 4.8).
   3. `DAIF` is core state, not task state. The context switch does not save
      it (2b, "Context switch", item 4.3). A task that blocks with IRQs
      masked leaves them masked for the next task. M2 unmasks once, in
      `osMain`.
   4. `arch.irq.enable()` leaves SError (`DAIF.A`) alone: the boot stub
      unmasks it once (Open question 1, decided).
5. `arch.mmu.switchTables(ttbr0: uint64, tcr: uint64)`:
   1. Lowers to `call void @lscbare_switch_tables(i64, i64)`, a new routine
      in `src/runtime-boot-aarch64.S`. One reviewed routine, not inline
      assembly: it must make no data access while the MMU is off.
   2. The routine, m2-boot section 2.3 item 6, with `DAIF` saved and masked
      around it:

      ```
      lscbare_switch_tables:          // x0 = ttbr0, x1 = tcr
              mrs   x4, daif
              msr   daifset, #0xf
              dsb   ishst             // the table stores reach the walker
              mrs   x2, sctlr_el1
              bic   x3, x2, #1
              msr   sctlr_el1, x3     // M = 0
              isb
              msr   tcr_el1, x1
              msr   ttbr0_el1, x0
              isb
              tlbi  vmalle1
              dsb   ish
              isb
              msr   sctlr_el1, x2     // M = 1, the rest as it was
              isb
              msr   daif, x4
              ret
      ```

   3. Between `M` = 0 and `M` = 1 it touches only registers. Instruction
      fetch continues at the same address, since RAM is identity-mapped in
      both maps (m2-boot 2.3 item 6.2).
   4. Why it masks `DAIF`: an IRQ taken with `M` = 0 would run the handler
      with every data access Device-nGnRnE. M2 switches before it unmasks
      IRQs (m2-boot 2.4 item 6), so this only guards a later caller.
   5. Checked with Apple clang 21: the routine assembles.
   6. Not callable from `[irq]` code.
   7. `tcr` must give write-back cacheable table walks: `IRGN0` and
      `ORGN0` (bits 9:8 and 11:10) both 0b01, write-back write-allocate.
      1. Why: the routine's `dsb ishst` makes the table stores visible to a
         walker that reads through the cache. A non-cacheable walk reads
         RAM, and no `dc cvac` cleans the lines first, so it can read stale
         entries.
      2. The routine checks both fields before it masks `DAIF`: bits 11:8
         must read 0b0101, with a `ubfx`, a `cmp` and a `b.ne`. If they
         differ, it calls `lscbare_panic("switchTables: tcr walks must be
         write-back cacheable")`.
      3. The stub's own `TCR_EL1` sets both to 0b01 (boot stub line 415
         at a1d3147), so test 12's `readTcrEl1()` passes the check.
   8. It is the only TLB flush in 2c. A store into a live table takes
      effect only through another `switchTables`. M4's W^X needs either
      that or a new flush operation.
   9. M3: with more than one core running, a table change uses
      `tlbi vmalle1is`, so every core drops the old entries. The local
      `tlbi vmalle1` is right for the one core of 2c.
      1. Note for M3, not built: every M3 core walks the
         same tables, `lscbare_os_tables` (the OS's multi-core spec 3.3 item
         1.3), so a flush after a table change must reach every core's
         TLB: `tlbi vmalle1is`, then `dsb ish`. In Stage A,
         `switchTables`, 2c's one flush, is refused from the first
         `CPU_ON` (step A7, item 5.10), so it keeps the local form. A started
         core's own `tlbi vmalle1` before its MMU is on is local on
         purpose: it clears only its own TLB.
   10. M3 Stage A, step A7 (the OS's multi-core spec 3.3 item 1.3):
       once `lscbare_smp_started` is set, the routine calls
       `lscbare_panic("switchTables: other cores are started")` first,
       before item 5.7's `tcr` check and before it masks `DAIF`, through
       the same route and line format as item 5.7.2. It never touches
       `TTBR0_EL1`, `TCR_EL1` or the TLB then.
       1. `lscbare_start_core` sets the flag before its first `CPU_ON`
          (item 8.1.1.5), so a core still coming up counts, and so does a
          start that PSCI then refuses. The flag is never cleared.
       2. Why: a started core walks `lscbare_os_tables` and keeps its own
          TLB entries, while the routine writes only the calling core's
          `TTBR0_EL1` and drops only its own TLB (item 5.9). The OS loses
          nothing: it switches once, in M2's `boot`, before any start.
       3. The load is a plain `ldr`, ordered by context, not an acquire.
          Only `lscbare_start_core` writes the flag, 0 to 1, on the boot
          core, and in Stage A the boot core is the one core that can call
          `switchTables`: `[irq]` code cannot (item 5.6), and a started core
          runs only `[irq]` code, osCore and the handlers. Program order
          shows that core its own store. Its `dsb ishst` completes the
          store before any `CPU_ON`, so a core started later reads 1 too.
          An acquire would order nothing that matters: what follows the
          load is system register writes.
       4. Test: `switch_tables_is_refused_once_a_core_is_started`, at
          `-smp 2`, entered at EL1 and at EL2: right after `startCore`, and
          once `coreOnline(1)`. The line and `exit 101` print, and
          `switched` does not. With the check removed, the run printed
          `switched` and exited 0. At `-smp 1`, or before any start, test
          12 and `switch_tables_refuses_a_tcr_without_cacheable_walks`
          behave as before, and so do the `smp_` tests, which switch in
          `osTables()` before each start.
6. `arch.cpu.index() -> uint64` (the OS's multi-core spec section
   4, ask 6):
   1. The calling core's dense index: the `cpu_index` field, offset 40, of
      the per-core block at `TPIDR_EL1`, the field that
      `@lsc.worker_slot_get` reads. It lowers inline: `mrs` of `tpidr_el1`,
      then `load atomic i64 ... monotonic, align 8` at offset 40, which
      clang makes one `ldr x<m>, [x<n>, #40]`. The `mrs` runs at each call,
      since a task can later resume on another core.
      1. Why `atomic`: LLVM must keep an atomic load one single-copy-atomic
         read, never split, narrowed or repeated, and the word is one that
         another core writes: from M3 Stage A, `arch.smp.startCore` (item
         8) fills a started core's block on the boot core. Since
         a later change the module states AArch64's data layout, so a plain
         `i64` load is 8-byte aligned and one `ldr` too; only the atomic
         one promises a whole read. (Before that change the alignment was
         a reason as well: with no data layout, clang gave a plain `i64`
         load 4-byte alignment and split it into `ldp w, w` under
         `-mstrict-align`.) `@lsc.worker_slot_get` keeps its plain load.
   2. 0 on the boot core: `lscbare_cpu0`'s field is zero from the `.bss`
      clear. `arch.smp.startCore` (item 8) writes each other core's index,
      which the OS numbers in device tree order, into its block before
      `CPU_ON`. It is not an affinity; `readMpidrEl1` gives that.
   3. `[irq]` code may call it: a register read and a load, with no call
      and no lock.
   4. Tests: `cpu_index_lowers_to_tpidr_el1_and_a_load_at_40` (the IR, and
      clang's `mrs x<n>, TPIDR_EL1` and `ldr x<m>, [x<n>, #40]`, in
      `onIrq`), `psci_is_refused_in_irq_code_and_cntvct_and_cpu_index_are_not`,
      and `cntvct_and_cpu_index_under_qemu` (0 at EL1 and at EL2), beside
      the two refusal tests of item 2.7.4.
7. PSCI (the OS's multi-core spec section 4, asks 1.1 and 1.2):
   1. `arch.psci.useSmc(smc: bool)`: the OS hands over the device tree's
      `/psci` `method`, true for "smc". It lowers to `call void
      @lscbare_psci_use_smc(i64)`, with the `bool` zero-extended, a boot
      stub routine that stores 1 or 0 into `psci_conduit`. That replaces
      the stub's guess from the entry level (SMC after an EL2 entry, else
      HVC), for `version` and for the `SYSTEM_OFF` of the exit and panic
      paths.
   2. `arch.psci.version() -> uint64`: `PSCI_VERSION`, function ID
      0x84000000, over that conduit. It lowers to `call i64
      @lscbare_psci_call(i64 2214592512, i64 0, i64 0, i64 0)`. The stub's
      `lscbare_psci_call(fid, a1, a2, a3)` issues `smc #0` or `hvc #0` by
      `psci_conduit` and returns `w0` zero-extended into `x0`, so the value
      is `major << 16 | minor`, and an error code has bit 31 set.
      `startCore`'s `CPU_ON` (item 8) uses the same routine and
      sign-extends its result. `poweroff` keeps its own copy of the branch.
   3. Both are boot-time setup, which `osMain` makes once (the multi-core spec section
      3.1), so `[irq]` code may call neither (Ask 2, section 2.5, items 4.8
      and 5.14). Neither routine is among the IR walk's leaves either.
   4. The OS must hand over the tree's `method` and nothing else. A wrong
      conduit does not return an error: HVC at EL1 with no EL2 is
      UNDEFINED, and after an EL2 entry it traps to EL2, where the stub
      left no vector table. So no test calls the wrong one.
   5. QEMU 8.2.2's `virt` with `-cpu cortex-a72` returns 0x00010001 (PSCI
      1.1) at EL1 over HVC and at an EL2 entry over SMC (measured on a build host).
   6. Tests: `psci_use_smc_and_version_call_the_boot_stub` (the IR calls,
      clang's `bl`s, and the link), the refusal tests of items 2.7.4 and
      6.4, `psci_version_under_qemu` (at EL1 with `useSmc(false)` and at
      an EL2 entry with `useSmc(true)`),
      `use_smc_then_exit_still_powers_off_under_qemu`, and
      `lscbare_psci_use_smc_stores_the_conduit_under_qemu`, which reads the
      stored word through an entry hook at both entries.
8. `arch.smp` (M3 Stage A, step A5; the OS's multi-core spec 3.3
   item 1 and section 4, ask 1.3): start a core and see it come online.
   1. `arch.smp.startCore(target: uint64, index: uint64, word0: uint64,
      word1: uint64) -> int` starts the core whose affinity is `target`
      (`MPIDR_EL1 & 0xff00ffffff`) as dense index `index`, which runs
      osCore with the two words. It lowers to `call i64
      @lscbare_start_core(i64, i64, i64, i64)`, a C function in
      `src/runtime-tasks.c`, and returns PSCI `CPU_ON`'s status,
      sign-extended from 32 bits: 0, or a PSCI error such as -2
      (INVALID_PARAMETERS) or -4 (ALREADY_ON).
      1. `lscbare_start_core`, in order:
         1. It panics on index 0 (the boot core's), on an index of 512 or
            more, and on an index already in use, with a line that names
            the index: ``` startCore: index 0x… is the boot core's ```,
            ``` … is not below 512 ``` and ``` … is already in use ```.
         2. One `stack_allocate` of 64 KiB + 16 KiB + 128 + 64 bytes from
            the task stack arena, laid out by hand from its 16-aligned
            data: the scheduler stack (64 KiB, with the canary 0x5afe_c0de
            in its bottom word), the exception stack (16 KiB), then the
            block, 64-aligned.
         3. It fills every block field: `preempt`, `preempt_count`, `task`,
            `stack_limit` and `worker` 0; `cpu_index`; `exception_stack_top`
            and `exception_stack_limit` (its bottom + 1024); `online` 0;
            `scheduler_stack_top`; `target`; the two OS words; and 0 in the
            reserved bytes.
         4. `lscbare_check_mmu()` (section 2.9 item 4). A nonzero code
            panics with the register's value: ``` startCore: TTBR0_EL1 0x…
            is not lscbare_os_tables ```, ``` startCore: TCR_EL1 0x… is not
            the boot stub's ```, the same for `MAIR_EL1`, or ```
            startCore: SCTLR_EL1 0x… has the MMU off ```.
         5. It holds the index with the sentinel `LSCBARE_CPU_STARTING`
            in `lscbare_cpus[index]` (since step A6, section 2.9 item 7), and
            sets `lscbare_smp_started` (item 5.10), then runs `dsb ishst`,
            so the block, the table entry and the flag all reach memory
            before `CPU_ON`.
         6. `CPU_ON` (0xC4000003) through `lscbare_psci_call`, with
            `lscbare_secondary_entry` as the entry and the block as
            `context_id`. On -2 or -4 it clears `lscbare_cpus[index]` and
            frees the allocation, so the index can be used again. Any other
            result keeps both: the core may still come up (ON_PENDING, -5,
            for one). Then the block goes into `lscbare_cpus[index]` with a
            release store, which pairs with `coreOnline`'s acquire load of
            the entry, so a core that sees the pointer also sees the filled
            block, with `online` 0 until the core sets it.
      2. Why `runtime-tasks.c`: it calls `stack_allocate`,
         `stack_arena_must` and `lsc_stack_free_list`, which are the task
         unit's. The table `lscbare_cpus[512]`, the flag and
         `lscbare_core_online` live in the platform layer,
         `src/runtime-freestanding.c`. Compaction renames
         `lscbare_start_core` in the final IR, as it renames every function
         that the module defines.
      3. The lowering makes the module define `lscbare_os_tables` (R9), as
         `arch.mmu.tables()` does. The secondary entry and
         `lscbare_check_mmu` name the symbol, which the stub declares
         `.weak`, so a program without `startCore` links without the
         tables.
      4. Not callable from `[irq]` code (section 2.5, items 4.8 and 5.15):
         it allocates.
      5. It runs in the 2 KiB helper reserve (`stackReserve`; it was 1 KiB earlier) below its caller's frame.
         Measured on a build host with clang 18: a 64-byte frame, and 400 bytes
         with every call it can make.
   2. `arch.smp.coreOnline(index: uint64) -> bool`: true for index 0;
      false for an index of 512 or more, one with no block, or one held
      during `CPU_ON` (step A6); else an acquire load of the block's
      `online` word, which the started core sets with `stlr` after osCore
      returns (section 2.9 item 3.5). It lowers to `call i64
      @lscbare_core_online(i64)` and an `icmp ne`. `lscbare_core_online` is
      a leaf in `runtime-freestanding.c` with two acquire loads, the table
      entry and then the word. `[irq]` code may call it, `osCore` among
      it: the IR walk lists it among its leaves (section 2.6).
   3. Both need `arch`, and native and node builds refuse them, as they
      refuse every `arch` operation.
   4. Tests in `tests/freestanding_image.rs`, beside those of section 2.9
      item 6:
      1. `smp_cores_come_online_at_el1_and_el2`: at `-smp 2` and `-smp 4`,
         entered at EL1 and at EL2, each core comes online within 1 s of
         the virtual counter; `coreOnline` is true for 0 and false for 512
         and for an index not yet started.
      2. `smp_already_on_and_a_missing_target_give_the_index_back`:
         `startCore(1, 2)` after `startCore(1, 1)` and `startCore(0, 3)`
         return -4 at `-smp 4`, and `startCore(7, 4)` returns -2 at
         `-smp 2`; each index then starts another core.
      3. `smp_start_core_panics_name_the_index_and_the_register`: an index
         in use, 0, 512, no switch to the OS tables, a TCR_EL1 with TBI0
         set, and a MAIR_EL1 with attribute 2 set.
      4. `smp_operations_need_arch_and_take_their_arguments`,
         `smp_operations_are_refused_on_native_and_node`, and
         `smp_start_core_is_refused_in_irq_code_and_core_online_is_not`.
      5. `smp_start_core_defines_the_os_tables_and_core_online_calls_the_platform`
         (the IR), and `smp_start_core_fits_the_helper_reserve` (clang's
         frames).

## Ask 4: MMIO

1. `arch.mmio.read32(addr: uint64) -> uint32`,
   `arch.mmio.write32(addr: uint64, v: uint32)`,
   `arch.mmio.read64(addr: uint64) -> uint64`,
   `arch.mmio.write64(addr: uint64, v: uint64)`. They need `arch` and are
   allowed in `[irq]` code.
2. Each is one inline-assembly instruction with a base register only:

   ```llvm
   %v = call i32 asm sideeffect "ldr ${0:w}, [$1]", "=r,r,~{memory}"(i64 %addr)
   call void asm sideeffect "str ${0:w}, [$1]", "r,r,~{memory}"(i32 %v, i64 %addr)
   %w = call i64 asm sideeffect "ldr $0, [$1]", "=r,r,~{memory}"(i64 %addr)
   call void asm sideeffect "str $0, [$1]", "r,r,~{memory}"(i64 %w, i64 %addr)
   ```

   1. LLVM treats the assembly text as opaque. It cannot fold an offset,
      add a writeback, or merge two accesses into `ldp` or `stp`. The
      address arithmetic stays in separate `add`s.
   2. Linux's `__raw_readl` and `__raw_writel` use the same form for the
      same reason.
3. Why not `load volatile` or `store volatile`. Checked with Apple
   clang 21, `-O2`:
   1. four plain adjacent `i32` loads became `ldp w8, w9, [x0]` and
      `ldp w10, w11, [x0, #8]`;
   2. four `volatile` loads stayed four `ldr`s, with offsets;
   3. a `volatile` store in a counted loop became
      `str w9, [x0], #4`, a post-index writeback. A trapped access of that
      form gives `ESR_EL2.ISV` = 0, and KVM or HVF cannot emulate it.
   4. The inline-assembly form gave `ldr w9, [x0]`, `ldr w8, [x8]`, and so
      on: one instruction per access, base register only, each between
      `//APP` and `//NO_APP` markers in the `-S` output.
4. Ordering: `~{memory}` stops the compiler from moving other memory
   accesses across an MMIO access. The CPU keeps Device-nGnRE accesses to
   one device in program order. Ordering between Normal memory and a device
   (DMA) needs `dsb` or `dmb`; 2c has none (Open question 4). M4 adds
   `arch.barrier` for it ("Ask 4b: barriers (M4)").
5. An unaligned address faults on Device memory. The checker cannot prove
   alignment; the fault goes to `onSync`.
6. The same functions, the four here and M4's four of item 8, are
   LightScript's only raw memory access. M2
   writes its page-table entries into `arch.mmu.tables()` with
   `arch.mmio.write64`. That is correct: one `str` to Normal memory, and
   `lscbare_switch_tables` starts with `dsb ishst`. It is also why step 1
   carries MMIO.
7. **Unverified:** that HVF on Apple silicon reports `ISV` = 1 for these
   forms (m2-boot section 6, item 4.3). QEMU TCG has no stage 2, so CI
   cannot test it. The same holds for item 8's `ldrb`, `strb`, `ldrh` and
   `strh`.
8. M4 (the OS, section 3.4, ask 3): 8- and
   16-bit forms, with the rules of items 1 to 7.
   1. `arch.mmio.read8(addr: uint64) -> uint8`,
      `arch.mmio.write8(addr: uint64, v: uint8)`,
      `arch.mmio.read16(addr: uint64) -> uint16`,
      `arch.mmio.write16(addr: uint64, v: uint16)`. A read's range is the
      whole type, as `read32`'s is. A value of another width gets the
      usual mismatch, such as ``` expected `uint8`, found `uint32` ```
      for a `uint32` to `write8`.
   2. Why: virtio-mmio's device config space has 8- and 16-bit fields, and
      a virtqueue's `idx` fields are 16 bits. A device register takes one
      access of its own width; a wider access, or two narrower ones, is a
      different access to the device.
   3. The IR, one instruction each, base register only:

      ```llvm
      %b = call i8 asm sideeffect "ldrb ${0:w}, [$1]", "=r,r,~{memory}"(i64 %addr)
      call void asm sideeffect "strb ${0:w}, [$1]", "r,r,~{memory}"(i8 %b, i64 %addr)
      %h = call i16 asm sideeffect "ldrh ${0:w}, [$1]", "=r,r,~{memory}"(i64 %addr)
      call void asm sideeffect "strh ${0:w}, [$1]", "r,r,~{memory}"(i16 %h, i64 %addr)
      ```

   4. Checked with clang 18.1.3 on a build host, with the link's flags: `i8` and
      `i16` take a `w` register through `r` and `${0:w}`, and assemble to
      `ldrb w8, [x8]`, `strb w8, [x9]`, `ldrh w8, [x8]` and
      `strh w8, [x9]`. So the operands stay `i8` and `i16`, with no `i32`,
      `trunc` or `zext` around the assembly.
   5. Under QEMU `virt` (TCG), the PL011 takes `write8` to `DR` and
      `read16` of `FR`.

## Ask 4b: barriers (M4)

M4 (the OS, section 3.4, ask 1; Open question
4). The OS's virtio drivers order their ring writes before the notify
write, and the device's ring writes before their reads.

1. Five operations, no arguments, each returns unit:

   | Operation | Instruction | Linux |
   |---|---|---|
   | `arch.barrier.ishst()` | `dmb ishst` | `virtio_wmb` (`virt_wmb`, `smp_wmb`) |
   | `arch.barrier.ishld()` | `dmb ishld` | `virtio_rmb` (`virt_rmb`, `smp_rmb`) |
   | `arch.barrier.ish()` | `dmb ish` | `virtio_mb` (`virt_mb`, `smp_mb`) |
   | `arch.barrier.oshst()` | `dmb oshst` | `dma_wmb`, which `writel` runs before its store |
   | `arch.barrier.oshld()` | `dmb oshld` | `dma_rmb`, which `readl` runs after its load |

   1. The names are the Arm options, so a reader maps each to the Arm
      manual and to Linux at sight.
   2. The virtio rows are Linux's barriers with `weak_barriers`, which
      virtio-mmio sets: `include/linux/virtio_ring.h` picks `virt_*`, and
      `arch/arm64/include/asm/barrier.h` defines `__smp_wmb` as
      `dmb(ishst)`, `__smp_rmb` as `dmb(ishld)` and `__smp_mb` as
      `dmb(ish)`. The same file defines `__dma_wmb` as `dmb(oshst)` and
      `__dma_rmb` as `dmb(oshld)`; `arch/arm64/include/asm/io.h` defines
      `__io_bw()` as `dma_wmb()`.
2. Each is one inline-assembly instruction:

   ```llvm
   call void asm sideeffect "dmb ishst", "~{memory}"()
   ```

   `~{memory}` makes it a compiler barrier too, so LLVM moves no memory
   access across it, as Linux's `dmb(opt)` macro does with its `"memory"`
   clobber.
3. Each needs `arch`, does not wait, and is allowed in `[irq]` code, as the
   MMIO accessors are. Native and node builds refuse them, as they refuse
   every `arch` operation.
4. Any other name is refused as an unknown operation:
   ``` unknown capability operation `arch.barrier.sy` ```. `dsb` and
   `isb` are not in the group; add them when a driver needs one.
5. No `arch.mmio` accessor holds a barrier. Linux's `readl` and `writel`
   do, and its `readl_relaxed` and `writel_relaxed` do not. LightScript's
   accessors are the relaxed forms:
   1. The driver places each barrier where Linux places it, not one per
      register access. For example, Linux's `virtqueue_add` runs
      `virtio_wmb` (`ishst`) before it writes the avail ring's `idx`, and
      the notify `writel` runs `dma_wmb` (`oshst`) before its store.
   2. The GIC paths, which poll and write device registers only, keep their
      cost: one instruction per access, as in 2c. Device-nGnRE accesses to
      one device stay in program order with no barrier (Ask 4, item 4).

## Ask 5: linker placement

1. `lscbare_os_tables`:
   1. Codegen emits it in the IR when the program calls
      `arch.mmu.tables()`:
      `@lscbare_os_tables = dso_local global [36864 x i8] zeroinitializer, align 4096`.
   2. Checked with Apple clang 21: it lands in `.bss` with `.p2align 12`,
      and a `dso_local` symbol is addressed with `adrp` and `add`. Without
      `dso_local`, clang went through the GOT (`adrp x0, :got:...`), which
      would add a `.got` section that `src/aarch64-none.ld` does not place.
   3. The link script needs no change: `.bss` takes `*(.bss .bss.*)`
      (lines 36–42), and program.o links after boot.o (`src/lib.rs`
      lines 274–281). So the tables sit above the boot and exception
      stacks, and a stack overflow, which grows down, does not reach them.
   4. Zeroed by the stub: `zero_bss_loop` (boot stub lines 178–187) clears
      `__bss_start` to `__bss_end`, before `lsc.entry`.
   5. `nm` shows `lscbare_os_tables`, because `finish_freestanding` makes
      it a root of `compact::module`, beside `@lsc.entry`. External linkage
      alone does not keep the name: `compact::module` shortens each live,
      unquoted global that the module defines, unless it is a root or
      `external`, whatever its linkage (the code reviewer and
      the reviewer). Most quoted names, such as
      `@"lsc.onIrq"`, keep theirs. The test
      `the_linked_image_names_lscbare_os_tables` reads the linked ELF's
      symbol table.
2. The size:
   1. 36,864 bytes, one constant, `OS_TABLES_BYTES` in
      `src/codegen/arch.rs`: one level-1 and eight level-2 tables of
      4 KiB (m2-boot section 2.3 item 5). It is lightscript's constant,
      because LightScript has no way for a program to declare a static
      array.
   2. `arch.mmu.tablesSize() -> uint64` returns it, with the single-value
      range 36864..36864, so the OS can check its bound against it at
      compile time.
   3. A different size is a lightscript change (Open question 5).
   4. The budget has no room for level-3 tables: M2 maps 2 MiB blocks.
      M4's W^X at 4 KiB pages needs level-3 tables, so a size change.
3. `arch.mmu.tables() -> uint64`: `ptrtoint ptr @lscbare_os_tables to i64`.
4. `arch.image.start()` and `arch.image.end() -> uint64`:
   `ptrtoint` of `@__image_start` and `@__image_end`, declared
   `external dso_local global i8`. The link script defines both (lines 15
   and 44). `__image_end` comes after `.bss`, so the image covers the
   tables, both stacks and, from M4 ask 2, `lscbare_os_dma`.
   1. Before M4 ask 2, the heap started at `round_up(__image_end, 4096)`.
   2. From M4 ask 2, the device tree's copy starts there, and the heap
      starts at `round_up(copy end, 4096)` (section 2.11). So the first
      page past the image holds the tree that `osMain` gets.
   3. The heap's end is still the end of the first /memory region.
5. `arch.vectors.table()` (Ask 2) lowers the same way, from
   `@lscbare_vectors`.

## Ask 6: device memory (M4 ask 2)

M4 ask 2 (the OS's `specs/m4-virtio.md` section 3.8 and
section 4 item 2; the final shape is item 3 of the project lead's
review). The virtio drivers need RAM that the device reaches by
physical address. That RAM must never move, and must lie outside the heap,
the stack arena and the device tree. The OS's stand-in,
`src/virtio/dma.lsc`, took the last 1 MiB of the first memory region through
`arch.mmio`. That region lies inside the heap, and under Firecracker inside
the tree's 2 MiB. The item numbers below are the brief's; the code cites
them.

1. The pool.
   1. `OS_DMA_BYTES` = 1,048,576, one constant in `src/codegen/arch.rs`,
      shared with `src/check/arch.rs` as `OS_TABLES_BYTES` is.
   2. Codegen emits the pool, and its state, once the program calls an
      `arch.dma` operation other than `size()` (`Module::os_dma`, as
      `os_tables`):

      ```llvm
      @lscbare_os_dma = dso_local global [1048576 x i8] zeroinitializer, align 4096
      @lsc.dma.reserved = internal global i64 0, align 8
      @lsc.dma.runs = internal global i64 0, align 8
      @lsc.dma.ends = internal global [64 x i64] zeroinitializer, align 8
      @lsc.dma.lock = internal global i32 0, align 4
      ```

      1. The pool follows Ask 5 item 1. It is `dso_local`, for
         `adrp`/`add` addressing, and lands in `.bss`, so `zero_bss_loop`
         zeroes it, and every run reads 0 until it is written.
      2. It is a `compact::module` root beside `@lscbare_os_tables`, so
         `nm` shows it. The state's names are compacted.
      3. `__image_end` comes after `.bss`, so the pool is inside the image:
         below the tree's copy and the heap (section 2.11).
   3. `arch.dma.size() -> uint64` is the constant, with the single-value
      range 1048576..1048576, as `tablesSize` has. A program that calls only
      `size()` gets no pool.
2. `arch.dma.reserve(bytes: uint64) -> uint64`.
   1. It takes the next run, `bytes` rounded up to 4 KiB, and returns its
      address, `pool + reserved`. A run is never freed or moved.
   2. At most 64 runs. Three requests are lsc's own panic, each with a line
      that names `arch.dma.reserve` and the bytes asked (item 7): 0 bytes;
      a 65th run; a request larger than what is left. `left` = 1048576 -
      reserved is a multiple of 4 KiB, so a request no larger than it still
      fits once rounded up, and the rounding cannot overflow.
   3. Runs are contiguous from the pool's start, and each starts on 4 KiB.
      So the reserved part is `[pool, pool + reserved)`, and every run
      boundary inside it is a multiple of 4 KiB. `@lsc.dma.ends[i]` is run
      i's end, as an offset in the pool; the copies search it (item 4).
   4. Two cores: the runtime's existing spin lock, `lsc_lock` and
      `lsc_unlock` (`runtime/heap.lsc`), on `@lsc.dma.lock`. The task runtime
      takes the same lock for its stack arena (`stack_lock`,
      `src/runtime-tasks.c`), and the I/O runtime for `io_guard`.
      1. The holder checks the count, loads `reserved`, checks the room,
         stores the run's end into `ends` and the new count, then stores the
         new `reserved` with `release`, and unlocks.
      2. The accessors and the copies load `reserved` with `acquire`. So a
         core that sees a run in `reserved` sees its end in `ends` too.
      3. No call or safe point lies between the lock and the unlock, so the
         holder never yields. A panic inside unlocks first.
      4. Why not a compare-and-swap loop: one lock covers the three words
         (`reserved`, `runs`, `ends`); a CAS covers one.
   5. Not allowed in `[irq]` code: it takes a lock (section 2.5 item 4.8).
3. Accessors: `arch.dma.read8/read16/read32/read64(addr: uint64)` and
   `write8/write16/write32/write64(addr: uint64, v: uintN)`.
   1. Each is one access of its width, in MMIO's own inline-assembly forms
      (Ask 4, items 2 and 8.3): `sideeffect`, `~{memory}`, a base register
      only. `src/codegen/arch.rs` shares `load_asm` and `store_asm` between
      the two groups.
   2. Before the access, one check: `addr` is a multiple of the width, and
      `addr - pool < reserved`, unsigned. An address below the pool wraps to
      a large offset, and fails too. Either failure is lsc's own panic, with
      a line that names the operation and the address (item 7).
   3. Why one check is enough: the reserved part is `[pool, pool +
      reserved)`, and every run boundary in it is a multiple of 4 KiB (item
      2.3). An access of 8 bytes or less at a multiple of its own width never
      crosses a multiple of 8. So it lies inside one run.
   4. Result ranges: the width's full range. A value of another width gets
      the usual mismatch, such as ``` expected `uint8`, found `uint32` ```.
   5. Allowed in `[irq]` code, as `arch.mmio`'s accessors are. Each is one
      atomic load, a compare and one access, and at worst
      `lscbare_panic_regs`, a runtime leaf (section 2.6 item 6). No lock and
      no allocation.
   6. The IR of `read16`, with the names before compaction; `%addr` is the
      address. `read8` and `write8` have no alignment test.

      ```llvm
      %pool = ptrtoint ptr @lscbare_os_dma to i64
      %offset = sub i64 %addr, %pool
      %reserved = load atomic i64, ptr @lsc.dma.reserved acquire, align 8
      %inside = icmp ult i64 %offset, %reserved
      %low = and i64 %addr, 1
      %aligned = icmp eq i64 %low, 0
      %ok = and i1 %inside, %aligned
      br i1 %ok, label %good, label %bad
      bad:
        br i1 %aligned, label %outside, label %misaligned
      ; each: call void @lscbare_panic_regs(ptr @text, i64 1, i64 %addr, i64 0, i64 0, i64 0)
      ;       unreachable
      good:
        %v = call i16 asm sideeffect "ldrh ${0:w}, [$1]", "=r,r,~{memory}"(i64 %addr)
      ```

   7. Assembled by clang 18.1.3 on a build host with the link's flags (test 26). x10
      is the pool, and x9 is `&reserved`:

      | Operation | Check | Access |
      |---|---|---|
      | `read8` | `ldar x8, [x9]`; `cmp x11, x8`; `b.hs` | `ldrb w11, [x2]` |
      | `write8` | `ldar x12, [x9]`; `sub x13, x8, x10`; `cmp x13, x12`; `b.hs` | `strb w11, [x8]` |
      | `read16` | `ldar x11, [x9]`; `tbnz w8, #0`; `sub x12, x8, x10`; `cmp x12, x11`; `b.hs` | `ldrh w11, [x8]` |
      | `write16` | `ldar x12, [x9]`; `tbnz w8, #0`; `sub x13, x8, x10`; `cmp x13, x12`; `b.hs` | `strh w11, [x8]` |
      | `read32` | `ldar x12, [x9]`; `ands x11, x8, #0x3`; `b.ne`; `sub x13, x8, x10`; `cmp x13, x12`; `b.hs` | `ldr w11, [x8]` |
      | `write32` | `ldar x13, [x9]`; `ands x12, x8, #0x3`; `b.ne`; `sub x14, x8, x10`; `cmp x14, x13`; `b.hs` | `str w11, [x8]` |
      | `read64` | `ldar x12, [x9]`; `ands x11, x8, #0x7`; `b.ne`; `sub x13, x8, x10`; `cmp x13, x12`; `b.hs` | `ldr x8, [x8]` |
      | `write64` | `ldar x11, [x9]`; `ands x9, x2, #0x7`; `b.ne`; `sub x10, x2, x10`; `cmp x10, x11`; `b.hs` | `str x8, [x2]` |

      `read8`'s offset is a constant there (`x11`, the first run's offset),
      since the test reads the run's own address.
4. Copies: `arch.dma.copyIn(addr: uint64, length: int) -> Bytes` and
   `arch.dma.copyOut(addr: uint64, b: Bytes)`.
   1. The copy is whole bytes, by the runtime, not a LightScript loop:
      1. `copyIn`: `call %lsc.seq @lsc.string(ptr %addr, i64 %length)`.
         `lsc.string` (`runtime/sequences.lsc`) allocates a `Bytes` of
         exactly `length` and copies with `rt.copy`.
      2. `copyOut`: `call void @llvm.memcpy.p0.p0.i64(ptr %addr, ptr %data,
         i64 %length, i1 false)`, then the drop of `b`. With a length known
         only at run time, LLVM calls `memcpy`.
      3. Both reach `memcpy` in `src/runtime-freestanding.c`, a byte loop.
         The OS's prototype copied words and lost a frame's last 2
         bytes; test 33 copies 1,514 bytes, and also 1, 7 and 9.
   2. `[addr, addr + length)` must lie inside one run. The check
      (`dma_run`), before the copy:
      1. `length >= 0`;
      2. `addr - pool < reserved`;
      3. the run is the first i with `ends[i] > addr - pool`;
      4. `length <= ends[i] - (addr - pool)`.
      5. The search ends at that run: the acquire load of `reserved` sees
         the end of the run that reaches it, and every earlier end, and the
         offset is below `reserved`.
      6. A failure is lsc's own panic, with a line that names the
         operation, the address and the length (item 7).
   3. Neither is allowed in `[irq]` code:
      1. `copyIn` allocates.
      2. `copyOut` allocates nothing and takes no lock itself. But it takes
         a `Bytes`, a managed value that `[irq]` code cannot hold (section
         2.5 item 4.1). Its drop of `b` calls `lsc.release`, whose drain
         can reach `freeBatch` and the allocator's lock
         (`runtime/heap.lsc`). So it is refused by name, with a message that
         points at the accessors.
5. Where the code lives: LLVM IR, emitted by `src/codegen/arch.rs`. No new
   C and no runtime unit.
   1. The checks stay inline in the caller. So an `[irq]` caller's
      call-graph walk sees only `lscbare_panic_regs`, a runtime leaf.
   2. The freestanding runtime units are a fixed list, linked into every
      image. A unit would add its code to every image.
   3. The copies reuse what the runtime already has: `lsc.string`,
      `lsc.data` and `memcpy`.
6. The tree move, in the stub (details and the x20 audit in section 2.11):
   1. After step 4's /memory walk and before the heap hand-over, the stub
      copies the tree's `totalsize` bytes to `round_up(__image_end, 4096)`.
      Then x20 holds the copy's address, and the heap starts at
      `round_up(copy end, 4096)`.
   2. If the target is above the source, the copy runs backward, so an
      overlapping tree is copied whole.
   3. A copy past the end of /memory is the stub's panic: `bare-metal:
      panic no room for the device tree after the image`.
   4. `osMain` gets the copy's address. The register comment at the top of
      the stub says so.
   5. No x20 use after the move reads the old tree.
   6. So the heap, the stack arena and every `arch.dma` run lie outside the
      tree.
7. Panics, all lsc's own, through `lscbare_panic_regs`: `bare-metal: panic
   <line>`, then `bare-metal: exit 101`. Each value prints as `0x` and 16
   hex digits. The lines, as QEMU printed them in test 34:
   1. `arch.dma.reserve: 0x0000000000000000 bytes: a run needs at least one byte`
   2. `arch.dma.reserve: 0x0000000000000001 bytes: all 64 runs are taken`
   3. `arch.dma.reserve: 0x0000000000100000 bytes: past the pool's end, with 0x00000000000ff000 bytes left`
   4. `arch.dma.read16: address 0x000000004022e001 is not a multiple of 2`
   5. `arch.dma.read32: address 0x000000004022f000 is outside the reserved runs`
   6. `arch.dma.copyIn: address 0x000000004022ffa0 length 0x00000000000000c8: the bytes cross the end of their run`
   7. `arch.dma.copyIn: address 0x000000004022e000 length 0xffffffffffffffff: the length is negative`
   8. The other accessors and `copyOut` print the same lines with their
      own names. A copy whose address is outside every run prints
      `...: the address is outside the reserved runs`.
8. lsc2 stood aside at every `arch.<group>.<op>`, as it did for
   `arch.barrier`, until unit U4a (Nov 10, 2026): its checker now
   types each operation as src/check/arch.rs does
   (compiler/lsc2/typer_operations.lsc, `archOperation`), and its
   `[irq]` check refuses the same thirteen (compiler/lsc2/irq.lsc,
   `irqArchRefusal`). tests/lsc2_arch_check.rs holds both to the Rust
   lsc's messages through the `lsc` under test. Unit U4 builds them for
   `--target aarch64-none` (compiler/lsc2/lower_arch.lsc): the pool and
   its accessors, `reserve` and the copies' check are LightScript
   functions of runtime/freestanding.lsc (`lscbare_dma_*`), with these
   semantics and messages, which take the pool's address and their panic
   texts from the caller; tests/lsc2_freestanding.rs boots them.

## Interaction with the 2b scheduler

1. `scheduler_lock` (`src/runtime-tasks.c` lines 358–368) masks `DAIF.I`
   and nests. No change.
   1. An IRQ never runs inside the scheduler's queue work.
   2. 2c's handlers never take the lock: no LightScript operation reaches
      `lsc_task_wake`. The nesting stays ready for a later device handler
      that wakes a task.
2. The swap, with IRQs unmasked:
   1. `lsc_scheduler_run` unlocks at line 833 and swaps at line 834 (lines
      857 and 858 at step 5, after Open question 2's store at line 856).
      After `arch.irq.enable()`, the swap runs with IRQs unmasked, as the
      2b doc expects.
   2. An IRQ in the middle of `lsc_context_swap`
      (`src/runtime-context-none-aarch64.S` lines 12–31): entry saves
      whatever `SP_EL0` holds, the handler runs on `SP_EL1`, and `eret`
      restores every register. The handler never reads or writes memory
      through `SP_EL0`, so a half-switched stack is safe.
   3. An IRQ while the worker loop runs between tasks (`cpu->task` = 0,
      lines 835–841; 859–865 at step 5): the same. A request then stays set
      until the next dispatch, which clears it (Open question 2, built in
      step 5).
3. `DAIF` across the worker loop: each outermost `scheduler_lock` saves the
   current `DAIF` (line 364) and `scheduler_unlock` restores it (line 367).
   So after a task unmasks IRQs, the worker loop restores "unmasked" at
   each unlock. No change.
4. The idle loop and `wfi` (lines 816–826; 834–844 at step 5): it runs
   only when `external_pending > 0`. Only `lsc_task_park` (action 5) and
   `lsc_scheduler_activity` raise it, and no freestanding program reaches
   either. 2c adds no operation that raises it. So the idle loop stays
   unreachable in 2c, and the deadlock panic stays as in 2b. The first
   device wait (M4) reaches it. Its sequence already handles a pending IRQ:
   `wfi` with `DAIF.I` set, then `daifclr`, `isb`, `daifset`.
5. An IRQ on the exception stack cannot happen: entry sets `PSTATE.I`, and
   `[irq]` code cannot call `arch.irq.enable()`. A synchronous exception in
   a handler enters the SP_ELx group and panics as vector 4. `PSTATE.A` is
   set during a handler, so an SError waits until `eret`.
6. An IRQ during `lscbare_safe_point`: the acquire swap clears the word
   first, so a request that arrives after the swap stays set for the next
   safe point. No change.
7. An IRQ while a task holds a runtime spinlock (allocator, `stack_lock`,
   a channel lock): `[irq]` code allocates nothing, calls no checked entry
   and takes no lock, so it never waits on one.
8. M3 notes, not built in 2c: per-core exception stacks (the
   `exception_stack_top` field at offset 48 then replaces the
   `__exception_stack_top` symbol in the panic paths; M3 Stage A's block v2
   does so in `lscbare_vector_panic`, with the symbol kept while
   `TPIDR_EL1` is 0), per-core
   `scheduler_depth` and `scheduler_daif`, an atomic `preempt_count`, and
   `tlbi vmalle1is` in `lscbare_switch_tables` (Ask 3, item 5.9). The
   tables are shared by every core, so the broadcast form is needed as soon
   as a table can change with a second core running; M3 Stage A refuses
   `switchTables` from then on instead (Ask 3, items 5.9.1 and 5.10).
9. Outside 2c: the OS's `specs/image-format.md`, section 5
   item 2.4, still says the boot stack "becomes the boot core's first task
   stack". 2b ruling 9 kept the boot stack as the scheduler's stack and
   asked the OS project to amend that line.

## Tests to add

Each QEMU test boots through `tests/freestanding_image.rs` (`run_qemu`,
lines 144–197, `-cpu cortex-a72 -m 256M`). Tests that use the GIC pass
`virt,gic-version=3`: QEMU `virt` defaults to a GICv2. **Unverified** when
written: each program was written by hand and had not passed `lsc check`;
the GICv3 addresses below are QEMU `virt`'s `base_memmap` as remembered,
not read. Step 5 added tests 15 to 17 to
`tests/freestanding_image.rs`: `an_irq_with_no_on_irq_panics_with_vector_1`,
`the_virtual_timer_preempts_a_spinning_task` and
`irq_disable_holds_the_tick_until_enable`. Test 16's program builds as
written, with no change, and its GICv3 addresses and steps work under QEMU
`virt,gic-version=3` in all three.

1. `arch_and_irq_are_refused_on_native_and_node` (no QEMU): `lsc build` and
   `lsc build --target node` of a `main[arch]` and of an `fn f[irq]()` fail
   with the messages of "The `arch` and `irq` capabilities", item 5.3.
   `lsc check` of the same sources succeeds.
2. `os_main_takes_log_task_and_arch` (no QEMU): replaces
   `os_main_takes_log_and_task_but_no_other_capability` (lines 889–899).
   `osMain[log, task, arch]` builds; `osMain[irq]` gets the new shape
   message.
3. `irq_subset_refusals` (no QEMU, unit tests in `src/check/irq.rs`): one
   source per message of Ask 2, section 2.5, item 5, and one for
   `arch.preempt.request()` in `osMain`
   (``` `arch.preempt.request` needs `irq`; `osMain` does not hold it ```).
   1. It includes an enum `==` case and an enum `!=` case, on a
      payload-free `Mode` (message 13). If a `match` arm on a struct or
      enum value takes the walk, it includes that case too; step 3 reads
      the `match` lowering to decide.
   2. It includes a service method that declares `irq` (section 2.5,
      item 2.6).
   3. It includes an enum with a `String` variant as a local, refused as
      an allocation by `ownership::managed`.
4. `handler_shapes_are_checked` (no QEMU): `onIrq` that is not `pub`, that
   lacks `irq`, that takes an `int`, or that returns a value: each gets the
   shape message.
5. `irq_functions_have_no_safe_point_and_no_checked_entry` (IR): in the IR of
   the timer program (item 16), the body of `onIrq` and of each `[irq]`
   helper has no `@"lsc.safe_point"` call and no `@lsc_stack_fits` call;
   `osMain` has both; `@lscbare_on_irq` is defined and not `internal`.
   1. It walks the IR call graph from the three `lscbare_on_*` thunks, as
      the build check of section 2.6 item 6 does, and finds no target
      outside that item's allowed list.
   2. It feeds the build check a hand-made module in which an `[irq]`
      function calls `@"lsc.eq.Mode"`, and expects the internal error with
      the path named.
6. `sysreg_writes_end_in_isb_where_asked` (IR): the assembly string of each
   write to `VBAR_EL1`, `SCTLR_EL1` and the five writable `ICC_*`
   registers ends in `isb`; the other writes do not.
7. `mmio_accessors_keep_their_instruction_form` (clang `-S`, no QEMU): a
   program with four `read32`s of adjacent addresses and a `write64` in a
   counted loop. The test compiles its IR with the test's clang and the
   link's flags, then checks that each `//APP` block of an MMIO access is
   one line, `ldr` or `str`, `w` or `x` register, `[x<n>]`, and that no
   `ldp`, `stp`, `]!` or `], #` appears in those blocks. This is the same
   approach as `print_needs_no_more_than_its_stated_stack` (lines 840–885).
8. `irq_code_fits_the_exception_stack` (clang remarks, no QEMU): with the
   `frames` and `deepest` helpers of the print test, the deepest path from
   `lscbare_on_irq` in the timer program, plus the 272-byte frame, is at
   most 16,384 bytes. The stub's `uart_*` routines count 48 bytes each
   (lines 614–616, 711–713).
   1. Only `uart_puthex` and `uart_putdec` take 48 bytes
      (`sub sp, sp, #48`); `uart_puts` and `uart_putc` use no stack. The
      path reaches the stub through `lscbare_panic`, whose `panic` calls
      `uart_putdec`, so the test counts it 48 bytes.
   2. Step 5 measured 352 bytes, 624 with the frame:
      `lscbare_on_irq` 16 (clang inlines `onIrq` into it),
      `lscbare_panic_regs` 288, `lscbare_panic` 48.
9. `sysregs_read_under_qemu` (QEMU, `virt,gic-version=3`): `osMain[log,
   arch]` prints `cntfrq ok` if `readCntfrqEl0() > 0`, writes `1` to
   `ICC_SRE_EL1`, and prints the low bit it reads back. It records two of
   m2-boot's open items (section 6, items 4.1 and 4.2) on the CI box.
10. `mmio_writes_the_pl011` (QEMU, `virt`): `osMain[arch]` polls PL011 `FR`
    (`0x0900_0018`, bit 5) with `read32` and writes each byte of `mmio\n` to
    `DR` (`0x0900_0000`) with `write32`. Expect `mmio\nbare-metal: exit 0`.
11. `os_tables_are_zeroed_aligned_and_inside_the_image` (QEMU): prints `ok`
    if `tables() % 4096 == 0`, `tablesSize() == 36864`,
    `image.start() == 0x4020_0000`,
    `image.start() <= tables()`, `tables() + tablesSize() <= image.end()`,
    and all 4,608 words read 0 with `read64`.
12. `switch_tables_keeps_running_and_unmaps_the_rest` (QEMU, step 2, the
    stub's vectors): `osMain[log, arch]` writes two level-1 block entries
    into `tables()` (`0x0` as Device with PXN and UXN set, `0x4000_0000`
    as Normal, the stub's `MAIR_EL1` indexes), calls
    `switchTables(tables(), readTcrEl1())`, prints `switched`, then reads
    `0x8000_0000`. Expect `switched`, then the stub's line
    `bare-metal: exception esr=0x…05 elr=0x… far=0x0000000080000000`, then
    `bare-metal: exit 101`.
    1. The test checks the substrings `05 elr=0x` and
       `far=0x0000000080000000`. ESR bits 5:0 = `0b000101` is a level-1
       translation fault, and bits 6 to 8 are 0 for a read.
    2. Why the ESR check: under the stub's map that address is mapped
       Device, and QEMU may raise an external abort for an address with no
       device. Only a translation fault proves the switch (m2-boot section
       2.3 item 7 makes the same point).
13. `on_sync_prints_the_fault` (QEMU, step 4): test 12 with the new table
    installed and `onSync[irq, arch]` calling
    `arch.panicRegs("exception ESR={} ELR={} FAR={}", esr, elr, far)`.
    Expect `bare-metal: panic exception ESR=0x`, `05 ELR=0x` and
    `FAR=0x0000000080000000`, then `bare-metal: exit 101`. **Unverified:**
    the full ESR (expected `0x96000005`: data abort at the current EL, IL
    set, level-1 translation fault), so the test checks only the low byte.
    1. As built in step 4, which does not have step 2's `switchTables`:
       `osMain` reads `0x80_0000_0000`, past the stub's 39-bit map
       (`T0SZ` = 25), a level 0 translation fault under the stub's own
       table. The test checks `04 ELR=0x` and `FAR=0x0000008000000000`.
    2. QEMU `virt` (TCG) printed `bare-metal: panic exception
       ESR=0x0000000096000004 ELR=0x00000000402043f4
       FAR=0x0000008000000000`. QEMU sets no `ISV` for a stage 1 fault.
14. `a_fault_inside_a_handler_panics_with_vector_4` (QEMU, step 4): test 13,
    where `onSync` reads the same address again. The second fault is taken
    with `SPSel` = 1. Expect `bare-metal: panic vector 4 ESR=` and exit
    101. QEMU printed `bare-metal: panic vector 4 ESR=0x0000000096000004
    ELR=0x000000004020496c FAR=0x0000008000000000`.
15. `an_irq_with_no_on_irq_panics_with_vector_1` (QEMU, step 5): the GIC and
    timer setup of test 16, and no `onIrq`. Expect
    `bare-metal: panic vector 1 ELR=0x`, no `ESR=` or `FAR=`, and exit
    101. Before section 2.1 item 5.2 dropped them, QEMU printed
    `bare-metal: panic vector 1 ESR=0x0000000000000000
    ELR=0x00000000402043e0 FAR=0x0000000000000000`: an IRQ does not
    write `ESR_EL1` or `FAR_EL1`.
16. `the_virtual_timer_preempts_a_spinning_task` (QEMU, step 5,
    `virt,gic-version=3`). The end-to-end test of asks 1 and 2: the
    virtual timer's IRQ preempts a spinning task, and the handler counts
    ticks.

    ```
    fn ticker[log]():
      print("tick")

    fn startGic[arch]():
      gicd_ctlr: uint64 = 0x0800_0000
      gicr_waker: uint64 = 0x080a_0014
      arch.mmio.write32(gicd_ctlr, 0x12)               // ARE_NS, EnableGrp1NS
      let busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)   // RWP
      while busy != 0:
        now busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)
      arch.mmio.write32(gicr_waker, 0)                 // ProcessorSleep = 0
      let asleep = arch.mmio.read32(gicr_waker).bitAnd(4)   // ChildrenAsleep
      while asleep != 0:
        now asleep = arch.mmio.read32(gicr_waker).bitAnd(4)
      arch.mmio.write32(0x080b_0080, 0x0800_0000)      // GICR_IGROUPR0: INTID 27 in group 1
      arch.mmio.write32(0x080b_0418, 0x8000_0000)      // GICR_IPRIORITYR6: INTID 27 at 0x80
      arch.mmio.write32(0x080b_0100, 0x0800_0000)      // GICR_ISENABLER0: enable INTID 27
      arch.sysreg.writeIccSreEl1(1)
      arch.sysreg.writeIccCtlrEl1(0)                   // EOImode = 0: EOI also deactivates
      arch.sysreg.writeIccPmrEl1(0xff)
      arch.sysreg.writeIccIgrpen1El1(1)

    pub fn onIrq[irq, arch](frame: uint64):
      id = arch.sysreg.readIccIar1El1().bitAnd(0xff_ffff)
      if id == 27:
        arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)
        arch.preempt.request()
        arch.sysreg.writeIccEoir1El1(id)
      elif id < 1020:
        arch.panicRegs("unexpected irq {}", id)

    pub fn osMain[log, task, arch](deviceTree: int) -> int:
      arch.sysreg.writeVbarEl1(arch.vectors.table())
      startGic()
      arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)
      arch.sysreg.writeCntvCtlEl0(1)
      t = task ticker()
      arch.irq.enable()
      let spins = 0
      while arch.preempt.count() < 100:
        now spins = spins.add(1, saturate)
      print("spun")
      print("ticks ok")
      <= t
      return 0
    ```

    1. Expect `tick\nspun\nticks ok\nbare-metal: exit 0`.
    2. Without the timer, the ticker runs only when `osMain` waits for it,
       so the output would be `spun\nticks ok\ntick` (2b test 8 shows the
       same order in its normal build). `tick` first proves that a timer
       IRQ set the preempt word and the loop-head safe point yielded.
    3. 100 ticks at 10 ms is about 1 s of guest time; the harness allows
       20 s (lines 235–239; `boot_image`, line 292 at step 5). Step 5's
       boot and exit took 1.1 s on the build box.
    4. The GIC steps are m2-boot section 2.4 item 1. The redistributor's
       SGI frame is at its base + 64 KiB (item 1.6 there).
    5. An unknown ID panics with `bare-metal: panic unexpected irq 0x…`:
       `arch.panicRegs` prints each value in hex, where m2-boot section
       2.4 item 4 shows `<id>` (the code reviewer).
17. `irq_disable_holds_the_tick_until_enable` (QEMU, step 5): test 16 without
    the ticker. After the count reaches 3, `osMain` calls
    `arch.irq.disable()`, saves the count, spins 10,000,000 iterations,
    prints `held` if the count did not change, calls `arch.irq.enable()`,
    spins until the count grows, and prints `resumed`. Expect
    `held\nresumed\nbare-metal: exit 0`.
18. Not tested: an SError. QEMU `virt` gives no simple way to raise one.
    `el1t_serror` shares `el1t_sync`'s code, which test 13 covers.

M4 adds tests 19 to 25 for Ask 4, item 8, and Ask 4b.
Tests 19 to 21 compile the IR with the test's clang and the link's flags, as
test 7 does, and read each `//APP` block.

19. `mmio_8_and_16_bit_accessors_are_one_ldrb_strb_ldrh_strh_each` (clang
    `-S`, no QEMU): `read8`, `write8`, `read16` and `write16`, each once at
    a distinct address. The IR holds one `i8` or `i16` inline assembly per
    call, and the assembly holds exactly one block each of
    `ldrb w<n>, [x<m>]`, `strb w<n>, [x<m>]`, `ldrh w<n>, [x<m>]` and
    `strh w<n>, [x<m>]`: one instruction, base register only. On a build host with clang 18.1.3: `ldrb w8, [x8]`, `strb w8, [x9]`, `ldrh w8, [x8]`,
    `strh w8, [x9]`.
20. `barriers_are_one_dmb_each` (clang `-S`, no QEMU): the five barriers,
    each once. The IR holds the five `dmb` inline assemblies, each with
    `~{memory}`, and the assembly holds one block each, in order:
    `dmb ishst`, `dmb ishld`, `dmb ish`, `dmb oshst`, `dmb oshld`.
21. `a_barrier_stays_between_the_writes_it_orders` (clang `-S`, no QEMU):
    `write32`, `arch.barrier.ishst()`, `write32`. The IR and the assembly
    both keep the order `str`, `dmb ishst`, `str`.
22. `mmio_8_16_and_barriers_need_arch_and_take_their_arguments` (no QEMU):
    each of the nine operations in a helper without `arch` gets
    ``` `arch.mmio.read8` needs `arch`; `helper` does not hold it ```, and
    the same for the others; `arch.barrier.sy()` gets
    ``` unknown capability operation `arch.barrier.sy` ```; `read8()`,
    `write16(addr)` and `ishst(1)` get the arity message, such as
    ``` `arch.barrier.ishst` takes 0 arguments, found 1 ```; a `uint32` to
    `write8` gets ``` expected `uint8`, found `uint32` ```, and to `write16`
    ``` expected `uint16`, found `uint32` ```.
23. `mmio_8_16_and_barriers_are_refused_on_native_and_node` (no QEMU): as
    test 1, for a function that calls all nine.
24. `mmio_8_16_and_barriers_are_allowed_in_irq_code` (IR): an `onIrq` that
    calls all nine builds, and its definition holds each one's assembly.
25. `mmio_8_and_16_bit_accessors_under_qemu` (QEMU, `virt`): writes each
    byte of `mmio8\n` to the PL011 `DR` with `write8`, polling `FR` (bit 5)
    with `read16`. Then a round trip in `arch.mmu.tables()`, which the stub
    zeroes: `write8` 0x11 at +0 and 0x22 at +1, `write16` 0x4433 at +2,
    `arch.barrier.ish()`, then `read32` at +0 is 0x4433_2211, `read8` at +1
    is 0x22 and `read16` at +2 is 0x4433. Expect
    `mmio8\nmmio816 ok\nbare-metal: exit 0`.

M4 ask 2 adds tests 26 to 36 for Ask 6 and section 2.11.
Test 26 reads the `//APP` blocks as tests 19 to 21 do. Tests 33 to 36 boot
QEMU `virt`; tests 26 to 32 and the link steps of 33 to 36 run without it.

26. `dma_accessors_are_one_access_of_their_width_each` (clang `-S`, no
    QEMU): the eight accessors, each once, in one run. The IR holds one
    inline assembly per call, in `arch.mmio`'s form. The assembly holds
    eight `//APP` blocks of one instruction each, on a base register:
    `ldrb w`, `strb w`, `ldrh w`, `strh w`, `ldr w`, `str w`, `ldr x`,
    `str x`. The table in Ask 6 item 3.7 is its output on a build host.
27. `the_linked_image_names_lscbare_os_dma_in_bss` (link, no QEMU): the
    linked ELF's symbol table names `lscbare_os_dma`, 1,048,576 bytes, at a
    multiple of 4096, in `.bss` (`SHT_NOBITS`).
28. `os_dma_is_emitted_only_for_a_program_that_uses_the_pool` (link, no
    QEMU): a program with no `arch.dma` call, and one that calls only
    `size()`, has no `lscbare_os_dma`, no `[1048576 x i8]` and no
    `lsc.dma.` state, in the IR or the ELF.
29. `dma_operations_need_arch_and_take_their_arguments` (no QEMU):
    1. Each of the twelve operations in a helper without `arch` gets
       ``` `arch.dma.read8` needs `arch`; `helper` does not hold it ```, and
       the same for the others.
    2. `arch.dma.free(...)` gets
       ``` unknown capability operation `arch.dma.free` ```.
    3. A wrong count gets the arity message, such as
       ``` `arch.dma.copyOut` takes 2 arguments, found 3 ```.
    4. A wrong type gets the usual mismatch: a `uint32` to `write8`,
       `write16` and `write64`, and as an address or a size; a `uint64` to
       `write32` and as `copyIn`'s length; a `String` to `copyOut`
       (``` expected `Bytes`, found `String` ```).
    5. The reads fit their width's type, and `size()` fits
       `uint64 in 1048576..1048576`. `uint64 in 0..1048575` gets
       ``` cannot prove that the value fits in `uint64 in 0..1048575`: it is in 1048576..1048576 ```.
30. `dma_operations_are_refused_on_native_and_node` (no QEMU): as test 1,
    for a function that calls all twelve.
31. `dma_accessors_are_allowed_in_irq_code` (IR): an `onIrq` that calls
    `size()` and the eight accessors builds. Its definition holds each
    access's assembly, the pool's `ptrtoint`, the `acquire` load, and
    calls nothing but the panics.
32. `dma_reserve_and_copies_are_refused_in_irq_code` (no QEMU): `reserve`,
    `copyIn` and `copyOut` in `onIrq` get section 2.5 item 5's messages 16
    and 17.
33. `dma_runs_round_trip_and_copy_under_qemu` (QEMU, `virt`):
    1. `reserve(100)` and then `reserve(5000)` give the pool's address,
       as the ELF names it, and that address + 4096. Both lie inside the
       image, and all 12,288 reserved bytes read 0.
    2. A round trip of each width, then `read64` over the four writes is
       0xdead_beef_beef_005a.
    3. `copyOut` of a 1,514-byte pattern and `copyIn` of the same bytes
       give it back, its last two bytes (91 and 98) included. The byte
       after it still reads 0. The same for lengths 1, 7 and 9.
    4. Expect `runs <pool> <pool + 4096>\ndma ok\nbare-metal: exit 0`.
34. `dma_refusals_panic_with_the_operation_and_the_address` (QEMU, `virt`):
    seven boots. Each first reserves 100 bytes and prints `run <address>`,
    then makes one refused call. Expect that line, then `bare-metal: panic`
    with the matching line of Ask 6 item 7, then `bare-metal: exit 101`:
    1. `read16` at the run + 1;
    2. `read32` at the run + 4096, past the reserved part;
    3. a second `reserve(100)`, then `copyIn` of 200 bytes at the run +
       4000, which crosses into the second run;
    4. `reserve(1048576)` with 4,096 bytes taken;
    5. 64 runs, then a 65th `reserve(1)`;
    6. `reserve(0)`;
    7. `copyIn` with length -1.
35. `the_device_tree_moves_to_the_first_page_past_the_image_under_qemu`
    (QEMU, `virt` and `virt,virtualization=on`): `osMain`'s argument is
    `round_up(arch.image.end(), 4096)`, and its first four bytes, read
    with `arch.mmio.read8`, are 0xd00dfeed, big-endian. Expect
    `tree ok\nbare-metal: exit 0` at EL1 and at EL2.
36. `the_heap_starts_past_the_device_tree_copy_under_qemu` (QEMU, `virt`):
    an IR hook in place of `lsc.entry` reads the copy's `totalsize` and
    `lscbare_heap_base` before any allocation. Expect
    `bare-metal: exit 42`: the heap starts at `round_up(copy + totalsize,
    4096)`. A mismatch exits 43.

## Order of work

Each step is one PR. Sizes are rough, in changed lines with tests.

1. **The `arch` capability, the register accessors and MMIO (M, about
   400).** Asks 3.1, 3.2 and 4. The capability names, `Operation::Arch`, the
   `arch.<group>.<op>` dispatch, the 25 register functions,
   `arch.irq.enable` and `disable`, the four MMIO functions,
   `src/codegen/arch.rs`, `osMain[log, task, arch]`, the native and node
   refusals (service methods included). Tests 1, 2 (without `irq`), 6, 7,
   9 and 10.
2. **Page-table placement and the table switch (S, about 220).** Needs
   step 1. Asks 3.3 and 5. `lscbare_os_tables`, `arch.mmu.tables` and
   `tablesSize`, `arch.image.start` and `end`, `lscbare_switch_tables` with
   its `tcr` check.
   Tests 11 and 12. The OS can start m2-boot section 2.3 here.
3. **`[irq]`: the subset checker and its codegen (L, about 600).** Needs
   step 1, not step 2; it can run beside step 2. The `irq` capability,
   `src/check/irq.rs`, the handler shapes, `Module::irq_body`, no safe
   points in `[irq]` functions, the refusal of walked compares, the
   exception-stack bound (section 2.6 item 7), and the IR call-graph check
   (section 2.6 item 6), rooted at every `[irq]` function until step 4
   adds the thunks as its roots. Until then the `[irq]` functions are also
   roots of `compact::module`, beside `@lsc.entry`: nothing calls them, so
   the compaction would delete them. Tests 2 (with `irq`), 3, 4 and 5.
4. **The vector table, the entry code and `arch.panicRegs` (M, about
   400).** Needs step 3. Ask 2. `lscbare_vectors`, `SAVE_FRAME`, the three
   live paths, `lscbare_exception_return`, `lscbare_vector_panic`, the weak
   defaults, the handler thunks, `arch.vectors.table`, `arch.panicRegs` and
   `lscbare_panic_regs`, `DAIF` masked in `panic` and after `lsc.entry`.
   Tests 13 and 14. The OS can do m2-boot section 2.2 here.
5. **The preemption flag and the timer (M, about 350).** Needs step 4.
   Ask 1. `arch.preempt.request` and `count`, and the change of Open
   question 2 if accepted (then `runtime-tasks-none-aarch64.ll` is
   regenerated with `tools/generate-runtime.lsc task`). Tests 8, 15, 16 and
   17. The OS can do m2-boot section 2.4 here. Built: Open question 2
   was accepted, and the regeneration changed one line of the `.ll`.

## Open questions

1. Who unmasks SError (`DAIF.A`)? The stub masks all of `DAIF` (boot stub
   line 130), and ask 3.2 covers `DAIF.I` only. With `A` masked, an SError
   stays pending forever, and `onSError` never runs.
   Recommended: `arch.irq.enable()` stays `DAIF.I` only, as accepted. The
   stub clears `DAIF.A` (`msr daifclr, #4`) right after it points
   `VBAR_EL1` at its own table (lines 158–161), in step 4. Both tables
   panic on SError by name, so an SError is reported in every phase
   instead of held.
   Decided (Oct 8): take the recommendation; built in
   step 4.
   Changed in the follow-ups (Oct 9): the stub clears
   `DAIF.A` after it zeroes `.bss` and stores `psci_conduit`, not right
   after `VBAR_EL1`. Before that store, an SError's panic reaches
   `poweroff` with no conduit and can hang at `hvc` (the reviewer
   and the code reviewer). A synchronous fault in that window
   still has the same gap, as in phase 2b.
2. Should the worker clear the preempt word at each dispatch? A request
   that a tick raises while the worker loop runs (`cpu->task` = 0) stays
   set, and the next task yields at its first safe point if another task
   is ready.
   Recommended: yes. Add `cpu->preempt = 0` under the lock, before
   `scheduler_unlock()` at `src/runtime-tasks.c` line 833 (line 856 at
   step 5). Each dispatch
   then starts a full tick, as Linux clears its reschedule flag in
   `__schedule`. It changes no 2b test: in 2b only the test build sets the
   word, and only from inside a task.
   Decided (Oct 8): take the recommendation; built in
   step 5.
3. Narrowings of `arch` (`arch.mmio`, `arch.sysreg`, `arch.mmu`)?
   Recommended: not in 2c. Add them when a driver should hold less than
   all of `arch` (M4's virtio drivers). `covers` makes that a compatible
   change: a function that holds `arch` covers each narrowing.
4. Barriers (`dsb`, `dmb`) for drivers that share memory with a device?
   Recommended: not in 2c. M2 has no DMA, and the GIC steps poll
   `GICD_CTLR.RWP`. Add a small `arch.barrier` group with M4's virtio
   queues.
   Decided (Oct 12): `arch.barrier` added for M4
   (the OS, ask 1): five `dmb` forms, `ishst`, `ishld`, `ish`,
   `oshst` and `oshld` ("Ask 4b: barriers (M4)"). No `dsb` yet.
   Linux issues an `isb` after it writes `CNTV_CTL_EL0` or
   `CNTV_TVAL_EL0`, and a `dsb sy` after it reads `ICC_IAR1_EL1`. 2c adds
   neither: it relies on the next context synchronization, and QEMU applies
   the writes at once (test 16 passes without them, step 5).
5. The page-table size: a fixed 36 KiB, or a build flag?
   Recommended: fixed in 2c. `tablesSize()` lets the OS check its bound.
   Revisit when Firecracker's device tree needs more than eight level-2
   tables (m2-boot section 6, item 2).
6. May `[irq]` code call an unmarked helper, such as a pure arithmetic
   function, if the checker proves it safe? That needs a second copy of
   the helper, without safe points, for `[irq]` callers.
   Recommended: not in 2c. Explicit `[irq]` marking matches `gpu fn`, keeps
   each error at its own function, and needs no second copy. Revisit if
   the OS duplicates helpers.
7. The console hand-over. The OS's `specs/image-format.md` section 4,
   item 3.2, says: "From M2: right after the parse, the OS hands the
   console of item 1 (base address and kind, PL011 or 8250) to the stub
   through a task 2130 call; its name is the project lead's".
   `specs/m2-boot.md` section 2.1 item 3 repeats it. It is not one of the
   five asks of m2-boot section 4.
   1. On QEMU `virt` the call changes nothing: item 3.3 there keeps the M1
      PL011 address before the call, and the tree names the same address.
   2. The stub's `uart_putc`, `uart_puts` and `lscbare_console_write` hard-code
      `0x0900_0000` (for example boot stub line 696). The call makes each
      of them load a base and a kind from `.bss`, and adds an 8250 path.
   Recommended: name it now, build it with M6 (Firecracker), and ask
   the OS project to change "From M2" to "From M6". The names:
   `arch.console.usePl011(base: uint64)` and
   `arch.console.use8250(base: uint64, regShift: uint64)`, one function
   per kind, as the register accessors are. If the OS project wants it in
   M2, it is one more S step after step 1 (about 120 lines, PL011 only).
   Ruled (the project manager, 20:08 UTC Oct 8): take the
   recommendation. Name both now, build with M6, and change "From M2" to
   "From M6" in both specs. The OS project makes the spec change when it
   has a host again, and may reopen the choice then.
