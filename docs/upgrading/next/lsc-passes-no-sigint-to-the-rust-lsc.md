---
kind: behaviour
fix: none
pr: 2017
---

# A SIGINT sent to lsc's pid alone no longer stops a command lsc hands to the Rust lsc

Superseded: the Rust lsc is gone, and lsc hands it nothing
(docs/upgrading/next/the-rust-lsc-is-gone.md), so no command runs as
such a child. This entry describes lsc from the cut-over until then.

1. What changed. Where lsc2 is `lsc` and hands a command to the Rust
   lsc (docs/upgrading/next/lsc-is-lsc2-with-a-fallback.md), lsc2 stays
   its parent and starts it with `terminal: true`. The runtime ignores
   SIGINT and SIGQUIT in lsc2 while such a child lives, as system(3)
   does, so a SIGINT or SIGQUIT sent to lsc's process alone, as `kill
   -INT <pid>` sends it, does nothing: the command runs on. Before, `lsc`
   was the Rust lsc, which died of one in a build or test, and in `lsc
   run` passed SIGINT on to its program unless lsc was in a terminal's
   foreground group. A terminal's Ctrl-C reaches the Rust lsc once, from
   the terminal, as before, and lsc passes SIGTERM and SIGHUP on. lsc2's
   own `lsc run` already ignores it while its program runs
   (docs/upgrading/2026-11.md, item 11).
2. What they see. A script or tool that sends SIGINT to lsc's pid to
   stop a build, run or test sees the command go on to its end.
3. Who it hits. Our own machines, once a follower front end reads
   `lsc2`. No tool in this repo sends SIGINT to lsc's pid: a host
   guard already documents the same rule for itself.
4. What to do. Send SIGTERM to stop a command through lsc, or press
   Ctrl-C in its terminal. Where a script must stop it with SIGINT, run
   `lsc-rust` directly, which has no lsc2 parent: `LSC_COMPILER=rust`
   still hands off through lsc2.

## Behaviour change

A SIGINT or SIGQUIT sent to lsc's pid alone no longer stops a command
that lsc2 hands to the Rust lsc (next release). SIGTERM and a
terminal's Ctrl-C still do. Since the Rust lsc is gone
(docs/upgrading/next/the-rust-lsc-is-gone.md), lsc hands no command
over, so this holds for no command any more.

Not loud: ☑️ which signals reach the Rust lsc is the front door's doing
at run time, which no program's source names.
