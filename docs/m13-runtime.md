# M13 runtime

The compiler recognizes `signals` as a root capability. `signals.next()`
returns `String | null` and requires `<=`, including through helpers that hold
the capability. Main initializes signal capture before heap reservation,
stack reservation, argument copies, and scheduler workers. Programs without
the capability omit that initialization.

## Signal delivery

Startup blocks SIGHUP, SIGINT, SIGQUIT, and SIGTERM (SIGQUIT unless the
program started with it blocked, which stays so). All scheduler threads
inherit that mask. One dedicated native thread uses `sigsuspend` to accept
these signals: SIGHUP, SIGINT and SIGTERM through the capture's handler
(one the program started with ignored stays ignored), SIGQUIT by the
action it started with (by default an end) until `signals.capture("quit")`
installs the same handler for it. Its handler writes one byte to a
nonblocking, close-on-exec pipe and preserves `errno`. It neither
allocates nor locks.

The handler masks all four event signals, SIGQUIT's capture too.
`sigsuspend` restores the blocked mask before it returns. The delivery
thread drains the byte before its next call to `sigsuspend`. Thus the
pipe contains at most one byte, even during a signal flood. Repeated HUP
deliveries cannot fill the pipe and cause a later TERM write to fail.

The delivery thread and consumers share the descriptor runtime lock.
They drain the pipe into a four-entry FIFO before any dequeue. An event
already present in that FIFO absorbs another delivery of the same kind.
The shared drain also prevents an earlier duplicate from appearing after
its event was consumed. As with native standard signals, the operating
system can merge signals that remain kernel-pending; the FIFO preserves
observed delivery order.

`signals.next()` parks through the existing scheduler readiness interface.
Its pending request counts as external activity. Neither CPU workers nor
I/O workers block on the signal. Delivery completes pending requests and
wakes their tasks. Returned names share immutable strings with permanent
references, so signal consumption requires no heap allocation.

`signals.stop()` ends consumption without a wait operator. Under the same
descriptor lock, it sets a permanent stopped flag, discards queued events,
and completes every pending signal request with null. Concurrent and later
requests observe that flag before they can park. Repeated stops are harmless.
It also puts back the default actions, so a later signal takes its
default; one that came before the stop is dropped. A signal the program
started with ignored stays ignored. SIGINT's default, and SIGQUIT's,
comes back at a `terminal:` child's reap if one lives. SIGQUIT's comes
back only where `signals.capture("quit")` took it, and as a secret
read's handler while one has the terminal quiet.

The signal thread and pipe remain alive until process exit. This avoids
writes to a closed or recycled descriptor. The thread sleeps between
deliveries. `proc.start` gives each child the default signal dispositions,
but for one this program started with ignored, which stays ignored, and an
empty signal mask, for both ordinary and detached children.

## Maintained sources and ABI

runtime/signals.lsc contains the implementation, in LightScript, with
runtime/darwin.lsc's and runtime/linux.lsc's system calls; the C runtime
and its generator are gone. It declares the Darwin arm64 and Linux native
signal layouts; the kernel's `struct sigaction` and signal set are the
same on x86_64 and aarch64.

| Function | Contract |
| --- | --- |
| `lsc_signals_init()` | Initialize capture before scheduler threads start. |
| `lsc_signals_next(sequence *out)` | Wait for an event and return one owned string reference, or a zero sequence after stop. |
| `lsc_signals_stop()` | End consumption and wake every pending signal request with null. |
| `lsc_signals_capture_quit()` | `signals.capture("quit")`: SIGQUIT's capture, from now until `lsc_signals_stop`. |
| `lsc_signals_capture_int()` | `signals.capture("int")`: from now on, on Linux, a SIGINT a process sends while a `terminal:` child lives stays an event. |

The fixed acceptance tests remain in `tests/m13.rs`. Additional regressions
in `tests/m13_compiler.rs` and `tests/m13_queue.rs` cover capability checks,
wait syntax, queued duplicates, repeated consumption, scheduler progress,
signal bursts, and inherited child signal state.
`tests/m13_stop.rs` covers the nullable result, stop syntax, repeated stops,
multiple watchers, and signals discarded before and after stop.
