---
kind: new
fix: none
pr: 30812
---

# `IdempotencyStore.keep` keeps a reply whatever its status

From work on an Idempotency-Key handler that works around its
absence today.

1. What changed. `now store.keep(claimed, reply)` keeps `reply` for the
   key whatever its status, for a request whose write may have committed
   before it answered an error (a 5xx after the write): a retry gets that
   answer again, with `Idempotent-Replayed: true`, and never writes
   again. It keeps the body within `max_reply_bytes`, as `settle` does (a
   larger one is replayed as 422 `idempotency_reply_not_kept`), and a
   request that no longer holds its key (a retry claimed it past
   `claim_ms`) keeps nothing. `settle` is unchanged: it still lets a 5xx,
   408, 409, 425 or 429 go.
2. What to do. Nothing; an app that keeps errors it can't retry safely
   calls `keep` for them.
