---
kind: break
fix: lsc fix
pr: 36525
---

# `log.out`, `log.err` and their byte and secret writes are gone, and a log line takes no wait

1. What changed. A log line is a statement that never fails or waits
   (docs/upgrading/next/log-writes-plain.md and docs/upgrading/next/log-call.md): `log(x)`
   (the same as `log.info(x)`) on standard output, `log.warn(x)` and
   `log.error(x)` on standard error, and `log.debug(x)`. Now the old
   writes are compile errors, so each log line in a program has one
   spelling:
   1. `log.out(x)` is `log(x)`, or `log.info(x)` in a module with its own
      top-level `log`, where `log(x)` calls that function. `log.err(x)` is
      `log.error(x)`. Each writes the same line as before.
   2. `log.outBytes(b)` and `log.errBytes(b)` are the Stream writes
      `stdio.output.write(b)` and `stdio.error.write(b)`, which give a
      failed write's `IoError`, as the old calls did.
   3. `log.outSecret(s)` is gone. Write the secret's bytes on purpose with
      `stdio.output.writeSecret(...)`, which takes a `Secret<Bytes>`:
      `_ <= stdio.output.writeSecret(Secret((s.reveal() + "\n").bytes()))`
      writes the line `log.outSecret(s)` wrote. `lsc fix`'s
      `reveal-out-secret` rule, which wrote `log.outSecret(x)`, is retired.
   4. A wait on a log line (`<=`, `await`, `.await`) is "nothing to wait
      for", and a `!` on one is "nothing to bubble", with help that says a
      log line has nothing to pass up. `log` no longer makes a
      function wait, for a function or for an interface's `[log]` method,
      so `await f()` on a function that only logs is "nothing to wait for"
      too.
   5. `lsc fix --log-lines`, the opt-in rewrite of step A
      (docs/upgrading/next/lsc-fix-log-lines-writes-plain-log-calls.md),
      is removed: plain `lsc fix`, and a failed build's own fix, make the
      same repairs from the errors.
   6. `lsc fix --prod` writes a named-root `print(x)` as `log(x)`
      (`log.info(x)` with a `log` of your own), not `_ <= log.out(x)`.
   7. lsc's install smoke check builds `log.error("ok")`, so it needs a
      downloaded lsc of lsc-9b7287fa or later; an install of an older lsc
      fails that check.
2. What they see. One error for each old write or waited line, with the
   edit in its help:

   ```
   main.lsc:2:3: error: `log.out` is gone: write `log(...)`, a log line, which never fails or waits
     help: `lsc fix <file>` makes this edit
   main.lsc:3:8: error: nothing to wait for: `log.error` writes its line without waiting
     help: write `log.error(...)` alone, with no `_ <=`, `await` or `.await`: a log line gives no value, and a failed one makes the exit status nonzero
     help: `lsc fix <file>` makes this edit
   ```

   A byte write's error names the Stream write; `log.outSecret`'s names
   `stdio.output.writeSecret`. A `!` on a log line, a bound result
   (`w <= log.out(x)`) or a used one gets an error with no automatic edit.
3. Who it hits. Every program that wrote `_ <= log.out(x)`, which was the
   common spelling. The infallible-log-writes design's sweeps ran
   `lsc fix --log-lines` across our eight repositories before this landed,
   and it landed once lsc built each one's main with 0 errors.
4. What to do. Run `lsc fix` on your sources. It writes each line that
   drops its result as the plain call: `_ <= log.out(x)`, a statement
   `await log.out(x)` and `log.out(x).await` become `log(x)`; the same
   forms of `log.err(x)` become `log.error(x)`, and of `log.info`,
   `log.warn`, `log.error` and `log.debug` the plain call; a byte write
   becomes `_ <= stdio.output.write(b)` or `_ <= stdio.error.write(b)`,
   and the capability repair then lists `stdio` where it is needed; and a
   wait on a function that only logs is dropped. It never rewrites a `!`,
   a bound or used result or `log.outSecret`: write those by hand, as
   their errors say (a `!` usually goes; a result you act on is a Stream
   write's).
