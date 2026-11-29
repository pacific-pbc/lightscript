---
kind: behaviour
fix: none
pr: 9865
---

# `openBeneath` under a seccomp filter that refuses openat2 says so

1. What changed. On Linux, `d.openBeneath(path)` and
   `d.openDirBeneath(path)` under a seccomp filter that refuses openat2
   with EPERM, as container profiles written before Linux 5.6 do, failed
   with a `PermissionError`, `permission denied`, as if the path were
   not allowed. On EPERM the call now tries one openat2 with a `size` of
   0, which the kernel itself refuses with EINVAL before any path or
   permission check; where that gives EPERM too, the error is an
   `UnsupportedError`, `openat2 is refused by this process's seccomp
   filter`. If the probe does not repeat EPERM, the error stays
   `permission denied`; this does not identify its source. macOS and
   node are unchanged.
2. What they see. A program that tests `is PermissionError`, or compares
   the message with `permission denied`, for an `openBeneath` that a
   seccomp filter refuses no longer matches; one that tests
   `is UnsupportedError`, as for a kernel before 5.6, now catches it.
3. What to do. Treat the `UnsupportedError` as a missing openat2, as for
   Linux before 5.6: run where openat2 is allowed, or fall back to
   another design that does not need a walk beneath the held directory.

## Behaviour change

On Linux, `d.openBeneath` and `d.openDirBeneath` under a seccomp filter
that refuses openat2 with EPERM give `openat2 is refused by this
process's seccomp filter`, an `UnsupportedError`, where they gave
`permission denied`, a `PermissionError`.

Not loud: ☑️ whether a seccomp filter refuses openat2 is a run-time fact
of the process's environment that no compile error can reach
(Nov 16).
