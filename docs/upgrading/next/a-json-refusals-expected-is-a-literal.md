---
kind: break
fix: none
pr: 21642
---

# A `json.Refusal`'s `expected:` is a string literal or a constant

From the model declaration design (its rule 1).

1. What changed. A model's struct `@check` builds its `json.Refusal`
   when it runs, so its `expected` text could hold anything the check
   computed, a value it revealed from a `Secret` included, and every
   client that reads the problem or the 4xx body would see it. The
   compiler now refuses a `json.Refusal(...)` whose `expected:` is not a
   string literal or a constant whose value is one, at the argument: an
   `f'...'`, a `+` or a call is refused, and so is a spread's
   (`json.Refusal(...r, expected: x)`) and an assignment
   (`now r.expected = x`).
2. What they see.

   ```
   error: `json.Refusal`'s `expected:` is a string literal or a constant whose value is one: it is the text every client reads in the problem, and a text built when the check runs could carry a value the check read
     help: name the rule, not the value, as in `expected: "an end at or after the start"`: the problem's path already says where
   ```
3. Who it hits. A struct check that builds its text, as `expected: "a
   port other than " + p.port.text()`. A search of LightScript
   and two downstream projects (Nov 24) found only
   tests/json_typed/model_secret_encode.lsc, which built its texts on
   purpose to test the secret routing, and now writes literals.
4. What to do. Write the rule as a literal noun phrase for what is
   accepted, as `expected: "an end at or after the start"`, or a
   `const`. `lsc fix` does not rewrite it: the text must be written again
   by hand.
