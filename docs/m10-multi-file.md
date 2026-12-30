# M10: programs of several files

steady (task 1061) is too large for one file, and LightScript has no modules
yet. M10 is the smallest step that lets a program span files. A module system
with imports is a later design question; nothing here constrains it.

## Sources

1. `lsc check`, `lsc ir`, `lsc build` and `lsc run` take one or more sources.
2. A source is a `.lsc` file or a directory. A directory stands for the `.lsc`
   files directly inside it, not in its subdirectories, in byte order of name.
3. The files form one program with one namespace, as if joined in order.
   Every existing rule holds across files: one `main`, and no name defined
   twice. An `import` is the exception: it binds only in the file that
   writes it, so each file imports what it uses (docs/p0-modules.md,
   Modules, item 6).
4. A file named twice, directly or through a directory, is an error:
   `` error: `a.lsc` is named twice ``. A file that the program's imports
   reach (P0) is its module's, and naming it beside the entry adds
   nothing: `lsc check main.lsc store/*.lsc` checks the program
   `lsc check main.lsc` checks (friction log, toolchain 13). The package
   root, where imports resolve and `deps.lsc` is read, is then the
   deepest folder that holds the named files left, and where nothing is
   left out, a named file's folder whose `deps.lsc` makes the others a
   dependency's files: `lsc check tests/test_view.lsc view/*.lsc` checks
   from `tests/` (`sources::load_with`). Discovery parses each file on
   its own, so a file that does not parse hides only its own imports,
   and the first such file's error is reported at its place, before the
   program is compiled: in the joined text, a file cut short would carry
   its error into the next file. Where no folder takes the program, an
   error in a named folder's `deps.lsc`, then a parse error, is reported
   before the unread `deps.lsc`. A named `deps.lsc` is no source and is
   left out (`sources::named_deps_list`). Where named paths mix absolute
   and relative, the folder that holds them is found from their real
   paths.
5. A directory with no `.lsc` file is an error:
   `` `dir` has no .lsc files ``.
6. `lsc run` passes the arguments after `--` to the program. Without `--`, the
   leading arguments that are `.lsc` files or directories are sources, and the
   rest go to the program, so `lsc run a.lsc x y` works as before. A file
   whose line 1 is a `#!` header is a script: it is the only source, and
   every argument after it goes to the program, `--` included
   (docs/script-mode.md). A directory with no `.lsc` files after the first
   source was most likely meant for the program (friction log, Toolchain
   14 and Runtime 8: `lsc run extract.lsc outdir`), so its error says to
   put the program's arguments after `--`, with the command line to run.
   Reading it as a program argument instead would make the meaning of a
   command depend on what the directory holds.
7. `lsc build` with more than one file needs `-o`.
8. `lsc fmt --check` and `lsc fmt --write` take sources too, each file on
   its own (docs/m6-formatter.md). `--check` lists each unformatted file on
   standard error. When the formatted text would have another syntax tree,
   `--check` prints the refusal `--write` gives, with no command to fix it.
   `--write` rewrites each file whose formatted text has
   the same syntax tree, so a library file with no `main` is written alone:
   `lsc fmt --write steady/lib`. With neither flag, one file named alone
   prints its formatted text; several paths, or a folder, are checked as `--check`
   checks them, and when one is not formatted and at least one can safely
   be rewritten, a last line names the `--write` command for the same paths.

## Diagnostics

1. A diagnostic names the file and the line within that file:
   `lib/frames.lsc:12:5: error: ...`.
2. A use of a name that only another file imports names both files:
   `` main.lsc:4:9: error: `creds` is imported in `lib/commands.lsc`, not in this file: add `import creds` at the top of this file ``.

## Layout for steady

1. `steady/lib/` holds the code with no `main`.
2. `steady/main.lsc` holds `main`: `lsc build steady/lib steady/main.lsc -o steady`.
3. `steady/tests/*.lsc` are programs with their own `main` and `// expect:`
   lines, built with `steady/lib`.
