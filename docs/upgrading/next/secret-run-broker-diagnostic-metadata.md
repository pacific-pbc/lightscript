---
kind: behaviour
fix: none
pr: 37711
---

# secret-run broker replies preserve diagnostic metadata

The broker reply envelope may now include `startup` and `failure` JSON strings
when the run supplied them. Empty fields are omitted, so legacy six-field replies
are unchanged. Upgrade broker clients before deploying a broker producer that
emits these optional fields: old clients reject extended replies. The new client
accepts legacy replies. Google-work serve output exposes the checked envelopes
as objects, not strings. Well-formed metadata leaves status/err/out unchanged;
malformed or unknown metadata refuses the whole reply rather than dropping only
the diagnostic. Consumers must accept new allowlisted stages before producers
emit them.

## Behaviour change

Broker serve consumers accept validated optional startup/failure metadata; malformed
metadata refuses the whole reply. Upgrade clients before enabling producers.

Not loud: ☑️ accepted runtime-only wire compatibility tradeoff: no compile error
can detect the revision of a broker on another host. Old clients refuse extended
replies at runtime; deploy clients before producers. Malformed metadata also
refuses the whole reply at runtime.

This repairs transport only: it does not add Linux provider diagnostic producers,
change mailbox access, move a Mac producer pin, or clear a watcher restart hold.
