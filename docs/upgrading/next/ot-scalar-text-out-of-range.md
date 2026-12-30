---
kind: behaviour
fix: none
pr: 40924
---

# `ot.scalarText` returns `""` for all values past U+10FFFF instead of wrapping high bits

`lib/ot/units.lsc`'s `scalarText` now delegates to the built-in
`int.codePointText()`, which rejects every negative integer, surrogate
(U+D800 to U+DFFF) and value past U+10FFFF with `OutOfRange`.

1. What changed. `ot.scalarText(code)` previously converted `code` to
   `uint32` and truncated `(code >> 18) | 0xF0` to `uint8`, so some
   values past U+10FFFF whose wrapped bytes happened to form a valid
   four-byte UTF-8 sequence (such as `0x04010000`, which decoded as
   U+10000) returned a non-empty character instead of `""`. It now calls
   `code.codePointText() catch ""` and returns `""` for every value
   outside valid Unicode scalars (`0..0xD7FF` and `0xE000..0x10FFFF`).
2. What they see. `ot.scalarText(0x04010000)` now returns `""` instead
   of `"\u{10000}"`. Valid Unicode scalar inputs are unchanged.
3. Who it hits. Only callers passing an integer greater than
   `0x10FFFF` to `ot.scalarText` and relying on wrapped high-byte
   output; a search of this repository finds none.
4. What to do. Pass only valid Unicode scalar values (`0..0xD7FF`,
   `0xE000..0x10FFFF`), or call `code.codePointText()` directly when
   you want `OutOfRange` rather than `""`.

## Behaviour change

`ot.scalarText` now returns `""` for every integer past U+10FFFF
(including values such as `0x04010000` whose high byte previously
wrapped into a valid four-byte UTF-8 sequence).

Not loud: ☑️ `ot.scalarText` takes an ordinary `int` at run time and
invalid values past U+10FFFF cannot be caught by a compile error.
