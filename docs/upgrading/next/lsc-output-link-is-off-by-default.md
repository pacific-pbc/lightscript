---
kind: behaviour
fix: none
pr: 40379
---

# `LSC_OUTPUT_LINK` is off by default: `lsc build -o` on ext4 is a copy of the build cache's entry, not a read-only hard link of it

1. What changed. Where no clone can be made (ext4), `lsc build -o out`
   makes `out` a copy of the build cache's entry (`copy_file_range`,
   inside the kernel), a file of its own with mode 0755, rather than a
   read-only (0555) hard link of the entry. `LSC_OUTPUT_LINK=on` brings
   the link back; unset or `off` leaves it out. A clone (btrfs, xfs,
   APFS) is unchanged.
2. Why. The link is the entry's own file, which the OS sandbox can't
   hold. A confined start with `fs.write` (`proc.start(confine:)`,
   `lsc run --os-sandbox`) removes each file in lsc's folder that has a
   second name, so that no name a confined child may write reaches a
   file lsc keeps: each such start removed every linked entry, and the
   next build of those sources was a miss. And the removal runs only at
   the start: a confined child with `fs.write` where `out` is, alive
   when the link is made, may `chmod u+w out`, write it in place, set
   its mtime back and `chmod 0555` it again, and a later build served
   those bytes as a hit, since a hit checks the entry's size, inode,
   mtime and mode.
3. Who it hits. A script that counted on `out` being 0555, or on `out`
   and the entry being one file; one that worked around the 0555 (a
   `chmod u+w` or `rm -f` before a write) still works.
4. What to do. Nothing, as a rule. Set `LSC_OUTPUT_LINK=on` only for
   builds whose `out` no confined child may write, and where the written
   bytes the link saves matter.

## Behaviour change

On ext4, `lsc build -o out` writes `out` as a copy of the build cache's
entry, mode 0755, rather than a read-only (0555) hard link of it: a
write to `out` in place (`strip`, `patchelf`, `objcopy`) works again
without a `chmod`, and changes only `out`, never the entry. The build
writes the program's bytes a second time (inside the kernel), which the
link saved. `LSC_OUTPUT_LINK=on` gives the link, as before.

Not loud: whether `out` is a link or a copy is what the file system
holds after a build, outside any program lsc compiles, so no compile
error can catch it; ☑️ the maintainers, Dec 9 2026 (the link off by
default, for the OS sandbox).
