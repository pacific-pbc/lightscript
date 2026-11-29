# M16: bit operations

The second prerequisite of stage two
(the self-hosted compiler,
N2): instruction encoders mask, combine and shift bits. Tentative syntax;
it can be overruled.

## Why methods, not operators

1. `|` already means a union type and a pipe case; a bitwise `|` in
   expressions would read two ways.
2. LightScript spells arithmetic with an overflow choice as a method,
   `a.add(b, wrap)` (M2), and a less common operation takes more typing
   (the design principle).

## Rules

1. On any integer type, with `b` of the same type as `a`:
   1. `a.bitAnd(b)`, `a.bitOr(b)`, `a.bitXor(b)`;
   2. `a.bitNot()`.
2. `a.shiftLeft(n, MODE)`: `MODE` is `wrap` (bits shifted past the top
   are dropped) or `checked` (yields `T | null`, `null` exactly when
   `a * 2^n` does not fit the type, as for a checked `mul`: so
   `(-1).shiftLeft(1, checked)` is `-2`).
3. `a.shiftRight(n)`: arithmetic for signed types, logical for unsigned.
4. `n` is an integer; a shift by a negative amount, or by at least the
   bit width, yields 0 for `shiftRight` of a nonnegative value and for
   `wrap`, all ones for `shiftRight` of a negative value, and `null` for
   `checked`. There is no trap and no undefined behavior.
5. Result ranges, for the range checker (M2):
   1. `bitAnd` of two nonnegative values is in `0..min(max_a, max_b)`;
   2. `bitOr` and `bitXor` of two nonnegative values are in
      `0..(the next power of two above max(max_a, max_b)) - 1`;
   3. `shiftRight` of a nonnegative value by a known `n` divides the range
      by `2^n`;
   4. anything else is the type's full range.

## Tests

1. tests/programs/bits.lsc: each operation, signed and unsigned, the
   edge shifts, and a mask whose range the checker proves (`uint32 in 0..3`).
2. tests/errors/shift-left-needs-mode.lsc, bit-and-types.lsc.
