---
kind: new
fix: lsc fix
pr: 21585
---

# `lsc fix` destructures more tuple parts: closures of several parameters, binds of one part, and tuple parameters (`closure-tuple-parts`, `tuple-part-binds`, `tuple-param-parts`)

1. What changed. `pair.0` is a parse error ("tuple parts are read by
   destructuring"), and `lsc fix` wrote only a closure of one parameter
   on one line, `p => p.0`. It now also writes:
   - a closure of several parameters, on one line or with its body on the
     lines under its `=>`: `(a, b) => b.1.compare(a.1)` is
     `((_, second_a), (_, second_b)) => second_b.compare(second_a)`; a
     parameter read whole, as `sum` in `(sum, p) => sum + p.1`, stays;
   - a statement that binds one part, `n = result.0`, as
     `(n, _) = result`, with the same tuple's binds on the lines right
     after it joined: `n = result.0` then `r = result.1` is
     `(n, r) = result`; a `let` goes where nothing writes the name with
     `now`;
   - a function's tuple parameter that its body reads only by parts,
     `fn cmp(a: (int, int), b: (int, int)) -> int:`, destructured on the
     body's first line, `(first_a, second_a) = a`.
   Each pattern has a name for each part up to the highest one read, at
   least two (the declared type's count for a parameter), so a tuple with
   more parts is a check error at the pattern, never a silent change.
   The `.0` help under `pair?.0`, and the error "tuple destructuring needs
   a tuple" for a tuple that may be `null`, now say to take the `null`
   out first.
2. What they see. `lsc fix` reports the rule it used. A form it can't
   prove keeps the `.0` error: a parameter read whole and by parts, a
   closure body it cannot find the end of, a `let` written again with
   `now`, or a part that is not the bind's whole value.
3. Who it hits. Nobody's working program: each file it changes failed to
   parse.
4. What to do. Run `lsc fix <file>`.
