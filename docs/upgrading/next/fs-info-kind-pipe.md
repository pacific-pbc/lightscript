---
kind: behaviour
fix: none
pr: 40825
---

# `fs.info`'s `kind` is "pipe" for a pipe or FIFO, which was "other"

1. **What changed.** `fs.info(path).kind`, and the kind `fs.list` and
   the search walk give, is "pipe" for a named FIFO (`fs.makeFifo`,
   `mkfifo`) and for an anonymous pipe reached through `/proc/self/fd/N`
   or `/dev/fd/N`, on native and on node alike. It was "other". "socket"
   was already its own kind; a character or block device, such as
   `/dev/null` or a terminal, stays "other". `stdio.inherited(fd:)` uses
   the same kinds to say what it takes
   (docs/reference.md, "Inherited descriptors").
2. **What they see.** `fs.info("/tmp/f").kind == "other"` for a FIFO is
   now false, and `== "pipe"` is true. `fs.info("/proc/self/fd/1",
   follow: true).kind` under a shell pipe is "pipe".
3. **Who it hits.** A program that matched "other" to find a FIFO or a
   pipe, or that listed every kind it expects and treats an unknown one
   as an error. Such a check now refuses a real pipe, or stops treating
   a FIFO as special. In this repo the matches were tests that stated a
   FIFO's kind, and they now say "pipe". The known programs that checked
   for "other" accept both kinds since before this release.
4. **What to do.** Match "pipe" where you meant a FIFO or pipe, and keep
   "other" for devices.

## Behaviour change

`fs.info`'s `kind` is "pipe" for a FIFO or a pipe, not "other", on
native and node (next release); devices stay "other".

Not loud: ☑️ the kind is a string the program reads at run time, which no
compile error can see.
