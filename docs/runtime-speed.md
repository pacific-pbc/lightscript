# Run time: lsc against C, Rust and Go, measured

The await review
(a design decision, item 3) asked for a breakdown of the theoretical compiler and runtime
performance of this approach compared to others. This doc measures the
run-time half against C, Rust and Go, on the programs of
[bench/efficiency](../bench/efficiency/README.md) and on the JSON benchmark,
and fills in the efficiency audit's theoretical comparison with the
numbers. The compile-time half is [docs/compile-speed.md](compile-speed.md).

## Goal 6 per program

Moved from AGENTS.md design goal 6 on Nov 15. Newest first.

The Dec 29 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.17 to 1.79; release lsc 9fa150fe, main
c3521650 then; 11 runs of each program): lsc's programs take a median
0.887 times Rust's time over 35 programs, and 0.600 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.317. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 28 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.94 to 1.96; release lsc c80de6ee, main
ef317756 then; 11 runs of each program): lsc's programs take a median
0.889 times Rust's time over 35 programs, and 0.581 times Go's over the
29 that have a Go port. 23 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.317. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 27 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.29 to 2.07; release lsc 50a7983f, main
a16a738e then; 11 runs of each program): lsc's programs take a median
0.885 times Rust's time over 35 programs, and 0.573 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.315. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 26 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.27 to 2.14; release lsc 470cdd78, main
2c85b042 then; 11 runs of each program): lsc's programs take a median
0.887 times Rust's time over 35 programs, and 0.565 times Go's over the
29 that have a Go port. 25 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.318. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 25 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.56 to 1.95; release lsc c0a00f16, main
7ae92555 then; 11 runs of each program): lsc's programs take a median
0.890 times Rust's time over 35 programs, and 0.563 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.318. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 24 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.61 to 1.90; release lsc f2dc4a10, main
f5fbfc20 then; 11 runs of each program): lsc's programs take a median
0.902 times Rust's time over 35 programs, and 0.597 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.318. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 23 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.03 to 1.77; release lsc cadc9340, main
5d805fae then; 11 runs of each program): lsc's programs take a median
0.898 times Rust's time over 35 programs, and 0.581 times Go's over the
29 that have a Go port. 25 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.317. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 22 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.54 to 2.02; release lsc 2fbc426a, main
e6d2c695 then; 11 runs of each program): lsc's programs take a median
0.892 times Rust's time over 35 programs, and 0.588 times Go's over the
29 that have a Go port. 23 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.317. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 21 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.10 to 1.92; release lsc 7dd6c386, main
417b6c4b then; 11 runs of each program): lsc's programs take a median
0.892 times Rust's time over 35 programs, and 0.586 times Go's over the
29 that have a Go port. 25 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.315. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 20 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 1.18 to 1.94; release lsc 4cff8323, main
d24586c3 then; 11 runs of each program): lsc's programs take a median
0.903 times Rust's time over 35 programs, and 0.589 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.319. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 19 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.52 to 1.79; release lsc 6136b7e1, main
647f542e then; 11 runs of each program): lsc's programs take a median
0.900 times Rust's time over 35 programs, and 0.586 times Go's over the
29 that have a Go port. 22 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.316. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 18 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.28 to 1.92; release lsc 95cb5398, main
cf17dc81 then; 11 runs of each program): lsc's programs take a median
0.887 times Rust's time over 35 programs, and 0.580 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.317. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 17 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 0.95 to 1.75; release lsc a42496ec, main
dc416095 then; 11 runs of each program): lsc's programs take a median
0.882 times Rust's time over 35 programs, and 0.565 times Go's over the
29 that have a Go port. 23 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.316. Written by the nightly's land step (a
script in the nightly benchmark).

The Dec 15 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A
(m7a.4xlarge), 16 cores; load 1.21 to 1.96; release lsc ad5f31f3, main
b6229704 then; 11 runs of each program): lsc's programs take a median
0.894 times Rust's time over 35 programs, and 0.588 times Go's over the
29 that have a Go port. 24 of the 35 beat Rust; none over 2 times; the
slowest is small_eq at 1.318. Host-type break (c7a.4xlarge ->
m7a.4xlarge): the host type changed since the previous measurement, so
these numbers are not apples-to-apples with earlier ones. Written by the
nightly's land step (a script in the nightly benchmark).

The Dec 9 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 0.79 to 2.00; release lsc 3c932e4f, main 23d69f5c then; 11
runs of each program): lsc's programs take a median 0.886 times Rust's
time over 35 programs, and 0.593 times Go's over the 29 that have a Go
port. 24 of the 35 beat Rust; none over 2 times; the slowest is small_eq
at 1.316. Written by the nightly's land step (a script in the nightly
benchmark).

The Dec 7 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 0.26 to 1.89; release lsc 95d83913, main aeec7ab5 then; 11
runs of each program): lsc's programs take a median 0.905 times Rust's
time over 35 programs, and 0.564 times Go's over the 29 that have a Go
port. 25 of the 35 beat Rust; none over 2 times; the slowest is small_eq
at 1.317. Written by the nightly's land step (a script in the nightly
benchmark).

The Dec 6 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 0.67 to 1.94; release lsc 9d122573, main bd5d3bee then; 11
runs of each program): lsc's programs take a median 0.903 times Rust's
time over 35 programs, and 0.579 times Go's over the 29 that have a Go
port. 24 of the 35 beat Rust; none over 2 times; the slowest is small_eq
at 1.316. Written by the nightly's land step (a script in the nightly
benchmark).

The Dec 4 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 0.48 to 1.79; release lsc 12c7ecd7, main f83b2cad then; 11
runs of each program): lsc's programs take a median 0.887 times Rust's
time over 35 programs, and 0.570 times Go's over the 29 that have a Go
port. 25 of the 35 beat Rust; none over 2 times; the slowest is map_int
at 1.350. Written by the nightly's land step (a script in the nightly
benchmark).

The Dec 2 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 1.09 to 2.00; release lsc 16452295, main 496d35dd then; 11
runs of each program): lsc's programs take a median 0.889 times Rust's
time over 35 programs, and 0.581 times Go's over the 29 that have a Go
port. 25 of the 35 beat Rust; none over 2 times; the slowest is small_eq
at 1.318. Written by the nightly's land step (a script in the nightly
benchmark).

The Dec 1 nightly (a nightly benchmark, 2:30 AM ET; benchmark host A, 16
cores; load 1.10 to 2.00; release lsc ee18828a, main 87e3a00e then; 11
runs of each program): lsc's programs take a median 0.926 times Rust's
time over 35 programs, and 0.604 times Go's over the 29 that have a Go
port. 20 of the 35 beat Rust; none over 2 times; the slowest is small_eq
at 1.314. Written by the nightly's land step (a script in the nightly
benchmark).

The Nov 30 nightly (a nightly benchmark, 2:30 AM
ET; benchmark host A, 16 cores; load 0.68 to 1.94; release lsc eb932fb8, main
18b51aa9 then; 11 runs of each program): lsc's programs take a median
0.974 times Rust's time over 35 programs, and 0.576 times Go's over the
29 that have a Go port. 19 of the 35 beat Rust; none over 2 times; the
slowest is concat at 1.423. Written by the nightly's land step
(a script in the nightly benchmark).

assort, Nov 26 (written by hand, not by the nightly): the real-world case of fs.readText's one-call open. LightScript assort's `validate` takes 59 ms against Rust's 62 (0.95 times) with that change and the ab2cb970 libraries, on lsc-0fb1a9c9 (1:27 AM ET, a PR host, sides alternated, medians of 15 runs, 1-minute load about 43). An earlier run, whose host and load are not recorded here, had 79 against 68 (1.16 times); Rust's own time moved between the two, so the ratios compare, not the milliseconds. `gate --json` 57 against 61 ms, `export` 111 against 119, `render` 53 against 60: faster than Rust on every timed command.

The Nov 25 nightly (the nightly benchmark run, 2:30 AM
ET; benchmark host A, 16 cores; load 0.31 to 1.78; release lsc b5137f6a, main
5466b32f then; 11 runs of each program; record
the 20261125T073035Z results file):
lsc's programs take a median 0.980 times Rust's time over 33 programs,
and 0.638 times Go's over the 29 that have a Go port. 18 of the 33 beat
Rust; one over 2 times: select_fanin 2.922. Written by the nightly's
land step.

select_fanin, Nov 24 (written by hand, not by the nightly). It joined compare's set in a separate change; its first nightly row is the Nov 25 night (2.922 times Rust). On benchmark host B it was the goal-6 program furthest over 2x Rust. Where it stands, and what is left:
1. **Done:**
   - A select answered at once took a full yield every time, where send and receive yield once in 64; a fix took one-worker fan-in from 74.1 to 33.9 ms.
     - Measured on benchmark host B, exclusive, 11 interleaved rounds whose order rotates each round. Both lsc builds were from source: base bde7b798, head 7f961d31.
     - The record is `run2-reprofile-7f961d31-vs-bde7b798/m.txt` lines 27-28, in private records (`fanin-profile/`).
2. **Open at this writing, not yet on main:** a change to the select shuffle. It would draw from a per-thread seed rather than one global atomic. Measured at a further 0.926 on one worker (34.6 to 32.1 ms) and 0.898 on default workers (72.9 to 65.4 ms).
   - Measured on benchmark host C, exclusive, with 7 CPUs seen and a load of 0.00 at the start. 11 rounds alternated base and head, with the order flipped each round: base main 7f65003a, head 911adb13. The head's binaries are byte-identical to that change's.
   - The record is `select-seed/bench5.out` in private records (its T lines); the medians are of those lines.
3. **Placement, decided.** A design decision on spawn placement chose that a woken task joins its waker's worker when its own sleeps. To build next. It holds the profile records.
4. **Left: zeroing the select's frames** (`rep stosq`, about 57% of `lsc.select`'s own time, about 9 ms on one worker). That figure is the region sum of a perf annotate at 7f961d31 on one worker, benchmark host B. `rep stosq` alone is 43.99%. The record is `run2-reprofile-7f961d31-vs-bde7b798/perf-annotate-lsc.select-head-1worker.txt` line 107, in private records (`fanin-profile/`). It was dropped for now on Nov 24, because the stack-reserve check (a guard added after an earlier fix) reads dead frame slots as values. The check is switched on at run time (`LSC_STACK_RESERVE_CHECK`) and linked into every build that has `lsc.select`. So leaving frames unzeroed could hide an overrun from it, and the guard must measure exactly what it measures today.
   - **Audit of the select's four frames (runtime/channels.lsc; `order` in `selectArms`; `waiters` and `keys` in `selectWait`, or in `selectArms` after its first round for up to 4 arms; `claim` in `selectWaitWith`):** each is written before it is read.
     - `order`: filled at the top of `selectArms`'s first round and of each later round in `selectWaitWith`, before the shuffle and `selectTry`.
     - `claim`: stored as 0 by `selectQueue` before any waiter is pushed.
     - `waiters`: `waiterInit` writes all 5 words of every arm's waiter in `selectQueue`'s first loop, before any push, settle, requeue or server touches it.
     - `keys`: written by the parked loop just before `eventWaitAny`.
   - **Two ways to take it, if fan-in is still over target after placement.**
     - (a) Make the check a build-time choice, on only in test and `--dev` builds (tests/stack_reserve.rs already builds with `--dev`), then add a select-only unzeroed-frame opt-in. That changes the stack-reserve guard, and a release binary would no longer take `LSC_STACK_RESERVE_CHECK`.
     - (b) Leave it. A partial zero needs an unzeroed frame too, so it doesn't help.
   - **Moving the frames instead:** moving them into a `@noinline` wait function took one-worker fan-in to 0.758 (34.50 to 26.14 ms), but select_pingpong went to 1.037-1.039, so it was not shipped then; a later change ships it for selects of more than 4 arms; one of up to 4 declares small frames in `selectArms` after its first round. Measured on benchmark host C, exclusive, 7 CPUs seen, load 0.02 at the start, 11 alternating rounds, base main against head c1618bfa. The record is `select-seed/bench4.out` in private records. `rt.scratch` is zeroed by lsc as well, so switching to it changes nothing.

The Nov 24 nightly (the nightly benchmark run, 2:30 AM
ET; benchmark host A, 16 cores; load 0.38 to 1.90; release lsc dfbbe96b, main
eeba263a then; 11 runs of each program; record
the 20261124T073033Z results file):
lsc's programs take a median 1.048 times Rust's time over 30 programs,
and 0.643 times Go's over the 27 that have a Go port. 15 of the 30 beat
Rust; none over 2 times; the slowest is jsonbench at 1.956. Written by
the nightly's land step.

The Nov 23 and Nov 22 nightlies (the nightly benchmark run,
2:30 AM ET; the same host and settings as Nov 21 below; 11 runs of each
program; rustc 1.99.0 and Go 1.27.3):
- Nov 23, release lsc cb1b4f10 (main 3a716280 then; load 1.12 to 2.08,
  no run over the limit of 4; record
  the 20261123T073034Z results file):
  a median 1.035 times Rust's time over 30 programs, and 0.645 times
  Go's over the 27 with a Go port. 15 of the 30 beat Rust (arith 0.261,
  m25_while 0.329). None is over 2 times: trim_lines is 1.259 (4.284 on
  Nov 21) and find_text 0.866 (4.011). find_text's is the step down that Nov 21's
  entry expected from its `repeat` change and the SSE2 search;
  this entry does not trace trim_lines'. The
  slowest are jsonbench 1.966, testrunner_affected 1.546 and small_eq
  1.527.
- Nov 22, release lsc 98912e11 (main 5f2d343c then; load 0.91 to 1.93,
  no run over the limit; record
  the 20261122T073036Z results file):
  a median 1.034 times Rust's, 0.646 times Go's; 15 beat Rust; none
  over 2 times (trim_lines 1.271, find_text 0.854, jsonbench 1.929).

The Nov 21 nightly (the nightly benchmark run, 2:30
AM ET; benchmark host A, AMD EPYC 9R14, 16 CPUs, a dedicated host under a
plain 16-core reservation, not `--exclusive`; load 0.37 to 1.91, no run
over the harness's limit of 4; release lsc 232facac, main 8ba88c78
then; 11 runs of each program; rustc 1.99.0 and Go 1.27.3; record
the 20261121T073031Z results file):
lsc's programs take a median 1.077 times Rust's time over 30 programs,
and 0.644 times Go's over the 27 that have a Go port. 14 of the 30 beat
Rust, plain loops by the most (arith 0.262, m25_while 0.331). Over 2
times: trim_lines 4.284 (2.682 on Nov 14) and find_text 4.011, which joined
the programs after Nov 14. On Nov 21 find_text.lsc changed to build its
1 MB text of "a" with `"a".repeat(1000000)`, as its Rust and Go ports do,
in place of a million pushes and a `join`, which took 15 ms of list work
that the ports don't do and no row times (PR host C, with the SSE2 search in: 60.4 ms before and 43.1 ms after, Rust 44.2 and 44.3). Its
nightly line steps down at each of the two, this change and the SSE2 search, in the first release that carries it. The other five over 2 times on Nov 14 are
under 2 now: testrunner_affected 1.810, JSON 1.979, long_label 1.197,
pingpong 0.912 and map_int 1.447. spawn, `.then`, pingpong and service
compare with Rust's tokio on one thread, as on Nov 14.

The Nov 14 run (benchmark host A, AMD EPYC 9R14, 16 CPUs, a dedicated
host, load 0.92 before the run and at most 1.84 during it, main
f0b83e41, 11 interleaved rounds, no Go; record
the 20261114T214420Z results file):
lsc's programs take a median 1.30 times Rust's time over 29 programs
(Nov 13, CI host C, Intel, 23 programs: 2.0, and 1.1 times Go's). Plain
loops beat Rust (arith 0.26, m25_while 0.35). Over 2 times:
testrunner_affected 5.2, JSON 3.8, long_label 3.15, pingpong 2.8,
trim_lines 2.7 and map_int 2.04; `.then` is 1.96 (2.01 in another run
the same afternoon) and value copies 1.91. Dates for under 2 times:
pingpong Nov 15, map_int and JSON Nov 16, trim_lines and a steady
`.then` Nov 17; long_label and testrunner_affected are being profiled.
The PRs that close these gaps were open when measured.

Since then, the pingpong change (6411c2b5) on main 60c41c5c measured pingpong at 0.92
times Rust (lsc 21.33 ms against tokio current_thread's 23.23 ms,
medians of 11 interleaved rounds) on benchmark host A, 11:20 to 11:25 PM ET
on Nov 14. Record:
the 20261115T042001Z-8129 results file.
Nov 12's analysis is the next section.

## Nov 12: the self-hosted lsc, shipped as `lsc`, against C, Rust and Go

Measured Nov 12 2026 from 01:19 UTC, at main d67f463e, after lsc
replaced the Rust lsc. Every lsc program was built by
today's `lsc`, the self-hosted lsc's stage 2 (sha256 11ff0e9d…, built from the seed
lsc-b7399dd3 through stage 1 as README.md says), with no LLVM. The
sections below it measured the Rust lsc at LLVM `-O2` (Nov 5) and lsc
against it (the cut-over gate, Nov 8 and 9).

1. **lsc's programs take a median 2.3 times as long as Rust's,** over
   the 23 programs (Nov 5, the Rust lsc: 2.0). Plain loops beat Rust
   (`arith` 0.75, `m25_while` 0.80), and `cow_copy` is level (1.06).
2. **The JSON benchmark is 4.7 times Rust and 2.5 times Go** (837 ms;
   Rust 178, Go 340), where on Nov 5 it was level with Go.
3. **Generators lost the most:** `m25_generator` is 3.6 times Rust,
   against 1.03 with the Rust lsc, which lowered the generator to the
   same loop as `m25_while`.
4. **Channel round trips are 2.3 times tokio on one thread and Go**
   (`pingpong` 83.6 ms; tokio 35.8, Go 35.4), where they were 1.23
   and beat Go; `service` is 1.23 times (0.88). `spawn` is 6.9 times
   (3.5) and `.then` 15 (13). This run had a 28-CPU quota, and Nov 5's
   host none; what that costs these four was not measured.
5. **The largest gaps:** `value_copy` 112 times Rust (80), `.then` 15
   (13), `small_eq_paths` 13 (5.1), `spawn` 6.9 (3.5), `small_eq` 6.5
   (7.2) and `concat` 6.3 (5.0).

Setup:

1. Built on build host F (clang 19.1.1 `-O2 -pthread`, rustc 1.99.0 `cargo
   build --release` with tokio 1.54.1, go1.27.3 from go.dev) with
   `--phase build`; 90 variants built, none failed. Measured on CI host C:
   Intel Xeon Platinum 8375C, 64 CPUs, Linux 7.0.0-1014-aws, under a
   CI host reservation whose cgroup quota was 28 CPUs, with `--phase
   measure --runs 11 --wait-quiet 600`. Load 0.08 to 1.73, no run over
   the limit of 16. A different host and CPU from Nov 5's build host F (AMD EPYC
   7402P): compare ratios, not times.
2. An exclusive host was asked for first: build host F and CI host C each
   gave up after 15 minutes while CI's backlog after the forge
   pause held them, and CI host H serves main's tests first.
3. The record:
   the 20261112T011944Z results file
   (its `host` is CI host C's EC2 name).

Wall time, ms, medians of 11 runs (the Nov 5 lsc ÷ Rust in the last
column, from "Wall time, ms" below):

| Program | lsc | C | C write | Rust | Rust tokio | Rust tokio 1 thread | Go | lsc ÷ Rust | lsc ÷ Go | Nov 5 lsc ÷ Rust |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| empty | 2.33 | 1.19 |  | 1.33 |  |  | 2.14 | 1.75× | 1.09× | 2.02× |
| arith | 89.4 | 119 |  | 119 |  |  | 60.9 | 0.75× | 1.47× | 1.01× |
| m25_while | 10.8 | 13.6 |  | 13.6 |  |  | 6.95 | 0.80× | 1.56× | 1.05× |
| m25_generator | 48.8 |  |  | 13.6 |  |  | 7.14 | 3.59× | 6.83× | 1.03× |
| push | 12.9 | 6.42 |  | 6.77 |  |  | 21.8 | 1.90× | 0.59× | 1.91× |
| concat | 39.5 | 5.91 |  | 6.27 |  |  | 23.6 | 6.30× | 1.67× | 5.03× |
| closure_map | 48.3 | 26.8 |  | 27.5 |  |  | 48.3 | 1.76× | 1.00× | 3.92× |
| cow_copy | 63.9 | 57.7 |  | 60.0 |  |  | 116 | 1.06× | 0.55× | 1.02× |
| map_int | 37.6 |  |  | 14.8 |  |  | 21.1 | 2.54× | 1.79× | 2.10× |
| map_string | 86.5 |  |  | 64.5 |  |  | 56.8 | 1.34× | 1.52× | 1.14× |
| alloc_serial | 39.1 | 73.6 |  | 26.0 |  |  | 33.8 | 1.50× | 1.16× | 1.06× |
| alloc_parallel | 8.31 | 12.3 |  | 5.54 |  |  | 10.0 | 1.50× | 0.83× | 2.56× |
| print | 146 | 6.47 | 82.6 | 50.4 |  |  | 61.5 | 2.90× | 2.37× | 1.73× |
| spawn | 218 | 7447 |  | 18333 | 1101 | 31.7 | 49.1 | 6.89× | 4.44× | 3.53× |
| then | 740 | 5885 |  | 13093 | 1049 | 49.8 | 98.8 | 15× | 7.49× | 13× |
| pingpong | 83.6 |  |  | 716 | 1053 | 35.8 | 35.4 | 2.33× | 2.36× | 1.23× |
| service | 40.4 |  |  | 719 | 1059 | 32.8 | 36.5 | 1.23× | 1.11× | 0.88× |
| jsonbench | 837 |  |  | 178 |  |  | 340 | 4.70× | 2.46× | 3.58× |
| value_copy | 2793 |  |  | 25.0 |  |  | 80.0 | 112× | 35× | 80× |
| field_read | 31.9 |  |  | 10.5 |  |  | 28.7 | 3.06× | 1.11× | 3.21× |
| small_eq | 218 |  |  | 33.7 |  |  | 217 | 6.47× | 1.01× | 7.19× |
| list_pass | 3.61 |  |  | 3.09 |  |  | 3.62 | 1.17× | 1.00× | 1.25× |
| small_eq_paths | 67.4 |  |  | 5.36 |  |  | 71.7 | 13× | 0.94× | 5.14× |

The CPU time, peak RSS and self-timed rows are in the record. Among the
self-timed rows, `value_copy`'s `copy16` takes 1,995 ms against Rust's
2 and Go's 8, and jsonbench's `parse` 131 ms against Rust's 26 and Go's
75.

These `value_copy` numbers are out of date. A union's copy no longer
counts its buffers, and the tag test runs once, before the loop. On Nov
30, measured on an exclusive benchmark host (release lsc d96a00ba, the
medians of 15 runs), each `copyN` row takes 3 ms and each `callN` row 4,
against Rust's 2, for 1.23 times Rust's whole run. What is left is each
`callN` loop's overhead. Unrolling a loop once its leaf is inlined
(compiler/codegen/inline.lsc, `unrolledAfter`) cuts most of it: on the
same host, Nov 30, the medians of 21 interleaved runs in two sessions,
each `callN` row took 3 ms against main's 4 and Rust's 2, and value_copy
took 24.5 ms against main's 30.1 and Rust's 24.6; `perf stat -r 15`
counted 80.3M cycles against main's 100.4M and Rust's 80.4M (about 1.1
cycles a `callN` pass against main's 1.6, estimated from the cycles
saved, and Rust's 1.0).

## Takeaways (from Nov 5, the Rust lsc; items 8 and 9 lsc from Nov 7 to 9)

Measured Nov 5 2026 on build host F (AMD EPYC 7402P, 48 hardware threads), lsc
at forge/main c1cbc915. Medians of 11 runs. The load is in "Setup".

1. **Plain loops and copy-on-write lists run as fast as C and Rust.**
   `arith` (100 M saturating adds), the `m25` loops, `cow_copy` and
   `alloc_serial` are within 1.01 to 1.06 times Rust. Range proofs leave
   no checks in these loops, and LLVM gets the same IR it gets from
   `rustc`.
2. **Real programs are 3.6 times Rust and level with Go.** The JSON
   benchmark (parse and rewrite 10 MiB) takes 951 ms against Rust's 265 and
   Go's 984.
3. **Value copies are the largest gap.** Binding a union that holds 16
   strings, 10 M times, takes 2,086 ms against 4 ms in Rust and 12 in Go:
   each copy retains every buffer with an atomic add through out-of-line,
   stack-checked helpers. Rust and Go borrow. Inlining the helpers and plain counts inside a task
   ("Value copies" below) make each copy cheaper.
4. **Task switches beat Go and come within 1.23 times tokio on one
   thread.** A channel round trip between two tasks (`pingpong`, 100,000
   trips): lsc 60 ms, Go 84, tokio on one thread 48, tokio multi-thread
   1,889, OS threads 1,669. `service`: lsc 38, Go 81, tokio on one
   thread 43.
5. **`.then` is slow:** 819 ms for 100,000 continuations, against Go's 284
   and tokio's 61 on one thread. It burns 2.9 times its wall time in CPU.
6. **String literals cost an allocation each time they are evaluated.**
   `s = s + "0123456789"`, 1 M times, is 5 times Rust. Since L2.4 a
   literal is a static buffer instead, which cut `concat`'s instructions
   by 52% and its cycles by 45% (build host F, Nov 5, under load;
   the small-strings design decision).
   The table below is from before it.
7. **Start-up is 2.5 ms slower than C's.** An empty program takes 4.3 ms
   against C's 1.8 and Go's 3.3, because the runtime starts a worker per
   CPU (about 52 threads here) before `main`.
8. **lsc's programs take a median 1.15 times as long as the Rust lsc's** on
   the idle 6-CPU host at main bbfe4ae4 (Nov 9), the cut-over gate's number, and
   all 16 of the gate's programs are under 2 times, the worst
   `small_eq_paths` at 1.74. It was 1.13 at main 3d743b15 that morning
   (1.27 against the Rust lsc's pooled medians), before the structural `==`
   fixes, 1.59 on Nov 8 and 5.44 on Nov 5: "Nov 9: the gate at 1.15,
   every program under 2" below.
9. **Two-address forms on x86_64 (Nov 7)** made lsc's programs a median
   3% faster than main's lsc's, up to 51% (`small_eq_paths`), and lsc
   builds itself in 0.75 of the time: "Step 6, part 1" below. On arm64,
   measured only under QEMU, they take a median 0.95 of the time, and
   lsc built for arm64 is 0.72 the size.

## Setup

1. Measured on build host F: AMD EPYC 7402P 24-Core, 48 hardware threads, Linux
   6.8.0-146-generic, Nov 5 2026 from 14:20 UTC. build host F has clang 18 only,
   and lsc needs clang 19 on x86-64, so the programs were built on build host E
   at 14:17 UTC and copied over.
2. Load (1-minute average, read before each run):
   1. 0.00 to 0.96 for the single-thread programs, `empty` to
      `alloc_parallel`, and 0.96 to 1.27 for `print`;
   2. 1.37 to 10.5 during `spawn`, `then`, `pingpong` and `service`. The
      C and Rust thread versions start 100,000 OS threads, and tokio's
      default runtime starts 48 workers, so most of this load is the
      benchmarks' own;
   3. 3.24 to 8.22 for `jsonbench` to `small_eq_paths`, falling as the
      thread benchmarks' load decayed.
   No run was over the harness's limit of 0.25 per CPU (12).
3. Compilers, all for generic x86-64 (no `-march`):
   1. lsc at forge/main c1cbc915, a release build: LLVM `-O2` with ThinLTO
      through clang 19.1.1;
   2. C: clang 19.1.1 `-O2 -pthread`;
   3. Rust: rustc 1.99.0, `cargo build --release` with its defaults
      (opt-level 3, 16 codegen units, no LTO), tokio 1.54.1;
   4. Go: go1.27.3, `go build` with its defaults.
4. The raw record, with every run, is
   the 20261105T142020Z results file.

## Method

1. **Ports.** Each program in bench/efficiency has a Rust and a Go port in
   [bench/efficiency/ports](../bench/efficiency/ports), and the simpler ones
   a C port, except the three real programs, testrunner_affected,
   compare_medians and long_label, which have a Rust port only. Each port is written the way that language is usually
   written, not transliterated:
   1. Rust borrows where the lsc program copies a value it only reads
      (`value_copy`, `field_read`, `small_eq`), and Go passes pointers.
      That is the cost the comparison is meant to show.
   2. Go appends with `strings.Builder`; `+=` would be quadratic.
   3. Each language's own saturating add: `saturating_add` in Rust,
      `__builtin_add_overflow` in C, a two-branch helper in Go.
   4. No `black_box` or volatile: every program prints its result, as the
      lsc programs do, so the optimizer cannot drop the work.
2. **Task benchmarks in Rust come three ways:** one OS thread per task
   (`std::thread`), tokio's default multi-thread runtime, and tokio's
   `current_thread` runtime. With `#[tokio::main]` the main future runs on
   the main thread, not a worker, so on the multi-thread runtime each wait
   crosses threads. "lsc ÷ Rust" is against the fastest of the three. C
   uses one pthread per task.
3. **The JSON benchmark** is
   [lib/json/tests/benchmark](../lib/json/tests/benchmark) in lsc, the Go
   port in [bench/compile-speed/go/jsonbench](../bench/compile-speed/go/jsonbench),
   and a Rust port with the same tape parser and writer
   (`ports/rust/src/bin/jsonbench.rs`, std only). The input is generated:
   10 MiB, 86,751 JSON lines. It prints `parse` and `parse_write` times
   of its own.
4. **Checked output.** Before timing, each port runs once, and its
   standard output must equal the lsc program's, with the numbers after
   `ms=` taken out. The JSON benchmark's output files must be equal byte
   for byte. A variant that differs is not timed.
5. **Interleaved rounds.** Each of the 11 rounds runs every variant of a
   program once, and the order rotates by one each round, so a slow
   minute hits every language alike. The tables show medians.
6. **What a number is:**
   1. Wall time: `clock.monoNs()` around a `/usr/bin/time` child. It
      includes starting `/usr/bin/time`: `/usr/bin/time /bin/true`
      took 2.40 ms (median).
   2. CPU time: user plus system from `/usr/bin/time`, in 10 ms steps, so
      CPU times under about 50 ms are noise.
   3. Peak RSS from `/usr/bin/time`. Linux 6.x keeps RSS counters per CPU
      and folds them into `ru_maxrss` late, so a process under about 1 MB
      that spreads its pages over ~52 threads reads 0. The table shows
      those as "<1", with no ratio.
   4. Self-timed rows: what the program printed for each of its loops
      (`copy16_ms=`), median over the 11 runs, in whole ms.
7. **One fix came out of the method.** The first run read every lsc
   wall time on the 10 ms grid (empty: 9.8 ms). The runtime reaped
   children on its readiness thread's 10 ms tick, so the harness's
   `p.wait()` returned up to 10 ms late. A change (merged Nov 5, ff0311e6)
   wakes `p.wait()` as the child exits, through a pidfd. The harness for
   the run above was built with that change, from that change's branch (its wall
   times are off the 10 ms grid: `empty` 4.3 ms); the programs it timed
   were built with lsc at c1cbc915. Every lsc script that waits on a child
   gains on Linux: 200 `proc.output` calls went from about 2,050 ms to
   about 400 ms on build host E.

## Results

### Wall time, ms

| Program | lsc | C | C write | Rust | Rust tokio | Rust tokio 1 thread | Go | lsc ÷ Rust | lsc ÷ Go |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| empty | 4.32 | 1.78 |  | 2.14 |  |  | 3.29 | 2.02× | 1.32× |
| arith | 133 | 131 |  | 131 |  |  | 72.8 | 1.01× | 1.83× |
| m25_while | 20.7 | 19.7 |  | 19.7 |  |  | 10.8 | 1.05× | 1.91× |
| m25_generator | 20.4 |  |  | 19.7 |  |  | 11.5 | 1.03× | 1.78× |
| push | 23.9 | 13.0 |  | 12.5 |  |  | 49.5 | 1.91× | 0.48× |
| concat | 67.7 | 12.9 |  | 13.5 |  |  | 62.4 | 5.03× | 1.09× |
| closure_map | 169 | 42.8 |  | 43.0 |  |  | 140 | 3.92× | 1.21× |
| cow_copy | 69.0 | 66.1 |  | 67.4 |  |  | 447 | 1.02× | 0.15× |
| map_int | 53.0 |  |  | 25.3 |  |  | 39.6 | 2.10× | 1.34× |
| map_string | 99.4 |  |  | 87.5 |  |  | 122 | 1.14× | 0.82× |
| alloc_serial | 46.6 | 133 |  | 43.9 |  |  | 69.4 | 1.06× | 0.67× |
| alloc_parallel | 26.5 | 26.5 |  | 10.4 |  |  | 17.9 | 2.56× | 1.48× |
| print | 246 | 14.0 | 248 | 142 |  |  | 167 | 1.73× | 1.48× |
| spawn | 149 | 5558 |  | 7486 | 1603 | 42.2 | 132 | 3.53× | 1.13× |
| then | 819 | 7621 |  | 10920 | 1984 | 60.8 | 284 | 13× | 2.88× |
| pingpong | 59.5 |  |  | 1669 | 1889 | 48.3 | 84.2 | 1.23× | 0.71× |
| service | 38.2 |  |  | 1754 | 1610 | 43.4 | 81.4 | 0.88× | 0.47× |
| jsonbench | 951 |  |  | 265 |  |  | 984 | 3.58× | 0.97× |
| value_copy | 2794 |  |  | 34.8 |  |  | 97.0 | 80× | 29× |
| field_read | 48.7 |  |  | 15.2 |  |  | 39.7 | 3.21× | 1.23× |
| small_eq | 368 |  |  | 51.2 |  |  | 257 | 7.19× | 1.43× |
| list_pass | 5.16 |  |  | 4.12 |  |  | 5.99 | 1.25× | 0.86× |
| small_eq_paths | 44.0 |  |  | 8.57 |  |  | 88.6 | 5.14× | 0.50× |

"C write" is `print_write.c`: the same two unbuffered `write` calls per
line that lsc makes. `C` for `print` is buffered `printf`.

Spread (slowest minus fastest, over the median) was under 10% for the
long lsc runs (`arith`, `concat`, `closure_map`, `map_*`, `print`,
`jsonbench`, `value_copy`, `small_eq`), and 20% to 70% for runs under
about 25 ms and for the thread benchmarks. Per-run times are in the JSON.

### CPU time, where it differs from wall time, ms

| Program | lsc | C | Rust | Rust tokio | Rust tokio 1 thread | Go |
| --- | --- | --- | --- | --- | --- | --- |
| alloc_parallel | 80 | 160 | 40 |  |  | 80 |
| spawn | 240 | 6080 | 7940 | 2380 | 30 | 180 |
| then | 2340 | 10090 | 15300 | 2850 | 50 | 430 |
| jsonbench | 950 |  | 250 |  |  | 1250 |

### Peak RSS, MB

| Program | lsc | C | Rust | Go |
| --- | --- | --- | --- | --- |
| push | 15.4 | 8.6 | 9.4 | 30.2 |
| concat | 25.5 | 10.9 | 10.9 | 35.2 |
| closure_map | 15.4 | 16.5 | 16.9 | 55.1 |
| cow_copy | 15.4 | 16.8 | 16.9 | 71.8 |
| map_int | 13.9 |  | 8.0 | 8.2 |
| map_string | 22.9 |  | 17.2 | 14.2 |
| jsonbench | 50.6 |  | 23.2 | 57.7 |

The other programs stay under 2 MB in C and Rust and under 8 MB in Go;
lsc reads "<1" for them (Method, item 6.3).

### Self-timed rows, ms

| Program: row | lsc | Rust | Go | lsc ÷ Rust | lsc ÷ Go |
| --- | --- | --- | --- | --- | --- |
| jsonbench: parse | 138 | 42 | 231 | 3.29× | 0.60× |
| jsonbench: parse_write | 695 | 185 | 698 | 3.76× | 1.00× |
| value_copy: copy0 | 13 | 4 | 16 | 3.25× | 0.81× |
| value_copy: copy1 | 107 | 4 | 14 | 27× | 7.64× |
| value_copy: copy4 | 471 | 4 | 12 | 118× | 39× |
| value_copy: copy16 | 2086 | 4 | 12 | 522× | 174× |
| value_copy: call0 | 6 | 4 | 9 | 1.50× | 0.67× |
| value_copy: call4 | 6 | 3 | 9 | 2.00× | 0.67× |
| value_copy: call16 | 94 | 3 | 9 | 31× | 10× |
| field_read: field_read16 | 12 | 4 | 9 | 3.00× | 1.33× |
| small_eq: eq_name | 34 | 4 | 47 | 8.50× | 0.72× |
| small_eq: eq_by_hand | 209 | 3 | 54 | 70× | 3.87× |
| small_eq_paths: path8_equal | 9 | 0 | 16 | n/a | 0.56× |
| small_eq_paths: path8_same_buffer | 1 | 0 | 14 | n/a | 0.07× |

The full set of rows is in the JSON. Rust's rows at 0 to 4 ms mean the
loop was reduced to almost nothing, which the borrow allows.

The `value_copy` rows above are out of date: see the note under the Nov
12 table. On Nov 30, `copy16` took 3 ms and `call16` 4, against Rust's 2.

## Why the gaps

Each line names the mechanism and the fix that is decided or planned.
`perf` is blocked on these hosts (`perf_event_paranoid` 4), so the causes
come from the IR and from benchmarks that isolate one mechanism, not from
a profile.

1. **Value copies** (`value_copy`, `field_read`, `small_eq`): a binding
   copies the value, and the copy retains each buffer it holds with an
   `atomicrmw add`, through `lsc.keep.T` helpers that are out of line and
   stack-checked. Borrowed parameters already made `call0` to
   `call4` cheap; `call16` still costs 94 ms, which is not explained yet.
   A binding that is only read still owns under the borrowed-parameters rule, so `copy16`
   pays in full. The decided fixes make each copy cheaper: inlining the
   leaf helpers, without a stack check, and plain counts inside a
   task
   (the value-copy-cost design decision).
   The inlining is to be re-measured now that parameters borrow.
   Nov 12, lsc: on CI host C (Xeon 8375C) each copy that retains costs
   two locked updates per buffer, about 12 ns: 16 inline `lock xadd`
   retains, then 16 calls of heap.lsc's `release`, each a `lock xadd`,
   at the block's end. A C loop of the same 32 locked updates takes
   1,700 ms for 10 million rounds, and 105 ms with plain counts. A plain
   binding of a plain binding or a parameter not taken `mut` now borrows
   its place, with no copy and no counts (compiler/lsc/lower_moves.lsc,
   item 4): `copy16` 1,996 ms to 17, `value_copy` 2,796 ms to 139, 5.5
   times Rust (main 280517eb, load 11). Copies that must own still pay
   the atomics: plain counts inside a task are their fix.
2. **String literals** (`concat`, `map_string`): each evaluation of a
   literal allocated a heap buffer and copied the bytes in. Since L2.4 it
   points at a static buffer and allocates nothing
   (the small-strings design decision);
   inline strings of up to 15 bytes, which would also cover short strings
   made at run time, stay open (audit item 5).
3. **Closures** (`closure_map`): `xs.map(f)` calls `f` through a pointer
   for each item, where Rust and C inline it and vectorize. The fix is
   closure specialization (audit item 8).
4. **Maps** (`map_int`, 2.1×): Rust's `HashMap` with its default SipHash
   is still twice as fast. Not profiled; audit item 7 (the map hash) is
   the planned fix.
5. **Pushes** (`push`, 1.9×): not profiled. Each push tests that the list
   is unshared before writing in place; Rust's `Vec::push` does not.
6. **Output** (`print`): two `write` calls per line and no buffering,
   the same cost as `print_write.c`. Buffered output (audit item 18) would
   bring it toward C's 14 ms.
7. **`.then`** (`then`): 819 ms of wall time and 2,340 ms of CPU, against
   Go's 284 and 430, so several workers are busy at once. Found Nov 12:
   the continuation started at once, took the receiver's place in its
   worker's next slot, and sent the receiver to another worker, so the
   pair crossed threads at each step. With one worker
   (`LSC_CPU_WORKERS=1`) `then` took 0.52 s, with 14 0.83 s, while
   `spawn` stayed at 0.20 s. Since `lsc_task_spawn_then` the continuation
   starts parked on its receiver's task and runs on the worker that ended
   it: CI host C, under a 10-CPU quota and load 13 to 37, `then` 419 ms
   against 794 at main 280517eb in the same window (tokio on one thread
   54.3 and 52.2), now about twice `spawn` (219), as two tasks should be;
   tests/then_speed.rs guards that ratio. The rest was `spawn`'s own
   cost, and `spawn`'s gap too: each task's end and each first unstarted
   spawn broadcast the supervisor's condition, and the supervisor then
   took the scheduler's mutex. strace counted 628,268 futex calls for
   `spawn`'s 100,000 tasks on 2 workers. Since the supervisor wakes only
   when it has something to decide (a task with no owner or the last task
   ends; a first unstarted spawn finds no hand-off deadline set), 825.
   CI host C, 16-CPU quota, load 2 to 23, main 85eb0265 against the change
   in the same window: `spawn` 227 to 55.1 ms (tokio on one thread 32.3
   and 33.3), `then` 424 to 96.0 (50.2 and 52.4), `pingpong` 83.4 and
   82.6, `service` 41.0 and 41.0. tests/supervisor_wakes.rs counts the
   wakes (`LSC_SCHEDULER_LOG=1`).
8. **Parallel allocation** (`alloc_parallel`): level with C's `malloc`
   and `snprintf`; Rust is 2.6 times faster. Not profiled.
9. **Start-up** (`empty`): the runtime starts one worker per CPU, each
   with an 8 MB stack mapping, before `main`. A lazily grown pool would
   give back about 2 ms per run, which matters to short scripts.
10. **Where Go is faster than all three** (`arith`, `m25_*`): Go's
    saturating add compiles to a compare and branch, which the predictor
    learns; LLVM's `sadd.sat` becomes a chain of `cmov`s. lsc, C and Rust
    all get the same code here, so this is LLVM, not LightScript.

## The theoretical comparison, measured

The efficiency audit started a table of what each design allows at best
(the efficiency audit design decision,
"The theoretical comparison, started"). The same rows, with what was
measured today:

| Mechanism | LightScript at best | LightScript today | Rust | Go |
| --- | --- | --- | --- | --- |
| Memory freeing | at last use, no pauses | at scope end, some moves (first step of the freeing design); `cow_copy` level with C | at scope end | tracing collector; `cow_copy` 6.5× Rust |
| Count cost | a count per shared buffer; atomic only across tasks | atomic, out of line; `copy16` 522× Rust | only `Rc` and `Arc` | none |
| Bounds and overflow | proven, no check | proven: `arith` and `m25` 1.01–1.05× Rust | checked unless elided | checked |
| Concurrency | green threads, no colors | `pingpong` 1.23× tokio on one thread, 0.71× Go; `.then` 2.9× Go | async state machines | green threads |
| Strings | inline up to 15 bytes | static literals since L2.4; before it, a heap buffer per literal: `concat` 5× Rust | `&'static str` | static strings |
| Start-up | — | 4.3 ms, a worker per CPU | 2.1 ms | 3.3 ms |
| Compiler | LLVM now; own backend in stage two | whole-program LLVM `-O2` with ThinLTO | LLVM per crate | own backend |

1. The audit's hypothesis was that with its fixes LightScript comes near
   Rust. Today it already does where proofs carry the load (loops,
   bounds, overflow) and where copy-on-write avoids copies. The rest of
   the distance is in counts, literals, closures and maps, each with a
   decided or planned fix.
2. The concurrency model costs less than expected: green threads beat
   Go's on channel round trips and come within 1.23× of tokio on one
   thread, without async coloring.
3. Compile time is the other half of the question, and there lsc is
   far behind Go: a no-op build of bench took 25.8 s against Go's 0.18 s
   on build host C on Nov 5 (AGENTS.md, design goal "Builds faster than Go").
   The causes and the plan are in [docs/compile-speed.md](compile-speed.md).

## lsc against the Rust lsc -O2 (the cut-over gate)

lsc, the self-hosted compiler, replaces the Rust lsc (AGENTS.md, "One
compiler"). One guard on the cut-over is the speed of the programs lsc
builds against the Rust lsc's -O2 builds. The gate's number is the median,
over 16 pinned programs, of lsc's median wall time over the Rust lsc's. The 16
are those where the Rust lsc took at least 40 ms in the baseline below; shorter
programs are mostly start-up and the 2 ms `/usr/bin/time` floor. The list
is pinned (`gatePrograms` in the comparison harness's report), so the
median does not move when a program's time crosses 40 ms. A program
counts only when all of its Rust lsc and lsc runs exited 0 and printed the Rust lsc's
output; otherwise the report names it, and the median is not the gate's
number. It is measured on an idle host (the maintainers'
choice). `--lsc2` (the harness's name for the self-hosted lsc, kept until that repo renames it) in the efficiency comparison harness computes it
([bench/efficiency/README.md](../bench/efficiency/README.md)), and the
record keeps it as `lsc2_gate`.

### Takeaways

Measured Nov 5 2026 on the idle 6-CPU host (AMD EPYC 7713, 6 CPUs), the Rust lsc and lsc
both at forge/main bc8faa16. Medians of 11 interleaved runs, every lsc
build's output checked against the Rust lsc's.

1. **lsc's programs take a median 5.44 times as long as the Rust lsc's,** over
   the 16 programs where the Rust lsc takes at least 40 ms, the gate's programs.
   All 23 programs built with lsc, and every run of each printed what
   the Rust lsc's printed.
2. **The five worst are maps, large copies and structural `==`,** at 9.6
   to 16 times:
   1. `cow_copy` (15×): lsc's stopgap heap gives each block of 1 MiB or
      more its own mapping and unmaps it on release, so every copy of the
      8 MB list faults in fresh zeroed pages. 580 of its 800 ms of CPU are
      in the kernel, against 10 ms for the Rust lsc. The branch
      lsc/codegen-heap-large (1922ebb9) keeps such blocks for reuse.
   2. `map_int` (13×) and `map_string` (9.6×): the maps' SipHash runs
      through helpers that are not inlined, with every value in a frame
      slot. Their time is all user time.
   3. `small_eq_paths` (16×) and `small_eq` (11×): not profiled (perf is
      blocked on the 6-CPU host too). Each `==` calls `eq.T`
      (compiler/lsc/lower_equality.lsc), and the cost is per call more
      than per item: `path1_equal` is 24× and `eq_empty_list` 18×. That
      fits calls with no inlining and every value in a frame slot.
3. **Scalar loops are 6.7 times** among the gate's programs (`arith`,
   `field_read`), and `m25_while`, at 17 ms outside the gate, 5.6
   times. lsc has no register allocator and no
   inliner: each op loads its operands from frame slots into rax and rcx
   and stores its result back. The allocator and inliner are in
   the register-allocation design decision.
4. **lsc wins where the Rust lsc's runtime pays for its worker pool.** The Rust lsc starts
   a worker per CPU before `main`; lsc's programs that start no task run
   on one thread. `print` is 0.45×: under `strace -f -c`, the Rust lsc makes an
   `fstat` per line and about 466,000 futex calls beside its 100,000
   writes, and lsc makes the writes alone. `service` is 0.12× (4 ms
   against 34; lsc's makes no thread and no futex call) and `empty`
   0.66×. `print` counts in the gate and pulls
   the median down; the other two are under 40 ms. This was measured
   before the fix of Nov 5 that runs every Linux program's
   `main` on the scheduler (compiler/lsc/units.lsc, `schedulesEveryProgram`): on Linux,
   lsc's programs now run on the scheduler too, with one worker until
   tasks need more, so these three need measuring again. arm64
   macOS programs run on it too since a later change.
5. **Task programs are closest:** `then` 1.46×, `spawn` 2.91×.
6. The ship-over assessment's 1.8 to 2.2 times came from build host C at load 64
   to 172, where waiting for a CPU adds to both compilers' times and
   shrinks the ratio. An ad-hoc 7-run script on the idle 6-CPU host and a second one gave
   5.0×, with `/usr/bin/time`'s 10 ms steps and no output check. This
   section's method and number replace both.

### Setup

1. Measured on the 6-CPU host: AMD EPYC 7713 64-Core, 6 CPUs, Linux
   6.8.0-134-generic, Nov 5 2026 from 18:13 to 18:32 UTC. The 6-CPU host's
   hostname reads `localhost`, so the record's `host` says so.
2. Load (1-minute average, read before each run, across every column):
   0.00 when it started, and 0.00 to 1.22 for every program but `then`
   (1.07 to 2.10, the record's maximum) and `pingpong` (1.20 to 1.63),
   where the C and Rust thread ports start 100,000 OS threads. `service`
   read 0.94 to 1.22, and the programs after it 1.00 to 1.08. One
   single-thread benchmark running alone reads about 1.0 here. The 55
   runs over the harness's limit of 1.5 (0.25 per CPU) were all in `then`
   (33) and `pingpong` (22).
3. Built on CI host I at 18:08 UTC, since the 6-CPU host has no toolchain:
   1. lsc at forge/main bc8faa16, a release build: LLVM `-O2` with
      ThinLTO through clang 19.1.1;
   2. lsc at the same commit, stage 1: built by that Rust lsc with
      `lsc build compiler/lsc --memory 4gb`, the spelling at bc8faa16
      (`4_gib` from c4c6a9d8; no `--memory` since 647d8dda). It builds
      each program with `lsc <file.lsc> -o <out>`, its defaults;
   3. C with clang 19.1.1 `-O2 -pthread`, Rust 1.99.0, Go 1.27.3, as in
      "Setup" above.
4. The raw record, with every run:
   the 20261105T181327Z results file.
   The harness that wrote it chose the gate's programs by the 40 ms
   threshold, so its `lsc2_gate` is in an older shape: `min_lsc_ms`
   where the harness now writes `gate_programs` (the 16 names),
   `missing` as a list of names where it now writes objects with `name`
   and `reason`, and no `others`. The 16 programs and the median are the
   same.

### Wall time, ms

The 16 programs the gate counts, slowest first:

| Program | the Rust lsc | lsc | lsc ÷ the Rust lsc |
| --- | --- | --- | --- |
| small_eq_paths | 42.7 | 688 | 16× |
| cow_copy | 52.5 | 809 | 15× |
| map_int | 62.6 | 811 | 13× |
| small_eq | 298 | 3,335 | 11× |
| map_string | 132 | 1,267 | 9.59× |
| field_read | 44.7 | 300 | 6.70× |
| arith | 140 | 935 | 6.69× |
| pingpong | 65.4 | 383 | 5.85× |
| alloc_serial | 43.9 | 221 | 5.02× |
| jsonbench | 1,029 | 4,638 | 4.51× |
| value_copy | 1,767 | 6,718 | 3.80× |
| closure_map | 144 | 432 | 3.00× |
| spawn | 234 | 682 | 2.91× |
| then | 1,540 | 2,247 | 1.46× |
| concat | 58.5 | 75.9 | 1.30× |
| print | 370 | 167 | 0.45× |

Not in the gate, all under 40 ms here: `m25_generator` 18×, `m25_while`
5.6×, `list_pass` 5.2×, `alloc_parallel` 4.0×, `push` 2.3×, `empty`
0.66× and `service` 0.12×. The report lists them after the gate's table.
The record has the C, Rust and Go columns of the same run, and the
self-timed rows.

### Reproduce

On a build host with clang 19 or later, cargo and go, from the
repository root at the commit to gate (CI host I here; it had no go on PATH, so
go1.27.3 came from go.dev):

```
cargo build --release
LSC_DIAGNOSTICS_LOG=off target/release/lsc build compiler/lsc -o <dir>/lsc2
LSC_DIAGNOSTICS_LOG=off target/release/lsc run <compare harness> -- --phase build \
  --work <work> --lsc2 <dir>/lsc2 --clang clang-19 --go <go> \
  --lsc-commit <sha> --label "forge/main <sha>"
```

At a commit before 647d8dda, add `--memory 4_gib` after
`compiler/lsc`, and before c4c6a9d8 `--memory 4gb`. `--clang clang-19`
is for the C ports where `clang` is clang 18, as on Ubuntu 24.04; lsc
finds clang-19 itself. The build phase deletes each old binary before it
builds it, also builds the harness into `<work>/bin/compare`, and writes
`<work>/bin/tools.txt` last, with a `built=` line for each variant it
built and a `failed=` line for each it could not. It exits 1 if the
harness does not build. Copy `<work>/bin` to an idle host (the 6-CPU host here,
which has no toolchain), replacing any older copy (`rsync -a --delete`),
and there:

```
<work>/bin/compare --phase measure --work <work> --runs 11 \
  --lsc-commit <sha> --label "forge/main <sha>"
```

It prints the gate first, under "lsc2 against lsc -O2 (the cut-over
gate)", the harness's names for lsc and the Rust lsc, and writes `lsc2_gate.median_ratio` to the record in
`<work>/results/`. It times only the variants the last build phase
built, so a binary left in `<work>/bin` from an earlier build, or one
outside that build's `--only`, is reported as not built, never timed.
That holds for a build phase that ran to its end (exit 0) and a `bin`
copied over no older one: an older `tools.txt` left behind would vouch
for its own binaries.
The number is the gate's only when the report names no program as not
counted (`lsc2_gate.missing` is empty). Check the load
line and the record's `load` before taking it, and commit the record to
`compare/results/`.

### Step 6, part 1: two-address forms on x86_64

lsc against lsc, before and after the register allocator's step 6,
part 1 on x86_64
(the register-allocation design decision,
"As built: step 6, part 1 (x86_64)"): ops compute in their result's
register and read their operands where they are, and rdx and rcx hold
values.

1. **Setup.** The 6-CPU host (AMD EPYC 7713, 6 CPUs), Nov 7 2026, load 0.11 to
   1.51 (1-minute average, read before each run; 20 of 310 runs over
   1.5). "Main" is lsc at forge/main b0ea4ad8, "after" the branch
   lsc/codegen-two-address-x86 on that commit, each built by itself
   (stage 2, from a stage 1 that the Rust lsc built) on CI host C with
   `--stack 1_gib`, and each program built by
   that lsc with its defaults. Each program ran 5 rounds, main's and
   the branch's build in turn, which went first alternating. Every run
   exited 0, and each program printed the same both ways but for its
   timing lines. Wall time from `date +%s%N` around the run; medians.
2. **Programs.** The median ratio is 0.97. The six programs 4% to 11%
   slower here, with `generator-waiting` and `arith`, then ran 11 more
   rounds each way (load 1.27 to 1.69, all exit 0): `map_int` 0.83,
   `generator-waiting` 0.94, `then` 0.95, `push` 0.98, `arith` 0.98,
   `cow_copy` 0.99, `empty` 1.03 (4.2 ms against 4.4) and `generator`
   1.12 (15.6 ms against 17.4). So only `generator` stays slower, by
   about 2 ms; why is a follow-up.

   | Program | Main, ms | After, ms | After ÷ main |
   | --- | --- | --- | --- |
   | small_eq_paths | 244.8 | 120.0 | 0.49 |
   | small_eq | 1,108.5 | 673.2 | 0.61 |
   | map_string | 215.7 | 160.2 | 0.74 |
   | closure_map | 122.1 | 99.4 | 0.81 |
   | spawn | 397.5 | 322.1 | 0.81 |
   | error_success | 2,488.3 | 2,031.5 | 0.82 |
   | list_pass | 12.9 | 11.0 | 0.86 |
   | pingpong | 123.7 | 107.6 | 0.87 |
   | m25-generator | 91.5 | 80.6 | 0.88 |
   | alloc_fresh_serial | 139.0 | 127.3 | 0.92 |
   | m25-while | 31.2 | 28.8 | 0.92 |
   | value_copy | 2,097.7 | 1,930.9 | 0.92 |
   | field_read | 81.8 | 76.1 | 0.93 |
   | concat | 46.6 | 43.6 | 0.94 |
   | service | 62.3 | 58.3 | 0.94 |
   | alloc_fresh_parallel | 134.4 | 130.8 | 0.97 |
   | arith | 256.2 | 249.3 | 0.97 |
   | sum | 31.1 | 30.1 | 0.97 |
   | literal_parallel | 379.4 | 377.0 | 0.99 |
   | print | 378.5 | 374.5 | 0.99 |
   | alloc_parallel | 26.6 | 26.6 | 1.00 |
   | alloc_serial | 87.1 | 86.8 | 1.00 |
   | literal_serial | 90.3 | 90.7 | 1.00 |
   | alloc_handoff | 358.5 | 362.3 | 1.01 |
   | generator-waiting | 19.4 | 20.0 | 1.03 |
   | map_int | 100.3 | 104.0 | 1.04 |
   | push | 34.8 | 36.4 | 1.04 |
   | cow_copy | 90.8 | 95.5 | 1.05 |
   | then | 1,828.7 | 1,919.4 | 1.05 |
   | generator | 18.1 | 19.2 | 1.06 |
   | empty | 5.3 | 5.9 | 1.11 |

3. **`arith`** is 2.7% faster although its loop went from 44
   instructions to 23: the loop waits on its chain of dependent adds,
   compares and selects, not on the moves that went.
4. **lsc building itself** (compiler/lsc, x86_64 Linux, `--stack
   1_gib`), median of 5 alternating runs, load 1.37 to 2.69 (the build
   takes about 1.5 CPUs): the forms' lsc builds the branch in 69.1 s
   (65.9 to 75.4) against main's lsc's 91.9 s (83.4 to 95.0), 0.75 of
   the time. Main's lsc builds main in 89.7 s (86.3 to 99.1), so the
   branch's own code adds no build time past the noise. Peak RSS is 1.70
   to 1.74 GB in each.
5. **Size.** lsc's own binary is 41.4 MB, against 57.2 MB.

### Step 6, part 1: two-address forms on arm64, under QEMU

The same change on arm64
(the register-allocation design decision,
"As built: step 6, part 1 (arm64)"): ops compute from their operands'
registers straight into their result's, and x2, x3 and x4 hold values.
No arm64 host was measured, so this is a sanity check only: QEMU
translates each instruction, and its costs are not a CPU's.

1. **Setup.** build host E (x86_64, 48 hardware threads, arm64 programs run by
   qemu-aarch64 through binfmt_misc), Nov 7 2026, load 16 to 125
   (1-minute average, read before each run; the host was shared, with
   this PR's own tests running beside it). "Main" is lsc at forge/main
   06c945af, which has the x86_64 half, and "after" the branch
   lsc/codegen-two-address-arm64 merged with that commit (e45a6714),
   each built by itself (stage 2) with `--stack 1_gib` and each program
   built by that lsc for arm64 Linux with its defaults. Each program
   ran 5 rounds, main's build and the branch's in turn, which went first
   alternating. Every run exited 0, and each program printed the same
   both ways but for its timing lines. Wall time; medians.
2. **Programs.** The median ratio is 0.95, from 0.75 (`generator`) to
   1.78 (`field_read`).
   1. `field_read`'s three loops are the same 18 instructions after,
      against 41 before, yet only `read4`'s got slower, 4 times
      (`field_read4_ms` 223 to 469 against 64 to 117), while `read0`'s
      and `read16`'s stayed level. `read4`'s loop now runs from
      0x400fd8 to 0x40101c, across a 4 KiB page boundary, and QEMU does
      not chain its translated blocks across pages, so each pass looks
      the next one up. That is QEMU's cost, not the code's.
   2. `push` (1.18), `alloc_handoff`, `m25-generator` and
      `generator-waiting` (1.08 to 1.09) are the others past 1.05. A
      CPU's measure of them is a follow-up.

   | Program | Main, ms | After, ms | After ÷ main |
   | --- | --- | --- | --- |
   | generator | 177.7 | 132.9 | 0.75 |
   | alloc_fresh_parallel | 284.5 | 228.2 | 0.80 |
   | map_int | 435.7 | 351.7 | 0.81 |
   | error_success | 12,135.8 | 10,230.0 | 0.84 |
   | closure_map | 683.9 | 586.5 | 0.86 |
   | service | 644.6 | 564.8 | 0.88 |
   | value_copy | 20,635.1 | 18,102.5 | 0.88 |
   | sum | 114.0 | 102.8 | 0.90 |
   | spawn | 2,029.3 | 1,841.8 | 0.91 |
   | alloc_serial | 423.2 | 386.2 | 0.91 |
   | arith | 793.6 | 728.7 | 0.92 |
   | small_eq_paths | 1,273.2 | 1,174.2 | 0.92 |
   | m25-while | 104.1 | 96.3 | 0.93 |
   | small_eq | 7,007.7 | 6,480.5 | 0.93 |
   | pingpong | 1,185.4 | 1,101.2 | 0.93 |
   | empty | 82.6 | 78.2 | 0.95 |
   | then | 4,612.2 | 4,423.8 | 0.96 |
   | alloc_parallel | 117.7 | 115.5 | 0.98 |
   | alloc_fresh_serial | 633.0 | 625.2 | 0.99 |
   | literal_parallel | 103.8 | 103.0 | 0.99 |
   | concat | 194.4 | 196.2 | 1.01 |
   | literal_serial | 420.9 | 427.1 | 1.01 |
   | list_pass | 86.5 | 88.0 | 1.02 |
   | cow_copy | 403.5 | 412.6 | 1.02 |
   | map_string | 805.7 | 829.8 | 1.03 |
   | print | 452.5 | 470.3 | 1.04 |
   | generator-waiting | 172.6 | 186.8 | 1.08 |
   | m25-generator | 625.9 | 682.3 | 1.09 |
   | alloc_handoff | 1,526.4 | 1,670.4 | 1.09 |
   | push | 105.4 | 124.6 | 1.18 |
   | field_read | 260.0 | 462.9 | 1.78 |

3. **lsc building itself for arm64 Linux** (compiler/lsc, `--stack
   1_gib`, on x86_64, where both lscs are the same x86_64 code but for
   the arm64 backend), 3 alternating runs each, load 15 to 22: main's
   lsc takes 72.8 s (70.0 to 78.9), the branch's 69.1 s (68.5 to
   79.1), so the forms add no build time past the noise.
4. **Size.** lsc built for arm64 Linux is 43.2 MB, against 60.2 MB,
   0.72.

### Nov 8: the gate at 1.59x

Measured for the question of Nov 8. The record is
the 20261108T173253Z results file.

1. **Setup.** The idle 6-CPU host (AMD EPYC 7713, 6 CPUs), Nov 8 2026 from 17:33
   to 17:40 UTC, load 0.00 to 1.49 with no run over the limit. Both
   compilers were at forge/main cd68946c and built on build host C. The Rust lsc was a
   release build (LLVM `-O2` with ThinLTO). lsc was stage 1, built by
   that Rust lsc with `--stack 1_gib`. Each program ran a median of 5
   interleaved runs (`--runs 5`). build host C has no go, so the Go column
   failed to build; it isn't in the gate. The reservation tool's exclusive mode
   gave up after 60 minutes because CI was queuing, so the measure ran on
   the 6-CPU host, which is outside the reservation fleet, as on Nov 5.
2. **The gate is a median 1.59 times,** over all 16 of the gate's
   programs, every run matching lsc's output. The geometric mean is 1.47
   over the 16 and 1.49 over all 23. On Nov 5, on the same host, the
   median was 5.44. Register allocation, two-address forms and the
   generators' live saves made the difference.
3. **20 of 23 programs are under 2 times,** and so are 14 of the gate's
   16. The two gate programs over are structural `==`: `small_eq` 2.71
   and `small_eq_paths` 2.49. Each `==` lowers to a call of `eq.T`
   (lower_equality.lsc). lsc's inliner (compiler/codegen/inline.lsc)
   takes only small leaves. Whether it inlines `eq.T` here, and where
   the time goes, is the first question of the structural `==` work. Outside the gate, `m25_generator` is
   2.09. Next come allocation and copies at 1.79 to 1.95,
   scalar loops at 1.63 to 1.80, jsonbench 1.76 and the
   maps at 1.19 to 1.54, and tasks and channels at 1.18 to 1.73.
   lsc is faster on `closure_map` (0.70) and `concat` (0.94),
   and level on `print`, `push` and `empty`.

| Program | the Rust lsc, ms | lsc, ms | lsc ÷ the Rust lsc |
| --- | --- | --- | --- |
| small_eq | 258 | 698 | 2.71 |
| small_eq_paths | 42.9 | 107 | 2.49 |
| m25_generator | 30.4 | 63.6 | 2.09 |
| list_pass | 4.35 | 8.51 | 1.95 |
| cow_copy | 54.7 | 102 | 1.87 |
| alloc_serial | 45.8 | 82.4 | 1.80 |
| arith | 135 | 243 | 1.80 |
| alloc_parallel | 13.1 | 23.5 | 1.79 |
| jsonbench | 708 | 1,247 | 1.76 |
| field_read | 42.9 | 74.0 | 1.73 |
| service | 29.6 | 51.2 | 1.73 |
| pingpong | 63.8 | 105 | 1.65 |
| m25_while | 16.6 | 27.1 | 1.63 |
| map_string | 95.1 | 146 | 1.54 |
| value_copy | 1,546 | 1,948 | 1.26 |
| spawn | 249 | 298 | 1.20 |
| map_int | 51.3 | 61.2 | 1.19 |
| then | 1,465 | 1,733 | 1.18 |
| push | 28.0 | 29.8 | 1.07 |
| print | 341 | 352 | 1.03 |
| empty | 2.71 | 2.72 | 1.00 |
| concat | 48.4 | 45.4 | 0.94 |
| closure_map | 122 | 85.5 | 0.70 |

Seven of these are outside the gate's 16: `m25_generator`, `list_pass`,
`alloc_parallel`, `service`, `m25_while`, `push` and `empty`. With 5 runs,
the spread (max minus min, over the median) is under 10% for only 9 of
the 23 programs, in each column. For lsc it is 10% to 43% for 13
programs and 90% for `push`, so read a ratio near 1 as level and a
small difference as noise. For each of the 14 programs over 1.5 times,
gate or not, lsc's fastest run is slower than the Rust lsc's slowest.

### Nov 9: the gate at 1.13 to 1.21

Measured for the work on scalar loops, allocation and copies, tasks and channels, jsonbench and the maps, and `m25_generator`, whose goal is a gate of 1.25 or less. The
records are the 20261109T022808Z results file (main) and
the 20261109T023501Z results file (main with five PRs).

1. **Setup.** The idle 6-CPU host (as on Nov 8), Nov 9 2026 from 02:28 to 02:42
   UTC, with no run over the load limit of 1.5; the second work dir's
   runs started at load 0.98 or more. Two work dirs were measured one
   after the other, 5 interleaved runs each: main at 3d743b15, and that
   main with five PRs merged in: the branch change (an `if` or `while` head of
   `and`, `or` and `not` branches per operand), the stub inlining (stubs inlined
   like leaves), the bounds-check change (`xs.get(i) ?: fallback` is one bounds check),
   the alignment change (code and loop tops on 32-byte boundaries) and the web-join change (a web
   inside another of its value's joins it). Each lsc is stage 1, built
   from its own tree by the release Rust lsc on CI host C, which also built
   every program. The Rust lsc that built the Rust lsc column changed between the
   two builds (`lsc --version` b17480a7, then 401b9cd6), but only in
   release hashes, a design document and a PR description: the compiler,
   runtime and lib are the same.
2. **The gate is 1.13 on main and 1.21 with the five PRs,** every run
   matching the Rust lsc's output. The median rose although lsc got faster:
   lsc's own times fell by a geometric mean of 3.7% over the 16. The Rust lsc's
   times differed between the two work dirs by up to 30% (`concat` 45.2
   and 34.8 ms, `cow_copy` 62.9 and 50.7) with the same compiler,
   which fits the 6-CPU host's noise between dirs, and the two programs at the
   median, `map_int` and `cow_copy`, are among those. Divided by each
   program's median over both work dirs' 10 Rust lsc runs, the gate is 1.27
   on main and 1.17 with the PRs. Read main as 1.13 to 1.27 and the PRs
   as 1.17 to 1.21. On Nov 8 it was 1.59.
3. **What moved, in lsc's own times.** `jsonbench` -6.5% (the bounds-check change cuts
   its instructions 9.6% under callgrind), `pingpong` -7.0% (the stub inlining and
   the branch change cut its instructions 6.2% and 7.6%), `map_string` -12% and
   `map_int` -9.6% (the web-join change cuts 3.0% and 3.3%, the stub inlining 2.7% and 1.1%,
   the branch change 1.5% and 2.3%), and `closure_map` -12% and `cow_copy` -11%,
   which the PRs' instruction counts don't explain (each 0.04% or less
   where a PR reports it). `then` +7.6% and `spawn` +7.0% fit noise,
   though a regression is neither shown nor ruled out: their lsc runs
   span 1,302 to 1,866 ms and 246 to 398 ms over both
   dirs, and the branch change cuts their instructions by 9.4% and 11.2% and the stub inlining
   by 4.5% and 5.2%. `value_copy` +2.2% and `small_eq` +5.1% may be
   real: the middle three runs of the two dirs don't overlap for
   either. But the same test flags the Rust lsc's own `value_copy`, the same
   program in both dirs, so a shift between the dirs can pass it too.
   No PR's instruction count for them moves more than 0.04% (the branch change
   reports `small_eq` only), which leaves code layout (the alignment change pads loop
   tops) or the second dir's load.
4. **The web-join change is held:** it fails the allocator's ratchet
   (a design decision on the build gate)
   by 2.7 points against the 1 allowed, and the step is 2% to 5%
   slower, for its 3% on the maps. The other four are on main or
   waiting their turn to land.
5. **Left over 1.25 with the PRs:** structural `==` (`small_eq` 2.73,
   `small_eq_paths` 2.51), `jsonbench` 1.52, `pingpong` 1.47,
   `map_string` 1.45, `alloc_serial` 1.44 and `spawn` 1.41.

| Program | the Rust lsc, ms (main / PRs) | lsc main, ms | lsc with PRs, ms | lsc change | main ÷ the Rust lsc | PRs ÷ the Rust lsc |
| --- | --- | --- | --- | --- | --- | --- |
| small_eq | 257 / 263 | 682 | 717 | +5.1% | 2.65 | 2.73 |
| small_eq_paths | 44.5 / 44.9 | 113 | 113 | +0.2% | 2.53 | 2.51 |
| jsonbench | 709 / 740 | 1,206 | 1,127 | -6.5% | 1.70 | 1.52 |
| pingpong | 64.9 / 63.4 | 100 | 93.1 | -7.0% | 1.54 | 1.47 |
| map_string | 115 / 99.7 | 164 | 144 | -12.1% | 1.43 | 1.45 |
| alloc_serial | 45.9 / 45.3 | 65.5 | 65.1 | -0.7% | 1.43 | 1.44 |
| spawn | 233 / 242 | 320 | 342 | +7.0% | 1.37 | 1.41 |
| map_int | 60.1 / 51.8 | 69.8 | 63.1 | -9.6% | 1.16 | 1.22 |
| cow_copy | 62.9 / 50.7 | 69.1 | 61.4 | -11.1% | 1.10 | 1.21 |
| then | 1,394 / 1,363 | 1,526 | 1,641 | +7.6% | 1.09 | 1.20 |
| value_copy | 1,592 / 1,540 | 1,676 | 1,713 | +2.2% | 1.05 | 1.11 |
| concat | 45.2 / 34.8 | 42.6 | 38.7 | -9.2% | 0.94 | 1.11 |
| print | 348 / 346 | 353 | 348 | -1.2% | 1.01 | 1.01 |
| field_read | 42.5 / 42.3 | 38.1 | 36.6 | -3.9% | 0.89 | 0.86 |
| arith | 135 / 136 | 110 | 105 | -4.0% | 0.81 | 0.77 |
| closure_map | 124 / 128 | 77.8 | 68.6 | -11.9% | 0.63 | 0.53 |

### Nov 9: the gate at 1.15, every program under 2

Measured after both parts of the structural `==` work landed, to check
the R-day rule that every gate program is under 2 times lsc. The record
is the 20261109T090918Z results file.

1. **Setup.** The idle 6-CPU host (as on Nov 8), Nov 9 2026 from 09:09 to 09:16
   UTC, load 0.07 to 1.50 with no run over the limit of 1.5. Both
   compilers were at forge/main bbfe4ae4 and built on CI host A: the Rust lsc as
   a release build, lsc as stage 1, built by that Rust lsc with
   `--stack 1_gib`. Each program ran a median of 5 interleaved runs.
   CI host A has no go, so the Go column failed to build; it isn't in
   the gate. Since 3d743b15, the main of the record before, main has
   gained both structural `==` parts (the first: a small structural `==` walked
   inline, strings compared by words; the second: `xs.get(i) ?: "text"` read
   in place), and the branch change, the stub inlining and the alignment change from the record before's five.
2. **The gate is a median 1.15 times,** over all 16 of the gate's
   programs, every run matching lsc's output. **All 16 are under 2
   times;** the worst are `small_eq_paths` 1.74 and `jsonbench` 1.72.
   It was 1.13 at 3d743b15 this morning (1.27 against both work dirs'
   pooled lsc medians, above), 1.59 on Nov 8 and 5.44 on Nov 5.
3. **Structural `==` moved the most**: `small_eq` from 2.65 at
   3d743b15 to 1.15 (lsc 682 to 288 ms) and `small_eq_paths` from 2.53
   to 1.74 (113 to 76.4 ms). `small_eq`'s lsc runs spread from 274 to
   450 ms, so read it as 1.1 to 1.8.
4. **Over 1.25 still:** `small_eq_paths` 1.74, `jsonbench` 1.72,
   `map_string` 1.56, `alloc_serial` 1.44 and
   `pingpong` 1.41. lsc is faster on `closure_map` (0.57),
   `arith` (0.77) and `field_read` (0.86). Outside the gate,
   `m25_generator` is 2.02 and `list_pass` 1.71.

| Program | the Rust lsc, ms | lsc, ms | lsc ÷ the Rust lsc |
| --- | --- | --- | --- |
| m25_generator | 32.3 | 65.3 | 2.02 |
| small_eq_paths | 44.0 | 76.4 | 1.74 |
| jsonbench | 700 | 1,205 | 1.72 |
| list_pass | 3.89 | 6.67 | 1.71 |
| map_string | 91.7 | 143 | 1.56 |
| alloc_parallel | 13.6 | 21.2 | 1.55 |
| service | 28.8 | 44.3 | 1.54 |
| alloc_serial | 45.2 | 65.1 | 1.44 |
| pingpong | 63.9 | 89.9 | 1.41 |
| cow_copy | 55.3 | 64.6 | 1.17 |
| small_eq | 250 | 288 | 1.15 |
| map_int | 51.5 | 59.2 | 1.15 |
| then | 1,133 | 1,301 | 1.15 |
| spawn | 251 | 289 | 1.15 |
| value_copy | 1,499 | 1,696 | 1.13 |
| concat | 40.2 | 44.4 | 1.10 |
| push | 24.7 | 26.9 | 1.09 |
| print | 343 | 354 | 1.03 |
| m25_while | 16.7 | 16.4 | 0.99 |
| empty | 2.83 | 2.74 | 0.97 |
| field_read | 42.7 | 36.9 | 0.86 |
| arith | 136 | 104 | 0.77 |
| closure_map | 121 | 69.0 | 0.57 |

Seven of these are outside the gate's 16: `m25_generator`, `list_pass`,
`alloc_parallel`, `service`, `push`, `m25_while` and `empty`. For 13
programs, 9 of them in the gate, lsc's fastest run is slower than the Rust lsc's
slowest: `value_copy` (1.13) and every one at 1.15 or more apart from
`then` and `spawn`, whose runs overlap.

## Not measured

1. Java and Swift, the audit table's other columns.
2. A profile of any gap (perf is blocked; see above).
3. macOS: the harness runs there, but these numbers are Linux only.
4. Rust with LTO or `codegen-units = 1`, and C at `-O3`.
5. Build time of the ports.

## Run it again

1. On a host with clang 19 or later, cargo and go, from the repository
   root, after `cargo build --release` of lsc at or after ff0311e6 (an
   older lsc reads every wall time up to 10 ms late):
   `lsc run <compare harness> -- --runs 11 --wait-quiet 600`.
   It builds every variant, checks the output, times the rounds, prints
   the tables and writes the JSON record to `<work>/results/`.
2. To build on one host and measure on a quieter one, run
   `--phase build --work <dir>` on the first, copy `<dir>/bin` to the
   second with `rsync -a --delete` (so no older copy survives), and run `--phase measure --work <dir>` there.
3. `--only arith,spawn` runs some programs; the flags are in
   [bench/efficiency/README.md](../bench/efficiency/README.md).
4. Update the status line of AGENTS.md's design goal "Programs as fast
   as Rust" with the new numbers.
