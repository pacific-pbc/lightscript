# Growable native heap

Hosted native programs built without `--memory` request additional anonymous
mappings when live allocations and reusable free blocks need more storage.
There is no compiler-defined maximum heap size. The OS can still refuse a
mapping or terminate a process under memory pressure. `--memory SIZE` remains
an opt-in fixed arena cap with the existing physical-memory and address-space
checks. Hosted task stacks also grow on demand, independently of the heap;
`--stack SIZE` selects a finite stack budget.

The compiler represents the default internally as `DEFAULT_MEMORY = 0`;
zero is not an accepted `--memory` size. This sentinel does not apply to
freestanding programs: their boot-provided region remains the heap boundary.

The allocator reuses its address-ordered free tree and per-worker caches.
After a miss it reclaims every worker cache and retries before growing.
A block that a growable heap carves from its free tree is a generic block
(docs/e2-allocator.md). While the program's threads do not contend, a cache
cell keeps such blocks up to 16 KiB, headers included, the share set
at the former 64 MiB default (`genericShare` in
runtime/heap.lsc); once they contend, a cell keeps one, as the cache design has it.
A new mapping holds an immutable 16-byte descriptor followed by its payload.
The mapping size is at least 64 MiB, the arena that a hosted program
reserved before, or large enough for the request. If the larger mapping
fails, the allocator retries with only the requested bytes plus metadata.
Mappings never move or unmap while the program runs; releasing objects
returns their storage for reuse. Resident pages are supplied lazily by the
OS, as with the previous capped arena.

The heap keeps one bump region: the unused tail of one mapping. When no free
block fits a request, the allocator cuts a fresh block from that region, as
the capped arena cuts one from its unused end. A fresh block has no
provenance bit, so a small one always returns to its per-worker cache cell
when it is freed. After a new mapping, the payload or the old region,
whichever has more room left after the request, becomes the region; the
other joins the free tree.

The allocator lock serializes growth and free-tree changes. Descriptor
publication uses release/acquire ordering for lock-free cache membership
checks. Free-block coalescing finds neighbours in the free tree, without
reading an assumed adjacent header across mapping boundaries. The descriptor
gap prevents coalescing distinct mappings even when the OS places them next
to each other.

A fallible allocation returns null when the OS refuses storage. An
infallible allocation first spends the heap's 4 MiB emergency reserve, a
mapping beside the first segment that nothing touches until then, and goes
on; the heap is then short, and each fallible allocation fails until a
freed block can hold a new reserve (the memory-requests design; docs/reference.md "Memory budgets").
One the spent reserve cannot hold uses the existing flush, terminal
restoration and SIGKILL path and writes:

```
lsc: out of memory: the operating system refused a heap allocation
```

This change belongs to newly built binaries. Older binaries retain the heap
policy and limits compiled into them.

## Cost against the capped arena

Two choices keep the growable heap about as fast as `--memory 64_mib`. A first
change measured both on Linux x86_64, on main before RC3:

1. The bump region. Before it, every block came from the free tree with
   the provenance bit. A cache cell keeps only 16 KiB of such blocks
   (runtime/heap.lsc, `genericFits`), so the other frees took the allocator
   lock and the tree. 80 rounds of 200,000 short strings took 14 to 22%
   longer than with `--memory 64_mib`; with the bump region, 1.6% longer.
2. The 64 MiB floor. With a 1 MiB floor, a list that doubled to 8 MiB left
   a chain of 1, 2 and 4 MiB mappings. Their freed buffers could not merge
   across mappings, so each copy needed fresh pages. With the bump region
   and a 1 MiB floor, bench/efficiency's cow_copy took 6,142 page faults,
   against 4,167 with `--memory 64_mib`, and 31% more time.

With both, against the same build with `--memory 64_mib --stack 16_mib` (31
paired runs; the noise between two copies of one binary is about 1 to 3%):
concat -0.7%, cow_copy -0.2%, alloc_serial -1.3%, map_int -2.9%,
map_string -3.6%, push -1.3%, spawn +0.7% (61 runs), and the
200,000-string rounds -0.4% (21 runs). cow_copy took 4,182 page faults.

A second change ported them onto main and measured the default against `--memory 64_mib
--stack 16_mib` on an Apple Silicon Mac, in two runs at a load of 5 to 7 and
of 18 to 25 (7 to 41 paired runs). The 200,000-string rounds took 4 to 6%
less time, then 1 to 6% more, spawn 3 to 10% more and cow_copy 4 to 15%
more. cow_copy took the same 1,660 page faults and 19 MB resident either
way. `--memory 64_mib` alone gives its gain and `--stack 16_mib` alone does not,
so the growable heap costs cow_copy about 5 ms of user time there (0.033 s
against 0.028 s); the cause is not yet known. Against main without them,
the string rounds took 24% less time on the Mac and on a loaded Linux
x86_64 host, and cow_copy took 1,665 page faults, not 2,156.
