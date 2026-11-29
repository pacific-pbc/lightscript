---
kind: new
fix: none
pr: 1041
---

# `mem.split(n)` narrows `mem`

1. What changed: `f[mem.split(n)](x)` lets `f` request at most n bytes
   in all with `mem.request`; inside, `mem.budget()` reads n and
   `mem.taken()` the bytes its requests took ("Memory budgets" in
   docs/reference.md). It runs on native and node.
2. What they see. Nothing that compiled changes. `mem.split(n)` written
   as an expression, which was "unknown capability operation", is now
   "`mem.split(n)` is a narrowing, not an operation", with the call to
   write instead.
3. Who it hits. No one: no consumer uses `mem` (N50).
