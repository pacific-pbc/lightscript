---
kind: break
fix: none
pr: 28111
---

# `json.quote` and every JSON writer escape controls with lower-case hex: `\u001b`, not `\u001B`

1. **What changed.** `json.quote`, and so `json.encode<T>`, `JsonWriter`
   and everything else in lsc/json that writes a string, writes a control
   character without a one-letter escape as `\u00xx` in lower-case hex,
   as serde_json, Python and Go do. `json.jcsString` is
   now `json.quote` itself; its text, already lower case, is unchanged,
   so lib/crdt's hashes are unchanged.
2. **What they see.** Text that held `\u001B` (ESC), `\u000B`, `\u001F`
   and the like now holds `\u001b`, `\u000b`, `\u001f`. A JSON reader
   reads both the same; only code that compares the text byte for byte
   sees the change.
3. **Who it hits.** Tests that expect upper-case hex in text made with
   `json.quote`. In LightScript that is lib/json's own tests,
   the pins that compare another quoter with `json.quote`
   (compiler/lsc2/json_quoters.test.lsc, lib/jsonpath, lib/http and
   lib/log's tests, and the tests of two tools), and the secret registry's
   JSON needle (runtime/secrets.lsc, its node copy in
   compiler/lsc2/carried/jsgen-runtime-bytes.js, and tests/secret_registry.rs),
   all fixed in this PR; the needle had to follow, or a secret holding
   such a byte, written through lsc/json, would no longer be scrubbed. A sweep of our downstream projects on
   Nov 26 found seven test expectations in two projects (three in one
   host test, four in four test files of another) and none elsewhere.
   One downstream project's own `serdeQuote` can become `json.quote`.
4. **What to do.** Change the expected `\u00XX` to lower case. To land
   before the pin moves, accept both forms.
