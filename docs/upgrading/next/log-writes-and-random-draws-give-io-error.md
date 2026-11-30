---
kind: break
fix: lsc migrate
pr: 1346
---

# Log writes and random draws wait and give `IoError` (L3.2)

1. What changed. `log.out(x)`, `log.err(x)`, `log.outBytes(b)`,
   `log.errBytes(b)` and `log.debug(x)` give `null | IoError`: the
   write's real failure, such as a broken pipe (EPIPE) or a full disk
   (ENOSPC), where the line was lost before. `random.int`,
   `random.bytes`, `random.token` and `random.hex` give `T | IoError`
   (`random.int(1, 6)` is `int in 1..6 | IoError`), where a failed
   source stopped the program with "lsc: the random source failed"; so
   do `uuid.v4()`, `uuid.v7()`, `ed25519.generate()` and
   `crypto.p256GeneratePrivateKey()`, which draw.
   Each is I/O, so each takes the wait mark like every other I/O call:
   `_ <= log.out(x)` drops the write's error on purpose, `await
   log.out(x)!` passes it up, and `x <= random.int(1, 6)!` passes a
   failed draw up. The exit status of a failed write of standard output
   or standard error is as before (141 for a broken pipe, else 1). Clock
   reads, `clock.sleepMs` and `env` are unchanged: `lsc doc
   capabilities` says why each has no error member. lsc, lsc2 and node
   agree. A function that writes to the log or draws now waits too, so
   S9 makes a plain call of it an error: `await note(x)`. That
   includes `lsc/log`'s `debug`, `info`, `warn` and `error`:
   `await l.info("listening")`.
2. What they see:

   ```
   main.lsc:3:3: error: `log.out` waits for I/O; write `log(...)`, a plain log line
     help: write `log(n)`, a plain log line that never waits, or `await log.out(n)!` to pass a failed write up
   main.lsc:7:7: error: `random.int` waits for I/O; write `x <= random.int(...)`
     help: the function returns `IoError`, so `!` passes a failed draw up, as in `x <= random.int(1, 6)!` or `random.bytes(n).await!`
   ```

3. Who it hits. Nearly every program: a static count over each
   project's snapshot (each log statement and each draw, with the return
   type of the function around it) finds 9,312 log statements and 71
   draws. With `--bubble-errors`, 772 of the log statements are in a
   function that returns `IoError` and take `!`; the other 8,540 take
   `_ <=` either way. 29 draws are in a function that returns `IoError`
   and take `!`; 42 are left to rewrite by hand.

   | Project | Log statements | `!` with --bubble-errors | Draws | Draws by hand |
   | --- | ---: | ---: | ---: | ---: |
   | project F | 4,602 | 26 | 4 | 3 |
   | project P | 2,270 | 1 | 8 | 8 |
   | project E | 813 | 321 | 1 | 0 |
   | project Q | 663 | 291 | 51 | 24 |
   | fixfwd | 400 | 0 | 2 | 2 |
   | project C | 244 | 84 | 2 | 2 |
   | project N | 118 | 26 | 0 | 0 |
   | project T | 60 | 18 | 0 | 0 |
   | project Z | 58 | 0 | 1 | 1 |
   | vend | 56 | 5 | 1 | 1 |
   | project S, project R | 28 | 0 | 1 | 1 |

   In this repo, about 3,700 log lines in lib/, tests/, examples/,
   bench/, tools/, compiler/ and the Rust tests' programs took `_ <=`,
   and about 60 draws took their wait by hand.
4. What to do. Run `lsc migrate` (migration `log-random-waits`, with
   must-handle's `must-handle-drops`, then S9's `missing-wait` for the
   calls of functions that now wait). A log statement becomes
   `_ <= log.out(x)`, which does what the line did; with
   `--bubble-errors`, `<= log.out(x)!` where the function returns
   `IoError`. A log statement that is its function's value, the last
   line of a function with a return type or of a branch of the `if` or
   `match` there, gave `null`: it becomes
   `if log.out(x).await is IoError: null else: null`, which still gives
   `null`; with `--bubble-errors`, `<= log.out(x)` where the
   return type names `IoError`. A draw in a function that returns `IoError` becomes
   `x <= random.int(1, 6)!`, or `random.bytes(n).await!` inside an
   expression: a failed draw then returns its error where it stopped the
   program before. Any other draw keeps its error, whose help names the
   two fixes: give the function `| IoError` and `!`, or wait and handle
   the `IoError`, as in `key <= random.bytes(32)` then
   `if key is IoError: ...`. LightScript has no spelling that stops the
   program on an error, so no rewrite keeps the old stop exactly.
   A tool written in LightScript that this repo runs, such as
   the repository's PR tool, needs an lsc with this change: until a release ships
   it, run the tool from a checkout of main.
