---
kind: behaviour
fix: none
pr: 40406
---

# A chunk past the body limit is refused at its size line

1. What changed. lsc/http's request body reader checks a chunked body
   against `RequestLimits.body_bytes` at each chunk-size line: the bytes
   read so far plus the chunk announced. Past the limit it refuses with
   413 at once, before any of that chunk's data is read. Before, it
   counted only the data read, so a request that announced a chunk over
   the limit and then sent nothing waited for the data: until the
   per-read timeout, or lsc/web's 408 at its 10 s request deadline.
2. What they see. Such a client gets `413 Content Too Large` at once in
   place of a timeout or a 408. A `BodyTooLarge` hook's `length` for a
   chunked body is now the bytes read plus the rest of the chunk
   announced, not the bytes read alone.
3. Who it hits. Every server that reads requests through lsc/http or
   lsc/web and takes chunked bodies.
4. What to do. Nothing; a test that pinned the timeout or the 408 for an
   announced chunk over the limit now sees the 413.

## Behaviour change

A chunked request body is refused with 413 at the chunk-size line that
takes it past `body_bytes`, before that chunk's data, not when its data
arrives.

Not loud: ☑️ it is a run-time answer to a peer's bytes, which no compile
error can catch.
