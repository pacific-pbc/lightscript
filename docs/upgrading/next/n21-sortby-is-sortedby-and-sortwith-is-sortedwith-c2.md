---
n: 21
kind: break
fix: lsc fix
pr: lsc/shims-checker
---

# `sortBy` is `sortedBy`, and `sortWith` is `sortedWith` (C2)

1. What changed. A method that returns a copy takes a past-tense name
   (the stdlib roadmap's C2). S2-08 gave `sortBy` a second name,
   `sortedBy` (N6); now `xs.sortedBy(x => key)` is the only name, and the
   comparator sort `xs.sortWith((a, b) => ...)` is
   `xs.sortedWith((a, b) => ...)`. The old names are compile errors, as
   N20's is, and `lsc fix` rewrites each call. `sortedWith` is a new
   name, so, as N4 says of the methods added since RC3, beside a
   function of yours named `sortedWith` that takes the List,
   `xs.sortedWith(f)` is an error, and lsc-89a37e35's `lsc migrate`
   writes the plain call. The errors that name the sort say
   `sortedWith`: "`sortedWith` needs a comparator that returns a
   signed integer", and `sorted`'s "use `sortedWith` with a
   comparator".
2. What they see:

   ```
   error: `sortBy` is now `sortedBy`
     help: `lsc fix` rewrites it
   ```

   Where a function of yours named `sortedWith` or `sortedBy` takes the
   List, the module's own or one imported by name (`import
   util.{sortedBy}`), the renamed call would be N4's error, so `lsc fix`
   leaves the call and the help says to rename that function first:

   ```
   error: `sortWith` is now `sortedWith`
     help: your function `sortedWith` takes this receiver too, and the built-in method's call beside it would be an error: rename that function, then `lsc fix` rewrites this call
   ```

   The old name never calls a function of yours on a List, in any
   module: `xs.sortWith(3)` beside a `fn sortWith` of yours, or `import
   util.{sortWith}`, is the same error, whose help gives the plain call
   to write, `sortWith(xs, 3)`, which `lsc fix` does not write. Such a
   call was an error in the 2026-11 release too. So is an old name's
   closure of a shape the sort does not take, as `xs.sortWith(x => x)`,
   which named the shape before.

   None of the nine has such a function.

3. Who it hits. Lines that call `.sortBy(` or `.sortWith(`, outside
   vendored copies of lsc's lib:

   | Project | `sortBy` | `sortWith` | `lsc fix` rewrote |
   | --- | --- | --- | --- |
   | project F | 31 | 2 | 33 |
   | project E | 16 | 0 | 16 |
   | project P | 12 | 0 | 12 |
   | project Q | 11 | 0 | 11 |
   | project C | 9 | 0 | 9 |
   | project Z | 2 | 3 | 5 |
   | project N | 1 | 0 | 1 |
   | project S, project T | 0 | 0 | 0 |

   The counts are of the commits this note scans (projects F, P, Q and N, and the CI host's
   copies of the other five); the survey's
   larger ones (project F 81) were of older copies. lsc's own tree had 106
   lines in 52 files, its docs aside.

   Vendored copies of lsc's lib call them too: project N's `lib/ot` (22
   lines), project E's `lib/jsonpath` (3) and project C's
   `lib/catalog_server` (1). This release's copies use the new names, so their tree
   hashes moved (N15).
4. What to do. Run `lsc fix` on your sources and on each package it
   names as a dependency, as in "Do this to upgrade", step 2. Re-copy
   vendored packages from this release and re-lock them (N15).

   The proof. On `git archive` copies of the nine, `lsc fix` ran on
   each program's sources (each file with `fn main`, or its package, and
   each command a header comment, README or script names, with `--dep`
   folders as given), then on each package it reported as a dependency.
   It rewrote every `sortBy` and `sortWith` above, and the vendored 26,
   with no hand edit. A diff of these copies against copies that main's
   `lsc fix` (156c80b6, which adds N17's imports and N18's labels) made
   holds only the renames and the old literal spellings below, and
   `lsc fix --check` of the 952 programs then finds no error that main's
   does not, but N24's one and 4 that main's stop at an old literal hid:
   checks of a file without the folder or `--dep` it is built with
   (project F's `tools/repoint-links/main.lsc` and `tests/links.lsc`
   alone, project P's `offices/lease-term/lease.lsc` without `--dep
   fitout`), whose errors main's compiler reports too once the literals
   are rewritten; with their folder or `--dep` they check. Two cases
   needed this release's `lsc fix`, not only its new names:
   1. Project Z's 3 calls in its `sqlite` package
      (`sqlite/gen/pragma.lsc:485`, `sqlite/schema/schema.lsc:201`,
      `sqlite/vm/exec.lsc:565`). `lsc fix ci` reports each as a
      dependency it does not write, and `lsc fix sqlite` rewrites them:
      the package's root, `sqlite.lsc`, imports none of its modules, and
      `lsc fix` on a package makes every fix in such modules, not only
      N17's imports (N17, point 2.1).
   2. Project F's `tools/steward-dated-check` has RC1's `c'x'`
      (`lib.lsc:171`) beside its `sortWith` (`lib.lsc:776`). The lexer
      refuses `c'x'`, so `lsc fix` could not read the file, and the
      `lsc fmt --write` that its error names
      checked the program first and refused its `sortWith` (since docs/upgrading/next/the-command-line-lsc-fmt-an-entry-with.md it
      formats each file on its own), so neither could rewrite the file.
      `lsc fix` now rewrites the old literal
      spellings too, as `lsc fmt` writes them: `c'x'` as `char'x'`,
      `r'...'` as `raw'...'`, and a plain `"..."` that interpolates as
      `f'...'`, with a `'` in its text as `\'`; an interpolated
      expression keeps its text. So `lsc fix` rewrote 32 such lines in 4
      of project F's files, 78 in 10 of project P's and 1 in project N's, which
      main's `lsc fix` could not read, and nothing else in them.
