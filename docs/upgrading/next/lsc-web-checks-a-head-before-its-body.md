---
kind: new
fix: none
pr: 40470
---

# An lsc/web connection can check a request's head before its body, and bound the body's time

1. What's new.
   1. `web.Connection` has a field `head_gate`, a `web.HeadGate` or
      null (the default), and `web.connectionWith` takes it as
      `head_gate:`. `next` calls its `check(head)` with each request's
      `http.RequestHead` once the head is read and before any body byte
      is. A `web.HeadAnswer(reply, reason:, linger:)` answers the request
      from its head: `next` writes `reply` as `send` would, with
      `Connection: close` and `reason` as the status line's reason phrase
      ("" for the status's own), reads no body byte, sends no
      `100 Continue`, and closes, lingering as after a 413 when `linger`
      (the default). A `web.HeadAdmit(body_bytes:, body_timeout_ms:)` lets
      the request go on with its own body limit and body deadline; null
      lets it go on as before. `100 Continue` goes out only after the
      check lets the request go on. `conn.ended` after an answer from the
      head is `answered from the head: <status>`, with `; dropped: <why>`
      when the wire went without something of the answer (as `send`'s
      `Sent.dropped` says; an answer lsc/http refuses to write goes out
      as its plain 500).
   2. `web.Connection` has a field `body_timeout_ms`, an int or null (the
      default), and `web.connectionWith` takes it as `body_timeout_ms:`:
      the time a request's whole body may take from the end of its head,
      however slowly its reads trickle. When set it replaces
      `request_timeout_ms` for the body. Past it `next` answers 408, or
      with the connection's `read_failed` reply, and closes. It needs
      `clock`, as `request_timeout_ms` does.
   3. `web.ReadFailure` has a field `deadline`, true when
      `request_timeout_ms` or `body_timeout_ms` passed.
2. What stays. With neither set, `next` reads and answers every request
   byte for byte as before (lib/web/deadline/test_head_gate_null.lsc).
3. What to do. Nothing. A server that read the head itself to refuse a
   request before its body, pick a body limit per route, or bound a
   body's time, can move that into a `HeadGate` and `body_timeout_ms`
   (docs/l10-web.md, "The connection loop").
