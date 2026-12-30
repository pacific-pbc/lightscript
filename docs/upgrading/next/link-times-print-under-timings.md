---
kind: behaviour
fix: none
pr: 38594
---

# `--timings` prints the `parse` phase's sections as `lsc link times:` lines, and `LSC_LINK_TIMES` is gone

1. What changed.
   1. On a build the cache misses, `lsc build --timings` prints the `parse`
      phase's sections just before its `lsc timing: parse` line, up to 14 lines (one
      `link join` line where the link is patched or linked again untimed) as
      `lsc link times: <section> <ms> ms`, then `lsc link times: remainder <ms> ms`
      and `lsc link times: total <ms> ms`.
   2. The `LSC_LINK_TIMES` switch is deleted: it prints nothing more and
      nothing less, and `lsc` takes no notice of it. A build without
      `--timings` prints no `lsc link times:` line.
2. What to do. A reader of `--timings` output should read the rows by prefix
   (`lsc timing: `, `lsc lower times: `, `lsc link times: `) and not expect
   only `lsc timing:` lines. A script that set `LSC_LINK_TIMES=on` to get the
   link rows should pass `--timings` instead.

## Behaviour change

`lsc build --timings` prints the `parse` phase's sections as `lsc link
times:` lines before its `parse` line, and `LSC_LINK_TIMES` is deleted (next
release).

Not loud: ☑️ timing output on stderr, which no compile error can see.
