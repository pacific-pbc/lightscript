---
kind: break
fix: none
pr: 40851
---

# `LSC_COMPILER=lsc2` is dropped; use `LSC_FRONT_DOOR=off`

1. What changed. `LSC_COMPILER` no longer accepts `lsc2`, the compiler's
   old name that acted as a temporary alias for `LSC_FRONT_DOOR=off`
   (docs/upgrading/next/the-old-name-lsc2-leaves-lsc-update-and-release-for.md).
   Setting `LSC_COMPILER=lsc2` now stops `lsc` before any work with exit 1
   and `error: LSC_COMPILER=lsc2 is not a mode of lsc's compiler: write
   lsc or rust, or leave it unset for lsc, where a stand-aside is an
   error`.
2. What stays. `LSC_FRONT_DOOR=off` turns off the front door (running in
   the same process with no build server and printing raw stand-aside
   reports with status 2); `LSC_COMPILER=lsc` remains the same as unset;
   `LSC_COMPILER=rust` and a set `LSC_RUST` still stop with status 2.
3. Who it hits. Any script or runner that still sets `LSC_COMPILER=lsc2`.
4. What to do. Replace `LSC_COMPILER=lsc2` with `LSC_FRONT_DOOR=off`, or
   unset `LSC_COMPILER` when the front door is wanted.
