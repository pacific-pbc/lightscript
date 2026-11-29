---
kind: behaviour
fix: none
pr: 18838
---

# `--timings` and the timings log name a `prepare` phase between `typecheck` and `instantiate`

1. What changed.
   1. `lsc build --timings` (and lsc2's own form with `--timings`) prints
      `lsc timing: prepare <ms> ms` after `typecheck`. It holds the
      whole-program passes over the checked program before `instantiate`:
      the build's refusals, the typed path's program, generators fused,
      loops unswitched and the check's warnings.
   2. In a module build those passes were part of `typecheck`, about a
      quarter of it on tool test builds. In a one-file build they were
      part of `instantiate`. So `typecheck`, and a one-file build's
      `instantiate`, are smaller by what `prepare` now shows.
   3. The timings log's `phases` (docs/timings-log.md) gains `prepare` the
      same way.
2. What to do. A reader that sums phases by name needs nothing. A reader
   that expects a fixed list of `--timings` lines, or compares
   `typecheck` across this release, should add `prepare`, or add it to
   `typecheck` for the old figure.

## Behaviour change

`--timings` and the timings log name a `prepare` phase after
`typecheck`, which held it in a module build (a one-file build's
`instantiate` held it), so `typecheck` reads smaller by that much (next
release).

Not loud: ☑️ timing output on stderr and in the log, which no compile
error can see.
