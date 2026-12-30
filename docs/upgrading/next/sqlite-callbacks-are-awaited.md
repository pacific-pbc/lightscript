---
kind: break
fix: none
pr: 41522
---

# SQLite callbacks finish before their callers continue

1. What changed. SQLite `os.ErrorObserver.beforeError` and `os.ShmWrap.wrap`
   now declare `waits`. Their callers await the callback, without spawning
   or detaching a task. Error notification still finishes before existing
   cleanup and observer-state restoration.
2. Public effects. `api.Database.prepare`, the exported `vm.prepare`, and
   `btree.Btree.told`, `pager.Pager.told` and `wal.Wal.told` now declare
   `waits`. Calls need a wait even when a concrete observer is synchronous.
   Existing SQLite, disk, reader, registry and NoteDB waiting operations
   are explicitly awaited inside their library bodies too. That can expose
   ordinary calls which previously escaped the legacy body-based wait
   check, including callers of already-declared waiting `query` and `exec`.
3. What to do. Recheck actual entry points and callers after upgrading.
   Change `result = call(...)` to `result <= call(...)`, and discarded
   calls to `await call(...)`. Keep receiver mutation markers, for example
   `prepared <= now db.prepare(sql, 0)`; `now` alone does not await a call.
   Preserve value/error handling of returned or nested calls with an
   expression await. Follow the wait chain through helpers; do not remove
   callbacks, drop errors or detach tasks to silence a diagnostic.
4. Declared-only checking remains opt-in. `LSC_WAITS_DECLARED_ONLY` still
   defaults to `off`, which does not disable the ordinary wait-binding
   check or make these effect changes source-compatible. In `on` or
   `verify`, annotate affected enclosing functions and implementations
   with `waits`; a pure implementation can satisfy a waiting interface.
   `lsc fix --waits` adds declarations, not a complete body migration.
   Recheck programs after running the fixer. Immutable compiler pins
   encounter this deliberate break when upgraded, not before.

Loud: existing waiting-call and transitive diagnostics are covered by
`tests/errors/s9-plain-call-waits.lsc`.
