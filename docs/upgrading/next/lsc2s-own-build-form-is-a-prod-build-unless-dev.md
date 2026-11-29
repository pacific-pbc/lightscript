---
kind: break
fix: lsc fix
pr: 10483
---

# lsc2's own build form is a prod build unless `--dev`, as `lsc build` is

From review follow-ups 1 and 2 of the lsc2 build form change.

1. What changed. lsc2's own native build form, `lsc [flags] <file.lsc>
   -o <out>` (and `lsc2 [flags] <file.lsc> -o <out>`), is now a prod
   build unless it is given `--dev` or `--tests`, as `lsc build` is; its
   `--target node`, JS and DOM routes are unchanged. Before, it was
   always a dev build, so `--dev` there changed nothing but letting
   `--test-clock-hook` and `--test-resolver` through. A prod build
   refuses `print`. And for `--target arm64-macos`, the
   one native target lsc2 does not always schedule, a prod build never
   falls back to N5's path where lsc2's checker stands aside, since that
   path's checker does not know prod (compiler/lsc2/compile.lsc,
   `compile`): it fails at the form the checker stands aside at, as
   `lsc build` does.
   (Where the checker types a program in full and only the typed path's
   lowering fails, N5's path may still go on, prod or dev, as before:
   the checker has already refused `print` there.)
2. What they see. A program built in that form that calls `print` now
   fails to build with "`print` is for dev builds: a prod build writes
   standard output with `log.out` (`lsc fix --prod` rewrites a `print`
   of a number, a bool or a string), or build with `--dev`". An
   arm64-macos build that only N5's path could make after the checker
   stood aside now fails at the form the checker stands aside at, the
   one `lsc build` names: the own form says `lsc2 stands aside: <what>`,
   and `lsc build` says `lsc does not support <what> yet`. Every
   other program builds as before, to the same bytes; that includes
   stage 2 of lsc2 itself and the release tool's stage builds
   (`stageWords`), which do not print.
3. What to do. Add `--dev` before the first source, as in `lsc --dev
   main.lsc -o main`, for today's build; or write `log.out` in place of
   `print` (`lsc fix --prod` rewrites a `print` of a number, a bool or a
   string). `lsc run` and `lsc test` need nothing: they pass their own
   dev or prod choice on to their native build (`--dev`, `--tests` or
   neither), and a prod `lsc run` already refused `print` at its check.
