-- A fixture for disk_test (the read side): a database over 1 GiB, written
-- by SQLite 3.54.0 itself (a dev-only build, be8d059e9a; never needed by
-- CI):
--   sqlite3 /tmp/big/big.db < ci/testdata/files/big-65536.sql
--   xxd -a -c 256 -g 0 /tmp/big/big.db | cut -d' ' -f1,2 \
--     | sed -e '/^\*/d' -e '$!{/: 0*$/d}' > ci/testdata/files/big-65536.dump
-- The dump keeps only the 256-byte lines with a nonzero byte, and the
-- last line, which gives the size: 16386 pages, 1073872896 bytes.
-- Rows 1 and 2 fill pages 3 to 16383 with overflow pages. Row 3, the
-- numbers 1 to 16716 in eight digits, keeps 8199 bytes on page 2 and
-- two overflow pages: 16384, then 16386, since 16385 holds the byte at
-- 1 GiB (PENDING_BYTE) and is never used. Rows 1 and 2 are then deleted:
-- their 16381 pages go on the freelist, and secure_delete zeroes them,
-- so the dump stays small (two freelist trunks, at pages 3 and 16380).
-- sqlite3 says: page_count 16386, freelist_count 16381, integrity_check
-- ok, and dbstat puts t's overflow pages at 16384 and 16386.
PRAGMA page_size=65536;
PRAGMA secure_delete=ON;
CREATE TABLE t(a INTEGER PRIMARY KEY, b BLOB);
INSERT INTO t VALUES(1, zeroblob(900000000));
INSERT INTO t VALUES(2, zeroblob(173536928));
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<16716)
INSERT INTO t SELECT 3, CAST(group_concat(printf('%08d', i), '') AS BLOB) FROM n;
DELETE FROM t WHERE a < 3;
