# P0: modules and `import`

The design is the module decision of the packages design (the lock file
and the registry).
The spellings `pub`, `import a.{X}` and `as` are tentative until that design's open questions on them are answered; each is one place in the parser to rename.
Package manifests are P1a (docs/p1-manifests.md); a package without one
gets a dependency on the command line with `--dep name=dir`.

## Modules

1. A module is a directory of `.lsc` files; its files share one namespace
   of items, as M10's sources do. Imports are the exception: each binds
   only in the file that writes it (item 6).
2. The root module is the sources named on the command line (M10). The
   package root, where imports resolve, is the deepest directory that holds
   every root source.
3. `import a/b` names, in order:
   1. the directory `a/b` under the importing module's package root;
   2. else the module `b` of the dependency `a`.
4. A dependency is a package root given with `--dep name=dir` on `lsc
   check`, `build`, `run`, `ir` and `test`. A name is lowercase letters,
   digits and `_`.
   1. `lsc` is also the name of the packages lsc carries in its own binary
      (lsc-embed-stdlib, docs/script-mode.md): `import lsc/jsonpath` and the
      rest resolve with no `--dep` when nothing else already names `lsc`.
   2. A `deps.lsc` in the package root lists dependencies as those flags
      do (friction log, toolchain 5): one list literal of
      `Dep(name: "...", path: "...")`, each path relative to its `deps.lsc`
      folder as the file system finds it (through a link to the folder,
      `..` is the parent of the link's target). Root path bindings (`--dep`
      or a path row of the root `deps.lsc`) remain visible to every package
      and override a dependency folder's path binding for the same name,
      without reading the overridden path. A dependency's path row named
      like a root registry row, or its registry row named like a root path
      binding, is refused. Each reachable local dependency folder's own
      `deps.lsc` is read transitively, resolving relative paths from that
      dependency's folder and scoping its local bindings to that dependency
      package alone (never polluting the root or unrelated sibling
      packages). Distinct dependency folders pointing to the same canonical
      directory (diamonds, cycles, or standalone self-aliases) share one
      compiled package and terminate cycles cleanly; distinct dependency
      folders binding the same local name to different directories each
      keep their own scoped binding. A name listed twice in the same file,
      a root `--dep` conflicting with the root `deps.lsc`, a path that is
      no directory (unless a root path binding of the same name overrides
      it), a grant, or a registry row in a dependency's `deps.lsc` whose
      registry, package, or version is not satisfied by the root `deps.lsc`
      are errors. A folder (root or dependency)
      with a `package.lsc` refuses a `deps.lsc`, as a root `package.lsc`
      refuses `--dep`. No folder above the root counts,
      and the file is never a source (`lsc::manifest::FOLDER_DEPS`): in
      any other folder lsc reads, one that is no such list is an error
      that names it, and so is one beside a named source outside the
      package root, which lsc does not read.
5. A directory of the root package with a dependency's name that holds
   `.lsc` module sources (other than `package.lsc` and `deps.lsc`),
   directly or in a folder under it that is not hidden, or a folder under
   it that lsc cannot read, is an error, so `import http/extra` can name
   only one module:
   `` the directory `http/` and the dependency `http` share a name: rename the directory or the dependency ``.
   One where lsc would list more than 1,024 entries, counting it and every
   folder under it that is not hidden (lsc caps the walk and fails closed
   to prevent unbounded traversal on every load, including warm `lsc run`
   manifest hits), is also an error naming the limit:
   `` lsc stops looking for module sources in `http/` after 1024 entries: rename the directory or the dependency ``.
   An empty folder, or one with only other files within that walk bound,
   does not clash.
   A dependency directory inside the package is
   `` the dependency `http` is inside the package's own directory under the same name: move it under `deps/`, or give it another name ``.
6. An import binds only in the file that writes it; a module's items stay
   visible in all its files, as Go does. So:
   1. A file names each module it uses at its top, and removing an import
      can break only the file that had it.
   2. Two files may each `import creds`, and should when both use it. The
      same import twice in one file is an error (Imports, item 5.4).
   3. A use of a name that only another file of the module imports is an
      error that names that file and the line to add:
      `` `creds` is imported in `commands.lsc`, not in this file: add `import creds` at the top of this file ``.
      One error lists every file and name, and `lsc fix` adds them all
      (Formatting, item 3).
   4. A local may take the name of another file's import (Imports, item
      5.6).
   Until the release after 2026-11, an import bound in every file of its
   module (docs/upgrading/2026-11.md, "Next release").
7. Only imported directories are read. A program with no imports is the M10
   program it always was, with the same IR.
8. A dependency directory is trusted local code in P0: the loader follows
   symbolic links inside it. P1 replaces `--dep` with packages fetched by
   tree hash, which refuses symbolic links (`pkg/src/tree.rs`).
9. A package reads only its own files. In the root package, a
   `.lsc` file of a module, or a folder on an import's path, that is a
   symbolic link is an error, whatever it points to:
   `` `app/h` is a symbolic link to `../outside/h`, and lsc reads only a package's own files: put the folder itself in the package, or make it a dependency ``.
   A source or a directory named on the command line, and a `--dep`
   directory, may be links: the user names them. A checker that trusts a
   package's `src/` to hold only its own files, such as a downstream project's lsc
   verifier, counts on this.

## Imports

1. `import frames` binds `frames`; its items are used as `frames.total(x)`,
   `frames.Purchase(id: 7)`, and `frames.Purchase` in a type or after `is`.
2. `import http/router as r` binds `r` in place of `router`.
3. `import frames.{Purchase, total}` binds `Purchase` and `total` unqualified, and
   not `frames`.
4. Method-call syntax on a value, `order.double()`, resolves by the
   receiver's type, after the type's own methods:
   1. The candidates are the module of the receiver's type, `frames::double`,
      and a function `double` in scope: the importing module's own, or one
      imported unqualified.
   2. A function in scope counts only when its first parameter takes the
      receiver. So an unrelated `fn double(n: int)` changes nothing.
   3. Two matches are an error:
      `` `double` is both a function of `frames.Purchase`'s module and a function in scope that takes it: rename one, or call it by its module name ``.
   4. A module's function named like a builtin type's method is refused
      at a call of that method: with `import lsc/path.{split}`,
      `"a,b".split(",")` is `` `split` is both a method of `String` and a function in scope; rename the function ``.
      When the function was imported by name, a help line says to import
      its module without `.{split}` and call it by the module's name
      (docs/l8-path.md, "Misuse", item 4).
5. Errors, each in one sentence that names the fix:
   1. `` `import nowhere` names no module: add the directory, or a dependency named `nowhere` ``
   2. `` modules import each other in a cycle, `a` -> `b` -> `a`: move the shared items into a module that both import ``
   3. `` module `frames` has no item `triple`: check the name, or import another module ``.
      A help line names the item meant when the name differs only in case,
      or is another language's name for it (`dirname` for `lsc/path`'s
      `dir`, `Bool` for `lsc/flags`'s `boolFlag`; src/modules.rs,
      `ITEM_GUESSES`; docs/l8-path.md, docs/l8-flags.md).
   4. `` `frames` is already a name in this module: import it with `as` and another name ``,
      where an item of the module takes the name; for another import of
      the same file, `` `frames` is already a name in this file: import it with `as` and another name ``.
      The same import twice in one file is
      `` `frames` is already imported in this file: remove this import ``.
      The same import in another file of the module is no error: it binds
      there (Modules, item 6).
   5. `` `frames` in `frames.Purchase` is not an imported module: add `import frames` ``
   6. `` `x` names both a local in `f` and an import of this file: rename the local ``,
      for a local that takes the name of an import of its own file, in
      every module. A local may take the name of another file's import,
      and may hide an item of its own module (item 7). For a module
      import, a help line offers to keep the local and bind the module to
      another name, as in `import lsc/path as paths` (docs/l8-path.md).
      The functions `lsc test` writes into a test file itself (its
      helpers and its `main`, from line 2^30 on) are the one exception:
      they read none of the file's imports, so their locals may share an
      import's name. A test file's own `it` bodies, setup and functions
      are held to the rule.
   7. `` `helper` is not defined in module `a`: it belongs to the root module, which no module can import ``
   8. `` a module cannot import itself: remove this import ``
   9. `` `log` is a capability's name: import it with `as` and another name ``,
      so that `log.error(x)` and `fs.readText(p)` stay capability operations.
   10. Built-ins stay built-in: a module's `fn print` is
       `` `print` is a builtin and cannot be redefined ``, as in the root
       module; `import m.{String}` is
       `` `String` is a builtin and cannot be imported: remove it from the braces ``;
       and `import m as List` is
       `` `List` is a built-in name, so this import cannot take it after `as`: write another name ``,
       which `lsc fix` renames to `MyList` with every use of it.
   11. A mode word, such as `saturate` or `truncate`, stays the mode where a
       builtin reads one, in every module, so no struct in any module may
       take its name:
       `` `saturate` is an overflow or conversion mode and cannot name a struct: rename the struct ``.
   12. `` `creds` is imported in `commands.lsc`, not in this file: add `import creds` at the top of this file ``,
       with the help line
       `` an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing ``.
       A name imported by name, `import m.{Order}`, gets
       `` add `import m.{Order}` ``, and a renamed module the same `as`.
       The error comes once for each file and name, at its first use, and
       its later lines give the other files' (Modules, item 6.3). Where
       other files import the name from different modules, as
       `import x/creds` in one and `import y/creds` in another, it lists
       each, and `lsc fix` adds none (Formatting, item 3):
       `` `creds` is imported from different modules in `b.lsc` (`import y/creds`) and `main.lsc` (`import x/creds`), not in this file: add the one this file means at its top ``,
       with the help line
       `` an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing, but cannot choose between the modules other files import under one name ``,
       which the error carries wherever any of its names is such a one,
       though its first is not.
6. The local-shadowing error points at the local's binding.
7. A local, a parameter, a closure's or a loop's binding, a `:=` binding and
   a service's field may hide an item of their own module, the same in the
   root module and in an imported one. The name means the local from its
   binding to the end of its scope, and the item elsewhere. `link` renames a
   module's item only where no local of its name is in scope, and its
   scopes open and close where the checker's do.
   1. Method-call syntax, `n.twice()`, finds a function and never a local,
      so a local `twice` does not hide the function there.
   2. A call of a service's name, `Tally()`, starts the service even where a
      local takes its name, as the checker resolves it.

## Visibility

1. `pub` before `fn`, `struct`, `error struct`, `type` or `service` exports
   the item. A struct's and a service's methods follow the type.
2. Every item is visible inside its own module, in all its files; another
   module sees its `pub` items, in the same package (since the
   release after 2026-11) as in another, and a module of the same package
   also sees its `pub(package)` items:
   `` `helper` in module `http` is not `pub`: another package can use only its `pub` items ``,
   and in the same package
   `` `helper` in module `util` is not `pub`: another module can use only its `pub` items ``,
   with the help `` write `pub(package)` before it to share it with this package's modules, or `pub` to export it; `lsc fix` adds `pub(package)` `` (compiler/lsc/fix_pub.lsc).
   Method-call syntax follows the same rule:
   `` `secret` for `http.Request` is not `pub`: another package can use only its `pub` items ``,
   and in the same package
   `` `encode` for `util.Order`, in module `util`, is not `pub`: another module can use only its `pub` items ``.
   The switch `lightscript/pub-between-modules` (`pubBetweenModulesOn()`)
   turns the same-package half off again.
   `pub(package)` is one nested level: the item is
   visible to the other modules of its own package and refused, with a help
   that says it is `pub(package)`, to every other package. A `pub` item may
   not name a `pub(package)` type in its signature, fields or aliased type.
   The switch `lightscript/package-visibility` (`packageVisibilityOn()`)
   reads `pub(package)` as `pub` when off. `lsc fix` writes it: its
   `pub-between-modules` rule for a new use by a sibling module, and its
   `package-only` rule (`lsc fix --rule package-only`, never a plain fix) on a `pub` item that only the modules of its package
   use and no other package in the workspace names, as the repo's
   `lightscript.package-uses` lists (compiler/lsc/fix_package_only.lsc;
   `LSC_PACKAGE_ONLY=off` is its kill switch).
3. Fields are all visible wherever the struct is.

## Names in diagnostics and IR

1. In the IR, an item of module `frames` is named `frames::Purchase`; of
   dependency `http`'s module `router`, `http::router::route` (with a
   manifest, the package's name: `pacific/http::router::route`). The root
   module's items keep their names.
2. Diagnostics show an item by its import path instead, as the code writes
   it: `` unknown method `x` for `frames.Purchase` ``, `http/router.route` (P1).
3. The visibility checks take an item's package from the module that
   declares it, never from its name.

## Formatting

1. `lsc fmt` writes an import on one line, `import http/router as r`,
   `import frames.{Purchase, total}`, and keeps consecutive imports together.
2. `lsc fmt --write` formats each file on its own and reads no import: it
   writes a file whose syntax tree is unchanged (friction log, toolchain
   12).
3. `lsc fix` adds the imports each file is missing (Imports, item 5.12)
   at the top of that file, in the file's own style: into the sorted block
   where its imports are sorted, else after its last import, else as a new
   block after its heading comment. Every other byte stays: each line
   keeps its line break, `\r\n` or `\n`, the new lines take the file's
   first one, and an empty file gets nothing. lsc-89a37e35's
   `lsc migrate` (and `lsc fix` until 2026-11-05) removed an `as` rename
   that only dodged a clash with a name of another file,
   `import profiles as role_profiles`, where no name of the file it is in
   takes the module's own name, and rewrites `role_profiles.` there, in
   code and in an f-string's `${...}`; `lsc fix` leaves it, and the
   program builds. Each step must keep the program the same, item by
   item: where adding the imports does not, `lsc fix` writes nothing and
   says so, and where taking a rename off does not, `lsc migrate` keeps
   that rename and says so,
   `` lsc migrate: kept `as c2` on `import creds` in `main.lsc`: it could not show the program the same without it ``.
   Where other files import a name from different modules (Imports, item
   5.12), it writes nothing, not even the program's other missing imports,
   says why, and leaves the choice to the writer; once each such file has
   its import, a run adds the rest. It writes no file of another package; `lsc fix <package>`, of a
   folder that holds a package.lsc, also reaches each module of the
   package that its root does not import, linked on its own as a module
   of the package. It reports
   `` lsc fix: added 3 imports to 2 files: an import applies only in the file that writes it ``.
   A `package.lock` that records a changed package's tree hash then needs
   `lsc pkg lock` (docs/upgrading/2026-11.md, "Next release", N17, point
   2.2).

## Not in P0

1. Dependencies of dependencies: every `--dep` is visible to every package.
   P1's manifests give each package its own.
2. `m.f[caps](x)`: explicit capabilities on a qualified call. Bring the name
   in unqualified, `import m.{f}`, and write `f[caps](x)`.
3. Re-exports and nested visibility levels other than `pub(package)`.
4. Private fields. Every field of a `pub` struct can be read and set by
   another package, so a package cannot yet protect an invariant behind a
   constructor.

## Tests

1. `tests/modules.rs`: a program of two packages, types from another
   module in signatures and `is`, nested imports, methods and a struct of a
   module, the M10 program unchanged, visibility, each error above, and
   `lsc fmt` of imports.
2. `tests/imports_per_file.rs`: imports bind per file (Modules, item 6),
   in a root folder of several files, in an imported module and in a
   `--dep` package, natively and on node; and `lsc fix` adding imports and
   removing renames (Formatting, item 3).
