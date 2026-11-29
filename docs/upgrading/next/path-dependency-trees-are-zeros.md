---
kind: behaviour
fix: none
pr: 6850
---

# package.lock records a path dependency's tree as zeros, so editing it no longer makes its dependents' locks stale

At the project lead's request (Nov 13).

1. What changed. `lsc pkg lock` writes `tree   sha256:` and 64 zeros for
   every `path` dependency, not the hash of its files. `lsc pkg lock
   --check` therefore no longer fails because a path dependency's files
   changed. It still fails when a dependency is added, removed or moved,
   or when its capabilities change, and still refuses a link inside a
   path dependency. A build never compared a path dependency's tree, and
   registry packages keep their hashes.
2. What they see. The first `lsc pkg lock --check` after upgrading says
   the lock is not current, since its path entries hold the old hashes:
   run `lsc pkg lock <dir>` once and commit the diff, every path entry's
   tree turned to zeros. After that, an edit to a path dependency leaves
   the lock as it is.
3. Who it hits. Anyone whose CI runs `lsc pkg lock --check` with path
   dependencies, once. Two branches that edit a shared path dependency no
   longer conflict in its dependents' locks.
4. What to do. Run `lsc pkg lock <dir>` in each locked folder and commit.

## Behaviour change

`lsc pkg lock` records a path dependency's tree as 64 zeros, and `lsc pkg
lock --check` no longer fails on a path dependency's file edits; it still
fails on a change of the dependency set, a directory or capabilities.
tests/packages.rs, `the_lock_file_gates_a_change_of_capabilities`, holds
it.

Not loud: ☑️ a lock is `lsc pkg`'s own file, not a program's source, so
no compile error can catch it; the first `--check` after upgrading says
the lock is not current and how to rewrite it (the project lead's
call).
