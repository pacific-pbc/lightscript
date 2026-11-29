# The `== fixups` listing of compiler/arm64/tests, in LLVM's arm64
# assembly: one instruction per line, in the order the program prints them,
# then the data its ADRP and ADD pairs name, in .bss so no file holds it.
# fixups.hex holds the bytes of each instruction once ld.lld has linked
# them where the program links them: the text at 0x1000004a8 and the data
# at 0x100004000, as a Mach-O layout puts them (compiler/arm64/tests):
#   clang --target=aarch64-linux-gnu -c fixups.s -o fixups.o
#   clang --target=aarch64-linux-gnu -nostdlib -static -fuse-ld=lld \
#     -Wl,--no-relax,-Ttext=0x1000004a8,--section-start=.bss=0x100004000 \
#     -Wl,-e,0x1000004a8 fixups.o -o fixups
# and the .text section of fixups, four bytes to a line in memory order.
# tests/compiler_arm64.rs checks the program against both files, and makes
# fixups.hex again from this file when clang and ld.lld are there.
.text
.Ltop: nop
b .Lahead
b.eq .Lahead
bl .Lcallee
adrp x0, .Ld0
add x0, x0, :lo12:.Ld0
.Lback: nop
b .Ltop
b.ne .Lback
bl .Ltop
adrp x30, .Ld4
add x30, x30, :lo12:.Ld4
.Lself: b .Lself
b.eq .Lahead
b.eq .Lback
adrp x0, .Ld0
add x0, x0, :lo12:.Ld0
b.ne .Lahead
b.ne .Lback
adrp x1, .Ld1
add x1, x1, :lo12:.Ld1
b.hs .Lahead
b.hs .Lback
adrp x2, .Ld2
add x2, x2, :lo12:.Ld2
b.lo .Lahead
b.lo .Lback
adrp x3, .Ld3
add x3, x3, :lo12:.Ld3
b.mi .Lahead
b.mi .Lback
adrp x4, .Ld4
add x4, x4, :lo12:.Ld4
b.pl .Lahead
b.pl .Lback
adrp x5, .Ld0
add x5, x5, :lo12:.Ld0
b.vs .Lahead
b.vs .Lback
adrp x6, .Ld1
add x6, x6, :lo12:.Ld1
b.vc .Lahead
b.vc .Lback
adrp x7, .Ld2
add x7, x7, :lo12:.Ld2
b.hi .Lahead
b.hi .Lback
adrp x8, .Ld3
add x8, x8, :lo12:.Ld3
b.ls .Lahead
b.ls .Lback
adrp x9, .Ld4
add x9, x9, :lo12:.Ld4
b.ge .Lahead
b.ge .Lback
adrp x10, .Ld0
add x10, x10, :lo12:.Ld0
b.lt .Lahead
b.lt .Lback
adrp x11, .Ld1
add x11, x11, :lo12:.Ld1
b.gt .Lahead
b.gt .Lback
adrp x12, .Ld2
add x12, x12, :lo12:.Ld2
b.le .Lahead
b.le .Lback
adrp x13, .Ld3
add x13, x13, :lo12:.Ld3
b.al .Lahead
b.al .Lback
adrp x14, .Ld4
add x14, x14, :lo12:.Ld4
cbz x3, .Lahead
cbnz x7, .Lback
adr x9, .Lahead
adr x10, .Lback
.Lahead: nop
b .Lahead
.Lcallee: bl .Lcallee
ret
.bss
.Ld0: .space 8
.Ld1: .space 4087
.Ld2: .space 1
.Ld3: .space 1188944
.Ld4: .space 1
