-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/autovacuum-1024.db < ci/testdata/files/autovacuum-1024.sql
--   xxd -p /tmp/autovacuum-1024.db > ci/testdata/files/autovacuum-1024.hex
-- An incremental auto-vacuum file, so page 2 is a pointer map. 60 rows: b
-- is 'row ' || a, and c is a's three digits repeated, (a % 4) * 600
-- characters long, so rows spill onto overflow chains of one and two
-- pages. Every even row is deleted, then incremental_vacuum(3) moves
-- pages and truncates three, which leaves 12 of the 61 pages free.
PRAGMA page_size=1024;
PRAGMA auto_vacuum=INCREMENTAL;
CREATE TABLE t3(a INTEGER PRIMARY KEY, b TEXT, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<60)
INSERT INTO t3 SELECT i, 'row ' || i, substr(replace(hex(zeroblob(1200)), '00', printf('%03d', i)), 1, (i % 4) * 600) FROM n;
CREATE INDEX t3b ON t3(b);
DELETE FROM t3 WHERE a % 2 = 0;
PRAGMA incremental_vacuum(3);
