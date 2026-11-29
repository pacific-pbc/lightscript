---
kind: behaviour
fix: none
pr: 1185
---

# `x ?: y` keeps an error that `x` holds in programs lsc2 builds natively

1. What changed. `?:` replaces only `null`: lsc's builds, lsc2's node
   builds and both checkers always did so, and the type of `x ?: y`
   always kept `x`'s error members. lsc2's native code took an error
   struct in `x` for `null` too and gave `y`. It now keeps the error, as
   the type says.
2. Who it hits. Programs that lsc2 built natively before this fix,
   lsc2 built by lsc2 (the compiler that ships as `lsc`) among them,
   where `x`'s type holds an error struct, as `xs.get(i)` on a
   `List<E>` of an `error struct E` does. lsc2 itself was one: its
   checker's `reported` takes the first of its sorted diagnostics with
   `sorted.get(0) ?: return null`, so lsc2 built by lsc2 dropped every
   bounds and overflow proof error and dead type test it recorded, and
   accepted 45 tests/errors programs that lsc refuses.
   tests/compiler_lsc2_compare.rs now checks each tests/errors program
   with lsc2 built by lsc2 as well.
3. What to do. Nothing for code that meant `?:` as its type says. Where
   `y` should stand in for an error too, test for the error first
   (`if v is E:`) and use `y` there. Where the error should go to the
   caller, pass it up with `!`.

## Behaviour change

`x ?: y` keeps an error that `x` holds in a program lsc2 builds natively:
lsc2 took an error struct in `x` for `null` and gave `y`, where
lsc's builds, lsc2's node builds and both checkers replace only `null`.
A program built by lsc2 before this fix that took `y` where `x` held an
error now gets the error, as it does when lsc builds it.

Not loud: ☑️ the source and both checkers already meant this, and
lsc's builds did it; only lsc2's native code differed, so the fix makes
lsc2's builds do what the program says, which no compile error can ask
for (Nov 6).
