
// ---------------------------------------------------------------------
// The program host (`lsc build --target node --main`, and `lsc run`):
// section 3.14.6 items 4.1 and 5. Only a program build contains this
// file; a library build never has it (`src/jsgen/entry.rs`). A deadlock or
// JS exception inside a step drains standard output, attempts the
// diagnostic through $scrubFatal, runs registered cleanups, and ends the
// process with SIGKILL.
//
// The kill paths and the process listeners arm only when this module is
// the process entry on the main thread (`$armed`):
// 1. `import.meta.main === true`: node's ESM loader sets it for the module
//    node was started with, and to `false` for an imported one. No other
//    module can reach it, and no `process.argv` or URL is compared. Before
//    node 24.2 and 22.18 it is `undefined`, and `lsc run` refuses such a
//    node first.
// 2. `isMainThread` from `node:worker_threads`: a worker's entry module
//    also sees `import.meta.main === true`, and a worker must never kill
//    the process that started it.
// Otherwise `main` does not run: one line goes to standard error, and the
// exit code is set through the captured `process.exitCode` setter, with
// no kill and no listener.
// ---------------------------------------------------------------------

import { writeSync as $fsWriteSyncImport } from "node:fs";
import { isMainThread as $isMainThreadImport } from "node:worker_threads";

const $fsWriteSync = $fsWriteSyncImport;
const $process = process;
const $pid = process.pid;
const $processOnFn = process.on;
// `process.kill` looks up `process._kill` when it runs, so the raw
// binding is captured here; the public function is the fallback on a
// host without it.
const $processRawKill = process._kill;
const $processKillFn = process.kill;
const $exitCodeSetter = $findSetter($process, "exitCode");
const $armed = import.meta.main === true && $isMainThreadImport === true;

function $killSelf() {
  if (typeof $processRawKill === "function") {
    try {
      $apply($processRawKill, $process, [$pid, 9]);
      return;
    } catch (e) {
      // The public function below is the fallback.
    }
  }
  $apply($processKillFn, $process, [$pid, "SIGKILL"]);
}

// The line is best effort, and the kill is not: if standard error is a
// closed pipe, `fs.writeSync` throws `EPIPE`, and the `finally` still
// kills. If the drain itself throws (standard output is closed too), the
// line and the kill run at once. `once` stops a second run from the write
// callback after that. Never before `$armed`.
function $dieWith(line) {
  if (!$armed || $dead) return;
  // A secret read's raw mode goes off first: SIGKILL runs no reset.
  if ($secretActive !== null) $secretRestore($secretActive);
  $dead = true;
  $failed = true;
  $qHead = null;
  $qTail = null;
  let once = false;
  // L3.5: the registered cleanups, after the line and before the kill
  // (jsgen-runtime-proc.js, `$cleanupsRun`), once.
  let finished = false;
  const finish = () => {
    if (finished) return;
    finished = true;
    try {
      $cleanupsRun();
    } finally {
      $killSelf();
    }
  };
  const die = () => {
    if (once) return;
    once = true;
    let later = false;
    try {
      // Standard error that the program closed (S2-06) gets nothing.
      // Scrub-on-write's fatal path: the line scanned whole, the held
      // lines dropped (jsgen-runtime-caps.js, `$scrubFatal`); where the
      // line went to node's `fs.write`, `$scrubFatal` runs `finish`
      // itself, by 100 ms.
      later = $scrubFatal(line, finish) === $scrubFatalLater;
    } finally {
      if (!later) finish();
    }
  };
  try {
    $afterStdout(die);
  } catch (e) {
    die();
  }
}

// An unproven `+`, `-` or `*` in a test
// program's file, `v` its exact `bigint` result. Past its type's ends,
// the line and the runtime's stop (`$dieWith`: drain, line, cleanups,
// SIGKILL), as native's `stopWithLine`; the throw ends the running code at
// once, since `$dieWith` finishes after standard output drains, and the
// dying runtime's `$abort` does nothing more.
function $overflowChecked(v, lo, hi, line) {
  if (v < lo || v > hi) {
    $dieWith("lsc: " + line + "\n");
    throw new Error("lsc: overflow stop");
  }
  return v;
}

function $deadlock() {
  $dieWith("deadlock: every task is waiting\n");
}

function $abort(e) {
  $dieWith("lsc: runtime error on the node target: " + $errorText(e) + "\n");
}

// A program has one root call, `main`: the deadlock path above runs once the
// run queue is empty (`$slice`), and nothing settles when `main` ends. Its
// open sockets and servers (J2 slice C3, jsgen-runtime-net.js), its
// running children and their pipes (J2 slice C4, jsgen-runtime-proc.js),
// and the timeout armed for the scheduler's next deadline
// (jsgen-runtime-caps.js, `$timerDisarm`) stop holding node's event loop
// then, as native's process exits when `main` returns.
function $rootStuck(root) {}

// A program has no export, so it adopts no JS object, and no JS method's
// `$Fault` reaches its scheduler. One that did would take the abort path,
// as any other exception in a step does.
function $rootFault(root, value) {
  throw value;
}

function $rootDone(root, value) {
  $procRelease();
  $netRelease();
  $timerDisarm();
  $stdioStatus();
}

// S1-13: `main` stopped at a wait (it waited for a task that stopped):
// `CancelledError: cancelled` and status 1, as native's entry.
function $rootCancelled(root) {
  $mainError("CancelledError", "cancelled");
  $rootDone(root, undefined);
}

// A program has no export promise to settle late.
function $flush() {}

function $onUncaught(e) {
  $abort(e);
}

// A second check: node empties its event loop while a task still waits.
function $onBeforeExit() {
  if (!$dead && $liveTasks > 0 && $qHead === null && $hostPending === 0) $deadlock();
}

function $installHost() {
  if (!$armed) return;
  $apply($processOnFn, $process, ["uncaughtException", $onUncaught]);
  $apply($processOnFn, $process, ["beforeExit", $onBeforeExit]);
}

// Not the process entry on the main thread: `main` does not run. One line,
// then exit code 1 through the captured setter, and no kill.
function $refuseEntry() {
  try {
    $fsWriteSync(2, "lsc: this program must be the process entry on the main thread\n");
  } catch (e) {
    // Standard error is gone; the exit code still says it.
  }
  if (typeof $exitCodeSetter === "function") $apply($exitCodeSetter, $process, [1]);
}

// The entry of a program whose `main` waits: `main` is the root task.
function $runMain(gen) {
  if (!$armed) {
    $refuseEntry();
    return;
  }
  $runHost = true;
  $installHost();
  const root = new $Root("main", null, null, null);
  const t = $newTask(gen, root);
  root.task = t;
  t.qnext = null;
  $qHead = t;
  $qTail = t;
  root.queued = 1;
  $slice();
}

// The entry of a program whose `main` does not wait.
function $runMainPlain(f) {
  if (!$armed) {
    $refuseEntry();
    return;
  }
  $installHost();
  try {
    f();
  } catch (e) {
    $abort(e);
    return;
  }
  $stdioStatus();
}

// `main`'s result as the exit status (docs/j1-js-backend.md, "Slice 5";
// docs/m12-exit-status.md). Only a program build has these, and each acts
// only when `$armed`: a library build never sets `process.exitCode` and
// never writes to standard error. The status goes through the captured
// `exitCode` setter above, never `process.exit`, so standard output still
// drains, as native flushes it first.
function $mainStatus(code) {
  // Defense in depth: `$runMain` and `$runMainPlain` already refuse unless
  // `$armed`, so this guard only matters if a later caller skips them.
  if (!$armed) return;
  $mainCode = code;
  if (typeof $exitCodeSetter === "function") $apply($exitCodeSetter, $process, [code]);
}

// The status `$mainStatus` set last: 0 until `main`'s result sets another.
let $mainCode = 0;

// S2-06: the status of the root's exit flush of the Writers
// (compiler/lsc2/carried/stream_writer.lsc, `flushAtExit`), which counts
// only when `main`'s is 0, as on native (src/codegen/entry.rs).
function $writersStatus(w) {
  const code = $Number(w);
  if (code !== 0 && $mainCode === 0) $mainStatus(code);
}

// The exit status the writes give, as native's root calls
// runtime/stdio-status.lsc's `lsc.stdio_exit_status`
// (src/codegen/entry.rs): once `main`, its error and the Writers' writes at
// exit are done, an incoming nonzero status is preserved. Otherwise, an
// exit-release refusal or an earlier recorded refusal gives 1. Without a
// refusal, a recorded broken pipe of standard
// output or error (`$stdioFailed`, jsgen-runtime-caps.js) gives 141, with
// nothing written; another recorded write failure gives 1. Each 1 comes
// after its notes on standard error (a refusal's, naming the stream and
// its cause, and a recorded failure's unless it is a broken pipe), unless
// standard error failed too or the program closed it. The notes go out
// through
// `$stdioNote`, which records nothing, after standard output drains, as
// `$mainError`'s line.
let $stdioStatusDone = false;
function $stdioStatus() {
  if (!$armed || $dead || $stdioStatusDone) return;
  $stdioStatusDone = true;
  // Scrub-on-write's held lines go out at `main`'s end; a refused one, at
  // exit or during the run, with no call left to give it to, makes the
  // status 1 with its note, as native's `lsc.stdio_exit_status`.
  const refused = $scrubAtExit();
  // The status waits for every write the descriptors accepted, the
  // releases just made included, so a queued write that fails after
  // `main` returns still counts.
  if ($scrubOn() && $scrubPending()) {
    $scrubAfterQueues(() => $stdioStatusOf(refused));
    return;
  }
  $stdioStatusOf(refused);
}

// The rest of `$stdioStatus`, once nothing is queued: `refused`, the
// descriptor whose held line was refused, or 0.
function $stdioStatusOf(refused) {
  if ($dead) return;
  // The note below may block on a full standard error: the scrub's signal
  // listeners go first, so a signal ends the program at once. Nothing is
  // held or queued now; the program ends.
  if ($scrubOn()) $scrubSignalsPause();
  if ($mainCode !== 0) return;
  if (refused !== 0) {
    $mainStatus(1);
    if ($stdioErrorFailed || $stderrClosed) return;
    let notes =
      "a write to standard " +
      (refused === 1 || refused === 5 ? "output" : "error") +
      (refused >= 5
        ? " failed: the line could not be scanned\n"
        : " failed: SecretInOutputError: the line held a registered secret\n");
    // A recorded failure gets its note too, but for a broken pipe, which
    // writes nothing, as native's `lsc.stdio_exit_status`.
    if ($stdioFirstFd !== 0 && !$stdioFirstPipe) {
      notes +=
        "a write to standard " + ($stdioFirstFd === 1 ? "output" : "error") + " failed: IoError: " + $stdioFirstText + "\n";
    }
    $stdioNote(notes);
    return;
  }
  if ($stdioFirstFd === 0) {
    // Lines `log.into` could not send for a plain log call make an
    // otherwise-zero status 1, with a note (`$logIntoLost`).
    const full = $logIntoLost[0];
    const closed = $logIntoLost[1];
    if (full + closed === 0) return;
    $mainStatus(1);
    if ($stdioErrorFailed || $stderrClosed) return;
    const part = (n, why) => n + " log line" + (n === 1 ? "" : "s") + " lost: " + why;
    const parts = [];
    if (full !== 0) parts.push(part(full, "channel full"));
    if (closed !== 0) parts.push(part(closed, "channel closed"));
    $stdioNote("log.into: " + parts.join("; ") + "\n");
    return;
  }
  if ($stdioFirstPipe) {
    $mainStatus(141);
    return;
  }
  $mainStatus(1);
  // Native's closed standard error is /dev/null, which the note reaches.
  if ($stdioErrorFailed || $stderrClosed) return;
  const line =
    "a write to standard " + ($stdioFirstFd === 1 ? "output" : "error") + " failed: IoError: " + $stdioFirstText + "\n";
  $stdioNote(line);
}

// The exit note, after standard output drains, through scrub-on-write's
// choke point, not recorded (jsgen-runtime-caps.js, `$scrubNote`); while
// the switch is off, the raw write it always was.
function $stdioNote(line) {
  let once = false;
  const write = () => {
    if (once) return;
    once = true;
    if ($scrubOn()) {
      $scrubNote(line, $scrubQuiet);
      return;
    }
    try {
      $fsWriteSync(2, line);
    } catch (e) {
      // Standard error is gone: the status still says it.
    }
  };
  try {
    $afterStdout(write);
  } catch (e) {
    write();
  }
}

// `text` with each control byte (below 32, or 127) written `\n`, `\t` or
// `\xHH` in lowercase hex, as native's `io_main_error` writes it; every
// other byte, UTF-8 continuation bytes included, is written unchanged.
function $mainErrorText(text) {
  let out = "";
  const n = text.length;
  let start = 0;
  for (let i = 0; i < n; i++) {
    const c = $codePointAt(text, i);
    if (c >= 32 && c !== 127) continue;
    out += $cut(text, start, i);
    if (c === 10) out += "\\n";
    else if (c === 9) out += "\\t";
    else out += "\\x" + $hexDigits[c >> 4] + $hexDigits[c & 15];
    start = i + 1;
  }
  return out + $cut(text, start, n);
}

// L3.3: the lines of `trace` (a `$Trace`, jsgen-runtime-values.js) under
// the error's, as native's `lsc.main_trace` (runtime/print.lsc) writes
// them: `  at <location>` for each location kept, escaped as the message
// is, with `  ... <n> more` after the first 16 when the trace dropped some.
function $traceLines(trace) {
  let out = "";
  const ids = trace.ids;
  for (let i = 0; i < ids.length; i++) {
    if (i === 16 && trace.dropped > 0) out += "\n  ... " + trace.dropped + " more";
    out += "\n  at " + $mainErrorText($locations[ids[i]]);
  }
  return out;
}

// Native's `io_main_error` (src/runtime-io.c): `Name: message` on one line
// of standard error, then each other field of the error, `  name: text`, a
// line each (S1-27), or `  name:` when the text is empty, then (L3.3) a
// line for each location of its trace, `trace` (`null` or left out for
// none), then status 1. `fields` holds each field's name and the text
// `log.debug` writes for it; the message and each text are escaped by
// `$mainErrorText`.
function $mainError(name, message, fields, trace) {
  // Defense in depth, as in `$mainStatus`.
  if (!$armed) return;
  let line = name;
  if (message !== null) line += ": " + $mainErrorText(message);
  if (fields !== undefined) {
    for (let i = 0; i < fields.length; i++) {
      // An empty text ends the line at the colon, as native's does.
      const text = fields[i][1];
      line += "\n  " + fields[i][0] + (text === "" ? ":" : ": " + $mainErrorText(text));
    }
  }
  if (trace !== undefined && trace !== null) line += $traceLines(trace);
  $mainStatus(1);
  // Native writes the line after every earlier line of standard output,
  // so the line waits until standard output has drained: a write to a
  // pipe can still be buffered here, and a synchronous write to standard
  // error would come first when both go to one pipe. `once` as in
  // `$dieWith`: if the drain throws, the line goes out at once.
  let once = false;
  const write = () => {
    if (once) return;
    once = true;
    // Standard error that is gone or closed: the exit status still says it.
    $stderrWriteSync(line + "\n");
  };
  try {
    $afterStdout(write);
  } catch (e) {
    write();
  }
}
