# E1: the copy loop

Item 16 of the efficiency audit
found every explicit copy, and every `memcpy` that LLVM introduces while
lowering an aggregate value, running through a loop that moves one byte per
step: `bench/efficiency/cow_copy.lsc` (100 copies of an 8 MB list into a fresh
buffer) took 0.12 to 0.14 s, against 0.01 s for `cow_copy.c`'s `memcpy` doing
the same work, at least 12 times slower. This doc is the spec for the fix
(audit item 16.4): a wider copy loop that stays inside the runtime and never
becomes a libc call.

The loop itself landed on Sep 27 2026, after the audit measured the byte loop. This doc records its design, its invariants and its numbers after the fact, and corrects audit item 16.

## 1. The problem

1. `src/codegen/stacks.rs` rewrites every `call void @llvm.memcpy.p0.p0.i64(`
   the codegen or LLVM's aggregate lowering emits into
   `call void @lsc.copy_bytes(`, then appends the copy unit, `runtime/copy.lsc`, which
   defines `lsc.copy_bytes` and the local `memcpy`, `memmove`, `memset`, and
   `bzero` used elsewhere in the runtime. This covers every explicit copy
   (copy-on-write lists and strings, `+`, slices, map growth, steady's replay
   buffer) and every compiler-introduced one.
2. Before this fix, `lsc.copy_bytes` moved one byte per iteration with a
   volatile load and a volatile store. Measured on `cow_copy.lsc`/`cow_copy.c`
   (100 copies of an 8 MB list, checksum 100004850): the byte loop took
   0.14 s process wall time (`/usr/bin/time -p` real 0.14 s); `cow_copy.c`'s
   `memcpy` took 0.02 s. Both include building the source list and freeing
   each copy.

## 2. Why the loop is volatile

1. Runtime copies (`memcpy`, `memmove`, list and string growth) can run
   while a task is on its small segmented stack, not the system stack
   (`docs/m7-runtime.md`, "Scheduler and stacks"). A real libc `memcpy` call
   can allocate a stack frame, spill to it, or in some libc implementations
   dispatch through a PLT stub; none of that is safe on a stack sized for
   LightScript frames, and some runtime copies also run while a lock is
   held, where any suspension would be a bug.
2. A plain (non-volatile) byte-copy loop is exactly the pattern LLVM's loop
   idiom recognizer looks for, and it turns such a loop back into a call to
   `memcpy`/`memmove`/`memset` — the same libc call the runtime is written
   to avoid. `runtime/copy.lsc`'s header comment states this; the M7
   commit (`8d16ff9`) introduced the original volatile byte loop for this
   reason, and the loop has stayed volatile since.
3. Volatile loads and stores are exempt from this reintroduction (LLVM's
   [volatile memory rules](https://llvm.org/docs/LangRef.html#volatile-memory-accesses)
   forbid touching volatile accesses during optimization), so the loop
   keeps running as a loop, on the task's own stack, with a bounded,
   `noinline` frame.

## 3. Design

1. Audit item 16.4 offered two routes: non-volatile wide loads, or LLVM's
   `llvm.memcpy.inline` intrinsic. `memcpy.inline` needs a compile-time
   constant length; every copy this runtime performs (list and string
   growth, slices, map buckets) has a length known only at run time, so
   `memcpy.inline` does not apply here.
2. Non-volatile wide loads were also not usable as stated: the reason the
   loop is volatile at all (2 above) is to stop LLVM turning it back into a
   call, and that risk does not go away by widening the access — a
   non-volatile 32-byte-at-a-time loop is still a copy loop LLVM's idiom
   recognizer can match and replace. The fix instead widens the volatile
   access itself: each iteration of `lsc.copy_bytes` now loads and stores a
   `<4 x i64>` (32 bytes) with `align 1`, still volatile, so the loop keeps
   its immunity to reintroduction while doing 32 times the work per step.
   A byte tail (0 to 31 bytes) handles the remainder.
3. Forward overlap (`memmove` when `to < from`) still works: each 32-byte
   block is loaded in full before any part of it is stored. A store to
   `to[i..i+32]` reaches only source bytes below `i + 32`, and the next
   block loads from `i + 32` upward. So a forward move is correct for any
   overlap, the same guarantee the old byte loop gave one byte at a time
   (the reviewer).
4. The backward `memmove` path (`to > from`) and `memset`/`bzero` stay
   byte-wise. They are not on the path the audit measured (`cow_copy` and
   the runtime's forward copies use `memcpy`/forward `memmove`), and
   widening them was out of scope for this fix; they already handle
   overlap and zero length correctly.
5. Zero length: `wide_length = length & -32` is 0 when `length < 32`, so
   the loop falls straight to the byte tail, which itself is a no-op loop
   for `length = 0`. No branch depends on `length` being nonzero.
6. Unaligned heads and tails: the wide loop always starts at offset 0 of
   the copy (not the buffer), uses `align 1`, and only ever copies whole
   32-byte blocks; the byte tail covers whatever is left (0 to 31 bytes),
   so misaligned source and destination pointers are handled the same way
   regardless of their absolute alignment.
7. No language change. `lsc.copy_bytes` stays `internal`, `noinline`, with
   no calls, allocation, or suspension, so callers that hold a lock across
   a copy remain correct.

## 4. Invariants

1. No libc call on a task stack: the emitted binary's copy path never
   calls an external `memcpy`, `memmove`, `memset`, or `bzero`. Checked by
   `nm -u` on a built binary (no such undefined symbol) and by reading the
   disassembly for any `bl`/`call` to those names.
2. Same results: a copy of any length from 0 through at least 65 bytes, at
   every combination of source and destination alignment relative to a
   32-byte block, produces the same bytes a byte-at-a-time copy would,
   and touches no byte outside the destination range.
3. Overlapping forward moves (`memmove` with `to < from`) produce the same
   result as a byte-at-a-time forward copy.
4. The helper never allocates a stack frame beyond its own fixed locals,
   never calls into the allocator, and never suspends the task.

## 5. Tests

`src/codegen/copy_tests.rs`:

1. `memory_helpers_copy_every_byte_at_vector_boundaries_and_unaligned_offsets`:
   builds and runs a native program, on a task stack, that calls `memcpy`
   and `memmove` for every length 0 through 65 at every pair of 32 source
   and destination alignments (67,584 cases), each into buffers padded
   with canary bytes, and checks every copied byte, every canary byte, and
   the overlapping `memmove` result, byte for byte.
2. `memory_helpers_handle_overlap_and_zeroing_without_external_libcalls`:
   exercises `memcpy`, forward and backward `memmove`, `memset`, the
   `llvm.memset` intrinsic, and `bzero`, including zero-length calls and a
   null-pointer zero-length call, then reads the built binary's undefined
   symbols with `nm -u` and asserts none of `memcpy`, `memmove`, `memset`,
   `bzero` appears.
3. `allocation_failure_flushes_and_kills_while_all_io_workers_are_blocked`
   (unrelated to this fix; unchanged) continues to cover a lock-holding
   fatal path that a suspending copy would break.

Independent verification for this doc, beyond the checked-in tests:

1. `nm -u` on the built `cow_copy` executable: no `memcpy`, `memmove`,
   `memset`, or `bzero` among the undefined symbols.
2. `otool -tV` on the same executable: no `bl`/`call` instruction targets
   `_memcpy` or `_memmove`; the only two occurrences of those names are the
   labels of the runtime's own local definitions, which call the internal
   copy helper directly (`bl _ib`, the renamed `lsc.copy_bytes`), not libc.
3. The internal helper's disassembly (`ldr q0`/`ldr q1`/`str q1`/`str q0`,
   a 32-byte NEON block per iteration, `ldrb`/`strb` tail) confirms Apple
   clang 21 `-O2` keeps the volatile access as a real vector load and
   store, with no stack frame in the helper itself.
4. `lsc ir bench/efficiency/cow_copy.lsc`: zero occurrences of
   `call void @llvm.memcpy` (all rewritten to the internal helper) in the
   emitted module.

## 6. Results

Measured on this Mac mini, Apple clang 21 `-O2`, `cargo build --release`,
median of 5 runs via `/usr/bin/time -p`, load average 11 to 12 throughout:

| Benchmark | Before (byte loop) | After (32-byte vector loop) |
| --- | ---: | ---: |
| `cow_copy.lsc` (100 copies of an 8 MB list) | 0.14 s | 0.03 s |
| `cow_copy.c` (`memcpy` baseline, for reference) | 0.02 s | 0.01 s |
| `concat.lsc` (1,000,000 appends to one string) | 0.04 s | 0.03 s |
| `push.lsc` (1,000,000 list pushes and a sum) | 0.01 s | 0.01 s |
| `closure_map.lsc` (10 rounds of `xs.map` over 1,000,000 items) | 0.09 s | 0.07 s |

`cow_copy` (the benchmark this fix targets, dominated by large copies)
improves about 4.7-fold and closes most of the earlier 12-fold-plus gap to
`memcpy`; the small remaining gap is the vector loop's 32-byte granularity
against the platform `memcpy`'s larger unrolled blocks and prefetching.
`concat` and `closure_map`, whose copies are smaller and less frequent,
improve modestly. `push` grows a list's backing array in place more often
than it copies it, so it shows no measurable change at this timer
resolution; the "before" numbers above use a scratch build with the wide
loop's mask forced to 0 bytes (falling through to the same byte tail the
original loop used), rebuilt back to the real fix afterward, so the
comparison isolates this one change.

`cargo test --release`: all suites passed (0 failures). `cargo clippy
--release --all-targets -- -D warnings` and `cargo fmt --check` passed with
no output.
