# The timings log

`lsc` records how long each `fmt`, `check`, `build`, `run` and `test`
took, one JSON line per command, in a local file, for analysis: how fast
lsc builds and formats can then be read, not measured by hand from
transcripts and CI logs. `lsc stats` reads it ("lsc stats", below); the
fleet's collection is its own PR.

Nov 15 2026, on timing `lsc fmt` by hand over
100 PRs: "yikes this implies we dont have any observability such that we
could just check the stats. lets get on that too ofc!"

## Takeaways

1. Each `lsc fmt`, `check`, `build`, `run` and `test` appends one line to
   `$XDG_STATE_HOME/lightscript/timings.jsonl`, or
   `~/.local/state/lightscript/timings.jsonl`, beside the diagnostics log
   ([a2-diagnostics-log.md](a2-diagnostics-log.md)).
   An `lsc test` line holds the phases of the native test builds it
   ran, summed by phase: each build child hands its measures to its
   parent (`LSC_TIMINGS_MEASURES`) and writes no line of its own.
2. A record holds measurements, the command's result, and lsc's, the
   repo's, the host's and the lane's names; never source text, an
   argument, a file name or a path. The repo label is the sanitized
   basename of the parsed remote URL's path, as `lightscript`;
   authority, query and fragment are excluded, and malformed or
   unsupported config values (an unterminated quote, an unknown escape,
   a continued line, a bracketed scp host) are omitted.
3. `LSC_TIMINGS_LOG=off` turns the log off. With logging off, no
   context is gathered, no measures are delivered and no record is
   written; the start and end clock reads and the loader's line-total
   bookkeeping still occur. Another nonempty value is the log's path;
   unset or empty, the default. Missing directories are created through
   held parents with requested mode 0700, reduced by the process umask;
   each directory created, or found made by another writer meanwhile, is
   checked for ownership and absence of group or other permission bits
   (the existing directory the walk starts from is not checked). The log's folder is then opened and held, and
   the write uses that held folder only. The held folder must belong to
   this user. The default directory must have no group or other
   permission bits; a named directory must have no group or other write
   bits (0755 is fine). Existing modes are never tightened: a folder or log wider than
   that gets no record and is left as it is. These mode checks constrain Linux POSIX access
   ACLs (the group bits are the ACL's mask); macOS ACL grants are not
   checked. Ancestors created, or found made by another writer, during
   the directory-creation walk are checked; other ancestors are not
   checked. Writes use the checked, held log folder regardless of later
   path changes. A log directly under `/` is refused when this user
   does not own `/`; root can pass this check. In the held folder the
   log is opened by its name alone (a link, FIFO or folder there is
   refused, without waiting). A new log is created exclusively at
   exactly 0600. The held log must be regular, owned by this user, and
   have no group or other permission bits; otherwise no record is
   written and its mode remains unchanged. macOS ACL grants are not
   checked.
   The repo's cargo tests set `LSC_TIMINGS_LOG=off`
   (.cargo/config.toml).
4. A logging error never replaces the command's output or result,
   though directory creation, exclusive log creation or rotation may
   already have happened; exact-mode adjustment applies only to an
   exclusively created new log. The record starts no git child
   and reads no file of lsc's own: the repo and head come from the
   `.git` files above the working directory, only from a `.git` and
   regular files this user owns, each at most 64 KiB (`packed-refs`, 128
   KiB), so a FIFO or a huge file there is skipped. Gathering the
   repo, host and lane, and opening the log's folder and the log, runs
   as a task beside the command, and the record waits for it; on a `fmt --check` of one file, which waits on almost
   nothing, the record added 0.65 to 0.93 ms through the front door in
   the measured rounds (0.80 ms at the head with the held log), which bound no worst case.
5. Each append or rename holds the opened inode's record lock (the
   log's first byte), released before the log is closed. After rotation,
   the writer unlocks and reopens the current name before attempting the
   append. Before each append and rotation the held log must still be
   the file at the name (device and inode). A stale descriptor is
   reopened before this writer applies its own limit to the current log;
   a smaller limit can cause another rotation. At 8 MiB (`LSC_TIMINGS_LOG_MAX_BYTES`)
   a log with something in it is renamed to `timings.jsonl.1` (where
   `.1` is a regular file of this user's or confirmed missing) and the
   record starts a new log; an empty log takes the record whatever the
   limit, so a limit of 0 still writes every record. The log keeps at most about 16 MiB, some 40,000
   commands.

## A record

```json
{"v":1,"time":1794460000,"source":"lsc","lsc":"0123456789abcdef","command":"build","repo":"lightscript","head":"<40 hex digits>","files":352,"lines":281734,"wall_ms":1870,"phases":{"load":120,"cache":8,"parse":210,"typecheck":480,"prepare":160,"instantiate":40,"bind":90,"units":30,"lower":300,"encode":250,"link":120,"store":20},"cache_hits":0,"cache_misses":1,"exit":0,"host":"example-host","lane":"example-lane"}
```

| Field | What it is |
| --- | --- |
| `v` | The record's version, 1. |
| `time` | When the command ended, in Unix seconds. |
| `source` | `lsc` for a line lsc writes; `transcript` and `ci` are kept for a planned backfill from transcripts and CI logs. |
| `lsc` | The first 16 hex digits of lsc's code digest (home.lsc, `codeDigest`), which names a release without reading lsc's own file; `dev` for a build with none. |
| `command` | `fmt`, `check`, `build`, `run` or `test`. |
| `repo`, `head` | The repo's name and its head commit, where the working directory is in one. A repo with no remote has no `repo`; one whose branch's ref is only in a `packed-refs` over 128 KiB has no `head` (reading lightscript's 609 KB one would cost about half of the record's millisecond). |
| `files`, `lines` | The source files the command read and their lines, as the loader counts lines (a last line with no line break counts): for a native `build` and for `check` without `--each`, every module's, the standard library's included, counted as the load passes, so a check that then fails has them too; for `fmt`, the files it read; for `test`, `files` counts the test entries discovered before filtering, settled ones included, and there is no `lines`. A count lsc did not take is left out, and 0 is a count. `run` currently has neither (its parent and its compiler children both read sources); `check --each` has its children's, summed: each child hands its measures to the parent, which writes one record (compiler/lsc2/check_each.lsc, `eachMeasuresSent`); and neither has a build for node, js or dom, nor a check that failed before it read a source. |
| `wall_ms` | The whole invocation, from lsc's start to the record, after the front door: where `lsc` runs `build`, `check` or `fmt` in a child so that a stand-aside is an error (front.lsc, `wrappedRun`), the child hands its measures to the outer lsc, which writes the one record with its own time and status. For `run` and `test`, this includes the program and the tests. |
| `phases` | Milliseconds by phase, each sent as the phase completes: a native `build`'s are the ones `--timings` prints for its phases (compiler/lsc2/timings.lsc), `load`, `cache`, then on a miss `parse` to `link` and `store`, but not `--timings`' own whole-build line; `check`'s is `check` (for `check --each`, its children's, summed); `run`'s are `build` (or `parse` on a hit) and `run`; `test`'s are the sums of its native builds' phases, `parse` to `link` and `write`, for the builds that ran (a cache hit runs none); summed over builds that ran at once, they can exceed `wall_ms`. A phase that ran twice is summed. |
| `cache_hits`, `cache_misses`, `cache_off` | The executable build cache's decision for `build`, and the run cache's for `run`, as hit, miss or off, recorded where it is made, whether or not the build then succeeds; their own logs are `LSC_BUILD_CACHE_LOG=1` and `LSC_RUN_CACHE_LOG=1`. |
| `encode_differed` | For a native x86_64 `build`, the kept units lsc2's encode cache encoded again as its sample check and found differ from what it kept, so the build encoded every unit afresh and printed a warning. Left out when 0. Any record with it means an encode cache key misses an input: tell lsc2's owners. |
| `early_cutoff_verified`, `early_cutoff_units_compared`, `early_cutoff_units_kept`, `early_cutoff_mismatch` | For a native x86_64 `build` whose encode cache keyed by encoding's reach digest (`LSC_EARLY_CUTOFF`). Under early cutoff a build encodes again and compares about one kept byte in 50, drawn unit by unit in each part by the encoder's own reach digest, the build's seed and the part's first kept unit (the encode cache's log line names the encoder and the seed), so each build draws other units and the bytes compared hold whichever units an edit changed; under `verify`, every kept unit. As without the cutoff, one kept unit in 32 more is compared too (`keepSample`), and those compares are not in these counts. `early_cutoff_verified` is 1 where the cutoff's sample compared any kept unit, `early_cutoff_units_compared` how many it compared, and `early_cutoff_units_kept` how many kept units the build's pack held for it, so the fleet's compared over kept reads the sample's reach in units (the share is by bytes, about 2% under `on`, and small parts are drawn in only some builds; 100% under `verify`). `early_cutoff_mismatch` is the kept units that differed, by either sample. Each is left out when 0. A mismatch also prints an `EARLY-CUTOFF-MISMATCH` line, turns early cutoff off in that encode cache (its `early-cutoff-off` file) until someone removes the file, and fails the build in CI and on our own runners (`fixInCi`); the nightly bench sums the four over the fleet's last day and mails the language and CI owners on any mismatch, or when it can't read the fleet's folder (bench/nightly/cutoff.lsc). |
| `check_cutoff_compared`, `check_cutoff_mismatch`, `check_cutoff_skipped`, `check_cutoff_capped` | For an `lsc check` (`check --each` included: its children's, summed) or a build whose check cache keyed its runs by the checker's reach digest (`LSC_CHECK_CUTOFF`): `check_cutoff_compared` is the kept check runs the check read back and also checked afresh to compare (1 in 50 by a hash of the checker's digest, the run's group name and its first function's name, within a budget of a 50th of the check's functions and at least 64, and of 250 ms of checking again; every one under `verify`; unset, only in CI and on our own runners, and never under `keys`), `check_cutoff_mismatch` those that differed, `check_cutoff_skipped` the drawn kept runs left unchecked past the functions' budget, and `check_cutoff_capped` those left past the time cap. Left out when 0. A mismatch also prints a `CHECK-CUTOFF-MISMATCH` line, turns the check cutoff off in that cache (its `check-cutoff-off` file) until someone removes the file, and fails the check in CI and on our own runners (`fixInCi`); elsewhere the check starts over under lsc2's own identity. The nightly bench sums all four beside the encode cache's, mails the language and CI owners on any mismatch, notes a day whose skipped or capped runs outnumber its compared ones, naming which, and notes a day with no compare at all (bench/nightly/cutoff.lsc). |
| `check_loop_barriers` | For an `lsc check` or a build whose check cache replayed kept runs: the times the check's loop applied the deferred tables of the hits before it ahead of a run that reads the state (a drawn kept run the check cutoff takes, an entry whose ids moved, a miss), rather than all at once in tasks at the barrier after the loop. A drawn run past the cutoff's budget or time cap replays as a plain hit and adds none. Left out when 0. A high count on an edit check means its hits' largest tables were applied serially. |
| `rest_reuse_modules`, `rest_reuse_kept`, `rest_reuse_verified` | For an `lsc check` or a build whose check kept rest lists between builds (`LSC_REST_REUSE`, rest_reuse.lsc): the modules it keyed, those whose rest lists it read from the last build's, and, under `verify` (the default in CI and on our runners), those same modules checked against gathering every list. Left out when 0. `rest_reuse_verified` is the evidence the 7 days of `verify` count before builds turn `on`. |
| `iface_agree`, `iface_key_only`, `iface_iface_only`, `iface_text`, `iface_new` | For a native `build` of modules under `LSC_MODULE_INTERFACES=verify` (the default in CI and on our runners; compiler/lsc2/interfaces.lsc), one count per module against the last build of the same program: `iface_agree`, its check stamp and its interface reads both stayed or both moved; `iface_key_only`, its stamp moved while neither its text nor any read of an import did (the module stamp over-invalidates, or the interface misses an input); `iface_iface_only`, a read moved and the stamp did not (the interface over-covers, or the module stamp misses a read, as a leaf body the inliner copies); a read has two parts, the check part (what the check key needs: no leaf body, and the checker's wait bits of the `pub` functions it reads, with a `the method waits` entry for the waits no name reaches) and the inline part (the leaf bodies the module inlines), and an IFACE-ONLY line names which of them moved. The module stamp keys nothing today (docs/lsc2-closure-keys-survey.md, section 3). `iface_text` counts the modules compared to nothing because their own text moved, and `iface_new` those the last build had no record of, so a record with any of the five shows the verify ran, and agree plus key-only plus iface-only is what it compared. Each is left out when 0; lsc-build-why sums them from the timings logs (the nightly does not), and each disagreement is a `lsc build: interfaces: KEY-ONLY` or `IFACE-ONLY` line under `LSC_BUILD_CACHE_LOG=1`. The verify's `interfaces` phase (`--timings`, and `phases` here) is its own time in its tasks, which run beside the build's other phases (the first beside instantiate, bind and lower, the second, after lowering, beside the encode and link), and the build waits for both before it returns, so it adds wall time only where a task outlasts the phases it ran beside, which it overlaps. |
| `exit` | The status `main` returned: an error, `Usage` included, is 1. The runtime's own failure to write the command's output after `main` returns (1, or 141 for a closed pipe) is not seen. |
| (none) | A refusal before the command (a flag the command does not take) is recorded too. A child lsc started for its own work, as `run`'s check, writes no record: its time is in its parent's. |
| `host` | The host's name. |
| `lane` | `PO_AGENT`, else `LSC_AGENT`, as a label, else the agent lane of a user named `clip-<lane>`; absent otherwise. |

## Reading it

`lsc stats` gives p50, p90, p99, max and the count over the fleet's
records or, with `--local`, this host's log. The fleet's records come
from the hourly collector (the telemetry collector, its own PR), which copies
every host's new lines to three collector hosts and to the release
bucket's `telemetry/lsc/` prefix. Any file of records can also be read
with `lsc json`.

## lsc stats

```sh
lsc stats                          # the fleet's last 24 hours, by command
lsc stats --since 7d --by host     # a week, by host and command
lsc stats --repo lightscript --command build
lsc stats --local --since 2h       # this host's own log
lsc stats --file a.jsonl --file b.jsonl --by source
```

1. Each row is one command, and with `--by repo`, `host`, `lane` or
   `source`, one value of that field too (`-` where a record has none).
   Its columns are `n` and the wall time's p50, p90, p99 and max in
   milliseconds, by nearest rank. A last line says how many records, from
   how long, in how many files.
2. By default it reads the `*.jsonl` files in
   `$XDG_STATE_HOME/lightscript/timings-fleet/`, or
   `~/.local/state/lightscript/timings-fleet/`, where the hourly collector
   mirrors the fleet's records. Where that folder is missing or holds no
   `*.jsonl` file, it says so and exits 1: pass `--local`. A folder it
   cannot list is an error that says why. A fleet file whose name ends in
   a month, `-<yyyy>-<mm>.jsonl` as the collector names them, is not read
   when that month ended at or before the `--since` window's start: it
   can hold no record in the window. A name with no month is read. When
   every fleet file is older than the window, it prints the no-records
   line and exits 0.
3. `--local` reads this host's log and its rotated `.1`; `--file` reads
   exactly the files it names (an unreadable or missing one is an error).
   A missing fleet or local file is skipped; other read failures are
   named on stderr and cause exit 1 after either the table or the
   no-records message.
4. `--since` takes minutes, hours or days, as `90m`, `24h` or `7d`
   (24h by default). `--repo` and `--command` keep only records that
   match.
5. Every line counts, so two equal records, as a no-op command run twice
   in one second writes, are two; the collector takes each record once.
   A line that is not a JSON object, has no `wall_ms` and `time` written
   as unsigned decimal integer digits (fractional, exponent and string
   forms are skipped, as a `transcript` record of the planned backfill
   may lack them), or is older than `--since` is skipped.
