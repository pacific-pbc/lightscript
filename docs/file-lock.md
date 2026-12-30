# Whole-file locks

`lock <= fs.tryLock(path)` requires `fs.write` and returns `FileLock | null | IoError`.
A `FileLock` means this process acquired an exclusive advisory whole-file lock.
`null` means another independent open already holds it, including one in this
process. A real failure is an `IoError`. This runs on native Linux and Apple
Silicon macOS; the node target refuses it at compile time.

`lock <= fs.lock(path, timeout_ms: t)` (S1-12, Nov 3 2026) waits at most `t`
milliseconds for the same lock and returns `FileLock | IoError`: the lock, or
a `TimedOutError`, "timed out", with `path` set, while another open
still holds it. `timeout_ms:` is required. A wait with no bound is not offered,
and 0 or less tries once. `flock` has no timed form, so the call retries
`fs.tryLock`'s open and `flock(LOCK_EX | LOCK_NB)`, sleeping 1 ms, then 2, 4, 8
and 16 ms between tries, never past the deadline. Each try that finds the lock
held closes its descriptor, so a timed-out call holds none. Any other failure
returns at once, as `fs.tryLock`'s does. Like `fs.tryLock`, it runs natively
only (runtime/file-locks.lsc, `lsc_fs_lock`).

An `IoError`'s member (docs/reference.md, "Built-in errors") says why: a path
whose directory is missing is "I/O failed", a `NotFoundError`, and an empty
path is "the path is empty", `NotFoundError`, under a narrowing too; a
directory is `is a directory`, `IsDirError`; a path outside an `fs.under`
narrowing is "permission denied", `SandboxError`, and so, under a narrowing, is
the system's refusal of a folder the walk opens (below); the system's refusal is
otherwise `PermissionError`. A missing directory inside a narrowing fails as
with none (docs/m11-files.md, "Narrowing", item 3). On Linux, a lock file under
another process's conflicting lease (fcntl `F_SETLEASE`) fails at once,
since the open is O_NONBLOCK: "I/O failed: another process holds a lease
(EWOULDBLOCK)", an `OtherIoError`, as for `fs.open` (docs/file-handle.md,
"Opening", item 4.3). A failure whose errno no member names, such
as too many open files, says which call failed, on which path, and the
errno: "I/O failed: open /srv/x/lock: too many open files (EMFILE)", an
`OtherIoError`, in the words a socket's failure uses for the same errno, or
"errno <n>" for one those words don't cover. The call is `open` for the
lock file's open or a folder's on the walk to it (except under a
narrowing, where a folder's failed open stays "permission denied", a
`SandboxError`), `fstat` or `flock`, and the path is the lock file's
checked path. Before a later fix such a failure said only "I/O failed", as
our CI's mirror lock did.
`path` is the path the call was given.

**The lock file's text** (lsc/store's holder name, Nov 23 2026): a held
lock reads and writes its own lock file, on its own descriptor, so a holder
can name itself in the file it locks, with no file beside it.

- `text <= lock.readText()` gives `str | IoError`: the file's bytes from
  its start to its end, checked as UTF-8 as `fs.readTextStrict` checks
  them (an `InvalidDataError` names where they stop being UTF-8).
- `await lock.writeText(text)!` gives `null | IoError`: afterwards the file
  holds `text` alone. It cuts the file to nothing, then writes `text` at
  the start, in place: never a new file or a rename, so the inode, and the
  lock on it, never change. Another process that reads the file meanwhile
  reads the old text, nothing, or the start of the new text, never the
  new text over the old one's tail, which could name another holder; read
  "" as "holder not yet named". It doesn't sync; a reader reads what the
  system has, as for any write. One `writeText` runs at a time on a lock,
  any copy's: a second waits for the first to end, so two tasks' texts
  never mix. A task asked to stop gives up the wait and writes nothing;
  the task then stops, as at any wait (docs/m7-tasks.md, S1-13). If the
  clock can't be read, the wait ends with an `OtherIoError`, "the
  monotonic clock could not be read", as `fs.lock`'s does.
- Each waits, and needs no capability: the lock carries its open's
  authority, as a `FileHandle` does.
- After `close` (by any copy), each fails with "the file lock is closed",
  a `ClosedError`. A close returns at once; where a `readText` or
  `writeText` is already running on the lock, the descriptor, and with it
  the lock, is released when that call ends, so neither ever touches a
  descriptor number a later open reused.

**Whether a lock is held** (lsc/store's status read, Nov 24 2026):
`held <= fs.lockHeld(path)` requires `fs.read` and returns `bool | IoError`:
`true` while an open holds `fs.tryLock`'s or `fs.lock`'s lock on `path`,
this process's included, else `false`, within the limits on Linux and
macOS below. It tells without taking the lock,
so a status check needs no `fs.write`, and a `fs.tryLock` at the same
instant never finds the check in its way, as it would a take and release.

- A path that names nothing, its last name or a folder on the way, holds
  no lock: `false`, never an error.
- It opens the path read only, never creating or truncating it, with the
  walk, narrowing and refusals `fs.tryLock` has (a directory is
  `IsDirError`, a link at the last name `IsLinkError`).
- On Linux it first checks this process's live `FileLock` list by `fstat`
  `(st_dev, st_ino)` (so a `FileLock` held by this process reads `true`
  immediately without touching `/proc/locks`, even under heavy lock churn).
  Otherwise it reads /proc/locks, the kernel's list of locks, and looks
  for a held FLOCK line naming the file's device and inode (a waiter's
  "->" line holds nothing). fcntl's F_GETLK and F_OFD_GETLK never see a
  flock lock there. The device is the file system's own, from the
  descriptor's mount (/proc/self/fdinfo's `mnt_id`, then
  /proc/self/mountinfo), as /proc/locks names it, so a lock held on a
  btrfs subvolume, whose files fstat gives a device of the subvolume's
  own, reads true too. Two kernel limits follow from /proc/locks, where the
  answer can be `false` while `fs.tryLock` would get `null`:
  1. /proc/locks lists only locks whose taker is visible in the reader's
     pid namespace. In a container, a cross-process lock held from outside
     it, or by an open whose taking process has exited inside it, reads
     `false`.
  2. The kernel hands /proc/locks out as a `seq_file` a page (about 4 KB)
     per read call, each under its own hold of the lock list, so a list
     longer than a page is read in pieces. Each piece resumes the list by
     position, so a lock dropped before a held lock's line, between two
     pieces, can shift that line into the piece already read and skip it.
     On a Linux 6.8 host (Dec 8 2026) under 1,000 churning flocks
     across 4 threads (/proc/locks ~60–63 KB, 16 chunks), a single-pass
     `fs.lockHeld` missed 26 of 10,000 cross-process reads and 99 of 10,000
     same-process reads (and 1,105 of 10,000 cross-process reads on a
     boundary-aligned target on a Linux 7.0 host under 800 churning
     flocks). To harden against this without taking a lock or requiring
     `fs.write`, `heldBy` re-opens and re-reads /proc/locks afresh up to 32
     passes total whenever a pass finds no match and either spanned more
     than one `pread` chunk or returned at least 3,584 bytes in one chunk
     (where a shifted tail line could make the second `pread` hit EOF),
     stopping after pass 2 when two consecutive passes return byte-identical
     /proc/locks contents (so a steady multi-page host pays 2 reads rather
     than 32 on a free lock). A hit on pass 1 or a single-page /proc/locks
     (< 3,584 bytes in 1 chunk) adds zero extra opens or reads; for a
     worst-case page-boundary lock, 32 passes should cut the per-call skip
     probability to about 2.3e-10, a model estimate that assumes independent
     passes under stationary churn (8 passes still missed 2 of 10,000 reads
     on a boundary-aligned target under 800-lock churn). Under 1,000-lock
     churn on a Linux 6.8 host (Dec 8 2026, boundary-aligned cross-process
     target), this reduced misses to 0 of 50,000 cross-process reads and 0
     of 50,000 same-process reads (0 of 500 false positives on a free lock).
     Because each /proc/locks pass is still non-atomic across `seq_file`
     pages, missing on every pass under extreme continuous churn remains
     theoretically non-zero for cross-process locks: a caller that acts on
     `false` (removes a lock holder's files, starts a holder of its own, or
     counts the holder gone) confirms it with `fs.tryLock` and drops the
     lock at once, as compiler/lsc's server does (server.lsc,
     `serverLockHeld`, after
     `a_server_that_answers_but_keeps_its_lock_stops_the_asks` turned main
     red on busy CI hosts, Nov 27 2026). `true` needs no confirming: a
     skipped line can only hide a lock, never invent one.
- On macOS it asks fcntl F_GETLK for a whole-file write lock, which an
  open's flock lock answers: macOS keeps both in one list (checked on
  a macOS CI host against another process's `flock`, Nov 24 2026). Another
  process's fcntl range lock on the file (a `FileHandle`'s `lock`) answers
  it too, so there it also reads `true`; Linux reads only flock locks.
- On Linux, a failed read of /proc/locks (none mounted, say) is an
  `IoError` naming that read: "I/O failed: read /proc/locks for <path>:
  ...".
- The answer is the moment's: the holder may let go, or another take it,
  just after.

`now lock.close()` releases the lock: at once, or, while a `readText` or
`writeText` runs on another task, when that call ends. Copies share one lock: closing any copy
closes every copy, and repeated closes do nothing. Dropping the final copy also
releases it. Process exit, including SIGKILL, releases it without cleanup code.
The descriptor is close-on-exec. A child started by `proc.start` does not retain it.
A `proc.fork()` child holds a copy of each `FileLock` its parent held, on the
same open file, so one flock lock covers both; the lock stays the parent's: the
child's close or drop only closes its own descriptor and never unlocks (the
payload records the pid that took the lock, runtime/file-locks.lsc,
`releaseOwned`).

The runtime opens or creates a regular file without truncating it, with mode
0600 when it creates it (subject to umask). It refuses a symbolic link at the last
component and nonregular files. It checks `fs.under` restrictions and walks the
resolved parent with `openat` and `O_NOFOLLOW` on each component, so a concurrent
parent-directory symlink swap cannot redirect the open outside the grant. The walk
opens each folder for search only, with `O_PATH` on Linux and `O_SEARCH`
(`O_EXEC | O_DIRECTORY`) on macOS, as `fs.open`'s walk does (docs/file-handle.md),
so a folder that may be searched but not listed is walked, as open(2) walks it:
one of mode 0111, or one that a macOS sandbox lets the program stat but not read
(`file-read-metadata` without `file-read-data`). The macOS CI host's run profile
allowed only that on the folders above a run's own
but `/`, which it let a run read, until a later change let a run list the four above its
HOME and TMPDIR, an interim grant that stays until the macOS CI host runs an lsc with
this walk. Before a later change, the macOS walk opened each folder to read, so such a
folder gave `permission denied`. tests/file_lock.rs,
`a_folder_that_may_be_searched_and_not_listed_is_walked` and, on a Mac,
`a_sandbox_that_lists_no_folder_above_still_takes_the_lock`, hold it. The other
way round, a lock file's own folder that may be listed but not searched (mode
0600) is refused on macOS at the walk's open of that folder, so under a
narrowing it is a `SandboxError`; Linux's `O_PATH` opens that folder, and the
lock file's own open is refused, a `PermissionError`, with or without one.
`a_folder_that_may_be_listed_and_not_searched_refuses_with_its_kind` holds it.

Tasks, or processes, that race to take a lock file nobody has made yet each
get the lock or wait for it, as with a file that exists: none gets `not
found` because another made the lock file a moment before. A wait that
reaches its deadline still gives `timed out`, and a real failure, such as a
directory that is gone or a lock file that may not be opened, its error.
On macOS, `openat` with `O_CREAT` and no `O_EXCL` gives `ENOENT` to one of
two creates of one new name that race (on macOS 27, one of two threads in
1,983 of 2,000 rounds), where Linux looks the name up again itself, so
runtime/darwin.lsc's `lsc_sys_openat` tries such a create again, up to 8
times, as it does for every create (docs/file-handle.md, "Creates that
race"). Trying again is safe here because the open neither excludes nor
truncates: `ENOENT` means nothing was made, and a second try that finds the
file another task made opens it, with its bytes as they were. A name that
stays missing, its directory removed, is `not found` after the last try. An
open that `EINTR` stopped is tried again for the same reason. Before Nov 12
2026, two tasks' first `fs.lock` of a new lock file on a Mac could give one
of them `not found` (a downstream tool's report). tests/file_lock.rs,
`tasks_racing_for_a_new_lock_file_exclude_each_other`, starts 4 tasks on a
new lock file in each of 20 rounds.

Keep the lock file at a stable path and never unlink or replace it while any
process might use it. The lock belongs to an inode: deleting the path permits a
new inode and thus a separate lock. The runtime never removes the lock file.
Use a dedicated lock file separate from the journal it protects.

This API uses `flock(LOCK_EX | LOCK_NB)`, distinct from `FileHandle.lock`'s POSIX
byte-range locks. Its close goes through the process's deferred-close lock table
(runtime/io.lsc's `lsc.io.close_file`, on Linux and macOS alike), so a
`FileLock` cannot inadvertently release POSIX locks held on the same inode
through a `FileHandle` (docs/file-handle.md, "Native", item 5). It explicitly
unlocks flock before a potentially deferred close.

The lock is advisory: every participating writer must use this same protocol.
Local filesystems are the intended use. Remote filesystem lock behavior depends
on the filesystem and mount configuration.

`lsc` (the self-hosted compiler, since Nov 10 2026) checks `fs.tryLock`
and `FileLock` and builds them for x86_64 and arm64 Linux and for arm64 macOS
through runtime/file-locks.lsc (tests/programs/file-lock.lsc). Such a program
runs on the tasks unit's scheduler, where the heap unit's release closes a
`FileLock` at its last reference (compiler/lsc/units.lsc, `isScheduled`: an
export of the file-locks unit schedules a program), on macOS too, with raw Mach
threads. tests/compiler_lsc_n9.rs
builds file-lock.lsc for arm64 macOS among `RUN_BY_SCHEDULER` and checks its
scheduled start, and tests/no_c.rs, on a Mac, that it imports nothing from
libSystem. The macOS half of runtime/file-locks.lsc calls the kernel through
runtime/darwin.lsc's `lsc_sys_openat`, `lsc_sys_fstat`, `lsc_sys_flock`,
`lsc_sys_pread`, `lsc_sys_pwrite`, `lsc_sys_ftruncate` and `lsc_sys_close`, with macOS's own open flags, `struct stat` layout and
`EWOULDBLOCK` (35); it reads no C library `errno`. `lsc update`'s lock
(compiler/lscinstall/layout.lsc, `lock`) and a downstream deploy tool's
caddy-pin gate rely on it on macOS. On Nov 11
2026, that tool's pin test, cross-built with `--target arm64-macos`
and run on a Mac, took a `FileLock`, got `null` for a second open while
it was held, took it again once it was closed, and got an `IoError` for a
directory at the lock's path.
The node build refuses it at compile time (compiler/lsc/js.lsc,
`jsFileLockRefusal`).

References: [Apple flock(2)](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/flock.2.html)
and [Linux flock(2) source](https://kernel.googlesource.com/pub/scm/docs/man-pages/man-pages/+/refs/heads/master/man/man2/flock.2).
