---
kind: break
fix: none
pr: 6165
---

# lsc2's own build form refuses `--grant` with `--tests`

From `lsc/lsc2-hup-testmain`, from a review.

1. What changed. `lsc check --tests` and `lsc build --tests` refused
   `--grant`, since a test build's `main` is lsc's own. lsc2's
   own build form, `lsc2 [flags] <dir>... -o <out>`, took one with
   `--tests` and held it against that `main`. That `main` now holds the
   parts its tests name, not their roots
   (docs/upgrading/next/a-test-builds-main-holds-the-capabilities-its-tests-name.md),
   so a grant of `fs` it once took would be wider than its `fs.read`.
   This form now refuses the flag with `--tests`, as the others do.
2. What they see, before anything is built:

   ```
   `--grant` grants a program's `main`: `--tests` checks or builds no `main` of the program's own
   ```

3. Who it hits. A command that gives lsc2's own build form both
   `--tests` and `--grant`. lsc's own commands never do: `lsc
   test` passes no grant, `lsc run` makes no test build, and Bazel's
   `lsc_test` runs `lsc build --tests` with none. No command in this
   repository gives both.
4. What to do. Drop the grants from the test build: its tests hold only
   what their `it` and `describe` blocks name. To grant a program's own
   `main` less, build it without `--tests`. There is no `lsc fix` rule:
   the change is in a command line, not in code.
