# M7 runtime

Every compiled program starts `main` as a scheduler task. The scheduler,
channels, stack allocator, and context switches are embedded LLVM. Task stacks
grow through OS mappings by default on hosted targets. `lsc build --stack SIZE`
selects a finite budget separate from the heap. Native heaps also grow on demand;
`--memory SIZE` opts into a fixed heap cap. The freestanding target retains
its 16 MiB stack arena default because it has no virtual-memory allocator.
See [native stack growth](native-stack-growth.md) for lifetime and failure behavior.

## Source and generated LLVM

1. `runtime/tasks.lsc`, a runtime unit, is the maintained scheduler and stack
   allocator for every target. Its context switch is one `asm` block for
   each architecture, and one for bare metal (`contextSwap`).
   1. The hosted targets: until Oct 12 2026, `src/runtime-tasks.c` and its
      generated `runtime-tasks-macos.ll`, `runtime-tasks-linux.ll` and
      `runtime-tasks-linux-aarch64.ll` (plan item 5.7).
   2. The freestanding build (`--target aarch64-none`): until Oct 13 2026,
      the same C with `-DLSCBARE_FREESTANDING` and the task switch
      `src/runtime-context-none-aarch64.S`, generated into
      `runtime-tasks-none-aarch64.ll` by `tools/generate-runtime.lsc task`
      (plan item 5.8.1). The bare-metal functions carry
      `@target("none-arm64")`.
2. lsc compiles the unit itself for each target, so no command regenerates
   the scheduler.
3. A compiler build does not compile C. The executable contains emitted LLVM
   and module assembly. It links pthreads and libc, without an external
   runtime object or libc heap allocation.
6. `runtime/channels.lsc`, a runtime unit, is the maintained channel
   implementation (until Oct 11 2026, the hand-written
   `src/runtime-concurrency.ll`).

The compiler removes unreferenced runtime definitions and compacts internal
LLVM names. Reachability includes callback addresses and module assembly.
Public function specializations and ABI attributes remain intact. Repeated
literal struct types share named definitions. Redundant scalar alignment and
optimizer promises can be omitted; unaligned accesses, atomic alignment,
overaligned allocations, and tail calls remain intact. The same complete module
reaches library callers and `lsc ir`.
A regression checks that every golden fixture fits the unchanged runner's
64 KiB stdout pipe.

## ABI

Callbacks use `void(ptr)`. Packet pointers are opaque. Owned task packets use
allocator headers. Synchronous calls may borrow packets on the caller's stack.

| Symbol | Arguments | Result and ownership |
| --- | --- | --- |
| `lsc_stack_init` | budget bytes | Reserve the stack arena; no page is touched until first use. Return `i32 1` on success or `0` on a rejected budget. |
| `lsc_scheduler_run` | callback, packet | Run the root task, drain detached tasks, and join workers. The caller owns the root packet. |
| `lsc_task_spawn` | callback, packet, drop_packet | Return a header handle with one caller reference. Transfer packet cleanup to `drop_packet`, when supplied. |
| `lsc_task_spawn_detached` | callback, packet, drop_packet | As above, without a lexical owner reference. |
| `lsc_service_spawn` | callback, packet, drop_packet, shutdown, shutdown_packet | Start a detached runner and register its queue-close callback for shutdown. |
| `lsc_task_wait` | handle | Park until completion, remove lexical ownership, and return the packet pointer. The caller keeps its handle reference. |
| `lsc_task_mark` | none | Return the current task's opaque spawn-sequence marker. |
| `lsc_task_join` | marker | Wait for and release tasks added since the marker. |
| `lsc_task_yield` | none | Suspend the current task and make it runnable. |
| `lsc_stack_fits` | required bytes | Return `i1` indicating whether a generated frame fits in the current segment. |
| `lsc_stack_call` | callback, packet, required bytes | Check space, grow the segment when required, run the callback, and restore the previous segment. |
| `lsc_system_call` | callback, packet | Suspend the task, execute its callback on an I/O worker's system stack, and resume the task. |
| `lsc_system_call_worker` | callback, packet | Execute a callback on the owning CPU worker's system stack, without waiting for the I/O pool. |
| `lsc_task_must` | allocation | Return an allocation, or switch to a system stack before the allocation failure policy. |

Release all handles through `lsc.release`. Its production dispatcher selects
the heap or stack arena by address. Both allocators use the same forty-byte
header. Shared references are atomic, and free lists use locks. Heap allocation
sizes remain unchanged.

The scheduler and lexical owner hold separate task references. An explicit wait
removes the task from its owner's list and releases the lexical reference.
The final release invokes `drop_packet` exactly once. A completed task's packet
remains valid while a caller or an alias holds a handle reference. The worker
returns the final stack segment before it publishes completion, even when the
handle is waited later. A task joins its remaining direct children before
completion. Generated functions with the `task` capability and `await:` blocks have markers for
their lexical joins. Spawning the first owned child installs the completion join
callback. Programs without tasks can omit the ownership helpers.

Ownership lists use the scheduler mutex because another task can wait on a
child's handle. A lexical join removes a child under that mutex and keeps the
transferred reference until the wait finishes. Reference releases happen outside
the mutex. Markers contain monotonic spawn sequences, not task addresses; a
nested scope remains valid when an explicit wait removes an earlier task.

## Scheduler and stacks

The CPU pool uses one pthread per core: on Linux, per CPU that
`sched_getaffinity` allows the process; on macOS, per online core. Four I/O
pthreads execute blocking system callbacks. On Linux a cgroup v2 CPU quota
caps the CPU pool, and `LSC_CPU_WORKERS` sets it (docs/runtime-in-lightscript.md, "Tasks, as built on Oct 12", item 9). A
mutex protects scheduler queues and task counts. Each CPU worker has a condition variable; the I/O pool and
supervisor have separate conditions. On Linux the mutex and conditions are
`runtime/heap.lsc`'s futex locks; on macOS, pthread's
(docs/runtime-in-lightscript.md, "Sleeping locks on Linux"). Channel and
allocator critical sections use acquire/release locks. Task metadata, task
segments, and worker ID arrays use the stack reservation.
Pthread stacks are fixed system stacks, outside the language heap.

New tasks first enter the spawning worker's run-next slot, when available.
Displaced unstarted tasks enter the shared FIFO. After a task first runs,
it stays on that worker.
Local wakeups can also use the slot. After eight consecutive slot selections,
the worker checks the FIFOs, alternating local and shared priority. This
affinity keeps cached TLS addresses valid across suspension. Independent tasks still
run on different CPU workers. A one-millisecond grace period exposes unstarted
slot tasks to other workers if their parent does not yield. Workers never spin.
See [M14 runtime](m14-runtime.md) for the wake protocol and its safety argument.
Channel, service, and task waits register a key and suspend without entering
a runnable queue. Enqueue, close, and completion
wake the affected tasks. Each waiter snapshots a notification generation before
checking its predicate. If that generation changes before registration, the
worker retries the check. This prevents a lost wakeup between unlock and suspension.

Runnable, executing, pending-I/O, and external-activity counts change under the
scheduler mutex. If live tasks remain with all four counts zero, the scheduler flushes output,
writes `deadlock: every task is waiting` to standard error, and sends `SIGKILL`.
Pending I/O includes callbacks queued for a worker and callbacks inside blocking
system calls. External activity includes readiness registrations, timers, and
child processes awaiting reaping, including children without explicit waiters.
Completion transfers a parked task to its worker's queue under the same mutex
and signals that worker if it is asleep. Reaping the last child signals the
supervisor when all progress counts reach zero, so the scheduler rechecks for
deadlock after the last external operation finishes.
The fatal path runs on the scheduler's system stack without its mutex.

Each task starts with an 8 KiB segment. The compiler checks the stack limit
before generated function bodies and supplies conservative frame bounds.
`lsc_stack_call` reserves 1 KiB for runtime helpers. A new segment prefers
`max(2 × current, required_frame + 2048)` bytes. If that cannot fit, it takes
the largest free extent or unused tail that fits `required_frame + 2048`.
Segments link to their predecessors. Return restores and frees the added
segment. The allocator coalesces free extents and returns trailing free space
to the unused arena tail, so later calls can reuse the whole reservation.

Generated entries check space before entering their bodies. A fast entry calls
the body directly. A slow entry puts arguments and the return slot in a packet,
then calls `lsc_stack_call`. Frame bounds cover local allocations, conservative
SSA spill space, callback adapters, and the largest argument/result packet,
including indirect closure calls. Bodies remain separate from their entries
during optimization. Return values stay owned while lexical children join.

Task packets own copied arguments, closure environments, and cloned filesystem
restriction chains. Grouped waits start every call before taking results in
source order. Unclaimed results are released by the task packet destructor.
`parallelMap` partitions a list into at most sixteen contiguous chunks,
retains the input snapshot and closure environment for every chunk, and joins
before exposing the output list. Each chunk writes a disjoint output range.

Filesystem operations, output, clock and random access, and allocation-failure
flushing run through `lsc_system_call`. The complete filesystem operation stays
on one I/O thread, including its `errno` inspection. Calls already on a system
stack run directly. Explicit copies use volatile vector blocks and a byte tail, and
`runtime/copy.lsc` supplies bounded `memcpy`, `memmove`, and `memset` bodies
for aggregate copies introduced by LLVM. These helpers never call libc or
suspend while a runtime lock is held.

Startup checks each budget against physical memory and `RLIMIT_AS`, then
reserves its pages without touching them. Stack allocations never consume
the heap budget. Exhaustion switches to a system stack, flushes output, and sends
`SIGKILL`, as heap exhaustion does. Fatal callbacks use the owning CPU worker,
so blocked I/O workers cannot delay the stop.

Runtime I/O, printing, clock, and random operations execute on fixed system
stacks. `runtime/copy.lsc` supplies bounded loops for `memcpy`,
`memmove`, `memset`, and Darwin's `bzero`. These definitions also cover memory
calls that LLVM introduces when it lowers aggregate values. Volatile accesses
prevent LLVM from replacing the loops with recursive library calls, under
LLVM's [volatile memory rules](https://llvm.org/docs/LangRef.html#volatile-memory-accesses).

`lsc.copy_bytes` copies 32 bytes per iteration with unaligned volatile vector
loads and stores, followed by at most 31 byte copies. It loads each complete
block before it stores that block, preserving forward overlapping `memmove`.
The backward move and zero-fill loops remain byte-wise. The helper remains
`noinline`, with no calls, allocation, or suspension. Apple clang 21 `-O2`
emits vector instructions with no stack frame for arm64 and x86-64.

The [M7 commit](https://github.com/pacific-pbc/lightscript/commit/8d16ff913eba60624929abe0ae051195416f25e4)
introduced the original volatile byte loop to prevent libc
calls on small task stacks. The same commit required bounded helpers that
never suspend with a runtime lock held. Its history gives no separate reason
for the byte width or `noinline`; keeping the helper separate preserves the
bounded-frame design. A system-stack handoff would violate the no-suspension
constraint at callers that hold locks.

For compatibility with the independent runtime tests, the low-level scheduler
can operate before `lsc_stack_init`; that mode uses the heap arena. Generated
programs always initialize the separate stack arena before the scheduler.

## Services

`runtime/services.lsc`, a runtime unit, implements the service lifecycle
(until Oct 11 2026, the hand-written `src/runtime-services.ll`). A copied service
handle shares a bounded FIFO of request pointers. One detached scheduler task
owns each service's state and processes the FIFO serially. Initializers run
once; methods borrow state slots and preserve their owned values between calls.

A waiting caller keeps its request packet on its segmented stack. The packet
contains the callback, arguments, capability restrictions, and result slot.
The runner transfers arguments into the method and publishes completion with
an atomic release store. The caller uses an acquire load before it takes the
owned result. Capability restriction pointers remain valid because the caller
waits through the entire request.

The last handle closes the queue. The runner drains pending requests, then
releases its state and queue. Service tasks do not belong to the constructor's
lexical task scope, so a returned handle remains live. After the root task and
its lexical children finish, the scheduler closes all remaining service queues.
It retains each runner's task handle during closure, then joins the runners
before shutdown. Cycles in service state therefore cannot keep the process alive.
Destructors do not wait on their own worker.

The checker rejects a service method calling a receiver of its own service
type, including a narrowed optional receiver. It cannot detect calls through
helper functions or cycles across different service types. Such cycles can
trigger the global deadlock policy. The check deliberately also rejects direct
calls to a different instance of the same service type.

## Verification

The unchanged scheduler tests exercise simultaneous CPU tasks, repeated yields,
lexical joins, packet destruction, recursive and oversized frames, reclamation,
blocking I/O with one CPU worker, stack addresses, exhaustion, and concurrent
allocation. Channel tests exercise bounded queues, close and drain, ownership,
and producers and consumers with one or several CPU workers.

The separate stack tests check that a task can allocate all 128 heap bytes,
that every reserved stack page is resident, that an impossible stack budget
is rejected, that completed tasks recycle the reservation, and that exhaustion
flushes output before `SIGKILL`. Native copy checks cover overlapping moves,
zero-length operations, compiler-generated zeroing, and undefined native symbols.
The fatal-path test fills all four I/O workers with blocked pipe reads, then
verifies that allocation failure still flushes output and sends `SIGKILL`.

Compiler-boundary tests touch every byte of live recursive 32 KiB frames,
verify that the frames reside in the stack arena, repeat calls to verify
reclamation, and check stack exhaustion. Another native test passes and returns
a 32 KiB aggregate, larger than a task's initial segment.

The arm64 macOS, x86_64 Linux and aarch64 Linux runtime modules cross-assemble
on this host.
The x86_64 context switch preserves the SysV callee-saved registers, MXCSR,
and x87 control word, and enters callbacks with the required stack alignment.
Native execution on this host uses macOS arm64. Linux execution remains a CI
check; this host has no Linux container runtime or emulator.

The M7 review regressions measure child CPU with Rust `getrusage` during a
one-second FIFO read, with a 0.2-second CPU limit. They also check service
self-reference shutdown, deadlock diagnostics and output flushing, and repeated
task recursion to depth 160,000 under a 16 MiB stack budget. Compiler fixtures
cover same-service calls, `ChannelClosed` results, and the channel capacity limit.

For the runtime-measurement task (owner: the project lead), the review fixes of its pull request were verified
on macOS arm64 on September 26, 2026. A Rust driver used `getrusage(RUSAGE_CHILDREN)`
around the same one-second FIFO program, with the default heap and stack budgets:

| Runtime | User CPU | System CPU | Total CPU | Wall time |
| --- | ---: | ---: | ---: | ---: |
| Before the review fixes | 7.890635 s | 6.547432 s | 14.438067 s | 1.010695 s |
| After the review fixes | 0.001573 s | 0.006909 s | 0.008482 s | 1.017270 s |

The original executable printed the main call's depth of 160,000, then its
child task stopped with `SIGKILL`. The fixed executable completes that depth
in main and in two successive child tasks under the same 16 MiB stack budget.

`cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` passed.
The full run passed 280 tests, including 175 library tests. The golden suite
passed three consecutive runs: three harness tests per run, covering 45 program
fixtures and 96 error fixtures. Existing tests, harnesses, and expected messages
were unchanged. Both generated runtime files reproduced exactly from their source.

## Copy throughput, September 28, 2026

Task 1060's copy fix uses the unchanged `bench/efficiency/cow_copy.lsc` and
`cow_copy.c`: 100 copies of an 8 MB buffer, checksum 100004850. On macOS arm64,
Apple clang 21 `-O2`, each executable ran once to warm up, then nine times in
rotating order. `uptime` reported load averages 5.03, 7.28, 13.41 at both ends.

| Implementation | Median process wall time | Median `/usr/bin/time -p` real |
| --- | ---: | ---: |
| Original byte loop | 0.1143 s | 0.11 s |
| 32-byte vector loop | 0.0311 s | 0.02 s |
| C `memcpy` baseline | 0.0159 s | 0.01 s |

Process wall time uses Node's monotonic `process.hrtime.bigint()` around
`spawnSync('/usr/bin/time', ['-p', executable])`, including launch and timer
overhead. Every run checked the checksum. This measurement shows a 3.7-fold
improvement; the C baseline remains about twice as fast. The coarse timer
truncates to hundredths, so its ratios are not precise speedup estimates.

The added native regression checks lengths 0 through 65 at every pair of
32 source and destination alignments: 67,584 cases on a task stack. Each case
checks copied bytes, surrounding canaries, and overlapping moves. Null pointers
with zero length remain valid. All prior IR expectations remain unchanged.
A separate guard-page probe passed lengths 0 through 4097, with source and
destination ending at inaccessible pages. Assembly inspection confirmed no
helper calls or stack use on arm64 and x86-64; x86-64 was not executed here.

`cargo test --release --no-fail-fast` completed: 453 passed, 29 failed in the
restricted sandbox. Socket setup failed in `golden` (its two Unix-socket
fixtures), `m11` (one test), `m8` (three), `m9_review` (one), `steady_proxy`
(twelve), `steady_session` (six), and `steady_ssh` (four). The other
`m9_review` failure, `detached_children_are_reaped_while_the_parent_runs`,
could not execute `ps`. Direct socket setup and `ps` returned `EPERM`.
All 231 library tests passed, including all copy and stack regressions.
`cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` passed.
