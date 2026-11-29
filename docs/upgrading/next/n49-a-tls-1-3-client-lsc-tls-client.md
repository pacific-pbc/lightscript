---
n: 49
kind: break
fix: none
pr: 969
---

# A TLS 1.3 client: `lsc/tls_client`, `lsc/tls_roots`, `lsc/bigint` and the `crypto` namespace

From `lsc/tls-2026-11` (docs/l8-tls.md, parts 3 to 8).

1. What changed. New: the built-in namespace `crypto` (`crypto.x25519`,
   `crypto.x25519PublicKey`, ChaCha20-Poly1305 and AES-128-GCM seal and
   open, `crypto.CryptoError`), `hash.sha384()` and `hmac.sha384`
   (`lsc doc crypto`); the packages `lsc/bigint` (integers of any size,
   for public values), `lsc/tls_client` (`tls_client.connect` on a
   `Stream` the caller connected, which always checks the server's
   chain, host and CertificateVerify, at the time it reads from `clock`
   as each handshake starts) and `lsc/tls_roots` (the system's
   roots); and in `lsc/tls`, DER, X.509, path building, host checks,
   RSA and ECDSA signature checks, `parseRoots` and `serverKey`
   (`lsc doc tls`). `lib/tls` now depends on `lib/bigint` as well as
   `lib/sha256`, so its lock records both. One break in `lsc/tls`: the
   key schedule's `handshakeSecrets`, `appSecrets`, `trafficKeys` and
   `finishedData` give `T | tls.KeyScheduleError`, refusing a transcript
   hash that is not 32 bytes or a key length other than 16 or 32.
2. What they see. A program that read a field of the key schedule's
   result straight away gets a compile error that the value may be a
   `tls.KeyScheduleError`. `crypto`, like `hash` and `hmac`, is a
   built-in name: a program's own top-level `crypto` is an error that
   `lsc fix` repairs (docs/upgrading/next/builtin-names-reserved.md).
   Two more breaks are loud too:
   1. A freestanding (aarch64-none) program that imports `lsc/tls` no
      longer compiles, even for the key schedule alone: lsc builds every
      file of the package, and lib/tls/signature.lsc calls the built-in
      `ed25519`, which the freestanding link does not carry
      (docs/l8-tls.md, part 6b, item 4.4). Bare metal is outside the
      client's scope.
   2. A program written against lsc/tls-2026-11 before the audits of
      Nov 5 (lsc/tls-harden) gets a compile error at
      `tls_client.config(roots, now_ms)`, which takes the roots alone
      now, and at `tls_client.connect`, which is `connect[random,
      clock]` and reads the time as each handshake starts; its manifest
      gets one that `tls_client` declares `clock`, which the `Dep` does
      not grant. The time was frozen in the `Config`, so one kept
      checked every server at the time it was made.
   `tls.x25519` also refuses a point of small order now, which compiles
   unchanged ("Behaviour changes that compile unchanged", item 27), and
   lsc/tls decides some certificates differently
   (docs/upgrading/next/tls-certificates-after-the-audits.md).
3. Who it hits. No consumer imports `lsc/tls` (Nov 5: project Q,
   project F, project P, project N, project C, project E, project S, project T),
   and none vendors `lib/tls`.
4. What to do. Test the key schedule's results with `is` or pass the
   error up with `!`. A freestanding program cannot import `lsc/tls`
   until the freestanding check looks only at the functions a program
   reaches (docs/l8-tls.md, "Open"). A vendored `lib/tls` needs
   `lib/bigint` beside it, as well as `lib/sha256`, and `lsc pkg lock`.
   Write `tls_client.config(roots)`, drop the time, grant
   `Dep(name: "tls_client", ..., grant: [random, clock])`, and list
   `clock` among the capabilities of the function that calls `connect`.
