---
kind: behaviour
fix: none
pr: 7741
---

# `stdio.input`, `stdio.output` and `stdio.error` turn their descriptor nonblocking at their first read or write, not when named

1. What changed. A native program set `O_NONBLOCK` on its standard
   descriptor's open file description as soon as it named
   `stdio.input`, `stdio.output` or `stdio.error`. It now does so at the
   Stream's first read or write, so a child that is only given the
   stream (`proc.start(..., stdout: stdio.output)`) gets it in the mode
   this program started with. The mode belongs to the open file, which
   descriptors 0 to 2 often share (one terminal, or `2>&1`), so a first
   write to `stdio.error` makes a shared `stdio.output` nonblocking too.
2. What they see. Nothing in the program itself: each read and write
   works as before. Another process that shares the open file
   description (a `terminal:` child, or the shell that started the
   program) sees it nonblocking later, or never when the program only
   names the stream.
3. Who it hits. No one known: a program that relied on its parent's
   descriptor turning nonblocking when it named a stream.
4. What to do. Nothing.

## Behaviour change

A standard stream's descriptor turns nonblocking at its first read or
write, not when `stdio.output` (or `input`, `error`) is named, so naming
a stream changes no mode: a child given the stream only gets the mode its
open file has, blocking unless a read or write of another standard
stream sharing that file (one terminal, `2>&1`), or whoever started the
program, made it nonblocking.

Not loud: ☑️ the mode is a property of a descriptor shared with other
processes, which no compile error can see, and the program's own reads
and writes behave the same either way (qs-procprims, Nov 14).
