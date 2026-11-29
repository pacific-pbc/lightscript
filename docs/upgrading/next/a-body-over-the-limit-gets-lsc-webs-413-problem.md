---
kind: behaviour
fix: none
pr: 26097
---

# lsc/web answers a body over the limit with a 413 problem; an app can word lsc/http's 413 itself

1. What changed.
   1. `http.RequestLimits` has a field `body_too_large`, an
      `http.BodyTooLarge` or null (the default). When set, a request whose
      body passes `body_bytes` (by its Content-Length, or as a chunked
      body's data arrives) gives a `RequestError` whose new `reply` field
      holds the app's answer, and `http.encodeRefusal` sends that in place
      of its plain-text 413, with `Connection: close`. Unset, lsc/http
      answers as before.
   2. `web.connection(s)` and `web.connectionWith(s, limits)`, with limits
      that set neither `refused` nor `body_too_large`, set
      `web.bodyTooLarge()`: a body over
      the limit is answered with an RFC 9457 problem,
      `application/problem+json`, code `content_too_large`, with the limit
      as `limit`. It was the plain-text 413 of lsc/http.
2. What they see. A client of an lsc/web server that sends 2 MiB under
   the default 1 MiB limit gets

   ```
   HTTP/1.1 413 Content Too Large
   Connection: close
   Content-Type: application/problem+json
   Content-Length: 155

   {"type":"about:blank","title":"Content Too Large","status":413,"detail":"the body is longer than 1048576 bytes","code":"content_too_large","limit":1048576}
   ```

   where it got `Content-Type: text/plain; charset=utf-8` and the line
   `the body is longer than 1048576 bytes`.
3. Who it hits. A client of an lsc/web server that reads a 413's body as
   text. In this repo, examples/web-notes serves through
   `web.connection`, besides lsc/web's own tests; a search of a downstream
   project finds no app on it.
4. What to do. Read the problem's `detail`, or branch on its `code`. A
   server that wants the old text sets `body_too_large` to its own
   `http.BodyTooLarge`.

## Behaviour change

An lsc/web connection answers a request body over `body_bytes` with a 413
`application/problem+json` problem (`content_too_large`, carrying
`limit`), not lsc/http's plain-text 413. Plain lsc/http is unchanged
unless `RequestLimits.body_too_large` is set.

Not loud: ☑️ it is a run-time answer to a client's request, which no
compile error can see.
