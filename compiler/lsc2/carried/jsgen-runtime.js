// LightScript runtime for the node target (J1, first slice).
// A program build (`--main`) reads `import.meta.main` (jsgen-runtime-host.js,
// `$armed`), so it needs node 22.18 on the 22 line, or 24.2 or later. A
// library build does not read it.
//
// Captures the host built-ins it needs at load time, before any generated
// or user code runs, so that later prototype or global patching cannot
// change this file's behavior. Every LightScript value this slice emits is either a JS
// primitive (number, bigint, boolean, string, null) or a null-prototype,
// frozen plain object (for structs) or a plain Array (for lists), so none
// of them reach `Object.prototype` or `Array.prototype[Symbol.iterator]`.
//
// Every built-in this file (or the generated code alongside it) needs is
// captured here, once, as a `const`: a *method* (one invoked as `x.m(...)`,
// so a later patch to its owner's prototype would otherwise take effect on
// every future call) is captured as the bare function and invoked through
// `$apply`, never through `.methodName(...)` again; a *global* (one that
// could itself be reassigned, such as `BigInt` or `Object`) is captured as
// the value itself. Nothing past this section may name a bare global or
// call `.methodName(...)` on a value whose prototype this runtime does not
// itself fully control.

const $apply = Reflect.apply;
const $Array = Array;
// Every error this runtime throws is built with a constructor captured here,
// so a host that replaces `globalThis.TypeError` or `Error` later runs no
// code when a boundary check fails or a task aborts.
const $ErrorCtor = globalThis.Error;
const $TypeErrorCtor = globalThis.TypeError;
const $BigInt = globalThis.BigInt;
const $bigIntAsIntN = globalThis.BigInt.asIntN;
const $String = globalThis.String;
const $Number = globalThis.Number;
const $MathTrunc = Math.trunc;
const $ObjectCreate = Object.create;
const $ObjectFreeze = Object.freeze;
const $ObjectDefineProperty = Object.defineProperty;
const $getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
const $ObjectGetPrototypeOf = Object.getPrototypeOf;
const $ObjectSetPrototypeOf = Object.setPrototypeOf;
const $ObjectPreventExtensions = Object.preventExtensions;
const $ObjectIsExtensible = Object.isExtensible;
const $hasOwn = Object.hasOwn;
const $Symbol = globalThis.Symbol;
// Lists ($listSet, $listCopy): the two prototypes on an array write's path,
// and the species-free copies, whole or in part (`toSpliced`) and reversed
// (`toReversed`).
const $ArrayProto = $Array.prototype;
const $ObjectProto = Object.prototype;
// Whether both are locked against new keys (`$lockAppendChain`).
let $chainLocked = false;
const $toSplicedFn = $ArrayProto.toSpliced;
const $toReversedFn = $ArrayProto.toReversed;
const $TextEncoderCtor = globalThis.TextEncoder;
const $enc = new $TextEncoderCtor();
const $teEncodeFn = $TextEncoderCtor.prototype.encode;
// `.length()` counts with it (`$utf8Length`), and a program's `print`
// writes with it (jsgen-runtime-caps.js). Every host with the
// `isWellFormed` captured below has it.
const $teEncodeIntoFn = $TextEncoderCtor.prototype.encodeInto;
// Standard output, chosen once, here, at load (docs/j1-js-backend.md, "A
// library in a browser"). Under node, `process.stdout` and its `write`,
// bound, as before. A host with no `process.stdout` that has a `write`
// function, such as a browser, gets `$stdout` `null`, and a library's
// `print` goes to `console.log`, captured here with its `console`. A host
// with neither leaves both `null`, and `print` drops its line. Nothing below
// reads `process` or `console` again.
const $hostProcess = globalThis.process;
const $hostStdout =
  $hostProcess !== null &&
  typeof $hostProcess === "object" &&
  $hostProcess.stdout !== null &&
  typeof $hostProcess.stdout === "object"
    ? $hostProcess.stdout
    : null;
const $stdout = $hostStdout !== null && typeof $hostStdout.write === "function" ? $hostStdout : null;
const $stdoutWrite = $stdout !== null ? $stdout.write.bind($stdout) : null;
const $console = $stdout === null ? globalThis.console : undefined;
const $consoleLogFn =
  $console !== null && typeof $console === "object" && typeof $console.log === "function" ? $console.log : null;
const $codePointAtFn = String.prototype.codePointAt;
const $charCodeAtFn = String.prototype.charCodeAt;
const $isWellFormedFn = String.prototype.isWellFormed;
const $weakSetHasFn = WeakSet.prototype.has;
const $weakSetAddFn = WeakSet.prototype.add;
// `Uint8Array`'s `length` is an accessor on `%TypedArray%.prototype` (one
// level above `Uint8Array.prototype`), not an own property of each
// instance, so `u8.length` always consults that shared prototype -- if a
// later patch replaces its `length` getter, every `.length` read after it,
// including one this runtime makes on a byte buffer it just created,
// returns the patched value instead of the buffer's real size (item 3).
// Capturing the getter itself at load time, uncurried, and invoking it
// through `$apply` avoids ever dereferencing `.length` again.
const $u8LengthGetter = $getOwnPropertyDescriptor(
  $ObjectGetPrototypeOf(Uint8Array.prototype),
  "length"
).get;
// Captured at load rather than read as `$Number.isInteger(...)` at every
// `$checkInt` call, so a later patch to `Number.prototype`/`$Number` (item
// 5) cannot change what an "integer number" check accepts.
const $isInteger = $Number.isInteger;
// M24 floats (section 3.3): every built-in `Math.*`/`Number.*` function
// this backend needs, captured once as a bare function -- none of these
// read `this`, so each is called directly (`$mathSqrt(x)`), never through
// `$apply`, matching `$MathTrunc`'s existing convention above. Only
// functions IEEE 754 requires to be exact or correctly rounded appear
// here: the `math.*` transcendentals (`sin`, `log`, `pow`, ...) never call
// V8's own, which differ from native's in the last place; they are
// runtime/math.lsc's ports in jsgen-runtime-math.js.
const $fround = Math.fround;
const $mathClz32 = Math.clz32;
const $mathSqrt = Math.sqrt;
const $mathAbs = Math.abs;
const $mathFloor = Math.floor;
const $mathCeil = Math.ceil;
const $mathRound = Math.round;
const $mathMin = Math.min;
const $mathMax = Math.max;
const $mathPI = Math.PI;
const $mathE = Math.E;
const $numberIsNaN = $Number.isNaN;
const $numberIsFinite = $Number.isFinite;
// `Number.prototype.toExponential` reads `this`, so `$floatText` calls it
// through `$apply`, and only with no argument: its fast path takes the
// shortest digits that read back from it. With an explicit precision V8
// rounds an exact decimal tie up, so nothing here
// passes one.
const $toExponentialFn = $Number.prototype.toExponential;
// Slice 3: unions, tuples and maps. `Array.isArray` tells a list apart
// from every other value in a union (a tuple is a null-prototype object,
// never an array). A `WeakMap` records each struct's own type name, for
// `is Circle` and the export boundary. A LightScript `Map` is a frozen,
// null-prototype wrapper object; the host `Map` it holds lives only in
// `$mapStore`, so no reference to it ever leaves this runtime (section
// 5.3 item 1.2). Every `Map`/`WeakMap` method, and the `Map.prototype.size`
// getter, is captured here and called only through `$apply`.
const $isArray = $Array.isArray;
const $WeakMapCtor = globalThis.WeakMap;
const $weakMapGetFn = $WeakMapCtor.prototype.get;
const $weakMapSetFn = $WeakMapCtor.prototype.set;
const $weakMapHasFn = $WeakMapCtor.prototype.has;
const $MapCtor = globalThis.Map;
const $mapGetFn = $MapCtor.prototype.get;
const $mapSetFn = $MapCtor.prototype.set;
const $mapHasFn = $MapCtor.prototype.has;
const $mapDeleteFn = $MapCtor.prototype.delete;
const $mapForEachFn = $MapCtor.prototype.forEach;
const $mapSizeGetter = $getOwnPropertyDescriptor($MapCtor.prototype, "size").get;
const $WeakSetCtor = globalThis.WeakSet;

function $teEncode(s) {
  return $apply($teEncodeFn, $enc, [s]);
}

function $codePointAt(s, i) {
  return $apply($codePointAtFn, s, [i]);
}

function $isWellFormed(s) {
  return $apply($isWellFormedFn, s, []);
}

function $weakSetHas(set, v) {
  return $apply($weakSetHasFn, set, [v]);
}

function $weakSetAdd(set, v) {
  return $apply($weakSetAddFn, set, [v]);
}

// A write to a pipe can be asynchronous, and the deadlock and abort paths
// (jsgen-runtime-host.js) must not end the process before standard
// output has drained (section 3.14.6 item 5.5). The stream's own count of
// bytes not yet handed to the OS is its `writableLength` getter, captured
// here from the prototype chain of `process.stdout` (the chain differs for
// a TTY, a pipe and a file). A write passes no callback: a callback makes
// node schedule a `nextTick` after every synchronous write, and node's own
// `pushAsyncContext` then writes array indices through `Array.prototype`
// (docs/j1-js-backend.md, "Slice T1", deviation 1).
function $findGetter(o, name) {
  for (let p = o; p !== null; p = $ObjectGetPrototypeOf(p)) {
    const d = $getOwnPropertyDescriptor(p, name);
    if (d !== undefined) return $hasOwn(d, "get") ? d.get : undefined;
  }
  return undefined;
}

// The same for a setter (a program's exit status in jsgen-runtime-host.js,
// the channel's `onmessage` in jsgen-runtime-tasks.js). Library builds
// carry this file, and tests/node_boundary.rs checks that a library never
// names the exit status property, so this comment doesn't either.
function $findSetter(o, name) {
  for (let p = o; p !== null; p = $ObjectGetPrototypeOf(p)) {
    const d = $getOwnPropertyDescriptor(p, name);
    if (d !== undefined) return $hasOwn(d, "set") ? d.set : undefined;
  }
  return undefined;
}
// `$stdout` is `null` with no `process.stdout` (a browser), and the loop
// then finds no getter.
const $stdoutLengthGetter = $findGetter($stdout, "writableLength");

// Runs `f` once every write so far has reached the OS: at once when none
// is buffered, else from the callback of one empty write, which the stream
// runs after every earlier write.
function $afterStdout(f) {
  const n = typeof $stdoutLengthGetter === "function" ? $apply($stdoutLengthGetter, $stdout, []) : 0;
  if (n === 0) f();
  else $stdoutWrite("", f);
}

// A library prints through the host's `process.stdout`, or, with none, one
// `console.log` call per line, without the line's `\n`. A program build
// sets `$printLine` (jsgen-runtime-caps.js) to write descriptor 1 itself,
// as native does.
let $printLine = null;

// A String inside a printed value: quoted, with `"`, `\`,
// the line break, tab and carriage return escaped; every other C0 control
// (00 to 1f), DEL (7f), C1 control (U+0080 to U+009F) and bidi override or
// isolate (U+202A to U+202E and U+2066 to U+2069) written `\u{1b}`;
// and `${` written `\${`, as native's `@lsc.show.quote`
// does. Each of those is one UTF-16 code unit.
function $showQuote(s) {
  let out = "\"";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "\"") out += "\\\"";
    else if (c === "\\") out += "\\\\";
    else if (c === "\n") out += "\\n";
    else if (c === "\t") out += "\\t";
    else if (c === "\r") out += "\\r";
    else if (c === "$" && s[i + 1] === "{") out += "\\$";
    else {
      // Captured helpers only: a program may have patched `String`'s
      // methods (section 5.2). `$hexDigits` is jsgen-runtime-bytes.js's.
      const code = $codePointAt(s, i);
      if (
        code < 32 ||
        (code >= 127 && code <= 0x9f) ||
        (code >= 0x202a && code <= 0x202e) ||
        (code >= 0x2066 && code <= 0x2069)
      ) {
        let digits = "";
        for (let n = code; n > 0 || digits === ""; n >>= 4) digits = $hexDigits[n & 15] + digits;
        out += "\\u{" + digits + "}";
      } else out += c;
    }
  }
  return out + "\"";
}

// `print(v)` of a union holding a String: the String as it
// is, any other member as `show` writes it.
function $showWhole(v, show) {
  return typeof v === "string" ? v : show(v);
}

function $print(v) {
  const s = $String(v);
  if ($printLine !== null) $printLine(s + "\n");
  else if ($stdoutWrite !== null) $stdoutWrite(s + "\n");
  else if ($consoleLogFn !== null) $apply($consoleLogFn, $console, [s]);
}

// The prototype of every runtime record (a task, a frame stack, a channel,
// a service, a request, a `mut` box, a `Bytes` record, a tuple): a frozen,
// empty object whose own prototype is `null`. So no record reaches
// `Object.prototype`, and a missing field reads `undefined` from here,
// never from a patched prototype. V8 keeps a `{ __proto__: null, ... }`
// literal in dictionary mode, where every field read is a hash lookup. An
// object whose prototype is this one keeps fast properties, and one made by
// a constructor function whose `prototype` is this object costs about a
// quarter of a `{ __proto__: $NoProto, ... }` literal (docs/j1-js-backend.md,
// "Slice T2", performance). A store to a record walks only this frozen,
// empty prototype, so it reaches no setter.
const $NoProto = $ObjectFreeze({ __proto__: null });

// The box a `mut` argument travels in (`FnGen::function_call`): the callee
// reads `v` on entry and writes it back as it returns. A box made as a
// `{ __proto__: null, v }` literal was a dictionary, so each `.v` was a hash
// lookup: on lsc-sqlite's dev/scan, a mostly `mut`-page workload, 16% to
// 20% of node's CPU went to them and to the `Bytes` records.
// `t` is the caller's owner token (`$listOwn`) when the callee takes it, and
// `undefined` otherwise.
function $Box(v, t) {
  this.v = v;
  this.t = t;
}
$Box.prototype = $NoProto;

// Every struct is a `$Struct`: `$make_<Name>` (or the runtime, for a
// built-in struct) makes it as `new $Struct(name)`, gives it its fields and
// freezes it. The constructor holds the struct's type name in a private
// field, for a union's `is Circle` test and for the export boundary's type
// check. A private field is a brand no other code can forge or read:
// 1. Only `$Struct`'s constructor defines `#kind`, and the class is bound
//    only here: `$structProto` has no `constructor`, so no struct leads
//    back to it. A private field is never a property: no prototype, setter,
//    `Proxy` trap or `Object.defineProperty` takes part, and only code
//    inside the class body can name it.
// 2. `#kind in v` is true only for an object the class made. On a `Proxy`,
//    it consults the proxy object itself, never its handler or its target,
//    so it runs no host code and is false.
// 3. `$type`, the one member of the prototype, gives the host the type's
//    name as the `.d.ts` spells it, for TS to narrow a union of structs:
// the text after the last `::` of
//    its linked name: `"Point"` for `Point`, and, in a page build,
//    `"Point"` for a package's `shapes::Point`.
//    It is for narrowing only: the boundary admits a struct by `#kind`, never
//    by `$type`. A getter costs no slot, and a struct's own keys stay its
//    fields. The getter is runtime code, so a read of it runs no host code;
//    on any other object, such as the prototype itself, it is `undefined`.
// A `WeakSet` and a `WeakMap` gave the same brand, but each entry cost a
// weak-table insert that grows with every live struct: half of the CPU of
// lib/ot's vectors program on node. A stamp class after them (`$StampBase`'s,
// below) put `#kind` on an object `Object.create` had made and filled: each
// struct type reached that one store with its own shape, so it was
// megamorphic. With the constructor defining it, lsc-sqlite's dev/scan took
// 40% less CPU on node.
class $Struct {
  #kind;
  constructor(kind) {
    this.#kind = kind;
  }
  static kindOf(v) {
    return v !== null && typeof v === "object" && #kind in v ? v.#kind : undefined;
  }
  get $type() {
    // `in` needs an object: called with a primitive `this` (the getter
    // pulled off the prototype), it is `undefined` too.
    if (this === null || typeof this !== "object" || !(#kind in this)) return undefined;
    const kind = this.#kind;
    let at = kind.length;
    while (at > 1 && !(kind[at - 1] === ":" && kind[at - 2] === ":")) at--;
    return at > 1 ? $apply($strSliceFn, kind, [at]) : kind;
  }
}

// The prototype of every struct: `$Struct`'s own, emptied of all but the
// `$type` getter, given a `null` prototype and frozen. A field read finds
// the struct's own data property, and a read of any other name ends at
// `$structProto`, which holds only `$type` and can never change, so no host
// code runs either way; a field store on a
// new struct reaches no setter. A library's structs are frozen, so host
// code it hands one to cannot replace its prototype; no host code can reach
// a program's or a page's structs, which are not frozen (js.lsc,
// `jsExportsToHost`). V8 keeps an object with a prototype in fast mode,
// with its fields at fixed offsets; a null-prototype object is a
// dictionary, and its every field read a hash lookup.
// S2-01: the built-in `DirEntry(name:, path:, info:)`, which `fs.listInfo`
// and `fs.walk` give (compiler/lsc2/carried/fs_listing.lsc), its fields
// in declaration order. Every build has it: it needs no
// capability.
function $dirEntryMake(name, path, info) {
  const o = new $Struct("DirEntry");
  o.name = name;
  o.path = path;
  o.info = info;
  return $ObjectFreeze(o);
}

// S2-02: the built-in `WatchEvent(kind:, path:, from:)`, which a watch's
// `next` gives (jsgen-runtime-watch.js), its fields in declaration order.
// Every build has it: it needs no capability.
function $watchEventMake(kind, path, from) {
  const o = new $Struct("WatchEvent");
  o.kind = kind;
  o.path = path;
  o.from = from;
  return $ObjectFreeze(o);
}

const $structProto = $Struct.prototype;
delete $structProto.constructor;
$ObjectSetPrototypeOf($structProto, null);
$ObjectFreeze($structProto);

const $stampKindOf = $Struct.kindOf;

// The base of the stamp classes (`$TupleStamp`, `$IfaceStamp`,
// `$BytesStamp`, the handle stamps): its constructor returns the object it
// is given, so a derived constructor defines its private field on that
// object itself. Each class is bound only in this runtime, and a class's
// `prototype` is a non-writable own property, so `super(o)` runs only the
// runtime's code.
class $StampBase {
  constructor(o) {
    return o;
  }
}

// `true` when `v` is some struct built by this module.
function $isAnyStruct(v) {
  return $stampKindOf(v) !== undefined;
}

function $weakMapGet(m, k) {
  return $apply($weakMapGetFn, m, [k]);
}

function $weakMapSet(m, k, v) {
  return $apply($weakMapSetFn, m, [k, v]);
}

function $weakMapHas(m, k) {
  return $apply($weakMapHasFn, m, [k]);
}

// S1-01: the I/O failures' kinds, by the code native's runtime gives
// (compiler/lsc2/io_kinds.lsc, `ioKinds`).
const $ioKinds = $ObjectFreeze([
  "other",
  "notFound",
  "exists",
  "permission",
  "sandbox",
  "isDir",
  "notDir",
  "notEmpty",
  "isLink",
  "crossDevice",
  "unsupported",
  "invalid",
  "tooLarge",
  "timedOut",
  "refused",
  "closed",
  "unreachable",
  "addressInUse",
  "hostNotFound",
  "invalidData",
  "uncertain",
  "secretInOutput",
]);

// The `IoError` family's member for each kind, in `$ioKinds`'s order
// (compiler/lsc2/io_kinds.lsc, `ioMembers`), and each
// kind's member by its word.
const $ioMembers = $ObjectFreeze([
  "OtherIoError",
  "NotFoundError",
  "ExistsError",
  "PermissionError",
  "SandboxError",
  "IsDirError",
  "NotDirError",
  "NotEmptyError",
  "IsLinkError",
  "CrossDeviceError",
  "UnsupportedError",
  "InvalidError",
  "TooLargeError",
  "TimedOutError",
  "RefusedError",
  "ClosedError",
  "UnreachableError",
  "AddressInUseError",
  "HostNotFoundError",
  "InvalidDataError",
  "UncertainError",
  "SecretInOutputError",
]);
const $ioMemberOfKind = (() => {
  const o = { __proto__: null };
  for (let i = 0; i < $ioKinds.length; i++) o[$ioKinds[i]] = $ioMembers[i];
  return $ObjectFreeze(o);
})();
const $ioMemberNames = (() => {
  const o = { __proto__: null };
  for (let i = 0; i < $ioMembers.length; i++) o[$ioMembers[i]] = true;
  return $ObjectFreeze(o);
})();

// The kind of each message a runtime gives, as native reads a message with
// code 0 (compiler/lsc2/io_kinds.lsc, `ioMessageKinds`;
// tests/node_native_tables.rs holds the two together). Any other message is
// "other".
const $ioKindTexts = $ObjectFreeze([
  ["permission denied", "permission"],
  ["I/O failed", "other"],
  ["file I/O failed", "other"],
  ["out of memory budget", "tooLarge"],
  ["too many open files", "other"],
  ["not found", "notFound"],
  ["the path is empty", "notFound"],
  ["already exists", "exists"],
  ["is a directory", "isDir"],
  ["mode must be in 0..0o777", "invalid"],
  ["not empty", "notEmpty"],
  ["not a directory", "notDir"],
  ["not a link", "invalid"],
  ["is a symbolic link", "isLink"],
  ["on another file system", "crossDevice"],
  ["not supported by the file system", "unsupported"],
  ["a temporary name prefix cannot contain / or NUL", "invalid"],
  ["timed out", "timedOut"],
  ["the socket path is a symbolic link", "isLink"],
  ["the TCP listener port must be between 1 and 65535", "invalid"],
  ["not a regular file", "invalid"],
  ["the source and the destination are the same file", "invalid"],
  ["the time must be in 0..8589934591999 milliseconds", "invalid"],
  ["the file handle is closed", "closed"],
  ["the file handle is read-only", "invalid"],
  ["a negative offset or length", "invalid"],
  ["a lock's length must be positive", "invalid"],
  ["a lock's range ends past the largest offset", "invalid"],
  ["sync is disabled under node --permission", "unsupported"],
  ["uncertain: input/output error (EIO)", "uncertain"],
  ["uncertain: interrupted system call (EINTR)", "uncertain"],
  ["the directory handle is closed", "closed"],
  ["the directory handle is read-only", "invalid"],
  ["not a single name", "invalid"],
  ["the file was made, but its owner or group could not be set", "permission"],
  ["I/O failed: operation not permitted (EPERM)", "permission"],
  ["I/O failed: no such file or directory (ENOENT)", "notFound"],
  ["I/O failed: input/output error (EIO)", "other"],
  ["I/O failed: cannot allocate memory (ENOMEM)", "other"],
  ["I/O failed: permission denied (EACCES)", "permission"],
  ["I/O failed: not a directory (ENOTDIR)", "notDir"],
  ["I/O failed: invalid argument (EINVAL)", "invalid"],
  ["I/O failed: too many open files in system (ENFILE)", "other"],
  ["I/O failed: too many open files (EMFILE)", "other"],
  ["I/O failed: read-only file system (EROFS)", "other"],
  ["I/O failed: broken pipe (EPIPE)", "closed"],
  ["I/O failed: too many levels of symbolic links (ELOOP)", "isLink"],
  ["I/O failed: protocol not supported (EPROTONOSUPPORT)", "unsupported"],
  ["I/O failed: address family not supported (EAFNOSUPPORT)", "unsupported"],
  ["I/O failed: address already in use (EADDRINUSE)", "addressInUse"],
  ["I/O failed: cannot assign requested address (EADDRNOTAVAIL)", "other"],
  ["I/O failed: network is down (ENETDOWN)", "unreachable"],
  ["I/O failed: network is unreachable (ENETUNREACH)", "unreachable"],
  ["I/O failed: software caused connection abort (ECONNABORTED)", "closed"],
  ["I/O failed: connection reset by peer (ECONNRESET)", "closed"],
  ["I/O failed: transport endpoint is not connected (ENOTCONN)", "closed"],
  ["I/O failed: connection timed out (ETIMEDOUT)", "timedOut"],
  ["I/O failed: no buffer space available (ENOBUFS)", "other"],
  ["I/O failed: connection refused (ECONNREFUSED)", "refused"],
  ["I/O failed: no route to host (EHOSTUNREACH)", "unreachable"],
  ["no home directory: HOME is not set and the account has none", "notFound"],
  ["no config directory: no XDG_CONFIG_HOME and no home directory", "notFound"],
  ["a name is not UTF-8", "invalidData"],
  ["mode must be in 0..0o7777", "invalid"],
  ["an owner or group id must be in 0..4294967294", "invalid"],
  ["invalid user: /etc/passwd has no such name", "invalid"],
  ["invalid group: /etc/group has no such name", "invalid"],
  ["a secret reached standard output: refused", "secretInOutput"],
]);

const $ioKindByText = (() => {
  const o = { __proto__: null };
  for (let i = 0; i < $ioKindTexts.length; i++) o[$ioKindTexts[i][0]] = $ioKindTexts[i][1];
  return $ObjectFreeze(o);
})();

// S1-17: `env.platform` and `env.machine`, which need no capability: the
// OS and CPU node runs on, read once at load, with native's names. A
// native build fixes them when it compiles; node names x86_64 `x64`, and
// any other OS or CPU keeps node's name.
const $envPlatform = (() => {
  const p = globalThis.process;
  const v = p !== null && typeof p === "object" ? p.platform : undefined;
  return typeof v === "string" ? v : "unknown";
})();
const $envMachine = (() => {
  const p = globalThis.process;
  const v = p !== null && typeof p === "object" ? p.arch : undefined;
  return v === "x64" ? "x86_64" : typeof v === "string" ? v : "unknown";
})();

function $ioKindOf(message) {
  const kind = typeof message === "string" ? $ioKindByText[message] : undefined;
  return kind === undefined ? "other" : kind;
}

// An `IoError`: the member of `kind` (`OtherIoError` when it names none),
// with `message` and `path` (`null` when it names none), in their
// declared order, as native's `@lsc.io_error` builds it.
function $ioErrorMake(message, kind, path) {
  const name = kind === undefined ? undefined : $ioMemberOfKind[kind];
  const o = new $Struct(name === undefined ? "OtherIoError" : name);
  o.message = message;
  o.path = path === undefined ? null : path;
  return $ObjectFreeze(o);
}

// `true` when `v` is one of the built-in `IoError` members.
function $isIoError(v) {
  const name = $stampKindOf(v);
  return typeof name === "string" && $ioMemberNames[name] === true;
}

// A runtime failure's `IoError`: of `kind` when given, else of its
// message's (`$ioKindOf`), as native's code 0 is.
function $ioFailure(message, kind) {
  return $ioErrorMake(message, kind === undefined ? $ioKindOf(message) : kind);
}

// A narrowing's refusal (`fs.under`, `proc.only`, `net.only`, ...):
// "permission denied", as the system's EACCES is, but of kind "sandbox".
function $ioSandbox() {
  return $ioErrorMake("permission denied", "sandbox");
}

// `e` with `path`, for a call whose operand names one (jsgen's
// `capability_operation`): a value that is no `IoError`, or one that
// already names a path, is `e` unchanged.
function $ioPathed(e, path) {
  if (!$isIoError(e) || e.path !== null) return e;
  const o = new $Struct($stampKindOf(e));
  o.message = e.message;
  o.path = path;
  return $ObjectFreeze(o);
}

// `true` when `v` is a struct of type `name` built by this module.
function $isStruct(v, name) {
  return $stampKindOf(v) === name;
}

// lsc/regex's `compile` (slot 0) and `compileBacktracking` (slot 1) keep
// what they return by the pattern's text (compiler/lsc2/js.lsc's
// `jsKeptSlot`). Each slot's map holds at most `$KEEP_MAX` patterns,
// the one used last at its end: a hit moves its pattern there, and a new
// pattern past the bound drops the map's first, the one used longest ago.
// A pattern longer than `$KEEP_KEY_MAX` UTF-16 units is never kept. What
// is kept is bounded by its size too, since a short pattern can compile to
// a long program (`(?:a{1000}){49}0`, 16 bytes, is about 49,000
// instructions): each kept value weighs the slots it holds (`$keepWeight`),
// with its pattern, one weighing more than `$KEEP_ENTRY_MAX` is never kept,
// and the two maps together hold at most `$KEEP_WEIGHT_MAX`. The weight is
// of all the keep holds alive, since a pattern is copied before the body
// reads it (`$keepFlat`) and a hit keeps the copy as its key: no kept
// string points into a string the program passed in. Measured on node
// 26.4, a slot of a kept regex took 18.7 to 24.3 bytes of heap (Nov 9:
// long programs, many classes, small patterns, long two-byte patterns,
// short group names), so the bound held about 12.7 MB; that is a measure
// of those shapes, not a worst case. The maps
// never leave this runtime,
// and each of their methods is the one captured at load, called through
// `$apply`.
const $KEEP_MAX = 256;
const $KEEP_KEY_MAX = 4096;
const $KEEP_ENTRY_MAX = 131072;
const $KEEP_WEIGHT_MAX = 524288;
const $keptMaps = [new $MapCtor(), new $MapCtor()];
let $keptWeight = 0;

// The value kept for `key` in `slot`, moved to the end, or `undefined`. The
// entry goes back under the key it was kept by (`entry.k`, the keep's own
// copy), never the caller's `key`, which may point into a longer string.
function $keepGet(slot, key) {
  const kept = $keptMaps[slot];
  const entry = $apply($mapGetFn, kept, [key]);
  if (entry === undefined) return undefined;
  $apply($mapDeleteFn, kept, [key]);
  $apply($mapSetFn, kept, [entry.k, entry]);
  return entry.v;
}

// `key` in a string of its own, which a kept value may point into: on V8 a
// piece of 13 or more UTF-16 units cut from a longer string (`slice`,
// `split`, `lines`) holds the whole of it alive, as a string made by `+`
// holds its parts. The keep holds the pattern as its key, as the struct's
// `pattern` and through the group names cut from it, so without the copy
// it could hold a whole request body or file for each pattern: on node 22
// four patterns cut from 8 MiB strings held 33.6 MB (Nov 9,
// tests/node_regex_kept.rs's `CUT`). Node 26.4's V8 swaps a string used as
// a `Map` key for a copy of its own, so there the copy only makes sure of
// what that already did; no engine has to. Each unit
// is read with the captured `charCodeAt` and the copy made by the captured
// `String.fromCharCode`, which makes a new flat string. A key longer than
// `$KEEP_KEY_MAX` is never kept, and comes back as it is.
function $keepFlat(key) {
  const n = key.length;
  if (n > $KEEP_KEY_MAX) return key;
  const units = new $Array(0);
  for (let i = 0; i < n; i++) $listSet(units, i, $apply($charCodeAtFn, key, [i]));
  return $apply($fromCharCodeFn, $String, units);
}

// How many slots `v` holds: one for each value (`v` itself, each list
// element and each struct field), two more for each list's and struct's
// own header, and one more for each 8 UTF-16 units of a string; or
// `Infinity` once past `limit`, deeper than 32, at a function, whose
// closure could hold anything, or at any object that is neither a list nor
// a struct. A struct's fields are its own enumerable
// properties and its prototype holds none, so `for...in` visits each once
// and runs no code a page could have changed.
function $keepWeight(v, limit) {
  let total = 0;
  const walk = (x, depth) => {
    if (total > limit || depth > 32) {
      total = Infinity;
      return;
    }
    total += 1;
    if (typeof x === "string") {
      total += x.length >>> 3;
      return;
    }
    if (typeof x === "function") {
      total = Infinity;
      return;
    }
    if (x === null || typeof x !== "object") return;
    if ($isArray(x)) {
      total += 2;
      for (let i = 0; i < x.length && total <= limit; i++) walk(x[i], depth + 1);
      return;
    }
    if ($stampKindOf(x) === undefined) {
      total = Infinity;
      return;
    }
    total += 2;
    let k;
    for (k in x) {
      if (total > limit) break;
      walk(x[k], depth + 1);
    }
  };
  walk(v, 0);
  return total > limit ? Infinity : total;
}

// Drops the entry of `slot` used longest ago, and gives whether it had
// one. `Map.prototype.forEach` visits keys in the order they went in, so
// its first visit is the one to drop; it reads no iterator a page could
// have changed.
function $keepDrop(slot) {
  const kept = $keptMaps[slot];
  let first = undefined;
  let found = false;
  $apply($mapForEachFn, kept, [
    (_, k) => {
      if (!found) {
        found = true;
        first = k;
      }
    },
  ]);
  if (!found) return false;
  const entry = $apply($mapGetFn, kept, [first]);
  $apply($mapDeleteFn, kept, [first]);
  $keptWeight -= entry.w;
  return true;
}

// Freezes each list in `x`, a value `$keepWeight` has walked (lists and
// structs, at most 32 deep), as each struct already is. A kept value is
// shared by every caller after. A library's exports hand the host copies
// of the lists in a result (`$sealOut`, and `plain_result_out` for a
// synchronous one), so this guards the keep against any route that would
// hand out a kept regex uncopied: host code that changed its lists would
// change what the library's next `compile` of that pattern gives.
// LightScript code never changes a kept list in place: a binding's own
// copy is made first (`$listOwn`).
function $keepFreeze(x) {
  if (x === null || typeof x !== "object") return;
  if ($isArray(x)) {
    $ObjectFreeze(x);
    for (let i = 0; i < x.length; i++) $keepFreeze(x[i]);
    return;
  }
  let k;
  for (k in x) $keepFreeze(x[k]);
}

// `v`, the body's value for `key` (`$keepFlat`'s copy), kept in `slot`
// first, with each list in it frozen (`$keepFreeze`), when it is a struct
// of `kind` (the function's success, never an error), `key` is short
// enough and `v` and `key` together weigh at most `$KEEP_ENTRY_MAX`.
// Entries used longest ago go first: from `slot` while it holds
// `$KEEP_MAX`, then from `slot` and after it the other map while the two
// weigh too much.
function $keepPut(slot, key, kind, v) {
  if ($stampKindOf(v) !== kind || key.length > $KEEP_KEY_MAX) return v;
  const w = $keepWeight(v, $KEEP_ENTRY_MAX) + 1 + (key.length >>> 3);
  if (w > $KEEP_ENTRY_MAX) return v;
  $keepFreeze(v);
  const kept = $keptMaps[slot];
  const old = $apply($mapGetFn, kept, [key]);
  if (old !== undefined) {
    $apply($mapDeleteFn, kept, [key]);
    $keptWeight -= old.w;
  }
  while ($apply($mapSizeGetter, kept, []) >= $KEEP_MAX) {
    if (!$keepDrop(slot)) break;
  }
  while ($keptWeight + w > $KEEP_WEIGHT_MAX) {
    if (!$keepDrop(slot) && !$keepDrop(1 - slot)) break;
  }
  $apply($mapSetFn, kept, [key, { __proto__: null, k: key, v, w }]);
  $keptWeight += w;
  return v;
}

function $unsupported(what) {
  throw new $ErrorCtor(`${what}: not yet on the node target`);
}

// ---------------------------------------------------------------------
// Integers. Every LightScript integer is either a JS `number` (its sound
// range fits in +-(2**53-1)) or a `bigint` (section 3.1). `safe` below is
// `true` when the *result* representation is `number`.
// ---------------------------------------------------------------------

function $big(v) {
  return typeof v === "bigint" ? v : $BigInt(v);
}

// An `int | null` from `a ?: b` whose fallback may be `null` (jsgen.rs's
// `Coalesce`): the integer takes the result's representation, and `null`
// stays `null`.
function $bigOrNull(v) {
  return v === null ? null : $BigInt(v);
}

function $numberOrNull(v) {
  return v === null ? null : $Number(v);
}

// `BigInt.asIntN`/`asUintN`, captured at load: two's complement to a
// width in one call, which V8 compiles inline for 64 bits.
const $bigAsIntN = $BigInt.asIntN;
const $bigAsUintN = $BigInt.asUintN;

function $intMin(bits, signed) {
  return signed ? -(1n << $BigInt(bits - 1)) : 0n;
}

function $intMax(bits, signed) {
  return signed ? (1n << $BigInt(bits - 1)) - 1n : (1n << $BigInt(bits)) - 1n;
}

// The explicit `saturate` and `checked` forms the compiler lowers inline
// (js_gen.lsc), against the type's bounds as literals. Each works
// on two `number`s or two `bigint`s alike: `<` and `>` are operators, which
// make no property lookup.
function $clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function $clampLo(v, lo) {
  return v < lo ? lo : v;
}

function $clampHi(v, hi) {
  return v > hi ? hi : v;
}

// Integer `a.min(b)`, `a.max(b)` and `x.abs()`, on two `number`s or two
// `bigint`s. `abs` of a `number` never gives `-0`: zero is not negative.
function $least(a, b) {
  return b < a ? b : a;
}

function $greatest(a, b) {
  return b > a ? b : a;
}

function $magnitude(v) {
  return v < 0 ? -v : v;
}

// S2-15: integer `x.pow(n, mode)`, as native's `int_pow` gives it, for a
// `number` or `bigint` `x` and `n` (`n` proven not negative). `wrap`, and
// no mode, where the checker proved the power fits, square in `bigint`,
// keeping the low `bits` bits at each step. `saturate` and `checked`
// multiply up the exact power, which grows in magnitude from step to
// step once `|x| >= 2`, so it overflows at the first step out of range,
// within 129 steps. The overflow is the type's bound of the power's sign,
// or `null`.
function $intPow(x, n, bits, signed, mode, outSafe) {
  let base = $BigInt(x);
  let k = $BigInt(n);
  let out;
  if (mode === "wrap") {
    const fit = signed ? (v) => $bigAsIntN(bits, v) : (v) => $bigAsUintN(bits, v);
    out = fit(1n);
    while (k > 0n) {
      if ((k & 1n) === 1n) out = fit(out * base);
      k >>= 1n;
      if (k > 0n) base = fit(base * base);
    }
  } else if (base === 0n || base === 1n) {
    out = k === 0n ? 1n : base;
  } else if (base === -1n) {
    out = (k & 1n) === 1n ? -1n : 1n;
  } else {
    const lo = $intMin(bits, signed);
    const hi = $intMax(bits, signed);
    out = 1n;
    for (; k > 0n; k -= 1n) {
      out *= base;
      if (out < lo || out > hi) {
        if (mode === "checked") return null;
        out = base < 0n && ($BigInt(n) & 1n) === 1n ? lo : hi;
        break;
      }
    }
  }
  return outSafe ? $Number(out) : out;
}

// S2-15: `x.remEuclid(d)` on two `number`s or two `bigint`s, `d` not 0:
// the remainder in `0..|d| - 1`. A `number` result adds 0, so a `-0` from
// `%` is `0`.
function $remEuclid(a, d) {
  const r = a % d;
  if (typeof r === "bigint") return r < 0n ? r + (d < 0n ? -d : d) : r;
  return r < 0 ? r + $mathAbs(d) : r + 0;
}

// S2-15: `countOnes()`, `leadingZeros()` and `trailingZeros()` of a value of
// a `bits`-wide integer type (`kind` 0, 1 and 2), as a `number`: on its
// two's complement bits, as native's `ctpop`, `ctlz` and `cttz`. A type
// of 32 bits or less, held in a `number`, counts in 32-bit operators.
function $bitCount(x, bits, kind) {
  if (typeof x === "number" && bits <= 32) {
    const u = bits === 32 ? x >>> 0 : (x & ((1 << bits) - 1)) >>> 0;
    if (kind === 1) return $mathClz32(u) - (32 - bits);
    if (kind === 2) return u === 0 ? bits : 31 - $mathClz32((u & -u) >>> 0);
    let v = u - ((u >>> 1) & 0x55555555);
    v = (v & 0x33333333) + ((v >>> 2) & 0x33333333);
    v = (v + (v >>> 4)) & 0x0f0f0f0f;
    v += v >>> 8;
    return (v + (v >>> 16)) & 0x3f;
  }
  let v = $bigAsUintN(bits, $BigInt(x));
  if (kind === 0) {
    let count = 0;
    for (; v !== 0n; v &= v - 1n) count += 1;
    return count;
  }
  if (v === 0n) return bits;
  let count = 0;
  if (kind === 1) {
    for (let top = 1n << $BigInt(bits - 1); (v & top) === 0n; top >>= 1n) count += 1;
  } else {
    for (; (v & 1n) === 0n; v >>= 1n) count += 1;
  }
  return count;
}

// M27: the `bigint` `n / d`, for a `d` above zero, rounded by `mode`:
// "truncate", "floor", "ceil", or "round", half away from zero, as a
// float's `round` is (`x.to(s, round)`, codegen/units.rs).
function $divRound(n, d, mode) {
  const q = n / d;
  const r = n % d;
  switch (mode) {
    case "floor":
      return r < 0n ? q - 1n : q;
    case "ceil":
      return r > 0n ? q + 1n : q;
    case "round":
      return 2n * r >= d ? q + 1n : 2n * r <= -d ? q - 1n : q;
    default:
      return q;
  }
}

// M28: the text of money, `v` minor units (a `number` or a `bigint`) of
// the currency `code` of `places` decimal places: `100000.00 usd`,
// `-0.05 usd`, `500 jpy` (codegen/money.rs, `money_text`).
function $moneyText(v, places, code) {
  let n = $BigInt(v);
  const negative = n < 0n;
  if (negative) n = -n;
  const digits = $String(n);
  const count = digits.length;
  let out = negative ? "-" : "";
  if (places === 0) {
    out += digits;
  } else {
    // At least one digit before the `.`, and `places` after it.
    const whole = count - places;
    if (whole <= 0) out += "0";
    for (let i = 0; i < whole; i++) out += digits[i];
    out += ".";
    for (let i = whole; i < count; i++) out += i < 0 ? "0" : digits[i];
  }
  return out + " " + code;
}

// M28: `x.mulRatio(n, d, mode)`, all `bigint`s with `d` above 0: `x * n /
// d` rounded by "halfEven", "halfUp", "down" (toward zero) or "up" (away
// from zero) (codegen/money.rs, `money_mul_ratio`).
function $mulRatio(x, n, d, mode) {
  const product = x * n;
  const q = product / d;
  const r = product % d;
  if (r === 0n) return q;
  const sign = r < 0n ? -1n : 1n;
  const twice = 2n * (r < 0n ? -r : r);
  switch (mode) {
    case "down":
      return q;
    case "up":
      return q + sign;
    case "halfUp":
      return twice >= d ? q + sign : q;
    default:
      return twice > d || (twice === d && q % 2n !== 0n) ? q + sign : q;
  }
}

// M28: `x.split(n)`, `bigint`s with `n` above 0: `n` parts of `x / n`, the
// first `|x % n|` one minor unit further from zero, so they add up to `x`
// (codegen/money.rs, `money_split`).
function $moneySplit(x, n) {
  const q = x / n;
  const r = x % n;
  const step = r < 0n ? -1n : 1n;
  const more = r < 0n ? -r : r;
  const parts = new $Array(0);
  let at = 0;
  for (let i = 0n; i < n; i++) $listSet(parts, at++, i < more ? q + step : q);
  return parts;
}

function $inRange(v, lo, hi) {
  return v < lo || v > hi ? null : v;
}

// `$inRange` for a `number` result of a `bigint` operation, and back.
function $inRangeNumber(v, lo, hi) {
  return v < lo || v > hi ? null : $Number(v);
}

function $inRangeBig(v, lo, hi) {
  return v < lo || v > hi ? null : $BigInt(v);
}

// The value's two's-complement bit pattern, as an unsigned integer in
// [0, 2**bits).
function $bitsEncode(v, bits) {
  return $bigAsUintN(bits, v);
}

// The reverse of `$bitsEncode`: a bit pattern back to its signed or
// unsigned decimal value.
function $bitsDecode(u, bits, signed) {
  return signed ? $bigAsIntN(bits, u) : u;
}

function $narrow(v, safe) {
  return safe ? $Number(v) : v;
}

function $wrapInt(v, bits, signed, safe) {
  return $narrow(signed ? $bigAsIntN(bits, v) : $bigAsUintN(bits, v), safe);
}

function $satInt(v, bits, signed, safe) {
  const lo = $intMin(bits, signed);
  const hi = $intMax(bits, signed);
  const clamped = v < lo ? lo : v > hi ? hi : v;
  return $narrow(clamped, safe);
}

function $checkedInt(v, bits, signed, safe) {
  const lo = $intMin(bits, signed);
  const hi = $intMax(bits, signed);
  if (v < lo || v > hi) return null;
  return $narrow(v, safe);
}

function $roundInt(v, bits, signed, mode, safe) {
  if (mode === "wrap") return $wrapInt(v, bits, signed, safe);
  if (mode === "saturate") return $satInt(v, bits, signed, safe);
  return $checkedInt(v, bits, signed, safe);
}

// A `number` operand of a type at most 32 bits wide takes the host's own
// 32-bit operators: `ToInt32`/`ToUint32` reduce an integer modulo 2**32
// exactly, so they give the same low bits as the `bigint` route, and
// `$bitsFast` decodes those bits to the value native returns. The
// `bigint` route stays for wider types and for `bigint` operands.
// `$bitsFast` picks only by the type (`bits`, `signed`), never by the
// value: a narrow signed type sign-extends by shifting its bits to
// the top and back, as the inline form does (js_gen.lsc).
function $bitsFast(r, bits, signed) {
  if (bits === 32) return signed ? r | 0 : r >>> 0;
  if (signed) return (r << (32 - bits)) >> (32 - bits);
  return r & (2 ** bits - 1);
}

function $bitsFastable(a, b, bits, safe) {
  return safe && bits <= 32 && typeof a === "number" && typeof b === "number";
}

function $bitAnd(a, b, bits, signed, safe) {
  if ($bitsFastable(a, b, bits, safe)) return $bitsFast(a & b, bits, signed);
  const u = $bitsEncode($big(a), bits) & $bitsEncode($big(b), bits);
  return $narrow($bitsDecode(u, bits, signed), safe);
}

function $bitOr(a, b, bits, signed, safe) {
  if ($bitsFastable(a, b, bits, safe)) return $bitsFast(a | b, bits, signed);
  const u = $bitsEncode($big(a), bits) | $bitsEncode($big(b), bits);
  return $narrow($bitsDecode(u, bits, signed), safe);
}

function $bitXor(a, b, bits, signed, safe) {
  if ($bitsFastable(a, b, bits, safe)) return $bitsFast(a ^ b, bits, signed);
  const u = $bitsEncode($big(a), bits) ^ $bitsEncode($big(b), bits);
  return $narrow($bitsDecode(u, bits, signed), safe);
}

function $bitNot(a, bits, signed, safe) {
  if ($bitsFastable(a, 0, bits, safe)) return $bitsFast(~a, bits, signed);
  const full = 1n << $BigInt(bits);
  const u = full - 1n - $bitsEncode($big(a), bits);
  return $narrow($bitsDecode(u, bits, signed), safe);
}

// M16: a shift by a negative amount, or by at least the bit width, gives
// 0 (or all-ones for `shiftRight` of a negative value, or `null` for
// `checked`).
function $shiftLeft(a, n, bits, signed, mode, safe) {
  const amount = $Number(n);
  if (amount < 0 || amount >= bits) {
    // Native reports every out-of-range count as an overflow, even for 0.
    if (mode === "checked") return null;
    return $narrow(0n, safe);
  }
  if (mode === "wrap" && $bitsFastable(a, 0, bits, safe)) return $bitsFast(a << amount, bits, signed);
  if (mode !== "wrap") {
    // `checked` (and `saturate`) look at the arithmetic value `a * 2**n`,
    // as native does: `(-1).shiftLeft(1)` is `-2`, and `int8 64 << 1`
    // overflows even though its bit pattern still fits 8 bits.
    return $roundInt($big(a) << $BigInt(amount), bits, signed, mode, safe);
  }
  const full = 1n << $BigInt(bits);
  const mask = full - 1n;
  const u = $bitsEncode($big(a), bits);
  const wrapped = (u << $BigInt(amount)) & mask;
  return $narrow($bitsDecode(wrapped, bits, signed), safe);
}

// `a.shiftRight(n)` for a `bits`-wide type, `signed` or not: the floor of
// `a / 2**n`, or for a count outside 0..bits - 1 the sign's fill, 0 or -1.
// It picks only by the type, the representation and the count, never by
// `a`:
// 1. A `number` of a type at most 32 bits wide takes the host's operator:
//    `>>` is exact for an int32 value and `>>>` for a uint32 one, zero
//    included (no integer is `-0`).
// 2. A wider `number` divides by the power of two, which is exact for an
//    integer below 2**53, and its floor is the arithmetic shift.
// 3. A `bigint`, or any count out of range, shifts the `bigint`: by the
//    width, a value of the type leaves only its sign.
function $shiftRight(a, n, bits, signed, safe) {
  const amount = $Number(n);
  const inRange = amount >= 0 && amount < bits;
  if (safe && typeof a === "number" && inRange && bits <= 32) return signed ? a >> amount : a >>> amount;
  if (safe && typeof a === "number" && inRange) return $mathFloor(a / 2 ** amount);
  return $narrow($big(a) >> $BigInt(inRange ? amount : bits), safe);
}

// ---------------------------------------------------------------------
// Floats (M24): `float32`/`float64` both render as a JS `number` (section
// 3.3). Every operation on a `float32` value additionally rounds through
// `$fround` after computing in double precision, matching the
// single-precision arithmetic LLVM emits for it natively -- correct here
// because every helper below either computes an exact result (no
// precision to lose) or goes through a correctly rounded primitive
// (`+`, `-`, `*`, `/`, `sqrt`) for which one extra double-precision step
// before the single final rounding does not change the answer (a double
// carries more than twice float32's 24 significand bits, plus two).
// ---------------------------------------------------------------------

// C's `round()` (round-half-away-from-zero), which every LightScript
// `.round()` matches -- NOT `Math.round`, which rounds half toward
// +Infinity (`Math.round(-2.5) === -2`, but native rounds to `-3`).
function $floatRound(x) {
  if (!$numberIsFinite(x)) return x;
  return x < 0 ? -$mathRound(-x) : $mathRound(x);
}

// IEEE remainder (round-to-nearest, ties-to-even quotient) -- NOT `%`
// (JS's truncating remainder, fmod). `x % y` is exact for finite
// doubles; this turns that truncating remainder into the
// round-to-nearest one by subtracting one more `y` (signed like `x`)
// whenever the truncating remainder overshoots the halfway point, or
// sits exactly on it with an odd quotient.
function $floatRem(x, y) {
  if (!$numberIsFinite(x) || y === 0 || $numberIsNaN(y)) return NaN;
  if (!$numberIsFinite(y)) return x;
  let r = x % y;
  const ay = $mathAbs(y);
  const tworabs = 2 * $mathAbs(r);
  if (tworabs > ay || (tworabs === ay && $MathTrunc(x / y) % 2 !== 0)) {
    r -= (x < 0 ? -1 : 1) * ay;
  }
  return r;
}

// `.isNan()`/.../`.trunc()` (`Method::FloatUnary`; `.bits()` never
// reaches here -- js_gen.lsc compiles it to `$floatToBits`).
function $floatUnary(v, bits, op) {
  let r;
  switch (op) {
    case "isNan":
      return $numberIsNaN(v);
    case "isFinite":
      return $numberIsFinite(v);
    case "isInfinite":
      return !$numberIsFinite(v) && !$numberIsNaN(v);
    case "abs":
      return $mathAbs(v);
    case "sqrt":
      r = $mathSqrt(v);
      break;
    case "floor":
      return $mathFloor(v);
    case "ceil":
      return $mathCeil(v);
    case "round":
      return $floatRound(v);
    case "trunc":
      return $MathTrunc(v);
    default:
      throw new $ErrorCtor(`${op}: not yet on the node target`);
  }
  return bits === 32 ? $fround(r) : r;
}

// `.rem()`/`.min()`/`.max()` (`Method::FloatBinary`).
function $floatBinary(a, b, bits, op) {
  let r;
  switch (op) {
    case "rem":
      r = $floatRem(a, b);
      break;
    case "min":
      return $mathMin(a, b);
    case "max":
      return $mathMax(a, b);
    default:
      throw new $ErrorCtor(`${op}: not yet on the node target`);
  }
  return bits === 32 ? $fround(r) : r;
}

// `Order.compare` on a float (native `float_compare`): -1n, 0n or 1n by
// `-inf < ... < -0.0 < 0.0 < ... < inf < NaN`, where every NaN equals
// every other. A NaN's sign and payload differ by CPU and V8 may
// drop them, so the order never reads them, on any target.
function $floatCompare(a, b) {
  if (a < b) return -1n;
  if (a > b) return 1n;
  if (a === b) {
    if (a !== 0) return 0n;
    // Signed zeros: `1 / -0` is `-inf`.
    const aNegative = 1 / a < 0;
    return aNegative === 1 / b < 0 ? 0n : aNegative ? -1n : 1n;
  }
  const aNan = a !== a;
  return aNan === (b !== b) ? 0n : aNan ? 1n : -1n;
}

// `math.pi`/`math.e` (`Method::FloatConstant`).
function $floatConstant(name, bits) {
  const v = name === "pi" ? $mathPI : $mathE;
  return bits === 32 ? $fround(v) : v;
}

// `10 ** n` as a `bigint`, for `n >= 0` (BigInt `**` is an operator, not
// a property lookup).
function $pow10(n) {
  return 10n ** $BigInt(n);
}

// Set by `$floatDecompose`: a finite, positive float is exactly
// `$fdM * 2 ** $fdE`, where `$fdM` is its integer significand at its OWN
// width (24 bits for float32, 53 for float64; fewer for a subnormal) and
// `2 ** $fdE` its unit in the last place. `$fdBoundary` is true when the
// value is a power of two above the smallest normal, whose next-lower
// neighbor is only half an ulp away. Module-level slots rather than a
// returned array: destructuring would consult the (patchable)
// `Array.prototype[Symbol.iterator]`.
let $fdM = 0n;
let $fdE = 0;
let $fdBoundary = false;

function $floatDecompose(magnitude, bits) {
  // The private `Float64Array` of `$floatToBits` (jsgen-runtime-bytes.js):
  // no float passes through an argument array.
  $f64Slot[0] = magnitude;
  const hi = $f64Words[$f64Hi];
  const lo = $f64Words[$f64Lo];
  const biased = (hi >>> 20) & 0x7ff;
  let m = $BigInt(hi & 0xfffff) * 4294967296n + $BigInt(lo);
  let e = -1074;
  if (biased !== 0) {
    m += 4503599627370496n;
    e = biased - 1075;
  }
  if (bits === 32) {
    // Every float32 value, subnormals included, is a normal double, so
    // `biased - 1023` is its exact floor(log2); its own float32 ulp is
    // `2 ** (log2 - 23)`, or the fixed subnormal `2 ** -149`. The shift
    // drops only zero bits: the value is exactly representable there.
    const log2 = biased - 1023;
    const e32 = log2 >= -126 ? log2 - 23 : -149;
    m >>= $BigInt(e32 - e);
    e = e32;
    $fdBoundary = m === 8388608n && e > -149;
  } else {
    $fdBoundary = m === 4503599627370496n && e > -1074;
  }
  $fdM = m;
  $fdE = e;
}

// Whether the decimal `q * 10 ** t` reads back (round to nearest, ties to
// even, exactly as `strtod`/`strtof` do) as the value `$floatDecompose`
// last described. Works in units of a quarter ulp, so both rounding
// boundaries are integers: the value is `4M`, the upper midpoint `4M + 2`,
// the lower one `4M - 2` (or `4M - 1` at a power-of-two boundary). A
// midpoint itself rounds to the neighbor with the even significand, so it
// belongs to this value exactly when `M` is even. Every comparison is
// exact `bigint` arithmetic; nothing here rounds.
function $roundsBack(q, t) {
  let cn = q;
  let cd = 1n;
  if (t >= 0) cn *= $pow10(t);
  else cd *= $pow10(-t);
  const shift = 2 - $fdE;
  if (shift >= 0) cn <<= $BigInt(shift);
  else cd <<= $BigInt(-shift);
  const center = $fdM * 4n;
  const lo = (center - ($fdBoundary ? 1n : 2n)) * cd;
  const hi = (center + 2n) * cd;
  if (($fdM & 1n) === 0n) return lo <= cn && cn <= hi;
  return lo < cn && cn < hi;
}

// Whether the positive float64 `magnitude` is a power of two above the
// smallest normal (`$fdBoundary` at width 64), from its bits alone: no
// fraction bits, and a biased exponent of 2 or more.
function $f64IsBoundary(magnitude) {
  $f64Slot[0] = magnitude;
  const hi = $f64Words[$f64Hi];
  return (hi & 0xfffff) === 0 && $f64Words[$f64Lo] === 0 && hi >>> 20 > 1;
}

// Whether this host's shortest printer is the one `$floatText`'s fast path
// relies on (below), checked once, at load, on values where a printer that
// is merely shortest, rounds a tie up, leaves out an interval's end or lays
// its text out otherwise would differ: 595737315082324.25 lies exactly
// halfway between two shortest texts, and the even one ends in 2; 3 and 9
// times 2^-1074 each have two shortest texts that read back, and the closer
// one is the higher (1.5e-323) and the lower (4.4e-323) one; and 1e23 is
// exactly the midpoint between the float it names and the next one up,
// and reads back as it, whose significand is even. A host that fails takes
// the exact search for every value. tests/node_numbers_text.rs checks that
// node passes.
const $floatShortestOk =
  $apply($toExponentialFn, 595737315082324.25, []) === "5.957373150823242e+14" &&
  $apply($toExponentialFn, 1.5e-323, []) === "1.5e-323" &&
  $apply($toExponentialFn, 4.4e-323, []) === "4.4e-323" &&
  $apply($toExponentialFn, 1e23, []) === "1e+23" &&
  $apply($toExponentialFn, 1e21, []) === "1e+21" &&
  $apply($toExponentialFn, 0.30000000000000004, []) === "3.0000000000000004e-1";

// Renders a float exactly as native's printer does (`lsc_float_bytes`,
// runtime/numbers.lsc): the shortest decimal that round-trips back to the
// same `float32`/`float64` bit pattern, formatted with native's own
// fixed/exponential rules -- never JS's own `String(number)`, which picks
// a different exponential threshold and never writes a trailing `.0`.
//
// Native takes the correctly rounded `p`-digit decimal (the value's EXACT
// binary expansion rounded half to even) at the least `p`, from 1 up, that
// reads back as the same value. The exact search below does just that:
// each candidate's digits come from `bigint` arithmetic on the value's own
// significand and exponent (`$floatDecompose`), rounded half to even by
// hand, and the round-trip test is exact too (`$roundsBack`), never a
// `Number(...)`/`Math.fround` reparse. It costs 7 to 45 µs a call under
// node 22 (Nov 8 2026), so a float64 takes a fast path where it gives the
// same digits, at under 1 µs.
//
// The fast path reads the digits and exponent of `toExponential()` with no
// argument: the shortest decimal that reads back, the closest one to the
// value when there are several, and the one with the even last digit at a
// tie (ECMA-262's recommended rule, which V8 follows through
// double-conversion's shortest mode; `$floatShortestOk` checks the host,
// whatever its engine). Those are native's digits
// whenever the value's rounding interval is symmetric, as it is for every
// float64 but a power of two above the smallest normal:
// 1. Native's candidate at precision `p` is the closest decimal of at most
//    `p` significant digits: it is the closest point of the `p`-digit grid
//    of the value's decade, and any decimal outside the decade is farther
//    than the decade's ends, which are on that grid.
// 2. A decimal reads back exactly when it lies in the value's rounding
//    interval, which is symmetric about the value and closed at both ends
//    or open at both. So when any decimal of at most `p` digits reads
//    back, the closest one does, and native's `p` is the shortest length.
// 3. The shortest decimals then have exactly `p` digits (one with fewer
//    would have read back at a smaller `p`), so both printers take the
//    closest `p`-digit decimal, and at a tie both take the even last digit.
// At a power of two the interval's lower half is half as wide, so a
// farther decimal above the value can read back where the closer one below
// cannot, and the shortest printer then differs from native (on 46 of the
// 2,045 such float64s, under node 26.4). Those take the exact search, and
// so does float32, which JS has no shortest printer for.
// tests/float_text/sample.lsc holds node's text to native's on a large
// sample (tests/node_numbers_text.rs).
//
// V8's `toExponential(p)` with an explicit precision rounds an exact
// decimal tie UP (`595737315082324.25` gives `...324.3` there, `...324.2`
// natively), so nothing here passes one.
function $floatText(value, bits) {
  if ($numberIsNaN(value)) return "NaN";
  if (!$numberIsFinite(value)) return value < 0 ? "-inf" : "inf";
  const negative = value < 0 || (value === 0 && 1 / value === -Infinity);
  if (value === 0) return negative ? "-0.0" : "0.0";
  const magnitude = negative ? -value : value;
  let digits = "";
  let power = 0;
  if (bits !== 32 && $floatShortestOk && !$f64IsBoundary(magnitude)) {
    // `d.ddde+N` or `de-N`: the digits, an optional point after the first,
    // then `e`, a sign and the exponent. Indexing a string primitive and
    // its `length` read no prototype.
    const text = $apply($toExponentialFn, magnitude, []);
    const end = text.length;
    digits = text[0];
    let at = 1;
    if (text[1] === ".") for (at = 2; at < end && text[at] !== "e"; at++) digits += text[at];
    for (let i = at + 2; i < end; i++) power = power * 10 + $Number(text[i]);
    if (text[at + 1] === "-") power = -power;
  } else {
    $floatDecompose(magnitude, bits);
    // The value as the exact fraction `num / den`.
    const num = $fdE >= 0 ? $fdM << $BigInt($fdE) : $fdM;
    const den = $fdE >= 0 ? 1n : 1n << $BigInt(-$fdE);
    // `k` = floor(log10(value)), exactly: an estimate from the binary
    // exponent (never off by more than one), then corrected by exact
    // comparisons against powers of ten.
    let log2 = $fdE;
    for (let t = $fdM; t > 1n; t >>= 1n) log2++;
    let k = $mathFloor(log2 * 0.30102999566398120);
    const atLeastPow10 = (n) => (n >= 0 ? num >= den * $pow10(n) : num * $pow10(-n) >= den);
    while (!atLeastPow10(k)) k--;
    while (atLeastPow10(k + 1)) k++;
    const maxPrecision = bits === 32 ? 9 : 17;
    for (let precision = 1; precision <= maxPrecision; precision++) {
      // `q` = value * 10 ** (precision - 1 - k), rounded half to even: the
      // `precision` significant digits native takes.
      const s = precision - 1 - k;
      const n = s >= 0 ? num * $pow10(s) : num;
      const d = s >= 0 ? den : den * $pow10(-s);
      let q = n / d;
      const twice = (n - q * d) * 2n;
      if (twice > d || (twice === d && (q & 1n) === 1n)) q += 1n;
      let p = k;
      if (q === $pow10(precision)) {
        // Rounding carried into a new leading digit (`9.99...` -> `10.0`).
        q = $pow10(precision - 1);
        p = k + 1;
      }
      digits = $String(q);
      power = p;
      if ($roundsBack(q, p - precision + 1)) break;
    }
  }
  let count = digits.length;
  while (count > 1 && digits[count - 1] === "0") count--;
  let out = negative ? "-" : "";
  if (power < -6 || power >= 21) {
    out += digits[0];
    if (count > 1) {
      out += ".";
      for (let i = 1; i < count; i++) out += digits[i];
    }
    out += "e";
    let p = power;
    if (p < 0) {
      out += "-";
      p = -p;
    }
    out += $String(p);
  } else if (power < 0) {
    out += "0.";
    for (let i = -1; i > power; i--) out += "0";
    for (let i = 0; i < count; i++) out += digits[i];
  } else {
    for (let i = 0; i <= power; i++) out += i < count ? digits[i] : "0";
    out += ".";
    if (count <= power + 1) out += "0";
    else for (let i = power + 1; i < count; i++) out += digits[i];
  }
  return out;
}

// ---------------------------------------------------------------------
// Strings: byte-length semantics (section 3.9). LightScript strings are
// plain JS strings; only `.length()` needs the UTF-8 byte count.
// ---------------------------------------------------------------------

// The byte count of a `Uint8Array` this runtime just created, read through
// the load-time-captured `length` getter rather than `.length` (item 3),
// since a `Uint8Array` instance has no *own* `length` property -- it is
// always an accessor on the shared `%TypedArray%.prototype`, so a bare
// `.length` read is exactly as vulnerable to a later prototype patch as
// any other method call this file avoids elsewhere.
function $byteLength(u8) {
  return $apply($u8LengthGetter, u8, []);
}

// The element count of any typed array this runtime made, through the same
// captured `%TypedArray%.prototype.length` getter. For a `Uint8Array` it
// equals `$byteLength`; for a `Uint32Array` it is a quarter of the bytes.
function $typedCount(a) {
  return $apply($u8LengthGetter, a, []);
}

// `.length()`: the UTF-8 byte count of `s`, as `TextEncoder` encodes it (a
// lone surrogate, which only a host string such as a DOM value can hold,
// is U+FFFD, 3 bytes). `encodeInto` writes into one buffer kept for this
// and reports the bytes written, so a string of at most `$strLenMost`
// UTF-16 units allocates no byte array: `encode` made one per call, which
// a page that checks every attribute's length paid for in time and
// garbage (measured in a profile). Each unit takes at most 3 bytes, so a
// string fits a buffer of 3 bytes a unit whole. The buffer is made at the
// first call, 1024 units, and doubles to fit a longer string, up to
// `$strLenMost` (192 KiB); a longer string is encoded whole, as before.
// On node 22 and Chrome 155 it beat both `encode` and a walk over the code
// units, through the captured `charCodeAt`, at every length measured
const $strLenMost = 65536;
let $strLenUnits = 0;
let $strLenBytes = null;

function $utf8Length(s) {
  const n = s.length;
  if (n <= $strLenMost) {
    if ($strLenBytes === null || n > $strLenUnits) {
      let units = $strLenBytes === null ? 1024 : $strLenUnits * 2;
      while (units < n) units *= 2;
      $strLenUnits = units;
      $strLenBytes = new $Uint8ArrayCtor(units * 3);
    }
    // `read` and `written` are own data properties of the result object
    // the host makes, so reading them consults no prototype. A string that
    // fits is always read whole.
    const r = $apply($teEncodeIntoFn, $enc, [s, $strLenBytes]);
    if (r.read === n) return r.written;
  }
  return $byteLength($teEncode(s));
}

function $strLen(s, safe) {
  const n = $utf8Length(s);
  return safe ? n : $BigInt(n);
}

// `.compare()` (the built-in `Order` interface, section 3.9's derived
// methods) orders by UTF-8 byte order, which is code-point order -- NOT
// plain JS `<`, which orders by UTF-16 code unit and so disagrees with
// native at a supplementary-plane character (one that needs a surrogate
// pair, U+10000 and above): its code point is larger than any code unit
// in the Basic Multilingual Plane, but its lead surrogate (0xD800-0xDBFF)
// sorts below BMP characters at 0xE000 and above. Walking by code point
// with the built-in captured at load time (section 5.2) avoids both that
// mismatch and any ambient lookup. `Ordering` is `Type::Int` under the
// checker (types.rs), so this takes the same `safe` flag every other
// runtime int helper does, and narrows its -1/0/1 result the same way.
function $strCmp(a, b, safe) {
  const la = a.length;
  const lb = b.length;
  let i = 0;
  let j = 0;
  let result = 0n;
  while (i < la && j < lb) {
    const ca = $codePointAt(a, i);
    const cb = $codePointAt(b, j);
    if (ca !== cb) {
      result = ca < cb ? -1n : 1n;
      break;
    }
    i += ca > 0xffff ? 2 : 1;
    j += cb > 0xffff ? 2 : 1;
  }
  if (result === 0n) {
    if (i < la) result = 1n;
    else if (j < lb) result = -1n;
  }
  return $narrow(result, safe);
}

// ---------------------------------------------------------------------
// Lists: a plain, mutable Array. J1 copies eagerly on aliasing binds
// rather than tracking a shared flag (section 3.7); see docs/j1-js-backend.md.
//
// Every write goes through `$listSet`, never a bare `arr[i] =`: a bracket
// assignment walks the prototype chain looking for an inherited *setter* at
// that index (e.g. `Object.defineProperty(Array.prototype, "3",
// {set(v){...}})`) and, if the patch installed one, calls it instead of
// writing the array's own slot. `defineProperty` always creates or replaces
// `arr`'s *own* data property directly, never consulting the prototype
// chain, so a patched `Array.prototype` cannot intercept it. `$listSet`
// takes a bracket write only for an append it has proved no prototype can
// intercept.
// ---------------------------------------------------------------------

// The lock on an append's path: a page
// (`Kind::Page`) runs `$lockAppendChain()` right after the runtime is
// ready, and a program's `$freezeIntrinsics()` runs it after its own wider
// lock; a library, whose host owns the realm, never does. It checks that
// `Array.prototype`'s prototype is `Object.prototype` and that neither
// holds an own key an index could name, then makes both non-extensible.
// A non-extensible object takes no new key and no new prototype, and
// `Object.prototype`'s prototype is immutable, so from then on no code can
// put a property at an index, data or accessor, on an append's path. The
// existing keys stay as they were: a page's other scripts can still
// replace `Array.prototype.includes`, and only a new key on either object
// fails. `$chainLocked` is true only when the check held and the lock
// took; a key that a script put there before the page loaded leaves it
// false, and every append keeps the checks below (fail closed). It is
// declared with the captures above, before any runtime code can run.

// Whether `proto` holds an own string key that reads as a non-negative
// integer, an index or past one. `+key` and `"" + n` convert primitives
// and run no host code.
function $holdsIndexKey(proto) {
  const keys = $ownKeys(proto);
  for (let i = 0; i < keys.length; i++) {
    const key = keys[i];
    if (typeof key !== "string") continue;
    const n = +key;
    if (n >= 0 && n % 1 === 0 && "" + n === key) return true;
  }
  return false;
}

function $lockAppendChain() {
  const plain =
    $ObjectGetPrototypeOf($ArrayProto) === $ObjectProto &&
    !$holdsIndexKey($ArrayProto) &&
    !$holdsIndexKey($ObjectProto);
  $ObjectPreventExtensions($ArrayProto);
  $ObjectPreventExtensions($ObjectProto);
  $chainLocked = plain && !$ObjectIsExtensible($ArrayProto) && !$ObjectIsExtensible($ObjectProto);
}

// An append (`i === arr.length`) takes a plain bracket write when no
// prototype on the write's path holds a property at `i`; `$listSetSlow`'s
// `defineProperty` is about 20 times slower. Once `$chainLocked` holds,
// none can, and `arr` is a list this runtime made (see "Reading a list
// this runtime made" below), whose prototype is `Array.prototype`; no
// other code holds it to change that. Before the lock, or with none, the
// checks run, and run no host code:
// 1. `arr` and `Array.prototype` have the prototypes captured at load, so
//    no proxy can sit on the path; `Object.prototype`'s own prototype is
//    always null (an immutable-prototype object).
// 2. `i in $ArrayProto` is an ordinary lookup on those two objects, and it
//    finds an index property, data or accessor, on either one.
// 3. `arr` has no own property at its own length.
// So the write defines an own data property on `arr`, as `defineProperty`
// does, and no patched setter can run (section 5.2 item 5). A NaN takes
// `defineProperty`: V8's optimized store into an array of doubles may keep
// a NaN's payload, and tests/node_packages.rs pins the canonical NaN that
// `defineProperty` stores.
//
// A write over an element `arr` already holds takes a plain bracket write
// too: an assignment to an own data property sets it in place and walks no
// prototype, as `defineProperty` would, about 50 times faster. A list this
// runtime made holds only own data properties (see `$listCopy`), so `$hasOwn`
// finding index `i` finds a data property; a hole, as `new $Array(n)` leaves
// one, is not own and takes `$listSetSlow`. `$hasOwn` reads no property and
// runs no host code. A `bigint` index is first read as the `number` it equals,
// as `$listGet` reads it: an index past 2**53 is past any list's end.
function $listSet(arr, i, v) {
  const k = typeof i === "bigint" ? $Number(i) : i;
  if (v === v) {
    if (
      k === arr.length &&
      ($chainLocked ||
        ($ObjectGetPrototypeOf(arr) === $ArrayProto &&
          $ObjectGetPrototypeOf($ArrayProto) === $ObjectProto &&
          !(k in $ArrayProto)))
    ) {
      arr[k] = v;
      return arr;
    }
    if (k >= 0 && k < arr.length && $hasOwn(arr, k)) {
      arr[k] = v;
      return arr;
    }
  }
  return $listSetSlow(arr, i, v);
}

function $listSetSlow(arr, i, v) {
  // `__proto__: null`: a plain `{ value: ... }` literal inherits
  // `Object.prototype`, so a patch installing `Object.prototype.get`
  // makes this descriptor look like it specifies BOTH an accessor and a
  // value/writable attribute (item 4) -- `defineProperty` itself then
  // throws on every list write, since the spec's own validation walks the
  // prototype chain for "get"/"set", not just this object's own keys.
  $ObjectDefineProperty(arr, i, {
    __proto__: null,
    value: v,
    writable: true,
    enumerable: true,
    configurable: true,
  });
  return arr;
}

// A helper that builds a new list with `new $Array(0)` and appends to it in
// a loop pays `$listSet`'s check that `Array.prototype`'s prototype is
// `Object.prototype` on every append, and that one call is most of an
// append's cost on node (about 13.5 of 18 ns on node 26; a bracket write is
// 4 ns). The check guards against host code that put a proxy under
// `Array.prototype`, and only host code can change it. So such a helper
// reads it once, before its loop, as `plain = $chainPlain()`, and appends
// with `$madePush(out, plain, v)`, which keeps every other check:
// 1. `out` is the helper's own `new $Array(0)`: no other code holds it, its
//    prototype is `Array.prototype` (the captured `$Array`'s `prototype`,
//    which no code can replace), and each append goes at its length.
// 2. No host code runs between `$chainPlain()` and the last append: the
//    helper calls only this runtime's functions, which reach builtins only
//    as functions captured at load (`$apply`), never a getter, a setter, a
//    proxy or a method a host could patch. A helper that can run host code
//    between appends keeps `$listSet`.
// 3. `k in $ArrayProto` still runs on each append, so an index property a
//    host put on either prototype before the helper ran sends that append
//    to `$listSetSlow`, as `$listSet` would; a NaN goes there too.
function $chainPlain() {
  return $ObjectGetPrototypeOf($ArrayProto) === $ObjectProto;
}

function $madePush(out, plain, v) {
  const k = out.length;
  if (plain && v === v && !(k in $ArrayProto)) out[k] = v;
  else $listSet(out, k, v);
}

// Reading a list this runtime made (section 5.2). A list value, the array
// that LightScript code and the list helpers below are handed, is always
// one this runtime made:
// 1. a list literal, a helper's result (`$listSet` or `$madePush` appends
//    from `new $Array(0)`, a `toSpliced` or `toReversed` copy, or a plain
//    write over an element such a copy already holds), or a capability's
//    result, which the runtime builds the same way (`$fsListNames`,
//    `$argsCopy`);
// 2. or, from a host, the export boundary's copy: `emit_list_check` (and a
//    JS object's field or method result, which take the same check) reads
//    the host's array only through `$listElem` and defines each element
//    on a fresh array. No helper below is called on a host's array.
// Such an array has no hole and no accessor. `$listSet` writes only over
// an own element or at the end; `pop` and `remove` shrink `length`, which
// leaves no gap; `toSpliced` and `toReversed` define every index of their
// result as an own data property; LightScript code cannot define a
// property; and the host never holds one of these arrays to define one
// on, or to cut short: every list that goes out while lsc may still hold
// it goes as a copy. A waiting export's result, a JS method's argument and
// a JS function field's argument go as frozen copies
// (js.lsc, `jsValueOut`; `$copyOut` in
// jsgen-runtime-library.js). A plain export's result goes as fresh
// unfrozen copies of each list inside a struct, a union or a list
// (`plain_result_out`), since a struct's freeze is shallow and lsc may
// still hold the struct, as a handle's state does; a list result whose
// elements hold no list is already the caller's own, since every `return`
// copies or moves it. A list helper runs no other code that could change
// its list while it reads: a closure cannot change a binding it captured
// (the checker refuses it); a closure that waits takes the `...Waiting`
// forms in jsgen-runtime-tasks.js, which keep `$listElem`, since other
// tasks run between their reads; and host code that a closure calls (a JS
// object's method, lsc2's JS function field) holds none of these arrays.
// So for `0 <= i <
// arr.length`, a plain `arr[i]` finds an own data property and returns
// its value without consulting a prototype: a getter that a patch put on
// `Array.prototype` or `Object.prototype` at that index never runs. `for`
// loops, `$listMap` and `$listCopy` have always read so, and the helpers
// below read the same way. `$listElem`, which allocates a descriptor per
// read, stays where an array may be the host's: the export boundary
// (js.lsc, `jsListCheck`) and a value going out (`$copyOut`,
// js.lsc, `jsValueOut`).
//
// A plain write `out[i] = v` is safe on the same grounds when `out` holds
// index `i` as an own data property, as `$listSet`'s second fast path
// says: it sets that property in place and walks no prototype, so no
// setter runs. A helper that builds a new list therefore copies one with
// `toSpliced` or `toReversed` (one builtin call, no `$listSet` per
// element), then writes over its elements in place where it needs other
// values.

// `toSpliced()` with no arguments copies the whole array; with arguments,
// it copies all but one run of elements. It is captured at load and, unlike
// `slice`, reads no `constructor` or `Symbol.species`: it makes a fresh
// `Array` and defines each element as an own data property, so no setter
// runs. It reads each index with a plain get, which runs no getter on a
// list this runtime made (above). `toReversed` is the same, in reverse.
// Both copy an array of doubles bit for bit, so each NaN is then written
// again through `$listSetSlow` (`$listCanonical`), as an element-by-element
// copy through `$listSet` wrote it: an array of doubles then holds V8's
// canonical NaN, which tests/node_packages.rs pins for `xs = [x]`.
function $listCopy(arr) {
  return $listCanonical($apply($toSplicedFn, arr, []));
}

function $listCanonical(out) {
  const n = out.length;
  for (let i = 0; i < n; i++) {
    const v = out[i];
    if (v !== v) $listSetSlow(out, i, v);
  }
  return out;
}

// `out[i] = v` for an index `out` holds as an own data property (a copy's,
// above), as `$listSet` writes over an element: a NaN takes
// `$listSetSlow`, which stores V8's canonical NaN.
function $listOver(out, i, v) {
  if (v === v) out[i] = v;
  else $listSetSlow(out, i, v);
}

function $listPush(arr, v) {
  $listSet(arr, arr.length, v);
  return arr;
}

// Owner tokens:
// a changing method on a list in a struct field changes it in place once it
// is the binding's own. A binding the compiler proves never lets its struct
// or its lists out holds an owner token, a number from `$ownSeq` no other
// binding holds (`$own_<name>`). `$listOwn` gives the field's list itself
// when its stamp is that token, and otherwise a copy stamped with it, which
// the binding's rebuilt struct then holds alone. The stamp is under a symbol
// made here, defined (never assigned, so no setter runs) on the copy only.
const $OWN = $Symbol("own");
let $ownSeq = 0;
// A new owner token, never one handed out before. Past 2^53 - 1 a `++`
// would give the same number again, so the tokens stop there: `NaN`
// equals nothing, not even itself, so `$listOwn` then copies every time,
// as it did before owner tokens.
function $ownNew() {
  return $ownSeq < 9007199254740991 ? ++$ownSeq : NaN;
}
function $listOwn(arr, token) {
  if (arr[$OWN] === token) return arr;
  const out = $listCopy(arr);
  $ObjectDefineProperty(out, $OWN, {
    __proto__: null,
    value: token,
    writable: false,
    enumerable: false,
    configurable: false,
  });
  return out;
}

// A `bigint` index reads through a `number`: `arr[5n]` converts the key to
// the string "5" first, which is several times slower, and a bounds test
// that mixes a `bigint` with `arr.length` is slower than one on two
// `number`s. So a `bigint` index becomes a `number` first. One in range
// is below 2**32, so the conversion is exact. One out of range stays out
// of range: the conversion rounds monotonically and both 0 and
// `arr.length` are exact `number`s, so a negative `bigint` gives a
// negative `number` and one at or past the end a `number` at or past it.
function $listGet(arr, i) {
  if (typeof i === "bigint") i = $Number(i);
  if (!(i >= 0 && i < arr.length)) return null;
  return arr[i];
}

// Reads index `i` of `arr` defensively: only a genuine own data property is
// read. A missing index, or one an attacker turned into an accessor
// (directly on this array, or via a patched `Array.prototype`), is
// rejected rather than invoked, so a boundary check can never run
// attacker-controlled code by merely reading a value (section 5.2/5.4).
// It is for an array that may be the host's; a list this runtime made is
// read plainly ("Reading a list this runtime made", above).
function $listElem(arr, i, label) {
  const d = $getOwnPropertyDescriptor(arr, i);
  // `Object.getOwnPropertyDescriptor` always returns an ordinary object
  // with `Object.prototype` as its own prototype (the spec's own
  // `FromPropertyDescriptor`), so a plain `"value" in d` check is fooled
  // by a patched `Object.prototype.value` (item 4): a getter-trapped
  // index (no OWN `value`) then reads as though it held the patched
  // value. `$hasOwn`, captured at load, tests only `d`'s own property.
  if (!d || !$hasOwn(d, "value")) {
    throw new $TypeErrorCtor(`${label}: expected a plain list value`);
  }
  return d.value;
}

// `.map(closure)` (`Method::Map`; the non-parallel case -- `parallelMap`
// needs the `task` capability, out of scope this slice). `fn` is a plain
// JS function this same module's own closure codegen produced, not a
// value from outside this module's control, so calling it directly needs
// no `$apply`. The result is one copy of `arr`, each element then replaced
// in place by `fn`'s value for it (`$listOver`).
function $listMap(arr, fn) {
  const out = $apply($toSplicedFn, arr, []);
  const n = out.length;
  for (let i = 0; i < n; i++) $listOver(out, i, fn(out[i]));
  return out;
}

// The predicate methods (`Method::ListPredicate`, stdlib S1-06): the
// closure runs on each element in order, and the loop stops at the first
// element that settles the answer, as native's `list_predicate`. `fn` is
// this module's own compiled closure, as for `$listMap`, and returns a JS
// boolean. A closure that waits takes the `...Waiting` forms in
// jsgen-runtime-tasks.js.

// `xs.filter(f)`: a new list of the elements `f` accepts, in order.
function $listFilter(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const v = arr[i];
    if (fn(v)) $listSet(out, k++, v);
  }
  return out;
}

// `xs.find(f)`: the first element `f` accepts, or `null`.
function $listFind(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    const v = arr[i];
    if (fn(v)) return v;
  }
  return null;
}

// `xs.findIndex(f)`: the first accepted element's index, as a `number`
// when `safe` and a `bigint` otherwise, or `null`.
function $listFindIndex(arr, fn, safe) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (fn(arr[i])) return safe ? i : $BigInt(i);
  }
  return null;
}

// `xs.any(f)`: whether `f` accepts some element; `false` for `[]`.
function $listAny(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (fn(arr[i])) return true;
  }
  return false;
}

// `xs.all(f)`: whether `f` accepts every element; `true` for `[]`.
function $listAll(arr, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) {
    if (!fn(arr[i])) return false;
  }
  return true;
}

// `xs.count(f)`: how many elements `f` accepts, as a `number`.
function $listCount(arr, fn) {
  const n = arr.length;
  let k = 0;
  for (let i = 0; i < n; i++) {
    if (fn(arr[i])) k++;
  }
  return k;
}

// `xs.last()`: the last element, or `null` for an empty list.
function $listLast(arr) {
  const n = arr.length;
  return n === 0 ? null : arr[n - 1];
}

// `xs.join(sep)` on a `List<String>`: the elements with `sep` between each
// pair, built by `+` as a String `+` is, never through
// `Array.prototype.join`.
function $listJoin(arr, sep) {
  const n = arr.length;
  let out = "";
  for (let i = 0; i < n; i++) {
    if (i > 0) out += sep;
    out += arr[i];
  }
  return out;
}

// `xs.pop()` (`now xs.pop()`): removes and returns the last element, or
// `null` for an empty list. Shrinks the array through its own `length`
// data property (an array's `length` is an own, writable data property,
// never an accessor, so no prototype lookup takes part).
function $listPop(arr) {
  const n = arr.length;
  if (n === 0) return null;
  const v = arr[n - 1];
  arr.length = n - 1;
  return v;
}

// `now xs.insert(at, v)`: shifts the tail up by one, then writes `v` at
// `at`. The checker proved `0 <= at <= xs.length()`. Each element is read
// plainly ("Reading a list this runtime made") and written with
// `$listSet`, the first at the end and the rest over elements `arr` holds.
function $listInsert(arr, at, v) {
  const i = $Number(at);
  // A failed proof is a compiler bug; never grow a sparse array.
  if (!(i >= 0 && i <= arr.length)) throw new $TypeErrorCtor("insert: position out of bounds");
  for (let j = arr.length; j > i; j--) $listSet(arr, j, arr[j - 1]);
  $listSet(arr, i, v);
  return arr;
}

// `now xs.remove(at)`: the element at `at`, after shifting the tail down
// by one. The checker proved `0 <= at < xs.length()`. Read and written as
// `$listInsert` does.
function $listRemove(arr, at) {
  const i = $Number(at);
  const n = arr.length;
  if (!(i >= 0 && i < n)) throw new $TypeErrorCtor("remove: index out of bounds");
  const v = arr[i];
  for (let j = i + 1; j < n; j++) $listSet(arr, j - 1, arr[j]);
  arr.length = n - 1;
  return v;
}

// `xs.slice(from, to)`: a new list of `from..<to`, or `null` when the
// range is negative, reversed or past the end, as `String.slice`; without
// `to`, `xs.slice(from)`, to the end. A slice from the start, or to the
// end, is one copy that leaves out the rest (`toSpliced`); one between
// them appends each element, so it never copies more than it keeps.
function $listSlice(arr, from, to) {
  const len = arr.length;
  const f = $big(from);
  const t = to === undefined ? $BigInt(len) : $big(to);
  if (f < 0n || t < f || t > $BigInt(len)) return null;
  const start = $Number(f);
  const end = $Number(t);
  if (start === 0) return $listCanonical($apply($toSplicedFn, arr, [end, len - end]));
  if (end === len) return $listCanonical($apply($toSplicedFn, arr, [0, start]));
  const out = new $Array(0);
  for (let i = start; i < end; i++) $listSet(out, i - start, arr[i]);
  return out;
}

// `xs.concat(ys)`: a new list, `xs`'s elements then `ys`'s: a copy of
// `xs`, then `ys`'s elements appended.
function $listConcat(a, b) {
  const out = $listCopy(a);
  const n = out.length;
  const m = b.length;
  for (let i = 0; i < m; i++) $listSet(out, n + i, b[i]);
  return out;
}

// Stdlib S2-08: `fold`, `sum`, `min`, `max`, `enumerate`, `zip`,
// `reversed`, `take` and `drop`, as native's lower_list_methods.lsc.
// Each reads the elements in order, plainly ("Reading a list this runtime
// made"). A new list is one copy (`toSpliced`, `toReversed`), written over
// in place where its elements differ, or, for `repeat`, appended to. A
// waiting `fold` closure takes `$listFoldWaiting` in
// jsgen-runtime-tasks.js.

// `xs.fold(start, f)`: `f(total, x)` for each element in order, its value
// the next total. `fn` is this module's own compiled closure.
function $listFold(arr, total, fn) {
  const n = arr.length;
  for (let i = 0; i < n; i++) total = fn(total, arr[i]);
  return total;
}

// `xs.sum()` and `xs.sum(mode)` on a list of integers: the exact total,
// then the mode's result (`$roundInt`) in the call's representation
// (`safe`), or with no mode the total the checker proved fits. A `number`
// element (a type of at most 32 bits) adds as a `number` while the total
// is within 2**52, where each sum is exact, and the total moves into the
// `bigint` past it.
function $listSumInt(arr, bits, signed, mode, safe) {
  const n = arr.length;
  let small = 0;
  let big = 0n;
  for (let i = 0; i < n; i++) {
    const v = arr[i];
    if (typeof v === "bigint") {
      big += v;
    } else {
      small += v;
      if (small > 4503599627370496 || small < -4503599627370496) {
        big += $BigInt(small);
        small = 0;
      }
    }
  }
  if (mode === "" && safe && big === 0n) return small;
  const total = big + $BigInt(small);
  return mode === "" ? $narrow(total, safe) : $roundInt(total, bits, signed, mode, safe);
}

// `xs.sum()` on a list of floats: from the first element, adding each next
// one in order, each sum rounded to the element type; `0` for `[]`.
function $listSumFloat(arr, bits) {
  const n = arr.length;
  if (n === 0) return 0;
  let total = arr[0];
  for (let i = 1; i < n; i++) {
    const v = arr[i];
    total = bits === 32 ? $fround(total + v) : total + v;
  }
  return total;
}

// `xs.min()`: the first least element by `cmp` (`Order.compare`), or
// `null` for `[]`.
function $listMin(arr, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = arr[0];
  for (let i = 1; i < n; i++) {
    const v = arr[i];
    if (cmp(v, best) < 0) best = v;
  }
  return best;
}

// `xs.max()`: the last greatest element by `cmp`, or `null` for `[]`.
function $listMax(arr, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = arr[0];
  for (let i = 1; i < n; i++) {
    const v = arr[i];
    if (cmp(v, best) >= 0) best = v;
  }
  return best;
}

// `flatMap`, `flatten`, `minBy` and
// `maxBy`, as native's. A closure that waits takes `$listFlatMapWaiting`,
// `$listMinByWaiting` or `$listMaxByWaiting` in jsgen-runtime-tasks.js.

// `xs.flatMap(f)`: the lists `f` gives, joined in order. `f` runs once for
// each element, in order, and the running length is checked after each
// call, so past 2147483647 elements the program stops right after the
// call that takes it past, as a `concat` loop does.
function $listFlatMap(arr, fn) {
  const n = arr.length;
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const inner = fn(arr[i]);
    const m = inner.length;
    if (k + m > 2147483647) {
      throw new $RangeErrorCtor("List.flatMap: the result would be longer than 2147483647 elements");
    }
    for (let j = 0; j < m; j++) $listSet(out, k++, $listElem(inner, j, "a list"));
  }
  return out;
}

// `xss.flatten()`: the inner lists' elements, in order, one level deep.
// The result is sized first; past 2147483647 elements it stops the
// program, as `concat` and `repeat` do.
function $listFlatten(arr) {
  const n = arr.length;
  let total = 0;
  for (let i = 0; i < n; i++) total += $listElem(arr, i, "a list").length;
  if (total > 2147483647) {
    throw new $RangeErrorCtor("List.flatten: the result would be longer than 2147483647 elements");
  }
  const out = new $Array(0);
  let k = 0;
  for (let i = 0; i < n; i++) {
    const inner = $listElem(arr, i, "a list");
    const m = inner.length;
    for (let j = 0; j < m; j++) $listSet(out, k++, $listElem(inner, j, "a list"));
  }
  return out;
}

// `xs.minBy(f)`: the first element whose key `f(x)` is least by `cmp` (the
// key type's `Order.compare`), or `null` for `[]`. `f` runs once for each
// element, in order.
function $listMinBy(arr, fn, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = $listElem(arr, 0, "a list");
  let bestKey = fn(best);
  for (let i = 1; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    const key = fn(v);
    if (cmp(key, bestKey) < 0) {
      best = v;
      bestKey = key;
    }
  }
  return best;
}

// `xs.maxBy(f)`: the first element whose key is greatest, as Kotlin's
// `maxBy` and a hand-written `>` loop choose, or `null` for `[]`.
function $listMaxBy(arr, fn, cmp) {
  const n = arr.length;
  if (n === 0) return null;
  let best = $listElem(arr, 0, "a list");
  let bestKey = fn(best);
  for (let i = 1; i < n; i++) {
    const v = $listElem(arr, i, "a list");
    const key = fn(v);
    if (cmp(key, bestKey) > 0) {
      best = v;
      bestKey = key;
    }
  }
  return best;
}

// `xs.enumerate()`: a pair of each element's index (an `int`, so a
// `bigint`) and the element: a copy of `arr`, each element then replaced
// in place by its pair, which is no NaN. `for i, x in xs.enumerate()`
// builds no pairs (js_gen.lsc, `enumerateFor`).
function $listEnumerate(arr) {
  const out = $apply($toSplicedFn, arr, []);
  const n = out.length;
  for (let i = 0; i < n; i++) out[i] = $tuple({ __proto__: $NoProto, 0: $BigInt(i), 1: out[i] });
  return out;
}

// `xs.zip(ys)`: a pair of the elements at each index both lists have: a
// copy of the shorter list, each element then replaced by its pair.
function $listZip(a, b) {
  const out = $apply($toSplicedFn, a.length <= b.length ? a : b, []);
  const n = out.length;
  for (let i = 0; i < n; i++) out[i] = $tuple({ __proto__: $NoProto, 0: a[i], 1: b[i] });
  return out;
}

// `xs.reversed()`: a new list of the elements, last first.
function $listReversed(arr) {
  return $listCanonical($apply($toReversedFn, arr, []));
}

// `xs.take(k)` and `xs.drop(k)`: the first `k` elements, or the rest after
// them. `k` (a `number` or a `bigint`) is clamped to `0..xs.length()`.
function $listClamp(arr, k) {
  const n = arr.length;
  return k <= 0 ? 0 : k >= n ? n : $Number(k);
}

// Each is one copy that leaves out the rest (`toSpliced`).
function $listTake(arr, k) {
  const m = $listClamp(arr, k);
  return $listCanonical($apply($toSplicedFn, arr, [m, arr.length - m]));
}

// `xs.repeat(k)`: the elements, in order, `k` times over (`k` a `number`
// or a `bigint`); `[]` for `k` of 0 or less. Past 2147483647 elements it
// stops the program, as native's `concat` and `repeat` do.
function $listRepeat(arr, k) {
  const n = arr.length;
  const count = $big(k);
  const out = new $Array(0);
  if (count <= 0n || n === 0) return out;
  // As native's `lsc.stop_line`, the stop names its cause.
  if (count * $BigInt(n) > 2147483647n) {
    throw new $RangeErrorCtor("List.repeat: the result would be longer than 2147483647 elements");
  }
  const times = $Number(count);
  for (let t = 0; t < times; t++) {
    for (let i = 0; i < n; i++) $listSet(out, t * n + i, arr[i]);
  }
  return out;
}

function $listDrop(arr, k) {
  const s = $listClamp(arr, k);
  return $listCanonical($apply($toSplicedFn, arr, [0, s]));
}

// ---------------------------------------------------------------------
// Tuples: a frozen runtime record (`$NoProto`) with own properties
// `0`..`n-1`, built from an object literal (`{ __proto__: $NoProto, 0: a,
// 1: b }`, whose properties are defined directly, never through a setter).
// A frozen `{ __proto__: null, ... }` literal kept its parts in a
// dictionary, so each read of one was a hash lookup. A private
// field of `$TupleStamp` (a `$StampBase` class), put on before the freeze, brands
// them, so a union can tell a tuple from a list or a struct.
// ---------------------------------------------------------------------

class $TupleStamp extends $StampBase {
  #tuple;
  constructor(o) {
    super(o);
    this.#tuple = true;
  }
  static has(v) {
    return v !== null && typeof v === "object" && #tuple in v;
  }
}

const $tupleStamped = $TupleStamp.has;

function $tuple(t) {
  new $TupleStamp(t);
  $ObjectFreeze(t);
  return t;
}

function $isTuple(v) {
  return $tupleStamped(v);
}

// ---------------------------------------------------------------------
// Maps (section 3.11, 5.3 item 1.2): `Map<K, V>` is a frozen,
// null-prototype wrapper; its host `Map` lives only in `$mapStore`. A key's
// representation is fixed by `K` (section 3.1 item 6.3): the compiler
// commits every key to `K`'s declared `number`/`bigint` choice before it
// reaches these helpers, so `5` and `5n` never both occur as keys of one
// map. Only primitive keys (integers, strings, booleans) are supported,
// for which the host `Map`'s SameValueZero matches LightScript key
// equality (no integer is `-0`; floats are never keys). A host `Map` keeps
// insertion order, and replacing a key's value keeps its position, as
// native does.
// ---------------------------------------------------------------------

const $mapStore = new $WeakMapCtor();

function $mapNew() {
  const w = $ObjectFreeze($ObjectCreate(null));
  $weakMapSet($mapStore, w, new $MapCtor());
  return w;
}

function $mapHost(w) {
  return $weakMapGet($mapStore, w);
}

// A primitive-keyed or a struct-keyed map (`$kmapStore`,
// jsgen-runtime-values.js): one class for a union's test.
function $isMap(v) {
  return $weakMapHas($mapStore, v) || $weakMapHas($kmapStore, v);
}

function $mapLength(w, safe) {
  return $narrow($BigInt($apply($mapSizeGetter, $mapHost(w), [])), safe);
}

function $mapGet(w, k) {
  const m = $mapHost(w);
  return $apply($mapHasFn, m, [k]) ? $apply($mapGetFn, m, [k]) : null;
}

function $mapHas(w, k) {
  return $apply($mapHasFn, $mapHost(w), [k]);
}

function $mapSet(w, k, v) {
  $apply($mapSetFn, $mapHost(w), [k, v]);
  return w;
}

function $mapRemove(w, k) {
  const m = $mapHost(w);
  if (!$apply($mapHasFn, m, [k])) return null;
  const v = $apply($mapGetFn, m, [k]);
  $apply($mapDeleteFn, m, [k]);
  return v;
}

// Walks the entries in insertion order through the captured `forEach`,
// which reads the host map's own entry list: no iterator protocol.
function $mapEach(w, fn) {
  $apply($mapForEachFn, $mapHost(w), [fn]);
}

function $mapCopy(w) {
  const out = $mapNew();
  const m = $mapHost(out);
  $mapEach(w, (v, k) => {
    $apply($mapSetFn, m, [k, v]);
  });
  return out;
}

function $mapKeys(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $mapEach(w, (v, k) => {
    $madePush(out, plain, k);
  });
  return out;
}

function $mapValues(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $mapEach(w, (v) => {
    $madePush(out, plain, v);
  });
  return out;
}

function $mapEntries(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $mapEach(w, (v, k) => {
    $madePush(out, plain, $tuple({ __proto__: $NoProto, 0: k, 1: v }));
  });
  return out;
}

// `Map(pairs)`: later pairs replace earlier ones, in the earlier one's
// position. `pairs` is read plainly ("Reading a list this runtime made").
function $mapFromPairs(pairs) {
  const out = $mapNew();
  const m = $mapHost(out);
  const n = pairs.length;
  for (let i = 0; i < n; i++) {
    const t = pairs[i];
    $apply($mapSetFn, m, [t[0], t[1]]);
  }
  return out;
}

// A copy of `v` when it is a list, a map or a set, for a union that may
// hold one (section 3.7); any other member is immutable and shared.
function $copyContainer(v) {
  if ($isArray(v)) return $listCopy(v);
  if ($weakMapHas($mapStore, v)) return $mapCopy(v);
  if ($weakMapHas($kmapStore, v)) return $kmapCopy(v);
  if ($weakMapHas($setStore, v)) return $setCopy(v);
  return v;
}

// ---------------------------------------------------------------------
// The TypeScript boundary (section 5.4): every exported function checks
// its arguments before the body runs, and throws `TypeError` rather than
// running on a malformed value.
// ---------------------------------------------------------------------

// `lo`/`hi` are the DECLARED range's bounds (`int in 0..2`'s `0` and `2`),
// as `BigInt` literals baked into the generated call by the compiler --
// never merely the type's full bit width. A value inside the full width
// but outside a narrower declared range (`pick(5n)` against `int in
// 0..2`) must still be rejected here (item 1): the checker proves the
// narrower range only where it can see every call site, which an
// exported function's caller, or a list element set from outside this
// module, is not.
function $checkInt(v, safe, lo, hi, label) {
  if (safe) {
    if (typeof v !== "number" || !$isInteger(v)) {
      throw new $TypeErrorCtor(`${label}: expected an integer number`);
    }
  } else if (typeof v !== "bigint") {
    throw new $TypeErrorCtor(`${label}: expected a bigint`);
  }
  const bv = $big(v);
  if (bv < lo || bv > hi) {
    throw new $TypeErrorCtor(`${label}: out of range`);
  }
  // `-0` is not a LightScript integer; normalize it to `0`.
  return v === 0 ? 0 : v;
}

// A float must be a genuine `number` primitive: never a string, a
// `bigint`, or an object whose `valueOf` would otherwise run inside the
// function body at its first arithmetic use. A float32 must also be
// exactly representable in float32 (`0.1` is not), since every float32
// value this module computes is; `NaN` is a float32 value too, though
// `$fround(NaN) !== NaN`.
function $checkFloat(v, bits, label) {
  if (typeof v !== "number") throw new $TypeErrorCtor(`${label}: expected a number`);
  if (bits === 32 && $fround(v) !== v && !$numberIsNaN(v)) {
    throw new $TypeErrorCtor(`${label}: expected a float32 value`);
  }
  return v;
}

function $checkBool(v, label) {
  if (typeof v !== "boolean") throw new $TypeErrorCtor(`${label}: expected a boolean`);
  return v;
}

function $checkString(v, label) {
  if (typeof v !== "string") throw new $TypeErrorCtor(`${label}: expected a string`);
  // A lone, unpaired surrogate is not well-formed UTF-16, so it has no
  // UTF-8 encoding (section 3.9's byte-length rule needs one) and native
  // could never have produced or accepted it either.
  if (!$isWellFormed(v)) throw new $TypeErrorCtor(`${label}: expected a well-formed string`);
  return v;
}

// A list argument must be an array; `jsListCheck` (js.lsc) then
// copies and checks each element. A `Proxy` of an array passes
// `Array.isArray`, and its traps run during that copy, before the body
// starts (section 5.4 item 3.7).
function $checkList(v, label) {
  if (!$isArray(v)) throw new $TypeErrorCtor(`${label}: expected a list`);
  return v;
}

// A host array's `length`, read once. A real array's is an own integer, but
// a `Proxy`'s `get` trap can answer anything: an object whose `valueOf`
// would run at the loop's `<`, or a string that `new Array` would take as
// an element.
function $listLength(v, label) {
  const n = v.length;
  if (typeof n !== "number" || !$isInteger(n) || n < 0) {
    throw new $TypeErrorCtor(`${label}: expected a list`);
  }
  return n;
}

// A struct argument must be one of *this runtime's own* instances: not a
// look-alike plain object, not a Proxy around one, not a getter object.
// `typeName` is the struct's own name (not the label, which names the
// parameter): the error names the type that was expected.
function $checkStruct(v, typeName, label) {
  if (!$isAnyStruct(v)) throw new $TypeErrorCtor(`${label}: expected a ${typeName} value`);
  return v;
}
