---
kind: behaviour
fix: none
pr: 8096
---

# A timed wait whose monotonic clock cannot be read fails at once, rather than time out early or never

From `lsc/proc-os-wait-clock`.

1. What changed. Every built-in wait that takes `timeout_ms:` reads the
   monotonic clock to set its deadline and to check it. A read that
   failed used to count as time 0: a deadline set from it ended its wait
   at once when the clock read again, and a clock that stayed unreadable
   never ended the wait. Now such a wait ends at once with
   `OtherIoError("the monotonic clock could not be read")`: `s.read`,
   `s.write`, `p.wait`, `p.waitTree`, `proc.output`, `net.connect`,
   `net.unix`, `l.accept`, `w.next`, `signals.next`, `fs.lock`, a
   Reader's reads,
   and `fs.writeText` to a FIFO while it waits for a reader.
   `ch.receive(timeout_ms:)` and `s.acquire(timeout_ms:)`, whose one
   error is `TimedOutError`, give that at once. `clock.sleepMs`, which
   has no error, ends at once, and the process writes one line on
   standard error, once, at that first sleep, from a thread of its own so
   that a full stderr holds neither the sleep nor the program's end (a
   program that ends before that thread writes, or whose stderr stays
   full, loses the line):
   `lsc: the monotonic clock could not be read: clock.sleepMs ended
   early`. A `select`'s `await clock.sleepMs(n)` arm is a sleep too: it
   ends at once, and the line comes if the select takes that arm. What
   is ready when the call starts is still taken, and a
   deadline of 0 or less, which needs no clock, still gives "timed out".
   A lookup with no deadline (an untimed `net.connect(host, port)`,
   `net.sendUdp`) resolves as before. Native only; node reads its own
   clock.
2. What they see. Nothing, on a machine whose clock reads: Linux and
   macOS answer CLOCK_MONOTONIC from memory the kernel maps. A process
   whose sandbox refuses the clock's system call now gets the error
   above where its timed waits misbehaved silently.
3. Who it hits. No program in this repo or its consumers was seen to
   meet a failed clock read.
4. What to do. Nothing. Handle the `OtherIoError` as any I/O failure.

## Behaviour change

A built-in wait with `timeout_ms:` whose monotonic clock cannot be read
fails at once with `OtherIoError("the monotonic clock could not be
read")` (or `TimedOutError` for `ch.receive` and `s.acquire`), and
`clock.sleepMs` ends at once with one line on standard error (next
release). Before, such a wait timed out early or never ended.

Not loud: ☑️ whether the clock can be read is a fact of the machine at
run time, which no compile error can see, and every call's type is
unchanged.
