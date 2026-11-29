---
kind: break
fix: none
pr: 24586
---

# lsc/web: `web.BadRequest` has a `kind`, so a `BadRequest(...)` literal names one

1. What changed. `web.BadRequest`, what `web.decodeRoute<U>` gives for a
   request whose fields don't read, has a fourth field, `kind`, a
   `web.BadKind`: `.missing` (the field `field` names, which the route's
   struct needs, wasn't sent), `.invalid` (a field doesn't read as its
   type, or `limit` or `cursor` doesn't read) or `.malformed` (the body
   isn't UTF-8 or JSON, or is empty where the struct needs a member). An
   app can answer a missing field in its own words, as
   `if asked.kind == .missing and asked.field == "agent":`, and keep
   `message` for the rest. `message`, `code`, `field` and `.problem()`
   are unchanged. Also new: `web.routeNames<U>()`, the names of
   `web.routeTable<U>()`'s rows (docs/l10-web.md, "Typed server").
2. What they see. A `web.BadRequest(message: ..., code: ..., field: ...)`
   literal no longer compiles: it names no `kind`.
3. Who it hits. Code that builds a `BadRequest` itself; `decodeRoute`'s
   callers, which only read one, are unchanged. None outside lib/web in
   this repository (the mail tool and examples/web-notes read one).
4. What to do. Add `kind: .invalid` (or `.missing`, `.malformed`, as the
   case is) to the literal.
