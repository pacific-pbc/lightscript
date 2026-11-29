-- A fixture for disk_test: a database and the hot journal SQLite 3.54.0
-- leaves when it dies mid-transaction. Written by a dev-only build
-- (be8d059e9a; never needed by CI):
--   sqlite3 /tmp/hot/hot.db < ci/testdata/files/hot-4096.sql
--   xxd -p /tmp/hot/hot.db > ci/testdata/files/hot-4096.hex
--   xxd -p /tmp/hot/hot.db-journal > ci/testdata/files/hot-4096-journal.hex
-- 400 rows, b 'old ' and a's four digits, c 150 characters of a's three
-- digits, with an index on b. Then, in one transaction, every b becomes
-- 'new ...'. A cache of 2 pages makes the pager spill: it syncs the
-- journal, writes its record count, and writes changed pages into the
-- database file before the commit. The process then kills itself, so the
-- file holds some new pages and the journal is hot. Rolled back, every b
-- is 'old ...' again.
PRAGMA page_size=4096;
CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<400)
INSERT INTO t SELECT i, printf('old %04d', i), substr(replace(hex(zeroblob(100)), '00', printf('%03d', i % 1000)), 1, 150) FROM n;
CREATE INDEX tb ON t(b);
PRAGMA cache_size=2;
BEGIN;
UPDATE t SET b = printf('new %04d', a);
.shell kill -9 $PPID
