---
kind: new
fix: none
pr: 7431
---

# `proc.start(..., stdin: other.stdout)` pipes one child into another

1. What is new (`lsc doc processes`, item 1.8): `stdin:`
   takes a path, as before, or a `Stream`, such as another child's
   `p.stdout`. The Stream becomes the child's standard input itself, so
   `b <= proc.start("/usr/bin/wc", args: ["-l"], stdin: a.stdout)` joins
   the two children by one pipe, as a shell's `a | b` does, with no copy
   through this program. A Stream needs only `proc`. From the moment the
   start takes it, a read, write or `peer()` of this program's `a.stdout`
   gives `ClosedError("the stream was given to a child process")`
   (the wording that gives `stdout:` and `stderr:` Streams too), as
   does a read that was waiting when the start took it; a stream closed
   or given already fails the start with a `ClosedError`, and a start
   that fails before its child runs gives the stream back. This program's
   own standard streams (`stdio.input` and the others) are shared with
   the child, not given. A `String | Stream` is a compile error:
   narrow it first. Native Linux and macOS; node still refuses `stdin:`.
2. What they see. Before this change, a Stream at `stdin:` was a type error.
   The subsequent changes to existing calls are described in
   docs/upgrading/next/proc-start-standard-stream-shared.md.
3. Who it hits. See the behaviour entry for the standard-stream change
   for effects on existing stdin-stream callers.
