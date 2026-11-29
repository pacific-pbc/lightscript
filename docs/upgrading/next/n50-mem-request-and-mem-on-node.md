---
n: 50
kind: break
fix: none
pr: 887
---

# `mem.request`, and `mem` on node

1. What changed:
   1. `mem.request(n) -> Budget | OutOfMemory` asks for room for `n`
      more bytes now. Under `--memory` it raises the budget by `n`;
      without a cap it maps the room unless the heap has it. Where the
      system refuses, the program gets `OutOfMemory` at that line
      instead of a stop later ("Memory budgets" in docs/reference.md).
   2. `Budget(bytes: int)` and `OutOfMemory(message: String)` are new
      built-in names, which a program's own top-level item may not take
      (docs/upgrading/next/builtin-names-reserved.md); `lsc fix` renames such an item.
   3. Node runs `mem`: `mem.budget()` is V8's heap limit, `mem.used()`
      its used heap and `mem.stackBudget()` 0. Before, `--target node`
      refused a function that listed `mem`. Node still refuses `--memory`
      and `--stack`, and `lsc caps --target node` now says "mem: runs on
      node".
   4. `mem.budget()` and `mem.stackBudget()` are `int in
      0..9223372036854775807`, no longer `1..`: both are 0 with no cap,
      the hosted default since the growable heap and stack, so a range
      of `1..` let the checker prove a division by them safe.
2. What they see. Only item 1.4 can stop code that compiled: a division
   or a ranged parameter that relied on a budget of 1 or more is now
   "cannot prove that the value fits" or a division the checker cannot
   prove nonzero.
3. Who it hits. A search of five downstream projects
   on the Mac (Nov 5) found no `mem.budget()`, `mem.stackBudget()` or
   `mem.used()`. One project's `service Budget`
   (app/gateway/runtime.lsc, at its commit of Nov 3) takes the new
   built-in name, which `lsc fix` renames `MyBudget`
   (docs/upgrading/next/builtin-names-reserved.md); no consumer has an
   item named `OutOfMemory`.
4. What to do. Test the budget first, as in `if b > 0:`, where 0 means
   no cap.
