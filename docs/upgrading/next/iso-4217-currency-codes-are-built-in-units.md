---
kind: break
fix: none
pr: 1143
---

# ISO 4217 currency codes are built-in units (M28, money)

On main from `lsc/lane7-money`.

1. What changed. M28 adds money: `19.99_usd` is a `Money<usd>`, an
   exact `int` count of cents (docs/m28-money.md). Each ISO 4217
   currency with a minor unit is a built-in unit named by its code in
   lower case, 165 in all, so `usd`, `eur`, `jpy` and also `cup`
   (the Cuban peso), `all` (the lek), `top` (the pa'anga) and `mop` are
   built-in unit names. A program's own `unit cup` (M27) is now an
   error, as any built-in unit's name is, and so is a derived `unit`
   built from a currency. `Money` is a built-in name, which a
   program's own top-level item may not take: `lsc fix` renames one
   `MyMoney` (docs/upgrading/next/builtin-names-reserved.md).
2. What they see:

   ```
   error: `cup` is a built-in unit; give yours another name
   ```

3. Who it hits. Only a program that declared a `unit` named as a
   currency since M27. A search of the `.lsc` files in the downstream
   projects' checkouts (Nov 5) finds no `unit` declaration and no type
   named `Money`; `Money` is only in strings, and names such as
   `st54_all` are identifiers, which the lexer leaves alone.
4. What to do. Rename the unit, as in `unit cups` or `unit Cup`, with its
   literals: `3_cup` becomes `3_cups`. `lsc fix` does not do this yet.
