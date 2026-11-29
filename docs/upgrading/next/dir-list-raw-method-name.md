---
kind: break
fix: none
pr: 10969
---

# `listRaw` is a built-in method name

1. What changed. A `DirHandle` has `d.listRaw()`, which lists the held
   directory's names as `Bytes` by its descriptor (docs/file-handle.md,
   "Names in a held directory", item 3.1). `listRaw` is a built-in method
   name now. That breaks one kind of call to a program's own method of
   that name.
2. What they see. A program's own `listRaw` method, called by its name
   with a parameter that has a default left out:

   ```
   main.lsc:8:4: error: `.listRaw` leaves out `dir`, whose default this call cannot get; write `dir:`
   ```

3. What to write. Default omission now fails for calls resolved by
   method name; receiver-block calls resolved by their known receiver
   type keep their defaults, as for `list`,
   `readLink` and `openBeneath` already. Write the left-out argument with
   its label, as `r.listRaw(dir: "x")`, or rename the method.
4. No call that compiles today does anything different: each one above
   is now a compile error. `d.listRaw()` on a `DirHandle` was already
   refused before this release, as an unknown method; beside the root
   module's own `fn listRaw(d: DirHandle)` it is now refused with an error
   that names the built-in and your function, and says to write
   `listRaw(d)` to call yours. Neither this tree nor a downstream project's main
   (Nov 17) has an own `listRaw` function or method.
