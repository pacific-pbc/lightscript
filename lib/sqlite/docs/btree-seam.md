# The B-tree seam between the VM and the file layer

Status: v5.7, Dec 18 2026.

Versions v1 to v4 were agreed first; v4 is from Oct 11. Only the current text is kept. Citations are to the pinned release, 3.54.0 (tag `version-3.54.0`, commit 6932c59ee5c280599dfae9e7b431698a7cab9687, fossil be8d059e9a): `btree.c` 4501–4523 and 4656, `vdbe.c` 4085, `main.c` 1538, `pager.c` 7101.

## What changed from v5.6

1. **`localPayload(c)`** (`sqlite3BtreePayloadFetch`) returns `LocalPayload { total, data }`: the entry's total payload size and the payload bytes resident on the cursor's own page, reading no overflow page.
2. Rules 12 and 14.1 are updated for `localPayload`, and the conformance suite's `caseV57` checks it in memory and on a file (short and overflowing table and index entries, misuse on unpositioned/deleted/closed cursors, and corrupt payload bounds).

## What changed from v5.5

1. **Seven methods for VACUUM**, under "Page size, auto-vacuum and copy" in the interface:
   1. `pageSize`, `setPageSize` and `reserve` are sqlite3BtreeGetPageSize, sqlite3BtreeSetPageSize and sqlite3BtreeGetRequestedReserve.
      1. The size and reserve change until page 1 is read or made (BTS_PAGESIZE_FIXED). After that, a call that would change them is Rc(8), which PRAGMA page_size ignores, as `pragma.c` does.
      2. A write transaction that makes page 1 fixes the size even when it rolls back, as `newDatabase` sets the flag.
   2. `autoVacuum` and `setAutoVacuum` are sqlite3BtreeGetAutoVacuum and sqlite3BtreeSetAutoVacuum, with the same fixing. The Btree still writes no auto-vacuum database (Rc(8)), so VACUUM refuses one.
   3. `lastPage` is sqlite3BtreeLastPage. PRAGMA page_count reads it, through OP_Pagecount.
   4. `copyFile` is sqlite3BtreeCopyFile, which plain VACUUM calls in a write transaction.
      1. Every page of `from` but the lock-byte page, with `from`'s size at page 1 offset 28; the file cut to `from`'s size; the schema cookie one more than this database's was; then the commit.
      2. Two page sizes are Rc(8) until the pager writes pages of another size. VACUUM never asks for two sizes yet, since `PRAGMA page_size` before VACUUM changes only a file database's copy, and the VM opens no file.
2. **`cursorHint`** is sqlite3BtreeCursorHintFlags with BTREE_BULKLOAD, which OP_OpenWrite gives for OPFLAG_BULKCSR.
   1. Balancing under it takes two siblings, not three, and leaves the left one full (`btree.c` 81051–81059, 81367 and 81417).
   2. VACUUM's index copy sets it, as xferOptimization does. Without it, the copy's index pages differ from 3.54.0's.
   3. CREATE INDEX on a table with rows sets it in SQLite too (sqlite3RefillIndex). The VM does not set it there yet.
3. **The change counter counts on from the file's** (dbFileVers), not from page 1's bytes, as pager_write_changecounter does. After `copyFile` replaces page 1, the commit writes the old counter plus one.
4. Rules 1 to 15 stand. `tests/vacuum_test` checks VACUUM INTO and VACUUM against files 3.54.0 wrote, byte for byte, and the conformance suite's `caseV56` checks each method.

## What changed from v5.4

1. **Nine pager-setting methods** let the PRAGMAs reach the pager. There is one method for each call that `pragma.c` or OP_JournalMode makes. They are under "Pager settings" in the interface. No other signature changes, and rules 1 to 15 stand.
2. **The connection keeps what SQLite's keeps.**
   1. The VM holds busyTimeout, safety_level, cache_size, the flags and dfltLockMode.
   2. It calls these methods when a PRAGMA changes one of them.
   3. The in-transaction errors of journal_mode and synchronous stay in the VM, as in `vdbe.c` and `pragma.c`.
   4. mmap_size gives no row when `filename()` is "", where SQLITE_FCNTL_MMAP_SIZE gives NOTFOUND. Otherwise it gives 0.
3. **`journalModeFor(-1)` returns the current mode**, as OP_JournalMode does for `eNew == PAGER_JOURNALMODE_QUERY`.
4. **The in-memory Btree is SQLite's memDb pager.**
   1. Its journal mode starts at 4 (MEMORY), or at 2 (OFF) for an ephemeral tree. Only 2 or 4 can be set, as sqlite3PagerSetJournalMode allows a memDb.
      1. Under OFF, writes keep no undo, so ROLLBACK, ROLLBACK TO and a failed statement all leave them in place, as 3.54.0 does on `:memory:`. The 3.54.0 shell turns SQLITE_DBCONFIG_DEFENSIVE on, which refuses OFF there (`journal_mode = OFF` answers "memory"); with `.dbconfig defensive off` it answers "off" and keeps the writes.
      2. Once a write transaction has written, `journalModeFor` returns the current mode, as sqlite3PagerOkToChangeJournalMode refuses from PAGER_WRITER_CACHEMOD on. That holds for the paged Btree too.
   2. `lockingMode` returns 1 and stores nothing.
      1. sqlite3PagerOpen makes a temp file's pager exclusive (`pager.c` 5066–5067 and 5118).
      2. sqlite3PagerLockingMode changes the mode only on a pager that isn't a temp file (`pager.c` 7411).
      3. So on `:memory:`, `PRAGMA main.locking_mode = normal` answers "exclusive". A `PRAGMA locking_mode` with no schema answers the VM's dfltLockMode.
   3. `filename` is "", and the other methods do nothing.
5. **The paged Btree.** This is the file layer's side, in btree-paged. An in-memory database is the paged Btree over an in-memory pager, so item 4 holds for it.
   1. A file's journal mode starts at 3 (TRUNCATE).
      1. The 3.54.0 shell starts a file at 0 (DELETE). DELETE waits for the os layer to delete a file.
      2. On a file, the pager keeps 1 (PERSIST), 2 (OFF), 3 (TRUNCATE) and 4 (MEMORY). In memory, it keeps 2 and 4, as item 4.1 says.
      3. `journalModeFor` returns the current mode for a mode the pager does not keep. So on a file, `journal_mode = WAL` and `journal_mode = DELETE` each answer the mode in force, for example "truncate" or "persist". The 3.54.0 shell answers "wal" and "delete". Both stay different until the os layer can delete a file and the pager has a WAL.
      4. When a file goes from PERSIST or TRUNCATE to DELETE, OFF or MEMORY, not in exclusive locking mode, SQLite deletes the journal (`pager.c` 7482: `(eOld & 5)==1 && (eMode & 1)==0`). A change between PERSIST and TRUNCATE keeps it there too. Here the journal always stays: PERSIST leaves its header zeroed and TRUNCATE leaves it empty, so it is not hot.
      5. Under OFF, ROLLBACK on a file drops the writes, because the pager never spills, so the file did not see them. In memory, item 4.1.1 holds.
   2. `setPagerFlags`:
      1. Level 1 sets no_sync, and levels 3 and 4 set full_sync.
      2. FULLFSYNC picks the full sync, as `pager.c` 3695–3699 does.
      3. CACHESPILL does nothing, because the pager never spills.
      4. An in-memory database never syncs.
   3. `setCacheSize` turns n < 0 into (-1024 * n) / (page_size + extra) pages, as pcache.c's numberOfCachePages does. The result is clamped to 0..1000000.
   4. `lockingMode` is 1 in memory, as in item 4.2. On a file it is 0 (normal) whatever is asked, until EXCLUSIVE is in the pager. So on a file, `PRAGMA locking_mode = exclusive` and `PRAGMA main.locking_mode = exclusive` both answer "normal", where the 3.54.0 shell answers "exclusive" to both.
   5. `filename` is "" in memory, and on a file the name the pager was given.
   6. `setBusyTimeout` sets the busy handler's timeout (docs/file-layer.md, "The busy wait"). `setCellSizeCheck` does nothing until cells are checked.
6. **page_size and page_count are not in v5.5.**
   1. They are sqlite3BtreeGetPageSize, sqlite3BtreeSetPageSize and sqlite3BtreeLastPage, not metas.
   2. Until the seam has them, those PRAGMAs are "not supported yet".
   3. The seam gains the three methods with the task that brings them.

## What changed from v5.3

None of these changes a signature. Each writes down what SQLite does and both Btrees already do, and the conformance suite has a case for each.

1. **Rule 1.1: where a moveto without an exact match leaves the cursor.** On the entry just before or just after where the key would go, and the result's sign says which (`btree.c` 5817–5820 and 6046–6048).
2. **Rule 15: an insert of a key already there replaces the entry**, as SQLite's `btreeOverwriteCell` path does (`btree.c` 9530–9537).
3. **Rule 14.3: `eof` and `closeCursor` on a closed cursor.** Neither has an `Rc` to return. `eof` is true, and a second `closeCursor` does nothing.
4. **Rule 6: `getMeta`'s range.** It has no `Rc` to return either, so an index outside the meta values gives 0.
5. **The interface is a signature listing**, with the bodies left out, not a file that compiles.
6. **"Who owns what" names this doc** beside `varint` and `value`.

## What changed from v5.2

1. **`record(c) -> Bytes | Rc`** gives the whole payload of the entry under the cursor, overflow included, in one call: what `payloadSize(c)` and then `payload(c, 0, n)` give. It is the fast path for loading a short row. `payloadSize` and `payload` stay, because OP_Column on a row with overflow pages reads only as far as the column it needs, as `sqlite3VdbeMemFromBtree` (`vdbemem.c` 1462) does. Rule 14.1 lists `record`.
2. **`integrityCheck(roots, mx_err) -> Integrity | Rc`** is `sqlite3BtreeIntegrityCheck` (`btree.c` 11204), for OP_IntegrityCk (`vdbe.c` 7430). Its messages are SQLite's, word for word.
   1. It needs a read or write transaction, and returns `Rc(21)` outside one.
   2. It checks the trees whose roots are given. A full check also checks the freelist and that every page is used.
   3. A first root of 0 makes the check partial, as OP_IntegrityCk passes it for one table. Then the freelist is checked only if the next root is 1.
   4. At most `mx_err` messages are kept.
   5. `counts` is SQLite's `aCnt`: for each root, the entries in its tree.
   6. As in SQLite, it checks only the B-tree's structure. That each index matches its table is the VM's part of the pragma.

## What changed from v5.1

1. **Rule 6: meta values are 32 bits**, as the file keeps them in page 1, and as SQLite gives them: OP_SetCookie's p3 is an int (`vdbe.c` 4405), and OP_ReadCookie reads the u32 back sign-extended (`vdbe.c` 4372). Rowids stay 64-bit.
2. **Rule 9.3.2 says where the two Btrees differ:** `moved(c)` after the entry was deleted and before an equal one is inserted. The paged Btree does what SQLite does.

## What changed from v5

1. **`memory(flags) -> Btree` replaces `open(path: String | null, flags)`.** It lists no capability, so it is a plain call, as `sqlite.memory()` must be. The file open is added later. That one lists fs, so it is called as `bt <= btree.open(...)`, and only by the api's `sqlite.open`, never by the VM.
2. **`moved(c)`** answers the VM's `sqlite3BtreeCursorHasMoved` and `sqlite3BtreeCursorRestore` (`vdbe.c` 3095 and 3155): whether the entry a cursor stood on is gone.
3. **Rule 14** lists the misuse that returns `Rc(21)` rather than crashing.
4. **Language fact 6:** page reads don't make the Btree's methods wait.

## What changed from v4

1. **The interface is written in LightScript.** v4 was written in pseudocode.
   1. `Cursor` is a handle. Every cursor operation is a `Btree` method that takes it. A LightScript value can't hold a reference to the `Btree` it came from, so `cursor.next()` couldn't reach the tree. The B-tree keeps each cursor's state itself, which also makes rule 3 simple for the in-memory Btree.
   2. Moveto returns SQLite's `pRes` as an `int`.
   3. Flags are structs.
2. **`UnpackedRecord.compare` takes `mut self`, and there is a new `corrupt()`.** This is SQLite's `eqSeen` and `errCode`. The B-tree checks `corrupt()` after each compare, and returns `Rc(11)` (SQLITE_CORRUPT) if it is set (rule 2).
3. **Index cursors are opened with a `KeyOrder`**, the VM's compare of two whole index records. It is our counterpart of the `KeyInfo` that `sqlite3BtreeCursor` takes. The B-tree uses it only to find a cursor's place again after a write moved it (rule 3), and still never unpacks a record itself.
4. **Rule 11 is two methods.** `tableInsert` and `indexInsert` replace v4's single `insert`, so the wrong arguments can't compile. MISUSE (21) is left for an index call on a table tree, or the other way round.
5. **`Btree` and `Cursor` are concrete structs, not interfaces.** The design gives in-memory databases and temporary files an in-memory `File` under the same pager, so in the end there is one implementation. The early sorted-list Btree has the same names and signatures, and is replaced underneath it.

## Why a seam

The VM's side builds the VM, whose opcodes (`OpenRead`, `SeekGE`, `Column`, `Insert`, `Next`...) drive B-tree cursors. The file layer's side builds what is under the cursors. With this interface agreed first, both sides build in parallel, and each can test against a fake of the other.

It follows SQLite's own `btree.h`, so each VM opcode ports one for one, and so the file we write is SQLite's format.

## Language facts it rests on

The first two were probed on a build host with lsc 0.1.0, native and node. The last three were probed with a later LightScript main. A stub of the interface below, with a one-byte key and order, builds and runs there too.

1. `int` is signed 64-bit over the full range.
2. `int | Rc` dispatches with `is` when `Rc` is a struct.
3. A generic method `fn m<K: Iface>(mut self, mut key: K)` mutates the caller's value. The caller writes `now t.indexMoveto(c, mut k)`, and reads `k.eq_seen` after the call.
4. A field of interface type, set from `x as Iface`, is stored and called.
5. `Key` is a builtin name and can't be redefined.
6. Waiting doesn't spread to callers. A function or method that waits on a handle inside (`st <= p.wait()`), and lists no capability, is called plainly. That holds through an interface too, and in a generator between yields. Only a function that lists an fs capability must be called with `<=`. The agreed File handle carries its authority from the open, as a Stream does, so its `readAt` is a handle wait. The paged Btree's methods therefore keep these plain signatures. This was checked on native and node, with `Process.wait` standing in for the File.

## The interface

This is module `btree` in package `sqlite`. Names follow SQLite's, so grepping `sqlite3BtreeX` finds `x`. The listing gives the signatures and leaves the bodies out, so it is LightScript's syntax but not a file that compiles.

```
pub struct Rc:
  code: int                                  // SQLite's result code, extended codes included

// The VM's unpacked search key, for one seek or one index insert.
pub interface UnpackedRecord:
  fn compare(mut self, entry: Bytes) -> int  // rule 1; may record eqSeen and errors in self
  fn corrupt(self) -> bool                   // SQLite's errCode == SQLITE_CORRUPT, after compare

// The VM's order over two whole index records: SQLite's KeyInfo on a cursor.
pub interface KeyOrder:
  fn compareRecords(self, a: Bytes, b: Bytes) -> int | Rc   // sign as rule 1; Rc(11) if either is malformed

pub struct Cursor:
  id: int                                    // a handle; see "What changed", item 1

pub struct LocalPayload:
  total: int                                 // total payload bytes of the entry
  data: Bytes                                // payload bytes resident on the cursor's own page

pub struct InsertFlags:
  append: bool                               // BTREE_APPEND: the key goes after every other
  save_position: bool                        // BTREE_SAVEPOSITION

pub struct DeleteFlags:
  save_position: bool                        // BTREE_SAVEPOSITION: rule 4
  aux_delete: bool                           // BTREE_AUXDELETE

pub struct Begin {}
pub struct Release {}
pub struct RollbackTo {}
pub type SavepointOp = Begin | Release | RollbackTo

pub struct OpenFlags:
  omit_journal: bool                         // BTREE_OMIT_JOURNAL: OpenEphemeral sets it
  single: bool                               // BTREE_SINGLE: OpenEphemeral sets it
  unordered: bool                            // BTREE_UNORDERED: may be ignored

// What integrityCheck found.
pub struct Integrity:
  n_err: int                                 // the errors found, at most mx_err
  message: String                            // their messages, SQLite's word for word, joined by "\n"; "" for none
  counts: List<int>                          // SQLite's aCnt: for each root, the entries in its tree

pub fn memory(flags: OpenFlags) -> Btree     // a private in-memory database: OpenEphemeral and sqlite.memory()
// The file open, added later, lists fs: `bt <= btree.open(path, ...)`.

pub struct Btree:
  fn close(mut self)
  fn beginTrans(mut self, write: bool) -> null | Rc
  fn commit(mut self) -> null | Rc
  fn rollback(mut self, trip_code: int, write_only: bool) -> null | Rc        // rule 9.1
  fn tripAllCursors(mut self, code: int, write_only: bool) -> null | Rc      // rule 9.1
  fn savepoint(mut self, op: SavepointOp, n: int) -> null | Rc               // rule 10
  fn createTable(mut self, table: bool) -> int | Rc       // true: a table tree (BTREE_INTKEY); false: an index tree. The new root page.
  fn dropTable(mut self, root: int) -> int | Rc           // under autovacuum, the root page that moved into `root`; else 0
  fn clearTable(mut self, root: int) -> int | Rc          // the number of entries removed
  fn getMeta(self, idx: int) -> int                       // SQLite's BTREE_* meta indexes: 1 schema version, 6 user version...; rule 6
  fn updateMeta(mut self, idx: int, value: int) -> null | Rc

  // Pager settings (v5.5)
  fn journalMode(self) -> int                             // sqlite3PagerGetJournalMode: 0 delete, 1 persist, 2 off, 3 truncate, 4 memory, 5 wal
  fn journalModeFor(self, mode: int) -> int               // the mode OP_JournalMode aims for; -1 asks for the current one
  fn setJournalMode(mut self, mode: int) -> int | Rc      // the rest of OP_JournalMode, then sqlite3PagerSetJournalMode; the mode in force
  fn lockingMode(mut self, mode: int) -> int              // sqlite3PagerLockingMode: -1 asks, 0 normal, 1 exclusive; the mode in force
  fn setPagerFlags(mut self, flags: int)                  // sqlite3BtreeSetPagerFlags: safety level 1-4 in bits 0-2, 0x08 FULLFSYNC, 0x10 CKPT_FULLFSYNC, 0x20 CACHESPILL
  fn setCacheSize(mut self, n: int)                       // sqlite3BtreeSetCacheSize: n > 0 pages, n < 0 KiB
  fn setBusyTimeout(mut self, ms: int)                    // how long a lock wait sleeps and retries; 0 or less, not at all
  fn setCellSizeCheck(mut self, on: bool)                 // SQLITE_CellSizeCk
  fn filename(self) -> String                             // sqlite3BtreeGetFilename: "" for a memory or temporary database

  // Page size, auto-vacuum and copy (v5.6)
  fn pageSize(self) -> int                                // sqlite3BtreeGetPageSize
  fn setPageSize(mut self, size: int, reserve: int, fix: bool) -> null | Rc   // sqlite3BtreeSetPageSize; Rc(8) once fixed
  fn reserve(self) -> int                                 // sqlite3BtreeGetRequestedReserve
  fn autoVacuum(self) -> int                              // sqlite3BtreeGetAutoVacuum: 0 none, 1 full, 2 incremental
  fn setAutoVacuum(mut self, mode: int) -> null | Rc      // sqlite3BtreeSetAutoVacuum; Rc(8) once fixed
  fn lastPage(self) -> int                                // sqlite3BtreeLastPage: the size in pages
  fn copyFile(mut self, mut from: Btree) -> null | Rc     // sqlite3BtreeCopyFile, in a write transaction; then commits

  fn tableCursor(mut self, root: int, write: bool) -> Cursor | Rc
  fn indexCursor(mut self, root: int, write: bool, order: KeyOrder) -> Cursor | Rc   // pass `o as btree.KeyOrder`
  fn closeCursor(mut self, c: Cursor)
  fn cursorHint(mut self, c: Cursor, bulk: bool)          // sqlite3BtreeCursorHintFlags: BTREE_BULKLOAD (v5.6)

  // Moving
  fn first(mut self, c: Cursor) -> bool | Rc              // false: the tree is empty
  fn last(mut self, c: Cursor) -> bool | Rc
  fn next(mut self, c: Cursor) -> bool | Rc               // false: past the end
  fn prev(mut self, c: Cursor) -> bool | Rc               // false: before the start
  fn tableMoveto(mut self, c: Cursor, rowid: int) -> int | Rc                     // pRes, rule 1
  fn indexMoveto<K: UnpackedRecord>(mut self, c: Cursor, mut key: K) -> int | Rc  // pRes, rule 1
  fn eof(self, c: Cursor) -> bool                         // not on an entry, as sqlite3BtreeEof
  fn moved(mut self, c: Cursor) -> bool | Rc              // the entry it stood on is gone; rule 9.3

  // Reading the entry under the cursor
  fn rowid(mut self, c: Cursor) -> int | Rc               // table trees
  fn payloadSize(mut self, c: Cursor) -> int | Rc
  fn payload(mut self, c: Cursor, offset: int, n: int) -> Bytes | Rc   // a copy; follows overflow pages
  fn localPayload(mut self, c: Cursor) -> LocalPayload | Rc            // sqlite3BtreePayloadFetch: local bytes and total size, no overflow reads
  fn record(mut self, c: Cursor) -> Bytes | Rc            // the whole payload: payloadSize, then payload(c, 0, n)

  // Writing
  fn tableInsert(mut self, c: Cursor, rowid: int, data: Bytes, n_zero: int, flags: InsertFlags) -> null | Rc
  fn indexInsert<K: UnpackedRecord>(mut self, c: Cursor, key: Bytes, mut place: K, flags: InsertFlags) -> null | Rc
  fn delete(mut self, c: Cursor, flags: DeleteFlags) -> null | Rc
  fn count(mut self, c: Cursor) -> int | Rc

  // Checking
  fn integrityCheck(mut self, roots: List<int>, mx_err: int) -> Integrity | Rc   // sqlite3BtreeIntegrityCheck; see "What changed from v5.2", item 2
```

The reading methods take `mut self` because a cursor whose entry moved finds its place again first (rule 3).

## The rules both sides build to

1. **Sign convention, once for both.** `compare(entry) < 0` means the entry is less than the key. A moveto result below 0 means the entry under the cursor is less than the key. This is SQLite's convention for both `xRecordCompare` and `pRes`. `compareRecords(a, b) < 0` means a sorts before b.
   1. Without an exact match, a moveto on a tree that isn't empty leaves the cursor on the entry just before where the key would go (result below 0) or just after it (above 0), as SQLite's does (`btree.c` 5817–5820 and 6046–6048). Which of the two is up to the Btree. It is never further away, so SeekGE needs at most one `next`, and SeekLE at most one `prev`.
2. **The compare travels with the key.** `indexMoveto` and `indexInsert` take an `UnpackedRecord`.
   1. Its `compare` gets the entry's whole payload, overflow included.
   2. The B-tree never unpacks a record and never imports from the VM.
   3. One index cursor serves SeekGE, SeekGT, SeekLE and prefix seeks, because `default_rc` and `nField` change the answer on a prefix match.
   4. After each `compare`, the B-tree checks `corrupt()`. If it is set, the call returns `Rc(11)`.
3. **Cursor stability.** A write through one cursor never breaks the other open cursors on the same tree. Each one keeps its logical position and finds it again on next use, as SQLite's `saveAllCursors` does.
   1. A table cursor finds its place by rowid.
   2. An index cursor finds it by its saved key, ordered by the `KeyOrder` it was opened with.
   3. The in-memory Btree may instead adjust each cursor's place directly when it writes, since it holds every cursor's state. Either way the VM sees the same behaviour.
4. **Delete, then next.** `delete` takes SQLite's `BTREE_SAVEPOSITION` (`DeleteFlags.save_position`). With it, the next `next()` lands on the entry right after the deleted one.
5. **Statement rollback.** `savepoint` works in the in-memory Btree from day one. ABORT on a constraint, SQLite's default, undoes a statement's writes through it.
6. **Integers.** Rowids are signed 64-bit over the full range. `tableMoveto(c, -9223372036854775808)` works. Meta values are 32 bits, as the file keeps them: `updateMeta` stores the low 32 bits of its value, and `getMeta` returns them sign-extended, as OP_ReadCookie reads them (`vdbe.c` 4372). OP_SetCookie's p3 is an int (`vdbe.c` 4405), so the VM never writes more. `getMeta` reads meta 0 to 14 from page 1. Meta 15 is `BTREE_DATA_VERSION`, which isn't in the file; it is 0 until another connection can commit. `getMeta` has no `Rc` to return, so any other index gives 0. The VM passes only SQLite's `BTREE_*` constants.
7. **Insert flags.** `n_zero` is a zero-filled tail of that many bytes, so `zeroblob(N)` doesn't allocate N bytes.
   1. `InsertFlags` carries `append` and `save_position`. Both may be no-ops in the in-memory Btree, but they are in the signature from the start.
   2. `USESEEKRESULT` is left out, because it needs a seek result. It can come back later, with the cursor remembering its own last moveto result, and no signature change.
8. **Empty tree.** `tableMoveto` and `indexMoveto` on an empty tree return a value below 0 and leave `eof(c)` true, as SQLite sets `pRes` to -1 and the cursor invalid.
9. **Cursors across rollback, drop and deletes elsewhere:**
   1. Rollback trips cursors, as SQLite's does. The VM closes its own statement's cursors before it commits, rolls back or rolls back to a savepoint, so only another statement's cursors are ever affected. The B-tree can't know whether the schema changed, so the VM tells it with `write_only`:
      1. `savepoint(RollbackTo {}, n)` itself trips none. It saves every open cursor, and each finds its place again on next use (`saveAllCursors`).
      2. Before a RollbackTo, the VM calls `tripAllCursors(516, not schemaChanged)`. SQLite's OP_Savepoint does the same.
      3. `rollback(516, write_only)` trips and rolls back in one call. SQLite's `sqlite3RollbackAll` passes `!schemaChange`.
      4. With `write_only`, only write cursors are tripped, and their next call returns `Rc(516)` (`SQLITE_ABORT_ROLLBACK`, whose low byte is `SQLITE_ABORT`, 4). Read cursors are saved, and find their place again wherever their key now falls.
      5. Without `write_only`, every cursor is tripped.

      The conformance suite has cases for both modes, and one where a read cursor finds its place again after its entry was rolled away.
   2. `dropTable(root)` with a cursor open on that root returns `Rc(6)` (`SQLITE_LOCKED`).
   3. If the entry under a cursor is deleted through another cursor, or rolled away, the first cursor's next `next()` goes to the entry after where it stood, and its `prev()` to the entry before.
      1. Until then, `moved(c)` is true, `eof(c)` is true, and reading the entry returns `Rc(21)` (rule 14). OP_Column checks `moved` and gives a null row, as `vdbe.c` 3095 and 3155 do with `sqlite3BtreeCursorHasMoved` and `sqlite3BtreeCursorRestore`.
      2. `moved(c)` is false while the cursor stands on its entry, wherever that entry now sits. It is true for a cursor that was never placed, or ran off either end, as `sqlite3BtreeCursorHasMoved` is for an invalid cursor. A tripped cursor returns its `Rc`. Once `moved(c)` has answered true, the cursor stands beside the gap (SQLite's `CURSOR_SKIPNEXT`), so an equal entry inserted afterwards is not its entry, and `moved(c)` stays true. An entry deleted and put back before the cursor is next used is found again, since the saved cursor seeks its key. The early sorted-list Btree differs here, and finds the put-back entry either way; the VM must not lean on that.
10. **Savepoint numbering**, after SQLite's `sqlite3PagerOpenSavepoint` and `sqlite3PagerSavepoint`:
    1. `Begin n` makes sure at least n savepoints are open, numbered 0 to n-1.
    2. `Release n` releases savepoint n and every savepoint above it.
    3. `RollbackTo n` undoes every write since savepoint n began, releases every savepoint above n, and leaves n open.
    4. `RollbackTo -1` undoes every write of the transaction, and leaves the transaction open.
    5. An n above the highest open savepoint is a no-op.

    This was checked against `pager.c` at 3.54.0: `sqlite3PagerOpenSavepoint`, and `sqlite3PagerSavepoint`, whose `nNew = iSavepoint + (op==RELEASE ? 0 : 1)` is at line 7101. The conformance suite has one case for each operation.
11. **Table calls and index calls.** `tableInsert`, `tableMoveto` and `rowid` are for table trees, which `createTable(true)` makes. `indexInsert` and `indexMoveto` are for index trees, which `createTable(false)` makes; index trees also serve WITHOUT ROWID tables. A table call on an index cursor, or the other way round, returns `Rc(21)` (`SQLITE_MISUSE`). So does `tableCursor` on an index root or `indexCursor` on a table root.
12. **Payload.** `payload` returns a copy. `localPayload` (SQLite's `sqlite3BtreePayloadFetch`) gives the bytes on the cursor's own page and the whole payload size, reading no overflow page.
13. **Ephemeral trees are cheap.** The VM uses `memory(flags)` for OpenEphemeral: DISTINCT, IN lists, subqueries and early ORDER BY can open several in one statement. Opening and closing an in-memory Btree costs no I/O and little allocation. With `omit_journal`, as OpenEphemeral sets it, writes keep no undo, so `rollback` and `RollbackTo` can't undo them; SQLite's ephemeral tables are the same.
14. **Misuse is an error, never a crash.** Where SQLite's B-tree only asserts, ours returns `Rc(21)` (`SQLITE_MISUSE`):
    1. reading `rowid`, `payloadSize`, `payload`, `localPayload` or `record`, or calling `delete`, at a cursor that is not on an entry;
    2. writing through a read cursor, or opening a write cursor, outside a write transaction (`beginTrans(true)`);
    3. using a closed `Cursor`. `eof` and `closeCursor` have no `Rc` to return: `eof` is true for a closed or tripped cursor, and `closeCursor` on a closed one does nothing;
    4. `updateMeta(0, ...)`: meta 0 is the free page count, which only the B-tree writes;
    5. a negative `n_zero`.

    A root that names no tree returns `Rc(11)` (`SQLITE_CORRUPT`), as a root past the end of the file does in SQLite. So does a `payload` range outside the entry, as in SQLite's `accessPayload`. The VM begins a transaction before it reads, as SQLite's does. The in-memory Btree doesn't check that, and the paged one will.
15. **An insert replaces an equal entry.** `tableInsert` with a rowid the tree already holds, and `indexInsert` with a key whose `compare` is 0 against an entry, replace that entry rather than add a second one, as SQLite's `sqlite3BtreeInsert` does (`btree.c` 9530–9537). UPDATE and REPLACE rely on it, and so do the VM's ephemeral indexes, which keep one entry for each distinct IN value, DISTINCT row or UNION row.

## Result codes

These are SQLite's numbers, extended codes included, with the primary code in the low byte. `SQLITE_CONSTRAINT_UNIQUE` 2067, `SQLITE_IOERR_SHORT_READ` 522 and `SQLITE_ABORT_ROLLBACK` 516 all fit. `Rc` is the struct above.

## Who owns what

1. The VM's side owns:
   1. the record format, the record compare (`UnpackedRecord` and `KeyOrder` implementations), and the shared `varint` and `value` modules;
   2. within `value`, the union, affinity and sqlite3MemCompare.
2. The file layer's side owns:
   1. the `Btree`, in memory and then paged, and the conformance suite;
   2. within `value`, the number conversions (sqlite3AtoF, sqlite3Atoi64, sqlite3DecOrHexToI64, and real-to-text through sqlite3FpDecode).
3. Schema: page 1 holds `sqlite_schema`. The VM reads and writes it as an ordinary table B-tree at root 1. The B-tree knows nothing of SQL.

## The conformance suite

The file layer's side owns one suite of tests against this interface. It runs against the Btree in memory and on a file, and the VM's side adds a case whenever the VM hits an edge. Rules 1 to 13 are its first cases, with one case per savepoint operation. Each point of v5.4 has a case too: rule 1.1 in `caseMoveto` and `caseIndexSeek`, rule 15 in `caseReplace` (tables) and `caseV54` (indexes), and rule 14.3's `eof` and second `closeCursor` and rule 6's `getMeta` range in `caseV54`. v5.5's pager settings are in `caseV55`, in memory and on a file, and in `caseV55Memory`, in memory. v5.6's methods are in `caseV56`, in memory and on a file. Its test keys use a small `UnpackedRecord` and `KeyOrder` of its own, over one-byte "records", so the suite doesn't wait for the record format.

## Order of delivery, so the VM's side is never waiting

1. First, the in-memory `Btree`, with the whole interface and rules 1 to 13, plus the conformance suite.
2. Then the real one, under the same interface: OS layer, pager, rollback journal, table B-trees, index B-trees, overflow, freelist, then WAL. Each step keeps the sqllogictest count at or above the in-memory one.
