# M17: `.await`, `.then` on tasks, `=>` closures, and `<:=`

The design is
the concurrency review's rulings "then on tasks" and "closures =>", gaveled on Sep 27
2026, with `<=` kept ("no I love <= !!!").

## Closures

1. A closure is `x => expr`, `(x, y) => expr`, or `=> expr` with no
   parameters, with the rules of M7's closures otherwise unchanged
   (it was `() => expr` earlier).
2. `->` means only "returns". A closure written `x -> expr` is a compile
   error: ``closures use `=>`: write `x => expr` ``.
3. `lsc fmt` keeps `=>` with one space on each side.

## `.await`

1. `e.await` waits for `e` at that point of an expression. It is the same
   wait as `<=`: `e` is a waiting call (one that `<=` accepts today) or a
   `Task<T>` handle, and the wait yields its value.
2. `.await` binds as a postfix member, so `f().await!.json()` waits for
   `f()`, bubbles its error with `!`, then calls `.json()` on the value.
3. `.await` may appear in any expression: a chain, a condition, an
   argument, a walrus head (`while chunk := conn.read(max: 4096).await:`).
4. The checker rules for `<=` apply: the enclosing function holds the
   capabilities the call needs, and a handle is waited at most once.
5. `.await` on a value that does not wait is a compile error:
   ```.await` needs a waiting call or a task``.
6. `lsc fmt` writes `<=` where the wait is the whole right-hand side or
   the whole statement and the rewrite preserves the expression tree:
   1. `x = f().await` becomes `x <= f()`; `now x = f().await` becomes
      `now x <= f()`; `let x = f().await` becomes `let x <= f()`.
   2. A statement `f().await` becomes `<= f()`.
   3. With a trailing `!`: `x = f().await!` becomes `x <= f()!`.
   4. `x = pending!.await` stays: it bubbles before the wait, whereas
      `x <= pending!` bubbles the waited result. Parentheses do not change
      that rule.
   5. Everywhere else `.await` stays.

## `.then` on a task

1. `.then` is defined only on a `Task<T>` handle. It never waits. It
   consumes the handle, like a wait: the handle cannot be waited or
   `.then`-ed again.
2. `h.then.map(r => body)` is a new `Task<U>`. The new task waits for `h`
   and yields `body` with `r` bound to the whole result, value or error.
   `U` is the type of `body`. `body` may wait, since it runs in the task.
3. `h.then!.m(args)` is a new task. It waits for `h`; if the result is an
   error, the task yields that error; otherwise it yields `.m(args)` on
   the value. Its type is `Task<R | E>`, where `R` is the type of
   `.m(args)` and `E` the error members of `T`.
4. `h.then.m(args)`, without `!` or `.map`, yields `.m(args)` on the
   whole result; the checker applies the usual member rules to `T`.
5. A chain continues: `h.then!.a().b()` applies `.a().b()` in the new
   task.
6. The enclosing function needs the `task` capability, as for `task`.
7. `.then` on anything that is not a `Task<T>` is a compile error:
   ``.then needs a task; start one with `task`, or wait here with `.await` ``.

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines.
2. Every program in tests/errors/ fails with its `// error:` text.
3. `lsc fmt` tests cover the `.await` to `<=` rewrites and their
   exceptions.

## `<:=`

Gaveled Sep 27 2026 (the concurrency review).

1. `name <:= e` in a head waits for `e`, then binds its result with the
   walrus rules of M3c: the body runs when the result is not `null`.
   `while chunk <:= conn.read(max: 4096)!:` waits, bubbles an I/O error,
   and loops until `read` yields `null` at the Stream's end. (A Reader's
   `readLine`, from S1-16, ends with `End`, not `null`: loop over its
   lines with `for line in r.lines():`, docs/reference.md, "Streams".)
2. It replaces M7's `name := <= e`, which becomes a compile error:
   ``write `name <:= e` to wait and bind``.
3. `<:=` is one token. It is valid wherever `:=` is valid.
