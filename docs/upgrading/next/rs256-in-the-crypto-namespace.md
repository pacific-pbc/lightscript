---
kind: new
fix: none
pr: 8812
---

# RS256 signatures in the `crypto` namespace

1. What changed. New in the `crypto` namespace: `rs256Sign` and
   `rs256Verify` (RSASSA-PKCS1-v1_5 with SHA-256, JOSE's RS256), and the
   key loaders `rsaPrivateKeyFromPem`, `rsaPrivateKeyFromPkcs8`,
   `rsaPrivateKeyFromPkcs1`, `rsaPublicKeyFromPem`,
   `rsaPublicKeyFromSpki`, `rsaPublicKeyFromPkcs1` and `rsaPublicKey`
   (`lsc doc crypto`; docs/reference.md, the `crypto` table and items 25
   and 26), for keys of 2048, 3072 and 4096 bits. Natively a signature,
   a check of one and a PEM's base64 run in a sixth file of the `crypto`
   runtime unit, runtime/crypto-rsa.lsc, in constant time, with blinding,
   checks of the key's parts and a check of each signature with e; the
   loaders read the DER's and PEM's structure in the namespace's own
   module. On node, OpenSSL signs and verifies.
2. What they see. Nothing that compiled changes. `crypto` is still not
   reserved: a program's own `crypto` hides the namespace.
3. Who it hits. No one: the names are new.
4. What to do. Nothing. A program that signed RS256 JWTs with `openssl`
   or a hand-written signer, as a Google service account's token
   exchange needs, can call `crypto.rsaPrivateKeyFromPem` and
   `crypto.rs256Sign` instead.
