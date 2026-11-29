---
kind: new
fix: none
pr: 7394
---

# `fs.removeOnExit` and `p.stopOnExit()` build for macOS

1. What changed. A native build for arm64 macOS of a program that
   registers a cleanup, `fs.removeOnExit(path)` or `p.stopOnExit()`, was
   the error "`fs.removeOnExit` and `p.stopOnExit()` run on Linux and node
   only so far"; it builds now, and its cleanups run on the same exit
   paths as on Linux (docs/reference.md, "Cleanups"), with one
   difference: the failure line of an abort's or a signal's run. On
   macOS a pipe, a FIFO, a socket or a terminal takes it only when stderr
   is already nonblocking, and loses it otherwise (item 5 there). A
   signal that comes during start-up runs the cleanups and ends the
   program, as on Linux (item 7).
2. What they see. The error is gone. `lsc fix --fmt` formats a program
   that registers a cleanup, which it had set aside as one a macOS build
   refused.
3. What to do. Nothing: a program that built before builds the same.

## Behaviour change

A native macOS build of a program that registers a cleanup builds where
it was refused, and `lsc fix --fmt` formats such a program where it set
it aside. Not loud: ☑️ no program that built before builds differently
or stops building; only programs that were refused change.
