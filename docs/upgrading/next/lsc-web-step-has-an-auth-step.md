---
kind: break
fix: none
pr: 20429
---

# lsc/web: `web.Step` has a fourth member, `web.Auth`, the auth step

1. What changed. `web.Step`, what `App.begin` gives, is
   `Reply | Call | Routed | Auth`. An app that calls `requireAuth()` gets
   an `Auth` for every operation and route not marked public, admits it
   with `now app.admit(auth, principal, tenant)` or refuses it with
   `now app.deny(auth, problem)` (docs/l10-web.md, "Authentication").
   An app that never calls `requireAuth()` never gets one, so what it
   serves is unchanged. Also new: `app.forWorker(n)`,
   `app.publicRoute(...)`, `op.withPublic()`, `web.credentialsOf(req)`,
   and `""` as `app.api_path` or `app.mcp_path` serves no surface there.
2. What they see. An `if step:` whose arms cover the old three members,
   used as a value or as a statement, no longer compiles:

   ```
   error: `if` does not handle `web.Auth`
     help: add a case for it, as in `| is web.Auth: ...`, or end with `| else: ...`
   ```

3. Who it hits. Users of lsc/web: lib/web's and lib/catalog_web's own
   tests and examples/web-notes (updated here) and an internal service,
   which moves onto it in the change after this one. No consumer
   repository imports lsc/web (survey of Nov 21).
4. What to do. Add `| is web.Auth: now app.deny(step, web.problem(401, "unauthenticated", "..."))`
   to the `if`, or call `requireAuth()` and admit as the docs show.
