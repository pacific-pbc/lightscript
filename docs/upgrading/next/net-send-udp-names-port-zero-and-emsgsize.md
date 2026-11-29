---
kind: behaviour
fix: none
pr: 7401
---

# `net.sendUdp` refuses a computed port 0 and names a datagram the system refuses as too long, each with an `InvalidError`

1. What changed. Two cases now give an `InvalidError`:
   1. A port computed as 0 gives `InvalidError("the UDP port must be
      between 1 and 65535")` before any lookup. Before, the call went on:
      on Linux a resolvable host's send to port 0 succeeded (returned
      `null`, with nothing listening; measured with main's lsc 5136c000
      on Nov 14 for 127.0.0.1, ::1 and `localhost`), and a name that
      does not resolve gave `HostNotFoundError`.
   2. A datagram no address took, which at least one address refused
      as too long (EMSGSIZE, as macOS gives past
      `net.inet.udp.maxdgram`, 9,216 bytes by default), gives
      `InvalidError("UDP datagram is N bytes, too long for this system or
      its route (EMSGSIZE)")`, whatever the other addresses said. Before,
      it gave the last address's error, of whatever type: an
      `UnreachableError` when a later address had no route, or an
      `OtherIoError` "I/O failed" when the last address gave EMSGSIZE.
2. What they see. A computed port 0 that sent before now fails, with
   `InvalidError`. The too-long failure still fails, now with
   `InvalidError` and its message, where its type depended on the last
   address (`UnreachableError`, `OtherIoError` and the like).
3. Who it hits. A program that sends to a port computed as 0 (it sent
   nothing anyone could read, so the new error shows a bug), and one that
   handles the too-long failure by its type (an `is UnreachableError` or
   `is OtherIoError` branch no longer catches it) or compares its
   message. `net.sendUdp` landed on Nov 13, hours before this.
4. What to do. Give a port from 1 to 65535. Where code handles these
   failures by type, add an `is InvalidError` branch beside whichever
   branches handled them before, or match `IoError` for any failure;
   where it compares the message, match on `InvalidError` rather than
   the text.

## Behaviour change

`net.sendUdp` gives `InvalidError` for a port computed as 0, before any
lookup, where on Linux a send to a resolvable host succeeded and an
unresolvable name gave `HostNotFoundError`; and for a datagram no address
took that any address refused as too long (EMSGSIZE), with a message that
names it, where it gave the last address's error, such as
`UnreachableError` or an `OtherIoError` "I/O failed".

Not loud: ☑️ the port and the length are known only when the program
runs, so no compile error can catch them (a literal `Port(0)` in the call
is one already); a send to port 0 reached no listener, so the new failure
reports what was already a bug, and the too-long call still fails, with
only its type and message changed (the maintainers' call, Nov 14).
