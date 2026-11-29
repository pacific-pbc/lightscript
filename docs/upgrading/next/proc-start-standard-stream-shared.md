---
kind: behaviour
fix: none
pr: 7741
---

# `proc.start(..., stdin: stdio.input)` shares this program's standard input with the child, and a given-away stream's error is reworded

1. What changed. The change that let `stdin:` take a Stream refused this
   program's own standard streams there: `stdin: stdio.input` (or
   `stdio.output`, `stdio.error`) gave an `UnsupportedError`, started
   nothing and left this program's stream open. Now `stdio.input`, `stdio.output` and `stdio.error`, at
   `stdin:`, `stdout:` or `stderr:`, are shared with the child: it gets
   this program's descriptor, and this program keeps its own (`lsc doc
   processes`, item 1.8). The error of a read, write or `peer()` of a
   stream given to a child was `ClosedError("the stream was given to a
   child as its standard input")`; it is now `ClosedError("the stream
   was given to a child process")`, since `stdout:` and `stderr:` give
   streams too.
2. What they see. A call that compiled and got `UnsupportedError` now
   starts the child, whose standard input is the standard stream passed
   (this program's standard input for `stdin: stdio.input`): a caller
   that handled the `UnsupportedError`, for instance by copying its input
   to the child itself, now has its child run instead. A program that
   compares the given-away error's message text sees the new wording.
3. Who it hits. Programs passing one of their own standard streams at
   `stdin:`, or inspecting the given-away error message. That change landed
   on Nov 15 and is included in release lsc-58463be5, so programs
   built with that release can observe these changes on upgrade; none
   is known in this repo or its consumers.
4. What to do. Nothing, unless the program relied on the refusal: then
   copy the input to the child through a pipe (`stdin:` left out) as
   before that change.

## Behaviour change

`proc.start(..., stdin: stdio.input)`, or with `stdio.output` or
`stdio.error` at `stdin:`, starts the child, sharing that standard
stream with it, where it gave an `UnsupportedError`
and started nothing (next release; point 2 above); and a stream given
to a child gives `ClosedError("the stream was given to a child
process")`, where it said "given to a child as its standard input".

Not loud: ☑️ both calls compile unchanged with the same types, so no
compile error can see them; the process-library team asked for the standard streams
to be shared rather than refused (Nov 15).
