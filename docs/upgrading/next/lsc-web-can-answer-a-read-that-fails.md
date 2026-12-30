---
kind: new
fix: none
pr: 40450
---

# An lsc/web connection can answer a read that times out or fails

1. What's new. `web.Connection` has a field `read_failed`, a
   `web.ReadFailed` or null (the default), and `web.connectionWith`
   takes it as `read_failed:`. When a read of a request fails in
   `next` (lsc/http's `read_timeout_ms` passes, or the read errs, as on
   a reset), `next` calls its `reply(failure)` with a `web.ReadFailure`
   (`timed_out`, `message`, `started`: whether bytes of the request had
   arrived) and writes the
   `http.Refusal` it gives as it writes a refusal, framed and with
   `Connection: close`, within `write_timeout_ms`; then it closes the
   connection. `conn.ended` then ends `; answered <status>`, or
   `; answer <status> not written: <message>` when the write failed.
   A request not whole by `request_timeout_ms` (or by the body's
   `body_timeout_ms`) goes to `read_failed` too, with `failure.deadline`
   true; null then closes with nothing written.
2. What stays. Without `read_failed`, `next` closes a failed read with
   nothing written, as before, and a request not whole by
   `request_timeout_ms` gets lsc/web's 408 `request_timeout` problem. A
   `read_failed` that wants that problem for a deadline gives
   `web.requestRefused().reply(408, failure.message)`.
3. What to do. Nothing. A server that answered its read timeouts itself
   (a JSON API's `408 {"error":"timeout"}`) sets a `read_failed` that gives
   that reply when `failure.timed_out` (docs/l10-web.md, "The
   connection loop").
