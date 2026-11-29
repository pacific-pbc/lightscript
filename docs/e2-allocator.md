# E2: per-worker allocator cache

The efficiency audit found that the
allocator is one global spinlock guarding one address-ordered free list.
The same 1,600,000 small allocations (`bench/efficiency/alloc_serial.lsc`
vs `alloc_parallel.lsc`) take 0.02-0.11 s of wall time on one task and
0.49-0.63 s on eight, spending 3.7-5.0 s of CPU (5-8x the one-task figure
for 8x the workers) at the timer's resolution. A `sample` profile of the
8-task run puts each of the 8 worker threads at 60%+32% (92% combined) of
its on-CPU samples in two hot frames, with near-zero time in
`__psynch_cvwait`: the threads are spinning on the allocator lock, not
blocked on I/O.

A per-worker cache of size-class free lists (audit item 15.4) removes that
lock from the common case: `capacity <= 120` bytes (`class = capacity/8`,
class 0-15) is a fast, mostly-lock-free push/pop against a per-worker
Treiber stack (`@lsc.worker_cache`); only a cache miss or a release from
outside the owning worker's arena range still takes the global lock.

## History

Three earlier designs were tried and rejected or superseded. The first
cache-refill filled a cache-cell miss by calling the generic
address-ordered search directly, which could cut a size-classed slab out
of the middle of a larger free block; that slab then never left the
per-worker cache again, permanently stranding a class-sized gap the
generic search could no longer merge across - this is what made
`file_reads_reuse_the_arena_and_writes_reject_dangling_symlinks` flaky (66-99
failures per 100 runs). The second design, bump-first refill with a
search-based fallback only when the bump would exceed budget, fixed that
flakiness, but left `tests/l1_json.rs` unable to pass at the default 64 MiB
`lsc run` budget (it needed an explicit `--memory 128_mib`): bumping fresh
space ahead of the free list left that list's holes - such as a split's
remainder - permanently unfilled while the bump pointer climbed past them,
and the benchmark's own allocation pattern hit an unsatisfiable request at
55,297,248 bytes used, about 11.8 MiB short of the 64 MiB budget, entirely
to fragmentation the search would otherwise have reused. A third design
added a provenance bit (bit 63 of the header's refcount word) so a
fallback-sourced block would return to the generic list instead of
stranding in the cache, closing a narrower stranding case near the budget
ceiling; a ceiling-sweep search-before-bump variant
(`lsc.find_exact`/`lsc.find_bounded`) was rejected outright at the same
time, since any search on a cache-eligible miss without the provenance bit
reintroduces the original stranding bug. Measured (instrumented with
temporary cache-refill-fallback/split-or-whole/reclaim-all counters) at the
failing 67 MiB budget: `F=0, S=867716, R=1` - the provenance bit's own
fallback path never triggers for this benchmark, so it left `l1_json`
unchanged and still needing `--memory 128_mib`.

## Design

The current design reorders refill priority instead of adding a fallback:
a cache-cell miss now searches the generic free list first, the same
reused-first, reclaim-on-failure search a huge or out-of-range allocation
already used, and bumps fresh arena space only once no free block fits.

1. A cache-cell miss (`lsc.cache_refill`) calls
   `lsc.cache_refill_alloc`, which now delegates directly to
   `lsc.alloc_unlocked_reclaiming` - address-ordered first-fit search (a tree since the change in "An address tree of free blocks", below), split or reuse whole, reclaim every
   worker's cache and retry once on failure, and only then bump fresh,
   never-touched arena space
   (`lsc.alloc_unlocked`'s own `bump` block, unchanged). This fills a miss
   from holes the free list already has instead of leaving them empty
   while the bump pointer climbs past them.
2. This is safe against the first design's stranding bug (above) only
   because of point 3, the provenance bit: a block taken from the generic
   list is tagged "generic" and always returns there on free, never to the
   per-worker cache, so a slab cut from the middle of a larger free block
   can still merge with its neighbours again. Search-first without that
   tagging is exactly what caused the original flakiness; with it, reusing
   the free list first is safe on every call, not just the fallback case.
3. **Provenance bit** (bit 63 of the header's refcount word, header index
   0, unchanged from the previous design): every allocation tags itself
   "bump" (bit clear) or "generic" (bit set) - `lsc.alloc_unlocked`'s
   `initialize` block sets it depending on whether the buffer came from
   `%reserve` (bump) or `%split`/`%whole` (the generic free list).
   `lsc.drain` reads the bit back before deciding whether a freed,
   cache-eligible block may rejoin the per-worker cache: only a
   bump-provenance block may; a generic-provenance one always returns to
   the generic free list instead. No live refcount nears 2^63, so the flag
   never collides with counting; every comparison of the word against an
   exact count - in `lsc.release`, `lsc.release_into`, `lsc.unique`,
   `lsc.concat_owned`, and three first-party test harnesses that inspect a
   buffer's raw refcount (`src/append_runtime_tests.rs`,
   `src/task_runtime_tests.rs`, `src/runtime.rs`) - masks bit 63 off first.
4. This changes only where refill memory comes from, not the budget: the
   cache is still filled solely by real frees (`lsc.drain`) or a bump
   sized to exactly the caller's request, so a tight `--memory` budget is
   never eaten by capacity nobody asked for.
5. `lsc.alloc_unlocked_reclaiming` keeps reclaim-on-failure, not
   reclaim-always: a cache cell can still hold a block the generic search
   cannot see on its own (it left the free list on the class's last free),
   so a genuine search failure is reclaim's correct trigger; draining
   every slot on every call would disturb cells a same-class cache hit was
   about to satisfy lock-free, for no benefit most calls need.

This closes the `tests/l1_json.rs` gap the previous two designs left open:
see the high-water-mark measurements under Tests, item 4.

## Before / after

`bench/efficiency/alloc_serial.lsc` and `alloc_parallel.lsc` (8 rounds x
200,000 small string allocations, split across 1 task vs. 8):

| | `alloc_serial` (1 task) | `alloc_parallel` (8 tasks) |
|---|---|---|
| Before (original, one global list, no cache) | ~0.03-0.11 s wall | ~0.49-0.56 s wall, ~3.7-4.3 s user |
| After (bump-first refill) | ~0.04-0.09 s wall (unchanged) | ~0.04-0.14 s wall, ~0.24-0.28 s user |
| After + provenance bit (bump-first fallback) | ~0.04-0.11 s wall (unchanged) | 0.04-0.11 s wall (unchanged) |
| After, search-first refill (current) | 0.03-0.12 s wall (unchanged) | 0.09-0.14 s wall (5 runs: 0.14, 0.09, 0.09, 0.09, 0.09 s) |

All versions print the same result (`8711120`). Search-first is slower
than bump-first on `alloc_parallel` (a cache miss now takes the global
lock and walks the free list instead of a lock-free bump), but stays well
under the 0.2 s ceiling. The provenance bit itself adds no lock and no
search to the cache-hit path either way; the added cost is entirely the
free-list search on an actual miss, which `alloc_parallel`'s repeated
same-size-class churn keeps rare after the first round.

## Tests

1. `tests/e2_allocator.rs`,
   `eight_tasks_churning_small_allocations_match_the_serial_total`: 8
   parallel tasks each churning 20,000 small, cache-eligible strings give
   the same total as the same work done serially - the per-worker cache
   does not corrupt or lose data under real concurrency.
2. `tests/e2_allocator.rs`,
   `a_large_allocation_reclaims_memory_idle_in_other_workers_caches`: 8
   tasks each hold 2,000 small cache-eligible strings until all eight
   hold theirs, then drop them into their workers' caches, about 1 MB in
   all. Then one `Bytes.withCapacity(700000)` takes the generic path. In
   the test's 1.5 MB budget the fresh room left is below 700,000 bytes,
   so it fits only after `lsc.cache_reclaim_all` merges the cached blocks
   back into one free block. The wait fixes the stash's peak whatever the
   worker count and interleaving (the test's comment has
   the measurements). Before it, the need ran from about 1 MB with many
   workers to 1,300 KiB with 2, and main e635fc03 failed at 1.5 MB.
3. `cargo test --release runtime::` and the fixed
   `file_reads_reuse_the_arena_and_writes_reject_dangling_symlinks` test:
   no regression in the rest of the runtime suite.
4. `tests/l1_json.rs`,
   `ten_mebibytes_of_json_lines_round_trip_byte_for_byte`: passes byte for
   byte in its plain `lsc run . -- input.jsonl output.jsonl` form at the
   default 64 MiB `DEFAULT_MEMORY`, no `--memory` flag - the file is
   byte-identical to `origin/main`'s. This benchmark's `main.lsc` calls
   `source.split("\n")` once, holding all 86,751 resulting 120-byte
   (class-15) line buffers alive for the whole run, so nothing frees until
   the very end; under bump-first refill this workload could not fit in 64
   MiB at all (needed `--memory 128_mib`), because a cache miss always took
   fresh bump space and never reused a hole the generic free list already
   had.

   Measured with a temporary `atexit` hook dumping the arena high-water
   mark (`@lsc.used`) to stderr, byte-exact input reproduced at
   `/tmp/e2test/bounded_run` (removed from `runtime.ll` after measuring,
   confirmed byte-identical by diff):
   - `origin/main` (one global free list, search-first, no per-worker
     cache): peak 64,025,504 bytes - passes, 3,083,360 bytes of the 64 MiB
     (67,108,864-byte) budget unused.
   - This branch, bump-first refill (the previous, provenance-bit-only
     design, commit `b505026`): a request fails - `lsc.must(null)` fires,
     killing the process - with only 55,297,248 bytes used, 11,811,616
     bytes short of the budget. That gap is exactly the fragmentation
     bump-first leaves behind: bumping fresh space ahead of the free list
     never reused the holes a split's remainder or similar left in it, so
     the process runs out of a satisfiable block long before the budget
     itself is exhausted.
   - This branch, search-first refill (current design): peak 64,025,504
     bytes - identical to `origin/main`, and passes for the same reason:
     a cache miss now reuses those holes instead of leaving them behind.

   This confirms the coordinator's hypothesis: the earlier bump-first
   design's regression against `origin/main` was fragmentation from
   skipping the free list on refill, not a difference in total bytes the
   workload needs.
5. `runtime::capability_tests::file_reads_reuse_the_arena_and_writes_reject_dangling_symlinks`,
   100 consecutive runs with the search-first refill and provenance bit
   both in place: 100/100 passed - reviving search-first refill does not
   reintroduce the original stranding bug, because every search-sourced
   block is now tagged "generic" and always returns to the free list on
   free (Design, points 2-3), never joining the per-worker cache the way
   an untagged search-sourced block did in the first, rejected design.
6. Full `cargo test --release`, `cargo clippy --release --all-targets -- -D
   warnings` and `cargo fmt --check`: all pass with search-first refill in
   place (see commit history for the exact run).

## Fixes from a later review

The reviewer's follow-up on this feature, at `87015adb`, found two
must-fix bugs and one design gap in the code above.

1. **The provenance bit leaked into the map runtime.** `src/runtime-maps.c`'s
   `map_writable` and `eq_refs` both compared the header's refcount word
   (header index 0) for an exact value - `== 1` and `> 1` - without masking
   off bit 63 first, the same provenance bit the Design section above
   describes. Once search-first refill (this file's own fix, above) made a
   generic-provenance map buffer common, every map insert misread a uniquely
   held map as shared and copied the whole map instead of mutating it in
   place: `tests/e2_allocator.rs`'s
   `map_workload_after_a_large_free_stays_fast` (20,000 map inserts and
   20,000 lookups after a 200,000-element list is built and dropped) took
   about 4.0 s at `87015adb`; masking both sites with `& 0x7FFFFFFFFFFFFFFF`
   and regenerating `src/runtime-maps.ll`
   (`lsc run tools/generate-runtime.lsc map`) brings it to about 0.08 s. Every
   other atomic load in `runtime-maps.c`, `runtime-io.c` and
   `runtime-tasks.c` was checked against this same bug: the rest guard
   unrelated flags (`io_stopping`, `request->done`, `task->done`,
   `event_epoch`, `map_seed_state`), never the provenance-tagged refcount
   word, and the reviewer-named permanent-reference headers in
   `runtime-io.c` never route through the tagging allocator at all - every
   access to them already goes through the masked `lsc.retain`/
   `lsc.release`/`lsc.release_into`. No other site needed the mask.
   The maps runtime is `runtime/maps.lsc`, and its `writable`
   and `references` mask bit 63 in the same two places. The task runtime
   is `runtime/tasks.lsc` (hosted since Oct 12 2026, bare metal since Oct
   13).
2. **The per-worker cache's push and drain had no acquire/release
   pairing** (`lsc.cache_push`, `lsc.cache_drain_cell` in `runtime.ll`;
   since Oct 11 2026, in `runtime/heap.lsc`): both used a plain
   `monotonic` cmpxchg/xchg on the Treiber-stack cell that hands a block
   from one worker's `lsc.drain` to another worker's `lsc.cache_refill`,
   so on a weakly-ordered target (arm64) a reclaimer
   could read a stale `next` pointer and merge a block still in use.
   `lsc.cache_push`'s cmpxchg is now `release monotonic` (the release pairs
   with `lsc.cache_drain_cell`'s load of the chain) and
   `lsc.cache_drain_cell`'s xchg is now `atomicrmw xchg ... acquire`. Every
   other cross-thread handoff in the runtime - the allocator's own lock,
   retain/release, and the C-runtime cross-thread flags above - was checked
   and already carries the correct pairing; only these two sites were
   missing it.
3. **`@lsc.worker_slot` was read as a plain thread-local, not through
   `llvm.threadlocal.address`.** The task runtime already uses that
   intrinsic for `@current_worker`. A drop callback run from `lsc.drain`
   can park the task. (Oct 11 2026: today a started task keeps its worker,
   M14: `runtime-tasks.c`, now `runtime/tasks.lsc`, moves only unstarted
   tasks, so it resumes on the same OS thread. A fresh address is for a scheduler that moves started
   tasks, which would resume it on another.) A plain `load`/`store` on
   `@lsc.worker_slot` can get hoisted or cached across exactly that kind of
   call, so after such a move a callback could read or write the wrong
   worker's slot.
   `lsc.worker_slot_get` now goes through
   `@llvm.threadlocal.address.p0` on every access, re-reading the pointer
   after each callback instead of caching it, the same as `@current_worker`.
   (Oct 11 2026: the intrinsic alone did not do that. LLVM 18
   declares it `memory(none) speculatable`, so with `lsc.worker_slot_get`
   inlined, -O2 took the address once, before `lsc.drain`'s loop. The
   function is `noinline` since.)
   This intrinsic-per-access approach was chosen over keying the slot off
   `current_worker` directly because the allocator has to keep working when
   built standalone, without the task runtime linked in (`emit()`, not
   `emit_program`) - `current_worker` does not exist in that
   configuration, but `llvm.threadlocal.address` does. Linking the
   allocator and task runtimes together declares the intrinsic twice (in
   the heap and in runtime/tasks.lsc); `src/runtime.rs`'s `with_units` drops
   the unit's duplicate the same way it does for `@mmap`, `@lsc.physical_memory`
   and the other declarations both runtimes share.
4. Nits: a comment now documents that `lsc.cache_pop`'s `old->next` load can
   race a concurrent reclaim, and that the failed CAS this races against is
   what makes it safe; the six dead SSA values the reviewer flagged
   (`%split_addr`, `%whole_addr`, `%bump_addr` in `lsc.alloc_unlocked`,
   `%free_addr`, `%generic_addr` and the `bump_failed` forwarding block in
   `lsc.drain`) are removed. A debug assertion on `lsc.release`'s refcount
   was not added: the runtime has no existing debug-assert pattern to
   follow, in this file or the build scripts, so this nit is skipped rather
   than invented from scratch.

Re-validated after all of the above: `tests/l1_json.rs` stays
byte-identical to `origin/main` and passes;
`runtime::capability_tests::file_reads_reuse_the_arena_and_writes_reject_dangling_symlinks`
passed 100 of 100 runs; `alloc_parallel` stayed at 0.05-0.13 s (5 runs),
under the 0.2 s ceiling; and the full `cargo test --release`, `cargo
clippy --release --all-targets -- -D warnings` and `cargo fmt --check`
all pass.

## A generic block in an empty cell

`parallelMap` on 18 workers ran a loop that allocates an 8-element list
literal 13.6 times slower than `map`. A `sample` profile put most on-CPU
samples in the allocator lock's wait loop, in `lsc.drain`'s inlined
`lsc.free_batch` and in `lsc.alloc`'s refill. The cause: a cache miss
refills from the generic free list (Design, point 1), and a generic block
always returned to that list on free (point 3). So once a class missed, it
missed on every round, and each small allocation in a loop took the lock
twice.

1. `lsc.drain` lets a generic block join its thread's cell when the cell
   is empty and the threads contend for the allocator lock. Contention
   means that the lock is held now, or that some lock request ever found
   it held: `lsc.allocator_acquire` sets `@lsc.allocator_contended` then,
   and nothing clears it.
   1. A program whose threads never contend never sets the flag. Its frees
      returned every generic block to the free list, so the search placed
      blocks exactly as it would with no cell holding a generic block.
      The generic-blocks change (below) changed this.
   2. This matters for tight budgets: caching generic blocks unconditionally
      made the 64 KiB file-read test in `src/capability_runtime_tests.rs`
      fail on about half of its iterations.
   3. The lock state alone is not enough. A free that finds the lock free
      sends the block back, and the next allocation takes the lock again;
      variant C stayed at 2.7 s for `parallelMap` with only that check.
   4. Only the owner pushes to a cell and a reclaim only empties it, so a
      cell holds at most one generic block: at most 16 per worker, 1,600
      bytes with headers. `lsc.cache_reclaim_all` still returns them before
      any allocation fails.
2. A cache hit keeps the provenance bit, so that block still returns to
   the generic list when it is freed into a non-empty cell.
3. `@lsc.worker_cache` is aligned to 128 bytes, so each worker's 128-byte
   row is its own cache line.

`src/cache_runtime_tests.rs` checks this without a clock: after the first
round, an allocation loop leaves `lsc.free_head()` unchanged, which only a
path that skips the lock can do, and a cell holds one generic block.
Another test checks that an uncontended free under a small budget returns
its block to the list, and that a free after contention keeps it in the
empty cell.

Rejected: power-of-two classes from 128 to 65,536 bytes, for lists that
grow by doubling. They removed the remaining lock traffic in the issue's
variant A (33 ms for `parallelMap` against 90 ms), but even at one block
per class and only 128 to 1,024 bytes they moved live blocks enough that
`tests/l1_json.rs` no longer fit its 64 MiB budget (it failed at 66 MiB
and passed at 72 MiB). Allocations above 120 bytes still take the lock.

## An address tree of free blocks

The generic free blocks were one address-ordered list. Each allocation
walked it from its head for the first fit, and each free walked it to the
insertion point. So both cost grew with the count of free blocks. lsc2's
check of a file of 4,000 small functions (lsc2-front's input A) took
47.5 s.

1. The free blocks are now the nodes of an AVL tree ordered by address.
   Each node also holds the largest capacity in its subtree.
   1. A free block: the free marker (2^62) plus its height at 0, its
      capacity at 8, its left and right subtrees at 16 and 24, and the
      largest capacity in its subtree at 32. A block of capacity 0 has
      exactly these 40 bytes.
   2. No live count reaches 2^62, and a block in a drain or a cache has
      count 0, so only a free block's count word holds the marker.
2. An allocation takes the first free block by address that fits: down
   the tree, into the left subtree while it holds a block that fits. That
   is the block the list's first fit took, so blocks are placed exactly as
   before, and every budget holds as before.
   1. A block with 48 bytes or more to spare is split. The rest takes the
      block's place in the tree: no free block lies between them.
3. A free joins its free neighbours.
   1. The right neighbour is free when its count word holds the marker.
   2. The left neighbour is the free block before it by address, when it
      ends where the freed block starts.
   3. One descent by the freed block's address passes both neighbours:
      each is the last node passed on its side.
   4. Joining the left neighbour grows that node in place. Joining only
      the right one takes that node's place. Only a block with no free
      neighbour is inserted, and only one with two is removed.
4. Each operation is one descent and a walk back up the path. After a
   node joins or leaves the tree, the walk rebalances; it stops at the
   first subtree whose height and largest capacity stay as they were.
   After only a capacity changes (a split's remainder, or a free that
   grows its left neighbour), the walk only recomputes largest
   capacities, and stops at the first that stays.
5. The path of the last descent is a global of 96 links, used only under
   the allocator lock, so no allocation keeps it on its stack. An AVL tree
   of n nodes is at most 1.44 log2(n + 2) high: 84 for the 2^58 free
   blocks that a 64-bit address space could hold.
6. `lsc.free_batch` no longer sorts its batch: each free costs the same in
   any order. The task unit's stack arena keeps its own address-ordered
   list and its sort (`lsc.sort_blocks`).
7. `lsc.merge_next` is gone. Tests read the first free block through
   `lsc.free_head()` instead of the `@lsc.free` global.

Rejected: TLSF size-class bins (Masmano et al., 2004), this PR's first
version (at cd1ee875). They took constant time and ran lsc2 faster
(items 3 and 4 below), but they place blocks by size class, not by
address. lsc2's check of compiler/lsc2/typer.lsc then needed 72 to 80
MiB, where first fit needs 48 to 56 MiB, so lsc2's N6 and N7 tests ran
out of their 64 MiB budget. A program near its budget would fail the
same way.

Measured on a build host, Oct 12 and 13 2026. The box ran other work, at a load of
8 to 40 on 48 cores; each figure is a median of three runs unless it says
otherwise.

1. `tests/heap_cost.rs`: 1,000 rounds of a 1 MiB `Bytes` made and dropped,
   among 500 free blocks and among 8,000:

   | Heap | 500 | 8,000 | Ratio |
   |---|---|---|---|
   | Address-ordered list (main, two runs) | 2.14 ms | 48.3 ms | 22.6 |
   | TLSF bins (one run) | 103 µs | 122 µs | 1.18 |
   | Address tree | 137 µs | 157 µs | 1.28 |

2. One 400-byte allocation and its free among N free 200-byte blocks (a
   loop in LLVM IR on the runtime), in ns:

   | N | 500 | 1,000 | 2,000 | 4,000 | 8,000 |
   |---|---|---|---|---|---|
   | Address-ordered list (main) | 1,955 | 4,022 | 7,995 | 17,526 | 48,141 |
   | TLSF bins | 71 | 107 | 71 | 107 | 107 |
   | Address tree | 124 | 96 | 106 | 121 | 153 |

3. lsc2's check of input A at 4,000 functions, lsc2 built from main
   0242181b by each `lsc`: the bins 1.31 s, the tree 1.60 s (load 8).
   Main took 47.5 s (one run, Oct 12, lsc2 from main 4a6444e3).
4. lsc2's check of compiler/lsc2 (the N12 self-check), the same lsc2 built
   with `--memory 1_gib`, two runs each: the bins 61 and 69 s, the tree 89
   and 89 s. With main's heap it did not finish in 30 minutes (lsc2-front,
   01:07 UTC Oct 13). All print the same result.
5. lsc2's check of compiler/lsc2/typer.lsc, by budget: main and the tree
   run out at 48 MiB and pass at 56 MiB; the bins run out at 72 MiB and
   pass at 80 MiB.
6. `tests/heap_cost.rs` guards the cost: the median batch among 8,000 free
   blocks may take at most 4 times the median among 500.
   `src/heap_runtime_tests.rs` checks the tree's invariants and first fit
   after each step of four seeded runs of 20,000 allocations and releases.

## Generic blocks in an uncontended cell

The corpus's JSON canonicalizer (jcs) ran 6.7 times slower than its Rust
arm, and a build-host profile of main 47fc331f put 55% of its run time in the
free path. Its threads never contend, so every generic block went back to
the free tree (item 1.1). A class whose cell missed once kept
missing: 97% of jcs's allocations took the lock and searched the tree, and
each free merged into the tree and rebalanced it.

1. An uncontended cell now keeps generic blocks while their bytes, headers
   included, stay within 1/4,096 of the heap budget (`genericFits`).
   1. That is 16 KiB a cell and 256 KiB a worker at the 64 MiB default.
      A growable heap (docs/growable-native-heap.md, the default once it
      merged with this) has no budget, and a growable heap's blocks are all
      generic, so a share of zero would cache none. It keeps 16 KiB a cell
      (`genericShare`), and since a miss reclaims every cache before the
      heap grows, that share can only strand memory, never fail an
      allocation. `src/heap_runtime_tests.rs` checks it: of 200 64-byte
      blocks, 157 wait in the cell.
   2. Against the growable heap's own rule before the merge (a generic
      block joins only an empty cell), in median ms of 15 interleaved
      runs on a build host, Nov 3 2026, pinned to 4 cores at a load of 6 to 40:
      a program that holds 2,000 heap strings and drops them, 2,000
      times, 742 against 954; bench/efficiency/map_string.lsc 112
      against 130; bench/efficiency/alloc_serial.lsc 66 against 59, with
      ranges of 56 to 87 and 46 to 69. A 64 MiB capped heap at main
      ec4db5cd gave 579, 107 and 56.
   2. The head block's length word holds the generic bytes from it to the
      chain's end (`heldBelow`), so `lsc.drain` reads a cell's total in one
      load. `lsc.alloc` rewrites the length when it pops the block.
   3. Once the threads contend, the rule of "A generic block in an empty cell" holds: one generic block, in
      an empty cell.
   4. `lsc.cache_reclaim_all` still returns every cached block before an
      allocation fails.
2. Tight budgets still fit.
   1. A generic block in a cell cannot merge with its free neighbours, so
      it moves where later blocks go. With no bound, the 64 KiB file-read
      test in `src/capability_runtime_tests.rs` failed on about half its
      runs.
   2. Below 160 KiB of budget no generic block fits: the smallest takes 40
      bytes, and 160 KiB / 4,096 is 40. So a tiny budget places every
      block as first fit alone does, and the 64 KiB test runs as before.
   3. `tests/l1_json.rs` round-trips 10 MiB of JSON lines in 64 MiB. Its
      smallest passing budget, bisected to 64 KiB, was 62,592 KiB before
      and is 64,576 KiB after. It passed 20 of 20 runs at 64 MiB.
   4. The cause is the writer's doubling, not stranded memory.
      `lsc.grow_capacity` doubles a buffer's actual capacity. Before, the
      output buffer's chain ran through 120-byte multiples: 120 KiB, 240
      KiB, and so on, to 15 MiB. After, it runs through powers of two, to
      16 MiB, because a cached block has exactly its class's capacity.
      Traced with gdb at the two branches of `lsc.alloc_unlocked`; the
      input buffer's chain is the same in both.
   5. The chain's last five steps, 1 MiB to 16 MiB, bump 2,031,616 bytes
      more than its steps from 960 KiB to 15 MiB did. The two runs'
      high-water marks, 66,063,232 and 64,031,608 bytes, differ by 8
      bytes more than that.
3. `src/cache_runtime_tests.rs` checks both sides. Under a 64 KiB budget an
   uncontended free still returns a generic block to the tree. Under 1 MiB
   (256 bytes a cell) a cell holds two 64-byte generic blocks, its head's
   length word says 208, the third goes to the tree, and two allocations
   with the lock held pop both without touching the tree.

Measured on a build host, Oct 13 2026, against main a6dd1808, with each binary
built by hand from the verifier's kept sources at the default 64 MiB.

1. Instructions (callgrind, one run each, so no load noise):

   | Task | Before | After | Change |
   |---|---|---|---|
   | jcs | 4,803 M | 2,985 M | -38% |
   | frames | 1,913 M | 1,911 M | -0.1% |

   1. jcs's allocator functions, self cost, before and after: the tree
      free (`freeBlock`) 676 M and 21 M, `rebalancePath` 564 M and 27 M,
      `lsc.alloc_unlocked` 499 M and 14 M.
   2. The allocator's share of jcs fell from 58% to 31%. What is left is
      the lock-free path: `lsc.drain` 519 M (17%), `lsc.alloc` 278 M (9%)
      and the worker-slot lookup 60 M (2%).
2. Wall time, 9 interleaved rounds at a load of about 40 on 48 cores, in
   ms, median and range. Each round ran every binary once, so load drift
   hits all of them alike:

   | Task | Before | After | Rust | Before / Rust | After / Rust |
   |---|---|---|---|---|---|
   | jcs | 676 (592-831) | 451 (344-501) | 84 (66-99) | 8.0 | 5.4 |
   | frames | 290 (242-317) | 250 (233-298) | 42 (30-56) | 6.9 | 6.0 |

   1. frames' ranges overlap and its instruction count did not change, so
      its difference is load noise.
   2. An earlier run of 7 rounds put jcs at 607 ms before, 391 ms after
      and 75 ms for Rust: 8.1 and 5.2 times Rust.
3. frames does not change. It refills its cells only 8 times in a run, so
   no generic block reaches `lsc.drain`; its allocator time is the
   lock-free path itself, about 11% of instructions in `lsc.alloc` and 20%
   in `lsc.release` and `lsc.drain`.
4. Both tasks pass the corpus verifier with the changed `lsc`: jcs 27 of
   27, frames 32 of 32.

Rejected:

1. A bound of 1/65,536 of the budget, 1 KiB a cell at 64 MiB. jcs ran the
   same (2,985.6 M instructions against 2,984.6 M), and `tests/l1_json.rs`
   needed the same 64,576 KiB. The larger bound keeps a burst of up to 16
   KiB of frees in one class off the lock.
2. Reclaiming the worker's own cells before a large allocation bumps. It
   did not change `tests/l1_json.rs`'s smallest budget, 64,576 KiB,
   because the doubling chain (item 2.4) is the cause.
