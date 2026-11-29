-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/read-512.db < ci/testdata/files/read-512.sql
--   xxd -p /tmp/read-512.db > ci/testdata/files/read-512.hex
-- The smallest page size. 150 rows: b is 'row ' || a, and c is a's three
-- digits repeated, (a % 5) * 120 characters long, so rows of 360 and 480
-- spill onto overflow pages. The index on b has several levels. Then two
-- rows in three are deleted, which leaves 52 of the 97 pages free.
PRAGMA page_size=512;
CREATE TABLE t2(a INTEGER PRIMARY KEY, b TEXT, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<150)
INSERT INTO t2 SELECT i, 'row ' || i, substr(replace(hex(zeroblob(400)), '00', printf('%03d', i)), 1, (i % 5) * 120) FROM n;
CREATE INDEX t2b ON t2(b);
DELETE FROM t2 WHERE a % 3 != 0;
