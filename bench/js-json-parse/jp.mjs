// JSON.parse baselines on jsonbench's input, in one node process.
// cold: the first pass of each step (as jsonbench's one pass is);
// warm: median of the next passes.
import { readFileSync } from "node:fs";
const [path, repsArg] = process.argv.slice(2);
const reps = Number(repsArg || 7);
const source = readFileSync(path, "utf8");
const lines = source.split("\n").filter((l) => l !== "");
const enc = new TextEncoder();
const steps = {
  json_parse: () => { let n = 0; for (const l of lines) { const v = JSON.parse(l); if (typeof v === "object") n++; } return n; },
  json_parse_stringify: () => { let n = 0; for (const l of lines) { const v = JSON.parse(l); n += JSON.stringify(v).length; } return n; },
  encode_utf8: () => { let n = 0; for (const l of lines) n += enc.encode(l).length; return n; },
  json_parse_reviver_source: () => { let n = 0; for (const l of lines) { JSON.parse(l, (k, v, ctx) => { if (ctx && ctx.source) n += ctx.source.length; return v; }); } return n; },
};
console.log(`node ${process.version} v8 ${process.versions.v8} lines ${lines.length} bytes ${Buffer.byteLength(source)}`);
for (const [name, f] of Object.entries(steps)) {
  const times = [];
  let check = 0;
  for (let r = 0; r <= reps; r++) {
    const t = process.hrtime.bigint();
    check = f();
    times.push(Number(process.hrtime.bigint() - t) / 1e6);
  }
  const cold = times[0];
  const warm = times.slice(1).sort((a, b) => a - b);
  console.log(`JP ${name} cold_ms ${cold.toFixed(1)} warm_median_ms ${warm[warm.length >> 1].toFixed(1)} warm_min_ms ${warm[0].toFixed(1)} check ${check}`);
}
