
// ---------------------------------------------------------------------
// The `proc` capability and its `proc.only` narrowing (J2 slice C4;
// docs/j1-js-backend.md, "J2 slice C4"). Only a program build contains this
// file, after jsgen-runtime-net.js. Native's API (docs/m8-processes-sockets.md,
// `io_start_callback` in src/runtime-io.c): `proc.start(path, args:, env:,
// detach:, inherit:, unset:, cwd:, terminal:)`, with its labels in any
// order, a `Process` with `stdin`, `stdout` and `stderr` `Stream`s and the
// child's `pid`, `wait()`, `kill()`, `kill(force: true)` and `close()`.
//
// 1. Authority. `main`'s `proc` is one root (`$capProc`, granted by
//    `$grantRoots`). A narrowing `proc.only(path)` is a new frozen,
//    null-prototype handle with no own property, stamped with its parent
//    and its path (`$ProcStamp`). Each start walks the chain to the root
//    (`$procChain`), and anything else throws, which takes the abort path.
// 2. The checks are native's, in its order and with its messages: every
//    narrowing must hold exactly the path's text ("permission denied");
//    then the path must be 1 to 4,095 UTF-8 bytes with no NUL and start
//    with `/`; then at most 1,048,576 arguments and entries, each with no
//    NUL, and each entry `NAME=value` with a nonempty name ("I/O failed").
//    A path with a `/` is never resolved: no `realpath`, as native passes
//    the checked text to `posix_spawn`. A relative path with a `/` (`./x`)
//    becomes absolute against the starting directory, lexically
//    (`$procResolve`), and the narrowings must hold that. A bare name (nonempty, no
//    `/`) is looked up on the child's `PATH` (from `env:`, or inherited), as
//    native's `io_path_search` does (`$procSearch`), and a narrowing then
//    holds either the name or the file found.
// 3. The child gets exactly native's inputs: `argv` is the path as given,
//    then the arguments; the environment is exactly `env:`'s entries, in
//    order, duplicates included (`[]` by default), never this process's
//    own, unless `inherit: true` adds this process's entries first,
//    minus `unset:` and those that `env:` replaces, or an `inherit:` list
//    (S1-11) adds only the entries it names; the working directory
//    is this process's, or `cwd:`. There is no shell: the runtime
//    calls `ChildProcess.prototype.spawn` itself with `file`, `args` and
//    `envPairs`, the step that `child_process.spawn` ends with, so no
//    option object is turned into `envPairs` by node and no `shell` option
//    exists. libuv starts the child with every signal at its default action
//    and an empty signal mask, as native's `posix_spawnattr` does. Only
//    descriptors 0 to 2 and the explicitly declared `pipes:` ends reach
//    it: on macOS libuv sets `POSIX_SPAWN_CLOEXEC_DEFAULT`; elsewhere this
//    process first closes each inherited descriptor that is not
//    close-on-exec (`$procCloseInherited`).
// 4. Pipes. Standard input, output and error are libuv pipes, read and
//    written as J2 slice C3's socket `Stream`s (`$sockStream`): a read
//    returns at most `max` bytes of what arrived, a write waits for its
//    callback. `stdin` only writes and `stdout` and `stderr` only read, as
//    native's pipe ends do; the other direction is "I/O failed: bad file
//    descriptor (EBADF)", native's read(2) or write(2) of that end.
// 5. Exit. `wait()` gives the exit status, or 128 plus the signal number,
//    from node's `exit` event, which comes when the child is reaped, as
//    native's I/O thread reaps it. `kill()` sends SIGTERM and
//    `kill(force: true)` SIGKILL, only while the child is not reaped.
// 6. `detach: true`: standard input, output and error are `/dev/null`, the
//    child starts a new session, and nothing waits for it (`unref`); its
//    `Stream`s and `wait()` give "I/O failed", as native's.
// 7. The end of `main`. Native's process exits when `main` returns, and its
//    children run on. Here each child and its pipes are unref'd then
//    (`$procRelease`), so node's event loop does not wait for them.
// 8. Captured built-ins only. `ChildProcess`, its `spawn`, `kill`, `unref`
//    and `on` (EventEmitter's), and the signal numbers are captured at load,
//    and called through `$apply`. The pipes' socket methods are C3's
//    captures.
// 9. L3.5: the registered cleanups, `fs.removeOnExit(path)`,
//    `p.stopOnExit()` and `now c.cancel()`, at the end of this file.
// ---------------------------------------------------------------------

import { ChildProcess as $ChildProcessImport } from "node:child_process";
import { constants as $osConstantsImport } from "node:os";
import {
  readdirSync as $procReaddirSyncImport,
  openSync as $procOpenSyncImport,
  readSync as $procReadSyncImport,
  closeSync as $procCloseSyncImport,
  accessSync as $procAccessSyncImport,
} from "node:fs";
const $procAccessSync = $procAccessSyncImport;

const $ChildProcess = $ChildProcessImport;
const $cpProto = $ChildProcessImport.prototype;
const $cpSpawn = $cpProto.spawn;
const $cpKill = $cpProto.kill;
const $cpUnref = $cpProto.unref;
const $cpOn = $cpProto.on;
// Signal names to numbers (`SIGKILL` to 9), copied at load: node's `exit`
// event names the signal that ended a child.
const $signalNumbers = (() => {
  const m = new $MapCtor();
  const signals = $osConstantsImport.signals;
  const names = $ObjectKeys(signals);
  const n = names.length;
  for (let i = 0; i < n; i++) {
    const v = $ownValue(signals, names[i]);
    if (typeof v === "number") $apply($mapSetFn, m, [names[i], v]);
  }
  return m;
})();
const $procStdioPipes = $ObjectFreeze(["pipe", "pipe", "pipe"]);
const $procStdioNull = $ObjectFreeze(["ignore", "ignore", "ignore"]);
const $procStdioInherit = $ObjectFreeze(["inherit", "inherit", "inherit"]);
const $functionToString = Function.prototype.toString;
const $stringIncludes = String.prototype.includes;

// Fail closed on the child's environment (design item 3). Node's C++
// `spawn` passes libuv an environment only when `envPairs` is an array;
// otherwise the child inherits this process's whole environment. The
// option is not documented, so each of two checks must pass before any
// start: the captured `spawn`'s source names `envPairs` (at load), and a
// probe shows that it reads it (`$procProbe`, once, when `main` gets
// `proc`). If either fails, every start is "I/O failed".
const $cpSpawnNamesEnvPairs = (() => {
  try {
    const source = $apply($functionToString, $cpSpawn, []);
    return typeof source === "string" && $apply($stringIncludes, source, ["envPairs"]);
  } catch (e) {
    return false;
  }
})();
let $procEnvOk = false;

// The probe calls the captured `spawn` with an options object whose
// `envPairs` getter throws a private token. `spawn` reads `envPairs` as an
// argument of the host call, so a `spawn` that reads it throws the token
// before anything starts. One that does not read it goes on to start a
// path that does not exist, which fails, and the probe fails closed.
const $procProbeToken = $ObjectFreeze({ __proto__: null });
function $procProbe() {
  if (!$cpSpawnNamesEnvPairs) return false;
  let child;
  try {
    child = new $ChildProcess();
    $apply($cpOn, child, ["error", () => {}]);
  } catch (e) {
    return false;
  }
  let read = false;
  const missing = "/nonexistent/lsc-proc-env-probe";
  const options = {
    __proto__: null,
    file: missing,
    args: $listCopy([missing]),
    env: { __proto__: null },
    stdio: $listCopy($procStdioNull),
    detached: false,
    windowsHide: false,
  };
  $ObjectDefineProperty(options, "envPairs", {
    __proto__: null,
    get() {
      read = true;
      throw $procProbeToken;
    },
    enumerable: true,
    configurable: true,
  });
  try {
    $apply($cpSpawn, child, [options]);
  } catch (e) {
    return read && e === $procProbeToken;
  }
  return false;
}

// Inherited descriptors (design item 3). libuv's Linux spawn forks and
// closes nothing, so the child gets every descriptor that is not
// close-on-exec. Node marks 0 to 15 close-on-exec at startup, and those after
// 15 up to the first that is not open (`uv_disable_stdio_inheritance`); every
// descriptor node or libuv opens later is close-on-exec. So those that reach
// a child are ones node's parent passed above that run, which this program
// can never use. Native's child closes them; node cannot act in the child,
// so before each start this process closes them itself: each descriptor
// above 2 whose `/proc/self/fdinfo` flags lack `O_CLOEXEC` (0o2000000 on
// x86-64 and arm64). macOS needs none of this (libuv sets
// `POSIX_SPAWN_CLOEXEC_DEFAULT`). If the list cannot be read, as under
// `--permission` without `--allow-fs-read=/proc/self/fdinfo`, the start is
// "I/O failed".
const $procReaddirSync = $procReaddirSyncImport;
const $procOpenSync = $procOpenSyncImport;
const $procReadSync = $procReadSyncImport;
const $procCloseSync = $procCloseSyncImport;
const $procClosesInherited = process.platform !== "darwin";
const $procFdinfo = "/proc/self/fdinfo";

// A descriptor's name as a number; -1 for anything but 1 to 9 digits.
function $procFdNumber(name) {
  if (typeof name !== "string") return -1;
  const n = name.length;
  if (n === 0 || n > 9) return -1;
  let v = 0;
  for (let i = 0; i < n; i++) {
    const c = $codePointAt(name, i);
    if (c < 48 || c > 57) return -1;
    v = v * 10 + (c - 48);
  }
  return v;
}

// The first bytes of one fdinfo file, read with the `openSync` and
// `readSync` captured at load. Node's `readFileSync` is not used: it looks
// up `fs.openSync` on the module object at call time. The `flags:` line
// comes second, after `pos:`, so 1,024 bytes hold it. Returns the byte
// count; throws what `openSync` throws (`ENOENT` when the descriptor closed
// since the listing). `readSync` gets a `DataView`, as `fs.readText` does:
// node reads a typed array's `byteLength` through the patchable
// `%TypedArray%.prototype` getter.
const $procInfoSize = 1024;
const $procInfoBuffer = new $ArrayBufferCtor($procInfoSize);
const $procInfoView = new $ioDataView($procInfoBuffer);
const $procInfoBytes = new $Uint8ArrayCtor($procInfoBuffer);
function $procReadInfo(path) {
  const fd = $procOpenSync(path, 0);
  let n = 0;
  try {
    while (n < $procInfoSize) {
      const got = $procReadSync(fd, $procInfoView, n, $procInfoSize - n, null);
      if (!(got > 0)) break;
      n += got;
    }
  } finally {
    $procCloseSync(fd);
  }
  return n;
}

// The octal `flags:` field in the first `n` bytes of `$procInfoBytes`; -1
// if there is none.
function $procFdFlags(n) {
  const info = $procInfoBytes;
  for (let at = 0; at < n; ) {
    if (
      at + 6 <= n &&
      info[at] === 102 && // f
      info[at + 1] === 108 && // l
      info[at + 2] === 97 && // a
      info[at + 3] === 103 && // g
      info[at + 4] === 115 && // s
      info[at + 5] === 58 // :
    ) {
      let i = at + 6;
      while (i < n && (info[i] === 9 || info[i] === 32)) i += 1;
      let v = 0;
      let digits = 0;
      for (; i < n && digits < 11; i++, digits++) {
        const c = info[i];
        if (c < 48 || c > 55) break;
        v = v * 8 + (c - 48);
      }
      return digits === 0 ? -1 : v;
    }
    while (at < n && info[at] !== 10) at += 1;
    at += 1;
  }
  return -1;
}

// Closes every inherited descriptor that a child would get; false if any
// step fails.
function $procCloseInherited() {
  if (!$procClosesInherited) return true;
  let names;
  try {
    names = $procReaddirSync($procFdinfo);
  } catch (e) {
    return false;
  }
  const count = names.length;
  for (let i = 0; i < count; i++) {
    const name = names[i];
    const fd = $procFdNumber(name);
    if (fd < 0) return false;
    if (fd <= 2) continue;
    let info;
    try {
      info = $procReadInfo($procFdinfo + "/" + name);
    } catch (e) {
      // Closed since the listing (the listing's own descriptor among them).
      if (typeof e === "object" && e !== null && $ownValue(e, "code") === "ENOENT") continue;
      return false;
    }
    const flags = $procFdFlags(info);
    if (flags < 0) return false;
    if (flags % 0o4000000 >= 0o2000000) continue;
    try {
      $procCloseSync(fd);
    } catch (e) {
      return false;
    }
  }
  return true;
}

// S1-01: the kind of libuv's spawn error `err`, a negated error number
// (the same on Linux and macOS), as native's runtime/processes.lsc
// `spawnKind`: "I/O failed" does not name it.
function $procSpawnKind(err) {
  if (err === -2 || err === -20) return "notFound";
  if (err === -1 || err === -13) return "permission";
  if (err === -21) return "isDir";
  return "other";
}
const $msgProcFailed = "I/O failed";
// A start that failed for a cause the program
// can fix names the path as given, then the cause, as native's
// `startFailure` does with compiler/lsc/lower_io.lsc's `ioBytes` `proc_`
// texts. The arguments and the environment never show: they can hold
// secrets.
const $msgProcStart = 'proc.start "';
const $msgProcNoPath =
  '": not found: the child\'s environment has no PATH; give an absolute path, or env: ["PATH=/usr/bin:/bin"]';
const $msgProcNotOnPath = "\": not found on the child's PATH";
const $msgProcNotFound = '": not found';
const $msgProcAccess = '": permission denied (EACCES)';
const $msgProcInterpreter = '": the file exists, but the interpreter it names was not found';
const $msgProcCwd = '": cwd: missing or not a directory';
const $msgProcCwdDenied = '": cwd: permission denied (EACCES)';
const $msgProcConfineEnv =
  '": confine: `env:` sets a variable that a child without the `env` grant does not keep; it keeps only LSC_CPU_WORKERS, LSC_CPU_WORKERS_LOG, LSC_RUN_SCRIPT and TMPDIR';
const $msgProcConfineLandlock =
  '": confine: this kernel has no Landlock (Linux 5.13 or later, with `landlock` in its LSMs), so the grants cannot hold; `proc.grantsOf(names, best_effort: true)` starts the child with the layers this system has';
const $msgProcConfineSeccomp =
  '": confine: this kernel has no seccomp filter, so the grants cannot hold; `proc.grantsOf(names, best_effort: true)` starts the child with the layers this system has';
const $msgProcConfineSystem =
  "\": confine: node has no OS sandbox (lsc confines on Linux and macOS), so the grants cannot hold here; `proc.grantsOf(names, best_effort: true)` starts the child with the language's checks alone";
const $msgProcConfineRule = '": confine: a Landlock rule could not be made ready';
const $msgProcConfineStep =
  '": confine: the child could not apply its Landlock or seccomp rules, so it ran nothing';

// The error's kind (S1-01) is `kind`, which its text does not name.
function $procStartError(path, cause, kind) {
  return $ioErrorText($msgProcStart + path + cause, kind);
}

// The kind of the file at `path`, after links: "dir", "file", "other", or
// "none" when the OS gives an error; `null` when node cannot tell, as under
// its permission model.
function $procKind(path) {
  let mode;
  try {
    mode = $fsStatSync(path, $fsBigStats).mode & 0o170000n;
  } catch (e) {
    return typeof $errorErrno(e) === "number" ? "none" : null;
  }
  return mode === 0o040000n ? "dir" : mode === 0o100000n ? "file" : "other";
}

// Native's `spawnFailure`: a spawn that failed with libuv's `err`, a
// negated error number, named when the cause is one the program can fix;
// any other error by its number (`$procErrnoCause`). The child changes to
// `cwd:` before it executes `file`, so a `cwd:` at fault comes first.
function $procSpawnFailure(path, file, cwd, err) {
  const errKind = $procSpawnKind(err);
  // ENOENT (2) and ENOTDIR (20).
  if (err === -2 || err === -20) {
    const folder = cwd === null ? "dir" : $procKind(cwd);
    if (folder === null) return $ioErrorText($msgProcFailed, errKind);
    if (folder !== "dir") return $procStartError(path, $msgProcCwd, errKind);
    const kind = $procKind(file);
    if (kind === null) return $ioErrorText($msgProcFailed, errKind);
    if (kind === "none") return $procStartError(path, $msgProcNotFound, errKind);
    // A regular file that execve did not find: its `#!` line, or its ELF
    // loader, names a file that is missing.
    if (err === -2 && kind === "file") return $procStartError(path, $msgProcInterpreter, errKind);
    return $procStartError(path, $procErrnoCause(err), errKind);
  }
  // EACCES (13): a `cwd:` that this process may not search (X_OK, 1), else
  // the file.
  if (err === -13) {
    if (cwd !== null) {
      try {
        $procAccessSync(cwd, 1);
      } catch (e) {
        if (typeof $errorErrno(e) !== "number") return $ioErrorText($msgProcFailed, errKind);
        return $procStartError(path, $msgProcCwdDenied, errKind);
      }
    }
    return $procStartError(path, $msgProcAccess, errKind);
  }
  return $procStartError(path, $procErrnoCause(err), errKind);
}

// Native's `startErrno`: a spawn error with no fixable cause named by its
// number's words and name, the same on Linux and
// macOS, or `": errno <n>` for any other.
function $procErrnoCause(err) {
  switch (-err) {
    case 26: return '": text file busy (ETXTBSY)';
    case 8: return '": exec format error (ENOEXEC)';
    case 7: return '": argument list too long (E2BIG)';
    case 12: return '": cannot allocate memory (ENOMEM)';
    case 24: return '": too many open files (EMFILE)';
    case 23: return '": too many open files in system (ENFILE)';
    case 1: return '": operation not permitted (EPERM)';
    case 21: return '": is a directory (EISDIR)';
    case 5: return '": input/output error (EIO)';
    default: return '": errno ' + -err;
  }
}

// ---------------------------------------------------------------------
// The root and its narrowing (design item 1).
// ---------------------------------------------------------------------

let $capProc = null;

// Called by `$grantRoots` for `proc`.
function $grantProc() {
  if ($capProc === null) {
    $capProc = $capMake("proc");
    $procEnvOk = $procProbe();
  }
}

// `main`'s root, for the entry's call of `main`.
function $procRoot() {
  $grant($capProc, "proc");
  return $capProc;
}

class $ProcStamp extends $Stamp {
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

function $ProcOnly(parent, path) {
  this.pParent = parent;
  this.pPath = path;
}
$ProcOnly.prototype = $NoProto;

// `f[proc.only(path)](...)`: the path is kept as given, as native keeps it.
function $procOnly(parent, path) {
  $procChain(parent);
  if (typeof path !== "string") throw new $ErrorCtor("internal error: a `proc.only` path is not a string");
  return $handle($ProcStamp, new $ProcOnly(parent, path));
}

// The paths of `c`'s chain, innermost first. `c` must be a chain that ends
// at `main`'s root (the checker guarantees it; this is defense in depth).
function $procChain(c) {
  const out = new $Array(0);
  let n = 0;
  for (;;) {
    if ($ProcStamp.is(c)) {
      const s = $ProcStamp.state(c);
      $listSet(out, n, s.pPath);
      n += 1;
      c = s.pParent;
      continue;
    }
    $grant(c, "proc");
    if (c !== $capProc) throw new $ErrorCtor("internal error: not the `proc` root");
    break;
  }
  return out;
}

// ---------------------------------------------------------------------
// Native's checks (design item 2).
// ---------------------------------------------------------------------

// Native's `io_cstr` into a buffer of 4,096 bytes: no NUL, and shorter than
// that in UTF-8. The empty string passes here; its missing `/` fails later.
function $procPathOk(s) {
  const n = s.length;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) === 0) return false;
  return $utf8Bytes(s) < 4096;
}

function $procHasNul(s) {
  const n = s.length;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) === 0) return true;
  return false;
}

// Native's bound on `argv` and `envp` before it reserves them: at most
// 1,048,576 of each, and every string plus its NUL within 2^31 - 1 bytes
// together with the pointer arrays.
function $procSizeOk(args, env) {
  const count = args.length;
  const envCount = env.length;
  if (count > 1048576 || envCount > 1048576) return false;
  let bytes = (count + envCount + 3) * 8;
  for (let list = 0; list < 2; list++) {
    const values = list === 0 ? args : env;
    const n = values.length;
    for (let i = 0; i < n; i++) {
      const len = $utf8Bytes(values[i]);
      if (bytes > 2147483647 - len - 1) return false;
      bytes += len + 1;
    }
  }
  return true;
}

// An environment entry: no NUL, and a `=` after a nonempty name.
function $procEntryOk(s) {
  if ($procHasNul(s)) return false;
  const n = s.length;
  let name = 0;
  while (name < n && $codePointAt(s, name) !== 61) name += 1;
  return name > 0 && name < n;
}

// ---------------------------------------------------------------------
// Processes.
// ---------------------------------------------------------------------

class $ProcessStamp extends $Stamp {
  #p;
  constructor(o, p) {
    super(o);
    this.#p = p;
  }
  static state(h) {
    return h.#p;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #p in h;
  }
}

const $processOf = $ProcessStamp.state;
const $isProcess = $ProcessStamp.is;

// A process's state: node's `ChildProcess`, its three `Stream`s, whether it
// was reaped (`pDone`: 0 running, 1 reaped, -1 failed) and its status, the
// tasks that wait for it, and its entry in the open list.
function $ProcState(child, detached) {
  this.pChild = child;
  this.pDetached = detached;
  // S1-11: the child's process id, read once the spawn succeeds.
  this.pPid = 0;
  this.pStreams = null;
  this.pPipes = [];
  this.pDone = 0;
  this.pStatus = 0;
  this.pWaitHead = null;
  this.pWaitTail = null;
  this.pOpen = null;
  // `terminal:`: this child holds one count of `$procTerminalEnter`.
  this.pTerminal = false;
  // S1-12: a `p.tryWait()` found the child running (or, S1-13, a stop
  // killed it), so its exit is an event-loop event the program looks for:
  // it counts in `$loopPending` until the child is reaped, and an idle
  // scheduler lets node's event loop run (and deliver that exit) instead
  // of blocking in `Atomics.wait` for the next sleep.
  this.pPolled = false;
  // S1-13: the task that started it, while the child runs, and the next
  // child of that task's list (`procs`): the child is killed once the task
  // is asked to stop (`$procStopOwned`).
  this.pOwner = null;
  this.pOwnNext = null;
  // The request its task served when it started (`$procOwn`).
  this.pRequest = 0;
}
$ProcState.prototype = $NoProto;

// `terminal:` (native's `io_terminal_enter`, as system(3)): while any
// terminal child lives, this process keeps a no-op listener for SIGINT and
// SIGQUIT, so a terminal's Ctrl-C or Ctrl-\ does not end it, and the child
// takes the signal. libuv starts each child with default dispositions. The
// last child's exit removes both listeners: node's default comes back,
// unless `signals` or `signals.capture("quit")` listens, or a secret read
// whose listener a stop deferred gets it then (`$procTerminalLeave`).
const $processOffFn = process.removeListener;
let $procTerminalCount = 0;
function $procTerminalIgnore() {}
function $procTerminalEnter() {
  $procTerminalCount += 1;
  if ($procTerminalCount !== 1) return;
  $apply($processOnFn, $process, ["SIGINT", $procTerminalIgnore]);
  $apply($processOnFn, $process, ["SIGQUIT", $procTerminalIgnore]);
}
function $procTerminalLeave(p) {
  if (!p.pTerminal) return;
  p.pTerminal = false;
  $procTerminalCount -= 1;
  if ($procTerminalCount !== 0) return;
  // A secret read whose SIGQUIT listener a `signals.stop()` deferred to
  // this end (jsgen-runtime-caps.js, `$signalsStop`) gets it first, so
  // SIGQUIT never has no listener while the read has the terminal raw.
  // `typeof`: a build without the secret read's runtime has no
  // `$secretActive` at all; one with it has `$signalListeners` too.
  if (typeof $secretActive !== "undefined" && $secretActive !== null && !$secretQuit) {
    const quitHeld = $signalListeners[3] !== null;
    if (!quitHeld) {
      try {
        $apply($processOnFn, $process, ["SIGQUIT", $secretOnSignal]);
        $secretQuit = true;
      } catch (e) {
        // No listener: the read keeps what node gives.
      }
    }
  }
  $apply($processOffFn, $process, ["SIGINT", $procTerminalIgnore]);
  $apply($processOffFn, $process, ["SIGQUIT", $procTerminalIgnore]);
}

function $ProcWaiter(task) {
  this.task = task;
  this.pNext = null;
  // `p.wait(timeout_ms:)`'s timer, or null.
  this.pTimer = null;
}
$ProcWaiter.prototype = $NoProto;

function $ProcStreams() {}
$ProcStreams.prototype = $NoProto;

// Children still running, each unref'd when `main` ends (design item 7).
function $ProcOpen(state) {
  this.pState = state;
  this.pPrev = null;
  this.pNext = null;
}
$ProcOpen.prototype = $NoProto;

let $procOpenHead = null;

function $procTrack(p) {
  const r = new $ProcOpen(p);
  r.pNext = $procOpenHead;
  if ($procOpenHead !== null) $procOpenHead.pPrev = r;
  $procOpenHead = r;
  p.pOpen = r;
}

function $procUntrack(p) {
  const r = p.pOpen;
  if (r === null) return;
  p.pOpen = null;
  if (r.pPrev !== null) r.pPrev.pNext = r.pNext;
  else if ($procOpenHead === r) $procOpenHead = r.pNext;
  if (r.pNext !== null) r.pNext.pPrev = r.pPrev;
  r.pPrev = null;
  r.pNext = null;
}

// Called when `main` ends: no child keeps node's event loop alive. Their
// pipes are sockets, which `$netRelease` unrefs.
function $procRelease() {
  for (let r = $procOpenHead; r !== null; r = r.pNext) {
    try {
      $apply($cpUnref, r.pState.pChild, []);
    } catch (e) {
      // Already gone.
    }
  }
}

// A stream that native opens on no descriptor (a detached child's): every
// read and write is "I/O failed".
function $procDeadStream() {
  const st = new $StreamState(-1);
  st.sClosed = true;
  return $handle($StreamStamp, st);
}

// A pipe as a `Stream`: C3's socket stream, reading or writing only.
function $procPipe(sock, canRead) {
  if (sock === null || typeof sock !== "object") return $procDeadStream();
  const h = $sockStream(sock);
  const k = $streamOf(h).sSock;
  k.nCanRead = canRead;
  k.nCanWrite = !canRead;
  k.nOneWay = true;
  return h;
}

// Each child this program started that
// node has not reaped yet, by its pid, for `proc.alive` (`$procOpAlive`).
const $procByPid = new $MapCtor();

// The child was reaped, or node gave up on it: the waiting tasks wake.
function $procSettle(p, done, status) {
  if (p.pDone !== 0) return;
  p.pDone = done;
  p.pStatus = status;
  if (p.pPid > 0 && $apply($mapGetFn, $procByPid, [p.pPid]) === p) $apply($mapDeleteFn, $procByPid, [p.pPid]);
  if (p.pPolled) {
    p.pPolled = false;
    $loopPending -= 1;
  }
  $procTerminalLeave(p);
  $procUntrack(p);
  $procDisown(p);
  const woken = new $Array(0);
  let n = 0;
  while (p.pWaitHead !== null) {
    const w = p.pWaitHead;
    p.pWaitHead = w.pNext;
    $timeoutStop(w.pTimer);
    w.pTimer = null;
    const t = w.task;
    $hostEnd(t, true);
    t.input = done > 0 ? $procStatusValue(status) : $ioErrorText($msgProcFailed);
    $listSet(woken, n, t);
    n += 1;
  }
  p.pWaitTail = null;
  if (!$dead) $netWakeAll(woken, n);
}

// S1-13: a child that `t` started joins its list, unless it is detached:
// a detached child outlives the task.
function $procOwn(t, p) {
  if (t === null || p.pDetached) return;
  p.pOwner = t;
  p.pRequest = t.request;
  p.pOwnNext = t.procs;
  t.procs = p;
}

// The child was reaped: it leaves its task's list.
function $procDisown(p) {
  const t = p.pOwner;
  if (t === null) return;
  p.pOwner = null;
  let prev = null;
  let at = t.procs;
  while (at !== null && at !== p) {
    prev = at;
    at = at.pOwnNext;
  }
  if (at !== null) {
    if (prev === null) t.procs = p.pOwnNext;
    else prev.pOwnNext = p.pOwnNext;
  }
  p.pOwnNext = null;
}

// S1-13: `t` was asked to stop: each child it started that still runs is
// killed (SIGKILL), as native's I/O runtimes do. Node starts no child in a
// group of its own, so the child alone is killed. A service's runner kills
// only the children of the request it serves, not those an earlier
// request left in the service's state.
function $procStopOwned(t) {
  for (let p = t.procs; p !== null; p = p.pOwnNext) {
    if (p.pDone !== 0 || p.pRequest !== t.request) continue;
    try {
      $apply($cpKill, p.pChild, [9]);
    } catch (e) {
      // A child that is gone takes no signal.
    }
    // Its exit is an event-loop event, as a polled child's is: until node
    // reaps it, an idle scheduler lets the event loop run instead of
    // blocking in `Atomics.wait` for the next sleep, so the killed child
    // does not stay a zombie through a sleep.
    if (!p.pPolled) {
      p.pPolled = true;
      $loopPending += 1;
    }
  }
}
$stopProcs = $procStopOwned;

// The status as the checker's `int`: a full 64-bit range, so a `bigint`.
function $procStatusValue(status) {
  return $BigInt(status);
}

// Node's `exit` event: `(code, null)` for an exit, `(null, name)` for a
// signal, as native's `128 + (status & 127)` or `(status >> 8) & 255`.
function $procOnExit(p, code, signal) {
  if (typeof signal === "string") {
    // Native always has the number (`128 + (status & 127)`). A name that
    // is not in the table has no number to report, so the wait is "I/O
    // failed" rather than a status native would never give.
    const number = $apply($mapGetFn, $signalNumbers, [signal]);
    if (typeof number === "number") $procSettle(p, 1, 128 + number);
    else $procSettle(p, -1, 0);
    return;
  }
  if (typeof code === "number" && code >= 0) {
    $procSettle(p, 1, code & 255);
    return;
  }
  $procSettle(p, -1, 0);
}

// Whether `s` holds code unit `c`.
function $procHasUnit(s, c) {
  const n = s.length;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) === c) return true;
  return false;
}

// The name of an environment entry: the text before its first `=`, or the
// whole entry when it has none.
function $procEntryName(s) {
  const n = s.length;
  let i = 0;
  while (i < n && $codePointAt(s, i) !== 61) i += 1;
  return i === n ? s : $cut(s, 0, i);
}

function $procListHas(list, name, entries) {
  const n = list.length;
  for (let i = 0; i < n; i++) {
    const v = list[i];
    if (entries) {
      if ($procHasUnit(v, 61) && $procEntryName(v) === name) return true;
    } else if (v === name) return true;
  }
  return false;
}

// The child's environment (native's `io_start_callback`): `env:` alone, or
// with `inherit: true` each entry of this process's environment copy that
// `unset:` does not name and that no `env:` entry replaces, then `env:`.
// S1-11: with an `inherit:` list (`keep`, the list in `names`), each entry
// that the list does name, in place of each that `unset:` does not.
function $procEnvironment(given, inherit, names, keep) {
  if (!inherit) return given;
  const out = new $Array(0);
  let k = 0;
  const parent = $envEntries;
  const n = parent.length;
  for (let i = 0; i < n; i++) {
    const name = $procEntryName(parent[i]);
    if (name.length === 0 || $procListHas(names, name, false) !== keep || $procListHas(given, name, true)) continue;
    $listSet(out, k, parent[i]);
    k += 1;
  }
  const m = given.length;
  for (let i = 0; i < m; i++) {
    $listSet(out, k, given[i]);
    k += 1;
  }
  return out;
}

// The value of the first `PATH=` entry of `list`, or `null`.
function $procPathOf(list) {
  const n = list.length;
  for (let i = 0; i < n; i++) {
    const v = list[i];
    if (v.length >= 5 && $codePointAt(v, 4) === 61 && $cut(v, 0, 5) === "PATH=") return $cut(v, 5, v.length);
  }
  return null;
}

// Native's `io_path_search`: execvp's search, but only absolute entries
// count, and a candidate must be a regular file, after links, that this
// process may execute. The first `dir/name`, or `null`.
function $procSearch(dirs, name) {
  const n = dirs.length;
  const nameBytes = $utf8Bytes(name);
  for (let at = 0; at <= n; ) {
    let end = at;
    while (end < n && $codePointAt(dirs, end) !== 58) end += 1;
    let stop = end;
    while (stop - at > 1 && $codePointAt(dirs, stop - 1) === 47) stop -= 1;
    const dir = $cut(dirs, at, stop);
    at = end + 1;
    if (dir.length === 0 || $codePointAt(dir, 0) !== 47 || $procHasNul(dir)) continue;
    if ($utf8Bytes(dir) + 1 + nameBytes >= 4096) continue;
    const candidate = dir === "/" ? "/" + name : dir + "/" + name;
    try {
      if (($fsStatSync(candidate, $fsBigStats).mode & 0o170000n) !== 0o100000n) continue;
      $procAccessSync(candidate, 1);
    } catch (e) {
      continue;
    }
    return candidate;
  }
  return null;
}

// Native's `io_resolve_relative`: a relative path with a `/` as an absolute
// one, from the directory the program started in (`$cwd0`, a real path),
// with `.` and empty components dropped and `..` removing the one before
// it. `null` when the directory is unknown, the result does not fit in
// 4,096 bytes, or the path ends in `/`.
function $procResolve(p) {
  const n = p.length;
  if (n === 0 || $codePointAt(p, n - 1) === 47 || $cwd0 === null) return null;
  let out = $cwd0;
  for (let at = 0; at < n; ) {
    let end = at;
    while (end < n && $codePointAt(p, end) !== 47) end += 1;
    const part = $cut(p, at, end);
    at = end + 1;
    if (part === "..") {
      let k = out.length;
      while (k > 1 && $codePointAt(out, k - 1) !== 47) k -= 1;
      if (k > 1) k -= 1;
      out = $cut(out, 0, k);
    } else if (part.length > 0 && part !== ".") {
      if ($utf8Bytes(out) + 1 + $utf8Bytes(part) >= 4096) return null;
      out = out === "/" ? "/" + part : out + "/" + part;
    }
  }
  return out;
}

// S1-11: the `IoError` of the first entry of `list`, an `inherit:` or
// `unset:` list, that is no variable name (empty, or holding `=` or NUL):
// kind "invalid", and a message that names it, quoted as `print` quotes a
// String (`$showQuote`), after `label`. `null` when each is a name.
// Native's `@lsc.env_names_refused`.
function $procBadName(label, list) {
  const n = list.length;
  for (let i = 0; i < n; i++) {
    const r = list[i];
    if (r.length === 0 || $procHasNul(r) || $procHasUnit(r, 61)) {
      return $ioErrorText(label + $showQuote(r) + " is not a variable name", "invalid");
    }
  }
  return null;
}

// The variables a child started with
// `confine:` but without the `env` grant keeps, the ones the runtime reads
// (runtime/sandbox.lsc, `keptName`).
const $procKept = ["LSC_CPU_WORKERS", "LSC_CPU_WORKERS_LOG", "LSC_RUN_SCRIPT", "TMPDIR"];

// Whether the `NAME=value` entry `entry` names a kept variable.
function $procKeptEntry(entry) {
  const at = entry.indexOf("=");
  return at > 0 && $procKept.indexOf(entry.slice(0, at)) >= 0;
}

// S1-13: a child start waiting for the scrub's queues, whose task was
// asked to stop: the wait's callback is voided, and the start goes on to
// its stop check, which starts no child.
function $procQueueCancel(t, on) {
  if (on.waiter.cancelled) return;
  $scrubDrainCancel(on.waiter);
  on.done(null, null);
}

function* $procStartOp(c, path, args, env, detach, inherit, unset, cwd, terminal, owner, grants, pipes = []) {
  const extra = [];
  if (pipes.length % 2 !== 0) return $ioErrorText("pipes: descriptor 0 has a malformed declaration", "invalid");
  for (let i = 0; i < pipes.length; i += 2) {
    const fd = $Number(pipes[i]), direction = $Number(pipes[i + 1]);
    if ((fd !== fd || fd % 1 !== 0) || fd < 3 || fd > 255) return $ioErrorText("pipes: descriptor " + pipes[i] + " is outside 3..255", "invalid");
    if (direction !== 0 && direction !== 1) return $ioErrorText("pipes: descriptor " + fd + " has an invalid direction", "invalid");
    for (let j = 0; j < extra.length; j++) if (extra[j].fd === fd) return $ioErrorText("pipes: descriptor " + fd + " is declared twice", "invalid");
    extra[extra.length] = {fd, direction};
  }
  // S1-11: an `inherit:` list, which native takes in `unset:`'s place (the
  // checker made `unset:` empty). A name in either that is no variable
  // name fails the call before any other check, as on native.
  const keep = inherit !== true && inherit !== false && inherit !== null;
  const unsetList = unset === null ? new $Array(0) : unset;
  const badInherit = keep ? $procBadName("inherit: ", inherit) : null;
  if (badInherit !== null) return badInherit;
  const badUnset = $procBadName("unset: ", unsetList);
  if (badUnset !== null) return badUnset;
  // S1-01: an empty path names no program, under a narrowing too: "the
  // path is empty", of kind "notFound", as native's `call_unless_empty`.
  if (path === "") return $ioErrorText($msgEmptyPath, "notFound");
  const chain = $procChain(c);
  const n = chain.length;
  // A bare name, nonempty with no `/`, is looked up on `PATH`.
  const bare = path.length > 0 && !$procHasUnit(path, 47) && $procPathOk(path);
  // A relative path with a `/` resolves against this program's working
  // directory, never `cwd:`, and a narrowing must hold the absolute result.
  const relative = !bare && path.length > 0 && $codePointAt(path, 0) !== 47;
  let file = path;
  if (relative) {
    const resolved = $procPathOk(path) ? $procResolve(path) : null;
    for (let i = 0; i < n; i++) if (resolved === null || chain[i] !== resolved) return $ioSandbox();
    if (resolved === null) return $ioErrorText($msgProcFailed);
    file = resolved;
  } else if (!bare) {
    for (let i = 0; i < n; i++) if (chain[i] !== path) return $ioSandbox();
    if (!$procPathOk(path) || $codePointAt(path, 0) !== 47) return $ioErrorText($msgProcFailed);
  }
  if (cwd !== null && cwd.length === 0) return $procStartError(path, $msgProcCwd, "notFound");
  if (cwd !== null && !$procPathOk(cwd)) return $ioErrorText($msgProcFailed);
  const given = env === null ? new $Array(0) : env;
  const removed = keep ? inherit : unsetList;
  if (removed.length > 1048576) return $ioErrorText($msgProcFailed);
  // `inherit:` needs `env` (the checker requires it); check the grant too.
  if (inherit === true || keep) $grant($capEnv, "env");
  // `terminal:` needs `stdio` (the checker requires it); check the grant too.
  const shared = terminal === true;
  if (shared) $grant($capStdio, "stdio");
  let environment = $procEnvironment(given, keep || inherit === true, removed, keep);
  if (bare) {
    // The child's `PATH` only, as native: never this process's own.
    const dirs = $procPathOf(environment);
    const found = dirs === null ? null : $procSearch(dirs, path);
    for (let i = 0; i < n; i++) {
      if (chain[i] !== path && (found === null || chain[i] !== found)) return $ioSandbox();
    }
    if (found === null) {
      return $procStartError(path, dirs === null ? $msgProcNoPath : $msgProcNotOnPath, "notFound");
    }
    file = found;
  }
  // `confine:`, as native's
  // `startCall`: without `env`, the child keeps only the runtime's own
  // variables, of the start's own list, and an `env:` entry the cut would
  // drop fails the start. Node holds no OS rules: only `best_effort`
  // starts the child, with the language's checks alone, as on macOS.
  // The grants come as the String `grantsText` packs (compiler/lsc/
  // carried/proc_grants.lsc), passed as it is (compiler/lsc/js_gen.lsc):
  // their bits in decimal, which this reads, then a NUL byte before each of
  // their paths, which node holds no rule for. `null`, a `contain:` without
  // `confine:`, is none.
  if (grants === null) grants = 0;
  if (typeof grants === "string") {
    let bits = 0;
    for (let i = 0; i < grants.length; i++) {
      const digit = $codePointAt(grants, i) - 48;
      if (digit < 0 || digit > 9) break;
      bits = bits * 10 + digit;
    }
    grants = bits;
  }
  const confined = grants !== undefined && grants !== 0;
  if (confined && (grants & 32) === 0) {
    for (let i = 0; i < given.length; i++) {
      if (!$procKeptEntry(given[i])) return $procStartError(path, $msgProcConfineEnv, "invalid");
    }
    let kept = 0;
    for (let i = 0; i < environment.length; i++) if ($procKeptEntry(environment[i])) kept++;
    const cut = new $Array(kept);
    let n = 0;
    for (let i = 0; i < environment.length; i++) {
      if ($procKeptEntry(environment[i])) $listSet(cut, n++, environment[i]);
    }
    environment = cut;
  }
  if (confined && (grants & 64) === 0) return $procStartError(path, $msgProcConfineSystem, "unsupported");
  if (!$procSizeOk(args, environment)) return $ioErrorText($msgProcFailed);
  const count = args.length;
  const argv = new $Array(count + 1);
  $listSet(argv, 0, path);
  for (let i = 0; i < count; i++) {
    const a = args[i];
    if ($procHasNul(a)) return $ioErrorText($msgProcFailed);
    $listSet(argv, i + 1, a);
  }
  const envCount = environment.length;
  const envPairs = new $Array(envCount);
  for (let i = 0; i < envCount; i++) {
    const entry = environment[i];
    if (!$procEntryOk(entry)) return $ioErrorText($msgProcFailed);
    $listSet(envPairs, i, entry);
  }
  if (!$procEnvOk) return $ioErrorText($msgProcFailed);
  if (!$procCloseInherited()) return $ioErrorText($msgProcFailed);
  // Scrub-on-write: both held lines go out, and the child starts only once
  // they and every write queued before them have reached the descriptors,
  // so a child that shares one writes after them.
  // A stop ends that wait, and then no child starts.
  $scrubReleaseNow(0);
  if ($scrubPending()) {
    const t = $current;
    yield (done) => {
      let parked = false;
      const waiter = $scrubAfterQueues(() => {
        if (parked) {
          t.onCancel = null;
          t.cancelOn = null;
        }
        done(null, null);
      });
      if (waiter.cancelled || !$scrubPending()) return;
      parked = true;
      t.onCancel = $procQueueCancel;
      t.cancelOn = { __proto__: null, waiter, done };
    };
    if (t.stop) return $ioErrorText($msgProcFailed);
  }
  const detached = detach === true;
  let child;
  try {
    child = new $ChildProcess();
  } catch (e) {
    return $ioErrorText($msgProcFailed);
  }
  const p = new $ProcState(child, detached);
  // Node reports a failed start, and a failed `kill`, as an `error` event,
  // which would end the program without a listener. A start failure is
  // reported by `spawn`'s own result below; an exit that node cannot read
  // ends every wait with "I/O failed".
  //
  // Libuv reaps every child that has ended (waitpid), and only then
  // runs their exit callbacks, one at a time, with node's ticks between
  // them; node's callback emits this child's `exit`, or `error` for an
  // exit it cannot read. A task run from one child's callback (its waiters
  // wake at once, `$netWakeAll`) could see another child reaped but not
  // yet settled, `pDone` still 0, and signal its pid, which the system may
  // have given another process by then (`$procSendSignal`, `$procKill`).
  // So each such callback holds every slice until the host's next turn,
  // after the whole batch (`$sliceHold`, jsgen-runtime-tasks.js).
  $apply($cpOn, child, [
    "error",
    () => {
      if ($dead) return;
      const code = $ownValue(child, "exitCode");
      if (typeof code === "number" && code < 0) {
        $sliceHold();
        $procSettle(p, -1, 0);
      }
    },
  ]);
  $apply($cpOn, child, [
    "exit",
    (code, signal) => {
      if ($dead) return;
      $sliceHold();
      $procOnExit(p, code, signal);
    },
  ]);
  const options = {
    __proto__: null,
    file: file,
    args: argv,
    envPairs: envPairs,
    // Read by no node release this was tested on; if a later one reads
    // `env` in place of `envPairs`, the child still gets no variable.
    env: { __proto__: null },
    // `terminal:`: libuv hands the child this process's descriptors 0 to 2
    // (`inherit`), as native's inherit file actions do.
    stdio: $listCopy(detached ? $procStdioNull : shared ? $procStdioInherit : $procStdioPipes),
    detached: detached,
    windowsHide: false,
  };
  for (let i = 0; i < extra.length; i++) {
    while (options.stdio.length <= extra[i].fd) options.stdio[options.stdio.length] = "ignore";
    options.stdio[extra[i].fd] = "pipe";
  }
  // Libuv changes the child's folder before it executes `file`, an
  // absolute path, as native's chdir file action does.
  if (cwd !== null) options.cwd = cwd;
  // `terminal:`: before the spawn, so a Ctrl-C right after it cannot end
  // this process; the child's exit, or a failed spawn, removes it.
  if (shared) {
    p.pTerminal = true;
    $procTerminalEnter();
  }
  let err;
  try {
    err = $apply($cpSpawn, child, [options]);
  } catch (e) {
    $procTerminalLeave(p);
    // Node throws for an error other than EACCES, EAGAIN, EMFILE, ENFILE
    // and ENOENT, such as ENOTDIR, with its number as `errno`; a refusal by
    // the permission model has none.
    const thrown = $errorErrno(e);
    return typeof thrown === "number" ? $procSpawnFailure(path, file, cwd, thrown) : $ioErrorText($msgProcFailed);
  }
  if (err !== 0 && err !== undefined) {
    p.pDone = -1;
    $procTerminalLeave(p);
    return $procSpawnFailure(path, file, cwd, err);
  }
  // S1-11: `p.pid`. A spawn that succeeded set the child's own `pid`; one
  // that did not is stopped and fails, as native's start without a pid.
  const pid = $ownValue(child, "pid");
  if (typeof pid !== "number" || !(pid >= 1 && pid <= 2147483647)) {
    try {
      $apply($cpKill, child, [9]);
    } catch (e) {
      // Nothing to stop.
    }
    p.pDone = -1;
    $procTerminalLeave(p);
    return $ioErrorText($msgProcFailed);
  }
  p.pPid = pid;
  $apply($mapSetFn, $procByPid, [pid, p]);
  // S1-13: the child dies with its task's stop.
  $procOwn(owner, p);
  if (p.pOwner !== null && owner.stop) $procStopOwned(owner);
  const streams = new $ProcStreams();
  if (shared) {
    // No pipe: each stream is "I/O failed", as native's, and as a detached
    // child's. The child is tracked, so `p.wait()` yields its status.
    streams[0] = $procDeadStream();
    streams[1] = $procDeadStream();
    streams[2] = $procDeadStream();
    if (p.pDone === 0) $procTrack(p);
  } else if (detached) {
    streams[0] = $procDeadStream();
    streams[1] = $procDeadStream();
    streams[2] = $procDeadStream();
    try {
      $apply($cpUnref, child, []);
    } catch (e) {
      // Nothing waits for it either way.
    }
  } else {
    streams[0] = $procPipe($ownValue(child, "stdin"), false);
    streams[1] = $procPipe($ownValue(child, "stdout"), true);
    streams[2] = $procPipe($ownValue(child, "stderr"), true);
    if (p.pDone === 0) $procTrack(p);
  }
  p.pStreams = streams;
  p.pPipes = extra;
  const childStreams = $ownValue(child, "stdio");
  for (let i = 0; i < extra.length; i++) extra[i].stream = $procPipe(childStreams[extra[i].fd], extra[i].direction === 1);
  return $handle($ProcessStamp, p);
}

// `ProcessOutput(status: s, stdout: o, stderr: e)`: the built-in struct
// that `proc.output` gives (compiler/lsc/carried/proc_output.lsc builds
// it). It lives here, in the program runtime: a library build names no `stderr`
// (tests/node_boundary.rs), and its `proc` is `$noCapability`.
function $processOutputMake(status, stdout, stderr) {
  const o = new $Struct("ProcessOutput");
  o.status = status;
  o.stdout = stdout;
  o.stderr = stderr;
  return $ObjectFreeze(o);
}

// `p.stdin`, `p.stdout` and `p.stderr`: the same `Stream` each time.
function $procStream(h, index) {
  return $processOf(h).pStreams[index];
}

// A declared parent end, checked against the requested pipe direction.
function $procPipeEnd(h, fd, reader) {
  const p = $processOf(h);
  const n = $Number(fd);
  for (let i = 0; i < p.pPipes.length; i++) {
    const pipe = p.pPipes[i];
    if (pipe.fd === n) {
      if ((pipe.direction === 1) === reader) return pipe.stream;
      return $ioErrorText((reader ? "p.reader(" : "p.writer(") + fd + "): descriptor " + fd + (reader ? " is the child's .read end; use p.writer(" : " is the child's .write end; use p.reader(") + fd + ")", "invalid");
    }
  }
  return $ioErrorText((reader ? "p.reader(" : "p.writer(") + fd + "): no pipe is declared on descriptor " + fd, "invalid");
}

// S1-11: `p.pid`, the child's process id, as native's `lsc_process_pid`;
// `safe` says whether the result is a number or a bigint.
function $procPid(h, safe) {
  const pid = $processOf(h).pPid;
  return safe ? pid : $BigInt(pid);
}

// `code <= p.wait()`. With `timeout_ms: ms` (native's
// `lsc_process_wait_timeout`; `undefined` without it), a child not reaped
// within `ms` gives `IoError("timed out")`; it runs on, and a later wait
// still gives its status.
function $procWait(h, ms) {
  const t = $current;
  const p = $processOf(h);
  if (p.pDetached || p.pDone < 0) {
    t.input = $ioErrorText($msgProcFailed);
    return $YIELD;
  }
  if (p.pDone > 0) {
    t.input = $procStatusValue(p.pStatus);
    return $YIELD;
  }
  const w = new $ProcWaiter(t);
  if (p.pWaitTail === null) p.pWaitHead = w;
  else p.pWaitTail.pNext = w;
  p.pWaitTail = w;
  $hostStart(t, true);
  if (ms !== undefined) w.pTimer = $timeoutArm($readDeadline(ms), () => $procWaitTimedOut(p, w));
  // S1-13: a stop ends the wait as its deadline would.
  t.onCancel = $procWaitCancel;
  t.cancelOn = p;
  return $PARK;
}

function $procWaitCancel(t, p) {
  for (let w = p.pWaitHead; w !== null; w = w.pNext) {
    if (w.task !== t) continue;
    $timeoutStop(w.pTimer);
    $procWaitTimedOut(p, w);
    return;
  }
}

// `p.wait(timeout_ms:)` ran out: the waiter leaves the list, and its task
// gets "timed out".
function $procWaitTimedOut(p, w) {
  w.pTimer = null;
  let prev = null;
  let at = p.pWaitHead;
  while (at !== null && at !== w) {
    prev = at;
    at = at.pNext;
  }
  if (at === null) return;
  if (prev === null) p.pWaitHead = w.pNext;
  else prev.pNext = w.pNext;
  if (p.pWaitTail === w) p.pWaitTail = prev;
  w.pNext = null;
  const t = w.task;
  $hostEnd(t, true);
  t.input = $ioTimedOut();
  $hostWake(t);
}

function* $procWaitTask(h, ms) {
  return yield $procWait(h, ms);
}

// `code <= p.tryWait()` (S1-12), as native's `lsc_process_try_wait`: the
// status of a child that has been reaped, or `null` while it runs. It never
// parks.
function $procTryWait(h) {
  const t = $current;
  const p = $processOf(h);
  if (p.pDetached || p.pDone < 0) t.input = $ioErrorText($msgProcFailed);
  else if (p.pDone > 0) t.input = $procStatusValue(p.pStatus);
  else {
    t.input = null;
    if (!p.pPolled) {
      p.pPolled = true;
      $loopPending += 1;
    }
  }
  return $YIELD;
}

function* $procTryWaitTask(h) {
  return yield $procTryWait(h);
}

// `now p.kill()` and `now p.kill(force: true)`: SIGTERM or SIGKILL, only
// while the child is not reaped, as native's `io_kill_callback`.
function $procKill(h, force) {
  const p = $processOf(h);
  if (p.pDone !== 0) return;
  try {
    $apply($cpKill, p.pChild, [force === true ? 9 : 15]);
  } catch (e) {
    // A child that is gone takes no signal, as native ignores `kill`'s result.
  }
}

// `proc.sendSignal(p, name)`, as native's `lsc_process_send_signal`
// (runtime/processes.lsc): the signal node names `signal`, "SIGHUP" or
// "SIGSTOP", to the child `p`, only while node has not reaped it. Tasks run on node's one thread,
// so no reap comes between the check of `pDone` and the send; and no task
// runs while node delivers a batch of exits (`$sliceHold`), so no
// task sees a child that libuv has reaped and its `exit` callback has not
// yet settled (`$procSettle`). `pDone` 0 is a child not reaped, its pid
// still its own, running or a zombie, as under native's reaper lock.
// Under any narrowing of `proc` it sends nothing:
// "permission denied", of kind "sandbox". A child already reaped, or one
// node gave up on, gets "not found", of kind "notFound"; a kill(2) that
// fails gives its error, in native's words (`osFailure`).
function $procSendSignal(c, h, signal) {
  if ($procChain(c).length > 0) return $ioSandbox();
  const p = $processOf(h);
  if (p.pDone !== 0 || !(p.pPid > 0)) return $ioErrorMake($msgNotFound, "notFound");
  // Node's number for the name on this host (`$signalNumbers`): the
  // typer passed only names node knows.
  const number = $apply($mapGetFn, $signalNumbers, [signal]);
  if (typeof number !== "number") return $ioFailure("I/O failed");
  // The raw binding that `process.kill` looks up when it runs, captured
  // at load (jsgen-runtime-host.js): 0, or a negative errno where
  // `process.kill` throws, as `$procOpAlive` reads it.
  if (typeof $processRawKill === "function") {
    const r = $apply($processRawKill, $procProcess, [p.pPid, number]);
    if (r === 0) return null;
    return $procKillFailure(r);
  }
  try {
    $apply($processKillFn, $procProcess, [p.pPid, number]);
    return null;
  } catch (error) {
    return $ioErrorOf(error);
  }
}

// A signal send's failure, from libuv's raw kill answer `r`, a negated
// errno: named as native's `osFailure` names it, as an
// error shaped as libuv's, its code from node's own table.
function $procKillFailure(r) {
  return $ioErrorOf({ __proto__: null, code: $procErrnoCode(-r), errno: r });
}

// The name of error number `n` in node's own table (`os.constants.errno`),
// or "UNKNOWN", which `$osErrorMessage` names by the number alone.
function $procErrnoCode(n) {
  const name = $errnoNameOf(n);
  return name === undefined ? "UNKNOWN" : name;
}

// `now p.close()`: its three `Stream`s close, as native's
// `lsc_process_close`.
function $procClose(h) {
  const s = $processOf(h).pStreams;
  for (let i = 0; i < 3; i++) $streamClose(s[i]);
  const extra = $processOf(h).pPipes;
  for (let i = 0; i < extra.length; i++) $streamClose(extra[i].stream);
}

// ---------------------------------------------------------------------
// Entry points for generated code. Each returns the token its frame
// yields; the result is the task's `input`.
// ---------------------------------------------------------------------

function $procOpStart(c, path, args, env, detach, inherit, unset, cwd, terminal, grants, pipes) {
  const owner = $current;
  return $fsRun(() => $procStartOp(c, path, args, env, detach, inherit, unset, cwd, terminal, owner, grants, pipes), path);
}

function* $procStartTask(c, path, args, env, detach, inherit, unset, cwd, terminal, grants, pipes) {
  return yield $procOpStart(c, path, args, env, detach, inherit, unset, cwd, terminal, grants, pipes);
}

// Node cannot read Mach task exception ports, including on Darwin.
function $procContainSlots(c, safe) {
  $procChain(c);
  return safe ? 0 : $BigInt(0);
}

// Node holds none of the sandbox OS rules; only its system (3 in bits 16..23).
function $procSandboxSupport(c, safe) {
  $procChain(c);
  return safe ? 196608 : $BigInt(196608);
}

// Task 1973 part C: `proc.pid()` and `proc.umask(mask)`, as native's
// `lsc_proc_pid` and `lsc_proc_umask`: node's own pid (`$pid`, which
// jsgen-runtime-host.js captured), and umask(2) through `process.umask`,
// captured at load. Neither waits. `c` must be a `proc` chain that ends at
// `main`'s root. `safe` says whether the result is a number or a bigint, as
// `$clockNowMs`'s does. The mask is process-wide, so a narrowed `proc`
// (`proc.only(path)`, any chain with a path) gets -1 and changes nothing.
const $procProcess = process;
const $procUmaskFn = process.umask;

function $procOpPid(c, safe) {
  $procChain(c);
  return safe ? $pid : $BigInt($pid);
}

// `proc.parentPid()`, as native's `lsc_proc_parent_pid`: node's
// `process.ppid`, read on each call, as getppid(2) is, so a program whose
// parent has ended reads its new one. Node gives no getter to capture at
// load: `ppid` is a data property whose value a native accessor computes
// on each read (`Object.getOwnPropertyDescriptor(process, "ppid")` on node
// 26 is `{value, writable, ...}`, no `get`). So this reads `process`
// after load, which the runtime avoids for `argv` and `env`: here nothing
// else can replace it, since a node build runs no JavaScript but the
// runtime's and the program's own, which has no access to `process`. A
// value that is not a pid is the runtime's own error, never a wrong
// answer. It does not wait. `c` must be a `proc` chain that ends at
// `main`'s root; no narrowing limits it, as none limits `proc.selfPid()`.
function $procOpParentPid(c, safe) {
  $procChain(c);
  const ppid = $procProcess.ppid;
  if (!$isInteger(ppid) || !(ppid >= 0 && ppid <= 2147483647)) {
    throw new $ErrorCtor("internal error: process.ppid is not a process id");
  }
  return safe ? ppid : $BigInt(ppid);
}

// `proc.alive(pid)`, as native's
// `lsc_proc_alive`: kill with signal 0, which checks the pid and sends
// nothing. EPERM is a process under another user, so alive too; a pid
// outside 1..2^31-1 would name a process group: false.
function $procOpAlive(c, pid) {
  $procChain(c);
  const p = $Number(pid);
  if (!(p >= 1 && p <= 2147483647)) return false;
  // A child of this program's that has ended reads alive until node reaps
  // it, as a zombie does, and node reaps only while its event loop runs:
  // native's runtime reaps on its 10 ms tick, but an idle scheduler here
  // blocks in `Atomics.wait` through a sleep. So, as `p.tryWait()` does,
  // the child's exit becomes an event the program looks for: until it is
  // reaped, an idle scheduler lets node's event loop run, and the next
  // wait (a sleep) reaps it.
  const own = $apply($mapGetFn, $procByPid, [p]);
  if (own !== undefined && own.pDone === 0 && !own.pPolled) {
    own.pPolled = true;
    $loopPending += 1;
  }
  // The raw binding that `process.kill` looks up when it runs, captured
  // at load (jsgen-runtime-host.js): 0, or a negative errno where
  // `process.kill` throws. EPERM is 1 and ESRCH 3 on every Unix.
  if (typeof $processRawKill === "function") {
    const r = $apply($processRawKill, $procProcess, [p, 0]);
    if (r === 0 || r === -1) return true;
    if (r === -3) return false;
    throw new $ErrorCtor(`kill(${p}, 0) failed with errno ${-r}`);
  }
  try {
    $apply($processKillFn, $procProcess, [p, 0]);
    return true;
  } catch (error) {
    // EPERM: the process exists, under another user. Only ESRCH is no
    // process; any other failure is the runtime's, never a `false`.
    const code = $errorCode(error);
    if (code === "EPERM") return true;
    if (code === "ESRCH") return false;
    throw error;
  }
}

function $procOpUmask(c, mask, safe) {
  const narrowed = $procChain(c).length > 0;
  const m = $Number(mask);
  if (narrowed || !(m >= 0 && m <= 511)) return safe ? -1 : -1n;
  const old = $apply($procUmaskFn, $procProcess, [m]);
  return safe ? old : $BigInt(old);
}

// ---------------------------------------------------------------------
// L3.5: registered cleanups ("Node" in the errors design).
// `fs.removeOnExit(path)` and `p.stopOnExit()` each add an entry to one
// list, newest first, and give a `Cleanup` handle; `now c.cancel()` takes
// an entry out. The list runs, each entry at most once and no user code:
// 1. on a normal end, from the process's `exit` event, after `main`'s
//    error line and every write (`$cleanupsExit`); a failed entry writes
//    `lsc: cleanup failed: ...` and makes a 0 status 1;
// 2. on an abort, after its line and before its SIGKILL (`$dieWith`);
// Never after a signal from outside. Node gap: native also runs the list
// on SIGHUP, SIGINT and SIGTERM, but node runs a signal's listener only
// between turns of its event loop, so a listener would keep a busy program
// from ending at all; here those signals end the program at once, as
// before, and the list does not run. With scrub-on-write on, the runtime
// listens for them only while a line is held or a write queued, and for
// two turns of node's event loop after (jsgen-runtime-caps.js,
// `$scrubSignalRetiring`), and releases the held output before the
// signal's end (jsgen-runtime-caps.js, `$scrubOnSignal`).
// Registering does no I/O. A removal at exit is `fs.remove`'s, made
// synchronous: the same narrowing checks and the same walk. A stop sends
// SIGTERM to a child not yet reaped. Node gap: an `exit` listener cannot
// wait, so a stop sends no SIGKILL after it, where native waits up to
// 1,000 ms for the reap and then sends SIGKILL.
// ---------------------------------------------------------------------

class $CleanupStamp extends $Stamp {
  #c;
  constructor(o, c) {
    super(o);
    this.#c = c;
  }
  static state(h) {
    return h.#c;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #c in h;
  }
}

const $cleanupOf = $CleanupStamp.state;
const $isCleanup = $CleanupStamp.is;

// One entry: a removal of `cPath` under the `fs` capability `cCap`, or a
// stop of the child `cProc` (a `$ProcState`). `cDone` once it ran or was
// cancelled; it is then off the list, and holds neither.
function $Cleanup(path, cap, proc) {
  this.cPath = path;
  this.cCap = cap;
  this.cProc = proc;
  this.cDone = false;
  this.cPrev = null;
  this.cNext = null;
}
$Cleanup.prototype = $NoProto;

let $cleanupHead = null;
// A cleanup failed: a normal end's status 0 becomes 1.
let $cleanupsFailed = false;
// The `exit` listener, once.
let $cleanupsHooked = false;
// kill(2)'s errors, as the raw `process._kill` returns them (negated).
const $cleanupEsrch = $ownValue($ownValue($osConstantsImport, "errno"), "ESRCH");
const $cleanupEperm = $ownValue($ownValue($osConstantsImport, "errno"), "EPERM");

// `p` made absolute against the starting directory, with each empty, `.`
// and `..` component taken out, by its text alone: no I/O. `null` when `p`
// is relative and the starting directory is unknown.
function $cleanupLexical(p) {
  const abs = $fsAbs(p);
  if (abs === null) return null;
  const parts = new $Array(0);
  let count = 0;
  let from = 0;
  const n = abs.length;
  for (let i = 0; i <= n; i++) {
    if (i < n && $codePointAt(abs, i) !== 47) continue;
    if (i > from) {
      const part = $cut(abs, from, i);
      if (part === "..") {
        if (count > 0) count -= 1;
      } else if (part !== ".") {
        $listSet(parts, count, part);
        count += 1;
      }
    }
    from = i + 1;
  }
  let out = "";
  for (let i = 0; i < count; i++) out += "/" + parts[i];
  return out === "" ? "/" : out;
}

// Whether `path` lies under each narrowing of `prefixes`, each its real
// path, pinned when the narrowing was made (`$fsUnder`): `path` with its parent resolved
// (`$cleanupResolved`), then made lexical (`$cleanupLexical`). The removal at exit resolves links,
// and is the check that holds.
function $cleanupInside(prefixes, path) {
  const target = $cleanupResolved(path);
  if (target === null) return false;
  const n = prefixes.length;
  for (let i = 0; i < n; i++) {
    const prefix = prefixes[i];
    if (!$fsPathOk(prefix)) return false;
    const under = $cleanupLexical(prefix);
    if (under === null || !$fsUnderPath(target, under)) return false;
  }
  return true;
}

// `path` made absolute with its parent resolved, as native's
// `lsc.io.registered_path` (runtime/io.lsc) resolves it, then lexical: the
// parent's longest prefix that resolves (`$fsRealpathNow`, synchronous,
// never on the whole path), then the parent's remaining names as written,
// then the last name as written, never followed. So a deploy's `current`
// link at the last name is the link itself, a folder not made yet keeps
// its names under the part that exists, and a link in the middle reads
// as where it leads. A prefix that fails other than for a missing name
// (ENOENT, ENOTDIR) keeps the lexical answer of its text alone.
function $cleanupResolved(path) {
  const abs = $fsAbs(path);
  if (abs === null) return null;
  let end = abs.length;
  while (end > 1 && $codePointAt(abs, end - 1) === 47) end -= 1;
  const whole = end === abs.length ? abs : $cut(abs, 0, end);
  if (whole === "/") return $cleanupLexical(path);
  const nameAt = $fsLastSlash(whole) + 1;
  let prefix = nameAt <= 1 ? "/" : $cut(whole, 0, nameAt - 1);
  const op = new $FsOp(null, null);
  for (;;) {
    $fsRealpathNow(op, prefix);
    if (op.fsErr === null && typeof op.fsVal === "string") {
      return $cleanupLexical(op.fsVal + "/" + $cut(whole, prefix.length, whole.length));
    }
    const code = op.fsErr === null ? $noErrno : $fsCode(op.fsErr);
    if ((code !== "ENOENT" && code !== "ENOTDIR") || prefix === "/") return $cleanupLexical(path);
    let at = $fsLastSlash(prefix);
    while (at > 0 && $codePointAt(prefix, at - 1) === 47) at -= 1;
    prefix = at <= 0 ? "/" : $cut(prefix, 0, at);
  }
}

// `c <= fs.removeOnExit(path)`'s value: a `Cleanup`, or the `IoError`
// `fs.remove(path)` gives for an empty path or one with a NUL, or its
// sandbox refusal for a path whose text lies outside a narrowing of `c`.
function $cleanupRemove(c, path) {
  const prefixes = $fsChain(c, false, true);
  if (path === "") return $ioPathed($ioErrorText($msgEmptyPath, "notFound"), path);
  const capped = prefixes.length > 0;
  if (!$fsPathOk(path)) return $ioPathed(capped ? $ioSandbox() : $ioErrorText($msgFailed), path);
  if (capped && !$cleanupInside(prefixes, path)) return $ioPathed($ioSandbox(), path);
  return $cleanupAdd(new $Cleanup(path, c, null));
}

// `p.stopOnExit()`.
function $cleanupStop(h) {
  return $cleanupAdd(new $Cleanup(null, null, $processOf(h)));
}

// `now c.cancel()`: the entry never runs. Again, or after it ran, nothing.
function $cleanupCancel(h) {
  $cleanupTake($cleanupOf(h));
}

function $cleanupAdd(entry) {
  entry.cNext = $cleanupHead;
  if ($cleanupHead !== null) $cleanupHead.cPrev = entry;
  $cleanupHead = entry;
  $cleanupsHook();
  return $handle($CleanupStamp, entry);
}

// `entry` off the list, done, and holding nothing.
function $cleanupTake(entry) {
  if (entry.cDone) return;
  entry.cDone = true;
  if (entry.cPrev !== null) entry.cPrev.cNext = entry.cNext;
  else if ($cleanupHead === entry) $cleanupHead = entry.cNext;
  if (entry.cNext !== null) entry.cNext.cPrev = entry.cPrev;
  entry.cPrev = null;
  entry.cNext = null;
  entry.cCap = null;
  entry.cProc = null;
}

// Runs every entry, newest first, each once: a removal or a stop. A failed
// one writes its line and is remembered. An entry that throws is a
// failure too, and the rest still run.
function $cleanupsRun() {
  while ($cleanupHead !== null) {
    const entry = $cleanupHead;
    const path = entry.cPath;
    const cap = entry.cCap;
    const p = entry.cProc;
    $cleanupTake(entry);
    let failure = null;
    try {
      failure = p !== null ? $cleanupStopNow(p) : $cleanupRemoveNow(cap, path);
    } catch (e) {
      failure = p !== null ? "stop " + p.pPid + ": " + $msgProcFailed : "remove " + path + ": " + $msgFailed;
    }
    if (failure === null) continue;
    $cleanupsFailed = true;
    $stderrWriteSync("lsc: cleanup failed: " + $mainErrorText(failure) + "\n");
  }
}

// A normal end's status, `code`, after the list ran: 1 for a 0 when a
// cleanup failed. Both `exit` listeners call it (`$cleanupsOnExit`, and
// jsgen-runtime-net.js's `$listenExitHook`), so the list runs once.
function $cleanupsExit(code) {
  $cleanupsRun();
  return code === 0 && $cleanupsFailed ? 1 : code;
}

// The process's `exit` event comes once node's event loop is empty: `main`
// returned, and its error line and every write are out. A status changed
// here is the one node exits with.
function $cleanupsOnExit(code) {
  const status = $cleanupsExit(typeof code === "number" ? code : 0);
  if (status !== code && typeof $exitCodeSetter === "function") $apply($exitCodeSetter, $process, [status]);
}

function $cleanupsHook() {
  if ($cleanupsHooked || !$armed) return;
  $cleanupsHooked = true;
  $apply($processOnFn, $process, ["exit", $cleanupsOnExit]);
}

// The removal at exit: `fs.remove(path)` under `c`, synchronous. A path
// already gone is no failure. The failure's text, or null.
function $cleanupRemoveNow(c, path) {
  const op = new $FsOp(null, null);
  const r = $cleanupDrive($cleanupRemoveOp(op, c, path));
  if (r === null) return null;
  if (!$isIoError(r)) return "remove " + path + ": " + $msgFailed;
  if ($isStruct(r, "NotFoundError")) return null;
  return "remove " + path + ": " + r.message;
}

// `$fsRemoveOp`, with the last step synchronous on the root `fs` too: an
// `exit` listener runs no callback.
function* $cleanupRemoveOp(op, c, path) {
  const prefixes = $fsChain(c, false, true);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  if (op.fsCode === "") return $fsRemoveSync(canonical);
  return $fsConfined(op, op.fsCode, canonical, $fsRemoveSync, $fsWalkError);
}

// Runs the runtime generator `gen` to its end at once, as `$fsDrive` does
// with its steps. Every step of the checks is synchronous (item 2 of
// jsgen-runtime-fs.js); a host request would need a callback, and throws.
function $cleanupDrive(gen) {
  const below = new $FsFrames();
  let depth = 0;
  let input = undefined;
  for (;;) {
    const r = $apply($genNext, gen, [input]);
    input = undefined;
    if (r.done) {
      if (depth === 0) return r.value;
      depth -= 1;
      gen = below[depth];
      below[depth] = undefined;
      input = r.value;
      continue;
    }
    if (typeof r.value === "function") throw new $ErrorCtor("internal error: a cleanup made a host request");
    below[depth] = gen;
    depth += 1;
    gen = r.value;
  }
}

// The stop at exit: SIGTERM to the child, or to the group a `detach:`
// child leads (node's `detached` starts a session, whose id is the
// child's pid), only while node has not reaped it, so a reused pid never
// gets it. Node drops a child's `_handle` when it reaps it, even after an
// abort stopped `$procOnExit`. The failure's text, or null; a child gone
// meanwhile (ESRCH) is no failure. L3.5's node gap: no SIGKILL follows.
function $cleanupStopNow(p) {
  if (p.pDone !== 0 || p.pPid <= 0) return null;
  const handle = $ownValue(p.pChild, "_handle");
  if (handle === null || typeof handle !== "object") return null;
  const target = p.pDetached ? -p.pPid : p.pPid;
  if (typeof $processRawKill === "function") {
    let err;
    try {
      err = $apply($processRawKill, $process, [target, 15]);
    } catch (e) {
      err = undefined;
    }
    if (err === 0 || err === -$cleanupEsrch) return null;
    if (typeof err === "number") {
      const text = err === -$cleanupEperm ? "I/O failed: operation not permitted (EPERM)" : $msgProcFailed;
      return "stop " + p.pPid + ": " + text;
    }
  }
  try {
    $apply($processKillFn, $process, [target, 15]);
  } catch (e) {
    return $errorCode(e) === "ESRCH" ? null : "stop " + p.pPid + ": " + $ioErrorOf(e).message;
  }
  return null;
}
