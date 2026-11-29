---
kind: new
fix: none
pr: 24670
---
# Diagnostic records distinguish fix offers, gates and request outcomes

1. New diagnostic records add `fix_gate`: `on`, `off_lsc_fix`, `off_ci`
   or `off_flag`, evaluated at emission. Positioned diagnostics whose
   constructed help was observed add boolean `fix_offered`; a promise
   to repair is true, a mention that leaves a choice to the caller is not.
   Held help counts as constructed, not proof a person saw it.
2. Each existing compile request adds one terminal row to the independent
   sibling `fix-outcomes.jsonl` ledger, including successful requests:
   `fix_outcome` is
   `not_run`, `cleared` or `stopped`, with a known `stopping_rule` only
   where observed. The original failed compile ID owns its eventual
   repair result, even where a run/each parent repairs and retries it.
   Diagnostic rows and existing compile summaries are not delayed.
   The ledger has its own `kind` schema, no fabricated command/caller/target,
   and independent rotation so outcomes do not shorten diagnostic history.
   Child gates remain the children's actual policy, normally
   `off_lsc_fix`; their parent's outcome is joined by the original ID.
3. Missing historical or failed-write observations remain unknown. These
   fields retain no help/source/environment values and change no fix
   gating, terminal output, status or edits. Version stays 1. The next
   normal compiler release enables them with the existing local logger;
   `LSC_DIAGNOSTICS_LOG=off` remains its whole-facility kill switch.
   Full [record contract](../../a2-diagnostics-log.md#the-record).
