---
kind: new
fix: none
pr: 36323
---

# `LSC_COMPILER=lsc` is taken, and means the same as unset

1. What's new. `LSC_COMPILER` takes `lsc`, the compiler's one name:
   a stand-aside is lsc's error (status 1) and a set `LSC_RUST` stops
   lsc, exactly as when the variable is unset or empty.
2. Before, `LSC_COMPILER=lsc` stopped lsc with exit 1 and a line saying
   it is not a mode of lsc's compiler, before any work. Every message
   says `lsc` now (lsc-messages-say-lsc-not-lsc2.md), so it was the
   likely thing to write.
3. What stays. `lsc2` still asks for the raw stand-aside report (its
   line, status 2), as lsc's own children do, and ignores `LSC_RUST`;
   `rust` still stops, since the Rust lsc is gone. Any other value is
   still refused, and the refusal now names `lsc`, `lsc2` or `rust`.
4. What to do. Nothing: only a value that was refused before changes.
