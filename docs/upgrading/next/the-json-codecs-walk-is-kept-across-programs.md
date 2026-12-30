---
kind: new
fix: none
pr: 40624
---

# The JSON codecs' walk is kept across programs in one cache home

1. What changed. A build whose JSON codecs are the same text as another program's build in the same cache home, and whose walk of them reads the same inputs, takes that build's kept walk of the codecs instead of walking them again. This happens only where the closure store is on (`LSC_CHECK_CLOSURE_STORE`) and `LSC_LINK_ACROSS` is `closure`, the default. The walk is kept by its content, keyed by everything it reads, and is kept after a closure hit too. In a second program of a CI run whose codecs match, the codecs' link takes about 0.5 s instead of 2.1 s. The output is byte-for-byte what a build without the store makes.
2. The switch. `LSC_CODEC_WALK_ACROSS`:
   - `on` is the default;
   - `off` keeps the walk by the program's path, as before;
   - `verify` takes the walk, walks again, and fails with `LSC_CLOSURE_MISMATCH` (exit status 6) where the two differ.

   `LSC_LINK_ACROSS=off` turns it off too, as does building without a closure store.
3. What you do. Nothing. If a build ever prints `LSC_CLOSURE_MISMATCH` naming `lsc/json#codecs`, build with `LSC_CODEC_WALK_ACROSS=off` and report it to the compiler's owner.
