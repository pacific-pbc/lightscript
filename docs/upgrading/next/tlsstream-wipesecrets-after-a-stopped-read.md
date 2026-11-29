---
kind: new
fix: none
pr: 27468
---

# `t.wipeSecrets()` zeroes a TLS stream's keys after a stopped read or write

From a follow-up of the TLS stream work.

1. What changed. lsc/tls_client's `TlsStream` has a new method,
   `t.wipeSecrets()`. It closes the stream as `t.close()` does, so later
   reads and writes, and one waiting in another task, fail with
   `ClosedError`; then it zeroes every secret the connection's `Keys`
   holds, when `connect` was given one. lsc/https's `connect` gives its
   stream a `Keys`, so a stream from `https.connect` always has one.
2. Why. A task that `within` or a cancel stops in a `read` or `write`
   runs none of its own code after the wait it stopped at. It held a
   direction's state, the traffic keys in it, out of the stream's
   channel, so `t.close()` can't reach them. Before, a caller of
   `https.connect` that kept the stream had no way to zero them.
3. Who it hits. Code that names no `wipeSecrets` compiles and runs as
   before. A program with its own function `wipeSecrets` that takes a
   `TlsStream` and calls it as `t.wipeSecrets()` should call it as
   `wipeSecrets(t)`, or rename it, so the call says which it means.
4. What to do. After a `read` or `write` on a stream from
   `https.connect` that `within` stopped, call `t.wipeSecrets()` once
   you are done with the connection.
