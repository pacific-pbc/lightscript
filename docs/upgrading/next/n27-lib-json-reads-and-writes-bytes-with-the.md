---
n: 27
kind: break
fix: none
pr: lsc/shims-libs
---

# `lib/json` reads and writes `Bytes` with the base64 builtins

From `lsc/shims-libs` (the survey's row 6).

1. What changed. RC3's `lib/json` carried its own copy of
   `lib/base64`'s encoder and strict decoder for typed `Bytes`
   (`typedBase64` and `typedUnbase64`). It now calls `b.base64()` and
   `Bytes.fromBase64(s)`, and still names no dependency.
2. What they see. Nothing: a refused `Bytes` value has the same message,
   at the same byte ("expected base64 (RFC 4648, with `=` padding): ...
   at byte n"). The package's tree hash changed, so each lock that
   records it moves (N29). A vendored copy needs a compiler with the
   builtins (S2-10): an older pin says
   ``unknown method `base64` for `Bytes` ``.
3. Who it hits. Project C and project E, which vendor `lib/json`.
4. What to do. Re-copy it with the pin, and `lsc pkg lock` (N29).
