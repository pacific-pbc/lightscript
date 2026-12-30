# api: the interface

Status on Oct 11 2026: the first cut is built, over an in-memory
database, on the VM's `vm` seam (`sqlite/vm/vm.lsc`). This file says what
was built and why, and what is left. Tests: `tests/api_test`.

## Use

```
import lsc/sqlite/api
import lsc/sqlite/value.{SqlInt}

fn revisions() waits -> List<int> | api.SqlError:
  mut db <= api.memory()!
  made <= (now db.exec("CREATE TABLE entries(revision INTEGER); INSERT INTO entries VALUES (7), (8), (9)"))!
  r <= (now db.query("SELECT revision FROM entries WHERE revision > ?", [SqlInt(v: 7)]))!
  mut out: List<int> = []
  for row in r.rows:
    now out.push(row.int(0) ?: 0)
  out
```

The parentheses around `now db.query(...)` are needed today: at
lightscript 976e8852 and at main 1f4f7884, `now db.query(...)!` is
refused with `` `now` must mark a method that changes its receiver ``.
So is the binding `made`, since a line that starts with `(` continues
the line above.

## What it holds

It is what `main.c`, `legacy.c` and `vdbeapi.c` put over the VDBE, mapped
onto `vm`: `newDb`, `prepare`, `start`, `step`, `columnNames`,
`paramCount`, `paramName`, `lastInsertRowid`, `totalChanges` and
`autocommit`.

1. `api.memory() -> Database | SqlError`: SQLite's `:memory:`. It needs no
   capability, so the sqllogictest select files run with no `fs`.
2. `api.openOn(main: btree.Btree) -> Database | SqlError`: a connection on
   a Btree the caller opened, with the schema read at once, so a file that
   is not a database fails here. This is how `disk` opens a file (item 12).
   `api.openObserved(main, observer)` is the same with an
   `os.ErrorObserver`, told of each error before its cleanup ("Freezing at
   the first error"); `api.openObservedPager(p, observer)` opens the Btree
   over pager `p` with `btree.openPagedObserved`, so the observer is in
   place before the pager's first lock.
3. `Database`, a connection (`sqlite3*`):
   1. `exec(sql) -> null | SqlError`: `sqlite3_exec` with no callback.
      Each statement in turn, its rows read and dropped, up to the first
      that fails; the ones before it keep their effect. No parameters: a
      parameter in `exec` is NULL, as in `sqlite3_exec`.
   2. `query(sql, params) -> Rows | SqlError`: one statement, run with
      `params`, and its rows. SQL after it other than spaces, comments and
      semicolons is `Misuse`, as Python's `sqlite3` refuses it: several
      statements are `exec`'s. SQL with no statement gives no rows.
   3. `prepare(sql, at) -> Statement | null | SqlError`:
      `sqlite3_prepare_v2` at byte `at`, with `tail` where the next
      statement starts; null when only spaces, comments and semicolons are
      left.
   4. `run(st, params) -> Rows | SqlError`: runs a statement to its end.
      `runPartial(st, params) -> Partial` also keeps the rows a run gave
      before it failed, with the error, as a caller of `sqlite3_step` sees
      them. sqllogictest's driver keeps such rows and reports success
      (`slt_sqlite.c`), so the corpus expects them.
   5. `lastInsertRowid()`, `totalChanges()`, and `inTransaction()`, which
      is `sqlite3_get_autocommit` == 0.
   6. `seed(bytes)` and `setTime(unix_ms)`: the connection's xRandomness
      and xCurrentTimeInt64, set by the caller (Decisions, item 4).
   7. `setProgress(n, p)`: `sqlite3_progress_handler`. `p`, an
      `os.Progress`, is asked every `n` virtual machine ops of each
      statement, at the jumps vdbe.c's `check_for_interrupt` asks (OP_Goto;
      OP_Next, OP_Prev and OP_SorterNext when they jump; OP_VNext) and once
      more at a row or the end. A true from it ends the statement with
      `Interrupt` 9, "interrupted": an interrupted write rolls back the
      whole transaction, as SQLite's does, and an interrupted read leaves
      it. `n` below 1, or null, turns it off. The connection closes a
      handler it replaces and its handler at its close. With no handler, a
      statement pays one test of a local per op. "Bounding a statement",
      below, has the deadline use.
   8. `setLimit(which, n) -> int`: `sqlite3_limit`. Lowers or raises a
      per-connection run-time limit and returns its previous value (`-1` on a
      closed database); a negative `n` queries without changing it. Currently
      `Limit` has `.length` (`SQLITE_LIMIT_LENGTH`), defaulting to and capped
      at `1_000_000_000` (`SQLITE_MAX_LENGTH`), with non-negative values below
      `30` clamped to `30` (`SQLITE_MIN_LENGTH`) as in SQLite 3.54.0. Any string, blob, or encoded record exceeding the limit
      fails with `TooBig` (code 18, `"string or blob too big"`). Changing the
      limit takes effect immediately on subsequent executions of already
      prepared or cached statements.
   9. `close()`: an open transaction rolls back and the Btrees close, as
      `sqlite3_close` does, through `vm.close`. Closing twice does nothing.
      On a closed database, `exec`, `query`, `prepare`, `run` and
      `runPartial` give `Misuse`; `lastInsertRowid()` and
      `totalChanges()` give 0, and `inTransaction()` gives false.
4. `Statement`: one compiled statement, with `sql()` (its text without
   the semicolon that `sqlite3_sql` keeps), `columns()`,
   `paramCount()` and `paramName(i)`. It can run any number of times. If
   the schema changed since it was compiled, it is compiled again as it
   runs, as `sqlite3_prepare_v2`'s statements are (`vm.step`'s
   `Reprepare`), and that run's `Rows.columns` name the new columns. The
   `Statement` itself keeps the program it was prepared with, so its
   `columns()` still names the old ones, and each later run compiles
   again: prepare it again to keep the new program (Not yet, item 5).
5. `Rows`: `columns` (`sqlite3_column_name` each, so an empty result still
   says how many columns it has, which the select files check), `rows`, and
   `changes` (`sqlite3_changes` for the statement).
6. `Row`: `length()`, `value(i)` (the value as stored), `isNull(i)`, and
   one accessor for each of SQLite's column conversions: `int(i)`
   (`sqlite3_column_int64`), `real(i)` (`_double`), `bytes(i)` (`_blob`:
   a number gives its text) and `text(i)` (`_text`, as a `String`). Each
   gives null for NULL, and for a column out of range.
7. `text(i)` reads bytes that are not UTF-8, which a text column of a file
   from elsewhere can hold, as WHATWG's decoder does, each maximal
   ill-formed part as one U+FFFD (`api.textOf`). That is what an application
   sees today through `node:sqlite`. `bytes(i)` gives the bytes as stored.
8. Parameters are a list, `params[0]` for `?1`, of `value`'s five structs.
   `api.text(s)` makes a text value from a `String`. `run` and `query` take
   exactly the statement's `paramCount()`: another count is `Range`, where
   SQLite would leave the missing ones NULL and refuse the extra ones one by
   one; a wrong count is always the caller's mistake.
9. `SqlError` is a union with one kind for each primary result code,
   `Error` (1, and any code it does not know) to `NotADatabase` (26).
   Each kind holds the full code, extended included, and SQLite's message.
   `Constraint` also holds `kind`, the `SQLITE_CONSTRAINT_*` name in lower
   case (`"unique"` for 2067). `api.errorCode(e)` and
   `api.errorMessage(e)` read any kind, since a union has no fields.
   `SQLITE_IOERR` is `IoErr`, because `IoError` is LightScript's own file
   error. `api.errorOf(code, message)` makes the kind for a code, for
   `disk`'s errors.

## Decisions

1. A statement runs to its end inside one call. A `Database` is a value, and
   nothing runs when a value is dropped, so a statement stepped halfway and
   then dropped by its caller would keep its transaction open, and on disk
   its SHARED lock, for the rest of the connection. Running to the end in
   `run` makes that impossible. The cost: a result's rows are all held at
   once. The reads of the application it was first built for are small; a
   streaming form (a generator) waits for a caller that needs one, with a
   rule for one dropped halfway.
2. While a call runs, it moves the `vm.Db` out of the `Database` and puts
   it back, as `vm` does with its own fields, so the connection is never
   copied as it changes.
3. Names follow the naming rule: struct fields are snake_case. The
   sketch's `OpenOptions(readOnly: true, noFollow: true)` is
   `read_only` and `no_follow` here.
4. What SQLite takes from the VFS, the package takes from its caller, as
   it holds no capability:
   1. `Database.seed(bytes)` is xRandomness: random() and randomblob()
      start again from the first 44 bytes, padded with zeros. A new
      `Database` is seeded with zeros, so two of them give the same
      sequence until seeded. `disk.openDatabase[fs, random]` seeds each
      connection from the OS, and `disk.randomSeed[random]()` gives a seed
      for `memory()`, or the IoError of a failed draw (it waits). `.testctrl prng_seed N` is N's 4 bytes,
      little-endian, then zeros (os.c 274, sqlite3OsRandomness).
      `prng_seed 0` differs: SQLite then reads the VFS again (main.c
      4318), and `seed` of 44 zeros here is a key of zeros.
   2. `Database.setTime(unix_ms)` is xCurrentTimeInt64: 'now',
      `CURRENT_TIMESTAMP` and their kin read the time it gave, in
      milliseconds since 1970 (`clock.nowMs()`), until it is set again.
      Before that they are an error, "no clock", where SQLite's give NULL
      when the VFS has no clock: a `DEFAULT CURRENT_TIMESTAMP` would
      store NULL, and the NULL would stay in the file.
      A time at or before the julian epoch, `setTime(-210866760000000)`
      or less, is "no clock" too; SQLite gives NULL for it (date.c,
      setDateTimeToCurrent, `p->iJD>0`).
      SQLite reads the clock once per step, so a caller with `clock` sets
      it before each statement whose time matters.
   3. The local time zone of 'localtime' and 'utc' is UTC.

## Bounding a statement

An in-process statement can't be killed, as a `sqlite3` child can, so a
caller that must give up at a deadline sets a progress handler for it.
This package holds no `clock`, so a task outside it reads the time, as the
busy wait's sleeper does (file-layer.md, "The busy wait"):

1. Make a channel pair, `req` and `reply`, each of capacity 1, and start
   `registry.deadlineLoop(req, reply, deadline_ms)` as a task, in a scope
   that outlives the statements it bounds. `deadline_ms` is a
   `clock.monoMs()` time. The loop answers each ask with stop once the
   clock has reached it.
2. `db.setProgress(n, os.ChannelProgress(req: req, reply: reply) as
   os.Progress)`. Each ask is a channel round trip, so `n` trades its cost
   against how far past the deadline a statement may run: about `n` ops.
3. Run the statements. One the deadline stops gives `Interrupt` 9.
4. `db.setProgress(0, null)` (or `db.close()`) closes the handler, which
   closes `req`; the loop then ends, closes `req` and `reply`, and gives
   its count of asks. Wait for it.

A handler whose channels are closed counts as stop, so one left holding an
ended loop's channels stops every statement at its first ask. A handler with no
task reading `req` waits at its first ask: start the loop first.
lib/sqlite/tests/progress_test has each case but the last, which waits
forever.

## Freezing at the first error

A caller that must keep the database and journal as they were when an
error was found (a ledger that stops at its first error and leaves the
evidence) opens with `api.openObservedPager(p, observer)`, over the
pager it made (`api.openObserved(main, observer)` over a Btree it opened
already). The engine cleans up after an error: it closes cursors, rolls
back the statement or the transaction, plays a journal back, reads the
schema again, ends the read transaction, unlocks and closes the files,
and each of those writes, truncates, syncs or releases them. The
observer (lib/sqlite/os/observer.lsc) is told first:

1. `beforeError(code, phase)` runs, awaited, after the first nonzero
   result code and before any write, truncate, sync, unlock or close it
   sets off, in the vm layer and inside the Btree ("btree"), the pager
   ("pager") and the log ("wal"), from `btree.openPagedObserved`'s first
   lock ("open") on. Errors the engine drops after the open are told
   too, before what follows them, and leave the call that met them a
   success: a failed unlock; the -wal's size or truncate that the log
   ignores (journal_size_limit's cut, the cut after a checkpoint as WAL
   mode ends or the connection closes); page 1 read again after a
   rollback; a pending WAL mode's own read and its end before a
   checkpoint; a failed automatic checkpoint; a rollback or a read
   transaction's end that failed, a ROLLBACK statement's own rollback
   included (as `sqlite3RollbackAll` ignores it); and anything inside a
   close, which returns nothing. `SQLITE_BUSY` is told too, but a lock the busy handler
   waits out is no error: before the unlock that comes before each sleep,
   the handler asks its sleeper for a sleep of 0 ms, and with no handler,
   its timeout spent or that sleep refused, the busy is told before the
   unlock. A sleeper that takes that sleep and then fails the next gives
   up after the unlock (which must come first, for the other connection
   to go on): that busy is told then, before any other file call. A
   close's EXCLUSIVE refused in the log's shared mode is no error and is
   not told.
2. It can't change the error: the engine goes on and returns what it
   would with no observer. To freeze, the caller's own `os.File` layer
   makes every later read, write, truncate and sync do nothing, so the
   cleanup leaves the files alone.
3. One failure can be told more than once, where it is found and as the
   statement ends: keep the first code and phase, which are the first
   error's. The connection and its pager each hold the observer: keep
   its state in a service, as the tests do.
4. An error told during the open fails it, so no connection comes back
   after one, the errors the engine would drop included: the open
   returns the first code told. `btree.openPagedObserved` returns no
   Btree after one either. `openOn` and `memory` have no observer.
5. Not told: errors that set off no cleanup (PRAGMA page_size's ignored
   result, `vacuumInto`'s refusals before it starts, misuse of a closed
   connection); errors of `btree.openPaged` for a Btree opened without
   the observer (`api.openObserved`); and, in the log's shared mode, the
   WAL-index lock releases (`os.Shm`, not the file layer) after an
   error.

lib/sqlite/tests/observer_test freezes a fault disk this way at every
I/O error of an UPDATE and a COMMIT, and at a corrupt page, and checks
the files after the rollback and close are as they were when the
observer was first told. lib/sqlite/tests/observer_order_test traces
every file call and tell: at each injected I/O error of an open, the
statements, a close, a checkpoint and a serialize, at each page found
corrupt, and at each SQLITE_BUSY the busy handler does not wait out, no
write, truncate, sync, unlock or close comes between the error and the
first tell, and the first tell carries the first error's code.

## Files: `disk.open`

1. `lsc/sqlite` is pure: a package's capabilities must be used by every
   program that imports it, so a program with only in-memory databases
   grants it nothing. Opening a file needs `fs`, so it is in the `disk`
   package, which builds the pager and the paged Btree over its `UnixFile`s
   and passes the Btree to `api.openOn`. The `Database` then carries the
   file's authority in its `FileHandle`, and its calls list no capability.
2. `disk.open[fs](path, options) -> api.Database | api.SqlError`.
   `OpenOptions` was designed when LightScript had no field defaults and
   no struct spread, so `disk.options()` gives the defaults and a caller
   sets fields on a `mut` binding:
   `mut o = disk.options()`, then `now o.read_only = true`. A field added
   later breaks no caller.
3. Its fields, each added when the engine can honour it, so that none is
   accepted and ignored: `read_only`, `create` and `no_follow` first
   (`disk.openFiles` has them); then `immutable`; then `defensive`,
   `trusted_schema`, `views` and the limits, which are the engine's
   (the engine's) to honour. `triggers` is built (see "Triggers", below).
4. It lands with the select files on disk, after
   btree-paged and disk merge.

## Triggers

Row triggers fire. A trigger's body is coded where it fires, in line, as
`gen/trigger.lsc` explains; the meaning is SQLite's (trigger.c, and
`lib/sqlite/tests/trigger_test` runs seventy-six scripts (about 1250 statements) against what the
real sqlite3 shell gave for them).

1. What fires: `BEFORE` and `AFTER` triggers on `INSERT`, `UPDATE`,
   `UPDATE OF col, ...` and `DELETE` of a table, `FOR EACH ROW` (the only
   kind, and the default), each with an optional `WHEN`. A table's
   triggers run newest first, as SQLite's list of them does. An `UPDATE
   OF` trigger fires when the `SET` names one of its columns (by name,
   including a column set to its own value), as `checkColumnOverlap`
   does. An `INSERT ... ON CONFLICT DO UPDATE` fires the `BEFORE INSERT`
   triggers, then the `UPDATE` triggers of its one row, and not the
   `AFTER INSERT` ones; `DO NOTHING` fires `BEFORE INSERT` only.
2. What a body may do: `INSERT` (with its `OR` forms and `ON CONFLICT`
   clauses), `UPDATE`, `DELETE` and `SELECT` (its rows dropped), in any
   number. `NEW.x`, `OLD.x`, `NEW.rowid` and `NEW.*` read the row: `NEW`
   in an `INSERT` or `UPDATE` trigger, `OLD` in an `UPDATE` or `DELETE`
   one, as in SQLite; a bare `x` is the table of the statement it is in.
   `NEW` and `OLD` have no affinity, and their columns' collations. In a
   `BEFORE INSERT` trigger `NEW.rowid` is -1 where the rowid is not given
   yet, and `NEW` has the row's defaults, generated columns and
   affinities; `BEFORE UPDATE` sees the new row with its affinities.
   Neither sees the row's constraints, which are checked after.
3. `RAISE(IGNORE)` ends the row the trigger fired for (a `BEFORE` trigger
   skips the row, and every trigger after it); the statement goes on with
   its next row. `RAISE(ABORT | FAIL | ROLLBACK, msg)` ends the statement
   with SQLITE_CONSTRAINT_TRIGGER (1811) and `msg`, the text of a string
   literal or of an expression; it acts as the action it names, as a
   constraint's does. `RAISE` outside a trigger is "RAISE() may only be
   used within a trigger-program".
4. Nesting, and one statement: a body's writes fire the triggers of the
   tables they change, to any depth, with `recursive_triggers` off (the
   engine has no pragma for it): a trigger is not entered again while it
   is running, however it is reached, and the other triggers on its table
   are. `INSERT OR REPLACE` deleting a row fires no delete trigger.
   Everything a statement does, the body's writes included, is that
   statement's: an `ABORT` (a `RAISE`, or a constraint a body's step
   fails) undoes all of them, the rows already done and every trigger's
   writes, and leaves the transaction open; `FAIL` keeps what was done
   before the failing row, the writes of its earlier triggers included;
   `ROLLBACK` ends the transaction. A statement inside `BEGIN` is rolled
   back alone, to the statement journal. A `RAISE(IGNORE)` in a trigger
   that a step of another trigger fires ends that step's row, and the
   other trigger goes on with its next step.
5. The statement's `OR` action, when it has one, replaces the steps' own
   (`INSERT OR REPLACE INTO t` makes each `INSERT OR IGNORE` of a step a
   `REPLACE`), as `codeTriggerProgram` does; `ON CONFLICT DO NOTHING | DO
   UPDATE` in a step is not replaced. An `ON CONFLICT DO UPDATE`'s own
   `UPDATE` runs under `ABORT`.
6. Counts: what a body changes is not in `changes()`, nor sets
   `last_insert_rowid()`, and is in `total_changes()`, as in SQLite. A
   `DELETE` with no `WHERE` on a table with delete triggers deletes row
   by row, not by truncation.
7. A statement compiled before a trigger was made or dropped is compiled
   again when it runs (the schema cookie), and so is one the statement
   cache kept (its stamp moves with the schema).

What is still refused, each with an error and never skipped: `INSTEAD OF`
triggers on views ("INSTEAD OF triggers are not supported yet: name", where
an `INSERT`, `UPDATE` or `DELETE` on the view would fire one), `TEMP`
triggers ("TEMP triggers are not supported yet"), triggers on virtual
tables, and `RETURNING` and `UPDATE ... FROM` in a body (as outside one).
A body is coded in line at each place it fires, so one that fires many
bodies is bounded: past 4000 trigger bodies in one statement, from a
fan-out of nested triggers that SQLite runs, the statement is refused ("too
many trigger bodies in one statement (more than 4000 coded in line)"); and
past 1000 levels, "too many levels of trigger recursion", as SQLite's.

`triggers`, the open option (`disk.OpenOptions.triggers`, false by default;
`Database.setTriggers(on)` for a database of `memory()` or one `openOn`
made, which also start with triggers off), is
SQLITE_DBCONFIG_ENABLE_TRIGGER, but opt-in, unlike SQLite's default: a
trigger planted in a file someone else made must not run on our first write,
so a caller that made its database itself passes `now o.triggers = true`
(or calls `setTriggers(true)`). With it false, no trigger runs
and a write a trigger would fire on (an INSERT ... ON CONFLICT DO UPDATE whose
DO UPDATE would fire an UPDATE trigger included) is refused, as every such write was
before triggers fired, "triggers are not supported yet: name"; a write that
none would fire on, and every read, are not affected, and statements the
cache kept while it was on, and a `Statement` that `prepare` gave, are
compiled again when it runs (as sqlite3_db_config expires prepared
statements as its flags change). So every open is fail-closed
until a caller opts in, and a caller that changes nothing sees no change from
before triggers fired. The engine has no `defensive` or `trusted_schema` open
option yet (`PRAGMA trusted_schema` is a flag nothing reads, as it is in
SQLite for triggers); an untrusted-file mode added later keeps triggers off
whatever the caller asked, unless it says so in its own name.

## The statement cache

`exec` and `query` keep the statements of each SQL text they run, compiled,
as Python's `sqlite3` keeps a cache inside `execute`, so SQL run again is
not parsed or compiled again. Under callgrind on Nov 26, compiling was about
48% of the instructions of a write-heavy service's request commit (a read,
`BEGIN IMMEDIATE`, an `UPDATE`, an audit `INSERT`, `COMMIT`, at
`synchronous=NORMAL`).

1. One entry for each text: its statements in order, each from where the
   one before it ended, and whether they are all of them. `exec` looks the
   text up once a call, and runs each kept statement in turn; `query`
   reads the first. The text after `query`'s statement is parsed only
   when it is compiled, and a text that holds one statement is then kept
   as done, so a hit parses nothing.
2. A kept statement is used only while the connection's
   `vm.compileStamp` is the one it was compiled at. The stamp counts the
   changes of the connection's schema (`vm.setSchema`, on each read of
   the schema, a TEMP schema change and a new schema format) and holds the
   `writable_schema` flag, the one setting `gen` reads. `prepare`,
   `exec`'s and `query`'s runs and `vacuumInto` record it as they put the
   connection back. Otherwise the statement, and those after it in the
   text, are compiled again and kept in their place.
3. A schema another connection changed is seen where it always was: at
   the statement's `OP_Transaction`, whose cookie check reads the new
   schema and compiles that run again (`Reprepare`). The schema read
   moves the stamp, so the next use compiles again and keeps the result.
   A kept statement never runs against a schema it was not compiled for.
4. The cache holds at most 64 texts (`cacheCap`) and at most 128
   statements over all of them (`cacheMaxStatements`). Together they
   bound the memory it holds; without them a program that writes values
   into its SQL, not as parameters, would grow it without end. At a limit,
   the texts used least recently are evicted until the new one fits, and
   an evicted text is compiled again if it runs again. A text over 8 KiB
   (`cacheMaxSql`), such as a long script of INSERTs, a migration or a
   dump, is not kept: `exec` and `query` run it as they did before the
   cache, each statement compiled as it is reached. Past 128 statements,
   `exec` drops the text and the programs it collected, and compiles the
   rest one at a time.
5. `prepare` does not use the cache: its caller keeps the `Statement`.
   `close` drops the cache. `cachedTexts()`, `cachedStatements()` and
   `cacheHits()` say what it holds and how often it hit, for tests and
   measures.

## Not yet

1. `SAVEPOINT`, `RELEASE` and `ROLLBACK TO`: `gen` refuses them ("this
   statement is not supported yet"). `BEGIN`, `COMMIT` and `ROLLBACK` are
   built (`gen/gen.lsc`, `transaction`), and `tests/api_test` has
   transaction cases.
2. Binding parameters by name, from a `Map<String, Value>` through
   `paramName`.
3. A busy handler of the caller's own (`sqlite3_busy_handler`),
   `sqlite3_interrupt`, and `sqlite3_limit` categories beyond `.length`
   (`SQLITE_LIMIT_LENGTH`). `PRAGMA busy_timeout` waits as
   SQLite's default handler does (docs/file-layer.md, "The busy wait").
4. Done: `exec` and `query` keep their compiled statements ("The
   statement cache").
5. A `Statement` that keeps the program a run compiled again, so that
   `columns()` follows a schema change, as `sqlite3_column_name` does,
   and later runs don't compile again. It needs `run(mut st, ...)`.

## The sqllogictest driver

`slt`'s `ours` driver (harness/slt/DESIGN.md, "The engine seam") runs a
`statement` record with `exec`, and a `query` record with
`prepare(sql, 0)` then `runPartial`, so only the first statement runs, as
`sqllogictest.c`'s `sqlite3_prepare_v2` does, and the rows before an error
are kept, as its loop on `SQLITE_ROW` keeps them. It formats each value
from `Row.value(i)` with the column conversions above.
