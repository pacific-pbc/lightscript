---
kind: new
fix: none
pr: 40817
---

# `stdio.inherited(fd: n)` reads a pipe, socket or file a parent left open on descriptor 3 to 9

1. **What changed.** `stdio.inherited(fd: n) -> Stream | IoError` gives
   descriptor `n`, 3 to 9, that the process started with, as a `Stream`:
   the receiving end of a parent's `proc.start(secret:, secret_fd: n)`, a
   shell's `9<&0` or `9<file`. `s.read(max:, timeout_ms:)` on it waits
   with a real deadline on Linux and macOS, also while the writer stays
   open (docs/reference.md, "Inherited descriptors").
2. **What they see.** A new operation under the `stdio` capability; no
   existing program changes. Each descriptor is taken once. 0 to 2, 10
   and above, or a negative number give an `InvalidError`; one that was
   not open at the start a `NotFoundError`; a device an `InvalidError`.
   On `--target node` the call is a compile error.
3. **Who it hits.** Nobody's code breaks. A program that read
   `/dev/fd/9` with `fs.readBytes` (ELOOP on Linux for a pipe; no cap and
   no deadline on macOS) can switch.
4. **What to do.** Read a key a parent passed on descriptor 9 with
   `s <= stdio.inherited(fd: 9)` and, once `s` is a `Stream`,
   `key <= s.reader().readAll(max_bytes: 4096, timeout_ms: 2000)`, which
   reads to the writer's close, where one `read` may give only part of
   it (docs/reference.md, "Inherited descriptors", has
   the whole program).
