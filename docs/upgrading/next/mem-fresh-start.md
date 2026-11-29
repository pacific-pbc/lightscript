---
kind: new
fix: none
pr: 27577
---

# `mem.freshStart()`: a long-lived process starts its next work on new memory

1. What changed. `mem.freshStart()` (needs `mem`, gives `null`) gives back
   the whole pages of the heap's freed blocks where it can, then forgets
   every freed block on the heap's lists (each thread's small cache of
   freed blocks is kept and still reused). The blocks made after it come
   from new memory, side by side, as a fresh process's do, and blocks
   freed after it are taken again as before. Live blocks are never
   touched, and it holds the heap's lock, so other tasks may run.
2. Why. A process that drops a large structure and builds another took
   the new one's blocks from the old one's freed blocks, scattered over
   gigabytes: the resident build server's builds took 11% more cycles
   for the same work, with 1.78 times a fresh process's TLB misses
   (measured on a benchmark host, Nov 26).
3. Costs. Forgotten blocks whose pages could not be given back (runs of
   freed blocks shorter than 64 KiB) stay resident. It leaks by design:
   every freed block not given back as a whole page is never reused, and
   its pages stay resident and its bytes stay in `mem.taken()` for the
   life of the process, so it suits only a process that recycles itself,
   as the build server will, and a program that calls it in a loop grows
   without bound.
4. Where it does nothing: under `--memory`, in a checked build, on
   targets with no `madvise` (macOS today) and on node.
5. `LSC_HEAP_TRIM=0` stops the heap's own trims, not this call's: a
   program that calls it asks for those pages back. Under the switch the
   heap's trims stay off after the call.

#### What to do

Nothing: no program calls it until it is written in.
