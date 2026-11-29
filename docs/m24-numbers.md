# M24: floats and 128-bit integers

The design is the team-tentative version of the numbers design: "Floats",
"Integers and overflow", "Literals and conversions", and the first
milestone of "The build". Its questions are not yet answered; the team was asked to build on tentative decisions
(Sep 28 2026), so a later answer may change the surface. Money
(`Money<C>`) is the second milestone and is not in M24.

## Scope

1. `float64` and `float32`: IEEE 754 `binary64` and `binary32`, rounding
   to nearest with ties to even, and no traps.
   1. `1.0 / 0.0` is `inf`; `0.0 / 0.0` is NaN.
   2. Float operations never raise a compile-time overflow error; M2's
      overflow proofs apply to integers only.
   3. Inside a `gpu` function, `float32` flushes subnormals to zero, on the
      GPU and in the CPU build ([g1-gpu.md](g1-gpu.md), "Numbers in a
      kernel").
2. Operators: `+ - * /`, unary `-`, and `== != < <= > >=`.
   1. `==` and `<` follow IEEE 754: `NaN == NaN` is false.
   2. `%` on floats is a compile error:
      ```%` is not defined on floats; use `x.rem(y)` ``.
   3. Mixed operands (`float64 + float32`, `float64 + int`) are a compile
      error that names `.to(...)`.
3. Methods on both float types: `isNan()`, `isFinite()`, `isInfinite()`,
   `abs()`, `sqrt()`, `floor()`, `ceil()`, `round()` (ties away from zero,
   as C `round`), `trunc()`, `rem(y)` (IEEE remainder), `min(y)`, `max(y)`
   (NaN if either is NaN).
4. A `math` module, pure and without capabilities: `math.pi`, `math.e`,
   `math.sin`, `math.cos`, `math.tan`, `math.atan2`, `math.exp`,
   `math.exp2` (added in G0 b, [g1-gpu.md](g1-gpu.md)), `math.log`,
   `math.log2`, `math.log10`, `math.pow`, `math.hypot`, for
   `float64` and `float32` arguments (the result has the argument type).
5. `Order` and `Key`:
   1. Floats implement `Order`, so `xs.sortedBy(x => x)` sorts any list of
      floats, NaN included: `compare` is IEEE 754 `totalOrder` with every
      NaN taken as the positive quiet NaN (`-inf < ... < -0.0 < 0.0 < ...
      < inf < NaN`, and any two NaNs equal). Until S1-10 it was
      `totalOrder` itself, which put a negative NaN first; but x86_64's
      `0.0 / 0.0` is negative and arm64's positive, and V8 may drop a
      NaN's sign, so a sort with a NaN differed between Linux, macOS and
      node.
   2. Floats do not implement `Key`. `Map<float64, V>`, a float in a
      `impl Key` struct or in a tuple key, and a float in a map
      literal key are compile
      errors: ``floats are not map keys (NaN != NaN); convert with `.to(int, mode)` or use bits``.
   3. `x.bits()` gives the `uint64` (or `uint32`) bit pattern, and
      `float64.fromBits(b)` goes back.
6. Literals:
   1. `1.5`, `1e9`, `2.5e-3`, `1_000.5`, `0.5e+3` are float literals. A
      literal needs a digit on each side of `.`: `1.` and `.5` are errors.
   2. The type comes from context, as for integer literals: a `float32`
      parameter, annotation or operand makes `1.5` a `float32`. Without
      context a float literal is `float64`.
   3. An integer literal never becomes a float: `let x: float64 = 1` is an
      error that suggests `1.0`.
   4. A literal that rounds to infinity in its type is a compile error. A
      literal that is not exact in its type is allowed.
7. `int128` and `uint128`, with every rule of M2 (ranges, proofs,
   `wrap`, `saturate`, `.to(...)`), printing, `Key`, `Order` and
   interpolation. Integer literals may use the full 128-bit range.
8. Conversions:
   1. Integer to float: `n.to(float64)` compiles when the range proves the
      value exact (|n| ≤ 2^53 for `float64`, ≤ 2^24 for `float32`).
      Otherwise it is an error that names `n.to(float64, nearest)`.
   2. Float to integer: `x.to(T, mode)` with mode `truncate`, `round`,
      `floor` or `ceil`, returning `T | NotFinite | OutOfRange`.
      `NotFinite` and `OutOfRange` are built-in error types.
   3. `x.to(T, mode, saturate)` returns `T`: out-of-range values clamp, and
      NaN gives 0, as in Rust.
   4. `float64` to `float32` needs `nearest`: `x.to(float32, nearest)`.
      `float32` to `float64` is exact and takes no mode.
   5. `x.to(T)` without a mode from a float is an error that lists the
      modes.
9. Printing and text:
   1. `print`, `f'${x}'` and `Text` give the shortest decimal text that
      parses back to the same value (the Ryū property).
   2. A finite integral value keeps `.0`: `1.0`, `-0.0`, `100.0`.
   3. The exponent form `1e21`, `1.5e-7` is used when the decimal exponent
      is below -6 or at least 21, as in JavaScript.
   4. Special values print as `inf`, `-inf` and `NaN`.
   5. `float64.parse(s)` and `float32.parse(s)` return `T | ParseError`;
      they accept the literal forms above, digits with no point or
      exponent (`"42"`), a leading `+` (`"+1.5"`) and exactly `inf`,
      `+inf`, `-inf` and `NaN`, with no `_` separators (S2-15;
      docs/reference.md, "Floats", item 7). The error is
      `ParseError(message: "invalid float", at: n)`, with `n` the byte
      offset where `s` stops fitting the grammar (its length when it ends
      too soon), or `ParseError(message: "float out of range", at: 0)`.
10. Units: `2.5_s` is meant to be a `float64<s>`. Units are built for
    integers only (docs/m27-units.md), so a unit suffix on a float literal
    is an error, ``float literal `2.5_s` has a unit: units on floats are
    not supported yet``.
11. `lsc fmt` keeps each literal as written.

## Tests

1. Programs in tests/programs print their `// expect:` lines for each rule:
   arithmetic with infinities and NaN, `-0.0`, `float32` rounding
   (`0.1.to(float32, nearest)` prints `0.1`), each method, each `math`
   function at a known value, `sortedBy` with NaN and signed zeros, 128-bit
   arithmetic near both limits, each conversion mode and its errors, and
   printing.
2. Printing round-trips: a Rust test prints a fixed set of 10,000
   pseudo-random `float64` and `float32` bit patterns through compiled
   programs and checks that Rust's `parse` gives the same bits, and that
   the digits are no longer than Rust's `{}` output.
3. Programs in tests/errors fail with their `// error:` text, one or more
   per error in the Scope section.

## Implementation notes

1. LLVM `double`, `float`, `i128`; `fdiv` and friends with no fast-math
   flags. `math` functions call libm. Since a later change they are
   runtime/math.lsc's ports of musl on Linux, and since S1-10 on
   macOS too, in place of Apple's libm; the node target runs the same
   ports in src/jsgen-runtime-math.js. Each gives the same bits on every
   target (tests/node_math.rs).
2. Shortest printing lives in the C string runtime (the one M23 generates
   into `src/runtime-strings.ll`), with no new dependency: a Ryū-style or
   Grisu-with-fallback algorithm, or the "try precision 1 to 17 with
   `strtod` round-trip" loop if it passes the round-trip tests. (It is now
   `runtime/numbers.lsc`, in LightScript.)
3. `snprintf` and `strtod` depend on the C locale. No LightScript runtime calls `setlocale`; a linked library that does could change the decimal point, and would need a `uselocale` guard around these calls.
4. Keep the PR under 100 changed files.

## Implemented behavior and choices

1. Decimal exponents accept `e` and `E`, with an optional exponent sign.
   Separators may appear between digits in the integral, fractional, and
   exponent parts. Signs remain unary operators. The formatter retains
   each literal's original spelling. Units on floats are not built, so
   float unit suffixes report `units on floats are not supported yet`.
2. Literal context includes annotations, parameters, returns, collection
   elements, and the other arithmetic operand. Unconstrained literals use
   `float64`; no integer literal implicitly becomes a float. `float32`
   literals round directly from decimal to binary32, without a binary64
   intermediate. Literal underflow may produce a subnormal or signed zero;
   only overflow to infinity is rejected.
3. `math` is an implicit pure builtin namespace, like the existing builtin
   namespaces, and needs no import. A local binding may shadow it.
   `math.pi` and `math.e` take a contextual float width and otherwise use
   `float64`. Math calls preserve their argument width and use the matching
   libm function: runtime/math.lsc's, on every target (implementation
   note 1). A name `math` has no function for is an error that names the
   float method to use, as ``unknown math function `math.sqrt`; it is a
   float method: write `x.sqrt()` ``, or lists the functions. Builtin method/free-function collisions use the existing
   explicit ambiguity diagnostic.
4. `min` and `max` propagate NaN from either operand. For equal signed
   zeros, `min` selects `-0.0` and `max` selects `0.0`. `compare` orders
   every bit pattern by IEEE totalOrder, except that every NaN, whatever
   its sign, signaling/quiet bit and payload, is the positive quiet NaN:
   NaNs are equal to each other and after `inf`.
   Ordinary comparisons retain IEEE unordered-NaN behavior. `bits` and
   `fromBits` preserve the bit pattern natively; a NaN's sign and payload
   are not portable (the CPU picks them, and V8 may make a NaN quiet).
5. Float values implement both `Order` and `Text`. They do not implement
   `Key`, and an `impl Key` struct cannot contain a float field, even with
   custom key methods. Existing generic bounds, derived ordering, boxed
   `Text`, interpolation, and stable `sortedBy` use these implementations.
6. `NotFinite`, `OutOfRange`, and `ParseError` are reserved builtin empty
   error structs. Float-to-integer conversion first applies its rounding
   mode, then checks the rounded result against the integer bounds.
   Nonfinite inputs return `NotFinite`. Saturation clamps infinities,
   clamps finite overflow, and maps NaN to zero. Negative values that
   round to zero fit an unsigned target.
7. Exact float identity conversions and `float32` to `float64` take no
   rounding mode. Redundant modes on these exact conversions are errors.
   `float64` to `float32` requires `nearest` and may overflow to infinity.
   Integer-to-float conversion without a mode uses the stated inclusive
   exact-range thresholds, even for larger individual integers that happen
   to be exactly representable. Numeric aliases work as conversion targets;
   refined integer aliases are rejected for float conversions.
8. Runtime parsing accepts the decimal float grammar without separators,
   plus exactly `inf`, `-inf`, and `NaN`. Finite text may start with `-`,
   but not `+`. Parsing rejects whitespace, plain integer text, incomplete
   fractions/exponents, and numeric overflow. Underflow rounds to a
   subnormal or signed zero. Both exponent letter cases are accepted.
9. Shortest printing uses the permitted precision search: scientific
   `snprintf` with 1–17 significant digits for binary64 or 1–9 for binary32,
   stopping at the first `strtod`/`strtof` bit-for-bit round trip. A final
   pass applies the specified fixed/exponent thresholds. Exponents have
   no plus sign or redundant leading zeros. Fixed integral output keeps
   `.0`; scientific integral output follows the specified `1e21` form.
   The runtime keeps the C locale and the default IEEE rounding mode.
10. Integer tokens carry the full unsigned 128-bit magnitude, including
    nondecimal literals. Range analysis retains four disjoint intervals
    but replaces `i128` bounds with signed magnitudes through `u128::MAX`.
    Larger intermediate bounds become infinity sentinels outside every
    supported type, so they cannot falsely prove safety. The optional
    counted-loop shortcut declines bounds beyond `i128`; ordinary range
    analysis still handles full-width bounds and guards.
11. Integer conversions use 129-bit LLVM intermediates for signed/unsigned
    range checks and saturation. Decimal integer printing uses unsigned
    128-bit division, including the signed minimum. Numeric text uses
    stack scratch and allocates only the final string; parsing uses
    temporary storage from the existing process budget. Generated loads
    and stores state byte alignment where buffers may not align to 16 bytes.
12. The printing test uses a fixed-seed 64-bit linear congruential sequence
    for 10,000 patterns of each float width, plus explicit boundary values.
    Finite values and infinities must recover the same bits; NaNs must print
    `NaN`, since text intentionally discards their payloads. Significant
    decimal digit counts must not exceed Rust's shortest display output.
