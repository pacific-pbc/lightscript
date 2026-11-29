# tclx: SQLite's Tcl test cases, as data

`tclx` reads SQLite's Tcl test files (`test/*.test`) and writes the cases that are SQL with a literal expected result into a plain data file, together with the database state each case runs against. The Tcl is never run. A LightScript runner checks the data file later, against our engine. How many cases it extracts is counted in "The count" below.

```
tclx extract <test dir> <cases out> <counts out>   # the data file and the counts
tclx survey <file or dir>...                       # top-level command names, by count
tclx selftest [<testdata dir>]                     # tclx's own tests
```

Build it with `lsc build tclx -o bin/tclx`. The command is `harness/tclx/main.lsc`. The Tcl reader, the extractor and the selftest are the package in `harness/tclx/lib` (`lsc/sqlite_tclx_lib`), which needs only `log` and `fs.read`, so that `lsc test lib/sqlite` can depend on it. A run over SQLite 3.54.0's 1,196 test files takes about 15 s native on a build host, with a peak of about 40 MB, inside the default memory limit.

## Where the cases come from

The source is SQLite 3.54.0's `test/` directory: release tag `version-3.54.0`, fossil check-in be8d059e9a, git commit 6932c59ee5. That is 1,196 `.test` files. They are in the source archive https://www.sqlite.org/2026/sqlite-src-3540000.zip, 14,881,448 bytes, SHA3-256 `a5c29342ca185abcda332448fbb27c536661245be27e20199b46c49099b0e15e`. SQLite, its tests included, is public domain (`LICENSE.md` in the archive). SQLite's testing.html cites 1,390 files and 51,445 cases. Those counts include files outside `test/`; with `ext/`, the release has 1,537 `.test` files. tclx reads `test/` only.

## What a case is

tester.tcl defines three commands, and each of their uses is one case:

1. `do_execsql_test ?-db DB? name sql ?result?` runs `execsql {sql}` and compares the result with `[list {*}$result]`.
2. `do_catchsql_test name sql result` runs `catchsql {sql}`, whose result is `{0 values}` or `{1 message}`, and compares it with `result` as written.
3. `do_test name body result` runs `body` as Tcl and compares its result with `result`.

tester.tcl's `do_test` treats an expected value of the form `/RE/`, `~/RE/`, `#/range/`, `*GLOB*` or `~*GLOB*` as a pattern. Otherwise it compares strings, and if they differ it falls back to `fpnum_compare` (`src/test1.c`), which forgives small differences in how reals are written. The runner does the same.

`integrity_check name` is tester.tcl's `do_test name {execsql {PRAGMA integrity_check}} {ok}` under `ifcapable integrityck`, so it is extracted as that case.

## What is extracted

A case is extracted when all of these hold:

1. **Its SQL is literal.** It is braced, or quoted with nothing to substitute except variables that were set to a literal at the file's top level (`set long {...}`, then `execsql "...$long..."`). A variable set inside an `ifcapable` body keeps its value only to the end of that body, since outside it the value depends on the build (securedel.test's `DEFAULT_SECDEL`). Backslash escapes are Tcl's: `\xHH` and `\ooo` are characters (U+0000 to U+00FF), not bytes, so `\x80` is written in UTF-8 as c2 80, as Tcl 8.6 writes it. Nor does it bind a Tcl variable: tclsqlite's `eval` binds each `$name`, `:name` and `@name` parameter to the Tcl variable of that name, or to NULL if there is none (`src/tclsqlite.c`:1490-1493), so `SELECT instr($longstr,'X')` (instr-1.46) runs the variable's value. A parameter is found as SQLite's tokenizer reads one (`TK_VARIABLE`), Tcl's `$a::b` and `$a(b)` included; a `$` in a string, a quoted name, a comment or a name (`a$b`) is not one. tclsqlite binds no `?`, `?NNN` or `#name`, so those are NULL, and the SQL is literal.
2. **Its expected result is literal**, in the same sense, and is not a pattern.
3. **A `do_test` body is only SQL on `db`.** That means `execsql SQL ?db?`, `catchsql SQL ?db?` and `db eval SQL`, plus `db close` and `sqlite3 db test.db`. The last SQL step gives the result, and the steps before it become setup records. A setup step whose SQL uses a SQL function written in Tcl makes the state unknown (rule 5), so the case after it is not extracted (tkt3718-1.2). So does a setup step whose SQL binds a Tcl variable (rule 1) and could write; one that only reads is left out.
4. **The database state before it is known** (next section).
5. **Its SQL uses no SQL function or collation that the file defines in Tcl** (`db func`, `db collate`).
6. **Neither its SQL nor its expected result holds an email address**: a name, `@`, and a domain whose last label is two letters or more. An address is a person's data, which stays out of the data file. fts3ac.test's corpus is a real mailbox, and autoindex1.test:438 names an account. A setup step that holds one is left out too; if its SQL could write, the state is unknown after it, so fts3ac.test gives no case and autoindex1.test loses three.

A case under `ifcapable` carries its condition. `ifcapable !x {finish_test; return}` makes the rest of the file need `x`.

## The database state

tester.tcl starts each file with an empty `test.db` open as `db`, and `reset_db` returns to that. tclx follows each top-level command in order:

1. **Setup.** A top-level `execsql`, `catchsql` or `db eval` with literal SQL becomes a setup record. So does the SQL of a case it skips only because the result is a pattern or is not literal. SQL that binds a Tcl variable (rule 1) makes the state unknown if it could write (zipfile.test's `UPDATE zz SET mode=$modes`, reason `SQL binds $modes`), and is left out if it only reads.
2. **Reset, reopen and open.** These hold at the top level. The reopen holds inside a `do_test` body too (enc2-7.1), whose body may hold only SQL steps, `db close` and `sqlite3 db test.db`; there, `reset_db`, the `forcedelete` reset and an `open` make the state unknown instead:
   - `reset_db` and `do_not_use_codec` reset the database. So does `forcedelete test.db` while `db` is closed, followed by `sqlite3 db test.db`.
   - `db close` followed by `sqlite3 db test.db` reopens the same file.
   - `sqlite3 db ""` and `sqlite3 db :memory:` open a new, empty database that is not test.db, and leave test.db as it is (an `open` record). triggerupfrom-2.4 attaches test.db after one and needs its old contents.
3. **Other files.** A reset deletes test.db alone, as reset_db does, so the other files a file uses (`test.db2`, `test2.db`...) keep what was written to them:
   - What setup records write to them, the runner writes too.
   - What Tcl writes while the state is unknown, it doesn't. From the first `taint` on, every other file is unknown until a `forcedelete` deletes it. A `forcedelete` of a file other than test.db is a `delete` record, at the top level even under a taint (pragma4-4.2.1, e_resolve-6.1), if the name is plain: letters, digits, `.`, `_` and `-`, after an optional `./`, and not starting with `-`. Any other name makes the state unknown (vacuum.test's `:memory:` and `a'z.db`). Under a taint, any other command makes every file unknown again.
   - SQL that attaches an unknown file makes the state unknown (attach2-2.1), and a case with such SQL is not extracted. So does reopening, or attaching, test.db after an `open` ended a taint.
   - A case whose SQL does `VACUUM INTO` an unknown file is not extracted, as its result depends on whether the file is there ("output file already exists"), and such setup SQL is left out. Alone it changes no connection, so the state stays known. Beside other SQL, which runs whatever VACUUM INTO gives, it makes the state unknown. The file is named only by a string that ends the statement; any other target (`'test' || '.db3'`, a subquery) is an unknown file.
4. **Connection settings the runner can make too.** These are recorded, not tainting:
   - `db nullvalue X`;
   - `sqlite3_db_config db OP V` (except `RESET_DB`);
   - `optimization_control db OPT V`;
   - `load_static_extension db NAME`, also when it is the condition of an `if` that is assumed not taken: `if {[catch {load_static_extension db decimal} e]} {finish_test; return}`.
5. **Tcl functions and collations.** `db func NAME` and `db collate NAME` make SQL that uses NAME not extracted, and a setup step that uses it makes the state unknown. A use is:
   - NAME as a word, or quoted (`COLLATE "reverse sort"`);
   - NAME's text anywhere in the SQL, when NAME is not an identifier, such as an operator that `db func ->` replaces (func-36.100);
   - a function or collation list (`pragma_function_list`, pragma5-1.2).

   An fts4 table names functions in its `compress=` and `uncompress=` options, and calls them on every write without the SQL naming them. Registering one of those later makes the state unknown (fts3comp1-4.1).
6. **Any other command** goes through the effects check (`lib/effects/`), which looks at everything the command would run, without running it:
   1. **SQL.** The SQL it hands to SQLite writes if it has INSERT, UPDATE, DELETE, REPLACE (not `replace(...)`), CREATE, DROP, ALTER, ATTACH, DETACH, VACUUM, REINDEX, ANALYZE, BEGIN, COMMIT, ROLLBACK, SAVEPOINT or RELEASE. A PRAGMA writes if it has `=`, an argument it doesn't only read with, or is OPTIMIZE, SHRINK_MEMORY, WAL_CHECKPOINT or INCREMENTAL_VACUUM. A call of `fts3_tokenizer(...)`, which registers a tokenizer, or `load_extension(...)` changes the state too (fts3atoken2-1.2.4).
   2. **Known commands.** It knows the commands that change the file, the connection or the library: `forcedelete`, `file delete`, `db close`, `db func`, `db2 backup`, `sqlite3 db ...`, `faultsim_*`, `sqlite3_db_config`, `testvfs`, `register_*` and the others in `stateCommand`. They include the C test commands that register a collation, a function or a module, change a setting, or write through a connection of their own: `add_test_collate`, `install_fts3_rank_function`, `sqlite3_drop_modules`, `sqlite3_autovacuum_pages`, `sqlite3demo_superlock`, `dbconfig_maindbname_icecube`, `sqlite3_test_control_*` and `thread_*`. They also include a `set` of a C-linked variable that changes what SQLite does, such as `sqlite_fts3_enable_parentheses` (fts3expr-4.2.1), to anything but 0.
   3. **Procs.** It follows the procs the command calls, from the test file and from every helper `test/*.tcl` file, with tester.tcl's last. Literal arguments are bound to the procs' parameters.
   4. **Control commands.** It follows Tcl's control commands (`if`, `while`, `for`, `foreach`, `catch`, `eval`, `uplevel`), and command substitutions. `uplevel` and `eval` join their arguments, so `uplevel [list do_test $tn ...]` runs that `do_test` (e_changes-3.1.4). A `do_test` body is read as a script when it is braced, when it is quoted and every variable in it is known, or when `subst -nocommands` makes it (do_realnum_test, tkt3838-1.2).

   If the command could change the state, the state becomes unknown, and the data file gets a `taint` record naming why. Cases are counted, not extracted, until the next reset or `open`.
7. **Changes a reset keeps.** reset_db keeps some changes, because they belong to the process, not to the connection. After a reset, the state stays unknown while one of these holds, and the data file has a `taint` record right after the `reset`:
   - a VFS made the default (`testvfs tv -default 1`), until `tv delete` (sort5-1.0);
   - a fault callback (`sqlite3_test_control_fault_install proc`), until the command runs alone (walrestart-1.2);
   - a moved pending byte (`sqlite3_test_control_pending_byte V`), until it is set back to tester.tcl's 0x0010000, or to a variable that saved it while it was there (`set old [sqlite3_test_control_pending_byte V]`, then `sqlite3_test_control_pending_byte $old`, wal.test);
   - a C-linked variable set at the top level, until it is set to 0, or back to a value saved before it changed (`set saved $sqlite_fts3_enable_parentheses`, then `set sqlite_fts3_enable_parentheses $saved`).

   These are found in the command, in what it runs, and in the procs it calls that make one, directly or through other procs, up to four deep. A longer chain counts as a change a reset keeps, which nothing ends.
8. **Variables.** After Tcl logic, every known variable that its text (or a proc it calls) names other than as `$name` is forgotten.

### Assumptions, checked by running the cases against real SQLite

A replay of the data file on the 3.54.0 CLI checked these. It found 79 cases that state tracking got wrong. Rules 2, 3 and 5 to 7 above, and assumption 2 below, now cover all of them.

1. A command that is neither a proc nor a known state command changes nothing. That includes most C test commands, such as `sqlite3_mprintf_double`.
2. An `if` whose every branch only runs `finish_test`, `return` and `puts` is not taken. These guard unusual builds and permutations, and the cases are a plain run's (159 such commands). Its conditions still run, and go through the effects check (dbdata.test's `load_extension`).
3. `wal_set_journal_mode` and `wal_check_journal_mode` do nothing. They act only under the `wal` permutation.
4. Apart from rule 7's, a process-wide change (`sqlite3_config`, `sqlite3_soft_heap_limit`, `sqlite3_shutdown`...) makes the state unknown until the next reset or `open`, and no longer after it. The files that make one set things back before they reset.

### Known gaps

A later replay found no case that one of these put on a wrong state, but another release could have one:

1. `delete`, `open`, `reset` and `reopen` records carry no needs field, so one inside an `ifcapable` body runs on every build. In that replay, 15 `delete` and 7 `open` records were inside one.
2. Backup and restore make the state unknown only through `db` and `db<digits>`: `sqlite3 src test.db5`, then `src backup test.db`, writes test.db with no taint.
3. Tcl's own file commands, such as `open test.db3 w`, are not state commands (assumption 1), so a file they write stays known.

### What the expected results assume

The expected results are testfixture's, from a build with SQLITE_TEST. A runner on a plain build has to emulate these, or skip the cases that depend on them. The replay found 81 such cases.

1. **SQL functions** that testfixture registers through `sqlite3_auto_extension`: `randstr`, `test_eval`, `test_error`, `test_getsubtype`/`test_setsubtype` and `md5sum`.
2. **SQLITE_TEST or SQLITE_DEBUG features:**
   - fts3's `nodesize=`;
   - `PRAGMA lock_status`;
   - the `fts4term` virtual table;
   - `carray`, which testfixture has built in.
3. **1024-byte pages** by default (DEFAULT_PAGE_SIZE), for temp databases as well as main.
4. **The pending byte at 0x10000** (tester.tcl), which adds a page to a database larger than 64 KiB.

## The data file

The data file has one record per line. Fields are tab-separated, and in each field `\\`, `\t`, `\n`, `\r`, `\f` and `\v` stand for themselves (`lib/tsv/`). The first field is the record kind:

| Record | Fields | Meaning |
|---|---|---|
| `tclx` | version, comment | the first line |
| `file` | name | a test file begins, in an empty directory: an empty `test.db`, open as `db` |
| `reset` | line | delete `test.db`, `test.db-journal` and `test.db-wal`, as reset_db does, and open a new, empty `test.db`; other files stay |
| `reopen` | line | close `db` and open `test.db` again |
| `open` | line, name | close `db` and open `name` (`""` or `:memory:`), a new, empty database; `test.db` stays as it is |
| `delete` | line, file | delete the file, if it is there, in the case directory only; run it even after a `taint`. The name is plain (rule 3). Delete it with no shell, or after `--` (`rm -f -- NAME`) |
| `sql` | line, needs, SQL | run it; it must succeed |
| `try` | line, needs, SQL | run it; an error is ignored |
| `case` | line, needs, name, mode, SQL, expected | run the SQL as `execsql` or `catchsql` (mode), and compare with `expected` as do_test does |
| `nullvalue` | line, text | NULL is now written as `text` |
| `config` | line, option, value | `sqlite3_db_config`, without the `SQLITE_DBCONFIG_` prefix |
| `optimization` | line, name, on | `optimization_control` |
| `load` | line, extension | `load_static_extension` |
| `taint` | line, reason | the state is unknown from here to the next `reset` or `open`; one can follow either straight away (rule 7) |

How the fields read:

1. **needs** is a Tcl list of `ifcapable` conditions, all of which must hold. An empty field means none.
2. **expected** is exactly the string Tcl compares against.
3. **The result** the runner builds is the Tcl list of the values the SQL returns, each written as tclsqlite writes it: integers in decimal, reals as Tcl writes doubles, text as is, blobs as bytes, and NULL as the null value. `catchsql` wraps it as `{0 values}`, or gives `{1 message}`. List quoting is Tcl 8.6's (`tcl.listString`), which `testdata/list-vectors.tsv` checks against Tcl itself.
4. **Connection settings** (`nullvalue`, `config`, `optimization`, `load`) belong to the connection open when they are read, and end with it. A `reset`, `reopen` or `open` opens a new connection without them, as `reset_db` and `sqlite3 db ...` do in Tcl: NULL is written as the empty string again, each option and optimization is back to its default, and no extension is loaded.

## The count

`counts-3.54.0.tsv` holds the counts, as `file <TAB> command <TAB> outcome <TAB> count`. Each line is a record, escaped as in the data file, so an outcome that quotes Tcl over several lines is still one line, its newlines written as `\n`. `total` lines come first, then each file's. They cover every `do_execsql_test`, `do_catchsql_test` and `do_test` command found at any depth: inside procs and loops, inside command substitutions (`[time {...}]`, `eval [string map {...} {...}]`), and as `[list do_test ...]`, which `uplevel` runs. A command in a loop is counted once. A case in a quoted string that is evaluated later is not counted (malloc3.test:213, `TEST $id "do_test ..."`).

At 3.54.0 there are 47,000 case commands: the 46,922 that a grep for the three names at command position finds, and 78 `[list do_test ...]` forms. 22,860 are extracted (48.6%). The other 24,140 are not, for these reasons:

| Reason | Cases |
|---|---|
| a `do_test` body that is Tcl, not only SQL | 11,160 |
| after a Tcl command that could change the state, before the next reset or `open` | 8,481 |
| inside a loop, an `if` or another Tcl command | 3,616 |
| inside a proc | 287 |
| the expected result is a pattern | 272 |
| the expected result is not literal | 91 |
| uses a SQL function or collation written in Tcl | 74 |
| the SQL binds a Tcl variable | 47 |
| dead code (`if 0`) | 41 |
| on another connection (`-db db2`) | 37 |
| after a top-level `return` | 21 |
| the SQL is not literal | 8 |
| attaches a file that Tcl may have changed ("The database state", rule 3) | 2 |
| on a closed `db`, or arguments not literal | 2 |
| holds an email address ("What is extracted", rule 6) | 1 |

`integrity_check` is not one of the three commands, so its 170 uses are counted apart: 38 are extracted, and 132 come after a state change.

Five generated files give 9,082 of the extracted cases (39.7%), every case they have: boundary2 (3,021), randexpr1 (2,600), boundary3 (1,896), boundary1 (1,511) and boundary4 (54). Each is a script's output: many small queries of one form. The other 1,191 files give 13,778 of their 37,918 cases (36.3%), from 755 files. Of those, the `e_*` files, which check the documentation's testable statements, give 73.

The `state change` lines in the counts say which command made the state unknown, and how many cases each one cost. They are the list to work through when more cases are wanted.

## Tests

`tclx selftest` checks two things:

1. The Tcl list form, against 46 vectors written by Tcl 8.6.14 itself (`testdata/list-vectors.tsv`, made from `list-inputs.txt`; tclsh is a development tool, never needed to build or test).
2. The extractor, over `testdata/extract.test`, a made-up file with one example of each rule, against `testdata/extract.want`.

`lsc test lib/sqlite` runs both as its `tclx` suite, from the repository's root. Each vector and each line of `extract.want` is one case, 247 in all.

Four deliberate breakages all fail it: state tracking off, list canonicalization off, pattern detection off, and the count of cases nested in Tcl off. Cases fx-6.1 to fx-7.2 cover the bugs that a first review found, fx-8.1 to fx-9.3 those that a second review found, fx-10.1 to fx-10.27 the state tracking that the replay found wrong, one example of each fix, fx-11.1 to fx-11.4 rule 6, fx-11.5 to fx-11.7 the plain names of `delete` records, fx-12.1 to fx-12.10 three findings of the later replay, fx-12.11 and fx-12.12 VACUUM INTO beside other SQL, and fx-12.13 to fx-12.21 the findings of a further review: VACUUM INTO in a bare `catchsql` (12.13), saves that Tcl logic writes (12.14 and 12.15), a proc chain past the walk's cap of four (12.16 to 12.19), a VACUUM INTO target that is not a string alone (12.20), and a name that starts with `-` (12.21). The selftest fails with the code from before each fix (76 lines of extract.want for fx-10).

## To do

1. The runner: run the data file against an engine, and against real SQLite 3.54.0 (development only) to check the extraction and the assumptions above.
2. Port by hand the cases behind the largest `state change` reasons that cover what the application it was built for needs.
