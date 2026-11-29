---
kind: break
fix: none
pr: 1182
---

# `lsc msl` is dropped: Metal shader text needs the last Rust release

From `lsc/ship-commands-msl`. It comes with the release that ships
lsc2, the self-hosted compiler, as `lsc` (N43).

1. What changed. `lsc msl <source>...` printed the Metal Shading
   Language of each `gpu fn` kernel (docs/g1-gpu.md). lsc2 checks
   kernels and builds them for the CPU, as lsc does, but has no writer of
   Metal shader text yet; that comes with the GPU work. So from R-day
   `lsc msl`, with any arguments, prints one line on standard error and
   exits 2. `lsc check` and `lsc build` of a program with kernels are
   unchanged.
2. What they see:

   ```
   `lsc msl` is not in this lsc yet: Metal shader text for `gpu fn` kernels needs lsc's last Rust release for now
   ```

3. Who it hits. No one we know of: a search of four downstream projects
   and project S on the Mac (Nov 5) found no `lsc msl`.
   In this repo only tests/g1_gpu.rs runs it, and its two `msl` tests
   are on the coverage map with no replacement
   until the GPU work.
4. What to do. Print the shader text with lsc's last Rust release, the
   one before R-day: keep that `lsc` beside the new one for this step
   only. Nothing else changes.
