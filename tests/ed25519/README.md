# Ed25519 test vectors

`tests/ed25519.rs` runs these through one LightScript program,
`vectors.lsc`, built for native and for node: the two outputs must match
line for line, and both must give each vector's expected verdict
(docs/ed25519.md, "Tests"). `reference.rs` is a third, slow Ed25519 written
from RFC 8032 for the tests' own cases. Each file was fetched with `curl`
on Oct 9 2026, except Wycheproof's (Nov 5 2026) and foundry's, which is a
git blob.

1. `rfc8032-section-7.1.txt`: lines 1295 to 1499 of
   https://www.rfc-editor.org/rfc/rfc8032.txt (sha256
   `ed63657ff389301282b169b0abde9b5dd2c7e4d524fdfa5da6ff3094fc93c4c3`),
   section 7.1, verbatim: TEST 1, 2, 3, 1024 and SHA(abc). The RFC's
   notice, verbatim from its "Copyright Notice" section (lines 40 to 50 of
   that file):

   > Copyright (c) 2017 IETF Trust and the persons identified as the
   > document authors.  All rights reserved.
   >
   > This document is subject to BCP 78 and the IETF Trust's Legal
   > Provisions Relating to IETF Documents
   > (http://trustee.ietf.org/license-info) in effect on the date of
   > publication of this document.  Please review these documents
   > carefully, as they describe your rights and restrictions with respect
   > to this document.
2. `wycheproof-ed25519_test.json`: `testvectors_v1/ed25519_test.json` of
   C2SP/wycheproof at commit `d17cc89fa5c8f4f4d378b5385ebf75da5d0926c9`
   (Oct 23 2026; 210 tests, fetched Nov 5 2026 after the certificates and
   crypto audit found the Oct 9 pin, commit
   `12fd3aaf33eb5fa1f52e026912ee00c054f9d984` with 151 tests, behind it).
   Its 29 "acceptable" cases are 8 keys of small order, which
   `ed25519.verify` refuses, and 21 of mixed order, which it takes.
   Apache 2.0: `wycheproof-LICENSE`, the repository's `LICENSE`, the same
   at both commits.
3. `speccheck-cases.json`: `cases.json` of novifinancial/ed25519-speccheck
   at commit `65519336fda78a3d016e947df6d82848aca0c9da` (12 cases). Apache
   2.0: `speccheck-LICENSE`, the repository's `LICENSE` at that commit.
4. `foundry-sig-vectors.json`: a private foundry repository's
   `crates/foundryos-id-ot/tests/fixtures/sig-vectors.json`, git blob
   `e7f12d3cc730612c0dfa95f64f568ec592eb1eb4`, as of foundry main
   `ba2e1b4212691931561651272cc8ddda4ada1ae3` (Oct 9 2026; last changed in
   `85ce00c7a35001dc199f2f909eb82e2df7323bfa`): 7 positive and 14 negative
   cases. Its blob is the one foundry commit `0657ea7` pinned. Its seeds
   are TEST-ONLY.

sha256 of each file. `tests/ed25519.rs` checks these:

| File | sha256 |
| --- | --- |
| `rfc8032-section-7.1.txt` | `0717d570f83753773c492e9157bb1407754bf16e3cf9b8be317b2f7c71b42d67` |
| `wycheproof-ed25519_test.json` | `ea80ffebac085e21cb9d3e903e7fa2b448d96702da5b31f061d0b83b430b74b3` |
| `wycheproof-LICENSE` | `58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd` |
| `speccheck-cases.json` | `08e47a36d9aead288664930505584f353fff113ab854f2800db1e4f5b3540450` |
| `speccheck-LICENSE` | `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4` |
| `foundry-sig-vectors.json` | `eefa2fca56d900ff57f19d8e1fe0a6c426122baeb58016eb07b4ded3330e2f3b` |
