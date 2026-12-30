# M21: `lsc fix`, and the "names zig" rename

The design is the gavel "names zig" of Sep 28 2026, in
the syntax batch of 01:45 UTC,
and the `lsc fix` milestone agreed in
the concurrency review.

## Naming rules

1. Functions, methods and callable values are camelCase: `readText`,
   `parseCommand`, `onDone`.
2. Variables, parameters and struct fields are snake_case: `retry_count`.
3. Types, interfaces and services are PascalCase, with initialisms as
   ordinary words: `IoError`, `HttpRequest`.
4. Constants follow the variable rule.
5. The checker warns (not errors) on a function name with an underscore,
   and on a variable, parameter or field name with a capital letter:
   ``function names are camelCase: write `parseCommand` ``. The warning
   names the fixed spelling.

## Built-in renames

1. Every built-in function and method whose name has an underscore takes
   its camelCase form: `fs.read_text` becomes `fs.readText`,
   `bytes.u64_be` becomes `bytes.u64Be`, `xs.parallel_map` becomes
   `xs.parallelMap`, `clock.now_ms` becomes `clock.nowMs`, and so on for
   every name in compiler/lsc/.
2. The old spelling is a compile error that names the new one, with the
   help line ``lsc fix` rewrites it``:
   ```fs.read_text` is now `fs.readText` ``. `lsc fix` rewrites it.
3. There is no warning phase. A rename is an error in the release that
   makes it, natively and with `--target node` (the guidance of
   Nov 4 2026: every break is loud, and `lsc fix` migrates it). The last
   rename that had a warning phase, `proc.pid()` to `proc.selfPid()`
   (S1-11, so that `pid` names a child's, `p.pid`), is an error since
   the release after 2026-11, and compiler/lsc/typer_names.lsc (`renames`) has no
   `PENDING` list any more. The renames since S2-08, `xs.sortBy(f)` to
   `xs.sortedBy(f)` and `xs.sortWith(f)` to `xs.sortedWith(f)` (C2: a
   method that returns a copy takes a past-tense name), are errors the
   same way.
4. A call of an old list method's spelling that the built-in does not
   take, as `xs.sortWith(3)` or `xs.sortBy(f, 2)`, is the same error
   (compiler/lsc/typer_values.lsc, `oldSpellingCall`),
   where the built-in's own error said `` `map` needs a closure `` or
   counted its arguments. So is a closure of another shape, as
   `xs.sortWith(x => x)`, or one whose value the sort cannot use, as
   `xs.sortWith((a, b) => "x")` or `xs.sortBy(x => [x])`, where the
   built-in's error named the shape under the old name. Its help line
   shows the closure the new name takes or, beside the program's own
   function of the old name that takes the list, says to call that
   function as a plain call, `sortWith(xs, 3)`. The function may be the
   module's own or one imported by name, as `import util.{sortWith}`: on
   a List, an old name never calls a function of the program's with
   method syntax, in any module. `lsc fix` rewrites no such call, since the call does
   not check. A current name's call with no closure names it:
   `` `sortedWith` needs a closure ``.
5. A function of the program's that the new name would call, as a
   `fn sortedBy` of the module's or `import util.{sortedBy}` beside
   `xs.sortBy(f)`, makes `lsc fix` leave the call: the help says to
   rename that function first (compiler/lsc/typer_receivers.lsc, `warnRename`). Only the
   linker can tell what a name the source does not write would bind, so
   it records that function for each such call (compiler/lsc/parser.lsc,
   `Program.takers`).

## `lsc fix`

1. `lsc fix [--check] [--exit-changed] [--prod] [--fmt] <source>...
   [--dep name=dir]` rewrites deprecated syntax in place. It exits 0
   when nothing is left to fix, whether or not it changed files, and 1
   when something is: an error, or a site whose edit it cannot place,
   which it lists (one error per function) as `file:line:col: not repaired: why` after writing
   every edit that does place, or a file it put back because its edits would give
   the program a new error (a lone file's edits would stand aside, exit 2). `--check` lists what it would change and exits 3
   if anything would; `--exit-changed` exits 3 when it changed a file.
   1. Each rewrite replaces only its own tokens' bytes (span edits, RC3):
      every other byte of the file, its spaces, blank lines, line breaks
      (CRLF too), comments and a missing final line break among them,
      stays as it was, so a pin bump that runs `lsc fix` on a repository
      not in `lsc fmt` form gets a diff of its fixes only. A file with
      nothing to fix is not written. A second run changes nothing.
   2. `name := <= e` is one edit, from `:=` to the end of `<=`, so
      `x := <= e` becomes `x <:= e`; `...` becomes `pass` with a space
      only where a word touches it.
   3. `--fmt` also formats each file as `lsc fmt` does, which was the
      only behaviour before RC3. It compiles the program before and after
      formatting and refuses to write if the LLVM IR differs (item 7).
   4. `--prod` also rewrites each `print` to `log(x)` (or `log.info(x)`
      where the program has a `log` of its own).
   5. A package with no `main` is fixed as a library, and checked as a
      program that imports it checks it: a method call of one of its own
      functions whose name a type of the program also has as a method
      calls that method, as the linker makes it (RC3 final review).
   6. `--wait-on-error` (S1-13) rewrote each `!` that a task of its
      `await:` block may run past, as RC2's `!` did (item 8). Since
      2026-11-05 that rewrite is `lsc migrate --wait-on-error`'s, and
      `lsc fix --wait-on-error` is an error that says to run it.
   7. It logs each edit to `.lightscript/fix.log` at the project's
      root (L1.3, compiler/lsc/fix_report.lsc): for each file it changes,
      `<file>: fixed`, then each changed line as ``<file>:<line>:
      `before` -> `after` ``, and lines added or removed as a block of
      `-` and `+` lines under `<file>:<line>:`. On standard error it
      prints a summary: a line for each rule that made an edit, with
      its number of places and what it rewrites, then `lsc fix: made 3
      edits in 2 files; each edit is in .lightscript/fix.log`. The line
      is the file's line on disk when it ends: as written, or as it
      still is with `--check` and for a dependency. `--check` says
      `would fix` and `would make`, and prints each `<file>: would fix`
      on standard error too. A run that changes nothing prints nothing
      and writes no log. The edits come from a line diff of each file
      before and after, so every pass's rewrites are listed, the
      imports, `--prod` and `--fmt` among them. `lsc migrate`, which
      runs the same passes, prints its edits itself and writes no log.
2. Rewrites, each one meaning-preserving:
   1. the built-in renames above;
   2. user function names with underscores to camelCase, at the
      definition and every call in a program without imports, when the new
      name does not collide with another name (a collision is reported, not rewritten);
   3. `x -> expr` closures to `x => expr`;
   4. `tasks:` to `await:`;
   5. `name := <= e` to `name <:= e`;
   6. `Shared[T]` to `Shared<T>`;
   7. the old empty statement, `...` or `…`, to `pass` (Oct 11 2026; see [M3c](m3c-unions.md)).
   8. two repairs that the check's own error points to (RC3), each made
      where a program that compiled on its pin would otherwise stop
      compiling:
      1. a `mut` binding that the program reassigns ("cannot reassign
         `x`: it is a `mut` binding, not `let`", a change on forge main)
         is declared `let mut`, which allows what `mut` allowed before that change;
      2. a method call of the program's own function that a built-in
         method of the same name, added since the oldest supported pin,
         now makes an error ("`join` is both a method of `List<str>`
         and a function in scope") becomes a plain call,
         `words.join(",")` to `join(words, ",")`, which calls what the
         method call called on the pin. Only the methods added since
         (compiler/lsc/fix_plain_calls.lsc, `addedSinceRc3`) are rewritten: a method every pin
         has, as `List.get`, never called the program's function, so a
         plain call would give the call a meaning rather than keep one.
         When the next check refuses the plain call, as `xs.first()`
         beside a `fn first(c: Config)`, the call is put back and its
         function keeps the error. Since 2026-11-05 this is a migration,
         `new-methods-plain-call`: lsc-89a37e35's `lsc migrate` made it,
         for code written for an lsc before 1f5e44d6, and `lsc fix`
         leaves the call and says to run `lsc migrate`
         (docs/upgrading/README.md).
3. `lsc fix` never changes a program's behaviour. The parsed program after
   a fix equals the one before up to the renames, with two exceptions
   that keep its behaviour: a `let mut` declaration where `mut` was, which
   allows the same reassignments, and (by `lsc migrate` since 2026-11-05)
   a plain call where a method call was, which calls the same function.
   `--prod` opts into a change (docs/m5-capabilities.md, "Operations"
   item 1.3), and so does `lsc migrate --wait-on-error` (item 8).
4. A function with an error that `lsc fix` does not repair is set aside,
   as an `@extern` function's body is, and the rest of the program is
   fixed. It keeps its text but for the two repairs of item 2.8 (the
   second by `lsc migrate` only, since 2026-11-05), which are made first
   wherever the check's error points, a proof error's later errors
   (`also`) included. `lsc fix` prints each such error, says how
   many functions it left and how many repairs it made in them, and exits
   1. An error outside any function's body, as in a struct or a
   signature, stops it before it writes a file.
5. Programs with imports use the same module and dependency resolution as
   `lsc check`. Fix rewrites built-ins and deprecated syntax in every file
   of each imported module in the root package. It reports what would
   change in dependencies given with `--dep`, each file as `<file>: would
   fix (dependency; not written)`, but never writes their files: `lsc fix`
   on the dependency's package, the nearest folder above the file that
   holds a `package.lsc`, writes them.
   Unimported directories stay unchanged, but for `lsc fix <package>`,
   which links each module of the package that its root does not import
   on its own and makes every fix there (compiler/lsc/fix_unreached.lsc,
   `fxUnreachedModules`). Legacy syntax is repaired in memory before
   import discovery, including imports in nested modules, and so are the
   old literal spellings `c'x'`, `r'...'` and an interpolating `"..."`,
   which `lsc fix` writes as `char'x'`, `raw'...'` and `f'...'`
   (compiler/lsc/fix_syntax.lsc, `fxRespellLiterals`; a plain `"..."` without Python's `f`
   prefix is rewritten only when every `${...}` expression is
   comment-free, parses cleanly, and references names written in the
   file). `lsc fmt --write` checks each file's own syntax tree: it
   rewrites `c'x'` and `r'...'`, refuses a plain `"..."` that holds
   `${`, and leaves the renames to `lsc fix`.
6. In programs with imports, fix reports user-function and method renames
   for manual edits. It preserves their declarations, calls and imports.
   These reports are warnings; `--check` exits 3 only when an automatic
   fix, or with `--fmt` formatting, would change a file.
7. Fix resolves built-in calls by type, verifies that the rewritten calls
   keep their resolution, and with `--fmt` compares LLVM IR before and
   after formatting. Every file is checked before any file is replaced. An unresolved call
   in an unused closure stops the fix rather than guessing its target.
8. `lsc migrate --wait-on-error` (S1-13, compiler/lsc/migrate.lsc and
   compiler/lsc/migrate_table.lsc; it was
   `lsc fix --wait-on-error` until 2026-11-05) keeps RC2's meaning
   of `!` inside an `await:`, `await for` or `await while` block: RC2's
   `!` waited for the block's tasks, S1-13's asks them to stop
   (docs/m7-tasks.md, "Cancellation" item 6.3). Each `!` outside a
   generator that a task of its block may still be running at becomes a
   binding and `if v is E: return v`, after the other rewrites (and, with
   `--fmt`, before formatting), in the root package's files; a `!` it
   cannot move without changing the order of its line's calls, or that
   runs only on some paths (after `and`, in a loop's or an `elif`'s
   condition), stays, with a warning (docs/reference.md, "Commands" item
   10.2). A name's `x!` in place reads `x` only where a check of the
   rewrite itself shows that `x` holds no error there, so a new value on
   any path (a branch, a loop's pass before) keeps its test. Its output's
   IR differs from its input's by design; with `--fmt`, formatting is
   still compared. It places each `!` by the checker's types, so while a
   function has an error that `lsc fix` does not repair (item 4) it
   rewrites no `!`, and its last line says so.

## Migration

1. Run `lsc fix` over tests/programs, tests/errors (updating `// error:`
   texts that quote a renamed name), app G's folder, and the docs of built syntax
   (not the design documents).
2. Keep each PR under 100 changed files: land the compiler and `lsc fix`
   first (the built-in renames accept both spellings in that PR, with the
   old one a warning), then migrate in PRs by directory, then make the old
   spelling an error in the last PR. Since Nov 4 2026 a rename lands as
   an error at once, with its `lsc fix` rewrite and its migration of the
   repository in the same change (Built-in renames, item 3).

## Tests

1. Unit tests for each rewrite, including a collision that is reported.
2. A test that runs `lsc fix` over a copy of every tests/programs fixture
   and checks the output program prints the same lines, keeps every line
   break, and that `lsc fix --check` then finds nothing to change.
3. Error fixtures for each old built-in spelling (in the last PR) and the
   naming warnings.
4. With `--dep`, fix updates root-package files and reports dependency
   changes while preserving every dependency file byte for byte.
5. tests/m21_fix_spans.rs: on files not in `lsc fmt` form (braces, runs
   of spaces, a tab, blank lines, a trailing space, a CRLF line, no final
   line break), alone, as a linked program with a dependency and with
   `--prod`, the fixed file equals the input with only the rewritten
   tokens changed; a second fix and `--check` change nothing; the fixed
   program prints the same natively and on node; `--fmt` formats.
6. tests/m21_fix_repairs.rs and compiler/lsc/fix_*.test.lsc: the two repairs
   in the root module, an imported module and a library; a repair after
   a proof error; a function set aside with its error, its text and its
   repairs, and the summary line that counts them; a method every pin
   has, and a plain call the check refuses, left with their errors; a
   library checked as a program that imports it checks it.
