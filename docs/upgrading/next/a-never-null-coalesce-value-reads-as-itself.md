---
kind: behaviour
fix: none
pr: 6717
---

# A `?:` whose value is never null gives that value, not a crash or null

1. What changed. In `value ?: fallback`, where `value`'s type is not a
   union, so it is never null, and the fallback adds a type, the whole is
   a union: `s ?: null` of a String is `String | null`, and `s ?: 0` is
   `String | int`. lsc2 put the plain value into that union without
   fitting it, as it does the fallback (compiler/lsc2/lower_typed.lsc,
   `lowerCoalesce`). It now fits it.
2. What they see. Such a program crashed with SIGSEGV, or read the
   wrong member of the union, typically null where the value was
   present. It now gets the value. Every lsc2 before this change has the
   bug; the Rust lsc never had it.
3. Who it hits. A program with such a `?:`. On Nov 13 2026 a scan of
   every `?:` in LightScript main by type found none. A downstream
   project's test_modelrouter_seen crashed under lsc 84ed5e0b. lsc2's checker can
   warn on each such `?:`, which never uses its fallback.
4. What to do. Nothing: the same source now runs as the reference says.
   The `?:` can be dropped, since its fallback never runs.

## Behaviour change

A `?:` whose value is never null, with a fallback of another type, gives
the value (next release; point 1 above). Before, a program built by lsc2
crashed there with SIGSEGV or read null in its place.

Not loud: ☑️ the old code was a miscompile of a program the reference
already defined, so there is nothing the source must change, and a
compile error would reject correct programs; the maintainers' call, Nov
13 2026, on a reviewer's finding.
