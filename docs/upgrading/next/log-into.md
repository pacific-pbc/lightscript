---
kind: new
fix: none
pr: 29072
---

# `log.into(out, err)` sends a callee's log lines to two channels

1. What is new (`lsc doc capabilities`):
   in a call's capability list, `f[log.into(out, err)](x)`, with `out`
   and `err` each a `Channel<str>`, passes `f` a `log` whose
   `log.out` and `log.outBytes` send each line (without its line feed) to
   `out`, and whose `log.err`, `log.errBytes` and `log.debug` send to
   `err`, never waiting; what `f` passes `log` to, its tasks included,
   writes there too. A full or closed channel, bytes that are not UTF-8
   and a secret's write give the write's `IoError` and send nothing.
   lsc/testing's `logCapture()` gives the two channels and reads them
   back, so a test can check a log line. Native and node:
   on node, a program with a `log.into` passes `log` as a value, and one
   without compiles to the same JS as before.
2. What they see. Nothing that compiled changes: `log.into(...)` in a
   capability list was "unknown capability `log.into`". A program with
   no `log.into` compiles as before.
3. Who it hits. No one.
