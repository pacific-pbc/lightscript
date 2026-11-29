-- A fixture for ci/vacuum_test, written by the SQLite 3.54.0 shell, built
-- from sqlite-autoconf-3540000 (fossil be8d059e9a; dev-only, never needed
-- by CI), with its defaults otherwise: encoding UTF-8, auto_vacuum 0
-- (none), journal_mode delete. page_size is the first line below.
--   sqlite3 /tmp/v.db < ci/testdata/files/vacuum-1024.sql
--   xxd -p /tmp/v.db > ci/testdata/files/vacuum-1024.before.hex
--   sqlite3 /tmp/v.db "VACUUM INTO '/tmp/vi.db'"
--   sqlite3 /tmp/v.db VACUUM
--   xxd -p /tmp/vi.db > ci/testdata/files/vacuum-into-1024.hex
--   xxd -p /tmp/v.db > ci/testdata/files/vacuum-1024.hex
-- The test runs each line below that is not a comment as one statement,
-- in a file database of its own, compares the file with the first hex,
-- then runs the same VACUUM INTO and VACUUM.
-- Three tables and three indexes (one NOCASE and DESC, one UNIQUE), then a
-- view, a trigger and an empty table after them in sqlite_schema; 192 rows
-- in t1, three of them on overflow pages, and a third of each table
-- deleted. t2 has no INTEGER PRIMARY KEY and no index, so VACUUM numbers
-- its rows anew and VACUUM INTO keeps their rowids. t3.q has no type: a
-- REAL column's records differ from 3.54.0's here before any VACUUM.
PRAGMA page_size=1024;
BEGIN;
PRAGMA user_version=7;
PRAGMA application_id=1234;
CREATE TABLE t1(a INTEGER PRIMARY KEY, b TEXT, c);
CREATE TABLE t2(x, y);
CREATE TABLE t3(p TEXT, q, r);
CREATE INDEX t1b ON t1(b);
CREATE INDEX t3p ON t3(p COLLATE NOCASE, q DESC);
CREATE UNIQUE INDEX t3r ON t3(r);
INSERT INTO t1 VALUES(1, 'alpha', NULL), (2, 'Bravo', 2.5), (3, 'charlie', x'00ff');
INSERT INTO t1(b, c) SELECT b || a, a * 3 FROM t1;
INSERT INTO t1(b, c) SELECT b || '-' || a, c FROM t1;
INSERT INTO t1(b, c) SELECT b || '.' || a, c FROM t1;
INSERT INTO t1(b, c) SELECT b || a, a FROM t1;
INSERT INTO t1(b, c) SELECT a || b, c FROM t1;
INSERT INTO t1(b, c) SELECT b || '+', a * 1.5 FROM t1;
UPDATE t1 SET c = b || b || b || b || b || b || b || b WHERE a % 5 = 1;
UPDATE t1 SET c = c || c || c || c || c || c || c || c WHERE a % 25 = 1;
UPDATE t1 SET c = c || c || c || c WHERE a % 50 = 1;
INSERT INTO t2 SELECT a, b FROM t1;
INSERT INTO t3 SELECT b, a / 4.0, a FROM t1;
DELETE FROM t1 WHERE a % 3 = 0;
DELETE FROM t2 WHERE x % 2 = 0;
DELETE FROM t3 WHERE r % 5 = 0;
CREATE VIEW v1 AS SELECT a, b FROM t1;
CREATE TRIGGER tr1 AFTER INSERT ON t2 BEGIN SELECT 1; END;
CREATE TABLE t4(z);
COMMIT;
