---
kind: new
fix: none
pr: 21648
---

# A struct declares its route with `@route`, and `web.call<T>` calls it typed

From the web library team's routes design.

1. What changed. `@route(post: "/v1/ack", reply: AckResult)` on a struct
   declares the route that struct is the request of (docs/l10-web.md,
   "Typed client"), and `web.call<AckRequest>(client, req, timeout_ms:
   30000)` sends it and gives `AckResult | web.Refused | web.BadReply |
   web.SendFailed`. `web.request<T>` and `web.reply<T>` give the request
   and read a reply apart, and `web.send` and `web.callText` send. An
   annotation argument may now be a type, as `reply: List<Delivery>`.
2. What they see. Nothing changes in a program that writes no `@route`
   and calls none of these. `@route` and `web.call<T>` were compile errors
   before (an unknown annotation, and a method that takes no type).
3. Who it hits. A package that depends on `lsc/web` and has a
   `package.lock`: lsc/web now declares `net?` and `clock?`, so its lock
   is out of date until `lsc pkg lock .` runs again. Without a grant of
   `net` and `clock` to lsc/web, `web.send`, `web.callText` and
   `web.call<T>` can't be called; everything else works as before.
4. What to do. Run `lsc pkg lock .` in such a package. To call a server,
   grant lsc/web `net` and `clock` in your `package.lsc`'s `Dep(...)`.
