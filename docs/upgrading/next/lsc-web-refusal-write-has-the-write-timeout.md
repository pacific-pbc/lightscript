---
kind: behaviour
fix: none
pr: 40363
---

# lsc/web writes a refusal within the connection's `write_timeout_ms`

1. What changed. `Connection.next` answers a request that lsc/http refuses
   (a malformed head, a body over the limit) before it closes the
   connection. With a `write_timeout_ms` (`web.connectionWith(s, limits,
   write_timeout_ms: t)`), that write now waits at most `t` ms, as `send`
   and a stream's writes do. Before, it had no deadline. The refusal's
   bytes are unchanged, and with no `write_timeout_ms` (the default) the
   write still waits as long as the client takes.
2. What they see. A client that sends a refused request and doesn't read
   the answer (or reads it slower than its size over `t`) gets the
   connection closed after `t` ms, with only part of the refusal. Before,
   the server's task waited on it for as long as the client held the
   socket open.
3. Who it hits. A server that sets `write_timeout_ms` and refuses with a
   body bigger than the socket's buffers, through its own `refused` or
   `body_too_large`, to a client that reads it slowly. lsc/web's own
   problems are a few hundred bytes, which fit in the buffers.
4. What to do. Nothing. A server whose refusals are large chooses its
   `write_timeout_ms` for them as for its replies.

## Behaviour change

An lsc/web connection with a `write_timeout_ms` writes a refusal of a
request lsc/http refuses within that deadline, as it writes replies, and
closes the connection when it passes; before, that write had no deadline.

Not loud: ☑️ it is a run-time deadline on a write to a peer, which no
compile error can catch.
