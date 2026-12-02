---
kind: behaviour
fix: none
pr: 37320
---

# `lsc fmt` drops the comma before an operator item that fits its line

1. What changed. In a call or list that `lsc fmt` breaks one item per
   line, the item before an operator expression (`a > 0 or b < 0`,
   `x + y`) no longer always ends in a comma. It gets one only when the
   operator item itself wraps, and so starts with an inserted `(`:

   ```lsc
   y = f(
     long_name_one
     g(long_name_one)
     long_name_one > 0 or long_name_one < 0
     long_name_one
     null
   )
   ```

   Before, `g(long_name_one)` was written `g(long_name_one),`, so one call
   had commas after only some of its items.
2. What they see. `lsc fmt --check` flags files it passed before: each
   such comma the old release wrote. A large repo can see thousands
   of files change in one reformat.
3. Who it hits. Any repo whose `lsc fmt --check` runs in CI, at its
   first pin bump to a release built from this change.
4. What to do. Reformat in a commit of its own, with the new release:
   `lsc fmt --write <files>`, the files `lsc fmt --check` names.

## Behaviour change

`lsc fmt` writes no comma before an operator item of a broken list that
fits its line, so `lsc fmt --check` flags such commas the older release
wrote (next release).

Not loud: ☑️ a layout change compiles the same program, so no compile
error can see it; `lsc fmt --check` names each file.
