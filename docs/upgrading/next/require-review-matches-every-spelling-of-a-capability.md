---
kind: behaviour
fix: none
pr: 7436
---

# `require_review` asks a review of every spelling of a capability it names

From U4 and its code review.

1. What changed. `require_review: [...]` in package.lsc asked for a
   `safe-to-run` record only of a package that declared the exact word.
   It now asks it of a package that declares the capability or any part
   or whole of it, optional or not: `[fs.write]` asks it of a package
   that declares `fs`, `fs.write`, `fs?` or `fs.write?`, and `[fs]` of
   one that declares `fs.read`. Without this, a package that declared
   `proc?` passed `require_review: [proc]` with no review.
   `lsc pkg audit` orders an optional capability as the capability.
2. What they see. `lsc pkg audit` prints `review   missing: ...` and
   exits 1 for a registry package that
   declares a broader or narrower word than the policy names, and has
   no such record, where it passed before.
3. Who it hits. A project whose `require_review:` names a kind
   (`fs.write`) or a root (`fs`) and that depends on a registry package
   declaring the other spelling, with no `safe-to-run` record for it.
   Path dependencies are unchanged: the repository reviews them.
4. What to do. Get the review the policy asks for (`lsc pkg review
   --criteria safe-to-run ...` by a listed reviewer), or narrow
   `require_review:` where the broader match is not meant.

## Behaviour change

`require_review` matches a package's capability by any part or whole of
the word it names, and `fs?` as `fs`, so `lsc pkg audit` fails for a
package that declares, say, `fs` under `require_review: [fs.write]` and
has no `safe-to-run` record, where it passed (next release; point 1
above).

Not loud: ☑️ the change is in what `lsc pkg audit` asks of a lock at
audit time, which no compile error can see; it only asks for more
review, never less, and the audit's own failure names the missing
record (the project lead's call on that review, Nov 14).
