---
kind: behaviour
fix: none
pr: 40615
---

# A plain `lsc fix --write-baseline` fails on a file over its line, as `lsc check` does

1. What changed. `lsc fix --write-baseline <check>` without `--check`
   still only lowers or drops a check's lines in `lsc-baselines.txt`, and
   now also names each file it measured whose sites are over the line it
   leaves, or that has sites and no line, with `--check`'s message, and
   exits 1 after it writes the lowered lines. Before, it said
   `lsc-baselines.txt unchanged` and exited 0 while `lsc check` failed on
   the same file.
2. What they see.
   ```
   lsc fix --write-baseline flag-catch: lsc-baselines.txt unchanged
   lsc-baselines.txt: flag-catch agent/jobs/taskrun.lsc: has 5 sites; lsc-baselines.txt allows 0: remove the new ones; `LSC_FLAG_CATCH=on lsc check ...` names each site ...
   ```
3. What to do. Fix the sites the message names (`lsc check` with the
   check's switch on lists them). A write never raises a line: `--initial`
   writes a repo's first lines, and hand-json's `--raise` adds join wraps
   in the bump that counts them. A script that ran a plain write and
   ignored new sites now sees exit 1.

## Behaviour change

`lsc fix --write-baseline <check>` without `--check` (flag-catch, with or
without `--counts`, and hand-json, `--raise` included) names each file it
measured whose sites are over the line it leaves, with `--check`'s
message, and exits 1, after it writes the lowered lines; a file over its
line only by hand-json join wraps is not named. It said
`lsc-baselines.txt unchanged` and exited 0.

Loud: `tests/flag_catch_baseline.rs`'s `a_plain_write_names_a_file_over_its_line_and_fails`.
