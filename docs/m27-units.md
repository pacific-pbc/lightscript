# M27: units of measure

Status, Nov 5 2026: built for integers in the Rust lsc and lsc, on native and
node. Units on floats come in a follow-up. The design is
the units design, as it was gaveled, and the build's own choices are
the units build design
(tentative).

A count of bytes and a count of milliseconds are both `int`, so nothing
stops a program from adding them, or from passing megabytes where
mebibytes were meant. M27 puts the unit in the type: `3_mb` is an
`int<mb>`, and `3_mb + 4_ms` does not compile.

```lsc
unit chicken
unit MegabyteChicken = mb * chicken

fn main[log]():
  size = 3_mb
  log(f'${size} ${size * 4_chicken} ${64_mb.to(mib, round)}')
  log(f'${1500_ms.to(s, truncate)} ${2_s.to(ms)} ${size / 1_mb}')
```

```output
3 mb 12 MegabyteChicken 61 mib
1 s 2000 ms 3
```

## The rules

1. A literal takes a unit after `_` and a letter: `3_mb`, `250_ms`,
   `1_000_b`. Hex, octal and binary literals take none, so `0xff_fb`
   keeps its meaning. A letter after `_` always starts a unit, so `3_egg`
   is an `int<egg>`, not an exponent.
2. A type takes one unit: `int<ms>`, `uint32<b>`, `int<ms> in 0..60_000`.
   A range's bounds are plain numbers.
3. The built-in units are bytes, `b`, `kb`, `mb`, `gb` (powers of 1000)
   and `kib`, `mib`, `gib` (powers of 1024), and time, `ns`, `us`, `ms`,
   `s`, `min` and `h`.
4. A top-level `unit chicken` declares a base unit, and
   `unit MibPerSecond = mib / s` a derived one, with `*`, `/` and
   parentheses. A declaration holds in the whole program, and is the only
   one of its name: a second `unit chicken`, in any module or package, is
   an error, as is a built-in unit's name. A product has one name too:
   `unit Speed = mb / s` beside `unit Rate = mb / s` is an error, so a type
   shows the same name whatever order the modules come in. `unit` is a
   word only at the start of a top-level line.
5. `+`, `-`, `%` and the comparisons take one unit on both sides; `%` also
   takes a plain right side. A plain number never takes a unit from its
   context: `d > 0` is an error that says to write `d > 0_ms`. A list's
   elements and the two sides of `?:` and of `catch` take one unit too:
   `[1, 2_mb]` is an error that says to write `1_mb`, or to write the
   list's type, as in `List<int | int<mb>>`, when it holds both.
6. `*` and `/` combine units. A plain side scales: `3_mb * 4` is `12 mb`,
   and `12_mb / 3_mb` is the plain `4`. Otherwise the product must be a
   unit, built in or declared, compared by its base units, so
   `120_mib / 4_MibPerSecond` is `30 s` with nothing more declared. Where
   no unit names it, the error says which line to add:
   `unit MbChicken = mb * chicken`.
7. `x.to(u)` converts within one dimension. To a finer unit it
   multiplies, so the checker proves it fits or the call names `wrap`,
   `saturate` or `checked`. To a coarser unit it divides, and names
   `truncate`, `round` (half away from zero), `floor` or `ceil`.
   `mb` to `mib`, a factor of 15625 / 16384, names a rounding too.
8. `.to(int32)` and the other width conversions keep the unit. A unit goes
   on by multiplying, `n * 1_mb`, and comes off by dividing, `x / 1_mb`.
9. A value with a unit has the methods that keep its meaning: `to`,
   `abs`, `min`, `max`, `clamp`, `add`, `sub`, `mul`, `text`, `compare`
   and `equals`. For the others, such as `pow` or `bitAnd`, take the plain
   count first.
10. Units are checked and erased: an `int<mb>` is stored as its count, on
    native and on node. Only text reads the unit: `print`, `.text()` and
    `${x}` write `3 mb`, in lists, maps and struct fields too.

## How it is built

1. lsc: the lexer reads a unit literal as `Tok::UnitInt`, and the parser
   makes `ExprKind::UnitInt` and `Program.units`. `check::units` keeps the
   program's units, each a product of base units with powers, named by
   its one declaration. `IntTy` carries a `UnitId`, so every place that
   compares integer types compares units too.
   `check::unit_ops` holds the operators' rules and `x.to(u)`, which
   resolves to `Method::UnitScale`; codegen/units.rs and jsgen's
   `unit_scale` compute it in 256-bit and BigInt arithmetic.
2. lsc: the lexer and parser make a `unit-int` token and node, as the Rust lsc
   does. compiler/lsc/measures.lsc keeps the units, and
   unit_typing.lsc the rules, beside the Rust lsc's; a `TypeInfo` holds its unit's
   name. lower_typed.lsc lowers a conversion, and lower_strings.lsc and
   js_gen.lsc write the unit in text.
3. tests/programs/m27-units.lsc runs on native and node, and each
   tests/errors/units-*.lsc holds one error, in the Rust lsc and lsc.

## Not built yet

1. Units on floats: `2.5_s` and `float64<s>` are errors that say units
   on floats are not supported yet.
2. Units from a package that a module imports by name.
3. Unit types in the capability APIs, such as `clock.sleep(250_ms)`.
   Queued item A4 renames the `*_ms` labels and changes them then.
4. Units on `Bytes.length()` and the other built-in counts.
5. Money, which builds on this, is M28: docs/m28-money.md.
