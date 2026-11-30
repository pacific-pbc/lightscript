---
kind: new
fix: none
pr: 36147
---

# Log levels as plain statements: `log.info(x)`, `log.warn(x)`, `log.error(x)`

1. What changed. `log.info(x)` (to standard output, the line `log.out`
   writes), `log.warn(x)` and `log.error(x)` (to standard error, the line
   `log.err` writes) are new. Each is a statement like `print(x)`: no
   value, no wait, so a function whose only waits are its level calls
   does not wait, and a failed write makes the exit status nonzero, 141
   for a broken pipe, else 1, as every failed write of standard output or
   standard error already does. `log.debug(x)` written plain is such a
   statement too; written with its wait it keeps `null | IoError`. The
   old names, `log.out`, `log.err`, `log.outBytes` and `log.errBytes`,
   are unchanged for now; a later change moves them to the levels.
2. What they see. Nothing, for code that compiled before. New code may
   write:

   ```
   fn note[log](n: int):
     log.info(n)

   fn main[log]():
     note(2)
   ```

3. Who it hits. No one: only the new calls, and a plain `log.debug(x)`,
   which was a compile error before, now compile; a plain
   `log.debug(x)!` keeps its error and `lsc fix`'s `await`.
4. What to do. Nothing yet. Code that must react to a failed write uses
   `stdio.output.write(b)` or `stdio.error.write(b)`, which give the
   write's `IoError`.
