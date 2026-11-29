# slt – the sqllogictest harness for SQLite in LightScript

Status on Oct 11 2026: the record parser, MD5, the runner, a fake engine, `slt selftest`, `slt count`, `slt parse`, and `slt run` with the `ours` driver are built. The `sqlite3Ref` driver, `--jobs` and `--json` are designed here, not built yet. The harness lives beside the engine (README.md, "Layout", item 5).

## What it is for

1. It gives one number, the sqllogictest pass count, which the merge gate says may only go up. So the count has to be exact, reproducible, and cheap to re-run.
2. It must test itself before our engine exists. It runs the corpus against the real `sqlite3`, and that run must pass every record that applies to SQLite. A record that fails there is a harness bug, or a corpus record listed with its reason.

## The record format it reads

These are the rules of `sqllogictest.c`, which wrote the corpus's expected results.

1. Records are separated by blank lines. A line starting with `#` is a comment, skipped wherever it is, as `sqllogictest.c`'s `nextLine` skips it (line 147): between records, between a `skipif` and its record, inside the SQL, and among the expected values. A line of only spaces is blank.
2. `statement ok` or `statement error`, then the SQL, one or more lines, up to a blank line. `ok` passes if the statement succeeds; `error` passes if it fails, with any message.
3. `query <types> [<sort>] [<label>]`, then the SQL, then `----`, then the expected values, one per line, up to a blank line.
   1. `<types>` has one letter per column: `T` text, `I` integer, `R` real. Any other letter, or no type string, is a script error, and slt refuses the whole file. The reference counts one error and skips just that record, though no type string stops its file (`sqllogictest.c`:578-593). The pinned corpus has neither, so the two never disagree there. A column count that differs from the letter count fails the record.
   2. `<sort>`: `nosort` (the default), `rowsort` (sort rows, comparing their formatted values column by column with byte order), or `valuesort` (sort all values one by one). Any other is a script error here too; the reference counts one error and goes on unsorted (`sqllogictest.c`:639-643). The corpus has none.
   3. `<label>`: every query with the same label in a file must give the same values. The first query with a label sets its hash, the MD5 of its values as `hash-threshold` hashes them, and a later query whose hash differs fails. The label is checked before the values, so a first query whose values are wrong still sets it (`sqllogictest.c`:646-664, and `checkValue` at :273-300). A query that `skipif` or `onlyif` skips still sets or checks its label, from its expected values: the hash its `<n> values hashing to <md5>` line names, or else the MD5 of its lines (:495-525). A query that runs keys on its label's first 20 bytes (:657), so two labels that share them are one. A skipped query keys on its whole label (:519); `checkValue` stores a key to 23 bytes and matches whole keys, so a skipped label of 21 to 23 bytes is a key of its own, and one of 24 bytes or more is never checked. No label in the corpus is longer than 18 bytes. `testdata/labels.test` checks each case against the reference's own count.
   4. With no `----`, the query is expected to return an empty set, as `about.wiki` (157-158) says. The reference's `-verify` does otherwise: it takes the record's last SQL line for an expected value (`sqllogictest.c`:669-690), so it fails such a query whatever it returns. The pinned corpus has none: each of its 7,195,342 `query` records has its `----` before the blank line that ends it (an `awk` pass over the 622 files, Oct 11), so the two never disagree there; `testdata/noresults.test` shows the difference.
4. `hash-threshold <n>`: when a result has more than n values, the expected text is one line, `<count> values hashing to <md5>`. The MD5 is over every value, each followed by `\n`, after sorting. Until a file's first `hash-threshold` record, n is 8, sqllogictest's `DEFAULT_HASH_THRESHOLD` (`sqllogictest.c`:38 and :329); 0 turns hashing off. select1, select4 and select5 have no such record, and their 3,864 hashed results depend on that default (`testdata/hash9.test`).
5. `skipif <db>` and `onlyif <db>` come before a record. This engine is `sqlite`, as the corpus's results came from SQLite. The name matches in any case, as the reference's `stricmp` does (`sqllogictest.c`:482).
6. `halt` ends the file. The corpus uses it as `onlyif mssql` then `halt`.

## Formatting a value

The same as `sqllogictest.c`'s SQLite driver. Doing exactly the same keeps "pass" meaning the same as upstream's.

1. NULL is `NULL`, whatever the letter.
2. `T` is `column_text`, read as a C string, so it ends at its first zero byte: `x'610062'` is `a`. The empty string, and one that starts with a zero byte, is `(empty)`, and each byte below `' '` or above `'~'` becomes `@`. A REAL's text is `%!.*g` at `db->nFpDigit` digits, 17 by default at 3.54.0 (`main.c`:3474, `vdbemem.c`:129-130): `1.0/3` is `0.33333333333333332`.
3. `I` is `%d` of `sqlite3_column_int` (`slt_sqlite.c`:271-272), a 32-bit value: the 64-bit integer cut to its low 32 bits, so `SELECT 3000000000` gives `-1294967296`. A REAL first truncates toward zero, saturating at 64 bits; TEXT and BLOB take their integer prefix. The corpus answers were made this way, so the driver must do the same.
4. `R` is `%.3f` of `column_double`, as SQLite's printf rounds it.

## The engine seam

`sqllogictest.c` formats inside each engine driver, because only the engine knows the value's storage class. slt does the same:

```
interface Engine:
  fn name(self) -> String
  fn statement(mut self, sql: String) -> null | SqlFailure
  fn query(mut self, sql: String, types: String) -> Rows | SqlFailure

struct Rows:
  ncols: int              // sqlite3_column_count
  values: List<String>    // formatted, row-major
```

A query's result carries its column count, the statement's `sqlite3_column_count`, for an empty result too. The harness checks it against the type string before any row, as `slt_sqlite.c`:244-247 does, so `query II` over a one-column query fails even when no row comes back.

1. `ours` (`harness/slt/lib/ours`): our engine, in process, through `sqlite/api` (`docs/api.md`), on a fresh `api.memory()` for each file. It runs as `slt_sqlite.c` does. A statement record goes through `exec`, which is `sqlite3_exec`. A query record goes through `prepare(sql, 0)`, so only its first statement runs, and a column count other than the type string's fails before any row. Nothing is bound, so a parameter is NULL. A run that fails partway keeps the rows before the error and passes (`runPartial`), as `slt_sqlite.c`'s loop on `SQLITE_ROW` does. `testdata/ours.test` checks each of these rules once, and the selftest runs it.
2. `sqlite3Ref`: the real `sqlite3` of the pinned release, 3.54.0 (README.md, "SQLite's release"), one process per test file, on `:memory:`, talking over pipes. It is for development only, and never needed by CI.
   1. A query runs in `.mode quote`, which gives each value's type at full precision: `NULL`, `12`, `0.100000000000000005`, `1.0e+20`, `Inf`, `'it''s'`, `X'00ff'`.
   2. When a `T` column holds a REAL, the query runs again in `.mode list`, which prints `column_text` (`%!.*g`, 17 digits at 3.54.0) exactly. sqllogictest's queries have no side effects, so a second run is safe.
   3. After each record, `.print @@END <n>@@` marks the end of its output. stderr goes to a file, and the file grows only when that record errs.
   4. A read that waits past a timeout (an unterminated literal swallows the sentinel) kills the process and starts a new one. That record fails, and later records in the same file fail too, which the report shows.

## Counting

1. A record counts if it applies to `sqlite` after `skipif`/`onlyif`, and it comes before any `halt`. It passes or fails; there is no partial credit. A skipped query whose expected values disagree with its label's hash also fails, and adds one to its file's total, as the reference counts an error for it. That never happens on the pinned corpus: the reference's `-verify` over all 622 files gives 0 errors in 5,939,879 tests, with 1,480,844 skipped, and no label errors (Oct 11, `--connection :memory:`).
2. The pass count is the number of counted records that pass, over the whole pinned corpus. The report also gives the total, per directory and per file.
3. Files run in byte order of their path. Each file gets a fresh database. Output depends only on the corpus commit, the engine and the harness, never on time or on how many jobs run.
4. `--jobs N` runs files in parallel, and the merge is in path order.

## The parse mode

```
slt parse <file or dir>...
```

Every SQL text a run would execute goes through the engine's parser, with no engine. The texts are the counted ones (Counting, item 1). Each goes to the engine's `checkSql` (`sqlite/parse/equal.lsc`): it must parse, and the tree printed and parsed again must be the same tree.

1. A text the parser refuses, in a `statement error` record, is `refused_expected`: SQLite refuses it too, and the record wants an error. Refused anywhere else is `refused`, and a failed round trip is `round_trip`. Both are failures.
2. Stdout is one line per file, `path texts parsed refused_expected refused round_trip`, tab-separated, then the total; it depends only on the files and the parser. Each failure goes to stderr as `path:line: message`, with the record's first line, up to 20 per file.
3. The exit status is 0 when nothing fails, else 1.
4. The selftest checks the mode with a fake parser check, over `testdata/parse.test`: each outcome once, and a skipped text and one after a halt that must not be checked.
5. Over the pinned corpus (`corpus-parse.tsv`): 5,939,879 texts, the same as `slt count`'s counted, file by file; all parse and round-trip but one, `count(DISTINCT *)` in a `statement error` record, which SQLite refuses too. No failures. It takes about 8.5 minutes on a build host.

## Command

```
slt run [--engine sqlite3|ours] [--jobs N] [--fail-limit N] [--json <out>] <file or dir>...
```

1. It prints one line per file (`<path>: pass P fail F of T`), then the first failures with the file, the line, the SQL, and the expected and actual values, then the total line, `pass P of T`.
2. `--json` writes the same counts for the gate to compare.
3. Built so far: `--engine ours`, the default and the only engine yet, and `--fail-limit N`, 10 unless given. Any other word that starts with `-` is an option this does not have, and a usage error: `--jobs`, `-j` and `--json` until they are built. A path that starts with `-` is given as `./-name`. The exit status is 0 when every counted record passes, 1 when any fails or a file can't be read or parsed, and 2 for a usage error.

## Results

On Oct 11, with the engine and the api as they stood then, native, on a build host, `slt run` on the select files, each on a fresh in-memory database, passes every record:

| File | Records | Pass | Time | 3.54.0's sqllogictest |
| --- | --- | --- | --- | --- |
| `select1.test` | 1,031 | 1,031 | 1.3 s | 0.06 s |
| `select2.test` | 1,031 | 1,031 | 1.1 s | 0.05 s |
| `select3.test` | 3,351 | 3,351 | 3.5 s | 0.21 s |
| `select4.test` | 3,857 | 3,857 | 161.0 s | 3.18 s |
| `select5.test` | 1,436 | 1,436 | 19.4 s | 0.50 s |

The last column is sqllogictest itself, built from the corpus's `src/` with `gcc -O2` on SQLite 3.54.0's `sqlite3.c` (dev only, never in CI), run with `--verify --connection :memory:`: 0 errors in each file, over the same record counts. The times are wall-clock, one run each: a first comparison, not the published figures.

## Open

1. Whether our engine runs `:memory:` or a temp file. I propose both: `:memory:` for the count, and a file run so the pager and B-tree are exercised too.
2. Whether `sqlite3Ref` is still needed. sqllogictest itself, built from the pinned corpus's `src/` on 3.54.0's `sqlite3.c`, is the reference with no translation at all: it is how `testdata/ours.test` was checked, and how the table above was timed. It is a C build, dev only, as the oracle is. I propose keeping it as the reference, and building `sqlite3Ref` only if a C build is ever unwelcome.
