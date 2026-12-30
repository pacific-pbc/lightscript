---
kind: new
fix: none
pr: 41601
---

# Read this task's process-containment slots

`proc.containSlots() -> int | IoError` reads native macOS dormant slot
occupancy (`0x200`, `0x10`, or both). Null/dead slots count as free, and
inspection leaves both slots unchanged. An uncached native query (including
while both slots remain occupied) may run the ABI-support probe in a scratch
child; it starts no user command.
Linux and Node return zero. This is a read-only own-task fact under `proc`, including a
narrowed capability. See [Processes](../../reference.md#processes).
