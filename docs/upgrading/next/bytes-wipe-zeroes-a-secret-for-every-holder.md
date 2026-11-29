---
kind: new
fix: none
pr: 27014
---

# `now b.wipe()` zeroes a secret for every holder of it

From a review follow-up.

1. What changed. `Bytes` has a new built-in method, `now b.wipe()`,
   which gives `null | InvalidError`. It zeroes the storage `b` points
   at, all of its capacity, with volatile stores that no optimisation
   removes, so every holder of that storage reads zeros after: another
   binding, a struct's field, an argument, a value sent on a channel.
   It takes a `mut` binding, or a field of one, as each change does.
   A slice or any other new Bytes is storage of its own, which it does
   not reach. Natively, a String that shares the storage reads NUL
   bytes after, and a literal's or a constant's bytes, which are static,
   give an `InvalidError` with nothing written; on node the wipe never
   refuses (docs/reference.md, "Bytes", item 8).
2. lsc/tls and lsc/tls_client zero their secrets with it. Their own
   `wipe`, a `setBytes` of zeros, reached the storage only where one
   value held it, so a key that a struct or another binding also held
   stayed in memory. lsc/tls's key schedule now zeroes HKDF-Expand's
   blocks and the buffer it slices its output from, its intermediate
   secrets and a Finished key; lsc/tls_client the (EC)DHE shared
   secret.
3. lsc/tls_client's `connect` takes `keys: k`, a `Keys` from `keys()`,
   and holds every secret it makes there too; `wipeKeys(k)` zeroes them.
   A task that `within` stops runs none of its own wipes, so lsc/https's
   `connect` and `fetch` now pass one and zero it after a stop, and
   `fetch` after every exchange: a fetch that times out no longer leaves
   its TLS keys in memory.
4. Who it hits. Code that called nothing by that name compiles and runs
   as before. A program with its own function `wipe` that takes `Bytes`
   and calls it as `b.wipe()` gets the error every built-in method gives
   there (docs/upgrading/next/builtin-methods-win.md): call yours as
   `wipe(b)`, or rename it. A plain call `wipe(mut b)`, as lsc/tls_client
   and tests/programs/field-taken-out.lsc wrote theirs, is unchanged.
5. What to do. To zero a secret in `Bytes`, bind it `mut` and call
   `now key.wipe()`, then `!` or `_ =` for the `InvalidError`. Wipe a
   slice's source yourself before you drop it.
