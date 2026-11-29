# Native stack growth

Hosted targets use an OS-backed mapping for each live stack block by default.
The compiler still inserts its existing frame-size checks, and the scheduler
still switches to a new segment when a frame does not fit. Live segments never
move. Their pointers, borrowed addresses, and suspended task frames stay valid.
A segment's final reference release unmaps its allocation, or keeps it for
reuse, after drop callbacks and their pending release list have been drained.
Task cancellation and joins continue through that same release path.

A worker keeps the segments that its tasks' segment calls return from, up
to 4 and, with OS-backed stacks, 4 MiB in all (`dynamicSpareBytes`; a
measurement found lsc2 unmapping one 256 KiB segment 1.39 million times while it built
a downstream app), as its spares (`keepSpare`, runtime/tasks.lsc): a
segment call on that worker takes the smallest that fits instead of mapping
a new one, and the spares outlive the tasks' suspends. Without them, a deep
call in a loop, as `json.parse` from `main`, mapped and unmapped a segment
per call and faulted in its fresh pages (472-492 ms for a 5.6 MB journal on a build host, 41-75 ms with a spare). An earlier
version kept one spare per task and dropped it at the task's next suspend, which
every `x <= f()` call's yield is, so 64 tasks of `fs.listInfo` still mapped
a segment for most calls, and munmap's TLB shootdowns across the workers
made them slower than before. With
`--stack`, the limit is 1/256 of the arena's budget. A worker that stops
returns its spares, and so does one that has nothing to run: with `--stack`
at once, since the arena is the whole program's and an idle worker's spare
was out of reach of every other task; with dynamic stacks after 50 ms with
nothing to run, so a task whose call went to the I/O threads finds its
spare when it comes back (`idleSpares`). A spare that goes back takes the
release path above, so a small one waits among the kept mappings below.

A three-level page table records the live stack mappings (runtime/tasks.lsc,
`stackPages`). Each 4 KiB page that a mapping covers holds the mapping's end
address. `lsc_stack_contains` is one lock-free lookup, and `lsc.free_batch`
calls it for each block it frees. So a free costs the same with 10 or 10,000
live stacks. Before this, the lookup walked a list of every mapping under the
stack lock. With 10,000 parked tasks, 2,000,000 freed 210-byte strings ran
past 240 s on main at de2094f1, on an Apple Silicon Mac and on a loaded Linux
x86_64 host; with the table they take 0.18 s and 0.71 s. Each table is
32 KiB: the root, one middle table per 64 GiB and one leaf per 16 MiB of
address space that stacks use. A table is mapped on first use and kept. The
table is separate from the header's pending/free-list links, so heap and stack
release stay distinguishable when mappings interleave.

A freed mapping of 64 KiB or less is kept for reuse, up to 16 MiB in total,
the arena that a hosted program reserved before; a larger one, or one the
16 MiB has no room for, is unmapped. Each worker keeps up to 16 mappings
(256 KiB with 4 KiB pages, 1 MiB with larger ones) in lists of its own
(`workerStacks`), which it reads and changes with no lock, in front of
shared lists under the stack lock, which threads with no worker use
(`stackCacheKeep`). The 16 MiB counts the shared lists, every worker's kept
mappings and its credit: bytes of the 16 MiB it reserved for what it will
keep, a batch at a time. All workers' kept bytes and credit stay within
half of it (8 MiB), so a worker the workers' half refuses keeps in the
shared lists, which hold the other half; once the 16 MiB is full, a keep
is refused and the mapping unmapped. A worker whose lists are
full, by count or by bytes, moves its oldest mappings to the shared lists;
an idle or stopping worker gives back all of them and its credit.
`LSC_STACK_CACHE_LOG=1` prints the accounting as the scheduler stops, and
`LSC_STACK_CACHE_KIB=<n>` lowers the 16 MiB to n KiB for a test
(tests/stack_cache.rs). A kept mapping keeps its page-table entries while
it waits, so a task's start and end write and clear none;
`LSC_STACK_KEEP_PAGES=off`, the kill switch, clears them as it is kept and
writes them as it is taken, as before. A mapping is a
whole number of OS pages (`stackPageBytes`), so the 16 MiB is memory that
the OS holds. A Mac's page is 16 KiB on arm64 and 4 KiB on x86_64. On Linux
it is the kernel's AT_PAGESZ, 4 KiB on x86_64 and 4, 16 or 64 KiB on arm64:
the C library's `getauxval` reads it where a program links the C library,
and `lsc.start` records it where it does not. Each task maps a handle (256
bytes then, 280 since S2-18) and an 8 KiB first segment, so without reuse
bench/efficiency's spawn
(100,000 tasks, each started and waited) made 200,000 mmap and 200,000 munmap
calls. On main at de2094f1 it took 1.36 s on an Apple Silicon Mac and 5.2 s
on a loaded Linux x86_64 host; with reuse it takes 0.16 s and 0.39 s.
On the Mac that is within 3 to 10% of `--memory 64_mib --stack 16_mib`. A kept
mapping has no page-table entry, so `lsc_stack_contains` refuses it until a
task takes it again. One mapping per live handle still costs memory: 10,000
live task handles hold 167 MB on an arm64 Mac, a 16 KiB page each, against
6 MB with `--memory 64_mib --stack 16_mib`.

`task(stack: n) f(x)` gives a task an `n`-byte first segment in place of
8 KiB (`lsc_task_spawn_sized`), from 4 KiB to 1 GiB, out of the same
budget. Its mapping is kept for reuse only if it is 64 KiB or less, as any
segment's is.

Default mode has no reserved virtual-address ceiling and no
physical-memory-derived cap. Each mmap request can fail, and demand paging can
still encounter an OS memory limit after reservation. A rejected preferred
(doubled) segment size retries the required minimum before the existing
exhaustion path flushes output and kills the process. A real OS OOM kill remains
an OS failure; reservation is not a promise of physical memory.

`--stack SIZE` keeps the previous finite arena and its budget accounting. Zero
is an internal compiler sentinel for the hosted default, not a newly accepted
CLI size. Direct runtime component tests that omit stack initialization retain
the heap backend. The heap budget is independent. The scheduled lsc2 entrypoint uses the same
zero sentinel; its former 64 MiB allowance for larger generated frames is no
longer a separate cap.

Under `--stack SIZE`, a function whose own frame alone is larger than the
whole budget could never run: no segment can hold it. `lsc build` refuses
it, naming it and its frame, where the program reaches it.
Where nothing in the program reaches it, as with a library function the
program never calls, the build prints a warning that names it and its
frame and goes on. `lsc test` and `lsc run --dev` lower only the
functions they reach (`--reached-only`), so they never see the others.
Bare metal still refuses every such function.

Linux x86_64 and arm64 use mmap/munmap system calls; macOS arm64 uses the Darwin
system calls; macOS x86_64 uses the libc shim. Bare-metal aarch64-none has no
virtual-memory backend and retains its 16 MiB default arena (or explicit
`--stack SIZE`). Its runtime is still src/runtime-tasks.c and the checked-in
freestanding LLVM. The hosted runtime is runtime/tasks.lsc; changing the C file
alone would not change native compiler output.

## Regression and review receipts

Baseline: `4e6f479818f3672d51c4aeb3271262c5d0e44819`.
The previous cap is `DEFAULT_STACK = 16 * 1024 * 1024` in src/memory.rs,
reserved by stackInit and enforced by stackAllocateRange in runtime/tasks.lsc.
The regression fixture uses 601 nested, fully touched 32 KiB frames (19,693,568
bytes), verifies every byte while unwinding, and repeats the call after release.
The same fixture with an explicit 16 MiB budget reproduces the old SIGKILL
limit. Default mode must complete; an injected ENOMEM in the mmap boundary
must use the existing SIGKILL failure path, without any process-wide OS limit
change. Existing finite-budget, scheduler, and task-recycling tests remain.

Validation results and platform limits are recorded with the candidate receipt.
