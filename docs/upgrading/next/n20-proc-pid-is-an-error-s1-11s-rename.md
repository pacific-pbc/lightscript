---
n: 20
kind: break
fix: lsc fix
pr: lsc/shims-checker
---

# `proc.pid()` is an error (S1-11's rename)

1. What changed. `proc.pid()`, which the 2026-11 release compiles with a
   warning (item 6), is a compile error on native and node, as every
   other renamed built-in's old spelling is. No rename has a warning
   phase any more: a rename is an error in the release that makes it,
   and `lsc fix` rewrites it (docs/m21-lsc-fix-and-naming.md, item 3).
2. What they see:

   ```
   error: `proc.pid` is now `proc.selfPid`
     help: `lsc fix` rewrites it
   ```

3. Who it hits. A project that has not run `lsc fix` since item 6. At
   the commits of N21's proof: project Q (11 calls), project C
   (5), project F (2, and 1 in a comment) and project P (1, and 1 in a
   comment).
4. What to do. Run `lsc fix`, as for item 6.
