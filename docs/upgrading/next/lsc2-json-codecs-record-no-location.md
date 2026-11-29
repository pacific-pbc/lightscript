---
kind: behaviour
fix: none
pr: 2582
---

# lsc2: a JSON codec's functions name no place in a trace or a stop line

1. What changed. The functions lsc2 writes for `json.encode<T>` and
   `json.decode<T>` (compiler/lsc2/json_codec.lsc) record no location,
   as the hidden built-in modules' functions record none, on native and
   on node. Their lines are lines of the codecs' generated text, not of
   the program, and lsc2 read them as the program's joined lines, so the
   place it named was another file's line, which moved whenever a
   module's slot did.
2. What they see. A heap stop inside a codec names the function that
   called it, or no place, where it named the codec with a wrong file:

   ```
   lsc: out of memory: the heap budget (64 MiB) ran out in lsc::json::typedEncode6 (lsc/json/doc.lsc:4); build with a larger --memory
   lsc: out of memory: the heap budget (64 MiB) ran out in main (main.lsc:12); build with a larger --memory
   ```

   An error trace passes a codec's function without a line for it.
3. Who it hits. Only programs built by lsc2 that use typed JSON and
   stop or print a trace inside a codec. No test, doc or golden output
   in this repository shows such a line; consumers' checkouts were not
   searched, as the line shows only at run time. The Rust lsc is
   unchanged.
4. What to do. Nothing. A trace or stop line that stops at a typed JSON
   call came from its codec.

## Behaviour change

lsc2's heap stop line and error traces no longer name a JSON codec's
functions, whose place named another file's line (this entry's item 1).
The stop line names the codec's caller, or no place.

Not loud: ☑️ the text changes only in a run-time line that already named
a wrong place, which moved with the modules' slots; no compile error can
point at it (ship-speed-s2, Nov 7, with S2b's slot alignment).
