---
kind: break
fix: none
pr: 26197
---

# lsc/web: `web.decodeRoute` reads a form body and `@cookie` fields; lsc/push's `deviceCookie` is gone

1. What changed.
   1. `web.decodeRoute<U>(routed)` reads a route's body as a form where
      its Content-Type is `application/x-www-form-urlencoded`, filling
      the same fields as JSON by their JSON names (WHATWG parsing: `+` is
      a space, then percent-decoding; a name given twice for a field that
      is not a `List` is a 400 naming it). A field that says
      `@cookie("<name>")` reads that cookie, and never a body member, form
      field or query parameter. New: `web.cookies(headers)` and
      `web.cookie(headers, name)`, and the annotation `@cookie`
      (docs/l10-web.md, "Typed server").
   2. lsc/push's routes decode through it: `push.deviceCookie` and the
      private `formRequest` are removed. `SubscribeRequest` has a field
      `previews: str | null`, a form's `previews` preference.
2. What they see. A call of `push.deviceCookie(headers, name)` no longer
   compiles: lsc/push has no `deviceCookie`.
3. Who it hits. Apps that read lsc/push's device cookie themselves: none
   in this repository; two downstream apps call `thisDevice`,
   `deviceOf` and `deviceRows`, which are unchanged.
4. What to do. Read the cookie with `web.cookie(headers, mount.cookie)`
   and check it with `push.validDeviceId`.

## Behaviour change

lsc/push's form posts: a form field no route struct has (not only the
mount's `form_fields`) is ignored rather than refused with 400; a
`pref.<name>` field is ignored (a form gives only `previews`); and of two
device cookies of the mount's name, the first is read, not the last (a
`__Host-` cookie has one path, so a browser sends one). A route's
`multipart/form-data` body is a 400 `malformed_form` rather than a JSON
decode's `malformed_json`.

Not loud: ☑️ each is a run-time answer to a request's body or cookies,
which no compile error can see.
