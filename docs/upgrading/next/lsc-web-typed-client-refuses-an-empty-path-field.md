---
kind: behaviour
fix: none
pr: lsc/web-derive-fu
---

# lsc/web: the typed client refuses an empty path field before sending

1. What changed. `web.request<T>` and `web.call<T>` refuse a request
   whose `:name` or `*name` field is an empty string, before anything is
   sent: `web.request<T>` gives a `json.JsonError` at the field ("path
   field `action` is empty: the server routes no empty segment, so give
   it a value"), and `web.call<T>` gives it as a `web.SendFailed` whose
   `reached` is false. They built `/v1/home-handover/`, which lsc/web's
   router never routes, so the server answered 404.
2. What they see. A call with an empty path field fails at once, not
   reached, naming the field, where it got the server's 404 as a
   `web.Refused`.
3. Who it hits. Callers that send an empty path value; our mail server's
   clients send none.
4. What to do. Give the field a value, or call a route whose pattern
   has no segment for it.

## Behaviour change

`web.request<T>` and `web.call<T>` refuse an empty string in a `:name`
or `*name` field before sending, naming the field (a `JsonError`, or a
`SendFailed` not reached), where the request went out and the server's
router answered 404 (next release).

Not loud: ☑️ whether a field is empty is known only at run time, which no
compile error can see, and such a request never reached a handler
before either (Nov 25; lib/web/tests/main.lsc holds it).
