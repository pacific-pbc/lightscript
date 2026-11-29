---
kind: break
fix: lsc fix
pr: 7078
---

# An `env.get` whose error reaches only `is String` or `is null` tests is an error

1. What changed. `env.get(name)` became a `String | null | IoError`, an
   `InvalidDataError` for a value that is not UTF-8, where it read such a
   value with U+FFFD
   (docs/upgrading/next/env-get-gives-an-error-for-a-value-that-is-not-utf8.md).
   A use of the value as text stopped compiling, but an `is` test takes
   the new member as it takes `null`, so `value = env.get(name)` then
   `if value is String: forward(value)` compiled unchanged and dropped
   such a value, where it passed it on: a setting the user gave read as
   unset, and a token fell back to another. The checker now refuses an
   `env.get` call of the `env` capability whose `IoError` reaches only `is
   String` or `is null` tests (`is not` too): the call tested in the
   condition itself, a binding `x = env.get(...)`, `let x =
   env.get(...)` or a head's `x := env.get(...)` whose every use that
   still holds the error is such a test, a pipe `if` on the value whose
   arms are only `| is String`, `| is null` and `| else` where `else`
   takes the error as it takes `null` (an `else` after arms that take both
   `String` and `null` takes only the error, so it handles it), and any of
   these through the left of a `?:` (`env.get(n) ?: "none"`, which keeps
   the error) or an `if` expression's branch. The first change made the check; a later one
   added the pipe `if`, `let` and `if`-branch shapes.
2. Who it hits. Code that reads a setting with `env.get` and tests only
   for `String` or `null`, as a loop that forwards variables to a child
   process. A call whose error any other place sees still compiles as it
   is: one passed up with `!`, read as unset with `catch null`, tested `is
   IoError` (or any type that is not `String` or `null`) first, matched by
   a pipe `if` with an `| is IoError` arm, compared with `==`, passed to a
   call, returned, or a `let` binding changed with `now`; so does
   a `get` of a local, parameter or field named `env`. Here, lsc's own
   `lsc test` cache log (compiler/lsc2/tester.lsc, `testCacheLog`) and two
   test programs in tests/run_cache_lease.rs; in a downstream project, the sites
   it wrote by hand.
3. What they see.

   ```
   main.lsc:2:14: error: this `env.get`'s `IoError` reaches only `is str` or `is null` tests, so a value that is not UTF-8, which `env.get` read with U+FFFD, would be dropped as not a `str` (a pipe `if`'s `else` arm that also takes `null` counts as such a test)
     help: `env.get` gives an `InvalidDataError` for a value that is not UTF-8: `env.getRaw(name)?.textLossy()` reads it as before, with U+FFFD, and `lsc fix` writes that
     help: or keep the new read and say so: pass the error up with `env.get(name)!`, read it as unset with `env.get(name) catch null`, or test `is IoError` first
   ```

   In a program built for node or js, or a library (a program with no
   `main`), the first help line is left out, as for the error under a use
   as text: there `env.getRaw` reads the environment the process started
   with, which is not the same read.
4. What to do. Run `lsc fix`: it writes each such call as
   `env.getRaw(name)?.textLossy()`, which reads every value as `env.get`
   did before, U+FFFD and all (rule `env-get-lossy`), so the program does
   what it did. Where the program means the new read, write it by hand
   instead: `env.get(name) catch null` reads such a value as unset, and
   `env.get(name)!` passes the error up.

## Behaviour change

`env.get(name)` gives an `InvalidDataError` for a value that is not
UTF-8, which an `is String` or `is null` test takes as it takes the other
members, so a program whose only tests of the call's value were those
read such a value as not a `String`, where it read it with U+FFFD. The
checker refuses each such call, and `lsc fix` writes the old read.
Loud: "this `env.get`'s `IoError` reaches only `is str` or `is null`
tests" (`tests/help/env-get-is-string.lsc`).
