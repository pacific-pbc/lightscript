---
kind: behaviour
fix: none
pr: 8006
---

# `fs.open` of a socket gives `not a regular file`, as the doc says, where it gave `I/O failed`

1. What changed. `fs.open(path)`, and a `DirHandle`'s `open(name)`, of a
   socket gives `not a regular file`, an `InvalidError`, where it gave
   `I/O failed`, an `OtherIoError`. The open itself fails for a socket
   (ENXIO on Linux, EOPNOTSUPP on macOS), before the fstat that finds a
   FIFO or a device, so that error fell through. ENODEV (a device with no
   driver) reads so too, and on Linux so does EOPNOTSUPP from a file
   system that refuses the open, which has the same name as macOS's
   socket error (95 on Linux, 102 on macOS). docs/file-handle.md already said a socket is
   `not a regular file`; the runtime now agrees, natively and on node.
2. Who it hits: a program that opens a path that may be a socket and
   tells its errors apart, by `is OtherIoError` or by the message. One
   that matches `IoError` as a whole sees no change but the message.

## Behaviour change

`fs.open(path)` and a `DirHandle`'s `open(name)` give `not a regular file`
(`InvalidError`), not `I/O failed` (`OtherIoError`), where the open itself
fails with ENXIO, ENODEV or EOPNOTSUPP: a socket on Linux and macOS, a
device with no driver, and on Linux also a file system that refuses the
open with EOPNOTSUPP (95).

Not loud: ☑️ the error is a value the program
reads at run time, from a path whose kind only the system knows, so no
compile error can find the code that tested for the old member.
