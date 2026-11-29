// The baseline for main.lsc (README.md): the engine's own JSON.parse of the
// text main.lsc wrote, then a plain walk that checks and copies each entry,
// timed per round in microseconds (round 0 is the first call).
//   node bench/json-queue-decode/native.mjs q.json 9
import { readFileSync } from "node:fs";
const text = readFileSync(process.argv[2], "utf8");
const rounds = Number(process.argv[3] || 7);
const us = (t) => Number(process.hrtime.bigint() - t) / 1000;
const walk = (v) => {
  const out = [];
  for (const e of v.entries) {
    if (typeof e.key !== "string" || typeof e.payload.body !== "string" || !Number.isSafeInteger(e.queued_at)) throw new Error("bad");
    out.push({ key: e.key, group: e.group, fingerprint: e.fingerprint, payload: { path: e.payload.path, body: e.payload.body }, queued_at: e.queued_at, next_at: e.next_at });
  }
  return { owner: v.owner, entries: out };
};
for (let r = 0; r < rounds; r++) {
  let t = process.hrtime.bigint();
  const v = JSON.parse(text);
  const p = us(t);
  t = process.hrtime.bigint();
  const w = walk(v);
  console.log(`native round ${r} parse=${p.toFixed(0)} walk=${us(t).toFixed(0)} entries=${w.entries.length}`);
}
