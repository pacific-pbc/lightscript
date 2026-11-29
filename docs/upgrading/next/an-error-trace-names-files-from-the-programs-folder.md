---
kind: behaviour
fix: none
pr: 8048
---

# An error trace names each file from the program's folder, so most programs' bytes are the same however their path is written

From the path-free program places change.

1. What changed. A place in an error trace, `function (file:line)` in
   `e.trace()` and in `main`'s error report, names its file relative to
   the program's folder: the folder of the file `lsc run` or `lsc build`
   names, the folder named, or, for several sources, the root folder the
   loader settles on (the folder that holds them all, or, where some
   named files belong to a module of a dependency it folds in, the folder
   of the sources that stay root sources), on native and node alike. A
   page build of one library names its files from that library's
   folder; a page of several libraries names every file as written, as
   before. A file outside that folder is named from its repository's
   root (see the next entry, a file beside the program's folder), and a
   package lsc carries or a registry snapshot keeps its name as before. Before, every
   file was named as the command line wrote it. The heap's stop lines,
   `lsc: out of memory: ... ran out in fill (grow.lsc:8)` and
   `lsc: checked heap: ... in main (lists.lsc:22)`, take their place from
   the same table and change the same way. Compile errors, warnings and
   `callerLocation()` still name files as written, so a program that
   names `callerLocation` (lsc/testing's checks do), and every test
   build (a program with `describe` or `it` blocks, under `lsc test`,
   `lsc run` or `lsc build`), keeps a run cache entry per spelling of its
   path. So does a program of packages (package.lsc), whose key holds
   each manifest's path as written, though its bytes are alike.
2. What they see. `lsc run tools/app/main.lsc` gives
   `main (main.lsc:21)`, where it gave
   `main (tools/app/main.lsc:21)`; `lsc run main.lsc`
   gives `main.lsc:6`, as before.
3. Why. The trace table is in the program's bytes and the file names are
   in `lsc run`'s cache key, so each spelling of a path, and each
   checkout run by its absolute path, built and kept its own program. On
   a build host a second spelling of one tool's path took 2 min 12 s to
   build again. Now they share one entry.
4. What to do. Nothing, unless a test compares a trace's or a stop
   line's file with the path as written: compare it with the name from
   the program's folder.

## Behaviour change

An error trace, `e.trace()`, `main`'s error report and the heap's stop
lines name each file under the program's folder from that folder, not as
the command line wrote it (next release).
`lsc run tools/app/main.lsc` gives
`main (main.lsc:21)`, where it gave
`main (tools/app/main.lsc:21)`. A file outside the
folder is named from its repository's root (the entry for the root-relative naming change). A
package lsc carries, a registry snapshot, a page build of several
libraries, `callerLocation()`, compile errors and warnings keep their
names as written. A test that compares a trace's file with the
path as written compares it with the name from the program's folder.

Not loud: ☑️ a trace's text is what a program prints at run time, which
no compile error can reach; the change makes one program's bytes and run
cache entry the same however its path is written, and its places still
say where to look (Nov 14).
