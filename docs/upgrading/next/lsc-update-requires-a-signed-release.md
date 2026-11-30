---
kind: behaviour
fix: none
pr: 5398
---

# `lsc update` and `lsc pin upgrade` require a release signed by one of lsc's release keys

1. What changed. lsc carries its release keys in
   `compiler/lsc2/release-keys` and lsc2's `updateReleaseKeys`: the release
   bot's AWS KMS key, `lsc-release-20261111`
   (`SHA256:bG9rAT+aqZTFxRFOtg76GHYLTWNiGzNxOo+TRmGwLKE`), and the
   recovery key, `lsc-release-recovery-20261111`
   (`SHA256:MHnW24wqtEMPl6j7N9I1C0SDL4ghpWGmC8MLYgTBIcY`)
   (docs/update.md, "Signed manifests", item 6). Before, its list was empty, so it warned on every release and
   installed it. Now `lsc update` (`--check`, `--dry-run`, `--auto` and
   `--version` too), `lsc update --verify-manifest` and `lsc pin upgrade`
   refuse a release whose manifest has no signature that one of them
   verifies, before any download, and the ordering rules apply
   (docs/upgrading/next/lsc-update-signed-order.md): an install refuses a
   release signed lower in the order than the current one, and every
   command refuses a revoked key. The release bot signs every release from
   the one that carries the keys on, once its config carries
   `release_signing` (route A; on the CI host since 12:45 AM ET Nov 15), or
   records each only once its desk signature is attached with route B's
   `outside_signing`; a bot with neither field publishes them unsigned,
   and this lsc refuses those.
   PR 35703 adds a third key, `lsc-release-oss-20261128`
   (docs/upgrading/next/lsc-trusts-the-public-release-key.md).

2. What they see, for a release with no signature:
   ```
   error: release lsc-1a2b3c4d is not signed: main has no release-hashes/releases/lsc-1a2b3c4d.json.sig, and this lsc requires a signature by one of its release keys (lsc-release-20261111, lsc-release-recovery-20261111, lsc-release-oss-20261128) ...
   ```
3. Who it hits. An lsc from this release on, asked for a release made
   before it: none of those is signed, so `lsc update --version` and `lsc
   pin upgrade --to` of one refuse. Once the bot signs (its config
   carries `release_signing` or `outside_signing`; the CI host's carries
   `release_signing` since 12:45 AM ET Nov 15), the
   release that carries the keys, and every later one, is signed, so the
   promoted release installs. An
   lsc built before this one trusts no key and still installs signed
   releases, with its warning. The tools that check a release through the
   local lsc refuse an unsigned manifest once the local lsc is this one:
   the fleet's and each host's release followers; the release bot's seed
   check; the team's agent hooks, which check a release's manifest with
   the hooks' own lsc and refuse it when that lsc refuses; and the PR
   tool's fmt check, which fetches a release's lsc to format with: its
   `fmt` exits 1, and its `push` and `open` say the fmt check did not
   run and go on. Its `merge` checks no manifest, and CI's seed check
   checks the sha256 only. A machine without
   `/usr/bin/ssh-keygen` cannot check a signature, so it refuses every
   release (Ubuntu: `apt install openssh-client`).
4. What to do. Nothing, for the promoted release. To install a release
   from before the keys on purpose, use an lsc from before them, or check
   the binary by hand. Another forge names its own keys in
   `LSC_UPDATE_RELEASE_KEYS`, as before.

## Behaviour change

`lsc update`, `lsc update --verify-manifest` and `lsc pin upgrade` refuse
a release whose manifest no signature by lsc's release keys verifies,
where they warned and went on (next release; point 1 above).

Loud: an error that names the release keys
(`tests/lsc_update.rs`, `an_lsc_with_its_own_release_keys_requires_a_signature`).
