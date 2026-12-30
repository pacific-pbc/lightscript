---
kind: new
fix: none
pr: 40355
---

# A served build keeps its check, and the next one checks only the runs an edit moved

1. What changed. A build the resident build server runs keeps its check's state in the server's memory. The server's next build cuts out only the check runs whose key moved, checks them again, and keeps every other run's facts. Before, it replayed every run from the check cache. On today's clip, an edit to one function body checks 2 of 1,214 runs again, and the check took about 4 s less (alternating builds on one host). Every other edit takes the check as before: a new function added or dropped, a declaration changed, more than 4 runs moved, or a server's first build. The output is byte-for-byte what a plain build makes.
2. What it costs. The server holds about 3 GB more for a large program such as clip, and its budget counts that.
3. The switch. `LSC_CHECK_RESIDENT`:
   - `on` is the default;
   - `off` checks every build from the cache, as before;
   - `verify` also runs today's check after each splice and fails the build if the two differ.

   A server reads the switch as it starts, so stop running servers (`lsc server stop --all`) for a change to take effect at once.
4. What you do. Nothing. If a served build ever differs from a plain one, build with `LSC_CHECK_RESIDENT=off` and report it to the check's owner.
