---
kind: new
fix: lsc fix
pr: 16172
---

# `lsc fix` takes the types out of a closure's parameters (`closure-param-types`)

1. What changed. A closure written with typed parameters, `(k: int) => k
   + 1`, or a typed return, `(w: String) -> int: w.length()`, was a parse
   error ("expected `)`, found `:`") whose help said a closure's
   parameters take no types. `lsc fix` now writes it without them: `(k)
   => k + 1` and `(w) => w.length()`. The checker infers each parameter's
   type from the call, so a type that was wrong is a check error at the
   closure.
2. What they see. The same parse error, whose help now adds "where these
   parentheses are a closure's, `lsc fix <file>` takes the types out"
   where the rule can write the edit (not for a function type's named
   parameters, a return type before a `,`, a default value, or other
   parentheses); `lsc fix` reports the rule `closure-param-types`.
3. Who it hits. Nobody's working program: each file it changes failed to
   parse.
4. What to do. Run `lsc fix <file>`.
