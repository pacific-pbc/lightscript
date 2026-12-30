---
kind: break
fix: none
pr: 41101
---

# `removeDir` is a built-in method name

1. What changed. A `DirHandle` has `d.removeDir(name[, device: d, inode: i])`,
   which removes one empty directory relative to the held descriptor
   (docs/file-handle.md, "Names in a held directory", item 2.2). `removeDir`
   is a built-in method name now. That breaks one kind of call to a program's
   own method of that name.
2. What they see. A program's own `removeDir` method, called by its name
   with a parameter that has a default left out:

   ```
   main.lsc:8:4: error: `.removeDir` leaves out `dir`, whose default this call cannot get; write `dir:`
   ```

3. What to write. Default omission now fails for calls resolved by
   method name; receiver-block calls resolved by their known receiver
   type keep their defaults, as for `remove`, `listRaw`, `readLink` and
   `openBeneath` already. Write the left-out argument with its label, as
   `r.removeDir(dir: "x")`, or rename the method.
4. No call that compiles today does anything different: each one above
   is now a compile error. `d.removeDir(name)` on a `DirHandle` was already
   refused before this release, as an unknown method; beside the root
   module's own `fn removeDir(d: DirHandle, name: str)` it is now refused
   with an error that names the built-in and your function, and says to
   write `removeDir(d, name)` to call yours.
