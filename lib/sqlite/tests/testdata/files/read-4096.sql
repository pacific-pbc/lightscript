-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/read-4096.db < ci/testdata/files/read-4096.sql
--   xxd -p /tmp/read-4096.db > ci/testdata/files/read-4096.hex
-- The test reads the hex, which works on both targets; xxd -r -p turns it
-- back into the file.
-- 600 rows: b is 'row ' || a; every hundredth row's c is the four-digit a
-- repeated, 6000 + a characters long, which spills onto overflow pages.
-- The index on b makes an index tree of more than one level.
PRAGMA page_size=4096;
CREATE TABLE t1(a INTEGER PRIMARY KEY, b TEXT, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<600)
INSERT INTO t1 SELECT i, 'row ' || i,
  CASE WHEN i%100=0 THEN substr(replace(hex(zeroblob(3000)), '00', printf('%04d', i)), 1, 6000+i) END FROM n;
CREATE INDEX t1b ON t1(b);
