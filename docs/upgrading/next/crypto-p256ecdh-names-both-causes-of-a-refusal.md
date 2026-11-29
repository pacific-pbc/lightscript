---
kind: behaviour
fix: none
pr: 11952
---

# `crypto.p256Ecdh`'s refusal after the point check names both causes

From a security read.

1. What changed. When `crypto.p256Ecdh(privateKey, publicKey)` passes
   its own checks of the lengths and of the point and the engine then
   refuses, the `CryptoError`'s message was
   `crypto.p256Ecdh: the private key is not in [1, n - 1]`. It is now
   `crypto.p256Ecdh: the private key is not in [1, n - 1], or the engine
   refused the public key or d * Q`, on both targets. The engine gives one
   verdict for its checks of the key's range, the point and d * Q at
   infinity, so the message names each cause it may stand for. Private
   keys 0 and n are refused this way, as before.
2. What they see. Existing programs compile unchanged. A program that
   compares or records that message sees the new text; the error is a
   `CryptoError` as before, and the other messages of `crypto.p256Ecdh`
   (a wrong length, a point that does not start with 04, a coordinate
   not below p, a point off the curve) are unchanged.
3. Who it hits. Programs that match the message of `crypto.p256Ecdh`'s
   refusal of a private key out of range. `crypto.p256Ecdh` is new in
   this release, so only programs built from main since then
   saw the old text.
4. What to do. Match the new text, or better, test for `CryptoError`
   rather than its message.

## Behaviour change

`crypto.p256Ecdh`'s `CryptoError` for a private key outside [1, n - 1],
or for a point the engine refuses after `crypto.p256Ecdh`'s own checks,
reads "the private key is not in [1, n - 1], or the engine refused the
public key or d * Q" where it read "the private key is not in [1, n - 1]".

Not loud: ☑️ an error's message is a run-time string, which no compile
error can see.
