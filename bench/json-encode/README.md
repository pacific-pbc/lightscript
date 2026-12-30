# json.encode<T> against the same text written by hand

`encode.lsc` encodes synthetic values many times each. It times the derived encoder against a hand-written concatenation or splice of the same text.

- `beat` is a struct of eleven ints, shaped like a model router's heartbeat reply in a large program. It is the case where hand concatenation used to win.
- `mixed` holds strings, ints, bools, a list of strings and a list of structs, shaped like part of the router's status page.
- `reply` is an op reply whose result is JSON text already, shaped like a browser session reply in a large program. It encodes the result as a `json.Raw` member, made once with `Raw.of`, and compares that with today's splice: the envelope encoded, then the result's text spliced in by hand. `Raw.of` gets a line of its own, since a program that holds its result as text pays for it on every reply.
- `encodeRaw reply` makes the result per reply from a typed value. It compares `json.encodeRaw<T>`, which proves the result with no scan, against encoding the result and splicing it. That is the move that program made: its session service's write results returning `json.Raw`.
- `encodeRaw page reply` is the same for a result that holds the page's own JSON as a `json.Raw` member, proved once with `Raw.of`, as a click's does. Such a type can fail to encode; `encodeRaw` proves its text from the member's proof, where before it scanned the whole result again with `Raw.of`.

Codec and hand alternate within each round, and which one goes first alternates between rounds. Each ms line gives the median over the rounds in milliseconds, with every round listed after it. Before timing, the bench exits 1 if the codec's text and the hand text differ. It reads no file, network or credential.

```sh
lsc run bench/json-encode/encode.lsc -- 9 100000 50000 100000
```

Run it on a build host, with the host's load noted. There is no pass or fail threshold. Compare codec with hand for one compiler, and one compiler with another on the same host.

Rounds are timed in ns. Each ms line is followed by an `ns` line with the same rounds in ns, codec first, for example `ns encodeRaw reply x100000: codec 77412345/…, splice 61234567/…`. `Raw.of` has `ns Raw.of x100000: <rounds>`. The ms values are each round's ns divided down to whole ms, so they can differ by 1 ms from the whole-ms clock this used before.

The `ns` lines are meant for a program that reads this bench's output: a regression watch can judge a 3% change on raw ns rounds, where a whole-ms round of tens of ms moves in steps of 1% or more, too coarse to settle a 3% change against a 1% noise bar. Such a reader depends on the `ns` lines' format and the row names, so a change to either needs the reader changed with it. Such a watch would only warn. It would be a monitor, not an acceptance bar: a change that makes a row slower is still judged by the usual no-slower bar in review.

## Why it is here

A maintainer measured the heartbeat at 60 ms with the codec and 49 ms by hand, per 100,000 encodes on a PR host. The derived encoder appended one member at a time. Each `+` with a call in it took lsc's general append (`appendedText`), not the summed chain (`chainTakes`). The derived encoder now writes a run of string, int and bool members as one chain, with each call's value bound first. lib/json's later encoder work must keep that win, so this bench is the check (for example, for a table-driven encoder).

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

## Small flat structs (`flat.lsc`)

`flat.lsc` times `json.encode<T>` of two small structs against the hand JSON they replaced in Note's MCP client. `listToolsParams` has one optional string. `cancelledNotice` has two strings and a nested struct of an int and a string. Before any timing it makes 312 checks, `hand B`, `typed` and `hand interp` against the hand form over 13 cursors and 91 id and reason pairs, covering escapes, NUL, controls, U+2028, non-ASCII and the int bounds, and it exits 1 on any difference or on a check count other than 312. Each round runs every variant once, in a seeded random order, and times each call alone. `hand B` is a second copy of the hand form: the A/A pair whose spread is the noise. It prints p50, p90, p99 and p99.9 in ns.

```sh
lsc build bench/json-encode/flat.lsc -o /tmp/flat && /tmp/flat 40000 5000 1001
lsc build --target node --main bench/json-encode/flat.lsc -o /tmp/flat.mjs && node /tmp/flat.mjs 40000 5000 1001
```

To compare compilers, build both and run them in turn on one host, swapping which goes first each round.

Why it is here: the derived entry of a struct that can't fail wrote through `typedSureOut`, one append per member, at about 1.5 to 2 times the hand JSON's cost natively. A flat struct's entry (json_codec.lsc, `codecFlatDepth`: every member written is a string, an int, a bool or another flat struct; no `@check`, `@extra`, `group:` or `shape: array`; at most 64 leaves) is now one interpolation built from the same member plan as the append encoder (`codecMemberPlan`), so it writes the same bytes.

Measured Dec 25, 2026 on a 4-core build host (load 13 falling to 9 during the run). The branch at 6f11c219ef4b was against main's lsc db0478f3, which is 5 commits behind the branch's base and has none of them in the codecs, lib/json or the runtime. There were 4 rounds, swapping which went first each round; p50 / p99 in ns across the 4 rounds:

| site, target | hand (A/A: hand B) | typed, main | typed, branch |
|---|---|---|---|
| listToolsParams, native | 100–120 / 120–340 (90–120 / 120–331) | 160–200 / 191–570 | 70–71 / 91 |
| cancelledNotice, native | 150–151 / 161–261 (150–151 / 161–251) | 311–320 / 331–471 | 110 / 120 |
| listToolsParams, node | 501–520 / 1492–1582 (500–511 / 1491–1573) | 551–570 / 1612–1794 | 531–541 / 1572–1623 |
| cancelledNotice, node | 470–481 / 1473–1553 (461–481 / 1462–1562) | 962–972 / 2184–2323 | 851–862 / 2013–2063 |

Natively the typed call is now faster than the hand JSON (its `+` chain). Under node it is no slower than main's typed call at p50 or p99. It is still slower than hand JSON for `cancelledNotice`, which stays an open issue. In the same runs, `encode.lsc`'s `beat` (eleven ints, now flat) took 14 ms with the branch against 51 ms with main, beside 48 ms by hand. The cases that are not flat (`mixed`, `reply`, `encodeRaw`) timed the same with both compilers. A rerun at fd8010f82085, after the Raw depth and JS `quote` changes (a shared 8-core build host at load 92 to 110), gave the same picture natively (typed 71 to 80 and 110 to 120 against hand 100 and 150 to 160) and under node at p50 for `cancelledNotice`; its node p99s were mixed. A low-contention rerun of the same runtime (8 reserved cores on a quiet 48-core build host, load about 9.5) had typed below main at p50 in every pair, and at p99 in every node pair and in 7 of 8 native pairs.
