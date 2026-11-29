# TLS test files

`tests/l8_tls.rs` uses these for lib/tls's RSA checks (docs/l8-tls.md,
"Part 6a") and for its signature check `verify`, with ECDSA ("Part 6b").

1. `rsa_vectors.lsc`: the program that runs the Wycheproof cases through
   `tls.rsaPublicKey` and `tls.verifyRsa`. The test puts the cases in place
   of its placeholder. Natively it runs all 2,438 cases. On node, plain and
   poisoned, it runs 232 of them, since RSA is slow there.
2. `rsa_test_entry.lsc`: TEST-ONLY. The test adds it to a copy of lib/tls
   to allow RFC 8448's 1024-bit key. lib/tls itself never has it, so the
   public functions keep the 2048-bit floor.
3. `rsa_rfc8448.lsc`: RFC 8448 section 3's CertificateVerify
   (rsa_pss_rsae_sha256) and the trace certificate's own
   sha256WithRSAEncryption signature, through that entry. The trace's
   bytes are the ones lib/tls/tests/main.lsc has.
4. `verify_test_entry.lsc`: TEST-ONLY. The test adds it to a copy of
   lib/tls, whose `verify` (lib/tls/signature.lsc) is not `pub`, so that
   the programs below can call it. It verifies as `verify` does.
5. `verify_vectors.lsc`: the program that runs vectors through `verify`:
   every case of the two ECDSA files below and of
   `tests/ed25519/wycheproof-ed25519_test.json` (as ed25519, 0x0807, with
   each group's SubjectPublicKeyInfo), and the first RSA case of each
   class. On node, plain and poisoned, and under lsc2, it runs the first
   case of each class of each file: 168 cases.
6. `verify_cases.lsc`: which key each scheme takes, each refusal's alert
   and reason, and the strict DER of keys and signatures.
7. `ecdsa_rfc8448.lsc`: RFC 8448 section 6's CertificateVerify
   (ecdsa_secp256r1_sha256) over the transcript of the trace's messages,
   and the trace certificate's own ecdsa-with-SHA256 signature.
8. `ecdsa_timing.lsc`: the ignored test `ecdsa_timing`'s program.
9. `wycheproof-*_test.json`: `testvectors_v1/<name>` of C2SP/wycheproof at
   commit `d17cc89fa5c8f4f4d378b5385ebf75da5d0926c9` (Oct 23 2026), fetched
   on Nov 4 2026. They are Apache 2.0, and `wycheproof-LICENSE` is the
   repository's `LICENSE` at that commit. The files and their case counts:
   1. `rsa_pss_2048_sha256_mgf1_32_test.json`: 108 cases;
   2. `rsa_signature_2048_sha256_test.json`: 259 cases;
   3. `rsa_signature_2048_sha384_test.json`: 258 cases;
   4. `rsa_signature_2048_sha512_test.json`: 259 cases;
   5. `rsa_signature_3072_sha256_test.json`: 259 cases;
   6. `rsa_signature_3072_sha384_test.json`: 259 cases;
   7. `rsa_signature_3072_sha512_test.json`: 260 cases;
   8. `rsa_signature_4096_sha256_test.json`: 258 cases;
   9. `rsa_signature_4096_sha384_test.json`: 259 cases;
   10. `rsa_signature_4096_sha512_test.json`: 259 cases;
   11. `ecdsa_secp256r1_sha256_test.json`: 484 cases (DER signatures);
   12. `ecdsa_secp384r1_sha384_test.json`: 504 cases (DER signatures).

   Each PKCS#1 file has one case that Wycheproof marks "acceptable",
   MissingNull: a DigestInfo without its NULL parameters. lsc/tls refuses
   it, so the test expects false.

   The ECDSA files were fetched on Nov 4 2026 from the same commit. They
   have no "acceptable" case: each "valid" case must verify, and each
   "invalid" one must fail with bad_certificate (42).

10. `rsa_odd_moduli.cases` and `rsa_odd_moduli.expect`: RSA keys whose
    moduli have an odd number of bits, with PSS and PKCS#1 v1.5
    signatures by each, and the verdict each must give
    (`rsa_odd_moduli_on_native_and_node`). A Python script, from the
    certificates and crypto audit of Nov 5 2026, wrote them with its own
    primes and encoders, since OpenSSL rounds an odd size down. The repo
    keeps no Python tooling, so the script is not in the tree;
    `git show 1e66f9c7:tests/l8_tls/rsa_odd_moduli.py` has it. Its keys
    are new at each run; the verdicts are not.

The sha256 of each file, which `tests/l8_tls.rs` checks:

| File | sha256 |
| --- | --- |
| `wycheproof-LICENSE` | `58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd` |
| `wycheproof-rsa_pss_2048_sha256_mgf1_32_test.json` | `7f6efafc160f4816b96cbf1c12188a31051d7e3f001e27505d9edb5f2a0e325c` |
| `wycheproof-rsa_signature_2048_sha256_test.json` | `94a917b01ff50fb874cfc05bf29b4af44868d944a6558201cf18380da93fb393` |
| `wycheproof-rsa_signature_2048_sha384_test.json` | `c571c105d261c0ff588a2888a529f152563fb3b77894b7620d4e4f8f934f2c1d` |
| `wycheproof-rsa_signature_2048_sha512_test.json` | `16ea24b039905d054bdb6004f5fd179374e150b7b6d73a7ba654b6d00eab12ef` |
| `wycheproof-rsa_signature_3072_sha256_test.json` | `0f5f18cabfaad3e2792e82f7e9882f8999049b456714de924b8a5e202f61ca43` |
| `wycheproof-rsa_signature_3072_sha384_test.json` | `73499ee649d8fb703b3f0f455fa36f7682fde677c590a736958ebce05ab27dae` |
| `wycheproof-rsa_signature_3072_sha512_test.json` | `09aa3336fdb7be216180ce944ca7b2a052e1de38c210435c19506327d4a36ebd` |
| `wycheproof-rsa_signature_4096_sha256_test.json` | `957aca128e30bd02c8982f8ca482d6521d16683f4bbc3f193cdfd4c8f04bc667` |
| `wycheproof-rsa_signature_4096_sha384_test.json` | `bc26f16b9fc9a90628864d3d1111ef48a4bd00b9d4870bfab88ff326e309e073` |
| `wycheproof-rsa_signature_4096_sha512_test.json` | `9d6e67b1eb0d7040db411835238efd20e9302399a258bdff82de3f38e0f2855a` |
| `wycheproof-ecdsa_secp256r1_sha256_test.json` | `182db4f3e230f6f9fa9f800d2a614dede30284b8e8438bbfe1171905402e9332` |
| `wycheproof-ecdsa_secp384r1_sha384_test.json` | `8a5b3ae1760975143414811f13588c24d951d9d8c904195087ba327591dfe9cc` |
