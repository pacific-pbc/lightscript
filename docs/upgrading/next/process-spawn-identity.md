---
kind: new
fix: none
pr: 39762
---

# Process keeps its Linux spawn identity

`p.identity: str | null` captures the child's lossless
`linux:<boot_id>:<uint64 pidfs_inode>` inside `proc.start`, before its reaper
can consume even an immediately exited child. Repeated reads and reads
after `p.wait()` retain the same value. No later `proc.attach(p)` race is
needed to obtain it. Kernels without pidfs identity (normally Linux before 6.9), Node or capture failure give
null, without losing a successful Process or changing its wait status.

Null means unknown, not no child or ended. Guard nonnull before using it
as `proc.attach(pid, identity: id)`: null there remains the existing
wildcard for the current PID. A string or constructible `proc.Handle` is
not an own-child end proof: only the original Process's successful wait
joins the exact child (not descendants). Executable-not-found at exec means
no target executable ran; a generic start IoError can occur after spawn
and must not be interpreted as no child or completion.
