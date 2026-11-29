---
kind: behaviour
fix: none
pr: lsc/heap-large
---

# `mem.taken()` falls when the heap gives a large freed block back to the operating system

From long-running agent sessions (Nov 13).

1. What changed. With the growable default (no `--memory`), lsc2's heap
   gives a freed block of 1 MiB or more back to the operating system
   once it keeps 64 MiB of them, and gives one over 64 MiB back at once.
   `mem.taken()` still counted each such block as taken, so it only
   grew: it now leaves out the bytes of those blocks, so it is the bytes
   the heap holds now and can fall. A block the heap keeps for reuse
   still counts. Under `--memory`, `mem.taken()` stays the bytes taken
   from the budget so far, as before.
2. What they see. A program that each round reads a buffer 1 MB larger
   than the last from 66 MB, keeps a copy and drops the previous one:
   after 12 rounds, `mem.taken()` was 1,716,037,744 while the process
   held 141 MB; it is now 144,036,688. In agent sessions the old count
   reached 20 GB with the process flat.
3. Who it hits. Code that takes the difference of two `mem.taken()`
   reads as the bytes allocated between them, or that assumes the count
   never falls: a difference can now be negative. Tests in this repo
   that read it check that a difference stays below a bound, which a
   lower count only helps.
4. What to do. Nothing in code for a bound. Where code subtracts two
   reads and needs a count of 0 or more, take `.max(0)`. As before, the
   count depends on the allocator: compare it with itself, not with a
   fixed number (docs/reference.md, "Memory budgets", item 2).

## Behaviour change

With the growable default, `mem.taken()` leaves out the large freed
blocks the heap has given back to the operating system, so it can fall
(next release). It used to count every large block ever made: a program
that dropped a slightly larger buffer each round showed 1.7 GB after 12
rounds while it held 141 MB, and 20 GB in agent sessions. Under
`--memory` it is unchanged. Code that subtracts two reads may now get a
negative difference; take `.max(0)` where that matters.

Not loud: ☑️ whether a read falls depends on the sizes and the order of
a program's frees at run time, which no compile error can see, and the
new count is closer to what the reference says it is: the bytes the
heap has taken from what it mapped and still holds, which leave out a
mapped chunk's unused rest and the emergency reserve (lsc-heap-large,
Nov 13).
