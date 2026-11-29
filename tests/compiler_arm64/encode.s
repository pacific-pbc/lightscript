# The `== encode` listing of compiler/arm64/tests, in LLVM's arm64
# assembly: one instruction per line, in the order the program prints them.
# encode.hex holds the bytes that LLVM's assembler gives for each line:
#   clang --target=aarch64-linux-gnu -c encode.s -o encode.o
# and the .text section of encode.o, four bytes to a line in memory order.
# tests/compiler_arm64.rs checks the program against both files, and makes
# encode.hex again from this file when clang can assemble for arm64.
.text
.arch_extension sha2
.arch_extension lse
movz x0, #0
movz x1, #1, lsl #16
movz x2, #4660, lsl #32
movz x3, #32768, lsl #48
movz x4, #65535
movz x5, #0, lsl #16
movz x6, #1, lsl #32
movz x7, #4660, lsl #48
movz x8, #32768
movz x9, #65535, lsl #16
movz x10, #0, lsl #32
movz x11, #1, lsl #48
movz x12, #4660
movz x13, #32768, lsl #16
movz x14, #65535, lsl #32
movz x15, #0, lsl #48
movz x16, #1
movz x17, #4660, lsl #16
movz x18, #32768, lsl #32
movz x19, #65535, lsl #48
movz x20, #0
movz x21, #1, lsl #16
movz x22, #4660, lsl #32
movz x23, #32768, lsl #48
movz x24, #65535
movz x25, #0, lsl #16
movz x26, #1, lsl #32
movz x27, #4660, lsl #48
movz x28, #32768
movz x29, #65535, lsl #16
movz x30, #0, lsl #32
movz xzr, #1, lsl #48
movz x0, #0
movz x0, #0, lsl #16
movz x0, #0, lsl #32
movz x0, #0, lsl #48
movz x0, #1
movz x0, #1, lsl #16
movz x0, #1, lsl #32
movz x0, #1, lsl #48
movz x0, #4660
movz x0, #4660, lsl #16
movz x0, #4660, lsl #32
movz x0, #4660, lsl #48
movz x0, #32768
movz x0, #32768, lsl #16
movz x0, #32768, lsl #32
movz x0, #32768, lsl #48
movz x0, #65535
movz x0, #65535, lsl #16
movz x0, #65535, lsl #32
movz x0, #65535, lsl #48
movk x0, #0
movk x1, #1, lsl #16
movk x2, #4660, lsl #32
movk x3, #32768, lsl #48
movk x4, #65535
movk x5, #0, lsl #16
movk x6, #1, lsl #32
movk x7, #4660, lsl #48
movk x8, #32768
movk x9, #65535, lsl #16
movk x10, #0, lsl #32
movk x11, #1, lsl #48
movk x12, #4660
movk x13, #32768, lsl #16
movk x14, #65535, lsl #32
movk x15, #0, lsl #48
movk x16, #1
movk x17, #4660, lsl #16
movk x18, #32768, lsl #32
movk x19, #65535, lsl #48
movk x20, #0
movk x21, #1, lsl #16
movk x22, #4660, lsl #32
movk x23, #32768, lsl #48
movk x24, #65535
movk x25, #0, lsl #16
movk x26, #1, lsl #32
movk x27, #4660, lsl #48
movk x28, #32768
movk x29, #65535, lsl #16
movk x30, #0, lsl #32
movk xzr, #1, lsl #48
movk x0, #0
movk x0, #0, lsl #16
movk x0, #0, lsl #32
movk x0, #0, lsl #48
movk x0, #1
movk x0, #1, lsl #16
movk x0, #1, lsl #32
movk x0, #1, lsl #48
movk x0, #4660
movk x0, #4660, lsl #16
movk x0, #4660, lsl #32
movk x0, #4660, lsl #48
movk x0, #32768
movk x0, #32768, lsl #16
movk x0, #32768, lsl #32
movk x0, #32768, lsl #48
movk x0, #65535
movk x0, #65535, lsl #16
movk x0, #65535, lsl #32
movk x0, #65535, lsl #48
movn x0, #0
movn x1, #1, lsl #16
movn x2, #4660, lsl #32
movn x3, #32768, lsl #48
movn x4, #65535
movn x5, #0, lsl #16
movn x6, #1, lsl #32
movn x7, #4660, lsl #48
movn x8, #32768
movn x9, #65535, lsl #16
movn x10, #0, lsl #32
movn x11, #1, lsl #48
movn x12, #4660
movn x13, #32768, lsl #16
movn x14, #65535, lsl #32
movn x15, #0, lsl #48
movn x16, #1
movn x17, #4660, lsl #16
movn x18, #32768, lsl #32
movn x19, #65535, lsl #48
movn x20, #0
movn x21, #1, lsl #16
movn x22, #4660, lsl #32
movn x23, #32768, lsl #48
movn x24, #65535
movn x25, #0, lsl #16
movn x26, #1, lsl #32
movn x27, #4660, lsl #48
movn x28, #32768
movn x29, #65535, lsl #16
movn x30, #0, lsl #32
movn xzr, #1, lsl #48
movn x0, #0
movn x0, #0, lsl #16
movn x0, #0, lsl #32
movn x0, #0, lsl #48
movn x0, #1
movn x0, #1, lsl #16
movn x0, #1, lsl #32
movn x0, #1, lsl #48
movn x0, #4660
movn x0, #4660, lsl #16
movn x0, #4660, lsl #32
movn x0, #4660, lsl #48
movn x0, #32768
movn x0, #32768, lsl #16
movn x0, #32768, lsl #32
movn x0, #32768, lsl #48
movn x0, #65535
movn x0, #65535, lsl #16
movn x0, #65535, lsl #32
movn x0, #65535, lsl #48
svc #0
svc #128
svc #65535
nop
udf #0
udf #1
udf #65535
brk #0
brk #1
brk #65535
isb
yield
adrp x0, #0
adrp x1, #4096
adrp x2, #-4096
adrp x3, #8192
adrp x4, #50565120
adrp x5, #4294963200
adrp x6, #-4294967296
adrp x7, #0
adrp x8, #4096
adrp x9, #-4096
adrp x10, #8192
adrp x11, #50565120
adrp x12, #4294963200
adrp x13, #-4294967296
adrp x14, #0
adrp x15, #4096
adrp x16, #-4096
adrp x17, #8192
adrp x18, #50565120
adrp x19, #4294963200
adrp x20, #-4294967296
adrp x21, #0
adrp x22, #4096
adrp x23, #-4096
adrp x24, #8192
adrp x25, #50565120
adrp x26, #4294963200
adrp x27, #-4294967296
adrp x28, #0
adrp x29, #4096
adrp x30, #-4096
adrp x0, #0
adrp x0, #4096
adrp x0, #-4096
adrp x0, #8192
adrp x0, #50565120
adrp x0, #4294963200
adrp x0, #-4294967296
adr x0, #0
adr x1, #1
adr x2, #-1
adr x3, #2
adr x4, #12345
adr x5, #1048575
adr x6, #-1048576
adr x7, #0
adr x8, #1
adr x9, #-1
adr x10, #2
adr x11, #12345
adr x12, #1048575
adr x13, #-1048576
adr x14, #0
adr x15, #1
adr x16, #-1
adr x17, #2
adr x18, #12345
adr x19, #1048575
adr x20, #-1048576
adr x21, #0
adr x22, #1
adr x23, #-1
adr x24, #2
adr x25, #12345
adr x26, #1048575
adr x27, #-1048576
adr x28, #0
adr x29, #1
adr x30, #-1
adr x0, #0
adr x0, #1
adr x0, #-1
adr x0, #2
adr x0, #12345
adr x0, #1048575
adr x0, #-1048576
add x0, x0, #0
add x0, x1, #1, lsl #12
add x0, sp, #16
add x1, x1, #4095, lsl #12
add x1, x2, #0
add x1, x30, #1, lsl #12
add x2, x2, #16
add x2, x3, #4095, lsl #12
add x2, x29, #0
add x3, x3, #1, lsl #12
add x3, x4, #16
add x3, x28, #4095, lsl #12
add x4, x4, #0
add x4, x5, #1, lsl #12
add x4, x27, #16
add x5, x5, #4095, lsl #12
add x5, x6, #0
add x5, x26, #1, lsl #12
add x6, x6, #16
add x6, x7, #4095, lsl #12
add x6, x25, #0
add x7, x7, #1, lsl #12
add x7, x8, #16
add x7, x24, #4095, lsl #12
add x8, x8, #0
add x8, x9, #1, lsl #12
add x8, x23, #16
add x9, x9, #4095, lsl #12
add x9, x10, #0
add x9, x22, #1, lsl #12
add x10, x10, #16
add x10, x11, #4095, lsl #12
add x10, x21, #0
add x11, x11, #1, lsl #12
add x11, x12, #16
add x11, x20, #4095, lsl #12
add x12, x12, #0
add x12, x13, #1, lsl #12
add x12, x19, #16
add x13, x13, #4095, lsl #12
add x13, x14, #0
add x13, x18, #1, lsl #12
add x14, x14, #16
add x14, x15, #4095, lsl #12
add x14, x17, #0
add x15, x15, #1, lsl #12
add x15, x16, #16
add x16, x16, #4095, lsl #12
add x16, x17, #0
add x16, x15, #1, lsl #12
add x17, x17, #16
add x17, x18, #4095, lsl #12
add x17, x14, #0
add x18, x18, #1, lsl #12
add x18, x19, #16
add x18, x13, #4095, lsl #12
add x19, x19, #0
add x19, x20, #1, lsl #12
add x19, x12, #16
add x20, x20, #4095, lsl #12
add x20, x21, #0
add x20, x11, #1, lsl #12
add x21, x21, #16
add x21, x22, #4095, lsl #12
add x21, x10, #0
add x22, x22, #1, lsl #12
add x22, x23, #16
add x22, x9, #4095, lsl #12
add x23, x23, #0
add x23, x24, #1, lsl #12
add x23, x8, #16
add x24, x24, #4095, lsl #12
add x24, x25, #0
add x24, x7, #1, lsl #12
add x25, x25, #16
add x25, x26, #4095, lsl #12
add x25, x6, #0
add x26, x26, #1, lsl #12
add x26, x27, #16
add x26, x5, #4095, lsl #12
add x27, x27, #0
add x27, x28, #1, lsl #12
add x27, x4, #16
add x28, x28, #4095, lsl #12
add x28, x29, #0
add x28, x3, #1, lsl #12
add x29, x29, #16
add x29, x30, #4095, lsl #12
add x29, x2, #0
add x30, x30, #1, lsl #12
add x30, sp, #16
add x30, x1, #4095, lsl #12
add sp, sp, #0
add sp, x0, #1, lsl #12
add x1, x2, #0
add x1, x2, #0, lsl #12
add x1, x2, #1
add x1, x2, #1, lsl #12
add x1, x2, #16
add x1, x2, #16, lsl #12
add x1, x2, #4095
add x1, x2, #4095, lsl #12
sub x0, x0, #0
sub x0, x1, #1, lsl #12
sub x0, sp, #16
sub x1, x1, #4095, lsl #12
sub x1, x2, #0
sub x1, x30, #1, lsl #12
sub x2, x2, #16
sub x2, x3, #4095, lsl #12
sub x2, x29, #0
sub x3, x3, #1, lsl #12
sub x3, x4, #16
sub x3, x28, #4095, lsl #12
sub x4, x4, #0
sub x4, x5, #1, lsl #12
sub x4, x27, #16
sub x5, x5, #4095, lsl #12
sub x5, x6, #0
sub x5, x26, #1, lsl #12
sub x6, x6, #16
sub x6, x7, #4095, lsl #12
sub x6, x25, #0
sub x7, x7, #1, lsl #12
sub x7, x8, #16
sub x7, x24, #4095, lsl #12
sub x8, x8, #0
sub x8, x9, #1, lsl #12
sub x8, x23, #16
sub x9, x9, #4095, lsl #12
sub x9, x10, #0
sub x9, x22, #1, lsl #12
sub x10, x10, #16
sub x10, x11, #4095, lsl #12
sub x10, x21, #0
sub x11, x11, #1, lsl #12
sub x11, x12, #16
sub x11, x20, #4095, lsl #12
sub x12, x12, #0
sub x12, x13, #1, lsl #12
sub x12, x19, #16
sub x13, x13, #4095, lsl #12
sub x13, x14, #0
sub x13, x18, #1, lsl #12
sub x14, x14, #16
sub x14, x15, #4095, lsl #12
sub x14, x17, #0
sub x15, x15, #1, lsl #12
sub x15, x16, #16
sub x16, x16, #4095, lsl #12
sub x16, x17, #0
sub x16, x15, #1, lsl #12
sub x17, x17, #16
sub x17, x18, #4095, lsl #12
sub x17, x14, #0
sub x18, x18, #1, lsl #12
sub x18, x19, #16
sub x18, x13, #4095, lsl #12
sub x19, x19, #0
sub x19, x20, #1, lsl #12
sub x19, x12, #16
sub x20, x20, #4095, lsl #12
sub x20, x21, #0
sub x20, x11, #1, lsl #12
sub x21, x21, #16
sub x21, x22, #4095, lsl #12
sub x21, x10, #0
sub x22, x22, #1, lsl #12
sub x22, x23, #16
sub x22, x9, #4095, lsl #12
sub x23, x23, #0
sub x23, x24, #1, lsl #12
sub x23, x8, #16
sub x24, x24, #4095, lsl #12
sub x24, x25, #0
sub x24, x7, #1, lsl #12
sub x25, x25, #16
sub x25, x26, #4095, lsl #12
sub x25, x6, #0
sub x26, x26, #1, lsl #12
sub x26, x27, #16
sub x26, x5, #4095, lsl #12
sub x27, x27, #0
sub x27, x28, #1, lsl #12
sub x27, x4, #16
sub x28, x28, #4095, lsl #12
sub x28, x29, #0
sub x28, x3, #1, lsl #12
sub x29, x29, #16
sub x29, x30, #4095, lsl #12
sub x29, x2, #0
sub x30, x30, #1, lsl #12
sub x30, sp, #16
sub x30, x1, #4095, lsl #12
sub sp, sp, #0
sub sp, x0, #1, lsl #12
sub x1, x2, #0
sub x1, x2, #0, lsl #12
sub x1, x2, #1
sub x1, x2, #1, lsl #12
sub x1, x2, #16
sub x1, x2, #16, lsl #12
sub x1, x2, #4095
sub x1, x2, #4095, lsl #12
cmp x0, #0
cmp x1, #1
cmp x2, #16
cmp x3, #4095
cmp x4, #0
cmp x5, #1
cmp x6, #16
cmp x7, #4095
cmp x8, #0
cmp x9, #1
cmp x10, #16
cmp x11, #4095
cmp x12, #0
cmp x13, #1
cmp x14, #16
cmp x15, #4095
cmp x16, #0
cmp x17, #1
cmp x18, #16
cmp x19, #4095
cmp x20, #0
cmp x21, #1
cmp x22, #16
cmp x23, #4095
cmp x24, #0
cmp x25, #1
cmp x26, #16
cmp x27, #4095
cmp x28, #0
cmp x29, #1
cmp x30, #16
cmp sp, #4095
mov x29, sp
mov sp, x29
mov x0, sp
mov sp, x0
add x0, x0, x7
add x7, x0, x0
sub x0, x0, x7
sub x7, x0, x0
cmp x0, x0
mov x0, x0
add x0, x1, x7
add x7, x0, x1
sub x0, x1, x7
sub x7, x0, x1
cmp x0, x1
mov x0, x1
add x0, xzr, x7
add x7, x0, xzr
sub x0, xzr, x7
sub x7, x0, xzr
cmp x0, xzr
mov x0, xzr
add x1, x1, x8
add x8, x1, x1
sub x1, x1, x8
sub x8, x1, x1
cmp x1, x1
mov x1, x1
add x1, x2, x8
add x8, x1, x2
sub x1, x2, x8
sub x8, x1, x2
cmp x1, x2
mov x1, x2
add x1, x30, x8
add x8, x1, x30
sub x1, x30, x8
sub x8, x1, x30
cmp x1, x30
mov x1, x30
add x2, x2, x9
add x9, x2, x2
sub x2, x2, x9
sub x9, x2, x2
cmp x2, x2
mov x2, x2
add x2, x3, x9
add x9, x2, x3
sub x2, x3, x9
sub x9, x2, x3
cmp x2, x3
mov x2, x3
add x2, x29, x9
add x9, x2, x29
sub x2, x29, x9
sub x9, x2, x29
cmp x2, x29
mov x2, x29
add x3, x3, x10
add x10, x3, x3
sub x3, x3, x10
sub x10, x3, x3
cmp x3, x3
mov x3, x3
add x3, x4, x10
add x10, x3, x4
sub x3, x4, x10
sub x10, x3, x4
cmp x3, x4
mov x3, x4
add x3, x28, x10
add x10, x3, x28
sub x3, x28, x10
sub x10, x3, x28
cmp x3, x28
mov x3, x28
add x4, x4, x11
add x11, x4, x4
sub x4, x4, x11
sub x11, x4, x4
cmp x4, x4
mov x4, x4
add x4, x5, x11
add x11, x4, x5
sub x4, x5, x11
sub x11, x4, x5
cmp x4, x5
mov x4, x5
add x4, x27, x11
add x11, x4, x27
sub x4, x27, x11
sub x11, x4, x27
cmp x4, x27
mov x4, x27
add x5, x5, x12
add x12, x5, x5
sub x5, x5, x12
sub x12, x5, x5
cmp x5, x5
mov x5, x5
add x5, x6, x12
add x12, x5, x6
sub x5, x6, x12
sub x12, x5, x6
cmp x5, x6
mov x5, x6
add x5, x26, x12
add x12, x5, x26
sub x5, x26, x12
sub x12, x5, x26
cmp x5, x26
mov x5, x26
add x6, x6, x13
add x13, x6, x6
sub x6, x6, x13
sub x13, x6, x6
cmp x6, x6
mov x6, x6
add x6, x7, x13
add x13, x6, x7
sub x6, x7, x13
sub x13, x6, x7
cmp x6, x7
mov x6, x7
add x6, x25, x13
add x13, x6, x25
sub x6, x25, x13
sub x13, x6, x25
cmp x6, x25
mov x6, x25
add x7, x7, x14
add x14, x7, x7
sub x7, x7, x14
sub x14, x7, x7
cmp x7, x7
mov x7, x7
add x7, x8, x14
add x14, x7, x8
sub x7, x8, x14
sub x14, x7, x8
cmp x7, x8
mov x7, x8
add x7, x24, x14
add x14, x7, x24
sub x7, x24, x14
sub x14, x7, x24
cmp x7, x24
mov x7, x24
add x8, x8, x15
add x15, x8, x8
sub x8, x8, x15
sub x15, x8, x8
cmp x8, x8
mov x8, x8
add x8, x9, x15
add x15, x8, x9
sub x8, x9, x15
sub x15, x8, x9
cmp x8, x9
mov x8, x9
add x8, x23, x15
add x15, x8, x23
sub x8, x23, x15
sub x15, x8, x23
cmp x8, x23
mov x8, x23
add x9, x9, x16
add x16, x9, x9
sub x9, x9, x16
sub x16, x9, x9
cmp x9, x9
mov x9, x9
add x9, x10, x16
add x16, x9, x10
sub x9, x10, x16
sub x16, x9, x10
cmp x9, x10
mov x9, x10
add x9, x22, x16
add x16, x9, x22
sub x9, x22, x16
sub x16, x9, x22
cmp x9, x22
mov x9, x22
add x10, x10, x17
add x17, x10, x10
sub x10, x10, x17
sub x17, x10, x10
cmp x10, x10
mov x10, x10
add x10, x11, x17
add x17, x10, x11
sub x10, x11, x17
sub x17, x10, x11
cmp x10, x11
mov x10, x11
add x10, x21, x17
add x17, x10, x21
sub x10, x21, x17
sub x17, x10, x21
cmp x10, x21
mov x10, x21
add x11, x11, x18
add x18, x11, x11
sub x11, x11, x18
sub x18, x11, x11
cmp x11, x11
mov x11, x11
add x11, x12, x18
add x18, x11, x12
sub x11, x12, x18
sub x18, x11, x12
cmp x11, x12
mov x11, x12
add x11, x20, x18
add x18, x11, x20
sub x11, x20, x18
sub x18, x11, x20
cmp x11, x20
mov x11, x20
add x12, x12, x19
add x19, x12, x12
sub x12, x12, x19
sub x19, x12, x12
cmp x12, x12
mov x12, x12
add x12, x13, x19
add x19, x12, x13
sub x12, x13, x19
sub x19, x12, x13
cmp x12, x13
mov x12, x13
add x12, x19, x19
add x19, x12, x19
sub x12, x19, x19
sub x19, x12, x19
cmp x12, x19
mov x12, x19
add x13, x13, x20
add x20, x13, x13
sub x13, x13, x20
sub x20, x13, x13
cmp x13, x13
mov x13, x13
add x13, x14, x20
add x20, x13, x14
sub x13, x14, x20
sub x20, x13, x14
cmp x13, x14
mov x13, x14
add x13, x18, x20
add x20, x13, x18
sub x13, x18, x20
sub x20, x13, x18
cmp x13, x18
mov x13, x18
add x14, x14, x21
add x21, x14, x14
sub x14, x14, x21
sub x21, x14, x14
cmp x14, x14
mov x14, x14
add x14, x15, x21
add x21, x14, x15
sub x14, x15, x21
sub x21, x14, x15
cmp x14, x15
mov x14, x15
add x14, x17, x21
add x21, x14, x17
sub x14, x17, x21
sub x21, x14, x17
cmp x14, x17
mov x14, x17
add x15, x15, x22
add x22, x15, x15
sub x15, x15, x22
sub x22, x15, x15
cmp x15, x15
mov x15, x15
add x15, x16, x22
add x22, x15, x16
sub x15, x16, x22
sub x22, x15, x16
cmp x15, x16
mov x15, x16
add x16, x16, x23
add x23, x16, x16
sub x16, x16, x23
sub x23, x16, x16
cmp x16, x16
mov x16, x16
add x16, x17, x23
add x23, x16, x17
sub x16, x17, x23
sub x23, x16, x17
cmp x16, x17
mov x16, x17
add x16, x15, x23
add x23, x16, x15
sub x16, x15, x23
sub x23, x16, x15
cmp x16, x15
mov x16, x15
add x17, x17, x24
add x24, x17, x17
sub x17, x17, x24
sub x24, x17, x17
cmp x17, x17
mov x17, x17
add x17, x18, x24
add x24, x17, x18
sub x17, x18, x24
sub x24, x17, x18
cmp x17, x18
mov x17, x18
add x17, x14, x24
add x24, x17, x14
sub x17, x14, x24
sub x24, x17, x14
cmp x17, x14
mov x17, x14
add x18, x18, x25
add x25, x18, x18
sub x18, x18, x25
sub x25, x18, x18
cmp x18, x18
mov x18, x18
add x18, x19, x25
add x25, x18, x19
sub x18, x19, x25
sub x25, x18, x19
cmp x18, x19
mov x18, x19
add x18, x13, x25
add x25, x18, x13
sub x18, x13, x25
sub x25, x18, x13
cmp x18, x13
mov x18, x13
add x19, x19, x26
add x26, x19, x19
sub x19, x19, x26
sub x26, x19, x19
cmp x19, x19
mov x19, x19
add x19, x20, x26
add x26, x19, x20
sub x19, x20, x26
sub x26, x19, x20
cmp x19, x20
mov x19, x20
add x19, x12, x26
add x26, x19, x12
sub x19, x12, x26
sub x26, x19, x12
cmp x19, x12
mov x19, x12
add x20, x20, x27
add x27, x20, x20
sub x20, x20, x27
sub x27, x20, x20
cmp x20, x20
mov x20, x20
add x20, x21, x27
add x27, x20, x21
sub x20, x21, x27
sub x27, x20, x21
cmp x20, x21
mov x20, x21
add x20, x11, x27
add x27, x20, x11
sub x20, x11, x27
sub x27, x20, x11
cmp x20, x11
mov x20, x11
add x21, x21, x28
add x28, x21, x21
sub x21, x21, x28
sub x28, x21, x21
cmp x21, x21
mov x21, x21
add x21, x22, x28
add x28, x21, x22
sub x21, x22, x28
sub x28, x21, x22
cmp x21, x22
mov x21, x22
add x21, x10, x28
add x28, x21, x10
sub x21, x10, x28
sub x28, x21, x10
cmp x21, x10
mov x21, x10
add x22, x22, x29
add x29, x22, x22
sub x22, x22, x29
sub x29, x22, x22
cmp x22, x22
mov x22, x22
add x22, x23, x29
add x29, x22, x23
sub x22, x23, x29
sub x29, x22, x23
cmp x22, x23
mov x22, x23
add x22, x9, x29
add x29, x22, x9
sub x22, x9, x29
sub x29, x22, x9
cmp x22, x9
mov x22, x9
add x23, x23, x30
add x30, x23, x23
sub x23, x23, x30
sub x30, x23, x23
cmp x23, x23
mov x23, x23
add x23, x24, x30
add x30, x23, x24
sub x23, x24, x30
sub x30, x23, x24
cmp x23, x24
mov x23, x24
add x23, x8, x30
add x30, x23, x8
sub x23, x8, x30
sub x30, x23, x8
cmp x23, x8
mov x23, x8
add x24, x24, xzr
add xzr, x24, x24
sub x24, x24, xzr
sub xzr, x24, x24
cmp x24, x24
mov x24, x24
add x24, x25, xzr
add xzr, x24, x25
sub x24, x25, xzr
sub xzr, x24, x25
cmp x24, x25
mov x24, x25
add x24, x7, xzr
add xzr, x24, x7
sub x24, x7, xzr
sub xzr, x24, x7
cmp x24, x7
mov x24, x7
add x25, x25, x0
add x0, x25, x25
sub x25, x25, x0
sub x0, x25, x25
cmp x25, x25
mov x25, x25
add x25, x26, x0
add x0, x25, x26
sub x25, x26, x0
sub x0, x25, x26
cmp x25, x26
mov x25, x26
add x25, x6, x0
add x0, x25, x6
sub x25, x6, x0
sub x0, x25, x6
cmp x25, x6
mov x25, x6
add x26, x26, x1
add x1, x26, x26
sub x26, x26, x1
sub x1, x26, x26
cmp x26, x26
mov x26, x26
add x26, x27, x1
add x1, x26, x27
sub x26, x27, x1
sub x1, x26, x27
cmp x26, x27
mov x26, x27
add x26, x5, x1
add x1, x26, x5
sub x26, x5, x1
sub x1, x26, x5
cmp x26, x5
mov x26, x5
add x27, x27, x2
add x2, x27, x27
sub x27, x27, x2
sub x2, x27, x27
cmp x27, x27
mov x27, x27
add x27, x28, x2
add x2, x27, x28
sub x27, x28, x2
sub x2, x27, x28
cmp x27, x28
mov x27, x28
add x27, x4, x2
add x2, x27, x4
sub x27, x4, x2
sub x2, x27, x4
cmp x27, x4
mov x27, x4
add x28, x28, x3
add x3, x28, x28
sub x28, x28, x3
sub x3, x28, x28
cmp x28, x28
mov x28, x28
add x28, x29, x3
add x3, x28, x29
sub x28, x29, x3
sub x3, x28, x29
cmp x28, x29
mov x28, x29
add x28, x3, x3
add x3, x28, x3
sub x28, x3, x3
sub x3, x28, x3
cmp x28, x3
mov x28, x3
add x29, x29, x4
add x4, x29, x29
sub x29, x29, x4
sub x4, x29, x29
cmp x29, x29
mov x29, x29
add x29, x30, x4
add x4, x29, x30
sub x29, x30, x4
sub x4, x29, x30
cmp x29, x30
mov x29, x30
add x29, x2, x4
add x4, x29, x2
sub x29, x2, x4
sub x4, x29, x2
cmp x29, x2
mov x29, x2
add x30, x30, x5
add x5, x30, x30
sub x30, x30, x5
sub x5, x30, x30
cmp x30, x30
mov x30, x30
add x30, xzr, x5
add x5, x30, xzr
sub x30, xzr, x5
sub x5, x30, xzr
cmp x30, xzr
mov x30, xzr
add x30, x1, x5
add x5, x30, x1
sub x30, x1, x5
sub x5, x30, x1
cmp x30, x1
mov x30, x1
add xzr, xzr, x6
add x6, xzr, xzr
sub xzr, xzr, x6
sub x6, xzr, xzr
cmp xzr, xzr
mov xzr, xzr
add xzr, x0, x6
add x6, xzr, x0
sub xzr, x0, x6
sub x6, xzr, x0
cmp xzr, x0
mov xzr, x0
ldr x0, [x0]
str x0, [x0]
ldr x0, [x1, #8]
str x0, [x1, #8]
ldr x0, [sp, #16]
str x0, [sp, #16]
ldr x1, [x1, #32760]
str x1, [x1, #32760]
ldr x1, [x2]
str x1, [x2]
ldr x1, [x30, #8]
str x1, [x30, #8]
ldr x2, [x2, #16]
str x2, [x2, #16]
ldr x2, [x3, #32760]
str x2, [x3, #32760]
ldr x2, [x29]
str x2, [x29]
ldr x3, [x3, #8]
str x3, [x3, #8]
ldr x3, [x4, #16]
str x3, [x4, #16]
ldr x3, [x28, #32760]
str x3, [x28, #32760]
ldr x4, [x4]
str x4, [x4]
ldr x4, [x5, #8]
str x4, [x5, #8]
ldr x4, [x27, #16]
str x4, [x27, #16]
ldr x5, [x5, #32760]
str x5, [x5, #32760]
ldr x5, [x6]
str x5, [x6]
ldr x5, [x26, #8]
str x5, [x26, #8]
ldr x6, [x6, #16]
str x6, [x6, #16]
ldr x6, [x7, #32760]
str x6, [x7, #32760]
ldr x6, [x25]
str x6, [x25]
ldr x7, [x7, #8]
str x7, [x7, #8]
ldr x7, [x8, #16]
str x7, [x8, #16]
ldr x7, [x24, #32760]
str x7, [x24, #32760]
ldr x8, [x8]
str x8, [x8]
ldr x8, [x9, #8]
str x8, [x9, #8]
ldr x8, [x23, #16]
str x8, [x23, #16]
ldr x9, [x9, #32760]
str x9, [x9, #32760]
ldr x9, [x10]
str x9, [x10]
ldr x9, [x22, #8]
str x9, [x22, #8]
ldr x10, [x10, #16]
str x10, [x10, #16]
ldr x10, [x11, #32760]
str x10, [x11, #32760]
ldr x10, [x21]
str x10, [x21]
ldr x11, [x11, #8]
str x11, [x11, #8]
ldr x11, [x12, #16]
str x11, [x12, #16]
ldr x11, [x20, #32760]
str x11, [x20, #32760]
ldr x12, [x12]
str x12, [x12]
ldr x12, [x13, #8]
str x12, [x13, #8]
ldr x12, [x19, #16]
str x12, [x19, #16]
ldr x13, [x13, #32760]
str x13, [x13, #32760]
ldr x13, [x14]
str x13, [x14]
ldr x13, [x18, #8]
str x13, [x18, #8]
ldr x14, [x14, #16]
str x14, [x14, #16]
ldr x14, [x15, #32760]
str x14, [x15, #32760]
ldr x14, [x17]
str x14, [x17]
ldr x15, [x15, #8]
str x15, [x15, #8]
ldr x15, [x16, #16]
str x15, [x16, #16]
ldr x16, [x16, #32760]
str x16, [x16, #32760]
ldr x16, [x17]
str x16, [x17]
ldr x16, [x15, #8]
str x16, [x15, #8]
ldr x17, [x17, #16]
str x17, [x17, #16]
ldr x17, [x18, #32760]
str x17, [x18, #32760]
ldr x17, [x14]
str x17, [x14]
ldr x18, [x18, #8]
str x18, [x18, #8]
ldr x18, [x19, #16]
str x18, [x19, #16]
ldr x18, [x13, #32760]
str x18, [x13, #32760]
ldr x19, [x19]
str x19, [x19]
ldr x19, [x20, #8]
str x19, [x20, #8]
ldr x19, [x12, #16]
str x19, [x12, #16]
ldr x20, [x20, #32760]
str x20, [x20, #32760]
ldr x20, [x21]
str x20, [x21]
ldr x20, [x11, #8]
str x20, [x11, #8]
ldr x21, [x21, #16]
str x21, [x21, #16]
ldr x21, [x22, #32760]
str x21, [x22, #32760]
ldr x21, [x10]
str x21, [x10]
ldr x22, [x22, #8]
str x22, [x22, #8]
ldr x22, [x23, #16]
str x22, [x23, #16]
ldr x22, [x9, #32760]
str x22, [x9, #32760]
ldr x23, [x23]
str x23, [x23]
ldr x23, [x24, #8]
str x23, [x24, #8]
ldr x23, [x8, #16]
str x23, [x8, #16]
ldr x24, [x24, #32760]
str x24, [x24, #32760]
ldr x24, [x25]
str x24, [x25]
ldr x24, [x7, #8]
str x24, [x7, #8]
ldr x25, [x25, #16]
str x25, [x25, #16]
ldr x25, [x26, #32760]
str x25, [x26, #32760]
ldr x25, [x6]
str x25, [x6]
ldr x26, [x26, #8]
str x26, [x26, #8]
ldr x26, [x27, #16]
str x26, [x27, #16]
ldr x26, [x5, #32760]
str x26, [x5, #32760]
ldr x27, [x27]
str x27, [x27]
ldr x27, [x28, #8]
str x27, [x28, #8]
ldr x27, [x4, #16]
str x27, [x4, #16]
ldr x28, [x28, #32760]
str x28, [x28, #32760]
ldr x28, [x29]
str x28, [x29]
ldr x28, [x3, #8]
str x28, [x3, #8]
ldr x29, [x29, #16]
str x29, [x29, #16]
ldr x29, [x30, #32760]
str x29, [x30, #32760]
ldr x29, [x2]
str x29, [x2]
ldr x30, [x30, #8]
str x30, [x30, #8]
ldr x30, [sp, #16]
str x30, [sp, #16]
ldr x30, [x1, #32760]
str x30, [x1, #32760]
ldr xzr, [sp]
str xzr, [sp]
ldr xzr, [x0, #8]
str xzr, [x0, #8]
ldr x0, [sp]
ldr x0, [sp, #8]
ldr x0, [sp, #16]
ldr x0, [sp, #32760]
ldr w0, [x0]
ldr w0, [x1, #4]
ldr w0, [sp, #8]
ldr w1, [x1, #16380]
ldr w1, [x2]
ldr w1, [x30, #4]
ldr w2, [x2, #8]
ldr w2, [x3, #16380]
ldr w2, [x29]
ldr w3, [x3, #4]
ldr w3, [x4, #8]
ldr w3, [x28, #16380]
ldr w4, [x4]
ldr w4, [x5, #4]
ldr w4, [x27, #8]
ldr w5, [x5, #16380]
ldr w5, [x6]
ldr w5, [x26, #4]
ldr w6, [x6, #8]
ldr w6, [x7, #16380]
ldr w6, [x25]
ldr w7, [x7, #4]
ldr w7, [x8, #8]
ldr w7, [x24, #16380]
ldr w8, [x8]
ldr w8, [x9, #4]
ldr w8, [x23, #8]
ldr w9, [x9, #16380]
ldr w9, [x10]
ldr w9, [x22, #4]
ldr w10, [x10, #8]
ldr w10, [x11, #16380]
ldr w10, [x21]
ldr w11, [x11, #4]
ldr w11, [x12, #8]
ldr w11, [x20, #16380]
ldr w12, [x12]
ldr w12, [x13, #4]
ldr w12, [x19, #8]
ldr w13, [x13, #16380]
ldr w13, [x14]
ldr w13, [x18, #4]
ldr w14, [x14, #8]
ldr w14, [x15, #16380]
ldr w14, [x17]
ldr w15, [x15, #4]
ldr w15, [x16, #8]
ldr w16, [x16, #16380]
ldr w16, [x17]
ldr w16, [x15, #4]
ldr w17, [x17, #8]
ldr w17, [x18, #16380]
ldr w17, [x14]
ldr w18, [x18, #4]
ldr w18, [x19, #8]
ldr w18, [x13, #16380]
ldr w19, [x19]
ldr w19, [x20, #4]
ldr w19, [x12, #8]
ldr w20, [x20, #16380]
ldr w20, [x21]
ldr w20, [x11, #4]
ldr w21, [x21, #8]
ldr w21, [x22, #16380]
ldr w21, [x10]
ldr w22, [x22, #4]
ldr w22, [x23, #8]
ldr w22, [x9, #16380]
ldr w23, [x23]
ldr w23, [x24, #4]
ldr w23, [x8, #8]
ldr w24, [x24, #16380]
ldr w24, [x25]
ldr w24, [x7, #4]
ldr w25, [x25, #8]
ldr w25, [x26, #16380]
ldr w25, [x6]
ldr w26, [x26, #4]
ldr w26, [x27, #8]
ldr w26, [x5, #16380]
ldr w27, [x27]
ldr w27, [x28, #4]
ldr w27, [x4, #8]
ldr w28, [x28, #16380]
ldr w28, [x29]
ldr w28, [x3, #4]
ldr w29, [x29, #8]
ldr w29, [x30, #16380]
ldr w29, [x2]
ldr w30, [x30, #4]
ldr w30, [sp, #8]
ldr w30, [x1, #16380]
ldr wzr, [sp]
ldr wzr, [x0, #4]
ldr w0, [sp]
ldr w0, [sp, #4]
ldr w0, [sp, #8]
ldr w0, [sp, #16380]
ldrsw x0, [x0]
ldrsw x0, [x1, #4]
ldrsw x0, [sp, #8]
ldrsw x1, [x1, #16380]
ldrsw x1, [x2]
ldrsw x1, [x30, #4]
ldrsw x2, [x2, #8]
ldrsw x2, [x3, #16380]
ldrsw x2, [x29]
ldrsw x3, [x3, #4]
ldrsw x3, [x4, #8]
ldrsw x3, [x28, #16380]
ldrsw x4, [x4]
ldrsw x4, [x5, #4]
ldrsw x4, [x27, #8]
ldrsw x5, [x5, #16380]
ldrsw x5, [x6]
ldrsw x5, [x26, #4]
ldrsw x6, [x6, #8]
ldrsw x6, [x7, #16380]
ldrsw x6, [x25]
ldrsw x7, [x7, #4]
ldrsw x7, [x8, #8]
ldrsw x7, [x24, #16380]
ldrsw x8, [x8]
ldrsw x8, [x9, #4]
ldrsw x8, [x23, #8]
ldrsw x9, [x9, #16380]
ldrsw x9, [x10]
ldrsw x9, [x22, #4]
ldrsw x10, [x10, #8]
ldrsw x10, [x11, #16380]
ldrsw x10, [x21]
ldrsw x11, [x11, #4]
ldrsw x11, [x12, #8]
ldrsw x11, [x20, #16380]
ldrsw x12, [x12]
ldrsw x12, [x13, #4]
ldrsw x12, [x19, #8]
ldrsw x13, [x13, #16380]
ldrsw x13, [x14]
ldrsw x13, [x18, #4]
ldrsw x14, [x14, #8]
ldrsw x14, [x15, #16380]
ldrsw x14, [x17]
ldrsw x15, [x15, #4]
ldrsw x15, [x16, #8]
ldrsw x16, [x16, #16380]
ldrsw x16, [x17]
ldrsw x16, [x15, #4]
ldrsw x17, [x17, #8]
ldrsw x17, [x18, #16380]
ldrsw x17, [x14]
ldrsw x18, [x18, #4]
ldrsw x18, [x19, #8]
ldrsw x18, [x13, #16380]
ldrsw x19, [x19]
ldrsw x19, [x20, #4]
ldrsw x19, [x12, #8]
ldrsw x20, [x20, #16380]
ldrsw x20, [x21]
ldrsw x20, [x11, #4]
ldrsw x21, [x21, #8]
ldrsw x21, [x22, #16380]
ldrsw x21, [x10]
ldrsw x22, [x22, #4]
ldrsw x22, [x23, #8]
ldrsw x22, [x9, #16380]
ldrsw x23, [x23]
ldrsw x23, [x24, #4]
ldrsw x23, [x8, #8]
ldrsw x24, [x24, #16380]
ldrsw x24, [x25]
ldrsw x24, [x7, #4]
ldrsw x25, [x25, #8]
ldrsw x25, [x26, #16380]
ldrsw x25, [x6]
ldrsw x26, [x26, #4]
ldrsw x26, [x27, #8]
ldrsw x26, [x5, #16380]
ldrsw x27, [x27]
ldrsw x27, [x28, #4]
ldrsw x27, [x4, #8]
ldrsw x28, [x28, #16380]
ldrsw x28, [x29]
ldrsw x28, [x3, #4]
ldrsw x29, [x29, #8]
ldrsw x29, [x30, #16380]
ldrsw x29, [x2]
ldrsw x30, [x30, #4]
ldrsw x30, [sp, #8]
ldrsw x30, [x1, #16380]
ldrsw xzr, [sp]
ldrsw xzr, [x0, #4]
ldrsw x0, [sp]
ldrsw x0, [sp, #4]
ldrsw x0, [sp, #8]
ldrsw x0, [sp, #16380]
str w0, [x0]
str w0, [x1, #4]
str w0, [sp, #8]
str w1, [x1, #16380]
str w1, [x2]
str w1, [x30, #4]
str w2, [x2, #8]
str w2, [x3, #16380]
str w2, [x29]
str w3, [x3, #4]
str w3, [x4, #8]
str w3, [x28, #16380]
str w4, [x4]
str w4, [x5, #4]
str w4, [x27, #8]
str w5, [x5, #16380]
str w5, [x6]
str w5, [x26, #4]
str w6, [x6, #8]
str w6, [x7, #16380]
str w6, [x25]
str w7, [x7, #4]
str w7, [x8, #8]
str w7, [x24, #16380]
str w8, [x8]
str w8, [x9, #4]
str w8, [x23, #8]
str w9, [x9, #16380]
str w9, [x10]
str w9, [x22, #4]
str w10, [x10, #8]
str w10, [x11, #16380]
str w10, [x21]
str w11, [x11, #4]
str w11, [x12, #8]
str w11, [x20, #16380]
str w12, [x12]
str w12, [x13, #4]
str w12, [x19, #8]
str w13, [x13, #16380]
str w13, [x14]
str w13, [x18, #4]
str w14, [x14, #8]
str w14, [x15, #16380]
str w14, [x17]
str w15, [x15, #4]
str w15, [x16, #8]
str w16, [x16, #16380]
str w16, [x17]
str w16, [x15, #4]
str w17, [x17, #8]
str w17, [x18, #16380]
str w17, [x14]
str w18, [x18, #4]
str w18, [x19, #8]
str w18, [x13, #16380]
str w19, [x19]
str w19, [x20, #4]
str w19, [x12, #8]
str w20, [x20, #16380]
str w20, [x21]
str w20, [x11, #4]
str w21, [x21, #8]
str w21, [x22, #16380]
str w21, [x10]
str w22, [x22, #4]
str w22, [x23, #8]
str w22, [x9, #16380]
str w23, [x23]
str w23, [x24, #4]
str w23, [x8, #8]
str w24, [x24, #16380]
str w24, [x25]
str w24, [x7, #4]
str w25, [x25, #8]
str w25, [x26, #16380]
str w25, [x6]
str w26, [x26, #4]
str w26, [x27, #8]
str w26, [x5, #16380]
str w27, [x27]
str w27, [x28, #4]
str w27, [x4, #8]
str w28, [x28, #16380]
str w28, [x29]
str w28, [x3, #4]
str w29, [x29, #8]
str w29, [x30, #16380]
str w29, [x2]
str w30, [x30, #4]
str w30, [sp, #8]
str w30, [x1, #16380]
str wzr, [sp]
str wzr, [x0, #4]
str w0, [sp]
str w0, [sp, #4]
str w0, [sp, #8]
str w0, [sp, #16380]
ldrh w0, [x0]
ldrh w0, [x1, #2]
ldrh w0, [sp, #4]
ldrh w1, [x1, #8190]
ldrh w1, [x2]
ldrh w1, [x30, #2]
ldrh w2, [x2, #4]
ldrh w2, [x3, #8190]
ldrh w2, [x29]
ldrh w3, [x3, #2]
ldrh w3, [x4, #4]
ldrh w3, [x28, #8190]
ldrh w4, [x4]
ldrh w4, [x5, #2]
ldrh w4, [x27, #4]
ldrh w5, [x5, #8190]
ldrh w5, [x6]
ldrh w5, [x26, #2]
ldrh w6, [x6, #4]
ldrh w6, [x7, #8190]
ldrh w6, [x25]
ldrh w7, [x7, #2]
ldrh w7, [x8, #4]
ldrh w7, [x24, #8190]
ldrh w8, [x8]
ldrh w8, [x9, #2]
ldrh w8, [x23, #4]
ldrh w9, [x9, #8190]
ldrh w9, [x10]
ldrh w9, [x22, #2]
ldrh w10, [x10, #4]
ldrh w10, [x11, #8190]
ldrh w10, [x21]
ldrh w11, [x11, #2]
ldrh w11, [x12, #4]
ldrh w11, [x20, #8190]
ldrh w12, [x12]
ldrh w12, [x13, #2]
ldrh w12, [x19, #4]
ldrh w13, [x13, #8190]
ldrh w13, [x14]
ldrh w13, [x18, #2]
ldrh w14, [x14, #4]
ldrh w14, [x15, #8190]
ldrh w14, [x17]
ldrh w15, [x15, #2]
ldrh w15, [x16, #4]
ldrh w16, [x16, #8190]
ldrh w16, [x17]
ldrh w16, [x15, #2]
ldrh w17, [x17, #4]
ldrh w17, [x18, #8190]
ldrh w17, [x14]
ldrh w18, [x18, #2]
ldrh w18, [x19, #4]
ldrh w18, [x13, #8190]
ldrh w19, [x19]
ldrh w19, [x20, #2]
ldrh w19, [x12, #4]
ldrh w20, [x20, #8190]
ldrh w20, [x21]
ldrh w20, [x11, #2]
ldrh w21, [x21, #4]
ldrh w21, [x22, #8190]
ldrh w21, [x10]
ldrh w22, [x22, #2]
ldrh w22, [x23, #4]
ldrh w22, [x9, #8190]
ldrh w23, [x23]
ldrh w23, [x24, #2]
ldrh w23, [x8, #4]
ldrh w24, [x24, #8190]
ldrh w24, [x25]
ldrh w24, [x7, #2]
ldrh w25, [x25, #4]
ldrh w25, [x26, #8190]
ldrh w25, [x6]
ldrh w26, [x26, #2]
ldrh w26, [x27, #4]
ldrh w26, [x5, #8190]
ldrh w27, [x27]
ldrh w27, [x28, #2]
ldrh w27, [x4, #4]
ldrh w28, [x28, #8190]
ldrh w28, [x29]
ldrh w28, [x3, #2]
ldrh w29, [x29, #4]
ldrh w29, [x30, #8190]
ldrh w29, [x2]
ldrh w30, [x30, #2]
ldrh w30, [sp, #4]
ldrh w30, [x1, #8190]
ldrh wzr, [sp]
ldrh wzr, [x0, #2]
ldrh w0, [sp]
ldrh w0, [sp, #2]
ldrh w0, [sp, #4]
ldrh w0, [sp, #8190]
ldrsh x0, [x0]
ldrsh x0, [x1, #2]
ldrsh x0, [sp, #4]
ldrsh x1, [x1, #8190]
ldrsh x1, [x2]
ldrsh x1, [x30, #2]
ldrsh x2, [x2, #4]
ldrsh x2, [x3, #8190]
ldrsh x2, [x29]
ldrsh x3, [x3, #2]
ldrsh x3, [x4, #4]
ldrsh x3, [x28, #8190]
ldrsh x4, [x4]
ldrsh x4, [x5, #2]
ldrsh x4, [x27, #4]
ldrsh x5, [x5, #8190]
ldrsh x5, [x6]
ldrsh x5, [x26, #2]
ldrsh x6, [x6, #4]
ldrsh x6, [x7, #8190]
ldrsh x6, [x25]
ldrsh x7, [x7, #2]
ldrsh x7, [x8, #4]
ldrsh x7, [x24, #8190]
ldrsh x8, [x8]
ldrsh x8, [x9, #2]
ldrsh x8, [x23, #4]
ldrsh x9, [x9, #8190]
ldrsh x9, [x10]
ldrsh x9, [x22, #2]
ldrsh x10, [x10, #4]
ldrsh x10, [x11, #8190]
ldrsh x10, [x21]
ldrsh x11, [x11, #2]
ldrsh x11, [x12, #4]
ldrsh x11, [x20, #8190]
ldrsh x12, [x12]
ldrsh x12, [x13, #2]
ldrsh x12, [x19, #4]
ldrsh x13, [x13, #8190]
ldrsh x13, [x14]
ldrsh x13, [x18, #2]
ldrsh x14, [x14, #4]
ldrsh x14, [x15, #8190]
ldrsh x14, [x17]
ldrsh x15, [x15, #2]
ldrsh x15, [x16, #4]
ldrsh x16, [x16, #8190]
ldrsh x16, [x17]
ldrsh x16, [x15, #2]
ldrsh x17, [x17, #4]
ldrsh x17, [x18, #8190]
ldrsh x17, [x14]
ldrsh x18, [x18, #2]
ldrsh x18, [x19, #4]
ldrsh x18, [x13, #8190]
ldrsh x19, [x19]
ldrsh x19, [x20, #2]
ldrsh x19, [x12, #4]
ldrsh x20, [x20, #8190]
ldrsh x20, [x21]
ldrsh x20, [x11, #2]
ldrsh x21, [x21, #4]
ldrsh x21, [x22, #8190]
ldrsh x21, [x10]
ldrsh x22, [x22, #2]
ldrsh x22, [x23, #4]
ldrsh x22, [x9, #8190]
ldrsh x23, [x23]
ldrsh x23, [x24, #2]
ldrsh x23, [x8, #4]
ldrsh x24, [x24, #8190]
ldrsh x24, [x25]
ldrsh x24, [x7, #2]
ldrsh x25, [x25, #4]
ldrsh x25, [x26, #8190]
ldrsh x25, [x6]
ldrsh x26, [x26, #2]
ldrsh x26, [x27, #4]
ldrsh x26, [x5, #8190]
ldrsh x27, [x27]
ldrsh x27, [x28, #2]
ldrsh x27, [x4, #4]
ldrsh x28, [x28, #8190]
ldrsh x28, [x29]
ldrsh x28, [x3, #2]
ldrsh x29, [x29, #4]
ldrsh x29, [x30, #8190]
ldrsh x29, [x2]
ldrsh x30, [x30, #2]
ldrsh x30, [sp, #4]
ldrsh x30, [x1, #8190]
ldrsh xzr, [sp]
ldrsh xzr, [x0, #2]
ldrsh x0, [sp]
ldrsh x0, [sp, #2]
ldrsh x0, [sp, #4]
ldrsh x0, [sp, #8190]
strh w0, [x0]
strh w0, [x1, #2]
strh w0, [sp, #4]
strh w1, [x1, #8190]
strh w1, [x2]
strh w1, [x30, #2]
strh w2, [x2, #4]
strh w2, [x3, #8190]
strh w2, [x29]
strh w3, [x3, #2]
strh w3, [x4, #4]
strh w3, [x28, #8190]
strh w4, [x4]
strh w4, [x5, #2]
strh w4, [x27, #4]
strh w5, [x5, #8190]
strh w5, [x6]
strh w5, [x26, #2]
strh w6, [x6, #4]
strh w6, [x7, #8190]
strh w6, [x25]
strh w7, [x7, #2]
strh w7, [x8, #4]
strh w7, [x24, #8190]
strh w8, [x8]
strh w8, [x9, #2]
strh w8, [x23, #4]
strh w9, [x9, #8190]
strh w9, [x10]
strh w9, [x22, #2]
strh w10, [x10, #4]
strh w10, [x11, #8190]
strh w10, [x21]
strh w11, [x11, #2]
strh w11, [x12, #4]
strh w11, [x20, #8190]
strh w12, [x12]
strh w12, [x13, #2]
strh w12, [x19, #4]
strh w13, [x13, #8190]
strh w13, [x14]
strh w13, [x18, #2]
strh w14, [x14, #4]
strh w14, [x15, #8190]
strh w14, [x17]
strh w15, [x15, #2]
strh w15, [x16, #4]
strh w16, [x16, #8190]
strh w16, [x17]
strh w16, [x15, #2]
strh w17, [x17, #4]
strh w17, [x18, #8190]
strh w17, [x14]
strh w18, [x18, #2]
strh w18, [x19, #4]
strh w18, [x13, #8190]
strh w19, [x19]
strh w19, [x20, #2]
strh w19, [x12, #4]
strh w20, [x20, #8190]
strh w20, [x21]
strh w20, [x11, #2]
strh w21, [x21, #4]
strh w21, [x22, #8190]
strh w21, [x10]
strh w22, [x22, #2]
strh w22, [x23, #4]
strh w22, [x9, #8190]
strh w23, [x23]
strh w23, [x24, #2]
strh w23, [x8, #4]
strh w24, [x24, #8190]
strh w24, [x25]
strh w24, [x7, #2]
strh w25, [x25, #4]
strh w25, [x26, #8190]
strh w25, [x6]
strh w26, [x26, #2]
strh w26, [x27, #4]
strh w26, [x5, #8190]
strh w27, [x27]
strh w27, [x28, #2]
strh w27, [x4, #4]
strh w28, [x28, #8190]
strh w28, [x29]
strh w28, [x3, #2]
strh w29, [x29, #4]
strh w29, [x30, #8190]
strh w29, [x2]
strh w30, [x30, #2]
strh w30, [sp, #4]
strh w30, [x1, #8190]
strh wzr, [sp]
strh wzr, [x0, #2]
strh w0, [sp]
strh w0, [sp, #2]
strh w0, [sp, #4]
strh w0, [sp, #8190]
ldrb w0, [x0]
ldrb w0, [x1, #1]
ldrb w0, [sp, #2]
ldrb w1, [x1, #4095]
ldrb w1, [x2]
ldrb w1, [x30, #1]
ldrb w2, [x2, #2]
ldrb w2, [x3, #4095]
ldrb w2, [x29]
ldrb w3, [x3, #1]
ldrb w3, [x4, #2]
ldrb w3, [x28, #4095]
ldrb w4, [x4]
ldrb w4, [x5, #1]
ldrb w4, [x27, #2]
ldrb w5, [x5, #4095]
ldrb w5, [x6]
ldrb w5, [x26, #1]
ldrb w6, [x6, #2]
ldrb w6, [x7, #4095]
ldrb w6, [x25]
ldrb w7, [x7, #1]
ldrb w7, [x8, #2]
ldrb w7, [x24, #4095]
ldrb w8, [x8]
ldrb w8, [x9, #1]
ldrb w8, [x23, #2]
ldrb w9, [x9, #4095]
ldrb w9, [x10]
ldrb w9, [x22, #1]
ldrb w10, [x10, #2]
ldrb w10, [x11, #4095]
ldrb w10, [x21]
ldrb w11, [x11, #1]
ldrb w11, [x12, #2]
ldrb w11, [x20, #4095]
ldrb w12, [x12]
ldrb w12, [x13, #1]
ldrb w12, [x19, #2]
ldrb w13, [x13, #4095]
ldrb w13, [x14]
ldrb w13, [x18, #1]
ldrb w14, [x14, #2]
ldrb w14, [x15, #4095]
ldrb w14, [x17]
ldrb w15, [x15, #1]
ldrb w15, [x16, #2]
ldrb w16, [x16, #4095]
ldrb w16, [x17]
ldrb w16, [x15, #1]
ldrb w17, [x17, #2]
ldrb w17, [x18, #4095]
ldrb w17, [x14]
ldrb w18, [x18, #1]
ldrb w18, [x19, #2]
ldrb w18, [x13, #4095]
ldrb w19, [x19]
ldrb w19, [x20, #1]
ldrb w19, [x12, #2]
ldrb w20, [x20, #4095]
ldrb w20, [x21]
ldrb w20, [x11, #1]
ldrb w21, [x21, #2]
ldrb w21, [x22, #4095]
ldrb w21, [x10]
ldrb w22, [x22, #1]
ldrb w22, [x23, #2]
ldrb w22, [x9, #4095]
ldrb w23, [x23]
ldrb w23, [x24, #1]
ldrb w23, [x8, #2]
ldrb w24, [x24, #4095]
ldrb w24, [x25]
ldrb w24, [x7, #1]
ldrb w25, [x25, #2]
ldrb w25, [x26, #4095]
ldrb w25, [x6]
ldrb w26, [x26, #1]
ldrb w26, [x27, #2]
ldrb w26, [x5, #4095]
ldrb w27, [x27]
ldrb w27, [x28, #1]
ldrb w27, [x4, #2]
ldrb w28, [x28, #4095]
ldrb w28, [x29]
ldrb w28, [x3, #1]
ldrb w29, [x29, #2]
ldrb w29, [x30, #4095]
ldrb w29, [x2]
ldrb w30, [x30, #1]
ldrb w30, [sp, #2]
ldrb w30, [x1, #4095]
ldrb wzr, [sp]
ldrb wzr, [x0, #1]
ldrb w0, [sp]
ldrb w0, [sp, #1]
ldrb w0, [sp, #2]
ldrb w0, [sp, #4095]
ldrsb x0, [x0]
ldrsb x0, [x1, #1]
ldrsb x0, [sp, #2]
ldrsb x1, [x1, #4095]
ldrsb x1, [x2]
ldrsb x1, [x30, #1]
ldrsb x2, [x2, #2]
ldrsb x2, [x3, #4095]
ldrsb x2, [x29]
ldrsb x3, [x3, #1]
ldrsb x3, [x4, #2]
ldrsb x3, [x28, #4095]
ldrsb x4, [x4]
ldrsb x4, [x5, #1]
ldrsb x4, [x27, #2]
ldrsb x5, [x5, #4095]
ldrsb x5, [x6]
ldrsb x5, [x26, #1]
ldrsb x6, [x6, #2]
ldrsb x6, [x7, #4095]
ldrsb x6, [x25]
ldrsb x7, [x7, #1]
ldrsb x7, [x8, #2]
ldrsb x7, [x24, #4095]
ldrsb x8, [x8]
ldrsb x8, [x9, #1]
ldrsb x8, [x23, #2]
ldrsb x9, [x9, #4095]
ldrsb x9, [x10]
ldrsb x9, [x22, #1]
ldrsb x10, [x10, #2]
ldrsb x10, [x11, #4095]
ldrsb x10, [x21]
ldrsb x11, [x11, #1]
ldrsb x11, [x12, #2]
ldrsb x11, [x20, #4095]
ldrsb x12, [x12]
ldrsb x12, [x13, #1]
ldrsb x12, [x19, #2]
ldrsb x13, [x13, #4095]
ldrsb x13, [x14]
ldrsb x13, [x18, #1]
ldrsb x14, [x14, #2]
ldrsb x14, [x15, #4095]
ldrsb x14, [x17]
ldrsb x15, [x15, #1]
ldrsb x15, [x16, #2]
ldrsb x16, [x16, #4095]
ldrsb x16, [x17]
ldrsb x16, [x15, #1]
ldrsb x17, [x17, #2]
ldrsb x17, [x18, #4095]
ldrsb x17, [x14]
ldrsb x18, [x18, #1]
ldrsb x18, [x19, #2]
ldrsb x18, [x13, #4095]
ldrsb x19, [x19]
ldrsb x19, [x20, #1]
ldrsb x19, [x12, #2]
ldrsb x20, [x20, #4095]
ldrsb x20, [x21]
ldrsb x20, [x11, #1]
ldrsb x21, [x21, #2]
ldrsb x21, [x22, #4095]
ldrsb x21, [x10]
ldrsb x22, [x22, #1]
ldrsb x22, [x23, #2]
ldrsb x22, [x9, #4095]
ldrsb x23, [x23]
ldrsb x23, [x24, #1]
ldrsb x23, [x8, #2]
ldrsb x24, [x24, #4095]
ldrsb x24, [x25]
ldrsb x24, [x7, #1]
ldrsb x25, [x25, #2]
ldrsb x25, [x26, #4095]
ldrsb x25, [x6]
ldrsb x26, [x26, #1]
ldrsb x26, [x27, #2]
ldrsb x26, [x5, #4095]
ldrsb x27, [x27]
ldrsb x27, [x28, #1]
ldrsb x27, [x4, #2]
ldrsb x28, [x28, #4095]
ldrsb x28, [x29]
ldrsb x28, [x3, #1]
ldrsb x29, [x29, #2]
ldrsb x29, [x30, #4095]
ldrsb x29, [x2]
ldrsb x30, [x30, #1]
ldrsb x30, [sp, #2]
ldrsb x30, [x1, #4095]
ldrsb xzr, [sp]
ldrsb xzr, [x0, #1]
ldrsb x0, [sp]
ldrsb x0, [sp, #1]
ldrsb x0, [sp, #2]
ldrsb x0, [sp, #4095]
strb w0, [x0]
strb w0, [x1, #1]
strb w0, [sp, #2]
strb w1, [x1, #4095]
strb w1, [x2]
strb w1, [x30, #1]
strb w2, [x2, #2]
strb w2, [x3, #4095]
strb w2, [x29]
strb w3, [x3, #1]
strb w3, [x4, #2]
strb w3, [x28, #4095]
strb w4, [x4]
strb w4, [x5, #1]
strb w4, [x27, #2]
strb w5, [x5, #4095]
strb w5, [x6]
strb w5, [x26, #1]
strb w6, [x6, #2]
strb w6, [x7, #4095]
strb w6, [x25]
strb w7, [x7, #1]
strb w7, [x8, #2]
strb w7, [x24, #4095]
strb w8, [x8]
strb w8, [x9, #1]
strb w8, [x23, #2]
strb w9, [x9, #4095]
strb w9, [x10]
strb w9, [x22, #1]
strb w10, [x10, #2]
strb w10, [x11, #4095]
strb w10, [x21]
strb w11, [x11, #1]
strb w11, [x12, #2]
strb w11, [x20, #4095]
strb w12, [x12]
strb w12, [x13, #1]
strb w12, [x19, #2]
strb w13, [x13, #4095]
strb w13, [x14]
strb w13, [x18, #1]
strb w14, [x14, #2]
strb w14, [x15, #4095]
strb w14, [x17]
strb w15, [x15, #1]
strb w15, [x16, #2]
strb w16, [x16, #4095]
strb w16, [x17]
strb w16, [x15, #1]
strb w17, [x17, #2]
strb w17, [x18, #4095]
strb w17, [x14]
strb w18, [x18, #1]
strb w18, [x19, #2]
strb w18, [x13, #4095]
strb w19, [x19]
strb w19, [x20, #1]
strb w19, [x12, #2]
strb w20, [x20, #4095]
strb w20, [x21]
strb w20, [x11, #1]
strb w21, [x21, #2]
strb w21, [x22, #4095]
strb w21, [x10]
strb w22, [x22, #1]
strb w22, [x23, #2]
strb w22, [x9, #4095]
strb w23, [x23]
strb w23, [x24, #1]
strb w23, [x8, #2]
strb w24, [x24, #4095]
strb w24, [x25]
strb w24, [x7, #1]
strb w25, [x25, #2]
strb w25, [x26, #4095]
strb w25, [x6]
strb w26, [x26, #1]
strb w26, [x27, #2]
strb w26, [x5, #4095]
strb w27, [x27]
strb w27, [x28, #1]
strb w27, [x4, #2]
strb w28, [x28, #4095]
strb w28, [x29]
strb w28, [x3, #1]
strb w29, [x29, #2]
strb w29, [x30, #4095]
strb w29, [x2]
strb w30, [x30, #1]
strb w30, [sp, #2]
strb w30, [x1, #4095]
strb wzr, [sp]
strb wzr, [x0, #1]
strb w0, [sp]
strb w0, [sp, #1]
strb w0, [sp, #2]
strb w0, [sp, #4095]
stp x0, x1, [x2]
stp x1, x2, [x3, #8]
stp x2, x3, [x4, #-8]
stp x3, x4, [x5, #16]
stp x4, x5, [x6, #-16]
stp x5, x6, [x7, #504]
stp x6, x7, [x8, #-512]
stp x7, x8, [x9]
stp x8, x9, [x10, #8]
stp x9, x10, [x11, #-8]
stp x10, x11, [x12, #16]
stp x11, x12, [x13, #-16]
stp x12, x13, [x14, #504]
stp x13, x14, [x15, #-512]
stp x14, x15, [x16]
stp x15, x16, [x17, #8]
stp x16, x17, [x18, #-8]
stp x17, x18, [x19, #16]
stp x18, x19, [x20, #-16]
stp x19, x20, [x21, #504]
stp x20, x21, [x22, #-512]
stp x21, x22, [x23]
stp x22, x23, [x24, #8]
stp x23, x24, [x25, #-8]
stp x24, x25, [x26, #16]
stp x25, x26, [x27, #-16]
stp x26, x27, [x28, #504]
stp x27, x28, [x29, #-512]
stp x28, x29, [x30]
stp x29, x30, [sp, #8]
stp x30, xzr, [x0, #-8]
stp xzr, x0, [x1, #16]
stp x29, x30, [sp]
stp x29, x30, [sp, #8]
stp x29, x30, [sp, #-8]
stp x29, x30, [sp, #16]
stp x29, x30, [sp, #-16]
stp x29, x30, [sp, #504]
stp x29, x30, [sp, #-512]
stp x0, x1, [x2, #0]!
stp x1, x2, [x3, #8]!
stp x2, x3, [x4, #-8]!
stp x3, x4, [x5, #16]!
stp x4, x5, [x6, #-16]!
stp x5, x6, [x7, #504]!
stp x6, x7, [x8, #-512]!
stp x7, x8, [x9, #0]!
stp x8, x9, [x10, #8]!
stp x9, x10, [x11, #-8]!
stp x10, x11, [x12, #16]!
stp x11, x12, [x13, #-16]!
stp x12, x13, [x14, #504]!
stp x13, x14, [x15, #-512]!
stp x14, x15, [x16, #0]!
stp x15, x16, [x17, #8]!
stp x16, x17, [x18, #-8]!
stp x17, x18, [x19, #16]!
stp x18, x19, [x20, #-16]!
stp x19, x20, [x21, #504]!
stp x20, x21, [x22, #-512]!
stp x21, x22, [x23, #0]!
stp x22, x23, [x24, #8]!
stp x23, x24, [x25, #-8]!
stp x24, x25, [x26, #16]!
stp x25, x26, [x27, #-16]!
stp x26, x27, [x28, #504]!
stp x27, x28, [x29, #-512]!
stp x28, x29, [x30, #0]!
stp x29, x30, [sp, #8]!
stp x30, xzr, [x0, #-8]!
stp xzr, x0, [x1, #16]!
stp x29, x30, [sp, #0]!
stp x29, x30, [sp, #8]!
stp x29, x30, [sp, #-8]!
stp x29, x30, [sp, #16]!
stp x29, x30, [sp, #-16]!
stp x29, x30, [sp, #504]!
stp x29, x30, [sp, #-512]!
stp x0, x1, [x2], #0
stp x1, x2, [x3], #8
stp x2, x3, [x4], #-8
stp x3, x4, [x5], #16
stp x4, x5, [x6], #-16
stp x5, x6, [x7], #504
stp x6, x7, [x8], #-512
stp x7, x8, [x9], #0
stp x8, x9, [x10], #8
stp x9, x10, [x11], #-8
stp x10, x11, [x12], #16
stp x11, x12, [x13], #-16
stp x12, x13, [x14], #504
stp x13, x14, [x15], #-512
stp x14, x15, [x16], #0
stp x15, x16, [x17], #8
stp x16, x17, [x18], #-8
stp x17, x18, [x19], #16
stp x18, x19, [x20], #-16
stp x19, x20, [x21], #504
stp x20, x21, [x22], #-512
stp x21, x22, [x23], #0
stp x22, x23, [x24], #8
stp x23, x24, [x25], #-8
stp x24, x25, [x26], #16
stp x25, x26, [x27], #-16
stp x26, x27, [x28], #504
stp x27, x28, [x29], #-512
stp x28, x29, [x30], #0
stp x29, x30, [sp], #8
stp x30, xzr, [x0], #-8
stp xzr, x0, [x1], #16
stp x29, x30, [sp], #0
stp x29, x30, [sp], #8
stp x29, x30, [sp], #-8
stp x29, x30, [sp], #16
stp x29, x30, [sp], #-16
stp x29, x30, [sp], #504
stp x29, x30, [sp], #-512
ldp x0, x1, [x2]
ldp x1, x2, [x3, #8]
ldp x2, x3, [x4, #-8]
ldp x3, x4, [x5, #16]
ldp x4, x5, [x6, #-16]
ldp x5, x6, [x7, #504]
ldp x6, x7, [x8, #-512]
ldp x7, x8, [x9]
ldp x8, x9, [x10, #8]
ldp x9, x10, [x11, #-8]
ldp x10, x11, [x12, #16]
ldp x11, x12, [x13, #-16]
ldp x12, x13, [x14, #504]
ldp x13, x14, [x15, #-512]
ldp x14, x15, [x16]
ldp x15, x16, [x17, #8]
ldp x16, x17, [x18, #-8]
ldp x17, x18, [x19, #16]
ldp x18, x19, [x20, #-16]
ldp x19, x20, [x21, #504]
ldp x20, x21, [x22, #-512]
ldp x21, x22, [x23]
ldp x22, x23, [x24, #8]
ldp x23, x24, [x25, #-8]
ldp x24, x25, [x26, #16]
ldp x25, x26, [x27, #-16]
ldp x26, x27, [x28, #504]
ldp x27, x28, [x29, #-512]
ldp x28, x29, [x30]
ldp x29, x30, [sp, #8]
ldp x30, xzr, [x0, #-8]
ldp xzr, x0, [x1, #16]
ldp x29, x30, [sp]
ldp x29, x30, [sp, #8]
ldp x29, x30, [sp, #-8]
ldp x29, x30, [sp, #16]
ldp x29, x30, [sp, #-16]
ldp x29, x30, [sp, #504]
ldp x29, x30, [sp, #-512]
ldp x0, x1, [x2, #0]!
ldp x1, x2, [x3, #8]!
ldp x2, x3, [x4, #-8]!
ldp x3, x4, [x5, #16]!
ldp x4, x5, [x6, #-16]!
ldp x5, x6, [x7, #504]!
ldp x6, x7, [x8, #-512]!
ldp x7, x8, [x9, #0]!
ldp x8, x9, [x10, #8]!
ldp x9, x10, [x11, #-8]!
ldp x10, x11, [x12, #16]!
ldp x11, x12, [x13, #-16]!
ldp x12, x13, [x14, #504]!
ldp x13, x14, [x15, #-512]!
ldp x14, x15, [x16, #0]!
ldp x15, x16, [x17, #8]!
ldp x16, x17, [x18, #-8]!
ldp x17, x18, [x19, #16]!
ldp x18, x19, [x20, #-16]!
ldp x19, x20, [x21, #504]!
ldp x20, x21, [x22, #-512]!
ldp x21, x22, [x23, #0]!
ldp x22, x23, [x24, #8]!
ldp x23, x24, [x25, #-8]!
ldp x24, x25, [x26, #16]!
ldp x25, x26, [x27, #-16]!
ldp x26, x27, [x28, #504]!
ldp x27, x28, [x29, #-512]!
ldp x28, x29, [x30, #0]!
ldp x29, x30, [sp, #8]!
ldp x30, xzr, [x0, #-8]!
ldp xzr, x0, [x1, #16]!
ldp x29, x30, [sp, #0]!
ldp x29, x30, [sp, #8]!
ldp x29, x30, [sp, #-8]!
ldp x29, x30, [sp, #16]!
ldp x29, x30, [sp, #-16]!
ldp x29, x30, [sp, #504]!
ldp x29, x30, [sp, #-512]!
ldp x0, x1, [x2], #0
ldp x1, x2, [x3], #8
ldp x2, x3, [x4], #-8
ldp x3, x4, [x5], #16
ldp x4, x5, [x6], #-16
ldp x5, x6, [x7], #504
ldp x6, x7, [x8], #-512
ldp x7, x8, [x9], #0
ldp x8, x9, [x10], #8
ldp x9, x10, [x11], #-8
ldp x10, x11, [x12], #16
ldp x11, x12, [x13], #-16
ldp x12, x13, [x14], #504
ldp x13, x14, [x15], #-512
ldp x14, x15, [x16], #0
ldp x15, x16, [x17], #8
ldp x16, x17, [x18], #-8
ldp x17, x18, [x19], #16
ldp x18, x19, [x20], #-16
ldp x19, x20, [x21], #504
ldp x20, x21, [x22], #-512
ldp x21, x22, [x23], #0
ldp x22, x23, [x24], #8
ldp x23, x24, [x25], #-8
ldp x24, x25, [x26], #16
ldp x25, x26, [x27], #-16
ldp x26, x27, [x28], #504
ldp x27, x28, [x29], #-512
ldp x28, x29, [x30], #0
ldp x29, x30, [sp], #8
ldp x30, xzr, [x0], #-8
ldp xzr, x0, [x1], #16
ldp x29, x30, [sp], #0
ldp x29, x30, [sp], #8
ldp x29, x30, [sp], #-8
ldp x29, x30, [sp], #16
ldp x29, x30, [sp], #-16
ldp x29, x30, [sp], #504
ldp x29, x30, [sp], #-512
csel x0, x0, x1, eq
csinc x0, x0, x1, eq
csel x0, x1, x2, ne
csinc x0, x1, x2, ne
csel x0, xzr, x0, hs
csinc x0, xzr, x0, hs
csel x1, x1, x3, lo
csinc x1, x1, x3, lo
csel x1, x2, x4, mi
csinc x1, x2, x4, mi
csel x1, x30, x0, pl
csinc x1, x30, x0, pl
csel x2, x2, x5, vs
csinc x2, x2, x5, vs
csel x2, x3, x6, vc
csinc x2, x3, x6, vc
csel x2, x29, x0, hi
csinc x2, x29, x0, hi
csel x3, x3, x7, ls
csinc x3, x3, x7, ls
csel x3, x4, x8, ge
csinc x3, x4, x8, ge
csel x3, x28, x0, lt
csinc x3, x28, x0, lt
csel x4, x4, x9, gt
csinc x4, x4, x9, gt
csel x4, x5, x10, le
csinc x4, x5, x10, le
csel x4, x27, x0, al
csinc x4, x27, x0, al
csel x5, x5, x11, eq
csinc x5, x5, x11, eq
csel x5, x6, x12, ne
csinc x5, x6, x12, ne
csel x5, x26, x0, hs
csinc x5, x26, x0, hs
csel x6, x6, x13, lo
csinc x6, x6, x13, lo
csel x6, x7, x14, mi
csinc x6, x7, x14, mi
csel x6, x25, x0, pl
csinc x6, x25, x0, pl
csel x7, x7, x15, vs
csinc x7, x7, x15, vs
csel x7, x8, x16, vc
csinc x7, x8, x16, vc
csel x7, x24, x0, hi
csinc x7, x24, x0, hi
csel x8, x8, x17, ls
csinc x8, x8, x17, ls
csel x8, x9, x18, ge
csinc x8, x9, x18, ge
csel x8, x23, x0, lt
csinc x8, x23, x0, lt
csel x9, x9, x19, gt
csinc x9, x9, x19, gt
csel x9, x10, x20, le
csinc x9, x10, x20, le
csel x9, x22, x0, al
csinc x9, x22, x0, al
csel x10, x10, x21, eq
csinc x10, x10, x21, eq
csel x10, x11, x22, ne
csinc x10, x11, x22, ne
csel x10, x21, x0, hs
csinc x10, x21, x0, hs
csel x11, x11, x23, lo
csinc x11, x11, x23, lo
csel x11, x12, x24, mi
csinc x11, x12, x24, mi
csel x11, x20, x0, pl
csinc x11, x20, x0, pl
csel x12, x12, x25, vs
csinc x12, x12, x25, vs
csel x12, x13, x26, vc
csinc x12, x13, x26, vc
csel x12, x19, x0, hi
csinc x12, x19, x0, hi
csel x13, x13, x27, ls
csinc x13, x13, x27, ls
csel x13, x14, x28, ge
csinc x13, x14, x28, ge
csel x13, x18, x0, lt
csinc x13, x18, x0, lt
csel x14, x14, x29, gt
csinc x14, x14, x29, gt
csel x14, x15, x30, le
csinc x14, x15, x30, le
csel x14, x17, x0, al
csinc x14, x17, x0, al
csel x15, x15, xzr, eq
csinc x15, x15, xzr, eq
csel x15, x16, x0, ne
csinc x15, x16, x0, ne
csel x16, x16, x1, hs
csinc x16, x16, x1, hs
csel x16, x17, x2, lo
csinc x16, x17, x2, lo
csel x16, x15, x0, mi
csinc x16, x15, x0, mi
csel x17, x17, x3, pl
csinc x17, x17, x3, pl
csel x17, x18, x4, vs
csinc x17, x18, x4, vs
csel x17, x14, x0, vc
csinc x17, x14, x0, vc
csel x18, x18, x5, hi
csinc x18, x18, x5, hi
csel x18, x19, x6, ls
csinc x18, x19, x6, ls
csel x18, x13, x0, ge
csinc x18, x13, x0, ge
csel x19, x19, x7, lt
csinc x19, x19, x7, lt
csel x19, x20, x8, gt
csinc x19, x20, x8, gt
csel x19, x12, x0, le
csinc x19, x12, x0, le
csel x20, x20, x9, al
csinc x20, x20, x9, al
csel x20, x21, x10, eq
csinc x20, x21, x10, eq
csel x20, x11, x0, ne
csinc x20, x11, x0, ne
csel x21, x21, x11, hs
csinc x21, x21, x11, hs
csel x21, x22, x12, lo
csinc x21, x22, x12, lo
csel x21, x10, x0, mi
csinc x21, x10, x0, mi
csel x22, x22, x13, pl
csinc x22, x22, x13, pl
csel x22, x23, x14, vs
csinc x22, x23, x14, vs
csel x22, x9, x0, vc
csinc x22, x9, x0, vc
csel x23, x23, x15, hi
csinc x23, x23, x15, hi
csel x23, x24, x16, ls
csinc x23, x24, x16, ls
csel x23, x8, x0, ge
csinc x23, x8, x0, ge
csel x24, x24, x17, lt
csinc x24, x24, x17, lt
csel x24, x25, x18, gt
csinc x24, x25, x18, gt
csel x24, x7, x0, le
csinc x24, x7, x0, le
csel x25, x25, x19, al
csinc x25, x25, x19, al
csel x25, x26, x20, eq
csinc x25, x26, x20, eq
csel x25, x6, x0, ne
csinc x25, x6, x0, ne
csel x26, x26, x21, hs
csinc x26, x26, x21, hs
csel x26, x27, x22, lo
csinc x26, x27, x22, lo
csel x26, x5, x0, mi
csinc x26, x5, x0, mi
csel x27, x27, x23, pl
csinc x27, x27, x23, pl
csel x27, x28, x24, vs
csinc x27, x28, x24, vs
csel x27, x4, x0, vc
csinc x27, x4, x0, vc
csel x28, x28, x25, hi
csinc x28, x28, x25, hi
csel x28, x29, x26, ls
csinc x28, x29, x26, ls
csel x28, x3, x0, ge
csinc x28, x3, x0, ge
csel x29, x29, x27, lt
csinc x29, x29, x27, lt
csel x29, x30, x28, gt
csinc x29, x30, x28, gt
csel x29, x2, x0, le
csinc x29, x2, x0, le
csel x30, x30, x29, al
csinc x30, x30, x29, al
csel x30, xzr, x30, eq
csinc x30, xzr, x30, eq
csel x30, x1, x0, ne
csinc x30, x1, x0, ne
csel xzr, xzr, xzr, hs
csinc xzr, xzr, xzr, hs
csel xzr, x0, x0, lo
csinc xzr, x0, x0, lo
cset x0, eq
cset x30, eq
cset xzr, eq
cset x1, ne
cset x29, ne
cset xzr, ne
cset x2, hs
cset x28, hs
cset xzr, hs
cset x3, lo
cset x27, lo
cset xzr, lo
cset x4, mi
cset x26, mi
cset xzr, mi
cset x5, pl
cset x25, pl
cset xzr, pl
cset x6, vs
cset x24, vs
cset xzr, vs
cset x7, vc
cset x23, vc
cset xzr, vc
cset x8, hi
cset x22, hi
cset xzr, hi
cset x9, ls
cset x21, ls
cset xzr, ls
cset x10, ge
cset x20, ge
cset xzr, ge
cset x11, lt
cset x19, lt
cset xzr, lt
cset x12, gt
cset x18, gt
cset xzr, gt
cset x13, le
cset x17, le
cset xzr, le
movz x14, #1
movz x16, #1
movz xzr, #1
b #0
bl #0
b #4
bl #4
b #-4
bl #-4
b #8
bl #8
b #134217724
bl #134217724
b #-134217728
bl #-134217728
b.eq #8
b.ne #-4
b.hs #1048572
b.lo #-1048576
b.mi #0
b.pl #8
b.vs #-4
b.vc #1048572
b.hi #-1048576
b.ls #0
b.ge #8
b.lt #-4
b.gt #1048572
b.le #-1048576
b.al #0
b.ne #8
b.ne #-4
b.ne #1048572
b.ne #-1048576
b.ne #0
ret x0
ret x1
ret x2
ret x3
ret x4
ret x5
ret x6
ret x7
ret x8
ret x9
ret x10
ret x11
ret x12
ret x13
ret x14
ret x15
ret x16
ret x17
ret x18
ret x19
ret x20
ret x21
ret x22
ret x23
ret x24
ret x25
ret x26
ret x27
ret x28
ret x29
ret
ret xzr
mul x0, x0, x11
mul x0, x1, x11
mul x0, xzr, x11
mul x1, x1, x12
mul x1, x2, x12
mul x1, x30, x12
mul x2, x2, x13
mul x2, x3, x13
mul x2, x29, x13
mul x3, x3, x14
mul x3, x4, x14
mul x3, x28, x14
mul x4, x4, x15
mul x4, x5, x15
mul x4, x27, x15
mul x5, x5, x16
mul x5, x6, x16
mul x5, x26, x16
mul x6, x6, x17
mul x6, x7, x17
mul x6, x25, x17
mul x7, x7, x18
mul x7, x8, x18
mul x7, x24, x18
mul x8, x8, x19
mul x8, x9, x19
mul x8, x23, x19
mul x9, x9, x20
mul x9, x10, x20
mul x9, x22, x20
mul x10, x10, x21
mul x10, x11, x21
mul x10, x21, x21
mul x11, x11, x22
mul x11, x12, x22
mul x11, x20, x22
mul x12, x12, x23
mul x12, x13, x23
mul x12, x19, x23
mul x13, x13, x24
mul x13, x14, x24
mul x13, x18, x24
mul x14, x14, x25
mul x14, x15, x25
mul x14, x17, x25
mul x15, x15, x26
mul x15, x16, x26
mul x16, x16, x27
mul x16, x17, x27
mul x16, x15, x27
mul x17, x17, x28
mul x17, x18, x28
mul x17, x14, x28
mul x18, x18, x29
mul x18, x19, x29
mul x18, x13, x29
mul x19, x19, x30
mul x19, x20, x30
mul x19, x12, x30
mul x20, x20, xzr
mul x20, x21, xzr
mul x20, x11, xzr
mul x21, x21, x0
mul x21, x22, x0
mul x21, x10, x0
mul x22, x22, x1
mul x22, x23, x1
mul x22, x9, x1
mul x23, x23, x2
mul x23, x24, x2
mul x23, x8, x2
mul x24, x24, x3
mul x24, x25, x3
mul x24, x7, x3
mul x25, x25, x4
mul x25, x26, x4
mul x25, x6, x4
mul x26, x26, x5
mul x26, x27, x5
mul x26, x5, x5
mul x27, x27, x6
mul x27, x28, x6
mul x27, x4, x6
mul x28, x28, x7
mul x28, x29, x7
mul x28, x3, x7
mul x29, x29, x8
mul x29, x30, x8
mul x29, x2, x8
mul x30, x30, x9
mul x30, xzr, x9
mul x30, x1, x9
mul xzr, xzr, x10
mul xzr, x0, x10
mul x0, x1, x2
mul x1, xzr, x0
mul x7, x8, x9
mul x15, x16, x17
mul x16, x15, x14
mul x29, x30, xzr
mul x30, x29, x28
mul xzr, x0, x30
smulh x0, x1, x2
smulh x1, xzr, x0
smulh x7, x8, x9
smulh x15, x16, x17
smulh x16, x15, x14
smulh x29, x30, xzr
smulh x30, x29, x28
smulh xzr, x0, x30
umulh x0, x1, x2
umulh x1, xzr, x0
umulh x7, x8, x9
umulh x15, x16, x17
umulh x16, x15, x14
umulh x29, x30, xzr
umulh x30, x29, x28
umulh xzr, x0, x30
sdiv x0, x1, x2
sdiv x1, xzr, x0
sdiv x7, x8, x9
sdiv x15, x16, x17
sdiv x16, x15, x14
sdiv x29, x30, xzr
sdiv x30, x29, x28
sdiv xzr, x0, x30
udiv x0, x1, x2
udiv x1, xzr, x0
udiv x7, x8, x9
udiv x15, x16, x17
udiv x16, x15, x14
udiv x29, x30, xzr
udiv x30, x29, x28
udiv xzr, x0, x30
lsl x0, x1, x2
lsl x1, xzr, x0
lsl x7, x8, x9
lsl x15, x16, x17
lsl x16, x15, x14
lsl x29, x30, xzr
lsl x30, x29, x28
lsl xzr, x0, x30
lsr x0, x1, x2
lsr x1, xzr, x0
lsr x7, x8, x9
lsr x15, x16, x17
lsr x16, x15, x14
lsr x29, x30, xzr
lsr x30, x29, x28
lsr xzr, x0, x30
asr x0, x1, x2
asr x1, xzr, x0
asr x7, x8, x9
asr x15, x16, x17
asr x16, x15, x14
asr x29, x30, xzr
asr x30, x29, x28
asr xzr, x0, x30
ror x0, x1, x2
ror x1, xzr, x0
ror x7, x8, x9
ror x15, x16, x17
ror x16, x15, x14
ror x29, x30, xzr
ror x30, x29, x28
ror xzr, x0, x30
and x0, x1, x2
and x1, xzr, x0
and x7, x8, x9
and x15, x16, x17
and x16, x15, x14
and x29, x30, xzr
and x30, x29, x28
and xzr, x0, x30
orr x0, x1, x2
orr x1, xzr, x0
orr x7, x8, x9
orr x15, x16, x17
orr x16, x15, x14
orr x29, x30, xzr
orr x30, x29, x28
orr xzr, x0, x30
eor x0, x1, x2
eor x1, xzr, x0
eor x7, x8, x9
eor x15, x16, x17
eor x16, x15, x14
eor x29, x30, xzr
eor x30, x29, x28
eor xzr, x0, x30
ands x0, x1, x2
ands x1, xzr, x0
ands x7, x8, x9
ands x15, x16, x17
ands x16, x15, x14
ands x29, x30, xzr
ands x30, x29, x28
ands xzr, x0, x30
bic x0, x1, x2
bic x1, xzr, x0
bic x7, x8, x9
bic x15, x16, x17
bic x16, x15, x14
bic x29, x30, xzr
bic x30, x29, x28
bic xzr, x0, x30
orn x0, x1, x2
orn x1, xzr, x0
orn x7, x8, x9
orn x15, x16, x17
orn x16, x15, x14
orn x29, x30, xzr
orn x30, x29, x28
orn xzr, x0, x30
adds x0, x1, x2
adds x1, xzr, x0
adds x7, x8, x9
adds x15, x16, x17
adds x16, x15, x14
adds x29, x30, xzr
adds x30, x29, x28
adds xzr, x0, x30
subs x0, x1, x2
subs x1, xzr, x0
subs x7, x8, x9
subs x15, x16, x17
subs x16, x15, x14
subs x29, x30, xzr
subs x30, x29, x28
subs xzr, x0, x30
adc x0, x1, x2
adc x1, xzr, x0
adc x7, x8, x9
adc x15, x16, x17
adc x16, x15, x14
adc x29, x30, xzr
adc x30, x29, x28
adc xzr, x0, x30
adcs x0, x1, x2
adcs x1, xzr, x0
adcs x7, x8, x9
adcs x15, x16, x17
adcs x16, x15, x14
adcs x29, x30, xzr
adcs x30, x29, x28
adcs xzr, x0, x30
sbc x0, x1, x2
sbc x1, xzr, x0
sbc x7, x8, x9
sbc x15, x16, x17
sbc x16, x15, x14
sbc x29, x30, xzr
sbc x30, x29, x28
sbc xzr, x0, x30
sbcs x0, x1, x2
sbcs x1, xzr, x0
sbcs x7, x8, x9
sbcs x15, x16, x17
sbcs x16, x15, x14
sbcs x29, x30, xzr
sbcs x30, x29, x28
sbcs xzr, x0, x30
madd x0, x1, x2, x18
msub x0, x1, x2, x18
tst x0, x1
cmn x0, x1
mvn x0, x1
neg x0, x1
negs x0, x1
mov w0, w1
madd x1, xzr, x0, x16
msub x1, xzr, x0, x16
tst x1, xzr
cmn x1, xzr
mvn x1, xzr
neg x1, xzr
negs x1, xzr
mov w1, wzr
madd x7, x8, x9, x25
msub x7, x8, x9, x25
tst x7, x8
cmn x7, x8
mvn x7, x8
neg x7, x8
negs x7, x8
mov w7, w8
madd x15, x16, x17, x1
msub x15, x16, x17, x1
tst x15, x16
cmn x15, x16
mvn x15, x16
neg x15, x16
negs x15, x16
mov w15, w16
madd x16, x15, x14, x0
msub x16, x15, x14, x0
tst x16, x15
cmn x16, x15
mvn x16, x15
neg x16, x15
negs x16, x15
mov w16, w15
madd x29, x30, xzr, x15
msub x29, x30, xzr, x15
tst x29, x30
cmn x29, x30
mvn x29, x30
neg x29, x30
negs x29, x30
mov w29, w30
madd x30, x29, x28, x14
msub x30, x29, x28, x14
tst x30, x29
cmn x30, x29
mvn x30, x29
neg x30, x29
negs x30, x29
mov w30, w29
madd xzr, x0, x30, x17
msub xzr, x0, x30, x17
tst xzr, x0
cmn xzr, x0
mvn xzr, x0
neg xzr, x0
negs xzr, x0
mov wzr, w0
cmp x1, x2, asr #0
cmp xzr, x0, asr #1
cmp x8, x9, asr #31
cmp x16, x17, asr #32
cmp x15, x14, asr #63
cmp x30, xzr, asr #0
cmp x29, x28, asr #1
cmp x0, x30, asr #31
ubfm x0, x0, #0, #7
ubfm x0, x1, #1, #31
ubfm x0, xzr, #7, #32
ubfm x1, x1, #31, #63
ubfm x1, x2, #32, #0
ubfm x1, x30, #63, #1
ubfm x2, x2, #0, #7
ubfm x2, x3, #1, #31
ubfm x2, x29, #7, #32
ubfm x3, x3, #31, #63
ubfm x3, x4, #32, #0
ubfm x3, x28, #63, #1
ubfm x4, x4, #0, #7
ubfm x4, x5, #1, #31
ubfm x4, x27, #7, #32
ubfm x5, x5, #31, #63
ubfm x5, x6, #32, #0
ubfm x5, x26, #63, #1
ubfm x6, x6, #0, #7
ubfm x6, x7, #1, #31
ubfm x6, x25, #7, #32
ubfm x7, x7, #31, #63
ubfm x7, x8, #32, #0
ubfm x7, x24, #63, #1
ubfm x8, x8, #0, #7
ubfm x8, x9, #1, #31
ubfm x8, x23, #7, #32
ubfm x9, x9, #31, #63
ubfm x9, x10, #32, #0
ubfm x9, x22, #63, #1
ubfm x10, x10, #0, #7
ubfm x10, x11, #1, #31
ubfm x10, x21, #7, #32
ubfm x11, x11, #31, #63
ubfm x11, x12, #32, #0
ubfm x11, x20, #63, #1
ubfm x12, x12, #0, #7
ubfm x12, x13, #1, #31
ubfm x12, x19, #7, #32
ubfm x13, x13, #31, #63
ubfm x13, x14, #32, #0
ubfm x13, x18, #63, #1
ubfm x14, x14, #0, #7
ubfm x14, x15, #1, #31
ubfm x14, x17, #7, #32
ubfm x15, x15, #31, #63
ubfm x15, x16, #32, #0
ubfm x16, x16, #63, #1
ubfm x16, x17, #0, #7
ubfm x16, x15, #1, #31
ubfm x17, x17, #7, #32
ubfm x17, x18, #31, #63
ubfm x17, x14, #32, #0
ubfm x18, x18, #63, #1
ubfm x18, x19, #0, #7
ubfm x18, x13, #1, #31
ubfm x19, x19, #7, #32
ubfm x19, x20, #31, #63
ubfm x19, x12, #32, #0
ubfm x20, x20, #63, #1
ubfm x20, x21, #0, #7
ubfm x20, x11, #1, #31
ubfm x21, x21, #7, #32
ubfm x21, x22, #31, #63
ubfm x21, x10, #32, #0
ubfm x22, x22, #63, #1
ubfm x22, x23, #0, #7
ubfm x22, x9, #1, #31
ubfm x23, x23, #7, #32
ubfm x23, x24, #31, #63
ubfm x23, x8, #32, #0
ubfm x24, x24, #63, #1
ubfm x24, x25, #0, #7
ubfm x24, x7, #1, #31
ubfm x25, x25, #7, #32
ubfm x25, x26, #31, #63
ubfm x25, x6, #32, #0
ubfm x26, x26, #63, #1
ubfm x26, x27, #0, #7
ubfm x26, x5, #1, #31
ubfm x27, x27, #7, #32
ubfm x27, x28, #31, #63
ubfm x27, x4, #32, #0
ubfm x28, x28, #63, #1
ubfm x28, x29, #0, #7
ubfm x28, x3, #1, #31
ubfm x29, x29, #7, #32
ubfm x29, x30, #31, #63
ubfm x29, x2, #32, #0
ubfm x30, x30, #63, #1
ubfm x30, xzr, #0, #7
ubfm x30, x1, #1, #31
ubfm xzr, xzr, #7, #32
ubfm xzr, x0, #31, #63
sbfm x0, x1, #0, #31
sbfm x1, xzr, #1, #32
sbfm x7, x8, #7, #63
sbfm x15, x16, #31, #0
sbfm x16, x15, #32, #1
sbfm x29, x30, #63, #7
sbfm x30, x29, #0, #31
sbfm xzr, x0, #1, #32
lsl x0, x1, #0
lsl x1, xzr, #1
lsl x7, x8, #7
lsl x15, x16, #31
lsl x16, x15, #32
lsl x29, x30, #63
lsl x30, x29, #0
lsl xzr, x0, #1
lsr x0, x1, #0
lsr x1, xzr, #1
lsr x7, x8, #7
lsr x15, x16, #31
lsr x16, x15, #32
lsr x29, x30, #63
lsr x30, x29, #0
lsr xzr, x0, #1
asr x0, x1, #0
asr x1, xzr, #1
asr x7, x8, #7
asr x15, x16, #31
asr x16, x15, #32
asr x29, x30, #63
asr x30, x29, #0
asr xzr, x0, #1
ror x0, x1, #0
ror x1, xzr, #1
ror x7, x8, #7
ror x15, x16, #31
ror x16, x15, #32
ror x29, x30, #63
ror x30, x29, #0
ror xzr, x0, #1
sxtb x0, w1
sxtb x1, wzr
sxtb x7, w8
sxtb x15, w16
sxtb x16, w15
sxtb x29, w30
sxtb x30, w29
sxtb xzr, w0
sxth x0, w1
sxth x1, wzr
sxth x7, w8
sxth x15, w16
sxth x16, w15
sxth x29, w30
sxth x30, w29
sxth xzr, w0
sxtw x0, w1
sxtw x1, wzr
sxtw x7, w8
sxtw x15, w16
sxtw x16, w15
sxtw x29, w30
sxtw x30, w29
sxtw xzr, w0
uxtb w0, w1
uxtb w1, wzr
uxtb w7, w8
uxtb w15, w16
uxtb w16, w15
uxtb w29, w30
uxtb w30, w29
uxtb wzr, w0
uxth w0, w1
uxth w1, wzr
uxth w7, w8
uxth w15, w16
uxth w16, w15
uxth w29, w30
uxth w30, w29
uxth wzr, w0
extr x0, x1, x2, #0
extr x1, xzr, x0, #1
extr x7, x8, x9, #7
extr x15, x16, x17, #31
extr x16, x15, x14, #32
extr x29, x30, xzr, #63
extr x30, x29, x28, #0
extr xzr, x0, x30, #1
ror w0, w1, #0
ror w0, w1, w2
ror w1, wzr, #1
ror w1, wzr, w0
ror w7, w8, #7
ror w7, w8, w9
ror w15, w16, #16
ror w15, w16, w17
ror w16, w15, #25
ror w16, w15, w14
ror w29, w30, #31
ror w29, w30, wzr
ror w30, w29, #0
ror w30, w29, w28
ror wzr, w0, #1
ror wzr, w0, w30
and x0, x3, #0x1
orr x0, x3, #0x1
eor x0, x3, #0x1
ands x0, x3, #0x1
tst x3, #0x1
and x7, x8, #0x2
orr x7, x8, #0x2
eor x7, x8, #0x2
ands x7, x8, #0x2
tst x8, #0x2
and x14, x13, #0xff
orr x14, x13, #0xff
eor x14, x13, #0xff
ands x14, x13, #0xff
tst x13, #0xff
and x21, x18, #0xff00
orr x21, x18, #0xff00
eor x21, x18, #0xff00
ands x21, x18, #0xff00
tst x18, #0xff00
and x28, x23, #0x5555555555555555
orr x28, x23, #0x5555555555555555
eor x28, x23, #0x5555555555555555
ands x28, x23, #0x5555555555555555
tst x23, #0x5555555555555555
and x3, x28, #0xaaaaaaaaaaaaaaaa
orr x3, x28, #0xaaaaaaaaaaaaaaaa
eor x3, x28, #0xaaaaaaaaaaaaaaaa
ands x3, x28, #0xaaaaaaaaaaaaaaaa
tst x28, #0xaaaaaaaaaaaaaaaa
and x10, x1, #0x3333333333333333
orr x10, x1, #0x3333333333333333
eor x10, x1, #0x3333333333333333
ands x10, x1, #0x3333333333333333
tst x1, #0x3333333333333333
and x17, x6, #0x7777777777777777
orr x17, x6, #0x7777777777777777
eor x17, x6, #0x7777777777777777
ands x17, x6, #0x7777777777777777
tst x6, #0x7777777777777777
and x24, x11, #0xf0f0f0f0f0f0f0f
orr x24, x11, #0xf0f0f0f0f0f0f0f
eor x24, x11, #0xf0f0f0f0f0f0f0f
ands x24, x11, #0xf0f0f0f0f0f0f0f
tst x11, #0xf0f0f0f0f0f0f0f
and sp, x16, #0xff00ff00ff00ff
orr sp, x16, #0xff00ff00ff00ff
eor sp, x16, #0xff00ff00ff00ff
ands xzr, x16, #0xff00ff00ff00ff
tst x16, #0xff00ff00ff00ff
and x6, x21, #0xffff0000ffff
orr x6, x21, #0xffff0000ffff
eor x6, x21, #0xffff0000ffff
ands x6, x21, #0xffff0000ffff
tst x21, #0xffff0000ffff
and x13, x26, #0xffffffff
orr x13, x26, #0xffffffff
eor x13, x26, #0xffffffff
ands x13, x26, #0xffffffff
tst x26, #0xffffffff
and x20, xzr, #0xfff000
orr x20, xzr, #0xfff000
eor x20, xzr, #0xfff000
ands x20, xzr, #0xfff000
tst xzr, #0xfff000
and x27, x4, #0x7fffffffffffffff
orr x27, x4, #0x7fffffffffffffff
eor x27, x4, #0x7fffffffffffffff
ands x27, x4, #0x7fffffffffffffff
tst x4, #0x7fffffffffffffff
and x2, x9, #0x8000000000000000
orr x2, x9, #0x8000000000000000
eor x2, x9, #0x8000000000000000
ands x2, x9, #0x8000000000000000
tst x9, #0x8000000000000000
and x9, x14, #0xfffffffffffffffe
orr x9, x14, #0xfffffffffffffffe
eor x9, x14, #0xfffffffffffffffe
ands x9, x14, #0xfffffffffffffffe
tst x14, #0xfffffffffffffffe
and x16, x19, #0x8000000000000001
orr x16, x19, #0x8000000000000001
eor x16, x19, #0x8000000000000001
ands x16, x19, #0x8000000000000001
tst x19, #0x8000000000000001
and x23, x24, #0xc000000000000003
orr x23, x24, #0xc000000000000003
eor x23, x24, #0xc000000000000003
ands x23, x24, #0xc000000000000003
tst x24, #0xc000000000000003
and x30, x29, #0xffff000000000000
orr x30, x29, #0xffff000000000000
eor x30, x29, #0xffff000000000000
ands x30, x29, #0xffff000000000000
tst x29, #0xffff000000000000
str x0, [x1, #-256]!
ldr x0, [x1, x9, lsl #3]
str x0, [x1, #-16]!
ldr x0, [x1, x9, lsl #3]
str x0, [sp, #-8]!
ldr x0, [sp, x9, lsl #3]
str x1, [x2, #-1]!
ldr x1, [x2, x10, lsl #3]
str x1, [x2, #0]!
ldr x1, [x2, x10, lsl #3]
str x1, [x30, #1]!
ldr x1, [x30, x10, lsl #3]
str x2, [x3, #8]!
ldr x2, [x3, x11, lsl #3]
str x2, [x3, #16]!
ldr x2, [x3, x11, lsl #3]
str x2, [x29, #255]!
ldr x2, [x29, x11, lsl #3]
str x3, [x4, #-256]!
ldr x3, [x4, x12, lsl #3]
str x3, [x4, #-16]!
ldr x3, [x4, x12, lsl #3]
str x3, [x28, #-8]!
ldr x3, [x28, x12, lsl #3]
str x4, [x5, #-1]!
ldr x4, [x5, x13, lsl #3]
str x4, [x5, #0]!
ldr x4, [x5, x13, lsl #3]
str x4, [x27, #1]!
ldr x4, [x27, x13, lsl #3]
str x5, [x6, #8]!
ldr x5, [x6, x14, lsl #3]
str x5, [x6, #16]!
ldr x5, [x6, x14, lsl #3]
str x5, [x26, #255]!
ldr x5, [x26, x14, lsl #3]
str x6, [x7, #-256]!
ldr x6, [x7, x15, lsl #3]
str x6, [x7, #-16]!
ldr x6, [x7, x15, lsl #3]
str x6, [x25, #-8]!
ldr x6, [x25, x15, lsl #3]
str x7, [x8, #-1]!
ldr x7, [x8, x16, lsl #3]
str x7, [x8, #0]!
ldr x7, [x8, x16, lsl #3]
str x7, [x24, #1]!
ldr x7, [x24, x16, lsl #3]
str x8, [x9, #8]!
ldr x8, [x9, x17, lsl #3]
str x8, [x9, #16]!
ldr x8, [x9, x17, lsl #3]
str x8, [x23, #255]!
ldr x8, [x23, x17, lsl #3]
str x9, [x10, #-256]!
ldr x9, [x10, x18, lsl #3]
str x9, [x10, #-16]!
ldr x9, [x10, x18, lsl #3]
str x9, [x22, #-8]!
ldr x9, [x22, x18, lsl #3]
str x10, [x11, #-1]!
ldr x10, [x11, x19, lsl #3]
str x10, [x11, #0]!
ldr x10, [x11, x19, lsl #3]
str x10, [x21, #1]!
ldr x10, [x21, x19, lsl #3]
str x11, [x12, #8]!
ldr x11, [x12, x20, lsl #3]
str x11, [x12, #16]!
ldr x11, [x12, x20, lsl #3]
str x11, [x20, #255]!
ldr x11, [x20, x20, lsl #3]
str x12, [x13, #-256]!
ldr x12, [x13, x21, lsl #3]
str x12, [x13, #-16]!
ldr x12, [x13, x21, lsl #3]
str x12, [x19, #-8]!
ldr x12, [x19, x21, lsl #3]
str x13, [x14, #-1]!
ldr x13, [x14, x22, lsl #3]
str x13, [x14, #0]!
ldr x13, [x14, x22, lsl #3]
str x13, [x18, #1]!
ldr x13, [x18, x22, lsl #3]
str x14, [x15, #8]!
ldr x14, [x15, x23, lsl #3]
str x14, [x15, #16]!
ldr x14, [x15, x23, lsl #3]
str x14, [x17, #255]!
ldr x14, [x17, x23, lsl #3]
str x15, [x16, #-256]!
ldr x15, [x16, x24, lsl #3]
str x15, [x16, #-16]!
ldr x15, [x16, x24, lsl #3]
str x16, [x17, #-8]!
ldr x16, [x17, x25, lsl #3]
str x16, [x17, #-1]!
ldr x16, [x17, x25, lsl #3]
str x16, [x15, #0]!
ldr x16, [x15, x25, lsl #3]
str x17, [x18, #1]!
ldr x17, [x18, x26, lsl #3]
str x17, [x18, #8]!
ldr x17, [x18, x26, lsl #3]
str x17, [x14, #16]!
ldr x17, [x14, x26, lsl #3]
str x18, [x19, #255]!
ldr x18, [x19, x27, lsl #3]
str x18, [x19, #-256]!
ldr x18, [x19, x27, lsl #3]
str x18, [x13, #-16]!
ldr x18, [x13, x27, lsl #3]
str x19, [x20, #-8]!
ldr x19, [x20, x28, lsl #3]
str x19, [x20, #-1]!
ldr x19, [x20, x28, lsl #3]
str x19, [x12, #0]!
ldr x19, [x12, x28, lsl #3]
str x20, [x21, #1]!
ldr x20, [x21, x29, lsl #3]
str x20, [x21, #8]!
ldr x20, [x21, x29, lsl #3]
str x20, [x11, #16]!
ldr x20, [x11, x29, lsl #3]
str x21, [x22, #255]!
ldr x21, [x22, x30, lsl #3]
str x21, [x22, #-256]!
ldr x21, [x22, x30, lsl #3]
str x21, [x10, #-16]!
ldr x21, [x10, x30, lsl #3]
str x22, [x23, #-8]!
ldr x22, [x23, xzr, lsl #3]
str x22, [x23, #-1]!
ldr x22, [x23, xzr, lsl #3]
str x22, [x9, #0]!
ldr x22, [x9, xzr, lsl #3]
str x23, [x24, #1]!
ldr x23, [x24, x0, lsl #3]
str x23, [x24, #8]!
ldr x23, [x24, x0, lsl #3]
str x23, [x8, #16]!
ldr x23, [x8, x0, lsl #3]
str x24, [x25, #255]!
ldr x24, [x25, x1, lsl #3]
str x24, [x25, #-256]!
ldr x24, [x25, x1, lsl #3]
str x24, [x7, #-16]!
ldr x24, [x7, x1, lsl #3]
str x25, [x26, #-8]!
ldr x25, [x26, x2, lsl #3]
str x25, [x26, #-1]!
ldr x25, [x26, x2, lsl #3]
str x25, [x6, #0]!
ldr x25, [x6, x2, lsl #3]
str x26, [x27, #1]!
ldr x26, [x27, x3, lsl #3]
str x26, [x27, #8]!
ldr x26, [x27, x3, lsl #3]
str x26, [x5, #16]!
ldr x26, [x5, x3, lsl #3]
str x27, [x28, #255]!
ldr x27, [x28, x4, lsl #3]
str x27, [x28, #-256]!
ldr x27, [x28, x4, lsl #3]
str x27, [x4, #-16]!
ldr x27, [x4, x4, lsl #3]
str x28, [x29, #-8]!
ldr x28, [x29, x5, lsl #3]
str x28, [x29, #-1]!
ldr x28, [x29, x5, lsl #3]
str x28, [x3, #0]!
ldr x28, [x3, x5, lsl #3]
str x29, [x30, #1]!
ldr x29, [x30, x6, lsl #3]
str x29, [x30, #8]!
ldr x29, [x30, x6, lsl #3]
str x29, [x2, #16]!
ldr x29, [x2, x6, lsl #3]
str x30, [sp, #255]!
ldr x30, [sp, x7, lsl #3]
str x30, [sp, #-256]!
ldr x30, [sp, x7, lsl #3]
str x30, [x1, #-16]!
ldr x30, [x1, x7, lsl #3]
str xzr, [x0, #-8]!
ldr xzr, [x0, x8, lsl #3]
str xzr, [x0, #-1]!
ldr xzr, [x0, x8, lsl #3]
str x0, [x1], #-256
str x1, [sp], #-16
str x7, [x8], #-8
str x15, [x16], #-1
str x16, [x15], #0
str x29, [x30], #1
str x30, [x29], #8
str xzr, [x0], #16
ldr x0, [x1, #-256]!
ldr x1, [sp, #-16]!
ldr x7, [x8, #-8]!
ldr x15, [x16, #-1]!
ldr x16, [x15, #0]!
ldr x29, [x30, #1]!
ldr x30, [x29, #8]!
ldr xzr, [x0, #16]!
ldr x0, [x1], #-256
ldr x1, [sp], #-16
ldr x7, [x8], #-8
ldr x15, [x16], #-1
ldr x16, [x15], #0
ldr x29, [x30], #1
ldr x30, [x29], #8
ldr xzr, [x0], #16
stur x0, [x1, #-256]
stur x1, [sp, #-16]
stur x7, [x8, #-8]
stur x15, [x16, #-1]
stur x16, [x15, #0]
stur x29, [x30, #1]
stur x30, [x29, #8]
stur xzr, [x0, #16]
ldur x0, [x1, #-256]
ldur x1, [sp, #-16]
ldur x7, [x8, #-8]
ldur x15, [x16, #-1]
ldur x16, [x15, #0]
ldur x29, [x30, #1]
ldur x30, [x29, #8]
ldur xzr, [x0, #16]
sturb w0, [x1, #-256]
sturb w1, [sp, #-16]
sturb w7, [x8, #-8]
sturb w15, [x16, #-1]
sturb w16, [x15, #0]
sturb w29, [x30, #1]
sturb w30, [x29, #8]
sturb wzr, [x0, #16]
ldurb w0, [x1, #-256]
ldurb w1, [sp, #-16]
ldurb w7, [x8, #-8]
ldurb w15, [x16, #-1]
ldurb w16, [x15, #0]
ldurb w29, [x30, #1]
ldurb w30, [x29, #8]
ldurb wzr, [x0, #16]
str x0, [x1, x2, lsl #3]
str x1, [sp, x0, lsl #3]
str x7, [x8, x9, lsl #3]
str x15, [x16, x17, lsl #3]
str x16, [x15, x14, lsl #3]
str x29, [x30, xzr, lsl #3]
str x30, [x29, x28, lsl #3]
str xzr, [x0, x30, lsl #3]
ldrb w0, [x1, x2]
ldrb w1, [sp, x0]
ldrb w7, [x8, x9]
ldrb w15, [x16, x17]
ldrb w16, [x15, x14]
ldrb w29, [x30, xzr]
ldrb w30, [x29, x28]
ldrb wzr, [x0, x30]
strb w0, [x1, x2]
strb w1, [sp, x0]
strb w7, [x8, x9]
strb w15, [x16, x17]
strb w16, [x15, x14]
strb w29, [x30, xzr]
strb w30, [x29, x28]
strb wzr, [x0, x30]
cbz x0, #8
cbnz x0, #8
br x0
blr x0
cbz x1, #-4
cbnz x1, #-4
br x1
blr x1
cbz x2, #1048572
cbnz x2, #1048572
br x2
blr x2
cbz x3, #-1048576
cbnz x3, #-1048576
br x3
blr x3
cbz x4, #0
cbnz x4, #0
br x4
blr x4
cbz x5, #8
cbnz x5, #8
br x5
blr x5
cbz x6, #-4
cbnz x6, #-4
br x6
blr x6
cbz x7, #1048572
cbnz x7, #1048572
br x7
blr x7
cbz x8, #-1048576
cbnz x8, #-1048576
br x8
blr x8
cbz x9, #0
cbnz x9, #0
br x9
blr x9
cbz x10, #8
cbnz x10, #8
br x10
blr x10
cbz x11, #-4
cbnz x11, #-4
br x11
blr x11
cbz x12, #1048572
cbnz x12, #1048572
br x12
blr x12
cbz x13, #-1048576
cbnz x13, #-1048576
br x13
blr x13
cbz x14, #0
cbnz x14, #0
br x14
blr x14
cbz x15, #8
cbnz x15, #8
br x15
blr x15
cbz x16, #-4
cbnz x16, #-4
br x16
blr x16
cbz x17, #1048572
cbnz x17, #1048572
br x17
blr x17
cbz x18, #-1048576
cbnz x18, #-1048576
br x18
blr x18
cbz x19, #0
cbnz x19, #0
br x19
blr x19
cbz x20, #8
cbnz x20, #8
br x20
blr x20
cbz x21, #-4
cbnz x21, #-4
br x21
blr x21
cbz x22, #1048572
cbnz x22, #1048572
br x22
blr x22
cbz x23, #-1048576
cbnz x23, #-1048576
br x23
blr x23
cbz x24, #0
cbnz x24, #0
br x24
blr x24
cbz x25, #8
cbnz x25, #8
br x25
blr x25
cbz x26, #-4
cbnz x26, #-4
br x26
blr x26
cbz x27, #1048572
cbnz x27, #1048572
br x27
blr x27
cbz x28, #-1048576
cbnz x28, #-1048576
br x28
blr x28
cbz x29, #0
cbnz x29, #0
br x29
blr x29
cbz x30, #8
cbnz x30, #8
br x30
blr x30
cbz xzr, #-4
cbnz xzr, #-4
br xzr
blr xzr
ldar x0, [x0]
ldar x0, [x1]
ldar x0, [sp]
ldar x1, [x1]
ldar x1, [x2]
ldar x1, [x30]
ldar x2, [x2]
ldar x2, [x3]
ldar x2, [x29]
ldar x3, [x3]
ldar x3, [x4]
ldar x3, [x28]
ldar x4, [x4]
ldar x4, [x5]
ldar x4, [x27]
ldar x5, [x5]
ldar x5, [x6]
ldar x5, [x26]
ldar x6, [x6]
ldar x6, [x7]
ldar x6, [x25]
ldar x7, [x7]
ldar x7, [x8]
ldar x7, [x24]
ldar x8, [x8]
ldar x8, [x9]
ldar x8, [x23]
ldar x9, [x9]
ldar x9, [x10]
ldar x9, [x22]
ldar x10, [x10]
ldar x10, [x11]
ldar x10, [x21]
ldar x11, [x11]
ldar x11, [x12]
ldar x11, [x20]
ldar x12, [x12]
ldar x12, [x13]
ldar x12, [x19]
ldar x13, [x13]
ldar x13, [x14]
ldar x13, [x18]
ldar x14, [x14]
ldar x14, [x15]
ldar x14, [x17]
ldar x15, [x15]
ldar x15, [x16]
ldar x16, [x16]
ldar x16, [x17]
ldar x16, [x15]
ldar x17, [x17]
ldar x17, [x18]
ldar x17, [x14]
ldar x18, [x18]
ldar x18, [x19]
ldar x18, [x13]
ldar x19, [x19]
ldar x19, [x20]
ldar x19, [x12]
ldar x20, [x20]
ldar x20, [x21]
ldar x20, [x11]
ldar x21, [x21]
ldar x21, [x22]
ldar x21, [x10]
ldar x22, [x22]
ldar x22, [x23]
ldar x22, [x9]
ldar x23, [x23]
ldar x23, [x24]
ldar x23, [x8]
ldar x24, [x24]
ldar x24, [x25]
ldar x24, [x7]
ldar x25, [x25]
ldar x25, [x26]
ldar x25, [x6]
ldar x26, [x26]
ldar x26, [x27]
ldar x26, [x5]
ldar x27, [x27]
ldar x27, [x28]
ldar x27, [x4]
ldar x28, [x28]
ldar x28, [x29]
ldar x28, [x3]
ldar x29, [x29]
ldar x29, [x30]
ldar x29, [x2]
ldar x30, [x30]
ldar x30, [sp]
ldar x30, [x1]
ldar xzr, [sp]
ldar xzr, [x0]
stlr x0, [x1]
ldaxr x0, [x1]
stlxr w2, x0, [x1]
ldarb w0, [x1]
stlrb w0, [x1]
ldaxrb w0, [x1]
stlxrb w2, w0, [x1]
ldarh w0, [x1]
stlrh w0, [x1]
ldaxrh w0, [x1]
stlxrh w2, w0, [x1]
ldar w0, [x1]
stlr w0, [x1]
ldaxr w0, [x1]
stlxr w2, w0, [x1]
stlr x1, [sp]
ldaxr x1, [sp]
stlxr w0, x1, [sp]
ldarb w1, [sp]
stlrb w1, [sp]
ldaxrb w1, [sp]
stlxrb w0, w1, [sp]
ldarh w1, [sp]
stlrh w1, [sp]
ldaxrh w1, [sp]
stlxrh w0, w1, [sp]
ldar w1, [sp]
stlr w1, [sp]
ldaxr w1, [sp]
stlxr w0, w1, [sp]
stlr x7, [x8]
ldaxr x7, [x8]
stlxr w9, x7, [x8]
ldarb w7, [x8]
stlrb w7, [x8]
ldaxrb w7, [x8]
stlxrb w9, w7, [x8]
ldarh w7, [x8]
stlrh w7, [x8]
ldaxrh w7, [x8]
stlxrh w9, w7, [x8]
ldar w7, [x8]
stlr w7, [x8]
ldaxr w7, [x8]
stlxr w9, w7, [x8]
stlr x15, [x16]
ldaxr x15, [x16]
stlxr w17, x15, [x16]
ldarb w15, [x16]
stlrb w15, [x16]
ldaxrb w15, [x16]
stlxrb w17, w15, [x16]
ldarh w15, [x16]
stlrh w15, [x16]
ldaxrh w15, [x16]
stlxrh w17, w15, [x16]
ldar w15, [x16]
stlr w15, [x16]
ldaxr w15, [x16]
stlxr w17, w15, [x16]
stlr x16, [x15]
ldaxr x16, [x15]
stlxr w14, x16, [x15]
ldarb w16, [x15]
stlrb w16, [x15]
ldaxrb w16, [x15]
stlxrb w14, w16, [x15]
ldarh w16, [x15]
stlrh w16, [x15]
ldaxrh w16, [x15]
stlxrh w14, w16, [x15]
ldar w16, [x15]
stlr w16, [x15]
ldaxr w16, [x15]
stlxr w14, w16, [x15]
stlr x29, [x30]
ldaxr x29, [x30]
stlxr wzr, x29, [x30]
ldarb w29, [x30]
stlrb w29, [x30]
ldaxrb w29, [x30]
stlxrb wzr, w29, [x30]
ldarh w29, [x30]
stlrh w29, [x30]
ldaxrh w29, [x30]
stlxrh wzr, w29, [x30]
ldar w29, [x30]
stlr w29, [x30]
ldaxr w29, [x30]
stlxr wzr, w29, [x30]
stlr x30, [x29]
ldaxr x30, [x29]
stlxr w28, x30, [x29]
ldarb w30, [x29]
stlrb w30, [x29]
ldaxrb w30, [x29]
stlxrb w28, w30, [x29]
ldarh w30, [x29]
stlrh w30, [x29]
ldaxrh w30, [x29]
stlxrh w28, w30, [x29]
ldar w30, [x29]
stlr w30, [x29]
ldaxr w30, [x29]
stlxr w28, w30, [x29]
stlr xzr, [x0]
ldaxr xzr, [x0]
stlxr w30, xzr, [x0]
ldarb wzr, [x0]
stlrb wzr, [x0]
ldaxrb wzr, [x0]
stlxrb w30, wzr, [x0]
ldarh wzr, [x0]
stlrh wzr, [x0]
ldaxrh wzr, [x0]
stlxrh w30, wzr, [x0]
ldar wzr, [x0]
stlr wzr, [x0]
ldaxr wzr, [x0]
stlxr w30, wzr, [x0]
clrex
ldaddalb w2, w0, [x1]
swpalb w2, w0, [x1]
casalb w2, w0, [x1]
ldaddalh w2, w0, [x1]
swpalh w2, w0, [x1]
casalh w2, w0, [x1]
ldaddal w2, w0, [x1]
swpal w2, w0, [x1]
casal w2, w0, [x1]
ldaddal x2, x0, [x1]
swpal x2, x0, [x1]
casal x2, x0, [x1]
ldaddalb w0, w1, [sp]
swpalb w0, w1, [sp]
casalb w0, w1, [sp]
ldaddalh w0, w1, [sp]
swpalh w0, w1, [sp]
casalh w0, w1, [sp]
ldaddal w0, w1, [sp]
swpal w0, w1, [sp]
casal w0, w1, [sp]
ldaddal x0, x1, [sp]
swpal x0, x1, [sp]
casal x0, x1, [sp]
ldaddalb w9, w7, [x8]
swpalb w9, w7, [x8]
casalb w9, w7, [x8]
ldaddalh w9, w7, [x8]
swpalh w9, w7, [x8]
casalh w9, w7, [x8]
ldaddal w9, w7, [x8]
swpal w9, w7, [x8]
casal w9, w7, [x8]
ldaddal x9, x7, [x8]
swpal x9, x7, [x8]
casal x9, x7, [x8]
ldaddalb w17, w15, [x16]
swpalb w17, w15, [x16]
casalb w17, w15, [x16]
ldaddalh w17, w15, [x16]
swpalh w17, w15, [x16]
casalh w17, w15, [x16]
ldaddal w17, w15, [x16]
swpal w17, w15, [x16]
casal w17, w15, [x16]
ldaddal x17, x15, [x16]
swpal x17, x15, [x16]
casal x17, x15, [x16]
ldaddalb w14, w16, [x15]
swpalb w14, w16, [x15]
casalb w14, w16, [x15]
ldaddalh w14, w16, [x15]
swpalh w14, w16, [x15]
casalh w14, w16, [x15]
ldaddal w14, w16, [x15]
swpal w14, w16, [x15]
casal w14, w16, [x15]
ldaddal x14, x16, [x15]
swpal x14, x16, [x15]
casal x14, x16, [x15]
ldaddalb wzr, w29, [x30]
swpalb wzr, w29, [x30]
casalb wzr, w29, [x30]
ldaddalh wzr, w29, [x30]
swpalh wzr, w29, [x30]
casalh wzr, w29, [x30]
ldaddal wzr, w29, [x30]
swpal wzr, w29, [x30]
casal wzr, w29, [x30]
ldaddal xzr, x29, [x30]
swpal xzr, x29, [x30]
casal xzr, x29, [x30]
ldaddalb w28, w30, [x29]
swpalb w28, w30, [x29]
casalb w28, w30, [x29]
ldaddalh w28, w30, [x29]
swpalh w28, w30, [x29]
casalh w28, w30, [x29]
ldaddal w28, w30, [x29]
swpal w28, w30, [x29]
casal w28, w30, [x29]
ldaddal x28, x30, [x29]
swpal x28, x30, [x29]
casal x28, x30, [x29]
ldaddalb w30, wzr, [x0]
swpalb w30, wzr, [x0]
casalb w30, wzr, [x0]
ldaddalh w30, wzr, [x0]
swpalh w30, wzr, [x0]
casalh w30, wzr, [x0]
ldaddal w30, wzr, [x0]
swpal w30, wzr, [x0]
casal w30, wzr, [x0]
ldaddal x30, xzr, [x0]
swpal x30, xzr, [x0]
casal x30, xzr, [x0]
mrs x0, tpidr_el0
msr tpidr_el0, x0
mrs x1, tpidr_el0
msr tpidr_el0, x1
mrs x2, tpidr_el0
msr tpidr_el0, x2
mrs x3, tpidr_el0
msr tpidr_el0, x3
mrs x4, tpidr_el0
msr tpidr_el0, x4
mrs x5, tpidr_el0
msr tpidr_el0, x5
mrs x6, tpidr_el0
msr tpidr_el0, x6
mrs x7, tpidr_el0
msr tpidr_el0, x7
mrs x8, tpidr_el0
msr tpidr_el0, x8
mrs x9, tpidr_el0
msr tpidr_el0, x9
mrs x10, tpidr_el0
msr tpidr_el0, x10
mrs x11, tpidr_el0
msr tpidr_el0, x11
mrs x12, tpidr_el0
msr tpidr_el0, x12
mrs x13, tpidr_el0
msr tpidr_el0, x13
mrs x14, tpidr_el0
msr tpidr_el0, x14
mrs x15, tpidr_el0
msr tpidr_el0, x15
mrs x16, tpidr_el0
msr tpidr_el0, x16
mrs x17, tpidr_el0
msr tpidr_el0, x17
mrs x18, tpidr_el0
msr tpidr_el0, x18
mrs x19, tpidr_el0
msr tpidr_el0, x19
mrs x20, tpidr_el0
msr tpidr_el0, x20
mrs x21, tpidr_el0
msr tpidr_el0, x21
mrs x22, tpidr_el0
msr tpidr_el0, x22
mrs x23, tpidr_el0
msr tpidr_el0, x23
mrs x24, tpidr_el0
msr tpidr_el0, x24
mrs x25, tpidr_el0
msr tpidr_el0, x25
mrs x26, tpidr_el0
msr tpidr_el0, x26
mrs x27, tpidr_el0
msr tpidr_el0, x27
mrs x28, tpidr_el0
msr tpidr_el0, x28
mrs x29, tpidr_el0
msr tpidr_el0, x29
mrs x30, tpidr_el0
msr tpidr_el0, x30
mrs xzr, tpidr_el0
msr tpidr_el0, xzr
mrs x0, cntvct_el0
mrs x1, cntvct_el0
mrs x2, cntvct_el0
mrs x3, cntvct_el0
mrs x4, cntvct_el0
mrs x5, cntvct_el0
mrs x6, cntvct_el0
mrs x7, cntvct_el0
mrs x8, cntvct_el0
mrs x9, cntvct_el0
mrs x10, cntvct_el0
mrs x11, cntvct_el0
mrs x12, cntvct_el0
mrs x13, cntvct_el0
mrs x14, cntvct_el0
mrs x15, cntvct_el0
mrs x16, cntvct_el0
mrs x17, cntvct_el0
mrs x18, cntvct_el0
mrs x19, cntvct_el0
mrs x20, cntvct_el0
mrs x21, cntvct_el0
mrs x22, cntvct_el0
mrs x23, cntvct_el0
mrs x24, cntvct_el0
mrs x25, cntvct_el0
mrs x26, cntvct_el0
mrs x27, cntvct_el0
mrs x28, cntvct_el0
mrs x29, cntvct_el0
mrs x30, cntvct_el0
mrs xzr, cntvct_el0
mrs x0, s2_0_c0_c0_0
mrs x0, s2_7_c0_c0_0
mrs x0, s2_0_c15_c0_0
mrs x0, s2_0_c0_c15_0
mrs x0, s2_0_c0_c0_7
mrs x0, s3_7_c15_c15_7
mrs x0, s3_4_c15_c10_6
mrs x0, s3_3_c14_c0_6
fadd d0, d0, d11
fmov d0, x0
fmov x0, d0
fadd d0, d1, d11
fmov d0, x1
fmov x0, d1
fadd d0, d31, d11
fmov d0, xzr
fmov x0, d31
fadd d1, d1, d12
fmov d1, x1
fmov x1, d1
fadd d1, d2, d12
fmov d1, x2
fmov x1, d2
fadd d1, d30, d12
fmov d1, x30
fmov x1, d30
fadd d2, d2, d13
fmov d2, x2
fmov x2, d2
fadd d2, d3, d13
fmov d2, x3
fmov x2, d3
fadd d2, d29, d13
fmov d2, x29
fmov x2, d29
fadd d3, d3, d14
fmov d3, x3
fmov x3, d3
fadd d3, d4, d14
fmov d3, x4
fmov x3, d4
fadd d3, d28, d14
fmov d3, x28
fmov x3, d28
fadd d4, d4, d15
fmov d4, x4
fmov x4, d4
fadd d4, d5, d15
fmov d4, x5
fmov x4, d5
fadd d4, d27, d15
fmov d4, x27
fmov x4, d27
fadd d5, d5, d16
fmov d5, x5
fmov x5, d5
fadd d5, d6, d16
fmov d5, x6
fmov x5, d6
fadd d5, d26, d16
fmov d5, x26
fmov x5, d26
fadd d6, d6, d17
fmov d6, x6
fmov x6, d6
fadd d6, d7, d17
fmov d6, x7
fmov x6, d7
fadd d6, d25, d17
fmov d6, x25
fmov x6, d25
fadd d7, d7, d18
fmov d7, x7
fmov x7, d7
fadd d7, d8, d18
fmov d7, x8
fmov x7, d8
fadd d7, d24, d18
fmov d7, x24
fmov x7, d24
fadd d8, d8, d19
fmov d8, x8
fmov x8, d8
fadd d8, d9, d19
fmov d8, x9
fmov x8, d9
fadd d8, d23, d19
fmov d8, x23
fmov x8, d23
fadd d9, d9, d20
fmov d9, x9
fmov x9, d9
fadd d9, d10, d20
fmov d9, x10
fmov x9, d10
fadd d9, d22, d20
fmov d9, x22
fmov x9, d22
fadd d10, d10, d21
fmov d10, x10
fmov x10, d10
fadd d10, d11, d21
fmov d10, x11
fmov x10, d11
fadd d10, d21, d21
fmov d10, x21
fmov x10, d21
fadd d11, d11, d22
fmov d11, x11
fmov x11, d11
fadd d11, d12, d22
fmov d11, x12
fmov x11, d12
fadd d11, d20, d22
fmov d11, x20
fmov x11, d20
fadd d12, d12, d23
fmov d12, x12
fmov x12, d12
fadd d12, d13, d23
fmov d12, x13
fmov x12, d13
fadd d12, d19, d23
fmov d12, x19
fmov x12, d19
fadd d13, d13, d24
fmov d13, x13
fmov x13, d13
fadd d13, d14, d24
fmov d13, x14
fmov x13, d14
fadd d13, d18, d24
fmov d13, x18
fmov x13, d18
fadd d14, d14, d25
fmov d14, x14
fmov x14, d14
fadd d14, d15, d25
fmov d14, x15
fmov x14, d15
fadd d14, d17, d25
fmov d14, x17
fmov x14, d17
fadd d15, d15, d26
fmov d15, x15
fmov x15, d15
fadd d15, d16, d26
fmov d15, x16
fmov x15, d16
fadd d16, d16, d27
fmov d16, x16
fmov x16, d16
fadd d16, d17, d27
fmov d16, x17
fmov x16, d17
fadd d16, d15, d27
fmov d16, x15
fmov x16, d15
fadd d17, d17, d28
fmov d17, x17
fmov x17, d17
fadd d17, d18, d28
fmov d17, x18
fmov x17, d18
fadd d17, d14, d28
fmov d17, x14
fmov x17, d14
fadd d18, d18, d29
fmov d18, x18
fmov x18, d18
fadd d18, d19, d29
fmov d18, x19
fmov x18, d19
fadd d18, d13, d29
fmov d18, x13
fmov x18, d13
fadd d19, d19, d30
fmov d19, x19
fmov x19, d19
fadd d19, d20, d30
fmov d19, x20
fmov x19, d20
fadd d19, d12, d30
fmov d19, x12
fmov x19, d12
fadd d20, d20, d31
fmov d20, x20
fmov x20, d20
fadd d20, d21, d31
fmov d20, x21
fmov x20, d21
fadd d20, d11, d31
fmov d20, x11
fmov x20, d11
fadd d21, d21, d0
fmov d21, x21
fmov x21, d21
fadd d21, d22, d0
fmov d21, x22
fmov x21, d22
fadd d21, d10, d0
fmov d21, x10
fmov x21, d10
fadd d22, d22, d1
fmov d22, x22
fmov x22, d22
fadd d22, d23, d1
fmov d22, x23
fmov x22, d23
fadd d22, d9, d1
fmov d22, x9
fmov x22, d9
fadd d23, d23, d2
fmov d23, x23
fmov x23, d23
fadd d23, d24, d2
fmov d23, x24
fmov x23, d24
fadd d23, d8, d2
fmov d23, x8
fmov x23, d8
fadd d24, d24, d3
fmov d24, x24
fmov x24, d24
fadd d24, d25, d3
fmov d24, x25
fmov x24, d25
fadd d24, d7, d3
fmov d24, x7
fmov x24, d7
fadd d25, d25, d4
fmov d25, x25
fmov x25, d25
fadd d25, d26, d4
fmov d25, x26
fmov x25, d26
fadd d25, d6, d4
fmov d25, x6
fmov x25, d6
fadd d26, d26, d5
fmov d26, x26
fmov x26, d26
fadd d26, d27, d5
fmov d26, x27
fmov x26, d27
fadd d26, d5, d5
fmov d26, x5
fmov x26, d5
fadd d27, d27, d6
fmov d27, x27
fmov x27, d27
fadd d27, d28, d6
fmov d27, x28
fmov x27, d28
fadd d27, d4, d6
fmov d27, x4
fmov x27, d4
fadd d28, d28, d7
fmov d28, x28
fmov x28, d28
fadd d28, d29, d7
fmov d28, x29
fmov x28, d29
fadd d28, d3, d7
fmov d28, x3
fmov x28, d3
fadd d29, d29, d8
fmov d29, x29
fmov x29, d29
fadd d29, d30, d8
fmov d29, x30
fmov x29, d30
fadd d29, d2, d8
fmov d29, x2
fmov x29, d2
fadd d30, d30, d9
fmov d30, x30
fmov x30, d30
fadd d30, d31, d9
fmov d30, xzr
fmov x30, d31
fadd d30, d1, d9
fmov d30, x1
fmov x30, d1
fadd d31, d31, d10
fmov d31, xzr
fmov xzr, d31
fadd d31, d0, d10
fmov d31, x0
fmov xzr, d0
fsub d0, d1, d2
fsub d1, d31, d0
fsub d7, d8, d9
fsub d15, d16, d17
fsub d16, d15, d14
fsub d29, d30, d31
fsub d30, d29, d28
fsub d31, d0, d30
fmul d0, d1, d2
fmul d1, d31, d0
fmul d7, d8, d9
fmul d15, d16, d17
fmul d16, d15, d14
fmul d29, d30, d31
fmul d30, d29, d28
fmul d31, d0, d30
fdiv d0, d1, d2
fdiv d1, d31, d0
fdiv d7, d8, d9
fdiv d15, d16, d17
fdiv d16, d15, d14
fdiv d29, d30, d31
fdiv d30, d29, d28
fdiv d31, d0, d30
fcmp d0, d1
fsqrt d0, d1
fcmp d1, d31
fsqrt d1, d31
fcmp d7, d8
fsqrt d7, d8
fcmp d15, d16
fsqrt d15, d16
fcmp d16, d15
fsqrt d16, d15
fcmp d29, d30
fsqrt d29, d30
fcmp d30, d29
fsqrt d30, d29
fcmp d31, d0
fsqrt d31, d0
scvtf d0, x1
scvtf d1, xzr
scvtf d7, x8
scvtf d15, x16
scvtf d16, x15
scvtf d29, x30
scvtf d30, x29
scvtf d31, x0
ucvtf d0, x1
ucvtf d1, xzr
ucvtf d7, x8
ucvtf d15, x16
ucvtf d16, x15
ucvtf d29, x30
ucvtf d30, x29
ucvtf d31, x0
fcvtzs x0, d1
fcvtzs x1, d31
fcvtzs x7, d8
fcvtzs x15, d16
fcvtzs x16, d15
fcvtzs x29, d30
fcvtzs x30, d29
fcvtzs xzr, d0
fcvtzu x0, d1
fcvtzu x1, d31
fcvtzu x7, d8
fcvtzu x15, d16
fcvtzu x16, d15
fcvtzu x29, d30
fcvtzu x30, d29
fcvtzu xzr, d0
fadd s0, s0, s11
fmov s0, w0
fmov w0, s0
fadd s0, s1, s11
fmov s0, w1
fmov w0, s1
fadd s0, s31, s11
fmov s0, wzr
fmov w0, s31
fadd s1, s1, s12
fmov s1, w1
fmov w1, s1
fadd s1, s2, s12
fmov s1, w2
fmov w1, s2
fadd s1, s30, s12
fmov s1, w30
fmov w1, s30
fadd s2, s2, s13
fmov s2, w2
fmov w2, s2
fadd s2, s3, s13
fmov s2, w3
fmov w2, s3
fadd s2, s29, s13
fmov s2, w29
fmov w2, s29
fadd s3, s3, s14
fmov s3, w3
fmov w3, s3
fadd s3, s4, s14
fmov s3, w4
fmov w3, s4
fadd s3, s28, s14
fmov s3, w28
fmov w3, s28
fadd s4, s4, s15
fmov s4, w4
fmov w4, s4
fadd s4, s5, s15
fmov s4, w5
fmov w4, s5
fadd s4, s27, s15
fmov s4, w27
fmov w4, s27
fadd s5, s5, s16
fmov s5, w5
fmov w5, s5
fadd s5, s6, s16
fmov s5, w6
fmov w5, s6
fadd s5, s26, s16
fmov s5, w26
fmov w5, s26
fadd s6, s6, s17
fmov s6, w6
fmov w6, s6
fadd s6, s7, s17
fmov s6, w7
fmov w6, s7
fadd s6, s25, s17
fmov s6, w25
fmov w6, s25
fadd s7, s7, s18
fmov s7, w7
fmov w7, s7
fadd s7, s8, s18
fmov s7, w8
fmov w7, s8
fadd s7, s24, s18
fmov s7, w24
fmov w7, s24
fadd s8, s8, s19
fmov s8, w8
fmov w8, s8
fadd s8, s9, s19
fmov s8, w9
fmov w8, s9
fadd s8, s23, s19
fmov s8, w23
fmov w8, s23
fadd s9, s9, s20
fmov s9, w9
fmov w9, s9
fadd s9, s10, s20
fmov s9, w10
fmov w9, s10
fadd s9, s22, s20
fmov s9, w22
fmov w9, s22
fadd s10, s10, s21
fmov s10, w10
fmov w10, s10
fadd s10, s11, s21
fmov s10, w11
fmov w10, s11
fadd s10, s21, s21
fmov s10, w21
fmov w10, s21
fadd s11, s11, s22
fmov s11, w11
fmov w11, s11
fadd s11, s12, s22
fmov s11, w12
fmov w11, s12
fadd s11, s20, s22
fmov s11, w20
fmov w11, s20
fadd s12, s12, s23
fmov s12, w12
fmov w12, s12
fadd s12, s13, s23
fmov s12, w13
fmov w12, s13
fadd s12, s19, s23
fmov s12, w19
fmov w12, s19
fadd s13, s13, s24
fmov s13, w13
fmov w13, s13
fadd s13, s14, s24
fmov s13, w14
fmov w13, s14
fadd s13, s18, s24
fmov s13, w18
fmov w13, s18
fadd s14, s14, s25
fmov s14, w14
fmov w14, s14
fadd s14, s15, s25
fmov s14, w15
fmov w14, s15
fadd s14, s17, s25
fmov s14, w17
fmov w14, s17
fadd s15, s15, s26
fmov s15, w15
fmov w15, s15
fadd s15, s16, s26
fmov s15, w16
fmov w15, s16
fadd s16, s16, s27
fmov s16, w16
fmov w16, s16
fadd s16, s17, s27
fmov s16, w17
fmov w16, s17
fadd s16, s15, s27
fmov s16, w15
fmov w16, s15
fadd s17, s17, s28
fmov s17, w17
fmov w17, s17
fadd s17, s18, s28
fmov s17, w18
fmov w17, s18
fadd s17, s14, s28
fmov s17, w14
fmov w17, s14
fadd s18, s18, s29
fmov s18, w18
fmov w18, s18
fadd s18, s19, s29
fmov s18, w19
fmov w18, s19
fadd s18, s13, s29
fmov s18, w13
fmov w18, s13
fadd s19, s19, s30
fmov s19, w19
fmov w19, s19
fadd s19, s20, s30
fmov s19, w20
fmov w19, s20
fadd s19, s12, s30
fmov s19, w12
fmov w19, s12
fadd s20, s20, s31
fmov s20, w20
fmov w20, s20
fadd s20, s21, s31
fmov s20, w21
fmov w20, s21
fadd s20, s11, s31
fmov s20, w11
fmov w20, s11
fadd s21, s21, s0
fmov s21, w21
fmov w21, s21
fadd s21, s22, s0
fmov s21, w22
fmov w21, s22
fadd s21, s10, s0
fmov s21, w10
fmov w21, s10
fadd s22, s22, s1
fmov s22, w22
fmov w22, s22
fadd s22, s23, s1
fmov s22, w23
fmov w22, s23
fadd s22, s9, s1
fmov s22, w9
fmov w22, s9
fadd s23, s23, s2
fmov s23, w23
fmov w23, s23
fadd s23, s24, s2
fmov s23, w24
fmov w23, s24
fadd s23, s8, s2
fmov s23, w8
fmov w23, s8
fadd s24, s24, s3
fmov s24, w24
fmov w24, s24
fadd s24, s25, s3
fmov s24, w25
fmov w24, s25
fadd s24, s7, s3
fmov s24, w7
fmov w24, s7
fadd s25, s25, s4
fmov s25, w25
fmov w25, s25
fadd s25, s26, s4
fmov s25, w26
fmov w25, s26
fadd s25, s6, s4
fmov s25, w6
fmov w25, s6
fadd s26, s26, s5
fmov s26, w26
fmov w26, s26
fadd s26, s27, s5
fmov s26, w27
fmov w26, s27
fadd s26, s5, s5
fmov s26, w5
fmov w26, s5
fadd s27, s27, s6
fmov s27, w27
fmov w27, s27
fadd s27, s28, s6
fmov s27, w28
fmov w27, s28
fadd s27, s4, s6
fmov s27, w4
fmov w27, s4
fadd s28, s28, s7
fmov s28, w28
fmov w28, s28
fadd s28, s29, s7
fmov s28, w29
fmov w28, s29
fadd s28, s3, s7
fmov s28, w3
fmov w28, s3
fadd s29, s29, s8
fmov s29, w29
fmov w29, s29
fadd s29, s30, s8
fmov s29, w30
fmov w29, s30
fadd s29, s2, s8
fmov s29, w2
fmov w29, s2
fadd s30, s30, s9
fmov s30, w30
fmov w30, s30
fadd s30, s31, s9
fmov s30, wzr
fmov w30, s31
fadd s30, s1, s9
fmov s30, w1
fmov w30, s1
fadd s31, s31, s10
fmov s31, wzr
fmov wzr, s31
fadd s31, s0, s10
fmov s31, w0
fmov wzr, s0
fsub s0, s1, s2
fsub s1, s31, s0
fsub s7, s8, s9
fsub s15, s16, s17
fsub s16, s15, s14
fsub s29, s30, s31
fsub s30, s29, s28
fsub s31, s0, s30
fmul s0, s1, s2
fmul s1, s31, s0
fmul s7, s8, s9
fmul s15, s16, s17
fmul s16, s15, s14
fmul s29, s30, s31
fmul s30, s29, s28
fmul s31, s0, s30
fdiv s0, s1, s2
fdiv s1, s31, s0
fdiv s7, s8, s9
fdiv s15, s16, s17
fdiv s16, s15, s14
fdiv s29, s30, s31
fdiv s30, s29, s28
fdiv s31, s0, s30
fcmp s0, s1
fsqrt s0, s1
fcmp s1, s31
fsqrt s1, s31
fcmp s7, s8
fsqrt s7, s8
fcmp s15, s16
fsqrt s15, s16
fcmp s16, s15
fsqrt s16, s15
fcmp s29, s30
fsqrt s29, s30
fcmp s30, s29
fsqrt s30, s29
fcmp s31, s0
fsqrt s31, s0
scvtf s0, x1
scvtf s1, xzr
scvtf s7, x8
scvtf s15, x16
scvtf s16, x15
scvtf s29, x30
scvtf s30, x29
scvtf s31, x0
ucvtf s0, x1
ucvtf s1, xzr
ucvtf s7, x8
ucvtf s15, x16
ucvtf s16, x15
ucvtf s29, x30
ucvtf s30, x29
ucvtf s31, x0
fcvtzs x0, s1
fcvtzs x1, s31
fcvtzs x7, s8
fcvtzs x15, s16
fcvtzs x16, s15
fcvtzs x29, s30
fcvtzs x30, s29
fcvtzs xzr, s0
fcvtzu x0, s1
fcvtzu x1, s31
fcvtzu x7, s8
fcvtzu x15, s16
fcvtzu x16, s15
fcvtzu x29, s30
fcvtzu x30, s29
fcvtzu xzr, s0
fcvt d0, s1
fcvt s0, d1
fcvt d1, s31
fcvt s1, d31
fcvt d7, s8
fcvt s7, d8
fcvt d15, s16
fcvt s15, d16
fcvt d16, s15
fcvt s16, d15
fcvt d29, s30
fcvt s29, d30
fcvt d30, s29
fcvt s30, d29
fcvt d31, s0
fcvt s31, d0
stp d0, d1, [x2]
stp d1, d2, [x3, #8]
stp d2, d3, [x4, #-8]
stp d3, d4, [x5, #16]
stp d4, d5, [x6, #-16]
stp d5, d6, [x7, #504]
stp d6, d7, [x8, #-512]
stp d7, d8, [x9]
stp d8, d9, [x10, #8]
stp d9, d10, [x11, #-8]
stp d10, d11, [x12, #16]
stp d11, d12, [x13, #-16]
stp d12, d13, [x14, #504]
stp d13, d14, [x15, #-512]
stp d14, d15, [x16]
stp d15, d16, [x17, #8]
stp d16, d17, [x18, #-8]
stp d17, d18, [x19, #16]
stp d18, d19, [x20, #-16]
stp d19, d20, [x21, #504]
stp d20, d21, [x22, #-512]
stp d21, d22, [x23]
stp d22, d23, [x24, #8]
stp d23, d24, [x25, #-8]
stp d24, d25, [x26, #16]
stp d25, d26, [x27, #-16]
stp d26, d27, [x28, #504]
stp d27, d28, [x29, #-512]
stp d28, d29, [x30]
stp d29, d30, [sp, #8]
stp d30, d31, [x0, #-8]
stp d31, d0, [x1, #16]
stp d8, d9, [sp]
stp d8, d9, [sp, #8]
stp d8, d9, [sp, #-8]
stp d8, d9, [sp, #16]
stp d8, d9, [sp, #-16]
stp d8, d9, [sp, #504]
stp d8, d9, [sp, #-512]
stp d0, d1, [x2, #0]!
stp d1, d2, [x3, #8]!
stp d2, d3, [x4, #-8]!
stp d3, d4, [x5, #16]!
stp d4, d5, [x6, #-16]!
stp d5, d6, [x7, #504]!
stp d6, d7, [x8, #-512]!
stp d7, d8, [x9, #0]!
stp d8, d9, [x10, #8]!
stp d9, d10, [x11, #-8]!
stp d10, d11, [x12, #16]!
stp d11, d12, [x13, #-16]!
stp d12, d13, [x14, #504]!
stp d13, d14, [x15, #-512]!
stp d14, d15, [x16, #0]!
stp d15, d16, [x17, #8]!
stp d16, d17, [x18, #-8]!
stp d17, d18, [x19, #16]!
stp d18, d19, [x20, #-16]!
stp d19, d20, [x21, #504]!
stp d20, d21, [x22, #-512]!
stp d21, d22, [x23, #0]!
stp d22, d23, [x24, #8]!
stp d23, d24, [x25, #-8]!
stp d24, d25, [x26, #16]!
stp d25, d26, [x27, #-16]!
stp d26, d27, [x28, #504]!
stp d27, d28, [x29, #-512]!
stp d28, d29, [x30, #0]!
stp d29, d30, [sp, #8]!
stp d30, d31, [x0, #-8]!
stp d31, d0, [x1, #16]!
stp d8, d9, [sp, #0]!
stp d8, d9, [sp, #8]!
stp d8, d9, [sp, #-8]!
stp d8, d9, [sp, #16]!
stp d8, d9, [sp, #-16]!
stp d8, d9, [sp, #504]!
stp d8, d9, [sp, #-512]!
stp d0, d1, [x2], #0
stp d1, d2, [x3], #8
stp d2, d3, [x4], #-8
stp d3, d4, [x5], #16
stp d4, d5, [x6], #-16
stp d5, d6, [x7], #504
stp d6, d7, [x8], #-512
stp d7, d8, [x9], #0
stp d8, d9, [x10], #8
stp d9, d10, [x11], #-8
stp d10, d11, [x12], #16
stp d11, d12, [x13], #-16
stp d12, d13, [x14], #504
stp d13, d14, [x15], #-512
stp d14, d15, [x16], #0
stp d15, d16, [x17], #8
stp d16, d17, [x18], #-8
stp d17, d18, [x19], #16
stp d18, d19, [x20], #-16
stp d19, d20, [x21], #504
stp d20, d21, [x22], #-512
stp d21, d22, [x23], #0
stp d22, d23, [x24], #8
stp d23, d24, [x25], #-8
stp d24, d25, [x26], #16
stp d25, d26, [x27], #-16
stp d26, d27, [x28], #504
stp d27, d28, [x29], #-512
stp d28, d29, [x30], #0
stp d29, d30, [sp], #8
stp d30, d31, [x0], #-8
stp d31, d0, [x1], #16
stp d8, d9, [sp], #0
stp d8, d9, [sp], #8
stp d8, d9, [sp], #-8
stp d8, d9, [sp], #16
stp d8, d9, [sp], #-16
stp d8, d9, [sp], #504
stp d8, d9, [sp], #-512
ldp d0, d1, [x2]
ldp d1, d2, [x3, #8]
ldp d2, d3, [x4, #-8]
ldp d3, d4, [x5, #16]
ldp d4, d5, [x6, #-16]
ldp d5, d6, [x7, #504]
ldp d6, d7, [x8, #-512]
ldp d7, d8, [x9]
ldp d8, d9, [x10, #8]
ldp d9, d10, [x11, #-8]
ldp d10, d11, [x12, #16]
ldp d11, d12, [x13, #-16]
ldp d12, d13, [x14, #504]
ldp d13, d14, [x15, #-512]
ldp d14, d15, [x16]
ldp d15, d16, [x17, #8]
ldp d16, d17, [x18, #-8]
ldp d17, d18, [x19, #16]
ldp d18, d19, [x20, #-16]
ldp d19, d20, [x21, #504]
ldp d20, d21, [x22, #-512]
ldp d21, d22, [x23]
ldp d22, d23, [x24, #8]
ldp d23, d24, [x25, #-8]
ldp d24, d25, [x26, #16]
ldp d25, d26, [x27, #-16]
ldp d26, d27, [x28, #504]
ldp d27, d28, [x29, #-512]
ldp d28, d29, [x30]
ldp d29, d30, [sp, #8]
ldp d30, d31, [x0, #-8]
ldp d31, d0, [x1, #16]
ldp d8, d9, [sp]
ldp d8, d9, [sp, #8]
ldp d8, d9, [sp, #-8]
ldp d8, d9, [sp, #16]
ldp d8, d9, [sp, #-16]
ldp d8, d9, [sp, #504]
ldp d8, d9, [sp, #-512]
ldp d0, d1, [x2, #0]!
ldp d1, d2, [x3, #8]!
ldp d2, d3, [x4, #-8]!
ldp d3, d4, [x5, #16]!
ldp d4, d5, [x6, #-16]!
ldp d5, d6, [x7, #504]!
ldp d6, d7, [x8, #-512]!
ldp d7, d8, [x9, #0]!
ldp d8, d9, [x10, #8]!
ldp d9, d10, [x11, #-8]!
ldp d10, d11, [x12, #16]!
ldp d11, d12, [x13, #-16]!
ldp d12, d13, [x14, #504]!
ldp d13, d14, [x15, #-512]!
ldp d14, d15, [x16, #0]!
ldp d15, d16, [x17, #8]!
ldp d16, d17, [x18, #-8]!
ldp d17, d18, [x19, #16]!
ldp d18, d19, [x20, #-16]!
ldp d19, d20, [x21, #504]!
ldp d20, d21, [x22, #-512]!
ldp d21, d22, [x23, #0]!
ldp d22, d23, [x24, #8]!
ldp d23, d24, [x25, #-8]!
ldp d24, d25, [x26, #16]!
ldp d25, d26, [x27, #-16]!
ldp d26, d27, [x28, #504]!
ldp d27, d28, [x29, #-512]!
ldp d28, d29, [x30, #0]!
ldp d29, d30, [sp, #8]!
ldp d30, d31, [x0, #-8]!
ldp d31, d0, [x1, #16]!
ldp d8, d9, [sp, #0]!
ldp d8, d9, [sp, #8]!
ldp d8, d9, [sp, #-8]!
ldp d8, d9, [sp, #16]!
ldp d8, d9, [sp, #-16]!
ldp d8, d9, [sp, #504]!
ldp d8, d9, [sp, #-512]!
ldp d0, d1, [x2], #0
ldp d1, d2, [x3], #8
ldp d2, d3, [x4], #-8
ldp d3, d4, [x5], #16
ldp d4, d5, [x6], #-16
ldp d5, d6, [x7], #504
ldp d6, d7, [x8], #-512
ldp d7, d8, [x9], #0
ldp d8, d9, [x10], #8
ldp d9, d10, [x11], #-8
ldp d10, d11, [x12], #16
ldp d11, d12, [x13], #-16
ldp d12, d13, [x14], #504
ldp d13, d14, [x15], #-512
ldp d14, d15, [x16], #0
ldp d15, d16, [x17], #8
ldp d16, d17, [x18], #-8
ldp d17, d18, [x19], #16
ldp d18, d19, [x20], #-16
ldp d19, d20, [x21], #504
ldp d20, d21, [x22], #-512
ldp d21, d22, [x23], #0
ldp d22, d23, [x24], #8
ldp d23, d24, [x25], #-8
ldp d24, d25, [x26], #16
ldp d25, d26, [x27], #-16
ldp d26, d27, [x28], #504
ldp d27, d28, [x29], #-512
ldp d28, d29, [x30], #0
ldp d29, d30, [sp], #8
ldp d30, d31, [x0], #-8
ldp d31, d0, [x1], #16
ldp d8, d9, [sp], #0
ldp d8, d9, [sp], #8
ldp d8, d9, [sp], #-8
ldp d8, d9, [sp], #16
ldp d8, d9, [sp], #-16
ldp d8, d9, [sp], #504
ldp d8, d9, [sp], #-512
mrs x0, fpcr
msr fpcr, x0
mrs x0, fpsr
msr fpsr, x0
mrs x1, fpcr
msr fpcr, x1
mrs x1, fpsr
msr fpsr, x1
mrs x2, fpcr
msr fpcr, x2
mrs x2, fpsr
msr fpsr, x2
mrs x3, fpcr
msr fpcr, x3
mrs x3, fpsr
msr fpsr, x3
mrs x4, fpcr
msr fpcr, x4
mrs x4, fpsr
msr fpsr, x4
mrs x5, fpcr
msr fpcr, x5
mrs x5, fpsr
msr fpsr, x5
mrs x6, fpcr
msr fpcr, x6
mrs x6, fpsr
msr fpsr, x6
mrs x7, fpcr
msr fpcr, x7
mrs x7, fpsr
msr fpsr, x7
mrs x8, fpcr
msr fpcr, x8
mrs x8, fpsr
msr fpsr, x8
mrs x9, fpcr
msr fpcr, x9
mrs x9, fpsr
msr fpsr, x9
mrs x10, fpcr
msr fpcr, x10
mrs x10, fpsr
msr fpsr, x10
mrs x11, fpcr
msr fpcr, x11
mrs x11, fpsr
msr fpsr, x11
mrs x12, fpcr
msr fpcr, x12
mrs x12, fpsr
msr fpsr, x12
mrs x13, fpcr
msr fpcr, x13
mrs x13, fpsr
msr fpsr, x13
mrs x14, fpcr
msr fpcr, x14
mrs x14, fpsr
msr fpsr, x14
mrs x15, fpcr
msr fpcr, x15
mrs x15, fpsr
msr fpsr, x15
mrs x16, fpcr
msr fpcr, x16
mrs x16, fpsr
msr fpsr, x16
mrs x17, fpcr
msr fpcr, x17
mrs x17, fpsr
msr fpsr, x17
mrs x18, fpcr
msr fpcr, x18
mrs x18, fpsr
msr fpsr, x18
mrs x19, fpcr
msr fpcr, x19
mrs x19, fpsr
msr fpsr, x19
mrs x20, fpcr
msr fpcr, x20
mrs x20, fpsr
msr fpsr, x20
mrs x21, fpcr
msr fpcr, x21
mrs x21, fpsr
msr fpsr, x21
mrs x22, fpcr
msr fpcr, x22
mrs x22, fpsr
msr fpsr, x22
mrs x23, fpcr
msr fpcr, x23
mrs x23, fpsr
msr fpsr, x23
mrs x24, fpcr
msr fpcr, x24
mrs x24, fpsr
msr fpsr, x24
mrs x25, fpcr
msr fpcr, x25
mrs x25, fpsr
msr fpsr, x25
mrs x26, fpcr
msr fpcr, x26
mrs x26, fpsr
msr fpsr, x26
mrs x27, fpcr
msr fpcr, x27
mrs x27, fpsr
msr fpsr, x27
mrs x28, fpcr
msr fpcr, x28
mrs x28, fpsr
msr fpsr, x28
mrs x29, fpcr
msr fpcr, x29
mrs x29, fpsr
msr fpsr, x29
mrs x30, fpcr
msr fpcr, x30
mrs x30, fpsr
msr fpsr, x30
mrs xzr, fpcr
msr fpcr, xzr
mrs xzr, fpsr
msr fpsr, xzr
movi v0.16b, #0
mov v0.d[1], x1
str q0, [x1]
movi v1.16b, #1
mov v1.d[1], x2
str q1, [x2, #16]
movi v2.16b, #90
mov v2.d[1], x3
str q2, [x3, #512]
movi v3.16b, #165
mov v3.d[1], x4
str q3, [x4, #65520]
movi v4.16b, #255
mov v4.d[1], x5
str q4, [x5]
movi v5.16b, #31
mov v5.d[1], x6
str q5, [x6, #16]
movi v6.16b, #32
mov v6.d[1], x7
str q6, [x7, #512]
movi v7.16b, #0
mov v7.d[1], x8
str q7, [x8, #65520]
movi v8.16b, #1
mov v8.d[1], x9
str q8, [x9]
movi v9.16b, #90
mov v9.d[1], x10
str q9, [x10, #16]
movi v10.16b, #165
mov v10.d[1], x11
str q10, [x11, #512]
movi v11.16b, #255
mov v11.d[1], x12
str q11, [x12, #65520]
movi v12.16b, #31
mov v12.d[1], x13
str q12, [x13]
movi v13.16b, #32
mov v13.d[1], x14
str q13, [x14, #16]
movi v14.16b, #0
mov v14.d[1], x15
str q14, [x15, #512]
movi v15.16b, #1
mov v15.d[1], x16
str q15, [x16, #65520]
movi v16.16b, #90
mov v16.d[1], x17
str q16, [x17]
movi v17.16b, #165
mov v17.d[1], x18
str q17, [x18, #16]
movi v18.16b, #255
mov v18.d[1], x19
str q18, [x19, #512]
movi v19.16b, #31
mov v19.d[1], x20
str q19, [x20, #65520]
movi v20.16b, #32
mov v20.d[1], x21
str q20, [x21]
movi v21.16b, #0
mov v21.d[1], x22
str q21, [x22, #16]
movi v22.16b, #1
mov v22.d[1], x23
str q22, [x23, #512]
movi v23.16b, #90
mov v23.d[1], x24
str q23, [x24, #65520]
movi v24.16b, #165
mov v24.d[1], x25
str q24, [x25]
movi v25.16b, #255
mov v25.d[1], x26
str q25, [x26, #16]
movi v26.16b, #31
mov v26.d[1], x27
str q26, [x27, #512]
movi v27.16b, #32
mov v27.d[1], x28
str q27, [x28, #65520]
movi v28.16b, #0
mov v28.d[1], x29
str q28, [x29]
movi v29.16b, #1
mov v29.d[1], x30
str q29, [x30, #16]
movi v30.16b, #90
mov v30.d[1], xzr
str q30, [sp, #512]
movi v31.16b, #165
mov v31.d[1], x0
str q31, [x0, #65520]
sha256h q0, q1, v7.4s
sha256h2 q0, q1, v7.4s
sha256su0 v0.4s, v1.4s
sha256su1 v0.4s, v1.4s, v7.4s
rev32 v0.16b, v1.16b
mov v0.16b, v1.16b
add v0.4s, v1.4s, v7.4s
sha256h q1, q2, v8.4s
sha256h2 q1, q2, v8.4s
sha256su0 v1.4s, v2.4s
sha256su1 v1.4s, v2.4s, v8.4s
rev32 v1.16b, v2.16b
mov v1.16b, v2.16b
add v1.4s, v2.4s, v8.4s
sha256h q2, q3, v9.4s
sha256h2 q2, q3, v9.4s
sha256su0 v2.4s, v3.4s
sha256su1 v2.4s, v3.4s, v9.4s
rev32 v2.16b, v3.16b
mov v2.16b, v3.16b
add v2.4s, v3.4s, v9.4s
sha256h q3, q4, v10.4s
sha256h2 q3, q4, v10.4s
sha256su0 v3.4s, v4.4s
sha256su1 v3.4s, v4.4s, v10.4s
rev32 v3.16b, v4.16b
mov v3.16b, v4.16b
add v3.4s, v4.4s, v10.4s
sha256h q4, q5, v11.4s
sha256h2 q4, q5, v11.4s
sha256su0 v4.4s, v5.4s
sha256su1 v4.4s, v5.4s, v11.4s
rev32 v4.16b, v5.16b
mov v4.16b, v5.16b
add v4.4s, v5.4s, v11.4s
sha256h q5, q6, v12.4s
sha256h2 q5, q6, v12.4s
sha256su0 v5.4s, v6.4s
sha256su1 v5.4s, v6.4s, v12.4s
rev32 v5.16b, v6.16b
mov v5.16b, v6.16b
add v5.4s, v6.4s, v12.4s
sha256h q6, q7, v13.4s
sha256h2 q6, q7, v13.4s
sha256su0 v6.4s, v7.4s
sha256su1 v6.4s, v7.4s, v13.4s
rev32 v6.16b, v7.16b
mov v6.16b, v7.16b
add v6.4s, v7.4s, v13.4s
sha256h q7, q8, v14.4s
sha256h2 q7, q8, v14.4s
sha256su0 v7.4s, v8.4s
sha256su1 v7.4s, v8.4s, v14.4s
rev32 v7.16b, v8.16b
mov v7.16b, v8.16b
add v7.4s, v8.4s, v14.4s
sha256h q8, q9, v15.4s
sha256h2 q8, q9, v15.4s
sha256su0 v8.4s, v9.4s
sha256su1 v8.4s, v9.4s, v15.4s
rev32 v8.16b, v9.16b
mov v8.16b, v9.16b
add v8.4s, v9.4s, v15.4s
sha256h q9, q10, v16.4s
sha256h2 q9, q10, v16.4s
sha256su0 v9.4s, v10.4s
sha256su1 v9.4s, v10.4s, v16.4s
rev32 v9.16b, v10.16b
mov v9.16b, v10.16b
add v9.4s, v10.4s, v16.4s
sha256h q10, q11, v17.4s
sha256h2 q10, q11, v17.4s
sha256su0 v10.4s, v11.4s
sha256su1 v10.4s, v11.4s, v17.4s
rev32 v10.16b, v11.16b
mov v10.16b, v11.16b
add v10.4s, v11.4s, v17.4s
sha256h q11, q12, v18.4s
sha256h2 q11, q12, v18.4s
sha256su0 v11.4s, v12.4s
sha256su1 v11.4s, v12.4s, v18.4s
rev32 v11.16b, v12.16b
mov v11.16b, v12.16b
add v11.4s, v12.4s, v18.4s
sha256h q12, q13, v19.4s
sha256h2 q12, q13, v19.4s
sha256su0 v12.4s, v13.4s
sha256su1 v12.4s, v13.4s, v19.4s
rev32 v12.16b, v13.16b
mov v12.16b, v13.16b
add v12.4s, v13.4s, v19.4s
sha256h q13, q14, v20.4s
sha256h2 q13, q14, v20.4s
sha256su0 v13.4s, v14.4s
sha256su1 v13.4s, v14.4s, v20.4s
rev32 v13.16b, v14.16b
mov v13.16b, v14.16b
add v13.4s, v14.4s, v20.4s
sha256h q14, q15, v21.4s
sha256h2 q14, q15, v21.4s
sha256su0 v14.4s, v15.4s
sha256su1 v14.4s, v15.4s, v21.4s
rev32 v14.16b, v15.16b
mov v14.16b, v15.16b
add v14.4s, v15.4s, v21.4s
sha256h q15, q16, v22.4s
sha256h2 q15, q16, v22.4s
sha256su0 v15.4s, v16.4s
sha256su1 v15.4s, v16.4s, v22.4s
rev32 v15.16b, v16.16b
mov v15.16b, v16.16b
add v15.4s, v16.4s, v22.4s
sha256h q16, q17, v23.4s
sha256h2 q16, q17, v23.4s
sha256su0 v16.4s, v17.4s
sha256su1 v16.4s, v17.4s, v23.4s
rev32 v16.16b, v17.16b
mov v16.16b, v17.16b
add v16.4s, v17.4s, v23.4s
sha256h q17, q18, v24.4s
sha256h2 q17, q18, v24.4s
sha256su0 v17.4s, v18.4s
sha256su1 v17.4s, v18.4s, v24.4s
rev32 v17.16b, v18.16b
mov v17.16b, v18.16b
add v17.4s, v18.4s, v24.4s
sha256h q18, q19, v25.4s
sha256h2 q18, q19, v25.4s
sha256su0 v18.4s, v19.4s
sha256su1 v18.4s, v19.4s, v25.4s
rev32 v18.16b, v19.16b
mov v18.16b, v19.16b
add v18.4s, v19.4s, v25.4s
sha256h q19, q20, v26.4s
sha256h2 q19, q20, v26.4s
sha256su0 v19.4s, v20.4s
sha256su1 v19.4s, v20.4s, v26.4s
rev32 v19.16b, v20.16b
mov v19.16b, v20.16b
add v19.4s, v20.4s, v26.4s
sha256h q20, q21, v27.4s
sha256h2 q20, q21, v27.4s
sha256su0 v20.4s, v21.4s
sha256su1 v20.4s, v21.4s, v27.4s
rev32 v20.16b, v21.16b
mov v20.16b, v21.16b
add v20.4s, v21.4s, v27.4s
sha256h q21, q22, v28.4s
sha256h2 q21, q22, v28.4s
sha256su0 v21.4s, v22.4s
sha256su1 v21.4s, v22.4s, v28.4s
rev32 v21.16b, v22.16b
mov v21.16b, v22.16b
add v21.4s, v22.4s, v28.4s
sha256h q22, q23, v29.4s
sha256h2 q22, q23, v29.4s
sha256su0 v22.4s, v23.4s
sha256su1 v22.4s, v23.4s, v29.4s
rev32 v22.16b, v23.16b
mov v22.16b, v23.16b
add v22.4s, v23.4s, v29.4s
sha256h q23, q24, v30.4s
sha256h2 q23, q24, v30.4s
sha256su0 v23.4s, v24.4s
sha256su1 v23.4s, v24.4s, v30.4s
rev32 v23.16b, v24.16b
mov v23.16b, v24.16b
add v23.4s, v24.4s, v30.4s
sha256h q24, q25, v31.4s
sha256h2 q24, q25, v31.4s
sha256su0 v24.4s, v25.4s
sha256su1 v24.4s, v25.4s, v31.4s
rev32 v24.16b, v25.16b
mov v24.16b, v25.16b
add v24.4s, v25.4s, v31.4s
sha256h q25, q26, v0.4s
sha256h2 q25, q26, v0.4s
sha256su0 v25.4s, v26.4s
sha256su1 v25.4s, v26.4s, v0.4s
rev32 v25.16b, v26.16b
mov v25.16b, v26.16b
add v25.4s, v26.4s, v0.4s
sha256h q26, q27, v1.4s
sha256h2 q26, q27, v1.4s
sha256su0 v26.4s, v27.4s
sha256su1 v26.4s, v27.4s, v1.4s
rev32 v26.16b, v27.16b
mov v26.16b, v27.16b
add v26.4s, v27.4s, v1.4s
sha256h q27, q28, v2.4s
sha256h2 q27, q28, v2.4s
sha256su0 v27.4s, v28.4s
sha256su1 v27.4s, v28.4s, v2.4s
rev32 v27.16b, v28.16b
mov v27.16b, v28.16b
add v27.4s, v28.4s, v2.4s
sha256h q28, q29, v3.4s
sha256h2 q28, q29, v3.4s
sha256su0 v28.4s, v29.4s
sha256su1 v28.4s, v29.4s, v3.4s
rev32 v28.16b, v29.16b
mov v28.16b, v29.16b
add v28.4s, v29.4s, v3.4s
sha256h q29, q30, v4.4s
sha256h2 q29, q30, v4.4s
sha256su0 v29.4s, v30.4s
sha256su1 v29.4s, v30.4s, v4.4s
rev32 v29.16b, v30.16b
mov v29.16b, v30.16b
add v29.4s, v30.4s, v4.4s
sha256h q30, q31, v5.4s
sha256h2 q30, q31, v5.4s
sha256su0 v30.4s, v31.4s
sha256su1 v30.4s, v31.4s, v5.4s
rev32 v30.16b, v31.16b
mov v30.16b, v31.16b
add v30.4s, v31.4s, v5.4s
sha256h q31, q0, v6.4s
sha256h2 q31, q0, v6.4s
sha256su0 v31.4s, v0.4s
sha256su1 v31.4s, v0.4s, v6.4s
rev32 v31.16b, v0.16b
mov v31.16b, v0.16b
add v31.4s, v0.4s, v6.4s
ld1 {v0.16b}, [x1]
ld1 {v0.16b}, [x1], #16
ld1 {v1.16b-v2.16b}, [x2]
ld1 {v1.16b-v2.16b}, [x2], #32
ld1 {v2.16b-v4.16b}, [x3]
ld1 {v2.16b-v4.16b}, [x3], #48
ld1 {v3.16b-v6.16b}, [x4]
ld1 {v3.16b-v6.16b}, [x4], #64
ld1 {v4.8h}, [x5]
ld1 {v4.8h}, [x5], #16
ld1 {v5.8h-v6.8h}, [x6]
ld1 {v5.8h-v6.8h}, [x6], #32
ld1 {v6.8h-v8.8h}, [x7]
ld1 {v6.8h-v8.8h}, [x7], #48
ld1 {v7.8h-v10.8h}, [x8]
ld1 {v7.8h-v10.8h}, [x8], #64
ld1 {v8.4s}, [x9]
ld1 {v8.4s}, [x9], #16
ld1 {v9.4s-v10.4s}, [x10]
ld1 {v9.4s-v10.4s}, [x10], #32
ld1 {v10.4s-v12.4s}, [x11]
ld1 {v10.4s-v12.4s}, [x11], #48
ld1 {v11.4s-v14.4s}, [x12]
ld1 {v11.4s-v14.4s}, [x12], #64
ld1 {v12.2d}, [x13]
ld1 {v12.2d}, [x13], #16
ld1 {v13.2d-v14.2d}, [x14]
ld1 {v13.2d-v14.2d}, [x14], #32
ld1 {v14.2d-v16.2d}, [x15]
ld1 {v14.2d-v16.2d}, [x15], #48
ld1 {v15.2d-v18.2d}, [x16]
ld1 {v15.2d-v18.2d}, [x16], #64
ld1 {v16.16b}, [x17]
ld1 {v16.16b}, [x17], #16
ld1 {v17.16b-v18.16b}, [x18]
ld1 {v17.16b-v18.16b}, [x18], #32
ld1 {v18.16b-v20.16b}, [x19]
ld1 {v18.16b-v20.16b}, [x19], #48
ld1 {v19.16b-v22.16b}, [x20]
ld1 {v19.16b-v22.16b}, [x20], #64
ld1 {v20.8h}, [x21]
ld1 {v20.8h}, [x21], #16
ld1 {v21.8h-v22.8h}, [x22]
ld1 {v21.8h-v22.8h}, [x22], #32
ld1 {v22.8h-v24.8h}, [x23]
ld1 {v22.8h-v24.8h}, [x23], #48
ld1 {v23.8h-v26.8h}, [x24]
ld1 {v23.8h-v26.8h}, [x24], #64
ld1 {v24.4s}, [x25]
ld1 {v24.4s}, [x25], #16
ld1 {v25.4s-v26.4s}, [x26]
ld1 {v25.4s-v26.4s}, [x26], #32
ld1 {v26.4s-v28.4s}, [x27]
ld1 {v26.4s-v28.4s}, [x27], #48
ld1 {v27.4s-v30.4s}, [x28]
ld1 {v27.4s-v30.4s}, [x28], #64
ld1 {v28.2d}, [x29]
ld1 {v28.2d}, [x29], #16
ld1 {v29.2d-v30.2d}, [x30]
ld1 {v29.2d-v30.2d}, [x30], #32
ld1 {v30.2d-v0.2d}, [sp]
ld1 {v30.2d-v0.2d}, [sp], #48
ld1 {v31.2d-v2.2d}, [x0]
ld1 {v31.2d-v2.2d}, [x0], #64
st1 {v0.16b}, [x1]
st1 {v0.16b}, [x1], #16
st1 {v1.16b-v2.16b}, [x2]
st1 {v1.16b-v2.16b}, [x2], #32
st1 {v2.16b-v4.16b}, [x3]
st1 {v2.16b-v4.16b}, [x3], #48
st1 {v3.16b-v6.16b}, [x4]
st1 {v3.16b-v6.16b}, [x4], #64
st1 {v4.8h}, [x5]
st1 {v4.8h}, [x5], #16
st1 {v5.8h-v6.8h}, [x6]
st1 {v5.8h-v6.8h}, [x6], #32
st1 {v6.8h-v8.8h}, [x7]
st1 {v6.8h-v8.8h}, [x7], #48
st1 {v7.8h-v10.8h}, [x8]
st1 {v7.8h-v10.8h}, [x8], #64
st1 {v8.4s}, [x9]
st1 {v8.4s}, [x9], #16
st1 {v9.4s-v10.4s}, [x10]
st1 {v9.4s-v10.4s}, [x10], #32
st1 {v10.4s-v12.4s}, [x11]
st1 {v10.4s-v12.4s}, [x11], #48
st1 {v11.4s-v14.4s}, [x12]
st1 {v11.4s-v14.4s}, [x12], #64
st1 {v12.2d}, [x13]
st1 {v12.2d}, [x13], #16
st1 {v13.2d-v14.2d}, [x14]
st1 {v13.2d-v14.2d}, [x14], #32
st1 {v14.2d-v16.2d}, [x15]
st1 {v14.2d-v16.2d}, [x15], #48
st1 {v15.2d-v18.2d}, [x16]
st1 {v15.2d-v18.2d}, [x16], #64
st1 {v16.16b}, [x17]
st1 {v16.16b}, [x17], #16
st1 {v17.16b-v18.16b}, [x18]
st1 {v17.16b-v18.16b}, [x18], #32
st1 {v18.16b-v20.16b}, [x19]
st1 {v18.16b-v20.16b}, [x19], #48
st1 {v19.16b-v22.16b}, [x20]
st1 {v19.16b-v22.16b}, [x20], #64
st1 {v20.8h}, [x21]
st1 {v20.8h}, [x21], #16
st1 {v21.8h-v22.8h}, [x22]
st1 {v21.8h-v22.8h}, [x22], #32
st1 {v22.8h-v24.8h}, [x23]
st1 {v22.8h-v24.8h}, [x23], #48
st1 {v23.8h-v26.8h}, [x24]
st1 {v23.8h-v26.8h}, [x24], #64
st1 {v24.4s}, [x25]
st1 {v24.4s}, [x25], #16
st1 {v25.4s-v26.4s}, [x26]
st1 {v25.4s-v26.4s}, [x26], #32
st1 {v26.4s-v28.4s}, [x27]
st1 {v26.4s-v28.4s}, [x27], #48
st1 {v27.4s-v30.4s}, [x28]
st1 {v27.4s-v30.4s}, [x28], #64
st1 {v28.2d}, [x29]
st1 {v28.2d}, [x29], #16
st1 {v29.2d-v30.2d}, [x30]
st1 {v29.2d-v30.2d}, [x30], #32
st1 {v30.2d-v0.2d}, [sp]
st1 {v30.2d-v0.2d}, [sp], #48
st1 {v31.2d-v2.2d}, [x0]
st1 {v31.2d-v2.2d}, [x0], #64
mrs x0, currentel
mrs x1, daif
msr daif, x1
mrs x7, spsel
msr spsel, x7
mrs x15, sp_el0
msr sp_el0, x15
mrs x16, elr_el1
msr elr_el1, x16
mrs x29, spsr_el1
msr spsr_el1, x29
mrs x30, esr_el1
msr esr_el1, x30
mrs xzr, far_el1
msr far_el1, xzr
mrs x0, sctlr_el1
msr sctlr_el1, x0
mrs x1, tcr_el1
msr tcr_el1, x1
mrs x7, ttbr0_el1
msr ttbr0_el1, x7
mrs x15, mair_el1
msr mair_el1, x15
mrs x16, vbar_el1
msr vbar_el1, x16
mrs x29, tpidr_el1
msr tpidr_el1, x29
mrs x30, midr_el1
mrs xzr, mpidr_el1
mrs x0, id_aa64pfr0_el1
mrs x1, id_aa64mmfr0_el1
mrs x7, ctr_el0
mrs x15, tpidr_el0
msr tpidr_el0, x15
mrs x16, cntvct_el0
mrs x29, hcr_el2
msr hcr_el2, x29
mrs x30, cptr_el2
msr cptr_el2, x30
mrs xzr, hstr_el2
msr hstr_el2, xzr
mrs x0, vbar_el2
msr vbar_el2, x0
mrs x1, spsr_el2
msr spsr_el2, x1
mrs x7, elr_el2
msr elr_el2, x7
mrs x15, vpidr_el2
msr vpidr_el2, x15
mrs x16, vmpidr_el2
msr vmpidr_el2, x16
mrs x29, cnthctl_el2
msr cnthctl_el2, x29
mrs x30, cntvoff_el2
msr cntvoff_el2, x30
mrs xzr, icc_sre_el2
msr icc_sre_el2, xzr
mrs x0, ich_hcr_el2
msr ich_hcr_el2, x0
msr daifset, #0
msr daifset, #1
msr daifset, #2
msr daifset, #4
msr daifset, #8
msr daifset, #15
msr daifclr, #0
msr daifclr, #1
msr daifclr, #2
msr daifclr, #4
msr daifclr, #8
msr daifclr, #15
msr spsel, #0
msr spsel, #1
tlbi vmalle1
ic iallu
dc ivac, x0
dc ivac, x1
dc ivac, x7
dc ivac, x15
dc ivac, x16
dc ivac, x29
dc ivac, x30
dc ivac, xzr
dsb sy
dmb sy
dsb st
dmb st
dsb ld
dmb ld
dsb ish
dmb ish
dsb ishst
dmb ishst
dsb ishld
dmb ishld
dsb nsh
dmb nsh
dsb nshst
dmb nshst
dsb nshld
dmb nshld
dsb osh
dmb osh
dsb oshst
dmb oshst
dsb oshld
dmb oshld
eret
wfi
wfe
hvc #0
smc #0
hvc #1
smc #1
hvc #4660
smc #4660
hvc #65535
smc #65535
rev x0, x0
rev w0, w0
rbit x0, x0
clz x0, x0
rev x0, x1
rev w0, w1
rbit x0, x1
clz x0, x1
rev x0, xzr
rev w0, wzr
rbit x0, xzr
clz x0, xzr
rev x1, x1
rev w1, w1
rbit x1, x1
clz x1, x1
rev x1, x2
rev w1, w2
rbit x1, x2
clz x1, x2
rev x1, x30
rev w1, w30
rbit x1, x30
clz x1, x30
rev x2, x2
rev w2, w2
rbit x2, x2
clz x2, x2
rev x2, x3
rev w2, w3
rbit x2, x3
clz x2, x3
rev x2, x29
rev w2, w29
rbit x2, x29
clz x2, x29
rev x3, x3
rev w3, w3
rbit x3, x3
clz x3, x3
rev x3, x4
rev w3, w4
rbit x3, x4
clz x3, x4
rev x3, x28
rev w3, w28
rbit x3, x28
clz x3, x28
rev x4, x4
rev w4, w4
rbit x4, x4
clz x4, x4
rev x4, x5
rev w4, w5
rbit x4, x5
clz x4, x5
rev x4, x27
rev w4, w27
rbit x4, x27
clz x4, x27
rev x5, x5
rev w5, w5
rbit x5, x5
clz x5, x5
rev x5, x6
rev w5, w6
rbit x5, x6
clz x5, x6
rev x5, x26
rev w5, w26
rbit x5, x26
clz x5, x26
rev x6, x6
rev w6, w6
rbit x6, x6
clz x6, x6
rev x6, x7
rev w6, w7
rbit x6, x7
clz x6, x7
rev x6, x25
rev w6, w25
rbit x6, x25
clz x6, x25
rev x7, x7
rev w7, w7
rbit x7, x7
clz x7, x7
rev x7, x8
rev w7, w8
rbit x7, x8
clz x7, x8
rev x7, x24
rev w7, w24
rbit x7, x24
clz x7, x24
rev x8, x8
rev w8, w8
rbit x8, x8
clz x8, x8
rev x8, x9
rev w8, w9
rbit x8, x9
clz x8, x9
rev x8, x23
rev w8, w23
rbit x8, x23
clz x8, x23
rev x9, x9
rev w9, w9
rbit x9, x9
clz x9, x9
rev x9, x10
rev w9, w10
rbit x9, x10
clz x9, x10
rev x9, x22
rev w9, w22
rbit x9, x22
clz x9, x22
rev x10, x10
rev w10, w10
rbit x10, x10
clz x10, x10
rev x10, x11
rev w10, w11
rbit x10, x11
clz x10, x11
rev x10, x21
rev w10, w21
rbit x10, x21
clz x10, x21
rev x11, x11
rev w11, w11
rbit x11, x11
clz x11, x11
rev x11, x12
rev w11, w12
rbit x11, x12
clz x11, x12
rev x11, x20
rev w11, w20
rbit x11, x20
clz x11, x20
rev x12, x12
rev w12, w12
rbit x12, x12
clz x12, x12
rev x12, x13
rev w12, w13
rbit x12, x13
clz x12, x13
rev x12, x19
rev w12, w19
rbit x12, x19
clz x12, x19
rev x13, x13
rev w13, w13
rbit x13, x13
clz x13, x13
rev x13, x14
rev w13, w14
rbit x13, x14
clz x13, x14
rev x13, x18
rev w13, w18
rbit x13, x18
clz x13, x18
rev x14, x14
rev w14, w14
rbit x14, x14
clz x14, x14
rev x14, x15
rev w14, w15
rbit x14, x15
clz x14, x15
rev x14, x17
rev w14, w17
rbit x14, x17
clz x14, x17
rev x15, x15
rev w15, w15
rbit x15, x15
clz x15, x15
rev x15, x16
rev w15, w16
rbit x15, x16
clz x15, x16
rev x16, x16
rev w16, w16
rbit x16, x16
clz x16, x16
rev x16, x17
rev w16, w17
rbit x16, x17
clz x16, x17
rev x16, x15
rev w16, w15
rbit x16, x15
clz x16, x15
rev x17, x17
rev w17, w17
rbit x17, x17
clz x17, x17
rev x17, x18
rev w17, w18
rbit x17, x18
clz x17, x18
rev x17, x14
rev w17, w14
rbit x17, x14
clz x17, x14
rev x18, x18
rev w18, w18
rbit x18, x18
clz x18, x18
rev x18, x19
rev w18, w19
rbit x18, x19
clz x18, x19
rev x18, x13
rev w18, w13
rbit x18, x13
clz x18, x13
rev x19, x19
rev w19, w19
rbit x19, x19
clz x19, x19
rev x19, x20
rev w19, w20
rbit x19, x20
clz x19, x20
rev x19, x12
rev w19, w12
rbit x19, x12
clz x19, x12
rev x20, x20
rev w20, w20
rbit x20, x20
clz x20, x20
rev x20, x21
rev w20, w21
rbit x20, x21
clz x20, x21
rev x20, x11
rev w20, w11
rbit x20, x11
clz x20, x11
rev x21, x21
rev w21, w21
rbit x21, x21
clz x21, x21
rev x21, x22
rev w21, w22
rbit x21, x22
clz x21, x22
rev x21, x10
rev w21, w10
rbit x21, x10
clz x21, x10
rev x22, x22
rev w22, w22
rbit x22, x22
clz x22, x22
rev x22, x23
rev w22, w23
rbit x22, x23
clz x22, x23
rev x22, x9
rev w22, w9
rbit x22, x9
clz x22, x9
rev x23, x23
rev w23, w23
rbit x23, x23
clz x23, x23
rev x23, x24
rev w23, w24
rbit x23, x24
clz x23, x24
rev x23, x8
rev w23, w8
rbit x23, x8
clz x23, x8
rev x24, x24
rev w24, w24
rbit x24, x24
clz x24, x24
rev x24, x25
rev w24, w25
rbit x24, x25
clz x24, x25
rev x24, x7
rev w24, w7
rbit x24, x7
clz x24, x7
rev x25, x25
rev w25, w25
rbit x25, x25
clz x25, x25
rev x25, x26
rev w25, w26
rbit x25, x26
clz x25, x26
rev x25, x6
rev w25, w6
rbit x25, x6
clz x25, x6
rev x26, x26
rev w26, w26
rbit x26, x26
clz x26, x26
rev x26, x27
rev w26, w27
rbit x26, x27
clz x26, x27
rev x26, x5
rev w26, w5
rbit x26, x5
clz x26, x5
rev x27, x27
rev w27, w27
rbit x27, x27
clz x27, x27
rev x27, x28
rev w27, w28
rbit x27, x28
clz x27, x28
rev x27, x4
rev w27, w4
rbit x27, x4
clz x27, x4
rev x28, x28
rev w28, w28
rbit x28, x28
clz x28, x28
rev x28, x29
rev w28, w29
rbit x28, x29
clz x28, x29
rev x28, x3
rev w28, w3
rbit x28, x3
clz x28, x3
rev x29, x29
rev w29, w29
rbit x29, x29
clz x29, x29
rev x29, x30
rev w29, w30
rbit x29, x30
clz x29, x30
rev x29, x2
rev w29, w2
rbit x29, x2
clz x29, x2
rev x30, x30
rev w30, w30
rbit x30, x30
clz x30, x30
rev x30, xzr
rev w30, wzr
rbit x30, xzr
clz x30, xzr
rev x30, x1
rev w30, w1
rbit x30, x1
clz x30, x1
rev xzr, xzr
rev wzr, wzr
rbit xzr, xzr
clz xzr, xzr
rev xzr, x0
rev wzr, w0
rbit xzr, x0
clz xzr, x0
tbz w0, #0, #0
tbnz w0, #0, #0
ldr x0, #0
cbz w0, #0
cbnz w0, #0
tbz w1, #1, #4
tbnz w1, #1, #4
ldr x1, #4
cbz w1, #4
cbnz w1, #4
tbz w2, #5, #-4
tbnz w2, #5, #-4
ldr x2, #-4
cbz w2, #-4
cbnz w2, #-4
tbz w3, #31, #32764
tbnz w3, #31, #32764
ldr x3, #1048572
cbz w3, #1048572
cbnz w3, #1048572
tbz x4, #32, #-32768
tbnz x4, #32, #-32768
ldr x4, #-1048576
cbz w4, #-1048576
cbnz w4, #-1048576
tbz x5, #63, #0
tbnz x5, #63, #0
ldr x5, #0
cbz w5, #0
cbnz w5, #0
tbz w6, #0, #4
tbnz w6, #0, #4
ldr x6, #4
cbz w6, #4
cbnz w6, #4
tbz w7, #1, #-4
tbnz w7, #1, #-4
ldr x7, #-4
cbz w7, #-4
cbnz w7, #-4
tbz w8, #5, #32764
tbnz w8, #5, #32764
ldr x8, #1048572
cbz w8, #1048572
cbnz w8, #1048572
tbz w9, #31, #-32768
tbnz w9, #31, #-32768
ldr x9, #-1048576
cbz w9, #-1048576
cbnz w9, #-1048576
tbz x10, #32, #0
tbnz x10, #32, #0
ldr x10, #0
cbz w10, #0
cbnz w10, #0
tbz x11, #63, #4
tbnz x11, #63, #4
ldr x11, #4
cbz w11, #4
cbnz w11, #4
tbz w12, #0, #-4
tbnz w12, #0, #-4
ldr x12, #-4
cbz w12, #-4
cbnz w12, #-4
tbz w13, #1, #32764
tbnz w13, #1, #32764
ldr x13, #1048572
cbz w13, #1048572
cbnz w13, #1048572
tbz w14, #5, #-32768
tbnz w14, #5, #-32768
ldr x14, #-1048576
cbz w14, #-1048576
cbnz w14, #-1048576
tbz w15, #31, #0
tbnz w15, #31, #0
ldr x15, #0
cbz w15, #0
cbnz w15, #0
tbz x16, #32, #4
tbnz x16, #32, #4
ldr x16, #4
cbz w16, #4
cbnz w16, #4
tbz x17, #63, #-4
tbnz x17, #63, #-4
ldr x17, #-4
cbz w17, #-4
cbnz w17, #-4
tbz w18, #0, #32764
tbnz w18, #0, #32764
ldr x18, #1048572
cbz w18, #1048572
cbnz w18, #1048572
tbz w19, #1, #-32768
tbnz w19, #1, #-32768
ldr x19, #-1048576
cbz w19, #-1048576
cbnz w19, #-1048576
tbz w20, #5, #0
tbnz w20, #5, #0
ldr x20, #0
cbz w20, #0
cbnz w20, #0
tbz w21, #31, #4
tbnz w21, #31, #4
ldr x21, #4
cbz w21, #4
cbnz w21, #4
tbz x22, #32, #-4
tbnz x22, #32, #-4
ldr x22, #-4
cbz w22, #-4
cbnz w22, #-4
tbz x23, #63, #32764
tbnz x23, #63, #32764
ldr x23, #1048572
cbz w23, #1048572
cbnz w23, #1048572
tbz w24, #0, #-32768
tbnz w24, #0, #-32768
ldr x24, #-1048576
cbz w24, #-1048576
cbnz w24, #-1048576
tbz w25, #1, #0
tbnz w25, #1, #0
ldr x25, #0
cbz w25, #0
cbnz w25, #0
tbz w26, #5, #4
tbnz w26, #5, #4
ldr x26, #4
cbz w26, #4
cbnz w26, #4
tbz w27, #31, #-4
tbnz w27, #31, #-4
ldr x27, #-4
cbz w27, #-4
cbnz w27, #-4
tbz x28, #32, #32764
tbnz x28, #32, #32764
ldr x28, #1048572
cbz w28, #1048572
cbnz w28, #1048572
tbz x29, #63, #-32768
tbnz x29, #63, #-32768
ldr x29, #-1048576
cbz w29, #-1048576
cbnz w29, #-1048576
tbz w30, #0, #0
tbnz w30, #0, #0
ldr x30, #0
cbz w30, #0
cbnz w30, #0
tbz wzr, #1, #4
tbnz wzr, #1, #4
ldr xzr, #4
cbz wzr, #4
cbnz wzr, #4
subs x0, x1, #0
add w0, w1, #0
cmp w1, #0
cmp w1, w2
subs x1, sp, #1, lsl #12
add w1, wsp, #1, lsl #12
cmp wsp, #1
cmp wzr, w0
subs x7, x8, #16
add w7, w8, #16
cmp w8, #16
cmp w8, w9
subs x15, x16, #4095, lsl #12
add w15, w16, #4095, lsl #12
cmp w16, #4095
cmp w16, w17
subs x16, x15, #0
add w16, w15, #0
cmp w15, #0
cmp w15, w14
subs x29, x30, #1, lsl #12
add w29, w30, #1, lsl #12
cmp w30, #1
cmp w30, wzr
subs x30, x29, #16
add w30, w29, #16
cmp w29, #16
cmp w29, w28
subs xzr, x0, #4095, lsl #12
add wsp, w0, #4095, lsl #12
cmp w0, #4095
cmp w0, w30
movz w0, #0
movk w0, #0
movz w1, #1, lsl #16
movk w1, #1, lsl #16
movz w2, #4660
movk w2, #4660
movz w3, #32768, lsl #16
movk w3, #32768, lsl #16
movz w4, #65535
movk w4, #65535
movz w5, #0, lsl #16
movk w5, #0, lsl #16
movz w6, #1
movk w6, #1
movz w7, #4660, lsl #16
movk w7, #4660, lsl #16
movz w8, #32768
movk w8, #32768
movz w9, #65535, lsl #16
movk w9, #65535, lsl #16
movz w10, #0
movk w10, #0
movz w11, #1, lsl #16
movk w11, #1, lsl #16
movz w12, #4660
movk w12, #4660
movz w13, #32768, lsl #16
movk w13, #32768, lsl #16
movz w14, #65535
movk w14, #65535
movz w15, #0, lsl #16
movk w15, #0, lsl #16
movz w16, #1
movk w16, #1
movz w17, #4660, lsl #16
movk w17, #4660, lsl #16
movz w18, #32768
movk w18, #32768
movz w19, #65535, lsl #16
movk w19, #65535, lsl #16
movz w20, #0
movk w20, #0
movz w21, #1, lsl #16
movk w21, #1, lsl #16
movz w22, #4660
movk w22, #4660
movz w23, #32768, lsl #16
movk w23, #32768, lsl #16
movz w24, #65535
movk w24, #65535
movz w25, #0, lsl #16
movk w25, #0, lsl #16
movz w26, #1
movk w26, #1
movz w27, #4660, lsl #16
movk w27, #4660, lsl #16
movz w28, #32768
movk w28, #32768
movz w29, #65535, lsl #16
movk w29, #65535, lsl #16
movz w30, #0
movk w30, #0
movz wzr, #1, lsl #16
movk wzr, #1, lsl #16
ldrb w0, [x1], #0
strb w0, [x1, #0]!
stxr w2, x0, [x1]
ldrb w1, [sp], #1
strb w1, [sp, #1]!
stxr w0, x1, [sp]
ldrb w7, [x8], #-1
strb w7, [x8, #-1]!
stxr w9, x7, [x8]
ldrb w15, [x16], #255
strb w15, [x16, #255]!
stxr w17, x15, [x16]
ldrb w16, [x15], #-256
strb w16, [x15, #-256]!
stxr w14, x16, [x15]
ldrb w29, [x30], #0
strb w29, [x30, #0]!
stxr wzr, x29, [x30]
ldrb w30, [x29], #1
strb w30, [x29, #1]!
stxr w28, x30, [x29]
ldrb wzr, [x0], #-1
strb wzr, [x0, #-1]!
stxr w30, xzr, [x0]
add w0, w1, w2
add w1, wzr, w0
add w7, w8, w9
add w15, w16, w17
add w16, w15, w14
add w29, w30, wzr
add w30, w29, w28
add wzr, w0, w30
sub w0, w1, w2
sub w1, wzr, w0
sub w7, w8, w9
sub w15, w16, w17
sub w16, w15, w14
sub w29, w30, wzr
sub w30, w29, w28
sub wzr, w0, w30
mul w0, w1, w2
mul w1, wzr, w0
mul w7, w8, w9
mul w15, w16, w17
mul w16, w15, w14
mul w29, w30, wzr
mul w30, w29, w28
mul wzr, w0, w30
and w0, w1, w2
and w1, wzr, w0
and w7, w8, w9
and w15, w16, w17
and w16, w15, w14
and w29, w30, wzr
and w30, w29, w28
and wzr, w0, w30
orr w0, w1, w2
orr w1, wzr, w0
orr w7, w8, w9
orr w15, w16, w17
orr w16, w15, w14
orr w29, w30, wzr
orr w30, w29, w28
orr wzr, w0, w30
eor w0, w1, w2
eor w1, wzr, w0
eor w7, w8, w9
eor w15, w16, w17
eor w16, w15, w14
eor w29, w30, wzr
eor w30, w29, w28
eor wzr, w0, w30
sub w0, w1, #0
sub w1, wsp, #1, lsl #12
sub w7, w8, #16
sub w15, w16, #4095, lsl #12
sub w16, w15, #0
sub w29, w30, #1, lsl #12
sub w30, w29, #16
sub wsp, w0, #4095, lsl #12
lsl w0, w3, #0
lsl w7, w8, #1
lsl w14, w13, #2
lsl w21, w18, #3
lsl w28, w23, #4
lsl w3, w28, #5
lsl w10, w1, #6
lsl w17, w6, #7
lsl w24, w11, #8
lsl wzr, w16, #9
lsl w6, w21, #10
lsl w13, w26, #11
lsl w20, wzr, #12
lsl w27, w4, #13
lsl w2, w9, #14
lsl w9, w14, #15
lsl w16, w19, #16
lsl w23, w24, #17
lsl w30, w29, #18
lsl w5, w2, #19
lsl w12, w7, #20
lsl w19, w12, #21
lsl w26, w17, #22
lsl w1, w22, #23
lsl w8, w27, #24
lsl w15, w0, #25
lsl w22, w5, #26
lsl w29, w10, #27
lsl w4, w15, #28
lsl w11, w20, #29
lsl w18, w25, #30
lsl w25, w30, #31
and w0, w3, #0x55555555
orr w0, w3, #0x55555555
eor w0, w3, #0x55555555
and w7, w8, #0x33333333
orr w7, w8, #0x33333333
eor w7, w8, #0x33333333
and w14, w13, #0xf0f0f0f
orr w14, w13, #0xf0f0f0f
eor w14, w13, #0xf0f0f0f
and w21, w18, #0xff00ff
orr w21, w18, #0xff00ff
eor w21, w18, #0xff00ff
and w28, w23, #0xffff
orr w28, w23, #0xffff
eor w28, w23, #0xffff
and w3, w28, #0xff
orr w3, w28, #0xff
eor w3, w28, #0xff
and w10, w1, #0x1
orr w10, w1, #0x1
eor w10, w1, #0x1
and w17, w6, #0x7fffffff
orr w17, w6, #0x7fffffff
eor w17, w6, #0x7fffffff
and w24, w11, #0x80000000
orr w24, w11, #0x80000000
eor w24, w11, #0x80000000
and wsp, w16, #0xfffffffe
orr wsp, w16, #0xfffffffe
eor wsp, w16, #0xfffffffe
and w6, w21, #0xff00ff00
orr w6, w21, #0xff00ff00
eor w6, w21, #0xff00ff00
and w13, w26, #0xf000000f
orr w13, w26, #0xf000000f
eor w13, w26, #0xf000000f
and w20, wzr, #0x3ffffffc
orr w20, wzr, #0x3ffffffc
eor w20, wzr, #0x3ffffffc
and w27, w4, #0xffff
orr w27, w4, #0xffff
eor w27, w4, #0xffff
dup v0.2d, x1
cmeq v0.16b, v1.16b, v7.16b
and v0.16b, v1.16b, v7.16b
addp v0.16b, v1.16b, v7.16b
fmov x1, d0
dup v1.2d, x2
cmeq v1.16b, v2.16b, v8.16b
and v1.16b, v2.16b, v8.16b
addp v1.16b, v2.16b, v8.16b
fmov x2, d1
dup v2.2d, x3
cmeq v2.16b, v3.16b, v9.16b
and v2.16b, v3.16b, v9.16b
addp v2.16b, v3.16b, v9.16b
fmov x3, d2
dup v3.2d, x4
cmeq v3.16b, v4.16b, v10.16b
and v3.16b, v4.16b, v10.16b
addp v3.16b, v4.16b, v10.16b
fmov x4, d3
dup v4.2d, x5
cmeq v4.16b, v5.16b, v11.16b
and v4.16b, v5.16b, v11.16b
addp v4.16b, v5.16b, v11.16b
fmov x5, d4
dup v5.2d, x6
cmeq v5.16b, v6.16b, v12.16b
and v5.16b, v6.16b, v12.16b
addp v5.16b, v6.16b, v12.16b
fmov x6, d5
dup v6.2d, x7
cmeq v6.16b, v7.16b, v13.16b
and v6.16b, v7.16b, v13.16b
addp v6.16b, v7.16b, v13.16b
fmov x7, d6
dup v7.2d, x8
cmeq v7.16b, v8.16b, v14.16b
and v7.16b, v8.16b, v14.16b
addp v7.16b, v8.16b, v14.16b
fmov x8, d7
dup v8.2d, x9
cmeq v8.16b, v9.16b, v15.16b
and v8.16b, v9.16b, v15.16b
addp v8.16b, v9.16b, v15.16b
fmov x9, d8
dup v9.2d, x10
cmeq v9.16b, v10.16b, v16.16b
and v9.16b, v10.16b, v16.16b
addp v9.16b, v10.16b, v16.16b
fmov x10, d9
dup v10.2d, x11
cmeq v10.16b, v11.16b, v17.16b
and v10.16b, v11.16b, v17.16b
addp v10.16b, v11.16b, v17.16b
fmov x11, d10
dup v11.2d, x12
cmeq v11.16b, v12.16b, v18.16b
and v11.16b, v12.16b, v18.16b
addp v11.16b, v12.16b, v18.16b
fmov x12, d11
dup v12.2d, x13
cmeq v12.16b, v13.16b, v19.16b
and v12.16b, v13.16b, v19.16b
addp v12.16b, v13.16b, v19.16b
fmov x13, d12
dup v13.2d, x14
cmeq v13.16b, v14.16b, v20.16b
and v13.16b, v14.16b, v20.16b
addp v13.16b, v14.16b, v20.16b
fmov x14, d13
dup v14.2d, x15
cmeq v14.16b, v15.16b, v21.16b
and v14.16b, v15.16b, v21.16b
addp v14.16b, v15.16b, v21.16b
fmov x15, d14
dup v15.2d, x16
cmeq v15.16b, v16.16b, v22.16b
and v15.16b, v16.16b, v22.16b
addp v15.16b, v16.16b, v22.16b
fmov x16, d15
dup v16.2d, x17
cmeq v16.16b, v17.16b, v23.16b
and v16.16b, v17.16b, v23.16b
addp v16.16b, v17.16b, v23.16b
fmov x17, d16
dup v17.2d, x18
cmeq v17.16b, v18.16b, v24.16b
and v17.16b, v18.16b, v24.16b
addp v17.16b, v18.16b, v24.16b
fmov x18, d17
dup v18.2d, x19
cmeq v18.16b, v19.16b, v25.16b
and v18.16b, v19.16b, v25.16b
addp v18.16b, v19.16b, v25.16b
fmov x19, d18
dup v19.2d, x20
cmeq v19.16b, v20.16b, v26.16b
and v19.16b, v20.16b, v26.16b
addp v19.16b, v20.16b, v26.16b
fmov x20, d19
dup v20.2d, x21
cmeq v20.16b, v21.16b, v27.16b
and v20.16b, v21.16b, v27.16b
addp v20.16b, v21.16b, v27.16b
fmov x21, d20
dup v21.2d, x22
cmeq v21.16b, v22.16b, v28.16b
and v21.16b, v22.16b, v28.16b
addp v21.16b, v22.16b, v28.16b
fmov x22, d21
dup v22.2d, x23
cmeq v22.16b, v23.16b, v29.16b
and v22.16b, v23.16b, v29.16b
addp v22.16b, v23.16b, v29.16b
fmov x23, d22
dup v23.2d, x24
cmeq v23.16b, v24.16b, v30.16b
and v23.16b, v24.16b, v30.16b
addp v23.16b, v24.16b, v30.16b
fmov x24, d23
dup v24.2d, x25
cmeq v24.16b, v25.16b, v31.16b
and v24.16b, v25.16b, v31.16b
addp v24.16b, v25.16b, v31.16b
fmov x25, d24
dup v25.2d, x26
cmeq v25.16b, v26.16b, v0.16b
and v25.16b, v26.16b, v0.16b
addp v25.16b, v26.16b, v0.16b
fmov x26, d25
dup v26.2d, x27
cmeq v26.16b, v27.16b, v1.16b
and v26.16b, v27.16b, v1.16b
addp v26.16b, v27.16b, v1.16b
fmov x27, d26
dup v27.2d, x28
cmeq v27.16b, v28.16b, v2.16b
and v27.16b, v28.16b, v2.16b
addp v27.16b, v28.16b, v2.16b
fmov x28, d27
dup v28.2d, x29
cmeq v28.16b, v29.16b, v3.16b
and v28.16b, v29.16b, v3.16b
addp v28.16b, v29.16b, v3.16b
fmov x29, d28
dup v29.2d, x30
cmeq v29.16b, v30.16b, v4.16b
and v29.16b, v30.16b, v4.16b
addp v29.16b, v30.16b, v4.16b
fmov x30, d29
dup v30.2d, xzr
cmeq v30.16b, v31.16b, v5.16b
and v30.16b, v31.16b, v5.16b
addp v30.16b, v31.16b, v5.16b
fmov xzr, d30
dup v31.2d, x0
cmeq v31.16b, v0.16b, v6.16b
and v31.16b, v0.16b, v6.16b
addp v31.16b, v0.16b, v6.16b
fmov x0, d31
movz x9, #0
movz x9, #1
movn x9, #0
movz x9, #4660
movz x9, #65535
movz x9, #1, lsl #16
movz x9, #22136
movk x9, #4660, lsl #16
movn x9, #1
movn x9, #65535
movn x9, #1, lsl #16
movz x9, #65535
movk x9, #65535, lsl #32
movz x9, #57072
movk x9, #39612, lsl #16
movk x9, #22136, lsl #32
movk x9, #4660, lsl #48
movz x9, #8463
movk x9, #25923, lsl #16
movk x9, #43399, lsl #32
movk x9, #60875, lsl #48
movn x9, #32768, lsl #48
movz x9, #32768, lsl #48
