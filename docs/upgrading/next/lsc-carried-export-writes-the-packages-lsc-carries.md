---
kind: new
fix: none
pr: 35061
---

# `lsc carried export` writes the packages lsc carries, byte for byte

1. What changed. `lsc carried export [--with-deps] <package>...
   <dir>` writes the named packages of the `lsc` library as the running
   lsc carries them, each in `<dir>/<name>/`, with
   `<dir>/lightscript.carried`, which names the lsc as `lsc --version`
   prints it, each package, and each file's sha256 (`sha256sum -c
   lightscript.carried` in `<dir>` checks them). A package is named as it
   is imported, `ot` or `lsc/ot`; `--with-deps` adds the packages each
   imports, transitively. It refuses, writing nothing, a `<dir>` that
   exists and is not an empty folder, and a name lsc does not carry:

   ```
   error: lsc carried export: lsc carries no package `nope`, so it writes nothing; it carries bigint, browser, ...
   error: lsc carried export: vendor is not empty, so it writes nothing; name a new or empty folder
   ```

2. What they see. Nothing changes in a project that does not run it.
3. Who it hits. A project that keeps its own copy of a package lsc
   carries, as a vendored lib/ot is a copy of lsc/ot: the copy can drift
   from the text lsc compiles. `lsc carried`, with a folder of sources
   named `carried`, built that folder in lsc's own build form before; it
   now runs this command: name the folder `./carried`, or use `lsc build
   carried`.
4. What to do. To pin a vendored copy that is the compiler's own, run
   `lsc carried export --with-deps ot vendor/` (or name each package),
   map each folder with `--dep ot=vendor/ot --dep json=vendor/json --dep
   sha256=vendor/sha256` or the same `Dep` rows in deps.lsc, and import
   `ot`. To move to a newer lsc, export again into an empty folder and
   compare: the stamp's sha256 lines show which files changed.
