# Frozen first-pass export and offline receipt replay

This is a mode of `tools/token-eval/main.lsc`, not a provider, broker or
live-generation route. It exports the existing runner's exact `systemPrompt`
and `firstMessage`, then scores receipts offline using its same fenced-program
extractor, compiler and cases. Existing Claude and reference modes are unchanged.

## Export on a build host

Use a pinned compiler and corpus checkout. Example command on the build host:

```
lsc run tools/token-eval/main.lsc -- --lsc /path/to/pinned/lsc --docs guide --model MODEL --task TASK --runs 3 --compiler-pin COMPILER_COMMIT --corpus-pin CORPUS_COMMIT --generation-settings settings.json --export manifest.json
```

`settings.json` holds the Google `generationConfig` object, for example `{}`.
`--export` names the sole output artifact. Do not supply `--out` with export:
that combination is now a usage error instead of creating an unused directory.
Export without `--out` creates no temporary output directory. Live, reference
and replay output directories are unchanged.

The exporter runs that compiler's `doc guide` for guide/both, just as the existing
runner does, and reads the checkout's skill for skill/both. It makes no model
call. The manifest embeds task cases, required literals, exact system/user
strings, their UTF-8 SHA256 digests, model, documentation mode, supplied pin
labels, generation settings JSON, and the frozen planned denominator.

Each trial has a stable ID (`SHA256(task name)-repetition`) and `request_json`:
the exact Google request body bytes, including systemInstruction, user contents
and generationConfig. Its `request_sha256` is SHA256 of **model + LF +
request_json**, binding the endpoint's model as well as the body. No newline is
implicitly added to the body. Pin labels are provenance supplied by the operator,
not a claim that the executable or checkout was independently attested.

## External generation dependency

Generation is deliberately separate: an external API executor sends each
exported `request_json` to the provider endpoint only under the applicable
data/provider permissions and writes receipts in the JSONL schema below. This
change neither installs nor invokes an executor, nor grants private-data
clearance. The executor's timeout may differ from the Claude runner's 900-second
request timeout. Record the executor/consumer pin and start and finish timestamps
per trial. A nonzero exit after a response is an answered/uncertain request, not
permission to retry it or count it as unstarted.

The external executor writes one JSON object per receipt line:

```
{"trial_id":"ID","request_sha256":"DIGEST","exit_status":0,"stdout":"HTTP 200\n{...Google JSON...}","stderr":"","consumer_pin":"VERIFIED_PIN","started_at":"TIME","finished_at":"TIME"}
```

Required fields: trial_id, request_sha256, exit_status, stdout. Optional strings:
stderr, consumer_pin, started_at, finished_at. Unknown keys are rejected. The
supported stdout envelope is literally `HTTP <status>` + LF + Google JSON;
bare Google JSON is not accepted. Exit 4 with empty stdout is a distinct
pre-read refusal. Exit 4 after stdout is not treated as a pre-read refusal.
Do not discard stdout or stderr on failure. Do not include credentials in
requests, receipts, command arguments or artifacts.

## Replay on a build host

```
lsc run tools/token-eval/main.lsc -- --lsc /path/to/pinned/lsc --replay manifest.json --receipts receipts.jsonl --compiler-pin COMPILER_COMMIT --corpus-pin CORPUS_COMMIT --out replay-out
```

Replay never makes a model call or retries. It uses the manifest's tasks and
prompts, not the current `--tasks` file. Replay compiler/corpus pin labels
must exactly match the manifest; a non-empty manifest label must be supplied
at replay. The report records the judging `lsc` path and both replay labels;
these operator labels still do not attest the executable. It validates the frozen denominator, stable/unique IDs,
exact prompt/request reconstruction and hashes. An invalid manifest stops before
scoring. Unreadable manifest/receipt files, invalid manifests and pin mismatches
are bad replay inputs: stderr explains the problem, replay returns 3, and no
new report or receipt copy is written for that attempt. Use an empty receipt
file to produce a report with all planned requests explicitly missing.

`offline-report.json` embeds the manifest and one row per planned trial, including
missing or duplicate receipts, mismatched request hashes, pre-read refusals,
HTTP errors, invalid envelopes/JSON, blocked/truncated/no-text/no-code responses,
judge failures and infrastructure errors. Unknown IDs and malformed lines remain
in report-level receipt_errors and force a failing exit; they cannot silently
add or remove planned trials. Raw input JSONL is copied to `receipts.jsonl` in
the output. The report retains the selected receipt's raw stdout/stderr and
transport exit even if the program passes. `transport_uncertain` explicitly
flags a nonzero consumer exit after HTTP 200 and forces a failing replay exit. Duplicate raw receipts remain in the
copied input. Read transport uncertainty alongside `passed`, not from it.

Replay exits **0** only when every planned row passes without transport
uncertainty. It exits **3** for bad replay inputs: unreadable manifest/receipt
files, manifest decode/schema/validation failures, compiler/corpus pin mismatches,
and invalid or incomplete receipts. The latter includes malformed
JSON/schema lines (including unknown fields), unknown trial IDs, duplicate
receipts, mismatched request hashes, or missing planned receipts. Those are
input-integrity/completeness failures, not answered model/judge nonpasses; the
report still retains every planned row, with `missing_receipt` where appropriate.
Integrity/completeness failure takes precedence if other rows also do not pass.
With complete, valid receipts, ordinary HTTP/transport errors, refusals,
invalid provider responses, model/judge nonpasses, infrastructure errors and
transport-uncertain answers exit **1**, with a completed report. CLI usage errors
exit **2**. Genuine output/runtime IO failures remain separate and can also exit
**1** without a newly completed report (for example, an unwritable output
folder or a failed report write). A caught judge IO failure instead remains an
`infrastructure_error` row in the report. Preflight input exit 3 writes no new
report; malformed or incomplete receipt contents exit 3 after writing the full
report and raw receipt copy. An old report already in a reused output folder is
not removed or evidence that this attempt completed; use a fresh folder per replay.

Only **candidate zero** contributes text, concatenating its non-thought text
parts in order. Thought parts, malformed thought flags and all other candidates
are not scored. Raw candidates, modelVersion, finishReason, promptFeedback
blockReason and native usageMetadata remain available. MAX_TOKENS is a distinct
truncation non-pass; block/no-text responses do not silently become code.
A missing `finishReason` is accepted like `STOP`: its text is judged and
can still fail compilation or cases.

Native prompt/cached/candidate/thought/total counts are independently nullable:
missing, masked, invalid or negative counts are unknown; explicit zero remains
zero. Raw native usage is retained. Normalized Claude-style input/cache/output,
total and dollar accounting is **unknown**, never an additive conversion of
Google's overlapping counters. No cost or savings estimate is inferred.

This is **first-pass only**, not Claude opaque-session repair parity. Every
planned trial stays in the denominator. `judge_failed` retains the runner's short
failure label in `failure` and its detailed diagnostic in `judge_message`.
The trial folder keeps `main.lsc`, and `build.txt` once the build has run; case folders hold input
files, while expected-versus-got output is retained in `judge_message`. An infrastructure exception is separate. There is no
ranking claim from fixtures or from an incomplete receipt set.

Mode-specific options are errors outside their mode: `--receipts` requires
`--replay`; generation settings are export-only; compiler/corpus labels are
offline-only. Replay rejects prompt-selection flags (`--model`, `--docs`,
`--runs`, `--task`, `--tasks`) because its manifest owns those values.
Offline modes reject live-call controls (`--claude`, `--attempts`, `--jobs`,
`--max-usd`) rather than silently ignoring them.
