---
kind: new
fix: lsc fix
pr: 20118
---

# Tuple patterns in a closure's parameter, a `for` head and a waited tuple (`closure-tuple-parts`)

1. What changed. Destructuring, the one way to read a tuple's parts, now binds in three more places:
   - a closure's parameter: `ps.sortedBy(((name, _)) => name)`, and `(total, (_, n)) => total + n`;
   - a `for` head's part after its first name: `for i, (k, v) in xs.enumerate():`;
   - a waited tuple: `(a, b) <= f()`.
   `pair.0` is still an error, and its help now shows the closure form too. `lsc fix` writes a closure that reads its one parameter only by parts, `p => p.0`, with the pattern, `((first, _)) => first`.
2. What they see. These forms build. Before, they were errors: "expected `,` or a new line, found `=>`" for the closure, "a `for` takes names, not a tuple inside its names" for the `for` head, and "unknown name `a`" for the waited tuple. The `.0` error's help ends with "in a closure, `((first, _)) => first`"; `lsc fix` reports the rule `closure-tuple-parts`.
3. Who it hits. Nobody's working program: each form was an error before.
4. What to do. Nothing; run `lsc fix <file>` on a closure that reads `.0`.
