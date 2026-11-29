// ---------------------------------------------------------------------
// The `crypto` namespace (docs/l8-tls.md, "The `crypto` namespace"):
// `node:crypto`, which runs OpenSSL, behind the checks of
// compiler/lsc2/carried/crypto.lsc. The generated code calls these
// engines only with a 32-byte scalar and u-coordinate, an AEAD's key (32
// bytes for ChaCha20-Poly1305, 16 for AES-128-GCM) and a 12-byte nonce,
// an AES-CBC key of 16 or 32 bytes and a 16-byte IV, a Fernet key of 32
// bytes and a token of whole blocks, a 32-byte P-256 key, a 65-byte
// point and a 64-byte or empty signature, or for RSA private-key DER
// plus a layout (op 1), a packed public key (op 2), PEM text plus runs
// (op 3) or DER plus a copy span (op 4), so each gives native's bytes.
//
// lsc2 adds this text only to a build that calls one of its functions
// (compiler/lsc2/node_build.lsc, `nodeModuleFor`, for the calls js.lsc's
// `jsCryptoEntries` names), after the file that defines `$cryptoNode`: a program
// build imports `node:crypto` (jsgen-runtime-crypto-program.js), and a
// library build takes it from `process.getBuiltinModule` at load
// (jsgen-runtime-crypto-library.js), so that it still loads in a browser.
// There `$cryptoNode` is `null`, and each call throws with a message.
//
// Every function is captured here, at load, as the rest of the runtime's
// are: the cipher methods from a cipher and a decipher made at load, of
// ChaCha20-Poly1305, or of AES-128-GCM where the host makes no
// ChaCha20-Poly1305 (`$cryptoMethods`; a host with neither still loads the
// module). Each options object is a null-prototype literal.
//
// Secrets:
// 1. The scalar goes to OpenSSL in a 48-byte PKCS#8 buffer of its own,
//    zeroed as soon as `createPrivateKey` returns, or throws. node's copy
//    of the shared secret, and of an opened plaintext, is zeroed once it
//    is copied into the result.
// 2. The caller's `Bytes` are only read.
// 3. node makes no constant-time claim for its own JS; OpenSSL's X25519,
//    ChaCha20-Poly1305, AES-128-GCM and P-256 scalar multiplication run
//    in constant time. P-256 signing's BigInt arithmetic is blinded, not
//    constant time (below). RSA's key checks, base64 decoding and JWK
//    are BigInts and strings, in no constant time, and cannot be zeroed;
//    OpenSSL's RSA signing blinds its powers (below).
// ---------------------------------------------------------------------

// RFC 8410's PKCS#8 prefix of a 32-byte X25519 private key (48 bytes in
// all), and the SPKI prefix of a 32-byte public key (44 bytes in all).
const $cryptoPkcs8Prefix = [
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x04, 0x22, 0x04, 0x20,
];
const $cryptoSpkiPrefix = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00];

// The `buffer` getter of `%TypedArray%.prototype`, for a view of a Bytes
// value's first `len` bytes without a copy.
const $cryptoBufferGetter = $getOwnPropertyDescriptor(
  $ObjectGetPrototypeOf($Uint8ArrayCtor.prototype),
  "buffer",
).get;

// The methods of a cipher and of a decipher, read at load from a pair made
// with a zero key and nonce, and which AEAD the host made them for: an AEAD
// cipher's methods are the same whatever its algorithm, so `$cryptoSeal`
// and `$cryptoOpen` drive AES-128-GCM with a ChaCha20-Poly1305 pair's.
// Where the host makes no ChaCha20-Poly1305 cipher (FIPS mode, or a
// BoringSSL build such as Electron's), the pair is AES-128-GCM's, so its
// AES-128-GCM still seals and opens; and where it makes neither, `null`,
// as with no `node:crypto`. Either way the module loads, and its X25519,
// P-256, AES-CBC, Fernet and RSA run; a seal or an open the host can't
// make throws with a message (`$cryptoAead`).
const $cryptoMethods = (() => {
  if ($cryptoNode === null) return null;
  const nonce = new $Uint8ArrayCtor(12);
  const options = { __proto__: null, authTagLength: 16 };
  const pair = (name, length) => {
    const key = new $Uint8ArrayCtor(length);
    try {
      return [
        $apply($cryptoNode.createCipheriv, null, [name, key, nonce, options]),
        $apply($cryptoNode.createDecipheriv, null, [name, key, nonce, options]),
      ];
    } catch (e) {
      return null;
    }
  };
  let chacha = true;
  let made = pair("chacha20-poly1305", 32);
  if (made === null) {
    chacha = false;
    made = pair("aes-128-gcm", 16);
    if (made === null) return null;
  }
  const cipher = made[0];
  const decipher = made[1];
  return {
    __proto__: null,
    chacha,
    update: cipher.update,
    final: cipher.final,
    setAAD: cipher.setAAD,
    getAuthTag: cipher.getAuthTag,
    openUpdate: decipher.update,
    openFinal: decipher.final,
    openSetAAD: decipher.setAAD,
    setAuthTag: decipher.setAuthTag,
  };
})();

// The cipher methods a seal or an open of `algorithm` (1, ChaCha20-Poly1305,
// or 2, AES-128-GCM) calls (`$cryptoMethods`), or a throw with a message
// where the host made no cipher at load, or none of ChaCha20-Poly1305 for
// algorithm 1.
function $cryptoAead(algorithm) {
  const methods = $cryptoMethods;
  if (methods === null) {
    throw new $ErrorCtor(
      "crypto: this host's node:crypto made neither a chacha20-poly1305 nor an aes-128-gcm cipher at load, so no ChaCha20-Poly1305 or AES-128-GCM",
    );
  }
  if (algorithm == 1 && !methods.chacha) {
    throw new $ErrorCtor(
      "crypto: this host's node:crypto makes no chacha20-poly1305 cipher (FIPS mode, or a BoringSSL build), so no ChaCha20-Poly1305; AES-128-GCM works",
    );
  }
  return methods;
}

function $cryptoNeed() {
  if ($cryptoNode === null) {
    throw new $ErrorCtor(
      "crypto: this host has no node:crypto (process.getBuiltinModule), so no X25519, ChaCha20-Poly1305, AES-128-GCM, AES-CBC, Fernet, P-256 or RSA",
    );
  }
  return $cryptoNode;
}

// `n` bytes of a Bytes value from `from`, as a `Uint8Array` view of its
// buffer: OpenSSL reads them during the call.
function $cryptoView(w, from, n) {
  const rec = $bytesRecord(w);
  return new $Uint8ArrayCtor($apply($cryptoBufferGetter, rec.buf.u8, []), from, n);
}

// A DER of `prefix`, then the 32 bytes of `w`.
function $cryptoDer(prefix, w) {
  const n = prefix.length;
  const der = new $Uint8ArrayCtor(new $ArrayBufferCtor(n + 32));
  for (let i = 0; i < n; i++) der[i] = prefix[i];
  const from = $bytesRecord(w).buf.u8;
  for (let i = 0; i < 32; i++) der[n + i] = from[i];
  return der;
}

// A Bytes value of `len` bytes of `u8`, which is then zeroed.
function $cryptoTake(u8, len) {
  const out = $bytesFromU8(u8, len);
  for (let i = 0; i < len; i++) u8[i] = 0;
  return out;
}

// The algorithm's name in OpenSSL. The hidden module,
// compiler/lsc2/carried/crypto.lsc, passes 1 or 2.
function $cryptoCipher(algorithm) {
  if (algorithm == 1) return "chacha20-poly1305";
  if (algorithm == 2) return "aes-128-gcm";
  return null;
}

// The algorithm's key length in bytes, which the hidden module checked.
function $cryptoKeyLength(algorithm) {
  return algorithm == 2 ? 16 : 32;
}

// `crypto.engineX25519(scalar, u)`: OpenSSL's X25519, which clamps the
// scalar and ignores u's top bit, as native does. Its one failure on these
// inputs is a result of all zero, `ERR_OSSL_FAILED_DURING_DERIVATION` on
// node 22, 24 and 26, which gives `null`. Any other error is the host's,
// and is thrown: a patched host must not pass for a key of small order.
// A result of all zero that the host gives without that error is `null`
// too: the bytes are checked here, as native's unit checks them
// (`nonzero32`), with no branch on any one byte (the aead review).
function $cryptoX25519(scalar, u) {
  const node = $cryptoNeed();
  const der = $cryptoDer($cryptoPkcs8Prefix, scalar);
  let privateKey;
  try {
    privateKey = $apply(node.createPrivateKey, null, [{ __proto__: null, key: der, format: "der", type: "pkcs8" }]);
  } finally {
    for (let i = 0; i < 48; i++) der[i] = 0;
  }
  const publicKey = $apply(node.createPublicKey, null, [
    { __proto__: null, key: $cryptoDer($cryptoSpkiPrefix, u), format: "der", type: "spki" },
  ]);
  let shared;
  try {
    shared = $apply(node.diffieHellman, null, [{ __proto__: null, privateKey: privateKey, publicKey: publicKey }]);
  } catch (e) {
    const code = e !== null && typeof e === "object" ? $getOwnPropertyDescriptor(e, "code") : undefined;
    if (code !== undefined && $hasOwn(code, "value") && code.value === "ERR_OSSL_FAILED_DURING_DERIVATION") {
      return null;
    }
    throw e;
  }
  let any = 0;
  for (let i = 0; i < 32; i++) any |= shared[i];
  if (any === 0) return null;
  return $cryptoTake(shared, 32);
}

// `crypto.engineSeal(algorithm, key, nonce, aad, plaintext)`: the
// ciphertext, then the 16-byte tag.
function $cryptoSeal(algorithm, key, nonce, aad, plaintext) {
  const node = $cryptoNeed();
  const name = $cryptoCipher(algorithm);
  if (name === null) return null;
  const methods = $cryptoAead(algorithm);
  const n = $bytesRecord(plaintext).len;
  const cipher = $apply(node.createCipheriv, null, [
    name,
    $cryptoView(key, 0, $cryptoKeyLength(algorithm)),
    $cryptoView(nonce, 0, 12),
    { __proto__: null, authTagLength: 16 },
  ]);
  $apply(methods.setAAD, cipher, [$cryptoView(aad, 0, $bytesRecord(aad).len), { __proto__: null, plaintextLength: n }]);
  const body = $apply(methods.update, cipher, [$cryptoView(plaintext, 0, n)]);
  const tail = $apply(methods.final, cipher, []);
  const tag = $apply(methods.getAuthTag, cipher, []);
  const out = new $Uint8ArrayCtor(n + 16);
  const m = $byteLength(body);
  for (let i = 0; i < m; i++) out[i] = body[i];
  for (let i = 0; i < n - m; i++) out[m + i] = tail[i];
  for (let i = 0; i < 16; i++) out[n + i] = tag[i];
  return $bytesFromU8(out, n + 16);
}

// `crypto.engineOpen(algorithm, key, nonce, aad, sealed)`: the plaintext,
// or `null` when the tag does not match, with node's plaintext zeroed.
// OpenSSL says so by throwing from `final()` ("Unsupported state or unable
// to authenticate data", with no `code`, on node 22, 24 and 26); any
// throw from `final()`, once `update()` has run, is taken as a mismatch,
// whatever its text, so a host whose message differs gives a
// `CryptoError` and never ends the program (the aead review). An error
// before then, from `createDecipheriv`, `setAuthTag`, `setAAD` or
// `update()`, is the host's, and is thrown, as `$cryptoX25519` throws.
function $cryptoOpen(algorithm, key, nonce, aad, sealed) {
  const node = $cryptoNeed();
  const name = $cryptoCipher(algorithm);
  if (name === null) return null;
  const methods = $cryptoAead(algorithm);
  const n = $bytesRecord(sealed).len - 16;
  const decipher = $apply(node.createDecipheriv, null, [
    name,
    $cryptoView(key, 0, $cryptoKeyLength(algorithm)),
    $cryptoView(nonce, 0, 12),
    { __proto__: null, authTagLength: 16 },
  ]);
  $apply(methods.setAuthTag, decipher, [$cryptoView(sealed, n, 16)]);
  $apply(methods.openSetAAD, decipher, [
    $cryptoView(aad, 0, $bytesRecord(aad).len),
    { __proto__: null, plaintextLength: n },
  ]);
  const body = $apply(methods.openUpdate, decipher, [$cryptoView(sealed, 0, n)]);
  try {
    $apply(methods.openFinal, decipher, []);
  } catch (e) {
    const m = $byteLength(body);
    for (let i = 0; i < m; i++) body[i] = 0;
    return null;
  }
  return $cryptoTake(body, n);
}

// ---------------------------------------------------------------------
// P-256 ECDSA with SHA-256 (docs/l8-tls.md, "P-256 ECDSA"), with native's
// bytes: RFC 6979's nonce, the first of four candidates in [1, n - 1] as
// native's unit takes it, and `null` where native's verdict is 0.
//
// OpenSSL computes SHA-256, every HMAC of the nonce, d·G and k·G, and
// every verify. JS computes the nonce's loop on the HMACs' outputs, and s
// with BigInt, blinded by a random b in [1, n - 1]:
// s = (k·b)^-1 · (b·e + (b·r)·d) mod n, so the inverse runs on a uniform
// value and d is only ever multiplied by one. BigInt arithmetic is not
// constant time, and a BigInt cannot be zeroed: node's signing is not
// hardened against timing as native's unit is (docs/l8-tls.md). The
// copies of d, of k and of the HMAC state that this code makes are
// zeroed before it returns.
// ---------------------------------------------------------------------

// P-256's order n, and RFC 5480's SPKI prefix of an uncompressed point
// (26 bytes, 91 in all).
const $cryptoP256Order = $BigInt("0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551");

// `randomFillSync` reads its buffer's `byteLength` as a property, which
// the poisoned prelude breaks on a typed array's prototype: the blind is
// filled through a `DataView` over its buffer, as jsgen-runtime-caps.js
// fills its pool.
const $cryptoDataView = globalThis.DataView;
const $cryptoP256SpkiPrefix = [
  0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce,
  0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

// The methods of an ECDH, a hash and an HMAC, read at load from ones made
// then. `null` with no `node:crypto`.
const $cryptoP256Methods = (() => {
  if ($cryptoNode === null) return null;
  const ecdh = $apply($cryptoNode.createECDH, null, ["prime256v1"]);
  const hash = $apply($cryptoNode.createHash, null, ["sha256"]);
  const hmac = $apply($cryptoNode.createHmac, null, ["sha256", new $Uint8ArrayCtor(32)]);
  return {
    __proto__: null,
    setPrivateKey: ecdh.setPrivateKey,
    getPublicKey: ecdh.getPublicKey,
    computeSecret: ecdh.computeSecret,
    hashUpdate: hash.update,
    hashDigest: hash.digest,
    hmacUpdate: hmac.update,
    hmacDigest: hmac.digest,
  };
})();

// The 32 big-endian bytes of `u8` from `from` as a BigInt.
function $cryptoP256Int(u8, from) {
  let v = 0n;
  for (let i = 0; i < 32; i++) v = (v << 8n) | $BigInt(u8[from + i]);
  return v;
}

// `v`, below 2^256, as 32 big-endian bytes of `out` from `at`.
function $cryptoP256Put(v, out, at) {
  let rest = v;
  for (let i = 31; i >= 0; i--) {
    out[at + i] = $Number(rest & 0xffn);
    rest >>= 8n;
  }
}

// a^-1 mod n, as a^(n - 2), for a in [1, n - 1].
function $cryptoP256Inverse(a) {
  const n = $cryptoP256Order;
  let e = n - 2n;
  let base = a;
  let r = 1n;
  while (e > 0n) {
    if ((e & 1n) === 1n) r = (r * base) % n;
    base = (base * base) % n;
    e >>= 1n;
  }
  return r;
}

// HMAC-SHA-256 under `key` of `parts`, each a Uint8Array, as a new
// 32-byte Uint8Array; node's copy is zeroed.
function $cryptoP256Hmac(node, key, parts) {
  const methods = $cryptoP256Methods;
  const hmac = $apply(node.createHmac, null, ["sha256", key]);
  for (let i = 0; i < parts.length; i++) $apply(methods.hmacUpdate, hmac, [parts[i]]);
  const tag = $apply(methods.hmacDigest, hmac, []);
  const out = new $Uint8ArrayCtor(32);
  for (let i = 0; i < 32; i++) {
    out[i] = tag[i];
    tag[i] = 0;
  }
  return out;
}

// x·G as 04, x and y (65 bytes), for the 32 bytes of `x`, or `null` when
// OpenSSL refuses x, which it does for 0 and for x >= n
// (`ERR_CRYPTO_INVALID_KEYTYPE` on node 22, 24 and 26). Each caller
// range-checks x first, in BigInt (`$cryptoP256`), or has x in range by
// construction (a nonce), so that a node release that renames the code
// cannot turn a bad key into a throw. Any other error is the host's, and
// is thrown, as `$cryptoX25519` throws.
function $cryptoP256Times(node, x) {
  const methods = $cryptoP256Methods;
  const ecdh = $apply(node.createECDH, null, ["prime256v1"]);
  try {
    $apply(methods.setPrivateKey, ecdh, [x]);
  } catch (e) {
    const code = e !== null && typeof e === "object" ? $getOwnPropertyDescriptor(e, "code") : undefined;
    if (code !== undefined && $hasOwn(code, "value") && code.value === "ERR_CRYPTO_INVALID_KEYTYPE") return null;
    throw e;
  }
  return $apply(methods.getPublicKey, ecdh, []);
}

// RFC 6979's nonce (section 3.2) for the 32-byte key `d` and
// `octets` = bits2octets(H(m)), as 32 bytes, or `null` when none of the
// first four candidates is in [1, n - 1], as native's unit has it.
function $cryptoP256Nonce(node, d, octets) {
  const n = $cryptoP256Order;
  const zero = new $Uint8ArrayCtor(1);
  const one = new $Uint8ArrayCtor(1);
  one[0] = 1;
  // K and V; each new one replaces the old, which is zeroed.
  const state = { __proto__: null, k: new $Uint8ArrayCtor(32), v: new $Uint8ArrayCtor(32) };
  for (let i = 0; i < 32; i++) state.v[i] = 1;
  const nextK = (separator, seeded) => {
    const parts = seeded ? [state.v, separator, d, octets] : [state.v, separator];
    const next = $cryptoP256Hmac(node, state.k, parts);
    $cryptoP256Wipe(state.k);
    state.k = next;
  };
  const nextV = () => {
    const next = $cryptoP256Hmac(node, state.k, [state.v]);
    $cryptoP256Wipe(state.v);
    state.v = next;
  };
  try {
    nextK(zero, true);
    nextV();
    nextK(one, true);
    nextV();
    for (let tries = 0; tries < 4; tries++) {
      if (tries > 0) {
        nextK(zero, false);
        nextV();
      }
      nextV();
      const t = $cryptoP256Int(state.v, 0);
      if (t >= 1n && t < n) {
        const nonce = new $Uint8ArrayCtor(32);
        for (let i = 0; i < 32; i++) nonce[i] = state.v[i];
        return nonce;
      }
    }
    return null;
  } finally {
    $cryptoP256Wipe(state.k);
    $cryptoP256Wipe(state.v);
  }
}

// Zeroes the 32 bytes of `u8`.
function $cryptoP256Wipe(u8) {
  for (let i = 0; i < 32; i++) u8[i] = 0;
}

// The signature of `message` by the 32-byte key `d`, in [1, n - 1]: r
// and s, 64 bytes, or `null` where native's verdict is 0.
function $cryptoP256Sign(node, d, message) {
  const n = $cryptoP256Order;
  const methods = $cryptoP256Methods;
  const hash = $apply(node.createHash, null, ["sha256"]);
  $apply(methods.hashUpdate, hash, [$cryptoView(message, 0, $bytesRecord(message).len)]);
  const digest = $apply(methods.hashDigest, hash, []);
  const e = $cryptoP256Int(digest, 0) % n;
  const octets = new $Uint8ArrayCtor(32);
  $cryptoP256Put(e, octets, 0);
  const nonce = $cryptoP256Nonce(node, d, octets);
  if (nonce === null) return null;
  const blindBuffer = new $ArrayBufferCtor(32);
  const blind = new $Uint8ArrayCtor(blindBuffer);
  try {
    const point = $cryptoP256Times(node, nonce);
    if (point === null) return null;
    const r = $cryptoP256Int(point, 1) % n;
    if (r === 0n) return null;
    $apply(node.randomFillSync, null, [new $cryptoDataView(blindBuffer)]);
    const b = ($cryptoP256Int(blind, 0) % (n - 1n)) + 1n;
    const inverse = $cryptoP256Inverse(($cryptoP256Int(nonce, 0) * b) % n);
    const s = (inverse * (((b * e) % n) + ((((b * r) % n) * $cryptoP256Int(d, 0)) % n))) % n;
    if (s === 0n) return null;
    const out = new $Uint8ArrayCtor(64);
    $cryptoP256Put(r, out, 0);
    $cryptoP256Put(s, out, 32);
    return $bytesFromU8(out, 64);
  } finally {
    for (let i = 0; i < 32; i++) {
      nonce[i] = 0;
      blind[i] = 0;
    }
  }
}

// The value of a base64url character (RFC 4648, section 5), or -1.
function $cryptoBase64UrlValue(c) {
  if (c >= 65 && c <= 90) return c - 65;
  if (c >= 97 && c <= 122) return c - 71;
  if (c >= 48 && c <= 57) return c + 4;
  if (c === 45) return 62;
  if (c === 95) return 63;
  return -1;
}

// A private key from 32 bytes, or from 43 characters of unpadded
// base64url whose last two unused bits are 0: 32 bytes in [1, n - 1], or
// `null`, as native's unit loads it.
function $cryptoP256Load(message) {
  const rec = $bytesRecord(message);
  const from = rec.buf.u8;
  const d = new $Uint8ArrayCtor(32);
  let ok = true;
  if (rec.len === 32) {
    for (let i = 0; i < 32; i++) d[i] = from[i];
  } else if (rec.len === 43) {
    let acc = 0;
    let bits = 0;
    let at = 0;
    for (let i = 0; i < 43; i++) {
      const value = $cryptoBase64UrlValue(from[i]);
      if (value < 0) ok = false;
      acc = (acc << 6) | (value & 63);
      bits += 6;
      if (bits >= 8) {
        bits -= 8;
        d[at++] = (acc >> bits) & 0xff;
      }
      acc &= (1 << bits) - 1;
    }
    if (acc !== 0) ok = false;
  } else {
    return null;
  }
  const value = $cryptoP256Int(d, 0);
  if (!ok || value === 0n || value >= $cryptoP256Order) {
    for (let i = 0; i < 32; i++) d[i] = 0;
    return null;
  }
  return $cryptoTake(d, 32);
}

// `crypto.engineP256(op, key, message)`: op 1, the public key of the
// 32-byte key, 65 bytes; op 2, the signature of the message, 64 bytes;
// op 3, a key loaded from the message (`$cryptoP256Load`); op 5, ECDH's
// 32-byte x-coordinate of the key and the message, a 65-byte point
// (`$cryptoP256Ecdh`); `null`
// where native's verdict is 0.
function $cryptoP256(op, key, message) {
  const node = $cryptoNeed();
  if (op == 3) return $cryptoP256Load(message);
  if (op == 5) return $cryptoP256Ecdh(node, key, message);
  if (op != 1 && op != 2) return null;
  const d = new $Uint8ArrayCtor(32);
  const from = $bytesRecord(key).buf.u8;
  for (let i = 0; i < 32; i++) d[i] = from[i];
  try {
    // d in [1, n - 1], checked here rather than through OpenSSL's error
    // code; BigInt compares in variable time, and node makes no
    // constant-time claim for its JS.
    const value = $cryptoP256Int(d, 0);
    if (value === 0n || value >= $cryptoP256Order) return null;
    const point = $cryptoP256Times(node, d);
    if (point === null) return null;
    if (op == 1) return $bytesFromU8(point, 65);
    return $cryptoP256Sign(node, d, message);
  } finally {
    for (let i = 0; i < 32; i++) d[i] = 0;
  }
}

// ECDH on P-256: the 32-byte x-coordinate of d·Q, for the 32-byte key d
// in [1, n - 1] and the 65-byte point Q, 04, x and y, or `null` where
// native's verdict is 0: d out of range, a first byte other than 04 (here,
// as OpenSSL takes 06 and 07, the hybrid forms, too), or a point that
// OpenSSL refuses, off the curve or with a coordinate of p or more
// (`ERR_CRYPTO_ECDH_INVALID_PUBLIC_KEY` on node 22, 24 and 26; any throw
// from `computeSecret` is a `null`, since its only inputs are the key,
// in range, and the point). OpenSSL's scalar multiplication on P-256 is
// constant time; this JS compares d with n in BigInt, which is not, as
// `$cryptoP256` does for ops 1 and 2. The byte arrays `d` and `secret`
// are zeroed before it returns; the BigInt of d and the ECDH object that
// holds the key are not, as neither can be zeroed.
function $cryptoP256Ecdh(node, key, message) {
  const point = $bytesRecord(message);
  if (point.len !== 65 || point.buf.u8[0] !== 4) return null;
  const d = new $Uint8ArrayCtor(32);
  const from = $bytesRecord(key).buf.u8;
  for (let i = 0; i < 32; i++) d[i] = from[i];
  let secret = null;
  try {
    const value = $cryptoP256Int(d, 0);
    if (value === 0n || value >= $cryptoP256Order) return null;
    const methods = $cryptoP256Methods;
    const ecdh = $apply(node.createECDH, null, ["prime256v1"]);
    $apply(methods.setPrivateKey, ecdh, [d]);
    try {
      secret = $apply(methods.computeSecret, ecdh, [$cryptoView(message, 0, 65)]);
    } catch (e) {
      return null;
    }
    const out = new $Uint8ArrayCtor(32);
    for (let i = 0; i < 32; i++) out[i] = secret[i];
    return $cryptoTake(out, 32);
  } finally {
    for (let i = 0; i < 32; i++) d[i] = 0;
    if (secret !== null) for (let i = 0; i < 32; i++) secret[i] = 0;
  }
}

// `crypto.engineP256Verify(point, message, signature)`: whether the 65
// bytes of `point` are 04 and a point of the curve, and, for a 64-byte
// signature, whether r and s are a signature of the message by it; an
// empty signature checks the point alone. OpenSSL refuses a point off
// the curve or with a coordinate of p or more, and r or s outside
// [1, n - 1]; any throw is a `false`. The first byte is checked here, as
// OpenSSL takes 06 and 07, the hybrid forms, too.
function $cryptoP256Verify(point, message, signature) {
  const node = $cryptoNeed();
  const from = $bytesRecord(point).buf.u8;
  if ($bytesRecord(point).len !== 65 || from[0] !== 4) return false;
  const prefix = $cryptoP256SpkiPrefix;
  const der = new $Uint8ArrayCtor(91);
  for (let i = 0; i < 26; i++) der[i] = prefix[i];
  for (let i = 0; i < 65; i++) der[26 + i] = from[i];
  let publicKey;
  try {
    publicKey = $apply(node.createPublicKey, null, [{ __proto__: null, key: der, format: "der", type: "spki" }]);
  } catch (e) {
    return false;
  }
  const signed = $bytesRecord(signature).len;
  if (signed === 0) return true;
  if (signed !== 64) return false;
  try {
    const valid = $apply(node.verify, null, [
      "sha256",
      $cryptoView(message, 0, $bytesRecord(message).len),
      { __proto__: null, key: publicKey, dsaEncoding: "ieee-p1363" },
      $cryptoView(signature, 0, 64),
    ]);
    return valid === true;
  } catch (e) {
    return false;
  }
}

// ---------------------------------------------------------------------
// AES-CBC with PKCS #7's padding, and Fernet's tokens
// (`crypto.engineCbc(op, key, iv, input)`; runtime/crypto.lsc,
// `cbcStep`, has the ops): OpenSSL's AES-128-CBC and AES-256-CBC, with
// its padding off on decryption, and its HMAC-SHA-256. The padding's
// check, the tag's compare and the key's base64url are this file's, each
// with no early exit, as native's unit makes them, though node makes no
// constant-time claim for its own JS. Each result is native's bytes, and
// `null` where native's verdict is 0. The hidden module checks every
// length first. Each plaintext and key node made is zeroed once it is
// copied into the result, or refused.
// ---------------------------------------------------------------------

// The methods of a CBC cipher, a CBC decipher and an HMAC, read at load
// from ones made then. `null` with no `node:crypto`.
const $cryptoCbcMethods = (() => {
  if ($cryptoNode === null) return null;
  const key = new $Uint8ArrayCtor(16);
  const iv = new $Uint8ArrayCtor(16);
  const cipher = $apply($cryptoNode.createCipheriv, null, ["aes-128-cbc", key, iv]);
  const decipher = $apply($cryptoNode.createDecipheriv, null, ["aes-128-cbc", key, iv]);
  const hmac = $apply($cryptoNode.createHmac, null, ["sha256", key]);
  return {
    __proto__: null,
    update: cipher.update,
    final: cipher.final,
    openUpdate: decipher.update,
    openFinal: decipher.final,
    setAutoPadding: decipher.setAutoPadding,
    hmacUpdate: hmac.update,
    hmacDigest: hmac.digest,
  };
})();

// OpenSSL's name of AES-CBC under a key of `keyLength` bytes, 16 or 32.
function $cryptoCbcName(keyLength) {
  return keyLength == 32 ? "aes-256-cbc" : "aes-128-cbc";
}

// `a` then `b`, two of node's `Uint8Array`s, as one of `n` bytes; both
// are zeroed.
function $cryptoJoin(a, b, n) {
  const out = new $Uint8ArrayCtor(n);
  const m = $byteLength(a);
  for (let i = 0; i < m; i++) {
    out[i] = a[i];
    a[i] = 0;
  }
  for (let i = 0; i < n - m; i++) {
    out[m + i] = b[i];
    b[i] = 0;
  }
  return out;
}

// The CBC encryption of the `n` bytes at `plaintext`, a view, with PKCS
// #7's padding, under `key` and `iv`, views of 16 or 32 and 16 bytes: a
// `Uint8Array` of n rounded down to a block, and one block more.
function $cryptoCbcEncrypt(node, key, keyLength, iv, plaintext, n) {
  const methods = $cryptoCbcMethods;
  const cipher = $apply(node.createCipheriv, null, [$cryptoCbcName(keyLength), key, iv]);
  const body = $apply(methods.update, cipher, [plaintext]);
  const tail = $apply(methods.final, cipher, []);
  return $cryptoJoin(body, tail, n - (n % 16) + 16);
}

// The length of the `n` bytes of `u8`, n >= 16, less PKCS #7's padding,
// or -1 where the padding is not 1 to 16 bytes each its length: native's
// `pkcs7Valid`, each of the last 16 bytes read.
function $cryptoUnpad(u8, n) {
  const last = u8[n - 1];
  let bad = ((last - 1) >>> 31) | ((16 - last) >>> 31);
  for (let k = 1; k <= 16; k++) {
    const inside = ((last - k) >>> 31) ^ 1;
    const differs = (0 - (u8[n - k] ^ last)) >>> 31;
    bad |= differs & inside;
  }
  return bad === 0 ? n - last : -1;
}

// The CBC decryption of the `n` bytes at `ciphertext`, a view of a whole
// number of blocks, at least one, under `key` and `iv`, then PKCS #7's
// check: the plaintext, or `null`, with node's copy zeroed either way.
function $cryptoCbcDecrypt(node, key, keyLength, iv, ciphertext, n) {
  const methods = $cryptoCbcMethods;
  const decipher = $apply(node.createDecipheriv, null, [$cryptoCbcName(keyLength), key, iv]);
  $apply(methods.setAutoPadding, decipher, [false]);
  const body = $apply(methods.openUpdate, decipher, [ciphertext]);
  const tail = $apply(methods.openFinal, decipher, []);
  const plain = $cryptoJoin(body, tail, n);
  const length = $cryptoUnpad(plain, n);
  if (length < 0) {
    for (let i = 0; i < n; i++) plain[i] = 0;
    return null;
  }
  const out = $cryptoTake(plain, length);
  for (let i = length; i < n; i++) plain[i] = 0;
  return out;
}

// HMAC-SHA-256 under `key`, a view, of `data`, a view: node's 32 bytes.
function $cryptoHmac(node, key, data) {
  const methods = $cryptoCbcMethods;
  const hmac = $apply(node.createHmac, null, ["sha256", key]);
  $apply(methods.hmacUpdate, hmac, [data]);
  return $apply(methods.hmacDigest, hmac, []);
}

// A Fernet key's 32 bytes from its 44 characters, `input`: 43 of
// base64url (`$cryptoBase64UrlValue`, P-256's), the last one's two unused
// bits 0, then "=", as native's `fernetLoadKey` takes them; else `null`.
function $cryptoFernetKey(input) {
  if ($bytesRecord(input).len !== 44) return null;
  const text = $cryptoView(input, 0, 44);
  const out = new $Uint8ArrayCtor(32);
  let ok = text[43] === 61;
  let bits = 0;
  let held = 0;
  let at = 0;
  for (let i = 0; i < 43; i++) {
    const value = $cryptoBase64UrlValue(text[i]);
    if (value < 0) ok = false;
    bits = ((bits << 6) | (value & 63)) & 0xffff;
    held += 6;
    if (held >= 8) {
      held -= 8;
      out[at] = (bits >>> held) & 255;
      at += 1;
    }
  }
  if ((bits & 3) !== 0) ok = false;
  bits = 0;
  if (!ok) {
    for (let i = 0; i < 32; i++) out[i] = 0;
    return null;
  }
  return $cryptoTake(out, 32);
}

// `crypto.engineCbc(op, key, iv, input)`: op 1 encrypts and op 2
// decrypts under a 16- or 32-byte key and a 16-byte IV; op 3 opens a
// Fernet token, checking its tag over all 32 bytes before it decrypts;
// op 4 seals one, with the token's 25-byte head in `iv`; op 5 loads a
// Fernet key from its text.
function $cryptoCbc(op, key, iv, input) {
  const node = $cryptoNeed();
  if (op == 5) return $cryptoFernetKey(input);
  const n = $bytesRecord(input).len;
  const keyLength = $bytesRecord(key).len;
  if (op == 1) {
    const sealed = $cryptoCbcEncrypt(
      node,
      $cryptoView(key, 0, keyLength),
      keyLength,
      $cryptoView(iv, 0, 16),
      $cryptoView(input, 0, n),
      n,
    );
    return $bytesFromU8(sealed, $byteLength(sealed));
  }
  if (op == 2) {
    return $cryptoCbcDecrypt(
      node,
      $cryptoView(key, 0, keyLength),
      keyLength,
      $cryptoView(iv, 0, 16),
      $cryptoView(input, 0, n),
      n,
    );
  }
  if (op == 3) {
    const token = $cryptoView(input, 0, n);
    const tag = $cryptoHmac(node, $cryptoView(key, 0, 16), $cryptoView(input, 0, n - 32));
    let differs = 0;
    for (let i = 0; i < 32; i++) differs |= tag[i] ^ token[n - 32 + i];
    if (differs !== 0) return null;
    return $cryptoCbcDecrypt(
      node,
      $cryptoView(key, 16, 16),
      16,
      $cryptoView(input, 9, 16),
      $cryptoView(input, 25, n - 57),
      n - 57,
    );
  }
  if (op == 4) {
    const body = $cryptoCbcEncrypt(
      node,
      $cryptoView(key, 16, 16),
      16,
      $cryptoView(iv, 9, 16),
      $cryptoView(input, 0, n),
      n,
    );
    const m = $byteLength(body);
    const out = new $Uint8ArrayCtor(m + 57);
    const head = $cryptoView(iv, 0, 25);
    for (let i = 0; i < 25; i++) out[i] = head[i];
    for (let i = 0; i < m; i++) out[25 + i] = body[i];
    const signed = new $Uint8ArrayCtor($apply($cryptoBufferGetter, out, []), 0, m + 25);
    const tag = $cryptoHmac(node, $cryptoView(key, 0, 16), signed);
    for (let i = 0; i < 32; i++) out[m + 25 + i] = tag[i];
    return $bytesFromU8(out, m + 57);
  }
  return null;
}

// ---------------------------------------------------------------------
// RSA signatures, RSASSA-PKCS1-v1_5 with SHA-256 (`crypto.engineRsa(op,
// key, message, signature)`; runtime/crypto.lsc, `rsaStep`, has the ops
// and runtime/crypto-rsa.lsc the layouts): OpenSSL's, through a JWK of
// the key's numbers. Op 1 signs a private key's DER at the fields its
// layout places, op 2 checks a signature with a packed public key, op 3
// decodes a PEM's base64 runs and op 4 copies one run of a key. Before
// it signs, it checks the key's parts as native's unit does: n = p q,
// e dp = 1 mod p - 1, e dq = 1 mod q - 1 and q qInv = 1 mod p, in BigInt,
// with no constant-time claim; OpenSSL blinds its own powers, and its
// signature is checked with e, as native's is. Each result is native's
// bytes, and `null` where native's verdict is 0. The BigInts and the
// JWK's strings of the key's numbers cannot be zeroed, nor can what
// OpenSSL holds; node makes no claim for them.
// ---------------------------------------------------------------------

const $cryptoRsaAlphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

// The `n` big-endian bytes of `u8` from `from` as a BigInt.
function $cryptoRsaInt(u8, from, n) {
  let v = 0n;
  for (let i = 0; i < n; i++) v = (v << 8n) | $BigInt(u8[from + i]);
  return v;
}

// The big-endian 32-bit number of `u8` at `at`.
function $cryptoRsaWord(u8, at) {
  return ((u8[at] << 24) | (u8[at + 1] << 16) | (u8[at + 2] << 8) | u8[at + 3]) >>> 0;
}

// `v`, above 0, as JWK's Base64urlUInt: its big-endian bytes, the fewest
// that hold it, in base64url without padding.
function $cryptoRsaBase64Url(v) {
  let size = 0;
  for (let rest = v; rest > 0n; rest >>= 8n) size++;
  const bytes = new $Uint8ArrayCtor(size);
  let rest = v;
  for (let i = size - 1; i >= 0; i--) {
    bytes[i] = $Number(rest & 0xffn);
    rest >>= 8n;
  }
  const alphabet = $cryptoRsaAlphabet;
  let out = "";
  let bits = 0;
  let held = 0;
  for (let i = 0; i < size; i++) {
    bits = ((bits << 8) | bytes[i]) & 0xffff;
    held += 8;
    while (held >= 6) {
      held -= 6;
      out += alphabet[(bits >>> held) & 63];
    }
  }
  if (held > 0) out += alphabet[(bits << (6 - held)) & 63];
  return out;
}

// a^-1 mod m, by Euclid's extended algorithm, or 0 where there is none.
function $cryptoRsaInverse(a, m) {
  let r0 = m;
  let r1 = a % m;
  let t0 = 0n;
  let t1 = 1n;
  while (r1 !== 0n) {
    const quotient = r0 / r1;
    const r2 = r0 - quotient * r1;
    r0 = r1;
    r1 = r2;
    const t2 = t0 - quotient * t1;
    t0 = t1;
    t1 = t2;
  }
  if (r0 !== 1n) return 0n;
  return t0 < 0n ? t0 + m : t0;
}

// The modulus's length in bytes of a packed public key of `size` bytes,
// 0 for another size: native's `rsaModulusBytes`.
function $cryptoRsaModulusBytes(size) {
  if (size === 264) return 256;
  if (size === 392) return 384;
  if (size === 520) return 512;
  return 0;
}

// Whether OpenSSL takes `sig`, a view of k bytes, as a signature of
// `message`, a view, by n and e.
function $cryptoRsaVerifies(node, n, e, message, sig) {
  const jwk = { __proto__: null, kty: "RSA", n: $cryptoRsaBase64Url(n), e: $cryptoRsaBase64Url(e) };
  let publicKey;
  try {
    publicKey = $apply(node.createPublicKey, null, [{ __proto__: null, key: jwk, format: "jwk" }]);
  } catch (err) {
    return false;
  }
  try {
    return $apply(node.verify, null, ["sha256", message, { __proto__: null, key: publicKey }, sig]) === true;
  } catch (err) {
    return false;
  }
}

// The value of a standard base64 character, or -1.
function $cryptoRsaBase64Value(c) {
  if (c >= 65 && c <= 90) return c - 65;
  if (c >= 97 && c <= 122) return c - 71;
  if (c >= 48 && c <= 57) return c + 4;
  if (c === 43) return 62;
  if (c === 47) return 63;
  return -1;
}

// Op 3: native's `rsaBase64`, the runs `layout` places in `text`
// decoded, or `null`.
function $cryptoRsaDecode(text, size, layout, count) {
  let total = 0;
  for (let r = 0; r < count; r++) total += $cryptoRsaWord(layout, 8 * r + 4);
  const out = new $Uint8ArrayCtor(total);
  let ok = true;
  let bits = 0;
  let held = 0;
  let at = 0;
  for (let r = 0; r < count; r++) {
    const from = $cryptoRsaWord(layout, 8 * r);
    const length = $cryptoRsaWord(layout, 8 * r + 4);
    if (from > size || length > size - from) return null;
    for (let j = 0; j < length; j++) {
      const value = $cryptoRsaBase64Value(text[from + j]);
      if (value < 0) ok = false;
      bits = ((bits << 6) | (value & 63)) & 0xffff;
      held += 6;
      if (held >= 8) {
        held -= 8;
        out[at] = (bits >>> held) & 255;
        at += 1;
      }
    }
  }
  if ((bits & ((1 << held) - 1)) !== 0) ok = false;
  if (!ok) {
    for (let i = 0; i < at; i++) out[i] = 0;
    return null;
  }
  return $cryptoTake(out, at);
}

// Field i of a private key's layout (n, e, d, p, q, dp, dq, qInv), read
// from `u8`, of `size` bytes, or -1 where it is empty, longer than its
// width (a secret field's width and one byte), past the key's end, or a
// secret field that is not DER's positive, minimal INTEGER: native's
// `rsaLayoutValid`, `rsaFieldWellFormed` and `rsaField`.
function $cryptoRsaField(u8, size, layout, i, k) {
  const from = $cryptoRsaWord(layout, 8 + 8 * i);
  const length = $cryptoRsaWord(layout, 12 + 8 * i);
  const width = i === 0 || i === 2 ? k : i === 1 ? 8 : k / 2;
  const widest = i >= 2 ? width + 1 : width;
  if (length < 1 || length > widest || from > size || length > size - from) return -1n;
  if (i >= 2) {
    // native's `rsaFieldWellFormed`: positive (not negative, not zero),
    // minimal, and a leading 0 where the field is a byte past its width.
    const first = u8[from];
    if (first >= 0x80) return -1n;
    if (length === 1 && first === 0) return -1n;
    if (length > 1 && first === 0 && u8[from + 1] < 0x80) return -1n;
    if (length > width && first !== 0) return -1n;
  }
  return $cryptoRsaInt(u8, from, length);
}

// Op 1: the signature of `text`, a view, by the private key at the
// fields `layout` places in `u8`, of `size` bytes, or `null`: native's
// `rsaLayoutValid` and `rsaSign`.
function $cryptoRsaSign(node, u8, size, layout, text) {
  const k = $cryptoRsaWord(layout, 4);
  if ($cryptoRsaWord(layout, 0) !== 0 || (k !== 256 && k !== 384 && k !== 512)) return null;
  const n = $cryptoRsaField(u8, size, layout, 0, k);
  const e = $cryptoRsaField(u8, size, layout, 1, k);
  const d0 = $cryptoRsaField(u8, size, layout, 2, k);
  const p = $cryptoRsaField(u8, size, layout, 3, k);
  const q = $cryptoRsaField(u8, size, layout, 4, k);
  const dp = $cryptoRsaField(u8, size, layout, 5, k);
  const dq = $cryptoRsaField(u8, size, layout, 6, k);
  const qi = $cryptoRsaField(u8, size, layout, 7, k);
  if (n < 0n || e < 0n || d0 < 0n || p < 0n || q < 0n || dp < 0n || dq < 0n || qi < 0n) return null;
  if (p < 3n || q < 3n || n !== p * q) return null;
  if ((e * dp) % (p - 1n) !== 1n || (e * dq) % (q - 1n) !== 1n || (q * qi) % p !== 1n) return null;
  // The stored d is not used for signing, as native's unit uses it not:
  // OpenSSL gets e^-1 mod (p - 1)(q - 1), which signs as dp and dq do.
  const d = $cryptoRsaInverse(e, (p - 1n) * (q - 1n));
  if (d === 0n) return null;
  const jwk = {
    __proto__: null,
    kty: "RSA",
    n: $cryptoRsaBase64Url(n),
    e: $cryptoRsaBase64Url(e),
    d: $cryptoRsaBase64Url(d),
    p: $cryptoRsaBase64Url(p),
    q: $cryptoRsaBase64Url(q),
    dp: $cryptoRsaBase64Url(dp),
    dq: $cryptoRsaBase64Url(dq),
    qi: $cryptoRsaBase64Url(qi),
  };
  let sig;
  try {
    const privateKey = $apply(node.createPrivateKey, null, [{ __proto__: null, key: jwk, format: "jwk" }]);
    sig = $apply(node.sign, null, ["sha256", text, { __proto__: null, key: privateKey }]);
  } catch (err) {
    return null;
  }
  if ($byteLength(sig) !== k || !$cryptoRsaVerifies(node, n, e, text, sig)) return null;
  return $bytesFromU8(sig, k);
}

function $cryptoRsa(op, key, message, signature) {
  const node = $cryptoNeed();
  const size = $bytesRecord(key).len;
  const u8 = $bytesRecord(key).buf.u8;
  const extra = $bytesRecord(signature).len;
  const layout = $bytesRecord(signature).buf.u8;
  const text = $cryptoView(message, 0, $bytesRecord(message).len);
  if (op == 1) {
    if (extra !== 72) return null;
    return $cryptoRsaSign(node, u8, size, layout, text);
  }
  if (op == 2) {
    const k = $cryptoRsaModulusBytes(size);
    if (k === 0 || extra !== k) return null;
    const n = $cryptoRsaInt(u8, 0, k);
    const e = $cryptoRsaInt(u8, k, 8);
    if (!$cryptoRsaVerifies(node, n, e, text, $cryptoView(signature, 0, k))) return null;
    return $bytesFromU8(new $Uint8ArrayCtor(0), 0);
  }
  if (op == 3) {
    if ((extra & 7) !== 0) return null;
    return $cryptoRsaDecode(u8, size, layout, extra >>> 3);
  }
  if (op == 4) {
    if (extra !== 8) return null;
    const from = $cryptoRsaWord(layout, 0);
    const length = $cryptoRsaWord(layout, 4);
    if (from > size || length > size - from) return null;
    const out = new $Uint8ArrayCtor(length);
    for (let i = 0; i < length; i++) out[i] = u8[from + i];
    return $cryptoTake(out, length);
  }
  return null;
}
