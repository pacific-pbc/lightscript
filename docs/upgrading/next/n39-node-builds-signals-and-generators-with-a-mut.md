---
n: 39
kind: new
fix: none
pr: lsc/lane1-node-blockers
---

# node builds `signals` and generators with a `mut` parameter

1. What changed. `lsc build --target node` and `lsc run --target node`
   build a program that uses `signals.next()`,
   `signals.next(timeout_ms: t)` or `signals.stop()`, and one with a
   generator that takes a `mut` parameter. Both were a "not yet on the
   node target" error. They behave as on native (docs/m13-signals.md).
2. What they see. The program builds. `lsc caps --target node` prints
   `signals: runs on node`, where it printed
   `signals: not yet on node (a later J2 slice)`.
3. Who it hits. Nobody who builds today: no program changes meaning. A
   script that parses `lsc caps` output sees the new line.
4. What to do. Nothing.
