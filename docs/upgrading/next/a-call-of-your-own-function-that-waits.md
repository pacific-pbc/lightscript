---
kind: break
fix: lsc fix
pr: 936
---

# A call of your own function that waits takes `<=` or `await` (S9)

1. What changed. A function of your own waits when its body may wait on
   any path (docs/upgrading/next/waits-friction-log-items-1-10-11-13.md, item 2), or when it holds `fs` or `signals`. A call of
   it now takes `<=` or `await`, as a built-in call that waits does, so
   each line that waits shows it. That holds for the functions of the
   packages you import too, as lsc/http's `readRequest`. Before, such a
   call could be plain. It waited all the same, so no program runs
   differently.
   1. The waits follow every call: plain calls, recursion, method calls
      (by the method each one reaches, once the check has typed its
      receiver), and closures, whose waits are the function's that writes
      them. A function whose body `lsc fix` sets aside for an error it
      cannot repair still waits for its callers. Where it might wait
      only through a method call the check did not reach, its calls
      keep the waits they have, and none is reported.
   2. Not changed: a call of a closure value takes no wait, and neither
      does a `.then` call, as `(task one()).then.take(h)`, which runs in
      the task. An interface's method, or a generic bound's, waits as its
      declaration's capabilities say (docs/upgrading/next/waits-friction-log-items-1-10-11-13.md, item 2.2). A function that
      holds `proc`, `net`, `listen`, `gpu` or `camera` and waits on no
      path may take a wait and need not. A function that waits on no path
      takes none: "nothing to wait for". Built-in calls such as `log.out`
      are as they were.
2. What they see. Each plain call of such a function is an error, all of
   them in one check, each with a help line: "`slow` waits for I/O; write
   `x <= slow(...)`", or "write `await quiet(...)`" for a function that
   returns nothing.
3. Who it hits. We ran `lsc check` and then `lsc fix` on the sources of
   each program that uses lsc (Nov 5). These are lower bounds: a file
   that stops at an earlier error shows none.
   1. Project F: 2,560 calls in 82 files, 2,407 of them calls of its test
      helper `check`.
   2. Project Q: 302 calls in 59 files.
   3. Project P: 72 calls in 8 files.
   4. Project T: 1 call. Project E: 15 lines in 1 file, in a file
      that stops at an earlier error.
   5. Project N, project C, project S and project Z: none found.

   After `lsc fix`, each file that checked clean before checks clean
   again. `lsc fix` added no `!`. A call's own `!` stayed on it, as in
   `await check(x)!`.
4. What to do. Run `lsc fix` on your sources. It adds each wait in the
   form that runs the same: `x = f()` becomes `x <= f()`, or `await f()`
   where `f` gives no value (any other binding of such a call, as
   `let x = f()`, keeps its error), `f()` and
   `f()!` as a statement become `await f()` and `await f()!`,
   a block's last line `f()` that gives the block its value becomes
   `await f()`, which still gives the block its value,
   `return f()` becomes `return await f()`, `if x := f():` becomes
   `if x <:= f():`, `now c.bump()` as a statement or a block's last
   line becomes `await now c.bump()`, and a call inside a line, as in an
   argument, after `and`, in an f-string or in a closure, becomes
   `f().await` (`(now c.take()).await` for a changing method), so the
   line's calls run in the order they did. It adds no `!`, and it drops
   a needless `.await` inside a line, as item 2.1 of docs/upgrading/next/waits-friction-log-items-1-10-11-13.md drops a needless
   `<=`. Then copy `lib/http`, `lib/csv` and `lib/websocket` again if
   you vendor them, and run `lsc pkg lock` in each package that records
   them, as N29 says: their waits moved, so their tree hashes did.
