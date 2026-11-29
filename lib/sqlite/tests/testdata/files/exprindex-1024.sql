-- A fixture for ci/exprindex_test, written by the SQLite 3.54.0 shell, built
-- from sqlite-autoconf-3540000 (fossil be8d059e9a; dev-only, never needed
-- by CI):
--   sqlite3 /tmp/e.db < ci/testdata/files/exprindex-1024.sql
--   xxd -p /tmp/e.db > ci/testdata/files/exprindex-1024.hex
-- Table t has two indexes on expressions, t_lb on lower(b) and t_ab on
-- (a + 1, b COLLATE NOCASE DESC), and t_b, an index on a column. Table u has
-- none. The engine reads such a file; it does not compile the expressions.
PRAGMA page_size=1024;
BEGIN;
CREATE TABLE t(a INTEGER, b TEXT);
CREATE INDEX t_lb ON t(lower(b));
CREATE INDEX t_ab ON t(a + 1, b COLLATE NOCASE DESC);
CREATE INDEX t_b ON t(b);
CREATE TABLE u(x);
INSERT INTO t VALUES(1, 'One'), (2, 'Two'), (3, 'three'), (NULL, NULL);
INSERT INTO u VALUES(10);
COMMIT;
