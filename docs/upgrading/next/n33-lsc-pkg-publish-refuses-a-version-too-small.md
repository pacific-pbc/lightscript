---
n: 33
kind: break
fix: none
pr: lsc/registry-publish-check
---

# `lsc pkg publish` refuses a version too small for its change

1. What changed. `lsc pkg publish` compares the package's public surface
   with its line's release below the new version, and the release above
   it, and refuses a version too small for the change: a removal or a
   changed signature needs a new major (in a `0.y` line, a new minor), an
   addition a new minor. A package's declared capabilities may no longer
   widen within a line ([P6](../../p6-publish-check.md)). Where lsc2
   stands aside at a surface, the publish goes on without the comparison
   that surface is needed for, and prints a warning that names the
   version published and the comparison it skipped, such as ``warning: the
   public surface of `lsc/util` 1.1.0, the release before 1.2.0 in its
   line, was not read, so 1.2.0 is not compared with it``.
2. What they see:
   ```
   `lsc/util` 1.2.0 has a breaking change since 1.1.0: publish it as 2.0.0
     breaking: removes `fn two() -> int in 0..10`
   ```
3. Who it hits. Only a package's publisher. No consumer publishes: a
   search of apps A to D and app G's checkouts on
   the Mac, Nov 5 2026, finds no `lsc pkg publish`.
4. What to do. Publish the version the error names, or drop the change.
