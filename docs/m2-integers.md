# M2: proven-safe integers

The rule (Sep 25 2026): the language has no traps and no
panics. An integer operation that can fail is a compile error unless the
compiler proves it safe, or the code names the behavior. The plan is
"LightScript v2: the state, the plan, and the stage 1 choices".

## Types

1. `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`,
   `uint64`. `int` is an alias of `int64`; error messages print `int`
   for `int64` (the tests expect `int`). [M24](m24-numbers.md) adds
   `int128` and `uint128`.
2. A range type: `T in LO..HI` (inclusive) or `T in LO..<HI` (exclusive
   end). `LO` and `HI` are integer literals, optionally negative. The
   range must lie inside `T`. It may appear wherever a type may: a
   parameter, a return type, a declaration annotation.
3. A range type is the same type as `T` for code generation. It only
   restricts which values may be stored in it.
4. There are no implicit conversions between integer types. Mixing them
   is ``expected `int32`, found `int` ``.

## Literals

1. An integer literal takes its type from context: an annotation, a
   parameter type, the other operand of a binary operator, the return
   type, or the first argument of an explicit form. Without context it is
   `int`.
2. A literal that does not fit its type is a compile error:
   ``integer literal `300` does not fit in `uint8` ``. A negated literal
   is checked as a whole: `-1` in `uint8` fails as ``integer literal `-1`
   does not fit in `uint8` ``.
3. `char'x'` is an integer literal: the code point of exactly one Unicode
   scalar value. `char'('` is `40` and `char'€'` is `8364`.
   1. It works anywhere an integer literal works, so it compares directly
      with a byte: `if b == char'(': ...`. The checks of item 2 apply:
      `b: uint8 = char'€'` fails as ``integer literal `8364` does not fit
      in `uint8` ``.
   2. Escapes work inside: `char'\''`, `char'\\'`, `char'\n'`, `char'\t'`,
      `char'\r'`, `char'\0'`, `char'\u{20AC}'`, and the string escapes `\"`
      and `\$`.
   3. Zero or two or more code points is a compile error. `é` written as
      `e` and a combining accent is two:
      ``"`char'é'` holds 2 code points (U+0065 U+0301); a character
      literal holds exactly one"``.
   4. `lsc fmt` keeps the spelling: `char'('` stays `char'('`.
   5. The spelling was `c'x'` until Oct 10 2026 (the ruling: "for stuff that
      isn't super-super common, I think better to be more explicit").
      `c'x'` is now a compile error: `` `c'x'` is the old spelling of
      `char'x'`: run `lsc fmt --write <file>` to rewrite it ``. `lsc fmt`
      writes it as `char'x'`, with the same text after the prefix
      (docs/m23-strings.md, items 15 and 16 of the string operations).
   6. `char` before anything but a quote is an ordinary name: a local may
      be called `char`.

## Range analysis

The checker gives every integer expression a range set: up to four
disjoint inclusive intervals. A bound is a sign and a 128-bit magnitude,
so `uint128` fits, and arithmetic past that gives infinity, which fits no
type. More pieces merge the two closest neighbors.

1. A literal: its value. A parameter: its declared range, or its type's
   full range. A call: the callee's declared return range.
2. A constant binding (`x = e`): the range of `e`, fixed.
3. A `let` binding: flow sensitive. `now x = e` sets the range of `x` to
   the range of `e`. At a merge after `if`/`else`, take the union.
4. `while`: iterate the body to a fixed point. After two passes, widen
   each bound that still grows to the binding's declared bound, and
   repeat until nothing changes. At 12 passes, each binding that still
   changes takes its declared bound. The
   body sees the loop condition as true; after the loop, the state is the
   union of the condition-false state and every `break` state. `for`
   loops use the same fixed point. Since M15, counters get bounds too: in
   `while i < 100` whose last statement is `now i = i + 1`, a counter
   that grows only by constant non-negative steps is bounded, so it needs
   no `saturate`.
5. Conditions narrow. `now` may not appear inside a condition or an `and`/`or`
   operand, so a condition cannot change the bindings it narrows. In the `then` branch of `if c`, and in a `while`
   body, `c` is true; in the `else` branch, it is false. Handle `<`,
   `<=`, `>`, `>=`, `==`, `!=` where one side is a local name and the
   other is any integer expression (use the other side's bounds), and
   `and`, `or`, `not` over those. A branch that ends in `return`,
   `break` or `continue` does not flow on: after
   `if b == 0: return 0`, the rest of the block knows `b != 0`.
6. Arithmetic computes the exact result range with interval arithmetic on
   those bounds.

## What must be proven

1. `a + b`, `a - b`, `a * b`, `-a`: the exact result range must lie
   inside the operand type's full range. Otherwise:
   ``cannot prove that `+` does not overflow `int`: the result is in
   LO..HI``.
2. `a / b` and `a % b`: the divisor range must exclude 0. For a signed
   type, it must also be impossible that `a` is the type's minimum while
   `b` is -1. Otherwise: ``cannot prove that `/` is safe: ...``.
3. A value stored into a binding, passed as an argument, or returned
   must lie inside the target's range. Otherwise:
   ``cannot prove that the value fits in `int in 0..1000`: it is in
   LO..HI``. For a plain type the message names the type: `int8`.
4. A conversion `int8(x)` (any integer type name used as a function of
   one argument) must be proven to fit: same message as item 3.

## Explicit forms

These are the only way to get wrapping or saturating arithmetic. They use
the one-dot call syntax; M2 needs it only for these builtins.

1. `a.add(b, MODE)`, `a.sub(b, MODE)`, `a.mul(b, MODE)`. `MODE` is `wrap`,
   `saturate` or `checked`. `b` takes the type of `a`. `checked` returns
   `T | null`, `null` on overflow.
2. `x.to(T, MODE)` converts to integer type `T`. Since
   [M24](m24-numbers.md), `T` may also be a float type, and then `MODE`
   is a rounding mode: `nearest`, `truncate`, `round`, `floor` or `ceil`.
3. A missing mode is ``` `add` needs an overflow mode: use `wrap`,
   `saturate` or `checked` ```. Another word is ``unknown overflow mode
   `clamp`; use `wrap`, `saturate` or `checked` ``.
4. Result range: for `saturate`, the exact range clamped to the type; for
   `wrap`, the exact range if it fits, else the type's full range; for
   `checked`, the exact range clamped to the type, or `null`.
5. Code generation: `wrap` is plain LLVM `add`/`sub`/`mul`/`trunc`;
   `saturate` uses `llvm.sadd.sat`, `llvm.uadd.sat`, `llvm.ssub.sat`,
   `llvm.usub.sat`, and for `mul` the `llvm.smul.with.overflow` /
   `llvm.umul.with.overflow` intrinsics with a `select`. A signed
   128-bit `mul`, for `saturate` and `checked`, multiplies in 256 bits
   and compares the product with its 128-bit truncation instead: clang
   lowers `llvm.smul.with.overflow.i128` to compiler-rt's `__muloti4` on
   aarch64 Linux, and libgcc has no such function.
6. `x.f(y)` for any other `f` calls the free function `f(x, y)`. If a free function has the name of a builtin method (`add`,
   `sub`, `mul`, `to`) and the receiver is an integer, the call is a
   compile error that names both. The same holds for `min`, `max` and
   `abs`.
7. `a.min(b)` and `a.max(b)` exist on every integer type. `b` must have the
   type of `a`, and the result has that type. They cannot overflow. The
   result range is the union of both ranges, cut to what the call can
   return: `a in 0..10` and `b in 5..20` give `0..10` for `min` and
   `5..20` for `max`.
8. `a.abs()` follows the rule for `-a` (item 1 of "What must be proven").
   The exact result range must fit the type. Otherwise:
   ``cannot prove that `abs` does not overflow `int`: the result is in
   0..9223372036854775808``. Only the signed type's minimum can overflow.
   1. `a.abs(MODE)` takes `wrap`, `saturate` or `checked`, as `a.add(b,
      MODE)` does. For the minimum, `wrap` returns the minimum itself,
      `saturate` returns the maximum, and `checked` returns `null`; its
      result type is `T | null`.
   2. On an unsigned type, `abs` returns the value.

## Code generation

1. Each integer type maps to `i8` to `i64`. Signedness picks `sdiv` or
   `udiv`, `srem` or `urem`, `slt` or `ult`, and `sext` or `zext`.
2. Proven operations may carry `nsw` (signed) or `nuw` (unsigned).
3. `print` of an integer widens it to `i64` (`zext` for unsigned, `sext`
   for signed) and calls the runtime's `lsc.print_int` with its
   signedness, so an unsigned value prints as unsigned.
4. The generated code has no runtime checks and no traps.

## Tests

1. `tests/programs/int-*.lsc`, `range-narrowing.lsc`, and the updated M1
   programs must print their `// expect:` lines.
2. Every file in `tests/errors/` must fail with its `// error:` text.
3. Add unit tests for the range-set arithmetic.

## Later, not in M2

1. Narrowing through `and` is order dependent: `y < 100 and x <= y` gives
   `x` a bound, but `x <= y and y < 100` does not, because the left side
   narrows with the right side's range from before the condition. It is
   sound, only less precise.
2. ✅ Loop-count bounds, so a counter in a bounded loop needs no
   `saturate`: built in M15 (item 4 of "Range analysis").
3. ✅ `checked`: built, and it returns `T | null`, since M3c replaced
   `Option` with `null`.
