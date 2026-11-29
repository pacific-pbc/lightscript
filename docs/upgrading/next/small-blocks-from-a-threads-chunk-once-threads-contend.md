---
kind: behaviour
fix: none
pr: 1547
---

# Once a program's threads contend for the heap, each takes its small blocks from a chunk of its own

From the ship-speed-units-par change (runtime heap thread chunks).

2. What they see. Faster parallel allocation (stage 1's parallel parse
   of a large application). Under `--memory`, `mem.taken()` counts each chunk whole when
   its thread takes it, so it can read up to 64 KiB per thread more than
   the bytes the blocks take, plus the small blocks left over from each
   chunk, which wait in the thread's cache. A chunk skips the heap's free
   holes under 4 KiB, so `mem.taken()` can also rise by a chunk while
   such holes sit unused. It never reads less, and the budget never
   allows more. Small blocks sit at other addresses. The rest of a chunk
   goes back to the heap's free blocks before any allocation fails or the
   heap grows for an allocation, but it does not rejoin the heap's
   untouched end: near its budget, a contending program can be refused a
   large block that one free run would have held, by up to a chunk per
   thread. `mem.request` on a growable heap does not count a chunk's
   rest, as it does not count the caches.
3. What to do. Nothing. A test that prints an exact `mem.taken()` from a
   program whose threads allocate in parallel prints a coarser fact, as
   tests/programs/mem-budget.lsc does.

## Behaviour change

Once a program's threads contend for the heap's lock, each takes its
small blocks from a chunk of its own (next release). Under `--memory` of 16 MiB or more, `mem.taken()`
then reads up to 64 KiB per thread above the bytes the blocks take,
since a chunk counts whole when its thread takes it, and more while
free holes under 4 KiB, which a chunk skips, sit unused; it never reads
below them, and the budget never allows more than its bytes. Near the
budget, a large block can be refused where the whole budget had room,
by up to a chunk per thread, since a chunk's returned rest does not
rejoin the heap's untouched end. Small blocks are placed at other
addresses. A program whose threads never contend for the lock, and
every program with one thread, allocates and reads `mem.taken()` as
before.

Not loud: ☑️ whether threads contend depends on how they run, not on
the program's text, so no compile error can mark it, and the readings
of a parallel program's `mem.taken()` already depended on how its
threads interleave.
