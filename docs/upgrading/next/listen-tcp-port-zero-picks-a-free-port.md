---
kind: behaviour
fix: none
pr: 22252
---

# `listen.tcp(Port(0))` listens on a free port the system picks, and `l.port()` says which

1. What changed. `listen.tcp(Port(0))` compiles, and with a port
   computed as 0 too it listens on 127.0.0.1 on a free port the system
   picks. The new `l.port()` on a `Listener` gives that port, a `Port`
   (`Port(0)`, "no port", for a Unix listener and a closed one). Before, a literal
   `Port(0)` was a compile error, and a computed 0 gave
   `InvalidError("the TCP listener port must be between 1 and 65535")`
   (the port type design, the Nov 24
   amendment).
2. What they see. A computed port 0 that failed before now listens.
3. Who it hits. A program that passes a port computed as 0 to
   `listen.tcp` and relied on its `InvalidError`, as a check that a port
   was set. In this repo: lib/http/tests's `serve` and `load-serve`
   modes, whose `parsePort` gives `Port(0)` for bad text, now refuse a
   zero port themselves before listening; and
   tests/programs/listen-zero-port.lsc, which now shows the new
   behaviour. No other caller in lib/, tools/ or tests/ can pass 0.
4. What to do. Check a port that must be set yourself, as
   `if port.number == 0:`, before the call. A test that drew a random
   port and retried on a failed bind can listen on `Port(0)` and read
   `l.port()`.

## Behaviour change

`listen.tcp` with a port computed as 0 listens on a free port the system
picks, which `l.port()` gives, where it gave `InvalidError("the TCP
listener port must be between 1 and 65535")`.

Not loud: ☑️ the port is known only when the program runs, so no compile
error can catch it; the call that failed now succeeds, and only a program
that used that failure as a check sees a change (for the language team lead's ask, Nov 24, pending its one independent review).
