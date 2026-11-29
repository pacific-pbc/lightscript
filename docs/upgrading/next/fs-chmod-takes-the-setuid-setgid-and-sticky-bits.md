---
kind: behaviour
fix: none
pr: 8084
---

# `fs.chmod` takes 0..0o7777, the set-user-ID, set-group-ID and sticky bits too; `fs.chown` sets an owner or group

From `lsc/proc-os-fs-chown` (a machine broker in a downstream project).

1. What changed. `fs.chmod(path, mode: m)` takes `m` in 0..0o7777 where
   it took 0..0o777, so `fs.chmod(dir, mode: 0o2775)` gives a directory
   the set-group-ID bit and `fs.chmod(dir, mode: 0o1777)` the sticky bit,
   natively and on node. A literal past 0o7777 is a compile error,
   "`mode:` must be in 0..4095 (0o7777)"; a value past it at run time is
   an `InvalidError`, "mode must be in 0..0o7777". The kernel holds the
   bits to its own rules: a caller outside a file's group cannot set its
   set-group-ID bit, and Linux drops it without an error. The other `fs.`
   operations' `mode:` options (`fs.writeText`, `fs.writeBytes`,
   `fs.appendText`, `fs.appendBytes`, `fs.makeDir`, `fs.makeDirs`,
   `fs.writeAtomic`, `fs.makeFifo`) keep 0..0o777; a DirHandle's
   `open` and `makeDir` took 0..0o7777 already.
2. What is new. `fs.chown(path, owner: u, group: g)` sets a file's owner,
   its group or both (docs/reference.md; docs/m11-files.md, "Owner and group").
   Each is an id, an `int` in 0..4294967294, or a name, a `str`, that
   /etc/passwd or /etc/group gives the id. It needs `fs.write`, waits,
   never follows a link at `path`, and is native only for now: on
   `--target node` it is a compile error.
3. Who it hits. A program that passed `fs.chmod` a mode in 0o1000..0o7777
   from a variable got `mode must be in 0..0o777` and now gets the bits
   it asked for; one that matched that message's text sees the new one.
   In this repository, callers that pass a file's own mode from
   `fs.info`, which holds those bits, include `lsc refactor`'s staged
   write (compiler/lsc2/refactor_files.lsc, `rfModeAside`), which still
   stands aside at such a file before it calls `fs.chmod`,
   CI's recovery code's temp and backup copies, and the PR sandbox's
   remove step through `ownerWritableMode`, which now get the bits instead
   of the range error. The rest pass literals of 0o777 or less, or mask.
4. What to do. Nothing in code. Match an `IoError`'s kind, `invalid`,
   rather than its message.

## Behaviour change

`fs.chmod(path, mode: m)` takes `m` in 0..0o7777, setting the
set-user-ID, set-group-ID and sticky bits too (next release). A value of
0o1000 to 0o7777 at run time, which gave the `InvalidError` "mode must be
in 0..0o777", now sets those bits; one past 0o7777 gives "mode must be in
0..0o7777". A literal past 0o7777 is a compile error, as one past 0o777
was.

Not loud: ☑️ the only programs that change passed a variable mode the old
check refused, and they now get the mode they asked for; no compile error
can see a variable's value (the process and OS team, Nov 14, for that broker).
