---
kind: behaviour
fix: none
pr: 9183
---

# lib/http sends a 205 with `Content-Length: 0` and refuses one with a body; on node, a socket write the peer refused is a `ClosedError`

From the review follow-ups of an earlier change (lib/http's response writer).

1. What changed.
   1. `http.encodeResponse` refuses a 205 (Reset Content) with a body of
      one byte or more, and sends a 205 with `Content-Length: 0` (RFC 9110
      section 15.3.6: a 205 has no content). `http.encodeAnswer` drops a
      205's body, and a Content-Length other than 0, and names them in
      `dropped`, as it does for a 204 or 304, and `http.responseWriter`
      refuses a 205, as it refuses a 204.
   2. On `--target node`, a socket write that fails because its socket
      failed gives the socket's error: a `ClosedError` when the peer has
      gone ("I/O failed: broken pipe (EPIPE)", or the socket's own error,
      such as ECONNRESET), as native does, and a `TimedOutError` for
      ETIMEDOUT. It gave a plain `IoError` with the bare message "I/O
      failed" where node reported a stream error with no error number, or
      cancelled a pending write (ECANCELED). A write pending when the
      program closes the stream itself still gives the plain "I/O failed",
      as on native.
   3. `http.reasonPhrase(205)` is "Reset Content"; it was "". So
      `http.problem(205)`'s title carries it, and an lsc/web 205 reply's
      status line is `HTTP/1.1 205 Reset Content`, where it had an empty
      reason phrase.
2. What they see. `http.encodeResponse(205, "Reset Content", [], "x".bytes())`
   is an `HttpError`, "a 205 response has no content, but this one has 1
   byte; pass null"; with `null` it gives
   `HTTP/1.1 205 Reset Content\r\nContent-Length: 0\r\n\r\n`. On node,
   `e is ClosedError` holds for such a failed write.
3. Who it hits. A server that sends a 205 with a body: a search of this
   repo finds none. A node program that compared a failed socket write's
   message with "I/O failed": lib/http's load test did, and now asks for a
   `ClosedError`. An lsc/web handler whose 205 reply has a body:
   `conn.send` sends it without the body, and `web.Sent`'s `dropped` says
   so. A program that tested `http.reasonPhrase(205) == ""` to choose its
   own phrase: it now gets "Reset Content".
4. What to do. Send a 205 with `null`. Test a hang-up with
   `e is ClosedError` on both backends.

## Behaviour change

`http.encodeResponse` refuses a 205 with a body and sends a 205 with
`Content-Length: 0`; `encodeAnswer` drops a 205's body and a
Content-Length other than 0, and `responseWriter` refuses a 205 (next
release). `http.reasonPhrase(205)` is "Reset Content", not "". On
node, a socket write the peer refused is a `ClosedError`, as on native,
not a bare `IoError`. A pending write cancelled by another socket error
gives that error.

Not loud: ☑️ each is a run-time answer to a status or a peer, which no
compile error can see.
