-- A fixture for ci/btree_file_test, written by SQLite 3.54.0 itself (a
-- dev-only build, be8d059e9a; never needed by CI):
--   sqlite3 /tmp/lockbyte-65536.db < ci/testdata/files/lockbyte-65536.sql
--   xxd -a -c 32 -g 0 /tmp/lockbyte-65536.db | cut -c1-74 > ci/testdata/files/lockbyte-65536.xxd
-- A file over 1 GiB (16794 pages of 65536 bytes, 1,100,611,584 bytes),
-- kept as the lines of its dump that hold a byte other than 0: xxd -a
-- writes "*" for the lines of zeros it leaves out. Page 16385 holds byte
-- 2^30 (PENDING_BYTE), and SQLite never uses it. Two blobs fill the file
-- past it, then go: secure_delete zeroes each freed page, so the 16786
-- free pages are zeros but for the two freelist trunks (16380 and 4).
-- t7's root is page 3, and its leaves and t7b are past page 16385.
PRAGMA page_size=65536;
PRAGMA secure_delete=ON;
CREATE TABLE big(x);
CREATE TABLE t7(a INTEGER PRIMARY KEY, b TEXT, c BLOB);
INSERT INTO t7 VALUES(1, 'row 1', zeroblob(1000));
INSERT INTO big VALUES(zeroblob(550000000)), (zeroblob(550000000));
WITH RECURSIVE n(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM n WHERE i<150)
INSERT INTO t7 SELECT i, 'row ' || i, zeroblob(1000) FROM n;
CREATE INDEX t7b ON t7(b);
DELETE FROM big;
