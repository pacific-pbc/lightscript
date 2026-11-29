---
kind: behaviour
fix: none
pr: 12268
---

# Token-eval keeps unknown accounting and all planned trials

1. What changed. `tools/token-eval/main.lsc` writes `null` for missing,
   masked, malformed or negative token/cost quantities instead of treating
   them as zero. Explicit zero and a run with no calls remain known zero.
   A sum containing an unknown quantity is unknown; the summary labels
   unknown totals and medians and shows accounting coverage.
2. The denominator. The pass rate includes every requested trial, not
   only those the evaluator finished scoring. Eval errors and runs not
   launched after the dollar budget stops a batch remain non-passes in
   the denominator and task medians. The report distinguishes task
   failures, `eval_error` and `not_started` reasons.
3. The budget. Unknown dollar cost stops further batch launches because
   `--max-usd` can no longer be enforced. The batch already launched
   finishes; already written raw replies remain in the output folder.
4. What to do. Readers of `report.json` must accept nullable `tokens`,
   `input`, `cache_read`, `cache_write`, `output` and `cost_usd`, and the
   new `not_started` field. Do not coerce null to zero or compare the old
   error-excluding pass rate directly with the requested-trial rate.
   Model prompts, providers and task cases are unchanged. See
   [the report guide](../../token-eval.md#read-the-report).

## Behaviour change

Token-eval reports unknown quantities as null, includes errors and
not-started trials in its requested-trial denominator, and stops new
batches when dollar spending becomes unknown (points 1 to 4 above).

Not loud: ☑️ the token-eval owner accepted this runtime reporting correction;
no compile error can detect absent accounting in a model response or a
consumer's interpretation of report JSON. Deterministic fixtures in
`tools/token-eval/reporting/accounting.test.lsc` cover unknown versus zero,
partial sums, uncertain budgets and error-inclusive denominators;
`tools/token-eval/runner.test.lsc` checks the prompts remain unchanged.
