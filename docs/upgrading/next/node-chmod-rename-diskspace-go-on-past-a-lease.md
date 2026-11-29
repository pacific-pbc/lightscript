---
kind: behaviour
fix: none
pr: 9862
---

# On node, chmod, rename and a narrowed diskSpace go on past a lease; a leased lock file says so

1. What changed. On Linux, with `--target node`, `fs.chmod` and
   `fs.rename(from, to, noReplace: true)` failed with a bare `I/O failed`
   when another process held a lease (fcntl `F_SETLEASE`, as nfsd and
   Samba take) on the file. So did `fs.diskSpace` under `fs.under`. Each
   of these opens the file only on the way to its real work, and native
   builds already go on past a lease. Now node does too: the call
   succeeds, as it does natively. Under Node's permission model, narrowed
   `diskSpace` requires a read grant covering `/proc/self/fd`; without
   it, the call returns `I/O failed`. With the necessary grants, the new
   success behaviour applies. Natively, `fs.tryLock` and `fs.lock`
   failed with a bare `I/O failed` when their lock file was under a
   conflicting lease. They now give `I/O failed: another process holds a
   lease (EWOULDBLOCK)`, an `OtherIoError`, as `fs.open` does
   (docs/upgrading/next/a-leased-file-open-names-the-lease.md).
2. What they see. On node, a chmod, rename or narrowed disk-space call
   that failed on a leased file now succeeds. A lock call on a leased
   lock file has a longer message; the member and the `I/O failed`
   prefix are unchanged. On node on Linux, `fs.diskSpace` under
   `fs.under` of a file without read permission, or of a socket or a
   device that its old read-only open refused, now succeeds, as
   natively, where it gave a `PermissionError` or `I/O failed`. Its open
   is O_PATH, which needs no read permission and does not open the file
   for reading. Under Node's permission model, narrowed `diskSpace`
   requires a read grant covering `/proc/self/fd`; without it, the call
   returns `I/O failed` (also for a mode-0000 file, which gave a
   `PermissionError` before). With the necessary grants, the new success
   behaviour applies.
3. What to do. Nothing. A program that matched the bare `I/O failed` of a
   lock call should match the member or the new message. A program run
   under Node's permission model that needs a narrowed `diskSpace`
   grants read access covering `/proc/self/fd` (for example
   `--allow-fs-read=/proc`).

## Behaviour change

On Linux, on node, `fs.chmod`, `fs.rename(noReplace: true)` and
`fs.diskSpace` under `fs.under` succeed on a file under another
process's lease, as native's do, where they gave `I/O failed`. A narrowed
`fs.diskSpace` now opens with O_PATH, so on a file without read
permission, or a socket or a device that its old read-only open refused,
it succeeds, as native's does, where it gave a `PermissionError` or
`I/O failed`. Under Node's permission model, narrowed `diskSpace`
requires a read grant covering `/proc/self/fd`; without it, the call
returns `I/O failed` (on a mode-0000 file too, where it was a
`PermissionError`). With the necessary grants, the new success behaviour
applies. Natively, `fs.tryLock` and `fs.lock` on a lock file under a
conflicting lease give `I/O failed: another process holds a lease
(EWOULDBLOCK)` where they gave `I/O failed`.

Not loud: ☑️ Leases, file types, filesystem permissions and node's
permission grants are runtime facts, so no compile error identifies the
affected calls; the node calls now succeed as native's do (a narrowed
diskSpace under the permission model given a read grant covering
/proc/self/fd), though on node chmod's and rename's open still starts
the holder's lease break, which native's do not, and the lock error
keeps its member and prefix (the process and OS team's follow-up, Nov 16).
