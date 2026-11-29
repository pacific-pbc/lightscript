---
kind: new
fix: lsc fix
pr: 29896
---

# A list bound as Python unpacks it is read by index after its length check

A split's parts bound to names, `name, ms, outcome = parts` (written
`(name, ms, outcome) = parts` after `lsc fix`'s `tuple-parens`), is an
error, "tuple destructuring needs a tuple", because `parts` is a `List`.
Where an exact length check stands before it in the same block, `if
parts.length() != 3:` with a body that ends in `return`, `continue` or
`break` and as many names as the `3`, or the bind is in the block of `if
parts.length() == 3:`, the error's help says `lsc fix` makes the edit
(rule `list-unpack-guarded`): the bind becomes `name = parts[0]`, `ms =
parts[1]`, `outcome = parts[2]`, and the checker proves each index from the
check. A bind with no such check, a `<`, `<=`, `>` or `>=` check, another
count, a `_` or nested pattern, a `let` or `mut` bind, or a right side that
is not a plain name keeps its error and its file, as does one where `parts`
is changed between the check and the bind.
