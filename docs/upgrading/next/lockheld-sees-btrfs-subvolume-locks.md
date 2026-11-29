---
kind: behaviour
fix: none
pr: 21908
---

# `fs.lockHeld` sees a lock held on a btrfs subvolume

1. What changed. On Linux, `fs.lockHeld(path)` now finds a file's device
   from its mount, as /proc/locks names it (docs/file-lock.md, "Whether a
   lock is held"). On a btrfs subvolume, fstat gives a device of the
   subvolume's own, so before this the answer there was always `false`,
   even while another open held the lock.
2. What they see. On a btrfs subvolume, `fs.lockHeld` of a held lock is
   `true` where it was `false`. Through `lsc/store`'s `peekLock`, a status
   read there says `Busy` where it said `Free`.
3. Who it hits. A program whose lock files sit on a btrfs subvolume and
   that reads `fs.lockHeld` or `peekLock`. In this tree that is
   lsc/store's `peekLock`, read by a backup tool's lock checks, so on
   btrfs its status now says a held pull lock is held, and an agent
   tool's wait line, which on btrfs now prints while another run holds
   that tool's ledger lock. Off btrfs the device now comes
   from the mount too; on ext4, the one file system run, it equals
   fstat's, so nothing changes there.
4. What to do. Nothing in code. A check that expected `Free` while a
   writer ran on btrfs now gets `Busy`, the answer it meant to give.

## Behaviour change

On Linux, `fs.lockHeld` now sees a lock held on a btrfs subvolume, where it
answered `false` before: it takes the file's device from its mount,
as /proc/locks names it, not from fstat. `lsc/store`'s `peekLock` reads
`Busy` there where it read `Free`.

Not loud: ☑️ the answer depends on the file system a path sits on at run
time, which no compile error can see, and the new answer is the true one
(review follow-up 2, the process-wait team, Nov 24 2026).
