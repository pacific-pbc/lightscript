# G2: the eye-contact plane sweep on the GPU

G2 of the design "GPU compute as a runtime capability" runs stage 0's plane sweep as LightScript `gpu` kernels, and measures it against 33 ms per frame at 720p. The program is [`examples/eye-contact/plane_sweep_gpu.lsc`](../examples/eye-contact/plane_sweep_gpu.lsc).

## Takeaways

1. At camera rate, the case of a live call, the current example (BGRA views) takes a median of 24 ms per frame, with p99 28 ms, and all 100 frames met 33 ms; its GPU p99 is 23.0 ms (see "At camera rate, with BGRA views"). An earlier `rgb24` run gave p99 31 ms and a worst of 34 ms. The GPU stays at its lowest performance state between frames, so the faster back-to-back numbers below do not apply (see "At camera rate: one frame every 33 ms").
2. The kernels take a median of 25 ms per frame at 921,600 pixels, the pixel count of 720p. That is under the 33 ms budget.
   1. Ten timed frames after one warm-up: 16, 16, 16, 22, 24, 26, 30, 31, 31 and 34 ms.
   2. One frame of the ten (34 ms) was over budget. During the runs, `mediaanalysisd` used about 118% CPU on the Mac mini, and other jobs were active.
3. The GPU output equals the CPU sweep of stage 0 byte for byte at 960², after every step below, and at 256² for the first step. The CPU sweep takes 4,432 to 4,646 ms per frame at 960², so the GPU is about 180 times faster.
4. Each frame is three `gpu.run` calls. One call with a 1-thread kernel costs about 0.33 ms (200 calls in 66 ms), so the per-call cost is about 1 ms per frame.
5. The full frame, uploads included, takes a median of 11 ms over 100 frames (p99 22 ms), and 19 ms over 10 frames, with G3's `buffer.upload(xs)` and G4's `GpuBuffer<uint8>` (see "G3: the full frame" and "G4: the decoder's bytes on the GPU" below). G2 alone made new buffers every frame, which cost 61 to 78 ms.
6. No language change was needed. A 1D grid of `n * n` threads, with `x = i % n` and `y = i / n`, covers the 2D image, and every write uses the race rule's `i * K + c` form.
7. 64-bit integers cost about 2.2 times as much as 32-bit ones here. The G0 measurements did not measure this; see the table.

## Setup

1. The Mac mini's Apple M5 Pro, macOS 27.0, Xcode 27.0.
2. The data: the Stanford "Lego Knights" rectified grid, as in stage 0, scaled to 960 by 960 with `ffmpeg`. The data stays off the repository.
3. The sweep: 25 candidate disparities (`reach` 12), and a 5 by 5 cost window (`radius` 2), as in stage 0's `sweep_window.png`.
4. Build: `lsc build examples/eye-contact/plane_sweep_gpu.lsc --memory 4_gib`. The CPU reference and the packed views need more than the default 64 MiB.
5. Time: `clock.nowMs()` around the `gpu.run` calls. The first call of a process includes compiling each pipeline, so it is a warm-up and is not counted.

## The steps

Each step kept the output byte-identical to the CPU sweep.

| Step | Kernel runs per frame | Frame time |
|---|---|---|
| 1. A direct port: one cost kernel and one choice kernel per disparity, plain `int` (64-bit on the GPU) | 50 | 143 ms |
| 2. Every value in a range that fits 32 bits | 50 | 65 ms |
| 3. One run computes all 25 disparities' costs, and one run chooses | 2 | 32 ms (one sample) |
| 4. The window sum split into a row pass and a column pass | 3 | 31 to 38 ms (three samples) |
| 5. One `uint32` per pixel, packing R, G and B, so one read gives three channels | 3 | median 25 ms (ten samples) |

1. Step 2: the checker warns on a plain `int` in a `gpu` function, since MSL gives it `long`. Ranged types such as `int in 0..2040` become 32-bit `int`. Each `.min` that restates a bound, such as `(sr + r).min(2040)`, only lets the checker prove the range; it changes no value.
2. Step 3: the costs of all 25 disparities go in slots `p * 25 + (k + 12)`, 92 MB at 960². The choice kernel takes the first disparity, from `-reach` up, with a strictly lower window sum, which is the CPU sweep's rule.
3. Step 4 did not help on its own: the window has 25 cells, and the second pass costs one more run.
4. Step 5 cut the cost pass from about 13 ms to about 6 ms: 200 reads per pixel instead of 600.

## G3: the full frame

G3 adds `r <= buffer.upload(xs)`, which replaces an existing buffer's contents ([docs/g1-gpu.md](g1-gpu.md), "Running a kernel on the GPU (G1)", item 3.4). The example now makes its four GPU buffers once, and each frame does five things:
1. it packs the eight views into one `uint32` per pixel, on the CPU;
2. it uploads them into the existing views buffer;
3. it runs the three kernels;
4. it downloads the colors;
5. it converts them to `Bytes`.

| Part of the frame | Time, ten frames |
|---|---|
| The full frame | 28 to 36 ms, median 29 ms |
| Packing the views (LightScript, on the CPU) | 12 to 13 ms |
| `buffer.upload` of 29.5 MB | 0 to 1 ms |
| The three kernels | 12 to 19 ms |
| `download` of the colors | 0 to 1 ms |
| To `Bytes` | 2 to 3 ms |

1. The full frame meets 33 ms in 8 of the 10 frames. The two slower frames (34 and 36 ms) had slower kernels, 17 and 19 ms. The load average was 2.3 when the run ended, and up to 7.4 over the 15 minutes before.
2. The output still equals the CPU sweep byte for byte.
3. The packing loop takes 13 ms per frame, almost half of it. A camera decoder that delivers packed pixels, or a kernel that unpacks RGB bytes, would remove it. Either is a later step.

## G4: the decoder's bytes on the GPU

G4 adds `GpuBuffer<uint8>`, held on the host as `Bytes` ([docs/g1-gpu.md](g1-gpu.md); the project lead, Oct 2 2026). The example now makes two changes:
1. It uploads the eight views' RGB bytes as they come from `ffmpeg`, joined with `Bytes.append`. The kernels read three bytes per sample.
2. It writes the colors into a `GpuBuffer<uint8>`, so `download` gives the output `Bytes` directly.

| Part of the frame | Time, ten frames |
|---|---|
| The full frame | 16 to 24 ms, median 19 ms |
| Joining the views' bytes | 0 to 1 ms |
| `buffer.upload` of 22.1 MB | 0 to 1 ms |
| The three kernels | 15 to 21 ms |
| `download` of the colors | 0 to 1 ms |

1. All ten frames meet 33 ms. The load average was 9.4 when the run ended.
2. The output still equals the CPU sweep byte for byte.
3. The kernels take about 3 ms longer than with packed `uint32` pixels (12 to 19 ms in G3), since each sample is three reads. The two CPU loops that this removes took about 15 ms.

## Frame times over 100 frames, and on the GPU's own clock

The ten-frame medians above come from a Mac mini that other jobs share. This section times 100 frames of the G4 example, after one warm-up, in two ways (Oct 3 2026; load average 3 to 6).

| Measure | p50 | p95 | p99 | min to max |
|---|---|---|---|---|
| The full frame, on the CPU's clock (`clock.nowMs()`) | 11 ms | 20 ms | 22 ms | 10 to 22 ms |
| GPU busy time per frame, on the GPU's clock | 9.8 ms | 16.9 ms | 19.1 ms | 4.5 to 19.3 ms |
| GPU span per frame, first kernel start to last kernel end | 10.4 ms | 18.1 ms | 20.6 ms | 5.1 to 20.8 ms |

1. All 100 frames meet 33 ms, and so does the 99th percentile, on both clocks.
2. The GPU's performance state explains most of the spread. The trace's `gpu-performance-state-intervals` table puts each frame in the state that covers most of its span ([`tools/gpu-trace/frame-state.lsc`](../tools/gpu-trace/frame-state.lsc)). The same three kernels took:
   1. at "Maximum", 43 frames: a median of 9.3 ms of GPU time (6.5 to 9.4 ms);
   2. at "Medium", 45 frames: a median of 10.9 ms (4.5 to 14.4 ms);
   3. at "Minimum", 12 frames: a median of 16.9 ms (14.4 to 19.3 ms).
   Over the run, the GPU spent 483 ms at Maximum, 586 ms at Medium and 249 ms at Minimum. The ten-frame runs above were short, so more of their frames likely ran before the GPU raised its state; that would explain their higher median (19 ms), but those runs were not traced.
3. How the GPU times were measured, with no change to the program:
   1. `xcrun xctrace record --template 'Metal System Trace' --launch -- <binary>`, with the example changed to 101 frames and no CPU reference.
   2. `xcrun xctrace export --input <trace> --xpath '/trace-toc/run[@number="1"]/data/table[@schema="metal-gpu-intervals"]'`.
   3. [`tools/gpu-trace/intervals.lsc`](../tools/gpu-trace/intervals.lsc) keeps this process's intervals with their command buffers. [`tools/gpu-trace/frames.lsc`](../tools/gpu-trace/frames.lsc) groups three command buffers (three `gpu.run` calls) per frame and prints the percentiles. On Oct 3 these tools were perl scripts; the LightScript ports print the same output for the same input.
   4. The trace held 303 command buffers, which is 101 frames of three.

## At camera rate: one frame every 33 ms

A live call delivers one frame every 33 ms, and the GPU sits idle between frames. This run starts each of 101 frames 33 ms after the last (`clock.sleepMs` for the rest of the 33 ms), and leaves out the warm-up frame (Oct 3 2026; load average 3 to 4).

| Measure | p50 | p95 | p99 | min to max |
|---|---|---|---|---|
| The full frame, on the CPU's clock | 22 ms | 29 ms | 31 ms | 18 to 34 ms |
| GPU busy time per frame | 19.1 ms | 24.5 ms | 25.5 ms | 15.6 to 28.2 ms |
| GPU span per frame | 20.4 ms | 25.7 ms | 27.3 ms | 16.4 to 29.6 ms |

1. ❗ At camera rate, the GPU stayed at its "Minimum" performance state for all 100 frames. The idle time between frames keeps it there, so a frame takes about twice the GPU time it takes back to back (median 19.1 ms, against 9.8 ms).
2. 99 of the 100 frames met 33 ms. The slowest took 34 ms. The margin at p99 is 2 ms.
3. So the back-to-back medians above (11 ms over 100 frames) do not describe a live call. This section does.
4. Ways to win back margin, not yet tried:
   1. less GPU work per frame: fewer candidate disparities than 25, or a smaller window than 5 by 5;
   2. the plane loop over fewer pixels: compute costs at half resolution and choose at full resolution;
   3. keeping the GPU busy between frames, which costs power and heat on a laptop. Metal has no public call to set the performance state.

## At camera rate, with BGRA views

Since a later change, the example reads its views as BGRA, 4 bytes per pixel, as a camera capability would deliver them (the project lead). The same camera-rate run, 101 frames one every 33 ms with the warm-up left out (Oct 3 2026; load average 1.8 to 3.1):

| Measure | p50 | p95 | p99 | min to max |
|---|---|---|---|---|
| The full frame, on the CPU's clock | 24 ms | 27 ms | 28 ms | 18 to 28 ms |
| GPU busy time per frame | 18.9 ms | 22.2 ms | 23.0 ms | 13.7 to 23.3 ms |
| GPU span per frame | 20.2 ms | 23.3 ms | 24.5 ms | 14.5 to 24.9 ms |

1. All 100 frames met 33 ms on both clocks. The GPU p99 is 23.0 ms of busy time and 24.5 ms of span.
2. The GPU stayed at "Minimum" for 96 of the 100 frames, and at "Medium" for 4.
3. The CPU-clock and GPU-clock runs are two runs, the first untraced. The `rgb24` numbers above come from earlier runs at a different load, so the two tables do not show that BGRA is faster or slower.

## Next

1. Fewer `.min` restatements: a range-narrowing rule for loop counters would remove most of them. This is the project lead's call, in https://github.com/pacific-pbc/lightscript/issues/283.
2. Win back margin at camera rate: try the three ways in "At camera rate", item 4, and time each the same way.
