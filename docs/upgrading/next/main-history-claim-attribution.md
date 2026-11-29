---
kind: behaviour
fix: none
pr: 32950
---
# Historical main-health assertions keep their own CI evidence

The chat command can accept several coordinated historical main-health
assertions in one sentence when each names the selected older successful CI
commit. The commit may precede or follow its own matched assertion. Previously,
a preceding assertion made the later assertion lose all its prefix evidence.

Between adjacent matched assertions, a comma followed by whitespace, or a
whitespace-delimited `and`, `but`, `while`, `whereas` or `then` separates evidence. A SHA before the first
separator belongs to the earlier assertion; one after the last belongs to the
later assertion. Ambiguous text without a separator supplies evidence to
neither. A current-head SHA in ambiguous text still blocks a historical claim:
the no-head fence covers the prefix after the first separator and the suffix
before the last, including middle text that supplies no evidence. URL path
words are not separators. Existing sentence boundaries,
repository identity, receipt freshness, selected successful CI, historical
wording and current-head checks still apply. This bounded matcher does not
interpret arbitrary prose.

## Behaviour change

Runtime checking accepts explicitly attributed historical prefixes that used
to be conservatively refused. It also refuses to borrow a later assertion's
prefix SHA for an earlier assertion. It newly refuses truthful prose when an
earlier assertion's own SHA follows a separator before its neighbour:
"Main was green, at <selected-older-CI-SHA>, and main went red." Previously,
the earlier assertion kept that suffix SHA; now its evidence stops at the
first comma. This is a bounded-grammar cost, not evidence of a false claim.
For this shape, or with no separator between assertions, rewrite the text as
separate sentences, each with its own SHA. No receipt or source-language
format changes.

Not loud: ☑️ engineering call: compile-time checking cannot establish
the truth of runtime prose against a repository's CI receipt. Synthetic cases
cover independent prefix/suffix claims,
misattribution, URL and sentence boundaries, mixed current/historical claims,
non-success CI, wrong repositories and stale receipts. This call is subject to
the PR's counted review.
