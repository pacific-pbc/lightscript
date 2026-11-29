-- Inputs for ci/numbers_test, run through SQLite 3.54.0 itself (a dev-only
-- build; never needed by CI) with `.mode tabs`:
--   sqlite3 :memory: '.mode tabs' '.read ci/testdata/numbers.sql'
-- Each row: the input as hex; CAST AS REAL's bits (sqlite3AtoF's value);
-- CAST AS INTEGER; and what sqlite3_value_numeric_type makes the text:
-- text when it is not wholly a number, as a NUMERIC column keeps it
-- (applyNumericAffinity), else typeof(sum(x)), which is integer only when
-- the text is wholly an integer.
CREATE TEMP TABLE n(s, v NUMERIC);
WITH t(s) AS (VALUES
  ('0'), ('1'), ('-1'), ('+1'), (' 12 '), ('12abc'), ('abc'), (''), (' '),
  ('.'), ('-'), ('+'), ('.5'), ('5.'), ('-.5'), ('1e5'), ('1E5'), ('1e'),
  ('1e+'), ('1e-'), ('1e+5x'), ('1.5e-3'), ('0.1'), ('0.2'), ('0.3'),
  ('3.14159265358979323846'), ('1e308'), ('1.7976931348623157e308'),
  ('1.7976931348623159e308'), ('1e309'), ('2.2250738585072014e-308'),
  ('2.2250738585072011e-308'), ('4.9406564584124654e-324'), ('5e-324'),
  ('2e-324'), ('1e-400'), ('123456789012345678'), ('1234567890123456789'),
  ('12345678901234567890'), ('123456789012345678901234567890'),
  ('9223372036854775807'), ('9223372036854775808'),
  ('-9223372036854775808'), ('-9223372036854775809'),
  ('18446744073709551615'), ('18446744073709551616'),
  ('00000000000000000001'), ('0x10'), ('1.0'), ('48.00'), ('1e10000'),
  ('1e-10000'), ('0.000001'), ('3500000000000000.2500001'),
  ('9007199254740993'), ('0e10'), ('-0'), ('-0.0'), ('inf'), ('nan'),
  ('1_000'), ('1,5'), ('1' || char(9)), (char(9) || '1'), ('1' || char(10)),
  ('12.34.56'), ('1e5.5'), ('7.0e0'), ('100000000000000000000000'),
  ('0.00000000000000000000000000000000000001'), ('  -  1'), ('1 2'),
  ('2.5e-1'), ('123.456e2'), ('-123.456E-2'), ('6.02214076e23'),
  ('1.4142135623730951'), ('0.30000000000000004'), ('8.98846567431158e307'),
  ('1e22'), ('1e23'), ('9.999999999999999e22'), ('4.35'), ('2.675'),
  ('1' || char(0) || '2'), ('99999999999999999999.5'), ('0.' || '000000001')
)
INSERT INTO n SELECT s, s FROM t;
SELECT hex(CAST(s AS BLOB)), hex(ieee754_to_blob(CAST(s AS REAL))),
       CAST(s AS INTEGER),
       CASE typeof(v) WHEN 'text' THEN 'text'
       ELSE (SELECT typeof(sum(x)) FROM (SELECT s AS x)) END
FROM n ORDER BY rowid;
