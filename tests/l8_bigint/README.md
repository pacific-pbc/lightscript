# tests/l8_bigint

`cases.txt` holds lsc/bigint's cases with Python's answers, one per line:
`op operand... = answer`, operands in hexadecimal, a `-` before a negative
one. tests/l8_bigint.rs runs `cases.lsc` over it, natively, on node and
under lsc2, and checks every answer.

It was written by a Python script, `cases.py`, with Python's `int` as the
oracle and a fixed seed (`random.Random(0x8E5C)`), so it is the same each
run. The script is no longer in the tree, since the repo keeps no Python
tooling; the private repository's history has it (`git show
3823222b:tests/l8_bigint/cases.py`), which the public history does not
reach. To add cases,
run that script from history, or append lines by hand and check their
answers with another big-integer implementation. Never edit an answer to
make a test pass.
