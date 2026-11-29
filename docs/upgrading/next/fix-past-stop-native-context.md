---
kind: behaviour
fix: none
pr: 28551
---

# Source-level fixes past a stop use the native module's names

1. When loading a program stops before `lsc fix` reaches its full rewrite
   pass, source-level tuple destructuring fixes now choose names using
   only the native module's sources. JS, DOM and Node variant files no
   longer reserve names or prevent a rewrite because they do not lex.
2. Native variant declarations still reserve names, matching the full
   fix pass. All target-marked files remain read-only on this fallback
   route; this change does not enable fixing variant files.

## Behaviour change

After a load error, `lsc fix` can choose a shorter tuple-part name, or
make a rewrite it previously left alone, when non-native variants are
present. The original load error and failure status remain.

Not loud: ☑️ This changes a source-rewriting command after an existing
load error, not the behaviour of a program that compiles unchanged.
The regression is covered by
`tests/closure_tuple_parts_fix.rs`'s
`lsc_fix_past_stop_uses_only_native_variant_collision_context`.
