---
kind: new
fix: none
pr: 1237
---

# `fs.swap(a, b)` swaps two files in one step

1. What changed:
   `fs.swap(a, b) -> null | IoError`, with `fs.write`, swaps the two names
   in one step (`renameat2` with `RENAME_EXCHANGE` on Linux,
   `renameatx_np` with `RENAME_SWAP` on macOS). Both must exist. A file
   system that cannot swap gives `IoError` of kind `unsupported`, and so
   does `--target node`, which has no such call; neither moves a file
   (docs/m11-files.md, "Safe writes", item 6.4).
2. What they see. A new call; nothing that compiled changes. `fs` is a
   capability, so no program's own function of that name is hidden.
3. Who it hits. No one.
4. What to do. To replace a file so that a save made before your check
   is not lost, stage the new text beside it, `fs.swap` the two, and
   check that the file swapped out still holds what you read; swap back
   if not. A write after the check through a handle opened earlier is
   still lost, as with any replace by rename, a swap back can fail, and
   the swaps of several files are not one transaction.
