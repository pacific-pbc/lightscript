---
kind: break
fix: none
pr: 37058
---

# `lsc-release lsc2` is now `lsc-release build`

1. What changed. The release builder's build command, `lsc-release
   build`, is `build`, not `lsc2`, as the self-hosted compiler is plain
   lsc now. With it:
   1. `manifest`'s `--lsc2-key` flag is `--lsc-key`.
   2. `build`'s default asset is `lsc` (`lsc-<target>`, what every
      release since R-day ships); `--asset lsc2` stages `lsc2-<target>`,
      for a restore of a release from before R-day.
   3. Each manifest-<target>.json it writes still says
      `"compiler": "lsc2"`, byte for byte as before: the release bot's
      restore rebuilds that file and must match the sha256 main recorded
      for every release since R-day.
   4. `LSC_RELEASE_LSC2_LIMIT_MS` is `LSC_RELEASE_BUILD_LIMIT_MS`. A
      caller that still sets the old name is stopped before any work,
      rather than losing its limit without a word.
   5. The release bot's kill switch for the manifest's stage-2 key is
      the file `lsc-key.off` in its home folder, not `lsc2-key.off`, and its config may
      no longer name `lsc2_heal_by_hash_until` (it is a constant now).
2. What they see.

   ```
   unknown command 'lsc2'
   LSC_RELEASE_LSC2_LIMIT_MS is now LSC_RELEASE_BUILD_LIMIT_MS: set that instead
   ```

   `lsc-release`'s usage follows the first line.
3. Who it hits. Anyone who runs `lsc-release lsc2` or `manifest
   --lsc2-key` by hand, or sets `LSC_RELEASE_LSC2_LIMIT_MS`. The release
   bot is built from the same commit as the lsc-release it runs, so it
   moves with it.
4. What to do. Write `lsc-release build <commit> ...` (add `--asset lsc2`
   only to rebuild a pre-R-day `lsc2-` release), `--lsc-key`, and
   `LSC_RELEASE_BUILD_LIMIT_MS`.
