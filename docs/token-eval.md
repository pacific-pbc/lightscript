# The token eval

How many tokens does a model spend to write a working LightScript
program? `tools/token-eval/` measures it, so that a change to the guide,
the skill the agents are given or an error message is judged by its
effect (AGENTS.md design goal 4).

## Run it

From the root of a checkout, on a machine where `claude` is logged in,
build the checkout's self-hosted compiler with the seed and stage steps
in README.md ("To build lsc from this checkout"), which leave it at
`./lsc`, then:

```sh
./lsc run tools/token-eval/main.lsc -- --lsc ./lsc
```

1. Each of the 13 tasks in `tools/token-eval/tasks.json` runs 3 times
   (`--runs`). A run asks the model for the whole program, builds it with
   `lsc build`, runs each case, and sends back the compiler's output or the
   failed case, up to 6 attempts (`--attempts`).
2. Twelve tasks are command-line programs. The thirteenth, `todo-view`,
   is a browser frontend's model,
   `update` and `view` with `lsc/ui`, run natively: it prints
   `ui.html` of the view, and its prompt shows the HTML of one case. A
   task's `uses` is text the program must hold, here `ui.html(`, so a
   program that writes the HTML by hand fails that attempt. It is a plain
   substring check, which holds while the prompt names the call exactly.
   Rounds 0 and 1 ran before it: compare a new round with a baseline run
   of the same task set. Its prompt now asks for lsc/ui's block form and names the labels, so its runs
   from before that prompt change do not compare with later ones. Its cases' expected HTML is the output of its
   reference solution, `tools/token-eval/reference/todo-view.lsc`.
   `--reference tools/token-eval/reference` asks no model: it judges each
   task's reference as a model's answer is judged, and
   tools/token-eval/runner.test.lsc runs it, so a change to `ui.html`'s output fails
   CI rather than every run of the task. Change the cases and the
   prompt's example with it.
3. `--docs` picks what the model is given: `both` (the default: the
   skill, then `lsc doc guide`), `guide`, `skill` or `none`. `--model`
   picks the model (default `sonnet`). To compare rounds, name the model
   by its id, as `--model claude-sonnet-5-5`: each version of the CLI
   maps `sonnet` and `haiku` to a model of its own (on Nov 5, 2.1.282
   gave `claude-sonnet-5` and 2.1.311 `claude-sonnet-5-5`). Each
   `reply.json` names the model in its `modelUsage`.
4. The output folder (`--out`, else a new temp folder) keeps each
   attempt's message, reply, program and build output, `report.json`,
   `summary.txt`, and the run's own diagnostics log.
5. It needs no API key: it calls `claude -p` with no tools. A run of the
   default set, 13 tasks, cost $1.29 with Sonnet 5.5 on Nov 25 2026 (round 2). `--max-usd` (default 10) stops
   new batches once the calls have cost that much, or once any call's
   dollar cost is unknown. The batch already launched finishes; its raw
   replies remain in the output folder.

## Read the report

1. Tokens are every token of every call: input, cache reads, cache writes
   and output. Missing, masked, malformed or negative accounting fields
   are `null` in `report.json`, never zero. Explicit zero and no calls yet
   are known zero. Sums containing an unknown field stay unknown; the
   summary shows token/cost coverage over planned runs and labels unknown
   totals and medians. The docs are most of the tokens, and a bad error
   costs a whole turn, so both show.
2. A task's figure is the median of its runs, and a failed run ranks above
   every passing one: when most runs fail, the task shows `failed`. The
   headline is the median of the task medians, by the same rule, beside
   the pass rate. Each median of an even count takes the lower middle.
   "First try" counts the runs whose first program passed; output and
   attempts are medians over the passing runs.
3. "Why attempts failed" counts the first error of each failed build, and
   "wrong output", "no program" and "does not use" a task's `uses`. That
   list is what to climb.
4. A run that ends because the eval itself failed, such as a model call
   that errors or times out, is an eval error. The report lists it apart
   but includes it in the requested-trial pass-rate denominator and ranks
   it as a non-pass in task medians. Runs not started because of the
   dollar budget are also recorded (`not_started` gives the reason) and
   count in that denominator. Task failures, eval errors and not-started
   runs are counted separately. Accounting already incurred stays in the
   totals; a call that may have been sent but has no readable receipt
   makes its accounting unknown. Unknown passing-run tokens make token
   medians unknown rather than ranking as free.
5. The diagnostics summary at the end is `lsc diagnostics summary` over
   the run's own log: the guesses that failed and the fixes that followed.

## Climb

Each round: run the baseline; change the guide, the skill or a help line
for the top failure; run again; keep the change when the pass rate holds
and the median falls by more than the spread of the baseline's repeats.
The spread is the headline of each repeat taken alone (run 1 of every
task, then run 2, then run 3), highest less lowest. Each change lands as
its own PR with its numbers. Add each round here, newest first.

## Rounds

### Round 2, Nov 25 2026: 13 tasks, `todo-view` measured

No change: a measure of main (item 1). `todo-view` (F21) had not
run with a real model, and the skill had grown by about 1,900 bytes for
it, which every task pays. Both settings, `--docs both` and `--docs
skill`, ran all 13 tasks by 3 runs,
`--model claude-sonnet-5-5`, 4 runs at once, on a build host, with release
lsc-3b079823 and the skill and tasks of main b52c8ecc. There were no
eval errors.

| Model | Docs | Runs passed | First try | Median tokens | `todo-view` tokens | Median attempts | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Sonnet | both | 39/39 | 36 | 27,845 | 60,688 | 1 | $1.29 |
| Sonnet | skill | 39/39 | 29 | 11,758 | 46,765 | 1 | $1.68 |

1. Every run passed. `todo-view` is the costliest task with either
   docs, at about twice the next one, and no run of it passed at the
   first try: each first program wrote `.button(..., on_click: ...,
   disabled: ...)`, which lsc refuses ("`.button` takes `disabled`
   before `on_click`"), and the help line fixed it in one turn.
2. With the skill alone, the next round's list: that label order (3),
   `str | null` given where a `str` is wanted (3), `proc.run` (3),
   `s.reverse()` (3), `m.set(k, v)` on a Map (3) and
   `splitWhitespace` (2). `word-freq` and `run-echo` took 3 attempts
   each. Round 1's `..` in a `for` and `#` comments did not come.
3. Round 1's skill row was 12 tasks at 9,446; the median here is over
   13 tasks with today's skill and lsc, so the two do not compare.

### Round 1, Nov 5 2026: help lines and a skill rule

The change:

1. Help lines that name the LightScript form for the round 0 misses
   whose help did not: `stdio.readText`, `readAll` and `readLines`
   (read through `stdio.input.reader()`), `proc.exit` (`main` returns
   the status), `proc.run` and `exec` (`proc.output`, `proc.start`),
   `args.get`, `args.at` and `args.len` (`args.list()`), `args` used as
   a value and `args.list.get(0)` (the Rust lsc called both an unknown name with
   no help), `#` comments, `s.len()` on a String, and a String's method
   on Bytes. lsc prints the same lines. `List.len`, `String.parseInt`,
   `toInt` and `toLower` already had help lines that name the form; the
   models still wrote them first, which only the docs can change.
2. The skill's core rule 16 (15 then): how a command-line program
   reads standard input and its arguments, writes to standard error,
   ends with a status, and reads a number.

Each step was measured against a fresh baseline, `--docs skill`, 12 tasks
by 3 runs, all three at once on a build host. Round 0's numbers do not compare:
lsc and two task prompts changed since, and the CLI there gives `sonnet`
and `haiku` other models, so the models are named by id here, as round
0's were: `claude-sonnet-5-5` and `claude-haiku-5-5`. "Repeats" is the
spread of the climbing rule. Median output and attempts are over the
passing runs, as in round 0. There were no eval errors.

| Model | lsc and skill | Runs passed | First try | Median tokens | Repeats | Median output | Median attempts | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Sonnet | main, 5bb0a6b7 | 25/36 | 0 | 25,167 | 24,712 to 27,591 | 1,846 | 4 | $9.68 |
| Sonnet | 1. help lines | 33/36 | 0 | 19,128 | 15,842 to 20,260 | 1,989 | 4 | $7.48 |
| Sonnet | 1 and 2 | 32/36 | 11 | 9,446 | 9,362 to 9,450 | 1,536 | 2 | $6.08 |
| Haiku | main, 5bb0a6b7 | 12/32 | 0 | failed | failed, all three | 5,000 | 5 | $26.27 |
| Haiku | 1. help lines | 19/36 | 0 | 48,031 | 42,335 to 54,401 | 4,074 | 4 | $20.78 |
| Haiku | 1 and 2 | 29/36 | 7 | 19,284 | 13,872 to 20,851 | 3,899 | 2 | $14.94 |

1. Both steps are kept. Together they cut Sonnet's median from 25,167
   tokens to 9,446, raise its passing runs from 25 to 32 and its
   first-try passes from 0 to 11, and halve its attempts. Haiku went
   from 12 passing runs, with 7 of its 12 tasks failed and so no
   median, to 29 of 36 at 19,284 tokens. Its baseline stopped at the
   `--max-usd 25` cap 4 runs short; had all 4 passed, it would still
   trail the help lines' 19.
2. The help lines alone cut Sonnet's median by 6,039 tokens, twice the
   baseline's spread of 2,879, and passed 8 more runs. They work after
   the first try: `stdio.readText` still failed first 11 times, but the
   `readText` on a Stream that followed it 15 times in the baseline did
   not come once. The median output of the passing runs rose, from 1,846
   to 1,989, because the 8 runs that now pass are the long ones; the
   output of all 36 runs fell, from 95,911 tokens to 83,479.
3. The skill rule cut the median by half again, and the misses it names
   (`stdio.readText`, `proc.exit`, `args.get`) did not come at all. Its
   pass count, 32 against 33, holds within the noise: five tasks moved
   by one run, two up and three down.
4. The top failures left with both, the next round's list: `..` in a
   `for` (5), `text.split` on the `IoError | String` that `readText`
   gives, without `!` (3), `m.set(k, v)` on a Map (3), `s.reverse()`
   (3), `unknown type ProcError` (3), `proc.run` (3), and for Haiku `#`
   comments (4), `char` as a type (4), and replies that ask for
   `lsc doc json` instead of a program (json-config passed 0 of 3).
5. Cost is the list price the CLI reports. With the aborted first try
   at the model aliases, round 1 cost about $105: $85 for
   these six rows and $20 for the aborted try.

### Round 0, Nov 5 2026: the baseline

lsc at forge/main c20e4654 with the agents' skill (the
`lsc/lane1-skill` branch), on the Mac, with the tasks as of af3ee650
(two prompts were made clearer after: `sum-args` and `word-freq`). 12
tasks, 3 runs each. Median tokens is the median of the task medians;
median output is the median over the passing runs. There were no eval
errors.

| Model | Docs | System prompt | Runs passed | First try | Median tokens | Median output | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Sonnet | both | 33,767 bytes | 36/36 | 36 | 17,343 | 1,182 | $0.86 |
| Haiku | both | 33,767 bytes | 36/36 | 33 | 19,542 | 3,199 | $0.10 |
| Sonnet | skill | 6,015 bytes | 30/36 | 1 | 21,726 | 2,202 | $4.60 |
| Haiku | skill | 6,015 bytes | 11/36 | 0 | failed | 3,112 | $0.66 |
| Sonnet | none | 63 bytes | 0/36 | 0 | failed | - | $7.63 |
| Haiku | none | 63 bytes | 0/36 | 0 | failed | - | $0.66 |

1. With the guide, both models write every task, nearly always at the
   first try. The system prompt, the skill and the guide, is about 15,400
   of Sonnet's 17,343 tokens.
   This task set is too easy to tell small changes to the guide apart:
   round 1 adds harder tasks.
2. The guide pays for itself: with the skill alone, Sonnet's median was
   21,726 tokens against 17,343 with the guide, and 6 of its 36 runs
   failed.
3. Without docs no model wrote one working program in 6 attempts. Names
   from other languages fail first: `str`, `len`, `read_stdin`, `spawn`,
   and Python's or Rust's syntax.
4. The top failures with the skill alone are the first help lines to
   write: `stdio.readText` and `Stream.readText` or `readAll` (29),
   `proc.exit` (9), `args.get` and `args.at` (7), `List.len` (9),
   `String.parseInt` and `toInt` (6), and `toLower` (3). None of them has
   a did-you-mean that names the LightScript form yet.

## Frozen first-pass export and offline replay

The same executable supports opt-in `--export` and `--replay` modes without
provider calls or retries. See [the offline receipt guide](token-eval-offline.md)
for the manifest, supported HTTP envelope, candidate policy, native usage and
frozen-denominator report. This is not Claude repair parity.
