---
kind: behaviour
fix: none
pr: 11363
---

# lsc/tls offers secp256r1 beside X25519, and `crypto.p256Ecdh` is new

From docs/l8-tls.md, "Open questions", item 2.

1. What changed. `tls_client.connect`'s ClientHello offers two groups,
   X25519 then secp256r1 (P-256), with a key share on each, so a TLS 1.3
   server that takes secp256r1 but not X25519, such as AWS's sts, sqs
   and sns endpoints and my.1password.com, completes the handshake on the
   first ClientHello; before, it answered with close_notify and
   `connect` gave a `TlsError`. A HelloRetryRequest is still refused. New in the
   `crypto` namespace: `crypto.p256Ecdh(privateKey, publicKey)`, the
   32-byte ECDH shared secret, after a full check of the peer's point
   (docs/reference.md, the `crypto` table). Natively it runs in the
   `crypto` runtime unit's constant-time P-256 code, as `p256Sign` does;
   on node, OpenSSL does the curve work.
2. What they see. Existing programs compile unchanged. Each `connect`
   sends a ClientHello 71 bytes longer, with both groups and both
   shares, and computes the P-256 public key twice before it sends it
   (once to check the drawn key, once for the share). Each refused
   draw, about one in 2^32, adds another check: natively one more
   scalar multiplication, while node refuses the key before any. An
   X25519-only server
   still gets and chooses X25519. A server with both groups chooses by
   its own preference (RFC 8446, section 4.2.8), so it may now choose
   secp256r1 where it chose X25519. A server that takes secp256r1 but not
   X25519 now connects where `connect` gave a `TlsError`. `crypto` stays
   a built-in
   namespace: no top-level declaration may take its name, while a local
   or a parameter of that name hides it where it is in scope.
3. Who it hits. Programs that reach a server that takes secp256r1 but
   not X25519, such as AWS's sts, sqs and sns endpoints: they now
   connect. Programs that reach a server with both groups: the
   connection may now use secp256r1.
4. What to do. Nothing. A program that worked around the refusal, for
   example by running the aws CLI, may call lsc/https directly.

## Behaviour change

`tls_client.connect` (and so lsc/https) offers secp256r1 beside X25519,
with a key share on each, in its first ClientHello (next release).
A server that takes secp256r1 but not X25519 now completes the
handshake where `connect` gave a `TlsError`, and a server with both
groups may choose secp256r1 by its own preference. A HelloRetryRequest
is still refused.

Not loud: ☑️ which group a server chooses, and whether it connects, is a
run-time answer from the peer, which no compile error can see.
