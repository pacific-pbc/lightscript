---
kind: break
fix: lsc fix
pr: lsc/errors-families-std
---

# `IoError` is a family of members; `TimedOut` and `Cancelled` are renamed

1. What changed. `IoError` is an error family now.
   Each kind
   of failure is a member struct with `message` and `path`, such as
   `NotFoundError` or `InvalidDataError`. `kind` is gone. A member's name
   is the kind's word, capitalised, plus `Error`; `other` is
   `OtherIoError`. docs/reference.md, "Built-in errors", lists all 20.
   1. `TimedOut` is now `TimedOutError`, and it is an `IoError` member.
      So a `within` or `ch.receive` deadline is an `IoError` too, with
      `path: null`, and the type no longer tells it from an I/O timeout.
      A `TimedOutError` sent on a `Channel<T | IoError>` is received as
      the receive's own deadline is: wrap the sent error in a struct of
      your own to tell the two apart.
   2. `Cancelled` is now `CancelledError`. It is not an `IoError`.
   3. `fits` takes no error family: `x fits IoError`, and `e fits T` on a
      value that may hold an `IoError`, are compile errors that say to
      test a member with `is`. Before, `kind` could make either true.
2. What they see:

   ```
   error: an error family has no constructor: `IoError`: build one of its members
   error: `IoError` has no field `kind`
     help: the member's type is the kind: write `e is NotFoundError`
   error: unknown type `TimedOut`
     help: the built-in `TimedOut` is now `TimedOutError`: write `TimedOutError`; `lsc fix` renames it
   ```

3. Who it hits. The nine consumers have 222 `IoError(...)` literals in
   74 files: project Q 113, project C 58, project F 22, project E 16,
   project P 11, project N 4, project T 4 and project S 1. None sets `kind:`. No
   consumer reads `IoError.kind`, or names the built-in `TimedOut` or
   `Cancelled`. Project F's five `struct TimedOut {}` are its own and stay.
   These compile unchanged: 5,046 `is IoError` tests, 1,110 signatures
   that name `IoError`, and reads of `e.message` and `e.path`. A dry run
   of `lsc migrate --check` on copies of the nine rewrites 201 of the
   literals: project Q 111, project C 51, project P 11, project E 11,
   project F 9, project N 4 and project T 4. The other 21 are in code that
   fails to check for other reasons, which `lsc migrate` leaves alone
   until it checks.
4. What to do. Run `lsc fix`. It rewrites each of these only where the
   name means the built-in:
   1. `IoError(message: m, kind: "notFound")` becomes
      `NotFoundError(message: m)`. A literal with no `kind:` becomes
      `OtherIoError(...)`.
   2. `e.kind == "notFound"` becomes `e is NotFoundError`, and `!=`
      becomes `is not`.
   3. `if e.kind:` with `| == "notFound":` cases becomes `if e:` with
      `| is NotFoundError:`.
   4. `TimedOut` becomes `TimedOutError`, and `Cancelled` becomes
      `CancelledError`. Check each `is TimedOutError` it writes on a
      value that can also hold an `IoError`, as in
      `fn f(e: IoError | TimedOut)` with `e is TimedOut`: as item 1.1
      says, it now matches an I/O timeout too, where `is TimedOut`
      didn't. Where the two must differ, turn the I/O call's own
      `TimedOutError` into an error of yours before the deadline sees
      it.

   `lsc fix` leaves a read of `e.kind` as text, as in `print(e.kind)`.
   Print `e`, or test the members you need. A test of the message text,
   as in `e.message == "not found"`, still works, since no message
   changed. `lsc fix` leaves it, because a member can carry other
   messages too.
5. Output. `print(e)` and `main` show the member's name. `main` writes
   `NotFoundError: file I/O failed` and a `path:` line, where it wrote
   `IoError: file I/O failed` and a `kind: notFound` line. A Writer's
   held bytes at exit are reported with the member's name too, and
   with no `kind:` line. `TimedOutError` and `CancelledError` print
   under their new names
   (docs/upgrading/next/an-io-error-prints-under-its-members-name.md).
6. lsc2 matches lsc on all of these.
