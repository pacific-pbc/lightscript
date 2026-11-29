---
kind: break
fix: none
pr: 29027
---

# `@wire(floats: serde)` is gone: call `json.serdeNumber`

The struct label `@wire(floats: serde)`, added on Nov 26, had
no user, so it is removed. A struct that says it now gets a compile error
that says so and names `json.serdeNumber`
([wire-floats-removed.lsc](../../../tests/errors/wire-floats-removed.lsc)). A typed encode writes every float with
`json.number`'s text (`2`, not `2.0`), which every JSON reader reads as
the same number. Where a reader compares bytes with a Rust program's
output, write that float with `json.serdeNumber(f)`, which gives
serde_json's text (`2.0`, `1e16`, `1e-7`).
