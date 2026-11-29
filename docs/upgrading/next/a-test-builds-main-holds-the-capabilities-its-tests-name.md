---
kind: new
fix: none
pr: 6165
---

# A test build's `main` holds the capabilities its tests name, not their roots

From `lsc/lsc2-hup-testmain`.

1. What changed. The `main` that `lsc test` writes held each capability's
   root: a test of `fs.read` gave it `fs`. It now holds `args` and `log`,
   which it uses itself, and each capability a test names, as the test
   names it: `fs.read` for a test of `fs.read`. Where one test names `fs`
   and another `fs.read`, it holds `fs`, which covers both. So a package
   that declares `fs.read` and `fs.write` and not `fs`, as compiler/lsc2
   does, can test with them (principle 10, least authority).
2. What they see. A test build of such a package, which `lsc test`,
   `lsc check --tests` and `lsc build --tests` refused, builds:

   ```
   app/app.test.lsc:1073741914:1: error: `me/app` uses `fs` in `main`, which its package.lsc does not declare: add `fs` to capabilities in app/package.lsc
   ```

   That error came from the `main` lsc wrote, at a line below every file
   of the program (2^30 and on); it no longer comes.
3. What to do. Nothing. A test that names `fs` whole, in a package that
   declares only its parts, is still refused, at its `it`: name only the
   parts the test uses, or add `fs` to the package's capabilities, as the
   error says.

## Behaviour change

A test build's `main` holds less: `fs.read` where it held `fs` for a test
of `fs.read`, and a package that declares only the parts its tests name
builds its tests where it was refused. Not loud: ☑️ no test can tell.
Each test holds only what its `it` and its `describe` blocks name, as
before. On native, nothing reads `main`'s list once it is checked: no
form of a test build takes `--grant` now, and `lsc test` runs
it under no OS sandbox. On node, the program's own checks of `fs.read`
and `fs.write` (js.lsc, `$grantRoots`) now follow `main`'s parts; they
allow each operation the checker allows a part, so a node test that
passed still passes, as tests/compiler_lsc2_test_tool.rs runs one. The
one command that stops working is lsc2's own build form given both
`--tests` and `--grant`, which now refuses the grant loudly
(docs/upgrading/next/lsc2s-build-form-refuses-a-grant-with-tests.md)
(the maintainers' call, Nov 12).
