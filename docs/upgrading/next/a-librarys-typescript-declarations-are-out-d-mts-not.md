---
kind: break
fix: none
pr: 993
---

# A library's TypeScript declarations are `<out>.d.mts`, not `<out>.d.ts`; `--target js`

1. What changed. `lsc build --target node <source> -o <out>` writes the
   library's declarations to `<out>.d.mts`, and no longer writes
   `<out>.d.ts`; the module is `<out>.mjs`, as before, and its bytes and
   the declarations' text are unchanged. TypeScript reads `x.d.mts` for
   `import "./x.mjs"` in every module resolution mode and never read
   `x.d.ts` there (it failed with TS7016), so a TypeScript import of the
   module now type-checks with no copy step. A library with no export
   writes `export {};` there (it wrote no file). A library build fails
   while an older lsc's `<out>.d.ts` is beside it, and a program build
   while a `<out>.d.mts` is. lsc2 does the same. New:
   `lsc build --target js` writes the same library for any JS host (a
   page, a Web Worker, a Service Worker), and refuses `--main`,
   `--tests`, every command but `build`, Ed25519, and a module that would
   import a `node:` module (docs/j1-js-backend.md, "`--target js` and
   `.d.mts`").
2. What they see. A library build beside an old declarations file:

   ```
   error: out/lib.d.ts is beside this library build: lsc now writes its TypeScript declarations to out/lib.d.mts, the file TypeScript reads for the module; delete out/lib.d.ts, and any step that copies or reads it (docs/upgrading)
   ```

   A build step or script that reads `<out>.d.ts` by name fails on the
   missing file, a `/// <reference path="lib.d.ts" />` fails `tsc`, and
   a `package.json` whose `"types"` names it fails `tsc --strict` (with
   no `strict` or `noImplicitAny`, the import is `any`, with no error). A
   program build (`--main`, or `--tests`) beside a library's
   `<out>.d.mts` fails, since TypeScript would read the library's exports
   for the program:

   ```
   error: out/lib.d.mts is beside this program build: TypeScript would read its declarations for out/lib.mjs, which is now a program with no exports; delete out/lib.d.mts, or build the program to another `-o`
   ```
3. Who it hits. No consumer we scanned on Nov 5 (five downstream projects)
   reads a `.d.ts` that lsc wrote: one project's `.d.ts`
   files are written by hand, and its lsc builds are programs (`--main`),
   which have no declarations. That project's planned TypeScript frontend was to
   copy each `.d.ts` to `.d.mts` after the build; it needs no copy now.
4. What to do. Delete the old `<out>.d.ts` and any step that copies or
   reads it, and point `"types"` at `<out>.d.mts`. Before building a
   program to an `-o` that held a library, delete its `<out>.d.mts`. For
   a library that a page or a worker loads, write `--target js` where
   you wrote `--target node`: the output is the same, and the build now
   refuses what other hosts cannot run.
