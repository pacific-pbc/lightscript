# C1: the `camera` capability

The design is the project lead's ruling, as the language owner (Oct 3
2026). Code that holds `camera` lists the cameras,
opens one as a `Camera` handle, and reads frames from it.

This doc states what is built. C1 built the language surface in the
checker, as G1 a did for `gpu` ([docs/g1-gpu.md](g1-gpu.md)): `lsc check`
accepts a correct program and gives a precise error for a wrong one. C2a
added a runtime, natively on macOS, with AVFoundation ("The camera runtime
(C2a)"), and C2b compiled the camera calls natively on macOS ("The camera
calls (C2b)").

Today every target refuses a program that uses `camera`, macOS included
("Where it builds"). The no-C work deleted the Objective-C
runtime, its header, its checked-in LLVM and its tests. macOS refuses
`camera` until the camera milestone (planned, not yet scheduled), and
its refusal names `--unstable-macos-camera`, the camera's opt-in. The two
C2 sections below record the design that milestone starts
from.

## Types

1. The built-in structs. Each is a reserved name, as `GpuError` is: `` `CameraFrame`
   is defined twice ``. No struct, enum, alias, function or type parameter
   may take one of these names.
   1. `CameraFormat(width: int in 1..8192, height: int in 1..8192, fps: int
      in 1..240)`: a size and a frame rate.
   2. `CameraBudget(maxWidth: int in 1..8192, maxHeight: int in 1..8192,
      maxFps: int in 1..240, maxOpen: int in 1..64)`: the largest format
      and the number of cameras open at once that a narrowed `camera`
      allows (item 2.3).
   3. `CameraInfo(id: String, name: String, formats: List<CameraFormat>)`:
      one camera, from `camera.list()`.
   4. `CameraFrame(bytes: Bytes, width: int in 1..8192, height: int in 1..8192,
      timeNs: int, dropped: int in 0..9223372036854775807)`: one frame.
      1. The ruling writes `dropped: int in 0..`. The language has no open
         range, so the checker writes the upper bound as the largest `int`.
         A program reads `frame.dropped` as a non-negative `int`.
   5. `CameraError(message: String)`: the error of every camera call.
2. `Camera` is a handle, like `Stream` (M8, [docs/m8-processes-sockets.md](m8-processes-sockets.md)).
   1. It is not a struct and has no fields. The checker models it as its
      own type, `Type::Camera`.
   2. A struct literal is an error: `` `Camera` is a handle, not a struct:
      open one with `cam <= camera.open(id, format)` ``.
   3. A field access is an error: `` a `Camera` is a handle and has no
      fields: read a frame with `frame <= cam.next()` ``.
   4. A handle can be a parameter, a result, a local, a struct field or a
      list element.
   5. Its methods are `next()` and `close()`. Any other is an error: ``
      `read` is not a method of a `Camera` handle, which has only `next()`
      and `close()` ``.
3. The frame type is `CameraFrame`, not `Frame` as the design ruling
   wrote. `Frame` clashed with a camera app's own `Frame` type
   and with the `frames` benchmark task
   (the project lead, Oct 3 2026).

## The capability

1. `camera` is a root capability, as `gpu` is.
   1. `fn main[camera, log]()` requests it. A function that lists, opens
      or reads a camera lists `camera`, and a call passes it as it passes
      any capability ([docs/m5-capabilities.md](m5-capabilities.md)).
   2. No import binds the name `camera`.
   3. A function that holds `camera` may be called with or without `<=`,
      as one that holds `proc` or `gpu`.
   4. `lsc caps --target node` prints it among `main`'s capabilities, as it
      prints `gpu`, and then reports that the program does not build for
      node.
2. Narrowing, in a call's capability list only, as `proc.only(path)` and
   `gpu.budget(...)`. The caller must hold `camera`: `` `main` does not hold
   `camera` ``.
   1. Each narrowing is a capability-list value expression:
      `f[camera.only(["front"]), log]()`.
   2. `camera.only(ids)`, with `ids: List<String>`: the camera ids that the
      callee may list and open. Anything else is an error: `` `camera.only`
      takes a `List<String>` of camera ids, not `String` ``. So a glob
      string such as `"*"` is an error.
   3. `camera.budget(CameraBudget(...))`. A field that the checker cannot
      prove in its range is the ordinary error: ``cannot prove that the
      value fits in `int in 1..240`: it is in 1000..1000``.
   4. The runtime meaning of both narrowings, such as how nested
      narrowings combine, is C2's, under the design ruling.

## The calls

Each call needs `camera`, waits with `<=` as I/O does, and gives an error
union with `CameraError`. `now cam.close()` is the exception: it changes
the handle, waits for nothing and gives nothing.

1. `infos <= camera.list()` gives `List<CameraInfo> | CameraError`.
2. `cam <= camera.open(id, CameraFormat(...))` gives `Camera |
   CameraError`. `id` is a `String`. A format field outside its range is
   the ordinary range error.
3. `frame <= cam.next()` gives `CameraFrame | CameraError`.
4. `now cam.close()` closes the handle. It needs no `camera`, as `now
   s.close()` needs none for a `Stream` (M8).
5. Without the capability, the error names the call and the function:
   1. `` `camera.list` needs `camera`; `main` does not hold it ``;
   2. `` `camera.open` needs `camera`; `f` does not hold it ``;
   3. `` `next` needs `camera`; `read` does not hold it ``.
6. Without `<=`:
   1. `` `camera.list` waits for the camera; write `infos <= camera.list()`
      ``;
   2. `` `camera.open` waits for the camera; write `cam <= camera.open(id,
      format)` ``;
   3. `` `next` waits for the camera; write `frame <= cam.next()` ``, with
      the receiver's name in place of `cam`.
7. `close` without `now` is the language's error for a call that changes
   its receiver: `` `close` changes its receiver; write `now h.close()` ``.
   `<= now cam.close()` is `nothing to wait for`, and `now cam.next()` is
   the error that says to remove `now`.

## Handle semantics

This section is the contract that C1 set and C2 builds (the project lead,
Oct 3 2026). "The camera calls (C2b)" says how.

1. Copying a `Camera` copies the handle: the copies name the same open
   camera.
2. Each frame goes to exactly one `next`.
3. `CameraFrame.dropped` counts the frames that no `next` received.
4. `now cam.close()` twice does nothing the second time.
5. The runtime closes every open camera at the end of the program.
6. `next` after `close` gives `CameraError("camera closed")`.
7. A frame that does not fit the program's memory budget gives
   `CameraError("out of memory budget")`.

## Where it builds

1. `lsc check` accepts a correct program that uses `camera` on every
   target.
2. A program uses `camera`, by G1a's rule (the project lead, Oct 3 2026),
   when a function lists it, when it calls `camera.list`, `camera.open`,
   `next` or `close`, when it narrows `camera`, or when a value, parameter,
   result or struct field holds a `Camera` handle
   (compiler/lsc2/refusals.lsc, `cameraRefusal`).
   1. A plain `CameraFormat`, `CameraBudget`, `CameraInfo`, `CameraFrame`
      or `CameraError` value is data, and no target refuses it, as none
      refuses `GpuBudget`.
   2. C1 refused every program that named a camera struct too, and natively
      it refused every camera program with `` `camera` is checked but not
      yet compiled (C1) ``. C2b removed both.
3. No target builds a program that uses `camera`. From C2b until
   the no-C work, a native build on macOS did; macOS now refuses it until
   the camera milestone.
4. Every target but arm64 macOS refuses it with `` the camera capability
   needs macOS (AVFoundation); this target has no camera backend ``. That
   is the node target and every native build for another target
   (compiler/lsc2/refusals.lsc, `cameraRefusal`, which build.lsc's
   `buildCameraRefusal` calls). `lsc build` and `lsc run` refuse it
   before code generation. The text is unchanged from when macOS had a
   backend.
5. A native build for arm64 macOS refuses it at the same place, and the
   refusal names the camera's opt-in, `--unstable-macos-camera`, which
   `lsc build` and `lsc run` take before the first source, for `--target
   arm64-macos`. (`lsc ir` took it too; it is gone with the Rust lsc,
   docs/upgrading/next/the-rust-lsc-is-gone.md.)
   1. Without the flag: `` the camera on macOS is unstable and off by
      default: pass `--unstable-macos-camera` to `lsc build` or `lsc run` ``.
   2. With it: `` `--unstable-macos-camera` has nothing to switch on yet:
      the macOS camera route is not built, so no build can use the camera
      until it lands ``. No build
      generates camera code yet, so the flag lifts no refusal until the
      route lands, and then it links the camera unit in.
   3. In a build for any other target, the flag is an error that names the
      target, before any source is read: `` `--unstable-macos-camera` works
      only in a build for arm64 macOS, and this one is for x86_64 Linux:
      drop the flag `` (or `` `--target node` ``, and so on). It is never a
      silent no-op. On arm64 macOS a program that does not use `camera`
      builds with the flag as it does without it.
   4. `lsc check` takes no such flag: it checks a camera program for every
      target, as item 1 says.
   5. The flag goes once the canary passes on a USB camera across two macOS
      builds and the review approves; passing it is then an error, with an
      upgrade-guide entry. It adds no restriction while
      it exists, so it has no entry now.

## The camera runtime (C2a)

The rulings of the reviewer and the project lead for C2a (Oct 3
2026). The runtime was `src/runtime-camera.m`, behind the plain C header
`src/runtime-camera.h`. C2a built the runtime and its synthetic tests; C2b
added the calls ("The camera calls (C2b)"), and replaced C2a's per-camera
wake pipe with a ready word and runtime-io's shared wake pipe. This section
states the runtime as C2b left it.

The no-C work deleted these files, and
macOS refuses `camera` until the camera milestone:

- `src/runtime-camera.m` and `src/runtime-camera.h`
- `src/runtime-camera-macos-arm64.ll` and `src/runtime-camera-macos-x86_64.ll`
- `tests/camera/runtime_camera_test.m` and `tests/camera/runtime_camera_test.h`
- `tests/camera/device_test.m`

`tools/generate-runtime.lsc` no longer has a `camera` unit, and `lsc`
links no camera module or framework. Of item 11's tests, only E5 (item
11.5) stays.

1. The file and the boundary.
   1. `src/runtime-camera.m` is Objective-C, compiled with `-fobjc-arc` and
      `-fobjc-arc-exceptions`. It uses AVFoundation, CoreMedia and
      CoreVideo, and never Metal. Its header has only C types and opaque
      handles: `lsc_camera_*` functions that take a packet struct. The FFI
      doc's boundary rule 5, item 4, allows this second `.m` file.
   2. Its LLVM is generated and checked in:
      `lsc run tools/generate-runtime.lsc camera` writes
      `src/runtime-camera-macos-arm64.ll` and
      `src/runtime-camera-macos-x86_64.ll`. `tests/runtime_regeneration.rs`
      checks them against the `.m` when the clang and the SDK of their first
      line are present.
   3. `lsc` links that module, with `-framework AVFoundation -framework
      CoreMedia -framework CoreVideo -framework Foundation`, only into a
      program whose IR names an `lsc_camera_*` function, and only on macOS
      (`lib.rs`, `runtime_modules`).
   4. Stack and suspension: every entry but `lsc_camera_ready` runs on a
      system stack, and none suspends a task. `lsc_camera_list` and
      `lsc_camera_open` can block: open starts the session, and it can wait
      for the permission prompt. So C2b calls both on an I/O worker.
      `lsc_camera_ready` is a poll function, which runtime-io's readiness
      thread calls.
   5. Memory: each open camera holds one slot of width * height * 4 bytes
      from `malloc`, outside the heap budget. `lsc_camera_open` reports the
      size in `slot_bytes`, and C2b reserves that much of the program's
      memory budget while the camera is open. `next` copies a frame into
      memory that the generated code allocates from the program's memory
      budget. The `.m` allocates no LightScript value and keeps no pointer
      into one.
2. Holders.
   1. `camera.only(ids)` is `lsc_camera_only`. A camera must be in the list
      of every holder up to the root, so nested lists give the
      intersection. Ids compare as plain bytes: no glob, no prefix and no
      case folding (E2.3).
   2. `camera.budget(...)` is `lsc_camera_budget`. Each field is the
      smaller of the request and the parent's value, clamped, not refused,
      as for `GpuBudget`. The unnarrowed `camera` holds the types' maxima:
      8192, 8192, 240 and 64.
   3. `maxOpen` counts the cameras open through a holder and through every
      holder above it, until each one closes.
3. `camera.list()` is `lsc_camera_list`.
   1. It reads an `AVCaptureDeviceDiscoverySession` with two device types
      only: built-in wide-angle and external video cameras. It never lists
      a Continuity Camera, by its type or by `isContinuityCamera`.
   2. It lists only the cameras that every `only` list allows. Under an
      empty `only` list it lists nothing and looks at no device (C2b).
   3. Each camera has its id (`uniqueID`), its localized name, and its
      formats within the budget, as exact (width, height, fps) triples.
      1. AVFoundation gives each size a range of frame rates. The runtime
         rounds each end of the range to a whole number. A range lists one
         format: its size at the highest whole rate that the range and the
         budget allow.
      2. A camera with no format within the budget is listed with an empty
         format list.
4. `camera.open(id, format)` is `lsc_camera_open`. It checks, in this
   order:
   1. the id is in every `only` list, else "device not allowed", before it
      looks at any device;
   2. a connected camera has the id, else "device disconnected";
   3. the camera offers exactly that size, at a rate inside one of the
      size's ranges, else "format not supported": a format is refused,
      never clamped (L1.1);
   4. the format is within the budget, else "format over budget";
   5. one more camera fits under each `maxOpen`, else "too many cameras
      open";
   6. the camera permission (item 5).
   7. Then it makes one `AVCaptureSession` for this camera, with an
      `AVCaptureVideoDataOutput` in `kCVPixelFormatType_32BGRA` at the
      opened size, `alwaysDiscardsLateVideoFrames` set, and the camera's
      own serial dispatch queue as the delegate queue. It sets the device's
      active format and frame duration.
   8. If `startRunning` fails, the camera records "camera did not start". A
      session runtime error, an interruption or a disconnection records
      "camera session failed", "camera interrupted" or "device
      disconnected". Every later `next` gives the error, and `close` still
      releases everything.
5. Permission.
   1. The runtime reads `authorizationStatusForMediaType:`. Authorized
      opens. Denied or Restricted gives "camera access not granted".
   2. NotDetermined fails at once: "camera access not granted; run it from
      Terminal with LSC_CAMERA_PROMPT=1 to answer the prompt".
   3. Only when `LSC_CAMERA_PROMPT` is exactly `1` and stdin is a terminal
      (`isatty(0)`) does the runtime call `requestAccessForMediaType:`. It
      waits at most 30 s. A denial or a timeout gives "camera access not
      granted".
   4. The reason: a prompt that an unattended agent or a headless run raised would land
      on a person's screen. The answer would grant the responsible app, such as
      Terminal, and not only this program. So a prompt needs a person at
      the terminal who asked for it (E3).
   5. Nothing touches TCC's database, runs `tccutil`, or adds an
      entitlement (E3.4, E3.5).
6. Frames.
   1. The delegate runs on the camera's serial queue. It calls nothing in
      the LightScript runtime.
   2. It checks that the buffer's width, height and pixel format equal the
      opened format, in one plane. It drops any other buffer, counts it in
      `dropped`, and never copies it.
   3. The slot's size is width * height * 4, computed with checked
      multiplications from the opened format, never from `bytesPerRow`.
      The delegate locks the buffer read-only, copies it row by row without
      the row padding, and unlocks it. It keeps no reference to the sample
      buffer, which AVFoundation releases when the delegate returns.
   4. A lock guards the slot, and `next` takes the same lock. A newer frame
      replaces an unread one, which counts as dropped. AVFoundation's own
      late drops count too.
   5. The delegate sets the camera's ready word, then writes one byte to
      runtime-io's wake pipe ("The camera calls (C2b)", item 2).
7. The frame time, `timeNs`.
   1. `clock.nowMs()` reads `CLOCK_REALTIME` (`lsc.now_ms` calls
      `clock_gettime(0)`). So `timeNs` is nanoseconds on `CLOCK_REALTIME`,
      wall-clock time since the epoch, not a monotonic clock (L1.3).
   2. The runtime converts the sample buffer's presentation time from the
      session's `synchronizationClock` to the host clock
      (`CMSyncConvertTime`, `CMClockGetHostTimeClock`). It subtracts the
      frame's age on the host clock from a `CLOCK_REALTIME` reading taken at
      the same moment.
   3. Fallback: if the presentation time or a conversion is not numeric,
      `timeNs` is the frame's arrival time in the delegate, on
      `CLOCK_REALTIME`.
   4. A step of the wall clock between two frames, such as an NTP
      correction, moves `timeNs` with it, as it moves `clock.nowMs()`.
8. `next` is `lsc_camera_size`, then `lsc_camera_next`, as
   `lsc_gpu_size` and `lsc_gpu_read` are for a download. It gives:
   1. after close, "camera closed";
   2. after a recorded error, that error, at every later call;
   3. with no frame since the last call, no frame: C2b then parks the task
      until the ready word is set;
   4. otherwise the newest frame's bytes, width, height and `timeNs`, and
      `dropped` since the last frame given. A frame is given once.
9. Close is `lsc_camera_close`.
   1. It stops the session and sets the delegate to nil. It runs an empty
      block with `dispatch_sync` on the camera's queue, so that no delegate
      call still runs. Then it frees the slot, sets the ready word, writes
      the wake byte, and gives back the `maxOpen` count. A task parked in
      `next` wakes, and its `next` gives "camera closed".
   2. C2a's per-camera wake pipe, and `lsc_camera_wake_fd`, are gone: C2b
      has one mechanism, the ready word and runtime-io's shared wake pipe
      (C2b ruling 1).
   3. A second close does nothing. A camera's last reference closes it.
      `lsc_camera_close_all` closes every open camera at the end of the
      program. A camera whose open is still starting its session is missed;
      it runs only at exit, where that is accepted.
   4. In `start`, the device's configuration lock is released in
      `@finally`, so an exception while setting the format leaves no device
      locked.
10. One session per camera. Whether eight sessions run at once for eight
    USB webcams is *unverified* until a hand run with real cameras (C2's
    device test).
11. Tests, in `tests/c2_camera.rs`, on macOS, until the no-C work deleted
    all but item 5. `tests/c2_camera.rs` now checks item 5, and that a
    native build and run of `no_device.lsc` and `surface.lsc` is refused
    on every host.
    1. `tests/camera/runtime_camera_test.m`, compiled with the runtime, is
       the synthetic source. It makes `CVPixelBuffer`s in memory from a
       gradient and a frame counter, with rows padded to 64 bytes. It wraps
       them in `CMSampleBuffer`s with known presentation times, and calls
       the delegate on the camera's queue, as AVFoundation does. Its
       scenarios:
       1. frames arrive with the row padding stripped, the ready word and
          the wake pipe signal, and a frame is given once;
       2. a replaced unread frame, and a late drop, count in `dropped`;
       3. a buffer of another size or pixel format, or with no image, is
          dropped, counted and never copied;
       4. `timeNs` follows the presentation times, not the delivery times,
          and falls back to the arrival time;
       5. listing by `only` (exact strings, nested lists) and by budget,
          with a camera whose format list is empty, against made-up
          devices;
       6. the open checks in order, against made-up devices, and the real
          `lsc_camera_open` refusing an id outside the list;
       7. the permission decision, alone: NotDetermined without
          `LSC_CAMERA_PROMPT=1` on a terminal fails at once;
       8. session errors, interruptions and disconnections, from
          notifications posted on stand-in objects;
       9. close while three threads deliver frames and one reads, and a
          double close;
       10. `lsc_camera_close_all`;
       11. C2b's ready word, the three notification paths each waking a
           parked wait, and park, close, wake, release in that order
           ("The camera calls (C2b)", item 8).
    2. The test hook. Nothing in `src/` is a test path. The harness calls
       the Objective-C methods that `lsc_camera_list` and
       `lsc_camera_open` call, and the delegate method that AVFoundation
       calls. Only the test header, `tests/camera/runtime_camera_test.h`,
       declares them. They are not C symbols, so generated code, which
       reaches the runtime only through `lsc_camera_*`, cannot call one.
    3. Ignored by default: the harness under AddressSanitizer and under
       `leaks --atExit` (`cargo test --test c2_camera -- --ignored`).
    4. A program whose IR names `lsc_camera_close_all` links the module
       and the three frameworks, and runs; a program that names nothing
       links none of them.
    5. No file under `tests/camera/` has the extension `.mov`, `.mp4`,
       `.png`, `.jpg`, `.jpeg`, `.heic`, `.raw`, `.bgra`, `.yuv`, `.nv12`
       or `.bin`, in any case, or is over 1 MB (E5.1).
    6. Not tested, since they need a real camera: device discovery, the
       session setup, reading the real permission status, the prompt, a
       real session's notifications, and the conversion from a real
       session's `synchronizationClock` (the harness uses the host clock).

## The camera calls (C2b)

C2b compiled the camera calls natively on macOS, in
`src/codegen/camera_host.rs`, modeled on `src/codegen/gpu_host.rs`. It
follows the C2b plan and the rulings of the project lead and
the reviewer on it (Oct 3 2026). Each call filled a packet of
`src/runtime-camera.h` and ran the `lsc_camera_*` function on a system
stack. The no-C work deleted both code generation files with the runtime,
and the root no longer calls `lsc_camera_close_all`. This section records
the design for the camera milestone.

1. The calls.
   1. `camera.list()` and `camera.open(id, format)` run on an I/O worker,
      through `lsc_system_call_worker`, since open starts a session and can
      wait up to 30 s for the permission prompt. The narrowings, `next`'s
      `lsc_camera_size` and `lsc_camera_next`, and `close` run through
      `lsc_system_call`.
   2. A narrowing, `camera.only(ids)` or `camera.budget(...)`, is a
      `%lsc.cap` node whose text holds the holder object, as a
      `gpu.budget(...)` node holds its budget. The unnarrowed `camera` is a
      null node. The node's last release gives the holder back.
   3. `camera.list()` copies the listing into a `List<CameraInfo>`: each
      id, name and format list. Then it gives the listing back.
   4. `CameraFrame` is built from the C frame: `bytes` is the copy, `Bytes`
      of width * height * 4 BGRA bytes; then `width`, `height`, `timeNs`
      and `dropped`.
   5. At the end of the program, after `main` returns, the root calls
      `lsc_camera_close_all` on an I/O worker, in every program that uses a
      camera call.
2. Waiting for a frame reuses `gpu.run`'s mechanism, not a per-camera fd.
   1. `frame <= cam.next()` calls `lsc_camera_next`. With no new frame, the
      task parks in runtime-io's `lsc_io_poll_wait(camera, lsc_camera_ready,
      deadline)` with no deadline, as `gpu.run` parks. When it wakes, it
      calls `lsc_camera_next` again.
   2. `next` has no timeout: it waits until a frame, an error or close
      (the project lead, C2b ruling 1). Another task can close the camera
      to end the wait.
   3. Each camera's sink has one atomic ready word. `lsc_camera_ready`
      reads it with acquire ordering. It takes no lock and never blocks,
      since the readiness thread calls it under `io_guard`.
   4. The frame callback, `fail` and `close` set the word with release
      ordering, then write one byte to runtime-io's wake pipe. The write
      end comes from `lsc_io_wake_fd`, which `open` gets as `gpu.run` gets
      it, and passes in the open packet's `wake` field. The pipe is
      nonblocking; EAGAIN means a wake is already pending. So the readiness
      thread checks the task at once, not at its next 10 ms tick.
   5. All three notification paths, a session runtime error, an
      interruption and a disconnection, go through `fail`
      (the project lead, C2b ruling 2). A session that did not start goes
      through it too.
   6. `lsc_camera_next` clears the word under the sink's lock while it takes
      the frame, so a frame that arrives during the copy sets it again. It
      also clears it when it finds no frame. After an error or close the
      word stays set, so every task parked on the camera wakes and gets
      the error.
   7. A wake can be stale: two tasks wait, one frame arrives, and one task
      takes it. The other's `next` finds no frame, clears the word, and
      parks again.
3. Lifetime. A parked task holds a reference to the `Camera` handle until
   it wakes, so `lsc_camera_release` never runs while a wait polls the
   camera (C2b ruling 3).
   1. `next` takes its own reference to the handle's runtime buffer before
      `lsc_camera_size`, and releases it only after the last
      `lsc_camera_next`, as `gpu.run` holds its `GpuBuffer` arguments across
      its wait. The handle's drop, which gives the camera back, cannot run
      before that release.
   2. A close from another task does not free the camera object: close
      frees the slot, and the object lives until the last reference goes.
4. Values.
   1. A `Camera` handle is a runtime buffer of two pointers: the camera
      object and its memory reservation (item 5). Copying a handle retains
      the runtime buffer, so every copy names one camera. The last release
      runs the drop, which gives the camera back with `lsc_camera_release`
      on an I/O worker, since a camera's last reference closes it. The drop
      also gives back the reservation, if close has not.
5. Memory.
   1. `open` reserves the camera's `slot_bytes`, width * height * 4, from
      the program's memory budget, as a runtime buffer that the handle
      holds. If the budget has no room, `open` gives the camera back, which
      closes it, and gives `CameraError("out of memory budget")`.
   2. `now cam.close()` gives the reservation back, with an atomic exchange,
      so a second close, or a close from another copy, gives nothing back
      twice.
   3. Each `next` allocates its frame's `Bytes` from the budget before its
      first `lsc_camera_next`, as `download` allocates its copy. If the
      budget has no room, `next` gives `CameraError("out of memory
      budget")`.
   4. The listing's copy, in `camera.list()`, allocates as a list literal
      does: if the budget has no room, the program stops with the
      out-of-memory error, as for any list literal.
6. Where it built: natively on macOS. The build refusal narrows to G1a's
   rule ("Where it builds"). Today no target builds it.
7. What a test could run without a camera, until the no-C work deleted
   items 7.1, 7.2, 8 and 9 with the runtime. No LightScript program can reach
   the synthetic source: no injection path exists in `src/`. So:
   1. `lsc build` of `tests/camera/surface.lsc` and
      `tests/camera/no_device.lsc` links the camera module and its
      frameworks. Neither test runs `surface.lsc`, which would look at the
      Mac's cameras.
   2. `tests/camera/no_device.lsc` runs end to end: under
      `camera.only([])`, nested in a `camera.budget(...)`, `camera.list()`
      is empty without looking at a device, and `camera.open` is refused
      with "device not allowed" before it looks at one.
   3. `next`, the wait and `close` from LightScript need an open camera, so
      only the C harness and the device test run them.
8. The C harness, `tests/camera/runtime_camera_test.m`, stands in for
   runtime-io: its own nonblocking pipe is the wake pipe, and a parked wait
   is a thread that checks `lsc_camera_ready` and then waits on the pipe
   with no tick, so only the wake byte ends a wait. C2b's scenarios:
   1. `ready`: the word is set by a fresh frame, an error and close, each
      with a wake byte; `next` clears it when it takes a frame or finds
      none; it stays set after an error or close.
   2. `notified`: a session runtime error, an interruption and a
      disconnection, each posted while a wait is parked; each wait wakes
      and gets its error.
   3. `parked`: park, close, wake, release, in that order, checked by step
      numbers. Under AddressSanitizer, a poll of a released camera would be
      a use after free.
   4. The opt-in test runs every scenario under AddressSanitizer and under
      `leaks --atExit`.
9. The device test, `tests/camera/device_test.m`, through
   `a_virtual_camera_gives_ten_frames` in `tests/c2_camera.rs`.
   1. It is `#[ignore]`d, and does nothing unless
      `LSC_CAMERA_DEVICE_TEST=1`. A person at the Mac mini runs it, with a
      virtual camera running.
   2. It opens a camera only if its `modelID` or `manufacturer` equals a
      value on its virtual-camera list, or the exact `modelID` in
      `LSC_CAMERA_DEVICE_MODEL`; never on a name.
   3. It prints counts, the format, and the opened camera's id, never a
      name. It saves no frame.
   4. It reads 10 frames through `lsc_camera_open`, `lsc_camera_next` and
      `lsc_camera_ready`, and checks each frame's size and that `timeNs`
      rises.
   5. The list's values for OBS Virtual Camera are *unverified*: no virtual
      camera was installed when it was written.

## Consent

No face, clip or frame from a camera enters the repository. C2's tests use
a synthetic source, never a real camera's output.

## Tests

1. `tests/errors/c1-*.lsc`: one case per checker error above.
   1. `c1-list-needs-camera`, `c1-open-needs-camera` and
      `c1-next-needs-camera`: a call without the capability.
   2. `c1-list-wait`, `c1-open-wait` and `c1-next-wait`: a call without
      `<=`.
   3. `c1-close-needs-now`: `close` without `now`.
   4. `c1-handle-literal`, `c1-handle-field` and `c1-handle-method`: a
      struct literal of `Camera`, a field access, and another method.
   5. `c1-only-string`: `camera.only("*")`.
   6. `c1-budget-fps` and `c1-format-range`: a `CameraBudget` and a
      `CameraFormat` field out of its range.
   7. `c1-budget-not-held`: a narrowing by a caller that does not hold
      `camera`.
   8. `c1-error-reserved`: `struct CameraFrame:`.
2. `tests/camera/surface.lsc` uses every call, both narrowings, `now
   cam.close()` twice, a match on `CameraFrame | CameraError`, the fields of a
   `CameraFrame` and a `CameraInfo`, a handle copied into a struct, and
   `camera.list()` under `camera.only([...])`. `tests/c1_camera.rs` checks
   that each program in `tests/camera/` passes `lsc check` with no
   warnings, and that the node target and a native `lsc build`
   and `lsc run` on every host, macOS included, refuse it with item 4 of
   "Where it builds", or on arm64 macOS item 5.1 without the flag and 5.2
   with it. It checks the same for a program that only lists `camera`, or
   only names `Camera`, and that `--unstable-macos-camera` on any other
   target is item 5.3's error for a camera program and a plain one alike,
   while `lsc check` with it fails as it did before the flag. It checks
   that plain camera data builds and runs, natively and on node, and that
   `lsc caps` lists `camera`.
3. The Rust lsc's unit tests in `src/check/camera.rs` (each of the six
   names reserved as a struct, an alias, a function and a type parameter,
   `close` and `next` with the wrong marker, each host and flag giving
   item 4's or item 5's text) went with the Rust lsc
   (docs/upgrading/next/the-rust-lsc-is-gone.md).
4. `tests/compiler_lsc2_driver.rs`: `lsc build` and `lsc run` refuse
   at the camera use's place, for each camera use, `fn main[camera]():
   pass` included: with item 4's text for this host's target, and for
   `--target arm64-macos` with item 5.1's or 5.2's text. The flag on any
   other target is item 5.3's error.
