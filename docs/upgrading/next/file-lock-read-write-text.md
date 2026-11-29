---
kind: break
fix: none
pr: 20656
---

# `readText` and `writeText` are built-in methods of a `FileLock`

1. What changed. A held `FileLock` has `lock.readText()` and
   `lock.writeText(text)`, which read and write the lock file's own text on
   the lock's descriptor (docs/file-lock.md, "The lock file's text").
   `readText` and `writeText` are built-in method names of a `FileLock` now.
2. What they see. A call `lock.writeText(s)` or `lock.readText()` on a
   `FileLock`, beside the root module's own `fn writeText(l: FileLock, s:
   String)` or `fn readText(l: FileLock)`, reached your function before
   this release. Now it is an error that names the built-in method and your
   function, and says to write `writeText(lock, s)` (or `readText(lock)`)
   to call yours. `lsc migrate` does not rewrite it.
3. What to write. To call your own function, write the plain call,
   `writeText(lock, s)`. Or rename your function, or use the built-in
   method instead.
4. No call that compiles today does anything different: each one above is
   now a compile error. Neither this tree nor a downstream project's main (Nov 24) has
   an own `readText` or `writeText` that takes a `FileLock`. Both have own
   `readText` functions on other types, which this doesn't touch.
