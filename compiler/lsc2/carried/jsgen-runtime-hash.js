// ---------------------------------------------------------------------
// SHA-256, SHA-384, SHA-512 and their HMACs (docs/reference.md, "Crypto",
// item 10):
// `node:crypto`, which runs OpenSSL, in place of the LightScript of
// compiler/lsc2/carried/hash.lsc and hmac.lsc, which node runs slowly.
// jsgen starts each of those modules' public functions with a line that
// calls this file's when `$hashEngine` is not `null` (src/jsgen/hashes.rs), and
// `entry::add_hash` adds this text only to a build that has those lines,
// after the file that defines `$hashNodeCrypto`: a program build imports
// `node:crypto` (jsgen-runtime-hash-program.js), and a library build takes
// it from `process.getBuiltinModule` at load
// (jsgen-runtime-hash-library.js). On a host without it, as in a browser,
// `$hashEngine` is `null`, and the LightScript runs. Either way the bytes
// are native's: tests/node_crypto_more.rs compares them.
//
// 1. A hasher is a value (docs/reference.md, "Crypto", item 3): `copy = h`
//    goes on from where `h` was, and `h.finish()` leaves `h` as it was. A
//    node `Hash` changes as it takes bytes, so a hasher never updates or
//    finishes a `Hash` it holds: the `ctx` of its `$HashState` is a
//    snapshot, which a later step copies (`Hash.prototype.copy`) before
//    it adds to it.
// 2. Since the snapshot, a hasher holds the Bytes it took, each in a
//    `$HashPiece`, newest first. A Bytes value never changes, so holding
//    one needs no copy. An `update` that would take the hasher past
//    `$hashHeldPieces` pieces or `$hashHeldBytes` bytes (16 and 16 KiB)
//    folds them, with its own, into a new snapshot: a run of small
//    `update`s copies a `Hash` once in 16 calls, not once a call, and a
//    long piece goes into a snapshot at once. `hash.sha256(b).finish()` of
//    a short `b` makes one `Hash`. Not `crypto.hash`, which needs no
//    `Hash`: on node 22 each call reads `String.prototype[Symbol.replace]`
//    (`normalizeAlgorithm`), which a host can patch, and
//    tests/golden_node.rs's prelude does.
//
//    Until it folds, a hasher keeps the Bytes values it holds alive, and
//    any larger buffer one of them shares, where native copies the bytes
//    into its own block. 16 KiB keeps that small and was as fast as 64 KiB
//    on a CI host (Nov 5 2026): 4,000 live hashers, each fed 15 pieces of
//    4,000 bytes, took 93 MB, against 338 MB with 64 KiB.
//
//    Each `update` or `finish` of a hasher hashes what it holds again.
//    That is all a hasher used once needs, as a run of `update`s uses
//    each; one copied or finished many times would hash what it holds
//    once a use. So the second use of a hasher folds what it holds into
//    a snapshot in its state (`$hashSettled`), which each later use
//    copies, as native's copies its state: each hasher hashes what it
//    holds at most twice. A hasher made from `h` before `h`'s second use
//    holds `h`'s pieces too, so a chain of them, each made from the last
//    and then the last finished, hashes a piece once in each hasher that
//    holds it; `$hashHeldBytes` bounds that as well. The fold leaves what
//    the hasher has taken as it was, so no code sees it.
// 3. A hasher is a struct of its type, `lsc-builtin::hash::Sha256`,
//    `::Sha384` or `::Sha512`, so a union's `is` test sees it as it sees the
//    LightScript's. Only compiler/lsc2/carried/hash.lsc reads a hasher's
//    fields, and with an engine its code never runs.
// 4. Every function and method is captured here, at load, as the rest of
//    the runtime's are, and tried on known answers, which also loads what
//    node loads lazily before a program build freezes the built-ins. A host
//    whose `node:crypto` throws there or gives other bytes gets
//    `$hashEngine` `null`, and the LightScript. As for Ed25519, node's own
//    JS runs in this realm and sees a host's later patch of the built-in
//    prototypes: the runtime guards the reads it makes, not node's own
//    (jsgen-runtime-ed25519.js, "Secrets", item 5).
// ---------------------------------------------------------------------

// The `buffer` and `byteOffset` getters of `%TypedArray%.prototype`, for a
// view of a Bytes value's first `len` bytes without a copy.
const $hashTypedArrayProto = $ObjectGetPrototypeOf($Uint8ArrayCtor.prototype);
const $hashBufferGetter = $getOwnPropertyDescriptor($hashTypedArrayProto, "buffer").get;
const $hashOffsetGetter = $getOwnPropertyDescriptor($hashTypedArrayProto, "byteOffset").get;

// No bytes, for the known answer of an HMAC under an empty key.
const $hashNothing = new $Uint8ArrayCtor(0);

// The algorithm of index `alg`, as jsgen passes it: 0 is SHA-256, 1 is
// SHA-512 and 2 is SHA-384.
function $hashName(alg) {
  return alg === 0 ? "sha256" : alg === 1 ? "sha512" : "sha384";
}

function $hashSize(alg) {
  return alg === 0 ? 32 : alg === 1 ? 64 : 48;
}

// The first `len` bytes of a Bytes value, which OpenSSL reads during the
// call: its buffer itself when it holds no more, else a view of it, from
// wherever in its `ArrayBuffer` that buffer starts.
function $hashView(w) {
  const rec = $bytesRecord(w);
  const u8 = rec.buf.u8;
  if (rec.len === $byteLength(u8)) return u8;
  const buffer = $apply($hashBufferGetter, u8, []);
  return new $Uint8ArrayCtor(buffer, $apply($hashOffsetGetter, u8, []), rec.len);
}

// Whether `out`, a digest node gave, is the bytes of `hex`.
function $hashSame(out, hex) {
  const n = hex.length / 2;
  if ($byteLength(out) !== n) return false;
  let same = true;
  for (let i = 0; i < n; i++) {
    let b = 0;
    for (let j = 0; j < 2; j++) {
      const c = $codePointAt(hex, 2 * i + j);
      b = b * 16 + (c >= 97 ? c - 87 : c - 48);
    }
    same = same && out[i] === b;
  }
  return same;
}

// What the hashers call, captured at load: `crypto`'s functions, and the
// methods of a `Hash` and an `Hmac` it made. A record made by a
// constructor whose `prototype` is `$NoProto` keeps V8's fast properties
// (`$Box`, jsgen-runtime.js).
function $HashEngine(crypto, hashProto, hmacProto) {
  this.createHash = crypto.createHash;
  this.createHmac = crypto.createHmac;
  this.update = hashProto.update;
  this.digest = hashProto.digest;
  this.copy = hashProto.copy;
  this.hmacUpdate = hmacProto.update;
  this.hmacDigest = hmacProto.digest;
}
$HashEngine.prototype = $NoProto;

// The engine, or `null` where `node:crypto` is missing, throws, or fails a
// known answer (FIPS 180-4's "abc" for each algorithm, and its HMACs
// under an empty key).
const $hashEngine = (() => {
  const crypto = $hashNodeCrypto;
  if (crypto === null || typeof crypto !== "object") return null;
  try {
    if (typeof crypto.createHash !== "function" || typeof crypto.createHmac !== "function") return null;
    const abc = new $Uint8ArrayCtor(3);
    abc[0] = 97;
    abc[1] = 98;
    abc[2] = 99;
    const h = $apply(crypto.createHash, null, ["sha256"]);
    const m = $apply(crypto.createHmac, null, ["sha256", $hashNothing]);
    const e = new $HashEngine(crypto, $ObjectGetPrototypeOf(h), $ObjectGetPrototypeOf(m));
    if (
      typeof e.update !== "function" ||
      typeof e.digest !== "function" ||
      typeof e.copy !== "function" ||
      typeof e.hmacUpdate !== "function" ||
      typeof e.hmacDigest !== "function"
    ) {
      return null;
    }
    $apply(e.update, h, [abc]);
    const sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    if (!$hashSame($apply(e.digest, $apply(e.copy, h, []), []), sha256)) return null;
    const long = $apply(e.createHash, null, ["sha512"]);
    $apply(e.update, long, [abc]);
    const sha512 =
      "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a" +
      "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f";
    if (!$hashSame($apply(e.digest, long, []), sha512)) return null;
    const mid = $apply(e.createHash, null, ["sha384"]);
    $apply(e.update, mid, [abc]);
    const sha384 =
      "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded163" +
      "1a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7";
    if (!$hashSame($apply(e.digest, mid, []), sha384)) return null;
    $apply(e.hmacUpdate, m, [abc]);
    const tag = "fd7adb152c05ef80dccf50a1fa4c05d5a3ec6da95575fc312ae7c5d091836351";
    if (!$hashSame($apply(e.hmacDigest, m, []), tag)) return null;
    const m512 = $apply(e.createHmac, null, ["sha512", $hashNothing]);
    $apply(e.hmacUpdate, m512, [abc]);
    const tag512 =
      "29689f6b79a8dd686068c2eeae97fd8769ad3ba65cb5381f838358a8045a358e" +
      "e3ba1739c689c7805e31734fb6072f87261d1256995370d55725cba00d10bdd0";
    if (!$hashSame($apply(e.hmacDigest, m512, []), tag512)) return null;
    const m384 = $apply(e.createHmac, null, ["sha384", $hashNothing]);
    $apply(e.hmacUpdate, m384, [abc]);
    const tag384 =
      "948f7c5caa500c31d7d4a0f52f3e3da7e33c8a9fe6ef528b" +
      "8a9ac3e4adc4e24d908e6f40b737510e82354759dc5e9f06";
    if (!$hashSame($apply(e.hmacDigest, m384, []), tag384)) return null;
    return e;
  } catch (err) {
    return null;
  }
})();

// A piece a hasher took since its snapshot, and the pieces before it.
function $HashPiece(prev, bytes) {
  this.prev = prev;
  this.bytes = bytes;
}
$HashPiece.prototype = $NoProto;

// How much a hasher holds before an `update` folds it (item 2).
const $hashHeldPieces = 16;
const $hashHeldBytes = 16384;

// What a hasher has taken: what its snapshot `ctx` took (none when it is
// `null`), then its `count` pieces, `size` bytes in all, back from
// `last`; and whether an `update` or `finish` has used it yet (item 2).
// Only `$hashSettled` changes one, and leaves what it has taken as it was.
function $HashState(ctx, last, count, size) {
  this.ctx = ctx;
  this.last = last;
  this.count = count;
  this.size = size;
  this.used = false;
}
$HashState.prototype = $NoProto;

function $hashMake(alg, ctx, last, count, size) {
  const name = alg === 0 ? "Sha256" : alg === 1 ? "Sha512" : "Sha384";
  const o = new $Struct("lsc-builtin::hash::" + name);
  o.alg = alg;
  o.state = new $HashState(ctx, last, count, size);
  return $ObjectFreeze(o);
}

// The state of `h`, for an `update` or a `finish` to start from: as it is
// for its first use, and with its pieces folded into a new snapshot from
// its second, so that each later use copies that snapshot (item 2).
function $hashSettled(h) {
  const state = h.state;
  if (state.count === 0) return state;
  if (!state.used) {
    state.used = true;
    return state;
  }
  state.ctx = $hashFold(h.alg, state);
  state.last = null;
  state.count = 0;
  state.size = 0;
  return state;
}

// `hash.sha256(...data)` (alg 0), `hash.sha512(...data)` (alg 1) and
// `hash.sha384(...data)` (alg 2).
function $hashStart(alg, data) {
  let h = $hashMake(alg, null, null, 0, 0);
  for (let i = 0; i < data.length; i++) h = $hashUpdate(h, data[i]);
  return h;
}

// `now h.update(data)`: the hasher that has taken `data` after what `h`
// took. `h` is left as it was.
function $hashUpdate(h, data) {
  const n = $bytesRecord(data).len;
  if (n === 0) return h;
  const state = $hashSettled(h);
  if (state.count < $hashHeldPieces && state.size + n <= $hashHeldBytes) {
    return $hashMake(h.alg, state.ctx, new $HashPiece(state.last, data), state.count + 1, state.size + n);
  }
  const ctx = $hashFold(h.alg, state);
  $apply($hashEngine.update, ctx, [$hashView(data)]);
  return $hashMake(h.alg, ctx, null, 0, 0);
}

// A new `Hash` that has taken what `state` has: a copy of its snapshot,
// or a fresh one for algorithm `alg`, with its pieces added.
function $hashFold(alg, state) {
  const e = $hashEngine;
  const ctx = state.ctx === null ? $apply(e.createHash, null, [$hashName(alg)]) : $apply(e.copy, state.ctx, []);
  $hashFeed(ctx, state.last);
  return ctx;
}

// Adds `piece`'s bytes to `ctx`, after the pieces before it.
function $hashFeed(ctx, piece) {
  if (piece === null) return;
  $hashFeed(ctx, piece.prev);
  $apply($hashEngine.update, ctx, [$hashView(piece.bytes)]);
}

// `h.finish()`: the digest of what `h` has taken. `h` is left as it was.
function $hashFinish(h) {
  const ctx = $hashFold(h.alg, $hashSettled(h));
  return $hashBytes($apply($hashEngine.digest, ctx, []), $hashSize(h.alg));
}

// `hmac.sha256(key, message)` (alg 0), `hmac.sha512(key, message)`
// (alg 1) and `hmac.sha384(key, message)` (alg 2). OpenSSL hashes a key longer than the block first, and pads a
// shorter one with zero bytes, as RFC 2104 and
// compiler/lsc2/carried/hmac.lsc do.
function $hmacTag(alg, key, message) {
  const e = $hashEngine;
  const m = $apply(e.createHmac, null, [$hashName(alg), $hashView(key)]);
  $apply(e.hmacUpdate, m, [$hashView(message)]);
  return $hashBytes($apply(e.hmacDigest, m, []), $hashSize(alg));
}

// A digest node gave, as a Bytes value of the runtime's own buffer.
function $hashBytes(out, size) {
  if ($byteLength(out) !== size) throw new $ErrorCtor(`hash: node:crypto gave no ${size}-byte digest`);
  return $bytesFromU8(out, size);
}
