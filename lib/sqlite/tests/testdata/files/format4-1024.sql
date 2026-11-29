-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/format4-1024.db < ci/testdata/files/format4-1024.sql
--   xxd -p /tmp/format4-1024.db > ci/testdata/files/format4-1024.hex
-- Schema format 4, the default: the same SQL as format1-1024.sql. b's 0
-- and 1 are serial types 8 and 9, and t6b keeps b in descending order.
PRAGMA page_size=1024;
CREATE TABLE t6(a INTEGER PRIMARY KEY, b, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<300)
INSERT INTO t6 SELECT i, (i % 4) - 1, 'row ' || i FROM n;
CREATE INDEX t6b ON t6(b DESC, c);
