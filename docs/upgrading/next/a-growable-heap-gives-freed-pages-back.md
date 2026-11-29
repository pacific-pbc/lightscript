---
kind: behaviour
fix: none
pr: 13215
---

# On Linux, a growable heap gives the operating system back the pages of the small blocks a program freed, so its resident size falls after a burst

From a finding that the long-running sessions of a large agent harness
stay at their largest burst.

1. What changed. Before, a program built without `--memory` never gave
   back a block under 1 MiB once the program had freed it: the block
   waited on the heap's free list, and its pages stayed resident, so a
   long-running program stayed at the resident size of its largest burst
   (a session stepped from about 1 GiB to 4.0 GiB in one burst and
   stayed there). Now, on x86_64 and arm64 Linux, once a program has freed
   64 MiB since the last time, has spent 10 seconds since then using less
   than half a core, or 60 seconds whatever it used, and then frees 1 MiB
   more, the heap merges its freed blocks where they lie side by side and
   gives the operating system back the whole pages of each run, with
   `madvise(MADV_DONTNEED)`. A run too small to give back a 64 KiB span
   stays as separate blocks on their lists, so a program reusing those
   sizes keeps reusing them. A large pool goes back in parts, a second
   apart in a program that idles and 10 seconds apart in one that stays
   busy. The blocks stay on the heap's lists; a page given back is zeroed
   by the kernel when the heap next hands it out (compiler/lsc2/heap.lsc,
   `trimOps`).
2. What they see. `mem.resident()`'s `r.bytes`, and the process's RSS
   in `ps`, top and its cgroup, fall after a burst is freed, where they
   stayed at the peak before: a program that made and dropped 150,000
   strings of 1,000 bytes went from 315 MB resident to under 7 MB within
   30 seconds of mostly idle churn, where before it stayed at 316 MB
   (tests/lazy_memory.rs). `mem.taken()` does not change. A program that
   ends within 10 seconds of first freeing 64 MiB, or that stays busy and
   ends within 60, as the compiler's builds do, sees no change, and one
   that frees nothing more after a burst keeps its freed blocks until it
   does.
3. Who it hits. Long-running programs, such as agent sessions and a mail
   daemon, whose memory now falls after a burst. A busy one pauses about
   0.1 s for each part, at most one a minute, or each 10 seconds while a
   large pool goes back. A test that compares `mem.resident()` after a
   free with the peak may see a smaller number. A `--memory` build, a
   `--checked-heap` build, and macOS, bare metal and wasm32 builds are
   unchanged.
4. What to do. Nothing in code. `LSC_HEAP_TRIM=0` in a program's
   environment turns trims off, so it behaves as before; any other value,
   or none, leaves them on.

## Behaviour change

On Linux, a program built without `--memory` gives the operating system
back the pages of the blocks under 1 MiB it freed, once it has freed 64
MiB since the last time, has idled for 10 seconds or run for 60, and then
frees 1 MiB more (next release). So `mem.resident()` and the process's
RSS fall after a burst is freed, where they stayed at the peak;
`mem.taken()` is unchanged. `LSC_HEAP_TRIM=0` turns it off.

Not loud: ☑️ how many pages a program holds is not part of its source,
and no compile error can see when a program frees; nothing a program
computes changes but `mem.resident()`'s numbers (Nov 20).
