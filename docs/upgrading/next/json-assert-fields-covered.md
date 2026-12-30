---
kind: new
fix: none
pr: 40782
---

# Explicit compile-time field-name coverage for JSON models

1. **What changed.** `json.assertFieldsCovered<Source, Projection>()` checks at
   compilation that two separately declared JSON object structs cover every
   direct source JSON field. Nullable/defaulted additions count; projection
   metadata is allowed. Both sides must be closed object structs (no arrays or
   `@extra`). Prefer sharing a declaration when possible. This checks names, not
   field types, nested schemas or conversion code. See
   [typed JSON](../../l1-json.md#an-explicit-field-coverage-relationship-dec-14-2026).
2. **What they see.** ☑️ Additive opt-in API: existing programs have no new error
   or migration. A new assertion with missing fields fails compilation and names
   them, even in an uncalled function. Add the fields with their source JSON
   names or share the type.
