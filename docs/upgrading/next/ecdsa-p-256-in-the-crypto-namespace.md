---
kind: new
fix: none
pr: 1298
---

# ECDSA P-256 in the `crypto` namespace: `crypto.p256Sign` and `crypto.p256Verify`

From `lsc/tls-p256` (the P-256 ECDSA design;
docs/l8-tls.md, "P-256 ECDSA (the `crypto` namespace)").

1. What changed. New in the `crypto` namespace: `p256GeneratePrivateKey`,
   `p256PublicKey`, `p256Sign` and `p256SignDer` (SHA-256, RFC 6979
   nonces), `p256Verify` and `p256VerifyDer`, and the importers
   `p256PrivateKeyFromJwk`, `p256PublicKeyFromJwk`,
   `p256PrivateKeyFromPkcs8`, `p256PrivateKeyFromSec1` and
   `p256PublicKeyFromSpki` (`lsc doc crypto`; docs/reference.md, the
   `crypto` table and items 17 to 21). Natively they run in the `crypto`
   runtime unit, which takes no branch and no memory index from a
   secret (item 21; no timing test has measured it yet); on node,
   OpenSSL does the curve work.
2. What they see. Nothing that compiled changes. `crypto` is still not
   reserved: a program's own `crypto` hides the namespace. An unknown
   `Bytes` method named `sign`, `verify`, `ecdsa`, `es256` or the like
   now suggests `crypto.p256Sign` and `crypto.p256Verify` in its error.
   lsc2 builds a node program that calls them as lsc does. Natively it
   refuses one, as it refuses a call of `crypto.x25519`: its native
   typed path has no code for the `crypto` engines (docs/l8-tls.md,
   "P-256 ECDSA (the `crypto` namespace)", "lsc2", item 2).
3. Who it hits. No one: the names are new, and a program's own names
   keep their meaning.
4. What to do. Nothing.
