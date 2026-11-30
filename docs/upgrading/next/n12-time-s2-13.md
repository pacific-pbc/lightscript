---
n: 12
kind: break
fix: none
pr: lsc/stdlib-time-more
---

# Time (S2-13)

1. What changed. `clock.monoMs()`; `lsc/time`'s `Date` (`weekday`,
   `isoWeek`, `addDays`, `addMonths`, `daysUntil`, `compare`, `at`),
   `parseDate` and `fromEpochDay`; `Timestamp`'s `date()`, `hour()`,
   `minute()`, `second()`, `compare` and `strftime(pattern)`;
   `formatDurationMs` and `parseDurationMs` (`lsc doc time`).
2. What they see. `Timestamp`'s new methods, and each of `Date`'s,
   follow N4: beside a function of yours named `hour` that takes a
   `time.Timestamp`, `t.hour()` is an error, in the root module or another,
   and lsc-89a37e35's `lsc migrate` writes `hour(t)`, which calls yours, as
   the release did; a function of the name that does not take it leaves the
   method, with no error. `t.format("%Y")` names `strftime` in its help.
3. Who it hits. No consumer imports `lsc/time`.
4. What to do. Re-copy a vendored `lib/time` and re-lock what records it
   (N15).
