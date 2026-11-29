# P6: the semantic-version check at publish

This is the semantic-version check promised by
the design decision "LightScript: packages, the lock file and the registry",
made exact in
the publish check's design decision
(☑️, reviewed by Codex). Status, Nov 5 2026: built.

## Takeaways

1. `lsc pkg publish` computes the change to the package's public surface
   from its line's release below the new version, and refuses a version
   too small for it. The error names each change that forces the bump
   and the smallest version allowed:
   ```
   `lsc/util` 1.2.0 has a breaking change since 1.1.0: publish it as 2.0.0
     breaking: removes `fn two() -> int in 0..10`
   ```
   A larger version than needed is allowed. There is no override, but
   where lsc2 stands aside at a surface, the publish goes on without the
   comparison that surface is needed for and prints a warning that names
   the version published and the comparison it skipped (pkg_publish.lsc,
   `pkgPublishSurface`): at the new version's own surface, `warning: the
   public surface of ... was not read, so the version published is not
   checked against its line`; at a neighbour's, `warning: the public
   surface of `<pkg>` <neighbour>, the release before <version> in its
   line, was not read, so <version> is not compared with it` (or "after"),
   and the other neighbour is still compared.
2. It also checks the line's release above the new version, so a backport
   cannot add what a later release lacks.
3. A package's declared capabilities only shrink within a line: a widening
   needs a new major (a rule of the packages design), and the importer's grant then
   checks it.
4. `lsc pkg diff` prints the same comparison between any two releases.

## The surface

1. It comes from the checker's resolved declarations (`lsc::surface`,
   src/surface.rs): its type environment and signatures, after the
   package's modules link. Function bodies are not checked, so an old
   release that a language change broke inside its bodies still gives its
   surface. Each file is read through `lsc fix`'s removed-syntax pass
   first.
2. In it, for every module of the package: each `pub fn`, `pub struct`
   and `pub error struct` (fields, the interfaces it implements, and its
   methods), `pub interface` (fields and methods), `pub type` alias (as
   the type it resolves to) and `pub service` (its methods); each private
   type a public item names, in a type or a generic bound, transitively,
   printed `private` (a private type leaves the surface only with a
   breaking change to the item that named it, so its removal, or its
   method's, is breaking too); and the
   package's declared capabilities.
3. Types print resolved: an alias as its target, a union in the checker's
   order, an integer with its range, and a dependency's type with its
   package and line, so a new major line of a dependency changes each
   signature that names its types.
4. Parameter names print but do not count, since a call never names them.
   The order of fields does not count.

## The rules

1. Breaking (a new major; in a `0.y` line, a new minor):
   1. a public item removed, or a public struct's method;
   2. a function's signature changed, its error union included, either
      way;
   3. a capability added to a function (one no old capability covers:
      `fs.read` to `fs` adds `fs.write`);
   4. a function that no longer waits: a call with `fs`, `fs.*` or
      `signals` must wait, one with only `proc`, `net`, `listen`, `gpu` or
      `camera` may, and dropping those makes each `x <= f()` the error
      "nothing to wait for" (`check::call_wait`, the checker's own rule);
   5. an interface's field or method added, removed or changed;
   6. a struct's field removed, added, or its type or `mut` changed; its
      type parameters, or `error struct` against `struct`; an interface it
      no longer implements. Main has no field defaults: once they land
      (`lsc/fw-decls`), a field added with a default is minor
      (`surface::has_default`);
   7. an alias that resolves to another type;
   8. the declared capabilities widened.
2. Minor: an item added or exported; a function's capabilities narrowed
   while its calls still wait the same way; a struct that implements one
   more interface; the declared capabilities narrowed.
3. Patch: no change to the surface.

| Line of the release below | breaking | minor | patch |
| --- | --- | --- | --- |
| `N.x.y`, N ≥ 1 | (N+1).0.0 | N.(x+1).0 | any later |
| `0.N.y` | 0.(N+1).0 | any later | any later |

A pre-release is judged by its numbers: `2.5.0-rc.1` may carry a minor
change from 2.4.0. Each `0.0.N` is its own line.

## Which releases

1. Below: the highest release of the new version's line below it. Above:
   the lowest above it, unless the new version is a pre-release. The
   release above must be large enough for the change from the new one:
   ```
   `lsc/util` 1.3.0 would come before 1.4.0, which has a breaking change from it: a later release of a line keeps what an earlier one has
     breaking: removes `fn five() -> int`
   drop those changes from 1.3.0, or publish it after 1.4.0
   ```
2. Pre-releases and blocked releases are never compared with; a yanked
   release is.
3. Each is read as `lsc pkg lock` reads it: through the log when the
   registry has one (the owner's signature, the inclusion proof and the
   tree hash), else from its version directory, with its dependencies
   resolved by MVS from the same registry. The check runs under the
   registry's write lock, held to the publish's last write: the log's lock,
   or `.publish-lock` at the root of a registry without a log.
4. One that no longer loads (a dependency gone, a file that no longer
   parses, a declaration that no longer resolves) cannot be compared, so
   the change counts as breaking:
   ```
   `lsc/json` 1.2.0, the release before 1.2.1 in its line, does not load with this lsc, so their public surfaces cannot be compared: …
   publish it as 2.0.0, the first version of the next line
   ```

## `lsc pkg diff`

A `surface` section follows `dependencies`: each change with its class,
and, when B follows A in one line, the smallest version B needed.

```
surface       a breaking change
  breaking    declares the capability `clock`, which no capability of the release before covers
  breaking    adds `clock` to `fn one() -> int in 0..10`: a caller that lacks it no longer builds
```

When either release no longer loads, the line says why:
`surface       cannot compare: …`.

## lsc2

`lsc pkg` is Rust-only tooling. compiler/lsc2 has no `pkg` command and
sets registry dependencies aside (compiler/lsc2/packages.lsc), so the
check needs nothing there. `check::call_wait` names a rule both compilers
already had; lsc2's behaviour does not change.

## Not built

1. Running the rest of `lsc fix` on a private copy of an old release that
   no longer loads, before refusing.
2. Recording each release's printed surface in the registry, so an old
   release never has to load again (it needs a versioned format).
3. Constants and field defaults in the surface, once they land on main.
4. Behaviour: the packages design's own con, which no surface check sees.

## Tests

1. src/surface.rs: one unit test per rule, the printed form, every module
   of a package, and private types through private types.
2. pkg/src/version.rs: the table above, and pre-releases.
3. tests/registry.rs: a registry without a log: a removal, an addition in
   a patch, a body-only patch, a widening, the release above, a larger
   version, a new line, Cargo's rule in a `0.y` line, and a release below
   that no longer loads.
4. tests/audit.rs: a registry with a log, a blocked release skipped, and
   `lsc pkg diff`'s section.
