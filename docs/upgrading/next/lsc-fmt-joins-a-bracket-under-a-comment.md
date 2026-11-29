---
kind: behaviour
fix: none
pr: 18712
---

# `lsc fmt` joins a bracket that fits its line when a comment sits above it

1. What changed. The comments above an opening bracket are no longer part
   of the bracket's group when `lsc fmt` measures whether the group fits
   its line. A destructuring, tuple, list or parenthesised expression
   under a `//` comment that fits its line is now written on one line,
   as the same code with no comment above it always was:

   ```lsc
   // the order and the paths
   (order, only_paths) = fxVisitOrder(program)
   ```

   Before, the comment counted as not fitting, so the bracket broke one
   item per line.
2. What they see. `lsc fmt --check` flags files it passed before: each
   such bracket that the old release broke across lines. In this repo,
   331 files changed (the reformat commits).
3. Who it hits. Any repo whose `lsc fmt --check` runs in CI, at its
   first pin bump to a release built from the reformat change.
4. What to do. Reformat in a commit of its own, with the new release:
   `lsc fmt --write <files>`, the files `lsc fmt --check` names.

## Behaviour change

`lsc fmt` writes a bracket that fits its line on one line when a comment
sits above it, so `lsc fmt --check` flags such brackets the older release
broke across lines (next release).

Not loud: ☑️ a layout change compiles the same program, so no compile
error can see it; `lsc fmt --check` names each file (the maintainers' call,
from a review).
