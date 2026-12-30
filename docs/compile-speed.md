# Compile speed: lsc against Go, measured, and the plan

The objective: the LightScript compiler is faster than Go's, and its
programs run faster than Rust's. Debug and non-optimized builds are
expected to be part of that, but probably not the whole picture. This doc measures where `lsc` spends its compile time,
compares it with Go on the same programs, and orders the levers.

For the loader's batch-local carried-file selection cache and admitted-module
identity index, see [Loader listing notes](loader-listing-notes.md).

## R-day gate

R-day (Nov 14-17) ships the self-hosted lsc as `lsc` only if stage 2, the binary that
ships (lsc built by lsc built by the Rust lsc), builds a large application (`app` below)
**no slower by the clock than the Rust lsc** on T1 (no-op
rebuild), T2 (one-function edit to app/model/types.lsc) and T5 (cold
build) (lsc2-shipover, section 7). From Nov 6, T2 counts two kinds of
edit, and a pass needs both: T2 changes only a string, so no id moves,
and T2M adds a statement, which moves the node and local ids of every
module compiled after app/model/types.lsc, as an everyday one-line edit
does, each round to a layout no earlier build had. A cache keyed on exact
ids would pass T2 and still leave that everyday edit slow; the Rust lsc
pays the same for both. Runs 1 to 8 below measured T2 only: their T2
rounds after the first changed only a string. Their warm-up and round 1's
T1 built app without the edit's function, which the warm-up now
appends; their later builds had it, as all of a run's builds now do.
Run 9 (Nov 7) is the first full run with T2M. To run it,
build the three binaries from one commit (the build-speed harness's
"R-day gate" notes). The harness then runs with 16 jobs, 5 runs and the gate
on.

It exits 1 while lsc is slower on any of the four.

Two things in the harness changed on Nov 7, before run 9:

1. **Its input.** A change made a random draw give `int | IoError` and
   wait, and `lsc migrate` leaves a draw in a function that doesn't
   return `IoError` to be rewritten by hand. So since a later change the harness
   makes three more hand edits to the pinned app, in
   app/cli/entry/commands.lsc, app/tools/browser/frames.lsc and
   app/ea_delivery/rpc/client.lsc: each waits for its draw and takes 0
   for a failed one (the build-speed harness's "Pinned inputs" notes).
   `lsc migrate`, now with `log-random-waits` among its
   migrations, changes 113 of the app's files (112 in runs 6 to 8). So runs
   9 and later build a different app from runs 1 to 8: compare ratios
   across them, not times.
2. **Each side named its compiler**. In those Nov 2026 R-day gate runs,
   the Rust lsc's builds, warm-up, probes and the app's migration ran
   with `LSC_COMPILER=rust`, and each self-hosted lsc's ran with
   `LSC_COMPILER=lsc2`, so its front door, once installed as `lsc`,
   could not swap the two (`LSC_COMPILER=lsc2` has since been dropped in
   favor of `LSC_FRONT_DOOR=off` to bypass the front door, or leaving
   `LSC_COMPILER` unset when the front door is wanted:
   docs/upgrading/next/lsc-compiler-drops-lsc2.md). The JSON recorded
   each side's sha256 and `--version`. Run 9 ran stage 2 that way, in
   its build form.

**Dec 29 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 9fa150fe (main c3521650 then). lsc builds app in a
median 0.039 s no-op, 1.165 s after the one-function edit and 2.601 s
cold; Go takes 0.113 s, 1.397 s and 7.712 s on miniflux, a different
program. So 0.345 times Go's time no-op, 0.337 cold and 0.834 after an
edit. After an edit that moves ids (T2M), lsc takes 1.163 s, 0.832 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.046 s, 0.749 times Go's time for the same. On today's larger app (at
77a3666a), lsc takes 57.350 s after a one-function edit (T2C), 41.052
times Go's edit time, and 58.080 s after one that moves ids (T2MC),
41.575 times. The larger app moved from 4c5fb49c to 77a3666a since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.14 to 8.77.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 28 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc c80de6ee (main ef317756 then). lsc builds app in a
median 0.040 s no-op, 1.122 s after the one-function edit and 2.645 s
cold; Go takes 0.113 s, 1.420 s and 7.854 s on miniflux, a different
program. So 0.354 times Go's time no-op, 0.337 cold and 0.790 after an
edit. After an edit that moves ids (T2M), lsc takes 1.106 s, 0.779 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.002 s, 0.709 times Go's time for the same. On today's larger app (at
4c5fb49c), lsc takes 58.272 s after a one-function edit (T2C), 41.037
times Go's edit time, and 59.134 s after one that moves ids (T2MC),
41.644 times. The larger app moved from 2f7c40d6 to 4c5fb49c since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.39 to 7.43.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 27 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 50a7983f (main a16a738e then). lsc builds app in a
median 0.037 s no-op, 1.106 s after the one-function edit and 2.579 s
cold; Go takes 0.111 s, 1.397 s and 7.669 s on miniflux, a different
program. So 0.333 times Go's time no-op, 0.336 cold and 0.792 after an
edit. After an edit that moves ids (T2M), lsc takes 1.100 s, 0.787 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
0.983 s, 0.695 times Go's time for the same. On today's larger app (at
2f7c40d6), lsc takes 53.432 s after a one-function edit (T2C), 38.248
times Go's edit time, and 55.221 s after one that moves ids (T2MC),
39.528 times. The larger app moved from 06908148 to 2f7c40d6 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 0.74 to 7.41.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 26 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 470cdd78 (main 2c85b042 then). lsc builds app in a
median 0.037 s no-op, 1.120 s after the one-function edit and 2.583 s
cold; Go takes 0.111 s, 1.406 s and 7.623 s on miniflux, a different
program. So 0.333 times Go's time no-op, 0.339 cold and 0.797 after an
edit. After an edit that moves ids (T2M), lsc takes 1.109 s, 0.789 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
0.985 s, 0.699 times Go's time for the same. On today's larger app (at
06908148), lsc takes 52.447 s after a one-function edit (T2C), 37.302
times Go's edit time, and 53.166 s after one that moves ids (T2MC),
37.814 times. The larger app moved from e19d9b21 to 06908148 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 0.81 to 8.51.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 25 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc c0a00f16 (main 7ae92555 then). lsc builds app in a
median 0.037 s no-op, 1.119 s after the one-function edit and 2.623 s
cold; Go takes 0.111 s, 1.439 s and 7.667 s on miniflux, a different
program. So 0.333 times Go's time no-op, 0.342 cold and 0.778 after an
edit. After an edit that moves ids (T2M), lsc takes 1.119 s, 0.778 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.012 s, 0.720 times Go's time for the same. On today's larger app (at
e19d9b21), lsc takes 65.942 s after a one-function edit (T2C), 45.825
times Go's edit time, and 65.286 s after one that moves ids (T2MC),
45.369 times. The larger app moved from 70b466d0 to e19d9b21 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.50 to 9.09.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 24 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc f2dc4a10 (main f5fbfc20 then). lsc builds app in a
median 0.037 s no-op, 1.106 s after the one-function edit and 2.599 s
cold; Go takes 0.110 s, 1.422 s and 7.737 s on miniflux, a different
program. So 0.336 times Go's time no-op, 0.336 cold and 0.778 after an
edit. After an edit that moves ids (T2M), lsc takes 1.109 s, 0.780 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.027 s, 0.721 times Go's time for the same. On today's larger app (at
70b466d0), lsc takes 58.170 s after a one-function edit (T2C), 40.907
times Go's edit time, and 58.602 s after one that moves ids (T2MC),
41.211 times. The larger app moved from 6e65ec49 to 70b466d0 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 0.93 to 7.03.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 23 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc cadc9340 (main 5d805fae then). lsc builds app in a
median 0.037 s no-op, 0.996 s after the one-function edit and 2.485 s
cold; Go takes 0.111 s, 1.424 s and 7.834 s on miniflux, a different
program. So 0.333 times Go's time no-op, 0.317 cold and 0.699 after an
edit. After an edit that moves ids (T2M), lsc takes 0.964 s, 0.677 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.078 s, 0.761 times Go's time for the same. On today's larger app (at
6e65ec49), lsc takes 46.573 s after a one-function edit (T2C), 32.706
times Go's edit time, and 52.981 s after one that moves ids (T2MC),
37.206 times. The larger app moved from 97598570 to 6e65ec49 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.22 to 7.87.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 22 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 2fbc426a (main e6d2c695 then). lsc builds app in a
median 0.037 s no-op, 0.999 s after the one-function edit and 2.466 s
cold; Go takes 0.114 s, 1.409 s and 7.815 s on miniflux, a different
program. So 0.325 times Go's time no-op, 0.316 cold and 0.709 after an
edit. After an edit that moves ids (T2M), lsc takes 0.976 s, 0.693 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.094 s, 0.783 times Go's time for the same. On today's larger app (at
97598570), lsc takes 44.439 s after a one-function edit (T2C), 31.539
times Go's edit time, and 51.044 s after one that moves ids (T2MC),
36.227 times. The larger app moved from 289c2dbb to 97598570 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 2.16 to 8.60.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 21 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 7dd6c386 (main 417b6c4b then). lsc builds app in a
median 0.033 s no-op, 1.004 s after the one-function edit and 2.458 s
cold; Go takes 0.111 s, 1.385 s and 7.589 s on miniflux, a different
program. So 0.297 times Go's time no-op, 0.324 cold and 0.725 after an
edit. After an edit that moves ids (T2M), lsc takes 1.022 s, 0.738 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.087 s, 0.781 times Go's time for the same. On today's larger app (at
289c2dbb), lsc takes 44.177 s after a one-function edit (T2C), 31.897
times Go's edit time, and 50.944 s after one that moves ids (T2MC),
36.783 times. The larger app moved from f6931baf to 289c2dbb since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.25 to 11.53.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 20 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 4cff8323 (main d24586c3 then). lsc builds app in a
median 0.031 s no-op, 0.982 s after the one-function edit and 2.470 s
cold; Go takes 0.110 s, 1.398 s and 7.610 s on miniflux, a different
program. So 0.282 times Go's time no-op, 0.325 cold and 0.702 after an
edit. After an edit that moves ids (T2M), lsc takes 0.949 s, 0.679 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.080 s, 0.771 times Go's time for the same. On today's larger app (at
f6931baf), lsc takes 43.853 s after a one-function edit (T2C), 31.368
times Go's edit time, and 49.773 s after one that moves ids (T2MC),
35.603 times. The larger app moved from 919cd60b to f6931baf since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.49 to 6.66.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 19 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 6136b7e1 (main 647f542e then). lsc builds app in a
median 0.033 s no-op, 0.989 s after the one-function edit and 2.481 s
cold; Go takes 0.113 s, 1.420 s and 7.682 s on miniflux, a different
program. So 0.292 times Go's time no-op, 0.323 cold and 0.696 after an
edit. After an edit that moves ids (T2M), lsc takes 0.977 s, 0.688 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.070 s, 0.758 times Go's time for the same. On today's larger app (at
919cd60b), lsc takes 43.285 s after a one-function edit (T2C), 30.482
times Go's edit time, and 49.917 s after one that moves ids (T2MC),
35.153 times. The larger app moved from de9d3dc9 to 919cd60b since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.69 to 7.77.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 18 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc 95cb5398 (main cf17dc81 then). lsc builds app in a
median 0.032 s no-op, 1.042 s after the one-function edit and 2.565 s
cold; Go takes 0.113 s, 1.419 s and 7.857 s on miniflux, a different
program. So 0.283 times Go's time no-op, 0.326 cold and 0.734 after an
edit. After an edit that moves ids (T2M), lsc takes 1.039 s, 0.732 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.164 s, 0.817 times Go's time for the same. On today's larger app (at
de9d3dc9), lsc takes 43.316 s after a one-function edit (T2C), 30.526
times Go's edit time, and 49.270 s after one that moves ids (T2MC),
34.722 times. The larger app moved from c7f4e524 to de9d3dc9 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.88 to 9.87.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 17 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc a42496ec (main dc416095 then). lsc builds app in a
median 0.033 s no-op, 1.078 s after the one-function edit and 2.446 s
cold; Go takes 0.113 s, 1.440 s and 7.726 s on miniflux, a different
program. So 0.292 times Go's time no-op, 0.317 cold and 0.749 after an
edit. After an edit that moves ids (T2M), lsc takes 1.079 s, 0.749 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.154 s, 0.796 times Go's time for the same. On today's larger app (at
c7f4e524), lsc takes 41.023 s after a one-function edit (T2C), 28.488
times Go's edit time, and 46.835 s after one that moves ids (T2MC),
32.524 times. The larger app moved from 3c01e023 to c7f4e524 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Load, read before and after each run, 1.40 to 8.00.
No run started over the harness's load limit of 8.00, checked before
each run. Written by the nightly's land step (a script in the nightly
benchmark).

**Dec 15 2026, the nightly against Go.** The nightly benchmark (a
nightly benchmark) of 2:30 AM ET: benchmark host A (m7a.4xlarge), 16
jobs, release lsc ad5f31f3 (main b6229704 then). lsc builds app in a
median 0.033 s no-op, 1.167 s after the one-function edit and 2.546 s
cold; Go takes 0.112 s, 1.399 s and 7.667 s on miniflux, a different
program. So 0.295 times Go's time no-op, 0.332 cold and 0.834 after an
edit. After an edit that moves ids (T2M), lsc takes 1.174 s, 0.839 times
Go's edit time. After an edit that adds a function (T2A), lsc takes
1.315 s, 0.940 times Go's time for the same. On today's larger app (at
3c01e023), lsc takes 62.051 s after a one-function edit (T2C), 44.354
times Go's edit time, and 67.174 s after one that moves ids (T2MC),
48.016 times. The larger app moved from 3743ff2e to 3c01e023 since the
last entry that named it, so these T2C and T2MC times do not compare
with earlier ones. Host-type break (c7a.4xlarge -> m7a.4xlarge): the
host type changed since the previous measurement, so these numbers are
not apples-to-apples with earlier ones. Load, read before and after each
run, 1.25 to 12.10. No run started over the harness's load limit of
8.00, checked before each run. Written by the nightly's land step (a
script in the nightly benchmark).

**Dec 9 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
3c932e4f (main 23d69f5c then). lsc builds app in a median 0.031 s no-op,
1.094 s after the one-function edit and 2.436 s cold; Go takes 0.111 s,
1.372 s and 7.648 s on miniflux, a different program. So 0.279 times
Go's time no-op, 0.319 cold and 0.797 after an edit. After an edit that
moves ids (T2M), lsc takes 1.102 s, 0.803 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.216 s, 0.884 times Go's
time for the same. On today's larger app (at 3743ff2e), lsc takes 36.965
s after a one-function edit (T2C), 26.942 times Go's edit time, and
37.153 s after one that moves ids (T2MC), 27.079 times. Load, read
before and after each run, 2.10 to 10.52. No run started over the
harness's load limit of 8.00, checked before each run. Written by the
nightly's land step (a script in the nightly benchmark).

**Dec 7 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
95d83913 (main aeec7ab5 then). lsc builds app in a median 0.032 s no-op,
0.967 s after the one-function edit and 2.339 s cold; Go takes 0.113 s,
1.414 s and 7.808 s on miniflux, a different program. So 0.283 times
Go's time no-op, 0.300 cold and 0.684 after an edit. After an edit that
moves ids (T2M), lsc takes 0.973 s, 0.688 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.079 s, 0.759 times Go's
time for the same. On today's larger app (at 45d73c24), lsc takes 12.949
s after a one-function edit (T2C), 9.158 times Go's edit time, and
13.325 s after one that moves ids (T2MC), 9.424 times. Load, read before
and after each run, 1.25 to 8.45. No run started over the harness's load
limit of 8.00, checked before each run. Written by the nightly's land
step (a script in the nightly benchmark).

**Dec 6 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
9d122573 (main bd5d3bee then). lsc builds app in a median 0.031 s no-op,
0.998 s after the one-function edit and 2.392 s cold; Go takes 0.111 s,
1.384 s and 7.623 s on miniflux, a different program. So 0.279 times
Go's time no-op, 0.314 cold and 0.721 after an edit. After an edit that
moves ids (T2M), lsc takes 0.996 s, 0.720 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.103 s, 0.796 times Go's
time for the same. On today's larger app (at 45d73c24), lsc takes 12.379
s after a one-function edit (T2C), 8.944 times Go's edit time, and
12.388 s after one that moves ids (T2MC), 8.951 times. Load, read before
and after each run, 2.42 to 9.06. No run started over the harness's load
limit of 8.00, checked before each run. Written by the nightly's land
step (a script in the nightly benchmark).

**Dec 4 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
12c7ecd7 (main f83b2cad then). lsc builds app in a median 0.036 s no-op,
0.998 s after the one-function edit and 2.541 s cold; Go takes 0.112 s,
1.405 s and 7.687 s on miniflux, a different program. So 0.321 times
Go's time no-op, 0.331 cold and 0.710 after an edit. After an edit that
moves ids (T2M), lsc takes 0.987 s, 0.702 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.099 s, 0.783 times Go's
time for the same. On today's larger app (at 45d73c24), lsc takes 12.919
s after a one-function edit (T2C), 9.195 times Go's edit time, and
15.130 s after one that moves ids (T2MC), 10.769 times. Load, read
before and after each run, 0.89 to 9.23. No run started over the
harness's load limit of 8.00, checked before each run. Written by the
nightly's land step (a script in the nightly benchmark).

**Dec 2 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
16452295 (main 496d35dd then). lsc builds app in a median 0.035 s no-op,
1.059 s after the one-function edit and 2.558 s cold; Go takes 0.111 s,
1.402 s and 7.724 s on miniflux, a different program. So 0.315 times
Go's time no-op, 0.331 cold and 0.755 after an edit. After an edit that
moves ids (T2M), lsc takes 1.041 s, 0.743 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.165 s, 0.823 times Go's
time for the same. On today's larger app (at 45d73c24), lsc takes 13.455
s after a one-function edit (T2C), 9.597 times Go's edit time, and
15.846 s after one that moves ids (T2MC), 11.302 times. Load, read
before and after each run, 0.79 to 8.00. No run started over the
harness's load limit of 8.00, checked before each run. Written by the
nightly's land step (a script in the nightly benchmark).

**Dec 1 2026, the nightly against Go.** The nightly benchmark (a nightly
benchmark) of 2:30 AM ET: benchmark host A, 16 jobs, release lsc
ee18828a (main 87e3a00e then). lsc builds app in a median 0.033 s no-op,
1.131 s after the one-function edit and 2.517 s cold; Go takes 0.112 s,
1.362 s and 7.597 s on miniflux, a different program. So 0.295 times
Go's time no-op, 0.331 cold and 0.830 after an edit. After an edit that
moves ids (T2M), lsc takes 1.143 s, 0.839 times Go's edit time. After an
edit that adds a function (T2A), lsc takes 1.200 s, 0.866 times Go's
time for the same. On today's larger app (at 45d73c24), lsc takes 14.127
s after a one-function edit (T2C), 10.372 times Go's edit time, and
16.484 s after one that moves ids (T2MC), 12.103 times. Load, read
before and after each run, 0.73 to 6.86. No run started over the
harness's load limit of 8.00, checked before each run. Written by the
nightly's land step (a script in the nightly benchmark).

**Nov 30 2026, the nightly against Go.** The nightly benchmark
(a nightly benchmark) of 2:30 AM ET:
benchmark host A, 16 jobs, release lsc eb932fb8 (main 18b51aa9 then). lsc
builds app in a median 0.035 s no-op, 1.119 s after the one-function
edit and 2.598 s cold; Go takes 0.111 s, 1.411 s and 7.691 s on
miniflux, a different program. So 0.315 times Go's time no-op, 0.338
cold and 0.793 after an edit. After an edit that moves ids (T2M), lsc
takes 1.143 s, 0.810 times Go's edit time. After an edit that adds a
function (T2A), lsc takes 1.232 s, 0.873 times Go's time for the same.
On today's larger app (at 45d73c24), lsc takes 14.230 s after a
one-function edit (T2C), 10.085 times Go's edit time, and 16.607 s after
one that moves ids (T2MC), 11.770 times. Load, read before and after
each run, 1.33 to 6.69. No run started over the harness's load limit of
8.00, checked before each run. Written by the nightly's land step
(a script in the nightly benchmark).

**Nov 25 2026, the nightly against Go.** The nightly benchmark
(a nightly benchmark) of 2:30 AM ET:
benchmark host A, 16 jobs, release lsc b5137f6a (main 5466b32f then). lsc
builds app in a median 0.033 s no-op, 1.007 s after the one-function
edit and 2.925 s cold; Go takes 0.109 s, 1.386 s and 7.595 s on
miniflux, a different program. So 0.303 times Go's time no-op, 0.385
cold and 0.727 after an edit. After an edit that moves ids (T2M), lsc
takes 1.040 s, 0.750 times Go's edit time. After an edit that adds a
function (T2A), lsc takes 2.368 s, 1.678 times Go's time for the same.
On today's app (commit 9285d475), lsc takes 15.273 s after a
one-function edit (T2C), 11.019 times Go's edit time, and 16.844 s after
one that moves ids (T2MC), 12.153 times. Load, read before and after
each run, 1.05 to 9.20. No run started over the harness's load limit of
8.00, checked before each run. Record:
the 20261125T073035Z results file.
Written by the nightly's land step (a script in the nightly benchmark).

**Nov 24 2026, the nightly against Go.** The nightly benchmark
(a nightly benchmark) of 2:30 AM ET:
benchmark host A, 16 jobs, release lsc dfbbe96b (main eeba263a then). lsc
builds app in a median 0.031 s no-op, 1.277 s after the one-function
edit and 2.949 s cold; Go takes 0.109 s, 1.393 s and 7.645 s on
miniflux, a different program. So 0.284 times Go's time no-op, 0.386
cold and 0.917 after an edit. Load 1.02 to 11.33. No run was over the
harness's load limit. Record:
the 20261124T073033Z results file.
Written by the nightly's land step (a script in the nightly benchmark).

**Nov 23 and Nov 22 2026, the nightly against Go.** The nightly
benchmark (a nightly benchmark) of 2:30 AM ET,
on the same host and settings as Nov 21 below (benchmark host A, AMD EPYC
9R14, 16 CPUs, a plain 16-core reservation, 16 jobs, 5 runs of each
target; T1, T2 and T5).
- Nov 23, release lsc cb1b4f10 (main 3a716280 then): lsc builds app in
  a median 0.051 s no-op, 1.425 s after the edit and 3.057 s cold; Go
  1.27.3 takes 0.110 s, 1.397 s and 7.586 s on miniflux. So 0.464 times
  Go's time no-op, 0.403 cold and 1.020 after an edit. Load 2.38 to 8.47
  against the limit of 8; no run counted over it, so every target has
  its verdict: T1 and T5 beat Go, T2 is behind it. Record:
  the 20261123T073034Z results file.
- Nov 22, release lsc 98912e11 (main 5f2d343c then): 0.052 s, 1.450 s
  and 3.917 s against Go's 0.109 s, 1.397 s and 7.536 s: 0.477, 1.038
  and 0.520. Load 1.02 to 5.61, no run over the limit. Record:
  the 20261122T073036Z results file.
- Each night's first T2 run, lsc's and Go's, is about twice the others
  (lsc 2.70 and 2.81 s, Go 2.77 and 2.78 s), so T2's spread is near
  100% on both sides; the medians are the other four runs'.

**Nov 21 2026, the nightly against Go.** The nightly benchmark
(a nightly benchmark) of 2:30 AM ET: benchmark host A,
AMD EPYC 9R14, 16 CPUs, a dedicated host under a plain 16-core
reservation, not `--exclusive`, 16 jobs, 5 runs of each target, release
lsc 232facac (main 8ba88c78 then). It measures T1, T2 (one new function
in app/model/types.lsc) and T5, and no T2M. lsc builds app in a median
0.053 s no-op, 1.733 s after the edit and 4.027 s cold. Go 1.27.3 in the
same run takes 0.110 s, 1.379 s and 7.518 s on miniflux, a different
program. So lsc takes 0.482 times Go's time on a no-op build and 0.536
times cold, and 1.257 times as long after an edit, the gap left (2.3 on
Nov 13, below). No T1 or T2 run was over the harness's load limit of 8;
all five of lsc's T5 runs and three of Go's five were (load up to
12.58), so the harness gives T5 no verdict. Record:
the 20261121T073031Z results file.

**Nov 13 2026: no-op builds after three changes.** Run 21's
no-op build (below) was 3.2 times Go's. These three PRs took out the
work it still did: it parses no module, reads only the carried region
of lsc's own executable, and leaves an unchanged output alone. The next
paragraph has the run after them (Nov 13, CI host C). Build-speed's env-get
edit (landed Nov 13) is what the nightly benchmark
(a nightly benchmark) measures builds with
again, from the first release that includes it.

**Nov 13 2026, a run against Go (moved from AGENTS.md goal 5 on
Nov 15).** CI host C, Intel Xeon 8375C, 64 CPUs, the whole host held,
load 1 to 7, 16 jobs, release lsc-bfd05885, after the three changes of Nov 13,
measured with build-speed's env-get edit: lsc builds app
in a median 0.080 s no-op, 3.18 s after a one-function edit and 6.26 s
cold. Go 1.27.3 in the same rounds takes 0.101 s, 1.38 s and 6.83 s on
miniflux, a different program. So lsc takes 0.79 times Go's time on a
no-op build and 0.92 times cold, and 2.3 times as long after an edit,
the gap left. Record:
the 20261113T012355Z results file.
The Nov 14 goal 5 run (benchmark host A, AMD EPYC 9R14, 16 CPUs, a dedicated
host, 16 jobs, main f873d66b, 11 interleaved rounds) measured T2 and
T2M only (1.87 s each), with no Go.

**Nov 12 2026, `--jobs 16`, main da27ca0b (run 21), after the release-form fix: on
quiet build host B, today's lsc does the app's no-op build in 0.79 s, 3.2 times
Go's no-op build of miniflux (0.25 s), an edit in 5.49 s, 2.0 times
Go's, and a cold build in 11.8 s, 0.84 times Go's.** That fix makes the
release-form lsc read its own executable once per load, not once per
carried file (run 20, item 1), so the no-op build fell from 2.71 s in
run 20. Stage 2 was built the release's way from main da27ca0b on build host D
(sha256 25e7750e…) and copied to build host B, whose installed lsc is too old to
build main. The pinned app was migrated with `--migrate-lsc`, the Rust
lsc built again from `git archive 89a37e35` on build host B to the same sha256,
037ad28b….

Run 21 was measured twice, on two hosts, 5 rounds each, with `--targets
T1,T2,T5 --max-load 0.25 --wait-quiet 180`, and Go in the same rounds.
The build host B run is the one to quote:

1. build host B (AMD EPYC 7402P, 48 CPUs), 03:12-03:19 UTC, load 2.2 to 8.0,
   quiet by the harness's limit of 12. It ran under a 16-core build-host
   reservation (the reservation's memory check held it to 16) through
   a sandboxed PR runner, whose cgroup quota the run did not read. JSON:
   the 20261112T031244Z results file.
2. build host D, 02:37-03:11 UTC, under a 5-CPU quota while CI held the rest,
   load 7.1 to 36.1: the harness counts it as loaded and gives no
   verdicts. JSON: the 20261112T023721Z results file.

| Target | build host B: lsc, wall s (CPU s) | build host B: Go | build host B: lsc / Go | build host D (loaded, 5 CPUs): lsc | build host D: Go | build host D: lsc / Go |
| --- | --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.791 (2.52) | 0.248 (1.04) | 3.2x | 0.613 (1.37) | 0.203 (0.65) | 3.0x |
| T2 one-function edit | 5.49 (14.10) | 2.72 (10.15) | 2.0x | 6.61 (11.70) | 2.94 (8.58) | 2.25x |
| T5 cold | 11.83 (48.30) | 14.03 (126.6) | 0.84x | 17.70 (27.46) | 31.02 (137.7) | 0.57x |

1. **No-op is about 3 times Go on both hosts**, against 12 times in run
   20 and 2.9 times in run 19, whose stage 2 had no home.
2. **T2's spread is round 1 again:** 9.11 s on build host B (45.9 s CPU) and
   14.9 s on build host D. Rounds 2 to 5 took 5.43 to 5.49 s on build host B.
3. **T5's ratio moves with the quota:** 0.84 on build host B and 0.57 under 5
   CPUs on build host D, where Go's cold build takes 31 s. a perf reviewer saw
   1.06 at 37634a4e. Compare T5 ratios within
   one host and quota.

**Nov 12 2026, `--jobs 16`, main d67f463e (run 20), on build host D under an
11-CPU quota: today's lsc builds app cold in 0.77 times Go's cold
build of miniflux under that quota (item 3), but a no-op build takes
2.71 s, 12 times Go's (run 19, on build host E under 44 CPUs: 0.63 s, 2.9
times), and an edit 7.13 s, 2.9 times Go's.** Run 19's columns below
come from another host and quota: compare its ratios, not its times.
Since
lsc-642a423a the shipped `lsc` is the self-hosted lsc's stage 2, and the Rust
lsc is gone from main, so this run measures stage 2 as `--lsc`
in the harness's Go comparison, not the gate: there is no Rust lsc of
the same commit to judge it against, and T2M runs only in the gate.
Stage 2 came from the seed lsc-b7399dd3 (the pinned bootstrap seed)
through stage 1, as README.md's chain builds it; stage 3 is the same
bytes (sha256 11ff0e9d…), and the same chain on build host F gave the same
sha256.

Run 20: build host D (48 CPUs), 5 rounds, `--targets T1,T2,T5 --max-load 0.25
--wait-quiet 180`, under a build-host reservation pinned with
`--strict-hosts` whose cgroup quota was 11 CPUs: CI's backlog after
the forge pause had taken the rest of every host, so neither run 19's
44 nor an exclusive host was free. 00:45-00:51 UTC, load 5.4 to 8.4,
quiet by the harness's limit of 12. Go ran in the same rounds and quota.
JSON: the 20261112T004456Z results file.

| Target | lsc (stage 2), wall s (CPU s) | Go (miniflux), wall s (CPU s) | lsc / Go | run 19, stage 2 / Go |
| --- | --- | --- | --- | --- |
| T1 no-op | 2.71 (4.15) | 0.225 (0.92) | 12x | 2.9x |
| T2 one-function edit | 7.13 (14.04) | 2.45 (9.36) | 2.9x | 1.7x |
| T5 cold | 12.04 (34.47) | 15.56 (121.4) | 0.77x | 0.68x |

1. **The no-op build is slower before the cache is asked.** With
   `LSC_BUILD_CACHE_LOG=1`, a no-op build hits the build cache, but logs
   `cache load 2573 ms` first: `loadBuild` (compiler/lsc/build_cache.lsc,
   `cachedBuild`), which `lsc build --timings` reports as `load 2698 ms`
   of 2.83 s. The seed lsc-b7399dd3 (main at 22:45 UTC on Nov 11) logs
   2,762 ms on the same app. a bisect found why: an lsc built
   the release's way (`--write-home`, then `build --home`) reads its
   whole executable, about 75 MB, once for each carried lib file it
   loads, 29 times for app. Runs 18 and 19 built stage 2 without a
   home, so their T1 never paid it; run 20's stage 2 is built as
   releases are, so it measures what ships. The fix: a stage 2
   built the release's way from its branch does the app's no-op build in a
   median 0.62 s on build host D.
2. **T2's spread is round 1.** Its first edit took 9.47 s (28.9 s CPU),
   and rounds 2 to 5 6.96 to 7.21 s (13.8 to 14.2 s CPU).
3. **T5's ratio depends on the quota.** A run 20 minutes earlier under
   a 23-CPU quota had Go's T5 at 11.45 s against 15.56 s here; its lsc
   builds all failed (item 4), so there is no lsc T5 at that quota to
   compare with. Against that Go time, lsc's 12.04 s would be about
   1.05x. Go's T1 and T2 moved within their spread. That run's record
   is not committed.
4. **The harness's input needed lsc's last Rust release.** Today's lsc
   refuses `lsc migrate --from 2026-11-03T08:44:14Z` on the pinned app:
   it needs 14 migrations that lsc no longer makes, and it says to run
   `lsc migrate` with lsc's last Rust release, lsc-89a37e35, first.
   `--migrate-lsc <that lsc>` (the build-speed harness's "Pinned
   inputs" notes) does: the Rust lsc made 14 of its 15 migrations, with the
   five hand edits, over 113 files, and today's lsc then found none of
   its own left. The Rust lsc was built from `git archive 89a37e35` with
   `cargo build --release` (sha256 037ad28b…, a source build, not the
   release's asset). Its app has 22,717 lines against 22,426 before.

**Nov 8 2026, `--jobs 16`, main d9585b83 against main 9c80fd2a (runs
18 and 19), on build host E, quiet: two lowering fixes take T5 from 0.71x the
Rust lsc to 0.43x under a 20-CPU quota, and from 0.62x to 0.41x under
44, on a third of the CPU (98 to 34 s, and 107 to 37 s).** "Before" is
main 9c80fd2a, just before the first fix; "after" is d9585b83, the merge of
the second. The first has lsc's lowering steps take the checker's types as a
parameter, and the second stops copying a field path passed beside a `mut`
argument, which let the last binding of `l.facts` per node go. Each
such binding of the `TypeFacts` that all lowering jobs share took and
dropped a reference to about 96 buffers, each in an atomic step, on
cache lines every job wrote, so 16 jobs lowered no faster than one
(the general cost is tracked separately). T1 moves within its spread, and T2
takes 5 to 7% less time and 7 to 9% less CPU.

Runs 18 and 19: build host E (48 CPUs), 5 interleaved rounds each, `--targets
T1,T2,T5 --max-load 0.25 --wait-quiet 180`, each under a build-host
reservation pinned with `--strict-hosts`, whose cgroup quota was 20
CPUs in run 18 (14:52-15:01 UTC, load 3.3 to 5.9) and 44 in run 19
(15:02-15:13 UTC, load 4.9 to 18.5). No run started over the limit of
12. Each tree built its own Rust lsc, and that built lsc's stage 1, 2
and 3, with stage 2 == stage 3; the Rust lsc measured is d9585b83's. An
exclusive host was asked for first, twice
(60 and 53 minutes), and none came free, mostly while CI queued. Main
before the first fix passes T5 here at 0.71x, though the build host C run under "check"
below had every lsc failing it under a 20-CPU quota: the Rust lsc
takes 18.6 s on build host E against 13.1 s on build host C, so compare ratios within a
host.
JSON: the 20261108T145203Z-gate results file (run
18) and the 20261108T150202Z-gate results file (run 19).

| Run | Target | Rust lsc, wall s (CPU s) | before, wall s (CPU s) | after, wall s (CPU s) | before / Rust: ratio of medians; per-round range | after / Rust: ratio of medians; per-round range |
| --- | --- | --- | --- | --- | --- | --- |
| 18, 20 CPUs | T1 no-op | 1.87 (1.85) | 0.66 (2.40) | 0.63 (2.43) | 0.35x; 0.32 to 0.37 | 0.34x; 0.31 to 0.35 |
| 18, 20 CPUs | T2 edit | 10.15 (10.13) | 4.62 (14.23) | 4.37 (12.99) | 0.46x; 0.44 to 0.47 | 0.43x; 0.42 to 0.43 |
| 18, 20 CPUs | T5 cold | 18.58 (103.4) | 13.20 (98.0) | 7.90 (33.6) | 0.71x; 0.69 to 0.72 | 0.43x; 0.42 to 0.43 |
| 19, 44 CPUs | T1 no-op | 1.86 (1.84) | 0.65 (2.52) | 0.63 (2.40) | 0.35x; 0.30 to 0.37 | 0.34x; 0.32 to 0.35 |
| 19, 44 CPUs | T2 edit | 10.09 (10.07) | 4.68 (15.33) | 4.37 (14.19) | 0.46x; 0.45 to 0.47 | 0.43x; 0.42 to 0.44 |
| 19, 44 CPUs | T5 cold | 18.61 (103.9) | 11.59 (106.5) | 7.55 (36.7) | 0.62x; 0.59 to 0.64 | 0.41x; 0.39 to 0.41 |

Go ran on the same host right after run 19, under its quota, through
the build-speed harness with `--only go --jobs 16 --runs 5` (15:13-15:14 UTC,
load 4.6 to 11.3, quiet by the harness's limit; the load at each T5
run's start rose from 5.0 to 9.4). As in run 16, each tool builds its
own reference program, so this compares app with miniflux. Medians,
wall s (CPU s):

| Target | Rust lsc (app) | stage 2 after (app) | Go (miniflux) | stage 2 / Go | Rust lsc / Go |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 1.86 (1.84) | 0.63 (2.40) | 0.216 (0.88) | 2.9x | 8.6x |
| T2 one-function edit | 10.09 (10.07) | 4.37 (14.19) | 2.50 (9.39) | 1.7x | 4.0x |
| T5 cold | 18.61 (103.9) | 7.55 (36.7) | 11.15 (110.2) | 0.68x | 1.7x |

So on build host E, stage 2 now builds app cold in less time than Go builds
miniflux cold, and is still 2.9 times Go on a no-op build and 1.7
times on an edit. Go's times here are 2.3 to 2.5 times run 16's on
CI host G, about as the Rust lsc's are (2.0 to 2.1 times).
JSON: the 20261108T151314Z results file.

**Nov 8 2026, `--jobs 16`, the check-jobs change's head 162827aa (run 17), on build host B,
quiet, lsc's check jobs on against off: with its jobs on, the default
since that change, stage 2 passes all ten targets: T1 (0.45x the Rust lsc per
round), T2 (0.53x), T2M (0.53x), T5 (0.78x), and the check targets C1
to P5 (0.63x to 0.91x, under "check" below).** The same binary with
`LSC_CHECK_JOBS=1` ("off", one job, as before that change) fails C5 (1.24x) and
passes P5 at 0.99x. Against off, the jobs take 6% off T5 and 16 to 26%
off a cold check (C5, P5), and add 3 to 7% to an edit (T2, T2M, C2,
P2): after the first miss the pool queues a job for every later run,
though in an edit all but one of them then hit the cache. This is the first run that times the check targets
itself, and the first with the jobs (a design decision and five changes).

Run 17: build host B (48 CPUs), under a 40-core build-host reservation pinned
with `--strict-hosts`, whose cgroup quota is 23 CPUs (so 16 jobs),
06:13-06:31 UTC, 5 interleaved rounds, `--wait-quiet 240 --max-load
0.15`. The load was 1.9 to 6.9, and no run started over the limit of
7.2. The Rust lsc and stage 2 came from 162827aa (the stack at 221618fe, plus the
change that turns them on by default); "off" is a wrapper that runs that stage 2 with
`LSC_CHECK_JOBS=1`. Peak RSS, on against off: T5 824 against 815 to
821 MiB, C5 262 to 266 against 248 to 250, P5 233 to 234 against 219
to 221 (the Rust lsc 330, 90 and 100).
JSON: the 20261108T061348Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | on, wall s (CPU s) | off, wall s (CPU s) | on / Rust | off / Rust | on / off, per round |
| --- | --- | --- | --- | --- | --- | --- |
| T1 no-op | 1.88 (1.85) | 0.85 (2.15) | 0.87 (2.13) | 0.45x | 0.46x | 0.94 to 1.11 |
| T2 edit | 10.32 (10.30) | 5.49 (16.14) | 5.16 (14.84) | 0.53x | 0.50x | 1.04 to 1.09 |
| T2M edit, ids move | 10.32 (10.29) | 5.50 (16.28) | 5.35 (15.08) | 0.53x | 0.52x | 1.01 to 1.07 |
| T5 cold | 19.14 (106.2) | 14.90 (153.3) | 15.86 (152.1) | 0.78x | 0.83x | 0.93 to 0.96 |

Stage 2's per-round ratios with jobs on, rounds 1 to 5:

- T1: 0.45, 0.44, 0.46, 0.45 and 0.41;
- T2: 0.53, 0.53, 0.52, 0.55 and 0.55;
- T2M: 0.52, 0.54, 0.53, 0.53 and 0.55;
- T5: 0.78, 0.78, 0.78, 0.78 and 0.79.

A noisier run of the same A/B on build host C (05:52-06:05 UTC, load 3 to 18,
the check-jobs change before its last change to `lsc test`'s share, which the gate
doesn't reach) put T5 at 0.98x on and 1.05x off, C5 at 0.97x and 1.68x,
and P5 at 1.05x and 1.31x; C2 and P2 took 8 to 10% longer on.
the 20261108T055214Z-gate results file, not committed.

**Nov 7 2026, `--jobs 16`, main b9fb0069 (run 16), on CI host G, quiet,
with Go on the same host: stage 2 passes all four targets: T1 (0.32x
the Rust lsc per round), T2 (0.45x), T2M (0.45x) and T5 (0.68x).** This
is the quiet rerun of run 15 that the ship-speed coordinator asked for,
with the Go comparison folded in. Main b9fb0069 came 11
merges after run 15's 969532b4. Run 15's stage 2 built in the same
rounds as a fourth compiler and took 0.46x the Rust lsc per round on T2,
0.45x on T2M and 0.69x on T5, so those merges moved little, and run
15's ratios held up under its load. Stage 1 passes T1, T2 (0.69x per
round) and T2M (0.69x), and fails T5 (1.07x), so the harness exits 1.

Run 16: CI host G (one AMD EPYC 9R45, 96 CPUs), under a 32-core
build-host reservation pinned with `--strict-hosts`, 20:21-20:28 UTC, 5
interleaved rounds. The load was 6.3 to 14.5, below the limit of 48
throughout. The Rust lsc, stage 1 and stage 2 came from b9fb0069, and
stage 2 == stage 3, byte for byte (sha256 bbe966ba…).
JSON: the 20261107T202102Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 15's stage 2, timed in run 16 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.3 (0.7) | 0.32x; per round 0.32x | 0.35x; per round 0.35x | 0.32x; per round 0.32x |
| T2 edit | 4.9 (4.8) | 2.2 (5.8) | 0.45x; per round 0.45x | 0.69x; per round 0.69x | 0.46x; per round 0.46x |
| T2M edit, ids move | 4.9 (4.8) | 2.2 (5.8) | 0.45x; per round 0.45x | 0.69x; per round 0.69x | 0.46x; per round 0.45x |
| T5 cold | 9.1 (52.2) | 6.2 (46.5) | 0.68x; per round 0.68x | 1.07x; per round 1.07x | 0.69x; per round 0.69x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.30, 0.34, 0.30, 0.33 and 0.32;
- T2: 0.45, 0.46, 0.45, 0.46 and 0.45;
- T2M: 0.47, 0.45, 0.46, 0.45 and 0.45;
- T5: 0.67, 0.68, 0.68, 0.69 and 0.69.

Go ran on the same host right after the gate, through the build-speed harness
with `--only go --jobs 16 --runs 5`: T1 and T2 at 20:28 UTC (load 6.5),
then T5 at 20:30 UTC (load 3.2 to 5.7), quiet by the harness's limit.
Go 1.27.3 builds miniflux 2.3.5, 1,181,825 Go lines in one build with
std. Its T2 edits internal/urllib/url.go, which 35 packages import; the
gate's T2 edits app/model/types.lsc, which 28 of the app's modules
import. Each tool builds its own reference program, as in the
go-baseline study (the build-speed harness's "Targets" notes). Medians,
wall s (CPU s):

| Target | Rust lsc (app) | stage 2 (app) | Go (miniflux) | stage 2 / Go | Rust lsc / Go |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.88 (0.86) | 0.28 (0.70) | 0.085 (0.34) | 3.3x | 10.3x |
| T2 one-function edit | 4.86 (4.83) | 2.20 (5.77) | 1.04 (4.00) | 2.1x | 4.7x |
| T5 cold | 9.10 (52.2) | 6.20 (46.5) | 4.77 (53.4) | 1.3x | 1.9x |

So on one host, stage 2 is still 3.3 times Go on a no-op build and 2.1
times on an edit, and 1.3 times on a cold build. The Go baseline that
design goal 5's status line quotes came from build host C (48 CPUs, also
`--jobs 16`, Nov 4), where Go took 0.18 s and 2.13 s: about twice its
times here.
JSON: the 20261107T202818Z results file (T1 and
T2) and the 20261107T203020Z results file (T5).

**Nov 7 2026, `--jobs 16`, main 969532b4 (run 15), on CI host G, loaded:
stage 2 passes all four targets, and the edit targets by more than in
run 14: T1 (0.33x the Rust lsc per round), T2 (0.46x), T2M (0.47x)
and T5 (0.67x).** Main
969532b4 is the merge of the contended-release-counts change (lsc no longer counts each use of a
shared list or map in the parallel digest, inline and encode loops), 10
merges after run 14's 48a9da9a. Run 14's stage 2 built in the same
rounds as a fourth compiler. Against it, per round, by the clock (CPU):

- T2 0.91, 0.88, 0.90, 0.85 and 0.91 (CPU 0.53 to 0.56);
- T2M 0.95, 0.92, 0.97, 0.86 and 0.90 (CPU 0.54 to 0.57);
- T5 0.98, 1.00, 0.97, 1.00 and 1.01 (CPU 0.86 to 0.93);
- T1 0.98 to 1.07.

So the 10 merges, with that change the likely main cause, nearly halve the
CPU of an edit build (T2's median from 11.4 to 6.3 s) and take 3 to 15%
off its time at this load. Stage 1 passes T2 (0.71x per round) and T2M
(0.69x) and still fails T5 (1.04x), so the harness exits 1.

Run 15: CI host G, under a 32-core build-host reservation pinned with
`--strict-hosts`, 19:55-20:04 UTC, 5 interleaved rounds. Other jobs'
tests loaded the host: the load was 21 to 92, and 47 of 80 runs were
over the limit of 48. The ratios come from the same rounds, but the
times are slower than on a quiet host: the Rust lsc's T5 took 10.9 s,
against 9.0 s in run 13. The Rust lsc, stage 1 and stage 2 came from
969532b4, and stage 2 == stage 3, byte for byte (sha256 54fca012…).
JSON: the 20261107T195542Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 14's stage 2 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.3 (0.8) | 0.33x; per round 0.33x | 0.37x; per round 0.37x | 0.33x; per round 0.33x |
| T2 edit | 5.2 (5.2) | 2.4 (6.3) | 0.47x; per round 0.46x | 0.71x; per round 0.71x | 0.52x; per round 0.52x |
| T2M edit, ids move | 5.6 (5.5) | 2.6 (6.6) | 0.46x; per round 0.47x | 0.68x; per round 0.69x | 0.48x; per round 0.50x |
| T5 cold | 10.9 (65.3) | 7.2 (47.3) | 0.66x; per round 0.67x | 1.03x; per round 1.04x | 0.66x; per round 0.67x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.31, 0.34, 0.33, 0.33 and 0.35;
- T2: 0.46, 0.46, 0.47, 0.44 and 0.48;
- T2M: 0.48, 0.46, 0.46, 0.48 and 0.47;
- T5: 0.67, 0.68, 0.64, 0.67 and 0.65.

In runs 14 and 15, every T2 and T2M build of every compiler kept 56 of
the 57 lowering runs.

**Nov 7 2026, `--jobs 16`, main 48a9da9a (run 14), on CI host G: stage
2 passes all four targets: T1 (0.32x the Rust lsc per round), T2
(0.51x), T2M (0.51x) and T5 (0.68x).** Main 48a9da9a came 27 merges
after run 13's d42a5831. Among them is the typer train, which
landed S3a (lsc keeps each module's body check between builds,
so an edit build checks only the edited module) with nine other typer
PRs. It doesn't have the contended-release-counts change. Two more compilers built in the same
rounds: run 13's stage 2, the binary run 13 timed (sha256 e1acd1f5…),
and a stage 2 built from d42a5831 with the register-allocation step reverted (sha256
1c958e50…), the A/B the ship-speed coordinator asked for after run 13.
Against run 13's stage 2, main 48a9da9a's per round:

- T2 0.58, 0.59, 0.60, 0.56 and 0.62;
- T2M 0.59, 0.59, 0.58, 0.58 and 0.54;
- T5 0.89, 0.88, 0.90, 0.92 and 0.94;
- T1 0.92 to 1.12.

So the 27 merges, the typer train among them, take about 40% off an
edit build here.

The A/B, run 13's stage 2 against the same commit without the register-allocation step, per
round, by the clock (CPU):

- T2 0.84, 0.85, 0.82, 0.86 and 0.86 (CPU 0.83 to 0.93);
- T2M 0.84, 0.84, 0.85, 0.84 and 0.93 (CPU 0.83 to 0.89);
- T5 0.85, 0.85, 0.85, 0.80 and 0.86 (CPU 0.98 to 1.01);
- T1 0.79 to 0.85.

Without that step, d42a5831's stage 2 took 1.05x the Rust lsc per round on
T2 and 1.04x on T2M, close to run 12's stage 2 in run 13 (1.05x and
1.02x). So part 1 of step 6 of lsc's x86_64 register
allocation alone takes 14 to 20% off T2, T2M and T5 in all but one
round, about the 12 to 17% that run 13 gained on them outside T2M's
round 3: it is that gain's main cause.

Run 14: CI host G, under a 32-core build-host reservation pinned with
`--strict-hosts`, 19:32-19:43 UTC, 5 interleaved rounds. The load was
11 to 59, and 2 of 100 runs were over the limit of 48. Stage 1 passes
T1, T2 (0.71x per round) and T2M (0.72x), and fails T5 (1.06x); the
harness exits 1 for it and for the build without the register-allocation step on T2 and T2M.
The Rust lsc, stage 1 and stage 2 came from 48a9da9a, and stage 2 ==
stage 3, byte for byte (sha256 5c04134f…).
JSON: the 20261107T193252Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 13's stage 2 / Rust | d42a5831 without the register-allocation step / Rust |
| --- | --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.3 (0.7) | 0.32x; per round 0.32x | 0.38x; per round 0.38x | 0.32x; per round 0.32x | 0.38x; per round 0.38x |
| T2 edit | 5.1 (5.1) | 2.6 (11.4) | 0.51x; per round 0.51x | 0.70x; per round 0.71x | 0.87x; per round 0.88x | 1.03x; per round 1.05x |
| T2M edit, ids move | 5.1 (5.1) | 2.6 (11.3) | 0.51x; per round 0.51x | 0.73x; per round 0.72x | 0.88x; per round 0.88x | 1.05x; per round 1.04x |
| T5 cold | 10.0 (57.3) | 6.7 (52.5) | 0.68x; per round 0.68x | 1.06x; per round 1.06x | 0.76x; per round 0.76x | 0.89x; per round 0.89x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.34, 0.32, 0.30, 0.32 and 0.33;
- T2: 0.51, 0.51, 0.52, 0.49 and 0.56;
- T2M: 0.51, 0.52, 0.51, 0.51 and 0.52;
- T5: 0.68, 0.67, 0.68, 0.70 and 0.68.

**Nov 7 2026, `--jobs 16`, main d42a5831 (run 13), on CI host G, under
no load: stage 2 passes all four targets, the first run where it does:
T1 (0.34x the Rust lsc per round), T2 (0.89x), T2M (0.87x) and T5
(0.81x).** It passes each of them in every round. The harness exits 1
only for the other compilers it timed: stage 1, which the Rust lsc
builds and which doesn't ship, fails T2 (1.06x per round), T2M (1.02x)
and T5 (1.05x), and run 12's stage 2 fails T2 and T2M. Main
d42a5831 came 27 merges after run 12's 634dba36. Among them are S2b
(each module's slot is a whole number of 2048s, so T2M's slot
step keeps the lowering cache) and part 1 of step 6 of lsc's x86_64
register allocation. It doesn't have S3a (the check
cache), the typer train or the contended-release-counts change.
Run 12's stage 2, the binary run 12 timed (sha256 f996d6b7…), built in
the same rounds as a fourth compiler. Against it, per round:

- T2 0.87, 0.83, 0.87, 0.85 and 0.85;
- T2M 0.87, 0.86, 0.60, 0.86 and 0.84;
- T5 0.85, 0.85, 0.85, 0.85 and 0.88;
- T1 0.77 to 0.92.

T2M's round 3 is S2b's gain. There run 12's stage 2 kept 0 of the 57
lowering runs and took 7.0 s, and run 13's kept 56 of 57, as every
other T2 and T2M build did, and took 4.2 s. The 12 to 17% off T2, T2M
and T5 in the other rounds comes with about the same CPU (0.84 to 1.05
times run 12's stage 2's). Stage 1, which runs the same lsc source
but whose code the Rust lsc generates, didn't gain: its ratios to the
Rust lsc on T2, T2M and T5 held or rose by up to 0.04x since run 12.
That is consistent with a gain in the code lsc generates, but doesn't
prove it, since stage 1's numbers come from separate runs and a source
change can cost the two compilers differently. The register-allocation step is a plausible
cause; a stage 2 built without it would tell. Run 14, above, built one:
that step alone takes about as much off, so it is the main cause.

Run 13: CI host G, under a 32-core build-host reservation pinned with
`--strict-hosts`, 17:03-17:12 UTC, 5 interleaved rounds. The load was
4.1 to 11.1, below the limit of 48 throughout. Just after the run,
another job held 16 of the host's cores. The Rust lsc, stage 1 and
stage 2 came from d42a5831, and stage 2 == stage 3, byte for byte
(sha256 e1acd1f5…).
JSON: the 20261107T170338Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 12's stage 2 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.3 (0.8) | 0.33x; per round 0.34x | 0.44x; per round 0.44x | 0.41x; per round 0.41x |
| T2 edit | 4.8 (4.8) | 4.3 (13.1) | 0.89x; per round 0.89x | 1.05x; per round 1.06x | 1.04x; per round 1.05x |
| T2M edit, ids move | 4.8 (4.8) | 4.2 (12.6) | 0.88x; per round 0.87x | 1.01x; per round 1.02x | 1.03x; per round 1.02x |
| T5 cold | 9.0 (51.5) | 7.3 (53.5) | 0.81x; per round 0.81x | 1.06x; per round 1.05x | 0.95x; per round 0.95x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.33, 0.32, 0.34, 0.34 and 0.36;
- T2: 0.88, 0.87, 0.90, 0.89 and 0.90;
- T2M: 0.88, 0.87, 0.89, 0.87 and 0.87;
- T5: 0.81, 0.81, 0.78, 0.81 and 0.81.

The margin on T2 and T2M is 0.5 to 0.6 s of the Rust lsc's 4.8 s, at
this load. S3a, the typer train and the contended-release-counts change come on top of it.

**Nov 7 2026, `--jobs 16`, main 634dba36 (run 12), on CI host G, under
no load: stage 2 passes T1 (0.38x the Rust lsc per round) and T5
(0.93x), and fails T2 (1.04x) and T2M (1.05x).** Main 634dba36 came 126
commits after run 10's 14e99950. Among them are the data-items change (lsc's data items
take the static count) and the heap-lock-wait change (a waiter on lsc's heap lock pauses,
then naps). It doesn't have S3a (the check cache) or the typer
train. Run 10's stage 2 built in the same rounds as a fourth
compiler. Against it, per round:

- T2 0.99, 0.97, 0.98, 0.96 and 0.99;
- T2M 0.97, 0.98, 0.99, 0.97 and 0.98;
- T5 0.98, 0.94, 0.97, 0.99 and 0.98;
- T1 0.62 to 0.77, with CPU 0.43 to 0.51.

So at this load the commits since run 10 take about 2% off T2 and T5.
Run 10's stage 2 was itself 1.05x the Rust lsc on T2 here. The gap
left on T2 is 0.2 s of 5.0, and the check, 2.6 s of an edit build in
run 10's profile below, is where S3a acts.

Run 12: CI host G, under a 32-core build-host reservation pinned with
`--strict-hosts`, 15:18-15:27 UTC, 5 interleaved rounds. The load was
3.9 to 9.8, below the limit of 48 throughout. Other jobs held
reservations for 48 of the host's cores. The Rust lsc, stage 1 and
stage 2 came from 634dba36, and stage 2 == stage 3, byte for byte
(sha256 f996d6b7…).
JSON: the 20261107T151814Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 10's stage 2 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.3 (0.8) | 0.38x; per round 0.38x | 0.39x; per round 0.39x | 0.57x; per round 0.57x |
| T2 edit | 4.8 (4.8) | 5.0 (14.3) | 1.04x; per round 1.04x | 1.02x; per round 1.02x | 1.06x; per round 1.05x |
| T2M edit, ids move | 4.8 (4.8) | 5.0 (14.2) | 1.05x; per round 1.05x | 1.01x; per round 1.02x | 1.07x; per round 1.07x |
| T5 cold | 9.1 (52.2) | 8.4 (51.8) | 0.93x; per round 0.93x | 1.04x; per round 1.04x | 0.95x; per round 0.95x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.37, 0.40, 0.44, 0.38 and 0.37;
- T2: 1.05, 1.05, 1.03, 1.01 and 1.04;
- T2M: 1.01, 1.05, 1.51, 1.02 and 1.05;
- T5: 0.93 in every round.

T2M's round 3 is still the slot step. Stage 2 took 7.2 s there, with
48 s of CPU.

**Nov 7 2026, `--jobs 16`, the data-items change's head 572922cb merged with main
23f01148 (run 11), on CI host G, loaded throughout: stage 2 passes T1
(0.46x the Rust lsc per round) and T5 (0.90x), and fails T2 (1.04x) and
T2M (1.11x).** That change gives lsc's data items the static count,
and lsc's retains and releases leave it alone. Measured alone on
CI host E, it took the large-application build with `LSC_BUILD_CACHE=off` (a cold
build, like T5) to 0.92x to 0.93x wall and 0.87x to 0.90x user time.
Run 11 ran before it landed. It timed the PR's head with main
23f01148 merged in; stage 2 == stage 3 there. Main 23f01148 has a cache-log change,
so the gate prints what each lsc build's cache kept. Run 10's stage 2
(14e99950) built in the same rounds as a fourth compiler. Between the
two, main also took lsc tooling (`lsc ast --codecs`, the front door's
`--stamp`, `lsc fix`'s targets, `lsc update`'s signatures) and a
runtime change to services. Against run 10's stage 2, per round:

- T2 1.10, 0.97, 1.02, 0.97 and 1.09 (median 1.02);
- T2M 0.86, 1.06, 1.04, 0.98 and 1.19;
- T5 1.12, 0.98, 0.98, 1.03 and 0.90 (median 0.98).

At this load that difference is within the noise. The data-items change doesn't close
a visible share of T2's gap: T2 is mostly the check (run 10's profile,
below), where its own one-worker check measurement showed cycles
flat.

Run 11: CI host G, under a 32-core build-host reservation pinned with
`--strict-hosts`, 10:59-11:10 UTC, 5 interleaved rounds. The load was
45 to 126, and 67 of 80 runs were over 48. Round 1 ran at 92 to 126,
round 2 at 53 to 93, rounds 3 and 4 at 45 to 55 and round 5 at 58 to
78. No round ran under the limit, so read run 11's times as loaded. The
Rust lsc, stage 1 and stage 2 came from 572922cb. JSON:
the 20261107T105942Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 10's stage 2 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 1.0 (1.0) | 0.5 (1.4) | 0.46x; per round 0.46x | 0.34x; per round 0.37x | 0.48x; per round 0.56x |
| T2 edit | 5.7 (5.7) | 6.0 (18.5) | 1.04x; per round 1.04x | 1.03x; per round 1.04x | 1.01x; per round 1.07x |
| T2M edit, ids move | 5.4 (5.3) | 6.1 (18.5) | 1.14x; per round 1.11x | 1.10x; per round 1.05x | 1.16x; per round 1.08x |
| T5 cold | 10.7 (63.1) | 9.6 (57.2) | 0.90x; per round 0.90x | 1.03x; per round 0.99x | 0.97x; per round 0.93x |

Stage 2's per-round ratios, rounds 1 to 5:

- T1: 0.51, 0.43, 0.45, 0.46 and 0.51;
- T2: 1.02, 1.04, 1.07, 1.04 and 1.26;
- T2M: 1.11, 1.12, 1.49, 1.06 and 1.03;
- T5: 0.86, 0.90, 0.92, 0.98 and 0.90.

The cache lines show what each warm build kept. Every T2 build, and
every T2M build but round 3's, kept 56 of its 57 lowering runs and
missed only `model`, the edited module. In T2M's round 3, the slot
step, each lsc kept 0 of 57 and missed all 46 modules: 31 of the 46
module starts had moved.

**Nov 7 2026, `--jobs 16`, main 14e99950 (run 10), on CI host G: stage 2
passes T1 (0.56x the Rust lsc per round) and T5 (0.96x), and fails T2
(1.09x) and T2M (1.06x).** Main 14e99950 is the merge of S2a (lsc keeps each module's lowering between builds, so an edit build
lowers only the modules it changed). It is 136 commits on main after run
9's 53fe3a75, and they include three changes (a drained buffer goes to the
thread's cache, not the heap's shared lists; no copy of a lent
parameter; the units cache writes `Code.sites`). It doesn't
have S3a (the check cache), so an edit build still checks the
whole program. Run 9's stage 2, rebuilt here from 53fe3a75 and byte for
byte the binary run 9 timed (sha256 fc971afb…), built in the same rounds
as a fourth compiler. Against it, main 14e99950 takes T2 from 11.8 to
5.9 s (CPU 59.6 to 16.0 s), T2M from 11.4 to 5.9 s, and T5 from 14.1 to
9.5 s.

Run 10: CI host G (one AMD EPYC 9R45, 96 CPUs), under a 32-core
build-host reservation pinned with `--strict-hosts`, 09:29-09:41 UTC, 5
interleaved rounds, load 11.9 to 110, 44 of 80 runs over 48 (0.5 per
CPU). Rounds 1 to 3 ran at 33 to 110, round 4 at 21 to 53, and round 5
under the limit (12 to 18). CI host A, the same kind of host as run 9's
CI host C, had no 32 cores free. Compare ratios across the two hosts,
not times. The Rust lsc builds T2 on one thread (its CPU time is its
wall time), and here it takes 5.4 s against 10.3 s on CI host C. lsc
runs with its defaults, so its workers can use all 96 CPUs here, where
CI host C has 64. The Rust lsc, stage 1 and stage 2 came from 14e99950,
and stage 2 == stage 3, byte for byte. JSON:
the 20261107T092955Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1 / Rust | run 9's stage 2 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 0.9 (0.9) | 0.5 (2.0) | 0.57x; per round 0.56x | 0.43x; per round 0.42x | 0.63x; per round 0.61x |
| T2 edit | 5.4 (5.4) | 5.9 (16.0) | 1.09x; per round 1.09x | 1.04x; per round 1.06x | 2.19x; per round 2.19x |
| T2M edit, ids move | 5.1 (5.1) | 5.9 (16.7) | 1.16x; per round 1.06x | 1.16x; per round 1.04x | 2.24x; per round 2.16x |
| T5 cold | 9.8 (56.5) | 9.5 (55.4) | 0.97x; per round 0.96x | 1.06x; per round 1.02x | 1.44x; per round 1.43x |

Stage 2's per-round ratios, rounds 1 to 5: T1 0.56, 0.61, 0.50, 0.53,
0.58; T2 1.10, 1.10, 1.09, 1.05, 1.08; T2M 1.06, 1.04, 1.50, 1.06,
1.07; T5 0.87, 0.98, 1.00, 0.93, 0.96. T2 fails in every round, and by
1.08x in round 5, the round under the load limit. T2M's round 3 is the
slot step, edit 5 under "Edits the gate doesn't cover yet". That round
adds the fourth local to the edited function. Then app/model, the
edited module, outgrows its slot, the ids of every module after it
move, and the lowering cache keeps almost nothing. Stage 2 took 7.3 s
there, against 5.3 to 6.2 s in the other rounds. Stage 1 shows the same
step (7.7 s).

Where stage 2's edit build goes, from `lsc build --timings` with run 10's
stage 2 on CI host G, right after the run. The host was quiet (load 10
to 16), the cache warm as the gate's, and the edit the gate's. The
stage 2 builds took 5.0 to 5.15 s for T2 and 5.0 to 5.3 s for T2M:

| Phase | T2, ms | T2M, ms | T2M across the slot step, ms |
| --- | --- | --- | --- |
| typecheck | 2598 | 2719 | 2843 |
| lower | 612 | 725 | 3239 |
| units | 478 | 513 | 611 |
| load | 353 | 389 | 357 |
| parse | 267 | 269 | 287 |
| encode | 271 | 283 | 339 |
| instantiate, bind, cache, link, store | 282 | 314 | 358 |
| outside the timed phases | 112 | 111 | 120 |
| whole build | 4973 | 5323 | 8154 |

1. The check is half of an edit build: 2.6 s of 5.0. S3a caches
   it per module.
2. Lowering is 0.6 to 0.7 s with S2a's cache. When the edit crosses a
   slot step, it costs 3.2 s and 55 s of CPU, a near-cold lowering.
   A follow-up item (a slot crossing) tracks the fix, the speed team's
   slot alignment (a design decision).
3. Units take 0.5 s.

A perf profile of the same builds counts samples on all threads. Stage 2
is stripped, so these are addresses in it:

- 27.8% of T2's samples (11.5% of T2M's) are workers spinning on one
  lock word. It is an `xchg` loop with no pause, in the locked part of
  the scheduled allocator. A block over 8 KiB takes that path, and so
  does a small block when the heap's list of its size holds one (a measurement
  counted 397K of 500K lock takes there at 16 workers). A change makes
  the wait pause, then nap.
- 18.3% (23.6%) are the `lock xadd` of a release's count.
- Stage 1, built by the Rust lsc, shows neither.

These are CPU, not the clock. Stage 2's T2 used 16 s of CPU against
the Rust lsc's 5.4. So load may cost stage 2 more than it costs the
Rust lsc, though spinning workers add CPU too. In round 5, under the
limit, it lost by 1.08x. On the quiet host just after, it took 5.0 to
5.15 s, against the Rust lsc's 5.0 to 5.8 s in the gate's rounds.

**Nov 7 2026, `--jobs 16`, main 53fe3a75 (run 9), on CI host C: stage 2
passes T1 (0.54x the Rust lsc per round) and T5 (0.78x), and fails T2
(1.41x) and T2M (1.37x).** Main 53fe3a75 has, since run 7's c22eb84d,
check2, literal shifts, a tail change,
the third regalloc change, the drops change, the rotate op and S0 (lsc's
stable per-module ids; a design decision). It has
neither of the per-module caches built on S0: S2a (lowering)
and S3a (check). So an edit build still checks and lowers the
whole program, and T2 and T2M cost stage 2 the same (14.2 s and
13.6 s), 2.4 and 3.0 s under its cold build. Runs 10 to 16, above,
add S2a, then the data-items and heap-lock-wait changes, then S2b and the register-allocation step, then S3a (in the
typer train), then the contended-release-counts change.

Run 9: CI host C (one Xeon Platinum 8375C, 64 CPUs, as CI host A; the
JSON names it by its EC2 hostname), under a 32-core build-host reservation
pinned with `--strict-hosts`, 02:22-02:37 UTC, 5 interleaved rounds,
load 8.5 to 162, 38 of 60 runs over 32. The merge queue's two 16-core
suites started beside it about 02:28 UTC. Round 2 ran under the limit
(load 13 to 26); the others ran at 8.5 to 162, round 4 all over 113. The Rust
lsc, stage 1 and stage 2 came from 53fe3a75, and stage 2 == stage 3,
byte for byte. JSON:
the 20261107T022229Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 1.8 (1.8) | 1.0 (2.6) | 0.55x; per round 0.54x | 0.7 (1.4) | 0.40x; per round 0.38x |
| T2 edit | 10.3 (10.2) | 14.2 (40.6) | 1.38x; per round 1.41x | 10.7 (33.5) | 1.03x; per round 1.06x |
| T2M edit, ids move | 10.1 (10.1) | 13.6 (40.3) | 1.34x; per round 1.37x | 10.7 (32.7) | 1.06x; per round 1.06x |
| T5 cold | 21.5 (127.3) | 16.6 (50.8) | 0.77x; per round 0.78x | 13.8 (42.4) | 0.64x; per round 0.65x |

Stage 2's per-round ratios, rounds 1 to 5: T1 0.52, 0.55, 0.53, 0.58,
0.54; T2 1.46, 1.44, 1.34, 1.38, 1.41; T2M 1.30, 1.39, 1.37, 1.37,
1.40; T5 0.82, 0.78, 0.75, 0.78, 0.83. Every T5 round is under 1; in
runs 1 to 8 T5's median per-round ratio was 1.01x to 1.18x. Host and input both moved since then, so this is not one
change's effect: on CI host A in runs 1 to 4, on the smaller app from
before the random-draw change, stage 2's T5 took 17.1 to 18.5 s (CPU 37 to 40 s) against
the Rust lsc's 14.7 to 21.2 s; here 16.6 s (CPU 50.8 s) against 21.5 s
(CPU 127.3 s).

### check

From Nov 7, at the maintainers' request, each gate run also times `lsc check`,
stage 2 against the Rust lsc, on the same host right after the gate. It
checks two programs: app (`check app/main.lsc`, in a copy of the
gate's migrated app) and the PR tool (in a copy of the run's
checkout). Each gets three kinds of check: a no-op (nothing changed,
after one unmeasured check per side primes its cache), an edit (one
string changed: for app, a copy of the function T2 appends to
app/model/types.lsc, whose string changes each round, since the gate
takes its own out when it ends; for the PR tool, `toolLine()`'s
string), and cold (an emptied `XDG_CACHE_HOME`). Those Nov 2026 gate runs ran 5
interleaved rounds, each compiler in turn with the first alternating,
in most of the gate's environment: `LSC_COMPILER=lsc2` for stage 2
(the Rust lsc's side named none; `LSC_COMPILER=lsc2` has since been
dropped in favor of `LSC_FRONT_DOOR=off` to bypass the front door, or
leaving `LSC_COMPILER` unset when the front door is wanted:
docs/upgrading/next/lsc-compiler-drops-lsc2.md), a
private `XDG_CACHE_HOME` and `TMPDIR` per side, and `LSC_CLANG_JOBS=16`
for the Rust lsc. Through run 16 a shell script kept out of the repo
timed these by hand with `/usr/bin/time` (wall; CPU is user + system).
From run 17 the gate times them itself, as targets C1, C2 and C5 (app)
and P1, P2 and P5 (the PR tool), with the builds' verdict rule
(the harness's "R-day gate" notes, item 9), and the
run's `-gate.json` holds their rows. From Dec 2026, P1, P2 and
P5 check the release tool (`lsc-release.lsc`) instead of the PR tool,
and later in Dec 2026 the decision tool (`decision.lsc`), with P2
editing a string in an appended edit function. Through run 16, each
run's rows are in the harness's results folder, as
`<host>-<stamp>-check.tsv`.

With lsc's parallel body check on by default (S3b, a
design decision and five changes): a
check that misses the cache twice in a row checks each run from the
second miss on as a job from the loop's start state, and merges each
job's delta in run order, or checks the run again serially where the
merge can't take it.
A miss alone, as an edit of one module's bodies makes, is checked
serially, but a check whose first miss comes before any hit and finds no
mark of its D(first), so a cold one or one after a new declaration,
starts the jobs at that first miss (follow-ups (c) and (c2)).
`checkJobs` runs one job fewer than the
CPUs `env.cpuCount()` counts (it follows CPU affinity and a cgroup's
quota), from 3 up to 16 (4 CPUs and more; the floor was 8 until Nov 25,
see "Check jobs on small hosts" below), and checks serially below 3. `lsc
test --jobs n` gives each test it builds at once a 1/n share, serial
below 8. `LSC_CHECK_JOBS` sets
the count, for the tests: tests/compiler_lsc_check_jobs_lang.rs compares the
whole checker state with jobs against the serial check on its own programs;
the same comparison on every program of the repository, and on a large
application, is a test and a gate script that stay private.

The count, on CI host C (64 CPUs, load 1.1 to 1.4), 05:32-05:40 UTC on
Nov 8: stage 2 of the stack's tree, cold `lsc check` from an empty cache,
5 rounds with the order of the counts rotated each round. Medians of the
per-round ratio to serial, with peak RSS. 2 and 4 jobs were slower than
serial, hence the floor (the per-job cost is profiled separately). lsc is one
module: 13 runs, the root's taking 7.6 s alone, so its jobs add the
capture and merge with nothing to overlap.

| Program | serial, s | 2 jobs | 4 | 8 | 16 | peak RSS, serial -> 16 jobs, MiB |
| --- | --- | --- | --- | --- | --- | --- |
| app | 2.31 | 1.09x | 1.09x | 0.69x | 0.64x | 241-276 -> 258-290 |
| the PR tool | 2.90 | 1.06x | 1.05x | 0.84x | 0.78x | 242-244 -> 255-258 |
| compiler/lsc --dev | 13.10 | 1.11x | 1.11x | 1.08x | 1.08x | 783-785 -> 820-822 |

Check jobs on small hosts (Nov 25, 2026; `checkDefaultJobs`,
`checkJobsDefaultFloor()`). The floor of 8 above came from the Nov 8 A/B
(commit 162827aa958), where 2 and 4
jobs were slower than serial on 64 CPUs; 6 and 7 jobs were never timed and
nothing was timed on the checker as it is now. The default is now one job
fewer than the CPUs from 4 CPUs up (floor of 3 jobs, cap of 16), serial below
4; `LSC_CHECK_JOBS=1` turns it off. `lsc test --jobs n`'s per-test share
keeps the floor of 8 (`checkJobsFloor()`).

Sweep, benchmark host D (7 CPUs, exclusive claim), `LSC_CHECK_JOBS` of 1, 2, 3, 4, 6
and 7 in rotated order, 5 rounds, one binary (main 6704a853, stage 2; the
host's PATH lsc, `lsc 28c8a143615d909e6d55313f3caac6a4192bce15`, was not
used for the timed builds):

| Run | 1 job | 2 | 3 | 4 | 6 | 7 |
| --- | --- | --- | --- | --- | --- | --- |
| today's app, cold `lsc check`, wall s | 25.3 | 18.7 | 16.4 | 15.8 | 15.3 | 15.2 |
| today's app, cold check, peak RSS GB | 2.41 | 2.94 | 2.97 | 2.94 | 2.99 | 2.95 |
| today's app, body edit, typecheck s | 5.5-5.8 | 4.9-5.0 | 4.7 | 4.7 | 4.6 | 4.5-4.6 |
| pinned app, add function, typecheck s | 1.48 | 0.99 | 0.81 | 0.72 | 0.64 | 0.63 |

Single-module and other programs (same binary, main 6704a853 stage 2,
benchmark host D with 16 CPUs visible that run, `LSC_CHECK_JOBS` of 1, 3 and 6
rotated; the Nov 8 table's compiler/lsc row was the one slower with jobs).
Cold `lsc check compiler/lsc`, 5 rounds, wall s (peak RSS GB): 1 job 18.46
(1.28), 3 jobs 18.86 (1.79), 6 jobs 18.95 (1.79), so jobs are 2 to 3%
slower there and use 0.5 GB more: lsc is one module of 13 runs, with
nothing to overlap. Cold `lsc check` of the PR tool, 5 rounds: 13.68 (1.57),
13.30 (1.96), 13.19 (1.96), 3.5% faster. An edit build of compiler/lsc (a
function added to lexer.lsc each round; rounds 2 and 3, round 1 being a
cold start), typecheck: 11.8 and 11.4 s serial, 9.1 and 8.5 s with 3 jobs,
7.3 and 7.1 s with 6; wall 25.1 s serial, 20.5 s with 6 jobs; peak RSS 4.12
to 4.19-4.25 GB. So the cost of the new default is a 2 to 3% slower cold check
of a single-module program and about 0.4 to 0.5 GB of RSS on cold checks.

On 4 CPUs (`taskset -c 0-3`), cold check of today's app: 26.7 s serial, 19.6
s with 2 jobs, 17.5 s with 3. Every count from 2 up was faster than serial
for app; the Nov 8 slowdown at 2 and 4 jobs is gone there on today's
checker, and remains, small, for a single-module program (above). 6 and 7 jobs
are within noise of each other, so the default stays CPUs minus one.

A/B on benchmark host D (7 CPUs, exclusive claim, 9 interleaved rounds, each side
with its own cache), old = main 6704a853 (1 job), new = 7d9bb65a (6 jobs),
both stage 2 built with `--write-home` on PR host A (seeds lsc-3620eb04 and
lsc-1634f926), `lsc 6704a85339c7fefecd2fcf0fd47b9fdc9f8182f6` and `lsc
7d9bb65ac2db0fa4f055a640e3497f507235cf27`. Wall s, median (min-max), and peak
RSS MB, median:

| Build | old wall | new wall | old RSS | new RSS | RSS rise |
| --- | --- | --- | --- | --- | --- |
| T2, pinned app, body edit | 1.02 (1.01-1.20) | 1.02 (1.01-1.21) | 764 | 766 | 0 |
| T2M, pinned app, add a function | 3.20 (3.18-3.36) | 2.40 (2.38-2.61) | 778 | 810 | +33 |
| T2C, today's app, body edit | 16.28 (16.06-19.69) | 15.42 (15.17-20.60) | 6857 | 6994 | +44 |
| today's app, add a function | 39.6 (38.8-41.9) | 29.2 (29.1-31.7) | 6938 | 7295 | +404 |

The jobs' state costs about 30 MB for any count from 2 up on the pinned app
and 0.4 to 0.5 GB where a check runs every function of today's app (an added
function; a cold check). Output bytes were equal in every pair (36 of 36 here;
12 of 12 on PR host A at 16 CPUs; 8 of 8 there under `taskset -c 0-6`). Hosts of
9 or more CPUs already ran jobs and paid this RSS. On PR host A (16 CPUs, shared,
load over 130, 3 rounds) old and new agree within noise, as the default there
is unchanged.

Run 17 (above, and its check below) timed the default against
`LSC_CHECK_JOBS=1` on a quiet build host B: with the jobs, C5 goes from 1.24x
the Rust lsc to 0.91x, P5 from 0.99x to 0.83x and T5 from 0.83x to
0.78x, and an edit (T2, C2, P2) takes 3 to 7% longer, with a quarter
more CPU on a check: after the first miss the pool queues a job for
every later run, though in an edit all but one of them then hit the
cache (follow-up (c)).

Follow-up (c) starts the pool at the second miss in a row
instead. On CI host F (96 CPUs, cgroup quota 40, so 16 jobs),
07:26-07:30 UTC on Nov 8, 5 interleaved rounds, `--max-load 0.3`, load
7.6 to 23, 0 of 80 runs loaded, the per-round wall ratio of (c) to
the first default was 0.86 to 0.93 on C2 and 0.91 to 0.93 on P2, with
CPU 0.69 to 0.81 and 0.67 to 0.74. C5 came out level (0.99 to 1.09,
median 1.01), and P5 was 1.05 to 1.10 slower. A cold check now checks its
first run alone before the pool starts, and the PR tool's first run is
its large root module. A window, which queues `checkJobs()` runs at the
first miss and one more per run after, gained nothing on an edit (C2 0.94
to 1.09, P2 0.98 to 1.01): the app's edited module is the 15th of its 57
runs, so the window still queued most of the runs after it.
the 20261108T072624Z-gate results file.

(c2), in the same PR, wins the cold case back. A check keeps a mark of
its D(first) (`checkFirstKey`), and a first miss that comes before any
hit and finds no mark starts the pool at once, since every run will most
likely miss. After a hit, D at a run's turn is one an earlier check
left, so
the mark of D(first) is all the index the coordinator's idea of
comparing D needs. On CI host F again (cgroup quota 19, 16 jobs),
07:58-08:02 UTC, 5 interleaved rounds, `--max-load 0.3`, load 3.3 to
9.3, 0 of 80 runs loaded, the per-round wall ratio of (c2) to the first
default was 0.86 to 0.91 on C2, 0.92 to 0.95 on P2, 0.99 to 1.05 on C5
(median 1.02) and 0.98 to 1.02 on P5, with CPU 0.71 to 0.73 on C2 and
0.69 to 0.73 on P2. Against (c) alone, P5 took 0.90 to 0.94.
the 20261108T075817Z-gate results file.
On all ten targets on build host C (cgroup quota 20, 16 jobs), 08:50-09:14 UTC,
5 interleaved rounds, `--max-load 0.2`, 1 of 200 runs loaded, though
single rounds spread up to ±43%, follow-up (c) beat the first default on every target but
T1, by median: T2 0.94x, T2M 0.90x, T5 0.90x, C2 0.85x, C5 0.90x, P2
0.90x and P5 0.95x. Its edit checks cost about what one job costs (C2
0.95x of `LSC_CHECK_JOBS=1`, P2 1.04x; the first default 1.11x and 1.16x), and its
cold checks keep the jobs' gain (C5 0.70x, P5 0.79x). T5 failed for
every lsc there, follow-up (c)'s least (1.02x the Rust lsc, which took 13.1 s
there against 19.1 s on run 17's build host B), with each lsc spending about
150 s of CPU under the 20-CPU quota: the lowering's CPU.
the 20261108T084954Z-gate results file.

The check targets on main 7051e14f (Nov 8). This main has the check
cache's cold-path work: the root parsed once, the naming
warnings found once, SHA-256's literal rotations, a
module's files parsed side by side and the inline literal fold. It also has pcheck's check jobs, which are off unless `LSC_CHECK_JOBS` is set.

Both runs were on CI host G (96 CPUs) under a 16-core build-host
reservation, 5 interleaved rounds each, with `--max-load 0.25` and
`--wait-quiet 180`. The Rust lsc and stage 2 were built from that
commit, and stage 2 == stage 3. Medians, wall s (CPU s):

- Run 1, as shipped (08:12-08:20 UTC, load 20 to 34; 1 of 60 runs
  started over the limit): the gate fails on C5 alone. In the last run
  before this work (05177954, 02:26 UTC), C5 was 1.28x and P5 1.10x.
  the 20261108T081241Z-gate results file.
- Run 2, with `LSC_CHECK_JOBS=16` (08:20-08:27 UTC, load 13 to 24; none
  over the limit): every target passes. Jobs take a cold check under
  the Rust lsc, but they cost CPU and some wall time on an edit.
  the 20261108T082002Z-gate results file.

| Target | Rust lsc | run 1, as shipped | ratio | Rust lsc | run 2, 16 jobs | ratio |
| --- | --- | --- | --- | --- | --- | --- |
| C1 app, no-op | 1.36 (1.35) | 0.827 (1.76) | 0.61x | 1.33 (1.32) | 0.822 (1.75) | 0.62x |
| C2 app, edit | 1.34 (1.33) | 0.820 (1.71) | 0.61x | 1.34 (1.33) | 0.944 (2.41) | 0.70x |
| C5 app, cold | 1.35 (1.34) | 1.50 (2.51) | 1.11x, fails | 1.35 (1.34) | 1.12 (3.23) | 0.83x |
| P1 pr.lsc, no-op | 2.08 (2.06) | 1.11 (2.02) | 0.53x | 2.02 (2.01) | 1.12 (1.95) | 0.55x |
| P2 pr.lsc, edit | 2.06 (2.05) | 1.26 (2.13) | 0.61x | 2.03 (2.01) | 1.39 (2.98) | 0.69x |
| P5 pr.lsc, cold | 2.07 (2.06) | 1.87 (2.80) | 0.90x | 2.02 (2.01) | 1.52 (3.05) | 0.75x |

With lsc's check cache wired into `lsc check`: a check keeps
each module's body check in the build cache, as `lsc build` does since
S3a, so a no-op check replays every module and a one-function
edit checks only the edited one again. On build host E (48 CPUs), 5 interleaved
rounds, 20:53-21:00 UTC on Nov 7, main e85bce2d (with S3a, the typer
train's e9e36b5c and one other change) against it with the check cache wired in (395dde04), each
stage 2 built from its own tree, and the Rust lsc built from main; the
edit appends a function to app/model/types.lsc or the PR tool whose
string changes each round. Medians, wall s (CPU s); every check exited
0. The no-op replays all 57 of the app's runs and all 14 of pr.lsc's; the
edit checks one module again. A no-op or an edit check takes about a
third less; a cold check takes about a quarter more, to capture and
store each module's check. A separate write-up has where that time goes and the plan
to cut it.

| Program | Check | Rust lsc | before | after | before -> after, per round vs Rust | load |
| --- | --- | --- | --- | --- | --- | --- |
| app | no-op | 2.73 (2.73) | 3.20 (4.53) | 2.12 (4.11) | 1.17x -> 0.77x | 2.4 to 3.3 |
| app | edit | 2.72 (2.72) | 3.19 (4.54) | 2.11 (4.19) | 1.17x -> 0.78x | 1.7 to 2.3 |
| app | cold | 2.73 (2.72) | 3.17 (4.55) | 3.97 (6.01) | 1.16x -> 1.45x | 1.4 to 1.7 |
| the PR tool | no-op | 3.10 (3.09) | 3.56 (3.90) | 2.46 (3.15) | 1.15x -> 0.79x | 1.2 to 1.5 |
| the PR tool | edit | 3.10 (3.09) | 3.56 (3.89) | 2.63 (3.22) | 1.15x -> 0.85x | 1.2 to 4.4 |
| the PR tool | cold | 3.13 (3.13) | 3.55 (3.89) | 4.48 (5.04) | 1.14x -> 1.34x | 4.4 to 8.3 |

`LSC_CHECK_CACHE=verify` printed what the check with the build cache
off printed, cold, after a function was added (every module misses,
since a new declaration changes D) and after that function's body
changed (56 of the app's 57 runs and 13 of pr.lsc's 14 replayed). build host E's
Rust lsc took about twice what CI host G's took in runs 12 to 16
(2.73 s against 1.28 s on app), so the ratios on CI host G may differ;
the next gate run's check measures them there. An earlier measurement,
at 14:21-14:31 UTC on main with S3a alone (d22373a3), had the app's
no-op at 5.57 s before and 3.38 s after, and its cold check at 5.35 s
and 6.22 s.

Run 17's check (build host B, the check-jobs change's head 162827aa, 06:13-06:31 UTC, in the
gate's rounds, load 1.9 to 6.9): stage 2 with its check jobs on (the
default) and off (`LSC_CHECK_JOBS=1`), against the Rust lsc. Every
check target passes on; off fails C5. The jobs take a cold check from
1.24x to 0.91x on app and from 0.99x to 0.83x on the PR tool; an edit
takes 6 to 7% longer (follow-up (c)). On against off per round: C5
0.69 to 0.78, P5 0.82 to 0.87, C2 1.02 to 1.11, P2 1.06 to 1.10, C1
and P1 0.91 to 1.03. Peak RSS on: app 234 to 266 MiB, the PR tool
209 to 234 (off 206 to 250; the Rust lsc 90 to 100).
the 20261108T061348Z-gate results file.

| Target | Rust lsc, wall s (CPU s) | on, wall s (CPU s) | off, wall s (CPU s) | on / Rust | off / Rust |
| --- | --- | --- | --- | --- | --- |
| C1 app, no-op | 2.86 (2.85) | 2.07 (4.35) | 2.17 (4.40) | 0.73x | 0.76x |
| C2 app, edit | 2.85 (2.83) | 2.35 (5.77) | 2.22 (4.54) | 0.83x | 0.78x |
| C5 app, cold | 2.83 (2.82) | 2.58 (7.35) | 3.50 (6.37) | 0.91x | 1.24x |
| P1 the PR tool, no-op | 4.08 (4.07) | 2.58 (4.00) | 2.59 (3.91) | 0.63x | 0.63x |
| P2 the PR tool, edit | 4.08 (4.07) | 3.05 (5.84) | 2.85 (4.20) | 0.75x | 0.70x |
| P5 the PR tool, cold | 4.07 (4.05) | 3.39 (6.17) | 4.04 (5.46) | 0.83x | 0.99x |

Run 16's check (CI host G, main b9fb0069, 20:28-20:30 UTC, load 3.2 to
5.8, every check exited 0): the medians of the per-round ratios put
stage 2 at 1.20 to 1.22 times the Rust lsc on app and 1.25 to 1.26
times on the PR tool (single rounds 1.20 to 1.27). Stage 2's app
check took 1.55 s, against 2.68 s in run 13; the Rust lsc's took
1.28 s in both. A no-op check still takes stage 2 as long as a cold
one. The 20261107T202832Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.28 (1.28) | 1.55 (1.99) | 1.21x; per round 1.21x |
| app | edit | 1.28 (1.27) | 1.56 (2.00) | 1.22x; per round 1.22x |
| app | cold | 1.28 (1.27) | 1.54 (1.96) | 1.20x; per round 1.20x |
| the PR tool | no-op | 1.46 (1.46) | 1.82 (1.94) | 1.25x; per round 1.26x |
| the PR tool | edit | 1.45 (1.44) | 1.82 (1.93) | 1.26x; per round 1.25x |
| the PR tool | cold | 1.45 (1.45) | 1.83 (1.97) | 1.26x; per round 1.26x |

Run 15's check (CI host G, main 969532b4, 20:04-20:06 UTC, load 35 to
46, every check exited 0): the medians of the per-round ratios put
stage 2 at 1.26 to 1.28 times the Rust lsc on app and 1.27 to 1.29
times on the PR tool (single rounds 1.22 to 1.34). A no-op check
takes stage 2 as long as a cold one (1.88 s against 1.89 s on app),
so `lsc check` gets nothing from S3a's cache yet. The host was loaded:
the Rust lsc took 1.48 s on app, against 1.28 s in run 13.
the 20261107T200355Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.48 (1.47) | 1.88 (2.34) | 1.27x; per round 1.27x |
| app | edit | 1.49 (1.48) | 1.90 (2.36) | 1.28x; per round 1.28x |
| app | cold | 1.50 (1.50) | 1.89 (2.39) | 1.26x; per round 1.26x |
| the PR tool | no-op | 1.66 (1.64) | 2.15 (2.29) | 1.30x; per round 1.29x |
| the PR tool | edit | 1.70 (1.69) | 2.16 (2.29) | 1.27x; per round 1.27x |
| the PR tool | cold | 1.66 (1.66) | 2.05 (2.17) | 1.23x; per round 1.29x |

Run 14's check (CI host G, main 48a9da9a, 19:43-19:45 UTC, load 54 to
85, every check exited 0): the medians of the per-round ratios put
stage 2 at 1.30 to 1.34 times the Rust lsc on app and 1.30 to 1.32
times on the PR tool, against 2.09 and 1.7 in run 13. The load was
high, and the Rust lsc took 1.60 s on app against 1.28 s in run 13,
so these ratios are less sure than run 13's. A no-op check took stage
2 as long as a cold one here too.
the 20261107T194310Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.60 (1.60) | 2.09 (2.62) | 1.31x; per round 1.30x |
| app | edit | 1.60 (1.59) | 2.12 (2.62) | 1.33x; per round 1.34x |
| app | cold | 1.58 (1.57) | 2.11 (2.64) | 1.34x; per round 1.33x |
| the PR tool | no-op | 1.80 (1.80) | 2.34 (2.50) | 1.30x; per round 1.30x |
| the PR tool | edit | 1.81 (1.81) | 2.39 (2.54) | 1.32x; per round 1.31x |
| the PR tool | cold | 1.81 (1.80) | 2.36 (2.55) | 1.30x; per round 1.32x |

Run 13's check (CI host G, main d42a5831, 17:12-17:14 UTC, load 7.3 to
13.9, every check exited 0): stage 2 takes 2.09 times the Rust lsc on
app and 1.7 times on the PR tool. Its app check took 2.68 s
against run 12's 3.11 s, with its CPU down with it (3.10 s against
3.64), while the Rust lsc's stayed at 1.28 s: 14% off, in line with
the builds' 12 to 17% above. The PR tool grew again: the Rust lsc
took 1.36 s on it, against 1.29 in run 12.
the 20261107T171217Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.28 (1.28) | 2.68 (3.10) | 2.09x; per round 2.09x |
| app | edit | 1.29 (1.29) | 2.70 (3.12) | 2.09x; per round 2.09x |
| app | cold | 1.29 (1.29) | 2.70 (3.15) | 2.09x; per round 2.09x |
| the PR tool | no-op | 1.37 (1.36) | 2.32 (2.44) | 1.69x; per round 1.71x |
| the PR tool | edit | 1.36 (1.36) | 2.33 (2.45) | 1.71x; per round 1.72x |
| the PR tool | cold | 1.35 (1.35) | 2.32 (2.43) | 1.72x; per round 1.72x |

Run 12's check (CI host G, main 634dba36, 15:27-15:29 UTC, load 5.1 to
11.7, every check exited 0): the medians put stage 2 at 2.4 to 2.5
times the Rust lsc on app (one round reached 2.65x), and 2.0 to 2.1
times on the PR tool, which has grown since run 10.
the 20261107T152712Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.28 (1.28) | 3.11 (3.64) | 2.43x; per round 2.43x |
| app | edit | 1.28 (1.28) | 3.15 (3.66) | 2.46x; per round 2.46x |
| app | cold | 1.28 (1.27) | 3.15 (3.65) | 2.46x; per round 2.45x |
| the PR tool | no-op | 1.29 (1.28) | 2.64 (2.79) | 2.05x; per round 2.05x |
| the PR tool | edit | 1.29 (1.28) | 2.67 (2.79) | 2.07x; per round 2.05x |
| the PR tool | cold | 1.29 (1.28) | 2.62 (2.74) | 2.03x; per round 2.04x |

Run 11's check (CI host G, the data-items change's head 572922cb with main 23f01148,
11:10-11:13 UTC, load 88 to 188, every check exited 0): stage 2 still
takes 2.2 to 2.7 times the Rust lsc. It ran under even more load than
run 11's gate. The 20261107T111040Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.63 (1.63) | 4.41 (5.37) | 2.71x; per round 2.64x |
| app | edit | 1.64 (1.62) | 4.22 (5.22) | 2.57x; per round 2.59x |
| app | cold | 1.58 (1.57) | 4.22 (5.16) | 2.67x; per round 2.64x |
| the PR tool | no-op | 1.57 (1.50) | 3.20 (3.41) | 2.04x; per round 2.22x |
| the PR tool | edit | 1.46 (1.45) | 3.28 (3.45) | 2.25x; per round 2.22x |
| the PR tool | cold | 1.51 (1.50) | 3.38 (3.64) | 2.24x; per round 2.22x |

Run 10's check (CI host G, main 14e99950, 09:41-09:44 UTC, load 5.5 to
14, every check exited 0): S2a doesn't touch `check`, and stage 2 still
takes 2.3 to 2.7 times the Rust lsc, as in run 9.
the 20261107T094121Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 1.28 (1.28) | 3.43 (4.94) | 2.68x; per round 2.65x |
| app | edit | 1.28 (1.28) | 3.38 (4.61) | 2.64x; per round 2.64x |
| app | cold | 1.29 (1.28) | 3.38 (4.79) | 2.62x; per round 2.66x |
| the PR tool | no-op | 1.08 (1.07) | 2.48 (2.64) | 2.30x; per round 2.30x |
| the PR tool | edit | 1.07 (1.07) | 2.47 (2.63) | 2.31x; per round 2.30x |
| the PR tool | cold | 1.07 (1.06) | 2.47 (2.62) | 2.31x; per round 2.31x |

Run 9's check (CI host C, main 53fe3a75, 02:37-02:41 UTC, load 2.3 to
29, every check exited 0): neither compiler keeps anything for `check`
(both cache folders stayed empty), so a no-op and an edit cost what a
cold check does, and stage 2 takes 2.3 to 2.7 times the Rust lsc.
the 20261107T023736Z-check results file.

| Program | Check | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust |
| --- | --- | --- | --- | --- |
| app | no-op | 2.14 (2.14) | 5.68 (6.97) | 2.65x; per round 2.65x |
| app | edit | 2.15 (2.14) | 5.68 (6.98) | 2.64x; per round 2.64x |
| app | cold | 2.13 (2.13) | 5.66 (6.99) | 2.66x; per round 2.64x |
| the PR tool | no-op | 1.62 (1.61) | 3.68 (3.88) | 2.27x; per round 2.29x |
| the PR tool | edit | 1.61 (1.60) | 3.69 (3.88) | 2.29x; per round 2.28x |
| the PR tool | cold | 1.61 (1.61) | 3.68 (3.88) | 2.29x; per round 2.29x |

### Many programs: `lsc check --each`

Nov 16, PR host A (a sandboxed PR runner, 16 CPUs, load 5 to 18), main d7dd65bb36,
LightScript's tools/*.lsc: 25 programs, 11 of which import one large
shared tool library, each cold run on a fresh cache, each warm run
straight after it. A shell loop
of `lsc check`, one process per file (an older CI pattern, 409 s on
a large project's tools on Nov 14), against one `lsc check --each tools/*.lsc`:

| Command | Wall s |
| --- | --- |
| loop, main's lsc, cold / warm | 79.8 / 74.4 (93.6 / 85.2 at load 105 to 126) |
| loop, the branch's lsc, cold / warm | 80.5 / 74.0 |
| `--each --jobs 1`, `2`, `4`, `8` | 79.6, 42.1, 22.3, 14.7 (twice: 79.3, 43.2, 22.4, 14.8) |
| `--each --jobs 16`, the default here | 8.4, 8.3 |

So one call is 9.6 times faster than the loop. Each of the 11 programs
that import that library checks it again, about 7 s each: the cache key
includes whole-program declaration state (check_cache.lsc, D(first)), so
sharing an imported module alone does not guarantee reuse of its body
check. (Nov 26: the check cache kept nothing for a run whose loop wrote
a warning, such as an unused passed capability or a renamed method; it
now keeps such a run when its warnings stay on its own module's lines,
with every free function's name and signature as a guard. That library's
warnings, its naming, `?:` and held-capability ones, are found after the
loop and never kept a run out: on Nov 26, the landing tool kept 30 of
30 runs warm, about 6.9 s against 13.8 s cold, on main as on a
branch, and the decision tool kept 30 of 30 warm. What one tool's check can't
reuse from another's is D(first), the whole-program key.)

### Edits the gate doesn't cover yet

T2 and T2M edit one function's body in app/model/types.lsc, the 15th
of the 44 modules app links, with 29 after it: a
string, and a statement that moves ids. The everyday edits below are
not timed yet. Each makes stage 2's per-module caches (S2a, S3a) miss
for the modules compiled after the edited one, until the steps after
R-day in the design ("Edits that still make the modules after
the edited one miss"):

1. a function added or removed (function indices move);
2. a type that no module before the edited one used (type ids move);
3. a changed signature or declaration that other modules read, such as
   a field added to a struct in app/model/types.lsc;
4. a file added or removed, or an import that changes the order the
   modules are linked in, since each module's ids start after the
   slots of the ones before it. This one is not in the design's
   list, and none of its steps after R-day plans a fix for it yet;
5. an edit that moves the edited module's slot across a multiple of
   2048 node ids or lines: 1 step of its slot in 8 for a module under
   2048 nodes, since each slot is a whole number of 2048s (a design
   decision). Before that alignment, every step did (S2a's measurements); the gate timed one such crossing a
   run, T2M's third round (run 10's round 3, 1.50x), which no longer
   crosses one;
6. a block function's body or a field default changed, or a call of a
   block function added or removed.

### Earlier runs (Nov 5 and 6)

**Nov 6 2026, `--jobs 16`, main c22eb84d (with lsc's build
cache; its runtime units in parallel; and its unit cache),
on CI host I: stage 2 passes T1 (0.70x the Rust lsc), fails T2 (1.46x and
2.04x by the medians in runs 7 and 8, 1.93x per round over their 12
rounds) and is slightly behind on T5: 1.30x and 0.98x by the medians,
a fail by the gate's rule in run 7 and a pass in run 8, but behind per
round in both (1.03x and 1.10x; 1.04x over both), as in every run on
Nov 6 (finding 3), so not a pass yet.** Both runs were loaded (load 12
to 104). What each change did, measured against the main before it
where one could be:

1. lsc's build cache: T1 from 17.4x to 1.08x (runs 3 and 4,
   CI host A, with the same Rust lsc).
2. Its runtime units in parallel, with the 20 other merges from
   5799d306 to e48c4a0c: stage 2's build of app from 28.8 s to 23.2 s
   and its units phase from 10.0 s to 6.1 s (run 6's phase split,
   CI host I); in run 6's rounds, T2 from 2.75x to 2.32x and T5 from 1.26x
   to 1.10x, against 5799d306's stage 2 in a stand-in form.
3. The unit cache: T2 from 2.28x to 1.93x per round (runs 7 and
   8, against stage 2 of its parent 4217bc85 in the same rounds), and
   T5 the same (1.01x and 1.04x), since a cold build has nothing to
   reuse. The check's edit builds hit the cache (`units cache hit`,
   below).

S2a, lsc's lowering cache (compiler/lsc/lower_cache.lsc;
a design decision), keeps each
module's lowering beside the executables, so an edit build lowers again
only the modules whose key changed. `LSC_BUILD_CACHE_LOG=1` prints one
line per module, `lowering cache hit <module>` or `lowering cache miss
<module>`. `LSC_LOWER_CACHE=off` builds without it, and also skips the
lookup and store of the executable; `LSC_LOWER_CACHE=verify` skips the
executable's lookup, lowers every module again too, and fails the build
where a kept module differs, naming it, or where it compared fewer
modules than the cache kept; any other value is refused. A run's key holds
the nodes its functions reach and a module's runs are cut at its files, so an
edit to one file of a module keeps its other files' runs; `LSC_LOWER_KEY=slot`
keys each run by its module's whole slot again, as before (`reach`, or
nothing, is the default; any other value is refused). lsc-release's
stages, and so the release bot's, build with `LSC_BUILD_CACHE=off`;
N12's fixed-point builds use lsc's plain command line, which reads no
cache. A hit is built to give a fresh build's bytes, so your own builds
may use the cache; set `LSC_BUILD_CACHE=off` to build with none.

`LSC_REFUSAL_SCANS` picks how a build runs its camera, GPU and keychain
refusal scans (compiler/lsc/refusals.lsc, `refusalScansMode`).
`fast`, or nothing, is the default: each struct's instances come from an
index of the types by name, and the keychain scan walks the functions only
where the check resolved a keychain call. `old` runs the scans as they were
before: every struct reads every type, and every function is walked.
`verify` runs both and fails the build, with a diagnostic naming both
answers, where they differ in any of null or not, line, col, message or code. All
three give the same answers; any other value is refused. It reaches every
build and check that runs the scans (native, node, page, callable, bare
metal, `lsc caps --target node`, `lsc check` for node and dom, and `lsc fix
--fmt`'s test of whether a build may refuse); only the internal library
check of `lsc fix`'s widening step stays on `fast`.

Under `old` or `verify`, a build skips the build cache's executable lookup and the run
cache, as the lowering cache's kill switches do, since a kept executable or run skips the
scans; `fast` keys and keeps as before.

`LSC_BUILD_CACHE_READ=<dir>` adds a read layer: a second build cache,
laid out as `lsc/build/` is, that every lookup (executables, units,
checks, lowering, links, encoding, source trees; not the import memo or
the link's hidden-module trees) reads after a miss in your own,
and that nothing ever writes; stores and the prune stay in your own
cache. It is used only where you cannot write to it: `<dir>`'s real path
and every folder above it are another user's with no group or other
write (or sticky, as /tmp is), and so is each file it serves. Otherwise
lsc prints one line, `lsc: LSC_BUILD_CACHE_READ=<dir> is not used:
<why>`, and builds without it. An entry there is checked as one of yours
is, by its meta file's version, size and modification time (not the
inode, as such a layer is a copy), so whatever copies a cache into a
layer must keep its files' times (`cp -p`). A bad entry is a miss. It
must copy the lowering cache's G markers (meta version
`lsc2-lower-g-marker 1`) with its runs: a build after a closure hit
looks up its G's marker, in your cache and then the layer, and where
neither holds one it lowers every run afresh without looking the runs up
(`LSC_LOWER_TAINTED_KEYS`), so a layer with runs but no markers loses
such a build its hits. It is
for CI runs that start with an empty home: a downstream CI's pull runs read
the cache its tip runs publish, root-owned, instead of copying up to
8 GiB into each run's home.

`LSC_RUN_CACHE_READ=<dir>` adds the same read-only layer for `lsc/run/`, read
by `lsc run` and `lsc test` after the private cache misses: each entry folder
(`<key>`), meta file (`<key>.<name>.meta`) and executable (`<key>/<name>`) must be
another user's with no symlinks and no group or other write, and each
executable must have neither setuid nor setgid bits and be executable by
others (`0o001`). Refused layer entries are logged with their path and reason
under `LSC_RUN_CACHE_LOG=1` and are quiet by default. Matching binaries run
directly from the layer with no copy, lock, lease, mtime touch or prune inside
it; keep each published snapshot directory in place until no live run that
opened it can still read it (if a layer binary vanishes anyway, `lsc run` and
`lsc test` rebuild it once). `LSC_RUN_CACHE=off` and `lsc run --os-sandbox`
ignore it.

`LSC_BUILD_CACHE_KEY_DUMP=<folder>` writes each build's key bytes, and the
build keys `lsc run` works out, to `<folder>/<key>.key` (mode 0600, new
files only). Diff two builds' files (`strings`, `diff`) to see which
field kept them apart. Unset, or a folder that isn't there, writes
nothing and says nothing: lsc never makes the folder, so make it yourself
at mode 0700 (`mkdir -m 700`). A dump holds the program's source text
and whatever a `--stamp` holds, so treat it as the source is treated:
never attach it to mail or a PR as is; quote the differing fields.

Before lsc's build cache, on main 3f963a17, stage 2 failed all three (T1 17.4x).
The Rust lsc moved since Nov 5 too: a change that reached main just after
the Nov 5 run's 1ebee26c gives `lsc build` a build cache and a split
link that keeps each part, so on app its no-op went from 48.7 s (build host D,
Nov 5) to 1.0 to 1.6 s and its edit from 48.1 s to 7.4 s (CI host A).
The literal-shifts change was not on main on Nov 6, so no run that day
includes it (run 9 does).

Run 7, the verdict: main c22eb84d, the unit cache's merge, on CI host I under a
16-core build-host reservation pinned with `--strict-hosts`, `--jobs
16`, 12:16-12:50 UTC, 5 interleaved rounds, load 30 to 104, 51 of 60
runs over 32. The Rust lsc, stage 1 and stage 2 came from c22eb84d, and
a fourth compiler, stage 2 of its parent 4217bc85, from 4217bc85's own
checkout with the same Rust lsc, since the unit cache changes only compiler/lsc
and tests (stage 2 == stage 3, byte for byte, for both). Stage 2 passes
T1 and fails T2 and T5.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | 4217bc85's stage 2, wall s (CPU s) | its / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
| --- | --- | --- | --- | --- | --- | --- | --- |
| T1 no-op | 2.9 (2.9) | 2.1 (4.7) | 0.70x; per round 0.68x | 1.9 (5.2) | 0.63x; per round 0.67x | 1.1 (2.5) | 0.39x; per round 0.39x |
| T2 edit | 18.4 (18.4) | 27.0 (70.3) | 1.46x; per round 1.46x | 39.5 (105.1) | 2.14x; per round 2.19x | 19.9 (61.3) | 1.08x; per round 1.08x |
| T5 cold | 27.6 (182.9) | 35.8 (93.7) | 1.30x; per round 1.03x | 37.4 (98.9) | 1.35x; per round 1.08x | 21.2 (70.6) | 0.77x; per round 0.77x |

Run 8, right after it with the same binaries but no stage 1, T2 and T5
only, 12:51-13:23 UTC, 7 interleaved rounds, load 12 to 94, 22 of 42
runs over 32. Stage 2 fails T2 and passes T5. The Rust lsc's edit took
10.4 to 14.2 s in all but its first round here, against 13.5 to 18.7 s
in run 7's later rounds, which is why run 7's T2 ratio is lower.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | 4217bc85's stage 2, wall s (CPU s) | its / Rust |
| --- | --- | --- | --- | --- | --- |
| T2 edit | 11.4 (11.3) | 23.2 (59.6) | 2.04x; per round 2.04x | 27.1 (81.2) | 2.38x; per round 2.38x |
| T5 cold | 27.5 (172.5) | 26.9 (86.9) | 0.98x; per round 1.10x | 27.5 (80.9) | 1.00x; per round 0.95x |

Over both runs' 12 rounds, the median per-round ratio is 1.93x on T2
and 1.04x on T5 for stage 2, and 2.28x and 1.01x for 4217bc85's.

T2's edit build hits the unit cache. `lsc build --timings` still prints
only the total, so the check is the unit cache's log
(`LSC_BUILD_CACHE_LOG=1`), on a copy of run 7's migrated app, each
binary from an empty cache, at load 79 to 89. c22eb84d's stage 2 took
45.1 s cold (`units cache miss`, then a 427 KB store), 37.0 s after a
function was appended to app/model/types.lsc and 35.8 s after its
string changed (`units cache hit`, read in 33 and 32 ms), and
2.4 s for a no-op (`cache hit`). 4217bc85's took 44.9 s, 44.4 s and
46.4 s, and 2.4 s. So the cache saves about 8 s of 45 here, and an edit
still spends the rest compiling the whole program (typecheck, lower,
parse and encode; finding 4). In the gate's own rounds, which log no
cache lines, stage 2's T2 median is 3.7 to 8.8 s under its T5 (27.0 s
against 35.8 s, 23.2 s against 26.9 s), while 4217bc85's is level with
its T5 (39.5 s against 37.4 s, 27.1 s against 27.5 s). Every build
also spends 2.0 to 2.4 s before it compiles or copies: 1.6 to 1.9 s
reading the app's sources (the log's `cache load`, which cold builds log
too) and 0.4 s on the cache key, most of the no-op.

S3a, lsc's check cache (a design decision): lsc keeps
each module's body check in the build cache, keyed by what the body
checks read from the rest of the program and by the module's own
source, so an edit build checks only the edited module again.
`LSC_CHECK_CACHE=off` turns it off, with the executable cache;
`LSC_CHECK_CACHE=verify` checks every module afresh as well and fails
the build, naming the module, where a kept check differs, or where a
run checked again with three more types differs from its delta
replayed through the remap of type ids that parallel checking needs
(a design decision). On build host E,
`--jobs 16`, 5 interleaved rounds each, S0's stage 2 (de494adb) against
S3a's, each against the Rust lsc 2af9872f: T2 (a string changed) from
12.45 s to 10.32 s by the median, 1.27x to 0.90x per round (load 12 to
51), and T2M (a function with r+1 locals added in round r) from 12.75 s
to 10.04 s, 1.27x to 0.98x (load 22 to 48). Each T2 round and four
T2M rounds of five re-checked only the app's model module (56 hits, 1
miss). In the fifth, the new function took model's nodes past a slot
step, so the 29 later modules' node ids moved and all 57 missed
(19.06 s): the modules before model too, since the typer's tables that
D(first) holds keep some node ids as they are, and the copies past the
last slot moved.

`lsc build` with LSC_BUILD_CACHE=off logs no check-cache line, so its
absence there is not a fault.

S3b, lsc's parallel body check (a design decision): the
runs that miss S3a's cache are checked as jobs and merged in run order,
on by default from the check-jobs change; its counts and its gate run are under "check"
above.

lsc's encode cache (compiler/lsc/encode_cache.lsc and
compiler/codegen/keep_x86.lsc; a design decision)
keeps each x86_64 unit's encoded bytes, a function or a checked entry
with its body, so an edit build encodes only the units whose ops
changed and splices in the rest. The key is the sha256 of the unit's
ops, with every function, op label, data item, string, marker site and
location a call passes named by its slot (its first appearance in the
unit), so an edit that renumbers them, as T2M does, still keeps every
later unit. A splice writes this build's sites and locations into the
kept bytes and rebases its labels. One pack per program sits in the build
cache beside the executables; a program's first build, which finds no
pack of its own, reads the pack its family entry names, the largest stored
(`encodeFamilyTakes`), of programs built with the same identity, target
and register allocator, and
keeps the units they share (`LSC_ENCODE_SEED=off` turns off only this
seed); a build's pack, its own or the seed, is read while the encoder's start is
made and stored while the executable links, and the link phase waits
for that store. `LSC_BUILD_CACHE_LOG=1` prints `encode cache: kept <H>
of <U> units and checked <C>, read <bytes> bytes[ from another
program's pack (seeded)] in <ms> ms; pack of
<n> units, <bytes> bytes, stored in <ms> ms` (or `pack unchanged in
<ms> ms`), where the read bytes are the pack file's size. Under `on`, the default,
one kept unit in 32 is encoded again and compared; a difference makes
that build encode every unit afresh, keep none of the pack, warn on
stderr ("lsc2's encode cache kept ... unit(s) whose code differs") and
record `encode_differed` in the timings log (docs/timings-log.md).
`LSC_ENCODE_CACHE=verify` encodes every unit again, skips the
executable's lookup and the run cache, prints `encode cache verify:
<N> kept units match, of <U> keyed`, and fails the build where a kept
unit differs; `off` encodes everything and keeps nothing, but still
takes a kept executable, since its bytes are the same; any other value
is refused. arm64 encodes every unit for now. A PR that changes codegen,
an encoder or assembler, or an `asm` block shows its effect on lsc's own
`encode` time (`--timings`), main's and the PR's, serial, with the cache
on and off, with each side's stage 2 (lsc built by its own stage 1), and
for arm64 where it changes that encoder:
a design decision on the regalloc build gate
has the commands. The edit-and-verify bench builds
under `verify` and needs a nonzero count on x86_64 Linux. On PR host C
(AMD EPYC 9845, a plain reservation of 16 cores, load 2.5 to 3.8),
main 35627da6 against the encode-cache compiler, 8 interleaved rounds of app:
T2 from 1.515 s to 1.420 s by the median and T2M from 1.490 s to
1.410 s, each faster in 8 of 8 rounds, with T2's encode phase from 209
to 106 ms; each edit build encoded one unit again besides the sample's
190 to 355 of 8,722. A clean build was 90 ms slower (3.640 s to 3.730
s), its encode phase 110 ms longer for keying and recording every unit;
the key's cost is most of what an edit build's encode phase still
takes. The pack was 17.3 MB, read in about 13 ms and stored in about 29.

Run 6, before the unit cache: main e48c4a0c, 21 PR merges after 5799d306 and
with the parallel runtime units, on CI host I (two Xeon Silver 4216, 64 CPUs, 62 GB), under a
build-host reservation of 16 cores, `--jobs 16`, 10:50-11:17 UTC, 5
interleaved rounds, load 13 to 131 (1-minute), 19 of 60 runs over 32.
The Rust lsc, stage 1 and stage 2 came from that one commit (stage 2 ==
stage 3, byte for byte). Stage 2 fails T2 and T5; stage 1 passes T1 and
T5. CI host I's cores are slower than CI host A's (one Xeon Platinum 8375C,
64 CPUs), and they cost stage 2 more than the Rust lsc: stage 2 spends
about twice its CI host A CPU on T5 (82 s, against 37 to 40 s in runs 1
to 4), while the Rust lsc's (136.5 s) is within its CI host A range (88
to 177 s). So neither run 6's times nor its ratios compare like for
like with runs 1 to 5.

| Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
| --- | --- | --- | --- | --- | --- |
| T1 no-op | 2.0 (2.0) | 1.6 (4.3) | 0.82x; per round 0.76x | 1.1 (2.5) | 0.56x; per round 0.54x |
| T2 edit | 10.7 (10.7) | 24.9 (76.0) | 2.32x; per round 2.15x | 19.9 (73.6) | 1.85x; per round 1.58x |
| T5 cold | 22.3 (136.5) | 24.5 (82.0) | 1.10x; per round 1.13x | 16.7 (65.0) | 0.75x; per round 0.76x |

Right after it (11:17-11:21 UTC, load 9 to 30), lsc's own form with
`--timings` on run 6's migrated app, 3 interleaved runs each from an
empty cache, gives the same-host before and after: main 5799d306's
stage 2, in its own checkout, took 28.8 s (user 68.4 s): units 10.0 s,
typecheck 7.0, lower 6.2, parse 2.6, encode 1.3. Main e48c4a0c's took
23.2 s (user 78.8 s): typecheck 6.3 s, lower 6.2, units 6.1, parse 2.4,
encode 1.1. So units fell 39% and the build 19%, for 15% more CPU; units,
typecheck and lower are now about a quarter of the time each. Stage 1
of e48c4a0c took 19.8 s: lower 7.4 s, typecheck 4.4, units 4.2, encode
1.8, parse 1.5. Run 6's JSON also lists a fourth compiler,
`stage2-5799d306`: the harness ran that binary in lsc's own form, in
e48c4a0c's checkout, since outside its checkout its `--help` could not
read its docs, so it compiled e48c4a0c's lib/ and runtime/ with no
build cache. Its T1 (29.7 s) is a full build and means nothing; its T2
and T5 took 29.5 s and 28.2 s (2.75x and 1.26x the Rust lsc; per round
2.66x and 1.28x), against stage 2's 24.9 s and 24.5 s.

Runs 1 to 5, before the parallel runtime units, were on CI host A (64 CPUs; the JSON names
it by its EC2 hostname), under a build-host reservation of
16 cores, `--jobs 16`, so the Rust lsc ran at its default of up to 16
clang per link. Each stage 1 and stage 2 came from one commit with its
Rust lsc (stage 2 == stage 3, byte for byte). Medians, with the median
of the per-round ratios:

1. Main 5799d306 (with lsc's build cache, two other changes and the heap chunks),
   09:57-10:10 UTC, 5 interleaved rounds, load 13 to 133 (1-minute), 30
   of 45 runs over 32. By the medians stage 2 passes T1 and T5 and fails
   T2 (per round, T5 is 1.01x); stage 1 passes T1 and T5.

   | Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
   | --- | --- | --- | --- | --- | --- |
   | T1 no-op | 1.6 (1.2) | 1.3 (2.4) | 0.82x; per round 0.77x | 0.8 (2.0) | 0.48x; per round 0.48x |
   | T2 edit | 7.4 (7.2) | 17.0 (37.8) | 2.32x; per round 2.31x | 11.5 (40.9) | 1.56x; per round 1.55x |
   | T5 cold | 21.2 (118.8) | 18.2 (37.4) | 0.86x; per round 1.01x | 11.5 (41.3) | 0.54x; per round 0.55x |

2. The same binaries, T1 and T5 only, 10:10-10:20 UTC, 7 interleaved
   rounds, load 16 to 100, 20 of 42 runs over 32. Stage 2 passes T1
   and fails T5.

   | Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
   | --- | --- | --- | --- | --- | --- |
   | T1 no-op | 1.4 (1.2) | 1.0 (2.4) | 0.77x; per round 0.75x | 0.6 (1.4) | 0.46x; per round 0.43x |
   | T5 cold | 17.4 (106.9) | 18.3 (40.0) | 1.05x; per round 1.13x | 12.0 (43.7) | 0.69x; per round 0.74x |

3. Main 3f963a17, before lsc's build cache, 08:25-08:39 UTC, 5 interleaved rounds,
   load 17 to 70, 16 of 45 runs over 32. Stage 2 fails all three;
   stage 1 passes T5 only.

   | Target | Rust lsc, wall s (CPU s) | stage 2, wall s (CPU s) | stage 2 / Rust | stage 1, wall s (CPU s) | stage 1 / Rust |
   | --- | --- | --- | --- | --- | --- |
   | T1 no-op | 1.0 (1.0) | 17.7 (40.0) | 17.4x; per round 17.4x | 13.9 (59.8) | 13.7x; per round 13.7x |
   | T2 edit | 7.5 (7.5) | 21.3 (43.0) | 2.83x; per round 2.33x | 14.1 (65.2) | 1.87x; per round 1.71x |
   | T5 cold | 15.5 (90.2) | 18.5 (39.3) | 1.19x; per round 1.18x | 13.4 (55.0) | 0.86x; per round 0.86x |

4. lsc's build cache alone on that main (its head 8678a1f6, whose only change from
   3f963a17 is lsc's build cache, with the same Rust lsc binary),
   08:46-08:57 UTC, 5 interleaved rounds, load 7 to 58, 7 of 45 runs
   over 32: stage 2 T1 1.08x (1.2 s against 1.1 s; per round 0.98x), T2
   2.26x (16.7 s against 7.4 s; per round 2.32x), T5 1.16x (17.1 s
   against 14.7 s; per round 1.16x). Right after it, with the host quiet
   (load 3.3), 5 more interleaved no-op builds from each warm cache:
   stage 2 0.89 s (0.87 to 0.91; CPU 2.1 s) against the Rust lsc's
   0.96 s (0.95 to 0.97; CPU 0.92 s), 0.93x.
5. Both stage 2s of runs 3 and 4 and stage 1 of run 4 in one interleaved
   run, 08:59-09:18 UTC, load 5 to 146 (50 of 60 runs over 32), too
   loaded to rest a verdict on: stage 2 of 3f963a17 13.3x / 2.03x /
   1.17x the Rust lsc on T1 / T2 / T5, with the build cache 0.75x / 1.70x / 1.18x,
   and stage 1 with it 0.84x / 1.46x / 1.11x.

JSON (the results files, all Nov 6, by start time): run 3
20261106T082521Z-gate, run 4 -084619Z, run 5 -085900Z, run 1 -095705Z,
run 2 -101053Z, run 6 20261106T105052Z-gate, run 7 20261106T121553Z-gate
and run 8 20261106T125135Z-gate. Run 3's records its commit as
12a2ab0b+4ae68f76: main 12a2ab0b did not build compiler/lsc, so
it carried the fix, and its code is main 3f963a17's. Run 4's label
names 8678a1f6, the build cache's head.

What this says:
1. **With the build cache, T1 passes on 5799d306, e48c4a0c and c22eb84d; on
   5799d306 the margin comes mostly from the Rust lsc's slower no-op
   there (cause unknown).** The Rust lsc's no-op copies its kept
   executable, which stage 2 could not match while it compiled
   everything (17.7 s on 3f963a17). With the build cache its no-op is a copy too:
   1.0 to 1.3 s on main 5799d306, 0.82x and 0.77x the Rust lsc. In the
   A/B on 3f963a17 (run 4) it was level, 1.08x by the medians (a FAIL)
   and 0.98x per round, and stage 2's no-op did not change from there
   to 5799d306 (CPU 2.3 s and 2.4 s). The Rust lsc's did: its no-op
   took 1.4 to 1.6 s (CPU 1.2 s) on 5799d306, against 1.0 to 1.1 s (CPU
   1.0 s) on 3f963a17, another Rust binary; the cause was not looked
   into. Stage 2 spends about twice the Rust lsc's CPU on it (2.4 s
   against 1.2 s, across threads), so a loaded host still sways it. On
   e48c4a0c (run 6, CI host I) it took 1.6 s (CPU 4.3 s) against the Rust
   lsc's 2.0 s (CPU 2.0 s), and on c22eb84d (run 7) 2.1 s (CPU 4.7 s)
   against 2.9 s (CPU 2.9 s). Most of stage 2's no-op is reading the app's
   sources and keying the build cache (2.0 to 2.4 s at load 79 to 89,
   the cache check above), so that is T1's lever.
2. **T2 is the widest gap, and needs an incremental build.** The Rust
   lsc's edit recompiles one of its clang parts (7.4 s, CPU equal to
   wall), while stage 2 compiles the whole program (17.0 s). Without
   units (37% of its time, item 4) it would take about 11 s, still
   about 1.5x, so the unit cache is not enough on its own: T2 also
   needs typecheck and lowering per changed module (separate
   compilation), or both about twice as fast. The parallel runtime units did not change
   that: on e48c4a0c (run 6, CI host I) T2 is 2.32x (24.9 s against 10.7 s),
   and without units (6.1 s of 23.2 s there) it would still be about
   1.7x. With the units cached, on c22eb84d T2 is 1.46x and 2.04x by
   the medians in runs 7 and 8 (1.93x per round, against 2.28x for its
   parent), and the edit build hits the cache, so what is left is
   typecheck and lowering, which still run on the whole program; T2
   needs them per changed module. The first edit of each run appends
   the function, and the Rust lsc then recompiles many parts (13.6 to
   37.6 s, CPU 87 to 188 s, on CI host A; 47.6 s, CPU 246 s, on CI host I at
   load 116); later edits replace its string and recompile one, so the
   medians are the later kind.
3. **T5 is slightly behind per round in every run, so not a pass yet.
   The parallel runtime units narrowed it; the unit cache does not touch it.** Stage 2's median took
   17.1 to 18.5 s in runs 1 to 4; the Rust lsc's 14.7 to 21.2 s, and
   its CPU varies as much (88 to 177 s a build). By the medians of runs
   3, 4, 1 and 2, stage 2 took 1.19x, 1.16x, 0.86x and 1.05x; per round,
   1.18x, 1.16x, 1.01x and 1.13x, all above 1. Run 1's 0.86x comes from
   loaded rounds that pulled the Rust lsc's median up (its fastest round
   took 14.8 s). With the parallel runtime units (run 6, CI host I), stage 2 took 1.10x by the
   medians and 1.13x per round (24.5 s against 22.3 s), where 5799d306's
   stage 2 took 1.26x in the same rounds (in the form run 6 describes).
   Between the two mains, units went from 10.0 s to 6.1 s on CI host I, so
   units, typecheck and lower are now about even (6.1, 6.3 and 6.2 s).
   What is left: those two phases; literal shifts (about 1.7 s
   off the app's build, not on main on Nov 6; run 9 has it); and faster code from lsc's own code
   generator (the register allocator), since stage 1, compiled by the
   Rust lsc's clang, passes T5 at 0.54x to 0.77x in runs 1, 2, 6 and 7.
   On c22eb84d (runs 7 and 8, CI host I, loaded) stage 2 took 1.30x and
   0.98x by the medians and 1.03x and 1.10x per round (1.04x over both),
   and 4217bc85's stage 2, before the unit cache, 1.35x and 1.00x (1.01x). Run 8's
   0.98x is run 1's 0.86x again: the Rust lsc's loaded rounds (47.7 s
   and 36.4 s) pulled its median up, while its fastest round took
   20.6 s against stage 2's 25.4 s.
4. **Where stage 2's time goes** (main 5799d306, lsc's own form with
   `--timings`, since `lsc build --timings` prints only the total,
   on run 1's migrated app; 3 runs, load 25 to 42; each
   phase's median): units 6.4 s, typecheck 4.4 s, lower 3.5 s, parse
   1.4 s, encode 1.0 s, link 0.2 s, instantiate and bind 0.4 s; wall
   17.2 s, user 40.6 s. Units is 37% of the time, typecheck 26%, lower
   20%. These are T2 and T5: every build that compiles. Stage 1 in the
   same runs: units 3.3 s, lower 3.1 s, typecheck 2.8 s, encode 1.1 s,
   parse 0.8 s; wall 11.9 s, user 41.0 s. On 3f963a17 (load 25 to 50)
   stage 2's split was units 8.6 s, typecheck 5.7 s, lower 4.4 s, parse
   1.8 s, encode 1.0 s; wall 22.7 s. Run 6 has the split on CI host I, before
   and after the parallel runtime units.
5. **The host sways lsc more than the Rust lsc.** lsc starts a worker
   per CPU (64 on CI host A and CI host I), while the Rust lsc runs at most 16
   clang. On 3f963a17, stage 2 at `LSC_CPU_WORKERS=16`, interleaved with
   the phase runs there, took 16.4 s against 16.6 s in the quietest
   round, but 2.5 to 5.3 s longer in the two loaded ones. So on a loaded
   16-core machine stage 2 could be somewhat slower than on CI host A,
   which would tip T5 further. CI host I, two slower sockets, costs stage 2
   about twice its CI host A CPU but not the Rust lsc (run 6), and there
   T5 took 1.10x in run 6 and 1.30x and 0.98x in runs 7 and 8, as the
   load changed.
6. Main's lsc does not build the pinned app after `lsc migrate` alone
   since `net.connect` came to take a `Port`, and app passes an `int`
   field at two calls, which `lsc fix` cannot prove is in 0..65535. The
   harness now makes those two edits when migrate fails without them
   (the build-speed harness's "Pinned inputs" notes); the JSON records them.
   Since a later change (Nov 7) it makes three more, for the random draws
   (above, "Two things in the harness changed").

**Nov 5 2026: a pass at `--jobs 6` (main 1ebee26c) and a fail at `--jobs
16` (main 774c9373, about 15 speed PRs earlier); the Rust lsc had no
build cache.** At main 1ebee26c (build host D, 22:07-22:32 UTC, `--jobs
6`, the job count the reservation gave, load 20 to 69), stage 2 took 0.67x /
0.66x / 0.78x the Rust lsc's median wall time on T1 / T2 / T5 (per round
0.77x / 0.75x / 0.76x), stage 1 0.30x / 0.22x / 0.32x; the Rust lsc
took 48.7 s / 48.1 s / 37.6 s (CPU 188.8 / 181.6 / 141.9 s) and stage 2
32.8 s / 31.8 s / 29.5 s (the 20261105T220727Z-gate results file).
At main 774c9373 (build host C, 20:12-20:48 UTC, `--jobs 16`, load 13 to 148)
it failed on all three: stage 2 2.30x / 2.44x / 2.15x, stage 1 1.47x /
1.22x / 1.52x (the 20261105T201230Z-gate results file).
The two runs differ in main, host and `--jobs`, so they do not compare
with each other; `--jobs` caps only the Rust lsc's clang, so a pass at 6
was never a pass at 16. None of these ratios compare with Nov 6's:
the Rust lsc then compiled the whole program on every build. Stage 2's
phases at 1ebee26c (build host D, load 16 to 23): units 9.9 s, lower 7.0 s,
typecheck 6.1 s, parse 2.9 s, encode 2.2 s; wall 29.2 s.

The harness rewrites the pinned app for the lsc it measures before it
measures, in the Go comparison too: from one change, `lsc fix`; from a later one,
`lsc migrate --from` the pinned commit's time; and now the hand edits
above. So lsc's numbers are not like for like with the Nov 4 JSON in
the harness's results folder, and each run builds the app its own main
reads.

## Takeaways

Wall time of one build, median of 3 runs:

| Build | hello | bench |
|---|---|---|
| `go build`, a new main package, std cached | 307 ms | 362 ms |
| `go build`, empty GOCACHE (std compiled too) | 4,498 ms | 4,625 ms |
| `lsc build`, -O2, unit cache warm (today's default) | 781 ms (2.5x Go) | 1,926 ms (5.3x Go) |
| `lsc build --opt-level 0` (the `--opt-level` change) | 394 ms (1.3x Go) | 742 ms (2.0x Go) |
| `lsc build`, -O2, unit cache empty | 1,411 ms | 2,557 ms |
| `lsc`, straight to an x86_64 binary, no cache | 13 ms (0.04x Go) | 1,447 ms (4.0x Go) |

1. The gap.
   1. After an edit, `lsc build` takes 2.5 to 5.3 times as long as
      `go build`. At -O0 it takes 1.3 to 2.0 times as long.
   2. On lib/jsonpath/tests (12,258 lines with its packages, no Go port):
      the Rust lsc -O2 25.2 s, the Rust lsc -O0 10.5 s, lsc 3.3 s.
   3. Lines per second:
      1. Go's compiler on go/types: 9,400 on one thread, 20,600 with
         `-c=64`.
      2. lsc: 2,900 on its own source, 3,700 on jsonpath.
      3. lsc at -O2: 450 on compiler/lsc, 490 on jsonpath.
2. Run time, bench over 10 MiB of JSON lines: Go 817 ms; the Rust lsc -O2 1,116
   ms; the Rust lsc -O0 5,721 ms; lsc 6,165 ms.
   1. lsc's backend keeps each value in its own stack slot, with no
      register allocator (compiler/codegen/target_x86_64.lsc, line 4).
   2. lsc built by lsc compiles lsc in 57.5 s. lsc built by the Rust lsc -O2
      does it in 21.2 s. Once the Rust lsc freezes, lsc gets 2.7 times slower
      unless its backend improves.
3. The levers with a measured saving, ordered by their saving on
   jsonpath. Lever 4 was measured on bench only. Each saving is the
   difference between two measured builds.
   Each "agent time" is an estimate: the time an Opus agent takes from a
   claim to a merged pull request. compiler/lsc's baseline is the `--opt-level`
   branch's lsc at -O2, 135.7 s (section 1.2).
   1. lsc's own backend in place of the Rust lsc and clang.
      1. It saves 114.5 s on the compiler/lsc build (135.7 s to 21.2 s),
         21.9 s on jsonpath and 768 ms on hello.
      2. These savings use an lsc built by the Rust lsc -O2. Once the Rust lsc freezes,
         lsc builds itself, and that lsc takes 57.5 s on compiler/lsc
         (takeaway 2.2). Until a register allocator lands, the saving on
         compiler/lsc is then 78.2 s (87.9 s against main's 145.4 s).
      3. jsonpath and hello with a self-built lsc are not measured.
      4. The cost: its code runs 4.5 to 5.5 times slower than lsc -O2's
         on jsonpath and bench (section 4.1, item 1). The program
         tests/catalog/diagnostics-api does not compile (`stdio.input`).
      5. The work: lsc exists (N12 on x86_64, Oct 13). A register
         allocator is the main missing part. Go's is 3,623 lines
         (cmd/compile/internal/ssa/regalloc.go). Agent time: about 2
         weeks.
   2. `-O0` in place of `-O2`.
      1. It saves 14.8 s on jsonpath, 11.8 s on compiler/lsc (135.7 s to
         123.9 s, one run each), 6.2 s on diagnostics-api, 1.2 s on bench
         and 0.39 s on hello.
      2. The cost: the code runs 4.3 to 5.1 times slower on bench and
         jsonpath, and 2.9 times slower on the json tests. The jsonpath
         tests built at -O0 are killed with the default stack; they pass
         with `--stack 256_mib`.
      3. The work: the change merged on Nov 4 adds `--opt-level`. A default
         of 0 for `lsc run` and tests is then one choice. Agent time:
         about 3 hours.
   3. ThinLTO in 16 parts for IR under 8 MiB.
      1. It saves 14.5 s of clang on jsonpath (18.9 s to 4.4 s), with the
         same run time (534 against 535 ms). On lib/json/tests it saves
         1.5 s (2.6 s to 1.1 s).
      2. The cost: 12% more CPU time on jsonpath (20.9 s against 18.7 s),
         spread over 8 cores.
      3. The work: one constant, `SPLIT_BYTES` in src/lib.rs. The parts
         path exists, and tests/link_parts.rs tests it. Agent time: about
         2 hours.
   4. The runtime compiled once into an object, not in every build.
      1. On bench, with ThinLTO, clang takes 0.92 s, not 1.41 s, and the
         code runs 9% faster.
      2. With a plain link, clang takes 0.35 s, but the code runs 42%
         slower.
      3. The work: cache the runtime's ThinLTO object as the unit cache
         keeps IR, and emit the runtime and the program as two modules.
         Agent time: about 3 days.
4. The levers with a bound only, ordered by their bound, from the
   largest. The bounds are on different programs, and each item says how
   it was bounded.
   1. lsc's checker on nested loops: 2.8 s on jsonpath (estimate).
      1. Bound: with the body of one function, `reAdd` in
         lib/regex/vm.lsc, removed, `lsc check` takes 2.8 s less. Every
         program that imports lib/regex pays it, even when unused.
      2. jsonpath imports lib/regex. lib/regex with a one-line main checks
         in 2,962 ms (section 4.6, item 5). So the cost is an estimated
         2.8 s of jsonpath's 3.9 s typecheck; it was not measured on
         jsonpath itself. lsc's checker pays 0.37 s for the same
         function.
      3. The work: unknown until the cause is found.
         the must-use path dedupe change does
         not change it.
   2. Large functions: 2.42 s on jsonpath.
      1. Bound: jsonpath's largest function by clang time, `jqRunCases`,
         takes 2.42 s of clang's 15.5 s of function passes at -O2
         (section 1.4). That is a share of the time, not a growth rate.
      2. A second measurement took another program, a large application's coordinator test.
         After one large test function was split in two, its -O2 compile
         took 38.29 s. Its author: "This helps this test; it is not a general
         compiler-latency fix".
      3. The reading that the optimizer's cost grows faster than the
         function size is the maintainers', not
         the measurement's. No complete -O2 compile of the unsplit file was
         measured, so it is not tested (section 1.3, item 4).
   3. A unit cache in lsc: 0.7 s on bench.
      1. Bound: a 5-line program with bench's four capabilities builds in
         675 ms; with `log` alone, in 11.5 ms. So it saves up to about
         0.7 s of bench's 1,447 ms.
      2. The work: port the design of src/unit_cache.rs (287 lines of
         Rust). Agent time: about 2 days.
   4. IR that FastISel can select: 310 ms on lib/json/tests. At -O0,
      instruction selection takes 310 of clang's 507 ms there. 422 of 739
      functions fall back to the slower selector (section 1.5).
   5. The clang probes: about 140 ms a build, 35% of hello at -O0. lsc
      runs four clang commands of 34 to 36 ms each before it compiles.
      Agent time to cache them: about 3 hours.
   6. The link takes 30 to 53 ms. It is not a lever.
5. The plan, in section 5:
   1. In lsc, until it freezes at N12: with `--opt-level` merged, make -O0
      the default for `lsc run` and tests, lower `SPLIT_BYTES`, and cache
      the probes.
      1. Estimate, at -O0 for `lsc run` and tests: hello at about 250 ms,
         under Go's 307 ms; bench at about 600 ms, 1.7 times Go's 362 ms.
      2. `lsc build` stays at -O2: hello at about 640 ms (781 - 140).
   2. In lsc, the route under Go on every program: a register allocator,
      a unit cache, the nested-loop fix, `stdio.input`, then parallel
      lowering.

## Setup

1. Host: build host A, x86_64 Linux, 64 cores, shared with other test suites. The
   1-minute load ran from 0.75 to 63.00 during the work, Oct 14 2026,
   13:42 to 19:22 UTC.
2. lsc: a release build of the `--opt-level` branch (head eaaf3a30, on main
   ec4db5cd), for its `--opt-level` and `--timings` flags. Without the
   flags it builds what main's lsc builds. On section 1.1's programs it
   takes the same time within 2%. On compiler/lsc the single runs differ
   by 7% (section 1.2).
3. lsc: compiler/lsc, built by that Rust lsc with `--memory 4gb` (the
   spelling then of `4_gib`), as tests/support/lsc.rs built it then.
   Since a later change neither the tests nor the release give lsc a `--memory`:
   it has the growable heap.
4. clang 19.1.1 (Ubuntu) with GNU ld. Go 1.27.2 for linux-amd64, from
   go.dev, its sha256 checked.
5. Times are the median of 3 runs with hyperfine, unless a line says
   otherwise. "Warm" means that lsc's runtime unit cache holds every unit
   (src/unit_cache.rs).
6. The programs:

| Name | Source | Lines with packages | IR lines | IR bytes | Runtime share of the IR bytes |
|---|---|---|---|---|---|
| hello | `log("hello, world")`, measured as its step A form | 2 | 9,430 | 185,768 | about 98% |
| bench | lib/json/tests/benchmark | 963 | 27,423 | 647,524 | 57% |
| json | lib/json/tests | 1,476 | 43,531 | 1,176,825 | 30% |
| jsonpath | lib/jsonpath/tests | 12,258 | 166,152 | 4,802,407 | 8.4% |
| diag | tests/catalog/diagnostics-api | about 5,400 | 79,950 | 2,178,428 | not counted |
| lsc | compiler/lsc | 60,773 | 1,090,676 | 51,842,112 | 1.9% |

   1. bench parses 10 MiB of JSON lines (86,751 lines) twice, writes each
      object again, and writes the result.
   2. diag has the largest IR of the programs under tests/ and examples/.
   3. json and jsonpath also link a math module of 422,740 bytes, all
      runtime. The table counts the main module only.

Prior work: the
efficiency audit (a design decision),
section 19, proposed a cached runtime object and `-O0` or `-O1` for
`lsc run` and tests. Section 7 of
[runtime-in-lightscript.md](runtime-in-lightscript.md) measured the unit
cache. This doc measures both proposals.

## 1. Where lsc's time goes

### 1.1 The phases

`lsc build --opt-level N --timings`, unit cache warm, in ms:

| Program | -O | wall | parse | typecheck | ir | clang | link |
|---|---|---|---|---|---|---|---|
| hello | 0 | 394 | 2 | 0 | 105 | 125 | 6 |
| hello | 2 | 781 | 2 | 0 | 104 | 515 | 5 |
| bench | 0 | 742 | 23 | 28 | 251 | 276 | 7 |
| bench | 2 | 1,926 | 23 | 28 | 252 | 1,449 | 7 |
| json | 0 | 1,393 | 31 | 46 | 494 | 635 | 10 |
| json | 2 | 3,667 | 30 | 46 | 494 | 2,909 | 9 |
| jsonpath | 0 | 10,456 | 168 | 3,915 | 2,821 | 3,300 | 26 |
| jsonpath | 2 | 25,242 | 169 | 3,918 | 2,827 | 18,070 | 23 |
| diag | 0 | 3,062 | 71 | 176 | 898 | 1,708 | 16 |
| diag | 2 | 9,294 | 70 | 176 | 899 | 7,946 | 14 |

1. `clang` is clang's compile of the module, and `link` is the GNU ld
   step that clang runs. The `--opt-level` change separates them by
   `-fproc-stat-report`.
2. The wall less the phases is about 155 to 160 ms on hello. The four
   clang probes take most of it (section 4.7).
3. Main's lsc, with no flags: hello 791 ms, bench 1,917, json 3,671,
   jsonpath 25,232 (275 MB), diag 9,312 (165 MB).
4. With the unit cache empty:
   1. hello: 1,411 ms at -O2, 1,015 ms at -O0;
   2. bench: 2,557 ms at -O2, 1,379 ms at -O0;
   3. the `ir` phase grows from 105 to 720 ms on hello.
5. The front end alone:
   1. `lsc check`: hello 6 ms, bench 49, json 86, diag 273, jsonpath
      4,188.
   2. `lsc ir`, warm and with the cache off: hello 112 and 736 ms; json
      578 and 1,205 ms; jsonpath 6,982 and 7,616 ms.

### 1.2 compiler/lsc

1. Main's lsc builds compiler/lsc in 145.4 s wall and 289.8 s user, at
   848 MB (one run). The IR is 51.8 MB, so it links in 16 parts.
   1. The `--opt-level` branch's lsc at -O2 took 135.7 s (item 2), 7% less. Both are single
      runs, at different times on the shared host. The cause of the gap
      is not known.
   2. This doc uses 135.7 s as the baseline for savings on compiler/lsc.
      The per-level runs of item 2 come from the same lsc and the same
      hour.
2. The `--opt-level` branch, one run per level, in s:

| -O | parse | typecheck | ir | split | parts, CPU sum | ThinLTO link | wall |
|---|---|---|---|---|---|---|---|
| 0 | 1.0 | 29.4 | 82.6 | 4.8 | 3.6 | 4.9 | 123.9 |
| 1 | 1.0 | 29.2 | 82.7 | 4.7 | 26.9 | 12.6 | 133.3 |
| 2 | 1.0 | 30.6 | 82.9 | 4.8 | 32.3 | 12.7 | 135.7 |

   1. lsc's own typecheck and ir take 112 s at every level. On this
      program, clang is not the main cost.
   2. `lsc check compiler/lsc` takes 31.7 s at 167 MB; `lsc ir` takes
      114.7 s at 486 MB (one run each).
   3. lsc's ir phase costs about 1.35 ms per source line here, against
      0.23 ms on jsonpath. The cause is not known: perf is blocked on
      build host A.
3. `clang-19 -c -O0` on lsc's 51.8 MB module, in one process: 51.6 s,
   671 MB (one run).
   1. -O2 in one process was not run. src/lib.rs records 217 s from an
      earlier run on build host A.

### 1.3 clang at -O0, -O1 and -O2

`clang-19 -c -x ir` on the main module, in ms:

| Program | -O0 | -O1 | -O2 |
|---|---|---|---|
| hello | 91 | 396 | 480 |
| bench | 227 | 1,226 | 1,465 |
| json | 511 | 2,217 | 2,615 |
| json's math module | 74 | 280 | 345 |
| diag | 1,684 | 7,266 | 8,133 |
| jsonpath | 3,232 | 17,758 | 18,903 |

1. -O1 saves 6 to 19% of the -O2 time. -O0 saves 78 to 85%.
2. -O1 code runs within 6% of -O2 code: bench 1,175 against 1,116 ms;
   jsonpath 558 against 533 ms.
3. A module of one small function takes 30 ms at -O0 and 44 ms at -O2.
   That is clang's own start.
4. A single-sample measurement, on a shared host, at pin a2840a05:
   1. One 3,923,215-byte IR file from a large application's coordinator test, clang-19
      on Linux x86_64: -O1 169.60 s, -O0 16.38 s. Its author: "Single samples
      on shared host; O0 overlapped the final O1 segment on spare cores."
   2. After one large test function was split in two, the -O2 compile
      took 38.29 s.
   3. Its author's two caveats, word for word:
      1. On the earlier CI time: "that is whole-stage timing, not isolated
         clang timing."
      2. On the split: "This helps this test; it is not a general
         compiler-latency fix or an exact speedup ratio against the
         whole-stage baseline."
   4. The reading that the optimizer's cost grows faster than the
      function size is the maintainers', not the measurement's.
      It is not tested: no complete -O2 compile of the unsplit file was
      measured.
   5. An earlier sample of the unsplit compile
      (comment 95842),
      with its caveats:
      1. one sample of a compile still running: clang's cc1 had used
         2m05s of CPU at 2m08s elapsed;
      2. a 3.4 MiB program.ll of 104,147 lines, at pin 4e6f4798, not
         a2840a05;
      3. a host limited to 4 CPUs, with `LSC_CLANG_JOBS=2`.
   6. For scale: jsonpath's 4.8 MB file takes 17.8 s at -O1.

### 1.4 Where -O2 spends its time (jsonpath)

`clang-19 -O2 -ftime-trace`:

1. The default trace: 23.2 s in all, with the trace on. The optimizer
   takes 9.3 s, code generation 13.6 s.
   1. In the optimizer: the inliner wrapper (`ModuleInlinerWrapperPass`)
      5.5 s, InstCombine 2.1 s.
2. A finer trace, 29.3 s in all, splits code generation: instruction
   selection 4.43 s, the greedy register allocator 2.44 s, the machine
   scheduler 1.43 s.
3. By function, from the finer trace, over 1,845 functions (1,898 trace
   events) and 15.5 s of function passes:
   1. the largest by clang time, `jqRunCases` (`JY` in the IR), 2.42 s;
   2. the top 10, 40%;
   3. the top 50, 61%.

### 1.5 -O0 and FastISel (lib/json/tests)

1. `-ftime-trace` at -O0: 507 ms in all. Instruction selection takes 310
   ms (61%), the assembly printer 29 ms, the fast register allocator 17
   ms.
2. FastISel on, as clang runs it: 522 ms. FastISel off
   (`-mllvm -fast-isel=false`): 647 ms, 24% more.
3. The same IR with every `noinline` and `optnone` removed: 524 ms. Those
   attributes do not slow -O0 here.
4. 422 of the 739 defined functions fall back to the SelectionDAG
   selector, with 2,667 misses. The `--opt-level` change's description (not its diff)
   reports these numbers; this doc counted them again (section 7, item
   5.7).
   1. The method: `clang-19 -c -O0 -x ir` with
      `-fsave-optimization-record=yaml` writes one `FastISelFailure`
      record per miss. Its `Function` field names the function.
   2. `-Rpass-missed=sdagisel` prints the same 2,667 misses as remarks.
      The `--opt-level` change used it and `-mllvm -fast-isel-report-on-fallback`.
   3. 1,145 of the 2,667 misses are loads, stores, `insertvalue` and
      `extractvalue` of whole struct or array values.
   4. 480 are `ret` of a struct value.
   5. So IR that passes and returns structs by pointer could keep more
      functions in FastISel. Its saving is not measured; 310 ms bounds it
      on this program.

### 1.6 The link

`clang-19` on the objects, with GNU ld: hello 30 ms, json 33 ms, jsonpath
40 ms at -O2 and 46 ms at -O0. gold takes 53 ms on jsonpath. ld.lld is not
installed.

## 2. Go

1. The ports, in bench/compile-speed/go/ (hello and jsonbench, each with
   its go.mod):
   1. hello: `fmt.Println("hello, world")`.
   2. jsonbench: a 669-line port of bench, with lib/json's tape parser,
      `Doc.items`, `keys`, `text` and its writer. Its output is the same
      bytes as the Rust lsc's and lsc's.
2. `go build`, in ms:

| Build | hello | jsonbench | Peak memory |
|---|---|---|---|
| Empty GOCACHE (one run in each of 3 new caches) | 4,498 | 4,625 | about 312 MB |
| A new main package, std cached | 307 | 362 | about 60 MB |
| No change | 95 | 98 | about 20 MB |

3. go/types, 24,522 lines, with `go tool compile` alone (no link):
   1. `-c=1`: 2,615 ms, about 9,400 lines/s, 145 MB.
   2. `-c=64`: 1,192 ms, about 20,600 lines/s, 254 MB.
4. A cold Go build compiles std. A cold lsc build compiles the runtime
   units. On that basis lsc is faster: hello 1,411 ms at -O2 against
   4,498 ms.
5. Go's daily case is the edit: only the changed packages compile. lsc
   compiles the whole program on every build, so the edit rows are the
   fair comparison.

## 3. lsc, the path without LLVM

lsc lexes, checks and lowers LightScript, then encodes x86_64 and writes
a static ELF file itself (compiler/x86_64, compiler/elf). It runs on one
thread.

1. Compile, no cache:

| Program | Build | Peak memory | `lsc check` |
|---|---|---|---|
| hello | 13 ms | 13 MB | 9 ms |
| bench | 1,447 to 1,459 ms | 53 MB | 152 to 169 ms |
| json | 874 to 887 ms | 46 MB | 206 to 225 ms |
| jsonpath | 3,301 to 3,343 ms | 108 MB | 1,901 to 1,986 ms |
| compiler/lsc | 21.16 s (2 runs) | 885 to 907 MB | 15.3 s |
| diag | does not compile | | |

   1. The ranges are the medians of separate sets of 3 runs, at
      different loads.
   2. The Rust lsc's checker against lsc's: the Rust lsc is faster on bench (49 ms) and
      json (86 ms). lsc is faster on jsonpath (4,188 ms against 1.9 s)
      and on compiler/lsc (31.7 s against 15.3 s).
2. lsc has no unit cache. It lowers each runtime unit that a program
   uses on every build:
   1. a program with `log` only: 11.5 ms;
   2. with `clock`: 124 ms; with `args`: 391 ms; with `fs`: 404 ms;
   3. with `args`, `fs`, `clock` and `log`, as bench has: 675 to 706 ms.
3. `lsc --lower` on that last program takes 675 ms, the same as the
   build. So encoding, linking and writing the binary take no
   measurable time.
4. Its own source: 60,773 lines in 21.16 s, about 2,870 lines/s.
   1. The check is 15.3 s of it, 72%.
   2. Stage 2 (lsc built by lsc) compiles the same source in 57.5 s, 2.7
      times as long. Stage 3 is the same bytes as stage 2.
5. diag stops with
   `lsc2/codegen::CodegenError: lsc2 found no label for field 'input'`.
   The construct is `stdio.input.read(max: 65536)`, at
   tests/catalog/diagnostics-api/main.lsc line 70.
6. Run time: see section 4.1.

## 4. What makes the difference

### 4.1 -O2 against -O0 against lsc

Compile, wall ms:

| Compiler | hello | bench | json | jsonpath |
|---|---|---|---|---|
| the Rust lsc -O2 | 781 | 1,926 | 3,667 | 25,242 |
| the Rust lsc -O0 | 394 | 742 | 1,393 | 10,456 |
| lsc | 13 | 1,447 | 874 | 3,343 |
| Go, a new main package | 307 | 362 | no port | no port |

Run, wall ms:

| Compiler | bench, 10 MiB | jsonpath tests | json tests |
|---|---|---|---|
| the Rust lsc -O2 | 1,116 (51 MB) | 533 | 12.8 |
| the Rust lsc -O1 | 1,175 | 558 | not run |
| the Rust lsc -O0 | 5,721 | 2,297, with `--stack 256_mib` | 36.7 |
| lsc | 6,165 (228 MB) | 2,427, with a 64 MiB stack limit | 47.0 |
| Go | 817 (56 MB) | no port | no port |

1. The ratios use the unrounded medians:
   1. lsc against the Rust lsc -O2: 4.549 on jsonpath (2,427.4 / 533.6) and 5.52
      on bench (6,165.5 / 1,116.9), so 4.5 to 5.5;
   2. the json tests at -O0 against -O2: 2.87 (36.7 / 12.8).
2. The lsc compile row is the second set of runs, at a lower load. The
   first set gave bench 1,459, json 887 and jsonpath 3,301 ms (section 3,
   item 1).
3. The jsonpath tests built at -O0 with the default stack are killed
   (exit status 137). lsc's build segfaults with the shell's default
   stack limit. The -O2 build runs with the defaults.
2. lsc built by the Rust lsc at each level compiles compiler/lsc in 103.82 s
   (-O0), 22.29 s (-O1) and 21.51 s (-O2) (the `--opt-level` branch). lsc built by itself
   takes 57.5 s.

### 4.2 The runtime, compiled again in every build

1. The runtime is about 98% of hello's IR, 57% of bench's, 8.4% of
   jsonpath's and 1.9% of lsc's. Its weight falls as programs grow.
2. The unit cache keeps the runtime's IR, not its object code. clang
   compiles the runtime again on every build.
3. bench, by hand, with the module cut into a runtime part and a program
   part, at -O2:
   1. the runtime part takes 1,086 ms, the program part 353 ms, the
      whole module 1,414 ms;
   2. a plain link of the two objects: the code runs in 1,581 ms against
      1,111 ms, 42% slower, since nothing inlines across the cut;
   3. ThinLTO with a runtime object made once: 158 ms for the program and
      757 ms for the link, 0.92 s in all; the code runs in 1,016 ms, 9%
      faster;
   4. the program at -O0 (143 ms) with the runtime at -O2: the code runs
      in 2,730 ms, against 5,721 ms with all of it at -O0.
4. On hello the saving is not measured. Its main function is 27 lines of
   9,430, so clang's time would fall toward the 44 ms of an empty module
   (estimate).

### 4.3 One module against cached objects per module

1. lsc emits the whole program as one module, plus the math module. It
   has no incremental build.
2. Per-module cached objects were not built. Two measured points bound
   them:
   1. a ThinLTO link with its cache, no part changed: 164 ms for
      jsonpath, against 4.4 s for the parts from scratch;
   2. Go's edit rebuild (307 to 362 ms) against its cold build (4.5 s).

### 4.4 Parallel code generation, 16 parts

The parts path of src/lib.rs (`llvm-split -j 16`, then clang on each part
with `-flto=thin`, then a ThinLTO link), run by hand with 8 at once:

1. jsonpath at -O2:
   1. split 653 ms, parts 650 ms (2.9 s CPU), ThinLTO link 3,073 ms
      (17.4 s CPU): 4.4 s, against 18.9 s in one process;
   2. CPU time: 20.9 s against 18.7 s, 12% more;
   3. run time: 534 ms against 535 ms.
2. jsonpath at -O0: parts 156 ms and link 718 ms, about 1.5 s with the
   split, against 3.2 s.
3. json at -O2: 193 + 222 + 695 ms, about 1.1 s, against 2.6 s.
4. jsonpath, the parts compiled without LTO at -O2: 1,846 ms, but the code
   runs in 1,485 ms, 2.8 times slower.
5. At -O0 without LTO, the parts compile in 743 ms, but the link fails on
   the thread-local `@Nb`. That was not investigated.
6. src/lib.rs splits only IR of 8 MiB or more (`SPLIT_BYTES`), with 2 or
   more clang slots. Every program here but lsc is under it.

### 4.5 IR per source line

1. jsonpath's program IR (the runtime aside) is 143,193 lines for 12,258
   source lines: about 11.7 IR lines per source line. lsc's IR is about
   17.9 lines per source line, with its runtime counted (1.9% of the
   bytes).
2. By kind, in jsonpath's program IR:

| Instruction | Count |
|---|---|
| store | 24,895 |
| call | 21,486 |
| load | 20,828 |
| alloca | 12,914 |
| br | 12,778 |
| getelementptr | 9,244 |
| extractvalue | 5,026 |
| insertvalue | 4,585 |

   1. Each local is an `alloca` with its loads and stores. -O2 promotes
      them to registers; -O0 keeps them.
   2. The calls include the saturating-arithmetic intrinsics, such as
      `llvm.sadd.sat`.
3. By function:
   1. 1,521 of the 1,918 program functions are 20 IR lines or fewer.
   2. The largest by IR lines: `jqEvalNode` 9,178 IR lines from 214
      source lines (lib/jsonpath/jqeval.lsc); `jqRunCases` 5,392 from
      1,423 source lines; then 3,673, 3,470, 3,191 and 2,872 lines.
   3. By clang time, `jqRunCases` is the largest (section 1.4, item 3).

### 4.6 lsc's checker on nested loops

1. `while_loop` in src/check.rs checks a loop body again until the state
   at the loop head stops changing. It widens from pass 2, and jumps to
   the declared bounds at pass 12 (`MAX_PASSES`).
2. An inner loop runs its own passes on each pass of the outer loop. So
   nesting multiplies the passes. This is an inference from the code and
   the numbers below; it was not instrumented.
3. `lsc check` on a function of plain nested `while` loops, 6, 7 and 8
   deep: 50, 173 and 665 ms. With `?: continue` and `?: break` in the
   innermost loop, 3 to 7 deep: 11, 21, 56, 170 and 608 ms.
4. lsc's checker (compiler/lsc/typer.lsc, the same logic): 251 ms at 6
   plain loops and 1,605 ms at 8; 466 ms and 1,466 ms at 6 and 7 with
   `?:`.
5. `reAdd` (lib/regex/vm.lsc, lines 58 to 197) nests loops 4 deep.
   `lsc check` on lib/regex with a small main:
   1. as is: 2,962 ms;
   2. with `reAdd`'s body replaced by its last value: 129 ms;
   3. with its innermost `while true` removed: 142 ms;
   4. with its phase-0 block removed: 302 ms.
6. A program that imports lib/regex and calls nothing in it takes as
   long: 3.30 s against 3.29 s, with a debug build of lsc. lsc checks
   every imported function.
7. lsc's checker takes 610 ms on the same program, and 245 ms without
   `reAdd`'s body.
8. The must-use path dedupe change: 3,481
   ms against 3,447 ms on its base. It does not change this cost.

### 4.7 The clang probes

Before it compiles, lsc runs four clang commands, each 34 to 36 ms:

1. `clang --version`, which finds /usr/local/bin/clang;
2. `clang-19 --version`;
3. `clang-19 -### -x ir -c /dev/null -o /dev/null`;
4. `clang-19 -print-libgcc-file-name`.

They take about 140 ms of each build. Their results change only when
clang changes. A `lsc run` cache hit takes 70 ms for hello and 104 ms for
json, less than the four probes together.

## 5. The plan

The target: a build after an edit under Go's 307 to 362 ms, and more than
Go's 9,400 lines/s on one thread.

1. In lsc, until it freezes at N12.
   Small changes only:
   1. The `--opt-level` change is merged. Make -O0 the default for `lsc run` and test builds;
      keep -O2 for `lsc build`. Find the stack that the -O0 jsonpath
      tests need.
   2. Lower `SPLIT_BYTES` to about 1 MiB, the smallest size with a
      measured saving (json, 1.18 MB: 2.6 s to 1.1 s). Keep `PARTS`
      fixed, so that the output does not depend on the host.
   3. Cache the probe results per clang path.
      1. The four probes of section 4.7 run on every build.
      2. With a 1 MiB `SPLIT_BYTES`, more builds also run the two probes
         of `can_link_in_parts`: `-print-prog-name=llvm-split` and
         `-### -flto=thin` (src/lib.rs, lines 861 and 867). lsc caches
         those for one process only. Cache them too.
   4. Expected, by adding the measured savings (estimate):
      1. at -O0, for `lsc run` and tests: hello about 250 ms, under Go;
         bench about 600 ms, 1.7 times Go;
      2. `lsc build`, which stays at -O2: hello about 640 ms (781 - 140).
   5. Agent time: about 3 hours for item 1, 2 hours for item 2, and 3
      hours for item 3.
2. In lsc, the compiler that replaces the Rust lsc:
   1. A register allocator in the x86_64 backend. It serves both
      objectives: run time (4.5 to 5.5 times slower than the Rust lsc -O2 today)
      and lsc's own speed once it compiles itself (2.7 times). Agent
      time: about 2 weeks.
   2. A unit cache: bench from 1,447 ms to about 770 ms (bound). Agent
      time: about 2 days.
   3. Find and fix the nested-loop cost in typer.lsc's fixed point.
   4. `stdio.input` in the code generator, so that diagnostics-api
      builds.
   5. Then lower functions on several threads. Go gains 2.2 times on
      go/types from `-c=64`.
3. After each step, measure again: hello and bench against `go build`
   after an edit, and lines/s against go/types.

## 6. Not measured

1. No profile of the Rust lsc or lsc: `perf` is blocked on build host A
   (`perf_event_paranoid` 4), and valgrind and gdb are not installed.
   1. So the cause of lsc's 82 s ir phase on compiler/lsc is not known.
   2. The nested-loop cost was found by removing code, not by a
      profiler.
2. Run time against Rust: no Rust port of bench or jsonpath was timed.
   Go is the only other language here. The run-time comparison with C,
   Rust and Go, on bench/efficiency and the JSON benchmark, is
   [docs/runtime-speed.md](runtime-speed.md) (Nov 5 2026).
3. No Go port of jsonpath or diag.
4. diag with lsc: it does not compile (section 3, item 5).
5. compiler/lsc at -O2 in one clang process: not run.
6. Per-module cached objects: not built, only bounded (section 4.3).
7. The runtime object: cut by hand, on bench only (section 4.2).
8. The -O0 parts without LTO: the link fails (section 4.4, item 5).
9. ld.lld: not installed.
10. FastISel with the attributes removed: on lib/json/tests only.
11. Single runs: the Rust lsc's build of compiler/lsc, the `--opt-level` change's per-level
    numbers, `lsc check` and `lsc ir` on compiler/lsc, clang -O0 on
    lsc's module, and stage 2 to 3. lsc's self-build: 2 runs.
12. The nested-loop probes (section 4.6, items 3 and 4, and the must-use path dedupe change's
    numbers) used a debug build of lsc. The repository's dev profile
    compiles at `opt-level = 2`. Those binaries are no longer on disk.
13. The load: the 1-minute load reached 63.00 on 64 cores during some
    runs. The medians of 3 reduce, but do not remove, its effect.
14. Lines per second compares lines of different languages. A Go line
    and a LightScript line hold different amounts of code.
15. A self-built lsc (stage 2) on jsonpath and hello: not measured. Only
    its time on compiler/lsc is known (57.5 s).
16. A complete -O2 compile of the unsplit IR file: not measured by
    anyone (section 1.3, item 4).
17. The agent times in takeaways 3 and 4 and section 5 are estimates, not
    measurements.

## 7. How to rerun

The commands, as run on build host A. `lsc` is a release build of the Rust lsc's `--opt-level`
branch; `lsc2` is compiler/lsc built by it, the self-hosted lsc under its name then. Paths are relative to the
repository root. Timings used hyperfine 2.0.0 with `--runs 3`, unless an
item says otherwise; most sets also used `--warmup 1`. Read the median as
`.results[].summary.time_wall_clock.median`.

1. The input of bench: tests/l1_json.rs, lines 122 to 133, writes it.
   1. It repeats one canonical JSON line, with the line number as `id`,
      until the text reaches 10 MiB: 86,751 lines, 10,485,761 bytes.
   2. The same loop in LightScript, run as
      `lsc run gen.lsc -- input.jsonl`:

```
// Writes the tests/l1_json.rs benchmark input: 10 MiB of JSON lines.
fn main[args, fs, log]() -> null | IoError:
  arguments = args.list()
  path = arguments.get(0) ?: "input.jsonl"
  let input = ""
  let lines = 0
  while input.length() < 10485760:
    line = "{\"id\":" + lines.text() + ",\"nested\":[[1,2],{\"ok\":true,\"nil\":null}],\"text\":\"line\\nquote\\\"slash\\\\ café 😀\",\"value\":-12.5,\"small\":1e-7}\n"
    now input = input + line
    now lines = lines.add(1, saturate)
  await fs.writeText(path, input)!
  log("bytes=" + input.length().text() + " lines=" + lines.text())
  null
```

2. The programs:
   1. hello is a file `hello.lsc`:
      `fn main[log]():` then `  log("hello, world")`.
   2. jsonpath builds from a copy of lib/jsonpath/tests, with absolute dep
      paths in package.lsc, then `lsc pkg lock`.
   3. Run bench as `bench input.jsonl out.jsonl`.
3. lsc builds (sections 1.1, 1.2 and 4.1):
   1. `lsc build --opt-level N --timings <dir> -o <out>`
   2. With an empty unit cache: `env LSC_UNIT_CACHE=off lsc build ...`
   3. `lsc check <dir>` and `lsc ir <dir>`.
   4. compiler/lsc: `/usr/bin/time -v lsc build compiler/lsc -o
      lsc2`. The Oct 14 runs added `--memory 4gb`, as
      tests/support/lsc.rs did then.
   5. The jsonpath tests at -O0: add `--stack 256_mib`.
4. The IR that lsc hands to clang: run the build under strace, with
   `unlink` blocked, so that `<out>.ll` and `<out>.math.ll` stay on disk:
   `strace -f -o build.strace -e trace=execve,unlink -e inject=unlink:retval=0 lsc build <dir> -o <out>`
5. clang (sections 1.3 to 1.6):
   1. Each level: `clang-19 -c -O{0,1,2} -x ir X.ll -o X.o`
   2. The link: `clang-19 X.o X.math.o -static -no-pie -nostdlib
      -Wl,-e,lsc_start /usr/lib/gcc/x86_64-linux-gnu/13/libgcc.a -o X`.
      For gold, add `-fuse-ld=gold`.
   3. The traces:
      1. `clang-19 -c -O2 -x ir jsonpath.ll -o jsonpath.o -ftime-trace
         -ftime-trace-granularity=50000 -ftime-trace=jsonpath.json`
      2. the finer trace: the same with `-ftime-trace-granularity=200`;
      3. at -O0: `clang-19 -c -O0 -x ir json.ll -o json.o
         -ftime-trace-granularity=0 -ftime-trace=json-O0.json`.
   4. Time by function, from the finer trace:
      `jq '[.traceEvents[] | select(.name == "OptFunction")] | group_by(.args.detail) | map({f: .[0].args.detail, ms: (map(.dur) | add / 1000)}) | sort_by(-.ms)' jsonpath-fine.json`
   5. FastISel off: add `-mllvm -fast-isel=false`.
   6. The attributes removed:
      `sed -E -e 's/ ?noinline optnone\{$/{/' -e 's/ ?noinline\{$/{/' -e 's/ ?optnone\{$/{/' json.ll > json-stripped.ll`
   7. The FastISel fallbacks (section 1.5, item 4):
      1. `clang-19 -c -O0 -x ir json.ll -fsave-optimization-record=yaml
         -foptimization-record-file=json-O0.opt.yaml -o json-O0.o`
      2. `awk '/^Name: *FastISelFailure/ { n++; getline; sub(/^Function: */, ""); f[$0] = 1 } END { print n; print length(f) }' json-O0.opt.yaml`
         prints 2667 and 422.
      3. `grep -c '^define' json.ll` prints 739.
      4. `clang-19 -c -O0 -x ir json.ll -Rpass-missed=sdagisel -o X.o
         2> remarks.txt` writes the 2,667 remarks.
      5. `grep -cE 'FastISel missed:   (%[^ ]+ = )?(load %|store (%|\[|\{)|insertvalue|extractvalue)' remarks.txt`
         prints 1145.
      6. `grep -c 'FastISel missed terminator:   ret %' remarks.txt` prints
         480.
6. The runtime cut of bench (section 4.2). The first `lsc.` function in
   bench.ll is at line 19694; the 479 functions above it are the runtime.
   1. `awk 'NR < 19694 && /^define/ { s = $0; sub(/\(.*/, "", s); sub(/.*@/, "", s); gsub(/"/, "", s); print "--func=" s }' bench.ll > bench.funcs`
   2. `llvm-extract -S @bench.funcs bench.ll -o bench-rt.ll`
   3. `llvm-extract -S --delete @bench.funcs bench.ll -o bench-prog.ll`
   4. `clang-19 -c -O2 -x ir` on each part, and on bench.ll whole.
   5. The plain link: `clang-19 bench-prog.o bench-rt.o -static -nostdlib
      -Wl,-e,lsc_start libgcc.a -o bench-split`.
   6. ThinLTO: `clang-19 -c -O2 -flto=thin -x ir` on each part, then
      `clang-19 -O2 -flto=thin -flto-jobs=8 bench-prog.thin.o
      bench-rt.thin.o -static -nostdlib -Wl,-e,lsc_start libgcc.a -o
      bench-thin`.
   7. The program at -O0: `clang-19 -c -O0 -x ir bench-prog.ll -o
      bench-prog-O0.o`, then link it with bench-rt.o as in item 5.
   8. The run times of the resulting binaries used `--runs 5 --warmup 1`.
7. The parts (section 4.4), with parts.txt holding 0 to 15, one a line:
   1. `llvm-split -j 16 -o part jsonpath.ll`
   2. `xargs -a parts.txt -P 8 -I{} clang-19 -O2 -flto=thin -c -x ir
      part{} -o part{}.o`
   3. `clang-19 -O2 -flto=thin -flto-jobs=8 part0.o ... part15.o -static
      -nostdlib -Wl,-e,lsc_start jsonpath.math-O2.o libgcc.a -o jsonpath`
   4. The variants: `-O0` in place of `-O2`; no `-flto=thin`; the ThinLTO
      cache, `-Wl,-plugin-opt,cache-dir=thincache` on the link.
8. Go (section 2), from bench/compile-speed/go/<name>:
   1. `env GOTOOLCHAIN=local GOFLAGS= GOPATH=<gopath> GOCACHE=<cache> go
      build -o <out> .`
   2. Empty GOCACHE: one run in each of 3 new caches, then the median.
   3. A new main package: a byte copy of the sources in a new directory,
      with a warm cache; one run in each of 3 caches.
   4. No change: 3 runs in the same directory.
   5. go/types:
      1. `go build -n -a -o out.a go/types` prints the importcfg.
      2. files.txt lists the 75 non-test .go files of src/go/types, less
         gotype.go.
      3. `$GOROOT/pkg/tool/linux_amd64/compile -o c1.a -p go/types
         -lang=go1.27 -std -complete -c=1 -nolocalimports -importcfg
         importcfg -pack @files.txt`, and the same with `-c=64`.
9. The self-hosted lsc (section 3):
   1. `lsc2 --target x86_64-linux <dir> -o <out>`, run from the
      repository root.
   2. `lsc2 check <dir>`; `lsc2 --lower <file>`.
   3. Run the jsonpath tests under `prlimit --stack=67108864`.
   4. Stage 2: `lsc2 --target x86_64-linux compiler/lsc -o stage2`.
      Then stage 2 builds stage 3 the same way.
   5. The four capabilities of bench, as a 5-line program:

```
fn main[args, fs, clock, log]() -> null | IoError:
  arguments = args.list()
  text <= fs.readText(arguments.get(0) ?: "/etc/hostname")!
  log(clock.nowMs().text() + " " + text.length().text())
  null
```

10. The checker (section 4.6):
    1. lib/regex's seven .lsc files, with a main.lsc of
       `fn main[log]():` then `  log("x")`, in a new directory:
       `lsc check <dir>`.
    2. The variants edit vm.lsc in a copy: `reAdd`'s body replaced by its
       last value; its innermost `while true` removed; its phase-0 block
       removed.
11. The probes (section 4.7): `hyperfine -N --runs 20 --warmup 2` on each
    of the four commands.
