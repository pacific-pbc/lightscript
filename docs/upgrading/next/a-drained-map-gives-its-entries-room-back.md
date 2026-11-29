---
kind: behaviour
fix: none
pr: 17950
---

# A large Map that drains gives its entries buffer's room back on x86_64 Linux

From part B's follow-up of the jobs store.

1. What changed. A Map or Set of 262,144 entries or more that loses most
   of its keys shrinks its index a step at a time (part B). It now also
   cuts its entries buffer down to the smaller index's room, in place:
   the buffer's tail pages go back to the operating system with no copy
   (runtime/maps.lsc, `trimEntries`; the heap's `shrink`). Before, the
   buffer kept its peak room until the map fell below 131,072 entries.
   This happens on x86_64 Linux with the growable default. Under
   `--memory`, under `--checked-heap` and on other targets the buffer
   keeps its room, as before.
2. What they see. A `Map<int, int>` loaded with 1,000,000 keys and
   drained to 140,000: `mem.taken()` 59 MB where it was 71 MB, and
   resident memory 55 MB where it was 65 MB (bench/efficiency/map_drain.lsc,
   Nov 22). No new stall: the cut is one mremap(2) call, under 2 ms in
   the bench, and no removal took 2 ms or more that did not on main.
3. Who it hits. Code or tests that read `mem.taken()`, `mem.resident()`
   or VmRSS after a large map drains and compare it with a fixed figure:
   the reading is lower now. A bound only gains.
4. What to do. Nothing. To see a program's own share apart from the
   freed large blocks the heap keeps for reuse, use `mem.kept()`
   (docs/upgrading/next/a-mem-kept-operation.md).

## Behaviour change

On x86_64 Linux with the growable default, a large Map or Set that
drains gives its entries buffer's spare room back to the operating
system once its index shrinks, so `mem.taken()` and resident memory fall
(next release). Before, the buffer kept its peak room until the map was
below 131,072 entries: a map that rose to a million keys and drained to
140,000 held 12 MB more.

Not loud: ☑️ whether a map shrinks depends on how many keys it loses at
run time, which no compile error can see, and every reading only falls
toward what the program's maps hold (the maintainers' call, Nov 22).
