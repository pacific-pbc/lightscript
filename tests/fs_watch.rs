//! Stdlib S2-02: `w <= fs.watch(path)`,
//! `fs.watch(dir, recursive: true)` and `e <= w.next()`, a wait for the
//! next change to a file, a directory or a tree, as a `WatchEvent`
//! (docs/m11-files.md, "Watching a path"). Each test starts a watcher
//! program, waits for its `ready` line, changes the path from this
//! process, and reads the events the program prints, one a line: the kind
//! and the path, with the watched path shown as `@`, and for "renamed" the
//! old path first; `null` once the watch ends or is closed. Each runs on
//! native and, when node is on the PATH, on node too
//! (jsgen-runtime-watch.js), and both must print the same lines.
#![cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
))]
#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/readable.rs"]
mod readable;
#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
))]
#[path = "support/lsc2.rs"]
#[allow(clippy::duplicate_mod)]
mod shared_lsc2;
#[path = "support/traced.rs"]
mod traced;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::time::Instant;

/// Watches its first argument, recursively when the second is `-r`, and
/// prints `ready`, then each event `next` gives, until null.
const WATCHER: &str = "\
fn main[args, fs, log]():
  path = args.list().get(0) ?: \"\"
  recursive = (args.list().get(1) ?: \"\") == \"-r\"
  w <= fs.watch(path, recursive: recursive)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  while true:
    e <= w.next()
    if e is null:
      _ <= log.out(\"null\")
      return
    from = e.from
    if from is str:
      _ <= log.out(e.kind + \" \" + from + \" \" + e.path)
    else:
      _ <= log.out(e.kind + \" \" + e.path)
";

/// Watches its first argument and prints `ready`, waits while the test
/// changes the tree, until the test makes `<path>.go` beside it (until
/// 60 s have passed by the clock), then takes the events that waited:
/// `created`, `removed` and `renamed` ones are counted, any other is
/// printed after the counts so far, and a wait with nothing ends it, with
/// the counts: 1 s, or 120 s while fewer than the expected count have
/// come (below). A ticker task measures how late its 10 ms sleeps wake
/// while the events are taken, which is how long a pass held the event
/// loop (an earlier review: 2.9 s natively and 1.2 s on node for a
/// burst of 20,000 names).
///
/// With `-lag`, after the counts come `lag <ms>`, the worst sleep's lag,
/// then a `late <ms> <start> <end>` line for every sleep that woke 1 s
/// late or more, its start and end by `clock.monoNs` (CLOCK_MONOTONIC on
/// Linux on both targets, tests/clock_mono.rs), its lag from those same
/// two readings, then `lags done`. The program then waits for the test to
/// make `<path>.end` (until 60 s have passed) before it ends, so the test
/// can read its counters while it still runs. A count after `-lag` is how
/// many events the test makes: until that many have come (or one of
/// another kind, such as "overflow"), a wait of 120 s with nothing ends
/// it, not 1 s, and then the 1 s wait catches any beyond them. A pass over
/// a new directory of 20,000 names lists it before its first "created",
/// and that took past 1 s under a tracer (node, a CI host) and under load
/// (main run de00a0c9, "1 created"), so the 1 s wait ended before its
/// names came; how late the ticker woke is what says whether the pass
/// held the loop, not how long the names took.
const SLEEPER: &str = "\
fn ticker[clock](stop: Channel<int>) -> List<str>:
  let worst = 0
  mut late: List<str> = []
  while true:
    a = clock.monoNs()
    await clock.sleepMs(10)
    b = clock.monoNs()
    lag = b.sub(a, saturate) / 1000000
    if lag > worst: now worst = lag
    if lag >= 1000: now late.push(f'late ${lag} ${a} ${b}')
    s <= stop.tryReceive()
    if s is int: break
  mut out: List<str> = [f'lag ${worst}']
  for line in late:
    now out.push(line)
  out

fn counts(created: int, removed: int, renamed: int) -> str:
  f'${created} created, ${removed} removed, ${renamed} renamed'

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  lag = (args.list().get(1) ?: \"\") == \"-lag\"
  parsed = int.parse(args.list().get(2) ?: \"0\")
  want = if parsed is int: parsed else: 0
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  waiting = clock.monoMs()
  while clock.monoMs() - waiting < 60000:
    found <= fs.exists(path + \".go\")
    if found is bool:
      if found: break
    await clock.sleepMs(20)
  stop = Channel<int>(capacity: 1)
  tk = task ticker(stop)
  let created = 0
  let removed = 0
  let renamed = 0
  let other = false
  while true:
    seen = created.add(removed, saturate).add(renamed, saturate)
    short = other or seen >= want
    quiet = if short: 1000 else: 120000
    e <= w.next(timeout_ms: quiet)
    if e is WatchEvent:
      if e.kind == \"created\":
        now created = created.add(1, wrap)
      elif e.kind == \"removed\":
        now removed = removed.add(1, wrap)
      elif e.kind == \"renamed\":
        now renamed = renamed.add(1, wrap)
      else:
        now other = true
        _ <= log.out(counts(created, removed, renamed) + \", then \" + e.kind + \" \" + e.path)
    else:
      break
  _ <= log.out(counts(created, removed, renamed))
  sent <= stop.send(1)
  lines <= tk
  if lag:
    for line in lines:
      _ <= log.out(line)
    _ <= log.out(\"lags done\")
    ending = clock.monoMs()
    while clock.monoMs() - ending < 60000:
      ended <= fs.exists(path + \".end\")
      if ended is bool:
        if ended: break
      await clock.sleepMs(20)
";

/// A task waits in `next` while main closes the watch: the wait ends with
/// null, and a later `next` gives null at once.
const CLOSER: &str = "\
fn waiter[log](w: Watch) -> null:
  e <= w.next()
  if e is WatchEvent:
    _ <= log.out(\"waiter \" + e.kind)
  else:
    _ <= log.out(\"waiter null\")
  null

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  t = task waiter(w)
  await clock.sleepMs(200)
  now w.close()
  <= t
  again <= w.next()
  if again is WatchEvent:
    _ <= log.out(\"after \" + again.kind)
  else:
    _ <= log.out(\"after null\")
";

/// Watches its first argument and prints how many descriptors the process
/// holds, the first event, whether a read of `f0000` in it works, and the
/// event for `sub/new`, which it then makes (macOS's descriptor budget).
#[cfg(target_os = "macos")]
const BUDGET: &str = "\
fn main[args, fs, log]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  names <= fs.list(\"/dev/fd\")
  if names is List<str>: _ <= log.out(names.length().text())
  e <= w.next(timeout_ms: 5000)
  if e is WatchEvent: _ <= log.out(e.kind + \" \" + e.path)
  text <= fs.readTextStrict(path + \"/f0000\")
  _ <= log.out(f'a read works: ${text is str}')
  wrote <= fs.writeText(path + \"/sub/new\", \"x\")
  made <= w.next(timeout_ms: 5000)
  if made is WatchEvent: _ <= log.out(made.kind + \" \" + made.path)
";

/// A writer task makes 1,500 files in its first argument, a millisecond
/// apart now and then, and prints `ready` first; meanwhile main starts a
/// task that takes one event from the watch they share and passes it on
/// at once, with no wait (`trySend`), sleeps 0 to 3 ms, and cancels it,
/// again and again for up to 5 seconds, and then takes what is left. It
/// prints how many files were made, how many came as "created", and how
/// many came twice. The task passes its event on rather than returning
/// it: once `next()` gave it, the event is the program's, and natively
/// the end of the task's call is a stop point whose result `h.cancel()`
/// discards (docs/m11-files.md, "Watching a path", item 4.3).
const CANCELLER: &str = "\
fn one(w: Watch, out: Channel<str>) -> int:
  e <= w.next()
  if e is WatchEvent:
    s <= out.trySend(e.kind + \" \" + e.path)
    return 1
  0

fn writer[fs, clock](dir: str, n: int) -> int:
  let i = 0
  while i < n:
    r <= fs.writeText(dir + \"/f\" + i.text(), \"x\")
    if i % 4 == 0: await clock.sleepMs(1)
    now i = i.add(1, wrap)
  i

fn main[args, fs, log, clock, task]():
  dir = args.list().get(0) ?: \".\"
  n = 1500
  w <= fs.watch(dir)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  wr = task writer(dir, n)
  out = Channel<str>(capacity: 100000)
  mut seen = Map<str, int>()
  start = clock.monoNs()
  let rounds = 0
  while seen.length() < n and (clock.monoNs() - start) / 1000000 < 5000:
    h = task one(w, out)
    await clock.sleepMs(rounds % 4)
    r <= h.cancel()
    let more = true
    while more:
      v <= out.tryReceive()
      if v is str:
        if v.startsWith(\"created \"): now seen[v] = (seen.get(v) ?: 0).add(1, wrap)
      else:
        now more = false
    now rounds = rounds.add(1, wrap)
  made <= wr
  while true:
    e <= w.next(timeout_ms: 1000)
    if e is WatchEvent:
      if e.kind == \"created\":
        k = e.kind + \" \" + e.path
        now seen[k] = (seen.get(k) ?: 0).add(1, wrap)
    else:
      break
  let twice = 0
  for k in seen.keys():
    if (seen.get(k) ?: 0) > 1: now twice = twice.add(1, wrap)
  _ <= log.out(f'${made} made, ${seen.length()} created, ${twice} twice')
";

/// Many tasks share one recursive watch of its first argument, made with
/// 10 directories, `d0` to `d9`: 3 readers loop on `next()`, and 6 others
/// each start a task that takes one event and passes it on at once
/// (`trySend`), then cancel it 0 or 1 ms later, again and again, so
/// stopped tasks' events go back to the watch while the readers' passes
/// run. Meanwhile a writer makes its second argument's count of bursts of
/// 1,500 files, each burst in one directory. Once no event has come for
/// 2 seconds it prints how many files were made, how many came as
/// "created", how many came twice, and how many "overflow" came.
const RACER: &str = "\
fn reader(w: Watch, out: Channel<str>) -> int:
  let n = 0
  while true:
    e <= w.next()
    if e is null: return n
    if e is WatchEvent:
      s <= out.trySend(e.kind + \" \" + e.path)
      if s is ChannelClosed: return -1
      if not s: return -2
      now n = n.add(1, wrap)
  n

fn one(w: Watch, out: Channel<str>) -> int:
  e <= w.next()
  if e is WatchEvent:
    s <= out.trySend(e.kind + \" \" + e.path)
    return 1
  0

fn canceller[clock, task](w: Watch, out: Channel<str>, stop: Channel<int>, salt: int) -> int:
  let rounds = 0
  while true:
    q <= stop.tryReceive()
    if q is int: return rounds
    h = task one(w, out)
    await clock.sleepMs(rounds.add(salt, wrap) % 2)
    r <= h.cancel()
    now rounds = rounds.add(1, wrap)
  rounds

fn writer[fs, clock](root: str, bursts: int) -> int:
  let made = 0
  let b = 0
  while b < bursts:
    dir = root + \"/d\" + (b % 10).text()
    let i = 0
    while i < 1500:
      r <= fs.writeText(dir + \"/b\" + b.text() + \"f\" + i.text(), \"x\")
      now made = made.add(1, wrap)
      now i = i.add(1, wrap)
    await clock.sleepMs(2)
    now b = b.add(1, wrap)
  made

fn main[args, fs, log, clock, task]():
  root = args.list().get(0) ?: \".\"
  parsed = int.parse(args.list().get(1) ?: \"20\")
  bursts = if parsed is int: parsed else: 20
  let d = 0
  while d < 10:
    md <= fs.makeDirs(root + \"/d\" + d.text())
    now d = d.add(1, wrap)
  w <= fs.watch(root, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  out = Channel<str>(capacity: 1000000)
  stop = Channel<int>(capacity: 6)
  r1 = task reader(w, out)
  r2 = task reader(w, out)
  r3 = task reader(w, out)
  c1 = task canceller(w, out, stop, 0)
  c2 = task canceller(w, out, stop, 1)
  c3 = task canceller(w, out, stop, 0)
  c4 = task canceller(w, out, stop, 1)
  c5 = task canceller(w, out, stop, 0)
  c6 = task canceller(w, out, stop, 1)
  wr = task writer(root, bursts)
  made <= wr
  mut seen = Map<str, int>()
  let overflow = 0
  let quiet = false
  while not quiet:
    v <= out.receive(timeout_ms: 2000)
    if v is str:
      if v.startsWith(\"created \"): now seen[v] = (seen.get(v) ?: 0).add(1, wrap)
      if v.startsWith(\"overflow \"): now overflow = overflow.add(1, wrap)
    else:
      now quiet = true
  let j = 0
  while j < 6:
    sent <= stop.send(1)
    now j = j.add(1, wrap)
  a1 <= c1
  a2 <= c2
  a3 <= c3
  a4 <= c4
  a5 <= c5
  a6 <= c6
  now w.close()
  b1 <= r1
  b2 <= r2
  b3 <= r3
  let twice = 0
  for k in seen.keys():
    if (seen.get(k) ?: 0) > 1: now twice = twice.add(1, wrap)
  _ <= log.out(f'${made} made, ${seen.length()} created, ${twice} twice, ${overflow} overflow')
";

/// Watches its first argument and prints `ready`; then, 40 times, makes a
/// file and starts a task that takes one event, passes it on with no
/// wait (`trySend`), and works 60 ms with no wait either, and cancels the
/// task 25 ms after it started, while it works. It then takes what is
/// left in the watch and prints how many files were made, how many came
/// as "created", and how many came twice.
const STOPWORK: &str = "\
fn one[clock](w: Watch, out: Channel<str>) -> int:
  e <= w.next()
  if e is WatchEvent:
    s <= out.trySend(e.kind + \" \" + e.path)
    until = clock.monoNs().add(60000000, wrap)
    let k = 0
    while clock.monoNs() < until:
      now k = k.add(1, wrap)
    return k
  0

fn main[args, fs, log, clock, task]():
  dir = args.list().get(0) ?: \".\"
  n = 40
  w <= fs.watch(dir)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  out = Channel<str>(capacity: 1000)
  mut seen = Map<str, int>()
  let i = 0
  while i < n:
    made <= fs.writeText(dir + \"/f\" + i.text(), \"x\")
    h = task one(w, out)
    await clock.sleepMs(25)
    r <= h.cancel()
    now i = i.add(1, wrap)
  let more = true
  while more:
    v <= out.tryReceive()
    if v is str:
      if v.startsWith(\"created \"): now seen[v] = (seen.get(v) ?: 0).add(1, wrap)
    else:
      now more = false
  while true:
    e <= w.next(timeout_ms: 1000)
    if e is WatchEvent:
      if e.kind == \"created\":
        k = e.kind + \" \" + e.path
        now seen[k] = (seen.get(k) ?: 0).add(1, wrap)
    else:
      break
  let twice = 0
  for k in seen.keys():
    if (seen.get(k) ?: 0) > 1: now twice = twice.add(1, wrap)
  _ <= log.out(f'${n} made, ${seen.length()} created, ${twice} twice')
";

/// Watches its first argument, recursively, and prints `ready`; then takes
/// events for 4 seconds while a ticker task measures how late its 10 ms
/// sleeps wake, and prints how many "created" came, whether any
/// "modified" did, and the worst lag.
const STORM: &str = "\
fn ticker[clock](stop: Channel<int>) -> int:
  let worst = 0
  while true:
    a = clock.monoNs()
    await clock.sleepMs(10)
    lag = (clock.monoNs() - a) / 1000000
    if lag > worst: now worst = lag
    s <= stop.tryReceive()
    if s is int: return worst
  worst

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  stop = Channel<int>(capacity: 1)
  tk = task ticker(stop)
  start = clock.monoNs()
  let created = 0
  let modified = 0
  while (clock.monoNs() - start) / 1000000 < 4000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\": now created = created.add(1, wrap)
      if e.kind == \"modified\": now modified = modified.add(1, wrap)
  sent <= stop.send(1)
  worst <= tk
  _ <= log.out(f'${created} created, modified: ${modified > 0}')
  _ <= log.out(f'lag ${worst}')
";

/// `STORM` whose main spins for 800 ms, from 700 ms in, so for that time
/// its loop reads no hint, and the kernel's inotify queue (16,384 events)
/// fills and overflows: natively one "overflow" came in each of 6 runs.
const STALLED: &str = "\
fn ticker[clock](stop: Channel<int>) -> int:
  let worst = 0
  while true:
    a = clock.monoNs()
    await clock.sleepMs(10)
    lag = (clock.monoNs() - a) / 1000000
    if lag > worst: now worst = lag
    s <= stop.tryReceive()
    if s is int: return worst
  worst

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  stop = Channel<int>(capacity: 1)
  tk = task ticker(stop)
  start = clock.monoNs()
  let created = 0
  let modified = 0
  let stalled = false
  while (clock.monoNs() - start) / 1000000 < 4000:
    if not stalled and (clock.monoNs() - start) / 1000000 > 700:
      now stalled = true
      spun = clock.monoNs()
      while (clock.monoNs() - spun) / 1000000 < 800:
        pass
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\": now created = created.add(1, wrap)
      if e.kind == \"modified\": now modified = modified.add(1, wrap)
  sent <= stop.send(1)
  worst <= tk
  _ <= log.out(f'${created} created, modified: ${modified > 0}')
  _ <= log.out(f'lag ${worst}')
  await quietEnd(w)
  let made = false
  let wrote = false
  after = clock.monoNs()
  while not (made and wrote) and (clock.monoNs() - after) / 1000000 < 5000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\" and e.path.endsWith(\"/after\"): now made = true
      if e.kind == \"modified\" and e.path.endsWith(\"/late\"): now wrote = true
  _ <= log.out(f'after: created ${made}, modified ${wrote}')
";

/// `STALLED`, whose end, after `quiet` and `go`, waits for `x/during` to
/// come as "created", then, after `then`, for `x/later`, and counts the
/// "overflow" events meanwhile.
const STALLED_RETRY: &str = "\
fn ticker[clock](stop: Channel<int>) -> int:
  let worst = 0
  while true:
    a = clock.monoNs()
    await clock.sleepMs(10)
    lag = (clock.monoNs() - a) / 1000000
    if lag > worst: now worst = lag
    s <= stop.tryReceive()
    if s is int: return worst
  worst

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  stop = Channel<int>(capacity: 1)
  tk = task ticker(stop)
  start = clock.monoNs()
  let created = 0
  let modified = 0
  let stalled = false
  while (clock.monoNs() - start) / 1000000 < 4000:
    if not stalled and (clock.monoNs() - start) / 1000000 > 700:
      now stalled = true
      spun = clock.monoNs()
      while (clock.monoNs() - spun) / 1000000 < 800:
        pass
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\": now created = created.add(1, wrap)
      if e.kind == \"modified\": now modified = modified.add(1, wrap)
  sent <= stop.send(1)
  worst <= tk
  _ <= log.out(f'${created} created, modified: ${modified > 0}')
  _ <= log.out(f'lag ${worst}')
  await quietEnd(w)
  _ <= log.out(\"go\")
  let made = false
  let overflows = 0
  after = clock.monoNs()
  while not made and (clock.monoNs() - after) / 1000000 < 5000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\" and e.path.endsWith(\"/x/during\"): now made = true
      if e.kind == \"overflow\": now overflows = overflows.add(1, wrap)
  _ <= log.out(\"then\")
  let later = false
  then = clock.monoNs()
  while not later and (clock.monoNs() - then) / 1000000 < 5000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\" and e.path.endsWith(\"/x/later\"): now later = true
      if e.kind == \"overflow\": now overflows = overflows.add(1, wrap)
  _ <= log.out(f'after: created ${made}, later ${later}, overflows ${overflows}')
";

/// A storm the program reads while a task of its own (`hog`) holds node's
/// loop for 800 ms from 700 ms in, so the watch's next turn passes the
/// bound and node's watchers pause. At the first "overflow" it takes what
/// waits with `next(timeout_ms: 0)` until a call takes over 2 ms, the one
/// that ran the listing the "overflow" asked for, prints `listed` and
/// spins 1,500 ms, holding the loop so the watchers stay paused while the
/// test makes `between`; then it reads on, and prints whether `between`
/// came as "created".
const BETWEEN: &str = "\
fn hog[clock]() -> int:
  await clock.sleepMs(700)
  spun = clock.monoNs()
  while (clock.monoNs() - spun) / 1000000 < 800:
    pass
  0

fn main[args, fs, log, clock, task]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  h = task hog()
  start = clock.monoNs()
  let overflowed = false
  let between = false
  while (clock.monoNs() - start) / 1000000 < 6000 and not between:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\" and e.path.endsWith(\"/between\"): now between = true
      if e.kind == \"overflow\" and not overflowed:
        now overflowed = true
        let k = 0
        while k < 5000:
          b = clock.monoNs()
          f <= w.next(timeout_ms: 0)
          took = (clock.monoNs() - b) / 1000
          if f is WatchEvent:
            if f.kind == \"created\" and f.path.endsWith(\"/between\"): now between = true
            now k = if took > 2000: 5000 else: k.add(1, wrap)
          else:
            now k = 5000
        _ <= log.out(\"listed\")
        held = clock.monoNs()
        while (clock.monoNs() - held) / 1000000 < 1500:
          pass
  done <= h
  _ <= log.out(f'between ${between}, overflowed ${overflowed}')
";

/// Watches its first argument, recursively, and prints `ready`; then takes
/// events for up to 8 seconds, until `b/late` comes as "created", and
/// prints whether it came and how many "overflow" came meanwhile.
const MOVED_LATE: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  start = clock.monoNs()
  let seen = false
  let overflows = 0
  while not seen and (clock.monoNs() - start) / 1000000 < 8000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"created\" and e.path.endsWith(\"/b/late\"): now seen = true
      if e.kind == \"overflow\": now overflows = overflows.add(1, wrap)
  _ <= log.out(f'late ${seen}, overflows ${overflows}')
";

/// Watches its first argument, recursively, and prints `ready`; then holds
/// node's loop for 800 ms (a spin), so the hints of the names the test makes
/// meanwhile come in one turn, and takes events for 2 seconds more; prints
/// how many "overflow" and "created" came.
const QUEUE_BOUND: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  spun = clock.monoNs()
  while (clock.monoNs() - spun) / 1000000 < 800:
    pass
  start = clock.monoNs()
  let overflows = 0
  let created = 0
  while (clock.monoNs() - start) / 1000000 < 2000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      if e.kind == \"overflow\": now overflows = overflows.add(1, wrap)
      if e.kind == \"created\": now created = created.add(1, wrap)
  _ <= log.out(f'overflows ${overflows}, created ${created}')
";
/// Watches its first argument, recursively, and prints `ready`; then takes
/// events for up to 8 seconds, until `x/during` comes as "created", and
/// prints whether it came.
const UNLISTED: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  start = clock.monoNs()
  let seen = false
  while not seen and (clock.monoNs() - start) / 1000000 < 8000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"created\" and e.path.endsWith(\"/x/during\"): now seen = true
  _ <= log.out(f'during ${seen}')
";

/// Watches its first argument, recursively, and prints `ready`; spins for
/// a second, so what the test does then waits in the kernel's queue; then
/// takes events for up to 8 seconds, until `x/y/during` comes as "created",
/// and prints whether it came.
const UNLISTED_UNDER: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  spun = clock.monoNs()
  while (clock.monoNs() - spun) / 1000000 < 1000:
    pass
  start = clock.monoNs()
  let seen = false
  while not seen and (clock.monoNs() - start) / 1000000 < 8000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"created\" and e.path.endsWith(\"/x/y/during\"): now seen = true
  _ <= log.out(f'during ${seen}')
";

/// `UNLISTED_UNDER` with two directories under `x`: takes events until
/// `x/y1/during` and `x/y2/during` have both come as "created", for up to
/// 8 seconds, and prints whether they did.
const UNLISTED_UNDER_TWO: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  spun = clock.monoNs()
  while (clock.monoNs() - spun) / 1000000 < 1000:
    pass
  start = clock.monoNs()
  let one = false
  let two = false
  while not (one and two) and (clock.monoNs() - start) / 1000000 < 8000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"created\":
      if e.path.endsWith(\"/x/y1/during\"): now one = true
      if e.path.endsWith(\"/x/y2/during\"): now two = true
  _ <= log.out(f'during ${one} ${two}')
";

/// Watches its first argument, recursively, and prints `ready`; spins for
/// a second, as `UNLISTED_UNDER`; then takes events for up to 12 seconds,
/// until each of the `x1/y<i>/during` (1 if its second argument is `1`,
/// else 12) and `z/during` has come as "created"; prints `ys <n>` once all
/// the `y` names have, and at the end how many of them came and whether
/// the `z` name did.
const UNLISTED_MANY: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  wanted = if (args.list().get(1) ?: \"\") == \"1\": 1 else: 12
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  spun = clock.monoNs()
  while (clock.monoNs() - spun) / 1000000 < 1000:
    pass
  start = clock.monoNs()
  let ys = 0
  let z = false
  while not (ys == wanted and z) and (clock.monoNs() - start) / 1000000 < 12000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"created\" and e.path.endsWith(\"/during\"):
      if e.path.contains(\"/x1/y\"):
        now ys = ys.add(1, wrap)
        if ys == wanted: _ <= log.out(f'ys ${ys}')
      if e.path.endsWith(\"/z/during\"): now z = true
  _ <= log.out(f'during ${ys} ${z}')
";

/// The cost bench's program (`unlisted_directory_cost_per_attrib`): prints
/// `ready`, then takes events until `end` comes as "created", and prints
/// how many it took.
const ATTRIB_COST: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  let seen = false
  let n = 0
  while not seen:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent:
      now n = n.add(1, wrap)
      if e.kind == \"created\" and e.path.endsWith(\"/end\"): now seen = true
  _ <= log.out(f'end ${n}')
";

/// A ticker alone, the storm's control: prints `ready`, then for 4 seconds
/// sleeps 10 ms at a time and prints the worst wake, as `STORM`'s ticker.
const TICKER: &str = "\
fn main[clock, log]():
  _ <= log.out(\"ready\")
  let worst = 0
  start = clock.monoNs()
  while (clock.monoNs() - start) / 1000000 < 4000:
    a = clock.monoNs()
    await clock.sleepMs(10)
    lag = (clock.monoNs() - a) / 1000000
    if lag > worst: now worst = lag
  _ <= log.out(f'lag ${worst}')
";

/// The end both stalled programs share: events for 300 ms more are taken
/// and dropped, then `quiet`, so what comes after is the test's own.
const QUIET_END: &str = "\
fn quietEnd[clock, log](w: Watch):
  q = clock.monoNs()
  while (clock.monoNs() - q) / 1000000 < 300:
    _ <= w.next(timeout_ms: 50)
  _ <= log.out(\"quiet\")
";

/// A watch of one file whose main spins for 800 ms, from 700 ms in, while
/// the test alternates appends and mode changes (inotify merges only like
/// events in a row), so the kernel's queue overflows; then `quietEnd`, and
/// whether a write after it comes as "modified".
const FILE_STALLED: &str = "\
fn main[args, fs, log, clock]():
  path = args.list().get(0) ?: \"\"
  w <= fs.watch(path)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return
  _ <= log.out(\"ready\")
  start = clock.monoNs()
  let modified = 0
  let stalled = false
  while (clock.monoNs() - start) / 1000000 < 4000:
    if not stalled and (clock.monoNs() - start) / 1000000 > 700:
      now stalled = true
      spun = clock.monoNs()
      while (clock.monoNs() - spun) / 1000000 < 800:
        pass
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"modified\": now modified = modified.add(1, wrap)
  _ <= log.out(f'modified: ${modified > 0}')
  await quietEnd(w)
  let wrote = false
  after = clock.monoNs()
  while not wrote and (clock.monoNs() - after) / 1000000 < 5000:
    e <= w.next(timeout_ms: 200)
    if e is WatchEvent and e.kind == \"modified\": now wrote = true
  _ <= log.out(f'after: modified ${wrote}')
";

/// Opens and drops 20 watches of its first argument and prints `ready`;
/// then 30 tasks each open 100 watches of it, recursively, let each one's
/// node watcher start (a 20 ms wait), and drop it; then it prints
/// `dropped 3000`, and sleeps.
#[cfg(target_os = "macos")]
const DROPPER: &str = "\
fn once[fs](dir: str) -> int:
  w <= fs.watch(dir, recursive: true)
  if w is IoError: return -1
  e <= w.next(timeout_ms: 20)
  0

fn some[fs](dir: str, n: int) -> int:
  let i = 0
  while i < n:
    r <= once(dir)
    now i = i.add(1, wrap)
  n

fn ten[fs, task](dir: str) -> int:
  tasks.all:
    t0 = task some(dir, 100)
    t1 = task some(dir, 100)
    t2 = task some(dir, 100)
    t3 = task some(dir, 100)
    t4 = task some(dir, 100)
    t5 = task some(dir, 100)
    t6 = task some(dir, 100)
    t7 = task some(dir, 100)
    t8 = task some(dir, 100)
    t9 = task some(dir, 100)
  1000

fn main[args, fs, log, clock, task]():
  dir = args.list().get(0) ?: \".\"
  first <= some(dir, 20)
  _ <= log.out(\"ready\")
  tasks.all:
    a = task ten(dir)
    b = task ten(dir)
    c = task ten(dir)
  _ <= log.out(\"dropped 3000\")
  await clock.sleepMs(60000)
";

/// Watches its second argument under `fs.under` of its first.
const NARROWED: &str = "\
fn look[fs.read, log](path: str) -> null:
  w <= fs.watch(path, recursive: true)
  if w is IoError:
    _ <= log.out(\"failed: \" + w.message)
    return null
  _ <= log.out(\"watching\")
  now w.close()
  null

fn main[args, fs, log]():
  root = args.list().get(0) ?: \"\"
  path = args.list().get(1) ?: \"\"
  done <= look[fs.under(root), log](path)
";

/// This process's own folder. nextest runs each test in a process of its
/// own, so each has its own `OnceLock` and builds its programs again; in one
/// shared folder, one build's `watcher.ll` could go under another's clang
fn scratch() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fs_watch-{}", std::process::id()))
}

/// A new folder under `parent`, never reused, so nothing is removed first:
/// `<name>-<pid>-<nanos>-<counter>` (after
/// `vanished_names::scratch`). A name of the process id alone was deleted and
/// made again by each caller, which holds only while no two callers in one
/// process share a name.
fn fresh(parent: &Path, name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = parent.join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn directory(name: &str) -> PathBuf {
    fresh(&scratch(), name)
}

/// Whether node is on the PATH; node's runs are skipped without it, but
/// on CI they must run.
fn node() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path).map(|d| d.join("node")).find(|p| p.is_file());
    assert!(found.is_some() || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A program built for native, and for node when node is on the PATH.
struct Built {
    native: PathBuf,
    node: Option<PathBuf>,
}

impl Built {
    /// Each target's command for `args`, with its label.
    fn commands(&self, args: &[&Path]) -> Vec<(&'static str, Command)> {
        let mut native = Command::new(&self.native);
        native.args(args);
        let mut all = vec![("native", native)];
        if let (Some(script), Some(node)) = (&self.node, node()) {
            let mut command = Command::new(node);
            command.arg(script).args(args);
            all.push(("node", command));
        }
        all
    }
}

fn build(name: &str, source: &str) -> Built {
    let dir = scratch();
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join(format!("{name}.lsc"));
    let exe = dir.join(name);
    std::fs::write(&src, source).unwrap();
    let built =
        Command::new(lsc_test_compiler::path()).arg("build").arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "lsc build {name}: {}", String::from_utf8_lossy(&built.stderr));
    let node = node().map(|_| {
        let script = dir.join(format!("{name}.mjs"));
        let built = Command::new(lsc_test_compiler::path())
            .args(["build", "--target", "node", "--main"])
            .arg(&src)
            .arg("-o")
            .arg(&script)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "lsc build --target node {name}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        script
    });
    Built { native: exe, node }
}

fn watcher() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| build("watcher", WATCHER))
}

/// A running program and its output lines, with `root` shown as `@`. A
/// line that does not come within 20 seconds fails the test, so a watch
/// that misses an event fails rather than hangs.
struct Running {
    label: &'static str,
    child: Child,
    lines: Receiver<String>,
    root: String,
}

impl Running {
    fn start(label: &'static str, mut command: Command, root: &Path) -> Running {
        let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { return };
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        Running { label, child, lines, root: root.display().to_string() }
    }

    /// The next line if one has come, without waiting.
    fn try_line(&mut self) -> Option<String> {
        self.lines.try_recv().ok().map(|line| line.trim_end().replace(&self.root, "@"))
    }

    /// The next line, or "" at the end of the output.
    fn line(&mut self) -> String {
        self.line_within(20)
    }

    /// `line`, waiting `seconds` at most.
    fn line_within(&mut self, seconds: u64) -> String {
        match self.lines.recv_timeout(Duration::from_secs(seconds)) {
            Ok(line) => line.trim_end().replace(&self.root, "@"),
            Err(RecvTimeoutError::Disconnected) => String::new(),
            Err(RecvTimeoutError::Timeout) => panic!("{}: no line within {seconds} seconds", self.label),
        }
    }

    fn expect(&mut self, want: &str) {
        assert_eq!(self.line(), want, "{}", self.label);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs `body` once for each target of `built`, with the program started
/// on `args` and its `ready` line read. `fresh` makes the tree each run
/// starts from, in a directory of its own, and gives the root `@` names
/// and the program's arguments.
fn each(
    built: &Built,
    name: &str,
    fresh: impl Fn(&Path) -> (PathBuf, Vec<PathBuf>),
    body: impl Fn(&mut Running, &Path),
) {
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("{name}-{label}"));
        // A fixture's mode-0 folder (`retry`'s `locked`) is readable again
        // however the run ends, once the watch has stopped (`running` is
        // dropped first).
        let _readable = readable::Readable::new(&dir);
        let (root, args) = fresh(&dir);
        let args: Vec<&Path> = args.iter().map(PathBuf::as_path).collect();
        let (_, command) = built.commands(&args).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &root);
        running.expect("ready");
        body(&mut running, &dir);
    }
}

/// Watches the file `dir/file`, made with `text`.
fn a_file(text: &str) -> impl Fn(&Path) -> (PathBuf, Vec<PathBuf>) + '_ {
    move |dir| {
        let file = dir.join("file");
        std::fs::write(&file, text).unwrap();
        (file.clone(), vec![file])
    }
}

/// Watches `dir/root`, made with `dirs` (relative paths) in it,
/// recursively when `recursive` holds.
fn a_tree(dirs: &'static [&'static str], recursive: bool) -> impl Fn(&Path) -> (PathBuf, Vec<PathBuf>) {
    move |dir| {
        let root = dir.join("root");
        std::fs::create_dir(&root).unwrap();
        for d in dirs {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let mut args = vec![root.clone()];
        if recursive {
            args.push(PathBuf::from("-r"));
        }
        (root, args)
    }
}

/// Makes the file `path`, empty: a write would also be "modified" if a
/// pass came between the two.
fn touch(path: &Path) {
    std::fs::File::create(path).unwrap();
}

#[test]
fn a_write_to_a_watched_file_is_modified() {
    each(watcher(), "write", a_file("one"), |running, dir| {
        std::fs::write(dir.join("file"), "two").unwrap();
        running.expect("modified @");
    });
}

/// An append to SQLite's -wal file can come as NOTE_EXTEND alone on macOS
/// (note-api-lead, for the Messages pickup).
#[test]
fn an_append_and_a_truncate_are_each_modified() {
    each(watcher(), "append", a_file(""), |running, dir| {
        let file = dir.join("file");
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"frame").unwrap();
        running.expect("modified @");
        std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(0).unwrap();
        running.expect("modified @");
    });
}

/// A name made or removed in a watched directory is "created" or
/// "removed", with its path; a write to a file in it is "modified".
#[test]
fn names_created_written_and_removed_in_a_directory() {
    each(watcher(), "names", a_tree(&[], false), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("new"));
        running.expect("created @/new");
        std::fs::write(root.join("new"), "data").unwrap();
        running.expect("modified @/new");
        std::fs::remove_file(root.join("new")).unwrap();
        running.expect("removed @/new");
    });
}

/// A rename in the tree is one "renamed", from the old path to the new.
/// On node on macOS, FSEvents can post a hint seconds late on a busy
/// system (the bursts of thousands of names in the tests beside this one
/// did, Nov 5 2026): the listings 100 ms and 1 s after the start then see
/// a change before its hint, and the late hint lists one directory alone,
/// so a rename across two can come as a "removed" and a "created", which
/// replay too (docs/m11-files.md, "Watching a path", item 7.5).
#[test]
fn a_rename_is_renamed_from_the_old_path() {
    each(watcher(), "rename", a_tree(&["sub"], true), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("a"));
        running.expect("created @/a");
        std::fs::rename(root.join("a"), root.join("b")).unwrap();
        running.expect("renamed @/a @/b");
        std::fs::rename(root.join("b"), root.join("sub").join("c")).unwrap();
        let line = running.line();
        if cfg!(target_os = "macos") && running.label == "node" && line == "removed @/b" {
            running.expect("created @/sub/c");
        } else {
            assert_eq!(line, "renamed @/b @/sub/c", "{}", running.label);
        }
    });
}

/// Saving by a rename over the file (SQLite's and editors' way) gives the
/// name one event: "renamed" from the temporary name, and no "removed" for
/// the file it replaced.
#[test]
fn a_rename_over_a_name_is_one_renamed() {
    each(watcher(), "replace", a_tree(&[], false), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("file"));
        running.expect("created @/file");
        touch(&root.join("file.tmp"));
        running.expect("created @/file.tmp");
        std::fs::rename(root.join("file.tmp"), root.join("file")).unwrap();
        running.expect("renamed @/file.tmp @/file");
        touch(&root.join("marker"));
        running.expect("created @/marker");
    });
}

/// A rename over the watched file itself ends the watch: SQLite and
/// editors replace a file this way, and the old file's watch has nothing
/// left to see.
#[test]
fn a_rename_over_the_watched_file_is_removed_then_null() {
    each(watcher(), "over", a_file("old"), |running, dir| {
        std::fs::write(dir.join("next"), "new").unwrap();
        std::fs::rename(dir.join("next"), dir.join("file")).unwrap();
        running.expect("removed @");
        running.expect("null");
    });
}

#[test]
fn a_removed_directory_is_removed_then_null() {
    each(watcher(), "gone", a_tree(&[], false), |running, dir| {
        std::fs::remove_dir(dir.join("root")).unwrap();
        running.expect("removed @");
        running.expect("null");
    });
}

/// A recursive watch follows each directory made under it, and what is
/// made in that directory, parents first.
#[test]
fn a_recursive_watch_follows_new_directories() {
    each(watcher(), "deep", a_tree(&["a"], true), |running, dir| {
        let deep = dir.join("root").join("a").join("b").join("c");
        std::fs::create_dir_all(&deep).unwrap();
        touch(&deep.join("f"));
        running.expect("created @/a/b");
        running.expect("created @/a/b/c");
        running.expect("created @/a/b/c/f");
        std::fs::write(deep.join("f"), "y").unwrap();
        running.expect("modified @/a/b/c/f");
    });
}

/// Without `recursive:`, a change in a directory under the watched one is
/// not seen: only its own names are.
#[test]
fn a_watch_that_is_not_recursive_sees_its_own_names_only() {
    each(watcher(), "shallow", a_tree(&["sub"], false), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("sub").join("inner"));
        std::thread::sleep(Duration::from_millis(200));
        touch(&root.join("marker"));
        running.expect("created @/marker");
    });
}

/// A directory renamed inside the tree is still followed under its new
/// name, and a directory removed with what it holds gives each entry's
/// "removed", the deepest first.
#[test]
fn a_moved_directory_is_followed_and_a_removed_one_empties_deepest_first() {
    each(watcher(), "moved", a_tree(&["a/b"], true), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("a").join("b").join("f"));
        running.expect("created @/a/b/f");
        std::fs::rename(root.join("a"), root.join("z")).unwrap();
        running.expect("renamed @/a @/z");
        touch(&root.join("z").join("b").join("g"));
        running.expect("created @/z/b/g");
        std::fs::remove_dir_all(root.join("z")).unwrap();
        // `remove_dir_all` unlinks `f` and `g` in the order the directory
        // lists them, and a pass can come between the two (seen once at
        // load 120): the two can come in either order, before `b`.
        let mut files = [running.line(), running.line()];
        files.sort();
        assert_eq!(files, ["removed @/z/b/f", "removed @/z/b/g"], "{}", running.label);
        running.expect("removed @/z/b");
        running.expect("removed @/z");
    });
}

/// The whole tree removed: each entry, the deepest first, then the root,
/// and the watch ends.
#[test]
fn a_removed_tree_is_removed_entry_by_entry_then_null() {
    each(watcher(), "tree", a_tree(&["a/b"], true), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("a").join("b").join("f"));
        running.expect("created @/a/b/f");
        std::fs::remove_dir_all(&root).unwrap();
        running.expect("removed @/a/b/f");
        running.expect("removed @/a/b");
        running.expect("removed @/a");
        running.expect("removed @");
        running.expect("null");
    });
}

fn sleeper() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| build("sleeper", SLEEPER))
}

/// Tells the sleeper the tree is ready (`SLEEPER`).
fn go(dir: &Path) {
    touch(&dir.join("root.go"));
}

/// Watches `dir/root`, recursively, made with `n` names `<prefix>0000` on
/// in it: empty files, or links when `links` holds. On macOS the watch
/// holds a descriptor for each regular file, at most a quarter of the
/// soft limit (docs/m11-files.md, "Watching a path", item 5.2); a link is
/// a name with no descriptor, so a test of thousands of names makes links.
fn a_tree_of(prefix: &'static str, n: usize, links: bool) -> impl Fn(&Path) -> (PathBuf, Vec<PathBuf>) {
    move |dir| {
        let root = dir.join("root");
        std::fs::create_dir(&root).unwrap();
        for i in 0..n {
            make(&root.join(format!("{prefix}{i:04}")), links);
        }
        (root.clone(), vec![root])
    }
}

/// An empty file at `path`, or a link there to a name that is not there.
fn make(path: &Path, link: bool) {
    if link {
        std::os::unix::fs::symlink("nowhere", path).unwrap();
    } else {
        touch(path);
    }
}

/// Events wait in a queue of at most 4,096: past it the rest are lost,
/// and one "overflow" for the root says so, after the ones that fit. A
/// pass gives every name that went; it gives at most 1,024 "created",
/// and the rest in the passes after, so made names never overflow
/// (`all_of_a_burst_of_names_made_arrive`).
#[test]
fn past_4096_events_one_overflow_follows_the_ones_that_fit() {
    each(sleeper(), "overflow", a_tree_of("f", 5000, true), |running, dir| {
        let root = dir.join("root");
        for i in 0..5000 {
            std::fs::remove_file(root.join(format!("f{i:04}"))).unwrap();
        }
        go(dir);
        running.expect("0 created, 4096 removed, 0 renamed, then overflow @");
        running.expect("0 created, 4096 removed, 0 renamed");
    });
}

/// 5,000 names made while no task waits all arrive, 1,024 a pass, with no
/// "overflow": 2,000 files, made empty, so a pass between a file's
/// creation and a write to it cannot add a "modified", and 3,000 links.
#[test]
fn all_of_a_burst_of_names_made_arrive() {
    each(sleeper(), "burst", a_tree(&[], true), |running, dir| {
        let root = dir.join("root");
        for i in 0..5000 {
            make(&root.join(format!("f{i:04}")), i >= 2000);
        }
        go(dir);
        running.expect("5000 created, 0 removed, 0 renamed");
    });
}

/// 2,000 renames between two reads of the kernel's queue are each one
/// "renamed": the watch reads the queue until it is empty, where 16 reads
/// split such a burst (an earlier review: past about 1,024 renames
/// some came as a "removed" and a "created").
#[test]
fn a_burst_of_renames_is_each_renamed() {
    each(sleeper(), "renames", a_tree_of("a", 2000, false), |running, dir| {
        let root = dir.join("root");
        for i in 0..2000 {
            std::fs::rename(root.join(format!("a{i:04}")), root.join(format!("b{i:04}"))).unwrap();
        }
        go(dir);
        running.expect("0 created, 0 removed, 2000 renamed");
    });
}

/// A burst of 20,000 names (links) made in a new directory, beside 1,000
/// files already there, holds the event loop no longer than a moment: a
/// ticker's 10 ms sleeps wake within a second of their time (2.9 s
/// natively and 1.2 s on node before an earlier review); on node
/// each late sleep is first less the time its loop's thread waited for a
/// CPU inside it, where Linux's /proc gives that, so on Linux a busy
/// host's run queue does not fail it. And the counts are 20,001 created,
/// none removed or renamed, and nothing else: an aggregate count, so a
/// missing name and a doubled one would cancel, as before this test
/// waited for them. Each event may take up to 120 s after the one before,
/// and the counts must come within 240 s of `go`.
#[test]
fn a_burst_of_20000_names_does_not_hold_the_loop() {
    let building = std::time::Instant::now();
    let built = sleeper();
    eprintln!("the sleeper built in {:?}", building.elapsed());
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("lag-{label}"));
        let (root, mut args) = a_tree_of("s", 1000, false)(&dir);
        args.push(PathBuf::from("-lag"));
        args.push(PathBuf::from("20001"));
        let args: Vec<&Path> = args.iter().map(PathBuf::as_path).collect();
        let (_, command) = built.commands(&args).into_iter().find(|(l, _)| *l == label).unwrap();
        let started = std::time::Instant::now();
        let mut running = Running::start(label, command, &root);
        running.expect("ready");
        let burst = root.join("burst");
        std::fs::create_dir(&burst).unwrap();
        for i in 0..20000 {
            make(&burst.join(format!("b{i:05}")), true);
        }
        let made = started.elapsed();
        let waits = RunQueueWaits::sample(running.child.id());
        go(&dir);
        // The names come once the watch has listed the new directory, which
        // under load can take many seconds, so the counts get past the
        // sleeper's own 120 s wait for the next one (`SLEEPER`).
        let counts = running.line_within(240);
        eprintln!("{label}: ready and 20,000 names made in {made:?}, the counts in {:?}", started.elapsed());
        assert_eq!(counts, "20001 created, 0 removed, 0 renamed", "{label}");
        let lag = running.line();
        let ms: u64 =
            lag.strip_prefix("lag ").and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{label}: {lag}"));
        let mut late = Vec::new();
        loop {
            let line = running.line();
            if line == "lags done" {
                break;
            }
            let words: Vec<u64> = line
                .strip_prefix("late ")
                .map(|w| w.split(' ').filter_map(|n| n.parse().ok()).collect())
                .unwrap_or_default();
            let [late_ms, start, end] = words[..] else { panic!("{label}: {line}") };
            late.push((late_ms, start, end));
        }
        // The sleeper still runs, waiting for `root.end`, so the samples end
        // while it is there to read.
        let waits = waits.stop();
        touch(&dir.join("root.end"));
        // A late wake-up is the loop held, or the sleeper's main thread
        // ready to run while the host ran something else. On node only the
        // second, the thread's run-queue wait inside that sleep, is taken
        // off, from each sleep 1 s late or more, before the worst is taken
        // (`held_ms`): its time running, and any time it was blocked (a
        // pass that reads the disk synchronously), still counts as held.
        // So a pass that holds the loop for 1.2 s of work, as node's did
        // before an earlier review, still takes more than the 1 s on
        // a loaded host, as long as the samples cover it; with no usable
        // samples (no /proc, as on macOS) nothing is taken off, and a busy
        // host can fail the test as it could before. Node runs its loop on
        // that main thread. Natively the ticker and a pass may run on other
        // threads (a main task that spins does not delay the ticker there),
        // so nothing is taken off: the clock bound, which native met with
        // 2 CPUs shared 41 ways (under 200 ms on a build host).
        let held = held_ms(&late, &waits, label == "node");
        // Each late sleep as (lag, wait taken off, what is left), in ms.
        let each = corrected(&late, &waits, label == "node");
        eprintln!(
            "{label}: the worst 10 ms sleep woke {ms} ms late; {} woke 1 s late or more; at most {held} ms of one was not waiting to run; (lag, wait taken off, left) ms: {each:?}",
            late.len()
        );
        // Under a tracer a pass takes longer than the loop may be held.
        if traced::traced() {
            eprintln!("{label}: not checking the lag ({ms} ms): a tracer follows this process");
        } else {
            assert!(
                held < 1000,
                "{label}: a 10 ms sleep's lag less its wait to run was {held} ms; each late sleep's (lag, wait taken off, left) in ms: {each:?}; (lag ms, start ns, end ns): {late:?}"
            );
        }
    }
}

/// The most any one of the `late` sleeps ((lag ms, start ns, end ns))
/// woke late less, with `correct`, its thread's wait to run inside it
/// (`Waits::within`): each sleep is corrected before the worst is taken,
/// so a long sleep that was mostly waiting does not hide a shorter one
/// that was held. 0 with no late sleeps.
fn held_ms(late: &[(u64, u64, u64)], waits: &Waits, correct: bool) -> u64 {
    corrected(late, waits, correct).into_iter().map(|(_, _, left)| left).max().unwrap_or(0)
}

/// Each of the `late` sleeps as (lag ms, wait to run taken off ms, what is
/// left ms), for `held_ms` and for the test's output.
fn corrected(late: &[(u64, u64, u64)], waits: &Waits, correct: bool) -> Vec<(u64, u64, u64)> {
    late.iter()
        .map(|&(ms, start, end)| {
            let wait = if correct { waits.within(start, end) / 1_000_000 } else { 0 };
            (ms, wait, ms.saturating_sub(wait))
        })
        .collect()
}

/// `held_ms` corrects each late sleep before it takes the worst (found in
/// review): a 1.3 s sleep with no wait to run beside a 5 s one that
/// waited 4.8 s gives 1,300 ms, where the worst sleep by the clock alone,
/// corrected, would give 200 ms and pass.
#[test]
fn the_lag_check_corrects_each_late_sleep_before_it_takes_the_worst() {
    let s = 1_000_000_000u64;
    let ms = 1_000_000u64;
    let waits = Waits(vec![
        (10 * s + ms, 10 * s + ms, 7 * s),
        (11 * s + 290 * ms, 11 * s + 290 * ms, 7 * s),
        (20 * s + ms, 20 * s + ms, 7 * s),
        (24 * s + 999 * ms, 24 * s + 999 * ms, 7 * s + 4_800 * ms),
    ]);
    let held = (10 * s, 11 * s + 300 * ms);
    let waiting = (20 * s, 25 * s);
    let late = [(1_300, held.0, held.1), (5_000, waiting.0, waiting.1)];
    assert_eq!(held_ms(&late, &waits, true), 1_300);
    // What a failure prints: each sleep's lag, the wait taken off and what is left.
    assert_eq!(corrected(&late, &waits, true), vec![(1_300, 0, 1_300), (5_000, 4_800, 200)]);
    assert_eq!(held_ms(&late[1..], &waits, true), 200);
    assert_eq!(held_ms(&late, &waits, false), 5_000);
    assert_eq!(held_ms(&[], &waits, true), 0);
    // Samples that do not lie wholly inside a sleep take nothing off it.
    assert_eq!(held_ms(&[(5_000, 20 * s + 2 * ms, 24 * s)], &waits, true), 5_000);
}

/// Samples, about every millisecond on a thread of its own, how long the
/// main thread of process `pid` has waited ready to run (the second number
/// of Linux's /proc/<pid>/task/<pid>/schedstat), each with CLOCK_MONOTONIC
/// read just before and just after the read. Elsewhere, as on macOS, it
/// takes none, and `within` is 0.
struct RunQueueWaits {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    sampler: std::thread::JoinHandle<Vec<(u64, u64, u64)>>,
}

/// The samples `RunQueueWaits::stop` gives: (before, after, waited ns).
struct Waits(Vec<(u64, u64, u64)>);

impl RunQueueWaits {
    fn sample(pid: u32) -> RunQueueWaits {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopping = stop.clone();
        let sampler = std::thread::spawn(move || {
            let mut samples = Vec::new();
            let path = format!("/proc/{pid}/task/{pid}/schedstat");
            while !stopping.load(std::sync::atomic::Ordering::Relaxed) {
                let Some(before) = monotonic_ns() else { break };
                let Ok(text) = std::fs::read_to_string(&path) else { break };
                let Some(after) = monotonic_ns() else { break };
                let Some(waited) = text.split_whitespace().nth(1).and_then(|n| n.parse().ok()) else { break };
                samples.push((before, after, waited));
                std::thread::sleep(Duration::from_millis(1));
            }
            samples
        });
        RunQueueWaits { stop, sampler }
    }

    fn stop(self) -> Waits {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        Waits(self.sampler.join().unwrap())
    }
}

impl Waits {
    /// How long the thread waited to run between `start` and `end`
    /// (CLOCK_MONOTONIC ns), at most: from the first sample read wholly
    /// after `start` to the last read wholly before `end`; 0 with no two
    /// such samples.
    fn within(&self, start: u64, end: u64) -> u64 {
        let first = self.0.iter().find(|s| s.0 >= start);
        let last = self.0.iter().rev().find(|s| s.1 <= end);
        match (first, last) {
            (Some(first), Some(last)) if first.1 <= last.0 => last.2.saturating_sub(first.2),
            _ => 0,
        }
    }
}

/// CLOCK_MONOTONIC in nanoseconds, the clock `clock.monoNs` reads on Linux
/// (tests/clock_mono.rs); none elsewhere.
fn monotonic_ns() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        #[repr(C)]
        struct Timespec {
            seconds: i64,
            nanoseconds: i64,
        }
        unsafe extern "C" {
            fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
        }
        let mut time = Timespec { seconds: 0, nanoseconds: 0 };
        // SAFETY: clock_gettime(2) fills the struct it is given;
        // CLOCK_MONOTONIC is 1 on x86_64 and arm64 alike.
        if unsafe { clock_gettime(1, &mut time) } != 0 {
            return None;
        }
        return u64::try_from(time.seconds * 1_000_000_000 + time.nanoseconds).ok();
    }
    #[allow(unreachable_code)]
    None
}

/// Each target's command for `built` on `args`, with its label, run under
/// a soft descriptor limit of 8,192 on macOS, where a watch holds a
/// descriptor for each file it watches, a quarter of the limit at most
/// (docs/m11-files.md, "Watching a path", item 5.2).
fn roomy(built: &Built, args: &[&Path]) -> Vec<(&'static str, Command)> {
    let commands = built.commands(args);
    if cfg!(target_os = "linux") {
        return commands;
    }
    commands
        .into_iter()
        .map(|(label, command)| {
            let mut sh = Command::new("sh");
            sh.arg("-c")
                .arg("ulimit -n 8192 && exec \"$0\" \"$@\"")
                .arg(command.get_program())
                .args(command.get_args());
            (label, sh)
        })
        .collect()
}

/// A task stopped while it waits in `next` on a watch it shares takes no
/// event with it: one handed to it as the stop came goes back to the
/// watch, or the task passes it on before it waits again
/// (docs/m11-files.md, "Watching a path", item 4.3). Main starts and stops
/// such a task again and again while a writer makes 1,500 files, and every
/// name made comes as "created" once (an earlier review: some were
/// lost on both targets). The count comes once the writer has made all
/// 1,500 files and the watch has gone quiet for a second, which on a loaded
/// CI slice took past `line`'s 20 s (every main run on Nov 13), so it
/// gets 120 s, as `a_stopped_tasks_event_goes_back_between_passes` does.
#[test]
fn a_task_stopped_in_next_drops_no_event() {
    let built = build("canceller", CANCELLER);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("cancel-{label}"));
        let (_, command) = roomy(&built, &[&dir]).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &dir);
        running.expect("ready");
        assert_eq!(running.line_within(120), "1500 made, 1500 created, 0 twice", "{label}");
    }
}

/// `a_task_stopped_in_next_drops_no_event` with the task's wait through
/// `?.`: `e <= w?.next()` of a `Watch | null`, which lsc2 lowers as the
/// method call `w.next()` under the `?.` node's id
/// (compiler/lsc2/lower_typed.lsc, `lowerOptionalCall`). The check after
/// its wait keeps an event it gave, as the method call's does, and gives
/// none back twice (lower_cancel.lsc, `deliveredEvent`, which took only a
/// method node before Nov 13 2026). The loss that fix closes falls in the
/// few steps between `next`'s return and the check, so no run has shown it
/// (probes: none in 24 runs); this runs the `?.` form
/// against a lost or doubled name all the same.
#[test]
fn a_task_stopped_in_optional_next_drops_no_event() {
    let method = "fn one(w: Watch, out: Channel<str>) -> int:\n  e <= w.next()\n";
    let optional = "fn one(w: Watch | null, out: Channel<str>) -> int:\n  e <= w?.next()\n";
    assert!(CANCELLER.contains(method), "CANCELLER's `one` changed: change this test's copy of it too");
    let built = build("canceller-optional", &CANCELLER.replacen(method, optional, 1));
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("cancel-optional-{label}"));
        let (_, command) = roomy(&built, &[&dir]).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &dir);
        running.expect("ready");
        assert_eq!(running.line_within(120), "1500 made, 1500 created, 0 twice", "{label}");
    }
}

/// A stopped task's event goes back to the watch only while no other
/// task's pass runs (runtime/watch.lsc, `requeuePoll`; an earlier
/// review: natively it went back at once, under the loop's lock, while
/// another task's pass pushed events into the same queue and map outside
/// it, so the two could move the same records). 3 readers and 6 tasks that
/// are started and cancelled again and again share a recursive watch
/// while 30,000 files are made, and every one comes as "created" once,
/// with no "overflow". The race needs the overlap, which comes some
/// 8 times in 50 requeues here, and then the two to touch the same
/// records, so a run of the old runtime most often passes: the test runs
/// the overlap, and the poll's check rules it out. Native only: node's
/// pass runs on its one thread, so nothing overlaps it there (and the
/// run takes node some 50 s). On macOS the 30,000 files pass the watch's
/// descriptor budget, a quarter of the soft limit that `roomy` sets, and
/// the first file past it gives one "overflow" (item 5.2); their names
/// still come.
#[test]
fn a_stopped_tasks_event_goes_back_between_passes() {
    let built = build("racer", RACER);
    let dir = directory("racer-native");
    let bursts = Path::new("20");
    let (label, command) = roomy(&built, &[&dir, bursts]).into_iter().find(|(l, _)| *l == "native").unwrap();
    let mut running = Running::start(label, command, &dir);
    running.expect("ready");
    let overflow = if cfg!(target_os = "macos") { 1 } else { 0 };
    // Under a tracer, which stops for each of the 30,000 files' calls, it
    // took over 120 s on a CI host (tests/support/traced.rs).
    let seconds = if traced::traced() { 900 } else { 120 };
    assert_eq!(
        running.line_within(seconds),
        format!("30000 made, 30000 created, 0 twice, {overflow} overflow")
    );
}

/// A stop that lands while a task works on an event `next()` gave it,
/// with no wait, loses no event when the task passed it on first
/// (docs/m11-files.md, "Watching a path", item 4.3.2). Each of 40 rounds
/// makes one file and starts a task that takes one event, passes it on
/// (`trySend`), and works 60 ms; main cancels it 25 ms in, so natively
/// every stop lands in the work, as in an earlier review's program,
/// where the task returned its event instead and 40 of 40 were lost (the
/// end of the call is a stop point). On node the work holds the one
/// thread, so the cancel comes once the task has returned, and the run
/// only checks that node agrees. Every name comes as "created" once.
#[test]
fn a_task_stopped_after_next_keeps_the_event_it_passed_on() {
    let built = build("stopwork", STOPWORK);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("stopwork-{label}"));
        let (_, command) = built.commands(&[&dir]).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &dir);
        running.expect("ready");
        assert_eq!(running.line_within(60), "40 made, 40 created, 0 twice", "{label}");
    }
}

/// A storm of writes to 1,000 files of a watched tree, some 3 seconds of
/// them, as `a_storm_of_writes` makes it: writes for 3 seconds, a file
/// made 1 second in; gives each label's `created` and `lag` lines and the
/// worst wake of `TICKER`, run beside it with the same label, and the
/// writes made.
fn storm(
    program: &Built,
    ticker: &Built,
    label: &'static str,
    name: &str,
    early: Option<fn(&Path)>,
) -> (String, String, u64, usize, Running, PathBuf) {
    let dir = directory(&format!("{name}-{label}"));
    let (root, args) = a_tree_of("s", 1000, false)(&dir);
    if early.is_some() {
        std::fs::create_dir(root.join("x")).unwrap();
    }
    let args: Vec<&Path> = args.iter().map(PathBuf::as_path).collect();
    let (_, command) = roomy(program, &args).into_iter().find(|(l, _)| *l == label).unwrap();
    let (_, control) = ticker.commands(&[]).into_iter().find(|(l, _)| *l == label).unwrap();
    let mut running = Running::start(label, command, &root);
    running.expect("ready");
    let mut beside = Running::start(label, control, &root);
    beside.expect("ready");
    let started = std::time::Instant::now();
    let mut i = 0usize;
    let mut late = false;
    let mut poked = early.is_none();
    while started.elapsed() < Duration::from_secs(3) {
        if !poked && started.elapsed() > Duration::from_millis(500) {
            early.unwrap()(&root);
            poked = true;
        }
        let mut file =
            std::fs::OpenOptions::new().append(true).open(root.join(format!("s{:04}", i % 1000))).unwrap();
        file.write_all(b"x").unwrap();
        drop(file);
        if !late && started.elapsed() > Duration::from_secs(1) {
            touch(&root.join("late"));
            late = true;
        }
        i += 1;
    }
    let created = running.line();
    let lag = running.line();
    let control = beside.line();
    let control: u64 = control
        .strip_prefix("lag ")
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{label}: {control}"));
    (created, lag, control, i, running, root)
}

/// A storm of writes to 1,000 files of a watched tree, some 3 seconds of
/// them, holds the event loop no longer than a moment: a ticker's 10 ms
/// sleeps wake within a second of their time, a file made in the storm
/// still comes as "created", and the writes come as "modified" (an earlier
/// review: 2.3 s natively and 11 s on node).
///
/// The second is counted past the worst wake of a ticker alone (`TICKER`),
/// run beside the storm's program: what the test asks is whether the watch
/// holds its loop, and a host that stalls every process for a moment
/// stalls both. On our CI's busiest shard the storm's ticker woke 1,179 ms
/// (native) and 1,216 ms (node) late, once each in its runs of Nov 2026.
/// With its CPUs shared (4 CPUs, 8 spinning processes), node's woke 1,047
/// and 1,450 ms late, each in 1 of 50 runs, while the ticker alone woke
/// 20 and 16 ms late: node's read of inotify had no end while the writes
/// kept it fed, which a cap on a turn's hints ends (`$watchPause`).
#[test]
fn a_storm_of_writes_does_not_hold_the_loop() {
    let built = build("storm", STORM);
    let ticker = build("ticker", TICKER);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let (created, lag, control, i, _, _) = storm(&built, &ticker, label, "storm", None);
        assert_eq!(created, "1 created, modified: true", "{label}");
        let ms: u64 =
            lag.strip_prefix("lag ").and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{label}: {lag}"));
        assert!(
            ms < control + 1000,
            "{label}: a 10 ms sleep woke {ms} ms late in {i} writes, and {control} ms late in a ticker alone"
        );
    }
}

/// A storm the program reads none of for 800 ms (`STALLED`) overflows the
/// kernel's inotify queue, and a file made then still comes as "created":
/// native lists every directory again on IN_Q_OVERFLOW, and node, which
/// never sees it (libuv drops it), on a turn of its loop whose hints fill
/// the queue (`$watchCountHint`). Before that, node gave "0 created" in 6
/// runs of 6, as once on our CI (Nov 2026).
#[test]
fn a_file_made_while_the_storm_overflows_still_comes() {
    let built = build("stalled", &format!("{STALLED}{QUIET_END}"));
    let ticker = build("ticker", TICKER);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let (created, _, _, i, mut running, root) = storm(&built, &ticker, label, "stalled", None);
        assert_eq!(created, "1 created, modified: true", "{label}: {i} writes");
        running.expect("quiet");
        touch(&root.join("after"));
        let mut file = std::fs::OpenOptions::new().append(true).open(root.join("late")).unwrap();
        file.write_all(b"x").unwrap();
        drop(file);
        assert_eq!(running.line(), "after: created true, modified true", "{label}: after the storm");
    }
}

/// A directory whose node watcher can't start again after the pause
/// (`x`, mode 0o300 from 500 ms in: written to, not read) gives at most one
/// "overflow" and is tried again until it starts: a name made in it while
/// it fails comes once the mode is put back, and a name made after that
/// comes only by the watcher started again.
/// Node only: natively nothing pauses. Natively, a directory whose listing
/// failed is listed again when its mode is put back
/// (`a_name_made_while_a_directory_cannot_be_listed_comes_when_its_mode_is_put_back`).
#[cfg(target_os = "linux")]
#[test]
fn a_directory_that_fails_to_start_again_is_tried_and_listed() {
    // As root a mode of 0o300 still lets the directory be read: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("stalledretry", &format!("{STALLED_RETRY}{QUIET_END}"));
    let ticker = build("ticker", TICKER);
    let labels: Vec<&'static str> =
        built.commands(&[]).into_iter().map(|(label, _)| label).filter(|label| *label == "node").collect();
    let closed: fn(&Path) =
        |root| std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o300)).unwrap();
    for label in labels {
        let (created, _, _, i, mut running, root) =
            storm(&built, &ticker, label, "stalledretry", Some(closed));
        assert_eq!(created, "1 created, modified: true", "{label}: {i} writes");
        running.expect("quiet");
        running.expect("go");
        touch(&root.join("x").join("during"));
        std::thread::sleep(Duration::from_millis(300));
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o755)).unwrap();
        running.expect("then");
        std::thread::sleep(Duration::from_millis(300));
        touch(&root.join("x").join("later"));
        let after = running.line();
        assert!(
            after == "after: created true, later true, overflows 0"
                || after == "after: created true, later true, overflows 1",
            "{label}: {after}"
        );
    }
}

/// A name made after the listing an "overflow" asked for, while node's
/// watchers are still paused (the program holds the loop), comes once they
/// start again: each directory started again is listed again (the
/// `a_directory_that_fails_to_start_again_is_tried_and_listed` flake, where
/// "late" was made between that listing and the restart). Node only:
/// natively nothing pauses, and `hog` holds no loop. On main's runtime it
/// gives "between false" in 2 runs of 2.
#[cfg(target_os = "linux")]
#[test]
fn a_name_made_while_the_watchers_are_paused_comes() {
    let built = build("between", BETWEEN);
    let labels: Vec<&'static str> =
        built.commands(&[]).into_iter().map(|(label, _)| label).filter(|label| *label == "node").collect();
    for label in labels {
        // A run whose storm never passed the bound (no "overflow", so no
        // pause and nothing to test: 1 run in 200 at load 28 to 59) is
        // made again, up to 3 times; one that passed it must give
        // `between`.
        let mut outcome = String::new();
        for attempt in 0..3 {
            outcome = between_once(&built, label, attempt);
            if outcome != "between false, overflowed false" {
                break;
            }
        }
        assert_eq!(outcome, "between true, overflowed true", "{label}");
    }
}

/// One run of `BETWEEN` for `a_name_made_while_the_watchers_are_paused_comes`:
/// its last line.
fn between_once(built: &Built, label: &'static str, attempt: usize) -> String {
    let dir = directory(&format!("between-{label}-{attempt}"));
    let (root, args) = a_tree_of("s", 1000, false)(&dir);
    let args: Vec<&Path> = args.iter().map(PathBuf::as_path).collect();
    let (_, command) = roomy(built, &args).into_iter().find(|(l, _)| *l == label).unwrap();
    let mut running = Running::start(label, command, &root);
    running.expect("ready");
    let started = std::time::Instant::now();
    let mut i = 0usize;
    let mut made = false;
    while started.elapsed() < Duration::from_secs(3) && !made {
        let mut file =
            std::fs::OpenOptions::new().append(true).open(root.join(format!("s{:04}", i % 1000))).unwrap();
        file.write_all(b"x").unwrap();
        drop(file);
        if running.try_line().as_deref() == Some("listed") {
            touch(&root.join("between"));
            made = true;
        }
        i += 1;
    }
    if !made {
        let line = running.line_within(30);
        if line != "listed" {
            return line;
        }
        touch(&root.join("between"));
    }
    running.line_within(30)
}

/// A directory moved while it can't be read (mode 0o300: written to, not
/// read): node's watcher can't start again at its new path, gives one
/// "overflow" and is tried again (as after a pause), so once its
/// mode is put back a name made in it comes, with no "overflow" for the
/// retries. Before, it was never tried again, and nothing made in it came.
/// Natively the watch keeps its descriptor across the move.
#[cfg(target_os = "linux")]
#[test]
fn a_moved_directory_whose_watcher_fails_to_start_is_tried_again() {
    // As root a mode of 0o300 still lets the directory be read: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("movedlate", MOVED_LATE);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("movedlate-{label}"));
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("a")).unwrap();
        let args = [root.as_path()];
        let (_, command) = roomy(&built, &args).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &root);
        running.expect("ready");
        std::fs::set_permissions(root.join("a"), std::fs::Permissions::from_mode(0o300)).unwrap();
        std::fs::rename(root.join("a"), root.join("b")).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::set_permissions(root.join("b"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        touch(&root.join("b").join("late"));
        // Node: two "overflow", one for the failed start and one for the
        // listing of `b` that can't read it (the move lists it), and none
        // for the retries (each gave one more: "overflows 4"). Natively the
        // move needs no new watch; its listing of `b` may give one.
        let line = running.line_within(30);
        if label == "node" {
            assert_eq!(line, "late true, overflows 2", "{label}");
        } else {
            assert!(line == "late true, overflows 0" || line == "late true, overflows 1", "{label}: {line}");
        }
    }
}

/// `built`'s node script, copied with `$watchQueueFile` (the file node
/// reads the host's inotify bound from) pointed at `file`, and saying, as
/// its last line at exit, `bound <n>`: the bound `$watchQueueBound` took.
fn queue_hook(built: &Built, file: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let script = built.node.as_ref().unwrap();
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let hook = format!(
        "\n$watchQueueFile = {:?};\nprocess.on(\"exit\", () => process.stdout.write(`bound ${{$watchQueueBound()}}\\n`));\n",
        file.to_str().unwrap()
    );
    let hooked = format!("{before}{MARKER}{hook}{after}");
    let out = script.with_file_name(format!("queue-{}.mjs", file.file_name().unwrap().to_str().unwrap()));
    std::fs::write(&out, hooked).unwrap();
    out
}

/// Node's bound on a turn's hints is the host's `max_queued_events` where
/// it is below 16,384, else 16,384, and 16,384 where it can't be read
/// (`$watchQueueBound`): the bound each case takes is asked of the
/// script itself at exit (`queue_hook`), and 300 names made while the
/// program holds node's loop come in one turn, which passes a bound of 100
/// (one "overflow", the names by its listing) and not the others. Node only,
/// through a copy of the script whose `$watchQueueFile` names a file of the
/// test's (`queue_hook`), since the host's own needs root.
#[cfg(target_os = "linux")]
#[test]
fn node_counts_a_turn_against_the_hosts_inotify_bound_below_16384() {
    let built = build("queuebound", QUEUE_BOUND);
    let Some(node) = node() else { return };
    let dir = directory("queuebound");
    let cases: [(&str, Option<&str>, &str, &str); 4] = [
        ("low", Some("100\n"), "overflows 1, created 300", "bound 100"),
        ("high", Some("524288\n"), "overflows 0, created 300", "bound 16384"),
        ("missing", None, "overflows 0, created 300", "bound 16384"),
        ("junk", Some("lots\n"), "overflows 0, created 300", "bound 16384"),
    ];
    for (name, content, want, bound) in cases {
        let file = dir.join(format!("bound-{name}"));
        if let Some(text) = content {
            std::fs::write(&file, text).unwrap();
        }
        let script = queue_hook(&built, &file);
        let root = dir.join(format!("root-{name}"));
        std::fs::create_dir_all(&root).unwrap();
        let mut command = Command::new(&node);
        command.arg(&script).arg(&root);
        let mut running = Running::start("node", command, &root);
        running.expect("ready");
        for i in 0..300 {
            touch(&root.join(format!("n{i:03}")));
        }
        assert_eq!(running.line_within(30), want, "{name}");
        assert_eq!(running.line_within(30), bound, "{name}");
    }
}

/// A name made in a directory while the watch can't list it (mode 0o300:
/// written to, not read) comes once its mode is put back: the change of
/// mode lists it again, natively (`unlistedMark`) and on
/// node (its parent's listing tries it again, `$watchRestat`). Natively,
/// before, nothing listed it again until another name in it changed.
#[cfg(target_os = "linux")]
#[test]
fn a_name_made_while_a_directory_cannot_be_listed_comes_when_its_mode_is_put_back() {
    // As root a mode of 0o300 still lets the directory be read: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("unlisted", UNLISTED);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("unlisted-{label}"));
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("x")).unwrap();
        let args = [root.as_path()];
        let (_, command) = roomy(&built, &args).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &root);
        running.expect("ready");
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o300)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        touch(&root.join("x").join("during"));
        std::thread::sleep(Duration::from_millis(300));
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(running.line_within(30), "during true", "{label}");
    }
}

/// A name made in `x/y` just before `x` loses its search bit comes once
/// `x`'s mode is put back: `y` can't be listed while the bit is off (its
/// path passes through `x`), and the change of mode gives IN_ATTRIB on `x`
/// alone, so natively `relistUnder` lists `y` again.
/// Natively, before, `y` waited until another name in it changed.
#[cfg(target_os = "linux")]
#[test]
fn a_name_made_under_a_directory_that_loses_its_search_bit_comes_when_it_is_put_back() {
    // As root a mode of 0o600 still lets the path be searched: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("unlistedunder", UNLISTED_UNDER);
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("unlistedunder-{label}"));
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("x").join("y")).unwrap();
        let args = [root.as_path()];
        let (_, command) = roomy(&built, &args).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &root);
        running.expect("ready");
        std::thread::sleep(Duration::from_millis(100));
        touch(&root.join("x").join("y").join("during"));
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o600)).unwrap();
        // Past the program's spin, and its passes over what waited.
        std::thread::sleep(Duration::from_millis(1800));
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(running.line_within(30), "during true", "{label}");
    }
}

/// Two directories under `x` that can't be listed while `x` lacks its
/// search bit are both listed once it is back. Natively, `relistUnder`
/// finds them from the list of unlisted directories (the payload's list at
/// 104); with LSC_TEST_WATCH_LIST_NOMEM, in a build with the test-only
/// `--test-clock-hook`, growing that list finds no memory and it walks
/// every record instead (`listTestNoMemory`). Both ways list both.
#[cfg(target_os = "linux")]
#[test]
fn a_name_made_under_a_directory_comes_when_the_unlisted_list_cannot_grow() {
    // As root a mode of 0o600 still lets the path be searched: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("unlistedtwo", UNLISTED_UNDER_TWO);
    let hooked = hooked_build("unlistedtwo");
    for (label, program, no_memory) in [("list", &built.native, false), ("no memory", &hooked, true)] {
        let dir = directory(&format!("unlistedtwo-{}", label.replace(' ', "-")));
        let root = dir.join("root");
        for y in ["y1", "y2"] {
            std::fs::create_dir_all(root.join("x").join(y)).unwrap();
        }
        let mut command = Command::new(program);
        command.arg(&root);
        if no_memory {
            command.env("LSC_TEST_WATCH_LIST_NOMEM", "1");
        }
        let mut running = Running::start("native", command, &root);
        running.expect("ready");
        std::thread::sleep(Duration::from_millis(100));
        for y in ["y1", "y2"] {
            touch(&root.join("x").join(y).join("during"));
        }
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o600)).unwrap();
        // Past the program's spin, and its passes over what waited.
        std::thread::sleep(Duration::from_millis(1800));
        std::fs::set_permissions(root.join("x"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(running.line_within(30), "during true true", "{label}");
    }
}

/// The list of unlisted directories (the payload's list at 104) grows and
/// loses entries while one stays. N directories under `x1` can't be listed
/// while `x1` lacks its search bit, so they are marked; then `z` loses its
/// read bit and a name is made in it, so it is marked last, at the list's
/// end. `x1` is put back first, so the N leave the list and their names
/// come; then `z`'s mode, and its name comes, found through what is left
/// of the list. With N = 1 the list is `[y0, z]`: a removal that drops the
/// wrong slot leaves a list as long as the count that lacks `z`, which
/// `relistUnder` trusts, so `z`'s name never comes. With N = 12 the list
/// grows past its first 8 slots (after 12 wrong removals the list would no
/// longer match the count, and every record would be walked). With
/// LSC_TEST_WATCH_LIST_NOMEM, in a build with `--test-clock-hook`, the list
/// can't grow and every record is walked instead (`listTestNoMemory`); the
/// names come the same way.
#[cfg(target_os = "linux")]
#[test]
fn the_unlisted_list_grows_and_keeps_what_stays_marked() {
    // As root a mode of 0o600 still lets the path be searched: nothing to
    // show (`reads_what_it_may_not`).
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let built = build("unlistedmany", UNLISTED_MANY);
    let hooked = hooked_build("unlistedmany");
    let runs = [
        (1, "list", &built.native, false),
        (12, "list", &built.native, false),
        (1, "no memory", &hooked, true),
        (12, "no memory", &hooked, true),
    ];
    for (n, mode, program, no_memory) in runs {
        let label = format!("{mode}, {n} under x1");
        let dir = directory(&format!("unlistedmany-{}-{n}", mode.replace(' ', "-")));
        let root = dir.join("root");
        for i in 0..n {
            std::fs::create_dir_all(root.join("x1").join(format!("y{i}"))).unwrap();
        }
        std::fs::create_dir_all(root.join("z")).unwrap();
        let mut command = Command::new(program);
        command.arg(&root).arg(n.to_string());
        if no_memory {
            command.env("LSC_TEST_WATCH_LIST_NOMEM", "1");
        }
        let mut running = Running::start("native", command, &root);
        running.expect("ready");
        std::thread::sleep(Duration::from_millis(100));
        for i in 0..n {
            touch(&root.join("x1").join(format!("y{i}")).join("during"));
        }
        std::fs::set_permissions(root.join("x1"), std::fs::Permissions::from_mode(0o600)).unwrap();
        // Past the program's spin, and its passes over what waited: the N
        // are marked.
        std::thread::sleep(Duration::from_millis(1800));
        std::fs::set_permissions(root.join("z"), std::fs::Permissions::from_mode(0o300)).unwrap();
        touch(&root.join("z").join("during"));
        std::thread::sleep(Duration::from_millis(500));
        std::fs::set_permissions(root.join("x1"), std::fs::Permissions::from_mode(0o755)).unwrap();
        // The N have left the list before `z`'s mode is put back.
        assert_eq!(running.line_within(30), format!("ys {n}"), "{label}");
        std::fs::set_permissions(root.join("z"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(running.line_within(30), format!("during {n} true"), "{label}");
    }
}

/// `name`'s program as `build` wrote it, built again with the test-only
/// `--test-clock-hook`, so its runtime's test hooks may run.
fn hooked_build(name: &str) -> PathBuf {
    let dir = scratch();
    let exe = dir.join(format!("{name}-hooked"));
    let made = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--test-clock-hook"])
        .arg(dir.join(format!("{name}.lsc")))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "lsc build --test-clock-hook {name}: {}",
        String::from_utf8_lossy(&made.stderr)
    );
    exe
}

/// A bench, not a check (run it with `--ignored --nocapture`): the watch's
/// CPU for K directory chmods (one IN_ATTRIB each) in a tree of TOPS x SUBS
/// directories, with no directory marked (`none`) and with one that stays
/// unlistable (`locked`: made 0o300 after the watch starts, then a name
/// made in it), the arms alternating, each row with the host's load beside
/// it. Before the list at 104 each IN_ATTRIB walked every record while one
/// was marked. CPU is the process's utime and
/// stime from /proc, in 10 ms ticks.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn unlisted_directory_cost_per_attrib() {
    if reads_what_it_may_not() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let number =
        |name: &str, default: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    let (tops, subs, k) = (number("TOPS", 100), number("SUBS", 100), number("K", 40000));
    let built = build("attribcost", ATTRIB_COST);
    let order = ["none", "locked", "locked", "none", "none", "locked", "locked", "none", "none", "locked"];
    for (rep, arm) in order.iter().enumerate() {
        let dir = directory(&format!("attribcost-{rep}"));
        let root = dir.join("root");
        let mut dirs = Vec::new();
        for t in 0..tops {
            for s in 0..subs {
                let d = root.join(format!("t{t}")).join(format!("s{s}"));
                std::fs::create_dir_all(&d).unwrap();
                dirs.push(d);
            }
        }
        let locked = root.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        let mut command = Command::new(&built.native);
        command.arg(&root);
        let mut running = Running::start("native", command, &root);
        assert_eq!(running.line_within(120), "ready");
        if *arm == "locked" {
            std::thread::sleep(Duration::from_millis(2000));
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o300)).unwrap();
            touch(&locked.join("f"));
        }
        std::thread::sleep(Duration::from_millis(3000));
        let pid = running.child.id();
        let load = std::fs::read_to_string("/proc/loadavg").unwrap();
        let cpu0 = cpu_ms(pid);
        let t0 = std::time::Instant::now();
        for i in 0..k {
            let mode = if (i / dirs.len()) % 2 == 0 { 0o700 } else { 0o755 };
            std::fs::set_permissions(&dirs[i % dirs.len()], std::fs::Permissions::from_mode(mode)).unwrap();
        }
        touch(&root.join("end"));
        let line = running.line_within(300);
        let wall = t0.elapsed();
        let cpu = cpu_ms(pid) - cpu0;
        println!(
            "ROW arm {arm} rep {rep} dirs {} k {k} wall_ms {} cpu_ms {cpu} per_attrib_us {:.1} load {} {line}",
            dirs.len() + tops,
            wall.as_millis(),
            cpu as f64 * 1000.0 / k as f64,
            load.split(' ').take(3).collect::<Vec<_>>().join(" ")
        );
        if *arm == "locked" {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

/// The process `pid`'s user and system CPU so far, in milliseconds, from
/// /proc/<pid>/stat (in 10 ms ticks, USER_HZ 100).
fn cpu_ms(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let after = &stat[stat.rfind(')').unwrap() + 2..];
    let fields: Vec<&str> = after.split(' ').collect();
    (fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()) * 10
}

/// A watch of one file that passes the same bound: a write after the storm
/// still comes as "modified" (node's watcher started again after
/// `$watchPause`, natively the watch unchanged).
#[cfg(target_os = "linux")]
#[test]
fn a_watched_file_past_the_bound_still_gives_its_writes() {
    use std::os::unix::fs::PermissionsExt;
    let built = build("filestalled", &format!("{FILE_STALLED}{QUIET_END}"));
    let labels: Vec<&'static str> = built.commands(&[]).into_iter().map(|(label, _)| label).collect();
    for label in labels {
        let dir = directory(&format!("filestalled-{label}"));
        let file = dir.join("f");
        std::fs::write(&file, b"").unwrap();
        let args = [file.as_path()];
        let (_, command) = roomy(&built, &args).into_iter().find(|(l, _)| *l == label).unwrap();
        let mut running = Running::start(label, command, &dir);
        running.expect("ready");
        let started = std::time::Instant::now();
        let mut i = 0usize;
        while started.elapsed() < Duration::from_secs(3) {
            if i.is_multiple_of(2) {
                let mut f = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
                f.write_all(b"x").unwrap();
            } else {
                let mode = if i % 4 == 1 { 0o600 } else { 0o644 };
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            i += 1;
        }
        running.expect("modified: true");
        running.expect("quiet");
        let mut f = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
        f.write_all(b"y").unwrap();
        drop(f);
        assert_eq!(running.line(), "after: modified true", "{label}: after {i} changes");
    }
}

/// A write to a name whose "created" waits adds nothing, and nor does a
/// second write while its "modified" waits.
#[test]
fn an_event_like_one_that_waits_adds_nothing() {
    each(sleeper(), "same", a_tree(&[], true), |running, dir| {
        let root = dir.join("root");
        touch(&root.join("a"));
        std::thread::sleep(Duration::from_millis(100));
        for round in 0..5 {
            std::fs::write(root.join("a"), round.to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        }
        go(dir);
        running.expect("1 created, 0 removed, 0 renamed");
    });
}

/// Whether this process may list a directory whose mode is 000, as root
/// may: then a test of an unreadable directory has nothing to show.
fn reads_what_it_may_not() -> bool {
    use std::os::unix::fs::PermissionsExt;
    let dir = directory("root-check");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let read = std::fs::read_dir(&dir).is_ok();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    read
}

/// A directory the watch cannot follow, here one it may not read, gives an
/// "overflow", and its parent's listings try it again: once it can be
/// read, the watch follows it, with another "overflow" for what changed in
/// it unseen, and sees what is made in it after (an earlier review:
/// such a directory was never tried again). A name made in the parent
/// lists the parent again: on macOS a `chmod` of a directory posts nothing
/// on its parent's descriptor.
#[test]
fn a_directory_that_could_not_be_followed_is_tried_again() {
    use std::os::unix::fs::PermissionsExt;
    if reads_what_it_may_not() {
        return;
    }
    let locked = |dir: &Path| {
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("locked")).unwrap();
        touch(&root.join("locked").join("x"));
        std::fs::set_permissions(root.join("locked"), std::fs::Permissions::from_mode(0o000)).unwrap();
        (root.clone(), vec![root, PathBuf::from("-r")])
    };
    each(watcher(), "retry", locked, |running, dir| {
        let root = dir.join("root");
        running.expect("overflow @");
        std::fs::set_permissions(root.join("locked"), std::fs::Permissions::from_mode(0o755)).unwrap();
        touch(&root.join("marker"));
        running.expect("overflow @");
        running.expect("created @/marker");
        touch(&root.join("locked").join("y"));
        running.expect("created @/locked/y");
    });
}

/// A link in the tree is a name like any other: the watch never follows
/// it, so a change where it leads is not seen.
#[test]
fn a_link_to_a_directory_is_not_followed() {
    each(watcher(), "link", a_tree(&[], true), |running, dir| {
        let root = dir.join("root");
        let outside = dir.join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        running.expect("created @/link");
        touch(&outside.join("hidden"));
        std::thread::sleep(Duration::from_millis(200));
        touch(&root.join("marker"));
        running.expect("created @/marker");
    });
}

/// A name that is not UTF-8 is replaced in the event's path as `fs.list`
/// replaces it, each invalid part one U+FFFD. macOS's file systems refuse
/// such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_is_replaced_in_the_path() {
    use std::os::unix::ffi::OsStrExt;
    each(watcher(), "bytes", a_tree(&[], false), |running, dir| {
        let name = std::ffi::OsStr::from_bytes(b"a\xffb");
        touch(&dir.join("root").join(name));
        running.expect("created @/a\u{fffd}b");
    });
}

#[test]
fn a_close_ends_a_waiting_next_with_null() {
    let dir = directory("close");
    let file = dir.join("file");
    std::fs::write(&file, "x").unwrap();
    let built = build("closer", CLOSER);
    for (label, mut command) in built.commands(&[&file]) {
        let output = command.output().unwrap();
        assert!(output.status.success(), "{label}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout), "waiter null\nafter null\n", "{label}");
    }
}

#[test]
fn a_missing_path_fails_and_a_narrowing_refuses_a_path_outside_it() {
    let dir = directory("refused");
    let inside = dir.join("inside");
    std::fs::create_dir(&inside).unwrap();
    std::fs::write(dir.join("outside"), "x").unwrap();
    let missing = dir.join("missing");
    for (label, command) in watcher().commands(&[&missing]) {
        let mut running = Running::start(label, command, &dir);
        running.expect("failed: file I/O failed");
    }
    let built = build("narrowed", NARROWED);
    let run = |path: &Path| {
        let mut lines = Vec::new();
        for (label, mut command) in built.commands(&[&inside, path]) {
            let output = command.output().unwrap();
            assert!(output.status.success(), "{label}: {}", String::from_utf8_lossy(&output.stderr));
            lines.push(String::from_utf8_lossy(&output.stdout).trim_end().to_string());
        }
        lines.dedup();
        assert_eq!(lines.len(), 1, "native and node differ: {lines:?}");
        lines.remove(0)
    };
    assert_eq!(run(&inside), "watching");
    assert_eq!(run(&dir.join("outside")), "failed: permission denied");
    assert_eq!(run(&inside.join("..").join("outside")), "failed: permission denied");
}

/// A watch waits on the event loop's 10 ms pass and takes no thread of its
/// own: a second of waiting on a tree of 101 directories costs little CPU
/// time.
#[cfg(target_os = "linux")]
#[test]
fn a_waiting_watch_takes_almost_no_cpu() {
    let dir = directory("idle");
    let root = dir.join("root");
    for i in 0..50 {
        std::fs::create_dir_all(root.join(format!("d{i}")).join("inner")).unwrap();
    }
    let (label, command) = watcher().commands(&[&root, Path::new("-r")]).into_iter().next().unwrap();
    let mut running = Running::start(label, command, &root);
    running.expect("ready");
    let started = Instant::now();
    std::thread::sleep(Duration::from_secs(1));
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", running.child.id())).unwrap();
    // utime and stime, fields 14 and 15, after the name in parentheses.
    let fields: Vec<&str> = stat.rsplit_once(')').unwrap().1.split_whitespace().collect();
    let ticks: u64 = fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap();
    // 100 ticks a second on Linux: 10 ticks is 100 ms, a tenth of the wait.
    assert!(ticks < 10, "{ticks} ticks of CPU in {:?}", started.elapsed());
}

/// On macOS the watches of a process hold at most half its soft
/// descriptor limit, and a quarter for files: with a limit of 256, a watch
/// of 3,000 files holds 64 of them and its directories, gives one
/// "overflow" for the files past that, and leaves the program descriptors
/// to read with and the directories followed (an earlier review:
/// such a watch took every descriptor, raising the limit as it went).
#[cfg(target_os = "macos")]
#[test]
fn a_watch_keeps_to_its_descriptor_budget() {
    let built = build("budget", BUDGET);
    let dir = directory("budget-tree");
    let root = dir.join("root");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    for i in 0..3000 {
        touch(&root.join(format!("f{i:04}")));
    }
    let mut command = Command::new("sh");
    command.arg("-c").arg("ulimit -n 256 && exec \"$0\" \"$@\"").arg(&built.native).arg(&root);
    let mut running = Running::start("native", command, &root);
    let held: usize = running.line().parse().unwrap();
    assert!(held < 128 + 16, "{held} descriptors under a limit of 256");
    running.expect("overflow @");
    running.expect("a read works: true");
    running.expect("created @/sub/new");
}

/// On node on macOS a directory watch holds memory of FSEvents' that V8
/// does not see, so a watch dropped unclosed is closed when it is
/// collected only if V8 collects: each holds a buffer of 1 MB that V8
/// counts (docs/m11-files.md, "Watching a path", item 7.7). 3,000 watches
/// started and dropped, 30 at a time, add less than 200 MB to what the
/// process holds: about 90 MB, where they added 400 MB and more before the
/// an earlier review.
#[cfg(target_os = "macos")]
#[test]
fn on_node_dropped_watches_are_closed() {
    let built = build("dropper", DROPPER);
    let dir = directory("dropped");
    std::fs::create_dir(dir.join("sub")).unwrap();
    touch(&dir.join("sub").join("f"));
    let Some((label, command)) = built.commands(&[&dir]).into_iter().find(|(l, _)| *l == "node") else {
        return;
    };
    let mut running = Running::start(label, command, &dir);
    running.expect("ready");
    let before = resident(running.child.id());
    assert_eq!(running.line_within(60), "dropped 3000");
    let after = resident(running.child.id());
    assert!(after < before + 200 * 1024, "{before} KB, then {after} KB");
}

/// The program's resident memory in KB.
#[cfg(target_os = "macos")]
fn resident(pid: u32) -> u64 {
    let out = Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

/// The program's open descriptors and, on Linux, its inotify watches, as
/// one count each.
fn held(pid: u32) -> (usize, usize) {
    if cfg!(target_os = "linux") {
        let fds: Vec<_> = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten().collect();
        let watches = fds
            .iter()
            .filter_map(|fd| {
                std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{}", fd.file_name().to_string_lossy()))
                    .ok()
            })
            .map(|info| info.lines().filter(|l| l.starts_with("inotify wd:")).count())
            .sum();
        (fds.len(), watches)
    } else {
        let out = Command::new("lsof").args(["-n", "-P", "-p", &pid.to_string()]).output().unwrap();
        (String::from_utf8_lossy(&out.stdout).lines().count(), 0)
    }
}

/// A recursive watch holds a watch (Linux) or a descriptor (macOS) for
/// each directory, and on macOS each file, and gives each back when it
/// goes: a tree made and removed 20 times leaves what the program holds as
/// it was.
#[test]
fn a_tree_made_and_removed_leaves_nothing_behind() {
    each(watcher(), "leak", a_tree(&[], true), |running, dir| {
        let root = dir.join("root");
        let deep = root.join("t").join("u").join("v");
        let mut seen = Seen::default();
        touch(&root.join("keep"));
        seen.expect(running, "created @/keep");
        let before = settled(running.child.id(), None);
        let before_names = fd_names(running.child.id());
        for _ in 0..20 {
            std::fs::create_dir_all(&deep).unwrap();
            touch(&deep.join("f"));
            seen.expect(running, "created @/t");
            seen.expect(running, "created @/t/u");
            seen.expect(running, "created @/t/u/v");
            seen.expect(running, "created @/t/u/v/f");
            std::fs::remove_dir_all(root.join("t")).unwrap();
            seen.expect(running, "removed @/t/u/v/f");
            seen.expect(running, "removed @/t/u/v");
            seen.expect(running, "removed @/t/u");
            seen.expect(running, "removed @/t");
        }
        // An event after the last removal, so the watch has settled.
        std::fs::write(root.join("keep"), "x").unwrap();
        seen.expect(running, "modified @/keep");
        assert_eq!(
            settled(running.child.id(), Some(before)),
            before,
            "{}: descriptors before {:?}, after {:?}; events {:?}",
            running.label,
            before_names,
            fd_names(running.child.id()),
            seen.0
        );
    });
}

/// `held`, once it holds still: native lists a directory outside the
/// watch's lock (runtime/watch.lsc, `relist`), so a listing's descriptor
/// may be open for a moment when /proc is read, as it was on loaded CI
/// hosts (10 descriptors for 9). It reads every 20 ms until 5 reads in a
/// row agree, or, given `want`, until one is `want`; at most 5 s, then the
/// last read.
fn settled(pid: u32, want: Option<(usize, usize)>) -> (usize, usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut last = held(pid);
    let mut same = 1;
    while std::time::Instant::now() < deadline {
        if Some(last) == want || (want.is_none() && same >= 5) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        let now = held(pid);
        same = if now == last { same + 1 } else { 1 };
        last = now;
    }
    last
}

/// The lines a test has read, for its failure's message.
#[derive(Default)]
struct Seen(Vec<String>);

impl Seen {
    /// `running.expect(want)`, naming every line read so far, and the
    /// ones that follow within a second, when it fails.
    fn expect(&mut self, running: &mut Running, want: &str) {
        let got = running.line();
        self.0.push(got.clone());
        if got != want {
            let mut after = Vec::new();
            while let Ok(line) = running.lines.recv_timeout(Duration::from_secs(1)) {
                after.push(line.trim_end().replace(&running.root, "@"));
            }
            panic!(
                "{}: got {got:?}, want {want:?}; read before: {:?}; after: {after:?}",
                running.label, self.0
            );
        }
    }
}

/// What each of the program's open descriptors names, for a failure's
/// message (Linux; empty elsewhere).
fn fd_names(pid: u32) -> Vec<String> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let mut out: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .map(|d| {
            d.flatten()
                .map(|fd| {
                    let target = std::fs::read_link(fd.path()).map(|t| t.display().to_string());
                    format!("{}={}", fd.file_name().to_string_lossy(), target.unwrap_or_default())
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// runtime/watch.lsc's `releaseWatch`, which runs only when a
/// watch start fails after its payload is made, so no ordinary test
/// reaches it: lsc2 built against a copy of the runtime whose watch.lsc
/// carries tests/fs_watch_failures/probe.lsc, as
/// tests/compiler_lsc2_map_hash.rs's `probed_lsc2` builds one, fails each
/// step of a start in turn, an allocation or, on macOS, kqueue's
/// `register`, for a directory and then for a regular file
/// (tests/fs_watch_failures/program.lsc). Every failed start
/// must close its descriptor and keep no block, under `--checked-heap`, but
/// the 2 that `IoError`'s family keeps by design. Two runtimes with one of
/// `releaseWatch`'s statements taken out each turn it red. It runs for
/// x86_64 Linux and, on an arm64 Mac, for arm64 macOS, where the starts
/// also fail at `register` (watch.lsc's two macOS callers).
#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
))]
mod failed_starts {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};

    /// The target this machine builds and runs is the shared word for it
    /// (tests/support/lsc2_build.rs, `HOST_TARGET`).
    use super::shared_lsc2::HOST_TARGET;

    const PROGRAM: &str = "tests/fs_watch_failures/program.lsc";
    const PROBE: &str = "tests/fs_watch_failures/probe.lsc";

    /// `releaseWatch`'s head, and the two statements whose loss the test must
    /// see: the shut that closes the descriptor and releases what the payload
    /// holds, and the store that clears the payload's drop callback, without
    /// which lsc2's heap keeps the payload (compiler/lsc2/heap.lsc,
    /// `releaseOps`), which the checked heap counts live since an earlier change.
    const RELEASE_WATCH: &str = "fn releaseWatch(buffer: Addr):\n";
    const RELEASE_WATCH_SHUT: &str = "fn releaseWatch(buffer: Addr):\n  shut(rt.data(buffer))\n";
    const RELEASE_WATCH_CLEAR: &str = "  buffer.offset(24).store(Addr, rt.null())\n  rt.release(buffer)\n";
    const START: &str = "fn startWatch(out: Addr, path: Addr, recursive: bool, cap: Addr):\n";
    const SEED: &str = "fn seed(watch: Addr):\n";
    const SUCCEED: &str = "fn succeed(out: Addr, buffer: Addr):\n";

    /// The blocks the program keeps by design once a start fails: the
    /// descriptor and table of `IoError`'s family member, made at its first
    /// box (tests/compiler_lsc2_checked_heap.rs, `KEPT_BLOCKS`' first kind).
    /// The same 2 whether one start fails, at any step, or all do
    /// (a probe on a PR build host, Nov 15); with no probe,
    /// where no start fails, the program counts 0.
    const KEPT: i64 = 2;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    /// A fresh directory for one build's files (`fresh`).
    fn scratch(name: &str) -> PathBuf {
        super::fresh(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fs-watch-failed-starts"), name)
    }

    /// Which of `releaseWatch`'s statements the probed runtime leaves out.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Mutation {
        None,
        NoShut,
        NoCallbackClear,
    }

    /// runtime/watch.lsc with the probe, and `mutation`'s statement taken out
    /// of `releaseWatch`.
    fn probed_watch(text: &str, probe: &str, mutation: Mutation) -> String {
        for anchor in [RELEASE_WATCH_SHUT, RELEASE_WATCH_CLEAR, SEED, SUCCEED] {
            assert_eq!(text.matches(anchor).count(), 1, "runtime/watch.lsc has `{}` once", anchor.trim());
        }
        assert!(text.contains(START), "runtime/watch.lsc has `{}`", START.trim());
        assert_eq!(
            text.matches("not register(watch, file, ").count(),
            2,
            "runtime/watch.lsc's macOS start calls `register` twice"
        );
        let mut probed = text
            .replace("rt.alloc(", "probeAlloc(")
            .replace("not register(watch, file, ", "not probeRegister(watch, file, ")
            .replace(START, &format!("{START}  probeArm()\n"))
            .replace(SEED, &format!("{SEED}  probeDisarm()\n"))
            .replace(SUCCEED, &format!("{SUCCEED}  probeSucceeded()\n"));
        match mutation {
            Mutation::None => {}
            Mutation::NoShut => probed = probed.replace(RELEASE_WATCH_SHUT, RELEASE_WATCH),
            Mutation::NoCallbackClear => {
                probed = probed.replace(RELEASE_WATCH_CLEAR, "  rt.release(buffer)\n")
            }
        }
        let probed = probed.replace(RELEASE_WATCH, &format!("{RELEASE_WATCH}  probeReleased()\n"));
        format!("{probed}\n{probe}")
    }

    /// lsc2 in a home of its own (`runtime_home`, tests/support/patched_runtime.rs)
    /// whose runtime/ is a copy of this checkout's with `probed_watch`'s
    /// watch.lsc.
    fn probed_lsc2(mutation: Mutation) -> PathBuf {
        let home = scratch(&format!("home-{mutation:?}")).join("home");
        crate::patched_runtime::runtime_home(&home, |runtime| {
            let watch = runtime.join("watch.lsc");
            let text = std::fs::read_to_string(&watch).unwrap();
            let probe = std::fs::read_to_string(root().join(PROBE)).unwrap();
            std::fs::write(&watch, probed_watch(&text, &probe, mutation)).unwrap();
        })
    }

    /// `program`'s run, with no stdin. A program just written can be busy for
    /// a moment (ETXTBSY): another test thread's fork may hold it open
    /// (rust-lang/rust issue 114554).
    fn run(program: &Path) -> Output {
        for _ in 0..100 {
            match Command::new(program).stdin(Stdio::null()).output() {
                Ok(output) => return output,
                Err(error) if error.raw_os_error() == Some(26) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(error) => panic!("cannot run {}: {error}", program.display()),
            }
        }
        panic!("{} stayed busy", program.display());
    }

    /// The count of the leak check's last line, `heap: <n> blocks live`.
    fn live_count(stderr: &str) -> Option<i64> {
        stderr.lines().last()?.strip_prefix("heap: ")?.strip_suffix(" blocks live")?.parse().ok()
    }

    /// What a checked build of `PROGRAM` by `mutation`'s probed lsc2 says.
    struct Probed {
        lines: Vec<String>,
        released: usize,
        registers: usize,
        live: Option<i64>,
    }

    fn probed_run(mutation: Mutation) -> Probed {
        let compiler = probed_lsc2(mutation);
        let directory = scratch(&format!("run-{mutation:?}"));
        let program = directory.join("checked");
        let built = Command::new(&compiler)
            .current_dir(root())
            .stdin(Stdio::null())
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .args(["--scheduled", "--target", HOST_TARGET, "--checked-heap", PROGRAM, "-o"])
            .arg(&program)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{mutation:?}: lsc2 --checked-heap {PROGRAM}: {:?}\n{}",
            built.status,
            String::from_utf8_lossy(&built.stderr)
        );
        let got = run(&program);
        let stderr = String::from_utf8_lossy(&got.stderr).to_string();
        assert!(got.status.success(), "{mutation:?}: {:?}\n{stderr}", got.status);
        let _ = std::fs::remove_dir_all(&directory);
        Probed {
            lines: String::from_utf8_lossy(&got.stdout).lines().map(str::to_string).collect(),
            released: stderr.lines().filter(|line| *line == "releaseWatch").count(),
            registers: stderr.lines().filter(|line| *line == "register").count(),
            live: live_count(&stderr),
        }
    }

    /// The failed starts a line `<kind>: failed starts: <n>` gives.
    fn failed_starts(lines: &[String], kind: &str) -> usize {
        let prefix = format!("{kind}: failed starts: ");
        let line = lines.iter().find(|line| line.starts_with(&prefix));
        line.and_then(|line| line[prefix.len()..].parse().ok())
            .unwrap_or_else(|| panic!("no `{prefix}` line: {lines:?}"))
    }

    #[test]
    fn failed_watch_starts_free_their_payload() {
        let got = probed_run(Mutation::None);
        let lines = &got.lines;
        let directory = failed_starts(lines, "directory");
        let file = failed_starts(lines, "file");
        assert!(lines.contains(&"directory: started: true".to_string()), "{lines:?}");
        assert!(lines.contains(&"file: started: true".to_string()), "{lines:?}");
        assert_eq!(lines.last().map(String::as_str), Some("descriptors kept: 0"), "{lines:?}");
        if cfg!(target_os = "linux") {
            // A directory: the payload, `newWatch`'s two copies and its area,
            // `newDir`, `mapWd`; a file: the first four.
            assert_eq!((directory, file), (6, 4), "Linux's failed starts: {lines:?}");
            assert_eq!(got.registers, 0, "Linux has no `register`");
        } else {
            // Each kind fails once at `register`: a directory after `newDir`,
            // a file after `newWatch`.
            assert_eq!(got.registers, 2, "macOS's failed `register` calls: {lines:?}");
            assert!(directory >= 6 && file >= 5, "macOS's failed starts: {lines:?}");
        }
        // Every failed start but each kind's first, at the payload itself,
        // goes through `releaseWatch`.
        assert_eq!(got.released, directory + file - 2, "releaseWatch's runs: {lines:?}");
        assert_eq!(got.live, Some(KEPT), "the leak check after the failed starts: {lines:?}");

        let no_shut = probed_run(Mutation::NoShut);
        assert_eq!(no_shut.released, got.released, "NoShut: releaseWatch's runs");
        assert_ne!(
            no_shut.lines.last().map(String::as_str),
            Some("descriptors kept: 0"),
            "NoShut: the failed starts' descriptors stay open: {:?}",
            no_shut.lines
        );
        assert!(
            no_shut.live.is_some_and(|n| n > KEPT),
            "NoShut: the payloads' children count live: {:?}",
            no_shut.live
        );

        let no_clear = probed_run(Mutation::NoCallbackClear);
        assert_eq!(no_clear.released, got.released, "NoCallbackClear: releaseWatch's runs");
        assert_eq!(
            no_clear.lines.last().map(String::as_str),
            Some("descriptors kept: 0"),
            "NoCallbackClear: shut still closes: {:?}",
            no_clear.lines
        );
        assert_eq!(
            no_clear.live,
            Some(KEPT + got.released as i64),
            "NoCallbackClear: each kept payload counts live"
        );
    }
}

/// A name listed, then gone before its lstat, on a
/// file system whose listing gives no type (DT_UNKNOWN). A name the
/// directory held keeps its record, and its directory is listed again,
/// which gives its "removed" (runtime/watch.lsc, `typeByStat` and
/// `compare`; node's `$watchStatGone`). Before, it had no type and read
/// as another file at its path, so a directory being removed gave
/// "created" before its "removed". A probed runtime makes the race
/// certain:
/// - every listing gives no type;
/// - once `.vanish` is in the directory, `typeByStat` finds a name that
///   starts with `v` gone: once, after removing it (rmdir), or, as a stale
///   listing gives it, every time with the name left in place.
///
/// Each case may make a folder before the watch starts or after
/// `.vanish`'s event, makes `.vanish`, then `keep`, and reads the events.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod vanished_names {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::shared_lsc2::HOST_TARGET;
    use super::{Running, WATCHER};

    const LISTED_TYPE: &str = "        let kind = record.offset(18).load(uint8)\n";
    const TYPE_BY_STAT: &str = "fn typeByStat(fd: int32, name: Addr, status: Addr) -> uint8:\n";
    const KEPT: &str = "      new.offset(36).store(int32, new.offset(36).load(int32).bitOr(vanishedBit()))\n      markDirty(watch, index)\n";
    const KEPT_TEST: &str = "      and old.offset(36).load(int32).bitAnd(vanishedBit()) == 0\n";

    /// How the probed runtime differs.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Probe {
        /// The name is removed, then found gone, once.
        Removed,
        /// The name stays and is found gone every time.
        Stale,
        /// `Removed`, with no branch in `compare` for a name gone.
        RemovedNoBranch,
        /// `Stale`, with no `markDirty` in that branch.
        StaleNoRelist,
        /// `Stale`, with no bound: the branch keeps the record every time.
        StaleNoBound,
    }

    /// `typeByStat`'s probe, ahead of its lstat: `.vanish` in the directory
    /// open as `fd` and a name that starts with `v` (118). Removed: the
    /// first time on this thread, the folder is removed (AT_REMOVEDIR,
    /// 512), so the lstat finds it gone. Stale: the name is said gone each
    /// time, and past 50 such readings on one thread the program ends
    /// (status 3), so a watch that lists without end fails rather than
    /// spins.
    fn probe(stale: bool) -> String {
        let action = if stale {
            "  count = rt.threadLocal(uint64, \"lsc.test.vanished_count\", 0)
  count.storeAligned(int, count.loadAligned(int).add(1, wrap))
  if count.loadAligned(int) > 50: _ = probeExit(3)
  true
"
        } else {
            "  once = rt.threadLocal(uint64, \"lsc.test.vanished_once\", 0)
  if once.loadAligned(int) != 0: return false
  once.storeAligned(int, 1)
  _ = probeUnlinkat(fd, name, 512)
  false
"
        };
        format!(
            "
@extern(\"lsc_sys_unlinkat\")
fn probeUnlinkat(dir: int32, path: Addr, flags: int32) -> int

@extern(\"lsc_sys_exit_group\")
fn probeExit(status: int32) -> int

fn probeVanish(fd: int32, name: Addr) -> bool:
  if name.load(uint8) != 118: return false
  marker = rt.table(uint8, [46, 118, 97, 110, 105, 115, 104, 0])
  status = rt.scratch(uint64, 32)
  if systemFstatat(fd, marker, status, symlinkNoFollow()) != 0: return false
{action}"
        )
    }

    /// A new folder for one build or one watch, never reused, so nothing
    /// is removed first. Its name had only the process id before, so under
    /// `cargo test`, whose tests share one process, the removed-before-lstat
    /// test and the new-name test both built in `build-Removed-<pid>` at
    /// once: one's `remove_dir_all` took the other's home from under it
    /// (NotFound) or its link of `lib` met the other's ("File exists";
    /// a PR build host, Nov 25 2026). Our CI's nextest runs each test in its
    /// own process, so it never met them.
    fn scratch(name: &str) -> PathBuf {
        super::fresh(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fs-watch-vanished"), name)
    }

    /// `WATCHER` built by an lsc2 whose watch.lsc has `probe`'s changes.
    fn probed_watcher(probe_kind: Probe) -> PathBuf {
        let directory = scratch(&format!("build-{probe_kind:?}"));
        let stale = matches!(probe_kind, Probe::Stale | Probe::StaleNoRelist | Probe::StaleNoBound);
        let compiler = crate::patched_runtime::runtime_home(&directory.join("home"), |runtime| {
            let path = runtime.join("watch.lsc");
            let mut text = std::fs::read_to_string(&path).unwrap();
            for anchor in [LISTED_TYPE, TYPE_BY_STAT, KEPT, KEPT_TEST] {
                assert_eq!(text.matches(anchor).count(), 1, "runtime/watch.lsc has `{}` once", anchor.trim());
            }
            text = text.replace(LISTED_TYPE, "        let kind = uint8(0)\n").replace(
                TYPE_BY_STAT,
                &format!("{TYPE_BY_STAT}  if probeVanish(fd, name): return vanishedType()\n"),
            );
            match probe_kind {
                Probe::Removed | Probe::Stale => {}
                // The branch never taken: the name reads as replaced.
                Probe::RemovedNoBranch => text = text.replace(KEPT_TEST, "      and false\n"),
                Probe::StaleNoRelist => text = text.replace(
                    KEPT,
                    "      new.offset(36).store(int32, new.offset(36).load(int32).bitOr(vanishedBit()))\n",
                ),
                Probe::StaleNoBound => text = text.replace(KEPT_TEST, "      and true\n"),
            }
            std::fs::write(&path, format!("{text}{}", probe(stale))).unwrap();
        });
        let source = directory.join("watcher.lsc");
        std::fs::write(&source, WATCHER).unwrap();
        let program = directory.join("watcher");
        let built = Command::new(&compiler)
            .stdin(Stdio::null())
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .args(["--scheduled", "--target", HOST_TARGET])
            .arg(&source)
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "lsc2 {}: {}",
            source.display(),
            String::from_utf8_lossy(&built.stderr)
        );
        program
    }

    /// The next line, failing with `seen` if the watch's output ended.
    fn next(running: &mut Running, name: &str, seen: &[String]) -> String {
        let line = running.line();
        assert!(!line.is_empty(), "{name}: the watch ended: {seen:?}");
        line
    }

    /// The lines to `want`'s, `want` included.
    fn through(running: &mut Running, name: &str, seen: &mut Vec<String>, want: &str) {
        loop {
            let line = next(running, name, seen);
            let done = line == want;
            seen.push(line);
            if done {
                return;
            }
        }
    }

    /// A watch of a new root, with `before` a folder in it, started on
    /// `program`, with its `ready` read and `.vanish` made and its event
    /// read.
    fn started(
        program: &Path,
        name: &str,
        before: Option<&str>,
        seen: &mut Vec<String>,
    ) -> (Running, PathBuf) {
        let root = scratch(name).join("root");
        std::fs::create_dir_all(&root).unwrap();
        if let Some(folder) = before {
            std::fs::create_dir(root.join(folder)).unwrap();
        }
        let mut command = Command::new(program);
        command.arg(&root).arg("-r");
        let mut running = Running::start("native", command, &root);
        running.expect("ready");
        std::fs::write(root.join(".vanish"), "").unwrap();
        through(&mut running, name, seen, "created @/.vanish");
        (running, root)
    }

    /// `keep` made after a moment, and the lines to its event.
    fn kept(running: &mut Running, root: &Path, name: &str, seen: &mut Vec<String>) {
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(root.join("keep"), "").unwrap();
        through(running, name, seen, "created @/keep");
    }

    /// The lines from `.vanish` to `keep`, with `before` and `after`
    /// folders made as `started` and the test say.
    fn lines(probe_kind: Probe, name: &str, before: Option<&str>, after: Option<&str>) -> Vec<String> {
        let mut seen = Vec::new();
        let (mut running, root) = started(&probed_watcher(probe_kind), name, before, &mut seen);
        if let Some(folder) = after {
            std::fs::create_dir(root.join(folder)).unwrap();
        }
        kept(&mut running, &root, name, &mut seen);
        seen
    }

    /// The watch holds `v1`, which goes between the listing and its lstat:
    /// it gives "removed @/v1" and no "created @/v1". Without `compare`'s
    /// branch, `v1` reads as replaced and gives "created @/v1" first, so the
    /// test can tell. (The re-list is not what gives "removed" here: the
    /// rmdir also hints the root, which is then listed anyway. The stale
    /// case below tells it apart.)
    #[test]
    fn a_folder_removed_before_its_lstat_gives_removed_alone() {
        let got = lines(Probe::Removed, "removed", Some("v1"), None);
        assert!(got.contains(&"removed @/v1".to_string()), "with the branch: {got:?}");
        assert!(!got.contains(&"created @/v1".to_string()), "with the branch: {got:?}");
        let mutant = lines(Probe::RemovedNoBranch, "removed-mutant", Some("v1"), None);
        assert!(
            mutant.contains(&"created @/v1".to_string()),
            "without the branch, `v1` reads as replaced: {mutant:?}"
        );
    }

    /// The watch holds `v1`, which stays, while lstat keeps finding it gone,
    /// as a stale listing gives it. The first time, its record is kept and
    /// the root listed again at once, with no hint from the kernel; that
    /// listing finds it gone again, and the bound reads it as it read
    /// before the record was kept: another file at its path, "created
    /// @/v1". Then the watch is quiet and `keep` has its event.
    /// - Without the re-list (`markDirty`), nothing comes until a hint.
    /// - Without the bound, the root is listed again without end, and the
    ///   probe ends the program past 50 readings.
    #[test]
    fn a_stale_listing_is_listed_again_once_then_read_as_before() {
        let name = "stale";
        let mut seen = Vec::new();
        let (mut running, root) = started(&probed_watcher(Probe::Stale), name, Some("v1"), &mut seen);
        let relisted =
            running.lines.recv_timeout(Duration::from_secs(5)).map(|l| l.replace(&running.root, "@"));
        assert_eq!(relisted.as_deref(), Ok("created @/v1"), "the re-list's event: {seen:?}");
        kept(&mut running, &root, name, &mut seen);

        let name = "stale-no-relist";
        let mut seen = Vec::new();
        let (running, _root) = started(&probed_watcher(Probe::StaleNoRelist), name, Some("v1"), &mut seen);
        let quiet = running.lines.recv_timeout(Duration::from_secs(5));
        assert!(
            matches!(quiet, Err(std::sync::mpsc::RecvTimeoutError::Timeout)),
            "without the re-list, no event comes without a hint: {quiet:?}"
        );

        let name = "stale-no-bound";
        let mut seen = Vec::new();
        let (mut running, root) = started(&probed_watcher(Probe::StaleNoBound), name, Some("v1"), &mut seen);
        std::fs::write(root.join("keep"), "").unwrap();
        let mut ended = false;
        for _ in 0..10 {
            if running.line().is_empty() {
                ended = true;
                break;
            }
        }
        assert!(ended, "without the bound, the probe ends the program");
        assert_eq!(
            running.child.wait().unwrap().code(),
            Some(3),
            "without the bound, the probe ends the program"
        );
    }

    /// A folder made after `.vanish`, `v2`, is a new name, gone before its
    /// lstat: it gives what any name made and removed gives, as on main.
    /// (`compare`'s new-name branch, which sets its type 0, changes no
    /// event: it keeps type 255 out of the record.)
    #[test]
    fn a_new_name_removed_before_its_lstat_gives_what_main_gives() {
        let got = lines(Probe::Removed, "new", None, Some("v2"));
        assert_eq!(got, ["created @/.vanish", "created @/v2", "removed @/v2", "created @/keep"], "{got:?}");
    }
}

/// A watch's `next` not waited is recorded as a missing wait, with its
/// help, and the check goes on: an error after it is listed too.
#[test]
fn a_next_not_waited_is_listed_with_the_errors_after_it() {
    let dir = scratch();
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("next-not-waited.lsc");
    std::fs::write(
        &src,
        "fn first(w: Watch) -> int:\n  e = w.next()\n  x: int = \"two\"\n  x\n\nfn main[log]():\n  pass\n",
    )
    .unwrap();
    let checked = Command::new(lsc_test_compiler::path()).arg("check").arg(&src).output().unwrap();
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(!checked.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            ":2:8: error: `next` waits for I/O; write `x <= w.next(...)`\n  help: write `e <= w.next()`"
        ),
        "{stderr}"
    );
    assert!(stderr.contains(":3:12: error: expected `int`, found `str`"), "{stderr}");
    // The wait check after the Watch branch finds the same place, and
    // `proofError` keeps one error there.
    assert_eq!(stderr.matches(":2:8: error:").count(), 1, "{stderr}");
}
