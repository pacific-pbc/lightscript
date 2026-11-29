---
kind: behaviour
fix: none
pr: 35384
---

# lsc/web answers every request lsc/http refuses with an RFC 9457 problem; an app's own `refused` words its 413 too

1. What changed.
   1. `web.connection(s)` and `web.connectionWith(s, limits)`, with limits
      that set no `refused`, set `web.requestRefused()`: every request
      lsc/http's `readRequest` refuses is answered with an RFC 9457
      problem, `application/problem+json`, with lsc/http's message as
      `detail` and a `code` (`web.refusedCode(status)`): 400
      `malformed_request`, 414 `uri_too_long`, 417 `expectation_failed`,
      431 `header_fields_too_large`, 501 `not_implemented`, 505
      `http_version_not_supported`. It was lsc/http's plain text. The 413
      for a body stays `web.bodyTooLarge()`'s `content_too_large`, with
      `limit`.
   2. With limits that set `refused` but no `body_too_large`, lsc/web no
      longer fills `body_too_large` with `web.bodyTooLarge()`: a body over
      the limit is answered in the app's `refused` words, as lsc/http
      gives it. It was lsc/web's 413 problem.
2. What they see. A client of an lsc/web server that sends
   `NOT HTTP\r\n\r\n` gets

   ```
   HTTP/1.1 400 Bad Request
   Connection: close
   Content-Type: application/problem+json
   Content-Length: 118

   {"type":"about:blank","title":"Bad Request","status":400,"detail":"malformed request line","code":"malformed_request"}
   ```

   where it got `Content-Type: text/plain; charset=utf-8` and the line
   `malformed request line`.
3. Who it hits.
   1. A client of an lsc/web server that reads the body of a 400, 414,
      417, 431, 501 or 505 as text. A server that sets its own `refused`
      hook keeps its bytes.
   2. An app that sets `refused` but not `body_too_large`: its 413 is now
      in its own words.
4. What to do. Read the problem's `detail`, or branch on its `code`. A
   server that wants the old text sets `refused` to its own
   `http.Refused` (one that answers `http.Refusal(status: status,
   headers: [Content-Type: text/plain; charset=utf-8], body: message +
   "\n")` writes lsc/http's bytes). An app that set `refused` alone and
   wants lsc/web's 413 problem back sets `body_too_large:
   web.bodyTooLarge()` too.

## Behaviour change

An lsc/web connection whose limits set no `refused` answers every request
lsc/http refuses (a malformed head 400, a long request line 414 or head
431, 417, 501, 505) with an `application/problem+json` problem carrying a
`code`, not lsc/http's plain text. Limits that set `refused` alone now
answer a body over `body_bytes` in the app's words, not lsc/web's 413
problem. Plain lsc/http is unchanged.

Not loud: ☑️ both are run-time answers to a client's request, which no
compile error can see.
