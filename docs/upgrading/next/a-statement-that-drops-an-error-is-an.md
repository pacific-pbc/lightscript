---
kind: break
fix: lsc migrate
pr: 1091
---

# A statement that drops an error is an error (must-handle, L3.1)

1. What changed. A statement that drops a value whose type has an error
   member no longer compiles. That is a call `f()` or `m.f()` whose
   result is not used, a wait `await f()`, `<= f()`, `await h` or
   `f().await`, the last line of a loop's body, of a task block or
   of a branch of an `if` whose value is dropped, and the last line of a
   function that returns nothing or is a generator. Any `error struct`
   counts: `IoError`, `ChannelClosed`, `CancelledError`, `TimedOutError`, your own,
   and one kept as data, as `now m.remove(k)` on a `Map<int, Bad>`.
   `_ = f()` and `_ <= f()` are new: they drop the value on purpose and
   bind no name, as many times as a block needs. As a name did, `_`
   holds its value to the end of the block, so a program that already
   wrote `_ = ...` runs as before. The rule is in lsc and lsc2.
2. What they see:

   ```
   main.lsc:4:3: error: the error of `await fs.writeText(...)` is dropped: pass it up with `await fs.writeText(...)!`, handle it, or drop it on purpose with `_ <= fs.writeText(...)`
   ```

3. Who it hits. Each project's snapshot, by this rewrite in check mode
   on each package and each file with a `fn main`, counting each line
   once. The rewrite sets aside a function with another error, such as
   an old spelling the project has not migrated, so these are lower
   bounds. Nearly all are waits on I/O, `fs.writeText`,
   `fs.makeDir` and `stdio.output.write` most of all.

   | Project | Targets | Lines | Files | Waits |
   | --- | ---: | ---: | ---: | ---: |
   | project F | 456 | 1,057 | 118 | 1,055 |
   | project E | 141 | 54 | 13 | 52 |
   | project Q | 236 | 38 | 18 | 38 |
   | project P | 158 | 14 | 5 | 14 |
   | project N | 39 | 10 | 6 | 9 |
   | project C | 33 | 2 | 1 | 0 |
   | project Z, project S, project T | 32 | 0 | 0 | 0 |

   In this repo, 611 lines in 154 files took `_ =` or `_ <=`, and so
   did 191 lines of programs inside 42 Rust test files. The vendored
   `lib/jsonpath` in project E is two of its lines: copy it again
   from the release rather than fixing the copy.
4. What to do. Run `lsc migrate` (migration `must-handle-drops`). It
   writes `_ = f()`, or `_ <= f()` for a wait, at each statement, and
   prints each edit as before (`-`) and after (`+`). That keeps what the
   program does, and shows each drop for review. `lsc fix` does not
   write it: in code written after this rule, the error is yours to
   answer.
   A statement that also closes a resource at once, as
   `await fs.tryLock(p)` does, is left with an error, since `_` would
   keep the lock open to the end of the block: write what it should do.
   Then read each one: where the program should not go on after the
   error, pass it up with `!` or handle it. `lsc migrate --bubble-errors`
   writes `f()!` (`await f()!`) where the function's return type already
   holds every error the statement drops, and `_ =` elsewhere; it
   changes what the program does where an error now returns, so review
   its diff as a change in behaviour. A `main` that returns errors
   counts like any function: a passed-up error exits 1.
