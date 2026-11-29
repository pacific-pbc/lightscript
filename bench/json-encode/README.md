# json.encode<T> against the same text written by hand

`encode.lsc` encodes two synthetic values many times each. It times the derived encoder against a hand-written concatenation of the same text.

- `beat` is a struct of eleven ints, shaped like a model router's heartbeat reply in a large program. It is the case where hand concatenation used to win.
- `mixed` holds strings, ints, bools, a list of strings and a list of structs, shaped like part of the router's status page.
- `reply` is an op reply whose result is JSON text already, shaped like a browser session reply in a large program. It encodes the result as a `json.Raw` member, made once with `Raw.of`, and compares that with today's splice: the envelope encoded, then the result's text spliced in by hand. `Raw.of` gets a line of its own, since a program that holds its result as text pays for it on every reply.
- `encodeRaw reply` makes the result per reply from a typed value. It compares `json.encodeRaw<T>`, which proves the result with no scan, against encoding the result and splicing it. That is the move that program made: its session service's write results returning `json.Raw`.
- `encodeRaw page reply` is the same for a result that holds the page's own JSON as a `json.Raw` member, proved once with `Raw.of`, as a click's does. Such a type can fail to encode; `encodeRaw` proves its text from the member's proof, where before it scanned the whole result again with `Raw.of`.

Codec and hand alternate within each round, and which one goes first alternates between rounds. Each line gives the median over the rounds in milliseconds, with every round listed after it. Before timing, the bench exits 1 if the codec's text and the hand text differ. It reads no file, network or credential.

```sh
lsc run bench/json-encode/encode.lsc -- 9 100000 50000 100000
```

Run it on a build host, with the host's load noted. There is no pass or fail threshold. Compare codec with hand for one compiler, and one compiler with another on the same host.

## Why it is here

A maintainer measured the heartbeat at 60 ms with the codec and 49 ms by hand, per 100,000 encodes on a PR host. The derived encoder appended one member at a time. Each `+` with a call in it took lsc2's general append (`appendedText`), not the summed chain (`chainTakes`). The derived encoder now writes a run of string, int and bool members as one chain, with each call's value bound first. lib/json's later encoder work must keep that win, so this bench is the check (for example, for a table-driven encoder).

## Under node

`node.lsc` encodes a 3,000-row list (about 289 KB) 200 times. Build it for node and time the whole process, alternating two builds on one host with the load beside each round. Build `/tmp/old.mjs` the same way with the lsc you compare against, then:

```sh
lsc build --target node --main -o /tmp/new.mjs bench/json-encode/node.lsc
for r in 1 2 3 4 5 6; do for v in old new; do
  l=$(cut -d' ' -f1 /proc/loadavg); s=$(date +%s%N); node /tmp/$v.mjs >/dev/null
  e=$(date +%s%N); echo "round $r $v: $(( (e-s)/1000000 )) ms, load $l"
done; done
```

Why it is here: the JS runtime's `$strRepeat` used to UTF-8-encode the whole output of each `json.encode` (its closing `repeat(1)`) only to check the 2 GiB stop, which made derived writers 8 to 20% slower than hand-built ones under node.
