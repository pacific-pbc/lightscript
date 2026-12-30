---
kind: behaviour
fix: none
pr: 30066
---

# Native TCP streams set TCP_NODELAY

1. What changed. Every TCP stream lsc's native runtime connects
   (`net.connect`) or a listener accepts (`listen.tcp`) has TCP_NODELAY
   set, on Linux and macOS, as Go does and node's http does. Unix sockets are unchanged.
2. What you notice. Small request and reply exchanges over TCP no longer
   stall about 40 ms each on Nagle's algorithm and the peer's delayed
   ACK: 200 round trips of two one-byte writes each way over loopback
   took 16.3 s before and under 50 ms after, measured on two different hosts.
3. What to do. Nothing. A program that writes many tiny pieces and wants
   fewer packets should buffer its writes into one.

## Behaviour change

Native TCP streams, connected or accepted, set TCP_NODELAY, so a small
write goes out at once rather than waiting on Nagle's algorithm; the
bytes a peer reads are the same, in the same order.

Not loud: ☑️ only packet timing changes, which no compile error can see
(the maintainers' call, Nov 27 2026).
