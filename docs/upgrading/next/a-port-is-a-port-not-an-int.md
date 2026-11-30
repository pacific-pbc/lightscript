---
kind: break
fix: lsc fix
pr: 1248
note: port-prints
callsites: call print(Port), call debugText(Port), call log.debug(Port)
---

# A port is a `Port`, not an `int` (L7.4)

1. What changed. `net.connect(host, port)`, `listen.tcp(port)` and the
   narrowing `net.only(host, port)` take a `Port`, a built-in struct
   with one field, `number: int in 0..65535`.
   `Port(8080)`
   builds one where the checker proves the number is in 0..65535, and
   `p.number` reads it back. lsc/url's `u.port` is a `Port | null`, and
   its `defaultPort(scheme)` and `u.portOrDefault()` give one; lsc/http's
   `authority(host, port)` and lsc/https's `connect(host, port, alpn,
   timeout_ms)` take one. lsc and lsc2, native and node.
2. What they see:

   ```
   error: expected `Port`, found `int`
     help: a port is a `Port`, not an `int`: write `Port(8080)`; ...
   ```

   and, where a computed `int` is not proven in range,
   `cannot prove that the value fits in `int in 0..65535``.
3. Who it hits. At the checkouts of Nov 5: one project has 35 calls (26
   `listen.tcp`, 9 `net.connect`), 2 of them with a literal port; another
   has 2 in one tool's tests (and copies in its
   worktrees), neither a literal; a third has none. No consumer calls
   `net.only` with a port, imports `lsc/url` or calls `http.authority`.
4. What to do. Run `lsc fix`: it writes `Port(...)` around an integer
   literal, or a name the checker proves is in 0..65535, where a `Port`
   goes, so `listen.tcp(43242)` becomes `listen.tcp(Port(43242))` and
   `u.port == 443` becomes `u.port == Port(443)`. By hand, change the rest:
   1. A port held in a plain `int` (`port <= random.int(...)!`, a parsed
      flag): give it a range type, `port: int in 1..65535`, or narrow it
      with `if port >= 1 and port <= 65535:`, then write `Port(port)`;
      or keep it a `Port` from where it is made.
   2. A field or parameter that carries a port (`config.port`,
      `address.port`, `fn serve(port: int)`): make its type `Port`, or
      write `Port(x.port)` where it meets the call. A JSON-decoded
      `port: Port` field reads the same JSON as before, the bare number.
   3. Text: `p.number.text()` where `p.text()` or `"${port}"` was.
   4. A program's own top-level `Port` is an error, as any item that
      takes a built-in name is: `lsc fix` renames it `MyPort`, with every
      use (docs/upgrading/next/builtin-names-reserved.md). No consumer
      has one.

## Behaviour change

`print`, `debugText` and `log.debug` of a URL's port show
`Port(number: 8080)` where they showed `8080` (next release, L7.4;
docs/upgrading/next/a-port-is-a-port-not-an-int.md), since lsc/url's
`u.port`, `u.portOrDefault()` and `url.defaultPort(s)` give a `Port`.
`print(u.port ?: 0)` compiles unchanged too, and prints the same way.
No consumer imports `lsc/url`. Write `u.port?.number` where the number
is meant. `json.decode` of a type that holds lsc/url's `Url` now gives a
`json.DecodeError` for a port outside 0..65535, where the old
`int | null` port took any number.

Not loud: ☑️ what `print` shows and which numbers `json.decode` accepts
are values at run time, which no compile error can flag; no consumer
imports lsc/url (the maintainers, Nov 6).
