---
kind: new
fix: none
pr: 9060
---

# `lsc fmt`, `check`, `build`, `run` and `test` each write a line to a local timings log

1. What changed. Each of these commands appends one JSON line of counts
   and times to `~/.local/state/lightscript/timings.jsonl` (or
   `$XDG_STATE_HOME/lightscript/timings.jsonl`): its wall time, phase
   times, files and lines read, cache answer, exit status, the repo's
   name and head, the host and the lane. No source text, argument, file
   name or path. Output and exit status are unchanged.
   docs/timings-log.md has the record.
2. What they see. A new file, rotated to `timings.jsonl.1` at 8 MiB:

   ```json
   {"v":1,"time":1794460000,"source":"lsc","lsc":"0123456789abcdef","command":"fmt","repo":"lightscript","head":"…","files":1,"lines":100,"wall_ms":4,"phases":{},"cache_hits":0,"cache_misses":0,"exit":0,"host":"build-host","lane":"example-lane"}
   ```

3. Who it hits. Every user of lsc; `lsc stats --local` reads the file
   (docs/timings-log.md), and the fleet's collector is a later PR.
4. What to do. Nothing. `LSC_TIMINGS_LOG=off` turns it off; another
   nonempty value is the log's path; unset or empty, the default.

## Behaviour change

`lsc fmt`, `check`, `build`, `run` and `test` now write a file they did
not write before: one line each to `~/.local/state/lightscript/timings.jsonl`
(or `$XDG_STATE_HOME/lightscript/`), making its folder where it is
missing, and renaming the file to `timings.jsonl.1` at 8 MiB. New
directories request mode 0700, subject to the umask, and new log files
are created at exactly 0600. Existing modes are unchanged. Logging
refuses group or other permission bits on the default directory or log
file, and group or other write bits on a named directory. Command output and exit status are unchanged. `LSC_TIMINGS_LOG=off` turns it
off.

Not loud: ☑️ a new file in the user's state folder is no change to a
program's code, so no compile error can name it; the diagnostics log
(docs/a2-diagnostics-log.md) is the same kind of write
(the project lead's brief, Nov 15).
