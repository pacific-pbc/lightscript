# L10: the `lsc/web` package

A web framework in LightScript, in `lib/web/`: a router, middleware,
RFC 9457 problems, and one set of operation handlers served two ways, as
HTTP JSON at `/api` and as MCP tools at `/mcp`. It runs over `lsc/http` on
native and node. The design and its calls are in
the web-framework design.

## Takeaways

1. An app lists its operations once (`web.op`). Each is served at
   `POST /api/v1/<a>/<b>` and as the MCP tool `<a>.<b>`, from the same
   handler, with the same JSON.
2. The app runs its handlers itself, in its own `dispatch`, so each
   handler gets only the capabilities the app passes it. The framework
   holds no capability.
3. Errors are RFC 9457 problems (`http.Problem`): `application/problem+json`
   on `/api`, and a tool execution error (`isError: true`) with the same
   JSON on `/mcp`.
4. Middleware is an interface with `before` and `after`. Catalog's
   versions and rate limits plug in as middleware (follow-up PR).
5. `examples/web-notes` is a whole service; `tests/web.rs` drives it over
   TCP, natively and on node.
6. A route is declared once, on its request struct (`@route`): the typed
   client and the typed server read the same declaration, and the app's
   one policy hook sees every route and operation before its handler
   ("Typed server").

## The example

```lsc
import lsc/web
import lsc/json

fn ops() -> List<web.Op>:
  [
    web.op("notes.create", "Create a note", "write", newNoteSchema())
    web.op("notes.get", "Read one note by its id", "read", noteRefSchema()).withGet()
  ]

fn dispatch(mut store: Store, call: web.Call) -> web.Outcome:
  if call.path():
    | == "notes.create":
      input = json.decode<NewNote>(call.args)
      if input is json.DecodeError: return web.invalid(call.path(), input)
      web.done(json.encode<Note>(now store.create(input)))
    | else: web.problem(500, "not_served", call.path())

fn main[listen, log, clock]() -> null | IoError:
  opened <= listen.tcp(Port(8080))
  listener = opened!
  mut app = web.app("notes", "1.0.0", ops(), web.noAuth("an example kept in memory, for one machine"))
  mut store = emptyStore()
  while true:
    accepted <= listener.accept()
    if accepted is IoError: continue
    mut conn = web.connection(accepted)
    while conn.open:
      req = (now conn.next()).await ?: break
      step <= now app.begin(req, clock.nowMs())
      let reply = web.emptyReply(500)
      if step:
        | is web.Reply: now reply = step
        | is web.Call: now reply <= now app.finish(step, dispatch(mut store, step))
        | is web.Routed: now reply <= now app.answer(step, web.textReply(200, "ok\n"))
      sent <= now conn.send(req, reply)
      if sent is IoError:
        log.error("send: " + sent.message)
      elif sent.dropped != "":
        log.error(f'${req.method} ${req.path}: ${sent.dropped}')
  null
```

`examples/web-notes/main.lsc` has the whole program: four operations, a
route and error members turned into problems; its module `schemas`, which
`lsc schema` writes, has the schemas.

```sh
lsc run examples/web-notes -- 8080
curl -s localhost:8080/api/v1/notes/create -H 'Content-Type: application/json' \
  -d '{"title":"hi","body":"there"}'
curl -s localhost:8080/mcp/v1 -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"notes.list","arguments":{}}}'
```

## The steps

A user function cannot take a closure, so the app runs each request in
three steps, as lib/catalog_server's stdio transport does:

1. `step <= now app.begin(req, now_ms)` gives the request an id (`r1`,
   `r2`, ...), refuses a foreign `Origin` (unless the app calls
   `anyOrigin`), resolves the request, then runs
   each middleware's `before`. It gives:
   1. a `web.Reply`: the request is answered (a problem, an MCP
      `initialize` or `tools/list`, a middleware's answer), with every
      `after` hook run;
   2. a `web.Call`: an operation to run. `call.path()` names it,
      `call.args` holds its arguments as the text of one JSON object, and
      `call.request` is the request as the middleware left it;
   3. a `web.Routed`: one of the app's own routes, with `step.name` and
      `step.param(name)`.
2. The app runs the operation and gives `now app.finish(call, outcome)`
   its `web.Outcome`: `web.done(json.encode<T>(value))` for a result, or a
   problem. For a route, `now app.answer(routed, reply)`.
3. `now conn.send(req, reply)` writes the reply. It gives a `web.Sent`,
   whose `dropped` the app logs when it is not `""`.

`App.begin`, `admit`, `proceed`, `finish`, `answer`, and `after` declare
`waits`: bind their result with `<=` or await it, including when all of an
app's middleware happens to be non-waiting. A `now` mutation marker alone
is not a wait binding. Each middleware callback completes before the next
hook or request/reply step runs; no callback is spawned or detached.

`now_ms` is the app's `clock.nowMs()`. Middleware reads the time from
`req.now_ms`, so neither it nor the framework holds `clock`.

## Requests and replies

1. `web.Request`: `id`, `method`, `target`, `path` (before `?`), `query`
   (decoded `Param`s), `headers`, `body`, `now_ms`, `surface` (`api`,
   `mcp`, `route` or ""), `op` (the operation's path, or null),
   `principal` (`anonymous` until a middleware sets it), `tenant`,
   `notices` and `keep_alive`. `req.header(name)` reads a header without
   case. `web.request(method, target, headers, body)` makes one, for
   tests.
2. `web.Reply`: `status`, `headers`, `body` (`Bytes | null`).
   `web.jsonReply(status, text)`, `web.textReply(status, text)`,
   `web.emptyReply(status)` (`Content-Length: 0`; no length for 1xx, 204
   and 304), `web.problemReply(problem)`; `reply.withHeader(n, v)`.

## The connection loop

1. `web.connection(stream)` (or `web.connectionWith(stream, limits)`)
   reads requests with lib/http's limits: 16 KiB of head, 100 header
   lines, 1 MiB of body, 30 s per read. `now conn.next()` gives the next
   request, or null once the connection is closed; a request lib/http
   refuses is answered with its status as an RFC 9457 problem, and the
   connection closes. After a 413 that close lingers, as nginx's and
   Go's do and RFC 9112 §9.6 describes: it shuts the write side, then
   reads and throws away what the client still sends until the client closes
   or goes quiet for 250 ms, for at most 2 s (with `clock`; without it,
   8 such reads) and 1 MiB, so a client still uploading reads its 413
   rather than losing it to a reset. A server that reads connections on
   a fixed pool of tasks can set `now conn.linger_413 = false` to close
   at once after a 413, so the drain holds no task. Any other refusal
   closes at once, as before.
   `conn.ended` then says why, for the app's log: `refused: <status>
   <message>`, `read: <message>`, or "" when the client closed before a
   request began.
   A request must also arrive whole, head and body, within
   `request_timeout_ms` (10000 by default; `web.connectionWith(stream,
   limits, request_timeout_ms: n)`, null for no bound) of its first byte:
   30 s per read alone lets a client that sends a byte a second hold the
   connection's task for hours. Past it `next` answers 408
   `request_timeout` (or with `read_failed`'s reply, below) and closes.
   The wait for that first byte, as on an
   idle kept-alive connection, is the per-read timeout's, and ends with
   no 408 of lsc/web's own, as before (a `read_failed` may still answer
   it). After the first byte each read waits for the
   per-read timeout or the time left, whichever is less. The deadline
   needs `clock` (the package declares it optional): where the caller
   lacks `clock`, `next` reads as before.
   A read that fails, the per-read timeout passing or another read
   error such as a reset, closes the connection with nothing written,
   unless the connection has a `read_failed`
   (`web.connectionWith(stream, limits, read_failed: r)`): a
   `web.ReadFailed` whose `reply(failure)` gives the `http.Refusal` to
   write, or null to write nothing. `failure` is a `web.ReadFailure`:
   `timed_out` (a `TimedOutError`, or another error), the error's
   `message`, and `started`, whether bytes of the request had arrived
   (true or false), and `deadline`, true when a deadline passed
   (`request_timeout_ms` or `body_timeout_ms`, below; `timed_out` and
   `started` are then true too): with a `read_failed`, a deadline goes to
   it like a failed read, and its null closes with nothing written, as a
   server that cut slow clients off silently did. `next` writes the reply as it writes a
   refusal, framed and with `Connection: close`, within
   `write_timeout_ms`, then closes without reading what the client
   still sends; `conn.ended` adds `; answered <status>`, or `; answer
   <status> not written: <message>` when the write failed. A server that
   answered its read timeouts with `408 {"error":"timeout"}` keeps that
   with a `ReadFailed` that gives
   `http.Refusal(status: 408, headers: [http.Header(name:
   "Content-Type", value: "application/json")], body:
   "{\"error\":\"timeout\"}".bytes())` when `failure.timed_out`. It is a
   reply and not a hook on the stream: it holds no capability and runs
   before any route.
   A `head_gate` (`web.connectionWith(stream, limits, head_gate: g)`), a
   `web.HeadGate`, checks each request's head once it is read and before
   any of its body is: `g.check(head)` sees the `http.RequestHead`
   (method, target, headers, the body's framing, `expectsContinue()`)
   and gives
   1. a `web.HeadAnswer(reply, reason:, linger:)`: `next` writes `reply`
      as `send` writes one to the request's method, with `Connection:
      close` and `reason` as the status line's reason phrase ("" for the
      status's own), within `write_timeout_ms`, reads no body byte and
      sends no `100 Continue`; then it closes, lingering as after a 413
      when `linger` (the default) so that a client still sending its
      body reads the answer, or at once. `conn.ended` is `answered from
      the head: <status>`, with `; dropped: <why>` when the wire went
      without something of the answer, as `Sent.dropped` says for `send`
      (an answer lsc/http refuses, such as one with a line break in a
      header value, goes out as its plain 500), and `; not written:
      <message>` when the write failed;
   2. a `web.HeadAdmit(body_bytes:, body_timeout_ms:)`: the request goes
      on, with `body_bytes` in place of the limits' for this request (a
      Content-Length past it gets the connection's 413 before any body
      byte and before `100 Continue`) and `body_timeout_ms` in place of
      the connection's; null in either keeps the connection's;
   3. or null: the request goes on as any request does.

   `100 Continue`, for a request that sent `Expect: 100-continue`, goes
   out only after the gate let the request go on. Like `read_failed`, a
   gate holds no capability: what it checks (a token list, the machines
   it serves) is in its own fields, read before `next`.
   `body_timeout_ms` (`web.connectionWith(stream, limits,
   body_timeout_ms: n)`, null by default) bounds a request's whole body
   from the end of its head, however its reads trickle in; when set it
   replaces `request_timeout_ms` for the body, so an upload can have
   longer than a head. Past it `next` answers 408 `request_timeout`, or
   with `read_failed`'s reply, and closes. Like `request_timeout_ms` it
   needs `clock`.
   `now conn.send(req, reply)` writes the reply, and answers `HEAD` with
   the headers and the Content-Length alone. It closes the connection
   when the request does not keep it alive (adding `Connection: close`),
   or when the reply says `Connection: close`.
   1. A 1xx, 204, 205 or 304 reply goes out without the body, and a 1xx
      or 204 without the Content-Length, that it cannot carry (a 205 goes
      with `Content-Length: 0`; `http.encodeAnswer`), and a reply
      lib/http refuses, such as one with a line break in a header value,
      goes out as a plain 500. Either way `send` gives a `web.Sent` whose
      `dropped` says what, as `a 204 response has no body; sent it
      without its 2 bytes`; a reply to a closed connection is not sent,
      and `dropped` says that. The framework holds no capability, so the
      app logs `dropped`, as the loop above does (a 204 with a body
      used to become a 500 without a word, after its handler had run).
   2. `web.encodeReply(reply, method, keep_alive)` gives the same bytes
      and `dropped` as an `http.ResponseBytes`, without the write.
2. Every request lib/http refuses is answered with a problem with a
   `code`, as lsc/web's own are (`application/problem+json`, type
   `about:blank`, title the reason phrase, lib/http's message as
   `detail`; `web.requestRefused()`, codes from
   `web.refusedCode(status)`). lib/http's message never quotes the
   request's bytes, only at most a header's name. A read that times out
   is not a refusal and gets no answer unless the connection has a
   `read_failed` (item 1). `problem_base` does not reach
   these (the connection has no app). An app words its own by setting
   `refused`, `body_too_large` or both in the limits it passes to
   `web.connectionWith` (docs/l6-http.md, "The server side", items 2.3
   and 2.4): its own wins, and one that sets `refused` alone answers the
   413 in its words too, as lib/http gives it. A server that must echo
   nothing of the request sets `refused` (the review service's webhook
   receiver, core/reviewhook.lsc, does). The codes:
   1. 400 `malformed_request`: a malformed request line, header or body
      framing, or an HTTP/1.1 request with no Host;
   2. 413 `content_too_large`: a body past `body_bytes`, with the limit
      as `limit` (`web.bodyTooLarge()`);
   3. 414 `uri_too_long` and 431 `header_fields_too_large`: a request
      line or head past `head_bytes`, or more than `header_lines`;
   4. 417 `expectation_failed`, 501 `not_implemented` (a coding other
      than chunked), 505 `http_version_not_supported`.
3. One `Connection` serves its requests in turn. To serve many
   connections at once, see the next section.
4. **Reading a request in two phases.** `next` is three calls in one,
   which a server can make itself when it decides on a request from its
   head with what a `HeadGate` cannot hold (a file, its config, its own
   load), or in another task:
   1. `head <= now conn.nextHead()` gives the next request's head, an
      `http.RequestHead` (method, target, version, headers, the body's
      framing, `expectsContinue()`), with none of its body read and no
      `100 Continue` sent; null once the connection is closed, as `next`
      gives it (a refused head, a failed read and the request deadline
      are answered and close the connection as there, `conn.ended`
      saying why). The `head_gate`, if any, is `next`'s: `nextHead` does
      not run it.
   2. Then exactly one of: `got <= now conn.readBody(admit)`, with a
      `web.HeadAdmit` or null, reads the body and gives the
      `web.Request`, or null after answering a failure as `next` does:
      `admit`'s `body_bytes` and `body_timeout_ms` replace the
      connection's (a declared length past the limit gets its 413
      before any body byte), and `100 Continue` goes out only now; or
      `now conn.answerHead(answer)`, with a `web.HeadAnswer`, writes the
      answer as a gate's is written, reads no body byte, and closes,
      lingering when `answer.linger`.
   3. A call out of its turn, `nextHead` while a head waits, or
      `readBody` or `answerHead` with none waiting (never read, or
      already read or answered), gives a `web.OutOfTurn` error at once
      and changes nothing: never a wait on the socket. `next` while a
      head waits closes the connection and gives null, `conn.ended`
      starting `out of turn: `.
   4. The second phase may run in another task. A `Connection` is a
      value: hand that task the connection as `nextHead` left it (over
      a `Channel`, or as a task's argument), and from then on use only
      its copy. The copy left behind shares the socket but not the
      connection's record of the read (`conn.pending`, the bytes read
      past the head, `open`, `ended`), so it must not be read, written
      or closed again. Time between the phases counts: the request
      deadline runs from the request's first byte, and a body deadline
      from the end of its head, so a request that waits in a queue for
      a body reader can meet its 408 sooner.
   5. `next` is `nextHead`, the gate's check, then `answerHead` with its
      answer or `readBody` with its leave, byte for byte
      (lib/web/deadline/test_next_bytes.lsc pins those bytes on the
      code before and after).
   `now conn.handOff()` between the phases gives the stream and the
   bytes read after the head, for a route that takes the connection
   over from its head (an upgrade).

## Streaming replies and hand-off

`send` writes one whole reply. A route whose body comes in pieces, such as
a model's tokens as server-sent events, or a proxy that copies a vendor's
bytes as they arrive, uses one of two more calls. Nothing is written to
the client until the route calls `send`, `stream` or `handOff`, so a route
can read a vendor's answer, and even try again, before it decides what the
client gets.

1. **A write timeout.** `web.connectionWith(s, limits, write_timeout_ms:
   30000)` bounds every write of the connection's replies: `send`, the head
   of a stream and each piece, and the refusal `next` writes to a request
   lsc/http refuses. The default, null, waits as long as the
   client takes, as `send` always did. A write's deadline covers the whole
   write, so a reply of P bytes is sent in T ms only to a client that takes
   more than P bytes in T ms (1000 × P / T bytes a second: 64 MiB in 30000
   ms needs about 2.1 MiB/s); choose the two together. A write that waits
   longer gives the `IoError` (a `TimedOutError`, or from `send` an
   `OtherIoError` that says both when the reply also went without
   something): `send` closes the
   connection, and a stream's write closes the stream, after which the
   route calls `now conn.close()`.
2. **A streamed reply.** `rs <= now conn.stream(req, status, headers)` writes
   the head and gives a `ReplyStream`, or an `IoError` with nothing written
   (a head lsc/http refuses, or a closed connection), so the route can
   still `send` an answer. The framing follows the request:
   1. `headers` with a `Content-Length`: the body goes out as it is, and
      a write past that length is refused (nothing is written), ends
      the reply and closes the stream, as a failed write does; the route
      then calls `now conn.close()`.
   2. An HTTP/1.1 request otherwise: `Transfer-Encoding: chunked`.
   3. An HTTP/1.0 request, which cannot read chunks (`Request.version`):
      the body runs to the connection's close, and the head says
      `Connection: close`.
   4. A reply to HEAD, or a 1xx, 204, 205 or 304, is the head alone, as
      `encodeReply` sends it. The stream's writes are discarded and
      `finish` says so in `dropped`.
   A request that does not keep the connection alive, or headers that say
   `Connection: close`, close it after the reply, and `stream` closes the
   connection to the framework at once (`open` false, `next` gives null).
3. **The pieces.** `wrote <= now rs.write(bytes)` writes one chunk (or the bytes as
   they are) and reaches the socket at once, with no buffer: an event
   leaves as the route makes it. An empty write sends nothing. `sent <= now
   rs.finish()` ends the body (the last chunk) and gives a `web.Sent`; the
   connection then reads its next request, or closes if the reply was to
   close it. A write that fails or times out closes the stream and gives
   its error; the route then calls `now conn.close()`, so `open` says so.
   `await now rs.abort()` gives the reply up: it writes nothing, closes the
   socket and ends the reply, so the client sees a cut-off body and not a
   whole one (a vendor died mid-stream). The sized and chunked bodies are
   lsc/http's `responseWriter`, whose writes these are; `conn.stream`,
   `rs.write`, `rs.finish` and `rs.abort` declare `waits` and take `<=` or
   `await`.
4. **Hand-off.** `now conn.handOff()` gives `HandOff(stream, rest)`: the
   raw stream, and the bytes already read past the current request (the
   start of a pipelined request, or of what an upgrade sends). The
   connection is closed to the framework and the stream stays open: the
   route writes its own framing, as a proxy that copies a vendor's chunked
   body does, and closes the stream itself.
5. **A client that has gone.** The framework has no watcher. A streaming
   route finds a gone client when its next write fails (a broken pipe, or
   the write timeout on a client that stopped reading). A route that must
   notice sooner, while it waits on a slow vendor, reads the client's
   stream beside the vendor's: after `handOff`, a read that gives null or
   an error means the client left (the model router's `exchangeWatch`).
   After `stream` the route holds no stream to read, so it hands off
   instead.

```lsc
fn events(mut conn: web.Connection, req: web.Request, tokens: Channel<str>) waits -> null | IoError:
  started <= now conn.stream(req, 200, [http.Header(name: "Content-Type", value: "text/event-stream")])
  mut out = started!
  while token <:= tokens.receive():
    // A failed write is a client that went (or stopped reading).
    wrote <= now out.write(f'data: ${token}\n\n'.bytes())
    if wrote is IoError:
      now conn.close()
      return wrote
  done <= now out.finish()
  done!
  null
```

`Connection.stream`, `ReplyStream`, `HandOff` and `connectionWith`'s
`write_timeout_ms` are tested in lib/web/tests (chunked framing byte for
byte, Content-Length overrun, abort, HTTP/1.0, HEAD, the write timeout,
the hand-off's leftover bytes, keep-alive after `finish`, and that a write
is readable by the peer before `finish`). A body limit larger than the
default, such as `RequestLimits(body_bytes: 67108864)` for uploads, is
passed to `connectionWith` as for any other limit.

## Many connections at once

A user function cannot take a closure, so the framework does not own the
accept loop: the app runs a pool of tasks, each with its own copy of the
app, and hands each accepted connection to one of them over a channel.

```lsc
fn worker[clock, log](app: web.App, store: Store, conns: Channel<Stream>):
  mut mine = app
  while s <:= conns.receive():
    mut conn = web.connection(s)
    while conn.open:
      req = (now conn.next()).await ?: break
      reply = handle(mut mine, store, req, clock.nowMs())
      _ <= now conn.send(req, reply)

fn main[listen, log, clock, task]() -> null | IoError:
  listener = (listen.tcp(Port(8080)).await)!
  app = web.app("notes", "1.0.0", ops(), web.noAuth("local only: binds 127.0.0.1"))
  store = Store()
  conns = Channel<Stream>(capacity: 256)
  tasks.all:
    let n = 0
    while n < 32:
      task worker(app.forWorker(n), store, conns)
      now n = n + 1
    while true:
      accepted <= listener.accept()
      if accepted is IoError: continue
      _ <= conns.send(accepted)
  null
```

1. `app.forWorker(n)` is the copy one task holds: its request ids are
   `w<n>-r1`, `w<n>-r2` and so on, so ids never repeat across the pool,
   and each middleware is copied with it, so a middleware's fields count
   for its own task only.
2. State the tasks share, such as the store, is a `service`: its calls
   take turns, so two tasks never change it at once.
3. Middleware state. A request's `before` hooks, then its `after` hooks,
   each run on a fresh copy of the app's chain, stored back when that
   step is done, so what a hook keeps (a count, a rate
   limiter's buckets) carries to the next request its app serves. A hook
   may wait, on a store or a channel: a request whose task stops in a hook
   leaves the chain whole, never empty: a stop in a `before` hook leaves
   it as it was before that request, and a stop later in the request
   keeps what its `before` hooks changed and loses only the rest. State
   all the workers count together goes in a `service`, as in item 2.

## Authentication

Every app states its auth choice, as `app`'s fourth argument:
`web.requireAuth()`, or `web.noAuth(why)`, where `why` says what keeps the
app safe without it, such as "local only: binds 127.0.0.1"
(`now app.requireAuth()` and `now app.noAuth(why)` change it later). An
app that states neither does not compile; a blank `why` reads
"no reason given".

One hook, not one scheme. Under `requireAuth`, `begin` gives a
`web.Auth` for every request that is not a public route or a call of a
public operation: a path that serves nothing, the OpenAPI document,
MCP's `initialize` and `tools/list`, and a request refused before
dispatch (405, 415) included, so a caller with no credentials is told
401, never what is served. The app checks the credentials with its own
capabilities (a token table on disk, a session store) and gives:

1. `now app.admit(auth, principal, tenant)`: the request, with
   `principal` and `tenant` set, goes on to the middleware, and the next
   step comes back (a `Reply`, `Call` or `Routed`, never another `Auth`);
2. or `now app.deny(auth, problem)`: the reply to send, always a plain
   HTTP problem with its status, on `/mcp` too (the MCP authorization
   spec wants HTTP 401 for a missing or bad token, not a tool result). A
   401 carries `WWW-Authenticate: Bearer`, or the challenge given as
   `deny(auth, problem, challenge: ...)`. No middleware has run, so no
   `after` hook runs.

`auth.credentials()` splits the `Authorization` header into `scheme` and
`value` (null with no header); `.bearer()` is the value of a `Bearer`
one, else "". `now app.publicRoute(method, pattern, name)` and
`op.withPublic()` mark what needs no credentials, such as a health check.
Under `noAuth`, `begin` never gives an `Auth`, and middleware may
still set the principal (`req.withPrincipal`).

Authorization is one hook too, the app's policy, which sees what a request asks for in words the
app defines. Each route and operation carries an auth word: a route's
`@route(auth:)` or `now app.routeWithAuth(method, pattern, name, word)`, an operation's
`op.withAuth(word)`, "any" by default and "public" for what needs no auth
step. The auth step says which words its caller holds,
`now app.admit(auth, principal, tenant, grants: ["controller"])`
(`req.grants`). After `admit` and the route or operation match, before
any middleware or handler, lsc/web calls the hook's
`allow(req, what)`, a `web.Allowing` (`kind` "route" or "op", `name`,
`method`, `pattern`, `auth`, and an operation's `effects`): null lets the
request go on, and a problem is the reply.

1. The hook is a `web.Policy`, an interface value with no capability, as
   middleware is. `web.wordsPolicy()` allows "any", "public" and a word
   the caller holds, and answers anything else 403 `forbidden`.
2. `now app.routes(table, hook)` adds a derived table and takes the hook
   as a parameter, so an app that adds derived routes without one doesn't
   compile; `now app.policy(hook)` sets it for an app of hand routes and
   operations. An app has one hook: a second gives `web.HookSet`, and the
   first stays.
3. Fail closed: an app that holds a word other than "any" or "public" and
   has no hook doesn't start. `app.ready()`, which the connection loop
   calls before its first accept, gives `web.NoHook` naming each such
   route and operation and its word, and `begin` answers every request
   500 in that case too: `no_policy_hook`, whose detail says the cause and
   names no route, and whose reply's `why` (the app's log line, which
   `encodeReply` and `conn.send` give as `dropped`) names each one. An app that writes no word serves as it did,
   whether or not it calls `ready()`.
4. The hook sees the route, not the request's fields: a rule about a
   record (whose session, whose grant) stays where the record is read and
   written, so the check is not apart from the write.

```lsc
if step is web.Auth:
  who = step.credentials()
  token = if who is web.Credentials: who.bearer() else: ""
  found <= tokens.lookup(token)
  now step = if found is Machine:
    await now app.admit(step, found.name, "")
  else:
    now app.deny(step, web.problem(401, "unauthenticated", "no valid token"))
```

## Idempotency

A create or an action sent twice under one `Idempotency-Key` runs once;
the second gets the first's reply again, with `Idempotent-Replayed:
true` (the IETF httpapi draft "The Idempotency-Key HTTP Header Field",
as Stripe and Increase serve it). `web.idempotencyStore()` keeps the
keys in memory, by caller (`principal` and `tenant`), for 24 hours, and
past 10,000 of them the oldest settled ones go first (never a key in
flight). It holds no capability,
so pool tasks share one in a `service` of the app's. After the auth
step, for a request that changes something:

1. `claim = now store.claim(req)` gives null (no key, or a `GET` or
   `HEAD`: run it as usual); a `Reply` (the first reply again: send it);
   a problem: 400 `invalid_idempotency_key` (a key is 1 to 255 visible
   ASCII characters), 422 `idempotency_key_reused` (the key came with
   another method, target or body), 409 `idempotency_in_flight` (the
   first request with it still runs) or 503 `idempotency_capacity` (the
   store holds `max` keys and every one is in flight); or a
   `web.Claimed`: run it.
2. `now store.settle(claimed, reply)` keeps the reply for the key. A
   5xx, 408, 409, 425 or 429 lets the key go instead, so a retry runs.
   `now store.release(claimed)` lets the key go whatever the reply, for
   an app that keeps only some replies (an internal service keeps 2xx alone).
   `now store.keep(claimed, reply)` keeps the reply whatever its status,
   for a request whose write may have committed before it failed (a 5xx
   after the write): a retry gets that answer and never writes again
   (one application's session writes keep such an error). It keeps
   the body within `max_reply_bytes`, as `settle` does, and a request that
   no longer holds its key keeps nothing.
   Every path after a `Claimed`, failures included, ends in `settle`, `keep` or `release`; a claim none of them ended holds its key for `claim_ms` alone (5 minutes), then a retry runs, and the first request's later `settle`, `keep` or `release` changes nothing, so the retry's claim stands.

`max_reply_bytes` (4096 by default) bounds each kept reply: a larger
reply is kept without its body, its key never let go for its size, so a
retry never runs the request again, and its replay is 422
`idempotency_reply_not_kept` ("the request ran and answered <status>;
its reply was too large to keep: read the result with a GET"), with
`Idempotent-Replayed: true`. An app names the routes whose requests take
no claim with `now app.unkeyed(name, why)`, such as a heartbeat whose last
write wins, and `app.claims(routed)` says whether a request goes through
the store: every request but a GET or HEAD, on a route not named so.

`max` (10,000 keys) bounds the store's memory: past it, the oldest
settled keys go before their 24 hours, never a key in flight. When
every key the store holds is in flight, `claim` refuses a new key with
503 `idempotency_capacity` rather than take the store past `max`: a retry
after one of them answers gets in. The refusal carries no Retry-After,
since the store can't tell when a request in flight will answer.
`store.dropped` counts the keys let go before their time, by `max` or as
a record `restore` could not read; a retry of one of them runs again, so
log it when it grows. `store.refused` counts the new keys turned away
with 503 `idempotency_capacity` (a replay, a 409 and an ordinary claim
are not counted): log it when it grows: `max` is too small for the load,
or requests hold their claims (one never settled holds its key for
`claim_ms`).

The store is a value in memory; to keep keys across a restart, the app
logs them (lsc/store's append log:
`store.openTypedLog` with `json.codec<web.KeptRecord>()`):

3. After `settle` or `keep`, `store.recordFor(claimed)` is the key as a
   `web.KeptRecord` (null when the key was let go): append it.
4. `store.records()` is every settled key, oldest first: the snapshot the
   log compacts to. Keys still in flight are left out.
5. At start, `skipped = now store.restore(records, now_ms)` takes back
   the log's records in order: a later record of a key wins, and keys
   past 24 hours are dropped. `skipped` is how many it could not read.

## Pages

Every listing pages one way (the stdlib team's design rule 2, "The
Increase Way"): `?limit=<n>` and `?cursor=<text>` in, and
`{"data": [...], "next_cursor": "<text>"}` out, where `next_cursor` is
null on the last page. A caller sends `next_cursor` back as it came, and
stops at null.

1. `web.pageAsk(req, default_limit, max_limit)` gives a `PageAsk`:
   `limit` (1 to `max_limit`; `default_limit` when absent) and `position`,
   the decoded cursor, "" for the first page; or a 400 problem,
   `invalid_limit` or `invalid_cursor`.
2. The app reads its items from `position`: its own text, such as the
   last item's id. A cursor is the caller's text, so the app checks the
   position as it checks any argument.
3. `web.pageJson(items, next)` writes the page: `items`, each one JSON
   value as text, and `next`, the position of the page after, or null.
   `web.nextCursor(position)` is the cursor alone: `c1.` and the position,
   base64url. `web.decodeCursor(cursor)` is its inverse: the position, or a
   400 `invalid_cursor` problem for text that is not `c1.` and unpadded
   base64url of a non-empty UTF-8 position; it has no size bound of its own,
   as `pageAsk` has none, so every position `nextCursor` wrote decodes. Use it where a cursor
   arrives some way `pageAsk` doesn't read, such as a field of your own;
   the position is still the caller's text, so check it as any argument.
4. A route of the typed server pages by declaring it: its `reply:` is
   `web.Page<T>` (`data` and `next_cursor`, the shape above), with
   `max_limit:`, and its request struct holds `page: web.PageAsk`, which
   `web.decodeRoute` fills from `limit` and `cursor` as `pageAsk` reads
   them (`max_limit` the default and the most) and refuses 400 before the
   handler. A GET reads them from the query. Any other method reads them
   from the body, where a service whose lists are POSTs keeps them: a JSON
   object's `limit` (a whole number) and `cursor` (text), or a form's
   fields of those names, `null` being absent, and any other value
   `invalid_limit` or `invalid_cursor`, as `pageAsk` refuses them. Each
   name is read on its own: the body's value where the body has one, else
   the query's, so `?cursor=<c>` with the body `{"limit":5}` is both, and a
   body `limit` stands in for a bad query one. Those two names are the
   page's: the struct never reads them from a body or a form
   (`@wire(unknown: reject)` does not see them), and a body field whose JSON
   name is either is a build error that names it and the route; rename it
   with `@wire("<other>")`. A path field or a `@cookie` field of that name is
   exempt: it gets its path or cookie value, as ever. The
   handler gives `web.page(items, next)`, `next` the position of the page
   after or null. A route that served a bare list before
   keeps it as its `reply:` and declares `paged: web.Page<T>` beside it,
   with `page: web.PageAsk | null`: a request with `limit` or `cursor`
   gets the page, and one without the list.

## Routes

`now app.route(method, pattern, name)` adds a route; `web.router()` and
`router.add(...)` build one apart, and `router.match(method, path)` gives
a `RouteMatch` (`name`, `params`) or a `NoRoute` (`status` 404, or 405
with `allow`).

1. A pattern's segment is a literal, `:name` (one segment), or `*name`
   (last; the rest of the path, slashes included). Neither takes an empty
   value: `/notes/:id` doesn't match `/notes/`, and `/files/*rest`
   matches `/files/a` but neither `/files` nor `/files/`; give the bare
   path a route of its own to serve it. Parameters are percent-decoded; a
   segment that does not decode does not match.
2. `*` as the method takes any method; a `GET` route also answers `HEAD`
   (RFC 9110, 9.3.2), on a typed route too, whose request is read as the
   GET's; `conn.send` leaves the body off.
3. The first route that matches wins. A path that a route has under
   another method is 405 with `Allow`.
4. A route takes a JSON body: a request other than `GET` or `HEAD` that
   has a body is 415 `unsupported_media_type` unless its Content-Type is
   `application/json` (any parameters, any case). A form that a page on
   another site posts is never JSON, so it is refused before any handler
   runs; its `Origin` is refused too (403), unless the app calls
   `anyOrigin` ("The two surfaces", item 3). `now app.anyBody(name, why)` lets every
   route named `name`, added before or after, take a body of any type,
   for the reason `why`, such as "a file upload". Under `requireAuth`,
   the auth step answers first.

## The two surfaces

`web.op(path, summary, effects, input_schema)` makes an operation;
`.withDescription(text)`, `.withOutput(schema)` and `.withGet()` add to
it. `effects` is `read`, `write` or `destructive`. The paths default to
`/api/v<major>` and `/mcp/v<major>`, from the app's version; set
`app.api_path` and `app.mcp_path` to change them, or to "" to serve
neither surface, for an app of routes alone.

1. `/api`:
   1. `POST <api_path>/notes/create` with a JSON object body (an empty
      body is `{}`) and `Content-Type: application/json` (any other is
      415). Success is 200 with the result JSON.
   2. `GET` (and `HEAD`) calls a `read` operation made `.withGet()`,
      with the query parameters as string arguments. On an operation that
      is not `read`, `.withGet()` is ignored, so a prefetch never runs a
      write. Any other method is 405 with `Allow`.
   3. `GET <api_path>/openapi.json` is an OpenAPI 3.1 document of the
      operations. A `post` has the operation's path as its `operationId`,
      a `get` the path and `.get`.
   4. An unknown operation is 404 `unknown_operation`, with
      `did_you_mean`.
2. `/mcp`: the MCP tools, one per operation (next section).
3. A request with an `Origin` header that `app.allowed_origins` does not
   list is 403 `origin_refused` on every path (the MCP spec's DNS
   rebinding rule). The list is empty by default. The Origin rule: it
   keeps a browser page, on any site, from calling a server the browser
   can reach. `now app.anyOrigin(why)` turns it off, with the reason
   written down: an empty or blank `why` gives `web.NoReason`, an error
   the app's start must handle, and keeps the rule on; and the app's start
   logs `app.startLines()`, one line naming `anyOrigin` and its reason
   (lsc/web holds no `log`, so the connection loop logs them beside
   `ready`'s answer). That is safe only when no
   browser can reach the server (a unix socket, or a loopback port on a
   host where no browser runs: a page on any site can reach the loopback
   ports of the host its browser runs on), or when every caller proves itself with a
   bearer token or another credential a browser never sends on its own.
   It is never safe for a server that trusts a cookie, a session, or the
   network it is on, such as a tailnet address: there it is the guard.
   Nor for one that trusts a header a proxy adds for whoever's browser
   sends the request, such as `Tailscale-User-Login` from `tailscale
   serve`: the proxy adds it to the requests a page the person opens
   makes, too. A review of one
   application found exactly this. Its machine enrollment needs only
   that header, so `anyOrigin` there would have let any page an allowed
   person opened enroll a machine in their name.

   When you move a server onto lsc/web, keep the rule on. Call `anyOrigin`
   only for a server no browser can reach at all, or whose every caller
   proves itself with a credential a browser never sends on its own. Put
   that reason in the call's `why`, and say in the PR why it holds. "No
   caller sends `Origin` today" is not a reason: the rule exists for the
   callers you don't have.

   ```lsc
   fn opened[log](app: web.App) -> web.App | web.NoReason:
     mut served = app
     refused = now served.anyOrigin("bearer-only clients on a unix socket no browser reaches")
     if refused is web.NoReason: return refused
     for line in served.startLines():
       log(line)
     served
   ```
4. `now app.exactTargets()`: a route serves only a request whose target
   is exactly its path. A target with a query (`/notes/7?x=1`) or a
   percent-escape (`/notes/%37`), which the router would match without
   its query and with its parameters decoded, is 404 `not_found` on the
   routes instead. It is for an app that must answer only what it names
   as sent, such as one keeping another router's answers for the rest.
   The `/api` and `/mcp` surfaces are unchanged.

## MCP

MCP over Streamable HTTP: `POST <mcp_path>`, one JSON-RPC message per
request, JSON responses only, no session.

1. `initialize` answers 2025-11-25 or 2025-06-18 (the client's, when
   it is one of them, else 2025-11-25). A 2026-07-28 request names its
   version in `params._meta` and `server/discover` answers it; another
   version there is -32022. An `MCP-Protocol-Version` header must name
   one of the three, or the request is 400.
2. `ping`, `tools/list` (one tool per operation: its path, summary,
   input and output schemas, and `readOnlyHint` and `destructiveHint`
   from its effects) and `tools/call`.
3. A notification, or a client's response, is 202 with no content. A
   batch, a body that is not one JSON object, a bad `id` or `jsonrpc`
   is 400 with a JSON-RPC error. An unknown method is -32601, an
   unknown tool -32602 (with a near name), both in a 200.
4. `GET` is 405: the server offers no SSE stream.
5. A call's result is one text block of the result JSON, and the same
   JSON as `structuredContent` when it is an object. Notices (such as
   a deprecation) come first, each a text block of its own.

## Problems

`lib/http/problem.lsc` holds RFC 9457 problem details:
`http.problem(status)` (type `about:blank`, title the reason phrase),
`.withDetail`, `.withType`, `.withInstance`, `.withMember(name, json)`,
`.withString`, `.withInt`; `http.problemJson(p)` (refuses a status outside
400 to 599, and a member that repeats a standard one or another member)
and `http.problemResponse(p, headers)`. `http.reasonPhrase(status)` and
`http.jsonString(s)` are there too.

lsc/web's problems carry a `code` member:

1. `web.problem(status, code, detail)` for an app's own.
2. `web.invalid(operation, e)`, for the `json.DecodeError` of an
   operation's arguments: 422 `invalid_request` (400 `malformed_json` when
   they are not JSON), with `operation`, `problems` and `more`. Each
   problem is `{path, code, expected, got}`, `path` a JSON Pointer, as
   `e.problemsJson()` gives (docs/l1-json.md), and `more` counts those
   past the first 100. An arguments struct says `@wire(unknown: reject)`
   so that a misspelled member is an `unknown_field` problem, as its
   schema's `"additionalProperties": false` promises.
3. `web.unknownOperation(asked, known)`: 404, with `did_you_mean` (at
   most 3 paths within edit distance 2).
4. `web.internal(request_id)`: 500 `internal_error`, naming only the
   request.
5. The framework's own codes: `origin_refused` (403), `not_found` (404),
   `method_not_allowed` (405), `unsupported_media_type` (415),
   `malformed_json` (400), `unsupported_protocol_version` (400), and for
   a request lib/http refuses on the connection, `malformed_request`
   (400), `content_too_large` (413), `uri_too_long` (414),
   `expectation_failed` (417), `header_fields_too_large` (431),
   `not_implemented` (501) and `http_version_not_supported` (505)
   ("The connection loop").
6. On `/api` a problem is `application/problem+json` with its status. On
   `/mcp` it is a `tools/call` result with `isError: true`, a text block
   of `<title>: <detail>`, and the problem JSON as `structuredContent`.
7. An app with problems of its own sets `app.problem_base`, a URI prefix:
   a problem of type `about:blank` with a `code` then gets the type
   `<problem_base><code>`. RFC 9457 keeps `about:blank` for problems that
   the status alone describes.
8. An error member of an operation's result union is not turned into a
   problem by itself: the app's `dispatch` does it, as the example's
   `noSuchNote` does.

## Middleware

```lsc
pub interface Middleware:
  fn before(mut self, req: Request) waits -> Request | Reply | http.Problem
  fn after(mut self, req: Request, reply: Reply) waits -> Reply
```

1. `now app.use(m as web.Middleware)` adds one after the others.
2. `before` runs in order, after the request resolves, so `req.op` is
   set. It passes the request on (changed or not: `req.withPrincipal`,
   `req.withNotice`), or answers it with a reply or a problem; a problem
   is written for the request's surface.
3. `after` runs in reverse order for each middleware whose `before` ran,
   the one that answered included, so it can add headers to any reply.
4. A middleware's fields keep its state from request to request.
5. The arguments are read when the request resolves, before any
   `before`: a middleware that changes `body` or `query` does not change
   `call.args`.

## Schemas

Each operation carries its JSON Schema as text: `tools/list` and the
OpenAPI document publish them. `lsc schema` (docs/l1-json.md, "JSON
Schema") writes them from the types the app decodes and encodes, as a
module of functions: the example's is its module `schemas`,
`examples/web-notes/schemas/schemas.lsc` (`schemas.newNoteSchema()` and
the others), and tests/json_schema.rs checks that it is what `lsc schema`
writes now.

1. `tools/list` gives each schema whole, with its own `$defs`.
2. The OpenAPI document moves each schema's `$defs` to
   `components/schemas` and points each `$ref` to one of them,
   `#/$defs/<name>`, at `#/components/schemas/<name>` (lib/web/openapi.lsc,
   `Components`). Inside the document, a `$ref` of
   `#/$defs/...` would resolve against the document, not the schema.
   `lsc schema` gives a type one name in every schema it writes, so one
   name with one text is one entry; a name that another schema gave other
   text takes a number, as `Item2`. A schema with no `$defs` is written
   as given.

## Typed client

A client calls a server's routes with types end to end: the request
struct declares its route, and a call gives the route's reply type or
says why there is none.

```lsc
import lsc/web

struct AckResult:
  acked: int

@route(post: "/v1/ack", reply: AckResult)
struct AckRequest:
  ids: List<str>

fn ack[net, clock](c: web.Client, ids: List<str>) -> int | str:
  got <= web.call<AckRequest>(c, AckRequest(ids: ids), timeout_ms: 30000)
  if got:
    | is AckResult: got.acked
    | is web.Refused: f'refused ${got.status}: ${got.code}'
    | is web.BadReply: f'a reply that is no AckResult: ${got.message}'
    | is web.SendFailed: f'not sent: ${got.message}'
```

1. `@route(get: | post: | put: | delete: "<pattern>", reply: <type>, name:
   "<name>")` goes on a struct, the route's request. Its pattern is the
   router's (Routes): each `:name` segment is filled from the field of that
   name, percent-encoded with its `/`, and a last `*name` from the field of
   that name, each of its segments percent-encoded and its `/` kept; an
   empty string in either is refused before sending, naming the field, as
   no route takes an empty segment. `reply:` is the type a 2xx decodes as,
   any type with a JSON form (`List<Delivery>` too). A struct may carry
   several `@route`s, each then with its own `name:` and reply.
2. A GET sends each field that fills no segment as a query pair, in field
   order and by its JSON name: a string, an integer or a bool; one that is
   `| null` only when it is not null; a `List` of those once per item. A
   query value is sent as its bytes but `%`, `&`, `=`, `#`, `+`, space and
   the control bytes, which are percent-encoded (`web.queryText`). Any
   other method sends the struct as its JSON body, without the fields
   that fill a path segment, with `Content-Type: application/json`. A
   struct that holds a `Secret` and doesn't say `@wire(secrets: send)`,
   the request or one nested in it, is a compile error at the call, since
   its encoder would leave the secret out.
3. `web.call<T>(client, req, key: "", query: [], route: "", timeout_ms:
   30000, deadline_ns: null)` sends it and gives `R | web.Refused |
   web.BadReply | web.SendFailed`, `R` the route's `reply:`. `key`, when not
   "", is the `Idempotency-Key` header; `query` pairs go after the derived
   ones; `route` names one of the struct's `@route`s and is a string
   literal. A 2xx that decodes is `R`; one that doesn't is
   `BadReply(status, text, message)`; any other status is
   `Refused(status, title, detail, code, text)`, the problem's members
   where the body is an RFC 9457 problem, `""` each where it isn't, and the
   body as it came in `text`; a request that got no reply is
   `SendFailed(message, reached)`, `reached` false when no connection was
   made, so the server can't have it.
4. `web.Client(host, port, token)` sends `Authorization: Bearer <token>`
   (none for ""). `deadline_ns`, on `clock.monoNs()`, bounds the connect,
   the write and every read together; without it each waits at most
   `timeout_ms`. The connect waits at most 5 s, or the time left.
5. `web.request<T>(client, req, ...)` gives the `http.Request` alone (or
   the `json.JsonError` of a body with no JSON form), and
   `web.reply<T>(got, route:)` reads what `web.send(client, request,
   timeout_ms, deadline_ns)` gave, so a caller may send by itself.
   For a pre-encoded request and an already connected stream,
   `web.exchange(stream, encoded, method, timeout_ms, deadline_ns)` runs the
   same write/read exchange as `send`, returning `web.Answer | web.SendFailed`.
   Pass a complete `http.encodeRequest` result and its matching method; no
   authorization or headers are added. The caller owns and closes the stream
   after either result. To start the I/O budget at this call, encode and connect
   first, then compute an absolute `clock.monoNs()` deadline immediately before
   calling. With no deadline (`null`), `timeout_ms` bounds each individual write
   or read, not the whole exchange. Failures have `reached: true` because the
   stream is already connected; there is no retry or connection pooling.

   `web.callText(client, method, path, text, timeout_ms, deadline_ns,
   key:)` sends text as it is, for a body another host wrote or a reply
   printed as it came, and gives `web.Answer(status, headers, body) |
   web.SendFailed`.
6. lsc derives, where a call names `T`, one pure function per route that
   gives its method, path, query and body from the request, beside the
   JSON codecs, and writes the call as lib/web/client.lsc's
   `routeRequest`, `routeReply` or `routeCall` over it and the codec of
   `R`. No derived function holds `net`: `web.send`, `web.callText` and
   `web.routeCall`, in lib/web/client.lsc, do. lsc/web declares `net?` and
   `clock?`, so a package that grants neither imports it as before and
   can't send.

## Typed server

The server reads the same `@route` the client does. The app names its
routes once, as a union of `@route` structs; lsc derives what is pure
around it, and the app's own `if` over the decoded request is the
dispatch, so every handler's capabilities stay in the app's source.

```lsc
type NotesRoute = NewNote | NoteRef | NotePage | NoteDrop

now app.routes(web.routeTable<NotesRoute>(), web.wordsPolicy())

fn routeReply(mut store: Store, routed: web.Routed) -> web.Reply:
  asked = web.decodeRoute<NotesRoute>(routed)
  if asked:
    | is web.BadRequest: web.problemReply(asked.problem())
    | is NewNote: web.replyTo<NewNote>(createNote(mut store, asked), status: 201)
    | is NoteRef: web.replyTo<NoteRef>(findNote(store, asked.id))
    ...
```

1. `web.routeTable<U>()` gives each member's routes as `web.RouteRow`s:
   method, pattern, name (the struct's, or `Struct.name` for one of a
   struct's several) and `auth:` word, which `app.routes` adds. A member
   with no `@route`, a route with no `auth:`, two routes with one method
   and pattern, and two of one name are compile errors.
2. `web.decodeRoute<U>(routed)` gives the member `routed.name` names, or
   a `web.BadRequest` (`message`, `code`, `field`, `kind`; `.problem()` is
   its 400): `:name` and `*name` fields from the path's parameters
   (percent-decoded), a GET's other fields from the query by their JSON
   names (a string, an integer or a bool, one `| null`, or a `List` of
   one, from every value of the name), any other method's from its JSON
   body through the struct's codec, so `@wire` rules hold, with the path's
   fields over the body's. Unknown query parameters and body members are
   ignored, even on a struct that says `@wire(unknown: reject)`, so a newer
   client's field never refuses a request; a value that doesn't read as its
   field's type names the field and the type it wanted. An empty body
   reads as `{}` where that is a whole request (every member filled by the
   path or a default); where the only problems are members the struct
   needs, and none is past the first 100, it is refused as `json.decode`
   refuses empty text ("$: expected a JSON value"); otherwise the decode's
   own problems stand, so a path value that doesn't read is its own
   problem, naming its field. A `BadRequest`'s `kind` is
   `.missing` (the field `field` names, which the struct needs, wasn't
   sent), `.invalid` (a field doesn't read as its type) or `.malformed`
   (the body isn't UTF-8 or JSON, or is empty), so an app can say a
   missing field in its own words and keep `message`, the default, for
   the rest.
3. A route other than a GET reads its body as JSON or as a form, by its
   Content-Type: `application/x-www-form-urlencoded` (a page's own
   `<form method="post">`) fills the same fields as JSON, by their JSON
   names, with no marker on the field, as a path field is known by its
   pattern's `:name` and a GET's by its method. The form is read as the
   WHATWG urlencoded parser reads it (`url.parseForm`: `+` is a space,
   then percent-decoding); a field takes what a query field takes (a
   string, an integer or a bool, one `| null`, or a `List` of one, from
   every value of the name); a name given twice for a field that is not a
   `List` is `.invalid`, naming it; a form field for a field a form can't
   give (a struct, a map) is `.invalid` too; unknown form fields are
   ignored, as unknown members are. A form that isn't UTF-8 is
   `.malformed`, code `malformed_form`. The body is bounded by the
   server's body limit (`bodyTooLarge()`), a form's as JSON's; a form adds
   none of its own. A route only gets a form body where the app let its
   name take one (`app.anyBody(name, why)`); every other route refuses a
   body that isn't JSON with 415 before decoding. A
   `multipart/form-data` body is read too ("Multipart forms", item 6):
   its plain fields as a form's, and its files into file fields.
4. A field that says `@cookie("<name>")` reads the request's cookie of
   that name (`web.cookie`: the first of the name, its double quotes
   taken off, not percent-decoded), on any method, and never a body
   member, form field or query parameter of its name. It is a string, an
   integer or a bool, or one `| null`; a cookie it needs that isn't sent
   is `.missing`, naming the field, and one that doesn't read is
   `.invalid`. The typed client leaves a cookie field out of what it
   sends: the caller's cookie jar sends cookies. `web.cookies(headers)`
   gives every cookie of every `Cookie` header, in order, for an app that
   reads one whose name it picks at run time (as lsc/push's
   `Mount.cookie`).

   ```lsc
   @route(post: "/v1/notes", reply: Note, auth: "any")
   struct NewNote:
     title: str
     tags: List<str> = []
     @cookie("__Host-sid")
     session: str
   ```

   That route takes `{"title":"a","tags":["x"]}` or
   `title=a&tags=x&tags=y`, and `session` from the cookie alone.
5. `web.routeNames<U>()` gives the names of `web.routeTable<U>()`'s
   rows, in order, a `List<str>`. An app whose router holds routes outside
   `U` (hand routes, or a second union) asks `names.contains(routed.name)`
   before it calls `web.decodeRoute<U>`, which refuses a name outside `U`.
   The list is built at each call: build it once and keep it.
6. `web.replyTo<T>(got, status: 200)` gives the reply for what the
   route's handler gave: its `reply:` (or `paged:`) value through the
   type's codec, as `status`, or an `http.Problem` as
   `application/problem+json`. A `got` of another type is a compile error
   at it. A struct with several routes names one with `route:` unless
   they share their reply.
7. lsc derives these, where the call names the type, as pure functions
   beside the JSON codecs (lib/json's `RouteDecoder` for the decoder), and
   writes the calls as lib/web/serve.lsc's `routeRows`, `routeDecode` and
   `routeAnswer`. A module that calls one is linked again on every build
   (as one that calls the typed client is), until the link cache keys it on
   the `@route` structs it reads.

## Multipart forms

A page's form that sends files (`ui.form(multipart: true)` with a
`ui.fileInput`) posts a `multipart/form-data` body (RFC 7578).
lib/web/multipart.lsc reads it:

```lsc
got = web.readMultipart(content_type, req.body)
if got is web.MultipartRefused: return web.problemReply(got.problem())
token = got.fields.get("csrfToken") ?: ""
for file in got.files:
  ...
```

1. `web.readMultipart(content_type, body, limits: web.MultipartLimits())`
   gives a `web.Multipart`: `fields`, a `Map<str, str>` of the plain
   fields (each value UTF-8, each name sent once), and `files`, a list of
   `web.MultipartFile` (`field`, the form field's name; `name`, the file's
   name as the uploader sent it, to show escaped and never to use as a
   path; `content_type`, the part's, a claim and not a check of the
   bytes; `bytes`), in the order sent. A part is a file when its
   Content-Disposition gives a `filename`, even an empty one. A file input
   left empty sends a part with an empty file name and no bytes, and it
   is skipped. The app checks which fields may carry files, and what the
   bytes are.
2. `web.MultipartLimits` bounds the read, with a photo upload's
   numbers as its defaults: `body_bytes` 15,794,176 (4 files of 3.75 MB
   and 64 KB more), `parts` 16, `head_bytes` 4096 (one part's headers) and
   `value_bytes` 8192 (one plain field's value). A file has no limit of
   its own beyond the body's.
3. A refusal is a `web.MultipartRefused` (`reason`, `message`, `limit`,
   and `field`, the plain field a `.value` or `.repeated` refusal names);
   `.problem()` is 415 `unsupported_media_type` for another Content-Type,
   413 `content_too_large` (with `limit`) for a body over `body_bytes`,
   and otherwise 400 `malformed_multipart` with `reason` (`boundary`,
   `cut`, `parts`, `head`, `value`, `disposition` or `repeated`;
   `web.multipartReasonText`), the `limit` that refused it, if one did,
   and `field`, if it names one.
4. lsc/http refuses a body over the server's `RequestLimits.body_bytes`
   (1 MB by default) with its own 413 before the app runs, so a route that
   takes files raises it to at least the limits' `body_bytes`. A route
   whose body isn't JSON says so with `now app.anyBody(name, why)`.
5. `web.multipartBoundary(content_type)` and `web.formDisposition(value)`
   read the boundary and a part's Content-Disposition, or give null.
6. `web.decodeRoute<U>(routed)` reads a `multipart/form-data` body of a
   route other than a GET with `readMultipart` under the default
   `MultipartLimits`: its plain fields fill the struct's fields as a
   urlencoded form's do (a plain field is sent once, so a `List` field
   gets one value), and its files fill the fields that hold a
   `web.MultipartFile` by their JSON names: `photo: web.MultipartFile`
   takes the one file of `photo` (missing is `.missing`, a second is
   `.invalid`), `extra: web.MultipartFile | null = null` one or none, and
   `more: List<web.MultipartFile> = []` every file of `more`, in order. A
   file sent for a field that holds none is `.invalid`, naming it, and so
   is a plain field sent under a file field's name; a file for a name the
   struct doesn't have is ignored. The app still checks the bytes and the
   Content-Type.

   ```lsc
   @route(post: "/v1/photos", reply: Photo, auth: "any")
   struct PhotoUp:
     caption: str
     photo: web.MultipartFile
     more: List<web.MultipartFile> = []
   ```

   A refusal is a `BadRequest` carrying it: `multipart` is the
   `MultipartRefused`, `status` its status (415, 413 or 400) and `code`
   its problem's, and `.problem()` its own problem, so the 413 for a body
   over `body_bytes` is answered as a 413, not a 400. `.value` and
   `.repeated` are `.invalid` with `field` set; every other reason is the
   body as a whole, `.malformed`. A file field reads from JSON too, as the
   `MultipartFile`'s JSON (`bytes` in base64).

   A multipart form's files never go through JSON. The derived decoder
   reads the struct through its codec with a placeholder in each file
   field (an empty file where one was sent, `[]` for a list), so `fn new`,
   `@wire` and a struct's `@check` run once, on the plain fields, and then
   puts each file in as a `MultipartFile` sharing the reader's bytes. A
   `fn new` or struct `@check` therefore sees the placeholder, not the
   file, and a `@check` on a file field is a compile error: check files in
   the handler. The reader walks the body by offsets and copies each
   part's content once. For a body at the default limits (4 files of
   3.75 MB, 15.7 MB in all), peak resident memory measured 31 MB through
   `web.decodeRoute`, the same as `web.readMultipart` alone, against 18 MB
   for the program holding the body (measured when this landed).

## Tests

`tests/web.rs`:

1. `lib/web/tests/main.lsc`'s 313 cases over requests in memory, natively
   and on node: the router, problems, `/api`, `/mcp`, the same JSON on
   both surfaces, middleware, and the auth step, pool copies and an app
   of routes alone (`authCases`), the auth choice and routes' JSON
   bodies (`bodyCases`), the Idempotency-Key store (`idemCases`), the
   cursor shape (`pageCases`), the typed client's requests, replies
   and calls to the app (`clientCases`), and the typed server's table,
   decoder, replies, policy hook, pages and kept replies (`serveCases`,
   `cutCases`, `pagedClientCases`), its form bodies and cookie fields
   (`formCases`), its multipart forms (`decodeMultipartCases`), and the
   multipart reader on node (`multipartCases`). A
   typed call given another struct than
   its route's request does not compile.
2. `lsc test lib/web` runs lib/web/multipart.test.lsc natively: the
   boundary and Content-Disposition readers, a browser's form, each
   refusal, and each limit at its edge and one byte past it.
3. The example, natively and on node, against a scripted client over
   TCP: both surfaces on one kept-alive connection, the same JSON for a
   result and a problem, a 422, `initialize`, a notification,
   `tools/list`, `HEAD`, OpenAPI, `Connection: close`, a refused request,
   the store across connections, and the same notes as REST routes
   (`@route`: a create whose Idempotency-Key replays, a read, two pages, a
   400 before the handler, a route's problem and a delete).

