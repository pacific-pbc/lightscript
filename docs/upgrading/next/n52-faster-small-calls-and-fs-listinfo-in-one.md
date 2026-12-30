---
n: 52
kind: behaviour
fix: none
pr: 778
---

# Faster small calls, and `fs.listInfo` in one call

The numbers below were measured against 97eb94d0, before N19
reached main; N19's kept stack mappings and lock-free lookup now take
part of the same costs on their own.

1. What changed.
   1. A deep call that does not fit the task's stack runs on a stack
      segment of its own, and the worker keeps the segments its tasks'
      calls return, up to 4 and 4 MiB a worker with dynamic stacks (the
      default; with `--stack <size>`, 1/256 of it), across the tasks'
      suspends. A segment was mapped and unmapped for each such call,
      then kept by its task until the task next suspended: on
      the CI host, `json.parse` of a 5.6 MB journal a line a call from `main`
      took 472-492 ms before and 48-66 ms after. `json.parse` also reads
      its bytes in its scan loops directly. A worker with nothing to run
      gives its spares back: with `--stack` at once, since the arena is
      the whole program's; with dynamic stacks after 50 ms.
   2. `fs.listInfo` lists a directory and reads each name's info in one
      call, where it made one call for the list and one for each name:
      natively one hand-off to the I/O threads, which lstat each name in
      the directory they opened; on node one `readdir`, then the names'
      lstats on node's thread pool together, up to 32 at a time, or,
      under a narrowing such as `fs.read.under(dir)`, synchronously
      inside the walk that checks the directory. The entries, their order
      and their errors are as before. `fs.walk` still makes one call a
      name. On the CI host, 1000 calls on 12 names:
      natively 105-156 µs a call where it took 674-822 µs, and `fs.list`
      with an `fs.info` of each name 328-380 µs a pass where it took
      631-792 µs; on node 605-724 µs where it took 1,342-1,421 µs. A
      directory of 20,000 names: 0.12-0.24 s where it took 1.7-2.5 s.
   3. Natively, `fs.info`, `fs.exists`, `fs.realPath` and `fs.readLink`
      run on the calling task's worker instead of handing off to the I/O
      threads and back: on the CI host, a small `fs.info` took 23-36 µs where it
      took 46-76 µs. When no other task waits for the worker, it makes the
      system call without switching away from the task. A call in place
      that finds a task waiting after it gives the worker to it once.
      `fs.list` and `fs.listInfo` stayed on the I/O threads, since they
      cost what the directory holds; a small one of each later moved to
      the worker
      (docs/upgrading/next/a-small-fs-list-runs-on-the-tasks-worker.md,
      docs/upgrading/next/a-small-fs-listinfo-runs-on-the-tasks-worker.md).
      On node these single-path calls are unchanged.
   4. The yield before each `x <= f()` call of a program's own function
      returns at once when no task waits for the worker, where it went
      through the scheduler. A task that waits keeps its turn: the next
      such yield, or any wait, gives the worker to it.
   5. `fs.list` (and so `fs.listInfo` and `fs.walk`) sorts a directory's
      names once, after it reads them, natively and on node, where it put
      each in place as it read it: 20,000 names took 3.6 s. The order is
      the same, by bytes.
   6. On node, a listing under a narrowing (`fs.list` or `fs.listInfo`)
      ends one turn of the event loop after it reads the directory, so a
      deadline or cancel that came due during it takes effect (point 2.3).
   7. Tasks of rounds of `fs.listInfo` and `fs.list` of 12 names each,
      on the CI host, before these changes (97eb94d0) and after:
      1. 64 tasks of 50 rounds: 4.0-4.6 s (11-15 s of user CPU) before,
         0.75-1.0 s (1.8-2.4 s) after. `tests/runtime_small_calls.rs`
         holds it to its page faults.
      2. 256 tasks of 40 rounds: 20.4-23.9 s (86-99 s) before, 2.1-2.5 s
         (5.5-7.5 s) after.
      3. The same with `--stack 64_mib`: 3.4-4.3 s (5.9-9.4 s) before,
         2.2-2.5 s (6.5-12.3 s) after.
2. What they see. Speed, and these trade-offs. Nothing that compiled
   stops compiling, and the results are the same.
   1. Natively, `fs.listInfo` builds its entries on the calling task's
      worker, about 0.9 µs each, with no wait between them: on one CPU, a
      task that sleeps beside 4 tasks listing 20,000 names woke up to
      64-71 ms late, where it woke up to 27-30 ms late before. A `within`
      deadline that passes during a listing, or an `h.cancel()`, stops
      the task at the call's end, as before.
   2. On node, `fs.listInfo` is one operation too, so a `within`
      deadline or an `h.cancel()` takes effect when the whole listing
      ends, where it took effect between names before, and building the
      entries holds the event loop. On the CI host (node 22, under load), for
      5,000 names: `within(ms: 5, ...)` gave TimedOut after 220-249 ms
      where it took 43-47 ms, `h.cancel()` gave Cancelled after
      192-214 ms where it took 37-40 ms, and a task that sleeps 1 ms at a
      time beside the listing woke up to 85-88 ms late where it woke up
      to 27-29 ms late. For 20,000 names: 709-854 ms (110-126 ms
      before), 644-706 ms (102-105 ms) and 202-219 ms (77-79 ms). The
      listing is still 2.2-2.8 times as fast as before.
   3. On node, under a narrowing, the listing holds the event loop for
      its whole length, as a narrowed `fs.list` already did. On the CI host
      (node 22, under load), 5,000 names took 136-163 ms, and a task
      that sleeps 1 ms at a time beside the listing woke up to 95-100 ms
      late; 20,000 names took 527-587 ms, and the task woke up to
      400-415 ms late. A deadline that passed or a cancel that came
      during the listing stops the task when it ends, as on the root `fs`
      and natively: `within(ms: 5, ...)` gave TimedOut after 100-104 ms
      for 5,000 names, where it took 35-46 ms between names before, and
      after 390-415 ms for 20,000 (115-123 ms). Before, a narrowed
      `fs.list` on node ended in the same turn, and its task went on with
      the names after its deadline had passed or it was cancelled.
   4. Natively, while `fs.info`, `fs.exists`, `fs.realPath` or
      `fs.readLink` runs in place, the other tasks that wait for that
      worker wait for it too. That is microseconds on a local disk, but
      on a stalled network file system it is as long as the stall, where
      an I/O thread held it before. A `within` deadline that passes
      during the call, or an `h.cancel()`, stops the task at the call's
      end, as it did natively before.
3. Who it hits. Every program that makes small `fs` calls from many
   tasks, or deep calls in a loop, runs faster. No consumer calls
   `fs.listInfo` yet (the 9 consumer repos, Nov 5). A project that
   vendors `lib/json`, as project N, project C and project E do: its
   `parse.lsc` reads bytes in place (point 1.1), so its tree hash moves.
4. What to do. Re-copy a vendored `lib/json` from the release and run
   `lsc pkg lock` on each package whose lock records it, directly or
   through `lib/ot`, `lib/crdt`, `lib/jsonpath` or `lib/catalog_server`
   (item 17). A build does not check a path dependency's tree hash, so a
   stale lock still builds; `lsc pkg lock --check` reports it. A program
   that must not wait behind a stalled network file system can keep such
   paths' calls in a task of their own.
