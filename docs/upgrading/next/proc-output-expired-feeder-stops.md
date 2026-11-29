---
kind: behaviour
fix: none
pr: 10053
---

# `proc.output` with `input:` stops its child when the input's deadline has passed before the write starts

1. What changed. A `proc.output(..., input: bytes, timeout_ms: n)` call
   whose input writer first runs after the call's deadline now stops
   the child, as the call's other
   timeouts do: SIGKILL, or SIGTERM first with `stop_grace_ms:`. Before,
   the writer closed the child's standard input and returned a
   `TimedOutError` without stopping it; once both output pipes reached
   their end, the call then waited for the child with no deadline, so a
   child that closed its output and ran on held the call forever.
2. What they see. Such a call returns its `TimedOutError` once the
   child has ended, instead of potentially waiting
   indefinitely. Calls without `input:`, with empty input, or whose
   write starts before the deadline are unchanged.
3. What to do. Nothing: a call that relied on the child outliving its
   own timeout had no bound on its return.

## Behaviour change

`proc.output` with nonempty `input:` stops its child when the input
writer starts after the call's deadline (next release). Before, the
writer gave up without stopping the child, and a child that had closed
its output and ran on left the call waiting indefinitely; now the call
stops it (SIGKILL, or SIGTERM then SIGKILL with `stop_grace_ms:`) and
returns its `TimedOutError`.

Not loud: ☑️ whether the writer starts after its deadline depends on
scheduling at run time, which no compile error can see, and the old
outcome was a hang, not a result a program could use (a review's
item 4, Nov 16).
