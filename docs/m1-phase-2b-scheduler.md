# M1 phase 2b: the single-core scheduler for `--target aarch64-none`

Task 2130. Design only; written offline on Oct 8 2026, against `origin/main`
at 61f3cdb (phase 2a, 105ed1b, is merged). Nothing here was built or run.
Claims marked **unverified** come from reading, not from a compiler or QEMU.

> Note, Oct 13 2026: this design cites `src/runtime.ll`,
> `src/runtime-concurrency.ll` and `src/runtime-services.ll` by line, at
> 61f3cdb. Those files are gone since Oct 11 2026, and their code is
> LightScript (`docs/runtime-in-lightscript.md`): the allocator and
> `lsc.deadlock` are in `runtime/heap.lsc`, `print`'s writes in
> `runtime/print.lsc`, channels in `runtime/channels.lsc`, and services in
> `runtime/services.lsc`. Read a cited line with
> `git show 61f3cdb:src/runtime.ll`. `src/runtime-tasks.c` stayed, for this
> target only, until the last note below.
>
> Note, Oct 13 2026: `src/runtime-freestanding.c`, cited here by line at
> 61f3cdb, is gone too. Its code is `runtime/freestanding.lsc`, and
> `lscbare_cpu0` is the boot stub's (`src/runtime-boot-aarch64.S`). Read a
> cited line with `git show 61f3cdb:src/runtime-freestanding.c`.
>
> Note, Oct 13 2026: `src/runtime-tasks.c`, the task switch
> `src/runtime-context-none-aarch64.S` and the generated
> `src/runtime-tasks-none-aarch64.ll` are gone too (plan item 5.8.1). The
> `LSCBARE_FREESTANDING` branches are `runtime/tasks.lsc`'s functions
> under `@target("none-arm64")`, and the switch is its bare-metal
> `contextSwap`, an `asm arm64` block (`docs/runtime-in-lightscript.md`,
> "The bare-metal scheduler, as built on Oct 13"). Read a cited line with
> `git show 61f3cdb:src/runtime-tasks.c`, and the last versions at
> 3335a92e.

## Takeaways

1. 2b reuses the hosted scheduler source, `src/runtime-tasks.c`, with a
   `LSCBARE_FREESTANDING` build of it. It does not write a new scheduler.
   1. One worker, no pthreads, no I/O pool, no supervisor thread.
   2. The worker loop runs on the 64 KiB boot stack. `osMain` becomes the
      root task, on an 8 KiB segment, as hosted `main` is. The OS project's
      spec says the boot stack becomes the first task stack instead; see
      Open question 9.
   3. The task unit of `tools/generate-runtime.lsc` gains a fourth target:
      `src/runtime-tasks-none-aarch64.ll`.
2. Task stacks stay linked segments (`lsc_stack_fits`, `lsc_stack_call`).
   The freestanding build now runs the segmented-stack transform
   (`stacks::segmented_with_inlines`), which phase 2a skipped.
3. The context switch saves 12 general registers (x19–x30) in a 96-byte
   frame. It saves no FP/SIMD state: the program is built with
   `-mgeneral-regs-only`, and `CPACR_EL1.FPEN` is never set.
4. A per-core block of 64 bytes (128 since M3's version 2, "Task and stack
   layout" item 5) sits at `TPIDR_EL1`. Offset 0 is the
   preempt word; offset 8 is the request count. 2c's
   `arch.preempt.request()` and `arch.preempt.count()` use these two fields.
5. Safe points are in each function prologue and at each loop head,
   including the `for x in generator` head. A safe point is `mrs`, `ldr`,
   `cbnz`. Its cold path clears the word with an atomic swap (`SWP`, or an
   `LDAXR`/`STXR` loop) and yields. In 2b nothing sets the word, except a
   test-only build.
6. 2b moves tasks to `SP_EL0` and gives `SP_EL1` its own 16 KiB exception
   stack. A 2c interrupt then never lands on a task segment.
7. If every task waits, 2b panics: `bare-metal: panic deadlock: every task
   is waiting`. The `wfi` idle loop is written now, but in 2b it runs only
   when `external_pending > 0`, and 2b has no external source.
8. The 2a bump `mmap` is enough. The stack arena is a second `mmap` call,
   and each arena keeps its own free list. 2b adds no allocator.
9. 2b lifts tasks, channels, generators, closures and the `task`
   capability. Services are optional, as the last step. Every other refusal
   stays, with a new message that stops promising phase 2b.
10. Order: seven PRs, each between about 80 and 450 lines. The first
    changes only the boot stub and changes no output. Closures come after
    tasks, because `parallelMap` spawns tasks. The sixth, services, is
    optional.
11. `print` does not yield. Its runtime call gets a checked entry: if less
    than 2 KiB is left on the task segment, it runs through
    `lsc_stack_call` on a new segment.

## What 2b lifts

The refusals are in `src/check/freestanding.rs`. The message is built at
line 47 (`"... need the scheduler, which arrives in M1 phase 2b"`).

1. Lifted in 2b:
   1. `Type::Task` (line 29), `Stmt::Tasks` (119), `Stmt::WaitBind` (120),
      `ExprKind::Task` (182–185). Supported by the scheduler below.
   2. `Type::Channel` (30). `src/runtime-concurrency.ll` links unchanged.
      Its lock waits call `lsc_task_yield`, so one core never spins forever.
   3. `Type::Seq`, `Type::Iterator`, `Type::End` (31, 42) and `Stmt::Yield`
      (137). Generators are compiler-written frames on the caller's stack
      (`docs/m25-generators.md` items 5, 9). They need the segmented-stack
      transform's `inline_generators` handling, not new runtime code.
   4. `Type::Closure` (32) and `ExprKind::Closure` (186). They need the
      frame bounds of the segmented transform, which covers indirect
      closure calls (`docs/m7-runtime.md`, "Scheduler and stacks").
      1. Closure code does reach the scheduler. `parallelMap` calls
         `@lsc_task_mark`, `@lsc_task_spawn` and `@lsc_task_join`
         (`src/codegen/closures.rs` lines 343, 375, 380).
      2. `parallelMap` also needs the `task` capability (the check test in
         `src/check/tasks.rs` lines 919–920).
      3. So closures lift after the task runtime and the `task` capability:
         step 4 needs steps 2 and 3 (Order of work).
   5. The `task` capability: `allowed_capability` (53–55) accepts `"task"`
      beside `"log"`. The `osMain` shape check (72–83) then accepts
      `pub fn osMain[log, task](deviceTree: int) -> int`. The shape
      message (line 81, "no capability but `log`") changes to name `log`
      and `task`.
2. Lifted in step 6:
   1. Services: `Type::Service` (34) and the declaration check (84–86).
      `src/runtime-services.ll` reaches no hosted-only symbol: every
      external call it makes already resolves inside the freestanding
      link. The heap allocator (`lsc.alloc`, `lsc.data`, `lsc.retain`,
      `lsc.release`, `lsc.release_into`, `lsc.set_len`, `runtime.ll`); the
      channel runtime (`lsc.channel_new`, `lsc.channel_send`,
      `lsc.channel_receive`, `lsc.channel_close`, `lsc.event_wait`,
      `lsc.event_notify`, `lsc.event_epoch`, `runtime-concurrency.ll`); and
      the task runtime's `lsc_task_must` and `lsc_service_spawn`, both
      already generated into `runtime-tasks-none-aarch64.ll` (neither has
      its own `LSCBARE_FREESTANDING` branch in `runtime-tasks.c`). The
      freestanding `lsc_scheduler_run` already calls `shutdown_services`
      when the root task finishes, as the hosted loop does. So the step
      lifts only the check-time refusal (`src/check/freestanding.rs`),
      plus the per-service-field and per-service-method walk the refusal
      needs (fields and methods sit outside `program.functions`); no
      runtime or codegen change was needed.
3. Still refused after 2b. Each gets its own message, not "phase 2b":
   1. `Type::Float` (28): needs `CPACR_EL1.FPEN`, FP registers in the
      context frame, and FP state in 2c's exception frame.
   2. 128-bit integers (24): need compiler-rt; unrelated to the scheduler.
      Step 7 changed the message to name compiler-rt (commit 6775239).
   3. `Type::Interface` (33): **Resolved** (step 7). `Module::finish` (the
      hosted build) emits each interface frame's LLVM struct type from
      `self.interface_frames`; `finish_freestanding` has no such code and
      only asserts the map stays empty (`debug_assert!(self.interface_frames.is_empty(), ...)`,
      `src/codegen.rs`). So a program that used an interface in a freestanding
      build would codegen no frame type for it at all: the real gap is in
      `finish_freestanding`, not the scheduler.
   4. `Type::Param`, generic functions (41): **Resolved** (step 7).
      `build_freestanding` seeds `pending` from every declared function's
      own signature (`.filter(|f| f.type_params.is_empty())`,
      `src/codegen.rs`), exactly as the hosted `build` does; a call site's
      monomorphized instance is pushed onto `pending` the same way in both
      builds (`FnGen`'s own call codegen, `src/codegen.rs` line ~1867). So
      codegen already monomorphizes generics identically for both builds.
      The refusal is a check-time artifact instead:
      `check::freestanding::refuse` walks every declared function's typed
      signature (`typed.sigs`), not each call site's substituted one, and a
      generic function's own signature carries `Type::Param` before any
      substitution. Lifting generics would need the check to walk
      instantiated call sites instead of declarations, which is unrelated
      to the scheduler.
   5. `Type::Stream`, `Type::Process`, `Type::Listener`, `Type::Hasher`,
      `Type::GpuHandle`, `Type::Camera` (35–40), `f.gpu` (102–104),
      `ExprKind::Capabilities` (208), and every capability except `log`
      and `task` (94–101). These need an OS, a driver, or a device.
4. Two more refusals of phase 2a change with it:
   1. `src/main.rs` lines 183–185 refuse `--stack` for `aarch64-none`.
      2b accepts it as the stack budget (default `crate::DEFAULT_STACK`,
      16 MiB). Update the help text at lines 60–69.
   2. `tests/freestanding_image.rs` lines 84–103 expect the task and
      closure refusals. 2b turns both into boot tests.

## Task and stack layout

1. `Task` keeps the hosted struct (`src/runtime-tasks.c` lines 222–250).
   LP64 offsets, computed by hand (**unverified**):
   1. 0 `context.sp`; 8 `worker`; 16 `handle`; 24 `callback`; 32 `packet`;
      40 `drop_packet`.
   2. 48 `initial` (`Segment`: 48 `buffer`, 56 `bytes`, 64 `previous`);
      72 `segment`, the current segment.
   3. 80 `next`; 88 `owned`; 96 `join_children`; 104 `spawn_sequence`;
      112 `owner_sequence`; 120–136 the owner links.
   4. 144 `system_callback`; 152 `system_packet`; 160 `action` (u32);
      164 `done` (u32); 168 `wait_key`; 176 `wait_epoch`;
      184 `parked_next`.
   5. 192–216 the service fields. Size 224 bytes.
2. The task record and its segments come from the stack arena. Each block
   has the 40-byte allocator header (line 58): `references`, `capacity`,
   `next`, `drop`, `length`.
3. A segment's usable bytes start after the header. Its top is
   `(data + bytes) & ~15` (`context_init`, line 409). The first segment is
   8 KiB (line 553).
4. The prologue check stays `lsc_stack_fits(frame)` (lines 808–819 at 61f3cdb, where the reserve was 1024; `stackFits` in runtime/tasks.lsc since): the
   frame fits if `sp > base + 2048` and `frame < sp - base - 2048`.
   1. 2 KiB (`stackReserve` in runtime/tasks.lsc, 1 KiB earlier) stays free for a checked entry's slow path and the runtime helpers that run on the task segment.
   2. If the frame does not fit, `lsc_stack_call` links a segment of
      `max(2 × current, frame + 3072 + 64)` (the reserve plus 1,024) bytes and frees it on return.
5. The per-core block, `struct lscbare_cpu`, 64 bytes in 2b, 64-byte
   aligned, defined in `src/runtime-freestanding.c` as `lscbare_cpu0`. M3
   Stage A grows it to version 2, 128 bytes, and keeps every
   field below at its offset; the v2 table follows the list.
   1. 0 `u64 preempt`: 1 = a switch is requested. A safe point reads it.
   2. 8 `u64 preempt_count`: requests counted since boot.
   3. 16 `Task *task`: the running task; 0 on the scheduler stack. It is a
      copy of `worker->task`, so a safe point reads it with one load.
   4. 24 `u64 stack_limit`: current segment base + 2048 (`stackReserve`). 2b writes it at
      each switch and segment change. The inline check (Open questions)
      reads it.
   5. 32 `Worker *worker`: it replaces the hosted
      `__thread Worker *current_worker` (line 270), which `current_task`
      (381) and `suspend` (384, `current_worker->context`) read.
   6. 40 `u64 cpu_index`: a dense core index, not an affinity. 0 for the
      boot core. M3's `arch.smp.startCore(target, index, word0, word1)`
      writes each other core's `index`, which the OS project numbers in device
      tree order
      (its cores design, section 4, ask 6).
      `arch.cpu.index()` reads it;
      48 `u64 exception_stack_top`; 56 reserved.
   7. Version 2 (M3 Stage A), 128 bytes, 64-byte aligned. Both C copies of
      the struct (`src/runtime-freestanding.c`, and the freestanding branch
      of `src/runtime-tasks.c`) pin every offset and the size with
      `_Static_assert`s, and the boot stub's `LSCBARE_CPU_*` `.equ`s name
      the ones it uses:

      | Offset | Field | Boot core's value (stub) | Use |
      | --- | --- | --- | --- |
      | 0 | `u64 preempt` | 0 | read by safe points |
      | 8 | `u64 preempt_count` | 0 | `arch.preempt.count()` |
      | 16 | `Task *task` | 0 | the running task, from the scheduler |
      | 24 | `u64 stack_limit` | 0 | segment base + 2048 (`stackReserve`), from the scheduler |
      | 32 | `Worker *worker` | 0 | from the scheduler |
      | 40 | `u64 cpu_index` | 0 | the dense core index; `@lsc.worker_slot_get` reads it |
      | 48 | `u64 exception_stack_top` | `__exception_stack_top` | `SP_EL1`'s top; `lscbare_vector_panic` reads it |
      | 56 | `u64 exception_stack_limit` | `__exception_stack_bottom` + 1024 | the bound each `[irq]` prologue reads |
      | 64 | `u64 online` | 1 | 0 until the core is up; `arch.smp.coreOnline` reads it |
      | 72 | `u64 scheduler_stack_top` | `__boot_stack_top` | `SP_EL0`'s top for the core's scheduler loop |
      | 80 | `u64 target` | `MPIDR_EL1 & 0xff00ffffff` | the MPIDR affinity, as `startCore` was given it |
      | 88 | `u64 os_word0` | 0 | `startCore`'s `word0`, for `osCore` |
      | 96 | `u64 os_word1` | 0 | `startCore`'s `word1`, for `osCore` |
      | 104 to 127 | reserved | 0 | 0 |

      1. `online` is 0 until a core is up. The boot core's is 1 before
         `lsc.entry` runs. A started core sets its own last, with a
         release store (`stlr`) in `lscbare_secondary_entry`, once its
         `osCore` returns. M3 Stage A's `startCore` (PR A5;
         docs/m1-phase-2c-arch.md, Ask 3 item 8 and section 2.9) fills
         every field of each block it allocates, `online` 0 among them,
         from `lscbare_start_core` in `src/runtime-tasks.c`. The block sits
         64-aligned above the core's 64 KiB scheduler stack and 16 KiB
         exception stack, in one task-arena allocation. The stub fills the
         boot core's 48 to 80.
      2. The `[irq]` prologue's bound reads `[TPIDR_EL1 + 56]`: `mrs`, a
         `mov` from `sp`, `ldr`, `cmp`, `b.lo` (`src/codegen/irq.rs`,
         `exception_stack_bound`), so each core checks its own exception
         stack.
      3. `lscbare_vector_panic` resets `SP_EL1` to `[TPIDR_EL1 + 48]`, or to
         `__exception_stack_top` while `TPIDR_EL1` is 0. `exception_panic`,
         the stub's own table, still uses the symbol.
6. The boot stub sets `TPIDR_EL1` to `&lscbare_cpu0` before `bl lsc.entry`
   (`src/runtime-boot-aarch64.S` line 474). M3 gives each core its own
   block. `@lsc.worker_slot_get` (`src/runtime.rs` line 135, now `ret i64 0`)
   then reads `cpu_index` (since done: `FREESTANDING_WORKER_SLOT_GET_BODY`
   in `src/runtime.rs` loads offset 40). Since version 2, `boot_entry`'s first
   instruction sets `TPIDR_EL1` to 0, so that until the stub fills the
   block it holds no stale pointer from the loader.
7. Stacks per exception level:
   1. Boot, the worker loop, and all tasks run on `SP_EL0`.
   2. `SP_EL1` points at a new 16 KiB `.bss` exception stack. Exceptions
      use it. `exception_panic` (line 549) resets `SP_EL1` to that top,
      not to `__boot_stack_top`.
   3. The boot stub sets both in step 3 (lines 139–141), where it now sets
      the boot stack, in this order:
      1. `mov sp, <exception stack top>` while `SPSel` is still 1. This
         writes `SP_EL1`.
      2. `msr sp_el0, <__boot_stack_top>`.
      3. `msr spsel, #0`.
   4. The exception stack sits in `.bss` below `__l1_table` (line 745), as
      the boot stack does, so an overflow of either never reaches the live
      translation table.
   5. The context switch writes `sp`, which is `SP_EL0` while `SPSel` is 0.
      2c changes nothing in the switch.
   6. With `SPSel` = 0, an exception taken from a task or the worker loop
      enters the "current EL with SP_EL0" vector group: `VBAR_EL1` + 0x000
      (synchronous), + 0x080 (IRQ), + 0x100 (FIQ), + 0x180 (SError).
      1. The stub's table sends all 16 entries to `exception_panic`
         (lines 714–721), so 2b needs no change there.
      2. 2c's own table must put its IRQ handler at + 0x080, not at
         + 0x280 (the "current EL with SP_ELx" group).

## Context switch

1. New file `src/runtime-context-none-aarch64.S`, ELF names (no underscore),
   embedded as `module asm` by the generator, as the hosted files are.
2. `lsc_context_swap(x0 = &from->sp, x1 = &to->sp)`:
   1. `sub sp, sp, #96`.
   2. `stp x19, x20, [sp, #0]` through `stp x29, x30, [sp, #80]`: six pairs.
   3. `mov x2, sp`; `str x2, [x0]`.
   4. `ldr x2, [x1]`; `mov sp, x2`.
   5. Six `ldp` in the same order; `add sp, sp, #96`; `ret`.
3. Frame layout, offsets from the saved `sp`: 0 x19, 8 x20, 16 x21, 24 x22,
   32 x23, 40 x24, 48 x25, 56 x26, 64 x27, 72 x28, 80 x29, 88 x30.
4. What it does not save, and why:
   1. x0–x18: caller-saved under AAPCS64. The swap is an ordinary call.
   2. d8–d15, FPCR, FPSR: the hosted swap saves them (176-byte frame,
      `src/runtime-context-aarch64.S` lines 12–18). Here an FP access traps,
      because the boot stub never sets `CPACR_EL1.FPEN`. The program and
      the runtime are built with `-mgeneral-regs-only` (`src/lib.rs` 180, 212).
   3. `DAIF`: the swap runs with IRQs masked in 2b. In 2c the scheduler
      masks IRQs around its queue work only (see Channels and blocking).
      1. So in 2c the worker's swap into a task runs with IRQs unmasked:
         `worker_main` unlocks at line 661, before the swap at 662.
      2. That is safe. An IRQ lands on `SP_EL1` and never switches tasks.
         It only wakes a task (`lsc_task_wake`) or sets the preempt word.
   4. `TPIDR_EL1`: per core, not per task.
5. `lsc_context_entry`: `mov x0, x19`; `br x20`, as hosted.
6. `context_init` (line 408) gets a `LSCBARE_FREESTANDING` branch: frame
   `top - 96`, 12 words zeroed, `[0] = argument`, `[1] = callback`,
   `[11] = lsc_context_entry`. No `mrs fpcr`.
7. Who calls it, unchanged from hosted: `suspend` (line 382) swaps task to
   worker; the worker loop (line 662) swaps worker to task;
   `lsc_stack_call` (line 839) swaps to a new segment.
8. Before each swap into a task, the worker writes `cpu->task` and
   `cpu->stack_limit`. After the swap back, it writes `cpu->task = 0`.

## Safe points and the preempt word

1. Placement, freestanding only. The hosted IR does not change.
   1. Prologue: in the checked entry that `segmented_with_inlines` writes
      (`src/codegen/stacks.rs` lines 316–320), before `%fits`.
   2. Loop heads: `while.cond` (`src/codegen.rs` line 1049), `for.cond`
      (`src/codegen/collections.rs` line 584), `collection.for` (231),
      `iterator.next` (`src/codegen/generators.rs` line 353), and
      `collect.next` (393). A head check covers every back-edge, `continue`
      included.
      1. `iterator.next` is the head of `for x in generator`;
         `collect.next` is the loop of `.collect()`.
      2. The `iterator.next` check is required, not a spare. Leaf generator
         constructors and resumes are emitted `alwaysinline`, with no
         checked entry (`src/codegen/stacks.rs` lines 265–267, 282–285).
         Without the head check, a loop over a leaf generator has no safe
         point at all. Test 6 covers it.
   3. Runtime `.ll` code has no safe points. So a yield never happens
      inside a runtime lock: channel lock (`runtime-concurrency.ll` 26–44),
      allocator lock (`runtime.ll` 82–120). Those sections call no program
      code ("never invoke a destructor", `runtime.ll` line 81).
2. The fast path, as IR:

   ```llvm
   %cpu = call ptr asm sideeffect "mrs $0, tpidr_el1", "=r"()
   %req = load atomic i64, ptr %cpu monotonic, align 8
   %hit = icmp ne i64 %req, 0
   br i1 %hit, label %safe.yield, label %safe.go
   safe.yield:
     call void @lscbare_safe_point()   ; noinline, cold
     br label %safe.go
   ```

   1. `sideeffect` keeps LLVM from reusing `%cpu` across a call. In M3 a
      task can resume on another core.
   2. Expected code: `mrs x16, tpidr_el1; ldr x17, [x16]; cbnz x17, ...`
      (**unverified**: no compiler was run).
3. `lscbare_safe_point()`, in the freestanding branch of
   `runtime-tasks.c`:
   1. `__atomic_exchange_n(&cpu->preempt, 0, __ATOMIC_ACQUIRE)`: `SWP`
      with LSE, else an `LDAXR`/`STXR` loop. It clears first, so a request
      that arrives during the switch stays set.
   2. If `cpu->task` is 0, or no other task is ready, it returns.
   3. Else `lsc_task_yield()`: action 0, the task goes to the FIFO tail.
4. 2c interface, provided now as C in `runtime-freestanding.c`:
   1. `lscbare_preempt_request()`: `preempt_count += 1`, then
      `__atomic_store_n(&cpu->preempt, 1, __ATOMIC_RELEASE)`. A plain add
      is enough on one core; M3 makes it an atomic add.
   2. `lscbare_preempt_count()`: returns `preempt_count`.
   3. 2c lowers `arch.preempt.request()` and `arch.preempt.count()` to
      these. In 2b only the test build calls them.
5. M3: a request from another core is a release store into the target's
   block. It pairs with the acquire swap. A core in `wfi` also needs an
   IPI to wake; that is M3's work.
6. Test-only build: `#[doc(hidden)] generate_freestanding_preempt_every(n)`,
   after the pattern of `generate_poisoned` (`src/codegen.rs` lines 96–103).
   Its fast path counts safe points and calls `lscbare_preempt_request()`
   every `n`th time. No `lsc` command emits it.

## Channels and blocking without an OS

1. Locking. The hosted `scheduler_lock` is a pthread mutex (line 272).
   Freestanding: save `DAIF`, then `msr daifset, #2`; unlock restores it.
   1. In 2b `DAIF` is already all masked (boot stub line 126), so this is
      cheap and correct.
   2. In 2c an IRQ handler may wake a task. It does so only through
      `lsc_task_wake` (line 433), with IRQs masked.
   3. M3 adds a spinlock inside the same pair.
2. Waiting. Channels use the hosted event protocol unchanged:
   `lsc.event_wait` → `event()` (lines 389–407) → `suspend(task, 4)`. The
   worker parks the task, or requeues it if `event_epoch` moved.
3. The worker loop (`worker_main`, lines 626–702), freestanding version:
   1. It runs inline in `lsc_scheduler_run` on the boot stack.
      `pthread_create`, `io_main` and the supervisor loop (lines 752–775)
      are compiled out.
   2. Action 1 (I/O pool) becomes action 3: run the callback now, on the
      scheduler stack. The console never blocks
      (`runtime-freestanding.c` lines 72–79).
   3. It stops when `live_tasks == 0`. When the root finishes, it calls
      `shutdown_services` first, as the hosted loop does (lines 753–756).
   4. The pthread condition calls and `sched_yield` in the freestanding
      branch:
      1. `scheduler_wake` (`pthread_cond_broadcast`, line 274) and
         `wake_worker`'s `pthread_cond_signal` (305): empty. The one worker
         checks the queues itself after each task, so nobody sleeps on them.
      2. The worker's own sleep (`pthread_cond_wait`, line 653) becomes
         the next item, "No task is ready": the deadlock panic or the idle
         loop.
      3. `event`'s wait outside a task (`scheduler_wait`, lines 402–403):
         after 2b all program code runs in a task, so this path has no
         caller (**unverified**). It calls
         `lscbare_panic("event wait outside a task")`.
      4. `lsc_task_yield` outside a task (`sched_yield`, line 459): return
         at once. Only the worker loop runs outside a task.
      5. `io_changed` (line 671), `scheduler_wait_until` (286–297) and the
         supervisor are compiled out with the I/O pool.
4. No task is ready (the queues and `run_next` are empty):
   1. If `external_pending == 0` and `live_tasks > 0`: deadlock. Call
      `lscbare_panic("deadlock: every task is waiting")`. The hosted
      `lsc.deadlock` (`runtime.ll` 144–150) ends in `lsc.must(null)`. Here
      that would print the wrong reason, "memory budget exhausted".
   2. If `external_pending > 0` (2c timers and devices): the idle loop.
      1. `msr daifset, #2`; check the queues again.
      2. If they are still empty: `wfi`. A pending IRQ wakes `wfi` while it
         is masked, so no wake-up is lost between check and sleep.
      3. `msr daifclr, #2`, then `isb`: the IRQ is taken here and may call
         `lsc_task_wake`.
      4. `msr daifset, #2`; loop.
   3. 2b has no IRQ source, so 2b never reaches item 2.
5. `print` from a task (ruling 6). Print runs on the task's own segments,
   not the scheduler stack, and never yields. There is no I/O pool, and there is one core, so test
   output order stays fixed.
   1. Its frame does not fit the headroom that `lsc_stack_fits`
      keeps: 1 KiB at 61f3cdb (`src/runtime-tasks.c` line 818), 2 KiB (`stackReserve`) since a later change.
      1. `@lsc.write_line_try` allocates `[1024 x i8]`, `[256 x i8]` and
         a `%lsc.pollfd` of 8 bytes (`src/runtime.ll` lines 1349–1351):
         1,288 bytes before spills and callee frames.
      2. `@lsc.write_line_wait`, the path for a line longer than
         `PRINT_FAST_LIMIT` (1024 freestanding, `src/runtime.rs` line 133),
         allocates another `[1024 x i8]` (`runtime.ll` line 1422).
      3. Freestanding segments have no guard page. An overflow would write
         over the next stack-arena block, with no fault.
   2. So each of the two gets a checked entry, with a stated need of
      2,048 bytes: 1,288 bytes of allocas plus 760 bytes for the frame
      record, spills, and the leaf C callees (`fflush`, `fstat`, `poll`,
      `write`, `memcpy`, the mutex stubs in `runtime-freestanding.c`).
      1. Entry: `%fits = call i1 @lsc_stack_fits(i64 2048)`. If it fits,
         tail-call the `noinline` body in place.
      2. If not, `lsc_stack_call(adapter, packet, 2048)` runs the body on
         a new segment of `max(2 × current, 2048 + 3072 + 64)` bytes (4,096 while the reserve was 1 KiB), then frees it.
      3. The entry is the shape that `segmented_with_inlines` writes for
         a program function (`src/codegen/stacks.rs` lines 316–341), built
         from `packet_entry` with `Some(2048)` (lines 198–221).
      4. Measured in step 3 with clang's `-Rpass-analysis=prologepilog`
         remarks, under the freestanding link's flags. Apple clang 21 and
         the build box's clang agree:
         1. `@lsc.write_line_try`'s body: a 1,344-byte frame, 1,440 bytes
            with its deepest callees.
         2. `@lsc.write_line_wait`'s body: 1,072 bytes, 1,168 with its
            callees.
         3. Both fit the stated 2,048. The test
            `print_needs_no_more_than_its_stated_stack` measures them
            again with the test's clang.
   3. `lsc_stack_call` switches stacks but not tasks, so print is still
      not a scheduling point.
   4. `stacks::system_stacks` is not applied to the freestanding runtime.
      `@lsc.must` needs no entry: on failure it ends in `lscbare_panic`,
      which powers off.

## Allocation

1. The 2a bump `mmap` (`runtime-freestanding.c` lines 41–60) is enough. Its
   comment (lines 38–40) already names the task stacks as its second
   caller.
2. `lsc.entry` order:
   1. `lsc_stack_init(stack_bytes)`: one `mmap` for the stack arena.
   2. Heap budget: `--memory`, else what is left. `lscbare_region_size()`
      changes from `lscbare_heap_size` to `lscbare_heap_size -
      lscbare_heap_used`.
   3. `lsc.init_freestanding(budget)`: the second `mmap`.
3. Each arena frees into its own list:
   1. Heap: the `runtime.ll` allocator, unchanged.
   2. Stack: the `stack_free` list (line 63), address-ordered and
      coalescing. `lsc_stack_free_list` (lines 121–151, with
      `stack_merge` at 110–116) returns blocks to it.
      Free space at the end rejoins the unused tail.
   3. `lsc.free_batch` splits a drained batch by `lsc_stack_contains`, as
      `emit_program` does (`src/runtime.rs` lines 252–290).
      `emit_freestanding` gains the same split.
4. `lsc_stack_init` freestanding branch: no `signal`, no
   `physical_memory`, no `getrlimit`. It checks `bytes` against the region
   that is left and calls `mmap` once.
5. Stack exhaustion: `lsc_task_must(0)` → `lsc.must(null)` → `kill` →
   "memory budget exhausted". 2b should report "stack budget exhausted"
   instead (Open questions). **Done** (step 7): the three call sites that
   can fail only because the stack arena has no room - `task_allocate` (a
   new task's handle and first segment) and `lsc_stack_call`'s two
   (`required_frame`'s overflow guard and the grown segment) - now call a
   new freestanding-only `stack_arena_must` instead of `lsc_task_must`. On
   null it calls `lscbare_panic("stack budget exhausted")` directly, never
   `arena_must`/`lsc.must`/`kill`. `lsc_task_must` itself is unchanged: the
   heap allocations that still reach it through `lsc_task_must` from
   `src/runtime-concurrency.ll` and `src/runtime-services.ll` (channel and
   service construction) keep the "memory budget exhausted" text, which
   names their real budget. The hosted build is untouched:
   `#define stack_arena_must lsc_task_must` outside
   `LSCBARE_FREESTANDING` makes the two spellings identical C text there.
6. Locks: `stack_lock` uses `lsc_lock`, a spinlock. On one core it never
   spins: no safe point and no IRQ handler runs inside it.

## Tests to add

Each is a QEMU boot in `tests/freestanding_image.rs` (`boot`, line 225). The
expected text is a substring of the console output. **Unverified:** each
program was written by hand and has not passed `lsc check`.

Tests 3 and 9 set a stack budget. Neither `boot` nor `boot_with_memory`
(lines 225–238) nor `lsc::compile_to_ir_freestanding_with_memory`
(`src/lib.rs` line 126) takes one today. Step 2 adds a stack argument to
both, beside `memory_bytes`, as `--stack` reaches the compiler.

1. `os_main_runs_as_a_task_with_deep_recursion`. On 2a this overflows the
   64 KiB boot stack.

   ```
   fn depth(n: int) -> int:
     if n == 0:
       return 0
     return 1 + depth(n - 1)

   pub fn osMain[log](deviceTree: int) -> int:
     print(depth(100000).text())
     return 0
   ```

   Expect `100000\nbare-metal: exit 0`.
2. `tasks_spawn_and_wait`: `fn square(n: int) -> int` returns `n * n`.
   `osMain[log, task]` runs `a = task square(6)`, `b = task square(7)`,
   `x <= a`, `y <= b`, then `print((x + y).text())`. Expect
   `85\nbare-metal: exit 0`.
3. `a_thousand_tasks_reuse_the_stack_arena`: a loop of 1,000 iterations
   that does `h = task square(i)` and `v <= h`, with the sum printed. Build
   with `--stack 1048576`: 1,000 × 8 KiB does not fit unless segments
   return. Expect `332833500\nbare-metal: exit 0` (the sum of `i * i` for
   0 to 999).
4. `channel_ping_pong`: `pong[task](inbox, outbox)` loops
   `while v <:= inbox.receive(): await outbox.send(v + 1)`, then closes
   `outbox`. `osMain` alternates on capacity-1 channels: for each `v` from
   0 to 999 it sends `v`, then receives the reply before the next send.
   It sums the replies, closes `inbox`, and waits for `pong`. Expect
   `500500\nbare-metal: exit 0`. Two sends before a receive would
   deadlock: both channels full, both tasks waiting.
5. `every_task_waiting_panics_with_deadlock`: `osMain[log, task]` makes
   `Channel<int>(capacity: 1)` and does `v <= ch.receive()`. Expect
   `bare-metal: panic deadlock: every task is waiting\nbare-metal: exit 101`.
6. `a_generator_sums_in_a_for_loop`: `fn upTo(n: int) -> Seq<int>` yields
   0 to `n - 1` and calls nothing, so it is a leaf generator and its
   resume is inlined.
   1. `osMain[log]` sums `for x in upTo(10)`. Expect
      `45\nbare-metal: exit 0`.
   2. The safe point at the `iterator.next` head: `ticker[log]()` prints
      `tick`. `osMain[log, task]` starts it, sums `for x in upTo(100000)`,
      prints the sum, then waits for the ticker.
      1. Normal build: expect `4999950000\ntick\nbare-metal: exit 0`.
      2. `generate_freestanding_preempt_every(1000)`: expect
         `tick\n4999950000\nbare-metal: exit 0`. The loop body has no
         call and the resume has no prologue, so only the `iterator.next`
         check can yield there.
7. `a_closure_boots`: the source of today's refusal test (line 100).
   Expect `bare-metal: exit 42`. A second program,
   `parallel_map_spawns_tasks`: `osMain[log, task]` sums
   `[1, 2, 3].parallelMap(x => x * x)`. Expect `14\nbare-metal: exit 0`.
8. `a_spinning_task_is_preempted_at_a_safe_point`. `ticker[log]()` prints
   `tick`. `osMain[log, task]` starts it, spins `while i < 1000000` with no
   call, prints `spun`, then waits for the ticker.
   1. Normal build: expect `spun\ntick\nbare-metal: exit 0`. Nothing sets
      the preempt word, and print does not yield (ruling 6). So the ticker
      waits in `run_next` until `osMain` waits for it.
   2. `generate_freestanding_preempt_every(1000)`: expect
      `tick\nspun\nbare-metal: exit 0`.
9. `the_stack_budget_is_reported_when_exhausted`: test 1 with
   `--stack 65536`. Expect `bare-metal: panic stack budget exhausted`
   (ruling 3; **done**, step 7).
10. Not a QEMU test: an IR test that the freestanding module has the
    `mrs $0, tpidr_el1` safe point at a `while.cond` head, at an
    `iterator.next` head, and in a prologue, and that a hosted module has
    none of them.

## Order of work

Each step is one PR. Sizes are rough, in changed lines with tests.

1. **Boot stub: the per-core block and the stacks (S, about 120).**
   `TPIDR_EL1`, `lscbare_cpu0`, `SP_EL0` for boot, a 16 KiB `SP_EL1`
   exception stack, and `exception_panic` on it. No new feature. All 2a
   tests pass unchanged.
2. **The freestanding task runtime (L, about 450, plus the generated
   `.ll`).** Needs step 1. The `LSCBARE_FREESTANDING` branches of
   `runtime-tasks.c`, `runtime-context-none-aarch64.S`, the fourth
   generator target, the `emit_freestanding` additions (tasks,
   `runtime-concurrency.ll`, `free_batch` split), and `lsc.entry` running
   `osMain` as the root task. `finish_freestanding` runs the segmented
   transform. `--stack` is accepted, and the test helpers take a stack
   budget. Test 1; every 2a test still passes.
3. **Lift tasks and channels (M, about 250).** Needs step 2.
   `freestanding.rs`, the `task` capability and the `osMain` shape
   message, the deadlock panic, and print's checked entries (Channels
   and blocking, item 5). Tests 2, 3, 4, 5; remove the task refusal test.
4. **Lift generators and closures (S, about 120).** Needs step 3:
   `parallelMap` closures call the task runtime and need the `task`
   capability. Tests 6.1 and 7; remove the closure refusal test.
5. **Safe points and the preempt word (M, about 250).** Codegen at the
   loop heads (`iterator.next` included) and prologues,
   `lscbare_safe_point`, the 2c C entry points, the test-only build.
   Tests 6.2, 8 and 10.
6. **Services (M, about 200, optional).** Lift the refusal and add a boot
   test with `Counter` from `docs/m7-tasks.md`.
7. **Messages (S, about 80).** Each refusal that stays names its real
   reason. Stack exhaustion gets its own panic text. Test 9. **Done.** With
   it, every step of M1 phase 2b is written. The 128-bit integer message
   now names compiler-rt, so its pinned test text changes in its own
   commit ("Still refused after 2b" item 2).

## Open questions

1. Does `SP_EL0` belong in 2b (step 1) or in 2c? This doc puts it in 2b:
   the switch code is then the same in both phases, and a 2c exception
   never lands on a task segment. (A task overflow cannot fault: the
   identity map uses 1 GiB blocks, with no guard pages.)
2. Should the prologue check become inline, with `cpu->stack_limit`
   (`mrs`, `ldr`, `sub`, `cmp`, `b.lo`) instead of a call to
   `lsc_stack_fits`? This doc keeps the call in 2b and leaves the inline
   form for later. It would also change the hosted IR if shared.
3. Stack exhaustion text: "stack budget exhausted" needs a separate path
   from `lsc.must`. Accept it, or keep the hosted shared message?
4. Generic functions (`Type::Param`) and interfaces: lift in 2b, or leave
   them refused? Neither needs the scheduler, as far as this reading shows
   (**unverified**).
5. Floating point: which phase sets `CPACR_EL1.FPEN` and adds FP state to
   the context frame (+272 bytes) and to 2c's exception frame?
6. Should print stay a scheduling point (the hosted behaviour), or run in
   place on the task segment, as it does in 2a? Test 8 depends on it.
   Ruling 6 picks neither: no yield, and a checked entry for its frame.
7. Default stack budget on a small board: 16 MiB of 256 MiB is fine on
   QEMU. Should the default scale with the region instead?
8. Does `src/runtime-services.ll` reach any hosted-only symbol? Step 6
   depends on the answer. **Answered**: no (ruling 8).
9. The boot stack: the worker loop's, or `osMain`'s first segment?
   1. The OS project's image-format spec, section 5, item 2.4, says:
      "the boot stack stays the stub's. It becomes the boot core's first
      task stack, as linked segments […]. The OS never frees it." (The words left out cite a LightScript design decision by id.)
      1. Read from local clones of that project on two branches, Oct 7.
         Not checked against its main: the forge was down.
      2. That design decision rules on growable stacks in general. It does
         not name the boot stack.
   2. This doc runs the worker loop on the boot stack and gives `osMain`
      a new 8 KiB segment (Takeaway 1.2). One of the two must change.
   3. Option A: amend the spec. The worker loop keeps the boot stack.
      `osMain`'s stack is linked segments from the stack arena, as every
      task's is. No code change in this doc.
   4. Option B: follow the spec. `osMain`'s first segment is the 64 KiB
      boot stack, and the worker loop gets a new `.bss` stack.
      1. Action 2 (`runtime-tasks.c` line 665) must then skip
         `arena_release` for the root task: the boot stack is not an
         arena block.
      2. The boot stack canary (`runtime-boot-aarch64.S` lines 178–185)
         then guards the root task's first segment.

## Rulings on the open questions

The project lead, 05:10 UTC Oct 8 2026. Each one can change at code time if a build shows it is wrong.

1. `SP_EL0` goes in 2b, step 1. The 2c shapes that the project lead accepted (a review in the OS project) assume it, and the switch code stays the same in both phases.
2. The prologue keeps the call to `lsc_stack_fits` in 2b. An inline check is a later speed change, measured on its own.
3. Stack exhaustion gets its own panic: `bare-metal: panic stack budget exhausted`. The shared path prints "memory budget exhausted", which names the wrong budget.
4. Generic functions and interfaces: lift them in 2b only if the first build shows that neither reaches the scheduler. Otherwise they stay refused, with a message that names no phase. Neither reaches the scheduler (step 7's reading: "Still refused after 2b" items 3 and 4), so both stay refused, each now with a message naming its real gap instead of a phase.
5. Floating point stays refused through M2. The phase that needs it sets `CPACR_EL1.FPEN` and grows both frames in one change.
6. `print` does not yield: there is no I/O pool and one core, so test output order stays fixed. Its runtime call (`@lsc.write_line_try`, and `@lsc.write_line_wait` for long lines) gets a checked entry with a stated need of 2,048 bytes: 1,288 bytes of allocas (`src/runtime.ll` lines 1349–1351) plus the frame, spills and leaf callees. If the task segment has less, the call runs through `lsc_stack_call` on a new segment. Running in place, as in 2a, would overflow the 1 KiB headroom (`src/runtime-tasks.c` line 818) with no fault. (Revised Oct 8, after the code reviewer's review. It replaces "runs in place on the task segment".)
7. The default stack budget stays 16 MiB. A scaled default waits until a target has less memory than QEMU's 256 MiB.
8. **Answered** (step 6's first build): `src/runtime-services.ll` reaches no hosted-only symbol. Its external calls are `lsc.alloc`, `lsc.data`, `lsc.retain`, `lsc.release`, `lsc.release_into`, `lsc.set_len` (`runtime.ll`, already in the freestanding link since 2a); `lsc.channel_new`, `lsc.channel_send`, `lsc.channel_receive`, `lsc.channel_close`, `lsc.event_wait`, `lsc.event_notify`, `lsc.event_epoch` (`runtime-concurrency.ll`, already linked since step 3); and `lsc_task_must`, `lsc_service_spawn` (`runtime-tasks.c`, generated into `runtime-tasks-none-aarch64.ll` since step 2 - neither has a `LSCBARE_FREESTANDING` branch of its own, so both compiled in already). The freestanding `lsc_scheduler_run` already calls `shutdown_services` when the root task finishes (line 799), as the hosted loop does (line 1001). The step lifted the check-time refusal only.
9. The boot stack stays the worker loop's stack, and `osMain` runs on its own 8 KiB segment (option A of open question 9). Then the root task is released like any task, and 2b adds no special case to `arena_release`. The OS project's image-format spec, section 5 item 2.4, says the boot stack "becomes the boot core's first task stack"; its cited design decision does not require that. The project lead asks the OS project's lead to amend that line to "becomes the boot core's scheduler stack". If that lead refuses, 2b follows the spec (option B).
