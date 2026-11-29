# lsc/jobs

A durable job queue for LightScript, on River's design: one server keeps
the jobs in an append-only log, workers on any host lease them over HTTP
and run them, and callers enqueue them. A job runs at least once, so a
body names each side effect by `job.key()`, the same on every attempt.
The reference section is
docs/reference.md, "Jobs: the `lsc/jobs` package" (`lsc doc jobs`): start
there for the API, with examples.

Import it as `import lsc/jobs` with no package.lsc, or depend on it from
a package (as the `lsc-jobs` command does) with
`Dep(name: "jobs", path: "<path to>/lib/jobs", grant: [fs, clock, random, listen, net, task, proc, env, log])`,
granting what the parts you call need, and always `task`: lsc/store's log
writer spawns a task, and `task` can't be optional. The server and the worker run
native only.

## Files

- model.lsc: the jobs, their states and the rules (enqueue, fetch,
  start, heartbeat, finish, rescue, cancel, retry, prune, the trigger
  switch, backoff, unique keys), as pure functions that give the log
  records they decided; and the snapshot a compaction writes, whole
  (`State.snapshot`) or a chunk at a time (`startSnapshot`).
- schedule.lsc: periodic schedules (`Schedule`, `Calendar` in UTC); v1's
  server runs none.
- store.lsc: the log store: one line per record with its checksum,
  replayed to the last whole record; its writer (group commit) and
  compaction are lsc/store's append log (lib/store/log.lsc), and a log it
  wrote or compacted starts with lsc/store's header (format `lsc/jobs`).
  A fetch's lease and a run's end (not on the job's last attempt) are
  answered once written and synced with the next commit or within 50 ms;
  enqueue, start and a last-attempt end wait for their sync (kill switch
  `ServeConfig.sync_every_change`, `JOBS_SYNC_EVERY_CHANGE=1`).
- protocol.lsc: the wire types of the worker API, the admin socket and
  their protocol version.
- client.lsc: `Client` and `enqueue`, which retries a call the server
  refused for now or never answered.
- server.lsc: the server's config (`ServeConfig`, `Caller`, `Follower`)
  and its pure parts: tokens, the forge hint, the flood limit, the sudo
  rule.
- servecore.lsc and serve.lsc: the server itself, `serve`: the state's
  owner, the worker port, the forge port and the admin socket.
- worker.lsc: the worker, `WorkerConfig`, `Runner`, `JobCtx` and `work`.
- unitkind.lsc: `HostKinds`, a fleet host's kinds: `unit` (start one of
  the host's units through `lsc/svc` and wait for its run), `ping`, and
  the discard and flood notices sent with the mail tool.
- backstop.lsc: the backstop (`Backstop`, `backstopBegin`,
  `backstopEnd`, `decide`), the check a follower's own timer run
  makes first, so its 5-minute timer becomes a 30-minute backstop while
  the host's worker is live; backstop.test.lsc is its unit test.
- tests/: the package's other cases, one file per part (main.lsc lists
  them; sync_cases.lsc, the deferred syncs under the power-loss layer), the server and the client over loopback, and the worker's loop
  against fakes of the server, systemctl and the mail tool.
- harness/storebench/: the log store's benchmark, jobs a second through
  group commit, and a compaction and a replay from the file at the 64 MiB
  limit.
- harness/snapbench/: the core's longest stall while a compaction's
  snapshot is built, one-shot against a chunk at a time, at 500,000 and
  1,200,000 jobs by default.
- harness/leasescan/: where a lease's core time goes as finished jobs
  pile up: each model call of a worker's round, on a state owned alone,
  aliased or with one shared coalesce key, and the minute's prune by its
  index against the walk it replaced.
- harness/replaybench/: a replay's time and resident memory at size,
  with jobs ending in a realistic order.
- harness/prunecheck/: the prune's index checked against the walk on a
  COPY of a server's state folder, at now, a day and a week later; exits
  1 when they differ. Never point it at the live folder.

## Testing

Tests and builds run on a build host, never on the Mac:

```
lsc test lib/jobs
```

The harnesses run the same way:

```
lsc run lib/jobs/harness/storebench/ -- [jobs] [in-flight]
lsc run lib/jobs/harness/snapbench/ -- [chunk] [jobs...]
lsc run lib/jobs/harness/leasescan/ -- [sizes...]
lsc run lib/jobs/harness/replaybench/ -- [sizes...]
lsc run lib/jobs/harness/prunecheck/ -- <copy of /var/lib/lsc-jobs>
```

CI runs none of them, but builds each one for any change under lib/
(tests/lib_harnesses.rs), so a harness that stops building fails the
pull that broke it.

leasescan replaced leasebench, the lease's cost in the model alone.

## Tools

The tools below are not part of this package and stay outside the public
copy; this is what they do. Their own README, beside them, has their
paths and build steps.

- The command, `lsc-jobs`: `serve` (the jobs server),
  `work <host>` (a host's worker), `ls`, `cancel`, `retry`, `triggers
  [off|on [<follower>]]` (the kill switch) and `ping [<host>]`. Its
  fleet.lsc holds the fleet's server config (its followers and callers),
  its work.lsc each host's worker.
- The deploy units, the jobs server host's systemd units: the server
  (jobs-serve.service), its two tailnet sockets and their proxies to its
  loopback ports (jobs-worker.socket and .service for the worker API,
  jobs-forge.socket and .service for the forge's webhook), the worker
  (lsc-jobs-worker.service), the server's and the worker's failure mail
  (jobs-serve-failed.service, lsc-jobs-worker-failed.service), and the
  sudoers rule that lets the agent user pull the kill switch
  (jobs-agent-lsc.sudoers).
- The benchmarks (`bench`): the latency and throughput benchmarks on one host over
  loopback, the server, the workers and the enqueuers as separate processes:
  `latency`, from `enqueue` returning to a body's first line (median,
  p90, p99), and `throughput`, no-op jobs a second through one server
  and 8 workers, with the backlog curve. `throughput` also samples, once a
  second, the CPU time of the server and of every process the bench
  started, and the host's /proc/stat, into
  cpu.tsv and, per server second, cpu-seconds.tsv. It judges each second
  under its bar as void or failed:
  - void: the server was descheduled on a busy host. Its CPU that second
    was under half its median second outside a compaction, and the
    host's other work (its busy ticks less the bench's own processes:
    server, workers and enqueuers) was over half the host's CPUs, or its
    steal over a tenth of them;
  - failed: any other second under its bar.
  It prints FAIL on any failed second, VOID on any void one, and PASS
  otherwise, plus a `cpu:` line that counts each. It exits 0 when its
  benchmark's bar holds, 1 when it doesn't (VOID included: a void run is
  repeated), and 2 on a usage error.
- The kill tests (`killtest`): `drive` SIGKILLs the server
  every 20 to 40 s and a worker every 5 to 15 s while it enqueues and
  posts forge events, then checks that every accepted job completed,
  each effect exists once, no two runs of one coalesce key overlapped,
  and a killed run started again within 45 s.

Both run on one build host, built as their README says: `./bench latency
--dir <new empty folder>` or `./bench throughput --dir <new empty
folder>`, and `./killtest drive --dir <new empty folder> --log-limit
524288`, so the server compacts under kills.

The kill switch on the jobs server's host, which sends every follower back to its own
timer within a minute:

```
sudo -u lsc-jobs /usr/local/lib/jobs/lsc-jobs triggers off [<follower>]
```

Under sudo, a caller other than root runs only `triggers off|on [<one
follower>]` and `help`; root runs the rest (`jobs.sudoRefusal`).

## Alerts

What tells someone the queue on the jobs server's host is in trouble, and who reads it:

- **Failure pages:** jobs-serve-failed.service and
  lsc-jobs-worker-failed.service mail the queue's owner once systemd has spent
  the server's or worker's restarts. They send as the host's alerts name, the mail
  tool's name homed on that host, with `--force`, so a page to a reader between runs
  waits for its next run.
- **A host health check** (every minute on the jobs server's host): server down, a run past its lease with no rescue, the oldest
  due job over 10 minutes, or the state folder under 10% free. It reads
  the server's /run/lsc-jobs/health.json, probes the worker port, and mails
  the queue's owner and its users hourly while an alert lasts. A copy that
  the mail tool refuses because its reader is between runs is sent again with
  `--force`.

**Who reads them, and when that must change:** today the
pages and alerts go to readers that may be between runs, so one can wait hours
to be read. That's acceptable while every user of the queue keeps a
backstop: the release followers still run on their own timers, so an outage
costs at most one timer period (lsc-follow's 5 minutes). **Before the first
user that has no backstop depends on the queue,** add an always-on reader to
the recipients (the failure pages' `--to`, and the health check's
recipients): today that is an always-on agent that reads its
mail between runs. Ask it first, since its mailbox is busy.
