---
kind: break
fix: none
pr: 21507
---

# `web.app` needs its auth choice: `web.requireAuth()` or `web.noAuth(why)`

1. What changed. `web.app(name, version, ops, auth)` takes `auth` with no
   default. A blank `why` in `web.noAuth(why)` or `now app.noAuth(why)`
   reads "no reason given".
2. What they see. `web.app("notes", "1.0.0", ops())` is a compile error:
   the call lacks the argument `auth`.
3. Who it hits. An lsc/web app that states no auth choice: none in
   LightScript or the downstream projects (each states it).
4. What to do. Pass `web.requireAuth()` for an app that checks
   credentials, or `web.noAuth("<what keeps it safe>")` for one that
   doesn't, such as "local only: binds 127.0.0.1".

## Behaviour change

`web.app` takes the app's auth choice, `web.requireAuth()` or
`web.noAuth(why)`, with no default.

Loud: "`lsc/web.app` takes 4 arguments, found 3" at each `web.app` call without it (`tests/errors/web-app-without-auth.lsc`).
