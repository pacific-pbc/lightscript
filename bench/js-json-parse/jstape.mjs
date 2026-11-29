// A prototype of what a hand-written JS tape scanner (a runtime intrinsic
// for lib/json's jsonTape on JS targets) would cost: it scans the JS string
// itself (UTF-16 units, byte offsets kept as it goes, so no TextEncoder),
// validates as jsonTape does (strings, escapes, control bytes, numbers,
// literals, nesting), and writes the same 9 fields a node. Three node
// layouts: plain objects of numbers, objects of BigInts (as lsc's JsonNode
// struct holds them today), and one Int32Array tape.
import { readFileSync } from "node:fs";
const [path, repsArg] = process.argv.slice(2);
const reps = Number(repsArg || 7);
const lines = readFileSync(path, "utf8").split("\n").filter((l) => l !== "");

function fail(at, msg) { throw new Error(msg + " at " + at); }
function tape(s, emit) {
  const n = s.length;
  let i = 0, b = 0; // UTF-16 index, UTF-8 byte offset
  const stack = []; // [node, object, count]
  let top = -1, topObj = false, topCount = 0, state = 0, need = true, ks = 0, ke = 0, count = 0;
  const ws = () => { while (i < n) { const c = s.charCodeAt(i); if (c !== 32 && c !== 9 && c !== 10 && c !== 13) break; i++; b++; } };
  const str = () => { // at the opening quote
    i++; b++;
    for (;;) {
      if (i >= n) fail(b, "unterminated string");
      const c = s.charCodeAt(i);
      if (c === 34) { i++; b++; return; }
      if (c < 32) fail(b, "control");
      if (c === 92) {
        const e = s.charCodeAt(i + 1);
        if (e === 117) { for (let k = 2; k < 6; k++) { const h = s.charCodeAt(i + k); if (!((h >= 48 && h <= 57) || (h >= 65 && h <= 70) || (h >= 97 && h <= 102))) fail(b, "hex"); } i += 6; b += 6; continue; }
        if (e === 34 || e === 92 || e === 47 || e === 98 || e === 102 || e === 110 || e === 114 || e === 116) { i += 2; b += 2; continue; }
        fail(b, "escape");
      }
      if (c < 0x80) { i++; b++; }
      else if (c < 0x800) { i++; b += 2; }
      else if (c >= 0xd800 && c <= 0xdbff) { i += 2; b += 4; }
      else { i++; b += 3; }
    }
  };
  const digits = () => { while (i < n) { const d = s.charCodeAt(i); if (d < 48 || d > 57) break; i++; b++; } };
  ws();
  for (;;) {
    if (need) {
      if (i >= n) fail(b, "value");
      const start = b; const c = s.charCodeAt(i); let tag = 0;
      if (c === 34) { tag = 3; str(); }
      else if (c === 91 || c === 123) { tag = c === 91 ? 4 : 5; i++; b++; }
      else if (c === 45 || (c >= 48 && c <= 57)) {
        tag = 2; if (c === 45) { i++; b++; }
        const f = s.charCodeAt(i);
        if (f === 48) { i++; b++; } else if (f >= 49 && f <= 57) digits(); else fail(b, "digit");
        if (s.charCodeAt(i) === 46) { i++; b++; const f2 = s.charCodeAt(i); if (!(f2 >= 48 && f2 <= 57)) fail(b, "frac"); digits(); }
        const e = s.charCodeAt(i);
        if (e === 69 || e === 101) { i++; b++; const g = s.charCodeAt(i); if (g === 43 || g === 45) { i++; b++; } const h = s.charCodeAt(i); if (!(h >= 48 && h <= 57)) fail(b, "exp"); digits(); }
      } else if (s.startsWith("null", i)) { i += 4; b += 4; }
      else if (s.startsWith("true", i)) { tag = 1; i += 4; b += 4; }
      else if (s.startsWith("false", i)) { tag = 1; i += 5; b += 5; }
      else fail(b, "value");
      const index = count++;
      const slot = top >= 0 ? topCount : 0;
      if (top >= 0) { state = 1; topCount++; }
      emit(index, tag, start, b, index + 1, 0, ks, ke, top, slot);
      if (tag >= 4) {
        if (stack.length >= 512) fail(b, "depth");
        stack.push([top, topObj, topCount, state]);
        top = index; topObj = tag === 5; topCount = 0; state = 0;
      }
      ks = 0; ke = 0; need = false;
    } else {
      ws();
      if (top < 0) { if (i !== n) fail(b, "after"); return count; }
      const c = s.charCodeAt(i);
      if (c === (topObj ? 125 : 93) && state !== 2) {
        i++; b++;
        emit.close(top, b, count, topCount);
        const f = stack.pop(); top = f[0]; topObj = f[1]; topCount = f[2]; state = f[3];
        continue;
      }
      if (state === 1) { if (c !== 44) fail(b, "comma"); i++; b++; state = 2; continue; }
      if (topObj) {
        if (c !== 34) fail(b, "key"); ks = b; str(); ke = b; ws();
        if (s.charCodeAt(i) !== 58) fail(b, "colon"); i++; b++; ws();
      }
      need = true;
    }
  }
}

const layouts = {
  objects_number: () => { let total = 0; for (const l of lines) { const nodes = []; const emit = (k, tag, start, end, next, cnt, ks, ke, parent, slot) => { nodes.push({ tag, start, end, next, count: cnt, key_start: ks, key_end: ke, parent, slot }); }; emit.close = (k, end, next, cnt) => { const o = nodes[k]; nodes[k] = { ...o, end, next, count: cnt }; }; total += tape(l, emit); } return total; },
  objects_bigint: () => { let total = 0; const B = BigInt; for (const l of lines) { const nodes = []; const emit = (k, tag, start, end, next, cnt, ks, ke, parent, slot) => { nodes.push({ tag: B(tag), start: B(start), end: B(end), next: B(next), count: B(cnt), key_start: B(ks), key_end: B(ke), parent: B(parent), slot: B(slot) }); }; emit.close = (k, end, next, cnt) => { const o = nodes[k]; nodes[k] = { ...o, end: B(end), next: B(next), count: B(cnt) }; }; total += tape(l, emit); } return total; },
  int32_tape: () => { let total = 0; let t = new Int32Array(9 * 64); for (const l of lines) { const emit = (k, tag, start, end, next, cnt, ks, ke, parent, slot) => { if ((k + 1) * 9 > t.length) { const u = new Int32Array(t.length * 2); u.set(t); t = u; } const o = k * 9; t[o] = tag; t[o + 1] = start; t[o + 2] = end; t[o + 3] = next; t[o + 4] = cnt; t[o + 5] = ks; t[o + 6] = ke; t[o + 7] = parent; t[o + 8] = slot; }; emit.close = (k, end, next, cnt) => { const o = k * 9; t[o + 2] = end; t[o + 3] = next; t[o + 4] = cnt; }; total += tape(l, emit); } return total; },
  json_parse: () => { let total = 0; for (const l of lines) { if (typeof JSON.parse(l) === "object") total++; } return total; },
};
console.log(`node ${process.version} lines ${lines.length}`);
for (const [name, f] of Object.entries(layouts)) {
  const times = []; let check = 0;
  for (let r = 0; r <= reps; r++) { const t0 = process.hrtime.bigint(); check = f(); times.push(Number(process.hrtime.bigint() - t0) / 1e6); }
  const warm = times.slice(1).sort((a, b) => a - b);
  console.log(`JT ${name} cold_ms ${times[0].toFixed(1)} warm_median_ms ${warm[warm.length >> 1].toFixed(1)} check ${check}`);
}
