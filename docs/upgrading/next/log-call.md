---
kind: new
fix: none
pr: 36267
---

# `log(x)` writes an info line: the same as `log.info(x)`

1. What changed. `log(x)` is `log.info(x)`: a line on standard output,
   a statement with no value and no wait, whose failed write makes the
   exit status nonzero. Where the program's own `log` is in scope (a
   top-level function, a local, a parameter, an import or a service),
   `log(x)` calls that, as before, and `log.info(x)` names the
   capability. A bare call that a top-level function of the program's
   own named `log` refuses gets the help line "`log` here is this
   module's function; for an info line write `log.info(x)`".
2. What they see. Nothing, for code that compiled before. New code may
   write:

   ```
   fn main[log]():
     log("hello")
   ```

3. Who it hits. No one: a bare `log(x)` with no `log` of the program's
   own in scope was "unknown function `log`" before.
4. What to do. Nothing.
