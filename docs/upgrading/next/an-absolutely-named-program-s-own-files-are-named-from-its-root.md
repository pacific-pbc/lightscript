---
kind: behaviour
fix: none
pr: 30150
---

# A program built by an absolute path names its own files from its root in `callerLocation()`

From the root-relative keys change (the path-free program places design,
second amendment of Nov 27 2026).

1. **What changed.** When the program is named by an absolute path
   (`lsc build /home/u/ckout/tools/p/main.lsc`), each of its own files
   under its root takes its path from there in `callerLocation()` and a
   `--dev` build's codec notes. The root is the repository's root above
   the program's folder, else that folder. So `/home/u/ckout/tools/p/main.lsc:4`
   now reads `tools/p/main.lsc:4`, as a build from `/home/u/ckout` by
   relative path already gave. It applies to a program that imports
   modules; `lsc run`, `lsc test`, a test file and a file that imports
   nothing keep the path as you wrote it.
2. **Why.** Two checkouts of one program now give the same bytes and
   share a build-cache entry.
3. **Back to the host's paths.** `lsc build --absolute-source-paths` keeps
   them, in a native build. It is for debugging on one host, and it is off
   by default.

## Behaviour change

A test that matches `callerLocation()` text of a program `lsc build` built
from an absolute path now sees the path from the program's root.

Not loud: the text is a string at run time, so no compile error can see
it. ☑️ The language lead, Nov 27 2026: an upgrade note,
not loud: only callerLocation of an absolutely named lsc build program
changes, to its root-relative name; no program stops building, as for
an earlier like change.
