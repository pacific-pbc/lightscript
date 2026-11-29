---
kind: behaviour
fix: none
pr: 21369
---

# An lsc/web route refuses a body that is not JSON; every app states its auth choice

From the lsc/web JSON-body change.

1. What changed.
   1. A request other than `GET` or `HEAD` with a body, on one of an
      app's own routes, is 415 `unsupported_media_type` unless its
      Content-Type is `application/json` (any parameters, any case). `/api`
      already did this. `now app.anyBody(name, why)` lets every route
      named `name`, added before or after, take any body, for the reason
      `why`.
   2. `web.app` takes the app's auth choice as a fourth argument:
      `web.requireAuth()` or `web.noAuth(why)`; `now app.noAuth(why)` sets
      it later, as `now app.requireAuth()` does. Leaving it out is still
      allowed; a later release makes it a compile error.
2. What they see. A `POST` to a route with `Content-Type: text/plain`, a
   form or no Content-Type, and a body, gets a 415 problem, "send the body
   as Content-Type: application/json", and no handler runs. Under
   `requireAuth`, an unauthenticated one still gets 401 first. A request
   with no body needs no Content-Type.
3. Who it hits. An lsc/web app whose route reads a body that is not JSON
   (an upload, a form, plain text): a search of LightScript and its
   downstream projects finds none. The mail server logs such a
   request and serves it as before, for now; its client sends
   `Content-Type: application/json` with every body.
4. What to do. Send JSON bodies with `Content-Type: application/json`, or
   mark the route `now app.anyBody("<route name>", "<why>")`. State the
   app's auth choice in `web.app(...)`.

## Behaviour change

An lsc/web route refuses, with 415, a body whose Content-Type is not
`application/json` on any method but `GET` and `HEAD`, unless the app
marks it `anyBody`. `web.app` takes an optional auth choice,
`web.requireAuth()` or `web.noAuth(why)`, which becomes required.

Not loud: ☑️ the Content-Type is a run-time property of a request, which no
compile error can see; the auth choice turns loud when it becomes
required.
