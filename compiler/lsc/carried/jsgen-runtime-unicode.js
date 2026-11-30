
// ---------------------------------------------------------------------
// M23 Unicode `String` methods on the node target: `lower`, `upper`,
// `nfc`, `nfd` and `graphemes`, as native's `runtime/strings.lsc`
// (`changeCase`, `normalize`, `nextGrapheme`). V8's own `toLowerCase`,
// `normalize` and `Intl.Segmenter` use node's ICU, whose Unicode version
// need not be native's, so this file reads native's own tables
// (`runtime/unicode-tables.lsc`, Unicode 17.0.0), which build.rs encodes as
// the `$uni...Data` strings that follow this file. Only `lower` and
// `upper` of all-ASCII text, whose mappings no version changes, take V8's
// own (`$uniCase`). A build carries this
// file and the data only when its code calls one of these methods
// (`entry::add_unicode`), and of the data only the tables those methods
// read (`$uniLoadCase`, `$uniLoadNormal`). A LightScript string on node is a well-formed
// UTF-16 string, so each loop walks it by code point with the captured
// `codePointAt`. Every table lives in a typed array this file made, read
// and written only at in-range indices and never through `length`, so no
// prototype is consulted.
// ---------------------------------------------------------------------

// A reader over one `$uni...Data` string: little-endian base-32 varints,
// each digit but the last in `]` (0x5d) to `|` (0x7c), the last in `0`
// (0x30) to `O` (0x4f).
function $uniDecoder(text) {
  return { __proto__: null, text, at: 0 };
}

function $uniNext(d) {
  let n = 0;
  let scale = 1;
  for (;;) {
    const c = $codePointAt(d.text, d.at);
    d.at++;
    if (c < 0x5d) return n + (c - 0x30) * scale;
    n += (c - 0x5d) * scale;
    scale *= 32;
  }
}

// A zigzag varint: 0, 1, 2, 3 are 0, -1, 1, -2.
function $uniNextSigned(d) {
  const z = $uniNext(d);
  return z % 2 === 0 ? z / 2 : -(z + 1) / 2;
}

// `unicodeRanges`: each range's first and last scalar and its property
// bits. Bits 0 to 4 are the grapheme break class, 5 and 6 the Indic
// conjunct break, 128 Extended_Pictographic, 256 Cased, 512
// Case_Ignorable, 1024 White_Space, bits 11 to 18 the canonical combining
// class, and 19 to 22 a letter, a decimal digit, Uppercase and Lowercase.
let $uniRangeCount = 0;
let $uniFirst = null;
let $uniLast = null;
let $uniBits = null;

function $uniLoadRanges(d) {
  const kinds = $uniNext(d);
  const palette = new $Uint32ArrayCtor(kinds);
  for (let k = 0; k < kinds; k++) palette[k] = $uniNext(d);
  const n = $uniNext(d);
  $uniRangeCount = n;
  $uniFirst = new $Uint32ArrayCtor(n);
  $uniLast = new $Uint32ArrayCtor(n);
  $uniBits = new $Uint32ArrayCtor(n);
  let end = 0;
  for (let k = 0; k < n; k++) {
    const first = end + $uniNext(d);
    const last = first + $uniNext(d);
    $uniFirst[k] = first;
    $uniLast[k] = last;
    $uniBits[k] = palette[$uniNext(d)];
    end = last + 1;
  }
}

// A mapping table (`unicode_lower`, `unicode_upper`, `unicode_nfd`): its
// code points in order, and each one's scalars as an offset and a length
// into its own `scalars`.
function $uniLoadMapping(d) {
  const n = $uniNext(d);
  const cps = new $Uint32ArrayCtor(n);
  const offsets = new $Uint32ArrayCtor(n + 1);
  // A first guess of 3 scalars per mapping on average; some `unicode_nfd`
  // rows have 4 (U+1F82), so the buffer grows below when full.
  let scalars = new $Uint32ArrayCtor(n * 3);
  let capacity = n * 3;
  let cp = 0;
  let used = 0;
  for (let k = 0; k < n; k++) {
    cp += $uniNext(d);
    cps[k] = cp;
    offsets[k] = used;
    const length = $uniNext(d);
    for (let j = 0; j < length; j++) {
      if (used === capacity) {
        const grown = new $Uint32ArrayCtor(capacity * 2 + 1);
        for (let i = 0; i < used; i++) grown[i] = scalars[i];
        scalars = grown;
        capacity = capacity * 2 + 1;
      }
      scalars[used] = cp + $uniNextSigned(d);
      used++;
    }
  }
  offsets[n] = used;
  return { __proto__: null, count: n, cps, offsets, scalars };
}

// `unicode_compositions`: each pair's first and second scalar, ordered by
// first then second (native's key `first << 21 | second`), and its
// composite.
let $uniPairCount = 0;
let $uniPairFirst = null;
let $uniPairSecond = null;
let $uniPairValue = null;

function $uniLoadCompositions(d) {
  const n = $uniNext(d);
  $uniPairCount = n;
  $uniPairFirst = new $Uint32ArrayCtor(n);
  $uniPairSecond = new $Uint32ArrayCtor(n);
  $uniPairValue = new $Uint32ArrayCtor(n);
  let first = 0;
  for (let k = 0; k < n; k++) {
    first += $uniNext(d);
    $uniPairFirst[k] = first;
    $uniPairSecond[k] = $uniNext(d);
    $uniPairValue[k] = first + $uniNextSigned(d);
  }
}

let $uniLower = null;
let $uniUpper = null;
let $uniNfd = null;

// Each method decodes the tables it reads at its first call, not at load,
// so a build that never calls one at run time pays nothing at start. Each
// loader names only those tables, so the last pass (src/jsgen/shake.rs)
// ships only the data the methods a build reaches read: `lower` and
// `upper` read the case mappings and the property ranges, never the
// normalization tables. Each checks its own guard first, so a
// call after the first makes one null check: its first call
// loaded the property ranges too.
function $uniLoadCase() {
  if ($uniLower !== null) return;
  $uniLoadClasses();
  $uniUpper = $uniLoadMapping($uniDecoder($uniUpperData));
  $uniLower = $uniLoadMapping($uniDecoder($uniLowerData));
}

// `nfc` and `nfd` read the decompositions, the compositions and the
// property ranges, whose bits hold each code point's combining class.
function $uniLoadNormal() {
  if ($uniNfd !== null) return;
  $uniLoadClasses();
  $uniLoadCompositions($uniDecoder($uniCompositionData));
  $uniNfd = $uniLoadMapping($uniDecoder($uniNfdData));
}

// Only the property ranges, which the character classes and `graphemes`
// need.
function $uniLoadClasses() {
  if ($uniBits === null) $uniLoadRanges($uniDecoder($uniRangeData));
}

// Native's `property`: the bits of the range holding `c`, or 0.
function $uniProperty(c) {
  const first = $uniFirst;
  const last = $uniLast;
  let lo = 0;
  let hi = $uniRangeCount;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (c < first[mid]) hi = mid;
    else if (c > last[mid]) lo = mid + 1;
    else return $uniBits[mid];
  }
  return 0;
}

// Native's `combiningClass`: bits 11 to 18 of `c`'s property bits.
function $uniClassOf(c) {
  return ($uniProperty(c) >>> 11) & 255;
}

// S2-07's Unicode character classes of the integer `c` (a `number`, or a
// `bigint` for a 64- or 128-bit type), native's `lsc_char_class`: `kind`
// 0 a letter (General_Category L), 1 a decimal digit (Nd), 2 Uppercase,
// 3 Lowercase, 4 White_Space. A value that is no code point, a negative
// one or one past U+10FFFF, is in no class; a surrogate has no bits.
function $uniClass(c, kind) {
  if (typeof c === "bigint") {
    if (c < 0n || c > 0x10ffffn) return false;
    c = $Number(c);
  } else if (c < 0 || c > 0x10ffff) {
    return false;
  }
  $uniLoadClasses();
  const bit = kind === 4 ? 1024 : 524288 << kind;
  return ($uniProperty(c) & bit) !== 0;
}

// Native's `mapping`: the index of `c` in table `t`, or -1.
function $uniMapping(t, c) {
  const cps = t.cps;
  let lo = 0;
  let hi = t.count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    const at = cps[mid];
    if (c < at) hi = mid;
    else if (c > at) lo = mid + 1;
    else return mid;
  }
  return -1;
}

// A string built one code point at a time: UTF-16 code units gathered in a
// plain array this file made, written through `$listSet` and turned into
// text 4096 at a time by the captured `String.fromCharCode`, as
// `$utf8Decode` (jsgen-runtime-bytes.js) does.
function $uniBuilder() {
  return { __proto__: null, text: "", units: new $Array(0), count: 0 };
}

function $uniPut(b, cp) {
  if (cp > 0xffff) {
    const w = cp - 0x10000;
    $listSet(b.units, b.count, 0xd800 | (w >> 10));
    $listSet(b.units, b.count + 1, 0xdc00 | (w & 0x3ff));
    b.count += 2;
  } else {
    $listSet(b.units, b.count, cp);
    b.count += 1;
  }
  if (b.count >= 4096) {
    b.text += $apply($fromCharCodeFn, $String, b.units);
    b.units = new $Array(0);
    b.count = 0;
  }
}

function $uniBuilt(b) {
  return b.count > 0 ? b.text + $apply($fromCharCodeFn, $String, b.units) : b.text;
}

// Native's `follows_cased`: whether the first code point at or after
// UTF-16 index `i` that is not Case_Ignorable is Cased.
function $uniFollowsCased(s, i) {
  const n = s.length;
  while (i < n) {
    const cp = $codePointAt(s, i);
    i += cp > 0xffff ? 2 : 1;
    const p = $uniProperty(cp);
    if (p & 512) continue;
    return (p & 256) !== 0;
  }
  return false;
}

// Captured at load: `$uniCase` maps all-ASCII text with V8's own case
// mappings.
const $toLowerCaseFn = String.prototype.toLowerCase;
const $toUpperCaseFn = String.prototype.toUpperCase;

// Whether every UTF-16 code unit of `s` is below 0x80.
function $uniAscii(s) {
  const n = s.length;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) >= 0x80) return false;
  return true;
}

// `s.lower()` and `s.upper()`: native's `changeCase`, the full default
// case mappings. Lowercase maps U+03A3 to final sigma U+03C2 when a Cased
// letter comes before it and none after, skipping Case_Ignorable ones on
// both sides (Unicode's Final_Sigma).
function $uniCase(s, upper) {
  // All-ASCII text, as native's byte fold: every Unicode version maps only
  // `A`-`Z` (lowercase) and `a`-`z` (uppercase) there, each to one ASCII
  // letter, and there is no U+03A3, so V8's mapping gives native's bytes.
  if ($uniAscii(s)) return $apply(upper ? $toUpperCaseFn : $toLowerCaseFn, s, []);
  $uniLoadCase();
  const t = upper ? $uniUpper : $uniLower;
  const offsets = t.offsets;
  const scalars = t.scalars;
  const b = $uniBuilder();
  const n = s.length;
  let casedBefore = false;
  for (let i = 0; i < n; ) {
    const cp = $codePointAt(s, i);
    i += cp > 0xffff ? 2 : 1;
    const p = $uniProperty(cp);
    if (!upper && cp === 0x3a3 && casedBefore && !$uniFollowsCased(s, i)) {
      $uniPut(b, 0x3c2);
    } else if (cp < 0x80) {
      // As native, an ASCII scalar skips the table; `p` still sets
      // Final_Sigma's context.
      if (upper) $uniPut(b, cp >= 0x61 && cp <= 0x7a ? cp - 32 : cp);
      else $uniPut(b, cp >= 0x41 && cp <= 0x5a ? cp + 32 : cp);
    } else {
      const m = $uniMapping(t, cp);
      if (m < 0) $uniPut(b, cp);
      else for (let j = offsets[m]; j < offsets[m + 1]; j++) $uniPut(b, scalars[j]);
    }
    if (!(p & 512)) casedBefore = (p & 256) !== 0;
  }
  return $uniBuilt(b);
}

// Native's `compose`: the primary composite of `a` and `b`, or 0.
function $uniCompose(a, b) {
  if (a >= 0x1100 && a < 0x1113 && b >= 0x1161 && b < 0x1176) {
    return 0xac00 + ((a - 0x1100) * 21 + b - 0x1161) * 28;
  }
  if (a >= 0xac00 && a <= 0xd7a3 && (a - 0xac00) % 28 === 0 && b > 0x11a7 && b < 0x11c3) {
    return a + b - 0x11a7;
  }
  const firsts = $uniPairFirst;
  const seconds = $uniPairSecond;
  let lo = 0;
  let hi = $uniPairCount;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    const f = firsts[mid];
    const g = seconds[mid];
    if (a < f || (a === f && b < g)) hi = mid;
    else if (a > f || b > g) lo = mid + 1;
    else return $uniPairValue[mid];
  }
  return 0;
}

// `s.nfc()` (`compose` true) and `s.nfd()`: native's `normalize`. The full
// canonical decomposition (Hangul by the Unicode algorithm), then the
// canonical ordering of each run of non-starters, then, for NFC, canonical
// composition, step for step as native, so any text gives native's bytes.
function $uniNormalize(s, compose) {
  // ASCII text is its own NFD and NFC: no ASCII scalar decomposes or has
  // a combining class, and no two ASCII scalars compose. Most text a
  // program normalizes is ASCII, as the names a search folds are, and
  // this skips the tables, the scratch array and the builder.
  if ($uniAscii(s)) return s;
  $uniLoadNormal();
  const nfd = $uniNfd;
  const offsets = nfd.offsets;
  const scalars = nfd.scalars;
  const n = s.length;
  let count = 0;
  for (let i = 0; i < n; ) {
    const c = $codePointAt(s, i);
    i += c > 0xffff ? 2 : 1;
    if (c >= 0xac00 && c <= 0xd7a3) count += 3;
    else {
      const m = $uniMapping(nfd, c);
      count += m < 0 ? 1 : offsets[m + 1] - offsets[m];
    }
  }
  const points = new $Uint32ArrayCtor(count);
  let used = 0;
  for (let i = 0; i < n; ) {
    const c = $codePointAt(s, i);
    i += c > 0xffff ? 2 : 1;
    if (c >= 0xac00 && c <= 0xd7a3) {
      const h = c - 0xac00;
      points[used++] = 0x1100 + ((h / 588) | 0);
      points[used++] = 0x1161 + (((h % 588) / 28) | 0);
      if (h % 28) points[used++] = 0x11a7 + (h % 28);
    } else {
      const m = $uniMapping(nfd, c);
      if (m < 0) points[used++] = c;
      else for (let j = offsets[m]; j < offsets[m + 1]; j++) points[used++] = scalars[j];
    }
  }
  // Canonical ordering: a starter (class zero) ends each sorting run.
  for (let i = 1; i < used; i++) {
    const c = points[i];
    const cls = $uniClassOf(c);
    let j = i;
    if (cls) {
      while (j && $uniClassOf(points[j - 1]) > cls) {
        points[j] = points[j - 1];
        j--;
      }
    }
    points[j] = c;
  }
  if (compose && used) {
    let starter = 0;
    let length = 1;
    let previousClass = $uniClassOf(points[0]);
    for (let i = 1; i < used; i++) {
      const c = points[i];
      const cls = $uniClassOf(c);
      const combined = previousClass === 0 || previousClass < cls ? $uniCompose(points[starter], c) : 0;
      if (combined) points[starter] = combined;
      else {
        if (!cls) starter = length;
        points[length++] = c;
        previousClass = cls;
      }
    }
    used = length;
  }
  const b = $uniBuilder();
  for (let i = 0; i < used; i++) $uniPut(b, points[i]);
  return $uniBuilt(b);
}

// Native's `nextGrapheme`: whether a grapheme cluster boundary comes
// before a code point with property bits `p`, given `state`, which it
// then advances past that code point.
function $uniBreak(state, p, first) {
  const a = state.previous & 31;
  const b = p & 31;
  const indic = (p >> 5) & 3;
  let cut = true;
  if (first) cut = false;
  else if (a === 2 && b === 5) cut = false; // GB3 CR LF
  else if (a === 1 || a === 2 || a === 5 || b === 1 || b === 2 || b === 5) cut = true;
  else if (a === 4 && (b === 4 || b === 9 || b === 6 || b === 7)) cut = false;
  else if ((a === 6 || a === 9) && (b === 9 || b === 8)) cut = false;
  else if ((a === 7 || a === 8) && b === 8) cut = false;
  else if (b === 3 || b === 17 || b === 10 || a === 11) cut = false;
  else if (indic === 1 && state.indic === 2) cut = false; // GB9c
  else if ((p & 128) !== 0 && a === 17 && state.epZwj) cut = false; // GB11
  else if (a === 12 && b === 12 && state.ri % 2 === 1) cut = false;
  state.ri = b === 12 ? state.ri + 1 : 0;
  state.epZwj = b === 17 && state.epChain;
  state.epChain = (p & 128) !== 0 || (b === 3 && state.epChain);
  if (indic === 1) state.indic = 1;
  else if (indic === 3) state.indic = state.indic ? 2 : 0;
  else if (indic !== 2) state.indic = 0;
  state.previous = p;
  return cut;
}

// `s.graphemes()`: the extended grapheme clusters, native's
// `lsc_string_list` with kind 2.
function $uniGraphemes(s) {
  $uniLoadClasses();
  const out = new $Array(0);
  const plain = $chainPlain();
  const state = { __proto__: null, previous: 0, ri: 0, epChain: false, epZwj: false, indic: 0 };
  const n = s.length;
  let start = 0;
  for (let i = 0; i < n; ) {
    const before = i;
    const cp = $codePointAt(s, i);
    i += cp > 0xffff ? 2 : 1;
    if ($uniBreak(state, $uniProperty(cp), before === 0)) {
      $madePush(out, plain, $cut(s, start, before));
      start = before;
    }
  }
  if (n) $madePush(out, plain, $cut(s, start, n));
  return out;
}
