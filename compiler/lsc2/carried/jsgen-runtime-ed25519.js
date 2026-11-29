// ---------------------------------------------------------------------
// Ed25519 (docs/ed25519.md): `node:crypto`, which runs OpenSSL, behind the
// strict checks of compiler/lsc2/carried/ed25519.lsc. The generated code
// calls `$ed25519Verify` only after those checks pass, so OpenSSL's raw verify,
// which accepts small-order keys, is never reached on its own.
//
// `entry::add_ed25519` adds this text only to a build that calls one of
// its functions, after the file that defines `$ed25519Crypto`: a program
// build imports `node:crypto` (jsgen-runtime-ed25519-program.js), and a
// library build takes it from `process.getBuiltinModule` at load
// (jsgen-runtime-ed25519-library.js), so that it still loads in a browser.
// There `$ed25519Crypto` is `null`, and each call throws with a message.
//
// Every function and getter is captured here, at load, as the rest of the
// runtime's are. Each options object is a null-prototype literal.
//
// Secrets (docs/ed25519.md, "Secrets"):
// 1. The seed goes to OpenSSL in a 48-byte PKCS#8 buffer, a view over its
//    own `ArrayBuffer`, which V8 keeps outside its heap (unchecked), so it
//    never moves. It is zeroed as soon as `createPrivateKey` returns, or
//    throws.
// 2. A key's record holds only the `KeyObject` and the public key: no seed
//    and no DER.
// 3. The caller's seed `Bytes` is only read.
// 4. Only `crypto.sign` gets the private `KeyObject`: the public key comes
//    from the PKCS#8 options, so no call can export the private key.
// 5. The limit: node's own JS (`node:internal/crypto/keys`) runs in this
//    realm, reads ordinary objects that it makes itself, and so sees a
//    host's later patch of `Object.prototype` or `Array.prototype`. The
//    runtime guards the reads it makes, not node's own.
// ---------------------------------------------------------------------

// RFC 8410's PKCS#8 prefix of a 32-byte Ed25519 seed (48 bytes in all), and
// the SPKI prefix of a 32-byte public key (44 bytes in all).
const $ed25519Pkcs8Prefix = [
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];
const $ed25519SpkiPrefix = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];

// The `buffer` getter of `%TypedArray%.prototype`, for a view of a Bytes
// value's first `len` bytes without a copy.
const $ed25519BufferGetter = $getOwnPropertyDescriptor(
  $ObjectGetPrototypeOf($Uint8ArrayCtor.prototype),
  "buffer",
).get;

// The SPKI DER of the 32 bytes of `rec`, a Bytes record.
function $ed25519Spki(rec) {
  const der = new $Uint8ArrayCtor(44);
  for (let i = 0; i < 12; i++) der[i] = $ed25519SpkiPrefix[i];
  const from = rec.buf.u8;
  for (let i = 0; i < 32; i++) der[12 + i] = from[i];
  return der;
}

// `PublicKeyObject.prototype.export`, read from a key built at load from a
// fixed public key (RFC 8032, section 7.1, TEST 1). `null` with no
// `node:crypto`.
const $ed25519ExportFn = (() => {
  if ($ed25519Crypto === null) return null;
  const der = new $Uint8ArrayCtor(44);
  for (let i = 0; i < 12; i++) der[i] = $ed25519SpkiPrefix[i];
  const test1 = [
    0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64, 0x07, 0x3a,
    0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68, 0xf7, 0x07, 0x51, 0x1a,
  ];
  for (let i = 0; i < 32; i++) der[12 + i] = test1[i];
  const key = $apply($ed25519Crypto.createPublicKey, null, [
    { __proto__: null, key: der, format: "der", type: "spki" },
  ]);
  return $ObjectGetPrototypeOf(key).export;
})();

// The 32 bytes of a public key's JWK `x` (RFC 8037: base64url, 43 digits,
// no padding).
function $ed25519FromJwkX(x) {
  if (typeof x !== "string" || x.length !== 43) {
    throw new $ErrorCtor("ed25519: node:crypto gave no 32-byte public key");
  }
  const pk = new $Uint8ArrayCtor(32);
  let acc = 0;
  let bits = 0;
  let n = 0;
  for (let i = 0; i < 43; i++) {
    const c = $codePointAt(x, i);
    let v = 63;
    if (c >= 65 && c <= 90) v = c - 65;
    else if (c >= 97 && c <= 122) v = c - 71;
    else if (c >= 48 && c <= 57) v = c + 4;
    else if (c === 45) v = 62;
    acc = ((acc << 6) | v) & 0x3fff;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      pk[n++] = (acc >> bits) & 0xff;
    }
  }
  return pk;
}

// The 32 bytes of a public `KeyObject`.
// 1. Its JWK `x` counts only as an own data property. Node 22 and 24 build
//    the JWK in an ordinary object with `[[Set]]`, so a setter on
//    `Object.prototype.x` keeps `x` out of it, and a getter there would
//    answer a plain read.
// 2. Then the SPKI DER export gives the bytes. Node 26 does not reach it:
//    its JWK has an own `x`. Its DER export writes the key's slot array by
//    index, which a setter on `Array.prototype[3]` sees (the key type, not
//    the key).
function $ed25519PublicBytes(publicKey) {
  const jwk = $apply($ed25519ExportFn, publicKey, [{ __proto__: null, format: "jwk" }]);
  const d = $getOwnPropertyDescriptor(jwk, "x");
  if (d && $hasOwn(d, "value")) return $ed25519FromJwkX(d.value);
  const der = $apply($ed25519ExportFn, publicKey, [{ __proto__: null, format: "der", type: "spki" }]);
  let ok = der[44] === undefined;
  for (let i = 0; i < 12; i++) ok = ok && der[i] === $ed25519SpkiPrefix[i];
  const pk = new $Uint8ArrayCtor(32);
  for (let i = 0; i < 32; i++) {
    const b = der[12 + i];
    ok = ok && typeof b === "number";
    pk[i] = b;
  }
  if (!ok) throw new $ErrorCtor("ed25519: node:crypto gave no 32-byte public key");
  return pk;
}

// A key: a null-prototype, frozen wrapper whose record lives only in a
// private field, as a Bytes value's does (`$BytesStamp`).
class $Ed25519Stamp extends $StampBase {
  #rec;
  constructor(o, rec) {
    super(o);
    this.#rec = rec;
  }
  static has(v) {
    return v !== null && typeof v === "object" && #rec in v;
  }
  static recordOf(v) {
    return v.#rec;
  }
}

const $ed25519Stamped = $Ed25519Stamp.has;
const $ed25519RecordOf = $Ed25519Stamp.recordOf;

function $isEd25519Key(v) {
  return $ed25519Stamped(v);
}

function $ed25519Need() {
  if ($ed25519Crypto === null) {
    throw new $ErrorCtor(
      "ed25519: this host has no node:crypto (process.getBuiltinModule), so no Ed25519; in a browser use WebCrypto",
    );
  }
  return $ed25519Crypto;
}

// The first `len` bytes of a Bytes value, as a `Uint8Array` view of its
// buffer: OpenSSL reads them during the call.
function $ed25519View(w) {
  const rec = $bytesRecord(w);
  return new $Uint8ArrayCtor($apply($ed25519BufferGetter, rec.buf.u8, []), 0, rec.len);
}

// `ed25519.engineKey(seed)`: compiler/lsc2/carried/ed25519.lsc checked
// that the seed is 32 bytes.
function $ed25519Key(seed) {
  const crypto = $ed25519Need();
  const der = new $Uint8ArrayCtor(new $ArrayBufferCtor(48));
  let key;
  let publicKey;
  try {
    for (let i = 0; i < 16; i++) der[i] = $ed25519Pkcs8Prefix[i];
    const from = $bytesRecord(seed).buf.u8;
    for (let i = 0; i < 32; i++) der[16 + i] = from[i];
    // Both keys come from these null-prototype options. Node 22 and 24
    // take a missing `format` of a `KeyObject` argument from
    // `Object.prototype`: `createPublicKey(key)` could export the private
    // key as a JWK.
    const options = { __proto__: null, key: der, format: "der", type: "pkcs8" };
    key = $apply(crypto.createPrivateKey, null, [options]);
    publicKey = $apply(crypto.createPublicKey, null, [options]);
  } finally {
    for (let i = 0; i < 48; i++) der[i] = 0;
  }
  const pk = $ed25519PublicBytes(publicKey);
  const o = $ObjectCreate(null);
  new $Ed25519Stamp(o, { __proto__: null, key: key, publicKey: $bytesFromU8(pk, 32) });
  return $ObjectFreeze(o);
}

// `key.publicKey()`. A Bytes value never changes, so the key's own is
// shared.
function $ed25519PublicKey(k) {
  return $ed25519RecordOf(k).publicKey;
}

// `key.sign(message)`: deterministic, so native gives the same 64 bytes.
function $ed25519Sign(k, message) {
  const crypto = $ed25519Need();
  // A `KeyObject` is an ordinary object to node, which reads `padding`,
  // `saltLength`, `dsaEncoding` and (v26) `context` from the key argument,
  // so the key goes in a null-prototype wrapper.
  const key = { __proto__: null, key: $ed25519RecordOf(k).key };
  const signature = $apply(crypto.sign, null, [null, $ed25519View(message), key]);
  return $bytesFromU8(signature, 64);
}

// `ed25519.engineVerify(publicKey, message, signature)`, after the strict
// checks of compiler/lsc2/carried/ed25519.lsc: OpenSSL's cofactorless
// equation. A key that OpenSSL cannot use fails, as native's decoder
// does.
function $ed25519Verify(publicKey, message, signature) {
  const crypto = $ed25519Need();
  let valid = false;
  try {
    const key = $apply(crypto.createPublicKey, null, [
      { __proto__: null, key: $ed25519Spki($bytesRecord(publicKey)), format: "der", type: "spki" },
    ]);
    // The same null-prototype wrapper as `$ed25519Sign`'s.
    const wrapped = { __proto__: null, key: key };
    valid = $apply(crypto.verify, null, [null, $ed25519View(message), wrapped, $ed25519View(signature)]);
  } catch (e) {
    valid = false;
  }
  return valid === true;
}

// `Ed25519Error(message: m)`: the built-in struct, as `$ioErrorMake` builds
// an `IoError`.
function $ed25519ErrorMake(message) {
  const o = new $Struct("Ed25519Error");
  o.message = message;
  return $ObjectFreeze(o);
}
