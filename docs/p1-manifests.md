# P1a: package manifests, declared capabilities and grants

The design is the manifest and grant decisions of the packages design (the
lock file and the registry), and the capabilities design.
The manifest's format is tentative until the packages design's open
question on it is answered. The lock file is P1b.

## The manifest

1. A package is a directory with a `package.lsc`. It is data: one struct
   literal, parsed with the LightScript parser. Nothing in it runs.

   ```
   Package(
     name: "pacific/orders"
     version: "0.4.0"
     capabilities: [net, log]
     deps: [
       Dep(name: "frames", path: "../frames")
       Dep(name: "http", path: "../http", grant: [net])
     ]
   )
   ```

2. Fields:
   1. `name`: `owner/name`, each part 2 to 40 lowercase letters, digits and
      `_`.
   2. `version`: `major.minor.patch`.
   3. `capabilities`: capability names, such as `net` or `fs.read`, each
      once.
   4. `deps`: `Dep(name:, path:, grant:)`. `name` is the name the code
      imports; `path` is a directory with its own `package.lsc`, relative
      to this one; `grant` is empty by default.
3. The arguments are all named, since a struct literal is all-named today;
   the design doc's positional `Dep("lsc/http", "2.3", grant: [...])` waits
   for mixed arguments. A registry dependency (`pkg:`, `version:`) is
   refused until P3.
4. `package.lsc` is never read as source: a directory's `.lsc` files leave
   it out.
5. A value narrowing, `fs.under("./cache")` or `net.only(host, port)`, is
   refused in `capabilities:` and `grant:`: a manifest bounds kinds; the code
   narrows values where it passes them. The error names the fix.

## Loading

1. `lsc check|build|run|ir <dir>`, where `<dir>` holds a `package.lsc`,
   reads it and each dependency's manifest, recursively. `--dep` is refused
   with a manifest.
2. Each package sees only its own dependencies: a dependency's dependency
   is not importable unless the importer lists it too.
3. Items are named in the IR by the package's manifest name,
   `pacific/frames::Order`. Messages show the import path instead,
   `frames.Order`.
4. Every dependency in a manifest is part of the build, imported or not:
   its root module is read and its capabilities are checked.
5. Errors: a dependency without a `package.lsc`; two packages with one name
   in two directories,
   `` two packages are named `pacific/one`, in `one` and `two`: rename one in its package.lsc ``;
   packages that depend on each other in a cycle,
   `` packages depend on each other in a cycle, `pacific/bb` -> `pacific/cc` -> `pacific/bb`: move the shared code into a package that both depend on ``;
   a directory with `.lsc` sources named like a dependency (P0).
6. A path dependency is trusted local code, as a `--dep` directory is in
   P0: `path:` may be absolute or leave the package's directory. Its own
   files are the ones `lsc pkg lock` hashes, so the loader refuses a symbolic
   link in it, a folder on an import's path or a `.lsc` file of a module, as
   it does in the root package (P0 item 9). Fetched packages (P2 and P3) are
   checked by tree hash, which refuses symbolic links.
7. `path:` is read from the manifest's directory, so a package's tests in
   its own `tests/` folder name it with `path: ".."`. A path that resolves
   to the directory lsc runs in, as `tests/..` from the package's root, is
   `.`.

## Declared capabilities

1. A package's `capabilities:` covers every capability that any of its
   functions asks for, public or private, methods included: a private
   type's method can be reached through a public function that returns the
   value.
   `` `pacific/greet` uses `clock` in `stamp`, which its package.lsc does not declare: add `clock` to capabilities in greet/package.lsc ``

   An optional capability is the exception: a function that takes `env?`
   in a package that does not declare `env` checks, and `env` reads null
   there, called or not. The package never holds it, so no importer's
   grant passes it (packages.lsc, `undeclaredOptional`); an importer that
   grants it anyway gets a warning that names the package.lsc. Declare
   `env?` to let an importer grant it. An optional use that a declared
   item overlaps, such as `fs?` in a package that declares `fs.read`, is
   still the error above: declare `fs?` or narrow the use.
2. A declared capability that no function uses, and that the package
   grants no dependency whose package.lsc declares it, is an
   error, so the list stays exact:
   `` `pacific/greet` declares `net`, which no function uses: remove `net` from capabilities in package.lsc, or use it ``
3. The root package counts `main`.
4. Coverage is M5's rule: `fs` covers `fs.read`.

## Grants

1. Each dependency's declared capabilities must be covered by its `grant:`
   in the importer's manifest:
   `` the dependency `greet` declares `clock`, which its grant does not allow: add `clock` to its grant in package.lsc, or remove the dependency ``
2. A package can grant only what it declares itself:
   `` the grant to `c` allows `fs`, which `pacific/bb` does not declare: remove `fs` from the grant, or declare it in capabilities ``.
3. So a dependency with no grant is pure all the way down: it can do no I/O,
   and neither can anything it depends on.
4. The checks of each package's own list run before the grant checks, so
   an error names the list that is wrong first.

## Tests

1. `src/manifest.rs`: parsing, field errors, coverage.
2. `tests/packages.rs`: two packages, root capabilities, exact declarations,
   a private method that counts, grants, a dependency's own dependency,
   messages by import path, and manifest errors.

# P1b: `package.lock`

The design is the lock-file decision of the packages design.

1. `lsc pkg lock <dir>` writes `<dir>/package.lock`: one entry per
   dependency, direct or not, with its manifest name, its directory relative
   to `<dir>` as the manifests spell it, through no link (real paths
   where the spelling cannot say, or names another folder from `<dir>`'s
   real path than the one read: item 6), its tree hash (zeros for a path package:
   item 4) and its declared
   capabilities. It checks the manifests first, so the capabilities it
   records are exact.
2. A build (`lsc check|build|run|ir <dir>`) with dependencies needs the lock:
   `` app/package.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it ``.
3. A build fails when the lock lists other packages, or other capabilities
   for one:
   `` `pacific/greet` declares clock random, but app/package.lock records clock: run `lsc pkg lock app` and review the diff ``.
   So a dependency's widening is a diff of the lock file, on top of the
   grant in the manifest.
4. A path package is edited in place, so a build does not compare its tree
   hash, and since Nov 13 2026 the lock records none: a path entry's `tree`
   is 64 zeros (`sha256:000…0`), so an edit to a path package leaves its
   dependents' locks as they are, and two PRs that edit one no longer
   conflict in them.
   The line stays because every bootstrap seed's parser requires it.
   `lock --check` still walks the package and rejects links inside it,
   and fails when the package set, recorded path spellings or
   capabilities differ. CI runs it.
5. The compiler crate depends on `lsc-pkg` (in the workspace) for the tree
   hash and the lock format.
6. A build also fails when a recorded path spelling differs from the
   computed origin, a package is listed twice, or a capability name is
   unknown: each is a hand-edited or stale lock. The computed origin uses
   the manifest spelling when it resolves from the root package's real
   folder to the folder read and contains no space or newline and no
   trailing carriage return; otherwise it uses the real relative path
   (as with a link in the root package's own path), and locking fails
   without replacing the old lock if that path cannot round-trip either.
   Every build,
   including a cache hit, checks the current computed path origin and
   rejects a mismatch or a Diagnostic from the spelling check.
7. `lsc pkg lock` links the program and checks the manifests, but does not
   type-check it; a build does.
8. A dependency whose root directory holds no code, but which declares
   capabilities, is refused: a package's root module is what the build
   reads first.
