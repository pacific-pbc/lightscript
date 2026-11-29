---
kind: behaviour
fix: none
pr: 3711
---

# Under `--memory`, lsc2 counts a large block the program freed as room again, so a budget can allow more than the Rust lsc's arena did

From the budgets2-trypush change (a review of the earlier budget work).

1. What changed. Under a `--memory` budget, when the budget runs short,
   lsc2 gives the operating system back the large blocks the program has
   freed and counts their bytes as room again, wherever they lay. The
   Rust lsc's heap under `--memory` is one arena of the budget's bytes,
   so a block there needs one unbroken run of it, and a list that
   doubles its buffer can be refused with little more than half the
   budget in use. So under lsc2, which `lsc` runs on our machines
   and everywhere after the cut-over, a try form can give `null`,
   and an allocation that cannot fail can stop the program, later than
   under the Rust lsc. Neither holds more than the budget and its
   emergency reserve (docs/reference.md, "Memory budgets", item 4), and
   under both, small blocks freed apart from each other can still leave
   a block refused below the budget.
2. What they see. `now xs.tryPush(7)` on a `List<int>` until it gives
   `null`:

   | `--memory` | Rust lsc | lsc2 |
   |---|---|---|
   | 40_mib | 2,097,152 | 2,097,152 |
   | 56_mib | 2,097,152 | 4,194,304 |
   | 100_mib | 4,194,304 | 8,388,608 |

   `xs.push(7)` stops the program later the same way: at 56 MiB, at the
   2,097,153rd push under the Rust lsc and the 4,194,305th under lsc2.
3. Who it hits. A program built with `--memory` whose large blocks come
   near the budget: it can run further before a try form gives `null` or
   the heap stops it. A search of our own projects
   finds `--memory` in two builds (1 GB and 64 MB), neither of which
   counts on where the budget refuses.
4. What to do. Nothing in code. A test that compares how many
   allocations a budget allows, or where it stops a program, with a
   fixed number may see a larger one: size work by `mem.budget()` and
   the try forms' `null`, as the reference says of `mem.taken()`, whose
   count depends on the allocator too (docs/reference.md, "Memory
   budgets", item 2).

## Behaviour change

Under `--memory`, lsc2 counts a large block the program freed as room
again once the budget runs short, wherever it lay (next release).
The Rust lsc's heap was one arena of the budget's bytes, where a block
also needed one unbroken run, so a growing list could be refused, or
stop the program, with little more than half the budget in use:
`tryPush` on a `List<int>` gave `null` after 2,097,152 pushes at 56 MiB,
where lsc2 gives 4,194,304. Neither holds more than the budget and its
emergency reserve. A test that compares such a count, or the place a
budget stops a program, with a fixed number may see a larger one; size
work by `mem.budget()` and the try forms' `null`.

Not loud: ☑️ where a budget refuses depends on the sizes and the order
of a program's allocations at run time, which no compile error can see,
and the program holds no more than its budget and reserve either way
(Nov 8).
