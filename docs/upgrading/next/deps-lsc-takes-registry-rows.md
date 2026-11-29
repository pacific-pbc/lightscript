---
kind: new
fix: none
pr: 33624
---

# A deps.lsc takes registry packages, locked in deps.lock, with `lsc/...` still implicit

1. What changed. A row of a `deps.lsc` may name a published package,
   `Dep(name: "hostpick", pkg: "acme/hostpick", version: "0.1")`,
   beside its path rows. `lsc pkg lock <dir>` and `lsc pkg fetch <dir>`
   take a folder with a deps.lsc: the first writes `<dir>/deps.lock`, the
   second fills the package cache from it. A build reads the cache only,
   checked by tree hash (docs/reference.md, "A package outside lib/",
   item 4). A registry package that names no `lsc/...` registry
   dependency now sees the packages the building `lsc` carries, so one
   that imports `lsc/json` publishes and builds; before, `lsc pkg
   publish` refused it with "`import lsc/json` names no module".
2. What they see. A registry row worked nowhere before: it was refused
   with "a dependency in deps.lsc is a folder, ...: a registry package or
   a grant needs a package.lsc". It now needs a lock:

   ```text
   error: app/deps.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it
   ```

   A `grant` in a deps.lsc row is refused with its own message: "a
   dependency in deps.lsc takes no `grant`: each function names the
   capabilities it takes; a grant needs a package.lsc".
3. Who it hits. A deps.lsc with no registry row reads as before. A
   package.lsc program reads as before, except that a package whose
   package.lsc names no `lsc/...` registry dependency, and whose folder
   holds no `lsc/` folder, now sees the carried packages: its `import
   lsc/json` builds, where before it failed with "names no module".
4. What to do. To take another repo's library, publish it (`lsc pkg
   publish`), add its row to your deps.lsc, run `lsc pkg lock <dir>` and
   commit deps.lock beside it.
