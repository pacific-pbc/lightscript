---
kind: break
fix: lsc fix
pr: 41536
---

# Declared waits checks follow custom equality on non-Key structs

1. What changed. With `LSC_WAITS_DECLARED_ONLY=on` or `verify`, a
   non-`waits` function now rejects `==`, `!=`, pipe comparison arms
   (`| ==` and `| !=`), `List.contains`, or `List.indexOf` when it invokes
   a custom `equals` that declares
   `waits`. This also follows structural equality through nested structs,
   generic struct fields, tuples, Lists, Maps, and concrete callers of
   generic equality helpers. A struct need not
   declare `impl Key` for its signature-compatible `equals` to be used.
2. Service field initializers reject these waits in every mode, including
   through initializer helpers. Constructors cannot wait. Pure custom
   equality remains accepted, and a pure custom `equals` does not inspect
   its fields implicitly. A method named `equals` with an incompatible
   signature is not selected by structural equality.
3. What to do. Keep service initialization pure, or perform the waiting
   work after construction. Outside initializers, mark the caller
   `waits` where appropriate, or make the equality method non-waiting.
   Legacy `off` mode retains its existing function annotation behavior.
   `lsc fix --waits <path>` can add the missing function annotations,
   including on concrete callers of generic equality helpers. Moving
   waiting work out of service initializers remains a manual design
   decision; the fixer does not move work across construction.
