---
kind: new
fix: none
pr: 18035
---

# `lsc test` counts a test that skips: `testing.skip(why)`, shown as `SKIP` and counted apart

From follow-up 1 of a review: a test that returned
early because its host lacked something read as PASS.

1. What changed. lsc/testing gains `TestSkipped` (`message`, `at`, and
   `lsc_testing`, true, which tells it from another module's struct of
   that name) and `skip(message)`. A test that ends with it, `testing.skip("needs
   git")!` in an `it` block or a test program's `main`, is a skip:
   - `lsc test` prints `  SKIP <name>: <why>` under its build's line for
     each `it` that skipped, in normal output, and `SKIP test_x.lsc (<why>,
     12 ms)` for a test program that skipped.
   - The summary counts them apart: `12 passed, 0 failed, 2 skipped`.
   - A skip is no failure: a run whose other tests pass exits 0.
   - A test build whose tests skipped ends its own output with its counts,
     `<P> passed, <F> failed, <S> skipped`, as one with a failure does.
2. Who it hits. Nobody's test changes verdict by itself: a test skips only
   by returning lsc/testing's `TestSkipped`, which is new. A tool that
   reads `lsc test`'s summary line now sees `, <S> skipped` when a test
   skipped.
3. What to do. Where a test returns early because its host lacks
   something, end it with `testing.skip(why)!` instead, so it shows as a skip.
