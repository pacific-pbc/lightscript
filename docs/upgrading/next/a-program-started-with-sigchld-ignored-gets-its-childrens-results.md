---
kind: behaviour
fix: none
pr: 41124
---

# A program started with SIGCHLD ignored gets its children's results

From a review of the start's wait for its child (an independent
reviewer's follow-up).

1. What changed. A program now sets SIGCHLD to its default action at
   start, beside ignoring SIGPIPE (runtime/tasks.lsc,
   `defaultChildSignal`). A parent that set SIGCHLD to SIG_IGN before it
   ran the program passes that on, since execve keeps an ignore. With it
   ignored, the kernel reaped each child itself, so every wait for it
   lasted until it ended and then failed.
2. What they see. In such a program, `proc.output(...)` gave an
   IoError, `I/O failed`, once the child had ended, where a program
   started normally got the child's status (tests/m13_nohup.rs). Now it
   gives the status, as any wait for a child does. A child, and a
   program `proc.exec` runs, already took SIGCHLD's default, so nothing
   changes for them.
3. What to do. Nothing. A program that wanted the kernel to reap its
   children unwaited can't ask for that any more; every `proc` child is
   waited for by the runtime.

## Behaviour change

A program started with SIGCHLD ignored puts it back to its default at
start (next release), so `proc.output` gives its children's statuses
where it failed with `I/O failed` after the child ended.

Not loud: ☑️ how a parent started the program is a run-time fact that no
compile error can see; the change is a fix that makes such a program's
`proc` calls work as they do in any other.
