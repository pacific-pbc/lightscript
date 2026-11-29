---
n: 34
kind: break
fix: none
pr: lsc/test-tool
---

# Test files, `x.test.lsc`, with `describe` and `it`; other builds leave them out of a folder

1. What changed. A file named `x.test.lsc` is a test file: it holds
   `describe "..."` and `it "..."` blocks, and `lsc test <dir>` builds a
   folder's `.lsc` files with its test files and runs each `it`
   (docs/l10-test-tool.md, `lsc doc testing`). Every other build of a
   folder (`lsc run dir`, `build`, `check`, an import of the folder, the
   files lsc carries, lsc2's module folders) leaves its `*.test.lsc` files
   out. A file named on the command line, as `lsc run x.test.lsc`, is read
   as before. `describe` and `it` stay ordinary names outside test files.
2. What they see. A folder program that used a file named `*.test.lsc`
   as one of its own files no longer finds that file's items: the build
   fails with an unknown-name error, or `no fn main()` when that file held
   `main`. A file holds only declarations, so leaving one out breaks the
   build or removes items nothing used, with one exception: if the
   left-out file declared a top-level item named like a built-in, the
   other files' uses now reach the built-in. No consumer has such a file.
   A `describe` or `it` block in a file that is not a test file is an
   error that says to rename the file.
3. Who it hits. No consumer, on the Nov 5 scan. Project F has 13
   `*.test.lsc` files (`tools/*.test.lsc`,
   `tools/merge-latency/tests/main.test.lsc` and
   `tools/mirror-sweep/tests/main.test.lsc`); each is a program with a
   `fn main` that project F runs by name, as `lsc run tools/x.test.lsc`, so
   it runs as before, and `lsc test` passes over a folder whose test files
   are all such programs. Projects Q, P and N, project C's mirror,
   project S and project T have none.
4. What to do. Nothing for a test file named on the command line. To
   build a folder whose `*.test.lsc` file is part of the program, rename
   that file: `x.test.lsc` to `x_check.lsc`, or move its checks into
   `it` blocks.
