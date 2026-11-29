---
kind: behaviour
fix: none
pr: 21140
---

# A channel serves waiting senders and receivers in the order they arrived

1. What changed.
   1. On native targets, a channel keeps its waiting senders and waiting receivers in arrival order. A send passes its value straight to the receiver that has waited longest. A receive that frees a place fills it from the sender that has waited longest. Before, every waiter was woken and the first task to reach the channel won, so a task that never waited could overtake a waiting one every time. Node already worked this way.
   2. A receive with a deadline that was already handed a value returns that value, even if its deadline has passed by the time it runs. A task stopped after it was handed a value or had its send completed sees that operation as done, as with any operation that finishes just before a stop.
   3. On native targets a `select` that waits queues on each of its channel arms and takes its turn in the same order. The first of its arms to be served runs, and its other arms leave their queues. Before, a waiting `select` was woken by any change to its channels and raced the other waiters. On node a waiting `select` still races them.
2. Who it affects. Programs that depended on a particular wake order among several tasks waiting on one channel. Nothing in the language promised such an order before; the reference now does ("Tasks, channels and services", item 5).
3. What to do. Nothing. A program that starved a sender or receiver behind a busy task now makes progress.

## Behaviour change

On native targets, a channel serves the senders and receivers that wait on it, and a `select` that waits on it, in the order they came: a send hands its value to the receiver that has waited longest, and a receive fills the place it frees from the sender that has waited longest.

Not loud: ☑️ no compile error can tell which order a program's tasks reach a channel in, and no correct program could rely on the old order, which was a race.
