---
kind: behaviour
fix: none
pr: 34863
---

# A bare-metal image prints `bare-metal:` on its console, and the boot stub's symbols start `lscbare_`

The runtime named the retired Trellis project in what a bare-metal image (`--target aarch64-none`) prints and in the symbols of its boot stub. Both now carry neutral names of the same length.

1. What changed.
   - The console lines the boot stub prints begin `bare-metal:` where they began `trellis-os:`: `bare-metal: exit <n>` when the program returns, and `bare-metal: panic <reason>` before `bare-metal: exit 101`.
   - Every symbol of the boot stub and of the runtime's bare-metal units that began `trellis_` begins `lscbare_`: `lscbare_panic`, `lscbare_console_write`, `lscbare_os_core`, `lscbare_on_irq`, `lscbare_os_tables`, `lscbare_os_dma`, `lscbare_cpus`, `lscbare_safe_point`, `lscbare_start_core` and the rest. The stub's `.equ TRELLIS_*` names begin `LSCBARE_`.
2. What they see.
   - A script or test that waits for `trellis-os: exit 0` on the serial console, or looks for `trellis-os: panic`, no longer finds its line.
   - A program in LightScript sees nothing else: it names `osMain`, `osCore` and `onIrq`, and the compiler writes the symbols. Assembly or a linker script of your own that names a `trellis_*` symbol no longer links, or, for one of the stub's weak hooks, is no longer called.
3. What to do.
   - In what reads the console, replace `trellis-os:` with `bare-metal:`.
   - In your own assembly, linker scripts and debugger scripts, replace the prefix `trellis_` with `lscbare_` and `TRELLIS_` with `LSCBARE_`.

## Behaviour change

A bare-metal image's console lines begin `bare-metal:` where they began `trellis-os:` (next release), and the boot stub's symbols begin `lscbare_` where they began `trellis_`.

Not loud: ☑️ the console line is text an image prints while it runs, and the readers of it (a serial log, a test's expected text) are outside the program, so no compile error can catch one. A program's own LightScript names none of the symbols.
