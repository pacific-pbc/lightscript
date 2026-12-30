---
kind: behaviour
fix: none
pr: 39995
---

# Exclusive rename rejects existing macOS aliases

1. What changed. `d.rename(from, to, noReplace: true)` on Apple Silicon
   macOS, and `fs.rename(..., noReplace: true)`, check the source and then
   destination without following links
   before issuing one `RENAME_EXCL`. Existing destinations, including case
   and Unicode aliases of the source, give `ExistsError` without mutation.
   A missing source gives `NotFoundError` even if the destination exists.
   Linux and default or explicit-false rename do not change.
2. What they see. A case-insensitive macOS volume previously acknowledged
   an exclusive rename over an existing source alias. It now refuses it.
   Absent-target publication remains supported on ordinary insensitive APFS.
   The non-mutating checks retry EINTR; other errors are definite, not
   `UncertainError`;
   EIO or EINTR from the mutating rename itself remains uncertain.
3. Who it hits. Native macOS callers of `DirHandle.rename(noReplace: true)`
   or path-based `fs.rename(noReplace: true)`.
   Darwin explicitly permits same-vnode, same-parent exclusive renames on
   insensitive file systems. The prechecks reject aliases already present,
   while the exclusive syscall refuses concurrent distinct-file targets.
4. What to do. Callers needing to exclude concurrent same-vnode alias
   creation or source substitution must cooperatively own both names for
   the entire awaited call. A writer linking the source at the destination,
   or replacing the source between checks and rename, can still reach
   Darwin's same-vnode exception. This is not an unconditional hostile-writer
   or inode-conditional primitive. No replacing or link/unlink fallback is
   added to `DirHandle.rename`. The existing unsupported-only path-based
   link/unlink fallback remains unchanged.

## Behaviour change

Exclusive rename on macOS (`DirHandle.rename` and `fs.rename` with
`noReplace: true`) now refuses pre-existing source aliases rather than
reporting success. Source lookup precedes destination lookup;
this also defines missing-source error precedence. Case-insensitive volumes
remain supported, subject to the documented concurrent same-vnode edge.

Not loud: ☑️ lsl-compfix, Dec 7, 2026: the refusal depends on directory
entries at run time, which a compile-time diagnostic cannot see.
Existing compiled callers already receive `IoError`.
