# The `crypto` namespace's test vectors

`tests/l8_crypto.rs` runs these through one LightScript program,
`vectors.lsc`, built for native and for node: the two outputs must match
line for line, and both must give each vector's expected result
(docs/l8-tls.md, "The `crypto` namespace"). The test writes RFC 7748's and
RFC 8439's vectors itself, with the section of each.
The test writes the GCM spec's test cases too (McGrew and Viega, "The
Galois/Counter Mode of Operation (GCM)", 2005, appendix B).

1. `wycheproof-chacha20_poly1305_test.json`:
   `testvectors_v1/chacha20_poly1305_test.json` of C2SP/wycheproof at
   commit `12fd3aaf33eb5fa1f52e026912ee00c054f9d984` (325 tests), fetched
   with `curl` on Nov 4 2026, the commit of tests/ed25519's Wycheproof
   file. Apache 2.0: `wycheproof-LICENSE`.
2. `wycheproof-x25519_test.json`: `testvectors_v1/x25519_test.json` at the
   same commit (518 tests), fetched the same day.
3. `wycheproof-aes_gcm_test.json`: `testvectors_v1/aes_gcm_test.json` at
   the same commit (316 tests), fetched with `curl` on Nov 4 2026 for L8
   part 3b. The namespace runs its 67 tests with a 128-bit key and a
   96-bit IV and refuses the other 249 for their key or IV length.
4. `wycheproof-LICENSE`: the repository's `LICENSE` at that commit, the
   same file as tests/ed25519/wycheproof-LICENSE.
5. `wycheproof-ecdsa_secp256r1_sha256_p1363_test.json`:
   `testvectors_v1/ecdsa_secp256r1_sha256_p1363_test.json` at the same
   commit (262 tests: 173 valid, 89 invalid), fetched with `curl` on Nov 5
   2026 for P-256 ECDSA: r || s signatures, which `crypto.p256Verify`
   takes. Its DER twin, `ecdsa_secp256r1_sha256_test.json` (484 tests),
   is tests/l8_tls's, which tests/l8_tls.rs pins; `tests/l8_crypto.rs`
   runs both.
5a. `wycheproof-ecdh_secp256r1_ecpoint_test.json`:
   `testvectors_v1/ecdh_secp256r1_ecpoint_test.json` at the same commit
   (355 tests: 330 valid, 24 invalid, 1 acceptable), fetched with `curl`
   on Nov 17 2026 for `crypto.p256Ecdh`: public keys as bare
   points, as TLS 1.3's secp256r1 key share carries them. The one
   acceptable test is a compressed point, which the namespace refuses.
6. `p256-openssl.txt`: deterministic ECDSA P-256 signatures with SHA-256
   (RFC 6979) that OpenSSL 4.0.3 made on Nov 5 2026 with `openssl dgst
   -sha256 -sign key.der -sigopt nonce-type:1`, each made twice to the
   same bytes, with each key's public key from `openssl pkey -pubout`:
   RFC 6979 appendix A.2.5's key and messages (OpenSSL gives the RFC's r
   and s), two messages whose SHA-256 is P-256's order n or more (found by
   search: "lsc p256 8762569464" and "lsc p256 7319756345"), an r and an
   s below 2^248, and random keys with random messages of 0 to 1,000
   bytes, at SHA-256's block edges. Its comment lines say the format.
   On Nov 25 2026 76 more lines joined them: keys at
   P-256's edges (1, 2, 3, n-1, n-2, n-3, 2^255, 2^224, 2^128-1, n/2,
   2^64-1, 2^64) and 64 random keys, with 0 to 128 random bytes each, drawn
   from Python's `random.Random(1219)` and signed by the same OpenSSL 4.0.3
   through pyca/cryptography 50.0.2 (`ec.ECDSA(hashes.SHA256(),
   deterministic_signing=True)`, twice each, the same both times; the
   point from `public_bytes(X962, UncompressedPoint)`). That route first
   remade the 23 lines above byte for byte.

7. `rsa-openssl.txt`: RS256 (RSASSA-PKCS1-v1_5 with SHA-256) test keys
   and signatures, made on Nov 15 2026 for `crypto.rs256Sign` with
   OpenSSL 3.0.13: keys of 2048, 3072 and 4096 bits from `openssl
   genpkey -algorithm RSA`, one of 2048 bits with e = 3, and one whose p
   and q Python's `cryptography` 41.0.7 swapped (so q > p), each in PKCS
   #8, PKCS #1, SPKI and PKCS #1 public DER from `openssl pkey` and
   `openssl rsa`, with `openssl dgst -sha256 -sign` signatures of five
   messages each (empty, "hello", 55 and 64 bytes, and 65 to 1,000
   random bytes), each made twice to the same bytes; and four keys the
   loaders refuse (1024 bits, three primes, RSA-PSS), then DER that
   Python built from RFC 7515 A.2's key, each wrong in the one way its
   name says, and a message whose signature plus n is still 256 bytes.
   Test keys only: none signs anything real. Its comment lines say the format.

The test writes the rest of the P-256 vectors itself: RFC 6979's, RFC
5903 section 8.1's ECDH keys and shared secret with the points
`crypto.p256Ecdh` refuses, RFC 7515's appendix A.3 (its JWK and JWS), one key in each form that tools
write (PKCS#8 as `openssl genpkey`, Java and Apple's .p8 files have it,
SEC 1 as `openssl ec` writes it, and SPKI), and a key that node 26.4.0's
WebCrypto made, with its PKCS#8, SPKI, JWK and a signature of its own;
and RFC 7515 appendix A.2's RSA key, from its JWK, in each form, with
its RS256 signature.

sha256 of each file. `tests/l8_crypto.rs` checks these:

| File | sha256 |
| --- | --- |
| `wycheproof-chacha20_poly1305_test.json` | `fe61d25f90e1bde4461d00eafe61049e5f29bd999f36b766df9cda90906ad53d` |
| `wycheproof-x25519_test.json` | `35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d` |
| `wycheproof-aes_gcm_test.json` | `985e5ecc172e181eaf49e89508b9470dcf478002eb7e8559c707eb42dc97dfe7` |
| `wycheproof-LICENSE` | `58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd` |
| `wycheproof-ecdsa_secp256r1_sha256_p1363_test.json` | `c60de693930e386c3a5472d08081623ef8504decc54b38ac01ec6b2a2575c986` |
| `wycheproof-ecdh_secp256r1_ecpoint_test.json` | `648f16d077caf2400d02331ca51f44744c72c799830c8d0595d0b18b6dd9f886` |
| `p256-openssl.txt` | `084d4c84474e19e58827e73b880a0e019ddba12c900d73f6d69ec697bd1c56a3` |
| `rsa-openssl.txt` | `b51ff07264edd4aec124e79cc239736f009eabde5b068bc5a15201d103e92690` |
