---
kind: behaviour
fix: none
pr: 40398
---

# A build cache entry is checked by its status change time too, and a confined start no longer walks `build/`

1. What changed. A build cache hit now checks the entry's status change
   time (st_ctime) beside its size, inode and modification time, and
   checks the whole identity again after it reads the entry's bytes. A
   confined start with `fs.write` (`proc.start(confine:)`, `lsc run
   --os-sandbox`) no longer walks `build/`, `tmp/`, `pkg/` or `seeds/`
   in lsc's folder for files with a second name; it still walks the rest
   (`pin/` and any folder it doesn't know; `run/` too until a later
   change, which its own entry describes).
   Each entry's meta file, `<key>.meta`, is read only where its seal is
   that of its bytes: `<key>.id` beside it, a symbolic link whose target
   is the base64url of the meta file's sha256 (43 characters, naming no
   file), which a confined child can neither write nor replace. `-o`'s
   output records (`outputs/<hash>`) and the import memo
   (`imports-memo-2`) have one each too, `<record>.id`.
2. What they see. The first build of each program after the upgrade is
   a miss (each entry's meta file holds three fields and no seal, which
   no longer name the entry) and stores the entry again, and so is the
   first `lsc run` of each kept program; the builds and runs after it hit
   as before. A cache filled by an lsc built from main between the two
   changes (with the status change time but no seals) misses once more in
   the same way. Each entry now has a third name in the cache's folder,
   `<key>.id`; a tool that lists the folder sees it as a symbolic link
   that names no file (`stat` gives `No such file or directory`, `lstat`
   reads it), and the cache's own prune removes it with its entry.
   A confined start with `fs.write` no longer costs more as the build
   cache grows; on the shared PR hosts it fell from 75 to 410 ms more
   than one without `fs.write` to about 44 ms more (a preview: one job
   each side, not alternated).
3. Who it hits. Anyone with a build cache: one rebuild of each program.
   A hard link of a build cache entry made outside lsc's folder (`ln`,
   `cp -l`) now stays at a confined start, and the next build of that
   program is a miss, as the link sets the entry's status change time,
   and stores the entry again. With
   `LSC_OUTPUT_LINK=on`, removing or replacing `-o` (its second name) makes
   the next build of those sources a miss once. A package folder that
   holds lsc's own cache (an `XDG_CACHE_HOME`, or with it unset a `HOME`,
   inside it) now fails `lsc pkg lock`, as a package holds only files and
   folders and the seals are symbolic links; before, the lock hashed lsc's
   cache files into the package (item 4).
4. What to do. Nothing, unless lsc's cache folder sits inside a package's
   folder (item 3): set `XDG_CACHE_HOME` to a folder outside the package.
   A tool that writes a build cache entry's meta file itself must write
   the fourth field, the status change time in ns,
   after the program's last rename, link or chmod, and then seal it: make
   a symbolic link whose target is the unpadded base64url of the sha256 of
   the meta file's bytes under a new name, and rename it over `<key>.id`.
   A tool that copies or backs up the cache should copy `<key>.id` as a
   link (`cp -P`, `rsync -l`), not follow it.

## Behaviour change

What lsc serves from its build cache is now held by the entry's status
change time, which a write, chmod, utimensat, link or unlink through any
name of the file sets to the time now and no call sets back: a confined
child that writes an entry through a hard link, keeping the size and
setting the mtime and mode back, can't get its bytes served; and the
meta file that records that time is sealed by a symbolic link the child
can't write or replace, so writing the program's new identity into it,
through a link or a descriptor it holds, is a miss too. That is
what lets a confined start leave `build/` out of its walk for second
names, which was most of its cost on shared hosts (a lsc folder of 32,584
entries, 93% of them in `build/`).

Not loud: a miss is a rebuild, which no compile error can show; ☑️ the
maintainers, Dec 9 2026 (`build/` out of the walk, with the status
change time standing in for it).
