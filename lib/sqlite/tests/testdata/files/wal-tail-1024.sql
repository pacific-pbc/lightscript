-- A fixture for ci/wal_mode_test: a database in WAL mode whose page 1 is
-- in the log's last frame, with pages of 1024 bytes. A read of page 1 at
-- 4096 bytes, before the page size is known, runs past the end of the
-- log. Written by SQLite 3.54.0 itself (a dev-only build, be8d059e9a;
-- never needed by CI), with no checkpoint:
--   sqlite3 .drafts/walfx4/t.db < ci/testdata/files/wal-tail-1024.sql
--   xxd -p .drafts/walfx4/t.db > ci/testdata/files/wal-tail-1024.db.hex
--   xxd -p .drafts/walfx4/t.db-wal > ci/testdata/files/wal-tail-1024.wal.hex
-- The log holds 4 frames, pages 1, 2, 2 and 1, in 4,224 bytes, and three
-- commits, at frames 2, 3 and 4. The database file holds only page 1, as
-- `journal_mode=WAL` left it. Real SQLite gives, on copies of the two,
--   PRAGMA user_version;    7
--   PRAGMA page_size;       1024
--   SELECT a FROM t;        1
--   PRAGMA integrity_check; ok
.dbconfig no_ckpt_on_close on
PRAGMA page_size=1024;
PRAGMA journal_mode=WAL;
CREATE TABLE t(a);
INSERT INTO t VALUES(1);
PRAGMA user_version=7;
