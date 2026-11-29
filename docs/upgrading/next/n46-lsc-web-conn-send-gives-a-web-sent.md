---
n: 46
kind: break
fix: none
pr: 950
---

# `lsc/web`: `conn.send` gives a `web.Sent`, and a 204 or 304 with a body goes out without it

1. What changed. A handler's 204 with a body was never sent:
   `http.encodeResponse` refuses it, and lsc/web turned the reply into a
   bare 500 after the handler had run (a chat app, Nov 5). Now:
   1. `http.encodeAnswer(method, status, reason, headers, body)` (new)
      sends what `encodeResponse` refuses whole, without the body of a
      1xx, 204 or 304 and the `Content-Length` of a 1xx or 204, and names
      each in `ResponseBytes.dropped`. `encodeResponse` is unchanged.
   2. `now conn.send(req, reply)` gives `web.Sent | IoError`, not
      `null | IoError`. `Sent.dropped` says what the reply went without,
      that a 500 went in place of a reply lib/http refused, or that the
      connection was closed and nothing was sent; it is `""` when
      nothing was left out.
   3. `web.encodeReply(reply, head_only, keep_alive) -> Bytes` is
      `web.encodeReply(reply, method, keep_alive) -> http.ResponseBytes`.
2. What they see. Code that returns `send`'s result as `null | IoError`,
   or calls `encodeReply` with a `bool`, stops compiling with a type
   error. Two forms compile unchanged and behave differently (item 22
   under "Behaviour changes that compile unchanged"): `sent == null` is
   now false even after a send that worked, so test `sent is IoError`
   instead; and code that only tests `is IoError` sends the 204 without
   its body.
3. Who it hits. lsc/web is new on main (Nov 5): no consumer uses it
   yet.
4. What to do. Log `dropped`, as examples/web-notes does:

   ```
   sent = now conn.send(req, reply)
   if sent is IoError:
     log.err("send: " + sent.message)
   elif sent.dropped != "":
     log.err(f'${req.method} ${req.path}: ${sent.dropped}')
   ```
