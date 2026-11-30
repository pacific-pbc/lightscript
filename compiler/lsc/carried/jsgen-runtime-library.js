
// ---------------------------------------------------------------------
// The library tail (`lsc build --target node`, the default): a library
// never runs `main`, installs no process listener and has no path that
// ends the process (section 3.14.6 item 4.2; `src/jsgen/entry.rs`). It never
// throws out of a scheduler slice either: a slice that the captured
// `setImmediate` runs has no caller, so a throw there would be an uncaught
// exception that ends a node host with exit status 1.
//
// A waiting export (section 3.14.8; docs/j1-js-backend.md, "Slice T5")
// returns a plain `%Promise%` made by the `Promise` constructor captured
// below. Its call is a root call (`$Root`): its root task, the tasks that
// task starts, and the services they make. No value that could wake a
// task (a task handle, a channel, a service, a sequence) crosses an export
// (section 3.14.8 item 6), so the tasks of one call can wake only each
// other. The promise settles only through the resolve and reject functions
// that the constructor gave, with a value that LightScript computed or one
// that the host's own code threw for this call (a rejection one microtask
// later, `$deliver`):
// 1. the root task ends: the result, copied out (`$copyOut`), resolves it;
// 2. every task of the call waits and nothing can wake one: it rejects with
//    `<export>: deadlock: every task is waiting`, and the
//    call's tasks are dropped. Other calls run on;
// 3. a JS object's method that a task of the call ran threw, or its result
//    was refused: it rejects with the thrown value, and the call's tasks
//    are dropped (`$rootFault`). Other calls run on;
// 4. any other JS exception inside the scheduler (a runtime bug, or a plain
//    recursion past node's stack): it rejects with `<export>: runtime error
//    on the node target: <message>`, and so does every other pending call.
//    The scheduler state may be broken, so the runtime is unusable: every
//    later call returns a rejected promise at once (section 3.14.6 item
//    4.2).
//
// A host can call an export from a stack that is nearly full. The export
// never throws for that, except in one case: when the host's own call into
// the export overflows before the export's first statement runs. Then no
// runtime code ran and no state changed. Otherwise (`$hasRoom`):
// 1. a call with too little stack left returns `$noStack`, one frozen
//    promise made at load and already rejected, and changes nothing;
// 2. a call with little stack left runs its first slice from a microtask,
//    on a shallow stack, instead of inline;
// 3. a call whose first slice overflows anyway takes the abort path above
//    (`$runSlice` stops the scheduler with plain stores first);
// 4. a settling call that cannot go out leaves its root on the pending
//    list, and `$flush` sends it from a shallower stack. No root is ever
//    dropped unsettled (`$deliver`).
// ---------------------------------------------------------------------

const $Promise = globalThis.Promise;

// The root calls whose promise has not settled yet, linked through
// `prevRoot` and `nextRoot`. A root leaves the list once its settling call
// has gone out (`outcome` 3).
let $rootsHead = null;
// Roots on that list with an outcome whose settling call has not gone out.
let $owed = 0;
// The export whose task threw, once `$abort` has read it; the error that
// then rejects every pending call, once built.
let $abortName = null;
let $abortError = null;
// The target that error names: a page's tail (jsgen-runtime-dom.js) makes
// it "dom" at load.
let $abortTarget = "node";

function $rootLink(root) {
  root.nextRoot = $rootsHead;
  if ($rootsHead !== null) $rootsHead.prevRoot = root;
  $rootsHead = root;
}

function $rootUnlink(root) {
  if (root.prevRoot !== null) root.prevRoot.nextRoot = root.nextRoot;
  else if ($rootsHead === root) $rootsHead = root.nextRoot;
  if (root.nextRoot !== null) root.nextRoot.prevRoot = root.prevRoot;
  root.prevRoot = null;
  root.nextRoot = null;
}

// A promise and its two settling functions. The executor is this module's
// own arrow, and it stores both functions in a record whose prototype is
// `$NoProto`, so no store reaches a setter.
function $Capability() {
  this.promise = undefined;
  this.resolve = undefined;
  this.reject = undefined;
}
$Capability.prototype = $NoProto;

function $capability() {
  const c = new $Capability();
  c.promise = new $Promise((resolve, reject) => {
    c.resolve = resolve;
    c.reject = reject;
  });
  return c;
}

// Calls a settling function. A built-in resolve or reject function throws
// nothing; the `try` keeps a host's promise hook (`async_hooks`), which
// runs inside it, from reaching the scheduler.
function $settle(fn, v) {
  try {
    fn(v);
  } catch (e) {
    // The promise has settled or cannot; there is nothing to report to.
  }
}

// Whether the stack has room for `n` frames of `$probe`. An export call
// asks twice (`$runExport`):
// 1. 4,096 frames: ample room, and the first slice runs inline;
// 2. 512 frames: room to make a promise and link the call, and the first
//    slice runs from a microtask, on a shallow stack. Below that,
//    `new $Promise` could overflow inside its own executor, which gives a
//    promise rejected with no handler; node's rejection callback then
//    overflows too and writes to standard error. So the call is refused
//    (`$noStack`).
// A first slice that overflows anyway takes the abort path.
function $probe(n) {
  return n === 0 ? 0 : $probe(n - 1) + 1;
}

function $hasRoom(n) {
  try {
    $probe(n);
    return true;
  } catch (e) {
    return false;
  }
}

// The first slice of a call that started with little room left: a
// microtask runs it, from the captured `then` on `$tick`, as for a
// rejection. A microtask, not `setImmediate`: node runs a microtask under a
// host that patched what its own `setImmediate` dispatch uses (deviation 1
// of "Slice T5"), and a `setImmediate` callback would never run there. Each
// such call queues its own microtask, so each gets one slice, as an inline
// call does.
function $runDeferred() {
  $deferredQueued -= 1;
  try {
    if (!$inSlice && $qHead !== null) $runSlice();
    if ($qHead !== null && !$sliceScheduled && !$inSlice && $deferredQueued === 0 && $unusable === null) {
      $scheduleSlice();
    }
  } catch (e) {
    // `$runSlice` throws only if its own entry overflows, which a
    // microtask's shallow stack makes unlikely. Fail closed anyway.
    $stop(e, null, "lsc");
  }
  $flush();
  $sliceIdle();
}

// A rejection waits for one microtask, so a host that awaits the call at
// once has its handler in place first. A promise rejected with no handler
// enters node's unhandled-rejection bookkeeping, which iterates a `Map` with
// the iterator protocol when it runs: a host that patched
// `%IteratorPrototype%[Symbol.iterator]` then ends with exit status 1, although
// it handles every rejection (docs/j1-js-backend.md, "Slice T5").
//
// The microtask comes from the `then` of `%Promise.prototype%`, captured at
// load, on `$tick`, a promise this runtime made and fulfilled at load. `then`
// reads `constructor` on its receiver to find the species; `$tick` has an
// own `constructor` of `undefined`, so that read stops at `$tick`, and the
// built-in `%Promise%` makes the derived promise with no `Symbol.species`
// lookup (section 3.14.9 item 2.2). The callback never throws (`$settle`),
// so the derived promise never rejects. The export's own promise gets no
// property (section 3.14.8 item 4.4). `$rejectLater` throws if `then` cannot
// be called (a stack overflow); each caller handles that.
const $promiseThenFn = $Promise.prototype.then;
const $tick = new $Promise((resolve) => {
  resolve(undefined);
});
$ObjectDefineProperty($tick, "constructor", {
  __proto__: null,
  value: undefined,
  writable: false,
  enumerable: false,
  configurable: false,
});

function $rejectLater(reject, e) {
  $apply($promiseThenFn, $tick, [
    () => {
      $settle(reject, e);
      $flush();
    },
  ]);
}

// The promise a call with too little stack gets: made at load, rejected
// once a handler of this runtime is on it, so node never sees it rejected
// with no handler. The handler goes on through the captured `then`, with an
// own `constructor` of `undefined` for that call only, as on `$tick`; the
// property is then deleted, so the promise is plain again.
//
// Every refused caller gets this one promise and its one error, so both are
// frozen: a caller that defines `then` or `constructor` on them, or changes
// the error's `message`, would otherwise change what every later refused
// caller sees. A frozen promise still rejects and still takes handlers.
const $noStack = (() => {
  const c = $capability();
  $ObjectDefineProperty(c.promise, "constructor", {
    __proto__: null,
    value: undefined,
    writable: false,
    enumerable: false,
    configurable: true,
  });
  $apply($promiseThenFn, c.promise, [undefined, () => {}]);
  delete c.promise.constructor;
  $ObjectFreeze(c.promise);
  c.reject($ObjectFreeze(new $ErrorCtor("lsc: a waiting export was called with too little stack left")));
  return c.promise;
})();

// An export whose argument check failed: a rejected promise with the
// `TypeError`, so `await` and `.catch` both see it (section 3.14.8 item 2).
// It never throws: with too little stack, it returns `$noStack`.
function $rejected(e) {
  try {
    if (!$hasRoom(512)) return $noStack;
  } catch (e2) {
    return $noStack;
  }
  try {
    const c = $capability();
    $rejectLater(c.reject, e);
    return c.promise;
  } catch (e2) {
    return $noStack;
  }
}

// The message of the error that stopped the runtime.
function $abortText() {
  return $unusable === "" || $unusable === null ? "an exception" : $unusable;
}

// A waiting export's call: `gen` is the export's generator, made from the
// checked copies of the arguments; `out` sends the result out, or is `null`
// when it goes out as it is: `$handleOut` for an interface value, or a
// generated helper that copies and freezes each list in the result
// (`Ctx::value_out`); a throw in it rejects only this call (`$rootDone`).
// The call's first slice runs at once, inside the call,
// so a call whose work fits one slice settles before it returns, with no
// host callback. Work past one slice (1,000 steps or 5 ms) goes on through the
// captured `setImmediate`. A call made while a slice runs (from a host
// callback inside a step, which only a host's promise hook can make) joins
// that slice's queue.
//
// It never throws once its first statement runs. With too little stack it
// returns `$noStack`; with little stack, the first slice runs from a
// microtask instead of inline (`$hasRoom`). A throw while it links the call
// into the scheduler takes the abort path, which rejects this call too.
// Every call it makes outside a `try` is one whose entry cannot overflow
// once `$hasRoom(512)` passed, and each such function guards its own body.
function $runExport(name, gen, out) {
  let inline;
  try {
    inline = $hasRoom(4096);
    if (!inline && !$hasRoom(512)) return $noStack;
  } catch (e) {
    return $noStack;
  }
  try {
    $flush();
  } catch (e) {
    return $noStack;
  }
  let c;
  try {
    c = $capability();
  } catch (e) {
    return $noStack;
  }
  if ($unusable !== null) {
    try {
      $rejectLater(
        c.reject,
        new $ErrorCtor(name + ": the runtime stopped after an earlier runtime error: " + $abortText())
      );
    } catch (e) {
      return $noStack;
    }
    return c.promise;
  }
  let linked = false;
  try {
    const root = new $Root(name, out, c.resolve, c.reject);
    $rootLink(root);
    linked = true;
    const t = $newTask(gen, root);
    root.task = t;
    if ($inSlice) {
      $enqueue(t);
      return c.promise;
    }
    t.qnext = null;
    if ($qTail === null) $qHead = t;
    else $qTail.qnext = t;
    $qTail = t;
    root.queued += 1;
    if (!inline) {
      $apply($promiseThenFn, $tick, [$runDeferred]);
      $deferredQueued += 1;
      return c.promise;
    }
  } catch (e) {
    // The state may be torn: stop with plain stores first, as `$runSlice`
    // does. A call that never reached the pending list gets `$noStack`,
    // since its own promise may never settle; a linked one is rejected by
    // `$flush` with the rest.
    $stopNow();
    $sliceIdle();
    if (!linked) return $noStack;
    try {
      $stop(e, null, name);
      $flush();
    } catch (e2) {
      // The stores above made the runtime unusable; the next flush (the
      // next export call) rejects the call.
    }
    return c.promise;
  }
  try {
    $runSlice();
    // A slice that stopped short of scheduling the next one (a stack
    // overflow inside it takes the abort path, but a `setImmediate` call
    // can also be the one that overflowed): from here, with more stack, try
    // again.
    if ($qHead !== null && !$sliceScheduled && !$inSlice && $deferredQueued === 0 && $unusable === null) {
      $scheduleSlice();
    }
  } catch (e) {
    $stopNow();
    try {
      $stop(e, null, name);
    } catch (e2) {
      // See above.
    }
  }
  try {
    $flush();
  } catch (e) {
    // The next flush sends what this one could not.
  }
  $sliceIdle();
  return c.promise;
}

// The stores that stop the scheduler. Plain stores cannot throw, but a call
// to this function can overflow at its entry. So `$runSlice`'s `catch`,
// which can run on any stack, writes them inline; `$runExport` calls this
// only after `$hasRoom(512)` passed, with room to spare.
function $stopNow() {
  $qHead = null;
  $qTail = null;
  $liveTasks = 0;
  $failed = true;
  if ($unusable === null) $unusable = "";
}

// A throw in `$runExport` outside any slice: the state may be torn, so the
// runtime stops as `$runSlice` does. A call that never reached the pending
// list (`reject`, when not `null`) is rejected here.
function $stop(e, reject, name) {
  $stopNow();
  if ($abortName === null) {
    $abortName = name;
    try {
      $unusable = $errorText(e);
    } catch (e2) {
      // `$abortText` gives the fallback.
    }
  }
  if (reject !== null) {
    try {
      $rejectLater(
        reject,
        new $ErrorCtor(name + ": runtime error on the " + $abortTarget + " target: " + $abortText())
      );
    } catch (e2) {
      // With no stack to reject, the promise stays pending; nothing else
      // refers to it.
    }
  }
}

// The result, as the host sees it (section 3.14.8 item 4). A primitive and
// a struct (frozen, with a `null` prototype) go out as they are. A list is
// copied into a fresh array, level by level, and frozen. Before the freeze,
// each copy gets an own `then` of `undefined`: resolving a promise with an
// object reads its `then`, and this read then stops at the copy, so a
// patched `Object.prototype.then` or `Array.prototype.then` never runs.
// With `open`, a plain export's result (src/jsgen/objects.rs,
// `plain_result_out`), each level is copied and left unfrozen, as such a
// result was before: the copy only keeps lsc's own arrays from the host.
function $copyOut(v, depth, open) {
  if (depth === 0) return v;
  const n = v.length;
  const out = new $Array(n);
  for (let i = 0; i < n; i++) $listSet(out, i, $copyOut($listElem(v, i, "a result"), depth - 1, open));
  return open ? out : $sealOut(out);
}

// Freezes `out`, a fresh array on its way to the host, after it gets an own
// `then` of `undefined` (`$copyOut`). A JS method's argument goes out the
// same way (`Ctx::value_out`).
function $sealOut(out) {
  $ObjectDefineProperty(out, "then", {
    __proto__: null,
    value: undefined,
    writable: false,
    enumerable: false,
    configurable: false,
  });
  return $ObjectFreeze(out);
}

// Sends a root's settling call. A resolve goes out at once, a rejection one
// microtask later (`$rejectLater`). If the call throws (a stack overflow,
// or a host's promise hook), the root stays owed and `$flush` tries again;
// settling a promise twice does nothing. A root is never dropped:
// 1. after three throws of its resolve, the runtime takes the abort path
//    (`$stop`), and the root goes back to pending, so the next flush
//    rejects it with the abort error;
// 2. a rejection that throws stays owed, and every flush tries it again.
//    Only a stack overflow makes `$rejectLater` throw.
function $deliver(r) {
  try {
    if (r.outcome === 1) r.resolve(r.outValue);
    else $rejectLater(r.reject, r.outValue);
  } catch (e) {
    r.tries += 1;
    if (r.outcome === 1 && r.tries >= 3) {
      r.outcome = 0;
      r.outValue = undefined;
      $owed -= 1;
      $stop(e, null, r.name);
    }
    return;
  }
  r.outcome = 3;
  $owed -= 1;
  $rootUnlink(r);
}

function $decide(r, outcome, value) {
  r.outcome = outcome;
  r.outValue = value;
  $owed += 1;
  $deliver(r);
}

// Sends every owed settling call, and after an abort rejects every call
// still pending and stops every armed timeout (`$timersStop`). It runs
// where the stack is shallow: at the start and end of each export call,
// after each slice from `setImmediate`, and in each rejection's microtask.
// It never throws; what it cannot send now stays on the list for the next
// flush.
function $flush() {
  try {
    if ($unusable !== null) $timersStop();
    if ($owed === 0 && ($unusable === null || $rootsHead === null)) return;
    let r = $rootsHead;
    while (r !== null) {
      const next = r.nextRoot;
      if (r.outcome === 0 && $unusable !== null) {
        if ($abortError === null) {
          const name = $abortName === null ? "lsc" : $abortName;
          // One error for every pending call, so it is frozen, as `$noStack`.
          $abortError = $ObjectFreeze(
            new $ErrorCtor(name + ": runtime error on the " + $abortTarget + " target: " + $abortText())
          );
        }
        $decide(r, 2, $abortError);
      } else if (r.outcome === 1 || r.outcome === 2) {
        $deliver(r);
      }
      r = next;
    }
  } catch (e) {
    // Too little stack: the rest waits for the next flush.
  }
}

// An export call's root task has ended with `value`. `root.out` makes the
// value that goes out (`$runExport`). It reads only lsc values, so a throw
// there, such as a `RangeError` on a recursive struct thousands of levels
// deep, rejects only this call; the scheduler goes on. An interface result
// leaves as a handle, which has no prototype and so no `then` to read.
//
// The root task's step ends here, so no lsc task is current from now on.
// `$current` is cleared first: the settling call can run a host's promise
// hook, and an export that the hook calls then runs as a host call does,
// as inside a JS method. A JS method that such an export calls throws to
// its own caller (`$jsFault`).
function $rootDone(root, value) {
  $current = null;
  if (root.outcome !== 0) return;
  let v = value;
  if (root.out !== null) {
    try {
      v = root.out(value);
    } catch (e) {
      $decide(root, 2, new $ErrorCtor(root.name + ": the result cannot go out: " + $errorText(e)));
      return;
    }
  }
  $decide(root, 1, v);
}

// S1-13: the export call's root task stopped at a wait (it waited for a
// task that stopped): the call's promise rejects.
function $rootCancelled(root) {
  $current = null;
  if (root.outcome !== 0) return;
  $decide(root, 2, new $ErrorCtor(root.name + ": cancelled"));
}

// Every task of `root` waits, and nothing can wake one (`$runSlice`). Its
// tasks are dropped: nothing refers to them but each other. If the call's
// promise is still pending, it rejects. A settled call can still have a
// service runner stuck in a method; it is dropped the same way.
function $rootStuck(root) {
  $liveTasks -= root.live;
  root.live = 0;
  if (root.outcome !== 0) return;
  const err = new $ErrorCtor(root.name + ": deadlock: every task is waiting");
  $decide(root, 2, err);
}

// A JS object's method threw, or its result was refused, in a task of
// `root` (a `$Fault`, from `$runSlice`): this call alone fails. Its tasks
// are dropped, as `$rootStuck` drops them, and the queued ones leave the
// run queue. The promise rejects with the thrown value, as a plain export
// throws it to its caller and an argument check rejects with it
// (`$rejected`). A settled call can still have a service runner that calls
// a JS method; it is dropped the same way. Its timers go too
// (`$timersDrop`).
function $rootFault(root, value) {
  $unqueueRoot(root);
  $liveTasks -= root.live;
  root.live = 0;
  $timersDrop(root);
  $hostWaitsDrop(root);
  if (root.outcome !== 0) return;
  $decide(root, 2, value);
}

// The run queue is empty and tasks are live: each root call with a live
// task is stuck. `$runSlice` already found each one after its last step, so
// this is a second check.
function $deadlock() {
  let r = $rootsHead;
  while (r !== null) {
    const next = r.nextRoot;
    if (r.live > 0 && r.pending === 0) $rootStuck(r);
    r = next;
  }
}

// A JS exception left the scheduler while task `t` (or no task) ran.
// `$runSlice` has already stopped the scheduler. This records the export
// whose call ran `t` and the message, and `$flush` rejects every pending
// call with one `Error` that names both.
function $abort(e, t) {
  if ($abortName === null) {
    $abortName = "lsc";
    try {
      if (t !== undefined && t !== null) $abortName = t.root.name;
      $unusable = $errorText(e);
    } catch (e2) {
      // `$abortText` gives the fallback.
    }
  }
  $flush();
}

// ---------------------------------------------------------------------
// Capabilities across a library export (docs/j1-js-backend.md,
// "Capabilities across a library export"). An export that
// lists `clock`, `random`, `log`, `log.stdout` or `log.stderr` takes a
// capability object first, which `caps(grant)` makes (the module exports it
// as `caps`). The export checks the object before anything else
// (`$capsIn`): it must be one this copy of the library made, and grant
// every capability the export lists. The checker lets code use a
// capability only when every caller up to the export holds it, so an
// operation below runs only under an export whose caller granted it, and
// checks nothing itself (the hooks of jsgen-runtime-timers.js do nothing).
// ---------------------------------------------------------------------

// A capability object: a frozen, null-prototype object with no own
// property, stamped with its grant in a private field, as a handle is. Each
// module instance evaluates its own class, so an object from another copy
// of the library has no `#grant` here. `#grant in c` runs no getter and no
// `Proxy` trap.
class $CapsStamp extends $StampBase {
  #grant;
  constructor(o, g) {
    super(o);
    this.#grant = g;
  }
  static grantOf(c) {
    return c !== null && typeof c === "object" && #grant in c ? c.#grant : undefined;
  }
}

const $capsGrantOf = $CapsStamp.grantOf;

// The capabilities other than these that a function can list, none of
// which crosses a library export yet: `caps` names them as such.
const $capsLater = $ObjectFreeze([
  "fs", "fs.read", "fs.write", "proc", "net", "listen", "args", "env", "stdio",
  "signals", "mem", "gpu", "camera", "keychain", "arch", "irq",
]);

// A page's own capabilities, which no library export takes: a JS or node
// library never lists them (src/check/targets.rs).
const $capsPage = $ObjectFreeze(["dom", "storage"]);

function $capsIsLater(k) {
  for (let i = 0; i < $capsLater.length; i++) if ($capsLater[i] === k) return true;
  return false;
}

// `caps(grant)`: a capability object that grants each capability `grant`
// names with an own data property whose value is `true`, as in
// `caps({ clock: true, log: true })`. `log` grants `log.stdout` and
// `log.stderr` too. Reading the host's object may run its own `Proxy`
// traps; this runs before any export call, outside the scheduler.
function $caps(grant) {
  if (grant === null || typeof grant !== "object") {
    throw new $TypeErrorCtor("caps: expected an object that names each capability, such as { clock: true }");
  }
  const g = { __proto__: null, clock: false, random: false, log: false, "log.stdout": false, "log.stderr": false };
  const keys = $ownKeys(grant);
  const n = keys.length;
  for (let i = 0; i < n; i++) {
    const k = keys[i];
    if (typeof k !== "string") throw new $TypeErrorCtor("caps: a capability's name is a string");
    const d = $getOwnPropertyDescriptor(grant, k);
    if (d === undefined) continue;
    if (!$hasOwn(d, "value") || d.value !== true) {
      throw new $TypeErrorCtor(`caps: \`${k}\` must be \`true\``);
    }
    if ($hasOwn(g, k)) g[k] = true;
    else if (k === "task") {
      throw new $TypeErrorCtor("caps: `task` needs no grant: an export starts tasks on this library's own scheduler");
    } else if (k === $capsPage[0] || k === $capsPage[1]) {
      throw new $TypeErrorCtor(`caps: \`${k}\` is a page's, and no library export takes it`);
    } else if ($capsIsLater(k)) {
      throw new $TypeErrorCtor(`caps: \`${k}\` cannot cross a library export yet`);
    } else {
      throw new $TypeErrorCtor(`caps: unknown capability \`${k}\``);
    }
  }
  if (g.log) {
    g["log.stdout"] = true;
    g["log.stderr"] = true;
  }
  return $handle($CapsStamp, $ObjectFreeze(g));
}

// An export's capability object `c`: one `caps` of this copy of the
// library made, which grants each of `names`, the capabilities the export
// lists. A plain export throws the `TypeError`; a waiting export rejects
// with it.
function $capsIn(c, label, names) {
  const g = $capsGrantOf(c);
  if (g === undefined) {
    throw new $TypeErrorCtor(
      `${label}: expected a capability object from this library's \`caps\`; one works only in the copy of the library that made it${$otherBuild}`
    );
  }
  for (let i = 0; i < names.length; i++) {
    if (g[names[i]] !== true) throw new $TypeErrorCtor(`${label}: the capability object does not grant \`${names[i]}\``);
  }
}

// The hooks of jsgen-runtime-timers.js for a library: the export's entry
// checked the grant.
function $clockHeld() {}

function $randomHeld() {}

// Random bytes from the captured `crypto.getRandomValues`
// (jsgen-runtime-values.js), at most 65,536 a call, on a `Uint8Array`. It
// is the CSPRNG of a browser and of node alike. If it throws (node's
// fails under a host that patched `Array.prototype[Symbol.iterator]`), the
// error fails only the call whose task drew the bytes (`$jsFault`), as a JS
// method's throw does; a plain export throws it.
function $randomSource(buffer, n) {
  try {
    for (let at = 0; at < n; at += 65536) {
      const k = n - at < 65536 ? n - at : 65536;
      $apply($getRandomValuesFn, $cryptoObject, [new $Uint8ArrayCtor(buffer, at, k)]);
    }
  } catch (e) {
    throw $jsFault($current, new $ErrorCtor("random: the host's crypto.getRandomValues failed: " + $errorText(e)));
  }
}

// L3.2 types a draw `T | IoError`, but a library's draw still fails its
// call as above: this build has no `IoError` of its own yet
// (docs/j1-js-backend.md, decision 2).
function $randomFailed(e) {
  throw e;
}

// `clock.monoNs()` and `clock.monoMs()`: the scheduler's own clock, the
// captured `performance.now` (`$now`), which is monotonic in node and in a
// browser, in milliseconds with a fraction, from the host's start (node) or
// the page's (a browser). A browser coarsens it (High Resolution Time
// allows 100 µs or coarser without cross-origin isolation, 5 µs or coarser
// with it), so `monoNs` moves in such steps there. A program reads node's
// `process.hrtime.bigint()` instead.
function $clockMonoNs(safe) {
  const ms = $now();
  const whole = $MathTrunc(ms);
  const ns = $BigInt(whole) * 1000000n + $BigInt($MathTrunc((ms - whole) * 1000000));
  return safe ? $Number(ns) : ns;
}

function $clockMonoMs(safe) {
  const ms = $MathTrunc($now());
  return safe ? ms : $BigInt(ms);
}

// The library's timeout: one captured `setTimeout`, armed for the head of
// the timer list whenever the head may have changed, since a library
// returns to its host after every slice. A timer that leaves the list takes
// a timeout armed for it along (`$timerCancel`), so no timeout outlives the
// waits: a node host exits once its own work is done.
function $timersArm() {
  if ($timerHead === null) return;
  const deadline = $timerHead.deadline;
  if (deadline >= $timerArmedAt) return;
  $timerDisarm();
  $timerArmedAt = deadline;
  let wait = deadline - $now();
  wait = wait < 1 ? 1 : wait > 2147483647 ? 2147483647 : wait;
  $timerArmed = $setTimeout($timerCallback, wait);
}

// The runtime stopped (`$unusable`, `$flush`): no task runs again, so the
// list's timeout and every timed receive's go, and none keeps a node host
// alive for a call that already rejected.
function $timersStop() {
  $timerHead = null;
  $timerDisarm();
  while ($recvTimers !== null) $timeoutStop($recvTimers);
}

// The timeout ran: wake the tasks whose time has come, arm the next
// timeout, and run a slice from this callback's shallow stack, as a host
// operation's callback does (`$hostWake`). Nothing throws out of it.
function $timerCallback() {
  $timerArmed = null;
  $timerArmedAt = Infinity;
  if ($unusable !== null) return;
  try {
    if ($inSlice) {
      $timersArm();
      return;
    }
    $inSlice = true;
    try {
      $fireTimers();
    } finally {
      $inSlice = false;
    }
    $timersArm();
    if ($qHead !== null) $slice();
  } catch (e) {
    $stop(e, null, "lsc");
  }
  $flush();
  $sliceIdle();
}

// `log.out(x)`, `log.err(x)` and `log.debug(x)`, and their bytes, go to the
// host's console, captured here: one `console.log` or `console.error` call
// per line, without the `\n`, through `%s`, so a `%` in the text is never a
// format directive. Node's console absorbs each write's error, a later
// `EPIPE` from a closed pipe included, so a write never ends the host; a
// library's `print` writes `process.stdout` itself, but only a dev build
// has `print`. A console has no bytes, so the bytes go as a `Uint8Array`
// copy, never decoded: a byte that is not UTF-8 is never replaced.
const $logConsole = globalThis.console;
const $consoleErrorFn =
  $logConsole !== null && typeof $logConsole === "object" && typeof $logConsole.error === "function"
    ? $logConsole.error
    : null;
const $consoleOutFn =
  $logConsole !== null && typeof $logConsole === "object" && typeof $logConsole.log === "function"
    ? $logConsole.log
    : null;

// A console that throws (node's does under a host that patched
// `Function.prototype.call`, as the poisoned prelude does) fails only the
// call whose task wrote, as a JS method's throw does; a plain export
// throws it.
function $logWrite(f, name, v) {
  if (f === null) return null;
  try {
    $apply(f, $logConsole, typeof v === "string" ? ["%s", v] : [v]);
  } catch (e) {
    throw $jsFault($current, new $ErrorCtor(`log: the host's console.${name} failed: ${$errorText(e)}`));
  }
  return null;
}

function $logOut(text) {
  return $logWrite($consoleOutFn, "log", text);
}

function $logErr(text) {
  return $logWrite($consoleErrorFn, "error", $scrubLibraryText(text));
}

// Scrub-on-write in a library: each call is one line of the host's
// console, so its text is scanned whole and each match written as its
// mark (jsgen-runtime-bytes.js, `$scrubWhole`). A library registers
// nothing (only a program's `stdio.readSecret` does), and standard output
// runs no patterns, so `log.out` and `print` are unchanged. While the
// switch is off the text is unchanged too.
function $scrubLibraryText(text) {
  if (!$scrubOn()) return text;
  const u8 = $apply($teEncodeFn, $enc, [text]);
  const n = $byteLength(u8);
  // No match: the text as it was, not as a round trip through UTF-8.
  if ($scrubPatterns(u8, n).length === 0) return text;
  const out = $scrubWhole(u8, n);
  return $utf8Lossy(out, $scrubOutLength);
}

function $scrubLibraryBytes(u8) {
  if (!$scrubOn()) return u8;
  const out = $scrubWhole(u8, $byteLength(u8));
  const n = $scrubOutLength;
  const copy = new $Uint8ArrayCtor(n);
  for (let i = 0; i < n; i++) copy[i] = out[i];
  return copy;
}

// A copy of the bytes of `rec`, a `Bytes` record: the host may keep what it
// gets.
function $logBytes(rec) {
  const n = rec.len;
  const u8 = new $Uint8ArrayCtor(n);
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  return u8;
}

function $logOutBytes(w) {
  const rec = $bytesRecord(w);
  if (rec.len === 0) return null;
  return $logWrite($consoleOutFn, "log", $logBytes(rec));
}

// `log.outSecret(s)` and `stdio.output.writeSecret(s)`: a library's standard output runs no scan,
// so its permit writes as `log.out` and `log.outBytes` do.
function $logOutSecret(text) {
  return $logOut(text);
}

function $logOutBytesSecret(w) {
  return $logOutBytes(w);
}

function $logErrBytes(w) {
  const rec = $bytesRecord(w);
  if (rec.len === 0) return null;
  return $logWrite($consoleErrorFn, "error", $scrubLibraryBytes($logBytes(rec)));
}

// ---------------------------------------------------------------------
// Awaiting a host's promise (docs/j1-js-backend.md, "A JS method that
// returns a promise"). The JS
// entry of a requirement that lists `task` (jsgen/objects.rs) calls the
// host's method through `$hostCall`, a frame of the calling task. A result
// that is a real promise of this realm (`$hostPromise`) parks the task
// until it settles; the wait counts as a host operation, so no deadlock
// check takes the call as stuck, a stop ends the wait at once, and a
// failed call drops it (`$hostWaitsDrop`). The settlement wakes the task
// through the scheduler's next slice (`$enqueue` outside a slice calls
// `$scheduleSlice`), never from the settlement's own microtask, so a loop
// over promises that are already fulfilled still yields to the host.
// ---------------------------------------------------------------------

const $PromiseProto = $Promise.prototype;

// The outcome of a call of a host's method: `ok` with the method's plain
// result or the promise's value, or not `ok` with an `IoError` (`io`) or
// the thrown or rejected value. A wait on the host's promise is one too,
// on the `$hostWaits` list while its task waits: `task` is the waiting
// task, and `null` once the wait is over (settled, stopped, or dropped
// with its call).
function $HostWait(task, io) {
  this.task = task;
  this.io = io;
  this.ok = true;
  this.value = undefined;
  this.prev = null;
  this.next = null;
}
$HostWait.prototype = $NoProto;

let $hostWaits = null;

// Whether the host's result `r` is a promise to wait for. An
// object whose prototype is the captured `Promise.prototype`, with no own
// `constructor` or `then`, while `Promise.prototype.constructor` is a data
// property that holds the captured `Promise`: then `await r` attaches its
// reactions inside the engine and reads no `then` and no species. Any other
// value is no promise, and the entry checks it as a plain result; a promise
// of a subclass or of another realm (the captured `then`'s brand check,
// `$isPromise`) is refused, as is one that fails a check. A `Proxy`'s traps
// run here, host code, with no task current.
function $hostPromise(r, label) {
  if (r === null || typeof r !== "object") return false;
  if ($ObjectGetPrototypeOf(r) !== $PromiseProto) {
    if ($isPromise(r)) {
      throw new $TypeErrorCtor(
        `${label}: expected a promise of this realm's \`Promise\`; return \`Promise.resolve(p)\``
      );
    }
    return false;
  }
  if ($hasOwn(r, "constructor")) throw new $TypeErrorCtor(`${label}: the promise has its own \`constructor\``);
  const d = $getOwnPropertyDescriptor($PromiseProto, "constructor");
  if (d === undefined || !$hasOwn(d, "value") || d.value !== $Promise) {
    throw new $TypeErrorCtor(`${label}: \`Promise.prototype.constructor\` is not \`Promise\``);
  }
  if ($hasOwn(r, "then")) throw new $TypeErrorCtor(`${label}: the promise has its own \`then\``);
  return true;
}

// Calls the host's method `f` with `o` as `this` and no lsc task current,
// as every JS entry does, and gives the entry a `$HostWait` with the
// outcome. `io`: the requirement's result has an `IoError` member, so the
// method's throw, and its promise's rejection, become one; otherwise
// either fails the call (`$jsFault`). A promise the checks refuse fails
// the call too: that is a host bug, not IO.
function* $hostCall(f, o, args, label, io) {
  const c = $current;
  $current = null;
  let r;
  try {
    r = $apply(f, o, args);
  } catch (e) {
    // The reason's `message` is read, with no task current, before the
    // task is current again.
    const why = io ? $hostReason(e, "the host's method threw") : null;
    $current = c;
    if (!io) throw $jsFault(c, e);
    const w = new $HostWait(null, io);
    w.ok = false;
    w.value = $ioErrorMake(why);
    return w;
  }
  let waits;
  try {
    waits = $hostPromise(r, label);
  } catch (e) {
    $dropRefused(r);
    throw $jsFault(c, e);
  } finally {
    $current = c;
  }
  if (!waits) {
    const w = new $HostWait(null, io);
    w.value = r;
    return w;
  }
  const w = yield $hostWait(c, r, io);
  if (!w.ok && !io) throw $jsFault(c, w.value);
  return w;
}

// The task `t` waits for the host's promise `r`: the wait counts in
// `$hostPending` and its root's `pending`, a stop ends it
// (`$hostWaitCancel`), and `$hostAwait` watches the promise. The task
// resumes with the `$HostWait` (`$hostSettled`).
function $hostWait(t, r, io) {
  const w = new $HostWait(t, io);
  w.next = $hostWaits;
  if ($hostWaits !== null) $hostWaits.prev = w;
  $hostWaits = w;
  $hostStart(t, false);
  t.input = null;
  t.onCancel = $hostWaitCancel;
  t.cancelOn = w;
  // `await r` runs host code for an object that passed `$hostPromise`'s
  // checks but is no promise (a `Proxy`): no task is current then.
  $current = null;
  try {
    $hostAwait(w, r);
  } finally {
    $current = t;
  }
  return $PARK;
}

// `await r` on a promise `$hostPromise` checked. The
// function returns `undefined`, never the host's value, and catches
// everything, so its own promise never rejects.
async function $hostAwait(w, r) {
  let ok = true;
  let v;
  try {
    v = await r;
  } catch (e) {
    ok = false;
    v = e;
  }
  try {
    $hostSettled(w, ok, v);
  } catch (e) {
    // Too little stack, or the call that schedules the slice threw (a host
    // broke the `postMessage` taken at load): the runtime stops, as
    // `$runSlice` stops it. Every pending call rejects now, and a channel
    // opened for that slice closes, so the host can end.
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}

// The promise settled, in its own microtask, outside any slice. A wait
// that is over already (stopped, or dropped with its call) ignores it. A
// rejection becomes the `IoError` here, where the reason's `message` is
// read (`$hostReason`). The task joins the run queue, and `$enqueue`
// schedules the slice that runs it.
function $hostSettled(w, ok, v) {
  const t = w.task;
  if (t === null) return;
  $hostUnlink(w);
  $hostEnd(t, false);
  w.ok = ok;
  w.value = ok || !w.io ? v : $ioErrorMake($hostReason(v, "the host's promise rejected"));
  if ($unusable !== null || t.root.live === 0) return;
  t.input = w;
  $enqueue(t);
}

// A wait leaves `$hostWaits` once.
function $hostUnlink(w) {
  w.task = null;
  if (w.prev !== null) w.prev.next = w.next;
  else $hostWaits = w.next;
  if (w.next !== null) w.next.prev = w.prev;
  w.prev = null;
  w.next = null;
}

// S1-13: a task stopped while it waits for a host's promise wakes now; the
// host's work goes on, and its settlement is ignored. The reactions were
// attached when the wait began, so a later rejection is handled.
function $hostWaitCancel(t, w) {
  $hostUnlink(w);
  $hostEnd(t, false);
  t.input = null;
  $enqueue(t);
}

// A failed call (`$rootFault`) drops its tasks; their waits on host
// promises are uncounted with them, and their settlements ignored.
function $hostWaitsDrop(root) {
  let w = $hostWaits;
  while (w !== null) {
    const after = w.next;
    const t = w.task;
    if (t.root === root) {
      $hostUnlink(w);
      $hostEnd(t, false);
    }
    w = after;
  }
}

// The `IoError` message of a host's failure `e`: `e`
// itself when it is a well-formed string, else its own data `message`
// when that is one, read by descriptor so no getter runs, else `fixed`. A
// `Proxy`'s trap that throws gives `fixed`.
function $hostReason(e, fixed) {
  try {
    if (typeof e === "string") return $isWellFormed(e) ? e : fixed;
    if (e !== null && typeof e === "object") {
      const d = $getOwnPropertyDescriptor(e, "message");
      if (d !== undefined && $hasOwn(d, "value") && typeof d.value === "string" && $isWellFormed(d.value)) {
        return d.value;
      }
    }
  } catch (x) {
    // A trap threw.
  }
  return fixed;
}

// A waiting requirement's fulfilled value where lsc expects a primitive:
// an object here is no promise this runtime waits for (`$hostPromise`).
function $hostPlainResult(r, label, what) {
  if (r !== null && (typeof r === "object" || typeof r === "function")) {
    throw new $TypeErrorCtor(`${label}: expected ${what} or a promise of one, not an object`);
  }
}

// A waiting requirement with no value (`-> null | IoError`): the host gives
// `undefined` (an `async` method's own) or `null`, or a promise of one.
function $hostNullResult(r, label) {
  if (r !== undefined && r !== null) {
    throw new $TypeErrorCtor(`${label}: expected undefined or null, or a promise of one`);
  }
}

// ---------------------------------------------------------------------
// Any other capability crosses no library export yet: only a program's
// `main` is granted its root, and a library never runs its `main`. Code
// that only `main` reaches can still name such an operation, so each one is
// defined here and only throws. A later change that reaches one fails as a
// runtime error, never a ReferenceError.
// ---------------------------------------------------------------------

function $noCapability() {
  throw new $ErrorCtor("internal error: a library holds no capability");
}
const $memBudget = $noCapability;
const $memUsed = $noCapability;
const $memStackBudget = $noCapability;
const $memRequest = $noCapability;
const $memResident = $noCapability;
const $memSplit = $noCapability;
// An absent `mem?`'s value (jsgen-runtime-caps.js, `$memDeny`), which a
// call passes without running a `mem` operation, so it must not throw:
// here every operation on it does.
const $memDenied = $ObjectFreeze({ __proto__: null });
function $memDeny() {
  return $memDenied;
}
const $envGet = $noCapability;
const $envGetRaw = $noCapability;
const $envList = $noCapability;
const $envFact = $noCapability;
const $argsList = $noCapability;
const $argsExecutable = $noCapability;
const $argsExecutableIdentity = $noCapability;
const $argsScript = $noCapability;
const $signalsNext = $noCapability;
const $signalsStop = $noCapability;
const $signalsCaptureQuit = $noCapability;
const $stdioStream = $noCapability;
const $streamRead = $noCapability;
const $streamReadTask = $noCapability;
const $streamWrite = $noCapability;
const $streamWriteTask = $noCapability;
const $streamWriteSome = $noCapability;
const $streamClose = $noCapability;
const $streamCloseWrite = $noCapability;
const $streamIsTerminal = $noCapability;
const $readSecret = $noCapability;
const $readSecretTask = $noCapability;
// J2 slice C2: `fs` and its narrowing.
const $fsOpReadText = $noCapability;
const $fsOpReadTextLossy = $noCapability;
const $fsOpWriteText = $noCapability;
const $fsOpMakeDir = $noCapability;
const $fsOpInfo = $noCapability;
const $fsOpRemove = $noCapability;
const $fsOpRemoveDir = $noCapability;
const $fsOpList = $noCapability;
const $fsOpListRaw = $noCapability;
const $fsOpWriteBytes = $noCapability;
const $fsOpWriteFile = $noCapability;
const $fsOpAppend = $noCapability;
const $fsOpRename = $noCapability;
const $fsOpSwap = $noCapability;
const $fsOpChmod = $noCapability;
const $fsOpMakeTempDir = $noCapability;
const $fsOpMakeTempFile = $noCapability;
const $fsOpCopyFile = $noCapability;
const $fsOpClone = $noCapability;
const $fsOpLink = $noCapability;
// The file handle (docs/file-handle.md): no export can hold one.
const $fsOpOpen = $noCapability;
const $fsOpSyncDir = $noCapability;
const $fileReadAt = $noCapability;
const $fileWriteAt = $noCapability;
const $fileSync = $noCapability;
const $fileTruncate = $noCapability;
const $fileSize = $noCapability;
const $fileLinked = $noCapability;
const $fileHeldInfo = $noCapability;
const $fileClose = $noCapability;
const $fileCloseWait = $noCapability;
const $fsTask = $noCapability;
const $fsUnder = $noCapability;
const $fsRoot = $noCapability;
// J2 slice C3: `net`, `listen`, their narrowings and `Listener`.
const $netRoot = $noCapability;
const $listenRoot = $noCapability;
const $netOnly = $noCapability;
const $netOnlyPath = $noCapability;
const $listenOnlyPath = $noCapability;
const $netOpConnect = $noCapability;
const $netOpUnix = $noCapability;
const $listenOpTcp = $noCapability;
const $listenOpUnix = $noCapability;
const $listenerAccept = $noCapability;
const $listenerAcceptTask = $noCapability;
const $listenerClose = $noCapability;
const $listenerPort = $noCapability;
const $streamPeerAddress = $noCapability;
// J2 slice C4: `proc`, its narrowing and `Process`.
const $procRoot = $noCapability;
const $procOnly = $noCapability;
const $procOpStart = $noCapability;
const $procStartTask = $noCapability;
const $procStream = $noCapability;
const $procWait = $noCapability;
const $procWaitTask = $noCapability;
// S1-12: `p.tryWait()`, `l.accept(timeout_ms:)` and `net.connect(...,
// timeout_ms:)`, and `net.unix(path, timeout_ms:)`.
const $procTryWait = $noCapability;
const $procTryWaitTask = $noCapability;
const $listenerAcceptTimeout = $noCapability;
const $listenerAcceptTimeoutTask = $noCapability;
const $netOpConnectTimeout = $noCapability;
const $netOpUnixTimeout = $noCapability;
const $processOutputMake = $noCapability;
const $procKill = $noCapability;
const $procClose = $noCapability;
// Task 1973 part C: `proc.pid()` and `proc.umask(mask)`.
const $procOpPid = $noCapability;
const $procOpParentPid = $noCapability;
const $procSandboxSupport = $noCapability;
const $procOpUmask = $noCapability;
// L3.5: `fs.removeOnExit`, `p.stopOnExit()` and `now c.cancel()`; no
// export can hold a `Cleanup`.
const $cleanupRemove = $noCapability;
const $cleanupStop = $noCapability;
const $cleanupCancel = $noCapability;
function $isCleanup() {
  return false;
}
function $isStream() {
  return false;
}
function $isListener() {
  return false;
}
// S2-02: a library holds no `fs`, so it never has a watch.
function $isWatch() {
  return false;
}
const $fsOpWatch = $noCapability;
const $watchNext = $noCapability;
const $watchNextTask = $noCapability;
const $watchNextTimeout = $noCapability;
const $watchNextTimeoutTask = $noCapability;
const $watchClose = $noCapability;
function $isFileHandle() {
  return false;
}
function $isProcess() {
  return false;
}
// A library's slice never waits for a timer itself (`$runSlice` returns to
// the host first): its timeout runs `$timerCallback`.
function $hostIdle() {
  return false;
}
