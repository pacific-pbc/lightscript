---
kind: behaviour
fix: none
pr: 40447
---

# lsc/web closes a connection after a 413 with a lingering close

1. What changed. After `conn.next()` writes a 413 (a body over
   `body_bytes`), it no longer closes the socket at once. It shuts the
   write side, reads and throws away what the client still sends until
   the client closes or is quiet for 250 ms, for at most 2 s where the
   caller holds `clock` (8 such reads without it) and 1 MiB, then closes.
   Other refusals (a 400, a 408 and the rest), and a 413 whose write
   failed or timed out, close at once, as before.
2. What they see. A client still uploading a body the server refused
   reads the 413 and then the end of the connection, where it could get a
   connection reset and no 413. `conn.next()` can now take up to about
   2 s longer to give null after a 413; replies sent with `send`
   and `stream`, and kept-alive connections, are unchanged.
3. Who it hits. A server that serves one connection at a time, as the
   first example in docs/l10-web.md does, now waits up to 2 s after each
   413 before it accepts the next; also a server whose
   connection loop times `next` after a 413, or a test that expects
   the socket closed with the client's bytes unread.
4. What to do. Nothing, in most programs: run each connection in its own
   task, as a server does, so the drain holds only that connection.

## Behaviour change

An lsc/web connection's close after a 413 lingers for up to 2 s and
1 MiB so the client reads the 413 instead of a TCP reset.

Not loud: ☑️ it is run-time timing of a close, which no compile error can
see.
