---
n: 28
kind: break
fix: none
pr: lsc/shims-libs
---

# `lib/sha256` calls the built-in SHA-256 and HMAC

From `lsc/shims-libs` (the survey's row 11).

1. What changed. `lib/sha256` was SHA-256 and HMAC-SHA-256 written from
   scratch, which S2-16 built in (N9). Its five functions keep their
   names, types and bytes, and call the builtins: `sha256(m)` is
   `hash.sha256(m).finish()` and `hmacSha256(k, m)` is
   `hmac.sha256(k, m)`. The built-in SHA-256 changed for it, which every
   `hash.sha256` caller sees: its round constants are literals rather
   than words decoded from hex, `finish` pads in place rather than
   copying the state, and the message schedule rolls through sixteen
   locals inside the compression, `compress256`, as BoringSSL's C code
   keeps it in sixteen words, where main built 64 words in a list.
   lib/tls's constant-time check (tests/l8_tls.rs) now holds
   `compress256`, the schedule and the rounds, which the key schedule
   runs through `hmacSha256`. `compress256` takes the block's sixteen
   words from `words256`, which reads the block: the compiled code may
   test a read's bounds with a select, so those reads stay out of
   `compress256`.
2. What they see. The same digests, on both targets. On node the package
   now runs `node:crypto`, since `hash` and `hmac` hand their work to it
   there (docs/reference.md, "Crypto", item 10): 9 to 220 times as
   fast as its own code was. Natively it is as fast or faster: bulk
   hashing 1.5 times as fast, HMACs 11% faster, and short hashes the
   same. On a build host (x86_64 Linux, 48 CPUs, node 22.23.3, clang 19, load 19
   to 135, Nov 5 2026), main at 01559be3, before this change, against
   this change; each figure the best of 3 runs, each run the best of 7
   passes in one process, in ms. "No `node:crypto`" is a library build
   loaded with `process.getBuiltinModule` hidden, as on a host without
   it, such as a browser, where `hash` and `hmac` run the LightScript:

   | `lib/sha256` | Native, main | Native, now | Node, main | Node, now | No `node:crypto`, main | No `node:crypto`, now |
   | --- | --- | --- | --- | --- | --- | --- |
   | `sha256` of 4 MiB | 40.5 | 26.4 | 548.9 | 2.5 | 507.2 | 176.8 |
   | 20,000 chained `sha256`, of 64 bytes, then 32 | 15.1 | 15.0 | 340.3 | 38.5 | 318.6 | 184.8 |
   | 20,000 `hmacSha256` | 63.0 | 56.9 | 1,521.3 | 43.3 | 1,329.4 | 857.6 |

   Every caller of the built-in `hash.sha256` and `hmac.sha256` sees
   this change's built-in too, not only `lib/sha256`'s. Natively, bulk
   hashing is 1.27 times as fast as main's, short hashes 2.6 times and
   HMACs 2.1 times. On node a program runs `node:crypto` either way.
   Without it, the built-in is 1.8 to 2.8 times as fast. The same runs:

   | Built-in | Native, main | Native, now | Node, main | Node, now | No `node:crypto`, main | No `node:crypto`, now |
   | --- | --- | --- | --- | --- | --- | --- |
   | `hash.sha256` of 4 MiB | 35.5 | 27.9 | 2.5 | 2.5 | 507.9 | 178.7 |
   | 20,000 chained `hash.sha256`, of 64 bytes, then 32 | 41.8 | 16.2 | 33.5 | 35.2 | 467.3 | 189.6 |
   | 20,000 `hmac.sha256` | 115.2 | 55.6 | 40.1 | 41.9 | 1,595.6 | 875.3 |

   The schedule is what changed the speed. Main built it in
   `compress256` as a list of 64 words, read from the block there; with
   the block's reads in it, the constant-time check finds `cmovoq` in
   `compress256` on x86_64. An earlier change first moved the schedule into a
   function of its own, `schedule256`, whose list `compress256` read:
   that kept the check and cost 2.8 times main's time natively in bulk
   (87.0 ms against 31.0, at load 2.0 to 3.8). The sixteen locals make
   no list at all, so the check holds and the hash is faster than
   main's. Two other forms were slower: sixteen rounds unrolled in each
   pass of the loop (about 9 times as slow as main's in bulk), and a
   last sixteen rounds that compute no more schedule (16% slower than
   this one). The package's tree hash changed (N29).

   The constant-time check covers less than it did: it held the whole of
   `lib/sha256`'s own `sha256`, and now holds the built-in's
   `compress256`, the schedule and the rounds. `words256` and the
   hasher's `update` and `finish`, which handle the key's bytes in HMAC,
   are out of it, since clang makes selects there from public conditions
   (a read's bounds, the padding's length); the claim for them rests on
   reading the source (tests/l8_tls.rs, `KEY_SCHEDULE_FUNCTIONS`).
3. Who it hits. Nobody's code. Project C vendors `lib/sha256`; its lock
   moves.
4. What to do. Re-copy it with the pin, and `lsc pkg lock` (N29).
   `hash.sha256(m).finish()` and `hmac.sha256(k, m)` need no import, and
   new code should prefer them. `lib/sha1` stays: there is no built-in
   SHA-1.
