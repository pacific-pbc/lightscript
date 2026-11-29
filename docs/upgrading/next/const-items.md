---
kind: new
fix: none
pr: 1040
---

# `const name = value` at the top level of a file

`const name = value` at the top level of a file: a value known when the
program builds, which goes wherever a literal goes, a range type's bound
and a channel's capacity too. `pub const` shares it, as `config.limit`.
Constant names are snake_case (a warning otherwise). `lsc doc values`
has the rules. A `const` in a function's body is the error ``a `const`
goes at the top level of a file, not in a function``.
