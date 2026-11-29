---
kind: new
fix: lsc fix
pr: 20889
---

# `mut` written in a type says where it goes, and `lsc fix` moves it (`mut-before-name`)

1. What changed. `mut` written at the start of a declared name's type,
   as `fn deposit(account: mut Account)`, a struct field `items: mut
   List<int>` or a local `let xs: mut List<int> = []`, said "`mut` is a
   keyword, not a name: rename it", which is wrong: nothing was named
   `mut`. It now says "`mut` goes before the parameter's name: write `mut
   account: Account`" (or the field's, the binding's or the state's), and
   `lsc fix` moves it there: `let xs: mut T` becomes `let mut xs: T`, and
   `mut xs: mut T` loses the second `mut`. A return type's `mut`, a type
   argument's (`List<mut int>`) and `for mut x in xs:` (or `for let`) get
   errors of their own that say what to write, which `lsc fix` leaves,
   since what was meant decides it.
2. What they see. The new error, with the help line "`lsc fix <file>`
   makes this edit" where it applies; `lsc fix` reports the rule
   `mut-before-name`.
3. Who it hits. Nobody's working program: each file it changes failed to
   parse.
4. What to do. Run `lsc fix <file>` where the error says `mut` goes before
   the name. A caller of a `mut` parameter passes its argument as
   `f(mut x)`; the checker says so where it is missing.
