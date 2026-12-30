---
kind: break
fix: none
pr: 5004
---

# The Rust lsc is gone: `lsc` is lsc2 alone, and `LSC_COMPILER=rust` and `LSC_RUST` are errors

1. What changed. lsc2, the self-hosted compiler, is the only lsc: the
   Rust lsc's code is deleted, and no release ships or installs
   `lsc-rust`. lsc no longer hands a command to a Rust lsc beside it
   (docs/upgrading/next/lsc-is-lsc2-with-a-fallback.md described that
   fallback):
   1. `LSC_COMPILER=rust`, which ran the Rust lsc for every command, and
      a non-empty `LSC_RUST`, which named it, are errors with status 2,
      whatever the command. `LSC_FRONT_DOOR=off` keeps lsc's own refusals
      (`LSC_COMPILER=lsc2` is dropped:
      docs/upgrading/next/lsc-compiler-drops-lsc2.md), and an `lsc-rust`
      file beside lsc is never read.
   2. A construct that lsc2 has no code for yet is lsc's error with status
      1, where the Rust lsc used to build it: `error: <path>: lsc does
      not support <what> yet`
      (docs/upgrading/next/a-stand-aside-is-an-error-on-standard-error.md),
      or lsc2's own refusal at a gap, an error line that ends with
      ` [lsc gap]`. `lsc run` and `lsc test` fail at it too, and no test
      is built by the Rust lsc.
   3. `lsc ir` is gone, with any words: it printed the Rust lsc's LLVM
      IR, and lsc2 builds machine code itself.
   4. The commands lsc2 does not have yet, which went to the Rust lsc,
      refuse with an error that names lsc's last Rust release: `lsc msl`
      (docs/upgrading/next/lsc-msl-is-dropped.md), the package registry
      commands (`lsc pkg add`, `publish` and the rest, N43), and
      `lsc migrate` of code older than the rules lsc2 makes.
      `--grant` on `check`, `build` and `run` stays: lsc2
      compiles the grants itself, with the same errors (docs/upgrading/next/lsc-unstable-grant.md).
      `lsc build --target aarch64-none` stays too, as lsc2's own: it
      builds the bare-metal arm64 `Image` itself, with no clang, ld.lld
      or objcopy (from release `lsc-4a4f3dbc`), and the `arch`
      operations and `[irq]` handlers with it (from
      `lsc-ddfa631a`; releases from `lsc-4a4f3dbc` until then refused a
      program that uses them at a gap of lsc2's own, item 1.2). It
      refuses what the Rust lsc's bare-metal check refused, with the
      same messages (from `lsc-795f9d7c`).
   5. `lsc update` updates lsc where it refused before because lsc2 had
      the Rust lsc beside it. The hand-off log, `hand-offs.jsonl`, is no
      longer written, and `LSC_HAND_OFF_LOG` does nothing.
2. What they see:

   ```
   $ LSC_COMPILER=rust lsc check app.lsc; echo $?
   error: LSC_COMPILER=rust: the Rust lsc is gone; unset LSC_COMPILER (docs/upgrading names lsc's last Rust release, for a command lsc lacks)
   2
   $ LSC_RUST=~/bin/lsc-rust lsc build app.lsc; echo $?
   error: LSC_RUST: the Rust lsc is gone, so lsc hands no command to it; unset LSC_RUST (docs/upgrading names lsc's last Rust release, for a command lsc lacks)
   2
   $ lsc ir app.lsc; echo $?
   error: `lsc ir` is gone: lsc makes no LLVM IR, since it builds machine code itself; to read that code, disassemble a build, as `objdump -d` does (docs/upgrading)
   2
   ```

3. Who it hits. A script or machine that sets `LSC_COMPILER=rust` or
   `LSC_RUST`, or installs `lsc-rust` beside `lsc`; code that lsc2 has
   no code for yet, which the Rust lsc built; and anyone who runs
   `lsc ir`, `lsc msl` or the registry commands.
4. What to do. Unset `LSC_COMPILER=rust` and `LSC_RUST`, and remove
   `lsc-rust`. Where lsc says it does not support a construct yet,
   rewrite that code or report it. For a command lsc2 does not have yet,
   use lsc's last Rust release, `lsc-89a37e35` (Nov 10, 2026; the next,
   `lsc-642a423a`, was the first to ship lsc2 as `lsc`), until lsc2
   gains it: keep that release's binary under another name, as
   `lsc-rust`, and run it by its path for that step only. To read the
   code lsc makes, in place of `lsc ir`, disassemble a build, as
   `objdump -d` does.
