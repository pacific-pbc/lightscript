---
kind: behaviour
fix: none
pr: 6233
---

# A listener's queue holds 4096 connections that no accept has taken, not 128, and `backlog: n` sets one listener's

From a spike on a proxy in front of a service (Nov 12 2026), at the
LightScript lead's request.

1. What changed. `listen.unix(path)` and `listen.tcp(port)` ask the
   system for a backlog of 4096, Linux's SOMAXCONN, where they asked for
   128 (runtime/streams.lsc, `defaultBacklog`). The system caps it at its
   own limit: `net.core.somaxconn` on Linux, 4096 by default since Linux
   5.4, and `kern.ipc.somaxconn` on macOS, 128 by default, so a macOS host
   left at its default sees no change. `listen.unix(path, backlog: n)`
   and `listen.tcp(port, backlog: n)` set one listener's, with `n` proven
   in 1..32767 (docs/reference.md, "Capabilities", item 6).
2. Why. A Go client, as Caddy's `reverse_proxy` is, dials a Unix socket
   without blocking, so a full queue fails its dial at once with EAGAIN,
   and Caddy answers its own client 502 with no retry. On a CI host, 500
   slow clients finishing their request heads together, through Caddy to
   a LightScript proxy on a Unix socket, got 2,928 of 5,014 requests
   502, each "dial unix ...: connect: resource temporarily unavailable".
   The server of a package registry and a notes server sit behind Caddy
   on Unix sockets.
3. What they see. A connect that the old queue refused, past 129 waiting
   connections on Linux, now waits in the queue until an accept takes it:
   a Unix connect that gave "I/O failed" (EAGAIN) connects, and a TCP
   connect that waited for its deadline, as Linux dropped its SYN,
   connects at once. On node, which accepts each connection itself, the
   runtime still holds at most 128 that no accept has taken.
4. Who it hits. A server whose clients come in bursts: fewer refusals. A
   test that fills a listener's queue on purpose, to make a peer that
   never answers, now needs thousands of connections to fill it:
   tests/bounded_waits/support.rs's `silent_peer` listens with
   `backlog: 1` now, and tests/node_net.rs's flood test lets native hold
   the whole flood. A search of the .lsc and .rs files of this
   repository and of local checkouts of four downstream projects (Nov
   12) finds no other code that counts on the queue's size.
5. What to do. Nothing in code. To fill a queue on purpose, or to keep
   one small, give its listener `backlog: n`.

## Behaviour change

`listen.unix(path)` and `listen.tcp(port)` listen with a backlog of
4096, capped at the system's own limit, where they asked for 128 (next
release), so on Linux a burst of more than 129 clients at once connects
rather than being refused. `backlog: n`, `n` in 1..32767, sets one
listener's. A program that filled a queue on purpose to make a silent
peer now gives its listener `backlog: n`.

Not loud: ☑️ how many connections wait in a listener's queue depends on
how many clients connect at once while the program runs, which no
compile error can see; a program that fills a queue on purpose names its
backlog with `backlog: n` (Nov 12, at the LightScript lead's request).
