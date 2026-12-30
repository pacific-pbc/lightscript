---
kind: new
fix: none
pr: 770
---

# Cleanups: `fs.removeOnExit` and `p.stopOnExit()`, and SIGTERM runs them first (L3.5)

From `lsc/errors-cleanups`.

1. What changed. `fs.removeOnExit(path)` (needs `fs.write`, gives
   `Cleanup | IoError`, takes no wait mark) and `p.stopOnExit()` (gives
   `Cleanup`) register cleanups, which the runtime runs, newest first,
   when the program ends: when `main` returns, on an abort (the heap
   budget, the stack budget or a deadlock), and, natively, on SIGHUP,
   SIGINT or SIGTERM. `now c.cancel()` takes one back.
   docs/reference.md, "Cleanups". `Cleanup` is a new built-in name,
   which a program's own top-level item may not take: `lsc fix` renames
   one `MyCleanup` (docs/upgrading/next/builtin-names-reserved.md).
2. What they see. In a native program that registers a cleanup and
   does not hold `signals`, SIGTERM, SIGINT and SIGHUP run its cleanups
   first, then end it by the same signal, so a parent still sees death
   by that signal; a stop takes up to about a second more for a child
   that ignores SIGTERM. On node, the signals end the program at once,
   as before, without its cleanups (docs/reference.md, "Cleanups", item
   7). A failed cleanup writes `lsc: cleanup failed: ...` on stderr and
   makes an exit status of 0 into 1. A program that registers none runs
   as before. `Cleanup` is a new built-in type name ("Changes you may
   need to act on", item 3); no consumer declares one. A native macOS
   build of a program that registers a cleanup builds too
   (docs/upgrading/next/cleanups-build-for-macos.md).
3. Who it hits. Nobody yet: no consumer calls them (a scan of the
   downstream projects' checkouts, Nov 5).
4. What to do. Nothing. A program that removes its socket's path or
   stops a helper by hand before it returns can register a cleanup
   instead, which also runs on an abort or a SIGTERM.
