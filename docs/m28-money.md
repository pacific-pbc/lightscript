# M28: money

Status, Nov 5 2026: built in lsc and lsc2, on native and node. Money was approved (Sep 28) as the
numbers doc
describes it, an exact count of each currency's minor unit, with the
syntax batch's
literal `100_000.00_usd`. The build's own choices are
in the building-money doc
(☑️ tentative).

A float cannot hold `0.10` exactly, and a plain `int` of cents can be
added to a count of yen. M28 builds money on M27's units: each currency
is a unit of its own, so `Money<usd>` is an exact `int` count of cents
that cannot meet euros, floats, or a step that drops a fraction of a
cent without naming its rounding.

```lsc
fn main[log]():
  price = 19.99_usd
  _ <= log.out(f'${price * 3} ${price.mulRatio(825, 10_000, halfEven)}')
  _ <= log.out(10.00_usd.split(3).map(part => part.text()).join(", "))
  _ <= log.out(f'${price.minor()} ${1234 * 0.01_usd} ${500_jpy}')
```

```output
59.97 usd 1.65 usd
3.34 usd, 3.33 usd, 3.33 usd
1999 12.34 usd 500 jpy
```

## The rules

1. Each ISO 4217 currency with a minor unit is a built-in unit, named by
   its code in lower case: `usd`, `eur`, `gbp`, `jpy`, `kwd`, 165 in all
   (src/currencies.rs and compiler/lsc2/currencies.lsc, which a test
   keeps the same). A currency is its own dimension, so no `.to` turns
   one into another.
2. `Money<usd>` is an `int` (64-bit) count of the currency's minor unit,
   cents for `usd`: at most `92233720368547758.07 usd`. `int<usd>` is an
   error that says `Money<usd>`. `Money<usd, int128>` and a range on
   money are errors that say they are not built yet; an `if` narrows
   money as it narrows any count.
3. A literal has the currency's decimal places, or none: `19.99_usd`,
   `5_usd` (five dollars, `5.00 usd`), `500_jpy`, `1.250_kwd`. The lexer
   turns it into its count, so `5_usd` and `5.00_usd` are both 500 cents.
   `1.5_usd` is an error that says to write `1.50_usd`; `1.005_usd` and
   `5.0_jpy` are errors too. A code is lower case: `5.00_USD` is an
   unknown unit, and the error suggests `usd`.
4. `+`, `-`, unary `-` and the comparisons take one currency on both
   sides, with M2's overflow proofs, so `a + b` is proven or written
   `a.add(b, checked)`. A plain number never takes a currency: write
   `x > 0.00_usd`. Mixed currencies are an error, until `convert` is
   built.
5. `*` takes a plain count, on either side: `price * 3`, `3 * price`.
   Money times money, money times another unit, `/` and `%` are errors,
   since each could leave a fraction of a minor unit, or a meaning, out
   of sight. The `/` error points at `mulRatio` and `split`.
6. `x.mulRatio(n, d, mode)` is `x * n / d`, rounded by `mode`: `halfEven`
   (a tie to the even count, banker's rounding), `halfUp` (a tie away
   from zero), `down` (toward zero) or `up` (away from zero), as Java's
   `RoundingMode` names them. `n` and `d` are `int`s, and the checker
   proves `d` is at least 1, `|n| * d` at most 2^62, and the result fits
   in an `int`. So a percentage, `x.mulRatio(p, 100, halfUp)` with `p` in
   `0..100`, works on any amount.
7. `x.split(n)` gives a list of `n` parts that add up to `x`: each is
   `x / n`, and the first `|x % n|` are one minor unit further from zero.
   `10.00_usd.split(3)` is `[3.34 usd, 3.33 usd, 3.33 usd]`. The checker
   proves `n` is from 1 to 2147483647.
8. `x.minor()` is the plain count, `1999` for `19.99_usd`; `n * 0.01_usd`
   makes money of one. Money has `abs`, `min`, `max`, `clamp`, `add`,
   `sub`, `mul`, `compare`, `equals` and `text` besides. Money never
   wraps, so `add`, `sub`, `mul` and `abs` take `checked` or `saturate`,
   and `.to(int32)` and the other width conversions are errors that say
   to convert `x.minor()`. A `List<Money<usd>>`'s `sum` is proven as
   `+` is, or written `xs.sum(checked)` or `xs.sum(saturate)`; there too
   `wrap` is an error.
9. Money never meets a float: `19.99_usd` where a `float64` is expected
   is an error.
10. Text is the amount with the currency's places, a space and the code:
    `100000.00 usd`, `-0.05 usd`, `500 jpy`, `1.250 kwd`, in lists, maps
    and struct fields too. Money is stored as its count, on native and
    on node.
11. `json.encode<T>` and `json.decode<T>` refuse a type that holds money
    for now, with a help that says to keep `x.minor()` in an `int` field.
    Money will travel as a string, `"100000.00"`.
12. A currency is a built-in unit's name, so `unit cup` is an error that
    says to rename it (the upgrade guide's entry), and a derived `unit`
    built from a currency is an error that says rates of money are not
    built yet.

## How it is built

1. lsc: src/currencies.rs holds the ISO table and the literal rules. The
   lexer turns a currency literal into `Tok::UnitInt` with its count, so
   the parser and the rest of M27 need no new form. `check::units` makes
   each currency a base unit, and `IntTy`'s `Display` shows `Money<usd>`.
   `check::money` holds the operators' rules, the method gate, and
   `mulRatio`, `split` and `minor`, which resolve to `Method::MoneyMulRatio`,
   `MoneySplit` and `MoneyMinor`. codegen/money.rs writes the text and
   the two methods in 64-bit words, with no 128-bit division on any
   target; node's `$moneyText`, `$mulRatio` and `$moneySplit` compute the
   same in BigInt.
2. lsc2: compiler/lsc2/currencies.lsc is its copy of the table. The lexer
   reads money literals beside unit literals, measures.lsc adds the
   currencies as base units, and unit_typing.lsc holds the rules beside
   lsc's. lower_typed.lsc lowers `mulRatio` and `split`, and
   lower_strings.lsc and js_gen.lsc write money's text.
3. tests/programs/m28-money.lsc runs on native and node, and each
   tests/errors/money-*.lsc holds one error, in lsc and lsc2.

## Not built yet

These follow the building-money design.

1. `Money<C, int128>`, for totals past 92 quadrillion dollars.
2. `x.convert(rate, mode)`, between currencies.
3. JSON, with money as a string.
4. Range types on money, `Money<usd> in 0.00_usd..100.00_usd`.
5. Currencies in `unit` declarations, for rates such as
   `unit UsdPerHour = usd / h`.
6. A text form for people, with separators and symbols, per locale.
7. `mulRatio(n, d, mode, checked)`, for a ratio the checker cannot
   prove fits.
8. Functions generic over the currency, and a currency chosen at run
   time.
9. Parsing text into money.
10. Prices finer than the minor unit, such as fuel at $3.459.
11. Codes with no minor unit, such as `xau` and `xdr`.
12. On node, an `is` test inside `Money<usd> | Money<eur>` or
    `Money<usd> | int` is a compile error ("share one JS
    representation"): both members are one JS number. Native runs it.
