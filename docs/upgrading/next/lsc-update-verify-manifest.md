---
kind: new
fix: none
pr: 2507
---

# `lsc update --check --target` and `--verify-manifest` check a release's signature for the followers

1. What changed. Two ways to check a release with the installed lsc's
   own release keys, for lsc-follow, lsc-fleet and lsc-follow-host
   (docs/update.md, "Signed manifests", item 4):
   1. `lsc update --check --target <target>` runs the signature check and
      the hash-list check for another target's asset, and `--check
      --version` takes an lsc2 tag, `lsc2-<8 hex>`, too. Nothing installs
      an lsc2 release.
   2. `lsc update --verify-manifest <manifest> <sig>` checks a manifest
      and its signature from two local files, with no forge read and no
      token, by the same rules as an update: a warning while lsc trusts
      no key, and a refusal (exit 1) of a missing or bad signature once
      it does. It prints the release, its commit and version, a
      `signature:` line and one `target` line per target.
2. What they see.
   ```
   $ lsc update --verify-manifest lsc2-f7d6f31a.json lsc2-f7d6f31a.json.sig
   release: lsc2-f7d6f31a
   commit: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
   version: f7d6f31ac6886a1eb5c7954372c59a6f12dfba85
   signature: none (there is no file lsc2-f7d6f31a.json.sig)
   target aarch64-apple-darwin: available, lsc2-aarch64-apple-darwin, 57544544 bytes, sha256 9932819261365181cd50af29caca76002dcfefa0cacdc47865664eedee8a6307
   ```
   and on standard error, while lsc trusts no key, `warning: release
   lsc2-f7d6f31a is not signed: there is no file lsc2-f7d6f31a.json.sig,
   so only where the file came from vouches for it (docs/update.md,
   "Signed manifests")`.
3. Who it hits. Scripts that check a release: the followers move to
   these commands next. Nothing that runs today changes, apart from the
   text of two usage errors of `lsc update` (`--version`'s, which names
   `lsc2-<8 hex>`, and the list of actions, which names
   `--verify-manifest`).
4. What to do. Nothing. A script that reads the `target` lines can rely
   on their form, `target <target>: available, <asset>, <bytes> bytes,
   sha256 <sha256>` or `target <target>: unavailable: <reason>`.
