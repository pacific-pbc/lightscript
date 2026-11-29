-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 (be8d059e9a)
-- built with -DSQLITE_DEFAULT_FILE_FORMAT=1 (dev-only; never needed by CI):
--   gcc -O1 -DSQLITE_DEFAULT_FILE_FORMAT=1 shell.c sqlite3.c -o sqlite3-ff1 -lm -lpthread -ldl
--   sqlite3-ff1 /tmp/format1-1024.db < ci/testdata/files/format1-1024.sql
--   xxd -p /tmp/format1-1024.db > ci/testdata/files/format1-1024.hex
-- Schema format 1 (header offset 44). b is (a % 4) - 1, so 0 and 1 are
-- stored as serial type 1, where format 4 uses types 8 and 9; and DESC on
-- t6b is ignored, so the index is in ascending order (build.c 4272-4276).
-- format4-1024.sql is the same SQL, run by a stock build.
-- format1-1024.after.hex, for disk_test: the stock 3.54.0 shell (the file
-- keeps format 1) runs four statements on a copy of the file:
--   sqlite3 /tmp/format1-1024.db "INSERT INTO t6 VALUES(301, 0, 'row 301'); INSERT INTO t6 VALUES(302, 1, 'row 302'); UPDATE t6 SET b = 1 - b WHERE a % 50 = 0; CREATE VIEW v1 AS SELECT a FROM t6"
--   xxd -p /tmp/format1-1024.db > ci/testdata/files/format1-1024.after.hex
PRAGMA page_size=1024;
CREATE TABLE t6(a INTEGER PRIMARY KEY, b, c TEXT);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<300)
INSERT INTO t6 SELECT i, (i % 4) - 1, 'row ' || i FROM n;
CREATE INDEX t6b ON t6(b DESC, c);
