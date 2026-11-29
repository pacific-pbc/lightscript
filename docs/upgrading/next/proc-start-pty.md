---
kind: break
fix: lsc fix
pr: 10574
---

# `proc.start(..., pty: proc.Pty(rows: r, cols: c))` runs the child on a terminal of its own

1. What is new (docs/reference.md, "Processes", item 1.11; a design
   decision): `proc.start(path, args: [...], pty:
   proc.Pty(rows: 24, cols: 80))` starts the child on a new
   pseudo-terminal, in a session it leads, with that terminal as its
   standard input, output and error and as its controlling terminal.
   `p.pty` is the terminal's master, a `Stream`: it reads what the
   child writes, then the end. With the default terminal settings,
   writing `0x03` generates SIGINT for the terminal's foreground process
   group; the child can change those settings, and in raw mode the byte
   can arrive as input without generating a signal. `now p.resizePty(rows: r, cols: c)!`
   resizes it (SIGWINCH). `pty:` can't go with `terminal:`, a redirect,
   `append:`, `session:`, `group:` or `detach:`. This change adds no
   pty grant to the OS sandbox: on Linux, where this program itself runs
   under the sandbox and its Landlock rules refuse the new terminal, the
   start gives a `SandboxError` and starts nothing; grants of the whole
   filesystem allow it. A `pty:` child's own `confine:` never refuses its
   terminal, which this program opens before the child exists. Closing
   `p.pty`, `now p.close()`, or releasing the `Process` and every
   `p.pty` Stream taken from it hangs up the terminal: the child's session gets SIGHUP. On
   `--target node`, `pty:` other than a written `null`, `p.pty` and
   `p.resizePty` are compile errors that name them: node has no
   pseudo-terminal without a native module.
2. Who it hits. A program with its own function `resizePty` that takes
   a `Process`, in scope (its own or imported), called as
   `p.resizePty(...)`: `resizePty` is now a built-in method, which wins,
   so that call is now a compile error naming both (docs/reference.md,
   "Methods and your own functions"). Write the plain call
   `resizePty(p, ...)` to keep calling yours: `lsc fix` writes it so
   (rule `own-resize-pty`), and the error says so. Every such call
   written until now reached yours, since no earlier lsc had the
   method. The repository and a large downstream project have no such
   function. Every other program is unchanged: `pty:` was an unexpected
   label of `proc.start`, and `pty` and `resizePty` were unknown on a
   `Process`.
