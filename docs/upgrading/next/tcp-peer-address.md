---
kind: break
fix: lsc fix
pr: 28930
---

# TCP streams expose their numeric peer as `TcpPeer`

`stream.peerAddress() -> TcpPeer | IoError` is a new non-waiting operation on
connected or accepted TCP streams, on native and Node. The result has `ip:
String` and `port: Port`; `peer.port.number` is its numeric port. Unix sockets,
files and pipes return `UnsupportedError`. A locally closed Stream returns
`ClosedError`; a native Stream transferred to a child does too. Node continues
to refuse Stream stdin transfer at compile time. TLS forwards the same peer
through `TlsStream.peerAddress()`. The existing Unix credential `peer()` is
unchanged.

#### What may stop compiling, and how to fix it

1. `TcpPeer` is now a reserved built-in type name. An own top-level struct,
   function or other item with that name is refused. Run `lsc fix`: it renames
   the item and its uses to `MyTcpPeer`, choosing an unused suffix if necessary.
   A type parameter named `TcpPeer` must be renamed manually.
2. An own function `peerAddress` taking a `Stream` may previously have been
   callable as `s.peerAddress()`. The Stream now has a built-in method with that
   name, so that method-style call is refused as ambiguous rather than silently
   changing its meaning. Run `lsc fix`: its `own-peer-address` rule writes
   `peerAddress(s)` to keep calling your function. To call the built-in method
   instead, rename your own function.
3. Programs without either name collision need no source changes. The new
   getter does not grant new capabilities or change existing `peer()` results.

The IP is numeric, never reverse DNS or an HTTP forwarded header. IPv6 text is
lowercase with the first longest zero run compressed. Mapped addresses keep
`::ffff:a.b.c.d`; compatible addresses use `::a.b.c.d`, except `::` and `::1`.
A nonzero numeric `%scope` suffix is included only for link-local unicast
fe80::/10; other scopes are omitted. Node normalizes an interface-name suffix
to the local numeric interface ID; if that interface disappeared, the getter
returns `IoError` rather than an invented identity. Scope IDs are host-local.

See [the reference](../../reference.md#handles).
