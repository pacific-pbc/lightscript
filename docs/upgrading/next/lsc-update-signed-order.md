---
kind: new
fix: none
pr: 2616
---

# `lsc update` reads a signed manifest's `sequence` and `keys`, and has `--allow-older`

1. What changed. A release manifest may give two more fields, which only
   a manifest the release bot signs has: `sequence`, its place in the
   order the bot signs releases, and `keys`, the fingerprints of the
   release keys its own lsc trusts (docs/update.md, "Signed manifests",
   item 5; the design's
   rules 4 and 5). lsc and lsc2 read them, and refuse a
   manifest whose `sequence` or `keys` is malformed.
   1. `lsc update --check` and `--verify-manifest` print two more lines
      after `version:`: `sequence: <n>` (or `sequence: none`) and `keys:
      <fingerprint> ...` (or `keys: none`).
   2. Once lsc trusts a release key, as it does from
      docs/upgrading/next/lsc-update-requires-a-signed-release.md on, it refuses an
      install whose signed sequence is lower than the current version's,
      or the same for another commit, and any release signed by a key in
      its new list of revoked keys, `compiler/lsc2/revoked-keys`, or whose
      `keys` lists one. `lsc update [--version <commit>] --allow-older`
      and `--dry-run --allow-older` install or try an older one anyway;
      `--rollback` and `lsc pin upgrade --to` never make the order check.
   3. `LSC_UPDATE_REVOKED_KEYS` names a file of fingerprints to refuse
      instead of lsc's own, for a forge other than the default only, as
      `LSC_UPDATE_RELEASE_KEYS` names keys.
2. What they see.
   ```
   $ lsc update --verify-manifest lsc2-f7d6f31a.json lsc2-f7d6f31a.json.sig
   release: lsc2-f7d6f31a
   commit: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
   version: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
   sequence: none
   keys: none
   signature: none (there is no file lsc2-f7d6f31a.json.sig)
   target aarch64-apple-darwin: available, lsc2-aarch64-apple-darwin, 57544544 bytes, sha256 9932819261365181cd50af29caca76002dcfefa0cacdc47865664eedee8a6307
   ```
   and, once lsc trusts a key, for an older release: `error: release
   lsc-1a2b3c4d's signed sequence 3 is lower than 5, the current
   lsc-5d1cce4b's, so lsc update refuses to move back to it: pass
   --allow-older to install it anyway, or run `lsc update --rollback` to
   go back to the previous version (docs/update.md, "Signed manifests")`.
3. Who it hits. Scripts that read the whole output of `lsc update --check`
   or `--verify-manifest` line by line: the followers read only the
   `target` lines, whose form is unchanged. An lsc built before this one
   leaves `sequence` and `keys` alone, as it leaves any field it does not
   know, so signed manifests still install with it. While lsc's key list
   is empty, nothing is refused but a manifest whose `sequence` or `keys`
   is malformed, which no release has.
4. What to do. Nothing. A script that keeps the installed release's
   sequence reads it from the `sequence:` line.
