# Batch carried listings and query-local module identities

The carried-library entry list belongs to the compiler binary, not to a
project's mutable folders. `packageFiles` selects its ordered `libFiles`
by target; the root manifest's listed targets and held-directory mode do
not affect carried selection. A sources batch can therefore retain each
successful selection, including an empty list, under the ordered module
path and target. The `carried` namespace is disjoint from disk-package
keys, including a dependency named `lsc`. Carried entries neither retain
nor publish held-file facts. Registry snapshots remain excluded.

The existing batch eligibility checks remain unchanged: fixing, overlays,
hand-json facts and cache-off do not start retaining these lists. File
texts, parse proofs and query-specific placements still follow their
existing paths; a retained listing is not a parse certificate.

A query-local `Set<(str, str)>` indexes exactly the admitted units by
package key and joined module path, seeded with the root. It replaces the
per-import linear scan without moving the membership check: resolution,
listing and their diagnostics still run first. An identity is added only
after the corresponding unit is pushed. Cycles and repeated imports
therefore terminate as before, with distinct packages remaining distinct.

Risks checked by focused tests: an empty hit mistaken for a miss, target
or disk/carried namespace collision, changed module placement, and duplicate
admission through eager roots, repeated imports or cycles. Tests alter
retained selections to demonstrate reuse, then restore them before fresh
versus retained parity comparisons. A paired pre-merge replay of 1491
BUILD-generation queries kept output byte-identical and cut median
batch wall time about 9%; the <=10 second overall goal remains unmet.
