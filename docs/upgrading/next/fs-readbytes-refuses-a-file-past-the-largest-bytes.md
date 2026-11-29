---
kind: behaviour
fix: none
pr: 8984
---

# fs.readBytes refuses a file past the largest Bytes

1. What changed. `fs.readBytes(path)` of a file larger than the largest
   `Bytes`, 2,147,483,647 bytes, read it whole into one buffer: a native
   build of main 0ae6f3b1 on a CI host (Nov 15) read a sparse 3 GiB file
   as a `Bytes` of 3,221,225,472, longer than any `Bytes` may be. The
   supported Bytes length is at most 2^31 - 1; the unchecked read stored
   a larger value in `Span.length`, which runtime consumers that validate
   byte lengths reject. Now a native build's read fails with a
   `TooLargeError` (kind `tooLarge`), "the file is larger than 2147483647 bytes, the
   largest Bytes", before it takes any buffer, where the file's size says
   so; a file that grows past the limit while it is read fails the same
   way once it does. `FileHandle.readAt` already refused a result past
   that limit, with `out of memory budget`.
2. What they see. A file up to 2,147,483,647 bytes reads as before. A
   larger one gives a `TooLargeError` whose message is "the file is
   larger than 2147483647 bytes, the largest Bytes"
   (tests/programs/read-bytes-too-large.lsc).

3. Who it hits. Only programs that read a file of 2 GiB or more whole.
4. What to do. Read such a file in pieces with a `FileHandle`
   (`fs.open`, then `f.readAt(offset, n)` for each piece).

## Behaviour change

Natively, `fs.readBytes` of a file larger than 2,147,483,647 bytes fails with a
`TooLargeError`, where it gave a `Bytes` longer than the largest one.

Not loud: ☑️ a file's size is a run-time fact that no compile error can
reach; the read gave a value past the language's own limit, which the
change refuses as `FileHandle.readAt` does (Nov 15).
