---
kind: break
fix: none
pr: 8733
---

# `readLink` is a built-in method name, and `openDir` takes `search:` as its second argument

1. What changed. A `DirHandle` has `d.readLink(name)`, readlinkat(2) in
   the held directory, and `fs.openDir` and `d.openDir` take `search:
   true` to hold a directory for search only (docs/file-handle.md,
   "Directory handles", items 1.5 and 2.6). `readLink` is a built-in
   method name now, and `openDir` reads its second argument as `search:`
   on any receiver, as `makeDir` reads its as `mode:`, and takes no
   other label of its own. That breaks two kinds of call to a program's
   own method of those names. (Two more broke here until a later change: a
   program's own `openDir` called with a label the built-in doesn't have,
   such as `deep:` or `name:`, which the parser now leaves to the typer
   to match to the method's own parameters.)
2. What they see.

   ```
   main.lsc:23:10: error: `.readLink` leaves out `a`, whose default this call cannot get; write `a:`
   main.lsc:12:21: error: `openDir` requires the `search:` label: write `d.openDir(name, search: true)`
   ```

3. What to write.
   1. A program's own `readLink` method, called with a parameter that has
      a default left out: a call by a name that a built-in type's method
      has never takes a program method's default, as for `infoAt` and `list` already. Write the left-out
      argument with its label, or rename the method.
   2. A program's own `openDir` method called with a second argument and
      no label: "requires the `search:` label". Label it, or rename the
      method. With its own label, as `x.openDir("b", deep: true)`, or
      with its first argument labelled, as `x.openDir(name: "child")`,
      it compiles since that change.
4. No call that compiles today does anything different: each one above
   is now a compile error. One call the release refuses now compiles: a
   program's own two-parameter `openDir` whose second parameter has
   another name, called as `x.openDir(a, search: v)`, binds `v` to it by
   position, as `flock`'s `shared:` does
   (docs/upgrading/next/flock-and-held-directory-names.md, point 4).
   Neither this tree (Nov 20) nor a downstream main (Nov 15) has an own
   `readLink` method or an own `openDir` that takes more than its name:
   the three in that project's browser key tool take one name, as did
   the three in an agent tool of this tree until its deletion.
