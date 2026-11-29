---
kind: new
fix: none
pr: 7692
---

# AES-CBC and Fernet in the `crypto` namespace

1. What changed. New in the `crypto` namespace: `aes128CbcEncrypt`,
   `aes128CbcDecrypt`, `aes256CbcEncrypt` and `aes256CbcDecrypt` (NIST
   SP 800-38A's CBC with PKCS #7's padding), and `fernetEncrypt`,
   `fernetDecrypt` and `fernetDecryptWithin`, which make and read the
   tokens of Python's `cryptography.fernet` (`lsc doc crypto`;
   docs/reference.md, the `crypto` table and items 22 to 24). Natively
   they run in the `crypto` runtime unit, whose AES now has the inverse
   cipher and AES-256's key schedule, with no branch and no memory index
   from a key, a plaintext, the padding or a tag; on node, OpenSSL's
   AES-CBC and HMAC-SHA-256 run under the same checks, made in JS.
2. What they see. Nothing that compiled changes: AES-128-GCM gives the
   same bytes, and P-256's JWK keys decode as before, now through a
   function Fernet's keys share. `crypto` is still not reserved: a
   program's own `crypto` hides the namespace.
3. Who it hits. No one: the names are new, and a program's own names
   keep their meaning.
4. What to do. Nothing. A program that read Fernet tokens or CBC
   ciphertexts through Python or `openssl enc` can call these instead.
