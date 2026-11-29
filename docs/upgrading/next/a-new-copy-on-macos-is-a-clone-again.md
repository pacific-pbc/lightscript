---
kind: behaviour
fix: none
pr: 16948
---

# On macOS, a new `fs.copyFile` copy is an APFS clone again

Item 18 of the next release's behaviour changes had made every
copy on macOS read and write all its bytes, and said the clone was to
come back.

1. What changed. A copy without `overwrite:` is made by a raw
   `fclonefileat` where the file system can, under a new name beside the
   destination, which it then takes by a rename that refuses anything
   there (docs/m11-files.md, "Copying a file", item 6).
2. What they see. Such a copy on APFS takes no new space until either
   file changes, and no time to write the bytes. It keeps the source's
   extended attributes, `com.apple.quarantine` among them. It does not
   keep the source's ACL: it takes what its folder passes down, as
   before. Its mode, its modified time and its file flags are as before:
   a source's flag is not copied, also one set while the copy runs. A
   crash during the copy, or `uchg` or `uappnd` set on the source while
   it runs, can leave a `.lsc-copy-` name beside it.
3. What to do. Nothing, unless a program copied a file to lose its
   extended attributes: read and write that one with `fs.readBytes` and
   `fs.writeBytes`.

## Behaviour change

On macOS, a new `fs.copyFile` copy on APFS is a clone again (next
release): it shares the source's blocks and keeps the source's
extended attributes, but not its ACL. A copy with `overwrite:`, to
another volume or a file system with no clones, to the very path
`fs.write` is narrowed to, or of a file with a file flag, set-user-ID,
set-group-ID, sticky or a mode its owner cannot read is still read and
written, and keeps no extended attribute.

Not loud: ☑️ the copy's bytes, mode and times are the same, and only its
disk use, its time and its extended attributes differ on macOS, as they
did before item 18, which no compile error can see (Nov 22; the language team reviews).
