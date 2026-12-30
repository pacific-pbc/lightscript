---
kind: behaviour
fix: none
pr: 38552
---

# `--timings` prints the `lower` phase's sections as `lsc lower times:` lines, and `LSC_LINK_TIMES=on` no longer does

1. What changed.
   1. On a build the cache misses, `lsc build --timings` prints the `lower`
      phase's sections just before its `lsc timing: lower` line, about two
      dozen lines as `lsc lower times: <section> <ms> ms`, then
      `lsc lower times: remainder <ms> ms` and `lsc lower times: total <ms> ms`.
   2. `LSC_LINK_TIMES=on` no longer prints those lines (a short-lived form
      of them printed under it); the switch is gone altogether (see
      docs/upgrading/next/link-times-print-under-timings.md). A build without `--timings` prints
      no `lsc lower times:` line.
2. What to do. A reader of `--timings` output that expects only
   `lsc timing:` lines should skip lines that start `lsc lower times: `. A
   script that set `LSC_LINK_TIMES=on` to get the lower rows should pass
   `--timings` instead.

## Behaviour change

`lsc build --timings` prints the `lower` phase's sections as `lsc lower
times:` lines before its `lower` line, and `LSC_LINK_TIMES=on` no longer
prints them (next release).

Not loud: ☑️ timing output on stderr, which no compile error can see.
