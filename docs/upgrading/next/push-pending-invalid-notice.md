---
kind: behaviour
fix: none
pr: 30164
---

# lsc/push answers a notice that is not one JSON value with a 500 problem, not a broken 200 body

1. What changed. `GET /push/pending` writes the app's notices through `json.encode<Notices>`, each notice as a `json.Raw`. A notice text that is not one JSON value (for example `{"a":`), repeats an object key (`{"a":1,"a":2}`) or nests deeper than encode allows (about 510 levels) used to be joined into the body as given, so the reply was 200 with invalid JSON. It is now refused. A valid notice is written byte for byte as before; only whitespace around a whole notice is dropped.
2. What they see.

   ```
   500 application/problem+json
   {"type":"about:blank","title":"Internal Server Error","status":500,"detail":"the app's notice is not one JSON value","code":"invalid_notice"}
   ```

   A notice nested too deep gets the same problem with the detail `the app's notices do not encode`.

3. Who it hits. An app whose `answer(p, mount, routed, owner): device => notices` block returns a text that is not valid JSON, repeats a key or nests too deep; project N's block returns JSON objects.
4. What to do. Send a notice that is one JSON value, with no repeated object key.

## Behaviour change

The code compiles unchanged. A hook that returned text that is not one JSON value, repeats an object key or nests deeper than about 510 levels got a 200 (a body the service worker could not parse, where the text was not JSON); it now gets the 500 above, so look for notices built by hand or by string joining.

Not loud: ☑️ whether a notice is one JSON value is a run-time answer to the app's own text, which no compile error can see.
