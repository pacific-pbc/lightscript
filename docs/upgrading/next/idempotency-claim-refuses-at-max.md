---
kind: behaviour
fix: none
pr: 30812
---

# lsc/web's Idempotency-Key store refuses a new key when every key it holds is in flight

Found by the web-library team while adding Idempotency-Key to an application's API: with every key in flight, the store admitted new keys past `max`
without bound.

1. What changed. `IdempotencyStore.claim` still drops the oldest settled
   keys past `max`, and still never drops a key in flight. When every key
   left is in flight, a request with a new key now gets the problem 503
   `idempotency_capacity` (with a `code` member, like the store's other
   problems) and `claim` never takes the store past `max` keys (a late `settle` or `keep` of a claim dropped past `claim_ms` can add its key back until the next `claim`). Before, the new
   key was admitted and the store grew past `max`. A claim past
   `claim_ms` is still taken over in its own slot, at `max` too. There is
   no Retry-After: the store can't tell when a request in flight will
   answer.
2. What to do. Nothing, for an app whose requests answer: `max` is
   10,000 by default. An app that sends `claim`'s problems on as replies
   (as an internal service does) answers 503 `idempotency_capacity`; a client
   retries after one of the requests in flight answers.

## Behaviour change

`IdempotencyStore.claim` answers a new key with 503 `idempotency_capacity`
when the store holds `max` keys and every one is in flight, rather than
taking the store past `max`.

Not loud: ☑️ it is a run-time answer to a request when the store is full of
requests in flight, which no compile error can see.
