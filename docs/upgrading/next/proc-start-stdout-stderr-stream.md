---
kind: new
fix: none
pr: 7741
---

# `proc.start(..., stdout: s, stderr: s)` takes a Stream, and this program's own standard streams are shared with a child

1. What is new (`lsc doc processes`, item 1.8): `stdout:` and `stderr:`
   take a path, as before, or a `Stream`, as `stdin:` does: another
   child's `p.stdin` is given to the child, and one Stream may be both
   (a shell's `2>&1`). `stdio.input`, `stdio.output` and `stdio.error`
   at `stdin:`, `stdout:` or `stderr:` are shared rather than given: the
   child gets this program's descriptor, as `terminal: true` gives all
   three, without `terminal:`'s ignored SIGINT and SIGQUIT, and this
   program keeps its own. A Stream needs only `proc`. A stream given
   away gives `ClosedError("the stream was given to a child process")`.
2. What they see. Stream arguments at `stdout:` and `stderr:` were
   previously type errors. Existing standard-stream arguments at
   `stdin:` now share the stream and can start the child instead of
   returning `UnsupportedError`. The given-away error message also
   changes (docs/upgrading/next/proc-start-standard-stream-shared.md).
3. Who it hits. Programs passing standard streams at `stdin:`, or
   inspecting the given-away error message.
