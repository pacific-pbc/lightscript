---
kind: behaviour
fix: none
pr: 34791
---

# `lsc catalog --serve` imports `lsc/catalog_server`, and `lsc/json` where it uses JSON, where the package names no `catalog_server` dependency

1. What changed. The dispatch module that `lsc catalog --serve` writes
   imports the catalog_server package lsc carries,
   `import lsc/catalog_server.{...}`, after `import lsc/json` where it
   decodes or encodes JSON, unless the served package's manifest names a
   `catalog_server` dependency. With
   that dependency (a copy of the package, as a path dependency), it
   still writes `import json` and `import catalog_server.{...}`, as
   before. Both imports follow that one dependency, since the decoders
   take the `json.Doc` that catalog_server's `Call` holds. An operation
   that takes `PageRequest` and returns `Page` from `lsc/catalog_server`
   is now served; before, only a copy's `Page` and `PageRequest` were.
2. What they see. A package with no `catalog_server` dependency, such as
   one with no package.lsc, gets a dispatch that imports
   `lsc/catalog_server.{`, after `import lsc/json` where it decodes or
   encodes JSON. A package that
   keeps its copies gets the dispatch it got before, byte for byte.
3. Who it hits. A package served with no `catalog_server` dependency
   whose host links a copy of catalog_server: the host's
   `catalog_server.Server` and the dispatch's are then two packages'
   types, and the host does not build. Catalog's apps each name their
   copy (its lib/catalog_server), so their regenerated dispatch modules
   are unchanged until they drop the copies.
4. What to do. To drop a vendored copy of lib/json and
   lib/catalog_server: remove their `Dep` lines from the served package's
   package.lsc and from its host's, import `lsc/catalog_server` in the
   host, delete the copies, then regenerate each dispatch.lsc with
   `lsc catalog --serve` in the same change, so a check that the
   checked-in dispatch is current still passes. Catalog does this at its
   next lightscript pin bump. To keep a copy, keep its `Dep` line: nothing
   changes.

## Behaviour change

`lsc catalog --serve` writes `import lsc/catalog_server.{...}`, after
`import lsc/json` where it decodes or encodes JSON, for a package whose
manifest names no `catalog_server` dependency; one that names it still gets the bare
`json` and `catalog_server` imports.

Not loud: ☑️ the generator writes a different but valid module for the
same package, which no compile error of the served package can see; a
host that links a copy against the new dispatch gets a type error at its
build (the maintainers' approval of the change, Nov 29).
