// What a guarded JSON.parse path for lib/json on JS would cost: the engine's
// JSON.parse, and each check that would have to pass before its result
// could stand for lib/json's, timed alone and together, on a page's saved
// send queue (bench/json-queue-decode's text) and on jsonbench's lines.
//   node guard.mjs <queue.json> <lines.jsonl> <reps> [queue_iters]
//   node guard.mjs --cold-guard|--cold-parts <queue.json>
// queue: microseconds per call, each round the mean of `queue_iters` calls;
// lines: milliseconds per pass over every line. cold is round 0, warm the
// median of the rest. Steps:
// - json_parse: JSON.parse alone.
// - utf8_encode: TextEncoder.encode, which lib/json's `text.bytes()` runs.
// - well_formed: String.prototype.isWellFormed (a raw lone surrogate,
//   which `text.bytes()` turns into U+FFFD and JSON.parse keeps).
// - lone_raw_re: the same found by a regex, for an engine without
//   isWellFormed.
// - re_lone_escape: one regex for a `\u` escape of a surrogate that is not
//   half of a high-low pair (JSON.parse takes one; lib/json refuses it).
// - re_digits16: one regex for a run of 16 or more digits (a number past
//   2^53 has at least 16), anywhere, strings included.
// - lex_counts: one pass over the text, jumping string to string with
//   indexOf, counting outside strings the object keys (`:`), the number
//   tokens with a fraction or exponent, and the deepest nesting, and
//   keeping each integer token of 16 digits or more and each whole value
//   of a fraction or exponent token (as `2.0`).
// - walk_only: a walk of JSON.parse's value (parsed once, before timing)
//   counting each object's keys, the numbers that are not integers, the
//   integers past 2^53 - 1, the non-finite numbers and the nesting depth
//   (here with no lex result, so an integer past 2^53 - 1 counts as unsafe).
// - guard_all: JSON.parse, well_formed, re_lone_escape, lex_counts and
//   the same walk with the lex result, then the comparisons: the success
//   path of the guard.
// - guard_bigint: guard_all on the queue text with one `queued_at` set to
//   2^53 + 1, which the walk takes from the long token's text (the lines
//   are unchanged, so their row repeats guard_all's).
// - dup_sets: the duplicate-key pass done directly: the same lexing, with
//   each object's keys put in a Set (an escaped key decoded first).
// - reviver_plain: JSON.parse with a reviver that returns each value.
// - reviver_source: JSON.parse with a reviver reading `context.source` for
//   each number (the source text of primitives).
import { readFileSync } from "node:fs";

const cold = process.argv[2] && process.argv[2].startsWith("--cold") ? process.argv[2] : null;
const [queuePath, linesPath, repsArg, itersArg] = process.argv.slice(cold ? 3 : 2);
const reps = Number(repsArg || 7);
const iters = Number(itersArg || 10);
const queue = readFileSync(queuePath, "utf8");
const lines = cold ? [] : readFileSync(linesPath, "utf8").split("\n").filter((l) => l !== "");
const enc = new TextEncoder();
// The queue text with one integer past 2^53 (the first `queued_at`).
const queueBig = queue.replace(/"queued_at":[0-9]+/, '"queued_at":9007199254740993');
const parsed = new Map();
if (!cold) for (const s of [queue, ...lines]) parsed.set(s, JSON.parse(s));
const loneEscape = /\\u[dD][89abAB][0-9a-fA-F]{2}(?!\\u[dD][c-fC-F])|(?<!\\u[dD][89abAB][0-9a-fA-F]{2})\\u[dD][c-fC-F]/;
const digits16 = /[0-9]{16}/;
// A raw lone surrogate, as isWellFormed finds one.
const loneRaw = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/;

// Counts outside strings in a text JSON.parse accepted: keys (each `:`),
// number tokens with `.`, `e` or `E`, and the deepest nesting. It also keeps
// the integer tokens of 16 digits or more (`big`: their double to their
// text) and the values of the fraction or exponent tokens that are whole
// numbers (`whole`, as `2.0`), which the walk checks integers against.
function lexCounts(s) {
  const n = s.length;
  let i = 0, keys = 0, frac = 0, depth = 0, deepest = 0;
  const big = new Map(), whole = new Set();
  const ended = (start, end, marked) => {
    if (marked) {
      frac++;
      const v = Number(s.slice(start, end));
      if (Number.isInteger(v)) whole.add(v);
    } else if (end - start >= 16) {
      const text = s.slice(start, end);
      const v = Number(text);
      const had = big.get(v);
      big.set(v, had === undefined || had === text ? text : null);
    }
  };
  for (;;) {
    const q = s.indexOf('"', i);
    const gapEnd = q < 0 ? n : q;
    let start = -1, marked = false;
    for (let k = i; k < gapEnd; k++) {
      const c = s.charCodeAt(k);
      if ((c >= 48 && c <= 57) || c === 45 || c === 43) { if (start < 0) start = k; continue; }
      if (start >= 0 && (c === 46 || c === 101 || c === 69)) { marked = true; continue; }
      if (start >= 0) { ended(start, k, marked); start = -1; marked = false; }
      if (c === 58) keys++;
      else if (c === 91 || c === 123) { depth++; if (depth > deepest) deepest = depth; }
      else if (c === 93 || c === 125) depth--;
    }
    if (start >= 0) ended(start, gapEnd, marked);
    if (q < 0) break;
    // The closing quote: the next `"` after an even run of backslashes.
    let j = q + 1;
    for (;;) {
      const k = s.indexOf('"', j);
      let b = k - 1;
      while (s.charCodeAt(b) === 92) b--;
      if (((k - 1 - b) & 1) === 0) { i = k + 1; break; }
      j = k + 1;
    }
  }
  return { keys, frac, deepest, big, whole };
}

// `lx`, where given, is lexCounts' result: an integer past 2^53 - 1 stands
// when exactly one long token has its double (`big`), and an integer that
// equals a whole fraction or exponent token's value is a clash (an int
// field can't tell `2` from `2.0`; here every integer is taken as one).
function walkCounts(v, lx) {
  const st = { keys: 0, frac: 0, unsafe: 0, clash: 0, deepest: 0 };
  const walk = (x, depth) => {
    if (typeof x === "number") {
      if (!Number.isFinite(x)) st.unsafe++;
      else if (!Number.isInteger(x)) st.frac++;
      else if (!Number.isSafeInteger(x)) { if (!lx || typeof lx.big.get(x) !== "string") st.unsafe++; }
      else if (lx && lx.whole.size > 0 && lx.whole.has(x)) st.clash++;
      return;
    }
    if (typeof x !== "object" || x === null) return;
    const d = depth + 1;
    if (d > st.deepest) st.deepest = d;
    if (Array.isArray(x)) { for (let i = 0; i < x.length; i++) walk(x[i], d); return; }
    let c = 0;
    for (const k in x) { c++; walk(x[k], d); }
    st.keys += c;
  };
  walk(v, 0);
  return st;
}

// The guard's success path: true when JSON.parse's value can stand.
function guardAll(s, wellFormedByRegex) {
  if (wellFormedByRegex ? loneRaw.test(s) : !s.isWellFormed()) return false;
  let v;
  try { v = JSON.parse(s); } catch { return false; }
  if (loneEscape.test(s)) return false;
  const lx = lexCounts(s);
  const w = walkCounts(v, lx);
  return lx.keys === w.keys && w.unsafe === 0 && w.clash === 0 && w.deepest <= 512;
}

// Duplicate keys found directly: each open object's keys in a Set.
function dupSets(s) {
  const n = s.length;
  const stack = [];
  let i = 0, repeats = 0;
  let lastString = -1, lastEnd = -1;
  for (;;) {
    const q = s.indexOf('"', i);
    const gapEnd = q < 0 ? n : q;
    for (let k = i; k < gapEnd; k++) {
      const c = s.charCodeAt(k);
      if (c === 123) stack.push(new Set());
      else if (c === 91) stack.push(null);
      else if (c === 93 || c === 125) stack.pop();
      else if (c === 58 && lastEnd >= 0) {
        let key = s.slice(lastString + 1, lastEnd - 1);
        if (key.indexOf("\\") >= 0) key = JSON.parse(s.slice(lastString, lastEnd));
        const set = stack[stack.length - 1];
        if (set.has(key)) repeats++; else set.add(key);
        lastEnd = -1;
      }
    }
    if (q < 0) break;
    let j = q + 1;
    for (;;) {
      const k = s.indexOf('"', j);
      let b = k - 1;
      while (s.charCodeAt(b) === 92) b--;
      if (((k - 1 - b) & 1) === 0) { lastString = q; lastEnd = k + 1; i = k + 1; break; }
      j = k + 1;
    }
  }
  return repeats;
}

const steps = {
  json_parse: (s) => (typeof JSON.parse(s) === "object" ? 1 : 0),
  utf8_encode: (s) => enc.encode(s).length,
  well_formed: (s) => (s.isWellFormed() ? 1 : 0),
  lone_raw_re: (s) => (loneRaw.test(s) ? 1 : 0),
  re_lone_escape: (s) => (loneEscape.test(s) ? 1 : 0),
  re_digits16: (s) => (digits16.test(s) ? 1 : 0),
  lex_counts: (s) => lexCounts(s).keys,
  walk_only: (s) => walkCounts(parsed.get(s)).keys,
  guard_all: (s) => (guardAll(s) ? 1 : 0),
  guard_bigint: (s) => (guardAll(s === queue ? queueBig : s) ? 1 : 0),
  dup_sets: (s) => dupSets(s),
  reviver_plain: (s) => (typeof JSON.parse(s, (k, v) => v) === "object" ? 1 : 0),
  reviver_source: (s) => {
    let n = 0;
    JSON.parse(s, (k, v, ctx) => { if (typeof v === "number" && ctx && ctx.source) n += ctx.source.length; return v; });
    return n;
  },
};

// First calls in a fresh process, each on a string the engine has not seen
// (decoded from the file's bytes), in microseconds:
// --cold-guard: guard_all three times, isWellFormed's form, then the regex's;
// --cold-parts: isWellFormed, the raw lone-surrogate regex and JSON.parse,
// each twice, on two fresh strings.
if (cold) {
  const bytes = readFileSync(queuePath);
  const fresh = () => bytes.toString("utf8");
  const time = (f) => { const t = process.hrtime.bigint(); const r = f(); return [Number(process.hrtime.bigint() - t) / 1000, r]; };
  const out = [];
  if (cold === "--cold-guard") {
    for (const k of [1, 2, 3]) { const s = fresh(); const [us, ok] = time(() => guardAll(s, false)); out.push(`guard_wf${k}=${us.toFixed(1)}:${ok}`); }
    for (const k of [1, 2, 3]) { const s = fresh(); const [us, ok] = time(() => guardAll(s, true)); out.push(`guard_re${k}=${us.toFixed(1)}:${ok}`); }
  } else {
    for (const k of [1, 2]) { const s = fresh(); const [us, ok] = time(() => s.isWellFormed()); out.push(`well_formed${k}=${us.toFixed(1)}:${ok}`); }
    for (const k of [1, 2]) { const s = fresh(); const [us, ok] = time(() => !loneRaw.test(s)); out.push(`lone_raw_re${k}=${us.toFixed(1)}:${ok}`); }
    for (const k of [1, 2]) { const s = fresh(); const [us, ok] = time(() => typeof JSON.parse(s)); out.push(`json_parse${k}=${us.toFixed(1)}:${ok}`); }
  }
  console.log(`C ${cold.slice(2)} ${out.join(" ")}`);
  process.exit(0);
}

const median = (xs) => { const ys = xs.slice().sort((a, b) => a - b); return ys[ys.length >> 1]; };
console.log(`node ${process.version} v8 ${process.versions.v8} queue_units ${queue.length} big_changed ${queueBig !== queue} lines ${lines.length} reps ${reps} iters ${iters}`);
for (const [name, f] of Object.entries(steps)) {
  const qt = [];
  let qcheck = 0;
  for (let r = 0; r <= reps; r++) {
    const t = process.hrtime.bigint();
    for (let k = 0; k < iters; k++) qcheck += f(queue);
    qt.push(Number(process.hrtime.bigint() - t) / 1000 / iters);
  }
  const lt = [];
  let lcheck = 0;
  for (let r = 0; r <= reps; r++) {
    const t = process.hrtime.bigint();
    for (const l of lines) lcheck += f(l);
    lt.push(Number(process.hrtime.bigint() - t) / 1e6);
  }
  console.log(`G queue ${name} cold_us ${qt[0].toFixed(1)} warm_us ${median(qt.slice(1)).toFixed(1)} check ${qcheck}`);
  console.log(`G lines ${name} cold_ms ${lt[0].toFixed(1)} warm_ms ${median(lt.slice(1)).toFixed(1)} check ${lcheck}`);
}
