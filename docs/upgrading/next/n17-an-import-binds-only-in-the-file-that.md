---
n: 17
kind: break
fix: lsc fix
pr: lsc/imports-per-file
---

# An import binds only in the file that writes it

On main from `lsc/imports-per-file`. An import binds only in the file
that writes it, and no longer in every file of its folder
(the import-scope design, 1B, 2B, 3C and 4A;
docs/p0-modules.md, Modules, item 6). A module is still a folder whose
files share their `fn`s, structs and other items; only imports change.

1. What you see: a use of a name that only another file of the folder
   imports, which the 2026-11 release accepted, is an error at the use
   that names the file that imports it and the line to add:

   ```
   app/cli/entry/chat.lsc:41:12: error: `credentials` is imported in `app/cli/entry/commands.lsc`, not in this file: add `import credentials` at the top of this file
     help: an import applies only in the file that writes it: `lsc fix` adds each import that a file is missing
   ```

   One error lists every file and name, each at its first use. There
   is no release of warnings first, and no switch back.
2. What to do: run `lsc fix` on each program, with the sources and
   `--dep`s you check it with (`lsc fix src/`, `lsc fix main.lsc
   lib/`). It adds each import a file is missing at the top of that
   file, in the file's own style (into a sorted block at its place,
   else after the last import, else as a block after the file's
   heading comment), and reports
   `` lsc fix: added 3 imports to 2 files: an import applies only in the file that writes it ``.
   It writes only when the program links to the same items as before,
   item by item. `lsc fix` leaves an `as` name that only kept a module's
   name clear of a local or import of another file, as
   `import profiles as role_profiles`; the program builds with it.
   `lsc migrate --from 2026-11` takes it off where it shows the result
   the same program, and rewrites `role_profiles.` in that file; it
   leaves every other `as`. A program that does not link for another
   reason gets no import: fix that error first and run `lsc fix` again.
   Like every `lsc fix` since RC3 (item 19), it formats nothing.
   1. A file of another package is not written: `lsc fix` reports it
      as `would fix (dependency; not written)`. Run `lsc fix` on that
      package, the nearest folder above the file that holds a
      `package.lsc`. There it also reaches the package's modules that
      its root does not import, as a library's modules that only other
      packages import (project Z's `sqlite/`): each such folder is
      linked as a module of the package on its own, and gets its imports
      where it links, and with N21 every other fix too. A folder of
      programs that each have a `main` is left as it is, with a line
      that says to run `lsc fix` on each program; so is a folder whose
      files `lsc fix` cannot read, with its error and exit status 1.
   2. Then re-lock. A `package.lock` records the tree hash of each
      path dependency, so once `lsc fix` changes a file of a package
      that another depends on by path, as `lib/catalog_server` for
      project C's apps, `lsc pkg lock --check` reports the other's lock
      stale, and so do the tests that run it, as project N's and project C's
      `tests/package_locks.rs`. `lsc check`, `run` and `build` do not
      check a path dependency's tree hash (item 17.3), so they still
      pass. Run `lsc pkg lock` on each package that `lsc pkg lock
      --check` reports, dependencies first, or run that round again
      until it reports none: a package's own lock is part of its tree,
      so re-locking it makes the locks of the packages that depend on
      it stale again (project N and project Z took 3 rounds, the others 1).
      Only `tree   sha256` lines change. Point 4 has the counts.
   3. `lsc fix` keeps every other byte of a file it adds imports to:
      each line keeps its line break, `\r\n` or `\n`, and the new lines
      take the file's first one. An empty file gets nothing. An `as`
      name that lsc-89a37e35's `lsc migrate` takes off comes off in
      `${...}` of an f-string too; where it cannot show the program
      the same without it, it keeps the name and says so:
      `` lsc migrate: kept `as c2` on `import creds` in `src/main.lsc`: it could not show the program the same without it ``.
3. Newly allowed: two files of one folder may each import the same
   module, as an application's `chat.lsc` beside `commands.lsc`
   wanted (before: `` `credentials` is already a name in this module ``),
   and a local may take the name of another file's import. The same
   import twice in one file is
   `` `credentials` is already imported in this file: remove this import ``;
   two imports of one name in one file,
   `` `frames` is already a name in this file: import it with `as` and another name ``;
   an import that takes the name of an item of any file of the folder
   is refused as before, `` already a name in this module ``.
   1. Two files may also import different modules under one name, as
      `import x/creds` in `main.lsc` and `import y/creds` in `b.lsc`. A
      third file that uses `creds` with no import of its own gets an
      error that lists them all, since only its writer knows which one
      it means:
      `` `creds` is imported from different modules in `src/b.lsc` (`import y/creds`) and `src/main.lsc` (`import x/creds`), not in this file: add the one this file means at its top ``.
      `lsc fix` writes nothing then, not even the program's other
      missing imports, and says why, and the error's help line says it
      cannot choose wherever any of its names is such a one; add that
      import and run it again. No program that compiled with the
      2026-11 release has this, since there two files could not both
      import `creds`.
4. Which projects: all but project S and project T. On copies at their
   RC3 pin bumps, `lsc fix`, run on each program and folder that the
   RC3 sweep checks, each build that their READMEs or Bazel rules give
   with `--dep`, and each package, added:
   1. Project Q: 336 imports to 133 files. It took 15 `as` names off
      (a rewrite now `lsc migrate`'s) in 11 files (6 of `model`, as
      `loop_model` and `dispatch_model`; 4 of `lsc/json`; 2 each of
      `context` and `provider`; 1 of a tool's `source`), and wrote 5 files' new import without the `as`,
      as `app/cli/entry/chat.lsc`'s `import profiles`, rewriting each
      use, as `role_profiles.Pin` to `profiles.Pin`: 190 lines in all.
      `commands.lsc` keeps `import profiles as role_profiles`: its own
      local `profiles` needs it.
   2. Project Z: 179 imports to 45 files, 172 of them to 43 files of
      `sqlite/`, which only `lsc fix sqlite` reaches (point 2.1).
      `sqlite/parse/imports.lsc`, a file of imports for its folder,
      now binds nothing: delete it by hand.
   3. Project N: 104 imports to 45 files; project E: 60 to 47.
   4. Project F: 53 imports to 48 files, 16 of them in tools built with
      `--dep json=` (four of its tools).
   5. Project P: 28 imports to 24 files, 15 of them in tools built with
      `--dep json=` (five of its tools). A deploy tool got none: it does not
      parse at this release (`this line could continue the item
      above`); fix that, then run `lsc fix` again.
   6. Project C: 12 imports to 12 files.

   Without `lsc fix`, 283 of the sweep's 1,724 lines and 30 of those
   builds fail on this change, each with point 1's error; after it,
   all of them pass. Every `lsc check`, `run` and build of the sweep
   and of those builds that passed with the compiler before this
   change passes after `lsc fix`, and each that failed before still
   fails, for a reason it had before. Where its first error differs, it
   is the same error moved down by the added imports; an error that
   came after one that this change or `lsc fix` removed (two files
   that import one module; a missing import); or an added import that
   a check run without its build's `--dep` cannot find.

   `lsc pkg lock --check` is not among them: it passes on every lock of
   the bumped copies before `lsc fix`, and after it reports these
   stale until point 2.2's re-lock:
   1. Project N: 21 of its 38 locks, so its `tests/package_locks.rs` fails;
   2. Project C: 6 of 32 (five apps and `lib/catalog_server/tests`), so its `tests/package_locks.rs`
      fails;
   3. Project Z: 10 of 12;
   4. Project E: 41 of 98;
   5. Project F: both, its admin app's and that app's tests', so its
      README's `lsc pkg lock --check` of the admin app fails.

   Project P's one lock stays current, and project Q, project S and
   project T have none. After the re-lock every lock passes
   `lsc pkg lock --check`, and only `tree   sha256` lines changed.
5. lsc's own lib packages changed the same way (`lib/catalog_server`,
   `lib/crdt`, `lib/jsonpath`, `lib/ot`, `lib/search`, and the tests of
   `lib/http`, `lib/url` and `lib/websocket`): each file imports what it
   uses. So did lsc2 and CI's own code, whose file of imports for its
   folder is gone. A vendored copy (item 17) of
   one that the release changed must be re-copied, or fixed with
   `lsc fix` in place, and re-locked.
