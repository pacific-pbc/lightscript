-- A fixture for ci/btree_file_test: a hot journal left by SQLite 3.54.0,
-- written by SQLite itself (a dev-only build, be8d059e9a; never needed by
-- CI):
--   sqlite3 /tmp/hot-1024.db < ci/testdata/files/hot-1024.sql
--   xxd -p /tmp/hot-1024.before.db > ci/testdata/files/hot-1024.before.hex
--   xxd -p /tmp/hot-1024.db > ci/testdata/files/hot-1024.db.hex
--   xxd -p /tmp/hot-1024.db-journal > ci/testdata/files/hot-1024.journal.hex
-- It fills a table and an index, copies the file, then updates every row
-- with a cache of 10 pages, so the pager spills changed pages into the
-- file before any commit, and kills its own process. That leaves the
-- journal hot: synced, with the original of each changed page, over a
-- file that holds 25 of the new pages.
-- SQLite 3.54.0, opening the two, rolls back to hot-1024.before.db byte
-- for byte, and deletes the journal.
PRAGMA page_size=1024;
CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<150)
INSERT INTO t SELECT i, printf('old %04d ', i) || substr(hex(zeroblob(40)), 1, 80) FROM n;
CREATE INDEX tb ON t(b);
.shell cp /tmp/hot-1024.db /tmp/hot-1024.before.db
PRAGMA cache_size=10;
BEGIN;
UPDATE t SET b = printf('new %04d ', a) || substr(hex(zeroblob(40)), 1, 80);
.shell kill -9 $PPID
COMMIT;
