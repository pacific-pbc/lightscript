
// ---------------------------------------------------------------------
// Tasks (T1). The runtime's own FIFO cooperative scheduler. A task is a
// stack of generator frames on the heap (`top`, then `below`). A function that can
// wait is compiled to a `function*`: a call from it to another waiting
// function is `x = yield f(a)`, and the scheduler pushes the yielded
// generator object as a new frame, then resumes the caller with its
// result. A wait (`$waitTask`, `$waitList`, `$join`) returns a private
// token for its frame to yield, or a runtime generator that yields one:
// `$PARK` parks the task, `$RESUME` resumes it at once.
// No host promise, microtask, iterator protocol or `yield*` is used, so no
// `then`, `constructor`, `Symbol.species` or `Symbol.iterator` is looked
// up. Every host built-in below is captured at load and called through the
// captured `Reflect.apply`.
// ---------------------------------------------------------------------

// `%GeneratorPrototype%`: the prototype of a generator function's own
// `prototype` object. Only its `next` is ever called, uncurried.
const $GeneratorPrototype = $ObjectGetPrototypeOf($ObjectGetPrototypeOf((function* () {})()));
const $genNext = $GeneratorPrototype.next;
// S1-13: a stopping task's frame gets `$CANCEL` thrown in at its wait
// (`$step`), so its `finally` blocks join its children as it unwinds.
const $genThrow = $GeneratorPrototype.throw;
const $setImmediate = globalThis.setImmediate;
const $performance = globalThis.performance;
const $performanceNow = $performance.now;

function $now() {
  return $apply($performanceNow, $performance, []);
}

// The tokens a frame yields to the scheduler: go to the tail of the run
// queue; park until a waker enqueues the task; or resume at once with the
// value a runtime operation left in `input`. Anything else a frame yields is
// a generator object: a call to a waiting function.
const $YIELD = $ObjectFreeze({ __proto__: null });
const $PARK = $ObjectFreeze({ __proto__: null });
const $RESUME = $ObjectFreeze({ __proto__: null });
// S1-13: what `$step` throws into the top frame of a task asked to stop
// (docs/m7-tasks.md, "Cancellation (S1-13)"). Only `$step` catches it;
// `$failing` passes it on without failing the root.
const $CANCEL = $ObjectFreeze({ __proto__: null });
// S1-13: a grouped wait's element whose task stopped once another element
// failed (`$waitGroup`): it binds nothing and its `!` does not run.
const $SKIP = $ObjectFreeze({ __proto__: null });

// The FIFO run queue, linked through each record's `qnext`.
let $qHead = null;
let $qTail = null;
// The task whose frame is running, or `null` between steps.
let $current = null;
// Tasks started and not yet finished.
let $liveTasks = 0;
// Host operations a binding started and that have not called back yet: a
// sleeping task's timer, a `Stream` read or write (J2 slice C1,
// jsgen-runtime-caps.js). A pending stdout write from `print` is not one:
// a slow reader cannot hide a deadlock (section 3.14.6 item 5.5.4).
let $hostPending = 0;
let $sliceScheduled = false;
let $inSlice = false;
// Set once the process is ending (a program build only): nothing else runs.
let $dead = false;

// The frames below a task's top frame, at indices 0 to `depth - 2`. Only a
// task that makes a waiting call has one: a new object's first element
// store costs about four times a named field's.
function $Frames() {}
$Frames.prototype = $NoProto;

// A task record. Its private `#task` is the brand of a union's `is Task`
// test: a WeakSet brand cost more than the rest of a task's start. The
// class's own prototype gets a `null` prototype and is frozen at load, so a
// record reaches no `Object.prototype` either.
class $Task {
  #task;
  constructor(gen) {
    this.#task = true;
    this.top = gen;
    this.below = null;
    this.depth = 1;
    this.input = undefined;
    this.settled = false;
    this.result = undefined;
    this.waitHead = null;
    this.waitTail = null;
    this.wnext = null;
    this.owner = null;
    this.seq = 0;
    this.spawned = 0;
    this.owned = null;
    this.prevOwned = null;
    this.nextOwned = null;
    this.qnext = null;
    this.sendValue = undefined;
    // S1-12: a parked `receive(timeout_ms:)`'s timer, or null.
    this.recvTimer = null;
    // A plain call started as a task (`$spawnCall1` and the like), until
    // it runs: the callee, its argument count, and its first two arguments
    // (or, past two, the argument list in `plainA`).
    this.plainFn = null;
    this.plainN = 0;
    this.plainA = undefined;
    this.plainB = undefined;
    // The root call this task belongs to (`$Root`): a program's `main`, or
    // one export call of a library. A task inherits its creator's root, and
    // no value that could wake a task crosses from one root to another.
    this.root = null;
    // S1-13: cancellation. `stop`: the task was asked to stop, and stops
    // at its next wait; `unwound`: it did, so it has no result. While it
    // parks at a wait that gives up, `onCancel(t, cancelOn)` ends that wait
    // (`$cancelTask`). `held`: the top frame starts or resumes inside a
    // join, which no stop interrupts until it is over (`$join`).
    // `shield`: how many frames of the hidden `stream` module's functions
    // are on its stack (src/jsgen.rs, `emit_function`), which run to their
    // end at a stop: `$step` throws no `$CANCEL` in while it is above 0.
    // `valueWait`: it parks on a handle for its value, so
    // a handle that stopped stops it too. `watcher`: the task in a grouped
    // wait (`$waitGroup`) that this one's end wakes, while `groupParked`
    // says that it parks there. `procs`: the children it started
    // (jsgen-runtime-proc.js), killed once it is asked to stop.
    this.stop = false;
    this.unwound = false;
    this.onCancel = null;
    this.cancelOn = null;
    this.held = false;
    this.shield = 0;
    this.valueWait = false;
    this.watcher = null;
    this.groupParked = false;
    this.procs = null;
    // A service's runner counts the request it serves
    // (`$serviceRun`); a child records the count it started under, and a
    // stop kills only the children of the request served then
    // (jsgen-runtime-proc.js, `$procStopOwned`). 0 for any other task.
    this.request = 0;
    // `task within(...)`'s call (`$spawnWithin`), which its parent started:
    // a stop of this task stops it too.
    this.inner = null;
    // `task f(x)!` in an `await:` block (`$bubbles`): the test of an error
    // result, which the block's end returns (`$joinBubbling`).
    this.bubbleTest = null;
    // L3.3: `task` on a built-in call (`$traceSpawn`): the location id that
    // the error its result holds takes when it ends, or -1.
    this.traceId = -1;
    // ... and the kinds `$traceIfIn` tests it against, or null for
    // `$traceIf`'s table.
    this.traceKinds = null;
    // S2-18: the selects that wait for this task's end (`$SelectWait`s
    // linked by `$Watcher`), as a channel's `watchers`.
    this.selectors = null;
    // S2-18: the Semaphore permits it holds (`$Held`s, newest first),
    // which its end gives back (`$finish`), and its count of the permits
    // it has taken, which numbers them.
    this.permits = null;
    this.permitCount = 0;
    // F11: what ends with this task, by its end or a stop: the names of
    // the bodies a page's `page.stream` opened in it
    // (jsgen-runtime-dom.js, `$endOwned`), or null.
    this.owns = null;
  }
  static is(v) {
    return typeof v === "object" && v !== null && #task in v;
  }
}
// shake: with $Task
$ObjectSetPrototypeOf($Task.prototype, null);
// shake: with $Task
$ObjectFreeze($Task.prototype);

const $isTask = $Task.is;

function $newTask(gen, root) {
  const t = new $Task(gen);
  t.root = root;
  root.live += 1;
  $liveTasks += 1;
  return t;
}

// A root call (docs/j1-js-backend.md, "Slice T5"): a program's `main`
// (the program host file), or one call of a library's waiting export (`$runExport`).
// It counts its live tasks and those in the run queue, so the runtime knows
// when every task of one call waits, and it keeps its own list of services,
// which close when its root task ends. `resolve` and `reject` are the
// captured functions of an export call's promise; `name` is the export's.
// `out` sends the result out (`$rootDone`): `null` for as it is, or a
// function, such as `$handleOut`.
function $Root(name, out, resolve, reject) {
  this.name = name;
  this.out = out;
  this.resolve = resolve;
  this.reject = reject;
  this.task = null;
  this.live = 0;
  this.queued = 0;
  // Host operations a binding started for this root (none before J2).
  this.pending = 0;
  // An export call's outcome (jsgen-runtime-library.js): 0 while it runs,
  // 1 to resolve with `outValue`, 2 to reject with `outValue`, and 3 once
  // the settling call has gone out. A root stays on the pending list until
  // 3; `tries` counts settling calls that threw.
  this.outcome = 0;
  this.outValue = undefined;
  this.tries = 0;
  this.services = null;
  this.closing = false;
  // Set once a JS exception leaves a frame of this root's tasks
  // (`$failing`): the joins of the throwing frame return at once.
  this.failed = false;
  this.prevRoot = null;
  this.nextRoot = null;
}
$Root.prototype = $NoProto;

function $enqueue(t) {
  t.qnext = null;
  // Its wait is over: no stop ends it now.
  t.onCancel = null;
  t.cancelOn = null;
  if ($qTail === null) $qHead = t;
  else $qTail.qnext = t;
  $qTail = t;
  t.root.queued += 1;
  if (!$inSlice) $scheduleSlice();
}

function $dequeue() {
  const t = $qHead;
  $qHead = t.qnext;
  if ($qHead === null) $qTail = null;
  t.qnext = null;
  t.root.queued -= 1;
  return t;
}

// Takes every task of `root` out of the run queue, keeping the others in
// order (`$rootFault`).
function $unqueueRoot(root) {
  let prev = null;
  let t = $qHead;
  while (t !== null && root.queued > 0) {
    const next = t.qnext;
    if (t.root === root) {
      if (prev === null) $qHead = next;
      else prev.qnext = next;
      if ($qTail === t) $qTail = prev;
      t.qnext = null;
      root.queued -= 1;
    } else {
      prev = t;
    }
    t = next;
  }
}

// A host with no `setImmediate` (a browser page, a Worker or a Service
// Worker) runs the next slice as a message on a `MessageChannel`, as
// React's scheduler does: a message is a task of its own, so input and
// rendering run between slices, with no 4 ms clamp as a nested
// `setTimeout` has. A host with neither runs it from the captured
// `setTimeout` (docs/j1-js-backend.md, "A library in a browser",
// "Slices without `setImmediate`").
//
// A channel is open only while slices are due. The first slice scheduled
// after an idle spell opens one, and `$sliceIdle` closes it at the end of
// any entry (a slice, an export call, a deferred first slice) that leaves
// no slice due. An open, listening port keeps node and Deno alive (Deno
// even after `onmessage = null`), so a host that imports a library and
// never waits, or whose calls have all settled, still ends by itself.
//
// Every built-in is taken at load, as everywhere in this runtime, with no
// channel made at load: the constructor; the port getters of
// `MessageChannel.prototype` (own data properties under node, read from
// each new channel); and `postMessage`, `close` and the `onmessage` setter
// of `MessagePort.prototype`. A host's own channel machinery may still
// look things up as it runs (node's does, on the port); a host that breaks
// that can break the channel, as one that breaks its own `setImmediate`
// dispatch can (docs/j1-js-backend.md, "Slices without `setImmediate`").
const $sliceMessage = $ObjectFreeze([null]);
const $sliceHandler = $ObjectFreeze([$slice]);
const $noArguments = $ObjectFreeze([]);
const $setTimeoutForSlice = globalThis.setTimeout;
// Above: what `$channelKitAtLoad` uses as it runs, at load.
const $MessageChannelCtor = $setImmediate === undefined ? globalThis.MessageChannel : undefined;
const $MessagePortCtor = $setImmediate === undefined ? globalThis.MessagePort : undefined;
const $channelKit =
  typeof $MessageChannelCtor === "function" && typeof $MessagePortCtor === "function" ? $channelKitAtLoad() : null;
// The open channel's two ports (`receiver`, `sender`), or `null`.
let $sliceChannel = null;

// One of a channel's ports through the getter taken at load, or, with
// none, its own data property.
function $portOf(channel, getter, name) {
  if (getter !== undefined) return $apply(getter, channel, $noArguments);
  const d = $getOwnPropertyDescriptor(channel, name);
  return d !== undefined && $hasOwn(d, "value") ? d.value : undefined;
}

// What the channel fallback calls, or `null` (slices then run from
// `setTimeout`) if a host lacks any of it.
function $channelKitAtLoad() {
  const channels = $MessageChannelCtor.prototype;
  const ports = $MessagePortCtor.prototype;
  if (channels === null || typeof channels !== "object" || ports === null || typeof ports !== "object") return null;
  const port1 = $findGetter(channels, "port1");
  const port2 = $findGetter(channels, "port2");
  const postDescriptor = $getOwnPropertyDescriptor(ports, "postMessage");
  const closeDescriptor = $getOwnPropertyDescriptor(ports, "close");
  const post = postDescriptor !== undefined && $hasOwn(postDescriptor, "value") ? postDescriptor.value : undefined;
  const close = closeDescriptor !== undefined && $hasOwn(closeDescriptor, "value") ? closeDescriptor.value : undefined;
  const listen = $findSetter(ports, "onmessage");
  if (typeof post !== "function" || typeof close !== "function" || typeof listen !== "function") return null;
  return $ObjectFreeze({ __proto__: null, port1, port2, post, close, listen });
}

// Opens a channel whose receiver runs `$slice`. If its listener cannot be
// set, the channel is closed again and the error goes to the caller, as
// a throw from `setImmediate` does.
function $openSliceChannel() {
  const k = $channelKit;
  const channel = new $MessageChannelCtor();
  const receiver = $portOf(channel, k.port1, "port1");
  const sender = $portOf(channel, k.port2, "port2");
  try {
    $apply(k.listen, receiver, $sliceHandler);
  } catch (e) {
    $closeSliceChannel(receiver, sender);
    throw e;
  }
  return { __proto__: null, receiver, sender };
}

// Closes both ports. It never throws: if a host has broken what its own
// `close` uses, the ports may stay open, and that host stays alive.
function $closeSliceChannel(receiver, sender) {
  try {
    $apply($channelKit.close, receiver, $noArguments);
    $apply($channelKit.close, sender, $noArguments);
  } catch (e) {
    // See above.
  }
}

// The flag is set only once the slice is scheduled: if the call throws (a
// stack overflow), no slice is scheduled, and the flag says so.
function $scheduleSlice() {
  if ($sliceScheduled || $dead) return;
  if ($setImmediate !== undefined) {
    $setImmediate($slice);
  } else if ($channelKit !== null) {
    if ($sliceChannel === null) $sliceChannel = $openSliceChannel();
    $apply($channelKit.post, $sliceChannel.sender, $sliceMessage);
  } else {
    $setTimeoutForSlice($slice, 0);
  }
  $sliceScheduled = true;
}

// Called once the scheduler finishes an entry from the host with no tasks
// queued, no slice scheduled or held, and no deferred microtask due
// (jsgen-runtime-dom.js sets it only while a caller waits on `__lscIdle`).
let $onIdle = null;

// Closes the open channel once no slice is due, and notifies any waiting
// idle hook once the scheduler is completely idle. It runs at the end of
// each entry into the scheduler from the host, where the stack is shallow,
// and never throws.
function $sliceIdle() {
  if ($sliceChannel !== null && !$sliceScheduled) {
    const c = $sliceChannel;
    $sliceChannel = null;
    $closeSliceChannel(c.receiver, c.sender);
  }
  if ($onIdle !== null && $qHead === null && !$sliceScheduled && !$inSlice && !$sliceHeld && $deferredQueued === 0) {
    const fn = $onIdle;
    $onIdle = null;
    fn();
  }
}

// Runs one task until it parks, yields to the tail, or ends. The running
// frame is `t.top`; the frames below it are in `t.below`, an object whose
// prototype is `$NoProto`, indexed 0 to `depth - 2`, so a write to it can
// never reach a setter on a prototype, and it needs no `defineProperty`
// per call.
//
// A runtime wait that completes at once, or a waker, leaves the frame's
// result in `t.input` before the task resumes: so `input` is taken before
// the frame runs, and a channel operation inside it can set the next one.
//
// `$stepArgs` is the one argument list of every `next` call: `Reflect.apply`
// copies it before the frame runs, and `$step` never runs inside a frame.
const $stepArgs = [undefined];

// The one step of a plain call started as a task (`$spawnCall1` and the
// like). Up to two arguments, the callee (a generated function or arrow,
// which reads no `this`) is called directly, which makes no property
// lookup and allocates no argument list.
//
// A plain `.then` continuation (`$spawnThen`) is such a call too, with
// `plainN` 3 while its handle waits in `plainA`, then 4 once the handle's
// result is the argument, in `input` (`$thenWait`).
function $runPlain(t) {
  const fn = t.plainFn;
  const n = t.plainN;
  const a = n === 4 ? t.input : t.plainA;
  const b = t.plainB;
  t.plainFn = null;
  t.plainA = undefined;
  t.plainB = undefined;
  t.input = undefined;
  t.depth = 0;
  t.top = null;
  $finish(t, n === 1 || n === 4 ? fn(a) : n === 0 ? fn() : n === 2 ? fn(a, b) : $apply(fn, undefined, a));
}

function $step(t) {
  if (t.plainFn !== null) {
    if (t.stop) return $stopPlain(t);
    if (t.plainN === 3 && !$thenWait(t)) return;
    // The handle stopped, and its continuation stops with it.
    if (t.stop) return $stopPlain(t);
    $runPlain(t);
    return;
  }
  for (;;) {
    let r;
    const hold = t.held;
    t.held = false;
    if (t.stop && !hold && t.shield === 0) {
      // S1-13: the task was asked to stop, and the top frame resumes from
      // a wait: `$CANCEL` goes in there instead of the wait's value. The
      // frame's `finally` blocks run (a join parks the task as usual);
      // once `$CANCEL` leaves the frame, the frame below gets it in turn.
      t.input = undefined;
      t.unwound = true;
      try {
        r = $apply($genThrow, t.top, [$CANCEL]);
      } catch (e) {
        if (e !== $CANCEL) throw e;
        r = null;
      }
    } else {
      $stepArgs[0] = t.input;
      t.input = undefined;
      try {
        r = $apply($genNext, t.top, $stepArgs);
      } catch (e) {
        // A frame that unwound through a join: its `finally` ended, and
        // `$CANCEL` leaves it now.
        if (e !== $CANCEL) throw e;
        r = null;
      }
      $stepArgs[0] = undefined;
    }
    if (r === null) {
      t.depth -= 1;
      if (t.depth === 0) {
        t.top = null;
        $finish(t, undefined);
        return;
      }
      const below = t.below;
      t.top = below[t.depth - 1];
      below[t.depth - 1] = undefined;
      continue;
    }
    // `done` and `value` are own data properties of the result object.
    if (r.done) {
      t.depth -= 1;
      if (t.depth === 0) {
        // S1-13: a task asked to stop whose last frame returns ends with
        // no result, as native's run helper checks after its call (S1-13
        // third review: a task stopped at a join ran on and gave its
        // value; a join now stops it once over, so this is a backstop).
        if (t.stop) {
          t.unwound = true;
          t.top = null;
          $finish(t, undefined);
          return;
        }
        $finish(t, r.value);
        return;
      }
      const below = t.below;
      t.top = below[t.depth - 1];
      below[t.depth - 1] = undefined;
      t.input = r.value;
    } else {
      const v = r.value;
      if (v === $YIELD) {
        $enqueue(t);
        return;
      }
      if (v === $PARK) {
        // A stopping task that parks at a wait that gives up ends that
        // wait at once.
        if (t.stop && t.onCancel !== null) $cancelWait(t);
        return;
      }
      if (v === $RESUME) continue;
      let below = t.below;
      if (below === null) {
        below = new $Frames();
        t.below = below;
      }
      below[t.depth - 1] = t.top;
      t.top = v;
      t.depth += 1;
    }
  }
}

// S2-06 with S1-13: `main` stopped at a wait, and its root frame
// (src/jsgen/entry.rs) caught the stop to write the bytes its
// Writers hold first. The request is cleared, so the flush's own waits run
// instead of stopping at once; `unwound` stays set, so the root still ends
// as `CancelledError` (`$finish`). Every task `main` started has ended by now.
function $resumeMain() {
  $current.stop = false;
}

// S1-13: a plain call started as a task that was asked to stop before it
// ran: it never runs, and ends with no result.
function $stopPlain(t) {
  t.plainFn = null;
  t.plainA = undefined;
  t.plainB = undefined;
  t.input = undefined;
  t.depth = 0;
  t.top = null;
  t.unwound = true;
  $finish(t, undefined);
}

function $finish(t, value) {
  // Every function and closure that starts a task joins it before it
  // returns, or hands it to its caller's frame when its result holds a
  // task, and a task's first frame always joins (js_gen.lsc, `joined`),
  // so a finished task owns none.
  if (t.owned !== null) throw new $ErrorCtor("a task ended with an unjoined child task");
  if (t.traceId >= 0) {
    value = t.traceKinds === null ? $traceIf(value, t.traceId) : $traceIfIn(value, t.traceId, t.traceKinds);
  }
  t.settled = true;
  t.onCancel = null;
  t.cancelOn = null;
  t.result = value;
  if (t.owns !== null && $endOwned !== null) $endOwned(t);
  // S2-18: the permits it still holds go back, however it ended.
  if (t.permits !== null) {
    const held = t.permits;
    t.permits = null;
    $permitsEnd(held);
  }
  t.top = null;
  t.below = null;
  $liveTasks -= 1;
  const root = t.root;
  root.live -= 1;
  // The waiters, in the order they parked. A task parks on one handle at
  // a time, so the list links through each waiter's own `wnext`. Each
  // resumes with the result (a join ignores it), and a waited task leaves
  // its owner now, as `$waitTask` does when the task has already ended.
  let w = t.waitHead;
  if (w !== null) $disown(t);
  t.waitHead = null;
  t.waitTail = null;
  while (w !== null) {
    const next = w.wnext;
    w.wnext = null;
    w.input = value;
    // S1-13: a task that stopped has no value, so a task that waited for
    // its value is asked to stop in turn, as an error goes up through `!`.
    if (w.valueWait) {
      w.valueWait = false;
      if (t.unwound) $cancelTask(w);
    }
    $enqueue(w);
    w = next;
  }
  // S2-18: each select with an arm on this task looks again.
  if (t.selectors !== null) {
    const ws = t.selectors;
    t.selectors = null;
    $selectWakeAll(ws);
  }
  // S1-13: a grouped wait looks again (`$waitGroup`).
  const g = t.watcher;
  if (g !== null) {
    t.watcher = null;
    if (g.groupParked) {
      g.groupParked = false;
      $enqueue(g);
    }
  }
  // `main`, or an export call's root task, has ended and joined its tasks:
  // every service of that root closes its mailbox, so its runner drains the
  // requests already queued and ends (native's `servicesShutdown` in
  // runtime/tasks.lsc). Then an export call's promise settles
  // (`$rootDone`, in the tail file of each build kind).
  if (t === root.task) {
    $closeServices(root);
    if (t.unwound) $rootCancelled(root);
    else $rootDone(root, value);
  }
}

// Whether the host is `lsc run` (a program build, armed as the process
// entry on the main thread, runs `main`), where no other host code shares
// the thread with LightScript. Only the program entry in jsgen-runtime-host.js
// sets it; the abort and deadlock paths (`$abort`, `$deadlock`) are in
// that file for a program, and in jsgen-runtime-library.js for a library.
let $runHost = false;

// One slice: up to 1,000 steps or 5 ms, then the next slice goes through
// the captured `setImmediate`, so host callbacks run between slices and
// never inside a step. Under `lsc run` with no host operation pending, no
// host callback can wake a task, so the next slice starts at once: node
// runs a `setImmediate` callback only after its own `pushAsyncContext`,
// which writes array indices through `Array.prototype` (docs/j1-js-backend.md,
// "Slice T1", deviation 2).
function $slice() {
  $sliceScheduled = false;
  if ($sliceHeld) {
    $sliceWanted = true;
    return;
  }
  $runSlice();
  $flush();
  $sliceIdle();
}

// While node delivers a batch of child exits, no slice runs
// (`$sliceHold`, from jsgen-runtime-proc.js's `exit` and `error`
// listeners), so no task runs between libuv's reap of a child and the
// callback that settles it. `$sliceWanted` says that a slice was asked for
// meanwhile. Only a program that starts a child holds; a library never
// does.
let $sliceHeld = false;
let $sliceWanted = false;

// Holds every slice until the host's next turn, which comes after the
// whole batch of callbacks this one is part of: the `setImmediate` that
// `$scheduleSlice` uses, else a timer, as there. The flag is set only once
// the release is scheduled, so a hold is never left without one.
function $sliceHold() {
  if ($sliceHeld || $dead) return;
  if ($setImmediate !== undefined) $setImmediate($sliceRelease);
  else $setTimeoutForSlice($sliceRelease, 0);
  $sliceHeld = true;
}

// The batch has ended: a slice asked for meanwhile runs, in a turn of its
// own.
function $sliceRelease() {
  $sliceHeld = false;
  if (!$sliceWanted) return;
  $sliceWanted = false;
  $scheduleSlice();
}

// The message of the runtime error that stopped the scheduler, or `null`.
// `""` until the message is read (`$abort`). Once set, the runtime runs no
// task again: a program is ending, and a library's waiting exports reject
// (jsgen-runtime-library.js).
let $unusable = null;
// A library's microtasks that will each run one slice and have not run yet
// (`$runDeferred`, jsgen-runtime-library.js); always 0 in a program. While
// one is due, a slice schedules no `setImmediate`: the last one does, if
// work is left. So N such calls get N slices before any `setImmediate`, as N
// inline calls do.
let $deferredQueued = 0;

// The slice itself. A library's export call also runs one at once, inside
// the call (`$runExport`), without touching a slice already scheduled.
//
// Nothing throws out of it. Everything after `$inSlice` is set runs inside
// the `try`: a step, and the queue, clock, deadlock and scheduling calls
// around it. A throw from any of them (a runtime bug, or a stack overflow
// when a host calls an export from a deep stack) can leave the scheduler
// state torn, so the `catch` stops the scheduler first, with plain stores
// that cannot throw, and then calls `$abort`. If even that call overflows,
// the stores have already made the runtime unusable, and the library's
// `$flush` settles the pending calls at its next chance.
//
// One throw out of a step is not a fault of the runtime: a `$Fault`, a JS
// object's method that threw or gave a refused result. Only the host's
// method and the result's checks ran inside its `try` (the JS entry,
// jsgen/objects.rs), and neither touches the scheduler. What the throw
// left half-done belongs to the step's root call: `$current` and
// `$stepArgs`, which are reset here, and that root's tasks, which no other
// root's task can wake. So `$rootFault` fails that call alone, and the
// slice goes on.
//
// With `one`, it runs one step of the task at the head of the run queue
// and ends, as a slice does: a page's keydown runs its loop's steps this
// way (`$pageCatchUp`, jsgen-runtime-dom.js).
function $runSlice(one) {
  if ($dead) return;
  $inSlice = true;
  let t = null;
  try {
    for (;;) {
      const start = $now();
      let steps = 0;
      while ($qHead !== null) {
        t = $dequeue();
        $current = t;
        try {
          $step(t);
        } catch (e) {
          if (!$isFault(e)) throw e;
          $current = null;
          $stepArgs[0] = undefined;
          $rootFault(t.root, e.value);
        }
        $current = null;
        // Every task of this task's root call now waits, and no host
        // operation can wake one: no value that could wake a task crosses
        // from one root call to another, so no other root can either. A
        // library rejects that call alone (`$rootStuck`); a program has one
        // root, and takes the deadlock path below once the queue is empty.
        const r = t.root;
        if (r.queued === 0 && r.live > 0 && r.pending === 0) $rootStuck(r);
        steps += 1;
        // The clock is read every 64 steps: node's `performance.now` checks
        // its receiver's brand on each call.
        if (one || steps >= 1000 || ((steps & 63) === 0 && $now() - start >= 5)) break;
      }
      // Only a program runs on past a slice's end; a library returns to
      // its host. A program wakes the sleepers whose time has come, and
      // goes on at once unless a host operation needs the event loop to
      // call back (J2 slice C1). With the run queue empty, `$hostIdle`
      // waits for the next timer when nothing else could wake a task.
      // `$fireTimers` and `$loopPending` are in jsgen-runtime-timers.js,
      // which both builds carry; `$hostIdle` is in jsgen-runtime-caps.js,
      // and a library build defines an inert stand-in.
      if (one || !$runHost) break;
      $fireTimers();
      if ($qHead !== null) {
        if ($loopPending > 0) break;
        continue;
      }
      if (!$hostIdle()) break;
    }
    $inSlice = false;
    if ($qHead !== null) {
      if ($deferredQueued === 0) $scheduleSlice();
    } else if ($liveTasks > 0 && $hostPending === 0) $deadlock();
  } catch (e) {
    $current = null;
    $inSlice = false;
    $qHead = null;
    $qTail = null;
    $liveTasks = 0;
    $failed = true;
    if ($unusable === null) $unusable = "";
    try {
      $abort(e, t);
    } catch (e2) {
      // No stack left even for `$abort`; the stores above stopped the
      // scheduler, and `$flush` finishes the abort later.
    }
  }
}

// `task f(x)` on a waiting `f`: the child joins the tail of the run queue,
// owned by the running task. The parent runs on until it parks.
function $spawn(gen) {
  const owner = $current;
  const t = $newTask(gen, owner.root);
  owner.spawned += 1;
  t.seq = owner.spawned;
  t.owner = owner;
  t.nextOwned = owner.owned;
  if (owner.owned !== null) owner.owned.prevOwned = t;
  owner.owned = t;
  // S1-13: a stopping task's child starts stopping.
  if (owner.stop) t.stop = true;
  $enqueue(t);
  return t;
}

// `task f(x)` on a plain `f`: its arguments are already evaluated. The
// task has no frame: its one step calls `f` and ends (`$step`). The
// compiler picks the form by the argument count; past two, the arguments
// come as one list.
function $spawnCall0(fn) {
  const t = $spawn(null);
  t.plainFn = fn;
  return t;
}

function $spawnCall1(fn, a) {
  const t = $spawn(null);
  t.plainFn = fn;
  t.plainN = 1;
  t.plainA = a;
  return t;
}

function $spawnCall2(fn, a, b) {
  const t = $spawn(null);
  t.plainFn = fn;
  t.plainN = 2;
  t.plainA = a;
  t.plainB = b;
  return t;
}

function $spawnCall(fn, args) {
  const t = $spawn(null);
  t.plainFn = fn;
  t.plainN = -1;
  t.plainA = args;
  return t;
}

// An explicit wait removes the task from its owner, so a later join skips
// it (section 3.14.6 item 2).
function $disown(t) {
  const owner = t.owner;
  if (owner === null) return;
  if (t.prevOwned !== null) t.prevOwned.nextOwned = t.nextOwned;
  else owner.owned = t.nextOwned;
  if (t.nextOwned !== null) t.nextOwned.prevOwned = t.prevOwned;
  t.owner = null;
  t.prevOwned = null;
  t.nextOwned = null;
}

function $parkOn(h) {
  const w = $current;
  w.wnext = null;
  if (h.waitTail === null) h.waitHead = w;
  else h.waitTail.wnext = w;
  h.waitTail = w;
}

// `x <= h`, `h.await`: the handle's result, once its task has ended. A
// plain function that returns the frame's token, so a wait allocates
// nothing: `$finish` hands a parked waiter the result.
function $waitTask(h) {
  if (!h.settled) {
    // A plain call that has not run and is the only task queued runs now,
    // in its own record: on the FIFO schedule it would run next and alone,
    // then wake this task. If the call queued other tasks (a `close` that
    // wakes a receiver, a new service's runner), they ran before this
    // task on that schedule, so this task goes to the tail after them.
    // Otherwise it resumes at once. The order is the same, without a park.
    // A `.then` continuation (`plainN` 3 or 4) waits on its own handle
    // first, so it always runs through `$step`.
    if (h.plainFn !== null && h.plainN < 3 && !h.stop && $qHead === h && $qTail === h) {
      const t = $current;
      $dequeue();
      $current = h;
      $runPlain(h);
      $current = t;
      $disown(h);
      t.input = h.result;
      return $qHead === null ? $RESUME : $YIELD;
    }
    $current.valueWait = true;
    $parkOn(h);
    return $PARK;
  }
  $disown(h);
  $current.input = h.result;
  // S1-13: the task stopped: this one stops in turn.
  if (h.unwound) $cancelTask($current);
  return $RESUME;
}

// `results <= handles`: each handle in order, into a fresh list.
function* $waitList(hs) {
  const n = hs.length;
  const out = new $Array(n);
  for (let i = 0; i < n; i++) {
    const h = $listElem(hs, i, "a list");
    $listSet(out, i, yield $waitTask(h));
  }
  return out;
}

// `lsc_task_mark`: the running task's spawn count, so a later join waits
// only for the tasks started after it.
function $mark() {
  return $current.spawned;
}

// Set once the runtime stops (`$runSlice`'s abort path, a library's
// `$stopNow`, and a program's paths that end the process): no task runs
// again, and every join returns at once.
let $failed = false;

// A JS exception leaves a frame's code. LightScript has no exceptions, so
// it never reaches the caller frames: the scheduler never resumes them.
// Only the throwing frame's own `finally` blocks run. The frame's root
// call is now failing, so each join there returns at once, for that root
// alone: a `$Fault` then fails only that call (`$runSlice`), and the other
// calls' tasks still join theirs. Any other exception stops the runtime,
// as native aborts at once. A frame always runs in a task; were none
// current, the runtime-wide flag would be set, as it once was.
function $failing(e) {
  // S1-13: a stop unwinds the task's frames; it fails nothing.
  if (e === $CANCEL) return e;
  const t = $current;
  if (t !== null) t.root.failed = true;
  else $failed = true;
  return e;
}

// A JS object's method threw, or its result was refused, while an lsc task
// had called it (`$jsFault`). `value` is what was thrown, and what the
// call's promise rejects with (`$rootFault`). The record never reaches the
// host. Its private `#fault` is its brand, as `$Task`'s is.
class $Fault {
  #fault;
  constructor(value) {
    this.#fault = true;
    this.value = value;
  }
  static is(v) {
    return typeof v === "object" && v !== null && #fault in v;
  }
}
// shake: with $Fault
$ObjectSetPrototypeOf($Fault.prototype, null);
// shake: with $Fault
$ObjectFreeze($Fault.prototype);

const $isFault = $Fault.is;

// What the JS entry throws (jsgen/objects.rs) when the method threw `e`,
// or its result failed a check with `e`. `c` is the task that called it,
// or `null`: outside a task, in a plain export, `e` goes to the host as it
// is.
function $jsFault(c, e) {
  return c === null ? e : new $Fault(e);
}

// A thrown value's own `message`, read without a getter or a prototype.
function $errorText(e) {
  if (e !== null && typeof e === "object") {
    const d = $getOwnPropertyDescriptor(e, "message");
    if (d !== undefined && $hasOwn(d, "value") && typeof d.value === "string") return d.value;
  }
  return "an exception";
}

// `lsc_task_join`: waits for every task the running task started after
// `m` and has not waited yet, newest first, as native. The children that
// have already ended leave at once; a runtime frame waits for the rest.
//
// S1-13: no stop cuts a join, which waits for the children however its
// frame exits: `$joinWait` starts and resumes `held`. Once the join is
// over, the frame resumes with no hold, so a task asked to stop while it
// waited gets `$CANCEL` there (`$step`): at an `await:` block's end, a
// `break` out of one, or a function's end, as natively the check after
// the block's join, or after the function's call, stops it. (S1-13 fourth
// review: the frame resumed held, and the task ran on to its next wait,
// where node and native disagreed on which code that was.) A failing root
// keeps the hold, so the frame's `finally` passes its error on.
function $join(m) {
  const t = $current;
  t.held = true;
  for (;;) {
    if ($failed || t.root.failed) return $RESUME;
    const c = t.owned;
    if (c === null || c.seq <= m) {
      t.held = false;
      return $RESUME;
    }
    if (!c.settled) return $joinWait(m);
    $disown(c);
  }
}

// The child stays owned while the join parks on it, so a stop of this task
// reaches it (`$cancelTask`; S1-13 third review: a task stopped at a plain
// `await:` block's end waited for its newest child to end by itself). Its
// end takes it off the list (`$finish`).
function* $joinWait(m) {
  const t = $current;
  for (;;) {
    if ($failed || t.root.failed) {
      t.held = true;
      return;
    }
    const c = t.owned;
    if (c === null || c.seq <= m) break;
    if (c.settled) {
      $disown(c);
      continue;
    }
    t.valueWait = false;
    $parkOn(c);
    t.held = true;
    yield $PARK;
  }
  t.held = false;
}

// ---------------------------------------------------------------------
// S1-13: cancellation (docs/m7-tasks.md, "Cancellation (S1-13)"), as
// native's runtime/tasks.lsc. A task asked to stop (`stop`) stops at its
// next wait: `$step` throws `$CANCEL` into its top frame, whose `finally`
// blocks join its children, frame by frame, and the task ends with no
// result (`unwound`). A wait that gives up (a sleep, a channel's, a
// stream's, a process wait) ends at the request (`onCancel`); a task's
// wait and a join do not, since the task's children are asked to stop with
// it.
// ---------------------------------------------------------------------

// The children a task started (jsgen-runtime-proc.js sets it, in a program
// build): kills each that runs, as native's I/O runtimes do.
let $stopProcs = null;
// What a task owns that ends with it (`owns`; jsgen-runtime-dom.js sets
// it on a page): run at a stop and at the task's end.
let $endOwned = null;

// `t`, unless it has ended, and every task it owns are asked to stop.
function $cancelTask(t) {
  if (t.settled || t.stop) return;
  t.stop = true;
  if (t.onCancel !== null) $cancelWait(t);
  if (t.procs !== null && $stopProcs !== null) $stopProcs(t);
  if (t.owns !== null && $endOwned !== null) $endOwned(t);
  if (t.inner !== null) $cancelTask(t.inner);
  for (let c = t.owned; c !== null; c = c.nextOwned) $cancelTask(c);
}

// Ends the wait `t` parks at: its `onCancel` wakes it.
function $cancelWait(t) {
  const f = t.onCancel;
  const on = t.cancelOn;
  t.onCancel = null;
  t.cancelOn = null;
  f(t, on);
}

// Takes `t` out of the tasks that wait for `h` (`$within`'s deadline).
function $unparkFrom(h, t) {
  let prev = null;
  let at = h.waitHead;
  while (at !== null && at !== t) {
    prev = at;
    at = at.wnext;
  }
  if (at === null) return;
  if (prev === null) h.waitHead = t.wnext;
  else prev.wnext = t.wnext;
  if (h.waitTail === t) h.waitTail = prev;
  t.wnext = null;
}

// A failure's exit (`!`): every task the running task started since `m`
// (`$mark`) and has not waited for is asked to stop, before the exit's
// join waits for them (native's `lsc_task_cancel_since`).
function $cancelSince(m) {
  for (let c = $current.owned; c !== null && c.seq > m; c = c.nextOwned) $cancelTask(c);
}

// The release after 2026-11: a failure's exit that leaves a `tasks.all:`
// block with a `tasks.settle:` block open inside it asks only the tasks
// started since `m` and up to `until`, the inner block's mark, to stop
// (native's `lsc_task_cancel_between`).
function $cancelBetween(m, until) {
  for (let c = $current.owned; c !== null && c.seq > m; c = c.nextOwned) {
    if (c.seq <= until) $cancelTask(c);
  }
}

// `r <= h.cancel()`: asks the task to stop and waits until it has ended:
// its result, or `cancelled` once it stopped at a wait. Waiting here is no
// value wait, so the waiter does not stop.
function* $taskStop(h, cancelled) {
  $cancelTask(h);
  if (!h.settled) {
    const t = $current;
    t.valueWait = false;
    $parkOn(h);
    yield $PARK;
  }
  $disown(h);
  return h.unwound ? cancelled : h.result;
}

// A grouped wait with `!` (`[a, b] <= [f()!, g()!]`, native's
// `lsc.task_wait_group`): waits until each task in `hs` has ended, or one
// whose test in `tests` (or `null`, for an element with no `!`) finds an
// error has; then asks the others to stop. `true` when one failed: the
// waits that follow use `$taskStop`, skip the tasks that stopped, and the
// failed element's `!` returns its error.
function* $waitGroup(hs, tests) {
  const t = $current;
  const n = hs.length;
  for (;;) {
    let all = true;
    let failed = false;
    for (let i = 0; i < n; i++) {
      const h = hs[i];
      const test = tests[i];
      if (!h.settled) all = false;
      else if (test !== null && !h.unwound && test(h.result)) failed = true;
    }
    if (failed || all) {
      for (let i = 0; i < n; i++) {
        const h = hs[i];
        if (h.watcher === t) h.watcher = null;
        if (failed) $cancelTask(h);
      }
      return failed;
    }
    for (let i = 0; i < n; i++) if (!hs[i].settled) hs[i].watcher = t;
    t.groupParked = true;
    yield $PARK;
  }
}

// `task f(x)!`, a statement of an `await:` block: the task keeps `test`,
// which tells an error result.
function $bubbles(t, test) {
  t.bubbleTest = test;
  return t;
}

// The end of an `await:` block that holds `task f(x)!` (native's
// `lsc_task_join_bubbling`): waits until every task started since `m` and
// not waited for has ended. Once one with a test has ended with an error,
// the others are asked to stop, and waited for too. That error, or
// `$SKIP`; the block's `!` returns the error. A task that stopped has no
// result, so it fails nothing. It is a join (`$join`): no stop cuts its
// parks, and once it is over its frame resumes with no hold, so a task
// stopped while it waited here gets `$CANCEL` at the block's end, as
// natively the check after the block stops it (S1-13 fourth review).
function $joinBubbling(m) {
  $current.held = true;
  return $joinBubblingWait(m);
}

function* $joinBubblingWait(m) {
  const t = $current;
  let failed = $SKIP;
  for (;;) {
    let pending = false;
    for (let c = t.owned; c !== null && c.seq > m; c = c.nextOwned) {
      if (!c.settled) {
        pending = true;
        c.watcher = t;
      } else if (failed === $SKIP && c.bubbleTest !== null && !c.unwound && c.bubbleTest(c.result)) {
        failed = c.result;
        for (let o = t.owned; o !== null && o.seq > m; o = o.nextOwned) $cancelTask(o);
      }
    }
    if (!pending) break;
    t.groupParked = true;
    t.held = true;
    yield $PARK;
  }
  t.held = false;
  return failed;
}

// `xs.parallelMap(f)`: the closure never waits, so the ranges native
// runs as up to sixteen tasks run here in order, in the caller, which is
// one of native's schedules. A closure takes no Semaphore permit, and the
// functions it calls give theirs back as they return (S2-18).
function $listParallelMap(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  for (let i = 0; i < n; i++) $listSet(out, i, fn(arr[i]));
  return out;
}

// S2-18: `xs.parallelMap(f, limit: n)` with a closure that never waits:
// one worker, in the caller, takes every element, which is one of
// native's schedules.
function $listParallelMapOne(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  for (let i = 0; i < n; i++) $listSet(out, i, fn(arr[i]));
  return out;
}

// S2-18: `xs.parallelMap(f, limit: n)` with a waiting closure, as native's
// `parallel_map_limit`: `min(n, length)` worker tasks each take the next
// element until none is left, or until the worker is asked to stop, which
// it checks after each call. The caller joins them, and a stop of the
// caller asks them to stop too (`$cancelTask`).
function $PMap(arr, fn, out) {
  this.arr = arr;
  this.fn = fn;
  this.out = out;
  this.next = 0;
}
$PMap.prototype = $NoProto;

// A worker that stops asks its caller, and so the other workers, to
// stop too (native's `lsc.task_stop_owner`): the list may have holes where
// no call ran, and the caller must not give it back. A worker stopped by
// its caller's stop finds the caller already stopping.
function* $pmapWorker(p) {
  const t = $current;
  const n = p.arr.length;
  try {
    for (;;) {
      if (t.stop) return;
      const i = p.next;
      if (i >= n) return;
      p.next = i + 1;
      $listSet(p.out, i, yield p.fn(p.arr[i]));
    }
  } finally {
    if (t.stop && t.owner !== null) $cancelTask(t.owner);
  }
}

function* $listParallelMapLimit(arr, fn, limit) {
  const n = arr.length;
  const out = new $Array(n);
  const p = new $PMap(arr, fn, out);
  const m = $mark();
  const k = limit < n ? limit : n;
  for (let w = 0; w < k; w++) $spawn($pmapWorker(p));
  yield $join(m);
  return out;
}

// `xs.map(f)` with a waiting closure: each item in order, as native.
function* $listMapWaiting(arr, fn) {
  const n = arr.length;
  const out = new $Array(n);
  for (let i = 0; i < n; i++) $listSet(out, i, yield fn($listElem(arr, i, "a list")));
  return out;
}

// `xs.flatMap(f)` with a waiting closure: as `$listFlatMap` in
// jsgen-runtime.js, each item in order, in the calling task, with the
// running length checked after each call.
function* $listFlatMapWaiting(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const inner = yield fn($listElem(arr, i, "a list"));
    const m = inner.length;
    if (k + m > 2147483647) {
      throw new $RangeErrorCtor("List.flatMap: the result would be longer than 2147483647 elements");
    }
    for (let j = 0; j < m; j++) $listSet(out, k++, $listElem(inner, j, "a list"));
  }
  return out;
}

// `xs.filter(f)`, `find`, `findIndex`, `any`, `all` and `count` with a
// waiting closure: as `$listFilter` and the rest in jsgen-runtime.js, each
// element in order, in the calling task, stopping where native stops.
function* $listFilterWaiting(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    if (yield fn(v)) $listSet(out, k++, v);
  }
  return out;
}

function* $listFindWaiting(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    if (yield fn(v)) return v;
  }
  return null;
}

function* $listFindIndexWaiting(arr, fn, safe) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (yield fn($listElem(arr, i, "a list"))) return safe ? i : $BigInt(i);
  }
  return null;
}

function* $listAnyWaiting(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (yield fn($listElem(arr, i, "a list"))) return true;
  }
  return false;
}

function* $listAllWaiting(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (!(yield fn($listElem(arr, i, "a list")))) return false;
  }
  return true;
}

function* $listCountWaiting(arr, fn) {
  const n = arr.length;
  let k = 0;
  for (let i = 0; i < n; i++) {
    if (yield fn($listElem(arr, i, "a list"))) k++;
  }
  return k;
}

// `xs.fold(start, f)` with a waiting closure: as `$listFold`, each element
// in order, in the calling task.
function* $listFoldWaiting(arr, total, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) total = yield fn(total, $listElem(arr, i, "a list"));
  return total;
}

// `xs.minBy(f)` and `xs.maxBy(f)` with a waiting key closure: as
// `$listMinBy` and `$listMaxBy` in jsgen-runtime.js, each element in order,
// in the calling task, its key computed once.
function* $listMinByWaiting(arr, fn, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = $listElem(arr, 0, "a list");
  let bestKey = yield fn(best);
  for (let i = 1; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    const key = yield fn(v);
    if (cmp(key, bestKey) < 0) {
      best = v;
      bestKey = key;
    }
  }
  return best;
}

function* $listMaxByWaiting(arr, fn, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = $listElem(arr, 0, "a list");
  let bestKey = yield fn(best);
  for (let i = 1; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    const key = yield fn(v);
    if (cmp(key, bestKey) > 0) {
      best = v;
      bestKey = key;
    }
  }
  return best;
}

// `h.then.map(f)`, `h.then!.m()`, `h.then.m()` (T3; native's
// `@lsc.then.run.<n>`, `spawn_then` in src/codegen/tasks.rs): a new task
// that the running task owns. It waits for `h`, then calls the
// continuation with the whole result, and the continuation's value is the
// new task's result. The handle and the closure were evaluated in the
// parent, in that order. `h` is never a host promise and no `then` is looked
// up: the wait is `$waitTask`, as `x <= h`. The closure is compiled code, so
// it is called directly, as `$listMapWaiting` calls its closure.
//
// A plain continuation (an arrow) has no generator frame: it is a plain
// call started as a task (`$spawnCall1`), whose one step first waits for
// `h` (`$thenWait`), then calls the arrow with the result.
function $spawnThen(h, fn) {
  const t = $spawn(null);
  t.plainFn = fn;
  t.plainN = 3;
  t.plainA = h;
  return t;
}

// The wait of a plain continuation `t`, the running task, on its handle:
// `true` when the result is in `t.input` and the call can run now; `false`
// when `t` parked on the handle (whose `$finish` sets `input` and enqueues
// it) or went to the tail of the run queue.
function $thenWait(t) {
  const h = t.plainA;
  t.plainA = undefined;
  t.plainN = 4;
  const token = $waitTask(h);
  if (token === $RESUME) return true;
  if (token === $YIELD) $enqueue(t);
  return false;
}

// A waiting continuation (a `function*`) runs as the task's next frame.
function* $thenWaiting(h, fn) {
  const r = yield $waitTask(h);
  return yield fn(r);
}

// ---------------------------------------------------------------------
// Channels and services (T2). A channel is a
// ring buffer of `cap` slots, a FIFO of parked senders (each with its
// value) and a FIFO of parked receivers. A task parks on one thing at a
// time, so both FIFOs link through the task records' own `wnext`, and a
// parked sender keeps its value in `sendValue`: an operation allocates
// nothing. A waiting operation is a plain function that returns the token
// its frame yields: `$YIELD` when it completed at once (the result is in
// the task's `input`, and the task goes to the tail of the run queue each
// time; natively, `send` and `receive` without a deadline yield before
// the operation, once in each 64 on a worker and before every one on bare
// metal (`taskChannelTurn`), while the timed and try operations yield
// after each answer given at once (`answered`)), or
// `$PARK` when the task waits for a waker, which sets `input` and enqueues
// it. Nothing spins, and no host timer runs.
//
// A channel value is a frozen object with a `null` prototype and no own
// property. Its state is a private field, stamped once by a class
// constructor that returns the object it is given, so only the functions
// below can reach the state, a look-alike object has no such field (the
// read throws), and two channel values are equal only when they are the
// same object. A service handle is stamped the same way by its own class.
// ---------------------------------------------------------------------

// Returns the object it is given, so a subclass's private field lands on it.
class $Stamp {
  constructor(o) {
    return o;
  }
}

class $ChannelStamp extends $Stamp {
  #c;
  constructor(o, c) {
    super(o);
    this.#c = c;
  }
  static state(h) {
    return h.#c;
  }
}

class $ServiceStamp extends $Stamp {
  #s;
  constructor(o, s) {
    super(o);
    this.#s = s;
  }
  static state(h) {
    return h.#s;
  }
}

const $channelOf = $ChannelStamp.state;
const $serviceOf = $ServiceStamp.state;

// A fresh, empty, frozen handle whose prototype is `null`, stamped with
// `state`. A `{}` literal whose prototype is then set to `null` keeps V8's
// fast properties, where `{ __proto__: null }` would not.
function $handle(Stamp, state) {
  const o = {};
  $ObjectSetPrototypeOf(o, null);
  new Stamp(o, state);
  return $ObjectFreeze(o);
}

// A ring's slots, at indices 0 to `cap - 1`.
function $Ring() {}
$Ring.prototype = $NoProto;

function $Channel(cap, mailbox) {
  this.ring = new $Ring();
  this.cap = cap;
  this.head = 0;
  this.count = 0;
  this.closed = false;
  this.sendHead = null;
  this.sendTail = null;
  this.recvHead = null;
  this.recvTail = null;
  // A service's mailbox: a parked caller waits for its reply, not for
  // room, so moving its request into the ring wakes nobody.
  this.mailbox = mailbox;
  // S2-18: the selects with an arm on this channel, which each change of
  // its ring or its close wakes to look again (`$Watcher`s).
  this.watchers = null;
}
$Channel.prototype = $NoProto;

function $chanRecord(cap, mailbox) {
  return new $Channel(cap, mailbox);
}

// `Channel<T>(capacity: n)`: the checker proved `1 <= n <= 1,000,000`.
function $chanNew(cap) {
  return $handle($ChannelStamp, $chanRecord(cap, false));
}

function $ringPush(c, v) {
  let i = c.head + c.count;
  if (i >= c.cap) i -= c.cap;
  c.ring[i] = v;
  c.count += 1;
  if (c.watchers !== null) $selectNotify(c);
}

function $ringShift(c) {
  const i = c.head;
  const v = c.ring[i];
  c.ring[i] = undefined;
  c.head = i + 1 === c.cap ? 0 : i + 1;
  c.count -= 1;
  if (c.watchers !== null) $selectNotify(c);
  return v;
}

// The value of a failed `send`, branded as every struct is.
function $channelClosed() {
  const o = new $Struct("ChannelClosed");
  return $ObjectFreeze(o);
}

// `send(v)` by task `t` (section 3.14.5 item 2): 0 when the value went to a
// parked receiver or into the ring, 1 when the channel is closed (the
// value is dropped), 2 when `t` parked with its value.
function $chanPut(c, t, v) {
  if (c.closed) return 1;
  const r = c.recvHead;
  if (r !== null) {
    // A receiver parks only on an empty ring, and a send wakes it at once.
    c.recvHead = r.wnext;
    if (c.recvHead === null) c.recvTail = null;
    r.wnext = null;
    r.input = v;
    if (r.recvTimer !== null) $chanRecvWoken(r);
    $enqueue(r);
    return 0;
  }
  if (c.count < c.cap) {
    $ringPush(c, v);
    return 0;
  }
  t.sendValue = v;
  t.wnext = null;
  if (c.sendTail === null) c.sendHead = t;
  else c.sendTail.wnext = t;
  c.sendTail = t;
  return 2;
}

// `receive()` by the running task (section 3.14.5 item 3): the first value
// in the ring, and the first parked sender's value moves into the ring;
// `null` once the channel is closed and empty; else the task parks.
function $chanTake(c) {
  const t = $current;
  if (c.count > 0) {
    t.input = $ringShift(c);
    $chanRefill(c);
    return $YIELD;
  }
  if (c.closed) {
    t.input = null;
    return $YIELD;
  }
  t.wnext = null;
  if (c.recvTail === null) c.recvHead = t;
  else c.recvTail.wnext = t;
  c.recvTail = t;
  return $PARK;
}

// After a value left the ring: the first parked sender's value moves in,
// and that sender goes on.
function $chanRefill(c) {
  const s = c.sendHead;
  if (s === null) return;
  c.sendHead = s.wnext;
  if (c.sendHead === null) c.sendTail = null;
  s.wnext = null;
  $ringPush(c, s.sendValue);
  s.sendValue = undefined;
  if (!c.mailbox) {
    s.input = null;
    $enqueue(s);
  }
}

// `x <= ch.send(v)`: `null`, or `ChannelClosed`.
function $chanSend(h, v) {
  const t = $current;
  const c = $channelOf(h);
  const s = $chanPut(c, t, v);
  if (s === 2) {
    t.onCancel = $chanSendCancel;
    t.cancelOn = c;
    return $PARK;
  }
  t.input = s === 0 ? null : $channelClosed();
  return $YIELD;
}

// `x <= ch.receive()`: the value, or `null` once closed and empty.
function $chanRecv(h) {
  const c = $channelOf(h);
  const r = $chanTake(c);
  if (r === $PARK) {
    $current.onCancel = $chanRecvCancel;
    $current.cancelOn = c;
  }
  return r;
}

// S1-13: a parked sender or receiver asked to stop leaves the channel; its
// value is dropped, and the wait's result is never read.
function $chanLeave(t, head, tail, c) {
  let prev = null;
  let at = head;
  while (at !== null && at !== t) {
    prev = at;
    at = at.wnext;
  }
  if (at === null) return false;
  const next = t.wnext;
  t.wnext = null;
  if (prev === null) {
    if (tail) c.recvHead = next;
    else c.sendHead = next;
  } else prev.wnext = next;
  if (tail ? c.recvTail === t : c.sendTail === t) {
    if (tail) c.recvTail = prev;
    else c.sendTail = prev;
  }
  return true;
}

function $chanSendCancel(t, c) {
  if (!$chanLeave(t, c.sendHead, false, c)) return;
  t.sendValue = undefined;
  t.input = null;
  $enqueue(t);
}

function $chanRecvCancel(t, c) {
  if (!$chanLeave(t, c.recvHead, true, c)) return;
  t.input = null;
  $enqueue(t);
}

// `now ch.close()` (section 3.14.5 item 4): every parked sender wakes with
// `ChannelClosed`, as native rejects a send "if the channel closes before
// the value enters its queue", and every parked receiver wakes with
// `null`. Values already in the ring are still received. A service caller
// parked on a full mailbox is not woken: native's `service_call` ignores
// the failed send and waits for a reply that never comes.
function $chanShut(c) {
  if (c.closed) return;
  c.closed = true;
  if (c.watchers !== null) $selectNotify(c);
  let s = c.sendHead;
  c.sendHead = null;
  c.sendTail = null;
  while (s !== null) {
    const next = s.wnext;
    s.wnext = null;
    s.sendValue = undefined;
    if (!c.mailbox) {
      s.input = $channelClosed();
      $enqueue(s);
    }
    s = next;
  }
  let r = c.recvHead;
  c.recvHead = null;
  c.recvTail = null;
  while (r !== null) {
    const next = r.wnext;
    r.wnext = null;
    r.input = null;
    if (r.recvTimer !== null) $chanRecvWoken(r);
    $enqueue(r);
    r = next;
  }
}

function $chanClose(h) {
  $chanShut($channelOf(h));
}

// `ok <= ch.trySend(v)` (S1-12), as native's `lsc.channel_try_send`: `true`
// when the value went to a parked receiver or into the ring, `false` when
// the ring is full (the value is dropped), `ChannelClosed` once closed. It
// never parks.
function $chanTrySend(h, v) {
  const c = $channelOf(h);
  const t = $current;
  if (c.closed) t.input = $channelClosed();
  else if (c.recvHead === null && c.count >= c.cap) t.input = false;
  else {
    $chanPut(c, t, v);
    t.input = true;
  }
  return $YIELD;
}

// `v <= ch.tryReceive()` (S1-12), as native's `lsc.channel_try_receive`:
// the first value in the ring, `null` while it is empty, `ChannelClosed`
// once the channel is closed and empty. It never parks.
function $chanTryRecv(h) {
  const c = $channelOf(h);
  if (c.count > 0) return $chanTake(c);
  $current.input = c.closed ? $channelClosed() : null;
  return $YIELD;
}

// The frames of `task ch.send(v)`, `task ch.receive()` and `task svc.m()`:
// the operands are already evaluated in the parent, as native's
// `spawn_call`.
function* $chanSendTask(h, v) {
  return yield $chanSend(h, v);
}

function* $chanRecvTask(h) {
  return yield $chanRecv(h);
}

function* $chanTrySendTask(h, v) {
  return yield $chanTrySend(h, v);
}

function* $chanTryRecvTask(h) {
  return yield $chanTryRecv(h);
}

// `log.into(out, err)`. The narrowing's value, made at
// the call that lists it (js_gen.lsc, `withExplicitCaps`), holds the two
// `Channel<str>` handles. `log` is `null` in a program's `main`, and in a
// callee a program passes `log` on as any capability value.
function $logInto(parent, out, err) {
  return $ObjectFreeze({ __proto__: null, out: out, err: err });
}

// One write of `text` to channel `which` (0 for `out`, 1 for `err`) of
// `link`, as native's `lsc.channel_log_into`: a send that never waits. It
// gives `null` when sent, else the write's `IoError` ("log.into: channel
// closed" or "log.into: channel full"), and sends nothing then.
function $logIntoSend(link, which, text) {
  const c = $channelOf(which === 0 ? link.out : link.err);
  if (c.closed) return $ioFailure("log.into: channel closed");
  if (c.recvHead === null && c.count >= c.cap) return $ioFailure("log.into: channel full");
  $chanPut(c, $current, text);
  return null;
}

// A log line: `fallback(text)` where `link` is `null`
// (the descriptors), else the line's text to the channel.
function $logIntoOr(link, which, text, fallback) {
  if (link === null) return fallback(text);
  return $logIntoSend(link, which, text);
}

// The lines a plain log call could not send under `log.into`, by why:
// [full, closed], as native's `lsc.log_into_lost` counts them; a program's
// end makes an otherwise-zero status 1 with a note (`$stdioStatusOf`).
const $logIntoLost = [0, 0];

// A plain log call's line, `log.info(x)` and the other levels:
// `fallback(text)` where `link` is `null`, else the line's text to the
// channel, and a line it could not send is counted (`$logIntoLost`). It
// gives nothing.
function $logIntoPlainOr(link, which, text, fallback) {
  if (link === null) {
    fallback(text);
    return null;
  }
  const c = $channelOf(which === 0 ? link.out : link.err);
  if (c.closed) {
    $logIntoLost[1]++;
    return null;
  }
  if (c.recvHead === null && c.count >= c.cap) {
    $logIntoLost[0]++;
    return null;
  }
  $chanPut(c, $current, text);
  return null;
}

// A byte write (`LogOutBytes`, `LogErrBytes`): the bytes as text where they
// are UTF-8, else the write's `IoError` ("log.into: bytes are not
// UTF-8"), as native checks before it sends.
function $logIntoBytesOr(link, which, w, fallback) {
  if (link === null) return fallback(w);
  const text = $bytesText(w);
  if (typeof text !== "string") return $ioFailure("log.into: bytes are not UTF-8");
  return $logIntoSend(link, which, text);
}

function* $serviceCallTask(h, run, waits) {
  return yield $serviceCall(h, run, waits);
}

// A service (section 3.14.5 item 6) is a runner task with a FIFO mailbox of
// 64 requests, as native's `lsc.service_new`. The live services of each
// root call form a list (`$Root.services`), so the end of that root's task
// (`main`, or one export call) closes their mailboxes and no other root's.
function $Service(state, root) {
  this.state = state;
  this.mailbox = new $Channel(64, true);
  this.root = root;
  this.prevService = null;
  this.nextService = null;
}
$Service.prototype = $NoProto;

// A request in a mailbox: the method call, and the task that waits for it.
function $Request(run, waits, task) {
  this.run = run;
  this.waits = waits;
  this.task = task;
}
$Request.prototype = $NoProto;

// `Counter()`: `state` holds the fields, already initialized in order.
function $serviceNew(state) {
  const root = $current === null ? null : $current.root;
  const s = new $Service(state, root);
  const h = $handle($ServiceStamp, s);
  // Outside a task (a plain `main`, or a library's plain export) no code
  // can call a service, since every call waits: its runner never starts.
  if (root === null || root.closing) {
    s.mailbox.closed = true;
    if (root === null) return h;
  } else {
    s.nextService = root.services;
    if (root.services !== null) root.services.prevService = s;
    root.services = s;
  }
  // The runner is detached: no task owns it, and no join waits for it.
  $enqueue($newTask($serviceRun(s), root));
  return h;
}

function $serviceUnlink(s) {
  const root = s.root;
  if (s.prevService !== null) s.prevService.nextService = s.nextService;
  else if (root !== null && root.services === s) root.services = s.nextService;
  if (s.nextService !== null) s.nextService.prevService = s.prevService;
  s.prevService = null;
  s.nextService = null;
}

// A root's task has ended: close its services' mailboxes, and those of any
// service it starts later.
function $closeServices(root) {
  root.closing = true;
  let s = root.services;
  while (s !== null) {
    const next = s.nextService;
    $chanShut(s.mailbox);
    s = next;
  }
}

// The runner: each request in turn, on the service's own state. A method
// that waits runs as a frame of the runner's task.
// S1-13: a method that waits for a task that stopped stops in
// turn (`$finish`), and `$CANCEL` comes out of its frame into this one.
// The runner then undoes that stop, so it serves the next request as
// before, and the caller, which gets no result, is asked to stop instead,
// as native's runtime/services.lsc does.
function* $serviceRun(s) {
  for (;;) {
    const req = yield $chanTake(s.mailbox);
    if (req === null) break;
    let v = undefined;
    let stopped = false;
    $current.request += 1;
    try {
      const out = $apply(req.run, undefined, [s.state]);
      v = req.waits ? yield out : out;
    } catch (e) {
      if (e !== $CANCEL) throw e;
      stopped = true;
      $current.stop = false;
      $current.unwound = false;
    }
    const caller = req.task;
    caller.input = v;
    if (stopped) $cancelTask(caller);
    $enqueue(caller);
  }
  $serviceUnlink(s);
}

// `x <= svc.m(a)`: `run` calls the method with the state and the arguments
// the caller already evaluated; `waits` says whether the method is a
// generator function. The caller parks until the runner has run it.
function $serviceCall(h, run, waits) {
  const t = $current;
  $chanPut($serviceOf(h).mailbox, t, new $Request(run, waits, t));
  return $PARK;
}

// ---------------------------------------------------------------------
// Generators (T4; docs/j1-js-backend.md
// "Slice T4"). A LightScript generator is a JS generator function. Calling
// it runs nothing, as native's constructor. Its JS generator object is the
// `Seq<T>` value: one per call, read by the consumer's own code through the
// captured `%GeneratorPrototype%.next`, never `for...of`, `yield*`,
// `return()` or `throw()`. An early `break` or an unread `Seq` drops the
// object, so no statement after its last `yield` runs.
//
// Two protocols, one per `Seq<T>` item type (the compiler's dispatch set):
//
// 1. Pure: no generator of that item type waits. Its body yields items
//    only, and a reader calls `$seqNextPure`, a plain function.
// 2. Waiting: some generator of that item type waits. Its body yields
//    items as plain values, and each request for the scheduler (a token,
//    or a waiting call's generator object) as the private token `$INNER`,
//    with the request in `$innerReq`. A reader calls `$seqNext` in its own
//    frame, so a wait parks the task that called `next()`, as native.
//
// No item is ever `$INNER`, `$SUSPEND`, a token or a generator object: an
// item is a LightScript value, and M25 forbids a `Seq` as an item.
// ---------------------------------------------------------------------

// `End`: the value of the built-in type `End`, distinct from `null`.
const $End = $ObjectFreeze({ __proto__: null });
// A waiting generator's body yields this for a request, never an item.
const $INNER = $ObjectFreeze({ __proto__: null });
// `$seqNext`'s answer when the read must wait: the frame is in `$seqFrame`.
const $SUSPEND = $ObjectFreeze({ __proto__: null });
// The request of the last `$INNER`, and the frame of the last `$SUSPEND`.
// Each is read at once by the code that receives the token.
let $innerReq = undefined;
let $seqFrame = undefined;
// The argument list of every `next` call here. `Reflect.apply` copies it
// before the generator runs, so a nested read cannot disturb it.
const $seqIn = [undefined];

function $seqResume(s, input) {
  $seqIn[0] = input;
  const r = $apply($genNext, s, $seqIn);
  $seqIn[0] = undefined;
  return r;
}

// The next item of a pure `Seq`, or `$End`. A struct iterator's adapter
// (`$h...`) yields `$End` itself: it calls the struct's `next` again on
// every read, as native does.
function $seqNextPure(s) {
  const r = $seqResume(s, undefined);
  return r.done ? $End : r.value;
}

// The next item of a waiting `Seq`, `$End`, or `$SUSPEND`. A request that
// resumes at once (`$RESUME`: its value is in the running task's `input`)
// is answered here, with no frame. Any other request needs the scheduler:
// the reader yields `$seqFrame`, which forwards it and the ones after it.
//
// S1-13: so does a `$RESUME` after which the task must stop (a wait for a
// task that stopped asks this one to stop, `$waitTask`): the scheduler
// would throw `$CANCEL` into a frame there, and `$seqSlow` passes it on to
// the generator. The request's hold (`held`, which a join sets while it
// runs) goes with it, and the new frame itself starts held, so its first
// step always runs: the reader's step into it does not use up the join's
// hold, nor throw `$CANCEL` into a frame that has not started, where it
// would never reach the generator.
function $seqNext(s) {
  let input = undefined;
  for (;;) {
    const r = $seqResume(s, input);
    if (r.done) return $End;
    const v = r.value;
    if (v !== $INNER) return v;
    const q = $innerReq;
    $innerReq = undefined;
    const t = $current;
    input = t.input;
    t.input = undefined;
    const hold = t.held;
    if (q !== $RESUME || (t.stop && !hold)) {
      $seqFrame = $seqSlow(s, q, input, hold);
      t.held = true;
      return $SUSPEND;
    }
  }
}

// The rest of a read that waits, as a frame of the reader's task. A request
// that completed at once left its result in the task's `input` (`$YIELD`):
// it goes back there before the request is yielded, since the scheduler's
// first step of a new frame takes `input`. The first request gets back its
// hold (`$seqNext`); a later one keeps the hold its join set as the
// generator ran in this frame's step.
//
// S1-13: once the reader's task stops at the generator's wait, `$CANCEL`
// reaches this frame, and the generator gets it in turn, at that wait (as
// native's generator ends at its wait, `unwind_exit`). Its `finally` blocks
// and the catch of a generator that starts tasks (src/jsgen/generators.rs)
// ask the tasks it started to stop and join them, an `await:` block's
// first: each join it asks for runs held, so no stop cuts it short, and
// once the join is over the generator gets `$CANCEL` again there, as
// `$step` throws it into a frame whose join is over. Once the generator's
// frame has ended, `$CANCEL` leaves this frame for the reader's. (S1-13
// fifth review: `$CANCEL` left this frame at once, the generator's joins
// never ran, and on node a reader that joins no tasks of its own ended
// with the generator's tasks still its children, which aborted the
// program.)
function* $seqSlow(s, q, pending, hold) {
  const t = $current;
  t.input = pending;
  t.held = hold;
  let r;
  for (;;) {
    let input;
    try {
      input = yield q;
    } catch (e) {
      if (e !== $CANCEL) throw e;
      break;
    }
    r = $seqResume(s, input);
    if (r.done) return $End;
    const v = r.value;
    if (v !== $INNER) return v;
    q = $innerReq;
    $innerReq = undefined;
  }
  for (;;) {
    t.input = undefined;
    // Throws `$CANCEL` once the generator's frame has ended.
    r = $apply($genThrow, s, [$CANCEL]);
    // Its `catch` and `finally` blocks only join: no item comes, and it
    // does not end without `$CANCEL`.
    if (r.done || r.value !== $INNER) throw $CANCEL;
    q = $innerReq;
    $innerReq = undefined;
    if (q === $RESUME) continue;
    t.held = true;
    try {
      yield q;
    } catch (e) {
      if (e !== $CANCEL) throw e;
    }
  }
}

// `s.collect()`: every item, in order, into a fresh list.
function $seqCollectPure(s) {
  const out = new $Array(0);
  for (;;) {
    const v = $seqNextPure(s);
    if (v === $End) return out;
    $listPush(out, v);
  }
}

function* $seqCollect(s) {
  const out = new $Array(0);
  for (;;) {
    let v = $seqNext(s);
    if (v === $SUSPEND) v = yield $seqFrame;
    if (v === $End) return out;
    $listPush(out, v);
  }
}


// ---------------------------------------------------------------------
// S2-18: `select:` (docs/m7-tasks.md, "Select"; native's `lsc.select`
// in runtime/channels.lsc).
// ---------------------------------------------------------------------

// A select that parks: its task, whether it still waits (a wake clears
// it, so a second wake does nothing), the channels and the tasks it
// watches, and the timer of its earliest deadline, or null.
function $SelectWait(t) {
  this.task = t;
  this.live = true;
  this.chans = null;
  this.tasks = null;
  this.tm = null;
}
$SelectWait.prototype = $NoProto;

// One select in a channel's `watchers` or a task's `selectors`.
function $Watcher(w, next) {
  this.w = w;
  this.next = next;
}
$Watcher.prototype = $NoProto;

// One select's registration list (`chans`, `tasks`): a value and the next.
function $SelectLink(value, next) {
  this.value = value;
  this.next = next;
}
$SelectLink.prototype = $NoProto;

// The channel `c` changed: each select that watches it looks again.
function $selectNotify(c) {
  const ws = c.watchers;
  c.watchers = null;
  $selectWakeAll(ws);
}

function $selectWakeAll(at) {
  while (at !== null) {
    const next = at.next;
    at.next = null;
    $selectWake(at.w);
    at = next;
  }
}

// The select's task runs again, once: it looks at its arms again.
function $selectWake(w) {
  if (!w.live) return;
  w.live = false;
  if (w.tm !== null) {
    $selectDisarm(w.tm);
    w.tm = null;
  }
  const t = w.task;
  t.onCancel = null;
  t.cancelOn = null;
  t.input = undefined;
  $enqueue(t);
}

// A stop of a task that parks in a select: it runs again, and the stop
// leaves the select's frame (`$step`).
function $selectCancel(t, w) {
  $selectWake(w);
}

// Takes `w` out of a `$Watcher` list; the list's new head.
function $watcherLeave(head, w) {
  let prev = null;
  let at = head;
  while (at !== null && at.w !== w) {
    prev = at;
    at = at.next;
  }
  if (at === null) return head;
  const next = at.next;
  at.next = null;
  if (prev === null) return next;
  prev.next = next;
  return head;
}

// The select stops watching: each channel's and task's list loses it.
function $selectLeave(w) {
  w.live = false;
  if (w.tm !== null) {
    $selectDisarm(w.tm);
    w.tm = null;
  }
  for (let at = w.chans; at !== null; at = at.next) {
    const c = at.value;
    c.watchers = $watcherLeave(c.watchers, w);
  }
  for (let at = w.tasks; at !== null; at = at.next) {
    const h = at.value;
    h.selectors = $watcherLeave(h.selectors, w);
  }
  w.chans = null;
  w.tasks = null;
}

// The select's draws: xorshift32, whose state every select shares.
let $selectState = 2463534242;
function $selectDraw(bound) {
  let x = $selectState;
  x ^= x << 13;
  x ^= x >>> 17;
  x ^= x << 5;
  $selectState = x >>> 0;
  return $selectState % bound;
}

// An int from the program, as a count of milliseconds.
function $selectMs(ms) {
  return typeof ms === "bigint" ? (ms > 4503599627370496n ? Infinity : $Number(ms)) : ms;
}

// Arm `i` of `arms`: its operation when it can go on, its value then; or
// `$SKIP`. The kinds are native's: 0 a receive, 1 a send, 2 a task, 3 a
// sleep (its deadline in `extra`), 4 a Ticker's `next`, and 7 a
// Semaphore's acquire (its waiter in `extra`).
function $selectTry(arms, i, extra) {
  const kind = arms[3 * i];
  const o = arms[3 * i + 1];
  if (kind === 0) {
    const c = $channelOf(o);
    if (c.count > 0) {
      const v = $ringShift(c);
      $chanRefill(c);
      return v;
    }
    return c.closed ? null : $SKIP;
  }
  if (kind === 1) {
    const c = $channelOf(o);
    if (c.closed) return $channelClosed();
    // Room, or a receiver that parks on the empty ring: the send goes at
    // once, as `$chanPut` without its park.
    if (c.recvHead === null && c.count >= c.cap) return $SKIP;
    $chanPut(c, $current, arms[3 * i + 2]);
    return null;
  }
  if (kind === 2) return o.settled ? o.result : $SKIP;
  if (kind === 3) return $now() >= extra[i] ? null : $SKIP;
  if (kind === 7) return $semTry($semOf(o), extra[i]) ? null : $SKIP;
  return $tickerTake(o);
}

// Each acquire arm but the one that ran (`chosen`, or -1) leaves its
// semaphore's queue, as native's `selectLeave`.
function $selectSemLeave(arms, n, extra, chosen) {
  for (let i = 0; i < n; i++) {
    if (i !== chosen && arms[3 * i] === 7) $semLeave($semOf(arms[3 * i + 1]), extra[i]);
  }
}

// `select:`: `arms` holds three entries for each arm, its kind, its object
// (a channel, a task, a Ticker, or a sleep's milliseconds) and a send's
// value. `mode` 1 has `else:`, which never parks; 2 looks at the arms in
// order, where 0 and 1 shuffle them on each look. The result is
// `[arm, value]`, `[n, undefined]` for `else:`. A stopping task never
// starts this frame (`$step` throws `$CANCEL` in first), and a stop while
// it parks leaves it with nothing taken. Once an arm has taken its value,
// the task is `held`: its arm runs, and stops at its next wait.
function* $select(arms, mode) {
  const t = $current;
  const n = (arms.length / 3) | 0;
  // Index stores go to `$Ring`s, whose prototype is null: a store into a
  // hole of an array would reach `Array.prototype`. `extra` holds a
  // sleep's deadline and an acquire's waiter.
  let extra = null;
  let acquires = false;
  for (let i = 0; i < n; i++) {
    const kind = arms[3 * i];
    if (kind === 3) {
      if (extra === null) extra = new $Ring();
      const ms = $selectMs(arms[3 * i + 1]);
      extra[i] = $now() + (ms > 0 ? ms : 0);
    } else if (kind === 7) {
      if (extra === null) extra = new $Ring();
      extra[i] = new $SemWaiter();
      acquires = true;
    }
  }
  const order = new $Ring();
  let waited = false;
  let w = null;
  let chosen = -1;
  try {
    for (;;) {
      for (let i = 0; i < n; i++) order[i] = i;
      if ((mode & 2) === 0) {
        for (let i = n - 1; i > 0; i--) {
          const j = $selectDraw(i + 1);
          const swap = order[i];
          order[i] = order[j];
          order[j] = swap;
        }
      }
      for (let k = 0; k < n; k++) {
        const i = order[k];
        const v = $selectTry(arms, i, extra);
        if (v === $SKIP) continue;
        chosen = i;
        if (acquires) $selectSemLeave(arms, n, extra, i);
        const kind = arms[3 * i];
        // An answer at once yields every time (native takes a channel turn
        // instead, one yield in each 64): a loop of selects on a channel
        // that is always ready lets the other tasks run.
        if (!waited) {
          t.held = true;
          yield $YIELD;
        }
        if (kind === 2) {
          const h = arms[3 * i + 1];
          $disown(h);
          // As after `r <= h`: a task that stopped stops this one.
          if (h.unwound) {
            $cancelTask(t);
            return [i, undefined];
          }
        }
        t.held = true;
        return [i, v];
      }
      if ((mode & 1) !== 0) {
        if (acquires) $selectSemLeave(arms, n, extra, -1);
        t.held = true;
        yield $YIELD;
        return [n, undefined];
      }
      w = new $SelectWait(t);
      let deadline = Infinity;
      for (let i = 0; i < n; i++) {
        const kind = arms[3 * i];
        const o = arms[3 * i + 1];
        if (kind === 0 || kind === 1) {
          const c = $channelOf(o);
          c.watchers = new $Watcher(w, c.watchers);
          w.chans = new $SelectLink(c, w.chans);
        } else if (kind === 2) {
          o.selectors = new $Watcher(w, o.selectors);
          w.tasks = new $SelectLink(o, w.tasks);
        } else if (kind === 7) {
          // The waiter queued in `$semTry`: a permit given to it wakes this
          // select (`$semGive`).
          extra[i].w = w;
        } else {
          const due = kind === 3 ? extra[i] : $tickerDue(o);
          if (due < deadline) deadline = due;
        }
      }
      if (deadline !== Infinity) w.tm = $selectArm(t, deadline, w);
      t.onCancel = $selectCancel;
      t.cancelOn = w;
      waited = true;
      yield $PARK;
      t.onCancel = null;
      t.cancelOn = null;
      $selectLeave(w);
      w = null;
      if (acquires) for (let i = 0; i < n; i++) if (arms[3 * i] === 7) extra[i].w = null;
    }
  } finally {
    if (w !== null) $selectLeave(w);
    // A stop: no acquire arm ran, and each waiter leaves its queue, giving
    // on a permit it was given meanwhile.
    if (acquires) $selectSemLeave(arms, n, extra, chosen);
  }
}

// S2-18: a Semaphore, `Semaphore(permits: n)`, as native's in
// runtime/channels.lsc: the permits free, and the queue of the acquires
// that wait, oldest first. A release gives its permit straight to the
// first waiter (`$semGive`), so a task that releases and acquires again
// queues behind those that wait, and while one waits no permit is free. A
// permit belongs to the function call that took it (S2-18): each
// task keeps the permits it holds as `$Held`s on `t.permits`, newest
// first, numbered by its count. A call that takes or releases one notes
// the count as it starts (`$permitMark`), as does each pass of a loop
// whose body takes one, and the call's or the pass's `finally` gives back
// every permit taken since (`$permitsTo`). A release gives back the newest
// of the releasing call's own, and a task's end gives back any it still
// holds (`$finish`).
class $SemStamp extends $Stamp {
  #s;
  constructor(o, s) {
    super(o);
    this.#s = s;
  }
  static state(h) {
    return h.#s;
  }
}
const $semOf = $SemStamp.state;

function $Sem(permits) {
  this.free = permits;
  this.head = null;
  this.tail = null;
}
$Sem.prototype = $NoProto;

// An acquire arm's place in a queue: the next waiter, its state (0 not
// queued, 1 queued, 2 given a permit not taken yet), and the select that
// parks on it, or null.
function $SemWaiter() {
  this.next = null;
  this.state = 0;
  this.w = null;
}
$SemWaiter.prototype = $NoProto;

// One permit a task holds: its semaphore, its number and the next older.
function $Held(s, n, next) {
  this.sem = s;
  this.n = n;
  this.next = next;
}
$Held.prototype = $NoProto;

// Outside a task (a library's plain export), the permits are the
// runtime's own.
const $heldOutside = { __proto__: null, permits: null, permitCount: 0 };

function $holder() {
  return $current !== null ? $current : $heldOutside;
}

function $semNew(permits) {
  return $handle($SemStamp, new $Sem($selectMs(permits)));
}

// A permit goes to the first waiter, whose select looks again, or else
// back to the free ones.
function $semGive(s) {
  const q = s.head;
  if (q === null) {
    s.free += 1;
    return;
  }
  s.head = q.next;
  if (s.head === null) s.tail = null;
  q.next = null;
  q.state = 2;
  const w = q.w;
  if (w !== null) {
    q.w = null;
    $selectWake(w);
  }
}

// An acquire arm's look: true once it holds a permit; else its waiter
// queues, if it was not.
function $semTry(s, q) {
  if (q.state === 2) {
    q.state = 0;
    $holdAdd(s);
    return true;
  }
  if (q.state === 0) {
    if (s.free > 0) {
      s.free -= 1;
      $holdAdd(s);
      return true;
    }
    q.next = null;
    q.state = 1;
    if (s.tail === null) s.head = q;
    else s.tail.next = q;
    s.tail = q;
  }
  return false;
}

// The waiter of an arm that did not run leaves the queue; a permit it was
// given goes on to the next.
function $semLeave(s, q) {
  q.w = null;
  if (q.state === 1) {
    let prev = null;
    let at = s.head;
    while (at !== null && at !== q) {
      prev = at;
      at = at.next;
    }
    if (at !== null) {
      if (prev === null) s.head = q.next;
      else prev.next = q.next;
      if (s.tail === q) s.tail = prev;
    }
    q.next = null;
  } else if (q.state === 2) {
    q.state = 0;
    $semGive(s);
  }
  q.state = 0;
}

function $semTryAcquire(h) {
  const s = $semOf(h);
  if (s.free === 0) return false;
  s.free -= 1;
  $holdAdd(s);
  return true;
}

// `s.release()`: the newest of the semaphore's permits that the releasing
// call took (numbered from `mark` on) goes back; false, giving back
// nothing, when that call holds none.
function $semRelease(h, mark) {
  const s = $semOf(h);
  const holder = $holder();
  let prev = null;
  for (let at = holder.permits; at !== null && at.n >= mark; at = at.next) {
    if (at.sem === s) {
      if (prev === null) holder.permits = at.next;
      else prev.next = at.next;
      $semGive(s);
      return true;
    }
    prev = at;
  }
  return false;
}

function $holdAdd(s) {
  const h = $holder();
  h.permits = new $Held(s, h.permitCount, h.permits);
  h.permitCount += 1;
}

// The mark of a call or a loop's pass that takes or releases a permit.
function $permitMark() {
  return $holder().permitCount;
}

// The end of that call or pass: each permit taken from `mark` on goes
// back. They are the newest, at the list's head.
function $permitsTo(mark) {
  const h = $holder();
  while (h.permits !== null && h.permits.n >= mark) {
    const at = h.permits;
    h.permits = at.next;
    $semGive(at.sem);
  }
}

// Every permit on the list `held` goes back.
function $permitsEnd(held) {
  for (let at = held; at !== null; at = at.next) $semGive(at.sem);
}

// S2-18: a Ticker (`clock.tickerMs(n)`, native's `lsc.ticker_new`): its
// start and period, in ms on `$now`'s clock, and the tick taken last, by
// number. Tick `k` is due `k` periods after the start; a `next` takes
// every tick due, so the ticks keep to the start's grid and do not drift.
// The handle is stamped as a channel's is.
class $TickerStamp extends $Stamp {
  #k;
  constructor(o, k) {
    super(o);
    this.#k = k;
  }
  static state(h) {
    return h.#k;
  }
}
const $tickerOf = $TickerStamp.state;

function $Ticker(start, period) {
  this.start = start;
  this.period = period;
  this.last = 0;
}
$Ticker.prototype = $NoProto;

function $tickerMake(ms) {
  return $handle($TickerStamp, new $Ticker($now(), $selectMs(ms)));
}

// When the next tick is due.
function $tickerDue(h) {
  const k = $tickerOf(h);
  return k.start + (k.last + 1) * k.period;
}

// The ticks due since the one taken last, now taken, as an int in
// `1..1_000_000_000` (a `number`), or `$SKIP` when none is due.
function $tickerTake(h) {
  const k = $tickerOf(h);
  const due = $MathTrunc(($now() - k.start) / k.period);
  if (due <= k.last) return $SKIP;
  const ticks = due - k.last;
  k.last = due;
  return ticks > 1000000000 ? 1000000000 : ticks;
}
