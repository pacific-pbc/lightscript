---
n: 6
kind: new
fix: none
pr: lsc/stdlib-collections-more
---

# Lists and maps (S2-08)

1. What changed. `List` gains `fold`, `sum`, `min`, `max`, `enumerate`,
   `zip`, `reversed`, `take`, `drop` and `sortedBy`, and `Map` gains
   `getOr` (`lsc doc lists`, `lsc doc maps`).
2. What they see. The list of a List's or a Map's methods under "unknown
   method" names them. Beside a function of yours of one of those names
   that takes the receiver, a method call of the name is an error, and
   lsc-89a37e35's `lsc migrate` writes the plain call (N4).
3. Who it hits. No consumer calls one of these names with method syntax
   on a List or a Map: so found a scan of project F, project P, project Q
   and project N at the commits above, and of the CI host's copies of
   the consumers. The functions it found are
   all called plainly, so nothing changes for them:
   1. Project F: `fn drop(xs, from)` (`tools/record-check/lib.lsc:132`),
      `fn take` (`tools/pr-ci/tests/lockf.lsc:32`) and
      `fn fold(r: Relay)` (`tools/finance-role-alert-relay.lsc:1050`).
      Its `drop` is `xs.drop(from)` for a `from` of 0 or more; for a
      negative `from` it pushes `""` for each index below 0, where
      `xs.drop(n)` drops none and gives the whole list.
   2. Project Z: `fn fold(name: String)` (`sqlite/func/func.lsc:550`).
   3. Project E: `fn reversed(xs)`.
   4. Project P (the CI host's copy): `fn drop(r: Row)`.
   5. Project Q: `fn take(config, transport)`.
   The `take` and `drop` of project C's `WebSocket`, of project N's mail
   service and of project Q's executor are methods of their own types,
   which these names do not touch.
4. What to do. Nothing.
