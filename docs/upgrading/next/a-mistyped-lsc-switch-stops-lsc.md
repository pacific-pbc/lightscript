---
kind: behaviour
fix: none
pr: 26305
---

# A mistyped `LSC_*` switch stops lsc, naming the value and what the switch takes

1. What changed. lsc reads each of its 42 environment switches once,
   before any work (compiler/lsc2/lsc_switches.lsc). A switch is an
   `LSC_*` variable whose value picks a mode, such as `LSC_FIX_VERIFY`,
   `LSC_NODE_GAPS` or `LSC_LINK_CACHE`. Each takes the values it lists,
   matched exactly, case and all. Unset or empty gives its default, as
   before. Any other value stops lsc with exit 1 and one line naming the
   variable, the value and what it takes: `error: LSC_FIX_VERIFY=Off is
   not a mode of lsc2's fix on build: write on or off, or leave it unset
   for on`.
2. Before, most switches read a value they did not name as their default.
   So `LSC_NODE_GAPS=of` left node gaps on, and `LSC_FIX_VERIFY=Off`
   left the dry fix on. The cache switches that already refused a mode
   they did not take now refuse it with this line, before any work, and
   in every command.
3. A variable whose value is a path, a number, a label or a list, such as
   `LSC_DIAGNOSTICS_LOG`, `LSC_JOBS` or `LSC_RUN_CACHE_MAX_BYTES`, is not
   a switch, and reads as before. So do the runtime's own variables, which
   a built program reads.

## Behaviour change

A mistyped `LSC_*` switch, one that was read as its default before, now
stops lsc with exit 1 and a line naming the variable, the value and the
values it takes. Each value a switch documents keeps its meaning, and
unset or empty keeps its default.

Not loud: an environment value is no source a compile error can point at;
lsc refuses it at start instead, before any work, and
tests/lsc_switches.rs holds that refusal (☑️ the language team).
