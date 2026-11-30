---
kind: new
fix: lsc fix
pr: 35945
---

# `lsc fix --rule package-only` narrows a `pub` item that only its package uses to `pub(package)`

1. What changed. `lsc fix --rule package-only` writes `pub(package)` on
   each `pub` item that a module of its package other than its own uses and
   that no other package in the workspace names, so the boundary that
   `pub-between-modules` erased is in the source again. `pub-between-modules`
   itself now writes `pub(package)` for a new use by a sibling module. An
   item that a `pub` item names in its signature, fields or cases stays
   `pub` (the check refuses a `pub` item that names a `pub(package)` one),
   and so does every item that item names; an item nobody uses stays `pub`,
   as it may be API; items of lsc's own `lsc/...` packages, of a package
   `lsc fix` does not write and under a `keep` folder of the list stay
   `pub`.
2. What to do. The rule needs the workspace's uses of other packages' items,
   which one program cannot see, and it runs only when asked:
   `lsc fix --rule package-only <source>`, never in a plain `lsc fix`, so an
   owner's `pub` stays. `lightscript.package-uses`, at the root of a repo's
   checkout, lists the uses; `lsc run <the package scan tool> -- --lsc <lsc>
   --out <folder> --repo <name>=<checkout>...` (that tool is not yet in the
   public copy) makes it by running `lsc fix --check` over each program of
   each repo with `LSC_PACKAGE_SCAN` set, which writes the program's uses
   and edits nothing, and writes only under `--out`. Commit the file, then
   run the rule once per repo. With no list the rule makes no edit. A call of a free function found through its receiver
   type's module is no use the scan sees: a package that names an item only
   that way gets the error at its next check, whose help says to write `pub`
   and to add the item to the owner's `lightscript.package-uses`, so the next
   `--rule package-only` run leaves it.
3. Why. A `pub` mark that only siblings needed was visible to every
   consumer, so a reader took it for supported API (a module's test
   hooks).
4. Way back. `LSC_PACKAGE_ONLY=off` for one run (the switch
   `lightscript/package-only`): the rule edits nothing and
   `pub-between-modules` writes `pub`; a change that makes `packageOnlyOn()`
   (compiler/lsc2/fix_package_only.lsc) false does so for every run. The
   marks written stay valid.
