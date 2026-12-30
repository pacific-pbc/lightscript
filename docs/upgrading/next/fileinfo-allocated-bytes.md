---
kind: behaviour
fix: none
pr: 39752
---

# A `FileInfo` gives `allocatedBytes`, the bytes the file system allocated

1. What changed. `FileInfo` has one more field, last:
   `allocatedBytes: int | null`, st_blocks times 512 from the same stat
   as the other fields (docs/m11-files.md, "File information", item
   11). `fs.info`, `fs.info(path, follow: true)`, `fs.listInfo`,
   `fs.walk`, `f.info()`, `d.info()` and `d.infoAt(name)` fill it,
   natively and on node, and `args.executableIdentity()` natively (it
   is `null` on node). `0` is a
   file with no blocks (empty, inline or all hole); `null` is "not
   known" (no st_blocks on the platform, a negative one, or one whose
   bytes would overflow). `size` is unchanged and stays the logical
   length.
2. What they see. Nothing at compile time: a `FileInfo` literal, such
   as a test's fake, may leave the field out, and it is then `null`.
   Every literal written before the field came compiles unchanged.
3. What to write. Nothing. A fake that stands for a real file may give
   the value that file would have, as `allocatedBytes: 4096`.

## Behaviour change

A `FileInfo` from `fs.info`, `fs.listInfo`, `fs.walk` or a held
descriptor now holds `allocatedBytes` (next release). Two `FileInfo`
values of one file that were `==` before can differ now, where the
file system allocated or freed blocks while `size` and the times stayed
(a delayed allocation landing, a hole punched, a deduplication), and
`debugText(info)` ends with `allocatedBytes: <n>` or `allocatedBytes:
null`. A `FileInfo` literal that leaves the field out holds `null`, so a
fake compared with `==` against a real `FileInfo` differs where the
real one has a number. A program that stores an info's `debugText`
writes one more field.

Not loud: ☑️ which infos differ depends on the files at run time,
which no compile error can see, and a compile error for a literal
without the field would break every fake `FileInfo` for a field none of
them uses (the field defaults to `null` in a literal, as `modifiedMs`
has a default).
