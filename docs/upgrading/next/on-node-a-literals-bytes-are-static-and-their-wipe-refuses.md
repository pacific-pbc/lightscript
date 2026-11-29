---
kind: behaviour
fix: none
pr: 35332
---

# On node, a string literal's bytes are static: every read shares them, and their wipe refuses, as natively

1. What changed. On `--target node` (and the dom target), `"key".bytes()`
   builds the literal's bytes once a run and every later read gives the
   same value, as native's static storage does. `now b.wipe()` of such a
   value, or of a `truncate` or `clear` of it, writes nothing and gives
   native's `InvalidError("Bytes.wipe: these bytes are a literal's or a
   constant's, whose storage is static and holds no secret")`. It used to
   zero the array and give `null` on node. The wipe of every other value
   is unchanged.
2. What they see. On node, `mut b = "key".bytes()` then `r = now b.wipe()`
   gives an `InvalidError` in `r`, and `b.hex()` is still `6b6579`, as
   natively.
3. Who it hits. A node program that wipes a literal's bytes and checks the
   result for `null`, or expects zeros after: a search of this repo finds
   only tests/programs/bytes-wipe.lsc, which drops the result. A literal
   holds no secret, so no wipe of a secret changes.
4. What to do. Nothing for a program that wipes secrets it read or built
   (those are never a literal's bytes). A program that relied on zeros
   from a literal's wipe builds its own copy first, as `Bytes(...)` or
   `.slice(0)`.

## Behaviour change

On node, a string literal's `bytes()` is one value per run, and its wipe
gives native's `InvalidError` and leaves the bytes as they were. Before,
it zeroed them and gave `null`.

Not loud: ☑️ it is a run-time answer of `wipe`, which no compile error can
see, and the result is the one native always gave.
