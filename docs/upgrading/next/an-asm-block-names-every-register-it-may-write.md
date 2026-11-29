---
kind: break
fix: none
pr: 27365
---

# An `asm` block names every register it may write, label re-entry and trap ends included

From a review.

1. What changed. lsc2 refuses an `asm` block that writes a register it
   does not name in a `clobber` line: a register a call keeps (rbx and
   r12 to r15, x19 to x28) and any vector register. It now counts more
   of the writes a block makes:
   - A block that takes its own local label's address (`leaq 1f(%rip),
     %rax`, `adr x9, 1f`) writes every register, as a block with a jump
     through a register (`jmpq`, `br`) did already: another context may
     jump to that address after it changed any register.
   - A call (`callq`, `blr`) followed by a trap (`ud2`, `udf`, `brk`)
     leaves the vector registers unwritten only where the trap is the
     block's last line, as in `lsc_start`. A trap with a line after it
     no longer ends the block.
   - A shape no rule knows is refused, with the assembler's own error.
2. What they see. For a block that calls through a register and traps,
   with a line after the trap, and names no vector register
   (`callq *%rax`, `ud2`, `pause`):
   ```
   lsc2 found an `asm` block that writes xmm0, xmm1, xmm2, xmm3, xmm4, xmm5, xmm6, xmm7, xmm8, xmm9, xmm10, xmm11, xmm12, xmm13, xmm14, xmm15 with no `clobber` line that names them: add `clobber xmm0, xmm1, xmm2, xmm3, xmm4, xmm5, xmm6, xmm7, xmm8, xmm9, xmm10, xmm11, xmm12, xmm13, xmm14, xmm15`
   ```
   and for `leaq 1f(%rip), %rax` in a block that names none of the
   registers a call keeps:
   ```
   lsc2 found an `asm` block that writes rbx, r12, r13, r14, r15 with no `clobber` line that names it
   ```
3. Who it hits. A block whose `clobber` lines left out a register it may
   write. No block in this repo's runtime/, lib/, compiler/ or tests/ is
   newly refused: the blocks that take a label's address
   (`contextSwap`) jump through a register and already name every
   register, and `lsc_start`'s traps are its last lines.
4. What to do. Add the `clobber` line the error names. A block that
   takes its own label's address, as a task switch does, names every
   register a call may change, every one a call keeps, and every vector
   register.
