---
kind: behaviour
fix: none
pr: 40144
---

# Typed JSON codec functions are named by their module, as `typedEncodeTextMe3b0c442n0`

1. What changed. The functions lsc writes for a module's typed JSON calls
   (`json.decode<T>`, `json.encode<T>`, `json.codec<T>()`,
   `json.fields<T>()`, `json.schema<T>()`) used to be numbered across the
   whole program, as `typedEncodeText3`. A later module that asked for a
   type an earlier one had asked for named the earlier module's function.
   Now each module's calls name functions of its own,
   `<stem>M<tag>n<count>`. `<tag>` is the module's 8-hex-digit tag (the
   root's is `e3b0c442`) and `<count>` counts that module's own entries.
   So a library's linked and checked code is the same in every program
   that imports it. lsc/json joins the code two modules share. The typed
   routes' codecs keep the old numbering.
2. What they see. `lsc expand` prints the new names
   (`fn typedDecodeTextMe3b0c442n0(text: str) -> TypedJson0 | DecodeError:`
   where it printed `fn typedDecodeText0(...)`). `--symbols` and other
   symbol listings show them too, and a stripped binary's codec functions
   can come in another order. What a program does, and every message it
   prints, stay the same.
3. Who it hits. Scripts or tests that match codec function names in
   `lsc expand` output or in a symbol listing. In this repo,
   tests/json_typed/codecs/*.txt and tests/compiler_lsc_codecs.rs changed
   in the same PR.
4. What to do. Match the new names, or set `LSC_CODEC_PER_MODULE=off`,
   the kill switch, which numbers them across the program as before in
   what `lsc check`, `lsc build`, `lsc expand` and `lsc fix` link.

## Behaviour change

`lsc expand` and symbol listings name a module's typed JSON codec
functions `<stem>M<tag>n<count>` (as `typedEncodeTextMe3b0c442n0`), each
module's of its own, where they named them `<stem><n>` numbered across the
program (next release). `LSC_CODEC_PER_MODULE=off` gives the old names
in builds and in `lsc expand`.

Not loud: ☑️ only generated names in tool output and symbols change;
source that compiled still compiles and runs the same, so no compile
error can point at it.
