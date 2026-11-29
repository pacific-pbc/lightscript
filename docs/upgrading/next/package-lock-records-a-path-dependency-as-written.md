---
kind: behaviour
fix: none
pr: 9031
---

# package.lock preserves a dependency's manifest spelling only when, resolved under the root package's real directory, it reaches the directory the loader read; otherwise it uses the real-path fallback

From a sweep (Nov 16): an agent's scratch packages named
`../../main/lib/wasm`, where `main` was a link to `lightscript`.

1. What changed. `lsc pkg lock` derives a candidate from each
   dependency's path under its importer's candidate folder, starting with
   `.` for the root and resolving `..` lexically. It records that
   candidate where, resolved under the locked package's real folder, it
   reaches the folder read, and a build checks the lock the same way.
   Before, both took real paths from the working folder, so a link on the
   way gave the link's target. Absolute dependency paths and candidate
   spellings that resolve to another folder (a link in the locked
   package's own path), contain a space or newline, or end in a carriage
   return use the real-path fallback; if that fallback cannot round-trip,
   lsc pkg lock fails and preserves the existing lock. Where that check meets a real path with bytes
   that are not UTF-8, lock, `lock --check` and the build all stand
   aside, and an existing lock stays. Every build, including a cache
   hit, checks the current computed path origin and rejects a mismatch
   or a Diagnostic from the spelling check.
2. What they see. A lock that records a dependency's path as spelled
   through a link still holds where that link is a directory at the same
   path, as on a host that a folder was copied to. The candidate
   spelling is independent of the working folder; the recorded origin can differ when a root-path link
   changes the dependency that is loaded, so a lock is the same from any
   working folder except with a link in the locked package's own path
   (item 1). An older lock fails when its
   recorded origin differs from the newly computed origin, with
   "`<name>` is now in `<origin>`, but `<dir>/package.lock` records
   `<recorded>`: run `lsc pkg lock <dir>` and review the diff".
3. Who it hits. Packages whose dependency paths pass through a link, and
   packages whose dependency path leaves a folder and comes back into it
   by name (`../../proj/greet` from `proj/app`, now recorded as written,
   not as `../greet`). Every other lock is unchanged, byte for byte.
4. What to do. Run `lsc pkg lock <dir>` for the invocation you intend to
   build and commit the diff; invocations that load different dependency
   folders require different lock origins.

## Behaviour change

package.lock preserves a dependency's manifest spelling only when,
resolved under the root package's real directory, it reaches the
directory the loader read; otherwise it uses the real-path fallback. A
build compares the lock that way.

Loud: an older lock fails when its recorded origin differs from the
newly computed origin; the diagnostic names `lsc pkg lock`
(`tests/packages.rs`, `the_lock_records_a_path_through_a_link_as_written`).
