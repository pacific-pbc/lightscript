---
kind: break
fix: none
pr: 8476
---

# `openBeneath` and `openDirBeneath` are built-in method names

1. What changed. A `DirHandle` has `d.openBeneath(path)` and
   `d.openDirBeneath(path)`, which open a path of names beneath the held
   directory in one openat2(2) on Linux and refuse on macOS
   (docs/file-handle.md, "Opening beneath a held directory"). Both are
   built-in method names now. That breaks one kind of call to a program's
   own method of either name.
2. What they see.

   ```
   main.lsc:8:4: error: `.openBeneath` leaves out `name`, whose default this call cannot get: a built-in method is named `openBeneath` too; write `name:`
   ```

3. What to write. A program's own `openBeneath` or `openDirBeneath`
   method, called with a parameter that has a default left out: a call
   by a name that a built-in type's method has never takes a program
   method's default, as for `readLink`, `infoAt` and `list` already.
   Write the left-out argument with its label, as
   `r.openBeneath(name: "x")`, or rename the method.
4. No call that compiles today does anything different: each one above
   is now a compile error. Neither this tree nor project Q's
   main (Nov 16) has an own `openBeneath` or `openDirBeneath` method.
