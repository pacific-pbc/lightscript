---
kind: behaviour
fix: none
pr: 24586
---

# lsc/web: a `*name` segment takes no empty rest, and `decodeRoute` refuses an empty body its struct needs as malformed

1. What changed. Two things lsc/web's router and typed server did
   against their doc (docs/l10-web.md, "Routes" and "Typed server"):
   1. A pattern's last `*name` segment matched an empty rest, so
      `/files/*rest` served `/files` and `/files/` with `rest` "". It
      now takes at least one character, as `:name` takes no empty
      segment: those two paths are 404 (or the auth step first, under
      `requireAuth()`), unless another route has them.
   2. `web.decodeRoute<U>` read an empty request body as `{}`, so a
      body route whose struct needs a member answered a request with no
      body as that member missing (`invalid_request`). It now refuses
      it as `json.decode` refuses empty text: `malformed_json`, "$:
      expected a JSON value", `kind` `.malformed`, unless the decode
      found a problem other than a missing member, or more than 100
      problems, where the decode's own problems stand. A struct that `{}`
      reads (every member filled by the path, the page or a default)
      still reads from no body.
2. What they see. A request for the bare prefix of a `*name` route is
   answered as a path no route has; an empty body to such a route is a
   400 `malformed_json` where it was a 400 `invalid_request` naming the
   field.
3. Who it hits. Apps on lsc/web's router: the mail tool, whose
   `/v1/machines/*rest` and `/v1/home-handover/*action` already answer
   the bare path with its old 404 (its test_webrouter holds both), and
   which refused an empty body itself before `decodeRoute`.
4. What to do. To serve a bare prefix, give it a route of its own, as
   `now app.route("GET", "/files", "files-root")`.

## Behaviour change

lsc/web's router no longer matches a `*name` segment to an empty rest:
`/files/*rest` serves `/files/a` but neither `/files` nor `/files/`
(next release). `web.decodeRoute<U>` refuses an empty body whose struct
needs a member as `json.decode` refuses empty text, a 400
`malformed_json`, where it read it as `{}` and named the missing member;
where the decode finds another problem, or more than 100, its own
problems stand.
Give a bare prefix a route of its own to serve it.

Not loud: ☑️ both turn on a request's path and body at run time, which
no compile error can see, and each now does what docs/l10-web.md says
(the web library team, Nov 25; lib/web/tests/main.lsc holds both).
