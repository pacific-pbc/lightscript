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
   says `lsc` now (docs/upgrading/next/lsc-messages-say-lsc-not-lsc2.md), so it was the
   likely thing to write.
3. What stays. `rust` still stops, since the Rust lsc is gone. Any other
   value is still refused, and the refusal names `lsc` or `rust`
   (`LSC_COMPILER=lsc2` is dropped in this release; `LSC_FRONT_DOOR=off`
   now asks for the raw stand-aside report, as lsc's own children do:
   docs/upgrading/next/lsc-compiler-drops-lsc2.md).
4. What to do. Nothing: only a value that was refused before changes.
