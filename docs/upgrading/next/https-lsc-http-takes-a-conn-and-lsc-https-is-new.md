---
kind: break
fix: none
pr: 1251
---

# https: lsc/http's client takes a `Conn`, and `lsc/https` is new

From `lsc/tls-https` (docs/l8-tls.md, part 9).

1. What changed.
   1. lsc/http's `send`, `readResponse`, `responseFrom` and
      `writeRequest` take `Stream | http.Conn`, where they took a
      `Stream`, so a TLS connection passes as `t as http.Conn`. A call
      that passes a `Stream` compiles and runs as before.
   2. `http.Body`'s `stream` field, the body reader's state, is
      `Stream | http.Conn`.
   3. New: the package `lsc/https` (`lsc doc http`), which declares
      `net`, `clock`, `random`, `fs.read`, `env` and `task`:
      `https.fetch(https.get(url))`, a whole request to an `http:` or
      `https:` URL under one deadline (30 s), with the system's roots, a
      16 MiB cap on the body and no redirect unless asked for; and
      `https.connect(host, port, alpn, timeout_ms)`, a TLS connection
      with the system's roots.
   4. `lsc/tls_client`'s `TlsStream.write(b)` is
      `TlsStream.write(b, timeout_ms)`, with `null` for no deadline, to
      fit `http.Conn`; past the deadline every later write fails.
2. What they see.
   1. A program that read `response.body.stream` as a `Stream`, as
      `now response.body.stream.close()`, gets a compile error that the
      value may be an `http.Conn`. Close the body instead:
      `now body.close()`.
   2. A call `t.write(b)` on a `TlsStream` gets a compile error for the
      missing argument: write `t.write(b, null)`, or a deadline in
      milliseconds.
   3. A function value typed `fn(Stream, Request)` that holds
      `http.send` or `http.writeRequest`, or one typed
      `fn(Stream, String)` that holds `http.readResponse`, gets a
      compile error that the function doesn't fit: the first parameter
      is `Stream | http.Conn` now. Write the type with
      `Stream | http.Conn`, or wrap the call in a function that takes a
      `Stream`.
3. Who it hits. No consumer (Nov 5: five of our downstream projects
   were checked; two others were not checked out here) reads
   `Body.stream`, builds a `Body`, passes lsc/http's functions as values
   or imports `lsc/tls_client`. One agent-harness project passes `Stream`s to
   `http.send` and `http.readResponse`, which take them as before:
   `lsc check --dev` of each of its 190 programs prints the same with
   this lib as with the one before (docs/l8-tls.md, "Part 9, as built",
   item 7). An infrastructure project's hits are its own `lib/http.lsc`.
4. What to do. Nothing, unless item 2 names your code. A vendored
   `lib/http` needs `lsc pkg lock` after the copy, as any changed lib
   package does (N29). To use https from a package, depend on `lib/https`
   with `grant: [net, clock, random, fs.read, env, task]`; a script gets
   it with the rest of `lib/`.
