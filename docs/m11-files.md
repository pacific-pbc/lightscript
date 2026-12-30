# M11: the file operations app G needs

Issue and pull request numbers here (#N) are from the project's earlier tracker, which is not public; they are not this repository's issues.

Source: the design of app G, a downstream app. Its `attach` command
creates its folder under `~` with mode 0700, checks its owner and mode on
every start, and finds its own executable on `PATH`; its `session`
command removes its socket when it exits. M5 has only
`fs.readText` and `fs.writeText`.

Every operation here works on a whole file. A file kept open, with reads
and writes at an offset, sync and locks, is `fs.open`'s `FileHandle`
([the file handle](file-handle.md)).

## Integer literals in other bases

1. `0x1f`, `0o700` and `0b101` are integer literals, like `31`, `448` and
   `5`. Digits may be separated by `_`: `1_000_000`, `0xffff_ffff`.
2. `lsc fmt` keeps the base and the separators as written.

## Directories

1. `fs.makeDir(path, mode: 0o700) -> null | IoError` creates one directory
   with exactly that mode (the umask does not apply). `mode:` must be in
   `0..0o777`; a literal outside it is a compile error. It needs `fs.write`.
2. A directory that already exists is an `IoError` whose message is
   `already exists`. Its parent must exist.
3. `fs.makeDirs(path) -> null | IoError` (S1-03, from a stdlib audit,
   where a downstream app worked around its absence) makes the
   directory and each missing parent, as `mkdir -p` does. It needs
   `fs.write`.
   1. A directory already at `path` or at a parent is kept, mode and all,
      and the call is `null` when `path` is one already. A link that leads
      to a directory counts as one; under `fs.under` only when it leads to
      one inside each narrowing, so the answer tells nothing of what lies
      outside one.
   2. Anything else in the way is an error, with the kind `mkdir(2)` of
      that path gives: at `path` itself `already exists` (kind
      `"exists"`), at a parent `not a directory` (kind `"notDir"`). A
      dangling link, or a link to a file, is something else.
   3. Without `mode:`, each directory it makes is `0o777` less the umask:
      `0o755` under the usual umask `0o022`. That is not quite `mkdir -p`,
      which also gives each parent it makes the owner's `wx`: under a
      umask that takes the owner's `w` or `x`, such as `0o277`, the first
      new directory is one the call cannot make the next in, so it fails
      there, `permission denied`, and the directories it made stay. Go's
      `MkdirAll` and Python's `os.makedirs` behave the same. Write
      `mode: 0o700` under such a umask. With `fs.makeDirs(path, mode: m)`,
      each directory it makes has exactly `m`, as `makeDir`'s does; one
      already there keeps its own. `m` must be in `0..0o777`. Unlike
      `mkdir -p -m`, which gives the mode to the last directory only,
      every new directory gets it, so a mode without the owner's `wx`
      makes the first new directory and then fails at the next,
      `permission denied`.
   4. Each level is `makeDir`'s, checked under each narrowing with its
      parent resolved. A level whose parent is missing sends the walk up a
      name; one made, or found as a directory, sends it down a name. So
      two calls that make the same tree at once both succeed, under
      `fs.under` too: a parent that another call makes while a level is
      being checked is found there, not refused ("Narrowing", item 4). A
      directory removed under the walk sends it up again; the walk takes
      at most 4,096 steps.
   5. Natively it is `lsc_fs_make_dirs`: src/runtime-io.c on macOS,
      runtime/io.lsc on Linux, where each level is `mkdirat` in a parent
      opened from the root with `O_NOFOLLOW`. On node it is
      `$fsMakeDirsOp`, with `makeDir`'s walk under a narrowing.

## File information

1. `fs.info(path) -> FileInfo | IoError`, with
   `struct FileInfo: kind: str, mode: int in 0..0o7777, mine: bool, size: int, modified: int, device: int, inode: int, rootOwned: bool, modifiedNs: int, modifiedMs: int, uid: int, gid: int, links: int, changedNs: int, allocatedBytes: int | null`.
   It needs `fs.read`.
2. `kind` is one of `file`, `dir`, `link`, `socket`, `pipe` (a pipe or
   FIFO), or `other` (a device). `info`
   does not follow a symbolic link at `path` itself: a link is reported as
   `link` (lstat). This is what a permission check wants.
3. `mine` is true when the file's owner is the program's user. The program
   never sees a user ID.
4. A missing path is an `IoError` whose message is `not found`.
5. `modified` (task 1973) is the last modification time in whole seconds
   since the epoch, `st_mtime`, rounded down. For a link it is the link's
   own time, since `info` does not follow it, as `stat -f %m` and
   `stat -c %Y` report. Ports that ran `stat -f %m || stat -c %Y` through
   `proc` read `fs.info(path).modified`. Native and node.
   `if info is FileInfo: print(info.modified)`.
6. `device` and `inode` (task 4128) are `st_dev` and `st_ino`: a file's
   identity on its device. Two paths name the same file when both pairs are
   equal, as `stat -f '%d %i'` and `stat -c '%d %i'` report; `info` reads
   the link itself (lstat), not its target. The node target returns the
   same two numbers (`fs.lstatSync`'s `dev` and `ino`). Native and node.
7. `rootOwned` is true when the file's owner is root
   (`st_uid` 0), of the path itself (lstat), as `mine` is. With `mine`, it
   tells whether anyone but this user and root owns a path: a socket's
   parent folder that another user owns could be renamed between a check
   and a connect. The program still sees no user ID (item 3). Native and
   node.
   `if info is FileInfo and not (info.mine or info.rootOwned): print("not safe")`.
8. `modifiedNs` (S2-01) is the same time in nanoseconds since the epoch,
   `st_mtim` (`st_mtimespec` on macOS; node's `mtimeNs`), so two writes in
   one second differ where the file system keeps nanoseconds (APFS and
   ext4 do; HFS+ keeps seconds). `modified` is `modifiedNs` rounded down
   to whole seconds, before 1970 too (-1.5 s is `modified` -2,
   `modifiedNs` -1500000000). It saturates at `int`'s bounds, about the
   years 1677 and 2262. It is the last field, so the fields before it keep
   their places; a program that prints a whole `FileInfo` prints it too.
   Native and node. The native runtime's `lsc_fs_info_ns` gives it;
   `lsc_fs_info_times`, which programs built before it call, stays. A time
   before 1970 counts from the second after it, so one whose seconds alone
   pass the bounds but not with its nanoseconds is exact, on every target.
   A `FileInfo` literal, such as a test's fake, gives every field,
   `modifiedNs` too: one that leaves it out is the error "`FileInfo` needs
   field `modifiedNs`" (since the release after 2026-11, which dropped the
   default of 0; docs/upgrading/2026-11.md, "Next release"). Such a
   literal builds on node too.
9. `fs.info(path, follow: true)` (S2-01) is stat rather than lstat: the
   `FileInfo` of the file a link at `path` leads to, through every link.
   The path is resolved whole, as `fs.realPath` resolves it, and under
   `fs.under` the resolved path is checked again, as `fs.readBytes`'s is:
   a link that leads out of the narrowing is `permission denied` (kind
   `"sandbox"`), and so is a dangling link, since where it leads cannot be
   checked. With no narrowing a dangling link is `not found`. The label is
   required: `fs.info(path, true)` is a compile error that says to write
   `follow: true`. Native and node.
10. `modifiedMs` is the same time in whole
    milliseconds, the unit of `clock.nowMs()`: `modifiedNs` divided by
    1,000,000 and rounded down, before 1970 too (-1 µs is `modifiedMs`
    -1). The compiler computes it from `modifiedNs`, so the runtime's
    `lsc_fs_info_ns` is unchanged. It is the last field. Native and node.
    1. Its type is `int in -9223372036855..9223372036854`, the span of an
       `int` of nanoseconds in milliseconds, and `clock.nowMs()` has the
       same range (clamped to it, which no clock reaches), so
       `clock.nowMs() - info.modifiedMs` needs no overflow check.
    2. A literal may leave it out. It is then derived, never 0, from the
       `modifiedNs` that every literal gives since the release after
       2026-11 (upgrading N22), by floor division by 1,000,000. A fake
       with `modifiedNs: 1700000000000000000` reads `modifiedMs`
       1700000000000, as the real one would. lsc lowers it the same way
       (its `fileInfoMs` default). The other choice was a compile error
       for a literal without it, which would break every test's fake
       `FileInfo` for a field none of them uses.
11. `allocatedBytes: int | null` is the space the file system allocated to the
    file, in bytes: `st_blocks * 512`, since stat(2)'s st_blocks counts
    512-byte blocks on Linux and on macOS, whatever the file system's
    block size or st_blksize. It is the last field. `size` stays the
    logical length, apart from it. Native Linux (x86_64 and arm64) and
    macOS (arm64), from the same stat as the other fields, and node
    (`stats.blocks * 512`).
    1. `null` and `0` differ. `0` is a file with no blocks: an empty
       file, one whose bytes the file system keeps inline in its inode
       or metadata, or one that is all hole. `null` is "not known": the
       platform gives no st_blocks (node where `stats.blocks` is missing
       or not a whole number of 0 or more), st_blocks is
       negative, or `st_blocks * 512` would pass `int`'s range (more than
       2^54 - 1 blocks), which is checked, never wrapped. Write
       `info.allocatedBytes ?: 0` only where "not known" may count as
       none.
    2. A sparse file, one written past a seek over a hole, has
       `allocatedBytes` below `size` where the file system keeps holes
       (ext4, XFS, btrfs, tmpfs and APFS do; HFS+ does not). A file with
       preallocated space (fallocate(2)) or a file system that allocates
       in larger units has it above `size`.
    3. It is the block allocation stat(2) reports, no more. On a file
       system with clones, reflinks, snapshots or compression (btrfs,
       XFS reflinks, ZFS, APFS clones), blocks shared with another file
       or a snapshot count for each file that holds them, and compressed
       blocks count as the file system says: removing the file need not
       free `allocatedBytes`, so it does not by itself prove exclusive
       reclaim. Some file systems (ZFS) update st_blocks a while after a
       write.
    4. `fs.info` (lstat, a link's own blocks), `fs.info(path, follow:
       true)` (stat), `fs.listInfo` and `fs.walk` (fstatat, as
       `fs.info`), and a held descriptor's `f.info()`, `d.info()` and
       `d.infoAt(name)` (fstat; docs/file-handle.md, "Held identity")
       all give it, on every target. `args.executableIdentity()` gives
       it too, natively (on node it is `null`).
    5. A `FileInfo` literal, such as a test's fake, may leave it out:
       it is then `null`, so every literal written before the field
       came still compiles. A fake that stands for a real file gives
       the value that file would have, as `allocatedBytes: 4096`.
    6. `tests/fs_more.rs`, `allocated_bytes_is_st_blocks_times_512`,
       checks an empty, a regular and a sparse file against the test's
       own `st_blocks * 512` through all four calls, natively and on
       node; `a_file_info_literal_gives_every_field` checks the literal's
       default.

## Setting a file's times

1. `fs.setModifiedMs(path, ms) -> null | IoError` sets the modified time of what is at `path` to `ms`
   milliseconds since 1970, so `fs.info(path).modifiedMs` reads `ms`
   back. The access time stays. It does not follow a link at `path`: a
   link gets its own time (utimensat(2) with `AT_SYMLINK_NOFOLLOW`, the
   access time `UTIME_OMIT`; node's `lutimes`, with the access time it
   read). It needs `fs.write`. Under `fs.under`, a path that leads out of
   the narrowing, through a link in a parent too, is `permission denied`
   (kind `"sandbox"`); a link inside it that points out is set itself,
   since it is not followed.
2. A time outside 0 to 8589934591999 (2^33 seconds, in the year 2242) is
   `IoError("the time must be in 0..8589934591999 milliseconds")` of kind
   `"invalid"`, with the path, before anything is touched: a time before
   1970 is not one every file system keeps, and node's float of seconds
   holds a millisecond exactly only below 2^33 seconds.
3. `fs.touch(path) -> null | IoError` does most of what touch(1) does:
   where nothing is, it makes an empty file, 0666 less the umask
   (`O_CREAT | O_EXCL | O_NOFOLLOW`), and it sets the access and modified
   times of what is there, a file or a directory, to now. The time is
   read once from the realtime clock, as `clock.nowMs()` reads it, and set
   on both, so `modifiedMs` is never before a `clock.nowMs()` read before
   the call. A link at `path` gets its own times, and a dangling one makes
   no file at its target.
   1. It sets the times as numbers, never `UTIME_NOW`, so it needs the
      user to own the file (or `CAP_FOWNER`), where touch(1) needs only
      write access: `fs.touch("/dev/null")` is `permission denied`. Node's
      `lutimes` has no `UTIME_NOW`, so this is the one rule both targets
      can keep, and `fs.setModifiedMs` needs ownership anyway.
4. A path that ends in `/` names a directory, for both calls. Before
   anything else the runtime lstats it (the parent opened as for any
   other path): nothing there is `not found`, and `fs.touch("new/")`
   makes no file `new`; a file, or a link even to a directory, is
   `IoError("not a directory")` of kind `"notDir"`; a directory goes on.
   Native in runtime/io.lsc's `modifiedCall` (Linux and macOS), node
   in `$fsSetModifiedAt`/`In` and `$fsTouchAt`/`In`. Following a
   link to a directory, as POSIX path resolution would, was the other
   choice; neither call follows a link at `path`, so the slash does not
   either.
5. On node, which passes a time to the system as a float of seconds, the
   millisecond is exact but `modifiedNs` may read up to a microsecond
   past it, and the kept access time is exact to the microsecond. Node
   reads a negative number as "now", so a pre-1970 access time goes as
   its decimal text, which node passes through unchanged
   (`$fsTimeArg`).

## A FIFO

1. `fs.makeFifo(path) -> null | IoError`
   makes a FIFO, a named pipe (mkfifo(3), as mknodat(2) on Linux), 0666
   less the umask; `fs.makeFifo(path, mode: m)` gives it exactly mode `m`,
   set after the umask, as `fs.makeDirs`' `mode:` does, and `mode: null`
   is the same as leaving the label out. Something at `path` is
   `already exists` (kind `"exists"`). It needs `fs.write`.
2. An open to write waits for a reader, and one to read for a writer, so
   a FIFO gates one process on another: a test starts a reader, and the
   reader's `fs.readText` returns once the test writes.
3. The node target refuses `fs.makeFifo` at compile time ("`fs.makeFifo`
   is native only: node has no mkfifo call"), never "not yet", since no
   node release has a mkfifo call to wait for. A native `lsc check` and
   `lsc run` warn of it, as of every node gap.

## Owner and group

`fs.chown(path, owner: u, group: g) -> null | IoError` sets the owner, the
group or both of a file or a directory, as chown(2). It needs `fs.write`
and waits; at least one label is required, else a compile error.

1. Each is an id, an `int` in `0..4294967294` (4294967295 is chown's
   "leave it as it is"), or a name, a `str`, that `/etc/passwd`
   (`owner:`) or `/etc/group` (`group:`) gives the id: the file's
   first entry of that name, read with no libc and before the path is
   touched. A name only a name service knows (LDAP, systemd's userdb,
   or on macOS Directory Services, where every person's account and
   most groups live) is not in those files: it is `invalid user:
   /etc/passwd has no such name` or `invalid group: /etc/group has no
   such name`. There, give the id, as `fs.info` gives it or `id -g`
   prints it. Under `lsc run --os-sandbox`, which does not
   open `/etc/group` to a program with only `fs.write`, give the id
   too: there the name fails with the open's own error, `permission
   denied`. An id outside the range at run time, -1 included, is `an
   owner or group id must be in 0..4294967294`; a literal outside it is
   a compile error. Only a label left out keeps its id as it is: `owner:
   null` is a compile error, and so is an `int | null` value.
2. It never follows a link: a link at the path is `is a symbolic
   link`, and neither it nor its target changes. The ids are then set
   with `fchownat(..., AT_SYMLINK_NOFOLLOW)`, which changes a link
   swapped in after that check itself, never what it leads to.
3. The kernel decides who may: a caller that is not root may set the
   group of a file it owns to a group it is in, and its owner only to
   itself; anything else is `permission denied`. As chown(2), a change can
   clear a file's set-user-ID and set-group-ID bits: call `fs.chmod`
   after `fs.chown` to set them.
4. `fs.info`'s `uid` and `gid` read the ids back.
5. Native on Linux and Apple Silicon macOS. On `--target node` it is a
   compile error for now.

## Whether a path exists

A report of friction with the stdlib: app code wrote `fs.info(path)` and treated
any `IoError` as "missing", so a permission error read as absence.

1. `fs.exists(path) -> bool | IoError` needs `fs.read` and waits, as
   `fs.info` does: `found <= fs.exists(path)`, then `if found!:`.
2. It is `true` when there is an entry at `path`: a file, a directory, a
   socket, a link, or anything else.
3. It is `false` only when `fs.info(path)` would fail with kind
   `notFound` or `notDir`: no entry at `path`, or a component of the
   parent missing or not a directory (ENOENT or ENOTDIR), and the empty
   path, which names no file. The kind decides, never the message
   (S1-01).
4. Every other failure stays an `IoError`, with `fs.info`'s message:
   `permission denied` for a parent the program cannot search, or a path
   outside `fs.under`.
5. Symbolic links: `exists`, like `info`, does not follow a link at
   `path` itself (lstat). A dangling link exists. Links in the parent are
   followed, as for every operation. This is the decision because:
   1. it agrees with `fs.info`, so `exists` is exactly "would `info`
      find something";
   2. under `fs.under`, following the last link would tell the program
      whether a path outside the narrowing exists;
   3. a dangling link still blocks `fs.writeText(path, t, createNew: true)`
      and `fs.symlink(target, path)`, so "nothing here" would mislead.
   To ask whether a link's target exists, write
   `real <= fs.realPath(path)`: it follows every link, and a missing
   target is `not found`.
6. Under `fs.under`, a path missing inside the narrowing gives `false`,
   as with no narrowing, also when a directory on the way to it is
   missing: the longest prefix that resolves lies under the narrowing
   ("Narrowing", item 3). A path that leads out of the narrowing, through
   `..` or a link, is `permission denied` of kind `"sandbox"`, whether or
   not anything is there, so the answer tells nothing of what lies
   outside.
7. A check then an act races with any other process. To create a file
   only when nothing is there, write `createNew: true`, not `exists` then
   `writeText`.
8. Native and node, with the same results, and lsc's builds for each
   target too (tests/programs/fs-exists.lsc, tests/compiler_lsc_n9.rs).
9. An unknown `fs` operation named as other languages name this one
   (`fs.existsSync`, `fs.fileExists`, `fs.pathExists`, `fs.isFile`,
   `fs.isDir`, ...) is a compile error whose help names `fs.exists` and
   `fs.info(path).kind`; `fs.stat` and `fs.lstat` name `fs.info`.

## Removal

1. `fs.remove(path) -> null | IoError` removes a file, a socket, or a
   symbolic link (not its target). A directory is an `IoError`:
   `is a directory`. It needs `fs.write`.

## Listing and removing directories

1. `fs.list(path) -> List<str> | IoError`: the names in a directory,
   sorted by bytes, without `.` and `..`. It needs `fs.read`. Listing
   reads through links, so under `fs.under` the whole path is resolved and
   checked, as for `fs.readText`. A name that is not UTF-8 fails the
   listing with an `InvalidDataError`, `a name is not UTF-8`, naming the
   directory: text that is not UTF-8 is an error, not replaced
   characters, since a name with U+FFFD could read as another entry's.
   A path that is not a directory is `not a directory`.
   `fs.listRaw(path) -> List<Bytes> | IoError` is the same call with each
   name's exact bytes, so such a name keeps them (L2.4); no `fs` call
   takes a `Bytes` path yet.
2. `fs.removeDir(path) -> null | IoError` removes an empty directory. It
   never follows a link: a link is `not a directory`. A directory with
   entries is `not empty`. It needs `fs.write`. The root of an `fs.under`
   narrowing cannot be removed through it: `permission denied`.
3. `fs.removeTree(path) -> null | TreeError` removes a path and, if it is a
   directory, its whole subtree. A link — at `path` or
   within the tree — is removed, never followed. There is no rollback: the
   first entry whose removal fails stops the walk, and `TreeError` carries
   the error `message` and the failing entry's `path`. That path is
   **canonical** — the target's resolved path with each entry appended, a
   name that is not UTF-8 shown lossily — not the caller's spelling; only a
   failure before the walk (a missing path is `not found`, a path outside
   the narrowing is `permission denied`) keeps the spelling given. It needs
   `fs.write`, and like `removeDir` refuses the root of an `fs.under`
   narrowing. It also refuses the file system root itself: `removeTree("/")`,
   or `"/.."` (both canonicalize to `/`), is `the file system root is not
   removable` on both targets, since a whole-file-system capability would
   otherwise walk the whole disk; a link whose own canonical path is not `/`
   is unaffected, still removed as a link. So is `"link/"`, with a trailing
   slash: removeTree removes the link and never what it names, though GNU
   `rm -r link/` follows it (the maintainers). The walk is
   descriptor-relative (`openat` with `O_NOFOLLOW | O_DIRECTORY`,
   `fdopendir`, `unlinkat`), so a directory
   swapped for a link mid-walk is not followed; the node target stands in
   for this with `chdir` and a dev/ino guard (see j1-js-backend.md item
   16.2 for its two non-UTF-8 gaps). The walk starts from the target's
   parent, which native opens by the real path the authority check
   resolved. `O_NOFOLLOW` guards only that path's last component, so native
   then confirms the opened descriptor is that same directory, by the
   kernel's own name for it (`/proc/self/fd` on Linux, `F_GETPATH` on
   macOS), and refuses the call with `permission denied` if it is not. So an
   ancestor swapped for a link after the check cannot send the walk outside
   the narrowing. Other calls accept that race (M5's parent check, below);
   removeTree does not, because losing it would cost a whole tree. Node
   confirms `realpath(".")` after each `chdir` into the parent, and refuses
   the same way. The re-check runs only under a narrowing:
   with plain `fs` every directory is the code's to remove. So on a Linux
   with no `/proc` (some containers and chroots), removeTree works with
   plain `fs`, and under `fs.under` it is refused with `permission denied`,
   since native cannot confirm the directory (the code reviewer, 4495).
   The walk has two bounds, the same on both targets:
   1. An entry whose canonical path would be 4096 bytes or longer stops it:
      `an entry's path is 4096 bytes or longer`, with the entry's directory
      as the `TreeError`'s path. A path of 4095 bytes is removed.
   2. It is inside at most 128 directories at once, counting the target.
      So the 129th directory of a deeper tree stops it: `the tree is more
      than 128 directories deep`, with that directory's path.

   Native holds one descriptor per directory it is inside, so 128 stays
   under macOS's default limit of 256, and the walk's recursion stays well
   inside a 512 KiB thread stack. Under a lower limit native can still run
   out first: `too many open files`, where node removes the tree
   (j1-js-backend.md item 16.2.3.3).

   `fs.removeTree(path, device: d, inode: i)` removes the tree only while
   `path` is the file `fs.info` gave as `d` and `i`. So a caller
   that checked a folder removes that folder and nothing else: if another
   process moved it away and put another folder, or a link, at `path`
   after the check, the walk stops with `not the expected file: its device
   or inode differs` at `path`, and what was put there stays. A swap
   before the call, or before the folder is opened, removes nothing. One
   after the folder checked was emptied, which the last check catches,
   leaves that folder empty where it was moved, with no rollback. Take `d`
   and `i` from an `fs.info` just before: once the file they name is gone,
   the system may give its inode to a new file, which they would then
   name. Natively the target is compared by `fstatat` with no follow,
   then a folder is opened once
   (`O_DIRECTORY | O_NOFOLLOW`) and the descriptor itself is compared with
   `fstat`, so the folder emptied is the folder checked; it is compared by
   name once more just before its `unlinkat(AT_REMOVEDIR)`. Under it, each
   folder opened must be the one stat'd, else `permission denied` at it,
   as node checks every folder it enters. Node compares the target's
   `lstat`, the folder its `chdir` reached and the name before its
   `rmdir`, the same way. Two windows remain, each one step wide: a target
   that is not a folder is compared, then unlinked, by name (no call
   unlinks by descriptor), so a file put there between the two goes in its
   place; and an empty folder put in place of the emptied target between
   its last check and its removal goes. Neither follows a link or leaves
   the folder opened. `device:` and `inode:` come together: either alone,
   or a `null` in either, is a compile error. A plain
   `fs.removeTree(path)` removes whatever is at `path` when it runs, as
   before. (Both labels are `FileInfo`'s field names, so `info.device`
   and `info.inode` pass straight through; both targets have the check.)

   `fs.removeTree(path, writable: true)`, pinned or not, also removes
   folders of the caller's own that it can't write, read or search, such
   as a read-only checkout (0o500) or a folder of mode 0o000. Before it opens a folder whose owner
   is the process's effective user and whose mode lacks any of 0o700, the
   walk adds them, keeping the other bits and the special ones. A folder
   of another owner is left as it is, and fails as it would without the
   label. No name is followed: on Linux the folder is opened with `O_PATH
   | O_NOFOLLOW | O_DIRECTORY`, which needs no permission on it, that
   descriptor is compared with the folder stat'd (device, inode and
   owner), and its mode is changed through it, by `fchmodat2` with
   `AT_EMPTY_PATH`, or, before Linux 6.6, `chmod` of `/proc/self/fd/<n>`
   (with no `/proc` the walk stops there: "can't change the folder's mode
   without fchmodat2 or /proc"). On macOS the change is
   `fchmodat` with `AT_SYMLINK_NOFOLLOW` by name, so a link put there in
   between has its own mode changed, never its target's. The folder then
   opened is checked with `fstat` as a pinned one is, so a folder swapped
   in after the change is never entered: `permission denied` at it. A
   folder on another device than the target's stops the walk, `on another
   file system`, before anything in it is changed. There is no rollback:
   modes already changed stay changed when the walk stops. The target's
   parent is never changed. Node on Linux does the same (an `O_PATH` open,
   its `fstat`, then `chmod` of `/proc/self/fd/<n>`); node on macOS has
   no way to change a folder's mode without following a name, so a folder
   that needs the change stops the walk there: "`writable: true` can't
   change a folder's mode on node on macOS: use a native build". A tree
   that needs no change is removed as without the label.

## Listing with info and walking a tree

Source: stdlib S2-01, and docs/l4-search.md items 4 and 5, where the
search walked a tree with `fs.list` and an `fs.info` per entry.

1. `fs.listInfo(dir) -> List<DirEntry> | IoError` is `fs.list(dir)` with
   each entry's `fs.info`:
   `struct DirEntry: name: str, path: str, info: FileInfo`. `path`
   is `dir` as given, "/" (none after a `dir` that ends in one) and
   `name`; `info` is lstat's, so a link is `kind` `"link"`. Entries are
   in `fs.list`'s order, sorted by bytes. It needs `fs.read` and waits.
   1. An entry removed between the listing and its `fs.info` is left
      out. Any other failure of an entry fails the call, with that
      entry's path.
   2. A name that is not UTF-8 fails the call as it fails `fs.list`:
      `a name is not UTF-8` (kind `"invalidData"`), naming `dir`, never
      left out in silence and never given with U+FFFD, which could read
      as another entry's name.
   3. It takes no options: `follow:` is a compile error that says to
      write `fs.info(entry.path, follow: true)`.
   4. It is one call: src/fs_listing.lsc reads
      the hidden `fs.listStats`, which lists the directory and lstats
      each name in it. Natively a small directory is read, and each name
      lstat'd with fstatat(2), on the calling task's worker, as a small
      `fs.list` is; a bigger one is handed to an I/O thread after one or
      two reads and before any lstat, and that thread lists it and calls
      fstatat(2) on each name;
      on node one `readdir`, then the names' lstats on node's thread pool,
      up to 32 at a time. The entries are then built on the calling
      task's worker, about 0.9 µs each on a build host: a loop with no wait, as
      a program's own loop over them is. Under a narrowing node reads
      and lstats synchronously inside its walk, holding the event loop,
      and the call ends one turn later, so a `within` deadline or an
      `h.cancel()` that came due during the listing stops the task at
      its end, as `fs.list`'s does.
2. `fs.walk(dir) -> Seq<DirEntry | IoError>` gives every entry under
   `dir`, one at a time, to a `for` loop:
   `for entry in fs.walk(dir):`. It needs `fs.read`; it does not wait, so
   `entry <= fs.walk(dir)` is a compile error that says to loop.
   1. The order is depth first: each directory's entries in `fs.list`'s
      order, a directory's own entry before the entries inside it.
      `dir` itself is not given. A link at `dir` is followed, as
      `fs.list` follows it.
   2. The walk is lazy: it lists a directory when it reaches it, so a
      loop that stops early lists no more, and an entry the loop makes
      in a directory not yet listed is given. It holds one level per
      directory it is inside (its names and the next one to give), not a
      call frame, so a deep tree costs a list entry per level.
   3. A link inside is given as a link and not followed. With
      `fs.walk(dir, follow: true)` its entry has the `FileInfo` of what
      it leads to (`fs.info(path, follow: true)`), and the walk goes into
      a link to a directory; a dangling link stays `kind` `"link"`. A
      link that leads to a directory the walk is inside (same device and
      inode) is `the link leads to a directory the walk is inside` (kind
      `"isLink"`) after its entry, and the walk does not go into it, so
      a loop of links ends.
   4. An entry that fails, or a directory that cannot be listed, is an
      `IoError` in the sequence, with its path, and the walk goes on with
      the next entry. A `dir` that cannot be listed is the one error the
      walk gives. As in `fs.listInfo`, an entry removed meanwhile is left
      out. A name that is not UTF-8 fails its directory's `fs.list`, so
      the walk gives that error, `a name is not UTF-8` naming the
      directory, in place of the directory's entries.
3. Both are written once, in LightScript, from `fs.list` and `fs.info`
   (src/fs_listing.lsc), a hidden module that `modules::link` adds to a
   program that calls one, so native and node run the same code and give
   the same entries, in the same order, with the same errors. Its
   diagnostics name `fs.listInfo` and `fs.walk`, never the hidden
   functions. Each entry costs an `lstat` beside `readdir`'s names; a
   listing from `readdir`'s `d_type` alone is a later optimization behind
   the same call.
4. Under `fs.under`, each step is its own `fs.list` or `fs.info`, checked
   as that call is, against the narrowing of the caller's `fs.read`: a
   walk never leaves the narrowing, whatever is renamed while it runs. A
   link out of the narrowing is given as a link; with `follow: true`, it
   is `permission denied` (kind `"sandbox"`), and so is a dangling link
   (item 9 of "File information"). Between two steps the tree can change:
   a directory swapped for a link after its entry was read is listed
   through the link, inside the narrowing.

## Globs

Source: jobs that list a directory and
filter it, or shell out for `*` and `**`.

1. `fs.glob(dir, pattern[, follow: b]) -> List<str> | IoError` gives
   the paths under `dir` that `pattern` matches, relative to `dir`,
   sorted by bytes, each once. It needs `fs.read` and waits. The pattern
   language and the hidden-name rule are docs/reference.md's item 17.
2. It is the hidden `fs` module's third file,
   compiler/lsc/carried/fs_glob.lsc, linked only into a program that
   calls `fs.glob`. Each step is an `fs.listInfo` of a directory, or an
   `fs.info` for a segment with no wildcard, each checked against the
   caller's narrowing as `fs.walk`'s steps are, so native and node give
   the same paths. A run of `**` segments is one, and each pair of a
   path below `dir` and the segment that matches its entries is gone
   through once, so `**` segments apart (`**/a/**/a/**`) never multiply
   the work: it is at most the paths below `dir` times the segments
   (with `follow`, a directory reached through several links is one path
   per link).
3. Without `follow`, a link matches as a name and the glob goes through
   none, literal segments included. With `follow: true` a link to a
   directory is entered, and `**` does not enter again, through a link,
   a directory it is already inside (device and inode), so a loop of
   directories ends. A link the glob would go through (a segment after
   it, or a `**`, which goes into every directory below it even as the
   last segment) that leads nowhere (nothing at the end, or a file on the
   way) is not entered; one whose resolving fails any other way (EIO, too
   many open files, a chain past 40 links, or a loop of links, which the
   runtime gives alike) fails the glob with that error, never a silent
   skip of a subtree. Such a link as the match of a last segment that is
   not `**` matches (item 4): `"loop"` and `"*"` give a loop of links,
   `"**"` with `follow: true` fails on it.
4. Each match is resolved once more with `fs.info(path, follow: true)`
   as it is at the end, whatever its listing said. A `SandboxError`
   there fails the whole glob: a link out of the narrowing, and under a
   narrowing any link that leads nowhere or round a loop, whose target
   can't be shown to be inside (item 4 of "Listing with info and walking
   a tree"). Without a narrowing such a link matches, as `fs.walk` gives
   it. A `NotFoundError` or `NotDirError` there is followed by
   `fs.info(path)`, which follows no link: something at the name keeps
   the match, nothing there means it was removed after its directory was
   listed, and it is left out. A directory below `dir` that is gone or no
   directory when the glob lists it is left out the same way.
5. `dir` missing or no directory (checked first, so a literal pattern
   reports it too), and a directory below it that fails to list for any
   other reason, such as permission, are the result's `IoError`. The
   paths are a snapshot: one removed after the glob checked it is still
   given, and each later call checks its path again.

## Disk space

Source: host maintenance jobs that
run `df` and parse its columns.

1. `fs.diskSpace(path) -> DiskSpace | IoError` gives the sizes of the
   file system that holds `path`: `totalBytes`, `freeBytes`,
   `availableBytes` (what an unprivileged user may still write), and
   `inodes` and `freeInodes`, null where the file system counts none. It
   needs `fs.read` and waits.
2. Natively the path is checked and resolved as `fs.realPath`'s is,
   every link followed, and the resolved path is checked against the
   narrowing again, so a link out is a `SandboxError`. The resolved path
   is then walked with no link followed (each directory opened with
   O_NOFOLLOW, the last name looked at without following it), and
   fstatfs(2) reads a descriptor of what the check saw: on Linux the last
   name's own, opened with O_PATH, which needs no permission on it; on
   macOS a directory's own (O_SEARCH, which needs search, not read,
   permission on that directory, so natively a directory with no `x` bit
   is a `PermissionError` there), and for anything else its parent
   directory's, since only a
   directory can be a mount point there. Under
   a narrowing, a link found at any step after the check, or a component
   that is no longer a directory, is a `SandboxError`. Every close is
   plain and none is held back: Linux's O_PATH close keeps the caller's
   POSIX locks on the file, and macOS opens nothing for a file, so the
   caller's locks outlive the call. Whether a plain close of a directory
   on the way drops a lock the caller holds on that directory on macOS
   is open for every call that walks a path this way.
3. Sizes are blocks times the block size df uses (Linux's f_frsize,
   macOS's f_bsize), saturated at the largest `int`.
4. On node, `fs.statfs` of the resolved path, by name, which needs no
   permission on `path` itself on either system; under a narrowing node,
   which has no fstatfs, opens the name with O_PATH and O_NOFOLLOW (a
   link it finds there is a `SandboxError`) and reads /proc/self/fd/<fd>
   on Linux, which, as native's O_PATH, needs no read permission on
   `path` and breaks no other process's lease, and is
   `unsupported` elsewhere. Under node's permission model that check
   needs a read grant on /proc/self/fd; without one the narrowed call is
   `I/O failed`, as before, failing closed; with one (as
   `--allow-fs-read=/proc`) it succeeds.

## Real paths, links and raw bytes

Source: task 1973. `bench/corpus/verify/common.sh`'s sandbox path check
(`pwd -P`), `verify/lsc.sh` and `verify/rust.sh`'s `cp -R`, and
`apps/replay/bin/host.sh`'s `ln -s` and `readlink` need these.

1. `fs.realPath(path) -> str | IoError` is realpath(3): the absolute
   path with every symbolic link resolved, in the parent and in the last
   component. It needs `fs.read`. Under `fs.under`, the fully resolved
   path is checked again, as `fs.list`'s is.
2. `fs.readLink(path) -> str | IoError` is readlink(2): the link's
   target text, exactly as stored, never resolved further. `path` itself
   must be the link; a path that is not a link is `not a link`. It needs
   `fs.read`, and resolves only the parent, as `fs.remove` does.
3. `fs.readBytes(path) -> Bytes | IoError` is the file's exact bytes, with
   no UTF-8 check, unlike `fs.readText`, which gives an `InvalidDataError`
   for a file that is not UTF-8, and `fs.readTextLossy`, which puts U+FFFD in
   place of each bad sequence (S1-02). It follows a link at `path`
   itself, as `fs.readText` does, so under `fs.under` the fully resolved
   path is checked again, as `fs.list`'s is: a link at the leaf pointing
   outside the narrowing is `permission denied`, not followed. A
   directory is `is a directory`. A file past 2147483647 bytes, the
   largest `Bytes`, is a `TooLargeError`, `the file is larger than
   2147483647 bytes, the largest Bytes`. It needs `fs.read`.
   1. A mode-preserving copy was first left to `fs.info(path).mode`,
      `fs.readBytes` and `fs.writeBytes(path, bytes, mode: m)`. S2-01
      adds `fs.copyFile(from, to)` ("Copying a file", below), which
      copies without holding the whole file, never writes over a file
      unless told to, and clones where the file system can; a tree is
      copied with `fs.walk` and `fs.makeDirs` around it.
4. `fs.symlink(target, linkPath) -> null | IoError` is symlink(2).
   `target` is written into the link exactly as given, with no path
   check: a link's target is ordinary text, and may name a path outside
   the sandbox (a tool found outside `fs.under`, linked into it) or one
   that does not exist yet. It may not be empty: an empty target, like an
   empty `linkPath`, is `IoError("the path is empty")` of kind
   `notFound`, naming `linkPath`, on every target. Linux's symlink(2)
   refuses it with ENOENT, and macOS's makes a link to nothing.
   `linkPath` needs `fs.write`, checked like
   `fs.rename`'s `to`: its parent is resolved, but an existing link at
   the path is not followed, so it is never replaced; symlink(2) itself
   fails with `already exists`.

## Safe writes, appends, modes, renames and temporary names

Source: #346 (closed
by this change) and items 2 and 3 of
#353. Scripts that
replace bash used `mv -f`, `mv -n`, `tee -a`, `chmod` and `mktemp` through
`proc`. Each operation below needs `fs.write` and returns `IoError` on
failure. Each resolves the parent of a path and checks it as `makeDir` does;
the last component is never followed.

1. Options. `fs.writeText(path, text)` and the new
   `fs.writeBytes(path, bytes)` take two options, in this order:
   `createNew: bool` and `mode: int`. Either may be left out.
   1. `fs.writeText(path, text, createNew: true, mode: 0o600) -> null | IoError`.
   2. `fs.writeBytes(path, bytes)` with no option writes as `writeText`
      does today: it creates or truncates the file, and a link at the path
      is followed, under the same `fs.under` check.
   3. With any option, the open has `O_NOFOLLOW`. A link at the path is
      `is a symbolic link`.
2. `createNew: true` opens with `O_CREAT|O_EXCL|O_NOFOLLOW`. Any existing
   name is `already exists`: a file, a directory, a link, or a dangling
   link. A link is never followed, so its target is never created or
   changed. A script can stage `<path>.next` and then `rename` it, with no
   `fs.info` check and no race.
3. `mode: m` applies only when the call creates the file.
   1. The file is created with `m` less the umask, which is never broader
      than `m`. `fchmod` on the new descriptor then sets exactly `m`, so
      the umask does not apply and the file never exists with a broader
      mode.
   2. Without `createNew:`, the call first tries `O_EXCL`, so it knows
      whether it created the file. An existing file keeps its mode, and is
      truncated and written.
   3. `m` must be in `0..0o777`. A literal outside it is a compile error; a
      value outside it at run time is `mode must be in 0..0o777`.
4. `fs.appendText(path, text)` and `fs.appendBytes(path, bytes)` open with
   `O_WRONLY|O_APPEND|O_CREAT|O_NOFOLLOW`. Each write goes to the end of
   the file. The option `mode:` applies only when the call creates the file,
   as in item 3: `fs.appendText(log, line, mode: 0o600)`. Without it, a new
   file gets `0o666` less the umask. Tasks or processes that append to, or
   write, one new file at once each succeed on macOS too, where its openat
   gave one of them `not found` until Nov 2026 (docs/file-handle.md,
   "Creates that race").
5. `fs.chmod(path, mode: 0o640)` sets the mode of a file or a directory.
   The `mode:` label is required, as for `makeDir`.
   1. It never follows a link: a link at the path is `is a symbolic link`,
      and its target keeps its mode.
   2. The mode is set with `fchmodat2(..., AT_SYMLINK_NOFOLLOW)`. Before
      Linux 6.6 there is no fchmodat2: then a regular file or a directory is
      opened with `O_NOFOLLOW` and its descriptor gets the mode. Any other
      kind (a FIFO, socket or device), or one that cannot be opened (no read
      bit), is opened with `O_PATH | O_NOFOLLOW`,
      which needs no permission and opens a link itself, not its target;
      that descriptor's `fstat` refuses a link (`is a symbolic link`), and
      `chmod` of `/proc/self/fd/<n>` sets the mode of the file it holds,
      never a name. So a link put at the path after the check is
      never followed. With no `/proc` that step fails with "can't change
      the mode without fchmodat2 or /proc". `fs.makeDir`'s mode takes the
      same route.
   3. `m` is in `0..0o7777`: the permission bits, and the set-user-ID
      (0o4000), set-group-ID (0o2000) and sticky (0o1000) bits, as
      `fs.chmod(dir, mode: 0o2775)` for a directory whose new files take
      its group. A literal outside it is a compile error; a value outside
      it at run time is `mode must be in 0..0o7777`. The kernel holds the
      bits to its own rules: a caller that is not root and is outside the
      file's group cannot set its set-group-ID bit (Linux drops it with
      no error). lsc adds no guard of its own for the set-user-ID bit,
      which runs the file as its owner: a caller that is not root sets it
      only on its own files, and a program running as root can already
      write any file its `fs.write` reaches, as `d.open(name, ..., mode:
      0o4755)` could set the bit before. Narrow such a program's
      `fs.write` with `fs.under`. The other `fs.` operations' `mode:`
      options keep `0..0o777`.
6. `fs.rename(from, to)` is rename(2): it replaces an existing `to`
   atomically. A link is renamed itself, not followed.
   1. `fs.rename(from, to, noReplace: true)` refuses an existing `to`
      with `already exists`. It uses `renameatx_np` with `RENAME_EXCL`
      on macOS and `renameat2` with `RENAME_NOREPLACE` on Linux.
      On macOS, a no-follow source check precedes opening the destination
      parent and checking its entry without following links. Missing source
      takes precedence, and precheck errors are definite and cannot invoke
      the fallback below. Stable same-file aliases (hard links, case or
      Unicode aliases included) are refused before mutation. Absent targets
      remain supported on insensitive APFS. The exclusive syscall refuses
      concurrent distinct-file targets, but Darwin permits same-vnode,
      same-parent aliases on insensitive volumes: a concurrent writer
      linking the source at the target or substituting the source between
      checks and rename can reach that exception. Callers needing to exclude
      that edge must cooperatively own both names throughout the awaited
      call; this is not an inode-conditional or hostile-writer guarantee.
      1. A file system without that support (NFS, AWS EFS among them,
         answers EINVAL; a kernel without renameat2, ENOSYS; macOS,
         ENOTSUP) gets the same refusal another way: `linkat`
         gives the file its new name, which refuses an existing `to` with
         `already exists`, then `unlinkat` removes the old name. Between
         the two both names name the file, which a reader of the new name
         never sees as a replace. If the unlink fails, the new name is
         removed again, so the file keeps its one name, and the unlink's
         error is the answer. A symbolic link is linked itself, not
         followed. NFS can answer `already exists` for a link it made
         (its server restarted before it said so): where `to` is then the
         same file as `from` with one link more than it had, the move goes
         on. A `to` that already was a link of `from` is `already exists`,
         and both names stay.
      2. A directory can't be linked, so there the answer is
         `not supported by the file system` (on NFS it was `I/O failed`): that
         file system has no no-replace rename for a directory.
      3. A directory moved into itself (`to` under `from`) is refused as
         renameat2 refuses it on every file system, EINVAL's
         `I/O failed`, with no fallback.
   2. Other messages: `on another file system` (EXDEV), `not empty` (a
      directory over a directory with entries), `not a directory` (a
      directory over a file).
   3. Under `fs.under`, both paths are checked, and neither may be the
      root of a narrowing: `permission denied`.
   4. `fs.swap(a, b) -> null | IoError` swaps the two names in one step:
      afterwards `a` holds what `b` held and `b` what `a` held, and no
      other process sees a moment with either missing or both the same.
      It needs `fs.write`
      for both paths, under `fs.under` as item 3 says. It uses
      `renameat2` with `RENAME_EXCHANGE` on Linux (3.15 and later) and
      `renameatx_np` with `RENAME_SWAP` on macOS. Both must exist; they
      may be of different kinds, such as a file and a directory. Neither
      name is followed: a link is swapped itself.
      1. A missing one is `not found`; the error's `path` is `a`, as it
         is `from` for `fs.rename`, since the system does not say which.
      2. A file system or kernel that cannot swap (`EINVAL`, `ENOSYS`,
         `ENOTSUP`, `EOPNOTSUPP`) is `not supported by the file system`,
         of kind `unsupported`, and nothing moves. Linux and macOS also
         give `EINVAL` for a directory and a path inside it, which reads
         the same. `on another file system` is EXDEV.
      3. The swap is atomic, not durable, as `fs.rename` is: where a
         crash must not undo it, sync the files first, then each parent
         directory with `fs.syncDir`, both when they differ.
      4. One path given twice swaps nothing: it is `null` when the name
         is there and `not found` when it is not, on every target, and
         nothing is renamed. Two hard links of one file are `null` on
         Linux; on macOS they give what `renameatx_np` gives (not yet
         run), and on node `not supported by the file system`.
      5. On `--target node`, which has no such call, it checks both paths
         as native does (the capability, the narrowings, empty paths),
         then a missing one is `not found`, one path given twice succeeds
         (item 4), and any other pair is `not supported by the file
         system`. It never moves a file.
      6. A tool that swaps a staged file in and checks the one swapped
         out still loses a write made after that check through a handle
         opened before the swap, as any replace by rename does; a swap
         back can fail, leaving the new text in place and the old under
         the staged name; and the swaps of several files are not one
         transaction.
7. `fs.makeTempDir(prefix) -> str | IoError` and
   `fs.makeTempFile(prefix) -> str | IoError` make a new directory with
   mode exactly `0o700`, or a new empty file with mode exactly `0o600`, and
   return its path.
   1. The base is `$TMPDIR` as the program started, or `/tmp` when it is
      unset or empty, resolved to its real path. Reading it needs no `env`
      capability, as for `mktemp`.
   2. The name is `prefix` and 16 letters from `a-z2-7`, drawn from
      `arc4random` (80 bits): `/tmp/job-k2q7...`. `mkdir`, or an open with
      `O_CREAT|O_EXCL|O_NOFOLLOW`, never takes an existing name; a taken
      name draws new letters.
   3. A prefix that contains `/` or NUL is
      `a temporary name prefix cannot contain / or NUL`.
   4. Under `fs.under`, the new path must lie under each narrowing.
   5. `fs.makeTempDir(prefix, dir: d)` and
      `fs.makeTempFile(prefix, dir: d)` (S2-01) make the name in `d`
      instead, a path as any call takes one: relative to the working
      directory, links followed. `d` must exist and resolve: a missing one
      is `not found`, a file `not found` (ENOTDIR, as for any path under a
      file), and an empty one `the path is empty`; each such error names
      `d`. The result is under `d`'s real path, so a relative `d` or a
      link gives an absolute path. Under `fs.under`, `d` must resolve
      inside each narrowing: a missing `d` inside is `not found`, and
      one that leads out, through a link too, `permission denied` (kind
      `"sandbox"`). The label is required: `fs.makeTempDir(prefix, d)` is
      a compile error that says to write `dir: d`.

## Copying a file

Source: stdlib S2-01. Ports copied with `cp` through `proc`, or with
`fs.readBytes` and `fs.writeBytes`, which holds the whole file and writes
over whatever is at the destination.

1. `fs.copyFile(from, to) -> null | IoError` copies a regular file's bytes
   to a new file at `to`. It needs `fs.read` and `fs.write`, and waits.
2. The copy gets `from`'s permission bits, exactly: `mode & 0o777`, never
   set-user-ID, set-group-ID or sticky, and never less the umask, as
   `cp` without `-p` keeps them. Owner, times, file flags and other
   links are not copied: the copy is modified when it is made, a macOS
   clone too. On macOS a clone keeps extended attributes and the ACL
   (item 6).
3. `from` is followed when it is a link, as `fs.readBytes` follows it, and
   must then be a regular file: a directory is `is a directory`, and a
   FIFO, a socket or a device `not a regular file` (kind `"invalid"`). It
   is opened with `O_NONBLOCK`, so a FIFO never blocks the call. An open
   that fails because the name is no regular file (`ENXIO`, `ENODEV`,
   `EOPNOTSUPP`: a socket, a device with no driver) is `not a regular
   file` too, at either end; a source this user cannot read is
   `permission denied`. On Linux, a source, or with `overwrite: true` a
   destination, under another process's conflicting lease is `I/O
   failed: another process holds a lease (EWOULDBLOCK)` at once
   (docs/file-handle.md, "Opening", item 4.3).
4. `to` is never followed. Without `overwrite:` it is created with
   `O_CREAT|O_EXCL|O_NOFOLLOW`, so anything at `to`, a dangling link too, is
   `already exists`, and no link's target is ever created or changed.
   With `overwrite: true`:
   1. A regular file at `to` is opened without `O_TRUNC`, refused when it
      is `from` itself, by name or by another link (same device and
      inode: `the source and the destination are the same file`, kind
      `"invalid"`), given `from`'s mode, and only then truncated and
      written, so its old mode never shows the new bytes. It keeps its
      inode, owner and other links, as `cp` over a file does.
   2. A link at `to` is `is a symbolic link`, a directory
      `is a directory`, and anything else that is not a regular file
      `not a regular file`: a FIFO, with or without a reader, a socket
      or a device.
5. A file this call created is removed when a later step fails; a file it
   was writing over may be left part-written, as with `cp`. Use
   `fs.writeAtomic` with `fs.readBytes` to replace a file whole.
6. The bytes. On macOS a new copy (no `overwrite:`) is first an APFS
   clone, `fclonefileat` with `CLONE_NOOWNERCOPY`, which shares the
   source's blocks until either is written. `fclonefileat` follows a link
   at its destination, even a dangling one, so the clone is made under a
   new name beside `to`, `.lsc-copy-` and 16 letters. A clone has the
   source's mode from the start, so nothing changes that. Its times, which
   are the source's, are set to now by `futimes` through a descriptor
   opened following no link, and only on a regular file of the user's
   with that one name and that mode: whoever may write the folder could
   put a link or a hard link there. It is then moved to `to` with `renameatx_np(RENAME_EXCL)`, which refuses anything
   at `to` in the same step. A crash in between can leave that name
   behind. A source with a file flag but `UF_COMPRESSED` (`hidden`,
   `nodump`, `uchg` and the like) is not cloned, since the clone would
   keep the flag. A flag set just after the source was looked at can
   still reach the clone, so the clone's own flags are read before it is
   moved: one with such a flag is removed and the bytes are copied. One
   with `uchg` or `uappnd` can't be removed, so that name stays until the
   user clears the flag. Nor is a source cloned with set-user-ID,
   set-group-ID or sticky,
   which a clone can keep, and neither is a copy to the very path `fs.write` is
   narrowed to, which grants no name beside it. A file system with no
   clones, another volume, such a source or destination, a mode the owner
   cannot read, or a copy with
   `overwrite:` falls back to reading and writing 128 KiB at a time. A
   clone keeps the source's extended attributes, which a copy read and
   written does not. Neither carries the source's ACL: both take what the
   folder passes down. On Linux the bytes go by `copy_file_range`, which
   the kernel may make a reflink or a server-side copy, falling back to
   reading and writing when it refuses (`EXDEV`, `EINVAL`, `ENOSYS`, `EOPNOTSUPP`). Node reads and
   writes.
7. Errors name the path they are about: an error at the destination,
   `to`'s parent missing or `to` already there, names `to`; any other
   names `from`. An empty `from` or `to` is `the path is empty`.
8. Under `fs.under`, `from` is resolved whole and checked against the
   narrowings of `fs.read`, and `to` as `fs.writeText`'s path is, against
   those of `fs.write`: its parent resolved, its last name not.
9. Misuse is a compile error that says what to write: `replace:`,
   `force:` and the other spellings of `overwrite:`, a `mode:` (write
   `fs.chmod` after), `follow:` (the source is always followed, the
   destination never), and `fs.copy`, `fs.cp` and the like for
   `fs.copyFile`. A function that holds only `fs.read` cannot call it.

## Replacing a file whole

Reports of friction with the stdlib (no full sync on macOS, no atomic
replace), and a stdlib audit, which found a downstream app writing its own temporary
file and rename. On macOS a plain `fsync` does not reach the drive's
media.

1. `fs.writeAtomic(path, data) -> null | IoError`, with `data` a `str`
   or `Bytes`, replaces the file at `path` whole (S1-03). It needs
   `fs.write`. Any other `data` is a compile error that says what to pass.
2. The steps, which a reader, a crash or a power cut cannot see half done:
   1. The path is checked as the writes with options check it (its parent
      resolved, its last name not followed), and the root of a narrowing
      is not replaced, as `rename`'s rule is: `permission denied`. A
      directory at the path is `is a directory`, before anything is
      written.
   2. The directory is opened, for its sync at the end. One that cannot be
      opened fails the call before anything is written.
   3. In it, a new file is made with `O_CREAT|O_EXCL|O_NOFOLLOW`, named
      `.` and the name (its first 200 bytes at most, whole characters) and
      `.tmp-` and 16 letters from `a-z2-7`, drawn as `makeTempFile`'s are.
      A taken name draws new letters, up to 64 times.
   4. The data is written whole, the file is synced, closed and renamed
      over `path` (`rename(2)`, which replaces atomically), and then the
      directory is synced, so the rename lasts.
   5. Both syncs are `F_FULLFSYNC` on macOS, falling back to `fsync` on a
      file system that refuses it, as `fs.syncDir` and `f.sync(full: true)`
      are (docs/file-handle.md, "Durability"); `fsync` on Linux. On node,
      libuv's `fsync` is already `F_FULLFSYNC` on macOS.
3. A failure before the rename removes the new file and leaves the old one
   as it was: a write past the file size limit, a full disk, a failed
   sync. A failed sync of the directory comes after the rename: the file
   is replaced, but the call fails, since the replacement may not outlast
   a crash. A crash, a `SIGKILL` or a power cut between making the new
   file and the rename leaves it behind, `.` and the name and `.tmp-` and
   16 letters, beside the old file, which is whole. Later calls neither
   use nor remove such a file; a program that wants them gone can remove
   the names that start with `.<name>.tmp-` itself.
4. Modes. Without `mode:` the new file is `0o666` less the umask, as a new
   file of `writeText`'s is. With `fs.writeAtomic(path, data, mode: m)` it
   is exactly `m` (`fchmod` on its descriptor), whatever the umask: write
   `mode: 0o600` for a secret. The old file's mode, owner, extended
   attributes and other hard links are not kept: the new file is a new
   inode.
5. A link at `path` is replaced by the new file, never followed, so its
   target is unchanged. A missing parent is `not found`; it is not made
   (write `fs.makeDirs` first).
6. Only `mode:` is taken: `createNew:`, `append:` and `sync:` are compile
   errors that name the call to write instead.
7. Node's permission model (`--permission`) disables `fsync`, so there the
   call fails with `sync is disabled under node --permission` (kind
   `"unsupported"`), removes the new file and leaves the old one. A
   replace that could not be made to last would be a silent loss of
   durability.
8. Natively it is `lsc_fs_write_file`'s flag 8: src/runtime-io.c on
   macOS, with `openat`, `renameat` and `unlinkat` in the one directory
   descriptor; runtime/io.lsc on Linux, in the parent `parentOf` opens
   from the root, with `renameat2`. On node it is `$fsWriteAtomicOp`:
   by path on the root `fs`, and inside one confined walk under a
   narrowing, so the new file, the rename and the directory's sync are
   all in the checked directory.

## Watching a path

Source: a downstream app's message pickup:
new texts should wake the owner at once, not on a poll. Stdlib S2-02
(Nov 4 2026), for unified triggers: a source watches a tree, such
as `~/Library/Group Containers/group.com.apple.VoiceMemos.shared/Recordings`
for Voice Memos, and learns which path changed and how, in a long-running
host where a watch must never hang or leak.

1. `w <= fs.watch(path)` and `w <= fs.watch(dir, recursive: true)` give
   `Watch | IoError`. They need `fs.read`. The path is resolved in full,
   as `fs.readText` resolves it, and under `fs.under` the resolved path
   must lie under each narrowing: a link that leads out is `permission
   denied`. A missing path is `file I/O failed`, of kind `"notFound"`;
   under `fs.under` it is `permission denied`, of kind `"sandbox"`, when
   it leads out of the narrowing, and fails as with no narrowing when it is missing inside it
   ("Narrowing", item 3).
   1. A file: the watch sees its bytes change, and its removal.
   2. A directory: the watch sees each name in it made, removed, renamed
      and written. With `recursive: true` it sees every directory under
      it too, the ones made later included, to a depth of 128; past that
      a new directory is not followed and the watch gives `"overflow"`.
      `recursive: true` on a file watches the file.
   3. The watch never follows a link: a link in the tree is a name like
      any other, and a change where it leads is not seen.
   4. `recursive:` takes a `bool`, and is the only label: `fs.watch(dir,
      true)`, `deep: true` and `timeout_ms: t` are errors whose help says
      what to write.
2. `e <= w.next()` waits for the next change and gives a `WatchEvent`, a
   built-in struct of three fields: `kind: str`, `path: str` and
   `from: str | null`. `path` is the path the program gave
   `fs.watch`, and for a name under it, that path, `/`, and the names
   down to it, as `fs.walk` joins them. A name that is not UTF-8 still
   has each invalid part replaced with U+FFFD here, where `fs.list` now
   fails on one (a gap, since such a path can read as another's). The
   kinds:
   1. `"created"`: a name came into a watched directory: made, or moved
      in from outside the watch.
   2. `"modified"`: a file's bytes changed (a write, an append or a
      truncate), or its mode or times: the watched file, or a file in a
      watched directory. A directory has no `"modified"`: its changes are
      its names'.
   3. `"removed"`: a name went: deleted, or moved out of the watch. Each
      name under a removed directory has its own `"removed"`, the deepest
      first and each before its directory's. When `path` is the watched
      path itself, the watch has ended: the `next()` after it gives
      `null`. To follow a new file at the path, watch it again. On Linux a
      deleted file that another process still holds open gives no
      `"removed"` while it is open: inotify posts `IN_DELETE_SELF` only
      when the file goes.
   4. `"renamed"`: a name moved inside the watch, from `from` to `path`.
      The watch follows a directory renamed under its new name. A rename
      over a name (how SQLite and editors save) is one `"renamed"`, from
      the temporary name: the file it replaced has no `"removed"`. A
      rename over the watched file itself is that file's `"removed"`, and
      the watch ends (item 2.3).
   5. `"overflow"`: events were lost, and `path` is the watched path.
      The program should list what it needs again, as `fs.walk` lists it.
      The causes: more events waiting than the bound (item 3.3), the
      kernel's own queue full (item 5.3), a directory that could not be
      listed or followed (no permission, no memory, no descriptor, past
      the depth; item 3.7), a file past macOS's descriptor budget (item
      5.2), a directory renamed to a name that is not UTF-8 on node (item
      7).
   6. `e.kind` is one of these five strings: a comparison with another,
      such as `e.kind == "change"`, is an error that names the kinds, and
      for the kinds before S2-02 says which to write (item 8).
3. A watch lists each directory once, when it starts, and keeps the
   names it found, with each one's inode and kind. A change the operating
   system reports is a hint: on the next pass of the event loop (item 5)
   the watch lists the directory the hint names again and compares the
   names. So:
   1. The events are what changed between two listings. A name made and
      removed between them gives nothing. A name whose file was replaced
      between them gives one `"created"`, or a `"renamed"` from the name
      it came from. A directory removed and made again at its name gives
      each old name's `"removed"`, then the new directory's `"created"`
      and its names'.
   2. A pass gives its events in an order that replays: `"renamed"`, a
      name's old file before the one that takes its name; then what was
      under a replaced name, `"removed"`, the deepest first; then a
      `"renamed"` over a replaced name; then the other `"removed"`, the
      deepest first; then `"created"`, each directory before its names.
      A name moved into a directory that went in the same pass has its
      `"removed"` in place of a `"renamed"`. Applied in order to the
      names the program holds, they give the names the directories hold
      at the pass, on native and on node (scratchpad stress runs of 3,000
      to 5,000 random changes, Nov 4 2026, on macOS and on a Linux host
      at load 200 and more). Three renames in
      a cycle in one pass (`a` to `t`, `b` to `a`, `t` to `b`, between
      two listings) have no order that replays, and go as the listings
      found them.
   3. At most 4,096 events wait in the watch. Past that the watch drops
      the rest and adds one `"overflow"`, after the ones that fit; once
      the program takes events, new ones wait again. A pass runs only
      when no event waits (item 5), and gives at most 1,024 `"created"`;
      the rest come in the passes after, before any directory is listed
      again. So names made never overflow: 5,000 made at once arrive,
      1,024 a pass (tests/fs_watch.rs,
      `all_of_a_burst_of_names_made_arrive`). Names that went or moved
      have no such bound: 5,000 removed at once give 4,096 `"removed"`
      and the `"overflow"`. A `"modified"` of a
      path whose `"created"` or `"modified"` waits adds nothing, unless a
      `"created"`, `"removed"`, `"renamed"` or `"overflow"` joined the
      queue after it: three writes to a file before a `next()` give one
      `"modified"`, and a write to a file made since the last `next()`
      gives only its `"created"`. No other event is ever dropped as one
      that waits, so the events replay in order (item 3.2). The watch
      finds the event that waits for a path in a table by the path's
      hash, so a write costs the same however many events wait (the
      S2-02 third review: a scan of the waiting events for each write,
      under a storm of writes to 1,000 files, held the loop 2.3 s).
   4. A name gone pairs with a name come as one `"renamed"` when both
      have the same inode, device and kind, and the operating system said
      the old name was renamed: an `IN_MOVED_FROM` for it on Linux, a
      `NOTE_RENAME` on its own descriptor on macOS (a directory the watch
      follows, or a regular file; any other name pairs by inode alone).
      A file system gives a freed inode to the next file made, so without
      that a removal and a creation in one pass would read as a rename.
      The names gone are sorted by that key, so a pass pairs in time
      linear in its names, and one with no name gone pairs nothing (the
      S2-02 second review: a scan for each pair took seconds on a burst
      of 20,000).
   5. A pass lists at most 64 directories, and no more once 4,096 names
      changed in those it listed; the rest wait for the next pass, 10 ms
      later.
   6. A directory is the one the watch listed first only while its
      inode and device stay the same. Another directory at its path, as
      when it was renamed away and another renamed to its name, is not
      listed as it: its parent's listing says what went where. Another
      directory at the watched path itself ends the watch, with its
      `"removed"`.
   7. A directory the watch could not follow or list (no permission, no
      descriptor) gives one `"overflow"`, and each later listing of its
      parent tries it again. Once it works, the watch follows it, with
      another `"overflow"` for what changed in it unseen, and its first
      listing gives no `"created"` for the names it held (tests/fs_watch.rs,
      `a_directory_that_could_not_be_followed_is_tried_again`). A `chmod`
      that makes it readable is a hint for its parent on Linux and on
      node; on macOS it posts nothing on the parent's descriptor, so the
      try comes with the parent's next change.
4. `now w.close()` ends the watch. A task waiting in `w.next()` gets
   `null`, and so does every later `next()`. The descriptors close at the
   close, or when the last copy of the watch goes; a directory's watch
   ends when the directory goes, so a tree made and removed again and
   again holds nothing more (tests/fs_watch.rs,
   `a_tree_made_and_removed_leaves_nothing_behind`).
   1. `e <= w.next(timeout_ms: t)` (S1-12, Nov 3 2026) gives
      `WatchEvent | null | IoError`: also `IoError("timed out")`, of kind
      `"timedOut"`, when no change comes within `t` milliseconds. The
      watch stays open, and a change after the deadline is kept for the
      next `next()`. The deadline is checked on each pass of the loop
      (item 5). The label is required: `w.next(5)` is an error
      (runtime/watch.lsc, `lsc_watch_next_timeout`).
   2. `select` over a watch and other waits is not in the language yet
      (stdlib S2-05): a task per watch, each sending to a channel, is the
      way to wait on several, and `w.next(timeout_ms:)` the way to wait
      on one with a deadline.
   3. A stop (`h.cancel()`, `within`'s deadline; docs/m7-tasks.md,
      "Cancellation (S1-13)") ends a task's wait in `w.next()` at once,
      as it ends a sleep, on a watch the task started and on one it
      shares; the events stay in the watch for the next `next()`. Unlike
      a channel's `receive` (docs/m7-tasks.md, "Cancellation (S1-13)",
      item 3.3), `w.next()` itself never drops an event for a stop: one
      the watch handed the task as the stop came goes back to the head
      of the watch, and a `w.next()` that gave its event lets the task
      run on to its next wait, where it stops, so the code that handles
      the event runs (the S2-02 third review: on node a stop dropped the
      event the watch had just handed the task, and natively one could,
      between the wait and the check after it).
      1. Once `next()` gave it, the event is the program's, and the
         task's next stop point drops it with whatever else the task
         holds: its next wait, or, natively, the return from any
         function that can wait, which includes a helper that called
         `next()` and the task's own call, whose result `h.cancel()` then
         discards (`Cancelled`), as it does for any task stopped while it
         runs code with no wait. On
         node `h.cancel()` gives that result: a gap between the targets
         that S1-13 owns
         (the
         S2-02 fourth review measured 40 of 40 such events lost natively,
         none on node).
      2. So a reader that must lose nothing passes each event on in the
         function that called `next()`, before that function returns or
         waits again, without waiting, as with `out.trySend(e)`, or
         is stopped by `w.close()` or a message of its own rather than
         a cancel. A task that does so, loops on `next()` and is stopped
         again and again, on a watch it shares, loses nothing
         (tests/fs_watch.rs, `a_task_stopped_in_next_drops_no_event`),
         nor does one stopped while it works on the event it passed on
         (`a_task_stopped_after_next_keeps_the_event_it_passed_on`), and
         nor do 6 such tasks beside 3 readers that loop
         (`a_stopped_tasks_event_goes_back_between_passes`).
      3. An event goes back only while no other task's pass runs:
         natively a pass runs outside the event loop's lock, so the
         stopped task waits for it to end, at most one pass (the S2-02
         fourth review: the event went back at once, while another
         task's pass pushed events to the same queue). With 4,096 events
         waiting, it is lost, and one `"overflow"` says so.

      A task's own watch
      closes as the task unwinds (natively; on node, item 7.7). Before
      the S2-02 second review a stop never ended the wait natively
      (tests/cancellation.rs and tests/node_cancellation.rs,
      `a_stop_ends_a_wait_on_a_watch`).
5. A change wakes the waiting task within one pass of the event loop,
   10 ms. A pass runs only while a task waits in `w.next()` and no event
   waits in the watch: it reads the hints the kernel holds for the watch
   without blocking, at most 4,096 a read, lists the directories they
   name and compares; a write's hint is its file's `"modified"` at once.
   A pass lists only after a read that left no hint, or after 16 reads
   in a row that stopped at the bound, so a rename's two hints are read
   before its directory is listed (item 3.4), and a storm of writes that
   outruns the reads still lets the passes come: writes to 1,000 files as
   fast as another process can make them, over 100,000 a second, held
   the loop 25 ms at most, and a file made among them came as
   `"created"` (tests/fs_watch.rs, `a_storm_of_writes_does_not_hold_the_loop`;
   the S2-02 third review: 2.3 s natively and 11 s on node, item 7.8).
   While none waits, nothing reads it, and the hints wait in the kernel
   until the next `next()`. The loop passes every 10 ms already, so a waiting watch
   adds one read per pass, and takes no thread of its own
   (tests/fs_watch.rs, `a_waiting_watch_takes_almost_no_cpu`).
   Natively the waiting task runs the pass outside the event loop's
   lock (runtime/watch.lsc, `runPass`), so other tasks run while it
   lists: a burst of 20,000 names held the loop 2.9 s before the S2-02
   second review, and 30 ms or less after, on a Linux host at load 150
   (tests/fs_watch.rs, `a_burst_of_20000_names_does_not_hold_the_loop`).
   1. Linux: one inotify descriptor per watch, and on it one watch per
      directory (`IN_MODIFY`, `IN_ATTRIB`, `IN_CREATE`, `IN_DELETE`,
      `IN_MOVED_FROM`, `IN_MOVED_TO`, `IN_DELETE_SELF`, `IN_MOVE_SELF`,
      with `IN_ONLYDIR` and `IN_EXCL_UNLINK`), or one on the watched
      file. Each watch goes on the watched file or directory through
      `/proc/self/fd/N` of its `O_PATH` descriptor. The io unit opens the
      parent with `openat2` or the directory walk ("Narrowing", item 5),
      then opens the last name with `openat` and `O_NOFOLLOW`, preserving
      the protection against following a swapped-in directory link out of
      the narrowing. A
      directory removed while it is listed is not there (getdents gives
      `ENOENT`), and its parent is listed again. Linux allows each user
      128 inotify instances by default (`fs.inotify.max_user_instances`),
      shared with every other program the user runs, and 8,192 watches
      in all (`max_user_watches`) on older kernels: past the instances,
      `fs.watch` fails with `IoError("too many open files")`; past the
      watches, a directory is not followed (item 3.7). A program that
      watches many trees should share one watch of a common parent. The
      watch finds a directory by its inotify watch number in a hash table
      that shrinks as directories go: the kernel never reuses a number,
      and a table indexed by it grew with each directory ever made (the
      S2-02 third review); 200,000 directories made and removed in turn
      leave the process's memory as it was.
   2. macOS: a kqueue of the watch's own, with an `EVFILT_VNODE` filter
      (`NOTE_WRITE`, `NOTE_EXTEND`, `NOTE_ATTRIB`, `NOTE_DELETE`,
      `NOTE_RENAME`, `NOTE_REVOKE`) on an `O_EVTONLY` descriptor for each
      directory, and for each regular file in a watched directory, since
      a directory's `NOTE_WRITE` says only that a name changed, not a
      file's bytes. `NOTE_ATTRIB` is a `"modified"`: XNU posts it for a
      truncate, so a `chmod` or `touch` is one too. The macOS kernel's
      FSEvents would need a thread and a run loop, which the runtime has
      no way to host.
      The cost is one descriptor for each directory and file watched,
      out of the process's soft `RLIMIT_NOFILE`, so the watches of a
      process share a budget: half the soft limit for all of them, and a
      quarter for files. The rest stays for the program's own files and
      sockets (the S2-02 second review: a watch of a big tree took every
      descriptor, and the host's next open failed). The first time the
      budget runs short, the soft limit is raised once, to the hard limit
      or 10,240 (`OPEN_MAX`), whichever is lower, and the budget with it:
      under launchd the soft limit is 256, a budget of 128 and 64 files,
      too few for a Voice Memos folder; raised, 5,120 and 2,560. Past the
      budget the watch follows directories only: a file it holds no
      descriptor for gives no `"modified"` (its creation, removal and
      renames still come, from its directory), and the first such file
      gives one `"overflow"` for the watch. Past the directories' budget
      a directory is not followed (item 3.7). A file's hint finds its
      name through a hash table by its descriptor, so a write costs the
      same however many files its directory holds (the S2-02 third
      review: a scan of the directory's names for each).
   3. On Linux, if more events come between two reads than the inotify
      queue holds (`max_queued_events`, 16,384 by default), the kernel
      drops them and posts `IN_Q_OVERFLOW`. Two reads are one pass apart
      while a task waits, and any time apart while none waits (item 5,
      the code reviewer). The watch then gives
      `"overflow"` and lists every directory again, so the names it holds
      are right again; what changed in between has no events.
6. Native on Linux and on macOS on arm64. On macOS on x86_64 the runtime
   has no raw kqueue call, so `fs.watch` gives `file I/O failed`.
7. On `--target node` (src/jsgen-runtime-watch.js) the watch lists and
   compares as natively, and gives the same events in the same order,
   with node's `fs.watch` for the hints: on Linux one watcher per
   directory (libuv's inotify), on macOS one recursive watcher on the
   root (FSEvents). The differences:
   1. Node states each name at each listing, so a new size, mtime or
      ctime is a `"modified"` there even when no hint said so.
   2. Pairs are by inode, device, kind and birth time, since node's hints
      do not say which name was renamed; a file system with no birth time
      pairs by inode alone. A directory whose inode or birth time changed
      at its path is another directory (item 3.6).
   3. A directory renamed to a name that is not UTF-8 is not followed,
      and the watch gives `"overflow"`: node's watchers take a path as a
      `String`.
   4. Node's watchers do not hold the process open: while a task waits in
      `next()`, a timer does.
   5. On macOS node starts a watcher on a later turn of its loop, so a
      change made just after `fs.watch` can come with no hint. The watch
      lists every directory again (or states the watched file again)
      100 ms and 1 s after it starts, and gives what changed then.
      FSEvents can post a hint seconds late on a busy system (it did
      while other tests made bursts of thousands of names, Nov 5 2026):
      a listing then sees a change before its hint, and the late hint
      lists one directory alone, so a rename across two directories can
      come as a `"removed"` and a `"created"`. The events still replay
      (item 3.2); natively a pass reads every hint the kernel holds
      before it lists, unless a storm of writes outruns the reads (item
      5).
   6. The checks of item 1 are `fs.readText`'s on node (`$fsReadTextOp`),
      with its messages.
   7. A watch whose last copy goes without `close()` (dropped, or held
      by a task that was stopped) closes once node's garbage collector
      collects its handle (a `FinalizationRegistry`), where natively its
      drop closes it at once. Node runs those callbacks from its event
      loop only, so while a watch is open, each slice of the scheduler
      returns to the loop, and a sleep waits on a node timer rather than
      `Atomics.wait` (jsgen-runtime-watch.js, `$watchOpen`). 10,000
      watches dropped, stopped by a cancel or by `within`, or closed,
      hold a steady 120 MB under `--max-old-space-size=128`, where they
      held 1.3 GB to 6.8 GB before the S2-02 second review; with no cap
      node lets its heap grow to some hundreds of MB before it collects.
      On macOS each watch also holds FSEvents' own memory, 115 KB to
      200 KB, that V8 does not count, so it saw no reason to collect:
      2,000 watches started and dropped held 300 MB, 3,000 more than
      500 MB, and a source restarted by a cancel 12,000 times 1.1 GB (the
      S2-02 third review). There each watch of a directory now holds a
      buffer of 1 MB that V8 counts as memory outside its heap and that
      nothing writes, so V8 collects as they mount, some 64 at a time:
      3,000 watches started and dropped, 30 at a time, add about 90 MB,
      where they added 400 MB and more without it (tests/fs_watch.rs,
      `on_node_dropped_watches_are_closed`), and the source restarted
      12,000 times holds 250 MB. That is still about 10 KB a restart:
      node's FSEvents layer keeps memory for each watcher it closes while
      dozens are open, about 8 KB a watcher with 50 open in a plain node
      script, and none with one open at a time, so collected watches
      grow a program that restarts its watch thousands of times; native
      does not. A stopped task's watch is not closed at the stop: the
      task may have handed it to another, which the runtime does not
      track on node, so it is collected as a dropped one is. `close()`
      frees it at once. Sharing one FSEvents watcher per root would end
      the growth.
   8. Node's thread is its event loop, and node states each name it
      lists, so a pass states at most 2,048 names, and a bigger directory
      is listed on over the passes after, its names as they were read at
      the first; a hint for it meanwhile lists it again once it is whole
      (`$watchPassStats`). A burst of 20,000 names held node's loop 1.2 s
      before the S2-02 second review and about 0.2 s after. The listing
      `fs.watch` starts with is whole: 50,000 names take about a second
      of the loop. A hint that a file changed only marks its name; a
      pass states a directory's marked names together, each once, within
      the same 2,048 (half of them while directories wait to be listed),
      and the rest on the passes after (`$watchRestale`). Writes to 1,000
      files as fast as another process can make them held node's loop
      some 0.1 s at most, where a state of each name at each hint held
      it 11 s (the S2-02 third review).
   9. On macOS FSEvents posts a file's writes when its writer closes it:
      a file held open and appended to, as a log or SQLite's -wal file
      is, gives no `"modified"` while it stays open, in a watched
      directory or as the watched file, and its writes come at its close
      (Nov 5 2026: 30 appends to three files held open gave nothing for
      4 s, and a `"modified"` for each file at their close; natively each
      append is one). A program that must see such writes as they come
      builds natively, or reads `fs.info(path).size` on a timer.
   10. On Linux libuv does not pass on `IN_Q_OVERFLOW`, so node counts
       its watchers' hints in each turn of its loop. A turn that reaches
       the host's `max_queued_events` or 16,384, whichever is lower (read
       once from /proc), gives each open watch one `"overflow"` and lists
       every directory again, and the node watchers close until the next
       turn, so a burst the kernel drops (item 5.3) still comes by the
       listing, and no turn reads a storm without end. A host that raised
       the bound can get an `"overflow"` the kernel did not give, which
       only lists again.
8. Before S2-02, `w.next()` gave the kind's text, `"change"`,
   `"entries"` or `"delete"`, and `fs.watch` took no `recursive:`.
   `"change"` is now `"modified"`; `"delete"` is the watched path's
   `"removed"`; `"entries"` is one of `"created"`, `"removed"` or
   `"renamed"`, with the name. A program that compares `w.next()` with a
   string, or `e.kind` with an old kind, is an error whose help says
   this (docs/upgrading/next/w-next-gives-a-watchevent-fs-watch-takes.md).

## The node target

1. Each operation above behaves as on native, with the same messages and
   the same names for temporary files, `makeDirs` and `writeAtomic`
   included, and `fs.copyFile`, `fs.listInfo`, `fs.walk` and `follow:`
   (S2-01), and `fs.watch` (S2-02; "Watching a path", item 7), except
   `fs.realPath`, `fs.readLink`, `fs.readBytes` and `fs.symlink` (task
   1973) and `fs.makeFifo` (as node has no
   mkfifo): node has no implementation yet, so a program that calls one
   on `--target node` is a compile error naming the call, as `gpu` and
   `camera` already are.
2. Node has no `RENAME_NOREPLACE`. `noReplace: true` is `link(from, to)`
   then `unlink(from)`: `link` refuses an existing target in one step.
   1. It works for a file only. A directory or a symbolic link (macOS's
      `link` follows one) is `not supported by the file system`.
   2. Between the two calls both names exist. If the `unlink` fails, both
      remain.
3. Under node's permission model (`--permission`), which disables
   `fchmod`, a new file is created with the mode itself. If the umask
   removed a bit, the file is removed again and the call is
   `permission denied`, as `makeDir` does there. `chmod` sets the mode by
   path after `lstat` says it is not a link. `fs.copyFile` creates its
   copy with the source's mode; a copy whose mode is not that (the umask
   removed a bit), or a file it would write over whose mode is not
   already the source's, is `permission denied` there, and a copy it
   created is removed again.
4. `fs.copyFile` on node reads and writes; it makes no clone.

## Narrowing

1. Under `fs.under(prefix)`, each operation checks the path as M5 does,
   after resolving `..` and symbolic links in the parent directory. For
   `makeDir`, each level of `makeDirs`, `remove`, `removeDir`, the writes
   with options, `writeAtomic`, the appends,
   `chmod`, `rename`, `readLink` and `symlink`'s `linkPath`, the last
   component itself is not resolved: it may not exist yet, or it may be a
   link. `realPath` and `readBytes` resolve it too, as `list` does, and
   check the fully resolved path again.
2. A refusal by the narrowing says "permission denied", as the system's
   does; its `IoError.kind` is `"sandbox"`, and the system's is
   `"permission"` (docs/reference.md, "Built-in errors").
3. A path that cannot be resolved fails inside the narrowing, as with no
   narrowing, when the longest prefix of it that resolves lies under
   each narrowing and the name after that prefix does not exist: a
   missing file, or a missing directory on the way to it, is the
   system's failure, `"notFound"`, with the message the call gives with
   no narrowing ("file I/O failed" for `readText`, "not found" for
   `info`). Every call checks it the same way, natively (runtime/io.lsc's
   and runtime/capabilities.lsc's `failsInside`, src/runtime-io.c's
   `io_fails_inside`) and on node (`$fsFailsInside`). Any other path that
   cannot be resolved is the narrowing's refusal, "permission denied" of
   kind `"sandbox"`, as before S1-01: one that leads out through `..`, a
   link to a missing file outside (the link exists, so the name is not
   missing), or a prefix that fails another way (a loop of links). The
   answer tells nothing of what lies outside a narrowing: the check reads
   only names inside it.
4. The check runs after the call's own resolve failed, so another task or
   process may change the tree in between (S1-03).
   1. Only a resolve that found a name missing (`ENOENT` or `ENOTDIR`)
      can fail inside. Natively, any other failure is the narrowing's
      refusal: a link that became a directory while the resolve read it
      (`EINVAL` from `readlink`) is "permission denied", never "I/O
      failed". On node, where the failure's code may be one an earlier
      step left, the rule of item 3 stands for those.
   2. A name the check finds there, on the way to the path, that resolves
      now, was made after that failure: two `makeDirs` calls making one
      tree at once each find the other's directories so. Then the check
      starts again from the whole path, at most 16 times, rather than
      refuse a path inside; a whole path that resolves now fails inside
      when it resolves under each narrowing, and the call gives the
      failure it had, "not found" (which sends `makeDirs`'s walk up a name
      and down again). A name that is there but does not resolve, such as
      a dangling link, is still the narrowing's refusal.
5. Natively, a checked path is reached with no link on it followed,
  in one system call where it can be (runtime/io.lsc).
   Each guarantee and its test,
   runtime/tests/path_walk.test.lsc unless named:
   1. The call opens the checked path's directory, never the path whole.
      `parentOf` first opens it from the root in one `openat2` with
      `O_PATH | O_DIRECTORY | O_NOFOLLOW` and `RESOLVE_NO_SYMLINKS`
      (which implies `RESOLVE_NO_MAGICLINKS`): a link at any directory
      on the way, swapped in after the check or not, fails it, and is
      never followed. tests/fs_under_swap.rs races that swap against
      every call; "refuses a link in the middle that leads out".
   2. Where that `openat2` fails, for any reason, its error is dropped
      and the walk it replaced runs: the root, then each directory, one
      `openat` with `O_NOFOLLOW` at a time. So every failure, its member
      and its message, is the walk's, as it was. A directory path handed
      to `parentOf` with an empty name on it (`//`) goes to the walk
      alone, which refuses it; no caller hands it one, since each passes
      text `resolve` or `filePath` spelled (a resolved directory and a
      last name), which has none. (A path a program gives
      with `//` in it, as the transcript's "empty" spelling, is resolved
      first, and reads the file inside.) "gives the same transcript when
      openat2 is missing (ENOSYS)" and "... when seccomp refuses openat2
      (EPERM)": every answer of six calls on 18 spellings of a path,
      each with no narrowing, under
      `fs.under` of a folder and under `fs.under("/")`, is the same with
      `openat2` failing under strace as without.
   3. The real path checked against each narrowing is the one it was.
      `resolve` first opens the whole path, from the root or after
      getcwd's text, in one `openat2` with `O_PATH` and
      `RESOLVE_NO_SYMLINKS` (`quickResolve`). Where that succeeds, each
      name exists, each but the last is a directory and none is a link,
      so realpath(3) follows no link, and its answer is the path's names
      with `.` and empty names dropped and each `..` taking off the name
      before it, which `quickResolve` spells. Anything else, a link
      included, is the old walk, one `fstatat` and `readlinkat` a name.
      `..` out of a narrowing resolves out of it and is refused: "refuses
      .. out of the narrowing"; "reaches a deep file inside the
      narrowing, by every spelling".
   4. On the way to a checked path, /proc's magic links
      (`/proc/self/root`, `/proc/self/cwd`, `/proc/<pid>/fd/N`) are
      followed only by their text, by `resolve`'s walk: `openat2` refuses
      them, and neither way opens through one. Two deliberate exceptions
      open a magic link at the last name, as before this change: a read
      by `fs.readBytes` of exactly `/proc/self/exe` with no narrowing
      (`openSelf`; `fs.readText` of it resolves the link's text as of
      any other), and this
      process's own standard input, output or error as a pipe or socket
      (`openPathless`). "follows /proc's magic links by
      their text, and refuses one that leads out".
   5. A narrowing's root is its real path, kept from when the narrowing
      was made (item 7), and both ways start from the root, so `fs.under("/")` and a narrowing of a
      folder give the walk's answers (the transcript's `root` and `jail`
      lines).
   6. Where `openat2` is missing, the walk runs: a kernel before 5.6 or
      a seccomp filter that answers ENOSYS, or one that answers EPERM
      (either remembered for the process after the first), and macOS,
      which has none.
   7. On Linux, the paths of item 3's test that have no link on them are
      reached by `openat2` alone, with no walk: "reaches link-free
      paths with openat2 alone" counts the calls under strace.
6. A narrowing may name a file not made yet: `fs.write.under(path)`
   before the first `fs.writeText(path, ...)`. A narrowing that resolves
   is its real path, as before, resolved once as the narrowing is made
   (item 7); one whose last name alone is missing is
   its parent's real path and that name, so the write creates the file
   and nothing beside it (runtime/io.lsc's `narrowingPath`, node's
   `$fsNarrowingPath`). A missing parent still refuses, and so does a
   dangling link at the name. A narrowing whose last name is a link to a
   file is the link's own path, not its target, so whoever can write its folder cannot point it
   elsewhere; a write follows the link (`textPath`), lands outside, and
   is refused. A link to a directory still resolves, as `/tmp` on macOS
   does. A link planted at the name after the check fails at the open,
   since every write opens its last name with `O_NOFOLLOW`
   (`openResolved`; node's `writeText`). tests/fs_under_new_file.rs,
   natively and on node: the file is made; a sibling, a missing parent,
   a dangling link, a link to a file outside that the narrowing names,
   and a link at the name under a folder's narrowing are refused, with
   nothing outside written; and a race swaps a link in and out at the
   name while the program writes it 3,000 times, and the file outside
   never changes.
7. A narrowing's root is resolved once, when the call that passes it
   makes it. The call resolves the path by
   item 6's rules and keeps the real path in the narrowing's place
   (runtime/io.lsc's `narrowingPin`, node's `$fsPin`); every copy of the
   narrowing, a task's, a generator's or a closure's and
   `fs.removeOnExit`'s, holds that path. Each operation compares with the
   kept path and never resolves the narrowing again. A `--grant`
   narrowing is resolved as `main` starts.
   1. A link swapped in later at the narrowing's name, or anywhere on its
      path, does not move it: an operation through the link reads a real
      path outside it and is refused, and one racing the swap fails at the
      walk, which follows no link (item 5). Whoever can write the folder
      that holds the narrowing's name can no longer point it elsewhere.
   2. A path that does not resolve when the narrowing is made (a missing
      parent, a folder it may not search, a loop of links) leaves the
      narrowing empty, and every call under it is refused, kind
      `"sandbox"`, even after the folder appears. Make the narrowing after
      the folder exists.
   3. What a deploy sees. A rename-over deploy, a new folder renamed over
      the old path, reaches every narrowing, old and new, since the kept
      path is the same text. A symlink-flip deploy, `current` pointed at a
      new release, reaches each narrowing made after the flip; a narrowed
      function already running keeps the release it started with.
   4. How to narrow again: call the narrowed function again.
      `serve[fs.under(root)](...)` resolves `root` as that call runs, so a
      long-running server that should follow a flipped link narrows anew
      for each request, or restarts, or narrows once to the folder that
      holds the link and reads through it: each read then resolves the
      link as it stands, inside the pinned folder. One package server does
      this, narrowing to `<srv>` to serve `<srv>/current`
      (its `servedFolder`).
   5. `fs.removeOnExit(path)` under a narrowing resolves the path's parent
      before it compares: the parent's longest prefix that resolves, then
      its remaining names, then the last name as written, never followed
      (`lsc.io.registered_path`; node's `$cleanupResolved`). So a path
      written through the link the narrowing was made through, a link at
      the last name that leads outside (a deploy's `current`, which the
      exit removes itself) and a path below a folder not made yet are
      registered; a path through a link in its middle that leads outside
      is refused at registration.
   tests/fs_under_pin.rs, natively and on node: the swap of criterion 1,
   from the narrowed call and from a task; a narrowing made before its
   folder stays refused; and the four `removeOnExit` cases.
   bench/efficiency/narrowed_writes.lsc times a narrowed call of 0, 1 and
   100 writes.

## Waiting

1. Each operation waits for I/O, like `fs.readText`: `x <= fs.info(path)`,
   `found <= fs.exists(path)`.

## Tests

1. tests/programs/number-bases.lsc, tests/programs/files.lsc.
2. tests/errors/make-dir-mode-range.lsc, info-needs-read.lsc,
   remove-needs-write.lsc.
3. tests/m11.rs: modes and ownership seen by the operating system; `info`
   on a link; `fs.under` refusals; `modified` equals the operating system's
   `st_mtime` for a file, a link and a directory, and `info` outside
   `fs.under` or on a missing path is refused (task 1973).
4. tests/fs_write_ops.rs, on native and node: `rename` replaces;
   `noReplace:` refuses an existing target; `createNew:` refuses an
   existing file and a link, and does not follow the link; the mode is set
   at creation under umask 077 and 777, seen with `stat`; append adds to
   the end and creates with the mode; `chmod` sets modes and refuses a
   link; temporary names are new, private and different; `fs.under`
   refusals; node's permission model.
5. src/capability_runtime_tests.rs: one test per task 1973 call, native
   only. `realPath` resolves a symlink and refuses a path outside
   `fs.under`; `readLink` returns a link's raw target and refuses a path
   that is not a link; `readBytes` round-trips bytes that are not valid
   UTF-8, refuses a missing path, and refuses a link at the leaf that
   escapes `fs.under`; `symlink` creates a link and refuses a `linkPath`
   outside `fs.under`.
6. The removeTree tests that could remove real files, in tests/m11.rs and
   tests/node_fs.rs, run under `strace` with each removal syscall made to
   fail, so a regression removes nothing: the file system root, a link to
   `/` (as `link` and `link/`), and the parent swapped for a link. They
   skip where no strace with `-e inject` is found. With
   `LSC_REQUIRE_STRACE=1` on Linux, a missing one fails them instead, so a
   runner cannot pass them unrun. App B's CI
   sets it on the lightscript runners. The fchmodat2 tests in
   tests/fs_write_ops.rs read it too.
7. tests/fs_watch.rs, on Linux and macOS on arm64: a write,
   an append and a truncate are each a `change`; a name created and one
   removed in a watched directory are each `entries`; a rename over the
   watched file, and a removed watched directory, give `delete` then
   `null`; three writes while nobody waits give one `change`, and a
   directory's kinds keep their order; a close ends a waiting `next` with
   `null`; a missing path fails, and `fs.under` refuses a path outside it,
   `..` included; on Linux, a second of waiting costs under 100 ms of CPU.
   src/check/streams.rs checks the types, `fs.read` and the waits.
   tests/bounded_waits.rs runs `w.next()` and `w.next(timeout_ms:)`
   (S1-12), and tests/compiler_lsc_bounded_waits.rs, on x86_64 Linux,
   runs the same programs built by lsc, whose typed path links
   runtime/watch.lsc as a scheduled unit (compiler/lsc/lower_io.lsc,
   units.lsc).
8. tests/fs_exists.rs, on native, and tests/node_fs.rs on node: `exists`
   is `true` for a file, a directory, a link and a dangling link, `false`
   for a missing path and a path under a file, `permission denied` for a
   parent the program cannot search and outside `fs.under`; its errors,
   the waits, `fs.read`, and the help for `fs.existsSync`-style names.
9. tests/fs_make_atomic.rs, on native (and with fchmodat2 refused, on
   Linux with strace) and on node, plain and poisoned (S1-03): `makeDirs`
   makes each missing parent, keeps what is there, and gives `already
   exists` and `not a directory` for a file or a link to one in the way;
   each new directory's mode with and without `mode:` under two umasks;
   `fs.under` refusals, a link out never counted as a directory;
   `writeAtomic` replaces a file, a link (not followed) and writes `Bytes`,
   with the umask's mode or exactly `mode:`, refuses a directory, a
   missing parent and a read-only directory, and handles a 249-byte name;
   `fs.under`, its root included; a write past `ulimit -f` leaves the old
   file and no new one; calls at once, and 50 rounds of three
   `makeDirs` at once under `fs.under`; node's permission model; the
   compile errors and their help; and `lsc doc fs`. tests/node_fs.rs runs
   both beside native too, and tests/file_handle.rs has node refuse
   `f.lock` and `f.unlock` at compile time.
10. tests/fs_more.rs (S2-01), on native, node and node with the poisoned
    prelude, each run matching native's byte for byte under umask 077:
    `fs.walk` and `fs.listInfo` over links into the tree, out of it,
    dangling and back up to an ancestor, and an unreadable directory, with
    and without `follow:` and `fs.under`, and a walk that is lazy and one
    that stops early; `fs.info(path, follow: true)`; `fs.copyFile` of a
    mode umask 077 would change, over 3 MB, an empty file, a set-user-ID
    file, from a link, to a link and a dangling link (never followed, and
    no clone's name left), over a file, a read-only file, a directory and
    the source itself, from a FIFO and a socket and over each, from an
    unreadable file and into a read-only directory, a copy's time (newer
    than its source's, a macOS clone's too) and, on macOS, a source with
    the `hidden` flag, and its `fs.under` refusals; `makeTempDir` and
    `makeTempFile` with `dir:`; `modifiedNs` with nanoseconds and before
    1970, and on a Linux tmpfs at the lower edge of `int`'s range; on
    Linux, a name that is not UTF-8; the compile errors for each misuse; a
    program with its own `DirEntry`; a `FileInfo` literal, and the error
    for one without `modifiedNs`; and the error for a local `fs` whose
    methods take these names.
    Neither build may warn. Its tests/fs_more/golden.lsc is a program of
    `// expect:` lines, outside tests/programs, since lsc stands aside at
    these calls.
