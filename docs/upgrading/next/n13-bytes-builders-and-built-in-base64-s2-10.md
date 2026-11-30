---
n: 13
kind: break
fix: none
pr: lsc/stdlib-bytes-more
---

# Bytes builders and built-in base64 (S2-10)

1. What changed. `Bytes()` is an empty value, `Bytes(xs)` copies a
   `List<uint8>`, and `Bytes(size: n, fill: x)` makes `n` bytes, each `x`
   or 0. `now b.pushUtf8(s)` appends a String's UTF-8 bytes, and
   `b.slice(from)` runs to the end. Base64 is built in:
   `b.base64()` and `b.base64Url()` give a `String`, and
   `Bytes.fromBase64(s)` and `Bytes.fromBase64Url(s)` give
   `Bytes | ParseError`, with `pad:` or `lenient: true` (`lsc doc bytes`).
   `lib/base64` keeps its API and its messages and now calls them: on a
   4 MB value on an Apple M5 Pro, its calls run 1.9 to 3.2 times as fast
   natively (`encode` 9.0 ms to 2.8 ms, `decode` 16 ms to 6.9 ms) and 39
   to 80 times as fast on node (`encode` 831 ms to 10.4 ms)
   (docs/l7-sha1-base64.md, item 6).
2. What they see.
   1. Beside a function of yours named `base64`, `base64Url` or
      `pushUtf8` that takes a `Bytes`, a method call of the name is an
      error, and lsc-89a37e35's `lsc migrate` writes the plain call (N4),
      a changing one too: beside
      `fn pushUtf8(mut out: Bytes, s: String)`, `now b.pushUtf8(s)`
      becomes `pushUtf8(mut b, s)`, which calls yours, as the release
      did. lib/url's and lsc2's own `fn pushUtf8(mut out, cp)` are called
      plainly and compile unchanged. A struct or function of yours named
      `Bytes` is an error, and `lsc fix` renames it `MyBytes`
      (docs/upgrading/next/builtin-names-reserved.md).
   2. A vendored `lib/base64` copied from this release needs a compiler
      that has the built-ins; an older pin says
      ``unknown method `base64` for `Bytes` ``. Its tree hash changed, so
      the locks that record it (lib/http, lib/jsonpath,
      lib/catalog_server and their tests here) were re-locked; its own
      `package.lock` did not change.
   3. Help lines: the list of `Bytes`'s methods under an unknown method
      names `base64`, `base64Url` and `pushUtf8`, and the help for an
      unknown `Bytes.x` function names the new constructors, as does a
      new help line under `Bytes(xs, size: n)`'s unexpected label. A
      test that compares lsc's own error text needs the new lines.
3. Who it hits. No consumer's code: a `git grep` on Nov 4 of the `.lsc`
   files of project F, project P, project Q, project N and project C's mirror
   at their HEADs found no `fn base64`, `fn base64Url`, `fn pushUtf8`,
   `.base64(`, `.base64Url(` or `.pushUtf8(`, and no `Bytes` of their
   own. Project C and project E vendor `lib/base64` (N15).
4. What to do. Copy `lib/base64` from the release together with the pin
   that has the built-ins, and `lsc pkg lock` each package that records
   it. A program can call the built-ins and drop the dependency:
   `base64.encode(b)` is `b.base64()` and `base64.decode(s)` is
   `Bytes.fromBase64(s)`, whose refusal is a `ParseError` with the same
   `at` and message. Later in this release lsc removes `lib/base64`
   altogether, and `lsc fix` makes these rewrites (N26).
