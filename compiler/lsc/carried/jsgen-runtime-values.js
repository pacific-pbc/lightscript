
// ---------------------------------------------------------------------
// Slice 4: interface values, the Hasher, struct-keyed maps, `sortBy`, and
// structural `==` (docs/j1-js-backend.md, "Slice 4"). Every built-in used
// here was captured above, or is captured in this section at load.
// ---------------------------------------------------------------------

// An interface value: a frozen, null-prototype `{ v, t }` of a payload and
// its vtable (jsgen/interfaces.rs). The object literal defines both
// properties directly, so no setter on `Object.prototype` runs. Its
// interface's name is a private field of `$IfaceStamp`, put on before the
// freeze (a `$StampBase` class, jsgen-runtime.js), for a union's class test.
class $IfaceStamp extends $StampBase {
  #name;
  constructor(o, name) {
    super(o);
    this.#name = name;
  }
  static nameOf(v) {
    return v !== null && typeof v === "object" && #name in v ? v.#name : undefined;
  }
}

const $ifaceNameOf = $IfaceStamp.nameOf;

function $iface(v, t, name) {
  const o = { __proto__: null, v: v, t: t };
  new $IfaceStamp(o, name);
  $ObjectFreeze(o);
  return o;
}

function $isIface(v, name) {
  return $ifaceNameOf(v) === name;
}

// The value inside `v`, through every interface value it is nested in
// (`session is State`); any other value is
// itself.
function $ifaceInner(v) {
  while ($ifaceNameOf(v) !== undefined) v = v.v;
  return v;
}

// `$ifaceInner(v)` when `v` is a value of one of the interfaces `names`,
// and `v` itself otherwise: `x: Left | Right | Item` narrowed to `Left |
// Item` keeps a `Left` value and reads the `Item` inside a `Right` one, as
// native does (`codegen::unions`, `coerce`).
function $ifaceInnerOf(v, names) {
  const name = $ifaceNameOf(v);
  if (name === undefined) return v;
  for (let i = 0; i < names.length; i++) {
    if (names[i] === name) return $ifaceInner(v);
  }
  return v;
}

// The name of the type inside `v`, an interface value, through every
// interface value it is nested in: the innermost vtable's `$c`, as native's
// type marker names it (`codegen::type_name`), so `Box<int>` and
// `Box<String>` differ. `undefined` for any other value.
function $ifaceType(v) {
  let t;
  while ($ifaceNameOf(v) !== undefined) {
    t = v.t;
    v = v.v;
  }
  return t === undefined ? undefined : t.$c;
}

// An interface value across a library export (docs/j1-js-backend.md,
// "Interface values across a library export"). JS gets a handle: a frozen,
// null-prototype object with no own properties. The interface value is a
// private field of `$HandleStamp`, put on before the freeze; the value's
// own `$IfaceStamp` names its interface, by the linked name. The `{ v, t }`
// itself never leaves this module: its vtable functions check nothing. The
// module does not export the class, no method writes `#value`, and each
// module instance evaluates its own class, so a handle from another build
// or another instance has no `#value` here.
class $HandleStamp extends $StampBase {
  #value;
  constructor(o, value) {
    super(o);
    this.#value = value;
  }
  // The interface value of `h`, a handle this module instance made;
  // otherwise `undefined`. `#value in h` runs no getter and no `Proxy`
  // trap.
  static heldBy(h) {
    return h !== null && typeof h === "object" && #value in h ? h.#value : undefined;
  }
}

const $handleHeldBy = $HandleStamp.heldBy;

// A fresh handle for each result: lsc values have no identity. `$handle`
// (jsgen-runtime-tasks.js) stamps it, then freezes it, as it does a
// channel's.
function $handleOut(v) {
  return $handle($HandleStamp, v);
}

// What a brand miss at an export adds to its message: a struct, a handle
// or a capability object from another build, a page build's or a lone
// library's, has none of this module's brands, and the boundary cannot
// tell it from any other wrong object.
const $otherBuild =
  "; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`";

// An export's parameter of interface type `iface` (the linked name; `shown`
// is its `.d.ts` name): the value a handle of this module instance holds,
// or a `TypeError` naming the parameter. `adopt` is the interface's adapter
// when it takes a JS object (jsgen/objects.rs): any value that is not a
// handle goes to it. Otherwise `adopt` is the reason it takes none, for the
// error.
function $handleIn(h, iface, shown, label, adopt) {
  const v = $handleHeldBy(h);
  if (v === undefined) {
    const other = `${label}: expected a ${shown} handle; a handle works only in the copy of the library that made it`;
    if (typeof adopt !== "function") {
      throw new $TypeErrorCtor(`${other}, and ${shown} takes no JS object: ${adopt}${$otherBuild}`);
    }
    // A handle of another copy of the library is refused with the hint
    // above before the adapter runs: an interface with no fields and no
    // methods would take it.
    if ($looksLikeHandle(h)) throw new $TypeErrorCtor(other + $otherBuild);
    for (let a = $adopting; a !== null; a = a.up) {
      if (a.o === h && a.i === iface) {
        throw new $TypeErrorCtor(`${label}: the object holds itself; an lsc value cannot`);
      }
    }
    const up = $adopting;
    $adopting = { __proto__: null, o: h, i: iface, up };
    try {
      return adopt(h, label);
    } finally {
      $adopting = up;
    }
  }
  // The held interface goes by its linked name, so two interfaces named
  // alike in two packages still differ in the message.
  const held = $ifaceNameOf(v);
  if (held !== iface) throw new $TypeErrorCtor(`${label}: expected a ${shown} handle, not a ${held} handle`);
  return v;
}

const $ObjectIsFrozen = Object.isFrozen;
const $ownKeys = Reflect.ownKeys;
const $FunctionProto = $ObjectGetPrototypeOf(function () {});

// The JS objects whose adapters are running, each with the interface it is
// adopted as, innermost first, as a chain of null-prototype links. An
// adapter that reaches an object already here as the same interface,
// through an interface field, refuses it: an lsc value is finite, and the
// adapter would otherwise recurse until the stack overflows. Each pair can
// appear once on a path, so a fixed object graph ends. One object reached
// as another interface, or twice on separate paths, is no cycle, and
// passes. A getter that returns a new object on each read is not caught:
// the adapter recurses until a `RangeError`, which rejects the call.
let $adopting = null;

// Whether `h` has a handle's shape: a frozen object with a `null` prototype
// and no own keys. It runs before an adapter reads `h`, so a `Proxy`'s
// `getPrototypeOf` trap runs here first; a trap that throws means no.
function $looksLikeHandle(h) {
  try {
    return (
      h !== null &&
      typeof h === "object" &&
      $ObjectGetPrototypeOf(h) === null &&
      $ObjectIsFrozen(h) &&
      $ownKeys(h).length === 0
    );
  } catch (e) {
    return false;
  }
}

// A JS object as an interface value (docs/j1-js-backend.md, "A JS object as
// an interface value"). An adapter first requires an object; a function
// would bring `Function.prototype`'s `call`, `bind` and its own `name` and
// `length`. `wanted` names what the parameter takes. A promise of any
// realm is refused too, as an export parameter, as a field and as a JS
// method's result: an lsc value has no pending state, so nothing would
// ever wait for it, and an interface with no fields and no methods would
// take it, its rejection unhandled. The refusal gives the
// rejection a handler that ignores it, as `$jsNotPromise` does.
function $jsObject(o, label, wanted) {
  if (o === null || typeof o !== "object") throw new $TypeErrorCtor(`${label}: expected ${wanted}`);
  if ($isPromise(o)) {
    throw new $TypeErrorCtor(`${label}: expected ${wanted}, not a promise; an lsc value cannot wait for one`);
  }
}

// One read of the method `key` of the host's object `o`, through its
// prototype chain, as the host's own code reads it, so a class instance's
// methods are found: a getter or a `Proxy` trap on `o` runs here, once per
// export call. A method that `o` gets from the realm's own
// `Object.prototype` or `Function.prototype`, such as `toString`, is
// refused (`$jsOwnMember`): `{}` is no implementation.
function $jsMethod(o, key, label) {
  const f = o[key];
  if (typeof f !== "function") throw new $TypeErrorCtor(`${label}.${key}: expected a function`);
  $jsOwnMember(o, key, label, "method");
  return f;
}

// Refuses the member `key` of the host's object `o`, a "field" or a
// "method", when its owner on `o`'s prototype chain is the realm's own
// `Object.prototype` or `Function.prototype`: a built-in such as
// `toString`, or a data member or an accessor planted there. It runs after
// the member's read and check. The walk reads descriptors only, so it runs
// no getter; on a `Proxy`, its `getOwnPropertyDescriptor` and
// `getPrototypeOf` traps run. The read before it runs a planted getter
// once, which can define the member on `o` and so pass the walk: that is
// same-realm host code, which section 3.14.9 leaves out of scope until
// J4. A chain that never ends, which only a `Proxy` can
// make, is refused at 1000 steps.
function $jsOwnMember(o, key, label, what) {
  let p = o;
  for (let steps = 0; p !== null; steps++) {
    if (steps === 1000) throw new $TypeErrorCtor(`${label}.${key}: the object's prototype chain does not end`);
    if ($getOwnPropertyDescriptor(p, key) !== undefined) {
      if (p === $ObjectProto || p === $FunctionProto) {
        throw new $TypeErrorCtor(`${label}.${key}: expected a ${what} of the object, not a built-in one`);
      }
      return;
    }
    p = $ObjectGetPrototypeOf(p);
  }
}

// A JS method's result where lsc expects a primitive: an object here is
// most often a promise, and lsc cannot wait for one. `what` names the type.
// The JS entry's `catch` gives a refused promise its handler
// (`$dropRefused`), as it does for every result type.
function $jsPlainResult(r, label, what) {
  if (r !== null && (typeof r === "object" || typeof r === "function")) {
    throw new $TypeErrorCtor(
      `${label}: expected ${what}, not an object; a JS method must not wait, so it cannot return a promise`
    );
  }
}

// A JS method with no result must return `undefined`. An `async` method
// returns a promise: its work would run after lsc code goes on.
function $jsVoidResult(r, label) {
  if (r !== undefined) {
    throw new $TypeErrorCtor(
      `${label}: expected undefined; a JS method with no result must not return a value or wait`
    );
  }
}

const $promiseThen = globalThis.Promise.prototype.then;
const $ignore = () => {};

// Whether `r` is a promise of any realm; if it is, its rejection gets a
// handler that ignores it. The test is the captured `then`, which refuses
// any other value before it reads anything, so a thenable's own `then`
// never runs. On a promise, `then` reads `constructor`, which a subclass
// can serve with a getter; a getter that throws makes it no promise here.
// Its fulfilment is ignored too: the derived promise then never resolves
// with the value, so it never reads a `then` the value may grow later.
function $isPromise(r) {
  try {
    $apply($promiseThen, r, [$ignore, $ignore]);
  } catch (e) {
    return false;
  }
  return true;
}

// A JS method's result where lsc takes an interface value: a promise of
// any realm is refused before the adapter reads it, as `$jsPlainResult`
// refuses an object where lsc takes a primitive. An interface with no
// fields and no methods would otherwise take an `async` method's promise as
// its value, and the promise's rejection would have no handler.
// A thenable, and a promise subclass whose `constructor`
// getter throws, pass to the adapter (`$isPromise`).
function $jsNotPromise(r, label, what) {
  if (!$isPromise(r)) return;
  throw new $TypeErrorCtor(
    `${label}: expected ${what}, not a promise; a JS method must not wait, so it cannot return a promise`
  );
}

// A refused result that is a promise of any realm, most often an `async`
// method's, gets a handler that ignores its rejection: the refusal already
// reports the error, and node would also report the rejection as unhandled,
// or stop the process for it. The JS entry calls it for a refused result
// of any type, and when the method throws (`r` is then `undefined`), with
// no lsc task current (`$isPromise`).
function $dropRefused(r) {
  $isPromise(r);
}

// A vtable is a null-prototype object literal of functions this module
// generated; it is frozen once, at load.
function $vtable(t) {
  return $ObjectFreeze(t);
}

// ---------------------------------------------------------------------
// The Hasher: SipHash-2-4, fed as native's `lsc_hasher_*`
// (runtime/maps.lsc), which uses SipHash-1-3; no program sees a hash, so
// the targets need not agree (docs/m22-interfaces.md, item 8). In
// `bigint` for the 64-bit lanes. Each `add` feeds
// its byte length (8 bytes, little-endian) before its bytes, so ["ab", "c"]
// and ["a", "bc"] hash apart. An integer feeds its width's bytes in
// little-endian two's complement, a bool one byte (0 or 1), a string its
// UTF-8 bytes, as native stores them.
//
// The key is one random 128-bit seed per process, as native's is on its
// hosted targets (on bare metal, none-arm64, native's seed is not secret:
// docs/m22-interfaces.md, item 8), read
// once from the captured `crypto.getRandomValues`. It is read at load, before
// a program can change a built-in: node's `getRandomValues` called after the
// poisoned prelude fails on `Array.prototype[Symbol.iterator]`. Cloudflare
// Workers refuse random values in global scope; there
// the load-time read throws, and the first hash reads the seed. A hash is
// never observable by a program: it only places a key in a map's index.
// ---------------------------------------------------------------------

const $mask64 = 0xffffffffffffffffn;
const $cryptoObject = globalThis.crypto;
const $getRandomValuesFn = $cryptoObject.getRandomValues;
const $Uint32ArrayCtor = globalThis.Uint32Array;
const $Uint8ArrayCtor = globalThis.Uint8Array;
const $seedWords = new $Uint32ArrayCtor(4);
let $seeded = false;
let $seedK0 = 0n;
let $seedK1 = 0n;

function $rotl64(x, b) {
  return ((x << b) | (x >> (64n - b))) & $mask64;
}

function $sipRound(h) {
  h.v0 = (h.v0 + h.v1) & $mask64;
  h.v1 = $rotl64(h.v1, 13n) ^ h.v0;
  h.v0 = $rotl64(h.v0, 32n);
  h.v2 = (h.v2 + h.v3) & $mask64;
  h.v3 = $rotl64(h.v3, 16n) ^ h.v2;
  h.v0 = (h.v0 + h.v3) & $mask64;
  h.v3 = $rotl64(h.v3, 21n) ^ h.v0;
  h.v2 = (h.v2 + h.v1) & $mask64;
  h.v1 = $rotl64(h.v1, 17n) ^ h.v2;
  h.v2 = $rotl64(h.v2, 32n);
}

function $sipWord(h, word) {
  h.v3 ^= word;
  $sipRound(h);
  $sipRound(h);
  h.v0 ^= word;
}

// `lsc_hasher_init_seed`. The pending tail word is kept as two 32-bit
// halves, so a byte costs no `bigint` work until a word completes.
function $hasherSeeded(k0, k1) {
  return {
    __proto__: null,
    v0: 0x736f6d6570736575n ^ k0,
    v1: 0x646f72616e646f6dn ^ k1,
    v2: 0x6c7967656e657261n ^ k0,
    v3: 0x7465646279746573n ^ k1,
    length: 0,
    tailLo: 0,
    tailHi: 0,
    tailLength: 0,
  };
}

function $readSeed() {
  $apply($getRandomValuesFn, $cryptoObject, [$seedWords]);
  $seedK0 = ($BigInt($seedWords[1]) << 32n) | $BigInt($seedWords[0]);
  $seedK1 = ($BigInt($seedWords[3]) << 32n) | $BigInt($seedWords[2]);
  $seeded = true;
}

// shake: with $hasherNew
try {
  $readSeed();
} catch (e) {
  // A Worker's global scope: the first hash reads the seed. This takes
  // every load-time error, not only that refusal; any other one comes
  // back at the first hash, which reads again and throws out of the map
  // call, so no map hashes with the unset `0n` keys.
}

function $hasherNew() {
  if (!$seeded) $readSeed();
  return $hasherSeeded($seedK0, $seedK1);
}

// `hashByte` (runtime/maps.lsc): `b` is an integer in 0..255.
function $hasherByte(h, b) {
  const n = h.tailLength;
  if (n < 4) h.tailLo = (h.tailLo | (b << (8 * n))) >>> 0;
  else h.tailHi = (h.tailHi | (b << (8 * (n - 4)))) >>> 0;
  h.length++;
  if (n === 7) {
    $sipWord(h, ($BigInt(h.tailHi) << 32n) | $BigInt(h.tailLo));
    h.tailLo = 0;
    h.tailHi = 0;
    h.tailLength = 0;
  } else {
    h.tailLength = n + 1;
  }
}

// The 8-byte little-endian length prefix of one `add`.
function $hasherLength(h, n) {
  let rest = n;
  for (let i = 0; i < 8; i++) {
    const b = rest % 256;
    $hasherByte(h, b);
    rest = (rest - b) / 256;
  }
}

function $hasherAddInt(h, v, bits) {
  const count = bits / 8;
  $hasherLength(h, count);
  let u = $bitsEncode($big(v), bits);
  for (let i = 0; i < count; i++) {
    $hasherByte(h, $Number(u & 0xffn));
    u >>= 8n;
  }
}

function $hasherAddBool(h, v) {
  $hasherLength(h, 1);
  $hasherByte(h, v ? 1 : 0);
}

// Bytes of a `Uint8Array` this runtime owns: an indexed read of a typed
// array reads its buffer and never consults a prototype.
function $hasherAddU8(h, u8, n) {
  $hasherLength(h, n);
  for (let i = 0; i < n; i++) $hasherByte(h, u8[i]);
}

function $hasherAddString(h, s) {
  const u8 = $teEncode(s);
  $hasherAddU8(h, u8, $byteLength(u8));
}

// A Hasher is never copied: the checker rejects a Hasher binding, and a
// Hasher passes only as a `mut` argument, as its caller holds it
// (docs/m22-interfaces.md, item 8). `copyValue` in compiler/lsc/js_gen.lsc
// keeps this copy as a defensive arm only (docs/j1-js-backend.md).
function $hasherCopy(h) {
  return {
    __proto__: null,
    v0: h.v0,
    v1: h.v1,
    v2: h.v2,
    v3: h.v3,
    length: h.length,
    tailLo: h.tailLo,
    tailHi: h.tailHi,
    tailLength: h.tailLength,
  };
}

// `lsc_hasher_finish`, with SipHash-2-4's 2 and 4 rounds where native
// takes 1 and 3.
function $hasherFinish(h) {
  const tail = ($BigInt(h.tailHi) << 32n) | $BigInt(h.tailLo);
  $sipWord(h, tail | (($BigInt(h.length) << 56n) & $mask64));
  h.v2 ^= 0xffn;
  for (let i = 0; i < 4; i++) $sipRound(h);
  return h.v0 ^ h.v1 ^ h.v2 ^ h.v3;
}

// ---------------------------------------------------------------------
// Struct-keyed maps (`Map<K, V>` with `K` a struct or `Bytes`): a frozen,
// null-prototype wrapper, like a primitive-keyed map, whose record lives
// only in `$kmapStore`. `entries` is a host `Map` from each entry cell to
// itself, in insertion order; `index` is a host `Map` from a key's hash to
// the first cell of its bucket, chained through `next`. `hash` and `eq` are
// the key type's `Key` methods (jsgen/keys.rs), so equal keys are found by
// the key's own `equals`, as native's `map_find` does: it compares the
// stored key with the one looked up, in that order.
// ---------------------------------------------------------------------

const $kmapStore = new $WeakMapCtor();

function $kmapNew(hash, eq) {
  const w = $ObjectFreeze($ObjectCreate(null));
  $weakMapSet($kmapStore, w, {
    __proto__: null,
    entries: new $MapCtor(),
    index: new $MapCtor(),
    hash: hash,
    eq: eq,
  });
  return w;
}

function $isKmap(v) {
  return $weakMapHas($kmapStore, v);
}

function $kmapRecord(w) {
  return $weakMapGet($kmapStore, w);
}

function $kmapHash(m, k) {
  const h = $hasherNew();
  m.hash(k, new $Box(h));
  return $hasherFinish(h);
}

// The cell holding a key equal to `k` (hash `hash`), or `null`.
function $kmapFind(m, k, hash) {
  let c = $apply($mapHasFn, m.index, [hash]) ? $apply($mapGetFn, m.index, [hash]) : null;
  while (c !== null) {
    if (m.eq(c.k, k)) return c;
    c = c.next;
  }
  return null;
}

// A new cell goes at the end of its bucket, so keys of one hash are tried
// in insertion order, as native's linear probing tries them.
function $kmapInsert(m, k, v, hash) {
  const c = { __proto__: null, k: k, v: v, hash: hash, next: null };
  if ($apply($mapHasFn, m.index, [hash])) {
    let last = $apply($mapGetFn, m.index, [hash]);
    while (last.next !== null) last = last.next;
    last.next = c;
  } else {
    $apply($mapSetFn, m.index, [hash, c]);
  }
  $apply($mapSetFn, m.entries, [c, c]);
}

function $kmapLength(w, safe) {
  return $narrow($BigInt($apply($mapSizeGetter, $kmapRecord(w).entries, [])), safe);
}

function $kmapGet(w, k) {
  const m = $kmapRecord(w);
  const c = $kmapFind(m, k, $kmapHash(m, k));
  return c === null ? null : c.v;
}

function $kmapHas(w, k) {
  const m = $kmapRecord(w);
  return $kmapFind(m, k, $kmapHash(m, k)) !== null;
}

// A replaced key keeps its entry's position and its first key, as native.
function $kmapSet(w, k, v) {
  const m = $kmapRecord(w);
  const hash = $kmapHash(m, k);
  const c = $kmapFind(m, k, hash);
  if (c !== null) c.v = v;
  else $kmapInsert(m, k, v, hash);
  return w;
}

function $kmapRemove(w, k) {
  const m = $kmapRecord(w);
  const hash = $kmapHash(m, k);
  let prev = null;
  let c = $apply($mapHasFn, m.index, [hash]) ? $apply($mapGetFn, m.index, [hash]) : null;
  while (c !== null && !m.eq(c.k, k)) {
    prev = c;
    c = c.next;
  }
  if (c === null) return null;
  if (prev !== null) prev.next = c.next;
  else if (c.next !== null) $apply($mapSetFn, m.index, [hash, c.next]);
  else $apply($mapDeleteFn, m.index, [hash]);
  $apply($mapDeleteFn, m.entries, [c]);
  return c.v;
}

// Walks the cells in insertion order through the captured `forEach`.
function $kmapEach(w, fn) {
  $apply($mapForEachFn, $kmapRecord(w).entries, [(c) => fn(c.v, c.k)]);
}

function $kmapCopy(w) {
  const from = $kmapRecord(w);
  const out = $kmapNew(from.hash, from.eq);
  const m = $kmapRecord(out);
  $apply($mapForEachFn, from.entries, [
    (c) => {
      $kmapInsert(m, c.k, c.v, c.hash);
    },
  ]);
  return out;
}

function $kmapKeys(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $kmapEach(w, (v, k) => {
    $madePush(out, plain, k);
  });
  return out;
}

function $kmapValues(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $kmapEach(w, (v) => {
    $madePush(out, plain, v);
  });
  return out;
}

function $kmapEntries(w) {
  const out = new $Array(0);
  const plain = $chainPlain();
  $kmapEach(w, (v, k) => {
    $madePush(out, plain, $tuple({ __proto__: $NoProto, 0: k, 1: v }));
  });
  return out;
}

// `pairs` is read plainly, as `$mapFromPairs` reads it (jsgen-runtime.js,
// "Reading a list this runtime made").
function $kmapFromPairs(pairs, hash, eq) {
  const out = $kmapNew(hash, eq);
  const n = pairs.length;
  for (let i = 0; i < n; i++) {
    const t = pairs[i];
    $kmapSet(out, t[0], t[1]);
  }
  return out;
}

// S1-07 `m.lookup(k)`: the value, or `End` for a missing key.
function $mapLookup(w, k) {
  const m = $mapHost(w);
  return $apply($mapHasFn, m, [k]) ? $apply($mapGetFn, m, [k]) : $End;
}

function $kmapLookup(w, k) {
  const m = $kmapRecord(w);
  const c = $kmapFind(m, k, $kmapHash(m, k));
  return c === null ? $End : c.v;
}

// `m.getOr(k, fallback)` (S2-08): the value at `k`, or `fallback` when `k`
// is missing. A stored `null` is a value.
function $mapGetOr(w, k, fallback) {
  const m = $mapHost(w);
  return $apply($mapHasFn, m, [k]) ? $apply($mapGetFn, m, [k]) : fallback;
}

function $kmapGetOr(w, k, fallback) {
  const m = $kmapRecord(w);
  const c = $kmapFind(m, k, $kmapHash(m, k));
  return c === null ? fallback : c.v;
}

// ---------------------------------------------------------------------
// S1-07 sets (`Set<T>`): a frozen, null-prototype wrapper whose map lives
// only in `$setStore`, with `null` for every value. The map is a
// primitive-keyed one (`$map*`) or a keyed one (`$kmap*`), chosen by `T` as
// a map's is by its key type, so an element is found as a key is. The map
// keeps insertion order, so the set does, as native's set (a map with no
// value) does: an element added again keeps its place, and one removed and
// added again goes last.
// ---------------------------------------------------------------------

const $setStore = new $WeakMapCtor();

function $setWrap(m) {
  const w = $ObjectFreeze($ObjectCreate(null));
  $weakMapSet($setStore, w, m);
  return w;
}

// An empty set: `hash` and `eq` are the element type's `Key` methods, or
// `null` for a primitive element type.
function $setNew(hash, eq) {
  return $setWrap(hash === null ? $mapNew() : $kmapNew(hash, eq));
}

function $isSet(v) {
  return $weakMapHas($setStore, v);
}

function $setMap(w) {
  return $weakMapGet($setStore, w);
}

function $setKeyed(m) {
  return $weakMapHas($kmapStore, m);
}

function $setHas(w, x) {
  const m = $setMap(w);
  return $setKeyed(m) ? $kmapHas(m, x) : $mapHas(m, x);
}

// `now s.add(x)`: `true` when `x` was not in the set.
function $setAdd(w, x) {
  const m = $setMap(w);
  if ($setKeyed(m)) {
    const r = $kmapRecord(m);
    const hash = $kmapHash(r, x);
    if ($kmapFind(r, x, hash) !== null) return false;
    $kmapInsert(r, x, null, hash);
    return true;
  }
  const h = $mapHost(m);
  if ($apply($mapHasFn, h, [x])) return false;
  $apply($mapSetFn, h, [x, null]);
  return true;
}

// `now s.remove(x)`: `true` when `x` was in the set.
function $setRemove(w, x) {
  const m = $setMap(w);
  if ($setKeyed(m)) {
    if (!$kmapHas(m, x)) return false;
    $kmapRemove(m, x);
    return true;
  }
  return $apply($mapDeleteFn, $mapHost(m), [x]);
}

function $setLength(w, safe) {
  const m = $setMap(w);
  return $setKeyed(m) ? $kmapLength(m, safe) : $mapLength(m, safe);
}

function $setIsEmpty(w) {
  return $setLength(w, true) === 0;
}

// The elements in insertion order, in a new list.
function $setList(w) {
  const m = $setMap(w);
  return $setKeyed(m) ? $kmapKeys(m) : $mapKeys(m);
}

function $setEach(w, fn) {
  const m = $setMap(w);
  if ($setKeyed(m)) $kmapEach(m, (v, k) => fn(k));
  else $mapEach(m, (v, k) => fn(k));
}

function $setCopy(w) {
  const m = $setMap(w);
  return $setWrap($setKeyed(m) ? $kmapCopy(m) : $mapCopy(m));
}

// An empty set of `w`'s element type.
function $setEmptyLike(w) {
  const m = $setMap(w);
  if (!$setKeyed(m)) return $setNew(null, null);
  const r = $kmapRecord(m);
  return $setNew(r.hash, r.eq);
}

// `Set(xs)`: a repeated element keeps its first place. `xs` is read
// plainly (jsgen-runtime.js, "Reading a list this runtime made").
function $setFromList(xs, hash, eq) {
  const out = $setNew(hash, eq);
  const n = xs.length;
  for (let i = 0; i < n; i++) $setAdd(out, xs[i]);
  return out;
}

// `a.union(b)`: `a`'s elements, then `b`'s that `a` lacks, in order.
function $setUnion(a, b) {
  const out = $setCopy(a);
  $setEach(b, (x) => {
    $setAdd(out, x);
  });
  return out;
}

// `a.intersection(b)`: `a`'s elements that `b` has, in `a`'s order.
function $setIntersection(a, b) {
  const out = $setEmptyLike(a);
  $setEach(a, (x) => {
    if ($setHas(b, x)) $setAdd(out, x);
  });
  return out;
}

// `a.difference(b)`: `a`'s elements that `b` lacks, in `a`'s order.
function $setDifference(a, b) {
  const out = $setEmptyLike(a);
  $setEach(a, (x) => {
    if (!$setHas(b, x)) $setAdd(out, x);
  });
  return out;
}

// `a == b`: the same elements, in any order. Each of `a`'s elements is
// looked up in `b` by `b`'s own lookup, as native's `lsc_map_get`.
function $setEqual(a, b) {
  if ($setLength(a, true) !== $setLength(b, true)) return false;
  let same = true;
  $setEach(a, (x) => {
    if (same && !$setHas(b, x)) same = false;
  });
  return same;
}

// `xs.unique()`: each element at its first position.
function $listUnique(xs, hash, eq) {
  return $setList($setFromList(xs, hash, eq));
}

// ---------------------------------------------------------------------
// `list.sortBy(key)`: native's stable, bottom-up merge sort
// (codegen/keys.rs `sort_by`), step for step. The projection runs once
// per element, in order, before any comparison; `cmp` is the key type's
// `compare`, which returns a `bigint` ordering. Ties keep the left run's
// element first, so the result is stable.
// ---------------------------------------------------------------------

function $sortBy(list, proj, cmp) {
  const n = list.length;
  let values = $listCopy(list);
  // Every array here starts empty and is filled in index order, so each
  // write is an append, `$listSet`'s fast path; `new $Array(n)` would leave
  // holes, and each write into a hole takes `defineProperty`.
  let keys = new $Array(0);
  for (let i = 0; i < n; i++) $listSet(keys, i, proj(values[i]));
  let width = 1;
  while (width < n) {
    const nextValues = new $Array(0);
    const nextKeys = new $Array(0);
    let base = 0;
    while (base < n) {
      const split = base + width;
      const middle = split < n ? split : n;
      const limit = split + width;
      const end = limit < n ? limit : n;
      let left = base;
      let right = middle;
      for (let out = base; out < end; out++) {
        let selected;
        if (left < middle && (right >= end || cmp(keys[left], keys[right]) <= 0n)) {
          selected = left;
          left++;
        } else {
          selected = right;
          right++;
        }
        $listSet(nextValues, out, values[selected]);
        $listSet(nextKeys, out, keys[selected]);
      }
      base = end;
    }
    values = nextValues;
    keys = nextKeys;
    width *= 2;
  }
  return values;
}

// `list.sorted()` and `list.sortWith(cmp)`: the same merge sort as
// `$sortBy`, step for step, comparing the elements themselves. `cmp` is
// the element type's `Order.compare` or the program's comparator; either
// returns an integer ordering, a `bigint` or a number, so the test is
// `<= 0` (a mixed comparison), never JS's default sort, which orders
// strings by UTF-16 code unit.
function $sortWith(list, cmp) {
  const n = list.length;
  let values = $listCopy(list);
  let width = 1;
  while (width < n) {
    const next = new $Array(0);
    let base = 0;
    while (base < n) {
      const split = base + width;
      const middle = split < n ? split : n;
      const limit = split + width;
      const end = limit < n ? limit : n;
      let left = base;
      let right = middle;
      for (let out = base; out < end; out++) {
        if (left < middle && (right >= end || cmp(values[left], values[right]) <= 0)) {
          $listSet(next, out, values[left]);
          left++;
        } else {
          $listSet(next, out, values[right]);
          right++;
        }
      }
      base = end;
    }
    values = next;
    width *= 2;
  }
  return values;
}

// ---------------------------------------------------------------------
// Structural `==` (M26), as native's work stack (codegen/equality.rs): a
// per-type helper compares scalars, strings, structs and unions inline,
// and a list or map compares its lengths, then pushes one cursor frame
// instead of recursing. `$eqRun` runs the frames until one fails or none
// is left, so the JS call depth is bounded by the type, never by the data.
// A frame pops itself before its last comparison, as native's does.
// ---------------------------------------------------------------------

// Value-copy, as native's fast paths: the pair set is made only after the
// walk has opened `$eqUnrecorded` elements or entries, a list of scalars,
// strings or `Bytes` compares in one loop with no frame (`$eqInts`,
// `$eqStrict`, `$eqBytesList`), and for a type on which `==` is reflexive
// the generated code skips the walk when both sides are one object.
const $eqUnrecorded = 64;

function $eqWork() {
  return { __proto__: null, top: null, pairs: null, opened: 0 };
}

// Whether the walk skips the pair set for a pair of `length` elements. At
// most `$eqUnrecorded` pushes skip it, so the bound below still holds.
function $eqUnrecordedPush(work, length) {
  if (work.opened >= $eqUnrecorded) return false;
  work.opened += length;
  return true;
}

// Whether the pair `(a, b)` of lists or maps was opened already in this
// walk, as native's `eq_seen`: a repeat is skipped, since a pair that
// turns out unequal ends the whole walk anyway. A value shared many times
// in a tree (a frozen struct held twice) is then compared once, and a
// shared structure costs time linear in its size, not in its unfolding.
function $eqSeen(work, a, b) {
  if (work.pairs === null) work.pairs = new $MapCtor();
  const pairs = work.pairs;
  let inner;
  if ($apply($mapHasFn, pairs, [a])) inner = $apply($mapGetFn, pairs, [a]);
  else {
    inner = new $MapCtor();
    $apply($mapSetFn, pairs, [a, inner]);
  }
  if ($apply($mapHasFn, inner, [b])) return true;
  $apply($mapSetFn, inner, [b, true]);
  return false;
}

function $eqPush(work, step, a, b, e, length) {
  if (!$eqUnrecordedPush(work, length) && $eqSeen(work, a, b)) return;
  work.top = { __proto__: null, step: step, a: a, b: b, e: e, next: 0, length: length, below: work.top };
}

// `a` and `b` are lists of one type; `step` compares element `i`.
function $eqList(a, b, work, step) {
  const n = a.length;
  if (n !== b.length) return false;
  if (n !== 0) $eqPush(work, step, a, b, null, n);
  return true;
}

// Lists of `int`: a `number` and a `bigint` of one value are `==`.
function $eqInts(a, b) {
  const n = a.length;
  if (n !== b.length) return false;
  for (let i = 0; i < n; i++) if (a[i] != b[i]) return false;
  return true;
}

// Lists of `bool`, `String` or a float: `===`, as `fcmp oeq` for floats.
function $eqStrict(a, b) {
  const n = a.length;
  if (n !== b.length) return false;
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return false;
  return true;
}

function $eqBytesList(a, b) {
  const n = a.length;
  if (n !== b.length) return false;
  for (let i = 0; i < n; i++) if (!$bytesEqual(a[i], b[i])) return false;
  return true;
}

// Advances frame `f` to its next index, popping it before its last one.
function $eqNext(f, work) {
  const i = f.next;
  f.next = i + 1;
  if (f.next >= f.length) work.top = f.below;
  return i;
}

// Maps: `a`'s keys and values are read once, in insertion order, and each
// key is looked up in `b` by `b`'s own lookup (`get`/`has` of the same key
// type), as native's `lsc_map_get`.
function $eqMapEntries(w, keyed) {
  const keys = new $Array(0);
  const values = new $Array(0);
  const each = keyed ? $kmapEach : $mapEach;
  each(w, (v, k) => {
    $listSet(keys, keys.length, k);
    $listSet(values, values.length, v);
  });
  return { __proto__: null, keys: keys, values: values };
}

function $eqMap(a, b, work, step, keyed) {
  const n = keyed ? $kmapLength(a, true) : $mapLength(a, true);
  const m = keyed ? $kmapLength(b, true) : $mapLength(b, true);
  if (n !== m) return false;
  if (n !== 0 && ($eqUnrecordedPush(work, n) || !$eqSeen(work, a, b))) {
    work.top = {
      __proto__: null,
      step: step,
      a: a,
      b: b,
      e: $eqMapEntries(a, keyed),
      next: 0,
      length: n,
      below: work.top,
    };
  }
  return true;
}

function $eqRun(first, work) {
  if (!first) return false;
  while (work.top !== null) {
    const f = work.top;
    if (!f.step(f, work)) return false;
  }
  return true;
}

// ---------------------------------------------------------------------
// Explicit numeric conversions and `float.parse` (M24), as native's
// `codegen/floats.rs`. `NotFinite`, `OutOfRange` and `ParseError` are
// built-in empty structs, branded as every struct is.
// ---------------------------------------------------------------------

function $builtinStruct(name) {
  const o = new $Struct(name);
  return $ObjectFreeze(o);
}

// A built-in error's literal (S1-01: `Utf8Error`, `ParseError`,
// `TimedOut`, `CancelledError`), or a `FileInfo`'s (S2-01): `values[i]` as
// field `names[i]`, in declared order (jsgen's `builtin_error_lit`).
function $builtinFields(name, names, values) {
  const o = new $Struct(name);
  for (let i = 0; i < names.length; i++) o[names[i]] = values[i];
  return $ObjectFreeze(o);
}

// A `FileInfo` literal: `$builtinFields`',
// where a `modifiedMs` it leaves out (`undefined`) is its `modifiedNs`
// divided by 1,000,000 and rounded down when it gives one (`ns`), else its
// `modified` times 1,000, clamped to the field's range, as native's
// `file_info_ms` (src/codegen/io_errors.rs).
function $fileInfoLit(names, values, ns) {
  const o = new $Struct("FileInfo");
  for (let i = 0; i < names.length; i++) o[names[i]] = values[i];
  if (o.modifiedMs === undefined) {
    if (ns) {
      const n = o.modifiedNs;
      const q = n / 1000000n;
      o.modifiedMs = n < 0n && q * 1000000n !== n ? q - 1n : q;
    } else {
      const s = o.modified;
      o.modifiedMs = s > 9223372036n ? 9223372036854n : s < -9223372036n ? -9223372036855n : s * 1000n;
    }
  }
  return $ObjectFreeze(o);
}

// `float.parse`'s `ParseError` (S1-01): why, and the byte offset where, a
// `bigint` as every struct's `int` field is.
function $parseError(message, at) {
  const o = new $Struct("ParseError");
  o.message = message;
  o.at = $BigInt(at);
  return $ObjectFreeze(o);
}

// ---------------------------------------------------------------------
// The CPU build of `gpu` functions (G0 c, src/lower_gpu.rs), as native's
// `codegen/floats.rs` and `codegen/gpu.rs`.
// ---------------------------------------------------------------------

// Flush to zero: `v` is a `float32` operand, or an operation's exact or
// correctly rounded double result. A magnitude below 2**-126 gives zero
// with `v`'s sign (`v * 0`); any other value rounds to `float32`. A double
// result is tested before it rounds, as the GPU tests it.
function $ftz32(v) {
  return $mathAbs(v) < 1.1754943508222875e-38 ? v * 0 : $fround(v);
}

// `now b.set(i, v)`: the store when `i` is in bounds; otherwise no store,
// and the call's fault word takes `WritePastEnd`'s bit (1 << 1).
function $gpuSet(arr, i, v, fault) {
  if (i >= 0 && i < arr.length) $listSet(arr, i, v);
  else fault.bits |= 2;
}

// An entry point's result: `null`, or a `GpuFault` naming the lowest kind
// whose bit is set: `WritePastEnd` (1), `ScalarOutOfRange` (2),
// `BufferTooLong` (3).
function $gpuFaultResult(bits) {
  if (bits === 0) return null;
  const kind = (bits & 2) !== 0 ? "WritePastEnd" : (bits & 4) !== 0 ? "ScalarOutOfRange" : "BufferTooLong";
  const o = new $Struct("GpuFault");
  o.kind = $builtinStruct(kind);
  return $ObjectFreeze(o);
}

// `sitofp`/`uitofp`: round to nearest, ties to even, in one step. A
// `number` integer is exact in a double, so `$fround` rounds it once; a
// `bigint` beyond 2**53 is rounded to 24 bits here, since rounding it to a
// double first could round twice.
function $intToFloat(v, bits) {
  if (bits === 64 || typeof v === "number") return bits === 64 ? $Number(v) : $fround(v);
  const negative = v < 0n;
  const a = negative ? -v : v;
  if (a <= 9007199254740992n) return $fround($Number(v));
  let n = 0;
  for (let probe = a; probe !== 0n; probe >>= 1n) n++;
  const shift = $BigInt(n - 24);
  let q = a >> shift;
  const rest = a - (q << shift);
  const half = 1n << (shift - 1n);
  if (rest > half || (rest === half && (q & 1n) === 1n)) q += 1n;
  const magnitude = $Number(q) * $Number(1n << shift);
  return negative ? -magnitude : magnitude;
}

// `x.to(int8, truncate)` and the like: the rounded value, or `NotFinite`
// for a NaN or an infinity and `OutOfRange` outside the type; with
// `saturate`, a NaN is 0 and anything else clamps.
function $floatToInt(x, bits, signed, mode, saturate, safe) {
  const rounded =
    mode === "truncate"
      ? $MathTrunc(x)
      : mode === "round"
        ? $floatRound(x)
        : mode === "floor"
          ? $mathFloor(x)
          : $mathCeil(x);
  const lo = $intMin(bits, signed);
  const hi = $intMax(bits, signed);
  if (saturate) {
    if ($numberIsNaN(rounded)) return $narrow(0n, safe);
    if (rounded <= $Number(lo)) return $narrow(lo, safe);
    if (rounded >= $Number(hi)) return $narrow(hi, safe);
    return $narrow($BigInt(rounded), safe);
  }
  if (!$numberIsFinite(x)) return $builtinStruct("NotFinite");
  // `2**(bits - signed)`, the first value past the type, is exact.
  const limit = $Number(hi) + 1;
  if (rounded < $Number(lo) || rounded >= limit) return $builtinStruct("OutOfRange");
  return $narrow($BigInt(rounded), safe);
}

// `float64.parse`'s grammar (S2-15: `+` or `-`? digits (`.` digits)? (`e`
// sign? digits)?), as native's `lsc_float_parse`: -1 when `s` fits it,
// else the offset of the first character that does not, or `s`'s length
// when it ends too soon, as native's `lsc_float_parse_error` (S1-01's
// `ParseError.at`). Each character is read by code point, so a non-ASCII
// one is never a digit; every one before the offset is ASCII, so it is a
// byte offset too.
function $floatGrammar(s) {
  const n = s.length;
  let at = 0;
  const digit = (i) => {
    if (i >= n) return false;
    const c = $codePointAt(s, i);
    return c >= 48 && c <= 57;
  };
  const is = (i, c) => i < n && $codePointAt(s, i) === c;
  if (is(at, 45) || is(at, 43)) at++;
  let start = at;
  while (digit(at)) at++;
  if (at === start) return at;
  if (is(at, 46)) {
    start = ++at;
    while (digit(at)) at++;
    if (at === start) return at;
  }
  if (is(at, 101) || is(at, 69)) {
    at++;
    if (is(at, 43) || is(at, 45)) at++;
    start = at;
    while (digit(at)) at++;
    if (at === start) return at;
  }
  return at === n ? -1 : at;
}

// `s`'s exact decimal value as `[negative, M, E]`, `M * 10**E`.
function $decimalParts(s) {
  const n = s.length;
  let at = 0;
  const negative = $codePointAt(s, 0) === 45;
  if (negative || $codePointAt(s, 0) === 43) at++;
  let m = 0n;
  let e = 0;
  let fraction = false;
  for (; at < n; at++) {
    const c = $codePointAt(s, at);
    if (c === 46) {
      fraction = true;
      continue;
    }
    if (c === 101 || c === 69) break;
    m = m * 10n + $BigInt(c - 48);
    if (fraction) e--;
  }
  if (at < n) {
    at++;
    let sign = 1;
    if ($codePointAt(s, at) === 43) at++;
    else if ($codePointAt(s, at) === 45) {
      sign = -1;
      at++;
    }
    let x = 0;
    for (; at < n; at++) {
      x = x * 10 + ($codePointAt(s, at) - 48);
      // Beyond this, the value is 0 or infinite in any float format.
      if (x > 100000) x = 100000;
    }
    e += sign * x;
  }
  return [negative, m, e];
}

// The sign of `|x| - |d|`: `x` is `M * 10**E`, `d` a finite double.
function $compareDecimal(m, e, d) {
  const raw = $floatToBits(d < 0 ? -d : d, 64);
  const exponent = $Number((raw >> 52n) & 0x7ffn);
  const fraction = raw & 0xfffffffffffffn;
  const dm = exponent === 0 ? fraction : fraction | 0x10000000000000n;
  const dq = exponent === 0 ? -1074 : exponent - 1075;
  let left = m;
  let right = dm;
  if (e >= 0) left *= 10n ** $BigInt(e);
  else right *= 10n ** $BigInt(-e);
  if (dq >= 0) right <<= $BigInt(dq);
  else left <<= $BigInt(-dq);
  return left > right ? 1 : left < right ? -1 : 0;
}

// `float32.parse`: `strtof`'s correctly rounded result. JS rounds a
// decimal to a double only, so a double that lands exactly on a midpoint
// between two float32 values is resolved against the exact decimal.
function $decimalToFloat32(s) {
  const d = $Number(s);
  const f = $fround(d);
  if (f === d || !$numberIsFinite(d)) return f;
  const parts = $decimalParts(s);
  if (!$numberIsFinite(f)) {
    // `f` overflowed: `|d|` is at or past the midpoint `2**128 - 2**103`
    // between the largest float32 and `2**128`. Only a `d` exactly on it
    // can stand for a smaller decimal, which rounds to the largest float32.
    const midpoint = 3.4028235677973366e38;
    if ($mathAbs(d) !== midpoint) return f;
    const max = 3.4028234663852886e38;
    return $compareDecimal(parts[1], parts[2], d) < 0 ? (d < 0 ? -max : max) : f;
  }
  // `d` is a midpoint exactly when the float32 value mirrored across it
  // is a float32 value too (then it is `f`'s neighbor).
  const g = 2 * d - f;
  if ($fround(g) !== g) return f;
  const c = $compareDecimal(parts[1], parts[2], d);
  if (c === 0) return f;
  const larger = $mathAbs(f) > $mathAbs(g) ? f : g;
  const smaller = larger === f ? g : f;
  return c > 0 ? larger : smaller;
}

function $floatParse(s, bits) {
  let value;
  if (s === "inf" || s === "+inf") value = 1 / 0;
  else if (s === "-inf") value = -1 / 0;
  else if (s === "NaN") value = 0 / 0;
  else {
    const at = $floatGrammar(s);
    if (at >= 0) return $parseError("invalid float", at);
    value = bits === 32 ? $decimalToFloat32(s) : $Number(s);
    if (!$numberIsFinite(value)) return $parseError("float out of range", 0);
  }
  return value;
}

// `int.parse(s)`, as native's `lsc_int_parse_radix` for `int`: an
// optional `+` or `-`, then one or more ASCII digits and nothing else,
// within int64.
function $intParse(s) {
  return $intParseRadix(s, 10, 64, true, false);
}

// The name of the integer type of `bits` bits, as `int`, `int8` or
// `uint64`, for a `ParseError`'s message.
function $intTypeName(bits, signed) {
  if (signed) return bits === 64 ? "int" : "int" + $String(bits);
  return "uint" + $String(bits);
}

// S1-08: `T.parse(s, radix: r)` for the integer type `T` of `bits` bits,
// as native's `lsc_int_parse_radix`: a `+` or `-` first only for a signed
// type, then one or more digits of `radix` (2 to 36; past `9`, `a` to `z`
// in either case), and nothing else. The value is a `number` when `num`,
// else a `bigint`. Each character is read by code point, so a non-ASCII
// one is never a digit; every one before the error's offset is ASCII, so
// it is a byte offset too. Read left to right, the first failure gives
// the `ParseError` (S1-01): "invalid <T>" at the first character that does
// not fit, or at the length when the text ends too soon; "<T> out of
// range" at the digit that takes the value past `T`.
function $intParseRadix(s, radix, bits, signed, num) {
  const r = $Number(radix);
  const n = s.length;
  const first = n > 0 ? $codePointAt(s, 0) : 0;
  const negative = signed && first === 45;
  let at = signed && (first === 43 || first === 45) ? 1 : 0;
  const name = $intTypeName(bits, signed);
  if (at === n || r < 2 || r > 36) return $parseError("invalid " + name, at);
  const top = 1n << $BigInt(bits - 1);
  const limit = !signed ? top * 2n - 1n : negative ? top : top - 1n;
  const big = $BigInt(r);
  let magnitude = 0n;
  for (; at < n; at++) {
    const c = $codePointAt(s, at);
    let d = 36;
    if (c >= 48 && c <= 57) d = c - 48;
    else if (c >= 97 && c <= 122) d = c - 87;
    else if (c >= 65 && c <= 90) d = c - 55;
    if (d >= r) return $parseError("invalid " + name, at);
    magnitude = magnitude * big + $BigInt(d);
    if (magnitude > limit) return $parseError(name + " out of range", at);
  }
  const value = negative ? -magnitude : magnitude;
  return num ? $Number(value) : value;
}

// S1-08: number text with labels, as native's `lsc_int_format` and
// `lsc_float_format` (runtime/numbers.lsc). `o` holds the labels the call
// gave (`radix`, `width`, `decimals`, `fill`), made in the order written.
const $numberToStringFn = $Number.prototype.toString;
const $bigIntToStringFn = $BigInt.prototype.toString;
const $strRepeatFn = String.prototype.repeat;

// `text` (ASCII, with an optional `-` first) after as many of `fill` (one
// code point) as make it `width` characters: a fill of `0` goes after the
// `-`, as in `-007`; any other goes before it. A width past the longest
// string stops the program, as `a + b` past it does.
function $padText(text, width, fill) {
  if (width === undefined) return text;
  const w = typeof width === "bigint" ? width : $BigInt(width);
  const n = text.length;
  if (w <= $BigInt(n)) return text;
  const count = w - $BigInt(n);
  if (count > 2147483647n) throw new $RangeErrorCtor("Invalid string length");
  const pad = $apply($strRepeatFn, fill, [$Number(count)]);
  if (fill === "0" && n > 0 && $codePointAt(text, 0) === 45) return "-" + pad + $cut(text, 1, n);
  return pad + text;
}

// `n.text(radix: r, width: w, fill: f)`: the digits of `radix` (2 to 36;
// past `9`, `a` to `z`), after a `-` for a negative value. A `number`
// below 2**53 and a `bigint` both give their exact digits.
function $intText(v, o) {
  const radix = o.radix === undefined ? 10 : $Number(o.radix);
  const text = typeof v === "bigint" ? $apply($bigIntToStringFn, v, [radix]) : $apply($numberToStringFn, v, [radix]);
  return $padText(text, o.width, o.fill === undefined ? " " : o.fill);
}

// `f.text(decimals: d)`: exactly `d` digits after the point (none, and no
// point, for 0), rounded half to even from the value's exact binary value,
// as native's `fixedBytes`. A negative value, -0.0 among them, keeps its
// `-`; NaN and the infinities are written as `text()` writes them.
function $floatFixed(value, bits, decimals) {
  if ($numberIsNaN(value) || !$numberIsFinite(value)) return $floatText(value, bits);
  const d = $Number(decimals);
  const negative = value < 0 || (value === 0 && 1 / value === -Infinity);
  let n = 0n;
  if (value !== 0) {
    $floatDecompose(negative ? -value : value, bits);
    // |value| * 10 ** d = M * 10 ** d * 2 ** E, rounded half to even.
    const m = $fdM * $pow10(d);
    if ($fdE >= 0) n = m << $BigInt($fdE);
    else {
      const shift = $BigInt(-$fdE);
      n = m >> shift;
      const twice = (m - (n << shift)) * 2n;
      const whole = 1n << shift;
      if (twice > whole || (twice === whole && (n & 1n) === 1n)) n += 1n;
    }
  }
  let digits = $String(n);
  while (digits.length < d + 1) digits = "0" + digits;
  const point = digits.length - d;
  const shown = d > 0 ? $cut(digits, 0, point) + "." + $cut(digits, point, digits.length) : digits;
  return negative ? "-" + shown : shown;
}

// `f.text(decimals: d, width: w, fill: f)`: with no `decimals:`, the
// shortest text that reads back, as `text()` gives it.
function $floatTextAs(value, bits, o) {
  const text = o.decimals === undefined ? $floatText(value, bits) : $floatFixed(value, bits, o.decimals);
  return $padText(text, o.width, o.fill === undefined ? " " : o.fill);
}

// ---------------------------------------------------------------------
// L3.3: error traces, as native's
// runtime/heap.lsc `lsc.trace_add` and runtime/print.lsc `lsc.main_trace`.
// An error struct's trace is not one of its properties: `$traces` maps the
// frozen struct to a `$Trace`, so `==`, `print`, `hash`, JSON and every
// walk of a struct's own keys never see it. A `$Trace` is never changed:
// `ids` holds the kept locations (at most 32), as ids into the program's
// location table, and `dropped` counts those left out past 32, where the
// first 16 and the last 16 are kept.
// ---------------------------------------------------------------------

function $Trace(ids, dropped) {
  this.ids = ids;
  this.dropped = dropped;
}
$Trace.prototype = $NoProto;

const $traces = new $WeakMapCtor();

// The program's location table, each id's text `function (file:line)`, and
// the kinds of its error structs that `$traceIf` adds to: generated code
// installs them (`$traceTable`) before any of it runs. The texts are there
// only when the program reads a trace (`e.trace()`, `main`'s report).
let $locations = null;
let $errorKinds = null;

function $traceTable(locations, kinds) {
  $locations = locations;
  const set = { __proto__: null };
  for (let i = 0; i < kinds.length; i++) set[kinds[i]] = true;
  $errorKinds = set;
}

// The trace of `v`, or `null` for none (and for a value that is no struct).
function $traceOf(v) {
  const t = $weakMapGet($traces, v);
  return t === undefined ? null : t;
}

// `t` (or `null`) with location `id` added last: `t` itself when its last
// location is `id` already, so a call and its `!` on one line give one
// line. Past 32 it keeps the first 16 and the last 16, and each add drops
// the 17th.
function $traceNext(t, id) {
  if (t === null) return new $Trace([id], 0);
  const ids = t.ids;
  const n = ids.length;
  if (ids[n - 1] === id) return t;
  const next = [];
  if (n < 32) {
    for (let i = 0; i < n; i++) $listPush(next, ids[i]);
    $listPush(next, id);
    return new $Trace(next, t.dropped);
  }
  for (let i = 0; i < 16; i++) $listPush(next, ids[i]);
  for (let i = 17; i < 32; i++) $listPush(next, ids[i]);
  $listPush(next, id);
  return new $Trace(next, t.dropped < 4294967295 ? t.dropped + 1 : t.dropped);
}

// A struct of `v`'s kind with `v`'s fields, new and frozen.
function $structCopy(v) {
  const o = new $Struct($stampKindOf(v));
  const keys = $ownKeys(v);
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    o[k] = v[k];
  }
  return $ObjectFreeze(o);
}

// An error struct literal's new value `v`: its trace starts at `id`.
function $traceNew(v, id) {
  $weakMapSet($traces, v, new $Trace([id], 0));
  return v;
}

// The error struct `v` with location `id` added to its trace: a new struct,
// so another holder of `v` keeps `v`'s trace, as native copies on write.
function $traceAdd(v, id) {
  const t = $traceOf(v);
  const next = $traceNext(t, id);
  if (next === t) return v;
  const o = $structCopy(v);
  $weakMapSet($traces, o, next);
  return o;
}

// `$traceAdd` when `v`, a union's value, is an error struct; any other
// value as it is.
function $traceIf(v, id) {
  const kind = $stampKindOf(v);
  if (kind === undefined || $errorKinds[kind] !== true) return v;
  return $traceAdd(v, id);
}

// `$traceIf` for a union that holds an error family and an interface
// that is no family: `kinds` are the error structs a value of the union may
// be, its families' members among them, each the struct's own object.
// They, not the table, say which kind takes the location, so a struct held
// as the other interface takes none, as natively.
function $traceIfIn(v, id, kinds) {
  const kind = $stampKindOf(v);
  if (kind === undefined) return v;
  for (let i = 0; i < kinds.length; i++) {
    if (kinds[i] === kind) return $traceAdd(v, id);
  }
  return v;
}

// A field write's new struct `o`, which keeps `old`'s trace.
function $traceKeep(o, old) {
  const t = $weakMapGet($traces, old);
  if (t !== undefined) $weakMapSet($traces, o, t);
  return o;
}

// `task f(x)` on a built-in call: the result the task `h` ends with takes
// location `id` (`$finish`), as native's task body adds it after the call;
// `kinds`, where its result's union holds an error family and another
// interface, as `$traceIfIn`'s.
function $traceSpawn(h, id, kinds) {
  h.traceId = id;
  if (kinds !== undefined) h.traceKinds = kinds;
  return h;
}

// `e.trace()`: the locations as a new `List<String>`, with `... <n> more`
// after the first 16 when the trace dropped some.
function $traceList(v) {
  const out = [];
  const t = $traceOf(v);
  if (t === null) return out;
  const ids = t.ids;
  for (let i = 0; i < ids.length; i++) {
    if (i === 16 && t.dropped > 0) $listPush(out, "... " + t.dropped + " more");
    $listPush(out, $locations[ids[i]]);
  }
  return out;
}
