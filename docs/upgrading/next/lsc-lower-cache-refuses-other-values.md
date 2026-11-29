---
kind: break
fix: none
pr: 2523
---

# `LSC_LOWER_CACHE` takes only `off`, `verify` or `on`

1. What changed. lsc2's lowering cache (S2a) read any value of
   `LSC_LOWER_CACHE` other than `off` and `verify` as `on`, so a
   misspelt `verify` built without checking anything. `lsc build` now
   refuses any other value, with the build cache on or off. Unset, or
   `on`, is the cache on, as before.
2. What they see.

   ```
   error: LSC_LOWER_CACHE=verfy is not a mode of lsc2's lowering cache: write off, verify or on, or leave it unset for on
   ```

3. Who it hits. Only someone who sets `LSC_LOWER_CACHE` to another value.
   It came with S2a on Nov 7; no consumer, tool or test in this
   repository sets one.
4. What to do. Write `off`, `verify` or `on`, or unset it.
