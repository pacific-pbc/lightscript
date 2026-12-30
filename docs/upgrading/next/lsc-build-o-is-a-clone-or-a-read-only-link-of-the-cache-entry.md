---
kind: behaviour
fix: none
pr: 37690
---

# `lsc build -o` is a clone or a copy of the build cache's entry, or on ext4 with `LSC_OUTPUT_LINK=on` a read-only hard link of it, rather than a second write of the program

From the warm-build write count: a warm one-function edit of a large app
wrote its 199 MB program twice, once into the build cache and once to
`-o`.

1. What changed.
   1. Where the build cache keeps the program, a native `lsc build -o`
      makes `-o` from the cache's entry instead of writing the bytes
      again, the first way that works of: a clone (`fs.clone`: btrfs,
      xfs), which shares the entry's blocks and is a file of its
      own; where `LSC_OUTPUT_LINK=on` (off by default), a hard link
      (`fs.link`) of the entry, made read-only (mode 0555), where no clone
      can be made (ext4); a copy inside the kernel (`fs.copyFile`); and
      the write, as before. A clone or a copy is a file of its own, mode
      0755, as `-o` was; a link is the entry itself.
      An arm64 macOS program is signed under `-o`'s name after the
      cache, so it is written as before.
   2. Where it is a hard link, `-o` and the entry are one file with mode
      0555. A write to `-o` in place, as `strip out`, `patchelf` or
      `objcopy` make, fails with EACCES (non-root), rather than change
      what the cache serves. A build serves an entry only while its size,
      inode, mtime and mode are the ones it recorded, so a write that gets
      through is a miss, rebuilt, unless the writer also sets the mtime
      back (as `objcopy -p` or `touch -r` can).
   3. `LSC_OUTPUT_LINK` unset or `off`, the default, leaves the link out
      (clone, copy, then write). The link shares the entry's inode with
      `out`, which the OS sandbox can't hold: a confined start with
      `fs.write` removes each file in lsc's folder that has a second
      name, so each such start drops the linked entries, and a confined
      child with `fs.write` where `out` is, alive while it is linked,
      could rewrite the entry (see
      docs/upgrading/next/lsc-output-link-is-off-by-default.md).
      `LSC_OUTPUT_FROM_ENTRY=off` leaves all three ways out and writes
      the bytes, as before.

## Behaviour change

On a file system with no clone (ext4), where `out` is on the same file
system as the build cache, `lsc build -o out` with `LSC_OUTPUT_LINK=on`
makes `out` a read-only (0555) hard link of the build cache's entry; by
default `out` is a copy, mode 0755, as before. With the link, a script that
writes `out` in place after the build (`strip out`, `patchelf`,
`objcopy`, `cp other out`) gets EACCES, as a non-root user; run it on a
writable copy (`cp out out.mine && chmod u+w out.mine`), or build
without `LSC_OUTPUT_LINK=on`. A `chmod` or `touch` of `out` changes the entry
too: a new mtime, or a mode other than 0555 or 0700, makes the next
build of those sources a miss that rebuilds it. Removing `out`, or
moving another file over it, works as before. A copy keeps the mode
unless told otherwise (`cp`, `cp -p`, Rust's `std::fs::copy`, `gzip
-k`), so it is 0555 too, and a later write into the copy also gets
EACCES: write a new file and move it over the copy, or `chmod u+w` the
copy first.

Not loud: what a script does with a built file after the build is
outside any program lsc compiles, so no compile error can catch it; the
maintainers' own scripts were swept for it before the link went on;
☑️ the maintainers, Nov 29 2026 (the 0555 hard link behind
`LSC_OUTPUT_LINK`).
