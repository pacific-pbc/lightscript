---
n: 16
kind: new
fix: none
pr: lsc/websocket-client
---

# A WebSocket client: `lsc/websocket`, and lsc/http's client side

On main. Nothing that compiled
stops compiling: every change is new API.

1. What changed. `lib/websocket` is new: `websocket.connect`, with
   `sendText`, `sendBinary`, `receive` and `close` on the `WebSocket` it
   gives, each with a deadline (docs/l6-http.md, "The WebSocket client").
   It declares `clock` and `random`. `lib/http` gains the pieces it runs:
   `webSocketRequest`, `webSocketAccepted`, `webSocketClientReader`,
   `webSocketClientReaderWith`, `webSocketMask`, and `Conn` with
   `plain(s)`. `WebSocketReader` gains a field, `masked`, and the
   server's reader keeps every check it had.
2. What they see. Nothing, through `import lsc/http`. A `WebSocketReader`
   literal would need `masked:`; none of the consumers writes one, since
   `webSocketReader()` and `webSocketReaderWith(n)` make it. A vendored
   copy of `lib/http`, with its lock, has a stale tree hash:
   `lsc pkg lock --check` names it.
3. Who it hits. Project C, which vendors `lib/http` (item 17). A downstream app's
   browser tool and its EA
   dispatcher, whose WebSocket framing is their own, keep working; each
   may move to `lsc/websocket`, or to `http.webSocketClientReaderWith(n)`
   and `http.webSocketMask(frame, random.bytes(4))` in place of
   `ClientFrames` and `maskedFrame`.
4. What to do. Re-copy `lib/http` and run `lsc pkg lock` where it is
   vendored. A package that uses the client depends on `lib/websocket`
   with `grant: [clock, random]`, and on `lib/http`.
