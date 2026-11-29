---
kind: behaviour
fix: none
pr: 35397
---

# Inside a package, `import lsc/<x>` names its `lsc/<x>` registry row

1. What changed. Inside a package (a folder with a package.lsc, or a
   registry release), `import lsc/<x>` names the one registry row whose
   `pkg` is `lsc/<x>`, whatever the row's name, at the version the lock
   pins. The row wins over the `lsc/<x>` lsc carries and over a folder
   `lsc/<x>` of the package's own; every `lsc/...` no row names stays
   the carried one. Before, any `lsc/...` row hid every carried package,
   and `import lsc/<x>` failed: the row was reachable only by its name,
   as `import json`. Outside a package nothing changes.
2. What they see. Where the row and the carried copy differ in public
   surface, `lsc check` warns, and goes on (`lsc run`, `build` and
   `test` say nothing):

   ```text
   warning: tool/package.lsc: the row `Dep(name: "json", pkg: "lsc/json", version: "0.2")` takes `lsc/json` at lsc/json@0.2.0, in place of the `lsc/json` that lsc 0.1.0 carries, and the two differ in public surface (the row's has `pub fn one() -> int:`, the carried has not): `import lsc/json` in this package names the row's
   ```

   Where the row replaces a folder `lsc/<x>` of the package's own, the
   warning says so: "..., in place of the package's own folder
   `tool/lsc/json/`: ...".

   Two rows of one `lsc/<x>` are an error at the import that names them
   all: "`import lsc/json` names 2 rows of this package's package.lsc
   whose `pkg` is `lsc/json`, ...: lsc picks none". An `import lsc/<x>`
   that neither a row nor a carried package names gets the row to add:
   "add `Dep(name: "<x>", pkg: "lsc/<x>", version: "...")` to the deps
   of its package.lsc".
3. Who it hits. A package.lsc with an `lsc/...` row: its `import lsc/<x>`
   now builds against the row (and, for an `<x>` with no row, the
   carried copy), where before it failed with "names no module". A
   package that imported its row by name keeps working.
4. What to do. Nothing for most programs. A library that imports
   `lsc/json` builds in place and publishes from the same source: pin a
   version with an `lsc/json` row where you want one, and read the
   warning when it differs from the carried copy.

## Behaviour change

Inside a package with a registry row whose `pkg` is `lsc/<x>`,
`import lsc/<x>` names that row's package (next release), where before
it named a folder `lsc/<x>` of the package's own, if it had one, and
failed otherwise; an `lsc/...` row no longer hides the other carried
packages.

Not loud: ☑️ (the language lead's ruling, Nov 29) the one case that compiled
before and now names another package, a package with both an `lsc/<x>`
row and its own folder `lsc/<x>`, takes the row it pinned on purpose;
`lsc check` warns in that case, naming the folder the row replaced, and
a type the two copies do not share is a compile error at its use.
