---
n: 45
kind: break
fix: none
pr: 
---

# `lsc/search` needs `task`: its walk and search run in tasks

1. What changed. `search.walk` and `search.search` walk each directory,
   and read and search the files, in tasks, which made a search over
   this repository 2.1 to 4.4 times faster (docs/l4-search.md,
   "Measurements"). They are declared `[fs.read, task]`, and the package
   declares `capabilities: [fs.read, task]`. Results are the same, in the
   same order, error for error, with one fix: a pattern with a POSIX
   class, as `[[:digit:]]+`, took `]` as the literal every match holds, so
   it found nothing in a file without a `]`; it now finds every hit.
   `search.Matcher` gains a field, `exact`.
2. What they see. A function that calls them without holding `task`:

   ```
   main.lsc:4:17: error: `lsc/search.search` needs `task`; `grepAll` does not hold it
     help: list it in the declaration, as in `fn grepAll[fs.read, log, task](...)`; each caller of `grepAll` then needs `task` too
   ```

   A project that takes the package as a `Dep` with `grant: [fs.read]`:

   ```
   package.lsc: error: the dependency `search` declares `task`, which its grant does not allow: add `task` to its grant in package.lsc, or remove the dependency
   ```

   A call with its own capability list that leaves out `task`, as
   `search.walk[fs.read.under(dir)](...)`, gets the first error even
   when the caller holds `task` (docs/l4-search.md, gap 11).
3. Who it hits. Project F's `infra/test/run.lsc` (`grepTf`, which imports
   `lsc/search`). No other consumer calls the package.
4. What to do. Add `task` to each function on the path from `main` to
   the call, and to the call's own capability list if it has one; for a
   `Dep`, add `task` to its `grant:` and to the project's `capabilities`,
   then run `lsc pkg lock`. `lsc fix` does not add it: a grant is a
   decision about authority, and the error says what to write. Code that
   writes a `search.Matcher(...)` literal, rather than calling
   `search.matcher`, adds `exact: false`; the compiler names the missing
   field.
