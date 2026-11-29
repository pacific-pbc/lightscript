---
n: 8
kind: break
fix: lsc fix
pr: lsc/stdlib-numbers-more
---

# Numbers and seeded random numbers (S2-15)

Branch `lsc/stdlib-numbers-more` (docs/reference.md, "Floats", items 6
and 7, "Integers", items 6 to 12, "Random numbers and secrets", items 6
to 8).

1. What changed.
   1. `float64.parse(s)` and `float32.parse(s)` take text with no point
      and no exponent, and a leading `+`, as `int.parse` does: `"42"` is
      42.0, `"+1.5"` is 1.5 and `"+inf"` is infinity. The value is still
      the nearest float, the same on every target. `"1."`, `".5"`,
      `" 1"` and `"1_000"` are still "invalid float".
      1. With the new grammar the call takes a new name, so that code
         written for the old one stops compiling: `float64.fromText(s)`
         and `float32.fromText(s)`, as `float64.fromBits(n)` is named.
         `float64.parse` and `float32.parse` are a compile error,
         "`float64.parse` is now `float64.fromText`", whose help says what
         reads differently (tests/help/float-parse-from-text.lsc), and
         `lsc fix` rewrites them.
   2. Integers gain the methods `x.pow(n)`, `x.remEuclid(d)`,
      `x.clamp(lo, hi)`, `x.countOnes()`, `x.leadingZeros()` and
      `x.trailingZeros()`, and each integer type the constants `min` and
      `max` (`int64.max`, `uint8.min`). Float types gain `max`,
      `minPositive`, `epsilon`, `infinity` and `nan` (`lsc doc integers`,
      `lsc doc floats`).
   3. `random.seeded(seed)` gives the new type `Rng`: after
      `mut rng = random.seeded(42)`, `now rng.int(lo, hi)`,
      `now rng.float()`, `now rng.bytes(n)` and `now rng.shuffle(mut xs)`
      give the same numbers for a seed on every target and in every later
      release (`lsc doc random`).
2. What they see:

   ```
   input    RC3                     S2-15
   "42"     invalid float at 2      42.0
   "+1.5"   invalid float at 0      1.5
   "+inf"   invalid float at 0      inf
   "1."     invalid float at 2      invalid float at 2
   ```

   Code that calls `float64.parse` or `float32.parse` stops compiling
   (point 1.1.1), so no program reads the new values unchanged. Code
   that compiled meets two more errors, each of which `lsc fix` repairs:
   a method call that a program's own function of a new method's name
   takes, which it writes as a plain call (N4), and a program's own
   `Rng`, which it renames `MyRng`
   (docs/upgrading/next/builtin-names-reserved.md). `int64.max` and the
   other constants, and `random.seeded`, were errors before.
3. Who it hits. One consumer file changes what it does. Project P's
   subway check file parses `"0"` for
   a missing field, which was a `ParseError` and is now 0.0. The other
   `float64.parse` calls of projects C, E, F, N, P, Q,
   S and T pass text with a point, or add
   `".0"` to text that has none (the vendored `lib/json/doc.lsc`,
   project E's `parseNumber`, project P's `mecheng` checks), so they get
   the same values. None declares a function of a new method's name or an
   `Rng`; project Z's two `struct Rng` are renamed
   (docs/upgrading/next/builtin-names-reserved.md, point 4). Every
   `float64.parse` call stops compiling until `lsc fix` renames it:
   project P on 24 lines, project F 4 and project N 1 in the Nov 5 checkouts, and
   the vendored lsc/json and lsc/flags.
4. What to do. Run `lsc fix`. It rewrites each call to
   `float64.fromText` or `float32.fromText` and prints a warning at each:
   ``main.lsc:5:14: warning: `float64.parse` is now `float64.fromText`,
   which reads "42" and "+1.5" as numbers where `float64.parse` gave a
   `ParseError`: where this code counted on that error, test the text
   first``. Read each call it names. In project P's subway check file, test for the
   missing field itself rather than count on a `ParseError` for `"0"`. A
   test that expects the call to refuse digits with no point, or a `+`,
   needs the new result. The `".0"` workarounds can go. The vendored
   lsc/json and lsc/flags call `float64.fromText`: re-copy them (N15).
