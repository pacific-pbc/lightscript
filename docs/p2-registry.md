# P2: versioned packages, the cache, and offline builds

The design is in
the LightScript packages, lock file and registry design.
P2 uses a local registry directory in the layout that P3 serves over HTTPS;
signing, the log, owners and keys are P3.

## The registry directory

1. A published version is a directory, `<registry>/<owner>/<name>/<version>/`,
   holding the package's files, `package.lsc` included.
2. `lsc pkg publish --registry <registry> <dir>` publishes the package in
   `<dir>`:
   1. its manifest and capabilities are checked; it is type-checked as a
      library, and a `fn main` or a `registry:` field is refused;
   2. a path dependency is refused: a published package names its
      dependencies with `pkg:`;
   3. the tree hash's path rules hold (no symbolic links, ASCII parts, no
      case collisions, no `.git`, `.jj`, `target` or `vendor`), so the
      registry never holds a package that a fetch would refuse. A
      `.lightscript/` folder, lsc's own state such as `lsc fix`'s log, is
      left out wherever it is, and an archive that holds one is refused;
   4. a version already published is refused: versions are permanent;
   5. the files move into place with one rename, so a reader never sees half
      a package; if another publisher of the same version wins the rename,
      this publish fails, rather than report the other's bytes as its own;
   6. the version must be large enough for the change to the package's
      public surface from its line's releases below and above it
      ([P6](p6-publish-check.md)).
3. A file named `package.lsc` is the manifest; any other `.lsc` file, such
   as `subpackage.lsc`, is source, in a directory and in a registry package
   alike.

## Registry dependencies

1. `Dep(name: "json", pkg: "lsc/json", version: "1.2", grant: [...])`: the
   minimum version, `1.2` meaning 1.2.0 or later on the `1` line.
2. The root manifest names the registry, relative to itself:
   `registry: "../registry"`. One registry per build in P2.
3. Grants and declared capabilities apply to a registry package as to any
   package (P1a).
4. A registry package is linked under its name and line, `lsc/json@1`, so
   two major lines of one package coexist; messages show the import path.

## Resolution, the lock, and offline builds

1. `lsc pkg lock <dir>` runs Minimal Version Selection over the registry's
   manifests, fetches each selected version into the cache, and writes
   `package.lock`. A registry entry records the version, the tree hash, the
   capabilities and the registry: `local ../registry`.
2. The lock also records each version that resolution read but did not
   select, marked `only   requirements`, as `go.sum` holds `go.mod` hashes.
   Such a version is fetched and hashed, never compiled.
3. A build reads no registry. It re-runs Minimal Version Selection over the
   lock's snapshots only, and the result must equal the lock's selected
   versions. So a hand-edited lock can neither add a package that nothing
   requires nor move a selection to another version:
   `` app/package.lock selects `lsc/evil` 1.0.0, which the manifests do not select: run `lsc pkg lock app` and review the diff ``.
4. A build reads each registry package from `<dir>/vendor/<tree hash>/`
   when `vendor/` exists, else from the cache,
   `$LSC_CACHE` or `~/.cache/lsc/pkg/<tree hash>/`.
5. Before any file of a registry package is compiled, the build reads the
   whole package into memory and checks its tree hash against the lock; it
   compiles those bytes, so nothing can change between the check and the
   read. The cache's permissions are not relied on. A changed tree fails:
   `` … has tree hash …, but the lock records …: its files changed; delete the directory and run `lsc pkg fetch app` `` (or `lsc pkg vendor app`).
6. `lsc pkg fetch <dir>` fills the cache from the registry for every locked
   package, and refuses a registry version whose tree hash differs from the
   lock: `` the registry changed a published version ``.
7. `lsc pkg vendor <dir>` copies the build's registry packages, and the
   visited versions, from the cache (never from an older `vendor/`) into
   `<dir>/vendor/<tree hash>/`.

## Not in P2

1. Signing, the transparency log, owners, keys and witnesses (P3).
2. The release age, which needs publish times from the log: built in P6
   ([p6-add-update.md](p6-add-update.md)).
3. `lsc pkg update` and `add`: built in P6
   ([p6-add-update.md](p6-add-update.md)). The semantic-version check at
   publish is P6 too ([p6-publish-check.md](p6-publish-check.md)).
4. More than one registry, and owner mapping (P3).

## Tests

1. `pkg/src/store.rs`, `pkg/src/tree.rs`, `pkg/src/lock.rs`: publish, fetch,
   cached reads, snapshots, local lock entries.
2. `tests/registry.rs`: lock, fetch and offline builds; MVS's highest
   minimum; a changed cache or vendor tree; publish rules; grants on a
   registry package; a missing registry or version; two major lines in one
   build.

## Follow-ups (the project lead's review)

1. A visited-only entry must be exactly a version that the build's
   selection reads and does not select, and it carries no capabilities
   (`caps   -`).
2. `lsc pkg fetch` runs the build's selection check after it fetches, so a
   stale lock fails there too.
3. `lsc pkg vendor` removes each `vendor/<tree hash>/` that the lock no
   longer lists.
