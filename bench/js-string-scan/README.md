# js-string-scan

The node micro-bench behind a fix to the String methods that take offsets
on node: `sliceChars` at every offset of a 10,350-character ASCII text and
a 9,100-character text with astral characters, an `indexOf(from:)` loop,
`split`, `slice` at rising byte offsets and a `contains` miss over 1 MB. It
runs two rounds and prints each case's milliseconds and a result count,
which must match between the two builds compared.

Run, on a host with node, alternating the two builds and noting the load:

    lsc build --target node --main bench/js-string-scan/main.lsc -o /tmp/jss.mjs
    /usr/bin/time -f "maxrss %M KB" node /tmp/jss.mjs

`--main` matters: without it `--target node` makes a library that never
runs `main` (bench/efficiency/README.md).

The fix's numbers, node v26.4.0: `sliceChars`
over the ASCII text 1,704 to 1,733 ms before and 3 to 7 ms after; over the
astral text 1,615 to 1,637 ms before and 9 to 10 ms after.
