---
kind: break
fix: none
pr: 7401
---

# `net.sendUdp` refuses port 0: a literal `Port(0)` does not compile

1. What changed. `net.sendUdp(host, Port(0), data)`, with the port
   written as a literal, is a compile error: "`net.sendUdp` cannot send to
   port 0". No datagram can go to port 0. A port computed as 0 fails when
   it runs (docs/upgrading/next/net-send-udp-names-port-zero-and-emsgsize.md).
2. What they see. The error, with the help line "give the listener's
   port, as in `Port(8125)` for a DogStatsD agent".
3. Who it hits. A program that sends to port 0, which no listener can
   have. `net.sendUdp` landed on Nov 13, hours before this.
4. What to do. Write the port the listener has. `lsc fix` cannot know it.
