# js-json-quote

The node micro-bench of `json.quote` (lib/json/quote.js.lsc): plain
ASCII, mixed text with some escapes and non-ASCII, and escape-dense text
(quotes, backslashes, control characters and DEL only), each quoted 20
times per round, three rounds. Each line gives the time, the output's
total bytes and a digest of the last output, so two builds' lines can be
compared for both speed and bytes.

Run, on a host with node, alternating two builds and noting the load:

    lsc build --target node --main bench/js-json-quote/main.lsc -o /tmp/jq.mjs
    node /tmp/jq.mjs

`--main` matters: without it `--target node` makes a library that never
runs `main`. Natively: `lsc run bench/js-json-quote/main.lsc`.

tests/bench_js_string_scan.rs builds it for node in CI (`--main`) beside
bench/js-string-scan.
