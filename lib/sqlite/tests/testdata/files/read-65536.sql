-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/read-65536.db < ci/testdata/files/read-65536.sql
--   xxd -p /tmp/read-65536.db > ci/testdata/files/read-65536.hex
-- The largest page size: three pages. t4's 500 rows fill one page, b is
-- 'row ', a, a space and a % 80 zeros. t5 is empty, so its page's
-- content offset is 0, which means 65536.
PRAGMA page_size=65536;
CREATE TABLE t4(a INTEGER PRIMARY KEY, b TEXT);
CREATE TABLE t5(x);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<500)
INSERT INTO t4 SELECT i, 'row ' || i || ' ' || substr(hex(zeroblob(40)), 1, i % 80) FROM n;
