---
kind: behaviour
fix: none
pr: 38410
---

# Single-file package search stays inside its checkout

1. `lsc run`, `lsc check`, `lsc fix`, `lsc build` and `lsc test` of a named
   `.lsc` file look for `package.lsc` no higher than the nearest repository
   root. A `.git` directory or a worktree/submodule's `.git` file marks
   that root. Its own `package.lsc` still counts; a manifest above it does not.
2. Put the program's package manifest inside its checkout rather than
   relying on one in a parent folder. A source outside any checkout
   keeps the previous upward search. A nearer `deps.lsc` still stops
   the package search.

## Behaviour change

A stray `package.lsc` above a checkout no longer supplies dependencies
or package settings to a named source inside it. Imports supplied only
by that outside manifest now fail to resolve. Standalone programs that
need none of its dependencies can still compile unchanged.

Not loud: ☑️ This fixes the search boundary itself; a file using no
outside dependencies has no source
construct to reject. Regression coverage is in
compiler/lsc/package_file.test.lsc.
