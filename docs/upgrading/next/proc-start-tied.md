---
kind: new
fix: none
pr: 9055
---

# `proc.start(..., tied: true)` ends the child when this program ends

1. What is new (`lsc doc processes`, item 1.9): `proc.start(path,
   args: [...], tied: true)` ties the child to this program's life: when
   this program ends, however it ends, a SIGKILL included, the kernel
   sends the child SIGKILL (Linux's `PR_SET_PDEATHSIG`, set in the child
   before it executes). It reaches the child alone, not what the child
   starts. Native Linux only: on macOS the start gives an
   `UnsupportedError` and starts nothing; on `--target node`, `tied:`
   other than the literal `false` is a compile error.
2. What they see. Nothing that compiled changes: `tied:` was an
   unexpected label of `proc.start`.
3. Who it hits. No one.
