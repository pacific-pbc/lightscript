---
kind: behaviour
fix: none
pr: 35703
---

# `lsc update` and `lsc pin upgrade` also trust the public release key

1. What changed. lsc carries a third release key, `lsc-release-oss-20261128`
   (`SHA256:vKbipdpHp1bjgXdLjST5A+8sOp8PKpdE/3jxVLXSLwc`), an AWS KMS
   Ed25519 key in us-east-2 whose private half never leaves KMS. The release
   bot signs with it only the binaries it publishes to the public
   repository (namespace `lsc-release-binary`), never a manifest, so a
   public release takes its internal release's place in the order
   (docs/update.md, "Signed manifests", item 6). It sits beside `lsc-release-20261111` and
   the recovery key in `compiler/lsc2/release-keys` and lsc2's
   `updateReleaseKeys`. A release signed by any of the three verifies; the
   other rules (a signature is required, the ordering rules, the revoked
   list) are unchanged.
2. What to do. Nothing, as long as lsc updates in order. An lsc that
   carries the release keys but was built before this change refuses a
   release signed only by the new key, so it
   first installs a release that carries the key (one signed by
   `lsc-release-20261111`), as `lsc update` already does.

## Behaviour change

`lsc update`, `lsc update --verify-manifest` and `lsc pin upgrade` accept
a release signed by `lsc-release-oss-20261128`, where they refused it
(point 1 above).

Loud: the refusal of an unsigned release names all three release keys
(`tests/lsc_update.rs`, `an_lsc_with_its_own_release_keys_requires_a_signature`).
