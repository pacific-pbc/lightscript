//! Golden tests for `--target node` (J1). Mirrors `tests/golden.rs`: every
//! program in `tests/programs/` that node supports builds, runs under
//! `node`, and prints the lines of its `// expect:` comments, matching the
//! same exit code. A program whose build fails with a message ending "not
//! yet on the node target" is an intentional, clean skip (section 1.3 of
//! the J1 scope), not a failure. A program that needs a feature this
//! target does not have at all, and would otherwise misbehave at runtime
//! rather than fail to build, carries `// targets: native` and is skipped
//! outright (the JS and TS targets build plan,
//! section 7 item 1.5.1); `deep-recursion.lsc` is the one J1
//! case, since node's fixed call stack is far shallower than native's
//! growable task stack.
//!
//! The whole file skips cleanly, printing a message rather than failing,
//! when `node` is not on PATH, except on CI: with `CI` or `LSC_CI_HOME` set and non-empty, a missing `node`
//! fails, so a runner without node cannot pass the node suite unseen.
//!
//! The tests that needed the Rust lsc's library (every node blocker of a
//! program, the Hasher's vectors and the deadlock drain through a JS
//! harness put in before the shake, and `node_has_import_meta_main`'s
//! table) went with its sources when it was deleted. The tests that read
//! the emitted JS read what the lsc under test's `lsc build` writes.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use cpu_limit::CheckedOutput;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

/// How much CPU time one child may take.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs `cmd`, failing the test if it takes more than `LIMIT` of CPU time,
/// or `cpu_limit::wall_limit` of that by the clock (tests/cpu_limit/).
fn within_limit(cmd: &mut Command, path: &Path) -> std::process::Output {
    cpu_limit::run(cmd, LIMIT).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The flags of a node build of a program whose `main` runs.
const NODE_MAIN: &[&str] = &["--target", "node", "--main"];

/// `source` written as `<name>.lsc` in a folder of its own under this test
/// binary's temporary directory: its path.
fn written(name: &str, source: &str) -> PathBuf {
    let dir = target_tmpdir().join("written").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.lsc"));
    std::fs::write(&path, source).unwrap();
    path
}

/// The JS that `lsc build --dev` with `flags` writes for `path`:
/// `NODE_MAIN` for a program, `--target node` for a library and `--target
/// dom` for a page. Each build of this binary has a stem of its own.
fn built_js(path: &Path, flags: &[&str]) -> String {
    let dir = target_tmpdir().join("built_js");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(path.file_stem().unwrap()).with_extension("mjs");
    let build = within_limit(lsc().args(["build", "--dev"]).args(flags).arg(path).arg("-o").arg(&out), path);
    assert!(
        build.status.success(),
        "{}: does not build: {}{}",
        path.display(),
        String::from_utf8_lossy(&build.stderr),
        String::from_utf8_lossy(&build.stdout)
    );
    std::fs::read_to_string(&out).unwrap()
}

fn sources(dir: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(dir);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in {}", dir.display());
    files
}

fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}:");
    source
        .lines()
        .filter_map(|l| comments::directive(l, &key))
        .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
        .collect()
}

/// Runs `script` (a built `.mjs` file) under `node`, its standard input
/// /dev/null as tests/golden.rs gives the native build's, so a program
/// that reads it, or asks whether it is a terminal, runs alike from a
/// terminal and under CI; returns its output.
fn run_node(script: &Path, path: &Path) -> std::process::Output {
    within_limit(Command::new("node").arg(script).stdin(Stdio::null()), path)
}

/// Section 5.2 item 5's poisoned prelude: sets the ambient lookups the
/// runtime and generated code must never trigger to throwing functions (or,
/// for the getter-only `Array[Symbol.species]`, a throwing getter), proving
/// that avoiding them structurally (never calling them) also means never
/// being tripped up by hostile or merely-patched versions of them.
///
/// This also covers item 4 (every built-in the runtime *does* use --
/// `WeakSet.prototype.has`/`add`, `Function.prototype.call`,
/// `TextEncoder.prototype.encode`, `Math.trunc`, and the `BigInt`/`String`/
/// `Object.freeze`/`Object.create` globals -- is captured once at load, so
/// a patch applied afterward has no effect) and item 5 (`Array.prototype`'s
/// own numeric-index slots are never trusted: a setter installed there must
/// never run when the runtime writes a list element). `write_poisoned`
/// inserts this *after* `jsgen::generate`'s `// --- runtime ready ---`
/// marker, not before the whole script, so it tests the intended threat
/// model -- a patch applied after this module has already captured its own
/// built-ins -- rather than corrupting the captures themselves.
const POISON_PRELUDE: &str = r#"
function $poisoned(name) {
  return function () { throw new Error(`poisoned: ${name}`); };
}
// A gate, for a built-in that node's own code calls: a call whose nearest
// caller with a file name is node's own (`node:...`) reaches `real`, and any
// other call -- the program's, the runtime's -- throws as `$poisoned(name)`
// does. Gate frames themselves are skipped, as node calls
// `Stream.prototype.on.call(this, ...)`. This is a test probe, not a
// boundary: a gated built-in handed to `process.nextTick`, `setTimeout` or
// an `EventEmitter` listener is later called from node's own frames and
// passes. This prelude gates `%IteratorPrototype%[Symbol.iterator]`,
// `Array.prototype[Symbol.iterator]` and the `Object.prototype.message`
// getter, and `PROC_GATES` more, for a program that uses `proc` or
// watches.
function $nodeCallSites(error, frames) {
  return frames;
}
function $fromNode() {
  const savedPrepare = Error.prepareStackTrace;
  const savedLimit = Error.stackTraceLimit;
  Error.prepareStackTrace = $nodeCallSites;
  Error.stackTraceLimit = 16;
  const holder = { __proto__: null };
  $procKeep.captureStackTrace(holder, $fromNode);
  const frames = holder.stack;
  Error.prepareStackTrace = savedPrepare;
  Error.stackTraceLimit = savedLimit;
  for (let i = 0; i < frames.length; i++) {
    if (frames[i].getFunctionName() === "$nodeOnlyGate") continue;
    const file = frames[i].getFileName();
    if (typeof file === "string" && file !== "") return $procKeep.apply($procKeep.startsWith, file, ["node:"]);
  }
  return false;
}
function $nodeOnly(name, real) {
  return function $nodeOnlyGate() {
    if ($fromNode()) return $procKeep.apply(real, this, arguments);
    throw new Error(`poisoned: ${name}`);
  };
}
// J2 slice C3: the built-ins that node's own `net` code needs, kept before
// the poisons below so that `NET_UNPOISON` can put them back for a program
// that uses sockets. Nothing else reads this record.
const $netKeep = {
  __proto__: null,
  call: Function.prototype.call,
  iterator: Array.prototype[Symbol.iterator],
  push: Array.prototype.push,
  pop: Array.prototype.pop,
  shift: Array.prototype.shift,
  unshift: Array.prototype.unshift,
  splice: Array.prototype.splice,
  typedArrayLength: Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), "length").get,
  typedArrayProto: Object.getPrototypeOf(Uint8Array.prototype),
};
// J2 slice C4: what `$nodeOnly` needs to tell node's own callers from the
// program's, and the originals `PROC_GATES` lets node's callers reach.
// Nothing else reads this record.
const $procKeep = {
  __proto__: null,
  apply: Reflect.apply,
  defineProperty: Object.defineProperty,
  captureStackTrace: Error.captureStackTrace,
  startsWith: String.prototype.startsWith,
  emitterProto: process.getBuiltinModule("node:events").EventEmitter.prototype,
  species: Object.getOwnPropertyDescriptor(Array, Symbol.species).get,
  socketProto: process.getBuiltinModule("node:net").Socket.prototype,
};
$procKeep.on = $procKeep.emitterProto.on;
$procKeep.addListener = $procKeep.emitterProto.addListener;
$procKeep.write = $procKeep.socketProto.write;
$procKeep.pause = $procKeep.socketProto.pause;
$procKeep.resume = $procKeep.socketProto.resume;
$procKeep.unref = $procKeep.socketProto.unref;
// The real constructors, kept before the globals are replaced below: a
// later `String.prototype` or `DataView.prototype` would otherwise name
// the poisoned stand-in's own prototype, and patch nothing the runtime uses.
const $StringCtor = String;
const $DataViewCtor = DataView;
// Loaded now, before the poisons below: a library build never imports
// `node:crypto`, and node's own module setup iterates arrays.
const $nodeCrypto = process.getBuiltinModule("node:crypto");
// A write to stdout, before every poison below, forces Node to require its
// own internal stream module now rather than on this script's first *real*
// output line: that internal module builds its own plain descriptor
// literals, which -- exactly like this runtime's own unguarded literals
// before item 4's fix -- break once Object.prototype.get is live. The write
// also runs node's write path once with the real built-ins: on a regular
// file, stdout is a `SyncWriteStream`, which turns the string into a
// `Buffer` and reads its `length` through `%TypedArray%.prototype`, which
// the `Uint8Array` probe below patches. Warming it up here, on an empty
// write that produces no visible byte, keeps that one-time cost off the
// program's own output.
process.stdout.write("");
Object.defineProperty(Object.prototype, "then", {
  value: $poisoned("Object.prototype.then"),
  configurable: true,
});
// Gated, not poisoned: a sync `fs` call that fails, such as `fs.writeSync`
// to a full pipe (`EAGAIN`: node makes a stdout pipe non-blocking), builds
// its error in node's own `uvException`, which runs `for...of` over the
// keys of its context. Poisoned, that threw the poison in place of the
// `EAGAIN` error, the runtime's `$writeAllSync` did not retry, and the rest
// of the output was lost. On a build host under load a new pipe holds only 8 KiB
// (pipe-user-pages-soft), and l8_path's 60 KB answers ended at 8,192
// bytes, poisoned only (Nov 4). Plain, the same run retries 600 times.
Object.defineProperty(Array.prototype, Symbol.iterator, {
  value: $nodeOnly("Array.prototype[Symbol.iterator]", $netKeep.iterator),
  configurable: true,
});
Object.defineProperty(Array, Symbol.species, {
  get: $poisoned("Array[Symbol.species]"),
  configurable: true,
});
Object.defineProperty(Object.prototype, "toJSON", {
  value: $poisoned("Object.prototype.toJSON"),
  configurable: true,
});
Object.defineProperty(Object.prototype, "toString", {
  value: $poisoned("Object.prototype.toString"),
  configurable: true,
});
// Item 4: built-ins the runtime legitimately uses, patched only *after* its
// own load-time captures (this prelude runs after the marker) -- proving
// the capture, not the patch timing, is what protects it.
Object.defineProperty(WeakSet.prototype, "has", {
  value: $poisoned("WeakSet.prototype.has"),
  configurable: true,
});
Object.defineProperty(WeakSet.prototype, "add", {
  value: $poisoned("WeakSet.prototype.add"),
  configurable: true,
});
Object.defineProperty(Function.prototype, "call", {
  value: $poisoned("Function.prototype.call"),
  configurable: true,
});
Object.defineProperty(globalThis.TextEncoder.prototype, "encode", {
  value: $poisoned("TextEncoder.prototype.encode"),
  configurable: true,
});
Object.defineProperty(Math, "trunc", {
  value: $poisoned("Math.trunc"),
  configurable: true,
});
// `main`'s error line and status: a program writes the line with the
// captured `fs.writeSync` and sets the status through the captured
// `process.exitCode` setter (non-configurable, so never patched), and never
// calls `process.exit`. `process.stderr` is not touched here: its getter
// builds the stream on first use, through the poisoned `call` above.
process.exit = $poisoned("process.exit");
// M24 floats: every `Math.*`/`Number.*` built-in this slice's float codegen
// captured once at load (`jsgen-runtime.js`'s `$fround`, `$mathSqrt`..
// `$mathMax`, `$numberIsNaN`/`$numberIsFinite`) is patched here to prove
// `$floatUnary`/`$floatBinary`/`$floatConstant`/`$floatText`/`$checkFloat`
// call only their own captures, never a fresh `Math.foo(...)` or
// `Number.foo(...)` lookup at call time. The `math.*` transcendentals
// (`sin`..`hypot`) are no longer captured at all;
// they stay poisoned to prove nothing reaches them: `math.sin` and the rest
// are runtime/math.lsc's ports in jsgen-runtime-math.js, which call
// none of V8's. `Number.prototype.toExponential` is captured at load again
// (`$toExponentialFn`, called through `$apply` with no argument by
// `$floatText`'s fast path), so its patch below proves that capture, as
// item 4's do.
// A plain indexed loop, never `for...of`/a spread over the array literal
// below: this code runs after `Array.prototype[Symbol.iterator]` is
// already poisoned a few lines up, so iterating the literal the normal way
// would trip that very poison inside the prelude's own setup, before the
// generated program even starts.
const $mathUnaryNames = [
  "sin",
  "cos",
  "tan",
  "atan2",
  "exp",
  "log",
  "log2",
  "log10",
  "pow",
  "hypot",
  "sqrt",
  "abs",
  "floor",
  "ceil",
  "round",
  "min",
  "max",
  "fround",
];
for (let $i = 0; $i < $mathUnaryNames.length; $i++) {
  const name = $mathUnaryNames[$i];
  Object.defineProperty(Math, name, { value: $poisoned(`Math.${name}`), configurable: true });
}
// `Math.PI`/`Math.E` are not probed here: both are non-configurable,
// non-writable own properties of `Math` (verified: `Object.defineProperty`
// itself throws "Cannot redefine property"), so no patch -- hostile or
// otherwise -- can ever reach them differently than this runtime's own
// load-time capture would; there is nothing this probe could distinguish.
Object.defineProperty(Number, "isNaN", {
  value: $poisoned("Number.isNaN"),
  configurable: true,
});
Object.defineProperty(Number, "isFinite", {
  value: $poisoned("Number.isFinite"),
  configurable: true,
});
Object.defineProperty(Number.prototype, "toExponential", {
  value: $poisoned("Number.prototype.toExponential"),
  configurable: true,
});
// `$floatText`'s exact search (float32, and a
// float64 power of two) decomposes a double through the
// private `Float64Array` and `Uint32Array` that share one buffer, built at
// load from the captured constructors (Slice 5 replaced the `DataView`). It
// reads and writes them only by index, never a prototype lookup, and it
// makes no `DataView` call and builds no `ArrayBuffer` at call time. The
// `DataView` patches stay to catch a return to it. Its exact digit
// arithmetic is `bigint` operators (never a property lookup) plus the
// captured `$BigInt`, which the `globalThis.BigInt` patch below covers.
Object.defineProperty(DataView.prototype, "setFloat64", {
  value: $poisoned("DataView.prototype.setFloat64"),
  configurable: true,
});
Object.defineProperty(DataView.prototype, "getUint32", {
  value: $poisoned("DataView.prototype.getUint32"),
  configurable: true,
});
globalThis.DataView = $poisoned("DataView");
globalThis.ArrayBuffer = $poisoned("ArrayBuffer");
// The runtime captures `BigInt.asIntN`/`asUintN` at load (`$bigAsIntN`),
// so patching them on the real constructor must change nothing.
// An indexed loop: the array iterator is already poisoned above.
const $bigIntStatics = ["asIntN", "asUintN"];
for (let $i = 0; $i < $bigIntStatics.length; $i++) {
  const name = $bigIntStatics[$i];
  Object.defineProperty(BigInt, name, {
    __proto__: null,
    value: $poisoned(`BigInt.${name}`),
    configurable: true,
  });
}
globalThis.BigInt = $poisoned("BigInt");
globalThis.String = $poisoned("String");
Object.freeze = $poisoned("Object.freeze");
Object.create = $poisoned("Object.create");
// Item 5: a setter squatting on a list's own numeric index slots must
// never run when the runtime writes an element ($listSet uses
// `Object.defineProperty` directly on the array's own property, which
// never consults the prototype chain).
Object.defineProperty(Array.prototype, "0", {
  set: $poisoned("Array.prototype[0] setter"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "1", {
  set: $poisoned("Array.prototype[1] setter"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "2", {
  set: $poisoned("Array.prototype[2] setter"),
  configurable: true,
});
Object.defineProperty(Array.prototype, "3", {
  set: $poisoned("Array.prototype[3] setter"),
  configurable: true,
});
// `Uint8Array`'s `length` is an accessor on the shared
// `%TypedArray%.prototype` (one level above `Uint8Array.prototype`), never
// an own property of any instance -- so a program computing a string's
// byte length (`.length()`, e.g. args-executable.lsc's `path.length()`)
// must consult the getter `$byteLength` captured at load, never a bare
// `.length` read that would reach this patched getter on every call.
Object.defineProperty(Object.getPrototypeOf(Uint8Array.prototype), "length", {
  get: $poisoned("Uint8Array.prototype (%TypedArray%.prototype) length getter"),
  configurable: true,
});
// Slice 3 (unions, tuples, maps): every built-in the runtime captured for
// them -- `Array.isArray`, the `WeakMap`, `Map` and `WeakSet` constructors,
// their prototype methods, and the `Map.prototype.size` getter -- is
// patched after load, proving `$isStruct`, `$isMap`, `$mapGet`,
// `$mapLength`, `$mapEach` and the rest call only their own captures.
Object.defineProperty(Array, "isArray", {
  __proto__: null,
  value: $poisoned("Array.isArray"),
  configurable: true,
});
const $weakMapNames = ["get", "set", "has"];
for (let $i = 0; $i < $weakMapNames.length; $i++) {
  const name = $weakMapNames[$i];
  Object.defineProperty(WeakMap.prototype, name, {
    __proto__: null,
    value: $poisoned(`WeakMap.prototype.${name}`),
    configurable: true,
  });
}
const $mapNames = ["get", "set", "has", "delete", "forEach"];
for (let $i = 0; $i < $mapNames.length; $i++) {
  const name = $mapNames[$i];
  Object.defineProperty(Map.prototype, name, {
    __proto__: null,
    value: $poisoned(`Map.prototype.${name}`),
    configurable: true,
  });
}
Object.defineProperty(Map.prototype, "size", {
  __proto__: null,
  get: $poisoned("Map.prototype.size getter"),
  configurable: true,
});
globalThis.WeakMap = $poisoned("WeakMap");
globalThis.Map = $poisoned("Map");
globalThis.WeakSet = $poisoned("WeakSet");
// A tuple is built from a null-prototype object literal, whose properties
// are defined directly: a setter squatting on `Object.prototype[0]` must
// never run.
Object.defineProperty(Object.prototype, "0", {
  __proto__: null,
  set: $poisoned("Object.prototype[0] setter"),
  configurable: true,
});
// Every property-descriptor literal this runtime builds
// ($listSet's list-element write, emit_struct_check's per-field rebuild)
// must ignore whatever Object.prototype supplies -- an inherited "get"
// would otherwise make a plain `{ value: ..., writable: true, ... }`
// literal look like it specifies an accessor too, which `defineProperty`
// itself then rejects on every list write (e.g. lists.lsc's `now
// xs.push(1)`, `now xs[0] = 9`). `$listElem`'s reading side (which
// `$listCopy` uses on every aliasing copy, e.g. list-escape-copies.lsc)
// must likewise never treat an inherited "value" as evidence that an
// index holds a genuine own value. Each patch below is itself installed
// through a null-prototype literal, since by the time the second of the
// two runs, a plain literal for it would suffer the exact same problem
// it is testing.
Object.defineProperty(Object.prototype, "value", {
  __proto__: null,
  value: $poisoned("Object.prototype.value"),
  configurable: true,
});
// `$checkInt`'s "safe" (fits a plain `number`) branch must
// consult the `Number.isInteger` it captured at load ($isInteger), never
// a fresh `$Number.isInteger` lookup a later patch could replace.
Object.defineProperty(Number, "isInteger", {
  __proto__: null,
  value: $poisoned("Number.isInteger"),
  configurable: true,
});
// Slice 4 (Bytes, interfaces, the Hasher, keyed maps, sortedBy, `==`): the
// runtime reads typed arrays only by index and through the `length` getter
// it captured, builds them with the `Uint8Array`/`Uint32Array` it
// captured, seeds the Hasher once at load, and converts float bits through
// its private `Float64Array`/`Float32Array` and `Uint32Array` pairs, built
// at load, by index only. Every other typed-array method, accessor and
// species hook is poisoned, as are the globals it captured.
const $typedArrayProto = Object.getPrototypeOf(Uint8Array.prototype);
const $typedArrayNames = ["subarray", "slice", "set", "fill", "copyWithin", "map", "filter", "at", "values"];
for (let $i = 0; $i < $typedArrayNames.length; $i++) {
  const name = $typedArrayNames[$i];
  Object.defineProperty($typedArrayProto, name, {
    __proto__: null,
    value: $poisoned(`%TypedArray%.prototype.${name}`),
    configurable: true,
  });
}
Object.defineProperty($typedArrayProto, Symbol.iterator, {
  __proto__: null,
  value: $poisoned("%TypedArray%.prototype[Symbol.iterator]"),
  configurable: true,
});
const $typedArrayGetters = ["buffer", "byteLength", "byteOffset"];
for (let $i = 0; $i < $typedArrayGetters.length; $i++) {
  const name = $typedArrayGetters[$i];
  Object.defineProperty($typedArrayProto, name, {
    __proto__: null,
    get: $poisoned(`%TypedArray%.prototype.${name} getter`),
    configurable: true,
  });
}
Object.defineProperty(Uint8Array, Symbol.species, {
  __proto__: null,
  get: $poisoned("Uint8Array[Symbol.species]"),
  configurable: true,
});
Object.defineProperty(Uint8Array.prototype, "constructor", {
  __proto__: null,
  get: $poisoned("Uint8Array.prototype.constructor"),
  configurable: true,
});
const $dataViewNames = ["setUint32", "setFloat32", "getFloat32", "getFloat64"];
for (let $i = 0; $i < $dataViewNames.length; $i++) {
  const name = $dataViewNames[$i];
  Object.defineProperty($DataViewCtor.prototype, name, {
    __proto__: null,
    value: $poisoned(`DataView.prototype.${name}`),
    configurable: true,
  });
}
Object.defineProperty(globalThis.crypto, "getRandomValues", {
  __proto__: null,
  value: $poisoned("crypto.getRandomValues"),
  configurable: true,
});
Object.defineProperty(globalThis, "crypto", {
  __proto__: null,
  get: $poisoned("globalThis.crypto"),
  configurable: true,
});
globalThis.Uint8Array = $poisoned("Uint8Array");
globalThis.Uint32Array = $poisoned("Uint32Array");
globalThis.RangeError = $poisoned("RangeError");
// Slice 4's `String` methods cut strings with the `String.prototype.slice`
// and `codePointAt` captured at load, find a substring with the
// `String.prototype.indexOf` captured at load, and match ends and the last
// match, split, replace and trim by hand: `split` and `replace` would look
// up `Symbol.split` and `Symbol.replace` at call time, and JS's `trim` uses
// a different whitespace set. Every method listed below is poisoned on the
// prototype, so a call at run time that does not go through a captured
// copy fails, as do the `Symbol.split`, `Symbol.replace` and
// `Symbol.iterator` hooks.
const $stringNames = [
  "slice",
  "codePointAt",
  "substring",
  "indexOf",
  "lastIndexOf",
  "includes",
  "startsWith",
  "endsWith",
  "split",
  "replace",
  "replaceAll",
  "trim",
  "trimStart",
  "trimEnd",
  "toUpperCase",
  "toLowerCase",
  "normalize",
  "charCodeAt",
  "at",
];
for (let $i = 0; $i < $stringNames.length; $i++) {
  const name = $stringNames[$i];
  Object.defineProperty($StringCtor.prototype, name, {
    __proto__: null,
    value: $poisoned(`String.prototype.${name}`),
    configurable: true,
  });
}
Object.defineProperty($StringCtor.prototype, Symbol.split, {
  __proto__: null,
  value: $poisoned("String.prototype[Symbol.split]"),
  configurable: true,
});
Object.defineProperty($StringCtor.prototype, Symbol.replace, {
  __proto__: null,
  value: $poisoned("String.prototype[Symbol.replace]"),
  configurable: true,
});
Object.defineProperty($StringCtor.prototype, Symbol.iterator, {
  __proto__: null,
  value: $poisoned("String.prototype[Symbol.iterator]"),
  configurable: true,
});
// `b.text()` decodes by hand and builds its string with the
// `String.fromCharCode` captured at load: no host decoder, and no fresh
// `fromCharCode`/`fromCodePoint` lookup at call time.
const $stringStatics = ["fromCharCode", "fromCodePoint"];
for (let $i = 0; $i < $stringStatics.length; $i++) {
  const name = $stringStatics[$i];
  Object.defineProperty($StringCtor, name, {
    __proto__: null,
    value: $poisoned(`String.${name}`),
    configurable: true,
  });
}
Object.defineProperty(globalThis.TextDecoder.prototype, "decode", {
  __proto__: null,
  value: $poisoned("TextDecoder.prototype.decode"),
  configurable: true,
});
globalThis.TextDecoder = $poisoned("TextDecoder");
// The runtime's own records (an interface value's `v`/`t`, a JS object's
// record `o`, a Hasher's lanes, a Bytes record, a keyed map's cells, `==`'s
// frames) are null-prototype literals: a setter squatting on one of their
// property names must never run.
const $recordNames = ["v", "t", "o", "v0", "tailLo", "buf", "len", "u8", "used", "k", "hash", "next", "step", "top", "below", "message"];
for (let $i = 0; $i < $recordNames.length; $i++) {
  const name = $recordNames[$i];
  Object.defineProperty(Object.prototype, name, {
    __proto__: null,
    set: $poisoned(`Object.prototype.${name} setter`),
    get: $poisoned(`Object.prototype.${name} getter`),
    configurable: true,
  });
}
// The same `uvException` reads `ctx.message` from a plain object that has
// none, so the `message` getter is gated: node's own read finds nothing, as
// it does unpoisoned, and any other read still throws.
Object.defineProperty(Object.prototype, "message", {
  __proto__: null,
  set: $poisoned("Object.prototype.message setter"),
  get: $nodeOnly("Object.prototype.message getter", function () {
    return undefined;
  }),
  configurable: true,
});
// Slice T1 (tasks): the scheduler resumes a frame only through the
// `%GeneratorPrototype%.next` it captured, never `yield*`, `for...of`,
// `return()` or `throw()`; it makes no promise and no microtask; it reads
// its clock, its `setImmediate`, `process.on`, `process._kill` /
// `process.kill`, `fs.writeSync` and `process.stdout.write` from load-time
// captures; its queues are linked records and arrays written through
// `$listSet`; and its task records are null-prototype literals.
const $generatorProto = Object.getPrototypeOf(Object.getPrototypeOf((function* () {})()));
const $generatorNames = ["next", "return", "throw"];
for (let $i = 0; $i < $generatorNames.length; $i++) {
  const name = $generatorNames[$i];
  Object.defineProperty($generatorProto, name, {
    __proto__: null,
    value: $poisoned(`%GeneratorPrototype%.${name}`),
    configurable: true,
  });
}
// `%IteratorPrototype%[Symbol.iterator]` is gated (`$nodeOnly`), not
// poisoned: node's own code runs `for...of` over the iterators of its
// `SafeMap` and `SafeSet`, which on node 26 are the built-in `Map` and `Set`
// iterators that inherit this method. Its unhandled-rejection bookkeeping
// (`processPromiseRejections`) does so after any promise rejects with no
// handler, even one that gets a handler later, such as a host `async`
// method's that the runtime refuses. Any other caller, the runtime and
// generated code included, still meets the poison.
const $iteratorProto = Object.getPrototypeOf($generatorProto);
Object.defineProperty($iteratorProto, Symbol.iterator, {
  __proto__: null,
  value: $nodeOnly("%IteratorPrototype%[Symbol.iterator]", $iteratorProto[Symbol.iterator]),
  configurable: true,
});
const $promiseNames = ["then", "catch", "finally"];
for (let $i = 0; $i < $promiseNames.length; $i++) {
  const name = $promiseNames[$i];
  Object.defineProperty(Promise.prototype, name, {
    __proto__: null,
    value: $poisoned(`Promise.prototype.${name}`),
    configurable: true,
  });
}
// `Promise.prototype.constructor` and `Promise[Symbol.species]` are not
// probed: node's ESM loader awaits this module's evaluation promise after
// the module body returns, and that `await` reads `constructor` (V8's
// `PromiseResolve`), so the probe would fail node itself. The runtime
// makes no promise, which the `then` probe above already shows.
Promise.reject = $poisoned("Promise.reject");
globalThis.queueMicrotask = $poisoned("queueMicrotask");
globalThis.setImmediate = $poisoned("setImmediate");
globalThis.setTimeout = $poisoned("setTimeout");
globalThis.clearTimeout = $poisoned("clearTimeout");
Object.defineProperty(performance, "now", {
  __proto__: null,
  value: $poisoned("performance.now"),
  configurable: true,
});
const $processNames = ["on", "kill", "_kill"];
for (let $i = 0; $i < $processNames.length; $i++) {
  const name = $processNames[$i];
  Object.defineProperty(process, name, {
    __proto__: null,
    value: $poisoned(`process.${name}`),
    configurable: true,
  });
}
process.getBuiltinModule("node:fs").writeSync = $poisoned("fs.writeSync");
Object.defineProperty(process.stdout, "write", {
  __proto__: null,
  value: $poisoned("process.stdout.write"),
  configurable: true,
});
// The list methods copy and search element by element: none of these runs.
const $arrayNames = ["push", "pop", "shift", "unshift", "splice", "slice", "concat", "includes", "indexOf", "lastIndexOf"];
for (let $i = 0; $i < $arrayNames.length; $i++) {
  const name = $arrayNames[$i];
  Object.defineProperty(Array.prototype, name, {
    __proto__: null,
    value: $poisoned(`Array.prototype.${name}`),
    configurable: true,
  });
}
const $taskNames = [
  "frames",
  "top",
  "below",
  "input",
  "settled",
  "result",
  "depth",
  "waitHead",
  "waitTail",
  "wnext",
  "owner",
  "seq",
  "spawned",
  "owned",
  "prevOwned",
  "nextOwned",
  "qnext",
  "done",
  "sendValue",
  "plainFn",
  "plainN",
  "plainA",
  "plainB",
  "ring",
  "cap",
  "head",
  "count",
  "closed",
  "sendHead",
  "sendTail",
  "recvHead",
  "recvTail",
  "mailbox",
  "state",
  "run",
  "waits",
  "task",
  "prevService",
  "nextService",
  // Slice T5: the root-call record (`$Root`) and the task's `root`.
  "root",
  "live",
  "queued",
  "services",
  "closing",
  "prevRoot",
  "nextRoot",
  "outcome",
  "outValue",
  "tries",
  // J2 slice C1: a capability's grant, a timer, a `Stream`'s state and a
  // pending read or write.
  "grantName",
  "deadline",
  "sFd",
  "sClosed",
  "rFd",
  "rBuf",
  "rSize",
  "wStream",
  "wFd",
  "wView",
  "wAt",
  "wEnd",
  "sReads",
  "rState",
  "pending",
  // A write's `timeout_ms:` timer, and the writes that wait
  // behind a timed-out write.
  "wTimer",
  "wWaiting",
  "wNext",
  "sWriteOrphans",
  "sWaitHead",
  "sWaitTail",
  // J2 slice C2: an `fs` operation's record and an `fs.under` narrowing.
  "fsTask",
  "fsGen",
  "fsBelow",
  "fsDepth",
  "fsErr",
  "fsVal",
  "fsStarting",
  "fsDone",
  "fsCode",
  "fsIn",
  "fsParent",
  "fsPrefix",
];
for (let $i = 0; $i < $taskNames.length; $i++) {
  const name = $taskNames[$i];
  Object.defineProperty(Object.prototype, name, {
    __proto__: null,
    set: $poisoned(`Object.prototype.${name} setter`),
    get: $poisoned(`Object.prototype.${name} getter`),
    configurable: true,
  });
}
// J2 slice C1 (capabilities): every host function a capability uses is
// captured at load. `args`, the environment and the program's path are
// copied at load, so a later `process.argv` or `process.env` is never read.
// A `Stream` reads standard input through the captured `fs.read`, never
// `process.stdin`, and a sleep uses the captured `setTimeout` (poisoned
// above) or `Atomics.wait`.
const $nodeFs = process.getBuiltinModule("node:fs");
// J2 slice C2: every `fs` function the `fs` capability calls, and the
// process's directory and user, are captured at load too.
$nodeFs.realpath.native = $poisoned("fs.realpath.native");
const $fsNames = [
  "read",
  "write",
  "readSync",
  "realpathSync",
  "closeSync",
  "open",
  "close",
  "lstat",
  "stat",
  "mkdir",
  "fchmod",
  "unlink",
  "rmdir",
  "readdir",
  "realpath",
  "openSync",
  "lstatSync",
  "statSync",
  "fstatSync",
  "mkdirSync",
  "fchmodSync",
  "unlinkSync",
  "rmdirSync",
  "readdirSync",
];
for (let $i = 0; $i < $fsNames.length; $i++) {
  const name = $fsNames[$i];
  $nodeFs[name] = $poisoned(`fs.${name}`);
}
$nodeCrypto.randomFillSync =$poisoned("crypto.randomFillSync");
Object.defineProperty(process, "argv", {
  __proto__: null,
  get: $poisoned("process.argv"),
  configurable: true,
});
Object.defineProperty(process, "env", {
  __proto__: null,
  get: $poisoned("process.env"),
  configurable: true,
});
Object.defineProperty(process, "stdin", {
  __proto__: null,
  get: $poisoned("process.stdin"),
  configurable: true,
});
process.hrtime = $poisoned("process.hrtime");
process.chdir = $poisoned("process.chdir");
process.cwd = $poisoned("process.cwd");
process.geteuid = $poisoned("process.geteuid");
// A program's `print` encodes with the captured `encodeInto` and writes
// descriptor 1 with the captured `fs.writeSync` (poisoned above).
Object.defineProperty(globalThis.TextEncoder.prototype, "encodeInto", {
  __proto__: null,
  value: $poisoned("TextEncoder.prototype.encodeInto"),
  configurable: true,
});
Date.now = $poisoned("Date.now");
Atomics.wait = $poisoned("Atomics.wait");
Object.keys = $poisoned("Object.keys");
globalThis.SharedArrayBuffer = $poisoned("SharedArrayBuffer");
globalThis.Int32Array = $poisoned("Int32Array");
// J2 slice C3: `net` and `listen`. The runtime captured `net.connect`,
// `net.createServer` and `net.isIP`, and the socket and server methods it
// calls, at load. Each one that node's own code never looks up again is
// poisoned here. Not probed, because node's own `net` looks them up on each
// use and would fail itself: `dns.lookup` (read from the module object by
// every `listen` with a host), the `on` of sockets and servers (a `Socket`
// constructor calls `this.on`), and a socket's `destroy` (node's error
// paths call `this.destroy`).
const $nodeNet = process.getBuiltinModule("node:net");
const $netNames = ["connect", "createConnection", "createServer", "isIP"];
for (let $i = 0; $i < $netNames.length; $i++) {
  const name = $netNames[$i];
  $nodeNet[name] = $poisoned(`net.${name}`);
}
const $socketNames = ["write", "pause", "resume", "unref", "resetAndDestroy"];
for (let $i = 0; $i < $socketNames.length; $i++) {
  const name = $socketNames[$i];
  Object.defineProperty($nodeNet.Socket.prototype, name, {
    __proto__: null,
    value: $poisoned(`net.Socket.prototype.${name}`),
    configurable: true,
    writable: true,
  });
}
process.getBuiltinModule("node:buffer").Buffer.alloc = $poisoned("Buffer.alloc");
// Node's own `process.exit` looks this up, but no program calls that.
process.reallyExit = $poisoned("process.reallyExit");
const $serverNames = ["listen", "close", "unref"];
for (let $i = 0; $i < $serverNames.length; $i++) {
  const name = $serverNames[$i];
  Object.defineProperty($nodeNet.Server.prototype, name, {
    __proto__: null,
    value: $poisoned(`net.Server.prototype.${name}`),
    configurable: true,
    writable: true,
  });
}
// The runtime's records for `net` and `listen`: a narrowing, an open
// handle, a socket's state and its waiting reads, and a listener's state,
// queue and box.
const $netRecordNames = [
  "sSock",
  "nParent",
  "nRoot",
  "nText",
  "nPort",
  "nKind",
  "nHandle",
  "nPrev",
  "nNext",
  "nSock",
  "nChunk",
  "nAt",
  "nEnded",
  "nFailed",
  "nFlowing",
  "nReadHead",
  "nReadTail",
  "nOpen",
  "nMax",
  "lServer",
  "lClosed",
  "lQueueHead",
  "lQueueTail",
  "lWaitHead",
  "lWaitTail",
  "lPath",
  "lDev",
  "lIno",
  "lOpen",
  "lQueued",
  "lValue",
  "lNext",
  "lState",
];
for (let $i = 0; $i < $netRecordNames.length; $i++) {
  const name = $netRecordNames[$i];
  Object.defineProperty(Object.prototype, name, {
    __proto__: null,
    set: $poisoned(`Object.prototype.${name} setter`),
    get: $poisoned(`Object.prototype.${name} getter`),
    configurable: true,
  });
}
// J2 slice C4: `proc`. The runtime captured `ChildProcess` and its `spawn`,
// `kill` and `unref` at load; none of node's own code looks those up again.
// The module's own functions are poisoned too: the runtime never uses them.
// Node's `EventEmitter.prototype.on` is gated, not poisoned, by `PROC_GATES`
// for a program that uses `proc`.
// The runtime reads the captured `spawn`'s source once, at load, with the
// captured `Function.prototype.toString`.
Object.defineProperty(Function.prototype, "toString", {
  __proto__: null,
  value: $poisoned("Function.prototype.toString"),
  writable: true,
  configurable: true,
});
const $nodeChildProcess = process.getBuiltinModule("node:child_process");
const $childProcessNames = ["spawn", "spawnSync", "exec", "execSync", "execFile", "execFileSync", "fork"];
for (let $i = 0; $i < $childProcessNames.length; $i++) {
  const name = $childProcessNames[$i];
  $nodeChildProcess[name] = $poisoned(`child_process.${name}`);
}
const $childNames = ["spawn", "kill", "unref", "ref"];
for (let $i = 0; $i < $childNames.length; $i++) {
  const name = $childNames[$i];
  Object.defineProperty($nodeChildProcess.ChildProcess.prototype, name, {
    __proto__: null,
    value: $poisoned(`ChildProcess.prototype.${name}`),
    configurable: true,
    writable: true,
  });
}
// The runtime's records for `proc`: a narrowing, a process's state, its
// waiters and its open-list entry, and a pipe's direction.
const $procRecordNames = [
  "pParent",
  "pPath",
  "pChild",
  "pDetached",
  "pStreams",
  "pDone",
  "pStatus",
  "pWaitHead",
  "pWaitTail",
  "pOpen",
  "pState",
  "pPrev",
  "pNext",
  "nCanRead",
  "nCanWrite",
];
for (let $i = 0; $i < $procRecordNames.length; $i++) {
  const name = $procRecordNames[$i];
  Object.defineProperty(Object.prototype, name, {
    __proto__: null,
    set: $poisoned(`Object.prototype.${name} setter`),
    get: $poisoned(`Object.prototype.${name} getter`),
    configurable: true,
  });
}
// This one goes last: once live, ANY further `Object.defineProperty` call
// anywhere in the process that passes a plain (non-null-proto) descriptor
// literal -- including Node's own internals -- breaks the same way.
Object.defineProperty(Object.prototype, "get", {
  __proto__: null,
  value: $poisoned("Object.prototype.get"),
  configurable: true,
});
"#;

/// What a program that uses `net` or `listen` gets back after
/// `POISON_PRELUDE` (J2 slice C3; docs/j1-js-backend.md, "J2 slice C3",
/// decision 3). Node's own `net` and stream code runs its callbacks through
/// `process.nextTick`, whose `pushAsyncContext` and `popAsyncContext` write
/// array indices through `Array.prototype` and `Object.prototype`, read a
/// typed array's `length`, and call `Array.prototype.push` and `pop`; a
/// `Socket` constructor calls `Function.prototype.call`; and `listen`
/// iterates an array. With those probes in place node cannot open a socket
/// at all, as section 5.2 item 5.1 found for `fetch` and `then`. Every other
/// probe stays, the new `net` ones included. The runtime itself uses none of
/// these built-ins: the other programs, under the full prelude, show it.
const NET_UNPOISON: &str = r#"
Object.defineProperty(Function.prototype, "call", {
  __proto__: null,
  value: $netKeep.call,
  writable: true,
  configurable: true,
});
delete Array.prototype[0];
delete Array.prototype[1];
delete Array.prototype[2];
delete Array.prototype[3];
delete Object.prototype[0];
Object.defineProperty($netKeep.typedArrayProto, "length", {
  __proto__: null,
  get: $netKeep.typedArrayLength,
  configurable: true,
});
Object.defineProperty(Array.prototype, Symbol.iterator, {
  __proto__: null,
  value: $netKeep.iterator,
  writable: true,
  configurable: true,
});
Object.defineProperty(Array.prototype, "push", { __proto__: null, value: $netKeep.push, writable: true, configurable: true });
Object.defineProperty(Array.prototype, "pop", { __proto__: null, value: $netKeep.pop, writable: true, configurable: true });
Object.defineProperty(Array.prototype, "shift", { __proto__: null, value: $netKeep.shift, writable: true, configurable: true });
Object.defineProperty(Array.prototype, "unshift", {
  __proto__: null,
  value: $netKeep.unshift,
  writable: true,
  configurable: true,
});
Object.defineProperty(Array.prototype, "splice", {
  __proto__: null,
  value: $netKeep.splice,
  writable: true,
  configurable: true,
});
"#;

/// What a program that uses `proc` gets after `POISON_PRELUDE` (J2 slice C4;
/// docs/j1-js-backend.md, "J2 slice C4", decision 6). Node's own
/// `ChildProcess` and stream code needs the same built-ins as its `net` code
/// (see `NET_UNPOISON`), and also calls `this.on` and a pipe's `resume`, and
/// reads `Array[Symbol.species]`. None
/// of these is put back. Each probe is replaced by a gate (`POISON_PRELUDE`'s
/// `$nodeOnly`): a call whose nearest caller with a file name is node's own
/// (`node:...`) reaches the original, and any other call -- the program's,
/// the runtime's -- throws as the poison does. The gates also cover
/// `EventEmitter.prototype.on` and `addListener`, and a socket's `write`,
/// `pause`, `resume` and `unref`, which the runtime captured at load. Gate
/// frames themselves are skipped, as node calls
/// `Stream.prototype.on.call(this, ...)`. This is a test probe, not a
/// boundary: a gated built-in handed to `process.nextTick`, `setTimeout` or
/// an `EventEmitter` listener is later called from node's own frames and
/// passes.
const PROC_GATES: &str = r#"
function $nodeOnlySetter(name, key) {
  return function $nodeOnlyGate(value) {
    if (!$fromNode()) throw new Error(`poisoned: ${name}`);
    $procKeep.defineProperty(this, key, {
      __proto__: null,
      value: value,
      writable: true,
      enumerable: true,
      configurable: true,
    });
  };
}
function $nodeOnlyMethod(target, key, name, real) {
  $procKeep.defineProperty(target, key, {
    __proto__: null,
    value: $nodeOnly(name, real),
    writable: true,
    configurable: true,
  });
}
$nodeOnlyMethod(Function.prototype, "call", "Function.prototype.call", $netKeep.call);
$nodeOnlyMethod(Array.prototype, Symbol.iterator, "Array.prototype[Symbol.iterator]", $netKeep.iterator);
const $procArrayNames = ["push", "pop", "shift", "unshift", "splice"];
for (let $i = 0; $i < $procArrayNames.length; $i++) {
  const name = $procArrayNames[$i];
  $nodeOnlyMethod(Array.prototype, name, `Array.prototype.${name}`, $netKeep[name]);
}
const $procIndexNames = ["0", "1", "2", "3"];
for (let $i = 0; $i < $procIndexNames.length; $i++) {
  const key = $procIndexNames[$i];
  $procKeep.defineProperty(Array.prototype, key, {
    __proto__: null,
    set: $nodeOnlySetter(`Array.prototype[${key}] setter`, key),
    configurable: true,
  });
}
$procKeep.defineProperty(Object.prototype, "0", {
  __proto__: null,
  set: $nodeOnlySetter("Object.prototype[0] setter", "0"),
  configurable: true,
});
$procKeep.defineProperty($netKeep.typedArrayProto, "length", {
  __proto__: null,
  get: $nodeOnly("%TypedArray%.prototype.length getter", $netKeep.typedArrayLength),
  configurable: true,
});
$procKeep.defineProperty(Array, Symbol.species, {
  __proto__: null,
  get: $nodeOnly("Array[Symbol.species]", $procKeep.species),
  configurable: true,
});
$nodeOnlyMethod($procKeep.emitterProto, "on", "EventEmitter.prototype.on", $procKeep.on);
$nodeOnlyMethod($procKeep.emitterProto, "addListener", "EventEmitter.prototype.addListener", $procKeep.addListener);
const $procSocketNames = ["write", "pause", "resume", "unref"];
for (let $i = 0; $i < $procSocketNames.length; $i++) {
  const name = $procSocketNames[$i];
  $nodeOnlyMethod($procKeep.socketProto, name, `net.Socket.prototype.${name}`, $procKeep[name]);
}
"#;

/// Whether the built program `js` grants `main` `net` or `listen`: its
/// poisoned run then adds `NET_UNPOISON`.
fn uses_net(js: &str) -> bool {
    js.lines().any(|l| l.starts_with("$grantRoots([") && (l.contains("\"net\"") || l.contains("\"listen\"")))
}

/// Whether the built program `js` grants `main` `proc`: its poisoned run
/// then adds `PROC_GATES`.
fn uses_proc(js: &str) -> bool {
    js.lines().any(|l| l.starts_with("$grantRoots([") && l.contains("\"proc\""))
}

/// The marker `jsgen::generate` writes between the runtime's own built-in
/// captures and everything generated after it (see the doc comment on
/// `POISON_PRELUDE`).
const RUNTIME_READY_MARKER: &str = "// --- runtime ready ---";

/// Writes `script` to `poisoned_path` with the poisoned prelude inserted
/// right after the runtime-ready marker: the runtime above the marker has
/// already captured every built-in it needs by the time the poisoning
/// below it runs, matching the threat model of a patch applied after this
/// module has loaded (not before it ever had a chance to capture anything).
fn write_poisoned(script: &Path, poisoned_path: &Path) {
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js
        .split_once(RUNTIME_READY_MARKER)
        .unwrap_or_else(|| panic!("generated script is missing the {RUNTIME_READY_MARKER:?} marker"));
    let unpoison = if uses_net(&js) { NET_UNPOISON } else { "" };
    // Node's own `FSWatcher` constructor calls `Function.prototype.call`, as
    // its `ChildProcess` code does: a program that watches gets the gates
    // too (tests/node_io_error_kind.rs, `poisoned`).
    let gates = if uses_proc(&js) || after.contains("$fsOpWatch(") { PROC_GATES } else { "" };
    std::fs::write(
        poisoned_path,
        format!("{before}{RUNTIME_READY_MARKER}\n{POISON_PRELUDE}\n{unpoison}\n{gates}\n{after}"),
    )
    .unwrap();
}

/// One program's expected behavior, and what actually happened, compared
/// the same way `tests/golden.rs` compares the native build.
fn check_output(
    path: &Path,
    expected: &[String],
    want_exit: i32,
    run: &std::process::Output,
) -> Option<String> {
    let stdout = String::from_utf8_lossy(&run.stdout);
    let actual: Vec<&str> = stdout.lines().collect();
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    if actual != expected || run.status.code() != Some(want_exit) {
        Some(format!(
            "{}: expected {:?} (exit {:?}), got {:?} (exit {:?})\nstderr: {}",
            path.display(),
            expected,
            want_exit,
            actual,
            run.status.code(),
            String::from_utf8_lossy(&run.stderr)
        ))
    } else {
        None
    }
}

/// How many tests share the node run over tests/programs, so that nextest
/// runs them at once, and our CI's partition by count (`--partition
/// slice:k/n`) puts them on different runners. As one test, which builds
/// and runs each program one after another,
/// `programs_print_expected_output_on_node` took 268 s in our CI's run of
/// main 1379bffb on Nov 7 2026, under the load of a 32-thread Rust slice.
/// Each test that `shard_tests!` writes below takes one shard; there are
/// `SHARDS` of them.
const SHARDS: usize = 3;

/// Every `SHARDS`th program of tests/programs, from the `shard`th, in the
/// sorted order `sources` gives. The shards name each program once, so they
/// write no file in common, though they share a folder.
fn shard_of(shard: usize) -> Vec<PathBuf> {
    sources("programs").into_iter().skip(shard).step_by(SHARDS).collect()
}

/// Writes one `#[test]` for each `fn <test>: <run>(<shard>)`, which runs
/// `<run>` over shard `<shard>` of tests/programs, and `SHARD_TESTS`, which
/// lists each as (`<run>`, `<shard>`) for `the_shards_take_each_program_once`.
/// Each line names its test after `fn `, so a search for the test's name
/// finds it.
macro_rules! shard_tests {
    ($(fn $test:ident: $run:ident($shard:literal)),* $(,)?) => {
        /// Each shard test, as the run it takes part in and its shard.
        const SHARD_TESTS: &[(&str, usize)] = &[$((stringify!($run), $shard)),*];
        $(
            #[test]
            fn $test() {
                $run($shard);
            }
        )*
    };
}

shard_tests!(
    fn programs_print_expected_output_on_node_shard_0: programs_print_expected_output_on_node(0),
    fn programs_print_expected_output_on_node_shard_1: programs_print_expected_output_on_node(1),
    fn programs_print_expected_output_on_node_shard_2: programs_print_expected_output_on_node(2),
);

/// The shard tests take each program once: one test for each shard of
/// `0..SHARDS` and no other, and those shards hold each program of
/// tests/programs once.
#[test]
fn the_shards_take_each_program_once() {
    assert!(SHARD_TESTS.iter().all(|(run, _)| *run == "programs_print_expected_output_on_node"));
    let shards: Vec<usize> = SHARD_TESTS.iter().map(|(_, shard)| *shard).collect();
    assert_eq!(shards, (0..SHARDS).collect::<Vec<_>>());
    let mut taken: Vec<PathBuf> = (0..SHARDS).flat_map(shard_of).collect();
    taken.sort();
    assert_eq!(taken, sources("programs"));
}

/// Every program of shard `shard` (`shard_of`) that node supports builds
/// for node, runs under `node`, plainly and with the poisoned prelude, and
/// prints the lines of its `// expect:` comments with the exit status of its
/// `// exit:` comment or 0. At least one program of the shard builds.
fn programs_print_expected_output_on_node(shard: usize) {
    pin_umask();
    if !node_available() {
        eprintln!("skipping node-target golden tests: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("programs_node");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut failures = Vec::new();
    let mut built = 0;
    let mut skipped = 0;
    for path in shard_of(shard) {
        let source = std::fs::read_to_string(&path).unwrap();
        if !directive(&source, "targets").is_empty() {
            // A program that names a target list this slice does not run
            // node against is skipped outright: it builds (or would build)
            // fine, but relies on native-only behavior (e.g. call-stack
            // depth), so it is not a jsgen bug.
            skipped += 1;
            continue;
        }
        let expected = directive(&source, "expect");
        let want_exit = directive(&source, "exit").first().map(|s| s.parse::<i32>().unwrap()).unwrap_or(0);
        let stem = path.file_stem().unwrap();
        let script = out_dir.join(stem).with_extension("mjs");
        let build = within_limit(
            lsc()
                .args(["build", "--dev"])
                .arg("--target")
                .arg("node")
                .arg("--main")
                .arg(&path)
                .arg("-o")
                .arg(&script),
            &path,
        );
        if !build.status.success() {
            let stderr = String::from_utf8_lossy(&build.stderr);
            if stderr.trim_end().ends_with("not yet on the node target") {
                skipped += 1;
            } else {
                // lsc says where it stands aside on standard output, so a
                // failure with an empty stderr still says why.
                let stdout = String::from_utf8_lossy(&build.stdout);
                failures.push(format!(
                    "{}: build failed ({}):\n{stderr}{stdout}",
                    path.display(),
                    build.status
                ));
            }
            continue;
        }
        built += 1;
        let run = run_node(&script, &path);
        if let Some(failure) = check_output(&path, &expected, want_exit, &run) {
            failures.push(failure);
            continue;
        }
        // Section 5.2 item 5: the same output, a second time, with the
        // poisoned prelude in force ahead of the generated module.
        let poisoned_script = out_dir.join(stem).with_extension("poisoned.mjs");
        write_poisoned(&script, &poisoned_script);
        let poisoned_run = run_node(&poisoned_script, &path);
        if let Some(failure) = check_output(&path, &expected, want_exit, &poisoned_run) {
            failures.push(format!("(poisoned prelude) {failure}"));
        }
    }
    eprintln!(
        "node golden, shard {shard} of {SHARDS}: {built} built and run, {skipped} skipped, {} failed",
        failures.len()
    );
    assert!(built > 0, "no program of shard {shard} built for the node target");
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A right operand of `and`/`or` that needs a statement of its own (a `!`
/// that bubbles an error, or an `if` expression, in a function's body, a
/// `while` head or a closure's body) builds for node and short-circuits as
/// native does. It used to stop at "binary operator as the right operand of
/// `and`", which `programs_print_expected_output_on_node` counts as a clean
/// skip, so this test names the program.
#[test]
fn and_or_right_operands_that_bubble_build_and_short_circuit_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/and-or-right-operand-bubbles.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("and_or_right_operands");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .args(["build", "--dev"])
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = run_node(&script, &path);
    if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
        panic!("{failure}");
    }
}

/// A pipe-case `==` or `!=` on a struct, list, map, union, tuple or Bytes
/// subject builds for node and prints what native prints.
/// It used to stop at "pipe-case `==` on a `Point` value", which
/// `programs_print_expected_output_on_node` counts as a clean skip, so this
/// test names the program.
#[test]
fn pipe_case_structural_compares_build_and_match_native_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/pipe-case-structural-compare.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("pipe_case_structural_compare");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .arg("build")
            .arg("--dev")
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = run_node(&script, &path);
    if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
        panic!("{failure}");
    }
}

/// `sorted()` and `sortedWith` build for node, so the golden run compares
/// them with native rather than counting a clean skip: same stable order,
/// and strings by code point, never by UTF-16 code unit.
#[test]
fn list_sorted_builds_and_matches_native_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/list-sorted.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("list_sorted");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .args(["build", "--dev"])
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = run_node(&script, &path);
    if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
        panic!("{failure}");
    }
}

/// `x?.m(args)` builds for node and prints what native prints, plain and
/// poisoned: when `x` is null neither the arguments nor the method run, and
/// an argument that needs a statement of its own (a `!`, an `if`
/// expression) runs only when `x` is present. It used to stop at "optional method call
/// `x?.m()`", which `programs_print_expected_output_on_node` counts as a
/// clean skip, so this test names the program.
#[test]
fn optional_method_calls_build_and_match_native_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/optional-method-calls.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("optional_method_calls");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .args(["build", "--dev"])
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let poisoned = out_dir.join("program.poisoned.mjs");
    write_poisoned(&script, &poisoned);
    for script in [&script, &poisoned] {
        let run = run_node(script, &path);
        if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
            panic!("{}: {failure}", script.display());
        }
    }
}

/// Code that `the_iterator_gate_refuses_the_module_and_passes_node` appends
/// to a poisoned program, so that it runs in the module, as the runtime
/// would. It iterates a `Set` iterator with `for...of` and with
/// `Array.from`, and a generator with `for...of`: each must meet the
/// `%IteratorPrototype%[Symbol.iterator]` poison, or the module throws. It
/// then makes a promise that rejects with no handler and gets one later,
/// which sets node's unhandled-rejection bookkeeping to run.
const ITERATOR_GATE_PROBE: &str = r#"
{
  const $probeRefused = (label, f) => {
    try {
      f();
    } catch (e) {
      if (e.message === "poisoned: %IteratorPrototype%[Symbol.iterator]") return;
      throw new Error(`${label}: ${e.message}`);
    }
    throw new Error(`${label}: passed the gate`);
  };
  $probeRefused("Set iterator for...of", () => {
    for (const x of new Set().values()) {
    }
  });
  $probeRefused("Array.from of a Set iterator", () => Array.from(new Set().values()));
  $probeRefused("generator for...of", () => {
    for (const x of (function* () {})()) {
    }
  });
  const late = (async () => {
    throw new Error("late");
  })();
  (async () => {
    try {
      await late;
    } catch (e) {
      // Handled, so node must neither warn nor stop.
    }
  })();
}
"#;

/// `POISON_PRELUDE` gates `%IteratorPrototype%[Symbol.iterator]` rather than
/// poisoning it: node 26's unhandled-rejection bookkeeping runs `for...of`
/// over a `Map` iterator, which inherits it. The gate still refuses the
/// module's own code. `hello.lsc`, poisoned, with `ITERATOR_GATE_PROBE`
/// appended, prints what it prints plain, exits 0, and writes nothing to
/// stderr. Before the gate, node 26 ended it with exit status 1.
#[test]
fn the_iterator_gate_refuses_the_module_and_passes_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/hello.lsc");
    let source = std::fs::read_to_string(&path).unwrap();
    let out_dir = target_tmpdir().join("iterator_gate");
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .args(["build", "--dev"])
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let poisoned = out_dir.join("program.poisoned.mjs");
    write_poisoned(&script, &poisoned);
    let js = std::fs::read_to_string(&poisoned).unwrap();
    std::fs::write(&poisoned, format!("{js}{ITERATOR_GATE_PROBE}")).unwrap();
    let run = run_node(&poisoned, &path);
    if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
        panic!("{failure}");
    }
    assert_eq!(String::from_utf8_lossy(&run.stderr), "", "stderr");
}

/// Slicing one string front to back by byte offset is linear on node:
/// `$unitIndex` resumes from a checkpoint or the last boundary it found in
/// the same string instead of scanning from byte 0. 1,048,576 sequential slices of a
/// string of 1- to 4-byte characters print what native prints, with and
/// without the poisoned prelude, well within a few seconds each. Scanning
/// from 0 on every slice took more than a minute.
#[test]
fn sequential_string_slices_run_in_linear_time_on_node() {
    runs_on_node_within_cpu("node-string-slice-sequential.lsc", "1,048,576 slices");
}

/// `for x in b` over `Bytes` reads each byte from the value's own
/// `Uint8Array`, with no copy and no runtime call per byte (S1-19): four
/// loops over 16 MiB, searches and a split, plain and poisoned, each well
/// within `NODE_CPU_SECONDS`.
#[test]
fn bytes_loops_and_searches_run_in_linear_time_on_node() {
    runs_on_node_within_cpu("node-bytes-loops.lsc", "four loops over 16 MiB of Bytes");
}

/// Passing a list to a function that only reads it costs no copy on node,
/// as on native: 60,000 calls that each receive a 60,000-element list,
/// with and without the poisoned prelude, finish well within a few
/// seconds each. Copying the list for every call took minutes. The same
/// program checks that a callee which keeps its argument (in a struct, a
/// generator, or beside a `mut` argument) still sees the value it was
/// passed after the caller changes its own list.
#[test]
fn list_arguments_are_lent_without_a_copy_on_node() {
    runs_on_node_within_cpu("node-lent-arguments.lsc", "60,000 calls with a long list");
}

/// A generic function's instance takes its list arguments uncopied too,
/// unless its result in that instance can hold a `Seq` or an `Iterator`
/// (lsc/ui's builders, all generic in the message type, copied
/// each list once per call). 60,000 calls `count(big, j)` of a generic
/// `count<T>` finish within `NODE_CPU_SECONDS`, plain and poisoned, and
/// `main` lends `big` with no copy; the same program checks that an
/// instance which keeps its argument (in a struct, a generator, a return)
/// still sees the value it was passed.
#[test]
fn list_arguments_are_lent_to_generic_instances_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/node-lent-generic.lsc");
    let js = built_js(&path, NODE_MAIN);
    let main = js.split("function $f_main(").nth(1).expect("`main` in the JS").split("\n}\n").next().unwrap();
    assert!(main.contains("$v_big"), "expected `big` in `main`:\n{main}");
    assert!(!main.contains("$listCopy($v_big)"), "`main` copies `big`:\n{main}");
    // The generator's instance keeps its copy: it reads `e` after `main`
    // pushes to it.
    assert!(main.contains("$listCopy($v_e)"), "`main` lends `e` to a generator:\n{main}");
    runs_on_node_within_cpu("node-lent-generic.lsc", "60,000 calls of a generic function with a long list");
}

/// A function that keeps a list parameter in a struct
/// literal stores it uncopied, as does one that passes it on to a keeper,
/// and a builder lends its own list to a keeper at its last use with no
/// copy (lib/ui's `element` and `made`). A caller that pushes onto its list
/// after the call copies it at the call instead. The program's expected
/// output, which golden_node runs plain and poisoned, checks that no such
/// push shows through a kept value.
#[test]
fn kept_list_parameters_are_stored_uncopied_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/node-kept-parameters.lsc");
    let js = built_js(&path, NODE_MAIN);
    // `main` starts a task, so it is a generator (`function*`).
    let body = |name: &str| -> String {
        let rest = [format!("function $f_{name}("), format!("function* $f_{name}(")]
            .iter()
            .find_map(|head| js.split(head.as_str()).nth(1))
            .unwrap_or_else(|| panic!("`{name}` in the JS:\n{js}"));
        rest.split("\n}\n").next().unwrap().to_string()
    };
    for keeper in ["keep", "outer", "built"] {
        let f = body(keeper);
        assert!(!f.contains("$listCopy"), "`{keeper}` copies a list:\n{f}");
    }
    // `listed` keeps its parameter in a list item and `back` returns it:
    // both still copy.
    let (listed, back) = (body("listed"), body("back"));
    assert!(listed.contains("$listCopy($v_xs)"), "`listed` stores `xs` uncopied:\n{listed}");
    assert!(back.contains("$listCopy($v_xs)"), "`back` returns `xs` uncopied:\n{back}");
    // `main` pushes onto `a` after `keep(a)`, so it copies `a` there.
    let main = body("main");
    assert!(main.contains("$f_keep($listCopy($v_a))"), "`main` lends `a` to `keep` uncopied:\n{main}");
}

/// A list lent beside a `mut` argument costs no copy either: 60,000 calls
/// `count(big, j, mut tally)` with a 60,000-element `big`, plain and
/// poisoned, each within `NODE_CPU_SECONDS`. The `mut` box is a statement,
/// and `operand` used to copy the lent list before it on every call, which
/// took minutes (lib/regex's Pike VM). The JS check runs
/// without `node` too: `main` lends `big` to `count` with no copy.
#[test]
fn lists_lent_beside_a_mut_argument_are_not_copied_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/node-lent-beside-mut.lsc");
    let js = built_js(&path, NODE_MAIN);
    let main = js.split("function $f_main(").nth(1).expect("`main` in the JS").split("\n}\n").next().unwrap();
    assert!(main.contains("$v_big"), "expected `big` in `main`:\n{main}");
    assert!(!main.contains("$listCopy($v_big)"), "`main` copies `big`:\n{main}");
    runs_on_node_within_cpu("node-lent-beside-mut.lsc", "60,000 calls lending a list beside a box");
}

/// A list that a `String` method returns is new on each call, so neither
/// a `for` over it nor a binding of it takes a copy on node
/// (tests/programs/node-string-lists-fresh.lsc; `is_fresh`). The fold of
/// the readygo-ui example's gazetteer copied `s.nfd().chars()` before its loop
/// on every call. golden.rs and the `golden_node` run check the program's
/// output on native and node.
#[test]
fn string_method_lists_are_not_copied_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/node-string-lists-fresh.lsc");
    let js = built_js(&path, NODE_MAIN);
    for f in ["main", "fold"] {
        let body = js
            .split(&format!("function $f_{f}("))
            .nth(1)
            .unwrap_or_else(|| panic!("`{f}` in the JS"))
            .split("\n}\n")
            .next()
            .unwrap();
        assert!(body.contains("$strChars("), "expected `chars` in `{f}`:\n{body}");
        for helper in [
            "$strChars(",
            "$strCodePoints(",
            "$strSplit(",
            "$strSplitLimit(",
            "$strLines(",
            "$strFields(",
            "$uniGraphemes(",
        ] {
            assert!(
                !body.contains(&format!("$listCopy({helper}")),
                "`{f}` copies a `{helper}...)` list:\n{body}"
            );
        }
    }
}

/// Only a library build freezes its structs (`exports_to_host`): its exports hand them to host code. A
/// program and a page have no route out, so their factories skip the freeze, which
/// was 12 to 15% of ReadyGo's gallery flip. Every build's factory makes the
/// struct the same way otherwise.
#[test]
fn only_a_library_freezes_its_structs() {
    let decl = "struct Point:\n  x: int in 0..100\n  y: int in 0..100\n\n";
    let factory = |js: &str, what: &str| {
        let after = js.split("function $make_Point(").nth(1);
        after
            .unwrap_or_else(|| panic!("a `Point` factory in the {what}"))
            .split("\n}\n")
            .next()
            .unwrap()
            .to_string()
    };
    let library = format!("{decl}pub fn origin() -> Point: Point(x: 0, y: 0)\n");
    let library = built_js(&written("freeze-library", &library), &["--target", "node"]);
    let program = format!("{decl}fn main[log]():\n  p = Point(x: 1, y: 2)\n  print(p.y.text())\n");
    let program = built_js(&written("freeze-program", &program), NODE_MAIN);
    let page = format!("{decl}fn main[dom]():\n  p = Point(x: 1, y: 2)\n  dom.writeText(p.y.text())\n");
    let page = built_js(&written("freeze-page", &page), &["--target", "dom"]);
    let library = factory(&library, "library");
    assert!(library.contains("  $ObjectFreeze(o);"), "the library's factory does not freeze:\n{library}");
    for (what, js) in [("program", &program), ("page", &page)] {
        let made = factory(js, what);
        assert!(!made.contains("Freeze"), "the {what}'s factory freezes:\n{made}");
        assert_eq!(made, library.replace("  $ObjectFreeze(o);\n", ""), "the {what}'s factory");
    }
}

/// `for i, x in xs.enumerate():` is an indexed loop over the snapshot
/// `for x in xs` takes, with `i` the loop's own index as a `bigint`
/// (`enumerate_for`): no function of tests/programs/enumerate-loops.lsc
/// builds the list of pairs, which the snapshot then copied again, a loop
/// over a parameter it only reads makes no copy, and a loop in a waiting
/// function over a `mut` list it changes still reads a snapshot. The
/// golden run checks that the loops print what native prints. The JS
/// check runs without `node`.
#[test]
fn enumerate_loops_build_no_pairs_on_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/enumerate-loops.lsc");
    let js = built_js(&path, NODE_MAIN);
    let function = |name: &str| {
        let head = [format!("function $f_{name}("), format!("function* $f_{name}(")]
            .into_iter()
            .find(|head| js.contains(head.as_str()))
            .unwrap_or_else(|| panic!("`{name}` in the JS"));
        js.split(head.as_str()).nth(1).unwrap().split("\n}\n").next().unwrap().to_string()
    };
    for name in ["main", "weighted", "pairs", "later"] {
        let body = function(name);
        assert!(!body.contains("$listEnumerate("), "`{name}` builds the pairs:\n{body}");
    }
    let weighted = function("weighted");
    assert!(!weighted.contains("$listCopy("), "`weighted` copies the list it only reads:\n{weighted}");
    assert!(weighted.contains("$BigInt("), "`weighted`'s index is no `bigint`:\n{weighted}");
    let later = function("later");
    assert!(later.contains("$listCopy($v_seen)"), "`later` reads `seen` with no snapshot:\n{later}");
}

/// Writing one field of a struct does not copy its other list fields on
/// node: 60,000 writes of an int field beside a 60,000-element list, with
/// and without the poisoned prelude, finish well within a few seconds
/// each. Copying the list on every write took minutes.
#[test]
fn struct_field_writes_share_sibling_lists_on_node() {
    runs_on_node_within_cpu("node-struct-field-writes.lsc", "60,000 field writes beside a long list");
}

/// List copies, appends and string offsets stay cheap on node: 200,000
/// copies of a 64-element list, sequential slices of a string after an
/// equal string built apart was sliced, and 20,000 `bytes()` of one long
/// string between short ones, plain and poisoned, each in a few CPU
/// seconds. Before, a copy cost a `defineProperty` per element, the slices
/// compared the two strings in full on every lookup, and each long
/// `bytes()` encoded the string again.
#[test]
fn list_copies_and_string_caches_stay_cheap_on_node() {
    runs_on_node_within_cpu("node-list-copies-and-string-caches.lsc", "list copies and string caches");
}

/// The most CPU seconds one node run of `runs_on_node_within_cpu` may take.
/// The slow paths these tests guard took more than a minute (the slices)
/// and minutes (the lent lists, the field writes). Alone on a CI host
/// (Oct 9 2026) the slowest program, 1,048,576 string slices, took 3.82 s
/// plain and poisoned, and the list copies 1.61 and 2.73 s. In whole-suite
/// parallel runs on CI the slices took 5.10 and 5.20 s, over the old bound of 5.
const NODE_CPU_SECONDS: f64 = 10.0;

/// Builds `tests/programs/<name>` for node and runs it, plain and
/// poisoned, checking its expected output and that each run takes under
/// `NODE_CPU_SECONDS` (`what` names the work in the failure). Each run's
/// CPU seconds are printed.
fn runs_on_node_within_cpu(name: &str, what: &str) {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs").join(name);
    let source = std::fs::read_to_string(&path).unwrap();
    let out_dir = target_tmpdir().join(name.trim_end_matches(".lsc"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc()
            .args(["build", "--dev"])
            .arg("--target")
            .arg("node")
            .arg("--main")
            .arg(&path)
            .arg("-o")
            .arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let poisoned = out_dir.join("program.poisoned.mjs");
    write_poisoned(&script, &poisoned);
    // CPU seconds, not wall time: a shared machine can stretch the wall
    // clock many times over. POSIX `time -p` reports them on stderr.
    let timer = Path::new("/usr/bin/time");
    for script in [&script, &poisoned] {
        if !timer.exists() {
            // `within_limit`'s CPU and clock limits still apply.
            let run = run_node(script, &path);
            if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
                panic!("{failure}");
            }
            continue;
        }
        let run = within_limit(Command::new(timer).arg("-p").arg("node").arg(script), &path);
        if let Some(failure) = check_output(&path, &directive(&source, "expect"), 0, &run) {
            panic!("{failure}");
        }
        let stderr = String::from_utf8_lossy(&run.stderr);
        let seconds = |label: &str| -> f64 {
            stderr
                .lines()
                .find_map(|line| line.strip_prefix(label))
                .and_then(|rest| rest.trim().parse().ok())
                .unwrap_or_else(|| panic!("no `{label}` line from time -p:\n{stderr}"))
        };
        let cpu = seconds("user ") + seconds("sys ");
        eprintln!("{}: {cpu:.2} CPU seconds for {what}", script.display());
        assert!(cpu < NODE_CPU_SECONDS, "{}: {cpu:.2} CPU seconds for {what}", script.display());
    }
}

/// Every unsupported-feature program must fail to build for node with a
/// clean error, never wrong output at runtime: this is the hard requirement
/// of section 1.3 of the J1 scope ("unsupported-feature programs must get
/// a clean compile error ... never wrong output").
#[test]
fn unsupported_programs_get_a_clean_node_error() {
    if !node_available() {
        eprintln!("skipping node-target golden tests: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("programs_node_unsupported");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut failures = Vec::new();
    for path in sources("programs") {
        let source = std::fs::read_to_string(&path).unwrap();
        if !directive(&source, "targets").is_empty() {
            continue;
        }
        let stem = path.file_stem().unwrap();
        let script = out_dir.join(stem).with_extension("mjs");
        let build = within_limit(
            lsc()
                .args(["build", "--dev"])
                .arg("--target")
                .arg("node")
                .arg("--main")
                .arg(&path)
                .arg("-o")
                .arg(&script),
            &path,
        );
        if build.status.success() {
            continue;
        }
        let stderr = String::from_utf8_lossy(&build.stderr);
        if !stderr.trim_end().ends_with("not yet on the node target") {
            let stdout = String::from_utf8_lossy(&build.stdout);
            failures.push(format!(
                "{}: build failed without the expected message ({}):\n{stderr}{stdout}",
                path.display(),
                build.status
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// ---------------------------------------------------------------------
// Slice T1: tasks on the node target (design section 3.14,
// docs/j1-js-backend.md "Slice T1"). The golden programs above cover
// native parity; these tests cover what only node can show: the exact
// schedule, the deadlock and abort paths, and the compile-time refusals.
// ---------------------------------------------------------------------

/// Builds `source` for node into `dir/name.mjs` (and, with `poisoned`, the
/// poisoned-prelude variant).
fn build_task_script(name: &str, source: &str, poisoned: bool) -> PathBuf {
    let dir = target_tmpdir().join("node_tasks");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.lsc"));
    std::fs::write(&file, source).unwrap();
    let plain = dir.join(format!("{name}.mjs"));
    let mut command = lsc();
    command.args(["build", "--dev"]).args(NODE_MAIN).arg(&file).arg("-o").arg(&plain);
    let build = within_limit(&mut command, &file);
    assert!(build.status.success(), "{name}: compile failed: {}", String::from_utf8_lossy(&build.stderr));
    if !poisoned {
        return plain;
    }
    let poisoned_path = dir.join(format!("{name}.poisoned.mjs"));
    write_poisoned(&plain, &poisoned_path);
    poisoned_path
}

/// A program whose prints show the order in which tasks run.
const SCHEDULE_SOURCE: &str = r#"
fn say[log, fs](name: str, n: int in 0..10) -> int in 0..10:
  print(name + " " + n.text())
  n

fn worker[log, task, fs](name: str) -> int in 0..30:
  a <= say(name, 1)
  b <= say(name, 2)
  c <= say(name, 3)
  a + b + c

fn nested[log, task, fs](name: str) -> int in 0..100:
  h = task worker(name + ".x")
  print(name + " started")
  y <= say(name, 4)
  x <= h
  x + y

fn quiet[log, task, fs](name: str) -> int in 0..20:
  a = task say(name + ".a", 5)
  b = task say(name + ".b", 6)
  print(name + " waits b")
  y <= b
  print(name + " waits a")
  x <= a
  x + y

fn main[log, task, fs]():
  one = task worker("one")
  two = task worker("two")
  print("main started both")
  three = task nested("three")
  q <= quiet("q")
  print("quiet returned " + q.text())
  [r1, r2] <= [one, two]
  print("one and two: " + r1.text() + " " + r2.text())
  r3 <= three
  print("three: " + r3.text())
  tasks.all:
    task say("await.a", 7)
    task say("await.b", 8)
    print("block end")
  print("after block")
  z <= say("last", 9)
  print(z)
"#;

/// Section 3.14.3 item 9, step by step: `task` appends the child to the
/// tail of the run queue and the parent runs on; `x <= f()` on an ordinary
/// call yields once to the tail first; a finished task wakes its waiter at
/// the tail; a join waits for the newest task first. Native runs tasks in
/// parallel, so this order is node's own (one that native allows, section
/// 3.14.2), and it is the same on every run (section 3.14.10 item 3.3).
#[test]
fn node_task_schedule_is_fifo_and_repeatable() {
    if !node_available() {
        eprintln!("skipping node task schedule test: `node` does not run here");
        return;
    }
    const EXPECTED: &[&str] = &[
        "main started both",
        "three started",
        "q waits b",
        "one 1",
        "two 1",
        "three 4",
        "q.a 5",
        "q.b 6",
        "one 2",
        "two 2",
        "three.x 1",
        "q waits a",
        "quiet returned 11",
        "one 3",
        "two 3",
        "three.x 2",
        "one and two: 6 6",
        "three.x 3",
        "three: 10",
        "block end",
        "await.a 7",
        "await.b 8",
        "after block",
        "last 9",
        "9",
    ];
    for poisoned in [false, true] {
        let script = build_task_script("schedule", SCHEDULE_SOURCE, poisoned);
        for run in 0..20 {
            let out = run_node(&script, &script);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<&str> = stdout.lines().collect();
            assert_eq!(
                lines,
                EXPECTED,
                "run {run} (poisoned: {poisoned}), stderr: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.status.code(), Some(0), "run {run} (poisoned: {poisoned})");
        }
    }
}

/// `n <= h` on a plain call `h` that is the
/// only queued task runs it at once (`$waitTask`). `shut` closes `ch`,
/// which wakes `watch`, so on the FIFO schedule `watch` runs before `main`
/// resumes. A mutant that resumed `main` at once printed "main resumed"
/// first. Native runs tasks on several threads, and its order varies (in
/// 200 runs, 192 had "main resumed" first), so this is a node-only test of
/// the schedule, not a golden program.
const WAKE_ORDER_SOURCE: &str = r#"
fn watch[task, log](ch: Channel<int>):
  v <= ch.receive()
  print("watcher woke: " + (v ?: -1).text())

fn shut(ch: Channel<int>) -> int:
  now ch.close()
  7

fn ping[task](go: Channel<int>):
  _ <= go.send(1)

fn main[task, log]():
  ch = Channel<int>(capacity: 1)
  go = Channel<int>(capacity: 1)
  watcher = task watch(ch)
  pinger = task ping(go)
  tick <= go.receive()
  await pinger
  h = task shut(ch)
  n <= h
  print("main resumed: " + n.text())
  await watcher
  print("done")
"#;

#[test]
fn a_plain_task_waited_at_once_keeps_the_fifo_wake_order() {
    if !node_available() {
        eprintln!("skipping node wake order test: `node` does not run here");
        return;
    }
    for poisoned in [false, true] {
        let script = build_task_script("wake-order", WAKE_ORDER_SOURCE, poisoned);
        let out = run_node(&script, &script);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "watcher woke: -1\nmain resumed: 7\ndone\n",
            "poisoned: {poisoned}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "poisoned: {poisoned}");
    }
}

fn assert_killed(out: &std::process::Output, label: &str) {
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(
        out.status.signal(),
        Some(9),
        "{label}: expected SIGKILL, got {:?}; stderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Runs `script` with standard error on a pipe whose read end is closed
/// before node starts writing, so any write to it fails with `EPIPE`.
fn run_node_stderr_closed(script: &Path) -> std::process::Output {
    let mut child =
        Command::new("node").arg(script).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(child.stderr.take());
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut stdout_pipe = child.stdout.take().unwrap();
    let stdout = std::thread::spawn(move || {
        use std::io::Read;
        let mut bytes = Vec::new();
        stdout_pipe.read_to_end(&mut bytes).ok();
        bytes
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            panic!("{}: node took longer than 20 s with standard error closed", script.display());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    std::process::Output { status, stdout: stdout.join().unwrap(), stderr: Vec::new() }
}

/// With standard error a closed pipe, the
/// line's `fs.writeSync` throws `EPIPE`, and the kill must still run, so
/// the deadlock and abort paths end with signal 9, as native does, never
/// with exit status 0. (Its harness-driven deadlock, which the Rust lsc's
/// library built, went with its sources when it was deleted.)
#[test]
fn node_die_paths_sigkill_even_when_stderr_is_a_closed_pipe() {
    if !node_available() {
        eprintln!("skipping node deadlock test: `node` does not run here");
        return;
    }
    let abort = build_task_script("abort-stderr-closed", DEEP_PLAIN_SOURCE, false);
    let out = run_node_stderr_closed(&abort);
    assert_killed(&out, "abort with standard error closed");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n");
    let channel = build_task_script("channel-deadlock-stderr-closed", CHANNEL_DEADLOCK_SOURCE, false);
    let out = run_node_stderr_closed(&channel);
    assert_killed(&out, "channel deadlock with standard error closed");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n");
}

/// Slice T2: a LightScript program deadlocks by itself. `main` waits on a
/// channel that no task will ever send on (tests/m7_review.rs), and a
/// service runner, parked on its empty mailbox, waits with it.
const CHANNEL_DEADLOCK_SOURCE: &str = r#"
service Idle:
  fn get() -> int:
    1

fn main[task, log]():
  idle = Idle()
  one <= idle.get()
  ch = Channel<int>(capacity: 1)
  print("before")
  value <= ch.receive()
  print(value ?: one)
"#;

/// The channel deadlock ends as native's does: the output so far, the
/// exact line on standard error, then `SIGKILL`; plain and poisoned.
#[test]
fn node_channel_deadlock_matches_native() {
    if !node_available() {
        eprintln!("skipping node deadlock test: `node` does not run here");
        return;
    }
    for poisoned in [false, true] {
        let script = build_task_script("channel-deadlock", CHANNEL_DEADLOCK_SOURCE, poisoned);
        let out = run_node(&script, &script);
        assert_killed(&out, &format!("channel deadlock (poisoned: {poisoned})"));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n", "poisoned: {poisoned}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "deadlock: every task is waiting\n",
            "poisoned: {poisoned}"
        );
    }
}

/// Slice T3: a `.then` task waits on a task that waits on a channel no
/// task will ever send on, and `main` waits on the `.then` task. Native
/// prints `before`, the deadlock line, and dies by `SIGKILL` (5 of 5 runs).
const THEN_DEADLOCK_SOURCE: &str = r#"
fn stuck(ch: Channel<int>) -> int:
  ch.receive().await ?: 0

fn main[task, log]():
  ch = Channel<int>(capacity: 1)
  h = task stuck(ch)
  after = h.then.map(x => x.add(1, saturate))
  print("before")
  v <= after
  print(v)
"#;

#[test]
fn node_then_deadlock_matches_native() {
    if !node_available() {
        eprintln!("skipping node deadlock test: `node` does not run here");
        return;
    }
    for poisoned in [false, true] {
        let script = build_task_script("then-deadlock", THEN_DEADLOCK_SOURCE, poisoned);
        let out = run_node(&script, &script);
        assert_killed(&out, &format!("then deadlock (poisoned: {poisoned})"));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n", "poisoned: {poisoned}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "deadlock: every task is waiting\n",
            "poisoned: {poisoned}"
        );
    }
}

/// Slice T3: when a continuation runs relative to other tasks. The `.then`
/// task joins the tail of the run queue when `.then` runs, as a `task`
/// does; it waits for its handle there, and a finished handle wakes it at
/// the tail. Native runs tasks on several threads and its order varies:
/// for `early`, 199 of 200 native runs printed `c|a|then|end` and 1 printed
/// `a|c|then|end`; for `late`, 197 of 200 printed node's order and 3
/// printed `inner|c|late|then|end`. On every run of either target, the
/// continuation runs after its task ends. So this checks node's FIFO
/// schedule, 10 runs plain and 10 poisoned, not parity.
#[test]
fn node_schedule_runs_then_continuations_in_fifo_order() {
    if !node_available() {
        eprintln!("skipping node then order test: `node` does not run here");
        return;
    }
    const PRELUDE: &str = "fn say[log](s: str) -> int:\n  print(s)\n  1\n\nfn late[task, log]() -> int:\n  n <= task say(\"inner\")\n  print(\"late\")\n  n\n\n";
    let cases =
        [("early", "say(\"a\")", "a\nthen\nc\nend\n"), ("late", "late()", "c\ninner\nlate\nthen\nend\n")];
    for (name, first, expected) in cases {
        let source = format!(
            "{PRELUDE}fn main[task, log]():\n  tasks.all:\n    a = task {first}\n    b = a.then.map(x => print(\"then\"))\n    c = task say(\"c\")\n  print(\"end\")\n"
        );
        for poisoned in [false, true] {
            let script = build_task_script(&format!("then-order-{name}"), &source, poisoned);
            for run in 0..10 {
                let out = run_node(&script, &script);
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout),
                    expected,
                    "{name}, run {run} (poisoned: {poisoned}), stderr: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                assert_eq!(out.status.code(), Some(0), "{name}, run {run} (poisoned: {poisoned})");
            }
        }
    }
}

/// `lsc run` ends the same way on both targets when the program dies by
/// signal 9 (as found at 7810fd5). Native's `lsc run`
/// maps a child's signal to exit status 1, as the Rust lsc's src/main.rs
/// did (`status.code().unwrap_or(1)`); it does not re-raise the signal. So `lsc run --target
/// node` keeps the same mapping: the program's output and its one stderr
/// line, then exit status 1. The built program itself still dies by
/// signal 9 (`node_step_exception_takes_the_abort_path`), as a native
/// executable does.
#[test]
fn lsc_run_ends_a_killed_program_the_same_way_on_both_targets() {
    use std::os::unix::process::ExitStatusExt;
    if !node_available() {
        eprintln!("skipping node abort test: `node` does not run here");
        return;
    }
    let dir = target_tmpdir().join("lsc_run_killed");
    std::fs::create_dir_all(&dir).unwrap();
    // Native: a channel with no sender deadlocks (tests/m7_review.rs).
    let native_src = dir.join("deadlock.lsc");
    std::fs::write(
        &native_src,
        "fn main[log]():\n  ch = Channel<int>(capacity: 1)\n  print(\"before\")\n  value <= ch.receive()\n  print(value ?: 0)\n",
    )
    .unwrap();
    let native = within_limit(lsc().args(["run", "--dev"]).arg(&native_src), &native_src);
    // Node: a step that overflows node's stack takes the abort path.
    let node_src = dir.join("abort.lsc");
    std::fs::write(&node_src, DEEP_PLAIN_SOURCE).unwrap();
    let node = within_limit(lsc().args(["run", "--dev", "--target", "node"]).arg(&node_src), &node_src);
    // Node, slice T2: the same channel deadlock as native.
    let node_deadlock =
        within_limit(lsc().args(["run", "--dev", "--target", "node"]).arg(&native_src), &native_src);
    for (label, out, line) in [
        ("native deadlock", &native, "deadlock: every task is waiting\n"),
        ("node deadlock", &node_deadlock, "deadlock: every task is waiting\n"),
        ("node abort", &node, "lsc: runtime error on the node target: Maximum call stack size exceeded\n"),
    ] {
        assert_eq!(
            (out.status.code(), out.status.signal()),
            (Some(1), None),
            "{label}: `lsc run` should exit 1; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n", "{label}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), line, "{label}");
    }
}

/// `command`'s output, run again while the `node` shim it spawns is busy
/// (ETXTBSY, os error 26), up to 50 times 20 ms apart. A child another
/// test forked while the test was writing the shim holds it open for
/// writing until that child execs. lsc spawns the shim itself, so the
/// error is in its stderr, not the spawn's.
fn output_unless_busy(command: &mut Command) -> std::process::Output {
    for _ in 0..50 {
        let out = command.checked_output();
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stderr.contains("os error 26") && !stderr.contains("Text file busy") {
            return out;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the node shim stayed busy: {command:?}");
}

/// The module runs `main` only when `import.meta.main` is `true`, so on an
/// older node `lsc run --target node` would print nothing and exit 0. It
/// probes node first and refuses instead. A `node` shim on `PATH` fakes
/// each old node: a version below the minimum, and a version that passes
/// but a probe that fails (`import.meta.main` missing).
#[test]
fn lsc_run_refuses_a_node_without_import_meta_main() {
    use std::os::unix::fs::PermissionsExt;
    let hello = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/hello.lsc");
    let cases = [
        ("v22.10.0", 3, "found node v22.10.0"),
        ("v23.11.0", 3, "found node v23.11.0"),
        ("v24.1.0", 0, "found node v24.1.0"),
        ("v26.0.0", 3, "found node v26.0.0"),
    ];
    for (version, code, expected) in cases {
        let dir = target_tmpdir().join(format!("old-node-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("node");
        std::fs::write(&shim, format!("#!/bin/sh\nprintf '%s' '{version}'\nexit {code}\n")).unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = output_unless_busy(
            lsc().args(["run", "--dev", "--target", "node"]).arg(&hello).env("PATH", &dir),
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{version}: expected a failure, stderr: {stderr}");
        assert!(out.stdout.is_empty(), "{version}: something ran");
        for part in [expected, "22.18 on the 22 line, or 24.2 or later", "import.meta.main"] {
            assert!(stderr.contains(part), "{version}: the error lacks `{part}`: {stderr}");
        }
    }
    if node_available() {
        let out = lsc().args(["run", "--dev", "--target", "node"]).arg(&hello).checked_output();
        assert!(out.status.success(), "the real node was refused: {}", String::from_utf8_lossy(&out.stderr));
        assert!(!out.stdout.is_empty(), "hello printed nothing on the real node");
    }
}

/// A plain recursion deeper than node's stack, inside a task: the step
/// throws, and the `lsc run` host takes the abort path of section 3.14.6
/// item 4.1 at once (the owning functions' joins do not wait first): the
/// output so far, one line on standard error, then `SIGKILL`. Native
/// grows its task stacks, so it prints the sum; this is the node limit of
/// section 3.12 item 2, kept visible instead of silent.
const DEEP_PLAIN_SOURCE: &str = r#"
fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

fn main[log, task]():
  print("before")
  h = task deep(1000000)
  other = task deep(3)
  x <= h
  print(x)
  y <= other
  print(y)
"#;

#[test]
fn node_step_exception_takes_the_abort_path() {
    if !node_available() {
        eprintln!("skipping node abort test: `node` does not run here");
        return;
    }
    for poisoned in [false, true] {
        let script = build_task_script("abort", DEEP_PLAIN_SOURCE, poisoned);
        let out = run_node(&script, &script);
        let label = if poisoned { "abort (poisoned prelude)" } else { "abort" };
        assert_killed(&out, label);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n", "{label}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "lsc: runtime error on the node target: Maximum call stack size exceeded\n",
            "{label}"
        );
    }
}

/// Slice T4: a JS exception inside a generator's body (a plain recursion
/// past node's stack) leaves through the reader, as any other step's
/// exception: the output so far, the abort line, then `SIGKILL`. Once with
/// the pure protocol from a plain `main`, and once with the waiting
/// protocol inside the scheduler. Native grows its stacks and prints the
/// sum; this is the node limit of section 3.12 item 2.
const DEEP_GENERATOR_SOURCES: [(&str, &str); 2] = [
    (
        "pure generator",
        r#"
fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

fn items() -> Seq<int>:
  yield deep(1)
  yield deep(1000000)

fn main[log]():
  for v in items(): print(v)
"#,
    ),
    (
        "waiting generator",
        r#"
fn deep(n: int in 0..1000000) -> int:
  if n == 0: 0 else: deep(n - 1).add(1, saturate)

fn items[task]() -> Seq<int>:
  r <= task deep(1)
  yield r
  yield deep(1000000)

fn main[log, task]():
  for v in items(): print(v)
"#,
    ),
];

#[test]
fn an_exception_inside_a_generator_takes_the_abort_path() {
    if !node_available() {
        eprintln!("skipping node abort test: `node` does not run here");
        return;
    }
    for (name, source) in DEEP_GENERATOR_SOURCES {
        for poisoned in [false, true] {
            let script = build_task_script(&name.replace(' ', "-"), source, poisoned);
            let out = run_node(&script, &script);
            let label = if poisoned { format!("{name} (poisoned prelude)") } else { name.to_string() };
            assert_killed(&out, &label);
            assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n", "{label}");
            assert_eq!(
                String::from_utf8_lossy(&out.stderr),
                "lsc: runtime error on the node target: Maximum call stack size exceeded\n",
                "{label}"
            );
        }
    }
}

/// Section 3.14.3 item 4.5.2 and 3.14.10 item 6.3: the protocol is chosen
/// per item type. In `node-generator-waits.lsc`, a waiting `Seq<int>`
/// generator makes every reader of `Seq<int>` and `Iterator<int>` waiting,
/// and the pure `fixed` keeps its body; the pure `Seq<String>` generator's
/// reader stays a plain function.
#[test]
fn generator_protocols_follow_the_item_type() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/node-generator-waits.lsc");
    let js = built_js(&path, NODE_MAIN);
    for waiting in ["function* $f_drain(", "function* $f_drainAny(", "function* $f_fixed("] {
        assert!(js.contains(waiting), "expected {waiting} in the emitted module");
    }
    for plain in ["function $f_joined(", "function* $f_words("] {
        assert!(js.contains(plain), "expected {plain} in the emitted module");
    }
    assert!(js.contains("$seqNextPure("), "the `Seq<str>` reader reads with the pure protocol");
    // A pure generator's body yields no request, even in a waiting set.
    let fixed = js.split("function* $f_fixed(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(!fixed.contains("$INNER"), "`fixed` yields a request:\n{fixed}");
}

/// `xs[i]` with a `bigint` `i` reads through `$Number(i)`, as
/// `$listGet` does. A `bigint` key is converted to a string first, which
/// made lib/regex's Pike VM several times slower on node.
#[test]
fn a_list_index_read_at_a_bigint_reads_through_a_number() {
    let source = r#"
fn pick(xs: List<int>, i: int) -> int:
  if i >= 0 and i < xs.length(): xs[i] else: -1

fn main[log]():
  print(pick([4, 5, 6], 1).text())
"#;
    let js = built_js(&written("bigint-index", source), NODE_MAIN);
    let pick = js.split("function $f_pick(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(pick.contains("[$Number($v_i)]"), "expected a number key in `pick`:\n{pick}");
}

/// Section 3.14.3 item 5 and 3.14.10 item 6.4: `sortedBy` and `parallelMap`
/// call their closure where no wait can happen. A closure that waits
/// directly is refused by the checker. One that calls a waiting function
/// without a wait is refused by rule S9 first, which asks for its wait;
/// with the wait it waits directly. (The node target's waiting analysis
/// still refuses one that reaches it.)
#[test]
fn waiting_closures_passed_to_sort_by_or_parallel_map_are_refused() {
    let prelude = "fn one(v: int in 0..10) -> int in 0..10:\n  v\n\nfn key[task](v: int in 0..10) -> int in 0..10:\n  (task one(v)).await\n\n";
    let cases = [
        ("sortedBy, direct wait", "xs.sortedBy(v => (task one(v)).await)", "cannot wait"),
        ("parallelMap, direct wait", "xs.parallelMap(v => (task one(v)).await)", "cannot wait"),
        ("sortedBy, waiting callee", "xs.sortedBy(v => key(v))", "`key` waits for I/O"),
        ("parallelMap, waiting callee", "xs.parallelMap(v => key(v))", "`key` waits for I/O"),
    ];
    for (i, (label, call, expected)) in cases.into_iter().enumerate() {
        let source = format!(
            "{prelude}fn main[log, task]():\n  xs: List<int in 0..10> = [3, 1, 2]\n  ys = {call}\n  print(ys.length())\n"
        );
        let path = written(&format!("waiting-closure-{i}"), &source);
        let out = path.with_extension("mjs");
        let mut command = lsc();
        command.args(["build", "--dev", "--target", "node"]).arg(&path).arg("-o").arg(&out);
        let build = within_limit(&mut command, &path);
        assert!(!build.status.success(), "{label}: compiled for node");
        let stderr = String::from_utf8_lossy(&build.stderr);
        assert!(stderr.contains(expected), "{label}: unexpected error {stderr}");
    }
}

/// Sets this test process's umask to 022, which its children inherit: the
/// expected outputs print file modes made under 022, and a box may run with
/// another umask (one uses 077). `tests/m11.rs` sets it per child.
fn pin_umask() {
    #[cfg(target_os = "macos")]
    type Mode = u16;
    #[cfg(not(target_os = "macos"))]
    type Mode = u32;
    unsafe extern "C" {
        fn umask(mask: Mode) -> Mode;
    }
    // SAFETY: umask(2) only sets the process's file mode creation mask.
    unsafe {
        umask(0o022);
    }
}

/// Scrub-on-write:
/// a partial standard error line held across `clock.sleepMs`, with the
/// scrub's switch on as built and off in this test's own copy, run plain and
/// under the poisoned prelude, as this file runs its programs. The
/// scheduler keeps its blocking wait for the sleep while a line is held
/// (the coordinator's ruling): under the
/// prelude node's own timer dispatch throws, so a wait through node's
/// event loop would stop the program there. Each run exits 0 with its
/// output.
#[test]
fn a_held_scrub_line_across_a_sleep_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("scrub_held_sleep");
    std::fs::create_dir_all(&out_dir).unwrap();
    let path = out_dir.join("program.lsc");
    std::fs::write(
        &path,
        "fn main[log, stdio.error, clock]():\n  _ <= stdio.error.write(\"held \".bytes())\n  await clock.sleepMs(300)\n  log(\"woke\")\n",
    )
    .unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc().args(["build", "--dev", "--target", "node", "--main"]).arg(&path).arg("-o").arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    // The build has the switch on; the off copy is this test's own.
    let on_text = "function $scrubOn() {\n  return true;\n}";
    let js = std::fs::read_to_string(&script).unwrap();
    assert_eq!(js.matches(on_text).count(), 1);
    let on = script.clone();
    let script = out_dir.join("program.off.mjs");
    std::fs::write(&script, js.replacen(on_text, "function $scrubOn() {\n  return false;\n}", 1)).unwrap();
    let mut outcomes = Vec::new();
    for (label, module) in [("off", &script), ("on", &on)] {
        let poisoned = out_dir.join(format!("program.{label}.poisoned.mjs"));
        write_poisoned(module, &poisoned);
        for (how, run_script) in [("plain", module.clone()), ("poisoned", poisoned)] {
            let start = Instant::now();
            let run = run_node(&run_script, &path);
            let got = (
                label,
                how,
                run.status.code(),
                start.elapsed().as_millis(),
                String::from_utf8_lossy(&run.stdout).into_owned(),
                String::from_utf8_lossy(&run.stderr).into_owned(),
            );
            println!("scrub held sleep: {got:?}");
            outcomes.push(got);
        }
    }
    for (label, how, status, _, stdout, stderr) in &outcomes {
        assert_eq!(
            (*status, stdout.as_str(), stderr.as_str()),
            (Some(0), "woke\n", "held "),
            "{label} {how}"
        );
    }
}

/// Scrub-on-write's write routes
/// under the poisoned prelude, with the switch off and on (on as built
/// by default, off only in this test's own copy): a whole line and a held partial line on
/// standard error and a line on standard output come out as written. node's
/// `fs.writeSync` reads a typed array's length through
/// `%TypedArray%.prototype.byteLength`, which the prelude poisons, so the
/// routes write through a `DataView` (jsgen-runtime-caps.js, `$writeView`).
#[test]
fn scrub_routes_write_under_the_poisoned_prelude_on_node() {
    if !node_available() {
        eprintln!("skipping: `node` does not run here");
        return;
    }
    let out_dir = target_tmpdir().join("scrub_routes_poisoned");
    std::fs::create_dir_all(&out_dir).unwrap();
    let path = out_dir.join("program.lsc");
    std::fs::write(
        &path,
        "fn main[log, stdio.error]():\n  log.error(\"line one\")\n  _ <= stdio.error.write(\"held tail\".bytes())\n  log(\"out\")\n",
    )
    .unwrap();
    let script = out_dir.join("program.mjs");
    let build = within_limit(
        lsc().args(["build", "--dev", "--target", "node", "--main"]).arg(&path).arg("-o").arg(&script),
        &path,
    );
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    // The build has the switch on; the off copy is this test's own.
    let on_text = "function $scrubOn() {\n  return true;\n}";
    let js = std::fs::read_to_string(&script).unwrap();
    assert_eq!(js.matches(on_text).count(), 1);
    let on = script.clone();
    let script = out_dir.join("program.off.mjs");
    std::fs::write(&script, js.replacen(on_text, "function $scrubOn() {\n  return false;\n}", 1)).unwrap();
    for (label, module) in [("off", &script), ("on", &on)] {
        let poisoned = out_dir.join(format!("program.{label}.poisoned.mjs"));
        write_poisoned(module, &poisoned);
        for (how, run_script) in [("plain", module.clone()), ("poisoned", poisoned)] {
            let run = run_node(&run_script, &path);
            assert_eq!(
                (
                    run.status.code(),
                    String::from_utf8_lossy(&run.stdout).into_owned(),
                    String::from_utf8_lossy(&run.stderr).into_owned()
                ),
                (Some(0), "out\n".to_string(), "line one\nheld tail".to_string()),
                "switch {label}, {how}"
            );
        }
    }
}

/// The name of the function whose call holds byte `at` of `js` among its
/// arguments: the identifier before the nearest `(` that encloses `at`, or
/// "" where a `{`, `}` or `;` outside parentheses comes first, so `at` is
/// in no call's argument list. A paren inside a string literal before `at`
/// can mislead it; the caller looks only at calls of `finish`, whose
/// arguments here hold no such string.
fn enclosing_callee(js: &str, at: usize) -> &str {
    let bytes = js.as_bytes();
    let mut depth = 0usize;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' => depth += 1,
            b'(' if depth == 0 => {
                let end = i;
                let mut start = end;
                while start > 0
                    && (bytes[start - 1].is_ascii_alphanumeric() || b"_$.".contains(&bytes[start - 1]))
                {
                    start -= 1;
                }
                return &js[start..end];
            }
            b'(' => depth -= 1,
            b'{' | b'}' | b';' if depth == 0 => return "",
            _ => {}
        }
    }
    ""
}

/// L1: in tests/programs/param-defaults-by-receiver.lsc, the linker fills
/// each `.finish(a, b)` by the method's name with `SyntheticStatus.finish`'s
/// default for `cause`, `"reply_rejected"`, and a call that reaches another
/// `finish` (a changing method's, a service's, `x?.finish`, an interface's,
/// a bound's or one in a copied block) takes its two arguments as written.
/// The program's output can't show every such call keeping a filled
/// argument (node drops a JS call's extra argument), so this reads the JS:
/// every call of a `finish` that passes the default's value is a call of
/// `SyntheticStatus`'s, and some call is.
#[test]
fn a_default_reaches_only_its_own_method_in_the_node_build() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/param-defaults-by-receiver.lsc");
    let js = built_js(&path, NODE_MAIN);
    let value = "\"reply_rejected\"";
    let mut owned = 0;
    let mut foreign: Vec<String> = Vec::new();
    for (at, _) in js.match_indices(value) {
        let callee = enclosing_callee(&js, at);
        if !callee.contains("finish") {
            continue;
        }
        if callee.contains("SyntheticStatus") {
            owned += 1;
        } else {
            let line = js[..at].rsplit('\n').next().unwrap_or("");
            let rest = js[at..].split('\n').next().unwrap_or("");
            foreign.push(format!("{callee}: {line}{rest}"));
        }
    }
    assert!(owned > 0, "no call of `SyntheticStatus`'s `finish` passes {value}:\n{js}");
    assert!(foreign.is_empty(), "calls of another `finish` pass {value}:\n{}", foreign.join("\n"));
}
