-- Vectors for ci/func_test, run through SQLite 3.54.0 itself (a dev-only
-- build, be8d059e9a; never needed by CI):
--   sqlite3 :memory: '.mode tabs' '.read ci/testdata/func.sql' > ci/testdata/func.tsv
-- A value is written as a token: i:<integer>, r:<IEEE754 bits in hex>,
-- t:<text in hex>, b:<blob in hex>, or n for NULL.
-- Aggregate rows: agg, the inputs in order, then sum, avg, total, count(x)
-- and count(*). Scalar rows: abs, the input, then abs(x).
-- mm rows: the inputs, min(x), max(x), then the k that a bare column takes
-- beside min(x) and beside max(x), which is the row step marks with hit.
-- pair rows: x, y, then min(x,y), max(x,y) and nullif(x,y) under BINARY,
-- NOCASE and RTRIM. tri rows: x, y, z, min(x,y,z) and max(x,y,z).
-- gc rows: the inputs, their separators, then group_concat(x),
-- group_concat(x, s) and string_agg(x, s). rep rows: x, y, z, then
-- replace(x, y, z).
CREATE TABLE a(g INTEGER, k INTEGER, x, PRIMARY KEY(g, k)) WITHOUT ROWID;
INSERT INTO a VALUES
  (1,1,1),(1,2,2),(1,3,3),
  (2,1,1),(2,2,NULL),(2,3,3),
  (3,1,NULL),(3,2,NULL),
  (5,1,0.1),(5,2,0.2),(5,3,0.3),
  (6,1,1),(6,2,2.5),(6,3,3),
  (7,1,'12'),(7,2,' 3 '),(7,3,'4.5'),
  (8,1,'abc'),(8,2,'x1'),
  (9,1,X'31'),(9,2,X'2D32'),
  (11,1,4503599627370497),(11,2,4503599627370497),(11,3,0.5),
  (12,1,-0.0),
  (13,1,1e308),(13,2,1e308),
  (14,1,9007199254740993),(14,2,1.0),
  (15,1,'1e2'),(15,2,5),
  (16,1,0.1),(16,2,1e20),(16,3,-1e20),(16,4,0.2),
  (17,1,-9223372036854775807),(17,2,-1),(17,3,1),
  (18,1,1.5),(18,2,9223372036854775807),(18,3,9223372036854775807),
  (19,1,'9223372036854775807'),(19,2,'-0'),(19,3,' 0x10'),
  (20,1,1),(20,2,1.0),(20,3,1),
  (21,1,NULL),(21,2,5),(21,3,NULL),(21,4,5.0),(21,5,3),(21,6,'a'),(21,7,X'00'),(21,8,-1),
  (22,1,1e999),(22,2,-1e999);
CREATE TABLE s(k INTEGER PRIMARY KEY, x);
INSERT INTO s(x) VALUES (5),(-5),(0),(-0.0),(3.5),(-3.5),('abc'),('-12'),
  ('  -7.5x'),(X'2D33'),(NULL),(9223372036854775807),(-9223372036854775807),
  (1e308),(-1e-320),('-1e400'),(X'');
SELECT 'agg',
  group_concat(CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, ' '),
  (SELECT CASE typeof(v) WHEN 'integer' THEN 'i:'||v WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(v)) ELSE 'n' END FROM (SELECT sum(x) AS v FROM a AS b WHERE b.g=a.g)),
  (SELECT CASE typeof(v) WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(v)) ELSE 'n' END FROM (SELECT avg(x) AS v FROM a AS b WHERE b.g=a.g)),
  CASE typeof(total(x)) WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(total(x))) ELSE 'n' END,
  'i:'||count(x),
  'i:'||count(*)
FROM a GROUP BY g;
SELECT 'abs',
  CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END,
  CASE typeof(abs(x)) WHEN 'integer' THEN 'i:'||abs(x) WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(abs(x))) ELSE 'n' END
FROM s ORDER BY k;
SELECT 'mm',
  group_concat(CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, ' '),
  (SELECT CASE typeof(v) WHEN 'integer' THEN 'i:'||v WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(v)) WHEN 'text' THEN 't:'||hex(v) WHEN 'blob' THEN 'b:'||hex(v) ELSE 'n' END FROM (SELECT min(x) AS v FROM a AS b WHERE b.g=a.g)),
  (SELECT CASE typeof(v) WHEN 'integer' THEN 'i:'||v WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(v)) WHEN 'text' THEN 't:'||hex(v) WHEN 'blob' THEN 'b:'||hex(v) ELSE 'n' END FROM (SELECT max(x) AS v FROM a AS b WHERE b.g=a.g)),
  (SELECT 'i:'||k FROM (SELECT min(x), k FROM a AS b WHERE b.g=a.g)),
  (SELECT 'i:'||k FROM (SELECT max(x), k FROM a AS b WHERE b.g=a.g))
FROM a GROUP BY g;
CREATE TABLE q(k INTEGER PRIMARY KEY, x, y);
INSERT INTO q(x, y) VALUES (1,2),(2,1),(1,1.0),(1.0,1),('a','A'),('A','a'),
  ('abc','abc  '),('abc  ','abc'),(NULL,1),(1,NULL),(NULL,NULL),('1',1),
  (X'00','a'),(1.5,1),(-0.0,0),(0,-0.0),('b','B'),(X'61','a'),('B','b ');
CREATE VIEW qv AS SELECT k,
  x, y,
  min(x,y) AS min_b, max(x,y) AS max_b, nullif(x,y) AS nullif_b,
  min(x COLLATE NOCASE,y) AS min_n, max(x COLLATE NOCASE,y) AS max_n, nullif(x COLLATE NOCASE,y) AS nullif_n,
  min(x COLLATE RTRIM,y) AS min_r, max(x COLLATE RTRIM,y) AS max_r, nullif(x COLLATE RTRIM,y) AS nullif_r
FROM q;
CREATE TABLE t3(k INTEGER PRIMARY KEY, x, y, z);
INSERT INTO t3(x, y, z) VALUES (3,1,2),(1,3,3.0),(1,1.0,2),(2,2.0,2),
  ('b','a','c'),(1,NULL,0),(NULL,1,2),(X'01','z',9);
CREATE VIEW tv AS SELECT k, x, y, z, min(x,y,z) AS mn, max(x,y,z) AS mx FROM t3;
SELECT 'pair', CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, CASE typeof(y) WHEN 'integer' THEN 'i:'||y WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(y)) WHEN 'text' THEN 't:'||hex(y) WHEN 'blob' THEN 'b:'||hex(y) ELSE 'n' END, CASE typeof(min_b) WHEN 'integer' THEN 'i:'||min_b WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(min_b)) WHEN 'text' THEN 't:'||hex(min_b) WHEN 'blob' THEN 'b:'||hex(min_b) ELSE 'n' END, CASE typeof(max_b) WHEN 'integer' THEN 'i:'||max_b WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(max_b)) WHEN 'text' THEN 't:'||hex(max_b) WHEN 'blob' THEN 'b:'||hex(max_b) ELSE 'n' END, CASE typeof(nullif_b) WHEN 'integer' THEN 'i:'||nullif_b WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(nullif_b)) WHEN 'text' THEN 't:'||hex(nullif_b) WHEN 'blob' THEN 'b:'||hex(nullif_b) ELSE 'n' END,
  CASE typeof(min_n) WHEN 'integer' THEN 'i:'||min_n WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(min_n)) WHEN 'text' THEN 't:'||hex(min_n) WHEN 'blob' THEN 'b:'||hex(min_n) ELSE 'n' END, CASE typeof(max_n) WHEN 'integer' THEN 'i:'||max_n WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(max_n)) WHEN 'text' THEN 't:'||hex(max_n) WHEN 'blob' THEN 'b:'||hex(max_n) ELSE 'n' END, CASE typeof(nullif_n) WHEN 'integer' THEN 'i:'||nullif_n WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(nullif_n)) WHEN 'text' THEN 't:'||hex(nullif_n) WHEN 'blob' THEN 'b:'||hex(nullif_n) ELSE 'n' END, CASE typeof(min_r) WHEN 'integer' THEN 'i:'||min_r WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(min_r)) WHEN 'text' THEN 't:'||hex(min_r) WHEN 'blob' THEN 'b:'||hex(min_r) ELSE 'n' END, CASE typeof(max_r) WHEN 'integer' THEN 'i:'||max_r WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(max_r)) WHEN 'text' THEN 't:'||hex(max_r) WHEN 'blob' THEN 'b:'||hex(max_r) ELSE 'n' END, CASE typeof(nullif_r) WHEN 'integer' THEN 'i:'||nullif_r WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(nullif_r)) WHEN 'text' THEN 't:'||hex(nullif_r) WHEN 'blob' THEN 'b:'||hex(nullif_r) ELSE 'n' END
FROM qv ORDER BY k;
SELECT 'tri', CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, CASE typeof(y) WHEN 'integer' THEN 'i:'||y WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(y)) WHEN 'text' THEN 't:'||hex(y) WHEN 'blob' THEN 'b:'||hex(y) ELSE 'n' END, CASE typeof(z) WHEN 'integer' THEN 'i:'||z WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(z)) WHEN 'text' THEN 't:'||hex(z) WHEN 'blob' THEN 'b:'||hex(z) ELSE 'n' END, CASE typeof(mn) WHEN 'integer' THEN 'i:'||mn WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(mn)) WHEN 'text' THEN 't:'||hex(mn) WHEN 'blob' THEN 'b:'||hex(mn) ELSE 'n' END, CASE typeof(mx) WHEN 'integer' THEN 'i:'||mx WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(mx)) WHEN 'text' THEN 't:'||hex(mx) WHEN 'blob' THEN 'b:'||hex(mx) ELSE 'n' END FROM tv ORDER BY k;
-- gc rows: the inputs in order, their separators in order, then
-- group_concat(x), group_concat(x, s) and string_agg(x, s).
CREATE TABLE c(g INTEGER, k INTEGER, x, s, PRIMARY KEY(g, k)) WITHOUT ROWID;
INSERT INTO c VALUES
  (1,1,'a',','),(1,2,'b',';'),(1,3,'c','--'),
  (2,1,NULL,'x'),(2,2,'a','y'),(2,3,NULL,'z'),(2,4,'b','w'),
  (3,1,NULL,','),(3,2,NULL,','),
  (4,1,'',','),(4,2,'',';'),
  (5,1,'','-'),(5,2,'a','+'),
  (6,1,1,0),(6,2,2.5,1.5),(6,3,-0.0,NULL),(6,4,1e308,''),
  (7,1,X'6162',X'2C'),(7,2,X'00',X'2D'),(7,3,'z',X''),
  (8,1,0.1,' '),(8,2,9223372036854775807,' '),(8,3,-9223372036854775808,' '),
  (9,1,'only',NULL),
  (10,1,'',NULL);
CREATE VIEW cv AS SELECT g, group_concat(x) AS gc1, group_concat(x, s) AS gc2, string_agg(x, s) AS sa FROM c GROUP BY g;
SELECT 'gc',
  (SELECT group_concat(CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, ' ') FROM c AS d WHERE d.g=cv.g),
  (SELECT group_concat(CASE typeof(s) WHEN 'integer' THEN 'i:'||s WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(s)) WHEN 'text' THEN 't:'||hex(s) WHEN 'blob' THEN 'b:'||hex(s) ELSE 'n' END, ' ') FROM c AS d WHERE d.g=cv.g),
  CASE typeof(gc1) WHEN 'integer' THEN 'i:'||gc1 WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(gc1)) WHEN 'text' THEN 't:'||hex(gc1) WHEN 'blob' THEN 'b:'||hex(gc1) ELSE 'n' END, CASE typeof(gc2) WHEN 'integer' THEN 'i:'||gc2 WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(gc2)) WHEN 'text' THEN 't:'||hex(gc2) WHEN 'blob' THEN 'b:'||hex(gc2) ELSE 'n' END, CASE typeof(sa) WHEN 'integer' THEN 'i:'||sa WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(sa)) WHEN 'text' THEN 't:'||hex(sa) WHEN 'blob' THEN 'b:'||hex(sa) ELSE 'n' END
FROM cv ORDER BY g;
-- rep rows: x, y, z, then replace(x, y, z).
CREATE TABLE r(k INTEGER PRIMARY KEY, x, y, z);
INSERT INTO r(x, y, z) VALUES
  ('abcabc','b','XY'),('aaa','aa','b'),('aaaa','aa','a'),('abc','','x'),
  (NULL,'a','b'),('abc',NULL,'x'),('abc','b',NULL),('abc','z',NULL),
  (123,2,9),(1.5,'.',','),(-0.0,'0','1'),(1e308,'e','E'),
  (X'616263',X'62','Z'),('abc',X'00','z'),(X'610062',X'00','-'),(X'610062',X'0062','-'),
  ('','a','b'),('abc','abcd','x'),('abc','abc',''),('aXbX','X',''),
  ('ab','ab','abab'),('héllo','é','e'),('abc','c',123),('xyz','xyz','xyz');
SELECT 'rep', CASE typeof(x) WHEN 'integer' THEN 'i:'||x WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(x)) WHEN 'text' THEN 't:'||hex(x) WHEN 'blob' THEN 'b:'||hex(x) ELSE 'n' END, CASE typeof(y) WHEN 'integer' THEN 'i:'||y WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(y)) WHEN 'text' THEN 't:'||hex(y) WHEN 'blob' THEN 'b:'||hex(y) ELSE 'n' END, CASE typeof(z) WHEN 'integer' THEN 'i:'||z WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(z)) WHEN 'text' THEN 't:'||hex(z) WHEN 'blob' THEN 'b:'||hex(z) ELSE 'n' END, CASE typeof(replace(x, y, z)) WHEN 'integer' THEN 'i:'||replace(x, y, z) WHEN 'real' THEN 'r:'||hex(ieee754_to_blob(replace(x, y, z))) WHEN 'text' THEN 't:'||hex(replace(x, y, z)) WHEN 'blob' THEN 'b:'||hex(replace(x, y, z)) ELSE 'n' END FROM r ORDER BY k;
