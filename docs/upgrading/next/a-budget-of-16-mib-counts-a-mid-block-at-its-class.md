---
kind: behaviour
fix: none
pr: 10477
---

# Under `--memory` of 16 MiB or more, lsc2 counts a block of 8 KiB or more whose class is under 1 MiB at its size class where the budget has room, so `mem.taken()` can read more

From the `lsc/lsc2-hup-budget-growth` change.

1. What changed. Under a `--memory` budget of 16 MiB or more, lsc2 takes
   a block of 8 KiB or more whose class is under 1 MiB at its size class,
   as its growable heap does: its size rounded up to a multiple of the
   largest power of two no more than an eighth of it, so up to an eighth
   more. Bumped blocks use their class when the budget permits,
   including in a new chunk. They use their exact size when only that
   fits the budget or the current chunk. Blocks cut from freed space use
   their exact size. Under every budget, for a block under 1 MiB, it also
   tries the freed blocks before it takes a new chunk, merging them when
   its gate lets it, not only once an allocation fails. The probe of this fix,
   whose buffers shift in size, no longer grows `mem.taken()` until the
   budget is full (176 MB and rising under 512 MiB; now flat at about 17
   MB), and `mem.request(n)` still raises the budget by exactly `n`.
2. What they see. `mem.taken()` can read up to an eighth more for such a
   block: a 9,000-byte buffer takes a block of 9,216 bytes, where it took
   9,040. A list or byte buffer in such a block takes the class's room as
   capacity, so a loop that fills a list until `tryPush` gives `null` can
   hold more elements before the budget refuses: under `--memory 40_mib`
   a `List<int>` reaches 2,359,136 elements, where it reached 2,097,152.
3. Who it hits. A program built with `--memory 16_mib` or more that
   compares `mem.taken()` with a fixed number, that counts the elements
   it fits before a refusal, or that runs right at its budget's edge. Where the budget's room, or the heap's current chunk,
   holds only the block's own size, the block takes that; a block cut
   from freed space is cut at its own size, as before, and reusing freed
   space does not increase `mem.taken()`. The extra of a class block
   bumped from new space counts against the budget, so a later
   allocation at the edge can be refused a little sooner.
4. What to do. Nothing in code. Size work by `mem.budget()` and the try
   forms' `null`, as the reference says of `mem.taken()`, whose count
   depends on the allocator (docs/reference.md, "Memory budgets", item 2).

## Behaviour change

Under `--memory` of 16 MiB or more, lsc2 takes a block of 8 KiB or more
whose class is under 1 MiB at its size class, up to an eighth more than
its own size, where the budget permits, a new chunk included, and at
its own size where only that fits the budget or the current chunk; a
block cut from freed space, or tried again after a failed mapping, is
cut or sized from its own size (next release). `mem.taken()` can read more
for such blocks, and that probe, whose buffers shift in size, no
longer grows it until the budget is full (flat at about 17 MB under 512
MiB). `mem.request(n)` still raises the budget by exactly `n`.

Not loud: ☑️ how much of the budget a block takes depends on its size at
run time, which no compile error can see, and no block is refused for
its class: one that the budget's room, the current chunk or a freed run
holds at its own size takes that size, also after a failed mapping
(the maintainers' call, Nov 17; tests/heap_exhaustion.rs,
`a_budget_heap_fits_a_block_at_its_own_size_when_mapping_fails`).
