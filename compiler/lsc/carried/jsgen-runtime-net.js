
// ---------------------------------------------------------------------
// The `net` and `listen` capabilities and their narrowings `net.only`,
// `net.onlyPath` and `listen.onlyPath` (J2 slice C3; docs/j1-js-backend.md,
// "J2 slice C3"). Only a program build contains this file, after
// jsgen-runtime-fs.js. Native's API is TCP and Unix sockets
// (docs/m8-processes-sockets.md): `net.connect(host, port)`,
// `net.unix(path)`, `listen.tcp(port)`, `listen.unix(path)`,
// `Listener.accept()` and `close()`. Native has no HTTP client, so this
// file has no `fetch` and no undici dispatcher.
//
// 1. Authority. `main`'s `net` and `listen` are two roots (`$capNet`,
//    `$capListen`, granted by `$grantRoots`). A narrowing is a new frozen,
//    null-prototype handle with no own property, stamped with its parent,
//    its text and its port (`$NetStamp`). Each operation walks the chain to
//    its root (`$netChain`), and anything else throws, which takes the abort
//    path.
// 2. The checks are native's (`io_allowed`, `io_tcp_allowed`,
//    `io_unix_callback` and `io_tcp_resolve` in src/runtime-io.c), in its
//    order and with its messages: every narrowing in the chain must hold
//    exactly the same text and port as the request, so `net.only(h, p)`
//    allows TCP to the string `h` and port `p` only, `net.onlyPath(path)`
//    and `listen.onlyPath(path)` allow that Unix socket path only, and a
//    narrowing's port outside 0..65535 is -2, which matches no valid port.
//    The host is compared as the program wrote it, byte for byte, before any
//    resolution, as native compares it.
// 3. DNS rebinding. Under a `net.only`
//    whose host is not an IP literal, the runtime resolves the name itself,
//    with the captured `dns.lookup` (libc's `getaddrinfo`, as native), and
//    refuses the connection if any address it got is loopback, private,
//    link-local, unspecified, multicast or reserved (`$netForbidden`). It
//    then connects to those literal addresses, in order, as native tries
//    each `getaddrinfo` result, so no second answer is ever asked for. A
//    grant that is an IP literal (node's `net.isIP`) reaches exactly that
//    address. The root `net` has no such check, as on native.
// 4. Streams. A connected or accepted socket is a `Stream` (the C1 handle,
//    with `sSock` set). The runtime keeps each socket paused and resumes it
//    only while a read waits, so a read returns at most `max` bytes of what
//    has arrived and the rest waits for the next read, as native reads the
//    descriptor. Every socket is half-open (`allowHalfOpen`), so the peer's
//    end of output does not end this side's writes, as on native.
// 5. Waiting. Each operation is callback-driven (the C2 driver `$fsRun`, or a
//    read, accept or write callback), never a promise. A pending operation
//    counts as a host operation that needs the event loop.
// 6. The end of `main`. Native's process exits when `main` returns and
//    closes every descriptor. Here each open socket and server is unref'd
//    then (`$netRelease`), so node's event loop does not wait for them. A
//    name lookup that a timed connect gave up on cannot be unref'd, and
//    node's exit would wait for it: `$netEndNow` ends the process without
//    that wait (S1-12, the maintainers' ruling 3).
// ---------------------------------------------------------------------

import {
  connect as $netConnectImport,
  createServer as $netCreateServerImport,
  isIP as $netIsIPImport,
  Socket as $SocketImport,
  Server as $ServerImport,
} from "node:net";
import { lookup as $dnsLookupImport } from "node:dns";
import { accessSync as $netAccessSyncImport } from "node:fs";
import { Buffer as $BufferImport } from "node:buffer";
import { networkInterfaces as $peerInterfacesImport } from "node:os";
// `net`'s `listen` loads `node:cluster` the first time it runs, and that
// module's load reads `process.env`: loaded here, at load, with the rest.
import "node:cluster";

const $netConnect = $netConnectImport;
const $netCreateServer = $netCreateServerImport;
const $netIsIP = $netIsIPImport;
const $dnsLookup = $dnsLookupImport;
const $peerInterfaces = $peerInterfacesImport;
const $peerIndexOf = String.prototype.indexOf;
const $socketProto = $SocketImport.prototype;
const $socketOn = $socketProto.on;
const $socketWrite = $socketProto.write;
const $socketDestroy = $socketProto.destroy;
const $socketEnd = $socketProto.end;
const $socketPause = $socketProto.pause;
const $socketResume = $socketProto.resume;
const $socketUnref = $socketProto.unref;
// A socket's numeric peer address. Capture the getters before host code can
// replace them, as for the stream and process getters in the core runtime.
const $socketRemoteAddress = $findGetter($socketProto, "remoteAddress");
const $socketRemotePort = $findGetter($socketProto, "remotePort");
const $socketDestroyed = $findGetter($socketProto, "destroyed");
// `resetAndDestroy` (node 16.17 and 18.3) closes with a TCP reset, as a full
// native backlog refuses a connection.
const $socketResetAndDestroy = $socketProto.resetAndDestroy;
const $serverProto = $ServerImport.prototype;
const $serverOn = $serverProto.on;
const $serverListen = $serverProto.listen;
const $serverClose = $serverProto.close;
const $serverAddress = $serverProto.address;
const $serverUnref = $serverProto.unref;
// A socket write takes a node `Buffer`: a plain `Uint8Array` would make node
// read its `buffer` getter from `%TypedArray%.prototype` on each write.
const $Buffer = $BufferImport;
const $bufferAlloc = $BufferImport.alloc;
// Node's exit (`FreeEnvironment`) closes every handle still open, and libuv
// then removes each Unix server's path, whatever file it names by then.
// Native releases each open listener when `main` returns, and removes its
// path only while the path still names that socket. So once a Unix listener
// exists, the process's `exit` event applies native's rule itself
// (`$listenUnlinkOpen`), then ends the process through `process.reallyExit`,
// the step `process.exit` ends with, before that cleanup runs
// (`$listenExitHook`).
const $processReallyExit = process.reallyExit;
let $listenExitHooked = false;
// S1-12, ruling 3 (`$netEndNow`): what ends the process while a timed
// connect's given-up lookups run. `execve` is node 22.15's and 23.11's
// (`lsc run` needs 22.18 or 24.2 already); `_getActiveHandles` names the
// handles that `getActiveResourcesInfo` only counts.
const $processExecve = process.execve;
const $processEmit = process.emit;
const $activeResources = process.getActiveResourcesInfo;
const $activeHandles = process._getActiveHandles;
const $exitCodeGetter = $findGetter(process, "exitCode");
const $timerUnref = $netTimerUnref();
const $netAccessSync = $netAccessSyncImport;
// The program `$netExecExit` runs, and `access`'s `X_OK`, 1 on every POSIX
// system node supports.
const $netShell = "/bin/sh";
const $netExecutable = 1;
// libuv's `uv_stream_set_blocking`, the method of each stream handle
// (`LibuvStreamWrap.prototype.setBlocking`), from standard output's own
// handle: a pipe's or a terminal's; a file has none, and its descriptor is
// never made non-blocking.
const $stdioSetBlocking = $protoValue($streamHandle($stdout), "setBlocking");

// A host stream's libuv handle (`_handle`: a getter on node 24's
// `net.Socket.prototype`, an own field on older nodes), or undefined.
function $streamHandle(stream) {
  for (let p = stream; p !== null && typeof p === "object"; p = $ObjectGetPrototypeOf(p)) {
    const d = $getOwnPropertyDescriptor(p, "_handle");
    if (d === undefined) continue;
    if ($hasOwn(d, "value")) return d.value;
    return typeof d.get === "function" ? $apply(d.get, stream, []) : undefined;
  }
  return undefined;
}

// The data property `name` of `o` or of its prototypes, read without a
// getter, or undefined.
function $protoValue(o, name) {
  for (let p = o; p !== null && typeof p === "object"; p = $ObjectGetPrototypeOf(p)) {
    const d = $getOwnPropertyDescriptor(p, name);
    if (d !== undefined) return $hasOwn(d, "value") ? d.value : undefined;
  }
  return undefined;
}

// `Timeout.prototype.unref`, from a timer cleared at once: node exports no
// `Timeout`.
function $netTimerUnref() {
  const t = $setTimeout(() => {}, 0);
  $clearTimeout(t);
  return $ObjectGetPrototypeOf(t).unref;
}
// `sizeof(sun_path)`: on node a Unix socket path must be shorter; native
// macOS has the same limit, while native Linux resolves longer paths
// through a directory fd.
const $sunPathMax = process.platform === "linux" ? 108 : 104;

const $msgNetFailed = "I/O failed";
const $msgSymlink = "the socket path is a symbolic link";

// An own data property of a host object, read without a getter.
function $ownValue(o, name) {
  if (o === null || typeof o !== "object") return undefined;
  const d = $getOwnPropertyDescriptor(o, name);
  return d !== undefined && $hasOwn(d, "value") ? d.value : undefined;
}

// The names node reads from its own copy of an options object. `Socket`
// (for `net.connect`) and `Server` (for `net.createServer`) copy theirs
// with `{ ...options }` into an ordinary object, so a name this runtime
// left out would be read through `Object.prototype` (a
// function on `Object.prototype.write` received every byte a socket
// wrote). Each is made an own key first, undefined unless set; the copy
// then has it too. From node v22.23.3's and v26.4.0's net.js and stream
// constructors; `typeOfService` is v26's.
const $sockCopiedNames = $ObjectFreeze([
  "allowHalfOpen",
  "autoDestroy",
  "blockList",
  "captureRejections",
  "construct",
  "decodeStrings",
  "defaultEncoding",
  "destroy",
  "emitClose",
  "encoding",
  "fd",
  "final",
  "handle",
  "highWaterMark",
  "keepAlive",
  "keepAliveInitialDelay",
  "manualStart",
  "noDelay",
  "objectMode",
  "onread",
  "pauseOnCreate",
  "read",
  "readable",
  "readableHighWaterMark",
  "readableObjectMode",
  "signal",
  "typeOfService",
  "writable",
  "writableHighWaterMark",
  "writableObjectMode",
  "write",
  "writev",
]);
const $serverCopiedNames = $ObjectFreeze([
  "allowHalfOpen",
  "blockList",
  "highWaterMark",
  "keepAlive",
  "keepAliveInitialDelay",
  "noDelay",
  "pauseOnConnect",
]);

// `options`, a null-prototype object, with each of `names` an own key.
function $ownEvery(options, names) {
  for (let i = 0; i < names.length; i++) {
    const name = names[i];
    if (!$hasOwn(options, name)) options[name] = undefined;
  }
  return options;
}

// ---------------------------------------------------------------------
// Roots and narrowings.
// ---------------------------------------------------------------------

let $capNet = null;
let $capListen = null;

// Called by `$grantRoots` for `net` and `listen`.
function $grantNet(name) {
  if (name === "net" && $capNet === null) $capNet = $capMake("net");
  if (name === "listen" && $capListen === null) $capListen = $capMake("listen");
}

// `main`'s roots, for the entry's call of `main`.
function $netRoot() {
  $grant($capNet, "net");
  return $capNet;
}

function $listenRoot() {
  $grant($capListen, "listen");
  return $capListen;
}

class $NetStamp extends $Stamp {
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

function $NetOnly(parent, root, text, port) {
  this.nParent = parent;
  this.nRoot = root;
  this.nText = text;
  this.nPort = port;
}
$NetOnly.prototype = $NoProto;

// L7.4: the number of a `Port`, the built-in struct that `net.connect`,
// `listen.tcp` and `net.only` take, as a `bigint` in 0..65535 (every
// struct's `int` field is one).
function $portNumber(port) {
  return port.number;
}

// A narrowing's port, as native's `with_capabilities`: 0 to 65535, or -2,
// which no request's port equals once its range is checked.
function $netGrantPort(port) {
  const p = typeof port === "bigint" ? port : typeof port === "number" ? $BigInt(port) : -2n;
  return p >= 0n && p <= 65535n ? p : -2n;
}

function $netNarrow(parent, root, text, port) {
  $netChain(parent, root);
  if (typeof text !== "string") throw new $ErrorCtor("internal error: a narrowing's text is not a string");
  return $handle($NetStamp, new $NetOnly(parent, root, text, port));
}

// `f[net.only(host, port)](...)`.
function $netOnly(parent, host, port) {
  return $netNarrow(parent, "net", host, $netGrantPort($portNumber(port)));
}

// `f[net.onlyPath(path)](...)`: a Unix path, which native marks port -1.
function $netOnlyPath(parent, path) {
  return $netNarrow(parent, "net", path, -1n);
}

// `f[listen.onlyPath(path)](...)`.
function $listenOnlyPath(parent, path) {
  return $netNarrow(parent, "listen", path, -1n);
}

// The narrowings of `c`'s chain, innermost first. `c` must be a chain that
// ends at `main`'s root named `root` (the checker guarantees it; this is
// defense in depth).
function $netChain(c, root) {
  const out = new $Array(0);
  let n = 0;
  for (;;) {
    if ($NetStamp.is(c)) {
      const s = $NetStamp.state(c);
      if (s.nRoot !== root) throw new $ErrorCtor("internal error: not a `" + root + "` narrowing");
      $listSet(out, n, s);
      n += 1;
      c = s.nParent;
      continue;
    }
    $grant(c, root);
    if (c !== (root === "net" ? $capNet : $capListen)) throw new $ErrorCtor("internal error: not the `" + root + "` root");
    break;
  }
  return out;
}

// Native's `io_allowed`: every narrowing holds exactly this text and port.
function $netAllowed(chain, text, port) {
  const n = chain.length;
  for (let i = 0; i < n; i++) {
    const s = chain[i];
    if (s.nPort !== port || s.nText !== text) return false;
  }
  return true;
}

// ---------------------------------------------------------------------
// Addresses (design item 3).
// ---------------------------------------------------------------------

// The four numbers of a dotted-decimal IPv4 address, or `null`.
function $ipv4Parts(s, from, to) {
  const parts = new $Array(4);
  let count = 0;
  let v = -1;
  for (let i = from; i <= to; i++) {
    const c = i === to ? 46 : $codePointAt(s, i);
    if (c === 46) {
      if (v < 0 || count === 4) return null;
      $listSet(parts, count, v);
      count += 1;
      v = -1;
    } else if (c >= 48 && c <= 57) {
      v = (v < 0 ? 0 : v * 10) + (c - 48);
      if (v > 255) return null;
    } else return null;
  }
  return count === 4 ? parts : null;
}

function $ipv4Forbidden(a, b, c) {
  return (
    a === 0 ||
    a === 10 ||
    a === 127 ||
    (a === 100 && (b & 0xc0) === 64) ||
    (a === 169 && b === 254) ||
    (a === 172 && (b & 0xf0) === 16) ||
    (a === 192 && b === 168) ||
    (a === 192 && b === 0 && (c === 0 || c === 2)) ||
    (a === 198 && b === 51 && c === 100) ||
    (a === 203 && b === 0 && c === 113) ||
    (a === 198 && (b & 0xfe) === 18) ||
    a >= 224
  );
}

function $hexDigit(c) {
  if (c >= 48 && c <= 57) return c - 48;
  if (c >= 97 && c <= 102) return c - 87;
  if (c >= 65 && c <= 70) return c - 55;
  return -1;
}

// The eight 16-bit groups of an IPv6 address as node prints it (with `::`,
// an optional dotted IPv4 tail, and an optional `%zone`), or `null`.
function $ipv6Groups(s) {
  let end = s.length;
  for (let i = 0; i < end; i++) {
    if ($codePointAt(s, i) === 37) {
      end = i;
      break;
    }
  }
  const head = new $Array(0);
  const tail = new $Array(0);
  let nh = 0;
  let nt = 0;
  let gap = false;
  let i = 0;
  if (end >= 2 && $codePointAt(s, 0) === 58 && $codePointAt(s, 1) === 58) {
    gap = true;
    i = 2;
  }
  while (i < end) {
    let j = i;
    let v = 0;
    let digits = 0;
    while (j < end) {
      const d = $hexDigit($codePointAt(s, j));
      if (d < 0) break;
      v = v * 16 + d;
      digits += 1;
      j += 1;
    }
    if (j < end && $codePointAt(s, j) === 46) {
      // A dotted IPv4 tail: the last 32 bits.
      const p = $ipv4Parts(s, i, end);
      if (p === null) return null;
      const hi = p[0] * 256 + p[1];
      const lo = p[2] * 256 + p[3];
      if (gap) {
        $listSet(tail, nt, hi);
        $listSet(tail, nt + 1, lo);
        nt += 2;
      } else {
        $listSet(head, nh, hi);
        $listSet(head, nh + 1, lo);
        nh += 2;
      }
      i = end;
      break;
    }
    if (digits === 0 || digits > 4) return null;
    if (gap) {
      $listSet(tail, nt, v);
      nt += 1;
    } else {
      $listSet(head, nh, v);
      nh += 1;
    }
    if (j === end) {
      i = end;
      break;
    }
    if ($codePointAt(s, j) !== 58) return null;
    if (j + 1 < end && $codePointAt(s, j + 1) === 58) {
      if (gap) return null;
      gap = true;
      i = j + 2;
    } else {
      if (j + 1 === end) return null;
      i = j + 1;
    }
  }
  const total = nh + nt;
  if (total > 8 || (!gap && total !== 8) || (gap && total === 8)) return null;
  const g = new $Array(8);
  for (let k = 0; k < 8; k++) $listSet(g, k, 0);
  for (let k = 0; k < nh; k++) $listSet(g, k, head[k]);
  for (let k = 0; k < nt; k++) $listSet(g, 8 - nt + k, tail[k]);
  return g;
}

// Whether a name grant must refuse `address`: loopback, private, shared
// (100.64/10), link-local, unspecified, benchmark, documentation, multicast
// or reserved IPv4 space, and in IPv6 the unspecified and loopback
// addresses, unique local (fc00::/7), link-local and site-local, multicast,
// documentation (2001:db8::/32), Teredo (2001::/32), local-use NAT64
// (64:ff9b:1::/48), and any IPv4 address carried inside (mapped,
// translated, compatible, NAT64 64:ff9b::/96, 6to4). An
// address that does not parse is refused too.
function $netForbidden(address, family) {
  if (typeof address !== "string") return true;
  if (family === 4) {
    const p = $ipv4Parts(address, 0, address.length);
    return p === null || $ipv4Forbidden(p[0], p[1], p[2]);
  }
  const g = $ipv6Groups(address);
  if (g === null) return true;
  const v4 = (hi, lo) => $ipv4Forbidden(hi >> 8, hi & 255, lo >> 8);
  if (g[0] === 0 && g[1] === 0 && g[2] === 0 && g[3] === 0 && g[4] === 0) {
    if (g[5] === 0xffff || g[5] === 0) {
      if (g[5] === 0 && g[6] === 0) return true; // `::` and `::1`
      return v4(g[6], g[7]);
    }
  }
  // IPv4-translated (`::ffff:0:a.b.c.d`).
  if (g[0] === 0 && g[1] === 0 && g[2] === 0 && g[3] === 0 && g[4] === 0xffff && g[5] === 0) return v4(g[6], g[7]);
  if (g[0] === 0x64 && g[1] === 0xff9b && g[2] === 0 && g[3] === 0 && g[4] === 0 && g[5] === 0) return v4(g[6], g[7]);
  // Local-use NAT64 (64:ff9b:1::/48) places the IPv4 address by a prefix
  // length the address does not carry, Teredo (2001::/32) carries two, and
  // 2001:db8::/32 is for documentation: each is refused whole.
  if (g[0] === 0x64 && g[1] === 0xff9b && g[2] === 1) return true;
  if (g[0] === 0x2001 && (g[1] === 0 || g[1] === 0xdb8)) return true;
  if (g[0] === 0x2002) return v4(g[1], g[2]);
  if ((g[0] & 0xfe00) === 0xfc00) return true;
  if ((g[0] & 0xffc0) === 0xfe80 || (g[0] & 0xffc0) === 0xfec0) return true;
  if ((g[0] & 0xff00) === 0xff00) return true;
  return false;
}

// A Unix path longer than `sun_path` takes fails
// with its length in bytes and the limit, the longest path with its NUL, of
// kind `invalid`, as native's `unixPathTooLong` (runtime/streams.lsc) and
// `io_unix_too_long` (src/runtime-io.c) do; or null when it fits.
function $netUnixTooLong(path) {
  const n = $byteLength($teEncode(path));
  if (n < $sunPathMax) return null;
  const hint = $sunPathMax === 104 ? "; try a shorter TMPDIR" : "";
  return $ioErrorText("unix socket path is " + n + " bytes; the limit is " + ($sunPathMax - 1) + hint, "invalid");
}

// Native's `io_cstr` for a host (4,096 bytes) or a Unix path (`sun_path`):
// not empty, no NUL, and shorter than `capacity` in UTF-8.
function $netTextOk(s, capacity) {
  const n = s.length;
  if (n === 0) return false;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) === 0) return false;
  return $byteLength($teEncode(s)) < capacity;
}

// Node's own resolver is never used: every host the runtime connects to is
// already an IP literal, which node does not look up. Defense in depth.
function $netNoLookup(hostname, options, callback) {
  callback($ObjectFreeze({ __proto__: null, code: "ENOTFOUND" }), undefined, undefined);
}

// ---------------------------------------------------------------------
// Open handles, unref'd when `main` ends (design item 6).
// ---------------------------------------------------------------------

function $NetOpen(kind, handle) {
  this.nKind = kind;
  this.nHandle = handle;
  this.nPrev = null;
  this.nNext = null;
}
$NetOpen.prototype = $NoProto;

let $netOpenHead = null;

function $netTrack(kind, handle) {
  const r = new $NetOpen(kind, handle);
  r.nNext = $netOpenHead;
  if ($netOpenHead !== null) $netOpenHead.nPrev = r;
  $netOpenHead = r;
  return r;
}

function $netUntrack(r) {
  if (r === null) return;
  if (r.nPrev !== null) r.nPrev.nNext = r.nNext;
  else if ($netOpenHead === r) $netOpenHead = r.nNext;
  if (r.nNext !== null) r.nNext.nPrev = r.nPrev;
  r.nPrev = null;
  r.nNext = null;
}

// Set once `main` has returned: a socket opened after that (an accept
// callback that was already queued) is unref'd at once, since native's
// process has exited by then.
let $netReleased = false;

function $netRelease() {
  $netReleased = true;
  let r = $netOpenHead;
  while (r !== null) {
    try {
      if (r.nKind === 0) $apply($socketUnref, r.nHandle, []);
      else $apply($serverUnref, r.nKind === 1 ? r.nHandle : r.nHandle.lServer, []);
    } catch (e) {
      // Already closed.
    }
    r = r.nNext;
  }
}

// ---------------------------------------------------------------------
// Sockets as `Stream`s (design item 4).
// ---------------------------------------------------------------------

// A socket's state, on the C1 `Stream` state's `sSock`: the chunk that
// arrived and the offset read so far, whether the peer ended or the socket
// failed, and the reads waiting, in order.
function $SockState(sock) {
  this.nSock = sock;
  this.nChunk = null;
  this.nAt = 0;
  this.nEnded = false;
  // Node may retain cached remoteAddress/remotePort after close. They must
  // never turn a released socket into a successful peerAddress() result.
  this.nClosed = false;
  this.nFailed = false;
  // The host error that failed it, for its message, or null.
  this.nError = null;
  this.nFlowing = false;
  this.nReadHead = null;
  this.nReadTail = null;
  this.nOpen = null;
  // A child process's pipe (J2 slice C4) reads or writes only, as native's
  // pipe end; a socket does both.
  this.nCanRead = true;
  this.nCanWrite = true;
  // A child's pipe, which only reads or only writes (`$procPipe`): the
  // other direction is EBADF, as native's read(2) or write(2) of that end.
  this.nOneWay = false;
}
$SockState.prototype = $NoProto;

function $SockRead(task, max) {
  this.task = task;
  this.nMax = max;
  this.nNext = null;
  // Its `timeout_ms:` timer, or null.
  this.nTimer = null;
}
$SockRead.prototype = $NoProto;

// Wakes each task in `ts`, then runs the slice once, from this callback.
function $netWakeAll(ts, n) {
  if ($dead) return;
  const inside = $inSlice;
  $inSlice = true;
  for (let i = 0; i < n; i++) $enqueue(ts[i]);
  $inSlice = inside;
  if (!inside && n > 0) $slice();
}

// Up to `max` bytes of the current chunk.
function $sockTake(k, max) {
  const chunk = k.nChunk;
  const len = $byteLength(chunk);
  const n = len - k.nAt < max ? len - k.nAt : max;
  const buf = $bytesBuffer(n, n);
  const to = buf.u8;
  for (let i = 0; i < n; i++) to[i] = chunk[k.nAt + i];
  k.nAt += n;
  if (k.nAt >= len) {
    k.nChunk = null;
    k.nAt = 0;
  }
  return $bytesMake(buf, n);
}

// The unread rest of the current chunk, then `chunk`, in a new array. The
// runtime resumes a socket only while a read waits, but node may resume one
// itself: after a child process exits, node's `flushStdio` resumes its
// pipes. No byte that arrived is dropped.
function $sockJoin(k, chunk) {
  const old = k.nChunk;
  const rest = $byteLength(old) - k.nAt;
  const more = $byteLength(chunk);
  const out = new $Uint8ArrayCtor(rest + more);
  for (let i = 0; i < rest; i++) out[i] = old[k.nAt + i];
  for (let i = 0; i < more; i++) out[rest + i] = chunk[i];
  return out;
}

// Gives the waiting reads what has come, in order, and resumes the socket
// while one still waits.
function $sockServe(st) {
  const k = st.sSock;
  const woken = new $Array(0);
  let n = 0;
  while (k.nReadHead !== null) {
    const r = k.nReadHead;
    let v;
    if (st.sClosed) v = $ioError();
    else if (k.nFailed) v = $ioErrorOf(k.nError);
    else if (k.nChunk !== null) v = $sockTake(k, r.nMax);
    else if (k.nEnded) v = null;
    else break;
    k.nReadHead = r.nNext;
    if (k.nReadHead === null) k.nReadTail = null;
    r.nNext = null;
    $timeoutStop(r.nTimer);
    $hostEnd(r.task, true);
    r.task.input = v;
    $listSet(woken, n, r.task);
    n += 1;
  }
  if (k.nReadHead !== null && !k.nFlowing && !st.sClosed) {
    k.nFlowing = true;
    try {
      $apply($socketResume, k.nSock, []);
    } catch (e) {
      k.nFailed = true;
      k.nFlowing = false;
      $sockServe(st);
    }
  }
  $netWakeAll(woken, n);
}

// Closes `sock` with a reset, or plainly where node has no reset.
function $sockReset(sock) {
  if (typeof $socketResetAndDestroy === "function") $apply($socketResetAndDestroy, sock, []);
  else $apply($socketDestroy, sock, []);
}

// A connected socket as a `Stream`.
function $sockStream(sock) {
  const st = new $StreamState(-1);
  const k = new $SockState(sock);
  st.sSock = k;
  k.nOpen = $netTrack(0, sock);
  if ($netReleased) $apply($socketUnref, sock, []);
  $apply($socketPause, sock, []);
  $apply($socketOn, sock, [
    "data",
    (chunk) => {
      if ($dead) return;
      try {
        $apply($socketPause, sock, []);
      } catch (e) {
        // A socket that cannot pause is failing; its `error` follows.
      }
      k.nFlowing = false;
      if (st.sClosed) return;
      k.nChunk = k.nChunk === null ? chunk : $sockJoin(k, chunk);
      k.nAt = 0;
      $sockServe(st);
    },
  ]);
  $apply($socketOn, sock, [
    "end",
    () => {
      if ($dead) return;
      k.nEnded = true;
      $sockServe(st);
    },
  ]);
  $apply($socketOn, sock, [
    "error",
    (err) => {
      if ($dead) return;
      if (!k.nFailed) k.nError = err;
      k.nFailed = true;
      $sockServe(st);
    },
  ]);
  $apply($socketOn, sock, [
    "close",
    () => {
      k.nClosed = true;
      $netUntrack(k.nOpen);
      k.nOpen = null;
      if ($dead) return;
      if (!k.nEnded) k.nFailed = true;
      $sockServe(st);
    },
  ]);
  return $handle($StreamStamp, st);
}

// libuv can spell a link-local zone as an interface name on Unix. Our
// public representation uses a numeric scope ID on every backend. The
// captured OS operation reads local interface metadata, not DNS, and does
// not wait for the event loop. If an interface vanished, do not invent an ID.
function $peerAddressIp(ip) {
  const percent = $apply($peerIndexOf, ip, ["%"]);
  if (percent < 0) return ip;
  const address = $cut(ip, 0, percent);
  const zone = $cut(ip, percent + 1, ip.length);
  const head = $cut(address, 0, 3);
  if (head !== "fe8" && head !== "fe9" && head !== "fea" && head !== "feb") return address;
  let number = 0;
  let numeric = zone.length > 0;
  for (let i = 0; i < zone.length; i++) {
    const c = zone[i];
    if (c < "0" || c > "9") { numeric = false; break; }
    number = number * 10 + (c - "0");
    if (number > 4294967295) { numeric = false; break; }
  }
  if (numeric) return number === 0 ? address : address + "%" + number;
  const interfaces = $peerInterfaces();
  const names = $ObjectKeys(interfaces);
  for (let i = 0; i < names.length; i++) {
    if (names[i] !== zone) continue;
    const entries = interfaces[names[i]];
    if (entries === undefined) break;
    for (let j = 0; j < entries.length; j++) {
      const entry = entries[j];
      const scope = entry.scopeid;
      if (entry.family === "IPv6" && typeof scope === "number" && scope > 0 && scope <= 4294967295 && scope % 1 === 0) {
        return address + "%" + scope;
      }
    }
  }
  return null;
}

// `s.peerAddress()`: TCP's numeric peer, without waiting or name lookup.
// A Unix socket or a child's one-way pipe has no TCP peer. Unlike peer(),
// which means Unix credentials and stays native-only, this works on node.
function $streamPeerAddress(h) {
  const s = $streamOf(h);
  if (s.sClosed || $stdioClosed(s.sFd)) return $ioErrorMake("the stream is closed", "closed");
  const k = s.sSock;
  if (k === null || k.nOneWay) return $ioErrorMake("the stream has no TCP peer address", "unsupported");
  if (k.nClosed) return $ioErrorMake("the stream is closed", "closed");
  try {
    // destroy() precedes the asynchronous close event; cached peer fields
    // are already stale during that interval too.
    if ($apply($socketDestroyed, k.nSock, []) === true) return $ioErrorMake("the stream is closed", "closed");
    const ip = $apply($socketRemoteAddress, k.nSock, []);
    const port = $apply($socketRemotePort, k.nSock, []);
    if (typeof ip !== "string" || typeof port !== "number") {
      return $ioErrorMake("the stream has no TCP peer address", "unsupported");
    }
    if (port < 0 || port > 65535 || port % 1 !== 0) return $ioError();
    const numericIp = $peerAddressIp(ip);
    if (numericIp === null) return $ioError();
    return $builtinFields("TcpPeer", ["ip", "port"], [
      numericIp,
      $builtinFields("Port", ["number"], [$BigInt(port)]),
    ]);
  } catch (e) {
    return $ioErrorOf(e);
  }
}

// `s.read(max: n)` on a socket, `n` already 1 to 65,536, and `deadline`
// that of `timeout_ms:`, or null.
function $sockRead(t, st, n, deadline) {
  const k = st.sSock;
  if (!k.nCanRead) {
    // A child's stdin pipe, which only writes: native's read(2) of that end
    // is EBADF, as native names it.
    t.input = k.nOneWay ? $ioFailure($fsNamedFailure("EBADF")) : $ioError();
    return $YIELD;
  }
  if (k.nChunk !== null) {
    t.input = $sockTake(k, n);
    return $YIELD;
  }
  if (k.nFailed) {
    t.input = $ioErrorOf(k.nError);
    return $YIELD;
  }
  if (k.nEnded) {
    t.input = null;
    return $YIELD;
  }
  const r = new $SockRead(t, n);
  // Armed before the resume, so that any serve of the read stops it.
  if (deadline !== null) r.nTimer = $timeoutArm(deadline, () => $sockTimedOut(st, r));
  if (k.nReadTail === null) k.nReadHead = r;
  else k.nReadTail.nNext = r;
  k.nReadTail = r;
  $hostStart(t, true);
  if (!k.nFlowing) {
    k.nFlowing = true;
    try {
      $apply($socketResume, k.nSock, []);
    } catch (e) {
      k.nFlowing = false;
      k.nFailed = true;
      k.nReadHead = null;
      k.nReadTail = null;
      $timeoutStop(r.nTimer);
      $hostEnd(t, true);
      t.input = $ioError();
      return $YIELD;
    }
  }
  // S1-13: a stop ends the read as its deadline would.
  t.onCancel = $sockReadCancel;
  t.cancelOn = st;
  return $PARK;
}

function $sockReadCancel(t, st) {
  for (let r = st.sSock.nReadHead; r !== null; r = r.nNext) {
    if (r.task !== t) continue;
    $timeoutStop(r.nTimer);
    $sockTimedOut(st, r);
    return;
  }
}

// A socket read's `timeout_ms:` ran out: it leaves the queue
// with "timed out", and once no read waits the socket pauses, so bytes
// that come later wait for the next read, as native leaves them in the
// descriptor.
function $sockTimedOut(st, r) {
  r.nTimer = null;
  const k = st.sSock;
  let before = null;
  let q = k.nReadHead;
  while (q !== null && q !== r) {
    before = q;
    q = q.nNext;
  }
  if (q === null) return;
  if (before === null) k.nReadHead = r.nNext;
  else before.nNext = r.nNext;
  if (k.nReadTail === r) k.nReadTail = before;
  r.nNext = null;
  if (k.nReadHead === null && k.nFlowing) {
    k.nFlowing = false;
    try {
      $apply($socketPause, k.nSock, []);
    } catch (e) {
      // A socket that cannot pause is failing; its `error` follows.
    }
  }
  $hostEnd(r.task, true);
  r.task.input = $ioTimedOut();
  $hostWake(r.task);
}

// A write to a pipe or socket whose other end is gone: native's write(2)
// fails with EPIPE, "I/O failed: broken pipe (EPIPE)", of kind "closed".
// Node destroys such a stream (a child's standard input once the child
// exits, a socket after its `error`) and gives a later write
// `ERR_STREAM_DESTROYED`, which names no error number (S1-01). A write
// after the stream ended (`ERR_STREAM_WRITE_AFTER_END`) or on a socket
// node has closed (`ERR_SOCKET_CLOSED`) is the same broken pipe, and so
// is a write on a socket that closed with no error: each is a
// `ClosedError` there, as native's EPIPE is, not a bare `IoError`.
const $sockBrokenPipe = $ObjectFreeze({ __proto__: null, code: "EPIPE" });

const $sockClosedCodes = $ObjectFreeze({
  __proto__: null,
  ERR_STREAM_DESTROYED: true,
  ERR_STREAM_WRITE_AFTER_END: true,
  ERR_SOCKET_CLOSED: true,
});

function $sockWriteError(err) {
  const code = $errorCode(err);
  return typeof code === "string" && $sockClosedCodes[code] === true ? $sockBrokenPipe : err;
}

// The error a write on a failed socket gives: a broken pipe when the
// socket closed with no error, or with one of the closed-stream errors
// above; else the socket's own error, kept as it is, so a failure that
// is not a hang-up (EHOSTDOWN, say) is not mistaken for one.
function $sockFailedError(k) {
  return k.nError === null ? $sockBrokenPipe : $sockWriteError(k.nError);
}

// The error a write that was pending gives when its callback comes with
// `err`. Node destroys a socket on its first error (a peer's reset, a
// read's ETIMEDOUT, any other), and libuv then cancels each queued write
// with ECANCELED: that names no cause, so the cause is the socket's own
// error, as `$sockFailedError` reads it (node emits `error`, which records
// it in `k.nError`, before the cancelled writes' callbacks; the stream's
// `errored` covers the other order). A hang-up is a broken pipe and a
// timeout stays a timeout. ECANCELED with no error at all is a socket
// destroyed under the write with no cause: a broken pipe too. A write
// pending when the program itself closes the stream never comes here:
// `$sockWrite` gives it native's plain "I/O failed".
function $sockPendingError(k, err) {
  if ($errorCode(err) !== "ECANCELED") return $sockWriteError(err);
  if (k.nError !== null) return $sockWriteError(k.nError);
  const sock = k.nSock;
  const errored = sock !== null && typeof sock === "object" ? sock.errored : null;
  return errored === null || errored === undefined || errored === err ? $sockBrokenPipe : $sockWriteError(errored);
}

// `s.write(bytes)` on a socket: every byte, then `null`, or an `IoError`.
// The socket gets a copy of the bytes; the task waits for its callback.
// With `deadline` (that of `timeout_ms:`, or null), a write
// whose callback has not come by then gives `IoError("timed out")`. Node
// cannot take back the bytes it queued: the socket keeps the unsent rest
// and sends it, before any later write, if the peer reads again; closing
// the stream drops it. With `some` (`$streamWriteSome`), it gives the
// number of bytes, and a stop gives them all: node sends them, before any
// later write.
function $sockWrite(t, st, rec, deadline, some) {
  const k = st.sSock;
  if (k.nFailed || !k.nCanWrite) {
    // A child's stdout or stderr pipe, which only reads, is EBADF as
    // native's write(2) of that end.
    t.input = k.nFailed ? $ioErrorOf($sockFailedError(k)) : k.nOneWay ? $ioFailure($fsNamedFailure("EBADF")) : $ioError();
    return $YIELD;
  }
  const n = rec.len;
  const u8 = $apply($bufferAlloc, $Buffer, [n]);
  for (let i = 0; i < n; i++) u8[i] = rec.buf.u8[i];
  let once = false;
  let timer = null;
  const done = (err) => {
    if (once || $dead) return;
    once = true;
    $timeoutStop(timer);
    $hostEnd(t, true);
    // A write pending when the program closed the stream fails as native's
    // `closeLocked` fails it, and as a pending read does here: a plain
    // "I/O failed", not a hang-up of the peer.
    if (err === null || err === undefined) t.input = some ? $BigInt(n) : null;
    else if (st.sClosed) t.input = $ioError();
    else t.input = $ioErrorOf($sockPendingError(k, err));
    $hostWake(t);
  };
  $hostStart(t, true);
  // Armed before the write, so that any callback stops it.
  if (deadline !== null) {
    timer = $timeoutArm(deadline, () => {
      if (once) return;
      once = true;
      $hostEnd(t, true);
      t.input = $ioTimedOut();
      $hostWake(t);
    });
  }
  try {
    $apply($socketWrite, k.nSock, [u8, done]);
  } catch (e) {
    once = true;
    $timeoutStop(timer);
    $hostEnd(t, true);
    t.input = $ioError();
    return $YIELD;
  }
  // S1-13: a stop ends the write as its deadline would; node's write goes
  // on with no task.
  t.onCancel = (task) => {
    if (once) return;
    once = true;
    $timeoutStop(timer);
    $hostEnd(task, true);
    task.input = some ? $BigInt(n) : $ioTimedOut();
    $enqueue(task);
  };
  return $PARK;
}

// `now s.closeWrite()` on a socket (jsgen-runtime-caps.js,
// `$streamCloseWrite`): `socket.end()`, the half-close, after the writes
// node holds. `null`, or the error: a child's one-way pipe has no write
// half to close, and a failed socket gives its own error, as a write would.
function $sockCloseWrite(st) {
  const k = st.sSock;
  if (k.nOneWay) return $ioErrorMake("the stream has no write half to close: it is no socket", "closed");
  if (k.nFailed) return $ioErrorOf($sockFailedError(k));
  try {
    $apply($socketEnd, k.nSock, []);
  } catch (e) {
    return $ioErrorOf(e);
  }
  return null;
}

// `now s.close()` on a socket: native's `close`. Pending reads fail at
// once; a pending write's callback reports the failure.
function $sockClose(st) {
  const k = st.sSock;
  try {
    $apply($socketDestroy, k.nSock, []);
  } catch (e) {
    // Already destroyed.
  }
  $sockServe(st);
}

// Opens a socket with `options` and calls `cb(err, sock)` once, when it has
// connected or failed. Node destroys a socket that fails to connect.
// Returns the socket it opened, or `undefined` when none could be made.
function $sockOpen(options, cb) {
  let pending = true;
  let sock;
  try {
    sock = $apply($netConnect, null, [$ownEvery(options, $sockCopiedNames)]);
  } catch (e) {
    cb(e, undefined);
    return undefined;
  }
  $apply($socketPause, sock, []);
  $apply($socketOn, sock, [
    "error",
    (e) => {
      if (!pending) return;
      pending = false;
      cb(e === null || e === undefined ? $enoent : e, undefined);
    },
  ]);
  $apply($socketOn, sock, [
    "connect",
    () => {
      if (!pending) return;
      pending = false;
      cb(null, sock);
    },
  ]);
  return sock;
}

// ---------------------------------------------------------------------
// `net.connect` and `net.unix`.
// ---------------------------------------------------------------------

// `deadline`, on `$now`'s clock, is a timed connect's (S1-12), or
// undefined. Past it the call gives "timed out", as native's does: a
// deadline that has passed before the lookup, as 0 or less makes it, once
// the arguments are checked; a lookup that answers after it, whatever it
// found; and no other address is tried.
function* $netConnectOp(op, c, host, port, deadline) {
  const chain = $netChain(c, "net");
  const p = $big(port);
  if (!$netAllowed(chain, host, p)) return $ioSandbox();
  if (p < 0n || p > 65535n) return $ioErrorText($msgNetFailed);
  if (!$netTextOk(host, 4096)) return $ioErrorText($msgNetFailed);
  const named = chain.length > 0 && $netIsIP(host) === 0;
  if (deadline !== undefined && $now() >= deadline) return $ioTimedOut();
  // `fsLookup` is 1 while the lookup runs; a deadline that gives up on it
  // makes it 2 (`$netConnectTimedOut`), and its answer then only ends it
  // (`$netLookupEnded`).
  yield (cb) => {
    op.fsLookup = 1;
    $dnsLookup(host, { __proto__: null, all: true, family: 0, hints: 0, order: "verbatim" }, (err, list) => {
      if (op.fsLookup === 2) {
        op.fsLookup = 0;
        $netLookupEnded();
        return;
      }
      cb(err, list);
    });
  };
  op.fsLookup = 0;
  if (deadline !== undefined && $now() >= deadline) return $ioTimedOut();
  // A host that does not resolve: native's getaddrinfo failure (S1-01).
  if (op.fsErr !== null) return $ioErrorText($msgNetFailed, "hostNotFound");
  const list = op.fsVal;
  if (!$isArray(list)) return $ioErrorText($msgNetFailed, "hostNotFound");
  const n = list.length;
  if (n === 0) return $ioErrorText($msgNetFailed, "hostNotFound");
  const addresses = new $Array(n);
  const families = new $Array(n);
  for (let i = 0; i < n; i++) {
    const entry = list[i];
    const address = $ownValue(entry, "address");
    const family = $ownValue(entry, "family");
    if (typeof address !== "string" || (family !== 4 && family !== 6)) return $ioErrorText($msgNetFailed);
    if (named && $netForbidden(address, family)) return $ioSandbox();
    $listSet(addresses, i, address);
    $listSet(families, i, family);
  }
  const portNumber = $Number(p);
  // The last address's error names the failure, as on native.
  let last = null;
  for (let i = 0; i < n; i++) {
    const address = addresses[i];
    // The literal address: node connects to it without a lookup.
    if ($netIsIP(address) === 0) return $ioErrorText($msgNetFailed);
    if (deadline !== undefined && $now() >= deadline) return $ioTimedOut();
    // S1-12: the socket in progress, which a timed connect's deadline
    // destroys (`$netConnectTimedOut`).
    yield (cb) => {
      op.fsSock = $sockOpen(
        {
          __proto__: null,
          host: address,
          port: portNumber,
          family: families[i],
          allowHalfOpen: true,
          lookup: $netNoLookup,
        },
        cb,
      );
    };
    op.fsSock = null;
    if (op.fsErr === null) return $sockStream(op.fsVal);
    last = op.fsErr;
  }
  return $ioErrorOf(last);
}

// `deadline`, on `$now`'s clock, is a timed connect's, or
// undefined, as native's `lsc_unix_connect_timeout` takes it: past it the
// call gives "timed out"; a deadline that has passed once the narrowing
// and the path are checked, as 0 or less makes it, gives it before any
// socket opens. A full queue, which libuv's connect refuses at once with
// EAGAIN on Linux, fails a connect with no deadline as before; a timed one
// tries again every `$netUnixRetryMs` until the queue has room or the
// deadline (`$netConnectTimedOut`) ends it.
function* $netUnixOp(op, c, path, deadline) {
  const chain = $netChain(c, "net");
  if (!$netAllowed(chain, path, -1n)) return $ioSandbox();
  const tooLong = $netUnixTooLong(path);
  if (tooLong !== null) return tooLong;
  if (!$netTextOk(path, $sunPathMax)) return $ioErrorText($msgNetFailed);
  for (;;) {
    // A retry's timer can fire after the deadline, before the deadline's
    // own timer cuts the call: no connect starts past it.
    if (deadline !== undefined && $now() >= deadline) return $ioTimedOut();
    yield (cb) => {
      op.fsSock = $sockOpen({ __proto__: null, path: path, allowHalfOpen: true }, cb);
    };
    op.fsSock = null;
    if (op.fsErr === null) return $sockStream(op.fsVal);
    if (deadline === undefined || $errorCode(op.fsErr) !== "EAGAIN") return $ioErrorOf(op.fsErr);
    yield (cb) => {
      op.fsRetry = $timeoutArm($now() + $netUnixRetryMs, () => {
        op.fsRetry = null;
        cb(null, undefined);
      });
    };
  }
}

// How often a timed `net.unix` tries a full queue again: native's
// readiness thread's tick.
const $netUnixRetryMs = 10;

// ---------------------------------------------------------------------
// Listeners.
// ---------------------------------------------------------------------

class $ListenerStamp extends $Stamp {
  #l;
  constructor(o, l) {
    super(o);
    this.#l = l;
  }
  static state(h) {
    return h.#l;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #l in h;
  }
}

const $listenerOf = $ListenerStamp.state;
const $isListener = $ListenerStamp.is;

// A listener's state: its server, whether it is closed, the connections
// accepted and not yet taken, how many of those it holds at most
// (`$listenHeld`), the accepts waiting, and for a Unix socket its path and
// the device and inode of the socket file it made.
function $ListenState(server) {
  this.lServer = server;
  this.lClosed = false;
  this.lQueueHead = null;
  this.lQueueTail = null;
  this.lWaitHead = null;
  this.lWaitTail = null;
  this.lPath = null;
  this.lDev = 0n;
  this.lIno = 0n;
  this.lOpen = null;
  this.lQueued = 0;
  this.lHeld = $listenHeldMax;
}
$ListenState.prototype = $NoProto;

// Native's backlog when a call gives no `backlog:` (runtime/streams.lsc,
// `defaultBacklog`), which node's own listen takes for the kernel's queue.
const $listenDefaultBacklog = 4096;

// Native's kernel holds at most the backlog's connections that no `accept`
// took, and refuses the rest (Linux's queue takes one more than its
// backlog). Node accepts each one at once, into a descriptor, so the
// runtime keeps the bound itself and resets any connection over it on
// arrival: the backlog, but never more than 128, so a flood can never
// exhaust the process's descriptors (tests/node_net.rs,
// `a_connection_flood_never_exhausts_descriptors`). So node holds fewer
// than native's default backlog does.
const $listenHeldMax = 128;

// The backlog of a `listen.unix` or `listen.tcp` call: its `backlog:`,
// which the checker proves in 1..32767, or the default when it has none
// (`undefined`, or the parser's `null` before a `reusePort:`).
function $listenBacklogOf(backlog) {
  return backlog === undefined || backlog === null ? $listenDefaultBacklog : $Number($big(backlog));
}

// How many connections that no `accept` took a listener of `backlog`
// holds (`$listenHeldMax`).
function $listenHeld(backlog) {
  return backlog < $listenHeldMax ? backlog : $listenHeldMax;
}

function $ListenItem(value) {
  this.lValue = value;
  this.lNext = null;
  // S1-12: a waiting `accept(timeout_ms:)`'s timer, or null.
  this.lTimer = null;
}
$ListenItem.prototype = $NoProto;

function $listenPush(l, head, value) {
  const item = new $ListenItem(value);
  if (head) {
    l.lQueued += 1;
    if (l.lQueueTail === null) l.lQueueHead = item;
    else l.lQueueTail.lNext = item;
    l.lQueueTail = item;
  } else {
    if (l.lWaitTail === null) l.lWaitHead = item;
    else l.lWaitTail.lNext = item;
    l.lWaitTail = item;
  }
}

// A new server: half-open sockets, paused until a program reads them. Each
// connection is queued, or given to the first accept that waits.
function $listenServer(state) {
  const options = $ownEvery({ __proto__: null, allowHalfOpen: true, pauseOnConnect: true }, $serverCopiedNames);
  const server = $apply($netCreateServer, null, [options]);
  $apply($serverOn, server, [
    "connection",
    (sock) => {
      const l = state.lState;
      if ($dead || l === null || l.lClosed || (l.lWaitHead === null && l.lQueued >= l.lHeld)) {
        try {
          $apply($socketOn, sock, ["error", () => {}]);
          $sockReset(sock);
        } catch (e) {
          // Nothing else can be done.
        }
        return;
      }
      const s = $sockStream(sock);
      if (l.lWaitHead !== null) {
        const w = l.lWaitHead;
        l.lWaitHead = w.lNext;
        if (l.lWaitHead === null) l.lWaitTail = null;
        const t = w.lValue;
        $timeoutStop(w.lTimer);
        w.lTimer = null;
        $hostEnd(t, true);
        t.input = s;
        $hostWake(t);
      } else $listenPush(l, true, s);
    },
  ]);
  // A server error after it listens (an accept that fails) is dropped, as
  // native retries; one while it starts goes to `$listenStart`'s callback.
  $apply($serverOn, server, ["error", () => {}]);
  return server;
}

function $ListenBox() {
  this.lState = null;
}
$ListenBox.prototype = $NoProto;

// Starts `server` listening with `options`; `cb(err)` once.
function $listenStart(server, options, cb) {
  let pending = true;
  $apply($serverOn, server, [
    "listening",
    () => {
      if (!pending) return;
      pending = false;
      cb(null, undefined);
    },
  ]);
  $apply($serverOn, server, [
    "error",
    (e) => {
      if (!pending) return;
      pending = false;
      cb(e === null || e === undefined ? $enoent : e, undefined);
    },
  ]);
  try {
    $apply($serverListen, server, [options]);
  } catch (e) {
    if (!pending) return;
    pending = false;
    cb(e, undefined);
  }
}

// Installed once, by the first Unix listener (see `$processReallyExit`).
// The `exit` event comes after node's event loop is empty, so every write
// to standard output and standard error has finished; its argument is the
// exit code `$mainStatus` set.
function $listenExitHook() {
  if ($listenExitHooked || !$armed || typeof $processReallyExit !== "function") return;
  $listenExitHooked = true;
  $apply($processOnFn, $process, [
    "exit",
    (code) => {
      $listenUnlinkOpen();
      // L3.5: the registered cleanups run here too, since `reallyExit`
      // skips every later `exit` listener (jsgen-runtime-proc.js,
      // `$cleanupsExit`); a failed one makes a 0 status 1.
      const status = $cleanupsExit(code);
      // While a timed connect's given-up lookups run (`$netEndNow`).
      $netExecExit(status);
      $apply($processReallyExit, $process, [status]);
    },
  ]);
}

// Native releases each listener still open when `main` returns, and its
// close removes the socket file only while that path is still the socket
// it made (`io_unlink_closed`): the same rule, for every Unix listener
// still open at exit.
function $listenUnlinkOpen() {
  for (let r = $netOpenHead; r !== null; r = r.nNext) {
    if (r.nKind !== 2) continue;
    const l = r.nHandle;
    if (l.lClosed || l.lPath === null || !$listenOwnsPath(l)) continue;
    try {
      $fsUnlinkSync(l.lPath);
    } catch (e) {
      // Gone already, as native ignores a failed unlink.
    }
  }
}

// The path still names the socket this listener made.
function $listenOwnsPath(l) {
  const now = $pathIds(l.lPath);
  return now !== null && (now.mode & 0o170000n) === 0o140000n && now.dev === l.lDev && now.ino === l.lIno;
}

function $listenerMake(box, server, path, dev, ino, backlog) {
  const l = new $ListenState(server);
  l.lPath = path;
  l.lDev = dev;
  l.lIno = ino;
  l.lHeld = $listenHeld(backlog);
  l.lOpen = path === null ? $netTrack(1, server) : $netTrack(2, l);
  box.lState = l;
  return $handle($ListenerStamp, l);
}

// Native's text for `reusePort: true` where SO_REUSEPORT is not offered
// (runtime/streams.lsc, `reusePortUnsupported`).
const $msgReusePortUnsupported =
  "listen.tcp: reusePort is supported on Linux only, where SO_REUSEPORT lets listeners of one user share a port";

function* $listenTcpOp(op, c, port, backlog, shared) {
  const chain = $netChain(c, "listen");
  const p = $big(port);
  if (!$netAllowed(chain, "", p)) return $ioSandbox();
  if (p < 0n || p > 65535n) return $ioErrorText($msgNetFailed);
  // Native Linux only: node fails closed and never binds without the
  // flag, as native does on macOS.
  if (shared) return $ioErrorText($msgReusePortUnsupported, "unsupported");
  // Port 0 asks the system for a free port, which `l.port()` reads back
  // (`$listenerPort`).
  const box = new $ListenBox();
  const server = $listenServer(box);
  // Native binds 127.0.0.1 with `SO_REUSEADDR` and the backlog; node's TCP
  // listen sets `SO_REUSEADDR` too.
  yield (cb) =>
    $listenStart(
      server,
      { __proto__: null, host: "127.0.0.1", port: $Number(p), backlog: backlog, exclusive: true },
      cb,
    );
  if (op.fsErr !== null) return $ioErrorOf(op.fsErr);
  return $listenerMake(box, server, null, 0n, 0n, backlog);
}

// The kind of `path` (native's `io_path_info`): 0 missing, 1 other, 2 a
// socket, 3 a symbolic link, with its device and inode in `fsVal`.
function $pathKind(path) {
  let st;
  try {
    st = $fsLstatSync(path, $fsBigStats);
  } catch (e) {
    return 0;
  }
  const kind = st.mode & 0o170000n;
  return kind === 0o120000n ? 3 : kind === 0o140000n ? 2 : 1;
}

function $pathIds(path) {
  try {
    const st = $fsLstatSync(path, $fsBigStats);
    return st;
  } catch (e) {
    return null;
  }
}

// Native's `io_remove_stale`: the path is a socket that refuses a
// connection, and is still the same file, so it is removed.
function* $listenRemoveStale(op, path) {
  const before = $pathIds(path);
  if (before === null || (before.mode & 0o170000n) !== 0o140000n) return false;
  yield (cb) => $sockOpen({ __proto__: null, path: path }, cb);
  if (op.fsErr === null) {
    try {
      $apply($socketDestroy, op.fsVal, []);
    } catch (e) {
      // Nothing else can be done.
    }
    return false;
  }
  if ($errorCode(op.fsErr) !== "ECONNREFUSED") return false;
  const after = $pathIds(path);
  if (after === null || (after.mode & 0o170000n) !== 0o140000n) return false;
  if (after.dev !== before.dev || after.ino !== before.ino) return false;
  try {
    $fsUnlinkSync(path);
  } catch (e) {
    return false;
  }
  return true;
}

function* $listenUnixOp(op, c, path, backlog) {
  const chain = $netChain(c, "listen");
  if (!$netAllowed(chain, path, -1n)) return $ioSandbox();
  const tooLong = $netUnixTooLong(path);
  if (tooLong !== null) return tooLong;
  if (!$netTextOk(path, $sunPathMax)) return $ioErrorText($msgNetFailed);
  if ($pathKind(path) === 3) return $ioErrorText($msgSymlink);
  let box = new $ListenBox();
  let server = $listenServer(box);
  yield (cb) => $listenStart(server, { __proto__: null, path: path, backlog: backlog }, cb);
  if (op.fsErr !== null) {
    const inUse = op.fsErr;
    if ($errorCode(inUse) !== "EADDRINUSE") return $ioErrorOf(inUse);
    const removed = yield $listenRemoveStale(op, path);
    if (!removed) return $ioErrorOf(inUse);
    box = new $ListenBox();
    server = $listenServer(box);
    yield (cb) => $listenStart(server, { __proto__: null, path: path, backlog: backlog }, cb);
    if (op.fsErr !== null) return $ioErrorOf(op.fsErr);
  }
  // If the new socket cannot be examined (under node's `--permission`
  // with no `--allow-fs-read` for its directory, `lstat` is refused), its
  // ownership can never be shown, so the runtime fails closed: device and
  // inode -1 match no file, close leaves the server open and unref'd
  // instead of letting libuv remove the path, and the exit hook skips it too
  // (docs/j1-js-backend.md, J2 slice C3).
  const ids = $pathIds(path);
  $listenExitHook();
  if (ids === null) return $listenerMake(box, server, path, -1n, -1n, backlog);
  return $listenerMake(box, server, path, ids.dev, ids.ino, backlog);
}

// `c <= l.accept()`: a queued connection, or the next one.
function $listenerAccept(h) {
  const t = $current;
  const l = $listenerOf(h);
  if (l.lClosed) {
    t.input = $ioError();
    return $YIELD;
  }
  if (l.lQueueHead !== null) {
    const item = l.lQueueHead;
    l.lQueueHead = item.lNext;
    l.lQueued -= 1;
    if (l.lQueueHead === null) l.lQueueTail = null;
    t.input = item.lValue;
    return $YIELD;
  }
  $listenPush(l, false, t);
  $hostStart(t, true);
  // S1-13: a stop ends the accept as its deadline would.
  t.onCancel = $acceptCancel;
  t.cancelOn = l;
  return $PARK;
}

function $acceptCancel(t, l) {
  for (let w = l.lWaitHead; w !== null; w = w.lNext) {
    if (w.lValue !== t) continue;
    $timeoutStop(w.lTimer);
    $listenerAcceptTimedOut(l, w);
    return;
  }
}

function* $listenerAcceptTask(h) {
  return yield $listenerAccept(h);
}

// `c <= l.accept(timeout_ms: ms)` (S1-12), as native's
// `lsc_listener_accept_timeout`: `accept()`, and a task still waiting at
// the deadline leaves the waiters with `IoError("timed out")`. The
// listener stays open.
function $listenerAcceptTimeout(h, ms) {
  const r = $listenerAccept(h);
  if (r !== $PARK) return r;
  const l = $listenerOf(h);
  const w = l.lWaitTail;
  w.lTimer = $timeoutArm($readDeadline(ms), () => $listenerAcceptTimedOut(l, w));
  return $PARK;
}

function* $listenerAcceptTimeoutTask(h, ms) {
  return yield $listenerAcceptTimeout(h, ms);
}

function $listenerAcceptTimedOut(l, w) {
  w.lTimer = null;
  let prev = null;
  let at = l.lWaitHead;
  while (at !== null && at !== w) {
    prev = at;
    at = at.lNext;
  }
  if (at === null) return;
  if (prev === null) l.lWaitHead = w.lNext;
  else prev.lNext = w.lNext;
  if (l.lWaitTail === w) l.lWaitTail = prev;
  w.lNext = null;
  const t = w.lValue;
  $hostEnd(t, true);
  t.input = $ioTimedOut();
  $hostWake(t);
}

// `l.port()` (native's `listenerPort`): the `Port` the listener listens
// on, from its server's address, or 0 for a Unix listener's (whose address
// is its path) and a closed one's (whose server has none).
function $listenerPort(h) {
  const l = $listenerOf(h);
  let port = 0n;
  if (!l.lClosed && l.lPath === null) {
    let address = null;
    try {
      address = $apply($serverAddress, l.lServer, []);
    } catch (e) {
      address = null;
    }
    const n = $ownValue(address, "port");
    if (typeof n === "number" && n >= 0 && n <= 65535) port = $BigInt(n);
  }
  return $builtinFields("Port", ["number"], [port]);
}

// `now l.close()` (native's `io_close_locked` and `io_unlink_closed`): the
// waiting accepts fail, the connections not yet taken close, and a second
// close does nothing. A Unix socket file is removed only while it is still
// the one this listener made: libuv removes the path whenever it closes a
// Unix server, so if the path now names another file the server is left
// open (unref'd) instead, and every later connection to it is closed.
function $listenerClose(h) {
  const l = $listenerOf(h);
  if (l.lClosed) return;
  l.lClosed = true;
  const woken = new $Array(0);
  let n = 0;
  while (l.lWaitHead !== null) {
    const w = l.lWaitHead;
    l.lWaitHead = w.lNext;
    const t = w.lValue;
    $timeoutStop(w.lTimer);
    w.lTimer = null;
    $hostEnd(t, true);
    t.input = $ioError();
    $listSet(woken, n, t);
    n += 1;
  }
  l.lWaitTail = null;
  while (l.lQueueHead !== null) {
    const item = l.lQueueHead;
    l.lQueueHead = item.lNext;
    l.lQueued -= 1;
    $streamClose(item.lValue);
  }
  l.lQueueTail = null;
  const ours = l.lPath === null || $listenOwnsPath(l);
  try {
    if (ours) {
      $apply($serverClose, l.lServer, []);
      $netUntrack(l.lOpen);
      l.lOpen = null;
    } else $apply($serverUnref, l.lServer, []);
  } catch (e) {
    // Already closed.
  }
  $netWakeAll(woken, n);
}

// ---------------------------------------------------------------------
// Entry points for generated code. Each returns the token its frame
// yields; the result is the task's `input`.
// ---------------------------------------------------------------------

function $netOpConnect(c, host, port) {
  const t = $current;
  const op = new $FsOp(t, null);
  op.fsGen = $netConnectOp(op, c, host, $portNumber(port));
  $hostStart(t, true);
  $fsDrive(op);
  op.fsStarting = false;
  if (op.fsDone) return $YIELD;
  $netConnectStoppable(t, op);
  return $PARK;
}

// S1-13: a stop ends a connect in progress at once, its name lookup
// included, as a deadline does (`$netConnectTimedOut`): the socket in
// progress is destroyed, and a lookup still running is dropped when it
// answers. The task never reads the result, since it stops.
function $netConnectStoppable(t, op) {
  t.onCancel = $netConnectCancel;
  t.cancelOn = op;
}

function $netConnectCancel(t, op) {
  if (op.fsCut) return;
  // A timed connect's deadline must not fire later into a task that has
  // ended (S1-13 second review).
  if (op.fsTimer !== null) {
    $timeoutStop(op.fsTimer);
    op.fsTimer = null;
  }
  $netConnectTimedOut(op);
}

// `s <= net.connect(host, port, timeout_ms: ms)` (S1-12), as native's
// `lsc_socket_connect_timeout`: the deadline covers the whole call, the
// lookup and every address. At the deadline the call gives "timed out":
// the socket in progress is destroyed, and a lookup still running is
// dropped when it answers (`fsCut`), so nothing it made stays open.
function $netOpConnectTimeout(c, host, port, ms) {
  const t = $current;
  const op = new $FsOp(t, null);
  const deadline = $readDeadline(ms);
  op.fsGen = $netConnectOp(op, c, host, $portNumber(port), deadline);
  $hostStart(t, true);
  op.fsTimer = $timeoutArm(deadline, () => $netConnectTimedOut(op));
  $fsDrive(op);
  op.fsStarting = false;
  if (op.fsDone) return $YIELD;
  $netConnectStoppable(t, op);
  return $PARK;
}

function $netConnectTimedOut(op) {
  // Once a stop (`$netConnectCancel`) or the deadline cut the connect,
  // nothing more is done: its task has had its answer.
  if (op.fsCut) return;
  op.fsTimer = null;
  op.fsCut = true;
  // A timed `net.unix`'s wait to try a full queue again (`$netUnixOp`).
  if (op.fsRetry !== null) {
    $timeoutStop(op.fsRetry);
    op.fsRetry = null;
  }
  if (op.fsLookup === 1) {
    op.fsLookup = 2;
    $netLookupGivenUp();
  }
  const sock = op.fsSock;
  op.fsSock = null;
  if (sock !== null && sock !== undefined) {
    try {
      $apply($socketOn, sock, ["error", () => {}]);
      $apply($socketDestroy, sock, []);
    } catch (e) {
      // Nothing else can be done.
    }
  }
  $fsFinish(op, op.fsPath === null ? $ioTimedOut() : $ioPathed($ioTimedOut(), op.fsPath));
}

// ---------------------------------------------------------------------
// Lookups a timed connect gave up on (S1-12, the maintainers' ruling 3).
//
// node runs `dns.lookup` on a thread of libuv's pool and can neither
// cancel nor unref it, so a given-up lookup keeps node's event loop alive
// until the system resolver answers (a `.local` name on macOS: about 5 s),
// and node's own exit, `process.exit` included, joins the pool's threads
// first. Native's process ends when `main` does. So while such lookups
// run, an unref'd timer checks every `$netAbandonPollMs` whether they are
// all that is left: no task to run, no host operation of the runtime's,
// no ref'd timer or immediate, no request but those lookups, and no
// handle but standard input, output and error (whose handles node keeps
// ref'd while they do nothing). Then the process ends as node's own exit
// would, with no wait for the lookups: `beforeExit`'s deadlock check,
// standard output drained, the `exit` event, standard output's pipe made
// blocking again (node's `ResetStdio`), and then the exit status, by
// `process.execve` of `/bin/sh -c "exit <status>"`, which replaces the
// process without libuv's exit and so without the join. Each step that
// cannot run (a node without `execve`, no `/bin/sh` to run, a permission
// model that refuses either) leaves node's own exit, which waits for the
// lookups, as before (`$netExecExit`).
// ---------------------------------------------------------------------

const $netAbandonPollMs = 10;
let $netAbandoned = 0;
let $netAbandonTimer = null;
let $netEnding = false;

function $netLookupGivenUp() {
  $netAbandoned += 1;
  if ($netAbandonTimer === null && $armed) $netAbandonWatch();
}

function $netLookupEnded() {
  $netAbandoned -= 1;
  if ($netAbandoned === 0 && $netAbandonTimer !== null) {
    $clearTimeout($netAbandonTimer);
    $netAbandonTimer = null;
  }
}

function $netAbandonWatch() {
  const h = $setTimeout(() => {
    $netAbandonTimer = null;
    if ($netAbandoned === 0 || $dead || $netEnding) return;
    if ($netOnlyAbandoned()) $netEndNow();
    else $netAbandonWatch();
  }, $netAbandonPollMs);
  try {
    $apply($timerUnref, h, []);
  } catch (e) {
    // A timer that stays ref'd still ends with the last lookup.
  }
  $netAbandonTimer = h;
}

// Whether the given-up lookups are all that keeps node's event loop alive.
function $netOnlyAbandoned() {
  if ($qHead !== null || $hostPending !== 0) return false;
  if (typeof $activeResources !== "function" || typeof $activeHandles !== "function") return false;
  let names;
  let handles;
  try {
    names = $apply($activeResources, $process, []);
    handles = $apply($activeHandles, $process, []);
  } catch (e) {
    return false;
  }
  if (!$isArray(names) || !$isArray(handles)) return false;
  let lookups = 0;
  let others = 0;
  for (let i = 0; i < names.length; i++) {
    if (names[i] === "GetAddrInfoReqWrap") lookups += 1;
    else others += 1;
  }
  // Each handle is in `names` too; a standard stream's is the only kind
  // that may stay.
  for (let i = 0; i < handles.length; i++) {
    const fd = $ownValue(handles[i], "fd");
    if ($ownValue(handles[i], "_isStdio") !== true || (fd !== 0 && fd !== 1 && fd !== 2)) return false;
  }
  return lookups <= $netAbandoned && others === handles.length;
}

// node's exit, as at the end of its event loop, without the wait.
function $netEndNow() {
  $onBeforeExit();
  if ($dead) return;
  $netEnding = true;
  $afterStdout(() => {
    // The lookups ended meanwhile: node's own exit follows.
    if ($netAbandoned === 0) {
      $netEnding = false;
      return;
    }
    const code = $netExitStatus();
    try {
      $apply($processEmit, $process, ["exit", code]);
    } catch (e) {
      // node's own exit would report it; the status still stands.
    }
    $netExecExit($netExitStatus());
    // `execve` failed: node's own exit, which waits for the lookups.
    $apply($processReallyExit, $process, [$netExitStatus()]);
  });
}

function $netExitStatus() {
  const code = typeof $exitCodeGetter === "function" ? $apply($exitCodeGetter, $process, []) : undefined;
  return typeof code === "number" ? code : 0;
}

// Ends the process with `code`, at once, while given-up lookups run, or
// returns when it cannot.
// 1. `/bin/sh` must be there to run: an `execve` that fails once node has
//    started it does not throw but aborts the process, with a stack trace
//    and status 134. So `access(X_OK)` checks it first, and a node with no
//    `/bin/sh` (a distroless image), or a permission model that refuses the
//    read, takes node's own exit, which waits for the lookups. The
//    permission model also refuses `execve` itself without
//    `--allow-child-process`, and that refusal throws, with the same
//    result.
// 2. Node's own exit ends with `ResetStdio`, which `execve` skips: on a
//    pipe or a socket, libuv made standard output's descriptor
//    non-blocking, and that flag belongs to the open file the descriptor
//    shares with the processes that write the same pipe, so a command that
//    writes it after this one (`(prog; cat big) | tee log`) would get
//    `EAGAIN`. So each standard stream that node opened is made blocking
//    again first (`$stdioBlocking`).
function $netExecExit(code) {
  if ($netAbandoned === 0 || typeof $processExecve !== "function") return;
  try {
    $netAccessSync($netShell, $netExecutable);
  } catch (e) {
    return;
  }
  $stdioBlocking();
  try {
    $apply($processExecve, $process, [$netShell, [$netShell, "-c", "exit " + (code & 255)], { __proto__: null }]);
  } catch (e) {
    // A permission model that refuses it: node's own exit follows, and
    // its `ResetStdio` restores each descriptor's flags as they were.
  }
}

// What node's `ResetStdio` does to descriptors 0 to 2 at exit, for the
// streams node opened on them: standard output (opened at load, `$stdout`)
// and any other standard stream still open (`_getActiveHandles`). Each
// pipe, socket or terminal handle is made blocking. `ResetStdio` restores
// the flags each descriptor had when node started; a descriptor that was
// non-blocking then is left blocking here. A standard descriptor that the
// program closed is skipped: its number may name a file opened since.
function $stdioBlocking() {
  if (!$stdoutClosed) $streamBlocking($stdout);
  let handles = null;
  try {
    handles = $apply($activeHandles, $process, []);
  } catch (e) {
    return;
  }
  if (!$isArray(handles)) return;
  for (let i = 0; i < handles.length; i++) {
    const h = handles[i];
    const fd = $ownValue(h, "fd");
    if ($ownValue(h, "_isStdio") !== true || (fd === 1 && $stdoutClosed) || (fd === 0 && $stdinClosed)) continue;
    $streamBlocking(h);
  }
}

function $streamBlocking(stream) {
  try {
    const h = $streamHandle(stream);
    if (h === null || typeof h !== "object") return;
    const set = typeof $stdioSetBlocking === "function" ? $stdioSetBlocking : $protoValue(h, "setBlocking");
    if (typeof set === "function") $apply(set, h, [true]);
  } catch (e) {
    // A closed handle: nothing to reset.
  }
}

function $netOpUnix(c, path) {
  // S1-01: an empty socket path is "the path is empty", of kind
  // "notFound", before any other check, as for an `fs` call
  // (`$fsRunPath`); `$listenOpUnix` too.
  return $fsRunPath((op) => $netUnixOp(op, c, path, undefined), path, $fsEmptyPath);
}

// `s <= net.unix(path, timeout_ms: ms)`, as `$netOpConnectTimeout`
// bounds `net.connect`: at the deadline the call gives "timed out", and
// the socket in progress is destroyed. An empty path is refused first, as
// `$netOpUnix` refuses it.
function $netOpUnixTimeout(c, path, ms) {
  const t = $current;
  const op = new $FsOp(t, null);
  op.fsPath = path;
  if (path === "") {
    op.fsGen = $fsEmptyPath(op);
    $hostStart(t, true);
    $fsDrive(op);
    op.fsStarting = false;
    return op.fsDone ? $YIELD : $PARK;
  }
  const deadline = $readDeadline(ms);
  op.fsGen = $netUnixOp(op, c, path, deadline);
  $hostStart(t, true);
  op.fsTimer = $timeoutArm(deadline, () => $netConnectTimedOut(op));
  $fsDrive(op);
  op.fsStarting = false;
  if (op.fsDone) return $YIELD;
  $netConnectStoppable(t, op);
  return $PARK;
}

// `listen.tcp(port)` and `listen.unix(path)`, each with `backlog:` as a
// third argument when the call gives one, and `listen.tcp`'s `reusePort:`
// a fourth (js_gen.lsc, `fsOperands`).
function $listenOpTcp(c, port, backlog, reusePort) {
  const p = $portNumber(port);
  const b = $listenBacklogOf(backlog);
  return $fsRun((op) => $listenTcpOp(op, c, p, b, reusePort === true));
}

function $listenOpUnix(c, path, backlog) {
  const b = $listenBacklogOf(backlog);
  return $fsRunPath((op) => $listenUnixOp(op, c, path, b), path, $fsEmptyPath);
}
