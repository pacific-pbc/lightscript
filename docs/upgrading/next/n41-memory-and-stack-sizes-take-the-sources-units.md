---
n: 41
kind: break
fix: lsc fix
pr: lsc/lane7-sizes
---

# `--memory` and `--stack` sizes take the source's units: `64_mib`, not `64mb`

On main from `lsc/lane7-sizes`.

1. What changed. A `--memory` or `--stack` size is written as the source
   writes a number with a byte unit ("mb and mib for sure"): `64_mib` is
   64 x 2^20 bytes and `64_mb` is 64,000,000. The units are `kib`, `mib`
   and `gib` (2^10, 2^20, 2^30 bytes), `kb`, `mb` and `gb` (10^3, 10^6,
   10^9) and `b`; a bare number is bytes, and `_` may separate digits,
   as in `1_000_mb`. Before, `64mb` meant 64 MiB. So that no build gets
   a budget about 4.9% smaller with no word, the old spelling, digits
   then `b`, `kb`, `mb` or `gb` in any case, is an error in `lsc build`,
   `lsc run` and lsc2 that says what to write. It holds for a script's
   `#!` line too, and `lsc build --help` now writes its example
   `--memory=64_mib` and its `--stack` default `16_mib` so.
2. What they see:

   ```
   invalid memory size `64mb`: write `64_mib`, the size it meant; a size takes the source's units now, where `mb` is 10^6 bytes and `mib` is 2^20 (`lsc fix` rewrites a script's `#!` line)
   ```

3. Who it hits. A search of the consumers' checkouts (three
   projects, Nov 5) for
   `--memory` or `--stack` with an old size finds 9 commands that run
   `lsc build`: one project's two shell launchers, its test of one of
   them and four launchd plists; and another project's two launchers.
   Each fails to
   build until its size is respelled. Of the other 64 matches, 63 are
   READMEs, comments and a job's description that give a build command
   (51, 6 and 6 in the three), and one is a program's own flag
   (`ask-capture --memory 1gb`). No consumer has a `#!` line
   with a size.
4. What to do. Write each size with its unit's `_` and an `i`: `64mb`
   becomes `64_mib`, `4kb` `4_kib`, `1gb` `1_gib` and `128b` `128_b`,
   which are the sizes they meant. `lsc fix` does this in a script's
   `#!` line (`#!/usr/bin/env -S lsc run --memory 256mb` becomes
   `--memory 256_mib`) and changes nothing else; a shell script, a plist
   or a README needs the edit by hand.
