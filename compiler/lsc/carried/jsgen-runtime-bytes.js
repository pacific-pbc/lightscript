
// ---------------------------------------------------------------------
// Bytes: a frozen, null-prototype wrapper
// whose record lives only in its private field (`$BytesStamp`), so a
// program never holds a typed array. A record is `{ buf, len }`: the value is the first `len`
// bytes of `buf.u8`, a `Uint8Array` this runtime created. A value never
// changes: an edit (`now b.push...`) builds a new wrapper and rebinds the
// local, so a copy of a `Bytes` value is a reference, as a string's is.
// The one exception is `now b.wipe()` (`$bytesWipe`), which zeroes the
// array in place for every value that shares it, by design.
//
// `buf.used` is how many bytes of `buf.u8` some value covers. An append
// writes into the spare capacity in place only when the value being
// extended ends exactly at `used`, so no other value can see those bytes;
// otherwise it copies. That keeps a loop of appends linear, as native's
// unique-buffer growth is. A write inside the value always copies.
//
// Only indexed reads and writes on a `Uint8Array` this runtime made, and
// the load-time-captured `length` getter, touch a typed array. No
// `%TypedArray%.prototype` method runs: `subarray` and `slice` consult
// `constructor` and `Symbol.species` at call time, so bytes are copied by
// loops instead. An in-range integer index on a typed array reads or
// writes its buffer directly and never consults a prototype.
// ---------------------------------------------------------------------

// The record is a private field of the wrapper, put on before the freeze
// by `$BytesStamp`, as a struct's brand is (`$Struct`,
// jsgen-runtime.js): no code outside the class can read or forge it, and a
// `Proxy` has none. A `WeakMap` held it before, at a weak-table insert per
// value.
class $BytesStamp extends $StampBase {
  #rec;
  constructor(o, rec) {
    super(o);
    this.#rec = rec;
  }
  static has(v) {
    return v !== null && typeof v === "object" && #rec in v;
  }
  static recordOf(v) {
    return v !== null && typeof v === "object" && #rec in v ? v.#rec : undefined;
  }
}

const $bytesStamped = $BytesStamp.has;
const $bytesRecordOf = $BytesStamp.recordOf;
const $RangeErrorCtor = globalThis.RangeError;
// Native's largest sequence: a longer value stops the program there.
const $bytesMax = 2147483647;
// `b.text()` builds its string one code unit (or surrogate pair) at a
// time; `fromCharCode` reads no `this`, but is still called via `$apply`.
const $fromCharCodeFn = $String.fromCharCode;

// The record and the buffer are runtime records (`$NoProto`), and the
// wrapper a `{}` whose prototype is then set to `null`, as a task handle's
// is (`$handle`): each keeps V8's fast properties. An object made with a
// null prototype is a dictionary, and each read of `len`, `buf`, `u8` or
// the private field a hash lookup.
function $BytesRec(buf, len) {
  this.buf = buf;
  this.len = len;
}
$BytesRec.prototype = $NoProto;

function $BytesBuf(u8, used) {
  this.u8 = u8;
  this.used = used;
  // A string literal's bytes (`$literalBytes`): static, as native's, so a
  // wipe refuses them.
  this.literal = false;
}
$BytesBuf.prototype = $NoProto;

function $bytesMake(buf, len) {
  const w = {};
  $ObjectSetPrototypeOf(w, null);
  new $BytesStamp(w, new $BytesRec(buf, len));
  return $ObjectFreeze(w);
}

function $bytesBuffer(capacity, used) {
  return new $BytesBuf(new $Uint8ArrayCtor(capacity), used);
}

function $isBytes(v) {
  return $bytesStamped(v);
}

function $bytesRecord(w) {
  return $bytesRecordOf(w);
}

// Stops the program as native's allocation failure does.
function $bytesTooLong() {
  throw new $RangeErrorCtor("Bytes: longer than 2147483647 bytes");
}

// A fresh buffer holding `rec`'s bytes, with room for `total` in all.
// A loop reads a record's field once, before it starts. While a record
// was a null-prototype dictionary, each read was a hash lookup (`LoadIC`):
// read per byte, it took 23% of lsc-sqlite's dev/scan on node.
// A `$BytesRec` is a fast object now, but a local is
// still the cheapest read.
function $bytesCopy(rec, total) {
  if (total > $bytesMax) $bytesTooLong();
  let capacity = total < 8 ? 8 : total;
  const n = rec.len;
  const buf = $bytesBuffer(capacity, n);
  const from = rec.buf.u8;
  const to = buf.u8;
  for (let i = 0; i < n; i++) to[i] = from[i];
  return buf;
}

// A new value: `rec`'s bytes, then `extra` bytes that `fill(u8, at)`
// writes. Reuses `rec`'s buffer when nothing else covers its tail.
function $bytesExtend(w, extra, fill) {
  const rec = $bytesRecord(w);
  const total = rec.len + extra;
  if (total > $bytesMax) $bytesTooLong();
  let buf = rec.buf;
  if (buf.used !== rec.len || total > $byteLength(buf.u8)) {
    const doubled = rec.len * 2;
    buf = $bytesCopy(rec, doubled > total ? (doubled > $bytesMax ? total : doubled) : total);
  }
  fill(buf.u8, rec.len);
  buf.used = total;
  return $bytesMake(buf, total);
}

function $bytesFromU8(u8, len) {
  const buf = $bytesBuffer(len, len);
  const to = buf.u8;
  for (let i = 0; i < len; i++) to[i] = u8[i];
  return $bytesMake(buf, len);
}

// Recent `s.bytes()` results, and their strings. A `Bytes` value never
// changes (an edit builds a new wrapper, and an append past this buffer's
// exact length copies it), so handing the same wrapper out again for an
// equal string is the same value. That keeps a loop that calls
// `source.bytes()` on one long string (lib/json's `Doc.string`, per node)
// from encoding it every time.
// 1. A string of `$stringBytesShort` code units or more is kept in a list
//    of null-prototype records, most recent first, up to `$stringBytesKept`
//    of them. lib/json's `jcs` reads one document's strings while it
//    encodes its keys, so one entry encoded the whole document again for
//    each string.
// 2. A shorter string has its own one-entry cache, so a stream of keys
//    never evicts a document.
// 3. A hit keeps `s` itself: V8 compares two distinct string objects by
//    content, so an equal string built again would otherwise cost a full
//    comparison on each later call.
const $stringBytesShort = 64;
const $stringBytesKept = 4;
let $stringBytesFirst = null;
// Counts the records `$stringBytes` has added, so a reader that found no
// record for a string asks again only after a new one (`$unitAscii`).
let $stringBytesAdded = 0;
let $stringBytesString = null;
let $stringBytesValue = null;

// A string of at most `$stringBytesHand` UTF-16 units is encoded here, not
// by `encode`, which cost about 1.2 to 1.8 us a call on node 26 for a
// sentence of 20 to 60 units: it allocates its array's buffer outside
// V8's heap. An array of at most 64 bytes is allocated on the heap, so:
// 1. ASCII text is copied one unit at a time into an array of its length,
//    through the captured `codePointAt` (any unit at 0x80 or above,
//    a surrogate included, reads 0x80 or above and ends the walk);
// 2. other text is written by the captured `encodeInto` into a buffer kept
//    for this (3 bytes a unit always holds it whole, so `read` is the
//    whole string), then copied into an array of the bytes written.
// Both give exactly `encode`'s bytes, a lone surrogate's U+FFFD included.
// A longer string is encoded whole, as before. lsc/regex takes `bytes()`
// of its subject at each search, and the ReadyGo screen searches short
// sentences with dozens of patterns each.
const $stringBytesHand = 64;
let $stringBytesInto = null;

function $stringBytesOf(s) {
  const n = s.length;
  if (n <= $stringBytesHand) {
    const u8 = new $Uint8ArrayCtor(n);
    let i = 0;
    while (i < n) {
      const c = $codePointAt(s, i);
      if (c >= 0x80) break;
      u8[i] = c;
      i++;
    }
    if (i === n) return $bytesMake(new $BytesBuf(u8, n), n);
    if ($stringBytesInto === null) $stringBytesInto = new $Uint8ArrayCtor($stringBytesHand * 3);
    const into = $stringBytesInto;
    const r = $apply($teEncodeIntoFn, $enc, [s, into]);
    if (r.read === n) {
      const written = r.written;
      const out = new $Uint8ArrayCtor(written);
      for (let j = 0; j < written; j++) out[j] = into[j];
      return $bytesMake(new $BytesBuf(out, written), written);
    }
  }
  const u8 = $teEncode(s);
  const len = $byteLength(u8);
  return $bytesMake(new $BytesBuf(u8, len), len);
}

// `s.bytes()`: the UTF-8 bytes of `s`.
function $stringBytes(s) {
  if (s.length < $stringBytesShort) {
    if (s === $stringBytesString) {
      $stringBytesString = s;
      return $stringBytesValue;
    }
    const w = $stringBytesOf(s);
    $stringBytesString = s;
    $stringBytesValue = w;
    return w;
  }
  let r = $stringBytesFirst;
  let before = null;
  let beforeLast = null;
  let count = 0;
  while (r !== null) {
    if (r.s === s) {
      r.s = s;
      if (before !== null) {
        before.next = r.next;
        r.next = $stringBytesFirst;
        $stringBytesFirst = r;
      }
      return r.w;
    }
    beforeLast = before;
    before = r;
    r = r.next;
    count++;
  }
  // Drops the least recently used record when all are held.
  if (count >= $stringBytesKept && beforeLast !== null) beforeLast.next = null;
  const w = $stringBytesOf(s);
  // UTF-8 length equals UTF-16 length exactly when `s` is all ASCII: any
  // other code unit, a lone surrogate included, makes the UTF-8 side longer.
  const ascii = $bytesRecord(w).len === s.length;
  $stringBytesFirst = { __proto__: null, s, w, ascii, next: $stringBytesFirst };
  $stringBytesAdded++;
  return w;
}

// Whether `s` is ASCII, as far as `$stringBytes` knows: true or false for
// a string whose bytes it holds (one of `$stringBytesShort` units or
// more), null for any other. It moves no record. `$unitIndex` reads it so
// that slicing a long ASCII text whose bytes were taken (lib/json's
// `Doc.string` takes `source.bytes()`, then slices `source` at byte
// offsets) converts no offset (jsgen-runtime-strings.js, `$unitAscii`).
function $stringBytesAscii(s) {
  for (let r = $stringBytesFirst; r !== null; r = r.next) if (r.s === s) return r.ascii;
  return null;
}

// `"text".bytes()` of a string literal: its helper (js_gen.lsc,
// `literalBytes`) keeps the bytes this builds in a `var` of its own, so a
// literal's bytes are built once a run, as native's are static, and a
// typed decoder's key test builds no `Bytes` per test (the one-value cache
// above misses on every test when a decoder tests its keys in turn). Their
// buffer is marked a literal's, so every read of the literal shares bytes
// that never change: no edit writes inside a value (each copies, or appends
// past its end into a buffer it alone ends at, and this one is exactly the
// text's length), and a wipe refuses them, as native's does (`$bytesWipe`).
function $literalBytes(s) {
  const w = $stringBytesOf(s);
  $bytesRecord(w).buf.literal = true;
  return w;
}

// `b.text()`: the string whose UTF-8 bytes are `b`, or a `Utf8Error`.
// Decoded by hand over the bytes, with the same automaton as native's
// `@lsc.bytes.valid_utf8` (runtime/bytes.lsc): a lead byte is ASCII or
// C2..F4; E0 needs A0..BF next (no overlong), ED needs 80..9F (no
// surrogate), F0 needs 90..BF (no overlong), F4 needs 80..8F (nothing
// above U+10FFFF); every other continuation is 80..BF, and a sequence cut
// off by the end is invalid. Native never replaces a bad byte: any of
// these is `Utf8Error(message: "invalid UTF-8", validUpTo: i)`, where `i`
// is the offset of the refused sequence's first byte, as native's
// `@lsc.bytes.valid_up_to`. No host decoder runs.
function $bytesText(w) {
  const rec = $bytesRecord(w);
  const u8 = rec.buf.u8;
  const n = rec.len;
  let s = "";
  let i = 0;
  while (i < n) {
    const b = u8[i];
    if (b < 0x80) {
      s += $apply($fromCharCodeFn, $String, [b]);
      i++;
      continue;
    }
    if (b < 0xc2 || b > 0xf4) return $utf8Error(i);
    const count = b < 0xe0 ? 1 : b < 0xf0 ? 2 : 3;
    if (n - i - 1 < count) return $utf8Error(i);
    let lower = b === 0xe0 ? 0xa0 : b === 0xf0 ? 0x90 : 0x80;
    let upper = b === 0xed ? 0x9f : b === 0xf4 ? 0x8f : 0xbf;
    let cp = b & (count === 1 ? 0x1f : count === 2 ? 0x0f : 0x07);
    for (let k = 1; k <= count; k++) {
      const c = u8[i + k];
      if (c < lower || c > upper) return $utf8Error(i);
      cp = (cp << 6) | (c & 0x3f);
      lower = 0x80;
      upper = 0xbf;
    }
    i += count + 1;
    if (cp > 0xffff) {
      const v = cp - 0x10000;
      s += $apply($fromCharCodeFn, $String, [0xd800 | (v >> 10), 0xdc00 | (v & 0x3ff)]);
    } else {
      s += $apply($fromCharCodeFn, $String, [cp]);
    }
  }
  return s;
}

// A built-in `Utf8Error`, branded as every struct is, with native's one
// message and the count of valid bytes before the bad one (S1-01), a
// `bigint` as every struct's `int` field is.
function $utf8Error(validUpTo) {
  const o = new $Struct("Utf8Error");
  o.message = "invalid UTF-8";
  o.validUpTo = $BigInt(validUpTo);
  return $ObjectFreeze(o);
}

// Native's `io_utf8_step` over `u8[0..n)`: each maximal invalid subpart
// becomes one U+FFFD, as native decodes arguments and directory names,
// and as `lsc.bytes.lossy_text` (runtime/bytes.lsc) decodes `textLossy`'s
// and `readTextLossy`'s text: the WHATWG decoder's replacement, which
// Rust's `from_utf8_lossy` also makes. No host decoder runs, so the two
// targets replace alike. With `strict`, an invalid subpart makes the
// result `null` instead. It builds the string 4,096 code units at a time.
function $utf8Decode(u8, n, strict) {
  let s = "";
  let units = new $Array(0);
  let k = 0;
  let i = 0;
  while (i < n) {
    const lead = u8[i];
    let cp = 0xfffd;
    let used = 1;
    let valid = false;
    if (lead < 0x80) {
      cp = lead;
      valid = true;
    } else {
      let need = 0;
      let low = 0x80;
      let high = 0xbf;
      if (lead >= 0xc2 && lead <= 0xdf) need = 2;
      else if (lead >= 0xe0 && lead <= 0xef) {
        need = 3;
        if (lead === 0xe0) low = 0xa0;
        if (lead === 0xed) high = 0x9f;
      } else if (lead >= 0xf0 && lead <= 0xf4) {
        need = 4;
        if (lead === 0xf0) low = 0x90;
        if (lead === 0xf4) high = 0x8f;
      }
      if (need > 0) {
        let v = lead & (need === 2 ? 0x1f : need === 3 ? 0x0f : 0x07);
        let ok = true;
        for (let j = 1; j < need; j++) {
          if (i + j >= n) {
            ok = false;
            break;
          }
          const c = u8[i + j];
          if (c < (j === 1 ? low : 0x80) || c > (j === 1 ? high : 0xbf)) {
            ok = false;
            break;
          }
          v = (v << 6) | (c & 0x3f);
          used = j + 1;
        }
        if (ok) {
          cp = v;
          valid = true;
        }
      }
    }
    if (!valid && strict) return null;
    i += used;
    if (cp > 0xffff) {
      const w = cp - 0x10000;
      $listSet(units, k, 0xd800 | (w >> 10));
      $listSet(units, k + 1, 0xdc00 | (w & 0x3ff));
      k += 2;
    } else {
      $listSet(units, k, cp);
      k += 1;
    }
    if (k >= 4096) {
      s += $apply($fromCharCodeFn, $String, units);
      units = new $Array(0);
      k = 0;
    }
  }
  if (k > 0) s += $apply($fromCharCodeFn, $String, units);
  return s;
}

function $utf8Lossy(u8, n) {
  return $utf8Decode(u8, n, false);
}

// The count of valid bytes before the first sequence that is not UTF-8
// in `u8[0..n)`, as native's `@lsc.bytes.valid_up_to` counts them: the
// offset of the refused sequence's first byte, or of one cut off by the
// end, or `n`.
function $utf8ValidUpTo(u8, n) {
  let i = 0;
  while (i < n) {
    const lead = u8[i];
    if (lead < 0x80) {
      i++;
      continue;
    }
    if (lead < 0xc2 || lead > 0xf4) return i;
    const count = lead < 0xe0 ? 1 : lead < 0xf0 ? 2 : 3;
    let lower = lead === 0xe0 ? 0xa0 : lead === 0xf0 ? 0x90 : 0x80;
    let upper = lead === 0xed ? 0x9f : lead === 0xf4 ? 0x8f : 0xbf;
    for (let k = 1; k <= count; k++) {
      if (i + k >= n) return i;
      const c = u8[i + k];
      if (c < lower || c > upper) return i;
      lower = 0x80;
      upper = 0xbf;
    }
    i += count + 1;
  }
  return n;
}

// `fs.readText`'s text of `u8[0..n)` (S1-02): the string, or for bytes
// that are not UTF-8 an `InvalidDataError`, "invalid UTF-8 at
// byte <validUpTo>", as native's codegen gives it (never a `Utf8Error`:
// reading text from I/O fails with `IoError`). The call names the path.
function $utf8Text(u8, n) {
  const s = $utf8Decode(u8, n, true);
  if (s !== null) return s;
  return $ioFailure("invalid UTF-8 at byte " + $utf8ValidUpTo(u8, n), "invalidData");
}

// `b.textLossy()` (S1-02): `b`'s text, each maximal invalid subpart one
// U+FFFD, as native's `lsc.bytes.lossy_text` makes it.
function $bytesTextLossy(w) {
  const rec = $bytesRecord(w);
  return $utf8Decode(rec.buf.u8, rec.len, false);
}

// `Bytes.withCapacity(n)`: the empty value; `n` only sizes its buffer.
function $bytesWithCapacity(n) {
  const c = $big(n);
  if (c <= 0n) return $bytesMake($bytesBuffer(0, 0), 0);
  if (c > $BigInt($bytesMax)) $bytesTooLong();
  return $bytesMake($bytesBuffer($Number(c), 0), 0);
}

// `Bytes.tryWithCapacity(n)`: `null` where `withCapacity` stops the
// program: above 2147483647 bytes, or when V8 cannot allocate the buffer,
// the one error `new Uint8Array(n)` throws for such an `n` (a `RangeError`).
function $bytesTryWithCapacity(n) {
  const c = $big(n);
  if (c <= 0n) return $bytesMake($bytesBuffer(0, 0), 0);
  if (c > $BigInt($bytesMax)) return null;
  let buf;
  try {
    buf = $bytesBuffer($Number(c), 0);
  } catch (e) {
    return null;
  }
  return $bytesMake(buf, 0);
}

// The last length asked for as a `bigint`, and that `bigint`: a parser
// tests `at < b.length()` once per byte, and a `bigint` is an immutable
// primitive, so handing out the same one again is safe.
let $bytesLengthN = 0;
let $bytesLengthBig = 0n;

function $bytesLength(w, safe) {
  const n = $bytesRecord(w).len;
  if (safe) return n;
  if (n !== $bytesLengthN) {
    $bytesLengthBig = $BigInt(n);
    $bytesLengthN = n;
  }
  return $bytesLengthBig;
}

// An offset as a JS index when `offset + width <= len` and `offset >= 0`,
// else -1. `offset` is a `number` or a `bigint`, by its proven range, and
// `width` is a `number` of at least 0. A `bigint` converts to the nearest
// `number`: exactly when its magnitude is at most 2**53, and otherwise to
// a `number` whose magnitude is at least 2**53, past every `len` (at most
// `$bytesMax`). So the one range test on the `number` is exact. It is
// several times faster than comparing a `bigint` with a `number`.
function $bytesFits(len, offset, width) {
  const at = typeof offset === "bigint" ? $Number(offset) : offset;
  return at >= 0 && at <= len - width ? at : -1;
}

// `b.get(i)` and `b[i]`: a `uint8` (a `number`), or `null`.
function $bytesGet(w, i) {
  const rec = $bytesRecord(w);
  const at = $bytesFits(rec.len, i, 1);
  return at < 0 ? null : rec.buf.u8[at];
}

// `b[i]`, whose index the checker proved in range: the typed array that
// holds `b`'s bytes, whose element `i` is byte `i`, as every value starts
// at its buffer's start. The generated code reads that element directly,
// with a `number` index, and keeps the array in a `const` where the
// binding holds one value for the whole function (js_gen.lsc, `u8s`): a
// record's `buf` and a buffer's `u8` never change. A read of a typed array
// at an integer index never consults a prototype.
function $bytesU8(w) {
  return $bytesRecordOf(w).buf.u8;
}

// `b[i]` in a build that won't ship (`lsc test`, `--dev`; js_gen.lsc,
// `checked_bytes`): the read `$bytesU8` lets through unchecked, with the
// check that a wrong proof of the index (a compiler bug) needs to fail the
// test.
function $bytesAt(w, i) {
  const v = $bytesGet(w, i);
  if (v === null) throw new $RangeErrorCtor("Bytes: index out of range");
  return v;
}

// `now b[i] = v`, whose index the checker proved in range: an index
// outside it would be a compiler bug, so it stops the program.
function $bytesSetAt(w, i, v) {
  const next = $bytesWrite(w, i, 1, false, $intBits(v, 8));
  if (next === null) throw new $RangeErrorCtor("Bytes: index out of range");
  return next;
}

// `now b.pop()`: the last byte (`null` when empty), then the value
// without it.
function $bytesLast(w) {
  const rec = $bytesRecord(w);
  return rec.len === 0 ? null : rec.buf.u8[rec.len - 1];
}

function $bytesDrop(w) {
  const rec = $bytesRecord(w);
  return $bytesMake(rec.buf, rec.len - 1);
}

// `b.slice(from, to)`: a copy of bytes `from..to`, or `null`; without
// `to` (S2-10), to the end.
function $bytesSlice(w, from, to) {
  const rec = $bytesRecord(w);
  const a = $bytesFits(rec.len, from, 0);
  const b = to === undefined ? rec.len : $bytesFits(rec.len, to, 0);
  if (a < 0 || b < 0 || a > b) return null;
  const n = b - a;
  const buf = $bytesBuffer(n, n);
  const src = rec.buf.u8;
  const out = buf.u8;
  for (let i = 0; i < n; i++) out[i] = src[a + i];
  return $bytesMake(buf, n);
}

// S1-19's searches, as native's `lsc_string_find` and `lsc_string_list`
// (runtime/strings.lsc) run them over a `Bytes`: byte by byte, left to
// right, with no host search. An empty needle matches at 0 (`lastIndexOf`:
// at the end), and every value starts with, ends with and contains it.

// Whether `part`'s first `m` bytes are `hay`'s from `at` on.
function $bytesMatchAt(hay, at, part, m) {
  for (let k = 0; k < m; k++) if (hay[at + k] !== part[k]) return false;
  return true;
}

// The first offset at or after `from` where `needle` occurs in `w`, or -1.
function $bytesFindFrom(w, needle, from) {
  const x = $bytesRecord(w);
  const y = $bytesRecord(needle);
  const m = y.len;
  const last = x.len - m;
  const hay = x.buf.u8;
  const part = y.buf.u8;
  for (let i = from; i <= last; i++) if ($bytesMatchAt(hay, i, part, m)) return i;
  return -1;
}

// `b.indexOf(needle)`: the offset of the first match, or `null`.
function $bytesIndexOf(w, needle, safe) {
  const at = $bytesFindFrom(w, needle, 0);
  if (at < 0) return null;
  return safe ? at : $BigInt(at);
}

// `b.indexOf(needle, from: n)`: the offset of the first match at byte `n`
// or after it, or `null`, as a String's `$strIndexOfFrom` but at any byte:
// a negative `n` counts from 0, and one past the end finds none, even for
// the empty needle. `n` comes as a `bigint` or a `number`.
function $bytesIndexOfFrom(w, needle, from, safe) {
  const len = $bytesRecord(w).len;
  let start = 0;
  if (typeof from === "bigint" ? from > 0n : from > 0) {
    if (typeof from === "bigint" ? from > $BigInt(len) : from > len) return null;
    start = $Number(from);
  }
  const at = $bytesFindFrom(w, needle, start);
  if (at < 0) return null;
  return safe ? at : $BigInt(at);
}

// `b.lastIndexOf(needle)`: the offset of the last match, or `null`.
function $bytesLastIndexOf(w, needle, safe) {
  const x = $bytesRecord(w);
  const y = $bytesRecord(needle);
  const m = y.len;
  const hay = x.buf.u8;
  const part = y.buf.u8;
  for (let i = x.len - m; i >= 0; i--) {
    if ($bytesMatchAt(hay, i, part, m)) return safe ? i : $BigInt(i);
  }
  return null;
}

function $bytesContains(w, needle) {
  return $bytesFindFrom(w, needle, 0) >= 0;
}

function $bytesStartsWith(w, prefix) {
  const x = $bytesRecord(w);
  const y = $bytesRecord(prefix);
  return y.len <= x.len && $bytesMatchAt(x.buf.u8, 0, y.buf.u8, y.len);
}

function $bytesEndsWith(w, suffix) {
  const x = $bytesRecord(w);
  const y = $bytesRecord(suffix);
  return y.len <= x.len && $bytesMatchAt(x.buf.u8, x.len - y.len, y.buf.u8, y.len);
}

// A new value: a copy of `w`'s bytes `from..to`, both in range.
function $bytesCopyRange(w, from, to) {
  const src = $bytesRecord(w).buf.u8;
  const n = to - from;
  const buf = $bytesBuffer(n, n);
  for (let i = 0; i < n; i++) buf.u8[i] = src[from + i];
  return $bytesMake(buf, n);
}

// `b.split(separator)`: copies of the pieces between the matches, left to
// right, without overlap, so `k` matches give `k + 1` pieces, empty ones
// included. An empty separator gives each byte alone, and none for an
// empty value, as `kind` 3 of native's `lsc_string_list`.
function $bytesSplit(w, separator) {
  const n = $bytesRecord(w).len;
  const m = $bytesRecord(separator).len;
  const out = new $Array(0);
  const plain = $chainPlain();
  if (m === 0) {
    for (let i = 0; i < n; i++) $madePush(out, plain, $bytesCopyRange(w, i, i + 1));
    return out;
  }
  let start = 0;
  for (;;) {
    const i = $bytesFindFrom(w, separator, start);
    if (i < 0) break;
    $madePush(out, plain, $bytesCopyRange(w, start, i));
    start = i + m;
  }
  $madePush(out, plain, $bytesCopyRange(w, start, n));
  return out;
}

// The unsigned `width`-byte number at `offset`, as a `bigint`, or `null`.
function $bytesRead(w, offset, width, little) {
  const rec = $bytesRecord(w);
  const at = $bytesFits(rec.len, offset, width);
  if (at < 0) return null;
  const u8 = rec.buf.u8;
  let v = 0n;
  for (let i = 0; i < width; i++) {
    const b = u8[little ? at + width - 1 - i : at + i];
    v = (v << 8n) | $BigInt(b);
  }
  return v;
}

// Stores the low `width` bytes of the bit pattern `bits`: a `number` (of
// at most 32 bits, from `$intBits` or `$floatToBits`), stored with the
// host's 32-bit operators, or a `bigint`. It picks by the representation,
// never the value.
function $bytesPut(u8, at, width, little, bits) {
  if (typeof bits === "number") {
    let word = bits;
    for (let i = 0; i < width; i++) {
      u8[little ? at + i : at + width - 1 - i] = word & 0xff;
      word >>>= 8;
    }
    return;
  }
  let rest = bits;
  for (let i = 0; i < width; i++) {
    u8[little ? at + i : at + width - 1 - i] = $Number(rest & 0xffn);
    rest >>= 8n;
  }
}

// A read integer: its bit pattern decoded to `bits`/`signed`, as a
// `number` when `safe`.
function $bytesReadInt(w, offset, width, little, signed, safe) {
  if (width <= 4) {
    // At most 32 bits: the value is exact in a `number`, with no `bigint`
    // made. A signed pattern sign-extends as `BigInt.asIntN` decodes it,
    // by the host's 32-bit operators: `| 0` reads 32 bits as signed, and a
    // narrower pattern shifts its sign bit to bit 31 and back, with no
    // pick by the value. The same read as
    // `$bytesReadNarrow`'s, written out here, on JSON's hot path.
    const rec = $bytesRecord(w);
    const at = $bytesFits(rec.len, offset, width);
    if (at < 0) return null;
    const u8 = rec.buf.u8;
    let v = 0;
    for (let i = 0; i < width; i++) v = v * 256 + u8[little ? at + width - 1 - i : at + i];
    const bits = width * 8;
    if (signed) v = bits === 32 ? v | 0 : (v << (32 - bits)) >> (32 - bits);
    return safe ? v : $BigInt(v);
  }
  if (width === 8) {
    // Runtime 3: 64 bits as two 32-bit halves, each a `number`. A value
    // within 2**53 of 0 is exact in one, so it is made with one `bigint`
    // at most, where the bytewise read made sixteen.
    // compiler/lsc/carried/fs_listing.lsc reads ten such words an entry.
    const rec = $bytesRecord(w);
    const at = $bytesFits(rec.len, offset, 8);
    if (at < 0) return null;
    const u8 = rec.buf.u8;
    const h = little ? at + 4 : at;
    const l = little ? at : at + 4;
    const hi = little
      ? u8[h] + u8[h + 1] * 256 + u8[h + 2] * 65536 + u8[h + 3] * 16777216
      : u8[h + 3] + u8[h + 2] * 256 + u8[h + 1] * 65536 + u8[h] * 16777216;
    const lo = little
      ? u8[l] + u8[l + 1] * 256 + u8[l + 2] * 65536 + u8[l + 3] * 16777216
      : u8[l + 3] + u8[l + 2] * 256 + u8[l + 1] * 65536 + u8[l] * 16777216;
    if (hi < 2097152) {
      const v = hi * 4294967296 + lo;
      return safe ? v : $BigInt(v);
    }
    if (signed && hi >= 4292870144) {
      const v = (hi - 4294967296) * 4294967296 + lo;
      return safe ? v : $BigInt(v);
    }
  }
  const u = $bytesRead(w, offset, width, little);
  return u === null ? null : $narrow($bitsDecode(u, width * 8, signed), safe);
}

// A float's bit pattern, and back. Each width goes through a private
// typed array (`Float64Array` or `Float32Array`) that shares its buffer
// with a `Uint32Array`: a typed-array element store or load keeps a NaN's
// payload bit for bit. A `DataView` call through `$apply` would pass the
// value in an argument array, whose double elements V8 canonicalizes once
// the code is optimized, so a NaN payload (`0x7ff0000000000001`,
// float32 `0x7fc0beef`) would come back as the default NaN. A float32
// signaling NaN still comes back quiet (`0x7f800001` as `0x7fc00001`): a JS
// number is a float64, and V8 sets the quiet bit when it widens a float32
// to one (docs/j1-js-backend.md, "Slice 5", float `.bits()`).
const $Float64ArrayCtor = globalThis.Float64Array;
const $Float32ArrayCtor = globalThis.Float32Array;
const $ArrayBufferCtor = globalThis.ArrayBuffer;
const $f64Slot = new $Float64ArrayCtor(new $ArrayBufferCtor(8));
const $f64Words = new $Uint32ArrayCtor($f64Slot.buffer);
const $f32Slot = new $Float32ArrayCtor(new $ArrayBufferCtor(4));
const $f32Word = new $Uint32ArrayCtor($f32Slot.buffer);
// The words are in platform byte order: 1.0 is `0x3ff00000_00000000`.
// shake: with $f64Slot
$f64Slot[0] = 1;
const $f64Hi = $f64Words[1] === 0x3ff00000 ? 1 : 0;
const $f64Lo = 1 - $f64Hi;

// A float32's pattern is a `number` (a uint32), and a float64's a
// `bigint`; `$floatFromBits` takes a float32's pattern either way.
function $floatToBits(v, bits) {
  if (bits === 32) {
    $f32Slot[0] = v;
    return $f32Word[0];
  }
  $f64Slot[0] = v;
  return ($BigInt($f64Words[$f64Hi]) << 32n) | $BigInt($f64Words[$f64Lo]);
}

function $floatFromBits(u, bits) {
  if (bits === 32) {
    $f32Word[0] = typeof u === "number" ? u : $Number(u & 0xffffffffn);
    return $f32Slot[0];
  }
  $f64Words[$f64Hi] = $Number((u >> 32n) & 0xffffffffn);
  $f64Words[$f64Lo] = $Number(u & 0xffffffffn);
  return $f64Slot[0];
}

// The unsigned pattern of `width` bytes, at most 4, at `offset`, as a
// `number`, or `null` when they do not fit: `$bytesReadInt`'s narrow read,
// which `$bytesReadFloat` calls too, so that a module that reads floats
// and no ints carries no `$bytesReadInt`.
function $bytesReadNarrow(w, offset, width, little) {
  const rec = $bytesRecord(w);
  const at = $bytesFits(rec.len, offset, width);
  if (at < 0) return null;
  const u8 = rec.buf.u8;
  let v = 0;
  for (let i = 0; i < width; i++) v = v * 256 + u8[little ? at + width - 1 - i : at + i];
  return v;
}

function $bytesReadFloat(w, offset, width, little) {
  // A float32's 4 bytes read as a `number`, with no `bigint` made.
  const u = width === 4 ? $bytesReadNarrow(w, offset, 4, little) : $bytesRead(w, offset, width, little);
  return u === null ? null : $floatFromBits(u, width * 8);
}

// `now b.pushU16Be(v)` and the like: `bits` is the value's bit pattern.
function $bytesPush(w, width, little, bits) {
  return $bytesExtend(w, width, (u8, at) => $bytesPut(u8, at, width, little, bits));
}

// `now b.setU16Be(offset, v)`: the new value, or `null` when it does not
// fit (the binding is then unchanged).
function $bytesWrite(w, offset, width, little, bits) {
  const rec = $bytesRecord(w);
  const at = $bytesFits(rec.len, offset, width);
  if (at < 0) return null;
  const buf = $bytesCopy(rec, rec.len);
  $bytesPut(buf.u8, at, width, little, bits);
  return $bytesMake(buf, rec.len);
}

// `now b.setBytes(at, src, from, to)`: the new value, with `src` bytes
// `from..to` from `at` on, or `null` when either range does not fit (the
// binding is then unchanged). One copy of `b` per call: the runtime has no
// reference count, so it cannot know that `b`'s buffer is unique.
// `src` is read before the new buffer is written. The
// two-argument form passes no `from` and `to`: all of `src`.
function $bytesSetBytes(w, at, src, from, to) {
  const rec = $bytesRecord(w);
  const source = $bytesRecord(src);
  const a = from === undefined ? 0 : $bytesFits(source.len, from, 0);
  const b = to === undefined ? source.len : $bytesFits(source.len, to, 0);
  if (a < 0 || b < 0 || a > b) return null;
  const n = b - a;
  const start = $bytesFits(rec.len, at, n);
  if (start < 0) return null;
  const buf = $bytesCopy(rec, rec.len);
  const src8 = source.buf.u8;
  const out = buf.u8;
  for (let i = 0; i < n; i++) out[start + i] = src8[a + i];
  return $bytesMake(buf, rec.len);
}

// A value's bit pattern in [0, 2**bits), for a `Bytes` write or
// `fromBits`: for a `number` and at most 32 bits, a `number` made with the
// host's 32-bit operators, which reduce an integer modulo 2**32 exactly;
// otherwise a `bigint`. It picks by the representation and the width,
// never the value, and makes no `bigint` of a narrow value.
function $intBits(v, bits) {
  if (typeof v === "number" && bits <= 32) return bits === 32 ? v >>> 0 : v & (2 ** bits - 1);
  return $bitsEncode($big(v), bits);
}

function $bytesAppend(w, other) {
  const src = $bytesRecord(other);
  const n = src.len;
  if (n === 0) return w;
  const from = src.buf.u8;
  return $bytesExtend(w, n, (u8, at) => {
    for (let i = 0; i < n; i++) u8[at + i] = from[i];
  });
}

// `now b.truncate(n)`: the first `n` bytes, or `null` when `n` is out of
// range. The shorter value shares the buffer; it no longer ends at
// `used`, so a later append to it copies.
function $bytesTruncate(w, count) {
  const rec = $bytesRecord(w);
  const n = $bytesFits(rec.len, count, 0);
  if (n < 0) return null;
  return $bytesMake(rec.buf, n);
}

// Unsigned LEB128, seven bits per byte, least significant group first.
function $bytesPushVarint(w, v) {
  let rest = $big(v);
  let count = 1;
  for (let probe = rest >> 7n; probe !== 0n; probe >>= 7n) count++;
  return $bytesExtend(w, count, (u8, at) => {
    for (let i = 0; i < count; i++) {
      const low = $Number(rest & 0x7fn);
      rest >>= 7n;
      u8[at + i] = i + 1 < count ? low | 0x80 : low;
    }
  });
}

// `b.varint(offset)`: `(value, next offset)`, both `bigint`s, or `null`
// for a truncated, overlong or over-64-bit encoding, as native.
function $bytesVarint(w, offset) {
  const rec = $bytesRecord(w);
  const len = rec.len;
  const start = $bytesFits(len, offset, 1);
  if (start < 0) return null;
  const u8 = rec.buf.u8;
  let v = 0n;
  for (let i = 0; ; i++) {
    const at = start + i;
    if (at >= len) return null;
    const b = u8[at];
    if (i === 9 && b > 1) return null;
    v |= $BigInt(b & 0x7f) << $BigInt(7 * i);
    if (b < 0x80) {
      if (b === 0 && i !== 0) return null;
      return $tuple({ __proto__: $NoProto, 0: v, 1: $BigInt(at + 1) });
    }
  }
}

const $hexDigits = "0123456789abcdef";

function $bytesHex(w) {
  const rec = $bytesRecord(w);
  const u8 = rec.buf.u8;
  const n = rec.len;
  let s = "";
  for (let i = 0; i < n; i++) {
    const b = u8[i];
    s += $hexDigits[b >> 4] + $hexDigits[b & 15];
  }
  return s;
}

// `a.equalSecret(b)` (S1-09), as native's `lsc.bytes.equal_secret`:
// lengths that differ answer at once; otherwise every byte pair's
// difference is ORed in, with no early exit and no branch on a byte. A
// JavaScript engine makes no constant-time promise, so on node this is the
// loop's shape, not a guarantee (docs/reference.md, "Random numbers and
// secrets").
function $bytesEqualSecret(a, b) {
  const x = $bytesRecord(a);
  const y = $bytesRecord(b);
  const n = x.len;
  if (n !== y.len) return false;
  const p = x.buf.u8;
  const q = y.buf.u8;
  let d = 0;
  for (let i = 0; i < n; i++) d |= p[i] ^ q[i];
  return d === 0;
}

// Native's refusal of a static value's wipe (lower_bytes.lsc), word for word.
const $bytesWipeStatic = "Bytes.wipe: these bytes are a literal's or a constant's, whose storage is static and holds no secret";

// `now b.wipe()`: zeroes
// the array `b`'s record points at, all of it, so every value that shares
// it (a copy of `b`, a `truncate` of it) reads zeros after; a slice is a
// copy and is not reached. The `s.bytes()` caches drop a value of that
// array, so a later `s.bytes()` encodes `s` again rather than give zeros.
// A string literal's bytes (`$literalBytes`), or a piece of them that
// shares their buffer, are static as natively: the wipe writes nothing and
// gives native's `InvalidError`. A String is the engine's and is not
// reached; and node makes no claim about copies its engine keeps
// (docs/reference.md, "Bytes", wipe).
function $bytesWipe(w) {
  const rec = $bytesRecord(w);
  if (rec.buf.literal) {
    return $builtinFields("InvalidError", ["message", "path"], [$bytesWipeStatic, null]);
  }
  const u8 = rec.buf.u8;
  const n = $byteLength(u8);
  for (let i = 0; i < n; i++) u8[i] = 0;
  if ($stringBytesValue !== null && $bytesRecord($stringBytesValue).buf === rec.buf) {
    $stringBytesString = null;
    $stringBytesValue = null;
  }
  let r = $stringBytesFirst;
  let before = null;
  while (r !== null) {
    if ($bytesRecord(r.w).buf === rec.buf) {
      if (before === null) $stringBytesFirst = r.next;
      else before.next = r.next;
    } else {
      before = r;
    }
    r = r.next;
  }
  return null;
}

// A hex digit's value in either case, or 16.
function $hexNibble(c) {
  if (c >= 48 && c <= 57) return c - 48;
  const folded = c | 32;
  if (folded >= 97 && folded <= 102) return folded - 87;
  return 16;
}

// `Bytes.fromHex(s)`, or `null` for an odd length or a non-hex digit. A
// non-ASCII character is never a digit, so its UTF-16 length and UTF-8
// length give the same answer: `null`.
function $bytesFromHex(s) {
  const n = s.length;
  if (n % 2 !== 0) return null;
  const count = n / 2;
  const buf = $bytesBuffer(count, count);
  const out = buf.u8;
  for (let i = 0; i < count; i++) {
    const hi = $hexNibble($codePointAt(s, 2 * i));
    const lo = $hexNibble($codePointAt(s, 2 * i + 1));
    if ((hi | lo) >= 16) return null;
    out[i] = (hi << 4) | lo;
  }
  return $bytesMake(buf, count);
}

// S2-10: `Bytes(xs)`: a new value of a `List<uint8>`'s elements, each a
// `number` in 0..255, read plainly as `Set(xs)` reads a list
// (jsgen-runtime.js, "Reading a list this runtime made").
function $bytesFromList(xs) {
  const n = xs.length;
  if (n > $bytesMax) $bytesTooLong();
  const buf = $bytesBuffer(n, n);
  const out = buf.u8;
  for (let i = 0; i < n; i++) out[i] = $Number(xs[i]);
  return $bytesMake(buf, n);
}

// S2-10: `Bytes(size: n, fill: x)`: `n` bytes, each `x`. The checker
// proved `n` in 0..2147483647, as native's `lsc.bytes.filled` takes it.
function $bytesFilled(n, fill) {
  const count = typeof n === "bigint" ? $Number(n) : n;
  if (count > $bytesMax) $bytesTooLong();
  const buf = $bytesBuffer(count, count);
  const out = buf.u8;
  const x = $Number(fill);
  if (x !== 0) for (let i = 0; i < count; i++) out[i] = x;
  return $bytesMake(buf, count);
}

// S2-10: `now b.pushUtf8(s)`: `s`'s UTF-8 bytes after `w`'s, written into
// the spare capacity where nothing else covers it (`$bytesExtend`), with
// no `Bytes` value made for `s` on the way.
function $bytesPushUtf8(w, s) {
  const u8 = $teEncode(s);
  const n = $byteLength(u8);
  if (n === 0) return w;
  return $bytesExtend(w, n, (out, at) => {
    for (let i = 0; i < n; i++) out[at + i] = u8[i];
  });
}

// `now b.pushCodePoint(c)`: appends the UTF-8 bytes of scalar code point
// `c` (a `number` or a `bigint`) into `w` (`$bytesExtend`), returning the
// new Bytes wrapper, or `null` without touching `w` for a negative value,
// a surrogate (U+D800 to U+DFFF) or one past U+10FFFF.
function $bytesPushCodePoint(w, c) {
  if (typeof c === "bigint") {
    if (c < 0n || c > 0x10ffffn) return null;
    c = $Number(c);
  }
  if (c < 0 || c > 0x10ffff || (c >= 0xd800 && c <= 0xdfff)) return null;
  if (c < 0x80) {
    return $bytesExtend(w, 1, (out, at) => {
      out[at] = c;
    });
  }
  if (c < 0x800) {
    return $bytesExtend(w, 2, (out, at) => {
      out[at] = 0xc0 | (c >> 6);
      out[at + 1] = 0x80 | (c & 0x3f);
    });
  }
  if (c < 0x10000) {
    return $bytesExtend(w, 3, (out, at) => {
      out[at] = 0xe0 | (c >> 12);
      out[at + 1] = 0x80 | ((c >> 6) & 0x3f);
      out[at + 2] = 0x80 | (c & 0x3f);
    });
  }
  return $bytesExtend(w, 4, (out, at) => {
    out[at] = 0xf0 | (c >> 18);
    out[at + 1] = 0x80 | ((c >> 12) & 0x3f);
    out[at + 2] = 0x80 | ((c >> 6) & 0x3f);
    out[at + 3] = 0x80 | (c & 0x3f);
  });
}

// S2-10: the base64 alphabets (RFC 4648, sections 4 and 5) as character
// codes, by 6-bit value, and back: `$base64Values` gives a code's value
// in the standard alphabet and `$base64UrlValues` in the URL-safe one, 64
// for any other code, as native's `base64Value`.
const $base64StdCodes = new $Uint8ArrayCtor(64);
const $base64UrlCodes = new $Uint8ArrayCtor(64);
const $base64Values = new $Uint8ArrayCtor(256);
const $base64UrlValues = new $Uint8ArrayCtor(256);
// shake: with $base64Values $base64UrlValues
for (let i = 0; i < 256; i++) {
  $base64Values[i] = 64;
  $base64UrlValues[i] = 64;
}
// shake: with $base64StdCodes $base64UrlCodes $base64Values $base64UrlValues
for (let v = 0; v < 64; v++) {
  const c = v < 26 ? v + 65 : v < 52 ? v + 71 : v < 62 ? v - 4 : 0;
  $base64StdCodes[v] = c === 0 ? (v === 62 ? 43 : 47) : c;
  $base64UrlCodes[v] = c === 0 ? (v === 62 ? 45 : 95) : c;
  $base64Values[$base64StdCodes[v]] = v;
  $base64UrlValues[$base64UrlCodes[v]] = v;
}

// S2-10: `b.base64()` and `b.base64Url()`, as native's `lsc.bytes.base64`:
// each 3 bytes as 4 characters, a last group of 1 or 2 bytes as 2 or 3,
// then `=` up to 4 where `pad` holds. The string is built 4,096 code
// units at a time, through an array whose every index is its own, so no
// write reaches `Array.prototype` (`$listSet`).
function $bytesBase64(w, url, pad) {
  const rec = $bytesRecord(w);
  const u8 = rec.buf.u8;
  const n = rec.len;
  const d = url ? $base64UrlCodes : $base64StdCodes;
  const rest = n % 3;
  const whole = n - rest;
  const count = (whole / 3) * 4 + (rest === 0 ? 0 : pad ? 4 : rest + 1);
  if (count > $bytesMax) $bytesTooLong();
  const room = count < 4096 ? count : 4096;
  const units = new $Array(0);
  for (let j = 0; j < room; j++) $listSet(units, j, 0);
  let s = "";
  let k = 0;
  for (let i = 0; i < whole; i += 3) {
    const a = u8[i];
    const b = u8[i + 1];
    const c = u8[i + 2];
    units[k] = d[a >> 2];
    units[k + 1] = d[((a & 3) << 4) | (b >> 4)];
    units[k + 2] = d[((b & 15) << 2) | (c >> 6)];
    units[k + 3] = d[c & 63];
    k += 4;
    if (k === 4096) {
      s += $apply($fromCharCodeFn, $String, units);
      k = 0;
    }
  }
  if (rest !== 0) {
    const a = u8[whole];
    const b = rest === 2 ? u8[whole + 1] : 0;
    units[k] = d[a >> 2];
    units[k + 1] = d[((a & 3) << 4) | (b >> 4)];
    k += 2;
    if (rest === 2) units[k++] = d[(b & 15) << 2];
    else if (pad) units[k++] = 61;
    if (pad) units[k++] = 61;
  }
  if (k > 0) {
    units.length = k;
    s += $apply($fromCharCodeFn, $String, units);
  }
  return s;
}

// S2-10: the messages of a refused base64 text's `ParseError`, by
// native's code less one (src/check/bytes.rs, `BASE64_FAULTS`).
const $base64Faults = [
  "the length is not a multiple of 4",
  "the length is 1 more than a multiple of 4",
  "`=` is padding, allowed only at the end",
  "not a base64 character",
  "not a base64url character",
  "the last character has bits set past the data",
  "the length without white space and padding is 1 more than a multiple of 4",
  "`=` padding must fill the last group to 4 characters",
];

// ASCII white space, as native's `base64Space`.
function $base64Space(c) {
  return c === 32 || c === 9 || c === 10 || c === 12 || c === 13;
}

// S2-10: `Bytes.fromBase64(s)` and `Bytes.fromBase64Url(s)`, as native's
// `lsc.bytes.from_base64`, over the text's UTF-8 bytes, so each offset is
// a byte offset: `mode` 0 refuses `=` padding, 1 requires it and 2 is
// lenient. The bytes, or a `ParseError` at the fault.
function $bytesFromBase64(text, url, mode) {
  const data = $teEncode(text);
  const n = $byteLength(data);
  let end = n;
  if (mode === 1) {
    if (n % 4 !== 0) return $parseError($base64Faults[0], n);
    if (n !== 0 && data[n - 1] === 61) {
      end = n - 1;
      if (data[n - 2] === 61) end = n - 2;
    }
  } else if (mode === 0) {
    if (n % 4 === 1) return $parseError($base64Faults[1], n);
  }
  const values = url ? $base64UrlValues : $base64Values;
  const capacity = ((n >> 2) + 1) * 3;
  const buf = $bytesBuffer(capacity, 0);
  const out = buf.u8;
  let size = 0;
  let acc = 0;
  let bits = 0;
  let count = 0;
  let pads = 0;
  let firstPad = 0;
  let last = 0;
  for (let at = 0; at < end; at++) {
    const c = data[at];
    if (mode === 2 && $base64Space(c)) continue;
    if (mode === 2 && c === 61) {
      if (pads === 0) firstPad = at;
      pads++;
      continue;
    }
    if (pads !== 0) return $parseError($base64Faults[2], firstPad);
    const v = values[c];
    if (v === 64) {
      const fault = c === 61 && mode === 1 ? 3 : url ? 5 : 4;
      return $parseError($base64Faults[fault - 1], at);
    }
    acc = ((acc << 6) | v) & 0xffffff;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out[size++] = (acc >> bits) & 255;
    }
    count++;
    last = at;
  }
  if (mode === 2) {
    const rest = count % 4;
    if (rest === 1) return $parseError($base64Faults[6], n);
    if (pads !== 0 && (rest === 0 || rest + pads !== 4)) return $parseError($base64Faults[7], firstPad);
  }
  if ((acc & ((1 << bits) - 1)) !== 0) return $parseError($base64Faults[5], mode === 2 ? last : end - 1);
  buf.used = size;
  return $bytesMake(buf, size);
}

// `Bytes.fromU32Be(n)` and `Bytes.fromU64Be(n)`.
function $bytesFromInt(v, width) {
  const buf = $bytesBuffer(width, width);
  $bytesPut(buf.u8, 0, width, false, $intBits(v, width * 8));
  return $bytesMake(buf, width);
}

function $hasherAddBytes(h, w) {
  const rec = $bytesRecord(w);
  $hasherAddU8(h, rec.buf.u8, rec.len);
}

// `a == b` and derived `equals`: same length and same bytes.
function $bytesEqual(a, b) {
  const x = $bytesRecord(a);
  const y = $bytesRecord(b);
  const n = x.len;
  if (n !== y.len) return false;
  const xu = x.buf.u8;
  const yu = y.buf.u8;
  for (let i = 0; i < n; i++) if (xu[i] !== yu[i]) return false;
  return true;
}

// Derived `compare`: `memcmp` over the shorter length, then the length.
function $bytesCompare(a, b) {
  const x = $bytesRecord(a);
  const y = $bytesRecord(b);
  const k = x.len < y.len ? x.len : y.len;
  const xu = x.buf.u8;
  const yu = y.buf.u8;
  for (let i = 0; i < k; i++) {
    if (xu[i] !== yu[i]) return xu[i] < yu[i] ? -1n : 1n;
  }
  return x.len < y.len ? -1n : x.len > y.len ? 1n : 0n;
}

// ---------------------------------------------------------------------
// A list that no setter on `Array.prototype` reaches: an array whose
// prototype is null, so `list[list.length] = x` always makes an own
// element. The registry and scrub-on-write's scan build every list they
// fill this way, so a host or library that puts a setter on
// `Array.prototype[0]` can't make a scan find nothing. An array literal defines its elements and
// needs none.
function $scrubList() {
  return $ObjectSetPrototypeOf([], null);
}

// ---------------------------------------------------------------------
// The registry of secret values, as native's (runtime/secrets.lsc):
// the same pieces, floor, forms, dedup and cap, item for item. Only
// scrub-on-write's scan reads it (below, `$scrubSet`), and no program can
// read it.
// node runs one thread, so the snapshot is swapped with a plain store: a
// scan only ever sees a whole one. Only `stdio.readSecret`
// (jsgen-runtime-caps.js) registers: no program can register a value it
// chose, or read the set.
//
// `$secretSnapshot` is null while the set is empty, else a frozen record:
// `entries`, each piece's plain bytes, and `needles`, each needle's bytes
// (a `Uint8Array`), the plain form first for each piece; and `bytes`,
// the needles' total length.

let $secretSnapshot = null;
// How many registrations the registry turned away, and whether it is full:
// once a value passed the cap, every later registration is refused before
// its value is looked at, so what reaches standard error never depends on
// whether a value is in the set.
let $secretRefused = 0;
// null, or why it is full, as native's `fullSlot`: "attempts" or "bytes" for
// the cap that tripped, "error" for a registration that threw.
let $secretFull = null;
// What the cap counts, as native's `admittedSlot`: the eligible
// registration attempts admitted (one per registration with at least one
// eligible piece, however many it brought), and the needle bytes of every
// eligible piece they brought; each whether or not the set had it already.
let $secretAdmitted = 0;
let $secretAdmittedBytes = 0;

const $secretPieceLimit = 4096;

// `stdio.readSecret`'s value, a String.
function $secretRegister(v) {
  if ($secretFull !== null) {
    $secretRefuse($secretFull);
    return;
  }
  const refused = $secretRegisterValue(v);
  if (refused !== null) $secretRefuse(refused);
}

// A refused registration: the registry is full from now on, for `why`
// ("attempts", "bytes" or "error"), and the counted line names the cap that
// tripped, as native's `writeRefusal`.
function $secretRefuse(why) {
  if ($secretFull === null) $secretFull = why;
  $secretRefused++;
  if ($secretRefused === 1 || $secretRefused % 1000 === 0) {
    // The counts the cap holds, not the set's entries (membership-blind).
    const kind = $secretFull;
    // The budget that ran out, never how many values the set holds, which
    // would tell duplicates from new values; then the attempts refused,
    // not secrets left unscrubbed, since a refused duplicate is still
    // scrubbed. An error names the attempts admitted before it.
    const plural = (n) => (n === 1 ? "" : "s");
    const head = kind === "error" ? "secret registry out of memory (" : "secret registry full (";
    const budget =
      kind === "bytes"
        ? "1 MiB of form bytes"
        : kind === "attempts"
          ? "4,096 registration attempts"
          : $secretAdmitted + " registration attempt" + plural($secretAdmitted);
    const tail = kind === "error" ? " refused" : " after the cap";
    const line = head + budget + "): " + $secretRefused + " attempt" + plural($secretRefused) + tail + "\n";
    if (typeof $stderrWriteSync === "function") $stderrWriteSync(line);
  }
}

// `v`'s bytes: a String's UTF-8, a `Bytes`' own; null for any other value.
function $secretBytesOf(v) {
  if (typeof v === "string") {
    const u8 = $apply($teEncodeFn, $enc, [v]);
    return { __proto__: null, u8, len: $byteLength(u8) };
  }
  if (v !== null && typeof v === "object" && $isBytes(v)) {
    const rec = $bytesRecord(v);
    return { __proto__: null, u8: rec.buf.u8, len: rec.len };
  }
  return null;
}

// `v` into the set: null, or the cap it would pass ("attempts" or "bytes"),
// and then nothing of it is added.
function $secretRegisterValue(v) {
  const value = $secretBytesOf(v);
  if (value === null || value.len < 8) return null;
  const pieces = $secretPieces(value.u8, value.len);
  // Pass 1, as native's: every eligible piece's forms and their bytes,
  // counted per attempt whether or not the set holds the piece, and the
  // caps decided from those counts alone, before anything asks about
  // membership. So
  // a duplicate and a new value do the same work up to here and cross
  // the cap alike, and neither publishes a snapshot then.
  const eligible = $scrubList();
  const formsOf = $scrubList();
  let admittedBytes = 0;
  for (let p = 0; p < pieces.length; p++) {
    const piece = pieces[p];
    if (!$secretEligible(piece)) continue;
    const forms = $secretForms(piece);
    eligible[eligible.length] = piece;
    formsOf[formsOf.length] = forms;
    for (let k = 0; k < forms.length; k++) admittedBytes += $byteLength(forms[k]);
  }
  if (eligible.length === 0) return null;
  // One eligible attempt, however many pieces it brings (a line over 4 KiB
  // is two pieces but one attempt); the bytes of every piece.
  if ($secretAdmitted + 1 > 4096) return "attempts";
  if ($secretAdmittedBytes + admittedBytes > 1048576) return "bytes";
  // Pass 2, as native's: the snapshot built again from the old one and
  // each piece the set doesn't hold, and published either way. This pass
  // is not time-blind: a held piece skips its copy, so it costs a little
  // less than a new one, and $secretSame stops at the first differing byte,
  // so its time also follows a shared prefix. As native's note says, only
  // the terminal's user registers today and nothing a program can run times
  // a registration alone; the registry is planned to need no lookups.
  const old = $secretSnapshot;
  const oldEntries = old === null ? $scrubList() : old.entries;
  const oldNeedles = old === null ? $scrubList() : old.needles;
  const entries = $scrubList();
  for (let i = 0; i < oldEntries.length; i++) entries[i] = oldEntries[i];
  const needles = $scrubList();
  for (let i = 0; i < oldNeedles.length; i++) needles[i] = oldNeedles[i];
  let bytes = old === null ? 0 : old.bytes;
  for (let p = 0; p < eligible.length; p++) {
    const piece = eligible[p];
    if ($secretKnown(entries, piece)) continue;
    const forms = formsOf[p];
    entries[entries.length] = piece;
    for (let k = 0; k < forms.length; k++) {
      needles[needles.length] = forms[k];
      bytes += $byteLength(forms[k]);
    }
  }
  const next = $ObjectFreeze({ __proto__: null, entries, needles, bytes });
  // Scrub-on-write's automaton of the new set, built here, off the write
  // path, while the switch is on, and before anything is published or
  // counted, as native's `register` builds it (runtime/secrets.lsc): a
  // build that throws leaves the old snapshot, its automaton and the cap's
  // counts as they were, and its caller counts the refusal.
  const auto = $scrubOn() ? $scrubAutomaton(needles) : null;
  // The cap counts the attempt only now that it is in.
  $secretAdmitted += 1;
  $secretAdmittedBytes += admittedBytes;
  $secretSnapshot = next;
  if (auto !== null) {
    $scrubAuto = auto;
    $scrubAutoFor = next;
  }
  return null;
}

// The `len` bytes of `u8` as pieces, each a fresh `Uint8Array`, as
// native's `nextPiece`: each line, a line ending at CR, LF or CRLF taken
// as one (the scrub releases a line at CR as well as LF); then, for a
// value that had a break, the whole value once more. A line or the
// whole over 4 KiB gives its first and its last 4 KiB.
function $secretPieces(u8, len) {
  const out = $scrubList();
  const add = (start, count) => {
    if (count > $secretPieceLimit) {
      out[out.length] = $secretSlice(u8, start, $secretPieceLimit);
      out[out.length] = $secretSlice(u8, start + count - $secretPieceLimit, $secretPieceLimit);
    } else {
      out[out.length] = $secretSlice(u8, start, count);
    }
  };
  let broke = false;
  let start = 0;
  while (start <= len) {
    let end = start;
    while (end < len && u8[end] !== 10 && u8[end] !== 13) end++;
    let next = end + 1;
    if (end < len) {
      broke = true;
      if (u8[end] === 13 && next < len && u8[next] === 10) next++;
    }
    add(start, end - start);
    start = next;
  }
  if (broke) add(0, len);
  return out;
}

function $secretSlice(u8, at, count) {
  const out = new $Uint8ArrayCtor(count);
  for (let i = 0; i < count; i++) out[i] = u8[at + i];
  return out;
}

function $secretSame(a, b) {
  const n = $byteLength(a);
  if (n !== $byteLength(b)) return false;
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return false;
  return true;
}

// The strength floor: 8 bytes with 5 distinct, and 16 for only ASCII
// letters or only digits.
function $secretEligible(piece) {
  const n = $byteLength(piece);
  if (n < 8) return false;
  const seen = new $Uint8ArrayCtor(256);
  let distinct = 0;
  let letters = true;
  let digits = true;
  for (let i = 0; i < n; i++) {
    const b = piece[i];
    if (seen[b] === 0) {
      seen[b] = 1;
      distinct++;
    }
    if (!((b >= 65 && b <= 90) || (b >= 97 && b <= 122))) letters = false;
    if (b < 48 || b > 57) digits = false;
  }
  if (distinct < 5) return false;
  if ((letters || digits) && n < 16) return false;
  return true;
}

function $secretKnown(entries, piece) {
  for (let i = 0; i < entries.length; i++) if ($secretSame(entries[i], piece)) return true;
  return false;
}

// The piece's needles, as native's `emitForms`: plain, hex lower and
// upper, base64 and base64url at alignments 0 to 2, JSON-escaped,
// `\x`-escaped and URL-encoded (`%2f`, `%2F`), each cut to 4 KiB, with an
// empty form and one equal to an earlier one left out.
function $secretForms(piece) {
  const n = $byteLength(piece);
  const all = [
    $secretCut(piece),
    $secretHex(piece, n, false),
    $secretHex(piece, n, true),
    $secretBase64(piece, n, 0, false),
    $secretBase64(piece, n, 1, false),
    $secretBase64(piece, n, 2, false),
    $secretBase64(piece, n, 0, true),
    $secretBase64(piece, n, 1, true),
    $secretBase64(piece, n, 2, true),
    $secretJson(piece, n),
    $secretControl(piece, n),
    $secretUrl(piece, n, false),
    $secretUrl(piece, n, true),
  ];
  const out = $scrubList();
  for (let k = 0; k < all.length; k++) {
    const form = all[k];
    if ($byteLength(form) === 0) continue;
    let repeated = false;
    for (let j = 0; j < out.length; j++) if ($secretSame(out[j], form)) repeated = true;
    if (!repeated) out[out.length] = form;
  }
  return out;
}

// A form's bytes, given as a list of byte values, as a `Uint8Array`.
function $secretOf(list) {
  const out = new $Uint8ArrayCtor(list.length);
  for (let i = 0; i < list.length; i++) out[i] = list[i];
  return out;
}

function $secretCut(piece) {
  const n = $byteLength(piece);
  return $secretSlice(piece, 0, n < $secretPieceLimit ? n : $secretPieceLimit);
}

function $secretHexDigit(d, upper) {
  if (d < 10) return d + 48;
  return upper ? d + 55 : d + 87;
}

function $secretHex(piece, n, upper) {
  const out = $scrubList();
  for (let i = 0; i < n && out.length + 2 <= $secretPieceLimit; i++) {
    out[out.length] = $secretHexDigit(piece[i] >> 4, upper);
    out[out.length] = $secretHexDigit(piece[i] & 15, upper);
  }
  return $secretOf(out);
}

function $secretBase64Char(v, url) {
  if (v < 26) return v + 65;
  if (v < 52) return v + 71;
  if (v < 62) return v - 4;
  if (v === 62) return url ? 45 : 43;
  return url ? 95 : 47;
}

// The base64 characters only the piece's bits decide, at alignment
// `align` (native's `base64Form`).
function $secretBase64(piece, n, align, url) {
  const first = $MathTrunc((align * 8 + 5) / 6);
  const last = $MathTrunc(((align + n) * 8) / 6);
  const out = $scrubList();
  for (let k = first; k < last && out.length < $secretPieceLimit; k++) {
    const bit = k * 6 - align * 8;
    const i = bit >> 3;
    const shift = 10 - (bit & 7);
    const high = piece[i] * 256;
    const low = i + 1 < n ? piece[i + 1] : 0;
    out[out.length] = $secretBase64Char(((high | low) >> shift) & 63, url);
  }
  return $secretOf(out);
}

// As lib/json/writer.lsc escapes a string's bytes.
function $secretJson(piece, n) {
  const out = $scrubList();
  for (let i = 0; i < n; i++) {
    const b = piece[i];
    let short = 0;
    if (b === 34) short = 34;
    else if (b === 92) short = 92;
    else if (b === 8) short = 98;
    else if (b === 12) short = 102;
    else if (b === 10) short = 110;
    else if (b === 13) short = 114;
    else if (b === 9) short = 116;
    if (short !== 0) {
      if (out.length + 2 > $secretPieceLimit) break;
      out[out.length] = 92;
      out[out.length] = short;
    } else if (b < 32) {
      if (out.length + 6 > $secretPieceLimit) break;
      out[out.length] = 92;
      out[out.length] = 117;
      out[out.length] = 48;
      out[out.length] = 48;
      out[out.length] = $secretHexDigit(b >> 4, false);
      out[out.length] = $secretHexDigit(b & 15, false);
    } else {
      if (out.length >= $secretPieceLimit) break;
      out[out.length] = b;
    }
  }
  return $secretOf(out);
}

// As `main`'s error report escapes control bytes.
function $secretControl(piece, n) {
  const out = $scrubList();
  for (let i = 0; i < n; i++) {
    const b = piece[i];
    if (b === 9 || b === 10) {
      if (out.length + 2 > $secretPieceLimit) break;
      out[out.length] = 92;
      out[out.length] = b === 9 ? 116 : 110;
    } else if (b < 32 || b === 127) {
      if (out.length + 4 > $secretPieceLimit) break;
      out[out.length] = 92;
      out[out.length] = 120;
      out[out.length] = $secretHexDigit(b >> 4, false);
      out[out.length] = $secretHexDigit(b & 15, false);
    } else {
      if (out.length >= $secretPieceLimit) break;
      out[out.length] = b;
    }
  }
  return $secretOf(out);
}

function $secretUrl(piece, n, upper) {
  const out = $scrubList();
  for (let i = 0; i < n; i++) {
    const b = piece[i];
    const kept =
      (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b === 45 || b === 46 || b === 95 || b === 126;
    if (kept) {
      if (out.length >= $secretPieceLimit) break;
      out[out.length] = b;
    } else {
      if (out.length + 3 > $secretPieceLimit) break;
      out[out.length] = 37;
      out[out.length] = $secretHexDigit(b >> 4, upper);
      out[out.length] = $secretHexDigit(b & 15, upper);
    }
  }
  return $secretOf(out);
}

// ---------------------------------------------------------------------
// Scrub-on-write's scan, a port of native's
// runtime/scrub.lsc and runtime/secrets.lsc (tests/secret_scan.rs runs
// one corpus through both, and the canaries compare native and node).
// It follows PEM rule v2.1 with the cap's character end (a key's escaped
// level, `$scrubPemEscaped` to `$scrubCharEnd`), as lib/scrub and native's
// runtime/scrub.lsc do, merged here. For registered runs it follows the
// reference implementation (runs as pattern boundaries, the written text checked to a
// fixpoint: `$scrubPatterns`, `$scrubEnforce`), which native does not yet:
// native adds the one-space redacted view's matches (`viewCover`) and
// runs stream settlement, with its documented exceptions, as the design
// states at this head. Node, native and lib/scrub all
// implement PEM rule v2.1.
// 1. `$scrubOn`, the one switch, a constant, never an environment
//    variable. True, as native's `scrubOn` is: while it is
//    false no scan runs (the pattern table is still built at load), and
//    every write route hands its bytes on unchanged.
// 2. The registered set's automaton (`$scrubAutomaton`), one
//    Aho-Corasick automaton of the snapshot's needles, built when a value
//    registers (`$secretRegisterValue`), off the write path. One forward
//    pass, never moving back: a failure link takes the state at least one
//    level up and a byte at most one down, so a scan takes at most two
//    steps a byte, whatever the needles.
// 3. The fixed patterns (`$scrubFind`, through `$scrubPatterns`), a port
//    of lib/scrub's `find` (lib/scrub/scrub.lsc), with the same shapes,
//    order and overlap rules as native's port, PEM rule v2.1 included
//    (above); `$scrubPatterns` adds what the check of the written text
//    finds (above).
// 4. The redaction (`$scrubRedact`): each group of overlapping registered
//    runs and pattern matches becomes one mark, `(secret)` for a group
//    with a registered run, else `(secret: <kind>)` with its first
//    match's kind.
// The write routes, the line buffers and the releases are in
// jsgen-runtime-caps.js (a program build), and a library's standard
// error in jsgen-runtime-library.js. Every buffer here is a fresh
// `Uint8Array`, read by index, with no method of its prototype called.
// ---------------------------------------------------------------------

// The switch, on. Turning it off is this constant, `false`,
// and a release, as native's `scrubOn` (runtime/scrub.lsc); there is no
// environment variable or program-level switch.
function $scrubOn() {
  return true;
}

const $scrubInt32 = globalThis.Int32Array;

// The automaton of the current snapshot, or null while nothing is
// registered: built at most once a snapshot, by the registration that
// publishes it while the switch is on (`$secretRegisterValue`), so a write
// never builds one.
let $scrubAutoFor = null;
let $scrubAuto = null;
function $scrubSet() {
  const snapshot = $secretSnapshot;
  if (snapshot === null) return null;
  if ($scrubAutoFor !== snapshot) {
    $scrubAuto = $scrubAutomaton(snapshot.needles);
    $scrubAutoFor = snapshot;
  }
  return $scrubAuto;
}

// The automaton of `needles` (each a `Uint8Array`): each state's children
// by byte (`kids`, objects with no prototype), its failure link (`fail`),
// and the length of the longest needle that ends at it through its
// failure links (`out`), so a scan reads it with one load. The root keeps
// a dense table of its 256 next states (`root`); `longest` is the longest
// needle's length; `$scrubRunsPast` starts one less than that before
// `past` (native's snapshot word 96).
function $scrubAutomaton(needles) {
  let longest = 0;
  const kids = $scrubList();
  kids[0] = { __proto__: null };
  const own = $scrubList();
  own[0] = 0;
  for (let k = 0; k < needles.length; k++) {
    const needle = needles[k];
    const n = $byteLength(needle);
    if (n > longest) longest = n;
    let s = 0;
    for (let i = 0; i < n; i++) {
      const b = needle[i];
      let t = kids[s][b];
      if (t === undefined) {
        t = kids.length;
        kids[t] = { __proto__: null };
        own[t] = 0;
        kids[s][b] = t;
      }
      s = t;
    }
    if (n > own[s]) own[s] = n;
  }
  const count = kids.length;
  const fail = new $scrubInt32(count);
  const out = new $scrubInt32(count);
  const root = new $scrubInt32(256);
  const queue = new $scrubInt32(count);
  let head = 0;
  let tail = 0;
  for (let b = 0; b < 256; b++) {
    const c = kids[0][b];
    if (c === undefined) continue;
    root[b] = c;
    fail[c] = 0;
    out[c] = own[c];
    queue[tail++] = c;
  }
  while (head < tail) {
    const s = queue[head++];
    const children = kids[s];
    for (let b = 0; b < 256; b++) {
      const c = children[b];
      if (c === undefined) continue;
      let f = fail[s];
      let link = 0;
      while (true) {
        const t = f === 0 ? root[b] : kids[f][b];
        if (t !== undefined && t !== 0) {
          link = t;
          break;
        }
        if (f === 0) break;
        f = fail[f];
      }
      fail[c] = link;
      out[c] = own[c] > out[link] ? own[c] : out[link];
      queue[tail++] = c;
    }
  }
  return { __proto__: null, kids, fail, out, root, longest };
}

// The state after `s` on byte `b`, failure links followed.
function $scrubStep(a, s, b) {
  while (true) {
    if (s === 0) return a.root[b];
    const t = a.kids[s][b];
    if (t !== undefined) return t;
    s = a.fail[s];
  }
}

// The scan of the set: the runs of bytes that some needle
// covers, as pairs (start, end) in a flat list, in order, each the union
// of the needle matches that overlap or touch it. One forward pass: at
// each byte the longest needle that ends there, merged into the runs so
// far.
function $scrubRuns(a, d, n) {
  return $scrubRunsFrom(a, d, n, 0);
}

// `$scrubRuns` of the first `n` bytes of `d` from the first byte at which
// a needle that ends past `past` can start: `past` less one less than the
// longest needle, or 0 (native's `scanPast`). Every run that ends past
// `past` is the whole text's run there, with the same end; a run that
// ends by `past` may be shorter or missing. Offsets are from `d`'s start.
function $scrubRunsPast(a, d, n, past) {
  let from = 0;
  if (a !== null && a.longest > 0 && past >= a.longest) from = past - a.longest + 1;
  if (from > n) from = n;
  return $scrubRunsFrom(a, d, n, from);
}

function $scrubRunsFrom(a, d, n, from) {
  const runs = $scrubList();
  if (a === null) return runs;
  let s = 0;
  for (let i = from; i < n; i++) {
    s = $scrubStep(a, s, d[i]);
    const len = a.out[s];
    if (len === 0) continue;
    let start = i + 1 - len;
    while (runs.length > 0 && runs[runs.length - 1] >= start) {
      const at = runs[runs.length - 2];
      if (at < start) start = at;
      runs.length -= 2;
    }
    runs[runs.length] = start;
    runs[runs.length] = i + 1;
  }
  return runs;
}

// The bytes of an ASCII text, as a list of numbers.
function $scrubAscii(text) {
  const out = $scrubList();
  for (let i = 0; i < text.length; i++) out[i] = $apply($charCodeAtFn, text, [i]);
  return out;
}

// One fixed shape of lib/scrub's `patterns()`: its kind, its prefixes,
// its alphabet (1 token, 2 alnum, 3 upper alnum, 4 slack, 5 bearer), its
// minimum body and its exact body (0 for none). Every shape has the
// boundary rule. tests/secret_scan.rs reads these lines and holds them
// equal to lib/scrub's list.
function $scrubShape(kind, prefixes, alphabet, min, exact) {
  const bytes = $scrubList();
  const firsts = $scrubList();
  for (let i = 0; i < prefixes.length; i++) {
    bytes[i] = $scrubAscii(prefixes[i]);
    firsts[i] = bytes[i][0];
  }
  return $ObjectFreeze({ __proto__: null, kind, prefixes: bytes, firsts, alphabet, min, exact });
}

const $scrubShapes = [
  $scrubShape("anthropic-key", ["sk-ant-"], 1, 20, 0),
  $scrubShape("openai-key", ["sk-proj-", "sk-"], 1, 32, 0),
  $scrubShape("github-token", ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], 2, 30, 0),
  $scrubShape("github-token", ["github_pat_"], 1, 30, 0),
  $scrubShape("gitlab-token", ["glpat-"], 1, 20, 0),
  $scrubShape("slack-token", ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-", "xoxe-", "xapp-"], 4, 10, 0),
  $scrubShape("aws-access-key", ["AKIA", "ASIA"], 3, 16, 16),
  $scrubShape("1password-token", ["ops_"], 1, 40, 0),
  $scrubShape("secret-key", ["secret_key_"], 2, 20, 0),
];

// lib/scrub's JSON field names, in lower case with `_` and `-` left out,
// and the kind each names. tests/secret_scan.rs reads these lines too.
const $scrubJsonTokens = ["accesstoken", "refreshtoken", "idtoken", "sessiontoken"];
const $scrubJsonAccounts = ["accountnumber", "accountnum", "accountno", "acctnumber", "acctnum", "acctno"];
const $scrubJsonRoutings = ["routingnumber", "routingnum", "routingno"];
const $scrubJsonNames = (() => {
  const out = $scrubList();
  const lists = [$scrubJsonTokens, $scrubJsonAccounts, $scrubJsonRoutings];
  const kinds = ["json-token", "bank-account", "routing-number"];
  for (let l = 0; l < 3; l++) {
    for (let i = 0; i < lists[l].length; i++) out[out.length] = [$scrubAscii(lists[l][i]), kinds[l]];
  }
  return out;
})();

// For each byte value, whether a match can start with it.
const $scrubStarts = (() => {
  const table = new $Uint8ArrayCtor(256);
  const firsts = [98, 66, 45, 34, 92, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57];
  for (let i = 0; i < firsts.length; i++) table[firsts[i]] = 1;
  for (let s = 0; s < $scrubShapes.length; s++) {
    const f = $scrubShapes[s].firsts;
    for (let i = 0; i < f.length; i++) table[f[i]] = 1;
  }
  return table;
})();

const $scrubBearer = $scrubAscii("bearer");
const $scrubBegin = $scrubAscii("-----BEGIN ");
const $scrubEnd = $scrubAscii("-----END ");
const $scrubHeads = [$scrubAscii("PRIVATE KEY-----"), $scrubAscii("PRIVATE KEY BLOCK-----")];
const $scrubClipMark = $scrubAscii("[clip-do:redacted]");
const $scrubPlainMark = $scrubAscii("(secret)");
const $scrubKindOpen = $scrubAscii("(secret: ");
// The most spaces or tabs after `bearer` (lib/scrub's `bearer_gap_limit`):
// 64 KiB.
const $scrubBearerGapLimit = 65536;

// Byte `i` of the first `n` of `d`, or -1 outside them.
function $scrubByte(d, n, i) {
  return i >= 0 && i < n ? d[i] : -1;
}

function $scrubInAlphabet(a, b) {
  const upper = b >= 65 && b <= 90;
  const lower = b >= 97 && b <= 122;
  const digit = b >= 48 && b <= 57;
  if (a === 1) return upper || lower || digit || b === 95 || b === 45;
  if (a === 2) return upper || lower || digit;
  if (a === 3) return upper || digit;
  if (a === 4) return upper || lower || digit || b === 45;
  return upper || lower || digit || b === 46 || b === 95 || b === 126 || b === 43 || b === 47 || b === 61 || b === 45;
}

function $scrubIsDigit(b) {
  return b >= 48 && b <= 57;
}

function $scrubIsHex(b) {
  return $scrubIsDigit(b) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70);
}

function $scrubLowered(b) {
  return b >= 65 && b <= 90 ? b + 32 : b;
}

function $scrubHasAt(d, n, at, p) {
  for (let k = 0; k < p.length; k++) if ($scrubByte(d, n, at + k) !== p[k]) return false;
  return true;
}

function $scrubHasAtFolded(d, n, at, p) {
  for (let k = 0; k < p.length; k++) {
    const t = $scrubByte(d, n, at + k);
    if (t < 0 || p[k] !== $scrubLowered(t)) return false;
  }
  return true;
}

// lib/scrub's `startsToken`.
function $scrubStartsToken(d, n, at) {
  if (at <= 0) return true;
  const before = $scrubByte(d, n, at - 1);
  if (before < 0) return true;
  if (!$scrubInAlphabet(1, before)) return true;
  if (at >= 2) {
    const slash = $scrubByte(d, n, at - 2);
    if (slash === 92 && (before === 110 || before === 116 || before === 114)) return true;
  }
  if (at >= 3) {
    const pct = $scrubByte(d, n, at - 3);
    const hi = $scrubByte(d, n, at - 2);
    if (pct === 37 && $scrubIsHex(hi) && $scrubIsHex(before)) return true;
  }
  return false;
}

// lib/scrub's `opensKey` (native's `opensKey`): whether a private key's
// BEGIN line, as `$scrubMatchPem` reads it, starts at `at`. A token body
// stops there; any other run of dashes is the token's.
function $scrubOpensKey(d, n, at) {
  if ($scrubByte(d, n, at) !== 45) return false;
  return $scrubPemHeaded(d, n, at) >= 0;
}

// lib/scrub's `pemHeaded`: the end of a private key's BEGIN line at `at`,
// after `PRIVATE KEY-----` or `PRIVATE KEY BLOCK-----` within 64 bytes of
// `-----BEGIN ` and before a newline, or -1.
function $scrubPemHeaded(d, n, at) {
  if (!$scrubHasAt(d, n, at, $scrubBegin)) return -1;
  let i = at + $scrubBegin.length;
  const headLimit = i + 64;
  while (i < headLimit) {
    const b = $scrubByte(d, n, i);
    if (b < 0 || b === 10) return -1;
    for (let h = 0; h < $scrubHeads.length; h++) {
      if ($scrubHasAt(d, n, i, $scrubHeads[h])) return i + $scrubHeads[h].length;
    }
    i++;
  }
  return -1;
}

// Whether five dashes, as close an armour line, are at `at`.
function $scrubDashesAt(d, n, at) {
  if (at < 0 || at + 5 > n) return false;
  for (let k = 0; k < 5; k++) if (d[at + k] !== 45) return false;
  return true;
}

// lib/scrub's `matchShape`: the end of `s`'s match at `at`, or -1.
function $scrubMatchShape(d, n, at, s, free) {
  if (!free) return -1;
  for (let p = 0; p < s.prefixes.length; p++) {
    const pb = s.prefixes[p];
    if (!$scrubHasAt(d, n, at, pb)) continue;
    let end = at + pb.length;
    let count = 0;
    while (s.exact === 0 || count < s.exact) {
      const b = $scrubByte(d, n, end);
      if (b < 0 || !$scrubInAlphabet(s.alphabet, b)) break;
      if ($scrubOpensKey(d, n, end)) break;
      end++;
      count++;
    }
    if (s.exact > 0) {
      if (count < s.exact) return -1;
      const next = $scrubByte(d, n, end);
      if (next >= 0 && $scrubInAlphabet(s.alphabet, next)) return -1;
      return end;
    }
    if (count >= s.min) return end;
  }
  return -1;
}

// lib/scrub's `matchBearer`.
function $scrubMatchBearer(d, n, at, free) {
  if (!free) return -1;
  if (!$scrubHasAtFolded(d, n, at, $scrubBearer)) return -1;
  let i = at + 6;
  let gap = 0;
  while (true) {
    const b = $scrubByte(d, n, i);
    if (b < 0) return -1;
    if (b !== 32 && b !== 9) break;
    i++;
    gap++;
    if (gap > $scrubBearerGapLimit) return -1;
  }
  if (gap === 0) return -1;
  let count = 0;
  while (true) {
    const b = $scrubByte(d, n, i);
    if (b < 0 || !$scrubInAlphabet(5, b)) break;
    if ($scrubOpensKey(d, n, i)) break;
    i++;
    count++;
  }
  if (count < 30) return -1;
  return i;
}

// The END test of PEM rule v2 (native's `matchPem` plus the line rule):
// whether the key's own whole END line starts at `i`, at a line's start
// and ending the line: `-----END `, the BEGIN line's `labelN`-byte label
// at `labelFrom` byte for byte, and its five closing dashes. Any other END
// text is the key's body.
function $scrubClosesPem(d, n, i, labelFrom, labelN, escaped) {
  // At a line's start at the key's level (PEM rule v2.1, lib/scrub's
  // `pemLineStarts`): an END inside a header line, after other bytes or at
  // the other level is body.
  if (!$scrubPemLineStarts(d, n, i, escaped)) return false;
  if (!$scrubHasAt(d, n, i, $scrubEnd)) return false;
  const from = i + $scrubEnd.length;
  for (let k = 0; k < labelN; k++) if ($scrubByte(d, n, from + k) !== d[labelFrom + k]) return false;
  if (!$scrubDashesAt(d, n, from + labelN)) return false;
  // And the line ends with its dashes, at the key's level.
  return $scrubPemLineEnds(d, n, from + labelN + 5, escaped);
}

// lib/scrub's `pemEscaped` (PEM rule v2.1; this and the
// three helpers below follow it, as native's do): whether the BEGIN line whose head ends at
// `headed` ends with the two bytes `\n` or `\r`, as in a JSON string; else (a raw
// line end, the text's end, a lone `\`) the key is at the raw level.
function $scrubPemEscaped(d, n, headed) {
  if ($scrubByte(d, n, headed) !== 92) return false;
  const next = $scrubByte(d, n, headed + 1);
  return next === 110 || next === 114;
}

// lib/scrub's `pemLineStarts`: the raw level at the text's start or after
// a raw LF; the escaped level right after a two-byte `\n` or `\r` escape
// whose `\` is not itself escaped (an odd run of `\` before the letter).
function $scrubPemLineStarts(d, n, at, escaped) {
  if (!escaped) return at === 0 || $scrubByte(d, n, at - 1) === 10;
  if (at < 2) return false;
  const letter = $scrubByte(d, n, at - 1);
  if (letter !== 110 && letter !== 114) return false;
  let count = 0;
  let j = at - 2;
  while (j >= 0 && $scrubByte(d, n, j) === 92) {
    count++;
    j--;
  }
  return (count & 1) === 1;
}

// lib/scrub's `pemLineEnds`: raw, a raw LF, a CR or the text's end;
// escaped, a two-byte `\n` or `\r` escape, a `"`, or the text's end. A
// lone `\` that ends the text is none, so the key runs on and a stream
// holds it.
function $scrubPemLineEnds(d, n, at, escaped) {
  const after = $scrubByte(d, n, at);
  if (!escaped) return after < 0 || after === 10 || after === 13;
  if (after < 0 || after === 34) return true;
  if (after !== 92) return false;
  const next = $scrubByte(d, n, at + 1);
  return next === 110 || next === 114;
}

// lib/scrub's `charEnd`: `at`, or past it to the end of the UTF-8
// character `at` falls inside, at most 3 continuation bytes more. The
// whole-text helper extends the cap over continuation bytes present in its
// input; the runtime's buffer boundary still needs separate handling
// (jsgen-runtime-caps.js, `$scrubKeyOwes` and `$scrubTakeOwed`).
function $scrubCharEnd(d, n, at) {
  let i = at;
  for (let k = 0; k < 3; k++) {
    const b = $scrubByte(d, n, i);
    if (b < 0 || (b & 192) !== 128) return i;
    i++;
  }
  return i;
}

// Native's `sameLabel`: whether the keys whose BEGIN
// lines are at `a` and `b` have one label, their BEGIN lines the same
// bytes.
function $scrubSameLabel(d, n, a, b) {
  const ea = $scrubPemHeaded(d, n, a);
  const eb = $scrubPemHeaded(d, n, b);
  if (ea < 0 || eb < 0) return false;
  // The level is part of the label (rule v2.1): a raw key and an escaped
  // key with the same label text are different keys.
  if ($scrubPemEscaped(d, n, ea) !== $scrubPemEscaped(d, n, eb)) return false;
  const len = ea - a;
  if (eb - b !== len) return false;
  for (let k = 0; k < len; k++) if (d[a + k] !== d[b + k]) return false;
  return true;
}

// lib/scrub's `matchPem` with PEM rule v2's END test and label-aware
// clear offset, and rule v2.1's level and the cap's character end,
// as native's here: the end of a
// key at `at`, or -1; the offset before which no END line starts, for a
// key that ran to the limit, goes to `$scrubPemClear` (else -1).
let $scrubPemClear = -1;
function $scrubMatchPem(d, n, at, clearTo, clearFrom) {
  $scrubPemClear = -1;
  const headed = $scrubPemHeaded(d, n, at);
  if (headed < 0) return -1;
  // The BEGIN line's label, up to its closing dashes.
  const labelFrom = at + $scrubBegin.length;
  const labelN = headed - 5 - labelFrom;
  const limit = at + 8192;
  // The key's level, which its BEGIN line's ending sets (rule v2.1).
  const escaped = $scrubPemEscaped(d, n, headed);
  let i = headed;
  // A key's clear offset holds only for an inner key of its label (runtime/scrub.lsc's
  // `matchPem`).
  if (clearTo > i && clearFrom >= 0 && $scrubSameLabel(d, n, clearFrom, at)) i = clearTo;
  while (i < limit) {
    if ($scrubByte(d, n, i) < 0) return i;
    if ($scrubClosesPem(d, n, i, labelFrom, labelN, escaped)) {
      const closed = i + $scrubEnd.length + labelN + 5;
      // Never past the cap. The whole-text helper extends the cap over
      // continuation bytes present in its input; the runtime's buffer
      // boundary still needs separate handling (`$scrubKeyOwes`).
      return closed < limit ? closed : $scrubCharEnd(d, n, limit);
    }
    i++;
  }
  $scrubPemClear = limit;
  return $scrubCharEnd(d, n, limit);
}

function $scrubJsonKind(d, n, from, to) {
  for (let k = 0; k < $scrubJsonNames.length; k++) {
    const want = $scrubJsonNames[k][0];
    let w = 0;
    let ok = true;
    for (let i = from; i < to && ok; i++) {
      const b = $scrubByte(d, n, i);
      if (b < 0) ok = false;
      else if (b !== 95 && b !== 45) {
        if (w >= want.length || $scrubLowered(b) !== want[w]) ok = false;
        w++;
      }
    }
    if (ok && w === want.length) return $scrubJsonNames[k][1];
  }
  return null;
}

function $scrubQuoteAt(d, n, at) {
  const b = $scrubByte(d, n, at);
  if (b === 34) return 1;
  if (b === 92 && $scrubByte(d, n, at + 1) === 34) return 2;
  return 0;
}

function $scrubSkipJsonSpace(d, n, at, escaped) {
  let i = at;
  const limit = at + 64;
  while (i < limit) {
    const b = $scrubByte(d, n, i);
    if (b < 0) return i;
    if (b === 32 || b === 9 || b === 10 || b === 13) i++;
    else if (escaped && b === 92) {
      const next = $scrubByte(d, n, i + 1);
      if (next < 0) return i;
      if (next !== 110 && next !== 114 && next !== 116) return i;
      i += 2;
    } else return i;
  }
  return i;
}

// lib/scrub's `jsonStringEnd`: false for no string at `at`, else true,
// with its end, its character count and whether a quote closed it in
// `$scrubStr`. The end of the text or a raw control byte cuts a string
// off, even right after a `\`, and so, in an escaped string, does a bare
// `"`, the outer string's end.
const $scrubStr = { __proto__: null, end: 0, chars: 0, closed: false };
function $scrubStringEnd(d, n, at, q) {
  if ($scrubQuoteAt(d, n, at) !== q) return false;
  let i = at + q;
  let chars = 0;
  let inner = false;
  const done = (end, count, closed) => {
    $scrubStr.end = end;
    $scrubStr.chars = count;
    $scrubStr.closed = closed;
    return true;
  };
  while (i < n) {
    const b = d[i];
    if (b < 32) return done(i, chars, false);
    if (q === 2) {
      if (b === 92) {
        const next = $scrubByte(d, n, i + 1);
        if (next < 0) return done(n, chars + 1, false);
        // A raw control byte cuts the string even after a `\`: valid JSON
        // never holds one, and a stream's line ends at a raw newline.
        if (next < 32) return done(i + 1, chars + 1, false);
        if (next === 34 && !inner) return done(i, chars, true);
        inner = next === 92 && !inner;
        i += 2;
      } else if (b === 34) {
        return done(i, chars, false);
      } else {
        inner = false;
        i++;
      }
    } else if (b === 34) {
      return done(i, chars, true);
    } else if (b === 92) {
      const next = $scrubByte(d, n, i + 1);
      if (next < 0) return done(n, chars + 1, false);
      if (next < 32) return done(i + 1, chars + 1, false);
      i += 2;
    } else {
      i++;
    }
    chars++;
  }
  return done(n, chars, false);
}

// The match found by the last call that gave a kind: its start and end.
let $scrubFoundStart = 0;
let $scrubFoundEnd = 0;

// lib/scrub's `matchJsonField`: the kind, with the match in
// `$scrubFoundStart` and `$scrubFoundEnd`, or null.
function $scrubMatchJson(d, n, at) {
  const q = $scrubQuoteAt(d, n, at);
  if (q === 0) return null;
  const escaped = q === 2;
  const nameStart = at + q;
  let i = nameStart;
  let count = 0;
  while (true) {
    if ($scrubQuoteAt(d, n, i) === q) break;
    const b = $scrubByte(d, n, i);
    if (b < 0) return null;
    const letter = (b >= 65 && b <= 90) || (b >= 97 && b <= 122);
    if (!letter && b !== 95 && b !== 45) return null;
    i++;
    count++;
    if (count > 40) return null;
  }
  const kind = $scrubJsonKind(d, n, nameStart, i);
  if (kind === null) return null;
  i = $scrubSkipJsonSpace(d, n, i + q, escaped);
  if ($scrubByte(d, n, i) !== 58) return null;
  i = $scrubSkipJsonSpace(d, n, i + 1, escaped);
  if (kind === "json-token") {
    if ($scrubQuoteAt(d, n, i) !== q) return null;
    const start = i + q;
    if (!$scrubStringEnd(d, n, i, q)) return null;
    // `$scrubHoldsMatch` scans again, so the string's facts are taken now.
    const end = $scrubStr.end;
    const chars = $scrubStr.chars;
    const closed = $scrubStr.closed;
    if (chars === 0) return null;
    if ($scrubIsMark(d, n, start, end)) return null;
    // Too short for a token, unless a match starts inside it: then the
    // whole value is covered, so the scrubbed value is a whole mark and a
    // second scrub leaves it (lib/scrub's `holdsMatch`).
    if (closed && chars < 20 && !$scrubHoldsMatch(d, n, start, end)) return null;
    $scrubFoundStart = start;
    $scrubFoundEnd = end;
    return kind;
  }
  const vq = $scrubQuoteAt(d, n, i);
  if (vq !== 0 && vq !== q) return null;
  const start = i + vq;
  let j = start;
  let digits = 0;
  while ($scrubIsDigit($scrubByte(d, n, j))) {
    j++;
    digits++;
  }
  if (digits === 0) return null;
  const next = $scrubByte(d, n, j);
  // A control byte cuts a quoted value off, and so, in escaped JSON, does
  // the outer string's bare `"`.
  const cut = next >= 0 ? vq !== 0 && (next < 32 || (vq === 2 && next === 34)) : true;
  if (!cut) {
    if (vq !== 0) {
      if ($scrubQuoteAt(d, n, j) !== vq) return null;
    } else if ($scrubInAlphabet(1, next)) {
      return null;
    }
    const ok = kind === "routing-number" ? digits === 9 : digits >= 6 && digits <= 17;
    if (!ok) return null;
  }
  $scrubFoundStart = start;
  $scrubFoundEnd = j;
  return kind;
}

// lib/scrub's `holdsMatch`, as native's: whether a match starts in bytes
// `from` to `to`, as the scan would find it there, or a JSON field that
// names a secret opens there. The search starts no JSON field itself, so
// it never starts another such search: a nested field is seen by its
// opener alone (`$scrubOpensField`), read within the value.
function $scrubHoldsMatch(d, n, from, to) {
  for (let j = from; j < to; j++) {
    const b = d[j];
    if ($scrubStarts[b] === 0) continue;
    if (b === 34 || b === 92) {
      const q = $scrubQuoteAt(d, n, j);
      if (q > 0 && $scrubOpensField(d, n, j, q, to)) return true;
    } else if ($scrubMatchAt(d, n, j, false) !== null) {
      return true;
    }
  }
  return false;
}

// lib/scrub's `opensField`: whether a JSON field whose name says its value
// is a secret opens at `at` with a quote `q` bytes wide, read no further
// than `to`: the quote, a name `$scrubJsonKind` knows, the same quote,
// white space as `$scrubSkipJsonSpace` reads it, and a colon.
function $scrubOpensField(d, n, at, q, to) {
  const nameStart = at + q;
  let i = nameStart;
  while (i < to && $scrubQuoteAt(d, n, i) !== q) {
    const b = d[i];
    const letter = (b >= 65 && b <= 90) || (b >= 97 && b <= 122);
    if (!letter && b !== 95 && b !== 45) return false;
    i++;
  }
  if ($scrubJsonKind(d, n, nameStart, i) === null) return false;
  i += q;
  while (i < to) {
    const b = d[i];
    if (b === 32 || b === 9 || b === 10 || b === 13) i++;
    else if (b === 92 && i + 1 < to) {
      const next = d[i + 1];
      if (next !== 110 && next !== 114 && next !== 116) return false;
      i += 2;
    } else break;
  }
  return i < to && d[i] === 58;
}

// lib/scrub's `isMark`: whether bytes `from` to `to` are a whole mark,
// `(secret)`, `[clip-do:redacted]`, or `(secret: <kind>)` with a kind of
// lower-case letters, digits and `-`. A value that only starts like one
// is a token.
function $scrubIsMark(d, n, from, to) {
  const count = to - from;
  if (count === 8 && $scrubHasAt(d, n, from, $scrubPlainMark)) return true;
  if (count === 18 && $scrubHasAt(d, n, from, $scrubClipMark)) return true;
  if (count <= 10 || !$scrubHasAt(d, n, from, $scrubKindOpen)) return false;
  const last = to - 1;
  if ($scrubByte(d, n, last) !== 41) return false;
  for (let i = from + 9; i < last; i++) {
    const b = $scrubByte(d, n, i);
    if (!((b >= 97 && b <= 122) || $scrubIsDigit(b) || b === 45)) return false;
  }
  return true;
}

// Native's stream rule for a JSON field (runtime/scrub.lsc:
// `matchJson` with `stream`, :2081, and its `ranOutField`,
// :2167): the start of the first JSON field, from `from` on in the first
// `n` bytes of `d`, that runs out of text before it can decide (its name,
// its colon, its quote or its value still to come), or -1. As native's
// stream scan (`scanPatterns`, :2506-2558) it tries each start byte from
// `from` with no window, and skips the bytes a match in `spans` (triples,
// in order of their starts) covers, where native's scan goes on after the
// match. Its reads are bounded as native's are: a name within 40 bytes,
// each run of white space within 64 (`jsonNameLimit`, :1686;
// `jsonSpaceLimit`, :1689). A line ending with a sensitive field's name,
// before its `:` or after it, is held from there,
// so the rest of the field on the next line is scanned with its name.
// Node's one caller, a release that is not final, ends its text at an LF
// or CR, so a line that ends with the value's opening quote is not held:
// `$scrubStringEnd` stops at the line end, and a value can't cross it.
function $scrubPendingJsonField(d, n, spans, from) {
  let p = 0;
  let covered = from;
  for (let at = from; at < n; at++) {
    while (p < spans.length && spans[p] <= at) {
      if (spans[p + 1] > covered) covered = spans[p + 1];
      p += 3;
    }
    if (at < covered) continue;
    const b = d[at];
    if ((b === 34 || b === 92) && $scrubJsonRunsOut(d, n, at)) return at;
  }
  return -1;
}

// lib/scrub's `endsAt`: whether the text ends at `at`, or holds only a `\`
// there, which a `"` after it would make a quote.
function $scrubEndsAt(d, n, at) {
  if (at >= n) return true;
  return at + 1 >= n && d[at] === 92;
}

// Whether the JSON field at `at` runs out of the first `n` bytes of `d`
// before it decides, as native's `matchJson` reads it in a stream.
function $scrubJsonRunsOut(d, n, at) {
  const q = $scrubQuoteAt(d, n, at);
  if (q === 0) return $scrubEndsAt(d, n, at);
  const escaped = q === 2;
  let i = at + q;
  const nameStart = i;
  let count = 0;
  while (true) {
    if ($scrubQuoteAt(d, n, i) === q) break;
    if ($scrubEndsAt(d, n, i)) return true;
    const b = d[i];
    const letter = (b >= 65 && b <= 90) || (b >= 97 && b <= 122);
    if (!letter && b !== 95 && b !== 45) return false;
    i++;
    count++;
    if (count > 40) return false;
  }
  const kind = $scrubJsonKind(d, n, nameStart, i);
  if (kind === null) return false;
  i = $scrubSkipJsonSpace(d, n, i + q, escaped);
  if ($scrubEndsAt(d, n, i)) return true;
  if ($scrubByte(d, n, i) !== 58) return false;
  i = $scrubSkipJsonSpace(d, n, i + 1, escaped);
  if ($scrubEndsAt(d, n, i)) return true;
  if (kind === "json-token") {
    if ($scrubQuoteAt(d, n, i) !== q) return false;
    const start = i + q;
    if (!$scrubStringEnd(d, n, i, q)) return false;
    const cutAtEnd = !$scrubStr.closed && $scrubStr.end >= n;
    const chars = $scrubStr.chars;
    return cutAtEnd && (chars === 0 || $scrubIsMark(d, n, start, $scrubStr.end));
  }
  const vq = $scrubQuoteAt(d, n, i);
  if (vq !== 0 && vq !== q) return false;
  let j = i + vq;
  let digits = 0;
  while (j < n && $scrubIsDigit(d[j])) {
    j++;
    digits++;
  }
  if (digits === 0) return j >= n;
  if (j < n) {
    const after = d[j];
    const cut = vq !== 0 && (after < 32 || (vq === 2 && after === 34));
    if (!cut && vq === 2 && $scrubQuoteAt(d, n, j) !== vq && $scrubEndsAt(d, n, j)) return true;
  }
  return false;
}

const $scrubDigits = new $scrubInt32(19);
const $scrubDigitEnds = new $scrubInt32(19);

// lib/scrub's `matchCard`.
function $scrubMatchCard(d, n, at, free) {
  if (at > 0 && !free) {
    const before = $scrubByte(d, n, at - 1);
    if ($scrubIsDigit(before)) return -1;
    if (before === 46 && at >= 2 && $scrubIsDigit($scrubByte(d, n, at - 2))) return -1;
  }
  let seen = 0;
  let k = at;
  while (seen < 13) {
    const b = $scrubByte(d, n, k);
    if (b < 0) break;
    if ($scrubIsDigit(b)) seen++;
    else if (b !== 32 && b !== 45) break;
    k++;
  }
  if (seen < 13) return -1;
  let count = 0;
  let i = at;
  let sep = 0;
  let group = 0;
  while (count < 19) {
    const b = $scrubByte(d, n, i);
    if (b < 0) break;
    if ($scrubIsDigit(b)) {
      // A group holds at most 4 digits once a separator was seen.
      if (sep !== 0 && group >= 4) break;
      $scrubDigits[count] = b - 48;
      group++;
      i++;
      $scrubDigitEnds[count] = i;
      count++;
    } else if ((b === 32 || b === 45) && group === 4 && (sep === 0 || sep === b)) {
      const next = $scrubByte(d, n, i + 1);
      if (!$scrubIsDigit(next)) break;
      if (sep === 0 && count !== 4) break;
      sep = b;
      group = 0;
      i++;
    } else break;
  }
  for (let len = count; len >= 13; len--) {
    const end = $scrubDigitEnds[len - 1];
    const shaped = sep === 0 ? len === count : len % 4 === 0 || len === count;
    const touching = $scrubIsDigit($scrubByte(d, n, end));
    if (shaped && !touching && $scrubKnownIssuer() && $scrubLuhn(len)) {
      if (sep === 0 && $scrubInDigest(d, n, at, end, free)) return -1;
      return end;
    }
  }
  return -1;
}

// lib/scrub's `digest_hex` and `inDigest`: whether the run-together digits
// from `at` to `end` sit inside a hex word of 32 or more characters, as a
// git sha's, a sha256's or a po message id's do. The bytes before `at`
// count only when no match ended there (`free`); a word whose start, seen
// within `digest_scan` (32) bytes back, follows a letter or `_`, or one
// that starts where a match ended (`free`), needs `digest_glued_hex` (40). The text's end ends the word. On the write
// routes that is the end of a released held line (a line's end, the 8 KiB
// cut, or another release: a read of standard input or a secret, a child's
// start, a flush, a Stream's close, a signal, `main`'s end), as node holds
// a partial line across writes; through `$scrubWhole` and a library's text
// (the fatal line, a library's console line) it is the end of that whole
// text.
const $scrubDigestHex = 32;
const $scrubDigestGluedHex = 40;
const $scrubDigestScan = 32;

function $scrubInDigest(d, n, at, end, free) {
  let size = end - at;
  // A card that starts where a match ends (`free`) needs $scrubDigestGluedHex.
  let need = free ? $scrubDigestGluedHex : $scrubDigestHex;
  if (!free) {
    for (let b = at, back = 0; b > 0 && back < $scrubDigestScan; b--, back++) {
      const c = $scrubByte(d, n, b - 1);
      if (!$scrubIsHex(c)) {
        if ((c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95) need = $scrubDigestGluedHex;
        break;
      }
      size++;
    }
  }
  for (let f = end; size < need && $scrubIsHex($scrubByte(d, n, f)); f++) size++;
  return size >= need;
}

function $scrubKnownIssuer() {
  const a = $scrubDigits[0];
  const two = a * 10 + $scrubDigits[1];
  const three = two * 10 + $scrubDigits[2];
  const four = three * 10 + $scrubDigits[3];
  if (a === 4) return true;
  if (two >= 51 && two <= 55) return true;
  if (four >= 2221 && four <= 2720) return true;
  if (two === 34 || two === 37) return true;
  if (four === 6011 || two === 65 || (three >= 644 && three <= 649)) return true;
  if (four >= 3528 && four <= 3589) return true;
  if ((three >= 300 && three <= 305) || two === 36 || two === 38 || two === 39) return true;
  if (two === 62) return true;
  return false;
}

function $scrubLuhn(len) {
  let sum = 0;
  let double = false;
  for (let k = len - 1; k >= 0; k--) {
    let x = $scrubDigits[k];
    if (double) {
      x *= 2;
      if (x > 9) x -= 9;
    }
    sum += x;
    double = !double;
  }
  return sum % 10 === 0;
}

// lib/scrub's `matchAt`: the kind of the match that starts at `at`, with
// its end in `$scrubFoundEnd`, or null.
function $scrubMatchAt(d, n, at, afterMatch) {
  const first = d[at];
  let freeKnown = false;
  let free = false;
  let bestEnd = -1;
  let bestKind = null;
  for (let k = 0; k < $scrubShapes.length; k++) {
    const s = $scrubShapes[k];
    let starts = false;
    for (let f = 0; f < s.firsts.length; f++) if (s.firsts[f] === first) starts = true;
    if (!starts) continue;
    if (!freeKnown) {
      free = afterMatch || $scrubStartsToken(d, n, at);
      freeKnown = true;
    }
    const end = $scrubMatchShape(d, n, at, s, free);
    if (end > at && end > bestEnd) {
      bestEnd = end;
      bestKind = s.kind;
    }
  }
  $scrubFoundStart = at;
  if (bestKind !== null) {
    $scrubFoundEnd = bestEnd;
    return bestKind;
  }
  if (first === 98 || first === 66) {
    const end = $scrubMatchBearer(d, n, at, afterMatch || $scrubStartsToken(d, n, at));
    if (end > at) {
      $scrubFoundEnd = end;
      return "bearer-token";
    }
  }
  if (first === 45) {
    const end = $scrubMatchPem(d, n, at, -1, -1);
    if (end > at) {
      $scrubFoundEnd = end;
      return "private-key";
    }
  }
  if (first === 34 || first === 92) {
    const kind = $scrubMatchJson(d, n, at);
    if (kind !== null) return kind;
    $scrubFoundStart = at;
  }
  if (first >= 48 && first <= 57) {
    const end = $scrubMatchCard(d, n, at, afterMatch);
    if (end > at) {
      $scrubFoundEnd = end;
      return "card";
    }
  }
  return null;
}

// lib/scrub's `reaching`, with PEM rule v2's label-aware completed-key
// skip, as native's here (the level part of the label, rule v2.1):
// the kind of the longest match that starts inside `[from, to)` and ends
// after `to`, with its span in `$scrubFoundStart` and `$scrubFoundEnd`, or
// null. `tried` holds how far each shape, the bearer token and the PEM key
// have been tried, then a key that ran to the limit's start and clear
// offset, then the start of the last completed key.
function $scrubReaching(d, n, from, to, tried) {
  let bestEnd = -1;
  let bestStart = 0;
  let bestKind = null;
  const shapes = $scrubShapes.length;
  for (let j = from; j < to; j++) {
    const first = $scrubByte(d, n, j);
    for (let k = 0; k < shapes; k++) {
      const s = $scrubShapes[k];
      let starts = false;
      for (let f = 0; f < s.firsts.length; f++) if (s.firsts[f] === first) starts = true;
      if (j < tried[k] || !starts) continue;
      const end = $scrubMatchShape(d, n, j, s, $scrubStartsToken(d, n, j));
      if (end > j) {
        tried[k] = end;
        if (end > to && end > bestEnd) {
          bestEnd = end;
          bestStart = j;
          bestKind = s.kind;
        }
      }
    }
    if (j >= tried[shapes] && (first === 98 || first === 66)) {
      const end = $scrubMatchBearer(d, n, j, $scrubStartsToken(d, n, j));
      if (end > j) {
        tried[shapes] = end;
        if (end > to && end > bestEnd) {
          bestEnd = end;
          bestStart = j;
          bestKind = "bearer-token";
        }
      }
    }
    // A completed key's end is skipped past only by an opener of its own
    // label (PEM rule v2): an inner BEGIN of another label is tried.
    const pemSkip = j < tried[shapes + 1] && tried[shapes + 4] >= 0 && $scrubSameLabel(d, n, tried[shapes + 4], j);
    if (!pemSkip && first === 45) {
      const clearTo = tried[shapes + 2] >= 0 && j >= tried[shapes + 2] ? tried[shapes + 3] : -1;
      const end = $scrubMatchPem(d, n, j, clearTo, tried[shapes + 2]);
      if (end > j) {
        if (end - j < 8192) {
          tried[shapes + 1] = end;
          tried[shapes + 4] = j;
        }
        else if ($scrubPemClear >= 0) {
          tried[shapes + 2] = j;
          tried[shapes + 3] = $scrubPemClear;
        }
        if (end > to && end > bestEnd) {
          bestEnd = end;
          bestStart = j;
          bestKind = "private-key";
        }
      }
    }
  }
  $scrubFoundStart = bestStart;
  $scrubFoundEnd = bestEnd;
  return bestKind;
}

// Registered runs and the patterns (the registered-run rule, as the
// reference implementation does it; it
// replaced the earlier one-space view): the written
// text holds no match the unchanged pattern pass finds in it. Pass 1 is
// the unchanged pass on the raw bytes (`$scrubFind`, lib/scrub's answer),
// always included; then the text as written is checked to a fixpoint
// (`$scrubEnforce`). The pattern code itself reads no registered runs.
// Cost: pass 1 alone when nothing is marked; else one more linear pass on
// the written text (with its copy) when that adds nothing; one more pass
// each round that adds something.
// `$scrubRawSpans` holds pass 1's spans of the last call, which the cut's
// pattern cursor reads (`$scrubPatternCursor`).
let $scrubRawSpans = null;

// Every pattern match in the first `n` bytes of `d`, in order of their
// starts: pass 1's and those the written text's check adds (above).
// `mask` (or null) marks covered bytes, a byte each (the coverage mask
// includes registered-run bytes and source bytes covered by previously
// written pattern marks), `offset`
// before `d`'s first byte and valid for its first `maskLength` bytes; its
// length is kept apart, so no `length` getter of a typed array is read.
// Its maximal stretches are written as `(secret)`.
function $scrubPatterns(d, n, mask, offset, maskLength) {
  const raw = $scrubFind(d, n);
  $scrubRawSpans = raw;
  const stretches = $scrubList();
  if (mask !== undefined && mask !== null) {
    const shift = offset === undefined ? 0 : offset;
    const limit = maskLength - shift < n ? maskLength - shift : n;
    let i = 0;
    while (i < limit) {
      if (mask[shift + i] !== 1) {
        i++;
        continue;
      }
      let j = i;
      while (j < limit && mask[shift + j] === 1) j++;
      stretches[stretches.length] = i;
      stretches[stretches.length] = j;
      i = j;
    }
  }
  // Nothing marked: the written text is the input, which pass 1 read.
  if (raw.length === 0 && stretches.length === 0) return raw;
  return $scrubEnforce(d, n, stretches, raw);
}

// The registered-run rule's check (a later amendment to the rule): the
// written text holds no match the unchanged pattern pass finds in it.
// The text as written, the coverage stretches (`stretches`, pairs) and
// `spans` covered by their marks (`$scrubRender`), is scanned again (the
// coverage includes registered-run bytes and source bytes covered by
// previously written pattern marks); each match
// there maps back to the source, taking in any mark it touches, and joins
// the spans; this repeats until a scan adds nothing. Coverage only grows
// (a match counts only where it holds a byte not yet covered), so it ends;
// with no adjacency the first check adds nothing (one extra linear pass).
function $scrubEnforce(d, n, stretches, spans) {
  let all = spans;
  for (;;) {
    const r = $scrubRender(d, n, stretches, all);
    const found = $scrubFind(r.out, r.length);
    const added = $scrubList();
    for (let k = 0; k + 2 < found.length; k += 3) {
      const s = found[k];
      const e = found[k + 1];
      if (e <= s) continue;
      let plain = false;
      for (let q = s; q < e && !plain; q++) plain = r.mark[q] === 0;
      if (!plain) continue;
      let start = r.from[s];
      let end = r.to[e - 1];
      if (s > 0 && r.mark[s - 1] === 1 && r.from[s - 1] < start) start = r.from[s - 1];
      if (e < r.length && r.mark[e] === 1 && r.to[e] > end) end = r.to[e];
      added[added.length] = start;
      added[added.length] = end;
      added[added.length] = found[k + 2];
    }
    if (added.length === 0) return all;
    all = $scrubSpanUnion(all, added);
  }
}

// The first `n` bytes of `d` as the redaction writes them, the coverage
// stretches (`stretches`) and the `spans` (each in order of their starts)
// grouped where they overlap and each group one mark, as `$scrubRedact`
// writes it (the coverage includes registered-run bytes and source bytes
// covered by previously written pattern marks): the
// bytes, their count, and for each written byte the source bytes it
// stands for (`from`, `to`) and whether it is a mark's (`mark`).
function $scrubRender(d, n, stretches, spans) {
  const cap = n + 25 * (stretches.length / 2 + spans.length / 3) + 1;
  const out = new $Uint8ArrayCtor(cap);
  const from = new $scrubInt32(cap);
  const to = new $scrubInt32(cap);
  const mark = new $Uint8ArrayCtor(cap);
  let at = 0;
  const plain = (start, end) => {
    for (let k = start; k < end; k++) {
      out[at] = d[k];
      from[at] = k;
      to[at] = k + 1;
      at++;
    }
  };
  let i = 0;
  let r = 0;
  let p = 0;
  const runCount = stretches.length;
  const spanCount = spans.length;
  while (r < runCount || p < spanCount) {
    let start;
    let end;
    let registered = false;
    let kind = null;
    if (p >= spanCount || (r < runCount && stretches[r] <= spans[p])) {
      start = stretches[r];
      end = stretches[r + 1];
      registered = true;
      r += 2;
    } else {
      start = spans[p];
      end = spans[p + 1];
      kind = spans[p + 2];
      p += 3;
    }
    let more = true;
    while (more) {
      more = false;
      if (r < runCount && stretches[r] < end) {
        if (stretches[r + 1] > end) end = stretches[r + 1];
        registered = true;
        r += 2;
        more = true;
      }
      if (p < spanCount && spans[p] < end) {
        if (spans[p + 1] > end) end = spans[p + 1];
        p += 3;
        more = true;
      }
    }
    if (end <= i) continue;
    if (start < i) start = i;
    if (end > n) end = n;
    plain(i, start);
    const text = registered ? $scrubPlainMark : $scrubKindMark(kind);
    // A mark is a plain list of bytes (`$scrubAscii`), as `$scrubRedact` reads it.
    const count = text.length;
    for (let k = 0; k < count; k++) {
      out[at] = text[k];
      from[at] = start;
      to[at] = end;
      mark[at] = 1;
      at++;
    }
    i = end;
  }
  plain(i, n);
  return { __proto__: null, out, length: at, from, to, mark };
}

// The registered `runs` (pairs: start, end) of `n` bytes as a mask, a byte
// each, for `$scrubPatterns`.
function $scrubRunMaskOf(runs, n) {
  const mask = new $Uint8ArrayCtor(n);
  for (let r = 0; r + 1 < runs.length; r += 2) {
    const to = runs[r + 1] > n ? n : runs[r + 1];
    for (let i = runs[r] < 0 ? 0 : runs[r]; i < to; i++) mask[i] = 1;
  }
  return mask;
}

// Two span lists (triples, each in order of their starts) as one, in
// order of their starts, then their ends, each span once.
function $scrubSpanUnion(a, b) {
  const out = $scrubList();
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    let fromA = j >= b.length;
    if (!fromA && i < a.length) fromA = a[i] < b[j] || (a[i] === b[j] && a[i + 1] <= b[j + 1]);
    const s = fromA ? a : b;
    const k = fromA ? i : j;
    const last = out.length - 3;
    const same = last >= 0 && out[last] === s[k] && out[last + 1] === s[k + 1] && out[last + 2] === s[k + 2];
    if (!same) {
      out[out.length] = s[k];
      out[out.length] = s[k + 1];
      out[out.length] = s[k + 2];
    }
    if (fromA) i += 3;
    else j += 3;
  }
  return out;
}

// Every pattern match in the first `n` bytes of `d`, in order of their
// starts (lib/scrub's `find`; native's `lsc.secret_scan_patterns`), as
// triples (start, end, kind) in a flat list; each exact-length shape (an
// AWS key id) that ends right where a match starts first (lib/scrub's
// `exactBefore`).
function $scrubFind(d, n) {
  const spans = $scrubList();
  const tried = $scrubList();
  for (let k = 0; k < $scrubShapes.length + 5; k++) tried[k] = -1;
  let covered = 0;
  const emit = (start, end, kind) => {
    for (let k = 0; k < $scrubShapes.length; k++) {
      const s = $scrubShapes[k];
      if (s.exact === 0) continue;
      for (let p = 0; p < s.prefixes.length; p++) {
        const pb = s.prefixes[p];
        const at = start - (pb.length + s.exact);
        if (at < covered || at < 0 || !$scrubHasAt(d, n, at, pb)) continue;
        if (at !== covered && !$scrubStartsToken(d, n, at)) continue;
        let ok = true;
        for (let m = at + pb.length; m < start; m++) if (!$scrubInAlphabet(s.alphabet, d[m])) ok = false;
        if (ok) {
          spans[spans.length] = at;
          spans[spans.length] = start;
          spans[spans.length] = s.kind;
        }
      }
    }
    spans[spans.length] = start;
    spans[spans.length] = end;
    spans[spans.length] = kind;
    if (end > covered) covered = end;
  };
  let i = 0;
  let lastEnd = -1;
  while (i < n) {
    if ($scrubStarts[d[i]] === 0) {
      i++;
      continue;
    }
    const kind = $scrubMatchAt(d, n, i, i === lastEnd);
    if (kind === null) {
      i++;
      continue;
    }
    let spanStart = $scrubFoundStart;
    let spanEnd = $scrubFoundEnd;
    emit(spanStart, spanEnd, kind);
    while (true) {
      const more = $scrubReaching(d, n, spanStart, spanEnd, tried);
      if (more === null) break;
      spanStart = $scrubFoundStart;
      spanEnd = $scrubFoundEnd;
      emit(spanStart, spanEnd, more);
    }
    i = spanEnd;
    lastEnd = spanEnd;
  }
  return spans;
}

// The mark of a match of `kind`, `(secret: <kind>)`, as bytes.
const $scrubKindMarks = { __proto__: null };
function $scrubKindMark(kind) {
  let mark = $scrubKindMarks[kind];
  if (mark === undefined) {
    mark = $scrubAscii("(secret: " + kind + ")");
    $scrubKindMarks[kind] = mark;
  }
  return mark;
}

// Standard error's redaction (native's `redactUpTo`): the first `length`
// bytes of `d`, each group of overlapping runs (`runs`, pairs) and matches
// (`spans`, triples) replaced by one mark, from `from` up to `limit`: a
// group that starts before `limit` goes out whole, as its mark. The bytes
// before `from` are context only (the cut kept them): a group that ends
// there goes out not at all, and one that starts there and ends past it
// goes out as its mark. The bytes out, in a
// fresh `Uint8Array`, with their count in `$scrubOutLength` and where the
// bytes it accounted for end in `$scrubConsumed`.
let $scrubOutLength = 0;
let $scrubConsumed = 0;
function $scrubRedact(d, length, limit, from, runs, spans) {
  const out = new $Uint8ArrayCtor(length + 25 * (runs.length / 2 + spans.length / 3) + 1);
  let at = 0;
  const put = (from, start, end) => {
    for (let k = start; k < end; k++) out[at++] = from[k];
  };
  let i = from;
  let r = 0;
  let p = 0;
  const runCount = runs.length;
  const spanCount = spans.length;
  while (r < runCount || p < spanCount) {
    let start;
    let end;
    let registered = false;
    let kind = null;
    if (p >= spanCount || (r < runCount && runs[r] <= spans[p])) {
      start = runs[r];
      end = runs[r + 1];
      registered = true;
      r += 2;
    } else {
      start = spans[p];
      end = spans[p + 1];
      kind = spans[p + 2];
      p += 3;
    }
    if (start >= limit) break;
    let more = true;
    while (more) {
      more = false;
      if (r < runCount && runs[r] < end) {
        if (runs[r + 1] > end) end = runs[r + 1];
        registered = true;
        r += 2;
        more = true;
      }
      if (p < spanCount && spans[p] < end) {
        if (spans[p + 1] > end) end = spans[p + 1];
        p += 3;
        more = true;
      }
    }
    // A group wholly in the context, or in one before it, went out already.
    if (end <= i) continue;
    if (start < i) start = i;
    if (end > length) end = length;
    put(d, i, start);
    const mark = registered ? $scrubPlainMark : $scrubKindMark(kind);
    put(mark, 0, mark.length);
    if (end > i) i = end;
  }
  if (i < limit) {
    put(d, i, limit);
    i = limit;
  }
  $scrubConsumed = i;
  $scrubOutLength = at;
  return out;
}

// The first `n` bytes of `d` as standard error writes them, scanned whole
// with the registered set and the patterns: a fresh `Uint8Array`, its
// length in `$scrubOutLength`. A library's standard error and the fatal
// path use it; the write routes buffer by line first.
function $scrubWhole(d, n) {
  const runs = $scrubRuns($scrubSet(), d, n);
  return $scrubRedact(d, n, n, 0, runs, $scrubPatterns(d, n, $scrubRunMaskOf(runs, n), 0, n));
}
