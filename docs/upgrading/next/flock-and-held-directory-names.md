---
kind: break
fix: none
pr: 5755
---

# File and directory handle method names are built in: `flock`, `unflock`, `rename`, `list`, `open`, `openDir`, `makeDir`, `info`, `infoAt`

1. What changed. A `FileHandle` has `f.flock(shared: b)` and
   `f.unflock()`, flock(2)'s whole-file locks, which never wait, and a
   `DirHandle` has `d.rename(from, to)`, `d.remove(name)` and `d.list()`
   (docs/file-handle.md, "Whole-file locks" and "Names in a held
   directory"). `rename`, `list`, `flock` and `unflock` are built-in
   method names now, and so are `open`, `openDir`, `makeDir`, `info`
   and `infoAt`, from the `DirHandle` and `FileHandle` methods added earlier.
   That breaks two kinds of call to a program's own method of those
   names.
2. What they see.

   ```
   main.lsc:23:10: error: `.list` leaves out `a`, whose default this call cannot get: a built-in method is named `list` too; write `a:`
   main.lsc:11:17: error: unexpected argument label `wait`
   ```

3. What to write.
   1. A program's own `rename`, `list`, `flock`, `unflock`, `open`,
      `openDir`, `makeDir`, `info` or `infoAt` method, called with a
      parameter that has a default left out: a call by a
      name that a built-in type's method has never takes a program
      method's default (L1), as with `remove`
      already. Write the left-out argument with its label, call it in a
      receiver block, or rename the method.
      tests/programs/param-defaults-namespaces.lsc, which paired
      `fs.rename` with its own `Shelf.rename`, now pairs `fs.swap` with
      `Shelf.swap`.
   2. A call `x.flock(...)` takes `shared:` as its first argument on any
      receiver, as `f.flock(shared: b)` does: a program's own `flock`
      method called with another label is the error "unexpected
      argument label". Call it without labels, or rename the method.
4. No call that compiles today does anything different: each one above
   is now a compile error. Two calls the release refuses now compile.
   `x.flock(shared: a, b)`, with an argument after `shared:` that has no
   label, binds both by position, as the built-in labels of `lock` and
   `sync` already do. And a program's own one-parameter `flock` whose
   parameter has another name, called as `x.flock(shared: v)`, binds `v`
   to it by position. Both are harmless; write every
   label, or rename the method. Neither
   this tree, apart from that test program, nor a downstream project's main has a
   method of these names with a default.
