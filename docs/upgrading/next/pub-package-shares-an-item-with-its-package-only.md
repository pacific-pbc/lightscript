---
kind: new
fix: none
pr: 35259
---

# `pub(package)` shares an item with the modules of its package, and no other package

1. What changed. `pub(package)` before any declaration `pub` takes (`fn`,
   `struct`, `error struct`, `interface`, `type`, `service`, `gpu fn`,
   `const`) makes the item visible to the other modules of its own
   package. Another package that names it gets the error "`helper` in
   module `util` is not `pub`: another package can use only its `pub`
   items", with the help "`helper` is `pub(package)`: only the modules of
   its own package can use it; its owner writes `pub` before it to export
   it". `pub` is visible to every module, `pub(package)` to the modules of
   its package, and an item with no mark to its own module. A struct's
   fields and methods and a type's cases follow their type. `package` is
   a plain name inside the parentheses, so it is no new keyword, and
   `pub(` followed by anything else is an error.
2. A `pub` item may not name a `pub(package)` type in its signature, a
   struct's fields or an alias: another package would hold a value of a
   type it cannot name. The check refuses it at the declaration: "`f` is
   `pub` but names `Hook`, which is `pub(package)`", with the help "make
   `Hook` `pub`, or `f` `pub(package)`".
3. What to do. Nothing breaks: no program has `pub(package)` yet. Write it
   on an item that only the modules of its package use, in place of the
   `pub` that `lsc fix`'s `pub-between-modules` rule wrote. `lsc fix` writes it for a new sibling use, and
   `lsc fix --rule package-only` narrows the items no other package names.
4. Why. `pub` was one level: the mark that lets a sibling module see an
   item also let every other package see it.
5. Way back. The switch `lightscript/package-visibility`: a change that
   makes `packageVisibilityOn()` (compiler/lsc2/package_visibility.lsc)
   false reads `pub(package)` as `pub`. The marks written stay valid.
