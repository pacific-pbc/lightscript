---
kind: break
fix: lsc fix
pr: 7418
---

# `fs.glob(dir, pattern)` and `fs.diskSpace(path)`

1. What is new (`lsc doc fs`, items 17 and 18): `paths <=
   fs.glob(dir, "**/*.log")` gives the paths under `dir` that a pattern
   of `*`, `?`, `[...]` and `**` matches, relative to `dir` and sorted by
   bytes, as `List<str> | IoError`; it follows no link without `follow:
   true`. Under `fs.under`, a matched link that leads out of the
   narrowing, and any matched link that leads nowhere or round a loop
   (its target inside too, as it can't be shown to be), makes the whole
   glob a `SandboxError`.
   `space <= fs.diskSpace(path)` gives the file system's sizes as a
   `DiskSpace | IoError`: `totalBytes`, `freeBytes`, `availableBytes`,
   `inodes` and `freeInodes`. Both need `fs.read` and run natively and on
   node. They replace `ls` and `find` with a filter, and `df`.
2. What breaks: `DiskSpace` is now a built-in name. A program with a
   top-level type or function of its own named `DiskSpace` gets a compile
   error; `lsc fix` renames it, with its uses. And `fs.glob(...)` and
   `fs.diskSpace(...)` are always the capability's calls, as `fs.walk`'s
   are: on a local or a parameter named `fs` with a method of either name
   they are a compile error that says to rename the local, as `files`.
3. Who it hits: programs with their own `DiskSpace`, or with a local `fs`
   whose type has a `glob` or `diskSpace` method; none in this
   repository.
