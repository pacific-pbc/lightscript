---
kind: behaviour
fix: none
pr: 40368
---

# lsc/web answers 408 to a request that takes over 10 s to arrive

1. What changed. `Connection.next` now bounds the whole request, its
   request line, headers and body, by `request_timeout_ms` from the
   request's first byte: 10000 by default, set with
   `web.connectionWith(s, limits, request_timeout_ms: t)`, or null for no
   bound. Past it, `next` answers 408 (`request_timeout`, an RFC 9457
   problem as lsc/web's other refusals are, or the app's own `refused`
   answer), closes the connection and gives null, with `conn.ended`
   `refused: 408 ...`. Before, only lsc/http's per-read
   `read_timeout_ms` (30 s) applied, so a client sending a byte every few
   seconds held the connection's task for as long as it liked. The wait
   for a request's first byte, as on an idle kept-alive connection, is
   still the per-read timeout's, and still ends with no 408. After the
   first byte, each read waits for `read_timeout_ms` or the time left,
   whichever is less.
2. What they see. A client whose request takes over 10 s to arrive, such
   as a large upload on a slow link, gets a 408 and a closed connection.
3. Who it hits. A program whose call of `next` holds `clock` (lsc/web
   declares it optional, so an app that imports lsc/web directly passes
   its own). Where `clock` is absent, `next` reads as before.
4. What to do. A server that takes large uploads over slow links sets
   `request_timeout_ms` to what its largest body needs, or null.

## Behaviour change

An lsc/web connection whose caller holds `clock` answers 408
and closes when a request has not arrived whole 10 s (by default) after
its first byte; before, only each read was bounded.

Not loud: ☑️ it is a run-time deadline on a peer's bytes, which no
compile error can catch.
