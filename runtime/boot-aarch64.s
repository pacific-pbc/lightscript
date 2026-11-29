// M1 phase 1 boot stub, extended in M1 phase 2a: the freestanding aarch64
// boot stub for `--target aarch64-none`.
//
// This file finds the machine's RAM and hands it to the program: it has no
// heap, no scheduler, and no libc of its own (M1 phase 2a's heap and print
// live in the runtime units, runtime/heap.lsc and runtime/print.lsc, over
// the platform unit, runtime/freestanding.lsc).
// lsc2 assembles it with its own arm64 assembler,
// compiler/arm64/assemble.lsc, which reads the subset of GNU syntax this
// file uses, and links it at a position-dependent load address, so every
// address here is computed with `adrp`/`add :lo12:` (link-time constants,
// no runtime relocation) rather than loaded from a GOT. It must stay GNU
// syntax that `clang --target=aarch64-none-elf -c` assembles too:
// tests/compiler_arm64_assemble.rs checks lsc2's bytes against clang's
// assembler and ld.lld. It began as the Rust lsc's
// src/runtime-boot-aarch64.S, whose text it keeps below this header.
//
// Register convention for this file only (not AAPCS, except across `bl
// lsc.entry`, which is a real AAPCS call into clang-generated code):
//   x20  the device tree address: the loader's until the tree move (M4
//        ask 2, after the MMU is on), then the copy's, which `osMain` gets;
//        written only there after `boot_entry` sets it
//   x21  lsc.entry's exit code, read once and never overwritten until print
//   x22  /memory reg: base
//   x23  /memory reg: size
//   x24  /memory reg: found flag (0/1)
//   x25  the FDT struct-block cursor, while walking
//   x26  the FDT strings-block base, while walking
//   x27  1 if the CPU entered at EL2, else 0: the PSCI conduit's guess,
//        until the OS hands over the device tree's (`lscbare_psci_use_smc`)
//   x28  the end of the FDT struct block, while walking
//   x19  size_dt_strings, while walking
//   The output routines (uart_puts, uart_putc, uart_putdec, uart_puthex)
//   and invalidate_bss use only x0-x15. `panic` and `lscbare_vector_panic`
//   also use x19, and `lscbare_vector_panic` x28, which it can reach only
//   after the walk, through the OS's vector table; neither returns. x27 is
//   copied to `psci_conduit` once .bss is zeroed. `panic_owner` uses only
//   x9-x12 and no stack, so x0 and x21 reach the line after its `bl`.

// M1 phase 2b, version 2 in M3: the per-core block's offsets the stub
// writes or reads, and the block's size (runtime/freestanding.lsc lists the
// offsets; the Rust lsc's tests/freestanding_image.rs once checked these
// against the list, and tests/lsc2_freestanding.rs checks only the offsets
// it uses, such as 56).
        .equ    LSCBARE_CPU_CPU_INDEX, 40
        .equ    LSCBARE_CPU_EXCEPTION_STACK_TOP, 48
        .equ    LSCBARE_CPU_EXCEPTION_STACK_LIMIT, 56
        .equ    LSCBARE_CPU_ONLINE, 64
        .equ    LSCBARE_CPU_SCHEDULER_STACK_TOP, 72
        .equ    LSCBARE_CPU_TARGET, 80
        .equ    LSCBARE_CPU_OS_WORD0, 88
        .equ    LSCBARE_CPU_OS_WORD1, 96
        .equ    LSCBARE_CPU_SIZE, 128
        // M3 Stage A: a started core's scheduler stack, which
        // `lscbare_start_core` (runtime/tasks.lsc, `startCore`)
        // allocates right below its exception stack, with the canary word at
        // its bottom. A multiple of 4 KiB, for one `sub ..., lsl #12`.
        .equ    LSCBARE_CORE_SCHEDULER_STACK, 65536
        .if     LSCBARE_CORE_SCHEDULER_STACK & 0xfff
        .error  "the scheduler stack must be a multiple of 4 KiB"
        .endif

        // M3 Stage A: the OS's tables, which the program defines only when
        // it calls `arch.mmu.tables()` or `arch.smp.startCore(...)`
        // (src/codegen.rs, `finish_freestanding`). Only the started cores'
        // code reads the address, and only a program that starts a core
        // reaches it, so a weak reference lets every other image link.
        .weak   lscbare_os_tables
        // The boot core's fill stores each pair with one `stp`.
        .if     LSCBARE_CPU_EXCEPTION_STACK_LIMIT - LSCBARE_CPU_EXCEPTION_STACK_TOP - 8
        .error  "exception_stack_limit must follow exception_stack_top"
        .endif
        .if     LSCBARE_CPU_SCHEDULER_STACK_TOP - LSCBARE_CPU_ONLINE - 8
        .error  "scheduler_stack_top must follow online"
        .endif

        .section ".text.boot.header", "ax"
        .global _start

// The 64-byte arm64 Image header (Linux boot protocol), at offset 0 of the
// file. QEMU's `-kernel` loader reads this to place and size the image.
_start:
        b       boot_entry              // code0: branch to the entry
        .word   0                       // code1
        .quad   0                       // text_offset
        .quad   __image_size            // image_size: file + .bss + boot
                                         // stack, rounded up to 4 KiB
        .quad   0x2                     // flags
        .quad   0                       // res2
        .quad   0                       // res3
        .quad   0                       // res4
        .ascii  "ARM\x64"               // magic, 0x644d5241 at offset 56
        .word   0                       // res5

// M3 Stage A: the boot core's MMU values here, and its EL2
// steps (EL2_TO_EL1, in boot_entry), as macros. boot_entry uses them, and
// so does M3's secondary entry (`lscbare_secondary_entry`).
// That entry runs them with its MMU off, so
// they use only registers and link-time constants: no load, no store, no
// literal pool and no stack.

// The values the boot path writes to MAIR_EL1, TCR_EL1 and SCTLR_EL1.
// Each macro writes `reg` (TCR_VALUE also `tmp`) and nothing else.
//   MAIR_VALUE reg: index 0 = Device-nGnRE, index 1 = Normal write-back.
//   TCR_VALUE reg, tmp: a 39-bit TTBR0 map of 4 KiB granules with
//     write-back inner-shareable walks, no TTBR1 walks, and IPS = this
//     core's PARange (ID_AA64MMFR0_EL1 bits 2:0, read here).
//   SCTLR_RES1 reg: SCTLR_EL1's RES1 bits only, so the MMU, the caches,
//     alignment checks, WXN and big-endian (EE, E0E) are all off.
//   SCTLR_ON reg: SCTLR_RES1 | M | C | I.
        .macro  MAIR_VALUE reg
        movz    \reg, #0xff04
        .endm

        .macro  TCR_VALUE reg, tmp
        mrs     \tmp, id_aa64mmfr0_el1
        and     \tmp, \tmp, #0x7        // PARange -> TCR_EL1.IPS
        lsl     \tmp, \tmp, #32
        movz    \reg, #0x3519           // T0SZ=25, IRGN0=ORGN0=WBWA,
                                         // SH0=inner, TG0=4KB
        movk    \reg, #0x8080, lsl #16  // EPD1=1 (no TTBR1 walks), and
                                         // TG1=0b10 (4KB), not reserved 0b00
        orr     \reg, \reg, \tmp
        .endm

        .macro  SCTLR_RES1 reg
        movz    \reg, #0x0800
        movk    \reg, #0x30d0, lsl #16
        .endm

        .macro  SCTLR_ON reg
        movz    \reg, #0x1805
        movk    \reg, #0x30d0, lsl #16
        .endm

        .section ".text.boot", "ax"

// Step 2: drop EL2 -> EL1h if we started at EL2, then mask DAIF either way.
boot_entry:
        msr     tpidr_el1, xzr          // no per-core block until the stub
                                         // fills `lscbare_cpu0`, just before
                                         // `bl lsc.entry`; until then
                                         // lscbare_vector_panic reads 0 and
                                         // uses __exception_stack_top
        mov     x20, x0                 // x20 = device tree address (kept
                                         // until the tree move replaces it
                                         // with the copy's; eret does not
                                         // touch general registers)

        mrs     x1, CurrentEL
        lsr     x1, x1, #2
        mov     x27, #0                 // x27 = 1 iff we started at EL2:
                                         // QEMU's `virt` then reserves HVC
                                         // for the guest's own hypervisor
                                         // use and services PSCI over SMC
                                         // instead (poweroff). A guess from
                                         // the entry level, which the OS
                                         // replaces with the tree's /psci
                                         // `method` (arch.psci.useSmc).
        cmp     x1, #2
        b.ne    el1_entry
        mov     x27, #1

// `EL2_TO_EL1 target`: at EL2, set this core's EL2 registers for an OS at
// EL1 (image-format.md 5.1.2), then `eret` to `target` at EL1h with DAIF
// all masked. Defined here, where the boot core expands it; M3's secondary
// entry expands it too. The caller has checked CurrentEL: boot_entry has,
// since it also keeps the answer in x27. The EL2 registers are per core,
// so every core that enters at EL2 runs this for itself. Uses x2 and x3
// only: x0 (the secondary entry's context_id in M3) and every other general
// register reach `target` unchanged, since `eret` does not touch them.
        .macro  EL2_TO_EL1 target
        // VBAR_EL2 resets to an UNKNOWN value. Point it at park_vectors
        // before the first other EL2 register write, so that an exception
        // taken to EL2 from here on (a fault in these steps, or an HVC or a
        // trap from EL1 later) parks this core in `wfe` instead of running
        // whatever VBAR_EL2 pointed at.
        adrp    x2, park_vectors
        add     x2, x2, :lo12:park_vectors
        msr     vbar_el2, x2
        isb

        // HCR_EL2 = RW only: EL1 is AArch64, and no trap or VHE bit left
        // over from the loader stays set. A CPU where HCR_EL2.E2H is RES1
        // (VHE only) is out of scope until M6.
        mov     x2, #0x80000000
        msr     hcr_el2, x2
        isb

        // SCTLR_EL1 before the eret, not only after it: a CPU that enters
        // at EL2 can hold SCTLR_EL1.M = 1, and the first fetches at EL1
        // must not go through an unknown translation.
        SCTLR_RES1 x2
        msr     sctlr_el1, x2

        // EL1 may read the physical counter and timer (CNTHCTL_EL2 bits
        // 1:0, with E2H = 0), and the virtual counter equals the physical one.
        mrs     x2, cnthctl_el2
        orr     x2, x2, #3
        msr     cnthctl_el2, x2
        msr     cntvoff_el2, xzr

        // No EL2 traps of FP/SIMD (CPTR_EL2 = 0x33ff: TFP = 0; with SVE or
        // SME, bits 8 (TZ) and 12 (TSM) still trap those at EL1) or of EL1
        // system registers (HSTR_EL2 = 0). EL1 sees the real CPU identity
        // in MIDR_EL1 and MPIDR_EL1 (M3 reads MPIDR).
        mov     x2, #0x33ff
        msr     cptr_el2, x2
        msr     hstr_el2, xzr
        mrs     x2, midr_el1
        msr     vpidr_el2, x2
        mrs     x2, mpidr_el1
        msr     vmpidr_el2, x2

        // GICv3 system registers, when the CPU has them
        // (ID_AA64PFR0_EL1.GIC, bits 27:24): ICC_SRE_EL2.SRE (bit 0) and
        // Enable (bit 3), so the OS's GIC driver at EL1 can use ICC_SRE_EL1
        // without a trap to EL2; no virtual interrupts (ICH_HCR_EL2 = 0).
        // As Linux `__init_el2_gicv3` does (image-format.md 5.1.2.2).
        mrs     x2, id_aa64pfr0_el1
        ubfx    x2, x2, #24, #4
        cbz     x2, .Lel2_no_gicv3\@
        mrs     x2, icc_sre_el2
        mov     x3, #0x9                // SRE | Enable (not a logical
        orr     x2, x2, x3              // immediate: bits 0 and 3)
        msr     icc_sre_el2, x2
        isb
        // EL3 can keep SRE at 0; then the GICv3 system registers stay off
        // and ICH_HCR_EL2 is left alone, as Linux does.
        mrs     x2, icc_sre_el2
        tbz     x2, #0, .Lel2_no_gicv3\@
        msr     ich_hcr_el2, xzr
.Lel2_no_gicv3\@:

        // SPSR_EL2: EL1h (M[3:0] = 0b0101), DAIF all masked (bits 9:6).
        mov     x2, #0x3c5
        msr     spsr_el2, x2
        adr     x2, \target
        msr     elr_el2, x2
        eret
        .endm

        EL2_TO_EL1 el1_entry

el1_entry:
        msr     daifset, #0xf

        // SCTLR_EL1 resets to an UNKNOWN value, and booting.rst promises
        // only that the MMU is off. Write the whole register on both entry
        // paths: its RES1 bits, with the MMU, caches, alignment checks, WXN
        // and big-endian (EE, E0E) all off.
        SCTLR_RES1 x2
        msr     sctlr_el1, x2
        isb

        // Step 3: the stacks, then the exception vectors, before anything
        // that can panic: `panic` calls uart_putdec, which uses the stack.
        // M1 phase 2b: two stacks. SP_EL1 is the 16 KiB exception stack,
        // which every exception selects on entry (PSTATE.SP = 1). SP_EL0 is
        // the boot stack, where the stub, `lsc.entry` and (from phase 2b's
        // scheduler on) every task run, with SPSel = 0. So an exception
        // never lands on the stack that faulted or on a task's segment.
        // SPSel is set to 1 first, so that `mov sp` writes SP_EL1 whatever
        // stack the loader left selected.
        msr     spsel, #1
        adrp    x1, __exception_stack_top
        add     x1, x1, :lo12:__exception_stack_top
        mov     sp, x1                  // SP_EL1 = the exception stack top
        adrp    x1, __boot_stack_top
        add     x1, x1, :lo12:__boot_stack_top
        msr     sp_el0, x1
        msr     spsel, #0               // from here on, sp is SP_EL0
        adrp    x1, vectors
        add     x1, x1, :lo12:vectors
        msr     vbar_el1, x1
        isb

        // The image is linked at a fixed address (aarch64-none.ld). Code
        // that is not PC-relative breaks if the loader put it elsewhere, so
        // refuse to run there.
        adr     x1, _start
        ldr     x2, =_start
        cmp     x1, x2
        b.ne    boot_wrong_address

        // Zero .bss (the boot stack and the translation table live there).
        // The MMU is off, so the stores go straight to memory; .bss lies
        // past the file, which the loader need not have cleaned to the PoC.
        // Invalidate it first, so no dirty line left by the loader is
        // evicted over the zeros later (as Linux head.S does for its
        // tables), and again after the table is written (step 5).
        bl      invalidate_bss
        adrp    x1, __bss_start
        add     x1, x1, :lo12:__bss_start
        adrp    x2, __bss_end
        add     x2, x2, :lo12:__bss_end
zero_bss_loop:
        cmp     x1, x2
        b.hs    zero_bss_done
        str     xzr, [x1], #8
        b       zero_bss_loop
zero_bss_done:

        // The PSCI conduit, kept in memory: x27 is callee-saved, so osMain
        // may hold its own value there when it faults into exception_panic.
        // This stores the entry level's guess; `lscbare_psci_use_smc`
        // (`arch.psci.useSmc`) later stores the device tree's `method`.
        adrp    x1, psci_conduit
        str     x27, [x1, :lo12:psci_conduit]

        // M1 phase 2c step 4 (docs/m1-phase-2c-arch.md, Open question 1):
        // unmask SError (DAIF.A) once a table can take it and `poweroff`
        // can read the conduit just stored. Both tables panic on an SError
        // by name, so one is reported in every phase instead of held
        // pending forever. Unmasked any earlier, an SError's panic could
        // reach `poweroff` before the conduit is stored and hang at `hvc`.
        // `arch.irq.enable()` still clears
        // DAIF.I only.
        msr     daifclr, #4

        // A canary at the bottom of the boot stack: a page guard needs
        // level-2 and level-3 tables, so for now an overflow is caught when
        // osMain returns.
        adrp    x1, __boot_stack_bottom
        add     x1, x1, :lo12:__boot_stack_bottom
        movz    x2, #0xc0de
        movk    x2, #0x5afe, lsl #16
        str     x2, [x1]

        // Step 4: walk the device tree for the first /memory node's `reg`.
        ldr     w0, [x20]
        rev     w0, w0
        movz    w1, #0xfeed
        movk    w1, #0xd00d, lsl #16
        cmp     w0, w1
        b.ne    fdt_bad_magic

        ldr     w1, [x20, #8]           // off_dt_struct
        rev     w1, w1
        ldr     w2, [x20, #12]          // off_dt_strings
        rev     w2, w2
        ldr     w3, [x20, #36]          // size_dt_struct
        rev     w3, w3
        ldr     w4, [x20, #32]          // size_dt_strings
        rev     w4, w4
        ldr     w5, [x20, #4]           // totalsize
        rev     w5, w5
        // Both blocks must lie inside the tree.
        add     x6, x1, x3
        cmp     x6, x5
        b.hi    fdt_bad_magic
        add     x6, x2, x4
        cmp     x6, x5
        b.hi    fdt_bad_magic
        add     x25, x20, x1
        add     x26, x20, x2
        add     x28, x25, x3            // the walk stops here at the latest
        mov     x19, x4                 // size_dt_strings, while walking

        mov     x3, #0                  // depth
        mov     x4, #0                  // in_memory flag
        mov     x5, #0                  // memory node's depth (when x4 = 1)
        mov     x24, #0                 // found flag

fdt_walk_loop:
        // Every token is 4 bytes; a cursor past the struct block means a
        // malformed tree (a missing FDT_END, or a bad length).
        add     x9, x25, #4
        cmp     x9, x28
        b.hi    fdt_bad_magic
        ldr     w6, [x25]
        rev     w6, w6
        add     x25, x25, #4
        cmp     w6, #1                  // FDT_BEGIN_NODE
        b.eq    fdt_begin_node
        cmp     w6, #2                  // FDT_END_NODE
        b.eq    fdt_end_node
        cmp     w6, #3                  // FDT_PROP
        b.eq    fdt_prop
        cmp     w6, #4                  // FDT_NOP
        b.eq    fdt_walk_loop
        cmp     w6, #9                  // FDT_END
        b.eq    fdt_walk_done
        b       fdt_bad_magic           // an unknown token: malformed tree

fdt_begin_node:
        // Match "memory" or "memory@..." only for a direct child of the
        // root (depth 1: the root's own FDT_BEGIN_NODE already took depth
        // from 0 to 1 before any child's token is seen), only outside
        // another match, and only until one node's `reg` has been read.
        cbnz    x24, fdt_begin_skip_check
        cbnz    x4, fdt_begin_skip_check
        cmp     x3, #1
        b.ne    fdt_begin_skip_check
        add     x9, x25, #7             // the 7 name bytes read below
        cmp     x9, x28
        b.hi    fdt_bad_magic
        ldrb    w9, [x25, #0]
        cmp     w9, #'m'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #1]
        cmp     w9, #'e'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #2]
        cmp     w9, #'m'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #3]
        cmp     w9, #'o'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #4]
        cmp     w9, #'r'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #5]
        cmp     w9, #'y'
        b.ne    fdt_begin_skip_check
        ldrb    w9, [x25, #6]
        cbz     w9, fdt_is_memory
        cmp     w9, #'@'
        b.ne    fdt_begin_skip_check
fdt_is_memory:
        mov     x4, #1
        add     x5, x3, #1
fdt_begin_skip_check:
        // Advance past the NUL-terminated node name, padded to 4 bytes.
        mov     x9, x25
fdt_name_scan:
        cmp     x9, x28
        b.hs    fdt_bad_magic
        ldrb    w10, [x9], #1
        cbnz    w10, fdt_name_scan
        add     x9, x9, #3
        lsr     x9, x9, #2
        lsl     x9, x9, #2
        mov     x25, x9
        add     x3, x3, #1
        b       fdt_walk_loop

fdt_end_node:
        cbz     x3, fdt_bad_magic       // more ends than begins
        sub     x3, x3, #1
        cbz     x4, fdt_walk_loop
        cmp     x3, x5
        b.ge    fdt_walk_loop
        mov     x4, #0
        b       fdt_walk_loop

fdt_prop:
        add     x9, x25, #8
        cmp     x9, x28
        b.hi    fdt_bad_magic
        ldr     w6, [x25]               // len
        rev     w6, w6
        add     x25, x25, #4
        ldr     w7, [x25]               // nameoff
        rev     w7, w7
        add     x25, x25, #4
        // x25 now points to the property's data (len bytes).
        add     x9, x25, x6
        cmp     x9, x28
        b.hi    fdt_bad_magic
        // Only the memory node's own properties: not those of a child node.
        cbz     x4, fdt_prop_skip
        cmp     x3, x5
        b.ne    fdt_prop_skip
        add     x9, x7, #4              // "reg\0" is 4 bytes
        cmp     x9, x19
        b.hi    fdt_prop_skip           // a name past the strings block
        add     x8, x26, x7
        ldrb    w9, [x8, #0]
        cmp     w9, #'r'
        b.ne    fdt_prop_skip
        ldrb    w9, [x8, #1]
        cmp     w9, #'e'
        b.ne    fdt_prop_skip
        ldrb    w9, [x8, #2]
        cmp     w9, #'g'
        b.ne    fdt_prop_skip
        ldrb    w9, [x8, #3]
        cbnz    w9, fdt_prop_skip
        // The `reg` property: #address-cells = #size-cells = 2 (QEMU virt),
        // each cell a big-endian 32-bit word. A shorter one is malformed.
        cmp     x6, #16
        b.lo    fdt_short_reg
        ldr     w9, [x25]
        rev     w9, w9
        ldr     w10, [x25, #4]
        rev     w10, w10
        lsl     x22, x9, #32
        orr     x22, x22, x10           // mem base
        ldr     w9, [x25, #8]
        rev     w9, w9
        ldr     w10, [x25, #12]
        rev     w10, w10
        lsl     x23, x9, #32
        orr     x23, x23, x10           // mem size
        mov     x24, #1
fdt_prop_skip:
        add     x9, x25, x6
        add     x9, x9, #3
        lsr     x9, x9, #2
        lsl     x9, x9, #2
        mov     x25, x9
        b       fdt_walk_loop

fdt_walk_done:
        cbz     x24, fdt_no_memory
        b       mmu_setup

fdt_no_memory:
        adrp    x0, msg_no_memory
        add     x0, x0, :lo12:msg_no_memory
        b       panic

fdt_bad_magic:
        adrp    x0, msg_bad_fdt
        add     x0, x0, :lo12:msg_bad_fdt
        b       panic

fdt_short_reg:
        adrp    x0, msg_short_reg
        add     x0, x0, :lo12:msg_short_reg
        b       panic

boot_wrong_address:
        adrp    x0, msg_wrong_address
        add     x0, x0, :lo12:msg_wrong_address
        b       panic

fdt_no_room:
        adrp    x0, msg_no_room
        add     x0, x0, :lo12:msg_no_room
        b       panic

// Step 5: an identity map over the first 512 GiB, one 1 GiB level-1 block
// descriptor per entry: Normal write-back where the block overlaps RAM
// (x22/x23), Device-nGnRE everywhere else. With 1 GiB blocks, the part of
// a RAM block past the end of RAM is Normal too; QEMU `virt` has no device
// there. Firecracker (M6) needs 2 MiB edge blocks if its map differs.
mmu_setup:
        MAIR_VALUE x4
        msr     mair_el1, x4            // index 0 = Device-nGnRE, index 1 =
                                         // Normal write-back

        TCR_VALUE x4, x3
        msr     tcr_el1, x4

        adrp    x1, __l1_table
        add     x1, x1, :lo12:__l1_table
        mov     x2, #0                  // i
        mov     x9, #1
        lsl     x9, x9, #30             // 1 GiB
        add     x10, x22, x23           // mem_end = mem_base + mem_size
build_table_loop:
        cmp     x2, #512
        b.ge    build_table_done
        lsl     x4, x2, #30             // block_start = i << 30
        add     x5, x4, x9              // block_end = block_start + 1 GiB
        cmp     x4, x10
        b.hs    block_is_device         // block_start >= mem_end
        cmp     x5, x22
        b.ls    block_is_device         // block_end <= mem_base
        movz    x6, #0x705              // Normal WB: AF|SH(inner)|AttrIdx=1|block
        b       store_entry
block_is_device:
        movz    x6, #0x701              // Device-nGnRE: AttrIdx=0|block
        movk    x6, #0x0060, lsl #48    // PXN|UXN: no instruction fetch,
                                         // speculative or not, from devices
store_entry:
        orr     x6, x6, x4
        str     x6, [x1, x2, lsl #3]
        add     x2, x2, #1
        b       build_table_loop
build_table_done:
        // The table was written with the MMU off, so straight to memory.
        // Discard any stale cache line over .bss, and any stale TLB entry,
        // before the walker and the caches turn on.
        bl      invalidate_bss
        msr     ttbr0_el1, x1
        tlbi    vmalle1
        dsb     ish
        isb

        // The whole SCTLR_EL1 again: RES1 bits | M | C | I.
        SCTLR_ON x5
        msr     sctlr_el1, x5
        isb
        // M3 Stage A: until here the MMU was off, and from
        // the first SCTLR_EL1 write the I-cache too, so fetches read memory
        // as Non-cacheable. A disabled I-cache can still hold stale lines
        // for these addresses from before the MMU was on: left by the loader
        // or firmware, or by an earlier image. With I = 1 a fetch could hit
        // one of them instead of reading memory. So drop them all (`ic
        // iallu`, this core's I-cache), wait for that on this core (`dsb
        // nsh`), and refetch what follows (`isb`), as Linux's `set_sctlr`
        // does.
        ic      iallu
        dsb     nsh
        isb

        // M4 ask 2 (docs/m1-phase-2c-arch.md, "Ask 6", item 6):
        // the tree move. The loader may put the
        // tree anywhere in RAM: QEMU `virt` puts it inside the region that
        // was the heap's, and Firecracker in its last 2 MiB. Copy its
        // `totalsize` bytes (header offset 4, big-endian; step 4 checked the
        // magic) to the first page past the image, so the heap, the stack
        // arena and the `arch.dma` pool never overlap it. The MMU and caches
        // are on, and the target is Normal memory inside /memory, so the
        // copy runs cached. A target above the source copies backward, so a
        // tree that overlaps its target is still copied whole. A copy past
        // the end of /memory (x22 + x23) panics. Afterwards x20 is the copy's
        // address, and x3 the copy's end, for the heap hand-over. x25, x26
        // and x28 still point into the old tree, but only the walk read them.
        adrp    x1, __image_end
        add     x1, x1, :lo12:__image_end
        add     x1, x1, #4095
        bic     x1, x1, #0xfff          // target = round_up(__image_end, 4096)
        ldr     w2, [x20, #4]           // totalsize
        rev     w2, w2
        add     x3, x1, x2              // the copy's end
        add     x4, x22, x23            // mem_end
        cmp     x3, x4
        b.hi    fdt_no_room
        cmp     x1, x20
        b.eq    fdt_moved               // already there: nothing to copy
        b.hi    fdt_copy_backward
        mov     x5, #0                  // target below source: i = 0 upward
fdt_copy_forward:
        cmp     x5, x2
        b.hs    fdt_moved
        ldrb    w6, [x20, x5]
        strb    w6, [x1, x5]
        add     x5, x5, #1
        b       fdt_copy_forward
fdt_copy_backward:
        mov     x5, x2                  // target above source: i = size downward
fdt_copy_backward_loop:
        cbz     x5, fdt_moved
        sub     x5, x5, #1
        ldrb    w6, [x20, x5]
        strb    w6, [x1, x5]
        b       fdt_copy_backward_loop
fdt_moved:
        mov     x20, x1                 // from here on, the copy

        // M1 phase 2a: hand the heap region to the platform layer
        // (runtime/freestanding.lsc), before calling into any code that
        // allocates: every byte of /memory past the tree's copy (M4 ask 2:
        // its end, x3, rounded up to a 4 KiB page; before, the image's own
        // end), through the end of /memory (x22 + x23). The register
        // convention comment at the top of this file keeps x22/x23 live
        // from the FDT walk through to here; nothing between there and here
        // writes them.
        add     x1, x3, #4095
        bic     x1, x1, #0xfff          // heap_base = round_up(copy end, 4096)
        adrp    x2, lscbare_heap_base
        str     x1, [x2, :lo12:lscbare_heap_base]
        add     x3, x22, x23             // heap_end = mem_base + mem_size
        cmp     x3, x1
        b.hi    heap_size_positive
        mov     x3, x1                   // heap_end <= heap_base: an empty region
heap_size_positive:
        sub     x3, x3, x1               // heap_size = heap_end - heap_base
        adrp    x4, lscbare_heap_size
        str     x3, [x4, :lo12:lscbare_heap_size]

        // M1 phase 2b, version 2 in M3: the boot core's per-core block,
        // `lscbare_cpu0` (defined below, with the layout in
        // runtime/freestanding.lsc), at
        // TPIDR_EL1. Its .bss bytes are already zero, so `cpu_index` is 0
        // and so are the OS words; the stub fills the fields it owns: the
        // exception stack's top and its `[irq]` limit (bottom + 1024),
        // `online` = 1, the boot stack's top (the scheduler loop runs there),
        // and `target`, this core's MPIDR affinity (Aff3 and Aff2.Aff1.Aff0,
        // MPIDR & 0xff00ffffff). The scheduler fills the rest.
        adrp    x1, lscbare_cpu0
        add     x1, x1, :lo12:lscbare_cpu0
        adrp    x2, __exception_stack_top
        add     x2, x2, :lo12:__exception_stack_top
        adrp    x3, __exception_stack_bottom
        add     x3, x3, :lo12:__exception_stack_bottom
        add     x3, x3, #1024
        stp     x2, x3, [x1, #LSCBARE_CPU_EXCEPTION_STACK_TOP] // and _LIMIT
        mov     x2, #1
        adrp    x3, __boot_stack_top
        add     x3, x3, :lo12:__boot_stack_top
        stp     x2, x3, [x1, #LSCBARE_CPU_ONLINE] // and _SCHEDULER_STACK_TOP
        mrs     x2, mpidr_el1
        and     x3, x2, #0xffffff       // Aff2.Aff1.Aff0
        and     x2, x2, #0xff00000000   // Aff3
        orr     x2, x2, x3
        str     x2, [x1, #LSCBARE_CPU_TARGET]
        msr     tpidr_el1, x1

        // Step 6: call the program's entry point with the device tree
        // address. AAPCS applies from here on: x19-x28 survive the call.
        // `lsc.entry` (src/codegen.rs, `generate_freestanding`) maps the
        // stack arena, sets up the heap budget, and runs the checked
        // program's own `osMain` as the scheduler's root task (M1 phase
        // 2b). The scheduler's loop stays on this boot stack; `osMain` runs
        // on segments from the stack arena.
        mov     x0, x20
        bl      lsc.entry
        // M1 phase 2c step 4 (Ask 2, section 2.4 item 2): the timer may
        // still be armed when osMain returns, so mask DAIF before the exit
        // line, as `panic` does.
        msr     daifset, #0xf
        mov     x21, x0

        // The stack canary must have survived.
        adrp    x1, __boot_stack_bottom
        add     x1, x1, :lo12:__boot_stack_bottom
        ldr     x2, [x1]
        movz    x3, #0xc0de
        movk    x3, #0x5afe, lsl #16
        cmp     x2, x3
        b.ne    boot_stack_overflow

        // Step 7: print the exit line, then power off, but from M3 Stage A
        // only once this core owns the run's end, so a started core's panic
        // that began first keeps the console and the power-off to itself.
        bl      panic_owner
        adrp    x0, msg_exit
        add     x0, x0, :lo12:msg_exit
        bl      uart_puts
        mov     x0, x21
        bl      uart_putdec
        mov     w0, #10
        bl      uart_putc

poweroff:
        // PSCI SYSTEM_OFF over `psci_conduit`. Until the OS calls
        // `arch.psci.useSmc` (`lscbare_psci_use_smc`) with the device
        // tree's `/psci` `method`, that holds boot_entry's guess: QEMU's
        // `virt` machine services PSCI itself, over the conduit the guest
        // cannot otherwise use, SMC when EL2 is present (x27 = 1, since
        // HVC is then free for the guest's own hypervisor), HVC when it is
        // not. Only that conduit: the other one is UNDEFINED or traps to an
        // unset vector. It keeps its own copy of `lscbare_psci_call`'s
        // branch: it is reached by `b`, not `bl`, and never returns. On
        // success the call does not return; otherwise, halt.
        adrp    x1, psci_conduit
        ldr     x1, [x1, :lo12:psci_conduit]
        movz    w0, #0x0008
        movk    w0, #0x8400, lsl #16    // PSCI SYSTEM_OFF
        cbnz    x1, poweroff_smc
        hvc     #0
        b       halt
poweroff_smc:
        smc     #0
halt:
        wfi
        b       halt

// M1 phase 2a: `lscbare_panic(x0 = NUL-terminated reason)`, the platform
// layer's noreturn entry point into `panic` below (runtime/freestanding.lsc's
// `lsc_sys_kill`, the budget-exhaustion path): AAPCS already puts its one argument
// in x0, exactly where `panic` expects it, so this is a plain tail branch.
        .global lscbare_panic
lscbare_panic:
        b       panic

// `panic(x0 = NUL-terminated reason)`: prints "bare-metal: panic <text>",
// then "bare-metal: exit 101", then powers off. Never returns. M1 phase 2c
// step 4 (Ask 2, section 2.4 item 1): it masks DAIF first, so a tick cannot
// run a handler between its lines. M3 Stage A: then `panic_owner`,
// so on a core that another core's panic or exit beat, it prints nothing.
panic:
        msr     daifset, #0xf
        bl      panic_owner
        mov     x19, x0
        adrp    x0, msg_panic
        add     x0, x0, :lo12:msg_panic
        bl      uart_puts
        mov     x0, x19
        bl      uart_puts
        mov     w0, #10
        bl      uart_putc
// The exit tail of every panic: "bare-metal: exit 101", then power off.
// `lscbare_vector_panic` branches here after its own line.
panic_exit:
        adrp    x0, msg_exit
        add     x0, x0, :lo12:msg_exit
        bl      uart_puts
        mov     x0, #101
        bl      uart_putdec
        mov     w0, #10
        bl      uart_putc
        b       poweroff

// M3 Stage A: `panic_owner` (docs/m1-phase-2c-arch.md, section 2.4 item 3),
// the first step of each path that ends the run: `panic`,
// `exception_panic`, `lscbare_vector_panic` and step 7's exit line. Two
// cores on those paths at once would interleave their lines on the UART,
// and each would power off. The first core here stores its MPIDR_EL1
// (never 0: bit 31 is RES1) into `panic_owner_word` with an exclusive pair
// and returns, as does the core that already holds it (its own panic that
// faulted and panics again). Any other core prints nothing
// and parks for good, DAIF masked, in `wfi` (not `wfe`); the
// owner's `poweroff` ends the run. A pending interrupt still ends a `wfi`,
// so the loop may spin until then.
//
// Exclusives need the MMU on (with M = 0, data accesses are Device-nGnRnE),
// so with SCTLR_EL1.M = 0 the word is skipped. The caller is then the boot
// core, alone: a core is started only from osMain, after `mmu_setup`; the
// boot core's later M = 0 span, in `lscbare_switch_tables`, makes no data
// access and is refused once a core is started; and a started core runs on
// `park_vectors`, which reaches no panic path, until its MMU is on. A
// program that clears M itself (`writeSctlrEl1`) after a start is outside
// this. Uses only x9-x12 and no stack: `lscbare_vector_panic` calls it
// before it resets sp.
panic_owner:
        mrs     x9, sctlr_el1
        tbz     x9, #0, panic_owner_done
        mrs     x10, mpidr_el1
        adrp    x11, panic_owner_word
        add     x11, x11, :lo12:panic_owner_word
panic_owner_take:
        ldaxr   x9, [x11]
        cmp     x9, x10
        b.eq    panic_owner_done        // this core's already
        cbnz    x9, panic_owner_park    // another core's
        stxr    w12, x10, [x11]
        cbnz    w12, panic_owner_take   // the pair lost its reservation
panic_owner_done:
        ret
panic_owner_park:
        msr     daifset, #0xf
panic_owner_wait:
        wfi
        b       panic_owner_wait

// Any exception taken to EL1 (a fault in the stub or in osMain): reset the
// exception stack, print the syndrome, the faulting address and the fault
// address, and panic by name instead of hanging:
//   bare-metal: exception esr=0x… elr=0x… far=0x…
// The CPU selects SP_EL1 on entry, so this runs on the exception stack,
// never on SP_EL0, which may be what faulted. The reset also covers a
// fault taken here, on SP_EL1 itself. `panic_owner` comes before the first
// line (M3 Stage A); the exception masked DAIF on entry.
exception_panic:
        bl      panic_owner
        adrp    x1, __exception_stack_top
        add     x1, x1, :lo12:__exception_stack_top
        mov     sp, x1
        adrp    x0, msg_exception_esr
        add     x0, x0, :lo12:msg_exception_esr
        bl      uart_puts
        mrs     x0, esr_el1
        bl      uart_puthex
        adrp    x0, msg_exception_elr
        add     x0, x0, :lo12:msg_exception_elr
        bl      uart_puts
        mrs     x0, elr_el1
        bl      uart_puthex
        adrp    x0, msg_exception_far
        add     x0, x0, :lo12:msg_exception_far
        bl      uart_puts
        mrs     x0, far_el1
        bl      uart_puthex
        mov     w0, #10
        bl      uart_putc
        adrp    x0, msg_exception
        add     x0, x0, :lo12:msg_exception
        b       panic

boot_stack_overflow:
        adrp    x0, msg_stack_overflow
        add     x0, x0, :lo12:msg_stack_overflow
        b       panic

// M1 phase 2c step 2 (docs/m1-phase-2c-arch.md, "Ask 3: the accessors",
// item 5): `arch.mmu.switchTables(ttbr0: uint64, tcr: uint64)`
// (`lscbare_switch_tables(x0 = ttbr0, x1 = tcr)`). Called from
// clang-generated program.o code as a real AAPCS call (not inline assembly:
// it must make no data access while the MMU is off), so it uses only
// x0-x5, all caller-saved, and needs no frame.
//
// Two refusals come before anything else, including before DAIF is masked,
// each a `lscbare_panic` with its own line:
//   - M3 Stage A: once `lscbare_smp_started` is set,
//     "switchTables: other cores are started". `lscbare_start_core`
//     (runtime/tasks.lsc) sets it before its first `CPU_ON`, so a core still
//     coming up counts. A started core walks `lscbare_os_tables` too, and
//     this routine changes only this core's TTBR0_EL1 and TLB (`tlbi
//     vmalle1`, item 5.9). A plain `ldr`, ordered by context, not an
//     acquire: only `lscbare_start_core` writes the flag, 0 to 1, on the
//     boot core, the one core that can call this routine in Stage A
//     (`[irq]` code cannot, and a started core runs only `[irq]` code,
//     osCore and the handlers), so program order shows that core its own
//     store; and its `dsb ishst` completes the store before any `CPU_ON`.
//   - Item 5.7: `tcr`'s IRGN0/ORGN0 (bits 11:8) must read 0b0101
//     (write-back write-allocate for both): the break-before-make
//     sequence's `dsb ishst` below makes the table stores visible to a
//     walker that reads through the cache, and a non-cacheable walk can
//     read stale entries with no `dc cvac` to clean them first.
//
// The caller's new table must map, as the stub's own map does
// (`mmu_setup`):
//   - the running code, identity-mapped, at least this routine and its
//     caller: instruction fetch goes on at the same address after M = 1;
//   - the stack: the caller's frame, and the exception stack that a fault
//     runs on;
//   - the UART (the PL011 at 0x0900_0000, Device): `panic` prints through
//     it, so with it unmapped a fault's panic faults again and the run can
//     end with no output.
// The routine checks only `tcr` bits 11:8. A table that misses one of the
// three, or a bad `T0SZ`, `TG0` or `EPD0`, faults right after M = 1.
        .global lscbare_switch_tables
lscbare_switch_tables:
        adrp    x5, lscbare_smp_started
        ldr     x5, [x5, :lo12:lscbare_smp_started]
        cbnz    x5, switch_tables_smp
        ubfx    x5, x1, #8, #4
        cmp     x5, #5                  // 0b0101
        b.ne    switch_tables_bad_tcr
        mrs     x4, daif
        msr     daifset, #0xf
        dsb     ishst                   // the table stores reach the walker
        mrs     x2, sctlr_el1
        bic     x3, x2, #1
        msr     sctlr_el1, x3           // M = 0
        isb
        msr     tcr_el1, x1
        msr     ttbr0_el1, x0
        isb
        tlbi    vmalle1
        dsb     ish
        isb
        msr     sctlr_el1, x2           // M = 1, the rest as it was
        isb
        msr     daif, x4
        ret
switch_tables_smp:
        adrp    x0, msg_switch_tables_smp
        add     x0, x0, :lo12:msg_switch_tables_smp
        b       lscbare_panic
switch_tables_bad_tcr:
        adrp    x0, msg_switch_tables_tcr
        add     x0, x0, :lo12:msg_switch_tables_tcr
        b       lscbare_panic

// M3 Stage A: `arch.psci.useSmc(smc: bool)` (`lscbare_psci_use_smc(x0 = smc)`;
// docs/m1-phase-2c-arch.md, "Ask 3: the accessors", item 7).
// The OS hands over the device tree's
// `/psci` `method`: nonzero for "smc", 0 for "hvc". It replaces
// boot_entry's guess in `psci_conduit` as 1 or 0, for `lscbare_psci_call`
// and for `poweroff` alike. An AAPCS call that uses only x0 and x1 and
// needs no frame.
        .global lscbare_psci_use_smc
lscbare_psci_use_smc:
        cmp     x0, #0
        cset    x0, ne
        adrp    x1, psci_conduit
        str     x0, [x1, :lo12:psci_conduit]
        ret

// Ask 1.2: `lscbare_psci_call(x0 = function ID, x1, x2, x3)`, one PSCI call
// over `psci_conduit`: `smc #0` if it holds 1, `hvc #0` if it holds 0.
// Returns PSCI's 32-bit result, w0, zero-extended into x0; a caller that
// wants a signed status sign-extends it. An AAPCS call with no frame: SMCCC
// may change x0-x17, which AAPCS leaves to the caller, and keeps x18-x30
// and sp. `arch.psci.version()` passes PSCI_VERSION, 0x84000000.
        .global lscbare_psci_call
lscbare_psci_call:
        adrp    x4, psci_conduit
        ldr     x4, [x4, :lo12:psci_conduit]
        cbnz    x4, psci_call_smc
        hvc     #0
        b       psci_call_done
psci_call_smc:
        smc     #0
psci_call_done:
        mov     w0, w0                  // zero-extend w0 into x0
        ret

// M3 Stage A: `lscbare_check_mmu()` (docs/m1-phase-2c-arch.md,
// "Ask 3: the accessors", item 8), for
// `lscbare_start_core` (runtime/tasks.lsc) on the boot core before `CPU_ON`.
// A started core loads MAIR_EL1, TCR_EL1 and TTBR0_EL1 from link-time
// constants (`lscbare_secondary_entry` below), so the boot core must be
// running on those same values. Returns 0 if TTBR0_EL1's BADDR (bits 47:1,
// with no ASID and no CnP) is `lscbare_os_tables`, TCR_EL1 is TCR_VALUE,
// MAIR_EL1 is MAIR_VALUE and SCTLR_EL1.M is 1; else 1, 2, 3 or 4 for the
// first that fails, in that order. M = 1 is also what the panic owner
// assumes of every core once one is started. `startCore` turns the code
// into a panic that names the register. The values come from the macros,
// so the runtime holds no copy of them.
// An AAPCS call that uses only x0-x3 and needs no frame.
        .global lscbare_check_mmu
lscbare_check_mmu:
        mrs     x1, ttbr0_el1
        and     x1, x1, #0xfffffffffffe // BADDR, bits 47:1
        adrp    x2, lscbare_os_tables
        add     x2, x2, :lo12:lscbare_os_tables
        mov     x0, #1
        cmp     x1, x2
        b.ne    check_mmu_done
        mrs     x1, tcr_el1
        TCR_VALUE x2, x3
        mov     x0, #2
        cmp     x1, x2
        b.ne    check_mmu_done
        mrs     x1, mair_el1
        MAIR_VALUE x2
        mov     x0, #3
        cmp     x1, x2
        b.ne    check_mmu_done
        mrs     x1, sctlr_el1
        mov     x0, #4
        tbz     x1, #0, check_mmu_done  // M, the MMU enable
        mov     x0, #0
check_mmu_done:
        ret

// M3 Stage A: `lscbare_secondary_entry` (docs/m1-phase-2c-arch.md, section 2.9),
// where PSCI `CPU_ON`
// starts a core that `lscbare_start_core` (runtime/tasks.lsc) filled a block
// for. x0 = that block (`context_id`); the core enters at EL2 or EL1, with
// D, A, I and F masked and its MMU and caches off.
//
// Until `secondary_mmu_on`, the MMU-off rule: only registers and link-time
// constants (`adrp`, `adr`, `mov`), and no load, no store, no stack and no
// call. With the MMU off, data accesses are Device-nGnRnE and miss the
// caches, so a load could read memory older than what the boot core holds
// in its cache, and a store could be lost under a dirty line. The block is
// read only once the MMU is on, with the boot core's cacheable
// inner-shareable attributes.
// The Rust lsc's tests/freestanding_image.rs scanned this span of the
// source, with the macros it expands, and the linked image's disassembly;
// it has since been removed, and no test scans it now.
        .global lscbare_secondary_entry
lscbare_secondary_entry:
        msr     daifset, #0xf
        // A fault before the MMU is on parks this core: no stack is needed,
        // and the boot core's wait for it names it.
        adrp    x1, park_vectors
        add     x1, x1, :lo12:park_vectors
        msr     vbar_el1, x1
        isb
        mrs     x1, CurrentEL
        lsr     x1, x1, #2
        cmp     x1, #2
        b.ne    secondary_el1
        // This core's own EL2 registers, VMPIDR_EL2 among them, then EL1h.
        // x0 survives the macro.
        EL2_TO_EL1 secondary_el1
secondary_el1:
        SCTLR_RES1 x1
        msr     sctlr_el1, x1
        isb
        msr     tpidr_el1, x0           // the block, read once the MMU is on
        // The boot core's values (`lscbare_check_mmu` checked them): the
        // stub's MAIR and TCR, and the OS's tables, which every core shares.
        MAIR_VALUE x1
        msr     mair_el1, x1
        TCR_VALUE x1, x2
        msr     tcr_el1, x1
        adrp    x1, lscbare_os_tables
        msr     ttbr0_el1, x1
        isb                             // the writes above before the walk
        tlbi    vmalle1                 // this core's own TLB only: nothing
        dsb     nsh                     // else has walked with its regime
        isb
        SCTLR_ON x1
        msr     sctlr_el1, x1
        isb
        ic      iallu                   // as the boot path does after its
        dsb     nsh                     // own SCTLR write
        isb
// The MMU and caches are on: memory is Normal write-back from here.
secondary_mmu_on:
        mov     x19, x0                 // the block, callee-saved across
                                         // the call below
        // SP_EL1 = the exception stack, then SP_EL0 = the scheduler stack
        // (SP_EL0 is writable only while SPSel = 1).
        msr     spsel, #1
        ldr     x1, [x19, #LSCBARE_CPU_EXCEPTION_STACK_TOP]
        mov     sp, x1
        ldr     x1, [x19, #LSCBARE_CPU_SCHEDULER_STACK_TOP]
        msr     sp_el0, x1
        // The OS's vector table, which the boot core installs with
        // `arch.sysreg.writeVbarEl1(arch.vectors.table())`; then SError, as
        // boot_entry unmasks it once a table can take it.
        adrp    x1, lscbare_vectors
        add     x1, x1, :lo12:lscbare_vectors
        msr     vbar_el1, x1
        isb
        msr     daifclr, #4
        // osCore runs on the scheduler stack, and its `[irq]` prologues
        // compare sp with [TPIDR_EL1 + 56], so that bound is the scheduler
        // stack's bottom + 1024 for the call. x20 keeps the exception
        // stack's bound, and x21 the scheduler stack's bottom, the canary.
        ldr     x20, [x19, #LSCBARE_CPU_EXCEPTION_STACK_LIMIT]
        ldr     x1, [x19, #LSCBARE_CPU_SCHEDULER_STACK_TOP]
        sub     x21, x1, #(LSCBARE_CORE_SCHEDULER_STACK >> 12), lsl #12
        add     x1, x21, #1024
        str     x1, [x19, #LSCBARE_CPU_EXCEPTION_STACK_LIMIT]
        msr     spsel, #0               // from here on, sp is SP_EL0
        ldr     x0, [x19, #LSCBARE_CPU_CPU_INDEX]
        ldr     x1, [x19, #LSCBARE_CPU_OS_WORD0]
        ldr     x2, [x19, #LSCBARE_CPU_OS_WORD1]
        bl      lscbare_os_core
        str     x20, [x19, #LSCBARE_CPU_EXCEPTION_STACK_LIMIT]
        ldr     x1, [x21]
        movz    x2, #0xc0de
        movk    x2, #0x5afe, lsl #16
        cmp     x1, x2
        b.ne    secondary_stack_overflow
        // IRQs from here on (osCore leaves them masked: `[irq]` code
        // cannot unmask them), then online, with a release store that pairs
        // with `lscbare_core_online`'s acquire load.
        msr     daifclr, #2
        mov     x1, #1
        add     x2, x19, #LSCBARE_CPU_ONLINE
        stlr    x1, [x2]
        // M3 Stage A: park. Stage B runs this core's worker loop here.
        // `wfi`, not `wfe`:
        // QEMU's TCG runs `wfe` as a yield, so a `wfe` loop kept one host
        // CPU busy per parked core (8.0 s user over 2.1 s wall at -smp 4),
        // while `wfi` halts the vCPU until an interrupt. IRQs are unmasked
        // above, so the core's own timer tick, once osCore arms it, wakes
        // it; the handler returns here, and it sleeps again.
secondary_park:
        wfi
        b       secondary_park

secondary_stack_overflow:
        adrp    x0, msg_core_stack_overflow
        add     x0, x0, :lo12:msg_core_stack_overflow
        b       panic

// The OS's per-core step, `osCore(index, word0, word1)`, for a program that
// defines none: it returns at once, so the started core comes online and
// parks. A program's `pub fn osCore[irq, arch](index: uint64, word0:
// uint64, word1: uint64)` gets a strong thunk of this name in program.o
// (src/codegen/irq.rs, M3 Stage A), which replaces this one.
        .weak   lscbare_os_core
lscbare_os_core:
        ret

// `uart_puthex(x0 = value)`: prints 16 hex digits after "0x". Uses x0-x15
// and a 48-byte stack frame, like uart_putdec.
uart_puthex:
        sub     sp, sp, #48
        str     x30, [sp, #32]
        mov     x9, x0
        add     x11, sp, #18
        strb    wzr, [x11]              // NUL after 16 digits at sp+2..sp+17
        mov     x12, #16
puthex_loop:
        and     x13, x9, #0xf
        cmp     x13, #10
        add     x14, x13, #'0'
        add     x15, x13, #('a' - 10)
        csel    x13, x14, x15, lo
        sub     x11, x11, #1
        strb    w13, [x11]
        lsr     x9, x9, #4
        subs    x12, x12, #1
        b.ne    puthex_loop
        mov     w13, #'x'
        strb    w13, [x11, #-1]!
        mov     w13, #'0'
        strb    w13, [x11, #-1]!
        mov     x0, x11
        bl      uart_puts
        ldr     x30, [sp, #32]
        add     sp, sp, #48
        ret

// `invalidate_bss`: DC IVAC over every data cache line of .bss, then
// DSB SY. Uses only x2-x6.
invalidate_bss:
        adrp    x2, __bss_start
        add     x2, x2, :lo12:__bss_start
        adrp    x3, __bss_end
        add     x3, x3, :lo12:__bss_end
        mrs     x4, ctr_el0
        ubfx    x4, x4, #16, #4         // DminLine: log2(words per line)
        mov     x5, #4
        lsl     x5, x5, x4              // line size in bytes
        sub     x6, x5, #1
        bic     x2, x2, x6
invalidate_bss_loop:
        dc      ivac, x2
        add     x2, x2, x5
        cmp     x2, x3
        b.lo    invalidate_bss_loop
        dsb     sy
        ret

// M1 phase 2a: `lscbare_console_write(x0 = ptr, x1 = length)`, the
// platform layer's `lsc_sys_write` (runtime/freestanding.lsc): `length` bytes, not
// necessarily NUL-terminated, each polled onto the PL011 exactly as
// uart_putc does one. Uses only x0-x4; AAPCS, so a plain C caller needs no
// special handling.
        .global lscbare_console_write
lscbare_console_write:
        movz    x2, #0x0900, lsl #16
        cbz     x1, console_write_done
console_write_loop:
        ldrb    w3, [x0], #1
console_write_wait:
        ldr     w4, [x2, #0x18]
        tbnz    w4, #5, console_write_wait
        str     w3, [x2]
        subs    x1, x1, #1
        b.ne    console_write_loop
console_write_done:
        ret

// `uart_putc(w0 = char)`: polls PL011 TXFF (FR bit 5 at +0x18) before
// writing DR (+0x00). Uses only x0-x3. The PL011 at 0x0900_0000 is QEMU
// `virt`'s; image-format.md section 4 allows it until the parser lands.
uart_putc:
        movz    x2, #0x0900, lsl #16
putc_wait:
        ldr     w3, [x2, #0x18]
        tbnz    w3, #5, putc_wait
        str     w0, [x2]
        ret

// `uart_puts(x0 = NUL-terminated string)`. Uses only x0-x3.
uart_puts:
        movz    x2, #0x0900, lsl #16
uart_puts_loop:
        ldrb    w1, [x0], #1
        cbz     w1, uart_puts_done
puts_wait:
        ldr     w3, [x2, #0x18]
        tbnz    w3, #5, puts_wait
        str     w1, [x2]
        b       uart_puts_loop
uart_puts_done:
        ret

// `uart_putdec(x0 = signed 64-bit value)`: prints its decimal form, with a
// leading `-` if negative. Uses only x0-x15 and a 48-byte stack frame: 32
// bytes of scratch buffer, and x30 saved across the nested `bl uart_puts`.
uart_putdec:
        sub     sp, sp, #48
        str     x30, [sp, #32]
        mov     x9, x0
        mov     x10, #0
        cmp     x9, #0
        b.ge    putdec_nonneg
        neg     x9, x9
        mov     x10, #1
putdec_nonneg:
        add     x11, sp, #31
        mov     w12, #0
        strb    w12, [x11]
        mov     x13, #10
putdec_digit_loop:
        udiv    x14, x9, x13
        msub    x15, x14, x13, x9
        add     w15, w15, #'0'
        sub     x11, x11, #1
        strb    w15, [x11]
        mov     x9, x14
        cbnz    x9, putdec_digit_loop
        cbz     x10, putdec_print
        sub     x11, x11, #1
        mov     w15, #'-'
        strb    w15, [x11]
putdec_print:
        mov     x0, x11
        bl      uart_puts
        ldr     x30, [sp, #32]
        add     sp, sp, #48
        ret

        // The literal pool for `ldr x2, =_start` above.
        .ltorg

// The EL1 vector table: 16 entries of 128 bytes, 2 KiB aligned. Every
// entry panics by name.
        .balign 2048
vectors:
        .rept   16
        .balign 128
        b       exception_panic
        .endr

// M3 Stage A: the park table, 16 slots of 128 bytes, 2 KiB
// aligned. Each slot is `wfe` and a branch back to it, so a core that takes
// an exception here stops, with no stack, no memory access and no output,
// instead of running whatever its VBAR pointed at. EL2_TO_EL1 points
// VBAR_EL2 here first, so an exception taken to EL2 parks. M3's secondary
// entry, `lscbare_secondary_entry`, points VBAR_EL1 here too until its MMU
// is on. The slot a core
// parks in, and ELR and ESR, say what happened, to a debugger or to QEMU's
// `-d int`.
        .balign 2048
park_vectors:
        .rept   16
        .balign 128
0:      wfe
        b       0b
        .endr

// M1 phase 2c step 4 (docs/m1-phase-2c-arch.md, Ask 2, sections 2.1 to
// 2.4): the OS's vector table, `lscbare_vectors`. The stub keeps `vectors`
// above as its boot table: VBAR_EL1 points there until the OS writes
// `arch.sysreg.writeVbarEl1(arch.vectors.table())`, so a program that never
// installs this table behaves as in phase 2b.
//
// The live group is "Current EL with SP_EL0": tasks, the worker loop and the
// stub all run with SPSel = 0. Its synchronous, IRQ and SError slots save
// the interrupted state in a 272-byte frame on SP_EL1, the 16 KiB exception
// stack, and call the program's handler through its thunk
// (`lscbare_on_sync`, `lscbare_on_irq`, `lscbare_on_serror`;
// src/codegen/irq.rs). Every other slot panics with its number, 0 to 15. An
// exception taken while a handler runs comes from SPSel = 1, so it lands in
// the SP_ELx group and panics; nothing runs at EL0 in M2, so the lower-EL
// groups never fire.

// One slot that panics as vector `n`.
        .macro  VECTOR_PANIC n
        .balign 128
        mov     x0, #\n
        b       lscbare_vector_panic
        .endm

        .balign 2048
        .global lscbare_vectors
lscbare_vectors:
        // Current EL with SP_EL0, the live group.
        .balign 128
        b       el1t_sync               // 0: synchronous
        .balign 128
        b       el1t_irq                // 1: IRQ
        VECTOR_PANIC 2                  // FIQ
        .balign 128
        b       el1t_serror             // 3: SError
        // Current EL with SP_ELx: an exception inside a handler.
        VECTOR_PANIC 4
        VECTOR_PANIC 5
        VECTOR_PANIC 6
        VECTOR_PANIC 7
        // Lower EL, AArch64.
        VECTOR_PANIC 8
        VECTOR_PANIC 9
        VECTOR_PANIC 10
        VECTOR_PANIC 11
        // Lower EL, AArch32.
        VECTOR_PANIC 12
        VECTOR_PANIC 13
        VECTOR_PANIC 14
        VECTOR_PANIC 15

// The frame, 272 bytes at the new sp, 16-byte aligned: x0 to x30 (xn at
// 8 * n), then SP_EL0 at 248, ELR_EL1 at 256 and SPSR_EL1 at 264. No FP or
// SIMD state: program.o and platform.o build with -mgeneral-regs-only, and
// the stub never sets CPACR_EL1.FPEN, so an FP instruction traps to the
// synchronous slot instead of running on unsaved state. The CPU selected
// SP_EL1 and masked DAIF on entry.
        .macro  SAVE_FRAME
        sub     sp, sp, #272
        stp     x0, x1, [sp, #0]
        stp     x2, x3, [sp, #16]
        stp     x4, x5, [sp, #32]
        stp     x6, x7, [sp, #48]
        stp     x8, x9, [sp, #64]
        stp     x10, x11, [sp, #80]
        stp     x12, x13, [sp, #96]
        stp     x14, x15, [sp, #112]
        stp     x16, x17, [sp, #128]
        stp     x18, x19, [sp, #144]
        stp     x20, x21, [sp, #160]
        stp     x22, x23, [sp, #176]
        stp     x24, x25, [sp, #192]
        stp     x26, x27, [sp, #208]
        stp     x28, x29, [sp, #224]
        mrs     x0, sp_el0
        stp     x30, x0, [sp, #240]
        mrs     x0, elr_el1
        mrs     x1, spsr_el1
        stp     x0, x1, [sp, #256]
        .endm

// The three live paths. Each handler gets x0 = the frame's address; the
// synchronous and SError handlers also get ESR_EL1, ELR_EL1 and FAR_EL1.
el1t_sync:
        SAVE_FRAME
        mov     x0, sp                  // frame
        mrs     x1, esr_el1
        mrs     x2, elr_el1
        mrs     x3, far_el1
        bl      lscbare_on_sync
        b       lscbare_exception_return

el1t_irq:
        SAVE_FRAME
        mov     x0, sp                  // frame
        bl      lscbare_on_irq
        b       lscbare_exception_return

// An SError is an asynchronous abort: resuming after it runs on corrupt
// state, so a handler that returns panics as vector 3.
el1t_serror:
        SAVE_FRAME
        mov     x0, sp                  // frame
        mrs     x1, esr_el1
        mrs     x2, elr_el1
        mrs     x3, far_el1
        bl      lscbare_on_serror
        mov     x0, #3
        b       lscbare_vector_panic

// Restores the frame and returns to the interrupted code. x0 and x1 are
// scratch until their own `ldp`, after the three system registers. Writing
// SP_EL0 back is a no-op in 2c, since no handler switches tasks; it keeps
// the frame the one record of the interrupted state. `eret` restores PSTATE
// from SPSR_EL1, so the interrupted code gets back its own DAIF.
lscbare_exception_return:
        ldp     x0, x1, [sp, #256]
        msr     elr_el1, x0
        msr     spsr_el1, x1
        ldp     x30, x0, [sp, #240]
        msr     sp_el0, x0
        ldp     x0, x1, [sp, #0]
        ldp     x2, x3, [sp, #16]
        ldp     x4, x5, [sp, #32]
        ldp     x6, x7, [sp, #48]
        ldp     x8, x9, [sp, #64]
        ldp     x10, x11, [sp, #80]
        ldp     x12, x13, [sp, #96]
        ldp     x14, x15, [sp, #112]
        ldp     x16, x17, [sp, #128]
        ldp     x18, x19, [sp, #144]
        ldp     x20, x21, [sp, #160]
        ldp     x22, x23, [sp, #176]
        ldp     x24, x25, [sp, #192]
        ldp     x26, x27, [sp, #208]
        ldp     x28, x29, [sp, #224]
        add     sp, sp, #272
        eret

// `lscbare_vector_panic(x0 = vector n)`: prints
//   bare-metal: panic vector <n> ESR=0x… ELR=0x… FAR=0x…
// with <n> in decimal, then the exit tail of `panic`. An IRQ or FIQ slot
// (n mod 4 is 1 or 2) prints only ELR: an interrupt writes neither ESR_EL1
// nor FAR_EL1, so both would hold an older exception's values. It
// runs at SPSel = 1 (every caller is an exception path), so resetting sp
// resets SP_EL1, as `exception_panic` does. M3: to this core's own
// exception stack top, the per-core block's `exception_stack_top`; while
// TPIDR_EL1 is still 0 (boot_entry clears it, and the stub sets it just
// before `bl lsc.entry`), to the boot core's, `__exception_stack_top`. The
// UART helpers use x0-x15 only, so x19 and x28 survive them. M3 Stage A:
// `panic_owner` comes before anything prints; it keeps x0 = n.
lscbare_vector_panic:
        msr     daifset, #0xf
        bl      panic_owner
        adrp    x1, __exception_stack_top
        add     x1, x1, :lo12:__exception_stack_top
        mrs     x2, tpidr_el1
        cbz     x2, vector_panic_stack
        ldr     x1, [x2, #LSCBARE_CPU_EXCEPTION_STACK_TOP]
vector_panic_stack:
        mov     sp, x1
        mov     x19, x0
        and     x28, x0, #3
        sub     x28, x28, #1            // 0 or 1 for an IRQ or FIQ slot
        adrp    x0, msg_panic
        add     x0, x0, :lo12:msg_panic
        bl      uart_puts
        adrp    x0, msg_vector
        add     x0, x0, :lo12:msg_vector
        bl      uart_puts
        mov     x0, x19
        bl      uart_putdec
        cmp     x28, #1
        b.ls    vector_panic_elr
        adrp    x0, msg_vector_esr
        add     x0, x0, :lo12:msg_vector_esr
        bl      uart_puts
        mrs     x0, esr_el1
        bl      uart_puthex
vector_panic_elr:
        adrp    x0, msg_vector_elr
        add     x0, x0, :lo12:msg_vector_elr
        bl      uart_puts
        mrs     x0, elr_el1
        bl      uart_puthex
        cmp     x28, #1
        b.ls    vector_panic_end
        adrp    x0, msg_vector_far
        add     x0, x0, :lo12:msg_vector_far
        bl      uart_puts
        mrs     x0, far_el1
        bl      uart_puthex
vector_panic_end:
        mov     w0, #10
        bl      uart_putc
        b       panic_exit

// The weak defaults: a program that defines no handler for a live slot
// panics with that slot's number (Ask 2, section 2.3 item 3). The program's
// thunk, a strong definition in program.o, replaces each at link time.
        .weak   lscbare_on_sync
lscbare_on_sync:
        mov     x0, #0
        b       lscbare_vector_panic

        .weak   lscbare_on_irq
lscbare_on_irq:
        mov     x0, #1
        b       lscbare_vector_panic

        .weak   lscbare_on_serror
lscbare_on_serror:
        mov     x0, #3
        b       lscbare_vector_panic

        .section ".rodata", "a"
msg_exit:       .asciz "bare-metal: exit "
msg_panic:      .asciz "bare-metal: panic "
msg_bad_fdt:    .asciz "bad device tree"
msg_no_memory:  .asciz "no /memory node"
msg_short_reg:  .asciz "/memory reg shorter than 16 bytes"
msg_wrong_address: .asciz "image loaded away from its link address"
msg_no_room:    .asciz "no room for the device tree after the image"
msg_exception:  .asciz "unexpected exception"
msg_exception_esr: .asciz "bare-metal: exception esr="
msg_exception_elr: .asciz " elr="
msg_exception_far: .asciz " far="
msg_stack_overflow: .asciz "boot stack overflow"
msg_core_stack_overflow: .asciz "core scheduler stack overflow"
msg_switch_tables_tcr: .asciz "switchTables: tcr walks must be write-back cacheable"
msg_switch_tables_smp: .asciz "switchTables: other cores are started"
msg_vector:     .asciz "vector "
msg_vector_esr: .asciz " ESR="
msg_vector_elr: .asciz " ELR="
msg_vector_far: .asciz " FAR="

        .section ".bss", "aw", @nobits
        // The stack sits lowest in .bss, below the table, so an overflow
        // (recursion is allowed) does not overwrite the live translation
        // table.
        .balign 16
__boot_stack_bottom:
        .space  65536
__boot_stack_top:
        // M1 phase 2b: SP_EL1's 16 KiB exception stack, also below the
        // table. It sits above the boot stack, so a boot stack overflow
        // still runs into the same bytes as in phase 2a. M1 phase 2c step 3:
        // global, for the prologue bound of `[irq]` code, which runs on this
        // stack (src/codegen/irq.rs). Since M3's block v2 that bound reads
        // the per-core block's `exception_stack_limit`, which the stub fills
        // from this symbol for the boot core.
        .balign 16
        .global __exception_stack_bottom
__exception_stack_bottom:
        .space  16384
__exception_stack_top:
        .balign 4096
__l1_table:
        .space  4096
        // The PSCI conduit: 1 = SMC, 0 = HVC. boot_entry stores a guess
        // from the entry level (1 if it entered at EL2), and
        // `lscbare_psci_use_smc` the device tree's `method`. `poweroff` and
        // `lscbare_psci_call` read it.
        .balign 8
psci_conduit:
        .space  8
        // M1 phase 2a: the heap region (runtime/freestanding.lsc's maps),
        // set once before `bl lsc.entry` and read-only from there on.
        .global lscbare_heap_base
lscbare_heap_base:
        .space  8
        .global lscbare_heap_size
lscbare_heap_size:
        .space  8
        // M3 Stage A: the MPIDR_EL1 of the core that ends the run,
        // or 0 until a panic or the exit line takes it (`panic_owner`).
        // After the heap region, since the Rust lsc's
        // tests/freestanding_image.rs read `psci_conduit` at
        // `lscbare_heap_base - 8` (since deleted; no test reads it now).
        .balign 8
panic_owner_word:
        .space  8
        // M1 phase 2b, version 2 in M3: the boot core's per-core block,
        // 128 bytes and 64-byte aligned (the layout is in
        // runtime/freestanding.lsc). The stub fills it above, and points
        // TPIDR_EL1 at it.
        .balign 64
        .global lscbare_cpu0
        .type   lscbare_cpu0, %object
        .size   lscbare_cpu0, 128
lscbare_cpu0:
        .space  128
        // M3 Stage A: each started core's block, by its dense index, 512
        // of them: `lscbare_start_core` (runtime/tasks.lsc) fills an entry,
        // and `lscbare_core_online` (runtime/freestanding.lsc) reads it.
        .balign 8
        .global lscbare_cpus
        .type   lscbare_cpus, %object
        .size   lscbare_cpus, 4096
lscbare_cpus:
        .space  4096
        // M3 Stage A: 1 from just before the first `CPU_ON` on
        // (`lscbare_start_core`). `lscbare_switch_tables` above refuses to
        // run once it is set.
        .global lscbare_smp_started
        .type   lscbare_smp_started, %object
        .size   lscbare_smp_started, 8
lscbare_smp_started:
        .space  8
