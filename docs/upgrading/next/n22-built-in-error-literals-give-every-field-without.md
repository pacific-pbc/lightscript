---
n: 22
kind: break
fix: none
pr: lsc/shims-checker
---

# Built-in error literals give every field without a default

1. What changed. A `ParseError` literal gives `message` and `at`, a
   `Utf8Error` literal `message` and `validUpTo`, and a `FileInfo`
   literal `modifiedNs` with its other fields. The 2026-11 release gave
   a left-out one a made-up value: "parse error" and `at: 0`,
   `validUpTo: 0`, and (S2-01) `modifiedNs: 0`. Those values claimed
   that text stopped fitting at its first byte, or that a file changed
   in 1970. An `IoError` member's `path` (`null`), and `TimedOutError`'s
   and `CancelledError`'s message, keep their defaults: they say nothing
   false. `IoError`'s `kind` is gone:
   docs/upgrading/next/ioerror-is-a-family-of-members-timedout-and.md.
2. What they see:

   ```
   error: `ParseError` needs field `message`
     help: write `ParseError(message: m, at: i)`: why the text does not fit, and the byte offset where it stopped fitting
   ```

   and for a fake `FileInfo` of RC3's eight fields, "`FileInfo` needs
   field `modifiedNs`", whose help says to give the time the fake stands
   for, as `modified * 1000000000`.
3. Who it hits. No consumer: none writes a `ParseError(`, `Utf8Error(` or
   `FileInfo(` literal. lsc's own tests had five.
4. What to do. Give each field. `lsc fix` does not, since no value it
   could write would be true.
