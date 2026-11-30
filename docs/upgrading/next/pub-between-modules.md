---
kind: break
fix: lsc fix
pr: 33398
---

# A module sees only another module's `pub` items, in its own package too, besides its package's `pub(package)` ones

1. What changed. Until this release, a module saw every top-level item
   of another module of its own package, and only another package's
   `pub` ones. Now a module sees only the `pub` items of any other
   module, of its own package or another, and the `pub(package)` items of a
   module of its own package
   (docs/upgrading/next/pub-package-shares-an-item-with-its-package-only.md); the files of one module still
   share all of its items. A use of
   another module's item that is not `pub`, as `util.helper()`,
   `import util.{helper}`, a constant `util.limit`, a type `util.Kind` or
   a case `util.Kind.big`, is an error: "`helper` in module `util` is not
   `pub`: another module can use only its `pub` items", with the help
   "write `pub(package)` before it to share it with this package's
   modules, or `pub` to export it; `lsc fix` adds `pub(package)`". A method call that finds a free function
   of the receiver type's module, `order.encode()`, needs that function
   `pub` too: "`encode` for `util.Order`, in module `util`, is not `pub`:
   another module can use only its `pub` items". A struct's fields and
   methods and a type's cases follow the type, as before.
2. What to do. Run `lsc fix`: its `pub-between-modules` rule writes
   `pub(package) ` before the declaration of each item another module of its
   package uses (`pub(package) fn`, `pub(package) struct`, `pub(package)
   error struct`, `pub(package) type`, `pub(package) const`, `pub(package)
   gpu fn`; `pub` for an item that a `pub` item names in its signature,
   fields or cases), on the declaration's own line, so a doc
   comment or an attribute above it stays. At a pin bump, run
   `lsc fix` after `lsc migrate`. lsc's own library and this repo's programs were
   written with `pub` when the rule was added.
3. Why. Each module's `pub` items become its interface, which separate
   compilation (L1, milestone 2) keys an importer on. `pub` is a build
   and readability boundary, not a security one: what code may do is
   still what its capabilities grant.
4. Way back. The switch `lightscript/pub-between-modules`: a change that
   makes `pubBetweenModulesOn()` (compiler/lsc2/fix_pub.lsc) false lets a
   module see every item of another module of its package again. The
   `pub`s the fix wrote stay valid either way.
