---
kind: behaviour
fix: none
pr: 7337
---

# `stdio.readSecret` registers each line it reads for scrub-on-write

1. What changed. Each line `x <= stdio.readSecret(prompt)` reads, on
   native and on node, joins the runtime's registry of secret values,
   which scrub-on-write will read from unit 3 on. The runtime keeps a
   copy of the line and its encoded forms for the life of the process,
   and does the registration's allocation work on each read. No program
   can read or add to the registry, and nothing is written anywhere
   else. The registry has one cap, 4,096 eligible registration attempts
   or 1 MiB of form bytes. Past it, or after an allocation it is
   refused, the read still returns the line, the line is not added, and
   one line goes to standard error at the first refusal and at every
   1,000th after it, such as `secret registry full (4,096 registration
   attempts): 1 attempt after the cap`.
2. What to do. Nothing in code. A program sees the new line after
   4,096 eligible secret lines, or sooner when their forms fill 1 MiB:
   by estimate, after several hundred lines of about 100 bytes, or a few
   dozen lines of several KiB (a line over 4 KiB registers two pieces).
   A test that checks standard error exactly after that many reads sees
   it too.

## Behaviour change

`stdio.readSecret` registers each line it reads in the runtime's
registry of secret values (next release), on
native and on node. The runtime keeps a copy of the line and its forms
(hex, base64 and escapes) in memory for the process's life and does
the allocation work on each read; a line under the strength floor (8
bytes, 5 distinct; 16 for only letters or only digits) adds nothing.
The registry takes at most 4,096 eligible registration attempts or 1
MiB of form bytes. Past either, or after one refused allocation, it
takes nothing more, the read still returns its line, and one line goes
to standard error at the first refusal and at every 1,000th: `secret
registry full (4,096 registration attempts): N attempts after the cap`,
`secret registry full (1 MiB of form bytes): N attempts after the cap`,
or `secret registry out of memory (N registration attempts): K attempts
refused`. Before, `readSecret` kept no copy and wrote nothing past its
prompt and the newline after the line. No write reads the registry
yet: unit 3 adds the scan.

Not loud: ☑️ what changes is what the runtime does with a line the
terminal's user types, its memory and a stderr line once the registry
is full (after 4,096 eligible lines, or a few dozen long ones), which no
program's source names; the call and its result are as
before (Nov 14).
