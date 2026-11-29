---
kind: new
fix: none
pr: 1360
---

# A node module carries only the runtime it uses, without comments

1. What changed. `lsc build --target node`, with or without `--main`,
   used to write the whole JS runtime into each module, comments and
   all: a library of two small functions was 254 KB raw and 75 KB
   gzipped. Each module now keeps only the runtime declarations its code
   reaches, and drops the runtime's comments, blank lines and trailing
   spaces. That library is now about 8.4 KB raw and 2.4 KB gzipped, with no
   bundler. A program keeps its header comment, and the `math` runtime
   its licence notices. No source changes, so `lsc fix` has nothing to
   do.
2. What stays the same. Each export, a program's output and its exit
   status. What a host can still notice: a stack trace's line numbers in
   the runtime, and less work at load. A module drops a snapshot or a
   capture that nothing in it reads, so, for example, a library that
   never prints no longer reads `process.stdout`, and node no longer
   opens that stream when the module loads.
3. docs/j1-js-backend.md ("Small modules") has the sizes.
