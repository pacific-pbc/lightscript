---
kind: behaviour
fix: none
pr: 16115
---

# On node, a SIGHUP, SIGINT or SIGTERM that came as held output went out still ends the program

From a language-team follow-up (Nov 21 2026).

1. What changed. On node, while scrub-on-write holds output, the runtime listens for SIGHUP, SIGINT and SIGTERM. It took its listeners off in the same turn of node's event loop that the last held byte went out. Node's own handler takes a signal at once but hands it to the JavaScript listeners only on its next turn. So a signal that came in that turn found no listener and was dropped, and the program ran on. Now the scrub's listeners stay for two more turns, and one that gets such a signal ends the program by it, as the signal's default action would.
2. What they see. A node program that gets SIGHUP, SIGINT or SIGTERM just as a partial line it printed goes out now ends by that signal, where it sometimes lived on before. A signal during the two turns after the output has gone also ends the program by it, after at most the scrub's 1 s release deadline. With nothing held, that release is at once.
3. Who it hits. Node programs whose output the scrub holds, which is every program with scrub-on-write on (the default) that prints a partial line, and anything that sends them those signals: a terminal's hangup, ^C, `kill`.
   On a host that put accessors on `Array.prototype`'s numeric slots after the program loaded, node can't run the turns the listeners wait for, so they still come off at once there, as before.
4. What to do. Nothing in code.

## Behaviour change

On node, a SIGHUP, SIGINT or SIGTERM that came in the turn of node's event loop in which scrub-on-write's held output went out now ends the program by that signal. Before, the scrub took its listeners off in that turn, node dropped the signal with no listener left, and the program ran on.

Not loud: ☑️ whether a signal comes in that turn is a matter of timing at run time, which no compile error can see (Nov 21 2026, the maintainers' call).
