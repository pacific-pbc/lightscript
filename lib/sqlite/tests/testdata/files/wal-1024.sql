-- A fixture for ci/wal_test: a database in WAL mode and the log that
-- SQLite 3.54.0 left beside it, with no checkpoint, written by SQLite
-- itself (a dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 .drafts/walfx/wal-1024.db < ci/testdata/files/wal-1024.sql
--   xxd -p .drafts/walfx/wal-1024.db > ci/testdata/files/wal-1024.db.hex
--   xxd -p .drafts/walfx/wal-1024.db-wal > ci/testdata/files/wal-1024.wal.hex
-- Then, on copies of the two, `PRAGMA wal_checkpoint(TRUNCATE);` gives
-- the checkpointed database:
--   xxd -p .drafts/walfx/ckpt.db > ci/testdata/files/wal-1024.ckpt.hex
-- The log holds 28 frames and five commits, at frames 2, 7, 12, 20 and 28;
-- later commits rewrite pages that earlier ones wrote, so several frames
-- hold the same page. The database file holds only page 1, as
-- `journal_mode=WAL` left it. Real SQLite gives `0|0|0` for the
-- checkpoint, and then `ok` and `32|640|1128` for
--   PRAGMA integrity_check;
--   SELECT count(*), sum(a), sum(length(b)) FROM t;
-- The -shm that real SQLite builds from the log by recovery, on copies of
-- the two with no -shm beside them, and that it keeps at the close:
--   printf '.dbconfig no_ckpt_on_close on\nSELECT count(*) FROM t;\n' |
--     sqlite3 .drafts/shmfx1/w.db
--   xxd -p .drafts/shmfx1/w.db-shm > ci/testdata/files/wal-1024.shm.hex
-- It is one 32 KiB block: the header, mxFrame 28 and nPage 9, read mark 1
-- at 28 and nBackfillAttempted 28, then the page numbers and hash slots.
.dbconfig no_ckpt_on_close on
PRAGMA page_size=1024;
PRAGMA journal_mode=WAL;
CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<40)
INSERT INTO t SELECT i, printf('row %04d ', i) || substr(hex(zeroblob(20)), 1, 40) FROM n;
CREATE INDEX tb ON t(b);
UPDATE t SET b = printf('new %04d ', a) WHERE a % 3 = 0;
DELETE FROM t WHERE a % 5 = 0;
