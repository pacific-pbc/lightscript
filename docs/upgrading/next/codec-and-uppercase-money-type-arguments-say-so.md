---
kind: new
fix: none
pr: 21754
---

# `codec<T>()` without `json.`, and `Money<USD>(...)`, get the help their lowercase and `decode` forms get

1. What changed. `codec<Config>()`, with no module before it, was the
   error for type arguments written at a call, and `json.codec<Config>`,
   with no `()`, the chain error "comparison operators cannot be chained;
   use `and`". They now get the errors `decode<Config>(text)` and
   `json.decode<Config>` get, written for `codec`, which takes no
   argument. `Money<USD>(500)`, with the currency in capitals, was the
   type-arguments error, whose help and `lsc fix` rule
   (`typed-construction`) wrote `x: Money<USD> = Money(...)`, which does
   not check. It now gets the error `Money<usd>(500)` gets, and its help
   writes the lowercase currency, as `n * 0.01_usd`; `lsc fix` no longer
   rewrites a `Money<...>(...)` call.
2. What they see. "`codec<...>` needs lsc/json's module name: write
   `json.codec<T>()` after `import lsc/json`, as in
   `json.codec<Config>()`"; "`json.codec<...>` is a call: write
   `json.codec<T>()`, as in `json.codec<Config>()`"; and "`Money<USD>` is
   money's type, not a value or a constructor", whose help ends "a
   currency is lowercase: `usd`, not `USD`".
3. Who it hits. Nobody's working program: each file it touches failed to
   parse.
4. What to do. Write what the help shows.
