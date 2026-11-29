# The `== fixups` listing of compiler/x86_64/tests, in GNU as Intel
# syntax: one instruction per line, in the order the program prints them.
# fixups.hex holds the bytes that GNU as gives for each line:
#   as -o fixups.o fixups.s
#   objdump -d -M intel --insn-width=16 fixups.o
# tests/compiler_x86_64.rs checks the program against both files, and
# makes fixups.hex again from this file when `as` is on PATH.
.intel_syntax noprefix
.text
.Ltop: nop
{disp32} jmp .Lahead
{disp32} je .Lahead
call .Lcallee
lea rax, [rip + .Ldata]
.Lback: nop
{disp32} jmp .Ltop
{disp32} jne .Lback
call .Ltop
lea r15, [rip + .Lback]
.Lself: {disp32} jmp .Lself
{disp32} jo .Lahead
{disp32} jo .Lback
lea rax, [rip + .Lcallee]
{disp32} jno .Lahead
{disp32} jno .Lback
lea rcx, [rip + .Lcallee]
{disp32} jb .Lahead
{disp32} jb .Lback
lea rdx, [rip + .Lcallee]
{disp32} jae .Lahead
{disp32} jae .Lback
lea rbx, [rip + .Lcallee]
{disp32} je .Lahead
{disp32} je .Lback
lea rsp, [rip + .Lcallee]
{disp32} jne .Lahead
{disp32} jne .Lback
lea rbp, [rip + .Lcallee]
{disp32} jbe .Lahead
{disp32} jbe .Lback
lea rsi, [rip + .Lcallee]
{disp32} ja .Lahead
{disp32} ja .Lback
lea rdi, [rip + .Lcallee]
{disp32} js .Lahead
{disp32} js .Lback
lea r8, [rip + .Lcallee]
{disp32} jns .Lahead
{disp32} jns .Lback
lea r9, [rip + .Lcallee]
{disp32} jp .Lahead
{disp32} jp .Lback
lea r10, [rip + .Lcallee]
{disp32} jnp .Lahead
{disp32} jnp .Lback
lea r11, [rip + .Lcallee]
{disp32} jl .Lahead
{disp32} jl .Lback
lea r12, [rip + .Lcallee]
{disp32} jge .Lahead
{disp32} jge .Lback
lea r13, [rip + .Lcallee]
{disp32} jle .Lahead
{disp32} jle .Lback
lea r14, [rip + .Lcallee]
{disp32} jg .Lahead
{disp32} jg .Lback
lea r15, [rip + .Lcallee]
.Lahead: nop
{disp32} jmp .Lahead
.Lcallee: call .Lcallee
ret
.Ldata: nop
