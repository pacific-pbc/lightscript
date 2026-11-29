---
kind: behaviour
fix: none
pr: 8537
---

# lsc/git: `decodeLoose` refuses a `max_bytes` below 0, and the writers name `gzip.zlib_limit` when it is what stops them

From the review follow-ups of the earlier loose-object change.

1. What changed.
   - `decodeLoose(loose, max_bytes)` with `max_bytes` below 0 gives an
     `InvalidError` naming it ("max_bytes is -1, below 0") at once.
     Before, a limit below -32 gave gzip's `InvalidError` for the limit
     plus 32 (so `-33` was named as `-1`), and one from -32 to -1 went on
     to refuse the object as a `ParseError` or a `TooLargeError`. Bytes
     that are not zlib data are a `ParseError`, as before.
   - `encodeLoose`'s `max_bytes` is kept to `gzip.zlib_limit`, the most
     `gzip.zlibWithin` makes, as well as to `object_limit`.
   - `encodeLoose` and `encodePack`, stopped by `gzip.zlib_limit` rather
     than by the caller's limit, give a `TooLargeError` that names
     `gzip.zlib_limit` ("entry 3's zlib data would be over the limit of
     ... bytes"), where before it named the caller's limit.
2. What they see. For a limit from -32 to -1, an `InvalidError` where
   there was a `ParseError` or a `TooLargeError`; for one below -32, the
   same `InvalidError` type with a message naming the limit itself; and
   another message for an output past `gzip.zlib_limit` (over 2 GiB). Each
   error type is still one the function's result names.
3. Who it hits. Code that matched these messages, or gave
   `decodeLoose` a negative limit. In our repositories lsc/git has no
   caller outside lib/git yet.
4. What to do. Nothing; check the error's type, not its message.

## Behaviour change

`decodeLoose` gives an `InvalidError` naming any `max_bytes` below 0 at
once (before, only one below -32 did, naming it plus 32), and
`encodeLoose` and `encodePack` name `gzip.zlib_limit` in their
`TooLargeError` when that limit, not the caller's, stopped them; and
`encodeLoose`'s limit is kept to `gzip.zlib_limit` (next release).

Not loud: ☑️ a negative limit and an output past 2 GiB are values at
run time, which no compile error can see; the result types are the same
(the earlier change's review follow-ups, Nov 14).
