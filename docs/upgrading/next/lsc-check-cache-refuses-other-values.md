---
kind: break
fix: none
pr: 6879
---

# `LSC_CHECK_CACHE` takes only `off`, `verify` or `on`, and every cache mode is read before a run's hit

1. What changed. lsc read any value of `LSC_CHECK_CACHE` other than `off`
   and `verify` as `on`, so a misspelt `verify` built without checking
   anything. `lsc build` and `lsc check` now refuse any other value, as
   they refuse one of `LSC_LOWER_CACHE` and `LSC_LINK_CACHE`. `lsc run`
   and `lsc test` now read all three before any hit of the run cache:
   before, a run or test whose program was kept ran it without reading
   them, so a bad value went unrefused, and `off` or `verify` was not
   honoured. Now a bad value is refused there too, and `off` or `verify`
   runs that run or test without the run cache (it builds, with the mode
   honoured, and keeps nothing). Unset, or `on`, is as before.
2. What they see.

   ```
   error: LSC_CHECK_CACHE=verfy is not a mode of lsc2's check cache: write off, verify or on, or leave it unset for on
   ```

   and, from `lsc run` or `lsc test` of a program it had kept, the same
   line for `LSC_LOWER_CACHE` or `LSC_LINK_CACHE`.
3. Who it hits. Only someone who sets one of the three to another value,
   or sets `off` or `verify` and runs a kept program. No consumer, tool or
   test in this repository does.
4. What to do. Write `off`, `verify` or `on`, or unset it.
