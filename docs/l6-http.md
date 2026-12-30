# L6: the `lsc/http` package

An HTTP/1.1 client for one request per connection, with the response body
read as it arrives, and a server-sent-events parser. It is written in
LightScript, in `lib/http/`. Its first user is an agent harness, which talks
plain HTTP to a model proxy on 127.0.0.1; the proxy ends TLS toward the
model API. The package also has a server's side (see "The
server side" below): a request reader, a response writer and the WebSocket
opening handshake, for a chat app's host layer. A WebSocket client sits on
both, in the package `lsc/websocket` (see "The WebSocket client" below).

## Scope

1. The package: `lib/http/package.lsc`, name `lsc/http`, version `0.2.0`,
   no capability. Code imports it as `http`, with
   `Dep(name: "http", path: ...)`. Every function works on bytes, or on a
   `Stream` the caller already holds: the caller connects or accepts. A
   package that declares a capability can be used only by code that holds
   it (a grant must cover the dependency's capabilities, and a package must
   use what it declares), so with `net` here a server-only program or a
   node library could not use the package at all. Until the server side was added the
   package held `net` for `http.open`, which connected; the caller now
   writes those two lines (see "A streaming call"). The package depends on
   `lib/sha1`, for the WebSocket accept value, which takes no capability;
   the value's base64 is built in (`b.base64()`). Until lsc removed
   lib/base64 it depended on that too. `http.Conn` is a connection as an interface, for
   clients that run over a `Stream` or over TLS ("The WebSocket client",
   item 1.5). Since L8 part 9 (docs/l8-tls.md) the client's
   `send`, `readResponse`, `responseFrom` and `writeRequest` take
   `Stream | Conn`, so a TLS connection passes as `t as http.Conn` and a
   program that passes a `Stream` compiles and runs as before; `Body`
   keeps either in its `stream` field. Over a `Conn`, a read that gives
   `null` is a clean end and an `IoError` a cut, so a TLS connection cut
   without close_notify never ends a body that only the close would end.
   The server side still takes a `Stream`.
2. Requests.
   1. `http.request(method, host, path) -> Request` gives a request with no
      headers and no body. `req.header(name, value)` and `req.withBody(bytes)`
      give copies with one more header, or with a body.
      `req.withReadTimeout(ms)` gives a copy whose response gives
      `IoError("timed out")` when the server sends nothing for `ms`
      milliseconds, while the head comes or between two body pieces.
      By default a read waits as long as the server. It
      bounds each read, not the whole head: item 3.6.
   2. The writer adds `Host: <host>` first when the caller gave no `Host`,
      `Content-Length` for a body when the caller gave none, and
      `Connection: close` when the caller gave no `Connection`. A body of
      `null` sends no `Content-Length`; an empty `Bytes` sends
      `Content-Length: 0`. A caller's `Content-Length` must match the body.
   3. Refused, as `HttpError` values:
      1. a method or header name that is not a token;
      2. a target that is empty or holds a space, a control character or a
         non-ASCII byte;
      3. a host or header value with a control character other than a tab,
         so no CR or LF can split the head;
      4. a second `Host` header;
      5. a caller's `Content-Length` on a request with no body, one that
         disagrees with the body, or a second one, so the server never
         waits for bytes that the client does not send;
      6. a `Transfer-Encoding` header.
   4. `http.encodeRequest(req) -> Bytes | HttpError` gives the bytes;
      `http.writeRequest(s, req)` writes them.
3. Responses.
   1. `http.readResponse(s, method) -> Response | HttpError | IoError` reads
      the status line and the headers. `http.send(s, req)` writes the
      request and then reads the response; on an error it closes the
      connection. `http.authority(host, port: Port)` gives the `Host` value
      for a connection: `"127.0.0.1:8080"`, or `"[::1]:8080"` for an IPv6
      address.
   2. `Response` has `version` (`"HTTP/1.1"` or `"HTTP/1.0"`), `status`,
      `reason` (possibly `""`), `headers` and `body`.
   3. `headers.get(name)` gives the first value or `null`,
      `headers.values(name)` every value in order, and `headers.has(name)`
      whether one exists. Names compare without ASCII case; `headers.list`
      keeps every line as it came. Values are trimmed of spaces and tabs; an
      obs-fold continuation line joins its value with one space. Bytes that
      are not UTF-8 become U+FFFD.
   4. Interim 1xx responses other than 101 are read and skipped (RFC 9110
      section 15.2), so a `103 Early Hints` before the answer is harmless.
      A response may send at most 8; the ninth is an `HttpError`, "the
      response has more than 8 interim heads", so a server that sends
      `100 Continue` without end cannot hold the call. A 101 is a final
      head, not an interim one: `readResponse` gives it, with no body.
   5. A line of the head ends with CRLF or a bare LF (RFC 9112 section 2.2).
      The head may take 1 MiB: the status line, the headers and the blank
      line. The interim heads share that 1 MiB with the final head: their
      bytes and its bytes together past it are an `HttpError`, "the
      response heads, interim ones included, are longer than 1 MiB". The
      parser checks it as bytes arrive. Both limits hold: 8 interim heads,
      and 1 MiB in all.
   6. A read timeout bounds each read, not the head. A server that sends a
      byte of its head every second passes every read of a 30-second
      timeout, and so does one that sends a `100 Continue` every second, up
      to item 4's cap. lsc/http holds no capability, so it has no clock. A
      deadline for the whole head is the caller's, which holds `clock`, as
      on the server side ("The server side", item 2.2). The response parser
      makes it a loop. `http.responseParser()` reads the heads of one
      response from bytes in any pieces, with no I/O:
      `parser.feed(bytes) -> Head | null | HttpError` skips the interim
      heads, under item 4's cap and item 5's limit, and gives the final
      head, a 101 included; `parser.rest` then holds the bytes after it. A
      feed after the final head, or after an error, is an `HttpError`.
      `http.responseFrom(s, head, rest, method, timeout_ms) -> Response |
      HttpError` makes the `Response`, each read of its body bounded by
      `timeout_ms` when it is not `null`. `readResponse` makes its own
      response there too, so the two make the same checks (item 4):

      ```
      // The response to a request written on `s`, its head within `ms`
      // milliseconds in all, however the server spaces its bytes and its
      // interim heads: a `TimedOutError` past the deadline,
      // as a read's own timeout gives. Each read of the body then waits at
      // most `ms`.
      fn responseWithin[clock](s: Stream, method: str, ms: int) -> http.Response | http.HttpError | IoError:
        deadline = clock.monoNs().add(ms.mul(1000000, saturate), saturate)
        mut parser = http.responseParser()
        while true:
          // In nanoseconds, and each read's milliseconds rounded up: whole
          // milliseconds rounded down stop the head at 299.x ms of 300.
          left_ns = deadline.sub(clock.monoNs(), saturate)
          if left_ns <= 0: return IoError(message: "timed out", kind: "timedOut")
          left = (left_ns.sub(1, saturate) / 1000000).add(1, saturate)
          chunk <= s.read(max: 65536, timeout_ms: left)
          if chunk is IoError: return chunk
          if chunk is null:
            return http.HttpError(message: "the connection closed before the response head ended")
          got = now parser.feed(chunk)
          if got is http.HttpError: return got
          if got is http.Head: return http.responseFrom(s, got, parser.rest, method, ms)
        IoError(message: "timed out", kind: "timedOut")
      ```

      The caller writes the request first, with `http.writeRequest(s, req)`,
      and closes `s` on an error, as `send` does. A deadline for the body
      is the caller's too: `http.bodyDecoder(head, method)` decodes it from
      the caller's reads, in the same loop. After a 101, keep `got` and
      `parser.rest` and leave `responseFrom` out: its body is empty, and the
      bytes after the head belong to the new protocol.
4. Bodies (RFC 9112 section 6.3).
   1. No body for a response to `HEAD`, or for 1xx, 204 and 304.
   2. Chunked when `Transfer-Encoding` is `chunked`, whatever
      `Content-Length` says. Chunk extensions are ignored; trailer lines are
      read and dropped. A chunk-size line may take 4096 bytes; the trailers
      1 MiB. Any other transfer coding, or `chunked` twice, is an
      `HttpError`: no `TE` header is sent, so a server should use none.
   3. Else `Content-Length` bytes. Repeats of one value, as a list or as
      lines, are accepted; values that disagree, or that are not digits, are
      an `HttpError`. The client drops the bytes after the body; the
      decoder keeps them in `decoder.leftover()`, where a server finds the
      next request.
   4. Else until the server closes the connection.
   5. `body.read() -> Bytes | null | HttpError | IoError` gives the next
      nonempty piece, at most 64 KiB, as soon as the connection has it;
      `null` at the end. `for piece in response.body:` reads the same pieces,
      and `body.readAll()` the rest at once. The connection closes at the
      end, at an error, or at `now body.close()`.
   6. A body that ends early is an `HttpError`: "the connection closed after
      10 of 20 body bytes", or "the connection closed inside a chunked body".
5. Server-sent events, by the WHATWG EventSource rules ("Parsing an event
   stream" in the HTML standard).
   1. `http.events(response.body) -> EventReader`;
      `for item in http.events(response.body):` gives each `Event`, or one
      error that ends the stream.
   2. An `Event` has `event` (the `event:` field, or `"message"`), `data`
      (the `data:` lines joined with "\n"), `id` (the last event ID so far)
      and `retry` (the last `retry:` value so far, or `null`).
   3. A line ends with CR, LF or CRLF; a CRLF split across two reads counts
      once. One space after the colon is removed. A line that starts with
      `:` is a comment. `retry:` takes digits only; an `id:` value with a NUL
      is ignored. A blank line dispatches; a block with no `data:` line
      dispatches nothing. A leading byte order mark is dropped. A block
      that the stream ends before its blank line is dropped.
   4. An event may hold 16 MiB while it builds: its partial line, its data
      and its type. Past it, the reader gives "an event is longer than N
      bytes" and closes the connection, rather than grow a buffer until the
      memory budget stops the process. `http.events(body).withLimit(n)`
      sets another limit.
      The reader checks the limit after each read, so the buffer may pass it
      by one read, at most 64 KiB, before the error.
   5. `reader.lastId()` and `reader.retry()` give what a reconnection
      needs; the package does not reconnect.
6. Every parser takes bytes in any pieces: a status line, a header, a
   chunk-size line or an event line may be split across any two reads.
   `http.headParser()`, `http.responseParser()` (item 3.6),
   `http.bodyDecoder(head, method)` and `http.sseParser()` are the parsers
   without I/O; each has a `feed(mut self, data: Bytes)` method.
7. Not in scope for the client: HTTP/2, a connection pool, redirects,
   keep-alive reuse across requests, request bodies sent in chunks, and
   `Content-Encoding` (a caller that sends no `Accept-Encoding` gets
   none). TLS is a `Conn` from `https.connect` or `tls_client.connect`
   (item 1). The package `lsc/https` (lib/https, `lsc doc http`) holds
   the capabilities this one does not, for `https.fetch`: one request to
   an `http:` or `https:` URL in one call, under one deadline, with the
   system's roots, a cap on the body, and redirects when asked for. Its
   https connections, and `https.connect`'s, go through the CONNECT
   proxy that `https_proxy` or `HTTPS_PROXY` names, unless `no_proxy` or
   `NO_PROXY` lists the host (docs/reference.md, "HTTP and https", item
   15); this package reads no proxy variable.

## The server side

This is for a chat app's host layer: the half of a server that reads
requests and writes answers. The caller owns the listener and the
connections. RFC 9112 and RFC 9110 for HTTP; RFC 6455 section 4.2 for the
WebSocket handshake.

1. `http.readRequest(s, start, limits) -> ServerRequest | RequestError |
   IoError | null` reads one request from the `Stream` `s`, after the bytes
   `start`. `null` means the connection closed before a byte of a request.
   A `ServerRequest` has `head`, `body` (the whole body as `Bytes`) and
   `rest`: the bytes after the request, which start the next one. To
   serve a kept-alive connection, pass `rest` as the next call's `start`,
   so a pipelined request is not lost.
2. Limits: `http.requestLimits()` gives 16 KiB of head (node's default), 100
   header lines, 1 MiB of body and 30 seconds for each read;
   `http.RequestLimits(head_bytes: ..., header_lines: ..., body_bytes: ...,
   read_timeout_ms: ...)` sets others. The head's bytes count the request
   line, the header lines, the blank line, every line end, and any empty
   lines before the request line. The parser checks the head limit as bytes
   arrive, so a client that never ends a line is refused once it has sent
   one byte too many. A Content-Length is checked against the body limit
   before a byte of the body is read; a chunked body is checked at each
   chunk-size line, the bytes read so far and the chunk announced, so a
   chunk past the limit is refused with 413 before any of its data is read.
   1. `read_timeout_ms` bounds each read of the connection, the wait for a
      kept-alive connection's next request included; null sets no bound.
      Past it, `readRequest` gives `IoError("timed out")`,
      and the caller closes the connection. This matches the client's
      `withReadTimeout`.
   2. It bounds each read, not the request. A client that sends a byte
      every 29 seconds passes every read, and takes days over a 16 KiB
      head. lsc/http holds no capability, so it has no clock. A deadline
      for the whole request is the host's, which holds `clock`. The parser
      makes it a loop:

      ```
      // A request head within `ms` milliseconds in all, however the client
      // spaces its bytes: a 408 past the deadline, null when the connection
      // closes first.
      fn headWithin[clock](s: Stream, ms: int) -> http.RequestHead | http.RequestError | IoError | null:
        deadline = clock.monoNs().add(ms.mul(1000000, saturate), saturate)
        mut parser = http.requestParser()
        while true:
          // In nanoseconds, and each read's milliseconds rounded up, as in
          // `responseWithin`.
          left_ns = deadline.sub(clock.monoNs(), saturate)
          if left_ns <= 0: return http.RequestError(status: 408, message: "the request head took too long")
          left = (left_ns.sub(1, saturate) / 1000000).add(1, saturate)
          chunk <= s.read(max: 65536, timeout_ms: left)
          if chunk is IoError or chunk is null: return chunk
          got = now parser.feed(chunk)
          if got is http.RequestHead or got is http.RequestError: return got
        null
      ```

      `http.encodeRefusal` answers the 408 as `408 Request Timeout`. A
      body takes the same loop over `head.body.feed`, against the same
      deadline. For a kept-alive connection, feed the last request's `rest`
      to the parser first.
   3. `body_too_large`, an `http.BodyTooLarge` or null (the default),
      words the refusal of a body past `body_bytes`. Its `reply(limit,
      length)` gets the limit and the Content-Length, or for a chunked body
      the bytes read so far and the chunk announced, and gives an
      `http.Refusal` (`status`, 413 unless set; `headers`; `body`). The
      `RequestError` then carries the encoded answer in `reply`, and
      `http.encodeRefusal` sends it, with `Connection: close`, and the
      Content-Length lsc/http writes when the answer gives none; a status
      outside 400 to 599, or an answer `encodeResponse` refuses, falls
      back to the plain 413. The caller closes the connection after it,
      as after any refusal. With null the 413 is the plain text of
      before. The other refusals (400, 414, 417, 431, 501, 505) are
      answered as plain text unless `refused` is set (item 2.4).
   4. `refused`, an `http.Refused` or null (the default), words every
      other refusal `readRequest` makes: a malformed head (400), a request
      line past `head_bytes` (414), a head past `head_bytes` or
      `header_lines` (431), an `Expect` other than 100-continue (417), a
      malformed body (400), an unsupported coding or version (501, 505),
      and a body past `body_bytes` (413) when `body_too_large` is null;
      with both set, `body_too_large` keeps its 413. Its `reply(status,
      message)` gets the status and lsc/http's message, which can name a
      header the sender chose, so an app whose answers must echo nothing
      of the request ignores it, and gives an `http.Refusal`. The answer
      goes as item 2.3's does: with `Connection: close` (first, or where the
      app put its one `Connection: close`), and an answer lsc/http can't
      write falls back to its own. It covers `readRequest` (and so
      lsc/web's connection) only, not an app that drives
      `requestParserWith` and `feed` itself. A read that times out is an
      `IoError` and gets no answer. lsc/web's connection sets one by
      default when the app's limits set none (an RFC 9457 problem,
      `web.requestRefused()`; docs/l10-web.md, "The connection loop").
   5. `body_progress`, an `http.BodyProgress` or null (the default),
      observes positive cumulative decoded request-body bytes while
      `readRequest` reads the body. Its `onProgress(received_bytes)` runs
      after each `body.feed` that yields more than zero decoded bytes
      (including body bytes piggybacked in `start` or `parser.rest`),
      before checking `body.done()` or waiting on the next read. The
      interface method declares `waits`; the reader awaits each callback
      in place, without spawning a task or dropping its completion. It is not
      called for request head bytes, `100 Continue`, a zero-length body,
      reads that yield zero decoded bytes (such as chunk framing or the
      final `0\r\n\r\n` terminator), or a failing feed (a malformed chunk
      or a body past `body_bytes`, though earlier valid feeds remain
      reported). It holds no capability and sees only the cumulative byte
      count, never headers, payloads or secrets. It covers `readRequest`
      only, not an app that drives `requestParserWith` and
      `head.body.feed` itself.
3. `RequestHead` has `method`, `target` (as sent: `/notes?x=1`, `*` or
   `example.com:443`), `version` (`"HTTP/1.1"` or `"HTTP/1.0"`; a later 1.x
   minor reads as `"HTTP/1.1"`), `headers` (the same `Headers` the client
   gives) and `body`. `head.keepAlive()` says whether the connection stays
   open after the answer: not after `Connection: close`, and for HTTP/1.0
   only after `Connection: keep-alive`. `HEAD` is a method like any other:
   the caller answers it with no body.
4. Refused, as a `RequestError` with the `status` to answer and a
   `message` that names at most a header's name, never the request's
   bytes:
   1. 400: a request line that is not `method SP target SP HTTP/d.d` with
      single spaces; a method that is not a token; a target that is empty
      or holds a control character or a non-ASCII byte; a header line that
      starts with white space (obs-fold), has no colon, has a name that is
      not a token (a space before the colon included), or a value with a
      control character other than a tab; a bare CR anywhere in the head;
      a second `Host`, or no `Host` on HTTP/1.1; and each framing error
      in item 5.
   2. 413: a body over the limit. 414: a request line over the head limit.
      431: a head over the limit, or more header lines than the limit.
   3. 417: an `Expect` other than `100-continue`.
   4. 501: a transfer coding other than `chunked`.
   5. 505: an HTTP major version other than 1.
5. Body framing (RFC 9112 section 6). `Transfer-Encoding` and
   `Content-Length` together are refused, not resolved, since two readers
   that resolve them differently are how a request is smuggled.
   `Transfer-Encoding` on HTTP/1.0 is refused. `chunked` must be the last
   coding, once; the chunked decoder is the client's (extensions ignored,
   trailers read and dropped). Repeats of one `Content-Length` are
   accepted; values that disagree, or that are not digits, are refused. A
   request with neither has no body.
6. `Expect: 100-continue` on HTTP/1.1: `readRequest` writes
   `HTTP/1.1 100 Continue` before it reads a body, and not for a request
   with no body.
7. `http.encodeResponse(status, reason, headers, body) -> Bytes |
   HttpError` writes an answer. It adds `Content-Length` for a body when
   the caller gave none. A `body` of `null` writes no `Content-Length` of
   its own: an answer to `HEAD`, or a 304, gives the length of the body it
   would have sent. Refused: a status outside 100 to 599, a control
   character in the reason, a header name that is not a token, a control
   character in a value, `Transfer-Encoding`, a second `Content-Length`,
   one that is not ASCII digits, and one that disagrees with the body as a
   number. A 1xx, 204 or 304 answer takes a
   `body` of `null`, and a 1xx or 204 answer no `Content-Length` (RFC 9110
   sections 6.4.1 and 8.6); an empty `Bytes` there counts as no body, as
   `null` does (friction log, Runtime 5, Nov 4 2026; it was refused).
   A 205 has no content either and is refused a body with bytes in it;
   it goes out with `Content-Length: 0`, which tells its client there is
   none (RFC 9110 section 15.3.6).
8. `http.encodeRefusal(e) -> Bytes` answers a `RequestError`: its status
   and reason, `Connection: close`, `Allow: GET` for a 405, `Upgrade:
   websocket` and `Sec-WebSocket-Version: 13` for a 426, and the message
   as `text/plain`. The caller then closes the connection.
   `http.encodeServerError(head_only: bool = false) -> Bytes` is the
   answer to send when `encodeResponse` refused the server's own answer:
   `500 Internal Server Error`, `Connection: close` and a plain-text body
   that says the server could not encode its response, without the
   refusal's message, which can quote a header. With `head_only: true`,
   for a HEAD request, it is the head alone, with the body's
   Content-Length (RFC 9110 section 9.3.2). The caller logs the `HttpError` and closes the
   connection, as the server loop below does, so a refused answer is
   never dropped without a word.
   `http.encodeAnswer(method, status, reason, headers, body) ->
   ResponseBytes | HttpError` sends what `encodeResponse` refuses
   whole, without what its status cannot carry: the body of a 1xx, 204,
   205 or 304, the `Content-Length` of a 1xx or 204, and a 205's
   `Content-Length` other than 0 (a 205 goes with `Content-Length: 0`).
   `dropped` names each,
   for the server's log, as `a 204 response has no body; sent it without
   its 2 bytes`, and is `""` when nothing was left out. An answer to
   `HEAD` goes without its body and keeps the body's `Content-Length`
   unless the caller gave one, which must agree; that adds nothing to
   `dropped`. What `encodeResponse` refuses on other grounds, it refuses.
   `http.responseWriter(conn, status, reason, headers, length, timeout_ms)
   -> ResponseWriter | HttpError | IoError` sends a body in pieces as the
   server makes it, such as a git pack of hundreds of MB, so the server
   holds one piece rather than the whole body. On Nov 15, 2026, 100
   clones of 200 MiB peaked at 2,801 and 5,001 MiB of resident memory
   with each body built whole for `encodeResponse`, and at 11 MiB through
   the writer.
   It writes the head, with `Content-Length: length`, or with
   `Transfer-Encoding: chunked` when `length` is `null`; then
   `w.write(piece)` sends each piece (as a chunk when chunked) and
   `w.finish()` ends the body (the last chunk, or a check that every byte
   of the length went out). `w.abort()` gives the body up: it writes
   nothing, ends the response and closes the connection, so the client
   sees a cut-off body; it is for a server whose source of the body
   failed. `w.sent` counts the body bytes written, not
   the chunk framing. Each write, the head's and the last chunk's
   included, must finish within `timeout_ms`, or it gives a
   `TimedOutError`; `null` waits as long as the client takes. The
   deadline covers a whole piece, not a pause between bytes, so it sets a
   floor on a client's rate: a piece of P bytes within T ms. 64 KiB
   pieces with 30 s need a client to take more than 2.2 KiB/s (one of
   4 KiB/s takes each piece in 16 s, with room to spare), and let go of
   a client that stops reading after 30 s; 1 MiB pieces with 1 s cut any
   client slower than 1 MiB/s, even one that never stops reading.
   Refused, writing nothing, so the connection can still take an answer:
   a status outside 100 to 599, a status with no body (1xx, 204, 205, 304:
   use `encodeAnswer`), a negative length, and a caller's
   `Content-Length` or `Transfer-Encoding` in any case. Refused once the
   body has begun: a piece past the length, a short body at `finish`,
   and a write after an error or after `finish`; after those, close the
   connection. The caller chooses two answers: one to `HEAD` has no body
   (`encodeAnswer`), and one to an HTTP/1.0 request
   (`RequestHead.version`) needs a length, since a 1.0 client reads
   chunk framing as body bytes.
9. The WebSocket opening handshake.
   1. `http.webSocketUpgrade(head) -> WebSocketUpgrade | RequestError`
      checks a request, in this order: `GET` (else 405), HTTP/1.1 (else
      400), no body (else 400), `Upgrade: websocket` (else 426),
      `Connection: Upgrade` (else 400), one `Sec-WebSocket-Version: 13`
      (else 426), and one `Sec-WebSocket-Key` that is the base64 of 16
      bytes (else 400). The statuses are those of that app's
      `handshakeFault` in its host layer's `websocket.mjs`.
   2. A `WebSocketUpgrade` has `key`, `accept` (`http.webSocketAccept(key)`:
      the base64 of the SHA-1 of the key and RFC 6455's GUID), and the
      offered `protocols` and `extensions`, each list in order.
   3. `http.webSocketResponse(upgrade, protocol) -> Bytes | HttpError`
      writes the `101 Switching Protocols` answer, with
      `Sec-WebSocket-Protocol` when `protocol` is not `null`; a protocol
      that the client did not offer is an error. The frames after it are
      item 10.
   4. `webSocketUpgrade` does not check `Origin`. A server that browsers
      reach should, before it answers 101 (RFC 6455 section 10.2): a page
      on any site can open a WebSocket to it, and the browser sends the
      user's cookies with the handshake. Read the header with
      `head.headers.get("origin")`, and answer an origin you do not serve
      with a 403 from `http.encodeResponse`.
10. WebSocket frames (RFC 6455 section 5), in
    `lib/http/websocket.lsc`. The checks are those of `Peer` in that app's
    host layer's `websocket.mjs`.
    1. `http.webSocketReader()` reads a client's frames, with a cap of 1
       MiB per message (that server's); `http.webSocketReaderWith(n)`
       sets another cap. A client reads a server's frames with
       `http.webSocketClientReader()` ("The WebSocket client", item 1.3). `reader.feed(bytes) -> List<WebSocketEvent>`
       takes the bytes after the 101 in any pieces, starting with the
       `ServerRequest`'s `rest`.
    2. A `WebSocketEvent` has `kind`, `text`, `data`, `code` and `reason`.
       1. `"text"` and `"binary"`: a whole message, in `text` or `data`,
          however many frames it came in. Ping and pong frames may come
          between its frames.
       2. `"ping"` and `"pong"`: the payload, in `data`. The caller answers
          a ping with `http.webSocketPong(event.data)`.
       3. `"close"`: the client's close, with its `code` (1005 when it sent
          none) and `reason`.
       4. `"fault"`: the client broke a rule, with the close `code` to send
          and a `reason` that names the rule.
       5. A close or a fault is the last event: the reader ignores the bytes
          after it. The caller writes `http.webSocketCloseReply(event)`,
          which echoes a close's code (section 5.5.1) or sends a fault's
          code and reason, and closes the connection.
    3. Faults:
       1. 1002: an unmasked frame (every client frame is masked, section
          5.1), a reserved bit (no extension is agreed), an unknown
          opcode, a continuation with no message, a new message inside
          one, a control frame over 125 bytes or fragmented, a close
          payload of one byte, and a close code that no endpoint may send
          (`http.isCloseCode`: 1000 to 1003, 1007 to 1011, 3000 to 4999).
       2. 1007: a text message or a close reason that is not UTF-8. A
          character may be split across frames.
       3. 1009: a message over the cap, as soon as a frame's header says
          so, before its payload is read. A 64-bit length past 2^63 counts
          as over every cap. Ping and pong payloads do not count toward
          it.
    4. The server's frames, unmasked and each one whole:
       `http.webSocketText(text)`, `http.webSocketBinary(data)`,
       `http.webSocketPing(data)` and `http.webSocketPong(data)` (at most
       125 bytes), and `http.webSocketClose(code, reason)` (a code that
       `isCloseCode` allows, and at most 123 bytes of reason). Each length
       takes the shortest of the 7-, 16- and 64-bit forms.
    5. A binary message is the caller's to refuse: the chat server closes
       with `webSocketClose(1003, ...)`, as its `Peer` does.
11. `http.requestParser()` and `http.requestParserWith(limits)` are the
    head parser without I/O: `parser.feed(bytes) -> RequestHead | null |
    RequestError`, then `parser.rest`. `head.body.feed(bytes)` decodes the
    body, `body.done()` says when it ended, `body.leftover()` gives the
    bytes after it, and `body.finish()` says whether a body cut off by the
    end of the connection was whole. With no I/O, they run in a node
    library, which has no `net`.
12. Not in scope for the server: a listener or a connection loop (the
    caller's, one task per connection), TLS, HTTP/2, request bodies
    streamed to the caller as they arrive, and closing with a linger:
    after a refusal the connection closes at once, so a client still
    sending a long head may get a reset in place of the answer. For
    WebSocket: extensions (`permessage-deflate` among them), a message
    streamed in pieces rather than whole up to the cap, and `Peer`'s
    heartbeat, idle and write limits, which stay the caller's. The other
    writers here give bytes and the caller writes them, so a caller bounds
    a write to a client that reads nothing with
    `c.write(bytes, timeout_ms: t)`, and closes the
    connection when it times out; `responseWriter` (item 8) writes to the
    connection itself, each write under its own `timeout_ms`. The one
    write inside `readRequest`, its `100 Continue`, has no bound yet.

### A server loop

```lsc
import http

fn connection(c: Stream) -> null | http.HttpError | IoError:
  let start = Bytes.withCapacity(0)
  while true:
    got <= http.readRequest(c, start, http.requestLimits())
    if got is null or got is IoError: return got
    if got is http.RequestError:
      await c.write(http.encodeRefusal(got))!
      return null
    text = [http.Header(name: "Content-Type", value: "text/plain")]
    answer = http.encodeResponse(200, "OK", text, "hello\n".bytes())
    if answer is http.HttpError:
      await c.write(http.encodeServerError())!
      return answer
    await c.write(answer)!
    if not got.head.keepAlive(): return null
    now start = got.rest
  null

fn main[listen, log]() -> null | http.HttpError | IoError:
  l <= listen.tcp(Port(8080))
  server = l!
  while true:
    c <= server.accept()
    let conn = c!
    done <= connection(conn)
    now conn.close()
    if done:
      | is IoError: print("connection: " + done.message)
      | is http.HttpError: print("connection: " + done.message)
      | else: null
  null
```

This serves one connection at a time; a real server starts a task for
each. `main` closes each connection itself (item 2.1). An `IoError` or an
`HttpError` ends that connection only: `main` prints it and goes on to the
next. That covers a client
that went idle past the read timeout ("timed out") and one that hung up.
`lib/http/tests/server.lsc`'s `serve` mode is the same loop, with HEAD
and the WebSocket handshake.

### Problem details

`lib/http/problem.lsc` writes RFC 9457 problem details, the JSON object an
HTTP API answers an error with, as `application/problem+json`:

```lsc
import http

base = http.problem(404).withDetail("no note has the id n7")
p = base.withType("https://example.com/problems/no_such_note").withString("id", "n7")
text = http.problemJson(p)!
// {"type":"https://example.com/problems/no_such_note","title":"Not Found","status":404,"detail":"no note has the id n7","id":"n7"}
reply = http.problemResponse(p, [])!
```

1. `http.problem(status)` has the type `about:blank` and the status's
   reason phrase as its title (RFC 9457 section 4.2.1). `.withType`,
   `.withDetail` and `.withInstance` each give a copy with that member
   set; a null `detail` or `instance` is left out of the JSON.
2. `.withMember(name, json)` adds an extension member, its value JSON
   text written as given; `.withString` and `.withInt` quote or write the
   value for you. Members come after the standard ones, in order.
3. `http.problemJson(p)` gives `str | HttpError`. It refuses a status
   outside 400 to 599, a member named `type`, `title`, `status`, `detail`
   or `instance`, and a member name that repeats.
4. `http.problemResponse(p, headers)` is the whole response: the status,
   `Content-Type: application/problem+json`, then `headers`.
5. `http.reasonPhrase(status)` is RFC 9110's reason phrase, or "" for a
   status it does not name; `http.jsonString(s)` is `s` as a JSON string.

lsc/web builds its errors on these (docs/l10-web.md, "Problems").

## The WebSocket client

For an application whose dispatcher talks to the Codex app-server over a Unix
socket with WebSocket framing it wrote by hand, its masking borrowed from
the browser tool's `frames.lsc` ("no lsc/websocket client"),
and for the Codex harness in that application's host. RFC 6455 for a client, in two
layers: lsc/http's pieces, which do no I/O and hold no capability, and
the package `lsc/websocket`, which runs them on a connection.

1. lsc/http's client side, in `lib/http/handshake.lsc`,
   `lib/http/websocket.lsc` and `lib/http/conn.lsc`:
   1. `http.webSocketRequest(req, key, protocols) -> Request | HttpError`
      adds the opening handshake's headers (section 4.1) to `req`, a GET
      made with `http.request(...)` and any headers of the caller's own,
      such as `Origin` or `Authorization`: `Upgrade: websocket`,
      `Connection: Upgrade`, `Sec-WebSocket-Key: <key>`,
      `Sec-WebSocket-Version: 13` and, when `protocols` has any,
      `Sec-WebSocket-Protocol` with them in order of preference. `key` is
      the base64 of 16 random bytes, new for each handshake. Refused: a
      method other than GET, a body, one of those headers in `req`, or
      `Sec-WebSocket-Extensions`, a key that is not the base64 of 16
      bytes, and a subprotocol that is not a token or comes twice.
      `http.encodeRequest` then writes it, with the checks of "Scope",
      item 2.3.
   2. `http.webSocketAccepted(head, key, protocols) -> str | null |
      HttpError` checks the answer's head, as `http.responseParser()`
      gives it: a 101 over HTTP/1.1 ("the server answered the handshake
      with 404, not 101"); `Upgrade: websocket` and `Connection: Upgrade`,
      as tokens in lists, without ASCII case; one `Sec-WebSocket-Accept`
      that is `http.webSocketAccept(key)`; no `Sec-WebSocket-Extensions`,
      since the client offers none; and at most one
      `Sec-WebSocket-Protocol`, one the client offered, compared with
      case. It gives that subprotocol, or null when the server chose none.
      The parser's `rest` holds the first bytes of the server's frames.
   3. `http.webSocketClientReader()` and
      `http.webSocketClientReaderWith(max_message)` read a server's frames
      as the server's reader reads a client's ("The server side", item
      10), with the same events, faults and cap, 1 MiB by default. The
      one difference is the mask (section 5.1): a server's frames are
      unmasked, and a masked one is a 1002 fault, "a server frame is not
      masked".
   4. `http.webSocketMask(frame, key) -> Bytes | HttpError` makes one whole
      frame from the server's writers (`webSocketText`, `webSocketBinary`,
      `webSocketPing`, `webSocketPong`, `webSocketClose`,
      `webSocketCloseReply`) a client's (section 5.3): the mask bit set,
      the 4-byte `key` after the length, and the payload XORed with it.
      RFC 6455 section 5.7's examples come out byte for byte. A client
      masks every frame with a fresh key from a strong source (section
      10.3), as lsc/websocket does with `random.bytes(4)`. Refused: a key
      of another length, a frame masked already, and bytes that are not
      one whole frame.
   5. `http.Conn` is a connection as an interface, the one docs/l8-tls.md
      plans for https: `conn.read(max, timeout_ms) -> Bytes | IoError |
      null`, `conn.write(bytes, timeout_ms) -> null | IoError` and
      `conn.close()`. A `timeout_ms` of `null` waits as long as the other
      end; past a number, each gives `IoError("timed out")`, of kind
      `"timedOut"`. `http.plain(s)` makes one of a `Stream`, from
      `net.unix`, `net.connect` or an accept. A type with the same methods
      fits it, as in `t as http.Conn`: so a TLS stream needs no change of
      the client's API, only of the line that makes the `Conn`.
2. `lsc/websocket`, in `lib/websocket/`, with the capabilities `clock`
   and `random`: `random` for each handshake's key and each frame's mask,
   `clock` for the deadlines. They are not in lsc/http, since a package
   must use each capability it declares and each importer must grant
   them (docs/p1-manifests.md), and a server-only program or a node
   library uses lsc/http with no grant. It holds no `net`: the caller
   connects, as with lsc/http. Its manifest names lsc/http, so a
   `package.lsc` that depends on it grants `[clock, random]` and lists
   `http` too, to make the `Conn`.
   1. `websocket.handshake(host, target) -> Handshake`: a GET of `target`
      with `Host: <host>`, such as `"localhost"` or
      `http.authority("127.0.0.1", Port(8080))`, no header of the caller's, no
      subprotocol, and a cap of 16 MiB on each message the connection
      reads (lsc/http's events take the same). `hs.header(name, value)`,
      `hs.protocol(name)` and `hs.withMaxMessage(bytes)` give copies with
      one more header, one more subprotocol offered, or another cap.
   2. `websocket.connect(conn, hs, timeout_ms) -> WebSocket | HttpError |
      IoError` writes the handshake with a key of 16 random bytes and
      checks the answer (items 1.1 and 1.2), all within `timeout_ms`
      milliseconds, or with no bound for `null`. Past the deadline it gives
      `IoError("timed out")`, of kind `"timedOut"`, as an I/O wait does.
      On an error it closes `conn`. `ws.protocol` is the subprotocol the
      server chose, or `null`. The deadline is the handshake's: a
      `net.connect(host, port, timeout_ms: t)` bounds the TCP connect, and
      `net.unix(path, timeout_ms: t)` a Unix socket's.
   3. `now ws.sendText(text, timeout_ms)` and `now ws.sendBinary(data,
      timeout_ms)` send one message in one frame, masked with a fresh key,
      the write bounded by `timeout_ms`. A write that fails or runs out of
      time may have sent part of a frame, so it closes the connection: a
      `ClosedError`. A send after the end, or after `close`,
      gives that too.
   4. `now ws.receive(timeout_ms) -> WebSocketEvent | HttpError | IoError`
      gives the next message: a `WebSocketEvent` of kind `"text"` or
      `"binary"`, whole however many frames it came in, with pings and
      pongs between them. On the way it answers each ping with a masked
      pong, and drops each pong.
      1. The server's close ends the connection: the client answers it,
         echoing its code, closes the connection, and gives an event of
         kind `"close"` with the server's `code` and `reason`. A connection
         that ends with no close frame gives code 1006, as RFC 6455 section
         7.1.5 reports it.
      2. A frame that breaks a rule of "The server side", item 10.3, such
         as a masked one, or a message past the cap, closes the connection
         with the fault's code, 1002, 1007 or 1009, and its reason, and
         gives an `HttpError`: "the WebSocket closed with 1009: the
         message is too large".
      3. After the end, each call gives the same event or error again.
      4. Past `timeout_ms`, `IoError("timed out")`, of kind `"timedOut"`,
         and the connection stays open: the bytes of a message that came
         in part wait in the reader for the next call. So a loop may
         receive with a short timeout and do other work between. A timeout
         of 0 takes what has come, without waiting.
   5. `now ws.close(code, reason, timeout_ms)` sends a close with a code
      that `http.isCloseCode` allows and at most 123 bytes of reason, waits
      for the server's close that answers it, dropping the messages that
      come first, and closes the connection. Past `timeout_ms` it closes
      the connection with no answer and gives `IoError("timed out")`. A
      close after the end does nothing.
   6. A `WebSocket` is a value that its calls change, as `Body` is: keep it
      in one `mut` binding, and call it from one task. Its writes, a
      receive's pongs among them, are not ordered across tasks.
3. TLS (`wss:`): `got <= https.connect(host, Port(443), ["http/1.1"], ms)`,
   `t = got!`, then `websocket.connect(t as http.Conn, hs, ms)`. Not in
   scope yet: a message sent
   in fragments; a ping of the client's own; extensions
   (`permessage-deflate` among them); `ws:` URLs, since the caller names
   the host and the target; proxies; and redirects.

### A JSON-RPC call over a Unix socket

A Codex app-server style exchange: a request, then messages until the
reply with its id. The notifications and requests the server sends in
between are the caller's to handle; this loop skips them.

```lsc
import lsc/http
import lsc/json
import lsc/websocket

fn call[net, clock, random](
  path: str
  id: int
  method: str
  params: str
) -> str | http.HttpError | json.JsonError | IoError:
  s <= net.unix(path)
  mut ws <= websocket.connect(http.plain(s!), websocket.handshake("localhost", "/"), 5000)!
  await now ws.sendText(f'{"id":${id},"method":${json.quote(method)},"params":${params}}', 5000)!
  while true:
    event <= now ws.receive(30000)!
    if event.kind == "close": return http.HttpError(message: f'closed with ${event.code}')
    doc = json.parse(event.text)!
    if doc.optInt(doc.root(), "id")! == id:
      _ <= now ws.close(1000, "", 2000)
      return event.text
  ""
```

A program with a `package.lsc` depends on `lib/websocket` and `lib/http`,
with `Dep(name: "websocket", path: ..., grant: [clock, random])`.
`lib/websocket/tests/main.lsc` runs this exchange's parts against a
server made of lsc/http's server side.

## A streaming call

```lsc
import http

// The caller's part: lsc/http holds no capability, so the caller connects.
fn open[net](host: str, port: Port, r: http.Request) -> http.Response | http.HttpError | IoError:
  s <= net.connect(host, port)
  http.send(s!, r).await

fn main[net, log]() -> null | http.HttpError | IoError:
  json = "{\"model\":\"m\",\"max_tokens\":64,\"stream\":true,\"messages\":[]}"
  at = http.authority("127.0.0.1", Port(8080))
  typed = http.request("POST", at, "/v1/messages").header("Content-Type", "application/json")
  response <= open("127.0.0.1", Port(8080), typed.withBody(json.bytes()))!
  print(f'status ${response.status}')
  for item in http.events(response.body):
    event = item!
    if event.event == "content_block_delta": print(event.data)
    if event.event == "message_stop": break
  null
```

Each `print` runs as its event arrives. The package's `package.lsc` needs
`capabilities: [net, log]` and
`deps: [Dep(name: "http", path: "<path to lib/http>")]`.
`open[net.only("127.0.0.1", Port(8080))](...)` narrows the connection to that
one address.

## Language and runtime gaps

1. Closed: `s.read(max: n, timeout_ms: t)` bounds one
   read, and `req.withReadTimeout(ms)` passes it to every read of the
   response, so a proxy that stalls in the middle of a stream holds the
   reading task for at most `ms` milliseconds per read.
2. Closed by the friction log, Compiler 8 (Nov 4 2026): a changing method
   changes a container field in place (docs/reference.md, "Values" item
   8; docs/n3-byte-buffers.md, "Language gaps" item 1). The package still
   copies the body decoder out of `Body` and back on each `body.read()`,
   and its parsers take a buffer out of its field first, so a partial
   head or event line grows in place; on node a change in place copies
   the field too, so the package keeps that form. The cost is one small
   copy per read; nothing is lost.
3. Each `Stream.read` allocates a new `Bytes` (N3 left "streams that read
   into a caller's buffer" out of scope): one allocation per read of up to
   64 KiB.

## Tests

`tests/l6_http.rs` runs the package in `lib/http/tests` in three modes.

1. With no arguments, first over bytes in memory, natively and then on node,
   plain and under `tests/golden_node.rs`'s poisoned prelude: 47 response
   cases (each Content-Length, close and chunked framing, the bodyless
   statuses, status lines and header lines, and each refusal), every split
   point and every byte of three messages, a Latin-1 header value, a long
   chunk-size line, a head over 1 MiB, header lookups; the response
   parser's 12 interim-head cases (8 interim heads and the ninth, 101 as a
   final head, a malformed interim head), every split point and every byte
   of three of them, a 101's bytes after it, and the 1 MiB that the interim
   heads share with the final head, at its edge, past it before the final
   head and from a head that never ends, and a feed after the final head
   and after an error; 20 request cases and
   two Host authorities, and the event-stream parser over every split point
   and every byte of one stream that has a byte order mark, comments, CR, LF
   and CRLF line ends, joined data lines, a NUL in an `id`, bad `retry`
   values and a last block with no blank line. Then the server side: the
   bytes a body decoder keeps after its end; 44 request cases (each
   refusal, each framing, pipelined requests, `Expect`); every split point
   and every byte of three requests; each limit at its edge, at the
   defaults and at small limits; `keepAlive`; 19 response cases; RFC
   6455's example accept value; and 14 handshake cases with their 101
   answers. Then the frames: RFC 6455 section 5.7's example frames, read
   and written; fragments with a ping between them; a character split
   across frames; each length form; each fault, each close code at the
   edges of its range, and five kinds of bad UTF-8; the cap at its edge
   and from a header alone; every split point and every byte of a stream
   of five frames; and each writer's refusals. Then the client's side
   ("The WebSocket client", item 1): the reader of a server's frames over
   RFC 6455 section 5.7's unmasked examples, fragments with a ping and a
   pong between them, a masked frame, its cap and every split point of a
   stream; `webSocketMask` over section 5.7's masked text and pong, each
   length form, and its refusals; `webSocketRequest`'s bytes for section
   1.2's request, and its refusals; `webSocketAccepted` over 16 answers
   (section 1.3's, a 200, a 404, HTTP/1.0, no `Upgrade` or `Connection`,
   a bad accept key, two of them, an extension, a subprotocol not
   offered); and a round trip through both halves of the handshake.
   Then, no longer in memory alone, `responseWriter` ("The server side",
   item 8): seven cases over a connection that records each write's
   bytes and deadline (every refusal, chunk sizes in hex, `sent`, a piece
   past the length that writes nothing, a write that times out or is
   refused and what follows it, the head's deadline),
   three over a loopback socket read back by this package's client, and
   a stalled client the writer gives up on; ten `RequestLimits.body_progress`
   cases through `readRequest` over loopback ("The server side", item 2.5);
   and one small load round on
   loopback (tests/load.lsc: 24 clones of 4 MiB, 4 slow, 4 cut and 2
   stalled, each kind's server end checked). These open sockets and add
   about 10 s.
2. With `e2e <port>`, against a Rust server on 127.0.0.1 that writes each
   response in pieces with pauses: a Content-Length body, a 103 and then a
   chunked body with an extension and a trailer, an HTTP/1.0 body that ends
   at close, a short body, a malformed status line, a model API's
   `message_start` / `content_block_delta` / `message_stop` stream, and one
   200,000-byte event, read whole and under a 100,000-byte limit. In the
   model stream the server holds back every event after `message_start`
   until the client requests `/ack`, which the client does only once that
   first event has reached its loop: so the events reach the caller while
   the stream is open. Then seven responses read both ways, by `send` and
   by item 3.6's `responseWithin` with `responseFrom`, which must agree: a
   100 and then a body; nine 100s, past the cap; two interim heads of
   600,000 bytes, past the 1 MiB; Content-Length values that disagree after
   a 100; a gzip coding; chunked with a Content-Length; and a HEAD. Then a
   101 with WebSocket frames after it, whose bytes the parser's `rest`
   keeps; and a head dripped a byte every 50 ms, which `responseWithin`
   stops at its 300 ms deadline while a 1000 ms timeout on each read waits
   out the whole drip. The test also checks the exact request bytes.
3. With `serve <port>`, as a server on `listen.tcp`, natively, on node and
   on node poisoned, against a Rust client: one kept-alive connection that
   carries a request written in pieces, a Content-Length body with the next
   request in the same write, a chunked body in pieces, a HEAD and a
   `Connection: close`; an `Expect: 100-continue` request whose client
   sends its body only after the 100; a connection closed before a
   request; a request with no Host; a 16,385-byte head; a WebSocket
   handshake with RFC 6455's example key, then masked frames in pieces (a
   text in two fragments with a ping between, a 300-byte binary and a
   close), which the server echoes, answers and closes; a WebSocket
   whose first frame is unmasked, which the server closes with 1002; and
   a handshake of version 8. The test checks every answer's bytes, the
   end of each closed connection, and the line the server prints for each
   request and frame.

A fourth test of `tests/l6_http.rs`,
`http_read_timeout_against_a_silent_server`, runs a program with
`withReadTimeout(300)` against a server that sends nothing, and one that
stops in the middle of a body: both give `IoError("timed out")`, and the
body bytes before the stop still arrive.

`lsc test lib/https`, natively and with `--target node`, and
tests/l8_https.rs run `lib/https/tests`: `https.fetch` against two
servers made of lsc/http's server side, in tasks of the same program,
over TCP on 127.0.0.1 (each framing, the body cap, the one deadline,
redirects off and on, the method and headers a redirect keeps or drops,
and the refusals), then lsc/http's client over a scripted `Conn` that
ends with close_notify or is cut. tests/l8_https.rs also fetches four
real https sites when asked (`--ignored`).

`lsc test lib/websocket`, natively and with `--target node`, runs
`lib/websocket/tests`: the client against a server made of lsc/http's
server side, in a task of the same program, over a Unix socket and then
over TCP. It checks what the client gets and what the server reads, so
each client frame came masked: text, binary and a 70,000-byte text
echoed, with a subprotocol chosen and the close handshake; a fragmented
text with a ping inside, which the client answers before it gives the
text; the server's close, answered and then given again; a message past
the cap (1009) and a masked frame (1002), each closed with its code; a
connection that ends with no frame (1006); a receive that times out at
200 ms with half a frame read, and then gives the whole message; a
connect that times out at 300 ms on a server that never answers; a 404,
a bad accept key, and a handshake header of the caller's that the client
refuses.
