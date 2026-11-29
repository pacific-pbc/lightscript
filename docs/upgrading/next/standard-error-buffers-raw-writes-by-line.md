---
kind: behaviour
fix: none
pr: 12164
---

# Standard error, and standard output once a secret is registered, are buffered by line, and a token or key shape can hold a line

From the scrub-on-write design, its line-buffering decision and Rollout
unit 4, which turns the runtime's scan on.

1. What changed. So that a secret split across two writes is still
   caught whole, descriptor 2 buffers its output by line, as C's stdio
   does for a terminal, natively and on node. A write sends its bytes up
   to its last line feed (or carriage return), scanned, and holds the
   partial line after it until the line ends. Standard output does the
   same once the program has registered a secret (a value
   `stdio.readSecret` read at a terminal); while nothing is registered it
   holds nothing and writes exactly as before. In a native program, after
   an abort or a signal,
   a failed cleanup's line no longer names the path: it reads
   `lsc: cleanup failed: remove: <message>`, since that exit takes no lock
   and the registered set can't scan it (docs/reference.md, "Cleanups",
   item 5). The line at `main`'s return still names the path, scanned, as
   node's line after an abort does. On node, a program that is the
   process's entry now opens node's standard error stream at load, as it
   already did standard output's, so a pipe or
   socket on standard error becomes nonblocking; the flag belongs to the
   pipe, so every process sharing it sees it too.
2. Whole lines can wait too, on standard error. Its fixed patterns (token,
   key, card and JSON-field shapes) are scanned as a stream: a match that
   the bytes so far can't decide holds the bytes from its start, past
   their line end, until the bytes that decide it come, the held bytes
   reach 8 KiB, or a release. So a `log.err` of a PEM key's BEGIN line, or
   of a line that ends in a secret JSON field's name and colon, shows only
   with the lines after it. When bytes leave depends only on the line
   ends, the 8 KiB cut, the releases below and these public patterns,
   never on the registered values: a line holding a registered value goes
   out exactly when one holding other bytes would.
3. When held bytes go out without their line end: when any task starts a
   read of standard input, so a prompt shows; before the program starts a
   child process; at an explicit `flush()` of a Writer on the stream; at
   the stream's close; at `main`'s return or an explicit exit; and on
   SIGINT, SIGTERM or SIGHUP, through the runtime's exit path. When 8 KiB
   are held, all but the last 4,095 bytes go out. A fatal stop of the
   runtime, such as one for want of memory, drops held bytes instead of
   writing them, since that path takes no lock and uses no buffer. At
   native main return or exit, a nonblocking descriptor (made so by a
   Stream on it or inherited so) that takes no byte for 2 s loses its
   held unwritten tail; the stall itself records no failed write. A
   blocking descriptor's exit write waits as in the switch-off build.
4. Print's fast path. With the scan on, a short `print`, `log.out`,
   `log.err` or `log.debug` line still tries the print mutex on the CPU
   worker, but it is written through the scan, and only when everything
   the scan writes for it fits the room the descriptor has now (PIPE_BUF
   for a pipe; a regular file always). Otherwise the line waits for the
   mutex on an I/O thread.
5. What to do. A program that writes `Connecting... ` with
   `log.errBytes` and then waits on the network shows the text when it
   next writes a line feed, reads standard input, starts a child, or
   flushes a Writer on standard error. To show a partial line at once,
   write it through a Writer on `stdio.error` and call `flush()`, or end
   it with a line feed. A failed write of held bytes (a closed pipe, a
   full disk) is reported when they go out, to the call that sent them
   out or, at a release with no call, in the exit status, not to the call
   that wrote them. On node, a signal is heard between turns of the event
   loop while a line is held.

## Behaviour change

Standard error now buffers by line (next release), and standard output does too once a secret is registered: a
write's bytes after its last line end are held until the line ends, a
read of standard input, a child's start, a Writer's `flush()`, the
stream's close, `main`'s end or exit, or SIGINT, SIGTERM or SIGHUP, or
until 8 KiB are held. On standard error a token, key, card or JSON-field
shape that the bytes so far can't decide holds whole lines from its
start, up to the 8 KiB cut, so a `log.err` line can show late. When bytes
leave never depends on the registered values. A fatal stop drops held
bytes. At native main return or exit, a nonblocking descriptor (made so
by a Stream on it or inherited so) that takes no byte for 2 s loses its
held unwritten tail; the stall itself records no failed write. On a
blocking descriptor the exit write waits as in the switch-off build.
`print`'s short-line fast path now writes through the scan, and only
when all it writes fits the descriptor's room; otherwise the line takes
an I/O thread. A failed write of held bytes reaches the call or release
that sends them out, not the one that wrote them. Before, each write went
out at once. In a native program, after an abort or a signal, a failed
cleanup's line no longer
names the path: it reads `lsc: cleanup failed: remove: <message>`, since
that exit takes no lock and the registered set can't scan it
(docs/reference.md, "Cleanups", item 5). The line at `main`'s return still
names the path, scanned, as node's line after an abort does.
On node, a program that is the process's entry now opens node's standard
error stream at load, as it already did standard output's, so a pipe or
socket on standard error becomes nonblocking; the flag belongs to the
pipe, so every process sharing it sees it too.

Not loud: ☑️ when bytes reach a terminal or a pipe is a run-time event
that no compile error can see; buffering preserves byte order, but
redaction, refusal, failed writes and fatal drops can change or remove
output; the design chose line
buffering, as C's stdio does, so that a secret split across writes is
caught whole, and its review (two-model, Nov 13 to 15, with the timing
rule of one of its reviews) accepted the delayed lines, the pattern
holds bounded by the 8 KiB cut and the fatal stop's drop with this entry.
