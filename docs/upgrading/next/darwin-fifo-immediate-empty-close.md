---
kind: behaviour
fix: none
pr: lsc/darwin-fifo-empty-close
---
# macOS FIFO reads finish after an immediate empty writer close

1. `fs.readBytes`, `fs.readTextStrict` and `fs.readTextLossy` of a named FIFO on macOS now finish when a writer opens and closes without writing, even when both events occur between scheduler passes. Previously the read could wait for another writer indefinitely.
2. A FIFO with no writer still waits and can be cancelled. EOF after data, anonymous pipes and Linux behavior are unchanged. No source edits are needed.

## Behaviour change

macOS whole-file FIFO reads now return empty success after an immediate empty writer close rather than potentially waiting forever.

Not loud: ☑️ This corrects a runtime timing bug; source syntax cannot tell whether a FIFO's writer will close between scheduler passes. `runtime/tests/fifo_end.test.lsc` covers the changed behavior.
