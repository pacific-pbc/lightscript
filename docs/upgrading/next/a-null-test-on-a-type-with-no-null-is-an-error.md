---
kind: break
fix: none
pr: 24648
---

# `== null` or `!= null` on a value whose type has no `null` is an error

1. What changed. `v == null` and `v != null`, where `v`'s type has no
   `null` in it (no `null` member, not a type parameter, not a
   `js.Value`), is a compile error: the test is always false (`==`) or
   always true (`!=`), so the code under it never ran, or always ran, with
   no message. The common case is a result that used to be `null` on
   success and is now a value or an error, as `conn.send` became
   `web.Sent | IoError` (N46): an old `if sent == null:` still compiled.
   A pipe case's `| == null:` and `| != null:` arms are checked the same way.
2. What they see:

   ```
   error: this `!=` is always true: the value is `Oops | Sent`, never `null`
     help: the value has no `null`: test which member it holds instead, as `sent is Oops` or `sent is Sent`
   ```

   Where the type is no union, the help says to delete the test.
3. Who it hits. Code that tested a result for `null` after its type lost
   `null`, and code that tests a value no path can make `null`. In this
   repository a sweep of the 1,313 `.lsc` files that compare with `null`
   (each of their 215 folders checked whole and each of their 639 files
   with a `main` checked alone, with a build of this change) found two:
   tests/compiler_lsc_n9/null-tests.lsc, which tested the old behaviour
   on purpose, and tests/computed_const/print-closure.lsc's
   `print(x) == null`; both are rewritten.
4. What to do. Work out what `null` meant in the old code, and test
   the member that now means it: for `conn.send`, `null` was success, so
   `sent == null` becomes `sent is web.Sent` and `sent != null` becomes
   `sent is IoError`. Where the value can never have been `null`, delete
   the test and keep the branch that always ran.

Loud: "this `==` is always false: the value is `P`, never `null`"
(`tests/help/null-test-never-null.lsc`).
