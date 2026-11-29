---
kind: new
fix: none
pr: 7390
---

# `proc.start(..., nice: n)` and `proc.output(..., nice: n)` start the child at a nice value

1. What is new (`lsc doc processes`, items 1.7 and 3.6):
   `proc.start(path, args: [...], nice: 10)` starts the child with nice
   value 10, set in the child before it executes, so it runs at that
   priority from its first instruction; `proc.output` takes the same
   label. `nice:` takes an `int | null`, and `null`, its default, keeps
   this program's value. The value is absolute, as launchd's `Nice` and
   systemd's `Nice=` are, not an increment as `nice -n` is. A value
   below this program's needs privilege: without it the start gives a
   `PermissionError` that names `nice:`, and nothing runs. A value
   outside -20..19 gives an `InvalidError`. Native Linux and macOS; on
   `--target node`, `nice:` other than the literal `null` is a compile
   error.
2. What they see. Nothing that compiled changes: `nice:` was an
   unexpected label of both calls.
3. Who it hits. No one.
