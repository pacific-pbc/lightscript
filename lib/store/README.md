# lsc/store

The durable record store. Its first part, here now, is a lock that names its
holder. One store, not two: the record and log parts come from lib/jobs's
log store (`lib/jobs/store.lsc`) and a
compare-and-swap-by-version store from another project, folded in here
with their first users.

## The lock (`lock.lsc`)

```lsc-fragment
import lsc/store

fn pullOnce[fs, clock, log](dir: str) -> int in 0..255:
  got <= store.takeLock(dir + "/.pull.flock", "pull")
  if got is store.Busy:
    log("busy: " + store.holderWords(got.holder))
    return 75
  if got is IoError:
    log.error("take the lock: " + got.message)
    return 1
  if left := got.left_by:
    log("took over from " + store.holderWords(left) + ", which was killed")
  // ... the work ...
  _ <= store.releaseLock(got)
  0
```

1. `takeLock(path, name, pid: 0, timeout_ms: 0)` takes flock(2) on the file
   at `path` (`fs.lock`), waiting up to `timeout_ms` (0 tries once), and
   writes `<path>.holder`, one JSON line naming the holder (`name`, `pid`,
   `since_ms`). It gives `Held`, `Busy` (with the holder's record, as last
   written) or an `IoError`.
2. The kernel lets the flock go when its holder ends, however it ends
   (SIGKILL, a unit's timeout, a reboot). So there is no stale time, no
   takeover and no check of a pid: no holder can leave the lock held. A
   take that finds a record already there reports it as `Held.left_by`:
   its holder ended without releasing.
3. `releaseLock(held)` removes the record, then lets the flock go.
4. `peekLock(path)` says `Busy` or `Free` without waiting, for a status
   line or a check that a run is going. It asks the kernel
   (`fs.lockHeld`) without taking the lock, so it needs only `fs.read`
   and never gets in a real take's way. On Linux a lock taken from
   outside the reader's pid namespace reads `Free` (docs/file-lock.md).
5. `lockHolder(path)` reads the record alone; it never decides who holds
   the lock.
6. The lock file is never removed: a flock belongs to its file, and a
   removed and remade file would let two holders in. Another program, such
   as a Python script, takes the same lock with `fcntl.flock(fd,
   fcntl.LOCK_EX)` on the same file.
7. Native only, as `fs.lock` is; flock is advisory and host-local, so every
   writer must take it, and a folder on NFS is out.

Its users: a forge backup tool (its pull and archive locks) and
an alerts ledger in another repository.

## Records (`records.lsc`)

Keyed JSON records, each write a new version.
A store is a folder of its own; key `k` is
`<folder>/<k>.json`, an envelope `{"fmt":1,"version":<n>,"record":...}`.

```lsc-fragment
import lsc/json
import lsc/store

fn bump[fs, clock](dir: str) -> null | store.StoreError | store.Conflict:
  s = store.Records(dir: dir)
  got <= store.get(s, "counter")
  if got is store.StoreError: return got
  let n = 0
  let at = 0
  if got is store.Got:
    now n = json.decode<int>(got.text) catch 0
    now at = got.version
  w <= store.swap(s, "counter", at, f'${n + 1}')
  if w is store.Wrote: return null
  w
```

1. `get(s, key)` → `Got` (`key`, `version`, `text`) `| Missing | StoreError`;
   reads take no lock.
2. `create(s, key, text)` and `swap(s, key, version, text)` (0: nothing
   there, or a record not yet wrapped) → `Wrote | Conflict | StoreError`;
   `put(s, key, text)` → `Wrote | StoreError`. Each also takes `writer:`
   and `wait_ms:` (default `writeWaitMs()`, 30 s), and each takes `<folder>/.lock` (this package's lock), reads
   the version under it and replaces the file with `fs.writeAtomic`.
   `remove(s, key, version)` → `Removed | Conflict | Missing | StoreError`
   takes the record away only at that version, under the same lock, and
   syncs its folder. It leaves the removed version in `.removed/<key>.v`, so
   the key's next write is that version plus 1: a version taken before the
   remove never matches a later record (a stale swap is a Conflict).
3. `list(s, prefix:, after:, limit:)`: keys in byte order.
4. Keys: `/`-separated segments of 1 to 128 bytes of `a-z`, `0-9`, `-`,
   `_`, at most 1024 bytes in all; anything else is a `StoreError` before
   any file is touched.
5. An object with no `fmt` (a tool's file before its move) reads as
   version 0 and is wrapped by the next write; a file that is not an
   object, a `fmt` that is not 1 up to what the code reads, or an envelope
   with no version or record is refused, naming the file.
6. Records are JSON text: the caller encodes and decodes its own type,
   or uses `Typed<T>` (below), which does it through a `json.Codec<T>`.
7. `makeStoreDir(dir)` makes the folder.

### Guarded compare-and-swap

`swapGuarded(s, key, version, text, guard, writer:, wait_ms:)` adds a
read-only admission check to `swap`, returning
`Wrote | Conflict | GuardRejected | StoreError`. `guard` is a `SwapGuard`
interface value with `fn allow[fs.read, clock](self) -> bool | StoreError`.

The order is normal store-lock acquisition, record read, expected-version
check, then `allow` under that same lock immediately before `writeNext`.
A version mismatch is still `Conflict` and does not evaluate the guard.
False returns `GuardRejected(key:)`; a guard error returns its `StoreError`.
Both leave the record bytes and version unchanged and release the lock.
Existing `swap` keeps its public type and behavior through the same private
CAS body with a null guard. Both paths use the same envelope, tombstone-version
and `fs.writeAtomic` implementation, not a second writer.

A guard can sample an injected file-backed clock (it may wait for that
read). Its declared capabilities forbid direct file-write, network and
process calls, but cannot prevent delegation through captured channel or
service values: channel waits need no declared capability. Keep it bounded
and read-only: no mutations, store reentry, action-producing effects, or
waiting on work that needs the same lock. These are caller obligations, not
complete static guarantees. Even a read can wait indefinitely; `wait_ms`
bounds acquisition, not time spent evaluating the guard while holding the
lock. Return a `StoreError` when inputs cannot be read or parsed; do not turn
a failed clock read into permission to write. This is an admission-time
check, not a guarantee that subsequent disk I/O finishes before a deadline.

`guarded.test.lsc` exercises real files and real flock contention. A
private helper's optional test channel signals only after a real
nonblocking lock acquisition reports `Busy`, before normal timed
acquisition and the same guarded mutation body. The holder leaves the
record unchanged, advances a file-backed fake clock across its deadline,
then releases. This proves a real failed acquisition with the operation
outstanding across the deadline, not where it was inside the opaque
`fs.lock` wait. The public path passes no channel and makes no extra
lock attempt or I/O. No runtime or lock-layer hook is needed.

## Typed records (`typed.lsc`)

`Typed<T>` holds a `Records` and a `json.Codec<T>` made where `T` is
concrete, and reads and writes values of `T` with every rule of Records:

```lsc-fragment
t: store.Typed<State> = store.Typed(
  records: store.Records(dir: dir)
  codec: json.codec<State>()
)
got <= t.getItem("state")   // Item<State> (key, version, value) | Missing | StoreError
w <= t.swapItem("state", got.version, next)   // Wrote | Conflict | StoreError
```

`getItem`, `createItem`, `swapItem`, `putItem`, `removeItem`; a record that does not
decode as a `T` (a field out of range, or one `@wire(unknown: reject)`
refuses) is a `StoreError` naming its file. The method names avoid
built-in method names (`add`, `write`), whose defaults a call can't take.
`swapItemGuarded(key, version, value, guard, writer:, wait_ms:)` encodes
through the same codec, then uses `swapGuarded` with its distinct
`GuardRejected` outcome. As with `swapItem`, a codec error is a `StoreError`
before lock acquisition.

## The append log (`log.lsc`, `typedlog.lsc`)

lib/jobs's log store (`lib/jobs/store.lsc`) with its
record type taken out: a program keeps its state as a log of records, one
writer task appends, and a replay at start rebuilds the state. lib/jobs
writes through it (`logWriter`, `logHeaderLine`), keeping its own replay.

```lsc-fragment
import json
import lsc/store

fn serve[fs, task, clock](dir: str) -> null | IoError | store.LogError:
  format = store.LogFormat(name: "lsc/web idempotency", version: 1)
  got <= store.openTypedLog(dir, "keys.log", format, json.codec<Entry>(), clock.nowMs())
  o = got!
  // o.values: every record, in the order written: rebuild the state.
  w = o.log.writer
  mut stopper = w
  h = task w.run(o.replayed.good_bytes)
  // From any task: returns once the records are synced.
  synced <= o.log.append([Entry(key: "k1", status: 200)])
  // ... on Synced.compact_due: o.log.compactValues(<records of the state>)
  now stopper.stop()
  ended <= h
  ended
```

1. The file: a header line naming the format and its version, then one
   line a record, each `<16 hex> <JSON>\n` with the JSON's sha256 prefix,
   so a torn or damaged line is told from a whole one.
2. `openLog(dir, name, format, now_ms)` (text records) and
   `openTypedLog(..., codec, now_ms)` (values of `T`) make the log with its
   header, remove a crashed compaction's `.compact`, and replay it. Replay
   stops at the first torn or damaged line, keeps its bytes in
   `<log>.dropped-<now_ms>` and cuts the log back. A missing or damaged
   header, another format, a newer version, or (typed) a whole record that
   isn't a `T` is a `LogError`, the log left as it is.
3. A record is one line of JSON: a text that is empty or holds a line end
   is a `LogError` and nothing of its batch is written (`compactLater`'s
   snapshot, checked when it comes, fails the compaction).
4. The writer (`LogWriter.run`, one task) takes appends from any number of
   tasks (`submit`, never waiting; `appendTexts` / `append`, waiting for
   the reply), writes every batch waiting in one write and syncs once
   (group commit). A failed write or sync stops the log: every later
   append gets the error, and the program should exit and replay.
   `breakLog(e)` does the same for an error found outside the writer: the
   queue closes, and `run` gives `e` back once the batches before are
   written. `submitWritten` answers once its batch is written, before the
   sync (`Synced.durable` false): a SIGKILL keeps it, a power cut may not.
   The next batch that waits for a sync (`submit`, `append`, or `barrier`,
   which writes nothing) syncs it, and `sync_within_ms` (50 ms by default)
   bounds the wait on a quiet log. `submit` is unchanged.
   `LogFault.power_loss` (tests only) holds such batches in memory until
   the sync, so a SIGKILL drops exactly what a power cut would.
   `LogWriter.appendNow(start_bytes, texts)` (`TypedLog.appendNow`) writes
   one batch in the caller, with `fs` alone and no task, through the same
   write, sync and cut-back (for writers that can't hold `task`, such as
   the mail daemon's senders through lsc/outbox_durable's `endNow`). Call
   it only under the lock every writer of the log takes, never while that
   log's `run` is going, from the size the replay under that hold gave or
   the last appendNow's `log_bytes`; a log not `start_bytes` long is a
   `LogError` with nothing written. It never compacts. Its failure does not
   stop the log: an `IoError` means the cut-back left the log at
   `start_bytes`; a `NotAppended` (`lines_may_remain`, `cut_failed`) means
   the batch may be in the log, so the caller replays before going on.
5. Compaction: past `limit_bytes` (64 MiB), replies say `compact_due`;
   the program hands a snapshot (`compact`, `compactValues`, or
   `compactLater` for one built over several calls, whose records come in
   chunks ended by an empty list, each written as it comes). It is written
   to `<log>.compact` on a task of its own, at about a third of the disk,
   while appends go on; the appends made meanwhile are copied after it,
   then it is synced and renamed over the log.
6. `Full` when `logQueueCapacity()` batches wait (a stuck disk can't grow
   memory without end), `Stopped` after `stop()`.
7. Native only, as the file handles and syncs are.

## The plain line log (`lines.lsc`)

For an append-only file a program already writes: JSON lines or text, with
no header and no hash, so an existing file opens as it is and its bytes stay
the same (the survey's torn tails, repaired by hand in a deploy log,
a follow-up job's record, a mail ledger and a chat
journal).

1. A line is the bytes before a `"\n"`. The bytes after the last one are a
   torn tail: an append cut short. `readLineLog(path)` gives `Lines`: the
   whole lines as `Bytes` (not decoded: a line that isn't UTF-8 never stops a
   read), the torn tail apart (`torn`), and the size. It reads the whole file
   into memory, so it is meant for logs under about 64 MB; a bigger log
   belongs on the store's own log above, whose replay reads a piece at a
   time.
2. `appendLineLog(path, lines, rule)` repairs a torn tail by the caller's
   `TornRule`, then appends the batch, each line with its `"\n"`, in one
   `O_APPEND` write, and fsyncs the file. A new or empty file's folder is
   synced before anything is written to it. The rule:
   - `TornEnd(mark:)` closes the torn bytes into a line of their own with
     `mark` and `"\n"`. A deploy tool uses `" (torn)"`, so a cut id never
     becomes another whole one.
   - `.cut` first writes the torn bytes to `<path>.dropped-<now_ms>` (mode
     0600, synced), then cuts the file back to its last line end and syncs
     it. A crash between the two leaves the bytes in both places, never in
     neither.

   A tail that is only `"\r"` (a CRLF file cut after its CR) is torn like
   any other.
3. Every repair is reported (`Appended.torn`, a `TornFix`: its rule, its
   byte count, and the dropped file for `.cut`), for the caller to say.
   Nothing is dropped silently.
   - An error after a repair is a `NotAppended` that carries it, so a cut's
     dropped file is named even when the append then fails.
   - With `cut_failed`, the bytes were kept but cutting them from the file
     failed, so they are in both.
   - A `NotAppended`'s lines were not appended, unless the cut-back after the
     failure failed too. Then `lines_may_remain` is true and its message
     says so, since appending them again could write them twice.
   - Two cuts in one millisecond keep their bytes apart
     (`.dropped-<ms>.2`).

   `repairLineLog(path, rule)` does the repair alone, for a program that
   rewrites its file whole.
4. A line that holds a line end, or a mark that holds one, is a
   `LogError`, and nothing is written. So is an empty line, which is no
   record in a JSON-lines file and is most often a caller's bug.
   - A new file gets `mode:` (0600 by default); an existing one keeps its
     own.
   - A new or empty file's folder is synced before anything is written to
     it, so a call that fails there writes nothing and the next call syncs
     it again (a killed call between the create and the sync too).
   - A failed write or sync cuts the file back to its size before the
     append.
5. No lock, compaction or dedupe. A program with more than one writer holds
   the lock above around its appends. The single `O_APPEND` write is a
   safety net, not a substitute: a writer that skips the lock never lands
   inside another's batch, but it can lose a batch to the other's cut-back
   after a failed write, or race its torn-tail repair.

## What comes next

1. lsc/web's idempotency keys on the log.
2. A replay that applies records as it reads (a fold), so a large log
   need not hold every record's text at once; lib/jobs keeps its own
   replay until then, and for its logs from before the header.

## Tests

`lsc test lib/store` (native only).
