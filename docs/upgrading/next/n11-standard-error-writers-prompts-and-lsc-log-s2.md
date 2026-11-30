---
n: 11
kind: new
fix: none
pr: lsc/stdlib-stdio-log
---

# Standard error, Writers, prompts and `lsc/log` (S2-06)

1. What changed. `stdio.error` is fd 2's Stream, as `stdio.output` is
   fd 1's. A Stream gains the method `writer`, which makes a buffered
   `Writer` with `write`, `writeText`, `writeLine` and `flush`; the
   program's root writes what each Writer holds after `main` returns,
   and after a `main` that stopped (N3, point 3). `stdio.prompt(question)`
   reads a line. lib/ gains `lsc/log`, a leveled logger (`lsc doc
   streams`, `lsc doc logging`).
2. What they see. Beside a function of yours named `writer` that takes a
   Stream, `s.writer()` is an error, and lsc-89a37e35's `lsc migrate`
   writes `writer(s)` (N4); one that takes anything else, as project Z's
   `fn writer(b: Bytes)`, leaves `s.writer()` the method. `import
   lsc/log` is an error, since `log` is the capability's name:
   `import lsc/log as logger`. `stdio.error`, which was an error, now
   compiles. `Writer` is a built-in name: a program's own `Writer` type
   is renamed `MyWriter`, and lsc/json's `Writer()` is now `jsonWriter()`
   (docs/upgrading/next/builtin-names-reserved.md, point 5). The `fn prompt`s of two downstream apps keep their
   meaning.
3. Who it hits. No consumer, as far as a search of the nine projects'
   sources on Nov 4 found: none calls a `writer` function with method
   syntax on a Stream.
4. What to do. Nothing. A program that wrote standard error through
   `log.err` and wants a Stream can use `stdio.error`.
5. A Writer's call or a prompt that a stop ends (`h.cancel()`,
   `within`, a failing sibling, N1 to N3) gives the Writer, or the
   prompts' turn, back before its task stops, so the next call and the
   write at exit go on (docs/reference.md, "Writers", item 9, and
   "Prompts", item 7). A write of the Stream that the stop ends keeps the
   bytes it did not write, for the next call, a flush or the write at
   exit, and the Writer goes on (N2, point 5); a prompt keeps the part of
   the line it read for the next prompt. (Fixed after the review of
   bbae4abd: a stopped call left
   the Writer or the turn taken, and a program whose `!` task wrote
   through a Writer of a slow pipe while a sibling failed ended
   `deadlock: every task is waiting`, exit 137, instead of returning the
   sibling's error.)
