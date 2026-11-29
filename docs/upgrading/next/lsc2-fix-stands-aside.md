---
kind: break
fix: none
pr: 1293
---

# `lsc fix` rewrites a file, a program of modules, a folder or several sources once lsc2 is `lsc`, and stands aside elsewhere

From `lsc/ship-fix` (the first part of lsc2's `lsc fix`) and its
second part, `lsc/ship-fix-2`. It comes with the release that ships lsc2,
the self-hosted compiler, as `lsc`.

1. What changed. lsc2's `lsc fix` prints and writes what lsc's does, byte
   for byte, for one source, a program of modules, a package, a folder or
   several sources. That covers the old syntax and literals, old Map
   literals, renamed built-ins, a program's own snake_case functions and
   methods, which a program of modules keeps with a warning, name
   collisions, `--check`, `--exit-changed`, the summary and
   `.lightscript/fix.log`. A function whose body has an error is set
   aside, its error printed once the rest is fixed, and the run fails;
   a plain `int` counter's step the check cannot prove fits is written
   `x.add(1, saturate)`, with a note under its edit, a `mut` binding the
   program reassigns is declared `let mut`, a `let` that took a
   search offset's range is given the type its help names, a wait for
   a function that waits on no path goes, a call that waits takes its
   wait (rule S9), code written for the `json.JsonError` that
   `json.decode<T>` gave names `json.DecodeError`, and in one file
   built for node or js, a task requirement that a JS object may meet
   takes an `IoError` member in its result. An integer literal or a
   name proven in 0..65535 where a `Port` goes is wrapped in
   `Port(...)`, and an `IoError` literal, kind test or case on `e.kind`
   is written with its member, as `NotFoundError(...)` or
   `e is NotFoundError`. A parameter a generator takes `mut` loses its
   `mut`, and a body that changes it changes a copy of its own,
   `mut xs_copy = xs`, while each call loses its `mut` or `now`. A log
   write or random draw
   that misses its wait, a statement that drops an error, a `while`
   loop that goes round again after an error and a method call that a
   built-in method now takes from the program's own function are held
   for `lsc migrate`, as lsc's `lsc fix` holds them, and set their
   function aside. A program with no `main` is checked as a program
   that imports it checks it, where a method call reaches no function
   of its own that has the name of a method of one of its types. Each
   capability a function holds and never uses goes, and each a call's
   list passes that the callee does not need, with each wait that
   leaves with nothing to wait for, but one a package must hold to
   grant it to a dependency; the root package.lsc then loses each
   capability no function holds, as lsc says. A module of the package
   that no module imports is fixed with no package.lsc, as lsc fixes
   it, so there a capability goes even where the package grants it.
   A program that uses lsc/base64, which lsc removed, has each of its calls and types
   written as the built-in that replaced it, and loses its imports and
   the package.lsc dependency on it, as lsc says, with a line that says
   to leave out a `--dep` that names a copy of it, or fails where the
   rewrite would make `Base64Error` and `ParseError` one type or change
   a type test's answer, as lsc does. Where a dependency's package.lsc
   still depends on a copy of it, the run writes the program's files,
   then gives the error at each such dependency, says to copy each again
   from the release and fails, as lsc does. A `--dep lsc=<folder>` is the
   program's own `lsc` library, whose files are a dependency's and
   whose `base64` module is the package lsc removed only where it holds
   lsc's own text, as lsc says. Each
   file gets the imports it uses that only another file of its module
   wrote, in a package with no package.lock too, and where other files
   import a name from different modules,
   the fix says so, writes nothing and fails. `lsc fix <package>` fixes
   each module of the package that no module imports too, after the
   root's files, its old Map literals paired as the root's are, each
   file that the fix of the root or of an earlier module writes read as
   written, and says which it leaves as they are: a folder of programs, a module it
   cannot read, and one whose files import a name from different
   modules. Its rename of a name that takes a built-in name reaches a
   `path` dependency's file too, which it names and does not write.
   A program that lsc links a hidden module into, such as one that calls
   `s.writer()` or names `hash`, is fixed as any other, and so is one
   that `link` changes even alone, as one with a `const`, a type of
   cases, labels on its calls, a field default other than a plain
   literal or `callerLocation()`, where an error as it links, such as a
   typed call of `lsc/json` that the file does not import, ends the
   fix as lsc's does. Each top-level
   item of the program's own that takes a built-in name, and each
   import that binds one, is renamed with every use of it first:
   `struct Watch` becomes `MyWatch`, `fn within` `myWithin`, and
   `import m as hash` `import m as myHash`; a name an earlier `lsc fix`,
   or a release of lsc's lib, renamed an item from is written as the
   new name, `util.Watch` as `util.MyWatch` once util's `Watch` is
   `MyWatch`, and `json.Writer()` as `json.jsonWriter()`. Beside a
   folder that several programs join, whose `TimedOutError` one
   program's fix renamed to `MyTimedOutError`, another file's bare
   `TimedOutError` is written as `MyTimedOutError` where that repairs
   the check, and else the fix ends with the link's error. So it is in
   a module of a package that no module imports. With `--fmt`
   and no error left, each file is formatted too, and with `--prod` each
   `print` becomes `_ <= log.out`, and each call of a function that
   then waits takes its wait. A `--dep` folder's files, and those of a
   folder that deps.lsc in the initiating root lists, are repaired and
   written by the ordinary local-source default. `--root-only` leaves
   them unwritten; `--check` proposes all selected edits together without
   writing any source or log. `--deps` was removed and gives an upgrade
   error rather than acting as a compatibility alias. Optional `--fmt`
   and `--prod` transforms now affect only named/root sources, even while
   ordinary repairs include declared local dependencies. Formerly,
   `--deps --fmt` could format a dependency too: run
   `lsc fmt --write <folder>` explicitly instead. Likewise, replace
   `--prod --deps` with an explicit `lsc fix --prod` in the dependency's
   own checkout where that production conversion is wanted.
   A test file, `x.test.lsc`, with its `describe` and `it` blocks, is
   fixed as any other, and a named folder or a module of the package
   that no module imports brings its test files, as lsc reads them; a
   test block in a file that is no test file, or a test file's own
   `main`, ends the fix with lsc's error.
   Where lsc2 does not match lsc yet, it changes nothing, prints one line
   on standard output and exits 2, a status `lsc fix` never uses:

   ```
   app: stands aside: a module of the package that no module imports, that imports a dependency's module yet: app/extra
   ```

   It stands aside on:
   1. a `--dep` folder whose package.lsc may depend on a copy of
      `lsc/base64` (a `--dep` folder that is itself a copy is read and
      named, not written);
      `--prod` on a program that calls a package lsc removed; and a change
      to a file of a package.lsc's `path` dependency (manifest packages
      remain read-only, distinct from the ordinary local-source default);
   2. a call of an lsc/ui element builder
      with an attribute List, as `ui.div([ui.class("x")], [...])`, which
      lsc's `lsc fix` writes with labels and a block, and a `describe`
      block's line that lsc copies into two or more of its tests and
      fixes in each copy;
   3. `--fmt` where no error is left and lsc's build of the program may
      refuse it, as a library with no `main`, a program for another
      target or one that holds `camera`, `keychain` or `gpu`, or where
      formatting may change the program;
   4. an error that lsc's `lsc fix` repairs in another way, or holds for
      `lsc migrate`, a built-in a release renamed, such as `TimedOut`,
      anywhere, an `IoError` literal or kind test in a program that binds
      a member's name, and, in a program with a `while` loop whose head
      binds a name, an error in a function, or such a loop, that a
      built-in name renamed earlier on its line moves, a name that
      `lsc fix` renames after an old Map literal on its line, and an
      error as a program links after an old Map literal or a renamed
      name on its line; and a generator's `mut` parameter that lsc's
      `lsc fix` leaves with its error, or copies in a program with a
      `while` loop whose head binds a name, in a program with an item of
      a built-in name, or in a dependency's file;
   5. an error as the modules link; bare built-in names beside an item
      an earlier `lsc fix` may have renamed from them where lsc2 cannot
      tell the order lsc's link meets them in, which sets which it
      writes, as in a type and its argument (`Watch<Writer>`), or where
      a check of a text that writes them stands aside; names an earlier
      fix renamed where
      lsc2 cannot tell the order lsc's link meets them in, which sets
      what lsc prints, as in a constant or a type and its argument; and a
      program's own `callerLocation`;
   6. a module of a package that no module imports, with an old Map
      literal whose pairs take other lines, an import of a
      dependency's module other than a package.lsc `path` dependency's,
      or a name that takes a built-in name in a file of the `lsc` library
      lsc carries, or whose fix ends with an error as its modules link or
      drops an import of a package lsc removed from a `path`
      dependency's file, which lsc's `lsc fix <package>` fixes too; a
      capability held or passed and never used in one file that lsc
      links a hidden module into or that has an item of a built-in name,
      and a removal of an unused capability that leaves an error naming
      a module's item;
   7. a file whose name may mark a target, such as `extra.node.lsc`,
      which lsc leaves out where it builds for another target, and a
      named path that starts `././`;
   8. a named source that a module of the program holds, which lsc
      reads as that module's file;
   9. an error as lsc loads a program's modules, and a module whose
      files do not parse as one text; but where one named source, which
      has no old syntax `lsc fix` rewrites, imports the modules, old
      syntax that a module's file has and `lsc fix` cannot rewrite, and a
      symbolic link on an import's path, are lsc's errors, as lsc gives
      them;
   10. an error as lsc loads named sources that import nothing, where a
       named source has old syntax that `lsc fix` rewrites, or the named
       sources parse one by one but not joined;
   11. a program of several files or modules built for node or js
       (a `// targets: node` line, or a file named as `store.node.lsc`),
       whose task requirements `lsc fix` widens with `IoError`, one
       file built for node or js whose library build lsc2 does not
       make yet, a file it cannot read for a reason other than a
       missing file, a file whose
       folder it cannot read, a folder for `fix.log` it cannot read or
       write a file in, a first write that fails, and a file named with a
       final `/` beside a `deps.lsc` or `package.lsc`;
   12. lsc/base64, where a dependency of a dependency still uses it, in
       a program that does not link.
2. What they see. The `stands aside` line and exit status 2. Each named
   source gets the rewrites that read its own text alone (old literals and
   syntax) first, listed and logged as any fix's edits are; no other file
   changes (docs/upgrading/next/lsc-fix-writes-source-level-edits-past-a-stop.md).
3. Who it hits. Anyone who runs `lsc fix` on those inputs with the lsc2
   release before lsc2's later `fix` parts land. Our downstream-bump tool runs
   `lsc migrate`, not `lsc fix` (docs/upgrading/next/lsc2-migrate-makes-no-migration.md).
4. What to do. Where it applies, run `lsc fix` on what lsc2 rewrites,
   such as one file or a package's modules one at a time. Otherwise run
   lsc's last Rust release's `lsc fix` until lsc2's later parts land.
