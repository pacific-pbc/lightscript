# lsc/sqlite

SQLite's engine, written in LightScript, with no C: tokenizer, parser,
code generator and planner, a bytecode virtual machine, B-tree, pager,
rollback journal and WAL. It speaks SQLite's SQL dialect and reads and
writes the SQLite 3 file format, so SQLite opens its files and it opens
SQLite's. It was built in its own repository and moved here so that
programs can use it: consumers carry LightScript's lib/, and nothing
else.

## Use

```
import lsc/sqlite/api
import lsc/sqlite/value.{SqlInt}
import lsc/sqlite_disk as disk

fn revisions[fs, random](path: str) waits -> List<int> | api.SqlError:
  mut o = disk.options()
  now o.read_only = true
  opened <= disk.openDatabase(path, o)
  mut db = opened!
  r <= (now db.query("SELECT revision FROM entries WHERE revision > ?", [SqlInt(v: 7)]))!
  await now db.close()
  mut out: List<int> = []
  for row in r.rows:
    now out.push(row.int(0) ?: 0)
  out
```

`api.memory()` is an in-memory database and needs no capability.
[docs/api.md](docs/api.md) has the interface: `exec`, `query`,
`prepare` and `run`, `Rows` and `Row`, `SqlError` with SQLite's result
codes, and what is not built yet.

## Layout

1. `lib/sqlite` (`lsc/sqlite`) is the engine: one package, with one
   module per layer, each in its own directory. A program imports a layer
   as `import lsc/sqlite/tokenize`; inside the package a layer imports
   another by its bare name, `import tokenize`. In the library lsc
   carries, a bare import in a folder of a lib/ package names the
   package's own module, or lib/'s where only that exists, and is an
   error where both exist (compiler/lsc/modules.lsc, `nestedLibImport`),
   so no layer here may share a name with a lib/ package. It is pure: it
   holds no capability, so a program with only in-memory databases grants
   it nothing.
2. `lib/sqlite_disk` (`lsc/sqlite_disk`) opens a database, its journal and
   its -wal file on a real file system, over lsc's `FileHandle`
   ([docs/file-handle.md](../../docs/file-handle.md)). It needs `fs` and
   `random`, which is why it is a package of its own
   ([docs/file-layer.md](docs/file-layer.md), "What the language decides",
   fact 4).
3. `lib/sqlite_registry` (`lsc/sqlite_registry`) is the process's lock
   registry, a service, so that two connections to one file in one
   process exclude each other as two processes do. It needs `task` and
   `clock`.
4. `tests/` is the suite, a package of its own (`tests/main.lsc`). Each
   suite is a module under `tests/` whose `run()` returns `check.Counts`;
   `tests/deps/` holds `check`, the tally and FAIL lines that the suite,
   the disk suite and the xproc wait gate share; the fault-injecting file
   system; the disk suite; and `xpeer`, the sqlite3 peer and group
   watchdog that xproc_test and the xproc wait gate share.
   `tests/testdata/` holds files real SQLite 3.54.0 wrote and the vectors
   it gave, each beside the SQL that made it.
   `xgate/tests/` is the xproc wait gate, a test program of its own so
   that a quarantine row for `lib/sqlite/tests` does not hold its
   failure. An inventory test beside it, which reads the private
   repository's quarantine list and so stays out of the public copy,
   fails unless `lsc test --list lib` lists the gate, itself and
   `lib/sqlite/tests` as tests of their own and no quarantine row names
   the gate or itself.
5. `harness/` holds the tools that are not part of the engine: the
   sqllogictest harness (`slt`), SQLite's Tcl case extractor (`tclx`) and
   timing and oracle helpers (`churn`, `scan`, `writedb`). lsc carries no
   `harness/` or `tests/` folder.
6. `docs/` holds the designs the engine was built to.

## SQLite's release

The engine follows SQLite 3.54.0, of 2026-10-09 (`sqlite.lsc`,
`sqliteVersion`). The same release has two names:

1. Fossil check-in
   `be8d059e9a49089ab2dce5ed26dd87aaf598fdc5fbe0b107c0dd758464bcd5e3`
   (the release's `manifest.uuid`, and `SQLITE_SOURCE_ID` in `sqlite3.h`).
2. Git tag `version-3.54.0` on SQLite's git mirror, commit
   `6932c59ee5c280599dfae9e7b431698a7cab9687`.

The sqllogictest corpus stays out of git; `harness/slt/CORPUS.md` pins it.

## Testing

From the LightScript checkout's root, on Linux:

```
lsc test lib/sqlite
```

It runs every suite, prints one line for each, and exits 1 if anything
fails. It needs no network and no SQLite. The suites read their data by
paths from the checkout's root. The suites on real files work in a
temporary directory that they remove; the two-process suite runs the test
program again as its peer, with `--peer`. The disk suite has no node lane:
node has no byte-range lock, so lsc refuses `FileHandle.lock` in a node
build (docs/upgrading/2026-11.md, item 9).

A real SQLite (the oracle) is for development only. It is never linked,
vendored or shipped. Each suite carries its expected results, worked out
from SQLite's source or recorded from the oracle with the version that
recorded them, so that the tests stand without it.
