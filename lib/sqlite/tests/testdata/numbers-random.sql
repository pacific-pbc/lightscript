-- 1,000 random decimal texts for ci/numbers_test, run through SQLite
-- 3.54.0 (dev-only) as numbers.sql is. The output, numbers-random.tsv, is
-- the fixture; a new run gives new inputs. Mantissas run to 40 digits and
-- exponents over -360..359, so the 19-digit limit and subnormals are hit.
-- MATERIALIZED makes every column read the same random text. Every text
-- is wholly a number, so the last column, which numbers.sql makes "text"
-- for one that is not, is typeof(sum(x)) alone.
WITH RECURSIVE c(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM c WHERE n<1000),
r(s) AS MATERIALIZED (
  SELECT (CASE abs(random()) % 4 WHEN 0 THEN '-' ELSE '' END)
      || (abs(random()) % 9 + 1)
      || substr(abs(random()) || abs(random()), 1, abs(random()) % 24)
      || (CASE abs(random()) % 3 WHEN 0 THEN ''
          ELSE '.' || substr(abs(random()) || abs(random()), 1, abs(random()) % 16) END)
      || (CASE abs(random()) % 3 WHEN 0 THEN ''
          ELSE 'e' || (abs(random()) % 720 - 360) END)
  FROM c
)
SELECT hex(s), hex(ieee754_to_blob(CAST(s AS REAL))),
       CAST(s AS INTEGER), (SELECT typeof(sum(x)) FROM (SELECT s AS x))
FROM r;
