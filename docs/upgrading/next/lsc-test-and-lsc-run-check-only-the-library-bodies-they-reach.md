---
kind: behaviour
fix: none
pr: 17208
---

# `lsc test` and `lsc run --dev` check only the library bodies a build reaches

From stage 1 of a change, with the language team's amendment.

1. What changed. The build child of `lsc test` and `lsc run --dev`
   (`--reached-only`) still checks every declaration and signature of
   every module it loads, and every function body of the program's own
   sources: the root module's files (for a folder's tests, the folder's
   files with its test files) and every file named on the command line.
   In an imported library module it now checks only the bodies the build
   reaches (compiler/lsc2/reach_check.lsc), as it already lowered only
   those. A test of the CI tool that imports its core library checks
   about 840 of core's 12,000 function bodies.
2. What they see. The same output from a faster build. One thing is not
   the same: a type error in the body of an imported library function
   the build never reaches is no longer reported by that `lsc test` or
   `lsc run --dev`. Any error the build's reached check meets sends it to
   the full check, so a failing build reports what it reported before.
   A build that reaches a library function whose body the check skipped
   fails with "--reached-only reached `X`, whose body its check
   skipped", naming the function, its caller and `LSC_REACHED_ONLY=off`.
   Warnings found in a skipped body, such as a capability held and never
   used, are not reported by that build either.
   A program whose reached code skips a body a task or an interface
   test sits in lowers as one that starts tasks and tests interface
   values: correct, and maybe a little slower.
3. Who it hits. A test or `lsc run --dev` script that failed only on a
   type error in an imported module's function it never calls. `lsc
   check` and `lsc build` of a program that imports the module still
   check every body and report it.
4. What to do. Nothing. `LSC_REACHED_ONLY=off` makes `lsc test` and `lsc
   run --dev` check and lower every function again, for one run.
   `LSC_REACHED_ONLY=verify` checks both ways, fails on a difference in
   what the reached functions' checks found, and reports the rest on
   standard error.

## Behaviour change

`lsc test` and `lsc run --dev` no longer report a type error in the body
of an imported library function their build never reaches (next
release). Before, they checked every body. `LSC_REACHED_ONLY=off`
restores that for a run, and `lsc check` and a plain `lsc build` still
report it.

Not loud: ☑️ the change makes builds pass that failed, so there is no
failing build for a compile error to stand in; the design
keeps the full check in `lsc check` and
`lsc build` and gives the reached check a kill switch.
