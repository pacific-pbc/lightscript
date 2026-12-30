---
kind: break
fix: none
pr: 41180
---

# `chmod` is a built-in method name

1. What changed. A `DirHandle` has `d.chmod(name, mode: m)`, which sets
   the mode of one single-component name relative to the held descriptor
   without following symbolic links (docs/file-handle.md, "Names in a held
   directory", item 2.3). `chmod` is a built-in method name now. That
   breaks one kind of call to a program's own method of that name.
2. What they see. A program's own `chmod` method, called by its name
   with a parameter that has a default left out:

   ```
   main.lsc:8:4: error: `.chmod` leaves out `mode`, whose default this call cannot get; write `mode:`
   ```

3. What to write. Default omission now fails for calls resolved by
   method name; receiver-block calls resolved by their known receiver
   type keep their defaults, as for `remove`, `removeDir`, `listRaw`,
   `readLink` and `openBeneath` already. Write the left-out argument with
   its label, as `r.chmod(mode: 0o600)`, or rename the method.
4. No call that compiles today does anything different: each one above
   is now a compile error. `d.chmod(name, mode: m)` on a `DirHandle` was
   already refused before this release, as an unknown method; beside the
   root module's own `fn chmod(d: DirHandle, name: str)` it is now refused
   with an error that names the built-in and your function, and says to
   write `chmod(d, name)` to call yours.
