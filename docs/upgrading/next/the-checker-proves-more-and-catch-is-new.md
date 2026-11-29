---
kind: break
fix: lsc fix
pr: 796
---

# The checker proves more, and `catch` is new

On main from `lsc/fr-narrowing`, a narrowing batch,
built on `lsc/next-2026-11` (97eb94d0). The checker proves more, and
`catch` is new. A program that compiled with the 2026-11 release
compiles and runs as it did, with four exceptions. Three are compile
errors, and one is a clock set before 1970:

1. Item 3.1: a `let` that keeps a search's offset and is later given a
   value outside it. `lsc fix` repairs it.
2. Item 3.2.1: a union member whose range is exactly 0..2147483647 but
   that is no offset, such as a length that may be null
   (`words.get(0)?.length()`), takes `int` in an inferred List, `map`
   result or type argument, so arithmetic that needs its range fails.
   Repair it by hand: write the collection's type.
3. Item 3.2.2: a value built from an offset that has another range, such
   as `s.indexOf(t) ?: -1`, keeps that range in a `map` result, a type
   argument or a List of unions, where the release had `int`, so a later
   value outside it fails. Repair it by hand: write the collection's or
   the binding's type.
4. Item 2.4: `clock.nowMs()` reads 0 before 1970.

The changes:

1. `==` and `!=` take a `T` and a `T | null` in either order. The release
   took only the union on the left: `id == after`, with `after` a
   `String | null`, was "cannot compare values of type `String` and
   `String | null`", and now compiles, natively and on node; a `null` side
   is never equal to a value. Under `<T: Equal>` too, and for floats:
   `a == b` with a `float64` and a `float64 | null` (or `float32`) was
   "expected `float64`, found `float64 | null`" (`lsc doc optional`,
   item 1). Nothing that compiled changes.
2. The checker proves more (`lsc doc integers`, item 2), so an
   `.add(x, saturate)`, a `.sub(x, wrap)` or a range-typed local written
   only to get past an overflow or divisor error may go back to plain
   `+`, `-` or a plain `let`. Each one still compiles and means what it
   did, so nothing needs to change.
   1. A `while` loop bounds a counter its body raises or lowers by
      constant steps when its condition, or an operand of its `and`, is
      `i < limit` or `i <= limit` with `now i = i + 1` at the end of the
      body, or `i > limit` or `i >= limit` with `now i = i - 1` there
      (`limit > i` and the other mirror images read the same), and `limit`
      is a literal, a binding the body does not change, a field of a
      constant, or a `length()`, or one of these plus or minus a literal:
      `while i < bytes.length(): ... now i = i + 1` and
      `while i > 0: ... now i = i - 1` need no mode.
   2. A guard on an integer field path narrows it, as a guard on a binding
      does: after `if s.interval_ms > 0:`, `total / s.interval_ms`
      compiles, when the path's root is no `mut` binding and no field on
      the path is `mut`. A write to the root ends it.
   3. A comparison of two integer names holds until either changes:
      after `if lo <= hi:`, `random.int(lo, hi)` (stdlib S8) and
      `x.clamp(lo, hi)` compile, and after `if b <= a:`, `a - b` is at
      least 0 (its top still needs a bound). The release refused
      `random.int(lo, hi)` and `clamp` unless the bounds' ranges proved
      the order.
   4. `clock.nowMs()` and `clock.monoMs()` are `int in 0..9223372036854`
      (the milliseconds that fit an `int` of nanoseconds), so
      `clock.nowMs() - started` needs no mode. A system clock set before
      1970, where the release's `nowMs()` was negative, now reads 0,
      natively and on node; a clock past the year 2262 reads the top.
   5. Measured on a downstream project's Messages files, where the 15 reported
      overflow errors came from (the same copy as item 3.3; each file's
      workarounds all reverted to plain arithmetic, then put back one at
      a time where an error remains): outside `gzip/deflate.lsc`, the
      release needs 15 of the 27 workarounds and this branch 2, an LCG's
      intended `wrap` in `test_messages_assets.lsc` and the range type of
      `view/render.lsc`'s hash, `let hash: int in 0..9972`, which bounds
      `(hash * 31 + b) % 9973`; `gzip/deflate.lsc` needs 48 of its 103
      with the release and 46 with this branch, its bit arithmetic's
      wraps.
3. A search's offset is `int in 0..2147483647 | null`: `indexOf`,
   `lastIndexOf` and `indexOf(t, from:)` of a String, `indexOf` and
   `lastIndexOf` of Bytes, and `indexOf` and `findIndex` of a List. The
   release gave `int | null`. So `at + t.length()` needs no mode, and the
   type prints with its range in messages.
   1. A `let` with no type written takes its first value's type, and a
      union keeps its members' ranges, as it did. So `let at =
      s.indexOf(x)` followed by `now at = -1` is now an error, "cannot
      prove that the value fits in `int in 0..2147483647`: it is in
      -1..-1", whose first help names the type that holds both, `int |
      null`. `lsc fix` writes it on the `let`: `let at: int | null =
      s.indexOf(x)` (`lsc doc commands`, item 9.8), and the program then
      runs as it did. A `let` whose later values fit, as
      `now at = s.indexOf(y)` or `now at = null`, is not affected.
   2. In an inferred List element, tuple part, `map` result or type
      argument, a union member `int in 0..2147483647`, an offset's type,
      takes `int` (as a List or tuple literal's element from a lone `int`
      takes `int`), so these keep compiling as they did:
      `mut xs = [s.indexOf(x)]` then `now xs.push(-1)`;
      `ys = xs.map(x => s.indexOf(x))` (and a `[for ...]` of offsets);
      `let t = (s.indexOf(x), 1)` then `now t = (-1, 1)`;
      `let b = Box(v: s.indexOf(x))` then `now b = Box(v: -1)`; and a
      generic function's, `let b = wrap(s.indexOf(x))` then
      `now b = Box(v: -1)`. A type written in the context keeps the
      range, `map`'s too:
      `ys: List<int in 0..2147483647 | null> = xs.map(x => s.indexOf(x))`.
      A member with another range keeps it, as it did: with
      `fn code(s: String) -> int in 0..255 | ParseError`,
      `codes = ["0", "3"].map(s => code(s))` holds `int in 0..255` exit
      statuses that `main` can return
      (tests/programs/exit-codes-collected.lsc, and
      ranged-members-collected.lsc for the other forms). Two kinds of
      program that compiled with the release no longer compile:
      1. The rule goes by the range, so a member that is exactly
         `int in 0..2147483647` but no offset takes `int` too. That is a
         length that may be null, as `words.get(0)?.length()`, or
         `lens.get(0)` of `lens = xs.map(w => w.length())`, and a member
         written with that range, as `ParseError`'s `at`. Arithmetic on
         an element that needs the range then fails:

         ```lsc
         lens = ["ab", "xyz"].map(w => w.length())
         pair = [lens.get(0), lens.get(1)]
         for p in pair:
           if p is int: log.out(p * 2)
         ```

         The release printed 4 and 6. Now `p * 2` is "cannot prove that
         `*` does not overflow `int`", as is `l + 1` after
         `ls = xs.map(k => words.get(1)?.length())` and `v + 1` of a
         `Box(v: words.get(2)?.length())`'s `v`. Write the collection's
         type to keep the range:
         `pair: List<int in 0..2147483647 | null> = [lens.get(0), lens.get(1)]`.
         The same goes for a `map` result (`ls: List<int in 0..2147483647
         | null> = xs.map(...)`), a `[for ...]` (`ats: List<int in
         0..2147483647 | null> = [for e in errors: e?.at]`) and a struct
         (`b: Box<int in 0..2147483647 | null> = Box(v: ...)`).
      2. A value built from an offset that has another range keeps that
         range, where the release had `int`: `s.indexOf(t) ?: -1` is an
         `int in -1..2147483647`, and `if c: s.indexOf(t) else: -1` is an
         `int in -1..2147483647 | null`. A `map` result and a generic
         function's type argument keep that range, and a List or tuple
         literal or a struct's type argument keeps it in a union member,
         as the `if`'s. A later value outside it then fails:

         ```lsc
         mut ys = ["l", "z"].map(t => s.indexOf(t) ?: -1)
         now ys.push(-2)
         ```

         The release compiled this. Now `push(-2)` is "cannot prove that
         the value fits in `int in -1..2147483647`: it is in -2..-2", as
         are `now w = Box(v: -2)` after `let w = wrap(s.indexOf(t) ?: -1)`
         and `now xs.push(-5)` after `mut xs = [v]` with the `if` above's
         `v`. Write the collection's or the binding's type:
         `mut ys: List<int> = ["l", "z"].map(t => s.indexOf(t) ?: -1)`,
         `let w: Box<int> = wrap(s.indexOf(t) ?: -1)` and
         `mut xs: List<int | null> = [v]`.

      Both are loud: the program stops compiling, and nothing that
      compiles behaves differently. `lsc fix` cannot write the type,
      because the error appears where the value is used (the `*`, the
      `push` or the `now`), not at the List, `map` or call that gave the
      narrower type, which may be a binding, a loop or a function away.
      The error's help does not name the written type yet. None of the
      projects of item 3.3 has either kind
      (tests/errors/ranged-member-length-*.lsc and
      offset-sentinel-map.lsc pin the errors, and
      tests/programs/ranged-members-written.lsc the repairs).
   3. Which projects: none found. On a copy of one of our large applications (Nov
      4, CI host), `lsc check` of each of its 226 programs gives the same
      exit status and first error with lsc/next-2026-11 (97eb94d0) and
      with this branch (after item 6): 184 pass with both, and 42 fail
      with both, each on an import that needs a `--dep` the sweep did not
      pass. In the main checkouts of eight downstream
      projects, project Z among them, a search for a `let` of a search's offset with no
      type finds one in an infrastructure project's tools
      (`let cut = text.indexOf(...)`), which is given only another
      offset and is not affected; no List literal of offsets was found.
      Those projects were not checked with this branch.
      A later sweep (Nov 5, CI host, after items 3.2 and 4's review fixes,
      and again after item 3.2's second review):
      on git-archive copies of four downstream projects,
      `lsc check --dev` of each
      of their 544 files with a `fn main` gives the same exit status and
      first error with lsc/next-2026-11 and with this branch: 307 pass
      with both, and 237 fail with both.
4. New: `v catch alt` replaces an error with `alt`, as `?:` replaces
   `null` (`lsc doc optional`, item 2): `doc.getString(at, "name") catch
   ""`, `(b.text() catch "")`. On a value that may be an error or `null`,
   `v catch alt ?: alt` replaces both, since `catch` binds tighter than
   `?:`. `catch` on a value that is never an error is an error ("`catch`
   replaces an error, and this value is never one"). In a generic
   function, `catch` on a value with a type parameter member, as
   `v catch d` with `v: T | ParseError`, is an error too ("`catch` cannot
   tell which members of `ParseError | T` are errors: a call may give `T`
   an error type"), since a call with an error struct for `T` would have
   its `T` replaced as well; its help writes the test by name,
   `if v is ParseError: d else: v`, which keeps the two apart. After a
   wait, `catch` applies to the waited result, as `!` does:
   `t <= fs.readTextStrict(p) catch "missing"` waits for the read, then
   replaces its error (and `if t <:= fs.readTextStrict(p) catch null:` too).
   `catch` is a word only after an operand, so a binding or field named
   `catch` still works (`lsc fmt` keeps `[catch, -catch]` as written), and
   no program that compiled changes. A `?:` on a value that is an error
   union, which was "unknown method" or a type error at its use, now has
   a help that names `catch`. `catch` takes one unit on both sides, as
   `?:` does (M27; docs/upgrading/next/catch-takes-one-unit.md).
5. Helps that changed, for a project that matches on them: the overflow
   error's third help ("comparing two names, as in `if b <= a:`, proves
   that `a - b` is at least 0, and no more"), the bounds help of
   `random.int` and `clamp` ("or compare the bounds first, as in
   `if lo <= hi:`"), the help under `?:` on an error union and under a
   `lsc/json` getter's `?:` (both name `catch`), and a new help under
   `x.div(d)`, "integer division is the operator `/`". Main's help for a
   binding of such a `?:` used later, as `s = b.text() ?: ""` then
   `greet(s)`, names `catch` too, and where the `?:` is
   written at the use, its own `catch` help stands in for main's "bind
   the value first". Error messages are as they were, but for the types
   of item 3.
6. A fix this batch needs, which main already had when it landed (lsc
   and lsc2, bbda0a74 and bf9b49ea): code the checker
   proves cannot run is still checked, and a branch that leaves
   (`if r is E: return r`) narrows what follows it there too. In the
   release, `r` kept its union type after such a line where the checker
   found the code unreachable, as in a `while` loop's first pass that
   skips the loop's tail, and a use of `r` as a member was "expected
   `String`, found `E | String`" (tests/programs/dead-branch-narrowing.lsc
   holds it). With item 2.4, one of our applications' `pump` is such a
   loop, so without this fix it would no longer compile. Only programs that
   failed before compile now.

## Behaviour change

`clock.nowMs()` reads 0 on a system clock set before 1970, and
9223372036854 past the year 2262 (next release; item 2.4 of
docs/upgrading/next/the-checker-proves-more-and-catch-is-new.md), on
native and node. Before 1970 it was negative. It is now
`int in 0..9223372036854`, so `clock.nowMs() - started` needs no
mode. Only a program that reads a clock set before 1970 sees the
change.

Not loud: ☑️ how the system clock is set is the machine's doing at
run time, which no program's source names.
