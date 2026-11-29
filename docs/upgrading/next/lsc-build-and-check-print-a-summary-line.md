---
kind: new
fix: none
pr: 9057
---

# `lsc build` and `lsc check` print a summary line

1. What changed. A build or a check that took 1 s or more, with standard
   error a terminal, ends with one line there that counts what the caches
   gave: `built build/app: checked 144 modules (130 cached), lowered 726
   runs (708 cached) in 10.5 s`, `built build/app from the build cache in
   0.1 s` or `checked 144 modules (130 cached) in 4.6 s`. `lsc build
   --timings` always prints it, after `lsc timing: build`.
   `LSC_BUILD_SUMMARY=on` prints it after every build and check that
   passes, and `off` never. An unset or empty `LSC_BUILD_SUMMARY` uses
   the default behavior; a nonempty value other than `on` or `off` is
   refused before source loading. `lsc run`,
   `lsc test`, `lsc build --page` and `lsc check --each` print none
   (docs/build-speed.md,
   "The summary line").
2. What to do. Nothing, unless a tool reads `lsc build --timings` line by
   line and refuses a line that is not `lsc timing: ...`: skip lines that
   start with `built `, or set `LSC_BUILD_SUMMARY=off`.

## Behaviour change

`lsc build --timings` ends with one more line on standard error, the
summary line, after `lsc timing: build <ms> ms`; and `lsc build` and
`lsc check` print it on a terminal after 1 s. Output to a pipe without
`--timings` or `LSC_BUILD_SUMMARY=on` is unchanged. `LSC_BUILD_SUMMARY=off` keeps the old output.

Not loud: ☑️ the change is one line of standard error at run time, which
no compile error can see; a tool that parses `--timings` sees the new
line at once. The lsc2 speed lead's call (Nov 15), held by
tests/compiler_lsc2_build_cache.rs
(`the_summary_line_says_what_the_caches_gave`).
