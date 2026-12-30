# L8: a TLS 1.3 client, `lsc/tls`

Note, Nov 14 2026, on the constant-time checks: this file is the build
log of its parts, and each part's "checks" describe the checks of their
day. The Rust lsc went on Nov 10, and with it every check of
clang's code: tests/l8_tls.rs's select and swap checks,
tests/l8_crypto.rs's `cmov`/`csel` reads of the unit, and its ctgrind
and stack harnesses (tests/l8_crypto/ctgrind.rs and stack.rs). lsc
builds the `crypto` unit now, and tests/compiler_lsc_secrets.rs checks
that build: ctgrind of every entry on x86_64 with a negative control in
code only that entry calls, a stack probe of each step and entry, and
`hiddenMask`'s volatile store and load (part 3a, "Constant time and
secrets", item 6). It does not read lsc's code for a select or a branch
statically, and no timing test has measured it (risk 1).

Status, Nov 5 2026: parts 1 to 7 are built and integrated on branch
lsc/tls-2026-11 (see "Integration" below), not yet released; part 8's
`openssl s_server` interop is built on lsc/tls-interop ("Interop (part
8)"). Branch lsc/tls-harden fixes what the audits of Nov 5 found
("Integration", "The audits of Nov 5"):

| Part | What | Branch | Status |
| --- | --- | --- | --- |
| 1 | X25519 | an earlier branch | shipped in 2026-11; in the `crypto` unit since 3a |
| 2 | HKDF and the key schedule | an earlier branch | shipped in 2026-11 |
| 3a | the `crypto` namespace: X25519, ChaCha20-Poly1305 | lsc/tls-aead | merged (through lsc/tls-handshake) |
| 3b | AES-128-GCM in the same unit | lsc/tls-aes | merged (through lsc/tls-handshake) |
| 4 | records, handshake, `TlsStream`: `lsc/tls_client` | lsc/tls-handshake | merged; real hooks wired |
| 6a | `hash.sha384`, `lsc/bigint`, RSA | lsc/tls-bigint | merged (through lsc/tls-ecdsa) |
| 6b | ECDSA P-256 and P-384, the one `verify` | lsc/tls-ecdsa | merged |
| 5 | certificate checks: DER, X.509, the path, the host | lsc/tls-x509 | merged (through lsc/tls-roots) |
| 7 | the root store: `tls.parseRoots`, `lsc/tls_roots` | lsc/tls-roots | merged; review's major fixed |
| 8 | interop with `openssl s_server`, fuzzing | lsc/tls-interop, lsc/tls-fuzz | built: the `s_server` matrix, native and node (`tests/l8_tls_interop.rs`), and the seeded fuzzer ("Fuzzing (part 8)"); BoGo not built |
| 9 | https in `lsc/http`, `lsc/https`, IMAPS | lsc/tls-https | built ("https in lib/http", "Part 9, as built"); merged Nov 6 |

`tls_client.connect` now verifies real servers: the chain to the
system's roots, the host name and the CertificateVerify, natively and on
node. It completed a handshake and an HTTP/1.1 GET with 62 of the 68
hosts of the scout's survey on Nov 5; of the other 6, the four with no
X25519 now complete and two hold the request ("Integration",
"The live test"). The design dates from
Oct 13 2026 (part 1); the sections of each part below
keep their branch's text, and "Integration" says what changed since.
Facts about live servers come from `openssl s_client` (OpenSSL 3.0.13) on
build host A, Oct 13 2026. A claim not checked says "unverified".

Takeaways.

1. `lsc/tls` is a TLS 1.3 client in LightScript over a `Stream` that the
   caller connected, as `lsc/http` works today. It declares one
   capability, `random`. The caller passes the time and the trusted roots.
   Since part 4 (review round 3), the client is the package
   `lsc/tls_client`, which declares `random`; `lsc/tls` keeps parts 1
   and 2, X25519 and the key schedule, with no capability, as the
   2026-11 release shipped it (the maintainers' ruling 5). Where this
   plan says `tls.connect`, `tls.config` or `TlsStream`, read the
   client's.
2. A second package, `lsc/tls_roots`, reads the system's CA bundle with
   `fs.read` and `env`. The split follows from the grant rules: a package
   must use each capability it declares, and every importer must grant
   them (docs/p1-manifests.md:76-78 and 84-86).
3. The scope is the brief's, plus what real servers need. imap.gmail.com
   and our forge send chains signed with RSA PKCS#1 v1.5 and with
   ECDSA P-384 and SHA-384. So the work includes SHA-384 and a bignum.
   Part 6a added both: the built-in `hash.sha384`, beside the
   `hash.sha512` of stdlib S2-16, and the package `lsc/bigint`.
4. `lsc/http` gains an interface `Conn`. A `TlsStream` fits it by its
   methods, so https is `tls_client.connect`, then
   `http.send(t as http.Conn, ...)`. Under the maintainers' ruling 5 no
   existing program may break. Part 9 widens the
   client functions to `Stream | http.Conn` rather than doubling them or
   giving TLS as a real `Stream` (which read a cut connection as a whole
   body), and adds the package `lsc/https`: `https.fetch` and
   `https.connect`, with the system's roots ("https in lib/http", "Part
   9, as built").
5. Size: about 49 agent-hours after X25519, in eight more parts, plus
   about 10 for option B: about 59. Three parts need nothing and can
   start at once. The longest chain is 29 agent-hours, about 39 with B.
6. Constant time: option A for part 1, package code with masks, checked
   in the assembly by `tests/l8_tls.rs`. From part 3, option B:
   AES-GCM, ChaCha20-Poly1305 and X25519 move into runtime units behind
   a builtin namespace, as Ed25519 did (decided Oct 13 2026).
   lsc turns a select into a branch on x86_64, and no lsc check exists
   for package code: this is the main risk until part 3.
7. node runs the same code and gives the same bytes, with no constant-time
   claim. X25519 runs about 25 times slower there.
8. RFC 8446 makes secp256r1 key exchange a MUST. This design offered only
   X25519 at first; it now adds secp256r1 as a second key share in the
   first ClientHello ("Open questions", item 2).

## Integration (lsc/tls-2026-11)

Built on Nov 5 2026 on branch lsc/tls-2026-11, from lsc/tls-base
(676603ac), by three `git merge --no-ff` and the commits after them. Each
merge commit's message records how it resolved each conflict.

### The merges

1. lsc/tls-handshake (parts 3a, 3b and 4): no conflict.
2. lsc/tls-ecdsa (parts 6a and 6b): the conflicts were in the files both
   branches grew: src/check/crypto.rs (both comments kept),
   docs/script-mode.md (both packages listed), lib/tls/tests/main.lsc
   (both sets of cases; `main` gives `KeyScheduleError` too),
   tests/l8_tls.rs (one program builder that leaves out x25519.lsc and
   signature.lsc and takes lsc/sha256 and lsc/bigint), docs/reference.md
   (the SHA-384 notes) and this file (6b's risks renumbered 17 and 18).
3. lsc/tls-roots (parts 5 and 7), under option X ("Merging with part
   4"): lib/tls/signature.lsc is 6b's real `verify`, not part 5's
   placeholder; part 5's lib/tls/error.lsc gave way to tlserror.lsc;
   lib/tls depended on lsc/base64 too (until main retired it: see
   "Merging with main"); doc topics for both packages
   (src/doc.rs and compiler/lsc/doc_topics.lsc); locks and
   compiler/lsc/carried.lsc written again.

### Merging with main

forge/main at ba817bf7 (Nov 5), 484 commits past the base, merged into
the branch at 175affb5; its message records each resolution. What main
changed under the client:

1. Imports bind per file (N17). `lsc fix` added `import bigint` to
   lib/tls/ecdsa.lsc, `import tls` to four lib/tls_client files and
   to seven harness files, run on each harness program as
   tests/l8_tls_handshake.rs puts it together. tests/l8_tls.rs's
   program builder names each file of a module, so a file's imports
   bind in it alone.
2. lsc/base64 is retired (N26). The PEM reader calls
   `Bytes.fromBase64`, whose messages are lsc/base64's, and lib/tls
   no longer depends on it.
3. SHA-256 is the built-in's (N28): lib/sha256 calls `hash.sha256`
   and `hmac.sha256`. The key schedule's constant-time check now
   holds the built-in `compress256` to no select, and gives the
   built-in's other functions, src/hmac.lsc's and lib/sha256's two
   wrappers select budgets measured on build host D (clang 18), with every
   function of the four files in one list or the other.
4. On node, `hash` and `hmac` hand SHA-256 and SHA-512 to
   `node:crypto`. `hash.sha384` built its SHA-512
   state by hand, which the node engine cannot read, so SHA-384 and
   HMAC-SHA-384 now go to `node:crypto` too (algorithm 2 in
   src/jsgen/hashes.rs, src/jsgen-runtime-hash.js and lsc's
   `jsHashLine`), with known answers checked at load.
5. forge/main at 5da5a9f2, 514 commits on, merged at 33b17f35. Main's
   08aa75cc moved the built-in SHA-256's message schedule into
   `compress256`, which rolls it through sixteen locals from
   `words256`'s words, so the check now holds the schedule to no
   select as well. `schedule256`'s budget became `words256`'s, measured
   again with clang 18 on build host D: 31 selects on x86_64 (`cmovae` and
   `cmovo`) and 31 on arm64 (`csel`), each from a bounds or overflow
   check on the block's public offsets, as main's own comment on
   `words256` says. `schedule256` had 6 and 7. The TLS entry in
   docs/upgrading is N49, since main took N31 to N48.
6. No Python in the tree (the rule for new tooling is LightScript
   only): lib/tls_client/harness/handshake/trace.py and
   tests/l8_bigint/cases.py are gone. The files they wrote stay, with
   their provenance: trace.lsc's header names the RFC text's sha256
   and the commit that holds the script, and tests/l8_bigint/README.md
   does the same for cases.txt and its seed. tests/l8_bigint.rs no
   longer runs `python3`; it still checks every line of cases.txt.

### Decisions

1. Option X. `lsc/tls` owns parts 5, 6 and 7 and needs no capability;
   `lsc/tls_client` (capability `random`) calls two public functions of
   it. `tls_client.Roots` is gone: `Config.roots` and `config` take
   `tls.Roots`, which `tls.parseRoots` makes. A program that names roots
   depends on `lsc/tls` and grants it nothing.
2. The hooks are real. lib/tls_client/servercert.lsc calls
   `tls.serverKey(chain, host, roots, now_ms)` and passes its alert and
   message on; lib/tls_client/signature.lsc calls
   `tls.verifyCertificateVerify`. No placeholder or stub is left on a
   path that ships. The stubs live in lib/tls_client/harness/handshake
   and lib/tls/harness/x509/stub.lsc, and the tests build them into
   programs of the packages' files with `pub` dropped (the maintainers'
   ruling 3). `Config` has no field and `connect` no argument that skips
   a check, and nothing outside the two hooks reaches them.
3. Part 7's major (its review round 3): `Roots` no longer holds
   `parsed`, a list of parsed roots that a caller could edit field by
   field. `trustedRoots` parses `certificates` at each call, so a
   `Roots` trusts exactly the DER it shows, and never a distrusted root.
   It costs about 20 ms a handshake natively for macOS's 92 roots.
4. `serverKey` checks the leaf's key once the chain verifies
   (signature.lsc's `checkServerKey`): a key that no CertificateVerify
   scheme takes is a certificate fault, unsupported_certificate (43) for
   another kind, as DSA or P-192, and bad_certificate (42) for one that
   breaks the policy, as RSA-1024. Three x509-limbo cases that waited
   for part 6b now agree (webpki::forbidden-dsa-leaf,
   forbidden-p192-leaf and forbidden-weak-rsa-in-leaf).
5. `tls.verifyCertificateVerify(spki, scheme, content, signature)` takes
   only the four schemes of the maintainers' ruling 1; RSASSA-PKCS1-v1_5
   is illegal_parameter (47) before any key is read (part 6b's review,
   RFC 8446 section 4.4.3). The client also refuses a scheme it did not
   offer (47), and sends decrypt_error (51) for every other failure.
6. A distrusted root's subject and key on an intermediate, as a
   cross-sign carries them, ends that path in the search, with
   bad_certificate (42) and no signature spent (part 7's review, item 2).
   The list is keyed by the SHA-256 of the DER and of subject and
   SubjectPublicKeyInfo; a key alone is not (open, below).
7. part 5's stub (lib/tls/harness/x509/stub.lsc) now checks only the
   handmade certificates' 32-byte test signatures and gives every other
   signature, and an unknown algorithm, to the real `verify`. The oracle
   that stood in for part 6 (tests/x509-limbo/signatures.py and
   signatures.txt, from Python's `cryptography`) is gone.
8. Names in messages. A host the caller gave, or a dNSName a certificate
   holds, is quoted through names.lsc's `safeText`: each byte outside
   printable ASCII, and `"` and `\`, as `\xHH`, cut at 255 or 64 bytes.
   No message carries a line break or a terminal escape (part 4's and
   part 5's reviews); the handmade x509 cases check every message.
9. DER (part 5's review): a BIT STRING with no unused-bits octet, and a
   SEQUENCE or SET in primitive form, are malformed wherever they are.
   SET OF order is not checked, as Go does not.
10. Alerts (part 4's review, and the scout): an empty alert record is
    unexpected_message (10), as an empty handshake record is and as Go
    answers; one of 1 byte or 3 or more is decode_error (50). A
    close_notify in answer to the ClientHello names what the client
    offers (TLS 1.3, its two suites, X25519 and secp256r1), as
    handshake_failure does: some servers that share nothing with the
    ClientHello answer that way, as the servers with no X25519 did before
    secp256r1 was added as a second key share.
11. `close` bounds its close_notify write by `withTimeout`'s bound (part
    4's review), so a server that reads nothing cannot hold it.
12. `crypto` (part 3a's review): a seal whose result would pass 2^31 - 1
    bytes is a `CryptoError` on both targets; on node an all-zero X25519
    result is checked in the JS as well, and any throw of `final()` in
    an open is a tag mismatch, never an uncaught error.
13. lib/tls_client uses lib/tls's tlserror.lsc and names.lsc: lsc/tls
    exports `normalizeHost`, which checks the host before the
    ClientHello, and its alerts, and both packages give the one
    `tls.TlsError`. Earlier the client kept
    byte-for-byte copies of both files, so users saw a second
    `tls_client.TlsError`; naming it is now a compile error that says to
    write `tls.TlsError` (docs/upgrading).
14. The time of a handshake (the protocol audit, issue 1). `Config` no
    longer holds `now_ms`: `config(roots)` takes the roots alone, and
    `connect[random, clock]` reads `clock.nowMs()` as each handshake
    starts and puts it in the `Offer`, beside the random values it
    draws. A `Config` made once and kept checks each server at the time
    it connects, where it checked every server at the time it was made,
    so certificates that had expired since still verified. Only the
    internal entry `connectWith` takes a fixed time. lsc/tls_client
    declares `clock`, and its importers grant it (upgrade guide, N49).
15. RSA algorithm identifiers (the certificates audit, issue 3): a
    certificate's sha256-, sha384- and sha512WithRSAEncryption with the
    parameters absent (300b06092a864886f70d01010b, 0c, 0d), which RFC
    4055, section 5, has a verifier take as well as NULL, map to 0x0401,
    0x0501 and 0x0601, and RSASSA-PSS with either SHA-256
    AlgorithmIdentifier inside it absent of parameters (section 2.1)
    maps to 0x0804, as Go takes them (decided: the PSS forms go beyond
    the audit's ask). ECDSA with NULL parameters stays refused (RFC
    5758). Each stays an exact match on the DER, and certificates only.
16. keyUsage in DER (the certificates audit, issue 4): a named bit list
    has no trailing 0 bits (X.690, section 11.2.2), so a keyUsage whose
    last bit before the unused ones is 0, as 03 02 00 80 or 03 03 00 80
    00, is malformed (42), where it read the same bits as BER. Go takes
    them; the maintainers' ruling 4 asks for DER. The only such
    certificates found are two roots, Trustwave Global ECC P256 and P384
    (03 03 07 06 00), which macOS's /etc/ssl/cert.pem still holds and
    Mozilla removed: lib/tls/distrust.lsc lists both by their DER, so
    they were left out before. Ubuntu's 120-block bundle has none
    (decided: keep DER strict; a real chain refused for this would reopen
    it).
17. Crossed curve and hash in certificates (the integration review's
    follow-up 1): a certificate's ecdsa-with-SHA256 or -SHA384 names the
    hash, not the curve, so `verifyCertificateSignature` (signature.lsc),
    which chain.lsc now calls, verifies a P-384 key's SHA-256 signature
    and a P-256 key's SHA-384 one. OpenSSL 3.0's `req -x509 -newkey
    ec:...` signs a P-384 CA that way by default, and Go, BoringSSL and
    OpenSSL take both. A CertificateVerify still goes through `verify`,
    whose scheme names curve and hash together (RFC 8446, section
    4.2.3), and refuses a crossed pair with 43 (decrypt_error, 51, as the
    client sends it).
18. The handshake's bytes (the protocol audit, issue 3): at most
    1,114,112 bytes of records from the server, headers and padding
    included; the record that would pass it is unexpected_message (10)
    before it is opened. A server could pad 1-byte records to 16 KiB each
    and make the client open about 16,000 times the flight's bytes. At
    the client's own bounds a flight holds at most six messages, 589,848
    bytes with their headers (five of 65,536 and the Certificate of
    262,144), so the cap leaves 524,264 bytes, about 520 KB, for record
    headers, padding and change_cipher_spec records. (This said "twice
    the flight's 524,288 bytes of messages and 64 KiB" until the
    hardening's review counted the six; the cap is the same.)
19. `feed` is linear (the protocol audit, issue 2): it took the unread
    bytes whole into a new buffer at each call, so a record that came a
    byte at a time cost its length squared; it now appends to the
    buffer it holds, read from an offset, as `received` does.
20. Wipes (the certificates audit, issue 1). Natively the client zeroes
    in place: the handshake's traffic keys and secrets, its master
    secret and the X25519 and P-256 private keys once the handshake
    ends, done or failed, by an alert or by the `Stream`'s `IoError`
    (`wipeHandshake`; the private keys right after the shared secret
    too, and `connect`'s own copies once `connectWith` returns, in
    `connectWiping`, which the memory
    test's program calls too); the application keys too when the
    connect gives an `IoError`, as when the client's Finished cannot be
    sent (`wipeAbandoned`); the keys a KeyUpdate retires; and both
    directions' keys at `close` or a failure. The read and write paths
    take each direction's state from its channel as a struct the call
    alone holds (stream.lsc, `takeReceiving` and its kin), where they
    bound a copy and left the keys of the channel's value whole.
    "Risks", item 11, says what is left. Until the hardening's review
    (Nov 5), `connectWith` returned a failed or timed-out read, a server
    that closed and a failed write without `wipeHandshake`, so the
    handshake keys and the private key stayed in memory after such an
    `IoError` (its probe on build host E); `the_client_wipes_its_secrets_from_memory`
    now ends with a server that closes after its ServerHello. With the
    four `wipeAbandoned` calls taken out (build host D, Nov 5), both handshake
    keys stay there, once each, and the test fails.
21. Exact copies (the fuzz campaign of Nov 5, lsc/tls-fuzz): the path
    search leaves out a certificate that is byte for byte an earlier
    one, of the server's (after the bounds on what it sent) and of the
    roots, before it starts, as Go's CertPool.AddCert drops one
    (chain.lsc, bound 6). It took each copy as a candidate of its own,
    so x509-limbo's intermediate cycle with its two CAs sent 10 and 9
    times spent the whole budget of 100 signature checks, 0.42 s
    natively and 37 s on node, where one of each fails at once; the
    verdict was a failure either way. A test in tests/l8_tls_x509.rs,
    `exact_copies_of_certificates_cost_the_search_nothing`, replays the
    campaign's input (tests/l8_tls_fuzz/repeated-cas.txt) with and
    without the copies, natively and on node, and the handmade cases
    copies-before-a-path and copies-of-a-root find a path that the
    copies' checks used to hide.

### Tests

1. x509-limbo (tests/l8_tls_x509.rs): of its 213 cases, 143 agree with
   the expected result and 70 are listed in tests/x509-limbo/skipped.txt
   (38 out of scope, 32 deviations), down from 73. The 5 that waited for
   part 6b were judged with the real `verify`: three agree (item 4
   above) and the two RSA-2052 cases (webpki::forbidden-rsa-not-
   divisible-by-8-in-root and -key-not-divisible-by-8-in-leaf) are
   deviations: lsc/tls takes a modulus of any length from 2048 to 4096
   bits, as Go does, where webpki also asks for a multiple of 8. A new
   test builds lib/tls as it ships, with no stub, and checks that it
   gives every limbo case the harness's line. The handmade cases are 187,
   five of them new for decision 9 and a dNSName with control bytes,
   four for decision 16 and two for decision 21.
2. The real hooks (tests/l8_tls_handshake.rs,
   `the_real_hooks_check_the_server_natively_and_on_node`): the
   handshake with lib/tls_client's own servercert.lsc and signature.lsc,
   and a test PKI (lib/tls_client/harness/real/pki.lsc: an Ed25519 root
   and an Ed25519 leaf for example.com and *.example.com, from OpenSSL
   4.0, valid 2026 to 2036). The server signs its CertificateVerify with
   the leaf's key through `ed25519.key(seed).sign`. The cases: the root
   by `tls.parseRoots` and by hand; a wildcard name with the root sent
   too; the last millisecond of notAfter; a host the leaf does not name
   and one two labels under the wildcard (42); roots narrowed to another
   root (48); a distrusted root among the roots and empty roots (80);
   before notBefore and after notAfter (45); a leaf that is not a
   certificate, and the root as the leaf (42); a signature by another
   key, an Ed25519 signature sent as 0x0403, 0x0503 or 0x0804, and a
   stub's test signature (51); each RSASSA-PKCS1-v1_5 scheme (47).
3. The handshake cases (the stubs' program) gained the alert-length
   cases of decision 10 in the ServerHello, the flight and the session,
   the close_notify answer, and a host with a line break.
4. The live test, below.
5. The full runs (Nov 5). build host A, `cargo nextest run --workspace` at
   202eb4b7: 2,849 of 2,851 passed; the two failures are deviations 5
   and 6, and their two binaries passed whole after the fix (26 tests),
   as did l8_tls_roots and the users of tests/cpu_limit after the third
   commit (76). The Mac, `cargo test`: every failure is a known one
   (m4_limits' address-space budget, node_net's option names on node
   24, ot_lsc's headless Chrome), one of the two above, the PEM timing
   case (the third commit times it by CPU time), or a signal test
   (m13's default action, proc_terminal's two SIGINT cases) at a load
   of 90 to 200 that passed when run again. `lsc test lib`: 18 of 18
   natively on both; on node 17 and 1 skipped (lib/jsonpath/tests is
   native only) on build host A, and the same on the Mac once lib/ot/tests had
   20 minutes, not 5 (452 s by the clock and 78 s of CPU at load 55).
   Every package.lock passes `lsc pkg lock --check`.

### The audits of Nov 5

Two audits (protocol and parsers; certificates and crypto) and the
integration review left these. Branch lsc/tls-harden fixed or recorded
each, with a test built on the auditors' inputs:

| Source | Issue | Done |
| --- | --- | --- |
| protocol, 1 (medium) | `Config` froze `now_ms` | fixed (decision 14): tests/l8_tls_handshake.rs's real hooks keep one `Config` across a handshake inside the leaf's validity (done) and one after it (45), and connect through `connect` itself, natively and on node |
| protocol, 2 | `feed` copied the unread bytes at each call | fixed (decision 19): `feed_is_linear_in_a_record_that_comes_a_byte_at_a_time` (lib/tls_client/harness/feed) feeds the same bytes a byte at a time in records of 16,406 and of 2,050 bytes, and the larger must take less than twice the CPU time; on build host C, 54 and 144 ms natively, 0.86 and 1.1 s on node |
| protocol, 3 | no bound on a handshake's bytes | fixed (decision 18): the flight cases at the bound (done) and one byte past it (10), and the trace's flight a byte a record, each padded to 16,385 bytes (10), natively and on node |
| certificates, 1 | secrets not wiped | partly fixed (decision 20): `the_client_wipes_its_secrets_from_memory` reads the process's memory (Linux, native); the rest is "Risks", item 11 |
| certificates, 2 | test coverage | fixed: ctgrind runs the audit's additions (a peer point with its top bit set, both AEADs with a secret nonce, 1,000 bytes and a 33-byte AAD); 20 RSA keys of odd sizes (tests/l8_tls/rsa_odd_moduli.*), natively and on node; Wycheproof's Ed25519 file at upstream's d17cc89f, 210 cases, 29 of them "acceptable"; ChaCha20-Poly1305 against OpenSSL at every length to 272 bytes and at 16,383 to 16,385 |
| certificates, 3 | RSA identifiers with absent parameters | fixed (decision 15) |
| certificates, 4 | keyUsage with trailing 0 bits | fixed (decision 16), with handmade cases |
| integration, 1 | crossed curve and hash | fixed (decision 17) |
| integration, 3 | the copies of names.lsc and tlserror.lsc | fixed: the copies are gone (decision 13) |
| integration, 4 | `serverKey` parses the roots at each connect | kept, measured: "Risks", item 28 |
| fuzz campaign (low) | exact copies of CAs spend the signature budget | fixed (decision 21): the campaign's input replayed with and without the copies, natively and on node, and two handmade cases |

The certificate fixes are checked with real signatures: a script from
the certificates audit's der.py made tests/x509-audit's 27
chains with Python's `cryptography` (RSA with NULL and absent
parameters, PSS in its four forms, ECDSA with NULL, keyUsage in DER and
not, a P-384 root and intermediate signing with SHA-256, and controls: a
flipped signature, another key, a SHA-1 identifier), and
`audit_certificates_as_lib_tls_ships` runs them through lib/tls as it
ships, natively and on node. tests/l8_tls/verify_cases.lsc checks a
crossed signature both ways: taken as a certificate's, refused (43) by
`verify`. The repo keeps no Python tooling ("Merging with main", item
6), so that script and the one that wrote tests/l8_tls/rsa_odd_moduli.*
are not in the tree: `git show 1e66f9c7:tests/x509-audit/gen.py` and
`git show 1e66f9c7:tests/l8_tls/rsa_odd_moduli.py` have them.

The merge with lsc/tls-2026-11 at 6f6f5b1e (part 8, and main at
9b05d042), again at c324043c (main at e44e4d47, which made the TLS
entry N44), and with main at ebfc7e2d (the entry is N49),
brought part 8's programs onto the new API:

1. The interop program (tests/l8_tls_interop/) calls `config(roots)`
   and `connect[random, clock]`, and its manifest grants `tls_client`
   `random` and `clock`. It can no longer pass a time, so the matrix's
   "after notAfter" and "before notBefore" connect at the clock's time
   to P-256 leaves whose validity `openssl ca -startdate -enddate`
   puts in 2020 and in 2040 ("Interop (part 8)", "The matrix").
2. The P-384 chain signed with ecdsa-with-SHA256 connects (decision
   17), where the matrix pinned 43 ("Interop (part 8)", finding 1).
3. The fuzzer (fuzz/tls) puts the time in each `Offer`, as `connect`
   does, and calls `config(roots)`; its manifest is lib/tls_client's,
   `[random, clock]`. It draws the same numbers as before.
4. `regression_repeated_cas_spend_the_signature_budget`
   (tests/l8_tls_fuzz.rs) runs, no longer ignored: decision 21 drops
   the copies ("Risks", item 27).

### The live test

tests/l8_tls_live.rs, ignored by default since it needs the network:

    cargo test --test l8_tls_live -- --ignored --nocapture

Its program (tests/l8_tls_live/main.lsc) is a package that depends on
lsc/tls, lsc/tls_client and lsc/tls_roots as any caller would: it reads
the system's roots with `tls_roots.systemPem` and `tls.parseRoots`,
calls `tls_client.connect` with ALPN `http/1.1`, sends `GET /` with
`Connection: close` and reads the response to its end, or reads
imap.gmail.com:993's `* OK` greeting. Its built-in hosts are the brief's
public four (the brief's fifth, our forge, is added with
`LSC_TLS_LIVE_EXTRA`) and every public host of the scout's survey that
answers TLS 1.3; `LSC_TLS_LIVE_TAILNET=<the Mac's tailnet name>` adds
three ports of the Mac's tailnet name. The runs below predate that split:
they checked 66 hosts, and the Mac's two tailnet ports.

| Run | Hosts | Whole exchange | Handshake only | No X25519 (out of scope earlier) | Bugs |
| --- | --- | --- | --- | --- | --- |
| Mac (arm64), native | 68 | 62 | 2 | 4 | 0 |
| Mac (arm64), node 24.16 | 68 | 62 | 2 | 4 | 0 |
| build host A (x86_64 Ubuntu), native | 66 | 60 | 2 | 4 | 0 |
| build host A (x86_64 Ubuntu), node 22.23 | 66 | 60 | 2 | 4 | 0 |

The Mac runs also checked the Mac's two tailnet ports (then with
`LSC_TLS_LIVE_TAILNET=1`); build host A has no route to those two
ports, and its 66 are the Mac's other 66, with the same verdicts. The
Mac's /etc/ssl/cert.pem gave 92 roots (36 skipped); build host A's
/etc/ssl/certs/ca-certificates.crt gave 117 (12 skipped). The logs:
tests/l8_tls_live.rs writes each run's lines with `LSC_TLS_LIVE_LOG`,
and the IMAP greeting is cut before " from ", so no client address is
kept. These runs predate the secp256r1 key share; the four hosts in the No X25519 column
now give the whole exchange (item 1).

1. No X25519: sqs.us-east-2, sts.us-east-2 and sns.us-west-2 on
   amazonaws.com, and my.1password.com, have no X25519 (sts.us-east-2
   takes secp256r1, secp384r1 and secp521r1 by `openssl s_client -groups`
   on PR host B, Nov 18 2026; the others unverified). Until secp256r1 was added, the
   client offered no other group, and each answered with close_notify;
   now each takes the client's secp256r1 share and the exchange
   completes.
2. Handshake only: www.amtrak.com and www.united.com (Akamai, both
   ChaCha20-Poly1305) complete the handshake and then hold the GET with
   no answer. curl over OpenSSL with the test's User-Agent waits the same
   20 s and gets nothing, and with its own gets 403 at once, so it is
   the servers' handling of an unknown User-Agent, not lsc/tls.
3. 16 of the 62 servers (Google's front ends, increase.com,
   bcr.bazel.build, www.sqlite.org) end a `Connection: close` response
   with a TCP close and no close_notify, and `read` gives
   `IoError(kind: "closed")` after all the data, as RFC 8446 section 6.1
   asks. A reader must end a response by its framing, its length or its
   chunks, never by the close (part 9; "Risks", item 25).
4. The scout's findings hold: P-256 leaves sign with 0x0403 and RSA
   ones with 0x0804 (to 4096 bits, github.com's other certificate); the
   Mac's /etc/ssl/cert.pem, which lacks ISRG Root X2, still verifies
   ntfy.sh and www.sqlite.org through the cross-sign by ISRG Root X1; and
   www.sqlite.org and resy.com choose no ALPN protocol, which gives
   `t.alpn` null. On the Mac a handshake took 20 to 300 ms natively,
   and 0.16 to 1.8 s on node (part 6b's ECDSA and part 6a's RSA there;
   "Risks", item 9). On build host A, at a load of about 110 on 64 cores, it
   took 36 to 437 ms natively (median 118 ms) and 0.5 to 5.0 s on node
   22 (median 2.3 s).

### The reviews' open issues

Each part's review left issues; the integration fixed or recorded each.

| Part | Issue | Done |
| --- | --- | --- |
| 3a | a seal past a `Bytes`'s size | fixed: `CryptoError` (decision 12), and an ignored test of 6 GiB |
| 3a | the secret drop zeroes the length, not the capacity | documented: reference.md, "Crypto", item 12, and "Risks", item 20 |
| 3a | node's X25519 trusts OpenSSL for the all-zero check | fixed (decision 12) |
| 3a | node's open knows a forgery by OpenSSL's message | fixed (decision 12) |
| 3a | no select control for the whole unit; ThinLTO compiles it otherwise | open: "Risks", item 21 |
| 3a | the full nextest of 6e819476 | run on build host A for the integration ("Tests" of the commit) |
| 3b | reference.md's speeds were the unit's | fixed: item 16 gives the program's |
| 3b | DIT on arm64 | open: "Risks", item 19 |
| 3b | the review's ctgrind and stack drivers; the macOS ISA triples | open: "Risks", item 24 |
| 6a | the cost of the largest exponent | documented in rsa.lsc and "Risks", item 22 |
| 6a | PKCS#1 v1.5 only for certificates | fixed (decision 5); rsa.lsc says so |
| 6a | `BigInt`'s `==` on a value built by hand | documented: bigint.lsc and reference.md |
| 6a | menus.rs's MOD_POW_HELP comment | fixed |
| 6b | PKCS#1 v1.5 in a CertificateVerify | fixed (decision 5), with cases in verify_cases.lsc and the real hooks' |
| 6b | r or s out of range had no reason of its own | fixed: "the ECDSA signature's r or s is not in [1, n - 1]" |
| 6b | the signature budget on node | documented: "Risks", item 22 |
| 6b | the hosted stack's hot split | routed: "Risks", item 18 |
| 6b | three dead lines of tests/l8_tls.rs | fixed |
| 5 | an empty BIT STRING; a primitive SEQUENCE or SET | fixed (decision 9) |
| 5 | control bytes in a dNSName's message | fixed (decision 8) |
| 5 | iPAddress constraints | fixed: the checker enforces them ("Risks", item 4) |
| 5 | one `verify` for chains and CertificateVerify | done: "The interface" and decision 5 |
| 7 | the editable `parsed` (major) | fixed (decision 3) |
| 7 | a distrusted key on an intermediate | fixed (decision 6) |
| 7 | distrust by the key alone | open: "Risks", item 23 |
| 7 | TUBITAK's constraint, email-only roots | recorded: "Risks", item 23 |
| 7 | reference.md's items on `Roots` and `serverKey` | fixed with the TLS section |
| 4 | close's write had no bound | fixed (decision 11) |
| 4 | an empty alert record | fixed (decision 10) |
| 4 | the host in `refused`'s message | fixed (decision 8) |
| 4 | `lsc fmt --check` claim | fixed: every `.lsc` file of lib/tls, lib/tls_client, lib/tls_roots, lib/bigint and the TLS tests is formatted, but lib/tls/distrust.lsc, whose one-line entries tests/l8_tls_roots.rs reads |

### Deviations from the plan, and why

1. `tls.Roots` has no `parsed` (decision 3); "Merging with part 4", item
   1, wrote it with one.
2. The doc's live check (the old "Tests", item 4) named three hosts; the
   integration's runs every host of the scout's survey.
3. Part 8's `openssl s_server` interop ("Tests", item 3) was not built
   in the integration; lsc/tls-interop built it since ("Interop (part
   8)"). Fuzzing the handshake stays part 8's.
4. lsc builds the RSA and verify vectors programs (tests/l8_tls.rs) on
   a copy of lib/tls without x25519.lsc. Part 3a's lsc gap ("lsc", item
   2) reaches lib/tls once the merge brings x25519.lsc's
   `crypto.engineX25519` into it, and lsc lowers every function of a
   package, used or not. Nothing else in lib/tls calls x25519.lsc. The
   copy went away with lower_crypto.lsc (Nov 6 2026): lsc builds them
   on lib/tls itself.
5. In a node library build the Rust lsc refuses lib/tls_client's exports (on
   lsc/tls-handshake, `connect` takes `random`; now, first, `config`
   takes another module's `tls.Roots`). Until the merge with main,
   lsc's checker stood aside at TlsStream's `tryReceive` (S1-12) before
   it got that far, so tests/compiler_lsc_n13_tools.rs (gone from main) listed the
   package in a `STANDS_ASIDE_AS_A_LIBRARY` of its own. A later change on main gave
   lsc S1-12's bounded waits, lsc now refuses the exports with the Rust lsc's
   line, and lib/tls_client left the list. Part 9 listed lib/https
   there while lsc stood aside at `within(ms:)`; main's lsc checks
   `within` now (S1-13), so lsc matches the Rust lsc on lib/https, lib/https/tests
   and part 9's help programs, and no list names them (main at
   dc59cb3a).
6. tests/l8_tls.rs's key schedule budget for sha256's `shaUint64` on
   x86_64 is 1, not 0. With parts 5 to 7 linked into the test's program,
   clang gives the function code of its own: `n.to(uint64, checked) ?:
   0` as one `cmovg` on sha256Pad's length, which is public. Where it is
   inlined, the same select counts in sha256Pad's budget.

## Interop (part 8)

Built on Nov 5 2026 on branch lsc/tls-interop, from lsc/tls-2026-11
(c005531a). It is "Tests", item 3: the client against `openssl
s_server`, natively and on node. Fuzzing and BoGo are not built (see
"BoGo" below).

### What runs

1. tests/l8_tls_interop/ is a package that depends on lsc/tls and
   lsc/tls_client as any caller does (`tls_client` granted `random`
   and `clock`).
   Its `connect` mode reads roots from a PEM file (`fs.readTextStrict`, since
   `fs.readBytes` is not on node), calls `tls_client.connect` through the
   public API at the clock's time, sends `GET / HTTP/1.0` and reads
   the answer to its close_notify. No internal entry is used.
2. tests/l8_tls_interop.rs makes a throwaway PKI with `openssl` in a
   scratch directory: a root and a leaf for `localhost` of each kind
   (P-256 and P-384 signing with their own hash, RSA-2048, RSA-4096,
   Ed25519), a P-256 leaf under an intermediate, a P-384 root and leaf
   signed with ecdsa-with-SHA256 (OpenSSL 3.0's default for `req -x509`
   with a P-384 key), an RSA-1024 leaf, two P-256 leaves dated outside the
   present (`openssl ca -startdate -enddate`: valid in January 2020 only,
   and from January 2040), and a root that issued nothing.
   Each case gets its own `s_server -accept 127.0.0.1:0 -naccept 1
   -trace`, four at a time.
3. Each positive case checks the client's line (the ALPN protocol and
   the suite that `-www`'s page names), the CertificateVerify scheme in
   the server's trace, and that the trace holds no alert but
   close_notify. Each negative case checks the alert `connect` gives,
   and in the trace that the server received that alert (the client's)
   or sent it (the server's), so the alert on the wire is checked, not
   only the error.
4. Two cases need a proxy, which the test runs between the client and
   the server. "A flipped record" flips one bit of the tag of the
   server's first protected record. "A bad Finished" reads the server's
   handshake traffic secret from `s_server -keylogfile`, opens the
   server's protected records with the program's `reseal` mode
   (tests/l8_tls_interop/reseal.lsc: lsc/tls's `trafficKeys` and the
   builtin `crypto`), flips the last byte of the Finished's verify_data
   and seals that record again under the same key and number.
5. It needs OpenSSL 3 or later (`-trace`, `-keylogfile`): `LSC_OPENSSL`,
   else the first `openssl` on PATH that is one (macOS's /usr/bin/openssl
   is LibreSSL; Homebrew's comes later on the Mac's PATH). Without one,
   or without `node` for the node run, the test prints a line and
   passes, but fails when `CI` or `LSC_CI_HOME` is set and non-empty. `LSC_TLS_INTEROP_TRACE=1` adds the
   server's trace to a failing case.

### The matrix

build host E (x86_64 Ubuntu, OpenSSL 3.0.13, node 26.4.0) and build host C (the same,
node 22.23.3), Nov 5 2026, at daab7c9e. Every cell gave what the case
expects, natively and on node, on both hosts, with the same line. Three
rows changed with the merge into lsc/tls-harden ("Integration", "The
audits of Nov 5"): the time cases connect at the clock's time to leaves
dated outside it, where they passed a time 40 days on or a day back, and
the crossed P-384 chain gives the page. The three secp256r1-share rows (P-256,
X25519 and P-384 only) ran on PR host B on Nov 17 2026, natively and on
node.

| Case | Server | Client gives | Trace | Native | Node |
| --- | --- | --- | --- | --- | --- |
| P-256, each suite | `-ciphersuites` one, `-alpn http/1.1`; client offers h2, http/1.1 | the page; alpn http/1.1 | 0x0403 | pass x2 | pass x2 |
| P-384 (SHA-384), each suite | the same | the page | 0x0503 | pass x2 | pass x2 |
| RSA-2048, each suite | the same | the page | 0x0804 | pass x2 | pass x2 |
| RSA-4096, each suite | the same | the page | 0x0804 | pass x2 | pass x2 |
| Ed25519, each suite | the same | the page | 0x0807 | pass x2 | pass x2 |
| P-256 through an intermediate | sends leaf and intermediate | the page | 0x0403 | pass | pass |
| ALPN offered, the server has none | | alpn none | | pass | pass |
| ALPN on the server only | `-alpn http/1.1` | alpn none | | pass | pass |
| ALPN with no protocol in common | `-alpn h2`; client offers http/1.1 | 120, received | sent 120 | pass | pass |
| unknown CA | roots: another CA | 48 | received 48 | pass | pass |
| wrong host | host example.com | 42 | received 42 | pass | pass |
| after notAfter | a leaf valid in January 2020 only | 45 | received 45 | pass | pass |
| before notBefore | a leaf valid from January 2040 | 45 | received 45 | pass | pass |
| a TLS 1.2 server | `-tls1_2` | 70, received | sent 70 | pass | pass |
| P-256 only | `-groups P-256` | page | 0x0403 | pass | pass |
| X25519 only | `-groups X25519` | page | 0x0403 | pass | pass |
| P-384 only | `-groups P-384` | 40, received | sent 40 | pass | pass |
| a HelloRetryRequest | `-stateless` (an HRR with a cookie) | 40 | an alert record, not decoded | pass | pass |
| PKCS#1 v1.5 only | `-sigalgs rsa_pkcs1_sha256` | 40, received | sent 40 | pass | pass |
| an RSA-1024 leaf | `-cipher DEFAULT:@SECLEVEL=0` | 42 | received 42 | pass | pass |
| P-384 signed with ecdsa-with-SHA256 | | the page (finding 1; 43 before lsc/tls-harden) | 0x0503 | pass | pass |
| a flipped record | proxy | 20 | received 20 | pass | pass |
| a bad Finished, each suite | proxy, `-keylogfile` | 51 | received 51 | pass x2 | pass x2 |

"Tests", item 3.3.4 left open which alert OpenSSL 3.0.13 sends to a
TLS 1.3-only ClientHello under `-tls1_2`: protocol_version (70).

The runs, each in a fresh clone of daab7c9e (`ulimit -n 8192`):

1. build host E, at a load of about 200 on 48 cores: `cargo fmt --check` and
   `cargo clippy --tests` clean, with no warning in the workspace;
   `cargo test --test l8_tls_interop`, 2 of 2 in 128 s; the other l8
   binaries (l8_bigint, l8_crypto, l8_tls, l8_tls_handshake,
   l8_tls_roots, l8_tls_x509 and l8_tls_live), 54 passed, none failed,
   and 7 ignored by default, the live test among them.
2. build host C, at a load of about 190: `cargo test --test l8_tls_interop`, 2
   of 2 in 34 s, its node run on node 22.23.3.

### Findings

No crash, hang or wrong alert. Three findings, each pinned by a case
above that expects today's behaviour:

1. Crossed curve and hash ("Risks", item 17). A P-384 issuer that signs
   with ecdsa-with-SHA256 was refused with 43 ("signature algorithm
   0x0403 needs a P-256 key, not a P-384"). Input: OpenSSL 3.0's
   `openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-384` and
   `openssl x509 -req` with no digest flag, which sign with SHA-256. Go,
   BoringSSL and webpki take such a chain. This answers item 17's
   "whether any does": default-made private CAs do. lsc/tls-harden takes
   it (decision 17 of "Integration"), and since the merge the case
   expects the page.
2. A HelloRetryRequest that asks only for a cookie (`s_server
   -stateless`) is refused with handshake_failure (40), as part 4 built
   for every HRR ("What the client sends and checks", item 3.1). RFC
   8446 section 4.1.4 expects a second ClientHello with the cookie; a
   server that demands one (OpenSSL's stateless mode, a server under
   load that wants proof of the client's address) cannot be reached.
   See "Risks", item 26.
3. A message. A server that shares no signature algorithm (`-sigalgs
   rsa_pkcs1_sha256`) answers the ClientHello with handshake_failure, and
   the client's message says the server "shares no TLS version, cipher
   suite or group with lsc/tls": the cause was the signature algorithms,
   which the message does not name. The alert is right. Input: the
   matrix's "PKCS#1 v1.5 only" case.

### BoGo

BoringSSL's test runner (ssl/test/runner, which rustls runs through its
bogo shim) is not feasible within a day here; the verdict, and what it
would take. The runner's and the shim's details below are from
BoringSSL's and rustls's sources as of 2025, not checked against a
current checkout (unverified):

1. Toolchain. The runner is Go; none of build host C, build host D, build host E or the Mac has
   Go. It needs a Go install and a pinned BoringSSL checkout on a build
   host (the runner only; BoringSSL's C need not build).
2. An internal entry the shim can use. The runner's servers present test
   certificates that no root the shim is given verifies and that name
   no host the client must check; bssl_shim verifies nothing unless
   `-verify-peer`. The public API cannot skip the check (the maintainers'
   ruling 3), so the shim must be a harness program, as
   tests/l8_tls_handshake.rs builds them: lib/tls_client's files with
   `pub` dropped and a servercert.lsc that takes the leaf's key without
   the chain, which needs lib/tls's X.509 parser in the same program, as
   tests/l8_tls_x509.rs builds it. Many flags also check what was
   negotiated (`-expect-version`, `-expect-curve-id`,
   `-expect-peer-signature-algorithm`, `-expect-cipher`), which
   `TlsStream` does not show (only `alpn`); the harness program can read
   the state, at the cost of a test-only path into internal fields.
3. The shim: a LightScript program that connects to `-port`, writes the
   8-byte `-shim-id`, runs the handshake, echoes the runner's data with
   each byte XORed with 0xff, and handles about 30 flags (`-host-name`,
   `-advertise-alpn`, `-expect-alpn`, `-min-version`, `-max-version`,
   `-curves`, `-verify-prefs`, `-shim-writes-first`,
   `-check-close-notify`, `-shim-shuts-down`, `-key-update`,
   `-read-size`, `-async`, ...), exiting 89 (unimplemented) for every
   other flag, so that `-allow-unimplemented` skips those tests.
4. A config JSON for `-shim-config`: DisabledTests for what is out of
   scope (TLS 1.2 and earlier, DTLS, QUIC, server tests, resumption,
   PSK and 0-RTT, client certificates, every HRR, groups other than
   X25519 and secp256r1, AES-256-GCM), and an ErrorMap, or
   `-loose-errors`, for the runner's expected error strings. The runner checks the alert the shim
   sends too (expectedLocalError), which is what makes it worth having.
5. Triage. Of the runner's several thousand tests, the TLS 1.3 client
   ones that remain after item 4 each need a pass or a reason in the
   expected-failure list; rustls's list took many rounds.

Estimate: about half a day for items 1 to 3 and one to two days for
items 4 and 5, so two days in all. The client's narrow scope (no HRR, no
resumption, two groups, no client certificates) leaves most of the
runner's TLS 1.3 client tests out of scope, which lowers the yield. The
`s_server` matrix above and the handshake harness's cases cover the
alerts of the in-scope paths. Default: build it after part 9, with
fuzzing ("Tests", item 6).

### Deviations from the plan, and why

1. The plan put the interop in tests/l8_tls.rs; it is a binary of its
   own, tests/l8_tls_interop.rs, since it needs `openssl` and a test
   program apart from the vectors.
2. The bad Finished runs against `s_server`, resealed with its key log,
   not on RFC 8448's trace with the internal entry: the trace's case is
   in the handshake harness already, and this one checks the public API
   and the alert OpenSSL receives.
3. Cases the plan did not list: RSA-4096 and Ed25519 leaves, an
   intermediate, P-384 with SHA-256, before notBefore, three ALPN cases,
   P-256 only, X25519 only and P-384 only (P-256 only gave 40
   before secp256r1 was offered), an HRR, PKCS#1 v1.5 only, and an RSA-1024 leaf.
4. The test passes without OpenSSL 3, and LibreSSL does not count,
   since `-trace` and `-keylogfile` are OpenSSL's.

## Scope

1. In scope, a client only:
   1. TLS 1.3, RFC 8446 [1];
   2. the suites TLS_AES_128_GCM_SHA256 (0x1301) and
      TLS_CHACHA20_POLY1305_SHA256 (0x1303) [4, 12];
   3. key exchange with X25519 (group 0x001d) [3] and, since it was added,
      secp256r1 (group 0x0017), a second key share in the first
      ClientHello;
   4. CertificateVerify with ecdsa_secp256r1_sha256 (0x0403) and
      rsa_pss_rsae_sha256 (0x0804), and, as the maintainers ruled for
      part 6b, ecdsa_secp384r1_sha384 (0x0503) and ed25519 (0x0807);
   5. a certificate chain to a trusted root, by a subset of RFC 5280 [8];
   6. the host name check of RFC 9525 [7], which replaces RFC 6125 [6]:
      a DNS-ID in subjectAltName only, and a wildcard only as the whole
      left-most label;
   7. SNI, the server_name extension of RFC 6066 [13];
   8. ALPN, RFC 7301 [14]: the client offers a list, and `t.alpn` gives
      the server's choice.
2. Added, because real chains need them:
   1. certificate signatures with sha256WithRSAEncryption
      (rsa_pkcs1_sha256, 0x0401). RFC 8446 section 9.1 makes it a MUST.
      imap.gmail.com's intermediate WR2 is signed so by GTS Root R1;
   2. certificate signatures with ecdsa-with-SHA384 on P-384.
      our forge's intermediate WE1 is signed so by GTS Root R4, and
      github.com's intermediate is too. 35 of the 121 roots in build host A's
      bundle have P-384 keys;
   3. so SHA-384 and SHA-512, which share one code, and a bignum for RSA.
3. Out of scope:
   1. a server;
   2. TLS 1.2 and older, with no fallback;
   3. client certificates;
   4. 0-RTT and resumption: a NewSessionTicket is read and dropped;
   5. revocation (OCSP, CRLs);
   6. a host that is an IP address: `connect` refuses it with a
      `TlsError`;
   7. bare metal: a freestanding program may use only `log`, `task` and
      `arch` (src/check/freestanding.rs:124-126), so it has no `random`.
4. A server with only TLS 1.2 fails with a named error, and the client
   never retries with an older version (RFC 8446 Appendix D.1).
   1. The client offers only TLS 1.3 suites, so such a server finds no
      suite. It answers the ClientHello with an alert:
      1. handshake_failure (40): tls-v1-2.badssl.com:1012 does this [23];
      2. or protocol_version (70), if it reads supported_versions.
   2. An alert before any ServerHello gives a `TlsError` that names the
      alert and says that the server shares no version, suite or group.
      The client cannot tell these three causes apart.
   3. A ServerHello with no supported_versions extension gives
      protocol_version (70) from the client (RFC 8446 section 4.1.3 and
      Appendix D.1).
   4. The downgrade sentinel in the ServerHello random (`44 4F 57 4E 47
      52 44` then `01` or `00`, section 4.1.3) gives illegal_parameter
      (47).

## The API

    // package lsc/tls_client, capabilities: [random] (lsc/tls until
    // part 4's review round 3; see "The record layer and the handshake
    // (part 4)", "Deviations", item 5)
    tls.parseRoots(pem: Bytes | List<Bytes>) -> Roots | TlsError   // lsc/tls, part 7
    tls_client.config(roots: tls.Roots) -> Config
    cfg.withAlpn(protocols: List<str>) -> Config
    cfg.withTimeout(ms: int) -> Config
    tls_client.connect[random, clock](s: Stream, host: str, cfg: Config) -> TlsStream | tls.TlsError | IoError
    t.read(max: int, timeout_ms: int | null) -> Bytes | IoError | null
    t.write(bytes: Bytes) -> null | IoError
    t.close()
    t.alpn                                   // str | null

    // package lsc/tls_roots, capabilities: [fs.read, env]
    tls_roots.systemPem[fs.read, env]() -> List<Bytes> | IoError

    // package lsc/tls, the error of both packages (decision 13 of
    // "Integration")
    pub error struct TlsError:
      alert: int in 0..255
      message: str

1. `tls_client.connect` takes a connected `Stream`, as `http.send` does
   (docs/l6-http.md, "Scope", item 1).
   1. It writes the ClientHello and reads the server's flight.
   2. It checks the chain, the host name and the CertificateVerify, then
      sends the client Finished.
   3. On an error it sends the alert, closes the `Stream`, and gives a
      `TlsError` or an `IoError`.
2. The caller passes the roots; `connect` reads the time from `clock`
   as each handshake starts (decision 14 of "Integration", after the
   protocol audit of Nov 5: the plan's `config(roots, now_ms)` froze the
   time in a `Config` that a program keeps).
   1. So `lsc/tls_client` declares `random` and `clock`, and needs no
      `fs` or `env`; a caller with its own roots grants it those two.
   2. Only a test fixes the time, through the internal entry
      `connectWith`: the RFC 8448 certificates expired on 2026-07-30,
      and an expiry test passes a time after `notAfter`.
3. A package function that does `Stream` I/O was called with `=`, as
   `http.send` was: with `<=` the checker said "nothing to wait for:
   `tls.connect` does not do I/O" (checked in a scratch build). Since
   rule S9 such a call takes `<=`
   (docs/upgrading/next/a-call-of-your-own-function-that-waits.md).
4. `read`, `write` and `close` mirror the `Stream` methods
   (docs/reference.md:914-916).
   1. `timeout_ms` is a plain parameter, `null` for none, where a
      `Stream` takes an optional named one.
   2. `read` gives `null` after the server's close_notify. A TCP end with
      no close_notify is an `IoError`, so a cut connection never reads as
      a whole one (RFC 8446 section 6.1).
   3. `close` sends close_notify, then closes the `Stream`.
5. The connection state lives in channels.
   1. The keys, the sequence numbers and the buffered plaintext change
      with each record.
   2. A method that takes `self` cannot change a field. A copy of the
      struct must never reuse a nonce.
   3. So the state sits in a `Channel<State>(capacity: 1)`. A method
      takes the state out, uses it, and puts it back. Copies share the
      channel.
   4. `close` takes the state and closes the channel, so a later read
      gives an `IoError`.
   5. The design uses two channels, one per direction, so a read that
      waits on the network does not block a write from another task. A
      KeyUpdate from the server takes the write channel too (RFC 8446
      section 4.6.3). The scratch build used one channel; part 4 built
      the two-channel form.
6. The handshake is a state machine with no I/O: it takes bytes and gives
   bytes to send. `connect` runs it on the `Stream`. The RFC 8448 tests
   and the fuzzer feed it directly, through an internal entry that sets
   the client random and the key share.

A program that uses both packages. It is cut down from a scratch build
that ran on native and on node with stub bodies in `lsc/tls`, which part
4's review round 3 renamed here to `lsc/tls_client`.
`cfg.withTimeout` and `bundlePaths` were not in that build:

```lsc
// tls_roots/roots.lsc: package lsc/tls_roots, capabilities [fs.read, env]
pub fn systemPem[fs.read, env]() -> Bytes | IoError:
  named = env.get("SSL_CERT_FILE")
  if named is IoError: return named
  if named is str:
    text <= fs.readTextStrict(named)
    if text is str: return text.bytes()
    return text
  for path in bundlePaths():
    found <= fs.readTextStrict(path)
    if found is str: return found.bytes()
  IoError(message: "no CA bundle found")

// app/package.lsc
Package(
  name: "lsc/app"
  version: "0.1.0"
  capabilities: [net, log, random, fs.read, env, clock]
  deps: [
    Dep(name: "http", path: "../http")
    Dep(name: "tls", path: "../tls")
    Dep(name: "tls_client", path: "../tls_client", grant: [random, clock])
    Dep(name: "tls_roots", path: "../tls_roots", grant: [fs.read, env])
  ]
)

// app/main.lsc
fn client[net, random, fs.read, env, clock](host: str, port: Port) -> int:
  pem <= tls_roots.systemPem()
  if pem is IoError: return -5
  roots = tls.parseRoots(pem)
  if roots is tls.TlsError: return -6
  cfg = tls_client.config(roots).withAlpn(["http/1.1"])
  s <= net.connect(host, port)
  if s is IoError: return -2
  t <= tls_client.connect(s, host, cfg)
  if t is tls.TlsError: return -3
  if t is IoError: return -4
  ...
```

## https in lib/http

1. Today each client function of `lsc/http` takes a `Stream`:
   1. `send` (lib/http/client.lsc:154);
   2. `readResponse` (lib/http/client.lsc:130);
   3. `responseFrom` (lib/http/client.lsc:109);
   4. `writeRequest` (lib/http/request.lsc:154);
   5. `Body`, through its `stream` field (lib/http/client.lsc:31).
   6. The server's `readRequest` (lib/http/server.lsc:340) takes one too.
      A TLS server is out of scope, so it keeps its `Stream`.
2. docs/l6-http.md:172 puts TLS out of scope for the client.
3. A `Stream` fits no interface, and a `TlsStream` is not a `Stream`. So
   `lsc/http` gains an interface and a wrapper (checked in the scratch
   build):

```lsc
pub interface Conn:
  fn read(self, max: int, timeout_ms: int | null) -> Bytes | IoError | null
  fn write(self, bytes: Bytes) -> null | IoError
  fn close(self)

pub struct Plain impl Conn:
  stream: Stream

  fn read(self, max: int, timeout_ms: int | null) -> Bytes | IoError | null:
    if timeout_ms is null:
      chunk <= self.stream.read(max: max)
      return chunk
    timed <= self.stream.read(max: max, timeout_ms: timeout_ms)
    timed

  fn write(self, bytes: Bytes) -> null | IoError:
    done <= self.stream.write(bytes)
    done

  fn close(self):
    let s = self.stream
    now s.close()

pub fn plain(s: Stream) -> Conn:
  Plain(stream: s) as Conn
```

   Built, Nov 4 2026, for lsc/websocket's client (docs/l6-http.md, "The
   WebSocket client"), in `lib/http/conn.lsc`, with one change: `write`
   takes `timeout_ms: int | null` too, as `read` does, since a client
   bounds its sends. So `TlsStream.write` takes it, to fit `Conn`. Items
   1.1 to 1.5 still take a `Stream`.
4. Items 1.1 to 1.5 take a `Conn`, and so do the private helpers
   `readSome` (lib/http/client.lsc:19) and `readResponseWithin`.
   `TlsStream` fits `Conn` by its methods: `t as http.Conn` compiles,
   and neither package imports the other.
5. The fetch of docs/reference.md:1029-1032 then reads, for https:

```lsc
s <= net.connect(host, Port(443))
t = tls.connect(s!, host, cfg)
if t is tls.TlsError: return t
if t is IoError: return t
_ <= http.send(t as http.Conn, http.request("GET", http.authority(host, Port(443)), path).withReadTimeout(5000))
```

   and for plain HTTP, `_ <= http.send(http.plain(s!), req)`. This form is
   unverified; the scratch build ran the same steps.
6. The change breaks these callers:
   1. lib/http/client.lsc:8, a comment;
   2. lib/http/tests/main.lsc:934, 952, 963 and 996;
   3. tests/l6_http.rs:905;
   4. docs/l6-http.md:51-118 and :416;
   5. docs/reference.md:1032 and :1053.
7. No other package in this repository depends on `lib/http`. Callers in
   other repositories are unverified.
8. The alternative keeps the `Stream` functions and adds `Conn` ones
   beside them. That breaks nothing but doubles five functions. The
   maintainers' ruling 5 (no existing program may break) makes it the
   plan: item 6's callers keep working.
9. IMAPS: no IMAP code exists in this repository. Part 9 only connects to
   imap.gmail.com:993 and reads the `* OK` greeting.

### Part 9, as built (lsc/tls-https)

Built Nov 5 2026 on lsc/tls-https, from 238a43f6, then merged with
lsc/tls-harden at 1e66f9c7: `fetch` and `connect` use its
`tls_client.config(roots)`, and lsc/https grants lsc/tls_client
`[random, clock]`. The choice (decided, with a
review) replaces items 4 to 8 above:

1. (a), as a union: `send`, `readResponse`, `responseFrom` and
   `writeRequest` take `Stream | http.Conn`, and `Body.stream` holds
   either. A `Stream` goes through the code it went through before, so
   every caller that passes one compiles and runs unchanged; a
   `TlsStream` passes as `t as http.Conn`. Option (b), a `TlsStream`
   behind a real `Stream`, was built in a scratch program first and
   refused: a cut TLS connection behind the pair read as a whole body
   on both targets (the pair's end carries no error), and it needed
   detached tasks, which the language refuses, and `task` for
   lsc/tls_client.
2. `TlsStream.write(bytes, timeout_ms)`: the deadline that `Conn`'s
   `write` takes. A write past it fails every later write, since part
   of a record may have gone.
3. The package `lsc/https` (lib/https), which holds what lsc/http must
   not (`net`, `clock`, `random`, `fs.read`, `env`, `task`), so that
   lsc/http's importers still grant nothing:
   1. `https.fetch(req)`: one request to an `http:` or `https:` URL,
      with the system's roots, one deadline for the whole request
      (30 s), a body cap (16 MiB), no redirect unless
      `withRedirects(n)`, `User-Agent: lsc-https` and
      `Accept-Encoding: identity` unless given. With
      `withoutRedirectBody()`, a redirect's answer is given without
      reading its body, so a caller that follows the Location itself
      isn't held up by a slow or large body.
   2. `https.connect(host, port, alpn, timeout_ms)`: a `TlsStream` with
      the system's roots, for a streaming body, wss or IMAPS. Its
      `Config` takes lsc/tls-harden's `withTimeout(timeout_ms)`, so the
      connection's `close` waits at most that long on close_notify.
4. Over a `Conn`, a body that its framing ends is whole when the framing
   says so, and one that only the close ends needs close_notify (RFC
   9112, section 9.8; "Risks", item 25).
5. Deviations from this section's plan: no `Conn` copies of the five
   functions beside the `Stream` ones (item 8), since a union keeps
   every caller and doubles nothing; `Body.stream` is wider, which
   breaks a program that read it as a `Stream` (none is known;
   docs/upgrading/next/https-lsc-http-takes-a-conn-and-lsc-https-is-new.md
   says so); fetch is in a package of its own, not in lsc/http, for
   the grants.
6. Tests, on build host D (Nov 5), each in a fresh clone: build,
   `cargo fmt --check` and `cargo clippy --workspace --tests` clean (no
   warning); every package.lock passes `lsc pkg lock --check` (65);
   `lsc test lib`, 21 of 21 natively, and with `--target node` 20 and 1
   skipped (lib/jsonpath/tests is native only); the full `cargo nextest
   run --workspace --no-fail-fast --retries 0`, with `LSC_SKIP_QEMU=1`
   as the build host's runs set it (it has no `qemu-system-aarch64`), 3,151 of
   3,153 passed and 14 skipped. The two failures were lsc's lists: the
   two help programs that import lsc/https, which lsc stands aside at
   (`within(ms:)`), belong in tests/compiler_lsc_n7/unmatched, not
   tests/compiler_lsc/unmatched; with that fixed, compiler_lsc_n7 and
   compiler_lsc_compare pass at the head. lib/https/tests prints
   `https cases passed: fetch 30, http over a Conn 9` natively, on node
   and poisoned. Every existing test of lsc/http,
   lsc/websocket and lsc/tls_client passes unchanged (l6_http,
   lib/http/tests, lib/websocket/tests, the l8_* binaries), and so do
   the lsc_doc and reference_doc binaries. After the merge with
   lsc/tls-harden (45a25a83, a fresh clone on build host D, `LSC_SKIP_QEMU=1`):
   build, fmt and clippy clean, 65 locks current, `lsc test lib` 21 of
   21 natively and 20 and 1 skipped on node, and nextest 3,159 of 3,160
   passed and 14 skipped. The one failure,
   lsc_test's `the_search_passes_over_fixtures_and_build_output`, was
   "cannot create a build directory: File exists": src/run_cache.rs's
   `build_dir` names a directory `.build-<pid>-<nanos>`, which two
   threads of one `lsc test` can both take in the same tick on a loaded
   host. The file is as on 238a43f6, and the test passed 5 of 5 alone.
   After the merges with lsc/tls-harden at 28797bff and main at
   dc59cb3a (3557c76e, a fresh clone on CI host A;
   part 9 changes no runtime or codegen, so no full nextest): build,
   `cargo fmt --check` and `cargo clippy --workspace --tests -- -D
   warnings` clean; compiler/lsc/carried.lsc current; 75 locks current;
   `lsc test lib` 26 of 26 natively, and 25 and 1 skipped on node; and
   the binaries l6_http, every l8_* (l8_tls_interop and l8_https among
   them), web, catalog_web, compiler_lsc_n7, compiler_lsc_driver,
   compiler_lsc_n13_tools, compiler_lsc_compare, script_mode,
   help_lines, reference_doc, lsc_doc and upgrade_guide: at 2dbb7e00,
   209 run, 204 passed, 8 skipped and 5 failed, since lsc's lists still
   named lib/https, which lsc matches now that it checks `within`, and
   l8_tls_interop's program (part 8) wrote without a timeout; at
   3557c76e, with both fixed, the four binaries that held the failures
   (compiler_lsc_n7, compiler_lsc_n13_tools, compiler_lsc_compare and
   l8_tls_interop) passed all 44 of their tests. Merged with main again
   at 62c48815, which holds the hardening, with lsc printing
   part 9's two help lines as the Rust lsc does (f3f0cd6a, CI host A): build, fmt
   and clippy `-D warnings` clean, carried.lsc and 76 locks current,
   `lsc run tools/upgrade-guide.lsc -- check` clean, the same binaries
   plus test_compiler_switch 217 of 217 passed and 8 skipped, and
   `lsc test lib` 26 of 26 natively and 25 and 1 skipped on node. Every
   compiler_lsc_* binary at 549ac632: 304 of 306; the two failures,
   compiler_lsc_n6's `the_walk_finds_what_git_lists` (main's
   tests/compiler_lsc_test/fixtures/tree, 0902a6dd) and
   compiler_lsc_runtime's `runtime_unit_errors_match_the_rust_lsc`
   (lsc's help lines under runtime units' type errors), are in code
   part 9 does not touch: the walk skips main's fixtures, and part 9
   adds lsc help only for a Stream's methods and foreign functions.
7. Consumers (read only; scratch copies on build host D): one downstream
   project at 314ceb8 is the one consumer that imports lsc/http (24 files);
   four others import none of lsc/http, lsc/tls_client and
   lsc/websocket, and two more are not checked out.
   After `lsc fix` added the per-file imports that the newer lsc needs,
   `lsc check --dev` of each of that project's 190 programs printed the
   same with this branch's lib as with 238a43f6's (146 clean on both),
   and app/test_gateway.lsc, app/test_api.lsc and
   app/probes/http-sse.lsc built natively with it.
8. The live run (tests/l8_https.rs, ignored; build host D, Nov 5), three times,
   every target `ok` each time; the third, after the merge with
   lsc/tls-harden (45a25a83):

   | Target | Native | node 26.4 |
   | --- | --- | --- |
   | our forge's home page | 200, 14,888 bytes, 354 ms | 200, 14,888 bytes, 2,452 ms |
   | https://www.google.com/ | 200, 86,509 bytes, 245 ms | 200, 86,518 bytes, 1,778 ms |
   | https://api.github.com/ | 200, 2,262 bytes, 244 ms | 200, 2,262 bytes, 2,136 ms |
   | https://api.anthropic.com/ | 404, 0 bytes, 213 ms | 404, 0 bytes, 1,664 ms |
   | imaps:imap.gmail.com:993 | `* OK Gimap ready for requests`, 201 ms | the same, 1,452 ms |

   Each fetch is `https.fetch(https.get(url))` with the system's roots
   and one 30 s deadline; IMAPS is `https.connect(host, Port(993), [], 20000)`
   and the greeting read through `t as http.Conn`.
9. Not done: a deadline over a whole `TlsStream` read (each read of its
   socket is bounded; fetch bounds the whole by `within`); node keeps
   fetch's socket open when the caller's task is stopped (the runtime's
   gap, "Tasks", item 7); a `Reader` over a `Conn`; the https-to-http
   refusal has no offline test (it needs a local TLS server, part 8's
   harness). The keys of a call that `within` stops are wiped
   ("Risks", item 11.7).

## The parts

Sizes are agent-hours: hours of one agent, from claim to merged PR, 4 to
an agent-day. The priors:

1. The Ed25519 port: planned at 8 agent-hours. It took about 5 hours 20
   minutes, from its first commit (a5b003d3, 00:17 UTC Oct 12) to the
   merge (05:37 UTC). runtime/ed25519.lsc is 2,196 lines.
2. X25519: 584 lines in lib/tls/x25519.lsc, 380 in tests/l8_tls.rs and
   117 in lib/tls/tests/main.lsc, built on Oct 13.
3. HKDF and the key schedule: 131 lines in lib/tls/keyschedule.lsc,
   with 229 more test lines in lib/tls/tests/main.lsc and 171 in
   tests/l8_tls.rs, built on Oct 14.

The parts, in order:

1. X25519 [3]. Built in its own branch. Part 3a moved it into the `crypto`
   runtime unit; lib/tls/x25519.lsc now calls `crypto.x25519`.
2. HKDF and the key schedule: 3 agent-hours, after nothing. Built in its own branch,
   in lib/tls/keyschedule.lsc.
   1. HKDF-Extract and HKDF-Expand [5] on `hmacSha256` (lib/sha256),
      which calls the built-in `hmac.sha256` since the release after
      2026-11. Both suites use SHA-256, so the key schedule needs no
      other hash.
   2. Derive-Secret, the traffic keys and IVs, the Finished keys, and
      KeyUpdate (RFC 8446 section 7.1).
   3. The transcript hash hashes the whole transcript again at each
      point. `lsc/sha256` has no incremental hash, and a handshake is a
      few KB.
   4. The reviewers' follow-up on part 2 (083cd078, "not run" at the
      Oct 14 stand-down), folded into part 3a's branch on Nov 4 and run:
      `KeyScheduleError`; `handshakeSecrets`, `appSecrets` and
      `finishedData` refuse a transcript hash that is not 32 bytes, and
      `trafficKeys` a key length other than 16 or 32; select budgets for
      the functions that `KEY_SCHEDULE_FUNCTIONS` leaves out, and a check
      that every function is in one list or the other ("Constant time",
      A, item 2.7). Deviation from the WIP: a budget no longer asks
      whether clang inlined a function. Apple clang 21 inlines `feZero`
      on arm64, where clang 18 keeps its code, so the WIP's "must be
      inlined" and "must have code" columns failed on the Mac. A function
      with no code of its own has its selects counted in its callers,
      each of which is in a list.
3. AEAD records: 8 agent-hours, after part 2, plus about 10 for option B
   (the runtime units, the namespace, node's mapping and ctgrind). Part
   3a, built on Nov 4, is the namespace, X25519 and ChaCha20-Poly1305
   (items 3, 6 and option B; see "The `crypto` namespace"). Part 3b, built
   on Nov 4 after 3a, is AES-128-GCM (items 1 and 2; see "AES-128-GCM
   (part 3b)"). Items 4, 5 and 7, the record layer, are built in part 4.
   1. AES-128, bitsliced after BearSSL's `aes_ct` or `aes_ct64` [17]: no
      table, so no memory index from a secret.
   2. GHASH after BearSSL's `ghash_ctmul`, `ghash_ctmul64` or
      `ghash_ctmul32` [17], and GCM [12]. Part 3 measures each on both
      targets and keeps one. Part 3b built `aes_ct64` and `ghash_ctmul64`
      only, by the maintainers' ruling, and measured them on both
      (deviation 1 of part 3b).
   3. ChaCha20 and Poly1305 [4], after Monocypher 4.0.3 [20], whose C is
      in git at `a5b003d3^:vendor/monocypher/`.
   4. The record layer (RFC 8446 sections 5.1 to 5.5): the per-record
      nonce, the 2^14-byte limit, the inner content type and zero
      padding, record_overflow (22) and bad_record_mac (20).
   5. A change_cipher_spec record of one byte 0x01 is dropped (RFC 8446
      section 5).
   6. The tag compare reads all 16 bytes, with no early exit.
   7. RFC 8446 section 5.5 allows 2^24.5 AES-GCM records per key. The
      client stops at 2^24 records with a `TlsError` (256 GiB of full
      records). A KeyUpdate in its place is a later step.
4. The handshake: 8 agent-hours, after parts 1 to 3. Built on Nov 4 (see
   "The record layer and the handshake (part 4)").
   1. ClientHello: legacy_version 0x0303, 32 random bytes, and a 32-byte
      legacy_session_id (compatibility mode, RFC 8446 Appendix D.4).
   2. It offers the suites 0x1301 and 0x1303, and the extensions
      supported_versions, supported_groups, key_share,
      signature_algorithms, signature_algorithms_cert, server_name and
      ALPN.
   3. The client reads ServerHello, EncryptedExtensions, Certificate,
      CertificateVerify and Finished, then sends its Finished.
   4. If the X25519 shared secret is all zero, the client aborts with an
      `illegal_parameter` alert (47), as RFC 8446 section 7.4.2 asks. A
      server key share of small order, such as u = 0 or 1, gives it.
      Since part 3a, `crypto.x25519` gives a `CryptoError` there, and
      lib/tls/tests/main.lsc checks that lib/tls gives an `X25519Error`
      ("The `crypto` namespace", deviation 1).
   5. A HelloRetryRequest fails: the first ClientHello already holds a
      share on each group offered (X25519, and secp256r1 since it was added),
      and the client sends no second ClientHello.
   6. After the handshake, a NewSessionTicket is dropped and a KeyUpdate
      is answered.
   7. Alerts go both ways, by RFC 8446 section 6.
   8. Parts 5 and 6 plug in through one function each.
5. Certificates: 8 agent-hours, after nothing.
   1. A DER reader with length checks and a depth bound, so a fuzzed
      certificate ends in a `TlsError`, never a crash.
   2. Path building. It starts at the leaf and stops at the first
      certificate that a trusted root signed, or that is a trusted root.
      1. Both probed servers send one more certificate than the path
         needs: a GTS root cross-signed by GlobalSign Root CA.
      2. build host A's bundle has GTS Root R1 and R4 but no GlobalSign Root CA
         (/etc/ssl/certs lists no such file). So a builder that climbs to
         the end of the list fails.
   3. The RFC 5280 checks [8]:
      1. validity at `now_ms`;
      2. basicConstraints and the path length;
      3. keyUsage keyCertSign on an issuer;
      4. extendedKeyUsage serverAuth on the leaf, when present;
      5. an unknown critical extension fails;
      6. nameConstraints: open question 4.
   4. The host check of RFC 9525 [7]:
      1. ASCII compare with no case, one trailing dot dropped;
      2. `*` only as the whole left-most label, and it matches one
         label that is not empty;
      3. never the subject CN.
   5. Built on branch lsc/tls-x509: see "Certificates (part 5)".
6. Signatures: 10 agent-hours, after nothing. Part 6a, items 1, 2 and 4,
   is built in branch lsc/tls-bigint ("Part 6a" below); part 6b, item 3
   and the one `verify` of all schemes, in branch lsc/tls-ecdsa ("Part
   6b" below).
   1. SHA-384 and SHA-512. Built as the namespace function
      `hash.sha384`, on the SHA-512 code of src/hash.lsc, which stdlib
      S2-16 added after this design.
   2. A bignum. Speed matters more than constant time here.
   3. ECDSA verify on P-256 and P-384 [10, 11]. Built in its own field
      arithmetic, not on the bignum.
   4. RSA verify with moduli from 2048 to 4096 bits [9]:
      1. RSA-PSS, rsae, MGF1 with SHA-256;
      2. PKCS#1 v1.5 with SHA-256, SHA-384 and SHA-512.
   5. Every input is public, so this code needs no constant time.
7. The root store: 2 agent-hours, after part 5. PEM parse, `lsc/tls_roots`,
   and the paths of "The root store" below. Built on branch
   lsc/tls-roots: see "The root store (part 7)".
8. Interop and fuzzing: 6 agent-hours, after parts 1 to 7. See "Tests".
9. https and IMAPS: 4 agent-hours, after part 8. The `lsc/http` change,
   its docs, and the imap.gmail.com check.

The sum is 49 agent-hours after X25519. Parts 2, 5 and 6 need nothing, so
three seats can start them at once. The longest chain is parts 2, 3, 4,
8 and 9: 29 agent-hours. A seat gives about 20 agent-hours a calendar day
(an estimate). So the whole is about 2.5 seat-days, and the
longest chain about 1.5 calendar days, plus review and the merge train.
Option B, the choice from part 3, adds about 10 agent-hours, so the sum
is about 59; option C would have added about 20. Both are guesses.

## Part 6a: SHA-384, `lsc/bigint` and RSA

Built Nov 4 2026 in branch lsc/tls-bigint. RSA here is verification
only, and every input is public: a certificate's key, a signature and the
signed bytes.

1. SHA-384 (FIPS 180-4, section 6.5) is `hash.sha384(data)`, with the
   handle `hash.Sha384`, and HMAC-SHA-384 is `hmac.sha384(key, message)`.
   `hash.Sha384` holds a SHA-512 state started from SHA-384's initial
   values, and its digest is the first 48 bytes, so it adds no
   compression of its own. tests/programs/crypto-hash.lsc checks FIPS
   180-4's examples (a million `a`s among them), RFC 6234's other
   whole-byte SHA-384 tests (TEST4, 6, 8 and 10 of section 8.5), the
   lengths around each block's end, and split input;
   crypto-hmac-hkdf.lsc checks RFC 4231's HMAC-SHA-384 cases. Both run
   native and on node. lsc knows the new names, and builds and runs
   both programs as the Rust lsc does (tests/compiler_lsc_n9.rs, on x86_64
   Linux).
2. The bignum, decided by C6: a package in LightScript, `lsc/bigint`
   (lib/bigint), not a builtin.
   1. Its API: `parse` and `parseHex` (text in, `BigInt | ParseError`),
      `fromInt`, `fromBytes` (unsigned big-endian, RFC 8017's OS2IP),
      and the methods `add`, `sub`, `mul`, `divmod` (truncating, as `/`
      and `%` on an `int`), `mod` (in `0..m-1`), `modPow`, `compare`,
      `toBytes(length)` (RFC 8017's I2OSP), `text`, `hex` and others
      (docs/reference.md, "Libraries"). Errors are `BigIntError`.
   2. Inside: 32-bit limbs with 64-bit products. In a prototype they ran
      about 4 times faster natively than 16-bit limbs, and as fast on
      node. Multiplication is schoolbook; division is Knuth's Algorithm D
      in the form of Hacker's Delight's `divmnu`; `modPow` on an odd
      modulus uses Montgomery multiplication in the CIOS form, and on an
      even one, division after each product.
   3. Speed over constant time, as the brief allows: each operation's
      time depends on its values.
   4. Measured: RSA-4096's public operation, s^65537 mod n, takes about
      0.78 ms natively (2,000 runs in 1.55 s) and 72 ms on node v24.16.0
      (20 runs in 1.43 s), on the team's Mac at a load of about 7. At a
      load of 21 the same runs took 1.83 ms and 171 ms.
      `tests/l8_bigint.rs`'s ignored `rsa_4096_timing` measures it.
   5. Why not a builtin over JavaScript's BigInt for node: a handshake
      checks one CertificateVerify and two or three certificate
      signatures, so node spends up to about 0.3 s on RSA, which a client
      can take. node keeps each limb product as a BigInt (a `uint64`
      there), which is where its time goes. If a node user finds it too
      slow, a builtin can replace the package's insides with no change to
      its API (open question 9).
   6. lsc has no labeled `text` yet (`x.text(radix: 16, width: 8, fill:
      "0")`), so lib/bigint writes its digits itself. lsc builds the
      cases program and the RSA vectors program, and on x86_64 Linux they
      print what the Rust lsc's builds print (`lsc_builds_the_cases_program`,
      `lsc_builds_the_rsa_vectors_program`).
   7. For a misnamed call, lsc's help names the package: the unknown type
      or function `BigInt` or `BigInteger`, and `x.modPow(e, m)` on an
      `int`.
3. RSA, in lib/tls/rsa.lsc: `tls.rsaPublicKey(spki)` reads a key, and
   `tls.verifyRsa(key, scheme, message, signature)` checks a signature.
   1. The schemes: rsa_pss_rsae_sha256 (0x0804; RSASSA-PSS, MGF1 with
      SHA-256, a salt of 32 bytes), and rsa_pkcs1_sha256, rsa_pkcs1_sha384
      and rsa_pkcs1_sha512 (0x0401, 0x0501, 0x0601). Any other scheme is
      `false`.
   2. The policy, recorded in rsa.lsc's header:
      1. the modulus has 2048 to 4096 bits, and is odd;
      2. the exponent is odd and at least 3, as the brief says, and also
         below 2^33. The bound is ring's and BoringSSL's. It keeps the
         time of one check bounded: the exponent's bits count the
         squarings, which matters most on node;
      3. a signature has exactly the modulus's length in bytes, and is
         below the modulus (RFC 8017, 8.1.2 and 8.2.2).
   3. `verifyRsa` checks the policy again on each call, since
      `RsaPublicKey`'s fields are public and a caller can build one by
      hand. A key outside the policy, or a refused key, gives `false`.
   4. PKCS#1 v1.5 builds the one encoding that RFC 8017's
      EMSA-PKCS1-v1_5 gives for the message, and compares it with the
      signature's, byte for byte. It never parses the padding. The
      DigestInfo is the one with NULL parameters (RFC 8017, 9.2, note 1).
      So Wycheproof's MissingNull case, which it calls "acceptable", is
      refused: one in each PKCS#1 file.
   5. The SubjectPublicKeyInfo is read as DER only, as ruling 4 asks:
      1. the AlgorithmIdentifier must be rsaEncryption with NULL
         parameters, byte for byte;
      2. the BIT STRING has no unused bits;
      3. each INTEGER is positive and minimal;
      4. each length is definite and minimal, in at most three bytes;
      5. no element has bytes after it.
      Any other key is `TlsError` bad_certificate (42), whose message
      says why.
   6. The DER reader is rsa.lsc's own, with names that start with `rsa`,
      until part 5's reader exists; part 5 may then replace it.
   7. `TlsError` is now in lib/tls/error.lsc, as "The API" defines it.
      Parts 3 and 5 may define it too: their merge keeps one.
4. Tests:
   1. Wycheproof's rsa_pss_2048_sha256_mgf1_32 and
      rsa_signature_{2048,3072,4096}_sha{256,384,512} files, 2,438 cases,
      vendored in tests/l8_tls/ with their LICENSE and checked against
      their sha256 (tests/l8_tls/README.md). Each "valid" case verifies
      and each other case does not.
   2. Native runs all of them, in about 2.3 s of CPU. node would take
      about 156 s for each run, so node, plain and poisoned, runs 232:
      the first case of each kind of each file, and every valid one.
   3. RFC 8448 section 3's CertificateVerify, rsa_pss_rsae_sha256 by a
      1024-bit key, over the transcript hash of the trace's messages, and
      the trace certificate's own sha256WithRSAEncryption signature. The
      key is below the floor, so the test adds a test-only file,
      tests/l8_tls/rsa_test_entry.lsc, to a copy of lib/tls; its
      functions call rsa.lsc's checks with a floor of 1024. lib/tls itself
      has no such entry: `lib_tls_has_no_way_below_2048_bits` checks that
      the only callers pass `rsaMinBits()`, 2048. The same run shows that
      `tls.rsaPublicKey` refuses the key and `tls.verifyRsa` returns
      `false` for it.
   4. lib/tls/tests/main.lsc refuses keys outside the policy and keys
      that are not DER, each for its stated reason, and checks signatures
      of the wrong length, at or above the modulus, under the wrong
      scheme, and by keys built by hand.
   5. lsc/bigint: 1,357 cases with Python's answers (tests/l8_bigint/),
      among them Algorithm D's rare steps, and the package's own cases
      (lib/bigint/tests), native and node.
5. Deviations from this design and the brief:
   1. SHA-384 is a builtin on src/hash.lsc, not a port of
      runtime/ed25519.lsc's code: the builtin SHA-512 came first.
   2. The exponent's upper bound, 2^33, which the brief does not name.
   3. node runs a subset of the Wycheproof RSA cases, for time.

## Part 6b: ECDSA, and the one `verify`

Built Nov 4 2026 in branch lsc/tls-ecdsa, on part 6a's branch. As in
part 6a, every input is public: a key, a signature and the signed bytes.

1. The entry is the function that part 5's interface names (branch
   lsc/tls-x509, "Certificates (part 5)", "The interface"), in
   lib/tls/signature.lsc:
   `fn verify(spki: Bytes, algorithm: int in 0..65535, message: Bytes,
   signature: Bytes) -> null | TlsError`. Part 4 calls it for a
   CertificateVerify and part 5 for each certificate's signature. null
   means the signature verified; every path that returns null has
   verified it.
   1. The schemes, by the key each takes, as the maintainers ruled for
      this part:
      1. rsa_pkcs1_sha256, rsa_pkcs1_sha384 and rsa_pkcs1_sha512 (0x0401,
         0x0501, 0x0601), and rsa_pss_rsae_sha256 (0x0804): an RSA key,
         through part 6a's `rsaPublicKey` and `verifyRsa`. RFC 8446,
         section 4.2.3, defines the PKCS#1 schemes for certificate
         signatures only (sha256/384/512WithRSAEncryption), so part 4
         must refuse them in a CertificateVerify before it calls
         `verify`, which does not know which message it checks;
      2. ecdsa_secp256r1_sha256 (0x0403): a P-256 key;
         ecdsa_secp384r1_sha384 (0x0503): a P-384 key;
      3. ed25519 (0x0807): an Ed25519 key (RFC 8410), through the
         builtin `ed25519.verify`.
   2. The alerts:
      1. unsupported_certificate (43) for any other scheme, 0 among them
         (part 5 gives 0 for a certificate algorithm it does not know),
         and for a key of another kind than the scheme takes;
      2. bad_certificate (42) for a key of the right kind that is not
         strict DER or breaks the policy, and for a signature that does
         not verify.
      Each message says which, as in "signature algorithm 0x0503 needs a
      P-384 key, not a P-256". Part 4 sends decrypt_error (51) in place
      of either for a CertificateVerify (RFC 8446, section 4.4.3).
   3. The key's kind is its AlgorithmIdentifier, compared byte for byte
      with rsaEncryption and NULL, id-ecPublicKey with the namedCurve
      P-256 or P-384, and id-Ed25519 with no parameters. An Ed25519 key
      must be exactly RFC 8410's 44 bytes.
   4. `verify` is not `pub`, and nothing in lib/tls skips it (ruling 3:
      certificate checks never turn off in the public API).
      `lib_tls_keeps_verify_inside` checks both. The tests reach it
      through tests/l8_tls/verify_test_entry.lsc, which they add to a
      copy of lib/tls, as part 6a's RSA entry is added.
2. ECDSA, in lib/tls/ecdsa.lsc, by FIPS 186-5, section 6.4.2 [10], and
   SEC 1, section 4.1.4 [11]. The policy, in the file's header:
   1. the key is a SubjectPublicKeyInfo of id-ecPublicKey with the
      namedCurve P-256 or P-384 (RFC 5480), and an uncompressed point.
      The file compares the 27 or 24 bytes before the coordinates, the
      point's 04 among them, with the one DER encoding, and the key's
      length with 91 or 120 bytes. So explicit parameters, other curves,
      compressed or hybrid points, BER lengths and trailing bytes all
      fail, with no DER reader;
   2. each coordinate is below p and the point is on the curve,
      y² = x³ − 3x + b. That rules out the point at infinity, which has
      no uncompressed encoding;
   3. the signature is a DER Ecdsa-Sig-Value (RFC 3279, section 2.2.3): a
      SEQUENCE of two INTEGERs and nothing after it. Each INTEGER is
      positive and minimal: a leading 00 only before a byte of 0x80 or
      more. No signature on these curves needs a length of 128 or more,
      so every length is in the short form; a long form is not minimal,
      or names an integer far above n;
   4. r and s are in [1, n - 1]. A high s verifies: FIPS 186-5 has no
      low-s rule, and 71 of the 174 valid P-256 cases of Wycheproof have
      an s above n / 2;
   5. the hash is SHA-256 for P-256 and SHA-384 for P-384. The digest's
      leftmost bytes of the order's length are the integer e (FIPS 186-5's
      bits2int), reduced below n once. Both orders have exactly 256 and
      384 bits, so no digest is cut.
   Each refusal of a P-256 or P-384 key or of its signature is
   bad_certificate (42), with the reason ("ECDSA key: the point is not on
   the curve"), or "the ECDSA signature does not verify".
3. The arithmetic is ecdsa.lsc's own, not `lsc/bigint`'s:
   1. Montgomery multiplication in the CIOS form on lists of exactly 8
      or 12 32-bit limbs, for p and for n. A value is reduced after each
      operation, so every list keeps its length.
   2. Jacobian coordinates with a = −3: doubling by dbl-2001-b, addition
      by add-2007-bl, and mixed addition (Z = 1) by madd-2007-bl, from
      the Explicit-Formulas Database [25]. u1·G + u2·Q runs Shamir's
      trick over the order's bits, with G + Q added once first. s⁻¹ mod
      n is a Fermat power, s^(n−2).
   3. The final check needs no inversion: the x of R = (X, Y, Z) is X/Z²,
      so the check is X = r·Z² mod p, or X = (r + n)·Z² when r + n < p.
      R at infinity fails.
   4. Why not `lsc/bigint`: it gives each value a list trimmed to its
      length, so each operation allocates and trims. A P-256 field
      multiplication with its reduction took about 0.41 µs natively as
      ecdsa.lsc's Montgomery product, against about 1.0 µs as
      `bigint`'s `mul` then `mod`; P-384's took 0.7 µs against 1.5 µs;
      on node, P-256's took 31 µs against 60 µs. Mixed addition saved
      about 5% more, and writing each result into a copy of its input,
      in place of a new list, about 15%.
   5. Every loop runs over a fixed count of limbs or of the order's bits,
      so a check takes about the same time for any input. No claim of
      constant time is made or needed.
4. Measured by `tests/l8_tls.rs`'s ignored `ecdsa_timing`, twice, on the
   team's Mac at a load of 31 to 35: one valid signature of each curve,
   checked again and again.
   1. Native, with `--stack 16_mib`: 3.3 to 4.5 ms a P-256 check, and 7.5
      to 8.5 ms a P-384 check (200 of each).
   2. Native, with the default stack: 19 to 21 ms and 32 to 35 ms, 4 to
      6 times slower, for the reason in item 5.
   3. node v24.16.0: about 215 ms and 625 to 735 ms (5 of each). Each
      limb product is a BigInt there, as in part 6a's RSA.
   A handshake checks one CertificateVerify and two or three certificate
   signatures. Two P-256 checks and one P-384 check take about 15 ms
   natively with `--stack 16_mib`, about 75 ms with the default stack, and
   about 1.1 s on node, at this load. Earlier runs at a load of 10 to 20
   took about 2.8 and 7.5 ms natively with `--stack 16_mib`.
5. A runtime finding, for whoever owns the hosted stack. A native
   program starts with a stack segment of 8 KiB, and the runtime unmaps
   a further segment when the call that needed it returns. ECDSA's
   arithmetic calls a few levels deep from a loop, at the edge of the
   first segment, so a check maps and unmaps a segment again and again
   (a "hot split"). One run of the Wycheproof ECDSA cases took 7.7 s
   with the default stack and 2.5 to 3.3 s with `--stack 16_mib`, with
   about 533,000 page reclaims in the default run. Keeping one free
   segment cached when a call returns would remove it. lsc/tls does not
   work around it: a package cannot choose the stack.
6. Tests, in tests/l8_tls.rs:
   1. Wycheproof's ecdsa_secp256r1_sha256 (484 cases) and
      ecdsa_secp384r1_sha384 (504 cases), the DER files, vendored in
      tests/l8_tls/ with their sha256 (tests/l8_tls/README.md). Neither
      has an "acceptable" case: each valid case verifies and each
      invalid one fails with 42. Native runs all 988, with Wycheproof's
      Ed25519 file through `verify` as 0x0807 (210 cases since the
      audits of Nov 5; 151 before) and the first RSA case of each class.
   2. node, plain and poisoned, and lsc run the first case of each
      class of each file, 171 cases (168 before the Ed25519 file's
      three new classes) (`verify_vectors_on_native_and_node`,
      `lsc_builds_the_verify_vectors_program`). lsc's build runs on
      x86_64 Linux only.
   3. RFC 8448 section 6's CertificateVerify (ecdsa_secp256r1_sha256)
      over the transcript of the trace's messages, its transcript hash,
      the same with one bit flipped (42), the same key as 0x0503 (43),
      and the trace certificate's own ecdsa-with-SHA256 signature
      (`rfc8448_ecdsa_certificate_verify`), native and node.
   4. tests/l8_tls/verify_cases.lsc, native and node: which key each
      scheme takes and each refusal's alert and reason; keys on other
      curves or with explicit parameters, compressed and hybrid points,
      a long-form length, trailing bytes, a coordinate at p, and points
      off the curve; signatures with r or s at 0 or n, r + n, INTEGERs
      that are not minimal, negative or empty, long-form and indefinite
      lengths, trailing bytes, another tag, a third INTEGER, IEEE
      P1363's r || s, and a high s, which verifies; Ed25519 keys; and
      RSA through `verify`, with a 1,024-bit key refused.
7. Decisions and deviations:
   1. Dedicated field arithmetic over `lsc/bigint`, for the speed above.
      `lsc/bigint` stays as part 6a left it.
   2. A scheme pairs one curve with one hash. Part 5 maps
      ecdsa-with-SHA256 to 0x0403 and ecdsa-with-SHA384 to 0x0503, so a
      certificate signed by a P-256 key with SHA-384, or by a P-384 key
      with SHA-256, fails with 43. RFC 8446's schemes pair them so, and
      the Scope's chains use only the pairs; webpki accepts the crossed
      pairs in certificates. Open question 17.
   3. Short-form DER lengths only, in keys and signatures: no valid key
      or signature on these curves has a longer one.
   4. ed25519 (0x0807) through `verify` uses the builtin, so lib/tls no
      longer builds for a freestanding target, which has no `ed25519`
      runtime unit. Bare metal is out of scope (Scope, 3.7). The
      constant-time checks of tests/l8_tls.rs, which build lib/tls for
      aarch64-none too, now leave out signature.lsc, as part 3's branch
      leaves out x25519.lsc.
   5. lib/tls/error.lsc gains `alertBadCertificate` and
      `alertUnsupportedCertificate`, identical to part 5's in its
      tlserror.lsc.
   6. No public API is added, so docs/reference.md, `lsc doc` and
      src/check/menus.rs do not change (C8).
8. Merging:
   1. with part 5 (lsc/tls-x509): signature.lsc replaces part 5's
      placeholder, which verifies nothing; drop the two alert functions
      from error.lsc, or the whole file if part 5's TlsError stays in
      tlserror.lsc; part 5's tests that stub `verify` can use the real
      one;
   2. with part 3: its constant-time build's skip list becomes
      x25519.lsc and signature.lsc;
   3. lib/tls/tests/package.lock and compiler/lsc/carried.lsc hold
      lib/tls's hashes, and are written again after the merge.

## Certificates (part 5)

Status: built on branch lsc/tls-x509 (Nov 4 2026), merged by the
integration (Nov 5) with part 6b's real `verify`, which checks every
signature of a chain. Its public face is part 7's `tls.serverKey`
("Integration", decisions 1 to 4).

The second review found faults that broke the maintainers' ruling 4 (any
input ends in a value or a `TlsError`, never a hang), all fixed on the
branch ("Review round 2" below):

1. Parsing nameConstraints took time in the square of the number of
   subtrees. A 4 MB chain took 48 to 83 s natively.
2. The duplicate-extension check took time in the square of the number
   of extensions.
3. The path search read each candidate's whole Name, and no bound held
   the total size of the chain.
4. The values of known extensions were not held to DER.
5. Hosts such as `0x7f000001`, which URL parsers read as IPv4, were taken
   as DNS names.

### The files

1. lib/tls/tlserror.lsc: `TlsError`, as "The API" gives it, and the
   alert codes the checks use.
2. lib/tls/der.lsc: the strict DER reader.
   1. It refuses BER: an indefinite length, a long form for a length
      below 128, a length with a leading zero byte or more than three
      length bytes, and a high tag number.
   2. It also refuses a constructed universal tag other than SEQUENCE or
      SET, a BOOLEAN other than 00 or ff, an INTEGER that is empty or
      not minimal, a BIT STRING whose unused bits are not zero, and an
      OID with a 0x80 lead byte or a cut last arc.
   3. Each element must fit inside its parent, and nothing may follow
      the certificate.
   4. Bounds: a certificate of at most 65,535 bytes and 16 levels of
      nesting.
   5. These rules hold inside the value of each extension x509.lsc reads
      (basicConstraints, keyUsage, extKeyUsage, subjectAltName,
      nameConstraints, SKI, AKI and AIA). The outer pass treats an OCTET
      STRING as opaque, so x509.lsc runs `checkDer` on the value before it
      reads it, at the depth of the 5 elements around it. The value of an
      unknown extension stays opaque.
   6. Each pass reads each byte a bounded number of times, so a
      certificate parses in time in proportion to its length.
3. lib/tls/x509.lsc: `parseCertificate(der) -> Certificate | TlsError`.
   It keeps the tbsCertificate bytes, the Names as encoded, the validity
   in seconds, the SubjectPublicKeyInfo as encoded, and what the
   extensions say. It refuses:
   1. a version other than v3;
   2. a negative serial number, or one longer than 20 octets;
   3. inner and outer signature algorithms that differ;
   4. an empty issuer, and an empty subject without a critical
      subjectAltName;
   5. a time with a fraction, no `Z`, or a day or hour that does not
      exist;
   6. a second copy of an extension (found with a `Set`), and critical
      FALSE written out;
   7. a malformed basicConstraints, keyUsage, extKeyUsage,
      subjectAltName, nameConstraints, subjectKeyIdentifier,
      authorityKeyIdentifier or authorityInfoAccess, or a critical
      SKI, AKI or AIA;
   8. a subjectAltName dNSName that is not a host name or a `*.` pattern
      (`validDnsPattern`), or an iPAddress that is not 4 or 16 bytes.

   It never parses the value of an extension it does not know. It only
   records the first such extension that is critical.
4. lib/tls/names.lsc: the host check and the dNSName constraints.
5. lib/tls/chain.lsc: `verifyServerChain`, the path search and the
   checks on a path.
6. lib/tls/signature.lsc: part 6's `verify`, a placeholder that fails
   closed.
7. lib/tls/harness/x509/: the test programs and the test's `verify`
   (stub.lsc). build.lsc builds certificates for both programs: main.lsc,
   the checks, and bounds.lsc, the worst chains within the bounds.
   build.rs and lsc's carried table leave `harness/` out, as they leave
   out `tests/`.

### The interface

    fn verifyServerChain(chain: List<Bytes>, host: str, roots: List<Certificate>, now_ms: int) -> Certificate | TlsError
    fn parseCertificate(der: Bytes) -> Certificate | TlsError
    fn verify(spki: Bytes, algorithm: int in 0..65535, message: Bytes, signature: Bytes) -> null | TlsError

1. Part 4 calls `verifyServerChain` with the Certificate message's
   cert_data entries, leaf first.
   1. It gives the leaf. The leaf's `spki` then checks the
      CertificateVerify through `verify`.
   2. The function is not `pub`, and no flag turns a check off (the
      maintainers' ruling 3). The RFC 8448 test needs an internal entry
      around it (part 4).
2. Part 7's `parseRoots` should parse each root with
   `parseCertificate`.
   1. It should leave out a root that does not parse, and report how
      many it left out.
   2. In macOS's /etc/ssl/cert.pem (128 roots), two fail:
      1. EC-ACC, which has a negative serial number;
      2. Hellenic Academic and Research Institutions RootCA 2011, whose
         dNSName constraint `.gr` has a leading period (RFC 5280
         section 4.2.1.10, and x509-limbo's
         invalid-dnsname-leading-period).
   3. Neither root is in Mozilla's store as certifi 2026.06.17 ships
      it. All 118 of those roots parse.
3. Part 6b replaces lib/tls/signature.lsc's body and keeps its
   signature.
   1. `algorithm` is the TLS SignatureScheme, so one function serves
      the chain and the CertificateVerify. Since `verify` takes the
      PKCS#1 v1.5 schemes, which may sign certificates only, the
      CertificateVerify goes through `verifyCertificateVerify`, which
      refuses them with illegal_parameter (47) before it calls `verify`;
      lsc/tls_client calls nothing else, and the real hooks' cases send
      0x0401, 0x0501 and 0x0601 in a CertificateVerify ("Integration",
      decision 5).
   2. x509.lsc's `signatureScheme` maps a certificate's
      AlgorithmIdentifier to a scheme by its exact DER:

      | Scheme | Certificate algorithm |
      | --- | --- |
      | 0x0401 | sha256WithRSAEncryption, NULL parameters |
      | 0x0501 | sha384WithRSAEncryption, NULL parameters |
      | 0x0601 | sha512WithRSAEncryption, NULL parameters |
      | 0x0403 | ecdsa-with-SHA256 |
      | 0x0503 | ecdsa-with-SHA384 |
      | 0x0807 | Ed25519 |
      | 0x0804 | RSASSA-PSS with SHA-256, MGF1 with SHA-256 and a 32-byte salt |

   3. Any other algorithm gives 0. `verify` must refuse 0 with
      unsupported_certificate (43).
   4. `spki` is the whole SubjectPublicKeyInfo DER. `verify` checks that
      the key fits the scheme: a P-256 named curve for 0x0403, P-384
      for 0x0503, Ed25519 for 0x0807, and RSA of 2048 to 4096 bits for
      the RSA schemes.
4. `TlsError` is defined here. Parts 3 and 4 should use this definition
   and not add their own. If one of them merges first with its own, the
   second to merge keeps one.

### The checks

1. Order: the host's form, then each certificate's parse, then the
   leaf's own checks, then the path, then the host check. A chain with
   two faults reports the first in that order.
2. The host:
   1. It must be ASCII, with one trailing dot dropped, and must be a
      host name by `validHostName`. It is lowercased.
   2. An IP address is refused before anything is read. That is a host
      with `:`, one that starts with `[`, or one whose last label is a
      number as the WHATWG URL Standard's IPv4 parser reads one: decimal
      digits, or `0x` and hex digits. So `127.0.0.0x1`, `0x7f000001` and
      `0x7f.0x0.0x0.0x1` are refused, as inet_aton and URL parsers read
      each as 127.0.0.1. The alert is internal_error (80), since the error
      is the caller's.
3. The leaf:
   1. It must be valid at `now_ms`.
   2. It must have no unknown critical extension.
   3. It must not be a CA, unless it is itself a trusted root (a pinned
      self-signed certificate).
   4. It must have no nameConstraints.
   5. Its keyUsage, when present, must include digitalSignature.
   6. Its extKeyUsage, when present, must include serverAuth.
4. The path search:
   1. It starts at the leaf. At each step it tries the trusted roots
      first, then the server's other certificates, in order.
   2. A candidate issuer has the child's issuer Name, byte for byte. It
      must also have a different subject and key from each certificate in
      the path, so a cycle of cross-signatures ends.
      1. Before the search, each Name is made a number, by its hex in a
         map, as Go's CertPool finds an issuer by its raw subject. The
         search then compares numbers, so a long Name costs no more than
         a short one.
      2. A failure's message names a certificate only when the search
         keeps that failure, which happens at most once per rank.
   3. The candidate must pass the issuer checks: valid, no unknown
      critical extension, basicConstraints cA, keyCertSign when it has
      a keyUsage, serverAuth or anyExtendedKeyUsage when it has an
      extKeyUsage, and a non-empty subject.
   4. Then its key must verify the child's signature.
   5. The search stops at the first root whose whole path passes. A
      failed path makes the search try the next candidate, so an
      expired cross-signature does not hide a good path.
   6. When no path passes, it reports the highest-ranked failure seen,
      from highest to lowest:
      1. the signature budget runs out, which also ends the search, as no
         path can verify after it;
      2. a whole path fails;
      3. an issuer check fails;
      4. a signature fails;
      5. the depth limit is reached;
      6. there is no candidate, unknown_ca (48).
5. Roots get the same issuer checks as any CA: validity, cA,
   keyCertSign and extKeyUsage. A trusted root that has expired does not
   anchor a path.
6. The checks on a whole path:
   1. Each CA's pathLenConstraint counts the intermediates below it that
      are not self-issued. The leaf does not count.
   2. Each CA's nameConstraints apply to the dNSNames and iPAddress SANs
      of every certificate below it, except self-issued intermediates.
      That includes every SAN on the leaf, not only the peer hostname.
      1. A name must be in a permitted subtree, when there are any.
      2. A name must meet no excluded subtree.
      3. A wildcard is permitted only when every name it can stand for
         is.
      4. A wildcard is excluded when any name it can stand for is. For
         example, `*.example.com` is excluded under an excluded
         `bar.example.com`, as in Go's CVE-2025-61727 fix.
      5. An IP SAN must match a permitted IP address/mask subtree when
         any are present, and no excluded IP subtree. IPv4 and IPv6 do
         not overlap. Masks are contiguous high-bit prefixes; malformed
         lengths or masks fail certificate parsing. A DNS-only
         certificate is unaffected by IP subtrees.
   3. A constraint on a form other than dNSName or iPAddress fails the
      path with unsupported_certificate (43), even if no SAN uses that
      form. See open question 4's historical background.
   4. One verification makes at most 250,000 name comparisons, over all
      the paths it checks.
7. The host check (RFC 9525):
   1. It uses the leaf's subjectAltName dNSNames only.
   2. `*` matches only as the whole left-most label, and stands for one
      non-empty label.
   3. A pattern needs two labels after `*.`. There is no public suffix
      list.
   4. The common name is never read.
8. Alerts:

   | Alert | Cause |
   | --- | --- |
   | decode_error (50) | an empty chain |
   | bad_certificate (42) | a malformed certificate, a chain past the bounds, a failed check, a bad signature or a host the leaf does not name |
   | unsupported_certificate (43) | an unknown critical extension, an algorithm that is not verified, or a name constraint other than dNSName or iPAddress |
   | certificate_expired (45) | the validity |
   | unknown_ca (48) | no path |

9. Bounds:

   | What | Bound |
   | --- | --- |
   | certificates from the server | 64 (BetterTLS's path building cases send 36) |
   | bytes of all the server's certificates | 262,144 (Go's crypto/tls maxHandshakeCertificateMsg) |
   | bytes in one certificate | 65,535 |
   | DER nesting | 16 levels |
   | intermediates in a path | 6 |
   | signature checks in one verification | 100 (Go's maxChainSignatureChecks) |
   | name constraint comparisons in one verification | 250,000 (Go's default maxConstraintComparisons) |

   The work of one verification is then bounded as follows:
   1. Parsing reads at most 262,144 bytes, in time in proportion to them.
   2. The search goes one level deeper only after a signature check, so
      it visits at most 101 certificates, and it stops when the budget
      runs out.
   3. At each visit it looks once at each root and each of the 63 other
      certificates. Each look compares numbers, not Names, and a check
      that fails builds its message only when it is kept.
   4. Each path that reaches a root is checked: at most 100 of them, each
      of at most 8 certificates, all sharing the 250,000 comparisons.
   5. An exact copy of a certificate, the server's or a root, is left
      out before the search (decision 21), so copies spend no checks.

   The signature budget alone did not bound this before review round 2.
   The search read each candidate's Name and built a message for each,
   and a chain had no size bound.

### Decisions and deviations

Each item says what the code does and why. x509-limbo cases that test the
other choice are in tests/x509-limbo/skipped.txt as deviations. The test
fails if one of them starts to agree with limbo.

1. A serial number of zero is accepted. Six roots in Mozilla's store
   have one: Go Daddy G2, Starfield G2, Starfield Services G2, SECOM
   RootCA2, and HARICA 2015 RSA and ECC. A negative serial is refused,
   as Go 1.23 refuses it.
2. An unused intermediate that does not parse fails the handshake. Go
   does the same. An unknown critical extension fails only in a
   certificate the path uses.
3. These are not required or checked. Go does not check them either:
   1. authorityKeyIdentifier and subjectKeyIdentifier. Mozilla's TWCA
      Global Root CA has no SKI. Paths are built by Name and signature.
   2. The criticality of basicConstraints, nameConstraints and
      extKeyUsage. Three roots in macOS's /etc/ssl/cert.pem have a
      non-critical basicConstraints.
   3. The CA/Browser Forum profile rules that RFC 5280 does not make:
      AKI contents in a root, anyExtendedKeyUsage beside serverAuth in
      the leaf, an extKeyUsage in a root that allows serverAuth, and a
      critical subjectAltName with a subject.
4. A CA certificate as the leaf is refused, as webpki and x509-limbo's
   webpki::ca-as-leaf have it. limbo's rfc5280::ca-as-leaf and
   pathlen::validation-ignores-pathlen-in-leaf expect it to pass.
5. extKeyUsage:
   1. On the leaf, when present, it must list serverAuth.
      anyExtendedKeyUsage alone fails, as in webpki.
   2. On an intermediate or a root, when present, it must list
      serverAuth or anyExtendedKeyUsage, as in Go. RFC 5280 section
      4.2.1.12 speaks only of the end entity. Go, Chrome and BetterTLS's
      path building cases read an issuer's extKeyUsage as a limit on
      what it may issue for.
   3. A leaf without one is accepted.
6. Policy extensions are not processed. A critical policyConstraints,
   inhibitAnyPolicy or certificatePolicies fails as an unknown critical
   extension.
7. The common name is never read. So it is not held to the
   subjectAltName either (CA/Browser Forum BR 7.1.4.3).
8. A subjectAltName dNSName that is not a host name or a `*.` pattern
   makes the certificate malformed (42). It is not skipped. So does an
   iPAddress SAN that is not 4 or 16 bytes, in any chain.
9. A dNSName constraint with a leading period is malformed, as RFC 5280
   section 4.2.1.10 and x509-limbo have it. Go and OpenSSL accept it.
10. Only certificates whose path a root anchors are trusted. A leaf
    that is itself a trusted root passes without a search.
11. Bounds that differ from Go's:
    1. The 262,144 bytes bound the certificates' DER, in
       `verifyServerChain`. Go bounds the whole Certificate message. Part
       4 should bound that message too, before it parses it.
    2. The 250,000 comparisons are shared by every path of one
       verification. Go counts them per certificate of a path. A real
       chain makes a few hundred.
12. The checks do not cover:
    1. key sizes and curves, which are part 6's;
    2. revocation;
    3. a caller-set maximum depth;
    4. client certificates;
    5. IP addresses as peer hostnames (IP SAN constraints are checked);
    6. ML-DSA (RFC 9881).

### Review round 2

The second review (Nov 4 2026) found these, all fixed on the branch:

1. Blocker: `readNameConstraints` pushed each subtree onto a list that
   the extension info still held, so each push copied the whole list.
   One 64 KiB CA with 12,900 subtrees took 0.5 to 1.0 s to parse, and a
   chain of 64 of them took 48 to 83 s natively and 66 s on node, before
   any signature check. The subtrees now go into local lists.
2. Major: the duplicate-extension check searched a List, in the square
   of the number of extensions. It is now a `Set`.
3. Major: the path search built the message "the intermediate <name>"
   for every candidate, and compared whole Names for each. Now:
   1. Names are numbers in the search;
   2. messages name a certificate only when kept;
   3. the search stops when the signature budget runs out;
   4. the chain may take at most 262,144 bytes in all;
   5. the comparison budget is shared by the whole verification.
4. Major: x509.lsc read the values of known extensions with
   `readTlv` alone, so a two-byte BOOLEAN, a non-minimal or empty
   INTEGER, a BIT STRING with set or too many unused bits, a padded or
   empty OID and a constructed string were accepted inside one.
   `checkDer` now runs on each such value first.
5. Minor: the IPv4 check missed hex forms. It now reads the last label as
   the WHATWG URL Standard does.
6. Minor: no test bounded the time of a worst-case input. Now
   `the_worst_chains_in_the_bounds_end_quickly` does ("Tests", item 6).
7. Minor, not changed: open question 4's default for nameConstraints,
   which is the maintainers' to decide.

### Tests

tests/l8_tls_x509.rs builds lib/tls's files as one program. It uses
lib/tls/harness/x509/stub.lsc in place of signature.lsc and adds the
harness's main.lsc. It runs the program natively, then on node plain
and under the poisoned prelude. All three outputs must match byte for
byte. Since Nov 7 2026 it runs as 7 tests at once,
`certificates_shard_0` to `_6`, each with every seventh limbo case,
handmade case and mutation; as one test it took 518 s under CI's
load.

1. x509-limbo, vendored with its LICENSE (tests/x509-limbo/README.md).
   1. The 213 cases are upstream's at commit 519f4bcf, except
      `bettertls::` and `crl::`.
   2. 38 are out of scope: a client check, an IP or absent peer name, a
      caller-set chain depth, or ML-DSA.
   3. Of the 175 run, 140 give limbo's expected result and 30 are the
      deviations above.
   4. Five are left for part 6. They test the server's key (P-192, DSA,
      RSA-1024, RSA-2052) or an RSA-2052 root.
   5. skipped.txt may only shrink. Its length is the test's
      `MAX_SKIPPED`.
2. Before part 6b merged, the stub accepted main.lsc's test signatures
   and the limbo signatures that Python's `cryptography` verified
   (tests/x509-limbo/signatures.py). Since the integration:
   1. the stub checks only main.lsc's test signatures, the SHA-256 of
      key, scheme and tbsCertificate, and gives every other signature to
      the real `verify`, so limbo runs on real signatures;
   2. signatures.py, signatures.txt and the oracle are gone;
   3. the five part6 lines were judged: three agree and two are
      deviations ("Integration", "Tests", item 1);
   4. `lib_tls_as_it_ships_gives_the_harness_verdicts` builds lib/tls
      with no stub and gives each limbo case the harness's line.
4. 187 handmade cases, each with the alert and message it expects:
   1. malformed DER (BER lengths, an indefinite length, a high tag
      number, trailing bytes, nesting past 16, a bad BOOLEAN, INTEGER,
      BIT STRING and OID);
   2. the same faults inside the value of a known extension: a cA BOOLEAN
      of two bytes, a pathLenConstraint with a leading zero or no bytes,
      keyUsage with set or 9 unused bits, an extKeyUsage OID that is
      empty or padded, a constructed UTF8String in a SAN directoryName,
      and nesting at and past 16;
   3. each field and extension rule;
   4. each chain rule: order, extra certificates, cross-signatures,
      cycles, the certificate, byte, depth and signature bounds, pathLen
      with self-issued intermediates, an issuer's extKeyUsage, and name
      constraints with wildcards;
   5. each host rule, with the hex forms of an IPv4 address.

   Each case review round 2 added fails on the code before it.
5. 600 mutations of a good leaf, from a fixed seed:
   1. bit flips, special bytes, truncation, insertion and repeats;
   2. each ends in a value or a `TlsError`;
   3. each mutation's outcome is printed, so native and node must also
      agree on each.
6. `the_worst_chains_in_the_bounds_end_quickly` runs
   lib/tls/harness/x509/bounds.lsc, once per chain, natively and on
   node. Each chain keeps every bound. The chains:
   1. four unused CAs of about 64 KiB, each with about 12,900 dNSName
      constraints;
   2. four unused certificates of about 64 KiB, each with about 7,100
      unknown extensions;
   3. a CA of about 12,900 constraints above a leaf with as many names
      as the comparison budget allows, and one more;
   4. a search that spends the signature budget, in which every one of
      64 certificates has a Name of about 2.7 KB, and 45 of them are
      candidates that are not CAs;
   5. the baseline: four unused leaves of about 64 KiB, each with about
      12,900 subjectAltName dNSNames, which have always parsed in linear
      time.

   The test measures each run's CPU time with wait4, as tests/m26.rs
   does, so a busy host does not fail it. A run covers the start,
   building the chain and 4 verifications. Each chain's run may take 5
   times the baseline's CPU time natively and 4 times on node, on the
   same host. A ratio, not a time, since build host A takes about three times
   the Mac's CPU time. The baseline itself may take at most 4 s natively
   and 40 s on node.

   Ratios to the baseline on the Mac (load 48), after review round 2's
   fixes and before them (lib/tls at 2c8c2915). The baseline took 0.08 s
   natively and 1.3 s on node.

   | Chain | Native before | Native after | Node before | Node after |
   | --- | --- | --- | --- | --- |
   | 1 | 59 (4.7 s) | 1.0 | 3.7 | 0.75 |
   | 2 | 14 | 1.2 | 2.1 | 0.55 |
   | 3 | 16 | 1.2 | 1.2 | 0.4 |
   | 4 | 1.5 | 0.4 | 1.0 | 0.65 |

   1. So natively the test fails each of the three quadratic steps.
   2. On node it stops only a larger blow-up, since node's start and its
      cost per element hide a factor of a few.
   3. The "before" runs already have the 262,144-byte bound, since the
      chains keep it. Without it, the reviewer measured 48 to 83 s
      natively for a 4 MB chain of the first kind.
7. `whole_upstream_limbo` is ignored by default. It runs upstream's
   whole file, 9,807 cases, natively, selecting the cases within this
   suite's scope. It needs `LIMBO_JSON` (tests/x509-limbo/README.md).
   1. On Nov 4 2026, on the Mac, it ran 5,307 cases and left 4,500 out
      of scope, mostly BetterTLS cases with an IP address peer.
   2. 4,936 cases gave limbo's result.
   3. 366 were deviations: the 30 above, and 336 BetterTLS cases that
      fail by open question 4's default (a CA that also constrains IP
      addresses).
   4. 5 were left for part 6.
   5. On Nov 26, 2026, after IP address constraints
      were added, a fresh native run on PR host A at
      `0c61f7973785ac1cd5ca4e1c4745b92d16936582` gave 5,277 results as
      expected and 30 deviations, with the same 5,307 eligible cases.
      The upstream file at `519f4bcf` matched the SHA-256 recorded in
      tests/x509-limbo/README.md. The remaining 4,500 upstream cases
      are not counted as passes. The isolated build-host receipt is
      `f45e68b1b05d130e`; its result is recorded on the
      implementation PR.
      This measures that head, not fleet adoption or a new upstream corpus.
   6. The Nov 4 run found two faults, both fixed here:
      1. An intermediate whose extKeyUsage allows only email was
         accepted (BetterTLS pathbuilding tc5, tc12, tc38 and tc44).
      2. The bound of 16 certificates refused BetterTLS's 36-certificate
         paths (tc61 to tc68). The bound is now 64.

### C8

1. Part 5 adds no public API, so it adds no reference.md section, no
   `lsc doc` topic and no menus.rs row. They come with `tls.connect`
   and `tls.parseRoots` (parts 4 and 7).
2. Native and node behave the same, as the test checks.
3. lsc matches the Rust lsc on each new file, with lsc built from this branch
   on Nov 4 2026, so no file joins the unmatched lists:
   1. `lsc --check` matches the Rust `lsc check --dev` (N7);
   2. `lsc --ast` matches the Rust `lsc ast` (N6);
   3. both pass the two programs the test assembles.

   compiler/lsc/carried.lsc lists the six new lib/tls files.
4. Review round 2 checked this again, with lsc built from commit
   6ee47903:
   1. `lsc --ast` matches the Rust `lsc ast` on chain.lsc, der.lsc, x509.lsc,
      names.lsc, tlserror.lsc and signature.lsc, and on the harness's
      main.lsc, build.lsc, bounds.lsc and stub.lsc;
   2. `lsc --check` gives the Rust `lsc check --dev`'s error lines on the four
      changed lib/tls files;
   3. both pass the three programs tests/l8_tls_x509.rs assembles, run
      from the repository root: the checks, the bounds and the
      placeholder.

   carried.lsc carries the new hashes of the four changed files.

## The root store

1. Linux, the default, in Go's order [18, 19]:
   1. `SSL_CERT_FILE`, if set: that file only.
   2. `SSL_CERT_DIR`, if set: each file in it, through `fs.list`. The
      scratch build did not run this step.
   3. Else the first of these files that reads:
      - /etc/ssl/certs/ca-certificates.crt (Debian, Ubuntu)
      - /etc/pki/tls/certs/ca-bundle.crt (Fedora, RHEL)
      - /etc/ssl/ca-bundle.pem (openSUSE)
      - /etc/pki/tls/cacert.pem (OpenELEC)
      - /etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem (CentOS, RHEL 7)
      - /etc/ssl/cert.pem (Alpine)
   4. build host A has the first: 182,140 bytes, 121 certificates (82 RSA, 35
      P-384, 3 P-256, 1 P-521).
   5. Go also reads the directories /etc/ssl/certs and /etc/pki/tls/certs.
      Default: not here, since each distribution above ships a file.
2. macOS, three options:
   1. A: /etc/ssl/cert.pem, the default.
      1. Pro: a plain file, on the Linux code path (it is last in Go's
         list).
      2. Con: it is a bundle that macOS ships, not the Keychain. A root
         that an admin adds or distrusts in the Keychain does not count.
      3. Its presence on the team's Mac mini is unverified. build host A, a
         Linux host, does not have it.
   2. B: `security find-certificate -a -p` on the system roots keychain,
      through `proc.start`.
      1. Pro: the roots that macOS ships.
      2. Con: it needs `proc`, it ignores Keychain trust settings, and it
         starts one process per call.
   3. C: a Mozilla bundle compiled into the program, as curl publishes
      it [21].
      1. Pro: the same roots on each OS and target, with no capability.
      2. Con: it goes stale. A removed root stays trusted until the next
         build. Each binary grows by about 220 KB (unverified).
3. node: the same files through `fs`, the default.
   1. Option: `tls.getCACertificates('system')` [22]. On build host A, node
      v22.23.3 gives 363 entries, 121 distinct, the same count as the
      bundle file.
   2. It needs a builtin: a package cannot reach a node module.
4. A caller may pass its own `Roots`. Tests pass a throwaway CA. A client
   of one known server may pin that server's root.

## The root store (part 7)

Status, Nov 5 2026: built on branch lsc/tls-roots, from part 5's head
(a1737c01), not merged; review rounds 2 and 3 fixed ("Review round 2"
and "Review round 3" below). `tls.parseRoots`, `tls.serverKey` and
`lsc/tls_roots` are public, with their reference section (`lsc doc
tls`). Merged by the integration (Nov 5), which removed `Roots.parsed`
(review round 3's major; "Integration", decision 3). Two choices wait
for the maintainers:

1. Which roots macOS should trust ("Risks and open questions", item 8).
   Until then the default is /etc/ssl/cert.pem less the roots of
   lib/tls/distrust.lsc.
2. Which package owns the roots, now that part 4's client is the
   package `lsc/tls_client` ("Merging with part 4"). Built here: option
   X, `lsc/tls` owns them, and the client calls `tls.serverKey`. The
   integration kept X.

### The files

1. lib/tls/roots.lsc: `Roots` and `parseRoots`, the PEM reader, and
   `trustedRoots`, the roots a handshake trusts.
2. lib/tls/distrust.lsc: the 108 roots lsc/tls never trusts, by the
   SHA-256 of their DER and of their subject and key, each with its name
   and why (rounds 2 and 3).
3. lib/tls/package.lsc: lsc/tls depended on lsc/base64, for its
   strict `decode`, until main retired the package; it now calls the
   built-in `Bytes.fromBase64`, which gives the same messages. lib/tls/package.lock and lib/tls/tests/package.lock
   are locked again.
4. lib/tls_roots/: the package `lsc/tls_roots`, capabilities `fs.read`
   and `env`, with `bundlePaths` and `systemPem` in roots.lsc.
5. lib/tls/harness/roots/main.lsc: the test program for `parseRoots`,
   run by tests/l8_tls_roots.rs with part 5's harness files beside it.
6. lib/tls_roots/harness/: a program that prints what `systemPem` reads.
7. tests/l8_tls_roots.rs: the tests ("Tests" below), with two files:
   1. tests/l8_tls_roots/distrusted.pem: 40 roots of the list, as
      macOS's /etc/ssl/cert.pem, Apple's store, node's
      `tls.rootCertificates` or build host A's bundle holds them.
   2. tests/l8_tls_roots/ccadb.tsv (round 3): the rows of CCADB's
      reports of the roots Mozilla removed (106) and includes (169),
      read Nov 5 2026, which the list is held to.
8. lib/tls/tests/main.lsc and tests/l8_tls.rs: `parseRoots` and
   `serverKey` through the package's public names, natively and on
   node.
9. C8: docs/reference.md, src/doc.rs, compiler/lsc/doc_topics.lsc,
   src/check/menus.rs, tests/help/bytes-pem.lsc and string-pem.lsc with
   their fixed twins, tests/lsc_doc.rs, docs/script-mode.md and
   compiler/lsc/carried.lsc.

### The interface

    // lsc/tls
    pub struct Roots:
      certificates: List<Bytes>   // each root's DER, once: what is trusted
      skipped: List<str>       // "block 57 at line 3012: <why>", after
                                  // "file 2, " when there are several PEMs
      parsed: List<Certificate>   // a cache of `certificates`, parsed
    pub fn parseRoots(pem: Bytes | List<Bytes>) -> Roots | TlsError
    // for part 4's servercert.lsc (round 3): the leaf's key
    pub fn serverKey(chain: List<Bytes>, host: str, roots: Roots, now_ms: int) -> Bytes | TlsError
    // internal: the roots `serverKey` trusts
    fn trustedRoots(roots: Roots) -> List<Certificate> | TlsError

    // lsc/tls_roots, capabilities [fs.read, env]
    pub fn bundlePaths() -> List<str>
    pub fn systemPem[fs.read, env]() -> List<Bytes> | IoError    // one PEM a file

### The PEM reader

Lenient with white space, strict with the rest (RFC 7468 and RFC 4648):

1. Text outside a block is passed over, whatever it holds. macOS's
   /etc/ssl/cert.pem holds each root's `openssl x509 -text` dump beside
   it.
2. A line ends in LF, CR LF or CR, RFC 7468's eol. A BEGIN or END line
   stands alone on its line, but for white space around it.
3. Inside a block, RFC 7468's white space (space, tab, LF, VT, FF, CR)
   may stand anywhere. The rest must be the canonical base64 of the
   certificate, through the built-in `Bytes.fromBase64`: padding only at the end
   and to a multiple of 4, and no bits set past the data. RFC 1421
   header lines are not base64, so a block with one is left out.
4. Only CERTIFICATE blocks are read. Any other label, such as `PRIVATE
   KEY`, `X509 CRL` or OpenSSL's `TRUSTED CERTIFICATE`, is passed over
   with the text around it, as Go's `AppendCertsFromPEM` passes it over.
5. A CERTIFICATE block that does not decode, or does not parse through
   part 5's `parseCertificate`, is left out, and `skipped` holds one line
   for it: its number among the CERTIFICATE blocks, its BEGIN line, and
   why. One bad root never fails the rest (the maintainers' brief).
6. A block with no END line ends at the next BEGIN line or at the end of
   its PEM, so it hides no block after it. An END line of another label
   ends the block, which is left out.
7. A copy of a root already read, in the same PEM or an earlier one, is
   dropped, by the SHA-256 of its DER, as Go's `CertPool` drops it.
8. A root of lib/tls/distrust.lsc's list is left out and named:
   "block 114 at line 5568: distrusted: TrustCor ECA-1 (removed for
   cause by Mozilla, Apple, Google and Microsoft in 2022-23)". It is
   found by the SHA-256 of its DER, or, once it parses, of its subject
   and SubjectPublicKeyInfo (decision 13). The list ("Review round 3",
   item 1) holds 108 roots.
9. Bounds, so that any input ends in a `Roots` or a `TlsError` in time
   and memory in proportion to its length, over all the PEMs together:
   1. at most 16 MiB of PEM, read a line at a time in place;
   2. at most 4,096 roots, past which the whole PEM is refused;
   3. at most 8,192 CERTIFICATE blocks, roots and blocks left out
      together, past which the whole PEM is refused too, so `skipped`
      stays short;
   4. at most 87,380 base64 characters in one block, white space aside,
      a certificate of x509.lsc's 65,535 bytes: a longer block is left
      out unread. A line inside a block that starts with dashes counts
      too.
10. A message quotes the PEM's own text, an END line or a name from a
    certificate, through `shown`: at most 64 bytes of an END line and
    200 of a certificate's message, each byte outside printable ASCII,
    and each backslash, written `\xHH`.
11. A PEM with no root is a `TlsError` with alert 80, internal_error,
    whose message says why: "the PEM holds no root: its one CERTIFICATE
    block is left out (block 1 at line 1: ...)", with the count of
    blocks of other labels passed over.
12. `trustedRoots(roots)`, internal to lsc/tls, gives the roots a
    handshake trusts: `roots.certificates`, parsed. It uses
    `roots.parsed` only when that is `certificates` parsed one for one,
    by DER, and else parses `certificates` again as `parseRoots` would,
    so a `Roots` made by hand, or narrowed or widened by a spread,
    trusts what its `certificates` shows. A root there that does not
    parse or is distrusted, more than 4,096, or none, is a `TlsError`
    80.
13. `serverKey(chain, host, roots, now_ms)`, public (round 3), is how a
    handshake trusts roots: `trustedRoots(roots)`, then part 5's
    `verifyServerChain`, then the leaf's SubjectPublicKeyInfo, the key
    of the CertificateVerify. Each `TlsError` passes as it is. So the
    client in another package never reads `parsed` or a `Certificate`,
    which stay internal.
14. Several PEMs (round 3): `pem` may be a `List<Bytes>`, as `systemPem`
    gives one a file. Each is read on its own, as Go reads each file
    with `AppendCertsFromPEM`: a block still open at the end of one PEM
    ends there, with no END line, and never takes in the next. Blocks
    are numbered within their PEM, and a line of `skipped` starts `file
    <n>, ` when there is more than one. A PEM with no root says "the
    PEMs hold no root".

### lsc/tls_roots

1. `systemPem` reads as Go's crypto/x509 reads on Linux
   (root_unix.go, root_linux.go), on every platform:
   1. The bundle: the file SSL_CERT_FILE names, when it is set and not
      empty, else the first file of `bundlePaths()` that reads.
   2. Then each file of each directory SSL_CERT_DIR names, a list
      separated by `:`, each directory in byte order of name.
   3. Each file that reads is one PEM of the list, as it reads (round
      3), so a block cut across two files is no root, as in Go. A path
      that does not read is passed over.
2. `bundlePaths()` is Go's list of six on Linux and
   `["/etc/ssl/cert.pem"]` on macOS, option A of "The root store".
3. Each file is read through `fs.open(path, noFollow: false)`, then
   `f.size()` and `f.readAt(0, limit + 1)`. The open follows a link and
   opens only a regular file, without blocking, so a FIFO or a device,
   such as a link to /dev/zero, is an `IoError` and never a hang.
4. Errors:
   1. Nothing reads: an `IoError` whose message names each path and why,
      and ends "set SSL_CERT_FILE to a PEM bundle". Its kind and path are
      the first miss that is not "notFound", as Go reports the first
      error that is not a missing file.
   2. Past 16 MiB in all, the most `parseRoots` takes, more than 10,000
      names in SSL_CERT_DIR's directories in all, or more than 64
      directories: an `IoError` of kind "tooLarge". A directory named
      twice is read once.
   3. SSL_CERT_FILE or SSL_CERT_DIR set to bytes that are not UTF-8: an
      `InvalidDataError`, "the value of NAME is not UTF-8", with no path,
      never the bundle paths in its place, which would trust more roots
      than the setting asked for.

### Decisions and deviations

1. `Roots` has three fields, where "The API" named only the type and
   part 4's branch has `Roots(certificates: List<Bytes>)`:
   1. `skipped` reports what was left out, as "The interface" of part 5
      asked (item 2.1), with why: a count alone would not say which
      root or why.
   2. `parsed` holds the roots as x509.lsc parsed them, so a connection
      does not parse them again: parsing the roots of macOS's bundle
      is most of `parseRoots`'s time. LightScript has no private field,
      so `parsed` is a cache that `trustedRoots` checks against
      `certificates`, by DER, before it uses it (round 2, item 3).
      x509.lsc's `Certificate` is not public, so a caller cannot make
      one: each parsed root came from some `parseRoots`.
2. A PEM with no root is a `TlsError`, alert 80, as part 4 refuses a
   bad host before sending anything. An empty `Roots` would only fail
   each handshake later, with unknown_ca.
3. More than 4,096 roots refuses the whole PEM, rather than dropping
   the rest: a store that silently lacks roots fails later and far
   from the cause. Mozilla's store holds about 150. So does more than
   8,192 CERTIFICATE blocks (round 2): 16 MiB of bad blocks would
   otherwise make about 300,000 lines of `skipped`, which took node
   past a 256 MiB heap.
4. Stricter than Go in one place: Go's base64 decoder accepts bits set
   past the data; `decode` refuses them, so such a block is left out
   and named. No bundle seen has one. Go also passes over a block with
   headers silently; here it is left out and named in `skipped`.
5. "The root store" item 1 reads as if SSL_CERT_DIR replaced the bundle
   list. Go reads both: the bundle (SSL_CERT_FILE or the first of the
   list), then the directories. `systemPem` follows Go.
6. Go's default directories (/etc/ssl/certs and /etc/pki/tls/certs)
   are not read when SSL_CERT_DIR is not set, the default of "The root
   store" item 1.5.
7. Go reads a directory with `readUniqueDirectoryEntries`, which passes
   over a link to a file in the same directory. node has no
   `fs.readLink` or `fs.realPath` yet, so `systemPem` reads each entry,
   and `parseRoots` drops the copies. A `c_rehash` directory is read
   about twice over, inside the 16 MiB bound.
8. When nothing reads, Go gives an empty pool and no error if every
   miss was a missing file. `systemPem` gives an `IoError`, so the
   caller learns at once that no bundle was found.
9. Files are read through `fs.open`, not `fs.readTextLossy`, which the
   first build used: through a link to a FIFO, `readTextLossy` waits for
   a writer (a native run on the Mac still waited after 5 s), against
   the maintainers' ruling 4. `fs.info` cannot tell first, since it does
   not follow a link and node has no `fs.realPath`. `fs.open` also bounds
   the read and gives the bytes as they are, where `readTextLossy` gave
   U+FFFD for bytes that are not UTF-8. The cost: a native build on
   Intel macOS refuses `fs.open`, so it refuses `systemPem` too; node
   works there.
10. On macOS, option A: /etc/ssl/cert.pem, until the maintainers rule.
    The Mac mini has it (333,483 bytes, 128 certificates, Nov 5 2026),
    but it is stale (round 2, item 2): it holds roots that every root
    program removed, TrustCor's among them. lsc/tls's distrust list
    leaves 36 of its roots out. A root that an admin adds or distrusts
    in the Keychain does not count. Risk 8 is open again.
11. The distrust list is in lsc/tls, applied by `parseRoots` and
    `trustedRoots`, so by `serverKey`, not in lsc/tls_roots: it then
    holds for every PEM, SSL_CERT_FILE's or a caller's own, and on node.
    A caller cannot turn it off; a private CA is never on it.
12. A file in an SSL_CERT_DIR directory that takes the roots past 16
    MiB still fails the whole store, as item 3 refuses a PEM of too many
    roots: a store that silently lacks a file fails later and far from
    the cause. Only someone who can write that directory can do it,
    and they could plant a root instead.
13. The list is keyed by the SHA-256 of each root's DER and by that of
    its subject and SubjectPublicKeyInfo, CCADB's "Subject + SPKI
    SHA256" (round 3). Part 5's chain check matches a root by its subject
    and key and trusts it by its validity and extensions; its serial
    number need only be well formed. So the same subject and key issued
    again with another serial number anchors the same chains; keyed by
    DER alone, that copy was trusted. The DER is
    checked first, so a root that part 5 cannot parse (EC-ACC, Hellenic
    Academic 2011) is still named. A removed root whose subject and key
    Mozilla includes in another certificate (GTS Root R1 to R4,
    GlobalSign ECC Root CA - R4, Firmaprofesional's) is not listed:
    listing it would distrust the included one too.
14. A root whose TLS certificates a root program distrusts only after a
    date is listed once that date and 398 days have passed. By then
    every certificate it issued before the date, which the program
    still trusts, has expired: the CA/Browser Forum's Baseline
    Requirements capped a TLS certificate at 398 days from Sep 2020,
    and lower from Mar 2026. Until then it stays trusted. lsc/tls cannot
    apply the date itself: the only date a certificate carries is its
    notBefore, which the distrusted CA sets, so a check of notBefore
    would trust whatever it backdated (round 3 corrects Risk 8.2, which
    said such a distrust needed part 5). Listed so: Entrust's nine,
    Chunghwa Telecom's ePKI, NetLock Arany, ComSign Global Root CA and
    GLOBALTRUST 2020. Not yet: Izenpe.com, which Mozilla distrusts after
    Apr 15 2026, until May 18 2027. macOS's cert.pem holds it, so test 7
    fails from then until the list names it.
15. `systemPem` gives one PEM a file, and `parseRoots` takes `Bytes |
    List<Bytes>` (round 3): a caller's `parseRoots(bytes)` works as
    before (ruling 5), and the reference's `tls.parseRoots(pem!)` checks
    with either. Rounds 1 and 2 joined the files with a line end, so a
    block that one file left open took in the next file's lines, and a
    root cut across two files was a root. lsc/tls_roots is new in this
    part, so the change of `systemPem`'s type breaks no program.

### Review round 2

The second review (Nov 5 2026) found these; each is fixed on the branch
but item 2, where the maintainers must still rule:

1. Blocker: `parseRoots` made a list of every line before it read
   one, about 90 times the PEM's size. 16 MiB of bare line ends crashed
   node ("JavaScript heap out of memory") and took 1.5 GB natively,
   past a `--memory 512mb` budget; 16 MiB of dash lines took 11.9 s,
   88 times as long as 2 MiB. Now the reader finds each line in place,
   as the reviewer's prototype did. 16 MiB of bare LF takes 0.43 s
   natively in 70 MB, and 16 MiB of dash lines 0.24 s; 16 MiB takes
   7.4 times as long as 2 MiB. 16 MiB of short bad blocks still made
   about 300,000 lines of `skipped`, 477 MB on node, so more than
   8,192 CERTIFICATE blocks now refuses the PEM, as more than 4,096
   roots does. On the Mac each kind of line now peaks at 66-88 MB
   natively and 143-192 MB on node. Tests: 14 kinds of 16 MiB line
   under a 256 MiB budget natively and `--max-old-space-size=256` on
   node (the first build ran out of memory there), and the time of 2
   MiB against 16 MiB.
2. Blocker: on macOS the default trusts roots that root programs
   removed. /etc/ssl/cert.pem of Sep 3 2026 holds 33 roots that Apple's
   own store (SystemRootCertificates.keychain, 158 roots, version
   2026073000) does not, and 62 that Mozilla's (build host A's ca-certificates
   20260816) does not. Unexpired among them: TrustCor's three, which
   every program removed in 2022-23, VeriSign Universal Root
   (Symantec), and roots their CAs retired. Done here:
   1. lib/tls/distrust.lsc lists 51 roots by the SHA-256 of their DER,
      each with its name and why: those Mozilla removed for cause, from
      CCADB's report of removed roots of Nov 5 2026 (TrustCor,
      Camerfirma, E-Tugra, WoSign, StartCom, CNNIC, Certinomis,
      Symantec), and 6 roots of cert.pem that neither Apple's store nor
      Mozilla's holds under the same name and key and that have not
      expired. `parseRoots` and `trustedRoots` leave each out.
   2. On the Mac the bundle now gives 114 roots and leaves out 14.
      `the_macos_roots_are_ones_apple_or_mozilla_holds` checks that each
      unexpired root it gives is in Apple's store or Mozilla's (node's
      `tls.rootCertificates`), by DER or by subject and key: 104 roots,
      5 of them held under the same subject and key (Google Trust
      Services issued GTS Root R1 to R4 and GlobalSign ECC Root CA - R4
      again, with the same keys).
   3. Not done, the maintainers' to rule: whether macOS should read
      another store. "Risks and open questions", item 8, has the options
      and what this review measured.
3. Major: `Roots.certificates` and `Roots.parsed` could disagree, and
   the handshake was to read `parsed`. `tls.Roots(...r, certificates:
   [one])` kept trusting all 126 roots. Now `trustedRoots` is what the
   handshake reads (merge note 3): it uses `parsed` only when it is
   `certificates` parsed one for one, by DER, and else parses
   `certificates` again, so a narrowed, widened or hand-made `Roots`
   trusts what `certificates` shows. Its 12 chain cases cover each.
4. Minor: the 87,380-character bound counted white space, so a
   65,535-byte root with a space in a line was left out; and lines
   that start with dashes inside a block were appended with no bound.
   Now only base64 characters count, and those lines count too. A case
   reads a 65,535-byte certificate with white space after each 64
   characters, and one of 65,536 bytes is left out.
5. Minor: SSL_CERT_DIR was not bounded. Now each directory is read once,
   at most 64 directories, and at most 10,000 names in all. Not
   changed: `fs.list` reads and sorts a whole directory, by insertion
   on both targets (runtime/io.lsc, src/jsgen-runtime-fs.js), before its
   names can be counted; 100,000 names took 13 s natively. A bounded listing is the runtime's to give. An
   oversized file still fails the store (decision 12).
6. Minor: an END line of another label was quoted whole, control bytes
   and all, so 16 MiB of it went into `skipped`. Now `shown` clips it
   to 64 bytes and writes each byte outside printable ASCII as `\xHH`;
   a certificate's message, which may quote a name from it, is clipped
   to 200 bytes the same way.

### Review round 3

The third review (Nov 5 2026) found these. Each is fixed on the branch;
the owner of the roots (item 2) is the maintainers' to confirm:

1. Blocker: the list missed roots that root programs distrust: Entrust's
   nine (AffirmTrust Commercial, Networking, Premium and Premium ECC,
   Entrust Root Certification Authority, its G2, EC1 and G4, and
   Entrust.net Certification Authority (2048)), distrusted for
   certificates issued after Nov 2024, and Chunghwa Telecom's ePKI Root
   Certification Authority. It had been built by hand from the removals
   for cause alone. Now:
   1. The list is generated from CCADB's reports of Nov 5 2026 and
      holds 108 roots, up from 51: every root Mozilla removed (106), for
      cause or not, but the 6 that Mozilla includes issued again under
      the same subject and key (decision 13); each included root whose
      TLS certificates Mozilla distrusts after a date that and 398 days
      have passed (decision 14); the roots that Apple distrusts so in
      trustd's valid database; one root of macOS's cert.pem that neither
      store holds for TLS (Staat der Nederlanden Root CA - G3, which
      Mozilla includes for email only); and E-Tugra Certification
      Authority from round 2, which expired in 2023 and is in neither
      report.
   2. emSign: Mozilla removed emSign Root CA - C1 and emSign ECC Root CA
      - C3 (NSS 3.131, bug 2083709) and emSign ECC Root CA - G3 (NSS
      3.132, bug 2084101), so each is listed. build host A's ca-certificates
      20260816 still holds C1 and C3.
   3. NetLock Arany (Class Gold) Fotanusitvany: the review said to keep
      it, as only Chrome distrusts it. Apple distrusts it too, for
      certificates issued after Nov 15 2024 (trustd's valid database on
      macOS 27, flags 193), and Chrome after Jul 31 2025; both dates and
      398 days have passed, so it is listed. Mozilla still includes it.
      The maintainers may overrule.
   4. tests/l8_tls_roots/ccadb.tsv pins the reports' rows, and
      `the_distrust_list_follows_ccadb` holds the list to them. Test 7
      now also fails on a root the bundle keeps that Mozilla removed,
      unless it includes it issued again, or that Mozilla or Apple
      distrusts by a date 398 days past, and checks that each root the
      list says Apple distrusts is in Apple's dates.
   5. Risk 8.2 said a distrust by date needs part 5's chain checks. It
      does not, and a check of notBefore would be unsound (decision 14).
      Corrected.
2. Major: part 4's review round 3 (a4e3d606) moved the client to
   lib/tls_client, with a `pub struct Roots` of its own, and neither
   `trustedRoots` nor `Certificate` is public, so the client could not
   reach the one source of trust. Built: option X of "Merging with part
   4", where `lsc/tls` keeps the roots and the chain check and exports
   `serverKey(chain, host, roots, now_ms) -> Bytes | TlsError`;
   `Certificate` and `trustedRoots` stay internal, and lsc/tls still
   declares no capability (ruling 5). "Merging with part 4" is
   rewritten against a4e3d606: tls_client deletes its `Roots`, and its
   servercert.lsc calls `tls.serverKey`. Tests: the harness's chain
   cases now check through `serverKey`, 2 new ones among them that hold
   its key and its host check, and lib/tls/tests calls it through the
   public names: a `tls.Roots` made by hand that holds a distrusted DER
   is refused (80), and so is one narrowed to it by a spread; narrowed
   to another root, the chain stops before the host check. The test at
   the level of `connect` comes with the merge (merge note 4).
3. Minor: the list was keyed by DER alone, so the same root issued
   again with another serial number was trusted. Now by subject and key
   too (decision 13). `distrusted_roots_are_left_out` issues each of the
   40 roots of distrusted.pem again with another serial number: each is
   left out, 38 named as distrusted, and the two whose DER part 5
   cannot parse for that.
4. Minor: `systemPem` joined the files, so a block that one file left
   open took in the next. Now each file is a PEM of its own (decision
   15), with harness cases of a root cut across two PEMs and
   `a_root_cut_across_two_files_is_no_root` across two files of
   SSL_CERT_DIR.

### Tests

tests/l8_tls_roots.rs, natively and on node (plain and under the
poisoned prelude), each node output compared with the native one:

1. `pem_cases_on_native_and_node`: 57 PEM cases and 14 chain cases,
   each with the roots or the error it must give: line ends, white space
   in and around blocks, junk and binary bytes between blocks, every
   base64 fault, other labels, a block with no END, an END of another
   label, header lines, a block too long, white space in a block at the
   bound and past it, dash lines in a block, an END line clipped and one
   with control bytes, copies, an empty PEM, and (round 3) several PEMs:
   a root cut across two, a copy in a later one, an other label cut
   across two, blocks numbered within their PEM, and an empty list. The
   chain cases check that a parsed root anchors part 5's
   `verifyServerChain`, that another root gives unknown_ca (48), that
   `trustedRoots` trusts what `certificates` shows for a `Roots`
   narrowed, widened or with `parsed` swapped by a spread, made by
   hand, with a copy, with no root, or with a certificate that does not
   parse, and (round 3) that `serverKey` gives the leaf's key and
   refuses another host (42).
2. `pem_bounds_on_native_and_node`: 16 MiB of PEM and one byte more,
   4,096 roots and 4,097, 4,096 with a copy, 8,192 CERTIFICATE blocks
   and 8,193, and (round 3) two PEMs past 16 MiB together and 4,097
   roots across two.
3. `pem_lines_in_bounded_memory_on_native_and_node` (round 2): 16 MiB
   of each of 14 kinds of line (LF, CR, CR LF, FF LF, junk, dash lines,
   other labels, dash lines in a block, spaces in a block, one line in a
   block, an END line of 16 MiB, empty blocks, BEGIN lines, bad blocks),
   in a program built with `--memory 256_mib`, and on node under
   `--max-old-space-size=256`. The first build ran out of its budget on
   the first of them. The last three end at the 8,193rd block.
4. `pem_lines_in_time_in_proportion` (round 2): dash lines, LF and
   lines of spaces in a block, 16 MiB against 2 MiB natively, at most
   16 times as long. On the Mac: 7.0, 7.5 and 6.0 times.
5. `distrusted_roots_are_left_out` (rounds 2 and 3): each of the 40
   certificates of tests/l8_tls_roots/distrusted.pem is on distrust.lsc's
   list under its name, by DER and by subject and key; alone they give
   no root, before Amazon Root CA 3 they give that one root and 40 lines
   "distrusted: <name> (...)", and a `Roots` made by hand with one is
   refused by `trustedRoots`. Each issued again with another serial
   number is left out too, by hand or in a PEM.
6. `the_system_bundle_parses_completely`: the platform's bundle, each
   block checked against a Rust reading of the same file: every block
   is a root, a copy, or a root of the distrust list, so named, and each
   root's key type matches `openssl x509`'s.
7. `the_macos_roots_are_ones_apple_or_mozilla_holds` (rounds 2 and 3,
   macOS only): each unexpired root the bundle gives is in Apple's store
   or in node's `tls.rootCertificates`, by DER or by subject and key;
   and no root it gives is one Mozilla removed (unless included issued
   again), or one Mozilla (ccadb.tsv) or Apple (the dates table of
   trustd's valid.sqlite3, else the copy in Certificates.bundle)
   distrusts by a date 398 days past. The roots the list says Apple
   distrusts must be in Apple's dates.
8. `the_system_roots_with_junk_between_blocks`: the same roots, written
   in six styles with junk, other labels, a copy and three bad blocks
   between them, give the same roots and name exactly the bad blocks.
9. `system_pem_reads_the_bundle_as_go_does`: 23 cases of SSL_CERT_FILE
   and SSL_CERT_DIR, including links, a dangling link, a FIFO, a link
   to a FIFO, /dev/zero and a link to it, a directory, a file that may
   not be read, bytes that are not UTF-8, a directory named again, each
   bound, the default, and (round 3) a file cut in two, which is two
   PEMs, each as it is.
10. `a_root_cut_across_two_files_is_no_root` (round 3): SSL_CERT_FILE
    with Amazon Root CA 4, and an SSL_CERT_DIR whose two files each hold
    half of Amazon Root CA 3, through `systemPem` and `parseRoots`: one
    root, and "file 2, block 1 at line 1: no END line". The two halves
    in one file give both roots.
11. `the_distrust_list_follows_ccadb` (round 3): the list against
    tests/l8_tls_roots/ccadb.tsv, as "Review round 3", item 1 says: each
    removed root listed by DER and key unless included issued again,
    each included root distrusted by a date 398 days past listed (4),
    Izenpe.com not yet, no root Mozilla includes for TLS listed but
    NetLock Arany, and each listed root accounted for.

tests/l8_tls.rs runs `parseRoots` and `serverKey` through the package's
public names (lib/tls/tests/main.lsc, "roots cases passed").

Results on the Mac (arm64, macOS 27, node 24.16.0), Nov 5 2026:

1. /etc/ssl/cert.pem: 333,483 bytes, 128 blocks. 92 roots and 36 left
   out, each as a root of the distrust list (round 2: 114 and 14; round
   1: 126 and 2). The 36: Camerfirma's two 2008 roots, TrustCor's three,
   Entrust's nine, Chunghwa's ePKI, NetLock Arany, E-Tugra Certification
   Authority, GeoTrust Primary Certification Authority - G2 and VeriSign
   Universal Root (Symantec), Staat der Nederlanden Root CA - G3, and 16
   that Mozilla removed not for cause: EC-ACC, certSIGN ROOT CA, emSign
   ECC Root CA - C3, Root CA - C1 and ECC Root CA - G3, Hellenic
   Academic 2011, SecureSign RootCA11, Network Solutions, Secure Global
   CA, SecureTrust CA, SwissSign Silver CA - G2, TeliaSonera Root CA v1,
   Trustwave's three Global roots, XRamp Global.
2. The roots by key: RSA 2048 38, RSA 4096 38, P-384 13, P-256 3.
   `openssl x509` gives the same for each root.
3. Of the 92, 82 have not expired, and each is in Apple's store or
   Mozilla's: 77 by DER, 5 by subject and key. None is one Mozilla
   removed, but 6 whose subject and key it includes in a newer
   certificate (GTS Root R1 to R4, GlobalSign ECC Root CA - R4,
   Firmaprofesional's), and none is distrusted by a date 398 days past
   in ccadb.tsv or in Apple's live valid database (14 roots with a
   date).
4. `lsc/tls_roots` and `parseRoots` on the bundle take 0.01 s natively,
   and the program 0.13 s on node with node's start.

Results on build host A (Linux x86_64, node v22.23.3, OpenSSL 3.0.13), Nov 5
2026:

1. /etc/ssl/certs/ca-certificates.crt (ca-certificates
   20260816ubuntu0.24.04.1): 180,744 bytes, 120 blocks. Round 3: 117
   roots and 3 left out, as roots of the distrust list: NetLock Arany
   (Class Gold) Fotanusitvany, which Mozilla still includes, and emSign
   ECC Root CA - C3 and emSign Root CA - C1, which Mozilla removed in
   NSS 3.131 and this package still holds. Round 2 left out none. The file changed on Oct 21, after the 182,140 bytes
   and 121 certificates of "The root store", item 1.4.
2. The roots by key: RSA 2048 19, RSA 4096 59, P-384 35, P-256 3,
   P-521 1. `openssl x509` gives the same for each root.
3. The suite at ebcc16f9 (`cargo nextest run --workspace`): every test of
   tests/l8_tls_roots.rs passes, the macOS test passing as a skip.

### C8

1. docs/reference.md: the section "TLS: the `lsc/tls` package"
   (`lsc doc tls`), with a runnable example of `parseRoots` and a
   checked one of `systemPem`, and rows for `lsc/tls` and
   `lsc/tls_roots` in "Libraries".
2. `lsc doc`: an unknown method on a `tls.` type names the topic `tls`
   (src/doc.rs and compiler/lsc/doc_topics.lsc, the same lines as part
   4's, so the two merge cleanly).
3. menus.rs: `b.parsePem()`, `s.x509()` and their kin on `Bytes` or
   `str` name `tls.parseRoots` (tests/help/bytes-pem.lsc and
   string-pem.lsc).
4. Native and node give the same output in every test above, and in
   the reference's two examples.
5. lsc, built from this branch on Nov 5 2026, matches the Rust lsc, so no file
   joins tests/compiler_lsc_n7/unmatched:
   1. `lsc --check` gives the Rust `lsc check --dev`'s error lines, and
      `lsc --ast` prints what the Rust `lsc ast` prints, on each new or changed
      `.lsc` file: lib/tls/roots.lsc, lib/tls/harness/roots/main.lsc,
      lib/tls/tests/main.lsc, lib/tls_roots/roots.lsc,
      lib/tls_roots/harness/main.lsc, the four tests/help files,
      doc_topics.lsc and carried.lsc;
   2. both pass the programs the tests assemble (the roots harness, the
      tls_roots harness and lib/tls/tests) and the reference's two
      examples.

   compiler/lsc/carried.lsc carries lib/tls/roots.lsc and
   lib/tls_roots/roots.lsc.

   Round 2, lsc built again from the branch (Nov 5 2026): the same
   holds for lib/tls/roots.lsc, the new lib/tls/distrust.lsc,
   lib/tls/harness/roots/main.lsc, lib/tls_roots/roots.lsc and
   carried.lsc. `lsc check --dev` passes the assembled roots harness,
   the tls_roots harness and lib/tls/tests; lsc's node build of each
   gives the Rust lsc's native output in every mode (`cases`, `bounds`, `lines`
   of all 14 kinds, `handmade`, `file` of the distrusted roots,
   `system`), and of the reference's example. A recorded gap: lsc's
   native build of the roots harness stops with "lsc2 found no label for
   a call of `open`", as lsc's native code has no `fs.open`, which the
   harness's `file` mode and lsc/tls_roots call. carried.lsc now carries
   lib/tls/distrust.lsc too.

   Round 3, lsc built again from the branch (Nov 5 2026): `lsc
   --check` gives the Rust `lsc check --dev`'s error line, and `lsc --ast`
   prints what the Rust `lsc ast` prints, on lib/tls/roots.lsc, distrust.lsc,
   harness/roots/main.lsc and tests/main.lsc, lib/tls_roots/roots.lsc
   and harness/main.lsc, and carried.lsc, written again for the three
   changed files. `lsc check --dev` passes the assembled roots harness,
   the tls_roots harness, lib/tls/tests and the reference's two
   examples, as the Rust lsc does. lsc's node build gives the Rust lsc's native output in
   each mode of the roots harness (`cases`, `bounds`, `lines` of all 14
   kinds, `system`, `file` of one PEM and of two, `handmade`), of the
   tls_roots harness under two settings of SSL_CERT_FILE and
   SSL_CERT_DIR, of lib/tls/tests ("roots cases passed") and of the
   reference's example. The gap of round 2 stands: lsc's native build
   still has no `fs.open`.
6. docs/script-mode.md lists `tls_roots` among the packages lsc
   carries.

### Merging with part 4

Done by the integration (Nov 5), under X, as items 1 to 7 say, but for
item 1's `parsed`, which the integration removed ("Integration",
decisions 1 to 3).

Part 4's review round 3 (a4e3d606, branch lsc/tls-handshake) made the
client a package of its own, `lsc/tls_client` in lib/tls_client, which
declares `random` and depends on `lsc/tls`. It has its own `pub struct
Roots: certificates: List<Bytes>` (config.lsc), a servercert.lsc hook
whose body is to parse the roots itself, and merge notes 1 and 2 that
move parts 5 and 6 into lib/tls_client. Part 7's roots must be the one
source of trust for that client: a `Roots` trusts exactly its
`certificates`, never a distrusted root, and never `parsed` alone
(review round 3, item 2). Two ways, the maintainers' to choose:

1. X, built here: `lsc/tls` owns the roots and the chain check. Parts 5
   and 7 stay in lib/tls, which needs no capability for them, so ruling
   5 holds. `serverKey` is public; `Certificate`, `trustedRoots` and
   part 5's functions stay internal. A program reads roots with lsc/tls
   and lsc/tls_roots alone, granting no `random`. This replaces part 4's
   merge notes 1 and 2 for parts 5 and 7.
2. Y: roots.lsc and distrust.lsc move to lib/tls_client with parts 5
   and 6, as part 4's merge notes 1 and 2 move part 5, and `parseRoots`
   becomes `tls_client.parseRoots`, as part 4's "The API" names it. The
   hook calls `trustedRoots` within the package, and `serverKey` need
   not be public. But reading roots then needs the package that
   declares `random`, and tests/l8_tls_roots.rs builds lib/tls_client's
   files.

Under X, the merge:

1. lib/tls_client/config.lsc: delete `pub struct Roots`. `Config.roots`
   and `config(roots, now_ms)` take `tls.Roots`. Part 4's tests that
   make `Roots(certificates: [...])` make `tls.Roots(certificates:
   [...], skipped: [], parsed: [])`, or `tls.parseRoots` of a test CA.
   An empty `certificates` is refused at the chain check (TlsError 80,
   "Roots.certificates holds no root"), where part 4 failed later with
   unknown_ca.
2. lib/tls_client/servercert.lsc's `serverPublicKey` becomes:

       key = tls.serverKey(chain, host, roots, now_ms)
       if key is tls.TlsError: return TlsError(alert: key.alert, message: key.message)
       key

   tls_client's tlserror.lsc is part 5's, copied, so the alert and the
   message pass as they are. The comment's body that parses
   `roots.certificates` itself goes: it would skip the distrust list.
3. Part 5 stays in lib/tls (part 4's merge note 2 changes): chain.lsc,
   der.lsc, x509.lsc, names.lsc and tlserror.lsc. tls_client keeps its
   own tlserror.lsc for its `TlsError`; its copy of names.lsc goes if
   nothing of the client calls it. Part 6b's `verify` is needed in both
   packages, by part 5's chain check and by the client's
   CertificateVerify hook; under X it stays in lib/tls, and the hook
   calls it through a public `tls.verify`, or part 6 settles it. (Now
   tls_client keeps no copies: "Integration", decision 13.)
4. A test at the level of `connect`, in tests/l8_tls_handshake.rs with
   the real servercert.lsc and part 5's stub `verify`: the test CA's
   `tls.Roots` connects; a `tls.Roots` made by hand whose
   `certificates` hold a distrusted DER (AffirmTrust Premium ECC,
   lib/tls/tests/main.lsc's `affirmTrustPremiumEccHex`) is refused with
   alert 80 before any chain is checked; one narrowed by a spread to a
   root that does not anchor the test's chain gives unknown_ca (48).
5. docs/reference.md: part 4 rewrote "TLS: the `lsc/tls` package" for
   lsc/tls_client. Keep one section: part 4's text for the client, then
   part 7's items for the roots, `serverKey` and lsc/tls_roots, with
   part 4's `tls_client.parseRoots` and `tls_client.Roots` written
   `tls.parseRoots` and `tls.Roots`, and its example's `systemPem` a
   `List<Bytes>`. In "Libraries", one row each for `lsc/tls`,
   `lsc/tls_client` and `lsc/tls_roots`. docs/l8-tls.md's "The API" is
   part 4's, with the same names changed.
6. Manifests: lib/tls/package.lsc keeps no capability and adds part 7's
   lsc/base64 dependency (gone since main retired lsc/base64);
   lib/tls_client/package.lsc is part 4's.
   tests/l8_tls_roots.rs and tests/l8_tls_x509.rs rewrite lib/tls's
   `capabilities: []`, which still holds. Lock lib/tls, lib/tls/tests
   and lib/tls_client again.
7. compiler/lsc/carried.lsc and doc_topics.lsc, and src/doc.rs: part 4
   changed them for lsc/tls_client. Keep both parts' lines, and write
   carried.lsc again after the merge.

## Constant time

Secret data: the X25519 scalar, the P-256 private key and the ECDH
shared secret, the traffic keys, the AES and GHASH
state, the Poly1305 key, the HMAC keys inside HKDF, and the tag compare.
Certificates and signatures are public.

The rules for secret code, under each option:

1. arithmetic with `wrap` only: `saturate`, `checked`, `abs`, `min` and
   `max` make a select;
2. no `if`, `while` or `==` on a secret;
3. no list or `Bytes` index from a secret;
4. a shift count that is a constant or public.

Rules 1 and 4 come from lsc.

1. lsc lowers its `Select` to a test and a conditional jump on x86_64
   (compiler/codegen/target_x86_64.lsc:521-529). On arm64 it is a `csel`
   (compiler/codegen/target_arm64.lsc:779-785).
2. compiler/lsc/lower_typed.lsc emits a `Select` for:
   1. a saturating add, sub or mul (1349, 1359, 1364);
   2. the count guard of every shift (1383, 1387, 1397);
   3. a saturating conversion (1430-1431);
   4. `abs` (1514, 1517), `min` and `max` (1524);
   5. the divisor of an unsigned checked multiply (1285).
3. compiler/lsc/lower.lsc:478 and :481 emit two more, for a saturating
   int multiply.
4. So under lsc on x86_64, each shift branches on its count. X25519's
   counts are public: the ladder's bit position. A secret count would
   branch.

### A: package code with masks, checked in the assembly (part 1)

1. A choice from a secret bit is a mask, 0 or -1, as X25519's `cswap`
   does (`cswap` and `maskOf` in lib/tls/x25519.lsc).
2. The guard is `the_x25519_swap_has_no_branch_and_no_select` in
   tests/l8_tls.rs.
   1. It compiles the code at clang -O2 for x86_64, from the native IR,
      on Linux hosts only: Mach-O labels differ.
   2. It compiles it for arm64 from `lsc::compile_to_ir_freestanding`,
      with the aarch64-none-elf flags and with aarch64-unknown-linux-gnu,
      on every host.
   3. It finds no branch and no `cmov` or `csel`-family select in the
      swap.
   4. It finds no select in the nine other functions of
      `SECRET_FUNCTIONS`. A listed function with no code of its own
      fails the test.
   5. `the_check_finds_a_swap_that_branches` is the negative control: a
      `cswap` that returns early on the mask fails with `cmovel` on
      x86_64 and `csel` on arm64.
   6. Under B, HMAC (in HKDF) and the Finished compare stay package
      code. Part 2 adds HMAC's functions, and part 4 the compare, to a
      list of this kind.
   7. Part 2's list is `KEY_SCHEDULE_FUNCTIONS`, checked by
      `the_key_schedule_has_no_select` on the same three targets. It
      links lib/tls and lib/sha256 with `lsc::link_modules`.
      1. It holds the built-in SHA-256's compression, with its message
         schedule, which lib/sha256 calls since the release after
         2026-11 (src/hash.lsc, `compress256`; before, lib/sha256's own
         `sha256Compress` and `sha256`), and the key schedule's
         functions that take a secret: `hkdfExtract`, `deriveSecret`,
         `handshakeSecrets`, `appSecrets`, `trafficKeys`, `finishedData`
         and `nextTrafficSecret`.
      2. It leaves out the built-in's `words256`, which reads the
         block's sixteen words for `compress256` (lib/sha256's
         `sha256Schedule` before), the hasher's `update` and `finish`,
         src/hmac.lsc's `keyBlock`, lib/sha256's `sha256` and
         `hmacSha256`, `hkdfExpand` and `hkdfExpandLabel`. clang makes
         selects there from public conditions only: a read's offset
         against a length, `Bytes` and `List` growth, a saturating add of
         lengths, and the padding's length. The comment above the list
         names each one.
      3. `the_check_finds_a_compression_that_selects` is the negative
         control: src/hash.lsc, linked as a package of the program's own,
         with a Ch that picks by an `if` on a bit of `e`, fails with
         `cmovel` on x86_64 and `csel` on arm64.
      4. Since the follow-up to part 2, the functions left out each have
         a select budget, `KEY_SCHEDULE_BUDGETS`, so a new select fails
         the test, and every function of lib/tls/keyschedule.lsc and
         lib/sha256 that the program reaches must be in one of the two
         lists. The native half reads x86_64 code, on x86_64 Linux only.
3. The check leaves out the code that reads bytes, and the comment above
   `SECRET_FUNCTIONS` says why for each function:
   1. `clamp` and `byteAt` read the scalar. clang makes `cmov` there
      from public conditions: the index against the length, `clamp`'s
      `i == 0` and `i == 31`, and the growth of `Bytes.push`.
   2. `load32`, `load24` and `feFromBytes` read the u-coordinate, which
      is public. `load32` makes the same bounds `cmov`.
   3. A select on a public condition takes the same time for every
      scalar. The check cannot tell a public condition from a secret
      one, so it does not read these functions at all, and the claim
      for them rests on reading the source.
4. Pros: no language change; it works today; X25519 passes it.
5. Cons:
   1. A package has no volatile store: `rt.*`, `Addr` and `asm` are for
      the runtime only (src/check/runtime.rs;
      docs/runtime-in-lightscript.md:147-156). So nothing hides a mask
      from LLVM, as `hiddenMask` does in runtime/ed25519.lsc:179-208.
      The test catches a change only for the clang it runs.
   2. It checks the Rust lsc only. The Rust lsc freezes after N12,
      and lsc has no such check.
   3. A package cannot wipe a secret from memory
      (the header comment of lib/tls/x25519.lsc).
   4. ctgrind. tests/ed25519/ctgrind.rs marks the secret undefined with
      a Valgrind client request, and calls exported runtime symbols. A
      package function has no exported symbol and cannot make the
      request. So ctgrind for `lsc/tls` needs a test-only export in the
      Rust harness; whether `lsc::compile_to_ir` allows one is
      unverified.

### B: a runtime unit behind a builtin namespace (from part 3)

1. AES-GCM, ChaCha20-Poly1305 and X25519 move into `runtime/` units, as
   Ed25519 did (docs/ed25519.md). `lsc/tls` calls a builtin namespace.
   Part 3 names it in this doc.
2. Pros:
   1. the volatile mask of `hiddenMask`;
   2. the ctgrind harness of tests/ed25519/ctgrind.rs, as it is;
   3. a secret can be wiped;
   4. node can map the namespace to `node:crypto` (OpenSSL), as
      `ed25519` does. node then gets a constant-time AEAD.
3. Cons:
   1. a language change, so it lands in both compilers until N12,
      and in the node runtime;
   2. a larger review, and more runtime surface.

### C: a `@constantTime` annotation

1. The checker refuses, inside an annotated function, each form that the
   rules above forbid. Codegen keeps masks opaque to LLVM.
2. Pro: the compiler enforces the rules for any crypto code.
3. Cons:
   1. The language has no notion of a secret value. The checker must
      treat every value as secret, or gain taint tracking.
   2. It is the largest change, in both compilers.
   3. It constrains the source, not LLVM, so the assembly checks stay.

### The choice and where the checks run

1. The maintainers chose on Oct 13 2026: A for part 1, since X25519 is
   built so, and B from part 3, where AES and GHASH bring table and
   multiply leaks. The reasons: the volatile mask, the key wipe, and the
   ctgrind harness as it is. Part 3:
   1. names the builtin namespace in this doc;
   2. moves X25519 into a runtime unit with the AEADs;
   3. puts the ctgrind run on build host E in its PR body;
   4. checks whether lsc exports the unit's symbols, which item 5
      needs.
2. The clang check runs with each `cargo test`, on any host with clang.
   build host A has clang (/usr/local/bin/clang) and objdump.
3. ctgrind needs Valgrind on Linux. build host A has no Valgrind. build host E has
   Valgrind 3.22.0 and clang 18.1.3, and it ran the Ed25519 ctgrind on
   Oct 12 2026 with 0 errors (docs/bindings.md:160-188).
4. arm64 Linux is not run. arm64 macOS needs dudect, which is not built.
5. An lsc check could disassemble lsc's output with objdump and read
   the secret functions. Whether lsc emits function symbols is
   unverified.

## The `crypto` namespace (part 3a)

Built Nov 4 2026 on branch lsc/tls-aead: X25519 and ChaCha20-Poly1305 in a
runtime unit behind the builtin namespace `crypto` (option B). AES-128-GCM,
part 3b, joined it on branch lsc/tls-aes (the next section), and the
record layer comes after it.

### The name

The namespace is `crypto`. The reasons:

1. It names what it holds, and `lsc doc crypto` (docs/reference.md,
   "Crypto") already covers `hash`, `hmac`, `hkdf`, `uuid` and `ed25519`,
   so a reader finds the AEAD where the hashes are. The unknown-method
   help for `Bytes` sends `b.encrypt()`, `b.seal()`, `b.x25519()` and
   their kin there (src/check/menus.rs, `bytes_guess`).
2. It is a library namespace (src/modules.rs, `LIBRARY_NAMESPACES`), as
   `hash` is. Every library namespace is a built-in
   name, as `ed25519` is: a program's own top-level item or import named
   `crypto` is an error, which `lsc fix` repairs by renaming the item to
   `myCrypto`, and a parameter or local named `crypto` hides the
   namespace where it is in scope. No tracked `.lsc` file names `crypto`
   today but in comments (`git grep -w crypto`), and tests/l8_crypto.rs
   builds a program with a local `crypto` and checks that one with a
   function `crypto` is refused.
3. The other names weighed:
   1. `tls` is the name a program imports `lsc/tls` by, so it would hide
      the package.
   2. `aead` leaves out X25519.
   3. `ct`, `secret` and `sodium` say nothing to a reader of
      docs/reference.md.
4. One namespace serves part 3b. Each AEAD engine takes the algorithm as
   its first operand: 1 is ChaCha20-Poly1305, and AES-128-GCM is 2. So 3b
   added `crypto.aes128GcmSeal` and `crypto.aes128GcmOpen` to
   src/crypto.lsc, its code to the unit, and one name and one key length
   to node's runtime. The checker, both code generators and `CryptoError`
   stayed as they were, as planned.

### The API

    pub error struct CryptoError:
      message: str

    crypto.x25519(scalar: Bytes, u: Bytes) -> Bytes | CryptoError
    crypto.x25519PublicKey(scalar: Bytes) -> Bytes | CryptoError
    crypto.chacha20Poly1305Seal(key: Bytes, nonce: Bytes, aad: Bytes, plaintext: Bytes) -> Bytes | CryptoError
    crypto.chacha20Poly1305Open(key: Bytes, nonce: Bytes, aad: Bytes, sealed: Bytes) -> Bytes | CryptoError
    crypto.aes128GcmSeal(key: Bytes, nonce: Bytes, aad: Bytes, plaintext: Bytes) -> Bytes | CryptoError
    crypto.aes128GcmOpen(key: Bytes, nonce: Bytes, aad: Bytes, sealed: Bytes) -> Bytes | CryptoError

1. `x25519` is RFC 7748 section 5: the scalar is clamped and the top bit
   of `u` ignored. A result of all zero is a `CryptoError`: the peer's key
   had small order (RFC 8446 section 7.4.2).
2. `x25519PublicKey(s)` is `x25519(s, 9)`.
3. Seal gives the ciphertext, then the 16-byte tag. Open takes them so,
   compares the whole tag, and gives no byte of the plaintext when it does
   not match.
4. A scalar, a key or a public key of other than 32 bytes, a nonce of
   other than 12, a sealed input shorter than 16, and a text or AAD over
   2^38 - 64 bytes are each a `CryptoError` that names the call and the
   length. The key and the nonce are checked before the input's length,
   as Wycheproof's InvalidNonceSize cases expect. AES-128-GCM's key is 16
   bytes, and its limits are 2^36 - 32 bytes of text and 2^61 - 1 of AAD
   (part 3b, item 4).

### How it is built

Part 3a built this with the Rust lsc, whose src/ files went with it;
the paths below are lsc's, as of Nov 14 2026.

1. compiler/lsc/carried/crypto.lsc is the hidden module, linked into a
   program that names `crypto`, as `hash` is
   (compiler/lsc/modules.lsc, `hiddenModules`). It holds every check and
   every message, once for both targets. Only it calls the engines, which
   the checker types in a function of `lsc-builtin::crypto::` only
   (compiler/lsc/typer_receivers.lsc, `cryptoEngine`):
   `crypto.engineX25519`, `crypto.engineSeal` and `crypto.engineOpen`
   (part 3a; AES-128-GCM is their algorithm 2, part 3b),
   `crypto.engineP256` and `crypto.engineP256Verify` ("P-256 ECDSA"), and
   `crypto.engineCbc`, AES-CBC and Fernet, and
   `crypto.engineRsa`, RS256 ("RS256 RSA signatures"). A program's
   `crypto.engineSeal` is "not defined".
2. Native: the `crypto` runtime unit, runtime/crypto.lsc (the entries:
   `lsc_crypto_x25519`, `lsc_crypto_seal`, `lsc_crypto_open`,
   `lsc_crypto_cbc`, `lsc_crypto_p256` and `lsc_crypto_rsa`),
   runtime/crypto-x25519.lsc, runtime/crypto-chacha20.lsc,
   runtime/crypto-aes.lsc, runtime/crypto-p256.lsc and
   runtime/crypto-rsa.lsc, joined (compiler/lsc/units.lsc). lsc links
   it beside a program that calls an engine, and
   compiler/lsc/lower_crypto.lsc builds a packet for each call and runs
   the entry through `lsc_system_call`, as lower_ed25519.lsc does.
3. Ports. X25519 is Monocypher 4.0.3's `scalarmult`, on the field code of
   runtime/ed25519.lsc, copied so that a program that agrees on a key
   links no Ed25519. ChaCha20 is RFC 8439 section 2.3; Poly1305 is
   Monocypher's `poly_blocks` and `crypto_poly1305_final`. Monocypher is
   CC0 1.0.
4. node: compiler/lsc/carried/jsgen-runtime-crypto.js maps the engines
   to `node:crypto`: `diffieHellman` on keys made from RFC 8410 DER,
   `createCipheriv` with `chacha20-poly1305` and `aes-128-gcm`, P-256's
   ECDH, hashes and HMACs ("P-256 ECDSA"), and `aes-128-cbc`,
   `aes-256-cbc` and `createHmac` for `crypto.engineCbc`, whose padding
   check and tag compare are its own JS, and `createPrivateKey`,
   `createPublicKey`, `sign` and `verify` on JWKs for `crypto.engineRsa`,
   whose base64 decoding and checks of a key's parts are its own JS. A program build imports `node:crypto`, a
   library build takes it from `process.getBuiltinModule` at load, and
   each method is captured at load, so a poisoned prelude changes nothing.
   A library still loads on a host without it, or whose
   `getBuiltinModule` throws for it, and each call throws there.
   A module also loads where `node:crypto` makes no `chacha20-poly1305`
   cipher (FIPS mode, or a BoringSSL build such as Electron's): it takes
   the cipher methods from an `aes-128-gcm` pair instead, so AES-128-GCM
   and the other engines run, and a ChaCha20-Poly1305 seal or open throws
   with a message. Only a build whose code calls an engine
   carries the runtime: a string that holds an engine's name adds
   nothing.
   OpenSSL refuses an all-zero X25519 result, so a zero result could not
   give native's bytes on node; it is a `CryptoError` on both.
   1. Only OpenSSL's own two failures give `null`: the all-zero result
      (`ERR_OSSL_FAILED_DURING_DERIVATION`) and the tag mismatch
      ("Unsupported state or unable to authenticate data"), the same on
      node 22.23.3, 24.16.0 and 26.4.0. Any other error is thrown, so a
      patched host never passes for a key of small order or a forged
      record.
   2. Node 26's `diffieHellman` writes each key's type into the key's
      slot array by index, which the poisoned prelude's
      `Array.prototype[3]` setter sees. tests/l8_crypto/node-key-gate.js
      lets node's own write through, as tests/golden_node.rs's
      `PROC_GATES` does for node's own calls, in tests/l8_crypto.rs and
      tests/l8_tls.rs.
5. Freestanding: a call of the module is refused, "the `crypto` runtime
   unit, which the freestanding link does not carry"
   (compiler/lsc/bare_check.lsc).

### Constant time and secrets

1. The two choices from a secret are masks through a volatile store and
   load, as in runtime/ed25519.lsc: the ladder's swap (`hiddenMask`) and
   open's mask of the plaintext by the verdict (`hiddenMask64`).
   Poly1305's final reduction is Monocypher's carry arithmetic, which
   subtracts 2^130 - 5 zero times or once with no choice. Loops and
   branches count bytes, which are public.
2. `tagsEqual` reads both 16-byte tags whole, with no early exit
   (Monocypher's `crypto_verify16`). Open writes the plaintext masked
   with the verdict, so a forged record leaves zeros, and the verdict is
   public only once the entry hands it back.
3. Each entry runs its step in a frame of its own, then zeroes the
   8 KiB below its frame (`wipeBelow`, x86_64 and arm64 `asm`).
4. The X25519 result and an opened plaintext are allocated with a drop,
   `@lsc.crypto.secret.drop`, that zeroes them with the runtime's
   volatile `bzero` before the buffer is freed. On node, the PKCS#8
   buffer of the scalar and node's own copies of a result are zeroed.
5. After the stack, `wipeBelow` zeroes each register a call may change:
   the general ones, xmm0 to xmm15 on x86_64, and on arm64 v0 to v7, v16
   to v31 and the upper halves of v8 to v15, whose lower halves a call
   keeps. lsc, which builds the unit, reserves x18 on Linux arm64 here
   as everywhere, so a call gives the rest back as its caller had them
   (tests/compiler_lsc_secrets.rs checks lsc's build for x86_64, and for
   arm64 where the host can run it; part 3a's clang build, which reserved
   x18 the same way, went with the Rust lsc). Not wiped: the caller's
   key, scalar and plaintext `Bytes`, which may be shared; a copy a
   program makes of a secret.
6. The checks as part 3a built them, of the Rust lsc's clang build, in
   tests/l8_crypto.rs. They went with the Rust lsc's sources. As
   of Nov 14 2026, tests/compiler_lsc_secrets.rs checks the unit as
   lsc builds it: a stack probe of each step and entry, for x86_64, and
   for arm64 where the host can run it, after which no secret word is
   left on the stack or in a register; ctgrind of every entry on x86_64,
   with a negative control in code that only one entry calls, for each
   entry (`feCswap` for x25519, `chachaSeal` for seal, `aesGcmOpen` for
   open, `pkcs7Valid` for cbc and `montMul` for p256), each entry's
   secrets marked for its own call only; and `hiddenMask`'s and
   `hiddenMask64`'s volatile store and load in the built program. Part
   3a's checks were:
   1. The whole unit, compiled at clang -O2 for x86_64 and arm64 Linux
      (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`) on any
      host, has no `cmov` and no `csel`-family select. `feCswap`,
      `tagsEqual` and `nonzero32` have no branch either; each is
      `@noinline` so that the check can find its code. The IR keeps the
      volatile `hiddenMask` loads.
   2. Negative control: an `if b == 0: return` in `feCswap` fails with
      `je` on x86_64 and `cbz` on arm64.
   3. A stack probe (tests/l8_crypto/stack.rs) runs each step and entry
      on a stack filled with a marker: each step's deepest frame is under
      the 8 KiB wipe, and after each entry no 8-byte word of the clamped
      scalar, the key or the key stream is left. Its control call, a 4 KiB
      frame that keeps 8 such words, shows the search finds them.
   4. ctgrind (tests/l8_crypto/ctgrind.rs): X25519, seal, and open of a
      good and of a forged record, with the scalar, the key and the
      plaintext marked undefined under Valgrind's memcheck. A control
      run, a branch on a byte marked so, must be reported first, so a
      client request that Valgrind ignored fails the test.
7. When part 3a was built, lsc built no program that called the
   engines natively, so the claim covered builds by the Rust lsc, as
   risk 1 says. lsc builds them now (compiler/lsc/lower_crypto.lsc),
   and the claim is held by item 6's checks of lsc's build.

The ctgrind run, Nov 4 2026, on build host E (x86_64 Ubuntu, Valgrind 3.22.0,
Ubuntu clang 18.1.3), `cargo test --locked --test l8_crypto -- --ignored
--nocapture the_crypto_unit_passes_ctgrind`:

    ==1933435== Command: .../target/tmp/l8_crypto/ctgrind-1933394/ctgrind
    ==1933435==     in use at exit: 548 bytes in 2 blocks
    ==1933435==   total heap usage: 11 allocs, 9 frees, 2,714 bytes allocated
    ==1933435== ERROR SUMMARY: 0 errors from 0 contexts (suppressed: 0 from 0)
    test the_crypto_unit_passes_ctgrind ... ok

The control, the same binary with the argument `control`:

    ==1933459== Conditional jump or move depends on uninitialised value(s)
    ==1933459==    at 0x11D9B7: ctgrind::main (ctgrind.rs:121)
    ==1933459==  Uninitialised value was created by a client request
    ==1933459== ERROR SUMMARY: 1 errors from 1 contexts (suppressed: 0 from 0)

### Tests

1. RFC 7748 section 5.2's two vectors and section 6.1's keys and shared
   secret; RFC 8439 sections 2.8.2 and A.5, each of the 16 tag bytes
   flipped, and a flipped ciphertext and AAD byte; an empty plaintext and
   AAD, and each wrong length. In the unit itself, on the host and on
   arm64 under qemu: RFC 8439 sections 2.3.2, 2.4.2 and 2.6.2 and the
   field's edge cases, p - 1, p, p + 1 and 2^255 - 1 (the Rust lsc's
   src/runtime_units.rs, which went with it; tests/l8_crypto.rs
   still runs the RFC vectors through the namespace on both targets).
2. Wycheproof, vendored from C2SP/wycheproof at 12fd3aaf with its LICENSE
   (tests/l8_crypto/README.md, which gives each file's sha256):
   x25519_test.json, 518 cases, and chacha20_poly1305_test.json, 325.
3. Each vector runs native and on node, plain and under the poisoned
   prelude, and the two print the same bytes and the same errors.

### Deviations from the plan, and why

1. Part 4 item 4 said X25519 gives zero for a small-order key and the
   handshake checks it. Now `crypto.x25519` gives a `CryptoError` there,
   since node cannot give zero (above). The handshake, part 4, will map
   it to illegal_parameter (47). lib/tls/tests/main.lsc expects
   `tls.X25519Error` for u = 0 and u = 1.
2. lib/tls/x25519.lsc keeps its API, `x25519`, `x25519Base` and
   `X25519Error`, and calls `crypto`. So its package-level checks in
   tests/l8_tls.rs, `SECRET_FUNCTIONS` and the swap's branch test, are
   gone, replaced by the unit's checks above. The key schedule's select
   check leaves x25519.lsc out of its freestanding link, which refuses
   `crypto`.
3. "The choice", item 1.4, asked whether lsc exports the unit's
   symbols. lsc links the unit since Nov 6 2026 ("lsc", below), but
   compiles it into the program with no exported symbols, so ctgrind
   ran on the Rust lsc's build only. Since then
   tests/compiler_lsc_secrets.rs builds a copy of the unit in which a
   wrapper of the test's own takes each export and calls the real entry
   between its marks, and runs ctgrind on lsc's build (Nov 14 2026; the
   note at the top of this file).
4. Risk 11 (secrets stay in memory) ends for X25519 and
   ChaCha20-Poly1305. HKDF's keys are still package code.

### lsc

lsc has the namespace, its checks and its engines:

1. Like lsc: the namespace and its members (compiler/lsc/modules.lsc),
   the engines' types (typer.lsc, `cryptoEngine`), the node target's
   module, byte for byte (js_gen.lsc and main.lsc, after `add_crypto`),
   and the `lsc doc crypto` topic.
2. The native engines (Nov 6 2026, until then lsc
   refused them with "lsc2 has no code for `crypto.engineX25519` yet"):
   compiler/lsc/lower_crypto.lsc builds each engine's packet as
   src/codegen/crypto_host.rs does and runs the unit's entry through
   `lsc_system_call`, and the unit's six files are an lsc unit
   (units.lsc). The results and the nulls are the Rust lsc's:
   tests/programs/crypto-engines.lsc prints the same bytes built by
   either, and tests/l8_tls.rs's lsc builds use lib/tls itself. With
   `LSC_TEST_COMPILER` a stage-2 lsc, 64 of the 65 l8_tls* and
   l8_crypto tests pass (Nov 6, build host B). The one left,
   tests/l8_tls_handshake.rs's `the_client_wipes_its_secrets_from_memory`,
   stops at another gap: lsc stands aside at `stdio.prompt` in a program
   that starts a task.
3. The secret drop: lsc's stopgap heap runs no drop callback (heap.lsc,
   `releaseOps`), so a secret's buffer has a drops function instead, the
   made function "crypto.secret", which every release runs before it
   frees the buffer. It zeroes the buffer's whole capacity, not only its
   length (risk 20), and a `push` that grows the buffer keeps it on the
   old buffer too (heap.lsc, `growOps`). The receiver of `hex()`, `text()`,
   `textLossy()`, `varint` or a fixed-width read, and both operands of
   `equalSecret`, are released after the call when they are new, and
   `textLossy()`'s `str` owns its reference (lower_frees.lsc,
   `readsKid`; lower_bytes.lsc, `makesBytes`): lsc kept these, so a
   secret released there was never zeroed. tests/l8_crypto.rs reads a
   running program's memory from outside and finds no released secret,
   in the Rust lsc's build and in lsc's. Since Nov 6, lsc also
   releases a generator's bindings, as its sequence ends or its state's
   last reference goes (lower_generators.lsc, `lowerGeneratorDrops`), and
   a new receiver or base of a `?.` call or a `?.f`, and a `?.` call's
   new result owns its references (lower_typed.lsc, `lowerOptionalCall`).
   It no longer refuses either beside the unit, and tests/l8_crypto.rs
   checks both.
4. Constant time: lsc compiles the unit with its own code generator,
   not clang. When this part was built, no check covered that code
   (risk 1); tests/compiler_lsc_secrets.rs's ctgrind and stack
   probe now do (Nov 14 2026; risk 1's status).

## AES-128-GCM (part 3b)

Built Nov 4 2026 on branch lsc/tls-aes, on part 3a's branch: AES-128-GCM,
TLS_AES_128_GCM_SHA256's AEAD (0x1301), in the `crypto` unit, as the
engine's algorithm 2.

### The API

    crypto.aes128GcmSeal(key: Bytes, nonce: Bytes, aad: Bytes, plaintext: Bytes) -> Bytes | CryptoError
    crypto.aes128GcmOpen(key: Bytes, nonce: Bytes, aad: Bytes, sealed: Bytes) -> Bytes | CryptoError

1. As the ChaCha20-Poly1305 pair: seal gives the ciphertext, then the
   16-byte tag; open compares the whole tag and gives no byte of the
   plaintext when it does not match.
2. The key is 16 bytes and the nonce 12, and the tag is 16 bytes, as TLS
   1.3 uses them. A key of 24 or 32 bytes (AES-192, AES-256), a nonce of
   another length (GCM's GHASH-derived J0) and a shorter tag are not
   offered: a key or a nonce of another length is a `CryptoError` that
   names the call, what is wrong and the length, the key checked first.
3. The limits are SP 800-38D's (section 5.2.1.1): 2^36 - 32 bytes of text
   (2^39 - 256 bits), so the 32-bit counter, from 2, never wraps; and
   2^61 - 1 bytes of AAD, so its length in bits fits GHASH's 64-bit field.
   src/crypto.lsc checks both, and the unit's step checks them again, as
   it does ChaCha20-Poly1305's.

### How it is built

1. runtime/crypto-aes.lsc, the unit's fourth file, ports BearSSL 0.6
   (MIT, Thomas Pornin) [17]:
   1. AES is `aes_ct64`: four blocks at a time, bitsliced in eight 64-bit
      words (`aesOrtho`, `interleaveIn`, `interleaveOut`), the S-box as
      Boyar and Peralta's circuit of 115 gates, 32 of them AND
      (`aesSbox`), and ShiftRows, MixColumns and AddRoundKey on the words. The key schedule is
      `br_aes_ct64_keysched` and `br_aes_ct64_skey_expand` for 16-byte
      keys: SubWord through the bitsliced S-box, the round constants from
      a 10-byte table indexed by the round, which is public.
   2. GHASH is `ghash_ctmul64` (`bmul64`, `rev64`, `ghashMultiply`): a
      carry-less multiply from integer multiplies with three-bit holes,
      Karatsuba in both bit orders, and the reduction by shifts.
   3. GCM is SP 800-38D section 7 with a 96-bit IV: one batch of four
      blocks gives H = AES(0^128) and AES(J0); the text runs from counter
      2 (`aesXor`, as `br_aes_ct64_ctr_run`); the tag is GHASH over the
      AAD and the ciphertext, each padded to 16 bytes, and their lengths
      in bits, XOR AES(J0).
2. Each call takes the key as `Bytes`, so each call runs the key
   schedule: about 1.2 microseconds of fixed cost on build host E, beside 0.3
   for ChaCha20-Poly1305 (Speed, below). A 16 KiB record pays it
   once. A keyed handle would save it; the record layer, part 3's item 4,
   can ask for one if it measures the need.
3. runtime/crypto.lsc's steps take algorithm 2 with its own limits, and
   the packet, the entries, the wipe and the drop of an opened plaintext
   are part 3a's.
4. node: src/jsgen-runtime-crypto.js maps algorithm 2 to OpenSSL's
   `aes-128-gcm` with a 16-byte key view; the methods it captured at load
   from a ChaCha20-Poly1305 cipher are the same functions, since both
   ciphers share one prototype (checked on node 24.16.0 and 26.4.0). A
   failed tag is the same "Unsupported state or unable to authenticate
   data" error, which gives `null`.

### Constant time and secrets

1. No table: the S-box is logic on the bitsliced words, so no memory
   index comes from the key, the plaintext, H or the tag. The only table,
   the round constants, is read at the round's index.
2. No branch on a secret: the loops count rounds, batches, blocks, bytes
   and key-schedule words. GHASH's 64-bit multiplies take the same time
   for every operand on x86_64 and arm64 [17, "Constant-Time Mul"]; not
   measured here.
3. Open compares the whole tag with part 3a's `tagsEqual` and masks the
   plaintext with the verdict through `hiddenMask64`, so a forged record
   gives zeros.
4. The round keys (88 words), the key schedule's 44 words, H and the
   GHASH state, AES(J0) and the key stream live in the step's frames,
   which the entry's 8 KiB wipe covers: the AES steps reach 1,519 and
   1,535 bytes below their frame on the Mac.
5. The checks, in tests/l8_crypto.rs:
   1. The unit-wide check of part 3a covers the new file: no `cmov` and
      no `csel`-family select in clang's -O2 code of the whole unit for
      x86_64 and arm64 Linux. `aesSbox` and `ghashMultiply` are
      `@noinline` and in `BRANCH_FREE`: no branch either. `aesGcmOpen`
      takes its mask from `hiddenMask64`.
   2. Negative controls: an early return in `aesSbox` on the state's first
      word, and in `ghashMultiply` on a bit of the hash, each fail the
      check with a branch in that function (`je` on x86_64; `cbz` and
      `tbz` on arm64), as `feCswap`'s control does.
   3. The stack probe runs the AES seal and open steps and entries: each
      step fits the wipe, the open step alone leaves 8 words of the AES
      key or key stream (so the search finds them), and each entry leaves
      none.
   4. ctgrind seals and opens, a good and a forged tag, with the AES key
      and plaintext marked undefined. A second control, a table read at a
      secret index, must be reported, as a table-driven AES would be.

The ctgrind run, Nov 4 2026, on build host E (x86_64 Ubuntu, Valgrind 3.22.0,
Ubuntu clang 18.1.3), commit 43aa0f9b, `cargo test --locked --test
l8_crypto -- --ignored --nocapture the_crypto_unit_passes_ctgrind`: both
controls reported, then part 3a's calls and the AES seal and opens with no
error:

    control: reported
    control-index: reported
    ==2415359== Command: .../target/tmp/l8_crypto/ctgrind-2415317/ctgrind
    ==2415359==   total heap usage: 13 allocs, 11 frees, 2,808 bytes allocated
    ==2415359== ERROR SUMMARY: 0 errors from 0 contexts (suppressed: 0 from 0)
    test the_crypto_unit_passes_ctgrind ... ok

The second control, the same binary with the argument `control-index`:

    ==2419417== Use of uninitialised value of size 8
    ==2419417==    at 0x11E320: ctgrind::main (ctgrind.rs:136)
    ==2419417==  Uninitialised value was created by a client request
    ==2419417== ERROR SUMMARY: 1 errors from 1 contexts (suppressed: 0 from 0)

### Speed

The probe: a LightScript program seals one 16,384-byte record (a full TLS
record) under a 13-byte AAD 600 times with each AEAD, then opens it 600
times, and prints MB/s (10^6 bytes a second). It is built with `lsc build`
(native) and `lsc build --target node --main` (node), from commit
43aa0f9b, and each row is the median of five runs.

build host E: AMD EPYC 7402P (Zen 2, 24 cores, the `schedutil` governor), Ubuntu,
clang 18.1.3, node 26.4.0 with OpenSSL 3.5.7; idle:

| Run | ChaCha20-Poly1305 seal | open | AES-128-GCM seal | open |
| --- | --- | --- | --- | --- |
| native | 194 | 121 | 42.8 | 41.6 |
| native, on one CPU (`taskset -c 5`) | 292 | 269 | 95.6 | 93.3 |
| native, the entry on the worker (an experiment, below) | 365 | 341 | 103 | 101 |
| node | 154 | 218 | 228 | 263 |
| node, on one CPU | 138 | 216 | 250 | 263 |

The Mac: Apple M5 Pro, Apple clang 21, node 24.16.0 with OpenSSL 3.5.6,
under a load average of 50 to 60 on 18 cores from other work:

| Run | ChaCha20-Poly1305 seal | open | AES-128-GCM seal | open |
| --- | --- | --- | --- | --- |
| native | 310 | 277 | 104.5 | 95.6 |
| node | 72 to 209 | 74 to 216 | 67 to 241 | 64 to 417 |

The node runs on the Mac spread too far under that load for a median to
mean much; the range of the five is given.

The unit alone, without a program: a C driver that calls the entries of
the unit as clang compiles it at -O2, on one CPU of build host E, per call:

| Text | ChaCha20-Poly1305 seal | AES-128-GCM seal |
| --- | --- | --- |
| 0 bytes | 0.29 µs | 1.24 µs |
| 64 bytes | 0.43 µs | 1.86 µs |
| 1,024 bytes | 2.95 µs | 11.1 µs |
| 16,384 bytes | 43.5 µs (377 MB/s) | 158 µs (104 MB/s) |

What they show:

1. The bitsliced AES-128-GCM runs at about 100 MB/s on both targets,
   about a third of ChaCha20-Poly1305's speed. A callgrind count on build host E
   puts a 16 KiB seal at 1.9 million instructions: GHASH's multiply 33 %,
   the S-box 30 %, ShiftRows 16 %, the rest of the rounds 13 %, and the
   bit transposes and the XOR of the text 8 %.
2. A native program on build host E runs at about half the unit's speed for
   ChaCha20-Poly1305 and two fifths for AES-128-GCM. The instruction counts are the unit's, so the
   loss is in the call: each entry is a packet through `lsc_system_call`,
   which suspends the task, queues it for one of the four I/O threads,
   which run the entry, and then makes it runnable on a worker again. Two
   thread hops a call, and the I/O thread runs on a core the governor has
   clocked down. On one CPU the program comes to 92 % of the unit's
   speed for AES-128-GCM and 78 % for ChaCha20-Poly1305, whose calls are
   shorter, so the hops weigh more. An experiment on build host E, not
   committed, ran the seal and open entries through
   `lsc_system_call_worker` (the task's own worker runs the call on its
   system stack, as the runtime's close, kill and stdio calls do): AES
   103 and 101 MB/s and ChaCha20-Poly1305 365 and 341, unpinned. The
   entries never block, so FFI rule 2 does not send them to an I/O
   thread, and rule 1's system stack holds on the worker too. Today a
   server's crypto also shares the four I/O threads with its file I/O; on
   the worker it would not, but a long seal would hold the worker that
   runs it. The change touches part 3a's entries and Ed25519's: a
   follow-up, for the record layer (part 3's item 4), which measures
   it. On the Mac the hops cost little.
3. On node both AEADs are OpenSSL's, with AES-NI or the ARMv8 crypto
   instructions, but the program's copies between `Bytes` and `Buffer`
   and the cipher's setup each call bound it: about 250 MB/s on build host E for
   a 16 KiB record. node:crypto in a plain loop, a new cipher a record,
   seals at about 480 MB/s (AES-128-GCM) and 410 (ChaCha20-Poly1305) there;
   OpenSSL itself (`openssl speed -evp`, 16 KiB blocks) at 3,986 and 1,809
   MB/s on build host E (OpenSSL 3.0.13) and 5,712 and 1,714 on the Mac (4.0.3).

### Tests

1. The GCM spec's test cases with a 128-bit key (McGrew and Viega, 2005,
   appendix B; the source of SP 800-38D's examples) [12]: cases 1 to 4
   seal and open; cases 5 and 6, with an 8-byte and a 60-byte IV, are
   refused for the nonce. Case 4's open with each of the 16 tag bytes
   flipped, and with a bit of the ciphertext and of the AAD flipped. Each
   value was checked against node 26.4.0's OpenSSL.
2. Wycheproof's aes_gcm_test.json, vendored at 12fd3aaf as part 3a's
   files are: 316 tests, every tag 128 bits. The 67 with a 128-bit key
   and a 96-bit IV run (40 valid, 27 with a modified tag); the other 249
   are refused, for the key (192 and 256 bits) or for the IV (0 to 2056
   bits but 96), with the error each must give.
3. The refusals: a key of 32 and of 15 bytes, a nonce of 13, an input
   shorter than its tag; and an empty plaintext under an AAD.
4. AES-128-GCM against OpenSSL at every plaintext length from 0 to 272
   bytes, and 16,385, each with an AAD of its own length: native's bytes
   are node's, and each open gives the plaintext back
   (`aes_gcm_agrees_with_openssl_at_every_length`). It covers every length
   modulo the 64-byte batch and the 16-byte block, over several batches.
5. In the unit (src/runtime_units.rs), on the host, and on arm64 under
   qemu where qemu and lld are: FIPS 197's appendix C.1 and B blocks in
   lanes 0, 1 and 3 of the bitsliced batch, GHASH of the GCM spec's case
   2, and case 4's seal, open and forged open through the entries.
6. Each program vector runs native and on node, plain and under the
   poisoned prelude.

### Deviations from the plan, and why

1. "The parts", item 3.2, said part 3 builds the GHASH variants, measures
   each on both targets and keeps one. The maintainers' ruling for 3b
   named `aes_ct64` and `ghash_ctmul64`, so only those were built, and
   measured on both targets (above). `aes_ct`, `ghash_ctmul` and
   `ghash_ctmul32` are BearSSL's code for 32-bit CPUs (`ghash_ctmul32`
   for those whose 32-by-32-bit multiply to 64 bits is not constant
   time); neither target is one.
2. Hardware AES and carry-less multiply (AES-NI and PCLMULQDQ on x86_64,
   AESE, AESMC and PMULL on arm64) are not used: a follow-up. The ruling
   allowed them only if small, constant time and with both paths tested.
   They are constant time, but not small here:
   1. an `asm` body for each architecture: the key schedule, the rounds,
      a four-block CTR and GHASH's multiply and reduction;
   2. a CPU check at run time: CPUID on x86_64, which an x86_64 host
      need not pass (a VM may hide AES-NI), and the HWCAP bits on arm64
      Linux, which the runtime does not read today; arm64 macOS always
      has them;
   3. a switch that forces the bitsliced path, so that tests and ctgrind
      run both paths on hosts that have the instructions.
   The gain is large: OpenSSL, with those instructions, seals 16 KiB at
   about 4,000 MB/s on build host E and 5,700 on the Mac (Speed, item 3), 40 to
   55 times the bitsliced code. The follow-up is a part of its own, after
   the record layer, if a user needs more than the bitsliced speed.
3. ctgrind runs on x86_64 only (build host E), as for part 3a; arm64 Linux is
   not run.

### lsc

1. The namespace's member list (modules.lsc, `libraryMembers`) names
   the two functions, and carried.lsc pins the new src/crypto.lsc and
   src/jsgen-runtime-crypto.js, so lsc's node module of a program that
   seals with AES-128-GCM is the Rust lsc's, byte for byte. Checked on the Mac
   with lsc built from this branch (`lsc build compiler/lsc`): the
   node modules of tests/l8_crypto/vectors.lsc (504,221 bytes) and of the
   speed probe (503,790 bytes) are the Rust lsc's, byte for byte, and a call of
   `crypto.aes128GcmSeal` with one argument fails with the Rust lsc's first error
   line. The node parity tests (tests/compiler_lsc_n13.rs, gone from main) had no
   program that names `crypto`; that check was by hand.
2. Part 3a's gap held for AES too until lsc built the engines (part
   3a, "lsc", item 2).

## P-256 ECDSA (the `crypto` namespace)

Built Nov 5 2026 on branch lsc/tls-p256, on the TLS branch: ECDSA on
P-256 with SHA-256 (ES256), signing and verifying, so that a chat app can sign
its Web Push (VAPID, RFC 8292) JWTs without running `openssl`. The
decisions and their review are recorded in a design
decision.

### The API

    crypto.p256GeneratePrivateKey[random]() -> Bytes | CryptoError | IoError
    crypto.p256PublicKey(privateKey: Bytes) -> Bytes | CryptoError
    crypto.p256Sign(privateKey: Bytes, message: Bytes) -> Bytes | CryptoError
    crypto.p256SignDer(privateKey: Bytes, message: Bytes) -> Bytes | CryptoError
    crypto.p256Verify(publicKey: Bytes, message: Bytes, signature: Bytes) -> bool
    crypto.p256VerifyDer(publicKey: Bytes, message: Bytes, signature: Bytes) -> bool
    crypto.p256PrivateKeyFromJwk(jwk: str) -> Bytes | CryptoError
    crypto.p256PrivateKeyFromPkcs8(der: Bytes) -> Bytes | CryptoError
    crypto.p256PrivateKeyFromSec1(der: Bytes) -> Bytes | CryptoError
    crypto.p256PublicKeyFromJwk(jwk: str) -> Bytes | CryptoError
    crypto.p256PublicKeyFromSpki(der: Bytes) -> Bytes | CryptoError

A private key is its 32-byte scalar and a public key its 65-byte
uncompressed point. Signatures are RFC 6979's, so the same on both
targets, as r then s (64 bytes) or DER. docs/reference.md, "Crypto",
items 17 to 21, has the rules.

### How it is built

1. runtime/crypto-p256.lsc, the unit's fifth file, written for the unit
   from public designs: the field and the scalars in four 64-bit limbs in
   Montgomery form (CIOS); points in projective coordinates with Renes,
   Costello and Batina's complete formulas for a = -3 (eprint 2015/1060,
   algorithms 4 and 6); k·P with a fixed 4-bit window whose table read
   takes every entry under a mask; inverses as Fermat powers over the
   public exponent; and SHA-256, HMAC-SHA-256 and RFC 6979's HMAC-DRBG,
   so that d and k never leave the unit. RFC 6979 draws its first four
   candidates and keeps the first in range by masks; all four fail about
   once in 2^128, and then, or when r or s is 0, the call gives a
   `CryptoError`.
2. One entry, `lsc_crypto_p256`, with a packet of eight words: op 1 the
   public key, op 2 a signature, op 3 a private key loaded from 32 bytes
   or 43 base64url characters (a JWK's `d`) and range-checked, op 4 a
   point's check and a verify. The entry runs `p256Step`, then
   `wipeBelow`, as the other entries do. Every private key that the
   namespace gives passes op 3, whose result has the drop that zeroes it.
3. Carries: clang takes a carry out of a 128-bit sum with `cinc` or
   `cset` on arm64, which the unit-wide check refuses (53 in the first
   build's Montgomery product). So each carry and borrow comes from
   plain 64-bit operations on the operands' and the result's top bits
   (Warren, "Hacker's Delight", section 2-13), and a product's high half
   from a 128-bit product. A bit a test gives, or a value whose range
   would let clang see a comparison (a character, a nibble, a folded
   limb), passes through a volatile cell, `hidden`, before it meets
   another value; without it clang made `cmov`, `cset`, `csel` and
   `csetm` of the zero tests and the base64url classes.
4. src/crypto.lsc: the namespace's functions, which check every length,
   the 04, the coordinates against p, and r and s against n before an
   engine runs, and read DER (PKCS#8, SEC 1, SPKI and signatures, with
   lib/tls's strict rules) and JWK (a JSON reader of its own: 64 KiB,
   depth 16, a member given twice refused).
5. node: OpenSSL computes the SHA-256, the HMACs, k·G (`createECDH`) and
   each verify (`createPublicKey` and `verify` with `ieee-p1363`); s =
   k^-1 (e + r d) mod n runs in BigInt behind a random blind b in
   [1, n - 1], as (k·b)^-1 · (b·e + (b·r)·d). node makes no
   constant-time claim for that step, or for its JS base64url decode.
   `randomFillSync` fills the blind through a `DataView`, since it reads
   a typed array's `byteLength`, which the poisoned prelude breaks.

### Constant time and secrets

1. The unit-wide check finds no `cmov`, `csel` family or `cset` family
   in clang's -O2 code for x86_64 and arm64 Linux, with the new file.
2. `BRANCH_FREE` adds `montMul`, `modAdd`, `modSub`, `scalarValid`,
   `limbsCmov` and `ptCmov`: each keeps code of its own with no branch
   and no call. Negative controls add a branch to `montMul` and to
   `ptCmov`, and the check finds each. The IR of `montMul`, `modAdd`,
   `modSub`, `ptSelect` and `rfc6979` must call `hiddenMask64`.
3. ctgrind on build host E (tests/l8_crypto/ctgrind.rs), with the secrets
   undefined: the public key of d; signing a 7-byte and a 150-byte
   message; a key of n; loading 43 base64url characters and 32 bytes;
   and a verify that passes and one that fails.
4. The stack probe (tests/l8_crypto/stack.rs): the public-key and sign
   steps fit the 8 KiB wipe, and no word of d or of k, nor of either
   reversed into limbs, is left after their entries.

### Tests

1. tests/l8_crypto.rs, on native and node, plain and under the poisoned
   prelude: RFC 6979's appendix A.2.5; Wycheproof's
   ecdsa_secp256r1_sha256 in DER (484 tests) and in P1363 (262, vendored
   at 12fd3aaf), with each group's SPKI and JWK; p256-openssl.txt, 99
   keys and messages that OpenSSL 4.0.3 signed with RFC 6979's nonce,
   two of them messages whose SHA-256 is n or more, 12 keys at P-256's
   edges and 64 seeded random ones; RFC 7515's JWK and
   JWS; one key in every form tools write, and a WebCrypto key; and
   every refusal with its error. tests/l8_crypto/README.md records the
   files and their sha256.
2. In the unit (src/runtime_units.rs), on the host and on arm64 under
   qemu: RFC 6979's public key, signature and verify, a changed r, and a
   key of n.

### Deviations from the plan, and why

1. When r or s is 0, RFC 6979 draws the next k; the unit gives an error.
   Neither happens in practice (about 2^-256).
2. The importers do not read PEM: `Bytes.fromBase64(body, lenient:
   true)` gives the DER. A stdlib PEM reader is a follow-up.
3. ctgrind runs on x86_64 only (build host E), as for parts 3a and 3b.
4. lib/tls/ecdsa.lsc keeps its own P-256 verify (decision P7).

### lsc

1. The member list (modules.lsc), the engines' types (typer.lsc,
   `engineP256` and `engineP256Verify`), the node names (js.lsc and
   js_gen.lsc), and carried.lsc's pins of src/crypto.lsc and the node
   runtime's crypto files are the Rust lsc's, so lsc's node module of a program
   that signs is the Rust lsc's: checked on build host C with lsc built from this
   branch, the node module of tests/l8_crypto/vectors.lsc (594,445 bytes)
   is the Rust lsc's, byte for byte.
2. Part 3a's gap held until lsc built the engines (part 3a, "lsc",
   item 2).

## RS256 RSA signatures (the `crypto` namespace)

Built Nov 15 2026 on branch lsc-rsa/rs256: RSASSA-PKCS1-v1_5
with SHA-256 (RFC 8017; JOSE's RS256, RFC 7518 section 3.3), signing and
verifying, so that an agent harness can sign a Google service account's JWT
without a hand-written signer.

### The API

    crypto.rsaPrivateKeyFromPem(pem: str) -> Bytes | CryptoError
    crypto.rsaPrivateKeyFromPkcs8(der: Bytes) -> Bytes | CryptoError
    crypto.rsaPrivateKeyFromPkcs1(der: Bytes) -> Bytes | CryptoError
    crypto.rsaPublicKeyFromPem(pem: str) -> Bytes | CryptoError
    crypto.rsaPublicKeyFromSpki(der: Bytes) -> Bytes | CryptoError
    crypto.rsaPublicKeyFromPkcs1(der: Bytes) -> Bytes | CryptoError
    crypto.rsaPublicKey(privateKey: Bytes) -> Bytes | CryptoError
    crypto.rs256Sign(privateKey: Bytes, message: Bytes) -> Bytes | CryptoError
    crypto.rs256Verify(publicKey: Bytes, message: Bytes, signature: Bytes) -> bool

A private key is its PKCS #1 RSAPrivateKey DER and a public key its
RSAPublicKey DER, so keys stay `Bytes`, as P-256's do, and the namespace
gains no type. Two primes and a modulus of 2048, 3072 or 4096 bits
only. docs/reference.md, "Crypto", items 25 and 26, has the rules.

### How it is built

1. runtime/crypto-rsa.lsc, the unit's sixth file, written for the unit:
   numbers in 64-bit limbs (32, 48 or 64 for n, half that for a prime)
   in Montgomery form, with the CIOS product of P-256's file generalized
   to n limbs and its carry formulas (`mac`, `addCarry`, `subBorrow`).
   lib/bigint's Montgomery code is not used: it branches on each
   exponent bit and on a magnitude compare, which its own comment says
   is for public values.
2. A signature runs by the CRT. Each half raises m r^e mod p to dp (r a
   blinding value), which gives m^dp r, and takes r off with r^(p - 2);
   each secret power takes a fixed 4-bit window over the exponent's whole
   length, its table of 16 entries read every time under masks
   (`rsaSelect`). R^2 mod p comes from 128n masked doublings, so no
   division runs on a secret. Then h = qInv (s_p - s_q) mod p and
   s = s_q + q h; n = p q is checked, and s^e mod n must equal the
   encoded message before the signature leaves the unit (the fault
   check). A failure gives verdict 0, an output of zeros, and a
   `CryptoError`.
3. Blinding needs a value no attacker can predict. The namespace holds
   no `random` capability, as `p256Sign` takes none, so r comes from RFC
   6979's HMAC-DRBG seeded with the SHA-256 of the key's secret parts
   and the message's digest: unknown without the key, and different
   for each message. One key and message give the same r each time;
   PKCS #1 v1.5 signatures are deterministic anyway.
4. One entry, `lsc_crypto_rsa`, with a packet of ten words. Op 1 signs
   with a private key's PKCS #1 DER and a 72-byte public layout of where
   n, e, d, p, q, dp, dq and qInv are in it; the unit reads n, e, p, q,
   dp, dq and qInv into limbs and checks only the stored d's encoding;
   op 2 checks a signature with a packed public key (n, and e in 8
   bytes); op 3 decodes a PEM's base64, the runs between its line
   breaks, with no branch and no index from a character; op 4 copies an
   RSAPrivateKey out of a PKCS #8. Ops 1, 3 and 4 give secrets' buffers,
   so a loaded key, and a PEM's decoded DER, are zeroed when their last
   reference goes, and no copy of a key's numbers is made outside the
   unit. A 4096-bit key's numbers fill about 16 KiB, past the 8 KiB that
   `wipeBelow` zeroes, so they live in a workspace past the output in
   the buffer the lowering makes, which the step zeroes before it
   returns; only a product's working limbs and the
   like are in frames, 1,048 bytes in `rsaMontMul` at the most and 520
   in `rsaCongruent`. The output is ten times the key's length and 16,400
   bytes more, so a signature's 32 k + 8 bytes, at most 16,392, fit
   whatever the length of the key's DER.
5. Before it signs, the unit checks the key's parts in constant time:
   n = p q, e dp = 1 mod p - 1 and e dq = 1 mod q - 1 (each e x - 1
   reduced modulo m - 1 a bit at a time, `rsaCongruent`) and q qInv = 1
   mod p. A key that fails gives verdict 0, so native and node refuse the
   same keys. The unit also checks that each secret INTEGER is DER's
   positive, minimal one (`rsaFieldWellFormed`). The end-to-end vectors
   do not isolate the n = p q and q qInv = 1 mod p checks from the final
   check with e; a fault put in the signature isolates that one
   (tests/compiler_lsc_secrets.rs). Each CRT field must fit in half the
   modulus's byte length.
6. compiler/lsc/carried/crypto.lsc reads the DER (PKCS #8, PKCS #1 and
   SPKI, with lengths of up to two bytes) and PEM, checks n and e, and
   writes the layouts. It reads no byte of a secret INTEGER, whose
   encoding the unit checks, and looks at a PEM
   body's characters only for white space, a colon and `=`, none of which
   a base64 character is. A PEM's label is echoed in an error only when its
   BEGIN line is whole. A private key's loader signs once, and so does
   `rsaPublicKey`, so a key whose parts disagree is refused there. The caller's own PEM text or DER, and
   the copy of a PEM's text that `pem.bytes()` makes, are not zeroed, as
   P-256's JWK text is not.
7. node: OpenSSL signs (`sign`, now one of the eleven `node:crypto`
   functions the runtime takes) and verifies, through a JWK of the key's
   numbers, after the same checks of the key's parts, in BigInt with no
   constant-time claim. The stored d is not used for signing: native
   checks only its encoding, while node reads it during layout
   validation and recomputes the signing exponent from e, p and q. Its
   BigInts and strings cannot be zeroed.

### Constant time and secrets

1. tests/compiler_lsc_secrets.rs's ctgrind run marks d, p, q, dp, dq
   and qInv undefined for op 1, a PEM's base64 for op 3 and the copied
   key for op 4, on RFC 7515 A.2's key, and its control puts a branch in
   `rsaSelect`, which only RSA runs.
2. Its stack probe checks that each op's step fits the 8 KiB wipe, that
   each signature's output holds its 32 k + 8 bytes (short 2048- and
   4096-bit DERs included), that after each entry the output holds
   nothing past its result (a refused signature or decoding only zeros,
   a signature's workspace zeroed), and that no word of p, q, dp, dq or
   qInv, nor of each reversed into
   limbs, is left on the stack or in a register after the entry.

### Tests

tests/l8_crypto.rs, on native and node, plain and under the poisoned
prelude: RFC 7515 appendix A.2's key in every form and its signature;
rsa-openssl.txt's keys of 2048, 3072 and 4096 bits, one with e = 3 and
one with q > p, with OpenSSL's signatures; a signature plus n; and the
loaders' refusals, each with its error: sizes, key types, DER lengths,
n and e, the secret INTEGERs, trailing bytes, PKCS #8's and SPKI's
forms, PEM's labels, END line and base64, and keys whose parts disagree
(n, dp, dq, qInv, a dp or dq right for only part of the group, and
each secret INTEGER in an encoding that is not DER's). No timing test
has measured the code yet, as for the rest of the unit.

The protections each have a test that fails without them:
tests/compiler_lsc_secrets.rs's `an_rsa_signature_with_a_fault_is_refused`
flips a bit of each signature before the check with e, and the key is
refused; tests/l8_crypto.rs's
`a_node_rsa_signature_that_does_not_check_out_is_refused` does the same to
OpenSSL's on node; `a_released_secret_is_nowhere_in_memory` loads an RSA
key from its PEM, held and released, and finds its p once; and the
stack probe's zeros records (above) see the workspace and refused
outputs cleared.

## The record layer and the handshake (part 4)

Built on Nov 4 2026, on branch lsc/tls-handshake after part 3b
(lsc/tls-aes). It holds "The parts", items 3.4 to 3.7 and 4, and "The
API", items 1 to 6, in a package of its own, `lsc/tls_client` (see
"Deviations", item 5). Parts 5 and 6 plug in through two hooks, which
failed closed until the integration wired them to `tls.serverKey` and
`tls.verifyCertificateVerify` ("Integration", decision 2).

### Files

lib/tls_client/package.lsc names the package `lsc/tls_client`, declares
`random` (for `connect`'s keys, "Random bytes") and depends on
`lsc/tls`, whose X25519 and key schedule (parts 1 and 2) it calls as
`tls.x25519`, `tls.handshakeSecrets` and so on; handshake.lsc's
`import tls` serves every file. lib/tls is part 3b's, unchanged, with no
capability.

1. lib/tls_client/record.lsc: the record layer (RFC 8446, sections 5.1
   to 5.5). `Protection` is one direction's suite, traffic secret, key,
   IV, sequence number and record limit. `recordAt` reads one record's
   header and fragment; `sealRecord` and `openRecord` seal and open with
   the builtin `crypto` (part 3), with the nonce of section 5.3 and the
   header as the additional data.
2. lib/tls_client/hello.lsc: the ClientHello, and the checks of the
   ServerHello and of a HelloRetryRequest.
3. lib/tls_client/handshake.lsc: the handshake as a state machine with
   no I/O ("The API", item 6). `startHandshake(offer, host, cfg)`
   leaves the ClientHello's record in `output`; `feed(mut hs, bytes)`
   takes the server's bytes as they come and leaves in `output` what to
   send back: the client's flight, or its alert. `handshakeDone(hs)`
   says when the application keys are set.
4. lib/tls_client/session.lsc: the connection after the handshake, with
   no I/O either: `Receiving` takes the server's records (`advance`),
   and `Sending` seals the client's (`sealData`, `sealKeyUpdate`,
   `sealAlert`).
5. lib/tls_client/stream.lsc: `connect`, `connectWith` (the internal
   entry, which takes the client's random, session ID, key and
   ClientHello) and `TlsStream`, with one state channel per direction
   ("The API", item 5).
6. lib/tls_client/config.lsc: `Roots`, `Config` and `config`.
7. lib/tls_client/wire.lsc: a bounded reader of the wire's integers and
   vectors, and the parser of an extension block.
   lib/tls_client/alerts.lsc: the alerts this part sends, and their
   names.
8. The hooks: lib/tls_client/servercert.lsc (`serverPublicKey`) and
   lib/tls_client/signature.lsc (`verify`). lib/tls_client/tlserror.lsc,
   lib/tls_client/names.lsc and lib/tls_client/signature.lsc are part
   5's files (lsc/tls-x509, a1737c01), copied byte for byte, so that the
   merge with part 5 has nothing to resolve in them but their place
   (Merge notes, items 1 and 2). The copies of tlserror.lsc and names.lsc
   are gone ("Integration", decision
   13).

### What the client sends and checks

1. The ClientHello: legacy_version 0x0303, 32 random bytes, a 32-byte
   session ID (compatibility mode), the suites 0x1301 and 0x1303, the
   null compression method, and these extensions, in this order:
   server_name, supported_groups (X25519, then secp256r1 when the offer
   holds a P-256 key, as `connect`'s always does), signature_algorithms
   (0x0403, 0x0503, 0x0804, 0x0807), signature_algorithms_cert (the same, then
   0x0401, 0x0501, 0x0601), ALPN when the caller offers any,
   supported_versions (TLS 1.3) and key_share (an X25519 share, then a
   65-byte uncompressed secp256r1 share). Its record says
   0x0301, as RFC 8448's does. The maintainers' ruling 1 sets the offers.
2. The host must be a DNS name: `normalizeHost` (part 5's names.lsc)
   takes off one trailing dot and lowers the case, and an IP address, a
   name that is not ASCII, or an ALPN name that is not 1 to 255 bytes is
   internal_error (80) with nothing sent.
3. The ServerHello:
   1. the HelloRetryRequest random first: a HelloRetryRequest is refused
      with a named error, illegal_parameter (47) when it asks for a
      group (it names the group, or says the ClientHello already holds
      an X25519 or a secp256r1 share), handshake_failure (40) otherwise, and
      unsupported_extension (110) for an extension not offered;
   2. no supported_versions: protocol_version (70), or illegal_parameter
      when the random ends with a downgrade sentinel (RFC 8446, section
      4.1.3);
   3. supported_versions other than 0x0304, a legacy_version other than
      0x0303 beside it (RFC 8446, section 4.1.3, as Go refuses it), a
      session ID echo that is not the ClientHello's, a suite not offered,
      a compression method other than 0, an extension other than
      key_share, supported_versions and pre_shared_key, an extension
      twice, a key share on a group not offered, an X25519 share not 32
      bytes or of small order, or a secp256r1 share not 65 bytes or not
      a point of the curve: illegal_parameter;
   4. an extension the ClientHello did not offer: unsupported_extension;
      no key_share: missing_extension (109).
4. EncryptedExtensions takes only the extensions RFC 8446 section 4.2
   allows there; one not offered is unsupported_extension, and one the
   section puts elsewhere is illegal_parameter. server_name must be
   empty and supported_groups well formed (decode_error, 50). The ALPN
   answer must be one protocol the client offered (RFC 7301, section
   3.1). The error for another quotes the server's name with each byte
   outside 0x20 to 0x7e, and each `"` and `\`, written as `\xNN`, so a
   line break or a terminal escape never reaches the client's message or
   log. record_size_limit, which RFC 8448's ClientHello offers, is
   taken and ignored.
5. A CertificateRequest is answered with an empty Certificate (RFC
   8446, section 4.4.2.4). Its context must be empty, and it must carry
   signature_algorithms.
6. The Certificate: an empty context, at least one certificate, none
   empty, and entry extensions only status_request or
   signed_certificate_timestamp, and only when offered (lsc/tls offers
   neither, so any is unsupported_extension). The chain goes to the
   hook `serverPublicKey(chain, host, roots, now_ms)`, whose `TlsError`
   is the alert sent.
7. The CertificateVerify: a scheme the ClientHello offered
   (illegal_parameter otherwise), then the hook `verify(spki, scheme,
   content, signature)` over the content of RFC 8446 section 4.4.3. Any
   failure of `verify` is decrypt_error (51), as section 4.4.3 asks and
   part 6b's signature.lsc expects.
8. The Finished: 32 bytes, compared with `equalSecret` (the builtin
   constant-time compare). A wrong one is decrypt_error.
9. Then the client sends a change_cipher_spec record when its session
   ID is not empty (RFC 8446, appendix D.4), an empty Certificate when
   asked, and its Finished, under its handshake key.
10. Any message out of its place is unexpected_message (10), named as
    "the server sent a Certificate where its EncryptedExtensions comes".
11. The ServerHello and the Finished must each end their record, since
    the keys change after them; the check comes before either is taken,
    so no key changes and no client Finished goes out.

### Records

1. A record's type must be 20 to 23 (unexpected_message), its length at
   most 2^14 in plaintext and 2^14 + 256 sealed (record_overflow, 22,
   from the header alone), and its opened plaintext at most 2^14 + 1
   bytes with the content type (record_overflow).
2. A record that does not open is bad_record_mac (20); one of padding
   only, or of an inner content type other than 21, 22 or 23, is
   unexpected_message.
3. A change_cipher_spec record of the one byte 0x01 is dropped from the
   ClientHello to the server's Finished, at most 32 of them in the whole
   handshake (BoringSSL's kMaxEmptyRecords; the count never starts
   again); any other, a protected one, or one after the handshake is
   unexpected_message.
4. A handshake message may span records, and a record may hold several.
   No record of another type may come between the pieces of a message,
   a change_cipher_spec included, as Go's crypto/tls holds
   (unexpected_message).
5. Before the ServerHello, application data is unexpected_message, and
   after it every record but change_cipher_spec must be protected.
6. An empty handshake record is unexpected_message. An empty
   application_data record is taken, and item 10 counts it.
7. The client answers no alert of the server's. close_notify ends the
   data, and nothing after it is read; user_canceled is let pass after
   the handshake, and item 10 counts it; any other alert ends the
   connection, as a `TlsError` from `connect` or an `IoError` from a
   read.
8. A key protects at most 2^24 records ("The parts", item 3.7). The
   client sends a KeyUpdate as the last record under its key, and its
   next records go under the next key. When the server's count comes to
   2^24, the client asks for a KeyUpdate (update_requested); past 2^24 +
   2^22 records under the same key, below RFC 8446's 2^24.5 for
   AES-GCM, it is unexpected_message. The tests set the limit to 4
   through the internal entry.
9. After the handshake, a NewSessionTicket is checked, then dropped (no
   resumption): ticket_lifetime and ticket_age_add, ticket_nonce<0..255>,
   ticket<1..2^16-1> and extensions<0..2^16-2> (RFC 8446, section
   4.6.1), so 13 bytes at least. One that does not parse is decode_error
   (50); its extensions follow section 4.2 (one of each type, else
   illegal_parameter), early_data must hold 4 bytes, and the others are
   ignored, as Go's crypto/tls ignores them. A KeyUpdate changes the
   server's key at once, must end its record, and takes one byte of 0 or
   1; one that asks for an update makes the client send its own
   KeyUpdate before anything else under its key. Any other handshake
   message is unexpected_message: the client offers no post-handshake
   authentication.
10. After the handshake, what carries no application data is bounded.
    An empty application_data record, a user_canceled alert, a
    NewSessionTicket, a KeyUpdate, and a handshake record that ends no
    message each count one; the 33rd in a row is unexpected_message, and
    only application data starts the count again. Every other record
    counts at least one, or ends the data (close_notify) or the
    connection (any other alert, any failed check), so at most 32
    records come between two that carry application data.
    Go's crypto/tls has the same kind of bound (maxUselessRecords, 16,
    post-handshake messages included); BoringSSL bounds empty records
    and KeyUpdates at 32 each, and warning alerts at 4.

### Bounds (the maintainers' ruling 4)

1. A Certificate message's body is at most 262,144 bytes, as Go's
   crypto/tls bounds it, and any other message's at most 65,536; a longer
   length is illegal_parameter (47) from its header alone.
2. Each message of the server's flight comes once, so the flight is
   bounded, and each handshake record carries at least one byte of it.
3. Records that carry nothing are bounded: at most 32 change_cipher_spec
   records in the handshake, and after it at most 32 records and
   messages in a row with no application data (Records, items 3 and 10).
   Since the audits of Nov 5, the handshake's records are bounded too:
   1,114,112 bytes from the server in all ("Integration", decision 18).
   Every reader of the wire is a `Cursor`, or an offset checked against
   its data's length, whose position never passes the data's end. So
   any input ends in a value or a `TlsError`.
4. The work grows linearly with the input. The connection's buffers (the
   bytes not yet a record, the handshake bytes not yet a message, the
   data not yet given) are read from offsets: what is left moves to the
   front once per read of the Stream and once per record, never once per
   message or per call of `read`. A field is cleared before its buffer is
   appended to, so the append does not copy it (docs/l1-json.md, item
   7). Measured on the Mac under load, Nov 4, on node: 20,000 one-byte
   data records read a byte at a time took 10.2 s with part 4's first
   version, which cut the bytes not yet a record after every record, and
   take 0.3 s now (40,000: 0.5 s). A 64,000-byte handshake message in
   one-byte records takes about 2 s natively and on node, twice the time
   of 32,000; that is the cost of opening 64,000 records.

### TlsStream

1. Each direction's state sits in a `Channel(capacity: 1)`: a method
   takes it out and puts it back, so copies of a `TlsStream` share it and
   no nonce is used twice. A write never takes the read state. A read
   that must send (an alert, or the KeyUpdate the server asked for)
   takes the write state too, so it waits for a write in progress in
   another task (item 4).
2. `read` gives `null` after close_notify. An end of the `Stream` with no
   close_notify is `IoError(kind: "closed")`. A record that fails a
   check is `IoError(kind: "invalidData")`, whose message is "lsc/tls: "
   then the alert's name and the reason; the client sends that alert,
   closes the `Stream`, and every later read and write gives the same
   error. A read past its deadline gives `IoError(kind: "timedOut")`
   and leaves the connection usable.
3. `close` sends close_notify when no write is in progress, closes both
   channels and the `Stream`, and waits for neither direction: it uses
   `tryReceive`.
4. The deadlines are per read of the `Stream`. `cfg.withTimeout(ms)`
   bounds each read of the handshake, not the whole handshake: a server
   that sends a byte just inside each deadline stretches `connect` over
   its whole flight, which Bounds items 1 and 2 bound at about 600 KB of
   messages, more with the records around them.
   `read`'s `timeout_ms` bounds each read of the `Stream`, and one call
   may read it more than once (Records, item 10 bounds the records
   between two of data); it bounds neither the wait for another task's
   read of the same `TlsStream` nor the wait to send what the read must
   send (an alert, or the KeyUpdate the server asked for). That send
   takes the write state, so it waits for a write in progress in
   another task, and that write can wait without end on a server that
   reads nothing. In review round 3's case R10 (the reviewer's figures),
   a 300 KB write in one task stalled on such a server, the server asked
   for a KeyUpdate, and `t.read(100, 500)` in another task returned only
   when the server closed the connection, after 4.2 s, natively and on
   node. lsc/tls_client held no `clock` then, so it could not bound a
   whole call (it reads the clock only as a handshake starts since
   decision 14 of "Integration"); see "Risks and open questions", items
   14 and 16.
5. `alpn` is the one field a caller reads. `stream`, `reading` and
   `writing` are internal and not stable: a package that holds a
   `TlsStream` can reach them, since the language has no private fields,
   but a write to `stream` goes past the record layer, and the states in
   `reading` and `writing` hold the traffic keys. See "Risks and open
   questions", item 15.

### Tests

tests/l8_tls_handshake.rs builds the internal entry as part 5's test
does: lib/tls_client's files as one program, `pub` dropped, with
lib/tls_client/harness/handshake/servercert.lsc and signature.lsc in
place of the hooks (the maintainers' ruling 3), and that directory's
cases; the program depends on lib/tls as the package does. It runs
natively, then on node, plain and under the poisoned prelude, and each
output must be native's, byte for byte. Each of its cases prints a
line; a case that does not get its alert and its alert record ends the
program.

1. RFC 8448 section 3, byte for byte: the ClientHello's record (the
   trace's ClientHello put in through the internal entry), the handshake
   keys, the client's Finished record, the application keys, the
   NewSessionTicket dropped, the client's data and close_notify records,
   and the server's data and close_notify read. The same flight in
   records of 1, 7, 64 and 200 bytes, padded to 2^14 + 1 bytes of
   plaintext, after a change_cipher_spec, and fed one byte at a time;
   the ServerHello in two records.
2. L8's negatives that need no real server ("Tests", item 3.3): a
   flipped server Finished (decrypt_error, 51), a flipped ciphertext or
   tag byte (bad_record_mac, 20), messages out of order
   (unexpected_message, 10), and records and messages over their limits
   (record_overflow, 22, and illegal_parameter, 47). With them, every
   check of the lists above, each with the alert record the client
   sends, plaintext before the ServerHello and sealed under its
   handshake key after.
3. A test server (server.lsc) makes the flights the trace does not
   have: ChaCha20-Poly1305, ALPN, compatibility mode's
   change_cipher_spec both ways, a CertificateRequest, and each offered
   CertificateVerify scheme, with test signatures that the stub
   `verify` takes.
4. The connection: KeyUpdate both ways and its checks, the limit of
   records per key at 4, empty records, alerts, close_notify, and a
   40,000-byte write in three records. Records, item 10's bound: 32
   user_canceled alerts, 32 NewSessionTickets in one record, a ticket in
   32 records, and 16 KeyUpdates, 15 tickets and a user_canceled
   together are taken, and one more of each is unexpected_message; data
   starts the count again. The NewSessionTicket's checks: empty (also
   4,096 of them in one record), an empty ticket, cut short, a byte
   after its end, an extension past its block, early_data of 3 bytes or
   twice, and an extension RFC 8446 does not name, which is ignored.
5. `connectWith` and `TlsStream` over a Unix socket, with a task as the
   server: RFC 8448's connection byte for byte from the ClientHello to
   both close_notify records, a server that ends the connection after
   the data and inside a record (`IoError(kind: "closed")`), a flipped
   record (`invalidData` and the client's bad_record_mac record), a read
   past its deadline, a KeyUpdate the server asks for, a wrong Finished
   and a handshake cut short.

A second test builds a program that imports lsc/tls_client as a
package, granting it `random`, and calls `connect` with the package's
own hooks and random values, natively and on node: a TLS 1.2 server gets
protocol_version (70) back, and an IP address host is refused with
nothing sent.

tests/l8_tls.rs's `lsc_tls_still_needs_no_grant` holds the maintainers'
ruling 5 for lsc/tls: lib/tls/package.lsc declares no capability, and a
program that depends on it with no grant locks (its lock records
`caps -`), builds and runs `tls.x25519` and `tls.nextTrafficSecret`,
natively and on node. Against b31e0123's lib/tls, its lock fails as the
reviewer's program did.

By hand, on Nov 4 (not in CI, which has no network): a scratch copy of
lib/tls, as part 4 then was, with hooks that trust every chain and
signature fetched `/` from example.com, www.google.com,
www.cloudflare.com (ALPN h2), github.com, our forge and
www.rust-lang.org, natively and on node, the same bytes each way but for
the pages' own changes. www.google.com and
www.cloudflare.com ended the TCP connection without close_notify, which
Python's ssl module with `suppress_ragged_eofs=False` reports for
www.google.com too. With the real hooks, `import lsc/tls` against
example.com ended at the chain check, as the start of this section
says. Review round 3 moved the code and did not repeat these runs.

### Deviations from the plan, and why

1. The record limit. "The parts", item 3.7, said the client stops at
   2^24 records with a `TlsError`, and a KeyUpdate in its place is a
   later step. The task allowed either; the KeyUpdate is built, since a
   long connection would otherwise fail, and the server's side asks for
   one (Records, item 8).
2. A CertificateRequest is not in "The parts", item 4.3. A server may
   send one in the handshake, and some do; the client answers with an
   empty Certificate and lets the server decide.
3. `Roots` was a list of DER certificates until part 7 added
   `parseRoots`; since the integration it is `tls.Roots`.
4. The set of offered extensions is read from the ClientHello sent, not
   from a fixed list, so that RFC 8448's ClientHello, which offers more
   (record_size_limit, psk_key_exchange_modes and others), checks the
   trace's EncryptedExtensions as the trace's client would.
5. The client is a package of its own, `lsc/tls_client`, where "The
   API" put it in `lsc/tls` with `capabilities: [random]`. Parts 1 and 2
   shipped `lsc/tls` in the 2026-11 release with no capability
   (docs/upgrading/2026-11.md, item 12), and a package must declare
   every capability any of its functions uses (docs/p1-manifests.md,
   "Declared capabilities"), so `connect[random]` in `lsc/tls` made every
   program that depends on it without `grant: [random]` fail to build,
   and its lock too (review round 3). The maintainers' ruling 5 allows no
   such break, so the reviewer's option (a) is built: `lsc/tls` keeps
   parts 1 and 2 as they were, and `lsc/tls_client` holds part 4,
   declares `random`, and depends on `lsc/tls`. The split is the one
   `lsc/tls_roots` already makes ("Takeaways", item 2). Part 4's first
   commits granted `random` in lib/tls/tests and linked
   lib/tls/keyschedule.lsc alone in tests/l8_tls.rs's constant-time
   check; both are back as part 3b had them. Error texts still say
   "lsc/tls", the library's name in this doc, so that part 5's files
   stay byte for byte. Option (b), an exception to ruling 5 recorded by
   the maintainers, would fold the client back into `lsc/tls` and add an
   upgrading note; that is the maintainers' to choose.
6. Records, item 10 also counts a handshake record that ends no message,
   which Go does not. Without it, a server could send 32 tickets of
   65,540 bytes a byte per record: about 2 million records between two of
   data. A real server sends a ticket in one record, or two.
7. During the handshake the change_cipher_spec count never starts again
   (Records, item 3), where part 4's first version started it again at
   each handshake record: one bound for the whole handshake is simpler,
   and RFC 8446's compatibility mode sends one.

### Merge notes

1. Parts 5 and 6 put their files in lib/tls; they go to lib/tls_client
   at the merge, beside the hooks that call them, so that lib/tls stays
   as the 2026-11 release shipped it (Deviations, item 5) and their
   functions stay private. Each of their tests that builds lib/tls's
   files as one program builds lib/tls_client's instead, with lib/tls as
   its dependency `tls`, as tests/l8_tls_handshake.rs does, and finds
   `capabilities: [random]` in the manifest it rewrites.
2. Part 5 (lsc/tls-x509): chain.lsc, der.lsc and x509.lsc move to
   lib/tls_client. Its names.lsc, signature.lsc and tlserror.lsc are
   already there, byte for byte, so its lib/tls copies go. Its chain.lsc
   and this part's alerts.lsc both define `alertDecodeError`; keep one.
   (Decision 13 of "Integration" records where the files are now.)
   tests/l8_tls_x509.rs rewrites `capabilities: []` in lib/tls's
   manifest; it reads lib/tls_client's, `capabilities: [random]`, after
   the merge. servercert.lsc's body becomes part 5's
   `verifyServerChain(chain, host, trusted, now_ms)!.spki`, with
   `trusted` the roots' DER parsed by part 5's `parseCertificate`, as the
   file's comment shows.
3. Parts 6a and 6b (lsc/tls-bigint, lsc/tls-ecdsa): rsa.lsc, ecdsa.lsc
   and their signature.lsc move to lib/tls_client, and their
   signature.lsc replaces this one. Their error.lsc defines `TlsError`
   and the certificate alerts that part 5's tlserror.lsc defines; keep
   tlserror.lsc. The `bigint` dependency that their manifest adds goes
   in lib/tls_client/package.lsc, and lib/tls's manifest keeps only
   `sha256`. rsa.lsc's `import bigint` is then the package's one import
   of it, as handshake.lsc's `import tls` is.
4. Once all are in, tests/l8_tls_handshake.rs still swaps both hooks,
   and the RFC 8448 trace's CertificateVerify, from a 1,024-bit RSA key,
   stays the stub's.
5. The CertificateVerify hook gets only `(spki, scheme, content,
   signature)`, and the handshake checks only that the scheme was
   offered. So part 6b's `verify` must bind the scheme to the key and
   refuse a mismatch, which the handshake turns into decrypt_error:
   rsa_pss_rsae_sha256 needs an rsaEncryption key, ecdsa_secp256r1_sha256
   a P-256 key, ecdsa_secp384r1_sha384 a P-384 key, and ed25519 an
   Ed25519 key. At the merge, add a case with the real `verify` (not the
   stub, which takes any key) whose CertificateVerify names a scheme that
   does not match the leaf's key, one for each scheme.

### Review, round 2

The reviewers' findings on 774ca55d, and what changed:

1. Major: user_canceled alerts and NewSessionTickets had no bound after
   the handshake, so a server could hold a `read` without end, and a
   NewSessionTicket was not parsed. Now every record and message with no
   application data counts against one bound of 32 (Records, item 10),
   a NewSessionTicket is checked (item 9), and the handshake bytes of a
   record are read from an offset (Bounds, item 4). The same fix found
   the bytes not yet a record cut once per record, quadratic on node,
   now read from an offset too.
2. A ServerHello's legacy_version is checked ("What the client sends
   and checks", item 3.3).
3. The deadlines and `TlsStream`'s internal fields are documented
   ("TlsStream", items 4 and 5; reference.md, "TLS", items 13 to 17), with
   "Risks and open questions", items 14 and 15 for part 9.
4. The change_cipher_spec bound now holds for the whole handshake, as
   the text said, and `feed`'s comment says what it does after a
   failure.
5. Merge note 4 (now 5): part 6b's `verify` must bind the scheme to the
   key.

### Review, round 3

The reviewers' findings on b31e0123, and what changed:

1. Major: `capabilities: [random]` in lib/tls/package.lsc broke the
   maintainers' ruling 5. A program that depends on lsc/tls by path with
   no grant, as parts 1 and 2 allowed, stopped building with "the
   dependency `tls` declares `random`, which its grant does not allow".
   The reviewer's option (a) is built: lib/tls is part 3b's again, and
   the client is the package `lsc/tls_client` (Deviations, item 5), with
   a test that pins it ("Tests"). Option (b), an exception to the ruling,
   is the maintainers' to choose instead.
2. The ALPN name the server chose went into the error raw, so a server
   could put a line break or a terminal escape in the client's error
   and its logs. Each byte outside 0x20 to 0x7e is now escaped ("What
   the client sends and checks", item 4), and a case pins the text.
3. Two comments said that a read and a write never wait on each other;
   a read that must send waits for a write in progress in another task.
   stream.lsc and "TlsStream", items 1 and 4 now say so, and "Risks and
   open questions", item 16 takes the reviewer's way to make reads never
   wait on writes to part 9. "Random bytes" and open question 10 now say
   that `connect` calls the builtin `random.bytes`.

### Documentation

1. docs/reference.md has rows for `lsc/tls` and `lsc/tls_client` in
   "Libraries" and the topic "TLS" (`lsc doc tls`) for the client, whose
   example tests/reference_doc.rs checks.
2. src/doc.rs and compiler/lsc/doc_topics.lsc map lsc/tls_client's
   types to that topic, so an unknown method of a `TlsStream` ends with
   `lsc doc tls` (tests/lsc_doc.rs).
3. src/check/menus.rs lists the methods of the builtin types only; a
   package's types have no entry there.
4. docs/script-mode.md lists `tls_client` among the packages lsc
   carries (tests/script_mode.rs).

### lsc

1. compiler/lsc/carried.lsc pins the lib/tls_client files, and
   compiler/lsc/doc_topics.lsc names the `tls` topic as src/doc.rs does.
2. lsc parses and checks each new file alone as the Rust lsc does (the N6 and
   N7 checks, run by hand on the Mac with lsc built from this branch):
   no file joins tests/compiler_lsc_n7/unmatched.
3. The gap: lsc stands aside at any program that links
   lsc/tls_client, at `ch.tryReceive` and at a timed `s.read`
   (stream.lsc), which are S1-12's bounded waits that lsc does not hold
   yet; the harness program stands aside at its timed `accept` too. So neither test
   program has an lsc build to compare. A later change on main has given
   lsc those waits ("Integration", deviation 5); the programs' lsc
   builds are not rechecked yet. Part 3a's gap held as well until lsc
   built the `crypto` engines (part 3a, "lsc", item 2).

## Random bytes

Status, Nov 5 2026 (part 4, review round 3): the builtin
`random.bytes(n)` of item 5 came with the wave-3 crypto, in the base of
part 3a (docs/reference.md, "Random numbers and secrets": getrandom(2)
on Linux, getentropy(2) on arm64 macOS, arc4random(3) on x86_64 macOS,
`randomFillSync` on node). So `connect` (lib/tls_client/stream.lsc)
calls `random.bytes(32)` three times, for the client random, the
session ID and the X25519 key, and once more for each P-256 key
`drawP256Key` draws, and the helper of item 4 is not built.
The items below are the plan of Oct 13, when `random.int` was the only
source.

1. Then the only source was `random.int(lo, hi)`.
   1. Each call draws two 32-bit words, and draws again below a threshold
      (runtime/capabilities.lsc:368-380).
   2. Linux: one `getrandom` system call per 4-byte word
      (src/runtime.rs:471-502; runtime/linux.lsc:249-252).
   3. macOS: `arc4random` (src/runtime.rs:502). The no-C runtime uses
      `getentropy`, at most 256 bytes a call (runtime/darwin.lsc:788-794).
   4. node: `crypto.randomFillSync` into a 4096-byte pool
      (src/jsgen-runtime-caps.js:343-378).
   5. Freestanding: xorshift32, which is not a CSPRNG
      (runtime/freestanding.lsc:322-336).
2. A handshake needs 96 secret bytes: the client random, the X25519
   private key and the legacy_session_id, 32 each.
3. `drawKey` in lib/catalog_server/transport.lsc:195-203 takes one byte
   per call, so two words per byte. `lsc/tls` takes 4 bytes per call:
   24 calls, 48 words, per handshake.
4. The helper, checked on native and on node. With a range of 2^32 the
   threshold is 0, so no draw is rejected:

```lsc
fn randomBytes[random](n: int in 0..1024) -> Bytes:
  mut out = Bytes.withCapacity(n)
  while out.length() < n:
    word = random.int(0, 4294967295)
    let k = 0
    while k < 4 and out.length() < n:
      now out.push(word.shiftRight(k * 8).to(uint8, wrap))
      now k = k + 1
  out
```

5. Proposed later: a builtin `random.bytes(n) -> Bytes`, one system call
   per request. It is a language change for both compilers and node.
   Default: not in part 1. Built since, by the wave-3 crypto; part 4
   uses it (the status above).

## On node

1. The same LightScript runs on node and gives the same bytes. Tests
   compare native and node output, as tests/l8_tls.rs:107 does for
   X25519.
2. node makes no constant-time claim.
   1. An `int` is a BigInt there. A range annotation does not narrow it
      to a JS number; only a named width does
      (docs/j1-js-backend.md, "Integer representation", "Known deviation").
   2. An int32 or uint32 multiply of two full ranges runs on BigInts
      (docs/j1-js-backend.md, "Integer fast paths", Lowering item 4.5).
   3. docs/ed25519.md:260-264 quotes noble-ed25519: the JIT and the
      garbage collector make constant time "extremely hard to achieve".
   4. Still, the code generator adds no select of its own to the key
      schedule. Earlier both node targets lowered each fast
      `shiftRight` to `(x === 0 ? x : x >>> n)`, a select on the shifted
      value, in every round of `compress256`; now it is `(x >>> n)`.
      `the_node_key_schedule_has_no_select` in tests/l8_tls.rs holds the
      functions of `KEY_SCHEDULE_FUNCTIONS`, as the Rust lsc and lsc build them
      for node, to no conditional operator, no call of a runtime helper
      that picks by an integer's value (the clamps, the range tests,
      `$least`, `$greatest`, `$magnitude`), and no branch beyond the
      public ones it names.
   5. The runtime's bit helpers pick only by the type, the
      representation and the count, never by the value:
      `$shiftRight` takes the type's `signed` and uses `>>` or `>>>`
      where it tested `a > 0`, and `$bitsFast` sign-extends a narrow
      signed type by shifts where it compared the bits.
      `the_bit_helpers_pick_by_no_value` in tests/node_bits_parity.rs
      reads each condition of `$bitsFast`, `$shiftRight`, `$shiftLeft`
      and the bit helpers, in src/jsgen-runtime.js and in a node module,
      and fails when one reads the value, or a local made from it.
   6. An `int`, `int64` or `uint64` is a BigInt on node and in a browser
      (a range annotation does not make an `int` a number), as is a
      full-range int32 or uint32 multiply and a `checked` or `saturate`
      shift, and a BigInt operation's time
      can follow its value, the JIT tier and the engine. A design
      decision keeps BigInts and says so: `hash.sha384`, `hash.sha512` and their
      HMACs make no constant-time claim where they run `compress512` on
      BigInts, on a host without `node:crypto` (such as a browser) or one
      whose `node:crypto` fails its known answers; a SHA-512 engine on
      32-bit halves for that case is tracked separately. With `node:crypto` they run
      OpenSSL, and TLS's key schedule uses SHA-256 only. User code that
      keeps a secret in a 64-bit integer is under the same limit. A value
      of 32 bits or fewer makes no BigInt in the codec helpers: a `Bytes`
      write or read of one (`$intBits`, `$bytesPut`, `$bytesReadInt` up
      to 4 bytes, and float32's pattern through `$floatToBits`,
      `$floatFromBits` and `$bytesReadFloat`) uses the host's 32-bit
      operators. `a_narrow_value_makes_no_bigint_and_no_pick` in
      tests/node_bits_parity.rs runs those helpers with every BigInt
      helper made to throw, and holds all but `$bytesReadFloat` (whose
      only picks are on the width and on whether the read fit) to no pick
      by the value.
3. Speed. The X25519 test program took 0.87 s native and 21.48 s on node
   on build host A, about 25 times slower. AES does not run on BigInts: from part
   3b node's AES-128-GCM is `node:crypto`'s, about 250 MB/s for a 16 KiB
   record on build host E, beside 43 to 96 native ("AES-128-GCM (part 3b)",
   "Speed").
4. Option: `node:tls` behind a builtin namespace.
   1. Pros: OpenSSL's speed and constant time, and the system roots.
   2. Cons: a language change. The targets then differ in which chains
      they accept, in error texts and in ALPN, so native and node no
      longer agree byte for byte.
   3. The node runtime imports no `node:tls` today. It takes
      `randomFillSync` from `node:crypto` (src/jsgen-runtime-caps.js:53),
      and `node:net`, `node:dns`, `node:buffer` and `node:cluster` for the
      network (src/jsgen-runtime-net.js:50-61).
5. The same code on node for parts 1 and 2. From part 3, under option
   B, node's AEAD maps to `node:crypto`.

## Fuzzing (part 8)

Built on branch lsc/tls-fuzz on Nov 5 2026, from the security auditor's
mutation fuzzer (its scratchpad, tls-audit/protocol-parsers: five
targets and four checks). fuzz/tls is a LightScript program, seeded
and deterministic; tests/l8_tls_fuzz.rs builds it, writes its corpus
and runs it. The repository still has no fuzz tools, and the fuzzer
needs none: it has no coverage feedback, so its reach comes from the
structure it knows.

### The files

1. fuzz/tls/main.lsc: the modes, the targets, the digest and the inputs
   as text, one field a line (`key hex`).
   1. `run <cases.txt> <target> <seed> <first> <count> <seconds> [v]`
      runs iterations `first..`, a count of them or as many as the
      seconds allow. It prints `i <n> <ms>` after each, a `VIOLATION`
      line for each check that fails, and a summary whose digest, the
      SHA-256 of every iteration's outcome, native and node must agree
      on.
   2. `dump` writes one iteration's input and outcome; `input` writes
      the input without running it, for one that crashes or hangs (a
      handshake's plan, without the session that the handshake's result
      decides); `replay` runs a written input, with no model, and prints
      its outcome.
2. rng.lsc: each iteration's generator, xorshift32 seeded with the
   SHA-256 of the seed and the iteration's number, so that any iteration
   runs alone and both targets draw the same numbers; ChaCha20's key
   stream for long random strings; byte mutations that never leave a
   16- or 24-bit field as it was.
3. der.lsc: a lenient TLV reader; mutations by structure (a tag, an odd
   length form, nesting to 300, an element repeated up to 300 times or
   taken out, swapped, made longer, or taken from another certificate
   with the same tag, edge values); and the fuzzer's own Ed25519 root,
   intermediate (pathLen 0) and leaf, which it signs itself.
4. handshake.lsc: the server model, and the handshake and session
   targets.
5. certs.lsc: the certificate, PEM, CertificateVerify and X25519
   targets.
6. hooks.lsc: the two hooks. A leaf that starts with a marker is the
   stub's (its key is its bytes, and its CertificateVerify holds
   server.lsc's `testSignature`), so a mutated flight still reaches the
   Finished and the session; any other leaf goes to lib/tls_client's
   real hooks, renamed `realServerPublicKey` and `realVerify`.
7. corpus/: 18 chains that real servers sent the scout's survey (the
   tls-scout scratchpad, Nov 4), one for each issuer path and key type,
   each with the roots of the system bundles that anchor it. cases.txt
   adds the 213 cases of x509-limbo, all of them, since the fuzzer reads
   their certificates whatever the case asks.

### The targets and their checks

1. hs: a handshake against the server model, 35% of them through the
   real hooks with the fuzzer's PKI, then for 70% of the completed ones
   a session. The mutation level, 0 to 9: none (0 to 2); a message of
   the flight changed before the server hashes it, so that the signature
   and Finished still hold (3); a message changed after (4, 5); the
   ServerHello (6); messages dropped, repeated, added or swapped (7);
   bytes of the wire (8); odd records, such as empty or split ones and
   change_cipher_spec (9). The wire goes in whole, a byte at a time for
   its first 3,000 bytes, or in pieces. The session's records hold data,
   padding, KeyUpdates, NewSessionTickets (some split across records),
   up to 33 records with no data, alerts, close_notify and broken
   records, with reads and writes of random sizes. The checks:
   1. a completed handshake's messages, up to the Finished, are the
      server's;
   2. the client's last flight opens under its handshake key and is the
      empty Certificate the server asked for, if it asked, and the
      Finished it expects;
   3. through the real hooks, only the PKI's own leaf is trusted;
   4. the ALPN protocol chosen was offered;
   5. a failed handshake sends its alert, in plaintext before the keys
      change and sealed after;
   6. in a session the model writes cleanly (nothing mutated and nothing
      left from the handshake), the client reads exactly the server's
      data, ends as the model says (closed, the alert, or the bound of 32
      records with no data), and its records, KeyUpdates among them,
      open on the server's side.
2. chain and limbo: a real chain or an x509-limbo case, changed: one
   certificate by structure or by bytes, copies of its CAs (up to 70),
   reversed, another case's certificate added, or its roots sent too;
   now and then its roots, its host and its time changed; through
   `tls.serverKey`. The check: a chain is trusted only with its leaf as
   the corpus has it.
3. resign: a corpus leaf, now and then any certificate, put under the
   fuzzer's intermediate: its issuer made the intermediate's subject,
   its signature algorithm Ed25519, its tbsCertificate changed by
   structure and signed again, so that the change reaches every check
   after the signature (validity, names, extensions, the path's
   constraints).
4. der: one certificate changed by structure, read by `tls.parseRoots`
   as one PEM block, where x509.lsc parses it.
5. pem: the PEM text of corpus certificates, its lines, labels, white
   space, base64 and line ends changed, as one PEM or several, through
   `tls.parseRoots`. The check: no `skipped` line holds a control byte.
6. cv: `tls.verifyCertificateVerify` with corpus keys on the signatures
   issuers made over their certificates (ECDSA P-256 and P-384,
   Ed25519), changed, and on random ones. The check: it verifies only an
   issuer's signature unchanged, under a key of a certificate whose
   subject is that issuer.
7. x: `tls.x25519` with odd scalars and u-coordinates (p and above,
   small orders, wrong lengths).

Every target also checks that no error message holds a control byte.
An input that ends in neither a value nor a `TlsError`, because the
process dies or an iteration runs past the step bound, is a crash or a
hang.

### The auditor's model, fixed

The auditor's first run counted 685 violations; each was its model's.

1. A NewSessionTicket split across records under a test-only record
   limit: the KeyUpdate the limit calls for came between the pieces.
   The model now puts any KeyUpdate before the records of one message,
   and splits a message only where the limit leaves room (a limit of 3
   or more).
2. Bytes after the server's Finished: the model expected them as the
   handshake's, but the handshake ends at its Finished and leaves them
   to the session. The model now checks that the flight up to the
   Finished is the server's, and hands what is left, with the wire's
   unfed pieces, to the session, which it checks strictly only when
   nothing was left.
3. Mutations that left a record valid (a byte changed outside the
   record, or a field moved by 0): a broken record that is still whole
   counts as data, and the field mutations never step by 0.

This part's own model had one more: a corpus subject with two keys (an
x509-limbo CA), so the CertificateVerify check now takes any key of the
issuer's subject. Each was seen as a violation, read from the dumped
input, and fixed in the model, not the client.

### Runs

All on build host C (48 cores, at a load of 100 to 200 from other work), the
fuzzer's processes under `nice`.

1. CI, `fixed_count_runs_agree_on_native_and_node`: seed 20261105, and
   per target hs 200, chain 30, limbo 30, resign 250, der 400, pem 200,
   cv 60 and x 1,000 iterations, natively and on node, all 16 runs at
   once. The test binary took 34.9 s, the program's build included;
   the slowest run was node's cv, 10.5 s, and native's slowest hs,
   2.3 s. The digests agree on all eight targets, and each
   target reaches its deep path (completed handshakes and sessions,
   trusted chains, parsed roots, verified signatures, X25519 results).
   `dumped_inputs_replay` dumps 48 inputs, replays them, and makes them
   again with `input`.
2. The native campaign: 16 workers, seeds 1000 to 1015, 3,899 s:
   10,072,840 iterations, 2,583 a second. Per target, in milliseconds
   an iteration and iterations a second a worker:

   | Target | Iterations | ms | a second |
   | --- | --- | --- | --- |
   | hs | 3,020,847 | 12.45 | 80 |
   | chain | 1,008,074 | 5.33 | 188 |
   | limbo | 1,511,610 | 5.18 | 193 |
   | resign | 1,510,603 | 1.63 | 613 |
   | der | 1,006,213 | 0.15 | 6,649 |
   | pem | 1,007,892 | 0.49 | 2,051 |
   | cv | 504,478 | 2.91 | 343 |
   | x | 503,123 | 0.36 | 2,769 |

   No crash and no hang: no worker restarted. The slowest iteration took
   4.3 s under the load, 1.1 s alone (a handshake through the real
   hooks). The 147 violations were all one fault of the model: a level-3
   change that emptied the CertificateRequest, after which the client
   rightly sent no Certificate while the model still expected one. The
   model now reads the CertificateRequest, and its context, from the
   messages as changed; with it, none of the 147 iterations fails.
3. The node campaign: 6 workers, seeds 2000 to 2005, 1,805 s: 44,496
   iterations, 24.6 a second. Per target: hs 13,373 (96 ms each), chain
   4,429 (694 ms), limbo 6,792 (635 ms), resign 6,729 (7.6 ms), der
   4,410 (5.3 ms), pem 4,406 (236 ms), cv 2,141 (446 ms), x 2,216 (0.31
   ms). No crash, and no hang within the bound of 600 s. Its slowest
   iterations, 65 s to 141 s, were chains with repeated CAs (item 27 of
   "Risks and open questions") and two PEM inputs whose time was the
   fuzzer's own: it set a run of bytes one `set` at a time, and on node
   each `set` copies the buffer. It builds the run by doubling now, and
   that input takes 0.65 s on node, not 15 s. Two violations, the same
   fault of the model as natively.

The campaigns ran the fuzzer as committed but for three changes made
after them: the model's fix above, the PEM run built by doubling, and
the type `Rng` named `FzRng` (lsc's checker stood aside at a file that
used `Rng`, the name of the Rust lsc's hidden `random` module's type). None
changes an input: they draw the same numbers.

The findings: no crash and no hang of lib/tls or lib/tls_client; one
cost, item 27 of "Risks and open questions", saved as
tests/l8_tls_fuzz/repeated-cas.txt (minimised: no certificate of its 20
can go) with a regression test, ignored until lsc/tls-harden dropped the
copies (decision 21 of "Integration"); and item 22's node cost seen
on real inputs (a chain's verification up to 37 s of CPU alone).

### Deviations from the plan, and why

1. "Tests", item 6, asked for RFC 8448's server flight. The fuzzer
   makes its own flights with its own keys, so that it can change a
   message and still send a valid signature and Finished (level 3);
   RFC 8448's server key is RSA-1024, which the real hooks refuse.
2. The step bound is time, not a count of steps: lib/tls has no step
   counter to read. A run counts an iteration that gives no sign for 60
   s natively, or 600 s on node, as a hang, and CI kills a run past 600
   s. The fixed-count runs print each target's slowest iteration.
3. CI runs node under tests/golden_node.rs's poisoned prelude only, not
   plain as well, to keep within its minute.
4. The plan's fixed count ran natively only; CI runs it on node too and
   compares the digests, which also checks that both targets draw the
   same numbers and reach the same outcomes.

## Tests

1. Vectors for each primitive, native and node, plain and under the
   poisoned prelude, as tests/l8_tls.rs:107 runs X25519 and the key
   schedule:
   1. X25519: RFC 7748 sections 5.2 and 6.1 (built);
   2. HKDF: RFC 5869 appendix A [5], and an 8160-byte HKDF-Expand
      checked against OpenSSL 3 (built);
   3. ChaCha20, Poly1305 and the AEAD: RFC 8439 section 2 [4], and
      Wycheproof (built in part 3a);
   4. AES-128-GCM: the GCM test cases [12] and Wycheproof [16] (built
      in part 3b);
   5. SHA-384 and SHA-512: RFC 6234 [24] (SHA-384 built in part 6a);
   6. ECDSA P-256 and P-384, RSA-PSS and RSA PKCS#1 v1.5: Wycheproof,
      vendored with its LICENSE, as tests/ed25519/wycheproof-ed25519_test.json
      is. The RSA files (part 6a) and the ECDSA files (part 6b) are in
      tests/l8_tls/.
2. RFC 8448 traces [2]:
   1. Section 3, a simple 1-RTT handshake. The test sets the trace's
      client key and random, feeds the server flight, and checks each
      secret, the server Finished, and the client Finished bytes. Part
      2 checks the key schedule on the trace's bytes: the shared secret,
      each secret, key and IV, and both Finished messages (built).
   2. The server signs with rsa_pss_rsae_sha256 and an RSA 1024-bit key.
      Part 6a checks that signature through a test-only entry that
      allows 1024 bits ("Part 6a", item 4.3).
   3. The trace's ClientHello (196 bytes) offers 0x1301, 0x1303 and
      0x1302, with other extensions. The test puts the trace's bytes into
      the transcript through the internal entry.
   4. The trace certificates expired on 2026-07-30 and have no
      subjectAltName. The test freezes `now_ms` before that date and
      turns off the chain and host checks through the internal entry.
   5. Section 6 has an ECDSA P-256 server (0x0403) but asks for a client
      certificate. Section 5 needs secp256r1, section 4 is 0-RTT, and
      section 7 is compatibility mode. Default: section 3, and section
      6's CertificateVerify as a signature vector, which part 6b checks
      ("Part 6b", item 6.3).
3. Interop with `openssl s_server` on build host A (OpenSSL 3.0.13), in
   tests/l8_tls.rs. Without `openssl` the test prints a line and passes,
   but fails when `CI` or `LSC_CI_HOME` is set and non-empty, as the node runs do (tests/support/ci.rs, `node_available`).
   Built in tests/l8_tls_interop.rs ("Interop (part 8)", which lists
   the deviations); every item below holds.
   1. The test makes a throwaway CA in a temporary directory: a P-256
      root and leaf, and an RSA-2048 root and leaf, with subjectAltName
      `DNS:localhost`.
   2. Four runs: each suite (`-ciphersuites`) with each leaf. The RSA
      leaf signs with rsa_pss_rsae_sha256. One run adds
      `-alpn http/1.1`.
   3. Negatives, each with its alert:
      1. a leaf from another CA: unknown_ca (48);
      2. a wrong host name: bad_certificate (42);
      3. `now_ms` after `notAfter`: certificate_expired (45);
      4. `s_server -tls1_2`: the server's alert, 40 or 70, before any
         ServerHello (OpenSSL 3.0.13 sends protocol_version, 70);
      5. a bad server Finished: decrypt_error (51), as RFC 8446 section
         4.4.4 requires. The test flips one byte of the RFC 8448
         verify_data and encrypts the record again with the trace's
         server handshake key;
      6. one flipped byte in a record: bad_record_mac (20).
4. Live servers, in an ignored test, since they need the network:
   www.google.com:443 and imap.gmail.com:993, and our forge's port 443
   with ALPN where `LSC_TLS_LIVE_EXTRA` adds it. Built by the
   integration for every host of the scout's survey: "Integration",
   "The live test".
5. Certificates: x509-limbo [15] (Apache 2.0) through part 5's checks.
   1. It has `webpki::san::leftmost-wildcard-san`,
      `wildcard-not-in-leftmost-san` and
      `wildcard-embedded-leftmost-san`.
   2. Some cases test what is out of scope, such as IP-ID. The test
      lists the cases it skips, and the list may only shrink.
   3. Built in tests/l8_tls_x509.rs: see "Certificates (part 5)",
      "Tests".
6. Fuzzing. The repository has no fuzz tools.
   1. A LightScript program with a fixed seed changes bytes in the
      RFC 8448 server flight and in the test certificates.
   2. It feeds each input to the state machine. Each must end in a
      `TlsStream` or a `TlsError` within a step bound.
   3. CI runs a fixed count natively.
   4. Built in part 8 as fuzz/tls and tests/l8_tls_fuzz.rs, with its own
      server flights rather than RFC 8448's, real chains and x509-limbo,
      and CI on node too: see "Fuzzing (part 8)".
7. Constant time: the clang check of option A with each `cargo test`,
   and from part 3 the ctgrind harness on build host E for the runtime units.

## Risks and open questions

Each item ends with the default that holds until someone decides
otherwise.

1. lsc and constant time. lsc's x86_64 `Select` is a branch, and no
   lsc check exists. Default: the constant-time claim covers only
   builds by the Rust lsc. lsc builds `lsc/tls` and the `crypto` unit
   since Nov 6 2026 (part 3a, "lsc"), so the check is due before lsc
   ships as `lsc`. The unit's code takes no select from a secret as
   written, and the lowerings it reaches (wrapped and bitwise integer
   ops, shifts by constants, compares, 128-bit products) give lsc no
   select; that was read from lsc's code, not measured. Status, Nov 14
   2026: the self-hosted lsc ships as `lsc` and the Rust lsc is gone, so no
   build has clang's checks. The claim is now held by
   tests/compiler_lsc_secrets.rs on lsc's build: ctgrind of every
   entry on x86_64, with a negative control in code only that entry
   calls, and the stack probe (part 3a, "Constant time and secrets",
   item 6). Still open: a static read of lsc's code for a select or a
   branch, ctgrind on arm64 (no arm64 host has Valgrind), and any timing
   measurement.
2. secp256r1 key exchange, a MUST in RFC 8446 section 9.1. Not in part 1;
   added later as a second key share in the first ClientHello,
   X25519's then secp256r1's, so that a server with either group answers
   at once and no HelloRetryRequest path is needed (each HelloRetryRequest
   is still refused). The ECDH is `crypto.p256Ecdh`, natively the
   `crypto` unit's constant-time P-256 code that ECDSA signing uses (a
   4-bit fixed window with masked table reads and complete formulas,
   under ctgrind), after a full check of the server's point.
3. Option A, B or C. Decided on Oct 13 2026: A for
   part 1, B from part 3 (see "The choice and where the checks run").
4. nameConstraints. Resolved for iPAddress by the maintainers'
   Nov 26, 2026 follow-up: parse and enforce permitted/excluded IPv4
   and IPv6 subtrees on every below-CA IP SAN, rather than ignore them.
   DNS-only chains through a CA excluding all IP addresses can pass.
   URI, email, directoryName and other unsupported constraints still
   refuse the path. IP peer-hostname verification remains out of scope.

   Historical part 5 default: dNSName subtrees, permitted and excluded;
   any other form fails the chain. Part 5 builds this default. Under it,
   a CA that constrains email or IP names fails every server path through
   it, even one with no such name. x509-limbo has three cases where that
   differs from RFC 5280 (permitted-different-constraint-type,
   excluded-different-constraint-type and nc-forbids-othername-noop).
   Go ignores a constraint on a form the certificate does not use. Changing
   this needs a decision.
   1. The default will refuse real chains. The CA/Browser Forum Baseline
      Requirements (section 7.1.2.5.2 in current numbering) make a
      technically constrained TLS sub-CA that may not issue for IP
      addresses list 0.0.0.0/0 and ::/0 as iPAddress excludedSubtrees.
      Every chain through such a sub-CA fails under the default. The 336
      BetterTLS deviations of the whole-limbo run are this case.
   2. It fails closed, so it is not a security fault.
   3. The second reviewer recommends Go's behaviour, or at least ignoring
      iPAddress constraints. The host check reads only SAN dNSNames, and
      IP hosts are refused, so ignoring constraints on forms lsc/tls never
      matches (iPAddress, rfc822Name, URI, directoryName) cannot widen
      what the client accepts.
   4. Part 5 originally kept the default under its maintainers' ruling;
      the Nov 26 follow-up above supersedes it for iPAddress only.
5. The RSA PKCS#1 hashes in chains. Default: SHA-256, SHA-384 and
   SHA-512. Which others real chains use is unverified.
6. One state channel or two. Default: two. Part 4 built two.
7. The break in `lsc/http`. The maintainers' ruling 5 settles it: the
   `Stream` functions stay as they are, and part 9 adds `Conn` ones
   beside them ("https in lib/http", item 8).
8. macOS roots. Open: the maintainers must rule (part 7, review round 2,
   item 2). Default until then: /etc/ssl/cert.pem, less the 108 roots of
   lib/tls/distrust.lsc, 36 of which it holds; 92 roots remain.
   1. The file is stale. On the Mac mini (macOS 27.0, Nov 5 2026) it is
      dated Sep 3 2026 but holds 33 roots that Apple's own store does
      not, and 62 that Mozilla's does not, TrustCor's three among them
      (valid to 2029 and 2034). Apple's store, the Security framework's
      own, is newer: SystemRootCertificates.keychain, 158 roots, version
      2026073000.
   2. With the list, each unexpired root left is in Apple's store or
      Mozilla's, and none is one Mozilla removed or that Mozilla or
      Apple distrusts by a date 398 days past (part 7's test 7). The
      list does not follow either store by itself: a root dropped next
      year stays trusted until lsc/tls's list names it, and test 7 then
      fails on the Mac. A root distrusted only for certificates issued
      after a date (Entrust's from Nov 2024, Chunghwa's ePKI from Aug
      2025) is listed once that date and 398 days have passed, so that
      every certificate it issued before has expired (part 7, decision
      14); part 5 cannot apply the date sooner, since the only date a
      certificate carries is its notBefore, which the distrusted CA
      sets. Izenpe.com, which Mozilla distrusts after Apr 15 2026, stays
      trusted until May 18 2027.
   3. 14 unexpired roots that cert.pem holds and the list keeps are ones
      Mozilla includes for email only, or with no trust bit, and Apple's
      store holds: DigiCert Global Root CA, DigiCert High Assurance EV
      and Assured ID, GlobalSign Root CA, GTS Root R2 (issued again),
      AAA Certificate Services, COMODO Certification Authority, QuoVadis
      Root CA 2 and 3, Certigna, Atos TrustedRoot 2011, SwissSign Gold CA
      - G2, and the Go Daddy and Starfield Class 2 roots. Apple trusts
      them; Mozilla no longer does for TLS. Default: kept, as Apple's.
      Listing them would follow Mozilla on every platform.
   4. Options:
      1. B: `security find-certificate -a -p
         /System/Library/Keychains/SystemRootCertificates.keychain`,
         through `proc.start`: Apple's 158 roots, without TrustCor, but
         with 25 that the list leaves out, Entrust's nine among them,
         which Apple distrusts by date in trustd's valid database, not
         in the keychain. So B needs the list too. lsc/tls_roots would
         need `proc`. It ignores Keychain trust settings.
      2. B without `proc`: Apple's store is also a plain file,
         /System/Library/Security/Certificates.bundle/Contents/Resources/certsTable.data,
         records of a 4-byte little-endian record length, a 4-byte DER
         length, and the DER, with certsIndex.data beside it. On the
         Mac mini it holds 162 records: the keychain's 158 and 4 more
         of Apple's own roots (Apple Platform Bootstrap, Developer,
         Multipurpose, and Code Signing ML-DSA RSA). It is not
         documented, so a change in a macOS release would fail closed,
         with an `IoError` that names SSL_CERT_FILE.
      3. C: Mozilla's store compiled into lsc/tls_roots on macOS, or on
         every platform. Goes stale with each release of lsc.
      4. Keep the default: cert.pem and the list.
   5. Recommendation of part 7: 2 (B without `proc`) on macOS, with
      the list kept on every platform, once a test holds its roots to
      `security`'s.
9. node speed of AES and RSA. AES was measured in part 3b: on node it is
   OpenSSL's, about 250 MB/s for a 16 KiB record on build host E. Part 6a
   measured RSA-4096 at about 72 ms a check on node, against 0.78 ms
   natively; part 6b measured ECDSA at about 215 ms a P-256 check and 625
   to 735 ms a P-384 check on node, against 3.3 and 7.5 ms natively
   ("Part 6b", item 4). ECDSA on node keeps each limb product a BigInt,
   as RSA does. A builtin that node maps to `node:crypto` could replace
   ecdsa.lsc's insides with no change to `verify`; how much faster it
   would be is unverified. Weigh `node:tls` if a node user finds it too
   slow.
10. `random.bytes`. Default: the helper. Settled since: the builtin
    `random.bytes` exists, and `connect` calls it ("Random bytes").
11. Secrets in memory. The `crypto` unit wipes what it holds (part 3a
    for X25519 and ChaCha20-Poly1305, part 3b for AES-128-GCM's round
    keys and GHASH's key), and its outputs that are secret carry the
    zeroing drop. That did not end the risk for the client, as this item
    said until the certificates audit of Nov 5: the private key was an
    ordinary `random.bytes(32)`, the shared secret went at once into
    lib/sha256's HMAC, whose buffers are ordinary `Bytes`, and every
    traffic secret and key was freed without zeroing, a KeyUpdate's too
    (RFC 8446, section 7.2, says they SHOULD be deleted). Since decision
    20, natively, the client zeroes its X25519 and P-256 private keys,
    its handshake's
    secrets and keys (when the handshake is done, fails, or ends in the
    `Stream`'s `IoError`), a KeyUpdate's retired keys and, at `close` or
    a failure, the connection's keys, each in place. The memory test
    shows it for the handshake's end, `close`, and a server that closes
    after its ServerHello: with the wipes made no-ops, the server's
    handshake key and both application keys stay in the process's
    memory. Left, default open:
    1. HKDF and HMAC are package code (lib/tls/keyschedule.lsc on
       lib/sha256). The key schedule
       zeroes, with `Bytes.wipe`, what it derives and
       does not give back: HKDF-Expand's blocks and the buffer it slices
       its output from, the early and handshake secrets, their "derived"
       salts and a Finished key; and the handshake zeroes the (EC)DHE
       shared secret once it has salted the handshake secret, and
       `takeFinished` the exporter master secret, which nothing uses, and
       the application traffic secrets on its error returns. Left:
       lib/sha256's HMAC leaves its inner and outer blocks in buffers
       freed unzeroed, and lib/sha256 can't call `Bytes.wipe` while lsc,
       which the pinned seed builds, depends on it.
    2. The X25519 key pair comes from `random.bytes(32)`, an ordinary
       `Bytes`, and `crypto.x25519PublicKey`, and the P-256 pair from
       `drawP256Key`'s `random.bytes(32)` and `crypto.p256PublicKey`;
       generating them in the unit would need a new built-in.
    3. No memory test covers a KeyUpdate: the trace's server derives the
       same keys in the same process, so a read cannot tell its copies
       from the client's.
    4. A state that another task holds when `close` runs is not wiped:
       that task's send back finds the channel closed.
    5. node makes no claim: its memory is the JavaScript engine's and
       `node:crypto`'s.
    6. The wipes rest on an optimisation of the Rust lsc's (the hardening's review,
       follow-up 2). A wipe zeroes the buffer itself only because the Rust lsc
       moves a field out of its struct when the field is written back
       later (`mut key = p.key` ... `now p.key = key`; src/codegen/moves.rs,
       item 3), so the local is the buffer's only holder; otherwise the
       change copies the buffer and zeroes the copy. Earlier lsc had
       the other two moves (compiler/lsc/lower_moves.lsc) but not this
       one, so a client that lsc built zeroed copies and left keys in
       freed memory, which the memory test found under stage-2 lsc once
       lsc could build its program. lsc now moves the field as the Rust lsc does
       (lower_moves.lsc, item 3), a `mut` parameter's too, and
       tests/l8_crypto.rs `a_field_taken_out_for_a_change_is_zeroed_in_place`
       reads a program's memory for it with each compiler. An
       edit that names the field again between the take and the
       store-back does the same under the Rust lsc, silently, and the memory test
       covers only the handshake's end, `close` and the IoError above.
       Its program now holds its offers through its stops and
       checks that their keys read as zeros, so a `connectWiping` that
       zeroes nothing fails on every run. One that zeroes a copy (the
       field not moved out) still stores the zeroed copy in the offer
       and frees the original whole, which the read finds only while no
       allocation has reused it: in 51 of 51 runs of a review's build
       that named the field between the take and the store-back, the
       test failed, but at the third stop's freed block, not by the
       offer's check. And since `connectWiping` takes its offer as a
       `mut` parameter, lsc's field moves must cover a `mut`
       parameter's field too. Earlier the program dropped its first
       offer unzeroed, and the test relied on that freed buffer being
       used again before the read; on a loaded host it was not, in 75 of
       1,400 runs (the test's flake).
       Fixed:
       `Bytes.wipe` zeroes the buffer in place whoever holds it, so
       record.lsc's `wipeBytes` no longer rests on a field moved out.
    7. A stopped call wipes nothing (part 9's review, follow-up 2). A
       task asked to stop, as `within` asks lsc/https's `handshake` and
       `exchange` at the deadline (lib/https/fetch.lsc, `connect` and
       `hop`), returns through every frame as `!` does, at its next
       wait, so no code after that wait runs: `connectWiping`'s
       wipes, `connectWith`'s `wipeAbandoned`, and the
       `close` that would wipe a `TlsStream`'s keys. A read or write
       stopped while it holds a direction's state (`takeReceiving` and
       its kin) leaves that state out of its channel, so a later `close`
       cannot wipe it either. So after an https call that times out, the
       X25519 and P-256 private keys and the handshake's or the
       connection's keys
       could stay in freed memory. Fixed with the second of
       the two fixes this item named: `connect(s, host, cfg, keys: k)`
       holds each secret it makes, a KeyUpdate's too, in a `Keys`
       (lib/tls_client/keys.lsc) that outlives the stopped task, and
       `wipeKeys(k)` zeroes them with `Bytes.wipe`, which reaches the
       stopped task's copies. Each step's secrets go in by one
       `trySend`, which never waits, right after the step that made
       them, so no stop lands between the two. lsc/https's `connect`
       calls `wipeKeys` after its stop, and `hop` after every exchange,
       stopped or not, since an exchange drops its connection unclosed.
       The memory test stops one connect with `within` and finds neither
       private key, no traffic secret, key or IV, and not the Master
       Secret. Each direction's KeyUpdates take a slot of their own: the
       new generation goes in, then the one before, which the client has
       zeroed, comes out, so no number of KeyUpdates fills a `Keys`
       (the stream harness checks 1,099 on one connection).
       Left: a stop while `random.bytes` waits drops the bytes it was
       drawing, never a key, unzeroed; and a caller of lsc/tls_client's
       `connect` that gives it no `Keys`. A caller of lsc/https's
       `connect` that keeps the stream and stops a later `read` or `write`
       calls `t.wipeSecrets()` after the stop: the stream keeps the `Keys`
       lsc/https gave its handshake, and that zeroes every secret it holds
       and closes the stream; the stream harness stops a read
       with `within` and checks both directions' keys are zeros after.
12. An IMAP client. None exists; part 9 checks only the TLS layer.
13. Sizes rest on two priors, and are estimates.
14. A deadline for a whole call (part 4 review). `withTimeout` and
    `read`'s `timeout_ms` bound each read of the `Stream`, not `connect`
    or `read` as a whole, nor a wait on the other task's use of a
    direction (part 4, "TlsStream", item 4). lsc/tls_client holds
    `clock` since decision 14 of "Integration", but reads only the wall
    clock, as each handshake starts.
    The caller can stop the task (`within`, `h.cancel()`), but a call
    stopped while it holds a direction's state never puts it back, so
    later calls in that direction wait until `close` (read from the code,
    unverified). Default: part 9 decides for lsc/http, for example by
    closing the `TlsStream` after a stopped call. Part 9 (decided):
    `https.fetch` runs the handshake, the request and the body as one
    task under `within` and closes the socket itself after a stop; a
    caller of `https.connect` that stops a call closes the connection.
15. `TlsStream`'s internal fields (part 4 review). `stream`, `reading`,
    `writing` and, since the integration, `timeout_ms` are public, as
    every field is, so any package handed a
    `TlsStream` can write past the record layer or take the traffic
    keys; under the release rule they would become public API. Default:
    documented as internal and not stable (reference.md, "TLS", item 17);
    before part 9 hands `TlsStream` to lsc/http, decide whether to hide
    them, for example behind an opaque handle type. Part 9 (decided):
    lsc/http and lsc/websocket get the connection as `t as http.Conn`,
    which shows them only `read`, `write` and `close`; the fields stay
    public on the `TlsStream` that `tls_client.connect` and
    `https.connect` give, until the language can hide them.
16. A read that waits on a write (part 4 review, round 3). A read that
    must send an alert or the KeyUpdate the server asked for takes the
    write state, so it waits for a write in progress in another task,
    which a server that reads nothing can hold without end (part 4,
    "TlsStream", item 4). The reviewer's way out: the read takes the
    write state with `tryReceive`; when it is busy, the read leaves the
    owed KeyUpdate to the next write, through a small shared channel
    that a write empties before it seals (RFC 8446 section 4.6.3 asks for
    the KeyUpdate only before the next application data), and on a
    failure closes the `Stream` without its alert. Default: documented,
    not built; part 9 decides with item 14. lsc/http's `send` writes the
    request, then reads the response, in one task
    (lib/http/client.lsc:154-158), so it never meets this wait.
17. Crossed curve and hash in certificates: a P-256 key with SHA-384, or a
    P-384 key with SHA-256. Settled by decision 17 of "Integration":
    taken in a certificate's signature, as webpki, Go and OpenSSL take
    them, since OpenSSL 3.0's default `req -x509 -newkey ec:P-384` makes
    such a CA (the integration review saw `connect` refuse one); still
    refused in a CertificateVerify, whose scheme names both. Part 8 found
    the same of default-made private CAs: OpenSSL 3.0 signs with SHA-256
    under a P-384 key unless told `-sha384` ("Interop (part 8)", finding
    1), and its interop matrix's case for such a chain, which expected
    43 before the hardening, now connects. No public chain of the live
    test needs it.
18. The hosted stack's hot split ("Part 6b", item 5). Default: report it
    to the runtime's owner; lsc/tls leaves the stack alone.
19. Data-independent timing on arm64 (part 3b's review). Apple's M1 and
    later, and other Armv8.4 cores, promise constant-time instructions
    only with PSTATE.DIT set (the GoFetch class of attacks rests on
    data-dependent behaviour). The `crypto` unit's entries do not set
    it. Default: open. The fix is small: set DIT on entry and restore it
    on exit when FEAT_DIT is present, with a test that reads it back in
    the entry.
20. The secret drop (part 3a's review). Native zeroes a plaintext or
    shared secret when its last reference goes, but zeroes up to the
    buffer's length, not its capacity, and an edit that grows the value
    copies it into a buffer with no drop: `truncate` then `push`, or a
    growing `append`, leaves secret bytes unzeroed. A program cannot read
    freed memory, so it was read from the code, not shown. Default:
    documented (reference.md, "Crypto", item 12); the fix is to zero the
    whole capacity, read from the header. lsc's drops function zeroes
    the whole capacity (part 3a, "lsc", item 3). A `push` that grows the
    buffer keeps it on both buffers (heap.lsc, `growOps`): the old one is
    zeroed as it is freed and the new one when its last reference goes. A
    growing `append` or fixed-width push goes through the bytes unit's
    `uniqueWith` (runtime/sequences.lsc), whose new buffer has no drops,
    so it leaves one copy, as the Rust lsc's does.
21. The constant-time checks' reach (part 3a's review). The select check
    of the whole unit has no negative control of its own, and it reads a
    standalone `clang -O2` compile of the unit; a Linux program of 8 MiB
    of IR or more is linked in parts with ThinLTO, which compiles the
    unit again. The volatile masks are the real guard. Default: open; add
    a control that puts a select in `tagsEqual`, and check the unit as
    `link_parts` compiles it.
22. The signature budget on node (parts 6a and 6b's reviews). Part 5
    allows 100 signature checks for one chain. A check costs about 0.8 ms
    for RSA-4096 natively, 72 ms on node, and with the largest exponent
    the policy takes (2^33 - 1) about 3.5 times that; a P-384 check is
    about 0.7 s on node. A chain built to spend the whole budget could
    hold a node handshake for about a minute, which `withTimeout` does
    not bound (it bounds each read). Native stays near 0.75 s. Default:
    documented; the fix is item 9's builtin on `node:crypto`, or a lower
    budget on node.
23. The distrust list's reach (part 7's review). It is keyed by the
    SHA-256 of a root's DER and of its subject and SubjectPublicKeyInfo,
    and the path search refuses both on any certificate (integration,
    decision 6). Chrome's Symantec distrust went by the key alone; that
    index is not built, since CCADB's file gives no such column and only
    40 of the 108 listed certificates are at hand to compute it. Mozilla
    also constrains TUBITAK's root to .tr names, and keeps some roots
    for email only (item 8.3); lsc/tls applies neither. Default: open,
    the maintainers'.
24. The constant-time tests' coverage (part 3b's review). Its reviewer's
    ctgrind and stack drivers (scratchpad tls-review/aes-adv/review_aes:
    ctgrind_all.rs and stack_h.rs) are not adopted, and the select check
    runs over the Linux and bare-metal triples, not macOS's, whose
    Mach-O names need another match. Default: open.
25. Servers that close without close_notify (the live test). 16 of 62
    hosts end an HTTP/1.1 `Connection: close` response with a TCP close
    and no close_notify, so the read after the data is `IoError(kind:
    "closed")`, as RFC 8446 section 6.1 asks: lsc/tls never reads a cut
    connection as a whole one. Default: part 9's lsc/http ends a response
    by its length or its chunks, as it does over a `Stream`, and reads
    the close only for a body framed by the close. Built so in part 9
    (RFC 9112, section 9.8); lib/https/tests checks both sides.
26. A HelloRetryRequest with only a cookie (part 8). The client refuses
    every HRR with handshake_failure (40); RFC 8446 section 4.1.4 expects
    a second ClientHello, and one that only echoes a cookie needs no new
    group. `s_server -stateless` sends such an HRR to every client.
    Default: open; the fix is a second ClientHello with the cookie and
    the same X25519 and secp256r1 shares, and the transcript's
    message_hash (section 4.4.1), which part 4 left out with the rest of HRR.
27. Repeated certificates in a chain (part 8's fuzzer). The path search
    took each certificate the server sends as one of its own, an exact
    copy too, so copies multiplied the paths it tried until the budget of
    100 signature checks ran out. x509-limbo's
    pathological::intermediate-cycle-same-logical-ca with its two CAs
    sent 10 and 9 times (20 certificates, 9 KB) spent the whole budget:
    0.42 s natively and 37 s of CPU on node on build host C, where the chain
    with one copy of each fails at once (a signature that does not
    verify). In the node campaign such chains held one verification for
    up to 141 s (item 22). Go's `CertPool.AddCert` drops a certificate
    it already holds. The verdict was a failure either way, so this cost
    time, not trust. Fixed on lsc/tls-harden (decision 21 of
    "Integration"): the path search leaves out a certificate that is
    byte for byte an earlier one, the server's or a root, before it
    starts. tests/l8_tls_fuzz/repeated-cas.txt is the input;
    `regression_repeated_cas_spend_the_signature_budget`
    (tests/l8_tls_fuzz.rs), ignored until the fix and run now, checks
    that the copies change nothing, and
    `exact_copies_of_certificates_cost_the_search_nothing`
    (tests/l8_tls_x509.rs) replays it natively and on node.
28. `serverKey` parses the roots at each connect (decision 3; the
    integration review). Measured on build host C (48 cores at a load of about
    150, Nov 5 2026), `serverKey` with an empty chain, which parses the
    roots and stops: about 13 ms a call natively and 26 ms on node for
    Ubuntu's 117 roots; on the Mac, about 20 ms natively for 92. A
    handshake costs 36 to 437 ms natively on build host A ("The live test").
    Default: kept, since a `Roots` that held parsed roots could be
    edited past its DER (part 7's major). A cache keyed by the DER's
    hash, inside lsc/tls, would remove it.
29. Profile rules that DER does not cover (the certificates audit):
    a GeneralizedTime before 2050 (RFC 5280, section 4.1.2.5) is taken,
    as Go takes it. Default: open; decision 16 covers only the named bit
    lists.

## Sources

1. RFC 8446, The Transport Layer Security (TLS) Protocol Version 1.3:
   https://www.rfc-editor.org/rfc/rfc8446
2. RFC 8448, Example Handshake Traces for TLS 1.3:
   https://www.rfc-editor.org/rfc/rfc8448
3. RFC 7748, Elliptic Curves for Security (X25519):
   https://www.rfc-editor.org/rfc/rfc7748
4. RFC 8439, ChaCha20 and Poly1305 for IETF Protocols:
   https://www.rfc-editor.org/rfc/rfc8439
5. RFC 5869, HMAC-based Extract-and-Expand Key Derivation Function
   (HKDF): https://www.rfc-editor.org/rfc/rfc5869
6. RFC 6125, Representation and Verification of Domain-Based
   Application Service Identity: https://www.rfc-editor.org/rfc/rfc6125
7. RFC 9525, Service Identity in TLS, which obsoletes RFC 6125:
   https://www.rfc-editor.org/rfc/rfc9525
8. RFC 5280, Internet X.509 Public Key Infrastructure Certificate and
   CRL Profile: https://www.rfc-editor.org/rfc/rfc5280
9. RFC 8017, PKCS #1: RSA Cryptography Specifications Version 2.2:
   https://www.rfc-editor.org/rfc/rfc8017
10. FIPS 186-5, Digital Signature Standard (DSS), Feb 3 2023:
    https://csrc.nist.gov/pubs/fips/186-5/final
11. SEC 1, Elliptic Curve Cryptography, version 2.0:
    https://www.secg.org/sec1-v2.pdf
12. NIST SP 800-38D, Recommendation for Block Cipher Modes of Operation:
    Galois/Counter Mode (GCM) and GMAC:
    https://csrc.nist.gov/pubs/sp/800/38/d/final
13. RFC 6066, TLS Extensions: Extension Definitions (server_name):
    https://www.rfc-editor.org/rfc/rfc6066
14. RFC 7301, TLS Application-Layer Protocol Negotiation Extension:
    https://www.rfc-editor.org/rfc/rfc7301
15. x509-limbo, a suite of X.509 path validation tests (C2SP, Apache
    2.0): https://github.com/C2SP/x509-limbo
16. Wycheproof, test vectors for cryptographic libraries (C2SP, Apache
    2.0): https://github.com/C2SP/wycheproof
17. BearSSL, Constant-Time Crypto (aes_ct, aes_ct64, ghash_ctmul,
    ghash_ctmul64, ghash_ctmul32; MIT):
    https://bearssl.org/constanttime.html
18. Go, crypto/x509 root_linux.go, the bundle file list:
    https://go.dev/src/crypto/x509/root_linux.go
19. Go, crypto/x509 root_unix.go, which reads SSL_CERT_FILE and
    SSL_CERT_DIR (not fetched for this doc; unverified):
    https://go.dev/src/crypto/x509/root_unix.go
20. Monocypher: https://monocypher.org
21. curl, CA certificates extracted from Mozilla:
    https://curl.se/docs/caextract.html
22. Node.js, the tls module, tls.getCACertificates:
    https://nodejs.org/api/tls.html
23. badssl.com, a TLS 1.2-only endpoint: https://tls-v1-2.badssl.com:1012/
24. RFC 6234, US Secure Hash Algorithms (SHA and SHA-based HMAC and
    HKDF): https://www.rfc-editor.org/rfc/rfc6234
25. Explicit-Formulas Database, Jacobian coordinates with a = -3 for
    short Weierstrass curves (dbl-2001-b, add-2007-bl, madd-2007-bl):
    https://hyperelliptic.org/EFD/g1p/auto-shortw-jacobian-3.html
