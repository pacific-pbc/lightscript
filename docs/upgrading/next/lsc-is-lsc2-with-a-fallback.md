---
kind: new
fix: none
pr: 2017
---

# lsc2 answers as `lsc`, and hands what it cannot do yet to the Rust lsc, with a line

Superseded: the Rust lsc is gone, and lsc hands it nothing
(docs/upgrading/next/the-rust-lsc-is-gone.md). This entry describes lsc
from when lsc handed off to lsc2 until then, for code that pinned a release of that time.

1. What changed. lsc2, the self-hosted compiler, now has a front door
   (compiler/lsc2/front.lsc): started as `lsc` with the Rust lsc beside
   it as `lsc-rust` (or named in `LSC_RUST`), it does each command it
   can and hands the rest to the Rust lsc: `lsc msl`, `lsc ir`, the
   package registry commands, `--target aarch64-none` (which lsc2
   builds itself since a later change, after this fallback ended:
   docs/upgrading/next/the-rust-lsc-is-gone.md, item 1.4), and
   any command where lsc2 stands aside or refuses at a gap of its own:
   a construct lsc builds that lsc2 has no code for yet, whose error line
   ends with the gap's mark, ` [lsc2 gap]` (as `lsc2 has no <form> yet
   [lsc2 gap]`), which lsc never writes. Any other refusal of lsc2's, as
   an internal error (`lsc2 found two moves into register 3`), fails
   loudly and is never built by the Rust lsc in its place. Native
   `build`, `run` and `test`, and `--memory` budgets, stay lsc2's: it
   frees interface values' payloads. `lsc update` refuses where lsc2
   is the front door, since the install tool keeps the pair current. A
   binary started as `lsc2`, or with no Rust lsc at hand, does what it
   did before.
   The lsc-is-lsc2 design has the reasons.
2. What they see. One line on standard error for each hand-off:

   ```
   lsc: lsc2 does not do `lsc msl` yet, so the Rust lsc runs this command (/Users/me/.local/bin/lsc-rust); LSC_COMPILER=lsc2 shows lsc2's refusal instead
   lsc: lsc2 stands aside at <what>, so the Rust lsc runs this command (<path>); LSC_COMPILER=lsc2 shows lsc2's refusal instead
   lsc: lsc2 stands aside at a gap of its own: lsc2 has no <form> yet (S1-13), so the Rust lsc runs this command (<path>); LSC_COMPILER=lsc2 shows lsc2's refusal instead
   ```

   Each hand-off also adds one JSON line to the hand-off log,
   `~/.local/state/lightscript/hand-offs.jsonl` (in `$XDG_STATE_HOME`
   where that is set; `LSC_HAND_OFF_LOG` names another file, `off` turns
   it off): the time, lsc's version, the working directory, the command's
   words up to the program's own arguments, and the line. Its lines count
   the hand-offs, for a test or CI to read.

3. Who it hits. Our own machines, once the install tool's front setting
   reads `lsc2`: the Mac's `~/.local/bin/lsc` and the build hosts' `lsc`. The
   consumers pin `lsc-<target>`, the Rust lsc, and keep it until
   our downstream-bump tool moves them.
4. What to do. Nothing. `LSC_COMPILER=rust` runs the Rust lsc for every
   command with no line; `LSC_COMPILER=lsc2` runs lsc2 alone, refusals
   and all, as a harness that compares the two compilers must.
   Setting the install tool's front setting to `rust` puts the Rust lsc
   back on every machine.
