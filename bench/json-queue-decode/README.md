# json.decode<T> of a page's saved send queue, on node

`main.lsc` builds the text lsc/outbox saves for a page's send queue at its
cap (`outbox.saved_max_units`, 131,072 UTF-16 units): 97 sends with
1,000-unit bodies, as tests/dom_queue/measure.dom.lsc fills it. Each body
is itself JSON text, so each holds escaped quotes near its start. It then
times, each round, in microseconds:

- `parse`: `json.parse` alone;
- `decodedoc`: `json.decodeDoc<outbox.Saved>` of that `Doc`, the typed walk;
- `decode`: `json.decode<outbox.Saved>`, the two together;
- `restore`: `outbox.restore`, what `page.loadQueue` runs after its
  storage read.

Round 0 is each step's first call in the process (its compile included);
the later rounds are warm. `native.mjs` times the same text through the
engine's own `JSON.parse`, and a plain walk that checks and copies each
entry, as the baseline. It reads no network or credential, and writes the
text to the file its second argument names.

Run it on a build host, alternating the two builds compared, with the load
beside each round:

```sh
lsc build --target node --main -o q.mjs bench/json-queue-decode/main.lsc
for r in 1 2 3; do echo "load $(cut -d' ' -f1 /proc/loadavg)"; node q.mjs 9 q.json; done
node bench/json-queue-decode/native.mjs q.json 9
```

There is no pass or fail threshold. Compare one lib/json with another on
the same host, and each with `native.mjs`.

## Why it is here

A page reads its queue back with `page.loadQueue` before each claim. At
the cap, with Chrome's CPU slowed 4 times, that read took 83 to 105 ms,
nearly all of it this decode, against about 1 ms for `JSON.parse` and a
walk of the same text in the same page. On JS each byte lib/json read in
`jsonDecode`, `jsonKeyIs` and `jsonScanString` was a `bigint` index and
a chain of runtime calls. Those loops now read `bytes[i]` under proven
bounds with number indexes (scan.js.lsc for the string scan, since
native keeps its 4-byte words). This bench keeps that measured.
