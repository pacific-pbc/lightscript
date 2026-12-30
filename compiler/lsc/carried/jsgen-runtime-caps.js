
// ---------------------------------------------------------------------
// Capabilities (J2 slice C1; docs/j1-js-backend.md, "J2 slice C1"):
// `clock`, `random`, `env`, `args` and `stdio`, plus `log.err`. Only a
// program build contains this file. `clock.nowMs`, `random`'s operations
// and the timers are in jsgen-runtime-timers.js, which a library carries
// too: a library export may take `clock`, `random` and `log`, from the
// capability object its caller passes (jsgen-runtime-library.js). Any other
// capability at an export is still a compile error, so no library code can
// reach one; a library build's stand-ins for those functions only throw.
//
// 0. Standard output. A program writes descriptor 1 itself, with the
//    captured `fs.writeSync` for `print` and `fs.write` for a `Stream`, as
//    native's `lsc.write_fd` does: every byte, retrying a full
//    non-blocking pipe. A failed `print` is dropped and a failed `Stream`
//    write is an `IoError`, never a process error from node's stream.
//
// 1. Authority. The program entry calls `$grantRoots` with the roots that
//    `main` lists, before `main` runs. Each root is a frozen object with a
//    `null` prototype and no own property, stamped with a private field
//    that holds its grant: a frozen record of the host functions captured
//    below. Each operation reads its root and takes the host function from
//    the grant (`$grant`). A root that `main` does not list stays `null`,
//    and an operation on it throws, which takes the abort path. No C1 root
//    has a value narrowing, so, as on native, no root is passed as a
//    hidden parameter.
// 2. Captured built-ins only. Every host function is captured here, at
//    load. `args`, the environment and the program's path are copied at
//    load too, so a later change to `process.argv` or `process.env` changes
//    nothing (native copies them at startup, docs/m9-runtime.md).
// 3. Waiting host operations use callback-style host APIs, never a host
//    promise: `fs.read` and `fs.write` with a callback for a `Stream`, and
//    the runtime's own timer list for `sleepMs`. A pending operation
//    counts in `$hostPending` (and in its root's `pending`), so the
//    scheduler never takes it for a deadlock; `$loopPending` counts those
//    that need node's event loop.
// 4. Timers. When no task can run, no event-loop operation is pending and
//    standard output has drained, nothing but a timer can wake a task, and
//    no other host code shares a program's thread: the scheduler blocks in
//    the captured `Atomics.wait` until the first deadline. Otherwise it
//    arms one captured `setTimeout` and returns to the event loop. Under
//    the poisoned prelude node runs no timer callback at all (its own
//    `pushAsyncContext` writes array indices through `Array.prototype`),
//    so the blocking wait is also what lets a sleep finish there.
// ---------------------------------------------------------------------

import {
  read as $fsReadImport,
  write as $fsWriteImport,
  realpathSync as $realpathSyncImport,
  closeSync as $fsCloseSyncImport,
  openSync as $cgOpenSyncImport,
  readSync as $cgReadSyncImport,
} from "node:fs";
import { randomFillSync as $randomFillSyncImport } from "node:crypto";
import { isatty as $ttyIsattyImport, ReadStream as $TtyReadStreamImport } from "node:tty";
import {
  hostname as $osHostnameImport,
  userInfo as $osUserInfoImport,
  availableParallelism as $osAvailableParallelismImport,
} from "node:os";
import { getHeapStatistics as $v8HeapStatisticsImport } from "node:v8";

const $fsRead = $fsReadImport;
const $fsWrite = $fsWriteImport;
const $fsCloseSync = $fsCloseSyncImport;
const $randomFillSync = $randomFillSyncImport;
const $ttyIsatty = $ttyIsattyImport;
const $osHostname = $osHostnameImport;
const $osUserInfo = $osUserInfoImport;
const $osAvailableParallelism = $osAvailableParallelismImport;
const $cgOpenSync = $cgOpenSyncImport;
const $cgReadSync = $cgReadSyncImport;
const $cgLinux = process.platform === "linux";
const $v8HeapStatistics = $v8HeapStatisticsImport;
// `env.cwd()`'s: uv_cwd(3), which node caches until a chdir, and chdir(2).
const $processCwd = $process.cwd;
const $processChdir = $process.chdir;
// `mem.resident()`'s: the resident set size, and the peak's KiB.
const $processMemoryUsage = $process.memoryUsage;
const $processResourceUsage = $process.resourceUsage;
const $TtyReadStream = $TtyReadStreamImport;
const $ttySetRawMode = $TtyReadStreamImport.prototype.setRawMode;
const $ttyDestroy = $TtyReadStreamImport.prototype.destroy;
const $hrtimeBigint = globalThis.process.hrtime.bigint;
const $Atomics = globalThis.Atomics;
const $atomicsWait = $Atomics.wait;
const $SharedArrayBufferCtor = globalThis.SharedArrayBuffer;
const $Int32ArrayCtor = globalThis.Int32Array;
const $ioDataView = globalThis.DataView;
const $ObjectKeys = Object.keys;
const $ObjectGetOwnPropertyNames = Object.getOwnPropertyNames;
const $sleepCell = new $Int32ArrayCtor(new $SharedArrayBufferCtor(4));

// Blocks the thread for `ms` milliseconds.
function $blockMs(ms) {
  $apply($atomicsWait, $Atomics, [$sleepCell, 0, 0, ms]);
}

// ---------------------------------------------------------------------
// Standard output (design item 0).
// ---------------------------------------------------------------------

// A reusable buffer for one line, grown as needed, and its bytes.
let $lineBuffer = new $ArrayBufferCtor(4096);
let $lineBytes = new $Uint8ArrayCtor($lineBuffer);
let $lineWriteView = null;
let $lineCap = 4096;

// As for every write in native's runtime/stdio-status.lsc: the first
// failed write of descriptor 1 or 2, by any route (`print`, `log.out`,
// `log.err`, a Stream's write, a Writer's call or its write at exit): its
// descriptor, whether it was a broken pipe (EPIPE), and its `IoError`'s
// message; and whether a write of standard error has failed at all. The
// program's root makes it the exit status (`$stdioStatus`,
// jsgen-runtime-host.js). Write errors are returned and recorded without
// stopping the program.
let $stdioFirstFd = 0;
let $stdioFirstPipe = false;
let $stdioFirstText = "";
let $stdioErrorFailed = false;
// Whether a write of standard output has failed, and the first such
// failure's host error (or null): with the switch on, standard output
// then fails closed (`$scrubAfterFailure`; native's `failedAt`). Only a write the host failed
// marks it (`$stdioOutFails`), as only native's `sent` marks `failedAt`: a refusal, which a Stream
// records as its failure, does not.
let $stdioOutFailed = false;
let $stdioOutError = null;

function $stdioFailed(fd, pipe, message) {
  if (fd !== 1 && fd !== 2) return;
  if (fd === 2) $stdioErrorFailed = true;
  if ($stdioFirstFd !== 0) return;
  $stdioFirstFd = fd;
  $stdioFirstPipe = pipe;
  $stdioFirstText = message;
}

// A write of standard output the host failed, with its error `e` (or
// none): standard output fails closed from here (`$stdioOutFailed`).
function $stdioOutFails(e) {
  if (!$stdioOutFailed) $stdioOutError = e === undefined ? null : e;
  $stdioOutFailed = true;
}

// A failed write of descriptor `fd` with the host error `e` (or none),
// recorded as native records its error number.
function $stdioFailedWith(fd, e) {
  if ($scrubLive && fd === 2) $scrubKeepErrError(e);
  if ($scrubLive && fd === 2) $scrubErrLost = true;
  if (fd === 1) $stdioOutFails(e);
  $stdioFailed(fd, $errorCode(e) === "EPIPE", $osErrorMessage(e));
}

// After a Stream's failed write: recorded when the Stream is standard
// output's or standard error's and still open, as native reads the
// descriptor at the write (a closed Stream's is -1 there).
function $stdioStreamFailed(s, pipe, message) {
  if (s.sSock !== null || s.sClosed || $stdioClosed(s.sFd)) return;
  $stdioFailed(s.sFd, pipe, message);
}

// Writes `length` bytes of `view` (a `Uint8Array`) from `offset` to
// descriptor `fd`, synchronously: native's `lsc.write_fd`. Descriptors 1
// and 2 go through scrub-on-write's choke point (`$scrubbedWrite`), which
// hands its bytes to `$writeAllRaw` and, while the switch is off, hands
// them on unchanged; with it on, bytes released behind a queued write
// join the descriptor's queue instead (`$scrubRecorded`).
// L3.2: the error, or `null` for a write of nothing that named none, is
// kept in `$writeError` for `log.out`'s `IoError` (`$logFailure`).
let $writeError = null;
function $writeAllSync(fd, view, offset, length) {
  if (fd === 1 || fd === 2) return $scrubbedWrite(fd, view, offset, length);
  return $writeAllRaw(fd, view, offset, length);
}

// What `fs.writeSync` takes: a `DataView` over `bytes` (a `Uint8Array`),
// at the same offsets. node's `fs.writeSync` reads a typed array's length
// through `%TypedArray%.prototype.byteLength`, which a host may have
// patched after this runtime loaded (tests/golden_node.rs's poisoned
// prelude does), and a `DataView`'s through its own getter, as the writes
// before scrub-on-write did. The typed array's buffer and offset come
// through getters captured at load.
const $u8BufferGetter = $getOwnPropertyDescriptor($ObjectGetPrototypeOf(Uint8Array.prototype), "buffer").get;
const $u8OffsetGetter = $getOwnPropertyDescriptor($ObjectGetPrototypeOf(Uint8Array.prototype), "byteOffset").get;
function $writeView(bytes) {
  // Only the private print buffer has a stable lifetime here. Other
  // writers' buffers may be detached or resized between writes.
  if (bytes === $lineBytes && $lineWriteView !== null) return $lineWriteView;
  const view = new $ioDataView($apply($u8BufferGetter, bytes, []), $apply($u8OffsetGetter, bytes, []));
  if (bytes === $lineBytes) $lineWriteView = view;
  return view;
}

// The raw write, the choke point's writer: a full non-blocking pipe
// (`EAGAIN`) waits 1 ms and retries. `false` on any other error, which is
// recorded for the exit status (`$stdioFailed`).
function $writeAllRaw(fd, bytes, offset, length) {
  const view = $writeView(bytes);
  let at = offset;
  const end = offset + length;
  while (at < end) {
    let n;
    try {
      n = $fsWriteSync(fd, view, at, end - at, null);
    } catch (e) {
      if ($errorCode(e) === "EAGAIN") {
        $blockMs(1);
        continue;
      }
      $stdioFailedWith(fd, e);
      $writeError = e;
      return false;
    }
    if (typeof n !== "number" || n <= 0) {
      $stdioFailedWith(fd, null);
      $writeError = null;
      return false;
    }
    at += n;
  }
  return true;
}

// Whether the program closed standard input, output or (S2-06) error
// (`$streamClose`). Once it did, nothing writes descriptor 1 or 2 or reads
// descriptor 0 again: an `fs` operation (J2 slice C2) can reopen that
// number for a file while it waits, and a later `print` or `log.err` would
// then land in the file. Native puts /dev/null over the number instead, so
// both lose what is written there.
let $stdinClosed = false;
let $stdoutClosed = false;
let $stderrClosed = false;

// S2-06: the program's registry of Writers
// (compiler/lsc/carried/stream_writer.lsc), made by
// the first call of the hidden `stream` module's `registry()`, and null
// until then; the root writes its Writers after `main` (src/jsgen/entry.rs).
let $streamWriters = null;
function $streamWritersKeep(made) {
  if ($streamWriters === null) $streamWriters = made;
  return $streamWriters;
}

// S2-06: whether a Stream is standard output's or standard error's, and
// still open, whose failed write at exit is recorded for the exit status,
// as any other (compiler/lsc/carried/stream_writer.lsc, `standardStream`;
// native reads the handle's descriptor, -1 once closed, as
// `$stdioStreamFailed` tests it).
// A socket's and a child's pipe's `sFd` is -1.
function $streamIsStandard(h) {
  const s = $streamOf(h);
  return s.sSock === null && !s.sClosed && !$stdioClosed(s.sFd) && (s.sFd === 1 || s.sFd === 2);
}

// A line or bytes on standard error, unless the program closed it: what
// `log.err`, `main`'s report and the runtime's own lines go through
// (`log.errBytes` takes `$writeAllSync`, and a Stream's write its own
// route). A failure (standard error
// gone) loses them, as on native, and is recorded for the exit status.
// L3.2: `false` after a failure, whose error `$writeError` keeps.
function $stderrWriteSync(data) {
  if ($stderrClosed) return true;
  if ($scrubOn()) {
    const u8 = $apply($teEncodeFn, $enc, [data]);
    return $scrubbedWrite(2, u8, 0, $byteLength(u8));
  }
  try {
    $fsWriteSync(2, data);
  } catch (e) {
    // Standard error is gone; native's write fails the same way.
    $stdioFailedWith(2, e);
    $writeError = e;
    return false;
  }
  return true;
}

// `print` in a program: the line's UTF-8 bytes to descriptor 1. A failure
// (`EPIPE`, `EBADF`) loses the line, as on native.
// After `stdio.output.close()` the line is lost, as native loses a line
// written to its closed descriptor 1 (native can instead write it into a
// file that reused the number; docs/j1-js-backend.md, "J2 slice C2").
function $printFd1(line) {
  if ($stdoutClosed) return true;
  const need = line.length * 3;
  if (need > $lineCap) {
    $lineCap = need;
    $lineBuffer = new $ArrayBufferCtor(need);
    $lineBytes = new $Uint8ArrayCtor($lineBuffer);
    $lineWriteView = null;
  }
  const r = $apply($teEncodeIntoFn, $enc, [line, $lineBytes]);
  const d = $getOwnPropertyDescriptor(r, "written");
  if (d === undefined || !$hasOwn(d, "value")) return true;
  return $writeAllSync(1, $lineBytes, 0, d.value);
}
$printLine = $printFd1;

// Native's plain `IoError` (src/runtime-io.c's `io_failed`), of kind
// `kind`, or "other".
function $ioError(kind) {
  return $ioErrorMake("I/O failed", kind);
}

// Native's message for a socket or stream call that failed
// with the host error `e`: "I/O failed: " the error's text and its code, as
// compiler/lsc/lower_io.lsc's `ioTexts` (from index 29) has them. Another
// errno is named by `$osErrorMessage`'s fallback, as an `fs` call's is; no
// error number is "I/O failed".
const $osErrorTexts = $ObjectFreeze({
  __proto__: null,
  EPERM: "operation not permitted",
  ENOENT: "no such file or directory",
  EIO: "input/output error",
  ENOMEM: "cannot allocate memory",
  EACCES: "permission denied",
  ENOTDIR: "not a directory",
  EINVAL: "invalid argument",
  ENFILE: "too many open files in system",
  EMFILE: "too many open files",
  EROFS: "read-only file system",
  EPIPE: "broken pipe",
  ELOOP: "too many levels of symbolic links",
  EPROTONOSUPPORT: "protocol not supported",
  EAFNOSUPPORT: "address family not supported",
  EADDRINUSE: "address already in use",
  EADDRNOTAVAIL: "cannot assign requested address",
  ENETDOWN: "network is down",
  ENETUNREACH: "network is unreachable",
  ECONNABORTED: "software caused connection abort",
  ECONNRESET: "connection reset by peer",
  ENOBUFS: "no buffer space available",
  ENOTCONN: "transport endpoint is not connected",
  ETIMEDOUT: "connection timed out",
  ECONNREFUSED: "connection refused",
  EHOSTUNREACH: "no route to host",
});

function $ioErrorOf(e) {
  return $ioFailure($osErrorMessage(e));
}

// An `env` fact's failure, as native's runtime/io.lsc `factFailure`: a
// listed code's text (EPERM, ENOENT, EIO, ENOMEM, EACCES, ENOTDIR), else
// a plain "I/O failed", never `$osErrorMessage`'s named fallback.
function $envFactError(e) {
  const code = $errorCode(e);
  const listed =
    code === "EPERM" || code === "ENOENT" || code === "EIO" || code === "ENOMEM" || code === "EACCES" || code === "ENOTDIR";
  return listed ? $ioErrorOf(e) : $ioError();
}

// The message of `$ioErrorOf(e)`. Scrub-on-write's refusal of a write to
// standard output (`$scrubRefusal`) is `SecretInOutputError`'s, as native's
// runtime/stdio-status.lsc's `osTextIndex` gives it.
// A code with no text here is named as an `fs` call's is
// (`$fsNamedFailure`), as native's runtime/streams.lsc `osFailure` names it.
// EEXIST and EISDIR, which native's `namedText` leaves
// to their kinds, and a code that is no errno with no `errno` number, stay
// "I/O failed"; one node has no words or constant for is named by its
// `errno`, "I/O failed: errno 112".
function $osErrorMessage(e) {
  if (e === $scrubRefusal) return $scrubRefusalText;
  const code = $errorCode(e);
  if (typeof code !== "string") return "I/O failed";
  const text = $osErrorTexts[code];
  if (text !== undefined) return "I/O failed: " + text + " (" + code + ")";
  if (code === "EEXIST" || code === "EISDIR") return "I/O failed";
  const named = $fsNamedFailure(code);
  if (named !== "I/O failed") return named;
  // A code node has no words or constant for (EHOSTDOWN): libuv's own
  // `errno`, the platform's number negated, names it as native's
  // `namedText` does, "I/O failed: errno 112".
  // jsgen-runtime-fs.js's `$platformErrno` reads it without a getter, and
  // `$errnoNumberText` names it through node's own table, as the `fs`
  // path does.
  const v = $platformErrno(e);
  return v === undefined ? named : $errnoNumberText(v);
}

// A read's `timeout_ms:` ran out: native's `io_timed_out`.
function $ioTimedOut() {
  return $ioFailure("timed out");
}

// `args.list()`: the arguments after the program's path, copied at load.
// `node <file> a b` has `process.argv` `[node, <file>, "a", "b"]`.
const $argsCopy = (() => {
  const argv = process.argv;
  const n = argv.length;
  const out = new $Array(n > 2 ? n - 2 : 0);
  for (let i = 2; i < n; i++) {
    const v = argv[i];
    $listSet(out, i - 2, typeof v === "string" ? v : "");
  }
  return $ObjectFreeze(out);
})();

// `env.get(name)`: the environment, copied at load into a `Map` that no
// other code can reach. Node's `process.env` decodes each value as UTF-8,
// with U+FFFD in place of bad bytes, as native does, and holds no entry
// whose name is not UTF-8.
// `LSC_RUN_SCRIPT` is left out: it is `args.script()`'s, below.
const $envCopy = (() => {
  const m = new $MapCtor();
  const env = process.env;
  const names = $ObjectKeys(env);
  const n = names.length;
  for (let i = 0; i < n; i++) {
    const name = names[i];
    const v = env[name];
    if (name === "LSC_RUN_SCRIPT") continue;
    if (typeof name === "string" && typeof v === "string" && !$apply($mapHasFn, m, [name])) {
      $apply($mapSetFn, m, [name, v]);
    }
  }
  return m;
})();

// `env.list()`: the same copy as `NAME=value` entries, in the order
// that `process.env` lists them, which is the environment's own order. Node
// keeps one value per name, so where native's raw environment repeats a
// name, this list has its first entry only, as `env.get` reads.
const $envEntries = (() => {
  const names = $ObjectKeys(process.env);
  const n = names.length;
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const v = $apply($mapGetFn, $envCopy, [names[i]]);
    if (typeof v === "string") {
      $listSet(out, k, names[i] + "=" + v);
      k += 1;
    }
  }
  return $ObjectFreeze(out);
})();

// `args.executable()`: the real path of this module file, the program that
// node runs, or `null` when node cannot tell. Read once, at load.
const $executablePath = (() => {
  try {
    const f = import.meta.filename;
    if (typeof f !== "string") return null;
    const real = $realpathSyncImport(f);
    return typeof real === "string" && real.length > 0 ? real : null;
  } catch (e) {
    return null;
  }
})();

// `args.script()`: the root source's real path, which `lsc run` passes in
// `LSC_RUN_SCRIPT` (native's `io_script`), or `null` when it is absent or
// empty. Read once, at load; `env.get`, `env.list()` and `inherit:` never
// see it, since `$envCopy` leaves it out.
const $scriptPath = (() => {
  const v = process.env.LSC_RUN_SCRIPT;
  return typeof v === "string" && v.length > 0 ? v : null;
})();

// ---------------------------------------------------------------------
// The roots.
// ---------------------------------------------------------------------

class $CapStamp extends $Stamp {
  #grant;
  constructor(o, g) {
    super(o);
    this.#grant = g;
  }
  static grant(c) {
    return c.#grant;
  }
}

function $Grant(name) {
  this.grantName = name;
}
$Grant.prototype = $NoProto;

let $capClock = null;
let $capRandom = null;
let $capEnv = null;
let $capArgs = null;
let $capStdio = null;
// The pieces `stdio.output` and `stdio.error`, where `main` lists one
// and not `stdio`: each grants its own stream's writes (`$grantStdio`).
let $capStdioOutput = null;
let $capStdioError = null;
let $capLog = null;
let $capMem = null;
let $capSignals = null;

function $capMake(name) {
  return $handle($CapStamp, $ObjectFreeze(new $Grant(name)));
}

// The entry: one root object per name that `main` lists.
function $grantRoots(names) {
  const n = names.length;
  for (let i = 0; i < n; i++) {
    const name = names[i];
    if (name === "clock" && $capClock === null) $capClock = $capMake(name);
    else if (name === "random" && $capRandom === null) $capRandom = $capMake(name);
    else if (name === "env" && $capEnv === null) $capEnv = $capMake(name);
    else if (name === "args" && $capArgs === null) $capArgs = $capMake(name);
    else if (name === "stdio" && $capStdio === null) $capStdio = $capMake(name);
    else if (name === "stdio.output" && $capStdioOutput === null) $capStdioOutput = $capMake(name);
    else if (name === "stdio.error" && $capStdioError === null) $capStdioError = $capMake(name);
    else if (name === "mem" && $capMem === null) $capMem = $capMake(name);
    // `log.stdout` too: `log.out` and `log.outBytes` take it.
    else if ((name === "log" || name === "log.stderr" || name === "log.stdout") && $capLog === null) {
      $capLog = $capMake("log");
    }
    else if (name === "fs" || name === "fs.read" || name === "fs.write") $grantFs(name);
    else if (name === "net" || name === "listen") $grantNet(name);
    else if (name === "proc") $grantProc();
    else if (name === "signals" && $capSignals === null) {
      $capSignals = $capMake(name);
      $signalsListen();
    }
  }
}

// The grant that lets a program use standard stream `fd`: `stdio`, or
// for fd 1 and fd 2 the piece of it that `main` lists. The checker lets
// a piece's stream be only a write's receiver (typer_fields.lsc).
function $grantStdio(fd) {
  if ($capStdio !== null || fd === 0) return $grant($capStdio, "stdio");
  if (fd === 1) return $grant($capStdioOutput, "stdio.output");
  return $grant($capStdioError, "stdio.error");
}

// The grant of root `c`, which must be the root named `name`.
function $grant(c, name) {
  if (c === null) throw new $ErrorCtor("internal error: `main` does not hold `" + name + "`");
  const g = $CapStamp.grant(c);
  if (g.grantName !== name) throw new $ErrorCtor("internal error: not the `" + name + "` capability");
  return g;
}

// The hooks of jsgen-runtime-timers.js, which holds `clock.nowMs`,
// `random`'s operations and the timers that both builds share: a program's
// operation checks the root that `main` was granted.
function $clockHeld() {
  $grant($capClock, "clock");
}

function $randomHeld() {
  $grant($capRandom, "random");
}

// Random bytes from the captured `randomFillSync`, node's CSPRNG, through a
// `DataView`, whose `byteLength` getter the poisoned prelude leaves alone.
function $randomSource(buffer, n) {
  $randomFillSync(new $ioDataView(buffer, 0, n));
}

// L3.2: a draw the host refuses (`randomFillSync` throws) is the call's
// `IoError`, as native's failed getrandom is.
function $randomFailed(e) {
  return $ioErrorOf(e);
}

// A program arms its timeout only when nothing else can run (`$hostIdle`).
function $timersArm() {}

// ---------------------------------------------------------------------
// clock, random, env, args, log.err: none of these waits.
// ---------------------------------------------------------------------

// `clock.monoNs()`: nanoseconds of node's monotonic clock
// (`process.hrtime.bigint()`, which libuv reads from CLOCK_MONOTONIC on Linux
// and mach_continuous_time on macOS), as native's `@lsc.mono_ns`: the same
// clocks, so a node program's reading compares with a native one on the same
// host (docs/reference.md, `lsc/time`, item 5).
function $clockMonoNs(safe) {
  $grant($capClock, "clock");
  const ns = $apply($hrtimeBigint, undefined, []);
  return safe ? $Number(ns) : ns;
}

// `clock.monoMs()` (S2-13): the same clock in whole milliseconds, as
// native's `@lsc.mono_ns` divided by 1,000,000. The reading is never
// negative, so `bigint` division rounds it down.
function $clockMonoMs(safe) {
  $grant($capClock, "clock");
  const ms = $apply($hrtimeBigint, undefined, []) / 1000000n;
  return safe ? $Number(ms) : ms;
}

// `env.get(name)`: `null` for an empty name, a name with `=` or NUL, or a
// name the environment did not hold at load; an `InvalidDataError`, "the
// value of NAME is not UTF-8", for a value that is not UTF-8, as native's
// runtime/environment.lsc `envGet` gives it. The value is the load-time
// copy's (`$envCopy`), so one that a `--require` preload set or replaced
// reads as it set it. Node decoded that copy's values with U+FFFD, so on
// Linux the exact entries (`$envRawValue`) tell which values came from
// bytes that are not UTF-8: the copy's value is the error when it is the
// startup entry's own decoding, and a preload's otherwise (a preload that
// sets exactly that decoding reads as the error too: docs/m9-runtime.md).
// Node's `process.env` holds no entry whose name was not UTF-8, so a name
// with no exact entry is one a preload set, and reads as set. Elsewhere
// node has only the copy, so there such a value reads with U+FFFD
// (docs/m9-runtime.md names the gap).
function $envGet(name) {
  $grant($capEnv, "env");
  const n = name.length;
  if (n === 0) return null;
  for (let i = 0; i < n; i++) {
    const c = $codePointAt(name, i);
    if (c === 0 || c === 61) return null;
  }
  const v = $apply($mapGetFn, $envCopy, [name]);
  if (typeof v !== "string") return null;
  if (!$envLinux) return v;
  const value = $envRawValue(name);
  if (value === null) return v;
  const bytes = $envBytes(value.u8, value.from, value.len);
  if ($utf8ValidUpTo(bytes, value.len) === value.len) return v;
  if ($utf8Decode(bytes, value.len, false) !== v) return v;
  return $ioFailure("the value of " + name + " is not UTF-8", "invalidData");
}

// `len` bytes of `u8` from `from`, as a `Uint8Array` of their own.
function $envBytes(u8, from, len) {
  const out = new $Uint8ArrayCtor(len);
  for (let i = 0; i < len; i++) out[i] = u8[from + i];
  return out;
}

// L2.4: `env.getRaw(name)`'s entries, each `NAME=value` entry of the
// environment the process started with, by its exact bytes, as native
// copies them at startup: one `Uint8Array`, with each entry's start and
// end. On Linux they are /proc/self/environ's, read at the first call,
// where the kernel keeps the startup environment, which no later change to
// `process.env` touches. Elsewhere, or when that read fails, they are the
// UTF-8 of `$envEntries`, node's decoded copy, where a value's bytes that
// are not UTF-8 are already U+FFFD and an entry whose name is not UTF-8 is
// absent (docs/m9-runtime.md and docs/reference.md's `env.getRaw` row name
// the gap).
// `LSC_RUN_SCRIPT` is left out, as `$envCopy` leaves it out.
const $envLinux = process.platform === "linux";
let $envRaw = null;

function $envRawEntries() {
  if ($envRaw !== null) return $envRaw;
  let raw = $envRawRead();
  if (raw === null) {
    let s = "";
    const n = $envEntries.length;
    for (let i = 0; i < n; i++) s += $envEntries[i] + "\0";
    const u8 = $teEncode(s);
    raw = $envRawSplit(u8, $byteLength(u8));
  }
  $envRaw = raw;
  return raw;
}

// /proc/self/environ's entries, or `null` off Linux or when it cannot be
// read. The open names the file as `$fsOpenSync` names any path, and the
// read takes a `DataView`, as `$procReadInfo` reads.
function $envRawRead() {
  if (!$envLinux) return null;
  let fd;
  try {
    fd = $fsOpenSync("/proc/self/environ", 0, 0);
  } catch (e) {
    return null;
  }
  let size = 16384;
  let buffer = new $ArrayBufferCtor(size);
  let n = 0;
  let ok = true;
  try {
    for (;;) {
      if (n === size) {
        const bigger = new $ArrayBufferCtor(size * 2);
        const from = new $Uint8ArrayCtor(buffer);
        const to = new $Uint8ArrayCtor(bigger);
        for (let i = 0; i < n; i++) to[i] = from[i];
        buffer = bigger;
        size *= 2;
      }
      const got = $procReadSync(fd, new $ioDataView(buffer), n, size - n, null);
      if (!(got > 0)) break;
      n += got;
    }
  } catch (e) {
    ok = false;
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The bytes are read; a failed close loses none of them.
  }
  return ok ? $envRawSplit(new $Uint8ArrayCtor(buffer), n) : null;
}

// The NUL-ended entries in the first `n` bytes of `u8`, but each
// `LSC_RUN_SCRIPT=` one and each empty one, which names nothing.
function $envRawSplit(u8, n) {
  const starts = new $Array(0);
  const ends = new $Array(0);
  let count = 0;
  let start = 0;
  for (let i = 0; i <= n; i++) {
    if (i < n && u8[i] !== 0) continue;
    if (i > start && !$envScriptEntry(u8, start, i)) {
      $listSet(starts, count, start);
      $listSet(ends, count, i);
      count += 1;
    }
    start = i + 1;
  }
  return { __proto__: null, u8, starts, ends, count };
}

// Native's `io_script_name`, all ASCII.
const $envScriptName = "LSC_RUN_SCRIPT=";

function $envScriptEntry(u8, start, end) {
  const k = $envScriptName.length;
  if (end - start < k) return false;
  for (let i = 0; i < k; i++) if (u8[start + i] !== $codePointAt($envScriptName, i)) return false;
  return true;
}

// `env.getRaw(name)` (L2.4): `env.get`, matched and copied from the exact
// entries: the first whose bytes before its `=` are `name`'s UTF-8 gives
// its value's bytes; `null` for an empty name, a name with `=` or NUL, or
// a name no entry has.
function $envGetRaw(name) {
  $grant($capEnv, "env");
  const value = $envRawValue(name);
  if (value === null) return null;
  const buf = $bytesBuffer(value.len, value.len);
  const to = buf.u8;
  for (let i = 0; i < value.len; i++) to[i] = value.u8[value.from + i];
  return $bytesMake(buf, value.len);
}

// The exact bytes of `name`'s value among `$envRawEntries`, as the
// entries' `u8` with the value's start and length; `null` for an empty
// name, a name with `=` or NUL, or a name no entry has.
function $envRawValue(name) {
  const n = name.length;
  if (n === 0) return null;
  for (let i = 0; i < n; i++) {
    const c = $codePointAt(name, i);
    if (c === 0 || c === 61) return null;
  }
  const key = $teEncode(name);
  const k = $byteLength(key);
  const raw = $envRawEntries();
  const u8 = raw.u8;
  for (let e = 0; e < raw.count; e++) {
    const start = raw.starts[e];
    const end = raw.ends[e];
    if (end - start <= k || u8[start + k] !== 61) continue;
    let j = 0;
    while (j < k && u8[start + j] === key[j]) j += 1;
    if (j === k) {
      const from = start + k + 1;
      return { __proto__: null, u8, from, len: end - from };
    }
  }
  return null;
}

// S1-17: the host facts under `env`, as native's `lsc_env_fact` gives them
// (src/runtime-io.c, runtime/io.lsc). `which` is the checker's `env_fact`:
// 0 `env.cwd()`, 1 `env.homeDir()`, 2 `env.tempDir()`, 3
// `env.configDir()`, 4 `env.hostname()`. A variable counts only when it
// is set, not empty and shorter than 4,096 bytes, and loses its trailing
// slashes ("/" stays "/"). None waits.
const $msgNoHome = "no home directory: HOME is not set and the account has none";
const $msgNoConfig = "no config directory: no XDG_CONFIG_HOME and no home directory";

// `name`'s value in the copy, when it counts, or `null`.
function $envFactValue(name) {
  const v = $apply($mapGetFn, $envCopy, [name]);
  return typeof v === "string" && v.length > 0 && $utf8Bytes(v) < 4096 ? v : null;
}

// `s` without its trailing slashes, but at least one character.
function $envTrimmed(s) {
  let n = s.length;
  while (n > 1 && $codePointAt(s, n - 1) === 47) n -= 1;
  return n === s.length ? s : $cut(s, 0, n);
}

// `$HOME`, or else the account's home (`getpwuid_r(geteuid())`'s
// `pw_dir`, which node's `os.userInfo()` reads), or `null`.
function $envHome() {
  const v = $envFactValue("HOME");
  if (v !== null) return $envTrimmed(v);
  try {
    const info = $osUserInfo();
    const d = info === null || typeof info !== "object" ? undefined : $getOwnPropertyDescriptor(info, "homedir");
    const dir = d !== undefined && $hasOwn(d, "value") ? d.value : undefined;
    return typeof dir === "string" && dir.length > 0 && $utf8Bytes(dir) < 4096 ? $envTrimmed(dir) : null;
  } catch (e) {
    return null;
  }
}

// `env.cpuCount()`, as native's
// `lsc_env_cpu_count`: libuv's uv_available_parallelism, the CPUs of the
// process's affinity mask (sched_getaffinity(2) on Linux, the online CPUs
// on macOS), lowered on Linux to the cgroup's CPU quota as native reads it
// (`$cgroupQuota`), at least 1. libuv applies a quota too, but only the
// topmost cgroup's that has one, and libuv 1.51 (node 22) none below one
// CPU: reading the quota here as native does gives native's count, since
// libuv's own is never the lower of the two.
function $envCpuCount(safe) {
  $grant($capEnv, "env");
  const n = $osAvailableParallelism();
  let count = typeof n === "number" && n >= 1 ? (n > 2147483647 ? 2147483647 : $mathFloor(n)) : 1;
  const quota = $cgLinux ? $cgroupQuota() : -1n;
  if (quota >= 0n && quota < $BigInt(count)) count = quota < 1n ? 1 : $Number(quota);
  return $narrow($BigInt(count), safe);
}

// The cgroup CPU quota on Linux, as native's `cpuQuotaCall`
// (runtime/io.lsc) and Rust's std::thread::available_parallelism read it:
// at each level from the process's cgroup up to the mount's root, cgroup
// v2's cpu.max, or v1's cpu.cfs_quota_us over cpu.cfs_period_us, rounded
// down, and the least of them; -1n for none. Each file is read with the
// `openSync` and `readSync` captured at load, by a byte path, as native
// reads it. Under node's `--permission`, without `--allow-fs-read` of
// /proc/self/cgroup and /sys/fs/cgroup, each read is refused and there is
// none: libuv's count then stands.
const $cgSize = 4096;
const $cgGroupsBuffer = new $ArrayBufferCtor($cgSize);
const $cgGroupsView = new $ioDataView($cgGroupsBuffer);
const $cgGroups = new $Uint8ArrayCtor($cgGroupsBuffer);
const $cgFileBuffer = new $ArrayBufferCtor(64);
const $cgFileView = new $ioDataView($cgFileBuffer);
const $cgFile = new $Uint8ArrayCtor($cgFileBuffer);
const $cgPathBuffer = new $ArrayBufferCtor($cgSize);
const $cgPath = new $Uint8ArrayCtor($cgPathBuffer);

// The first `size` bytes of the file at the first `length` bytes of
// `$cgPath` into `view`: how many, or -1 when it does not open.
function $cgRead(length, view, size) {
  let fd;
  try {
    fd = $apply($cgOpenSync, undefined, [new $Uint8ArrayCtor($cgPathBuffer, 0, length), 0]);
  } catch (e) {
    return -1;
  }
  let n = 0;
  try {
    while (n < size) {
      const got = $apply($cgReadSync, undefined, [fd, view, n, size - n, null]);
      if (!(got > 0)) break;
      n += got;
    }
  } catch (e) {
    // Native stops at a failed read too, with what it has.
  } finally {
    try {
      $apply($fsCloseSync, undefined, [fd]);
    } catch (e) {
      // Nothing more to read.
    }
  }
  return n;
}

// `text`, ASCII, into `$cgPath` at `at`; the offset after it.
function $cgPut(at, text) {
  const n = text.length;
  for (let i = 0; i < n; i++) $cgPath[at + i] = $apply($codePointAtFn, text, [i]);
  return at + n;
}

// `length` bytes of `$cgGroups` from `from` into `$cgPath` at `at`.
function $cgPutGroup(at, from, length) {
  for (let i = 0; i < length; i++) $cgPath[at + i] = $cgGroups[from + i];
  return at + length;
}

// The decimal digits in `bytes` from `from` up to `end`, at most 18 of
// them: [value, the offset after them], or [-1n, from].
function $cgDigits(bytes, from, end) {
  let at = from;
  let value = 0n;
  while (at < end && bytes[at] >= 48 && bytes[at] <= 57) {
    if (at - from >= 18) return [-1n, from];
    value = value * 10n + $BigInt(bytes[at] - 48);
    at += 1;
  }
  return at === from ? [-1n, from] : [value, at];
}

// Whether the comma-separated controllers from `from` up to `to` include
// `cpu`.
function $cgListsCpu(from, to) {
  let at = from;
  while (at < to) {
    let end = at;
    while (end < to && $cgGroups[end] !== 44) end += 1;
    if (end - at === 3 && $cgGroups[at] === 99 && $cgGroups[at + 1] === 112 && $cgGroups[at + 2] === 117) return true;
    at = end + 1;
  }
  return false;
}

// The least whole quota at each level of `$cgPath`, from its first `start`
// bytes up to its first `root` (native's `levels`).
function $cgLevels(start, root, v1) {
  let quota = -1n;
  let at = start;
  for (;;) {
    let limit = -1n;
    let period = -1n;
    if (v1) {
      limit = $cgFileNumber($cgPut(at, "/cpu.cfs_quota_us"));
      period = $cgFileNumber($cgPut(at, "/cpu.cfs_period_us"));
    } else {
      const got = $cgRead($cgPut(at, "/cpu.max"), $cgFileView, 64);
      if (got > 0) {
        const first = $cgDigits($cgFile, 0, got);
        const next = first[1];
        if (first[0] >= 0n && next < got && $cgFile[next] === 32) {
          const second = $cgDigits($cgFile, next + 1, got);
          const after = second[1];
          if (second[0] >= 0n && (after === got || $cgFile[after] === 10)) {
            limit = first[0];
            period = second[0];
          }
        }
      }
    }
    if (limit >= 0n && period > 0n) {
      const share = limit / period;
      if (quota < 0n || share < quota) quota = share;
    }
    if (at <= root) return quota;
    let up = at - 1;
    while (up > root && $cgPath[up] !== 47) up -= 1;
    at = up;
  }
}

// The number a cgroup v1 file at the first `length` bytes of `$cgPath`
// holds, alone on its line, or -1n.
function $cgFileNumber(length) {
  const got = $cgRead(length, $cgFileView, 64);
  if (got <= 0) return -1n;
  const d = $cgDigits($cgFile, 0, got);
  if (d[1] < got && $cgFile[d[1]] !== 10) return -1n;
  return d[0];
}

// Whether the first `length` bytes of `$cgPath` name a directory, links
// followed (native's fstatat), opened with O_DIRECTORY
// (jsgen-runtime-fs.js's `$O_DIRECTORY`).
function $cgIsDirectory(length) {
  let fd;
  try {
    fd = $apply($cgOpenSync, undefined, [new $Uint8ArrayCtor($cgPathBuffer, 0, length), $O_DIRECTORY]);
  } catch (e) {
    return false;
  }
  try {
    $apply($fsCloseSync, undefined, [fd]);
  } catch (e) {
    // It was open: a directory.
  }
  return true;
}

function $cgroupQuota() {
  const length = $cgRead($cgPut(0, "/proc/self/cgroup"), $cgGroupsView, $cgSize);
  if (length <= 0) return -1n;
  let v1 = -1;
  let v1End = -1;
  let v2 = -1;
  let v2End = -1;
  for (let line = 0; line < length; ) {
    let end = line;
    while (end < length && $cgGroups[end] !== 10) end += 1;
    // A line cut off by the buffer's end is not read.
    if (end === length) break;
    let first = line;
    while (first < end && $cgGroups[first] !== 58) first += 1;
    let second = first < end ? first + 1 : end;
    while (second < end && $cgGroups[second] !== 58) second += 1;
    if (second < end) {
      if (second === first + 1) {
        if (v2 < 0) {
          v2 = second + 1;
          v2End = end;
        }
      } else if ($cgListsCpu(first + 1, second)) {
        v1 = second + 1;
        v1End = end;
      }
    }
    line = end + 1;
  }
  const v = v1 >= 0;
  const from = v ? v1 : v2;
  if (from < 0) return -1n;
  const groupLength = (v ? v1End : v2End) - from;
  if (groupLength < 1 || $cgGroups[from] !== 47 || groupLength + 48 >= 4096) return -1n;
  if (!v) {
    let base = $cgPut(0, "/sys/fs/cgroup");
    if (groupLength > 1) base = $cgPutGroup(base, from, groupLength);
    if ($cgRead($cgPut(base, "/cgroup.controllers"), $cgFileView, 64) < 0) return -1n;
    return $cgLevels(base, 14, false);
  }
  // cgroup v1: native's `quotaV1`, the first of the cpu controller's
  // mounts with the cgroup's path under it that is a directory, else
  // either mount's root.
  for (let attempt = 0; attempt < 4; attempt++) {
    const at = $cgPut(0, "/sys/fs/cgroup");
    const root = $cgPut(at, attempt % 2 === 0 ? "/cpu" : "/cpu,cpuacct");
    const end = attempt < 2 && groupLength > 1 ? $cgPutGroup(root, from, groupLength) : root;
    if ($cgIsDirectory(end)) return $cgLevels(end, root, true);
  }
  return -1n;
}

function $envFact(which) {
  $grant($capEnv, "env");
  if (which === 0) {
    // getcwd(3) into a PATH_MAX buffer, as native: `process.cwd()` is
    // uv_cwd's, which node caches until a `process.chdir`, so a chdir to
    // "." first drops the cache without moving. Node's permission model
    // refuses that chdir (a read of the directory) but not `process.cwd()`,
    // which then gives the cached path: the directory node started in,
    // which no LightScript code can change. A path of PATH_MAX bytes or
    // more is ERANGE, or ENOBUFS when it just fits uv_cwd's second try,
    // where native's getcwd(2) gives ENAMETOOLONG: so these facts keep
    // native's listed texts and a plain "I/O failed" for any other
    // (`$envFactError`), never a named errno the two would spell apart.
    try {
      $apply($processChdir, $process, ["."]);
    } catch (e) {}
    try {
      const d = $apply($processCwd, $process, []);
      return typeof d === "string" ? d : $ioError();
    } catch (e) {
      return $envFactError(e);
    }
  }
  if (which === 4) {
    try {
      const h = $osHostname();
      return typeof h === "string" ? h : $ioError();
    } catch (e) {
      return $envFactError(e);
    }
  }
  if (which === 2) {
    const v = $envFactValue("TMPDIR");
    return $envTrimmed(v === null ? "/tmp" : v);
  }
  if (which === 3) {
    // XDG's rule: a relative XDG_CONFIG_HOME is not valid, and is passed over.
    const x = $envFactValue("XDG_CONFIG_HOME");
    if (x !== null && $codePointAt(x, 0) === 47) return $envTrimmed(x);
  }
  const home = $envHome();
  if (home === null) return $ioErrorMake(which === 3 ? $msgNoConfig : $msgNoHome, "notFound");
  if (which === 3) return (home === "/" ? "" : home) + "/.config";
  return home;
}

// `env.list()`: a fresh list each call, as `args.list()`.
function $envList() {
  $grant($capEnv, "env");
  return $listCopy($envEntries);
}

// `args.list()`: a fresh list each call, so a change to it stays local.
function $argsList() {
  $grant($capArgs, "args");
  return $listCopy($argsCopy);
}

function $argsExecutable() {
  $grant($capArgs, "args");
  return $executablePath;
}

// `args.executableIdentity()`: null on node. The program node runs is a
// module file node read, not a mapped image the system can name, and a
// stat of that file's path now would be a guess, not the running code's.
function $argsExecutableIdentity() {
  $grant($capArgs, "args");
  return null;
}

function $argsScript() {
  $grant($capArgs, "args");
  return $scriptPath;
}

// L3.2: each `log` call gives
// `null`, or the `IoError` of the write that failed, as native's
// `lsc.log_line` names it ("I/O failed: broken pipe (EPIPE)"): `ok` is the
// write's answer, and `$writeError` its error. The failure is recorded for
// the exit status too (`$stdioFailed`). A write after the program closed
// the stream gives `null`, as natively: native's Stream.close puts
// /dev/null over the number (runtime/streams.lsc), where a write succeeds.
function $logFailure(ok) {
  return ok ? null : $ioErrorOf($writeError);
}

// A log line on standard error (`log.warn(x)`, `log.error(x)`): one line on standard error, after standard output drains,
// as native flushes standard output first. A library's buffered standard
// output can run the write later, after the call has given `null`.
function $logErr(text) {
  $grant($capLog, "log");
  const line = text + "\n";
  let once = false;
  let ok = true;
  const write = () => {
    if (once) return;
    once = true;
    ok = $stderrWriteSync(line);
  };
  try {
    $afterStdout(write);
  } catch (e) {
    write();
  }
  return $logFailure(ok);
}

// A byte write to standard error (`LogErrBytes`): the bytes, unchanged and with no newline, to
// standard error, after standard output drains, as a log line there. The bytes are
// copied first: the write can run after the program goes on.
function $logErrBytes(w) {
  $grant($capLog, "log");
  const rec = $bytesRecord(w);
  const n = rec.len;
  if (n === 0) return null;
  const buffer = new $ArrayBufferCtor(n);
  const u8 = new $Uint8ArrayCtor(buffer);
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  let once = false;
  let ok = true;
  const write = () => {
    if (once) return;
    once = true;
    // A failure (standard error gone) loses the bytes, as on native.
    if (!$stderrClosed) ok = $writeAllSync(2, u8, 0, n);
  };
  try {
    $afterStdout(write);
  } catch (e) {
    write();
  }
  return $logFailure(ok);
}

// A log line on standard output (`log(x)`, `log.info(x)`): one line on standard output, where `print`
// writes it, for a prod build, in which `print` is an error. A program
// writes descriptor 1 itself (`$printFd1`); a library hands the line to the
// host's stream, which reports no failure here.
function $logOut(text) {
  $grant($capLog, "log");
  if ($printLine === $printFd1) return $logFailure($printFd1(text + "\n"));
  $print(text);
  return null;
}

// A byte write to standard output (`LogOutBytes`): the bytes, unchanged and with no
// newline, to standard output, in order with `print` and log lines. A
// program writes descriptor 1 itself, as `$printFd1` does; a library hands
// a copy to the host's stream.
function $logOutBytes(w) {
  $grant($capLog, "log");
  const rec = $bytesRecord(w);
  const n = rec.len;
  if (n === 0) return null;
  const buffer = new $ArrayBufferCtor(n);
  const u8 = new $Uint8ArrayCtor(buffer);
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  if ($printLine !== null) {
    if ($stdoutClosed) return null;
    return $logFailure($writeAllSync(1, u8, 0, n));
  } else if ($stdoutWrite !== null) {
    $stdoutWrite(u8);
  }
  return null;
}

// `stdio.output.writeSecret(s)`, a secret's bytes, written
// to standard output on purpose through the scrub's permit
// (`$scrubPermit`), as native's `lsc.scrub_permit_write`. Only the hidden
// `secret` module's `writeSecret` calls it (compiler/lsc/js_gen.lsc,
// `permittedWrite`).
// `writeSecret` holds `stdio.output`, not `log` (typer_waits.lsc).
function $logOutBytesSecret(w) {
  $grantStdio(1);
  const rec = $bytesRecord(w);
  const n = rec.len;
  if (n === 0) return null;
  const u8 = new $Uint8ArrayCtor(new $ArrayBufferCtor(n));
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  return $logOutPermitted(u8, n);
}

function $logOutPermitted(u8, n) {
  if ($printLine !== null) {
    if ($stdoutClosed) return null;
    return $logFailure($scrubPermit(u8, n));
  } else if ($stdoutWrite !== null) {
    $stdoutWrite(u8);
  }
  return null;
}

// ---------------------------------------------------------------------
// mem: V8's heap limit is
// node's budget, the limit past which node stops the process. None of
// these waits.
// ---------------------------------------------------------------------

// A `mem.split(n)` of `parent` (null for all of `mem`, or another
// split): its size and the bytes its requests took, both `bigint`. A
// split is shared by reference, as native's count is shared by `retain`.
function $MemSplit(parent, size) {
  this.memParent = parent;
  this.memSize = size;
  this.memTaken = 0n;
}
$MemSplit.prototype = $NoProto;

class $MemStamp extends $Stamp {
  #s;
  constructor(o, s) {
    super(o);
    this.#s = s;
  }
  static state(h) {
    return h.#s;
  }
}

function $memSplit(parent, n) {
  $memState(parent);
  return $handle($MemStamp, new $MemSplit(parent, typeof n === "bigint" ? n : $BigInt(n)));
}

// An absent `mem?`'s
// value. Null would be all of `mem`, so it is a split of 0 bytes, whose
// chain ends at itself (`$memNoParent`) rather than at `main`'s `mem`,
// which `main` may not hold: a request of 1 byte or more is refused,
// `mem.request(0)` can succeed, and `mem.budget()` and `mem.taken()` read 0.
const $memNoParent = $ObjectFreeze({ __proto__: null });
function $memDeny() {
  return $handle($MemStamp, new $MemSplit($memNoParent, 0n));
}

// The split state of `c`, or null for all of `mem`, which `main` must hold.
function $memState(c) {
  if (c === null) {
    $grant($capMem, "mem");
    return null;
  }
  return $MemStamp.state(c);
}

// The split state above split state `s`, as `$memState`; null after an
// absent `mem?`'s split (`$memDeny`), which has none.
function $memUp(s) {
  return s.memParent === $memNoParent ? null : $memState(s.memParent);
}

// `mem.budget()`: V8's `heap_size_limit`, or a split's size.
function $memBudget(c, safe) {
  const split = $memState(c);
  if (split !== null) return safe ? $Number(split.memSize) : split.memSize;
  const bytes = $v8HeapStatistics().heap_size_limit;
  return safe ? bytes : $BigInt(bytes);
}

// `mem.used()`: V8's `used_heap_size`, which falls after a collection,
// unlike native's count; or the bytes a split's requests took.
function $memUsed(c, safe) {
  const split = $memState(c);
  if (split !== null) return safe ? $Number(split.memTaken) : split.memTaken;
  const bytes = $v8HeapStatistics().used_heap_size;
  return safe ? bytes : $BigInt(bytes);
}

// `mem.stackBudget()`: node has no task stack budget, so 0.
function $memStackBudget(safe) {
  $grant($capMem, "mem");
  return safe ? 0 : 0n;
}

// `mem.resident()` under `c`: the whole
// process's `ResidentMemory`, a split's too. `process.memoryUsage().rss`
// is the resident bytes and `process.resourceUsage().maxRSS` the peak in
// KiB (getrusage's ru_maxrss, which libuv gives in KiB on Linux and
// macOS alike); the peak is never below the resident. Either call can
// throw, as libuv's RSS read opens /proc/self/stat on Linux and gives
// EMFILE when the process has no descriptor left: that is the `IoError`
// of its code, as `env.cwd()`'s is, never an exception out of the
// program.
function $memResident(c) {
  $memState(c);
  let bytes;
  let peak;
  try {
    const rss = $apply($processMemoryUsage, $process, []).rss;
    const maxRss = $apply($processResourceUsage, $process, []).maxRSS;
    // A count that is no number, or below 0, is no answer; `$BigInt` of
    // one that is not a whole number throws, which the catch takes.
    if (typeof rss !== "number" || typeof maxRss !== "number" || !(rss >= 0) || !(maxRss >= 0)) {
      return $ioError();
    }
    bytes = $BigInt(rss);
    peak = $BigInt(maxRss) * 1024n;
  } catch (e) {
    return $ioErrorOf(e);
  }
  if (peak < bytes) peak = bytes;
  return $builtinFields("ResidentMemory", ["bytes", "peakBytes"], [bytes, peak]);
}

// `mem.request(n)` under `c`: `OutOfMemory(split)` when a split from `c`
// up has less than n left; else `OutOfMemory(refused)` when V8 has less
// than n bytes left (`total_available_size`); else each split counts n,
// and it gives `Budget(bytes: n)`. V8 cannot reserve memory, so this is a
// check, not a reservation. `n` is a number or a `bigint`, 0 or more.
function $memRequest(c, n, refused, split) {
  const wanted = typeof n === "bigint" ? n : $BigInt(n);
  for (let s = $memState(c); s !== null; s = $memUp(s)) {
    if (s.memSize - s.memTaken < wanted) return $builtinFields("OutOfMemory", ["message"], [split]);
  }
  const available = $BigInt($v8HeapStatistics().total_available_size);
  if (available < wanted) return $builtinFields("OutOfMemory", ["message"], [refused]);
  for (let s = $memState(c); s !== null; s = $memUp(s)) s.memTaken += wanted;
  return $builtinFields("Budget", ["bytes"], [wanted]);
}

// ---------------------------------------------------------------------
// signals (docs/m13-signals.md), as native's `lsc_signals_*`
// (docs/m13-runtime.md): a program whose `main` holds `signals` takes
// SIGHUP, SIGINT and SIGTERM as events from its start, through node's
// `process.on` listeners, in place of their default actions, and SIGQUIT
// too once `signals.capture("quit")` asks for it.
// ---------------------------------------------------------------------

// The listeners, by host name and event name. The first three listen from
// the start (`$signalsListen`); SIGQUIT's, the last, from
// `signals.capture("quit")` (`$signalsCaptureQuit`).
const $signalHosts = $ObjectFreeze(["SIGHUP", "SIGINT", "SIGTERM", "SIGQUIT"]);
const $signalEvents = $ObjectFreeze(["hup", "int", "term", "quit"]);
const $signalListeners = [null, null, null, null];
// Events that came while nobody waited, oldest first, one per kind at most
// (item 4): a second SIGHUP before the first is read merges into it.
const $signalQueue = [];
// The tasks waiting in `signals.next()`, first to last.
const $signalWaits = [];
let $signalsStopped = false;
// A host timer that keeps node's event loop alive while a task waits for
// a signal: a signal listener alone does not, and a native program that
// waits in `signals.next()` waits until a signal comes.
let $signalKeep = null;

function $signalsListen() {
  for (let i = 0; i < 3; i++) {
    const event = $signalEvents[i];
    const f = () => $signalCame(event);
    try {
      $apply($processOnFn, $process, [$signalHosts[i], f]);
      $signalListeners[i] = f;
    } catch (e) {
      // No listener: the signal keeps its default action.
    }
  }
}

// Each event joins the queue, merged with one of its kind that nobody has
// read. A waiting task takes the queue's events in `$signalDrain`, after
// node has called every listener for the signals that came together: the
// signals that came while the scheduler blocked until a deadline (see the
// top of this file) reach node only then, and native's delivery thread
// would have merged them before any read.
let $signalDrainArmed = false;

function $signalCame(event) {
  if ($dead || $signalsStopped) return;
  let kept = false;
  for (let i = 0; i < $signalQueue.length; i++) if ($signalQueue[i] === event) kept = true;
  if (!kept) $signalQueue[$signalQueue.length] = event;
  if ($signalWaits.length === 0 || $signalDrainArmed) return;
  $signalDrainArmed = true;
  try {
    $setImmediate($signalDrain);
  } catch (e) {
    $signalDrain();
  }
}

function $signalShift() {
  const event = $signalQueue[0];
  for (let i = 1; i < $signalQueue.length; i++) $signalQueue[i - 1] = $signalQueue[i];
  $signalQueue.length -= 1;
  return event;
}

function $signalDrain() {
  $signalDrainArmed = false;
  if ($dead) return;
  while ($signalWaits.length > 0 && $signalQueue.length > 0) $signalWaitEnd($signalWaits[0], $signalShift());
}

function $SignalWait(task) {
  this.task = task;
  this.timer = null;
}
$SignalWait.prototype = $NoProto;

function $signalKeepAlive() {
  if ($signalKeep !== null || $signalWaits.length === 0) return;
  $signalKeep = $setTimeout(() => {
    $signalKeep = null;
    $signalKeepAlive();
  }, 2147483647);
}

// `sig <= signals.next()`, and `signals.next(timeout_ms: ms)` (S1-12): the
// oldest event that nobody has read, or the next one to come; `null` once
// `signals.stop()` has run; `IoError("timed out")` when no event comes
// within `ms`, and a later one is kept for the next call.
function $signalsNext(ms) {
  $grant($capSignals, "signals");
  const t = $current;
  if ($signalsStopped) {
    t.input = null;
    return $YIELD;
  }
  if ($signalQueue.length > 0) {
    t.input = $signalShift();
    return $YIELD;
  }
  const w = new $SignalWait(t);
  $signalWaits[$signalWaits.length] = w;
  // An event-loop wait: the scheduler goes back to node's loop, whose
  // listener call ends it, rather than block until a deadline.
  $hostStart(t, true);
  $signalKeepAlive();
  if (ms !== undefined) w.timer = $timeoutArm($readDeadline(ms), () => $signalWaitEnd(w, $ioTimedOut()));
  // S1-13: a stop ends the wait.
  t.onCancel = $signalCancel;
  t.cancelOn = w;
  return $PARK;
}

// The wait `w` ends with `value`: an event, `null` or an `IoError`.
function $signalWaitEnd(w, value) {
  const t = w.task;
  if (t === null) return;
  w.task = null;
  $timeoutStop(w.timer);
  w.timer = null;
  let at = 0;
  while (at < $signalWaits.length && $signalWaits[at] !== w) at++;
  for (let i = at + 1; i < $signalWaits.length; i++) $signalWaits[i - 1] = $signalWaits[i];
  if (at < $signalWaits.length) $signalWaits.length -= 1;
  if ($signalWaits.length === 0 && $signalKeep !== null) {
    $clearTimeout($signalKeep);
    $signalKeep = null;
  }
  $hostEnd(t, true);
  t.input = value;
  $hostWake(t);
}

// S1-13: a task asked to stop while it waits for a signal wakes now.
function $signalCancel(t, w) {
  $signalWaitEnd(w, null);
}

// `signals.capture("quit")`, as native's `lsc_signals_capture_quit`: from
// here on SIGQUIT is the event "quit", through a listener as the others
// have. Nothing changes once the events have stopped, or when it listens
// already. Until it is called, SIGQUIT keeps what node gives it: the
// default, or a secret read's or a `terminal:` child's listener.
function $signalsCaptureQuit() {
  $grant($capSignals, "signals");
  if ($signalsStopped || $signalListeners[3] !== null) return null;
  // While a `terminal:` child lives, SIGQUIT is the child's, as native
  // ignores it then (jsgen-runtime-proc.js, `$procTerminalCount`).
  const f = () => {
    if ($procTerminalCount > 0) return;
    $signalCame("quit");
  };
  try {
    $apply($processOnFn, $process, [$signalHosts[3], f]);
    $signalListeners[3] = f;
  } catch (e) {
    // No listener: SIGQUIT keeps what it had.
    return null;
  }
  // Then a secret read's listener (`$secretOnSignal`) goes: the capture
  // takes SIGQUIT, as native's handler replaces the read's. The capture
  // listens first, so SIGQUIT never has no listener meanwhile.
  if ($secretQuit) {
    $secretUnlistenOne("SIGQUIT");
    $secretQuit = false;
  }
  return null;
}

// `signals.stop()`: every wait and every later `signals.next()` gives
// `null`; the events nobody read are dropped; the capture's listeners go,
// so the default actions come back where nothing else listens: a secret
// read's own listeners stay (one for SIGQUIT goes in first, below), and
// while a `terminal:` child lives its listeners ignore SIGINT and SIGQUIT
// (jsgen-runtime-proc.js).
function $signalsStop() {
  $grant($capSignals, "signals");
  if ($signalsStopped) return null;
  $signalsStopped = true;
  $signalQueue.length = 0;
  // A secret read that began while the capture held SIGQUIT has no
  // listener for it: it gets one before the capture's goes, so SIGQUIT
  // never has none meanwhile, as native's `signalStop` hands it over. A
  // `terminal:` child's ignore defers it to the child's end
  // (jsgen-runtime-proc.js, `$procTerminalLeave`).
  if ($secretActive !== null && !$secretQuit && $signalListeners[3] !== null && $procTerminalCount === 0) {
    try {
      $apply($processOnFn, $process, ["SIGQUIT", $secretOnSignal]);
      $secretQuit = true;
    } catch (e) {
      // No listener: the read keeps what node gives.
    }
  }
  for (let i = 0; i < 4; i++) {
    const f = $signalListeners[i];
    if (f === null) continue;
    $signalListeners[i] = null;
    try {
      $apply($processRemoveListenerFn, $process, [$signalHosts[i], f]);
    } catch (e) {
      // Gone already.
    }
  }
  while ($signalWaits.length > 0) $signalWaitEnd($signalWaits[0], null);
  return null;
}

// ---------------------------------------------------------------------
// The program's timeout (jsgen-runtime-timers.js holds the timer list).
// ---------------------------------------------------------------------

// The run queue is empty inside a slice (`$runSlice`, program builds only).
// `true` when a timer woke a task and the slice goes on.
function $hostIdle() {
  if ($scrubLive) $scrubArmRetry();
  if ($timerHead === null) return false;
  const drained = typeof $stdoutLengthGetter !== "function" || $apply($stdoutLengthGetter, $stdout, []) === 0;
  if ($loopPending === 0 && drained) {
    for (;;) {
      const wait = $timerHead.deadline - $now();
      if (wait > 0) {
        // While a signal has a listener (and node can take a turn), the
        // wait is cut into slices of at most `$signalSliceMs`, a turn of
        // node's loop between them, so a signal is heard within a slice of
        // its coming, not at the sleep's end: a service in a 30 s sleep
        // stops on SIGTERM as native does, well inside systemd's stop
        // timeout. Its cost: 10 wakeups a second
        // while such a program sleeps; a program with no listener keeps
        // the one wait.
        const turns = $setImmediate !== undefined && $signalListened() && !$nodeTurnsBroken();
        if (turns) {
          // One chain of sliced waits at a time: a slice entered from
          // elsewhere (a node timer armed while I/O was pending, which
          // fires at its deadline) while a chain's immediate waits leaves
          // the wait to that chain, and that timer goes, so no second
          // chain doubles the wait between polls.
          if ($afterWaitDue) return false;
          $timerDisarm();
        }
        $apply($atomicsWait, $Atomics, [$sleepCell, 0, 0, turns && wait > $signalSliceMs ? $signalSliceMs : wait]);
        // A signal that came during the wait sits in node's own queue,
        // which only a turn of the event loop reads. Going on at once,
        // a program whose sleep ends `main` ended with status 0 and never
        // heard it: a held line went out by the normal exit, not the
        // signal's release, and the program did not end by the signal.
        // (A task waiting in `signals.next()`
        // keeps the scheduler on node's loop, not in this wait.) So, while a
        // signal has a listener and node's dispatch can run (not under a
        // host that broke it, `$nodeTurnsBroken`, where the blocking wait
        // stays as it was), the slice ends here and goes on only after
        // node's next poll (`$afterWaitTurn`), which hands node's
        // listeners every signal that came first.
        if (turns) {
          $afterWaitDue = true;
          $setImmediate($afterWaitTurn);
          return false;
        }
      }
      $fireTimers();
      if ($qHead !== null) return true;
    }
  }
  const deadline = $timerHead.deadline;
  if (deadline < $timerArmedAt) {
    // One timeout at a time: a later one armed before goes.
    $timerDisarm();
    $timerArmedAt = deadline;
    let wait = deadline - $now();
    wait = wait < 1 ? 1 : wait > 2147483647 ? 2147483647 : wait;
    $timerArmed = $setTimeout($timerCallback, wait);
  }
  return false;
}

// The longest blocking wait while a signal has a listener (`$hostIdle`).
const $signalSliceMs = 100;
// A sliced wait's `$afterWaitTurn` is queued and its `$afterWaitPoll`
// has not run yet.
let $afterWaitDue = false;

// Whether any of the four signals the runtime takes has a listener on
// `process`: the program's `signals`, the scrub's (and one retiring), a
// secret read's restoration, or a host's own.
function $signalListened() {
  try {
    for (let i = 0; i < 4; i++) if ($apply($processListenerCountFn, $process, [$signalHosts[i]]) > 0) return true;
  } catch (e) {
    // No count: as if none listened, the blocking wait's old way.
  }
  return false;
}

// After a blocking wait that a signal may have cut into. Node reads a
// waiting signal only in a poll, and the turn's check phase, where an
// immediate runs, comes right after its poll: a wait that began inside an
// I/O callback (a task woken by `$hostWake` from `fs.read` or a scrub
// write's callback) ran within that poll, so an immediate set then runs
// with no poll after the wait (a review found it). An immediate
// set from a running immediate waits for the next turn, whose poll comes
// first, so the slice goes on from a second one (`$afterWaitPoll`).
function $afterWaitTurn() {
  if ($dead) return;
  $setImmediate($afterWaitPoll);
}

// The slice after the poll that followed a blocking wait: node has run the
// listeners for every signal that came during the wait.
function $afterWaitPoll() {
  $afterWaitDue = false;
  if ($dead || $inSlice) return;
  $slice();
}

function $timerCallback() {
  $timerArmed = null;
  $timerArmedAt = Infinity;
  if ($dead || $inSlice) return;
  $slice();
}

// ---------------------------------------------------------------------
// Streams: `stdio.input`, `stdio.output` and (S2-06) `stdio.error` (native's
// `lsc_stdio_stream`).
// A handle is a frozen object with a `null` prototype and no own property,
// stamped with its private state, as a channel is. Each descriptor has one
// handle, as native's retained singletons.
// ---------------------------------------------------------------------

class $StreamStamp extends $Stamp {
  #s;
  constructor(o, s) {
    super(o);
    this.#s = s;
  }
  static state(h) {
    return h.#s;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #s in h;
  }
}

const $streamOf = $StreamStamp.state;
const $isStream = $StreamStamp.is;

function $StreamState(fd) {
  this.sFd = fd;
  this.sClosed = false;
  // `true` once `now s.closeWrite()` half-closed the socket: each write
  // then gives a `ClosedError`, as native's (`$streamCloseWrite`).
  this.sWriteClosed = false;
  // Reads started on this stream and not yet called back.
  this.sReads = 0;
  // A socket's state (J2 slice C3, jsgen-runtime-net.js), with `sFd` -1;
  // `null` for a descriptor.
  this.sSock = null;
  // A descriptor's read that timed out while its host read still runs,
  // and what such reads brought that no read has taken
  // yet: the bytes from `sLateAt` on, then the end or a failure.
  this.sOrphan = null;
  this.sLate = null;
  this.sLateAt = 0;
  this.sLateEnd = false;
  this.sLateFailed = false;
  // That failure's host error, for its message.
  this.sLateError = null;
  // How many of a descriptor's writes timed out while their host write
  // still runs, and the writes that wait for those host
  // writes to end, first to last, so that no byte lands before theirs.
  this.sWriteOrphans = 0;
  this.sWaitHead = null;
  this.sWaitTail = null;
}
$StreamState.prototype = $NoProto;

let $stdinHandle = null;
let $stdoutHandle = null;
let $stderrHandle = null;

function $stdioStream(fd) {
  $grantStdio(fd);
  if (fd === 0) {
    if ($stdinHandle === null) $stdinHandle = $handle($StreamStamp, new $StreamState(0));
    return $stdinHandle;
  }
  if (fd === 2) {
    if ($stderrHandle === null) $stderrHandle = $handle($StreamStamp, new $StreamState(2));
    return $stderrHandle;
  }
  if ($stdoutHandle === null) $stdoutHandle = $handle($StreamStamp, new $StreamState(1));
  return $stdoutHandle;
}

// Whether a standard Stream's descriptor was closed through another
// handle of it: none is, as each descriptor has one handle, but `print`
// and the logs close nothing either.
function $stdioClosed(fd) {
  return (fd === 0 && $stdinClosed) || (fd === 1 && $stdoutClosed) || (fd === 2 && $stderrClosed);
}

// A read's pending state: the task, and the buffer the host fills. `rWant`
// is the task's `max`, less than `rSize` when the task took over a
// timed-out read's host read; `rTimer` is its `timeout_ms:` timer, or null.
function $ReadOp(task, state, fd, buffer, size) {
  this.task = task;
  this.rState = state;
  this.rFd = fd;
  this.rBuf = buffer;
  this.rSize = size;
  this.rWant = size;
  this.rTimer = null;
  this.rReader = false;
}
$ReadOp.prototype = $NoProto;

// `s.read(max: n)` (native's `lsc_stream_read`): at most 65,536 bytes; a
// negative `n` is an `IoError`; 0 gives empty `Bytes` at once; the end of
// input gives `null`. The host fills a fresh buffer through a `DataView`,
// and the value is a copy of the bytes it read. With `timeout_ms: ms`
// (native's `lsc_stream_read_timeout`; `undefined` without
// it), no byte, end or failure within `ms` gives `IoError("timed out")`.
// Node cannot stop a host read: it goes on with no task (`sOrphan`), and
// the next read waits for it or takes what it brought (`sLate`), so no
// byte is lost or reordered.
function $streamRead(h, max, ms) {
  const t = $current;
  const s = $streamOf(h);
  const n = typeof max === "bigint" ? (max < 0n ? -1 : max > 65536n ? 65536 : $Number(max)) : max > 65536 ? 65536 : max;
  if (n < 0 || s.sClosed || $stdioClosed(s.sFd)) {
    t.input = $ioError();
    return $YIELD;
  }
  if (n === 0) {
    t.input = $bytesMake($bytesBuffer(0, 0), 0);
    return $YIELD;
  }
  const deadline = ms === undefined ? null : $readDeadline(ms);
  if (s.sSock !== null) return $sockRead(t, s, n, deadline);
  // Scrub-on-write: a read of standard input releases both held lines, so
  // a prompt shows.
  // A read that will wait releases with its deadline; one answered at
  // once (input or its end already here) with none.
  // The drain honors earlier `within` timers whose stop reaches the
  // reader: through its owners or through inner links
  // (`$scrubDrainUntil`). With the
  // switch off (`$scrubLive`), neither the drain limit nor the reader's
  // count is reckoned: no timer or owner walk.
  if ($scrubLive && s.sFd === 0) {
    const answered = s.sLate !== null || s.sLateEnd || s.sLateFailed;
    $scrubReleaseNow(0, answered ? null : $scrubDrainUntil(t, deadline));
  }
  if (s.sLate !== null || s.sLateEnd || s.sLateFailed) {
    t.input = $lateTake(s, n);
    return $YIELD;
  }
  let op = s.sOrphan;
  if (op !== null) {
    s.sOrphan = null;
    op.task = t;
    op.rWant = n;
    $hostStart(t, true);
  } else {
    op = new $ReadOp(t, s, s.sFd, new $ArrayBufferCtor(n), n);
    $hostStart(t, true);
    if (!$readStart(op)) {
      $hostEnd(t, true);
      t.input = $ioError();
      return $YIELD;
    }
    s.sReads += 1;
  }
  if (deadline !== null) op.rTimer = $timeoutArm(deadline, () => $readTimedOut(op));
  // While a task waits on standard input, a write's held line goes out at
  // once (`$scrubTake`).
  if ($scrubLive && s.sFd === 0) $scrubReaderStart(op);
  t.onCancel = $readCancel;
  t.cancelOn = op;
  return $PARK;
}

// Scrub-on-write's count of the tasks waiting on standard input
// (`$scrubReaders`, which counts a secret read's too): a read's task counts
// from its park to its wake.
function $scrubReaderStart(op) {
  if (!$scrubOn() || op.rReader === true) return;
  op.rReader = true;
  $scrubReaders += 1;
}

function $scrubReaderEnd(op) {
  if (op.rReader !== true) return;
  op.rReader = false;
  $scrubReaders -= 1;
}

// S1-13: a read whose task was asked to stop ends as at its deadline: the
// host read goes on with no task, and the next read takes what it brings.
function $readCancel(t, op) {
  $timeoutStop(op.rTimer);
  $readTimedOut(op);
}

function $readStart(op) {
  try {
    $fsRead(op.rFd, new $ioDataView(op.rBuf), 0, op.rSize, null, (err, count) => $readDone(op, err, count));
    return true;
  } catch (e) {
    return false;
  }
}

// An error's own `code`, read without a getter.
function $errorCode(e) {
  if (e === null || typeof e !== "object") return undefined;
  const d = $getOwnPropertyDescriptor(e, "code");
  return d !== undefined && $hasOwn(d, "value") ? d.value : undefined;
}

// The host's callback. It never throws. A descriptor in non-blocking mode
// has no data yet (`EAGAIN`): the read goes again after 5 ms, unless it
// timed out with no task, which then needs nothing more. A timed-out
// read's bytes, end or failure wait in `sLate` for the next read.
function $readDone(op, err, count) {
  if ($dead) return;
  const t = op.task;
  if (err !== null && err !== undefined) {
    if ($errorCode(err) === "EAGAIN") {
      if (t === null) {
        $readDrop(op);
        return;
      }
      try {
        $setTimeout(() => {
          if ($dead) return;
          if (op.task === null) $readDrop(op);
          else if (!$readStart(op)) $readFailed(op);
        }, 5);
        return;
      } catch (e) {
        // No timer: the read fails below.
      }
    }
    $readFailed(op, err);
    return;
  }
  const s = op.rState;
  s.sReads -= 1;
  const got = typeof count !== "number" || count <= 0 ? 0 : count > op.rSize ? op.rSize : count;
  if (t === null) {
    if (s.sOrphan === op) s.sOrphan = null;
    if (got === 0) s.sLateEnd = true;
    else $lateAdd(s, new $Uint8ArrayCtor(op.rBuf, 0, got));
    return;
  }
  $timeoutStop(op.rTimer);
  $hostEnd(t, true);
  $scrubReaderEnd(op);
  if (got === 0) t.input = null;
  else {
    const give = got > op.rWant ? op.rWant : got;
    t.input = $bytesFromU8(new $Uint8ArrayCtor(op.rBuf), give);
    if (got > give) $lateAdd(s, new $Uint8ArrayCtor(op.rBuf, give, got - give));
  }
  $hostWake(t);
}

// `err`, the host error, names the failure; `undefined` when there is none.
function $readFailed(op, err) {
  const t = op.task;
  const s = op.rState;
  s.sReads -= 1;
  if (t === null) {
    if (s.sOrphan === op) s.sOrphan = null;
    s.sLateFailed = true;
    s.sLateError = err;
    return;
  }
  $timeoutStop(op.rTimer);
  $hostEnd(t, true);
  $scrubReaderEnd(op);
  t.input = $ioErrorOf(err);
  $hostWake(t);
}

// A timed-out read whose host read found nothing (`EAGAIN`) ends there.
function $readDrop(op) {
  const s = op.rState;
  s.sReads -= 1;
  if (s.sOrphan === op) s.sOrphan = null;
}

// `timeout_ms:` of a descriptor's read ran out: its task gets "timed out",
// and its host read goes on with no task.
function $readTimedOut(op) {
  const t = op.task;
  if (t === null) return;
  op.task = null;
  op.rTimer = null;
  $scrubReaderEnd(op);
  op.rState.sOrphan = op;
  $hostEnd(t, true);
  t.input = $ioTimedOut();
  $hostWake(t);
}

// Appends bytes that a timed-out read brought to what the next read takes.
function $lateAdd(s, u8) {
  const old = s.sLate;
  if (old === null) {
    s.sLate = u8;
    s.sLateAt = 0;
    return;
  }
  const rest = $byteLength(old) - s.sLateAt;
  const more = $byteLength(u8);
  const out = new $Uint8ArrayCtor(rest + more);
  for (let i = 0; i < rest; i++) out[i] = old[s.sLateAt + i];
  for (let i = 0; i < more; i++) out[rest + i] = u8[i];
  s.sLate = out;
  s.sLateAt = 0;
}

// What timed-out reads brought, for the next read: up to `max` bytes,
// then their end or their failure, once.
function $lateTake(s, max) {
  const chunk = s.sLate;
  if (chunk === null) {
    if (s.sLateEnd) {
      s.sLateEnd = false;
      return null;
    }
    s.sLateFailed = false;
    const err = s.sLateError;
    s.sLateError = null;
    return $ioErrorOf(err);
  }
  const len = $byteLength(chunk);
  const n = len - s.sLateAt < max ? len - s.sLateAt : max;
  const buf = $bytesBuffer(n, n);
  const to = buf.u8;
  for (let i = 0; i < n; i++) to[i] = chunk[s.sLateAt + i];
  s.sLateAt += n;
  if (s.sLateAt >= len) {
    s.sLate = null;
    s.sLateAt = 0;
  }
  return $bytesMake(buf, n);
}

function* $streamReadTask(h, max, ms) {
  return yield $streamRead(h, max, ms);
}

// A write's pending state: the task, the stream, its descriptor, and the
// bytes still to write. `wTimer` is its `timeout_ms:` timer, or null;
// `wWaiting` says that it waits behind a timed-out write, and `wNext` is
// the write that waits after it. `wSome`: a Writer's write
// (`$streamWriteSome`), which gives its count; `wStop`: its task was asked
// to stop while its host write ran, so that host write is its last.
function $WriteOp(task, stream, fd, view, offset, length) {
  this.task = task;
  this.wStream = stream;
  this.wFd = fd;
  this.wView = view;
  this.wAt = offset;
  this.wEnd = offset + length;
  this.wTimer = null;
  this.wWaiting = false;
  this.wNext = null;
  this.wSome = false;
  this.wStop = false;
}
$WriteOp.prototype = $NoProto;

// Each write and each retry first checks that the stream is still open: a
// closed stream's descriptor number may already name a file that an `fs`
// operation opened since.
function $writeStart(op) {
  if (op.wStream.sClosed || $stdioClosed(op.wFd)) return false;
  try {
    $fsWrite(op.wFd, op.wView, op.wAt, op.wEnd - op.wAt, null, (err, written) => $writeDone(op, err, written));
    return true;
  } catch (e) {
    return false;
  }
}

// The host's callback. A short write goes on from where it stopped; a full
// non-blocking pipe (`EAGAIN`) waits 1 ms and goes again, as native polls.
// Any other error, `EPIPE` included, is an `IoError`. A write that timed
// out has no task: its host write has ended, it writes no more, as
// native's stops at the deadline, and the writes behind it start.
function $writeDone(op, err, written) {
  if ($dead) return;
  const t = op.task;
  if (t === null) {
    const s = op.wStream;
    s.sWriteOrphans -= 1;
    $writeWaitRun(s);
    return;
  }
  if (op.wStop) {
    // S1-13: a Writer's write whose task was asked to stop: what this
    // host write wrote counts, and it writes no more.
    if ((err === null || err === undefined) && typeof written === "number" && written > 0) op.wAt += written;
    $hostEnd(t, true);
    t.input = $BigInt(op.wAt);
    $hostWake(t);
    return;
  }
  let failed = false;
  let error = null;
  if (err !== null && err !== undefined) {
    if ($errorCode(err) === "EAGAIN") {
      $blockMs(1);
      if ($writeStart(op)) return;
    }
    failed = true;
    error = err;
  } else if (typeof written !== "number" || written <= 0) {
    failed = true;
  } else {
    op.wAt += written;
    if (op.wAt < op.wEnd) {
      if ($writeStart(op)) return;
      failed = true;
    }
  }
  $timeoutStop(op.wTimer);
  $hostEnd(t, true);
  if (failed) $stdioStreamFailed(op.wStream, $errorCode(error) === "EPIPE", $osErrorMessage(error));
  t.input = failed ? $ioErrorOf(error) : op.wSome ? $BigInt(op.wAt) : null;
  $hostWake(t);
}

// `timeout_ms:` of a descriptor's write ran out: its task
// gets "timed out". A write that still waits behind another wrote nothing
// and never starts; one whose host write runs goes on with no task until
// that host write ends.
function $writeTimedOut(op) {
  const t = op.task;
  if (t === null) return;
  op.task = null;
  op.wTimer = null;
  if (!op.wWaiting) op.wStream.sWriteOrphans += 1;
  $hostEnd(t, true);
  $stdioStreamFailed(op.wStream, false, "timed out");
  t.input = $ioTimedOut();
  $hostWake(t);
}

// Starts the writes that wait behind timed-out writes, first to last, once
// no timed-out write's host write runs; on a closed stream each fails at
// once, as native's close fails its pending writes. A write that timed out
// while it waited is dropped.
function $writeWaitRun(s) {
  if (s.sWriteOrphans > 0 && !s.sClosed) return;
  const inside = $inSlice;
  $inSlice = true;
  let woke = false;
  while (s.sWaitHead !== null) {
    const op = s.sWaitHead;
    s.sWaitHead = op.wNext;
    if (s.sWaitHead === null) s.sWaitTail = null;
    op.wNext = null;
    op.wWaiting = false;
    const t = op.task;
    if (t === null || $writeStart(op)) continue;
    $timeoutStop(op.wTimer);
    $hostEnd(t, true);
    $stdioStreamFailed(s, false, "I/O failed");
    t.input = $ioError();
    $enqueue(t);
    woke = true;
  }
  $inSlice = inside;
  if (!inside && woke && !$dead) $slice();
}

// `s.write(bytes)` (native's `lsc_stream_write`): every byte, or an
// `IoError`. The task parks until the captured `fs.write` has written a
// copy of the bytes, on any descriptor, standard output included; with
// scrub-on-write's switch on, a write of 1 or 2 takes the scrub's route
// instead (`$scrubStreamWrite`), where a stopped or timed-out write's
// released bytes still go out whole. With
// `timeout_ms: ms` (native's `lsc_stream_write_timeout`;
// `undefined` without it), a write not done within `ms` gives
// `IoError("timed out")`. Node cannot stop a host write: the one that runs
// at the deadline ends with no task and writes no more, and later writes
// on the stream wait for it, so their bytes never land before its bytes.
function $streamWrite(h, w, ms) {
  return $streamWriteOf(h, w, ms, false);
}

// The hidden `stream` module's `writeSome(s, bytes)`
// (compiler/lsc/carried/stream_writer.lsc),
// as native's: `s.write(bytes)`, giving how many of the bytes went out: all
// of them, or, for a write that its task's stop ended, those written before
// the stop, so that the Writer keeps the rest (with scrub-on-write's switch
// on, a write of 1 or 2 counts every byte the scrub took, which still go
// out: `$scrubOpCancel`). A write that waits behind a
// timed-out one wrote none. A host write that runs at the stop ends first,
// and its bytes count: one write of a non-blocking descriptor, which ends at
// once, a file's, or a terminal's. A socket's bytes are all queued, and
// node sends them before any later write (`$sockWrite`), so all count.
// The count is an `int`, a `bigint` as every `int` is: `int | IoError`'s
// test tells the two apart by `typeof`, so a `number` would be the error.
function $streamWriteSome(h, w) {
  return $streamWriteOf(h, w, undefined, true);
}

function $streamWriteOf(h, w, ms, some) {
  const t = $current;
  const s = $streamOf(h);
  t.input = null;
  if (s.sClosed || $stdioClosed(s.sFd)) {
    t.input = $ioError();
    return $YIELD;
  }
  if (s.sWriteClosed) {
    t.input = $ioErrorMake("the stream's write half is closed", "closed");
    return $YIELD;
  }
  const rec = $bytesRecord(w);
  const n = rec.len;
  const deadline = ms === undefined ? null : $readDeadline(ms);
  // An empty write of 1 or 2 with the scrub on is the Stream's flush: its
  // held partial line goes out, behind the queued writes (native's
  // `streamWrite` of length 0, `releasePaying`).
  if (n === 0 && s.sSock === null && $scrubLive && $scrubTakes(s.sFd)) {
    $scrubWatchBegin(t, $scrubSlot(s.sFd));
    return $scrubStreamWrite(t, s, new $Uint8ArrayCtor(0), 0, some, deadline);
  }
  if (n === 0) {
    if (some) t.input = 0n;
    return $YIELD;
  }
  if (s.sSock !== null) return $sockWrite(t, s, rec, deadline, some);
  const buffer = new $ArrayBufferCtor(n);
  const u8 = new $Uint8ArrayCtor(buffer);
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  // Scrub-on-write: a write of standard output or error that the scrub
  // takes goes through its choke point, once its queue is under the bound,
  // and what it releases through the descriptor's ordered writer, by
  // direct writes that queue on EAGAIN (on a terminal, through node's
  // `fs.write`, as on main), with its deadline and its cancellation
  // (`$scrubStreamWrite`): never a raw write past the scrub.
  // `$scrubLive` is the switch read once at load: with it off, no call more.
  if ($scrubLive && $scrubTakes(s.sFd)) return $scrubStreamWrite(t, s, u8, n, some, deadline);
  const op = new $WriteOp(t, s, s.sFd, new $ioDataView(buffer), 0, n);
  op.wSome = some;
  $hostStart(t, true);
  if (s.sWriteOrphans > 0) {
    op.wWaiting = true;
    if (s.sWaitTail === null) s.sWaitHead = op;
    else s.sWaitTail.wNext = op;
    s.sWaitTail = op;
  } else if (!$writeStart(op)) {
    $hostEnd(t, true);
    $stdioStreamFailed(s, false, "I/O failed");
    t.input = $ioError();
    return $YIELD;
  }
  if (deadline !== null) op.wTimer = $timeoutArm(deadline, () => $writeTimedOut(op));
  t.onCancel = some ? $writeSomeCancel : $writeCancel;
  t.cancelOn = op;
  return $PARK;
}

// S1-13: a write whose task was asked to stop ends as at its deadline.
function $writeCancel(t, op) {
  $timeoutStop(op.wTimer);
  $writeTimedOut(op);
}

// S1-13: a Writer's write whose task was asked to stop. One that waits
// behind a timed-out write wrote none, and is dropped when its turn comes;
// one whose host write runs ends when that host write does (`$writeDone`).
function $writeSomeCancel(t, op) {
  if (op.task === null) return;
  if (!op.wWaiting) {
    op.wStop = true;
    return;
  }
  op.task = null;
  $hostEnd(t, true);
  t.input = 0n;
  $hostWake(t);
}

function* $streamWriteTask(h, w, ms) {
  return yield $streamWrite(h, w, ms);
}

// `now s.close()` (native's `io_close_locked`): later reads and writes on
// the stream give an `IoError`, and the descriptor is closed, as native
// closes it (and its saved copy). So the reader of standard output sees
// its end once the writes the descriptor accepted have gone out (with the
// switch on, its queue, `$scrubAfterQueue`; at once with nothing queued),
// and a later `print` writes to a closed descriptor 1 and is lost, as on
// native. A second close does nothing. While a read is
// pending on standard input its descriptor stays open, since node's thread
// pool may still be reading it (deviation 4). Writes that wait behind a
// timed-out write fail at once.
function $streamClose(h) {
  const s = $streamOf(h);
  if (s.sClosed) return;
  s.sClosed = true;
  if (s.sSock !== null) {
    $sockClose(s);
    return;
  }
  // Scrub-on-write: a held line of standard output or error goes out
  // before its descriptor closes, and the descriptor stays
  // open until every write it accepted has gone out or failed (recorded):
  // new writes are refused from now on (`sClosed`, `$scrubRetiring`).
  if ((s.sFd === 1 || s.sFd === 2) && $scrubLive) {
    $scrubReleaseNow(s.sFd);
    $scrubRetiring[$scrubSlot(s.sFd)] = true;
    if ($scrubQueued(s.sFd)) {
      $scrubAfterQueue($scrubSlot(s.sFd), () => $streamCloseNow(s));
      return;
    }
  }
  $streamCloseNow(s);
}

// `now s.closeWrite()`, native's shutdown(SHUT_WR) (runtime/streams.lsc,
// `streamCloseWrite`): node's `socket.end()`, which sends what is queued
// and then the end, so the peer reads the end while this side still reads
// its reply (every socket is half-open, jsgen-runtime-net.js). `null`, or
// a `ClosedError`: for a closed stream, and for one with no write half to
// close (a standard stream, a file's, a child's one-way pipe), as native's
// ENOTSOCK is. A second call does nothing.
function $streamCloseWrite(h) {
  const s = $streamOf(h);
  if (s.sClosed || $stdioClosed(s.sFd)) return $ioErrorMake("the stream is closed", "closed");
  if (s.sSock === null) {
    return $ioErrorMake("the stream has no write half to close: it is no socket", "closed");
  }
  if (s.sWriteClosed) return null;
  const failed = $sockCloseWrite(s);
  if (failed === null) s.sWriteClosed = true;
  return failed;
}

// The rest of `$streamClose`, once nothing is queued.
function $streamCloseNow(s) {
  if (s.sFd === 0) $stdinClosed = true;
  if (s.sFd === 1) $stdoutClosed = true;
  if (s.sFd === 2) $stderrClosed = true;
  if (s.sWaitHead !== null) $writeWaitRun(s);
  if (s.sFd === 0 && s.sReads > 0) return;
  try {
    $fsCloseSync(s.sFd);
  } catch (e) {
    // Already closed: native ignores `close`'s result too.
  }
}


// ---------------------------------------------------------------------
// Terminals (S1-15): `s.isTerminal()` and `stdio.readSecret(prompt)`, as
// native's runtime/capabilities.lsc has them.
// ---------------------------------------------------------------------

// `s.isTerminal()`: whether the Stream's descriptor is a terminal. A
// socket, a child's pipe (`sFd` -1) and a closed Stream are not.
function $streamIsTerminal(h) {
  const s = $streamOf(h);
  if (s.sClosed || s.sSock !== null || s.sFd < 0) return false;
  if ($stdioClosed(s.sFd)) return false;
  try {
    return $ttyIsatty(s.sFd) === true;
  } catch (e) {
    return false;
  }
}

// The longest secret, in bytes, and how a secret's line ended: native's
// `secretLimit` and `lineDone` to `lineFailed`.
const $secretLimit = 16384;
const $lineDone = 0;
const $lineEnd = 1;
const $lineInterrupt = 2;
const $lineQuit = 3;
const $lineFailed = 5;

// The read that holds the terminal in raw mode, if any: the abort path
// (`$dieWith`) puts the terminal back before its SIGKILL, which node's own
// reset at exit does not see. One read at a time, as native's
// `secretBusy`: another one meanwhile is an error at once, with no prompt
// and nothing read, since it would read the same bytes.
let $secretActive = null;

// SIGHUP and SIGQUIT from outside while a read has raw mode on. Node puts
// the terminal back itself for SIGINT and SIGTERM (its handler at exit),
// not for these two, so each gets a listener while the read waits, as
// native's `secretSignal`, and only when it has none: a `terminal:`
// child's ignore, or `signals.capture("quit")`'s listener, stays as it is.
// The listener puts the terminal back, goes (so node's default action is
// back, or the capture's listener, which `$signalsCaptureQuit` removes
// this one for), and sends the signal again, which ends the program as it
// would have unless the program captures it. `signals.stop()` adds it
// again for a read that began under the capture.
const $processListenerCountFn = process.listenerCount;
const $processRemoveListenerFn = process.removeListener;
let $secretHup = false;
let $secretQuit = false;
// With scrub-on-write's switch on, SIGINT and SIGTERM too: the scrub's
// listeners come and go with held output, and once the last JS listener
// for a signal goes, node puts back the plain default action, not its own
// terminal reset, so the read restores the terminal itself.
let $secretInt = false;
let $secretTerm = false;

function $secretOnSignal(name) {
  if ($secretActive !== null) $secretRestore($secretActive);
  else $secretUnlisten();
  try {
    $apply($processKillFn, $process, [$pid, name]);
  } catch (e) {
    // It cannot be sent again: the program lives on, its terminal back.
  }
}

function $secretListenOne(name) {
  try {
    // Scrub-on-write's listener (`$scrubListensFor`) is not another's: it
    // comes and goes with the held output, and the terminal must be put
    // back whatever it does.
    const others = $apply($processListenerCountFn, $process, [name]) - ($scrubListensFor(name) ? 1 : 0);
    if (others !== 0) return false;
    $apply($processOnFn, $process, [name, $secretOnSignal]);
    return true;
  } catch (e) {
    return false;
  }
}

function $secretUnlistenOne(name) {
  try {
    $apply($processRemoveListenerFn, $process, [name, $secretOnSignal]);
  } catch (e) {
    // Gone already.
  }
}

function $secretListen() {
  $secretHup = $secretListenOne("SIGHUP");
  $secretQuit = $secretListenOne("SIGQUIT");
  if ($scrubOn()) {
    $secretInt = $secretListenOne("SIGINT");
    $secretTerm = $secretListenOne("SIGTERM");
  }
}

function $secretUnlisten() {
  if ($secretHup) $secretUnlistenOne("SIGHUP");
  if ($secretQuit) $secretUnlistenOne("SIGQUIT");
  if ($secretInt) $secretUnlistenOne("SIGINT");
  if ($secretTerm) $secretUnlistenOne("SIGTERM");
  $secretHup = false;
  $secretQuit = false;
  $secretInt = false;
  $secretTerm = false;
}

// One secret read: its task, the `tty.ReadStream` whose raw mode turns
// echo, canonical input and signals off, the line so far, and a one-byte
// buffer for the host read.
function $SecretOp(task, tty) {
  this.task = task;
  this.tty = tty;
  this.sReader = false;
  this.line = new $Uint8ArrayCtor($secretLimit);
  this.count = 0;
  this.over = false;
  this.literal = false;
  this.key = new $ArrayBufferCtor(1);
  this.keyByte = new $Uint8ArrayCtor(this.key);
}
$SecretOp.prototype = $NoProto;

// `text` on standard error once standard output drains, as `log.err`
// writes, with no newline added.
// With `release`, scrub-on-write's held lines, the prompt's included, go
// out after it.
function $secretWrite(text, release) {
  let once = false;
  const write = () => {
    if (once) return;
    once = true;
    $stderrWriteSync(text);
    if (release) $scrubReleaseNow(0);
  };
  try {
    $afterStdout(write);
  } catch (e) {
    write();
  }
}

// Raw mode off and the stream closed: the terminal's settings as they
// were. libuv saved them when raw mode went on, and restores them here.
function $secretRestore(op) {
  if ($secretActive === op) {
    $secretActive = null;
    $secretUnlisten();
  }
  try {
    $apply($ttySetRawMode, op.tty, [false]);
  } catch (e) {
    // The terminal is gone; nothing is left to restore.
  }
  try {
    $apply($ttyDestroy, op.tty, []);
  } catch (e) {
    // Already closed.
  }
}

// `x <= stdio.readSecret(prompt)` (S1-15), native's `lsc.read_secret`:
// the prompt on standard error, then one line from standard input with
// echo off, then a newline on standard error. Node has no termios call:
// a `tty.ReadStream` on descriptor 0 turns its raw mode on (echo,
// canonical input and signals off) and back off, and the line is read a
// byte at a time with `fs.read`, as native reads it, so no byte after the
// line's end is taken from a later `stdio.input` read. The same bytes edit
// the line as on native (`$secretKey`). Raw mode also turns `IXON` and
// `ICRNL` off, which native leaves on: ^S and ^Q are bytes of the secret
// here, and Return gives 13, which ends the line on both. S1-01: each
// failure's kind is set, as native sets it: "unsupported" for standard
// input that is not a terminal, "invalid" for a read while another runs,
// "other" for the rest.
function $readSecret(prompt) {
  $grant($capStdio, "stdio");
  const t = $current;
  if ($secretActive !== null) {
    t.input = $ioErrorMake("another secret read is in progress", "invalid");
    return $YIELD;
  }
  let terminal = false;
  if (!$stdinClosed) {
    try {
      terminal = $ttyIsatty(0) === true;
    } catch (e) {
      terminal = false;
    }
  }
  if (!terminal) {
    t.input = $ioErrorMake("standard input is not a terminal", "unsupported");
    return $YIELD;
  }
  let tty = null;
  try {
    tty = new $TtyReadStream(0);
    $apply($ttySetRawMode, tty, [true]);
  } catch (e) {
    if (tty !== null) $secretRestore({ __proto__: null, tty });
    t.input = $ioErrorMake("I/O failed");
    return $YIELD;
  }
  const op = new $SecretOp(t, tty);
  $secretActive = op;
  $secretListen();
  // Scrub-on-write: the held lines, the prompt's included, go out before
  // every secret read, prompt or not, as native's `readSecret` releases
  // them.
  if (prompt.length > 0) $secretWrite(prompt, true);
  else $scrubReleaseNow(0);
  $hostStart(t, true);
  if (!$secretStart(op)) {
    $hostEnd(t, true);
    t.input = $secretEnd(op, $lineFailed);
    return $YIELD;
  }
  // While it waits, each write releases its own held line at once, as
  // native counts it (`scrubReader`), until `$secretEnd`.
  if ($scrubOn()) {
    op.sReader = true;
    $scrubReaders += 1;
  }
  return $PARK;
}

// `task stdio.readSecret(prompt)`: the read is the child's one frame.
function* $readSecretTask(prompt) {
  return yield $readSecret(prompt);
}

function $secretStart(op) {
  try {
    $fsRead(0, new $ioDataView(op.key), 0, 1, null, (err, count) => $secretByte(op, err, count));
    return true;
  } catch (e) {
    return false;
  }
}

// The host's callback for one byte. Descriptor 0 is nonblocking (libuv's
// raw mode, or a `stdio.input` Stream): `EAGAIN` reads again after 5 ms.
function $secretByte(op, err, count) {
  if ($dead) return;
  if (err !== null && err !== undefined) {
    if ($errorCode(err) === "EAGAIN") {
      try {
        $setTimeout(() => {
          if ($dead) return;
          if (!$secretStart(op)) $secretWake(op, $lineFailed);
        }, 5);
        return;
      } catch (e) {
        // No timer: the read fails below.
      }
    }
    $secretWake(op, $lineFailed);
    return;
  }
  if (typeof count !== "number" || count <= 0) {
    $secretWake(op, op.count === 0 && !op.over ? $lineEnd : $lineDone);
    return;
  }
  const ended = $secretKey(op, op.keyByte[0]);
  if (ended >= 0) $secretWake(op, ended);
  else if (!$secretStart(op)) $secretWake(op, $lineFailed);
}

// One byte of the line, native's `secretLine`: how the line ended, or -1
// while it goes on.
function $secretKey(op, byte) {
  const line = op.line;
  if (op.literal) {
    op.literal = false;
  } else if (byte === 13 || byte === 10) {
    return $lineDone;
  } else if (byte === 4) {
    return op.count === 0 && !op.over ? $lineEnd : $lineDone;
  } else if (byte === 3) {
    return $lineInterrupt;
  } else if (byte === 28) {
    return $lineQuit;
  } else if (byte === 22) {
    op.literal = true;
    return -1;
  } else if (byte === 127 || byte === 8) {
    // A UTF-8 sequence's later bytes are 10xxxxxx.
    while (op.count > 0) {
      op.count -= 1;
      if ((line[op.count] & 0xc0) !== 0x80) break;
    }
    return -1;
  } else if (byte === 21) {
    op.count = 0;
    op.over = false;
    return -1;
  } else if (byte === 23) {
    while (op.count > 0 && line[op.count - 1] === 32) op.count -= 1;
    while (op.count > 0 && line[op.count - 1] !== 32) op.count -= 1;
    return -1;
  }
  if (op.count < $secretLimit) {
    line[op.count] = byte;
    op.count += 1;
  } else {
    op.over = true;
  }
  return -1;
}

function $secretWake(op, ended) {
  const t = op.task;
  $hostEnd(t, true);
  t.input = $secretEnd(op, ended);
  $hostWake(t);
}

// The line's end: the terminal back as it was, before anything else can
// stop the program, a newline on standard error for the Return that echo
// did not show, the line's bytes back to zeros, and the result. ^C and ^\
// send SIGINT and SIGQUIT to the process group, as the terminal would;
// node's own handler restores the terminal again and ends the program,
// unless the program takes the signal as an event (SIGINT under
// `signals`, SIGQUIT under `signals.capture("quit")`) or a `terminal:`
// child lives, whose no-op listeners keep node's default away (and while
// which SIGQUIT's capture ignores it).
function $secretEnd(op, ended) {
  if (op.sReader) {
    op.sReader = false;
    $scrubReaders -= 1;
  }
  $secretRestore(op);
  $secretWrite("\n", false);
  const line = op.line;
  let result;
  if (ended === $lineDone && op.over) {
    result = $ioErrorMake("the secret is longer than 16384 bytes");
  } else if (ended === $lineDone) {
    const w = $bytesFromU8(line, op.count);
    const text = $bytesText(w);
    const copy = $bytesRecord(w).buf.u8;
    for (let i = 0; i < op.count; i++) copy[i] = 0;
    result = typeof text === "string" ? text : $ioErrorMake("the secret is not valid UTF-8", "invalidData");
  } else if (ended === $lineEnd) {
    result = $ioErrorMake("end of input");
  } else if (ended === $lineFailed) {
    result = $ioErrorMake("I/O failed");
  } else {
    try {
      $apply($processKillFn, $process, [0, ended === $lineQuit ? "SIGQUIT" : "SIGINT"]);
    } catch (e) {
      // No process group to signal: the read still fails below.
    }
    result = $ioErrorMake("interrupted");
  }
  for (let i = 0; i < $secretLimit; i++) line[i] = 0;
  // The terminal's user is a trusted origin: the line joins the registry
  // of secret values, as native's `lsc.read_secret` registers it
  // (jsgen-runtime-bytes.js, `$secretRegister`). After the wipe above, so
  // a throw here can't leave the secret in the line's buffer; a throw is
  // counted as a refusal, as native counts a refused allocation.
  if (typeof result === "string") {
    try {
      $secretRegister(result);
    } catch (e) {
      $secretRefuse("error");
    }
  }
  return result;
}

// ---------------------------------------------------------------------
// Scrub-on-write's write routes, as native's
// runtime/scrub.lsc gives them; the scan and the switch are
// jsgen-runtime-bytes.js's. Every synchronous write of descriptor 1 or 2
// goes through `$scrubWrite`: `print`, `log.out`, `log.outBytes`,
// `log.err`, `log.errBytes`, `log.debug`, `main`'s error report, the exit
// note, and every runtime line on standard error (`$stderrWriteSync`); the
// fatal path takes `$scrubFatal`. A Stream's write of 1 or 2 (and so a
// Writer's, `$streamWriteOf`) is scanned too, and what it releases goes
// out through the descriptor's ordered queue ("The ordered writer",
// below), by direct writes (on a terminal, through node's `fs.write`, as
// on main), behind which every other route's bytes wait while anything
// is queued. tests/secret_scan.rs lists each route.
// While the switch is off each hands its bytes on unchanged.
//
// With it on: each of descriptors 1 and 2 buffers its output
// by line. A write's bytes up to its last line feed or carriage return go
// out scanned with any partial line held before; the partial line after
// is held, whatever it holds. A held line that reaches 8 KiB is scanned
// whole and all but its last 4,095 bytes go out. Standard error replaces
// each registered run and pattern match with its mark; standard output
// runs no patterns, buffers nothing while nothing is registered, and
// refuses a released unit that holds a registered value: nothing of it
// is written and the write fails. A held line is released at a read of
// standard input or a secret (and at once while a task waits on one),
// before a child starts, at a Writer's explicit `flush()`, before a
// Stream's close (which waits for the queue), on SIGHUP, SIGINT and
// SIGTERM, and at `main`'s end (whose status waits for the queue); a fatal
// stop drops it. node runs one thread, so no lock is taken: each call runs
// to its end before another starts.
// ---------------------------------------------------------------------

// What a refused write gives, as native's `lsc.scrub_refused`.
const $scrubRefused = -4096;
// Standard output's refusal of a registered value, as `$writeError` keeps
// it: its `IoError` is
// `SecretInOutputError`, whose message never names the value or where it
// was. Standard error's refusal, of a line it could not scan, stays "I/O
// failed".
const $scrubRefusal = $ObjectFreeze({ __proto__: null });
const $scrubRefusalText = "a secret reached standard output: refused";
// A held partial line is cut at 8 KiB, keeping its last 4,095 bytes.
const $scrubHoldLimit = 8192;
const $scrubCutKeeps = 4095;
// Each slot's held bytes (0: standard output, 1: standard error), made at
// its first scrubbed write, and how many it holds.
const $scrubHeld = [null, null];
const $scrubHeldLength = [0, 0];
// Each slot's coverage of its held bytes, a byte for each held byte (1:
// inside a registered run some scan found, or inside a match a cut wrote
// as its mark, `$scrubCoverWritten`). The coverage mask includes
// registered-run bytes and source bytes covered by previously written
// pattern marks. It is made with the held bytes and moved with them (`$scrubDrop`), so the retained tail of a
// value whose start a cut or a release dropped still counts as a pattern
// boundary in later scans (the registered-run rule). It is merged with the
// runs each scan finds (`$scrubBoundaries`).
const $scrubRunHeld = [null, null];
// How many of each slot's held bytes, from the first, are context only
// (native's `contextLength`): a cut wrote them already (or refused them),
// and keeps them so that a registered value or a pattern that starts
// among them and ends past them is still found whole. They are scanned
// with what follows, and never written again; the continuation bytes a
// mark still owed (a key cut at its 8 KiB, `$scrubKeyOwes`, or a final
// release's mark, `$scrubMarkOwes`), taken as they came (`$scrubTakeOwed`),
// are context too.
const $scrubContext = [0, 0];
// How many continuation bytes each slot's next bytes may still give a mark
// that ended inside a character: a key cut at its 8 KiB (`$scrubKeyOwes`)
// or a final release's mark (`$scrubMarkOwes`); native's `keyOwedAt`. 0
// for none.
const $scrubKeyOwed = [0, 0];
// How many tasks wait on a read of standard input, a secret read's
// included (`$readSecret`).
let $scrubReaders = 0;
// The first descriptor whose write or release was refused, including a
// refusal returned to its caller (or 1 for a registered value found behind
// a failed write of standard output, `$scrubNoteDropped`), or zero. Word 5
// means that a dropped stdout write could not be scanned. Any recorded
// word makes an otherwise-zero exit status 1, as native's refusal word.
let $scrubRefusedRelease = 0;

function $scrubSlot(fd) {
  return fd === 1 ? 0 : fd === 2 ? 1 : -1;
}

function $scrubFirstCode(code, next) {
  return code !== 0 ? code : next;
}

// The first nonzero of `fd`'s two codes, as `$scrubFirstCode`, for one
// write's releases and cuts: a refusal behind an earlier failure, which
// can't be returned behind it, is recorded for the exit
// (`$scrubRefusedRelease`), so the exit still writes its note and gives 1.
// A first code that is
// itself a refusal is returned as it is, and nothing after it is
// recorded: the caller gets that one. Native formerly used `firstOf`; it now
// preserves the first code and stops after a host failure through
// `failedBehind`.
function $scrubFirstOf(fd, code, next) {
  if (code === 0) return next;
  if (code === $scrubRefused) return code;
  if (next === $scrubRefused && $scrubRefusedRelease === 0) $scrubRefusedRelease = fd;
  return code;
}

// A release under way (`$scrubReleaseNow`). During a release, only a
// timed stdin read may drain over the bound, until $scrubReleaseUntil.
let $scrubReleasing = false;
// A timed stdin read's drain limit while its release runs (`$now()`'s
// clock; `$scrubDrainUntil`), or null: the release may drain over the
// bound until then.
let $scrubReleaseUntil = null;

// The bound's one rule: the
// queue blocks only where blocking is safe, a route's write over the
// bound with no secret read waiting, before a signal's exit (a release
// before a timed stdin read: until the read's deadline). Everywhere else a
// write over the bound is dropped, and the drop is recorded for the exit
// status and its note: bounded, never silent. A route's write answers
// `false`, so `log.*` give their `IoError` and `print` drops it as it does
// any failed write; a Stream's write after a signal began the exit gets
// an `IoError` too (`$scrubStreamWrite`). A Stream's write over the bound
// otherwise parks for room and is never dropped. A drop there is no
// failed write of standard error, so the exit's note still goes out
// (`$stdioErrorFailed` stays as it was), but its history is then uncertain,
// and every later write through the scrub is dropped and fails
// (`$scrubErrLost`).
const $scrubDropText = "output over the queue's bound was dropped";
function $scrubDropped(fd) {
  if (fd === 2) $scrubErrLost = true;
  if ((fd === 1 || fd === 2) && $stdioFirstFd === 0) {
    $stdioFirstFd = fd;
    $stdioFirstPipe = false;
    $stdioFirstText = $scrubDropText;
  }
  $writeError = null;
  return false;
}

// A write of standard output found failed in the writer of the routes
// (`$scrubRecorded`): nothing written, and the first failure's error, so
// the take fails behind it as behind its own failed write.
function $scrubOutGone() {
  $writeError = $stdioOutError;
  return false;
}

// Whether standard error's history is uncertain: bytes the scrub counted as gone out there
// went nowhere, a release's write that the queue's bound dropped
// (`$scrubDropped`), so a value split around them could reach the reader
// whole with no scan seeing it so. (A take's recovery drops only bytes
// that never went out and keeps the context, so the history stays true:
// `$scrubTakeFailed`.) From then on standard error
// fails closed, as standard output does after its failed write: each
// later write of it through the scrub is dropped unwritten and fails, and
// its held bytes are dropped (`$scrubErrGone`, `$scrubReleaseHeld`). The
// exit's note alone still goes out (`$scrubQuiet`), runtime text that
// carries nothing the program wrote.
let $scrubErrLost = false;
// Keep the host failure behind fail-closed stderr, just as stdout keeps
// its first host error. An intentional history drop has no host error.
let $scrubErrError = null;
function $scrubKeepErrError(e) {
  if (!$scrubErrLost) $scrubErrError = e === undefined ? null : e;
}

// A write of standard error after its history became uncertain
// (`$scrubErrLost`): the exit's note written as it is; any other write
// dropped unwritten, its held bytes too, and failed.
function $scrubErrGone(fd, u8, offset, length, writer) {
  if (writer === $scrubQuiet) return writer(fd, u8, offset, length) ? 0 : 1;
  if ($scrubHeldLength[1] > 0) $scrubDropContext(1, $scrubHeldLength[1]);
  $writeError = $scrubErrError;
  return 1;
}

// The writer of the routes: the raw write, recorded for the exit status,
// and nothing once the program closed the descriptor (S2-06).
function $scrubRecorded(fd, u8, offset, length) {
  // Off keeps the raw writer's exception and status semantics from main.
  if (!$scrubLive) {
    if ($stdioClosed(fd)) return true;
    return $writeAllRaw(fd, u8, offset, length);
  }
  try {
    if ($stdioClosed(fd)) return true;
    // A bound drop earlier in this same take invalidates stderr's history
    // too: no later release or cut may use it.
    if (fd === 2 && $scrubErrLost) return false;
    // Only while a queue or a close is under way (never with the switch
    // off): no call more on the common path.
    if ($scrubQueueHead[0] !== null || $scrubQueueHead[1] !== null || $scrubRetiring[0] || $scrubRetiring[1]) {
      if ($scrubRetiringFd(fd)) return true;
      if ($scrubQueued(fd)) {
        // Once a signal has begun the exit, no route's write joins the
        // queue (nor a Stream's, `$scrubStreamWrite`), so no loop of writes
        // can hold the signal's deadline off.
        if ($scrubSignalling) return $scrubDropped(fd);
        const slot = $scrubSlot(fd);
        // Bytes ahead go first, as far as the descriptor takes them; over
        // the bound, they drain before this write where that is safe
        // (`$scrubDrainOverBound`), else this write is dropped.
        $scrubPump(slot);
        if ($scrubQueuedBytes[slot] >= $scrubQueueBound) {
          if ($secretActive === null) {
            if (!$scrubReleasing) $scrubDrainOverBound(slot, null);
            else if ($scrubReleaseUntil !== null) $scrubDrainOverBound(slot, $scrubReleaseUntil);
          }
          if (fd === 1 && $stdioOutFailed) return $scrubOutGone();
          if ($scrubQueuedBytes[slot] >= $scrubQueueBound) return $scrubDropped(fd);
        }
        // A queued write that failed as it was pumped or drained here marks
        // standard output failed (`$scrubPump`): this write fails too and
        // goes nowhere.
        if ($stdioOutFailed && fd === 1) return $scrubOutGone();
        if (fd === 2 && $scrubErrLost) return false;
        if ($scrubQueued(fd)) {
          $scrubEnqueue(new $ScrubOp(null, null, fd, $scrubCopy(u8, offset, length), length, length, false));
          return true;
        }
      }
    }
    return $scrubWriteOrQueue(fd, u8, offset, length);
  } catch (e) {
    return $scrubWriterThrew(fd, e);
  }
}

// A host or queue writer can send a prefix before an allocation throws,
// or enqueue before pumping throws. Its progress is unknown: stop this
// descriptor's scrubbed output, including queued followers. An already
// accepted/inflight prefix may complete. The quiet exit note bypasses it.
function $scrubWriterThrew(fd, e) {
  if (fd === 1) $stdioOutFails(e);
  if (fd === 2) $scrubErrLost = true;
  if ($stdioFirstFd === 0) {
    $stdioFirstFd = fd;
    $stdioFirstPipe = false;
    $stdioFirstText = $scrubTakeFailedText;
  }
  $writeError = e;
  return false;
}

// The switch, read once at load: the common write path tests a constant,
// with no call more while it is off.
const $scrubLive = $scrubOn();
// Whether standard output and standard error are terminals, read once at
// load with the switch on (`$scrubStreamWrite`).
const $scrubTty = [$scrubLive && $ttyIsatty(1) === true, $scrubLive && $ttyIsatty(2) === true];

// With the switch on, in the program that is the process's entry,
// standard error is made a node stream at load, as standard output already
// is (`$stdoutLengthGetter`, jsgen-runtime.js): libuv then sets O_NONBLOCK
// on a pipe or socket there, so the queue's direct writes get EAGAIN
// instead of waiting in the kernel (a probe on a CI host showed both a pipe and
// a socket go from blocking to nonblocking, and `fs.writeSync` then gives EAGAIN). The
// flag belongs to the open file description, so another process sharing
// that pipe sees it too, as with any node program that writes
// `console.error`. A terminal or a file is left as node opens it.
if ($scrubLive && $armed) {
  try {
    void $process.stderr;
  } catch (e) {
    // No stream: standard error stays as it was.
  }
}

// With the switch on, a route's write goes on through short writes at once,
// and one that the descriptor can't take (EAGAIN) puts the rest on the
// queue rather than waiting in a retry loop, so the program stays able to hear a signal
// while a reader stalls. A descriptor in blocking
// mode that node didn't open blocks in the kernel instead: a write blocked
// in the kernel on an inherited blocking fd delays signal handling until
// it returns (the doc's gaps). A failure is recorded as `$writeAllRaw`'s.
function $scrubWriteOrQueue(fd, u8, offset, length) {
  const view = $writeView(u8);
  let at = offset;
  const end = offset + length;
  while (at < end) {
    let n;
    try {
      n = $fsWriteSync(fd, view, at, end - at, null);
    } catch (e) {
      if ($errorCode(e) === "EAGAIN") {
        // After a signal has begun the exit, the rest is dropped, not
        // queued (the bound's rule, `$scrubDropped`).
        if ($scrubSignalling) return $scrubDropped(fd);
        $scrubEnqueue(new $ScrubOp(null, null, fd, $scrubCopy(u8, at, end - at), end - at, end - at, false));
        return true;
      }
      $stdioFailedWith(fd, e);
      $writeError = e;
      return false;
    }
    if (typeof n !== "number" || n <= 0) {
      $stdioFailedWith(fd, null);
      $writeError = null;
      return false;
    }
    at += n;
  }
  return true;
}

// The exit note's writer (`$stdioNote`), as native's `quietCode`: a failure
// is not recorded. The held lines at exit take `$scrubRecorded`.
function $scrubQuiet(fd, u8, offset, length) {
  if ($stdioClosed(fd)) return true;
  // Its one caller, `$stdioNote`, runs once the queues have drained
  // (`$stdioStatusOf`), so it never meets a queue.
  const view = $writeView(u8);
  let at = offset;
  const end = offset + length;
  while (at < end) {
    let n;
    try {
      n = $fsWriteSync(fd, view, at, end - at, null);
    } catch (e) {
      if ($errorCode(e) === "EAGAIN") {
        $blockMs(1);
        continue;
      }
      return false;
    }
    if (typeof n !== "number" || n <= 0) return false;
    at += n;
  }
  return true;
}

// A route's write of descriptor 1 or 2: `true` once its bytes are out,
// held or queued, `false` for a failed write (its error in `$writeError`)
// or a refused one: on standard output `$scrubRefusal`, its `IoError`
// `SecretInOutputError`, recorded for the exit status as a failed write
// is, as native's runtime/print.lsc's `scrubbed`; on standard error null,
// "I/O failed".
function $scrubbedWrite(fd, u8, offset, length) {
  const code = $scrubWrite(fd, u8, offset, length, $scrubRecorded);
  if (code === $scrubRefused) {
    // Standard output's refusal is recorded as a failed write;
    // standard error's for the exit, the first record staying, as native's
    // record keeps its first word (`noteRefused`).
    if (fd !== 1 && $scrubRefusedRelease === 0) $scrubRefusedRelease = fd;
    $writeError = fd === 1 ? $scrubRefusal : null;
    if (fd === 1) $stdioFailed(1, false, $scrubRefusalText);
    return false;
  }
  return code === 0;
}

// The choke point, native's `lsc.scrub_write`: the `length` bytes of `u8`
// from `offset` to `fd` through `writer` (the descriptor, the bytes, the
// offset and the count; `true` when all went out): 0, 1 for a failed
// write, or `$scrubRefused`.
function $scrubWrite(fd, u8, offset, length, writer, ends) {
  if (!$scrubOn()) return writer(fd, u8, offset, length) ? 0 : 1;
  const slot = $scrubSlot(fd);
  if (slot < 0) return writer(fd, u8, offset, length) ? 0 : 1;
  if (slot === 1 && $scrubErrLost) return $scrubErrGone(fd, u8, offset, length, writer);
  // A write after standard output failed is dropped unwritten. Until a
  // refusal is recorded, with a value registered, the whole write is
  // scanned as the rest of a failing write is (`$scrubNoteRest`), so a
  // registered value in it records the refusal for the exit (status 1 and
  // its note, not the failure's alone), as native's `scrubWrite` does.
  if (slot === 0 && $stdioOutFailed) {
    if ($scrubRefusedRelease === 0 && $secretSnapshot !== null) $scrubNoteRest(u8, offset, 0, length);
    return $scrubAfterFailure(0);
  }
  // Standard output with nothing registered and nothing held: the snapshot
  // itself, so this test outside the recovery below never builds or
  // throws. Unlike native's write-through, which
  // keeps no failure,
  // this one keeps it: a failed host write here marks standard output
  // failed (`$stdioFailedWith`, `$stdioOutFails`), and the check above
  // stops every later write. No registered value can be on that path,
  // since nothing is registered or held there.
  if (slot === 0 && $secretSnapshot === null && $scrubHeldLength[0] === 0) return writer(fd, u8, offset, length) ? 0 : 1;
  $scrubTakeBegin();
  let code = 0;
  try {
    code = $scrubTake(fd, slot, u8, offset, length, writer, ends !== false);
  } catch (e) {
    code = $scrubTakeFailed(slot);
  } finally {
    $scrubTakeEnd();
  }
  $scrubSignalsFollow();
  return code;
}

// A take or a release that threw part way (node's form of a working
// allocation that failed: an exception, such as a `RangeError` from a
// buffer it could not get). A catchable exception during a take or
// release discards the slot's pending held bytes and their coverage, so
// no part of a value it held can leave in a later release (a design
// decision). The context stays as history,
// including accepted queued bytes on stdout, with its coverage and the
// pattern cursor within it. A writer that throws may
// have sent unrecorded bytes: its descriptor fails closed. The coverage
// includes registered-run bytes and source bytes covered by previously
// written pattern marks. The write's code is a failure (1).
// This recovery handles catchable exceptions during a take or release,
// including allocation exceptions; it does not handle a fatal V8
// allocation abort.
// The drop is recorded for the exit status and its note, as a drop over
// the bound is (`$scrubDropped`), and a Stream's write that took it fails
// (`$scrubStreamWrite`).
const $scrubTakeFailedText = "output held when the scrub failed was dropped";
function $scrubTakeFailed(slot) {
  if ($scrubHeld[slot] !== null && $scrubRunHeld[slot] !== null) {
    // Keep the context and its coverage; wipe the pending bytes after
    // it. Stderr accounts before its writer; stdout
    // after its writer returns, including accepted queued bytes. A writer
    // that throws may leave unrecorded progress: its descriptor is failed
    // closed by `$scrubWriterThrew`, never used to write on that history.
    const held = $scrubHeld[slot];
    const covered = $scrubRunHeld[slot];
    const context = $scrubContext[slot];
    for (let i = context; i < $scrubHeldLength[slot]; i++) {
      held[i] = 0;
      covered[i] = 0;
    }
    $scrubHeldLength[slot] = context;
    if ($scrubPatternFrom[slot] > context) $scrubPatternFrom[slot] = context;
  } else {
    // A slot whose buffers were never both made: neither is kept, and no
    // byte of it went out.
    $scrubHeld[slot] = null;
    $scrubRunHeld[slot] = null;
    $scrubHeldLength[slot] = 0;
    $scrubContext[slot] = 0;
    $scrubPatternFrom[slot] = 0;
  }
  $scrubKeyOwed[slot] = 0;
  const fd = slot === 0 ? 1 : 2;
  if ($stdioFirstFd === 0) {
    $stdioFirstFd = fd;
    $stdioFirstPipe = false;
    $stdioFirstText = $scrubTakeFailedText;
  }
  $writeError = null;
  return 1;
}

// While a take or a release is under way (`$scrubTaking` above 0), a
// queued write that ends inside its writer (`$scrubRecorded` pumps and
// drains over the bound) leaves its room waiters and drained waiters
// owed: they run once the outermost take is done, its held buffer dropped
// and consistent. Run inside the writer, a resumed Stream write would
// scan and take into the same held buffer under the outer call, which
// then writes and drops the wrong bytes, unreleased ones among them.
let $scrubTaking = 0;
const $scrubRoomOwed = [false, false];
let $scrubDrainOwed = false;
let $scrubOwedRunning = false;

function $scrubTakeBegin() {
  $scrubTaking += 1;
}

function $scrubTakeEnd() {
  $scrubTaking -= 1;
  if ($scrubTaking === 0) $scrubRunOwed();
}

// The room and drained waiters a take left owed, until none are; a run
// already under way further up the stack picks up what this one adds.
function $scrubRunOwed() {
  if ($scrubOwedRunning) return;
  $scrubOwedRunning = true;
  while ($scrubRoomOwed[0] || $scrubRoomOwed[1] || $scrubDrainOwed) {
    for (let slot = 0; slot < 2; slot++) {
      if (!$scrubRoomOwed[slot]) continue;
      $scrubRoomOwed[slot] = false;
      $scrubRoomRun(slot);
    }
    if ($scrubDrainOwed) {
      $scrubDrainOwed = false;
      $scrubRunDrained();
    }
  }
  $scrubOwedRunning = false;
}

// Whether a Stream's write of `fd` goes through the scrub: false while the
// switch is off; with it on, every Stream write of descriptor 1 or 2, before
// the first registration too, so that one queue orders all of them:
// the choke point hands standard output's bytes on as
// they are while nothing is registered.
function $scrubTakes(fd) {
  return $scrubOn() && $scrubSlot(fd) >= 0;
}

// The bytes into `slot`'s line buffer: the whole lines out through
// `writer`, the partial line after them held. Where `ends` and a task
// waits on standard input, the held partial line goes out too; a Stream's
// write gives `ends` only with its last chunk, so no release falls
// between two of its chunks (native's `take`).
function $scrubTake(fd, slot, u8, offset, length, writer, ends) {
  // Make stdout's emitted history before any writer runs. Recording
  // bytes after their write must allocate nothing.
  if (slot === 0 && $scrubEmitted === null) $scrubEmitted = new $Uint8ArrayCtor($scrubCutKeeps);
  if ($scrubHeld[slot] === null) {
    // Both made before either is kept, so a throw leaves neither half made.
    const held = new $Uint8ArrayCtor($scrubHoldLimit);
    const covered = new $Uint8ArrayCtor($scrubHoldLimit);
    $scrubHeld[slot] = held;
    $scrubRunHeld[slot] = covered;
  }
  const held = $scrubHeld[slot];
  let code = 0;
  let taken = 0;
  while (taken < length) {
    const start = $scrubHeldLength[slot];
    let take = length - taken;
    const room = $scrubHoldLimit - start;
    if (take > room) take = room;
    for (let i = 0; i < take; i++) held[start + i] = u8[offset + taken + i];
    taken += take;
    const end = start + take;
    if (slot === 1) $scrubTakeOwed(slot, held, start, end);
    $scrubHeldLength[slot] = end;
    // The last line end among the bytes just taken.
    let k = end;
    let lineEnd = -1;
    while (k > start && lineEnd < 0) {
      k--;
      if (held[k] === 10 || held[k] === 13) lineEnd = k + 1;
    }
    if (lineEnd > 0) code = $scrubFirstOf(fd, code, $scrubRelease(fd, slot, lineEnd, false, writer));
    // A failed release of standard output writes nothing more, its cut
    // included (native's `take`), and the write keeps a refusal it had
    // before the failure (`$scrubFailedBehind`).
    if (slot === 0 && $stdioOutFailed) return $scrubFailedBehind(code, u8, offset, taken, length);
    if ($scrubHeldLength[slot] >= $scrubHoldLimit) code = $scrubFirstOf(fd, code, $scrubCut(fd, slot, writer));
    if (slot === 0 && $stdioOutFailed) return $scrubFailedBehind(code, u8, offset, taken, length);
  }
  if (ends && $scrubReaders > 0 && $scrubHeldLength[slot] > $scrubContext[slot]) {
    code = $scrubFirstOf(fd, code, $scrubRelease(fd, slot, $scrubHeldLength[slot], true, writer));
  }
  return code;
}

// The first `upto` held bytes of `slot` out, scanned on their own with
// their end as the end of input; the rest stay held. Not `final`, a PEM
// key with no END line yet keeps the scan open from its BEGIN line.
function $scrubRelease(fd, slot, upto, final, writer) {
  const held = $scrubHeld[slot];
  const set = $scrubSet();
  // The context a cut kept before is scanned, not written again.
  const context = $scrubContext[slot];
  if (upto <= context) return 0;
  // The registered set is scanned over every held byte, not only those
  // up to `upto`, so a value that crosses where bytes leave is found
  // whole (native's `release` and `releaseOut` ever since).
  const length = $scrubHeldLength[slot];
  // Stdout reads only runs ending past accounted context. Back up by one
  // less than the current snapshot's longest needle, not the entire
  // retained window;
  // RunsPast preserves every such run's end, including cross-line values.
  // Stderr still needs full runs for its redaction/coverage boundaries.
  const runs = slot === 0 ? $scrubRunsPast(set, held, length, context) : $scrubRuns(set, held, length);
  if (slot === 0) {
    // Standard output (native's `releaseOut`): the registered set alone,
    // refused on any value that ends past the context and starts before
    // `upto`. What went out, or was refused, is context now, through the
    // end of a refused value that crosses `upto`, and the last 4,095 held
    // bytes stay as the next scan's window (`$scrubWindowDrop`), so a
    // value that crosses a line end is refused whole there.
    let refusedTo = -1;
    for (let r = 0; r + 1 < runs.length; r += 2) {
      if (runs[r + 1] > context && runs[r] < upto && runs[r + 1] > refusedTo) refusedTo = runs[r + 1];
    }
    // The bytes that went out, with these after them (`$scrubEmittedTo`).
    const shownTo = $scrubEmittedTo(set, slot, upto);
    if (shownTo > refusedTo) refusedTo = shownTo;
    let code = 0;
    if (refusedTo >= 0) code = $scrubRefused;
    else code = $scrubSent(fd, slot, held, context, upto - context, writer);
    $scrubKeepWindow(slot, refusedTo > upto ? refusedTo : upto, $scrubWindowDrop(upto + 32, upto, length));
    return code;
  }
  const patternFrom = $scrubPatternFrom[slot];
  const bounds = $scrubBoundaries(slot, runs, length);
  const spans = $scrubPatternsFrom(held, patternFrom, upto, bounds, length);
  // Hold and release decisions read pass 1's spans only (a design
  // decision): the written text's
  // check only adds redaction, and never moves where bytes leave. Hold
  // decisions use pass 1's spans; matches added by the written-text check
  // cannot cancel a raw private-key hold.
  const rawSpans = $scrubRawSpans;
  let end = upto;
  if (!final) {
    const key = $scrubKeyHold(rawSpans, upto);
    if (key >= 0) end = key;
    // A held key is held with the whole raw match chain it belongs to, as
    // native's stream holds the chain from the field (`holdsMatch` in a
    // stream, `pending`): from the earliest start, after the context, of a
    // raw match that overlaps what is held, a JSON field's match from its
    // field's opener (`$scrubChainStart`). So the next scan reads the key
    // with every pass 1 match it overlaps, as the whole text does, and no
    // group of pass 1's matches crosses the release (a registered run or a
    // match the written text's check adds still may, and goes out whole as
    // its mark).
    if (key >= 0) end = $scrubChainStart(held, upto, key, context, rawSpans);
  }
  // A JSON field whose name the line ends with, before its `:` or after
  // it, its value still to come, is held from its opening quote, as a PEM
  // key is from its BEGIN line, so the rest of the field on the next line
  // is scanned with its name; the 8 KiB cut bounds
  // the hold.
  if (!final && end === upto) {
    const pending = $scrubPendingJsonField(held, upto, rawSpans, context > patternFrom ? context : patternFrom);
    if (pending >= 0) end = pending;
  }
  if (end <= context) return 0;
  // A registered run that crosses `end` goes out whole as its mark
  // (nothing else moves where bytes leave, the registered set least of
  // all: native's `release` does), and the last 4,095 held
  // bytes stay as the next scan's window.
  const out = $scrubRedact(held, length, end, context, runs, spans);
  const count = $scrubOutLength;
  const consumed = $scrubConsumed;
  $scrubPatternFrom[slot] = end;
  // A final release whose mark covers to the held bytes' end inside a UTF-8
  // character owes that character's continuation bytes (`$scrubMarkOwes`,
  // native's `markOwes`), as a key cut at its 8 KiB does
  // (`$scrubKeyOwes`).
  const owed = final && consumed === length ? $scrubMarkOwes(held, length, spans) : 0;
  $scrubKeepWindow(slot, consumed, $scrubWindowDrop(end, consumed, length));
  if (owed > 0) $scrubKeyOwed[slot] = owed;
  return writer(fd, out, 0, count) ? 0 : 1;
}

// `n` bytes of `u8` from `offset` to `fd` through `writer`: 0, or 1 for a
// failed or dropped write. Standard output's bytes, once the writer took
// them (written, queued or collected), join its emitted history
// (`$scrubKeepEmitted`; native's `sent`). A failure is recorded by the
// writer (`$stdioFailedWith`), and standard output then fails closed
// (`$stdioOutFailed`); a write the queue's bound dropped
// (`$scrubDropped`) went nowhere, so the history leaves it out, as the
// reader never sees it.
function $scrubSent(fd, slot, u8, offset, n, writer) {
  if (!writer(fd, u8, offset, n)) return 1;
  if (slot === 0) $scrubKeepEmitted(u8, offset, n);
  return 0;
}

// Standard output's emitted history: the last bytes it wrote, up to `$scrubCutKeeps`, and
// their count. The held context keeps refused bytes too, so the rest of a
// refused value is never written; a value that bytes written around a
// refused unit would complete, never in the held bytes whole, is found in
// this history and what follows it (`$scrubEmittedTo`).
let $scrubEmitted = null;
let $scrubEmittedLength = 0;
// The history with the pending held bytes after it, for one scan.
let $scrubShown = null;

function $scrubKeepEmitted(u8, offset, n) {
  if (n <= 0) return;
  const kept = $scrubEmitted;
  let length = $scrubEmittedLength;
  let skip = 0;
  let take = n;
  if (take > $scrubCutKeeps) {
    skip = take - $scrubCutKeeps;
    take = $scrubCutKeeps;
    length = 0;
  }
  const over = length + take - $scrubCutKeeps;
  if (over > 0) {
    for (let i = 0; i < length - over; i++) kept[i] = kept[over + i];
    length -= over;
  }
  for (let i = 0; i < take; i++) kept[length + i] = u8[offset + skip + i];
  $scrubEmittedLength = length + take;
}

// Standard output's second registry scan (native's `emittedTo`): its
// emitted history with the pending held bytes, from the context's end,
// right after it, as the reader will see them. The furthest end, as a
// held offset, of a run that ends past the history and starts before
// `upto`: -1 for none, or while the history is empty.
function $scrubEmittedTo(set, slot, upto) {
  const history = $scrubEmittedLength;
  if (history === 0) return -1;
  const held = $scrubHeld[slot];
  const context = $scrubContext[slot];
  const pending = $scrubHeldLength[slot] - context;
  if ($scrubShown === null) $scrubShown = new $Uint8ArrayCtor($scrubCutKeeps + $scrubHoldLimit);
  const shown = $scrubShown;
  for (let i = 0; i < history; i++) shown[i] = $scrubEmitted[i];
  for (let i = 0; i < pending; i++) shown[history + i] = held[context + i];
  // Only runs that end past the history are read, so the scan starts
  // where the longest needle could reach past it (`$scrubRunsPast`).
  const runs = $scrubRunsPast(set, shown, history + pending, history);
  const until = history + upto - context;
  let to = -1;
  for (let r = 0; r + 1 < runs.length; r += 2) {
    if (runs[r + 1] > history && runs[r] < until && runs[r + 1] > to) to = runs[r + 1];
  }
  return to < 0 ? -1 : context + to - history;
}

// A failed write of standard output in this call, whose `code` so far is
// the first nonzero of its releases and cuts (native's `failedBehind`): every held byte dropped, as
// `$scrubAfterFailure` drops them, and the call gets its first refusal
// when it had one before the failure, which `$scrubbedWrite` records
// for the exit as it returns it, or else the failure, from
// `$scrubAfterFailure`, which records a value held behind it.
function $scrubFailedBehind(code, u8, offset, taken, length) {
  if (code !== $scrubRefused) {
    if (taken < length) $scrubNoteRest(u8, offset, taken, length);
    return $scrubAfterFailure(0);
  }
  // With the switch on, `$scrubbedWrite` records standard output's
  // refusal as a failed write, and the first failure keeps the record,
  // so the failure after the refusal would take it: the refusal is
  // recorded here for the exit (native's `failedBehind`).
  if ($scrubRefusedRelease === 0) $scrubRefusedRelease = 1;
  const heldLength = $scrubHeldLength[0];
  if (heldLength > 0) $scrubDropContext(0, heldLength);
  return code;
}

// A write or a release of standard output after a failed write of it
// (native's `afterFailure`): every held byte dropped unwritten, and a
// failure. When a registered value among them ends past the context, as
// a release or a cut would have refused it, the refusal is recorded for
// the exit (`$scrubRefusedRelease`; native's `noteDropped`), so the exit
// still names it behind the failure.
// Standard output keeps the last 4,095 bytes it drops held as context
// (`$scrubCarryDropped`), never written, so the next dropped write's scan
// (`$scrubNoteRest`) reads them first.
function $scrubAfterFailure(slot) {
  const length = $scrubHeldLength[slot];
  if (length > 0) {
    if (slot === 0) {
      $scrubNoteDropped(length);
      $scrubCarryDropped(length);
    } else {
      const runs = $scrubRuns($scrubSet(), $scrubHeld[slot], length);
      if ($scrubEndsPast(runs, $scrubContext[slot]) && $scrubRefusedRelease === 0) $scrubRefusedRelease = 1;
      $scrubDropContext(slot, length);
    }
  }
  $writeError = $stdioOutError;
  return 1;
}

// Standard output's `length` held bytes, dropped unwritten after its
// failed write (native's `noteDropped`): when a registered value among
// them ends past the context, as a release or a cut would have refused
// it, the refusal is recorded for the exit (`$scrubRefusedRelease`), so
// the exit still names it behind the failure. A scan that throws records
// word 5 too (fail closed, native's `noteRefused(5)`), so the exit says
// that the line could not be scanned. Nothing is scanned once
// a refusal is recorded, nor when every held byte is context, which no
// scan records a refusal inside (`$scrubEndsPast`): the bytes
// `$scrubCarryDropped` keeps are scanned only as the start of the next
// dropped write's scan (`$scrubNoteRest`; native's `noteDropped`).
function $scrubNoteDropped(length) {
  if ($scrubRefusedRelease !== 0 || ($stdioFirstFd === 1 && $stdioFirstText === $scrubRefusalText)) return;
  if (length <= $scrubContext[0]) return;
  let runs = null;
  try {
    runs = $scrubRuns($scrubSet(), $scrubHeld[0], length);
  } catch (e) {
    if ($scrubRefusedRelease === 0) $scrubRefusedRelease = 5;
    return;
  }
  if ($scrubEndsPast(runs, $scrubContext[0]) && $scrubRefusedRelease === 0) $scrubRefusedRelease = 1;
}

// Standard output's `length` held bytes after its failed write, all
// dropped unwritten (`$scrubNoteDropped` has scanned them): the last
// 4,095 of them stay held as context (native's `carryDropped`), which no
// scan records a refusal inside (`$scrubEndsPast`), so the next dropped
// write's scan (`$scrubNoteRest`) reads them first and a registered value
// split across dropped writes is still found. A failed
// descriptor writes none of them (`$scrubWrite`, `$scrubReleaseHeld`).
function $scrubCarryDropped(length) {
  const over = length - $scrubCutKeeps;
  if (over > 0) $scrubDrop(0, over);
  $scrubContext[0] = $scrubHeldLength[0];
  $scrubKeyOwed[0] = 0;
  $scrubPatternFrom[0] = $scrubHeldLength[0];
}

// Standard output's scan room for the dropped bytes `$scrubNoteRest`
// scans (native's redacted-output room, `outAt(0)`, there): made once, at
// `$scrubHoldLimit` bytes, and wiped on each way out as far as any piece
// reached (`reached`), so no copy of clear text stays.
let $scrubRestRoom = null;

// Standard output's rest of one write after its failed write (native's
// `noteRest`): the bytes of `u8` from `offset + taken` to `offset +
// length`, dropped unwritten as the held ones are (with `taken` 0, a
// whole later write dropped behind the failure, from `$scrubWrite`, or
// the chunks of a Stream's write never taken, from `$scrubStreamWrite`),
// after the last bytes dropped before them, kept held as context
// (`$scrubCarryDropped`). The held bytes are noted first
// (`$scrubNoteDropped`); then, until a refusal is recorded, when a
// registered value ends among the rest, the refusal a later release or
// cut would have made is recorded for the exit (`$scrubRefusedRelease`). The rest may be any
// length, so it is scanned at most 8,192 bytes at a time: the last 4,095 bytes before each piece
// (the held tail first), then the new bytes, so a value that crosses a
// piece's edge is found whole (no needle is longer than 4 KiB). A scan that throws records the
// refusal (fail closed). The scanned bytes' last 4,095 become the held bytes, as context.
function $scrubNoteRest(u8, offset, taken, length) {
  const heldLength = $scrubHeldLength[0];
  if (heldLength > 0) $scrubNoteDropped(heldLength);
  if ($scrubRefusedRelease !== 0) return;
  $scrubEmittedLength = 0;
  // The room is made, and the held tail copied in, inside the recovery
  // block, so a failed allocation records the refusal and returns as a
  // failed scan does.
  let scan = null;
  let reached = 0;
  try {
    if ($scrubRestRoom === null) $scrubRestRoom = new $Uint8ArrayCtor($scrubHoldLimit);
    scan = $scrubRestRoom;
    const held = $scrubHeld[0];
    let keep = heldLength > $scrubCutKeeps ? $scrubCutKeeps : heldLength;
    reached = keep;
    for (let i = 0; i < keep; i++) scan[i] = held[heldLength - keep + i];
    let at = taken;
    while (at < length) {
      let take = length - at;
      const room = $scrubHoldLimit - keep;
      if (take > room) take = room;
      for (let i = 0; i < take; i++) scan[keep + i] = u8[offset + at + i];
      at += take;
      const total = keep + take;
      if (total > reached) reached = total;
      const runs = $scrubRuns($scrubSet(), scan, total);
      if ($scrubEndsPast(runs, keep)) {
        $scrubRefusedRelease = 1;
        return;
      }
      keep = total > $scrubCutKeeps ? $scrubCutKeeps : total;
      // An indexed copy, not `copyWithin`, which a program could replace
      // to read the room through `this`. The source
      // starts past the target, so a forward copy is safe.
      const from = total - keep;
      for (let i = 0; i < keep; i++) scan[i] = scan[from + i];
    }
    // The scanned bytes' last `keep`, the held tail first, become the held
    // bytes, which `$scrubAfterFailure` keeps as context.
    if ($scrubHeld[0] === null || $scrubRunHeld[0] === null) {
      $scrubHeld[0] = new $Uint8ArrayCtor($scrubHoldLimit);
      $scrubRunHeld[0] = new $Uint8ArrayCtor($scrubHoldLimit);
    }
    $scrubDropContext(0, heldLength);
    const into = $scrubHeld[0];
    for (let i = 0; i < keep; i++) into[i] = scan[i];
    $scrubHeldLength[0] = keep;
    $scrubContext[0] = keep;
    $scrubPatternFrom[0] = keep;
  } catch (e) {
    if ($scrubRefusedRelease === 0) $scrubRefusedRelease = 5;
  } finally {
    // An indexed wipe, not `fill`.
    if (scan !== null) for (let i = 0; i < reached; i++) scan[i] = 0;
  }
}

// Native's `windowDrop`: how many held bytes to drop once bytes up to
// `written` went out and the scan goes on at `from`: never one the scan
// still needs (32 before `from`), never one not yet written, and never one
// of the last 4,095 held bytes, written or not. That window, the same
// whatever the bytes are, is context for the next scan, so a registered
// value that crosses a release is found there.
function $scrubWindowDrop(from, written, length) {
  let drop = from - 32;
  if (written < drop) drop = written;
  const window = length - $scrubCutKeeps;
  if (window < drop) drop = window;
  return drop < 0 ? 0 : drop;
}

// After a release: the bytes through `accounted` went out (or were
// refused) and are context now; the first `drop` held bytes go, and the
// context moves with them.
function $scrubKeepWindow(slot, accounted, drop) {
  $scrubDrop(slot, drop);
  const context = accounted - drop;
  $scrubContext[slot] = context < 0 ? 0 : context > $scrubHeldLength[slot] ? $scrubHeldLength[slot] : context;
}

// The first `count` held bytes of `slot` dropped, and the context with
// them.
function $scrubDropContext(slot, count) {
  $scrubDrop(slot, count);
  $scrubContext[slot] = 0;
  $scrubKeyOwed[slot] = 0;
  $scrubPatternFrom[slot] = 0;
}

// How many continuation bytes after `at` the private key among `spans`
// (triples) that ends there may still take, or 0: a key cut at its 8 KiB
// limit takes at most three past it (`$scrubCharEnd`), less those it took
// already. A key that ended at its closing line owes none (native's
// `keyOwes`).
function $scrubKeyOwes(spans, at) {
  for (let i = 0; i + 2 < spans.length; i += 3) {
    if (spans[i + 1] !== at || spans[i + 2] !== "private-key") continue;
    const past = at - spans[i] - 8192;
    if (past >= 0 && past < 3) return 3 - past;
  }
  return 0;
}

// Where a non-final release holding the private key at `key` ends: the
// start of the raw match chain the key belongs to.
// Starting at `key`, each raw match (`raw`, pass 1's triples) that starts
// at or before the end so far and ends past it overlaps what is held; the
// end moves back to its hold start, until no such match is left. A match's
// hold start is its own start, or, for a JSON field's match (whose span is
// its value), its field's opening quote (`$scrubFieldOpener`), so the next
// scan reads the field's name with its value. The end never goes before
// `from`, the context's start. So no group of pass 1's matches crosses the
// release, and the next scan reads the key with every match it overlaps,
// as the whole text does: for a key in a short token value, its field from
// the opener; for a key inside an outer token value that holds an inner
// field, the outer field, not the inner one nearer the key. The later passes matter where a match
// that ends before the key overlaps one that crosses it: of three keys ordered A.start <
// B.start < A.end < C.start < B.end, with C held, the first pass reaches
// B's start, and only the second reaches A's.
// On a non-final release, the start of that chain becomes the provisional
// release boundary. The opener search has a fixed byte-distance limit, the
// widest field the matcher accepts (`$scrubOpenerReach`), so it misses no
// accepted field; an earlier nearest-field search instead examined at
// most 128 quote or backslash bytes, so it could miss accepted fields beyond
// that cap. If the capped search found no field, the release limit
// remained at the key's start; a redaction group starting before that
// limit could still consume the key and retain the field's mark, and at a
// split another mark could follow.
// Cost: each raw match that crosses the end has its hold start found once
// (kept by index), by at most 177 matcher reads (each bounded as
// `$scrubFieldOpener` says); a pass over the matches repeats only while the
// end moves back, at most once per match, so a call costs at most the
// square of the raw match count in comparisons. It runs only when a key is
// held mid-line.
function $scrubChainStart(d, n, key, from, raw) {
  const holds = $scrubList();
  for (let i = 0; i + 2 < raw.length; i += 3) holds[holds.length] = -2;
  let end = key;
  let moved = true;
  while (moved) {
    moved = false;
    for (let i = 0, k = 0; i + 2 < raw.length; i += 3, k++) {
      if (raw[i] > end || raw[i + 1] <= end) continue;
      if (holds[k] === -2) {
        const opener = $scrubFieldOpener(d, n, raw[i], raw[i + 1], from);
        holds[k] = opener >= 0 ? opener : raw[i];
      }
      const h = holds[k] < from ? from : holds[k];
      if (h < end) {
        end = h;
        moved = true;
      }
    }
  }
  return end;
}

// How far before a JSON field's value its opening quote can be, as
// `$scrubMatchJson` reads a field, with q the quote's width (1, or 2
// escaped): the opening quote (q ≤ 2), the name (≤ 40), its closing quote
// (≤ 2), white space before the colon (≤ 65: a 64-byte limit, and an
// escape at byte 63 ends at 65), the colon (1), white space after it
// (≤ 65) and the value's opening quote (≤ 2): 177 bytes.
const $scrubOpenerReach = 177;

// The opening quote of the JSON field whose match (as `$scrubMatchJson`
// reads it in the first `n` bytes of `d`) is exactly `start` to `end`, from
// the quote or `\` bytes up to `$scrubOpenerReach` before `start`, nearest
// first and no further back than `from`; else -1. Each try is the
// matcher's own bounded read: a name of at most 40 bytes, two white-space
// runs of at most 65, the value to its end (at most the held bytes, under
// 4,095 + 8,192), and, for a short value, its inner search (a key's at most
// 8 KiB).
function $scrubFieldOpener(d, n, start, end, from) {
  const savedStart = $scrubFoundStart;
  const savedEnd = $scrubFoundEnd;
  const low = start - $scrubOpenerReach > from ? start - $scrubOpenerReach : from;
  let found = -1;
  for (let p = start - 1; p >= low && found < 0; p--) {
    const b = d[p];
    if (b !== 34 && b !== 92) continue;
    if ($scrubMatchJson(d, n, p) !== null && $scrubFoundStart === start && $scrubFoundEnd === end) found = p;
  }
  $scrubFoundStart = savedStart;
  $scrubFoundEnd = savedEnd;
  return found;
}

// How many continuation bytes the character the `length` held bytes of `d`
// end inside still needs, when a pattern match among `spans` (triples)
// covers to that end: its lead byte within the last three bytes says how
// long it is (two bytes from 0xc0, three from 0xe0, four from 0xf0), less
// those there. 0 when no match ends there, or the bytes end on a
// character's end (native's `markOwes`).
function $scrubMarkOwes(d, length, spans) {
  let ends = false;
  for (let i = 0; i + 2 < spans.length; i += 3) if (spans[i + 1] === length) ends = true;
  if (!ends) return 0;
  let i = length - 1;
  let back = 0;
  while (i >= 0 && back < 3) {
    const b = d[i];
    if ((b & 192) !== 128) {
      let need = 1;
      if (b >= 240 && b < 248) need = 4;
      else if (b >= 224 && b < 240) need = 3;
      else if (b >= 192) need = 2;
      const have = length - i;
      return need > have ? need - have : 0;
    }
    i--;
    back++;
  }
  return 0;
}

// The held bytes `start` to before `end` of `slot`, just taken: those that
// a mark still owes (`$scrubKeyOwed`: a key's cap or a final release's
// mark), continuation bytes (`10xxxxxx`) right after the context's end,
// become context, never written; the first byte that is not one ends what is owed (native's
// `takeOwed`).
function $scrubTakeOwed(slot, held, start, end) {
  let n = $scrubKeyOwed[slot];
  if (n <= 0) return;
  if ($scrubContext[slot] !== start) {
    $scrubKeyOwed[slot] = 0;
    return;
  }
  let i = start;
  while (n > 0 && i < end && (held[i] & 192) === 128) {
    i++;
    n--;
  }
  $scrubContext[slot] = i;
  if (i < end) n = 0;
  $scrubKeyOwed[slot] = n;
}

// Where each slot's pattern scan starts in its held bytes: past the
// window a release keeps for the registered set (`$scrubKeepWindow`), at
// the bytes that follow where the last release ended, or after a cut where
// `$scrubPatternCursor` puts it, so the fixed patterns are decided as they
// were before the window: a match the last release ended at leaves the
// next free to start (native's `scanFrom` and `scanFree`). After a cut,
// this cursor advances over crossing pattern spans, never solely because a
// registered run was redacted; this preserves the overlap-bearer case.
const $scrubPatternFrom = [0, 0];

// The fixed patterns of the held bytes from `from` up to `n`, as spans of
// the whole buffer, with `mask`'s coverage (registered runs and the marks a
// cut wrote; of the whole buffer, valid for its first `maskLength` bytes)
// as their boundaries. The coverage includes registered-run bytes and
// source bytes covered by previously written pattern marks. A copy, read
// by index: no method of the buffer's prototype is called.
function $scrubPatternsFrom(held, from, n, mask, maskLength) {
  if (from <= 0) return $scrubPatterns(held, n, mask, 0, maskLength);
  const part = new $Uint8ArrayCtor(n - from);
  for (let i = from; i < n; i++) part[i - from] = held[i];
  const spans = $scrubPatterns(part, n - from, mask, from, maskLength);
  $scrubShiftSpans(spans, from);
  // Pass 1's spans (`$scrubRawSpans`), shifted too where they are a list
  // of their own.
  if ($scrubRawSpans !== spans) $scrubShiftSpans($scrubRawSpans, from);
  return spans;
}

function $scrubShiftSpans(spans, by) {
  for (let i = 0; i + 2 < spans.length; i += 3) {
    spans[i] += by;
    spans[i + 1] += by;
  }
}

// The bytes of `spans` written as marks by a cut, up to `written` (where
// what it wrote ends), added to `slot`'s coverage. The coverage mask
// includes registered-run bytes and source bytes covered by previously
// written pattern marks, so a later scan reads a mark the cut wrote past
// its keep point as a mark, whichever pass found it, and a pattern glued
// to it is free as in the whole text. Only the plain cut calls it. A release scans through
// upto and resumes at its selected end; a final release need not end at a
// newline, and a non-final private-key or pending-JSON hold can select an
// earlier end. Past that end it marks only bytes of registered runs,
// which the coverage holds already (`$scrubBoundaries`), or of a group
// that crosses a held key's start, which takes in the key's own span, so
// pass 1 finds those bytes again from the key; the output is unchanged
// without the call. A key-holding cut clips redaction at the key and
// resumes there.
function $scrubCoverWritten(slot, spans, written) {
  const covered = $scrubRunHeld[slot];
  for (let i = 0; i + 2 < spans.length; i += 3) {
    const to = spans[i + 1] < written ? spans[i + 1] : written;
    for (let k = spans[i] < 0 ? 0 : spans[i]; k < to; k++) covered[k] = 1;
  }
}

// `slot`'s coverage (`$scrubRunHeld`) with `runs`, the runs this scan
// found in its first `length` held bytes, merged in. The coverage mask
// includes registered-run bytes and source bytes covered by previously
// written pattern marks.
function $scrubBoundaries(slot, runs, length) {
  const covered = $scrubRunHeld[slot];
  for (let r = 0; r + 1 < runs.length; r += 2) {
    const to = runs[r + 1] > length ? length : runs[r + 1];
    for (let i = runs[r] < 0 ? 0 : runs[r]; i < to; i++) covered[i] = 1;
  }
  return covered;
}

// Whether one of the runs (pairs: start, end) ends past `at`.
function $scrubEndsPast(runs, at) {
  for (let r = 0; r + 1 < runs.length; r += 2) if (runs[r + 1] > at) return true;
  return false;
}

// The 8 KiB cut of `slot`'s held line: the whole buffer scanned, all
// before its last 4,095 bytes out, a match that starts before the cut out
// whole as its mark. The last 4,095 bytes stay held whatever went out,
// those a mark already covered as context (`$scrubContext`), so a value
// that starts among them and ends past the buffer is still found. On
// standard output a registered value that ends past the context refuses
// the buffer: nothing of it is written, and its last 4,095 bytes stay as
// context, never written (native's `cut`).
function $scrubCut(fd, slot, writer) {
  const held = $scrubHeld[slot];
  const length = $scrubHeldLength[slot];
  const limit = length - $scrubCutKeeps;
  const set = $scrubSet();
  const context = $scrubContext[slot];
  const runs = $scrubRuns(set, held, length);
  if (slot === 0) {
    // The bytes that went out, with the held ones after them
    // (`$scrubEmittedTo`).
    if ($scrubEndsPast(runs, context) || $scrubEmittedTo(set, slot, length) >= 0) {
      $scrubDrop(slot, limit);
      $scrubContext[slot] = $scrubCutKeeps;
      return $scrubRefused;
    }
    // Context that reaches past the cut (a refused value's bytes, kept as
    // context) was dealt with already: nothing before the cut is left to
    // write, and the context past it stays, never written (native's `cut`). No writer is
    // ever called with a negative count.
    if (context >= limit) {
      $scrubDrop(slot, limit);
      return 0;
    }
    const code = $scrubSent(fd, slot, held, context, limit - context, writer);
    $scrubDropContext(slot, limit);
    return code;
  }
  const bounds = $scrubBoundaries(slot, runs, length);
  const spans = $scrubPatternsFrom(held, $scrubPatternFrom[slot], length, bounds, length);
  const rawSpans = $scrubRawSpans;
  // A private key that runs to the buffer's end, short of its 8 KiB, is
  // held from its own start (native's `keyHold` does): out up to
  // the key, a group that crosses it marked only up to it, and the key
  // stays held, so no cut ends a key that `find` covers further. The key is
  // pass 1's, whichever span of the union is last.
  // Hold decisions use pass 1's spans; matches added by the written-text
  // check cannot cancel a raw private-key hold.
  const key = $scrubKeyHold(rawSpans, length);
  const inner = key > 0 && length - key < 8192 ? -1 : $scrubInnerKey(held, length, rawSpans);
  if (key > 0 && length - key < 8192) {
    const upToKey = $scrubRedact(held, key, key, context, runs, spans);
    const keyCount = $scrubOutLength;
    const drop = key > limit ? limit : key;
    $scrubPatternFrom[slot] = key;
    $scrubKeepWindow(slot, $scrubConsumed, drop);
    return writer(fd, upToKey, 0, keyCount) ? 0 : 1;
  }
  const out = $scrubRedact(held, length, limit, context, runs, spans);
  const count = $scrubOutLength;
  $scrubCoverWritten(slot, spans, $scrubConsumed);
  // The last 4,095 bytes stay; those a mark covered are context. After a
  // cut, this cursor advances over crossing pattern spans, never solely
  // because a registered run was redacted; this preserves the
  // overlap-bearer case. It reads
  // pass 1's spans only, so a match only the written text's check gives never
  // moves it past a raw match's start that the next scan still needs.
  $scrubPatternFrom[slot] = $scrubPatternCursor(rawSpans, limit, $scrubPatternFrom[slot]);
  // The inner key `$scrubInnerKey` found: the next scan goes on from its
  // start, what went out staying context, and the held bytes keep the 32
  // before it (`$scrubWindowDrop`, native's `windowDrop`).
  let drop = limit;
  if (inner >= 0 && inner < $scrubPatternFrom[slot]) {
    $scrubPatternFrom[slot] = inner;
    drop = $scrubWindowDrop(inner, $scrubConsumed, length);
  }
  // A key cut at its 8 KiB whose mark the buffer's end stops short of
  // `$scrubCharEnd`'s three continuation bytes owes the rest: the
  // continuation bytes that come next, up to that count and only while
  // they are continuation bytes, are taken as context that never goes out
  // (`$scrubTakeOwed`), as the whole text's key ends after them (native's
  // `keyOwes`).
  const owed = $scrubConsumed !== length ? 0 : $scrubKeyOwes(rawSpans, length) || $scrubKeyOwes(spans, length);
  $scrubDrop(slot, drop);
  $scrubContext[slot] = $scrubConsumed - drop;
  $scrubKeyOwed[slot] = owed;
  return writer(fd, out, 0, count) ? 0 : 1;
}

// Returns the start of the earliest raw private-key span ending at `end`,
// or -1; this helper does not distinguish an incomplete key from a closing
// END or the cap. A release or a cut holds the bytes from there. Every span is read,
// not only the last.
function $scrubKeyHold(raw, end) {
  let key = -1;
  for (let i = 0; i + 2 < raw.length; i += 3) {
    if (raw[i + 2] === "private-key" && raw[i + 1] === end && (key < 0 || raw[i] < key)) key = raw[i];
  }
  return key;
}

// A cut whose buffer ends where a private key reaches its 8 KiB limit
// (pass 1's span `start` to `length`, no END line) cannot see a key that
// opens inside it and runs on past the buffer: the whole text finds that
// key as a match reaching past the first (`$scrubReaching`), but in the
// buffer it ends at the buffer's end, no further than the first, so it is
// not given, and the cut's cursor then passes it. So the buffer is scanned once more after that
// key's start for a private key that this scan sees running to the buffer's
// end, short of its limit; the cut's next scan goes on from that key's
// start, what went out staying context: the key is read whole, and only
// what of it lies past the context goes out, as its mark. Only a key of
// another label or level than the first counts (`$scrubSameLabel`
// false): a chain of keys of one label is the cut's pinned gap. Gives that
// key's start, else -1 (native's `limitKey` and the probe in `cut`).
// Cost: one more scan of at most the buffer per key of the first's label
// that runs to the buffer's end (each scan starts past the last one's key),
// only on a cut that ends a key at its limit with no key held.
function $scrubInnerKey(held, length, raw) {
  let outer = -1;
  for (let i = 0; i + 2 < raw.length; i += 3) {
    if (raw[i + 2] === "private-key" && raw[i + 1] === length && length - raw[i] >= 8192 && (outer < 0 || raw[i] < outer)) outer = raw[i];
  }
  if (outer < 0 || outer + 1 >= length) return -1;
  // The probe can return only an opener of another label or level. Prove
  // that one exists before rescanning suffixes. Every possible byte start
  // is checked with the real header parser; skipping a valid opener merely
  // because it resembles a BEGIN would lose the overlap contract. When all
  // parsed headers have the outer label/level, the answer is necessarily -1.
  // This bounded header walk avoids a full suffix scan for every member of
  // a same-label chain (and the repeated copying of those suffixes).
  let another = false;
  for (let at = outer + 1; at < length; at++) {
    if (held[at] === 45 && $scrubPemHeaded(held, length, at) >= 0 && !$scrubSameLabel(held, length, outer, at)) {
      another = true;
      break;
    }
  }
  if (!another) return -1;
  // A key of the first's label that the scan sees running to the end is the
  // chain's, not the inner key: the scan goes on past its start, so a key
  // of another label behind it is still found (native's probe in `cut`).
  let from = outer + 1;
  while (from < length) {
    const part = new $Uint8ArrayCtor(length - from);
    for (let i = from; i < length; i++) part[i - from] = held[i];
    const inner = $scrubKeyHold($scrubFind(part, length - from), length - from);
    if (inner < 0 || length - (inner + from) >= 8192) return -1;
    if (!$scrubSameLabel(held, length, outer, inner + from)) return inner + from;
    from = inner + from + 1;
  }
  return -1;
}

// Where the pattern scan goes on after a cut at `at`: past each pattern
// match that starts before it and ends past it, else `at`, and never
// before `from`, where the last scan began. After a cut, this cursor
// advances over crossing pattern spans, never solely because a registered
// run was redacted; this preserves the overlap-bearer case. Unlike
// native's `cursorAt`, it sees match spans only, not attempt starts.
function $scrubPatternCursor(spans, at, from) {
  let to = at < from ? from : at;
  for (let i = 0; i + 2 < spans.length; i += 3) if (spans[i] < to && spans[i + 1] > to) to = spans[i + 1];
  return to;
}

// The first `count` held bytes of `slot` dropped, the rest moved first,
// and the context with them: what of it is left stays context (native's
// `dropHeld`). A caller that sets the context itself
// sets it after.
function $scrubDrop(slot, count) {
  const held = $scrubHeld[slot];
  const length = $scrubHeldLength[slot];
  const n = count > length ? length : count;
  const covered = $scrubRunHeld[slot];
  for (let i = 0; i < length - n; i++) {
    held[i] = held[n + i];
    covered[i] = covered[n + i];
  }
  for (let i = length - n; i < length; i++) covered[i] = 0;
  $scrubHeldLength[slot] = length - n;
  const context = $scrubContext[slot] - n;
  $scrubContext[slot] = context < 0 ? 0 : context;
  const from = $scrubPatternFrom[slot] - n;
  $scrubPatternFrom[slot] = from < 0 ? 0 : from;
}

// `fd`'s held partial line out whole through `writer`, as native's
// `lsc.scrub_release`: its code.
function $scrubReleaseHeld(fd, writer) {
  if (!$scrubOn()) return 0;
  const slot = $scrubSlot(fd);
  if (slot === 0 && $stdioOutFailed) return $scrubAfterFailure(0);
  if (slot === 1 && $scrubErrLost) {
    const lost = $scrubHeldLength[1] > $scrubContext[1];
    if ($scrubHeldLength[1] > 0) $scrubDropContext(1, $scrubHeldLength[1]);
    return lost ? 1 : 0;
  }
  if (slot < 0 || $scrubHeldLength[slot] <= $scrubContext[slot]) return 0;
  $scrubTakeBegin();
  let code = 0;
  try {
    code = $scrubRelease(fd, slot, $scrubHeldLength[slot], true, writer);
  } catch (e) {
    code = $scrubTakeFailed(slot);
  } finally {
    $scrubTakeEnd();
  }
  return code;
}

// How long a timed stdin read's release (`$scrubReleaseNow`) may drain
// for task `t`: until the read's own `deadline` or, if earlier, the
// deadline of a `within` whose stop reaches `t`, and not at all once `t`
// was asked to stop. A `within`'s timer waits on a task
// whose stop reaches `t` when that task is `t` or a task that started it
// (its owners), or when its `inner` link (`$spawnWithin`), followed on,
// leads to one that does, as for `within(ms: 100, within(ms: 60000,
// read()))`, whose inner wrapper and reader are siblings. The release can't process task
// cancellation while draining, so it ends by the time such a deadline would stop the read.
function $scrubDrainUntil(t, deadline) {
  if (deadline === null) return null;
  if (t.stop) return $now();
  const reach = $scrubList();
  const reaches = (x) => {
    for (let k = 0; k < reach.length; k++) if (reach[k] === x) return true;
    return false;
  };
  const addOwners = (x) => {
    for (let a = x; a !== null && a !== undefined && !reaches(a); a = a.owner) reach[reach.length] = a;
  };
  addOwners(t);
  let grew = true;
  while (grew) {
    grew = false;
    for (let tm = $timerHead; tm !== null; tm = tm.next) {
      const w = tm.wait;
      if (w === null || reaches(w)) continue;
      for (let x = w.inner; x !== null && x !== undefined; x = x.inner) {
        if (reaches(x)) {
          addOwners(w);
          grew = true;
          break;
        }
      }
    }
  }
  for (let tm = $timerHead; tm !== null && tm.deadline < deadline; tm = tm.next) {
    if (tm.wait !== null && reaches(tm.wait)) return tm.deadline;
  }
  return deadline;
}

// A release during the run (native's `lsc.stdio_release_all`,
// `lsc.stdio_release_all_within` and `lsc.stdio_release_within`; a
// Writer's flush there is an empty Stream write): `fd`'s held line, or
// both, standard output's first, with `fd` 0. Its writes are
// recorded as any write is; a refusal, with no call to give it to, makes
// the exit status 1 (`$scrubAtExit`).
function $scrubReleaseNow(fd, until) {
  if (!$scrubOn()) return;
  // A release counts toward the bound: its bytes, at most a held line a descriptor, join the queue
  // under the bound; over it, a timed stdin read's release (`until`: the read's
  // deadline, or the earlier deadline of a `within` whose stop reaches the
  // reader, `$scrubDrainUntil`) drains until then, and any other release (an untimed or ended read, a
  // secret read, a child start, a close) drains nothing; what is still
  // over the bound is dropped and recorded, so repeated releases can't
  // grow the queue past the bound. The synchronous release observes the
  // read's deadline, but cannot process task cancellation while draining.
  $scrubReleasing = true;
  $scrubReleaseUntil = until === undefined ? null : until;
  for (let d = 1; d <= 2; d++) {
    if (fd !== 0 && fd !== d) continue;
    const code = $scrubReleaseHeld(d, $scrubRecorded);
    if (code === $scrubRefused && $scrubRefusedRelease === 0) $scrubRefusedRelease = d;
  }
  $scrubReleasing = false;
  $scrubReleaseUntil = null;
  $scrubSignalsFollow();
}


// At `main`'s end (`$stdioStatus`): both held lines out, as native's
// `lsc.stdio_exit_status` releases them, each write's failure recorded
// before the status is reckoned. The descriptor whose release was
// refused, at exit or during the run, or 0.
function $scrubAtExit() {
  if (!$scrubOn()) return 0;
  // The first refusal recorded during the run stays the exit's, as
  // native's record keeps its first word (`noteRefused`).
  // A release here can record a refusal itself while it returns a failure
  // (`$scrubAfterFailure` behind a failed write of standard output), so
  // the record is read again after each release, before its own code, and
  // the earliest stays.
  let refused = $scrubRefusedRelease;
  const out = $scrubReleaseHeld(1, $scrubRecorded);
  if (refused === 0) refused = $scrubRefusedRelease;
  if (out === $scrubRefused && refused === 0) refused = 1;
  const err = $scrubReleaseHeld(2, $scrubRecorded);
  if (refused === 0) refused = $scrubRefusedRelease;
  if (err === $scrubRefused && refused === 0) refused = 2;
  $scrubSignalsFollow();
  return refused;
}

// ---------------------------------------------------------------------
// The ordered writer of descriptors 1 and 2, as
// native's owed output: a Stream's write, once the queue has room for it
// (`$scrubWaitRoom`), is scanned, and the bytes it releases go out by
// direct writes on this thread (on a terminal, through node's `fs.write`,
// as on main), first to last, tried again on a backed-off
// host timer while the reader stalls (`$scrubArmRetry`). On an inherited
// descriptor in blocking mode a direct write waits in the kernel instead,
// and blocks the program meanwhile (the doc's gaps). While any is
// queued, every other route's bytes for that descriptor join the queue
// behind them (`$scrubRecorded`), as do a route's bytes that the
// descriptor can't take at once (EAGAIN: `$scrubWriteOrQueue`), so the
// bytes leave in the order the program wrote them. The released bytes
// belong to the descriptor: a write whose deadline passes or whose task is
// asked to stop gives its task its answer at once, and its bytes still go
// out, as native's owed output does. A fatal stop drops the queue; a close
// waits for its descriptor's queue, then retires the descriptor.

// Each slot's queue: its first op (tried by direct writes, or in flight
// through `fs.write`: a signal's release or a terminal's Stream write)
// and its last.
const $scrubQueueHead = [null, null];
const $scrubQueueTail = [null, null];
// The bytes each slot's queue holds, and the bound a Stream's write
// waits under before the scrub takes it: native's owed output, `owedCap` in
// runtime/scrub.lsc. A Stream's write parks its task, unscanned, while the queue holds the
// bound or more; one write's own bytes are taken whole, where native
// takes them 4,096 at a time. A route's synchronous write (print, log)
// can't park: over the bound it drains the queue itself, on this thread
// (`$scrubDrainOverBound`), where that is safe, and else is dropped and
// recorded (`$scrubDropped`, the bound's rule).
const $scrubQueuedBytes = [0, 0];
const $scrubQueueBound = (8192 + 4096) * 25;
// Each slot's Stream writes waiting for room, first to last
// (`$scrubWaitRoom`).
const $scrubRoomWaiters = [$scrubList(), $scrubList()];
// A run of a slot's room waiters under way, a flag per slot, so a run of
// one descriptor's waiters never stops the other's. A run asked for meanwhile for the same slot
// has nothing to add: the run under way walks the live list, sees waiters added since, and checks
// the bound after each.
const $scrubRoomRunning = [false, false];

// One queued write: its task (null once answered, or for another route's
// bytes), its Stream (null for another route's), its descriptor and
// bytes, how many of the program's bytes the scrub took for it (a
// Writer's count), whether it is a Writer's write, and its deadline timer.
function $ScrubOp(task, stream, fd, view, length, taken, some) {
  this.task = task;
  this.qStream = stream;
  this.qFd = fd;
  this.qView = view;
  this.qAt = 0;
  this.qEnd = length;
  this.qTaken = taken;
  this.qSome = some;
  this.qTimer = null;
  this.qNext = null;
  // Written by direct writes on this thread, a route's bytes and, on a
  // pipe or socket, a Stream's, so a route over the bound can drain the
  // queue itself. Two writes go through node's asynchronous `fs.write` instead
  // and are in flight (`qInFlight`) until their callback comes: a signal's
  // release (`$scrubEnqueued`), so a blocking descriptor can't hold its
  // deadline, and a terminal's Stream write (`$scrubStreamWrite`), so its
  // deadline and stop work; a route over the bound behind either is
  // dropped (`$scrubDropped`).
  this.qDirect = true;
  this.qInFlight = false;
}
$ScrubOp.prototype = $NoProto;

function $scrubQueued(fd) {
  const slot = $scrubSlot(fd);
  return slot >= 0 && $scrubQueueHead[slot] !== null;
}

// Whether a Stream's close of `fd` waits for its queue: writes then are
// dropped, as after a close.
const $scrubRetiring = [false, false];
function $scrubRetiringFd(fd) {
  const slot = $scrubSlot(fd);
  return slot >= 0 && $scrubRetiring[slot];
}

// Whether either descriptor's queue holds a write.
function $scrubPending() {
  return $scrubQueueHead[0] !== null || $scrubQueueHead[1] !== null;
}

// `f`, once both queues are empty (the exit status, a child's start, a
// signal), or once `slot`'s own is (a close, a flush): at once when it is. Gives the record
// `$scrubRunDrained` calls `f` through, whose `cancelled` voids it.
let $scrubDrained = $scrubList();
function $scrubAfterQueues(f) {
  return $scrubAfterQueue(-1, f);
}

function $scrubAfterQueue(slot, f) {
  const waiter = { __proto__: null, slot, f, cancelled: false, timer: null };
  if (slot < 0 ? !$scrubPending() : $scrubQueueHead[slot] === null) {
    f();
    return waiter;
  }
  $scrubDrained[$scrubDrained.length] = waiter;
  return waiter;
}

// A queue just emptied: each waiting `f` whose queues are empty now, first
// to last; the others go on waiting.
function $scrubRunDrained() {
  let ran = true;
  while (ran) {
    ran = false;
    const waiting = $scrubDrained;
    $scrubDrained = $scrubList();
    for (let i = 0; i < waiting.length; i++) {
      const w = waiting[i];
      const empty = w.slot < 0 ? !$scrubPending() : $scrubQueueHead[w.slot] === null;
      if (w.cancelled) continue;
      if (!empty) {
        $scrubDrained[$scrubDrained.length] = w;
        continue;
      }
      ran = true;
      w.f();
    }
  }
}

// A Writer's explicit flush (compiler/lsc/js_gen.lsc, `releaseHeld`),
// with the switch on: native's empty Stream write of `h`. The held line of
// standard output or error goes out behind its queue, and the task gets
// that write's answer: null, or its `IoError`, a refusal's included (unit
// 4 types it `SecretInOutputError`), which fails the Writer. Another Stream's flush waits for no
// queue of the scrub's.
function $scrubFlushWrite(h) {
  const t = $current;
  const s = $streamOf(h);
  t.input = null;
  if (s.sSock !== null || (s.sFd !== 1 && s.sFd !== 2)) return $YIELD;
  if (s.sClosed || $stdioClosed(s.sFd)) {
    t.input = $ioError();
    return $YIELD;
  }
  $scrubWatchBegin(t, $scrubSlot(s.sFd));
  return $scrubStreamWrite(t, s, new $Uint8ArrayCtor(0), 0, false, null);
}

// A flush's watch: from its entry, the first failure of
// a write queued before it, whatever the flush waits through on the way
// (room under the queue's bound, `$scrubRoomWaiters`; the queue's drain,
// whose callbacks may run other tasks; or its own released bytes' write),
// which the flush then returns instead of success, as native's flush
// returns the failure of the owed bytes it pays. `last` is the write
// queued last at entry; ends of writes up to it are recorded
// (`$scrubWatchOpEnded`), and the flush's answer reads the watch once
// (`$scrubWatchAnswer`). A flush unlinks its watch when it returns, times
// out, or is cancelled (`$scrubWatchUnlink`), so the list holds only the
// watches of flushes still waiting.
let $scrubWatches = $scrubList();
function $scrubWatchBegin(t, slot) {
  $scrubWatchUnlink(t);
  if (slot < 0 || $scrubQueueTail[slot] === null) return;
  const w = { __proto__: null, t, slot, last: $scrubQueueTail[slot], failure: null };
  $scrubWatches[$scrubWatches.length] = w;
}

// `t`'s watch, if it has one, taken out of the list.
function $scrubWatchUnlink(t) {
  if ($scrubWatches.length === 0) return null;
  let found = null;
  const rest = $scrubList();
  for (let i = 0; i < $scrubWatches.length; i++) {
    const w = $scrubWatches[i];
    if (w.t === t) found = w;
    else rest[rest.length] = w;
  }
  if (found !== null) $scrubWatches = rest;
  return found;
}

// A queued write of `slot` ended, with `failure` or null: each watch of
// the slot still within its writes keeps its first failure.
function $scrubWatchOpEnded(slot, op, failure) {
  for (let i = 0; i < $scrubWatches.length; i++) {
    const w = $scrubWatches[i];
    if (w.slot !== slot || w.last === null) continue;
    if (failure !== null && w.failure === null) w.failure = failure;
    if (w.last === op) w.last = null;
  }
}

// `answer`, a flush's own (null, a count, or an error), unless it is no
// error and the flush's watch saw an earlier write fail: then that
// failure. The watch is unlinked.
function $scrubWatchAnswer(t, answer) {
  const w = $scrubWatchUnlink(t);
  if (w === null) return answer;
  if ((answer === null || typeof answer === "bigint") && w.failure !== null) return w.failure;
  return answer;
}

// An empty Stream write's (`s`) waits under its `deadline`, which ends it
// with "timed out", recorded as a timed-out Stream write is; a flush's has none. A write queued
// before the wait that failed (EPIPE, say) gives the wait its error, as native's flush returns the
// failure of the owed bytes it pays.
function $scrubWaitSlot(t, slot, deadline, s) {
  if (slot < 0 || $scrubQueueHead[slot] === null) return $RESUME;
  $hostStart(t, false);
  const waiter = $scrubAfterQueue(slot, () => {
    $timeoutStop(waiter.timer);
    $hostEnd(t, false);
    t.input = $scrubWatchAnswer(t, t.input);
    $hostWake(t);
  });
  if (deadline !== undefined && deadline !== null) {
    waiter.timer = $timeoutArm(deadline, () => {
      if (waiter.cancelled) return;
      waiter.timer = null;
      $scrubDrainCancel(waiter);
      t.onCancel = null;
      t.cancelOn = null;
      $hostEnd(t, false);
      $scrubWatchUnlink(t);
      $stdioStreamFailed(s, false, "timed out");
      t.input = $ioTimedOut();
      $hostWake(t);
    });
  }
  t.onCancel = $scrubWaitCancel;
  t.cancelOn = waiter;
  return $PARK;
}

function $scrubWaitCancel(t, waiter) {
  if (waiter.cancelled) return;
  $scrubWatchUnlink(t);
  $scrubDrainCancel(waiter);
  $hostEnd(t, false);
  $hostWake(t);
}

// A wait for a queue to drain that ended some other way (a stop, a
// deadline): voided, its timer stopped and its callback dropped, and taken
// out of the waiting list at once.
function $scrubDrainCancel(waiter) {
  waiter.cancelled = true;
  $timeoutStop(waiter.timer);
  waiter.timer = null;
  waiter.f = null;
  const rest = $scrubList();
  for (let i = 0; i < $scrubDrained.length; i++) if ($scrubDrained[i] !== waiter) rest[rest.length] = $scrubDrained[i];
  $scrubDrained = rest;
}

// `op` at the queue's end; it starts at once when the queue was empty. It
// counts as a host operation that needs node's event loop until it ends.
function $scrubEnqueue(op) {
  const slot = $scrubSlot(op.qFd);
  $loopPending += 1;
  $scrubQueuedBytes[slot] += op.qEnd;
  if ($scrubQueueTail[slot] === null) {
    $scrubQueueHead[slot] = op;
    $scrubQueueTail[slot] = op;
    $scrubPump(slot);
    $scrubSignalsFollow();
    return;
  }
  $scrubQueueTail[slot].qNext = op;
  $scrubQueueTail[slot] = op;
  $scrubSignalsFollow();
}

// A copy of the `length` bytes of `u8` from `offset`, as a write's view.
function $scrubCopy(u8, offset, length) {
  const buffer = new $ArrayBufferCtor(length);
  const copy = new $Uint8ArrayCtor(buffer);
  for (let i = 0; i < length; i++) copy[i] = u8[offset + i];
  return new $ioDataView(buffer);
}

// The queue's first write, started (or restarted after a short write or a
// full pipe), or failed at once where its descriptor is gone: defensive,
// since a close waits for its descriptor's queue before it retires it.
function $scrubPump(slot) {
  // A loop, not a recursion, through writes that fail at once, so a deep
  // queue can't overflow the stack.
  for (;;) {
    const op = $scrubQueueHead[slot];
    if (op === null || op.qInFlight) return;
    const closed = $stdioClosed(op.qFd);
    // After a failed write of standard output (`$stdioOutFailed`) or
    // standard error (`$scrubErrLost`), what is queued behind it is dropped
    // unwritten and fails, as native's owed output after a failure
    // (`afterFailure`): the emitted history counted it as gone out, so
    // writing it after a gap could complete a value no scan saw whole.
    if (slot === 1 && $scrubErrLost && !closed) {
      // An intentional history drop is no host failure of stderr: fail
      // its waiter, but leave the quiet exit note usable.
      $scrubOpEnd(slot, op, $ioErrorOf($scrubErrError), $errorCode($scrubErrError) === "EPIPE", $osErrorMessage($scrubErrError), false, false);
      continue;
    }
    if (slot === 0 && $stdioOutFailed && !closed) {
      $scrubOpEnd(slot, op, $ioErrorOf($stdioOutError), false, "I/O failed", false);
      continue;
    }
    if (!closed && op.qDirect) {
      // A route's or a Stream's bytes: direct writes until the descriptor
      // takes no more. What is left waits for the next try
      // (`$scrubDirectRetry`): a route's write, a drain over the bound, or
      // the retry timer.
      const done = $scrubDirectWrite(op);
      if (done === 0) {
        $scrubArmRetry();
        return;
      }
      if (done < 0) {
        const e = $writeError;
        // A failed direct write of standard output marks it failed, as a
        // failed `fs.write` does (`$scrubWritten`), whatever went out before
        // it, so nothing queued or written after it goes out.
        if (op.qFd === 1) $stdioOutFails(e);
        if (op.qFd === 2) $scrubKeepErrError(e);
        $scrubOpEnd(slot, op, $ioErrorOf(e), e !== null && $errorCode(e) === "EPIPE", $osErrorMessage(e), false);
        continue;
      }
      $scrubOpEnd(slot, op, null, false, "", false);
      continue;
    }
    if (!closed) {
      try {
        op.qInFlight = true;
        $fsWrite(op.qFd, op.qView, op.qAt, op.qEnd - op.qAt, null, (err, written) => {
          op.qInFlight = false;
          $scrubWritten(slot, op, err, written);
          $scrubAfterCallback();
        });
        return;
      } catch (e) {
        op.qInFlight = false;
        // Fails below.
      }
    }
    if (!closed && op.qFd === 1) $stdioOutFails(null);
    $scrubOpEnd(slot, op, closed ? null : $ioError(), false, "I/O failed", false);
  }
}

// `op`'s bytes by direct writes: 1 once all went, 0 when the descriptor
// takes no more for now (EAGAIN), -1 for a failure (in `$writeError`). On
// an inherited descriptor in blocking mode a write waits in the kernel
// instead (the doc's gaps).
function $scrubDirectWrite(op) {
  while (op.qAt < op.qEnd) {
    let n;
    try {
      n = $fsWriteSync(op.qFd, op.qView, op.qAt, op.qEnd - op.qAt, null);
    } catch (e) {
      if ($errorCode(e) === "EAGAIN") return 0;
      $writeError = e;
      return -1;
    }
    if (typeof n !== "number" || n <= 0) {
      $writeError = null;
      return -1;
    }
    op.qAt += n;
    $scrubDirectWritten += n;
  }
  return 1;
}

// Whether a queue's first write goes by direct writes and waits for the
// descriptor to take more (anything but a write in flight through
// `fs.write`: a signal's release or a terminal's Stream write).
function $scrubDirectStalled() {
  for (let slot = 0; slot < 2; slot++) {
    const op = $scrubQueueHead[slot];
    if (op !== null && op.qDirect && !op.qInFlight) return true;
  }
  return false;
}

// Tries each queue's first write again (`$scrubPump`).
function $scrubDirectRetry() {
  if ($scrubQueueHead[0] !== null) $scrubPump(0);
  if ($scrubQueueHead[1] !== null) $scrubPump(1);
}

// While queued bytes wait for their reader (a direct write that got
// EAGAIN, the idle scheduler's turn, `$hostIdle`, and the end of a
// callback of node's `fs.write`, a signal's release or a terminal's Stream
// write): a host timer
// (`$setTimeout`, captured at load as the runtime's other built-ins,
// jsgen-runtime-timers.js), backed off from 1 to 16 ms, for the next
// try, so node's event loop runs on and the scrub's signal listeners stay
// able to run
// (no mutable global,
// not no timer). The listeners come off only before the exit's note and
// around a drain over the bound (`$scrubDrainOverBound`).
let $scrubRetryArmed = null;
// The wait doubles, 1, 2, 4, 8 and 16 ms, while a try writes nothing, and
// is 1 ms again once one writes, so a
// long stall costs at most about 60 wakes a second.
let $scrubRetryMs = 1;
let $scrubDirectWritten = 0;
// The timer only where node can run it. A node timer's dispatch writes
// array indices into an internal array that inherits from
// `Array.prototype` (node's `pushAsyncContext`). An inherited index can
// interfere with those writes. Conservatively avoid the timer whenever
// an own array index exists on `Array.prototype`, even a harmless
// accessor (lib_gzip's poisoned runs are one such program). There the
// stalled bytes are waited for on this thread, as main's writer waits (`$writeAllRaw`),
// with the scrub's listeners off, as a drain over the bound runs
// (`$scrubDrainOverBound`). The cost: in such a program a signal during
// that wait ends it as on main, and the queued bytes and any held line
// are lost, with no release; signal liveness for queued bytes is given
// up there. Everywhere else the timer keeps the listeners on while the
// queue waits. Check all own property names,
// including non-enumerable ones, for canonical array indices (0 through
// 4294967294). Enumerate properties, not `length`: one sparse high index
// must not require billions of lookups. This runs once each time
// `$scrubArmRetry` would arm the timer (once per retry, at most about 60
// a second in a long stall, after the armed and stalled checks; never
// per byte or per write). Property values and accessors are not read..
function $scrubTimerSafe() {
  const names = $ObjectGetOwnPropertyNames($ArrayProto);
  for (let i = 0; i < names.length; i++) {
    const name = names[i];
    const index = $Number(name);
    if ((index >>> 0) === index && index !== 4294967295 && "" + index === name) return false;
  }
  return true;
}

// The stalled queues written out on this thread (`$scrubArmRetry`).
let $scrubBlockDraining = false;
function $scrubBlockDrain() {
  $scrubBlockDraining = true;
  $scrubSignalsPause();
  try {
    while (!$dead && $scrubDirectStalled()) {
      const before = $scrubDirectWritten;
      $scrubDirectRetry();
      if ($scrubDirectWritten === before && $scrubDirectStalled()) $blockMs(1);
    }
  } finally {
    $scrubBlockDraining = false;
    $scrubSignalsResume();
  }
}

function $scrubArmRetry() {
  if ($scrubRetryArmed !== null || $scrubBlockDraining || !$scrubDirectStalled()) return;
  if (!$scrubTimerSafe()) return $scrubBlockDrain();
  $scrubRetryArmed = $setTimeout(() => {
    $scrubRetryArmed = null;
    if ($dead) return;
    const before = $scrubDirectWritten;
    $scrubDirectRetry();
    if ($scrubDirectWritten !== before || !$scrubDirectStalled()) $scrubRetryMs = 1;
    else if ($scrubRetryMs < 16) $scrubRetryMs *= 2;
    $scrubArmRetry();
    if (!$inSlice) $slice();
  }, $scrubRetryMs);
}

// After a callback of node's `fs.write` (a signal's release or a
// terminal's Stream write): bytes that wait at a queue's head get their
// next try.
function $scrubAfterCallback() {
  if ($dead) return;
  $scrubArmRetry();
}

// A route's write of `fd` over the queue's bound (with Stream writes
// direct too):
// the scrub's signal listeners go, the queued bytes go out by direct
// writes, waiting on this thread while the reader stalls, until the queue
// is under its bound (or `until`, a timed read's drain limit, passes), and
// the listeners come back. A signal meanwhile takes its default action at
// once. It never runs while a secret read waits, and a write in flight
// through `fs.write` (a terminal's Stream write, a signal's release) can't
// be waited for here: the caller drops what is still over the bound
// (`$scrubDropped`).
function $scrubDrainOverBound(slot, until) {
  const head = $scrubQueueHead[slot];
  if (head === null || !head.qDirect || head.qInFlight) return;
  $scrubSignalsPause();
  while ($scrubQueuedBytes[slot] >= $scrubQueueBound) {
    const op = $scrubQueueHead[slot];
    if (op === null || !op.qDirect || op.qInFlight) break;
    // A timed stdin read's release drains only until its drain limit
    // (`$scrubDrainUntil`).
    if (until !== null && $now() >= until) break;
    $scrubPump(slot);
    if ($scrubQueueHead[slot] === op && op.qAt < op.qEnd) $blockMs(1);
  }
  $scrubSignalsResume();
}

// The host's callback for the queue's first write.
function $scrubWritten(slot, op, err, written) {
  if ($dead) return;
  if (err !== null && err !== undefined) {
    if ($errorCode(err) === "EAGAIN") {
      // A full pipe: 1 ms on this thread's blocking wait, then the same
      // write again, as a Stream's write retries (`$writeDone`), and no
      // timer, which a host that patched built-ins after load can stop.
      $blockMs(1);
      $scrubPump(slot);
      return;
    }
    if (op.qFd === 1) $stdioOutFails(err);
    if (op.qFd === 2) $scrubKeepErrError(err);
    $scrubOpEnd(slot, op, $ioErrorOf(err), $errorCode(err) === "EPIPE", $osErrorMessage(err));
    return;
  }
  if (typeof written !== "number" || written <= 0) {
    if (op.qFd === 1) $stdioOutFails(null);
    $scrubOpEnd(slot, op, $ioErrorOf(null), false, $osErrorMessage(null));
    return;
  }
  op.qAt += written;
  if (op.qAt < op.qEnd) {
    $scrubPump(slot);
    return;
  }
  $scrubOpEnd(slot, op, null, false, "");
}

// The queue's first write ended: written whole (`failure` null), or
// failed with `failure`, an `IoError`, recorded for the exit status as any
// failed write of the descriptor (a write whose descriptor is gone, which
// a close's wait keeps from happening, fails its task without a record). Its task, if it
// still waits, gets its answer, and the next write starts. Only a
// deliberate history drop passes `record` false: it is no host failure
// that should suppress the quiet exit note.
function $scrubOpEnd(slot, op, failure, pipe, message, pump, record) {
  const done = op.qAt >= op.qEnd;
  if (failure !== null && record !== false) {
    if (op.qFd === 2) $scrubErrLost = true;
    $stdioFailed(op.qFd, pipe, message);
  }
  $scrubWatchOpEnded(slot, op, failure);
  $scrubQueueHead[slot] = op.qNext;
  if (op.qNext === null) $scrubQueueTail[slot] = null;
  op.qNext = null;
  $loopPending -= 1;
  $scrubQueuedBytes[slot] -= op.qEnd;
  // The next write starts before the task wakes: the wake runs the
  // scheduler at once, whose next write of the descriptor must queue
  // behind this one's successor, not start it a second time. `$scrubPump`
  // itself passes `pump` false: it goes on with its loop.
  if (pump !== false) $scrubPump(slot);
  const t = op.task;
  if (t !== null) {
    op.task = null;
    $timeoutStop(op.qTimer);
    $hostEnd(t, false);
    const answer = done ? (op.qSome ? $BigInt(op.qTaken) : null) : failure !== null ? failure : $ioError();
    // A flush's own released bytes (an empty write's op): its watch's
    // earlier failure, if any (`$scrubWatchAnswer`).
    t.input = op.qTaken === 0 ? $scrubWatchAnswer(t, answer) : answer;
    $hostWake(t);
  }
  // The writes waiting for room go on first, so a close, flush or exit
  // that waits for the queue finds the writes they make: a write that a
  // close retired is refused there (`$scrubRoomRun`), never queued. Inside
  // a take they wait for its end (`$scrubTakeEnd`).
  if ($scrubTaking > 0) {
    $scrubRoomOwed[slot] = true;
    $scrubDrainOwed = true;
  } else {
    $scrubRoomRun(slot);
    $scrubRunDrained();
  }
  $scrubSignalsFollow();
}

// A Stream's write of `fd` that finds the queue at its bound
// (`$scrubStreamWrite`): its task parks, nothing of it taken, until the
// queue falls under the bound, then the write goes on as if it had just
// begun. Its deadline and a stop end the wait with nothing written.
function $scrubWaitRoom(t, s, u8, n, some, deadline) {
  const slot = $scrubSlot(s.sFd);
  const w = { __proto__: null, t, s, u8, n, some, deadline, timer: null, done: false };
  const list = $scrubRoomWaiters[slot];
  list[list.length] = w;
  $hostStart(t, false);
  if (deadline !== null) w.timer = $timeoutArm(deadline, () => $scrubRoomTimedOut(w));
  t.onCancel = $scrubRoomCancel;
  t.cancelOn = w;
  return $PARK;
}

// A write waiting for room passed its deadline: "timed out", recorded as
// a timed-out Stream write is.
function $scrubRoomTimedOut(w) {
  if (w.done) return;
  w.done = true;
  w.timer = null;
  $scrubRoomUnlink(w);
  const t = w.t;
  t.onCancel = null;
  t.cancelOn = null;
  $hostEnd(t, false);
  $stdioStreamFailed(w.s, false, "timed out");
  t.input = $ioTimedOut();
  $hostWake(t);
}

// S1-13: a write waiting for room whose task was asked to stop: a
// Writer's write took no byte (0), another ends as at its deadline.
function $scrubRoomCancel(t, w) {
  if (w.done) return;
  // A stopped empty write (a flush) is no failure, as `$scrubOpCancel`.
  if (!w.some && w.n !== 0) {
    $timeoutStop(w.timer);
    $scrubRoomTimedOut(w);
    return;
  }
  w.done = true;
  $timeoutStop(w.timer);
  $scrubRoomUnlink(w);
  $hostEnd(t, false);
  t.input = w.some ? 0n : null;
  $hostWake(t);
}

// A write that stopped waiting for room (its deadline, a stop) leaves the
// list at once and drops its bytes, so writes that time out or are stopped
// against a stalled reader keep nothing. While
// `$scrubRoomRun` walks the list, it only drops the bytes; the walk takes
// the entry out at its end. A room waiter releases its input bytes when it
// stops waiting; an empty write also removes its flush watch.
function $scrubRoomUnlink(w) {
  w.u8 = null;
  if (w.n === 0) $scrubWatchUnlink(w.t);
  const slot = $scrubSlot(w.s.sFd);
  if ($scrubRoomRunning[slot]) return;
  const list = $scrubRoomWaiters[slot];
  const rest = $scrubList();
  for (let i = 0; i < list.length; i++) if (list[i] !== w) rest[rest.length] = list[i];
  $scrubRoomWaiters[slot] = rest;
}

// Whether a write of `slot` waits for room.
function $scrubRoomWaiting(slot) {
  const list = $scrubRoomWaiters[slot];
  for (let i = 0; i < list.length; i++) if (!list[i].done) return true;
  return false;
}

// The queue of `slot` shrank: the writes waiting for room go on, first to
// last, while it is under the bound.
function $scrubRoomRun(slot) {
  if ($scrubRoomRunning[slot]) return;
  $scrubRoomRunning[slot] = true;
  $scrubRoomPass(slot);
  $scrubRoomRunning[slot] = false;
}

// `$scrubRoomRun`'s walk over the slot's waiters.
function $scrubRoomPass(slot) {
  const list = $scrubRoomWaiters[slot];
  let i = 0;
  while (i < list.length && $scrubQueuedBytes[slot] < $scrubQueueBound) {
    const w = list[i];
    i++;
    if (w.done) continue;
    w.done = true;
    $timeoutStop(w.timer);
    const t = w.t;
    t.onCancel = null;
    t.cancelOn = null;
    $hostEnd(t, false);
    if (w.s.sClosed || $stdioClosed(w.s.sFd) || $scrubRetiringFd(w.s.sFd)) {
      $scrubWatchUnlink(t);
      t.input = $ioError();
      $hostWake(t);
      continue;
    }
    if ($scrubStreamWrite(t, w.s, w.u8, w.n, w.some, w.deadline, true) === $YIELD) $hostWake(t);
  }
  const rest = $scrubList();
  for (; i < list.length; i++) if (!list[i].done) rest[rest.length] = list[i];
  $scrubRoomWaiters[slot] = rest;
}

// A queued write's deadline passed: its task gets "timed out", recorded as
// a timed-out Stream write is; its bytes still go out.
function $scrubOpTimedOut(op) {
  const t = op.task;
  if (t === null) return;
  op.task = null;
  op.qTimer = null;
  $hostEnd(t, false);
  $scrubWatchUnlink(t);
  $stdioStreamFailed(op.qStream, false, "timed out");
  t.input = $ioTimedOut();
  $hostWake(t);
}

// S1-13: a queued write whose task was asked to stop: a Writer's write
// counts the bytes the scrub took, which still go out; another write ends
// as at its deadline.
function $scrubOpCancel(t, op) {
  if (op.task === null) return;
  $timeoutStop(op.qTimer);
  // A stopped empty write (a flush, native's `releaseHeld`, which is
  // `writeSome`) is no failure: null, nothing recorded, and its released
  // bytes still go out.
  if (!op.qSome && op.qTaken !== 0) {
    $scrubOpTimedOut(op);
    return;
  }
  $scrubWatchUnlink(t);
  op.task = null;
  $hostEnd(t, false);
  t.input = op.qSome ? $BigInt(op.qTaken) : null;
  $hostWake(t);
}

// The writer `$scrubStreamWrite` hands the choke point: the released
// bytes, copied, onto `$scrubReleased`.
let $scrubReleased = null;
function $scrubCollect(fd, u8, offset, length) {
  const copy = new $Uint8ArrayCtor(length);
  for (let i = 0; i < length; i++) copy[i] = u8[offset + i];
  $scrubReleased[$scrubReleased.length] = copy;
  return true;
}

// A Stream's write of `n` bytes of `u8` to descriptor 1 or 2 with the
// scrub on (`$streamWriteOf`), for task `t`: scanned once the queue is
// under its bound and no earlier write waits for room (`$scrubWaitRoom`),
// and what it releases queued (`$scrubEnqueue`), with the write's `deadline` (or null)
// and its cancellation. A refused write fails at once, recorded as a
// Stream's failed write, as native's `writeAttempt` records it; a write
// that releases nothing is done at once.
function $scrubStreamWrite(t, s, u8, n, some, deadline, fromRoom) {
  // Under the queue's bound only, and behind the
  // writes already waiting for room, first to last, so a task that writes
  // again at once never overtakes an earlier one.
  // A waiter that `$scrubRoomRun` resumes (`fromRoom`) is the first.
  const slot = $scrubSlot(s.sFd);
  // Once a signal has begun the exit, a Stream's write joins no queue
  // either: it is dropped and recorded, and gives an `IoError`, so no task
  // writing through a Stream holds the signal's deadline off.
  if ($scrubSignalling) {
    $scrubDropped(s.sFd);
    t.input = $ioError();
    $scrubWatchUnlink(t);
    return $YIELD;
  }
  if ($scrubQueuedBytes[slot] >= $scrubQueueBound || (fromRoom !== true && $scrubRoomWaiting(slot))) {
    return $scrubWaitRoom(t, s, u8, n, some, deadline);
  }
  // Taken 4,096 bytes at a time, as native's `lsc.scrub_stream_write`
  // takes them, stopping at the first chunk the scrub refuses.
  // One take for the whole write: no room or drained waiter runs between
  // its chunks (`$scrubTakeBegin`).
  $scrubTakeBegin();
  $scrubReleased = $scrubList();
  let code = 0;
  // An empty write releases the held partial line (the Stream's flush).
  if (n === 0) code = $scrubReleaseHeld(s.sFd, $scrubCollect);
  // Only the last chunk `ends`, so no release at a waiting reader falls
  // between two chunks, where a value split across them would go out in
  // two unmatched halves (native's `take`).
  // It stops at the first chunk that is refused or whose take failed
  // (`$scrubTakeFailed`, code 1), and the write fails.
  let at = 0;
  while (at < n && code === 0) {
    const chunk = n - at < 4096 ? n - at : 4096;
    code = $scrubWrite(s.sFd, u8, at, chunk, $scrubCollect, at + chunk >= n);
    at += chunk;
  }
  // After a failed write of standard output, the chunks never taken are
  // dropped unwritten and, until a refusal is recorded, scanned as an
  // ordinary route's dropped write is (`$scrubNoteRest`; native's
  // `streamWrite`'s rule on a Stream's route).
  if (code === 1 && slot === 0 && $stdioOutFailed && at < n && $scrubRefusedRelease === 0 && $secretSnapshot !== null) {
    $scrubNoteRest(u8, 0, at, n);
  }
  const released = $scrubReleased;
  $scrubReleased = null;
  $scrubTakeEnd();
  if (code !== 0) {
    // A refused chunk writes nothing, but the units released before it,
    // in this write and before, still go out, in order, as native's owed
    // output keeps what earlier chunks released.
    // On a terminal they go through node's `fs.write` too, as a
    // successful write's do (below), so a stalled terminal never blocks
    // this thread before the refusal's answer.
    for (let i = 0; i < released.length; i++) {
      const piece = released[i];
      const length = $byteLength(piece);
      const early = new $ScrubOp(null, null, s.sFd, $scrubCopy(piece, 0, length), length, length, false);
      if ($scrubTty[slot]) early.qDirect = false;
      $scrubEnqueue(early);
    }
    // A failed take recorded its own failure (`$scrubTakeFailed`), which
    // leaves standard error usable for the exit's note, and fails with
    // plain "I/O failed". Standard output's refusal is
    // `SecretInOutputError`.
    // A refused Stream write is recorded for the exit too, keeping the
    // first cause, as native streamRefusal does.
    if (code === $scrubRefused && $scrubRefusedRelease === 0) $scrubRefusedRelease = s.sFd;
    $scrubWatchUnlink(t);
    if (code === $scrubRefused) {
      const message = s.sFd === 1 ? $scrubRefusalText : "I/O failed";
      $stdioStreamFailed(s, false, message);
      t.input = $ioErrorText(message);
    } else if (slot === 0 && $stdioOutFailed && $stdioOutError !== null) {
      // A write after standard output failed gives that failure's error,
      // named as native's `osFailure` names it.
      t.input = $ioErrorOf($stdioOutError);
    } else if (slot === 1 && $scrubErrLost && $scrubErrError !== null) {
      // So does a write after standard error's host write failed (a log
      // line's, say), as its queued writes do (`$scrubPump`) and as
      // native's names the descriptor's error.
      t.input = $ioErrorOf($scrubErrError);
    } else {
      t.input = $ioError();
    }
    return $YIELD;
  }
  let total = 0;
  for (let i = 0; i < released.length; i++) total += $byteLength(released[i]);
  if (total === 0) {
    t.input = some ? $BigInt(n) : null;
    // A flush with nothing held still waits for what is queued, as
    // native's pays what is owed.
    if (n === 0) {
      if ($scrubWaitSlot(t, slot, deadline, s) !== $RESUME) return $PARK;
      t.input = $scrubWatchAnswer(t, t.input);
    }
    return $YIELD;
  }
  const buffer = new $ArrayBufferCtor(total);
  const out = new $Uint8ArrayCtor(buffer);
  let put = 0;
  for (let i = 0; i < released.length; i++) {
    const piece = released[i];
    const length = $byteLength(piece);
    for (let k = 0; k < length; k++) out[put++] = piece[k];
  }
  const op = new $ScrubOp(t, s, s.sFd, new $ioDataView(buffer), total, n, some);
  // On a terminal, which node may leave blocking, a Stream's write goes
  // through node's asynchronous `fs.write` as on main, so its deadline,
  // its stop and signals keep working while the terminal stalls; print and log over the bound
  // behind it are dropped and recorded (`$scrubDropped`).
  if ($scrubTty[slot]) op.qDirect = false;
  $hostStart(t, false);
  $scrubEnqueue(op);
  // The write may have ended at once (its direct writes took it all, the
  // usual case, or failed), and woken `t` with its answer already.
  if (op.task === null) return $PARK;
  if (deadline !== null) op.qTimer = $timeoutArm(deadline, () => $scrubOpTimedOut(op));
  t.onCancel = $scrubOpCancel;
  t.cancelOn = op;
  return $PARK;
}

// The scrub's permit, as native's
// `lsc.scrub_permit_write`: standard output's held partial line goes out
// first, released whole, and refused as any release is where it holds a
// registered value (then the permitted bytes are not written either);
// then the `n` bytes of `u8`, unscanned and unheld. `true` once written,
// else `false`, its error in `$writeError` (`$scrubbedWrite`'s rule).
function $scrubPermit(u8, n) {
  if ($scrubOn()) {
    const code = $scrubReleaseHeld(1, $scrubRecorded);
    if (code === $scrubRefused) {
      $writeError = $scrubRefusal;
      $stdioFailed(1, false, $scrubRefusalText);
      return false;
    }
    if (code !== 0) return false;
  }
  return $scrubRecorded(1, u8, 0, n);
}

// The fatal path's write (`$dieWith`), as native's `lsc.scrub_fatal_write`:
// `text` scanned whole, with no buffer, and the held lines dropped. Unlike native's, it scans the registered set too: node's abort
// line names the JS error, which a program's text can reach, and one
// thread can read the set at any point. It gives `$scrubFatalLater` when
// the line went to node's asynchronous `fs.write` (`$scrubFatalWrite`),
// and then calls `finish` (the cleanups and the kill) itself, once, by
// 100 ms; else the caller calls it.
const $scrubFatalLater = { __proto__: null };
function $scrubFatal(text, finish) {
  if (!$scrubOn()) return $stderrWriteSync(text);
  $scrubDrop(0, $scrubHeldLength[0]);
  $scrubDrop(1, $scrubHeldLength[1]);
  $scrubContext[0] = 0;
  $scrubContext[1] = 0;
  $scrubKeyOwed[0] = 0;
  $scrubKeyOwed[1] = 0;
  if ($stderrClosed) return true;
  const u8 = $apply($teEncodeFn, $enc, [text]);
  const out = $scrubWhole(u8, $byteLength(u8));
  return $scrubFatalWrite(2, out, 0, $scrubOutLength, finish);
}

// The fatal line's writer: best effort. The fatal
// writer reopens Linux terminals nonblocking when possible; otherwise it
// attempts asynchronous fs.write and waits for its callback or a 100 ms
// timer. Other descriptors are used unchanged, and the synchronous
// writer's deadline limits EAGAIN retries. A pipe or socket on standard
// error is nonblocking with the switch on (A1), so a full reader gives
// EAGAIN there. Nothing is recorded: the program is ending.
function $scrubFatalWrite(fd, u8, offset, length, finish) {
  const to = $scrubFatalFd(fd);
  if (to < 0) return $scrubFatalWriteLater(fd, u8, offset, length, finish);
  try {
    return $scrubFatalWriteTo(to, u8, offset, length);
  } finally {
    if (to !== fd) {
      try {
        $fsCloseSync(to);
      } catch (e) {
        // The program is ending.
      }
    }
  }
}

// The fatal line through node's `fs.write`, on libuv's thread pool, so a
// stalled terminal blocks that thread and not this one. A short write goes
// on with the rest, and EAGAIN tries again 1 ms later;
// `finish` runs once the whole line went, at a failure, or after 100 ms
// from the start, whichever comes first.
function $scrubFatalWriteLater(fd, u8, offset, length, finish) {
  if (typeof finish !== "function") return false;
  const view = $writeView(u8);
  const end = offset + length;
  let at = offset;
  const step = () => {
    if (at >= end) return finish();
    $fsWrite(fd, view, at, end - at, null, (err, written) => {
      if (err !== null && err !== undefined) {
        if ($errorCode(err) === "EAGAIN") return $setTimeout(stepOrFinish, 1);
        return finish();
      }
      if (typeof written !== "number" || written <= 0) return finish();
      at += written;
      stepOrFinish();
    });
  };
  const stepOrFinish = () => {
    try {
      step();
    } catch (e) {
      finish();
    }
  };
  try {
    step();
  } catch (e) {
    return false;
  }
  // It needs node's event loop: the scheduler never blocks in
  // `Atomics.wait` for a sleep meanwhile (the process ends at `finish`).
  $loopPending += 1;
  $setTimeout(finish, 100);
  return $scrubFatalLater;
}

function $scrubFatalWriteTo(fd, u8, offset, length) {
  const view = $writeView(u8);
  const deadline = $now() + 100;
  let at = offset;
  const end = offset + length;
  while (at < end) {
    let n;
    try {
      n = $fsWriteSync(fd, view, at, end - at, null);
    } catch (e) {
      if ($errorCode(e) === "EAGAIN" && $now() < deadline) {
        $blockMs(1);
        continue;
      }
      return false;
    }
    if (typeof n !== "number" || n <= 0) return false;
    at += n;
  }
  return true;
}

// The descriptor the fatal line goes through for `fd`: `fd` itself, but
// for a terminal, which node leaves blocking (its tty stream sets it so):
// there, on Linux, a fresh nonblocking descriptor of the same terminal,
// opened through /proc/self/fd, which leaves `fd`'s own flags alone; and
// -1 where none can be had (another system, or an open that fails), when
// the line goes through `$scrubFatalWriteLater`.
const $scrubTtyOpenFlags = $fsConstantsImport.O_WRONLY | $fsConstantsImport.O_NONBLOCK | $fsConstantsImport.O_NOCTTY;
function $scrubFatalFd(fd) {
  const slot = $scrubSlot(fd);
  if (slot < 0 || !$scrubTty[slot]) return fd;
  if (!$cgLinux) return -1;
  try {
    return $cgOpenSync("/proc/self/fd/" + fd, $scrubTtyOpenFlags);
  } catch (e) {
    return -1;
  }
}

// A line of the runtime's own on standard error through the choke point
// with `writer`, as native's notes take it.
function $scrubNote(text, writer) {
  const u8 = $apply($teEncodeFn, $enc, [text]);
  return $scrubWrite(2, u8, 0, $byteLength(u8), writer);
}

// ---------------------------------------------------------------------
// Scrub-on-write on SIGHUP, SIGINT and SIGTERM: while a held line or a queued write
// waits, the runtime listens for the three signals. Where something else takes the
// signal (the program's own `signals`, a terminal child's ignore), the
// held lines stay held for their usual release. Otherwise it puts both
// held lines on the queues behind what is already queued, so they leave in
// the order the program wrote them, waits for the queues to drain (their
// bytes by direct writes, a terminal's Stream write and its own release
// by `fs.write`), for at most 1 s from the signal (one deadline for both;
// a direct write blocked in the kernel on an inherited blocking
// descriptor delays it, the doc's gaps),
// puts a secret read's terminal back, and takes the signal's default
// action again. While nothing waits, nothing listens, and a signal ends
// the program at once, as before, apart from the two turns of node's event
// loop after the last held byte goes, while the scrub's listener
// retires (`$scrubSignalRetiring`): a signal then ends the program the
// same way, through that listener. A listener runs only between turns of
// node's event loop: on node, a signal that arrives during a sleep or a
// blocked wait is handled when the wait ends; held output is released then
// (jsgen-runtime-proc.js, "Node gap"; the doc's gaps). Cleanups run as
// before: not after a signal.

let $scrubSignalsOn = false;
// While a write blocks this thread (a print or log drain over the bound,
// the exit's note), the scrub's listeners are off, so a signal takes its
// default action at once rather than waiting for a listener that can't
// run. No drain blocks while a secret read
// waits (`$scrubRecorded`: over the bound its writes are dropped), so a
// secret read's restoration listeners stay on throughout, and a signal
// puts the terminal back.
let $scrubSignalsPaused = false;

function $scrubSignalsPause() {
  $scrubSignalsPaused = true;
  // A retiring listener goes too, at once: the thread is about to block,
  // and a signal must take its default action then.
  for (let i = 0; i < 3; i++) if ($scrubSignalRetiring[i] !== null) $scrubSignalOff(i);
  if (!$scrubSignalsOn) return;
  $scrubSignalsOn = false;
  for (let i = 0; i < 3; i++) if ($scrubSignalFns[i] !== null) $scrubSignalOff(i);
}

function $scrubSignalsResume() {
  $scrubSignalsPaused = false;
  $scrubSignalsFollow();
}
const $scrubSignalFns = [null, null, null];
// A listener the scrub no longer wants (`$scrubSignalsFollow` with
// nothing waiting), still on for two more turns of node's event loop
// (`$scrubSignalRetire`). Node's own handler takes a signal at once and
// hands it to the listeners on its next turn; a listener removed in
// between gets nothing, and the signal, with no listener left, is dropped:
// the program lives on, its signal lost. That hung 3 to 6.5% of loaded
// runs of stdio_terminal's on_node_sighup test (on a CI host), where the program's held prompt
// went out, and the test's SIGHUP came, in the turn the scrub's listener came off. A retiring
// listener that runs does what the scrub does with nothing held: the signal's
// default action, so the program ends by it.
const $scrubSignalRetiring = [null, null, null];
// Each retirement's own number (`$scrubSignalRetire`): a listener wanted
// again while it retires keeps the same function, so a retirement's
// timer knows it is still the current one by this number, not by the
// function, and an earlier retirement's timer can't take off a listener
// a later one keeps for its own two turns.
const $scrubSignalRetireCount = [0, 0, 0];
// A signal's release is under way: the listeners stay as they are.
let $scrubSignalling = false;

// Listening while something waits, and not otherwise. Only in the
// program that is the process's entry (`$armed`).
function $scrubSignalsFollow() {
  if (!$armed || $scrubSignalling || $scrubSignalsPaused) return;
  // Held bytes past the context wait to go out; the window a release
  // keeps (`$scrubKeepWindow`) went out already and doesn't count.
  const waiting =
    $scrubHeldLength[0] > $scrubContext[0] ||
    $scrubHeldLength[1] > $scrubContext[1] ||
    $scrubQueueHead[0] !== null ||
    $scrubQueueHead[1] !== null;
  if (waiting === $scrubSignalsOn) return;
  $scrubSignalsOn = waiting;
  // A design decision: the
  // scheduler keeps its blocking wait for a deadline, so a host that
  // patched built-ins after load (tests/golden_node.rs's poisoned prelude,
  // under which node's own timer dispatch throws) still runs a held line
  // across a sleep. On node, a signal that arrives during a sleep or a
  // blocked wait is handled when the wait ends; held output is released
  // then (the doc's gaps).
  for (let i = 0; i < 3; i++) {
    if (waiting && $scrubSignalRetiring[i] !== null) {
      // Wanted again before it came off: the same listener stays, and the
      // retirement's timer finds itself out of date.
      $scrubSignalFns[i] = $scrubSignalRetiring[i];
      $scrubSignalRetiring[i] = null;
      $scrubSignalRetireCount[i] += 1;
    } else if (waiting) {
      const f = () => $scrubOnSignal(i);
      try {
        $apply($processOnFn, $process, [$signalHosts[i], f]);
        $scrubSignalFns[i] = f;
      } catch (e) {
        // No listener: the signal keeps its action, and the line is lost.
      }
    } else if ($scrubSignalFns[i] !== null) {
      $scrubSignalRetire(i);
    }
  }
}

// Off now, the listener and any retiring one (a pause, a signal's finish).
function $scrubSignalOff(i) {
  const f = $scrubSignalFns[i];
  $scrubSignalFns[i] = null;
  const r = $scrubSignalRetiring[i];
  $scrubSignalRetiring[i] = null;
  if (f !== null) $scrubSignalRemove(i, f);
  if (r !== null) $scrubSignalRemove(i, r);
}

function $scrubSignalRemove(i, f) {
  try {
    $apply($processOffFn, $process, [$signalHosts[i], f]);
  } catch (e) {
    // Already gone.
  }
}

// Off after two turns of node's event loop (`$scrubSignalRetiring`): a
// signal node's handler took before then still reaches it. Where no turn
// can be asked for (no `setImmediate`), or node could not run one
// (`$nodeTurnsBroken`), off now, as before.
function $scrubSignalRetire(i) {
  const f = $scrubSignalFns[i];
  $scrubSignalFns[i] = null;
  if (f === null) return;
  if ($nodeTurnsBroken()) {
    $scrubSignalRemove(i, f);
    return;
  }
  $scrubSignalRetiring[i] = f;
  $scrubSignalRetireCount[i] += 1;
  const mine = $scrubSignalRetireCount[i];
  const gone = () => {
    if ($scrubSignalRetiring[i] !== f || $scrubSignalRetireCount[i] !== mine) return;
    $scrubSignalRetiring[i] = null;
    $scrubSignalRemove(i, f);
  };
  try {
    $setImmediate(() => {
      try {
        $setImmediate(gone);
      } catch (e) {
        gone();
      }
    });
  } catch (e) {
    gone();
  }
}

// Whether node's own dispatch of a `setImmediate` callback would fail: it
// writes array elements, so a host that put accessors on
// `Array.prototype`'s numeric slots after this runtime loaded
// (tests/golden_node.rs's poisoned prelude) makes it throw, and the program
// would end with a runtime error. The program itself never needs node's
// callbacks there (jsgen-runtime-timers.js, `$hostWake`).
function $nodeTurnsBroken() {
  try {
    return (
      $getOwnPropertyDescriptor($ArrayProto, "0") !== undefined ||
      $getOwnPropertyDescriptor($ArrayProto, "1") !== undefined
    );
  } catch (e) {
    return true;
  }
}

// Whether the scrub listens for `name`, a retiring listener included
// (`$secretListenOne` doesn't count its listener as another's).
function $scrubListensFor(name) {
  for (let i = 0; i < 3; i++) {
    if ($signalHosts[i] === name && ($scrubSignalFns[i] !== null || $scrubSignalRetiring[i] !== null)) return true;
  }
  return false;
}

// How many listeners for `name` take the signal for the program: all of
// them but the scrub's own and a secret read's restoration listener.
function $scrubOtherListeners(name) {
  let count = 0;
  try {
    count = $apply($processListenerCountFn, $process, [name]);
  } catch (e) {
    return 0;
  }
  if ($scrubListensFor(name)) count -= 1;
  if (
    (name === "SIGHUP" && $secretHup) ||
    (name === "SIGINT" && $secretInt) ||
    (name === "SIGTERM" && $secretTerm)
  ) {
    count -= 1;
  }
  return count;
}

// A signal's writer: the bytes join the queue, so they leave after what
// is queued, and go out through node's asynchronous `fs.write`, never a
// direct write, so on an inherited descriptor in blocking mode with no
// room the thread doesn't wait in the kernel and the signal's 1 s
// deadline, armed first, still ends the program.
function $scrubEnqueued(fd, u8, offset, length) {
  try {
    if ($stdioClosed(fd) || $scrubRetiringFd(fd)) return true;
    const op = new $ScrubOp(null, null, fd, $scrubCopy(u8, offset, length), length, length, false);
    op.qDirect = false;
    $scrubEnqueue(op);
    return true;
  } catch (e) {
    return $scrubWriterThrew(fd, e);
  }
}

// Signal `i` came. Where something else takes it (`$scrubOtherListeners`:
// the program's own `signals`, a terminal child's ignore; a secret read's
// restoration listener doesn't count), nothing is done. Otherwise: both
// held lines queued, the queues drained or 1 s passed, the listeners gone,
// the terminal back, and the signal again, which ends the program.
function $scrubOnSignal(i) {
  if ($dead || $scrubSignalling) return;
  // A program that takes the signal itself (its `signals`, a terminal
  // child's ignore) goes on: its held lines stay held, for their usual
  // release. A secret read's restoration
  // listener is not such a taker: it puts the terminal back and sends the
  // signal again, which this listener then ends the program for.
  if ($scrubOtherListeners($signalHosts[i]) > 0) return;
  $scrubSignalling = true;
  let finished = false;
  const finish = () => {
    if (finished || $dead) return;
    finished = true;
    $scrubSignalsOn = false;
    for (let k = 0; k < 3; k++) $scrubSignalOff(k);
    $scrubSignalling = false;
    if ($scrubOtherListeners($signalHosts[i]) > 0) return;
    // The terminal back first, as the secret read's listener would put it
    // back.
    if ($secretActive !== null) $secretRestore($secretActive);
    try {
      $apply($processKillFn, $process, [$pid, $signalHosts[i]]);
    } catch (e) {
      // The signal can't be sent again: the program goes on.
    }
  };
  // The deadline first, then the release.
  try {
    $setTimeout(finish, 1000);
  } catch (e) {
    finish();
    return;
  }
  $scrubReleaseHeld(1, $scrubEnqueued);
  $scrubReleaseHeld(2, $scrubEnqueued);
  $scrubAfterQueues(finish);
}
