---
kind: behaviour
fix: none
pr: 7429
---

# resolv.conf's `options use-vc` has name lookups ask over TCP

From a downstream cloud project's build, for a chat app's "public web"
egress mode, with the LightScript lead's go (Nov 13 2026).

1. What changed. The runtime's own resolver (runtime/resolver.lsc), which
   `net.connect` and every lookup of a host name use in a native program
   on Linux and on arm64 macOS, now reads `use-vc` on an `options` line of
   /etc/resolv.conf, and `usevc`, the BSD resolver's word for it, which
   glibc does not read. With either, every DNS query goes over TCP from
   the first, to each `nameserver` in turn once, as glibc asks with
   RES_USEVC. It ignored the option before and asked over UDP first, over
   TCP only after a truncated answer, as it still does without the
   option.
2. Why. A name server that answers over TCP only, such as the forwarder
   in a container whose network is loopback alone, could not resolve
   a name for a LightScript program, though it could for a C program
   under glibc.
3. What they see. Only on a host whose /etc/resolv.conf has the option:
   each lookup opens a TCP connection to the name server, and a server
   that answers over UDP only, or not at all over TCP, no longer resolves
   names (the lookup gives `HostNotFoundError`, as a server that never
   answers does). A host without the option sees no change, and neither
   does a program built for node or js.
4. What to do. Nothing in code. A host that sets `use-vc` wants every
   lookup over TCP; one that does not should drop the option.

## Behaviour change

A host name's lookup in a native program, on Linux and on arm64 macOS,
asks every DNS query over TCP from the first when /etc/resolv.conf has
`options use-vc`, as glibc does, or `usevc`, the BSD resolver's word,
which glibc ignores; it ignored both and asked over UDP first (next
release). Without either, lookups are as before.

Not loud: ☑️ what /etc/resolv.conf says is a fact of the host a program
runs on, which no compile error can see; the change makes a LightScript
program honour the option as glibc does (Nov 13, with the LightScript
lead's go).
