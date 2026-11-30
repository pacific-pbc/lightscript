
// ---------------------------------------------------------------------
// M23 `String` methods (J1 slice 4), as native's `runtime/strings.lsc`.
// Native offsets and lengths count UTF-8 bytes; a JS string counts UTF-16
// code units, so each offset is converted by walking code points. A valid
// UTF-8 needle can only match a valid UTF-8 text at character boundaries,
// so matching code units finds exactly the matches native's byte search
// finds, in the same order. Characters are read through the captured
// `codePointAt` and pieces cut with the captured `String.prototype.slice`;
// `split` and `replace` are not used, since both look up a `Symbol.split`
// or `Symbol.replace` method on the separator at call time.
// ---------------------------------------------------------------------

const $strSliceFn = String.prototype.slice;

function $cut(s, from, to) {
  return $apply($strSliceFn, s, [from, to]);
}

function $utf8Width(cp) {
  return cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
}

// Byte offset to UTF-16 index. `$unitIndex` keeps a record for each of the
// last `$unitKept` strings it was asked about, most recent first: a
// checkpoint every `$unitStride` characters from the start (its byte
// offset and UTF-16 index) as far as any lookup has scanned, and the last
// boundary it found. A lookup scans forward from the nearest of those at
// or before its offset, so slicing a few strings at any offsets, in any
// order and interleaved (a JSON document's members, read by key, while
// another document is written), costs at most `$unitStride` characters
// each beyond the first scan, not a scan from byte 0. Strings are values,
// so `===` is the whole identity test: an equal string has the same
// boundaries. A record is a `__proto__: null` object read only through
// its own fields, and the checkpoints live in `Uint32Array`s this runtime
// made (a byte offset is at most 2^31 - 1), read and written only at
// in-range indices, so no prototype is consulted.
const $unitStride = 64;
const $unitKept = 4;
let $unitFirst = null;

function $unitRecord(s, next) {
  return {
    __proto__: null,
    s,
    next,
    markBytes: new $Uint32ArrayCtor(16),
    markUnits: new $Uint32ArrayCtor(16),
    marks: 1,
    // The scanned frontier: every checkpoint before it is recorded.
    edgeByte: 0,
    edgeUnit: 0,
    edgeChars: 0,
    // The last boundary found, for a run of increasing offsets behind the
    // edge.
    lastByte: 0,
    lastUnit: 0,
    // Whether the scanned part, up to the edge, holds an astral character
    // (two code units): while it holds none, character k is code unit k
    // (`$charUnit`).
    astral: false,
    // Whether `s` is all ASCII, so byte offset b is code unit b
    // (`$unitAscii`), and whether that is settled.
    ascii: false,
    asciiKnown: false,
    // `$stringBytesAdded` when `$stringBytes` last held no record of `s`.
    asciiAsked: -1,
  };
}

// Whether `s`, whose record is `r`, is all ASCII: then every byte offset
// is a character boundary and the code unit of the same number, and
// `$unitIndex`, `$byteIndex` and `$charUnit` answer without a scan. It is
// settled by `$stringBytes`' record of `s`, when one is held
// (`$stringBytesAscii`), or by a scan that reaches the end (`$unitExtend`).
// Until then it reads false and the lookups scan as before, so the answers
// never differ, only their cost. `$stringBytes` is asked again only after
// it has added a record since it last held none of `s`, so a long string
// whose bytes are never taken pays one counter compare a lookup, not a
// walk of its records with a string compare each.
function $unitAscii(r, s) {
  if (r.asciiKnown) return r.ascii;
  if (r.asciiAsked === $stringBytesAdded) return false;
  const known = $stringBytesAscii(s);
  if (known === null) {
    r.asciiAsked = $stringBytesAdded;
    return false;
  }
  r.ascii = known;
  r.asciiKnown = true;
  return known;
}

// The record for `s`, moved to the front; a new one replaces the least
// recently used when `$unitKept` are held. A hit keeps `s` itself: V8
// compares two distinct string objects by content, and an equal string
// built again (a decoded or concatenated text) would otherwise cost a
// full comparison on every later lookup.
function $unitFind(s) {
  let r = $unitFirst;
  let before = null;
  let beforeLast = null;
  let count = 0;
  while (r !== null) {
    if (r.s === s) {
      r.s = s;
      if (before !== null) {
        before.next = r.next;
        r.next = $unitFirst;
        $unitFirst = r;
      }
      return r;
    }
    beforeLast = before;
    before = r;
    r = r.next;
    count++;
  }
  // Drops the least recently used record when all are held.
  if (count >= $unitKept && beforeLast !== null) beforeLast.next = null;
  $unitFirst = $unitRecord(s, $unitFirst);
  return $unitFirst;
}

// Records the next checkpoint of `r`, growing its arrays by copying.
function $unitMark(r, byte, unit) {
  const capacity = $typedCount(r.markBytes);
  if (r.marks === capacity) {
    const bytes = new $Uint32ArrayCtor(capacity * 2);
    const units = new $Uint32ArrayCtor(capacity * 2);
    for (let k = 0; k < capacity; k++) {
      bytes[k] = r.markBytes[k];
      units[k] = r.markUnits[k];
    }
    r.markBytes = bytes;
    r.markUnits = units;
  }
  r.markBytes[r.marks] = byte;
  r.markUnits[r.marks] = unit;
  r.marks++;
}

// Moves the scanned edge of `r`, the record of `s`, forward one character
// at a time until it reaches or passes byte `stopByte` (a byte inside a
// character leaves it just past, which `$unitIndex` reads as -1), reaches
// code unit `stopUnit` or character `stopChars`, or reaches the end of `s`;
// recording a checkpoint every `$unitStride` characters and noting any
// astral character it passes (`r.astral`). Every lookup that moves the edge
// moves it here (`$unitIndex`, `$byteIndex`, `$charUnit`), so the
// checkpoints and `astral` describe everything behind it.
function $unitExtend(r, s, stopByte, stopUnit, stopChars) {
  const n = s.length;
  let at = r.edgeByte;
  let i = r.edgeUnit;
  let chars = r.edgeChars;
  while (at < stopByte && i < stopUnit && chars < stopChars && i < n) {
    const cp = $codePointAt(s, i);
    at += $utf8Width(cp);
    if (cp > 0xffff) {
      i += 2;
      r.astral = true;
    } else {
      i += 1;
    }
    chars++;
    if (chars % $unitStride === 0) $unitMark(r, at, i);
  }
  r.edgeByte = at;
  r.edgeUnit = i;
  r.edgeChars = chars;
  // UTF-8 length equals UTF-16 length exactly when `s` is all ASCII: any
  // other code unit, a lone surrogate included, makes the UTF-8 side longer.
  if (i >= n && !r.asciiKnown) {
    r.ascii = at === n;
    r.asciiKnown = true;
  }
}

// The UTF-16 index of UTF-8 byte offset `b` (a `number`), or -1 when it
// is past the end or inside a character.
function $unitIndex(s, b) {
  const n = s.length;
  // A string of at most `$unitStride` code units is scanned from its start,
  // no longer than a cached lookup may scan, and takes no record: a stream
  // of short strings would otherwise evict the long ones' records.
  if (n <= $unitStride) {
    let at = 0;
    let i = 0;
    while (at < b && i < n) {
      const cp = $codePointAt(s, i);
      at += $utf8Width(cp);
      i += cp > 0xffff ? 2 : 1;
    }
    return at === b ? i : -1;
  }
  const r = $unitFind(s);
  if ($unitAscii(r, s)) return b <= n ? b : -1;
  let at;
  let i;
  if (b >= r.edgeByte) {
    // Past the frontier: extend it, recording checkpoints on the way.
    $unitExtend(r, s, b, n, 2147483647);
    at = r.edgeByte;
    i = r.edgeUnit;
  } else {
    // Behind it: the last checkpoint at or before `b`, by binary search,
    // or the last boundary found when that is nearer.
    const bytes = r.markBytes;
    let lo = 0;
    let hi = r.marks - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >>> 1;
      if (bytes[mid] <= b) lo = mid;
      else hi = mid - 1;
    }
    at = bytes[lo];
    i = r.markUnits[lo];
    if (r.lastByte <= b && r.lastByte > at) {
      at = r.lastByte;
      i = r.lastUnit;
    }
    while (at < b && i < n) {
      const cp = $codePointAt(s, i);
      at += $utf8Width(cp);
      i += cp > 0xffff ? 2 : 1;
    }
  }
  if (at !== b) return -1;
  // `at === b` was reached from a boundary, so it is one.
  r.lastByte = at;
  r.lastUnit = i;
  return i;
}

// The UTF-8 byte offset of UTF-16 index `i`, a character boundary. A
// string of at most `$unitStride` code units is walked from its start; a
// longer one walks from the last checkpoint of `$unitIndex`'s record at or
// before `i` (by binary search on `markUnits`), or extends the record's edge
// to `i`, recording checkpoints as `$unitIndex` does, so a run of matches
// (`indexOf` in a loop, `lastIndexOf`) costs at most `$unitStride`
// characters each past the first scan.
function $byteIndex(s, i) {
  const n = s.length;
  if (n <= $unitStride) {
    let at = 0;
    for (let j = 0; j < i; ) {
      const cp = $codePointAt(s, j);
      at += $utf8Width(cp);
      j += cp > 0xffff ? 2 : 1;
    }
    return at;
  }
  const r = $unitFind(s);
  if ($unitAscii(r, s)) return i;
  if (i >= r.edgeUnit) {
    $unitExtend(r, s, 2147483647, i, 2147483647);
    return r.edgeByte;
  }
  const units = r.markUnits;
  let lo = 0;
  let hi = r.marks - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >>> 1;
    if (units[mid] <= i) lo = mid;
    else hi = mid - 1;
  }
  let at = r.markBytes[lo];
  for (let j = units[lo]; j < i; ) {
    const cp = $codePointAt(s, j);
    at += $utf8Width(cp);
    j += cp > 0xffff ? 2 : 1;
  }
  return at;
}

// Whether `needle` occurs in `s` at code unit `i` (`i + needle.length`
// is within `s`).
function $matchAt(s, needle, i) {
  const m = needle.length;
  for (let j = 0; j < m; j++) if (s[i + j] !== needle[j]) return false;
  return true;
}

// The first code unit index of `needle` in `s` at or after `from`, or -1:
// the engine's own search, through the captured
// `String.prototype.indexOf`, so no method is looked up at call time. It
// matches code units, as the loop it replaced did, and a valid needle
// matches only at character boundaries; a `from` past where `needle` could
// start finds nothing, as before (the engine's would clamp an empty needle
// to the end).
const $strIndexOfFn = String.prototype.indexOf;

function $findFrom(s, needle, from) {
  if (from > s.length - needle.length) return -1;
  return $apply($strIndexOfFn, s, [needle, from]);
}

// A byte offset as a `number`, or -1 for one below 0 or past 2^31 - 1,
// which no String reaches: a `bigint` or a `number` argument alike, so a
// bound that came as a `number` is never made a `bigint` to compare.
function $byteBound(v) {
  if (typeof v === "bigint") return v < 0n || v > 2147483647n ? -1 : $Number(v);
  return v < 0 || v > 2147483647 ? -1 : v;
}

// `s.slice(from, to)`: bytes `from..to`, or `null` for a range that is out
// of order, past the end, or not on character boundaries.
function $strSlice(s, from, to) {
  const f = $byteBound(from);
  const t = $byteBound(to);
  if (f < 0 || t < f) return null;
  const a = $unitIndex(s, f);
  const b = $unitIndex(s, t);
  if (a < 0 || b < 0) return null;
  return $cut(s, a, b);
}

function $strContains(s, needle) {
  return $findFrom(s, needle, 0) >= 0;
}

function $strStartsWith(s, needle) {
  return needle.length <= s.length && $matchAt(s, needle, 0);
}

function $strEndsWith(s, needle) {
  return needle.length <= s.length && $matchAt(s, needle, s.length - needle.length);
}

// `s.indexOf(needle)`: the byte offset of the first match, or `null`.
function $strIndexOf(s, needle, safe) {
  const i = $findFrom(s, needle, 0);
  if (i < 0) return null;
  const at = $byteIndex(s, i);
  return safe ? at : $BigInt(at);
}

// `s.lastIndexOf(needle)`: the byte offset of the last match, or `null`.
// The empty needle matches at the end, `s.length()`.
function $strLastIndexOf(s, needle, safe) {
  for (let i = s.length - needle.length; i >= 0; i--) {
    if ($matchAt(s, needle, i)) {
      const at = $byteIndex(s, i);
      return safe ? at : $BigInt(at);
    }
  }
  return null;
}

// `s.chars()`: one string per code point.
function $strChars(s) {
  const out = new $Array(0);
  const plain = $chainPlain();
  const n = s.length;
  for (let i = 0; i < n; ) {
    const step = $codePointAt(s, i) > 0xffff ? 2 : 1;
    $madePush(out, plain, $cut(s, i, i + step));
    i += step;
  }
  return out;
}

// `s.split(separator)`: the pieces between matches, left to right; an
// empty separator splits into characters, as native.
function $strSplit(s, separator) {
  if (separator.length === 0) return $strChars(s);
  const out = new $Array(0);
  const plain = $chainPlain();
  let start = 0;
  for (;;) {
    const i = $findFrom(s, separator, start);
    if (i < 0) break;
    $madePush(out, plain, $cut(s, start, i));
    start = i + separator.length;
  }
  $madePush(out, plain, $cut(s, start, s.length));
  return out;
}

// `s.replace(needle, replacement)`: every match, left to right, without
// overlap; an empty needle inserts the replacement around every
// character, as native.
function $strReplace(s, needle, replacement) {
  const n = s.length;
  let out = "";
  if (needle.length === 0) {
    for (let i = 0; i < n; ) {
      const step = $codePointAt(s, i) > 0xffff ? 2 : 1;
      out += replacement + $cut(s, i, i + step);
      i += step;
    }
    return out + replacement;
  }
  let start = 0;
  for (;;) {
    const i = $findFrom(s, needle, start);
    if (i < 0) break;
    out += $cut(s, start, i) + replacement;
    start = i + needle.length;
  }
  return out + $cut(s, start, n);
}

// Unicode `White_Space` (stable since Unicode 6.3), native's `trim` set.
// JS's own `trim` differs: it also strips U+FEFF and keeps U+0085.
function $isWhiteSpace(cp) {
  return (
    (cp >= 0x9 && cp <= 0xd) ||
    cp === 0x20 ||
    cp === 0x85 ||
    cp === 0xa0 ||
    cp === 0x1680 ||
    (cp >= 0x2000 && cp <= 0x200a) ||
    cp === 0x2028 ||
    cp === 0x2029 ||
    cp === 0x202f ||
    cp === 0x205f ||
    cp === 0x3000
  );
}

// `trim` (both), `trimStart` (`start` only) and `trimEnd` (`end` only).
function $strTrim(s, start, end) {
  const n = s.length;
  let first = n;
  let last = 0;
  for (let i = 0; i < n; ) {
    const cp = $codePointAt(s, i);
    const step = cp > 0xffff ? 2 : 1;
    if (!$isWhiteSpace(cp)) {
      if (first === n) first = i;
      last = i + step;
    }
    i += step;
  }
  if (!end) last = n;
  if (!start) first = 0;
  if (last < first) last = first;
  return $cut(s, first, last);
}

// `s.to(lo..hi)`: `s` when its byte length is in range, else `null`.
function $strRange(s, lo, hi) {
  const n = $strLen(s, false);
  return n < lo || n > hi ? null : s;
}

// ---------------------------------------------------------------------
// Stdlib S2-07's `String` methods, as native's `runtime/strings.lsc`.
// ---------------------------------------------------------------------

// `s.slice(from)`: bytes `from` to the end, or `null` for a `from` past
// the end or inside a character.
function $strSliceFrom(s, from) {
  const f = $byteBound(from);
  if (f < 0) return null;
  const a = $unitIndex(s, f);
  if (a < 0) return null;
  return $cut(s, a, s.length);
}

// `s.indexOf(needle, from: n)`: the byte offset of the first match at
// byte `n` or after it, or `null`; a negative `n` counts from 0. A match
// starts at a character boundary, and a character is at most 4 bytes, so
// the search starts at the first of `n` to `n + 3` that `$unitIndex`
// finds a boundary, through its checkpoints; none is past the end.
function $strIndexOfFrom(s, needle, from, safe) {
  let start = 0;
  let at = 0;
  const positive = typeof from === "bigint" ? from > 0n : from > 0;
  if (positive) {
    const b = $byteBound(from);
    if (b < 0) return null;
    start = -1;
    for (let k = 0; k < 4 && start < 0; k++) {
      start = $unitIndex(s, b + k);
      at = b + k;
    }
    if (start < 0) return null;
  }
  const i = $findFrom(s, needle, start);
  if (i < 0) return null;
  for (let j = start; j < i; ) {
    const cp = $codePointAt(s, j);
    at += $utf8Width(cp);
    j += cp > 0xffff ? 2 : 1;
  }
  return safe ? at : $BigInt(at);
}

// `s.split(separator, limit: n)`: at most `n` pieces, the last of them the
// rest of the text; `n` is proven at least 1.
function $strSplitLimit(s, separator, limit) {
  const n = typeof limit === "bigint" ? (limit > 2147483647n ? 2147483647 : $Number(limit)) : limit;
  const last = n < 1 ? 0 : n - 1;
  const out = new $Array(0);
  const plain = $chainPlain();
  const len = s.length;
  if (separator.length === 0) {
    let start = 0;
    let i = 0;
    while (i < len && out.length < last) {
      const step = $codePointAt(s, i) > 0xffff ? 2 : 1;
      if (i !== 0) {
        $madePush(out, plain, $cut(s, start, i));
        start = i;
        if (out.length >= last) break;
      }
      i += step;
    }
    if (len !== 0) $madePush(out, plain, $cut(s, start, len));
    return out;
  }
  let start = 0;
  for (;;) {
    if (out.length >= last) break;
    const i = $findFrom(s, separator, start);
    if (i < 0) break;
    $madePush(out, plain, $cut(s, start, i));
    start = i + separator.length;
  }
  $madePush(out, plain, $cut(s, start, len));
  return out;
}

// `s.lines()`: the text between line feeds, each without a carriage
// return just before its line feed, and no empty line after a last line
// feed.
function $strLines(s) {
  const out = new $Array(0);
  const plain = $chainPlain();
  const len = s.length;
  let at = 0;
  while (at < len) {
    let end = $findFrom(s, "\n", at);
    if (end < 0) end = len;
    let stop = end;
    if (end < len && stop > at && s[stop - 1] === "\r") stop--;
    $madePush(out, plain, $cut(s, at, stop));
    at = end + 1;
  }
  return out;
}

// `s.fields()`: the runs of characters that are not White_Space
// (`$isWhiteSpace`, native's `trim` set).
function $strFields(s) {
  const out = new $Array(0);
  const plain = $chainPlain();
  const len = s.length;
  let i = 0;
  while (i < len) {
    const cp = $codePointAt(s, i);
    if ($isWhiteSpace(cp)) {
      i += cp > 0xffff ? 2 : 1;
      continue;
    }
    const start = i;
    while (i < len) {
      const c = $codePointAt(s, i);
      if ($isWhiteSpace(c)) break;
      i += c > 0xffff ? 2 : 1;
    }
    $madePush(out, plain, $cut(s, start, i));
  }
  return out;
}

// `s.cut(separator)`: the text before the first match and the text after
// it, or `null`.
function $strCut(s, separator) {
  const i = $findFrom(s, separator, 0);
  if (i < 0) return null;
  return $tuple({ __proto__: $NoProto, 0: $cut(s, 0, i), 1: $cut(s, i + separator.length, s.length) });
}

// `s.stripPrefix(prefix)`: the rest of `s` after `prefix`, or `null`.
function $strStripPrefix(s, prefix) {
  return $strStartsWith(s, prefix) ? $cut(s, prefix.length, s.length) : null;
}

// `s.stripSuffix(suffix)`: `s` before `suffix`, or `null`.
function $strStripSuffix(s, suffix) {
  return $strEndsWith(s, suffix) ? $cut(s, 0, s.length - suffix.length) : null;
}

// `s.codePoints()`: each character's code point, a `number`.
function $strCodePoints(s) {
  const out = new $Array(0);
  const plain = $chainPlain();
  const len = s.length;
  for (let i = 0; i < len; ) {
    const cp = $codePointAt(s, i);
    $madePush(out, plain, cp);
    i += cp > 0xffff ? 2 : 1;
  }
  return out;
}

// `s.repeat(n)`: `s` written `n` times (`n` a `number` or a `bigint`), or
// "" for `n` of 0 or less. Past 2147483647 UTF-8 bytes it stops the
// program, as native's `lsc_string_repeat` and `a + b` past it do.
function $strRepeat(s, n) {
  const count = $big(n);
  if (count <= 0n || s.length === 0) return "";
  // A UTF-16 unit is at most 3 UTF-8 bytes, so a result whose bound is
  // within the limit needs no encode: `json.encode`'s `repeat(1)` would
  // otherwise UTF-8-encode its whole output only to check this.
  if (count * $BigInt(s.length) * 3n <= 2147483647n) {
    return $apply($strRepeatFn, s, [$Number(count)]);
  }
  const bytes = $BigInt($byteLength($teEncode(s)));
  // As native's `lsc.stop_line`, the stop names its cause.
  if (count > 2147483647n || count * bytes > 2147483647n) {
    throw new $RangeErrorCtor("String.repeat: the result would be longer than 2147483647 bytes");
  }
  return $apply($strRepeatFn, s, [$Number(count)]);
}

// `s.charCount()`: the code points of `s`, as `s.codePoints()` lists them.
function $strCharCount(s, safe) {
  const len = s.length;
  let count = 0;
  for (let i = 0; i < len; ) {
    i += $codePointAt(s, i) > 0xffff ? 2 : 1;
    count++;
  }
  return $narrow($BigInt(count), safe);
}

// `s.utf16Count()`: the UTF-16 code units of `s`, a JS String's own
// `length` (native's `lsc_string_utf16_count`).
function $strUtf16Count(s, safe) {
  const n = s.length;
  return safe ? n : $BigInt(n);
}

// The UTF-16 index of code point `k` of `s`, or `s.length` when it has
// fewer; `k` is a `number` from 0 to 2^31 - 1. A string of at most
// `$unitStride` code units is walked from its start. A longer one uses
// `$unitIndex`'s record (`$unitFind`): its checkpoints fall every
// `$unitStride` characters, so checkpoint `m` is character `m *
// $unitStride`, and a lookup behind the edge walks at most `$unitStride - 1`
// characters from one; a lookup past it extends the edge, recording
// checkpoints as `$unitIndex` does. While the scanned part holds no astral
// character, character k behind the edge is code unit k. The record is the
// same bounded one (`$unitKept`), so no string gets a second.
function $charUnit(s, k) {
  const n = s.length;
  if (k >= n) return n;
  if (n <= $unitStride) {
    let i = 0;
    for (let c = 0; c < k && i < n; c++) i += $codePointAt(s, i) > 0xffff ? 2 : 1;
    return i;
  }
  const r = $unitFind(s);
  if ($unitAscii(r, s)) return k;
  if (k <= r.edgeChars) {
    if (!r.astral) return k;
    const m = (k / $unitStride) | 0;
    let i = r.markUnits[m];
    for (let c = m * $unitStride; c < k; c++) i += $codePointAt(s, i) > 0xffff ? 2 : 1;
    return i;
  }
  $unitExtend(r, s, 2147483647, n, k);
  return r.edgeUnit;
}

// A character bound as a `number` from 0 to 2^31 - 1: a `bigint` or a
// `number`, clamped, since a String has fewer than 2^31 characters.
function $charBound(v) {
  if (typeof v === "bigint") return v < 0n ? 0 : v > 2147483647n ? 2147483647 : $Number(v);
  return v < 0 ? 0 : v > 2147483647 ? 2147483647 : v;
}

// `s.sliceChars(from, to)`, and `s.takeChars(n)` as `sliceChars(0, n)`:
// the code points from `from` up to `to`, each clamped to
// `0..s.charCount()`, or "" when `to` is not past `from`
// (`lsc_string_slice_chars`).
function $strSliceChars(s, from, to) {
  const f = $charBound(from);
  const t = $charBound(to);
  if (t <= f) return "";
  const a = $charUnit(s, f);
  const b = $charUnit(s, t);
  return $cut(s, a, b);
}

// `s.takeBytes(n)`: the longest start of `s` of at most `n` UTF-8 bytes that
// ends where a code point ends, as native's `lsc_string_take_bytes`. A
// LightScript String has no lone surrogate, so each pair is one 4-byte code
// point.
function $strTakeBytes(s, n) {
  const asked = $big(n);
  if (asked <= 0n) return "";
  // A String has at most 2147483647 bytes.
  const budget = asked > 2147483647n ? 2147483647 : $Number(asked);
  const len = s.length;
  let bytes = 0;
  let i = 0;
  while (i < len) {
    const c = $codePointAt(s, i);
    const width = c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    if (bytes + width > budget) break;
    bytes += width;
    i += c > 0xffff ? 2 : 1;
  }
  return i === len ? s : $cut(s, 0, i);
}

// `s.lastChar()`: the last code point as a String, or `null` for "".
function $strLastChar(s) {
  const len = s.length;
  if (len === 0) return null;
  const last = $codePointAt(s, len - 1);
  // A trailing low surrogate ends a pair: the character is two units.
  return $cut(s, last >= 0xdc00 && last <= 0xdfff && len >= 2 ? len - 2 : len - 1, len);
}

// S2-07's ASCII character classes of the integer `c` (a `number`, or a
// `bigint`), `kind` 5 to 13 of `charClasses` (menus.lsc), which native
// code answers inline (lower_typed.lsc, `asciiClassValue`): ASCII, a
// letter, a digit, a hex digit, a letter or digit, upper case, lower
// case, White_Space, punctuation. Every class is false from 128 up.
function $asciiClass(c, kind) {
  if (typeof c === "bigint") {
    if (c < 0n || c > 127n) return false;
    c = $Number(c);
  } else if (c < 0 || c > 127) {
    return false;
  }
  const upper = c >= 65 && c <= 90;
  const lower = c >= 97 && c <= 122;
  const digit = c >= 48 && c <= 57;
  switch (kind) {
    case 5:
      return true;
    case 6:
      return upper || lower;
    case 7:
      return digit;
    case 8:
      return digit || (c >= 65 && c <= 70) || (c >= 97 && c <= 102);
    case 9:
      return upper || lower || digit;
    case 10:
      return upper;
    case 11:
      return lower;
    case 12:
      return (c >= 9 && c <= 13) || c === 32;
    default:
      return (c >= 33 && c <= 47) || (c >= 58 && c <= 64) || (c >= 91 && c <= 96) || (c >= 123 && c <= 126);
  }
}

// `c.codePointText()` of the integer `c` (a `number`, or a `bigint`): the
// one-character string of code point `c`, or `OutOfRange` for a negative
// `c`, a surrogate (0xD800 to 0xDFFF) or one past 0x10FFFF, as native's
// `lsc_code_point_text` (runtime/strings.lsc). The string is made from its
// UTF-16 units by the captured `String.fromCharCode`.
function $codePointText(c) {
  if (typeof c === "bigint") {
    if (c < 0n || c > 0x10ffffn) return $builtinStruct("OutOfRange");
    c = $Number(c);
  }
  if (c < 0 || c > 0x10ffff || (c >= 0xd800 && c <= 0xdfff)) return $builtinStruct("OutOfRange");
  if (c < 0x10000) return $apply($fromCharCodeFn, $String, [c]);
  const v = c - 0x10000;
  return $apply($fromCharCodeFn, $String, [0xd800 | (v >> 10), 0xdc00 | (v & 0x3ff)]);
}
