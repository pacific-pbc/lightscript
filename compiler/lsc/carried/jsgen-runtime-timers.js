// ---------------------------------------------------------------------
// The capabilities a library export can take as well as a program's
// `main` (docs/j1-js-backend.md, "Capabilities across a library export"):
// `clock.nowMs`, `random`'s operations, the host operations that park a
// task, and the timers that `sleepMs`, `within` and a timed receive use.
// Both builds carry this file. What
// differs per build is a hook each build defines:
// 1. `$clockHeld()` and `$randomHeld()`: a program checks the root that
//    `main` was granted (jsgen-runtime-caps.js); a library checked the
//    capability object at the export's entry, and does nothing here;
// 2. `$randomSource(buffer, n)`: fills the first `n` bytes of `buffer`
//    from the host's CSPRNG, and `$randomFailed(e)` is what a draw gives
//    when that throws `e`: a program's `IoError` (L3.2), while a
//    library's throws it on, which fails the call's task (`$jsFault`),
//    until a library's draw gives its `IoError` too;
// 3. `$timersArm()`: called whenever the head of the timer list may have
//    changed. A program arms its timeout only when it has nothing else to
//    run (`$hostIdle`), so its hook does nothing; a library arms one
//    captured `setTimeout` for the head at once, since it returns to its
//    host after every slice;
// 4. `$timerCallback`, the armed timeout's callback.
// ---------------------------------------------------------------------

const $setTimeout = globalThis.setTimeout;
const $clearTimeout = globalThis.clearTimeout;
const $dateNow = globalThis.Date.now;

// `clock.nowMs()`: milliseconds since the Unix epoch, as native's
// `clock_gettime(CLOCK_REALTIME)` cut to whole milliseconds, kept in
// `0..9223372036854` as native's `@lsc.now_ms` keeps it: the checker types
// it so.
function $clockNowMs(safe) {
  $clockHeld();
  const now = $dateNow();
  const ms = now < 0 ? 0 : now > 9223372036854 ? 9223372036854 : now;
  return safe ? ms : $BigInt(ms);
}

// Random bytes: a pool filled by the build's `$randomSource` (a program's
// fill from node's crypto module, captured at load; a library's,
// jsgen-runtime-library.js), read by index through a `Uint8Array` over the
// same buffer.
const $randomPoolSize = 4096;
const $randomBuffer = new $ArrayBufferCtor($randomPoolSize);
const $randomBytes = new $Uint8ArrayCtor($randomBuffer);
let $randomUsed = $randomPoolSize;

function $randomWord64() {
  if ($randomUsed + 8 > $randomPoolSize) {
    $randomSource($randomBuffer, $randomPoolSize);
    $randomUsed = 0;
  }
  let v = 0n;
  for (let i = 0; i < 8; i++) v = (v << 8n) | $BigInt($randomBytes[$randomUsed + i]);
  $randomUsed += 8;
  return v;
}

// `random.int(lo, hi)`: native's `@lsc.random_int` (runtime-capabilities.ll)
// exactly: unsigned 64-bit arithmetic, rejection below the threshold, so
// every value in `lo..hi` is equally likely.
function $randomInt(lo, hi, safe) {
  $randomHeld();
  const range = $bigAsUintN(64, hi - lo + 1n);
  const full = range === 0n;
  const divisor = full ? 1n : range;
  const threshold = $bigAsUintN(64, -range) % divisor;
  let bits;
  do {
    try {
      bits = $randomWord64();
    } catch (e) {
      return $randomFailed(e);
    }
  } while (bits < threshold);
  const offset = full ? bits : bits % divisor;
  const v = $bigAsIntN(64, lo + offset);
  return safe ? $Number(v) : v;
}

// S1-09: `random.bytes(n)`, `random.token(bytes: n)` and
// `random.hex(bytes: n)`. Each draws `n` fresh bytes from `$randomSource`.
// The bytes go straight into a new buffer, never through the
// `random.int` pool, so no copy of a secret stays in the pool. The checker
// proved `n` in 0..65536.
function $randomFill(n) {
  const buffer = new $ArrayBufferCtor(n);
  if (n > 0) $randomSource(buffer, n);
  return new $Uint8ArrayCtor(buffer);
}

function $randomOpBytes(n) {
  $randomHeld();
  let u8;
  try {
    u8 = $randomFill(n);
  } catch (e) {
    return $randomFailed(e);
  }
  return $bytesMake({ __proto__: null, u8, used: n }, n);
}

// The 2n lowercase hex digits, as `b.hex()` writes them. The token and
// the hex zero their bytes once written, as native leaves none behind.
function $randomOpHex(n) {
  $randomHeld();
  let u8;
  try {
    u8 = $randomFill(n);
  } catch (e) {
    return $randomFailed(e);
  }
  let s = "";
  for (let i = 0; i < n; i++) {
    const b = u8[i];
    s += $hexDigits[b >> 4] + $hexDigits[b & 15];
    u8[i] = 0;
  }
  return s;
}

// base64url with no padding (RFC 4648, section 5): (4n + 2) / 3
// characters, as native's `lsc.random_token`.
const $base64UrlDigits = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

function $randomOpToken(n) {
  $randomHeld();
  let u8;
  try {
    u8 = $randomFill(n);
  } catch (e) {
    return $randomFailed(e);
  }
  const d = $base64UrlDigits;
  let s = "";
  let i = 0;
  for (; n - i >= 3; i += 3) {
    const a = u8[i];
    const b = u8[i + 1];
    const c = u8[i + 2];
    s += d[a >> 2] + d[((a & 3) << 4) | (b >> 4)] + d[((b & 15) << 2) | (c >> 6)] + d[c & 63];
  }
  const rest = n - i;
  if (rest !== 0) {
    const a = u8[i];
    const b = rest === 2 ? u8[i + 1] : 0;
    s += d[a >> 2] + d[((a & 3) << 4) | (b >> 4)];
    if (rest === 2) s += d[(b & 15) << 2];
  }
  for (let j = 0; j < n; j++) u8[j] = 0;
  return s;
}

// Operations that need node's event loop to call back: a `Stream` read or
// write. Each also counts in `$hostPending`.
let $loopPending = 0;

function $hostStart(t, loop) {
  $hostPending += 1;
  t.root.pending += 1;
  if (loop) $loopPending += 1;
}

function $hostEnd(t, loop) {
  $hostPending -= 1;
  t.root.pending -= 1;
  if (loop) $loopPending -= 1;
}

// A host callback wakes `t`: it joins the tail of the run queue, and the
// scheduler runs at once, from this callback's shallow stack. A program
// shares its thread with no other host code, so no slice needs a later
// callback, which node cannot run under the poisoned prelude. A library's
// slice returns to its host after 1,000 steps or 5 ms, and the next one
// goes through `$scheduleSlice`, as an export call's does.
//
// A library's call can end while one of its tasks still waits on a host
// operation: a JS method's throw in another of its tasks drops them all
// (`$rootFault`, which leaves the root with no live task), or the runtime
// stopped (`$unusable`). Such a task is never woken: it belongs to no call
// any more.
function $hostWake(t) {
  if ($dead || $unusable !== null || t.root.live === 0) return;
  const inside = $inSlice;
  $inSlice = true;
  $enqueue(t);
  $inSlice = inside;
  if (!inside) $slice();
}

// A timer: the task that sleeps, and its deadline on the scheduler's clock.
// The list is sorted by deadline; equal deadlines keep their order.
function $Timer(task, deadline) {
  this.task = task;
  this.deadline = deadline;
  this.next = null;
  // S1-13: the handle a `within` waits on (`$within`), which the task
  // leaves at the deadline, or null for a sleep.
  this.wait = null;
  // S2-18: the select whose earliest deadline this is (`$selectArm`).
  this.select = null;
}
$Timer.prototype = $NoProto;

let $timerHead = null;
// The one `setTimeout` armed for the list's head and not yet run, and its
// deadline. A timer that a stop or an early end takes off the list takes
// this one with it when it was armed for that timer (`$timerCancel`):
// a program's end waits for node's event loop to empty, so a timeout left
// armed for a deadline that no task waits for any more kept the process
// alive until then (S1-13 sixth review: `within(ms: 15000, f())` whose
// call ran a child for 0.2 s ended after 15 s).
let $timerArmedAt = Infinity;
let $timerArmed = null;

// `clock.sleepMs(ms)`: native's `lsc_sleep_ms` with a deadline; a value
// of 0 or less resumes at once, after the tail of the run queue.
function $sleepMs(ms) {
  $clockHeld();
  const t = $current;
  const n = typeof ms === "bigint" ? (ms > 4503599627370496n ? Infinity : $Number(ms)) : ms;
  t.input = null;
  if (!(n > 0)) return $YIELD;
  const tm = $timerAdd(t, $now() + n);
  // S1-13: a stop ends the sleep.
  t.onCancel = $sleepCancel;
  t.cancelOn = tm;
  return $PARK;
}

// A timer for `t` at `deadline`, in the sorted list.
function $timerAdd(t, deadline) {
  const tm = new $Timer(t, deadline);
  if ($timerHead === null || deadline < $timerHead.deadline) {
    tm.next = $timerHead;
    $timerHead = tm;
  } else {
    let p = $timerHead;
    while (p.next !== null && p.next.deadline <= deadline) p = p.next;
    tm.next = p.next;
    p.next = tm;
  }
  $hostStart(t, false);
  $timersArm();
  return tm;
}

// S1-13: a timer that has not fired leaves the list.
function $timerCancel(tm) {
  const t = tm.task;
  if (t === null) return;
  tm.task = null;
  let prev = null;
  let at = $timerHead;
  while (at !== null && at !== tm) {
    prev = at;
    at = at.next;
  }
  if (at === null) return;
  if (prev === null) $timerHead = tm.next;
  else prev.next = tm.next;
  tm.next = null;
  $hostEnd(t, false);
  // The armed timeout was this timer's when no timer left is due by then;
  // the next `$hostIdle` arms one for the new head.
  if ($timerArmed !== null && ($timerHead === null || $timerHead.deadline > $timerArmedAt)) $timerDisarm();
  $timersArm();
}

// A library call that failed (`$rootFault`) drops its tasks, and their
// timers leave the list with them, and their timed receives' timers stop
// (`$recvTimers`), so no timeout stays armed for a call that is over and a
// node host can exit. Each is uncounted from `$hostPending` and the root's
// `pending`.
function $timersDrop(root) {
  let rt = $recvTimers;
  while (rt !== null) {
    const after = rt.next;
    const t = rt.task;
    if (t.root === root) {
      $timeoutStop(rt);
      t.recvTimer = null;
      $hostEnd(t, true);
    }
    rt = after;
  }
  let prev = null;
  let at = $timerHead;
  while (at !== null) {
    const next = at.next;
    const t = at.task;
    if (t !== null && t.root === root) {
      if (prev === null) $timerHead = next;
      else prev.next = next;
      at.next = null;
      at.task = null;
      $hostEnd(t, false);
    } else {
      prev = at;
    }
    at = next;
  }
  if ($timerArmed !== null && ($timerHead === null || $timerHead.deadline > $timerArmedAt)) $timerDisarm();
  $timersArm();
}

// The armed timeout goes: a timer it was for left the list, or `main` ended
// (`$rootDone`).
function $timerDisarm() {
  if ($timerArmed === null) return;
  $clearTimeout($timerArmed);
  $timerArmed = null;
  $timerArmedAt = Infinity;
}

// S1-13: a sleeping task asked to stop wakes now.
function $sleepCancel(t, tm) {
  $timerCancel(tm);
  t.input = null;
  $enqueue(t);
}

// `r <= within(ms: n, f(x))` (S1-13, native's `lsc_task_within`): waits up
// to `ms` for the task `h` that runs the call; past them, asks it to stop
// and waits until it has ended. Its result, or `timedOut` once it stopped
// at a wait. A stop of this task asks `h`, its child, to stop as well; the
// deadline's timer goes at once.
function* $within(h, ms, timedOut) {
  const t = $current;
  if (!h.settled) {
    const n = typeof ms === "bigint" ? (ms > 4503599627370496n ? Infinity : $Number(ms)) : ms;
    if (n > 0) {
      const tm = $timerAdd(t, $now() + n);
      tm.wait = h;
      t.valueWait = false;
      $parkOn(h);
      t.onCancel = $withinCancel;
      t.cancelOn = tm;
      try {
        yield $PARK;
      } finally {
        // `h` ended first, or a stop came after `h` ended and before this
        // task ran again: the timer goes, or it would wake a task
        // that has ended.
        $timerCancel(tm);
      }
    }
    if (!h.settled) {
      $cancelTask(h);
      if (!h.settled) {
        t.valueWait = false;
        $parkOn(h);
        yield $PARK;
      }
    }
  }
  $disown(h);
  return h.unwound ? timedOut : h.result;
}

// A stop of the task in `$within`: the deadline goes, `h` is asked to stop
// (in `task within(...)` the parent started it, so the stop of `t`'s own
// tasks does not reach it), and the task waits on for `h`.
function $withinCancel(t, tm) {
  const h = tm.wait;
  $timerCancel(tm);
  t.onCancel = null;
  $cancelTask(h);
}

// `task within(ms: n, f(x))`: the new task's one frame is `$within`. The
// parent started the call's task `h`, so a stop of the new task reaches it
// through `inner` (`$cancelTask`), also when the new task never ran. With
// `n` 0 or less, `h` is asked to stop before it runs, so it never does, as
// natively (`lsc_task_spawn_within`).
function $spawnWithin(h, ms, timedOut) {
  if (!(ms > 0)) $cancelTask(h);
  const t = $spawn($within(h, ms, timedOut));
  t.inner = h;
  return t;
}

function* $sleepTask(ms) {
  return yield $sleepMs(ms);
}

// S2-18: `t = clock.tickerMs(n)`, a Ticker whose first tick is due `n`
// ms from now (`$tickerMake`, jsgen-runtime-tasks.js).
function $tickerNew(ms) {
  $clockHeld();
  return $tickerMake(ms);
}

// S2-18: the timer of a select's earliest deadline (`$select`): it wakes
// the task as a sleep's does, and the select looks at its arms again. A
// wake before it takes it off the list (`$selectDisarm`).
function $selectArm(t, deadline, w) {
  const tm = $timerAdd(t, deadline);
  tm.select = w;
  return tm;
}

function $selectDisarm(tm) {
  tm.select = null;
  $timerCancel(tm);
}

// Wakes every task whose deadline has passed, in deadline order. Called
// inside a slice, so `$enqueue` schedules nothing.
function $fireTimers() {
  if ($timerHead === null) return;
  const now = $now();
  while ($timerHead !== null && $timerHead.deadline <= now) {
    const tm = $timerHead;
    $timerHead = tm.next;
    tm.next = null;
    const t = tm.task;
    tm.task = null;
    $hostEnd(t, false);
    // A `within`'s deadline: the task stops waiting for the handle.
    if (tm.wait !== null) $unparkFrom(tm.wait, t);
    // A select's: no wake of its channels or tasks enqueues it again.
    if (tm.select !== null) {
      tm.select.live = false;
      tm.select.tm = null;
      tm.select = null;
    }
    t.input = null;
    // A dropped call's task (`$hostWake`) stays asleep.
    if (t.root.live !== 0) $enqueue(t);
  }
}

// The deadline of a read's or a write's `timeout_ms: ms` on the scheduler's
// clock; 0 or less is now, as in native's `lsc_stream_read_timeout` and
// `lsc_stream_write_timeout`.
function $readDeadline(ms) {
  const n = typeof ms === "bigint" ? (ms > 4503599627370496n ? Infinity : $Number(ms)) : ms;
  return $now() + (n > 0 ? n : 0);
}

// A read's or a write's `timeout_ms:` timer:
// `fire` runs once, after
// `deadline`. A host timer waits at most 2^31 - 1 ms, so a later deadline
// arms it again. `$timeoutStop` cancels it. `task` is the task of a timed
// receive (`$chanRecvUntil`), or null: while armed, a receive's timer is on
// the `$recvTimers` list, so a library call that failed stops its own
// (`$timersDrop`) and a runtime that stopped stops them all
// (`$timersStop`, jsgen-runtime-library.js), and none keeps a node host
// alive for a call that is over.
function $ReadTimer(deadline, fire, task) {
  this.deadline = deadline;
  this.fire = fire;
  this.host = null;
  this.task = task;
  this.prev = null;
  this.next = null;
}
$ReadTimer.prototype = $NoProto;

let $recvTimers = null;

function $timeoutArm(deadline, fire, task) {
  const tm = new $ReadTimer(deadline, fire, task === undefined ? null : task);
  if (tm.task !== null) {
    tm.next = $recvTimers;
    if ($recvTimers !== null) $recvTimers.prev = tm;
    $recvTimers = tm;
  }
  $timeoutWait(tm);
  return tm;
}

function $timeoutWait(tm) {
  let wait = tm.deadline - $now();
  wait = wait < 1 ? 1 : wait > 2147483647 ? 2147483647 : wait;
  tm.host = $setTimeout(() => {
    tm.host = null;
    if ($dead) return;
    if ($now() < tm.deadline) $timeoutWait(tm);
    else {
      $timeoutUnlink(tm);
      tm.fire();
    }
  }, wait);
}

// A receive's timer leaves `$recvTimers` once: it fired or was stopped.
function $timeoutUnlink(tm) {
  if (tm.task === null) return;
  tm.task = null;
  if (tm.prev !== null) tm.prev.next = tm.next;
  else $recvTimers = tm.next;
  if (tm.next !== null) tm.next.prev = tm.prev;
  tm.prev = null;
  tm.next = null;
}

function $timeoutStop(tm) {
  if (tm === null) return;
  $timeoutUnlink(tm);
  if (tm.host === null) return;
  $clearTimeout(tm.host);
  tm.host = null;
}

// `v <= ch.receive(timeout_ms: ms)` (S1-12), as native's
// `lsc.channel_receive_until`: `receive()`'s value or `null`, and a task
// that parks leaves the channel's receivers at the deadline with
// `TimedOut()`: a timed receive is not I/O, so its timeout is not an
// `IoError`. A send or a close that wakes it first stops the
// timer (`$chanRecvWoken`), so no timer outlives the wait. A deadline of 0
// or less checks once, as `tryReceive` does, and never parks. Both
// targets check before any other task runs and yield after an answer
// given at once (native's `lsc.channel_receive_until` too;
// docs/m7-tasks.md, Channels, 2.3).
function $chanRecvUntil(h, ms) {
  const c = $channelOf(h);
  if (ms <= 0 && c.count === 0 && !c.closed) {
    $current.input = $chanTimedOut();
    return $YIELD;
  }
  const r = $chanTake(c);
  if (r !== $PARK) return r;
  const t = $current;
  $hostStart(t, true);
  t.recvTimer = $timeoutArm($readDeadline(ms), () => $chanRecvTimedOut(c, t), t);
  t.onCancel = $chanRecvUntilCancel;
  t.cancelOn = c;
  return $PARK;
}

// S1-13: a timed receive whose task was asked to stop ends as at its
// deadline.
function $chanRecvUntilCancel(t, c) {
  $timeoutStop(t.recvTimer);
  $chanRecvTimedOut(c, t);
}

function* $chanRecvUntilTask(h, ms) {
  return yield $chanRecvUntil(h, ms);
}

// A send or a close woke `t` in a timed receive: its timer stops.
function $chanRecvWoken(t) {
  $timeoutStop(t.recvTimer);
  t.recvTimer = null;
  $hostEnd(t, true);
}

// `t`'s timed receive ran out: it leaves the receivers, and gets
// `TimedOut()`, whose message is "timed out".
function $chanRecvTimedOut(c, t) {
  t.recvTimer = null;
  let prev = null;
  let at = c.recvHead;
  while (at !== null && at !== t) {
    prev = at;
    at = at.wnext;
  }
  if (at === null) return;
  if (prev === null) c.recvHead = t.wnext;
  else prev.wnext = t.wnext;
  if (c.recvTail === t) c.recvTail = prev;
  t.wnext = null;
  $hostEnd(t, true);
  t.input = $chanTimedOut();
  $hostWake(t);
}

// The prelude's `TimedOutError()`, whose message is "timed out" and which
// names no path.
function $chanTimedOut() {
  return $builtinFields("TimedOutError", ["message", "path"], ["timed out", null]);
}
