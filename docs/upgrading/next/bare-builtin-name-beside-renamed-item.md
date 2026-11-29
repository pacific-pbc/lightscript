---
kind: break
fix: lsc fix
pr: 964
---

# A built-in name that may mean your renamed item is an error (Q2)

docs/reference.md, "Names: built-in names and your own", item 3;
`lsc doc names`.

1. What changed. A file that joins a folder whose `TimedOutError` an
   earlier `lsc fix` renamed to `MyTimedOutError` (docs/upgrading/next/builtin-names-reserved.md, point 2.1), and
   that was not in that fix, still writes `TimedOutError`, which meant the
   folder's item before and the built-in now. Where both check, the
   program would do something else with no word: `r is TimedOutError`
   through a type parameter would never pass again, and
   `debugText(30)` beside a renamed `fn debugText(ms: int)` would call
   the built-in. lsc keeps no record of a rename, so in a module of
   several files, a bare built-in name in another file than a module's
   item of a name `lsc fix` gives an item renamed from it (`MyTimedOutError`,
   `MyTimedOutError2`, `myDebugText`) is an error, whether or not a fix named
   the item; where two items may each be the one, it names both:

   ```
   tests/a.lsc:3:11: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/run.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item
     help: where a program that joins this folder had its `lsc fix` rename the folder's `TimedOutError`, and this file was not one it fixed, this `TimedOutError` meant the folder's item; `lsc fix` writes the item's name here only where the built-in does not check
     help: where this file means the built-in, rename yours: beside it, a bare `TimedOutError` in another file of its module is this error
   ```

   In the item's own file, which that `lsc fix` wrote whole, a bare
   `TimedOutError` was written since, and is the built-in. There, a type
   test of the built-in that the value never passes, where the value
   may be the item, as `r is TimedOutError` where `r` is
   `int | MyTimedOutError`, is N24's error, and its help names your item:
   ``help: `TimedOutError` here is the built-in, and `MyTimedOutError` is yours, which `lsc fix` renamed from `TimedOutError`: to test for yours, write `is MyTimedOutError`, which `lsc fix` writes where yours is in scope``.
2. What to do. Run `lsc fix` on that program: it writes `MyTimedOutError`
   where the program fails to check with the built-in's meaning and
   checks with the item's (docs/upgrading/next/builtin-names-reserved.md, point 2.1), weighing each name, and
   each function's uses of it, alone: a `debugText(5)` that checks as
   the built-in stays bare beside an `r is TimedOutError` it writes.
   Elsewhere it writes nothing and ends with the error: write `MyTimedOutError` where the file means your
   item, and where it means the built-in, rename your `MyTimedOutError`.
3. Who else it hits: a program of several files in one module that
   names an item `MyX` or `myX` itself, for a built-in `X`, and writes
   `X` bare in another of those files. Rename the item. None of the
   nine consumers does.
4. Any other type test that can never be true is N24's plain error,
   which `lsc fix` does not rewrite. As N24 says, a test of an interface
   value, and one where the value's type or the tested type has a type
   parameter, is not judged. In a loop, the value's type is its
   type on any pass: after `if x is TimedOutError: return x`, a test of
   `x` in a loop that gives `x` a new value, as
   `lsc fix --wait-on-error` writes (item 1.3), may pass on the
   loop's second pass, and is no error.
5. Who it hits: in the nine, project F's
   mirror tool's run test, whose two tests `hung is TimedOutError`
   and `stubborn is TimedOutError` this error finds once an earlier check's
   `lsc fix` has renamed lib's `TimedOutError`; that file's own `lsc fix`,
   the next step of "Do this to upgrade", writes both as
   `MyTimedOutError`, and no check fails with it after `lsc fix` (docs/upgrading/next/builtin-names-migration-proof.md).
