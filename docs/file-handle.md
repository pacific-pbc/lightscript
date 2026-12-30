# The file handle

Source: the LightScript SQLite design, "LightScript today" item 2, and the OS layer it needs. The shape was
agreed on Oct 11 2026 by the SQLite team, the runtime team and the maintainers.
M11's `fs` reads and writes whole files. SQLite's pager also needs a file it
keeps open: reads and writes at an offset, `fsync`, `ftruncate`, the size,
and byte-range locks.

This is the checker, the node target, the native target on Linux and on
Apple Silicon macOS, and the tests. A native build on Intel macOS refuses
each call at compile time (see "Native", item 2).

## Opening

1. `fs.open(path, write: false, create: false, noFollow: true, setTimes:
   false) -> FileHandle | IoError`. Each option may be left out, and those
   given come in that order; the defaults are the values shown.
   `setTimes: true` opens read-only with leave to set the file's modified
   time ("Times").
2. Capabilities:
   1. `write: false` needs `fs.read`.
   2. `write: true` needs both `fs.read` and `fs.write`, because a handle
      that writes also reads.
   3. `write:` and `create:` must be `true` or `false`, written out, so the
      call shows the capabilities it needs, as `proc.start`'s options do.
      `noFollow:` may be any `bool`.
   4. `create: true` needs `write: true`.
   4.5. `setTimes: true` needs `write: false` (a handle that writes may set
      the time already) and both `fs.read` and `fs.write`, since it changes
      the file's metadata. It must be `true` or `false`, written out, as
      `write:` is.
   5. The path must lie under every `fs.under` narrowing of each capability
      the call needs, `fs.read`'s and `fs.write`'s alike. This is checked
      once, at the open.
3. Links:
   1. With `noFollow: true`, the parent is resolved and the last name is
      not. A symbolic link there is an `IoError`: `is a symbolic link`.
      SQLite's `SQLITE_OPEN_NOFOLLOW` works this way.
   2. With `noFollow: false`, the path is resolved whole, as `readText`'s
      is, and the resolved path is checked and opened.
   3. Under a narrowing, the open walks to the file's directory one
      component at a time, and refuses a symbolic link or a directory that
      changed since it was checked. Either way the last name is opened with
      `O_NOFOLLOW`, which refuses a link there and covers that name only.
      So a component swapped for a link after the check is refused, never
      followed out of a narrowing.
4. Only a regular file opens. A directory is `is a directory`, and a FIFO,
   a socket or a device is `not a regular file`. The open is non-blocking,
   so a FIFO cannot hang it, and there is no label for it: every
   `fs.open` is O_NONBLOCK, native and node, and so is every `d.open`
   (native only: directory handles are a compile error on node).
   1. The open checks its descriptor's type with fstat, not the path's,
      and rejects a FIFO swapped in after an earlier check (`fs.info`,
      `d.infoAt`) without waiting for a writer. No additional
      regular-file type check is needed after a successful open; callers
      must still validate any owner, permissions or identity their
      application requires. `noFollow: true`, the default, refuses a link
      at the last name; `d.open` always does. With `noFollow: false`,
      `fs.open` may follow a link swapped in after a caller's metadata
      check, subject to capability narrowing; node and narrowed native
      opens still reject a link swapped into the resolved last name after
      resolution.
   2. The descriptor keeps O_NONBLOCK, which Linux and macOS ignore for a
      regular file's reads and writes, so `readAt` and `writeAt` give
      whole results as on a blocking descriptor and nothing clears the
      flag. `lock` uses `F_SETLK`, which never waits either way.
   3. On Linux, `fs.open` (native and node) and `d.open` (native only)
      fail at once, never waiting, when another process holds a lease on
      the regular file (fcntl `F_SETLEASE`, as nfsd and Samba take) that
      conflicts with the requested access: open(2) gives EWOULDBLOCK, and
      the error is an `OtherIoError`, `I/O failed: another process holds
      a lease (EWOULDBLOCK)` (before, a bare `I/O failed`).
      `fs.copyFile`'s opens of its source and its destination, which are
      O_NONBLOCK too, give the same error. The open starts the kernel's
      lease break, so the holder is told to let go, and the same open
      succeeds once it has (or once the kernel's lease-break time,
      `/proc/sys/fs/lease-break-time`, 45 s by default, has passed): a
      caller that would rather wait retries it. Waiting in the open
      itself would mean reopening the name without O_NONBLOCK, which a
      FIFO swapped in meanwhile would hang; an opt-in wait may come
      later. A FUSE file system's own EAGAIN at an open is named a lease
      too. On macOS, EAGAIN is named as any errno with no kind is, as
      `I/O failed: <words> (EAGAIN)`.
      1. `fs.readTextStrict`, `fs.readTextLossy`, `fs.writeText` and
         `fs.writeBytes` wait instead: natively (runtime/io.lsc,
         `readTextOpen` and `writeTextOpen` reopen without O_NONBLOCK,
         and `openForWrite`, for the write forms with options, never
         sets it), and on node without `fs.under`.
      2. On node under `fs.under`, `fs.readTextStrict` and
         `fs.readTextLossy`, and `fs.writeText` and `fs.writeBytes`
         called without `createNew:` or `mode:`, open with O_NONBLOCK and
         fail with `file I/O failed: another process holds a lease
         (EWOULDBLOCK)`. The writes with options, and `fs.appendText` and
         `fs.appendBytes`, keep their blocking open and still wait there.
      3. `d.openBeneath` retries its EAGAIN ("Opening beneath a held
         directory"). After its 16 retries it says `openat2 exhausted its
         EAGAIN retries`, not the lease: openat2's EAGAIN can also be a
         rename racing its walk, and nothing it can read afterwards tells
         the two apart.
      4. Calls that open a file only on the way to their real work go on
         past a lease: natively already, and on node too. On
         node, `fs.chmod` and `fs.rename(noReplace: true)` take EAGAIN as
         a found file, which must then pass the real-path check, as
         `EACCES` must (`$fsOpenFoundFile`), though that O_NONBLOCK open
         still starts the holder's lease break, which native's chmod and
         rename, opening nothing, do not; and `fs.diskSpace` under
         `fs.under` opens with O_PATH, which breaks no lease, as native's
         does.
      5. Natively, `fs.tryLock` and `fs.lock` open their lock file to read
         and write with O_NONBLOCK, so a lease on it fails the call at
         once with `fs.open`'s error (docs/file-lock.md); the node target
         refuses both at compile time.
5. The open never truncates and never appends. A file it creates has mode
   0644 less the umask, which is SQLite's `SQLITE_DEFAULT_FILE_PERMISSIONS`.
   The descriptor is close-on-exec.
6. A missing file, with `create: false`, is `not found`. Under an
   `fs.under` narrowing, a path that cannot be resolved is
   `permission denied`, a `SandboxError`, when it leads out of the
   narrowing or fails other than as missing, such as past 40 links in all
   (ELOOP); a missing directory on it, or, with `noFollow: false`, a
   missing file, inside the narrowing is `not found`, as with no narrowing
   and as for `fs.readText` (docs/m11-files.md, "Narrowing", item 3;
   S1-01). A dangling link at the name, with `noFollow: false`, is
   `permission denied` even when it points inside the narrowing, since
   where it leads cannot be checked (runtime/io.lsc's `failsInside`;
   tests/file_handle.rs, `open_checks_the_path_under_each_narrowing`).
   1. A file where the path needs a directory, such as `a/b` with `a` a
      file, is `not found` (ENOTDIR), with a narrowing or without. For
      `fs.syncDir` it is `not a directory`. Node and native agree.
   2. An empty path is `the path is empty`, a `NotFoundError`, for
      `fs.open` and `fs.syncDir`, on node and native, and
      under a narrowing too: the call fails before any path is resolved,
      as every `fs` call does with an empty path (S1-01).
7. A path that ends in `/` names a directory, never a regular file. So
   `fs.open` refuses it as `not a directory` before any check: with
   either `noFollow:`, for a create, and under a narrowing. POSIX's `open`
   refuses a file or a create there too (ENOTDIR, EISDIR).

## The handle

1. A `FileHandle` carries the authority of its open, as a `Stream` does
   (M8). Its methods list no capability. A function that waits on one and
   lists none is called without `<=`, through an interface too.
2. Every method but `close` waits: `x <= f.readAt(0, 4096)`. A method may
   run as a task of its own: `t = task f.readAt(0, 4096)`.
3. `f.readAt(offset, n) -> Bytes | IoError` gives `n` bytes, or fewer only
   at the end of the file: a short read is read on. Some details:
   1. `n` of 0 gives empty `Bytes`.
   2. A negative `offset` or `n` is `a negative offset or length`.
   3. The result grows as the bytes arrive, never from `n` alone, so a
      corrupt page header that asks for any `n` costs only what the file
      holds.
   4. A result past 2147483647 bytes, or one the memory budget refuses, is
      `out of memory budget`, never a stop.
4. `f.writeAt(offset, bytes) -> null | IoError` writes every byte, or gives
   an error.
   1. A write past the end extends the file, and the gap reads as zeros.
   2. On a handle opened without `write: true`, it is
      `the file handle is read-only`.
5. `f.sync() -> null | IoError` is `fsync`. `f.sync(full: true)` is
   `fcntl(F_FULLFSYNC)` on macOS, falling back to `fsync` if that fails, as
   SQLite's unix VFS does; on Linux `full:` makes no difference. There is
   no `fdatasync`: a `dataOnly:` label can come later without changing any
   caller. See "Durability" for why `full:` is not the default.
6. `f.truncate(size) -> null | IoError` is `ftruncate`. It needs a handle
   that writes.
6.5. `f.setModifiedNs(ns) -> null | IoError` sets the held file's modified
   time, signed nanoseconds since the epoch as `FileInfo.modifiedNs` gives
   it, on a handle opened with `write: true` or `setTimes: true`
   ("Times").
7. `f.size() -> int | IoError` is `fstat`'s size, an `int in
   0..9223372036854775807`.
8. `f.linked() -> bool | IoError` is true while the file still has a name:
   `fstat`'s link count, `st_nlink`, above 0. It is false once the last
   name is removed, while the handle still reads and writes the file.
   SQLite's unix VFS checks a file it keeps open this way (`verifyDbFile`).
9. `f.lock(start, length, shared: b) -> bool | IoError` takes a POSIX record
   lock (`F_SETLK`, `F_RDLCK` or `F_WRLCK`). `f.unlock(start, length) ->
   null | IoError` releases one (`F_UNLCK`).
   1. `lock` never blocks. It gives false when another process holds a
      lock that conflicts; the pager retries under its busy timeout.
   2. Locking a range exclusively when it is already held shared converts
      the lock, as POSIX does.
   3. An exclusive lock (`shared: false`) needs a handle that writes.
   4. A length of 0, which POSIX reads as "to the end of the file", is
      `a lock's length must be positive`. SQLite never uses it.
   5. A range whose last byte is past offset 2^63 - 1 is
      `a lock's range ends past the largest offset`, as `fcntl` refuses it
      (`EOVERFLOW`).
   6. These are SQLite's unix VFS byte ranges, so a LightScript program and
      a real `sqlite3` on one file exclude each other.
   7. Native only: `lock` and `unlock` are a compile error on the node
      target ("Node", item 2).
10. Locks belong to the process, the same on every target, as POSIX has
    them. Two handles on one file in one process never exclude each other,
    and an unlock through one releases the range for both. The engine opens
    one handle per database file per process, and its lock registry
    handles exclusion inside the process.
11. `now f.close()` closes the handle. A second close does nothing. After a
    close every method is `the file handle is closed`. A close while
    operations are in flight releases the descriptor only when the last of
    them ends; a task that has not started by the close gets
    `the file handle is closed`. As a statement it drops the close's own
    result on purpose; waited, it gives it ("Closing").
12. `fs.syncDir(path) -> null | IoError` syncs a directory, so that the
    entries made or removed in it last. It needs `fs.write`. It is `fsync`
    on Linux and `fcntl(F_FULLFSYNC)` on macOS, falling back to `fsync`
    ("Durability"). The directory is opened with `O_DIRECTORY` and
    `O_NOFOLLOW`: a file is `not a directory`, and so is a path with a file
    where a directory should be, under a narrowing too. A link to a
    directory is `not a directory` too, since `O_DIRECTORY | O_NOFOLLOW`
    refuses a link that way, on Linux and on macOS 27 alike, natively and on
    node (`tests/file_handle.rs`,
    `a_fifo_or_a_search_only_directory_on_the_path`). A macOS that refuses
    it as `ELOOP` instead gives `is a symbolic link`.

## Held identity

1. `f.info() -> FileInfo | IoError` is `fstat` of the descriptor the
   handle holds, never of a path: the file opened, whatever its names
   are now. One call is one `fstat`, but the kernel need not read every
   field at one instant: a change racing the call can show in some
   fields and not yet in others (stat(2), "NOTES"). It waits, as every
   method but `close` does.
2. `FileInfo` has, beside `kind`, `mode` (0 to 0o7777, the set-user-ID,
   set-group-ID and sticky bits too), `size`, `modifiedNs`, `device` and
   `inode`: `uid` and `gid` (st_uid and st_gid), `links` (st_nlink, 0
   once the last name is gone), `changedNs` (st_ctim in nanoseconds,
   saturated as `modifiedNs` is) and `allocatedBytes` (`int | null`: st_blocks
   times 512, the bytes allocated in 512-byte blocks; `0` for an empty
   or wholly sparse file, `null` where st_blocks is missing, negative or
   would overflow; docs/m11-files.md, "File information", item 11).
   `fs.info`, `fs.listInfo` and `fs.walk` give the same fields for a
   path.
3. Two `FileInfo`s of one held file compare field by field: equal
   `device`, `inode`, `mode`, `uid`, `gid`, `links`, `size`,
   `modifiedNs` and `changedNs` before and after a sequence say the
   system recorded no change it times by ctime, at its clock's
   resolution. They are not proof against every change in between: two
   changes within one ctime tick, or a clock set back, can leave the
   fields equal.
4. `tests/file_handle.rs`, `info_reads_the_held_descriptor`: the fields
   match the test's own `lstat` of the file; after a chmod by path, the
   removal of both names and a new file at the path, `f.info()` still
   reads the file held (its mode, 0 links, its inode), on node and
   natively.

## Times

1. `f.setModifiedNs(ns) -> null | IoError` sets the modified time of the
   file the handle holds to `ns` nanoseconds since the Unix epoch, signed,
   the unit `FileInfo.modifiedNs` gives, and leaves its access time as it
   is. It waits, as every method but `close` does. A restore that has
   opened a file and checked its bytes sets the time it recorded on that
   very file, with no path looked up again and no link followed.
   1. It is set on the descriptor, never through a path: on Linux
      `utimensat(fd, NULL, times, 0)`, the kernel's futimens, with the
      access time `UTIME_OMIT`; on Apple Silicon macOS `fsetattrlist`
      with `ATTR_CMN_MODTIME` alone. A rename of the file, an unlink, or
      another file or a symbolic link put at its old path changes nothing:
      the held file gets the time (`tests/file_handle.rs`,
      `set_modified_ns_sets_the_held_inode_after_a_rename_or_replace`).
   2. Any `int` is taken, with no cap, unlike `fs.setModifiedMs`'s
      0..8589934591999 ms: the seconds and nanoseconds are `ns` divided by
      10^9 rounded toward negative infinity, so -1 is second -1 and
      nanosecond 999999999, and the least `int` is second -9223372037 and
      nanosecond 145224192, with no overflow. A signed 64-bit count of
      nanoseconds runs from 1677-09-21 to 2262-04-11.
   3. The time is read back with fstat after it is set. Where the file
      system keeps another time, it is `the file system keeps another
      modified time` (`other`), never silently another time: Linux clamps
      a time to the file system's range (ext4 with 256-byte inodes and xfs
      with bigtime hold 1901 to 2446 and 2486, older ones 1901 to 2038;
      tmpfs every `int`), and a file system with a coarser step rounds it.
      The file then holds what the system kept. A write by another process
      between the set and the read back can give the error too, though the
      time was set. An error the system gives, as `EPERM` for a file this
      process does not own, is that errno's `IoError`.
   4. A closed handle is `the file handle is closed` (`closed`).
   5. File systems may clamp or truncate a time silently, with no error
      from the kernel, and no system call reports a mount's range or step,
      so exact nanoseconds are only known from a read back on the held
      descriptor. `setModifiedNs` does that read back itself: `null` means
      `f.info().modifiedNs == ns` on the same descriptor at that moment.
      A time set any other way (`fs.setModifiedMs`, another program)
      needs its own held `f.info().modifiedNs` read back. A caller that
      must know before it starts whether a destination keeps a set of
      times can set each on a disposable file it opened there with
      `exclusive: true` and remove it after; there is no probe method.
   6. What was seen, Dec 6, 2026, as a user that owns the file (not root),
      by `set_modified_ns_sets_the_held_file_s_time_exactly`, which prints
      each root's values:

      | `ns` | Linux 6.8 ext4 | Linux 6.8 tmpfs | macOS 27.2 arm64 APFS |
      |---|---|---|---|
      | 1700000000123456789 (sub-ms) | kept | kept | kept |
      | 1, 0 | kept | kept | kept |
      | -1, -1000000001 | kept | kept | kept |
      | -315619199999999999 (1960) | kept | kept | kept |
      | 8589934592000000001 (2242, past `setModifiedMs`) | kept | kept | kept |
      | 8836128000123456789 (2250) | kept | kept | kept |
      | 9223372036854775807 (the largest `int`) | kept | kept | kept |
      | -9223372036854775808 (the least `int`) | `the file system keeps another modified time` | kept | kept |

      "Kept" is an exact round trip through `f.info().modifiedNs` on the
      held descriptor; the test reads the last time set back through
      `fs.info()` too. Another file system, mount option or kernel may keep
      less; the read back says so.
2. Who may set it: a handle opened with `write: true`, or one opened with
   `setTimes: true` (`fs.open(path, setTimes: true)`, `d.open(name, write:
   false, setTimes: true)`). A plain read-only handle is `the file handle is
   read-only`, so a holder of `fs.read` alone never changes a file's
   metadata.
   1. `setTimes: true` opens the file read-only (`O_RDONLY`, with
      `O_NONBLOCK` and `O_CLOEXEC`, and `O_NOFOLLOW` as any open with
      `noFollow: true` and every `d.open`), so it opens a file of mode
      0o400 or 0o444 that this process owns, where `write: true` is
      `permission denied`: futimens with an explicit time asks for the
      file's ownership, not a descriptor that writes (utimensat(2),
      setattrlist(2)). `writeAt`, `truncate` and an exclusive `lock` or
      `flock` stay `the file handle is read-only`.
   2. It needs `fs.read` and `fs.write`, both checked at the open under
      every `fs.under` narrowing ("Opening", item 2), and `write: false`:
      a handle opened with `write: true` may set the time already, so
      `write: true, setTimes: true` is a compile error. Both are written
      out, `true` or `false`. On `d.open` it needs a `DirHandle` opened
      with `write: true` (`the directory handle is read-only` otherwise),
      and takes no `create:`, `exclusive:`, `mode:`, `owner:` or
      `group:`: it opens a file that is there.
   3. The name says what the handle may do beyond reading, as `search:`
      says it for `fs.openDir`; an access-time setter can come later
      under the same leave.
   4. `tests/file_handle.rs`,
      `set_times_opens_an_owned_read_only_file_to_set_its_time`: an owned
      0o400 file through `fs.open` and through a writable `DirHandle`.
3. Native only, on Linux and Apple Silicon macOS: node's `futimes` takes
   seconds as a double, which holds no exact nanosecond past a few months
   from 1970, and sets the access time too, so `f.setModifiedNs` and
   `fs.open(..., setTimes: true)` are compile errors on the node target
   ("Node", item 2), never a time other than the one asked for.
   Intel macOS refuses it at compile time as it refuses the other native
   `FileHandle` methods. `tests/file_handle.rs`,
   `set_modified_ns_sets_the_held_file_s_time_exactly`, runs the whole
   range in the test's own folder and, on Linux, on tmpfs too, to the
   nanosecond, through `f.info()` (the last value through `fs.info()`
   too): a value is kept
   exactly, or it is `the file system keeps another modified time`
   (item 1.6).

## Closing

1. `now f.close()` as a statement closes the handle and drops the
   close's result on purpose, as a log write's statement drops its error
   (L3.2), and as a handle dropped without a close does. It does not
   wait: a close while operations run releases the descriptor when the
   last of them ends ("The handle", item 11).
2. Waited, as `closed <= now f.close()`, `await now f.close()!` or
   `_ <= now f.close()`, the close is `null | IoError`:
   1. It marks the handle closed, so no operation starts after it, waits
      for those running to end, then makes the one `close(2)` and gives
      its error.
   2. EIO and EINTR are `UncertainError` ("Uncertain"): the descriptor is
      gone either way, on Linux and on macOS, and whether what was
      written landed is unknown. EINTR is never retried, since a retry
      could close another file that took the descriptor's number.
   3. ENOSPC and EDQUOT are `OtherIoError`, "I/O failed: no space left
      on device (ENOSPC)" and "I/O failed: disk quota exceeded
      (EDQUOT)": a deferred write failed. Writes before it may have
      landed, so this is no proof that nothing changed.
   4. While this process holds a POSIX lock on the file, through any
      handle, the real `close(2)` waits for the last unlock ("Native",
      item 5). A waited close then gives `OtherIoError`, "the close
      waits for this process's locks on the file", never `null` for a
      close that has not happened. Unlock first, as SQLite does.
   5. A second close, waited or not, gives `null`; the first waited
      close's result was its caller's, and nothing changes it.
3. A sync is what makes data last; a close's error is a late report of
   a write that failed. Code that must know its data landed calls
   `f.sync()` and checks it, then checks the waited close.
4. `tests/file_handle.rs`: `a_waited_close_gives_its_result`,
   `a_waited_close_waits_for_running_operations`,
   `a_waited_close_under_a_process_lock_says_so`, and, on Linux,
   `a_close_error_reaches_the_program`, which fails every `close(2)` of
   the program with EIO, EINTR, ENOSPC or EDQUOT through seccomp.

## Uncertain

`UncertainError` (kind `uncertain`) is an `IoError` member for a call
that may have changed something before it failed, so whether it did is
unknown. Test it with `e is UncertainError`; its message, as
"uncertain: input/output error (EIO)", is for people. Today a waited
close gives it for EIO and EINTR; a `DirHandle`'s exclusive `open` and
its `makeDir` for EINTR, which they never retry: a retry could meet the
name the first try made; and a `DirHandle`'s `chmod`, `rename`, `remove` and
`removeDir` for EIO and EINTR from fchmodat2(2), fchmod(2), fchmodat(2),
renameat2(2), renameatx_np(2) or unlinkat(2) itself ("Names in a held
directory", item 4). Any other member from a call that changes the file
system is a definite failure of that call's last step, but not a proof
that nothing changed: the same call's earlier steps can have taken
effect, as "the file was made, but its mode could not be set" says, and
so can the caller's earlier calls.

## Directory handles

1. `fs.openDir(path, write: false, search: false) -> DirHandle |
   IoError` opens a directory and holds it, with O_RDONLY, O_DIRECTORY,
   O_NOFOLLOW and O_CLOEXEC.
   1. It needs `fs.read`; `write: true` needs `fs.write` too. `write:`
      is written out, `true` or `false`, as `fs.open`'s is.
   2. The last name is never followed: a link there is `not a
      directory` (ENOTDIR, on Linux and on macOS 27), or `is a symbolic
      link` where a system gives ELOOP. Trailing slashes are dropped
      first, but for "/" itself, since `link/` would follow the link.
      Links in the parent are followed, as for `fs.open` with
      `noFollow: true`.
   3. Under an `fs.under` narrowing the path is checked once, here, and
      walked one directory at a time with O_NOFOLLOW, as `fs.open`'s is
      ("Native", item 7).
   4. Node has no openat, so `fs.openDir` is a compile error on the node
      target: "`fs.openDir` is native only: node has no openat call".
   5. `search: true` holds the directory for search only: O_PATH on
      Linux, O_SEARCH (O_EXEC with O_DIRECTORY) on macOS, as the
      narrowed walk opens each directory on its way. So a directory that
      may be searched and not read, such as mode 0o111, is held, where
      without it the open is `permission denied`. `search:` is written
      out, `true` or `false`, with its label (`d.openDir(name, true)` is a
      compile error), needs no capability of its own, and goes with
      `write:` either way; a link at the name is refused as without it
      (O_NOFOLLOW).
      1. Through a search handle the calls on a known name work as
         through any handle, each an `*at` call relative to the
         descriptor: `infoAt`, `readLink`, `open`, `openDir`,
         `openBeneath` and `openDirBeneath` (Linux: openat2 resolves the
         path from the O_PATH descriptor, test
         `a_search_handle_opens_beneath`), and, with
         `write: true` and write permission, `open` with `create:`,
         `makeDir`, `chmod`, `rename`, `remove` and `removeDir`; and `info` (fstat).
      2. It cannot read the directory's names unless the mode allows it:
         `list` opens the directory again for reading, which is
         `permission denied` where the mode gives no read, and lists it
         where it does.
      3. `sync` fsyncs the descriptor, which Linux refuses on an O_PATH
         one: `I/O failed: bad file descriptor (EBADF)`, always. macOS syncs an O_SEARCH one: `sync`
         gives `null` there (a Mac CI host, macOS 27.2, Nov 15; a
         review comment). The test holds the Linux line only.
      4. An open with `search: true` is no proof that the directory may
         be searched. Linux's O_PATH needs no permission on the directory
         itself, so it holds even a directory of mode 0o000, and the
         refusal comes at the first call on a name in it (`permission
         denied`). macOS's O_SEARCH checks search permission at the open,
         so there the open itself is `permission denied` (run on
         a Mac CI host, macOS 27.2, from programs cross-built from the test).
      5. `readLink` takes a name in the directory, never the handle's own
         descriptor with an empty name, which a `DirHandle` refuses as
         `not a single name`.
      6. Tests: `a_search_handle_holds_a_directory_it_cannot_read` (each
         call above but `openBeneath` and `openDirBeneath`, on a 0o111, a
         0o311, a readable and, on Linux, a 0o000 directory);
         `a_search_handle_opens_beneath` (those two, on a 0o111
         directory, Linux).
2. A `DirHandle`'s methods take one name, never a path, but for
   `openBeneath` and `openDirBeneath`, which take a path of such names
   ("Opening beneath a held directory"): an empty name,
   ".", "..", or one holding "/" or a NUL byte is `not a single name`
   (`InvalidError`). So nothing is resolved again from the root, and
   nothing leaves the directory held. Each method but `close` waits,
   and lists no capability: the handle carries its open's authority, as
   a `FileHandle` does.
   1. `d.open(name, write: w, create: c, exclusive: e, mode: m, owner: u,
      group: g) -> FileHandle | IoError` is openat in the held directory,
      always with O_NOFOLLOW, O_NONBLOCK and O_CLOEXEC, and O_RDWR,
      O_CREAT and O_EXCL as asked. The labels come in that order, and
      only trailing ones may be left out: `owner:` takes `mode:` before
      it, and `group:` both. `write:`, `create:` and `exclusive:`
      are written out; `create` needs `write`, and `exclusive` needs
      `create`. `write: true` through a handle opened without it is
      `the directory handle is read-only`.
      `d.open(name, write: false, setTimes: true)`, `setTimes:` in
      `create:`'s place and nothing after it, opens a file that is there
      read-only, with leave to set its modified time, and needs a handle
      opened with `write: true` too ("Times", item 2). `setTimes:`
      anywhere else, with `write:` left out or after `create:`, is
      `unexpected argument label `setTimes`` with a help that says to
      write `d.open("f", write: false, setTimes: true)`.
      1. A link at the name is `is a symbolic link`, never followed; with
         `exclusive: true`, anything at the name, a dangling link too, is
         `already exists` (EEXIST), and nothing is opened or written.
      2. Only a regular file opens, as for `fs.open` (item 4 of
         "Opening"): a directory is `is a directory`, and a FIFO, a
         socket or a device `not a regular file`, without waiting.
      3. `mode:`, `owner:` and `group:` need `exclusive: true`, a compile
         error otherwise: only O_CREAT|O_EXCL proves this call made the
         file, so only then may the call set its owner and group
         (fchown) and then its exact mode (fchmod, where the umask took
         bits, after any fchown, or for the set-user-ID, set-group-ID and
         sticky bits, which the file is never made with), each on the
         held descriptor. A file this call did not
         make keeps its mode and owner. Without `mode:` or `createMode:`,
         creation requests 0o644, subject to the umask or an inherited
         default ACL, as `fs.open`'s does. A failed fchown or fchmod
         leaves the file and says so: "the file was made, but its owner
         or group could not be set", or "... its mode could not be set".
         `owner:` and `group:` are `int in 0..4294967294`: 4294967295,
         `(uid_t)-1`, is fchown's "leave it as it is", never an id. A
         `FileInfo`'s `uid` and `gid` are `0..4294967295`, so check one
         first (`u = i.uid`, then `if u <= 4294967294:`) to pass it on.
      4. `createMode: m`, written in `mode:`'s place, is the mode
         a create asks openat for, `int in 0..0o777`, with `exclusive:`
         true or false, and nothing changes the mode afterwards: the
         kernel narrows it by the umask, or by a default ACL the
         directory gives new files, exactly as for `fs.appendText` and
         `fs.writeText`, which ask for 0o666. So
         `d.open(name, write: true, create: true, exclusive: false,
         createMode: 0o666)` makes the file `fs.appendText` would make in
         that directory. It needs `create: true` and takes no `owner:` or
         `group:`, each a compile error; a file that already exists keeps
         its mode. Without `mode:` or `createMode:` a create still asks for
         0o644. Tests: `create_mode_is_narrowed_by_the_umask_as_ordinary_creation_is`
         (umasks 022, 002 and 077) and
         `create_mode_takes_an_inherited_default_acl_as_ordinary_creation_does`
         (Linux, where setfacl and the file system allow it).
      5. A create that meets a name being removed, or another create of
         the same new name, reads the same on both systems ("Creates that
         race", below): a create without `exclusive:` is tried again by
         the macOS layer, and one with it here, each up to 8 times. A name
         still missing after the last try, as in a held directory that
         was removed, is `not found`.
   2. `d.openDir(name, search: false) -> DirHandle | IoError`:
      O_DIRECTORY and O_NOFOLLOW in the held directory, and with `search:
      true` (written out) a search-only handle, as `fs.openDir`'s (item
      1.5). The new handle writes where `d` does.
   3. `d.makeDir(name, mode: m) -> DirHandle | IoError`: mkdirat with
      `m`, which the umask narrows as mkdir(2)'s; nothing changes the
      mode afterwards. EEXIST, a link at the name too, is `already
      exists`. The handle holds what the name holds at the openat after
      the mkdirat: the directory made, unless a writer of the parent
      changed the name between the two calls. That is the caller's to
      rule out, by the parent's owner and mode; a `DirHandle` makes no
      claim of its own. A name that no longer holds a directory then is
      "the directory was made, but its name no longer holds a
      directory", and nothing is removed. An openat that fails with
      EACCES or EPERM, as for a mode without the owner's read bit
      (`mode: 0o300`), is "the directory was made, but could not be
      opened", a `PermissionError`; with any other errno, as EMFILE or
      ENOMEM, it is "the directory was made, but opening it failed", an
      `OtherIoError`. Either way the directory stays
      (`a_made_directory_that_cannot_be_opened_says_so`,
      `a_made_directory_with_no_descriptor_left_says_so`). It needs a
      handle that writes.
   4. `d.info() -> FileInfo | IoError`: fstat of the held directory.
   5. `d.infoAt(name) -> FileInfo | IoError`: fstatat with
      AT_SYMLINK_NOFOLLOW, what the name holds now (a link's own info).
      With `d.info()` of a handle opened at that name, equal `device` and
      `inode` say the name still holds the directory held.
   6. `d.readLink(name) -> str | IoError`: readlinkat(2) in the held
      directory, the link's text exactly as stored, never resolved and
      never followed, as `fs.readLink` gives it for a path. Nothing is
      looked up from the root, so a directory renamed or swapped on the
      path after the open is never reached.
      1. A name that holds no link (EINVAL) is `not a link`
         (`InvalidError`), as for `fs.readLink`; a missing name is `not
         found`; EACCES and EPERM are `permission denied`, as in a held
         directory that may be read and not searched (mode 0o444); any
         other errno is named, as `I/O failed: input/output error (EIO)`.
      2. A text that is not UTF-8 is `the link's text is not UTF-8`
         (`InvalidDataError`), never given with U+FFFD, which could read as
         another path. A text that fills readlinkat's 4096-byte buffer is
         `I/O failed`, though no link on Linux (4095 bytes at most) or
         macOS (1023) is that long; strace makes readlinkat give 4096 for
         the test (`a_full_buffer_is_never_given_as_a_text`, Linux).
      3. It reads, so it runs on the task's worker, as `d.infoAt` does,
         and needs no `write: true`. It is never tried again: EINTR, which
         a readlinkat of a local file system does not give, is `I/O
         failed`, as is EIO (`a_failed_readlinkat_says_why`, Linux).
   7. `d.sync() -> null | IoError`: `fs.syncDir`'s sync of the held
      directory, fsync on Linux, F_FULLFSYNC on macOS ("Durability").
   8. `now d.close()` closes as a `FileHandle`'s does ("Closing"). After
      it, each method is `the directory handle is closed`.
   9. Node has no `DirHandle`, so each of its methods, in a function that
      takes one, is a compile error on the node target: "`d.readLink` is
      native only: node has no openat call, so it has no `DirHandle`",
      with a help line.
3. `tests/file_handle.rs`: `a_directory_handle_works_relative_to_itself`,
   `a_directory_handle_holds_its_directory` (the path renamed and a link
   put in its place, the handle still opens the names it held),
   `open_dir_checks_the_path_under_each_narrowing`,
   `the_checker_holds_the_directory_handle_rules`,
   `a_create_never_changes_a_raced_file` (a same-uid racer keeps putting
   its own file at the name; no create changes its mode) and
   `make_dir_holds_what_the_name_holds` (a racer keeps replacing the
   name with its own directory or a link). `tests/dir_read_link.rs`:
   `read_link_gives_the_text_of_one_name`,
   `a_link_is_read_in_the_held_directory_after_a_rename` (the held
   directory moved away and another put at its path: the handle reads the
   link it held, `fs.readLink` the new one),
   `a_text_that_is_not_utf8_fails_and_the_longest_reads_whole` (Linux),
   `a_search_handle_holds_a_directory_it_cannot_read` and
   `the_checker_holds_read_link_and_node_refuses_it`.

## Opening beneath a held directory

`d.openBeneath(path)` and `d.openDirBeneath(path)` open a file or a
directory several names below a held directory in one call. On Linux the
kernel resolves the whole path and never opens anything outside the held
directory; on macOS, which has no such call, they refuse (item 5). One application's
folder import reads the files beneath the folder its
operator picked this way: a walk of one `d.openDir` per name could not
rule out a concurrent rename that moves a directory it holds out of the
tree between two steps (a reviewer's comment).

1. `d.openBeneath(path) -> FileHandle | IoError` opens a regular file
   for reading, as `d.open(name)` does: O_RDONLY, O_NONBLOCK and
   O_CLOEXEC, with no link followed (item 3); a directory is `is a
   directory`, and a FIFO, a socket or a device `not a regular file`
   (`InvalidError`), a Unix socket's ENXIO too, as for `d.open`.
   `d.openDirBeneath(path) -> DirHandle | IoError` opens a directory, as
   `d.openDir(name)` does, and the new handle writes where `d` does. Each
   waits and lists no capability: the handle carries its open's
   authority. Two methods, as `open` and `openDir` are two, since each
   gives its own handle; a `write:` label for `openBeneath` can come later
   without changing a caller.
2. `path` is one or more single names (as "Directory handles", item 2,
   has them: not empty, not "." or "..", no NUL byte) joined by single
   "/": `a/b/f`. Anything else is `not a path of names beneath the
   directory` (`InvalidError`), before any system call: an absolute path,
   a ".." anywhere, "./a", "a//b", a trailing "/", an empty path. So no
   name can lead up, and each step goes down one directory. The path is
   at most 4,095 bytes, as every path the files unit opens.
3. What is refused while the path is resolved (Linux):
   1. A symbolic link at any name on the path, the last too, is `a name
      on the path is a symbolic link` (`IsLinkError`), never followed,
      even to a place beneath `d`.
   2. A mount point on the path, bind mounts included, and a directory on
      it that a concurrent rename moved out of the tree before the walk
      ended, are `the path leaves the directory or crosses a mount point`
      (`SandboxError`). The two share one errno (EXDEV), so they share one
      message.
   3. Otherwise each failure is `d.open`'s or `d.openDir`'s: a missing
      name is `not found`; a socket, which Linux refuses to open with
      ENXIO, is `not a regular file` (`InvalidError`) for `openBeneath`,
      as for `d.open`; a file where the path goes on is `not found` for
      `openBeneath` and `not a directory` for `openDirBeneath`, as for
      `fs.open` and `fs.openDir`; a closed handle is `the directory
      handle is closed`.
4. Linux: one openat2(2) from the held descriptor, with
   `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_XDEV`, and no
   O_NOFOLLOW: RESOLVE_NO_SYMLINKS refuses a link at the last name with
   ELOOP, where O_NOFOLLOW with O_DIRECTORY would give ENOTDIR.
   1. The kernel's walk checks, at its end, that what it found still
      lies beneath the held directory (fs/namei.c, `complete_walk`), and
      gives EXDEV where it doesn't. So a file whose directory a rename
      moved out of the tree during the walk is never opened. What the
      check proves is that the file lay beneath the held directory when
      the walk ended: a rename after that can move it out, as after any
      open.
   2. RESOLVE_NO_XDEV refuses every mount crossing, bind mounts included
      (openat2(2)).
   3. EINTR is tried again. EAGAIN can arise from a conflicting file
      lease under O_NONBLOCK even for a fixed path of names (and from a
      rename or a mount racing a scoped walk's ".." step). It is retried
      up to 16 times, then reported as OtherIoError, `openat2 exhausted
      its EAGAIN retries`; EINTR retries are separate.
   4. When the fstat after a successful openat2 fails, the call fails with
      fstat's errno as every open here maps it (runtime/files.lsc,
      `errorCode`): EACCES and EPERM are `permission denied`
      (`PermissionError`), ENOENT and ENOTDIR `not found`, EISDIR `is a
      directory`, and any other, EIO and ENOMEM included, is named, as `I/O
      failed: input/output error (EIO)` (`OtherIoError`). The descriptor, whose device and inode are
      unknown, is closed through the lock table ("Native", item 5): at
      once while this process holds no POSIX lock on any file, else held
      back until it holds none, since a close would drop a lock it holds
      on that file through another handle. So repeated failures leak no
      descriptor, and a held one closes when the last lock goes
      (`a_failed_fstat_keeps_the_lock`, `failed_fstats_leak_no_descriptor`),
      with one exception: where the table must hold it back and no memory
      is left to record it, the descriptor stays open until the program
      exits, a descriptor lost rather than a lock, as `lsc.io.close` does
      in the same case.
      `fs.open` and `d.open` still close it plainly on that path.
   5. openat2 came in Linux 5.6. On an older kernel (ENOSYS) the call is
      `openBeneath needs openat2: Linux 5.6 or later, not macOS`
      (`UnsupportedError`): never a weaker walk in its place. A seccomp
      profile that refuses openat2 with ENOSYS reads the same. One that
      refuses it with EPERM, as container profiles written before Linux
      5.6 do, would read as `permission denied` for the path; so on EPERM
      the call tries one more openat2, with a `size` of 0, which the
      kernel refuses with EINVAL at the call's entry, before it reads
      `struct open_how`, walks a path or calls a security module (fs/open.c,
      `SYSCALL_DEFINE4(openat2)`). A seccomp filter runs before that check.
      Where the second call gives EPERM too, the call is `openat2 is
      refused by this process's seccomp filter` (`UnsupportedError`).
      Otherwise the first EPERM stays `permission denied`; that
      does not say where it came from. A filter that refuses openat2 only
      for some argument values, such as a `size` of 24, can tell the two
      calls apart, and its EPERM reads `permission denied`.
5. macOS: each call is that `UnsupportedError`, after the handle and
   path checks (a closed handle and a bad path still say so first).
   xnu's `O_RESOLVE_BENEATH` checks only "..", absolute paths and
   absolute links, with no check at the walk's end (bsd/vfs/vfs_lookup.c),
   so it would not catch the rename above; a walk of one openat per name,
   checked afterwards by climbing ".." or by F_GETPATH, is not atomic
   with the open, and a deep path and two renames beat it (a review
   comment). A call that held on macOS would need
   a kernel feature xnu does not have.
6. Capabilities: none beyond the handle. A handle opened under an
   `fs.under` narrowing was checked against it at its open, and on Linux
   `openBeneath` reaches only beneath that handle's directory, never
   through a link or a mount point, so it cannot widen the narrowing. A
   hard link to an outside file placed beneath the directory is reached,
   as `fs.open` under a narrowing reaches one.
7. Native only, as the `DirHandle` is: on the node target, each
   `DirHandle` method is a compile error, "`d.openBeneath` is native
   only: node has no openat call, so it has no `DirHandle`".
8. `tests/open_beneath.rs`, on Linux:
   `a_path_opens_only_beneath_the_held_directory` (each refusal in items
   2 and 3, `not a regular file` for a FIFO and a Unix socket, a mount
   point beneath "/", the new handle's write authority); `a_narrowed_handle_stays_narrowed`;
   `a_renamed_child_never_leads_out`, with no race: a `--test-clock-hook` build that lets `..` reach
   openat2 (`LSC_TEST_BENEATH_DOTDOT`) is refused as `SandboxError` for
   every climb out of the held directory, and, with RESOLVE_BENEATH alone
   cleared, reads the outside file, so the refusal is that bit's; then,
   while the program holds `x`, the test moves `x` out and swaps a
   directory of its own in as its `d/sub`: a one-name walk from the held
   `x` reads the outside file, and `openBeneath` of the same path finds
   nothing. `openat2_failures_are_loud`
   (a seccomp filter fails openat2 with ENOSYS, EAGAIN on every try,
   EXDEV, or EPERM);
   `an_eperm_the_probe_does_not_repeat_stays_permission_denied` (a
   filter fails only the open's openat2, of `size` 24, with EPERM: the
   probe runs, strace sees its EINVAL, and the error is `permission
   denied`); `eagain_is_tried_seventeen_times` (strace injects EAGAIN and
   counts the calls); `a_failed_fstat_keeps_the_lock` (a seccomp filter
   fails fstat of the new descriptor, another process still finds the
   holder's lock, and the descriptor closes at the unlock);
   `a_failed_fstat_keeps_the_lock_when_another_file_unlocks` (the same
   with a second locked file unlocked first: the lock on the first holds);
   `a_leased_file_is_eagain_on_a_stable_path` (a write lease makes every
   try EAGAIN on a path that never changes);
   `failed_fstats_leak_no_descriptor` (20 failures with no lock held: the
   same descriptor number each time, and no more open descriptors);
   `the_new_descriptors_are_close_on_exec` (both new descriptors carry
   O_CLOEXEC in /proc/<pid>/fdinfo); `a_search_handle_opens_beneath`
   (both work through a `search: true` handle on a 0o111 directory);
   `a_bind_mount_beneath_is_a_crossing` (a same-file-system bind mount
   beneath the held directory, crossed in the middle of the path and at
   its last name); `the_checker_and_node_hold_the_rules`.
   A program the tests run with a time limit (`run_for`) runs in a
   process group of its own, which a timeout kills whole, strace's tracee
   included; the limit holds until the program and both readers of its
   output finish, so a descendant still holding a pipe after the program
   exits is killed too (`an_exited_leader_whose_descendant_holds_a_pipe_is_bounded`).
   The close-on-exec test's program sleeps for 60 seconds after reporting
   readiness; the test kills and reaps it through its own handle, and
   waits at most 60 seconds for that readiness
   (`a_missing_readiness_line_is_bounded`). On macOS,
   `macos_refuses_both`. `both_cross_build_for_macos_and_arm64_linux`
   cross-builds on every run, since CI runs Linux only.
   `a_bind_mount_beneath_is_a_crossing` bind-mounts a directory from
   outside the tree beneath the held one, in a user and mount namespace
   of its own. It checks that both calls refuse a path through the mount
   as `SandboxError`, and that `fs.open` of the same path reads the
   outside file. A probe starts `/bin/true` under the same setup first;
   where that fails, as where the host refuses unprivileged user
   namespaces (every PR host does: Infra ruling 0f433801, Nov 18,
   2026), the test prints on standard error `skipped: needs user
   namespaces; PR hosts refuse them` with the reported setup step and
   error, or reports the
   start error without identifying a setup step, and passes, unless
   `LSC_REQUIRE_USERNS=1`. `a_lost_step_report_keeps_the_setup_error`
   checks that when the child cannot write its report, the probe gives
   the start's own error and names no step. A failure to start the test's own program
   afterwards fails the test. The other crossing test's mount point is
   procfs at "/proc".

## Names in a held directory

A `DirHandle` renames, removes and lists the names in the directory it
holds, each a single name ("Directory handles", item 2), through the held
descriptor, so a directory renamed or swapped on the path after the open
is never reached.

1. `d.rename(from, to[, toDir: dst][, noReplace: b]) -> null | IoError`
   renames `from` in `d` to `to` in `d` (or in `dst`, when `toDir: dst` is
   given): renameat2(2) on Linux and renameatx_np(2) on Apple Silicon macOS.
   Both the source handle `d` and any destination handle `dst` must be open
   and opened with `write: true` (passing the same handle as `toDir: d` is
   allowed); both `from` and `to` must be single names, validated before the
   rename syscall. Neither handle ever re-resolves its original path, so a
   rename or replacement of either directory after open never redirects the
   rename.
   1. Without `noReplace:`, or with `noReplace: false`, it passes no
      flags and replaces an existing `to` in one step, as rename(2)
      does: a reader that opens `to` meanwhile finds the old file or the
      new one, never no file.
   2. With `noReplace: true`, it passes `RENAME_NOREPLACE` on Linux or
      `RENAME_EXCL` on macOS. An existing destination, including a
      directory, symbolic link, dangling link, or alias of the source,
      gives `ExistsError` (`already exists`), leaving both names intact.
      On macOS a no-follow source check in `d` precedes a no-follow
      destination check in the target directory (`d` or `dst`), so a missing
      source gives `NotFoundError` even if `to` exists. An absent destination
      is published with one exclusive rename, including on case-insensitive
      APFS. A replacement directory at either opened directory's old path
      cannot redirect publication.
   3. The exclusive syscall atomically refuses a concurrent distinct-file
      destination. Darwin makes an exception for same-vnode aliases in
      the same directory on an insensitive volume: a concurrent writer
      that links the source at `to`, or substitutes the source between
      the checks and rename, can reach that exception. The prechecks do
      not provide an unconditional no-replace guarantee against such a
      writer; callers needing that guarantee must cooperatively own both
      names for the entire awaited call. Linux needs no alias prechecks.
      If the kernel or file system refuses atomic no-replace rename
      with `ENOTSUP`, `EOPNOTSUPP`, `ENOSYS` or `EINVAL`, the call gives
      `UnsupportedError` (`not supported by the file system`). There is
      no replacing or link/unlink fallback. The non-mutating prechecks retry
      EINTR; other failures are definite, not `UncertainError`. Only an
      EIO or EINTR from the
      mutating rename itself is uncertain. This differs from path-based
      `fs.rename`'s link fallback (docs/m11-files.md, item 6.1.1).
   4. Renaming across file systems gives `CrossDeviceError` (`on another
      file system`, `EXDEV`). There is no exchange or copy-and-remove
      fallback. `toDir:` must precede `noReplace:` when both are given, and
      `null` is refused at compile time. This method is native only, on Linux
      and Apple Silicon macOS; `--target node` refuses it at compile time.
2. `d.remove(name) -> null | IoError` removes a file, or a link itself,
   never what the link names: fstatat(2) with `AT_SYMLINK_NOFOLLOW`, then
   unlinkat(2) with no flags. A directory is `is a directory`
   (`IsDirError`): the fstatat finds it first, and unlinkat with no flags
   never removes one anyway (Linux gives `EISDIR`, macOS `EPERM`, and a
   macOS `EPERM` where a directory now stands is `is a directory` too). It
   needs a handle opened with `write: true`.
   1. The fstatat and the unlinkat are two calls, not one atomic
      identity-conditional remove: a concurrent writer can put a
      directory, or another file, at the name between them. Callers that
      share the directory exclude each other with their own cooperative
      lock, such as a `flock` on a lock file ("Whole-file locks").
   2. `d.removeDir(name[, device: dev, inode: ino]) -> null | IoError`
      removes one empty directory relative to the held descriptor, never
      re-resolving parent or ancestor paths, never following symbolic links
      and never recursing: fstatat(2) with `AT_SYMLINK_NOFOLLOW`, then
      unlinkat(2) with `AT_REMOVEDIR` (`0x200` on Linux, `0x80` on macOS).
      It needs a handle opened with `write: true`, and `name` must be a
      single name; after either success or failure the parent handle stays
      usable, so the caller can `d.sync()` on the same held handle.
      1. A symbolic link at `name` is `is a symbolic link` (`IsLinkError`),
         never followed and never removed; any other non-directory (regular
         file, FIFO, socket, device) is `not a directory` (`NotDirError`).
         A non-empty directory is `not empty` (`NotEmptyError`, mapping
         both `ENOTEMPTY` and POSIX's `EEXIST`), leaving every child
         intact.
      2. Optional `device:` and `inode:` (both `int`, as `d.infoAt(name)`
         gives them) must be given together (`null` or either alone is a
         compile error). When given, the precheck verifies `st_dev == dev`
         and `st_ino == ino` before unlinking; a mismatch fails with `not
         the expected directory: its device or inode differs`
         (`OtherIoError`) without modifying anything.
      3. POSIX has no atomic expected-inode `unlinkat(AT_REMOVEDIR)`:
         holding the parent `DirHandle` closes ancestor/path substitution,
         and `device:`/`inode:` detects pre-unlink replacement at the leaf,
         but a concurrent non-cooperating writer can still replace the
         final leaf between `fstatat` and `unlinkat`. Callers that require
         exclusion against final-leaf replacement must hold exclusive
         ownership of the target or coordinate with a cooperative lock
         ("Whole-file locks").
      4. The `fstatat` precheck runs before anything changes, so its
         failures are definite and it retries `EINTR`; `unlinkat` itself
         runs once, never retried, and maps `EIO` and `EINTR` to
         `UncertainError` (item 4).
   3. `d.chmod(name, mode: m) -> null | IoError` changes the mode of one
      single-component name relative to the held descriptor, never
      re-resolving parent or ancestor paths and never following a symbolic
      link at `name`. It needs a handle opened with `write: true`, and
      `mode:` is required (`0..0o7777`, including set-user-ID, set-group-ID
      and sticky bits, matching `fs.chmod`: a literal outside `0..0o7777` is
      a compile error, and an out-of-range value at run time is
      `InvalidError`, `mode must be in 0..0o7777`).
      1. A precheck `fstatat(dirfd, name, ..., AT_SYMLINK_NOFOLLOW)` runs
         first, retrying `EINTR`, with definite errors: a symbolic link at
         `name` is `is a symbolic link` (`IsLinkError`) and its target is
         never modified.
      2. On Linux 6.6+, the mutating call is `fchmodat2(dirfd, name, mode,
         AT_SYMLINK_NOFOLLOW)` (which handles mode-000 files and directories
         directly without opening them). `EOPNOTSUPP` re-stats with
         `AT_SYMLINK_NOFOLLOW` to report `IsLinkError` for a raced symlink or
         `UnsupportedError` (`not supported by the file system`) otherwise,
         never following a link. On Linux before 6.6 (`ENOSYS`), it falls
         back to `openat(dirfd, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK |
         O_CLOEXEC)` + `fchmod` for a regular file or directory (closing
         through the lock table), and for any other kind (FIFOs, sockets,
         devices), or when that open fails (such as mode-000 files or
         directories, or leased files), `openat(dirfd, name, O_PATH | O_NOFOLLOW | O_CLOEXEC)`
         + `fstat` (rejecting symlinks) + `fchmodat(AT_FDCWD,
         "/proc/self/fd/<fd>", mode)` (failing with `can't change the mode
         without fchmodat2 or /proc` when `/proc` is unreachable). On Apple
         Silicon macOS, the mutating call is `fchmodat(dirfd, name, mode,
         AT_SYMLINK_NOFOLLOW)` directly (handling mode-000 entries and never
         following a raced link).
      3. On Linux, setting any execute bit (`0o111`) on a regular file drains
         in-flight spawns (`lsc.program_drain`), matching `fs.chmod`.
      4. The mutating chmod syscall runs once, never retried, and maps `EIO`
         and `EINTR` to `UncertainError` (item 4). Native only; `--target
         node` refuses it at compile time.
3. `d.list() -> List<str> | IoError` gives the names in the directory,
   never `.` or `..`, with no recursion, sorted by their bytes. It opens a
   new open file description of the held directory
   (`openat(dirfd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC)`, never a
   `dup`, which would share the held descriptor's offset), reads it with
   getdents64(2) on Linux and getdirentries64(2) on macOS, and closes it.
   So a second `list` gives the same names, and the held descriptor never
   moves. A name that is not valid UTF-8 fails the call with an
   `InvalidDataError`, `a name is not UTF-8`, as it fails `fs.list`:
   `d.list()` reads with `fs.list`'s own code (runtime/io.lsc,
   `namesInto`). It needs no `write: true`.
   1. `d.listRaw() -> List<Bytes> | IoError` lists the same way,
      through the held descriptor, never the path, and gives each name's
      bytes as stored, sorted by those bytes, as `fs.listRaw` gives them
      for a path. A name that is not UTF-8 is listed, never a failure of
      the call, so a caller can skip such a name and open the others
      through the handle (`Bytes.text()` of each, then `d.open`).
      Renaming the held directory does not change which directory is
      read; a replacement at its original path is not read (test
      `list_raw_gives_every_name_of_the_held_directory_as_bytes`).
4. The uncertain contract ("Uncertain"). When fchmodat2(2), fchmod(2),
   fchmodat(2), renameat2(2), renameatx_np(2) or unlinkat(2) itself fails
   with `EIO` or `EINTR`, the kernel may have changed the mode, renamed or
   removed the name before it failed, so the call gives an
   `UncertainError`: `uncertain: input/output error (EIO)` or
   `uncertain: interrupted system call (EINTR)`. The call is never
   retried, `EINTR` included. Test the member, `e is UncertainError`,
   never the message. The set {`EIO`, `EINTR`} is closed and tested;
   every other errno is a definite failure of this call, with its usual
   member:

   | errno | message | member |
   | --- | --- | --- |
   | `ENOTSUP`, `EOPNOTSUPP`, `ENOSYS`, `EINVAL`, for `rename` with `noReplace: true` (and `ENOTSUP`, `EOPNOTSUPP` on a non-link for `chmod`) | `not supported by the file system` | `UnsupportedError` |
   | `ENOENT` | `not found` | `NotFoundError` |
   | `ENOTDIR` | `not a directory` | `NotDirError` |
   | `EISDIR` | `is a directory` | `IsDirError` |
   | `EPERM`, `EACCES` | `permission denied` | `PermissionError` |
   | `EEXIST` | `already exists` (`not empty` for `removeDir`) | `ExistsError` (`NotEmptyError` for `removeDir`) |
   | `ENOTEMPTY` | `not empty` | `NotEmptyError` |
   | `EXDEV` | `on another file system` | `CrossDeviceError` |
   | `ENOSPC` | `I/O failed: no space left on device (ENOSPC)` | `OtherIoError` |
   | `EDQUOT` | `I/O failed: disk quota exceeded (EDQUOT)` | `OtherIoError` |
   | `EROFS` | `I/O failed: read-only file system (EROFS)` | `OtherIoError` |
   | any other | `I/O failed: <words> (<NAME>)`, or `I/O failed: errno <n>` | `OtherIoError`, or the kind of its row in `ioMessageKinds` |

   1. A definite error says this call did not change the mode, rename or
      remove. It does not prove that nothing changed earlier in the caller's
      own operation, such as a write or a rename made before it.
   2. `chmod`'s, `remove`'s and `removeDir`'s fstatat runs before anything
      changes, so its failures are definite, and it is retried on `EINTR`.
      The table above is fchmodat2's, fchmod's, fchmodat's, renameat2's,
      renameatx_np's and unlinkat's; the fstatat's own failures are `not
      found` (`NotFoundError`) for both `ENOENT` and `ENOTDIR`, `is a
      directory` for `EISDIR`, `permission denied` for `EPERM` and
      `EACCES`, and any other named, as `I/O failed: input/output error
      (EIO)` (runtime/files.lsc, `errorCode`). On macOS, an unlinkat that gives `EPERM` is followed by
      one more fstatat, which finds a directory there `is a directory`;
      it changes nothing, so it too is retried on `EINTR`.
5. Native only, as the `DirHandle` is.
6. `tests/file_handle.rs`: `a_dir_handle_renames_removes_and_lists`;
   `a_dir_handle_chmods_entries_without_following_links`;
   `a_dir_handle_chmod_tracks_a_moved_parent`;
   `dir_chmod_is_uncertain_only_on_eio_and_eintr` (Linux: seccomp on
   `fchmodat2` for EIO, EINTR, EPERM, EACCES, EROFS, EOPNOTSUPP, ENOMEM, and
   the ENOSYS fallback for regular files and mode-000 entries; a symlink
   there is refused by the fstatat precheck before any fallback);
   `dir_chmod_no_proc_and_raced_symlink_paths` (Linux: `LSC_TEST_NO_FCHMODAT2`
   + `LSC_TEST_NO_PROC` returning code 48 on mode-000 entries and FIFOs for
   both `d.chmod` and `fs.chmod`, proving non-regular/non-directory entries go
   straight to `O_PATH` without opening `O_RDONLY`, and `LSC_TEST_SLOW_CHMOD`
   raced symlink swaps hitting `fchmodat2`'s `EOPNOTSUPP` -> `refusedMode` ->
   `IsLinkError`, `O_PATH` `fstat` link refusal -> `IsLinkError`, and
   held-inode `/proc/self/fd` chmod without touching the link target);
   `the_checker_and_node_hold_dir_chmod_rules`;
   `a_dir_handle_renames_across_held_directories`;
   `a_dir_handle_cross_dir_rename_tracks_moved_parents`;
   `cross_dir_rename_is_uncertain_only_on_eio_and_eintr` (Linux: seccomp on
   `renameat2` for EIO, EINTR, EXDEV, EACCES, EPERM, EROFS, ENOSPC, and
   `noReplace: true` ENOTSUP/ENOSYS/EINVAL);
   `the_checker_and_node_hold_cross_dir_rename_rules`;
   `a_dir_handle_removes_empty_directories`;
   `a_dir_handle_remove_dir_tracks_a_moved_parent`;
   `a_dir_handle_remove_dir_checks_expected_identity`;
   `a_dir_handle_remove_dir_respects_search_handle_mode`;
   `a_rename_over_a_name_never_leaves_it_missing` (a reader opens the
   name again and again while the program renames a new file over it 500
   times, and always finds a whole file);
   `rename_and_remove_are_uncertain_only_on_eio_and_eintr` (Linux: a
   seccomp filter fails renameat2 or unlinkat with EIO, EINTR, ENOSPC,
   EACCES, EXDEV, EPERM or EROFS; EINTR every time, so a retry would
   never end); `remove_dir_is_uncertain_only_on_eio_and_eintr` (Linux:
   a seccomp filter fails unlinkat with EIO, EINTR, ENOTEMPTY, EEXIST,
   ENOTDIR, EACCES, EPERM, EROFS or EBUSY, and the directory stays); `the_checker_and_node_hold_dir_remove_dir_rules`; and
   `list_names_follow_fs_list` (Linux, where a name that is not UTF-8
   fails both listings).

## Creates that race

Tasks, or processes, that create one new file at the same moment each
succeed, on Linux and macOS alike: `fs.writeText` and `fs.writeBytes`
each write it, `fs.appendText` and `fs.appendBytes` each append,
`fs.open(path, create: true)` and `d.open(name, create: true)` each open
it, and `fs.lock` each take the lock or wait for it (docs/file-lock.md).
None gives `not found` because another made the name a moment before.

1. The cause was macOS's: its openat with O_CREAT and no O_EXCL gives
   ENOENT to one of two creates of one new name that race, and to a create
   whose name is unlinked under it, where Linux's kernel looks the name up
   again itself. On the Mac mini (macOS 27, APFS), two threads' creates of
   one new name left one with ENOENT in 967 to 992 of 1,000 rounds, with
   `fs.writeText`'s, `fs.appendText`'s and `fs.open`'s flags alike.
2. So runtime/darwin.lsc's `lsc_sys_openat` tries such a create again, up
   to 8 times; a second try always opened it. ENOENT means nothing was
   made or truncated, so trying again is safe, and a name whose directory
   is gone is `not found` after the last try, as before. Linux's layer
   needs no retry.
3. An exclusive create (`createNew: true`, `mode:`'s first try,
   `exclusive: true`, `fs.touch`, `fs.copyFile`) is left as it is: macOS
   gives a racing one `already exists` (EEXIST), never ENOENT (no ENOENT in
   5,000 racing losers, nor in 20,000 tries against a racer that removes
   and makes the name again). So of tasks that race `createNew: true`, one
   makes the file and each other one gets `already exists`.
   `d.open`'s exclusive create still tries an ENOENT again itself
   (item 4 of `d.open`, above).
4. Before Nov 13 2026, two tasks' `fs.writeText`, `fs.appendText` or
   `fs.open(create: true)` of one new file on a Mac could give one of them
   `not found` (`fs.open`'s was seen under `fs.under`, whose walk to the
   folder lets the tasks meet at the create; without one its open ended
   before the next task began); an earlier fix had covered `fs.lock` alone.
   tests/fs_create_race.rs starts 4 tasks on a new file in each of 20
   rounds for each call, and
   tests/file_lock.rs, `tasks_racing_for_a_new_lock_file_exclude_each_other`,
   for `fs.lock`. CI runs them on Linux only, where they passed before
   the fix too.

## Whole-file locks

`flock` takes a whole-file lock the way a shell's `flock(1)` does, so a
LightScript program and a bash script that runs `flock -w 60 lockfile`
exclude each other on the same lock file.

1. `f.flock(shared: b) -> bool | IoError` is flock(2), `LOCK_SH` with
   `shared: true` and `LOCK_EX` with `shared: false`, always with
   `LOCK_NB`. It never waits: it gives false when another holder has a
   lock that conflicts (`EWOULDBLOCK`), and the caller retries under its
   own deadline.
2. `f.unflock() -> null | IoError` is `LOCK_UN`. On a handle that holds no
   flock it does nothing.
3. An exclusive flock (`shared: false`) needs a handle that writes, as an
   exclusive `lock` does: `the file handle is read-only`. flock(2) itself
   would take it on a descriptor opened for reading; LightScript keeps a
   reader from shutting out the writers, and a later change can lift the
   rule without breaking a caller.
4. A flock belongs to the handle's open file description, not to the
   process. So, unlike `lock`'s:
   1. Two handles on one file in one process are two holders: an
      exclusive flock through one makes the other's `flock` give false.
   2. A second `flock` through the same handle converts the lock it holds.
      flock(2) converts by dropping the held lock and then taking the new
      one, so a conversion that gives false can leave the handle holding
      no flock at all, as flock(2) says. Take the kind you need first.
   3. A close lets the handle's flock go, as a statement or waited
      ("Closing"). The close unlocks (`LOCK_UN`) before it closes the
      descriptor, since the lock table may hold the close of the
      descriptor back while the process holds an fcntl `lock` on the file
      ("Native", item 5), and the flock would stay with it. `fs.tryLock`'s
      close unlocks first for the same reason (runtime/file-locks.lsc).
5. A flock and an fcntl `lock` are different kinds of lock. On a local
   Linux file system they never exclude each other: a `lock` on a file
   shuts out no `flock` and no `flock -w 60`, and the other way round. On
   NFS, and on SMB/CIFS mounts that emulate flock(2) with byte-range
   locks, Linux makes a flock an fcntl lock of the whole file, so there
   they can exclude each other (flock(2), NOTES). On macOS the kernel keeps
   both kinds on one list per file, each flock owned by its open file
   description and each fcntl lock by its process, so the two exclude each
   other where they overlap, within one process too: there a process's own
   `lock` on a file makes its `flock` of that file give false (checked on
   macOS 27, Nov 11 2026). Use one kind per lock file: `flock` where a
   shell script shares the file, `lock` where SQLite does.
6. Native only: node has no flock call, so `f.flock` and `f.unflock` are a
   compile error on the node target ("Node", item 2).
7. `tests/file_handle.rs`, `flock_excludes_another_holder`: the test holds
   an exclusive flock through std's `File::try_lock` (flock(2), as
   `flock(1)` takes it) while the program's `flock` gives false, then
   probes the program's exclusive and shared locks, `unflock`, two handles
   and the close; `a_held_back_close_lets_the_flock_go`: a close that the
   lock table holds back still lets the flock go.

## Durability

1. A sync's job is that what was written outlasts a crash or a power cut.
   On Linux `fsync` does that: ext4, xfs and btrfs flush the device's
   write cache as part of it. On macOS `fsync` only hands the data to the
   device, whose cache can still lose it at a power cut; `F_FULLFSYNC`
   also has the device flush its cache to the medium (Apple's fsync(2)
   and fcntl(2)).
2. `f.sync()` is `fsync` everywhere, and `f.sync(full: true)` is
   `F_FULLFSYNC` on macOS. This is SQLite's unix VFS, where
   `PRAGMA fullfsync` is off by default: the pager syncs on every commit,
   and asks for the full flush when the database wants it.
3. `fs.syncDir(path)` is `F_FULLFSYNC` on macOS, with no option. A
   directory sync has one use, to make a rename or a create last (as an
   atomic replace does: write, sync the file, rename, sync the directory),
   and on macOS only `F_FULLFSYNC` gives that. It is made once per
   replace, not once per write. On an Apple SSD it took about 1.7 ms,
   against about a microsecond for `fsync` (macOS 27 on arm64, Nov 2
   2026). SQLite syncs a directory with plain `fsync` (`unixSync`'s
   `full_fsync(dirfd, 0, 0)`); this call chose the durability its name
   promises over matching it.
4. Both fall back to `fsync` when `F_FULLFSYNC` fails, as SQLite does: it
   fails only on a file system that does not support it.
5. On node, libuv's `fsync` is `F_FULLFSYNC` on macOS for both
   ("Node", item 4), so on macOS native and node agree for `fs.syncDir`, and
   node's `f.sync()` is the full one too.

## Node

1. `fs.open`, `fs.syncDir` and the `FileHandle` methods run, plain and
   under the poisoned prelude (`tests/file_handle.rs`), but for the locks
   of item 2. Directory handles are native only: `fs.openDir` and the
   `DirHandle` methods are a compile error on node, which has no openat.
2. Node has no lock call, so `f.lock(...)` and `f.unlock(...)`, awaited or
   as a `task`, are a compile error on the node target (S1-03, rule C7):
   ``method `FileHandle.lock`: not yet on the node target``, with a help
   line. Nor has it a flock call, so `f.flock(...)` and `f.unflock()` are
   too, with the help `node has no flock call` ("Whole-file locks";
   `tests/file_handle.rs`, `node_refuses_flock_and_unflock`). Until then `lock` gave true after its checks and `unlock` did
   nothing, so a program that built for node excluded neither another
   node process nor a real `sqlite3` on the same file, with no sign of it. A native `lsc check` warns of each
   call, as of every node gap (`tests/file_handle.rs`,
   `node_refuses_lock_and_unlock`). Node's `futimes` takes seconds as a
   double and sets the access time too, so `f.setModifiedNs(ns)` is a
   compile error there as well, with the help `node's futimes takes
   seconds as a double`, and so is `fs.open(path, setTimes: true)`:
   "`fs.open` with `setTimes: true` is native only" ("Times", item 3;
   `tests/file_handle.rs`, `node_refuses_set_modified_ns_and_set_times`).
   The rest of the handle still builds for node.
3. Node's permission model (`--permission`) disables `fsync`, whatever the
   grant (node 22 and later). There `sync` and `syncDir` are
   `sync is disabled under node --permission`. A sync that did nothing
   would lose durability without anyone knowing, so it is an error, never
   a silent success. Positioned reads and writes and `ftruncate` work
   under the model.
4. On macOS, libuv's `fsync` is already `F_FULLFSYNC`, so `full:` makes no
   difference there.
5. No file reaches 2^53 - 1 bytes. A read at or past that offset gives no
   bytes, and a write or truncate past it is `I/O failed`.
6. A handle that is never closed keeps its descriptor until the program
   exits.

## Native

1. The native half is `runtime/files.lsc`, a runtime unit of its own that
   only a program calling `fs.open` or `fs.syncDir` takes
   (`codegen/files.rs`). It makes each system call on an I/O thread
   (`lsc_system_call`), never on a task's segment, but those of an open
   that only reads (`fs.open`, `fs.openDir` and `d.open` without `write`
   or `create`, `d.openDir` and `d.openDirBeneath` on a handle that does
   not write, and `d.openBeneath`), of `d.infoAt`, of `d.readLink` and of
   the close of a handle that does not write: those run on the task's
   worker (`lsc_system_call_worker`), as `fs.info`'s do
   (docs/upgrading/next/n52-faster-small-calls-and-fs-listinfo-in-one.md,
   point 1.3; runtime/io.lsc, `workerCall`), since each is a few calls on
   one name, or one openat2 of a path of at most 4,095 bytes for the two
   beneath calls, none of which waits for another program, and the
   hand-off cost more than they did (a cached `lsc run`
   of an agent hook opened and closed 338 sources,
   in a speed investigation). A close on the worker only tries the lock
   table's guard (item 5), and goes to an I/O thread where another
   thread holds it, as across a slow close of a written file. On Linux a
   `readAt` of 64 KiB or less runs first on the task's worker as
   `preadv2` with RWF_NOWAIT, and takes an I/O thread where that gives
   EAGAIN, or where the call or the flag was refused on that handle
   (`readChunk`). A `writeAt` of 64 KiB or less is a plain `pwrite` on
   the worker (`writeChunk`; `LSC_IO_DIRECT_WRITE=off` keeps it on an I/O
   thread, and `LSC_IO_DIRECT_LOG=1` prints, at exit, how many took over
   1 ms and the slowest); `d.remove` (one fstatat and one unlinkat of a single
   name in a held directory, `dirRemove`), fstat (`size`, `linked`, `info`), F_SETLK
   (`lock`, `unlock`) and LOCK_NB `flock` run there too, a lock only
   where it can take the lock table's guards at once and change no count
   that would close a held-back descriptor (`setLock`).
   `LSC_IO_DIRECT=off` in the program's environment keeps every call on
   the I/O threads. They go through
   `lsc_sys_openat`, `pread`, `preadv2` (Linux), `pwrite`, `fstat`, `ftruncate`, `fsync`,
   `fcntl`, `flock`, `lsc_sys_futimens` (`setModifiedNs`: utimensat with
   no path on Linux, fsetattrlist on macOS) and `close`, and on Linux
   `lsc_sys_openat2` for the beneath calls: `runtime/linux.lsc`'s on Linux, and
   `runtime/darwin.lsc`'s on arm64 macOS, with `fstatat` too there. Each
   OS's open flags, error numbers, `struct stat` and `struct flock`
   layouts are its own `@target` functions. `tests/file_handle.rs` runs
   the node programs natively too, on Linux and on Apple Silicon macOS,
   with the same expected output but for item 3.
2. Native builds run on Linux and on Apple Silicon macOS. On Intel macOS
   a native build refuses the first call to `fs.open`, `fs.syncDir` or a
   `FileHandle` method (`check/files.rs`), and says to build with
   `--target node`: the files unit makes its system calls through
   runtime/darwin.lsc, which is arm64's only, and the lock table (item 5)
   is arm64's only there. A `FileHandle` named only in a type builds,
   since no value of it can exist. `lsc check` accepts all of them.
   1. Until Nov 2 2026 every macOS refused it, until runtime/io.lsc and
      its lock table ran there (plan item 5.8;
      Oct 12 2026), since without the table a close
      could drop the locks another handle holds on the same database
      file. Batch S1-05 of the stdlib plan brought the table to arm64
      macOS ahead of io.lsc, in runtime/capabilities.lsc (item 5.4.5).
3. A file's size is the file system's to limit, not 2^53 - 1 as on node:
   ext4 refuses a write past 16 TiB (`I/O failed: file too large (EFBIG)`), while tmpfs and btrfs
   take it. No byte lies at or past offset 2^63 - 1, so a read that
   reaches it stops there, as at the end of the file.
4. Under a narrowing, native checks a path with the io unit's own calls,
   `lsc.io.authorized` and `lsc.io.resolve_checked` (runtime/io.lsc): the same
   real paths, each checked against each narrowing's real path.
   1. Each check resolves the path again. So a link swapped between a
      write handle's two checks, `fs.read`'s and `fs.write`'s, could pass
      each check on a different file.
   2. The write check's real path must therefore be the read check's,
      byte for byte, else the open is `permission denied`
      (a code reviewer's finding).
   3. `tests/file_handle.rs`, `a_swap_between_the_two_checks_never_opens`,
      swaps a link between two disjoint narrowings while the program opens
      a file through it 2,000 times. Every open is `permission denied`.
5. Its close is SQLite's (`unixInodeInfo` and `pUnused` in `os_unix.c`),
   on the io unit's lock table (`lsc.io.lock_count` and `lsc.io.close`):
   1. Each handle has its own descriptor.
   2. A table keyed by device and inode counts the locks the process holds
      through any handle on that file.
   3. A close while that count is above zero holds back the real
      `close(fd)` until the count reaches zero, since POSIX drops every lock
      the process holds on a file at any close of it. A close never
      unlocks: the locks taken through a handle that closes stay the
      process's, and its descriptor stays open, until another handle
      unlocks them or the process exits. SQLite unlocks before each close
      (`unixClose`), so it never meets this (the runtime team's read).
   4. The table is the io unit's (runtime/io.lsc) on Linux, and
      runtime/capabilities.lsc's on arm64 macOS (item 5.4.5):
      1. `lsc.io.lock_count(device, inode, delta, programs)` adds `delta`
         to the count and gives the new count, or -1 when no memory is
         left for a new entry. At 0 each held-back descriptor closes, and
         where one was open for writing on a program it stores 1 at
         `programs`, the caller's word. It does not drain: its one caller,
         runtime/files.lsc's `lockRun`, drains the starts in flight
         (`lsc.spawn_drain`) once it has let go of its range guard.
      2. `lsc.io.close(fd, device, inode)` closes the descriptor, or holds
         it back while the count is above zero.
         `lsc.io.close_unknown(fd)`, for a descriptor whose fstat failed,
         so with no device and inode, closes it while the table is empty
         and else holds it back until the table empties, or, with no
         memory left to record it, leaves it open until the program exits
         (`openBeneath`'s failed fstat, "Opening beneath a held
         directory", item 4.4).
      3. The count is per file for the whole process, as POSIX keeps its
         locks, not per call or per handle. The FileHandle code keeps the
         ranges the process holds on each file. It adds 1 before the
         `F_SETLK` that takes the process's first lock on the file. It
         takes 1 away after the `F_UNLCK` that leaves the process no lock
         on it, or after that first `F_SETLK` fails. SQLite converts
         ranges and drops several in one `F_UNLCK`, and one handle can
         drop a range that another took, so a count per call or per
         handle would not return to zero. So the count is above zero
         while the process holds any lock on the file, and a close then
         is held back.
      4. The io unit's own closes of a file go through the table too
         (`lsc.io.close_file`): `fs.readText`, `fs.readBytes`,
         `fs.writeText`, `fs.writeBytes`, `fs.appendText`,
         `fs.appendBytes`, `fs.chmod`'s fallback before Linux 6.6, and a
         process's redirects, and `fs.tryLock`'s close
         (runtime/file-locks.lsc). So `fs.readText` of a locked database
         drops none of its locks. With no file locked, each is a plain
         close.
      5. On macOS the io is still the C (src/runtime-io.c), so the table
         is runtime/capabilities.lsc's, a unit every program takes, under
         io.lsc's names and types (`lsc.io.lock_count`, `lsc.io.close`,
         `lsc.io.close_file`), until runtime/io.lsc runs there (plan item
         5.8). The closes of item 5.4.4 go through it: the C's of
         `fs.readBytes`, `fs.writeBytes`, `fs.appendText`,
         `fs.appendBytes`, `fs.writeText` with options, `fs.chmod`'s
         fallback and a process's redirects (its `io_close_file`, which
         calls `lsc.io.close_file`); the capabilities unit's own
         `fs.readText` and `fs.writeText`; and `fs.tryLock`'s. So does a
         `Watch`'s `O_EVTONLY` descriptor (runtime/watch.lsc), since XNU
         drops the process's locks on a file at the close of any
         descriptor for it. Intel macOS has the close alone, a plain one:
         no lock is ever counted there.
      6. `tests/file_handle.rs`,
         `the_runtime_closes_keep_the_process_locks`: a second process
         finds a byte still locked after the holder reads, writes,
         appends to, chmods, watches and redirects a child's input from
         the locked file, and takes it after the holder's unlock.
   5. The files unit keeps the ranges (`lockWork` in runtime/files.lsc):
      1. For each file, keyed by device and inode, the bytes the process
         holds locked through any handle, as ranges that never overlap or
         touch. The kind of each lock is POSIX's to keep.
      2. A guard of its own is held over each `F_SETLK`, which never
         waits, so the count and the file's locks change together.
      3. A lock or an unlock makes the nodes it may need before the
         guard, so a lock that `F_SETLK` grants is always recorded. With
         no memory left it is `I/O failed`, and nothing is locked.
      4. `tests/file_handle.rs`, `a_close_keeps_the_process_locks`: a
         second process finds the bytes locked after another handle's
         close, through merged and split ranges, and takes them after the
         unlocks through a third handle.
6. Locks are plain `fcntl` locks on Linux too, not `F_OFD_SETLK`. With OFD
   locks, two handles in one process would exclude each other on Linux and
   not on macOS.
7. Under a narrowing, the native `fs.open` and `fs.syncDir` walk as
   node's do ("Opening", item 3.3), never opening the checked path whole
   (`walkChecked` in runtime/files.lsc). The check is runtime/io.lsc's
   `lsc.io.authorized` and `lsc.io.resolve_checked` on Linux and macOS
   alike.
   1. The checked path is item 4's: its parent resolved and its last name
      kept, or, with `noFollow: false`, the path resolved whole. No
      directory on it is a link.
   2. The walk opens the root, then each directory of the checked path
      relative to the one before, with `O_DIRECTORY | O_NOFOLLOW`, as the
      io unit's `parentOf` does where its one `openat2` fails
      (docs/m11-files.md, "Narrowing", item 5), and for search only: with `O_PATH` on
      Linux and `O_SEARCH` (`O_EXEC | O_DIRECTORY`) on macOS, so a
      directory that may be searched and not read is walked, as open(2)
      walks it.
   3. It opens the last name relative to the last directory, with
      `O_NOFOLLOW`.
   4. A link the walk meets is a directory swapped since the check.
      `O_DIRECTORY` with `O_NOFOLLOW` refuses the link itself (ENOTDIR),
      so the open is `permission denied`, never followed out. A directory
      gone since the check is `not found`.
   5. ENOTDIR is also a file where a directory should be. The walk tells
      the two apart (`notDirectoryAt`): it opens the name with
      `O_PATH | O_NOFOLLOW` and reads its mode with `fstat` on Linux, and
      reads it with `fstatat` and `AT_SYMLINK_NOFOLLOW` on macOS, which
      has no `O_PATH`, as node's walk does with `lstat`. So a FIFO there
      is never opened, and the walk never waits on one. A link stays
      `permission denied`. A file is the answer without a narrowing:
      `not found` for `fs.open`, `not a directory` for `fs.syncDir`.
   6. Each `openat` both checks a directory and enters it, so nothing can
      change between the two. So the walk needs no device and inode check
      of each directory, which node needs between its `lstat` and its
      `chdir`.

   `tests/file_handle.rs`, `a_swapped_directory_never_leads_out`, swaps a
   directory on the path for a link to a directory outside, again and
   again, while the program opens a file under it 2,000 times, on node
   and natively. Each open reads the file inside, or is
   `permission denied` or `not found`; none reads the file outside.

## Messages

Each error is an `IoError` whose `kind` is in the table
(docs/reference.md, "Built-in errors"); a program tests the `kind`, not
the message. `path` is the path `fs.open` or `fs.syncDir` was given, and
`null` for a handle's methods.

| Message | `kind` | When |
| --- | --- | --- |
| `not found` | `notFound` | the path, or a directory on it, is missing, with no narrowing or inside one; `fs.open` of a path with a file where a directory should be |
| `is a directory` | `isDir` | `fs.open` of a directory; `d.remove` of a directory; `d.rename` of a file over a directory |
| `not a regular file` | `invalid` | `fs.open` of a FIFO, a socket or a device |
| `is a symbolic link` | `isLink` | a link at the path, with `noFollow: true`; `fs.syncDir` of a link to a directory on a macOS that refuses it as `ELOOP` |
| `not a directory` | `notDir` | `fs.open` of a path that ends in `/`; `fs.syncDir` of a file, of a path with a file where a directory should be, or of a link to a directory; `d.rename` of a directory over a file |
| `permission denied` | `sandbox` when the narrowing refuses it, `permission` when the system does | outside a narrowing; under one, a path that cannot be resolved and leads out of it, or that fails other than as missing, such as past 40 links, or a dangling link at the name followed (`noFollow: false`), even one pointing inside; or refused by the system |
| `the file handle is closed` | `closed` | any method after `close` |
| `the file handle is read-only` | `invalid` | `writeAt`, `truncate`, or an exclusive `lock` or `flock`, without `write: true`; `setModifiedNs` without `write: true` or `setTimes: true` |
| `the file system keeps another modified time` | `other` | `setModifiedNs`, when fstat after the set reads another time: the file system clamped it to its range or rounded it ("Times", item 1.3) |
| `a negative offset or length` | `invalid` | a negative offset, length or size |
| `a lock's length must be positive` | `invalid` | `lock` or `unlock` with a length of 0 |
| `a lock's range ends past the largest offset` | `invalid` | `lock` or `unlock` whose last byte is past offset 2^63 - 1 |
| `out of memory budget` | `tooLarge` | a `readAt` result too large to allocate |
| `uncertain: input/output error (EIO)`, `uncertain: interrupted system call (EINTR)` | `uncertain` | a waited close, or the mutating chmod, renameat2, renameatx_np or unlinkat of `d.chmod`, `d.rename`, `d.remove` or `d.removeDir`, that gave EIO or EINTR |
| `I/O failed: no space left on device (ENOSPC)`, `I/O failed: disk quota exceeded (EDQUOT)` | `other` | a waited close, `d.chmod`, `d.rename`, `d.remove` or `d.removeDir` that gave ENOSPC or EDQUOT |
| `not empty` | `notEmpty` | `d.rename` of a directory over one that holds names; `d.removeDir` of a non-empty directory |
| `on another file system` | `crossDevice` | `d.rename` (including with `toDir:`) that gave EXDEV |
| `I/O failed: read-only file system (EROFS)` | `other` | `d.chmod`, `d.rename`, `d.remove` or `d.removeDir` on a read-only file system |
| `not the expected directory: its device or inode differs` | `other` | `d.removeDir(name, device: d, inode: i)` when the leaf directory's device or inode does not match |
| `mode must be in 0..0o7777` | `invalid` | `d.chmod(name, mode: m)` when `m` is outside `0..0o7777` at run time |
| `can't change the mode without fchmodat2 or /proc` | `other` | `d.chmod(name, mode: m)` on Linux before 6.6 when the entry is not a regular file or directory, or cannot be opened `O_RDONLY`, and `/proc/self/fd` is unreachable |
| `the close waits for this process's locks on the file` | `other` | a waited close while this process holds a lock on the file |
| `already exists` | `exists` | an exclusive `d.open`, or a `d.makeDir`, where something is at the name; `d.rename` that gave EEXIST, including any existing destination with `noReplace: true` |
| `not supported by the file system` | `unsupported` | `d.rename(..., noReplace: true)` when the kernel or file system refuses atomic no-replace rename (no replacing or link/unlink fallback); `d.chmod` when the file system refuses with `ENOTSUP`/`EOPNOTSUPP` on a non-link |
| `the directory handle is closed` | `closed` | a `DirHandle`'s method after `close` |
| `the directory handle is read-only` | `invalid` | a `DirHandle` call that writes, through a handle opened without `write: true` |
| `not a single name` | `invalid` | a `DirHandle` call's name that is empty, `.`, `..`, or holds `/` or a NUL byte |
| `not a path of names beneath the directory` | `invalid` | `d.openBeneath` or `d.openDirBeneath` of a path that is not single names joined by `/`: absolute, empty, with `.`, `..`, `//` or a trailing `/` ("Opening beneath a held directory") |
| `the path leaves the directory or crosses a mount point` | `sandbox` | `d.openBeneath` or `d.openDirBeneath` whose path crosses a mount point, or a directory on it was renamed out of the tree while it was resolved (Linux) |
| `a name on the path is a symbolic link` | `isLink` | `d.openBeneath` or `d.openDirBeneath` whose path has a symbolic link at any name |
| `openBeneath needs openat2: Linux 5.6 or later, not macOS` | `unsupported` | `d.openBeneath` or `d.openDirBeneath` on macOS, or on a Linux kernel with no openat2 (ENOSYS) |
| `openat2 exhausted its EAGAIN retries` | `other` | `d.openBeneath` or `d.openDirBeneath`: openat2 returned EAGAIN after 16 retries for EAGAIN; EINTR retries are separate |
| `openat2 is refused by this process's seccomp filter` | `unsupported` | `d.openBeneath` or `d.openDirBeneath` on Linux, where openat2 gave EPERM and so did an openat2 of `size` 0, which the kernel itself refuses with EINVAL: a seccomp filter refuses the call ("Opening beneath a held directory", item 4.5) |
| `I/O failed: another process holds a lease (EWOULDBLOCK)` | `other` | `fs.open`, `d.open` or `fs.copyFile` on Linux of a regular file under another process's lease that conflicts with the access ("Opening", item 4.3), and natively `fs.tryLock` or `fs.lock` of a lock file under one ("Opening", item 4.3.5; docs/file-lock.md) |
| `the directory was made, but its name no longer holds a directory` | `other` | `d.makeDir`, when the name changed after the mkdirat |
| `the directory was made, but could not be opened` | `permission` | `d.makeDir` whose openat after the mkdirat failed with EACCES or EPERM, as for a mode without the owner's read bit; the directory stays |
| `the directory was made, but opening it failed` | `other` | `d.makeDir` whose openat after the mkdirat failed with another errno, as EMFILE or ENOMEM; the directory stays |
| `the file was made, but its owner or group could not be set` | `permission` | an exclusive `d.open` whose fchown failed; the file stays |
| `the file was made, but its mode could not be set` | `other` | an exclusive `d.open` whose fchmod failed; the file stays |
| `sync is disabled under node --permission` | `unsupported` | `sync` or `syncDir` under node's permission model |
| `the path is empty` | `notFound` | an empty path, with a narrowing or without |
| `not a link` | `invalid` | `d.readLink` of a name that holds no symbolic link |
| `the link's text is not UTF-8` | `invalidData` | `d.readLink` of a link whose text is not UTF-8 |
| `a name is not UTF-8` | `invalidData` | `d.list` of a directory holding a name that is not UTF-8 |
| `I/O failed: <words> (<NAME>)`, `I/O failed: errno <n>` | `other`, or the row's kind in `ioMessageKinds` | a system error number with no kind of its own |
| `I/O failed` | `other`, or the kind of the system's error | any other failure |
