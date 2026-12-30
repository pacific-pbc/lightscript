---
kind: behaviour
fix: none
pr: 40816
---

# Coverage excludes generated named-case Text bodies

1. Native execution coverage no longer inventories the compiler-generated
   `Text.text` bodies for named-case holders. Written functions named `text`,
   uncalled source statements, and explicit source `if`/`while` outcomes remain
   in the inventory, including sources compiled into shared runtime units.
2. Executing a generated holder method cannot increment a genuine source
   counter at an identical source coordinate. Coverage totals may change for
   programs declaring named cases. Previously emitted artifacts are unchanged;
   measure again with the containing release rather than correcting old raw
   artifacts by subtraction.

## Behaviour change

Native source coverage excludes generated named-case holder identities and hits.

Not loud: ☑️ This fixes coverage artifact attribution, not accepted source or
program semantics; no compile error can distinguish a previously emitted bad
coverage denominator. Deterministic inventory and emitted-code regressions cover
both generated exclusion and preservation of genuine source zeros.
