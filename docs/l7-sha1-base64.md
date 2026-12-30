# L7: the `lsc/sha1` package, and the removed `lsc/base64`

SHA-1 and base64 for LightScript, written in LightScript in `lib/sha1/` and
(until its removal, item 7 of the `lsc/base64` section) `lib/base64/`, the
same on native and on node. Since S2-10, `lib/base64`
called the base64 that `Bytes` has built in (`lsc/base64`, item 6), and
the release after 2026-11 removed it (item 7). An HTTP/1.1 server needs
both for the WebSocket handshake: its `Sec-WebSocket-Accept` header is
base64(SHA-1(key + `258EAFA5-E914-47DA-95CA-C5AB0DC85B11`)) (RFC 6455
section 1.3). Before these packages, base64 lived only as private copies
inside `lib/catalog_server` and `lib/jsonpath`.

## `lsc/sha1`

1. The package: `lib/sha1/package.lsc`, name `lsc/sha1`, version `0.2.0`,
   no capabilities and no dependencies. Code imports it as `sha1`, with
   `Dep(name: "sha1", path: ...)`, or as `lsc/sha1` from the packages lsc
   embeds (docs/script-mode.md).
2. FIPS 180-4 SHA-1 from scratch, in the shape of `lsc/sha256`
   (docs/crdt.md, "Canonical text and hash", item 7):
   1. `sha1(message: Bytes) -> Bytes`: the 20-byte digest.
   2. `sha1Parts(parts: List<Bytes>) -> Bytes`: the digest of the parts
      one after another, without joining them, so of any length.
   3. `sha1Start() -> Sha1`: a SHA-1 taken a piece at a time, for a
      message never whole at once, such as a pack written as it goes:
      `now h.add(part)` for each part in order, then `h.digest()`, the
      same digest as `sha1Parts` of the parts. `digest` changes nothing,
      so more may be added after it.
   4. `sha1Hex(message: Bytes) -> str`: the lowercase hex digest.
   5. `sha1Text(s: str) -> str`: the lowercase hex digest of the
      string's UTF-8 bytes.
3. SHA-1 is broken for collision resistance. Use it only where a protocol
   fixes it, such as the WebSocket handshake or a git object id.
4. Not offered: HMAC-SHA-1. `lsc/sha256` has HMAC because AWS SigV4 needs
   it; nothing here needs HMAC-SHA-1 yet.
5. There is no 32-bit rotate builtin, so `rotl` is built from `shiftLeft`,
   `shiftRight` and `bitOr`, as `lsc/sha256`'s `rotr` is (docs/crdt.md,
   "Language gaps", item 14).

## `lsc/base64`

There is no `lsc/base64` package now: base64 is built into `Bytes`
(`b.base64()`, `Bytes.fromBase64(s)`, `b.base64Url()`,
`Bytes.fromBase64Url(s)`; `lsc doc bytes`), and item 7 says how
`lsc fix` moves code off the package. Items 1 to 6 record what the
package offered, which the rest of this doc refers to.

1. The package was `lib/base64/package.lsc`, name `lsc/base64`, version
   `0.1.0`, no capabilities and no dependencies. Code imported it as
   `base64`.
2. RFC 4648 section 4, the standard alphabet with `=` padding:
   1. `encode(data: Bytes) -> str`.
   2. `decode(text: str) -> Bytes | Base64Error`.
3. RFC 4648 section 5, the URL-safe alphabet (`-` and `_` for `+` and
   `/`) with no padding, as signed cursors and JWTs use it:
   1. `encodeUrl(data: Bytes) -> str`.
   2. `decodeUrl(text: str) -> Bytes | Base64Error`.
4. `Base64Error` has `at`, a byte offset into the text, and `message`, as
   `JsonError` and `RegexError` do. A decoder never crashes; it accepts
   only the one canonical encoding of some bytes and refuses:
   1. a character outside its alphabet, at that character: white space, a
      line break, non-ASCII text, and the other alphabet's 62 and 63.
      `not a base64 character` or `not a base64url character`;
   2. for `decode`, a length that is not a multiple of 4, at the length:
      `the length is not a multiple of 4`;
   3. for `decode`, `=` anywhere but the last one or two places, at the
      first misplaced `=`: `` `=` is padding, allowed only at the end ``;
   4. for `decodeUrl`, any `=` (a character outside the alphabet), and a
      length 1 more than a multiple of 4, which holds no whole byte:
      `the length is 1 more than a multiple of 4`;
   5. set bits past the data in the last character (RFC 4648 section
      3.5), at that character: `the last character has bits set past the
      data`. So `Zh==` is refused, and `Zg==` is the only encoding of `f`.
5. S1-19 adds two lenient decoders, for text from MIME bodies, PEM blocks,
   config files and hand-pasted keys:
   1. `decodeLenient(text: str) -> Bytes | Base64Error`, the standard
      alphabet;
   2. `decodeUrlLenient(text: str) -> Bytes | Base64Error`, the URL-safe
      alphabet.

   They skip white space (space, tab, line feed, form feed, carriage
   return) anywhere, and take the `=` padding or leave it out. They still
   refuse, with offsets into the original text: a character outside the
   alphabet; data after a `=`; padding that does not fill the last group
   to 4 characters (`YQ=`, `YQ===`); a data length 1 more than a multiple
   of 4; and set bits past the data, as item 4.5. Options are separate
   functions because a LightScript function takes no labeled arguments.
   `decode` and `decodeUrl` are unchanged and still accept only the
   canonical text.
6. S2-10 builds base64 into `Bytes` (docs/reference.md, "Bytes", item
   5): `b.base64()`, `b.base64Url()`, `Bytes.fromBase64(s)` and
   `Bytes.fromBase64Url(s)`, with `pad:` and `lenient: true` as labels,
   which a builtin can take. Each function of the package then became one
   of those calls, with the built-in `ParseError` turned into a
   `Base64Error` with the same `at` and `message`; its API, its messages
   and its own `package.lock` stayed the same until item 7 removed it.
   The work runs in runtime/bytes.lsc natively and in
   compiler/lsc/carried/jsgen-runtime-bytes.js on node.
   On a 4 MB value on an Apple M5 Pro (macOS, arm64; best of 5 runs, Nov
   4 2026), this package's calls ran 1.9 to 3.2 times as fast natively
   and 39 to 80 times as fast on node 24 as its LightScript code did:

   | Call | Native, before | Native, now | Node, before | Node, now |
   | --- | --- | --- | --- | --- |
   | `encode` | 9.0 ms | 2.8 ms | 831 ms | 10.4 ms |
   | `decode` | 16 ms | 6.9 ms | 767 ms | 15.6 ms |
   | `decodeLenient` (76-character lines) | 21 ms | 10.6 ms | 760 ms | 19.3 ms |

   tests/programs/s2-base64-reference.lsc keeps this
   package's LightScript decoders and encoders as the reference and holds
   the built-ins to them on a generated corpus, on both targets.
7. The release after 2026-11 removed the package, since each of its
   functions was one builtin call (docs/upgrading/2026-11.md, "Next
   release"). `import lsc/base64`, and a manifest dependency on a copy
   whose manifest names it `lsc/base64`, are errors that name each
   replacement (compiler/lsc/modules.lsc, `retiredPackages`). `lsc fix`
   still compiles the package's last text (compiler/lsc/fix_retired.lsc,
   `fxRetiredBase64`, the same as tests/fixtures/retired/base64.lsc), so
   that each call resolves, and
   rewrites it: `base64.encode(b)` to `b.base64()`, `encodeUrl` to
   `b.base64Url()`, `decode(s)` to `Bytes.fromBase64(s)`, `decodeUrl` to
   `Bytes.fromBase64Url(s)`, each `Lenient` form with `lenient: true`,
   and `base64.Base64Error` to `ParseError`; it drops the import and the
   root manifest's dependency, and asks for `lsc pkg lock`.

## Users

1. `lib/catalog_server`'s signed cursors used the package's `encodeUrl`
   and `decodeUrl`, and since lsc removed the package use `b.base64Url()`
   and `Bytes.fromBase64Url(s)`. Its private base64url had the same
   alphabet, no padding, and the same refusals (a 4n + 1 length, any `=`,
   set trailing bits), as `null`; it is gone.
2. `lib/jsonpath`'s jq `@base64` used the package's `encode`, and now
   `b.base64()`,
   which gives the same text as its private encoder did; that encoder is
   gone. `lib/http`'s WebSocket accept value and key check use
   `b.base64()` and `Bytes.fromBase64(s)`. `lsc fix` moved all three off
   the package.
3. jq's `@base64d` keeps its private decoder, unchanged: it is more
   lenient than `decode`, and than `decodeLenient`. It takes repeated
   padding (`YQ=====`), any length (a lone last character adds no byte),
   and set bits past the data, which both refuse, and missing padding
   (`YQ`), which `decode` refuses. Moving it to either would change what
   `@base64d` accepts.
4. Not moved: `tests/lsc_release_follower/fake_forge_hook.lsc` had its own
   standard decoder. It was a one-file test fixture with no `package.lsc`,
   deleted on Nov 10 2026 with the release follower's other tests
   (commit 0b5599719e0).

## Tests

`tests/l7_sha1_base64.rs` copies each test package out of its library,
locks it there, and runs it natively and on node, plain and under
`tests/golden_node.rs`'s poisoned prelude. Node's output must be native's,
byte for byte.

1. `lib/sha1/tests/main.lsc`: the empty message, `abc`, the 448-bit and
   896-bit messages (FIPS 180-2 appendix A), RFC 3174's test 4 (eight
   bytes repeated 80 times), one million `a`s, the padding edges at 55,
   56, 63, 64 and 65 bytes, and the three forms agreeing.
2. `tests/l7_sha1_base64/base64.lsc`, lib/base64's own tests until `lsc
   fix` moved them to the builtins, with the same output: RFC 4648
   section 10's vectors both ways in
   both alphabets, the four characters where the alphabets differ, every
   byte value round-tripped at the lengths RFC 4648 gives, each refusal
   above with its offset and message, and 1,034 probe inputs (each ASCII
   character in each place of a 4-character text, and some multi-byte
   text), each decoded or refused, never a crash. For the lenient
   decoders: the vectors with and without padding, MIME text wrapped at 76
   with CRLF, each refusal with its offset, and 2,048 probes through
   `decodeLenient` and `decodeUrlLenient`, never a crash.
3. The WebSocket accept value: key `dGhlIHNhbXBsZSBub25jZQ==` gives
   `s3pPLMBiTxaQ9kYGzzhZRbK+xOo=` (RFC 6455 section 1.3), and the key
   decodes to 16 bytes (section 4.2.1).
