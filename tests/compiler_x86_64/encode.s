# The `== encode` listing of compiler/x86_64/tests, in GNU as Intel
# syntax: one instruction per line, in the order the program prints them.
# encode.hex holds the bytes that GNU as gives for each line:
#   as -o encode.o encode.s
#   objdump -d -M intel --insn-width=16 encode.o
# tests/compiler_x86_64.rs checks the program against both files, and
# makes encode.hex again from this file when `as` is on PATH.
.intel_syntax noprefix
.text
mov rax, rax
mov rax, rcx
mov rax, r15
mov rcx, rcx
mov rcx, rdx
mov rcx, r14
mov rdx, rdx
mov rdx, rbx
mov rdx, r13
mov rbx, rbx
mov rbx, rsp
mov rbx, r12
mov rsp, rsp
mov rsp, rbp
mov rsp, r11
mov rbp, rbp
mov rbp, rsi
mov rbp, r10
mov rsi, rsi
mov rsi, rdi
mov rsi, r9
mov rdi, rdi
mov rdi, r8
mov r8, r8
mov r8, r9
mov r8, rdi
mov r9, r9
mov r9, r10
mov r9, rsi
mov r10, r10
mov r10, r11
mov r10, rbp
mov r11, r11
mov r11, r12
mov r11, rsp
mov r12, r12
mov r12, r13
mov r12, rbx
mov r13, r13
mov r13, r14
mov r13, rdx
mov r14, r14
mov r14, r15
mov r14, rcx
mov r15, r15
mov r15, rax
add rax, rax
add rax, rcx
add rax, r15
add rcx, rcx
add rcx, rdx
add rcx, r14
add rdx, rdx
add rdx, rbx
add rdx, r13
add rbx, rbx
add rbx, rsp
add rbx, r12
add rsp, rsp
add rsp, rbp
add rsp, r11
add rbp, rbp
add rbp, rsi
add rbp, r10
add rsi, rsi
add rsi, rdi
add rsi, r9
add rdi, rdi
add rdi, r8
add r8, r8
add r8, r9
add r8, rdi
add r9, r9
add r9, r10
add r9, rsi
add r10, r10
add r10, r11
add r10, rbp
add r11, r11
add r11, r12
add r11, rsp
add r12, r12
add r12, r13
add r12, rbx
add r13, r13
add r13, r14
add r13, rdx
add r14, r14
add r14, r15
add r14, rcx
add r15, r15
add r15, rax
or rax, rax
or rax, rcx
or rax, r15
or rcx, rcx
or rcx, rdx
or rcx, r14
or rdx, rdx
or rdx, rbx
or rdx, r13
or rbx, rbx
or rbx, rsp
or rbx, r12
or rsp, rsp
or rsp, rbp
or rsp, r11
or rbp, rbp
or rbp, rsi
or rbp, r10
or rsi, rsi
or rsi, rdi
or rsi, r9
or rdi, rdi
or rdi, r8
or r8, r8
or r8, r9
or r8, rdi
or r9, r9
or r9, r10
or r9, rsi
or r10, r10
or r10, r11
or r10, rbp
or r11, r11
or r11, r12
or r11, rsp
or r12, r12
or r12, r13
or r12, rbx
or r13, r13
or r13, r14
or r13, rdx
or r14, r14
or r14, r15
or r14, rcx
or r15, r15
or r15, rax
adc rax, rax
adc rax, rcx
adc rax, r15
adc rcx, rcx
adc rcx, rdx
adc rcx, r14
adc rdx, rdx
adc rdx, rbx
adc rdx, r13
adc rbx, rbx
adc rbx, rsp
adc rbx, r12
adc rsp, rsp
adc rsp, rbp
adc rsp, r11
adc rbp, rbp
adc rbp, rsi
adc rbp, r10
adc rsi, rsi
adc rsi, rdi
adc rsi, r9
adc rdi, rdi
adc rdi, r8
adc r8, r8
adc r8, r9
adc r8, rdi
adc r9, r9
adc r9, r10
adc r9, rsi
adc r10, r10
adc r10, r11
adc r10, rbp
adc r11, r11
adc r11, r12
adc r11, rsp
adc r12, r12
adc r12, r13
adc r12, rbx
adc r13, r13
adc r13, r14
adc r13, rdx
adc r14, r14
adc r14, r15
adc r14, rcx
adc r15, r15
adc r15, rax
sbb rax, rax
sbb rax, rcx
sbb rax, r15
sbb rcx, rcx
sbb rcx, rdx
sbb rcx, r14
sbb rdx, rdx
sbb rdx, rbx
sbb rdx, r13
sbb rbx, rbx
sbb rbx, rsp
sbb rbx, r12
sbb rsp, rsp
sbb rsp, rbp
sbb rsp, r11
sbb rbp, rbp
sbb rbp, rsi
sbb rbp, r10
sbb rsi, rsi
sbb rsi, rdi
sbb rsi, r9
sbb rdi, rdi
sbb rdi, r8
sbb r8, r8
sbb r8, r9
sbb r8, rdi
sbb r9, r9
sbb r9, r10
sbb r9, rsi
sbb r10, r10
sbb r10, r11
sbb r10, rbp
sbb r11, r11
sbb r11, r12
sbb r11, rsp
sbb r12, r12
sbb r12, r13
sbb r12, rbx
sbb r13, r13
sbb r13, r14
sbb r13, rdx
sbb r14, r14
sbb r14, r15
sbb r14, rcx
sbb r15, r15
sbb r15, rax
and rax, rax
and rax, rcx
and rax, r15
and rcx, rcx
and rcx, rdx
and rcx, r14
and rdx, rdx
and rdx, rbx
and rdx, r13
and rbx, rbx
and rbx, rsp
and rbx, r12
and rsp, rsp
and rsp, rbp
and rsp, r11
and rbp, rbp
and rbp, rsi
and rbp, r10
and rsi, rsi
and rsi, rdi
and rsi, r9
and rdi, rdi
and rdi, r8
and r8, r8
and r8, r9
and r8, rdi
and r9, r9
and r9, r10
and r9, rsi
and r10, r10
and r10, r11
and r10, rbp
and r11, r11
and r11, r12
and r11, rsp
and r12, r12
and r12, r13
and r12, rbx
and r13, r13
and r13, r14
and r13, rdx
and r14, r14
and r14, r15
and r14, rcx
and r15, r15
and r15, rax
sub rax, rax
sub rax, rcx
sub rax, r15
sub rcx, rcx
sub rcx, rdx
sub rcx, r14
sub rdx, rdx
sub rdx, rbx
sub rdx, r13
sub rbx, rbx
sub rbx, rsp
sub rbx, r12
sub rsp, rsp
sub rsp, rbp
sub rsp, r11
sub rbp, rbp
sub rbp, rsi
sub rbp, r10
sub rsi, rsi
sub rsi, rdi
sub rsi, r9
sub rdi, rdi
sub rdi, r8
sub r8, r8
sub r8, r9
sub r8, rdi
sub r9, r9
sub r9, r10
sub r9, rsi
sub r10, r10
sub r10, r11
sub r10, rbp
sub r11, r11
sub r11, r12
sub r11, rsp
sub r12, r12
sub r12, r13
sub r12, rbx
sub r13, r13
sub r13, r14
sub r13, rdx
sub r14, r14
sub r14, r15
sub r14, rcx
sub r15, r15
sub r15, rax
xor rax, rax
xor rax, rcx
xor rax, r15
xor rcx, rcx
xor rcx, rdx
xor rcx, r14
xor rdx, rdx
xor rdx, rbx
xor rdx, r13
xor rbx, rbx
xor rbx, rsp
xor rbx, r12
xor rsp, rsp
xor rsp, rbp
xor rsp, r11
xor rbp, rbp
xor rbp, rsi
xor rbp, r10
xor rsi, rsi
xor rsi, rdi
xor rsi, r9
xor rdi, rdi
xor rdi, r8
xor r8, r8
xor r8, r9
xor r8, rdi
xor r9, r9
xor r9, r10
xor r9, rsi
xor r10, r10
xor r10, r11
xor r10, rbp
xor r11, r11
xor r11, r12
xor r11, rsp
xor r12, r12
xor r12, r13
xor r12, rbx
xor r13, r13
xor r13, r14
xor r13, rdx
xor r14, r14
xor r14, r15
xor r14, rcx
xor r15, r15
xor r15, rax
cmp rax, rax
cmp rax, rcx
cmp rax, r15
cmp rcx, rcx
cmp rcx, rdx
cmp rcx, r14
cmp rdx, rdx
cmp rdx, rbx
cmp rdx, r13
cmp rbx, rbx
cmp rbx, rsp
cmp rbx, r12
cmp rsp, rsp
cmp rsp, rbp
cmp rsp, r11
cmp rbp, rbp
cmp rbp, rsi
cmp rbp, r10
cmp rsi, rsi
cmp rsi, rdi
cmp rsi, r9
cmp rdi, rdi
cmp rdi, r8
cmp r8, r8
cmp r8, r9
cmp r8, rdi
cmp r9, r9
cmp r9, r10
cmp r9, rsi
cmp r10, r10
cmp r10, r11
cmp r10, rbp
cmp r11, r11
cmp r11, r12
cmp r11, rsp
cmp r12, r12
cmp r12, r13
cmp r12, rbx
cmp r13, r13
cmp r13, r14
cmp r13, rdx
cmp r14, r14
cmp r14, r15
cmp r14, rcx
cmp r15, r15
cmp r15, rax
test rax, rax
test rax, rcx
test rax, r15
test rcx, rcx
test rcx, rdx
test rcx, r14
test rdx, rdx
test rdx, rbx
test rdx, r13
test rbx, rbx
test rbx, rsp
test rbx, r12
test rsp, rsp
test rsp, rbp
test rsp, r11
test rbp, rbp
test rbp, rsi
test rbp, r10
test rsi, rsi
test rsi, rdi
test rsi, r9
test rdi, rdi
test rdi, r8
test r8, r8
test r8, r9
test r8, rdi
test r9, r9
test r9, r10
test r9, rsi
test r10, r10
test r10, r11
test r10, rbp
test r11, r11
test r11, r12
test r11, rsp
test r12, r12
test r12, r13
test r12, rbx
test r13, r13
test r13, r14
test r13, rdx
test r14, r14
test r14, r15
test r14, rcx
test r15, r15
test r15, rax
imul rax, rax
imul rax, rcx
imul rax, r15
imul rcx, rcx
imul rcx, rdx
imul rcx, r14
imul rdx, rdx
imul rdx, rbx
imul rdx, r13
imul rbx, rbx
imul rbx, rsp
imul rbx, r12
imul rsp, rsp
imul rsp, rbp
imul rsp, r11
imul rbp, rbp
imul rbp, rsi
imul rbp, r10
imul rsi, rsi
imul rsi, rdi
imul rsi, r9
imul rdi, rdi
imul rdi, r8
imul r8, r8
imul r8, r9
imul r8, rdi
imul r9, r9
imul r9, r10
imul r9, rsi
imul r10, r10
imul r10, r11
imul r10, rbp
imul r11, r11
imul r11, r12
imul r11, rsp
imul r12, r12
imul r12, r13
imul r12, rbx
imul r13, r13
imul r13, r14
imul r13, rdx
imul r14, r14
imul r14, r15
imul r14, rcx
imul r15, r15
imul r15, rax
movzx rax, al
movzx rax, cl
movzx rax, r15b
movzx rcx, cl
movzx rcx, dl
movzx rcx, r14b
movzx rdx, dl
movzx rdx, bl
movzx rdx, r13b
movzx rbx, bl
movzx rbx, spl
movzx rbx, r12b
movzx rsp, spl
movzx rsp, bpl
movzx rsp, r11b
movzx rbp, bpl
movzx rbp, sil
movzx rbp, r10b
movzx rsi, sil
movzx rsi, dil
movzx rsi, r9b
movzx rdi, dil
movzx rdi, r8b
movzx r8, r8b
movzx r8, r9b
movzx r8, dil
movzx r9, r9b
movzx r9, r10b
movzx r9, sil
movzx r10, r10b
movzx r10, r11b
movzx r10, bpl
movzx r11, r11b
movzx r11, r12b
movzx r11, spl
movzx r12, r12b
movzx r12, r13b
movzx r12, bl
movzx r13, r13b
movzx r13, r14b
movzx r13, dl
movzx r14, r14b
movzx r14, r15b
movzx r14, cl
movzx r15, r15b
movzx r15, al
movzx rax, ax
movzx rax, cx
movzx rax, r15w
movzx rcx, cx
movzx rcx, dx
movzx rcx, r14w
movzx rdx, dx
movzx rdx, bx
movzx rdx, r13w
movzx rbx, bx
movzx rbx, sp
movzx rbx, r12w
movzx rsp, sp
movzx rsp, bp
movzx rsp, r11w
movzx rbp, bp
movzx rbp, si
movzx rbp, r10w
movzx rsi, si
movzx rsi, di
movzx rsi, r9w
movzx rdi, di
movzx rdi, r8w
movzx r8, r8w
movzx r8, r9w
movzx r8, di
movzx r9, r9w
movzx r9, r10w
movzx r9, si
movzx r10, r10w
movzx r10, r11w
movzx r10, bp
movzx r11, r11w
movzx r11, r12w
movzx r11, sp
movzx r12, r12w
movzx r12, r13w
movzx r12, bx
movzx r13, r13w
movzx r13, r14w
movzx r13, dx
movzx r14, r14w
movzx r14, r15w
movzx r14, cx
movzx r15, r15w
movzx r15, ax
movsx rax, al
movsx rax, cl
movsx rax, r15b
movsx rcx, cl
movsx rcx, dl
movsx rcx, r14b
movsx rdx, dl
movsx rdx, bl
movsx rdx, r13b
movsx rbx, bl
movsx rbx, spl
movsx rbx, r12b
movsx rsp, spl
movsx rsp, bpl
movsx rsp, r11b
movsx rbp, bpl
movsx rbp, sil
movsx rbp, r10b
movsx rsi, sil
movsx rsi, dil
movsx rsi, r9b
movsx rdi, dil
movsx rdi, r8b
movsx r8, r8b
movsx r8, r9b
movsx r8, dil
movsx r9, r9b
movsx r9, r10b
movsx r9, sil
movsx r10, r10b
movsx r10, r11b
movsx r10, bpl
movsx r11, r11b
movsx r11, r12b
movsx r11, spl
movsx r12, r12b
movsx r12, r13b
movsx r12, bl
movsx r13, r13b
movsx r13, r14b
movsx r13, dl
movsx r14, r14b
movsx r14, r15b
movsx r14, cl
movsx r15, r15b
movsx r15, al
movsx rax, ax
movsx rax, cx
movsx rax, r15w
movsx rcx, cx
movsx rcx, dx
movsx rcx, r14w
movsx rdx, dx
movsx rdx, bx
movsx rdx, r13w
movsx rbx, bx
movsx rbx, sp
movsx rbx, r12w
movsx rsp, sp
movsx rsp, bp
movsx rsp, r11w
movsx rbp, bp
movsx rbp, si
movsx rbp, r10w
movsx rsi, si
movsx rsi, di
movsx rsi, r9w
movsx rdi, di
movsx rdi, r8w
movsx r8, r8w
movsx r8, r9w
movsx r8, di
movsx r9, r9w
movsx r9, r10w
movsx r9, si
movsx r10, r10w
movsx r10, r11w
movsx r10, bp
movsx r11, r11w
movsx r11, r12w
movsx r11, sp
movsx r12, r12w
movsx r12, r13w
movsx r12, bx
movsx r13, r13w
movsx r13, r14w
movsx r13, dx
movsx r14, r14w
movsx r14, r15w
movsx r14, cx
movsx r15, r15w
movsx r15, ax
movsxd rax, eax
movsxd rax, ecx
movsxd rax, r15d
movsxd rcx, ecx
movsxd rcx, edx
movsxd rcx, r14d
movsxd rdx, edx
movsxd rdx, ebx
movsxd rdx, r13d
movsxd rbx, ebx
movsxd rbx, esp
movsxd rbx, r12d
movsxd rsp, esp
movsxd rsp, ebp
movsxd rsp, r11d
movsxd rbp, ebp
movsxd rbp, esi
movsxd rbp, r10d
movsxd rsi, esi
movsxd rsi, edi
movsxd rsi, r9d
movsxd rdi, edi
movsxd rdi, r8d
movsxd r8, r8d
movsxd r8, r9d
movsxd r8, edi
movsxd r9, r9d
movsxd r9, r10d
movsxd r9, esi
movsxd r10, r10d
movsxd r10, r11d
movsxd r10, ebp
movsxd r11, r11d
movsxd r11, r12d
movsxd r11, esp
movsxd r12, r12d
movsxd r12, r13d
movsxd r12, ebx
movsxd r13, r13d
movsxd r13, r14d
movsxd r13, edx
movsxd r14, r14d
movsxd r14, r15d
movsxd r14, ecx
movsxd r15, r15d
movsxd r15, eax
mov eax, eax
mov eax, ecx
mov eax, r15d
mov ecx, ecx
mov ecx, edx
mov ecx, r14d
mov edx, edx
mov edx, ebx
mov edx, r13d
mov ebx, ebx
mov ebx, esp
mov ebx, r12d
mov esp, esp
mov esp, ebp
mov esp, r11d
mov ebp, ebp
mov ebp, esi
mov ebp, r10d
mov esi, esi
mov esi, edi
mov esi, r9d
mov edi, edi
mov edi, r8d
mov r8d, r8d
mov r8d, r9d
mov r8d, edi
mov r9d, r9d
mov r9d, r10d
mov r9d, esi
mov r10d, r10d
mov r10d, r11d
mov r10d, ebp
mov r11d, r11d
mov r11d, r12d
mov r11d, esp
mov r12d, r12d
mov r12d, r13d
mov r12d, ebx
mov r13d, r13d
mov r13d, r14d
mov r13d, edx
mov r14d, r14d
mov r14d, r15d
mov r14d, ecx
mov r15d, r15d
mov r15d, eax
xor eax, eax
xor eax, ecx
xor eax, r15d
xor ecx, ecx
xor ecx, edx
xor ecx, r14d
xor edx, edx
xor edx, ebx
xor edx, r13d
xor ebx, ebx
xor ebx, esp
xor ebx, r12d
xor esp, esp
xor esp, ebp
xor esp, r11d
xor ebp, ebp
xor ebp, esi
xor ebp, r10d
xor esi, esi
xor esi, edi
xor esi, r9d
xor edi, edi
xor edi, r8d
xor r8d, r8d
xor r8d, r9d
xor r8d, edi
xor r9d, r9d
xor r9d, r10d
xor r9d, esi
xor r10d, r10d
xor r10d, r11d
xor r10d, ebp
xor r11d, r11d
xor r11d, r12d
xor r11d, esp
xor r12d, r12d
xor r12d, r13d
xor r12d, ebx
xor r13d, r13d
xor r13d, r14d
xor r13d, edx
xor r14d, r14d
xor r14d, r15d
xor r14d, ecx
xor r15d, r15d
xor r15d, eax
shld rax, rax, cl
shld rax, rcx, cl
shld rax, r15, cl
shld rcx, rcx, cl
shld rcx, rdx, cl
shld rcx, r14, cl
shld rdx, rdx, cl
shld rdx, rbx, cl
shld rdx, r13, cl
shld rbx, rbx, cl
shld rbx, rsp, cl
shld rbx, r12, cl
shld rsp, rsp, cl
shld rsp, rbp, cl
shld rsp, r11, cl
shld rbp, rbp, cl
shld rbp, rsi, cl
shld rbp, r10, cl
shld rsi, rsi, cl
shld rsi, rdi, cl
shld rsi, r9, cl
shld rdi, rdi, cl
shld rdi, r8, cl
shld r8, r8, cl
shld r8, r9, cl
shld r8, rdi, cl
shld r9, r9, cl
shld r9, r10, cl
shld r9, rsi, cl
shld r10, r10, cl
shld r10, r11, cl
shld r10, rbp, cl
shld r11, r11, cl
shld r11, r12, cl
shld r11, rsp, cl
shld r12, r12, cl
shld r12, r13, cl
shld r12, rbx, cl
shld r13, r13, cl
shld r13, r14, cl
shld r13, rdx, cl
shld r14, r14, cl
shld r14, r15, cl
shld r14, rcx, cl
shld r15, r15, cl
shld r15, rax, cl
shrd rax, rax, cl
shrd rax, rcx, cl
shrd rax, r15, cl
shrd rcx, rcx, cl
shrd rcx, rdx, cl
shrd rcx, r14, cl
shrd rdx, rdx, cl
shrd rdx, rbx, cl
shrd rdx, r13, cl
shrd rbx, rbx, cl
shrd rbx, rsp, cl
shrd rbx, r12, cl
shrd rsp, rsp, cl
shrd rsp, rbp, cl
shrd rsp, r11, cl
shrd rbp, rbp, cl
shrd rbp, rsi, cl
shrd rbp, r10, cl
shrd rsi, rsi, cl
shrd rsi, rdi, cl
shrd rsi, r9, cl
shrd rdi, rdi, cl
shrd rdi, r8, cl
shrd r8, r8, cl
shrd r8, r9, cl
shrd r8, rdi, cl
shrd r9, r9, cl
shrd r9, r10, cl
shrd r9, rsi, cl
shrd r10, r10, cl
shrd r10, r11, cl
shrd r10, rbp, cl
shrd r11, r11, cl
shrd r11, r12, cl
shrd r11, rsp, cl
shrd r12, r12, cl
shrd r12, r13, cl
shrd r12, rbx, cl
shrd r13, r13, cl
shrd r13, r14, cl
shrd r13, rdx, cl
shrd r14, r14, cl
shrd r14, r15, cl
shrd r14, rcx, cl
shrd r15, r15, cl
shrd r15, rax, cl
xchg rax, rax
xchg rax, rcx
xchg rax, r15
xchg rcx, rcx
xchg rcx, rdx
xchg rcx, r14
xchg rdx, rdx
xchg rdx, rbx
xchg rdx, r13
xchg rbx, rbx
xchg rbx, rsp
xchg rbx, r12
xchg rsp, rsp
xchg rsp, rbp
xchg rsp, r11
xchg rbp, rbp
xchg rbp, rsi
xchg rbp, r10
xchg rsi, rsi
xchg rsi, rdi
xchg rsi, r9
xchg rdi, rdi
xchg rdi, r8
xchg r8, r8
xchg r8, r9
xchg r8, rdi
xchg r9, r9
xchg r9, r10
xchg r9, rsi
xchg r10, r10
xchg r10, r11
xchg r10, rbp
xchg r11, r11
xchg r11, r12
xchg r11, rsp
xchg r12, r12
xchg r12, r13
xchg r12, rbx
xchg r13, r13
xchg r13, r14
xchg r13, rdx
xchg r14, r14
xchg r14, r15
xchg r14, rcx
xchg r15, r15
xchg r15, rax
bsf rax, rax
bsf rax, rcx
bsf rax, r15
bsf rcx, rcx
bsf rcx, rdx
bsf rcx, r14
bsf rdx, rdx
bsf rdx, rbx
bsf rdx, r13
bsf rbx, rbx
bsf rbx, rsp
bsf rbx, r12
bsf rsp, rsp
bsf rsp, rbp
bsf rsp, r11
bsf rbp, rbp
bsf rbp, rsi
bsf rbp, r10
bsf rsi, rsi
bsf rsi, rdi
bsf rsi, r9
bsf rdi, rdi
bsf rdi, r8
bsf r8, r8
bsf r8, r9
bsf r8, rdi
bsf r9, r9
bsf r9, r10
bsf r9, rsi
bsf r10, r10
bsf r10, r11
bsf r10, rbp
bsf r11, r11
bsf r11, r12
bsf r11, rsp
bsf r12, r12
bsf r12, r13
bsf r12, rbx
bsf r13, r13
bsf r13, r14
bsf r13, rdx
bsf r14, r14
bsf r14, r15
bsf r14, rcx
bsf r15, r15
bsf r15, rax
bsr rax, rax
bsr rax, rcx
bsr rax, r15
bsr rcx, rcx
bsr rcx, rdx
bsr rcx, r14
bsr rdx, rdx
bsr rdx, rbx
bsr rdx, r13
bsr rbx, rbx
bsr rbx, rsp
bsr rbx, r12
bsr rsp, rsp
bsr rsp, rbp
bsr rsp, r11
bsr rbp, rbp
bsr rbp, rsi
bsr rbp, r10
bsr rsi, rsi
bsr rsi, rdi
bsr rsi, r9
bsr rdi, rdi
bsr rdi, r8
bsr r8, r8
bsr r8, r9
bsr r8, rdi
bsr r9, r9
bsr r9, r10
bsr r9, rsi
bsr r10, r10
bsr r10, r11
bsr r10, rbp
bsr r11, r11
bsr r11, r12
bsr r11, rsp
bsr r12, r12
bsr r12, r13
bsr r12, rbx
bsr r13, r13
bsr r13, r14
bsr r13, rdx
bsr r14, r14
bsr r14, r15
bsr r14, rcx
bsr r15, r15
bsr r15, rax
mov rax, 0
mov rcx, 1
mov rdx, -1
mov rbx, 127
mov rsp, -128
mov rbp, 128
mov rsi, -129
mov rdi, 255
mov r8, 4096
mov r9, 2147483647
mov r10, -2147483648
mov r11, 0
mov r12, 1
mov r13, -1
mov r14, 127
mov r15, -128
mov rax, 0
mov rax, 1
mov rax, -1
mov rax, 127
mov rax, -128
mov rax, 128
mov rax, -129
mov rax, 255
mov rax, 4096
mov rax, 2147483647
mov rax, -2147483648
mov rcx, 0
mov rcx, 1
mov rcx, -1
mov rcx, 127
mov rcx, -128
mov rcx, 128
mov rcx, -129
mov rcx, 255
mov rcx, 4096
mov rcx, 2147483647
mov rcx, -2147483648
mov r8, 0
mov r8, 1
mov r8, -1
mov r8, 127
mov r8, -128
mov r8, 128
mov r8, -129
mov r8, 255
mov r8, 4096
mov r8, 2147483647
mov r8, -2147483648
mov r15, 0
mov r15, 1
mov r15, -1
mov r15, 127
mov r15, -128
mov r15, 128
mov r15, -129
mov r15, 255
mov r15, 4096
mov r15, 2147483647
mov r15, -2147483648
add rax, 0
add rcx, 1
add rdx, -1
add rbx, 127
add rsp, -128
add rbp, 128
add rsi, -129
add rdi, 255
add r8, 4096
add r9, 2147483647
add r10, -2147483648
add r11, 0
add r12, 1
add r13, -1
add r14, 127
add r15, -128
add rax, 0
add rax, 1
add rax, -1
add rax, 127
add rax, -128
add rax, 128
add rax, -129
add rax, 255
add rax, 4096
add rax, 2147483647
add rax, -2147483648
add rcx, 0
add rcx, 1
add rcx, -1
add rcx, 127
add rcx, -128
add rcx, 128
add rcx, -129
add rcx, 255
add rcx, 4096
add rcx, 2147483647
add rcx, -2147483648
add r8, 0
add r8, 1
add r8, -1
add r8, 127
add r8, -128
add r8, 128
add r8, -129
add r8, 255
add r8, 4096
add r8, 2147483647
add r8, -2147483648
add r15, 0
add r15, 1
add r15, -1
add r15, 127
add r15, -128
add r15, 128
add r15, -129
add r15, 255
add r15, 4096
add r15, 2147483647
add r15, -2147483648
or rax, 0
or rcx, 1
or rdx, -1
or rbx, 127
or rsp, -128
or rbp, 128
or rsi, -129
or rdi, 255
or r8, 4096
or r9, 2147483647
or r10, -2147483648
or r11, 0
or r12, 1
or r13, -1
or r14, 127
or r15, -128
or rax, 0
or rax, 1
or rax, -1
or rax, 127
or rax, -128
or rax, 128
or rax, -129
or rax, 255
or rax, 4096
or rax, 2147483647
or rax, -2147483648
or rcx, 0
or rcx, 1
or rcx, -1
or rcx, 127
or rcx, -128
or rcx, 128
or rcx, -129
or rcx, 255
or rcx, 4096
or rcx, 2147483647
or rcx, -2147483648
or r8, 0
or r8, 1
or r8, -1
or r8, 127
or r8, -128
or r8, 128
or r8, -129
or r8, 255
or r8, 4096
or r8, 2147483647
or r8, -2147483648
or r15, 0
or r15, 1
or r15, -1
or r15, 127
or r15, -128
or r15, 128
or r15, -129
or r15, 255
or r15, 4096
or r15, 2147483647
or r15, -2147483648
adc rax, 0
adc rcx, 1
adc rdx, -1
adc rbx, 127
adc rsp, -128
adc rbp, 128
adc rsi, -129
adc rdi, 255
adc r8, 4096
adc r9, 2147483647
adc r10, -2147483648
adc r11, 0
adc r12, 1
adc r13, -1
adc r14, 127
adc r15, -128
adc rax, 0
adc rax, 1
adc rax, -1
adc rax, 127
adc rax, -128
adc rax, 128
adc rax, -129
adc rax, 255
adc rax, 4096
adc rax, 2147483647
adc rax, -2147483648
adc rcx, 0
adc rcx, 1
adc rcx, -1
adc rcx, 127
adc rcx, -128
adc rcx, 128
adc rcx, -129
adc rcx, 255
adc rcx, 4096
adc rcx, 2147483647
adc rcx, -2147483648
adc r8, 0
adc r8, 1
adc r8, -1
adc r8, 127
adc r8, -128
adc r8, 128
adc r8, -129
adc r8, 255
adc r8, 4096
adc r8, 2147483647
adc r8, -2147483648
adc r15, 0
adc r15, 1
adc r15, -1
adc r15, 127
adc r15, -128
adc r15, 128
adc r15, -129
adc r15, 255
adc r15, 4096
adc r15, 2147483647
adc r15, -2147483648
sbb rax, 0
sbb rcx, 1
sbb rdx, -1
sbb rbx, 127
sbb rsp, -128
sbb rbp, 128
sbb rsi, -129
sbb rdi, 255
sbb r8, 4096
sbb r9, 2147483647
sbb r10, -2147483648
sbb r11, 0
sbb r12, 1
sbb r13, -1
sbb r14, 127
sbb r15, -128
sbb rax, 0
sbb rax, 1
sbb rax, -1
sbb rax, 127
sbb rax, -128
sbb rax, 128
sbb rax, -129
sbb rax, 255
sbb rax, 4096
sbb rax, 2147483647
sbb rax, -2147483648
sbb rcx, 0
sbb rcx, 1
sbb rcx, -1
sbb rcx, 127
sbb rcx, -128
sbb rcx, 128
sbb rcx, -129
sbb rcx, 255
sbb rcx, 4096
sbb rcx, 2147483647
sbb rcx, -2147483648
sbb r8, 0
sbb r8, 1
sbb r8, -1
sbb r8, 127
sbb r8, -128
sbb r8, 128
sbb r8, -129
sbb r8, 255
sbb r8, 4096
sbb r8, 2147483647
sbb r8, -2147483648
sbb r15, 0
sbb r15, 1
sbb r15, -1
sbb r15, 127
sbb r15, -128
sbb r15, 128
sbb r15, -129
sbb r15, 255
sbb r15, 4096
sbb r15, 2147483647
sbb r15, -2147483648
and rax, 0
and rcx, 1
and rdx, -1
and rbx, 127
and rsp, -128
and rbp, 128
and rsi, -129
and rdi, 255
and r8, 4096
and r9, 2147483647
and r10, -2147483648
and r11, 0
and r12, 1
and r13, -1
and r14, 127
and r15, -128
and rax, 0
and rax, 1
and rax, -1
and rax, 127
and rax, -128
and rax, 128
and rax, -129
and rax, 255
and rax, 4096
and rax, 2147483647
and rax, -2147483648
and rcx, 0
and rcx, 1
and rcx, -1
and rcx, 127
and rcx, -128
and rcx, 128
and rcx, -129
and rcx, 255
and rcx, 4096
and rcx, 2147483647
and rcx, -2147483648
and r8, 0
and r8, 1
and r8, -1
and r8, 127
and r8, -128
and r8, 128
and r8, -129
and r8, 255
and r8, 4096
and r8, 2147483647
and r8, -2147483648
and r15, 0
and r15, 1
and r15, -1
and r15, 127
and r15, -128
and r15, 128
and r15, -129
and r15, 255
and r15, 4096
and r15, 2147483647
and r15, -2147483648
sub rax, 0
sub rcx, 1
sub rdx, -1
sub rbx, 127
sub rsp, -128
sub rbp, 128
sub rsi, -129
sub rdi, 255
sub r8, 4096
sub r9, 2147483647
sub r10, -2147483648
sub r11, 0
sub r12, 1
sub r13, -1
sub r14, 127
sub r15, -128
sub rax, 0
sub rax, 1
sub rax, -1
sub rax, 127
sub rax, -128
sub rax, 128
sub rax, -129
sub rax, 255
sub rax, 4096
sub rax, 2147483647
sub rax, -2147483648
sub rcx, 0
sub rcx, 1
sub rcx, -1
sub rcx, 127
sub rcx, -128
sub rcx, 128
sub rcx, -129
sub rcx, 255
sub rcx, 4096
sub rcx, 2147483647
sub rcx, -2147483648
sub r8, 0
sub r8, 1
sub r8, -1
sub r8, 127
sub r8, -128
sub r8, 128
sub r8, -129
sub r8, 255
sub r8, 4096
sub r8, 2147483647
sub r8, -2147483648
sub r15, 0
sub r15, 1
sub r15, -1
sub r15, 127
sub r15, -128
sub r15, 128
sub r15, -129
sub r15, 255
sub r15, 4096
sub r15, 2147483647
sub r15, -2147483648
xor rax, 0
xor rcx, 1
xor rdx, -1
xor rbx, 127
xor rsp, -128
xor rbp, 128
xor rsi, -129
xor rdi, 255
xor r8, 4096
xor r9, 2147483647
xor r10, -2147483648
xor r11, 0
xor r12, 1
xor r13, -1
xor r14, 127
xor r15, -128
xor rax, 0
xor rax, 1
xor rax, -1
xor rax, 127
xor rax, -128
xor rax, 128
xor rax, -129
xor rax, 255
xor rax, 4096
xor rax, 2147483647
xor rax, -2147483648
xor rcx, 0
xor rcx, 1
xor rcx, -1
xor rcx, 127
xor rcx, -128
xor rcx, 128
xor rcx, -129
xor rcx, 255
xor rcx, 4096
xor rcx, 2147483647
xor rcx, -2147483648
xor r8, 0
xor r8, 1
xor r8, -1
xor r8, 127
xor r8, -128
xor r8, 128
xor r8, -129
xor r8, 255
xor r8, 4096
xor r8, 2147483647
xor r8, -2147483648
xor r15, 0
xor r15, 1
xor r15, -1
xor r15, 127
xor r15, -128
xor r15, 128
xor r15, -129
xor r15, 255
xor r15, 4096
xor r15, 2147483647
xor r15, -2147483648
cmp rax, 0
cmp rcx, 1
cmp rdx, -1
cmp rbx, 127
cmp rsp, -128
cmp rbp, 128
cmp rsi, -129
cmp rdi, 255
cmp r8, 4096
cmp r9, 2147483647
cmp r10, -2147483648
cmp r11, 0
cmp r12, 1
cmp r13, -1
cmp r14, 127
cmp r15, -128
cmp rax, 0
cmp rax, 1
cmp rax, -1
cmp rax, 127
cmp rax, -128
cmp rax, 128
cmp rax, -129
cmp rax, 255
cmp rax, 4096
cmp rax, 2147483647
cmp rax, -2147483648
cmp rcx, 0
cmp rcx, 1
cmp rcx, -1
cmp rcx, 127
cmp rcx, -128
cmp rcx, 128
cmp rcx, -129
cmp rcx, 255
cmp rcx, 4096
cmp rcx, 2147483647
cmp rcx, -2147483648
cmp r8, 0
cmp r8, 1
cmp r8, -1
cmp r8, 127
cmp r8, -128
cmp r8, 128
cmp r8, -129
cmp r8, 255
cmp r8, 4096
cmp r8, 2147483647
cmp r8, -2147483648
cmp r15, 0
cmp r15, 1
cmp r15, -1
cmp r15, 127
cmp r15, -128
cmp r15, 128
cmp r15, -129
cmp r15, 255
cmp r15, 4096
cmp r15, 2147483647
cmp r15, -2147483648
test rax, 0
test rcx, 1
test rdx, -1
test rbx, 127
test rsp, -128
test rbp, 128
test rsi, -129
test rdi, 255
test r8, 4096
test r9, 2147483647
test r10, -2147483648
test r11, 0
test r12, 1
test r13, -1
test r14, 127
test r15, -128
test rax, 0
test rax, 1
test rax, -1
test rax, 127
test rax, -128
test rax, 128
test rax, -129
test rax, 255
test rax, 4096
test rax, 2147483647
test rax, -2147483648
test rcx, 0
test rcx, 1
test rcx, -1
test rcx, 127
test rcx, -128
test rcx, 128
test rcx, -129
test rcx, 255
test rcx, 4096
test rcx, 2147483647
test rcx, -2147483648
test r8, 0
test r8, 1
test r8, -1
test r8, 127
test r8, -128
test r8, 128
test r8, -129
test r8, 255
test r8, 4096
test r8, 2147483647
test r8, -2147483648
test r15, 0
test r15, 1
test r15, -1
test r15, 127
test r15, -128
test r15, 128
test r15, -129
test r15, 255
test r15, 4096
test r15, 2147483647
test r15, -2147483648
mov eax, 0
mov ecx, 1
mov edx, -1
mov ebx, 127
mov esp, -128
mov ebp, 128
mov esi, -129
mov edi, 255
mov r8d, 4096
mov r9d, 2147483647
mov r10d, -2147483648
mov r11d, 0
mov r12d, 1
mov r13d, -1
mov r14d, 127
mov r15d, -128
mov eax, 0
mov eax, 1
mov eax, -1
mov eax, 127
mov eax, -128
mov eax, 128
mov eax, -129
mov eax, 255
mov eax, 4096
mov eax, 2147483647
mov eax, -2147483648
mov r15d, 0
mov r15d, 1
mov r15d, -1
mov r15d, 127
mov r15d, -128
mov r15d, 128
mov r15d, -129
mov r15d, 255
mov r15d, 4096
mov r15d, 2147483647
mov r15d, -2147483648
add eax, eax
add eax, ecx
add eax, r15d
add ecx, ecx
add ecx, edx
add ecx, r14d
add edx, edx
add edx, ebx
add edx, r13d
add ebx, ebx
add ebx, esp
add ebx, r12d
add esp, esp
add esp, ebp
add esp, r11d
add ebp, ebp
add ebp, esi
add ebp, r10d
add esi, esi
add esi, edi
add esi, r9d
add edi, edi
add edi, r8d
add r8d, r8d
add r8d, r9d
add r8d, edi
add r9d, r9d
add r9d, r10d
add r9d, esi
add r10d, r10d
add r10d, r11d
add r10d, ebp
add r11d, r11d
add r11d, r12d
add r11d, esp
add r12d, r12d
add r12d, r13d
add r12d, ebx
add r13d, r13d
add r13d, r14d
add r13d, edx
add r14d, r14d
add r14d, r15d
add r14d, ecx
add r15d, r15d
add r15d, eax
add eax, 0
add eax, 1
add eax, -1
add eax, 127
add eax, -128
add eax, 128
add eax, -129
add eax, 255
add eax, 4096
add eax, 2147483647
add eax, -2147483648
add ecx, 0
add ecx, 1
add ecx, -1
add ecx, 127
add ecx, -128
add ecx, 128
add ecx, -129
add ecx, 255
add ecx, 4096
add ecx, 2147483647
add ecx, -2147483648
add r8d, 0
add r8d, 1
add r8d, -1
add r8d, 127
add r8d, -128
add r8d, 128
add r8d, -129
add r8d, 255
add r8d, 4096
add r8d, 2147483647
add r8d, -2147483648
add r15d, 0
add r15d, 1
add r15d, -1
add r15d, 127
add r15d, -128
add r15d, 128
add r15d, -129
add r15d, 255
add r15d, 4096
add r15d, 2147483647
add r15d, -2147483648
add eax, dword ptr [rbx]
add eax, dword ptr [rbx + 8]
add eax, dword ptr [rbx - 16]
add eax, dword ptr [rbx + 4096]
add ecx, dword ptr [rbx]
add ecx, dword ptr [rbx + 8]
add ecx, dword ptr [rbx - 16]
add ecx, dword ptr [rbx + 4096]
add r8d, dword ptr [rbx]
add r8d, dword ptr [rbx + 8]
add r8d, dword ptr [rbx - 16]
add r8d, dword ptr [rbx + 4096]
add r15d, dword ptr [rbx]
add r15d, dword ptr [rbx + 8]
add r15d, dword ptr [rbx - 16]
add r15d, dword ptr [rbx + 4096]
or eax, eax
or eax, ecx
or eax, r15d
or ecx, ecx
or ecx, edx
or ecx, r14d
or edx, edx
or edx, ebx
or edx, r13d
or ebx, ebx
or ebx, esp
or ebx, r12d
or esp, esp
or esp, ebp
or esp, r11d
or ebp, ebp
or ebp, esi
or ebp, r10d
or esi, esi
or esi, edi
or esi, r9d
or edi, edi
or edi, r8d
or r8d, r8d
or r8d, r9d
or r8d, edi
or r9d, r9d
or r9d, r10d
or r9d, esi
or r10d, r10d
or r10d, r11d
or r10d, ebp
or r11d, r11d
or r11d, r12d
or r11d, esp
or r12d, r12d
or r12d, r13d
or r12d, ebx
or r13d, r13d
or r13d, r14d
or r13d, edx
or r14d, r14d
or r14d, r15d
or r14d, ecx
or r15d, r15d
or r15d, eax
or eax, 0
or eax, 1
or eax, -1
or eax, 127
or eax, -128
or eax, 128
or eax, -129
or eax, 255
or eax, 4096
or eax, 2147483647
or eax, -2147483648
or ecx, 0
or ecx, 1
or ecx, -1
or ecx, 127
or ecx, -128
or ecx, 128
or ecx, -129
or ecx, 255
or ecx, 4096
or ecx, 2147483647
or ecx, -2147483648
or r8d, 0
or r8d, 1
or r8d, -1
or r8d, 127
or r8d, -128
or r8d, 128
or r8d, -129
or r8d, 255
or r8d, 4096
or r8d, 2147483647
or r8d, -2147483648
or r15d, 0
or r15d, 1
or r15d, -1
or r15d, 127
or r15d, -128
or r15d, 128
or r15d, -129
or r15d, 255
or r15d, 4096
or r15d, 2147483647
or r15d, -2147483648
or eax, dword ptr [rbx]
or eax, dword ptr [rbx + 8]
or eax, dword ptr [rbx - 16]
or eax, dword ptr [rbx + 4096]
or ecx, dword ptr [rbx]
or ecx, dword ptr [rbx + 8]
or ecx, dword ptr [rbx - 16]
or ecx, dword ptr [rbx + 4096]
or r8d, dword ptr [rbx]
or r8d, dword ptr [rbx + 8]
or r8d, dword ptr [rbx - 16]
or r8d, dword ptr [rbx + 4096]
or r15d, dword ptr [rbx]
or r15d, dword ptr [rbx + 8]
or r15d, dword ptr [rbx - 16]
or r15d, dword ptr [rbx + 4096]
and eax, eax
and eax, ecx
and eax, r15d
and ecx, ecx
and ecx, edx
and ecx, r14d
and edx, edx
and edx, ebx
and edx, r13d
and ebx, ebx
and ebx, esp
and ebx, r12d
and esp, esp
and esp, ebp
and esp, r11d
and ebp, ebp
and ebp, esi
and ebp, r10d
and esi, esi
and esi, edi
and esi, r9d
and edi, edi
and edi, r8d
and r8d, r8d
and r8d, r9d
and r8d, edi
and r9d, r9d
and r9d, r10d
and r9d, esi
and r10d, r10d
and r10d, r11d
and r10d, ebp
and r11d, r11d
and r11d, r12d
and r11d, esp
and r12d, r12d
and r12d, r13d
and r12d, ebx
and r13d, r13d
and r13d, r14d
and r13d, edx
and r14d, r14d
and r14d, r15d
and r14d, ecx
and r15d, r15d
and r15d, eax
and eax, 0
and eax, 1
and eax, -1
and eax, 127
and eax, -128
and eax, 128
and eax, -129
and eax, 255
and eax, 4096
and eax, 2147483647
and eax, -2147483648
and ecx, 0
and ecx, 1
and ecx, -1
and ecx, 127
and ecx, -128
and ecx, 128
and ecx, -129
and ecx, 255
and ecx, 4096
and ecx, 2147483647
and ecx, -2147483648
and r8d, 0
and r8d, 1
and r8d, -1
and r8d, 127
and r8d, -128
and r8d, 128
and r8d, -129
and r8d, 255
and r8d, 4096
and r8d, 2147483647
and r8d, -2147483648
and r15d, 0
and r15d, 1
and r15d, -1
and r15d, 127
and r15d, -128
and r15d, 128
and r15d, -129
and r15d, 255
and r15d, 4096
and r15d, 2147483647
and r15d, -2147483648
and eax, dword ptr [rbx]
and eax, dword ptr [rbx + 8]
and eax, dword ptr [rbx - 16]
and eax, dword ptr [rbx + 4096]
and ecx, dword ptr [rbx]
and ecx, dword ptr [rbx + 8]
and ecx, dword ptr [rbx - 16]
and ecx, dword ptr [rbx + 4096]
and r8d, dword ptr [rbx]
and r8d, dword ptr [rbx + 8]
and r8d, dword ptr [rbx - 16]
and r8d, dword ptr [rbx + 4096]
and r15d, dword ptr [rbx]
and r15d, dword ptr [rbx + 8]
and r15d, dword ptr [rbx - 16]
and r15d, dword ptr [rbx + 4096]
sub eax, eax
sub eax, ecx
sub eax, r15d
sub ecx, ecx
sub ecx, edx
sub ecx, r14d
sub edx, edx
sub edx, ebx
sub edx, r13d
sub ebx, ebx
sub ebx, esp
sub ebx, r12d
sub esp, esp
sub esp, ebp
sub esp, r11d
sub ebp, ebp
sub ebp, esi
sub ebp, r10d
sub esi, esi
sub esi, edi
sub esi, r9d
sub edi, edi
sub edi, r8d
sub r8d, r8d
sub r8d, r9d
sub r8d, edi
sub r9d, r9d
sub r9d, r10d
sub r9d, esi
sub r10d, r10d
sub r10d, r11d
sub r10d, ebp
sub r11d, r11d
sub r11d, r12d
sub r11d, esp
sub r12d, r12d
sub r12d, r13d
sub r12d, ebx
sub r13d, r13d
sub r13d, r14d
sub r13d, edx
sub r14d, r14d
sub r14d, r15d
sub r14d, ecx
sub r15d, r15d
sub r15d, eax
sub eax, 0
sub eax, 1
sub eax, -1
sub eax, 127
sub eax, -128
sub eax, 128
sub eax, -129
sub eax, 255
sub eax, 4096
sub eax, 2147483647
sub eax, -2147483648
sub ecx, 0
sub ecx, 1
sub ecx, -1
sub ecx, 127
sub ecx, -128
sub ecx, 128
sub ecx, -129
sub ecx, 255
sub ecx, 4096
sub ecx, 2147483647
sub ecx, -2147483648
sub r8d, 0
sub r8d, 1
sub r8d, -1
sub r8d, 127
sub r8d, -128
sub r8d, 128
sub r8d, -129
sub r8d, 255
sub r8d, 4096
sub r8d, 2147483647
sub r8d, -2147483648
sub r15d, 0
sub r15d, 1
sub r15d, -1
sub r15d, 127
sub r15d, -128
sub r15d, 128
sub r15d, -129
sub r15d, 255
sub r15d, 4096
sub r15d, 2147483647
sub r15d, -2147483648
sub eax, dword ptr [rbx]
sub eax, dword ptr [rbx + 8]
sub eax, dword ptr [rbx - 16]
sub eax, dword ptr [rbx + 4096]
sub ecx, dword ptr [rbx]
sub ecx, dword ptr [rbx + 8]
sub ecx, dword ptr [rbx - 16]
sub ecx, dword ptr [rbx + 4096]
sub r8d, dword ptr [rbx]
sub r8d, dword ptr [rbx + 8]
sub r8d, dword ptr [rbx - 16]
sub r8d, dword ptr [rbx + 4096]
sub r15d, dword ptr [rbx]
sub r15d, dword ptr [rbx + 8]
sub r15d, dword ptr [rbx - 16]
sub r15d, dword ptr [rbx + 4096]
xor eax, eax
xor eax, ecx
xor eax, r15d
xor ecx, ecx
xor ecx, edx
xor ecx, r14d
xor edx, edx
xor edx, ebx
xor edx, r13d
xor ebx, ebx
xor ebx, esp
xor ebx, r12d
xor esp, esp
xor esp, ebp
xor esp, r11d
xor ebp, ebp
xor ebp, esi
xor ebp, r10d
xor esi, esi
xor esi, edi
xor esi, r9d
xor edi, edi
xor edi, r8d
xor r8d, r8d
xor r8d, r9d
xor r8d, edi
xor r9d, r9d
xor r9d, r10d
xor r9d, esi
xor r10d, r10d
xor r10d, r11d
xor r10d, ebp
xor r11d, r11d
xor r11d, r12d
xor r11d, esp
xor r12d, r12d
xor r12d, r13d
xor r12d, ebx
xor r13d, r13d
xor r13d, r14d
xor r13d, edx
xor r14d, r14d
xor r14d, r15d
xor r14d, ecx
xor r15d, r15d
xor r15d, eax
xor eax, 0
xor eax, 1
xor eax, -1
xor eax, 127
xor eax, -128
xor eax, 128
xor eax, -129
xor eax, 255
xor eax, 4096
xor eax, 2147483647
xor eax, -2147483648
xor ecx, 0
xor ecx, 1
xor ecx, -1
xor ecx, 127
xor ecx, -128
xor ecx, 128
xor ecx, -129
xor ecx, 255
xor ecx, 4096
xor ecx, 2147483647
xor ecx, -2147483648
xor r8d, 0
xor r8d, 1
xor r8d, -1
xor r8d, 127
xor r8d, -128
xor r8d, 128
xor r8d, -129
xor r8d, 255
xor r8d, 4096
xor r8d, 2147483647
xor r8d, -2147483648
xor r15d, 0
xor r15d, 1
xor r15d, -1
xor r15d, 127
xor r15d, -128
xor r15d, 128
xor r15d, -129
xor r15d, 255
xor r15d, 4096
xor r15d, 2147483647
xor r15d, -2147483648
xor eax, dword ptr [rbx]
xor eax, dword ptr [rbx + 8]
xor eax, dword ptr [rbx - 16]
xor eax, dword ptr [rbx + 4096]
xor ecx, dword ptr [rbx]
xor ecx, dword ptr [rbx + 8]
xor ecx, dword ptr [rbx - 16]
xor ecx, dword ptr [rbx + 4096]
xor r8d, dword ptr [rbx]
xor r8d, dword ptr [rbx + 8]
xor r8d, dword ptr [rbx - 16]
xor r8d, dword ptr [rbx + 4096]
xor r15d, dword ptr [rbx]
xor r15d, dword ptr [rbx + 8]
xor r15d, dword ptr [rbx - 16]
xor r15d, dword ptr [rbx + 4096]
imul eax, eax
imul eax, ecx
imul eax, r15d
imul ecx, ecx
imul ecx, edx
imul ecx, r14d
imul edx, edx
imul edx, ebx
imul edx, r13d
imul ebx, ebx
imul ebx, esp
imul ebx, r12d
imul esp, esp
imul esp, ebp
imul esp, r11d
imul ebp, ebp
imul ebp, esi
imul ebp, r10d
imul esi, esi
imul esi, edi
imul esi, r9d
imul edi, edi
imul edi, r8d
imul r8d, r8d
imul r8d, r9d
imul r8d, edi
imul r9d, r9d
imul r9d, r10d
imul r9d, esi
imul r10d, r10d
imul r10d, r11d
imul r10d, ebp
imul r11d, r11d
imul r11d, r12d
imul r11d, esp
imul r12d, r12d
imul r12d, r13d
imul r12d, ebx
imul r13d, r13d
imul r13d, r14d
imul r13d, edx
imul r14d, r14d
imul r14d, r15d
imul r14d, ecx
imul r15d, r15d
imul r15d, eax
imul eax, dword ptr [r13 + 24]
imul eax, esi, 0
imul eax, esi, 1
imul eax, esi, -1
imul eax, esi, 127
imul eax, esi, -128
imul eax, esi, 128
imul eax, esi, -129
imul eax, esi, 255
imul eax, esi, 4096
imul eax, esi, 2147483647
imul eax, esi, -2147483648
imul ecx, dword ptr [r13 + 24]
imul ecx, esi, 0
imul ecx, esi, 1
imul ecx, esi, -1
imul ecx, esi, 127
imul ecx, esi, -128
imul ecx, esi, 128
imul ecx, esi, -129
imul ecx, esi, 255
imul ecx, esi, 4096
imul ecx, esi, 2147483647
imul ecx, esi, -2147483648
imul r8d, dword ptr [r13 + 24]
imul r8d, esi, 0
imul r8d, esi, 1
imul r8d, esi, -1
imul r8d, esi, 127
imul r8d, esi, -128
imul r8d, esi, 128
imul r8d, esi, -129
imul r8d, esi, 255
imul r8d, esi, 4096
imul r8d, esi, 2147483647
imul r8d, esi, -2147483648
imul r15d, dword ptr [r13 + 24]
imul r15d, esi, 0
imul r15d, esi, 1
imul r15d, esi, -1
imul r15d, esi, 127
imul r15d, esi, -128
imul r15d, esi, 128
imul r15d, esi, -129
imul r15d, esi, 255
imul r15d, esi, 4096
imul r15d, esi, 2147483647
imul r15d, esi, -2147483648
neg eax
shl eax, 1
shl eax, 2
shl eax, 31
lea eax, [rbx + 12]
neg ecx
shl ecx, 1
shl ecx, 2
shl ecx, 31
lea ecx, [rsp + 12]
neg edx
shl edx, 1
shl edx, 2
shl edx, 31
lea edx, [rbp + 12]
neg ebx
shl ebx, 1
shl ebx, 2
shl ebx, 31
lea ebx, [rsi + 12]
neg esp
shl esp, 1
shl esp, 2
shl esp, 31
lea esp, [rdi + 12]
neg ebp
shl ebp, 1
shl ebp, 2
shl ebp, 31
lea ebp, [r8 + 12]
neg esi
shl esi, 1
shl esi, 2
shl esi, 31
lea esi, [r9 + 12]
neg edi
shl edi, 1
shl edi, 2
shl edi, 31
lea edi, [r10 + 12]
neg r8d
shl r8d, 1
shl r8d, 2
shl r8d, 31
lea r8d, [r11 + 12]
neg r9d
shl r9d, 1
shl r9d, 2
shl r9d, 31
lea r9d, [r12 + 12]
neg r10d
shl r10d, 1
shl r10d, 2
shl r10d, 31
lea r10d, [r13 + 12]
neg r11d
shl r11d, 1
shl r11d, 2
shl r11d, 31
lea r11d, [r14 + 12]
neg r12d
shl r12d, 1
shl r12d, 2
shl r12d, 31
lea r12d, [r15 + 12]
neg r13d
shl r13d, 1
shl r13d, 2
shl r13d, 31
lea r13d, [rax + 12]
neg r14d
shl r14d, 1
shl r14d, 2
shl r14d, 31
lea r14d, [rcx + 12]
neg r15d
shl r15d, 1
shl r15d, 2
shl r15d, 31
lea r15d, [rdx + 12]
movabs rax, 0
movabs rcx, 1
movabs rdx, -1
movabs rbx, 2147483647
movabs rsp, 2147483648
movabs rbp, -2147483648
movabs rsi, -2147483649
movabs rdi, 4294967295
movabs r8, 81985529216486896
movabs r9, -9223372036854775808
movabs r10, 9223372036854775807
movabs r11, 0
movabs r12, 1
movabs r13, -1
movabs r14, 2147483647
movabs r15, 2147483648
mov rax, 0
mov rax, 1
mov rax, -1
mov rax, 2147483647
mov rax, 2147483648
mov rax, -2147483648
mov rax, -2147483649
mov rax, 4294967295
mov rax, 81985529216486896
mov rax, -9223372036854775808
mov rax, 9223372036854775807
mov r9, 0
mov r9, 1
mov r9, -1
mov r9, 2147483647
mov r9, 2147483648
mov r9, -2147483648
mov r9, -2147483649
mov r9, 4294967295
mov r9, 81985529216486896
mov r9, -9223372036854775808
mov r9, 9223372036854775807
mov rax, qword ptr [rax]
mov rcx, qword ptr [rax + 8]
mov rdx, qword ptr [rax - 8]
mov rbx, qword ptr [rax + 127]
mov rsp, qword ptr [rax - 128]
mov rbp, qword ptr [rax + 128]
mov rsi, qword ptr [rax - 129]
mov rdi, qword ptr [rax + 305419896]
mov r8, qword ptr [rax + 2147483647]
mov r9, qword ptr [rax - 2147483648]
mov rcx, qword ptr [rcx]
mov rdx, qword ptr [rcx + 8]
mov rbx, qword ptr [rcx - 8]
mov rsp, qword ptr [rcx + 127]
mov rbp, qword ptr [rcx - 128]
mov rsi, qword ptr [rcx + 128]
mov rdi, qword ptr [rcx - 129]
mov r8, qword ptr [rcx + 305419896]
mov r9, qword ptr [rcx + 2147483647]
mov r10, qword ptr [rcx - 2147483648]
mov rdx, qword ptr [rdx]
mov rbx, qword ptr [rdx + 8]
mov rsp, qword ptr [rdx - 8]
mov rbp, qword ptr [rdx + 127]
mov rsi, qword ptr [rdx - 128]
mov rdi, qword ptr [rdx + 128]
mov r8, qword ptr [rdx - 129]
mov r9, qword ptr [rdx + 305419896]
mov r10, qword ptr [rdx + 2147483647]
mov r11, qword ptr [rdx - 2147483648]
mov rbx, qword ptr [rbx]
mov rsp, qword ptr [rbx + 8]
mov rbp, qword ptr [rbx - 8]
mov rsi, qword ptr [rbx + 127]
mov rdi, qword ptr [rbx - 128]
mov r8, qword ptr [rbx + 128]
mov r9, qword ptr [rbx - 129]
mov r10, qword ptr [rbx + 305419896]
mov r11, qword ptr [rbx + 2147483647]
mov r12, qword ptr [rbx - 2147483648]
mov rsp, qword ptr [rsp]
mov rbp, qword ptr [rsp + 8]
mov rsi, qword ptr [rsp - 8]
mov rdi, qword ptr [rsp + 127]
mov r8, qword ptr [rsp - 128]
mov r9, qword ptr [rsp + 128]
mov r10, qword ptr [rsp - 129]
mov r11, qword ptr [rsp + 305419896]
mov r12, qword ptr [rsp + 2147483647]
mov r13, qword ptr [rsp - 2147483648]
mov rbp, qword ptr [rbp]
mov rsi, qword ptr [rbp + 8]
mov rdi, qword ptr [rbp - 8]
mov r8, qword ptr [rbp + 127]
mov r9, qword ptr [rbp - 128]
mov r10, qword ptr [rbp + 128]
mov r11, qword ptr [rbp - 129]
mov r12, qword ptr [rbp + 305419896]
mov r13, qword ptr [rbp + 2147483647]
mov r14, qword ptr [rbp - 2147483648]
mov rsi, qword ptr [rsi]
mov rdi, qword ptr [rsi + 8]
mov r8, qword ptr [rsi - 8]
mov r9, qword ptr [rsi + 127]
mov r10, qword ptr [rsi - 128]
mov r11, qword ptr [rsi + 128]
mov r12, qword ptr [rsi - 129]
mov r13, qword ptr [rsi + 305419896]
mov r14, qword ptr [rsi + 2147483647]
mov r15, qword ptr [rsi - 2147483648]
mov rdi, qword ptr [rdi]
mov r8, qword ptr [rdi + 8]
mov r9, qword ptr [rdi - 8]
mov r10, qword ptr [rdi + 127]
mov r11, qword ptr [rdi - 128]
mov r12, qword ptr [rdi + 128]
mov r13, qword ptr [rdi - 129]
mov r14, qword ptr [rdi + 305419896]
mov r15, qword ptr [rdi + 2147483647]
mov rax, qword ptr [rdi - 2147483648]
mov r8, qword ptr [r8]
mov r9, qword ptr [r8 + 8]
mov r10, qword ptr [r8 - 8]
mov r11, qword ptr [r8 + 127]
mov r12, qword ptr [r8 - 128]
mov r13, qword ptr [r8 + 128]
mov r14, qword ptr [r8 - 129]
mov r15, qword ptr [r8 + 305419896]
mov rax, qword ptr [r8 + 2147483647]
mov rcx, qword ptr [r8 - 2147483648]
mov r9, qword ptr [r9]
mov r10, qword ptr [r9 + 8]
mov r11, qword ptr [r9 - 8]
mov r12, qword ptr [r9 + 127]
mov r13, qword ptr [r9 - 128]
mov r14, qword ptr [r9 + 128]
mov r15, qword ptr [r9 - 129]
mov rax, qword ptr [r9 + 305419896]
mov rcx, qword ptr [r9 + 2147483647]
mov rdx, qword ptr [r9 - 2147483648]
mov r10, qword ptr [r10]
mov r11, qword ptr [r10 + 8]
mov r12, qword ptr [r10 - 8]
mov r13, qword ptr [r10 + 127]
mov r14, qword ptr [r10 - 128]
mov r15, qword ptr [r10 + 128]
mov rax, qword ptr [r10 - 129]
mov rcx, qword ptr [r10 + 305419896]
mov rdx, qword ptr [r10 + 2147483647]
mov rbx, qword ptr [r10 - 2147483648]
mov r11, qword ptr [r11]
mov r12, qword ptr [r11 + 8]
mov r13, qword ptr [r11 - 8]
mov r14, qword ptr [r11 + 127]
mov r15, qword ptr [r11 - 128]
mov rax, qword ptr [r11 + 128]
mov rcx, qword ptr [r11 - 129]
mov rdx, qword ptr [r11 + 305419896]
mov rbx, qword ptr [r11 + 2147483647]
mov rsp, qword ptr [r11 - 2147483648]
mov r12, qword ptr [r12]
mov r13, qword ptr [r12 + 8]
mov r14, qword ptr [r12 - 8]
mov r15, qword ptr [r12 + 127]
mov rax, qword ptr [r12 - 128]
mov rcx, qword ptr [r12 + 128]
mov rdx, qword ptr [r12 - 129]
mov rbx, qword ptr [r12 + 305419896]
mov rsp, qword ptr [r12 + 2147483647]
mov rbp, qword ptr [r12 - 2147483648]
mov r13, qword ptr [r13]
mov r14, qword ptr [r13 + 8]
mov r15, qword ptr [r13 - 8]
mov rax, qword ptr [r13 + 127]
mov rcx, qword ptr [r13 - 128]
mov rdx, qword ptr [r13 + 128]
mov rbx, qword ptr [r13 - 129]
mov rsp, qword ptr [r13 + 305419896]
mov rbp, qword ptr [r13 + 2147483647]
mov rsi, qword ptr [r13 - 2147483648]
mov r14, qword ptr [r14]
mov r15, qword ptr [r14 + 8]
mov rax, qword ptr [r14 - 8]
mov rcx, qword ptr [r14 + 127]
mov rdx, qword ptr [r14 - 128]
mov rbx, qword ptr [r14 + 128]
mov rsp, qword ptr [r14 - 129]
mov rbp, qword ptr [r14 + 305419896]
mov rsi, qword ptr [r14 + 2147483647]
mov rdi, qword ptr [r14 - 2147483648]
mov r15, qword ptr [r15]
mov rax, qword ptr [r15 + 8]
mov rcx, qword ptr [r15 - 8]
mov rdx, qword ptr [r15 + 127]
mov rbx, qword ptr [r15 - 128]
mov rsp, qword ptr [r15 + 128]
mov rbp, qword ptr [r15 - 129]
mov rsi, qword ptr [r15 + 305419896]
mov rdi, qword ptr [r15 + 2147483647]
mov r8, qword ptr [r15 - 2147483648]
mov qword ptr [rax], r15
mov qword ptr [rcx + 8], r14
mov qword ptr [rdx - 8], r13
mov qword ptr [rbx + 127], r12
mov qword ptr [rsp - 128], r11
mov qword ptr [rbp + 128], r10
mov qword ptr [rsi - 129], r9
mov qword ptr [rdi + 305419896], r8
mov qword ptr [r8 + 2147483647], rdi
mov qword ptr [r9 - 2147483648], rsi
mov qword ptr [r10], rbp
mov qword ptr [r11 + 8], rsp
mov qword ptr [r12 - 8], rbx
mov qword ptr [r13 + 127], rdx
mov qword ptr [r14 - 128], rcx
mov qword ptr [r15 + 128], rax
mov qword ptr [rsp], rdx
mov qword ptr [rbp], rdx
mov qword ptr [r12], rdx
mov qword ptr [r13], rdx
lea r15, [rax]
lea r14, [rcx + 8]
lea r13, [rdx - 8]
lea r12, [rbx + 127]
lea r11, [rsp - 128]
lea r10, [rbp + 128]
lea r9, [rsi - 129]
lea r8, [rdi + 305419896]
lea rdi, [r8 + 2147483647]
lea rsi, [r9 - 2147483648]
lea rbp, [r10]
lea rsp, [r11 + 8]
lea rbx, [r12 - 8]
lea rdx, [r13 + 127]
lea rcx, [r14 - 128]
lea rax, [r15 + 128]
lea rdx, [rsp]
lea rdx, [rbp]
lea rdx, [r12]
lea rdx, [r13]
add r15, qword ptr [rax]
add r14, qword ptr [rcx + 8]
add r13, qword ptr [rdx - 8]
add r12, qword ptr [rbx + 127]
add r11, qword ptr [rsp - 128]
add r10, qword ptr [rbp + 128]
add r9, qword ptr [rsi - 129]
add r8, qword ptr [rdi + 305419896]
add rdi, qword ptr [r8 + 2147483647]
add rsi, qword ptr [r9 - 2147483648]
add rbp, qword ptr [r10]
add rsp, qword ptr [r11 + 8]
add rbx, qword ptr [r12 - 8]
add rdx, qword ptr [r13 + 127]
add rcx, qword ptr [r14 - 128]
add rax, qword ptr [r15 + 128]
add rdx, qword ptr [rsp]
add rdx, qword ptr [rbp]
add rdx, qword ptr [r12]
add rdx, qword ptr [r13]
or r15, qword ptr [rax]
or r14, qword ptr [rcx + 8]
or r13, qword ptr [rdx - 8]
or r12, qword ptr [rbx + 127]
or r11, qword ptr [rsp - 128]
or r10, qword ptr [rbp + 128]
or r9, qword ptr [rsi - 129]
or r8, qword ptr [rdi + 305419896]
or rdi, qword ptr [r8 + 2147483647]
or rsi, qword ptr [r9 - 2147483648]
or rbp, qword ptr [r10]
or rsp, qword ptr [r11 + 8]
or rbx, qword ptr [r12 - 8]
or rdx, qword ptr [r13 + 127]
or rcx, qword ptr [r14 - 128]
or rax, qword ptr [r15 + 128]
or rdx, qword ptr [rsp]
or rdx, qword ptr [rbp]
or rdx, qword ptr [r12]
or rdx, qword ptr [r13]
adc r15, qword ptr [rax]
adc r14, qword ptr [rcx + 8]
adc r13, qword ptr [rdx - 8]
adc r12, qword ptr [rbx + 127]
adc r11, qword ptr [rsp - 128]
adc r10, qword ptr [rbp + 128]
adc r9, qword ptr [rsi - 129]
adc r8, qword ptr [rdi + 305419896]
adc rdi, qword ptr [r8 + 2147483647]
adc rsi, qword ptr [r9 - 2147483648]
adc rbp, qword ptr [r10]
adc rsp, qword ptr [r11 + 8]
adc rbx, qword ptr [r12 - 8]
adc rdx, qword ptr [r13 + 127]
adc rcx, qword ptr [r14 - 128]
adc rax, qword ptr [r15 + 128]
adc rdx, qword ptr [rsp]
adc rdx, qword ptr [rbp]
adc rdx, qword ptr [r12]
adc rdx, qword ptr [r13]
sbb r15, qword ptr [rax]
sbb r14, qword ptr [rcx + 8]
sbb r13, qword ptr [rdx - 8]
sbb r12, qword ptr [rbx + 127]
sbb r11, qword ptr [rsp - 128]
sbb r10, qword ptr [rbp + 128]
sbb r9, qword ptr [rsi - 129]
sbb r8, qword ptr [rdi + 305419896]
sbb rdi, qword ptr [r8 + 2147483647]
sbb rsi, qword ptr [r9 - 2147483648]
sbb rbp, qword ptr [r10]
sbb rsp, qword ptr [r11 + 8]
sbb rbx, qword ptr [r12 - 8]
sbb rdx, qword ptr [r13 + 127]
sbb rcx, qword ptr [r14 - 128]
sbb rax, qword ptr [r15 + 128]
sbb rdx, qword ptr [rsp]
sbb rdx, qword ptr [rbp]
sbb rdx, qword ptr [r12]
sbb rdx, qword ptr [r13]
and r15, qword ptr [rax]
and r14, qword ptr [rcx + 8]
and r13, qword ptr [rdx - 8]
and r12, qword ptr [rbx + 127]
and r11, qword ptr [rsp - 128]
and r10, qword ptr [rbp + 128]
and r9, qword ptr [rsi - 129]
and r8, qword ptr [rdi + 305419896]
and rdi, qword ptr [r8 + 2147483647]
and rsi, qword ptr [r9 - 2147483648]
and rbp, qword ptr [r10]
and rsp, qword ptr [r11 + 8]
and rbx, qword ptr [r12 - 8]
and rdx, qword ptr [r13 + 127]
and rcx, qword ptr [r14 - 128]
and rax, qword ptr [r15 + 128]
and rdx, qword ptr [rsp]
and rdx, qword ptr [rbp]
and rdx, qword ptr [r12]
and rdx, qword ptr [r13]
sub r15, qword ptr [rax]
sub r14, qword ptr [rcx + 8]
sub r13, qword ptr [rdx - 8]
sub r12, qword ptr [rbx + 127]
sub r11, qword ptr [rsp - 128]
sub r10, qword ptr [rbp + 128]
sub r9, qword ptr [rsi - 129]
sub r8, qword ptr [rdi + 305419896]
sub rdi, qword ptr [r8 + 2147483647]
sub rsi, qword ptr [r9 - 2147483648]
sub rbp, qword ptr [r10]
sub rsp, qword ptr [r11 + 8]
sub rbx, qword ptr [r12 - 8]
sub rdx, qword ptr [r13 + 127]
sub rcx, qword ptr [r14 - 128]
sub rax, qword ptr [r15 + 128]
sub rdx, qword ptr [rsp]
sub rdx, qword ptr [rbp]
sub rdx, qword ptr [r12]
sub rdx, qword ptr [r13]
xor r15, qword ptr [rax]
xor r14, qword ptr [rcx + 8]
xor r13, qword ptr [rdx - 8]
xor r12, qword ptr [rbx + 127]
xor r11, qword ptr [rsp - 128]
xor r10, qword ptr [rbp + 128]
xor r9, qword ptr [rsi - 129]
xor r8, qword ptr [rdi + 305419896]
xor rdi, qword ptr [r8 + 2147483647]
xor rsi, qword ptr [r9 - 2147483648]
xor rbp, qword ptr [r10]
xor rsp, qword ptr [r11 + 8]
xor rbx, qword ptr [r12 - 8]
xor rdx, qword ptr [r13 + 127]
xor rcx, qword ptr [r14 - 128]
xor rax, qword ptr [r15 + 128]
xor rdx, qword ptr [rsp]
xor rdx, qword ptr [rbp]
xor rdx, qword ptr [r12]
xor rdx, qword ptr [r13]
cmp r15, qword ptr [rax]
cmp r14, qword ptr [rcx + 8]
cmp r13, qword ptr [rdx - 8]
cmp r12, qword ptr [rbx + 127]
cmp r11, qword ptr [rsp - 128]
cmp r10, qword ptr [rbp + 128]
cmp r9, qword ptr [rsi - 129]
cmp r8, qword ptr [rdi + 305419896]
cmp rdi, qword ptr [r8 + 2147483647]
cmp rsi, qword ptr [r9 - 2147483648]
cmp rbp, qword ptr [r10]
cmp rsp, qword ptr [r11 + 8]
cmp rbx, qword ptr [r12 - 8]
cmp rdx, qword ptr [r13 + 127]
cmp rcx, qword ptr [r14 - 128]
cmp rax, qword ptr [r15 + 128]
cmp rdx, qword ptr [rsp]
cmp rdx, qword ptr [rbp]
cmp rdx, qword ptr [r12]
cmp rdx, qword ptr [r13]
test r15, qword ptr [rax]
test r14, qword ptr [rcx + 8]
test r13, qword ptr [rdx - 8]
test r12, qword ptr [rbx + 127]
test r11, qword ptr [rsp - 128]
test r10, qword ptr [rbp + 128]
test r9, qword ptr [rsi - 129]
test r8, qword ptr [rdi + 305419896]
test rdi, qword ptr [r8 + 2147483647]
test rsi, qword ptr [r9 - 2147483648]
test rbp, qword ptr [r10]
test rsp, qword ptr [r11 + 8]
test rbx, qword ptr [r12 - 8]
test rdx, qword ptr [r13 + 127]
test rcx, qword ptr [r14 - 128]
test rax, qword ptr [r15 + 128]
test rdx, qword ptr [rsp]
test rdx, qword ptr [rbp]
test rdx, qword ptr [r12]
test rdx, qword ptr [r13]
imul r15, qword ptr [rax]
imul r14, qword ptr [rcx + 8]
imul r13, qword ptr [rdx - 8]
imul r12, qword ptr [rbx + 127]
imul r11, qword ptr [rsp - 128]
imul r10, qword ptr [rbp + 128]
imul r9, qword ptr [rsi - 129]
imul r8, qword ptr [rdi + 305419896]
imul rdi, qword ptr [r8 + 2147483647]
imul rsi, qword ptr [r9 - 2147483648]
imul rbp, qword ptr [r10]
imul rsp, qword ptr [r11 + 8]
imul rbx, qword ptr [r12 - 8]
imul rdx, qword ptr [r13 + 127]
imul rcx, qword ptr [r14 - 128]
imul rax, qword ptr [r15 + 128]
imul rdx, qword ptr [rsp]
imul rdx, qword ptr [rbp]
imul rdx, qword ptr [r12]
imul rdx, qword ptr [r13]
movzx r15, byte ptr [rax]
movzx r14, byte ptr [rcx + 8]
movzx r13, byte ptr [rdx - 8]
movzx r12, byte ptr [rbx + 127]
movzx r11, byte ptr [rsp - 128]
movzx r10, byte ptr [rbp + 128]
movzx r9, byte ptr [rsi - 129]
movzx r8, byte ptr [rdi + 305419896]
movzx rdi, byte ptr [r8 + 2147483647]
movzx rsi, byte ptr [r9 - 2147483648]
movzx rbp, byte ptr [r10]
movzx rsp, byte ptr [r11 + 8]
movzx rbx, byte ptr [r12 - 8]
movzx rdx, byte ptr [r13 + 127]
movzx rcx, byte ptr [r14 - 128]
movzx rax, byte ptr [r15 + 128]
movzx rdx, byte ptr [rsp]
movzx rdx, byte ptr [rbp]
movzx rdx, byte ptr [r12]
movzx rdx, byte ptr [r13]
idiv qword ptr [rax]
idiv qword ptr [rcx + 8]
idiv qword ptr [rdx - 8]
idiv qword ptr [rbx + 127]
idiv qword ptr [rsp - 128]
idiv qword ptr [rbp + 128]
idiv qword ptr [rsi - 129]
idiv qword ptr [rdi + 305419896]
idiv qword ptr [r8 + 2147483647]
idiv qword ptr [r9 - 2147483648]
idiv qword ptr [r10]
idiv qword ptr [r11 + 8]
idiv qword ptr [r12 - 8]
idiv qword ptr [r13 + 127]
idiv qword ptr [r14 - 128]
idiv qword ptr [r15 + 128]
idiv qword ptr [rsp]
idiv qword ptr [rbp]
idiv qword ptr [r12]
idiv qword ptr [r13]
mov r15d, dword ptr [rax]
mov r14d, dword ptr [rcx + 8]
mov r13d, dword ptr [rdx - 8]
mov r12d, dword ptr [rbx + 127]
mov r11d, dword ptr [rsp - 128]
mov r10d, dword ptr [rbp + 128]
mov r9d, dword ptr [rsi - 129]
mov r8d, dword ptr [rdi + 305419896]
mov edi, dword ptr [r8 + 2147483647]
mov esi, dword ptr [r9 - 2147483648]
mov ebp, dword ptr [r10]
mov esp, dword ptr [r11 + 8]
mov ebx, dword ptr [r12 - 8]
mov edx, dword ptr [r13 + 127]
mov ecx, dword ptr [r14 - 128]
mov eax, dword ptr [r15 + 128]
mov edx, dword ptr [rsp]
mov edx, dword ptr [rbp]
mov edx, dword ptr [r12]
mov edx, dword ptr [r13]
movsxd r15, dword ptr [rax]
movsxd r14, dword ptr [rcx + 8]
movsxd r13, dword ptr [rdx - 8]
movsxd r12, dword ptr [rbx + 127]
movsxd r11, dword ptr [rsp - 128]
movsxd r10, dword ptr [rbp + 128]
movsxd r9, dword ptr [rsi - 129]
movsxd r8, dword ptr [rdi + 305419896]
movsxd rdi, dword ptr [r8 + 2147483647]
movsxd rsi, dword ptr [r9 - 2147483648]
movsxd rbp, dword ptr [r10]
movsxd rsp, dword ptr [r11 + 8]
movsxd rbx, dword ptr [r12 - 8]
movsxd rdx, dword ptr [r13 + 127]
movsxd rcx, dword ptr [r14 - 128]
movsxd rax, dword ptr [r15 + 128]
movsxd rdx, dword ptr [rsp]
movsxd rdx, dword ptr [rbp]
movsxd rdx, dword ptr [r12]
movsxd rdx, dword ptr [r13]
movzx r15, word ptr [rax]
movzx r14, word ptr [rcx + 8]
movzx r13, word ptr [rdx - 8]
movzx r12, word ptr [rbx + 127]
movzx r11, word ptr [rsp - 128]
movzx r10, word ptr [rbp + 128]
movzx r9, word ptr [rsi - 129]
movzx r8, word ptr [rdi + 305419896]
movzx rdi, word ptr [r8 + 2147483647]
movzx rsi, word ptr [r9 - 2147483648]
movzx rbp, word ptr [r10]
movzx rsp, word ptr [r11 + 8]
movzx rbx, word ptr [r12 - 8]
movzx rdx, word ptr [r13 + 127]
movzx rcx, word ptr [r14 - 128]
movzx rax, word ptr [r15 + 128]
movzx rdx, word ptr [rsp]
movzx rdx, word ptr [rbp]
movzx rdx, word ptr [r12]
movzx rdx, word ptr [r13]
movsx r15, byte ptr [rax]
movsx r14, byte ptr [rcx + 8]
movsx r13, byte ptr [rdx - 8]
movsx r12, byte ptr [rbx + 127]
movsx r11, byte ptr [rsp - 128]
movsx r10, byte ptr [rbp + 128]
movsx r9, byte ptr [rsi - 129]
movsx r8, byte ptr [rdi + 305419896]
movsx rdi, byte ptr [r8 + 2147483647]
movsx rsi, byte ptr [r9 - 2147483648]
movsx rbp, byte ptr [r10]
movsx rsp, byte ptr [r11 + 8]
movsx rbx, byte ptr [r12 - 8]
movsx rdx, byte ptr [r13 + 127]
movsx rcx, byte ptr [r14 - 128]
movsx rax, byte ptr [r15 + 128]
movsx rdx, byte ptr [rsp]
movsx rdx, byte ptr [rbp]
movsx rdx, byte ptr [r12]
movsx rdx, byte ptr [r13]
movsx r15, word ptr [rax]
movsx r14, word ptr [rcx + 8]
movsx r13, word ptr [rdx - 8]
movsx r12, word ptr [rbx + 127]
movsx r11, word ptr [rsp - 128]
movsx r10, word ptr [rbp + 128]
movsx r9, word ptr [rsi - 129]
movsx r8, word ptr [rdi + 305419896]
movsx rdi, word ptr [r8 + 2147483647]
movsx rsi, word ptr [r9 - 2147483648]
movsx rbp, word ptr [r10]
movsx rsp, word ptr [r11 + 8]
movsx rbx, word ptr [r12 - 8]
movsx rdx, word ptr [r13 + 127]
movsx rcx, word ptr [r14 - 128]
movsx rax, word ptr [r15 + 128]
movsx rdx, word ptr [rsp]
movsx rdx, word ptr [rbp]
movsx rdx, word ptr [r12]
movsx rdx, word ptr [r13]
mov dword ptr [rax], r15d
mov dword ptr [rcx + 8], r14d
mov dword ptr [rdx - 8], r13d
mov dword ptr [rbx + 127], r12d
mov dword ptr [rsp - 128], r11d
mov dword ptr [rbp + 128], r10d
mov dword ptr [rsi - 129], r9d
mov dword ptr [rdi + 305419896], r8d
mov dword ptr [r8 + 2147483647], edi
mov dword ptr [r9 - 2147483648], esi
mov dword ptr [r10], ebp
mov dword ptr [r11 + 8], esp
mov dword ptr [r12 - 8], ebx
mov dword ptr [r13 + 127], edx
mov dword ptr [r14 - 128], ecx
mov dword ptr [r15 + 128], eax
mov dword ptr [rsp], edx
mov dword ptr [rbp], edx
mov dword ptr [r12], edx
mov dword ptr [r13], edx
mov word ptr [rax], r15w
mov word ptr [rcx + 8], r14w
mov word ptr [rdx - 8], r13w
mov word ptr [rbx + 127], r12w
mov word ptr [rsp - 128], r11w
mov word ptr [rbp + 128], r10w
mov word ptr [rsi - 129], r9w
mov word ptr [rdi + 305419896], r8w
mov word ptr [r8 + 2147483647], di
mov word ptr [r9 - 2147483648], si
mov word ptr [r10], bp
mov word ptr [r11 + 8], sp
mov word ptr [r12 - 8], bx
mov word ptr [r13 + 127], dx
mov word ptr [r14 - 128], cx
mov word ptr [r15 + 128], ax
mov word ptr [rsp], dx
mov word ptr [rbp], dx
mov word ptr [r12], dx
mov word ptr [r13], dx
mov byte ptr [rax], r15b
mov byte ptr [rcx + 8], r14b
mov byte ptr [rdx - 8], r13b
mov byte ptr [rbx + 127], r12b
mov byte ptr [rsp - 128], r11b
mov byte ptr [rbp + 128], r10b
mov byte ptr [rsi - 129], r9b
mov byte ptr [rdi + 305419896], r8b
mov byte ptr [r8 + 2147483647], dil
mov byte ptr [r9 - 2147483648], sil
mov byte ptr [r10], bpl
mov byte ptr [r11 + 8], spl
mov byte ptr [r12 - 8], bl
mov byte ptr [r13 + 127], dl
mov byte ptr [r14 - 128], cl
mov byte ptr [r15 + 128], al
mov byte ptr [rsp], dl
mov byte ptr [rbp], dl
mov byte ptr [r12], dl
mov byte ptr [r13], dl
add qword ptr [rax], r15
add qword ptr [rcx + 8], r14
add qword ptr [rdx - 8], r13
add qword ptr [rbx + 127], r12
add qword ptr [rsp - 128], r11
add qword ptr [rbp + 128], r10
add qword ptr [rsi - 129], r9
add qword ptr [rdi + 305419896], r8
add qword ptr [r8 + 2147483647], rdi
add qword ptr [r9 - 2147483648], rsi
add qword ptr [r10], rbp
add qword ptr [r11 + 8], rsp
add qword ptr [r12 - 8], rbx
add qword ptr [r13 + 127], rdx
add qword ptr [r14 - 128], rcx
add qword ptr [r15 + 128], rax
add qword ptr [rsp], rdx
add qword ptr [rbp], rdx
add qword ptr [r12], rdx
add qword ptr [r13], rdx
or qword ptr [rax], r15
or qword ptr [rcx + 8], r14
or qword ptr [rdx - 8], r13
or qword ptr [rbx + 127], r12
or qword ptr [rsp - 128], r11
or qword ptr [rbp + 128], r10
or qword ptr [rsi - 129], r9
or qword ptr [rdi + 305419896], r8
or qword ptr [r8 + 2147483647], rdi
or qword ptr [r9 - 2147483648], rsi
or qword ptr [r10], rbp
or qword ptr [r11 + 8], rsp
or qword ptr [r12 - 8], rbx
or qword ptr [r13 + 127], rdx
or qword ptr [r14 - 128], rcx
or qword ptr [r15 + 128], rax
or qword ptr [rsp], rdx
or qword ptr [rbp], rdx
or qword ptr [r12], rdx
or qword ptr [r13], rdx
adc qword ptr [rax], r15
adc qword ptr [rcx + 8], r14
adc qword ptr [rdx - 8], r13
adc qword ptr [rbx + 127], r12
adc qword ptr [rsp - 128], r11
adc qword ptr [rbp + 128], r10
adc qword ptr [rsi - 129], r9
adc qword ptr [rdi + 305419896], r8
adc qword ptr [r8 + 2147483647], rdi
adc qword ptr [r9 - 2147483648], rsi
adc qword ptr [r10], rbp
adc qword ptr [r11 + 8], rsp
adc qword ptr [r12 - 8], rbx
adc qword ptr [r13 + 127], rdx
adc qword ptr [r14 - 128], rcx
adc qword ptr [r15 + 128], rax
adc qword ptr [rsp], rdx
adc qword ptr [rbp], rdx
adc qword ptr [r12], rdx
adc qword ptr [r13], rdx
sbb qword ptr [rax], r15
sbb qword ptr [rcx + 8], r14
sbb qword ptr [rdx - 8], r13
sbb qword ptr [rbx + 127], r12
sbb qword ptr [rsp - 128], r11
sbb qword ptr [rbp + 128], r10
sbb qword ptr [rsi - 129], r9
sbb qword ptr [rdi + 305419896], r8
sbb qword ptr [r8 + 2147483647], rdi
sbb qword ptr [r9 - 2147483648], rsi
sbb qword ptr [r10], rbp
sbb qword ptr [r11 + 8], rsp
sbb qword ptr [r12 - 8], rbx
sbb qword ptr [r13 + 127], rdx
sbb qword ptr [r14 - 128], rcx
sbb qword ptr [r15 + 128], rax
sbb qword ptr [rsp], rdx
sbb qword ptr [rbp], rdx
sbb qword ptr [r12], rdx
sbb qword ptr [r13], rdx
and qword ptr [rax], r15
and qword ptr [rcx + 8], r14
and qword ptr [rdx - 8], r13
and qword ptr [rbx + 127], r12
and qword ptr [rsp - 128], r11
and qword ptr [rbp + 128], r10
and qword ptr [rsi - 129], r9
and qword ptr [rdi + 305419896], r8
and qword ptr [r8 + 2147483647], rdi
and qword ptr [r9 - 2147483648], rsi
and qword ptr [r10], rbp
and qword ptr [r11 + 8], rsp
and qword ptr [r12 - 8], rbx
and qword ptr [r13 + 127], rdx
and qword ptr [r14 - 128], rcx
and qword ptr [r15 + 128], rax
and qword ptr [rsp], rdx
and qword ptr [rbp], rdx
and qword ptr [r12], rdx
and qword ptr [r13], rdx
sub qword ptr [rax], r15
sub qword ptr [rcx + 8], r14
sub qword ptr [rdx - 8], r13
sub qword ptr [rbx + 127], r12
sub qword ptr [rsp - 128], r11
sub qword ptr [rbp + 128], r10
sub qword ptr [rsi - 129], r9
sub qword ptr [rdi + 305419896], r8
sub qword ptr [r8 + 2147483647], rdi
sub qword ptr [r9 - 2147483648], rsi
sub qword ptr [r10], rbp
sub qword ptr [r11 + 8], rsp
sub qword ptr [r12 - 8], rbx
sub qword ptr [r13 + 127], rdx
sub qword ptr [r14 - 128], rcx
sub qword ptr [r15 + 128], rax
sub qword ptr [rsp], rdx
sub qword ptr [rbp], rdx
sub qword ptr [r12], rdx
sub qword ptr [r13], rdx
xor qword ptr [rax], r15
xor qword ptr [rcx + 8], r14
xor qword ptr [rdx - 8], r13
xor qword ptr [rbx + 127], r12
xor qword ptr [rsp - 128], r11
xor qword ptr [rbp + 128], r10
xor qword ptr [rsi - 129], r9
xor qword ptr [rdi + 305419896], r8
xor qword ptr [r8 + 2147483647], rdi
xor qword ptr [r9 - 2147483648], rsi
xor qword ptr [r10], rbp
xor qword ptr [r11 + 8], rsp
xor qword ptr [r12 - 8], rbx
xor qword ptr [r13 + 127], rdx
xor qword ptr [r14 - 128], rcx
xor qword ptr [r15 + 128], rax
xor qword ptr [rsp], rdx
xor qword ptr [rbp], rdx
xor qword ptr [r12], rdx
xor qword ptr [r13], rdx
cmp qword ptr [rax], r15
cmp qword ptr [rcx + 8], r14
cmp qword ptr [rdx - 8], r13
cmp qword ptr [rbx + 127], r12
cmp qword ptr [rsp - 128], r11
cmp qword ptr [rbp + 128], r10
cmp qword ptr [rsi - 129], r9
cmp qword ptr [rdi + 305419896], r8
cmp qword ptr [r8 + 2147483647], rdi
cmp qword ptr [r9 - 2147483648], rsi
cmp qword ptr [r10], rbp
cmp qword ptr [r11 + 8], rsp
cmp qword ptr [r12 - 8], rbx
cmp qword ptr [r13 + 127], rdx
cmp qword ptr [r14 - 128], rcx
cmp qword ptr [r15 + 128], rax
cmp qword ptr [rsp], rdx
cmp qword ptr [rbp], rdx
cmp qword ptr [r12], rdx
cmp qword ptr [r13], rdx
lock add qword ptr [rax], r15
lock add qword ptr [rcx + 8], r14
lock add qword ptr [rdx - 8], r13
lock add qword ptr [rbx + 127], r12
lock add qword ptr [rsp - 128], r11
lock add qword ptr [rbp + 128], r10
lock add qword ptr [rsi - 129], r9
lock add qword ptr [rdi + 305419896], r8
lock add qword ptr [r8 + 2147483647], rdi
lock add qword ptr [r9 - 2147483648], rsi
lock add qword ptr [r10], rbp
lock add qword ptr [r11 + 8], rsp
lock add qword ptr [r12 - 8], rbx
lock add qword ptr [r13 + 127], rdx
lock add qword ptr [r14 - 128], rcx
lock add qword ptr [r15 + 128], rax
lock add qword ptr [rsp], rdx
lock add qword ptr [rbp], rdx
lock add qword ptr [r12], rdx
lock add qword ptr [r13], rdx
lock sub qword ptr [rax], r15
lock sub qword ptr [rcx + 8], r14
lock sub qword ptr [rdx - 8], r13
lock sub qword ptr [rbx + 127], r12
lock sub qword ptr [rsp - 128], r11
lock sub qword ptr [rbp + 128], r10
lock sub qword ptr [rsi - 129], r9
lock sub qword ptr [rdi + 305419896], r8
lock sub qword ptr [r8 + 2147483647], rdi
lock sub qword ptr [r9 - 2147483648], rsi
lock sub qword ptr [r10], rbp
lock sub qword ptr [r11 + 8], rsp
lock sub qword ptr [r12 - 8], rbx
lock sub qword ptr [r13 + 127], rdx
lock sub qword ptr [r14 - 128], rcx
lock sub qword ptr [r15 + 128], rax
lock sub qword ptr [rsp], rdx
lock sub qword ptr [rbp], rdx
lock sub qword ptr [r12], rdx
lock sub qword ptr [r13], rdx
lock xadd qword ptr [rax], r15
lock xadd qword ptr [rcx + 8], r14
lock xadd qword ptr [rdx - 8], r13
lock xadd qword ptr [rbx + 127], r12
lock xadd qword ptr [rsp - 128], r11
lock xadd qword ptr [rbp + 128], r10
lock xadd qword ptr [rsi - 129], r9
lock xadd qword ptr [rdi + 305419896], r8
lock xadd qword ptr [r8 + 2147483647], rdi
lock xadd qword ptr [r9 - 2147483648], rsi
lock xadd qword ptr [r10], rbp
lock xadd qword ptr [r11 + 8], rsp
lock xadd qword ptr [r12 - 8], rbx
lock xadd qword ptr [r13 + 127], rdx
lock xadd qword ptr [r14 - 128], rcx
lock xadd qword ptr [r15 + 128], rax
lock xadd qword ptr [rsp], rdx
lock xadd qword ptr [rbp], rdx
lock xadd qword ptr [r12], rdx
lock xadd qword ptr [r13], rdx
lock cmpxchg qword ptr [rax], r15
lock cmpxchg qword ptr [rcx + 8], r14
lock cmpxchg qword ptr [rdx - 8], r13
lock cmpxchg qword ptr [rbx + 127], r12
lock cmpxchg qword ptr [rsp - 128], r11
lock cmpxchg qword ptr [rbp + 128], r10
lock cmpxchg qword ptr [rsi - 129], r9
lock cmpxchg qword ptr [rdi + 305419896], r8
lock cmpxchg qword ptr [r8 + 2147483647], rdi
lock cmpxchg qword ptr [r9 - 2147483648], rsi
lock cmpxchg qword ptr [r10], rbp
lock cmpxchg qword ptr [r11 + 8], rsp
lock cmpxchg qword ptr [r12 - 8], rbx
lock cmpxchg qword ptr [r13 + 127], rdx
lock cmpxchg qword ptr [r14 - 128], rcx
lock cmpxchg qword ptr [r15 + 128], rax
lock cmpxchg qword ptr [rsp], rdx
lock cmpxchg qword ptr [rbp], rdx
lock cmpxchg qword ptr [r12], rdx
lock cmpxchg qword ptr [r13], rdx
xchg qword ptr [rax], r15
xchg qword ptr [rcx + 8], r14
xchg qword ptr [rdx - 8], r13
xchg qword ptr [rbx + 127], r12
xchg qword ptr [rsp - 128], r11
xchg qword ptr [rbp + 128], r10
xchg qword ptr [rsi - 129], r9
xchg qword ptr [rdi + 305419896], r8
xchg qword ptr [r8 + 2147483647], rdi
xchg qword ptr [r9 - 2147483648], rsi
xchg qword ptr [r10], rbp
xchg qword ptr [r11 + 8], rsp
xchg qword ptr [r12 - 8], rbx
xchg qword ptr [r13 + 127], rdx
xchg qword ptr [r14 - 128], rcx
xchg qword ptr [r15 + 128], rax
xchg qword ptr [rsp], rdx
xchg qword ptr [rbp], rdx
xchg qword ptr [r12], rdx
xchg qword ptr [r13], rdx
lock xadd dword ptr [rax], r15d
lock xadd dword ptr [rcx + 8], r14d
lock xadd dword ptr [rdx - 8], r13d
lock xadd dword ptr [rbx + 127], r12d
lock xadd dword ptr [rsp - 128], r11d
lock xadd dword ptr [rbp + 128], r10d
lock xadd dword ptr [rsi - 129], r9d
lock xadd dword ptr [rdi + 305419896], r8d
lock xadd dword ptr [r8 + 2147483647], edi
lock xadd dword ptr [r9 - 2147483648], esi
lock xadd dword ptr [r10], ebp
lock xadd dword ptr [r11 + 8], esp
lock xadd dword ptr [r12 - 8], ebx
lock xadd dword ptr [r13 + 127], edx
lock xadd dword ptr [r14 - 128], ecx
lock xadd dword ptr [r15 + 128], eax
lock xadd dword ptr [rsp], edx
lock xadd dword ptr [rbp], edx
lock xadd dword ptr [r12], edx
lock xadd dword ptr [r13], edx
lock xadd word ptr [rax], r15w
lock xadd word ptr [rcx + 8], r14w
lock xadd word ptr [rdx - 8], r13w
lock xadd word ptr [rbx + 127], r12w
lock xadd word ptr [rsp - 128], r11w
lock xadd word ptr [rbp + 128], r10w
lock xadd word ptr [rsi - 129], r9w
lock xadd word ptr [rdi + 305419896], r8w
lock xadd word ptr [r8 + 2147483647], di
lock xadd word ptr [r9 - 2147483648], si
lock xadd word ptr [r10], bp
lock xadd word ptr [r11 + 8], sp
lock xadd word ptr [r12 - 8], bx
lock xadd word ptr [r13 + 127], dx
lock xadd word ptr [r14 - 128], cx
lock xadd word ptr [r15 + 128], ax
lock xadd word ptr [rsp], dx
lock xadd word ptr [rbp], dx
lock xadd word ptr [r12], dx
lock xadd word ptr [r13], dx
lock xadd byte ptr [rax], r15b
lock xadd byte ptr [rcx + 8], r14b
lock xadd byte ptr [rdx - 8], r13b
lock xadd byte ptr [rbx + 127], r12b
lock xadd byte ptr [rsp - 128], r11b
lock xadd byte ptr [rbp + 128], r10b
lock xadd byte ptr [rsi - 129], r9b
lock xadd byte ptr [rdi + 305419896], r8b
lock xadd byte ptr [r8 + 2147483647], dil
lock xadd byte ptr [r9 - 2147483648], sil
lock xadd byte ptr [r10], bpl
lock xadd byte ptr [r11 + 8], spl
lock xadd byte ptr [r12 - 8], bl
lock xadd byte ptr [r13 + 127], dl
lock xadd byte ptr [r14 - 128], cl
lock xadd byte ptr [r15 + 128], al
lock xadd byte ptr [rsp], dl
lock xadd byte ptr [rbp], dl
lock xadd byte ptr [r12], dl
lock xadd byte ptr [r13], dl
lock cmpxchg dword ptr [rax], r15d
lock cmpxchg dword ptr [rcx + 8], r14d
lock cmpxchg dword ptr [rdx - 8], r13d
lock cmpxchg dword ptr [rbx + 127], r12d
lock cmpxchg dword ptr [rsp - 128], r11d
lock cmpxchg dword ptr [rbp + 128], r10d
lock cmpxchg dword ptr [rsi - 129], r9d
lock cmpxchg dword ptr [rdi + 305419896], r8d
lock cmpxchg dword ptr [r8 + 2147483647], edi
lock cmpxchg dword ptr [r9 - 2147483648], esi
lock cmpxchg dword ptr [r10], ebp
lock cmpxchg dword ptr [r11 + 8], esp
lock cmpxchg dword ptr [r12 - 8], ebx
lock cmpxchg dword ptr [r13 + 127], edx
lock cmpxchg dword ptr [r14 - 128], ecx
lock cmpxchg dword ptr [r15 + 128], eax
lock cmpxchg dword ptr [rsp], edx
lock cmpxchg dword ptr [rbp], edx
lock cmpxchg dword ptr [r12], edx
lock cmpxchg dword ptr [r13], edx
lock cmpxchg word ptr [rax], r15w
lock cmpxchg word ptr [rcx + 8], r14w
lock cmpxchg word ptr [rdx - 8], r13w
lock cmpxchg word ptr [rbx + 127], r12w
lock cmpxchg word ptr [rsp - 128], r11w
lock cmpxchg word ptr [rbp + 128], r10w
lock cmpxchg word ptr [rsi - 129], r9w
lock cmpxchg word ptr [rdi + 305419896], r8w
lock cmpxchg word ptr [r8 + 2147483647], di
lock cmpxchg word ptr [r9 - 2147483648], si
lock cmpxchg word ptr [r10], bp
lock cmpxchg word ptr [r11 + 8], sp
lock cmpxchg word ptr [r12 - 8], bx
lock cmpxchg word ptr [r13 + 127], dx
lock cmpxchg word ptr [r14 - 128], cx
lock cmpxchg word ptr [r15 + 128], ax
lock cmpxchg word ptr [rsp], dx
lock cmpxchg word ptr [rbp], dx
lock cmpxchg word ptr [r12], dx
lock cmpxchg word ptr [r13], dx
lock cmpxchg byte ptr [rax], r15b
lock cmpxchg byte ptr [rcx + 8], r14b
lock cmpxchg byte ptr [rdx - 8], r13b
lock cmpxchg byte ptr [rbx + 127], r12b
lock cmpxchg byte ptr [rsp - 128], r11b
lock cmpxchg byte ptr [rbp + 128], r10b
lock cmpxchg byte ptr [rsi - 129], r9b
lock cmpxchg byte ptr [rdi + 305419896], r8b
lock cmpxchg byte ptr [r8 + 2147483647], dil
lock cmpxchg byte ptr [r9 - 2147483648], sil
lock cmpxchg byte ptr [r10], bpl
lock cmpxchg byte ptr [r11 + 8], spl
lock cmpxchg byte ptr [r12 - 8], bl
lock cmpxchg byte ptr [r13 + 127], dl
lock cmpxchg byte ptr [r14 - 128], cl
lock cmpxchg byte ptr [r15 + 128], al
lock cmpxchg byte ptr [rsp], dl
lock cmpxchg byte ptr [rbp], dl
lock cmpxchg byte ptr [r12], dl
lock cmpxchg byte ptr [r13], dl
xchg dword ptr [rax], r15d
xchg dword ptr [rcx + 8], r14d
xchg dword ptr [rdx - 8], r13d
xchg dword ptr [rbx + 127], r12d
xchg dword ptr [rsp - 128], r11d
xchg dword ptr [rbp + 128], r10d
xchg dword ptr [rsi - 129], r9d
xchg dword ptr [rdi + 305419896], r8d
xchg dword ptr [r8 + 2147483647], edi
xchg dword ptr [r9 - 2147483648], esi
xchg dword ptr [r10], ebp
xchg dword ptr [r11 + 8], esp
xchg dword ptr [r12 - 8], ebx
xchg dword ptr [r13 + 127], edx
xchg dword ptr [r14 - 128], ecx
xchg dword ptr [r15 + 128], eax
xchg dword ptr [rsp], edx
xchg dword ptr [rbp], edx
xchg dword ptr [r12], edx
xchg dword ptr [r13], edx
xchg word ptr [rax], r15w
xchg word ptr [rcx + 8], r14w
xchg word ptr [rdx - 8], r13w
xchg word ptr [rbx + 127], r12w
xchg word ptr [rsp - 128], r11w
xchg word ptr [rbp + 128], r10w
xchg word ptr [rsi - 129], r9w
xchg word ptr [rdi + 305419896], r8w
xchg word ptr [r8 + 2147483647], di
xchg word ptr [r9 - 2147483648], si
xchg word ptr [r10], bp
xchg word ptr [r11 + 8], sp
xchg word ptr [r12 - 8], bx
xchg word ptr [r13 + 127], dx
xchg word ptr [r14 - 128], cx
xchg word ptr [r15 + 128], ax
xchg word ptr [rsp], dx
xchg word ptr [rbp], dx
xchg word ptr [r12], dx
xchg word ptr [r13], dx
xchg byte ptr [rax], r15b
xchg byte ptr [rcx + 8], r14b
xchg byte ptr [rdx - 8], r13b
xchg byte ptr [rbx + 127], r12b
xchg byte ptr [rsp - 128], r11b
xchg byte ptr [rbp + 128], r10b
xchg byte ptr [rsi - 129], r9b
xchg byte ptr [rdi + 305419896], r8b
xchg byte ptr [r8 + 2147483647], dil
xchg byte ptr [r9 - 2147483648], sil
xchg byte ptr [r10], bpl
xchg byte ptr [r11 + 8], spl
xchg byte ptr [r12 - 8], bl
xchg byte ptr [r13 + 127], dl
xchg byte ptr [r14 - 128], cl
xchg byte ptr [r15 + 128], al
xchg byte ptr [rsp], dl
xchg byte ptr [rbp], dl
xchg byte ptr [r12], dl
xchg byte ptr [r13], dl
call qword ptr [rax]
call qword ptr [rcx + 8]
call qword ptr [rdx - 8]
call qword ptr [rbx + 127]
call qword ptr [rsp - 128]
call qword ptr [rbp + 128]
call qword ptr [rsi - 129]
call qword ptr [rdi + 305419896]
call qword ptr [r8 + 2147483647]
call qword ptr [r9 - 2147483648]
call qword ptr [r10]
call qword ptr [r11 + 8]
call qword ptr [r12 - 8]
call qword ptr [r13 + 127]
call qword ptr [r14 - 128]
call qword ptr [r15 + 128]
call qword ptr [rsp]
call qword ptr [rbp]
call qword ptr [r12]
call qword ptr [r13]
jmp qword ptr [rax]
jmp qword ptr [rcx + 8]
jmp qword ptr [rdx - 8]
jmp qword ptr [rbx + 127]
jmp qword ptr [rsp - 128]
jmp qword ptr [rbp + 128]
jmp qword ptr [rsi - 129]
jmp qword ptr [rdi + 305419896]
jmp qword ptr [r8 + 2147483647]
jmp qword ptr [r9 - 2147483648]
jmp qword ptr [r10]
jmp qword ptr [r11 + 8]
jmp qword ptr [r12 - 8]
jmp qword ptr [r13 + 127]
jmp qword ptr [r14 - 128]
jmp qword ptr [r15 + 128]
jmp qword ptr [rsp]
jmp qword ptr [rbp]
jmp qword ptr [r12]
jmp qword ptr [r13]
stmxcsr dword ptr [rax]
stmxcsr dword ptr [rcx + 8]
stmxcsr dword ptr [rdx - 8]
stmxcsr dword ptr [rbx + 127]
stmxcsr dword ptr [rsp - 128]
stmxcsr dword ptr [rbp + 128]
stmxcsr dword ptr [rsi - 129]
stmxcsr dword ptr [rdi + 305419896]
stmxcsr dword ptr [r8 + 2147483647]
stmxcsr dword ptr [r9 - 2147483648]
stmxcsr dword ptr [r10]
stmxcsr dword ptr [r11 + 8]
stmxcsr dword ptr [r12 - 8]
stmxcsr dword ptr [r13 + 127]
stmxcsr dword ptr [r14 - 128]
stmxcsr dword ptr [r15 + 128]
stmxcsr dword ptr [rsp]
stmxcsr dword ptr [rbp]
stmxcsr dword ptr [r12]
stmxcsr dword ptr [r13]
ldmxcsr dword ptr [rax]
ldmxcsr dword ptr [rcx + 8]
ldmxcsr dword ptr [rdx - 8]
ldmxcsr dword ptr [rbx + 127]
ldmxcsr dword ptr [rsp - 128]
ldmxcsr dword ptr [rbp + 128]
ldmxcsr dword ptr [rsi - 129]
ldmxcsr dword ptr [rdi + 305419896]
ldmxcsr dword ptr [r8 + 2147483647]
ldmxcsr dword ptr [r9 - 2147483648]
ldmxcsr dword ptr [r10]
ldmxcsr dword ptr [r11 + 8]
ldmxcsr dword ptr [r12 - 8]
ldmxcsr dword ptr [r13 + 127]
ldmxcsr dword ptr [r14 - 128]
ldmxcsr dword ptr [r15 + 128]
ldmxcsr dword ptr [rsp]
ldmxcsr dword ptr [rbp]
ldmxcsr dword ptr [r12]
ldmxcsr dword ptr [r13]
fnstcw word ptr [rax]
fnstcw word ptr [rcx + 8]
fnstcw word ptr [rdx - 8]
fnstcw word ptr [rbx + 127]
fnstcw word ptr [rsp - 128]
fnstcw word ptr [rbp + 128]
fnstcw word ptr [rsi - 129]
fnstcw word ptr [rdi + 305419896]
fnstcw word ptr [r8 + 2147483647]
fnstcw word ptr [r9 - 2147483648]
fnstcw word ptr [r10]
fnstcw word ptr [r11 + 8]
fnstcw word ptr [r12 - 8]
fnstcw word ptr [r13 + 127]
fnstcw word ptr [r14 - 128]
fnstcw word ptr [r15 + 128]
fnstcw word ptr [rsp]
fnstcw word ptr [rbp]
fnstcw word ptr [r12]
fnstcw word ptr [r13]
fldcw word ptr [rax]
fldcw word ptr [rcx + 8]
fldcw word ptr [rdx - 8]
fldcw word ptr [rbx + 127]
fldcw word ptr [rsp - 128]
fldcw word ptr [rbp + 128]
fldcw word ptr [rsi - 129]
fldcw word ptr [rdi + 305419896]
fldcw word ptr [r8 + 2147483647]
fldcw word ptr [r9 - 2147483648]
fldcw word ptr [r10]
fldcw word ptr [r11 + 8]
fldcw word ptr [r12 - 8]
fldcw word ptr [r13 + 127]
fldcw word ptr [r14 - 128]
fldcw word ptr [r15 + 128]
fldcw word ptr [rsp]
fldcw word ptr [rbp]
fldcw word ptr [r12]
fldcw word ptr [r13]
bsf r15, qword ptr [rax]
bsf r14, qword ptr [rcx + 8]
bsf r13, qword ptr [rdx - 8]
bsf r12, qword ptr [rbx + 127]
bsf r11, qword ptr [rsp - 128]
bsf r10, qword ptr [rbp + 128]
bsf r9, qword ptr [rsi - 129]
bsf r8, qword ptr [rdi + 305419896]
bsf rdi, qword ptr [r8 + 2147483647]
bsf rsi, qword ptr [r9 - 2147483648]
bsf rbp, qword ptr [r10]
bsf rsp, qword ptr [r11 + 8]
bsf rbx, qword ptr [r12 - 8]
bsf rdx, qword ptr [r13 + 127]
bsf rcx, qword ptr [r14 - 128]
bsf rax, qword ptr [r15 + 128]
bsf rdx, qword ptr [rsp]
bsf rdx, qword ptr [rbp]
bsf rdx, qword ptr [r12]
bsf rdx, qword ptr [r13]
bsr r15, qword ptr [rax]
bsr r14, qword ptr [rcx + 8]
bsr r13, qword ptr [rdx - 8]
bsr r12, qword ptr [rbx + 127]
bsr r11, qword ptr [rsp - 128]
bsr r10, qword ptr [rbp + 128]
bsr r9, qword ptr [rsi - 129]
bsr r8, qword ptr [rdi + 305419896]
bsr rdi, qword ptr [r8 + 2147483647]
bsr rsi, qword ptr [r9 - 2147483648]
bsr rbp, qword ptr [r10]
bsr rsp, qword ptr [r11 + 8]
bsr rbx, qword ptr [r12 - 8]
bsr rdx, qword ptr [r13 + 127]
bsr rcx, qword ptr [r14 - 128]
bsr rax, qword ptr [r15 + 128]
bsr rdx, qword ptr [rsp]
bsr rdx, qword ptr [rbp]
bsr rdx, qword ptr [r12]
bsr rdx, qword ptr [r13]
mov byte ptr [rbx], spl
mov byte ptr [rbx], bpl
mov byte ptr [rbx], sil
mov byte ptr [rbx], dil
lock xadd byte ptr [rbx], spl
lock xadd byte ptr [rbx], bpl
lock xadd byte ptr [rbx], sil
lock xadd byte ptr [rbx], dil
lock cmpxchg byte ptr [rbx], spl
lock cmpxchg byte ptr [rbx], bpl
lock cmpxchg byte ptr [rbx], sil
lock cmpxchg byte ptr [rbx], dil
xchg byte ptr [rbx], spl
xchg byte ptr [rbx], bpl
xchg byte ptr [rbx], sil
xchg byte ptr [rbx], dil
mov rax, qword ptr [rax + rax*1]
mov rcx, qword ptr [rax + rcx*2 + 8]
mov rdx, qword ptr [rax + rdx*4 - 8]
mov rbx, qword ptr [rax + rbx*8 + 127]
mov rbp, qword ptr [rax + rbp*2 + 128]
mov rsi, qword ptr [rax + rsi*4 - 129]
mov rdi, qword ptr [rax + rdi*8 + 305419896]
mov r8, qword ptr [rax + r8*1 + 2147483647]
mov r9, qword ptr [rax + r9*2 - 2147483648]
mov r10, qword ptr [rax + r10*4]
mov r11, qword ptr [rax + r11*8 + 8]
mov r12, qword ptr [rax + r12*1 - 8]
mov r13, qword ptr [rax + r13*2 + 127]
mov r14, qword ptr [rax + r14*4 - 128]
mov r15, qword ptr [rax + r15*8 + 128]
mov rcx, qword ptr [rcx + rax*2 + 8]
mov rdx, qword ptr [rcx + rcx*4 - 8]
mov rbx, qword ptr [rcx + rdx*8 + 127]
mov rsp, qword ptr [rcx + rbx*1 - 128]
mov rsi, qword ptr [rcx + rbp*4 - 129]
mov rdi, qword ptr [rcx + rsi*8 + 305419896]
mov r8, qword ptr [rcx + rdi*1 + 2147483647]
mov r9, qword ptr [rcx + r8*2 - 2147483648]
mov r10, qword ptr [rcx + r9*4]
mov r11, qword ptr [rcx + r10*8 + 8]
mov r12, qword ptr [rcx + r11*1 - 8]
mov r13, qword ptr [rcx + r12*2 + 127]
mov r14, qword ptr [rcx + r13*4 - 128]
mov r15, qword ptr [rcx + r14*8 + 128]
mov rax, qword ptr [rcx + r15*1 - 129]
mov rdx, qword ptr [rdx + rax*4 - 8]
mov rbx, qword ptr [rdx + rcx*8 + 127]
mov rsp, qword ptr [rdx + rdx*1 - 128]
mov rbp, qword ptr [rdx + rbx*2 + 128]
mov rdi, qword ptr [rdx + rbp*8 + 305419896]
mov r8, qword ptr [rdx + rsi*1 + 2147483647]
mov r9, qword ptr [rdx + rdi*2 - 2147483648]
mov r10, qword ptr [rdx + r8*4]
mov r11, qword ptr [rdx + r9*8 + 8]
mov r12, qword ptr [rdx + r10*1 - 8]
mov r13, qword ptr [rdx + r11*2 + 127]
mov r14, qword ptr [rdx + r12*4 - 128]
mov r15, qword ptr [rdx + r13*8 + 128]
mov rax, qword ptr [rdx + r14*1 - 129]
mov rcx, qword ptr [rdx + r15*2 + 305419896]
mov rbx, qword ptr [rbx + rax*8 + 127]
mov rsp, qword ptr [rbx + rcx*1 - 128]
mov rbp, qword ptr [rbx + rdx*2 + 128]
mov rsi, qword ptr [rbx + rbx*4 - 129]
mov r8, qword ptr [rbx + rbp*1 + 2147483647]
mov r9, qword ptr [rbx + rsi*2 - 2147483648]
mov r10, qword ptr [rbx + rdi*4]
mov r11, qword ptr [rbx + r8*8 + 8]
mov r12, qword ptr [rbx + r9*1 - 8]
mov r13, qword ptr [rbx + r10*2 + 127]
mov r14, qword ptr [rbx + r11*4 - 128]
mov r15, qword ptr [rbx + r12*8 + 128]
mov rax, qword ptr [rbx + r13*1 - 129]
mov rcx, qword ptr [rbx + r14*2 + 305419896]
mov rdx, qword ptr [rbx + r15*4 + 2147483647]
mov rsp, qword ptr [rsp + rax*1 - 128]
mov rbp, qword ptr [rsp + rcx*2 + 128]
mov rsi, qword ptr [rsp + rdx*4 - 129]
mov rdi, qword ptr [rsp + rbx*8 + 305419896]
mov r9, qword ptr [rsp + rbp*2 - 2147483648]
mov r10, qword ptr [rsp + rsi*4]
mov r11, qword ptr [rsp + rdi*8 + 8]
mov r12, qword ptr [rsp + r8*1 - 8]
mov r13, qword ptr [rsp + r9*2 + 127]
mov r14, qword ptr [rsp + r10*4 - 128]
mov r15, qword ptr [rsp + r11*8 + 128]
mov rax, qword ptr [rsp + r12*1 - 129]
mov rcx, qword ptr [rsp + r13*2 + 305419896]
mov rdx, qword ptr [rsp + r14*4 + 2147483647]
mov rbx, qword ptr [rsp + r15*8 - 2147483648]
mov rbp, qword ptr [rbp + rax*2 + 128]
mov rsi, qword ptr [rbp + rcx*4 - 129]
mov rdi, qword ptr [rbp + rdx*8 + 305419896]
mov r8, qword ptr [rbp + rbx*1 + 2147483647]
mov r10, qword ptr [rbp + rbp*4]
mov r11, qword ptr [rbp + rsi*8 + 8]
mov r12, qword ptr [rbp + rdi*1 - 8]
mov r13, qword ptr [rbp + r8*2 + 127]
mov r14, qword ptr [rbp + r9*4 - 128]
mov r15, qword ptr [rbp + r10*8 + 128]
mov rax, qword ptr [rbp + r11*1 - 129]
mov rcx, qword ptr [rbp + r12*2 + 305419896]
mov rdx, qword ptr [rbp + r13*4 + 2147483647]
mov rbx, qword ptr [rbp + r14*8 - 2147483648]
mov rsp, qword ptr [rbp + r15*1]
mov rsi, qword ptr [rsi + rax*4 - 129]
mov rdi, qword ptr [rsi + rcx*8 + 305419896]
mov r8, qword ptr [rsi + rdx*1 + 2147483647]
mov r9, qword ptr [rsi + rbx*2 - 2147483648]
mov r11, qword ptr [rsi + rbp*8 + 8]
mov r12, qword ptr [rsi + rsi*1 - 8]
mov r13, qword ptr [rsi + rdi*2 + 127]
mov r14, qword ptr [rsi + r8*4 - 128]
mov r15, qword ptr [rsi + r9*8 + 128]
mov rax, qword ptr [rsi + r10*1 - 129]
mov rcx, qword ptr [rsi + r11*2 + 305419896]
mov rdx, qword ptr [rsi + r12*4 + 2147483647]
mov rbx, qword ptr [rsi + r13*8 - 2147483648]
mov rsp, qword ptr [rsi + r14*1]
mov rbp, qword ptr [rsi + r15*2 + 8]
mov rdi, qword ptr [rdi + rax*8 + 305419896]
mov r8, qword ptr [rdi + rcx*1 + 2147483647]
mov r9, qword ptr [rdi + rdx*2 - 2147483648]
mov r10, qword ptr [rdi + rbx*4]
mov r12, qword ptr [rdi + rbp*1 - 8]
mov r13, qword ptr [rdi + rsi*2 + 127]
mov r14, qword ptr [rdi + rdi*4 - 128]
mov r15, qword ptr [rdi + r8*8 + 128]
mov rax, qword ptr [rdi + r9*1 - 129]
mov rcx, qword ptr [rdi + r10*2 + 305419896]
mov rdx, qword ptr [rdi + r11*4 + 2147483647]
mov rbx, qword ptr [rdi + r12*8 - 2147483648]
mov rsp, qword ptr [rdi + r13*1]
mov rbp, qword ptr [rdi + r14*2 + 8]
mov rsi, qword ptr [rdi + r15*4 - 8]
mov r8, qword ptr [r8 + rax*1 + 2147483647]
mov r9, qword ptr [r8 + rcx*2 - 2147483648]
mov r10, qword ptr [r8 + rdx*4]
mov r11, qword ptr [r8 + rbx*8 + 8]
mov r13, qword ptr [r8 + rbp*2 + 127]
mov r14, qword ptr [r8 + rsi*4 - 128]
mov r15, qword ptr [r8 + rdi*8 + 128]
mov rax, qword ptr [r8 + r8*1 - 129]
mov rcx, qword ptr [r8 + r9*2 + 305419896]
mov rdx, qword ptr [r8 + r10*4 + 2147483647]
mov rbx, qword ptr [r8 + r11*8 - 2147483648]
mov rsp, qword ptr [r8 + r12*1]
mov rbp, qword ptr [r8 + r13*2 + 8]
mov rsi, qword ptr [r8 + r14*4 - 8]
mov rdi, qword ptr [r8 + r15*8 + 127]
mov r9, qword ptr [r9 + rax*2 - 2147483648]
mov r10, qword ptr [r9 + rcx*4]
mov r11, qword ptr [r9 + rdx*8 + 8]
mov r12, qword ptr [r9 + rbx*1 - 8]
mov r14, qword ptr [r9 + rbp*4 - 128]
mov r15, qword ptr [r9 + rsi*8 + 128]
mov rax, qword ptr [r9 + rdi*1 - 129]
mov rcx, qword ptr [r9 + r8*2 + 305419896]
mov rdx, qword ptr [r9 + r9*4 + 2147483647]
mov rbx, qword ptr [r9 + r10*8 - 2147483648]
mov rsp, qword ptr [r9 + r11*1]
mov rbp, qword ptr [r9 + r12*2 + 8]
mov rsi, qword ptr [r9 + r13*4 - 8]
mov rdi, qword ptr [r9 + r14*8 + 127]
mov r8, qword ptr [r9 + r15*1 - 128]
mov r10, qword ptr [r10 + rax*4]
mov r11, qword ptr [r10 + rcx*8 + 8]
mov r12, qword ptr [r10 + rdx*1 - 8]
mov r13, qword ptr [r10 + rbx*2 + 127]
mov r15, qword ptr [r10 + rbp*8 + 128]
mov rax, qword ptr [r10 + rsi*1 - 129]
mov rcx, qword ptr [r10 + rdi*2 + 305419896]
mov rdx, qword ptr [r10 + r8*4 + 2147483647]
mov rbx, qword ptr [r10 + r9*8 - 2147483648]
mov rsp, qword ptr [r10 + r10*1]
mov rbp, qword ptr [r10 + r11*2 + 8]
mov rsi, qword ptr [r10 + r12*4 - 8]
mov rdi, qword ptr [r10 + r13*8 + 127]
mov r8, qword ptr [r10 + r14*1 - 128]
mov r9, qword ptr [r10 + r15*2 + 128]
mov r11, qword ptr [r11 + rax*8 + 8]
mov r12, qword ptr [r11 + rcx*1 - 8]
mov r13, qword ptr [r11 + rdx*2 + 127]
mov r14, qword ptr [r11 + rbx*4 - 128]
mov rax, qword ptr [r11 + rbp*1 - 129]
mov rcx, qword ptr [r11 + rsi*2 + 305419896]
mov rdx, qword ptr [r11 + rdi*4 + 2147483647]
mov rbx, qword ptr [r11 + r8*8 - 2147483648]
mov rsp, qword ptr [r11 + r9*1]
mov rbp, qword ptr [r11 + r10*2 + 8]
mov rsi, qword ptr [r11 + r11*4 - 8]
mov rdi, qword ptr [r11 + r12*8 + 127]
mov r8, qword ptr [r11 + r13*1 - 128]
mov r9, qword ptr [r11 + r14*2 + 128]
mov r10, qword ptr [r11 + r15*4 - 129]
mov r12, qword ptr [r12 + rax*1 - 8]
mov r13, qword ptr [r12 + rcx*2 + 127]
mov r14, qword ptr [r12 + rdx*4 - 128]
mov r15, qword ptr [r12 + rbx*8 + 128]
mov rcx, qword ptr [r12 + rbp*2 + 305419896]
mov rdx, qword ptr [r12 + rsi*4 + 2147483647]
mov rbx, qword ptr [r12 + rdi*8 - 2147483648]
mov rsp, qword ptr [r12 + r8*1]
mov rbp, qword ptr [r12 + r9*2 + 8]
mov rsi, qword ptr [r12 + r10*4 - 8]
mov rdi, qword ptr [r12 + r11*8 + 127]
mov r8, qword ptr [r12 + r12*1 - 128]
mov r9, qword ptr [r12 + r13*2 + 128]
mov r10, qword ptr [r12 + r14*4 - 129]
mov r11, qword ptr [r12 + r15*8 + 305419896]
mov r13, qword ptr [r13 + rax*2 + 127]
mov r14, qword ptr [r13 + rcx*4 - 128]
mov r15, qword ptr [r13 + rdx*8 + 128]
mov rax, qword ptr [r13 + rbx*1 - 129]
mov rdx, qword ptr [r13 + rbp*4 + 2147483647]
mov rbx, qword ptr [r13 + rsi*8 - 2147483648]
mov rsp, qword ptr [r13 + rdi*1]
mov rbp, qword ptr [r13 + r8*2 + 8]
mov rsi, qword ptr [r13 + r9*4 - 8]
mov rdi, qword ptr [r13 + r10*8 + 127]
mov r8, qword ptr [r13 + r11*1 - 128]
mov r9, qword ptr [r13 + r12*2 + 128]
mov r10, qword ptr [r13 + r13*4 - 129]
mov r11, qword ptr [r13 + r14*8 + 305419896]
mov r12, qword ptr [r13 + r15*1 + 2147483647]
mov r14, qword ptr [r14 + rax*4 - 128]
mov r15, qword ptr [r14 + rcx*8 + 128]
mov rax, qword ptr [r14 + rdx*1 - 129]
mov rcx, qword ptr [r14 + rbx*2 + 305419896]
mov rbx, qword ptr [r14 + rbp*8 - 2147483648]
mov rsp, qword ptr [r14 + rsi*1]
mov rbp, qword ptr [r14 + rdi*2 + 8]
mov rsi, qword ptr [r14 + r8*4 - 8]
mov rdi, qword ptr [r14 + r9*8 + 127]
mov r8, qword ptr [r14 + r10*1 - 128]
mov r9, qword ptr [r14 + r11*2 + 128]
mov r10, qword ptr [r14 + r12*4 - 129]
mov r11, qword ptr [r14 + r13*8 + 305419896]
mov r12, qword ptr [r14 + r14*1 + 2147483647]
mov r13, qword ptr [r14 + r15*2 - 2147483648]
mov r15, qword ptr [r15 + rax*8 + 128]
mov rax, qword ptr [r15 + rcx*1 - 129]
mov rcx, qword ptr [r15 + rdx*2 + 305419896]
mov rdx, qword ptr [r15 + rbx*4 + 2147483647]
mov rsp, qword ptr [r15 + rbp*1]
mov rbp, qword ptr [r15 + rsi*2 + 8]
mov rsi, qword ptr [r15 + rdi*4 - 8]
mov rdi, qword ptr [r15 + r8*8 + 127]
mov r8, qword ptr [r15 + r9*1 - 128]
mov r9, qword ptr [r15 + r10*2 + 128]
mov r10, qword ptr [r15 + r11*4 - 129]
mov r11, qword ptr [r15 + r12*8 + 305419896]
mov r12, qword ptr [r15 + r13*1 + 2147483647]
mov r13, qword ptr [r15 + r14*2 - 2147483648]
mov r14, qword ptr [r15 + r15*4]
mov rcx, qword ptr [rsp + rax*8]
mov rcx, qword ptr [rsp + rbp*8]
mov rcx, qword ptr [rsp + r12*8]
mov rcx, qword ptr [rsp + r13*8]
mov rcx, qword ptr [rbp + rax*8]
mov rcx, qword ptr [rbp + rbp*8]
mov rcx, qword ptr [rbp + r12*8]
mov rcx, qword ptr [rbp + r13*8]
mov rcx, qword ptr [r12 + rax*8]
mov rcx, qword ptr [r12 + rbp*8]
mov rcx, qword ptr [r12 + r12*8]
mov rcx, qword ptr [r12 + r13*8]
mov rcx, qword ptr [r13 + rax*8]
mov rcx, qword ptr [r13 + rbp*8]
mov rcx, qword ptr [r13 + r12*8]
mov rcx, qword ptr [r13 + r13*8]
mov qword ptr [rbx + r8*1], rax
lea rcx, [rsp + r9*2 + 8]
add rdx, qword ptr [rbp + r10*4 - 8]
or rbx, qword ptr [rsi + r11*8 + 127]
adc rsp, qword ptr [rdi + r12*1 - 128]
sbb rbp, qword ptr [r8 + r13*2 + 128]
and rsi, qword ptr [r9 + r14*4 - 129]
sub rdi, qword ptr [r10 + r15*8 + 305419896]
xor rax, qword ptr [r11 + r8*1 + 2147483647]
cmp rcx, qword ptr [r12 + r9*2 - 2147483648]
test rdx, qword ptr [r13 + r10*4]
imul rbx, qword ptr [r14 + r11*8 + 8]
movzx rsp, byte ptr [r15 + r12*1 - 8]
idiv qword ptr [rax + r13*2 + 127]
mov esi, dword ptr [rcx + r14*4 - 128]
movsxd rdi, dword ptr [rdx + r15*8 + 128]
movzx rax, word ptr [rbx + r8*1 - 129]
movsx rcx, byte ptr [rsp + r9*2 + 305419896]
movsx rdx, word ptr [rbp + r10*4 + 2147483647]
mov dword ptr [rsi + r11*8 - 2147483648], ebx
mov word ptr [rdi + r12*1], sp
mov byte ptr [r8 + r13*2 + 8], bpl
add qword ptr [r9 + r14*4 - 8], rsi
or qword ptr [r10 + r15*8 + 127], rdi
adc qword ptr [r11 + r8*1 - 128], rax
sbb qword ptr [r12 + r9*2 + 128], rcx
and qword ptr [r13 + r10*4 - 129], rdx
sub qword ptr [r14 + r11*8 + 305419896], rbx
xor qword ptr [r15 + r12*1 + 2147483647], rsp
cmp qword ptr [rax + r13*2 - 2147483648], rbp
lock add qword ptr [rcx + r14*4], rsi
lock sub qword ptr [rdx + r15*8 + 8], rdi
lock xadd qword ptr [rbx + r8*1 - 8], rax
lock cmpxchg qword ptr [rsp + r9*2 + 127], rcx
xchg qword ptr [rbp + r10*4 - 128], rdx
lock xadd dword ptr [rsi + r11*8 + 128], ebx
lock xadd word ptr [rdi + r12*1 - 129], sp
lock xadd byte ptr [r8 + r13*2 + 305419896], bpl
lock cmpxchg dword ptr [r9 + r14*4 + 2147483647], esi
lock cmpxchg word ptr [r10 + r15*8 - 2147483648], di
lock cmpxchg byte ptr [r11 + r8*1], al
xchg dword ptr [r12 + r9*2 + 8], ecx
xchg word ptr [r13 + r10*4 - 8], dx
xchg byte ptr [r14 + r11*8 + 127], bl
call qword ptr [r15 + r12*1 - 128]
jmp qword ptr [rax + r13*2 + 128]
stmxcsr dword ptr [rcx + r14*4 - 129]
ldmxcsr dword ptr [rdx + r15*8 + 305419896]
fnstcw word ptr [rbx + r8*1 + 2147483647]
fldcw word ptr [rsp + r9*2 - 2147483648]
bsf rdx, qword ptr [rbp + r10*4]
bsr rbx, qword ptr [rsi + r11*8 + 8]
mov qword ptr [rax], 0
mov qword ptr [rcx + 8], 1
mov qword ptr [rdx - 8], -1
mov qword ptr [rbx + 127], 127
mov qword ptr [rsp - 128], -128
mov qword ptr [rbp + 128], 128
mov qword ptr [rsi - 129], -129
mov qword ptr [rdi + 305419896], 255
mov qword ptr [r8 + 2147483647], 4096
mov qword ptr [r9 - 2147483648], 2147483647
mov qword ptr [r10], -2147483648
mov qword ptr [r11 + 8], 0
mov qword ptr [r12 - 8], 1
mov qword ptr [r13 + 127], -1
mov qword ptr [r14 - 128], 127
mov qword ptr [r15 + 128], -128
add qword ptr [rax], 0
add qword ptr [rcx + 8], 1
add qword ptr [rdx - 8], -1
add qword ptr [rbx + 127], 127
add qword ptr [rsp - 128], -128
add qword ptr [rbp + 128], 128
add qword ptr [rsi - 129], -129
add qword ptr [rdi + 305419896], 255
add qword ptr [r8 + 2147483647], 4096
add qword ptr [r9 - 2147483648], 2147483647
add qword ptr [r10], -2147483648
add qword ptr [r11 + 8], 0
add qword ptr [r12 - 8], 1
add qword ptr [r13 + 127], -1
add qword ptr [r14 - 128], 127
add qword ptr [r15 + 128], -128
or qword ptr [rax], 0
or qword ptr [rcx + 8], 1
or qword ptr [rdx - 8], -1
or qword ptr [rbx + 127], 127
or qword ptr [rsp - 128], -128
or qword ptr [rbp + 128], 128
or qword ptr [rsi - 129], -129
or qword ptr [rdi + 305419896], 255
or qword ptr [r8 + 2147483647], 4096
or qword ptr [r9 - 2147483648], 2147483647
or qword ptr [r10], -2147483648
or qword ptr [r11 + 8], 0
or qword ptr [r12 - 8], 1
or qword ptr [r13 + 127], -1
or qword ptr [r14 - 128], 127
or qword ptr [r15 + 128], -128
adc qword ptr [rax], 0
adc qword ptr [rcx + 8], 1
adc qword ptr [rdx - 8], -1
adc qword ptr [rbx + 127], 127
adc qword ptr [rsp - 128], -128
adc qword ptr [rbp + 128], 128
adc qword ptr [rsi - 129], -129
adc qword ptr [rdi + 305419896], 255
adc qword ptr [r8 + 2147483647], 4096
adc qword ptr [r9 - 2147483648], 2147483647
adc qword ptr [r10], -2147483648
adc qword ptr [r11 + 8], 0
adc qword ptr [r12 - 8], 1
adc qword ptr [r13 + 127], -1
adc qword ptr [r14 - 128], 127
adc qword ptr [r15 + 128], -128
sbb qword ptr [rax], 0
sbb qword ptr [rcx + 8], 1
sbb qword ptr [rdx - 8], -1
sbb qword ptr [rbx + 127], 127
sbb qword ptr [rsp - 128], -128
sbb qword ptr [rbp + 128], 128
sbb qword ptr [rsi - 129], -129
sbb qword ptr [rdi + 305419896], 255
sbb qword ptr [r8 + 2147483647], 4096
sbb qword ptr [r9 - 2147483648], 2147483647
sbb qword ptr [r10], -2147483648
sbb qword ptr [r11 + 8], 0
sbb qword ptr [r12 - 8], 1
sbb qword ptr [r13 + 127], -1
sbb qword ptr [r14 - 128], 127
sbb qword ptr [r15 + 128], -128
and qword ptr [rax], 0
and qword ptr [rcx + 8], 1
and qword ptr [rdx - 8], -1
and qword ptr [rbx + 127], 127
and qword ptr [rsp - 128], -128
and qword ptr [rbp + 128], 128
and qword ptr [rsi - 129], -129
and qword ptr [rdi + 305419896], 255
and qword ptr [r8 + 2147483647], 4096
and qword ptr [r9 - 2147483648], 2147483647
and qword ptr [r10], -2147483648
and qword ptr [r11 + 8], 0
and qword ptr [r12 - 8], 1
and qword ptr [r13 + 127], -1
and qword ptr [r14 - 128], 127
and qword ptr [r15 + 128], -128
sub qword ptr [rax], 0
sub qword ptr [rcx + 8], 1
sub qword ptr [rdx - 8], -1
sub qword ptr [rbx + 127], 127
sub qword ptr [rsp - 128], -128
sub qword ptr [rbp + 128], 128
sub qword ptr [rsi - 129], -129
sub qword ptr [rdi + 305419896], 255
sub qword ptr [r8 + 2147483647], 4096
sub qword ptr [r9 - 2147483648], 2147483647
sub qword ptr [r10], -2147483648
sub qword ptr [r11 + 8], 0
sub qword ptr [r12 - 8], 1
sub qword ptr [r13 + 127], -1
sub qword ptr [r14 - 128], 127
sub qword ptr [r15 + 128], -128
xor qword ptr [rax], 0
xor qword ptr [rcx + 8], 1
xor qword ptr [rdx - 8], -1
xor qword ptr [rbx + 127], 127
xor qword ptr [rsp - 128], -128
xor qword ptr [rbp + 128], 128
xor qword ptr [rsi - 129], -129
xor qword ptr [rdi + 305419896], 255
xor qword ptr [r8 + 2147483647], 4096
xor qword ptr [r9 - 2147483648], 2147483647
xor qword ptr [r10], -2147483648
xor qword ptr [r11 + 8], 0
xor qword ptr [r12 - 8], 1
xor qword ptr [r13 + 127], -1
xor qword ptr [r14 - 128], 127
xor qword ptr [r15 + 128], -128
cmp qword ptr [rax], 0
cmp qword ptr [rcx + 8], 1
cmp qword ptr [rdx - 8], -1
cmp qword ptr [rbx + 127], 127
cmp qword ptr [rsp - 128], -128
cmp qword ptr [rbp + 128], 128
cmp qword ptr [rsi - 129], -129
cmp qword ptr [rdi + 305419896], 255
cmp qword ptr [r8 + 2147483647], 4096
cmp qword ptr [r9 - 2147483648], 2147483647
cmp qword ptr [r10], -2147483648
cmp qword ptr [r11 + 8], 0
cmp qword ptr [r12 - 8], 1
cmp qword ptr [r13 + 127], -1
cmp qword ptr [r14 - 128], 127
cmp qword ptr [r15 + 128], -128
mov byte ptr [rax], 0
mov byte ptr [rcx + 8], 1
mov byte ptr [rdx - 8], 127
mov byte ptr [rbx + 127], 128
mov byte ptr [rsp - 128], 255
mov byte ptr [rbp + 128], 0
mov byte ptr [rsi - 129], 1
mov byte ptr [rdi + 305419896], 127
mov byte ptr [r8 + 2147483647], 128
mov byte ptr [r9 - 2147483648], 255
mov byte ptr [r10], 0
mov byte ptr [r11 + 8], 1
mov byte ptr [r12 - 8], 127
mov byte ptr [r13 + 127], 128
mov byte ptr [r14 - 128], 255
mov byte ptr [r15 + 128], 0
lock add qword ptr [rdi], 1
lock sub qword ptr [rdi], 1
lock add qword ptr [r12 + 8], 1
lock sub qword ptr [r12 + 8], 1
lock add qword ptr [r13 + r9*8], 1
lock sub qword ptr [r13 + r9*8], 1
lea rax, [rip + 0]
lea rcx, [rip + 16]
lea rdx, [rip - 7]
lea rbx, [rip + 127]
lea rsp, [rip - 128]
lea rbp, [rip + 2147483647]
lea rsi, [rip - 2147483648]
lea rdi, [rip + 0]
lea r8, [rip + 16]
lea r9, [rip - 7]
lea r10, [rip + 127]
lea r11, [rip - 128]
lea r12, [rip + 2147483647]
lea r13, [rip - 2147483648]
lea r14, [rip + 0]
lea r15, [rip + 16]
mov rax, qword ptr fs:[0]
mov rcx, qword ptr fs:[16]
mov rdx, qword ptr fs:[-7]
mov rbx, qword ptr fs:[127]
mov rsp, qword ptr fs:[-128]
mov rbp, qword ptr fs:[2147483647]
mov rsi, qword ptr fs:[-2147483648]
mov rdi, qword ptr fs:[0]
mov r8, qword ptr fs:[16]
mov r9, qword ptr fs:[-7]
mov r10, qword ptr fs:[127]
mov r11, qword ptr fs:[-128]
mov r12, qword ptr fs:[2147483647]
mov r13, qword ptr fs:[-2147483648]
mov r14, qword ptr fs:[0]
mov r15, qword ptr fs:[16]
cmp qword ptr fs:[0], 0
cmp qword ptr fs:[16], 1
cmp qword ptr fs:[-7], -1
cmp qword ptr fs:[127], 127
cmp qword ptr fs:[-128], -128
cmp qword ptr fs:[2147483647], 128
cmp qword ptr fs:[-2147483648], -2147483648
neg rax
idiv rax
not rax
mul rax
imul rax
div rax
call rax
jmp rax
push rax
pop rax
seto al
seto r15b
neg rcx
idiv rcx
not rcx
mul rcx
imul rcx
div rcx
call rcx
jmp rcx
push rcx
pop rcx
setno cl
setno r14b
neg rdx
idiv rdx
not rdx
mul rdx
imul rdx
div rdx
call rdx
jmp rdx
push rdx
pop rdx
setb dl
setb r13b
neg rbx
idiv rbx
not rbx
mul rbx
imul rbx
div rbx
call rbx
jmp rbx
push rbx
pop rbx
setae bl
setae r12b
neg rsp
idiv rsp
not rsp
mul rsp
imul rsp
div rsp
call rsp
jmp rsp
push rsp
pop rsp
sete spl
sete r11b
neg rbp
idiv rbp
not rbp
mul rbp
imul rbp
div rbp
call rbp
jmp rbp
push rbp
pop rbp
setne bpl
setne r10b
neg rsi
idiv rsi
not rsi
mul rsi
imul rsi
div rsi
call rsi
jmp rsi
push rsi
pop rsi
setbe sil
setbe r9b
neg rdi
idiv rdi
not rdi
mul rdi
imul rdi
div rdi
call rdi
jmp rdi
push rdi
pop rdi
seta dil
seta r8b
neg r8
idiv r8
not r8
mul r8
imul r8
div r8
call r8
jmp r8
push r8
pop r8
sets r8b
sets dil
neg r9
idiv r9
not r9
mul r9
imul r9
div r9
call r9
jmp r9
push r9
pop r9
setns r9b
setns sil
neg r10
idiv r10
not r10
mul r10
imul r10
div r10
call r10
jmp r10
push r10
pop r10
setp r10b
setp bpl
neg r11
idiv r11
not r11
mul r11
imul r11
div r11
call r11
jmp r11
push r11
pop r11
setnp r11b
setnp spl
neg r12
idiv r12
not r12
mul r12
imul r12
div r12
call r12
jmp r12
push r12
pop r12
setl r12b
setl bl
neg r13
idiv r13
not r13
mul r13
imul r13
div r13
call r13
jmp r13
push r13
pop r13
setge r13b
setge dl
neg r14
idiv r14
not r14
mul r14
imul r14
div r14
call r14
jmp r14
push r14
pop r14
setle r14b
setle cl
neg r15
idiv r15
not r15
mul r15
imul r15
div r15
call r15
jmp r15
push r15
pop r15
setg r15b
setg al
cqo
ret
syscall
nop
ud2
int3
mfence
pause
rep movsb
rep stosb
rol rax, cl
rol rax, 0
rol rax, 1
rol rcx, cl
rol rcx, 1
rol rcx, 2
rol rdx, cl
rol rdx, 2
rol rdx, 7
rol rbx, cl
rol rbx, 7
rol rbx, 8
rol rsp, cl
rol rsp, 8
rol rsp, 31
rol rbp, cl
rol rbp, 31
rol rbp, 32
rol rsi, cl
rol rsi, 32
rol rsi, 63
rol rdi, cl
rol rdi, 63
rol rdi, 0
rol r8, cl
rol r8, 0
rol r8, 1
rol r9, cl
rol r9, 1
rol r9, 2
rol r10, cl
rol r10, 2
rol r10, 7
rol r11, cl
rol r11, 7
rol r11, 8
rol r12, cl
rol r12, 8
rol r12, 31
rol r13, cl
rol r13, 31
rol r13, 32
rol r14, cl
rol r14, 32
rol r14, 63
rol r15, cl
rol r15, 63
rol r15, 0
ror rax, cl
ror rax, 0
ror rax, 1
ror rcx, cl
ror rcx, 1
ror rcx, 2
ror rdx, cl
ror rdx, 2
ror rdx, 7
ror rbx, cl
ror rbx, 7
ror rbx, 8
ror rsp, cl
ror rsp, 8
ror rsp, 31
ror rbp, cl
ror rbp, 31
ror rbp, 32
ror rsi, cl
ror rsi, 32
ror rsi, 63
ror rdi, cl
ror rdi, 63
ror rdi, 0
ror r8, cl
ror r8, 0
ror r8, 1
ror r9, cl
ror r9, 1
ror r9, 2
ror r10, cl
ror r10, 2
ror r10, 7
ror r11, cl
ror r11, 7
ror r11, 8
ror r12, cl
ror r12, 8
ror r12, 31
ror r13, cl
ror r13, 31
ror r13, 32
ror r14, cl
ror r14, 32
ror r14, 63
ror r15, cl
ror r15, 63
ror r15, 0
shl rax, cl
shl rax, 0
shl rax, 1
shl rcx, cl
shl rcx, 1
shl rcx, 2
shl rdx, cl
shl rdx, 2
shl rdx, 7
shl rbx, cl
shl rbx, 7
shl rbx, 8
shl rsp, cl
shl rsp, 8
shl rsp, 31
shl rbp, cl
shl rbp, 31
shl rbp, 32
shl rsi, cl
shl rsi, 32
shl rsi, 63
shl rdi, cl
shl rdi, 63
shl rdi, 0
shl r8, cl
shl r8, 0
shl r8, 1
shl r9, cl
shl r9, 1
shl r9, 2
shl r10, cl
shl r10, 2
shl r10, 7
shl r11, cl
shl r11, 7
shl r11, 8
shl r12, cl
shl r12, 8
shl r12, 31
shl r13, cl
shl r13, 31
shl r13, 32
shl r14, cl
shl r14, 32
shl r14, 63
shl r15, cl
shl r15, 63
shl r15, 0
shr rax, cl
shr rax, 0
shr rax, 1
shr rcx, cl
shr rcx, 1
shr rcx, 2
shr rdx, cl
shr rdx, 2
shr rdx, 7
shr rbx, cl
shr rbx, 7
shr rbx, 8
shr rsp, cl
shr rsp, 8
shr rsp, 31
shr rbp, cl
shr rbp, 31
shr rbp, 32
shr rsi, cl
shr rsi, 32
shr rsi, 63
shr rdi, cl
shr rdi, 63
shr rdi, 0
shr r8, cl
shr r8, 0
shr r8, 1
shr r9, cl
shr r9, 1
shr r9, 2
shr r10, cl
shr r10, 2
shr r10, 7
shr r11, cl
shr r11, 7
shr r11, 8
shr r12, cl
shr r12, 8
shr r12, 31
shr r13, cl
shr r13, 31
shr r13, 32
shr r14, cl
shr r14, 32
shr r14, 63
shr r15, cl
shr r15, 63
shr r15, 0
sar rax, cl
sar rax, 0
sar rax, 1
sar rcx, cl
sar rcx, 1
sar rcx, 2
sar rdx, cl
sar rdx, 2
sar rdx, 7
sar rbx, cl
sar rbx, 7
sar rbx, 8
sar rsp, cl
sar rsp, 8
sar rsp, 31
sar rbp, cl
sar rbp, 31
sar rbp, 32
sar rsi, cl
sar rsi, 32
sar rsi, 63
sar rdi, cl
sar rdi, 63
sar rdi, 0
sar r8, cl
sar r8, 0
sar r8, 1
sar r9, cl
sar r9, 1
sar r9, 2
sar r10, cl
sar r10, 2
sar r10, 7
sar r11, cl
sar r11, 7
sar r11, 8
sar r12, cl
sar r12, 8
sar r12, 31
sar r13, cl
sar r13, 31
sar r13, 32
sar r14, cl
sar r14, 32
sar r14, 63
sar r15, cl
sar r15, 63
sar r15, 0
rol eax, cl
rol eax, 1
rol eax, 2
rol ecx, cl
rol ecx, 2
rol ecx, 7
rol edx, cl
rol edx, 7
rol edx, 8
rol ebx, cl
rol ebx, 8
rol ebx, 16
rol esp, cl
rol esp, 16
rol esp, 25
rol ebp, cl
rol ebp, 25
rol ebp, 31
rol esi, cl
rol esi, 31
rol esi, 1
rol edi, cl
rol edi, 1
rol edi, 2
rol r8d, cl
rol r8d, 2
rol r8d, 7
rol r9d, cl
rol r9d, 7
rol r9d, 8
rol r10d, cl
rol r10d, 8
rol r10d, 16
rol r11d, cl
rol r11d, 16
rol r11d, 25
rol r12d, cl
rol r12d, 25
rol r12d, 31
rol r13d, cl
rol r13d, 31
rol r13d, 1
rol r14d, cl
rol r14d, 1
rol r14d, 2
rol r15d, cl
rol r15d, 2
rol r15d, 7
shld rax, rax, 0
shrd rax, rax, 0
shld rax, rcx, 1
shrd rax, rcx, 1
shld rax, r15, 63
shrd rax, r15, 63
shld rcx, rcx, 2
shrd rcx, rcx, 2
shld rcx, rdx, 7
shrd rcx, rdx, 7
shld rcx, r14, 63
shrd rcx, r14, 63
shld rdx, rdx, 8
shrd rdx, rdx, 8
shld rdx, rbx, 31
shrd rdx, rbx, 31
shld rdx, r13, 63
shrd rdx, r13, 63
shld rbx, rbx, 32
shrd rbx, rbx, 32
shld rbx, rsp, 63
shrd rbx, rsp, 63
shld rbx, r12, 63
shrd rbx, r12, 63
shld rsp, rsp, 0
shrd rsp, rsp, 0
shld rsp, rbp, 1
shrd rsp, rbp, 1
shld rsp, r11, 63
shrd rsp, r11, 63
shld rbp, rbp, 2
shrd rbp, rbp, 2
shld rbp, rsi, 7
shrd rbp, rsi, 7
shld rbp, r10, 63
shrd rbp, r10, 63
shld rsi, rsi, 8
shrd rsi, rsi, 8
shld rsi, rdi, 31
shrd rsi, rdi, 31
shld rsi, r9, 63
shrd rsi, r9, 63
shld rdi, rdi, 32
shrd rdi, rdi, 32
shld rdi, r8, 63
shrd rdi, r8, 63
shld r8, r8, 0
shrd r8, r8, 0
shld r8, r9, 1
shrd r8, r9, 1
shld r8, rdi, 63
shrd r8, rdi, 63
shld r9, r9, 2
shrd r9, r9, 2
shld r9, r10, 7
shrd r9, r10, 7
shld r9, rsi, 63
shrd r9, rsi, 63
shld r10, r10, 8
shrd r10, r10, 8
shld r10, r11, 31
shrd r10, r11, 31
shld r10, rbp, 63
shrd r10, rbp, 63
shld r11, r11, 32
shrd r11, r11, 32
shld r11, r12, 63
shrd r11, r12, 63
shld r11, rsp, 63
shrd r11, rsp, 63
shld r12, r12, 0
shrd r12, r12, 0
shld r12, r13, 1
shrd r12, r13, 1
shld r12, rbx, 63
shrd r12, rbx, 63
shld r13, r13, 2
shrd r13, r13, 2
shld r13, r14, 7
shrd r13, r14, 7
shld r13, rdx, 63
shrd r13, rdx, 63
shld r14, r14, 8
shrd r14, r14, 8
shld r14, r15, 31
shrd r14, r15, 31
shld r14, rcx, 63
shrd r14, rcx, 63
shld r15, r15, 32
shrd r15, r15, 32
shld r15, rax, 63
shrd r15, rax, 63
cmovo rax, rax
imul rax, rax, 0
cmovno rax, rcx
imul rax, rcx, 1
cmovg rax, r15
imul rax, r15, -128
cmovb rcx, rcx
imul rcx, rcx, -1
cmovae rcx, rdx
imul rcx, rdx, 127
cmovg rcx, r14
imul rcx, r14, -128
cmove rdx, rdx
imul rdx, rdx, -128
cmovne rdx, rbx
imul rdx, rbx, 128
cmovg rdx, r13
imul rdx, r13, -128
cmovbe rbx, rbx
imul rbx, rbx, -129
cmova rbx, rsp
imul rbx, rsp, 255
cmovg rbx, r12
imul rbx, r12, -128
cmovs rsp, rsp
imul rsp, rsp, 4096
cmovns rsp, rbp
imul rsp, rbp, 2147483647
cmovg rsp, r11
imul rsp, r11, -128
cmovp rbp, rbp
imul rbp, rbp, -2147483648
cmovnp rbp, rsi
imul rbp, rsi, 0
cmovg rbp, r10
imul rbp, r10, -128
cmovl rsi, rsi
imul rsi, rsi, 1
cmovge rsi, rdi
imul rsi, rdi, -1
cmovg rsi, r9
imul rsi, r9, -128
cmovle rdi, rdi
imul rdi, rdi, 127
cmovg rdi, r8
imul rdi, r8, -128
cmovo r8, r8
imul r8, r8, 128
cmovno r8, r9
imul r8, r9, -129
cmovg r8, rdi
imul r8, rdi, -128
cmovb r9, r9
imul r9, r9, 255
cmovae r9, r10
imul r9, r10, 4096
cmovg r9, rsi
imul r9, rsi, -128
cmove r10, r10
imul r10, r10, 2147483647
cmovne r10, r11
imul r10, r11, -2147483648
cmovg r10, rbp
imul r10, rbp, -128
cmovbe r11, r11
imul r11, r11, 0
cmova r11, r12
imul r11, r12, 1
cmovg r11, rsp
imul r11, rsp, -128
cmovs r12, r12
imul r12, r12, -1
cmovns r12, r13
imul r12, r13, 127
cmovg r12, rbx
imul r12, rbx, -128
cmovp r13, r13
imul r13, r13, -128
cmovnp r13, r14
imul r13, r14, 128
cmovg r13, rdx
imul r13, rdx, -128
cmovl r14, r14
imul r14, r14, -129
cmovge r14, r15
imul r14, r15, 255
cmovg r14, rcx
imul r14, rcx, -128
cmovle r15, r15
imul r15, r15, 4096
cmovg r15, rax
imul r15, rax, -128
cmovo rax, qword ptr [r15]
cmovno rcx, qword ptr [r14 + 8]
cmovb rdx, qword ptr [r13 - 8]
cmovae rbx, qword ptr [r12 + 127]
cmove rsp, qword ptr [r11 - 128]
cmovne rbp, qword ptr [r10 + 128]
cmovbe rsi, qword ptr [r9 - 129]
cmova rdi, qword ptr [r8 + 305419896]
cmovs r8, qword ptr [rdi + 2147483647]
cmovns r9, qword ptr [rsi - 2147483648]
cmovp r10, qword ptr [rbp]
cmovnp r11, qword ptr [rsp + 8]
cmovl r12, qword ptr [rbx - 8]
cmovge r13, qword ptr [rdx + 127]
cmovle r14, qword ptr [rcx - 128]
cmovg r15, qword ptr [rax + 128]
movsd xmm0, xmm0
movsd xmm0, xmm1
movsd xmm0, xmm15
movsd xmm1, xmm1
movsd xmm1, xmm2
movsd xmm1, xmm14
movsd xmm2, xmm2
movsd xmm2, xmm3
movsd xmm2, xmm13
movsd xmm3, xmm3
movsd xmm3, xmm4
movsd xmm3, xmm12
movsd xmm4, xmm4
movsd xmm4, xmm5
movsd xmm4, xmm11
movsd xmm5, xmm5
movsd xmm5, xmm6
movsd xmm5, xmm10
movsd xmm6, xmm6
movsd xmm6, xmm7
movsd xmm6, xmm9
movsd xmm7, xmm7
movsd xmm7, xmm8
movsd xmm8, xmm8
movsd xmm8, xmm9
movsd xmm8, xmm7
movsd xmm9, xmm9
movsd xmm9, xmm10
movsd xmm9, xmm6
movsd xmm10, xmm10
movsd xmm10, xmm11
movsd xmm10, xmm5
movsd xmm11, xmm11
movsd xmm11, xmm12
movsd xmm11, xmm4
movsd xmm12, xmm12
movsd xmm12, xmm13
movsd xmm12, xmm3
movsd xmm13, xmm13
movsd xmm13, xmm14
movsd xmm13, xmm2
movsd xmm14, xmm14
movsd xmm14, xmm15
movsd xmm14, xmm1
movsd xmm15, xmm15
movsd xmm15, xmm0
movss xmm0, xmm0
movss xmm0, xmm1
movss xmm0, xmm15
movss xmm1, xmm1
movss xmm1, xmm2
movss xmm1, xmm14
movss xmm2, xmm2
movss xmm2, xmm3
movss xmm2, xmm13
movss xmm3, xmm3
movss xmm3, xmm4
movss xmm3, xmm12
movss xmm4, xmm4
movss xmm4, xmm5
movss xmm4, xmm11
movss xmm5, xmm5
movss xmm5, xmm6
movss xmm5, xmm10
movss xmm6, xmm6
movss xmm6, xmm7
movss xmm6, xmm9
movss xmm7, xmm7
movss xmm7, xmm8
movss xmm8, xmm8
movss xmm8, xmm9
movss xmm8, xmm7
movss xmm9, xmm9
movss xmm9, xmm10
movss xmm9, xmm6
movss xmm10, xmm10
movss xmm10, xmm11
movss xmm10, xmm5
movss xmm11, xmm11
movss xmm11, xmm12
movss xmm11, xmm4
movss xmm12, xmm12
movss xmm12, xmm13
movss xmm12, xmm3
movss xmm13, xmm13
movss xmm13, xmm14
movss xmm13, xmm2
movss xmm14, xmm14
movss xmm14, xmm15
movss xmm14, xmm1
movss xmm15, xmm15
movss xmm15, xmm0
addsd xmm0, xmm0
addsd xmm0, xmm1
addsd xmm0, xmm15
addsd xmm1, xmm1
addsd xmm1, xmm2
addsd xmm1, xmm14
addsd xmm2, xmm2
addsd xmm2, xmm3
addsd xmm2, xmm13
addsd xmm3, xmm3
addsd xmm3, xmm4
addsd xmm3, xmm12
addsd xmm4, xmm4
addsd xmm4, xmm5
addsd xmm4, xmm11
addsd xmm5, xmm5
addsd xmm5, xmm6
addsd xmm5, xmm10
addsd xmm6, xmm6
addsd xmm6, xmm7
addsd xmm6, xmm9
addsd xmm7, xmm7
addsd xmm7, xmm8
addsd xmm8, xmm8
addsd xmm8, xmm9
addsd xmm8, xmm7
addsd xmm9, xmm9
addsd xmm9, xmm10
addsd xmm9, xmm6
addsd xmm10, xmm10
addsd xmm10, xmm11
addsd xmm10, xmm5
addsd xmm11, xmm11
addsd xmm11, xmm12
addsd xmm11, xmm4
addsd xmm12, xmm12
addsd xmm12, xmm13
addsd xmm12, xmm3
addsd xmm13, xmm13
addsd xmm13, xmm14
addsd xmm13, xmm2
addsd xmm14, xmm14
addsd xmm14, xmm15
addsd xmm14, xmm1
addsd xmm15, xmm15
addsd xmm15, xmm0
mulsd xmm0, xmm0
mulsd xmm0, xmm1
mulsd xmm0, xmm15
mulsd xmm1, xmm1
mulsd xmm1, xmm2
mulsd xmm1, xmm14
mulsd xmm2, xmm2
mulsd xmm2, xmm3
mulsd xmm2, xmm13
mulsd xmm3, xmm3
mulsd xmm3, xmm4
mulsd xmm3, xmm12
mulsd xmm4, xmm4
mulsd xmm4, xmm5
mulsd xmm4, xmm11
mulsd xmm5, xmm5
mulsd xmm5, xmm6
mulsd xmm5, xmm10
mulsd xmm6, xmm6
mulsd xmm6, xmm7
mulsd xmm6, xmm9
mulsd xmm7, xmm7
mulsd xmm7, xmm8
mulsd xmm8, xmm8
mulsd xmm8, xmm9
mulsd xmm8, xmm7
mulsd xmm9, xmm9
mulsd xmm9, xmm10
mulsd xmm9, xmm6
mulsd xmm10, xmm10
mulsd xmm10, xmm11
mulsd xmm10, xmm5
mulsd xmm11, xmm11
mulsd xmm11, xmm12
mulsd xmm11, xmm4
mulsd xmm12, xmm12
mulsd xmm12, xmm13
mulsd xmm12, xmm3
mulsd xmm13, xmm13
mulsd xmm13, xmm14
mulsd xmm13, xmm2
mulsd xmm14, xmm14
mulsd xmm14, xmm15
mulsd xmm14, xmm1
mulsd xmm15, xmm15
mulsd xmm15, xmm0
subsd xmm0, xmm0
subsd xmm0, xmm1
subsd xmm0, xmm15
subsd xmm1, xmm1
subsd xmm1, xmm2
subsd xmm1, xmm14
subsd xmm2, xmm2
subsd xmm2, xmm3
subsd xmm2, xmm13
subsd xmm3, xmm3
subsd xmm3, xmm4
subsd xmm3, xmm12
subsd xmm4, xmm4
subsd xmm4, xmm5
subsd xmm4, xmm11
subsd xmm5, xmm5
subsd xmm5, xmm6
subsd xmm5, xmm10
subsd xmm6, xmm6
subsd xmm6, xmm7
subsd xmm6, xmm9
subsd xmm7, xmm7
subsd xmm7, xmm8
subsd xmm8, xmm8
subsd xmm8, xmm9
subsd xmm8, xmm7
subsd xmm9, xmm9
subsd xmm9, xmm10
subsd xmm9, xmm6
subsd xmm10, xmm10
subsd xmm10, xmm11
subsd xmm10, xmm5
subsd xmm11, xmm11
subsd xmm11, xmm12
subsd xmm11, xmm4
subsd xmm12, xmm12
subsd xmm12, xmm13
subsd xmm12, xmm3
subsd xmm13, xmm13
subsd xmm13, xmm14
subsd xmm13, xmm2
subsd xmm14, xmm14
subsd xmm14, xmm15
subsd xmm14, xmm1
subsd xmm15, xmm15
subsd xmm15, xmm0
minsd xmm0, xmm0
minsd xmm0, xmm1
minsd xmm0, xmm15
minsd xmm1, xmm1
minsd xmm1, xmm2
minsd xmm1, xmm14
minsd xmm2, xmm2
minsd xmm2, xmm3
minsd xmm2, xmm13
minsd xmm3, xmm3
minsd xmm3, xmm4
minsd xmm3, xmm12
minsd xmm4, xmm4
minsd xmm4, xmm5
minsd xmm4, xmm11
minsd xmm5, xmm5
minsd xmm5, xmm6
minsd xmm5, xmm10
minsd xmm6, xmm6
minsd xmm6, xmm7
minsd xmm6, xmm9
minsd xmm7, xmm7
minsd xmm7, xmm8
minsd xmm8, xmm8
minsd xmm8, xmm9
minsd xmm8, xmm7
minsd xmm9, xmm9
minsd xmm9, xmm10
minsd xmm9, xmm6
minsd xmm10, xmm10
minsd xmm10, xmm11
minsd xmm10, xmm5
minsd xmm11, xmm11
minsd xmm11, xmm12
minsd xmm11, xmm4
minsd xmm12, xmm12
minsd xmm12, xmm13
minsd xmm12, xmm3
minsd xmm13, xmm13
minsd xmm13, xmm14
minsd xmm13, xmm2
minsd xmm14, xmm14
minsd xmm14, xmm15
minsd xmm14, xmm1
minsd xmm15, xmm15
minsd xmm15, xmm0
divsd xmm0, xmm0
divsd xmm0, xmm1
divsd xmm0, xmm15
divsd xmm1, xmm1
divsd xmm1, xmm2
divsd xmm1, xmm14
divsd xmm2, xmm2
divsd xmm2, xmm3
divsd xmm2, xmm13
divsd xmm3, xmm3
divsd xmm3, xmm4
divsd xmm3, xmm12
divsd xmm4, xmm4
divsd xmm4, xmm5
divsd xmm4, xmm11
divsd xmm5, xmm5
divsd xmm5, xmm6
divsd xmm5, xmm10
divsd xmm6, xmm6
divsd xmm6, xmm7
divsd xmm6, xmm9
divsd xmm7, xmm7
divsd xmm7, xmm8
divsd xmm8, xmm8
divsd xmm8, xmm9
divsd xmm8, xmm7
divsd xmm9, xmm9
divsd xmm9, xmm10
divsd xmm9, xmm6
divsd xmm10, xmm10
divsd xmm10, xmm11
divsd xmm10, xmm5
divsd xmm11, xmm11
divsd xmm11, xmm12
divsd xmm11, xmm4
divsd xmm12, xmm12
divsd xmm12, xmm13
divsd xmm12, xmm3
divsd xmm13, xmm13
divsd xmm13, xmm14
divsd xmm13, xmm2
divsd xmm14, xmm14
divsd xmm14, xmm15
divsd xmm14, xmm1
divsd xmm15, xmm15
divsd xmm15, xmm0
maxsd xmm0, xmm0
maxsd xmm0, xmm1
maxsd xmm0, xmm15
maxsd xmm1, xmm1
maxsd xmm1, xmm2
maxsd xmm1, xmm14
maxsd xmm2, xmm2
maxsd xmm2, xmm3
maxsd xmm2, xmm13
maxsd xmm3, xmm3
maxsd xmm3, xmm4
maxsd xmm3, xmm12
maxsd xmm4, xmm4
maxsd xmm4, xmm5
maxsd xmm4, xmm11
maxsd xmm5, xmm5
maxsd xmm5, xmm6
maxsd xmm5, xmm10
maxsd xmm6, xmm6
maxsd xmm6, xmm7
maxsd xmm6, xmm9
maxsd xmm7, xmm7
maxsd xmm7, xmm8
maxsd xmm8, xmm8
maxsd xmm8, xmm9
maxsd xmm8, xmm7
maxsd xmm9, xmm9
maxsd xmm9, xmm10
maxsd xmm9, xmm6
maxsd xmm10, xmm10
maxsd xmm10, xmm11
maxsd xmm10, xmm5
maxsd xmm11, xmm11
maxsd xmm11, xmm12
maxsd xmm11, xmm4
maxsd xmm12, xmm12
maxsd xmm12, xmm13
maxsd xmm12, xmm3
maxsd xmm13, xmm13
maxsd xmm13, xmm14
maxsd xmm13, xmm2
maxsd xmm14, xmm14
maxsd xmm14, xmm15
maxsd xmm14, xmm1
maxsd xmm15, xmm15
maxsd xmm15, xmm0
sqrtsd xmm0, xmm0
sqrtsd xmm0, xmm1
sqrtsd xmm0, xmm15
sqrtsd xmm1, xmm1
sqrtsd xmm1, xmm2
sqrtsd xmm1, xmm14
sqrtsd xmm2, xmm2
sqrtsd xmm2, xmm3
sqrtsd xmm2, xmm13
sqrtsd xmm3, xmm3
sqrtsd xmm3, xmm4
sqrtsd xmm3, xmm12
sqrtsd xmm4, xmm4
sqrtsd xmm4, xmm5
sqrtsd xmm4, xmm11
sqrtsd xmm5, xmm5
sqrtsd xmm5, xmm6
sqrtsd xmm5, xmm10
sqrtsd xmm6, xmm6
sqrtsd xmm6, xmm7
sqrtsd xmm6, xmm9
sqrtsd xmm7, xmm7
sqrtsd xmm7, xmm8
sqrtsd xmm8, xmm8
sqrtsd xmm8, xmm9
sqrtsd xmm8, xmm7
sqrtsd xmm9, xmm9
sqrtsd xmm9, xmm10
sqrtsd xmm9, xmm6
sqrtsd xmm10, xmm10
sqrtsd xmm10, xmm11
sqrtsd xmm10, xmm5
sqrtsd xmm11, xmm11
sqrtsd xmm11, xmm12
sqrtsd xmm11, xmm4
sqrtsd xmm12, xmm12
sqrtsd xmm12, xmm13
sqrtsd xmm12, xmm3
sqrtsd xmm13, xmm13
sqrtsd xmm13, xmm14
sqrtsd xmm13, xmm2
sqrtsd xmm14, xmm14
sqrtsd xmm14, xmm15
sqrtsd xmm14, xmm1
sqrtsd xmm15, xmm15
sqrtsd xmm15, xmm0
addss xmm0, xmm0
addss xmm0, xmm1
addss xmm0, xmm15
addss xmm1, xmm1
addss xmm1, xmm2
addss xmm1, xmm14
addss xmm2, xmm2
addss xmm2, xmm3
addss xmm2, xmm13
addss xmm3, xmm3
addss xmm3, xmm4
addss xmm3, xmm12
addss xmm4, xmm4
addss xmm4, xmm5
addss xmm4, xmm11
addss xmm5, xmm5
addss xmm5, xmm6
addss xmm5, xmm10
addss xmm6, xmm6
addss xmm6, xmm7
addss xmm6, xmm9
addss xmm7, xmm7
addss xmm7, xmm8
addss xmm8, xmm8
addss xmm8, xmm9
addss xmm8, xmm7
addss xmm9, xmm9
addss xmm9, xmm10
addss xmm9, xmm6
addss xmm10, xmm10
addss xmm10, xmm11
addss xmm10, xmm5
addss xmm11, xmm11
addss xmm11, xmm12
addss xmm11, xmm4
addss xmm12, xmm12
addss xmm12, xmm13
addss xmm12, xmm3
addss xmm13, xmm13
addss xmm13, xmm14
addss xmm13, xmm2
addss xmm14, xmm14
addss xmm14, xmm15
addss xmm14, xmm1
addss xmm15, xmm15
addss xmm15, xmm0
mulss xmm0, xmm0
mulss xmm0, xmm1
mulss xmm0, xmm15
mulss xmm1, xmm1
mulss xmm1, xmm2
mulss xmm1, xmm14
mulss xmm2, xmm2
mulss xmm2, xmm3
mulss xmm2, xmm13
mulss xmm3, xmm3
mulss xmm3, xmm4
mulss xmm3, xmm12
mulss xmm4, xmm4
mulss xmm4, xmm5
mulss xmm4, xmm11
mulss xmm5, xmm5
mulss xmm5, xmm6
mulss xmm5, xmm10
mulss xmm6, xmm6
mulss xmm6, xmm7
mulss xmm6, xmm9
mulss xmm7, xmm7
mulss xmm7, xmm8
mulss xmm8, xmm8
mulss xmm8, xmm9
mulss xmm8, xmm7
mulss xmm9, xmm9
mulss xmm9, xmm10
mulss xmm9, xmm6
mulss xmm10, xmm10
mulss xmm10, xmm11
mulss xmm10, xmm5
mulss xmm11, xmm11
mulss xmm11, xmm12
mulss xmm11, xmm4
mulss xmm12, xmm12
mulss xmm12, xmm13
mulss xmm12, xmm3
mulss xmm13, xmm13
mulss xmm13, xmm14
mulss xmm13, xmm2
mulss xmm14, xmm14
mulss xmm14, xmm15
mulss xmm14, xmm1
mulss xmm15, xmm15
mulss xmm15, xmm0
subss xmm0, xmm0
subss xmm0, xmm1
subss xmm0, xmm15
subss xmm1, xmm1
subss xmm1, xmm2
subss xmm1, xmm14
subss xmm2, xmm2
subss xmm2, xmm3
subss xmm2, xmm13
subss xmm3, xmm3
subss xmm3, xmm4
subss xmm3, xmm12
subss xmm4, xmm4
subss xmm4, xmm5
subss xmm4, xmm11
subss xmm5, xmm5
subss xmm5, xmm6
subss xmm5, xmm10
subss xmm6, xmm6
subss xmm6, xmm7
subss xmm6, xmm9
subss xmm7, xmm7
subss xmm7, xmm8
subss xmm8, xmm8
subss xmm8, xmm9
subss xmm8, xmm7
subss xmm9, xmm9
subss xmm9, xmm10
subss xmm9, xmm6
subss xmm10, xmm10
subss xmm10, xmm11
subss xmm10, xmm5
subss xmm11, xmm11
subss xmm11, xmm12
subss xmm11, xmm4
subss xmm12, xmm12
subss xmm12, xmm13
subss xmm12, xmm3
subss xmm13, xmm13
subss xmm13, xmm14
subss xmm13, xmm2
subss xmm14, xmm14
subss xmm14, xmm15
subss xmm14, xmm1
subss xmm15, xmm15
subss xmm15, xmm0
minss xmm0, xmm0
minss xmm0, xmm1
minss xmm0, xmm15
minss xmm1, xmm1
minss xmm1, xmm2
minss xmm1, xmm14
minss xmm2, xmm2
minss xmm2, xmm3
minss xmm2, xmm13
minss xmm3, xmm3
minss xmm3, xmm4
minss xmm3, xmm12
minss xmm4, xmm4
minss xmm4, xmm5
minss xmm4, xmm11
minss xmm5, xmm5
minss xmm5, xmm6
minss xmm5, xmm10
minss xmm6, xmm6
minss xmm6, xmm7
minss xmm6, xmm9
minss xmm7, xmm7
minss xmm7, xmm8
minss xmm8, xmm8
minss xmm8, xmm9
minss xmm8, xmm7
minss xmm9, xmm9
minss xmm9, xmm10
minss xmm9, xmm6
minss xmm10, xmm10
minss xmm10, xmm11
minss xmm10, xmm5
minss xmm11, xmm11
minss xmm11, xmm12
minss xmm11, xmm4
minss xmm12, xmm12
minss xmm12, xmm13
minss xmm12, xmm3
minss xmm13, xmm13
minss xmm13, xmm14
minss xmm13, xmm2
minss xmm14, xmm14
minss xmm14, xmm15
minss xmm14, xmm1
minss xmm15, xmm15
minss xmm15, xmm0
divss xmm0, xmm0
divss xmm0, xmm1
divss xmm0, xmm15
divss xmm1, xmm1
divss xmm1, xmm2
divss xmm1, xmm14
divss xmm2, xmm2
divss xmm2, xmm3
divss xmm2, xmm13
divss xmm3, xmm3
divss xmm3, xmm4
divss xmm3, xmm12
divss xmm4, xmm4
divss xmm4, xmm5
divss xmm4, xmm11
divss xmm5, xmm5
divss xmm5, xmm6
divss xmm5, xmm10
divss xmm6, xmm6
divss xmm6, xmm7
divss xmm6, xmm9
divss xmm7, xmm7
divss xmm7, xmm8
divss xmm8, xmm8
divss xmm8, xmm9
divss xmm8, xmm7
divss xmm9, xmm9
divss xmm9, xmm10
divss xmm9, xmm6
divss xmm10, xmm10
divss xmm10, xmm11
divss xmm10, xmm5
divss xmm11, xmm11
divss xmm11, xmm12
divss xmm11, xmm4
divss xmm12, xmm12
divss xmm12, xmm13
divss xmm12, xmm3
divss xmm13, xmm13
divss xmm13, xmm14
divss xmm13, xmm2
divss xmm14, xmm14
divss xmm14, xmm15
divss xmm14, xmm1
divss xmm15, xmm15
divss xmm15, xmm0
maxss xmm0, xmm0
maxss xmm0, xmm1
maxss xmm0, xmm15
maxss xmm1, xmm1
maxss xmm1, xmm2
maxss xmm1, xmm14
maxss xmm2, xmm2
maxss xmm2, xmm3
maxss xmm2, xmm13
maxss xmm3, xmm3
maxss xmm3, xmm4
maxss xmm3, xmm12
maxss xmm4, xmm4
maxss xmm4, xmm5
maxss xmm4, xmm11
maxss xmm5, xmm5
maxss xmm5, xmm6
maxss xmm5, xmm10
maxss xmm6, xmm6
maxss xmm6, xmm7
maxss xmm6, xmm9
maxss xmm7, xmm7
maxss xmm7, xmm8
maxss xmm8, xmm8
maxss xmm8, xmm9
maxss xmm8, xmm7
maxss xmm9, xmm9
maxss xmm9, xmm10
maxss xmm9, xmm6
maxss xmm10, xmm10
maxss xmm10, xmm11
maxss xmm10, xmm5
maxss xmm11, xmm11
maxss xmm11, xmm12
maxss xmm11, xmm4
maxss xmm12, xmm12
maxss xmm12, xmm13
maxss xmm12, xmm3
maxss xmm13, xmm13
maxss xmm13, xmm14
maxss xmm13, xmm2
maxss xmm14, xmm14
maxss xmm14, xmm15
maxss xmm14, xmm1
maxss xmm15, xmm15
maxss xmm15, xmm0
sqrtss xmm0, xmm0
sqrtss xmm0, xmm1
sqrtss xmm0, xmm15
sqrtss xmm1, xmm1
sqrtss xmm1, xmm2
sqrtss xmm1, xmm14
sqrtss xmm2, xmm2
sqrtss xmm2, xmm3
sqrtss xmm2, xmm13
sqrtss xmm3, xmm3
sqrtss xmm3, xmm4
sqrtss xmm3, xmm12
sqrtss xmm4, xmm4
sqrtss xmm4, xmm5
sqrtss xmm4, xmm11
sqrtss xmm5, xmm5
sqrtss xmm5, xmm6
sqrtss xmm5, xmm10
sqrtss xmm6, xmm6
sqrtss xmm6, xmm7
sqrtss xmm6, xmm9
sqrtss xmm7, xmm7
sqrtss xmm7, xmm8
sqrtss xmm8, xmm8
sqrtss xmm8, xmm9
sqrtss xmm8, xmm7
sqrtss xmm9, xmm9
sqrtss xmm9, xmm10
sqrtss xmm9, xmm6
sqrtss xmm10, xmm10
sqrtss xmm10, xmm11
sqrtss xmm10, xmm5
sqrtss xmm11, xmm11
sqrtss xmm11, xmm12
sqrtss xmm11, xmm4
sqrtss xmm12, xmm12
sqrtss xmm12, xmm13
sqrtss xmm12, xmm3
sqrtss xmm13, xmm13
sqrtss xmm13, xmm14
sqrtss xmm13, xmm2
sqrtss xmm14, xmm14
sqrtss xmm14, xmm15
sqrtss xmm14, xmm1
sqrtss xmm15, xmm15
sqrtss xmm15, xmm0
ucomisd xmm0, xmm0
ucomisd xmm0, xmm1
ucomisd xmm0, xmm15
ucomisd xmm1, xmm1
ucomisd xmm1, xmm2
ucomisd xmm1, xmm14
ucomisd xmm2, xmm2
ucomisd xmm2, xmm3
ucomisd xmm2, xmm13
ucomisd xmm3, xmm3
ucomisd xmm3, xmm4
ucomisd xmm3, xmm12
ucomisd xmm4, xmm4
ucomisd xmm4, xmm5
ucomisd xmm4, xmm11
ucomisd xmm5, xmm5
ucomisd xmm5, xmm6
ucomisd xmm5, xmm10
ucomisd xmm6, xmm6
ucomisd xmm6, xmm7
ucomisd xmm6, xmm9
ucomisd xmm7, xmm7
ucomisd xmm7, xmm8
ucomisd xmm8, xmm8
ucomisd xmm8, xmm9
ucomisd xmm8, xmm7
ucomisd xmm9, xmm9
ucomisd xmm9, xmm10
ucomisd xmm9, xmm6
ucomisd xmm10, xmm10
ucomisd xmm10, xmm11
ucomisd xmm10, xmm5
ucomisd xmm11, xmm11
ucomisd xmm11, xmm12
ucomisd xmm11, xmm4
ucomisd xmm12, xmm12
ucomisd xmm12, xmm13
ucomisd xmm12, xmm3
ucomisd xmm13, xmm13
ucomisd xmm13, xmm14
ucomisd xmm13, xmm2
ucomisd xmm14, xmm14
ucomisd xmm14, xmm15
ucomisd xmm14, xmm1
ucomisd xmm15, xmm15
ucomisd xmm15, xmm0
comisd xmm0, xmm0
comisd xmm0, xmm1
comisd xmm0, xmm15
comisd xmm1, xmm1
comisd xmm1, xmm2
comisd xmm1, xmm14
comisd xmm2, xmm2
comisd xmm2, xmm3
comisd xmm2, xmm13
comisd xmm3, xmm3
comisd xmm3, xmm4
comisd xmm3, xmm12
comisd xmm4, xmm4
comisd xmm4, xmm5
comisd xmm4, xmm11
comisd xmm5, xmm5
comisd xmm5, xmm6
comisd xmm5, xmm10
comisd xmm6, xmm6
comisd xmm6, xmm7
comisd xmm6, xmm9
comisd xmm7, xmm7
comisd xmm7, xmm8
comisd xmm8, xmm8
comisd xmm8, xmm9
comisd xmm8, xmm7
comisd xmm9, xmm9
comisd xmm9, xmm10
comisd xmm9, xmm6
comisd xmm10, xmm10
comisd xmm10, xmm11
comisd xmm10, xmm5
comisd xmm11, xmm11
comisd xmm11, xmm12
comisd xmm11, xmm4
comisd xmm12, xmm12
comisd xmm12, xmm13
comisd xmm12, xmm3
comisd xmm13, xmm13
comisd xmm13, xmm14
comisd xmm13, xmm2
comisd xmm14, xmm14
comisd xmm14, xmm15
comisd xmm14, xmm1
comisd xmm15, xmm15
comisd xmm15, xmm0
ucomiss xmm0, xmm0
ucomiss xmm0, xmm1
ucomiss xmm0, xmm15
ucomiss xmm1, xmm1
ucomiss xmm1, xmm2
ucomiss xmm1, xmm14
ucomiss xmm2, xmm2
ucomiss xmm2, xmm3
ucomiss xmm2, xmm13
ucomiss xmm3, xmm3
ucomiss xmm3, xmm4
ucomiss xmm3, xmm12
ucomiss xmm4, xmm4
ucomiss xmm4, xmm5
ucomiss xmm4, xmm11
ucomiss xmm5, xmm5
ucomiss xmm5, xmm6
ucomiss xmm5, xmm10
ucomiss xmm6, xmm6
ucomiss xmm6, xmm7
ucomiss xmm6, xmm9
ucomiss xmm7, xmm7
ucomiss xmm7, xmm8
ucomiss xmm8, xmm8
ucomiss xmm8, xmm9
ucomiss xmm8, xmm7
ucomiss xmm9, xmm9
ucomiss xmm9, xmm10
ucomiss xmm9, xmm6
ucomiss xmm10, xmm10
ucomiss xmm10, xmm11
ucomiss xmm10, xmm5
ucomiss xmm11, xmm11
ucomiss xmm11, xmm12
ucomiss xmm11, xmm4
ucomiss xmm12, xmm12
ucomiss xmm12, xmm13
ucomiss xmm12, xmm3
ucomiss xmm13, xmm13
ucomiss xmm13, xmm14
ucomiss xmm13, xmm2
ucomiss xmm14, xmm14
ucomiss xmm14, xmm15
ucomiss xmm14, xmm1
ucomiss xmm15, xmm15
ucomiss xmm15, xmm0
comiss xmm0, xmm0
comiss xmm0, xmm1
comiss xmm0, xmm15
comiss xmm1, xmm1
comiss xmm1, xmm2
comiss xmm1, xmm14
comiss xmm2, xmm2
comiss xmm2, xmm3
comiss xmm2, xmm13
comiss xmm3, xmm3
comiss xmm3, xmm4
comiss xmm3, xmm12
comiss xmm4, xmm4
comiss xmm4, xmm5
comiss xmm4, xmm11
comiss xmm5, xmm5
comiss xmm5, xmm6
comiss xmm5, xmm10
comiss xmm6, xmm6
comiss xmm6, xmm7
comiss xmm6, xmm9
comiss xmm7, xmm7
comiss xmm7, xmm8
comiss xmm8, xmm8
comiss xmm8, xmm9
comiss xmm8, xmm7
comiss xmm9, xmm9
comiss xmm9, xmm10
comiss xmm9, xmm6
comiss xmm10, xmm10
comiss xmm10, xmm11
comiss xmm10, xmm5
comiss xmm11, xmm11
comiss xmm11, xmm12
comiss xmm11, xmm4
comiss xmm12, xmm12
comiss xmm12, xmm13
comiss xmm12, xmm3
comiss xmm13, xmm13
comiss xmm13, xmm14
comiss xmm13, xmm2
comiss xmm14, xmm14
comiss xmm14, xmm15
comiss xmm14, xmm1
comiss xmm15, xmm15
comiss xmm15, xmm0
cvtss2sd xmm0, xmm0
cvtss2sd xmm0, xmm1
cvtss2sd xmm0, xmm15
cvtss2sd xmm1, xmm1
cvtss2sd xmm1, xmm2
cvtss2sd xmm1, xmm14
cvtss2sd xmm2, xmm2
cvtss2sd xmm2, xmm3
cvtss2sd xmm2, xmm13
cvtss2sd xmm3, xmm3
cvtss2sd xmm3, xmm4
cvtss2sd xmm3, xmm12
cvtss2sd xmm4, xmm4
cvtss2sd xmm4, xmm5
cvtss2sd xmm4, xmm11
cvtss2sd xmm5, xmm5
cvtss2sd xmm5, xmm6
cvtss2sd xmm5, xmm10
cvtss2sd xmm6, xmm6
cvtss2sd xmm6, xmm7
cvtss2sd xmm6, xmm9
cvtss2sd xmm7, xmm7
cvtss2sd xmm7, xmm8
cvtss2sd xmm8, xmm8
cvtss2sd xmm8, xmm9
cvtss2sd xmm8, xmm7
cvtss2sd xmm9, xmm9
cvtss2sd xmm9, xmm10
cvtss2sd xmm9, xmm6
cvtss2sd xmm10, xmm10
cvtss2sd xmm10, xmm11
cvtss2sd xmm10, xmm5
cvtss2sd xmm11, xmm11
cvtss2sd xmm11, xmm12
cvtss2sd xmm11, xmm4
cvtss2sd xmm12, xmm12
cvtss2sd xmm12, xmm13
cvtss2sd xmm12, xmm3
cvtss2sd xmm13, xmm13
cvtss2sd xmm13, xmm14
cvtss2sd xmm13, xmm2
cvtss2sd xmm14, xmm14
cvtss2sd xmm14, xmm15
cvtss2sd xmm14, xmm1
cvtss2sd xmm15, xmm15
cvtss2sd xmm15, xmm0
cvtsd2ss xmm0, xmm0
cvtsd2ss xmm0, xmm1
cvtsd2ss xmm0, xmm15
cvtsd2ss xmm1, xmm1
cvtsd2ss xmm1, xmm2
cvtsd2ss xmm1, xmm14
cvtsd2ss xmm2, xmm2
cvtsd2ss xmm2, xmm3
cvtsd2ss xmm2, xmm13
cvtsd2ss xmm3, xmm3
cvtsd2ss xmm3, xmm4
cvtsd2ss xmm3, xmm12
cvtsd2ss xmm4, xmm4
cvtsd2ss xmm4, xmm5
cvtsd2ss xmm4, xmm11
cvtsd2ss xmm5, xmm5
cvtsd2ss xmm5, xmm6
cvtsd2ss xmm5, xmm10
cvtsd2ss xmm6, xmm6
cvtsd2ss xmm6, xmm7
cvtsd2ss xmm6, xmm9
cvtsd2ss xmm7, xmm7
cvtsd2ss xmm7, xmm8
cvtsd2ss xmm8, xmm8
cvtsd2ss xmm8, xmm9
cvtsd2ss xmm8, xmm7
cvtsd2ss xmm9, xmm9
cvtsd2ss xmm9, xmm10
cvtsd2ss xmm9, xmm6
cvtsd2ss xmm10, xmm10
cvtsd2ss xmm10, xmm11
cvtsd2ss xmm10, xmm5
cvtsd2ss xmm11, xmm11
cvtsd2ss xmm11, xmm12
cvtsd2ss xmm11, xmm4
cvtsd2ss xmm12, xmm12
cvtsd2ss xmm12, xmm13
cvtsd2ss xmm12, xmm3
cvtsd2ss xmm13, xmm13
cvtsd2ss xmm13, xmm14
cvtsd2ss xmm13, xmm2
cvtsd2ss xmm14, xmm14
cvtsd2ss xmm14, xmm15
cvtsd2ss xmm14, xmm1
cvtsd2ss xmm15, xmm15
cvtsd2ss xmm15, xmm0
andpd xmm0, xmm0
andpd xmm0, xmm1
andpd xmm0, xmm15
andpd xmm1, xmm1
andpd xmm1, xmm2
andpd xmm1, xmm14
andpd xmm2, xmm2
andpd xmm2, xmm3
andpd xmm2, xmm13
andpd xmm3, xmm3
andpd xmm3, xmm4
andpd xmm3, xmm12
andpd xmm4, xmm4
andpd xmm4, xmm5
andpd xmm4, xmm11
andpd xmm5, xmm5
andpd xmm5, xmm6
andpd xmm5, xmm10
andpd xmm6, xmm6
andpd xmm6, xmm7
andpd xmm6, xmm9
andpd xmm7, xmm7
andpd xmm7, xmm8
andpd xmm8, xmm8
andpd xmm8, xmm9
andpd xmm8, xmm7
andpd xmm9, xmm9
andpd xmm9, xmm10
andpd xmm9, xmm6
andpd xmm10, xmm10
andpd xmm10, xmm11
andpd xmm10, xmm5
andpd xmm11, xmm11
andpd xmm11, xmm12
andpd xmm11, xmm4
andpd xmm12, xmm12
andpd xmm12, xmm13
andpd xmm12, xmm3
andpd xmm13, xmm13
andpd xmm13, xmm14
andpd xmm13, xmm2
andpd xmm14, xmm14
andpd xmm14, xmm15
andpd xmm14, xmm1
andpd xmm15, xmm15
andpd xmm15, xmm0
andnpd xmm0, xmm0
andnpd xmm0, xmm1
andnpd xmm0, xmm15
andnpd xmm1, xmm1
andnpd xmm1, xmm2
andnpd xmm1, xmm14
andnpd xmm2, xmm2
andnpd xmm2, xmm3
andnpd xmm2, xmm13
andnpd xmm3, xmm3
andnpd xmm3, xmm4
andnpd xmm3, xmm12
andnpd xmm4, xmm4
andnpd xmm4, xmm5
andnpd xmm4, xmm11
andnpd xmm5, xmm5
andnpd xmm5, xmm6
andnpd xmm5, xmm10
andnpd xmm6, xmm6
andnpd xmm6, xmm7
andnpd xmm6, xmm9
andnpd xmm7, xmm7
andnpd xmm7, xmm8
andnpd xmm8, xmm8
andnpd xmm8, xmm9
andnpd xmm8, xmm7
andnpd xmm9, xmm9
andnpd xmm9, xmm10
andnpd xmm9, xmm6
andnpd xmm10, xmm10
andnpd xmm10, xmm11
andnpd xmm10, xmm5
andnpd xmm11, xmm11
andnpd xmm11, xmm12
andnpd xmm11, xmm4
andnpd xmm12, xmm12
andnpd xmm12, xmm13
andnpd xmm12, xmm3
andnpd xmm13, xmm13
andnpd xmm13, xmm14
andnpd xmm13, xmm2
andnpd xmm14, xmm14
andnpd xmm14, xmm15
andnpd xmm14, xmm1
andnpd xmm15, xmm15
andnpd xmm15, xmm0
orpd xmm0, xmm0
orpd xmm0, xmm1
orpd xmm0, xmm15
orpd xmm1, xmm1
orpd xmm1, xmm2
orpd xmm1, xmm14
orpd xmm2, xmm2
orpd xmm2, xmm3
orpd xmm2, xmm13
orpd xmm3, xmm3
orpd xmm3, xmm4
orpd xmm3, xmm12
orpd xmm4, xmm4
orpd xmm4, xmm5
orpd xmm4, xmm11
orpd xmm5, xmm5
orpd xmm5, xmm6
orpd xmm5, xmm10
orpd xmm6, xmm6
orpd xmm6, xmm7
orpd xmm6, xmm9
orpd xmm7, xmm7
orpd xmm7, xmm8
orpd xmm8, xmm8
orpd xmm8, xmm9
orpd xmm8, xmm7
orpd xmm9, xmm9
orpd xmm9, xmm10
orpd xmm9, xmm6
orpd xmm10, xmm10
orpd xmm10, xmm11
orpd xmm10, xmm5
orpd xmm11, xmm11
orpd xmm11, xmm12
orpd xmm11, xmm4
orpd xmm12, xmm12
orpd xmm12, xmm13
orpd xmm12, xmm3
orpd xmm13, xmm13
orpd xmm13, xmm14
orpd xmm13, xmm2
orpd xmm14, xmm14
orpd xmm14, xmm15
orpd xmm14, xmm1
orpd xmm15, xmm15
orpd xmm15, xmm0
xorpd xmm0, xmm0
xorpd xmm0, xmm1
xorpd xmm0, xmm15
xorpd xmm1, xmm1
xorpd xmm1, xmm2
xorpd xmm1, xmm14
xorpd xmm2, xmm2
xorpd xmm2, xmm3
xorpd xmm2, xmm13
xorpd xmm3, xmm3
xorpd xmm3, xmm4
xorpd xmm3, xmm12
xorpd xmm4, xmm4
xorpd xmm4, xmm5
xorpd xmm4, xmm11
xorpd xmm5, xmm5
xorpd xmm5, xmm6
xorpd xmm5, xmm10
xorpd xmm6, xmm6
xorpd xmm6, xmm7
xorpd xmm6, xmm9
xorpd xmm7, xmm7
xorpd xmm7, xmm8
xorpd xmm8, xmm8
xorpd xmm8, xmm9
xorpd xmm8, xmm7
xorpd xmm9, xmm9
xorpd xmm9, xmm10
xorpd xmm9, xmm6
xorpd xmm10, xmm10
xorpd xmm10, xmm11
xorpd xmm10, xmm5
xorpd xmm11, xmm11
xorpd xmm11, xmm12
xorpd xmm11, xmm4
xorpd xmm12, xmm12
xorpd xmm12, xmm13
xorpd xmm12, xmm3
xorpd xmm13, xmm13
xorpd xmm13, xmm14
xorpd xmm13, xmm2
xorpd xmm14, xmm14
xorpd xmm14, xmm15
xorpd xmm14, xmm1
xorpd xmm15, xmm15
xorpd xmm15, xmm0
andps xmm0, xmm0
andps xmm0, xmm1
andps xmm0, xmm15
andps xmm1, xmm1
andps xmm1, xmm2
andps xmm1, xmm14
andps xmm2, xmm2
andps xmm2, xmm3
andps xmm2, xmm13
andps xmm3, xmm3
andps xmm3, xmm4
andps xmm3, xmm12
andps xmm4, xmm4
andps xmm4, xmm5
andps xmm4, xmm11
andps xmm5, xmm5
andps xmm5, xmm6
andps xmm5, xmm10
andps xmm6, xmm6
andps xmm6, xmm7
andps xmm6, xmm9
andps xmm7, xmm7
andps xmm7, xmm8
andps xmm8, xmm8
andps xmm8, xmm9
andps xmm8, xmm7
andps xmm9, xmm9
andps xmm9, xmm10
andps xmm9, xmm6
andps xmm10, xmm10
andps xmm10, xmm11
andps xmm10, xmm5
andps xmm11, xmm11
andps xmm11, xmm12
andps xmm11, xmm4
andps xmm12, xmm12
andps xmm12, xmm13
andps xmm12, xmm3
andps xmm13, xmm13
andps xmm13, xmm14
andps xmm13, xmm2
andps xmm14, xmm14
andps xmm14, xmm15
andps xmm14, xmm1
andps xmm15, xmm15
andps xmm15, xmm0
xorps xmm0, xmm0
xorps xmm0, xmm1
xorps xmm0, xmm15
xorps xmm1, xmm1
xorps xmm1, xmm2
xorps xmm1, xmm14
xorps xmm2, xmm2
xorps xmm2, xmm3
xorps xmm2, xmm13
xorps xmm3, xmm3
xorps xmm3, xmm4
xorps xmm3, xmm12
xorps xmm4, xmm4
xorps xmm4, xmm5
xorps xmm4, xmm11
xorps xmm5, xmm5
xorps xmm5, xmm6
xorps xmm5, xmm10
xorps xmm6, xmm6
xorps xmm6, xmm7
xorps xmm6, xmm9
xorps xmm7, xmm7
xorps xmm7, xmm8
xorps xmm8, xmm8
xorps xmm8, xmm9
xorps xmm8, xmm7
xorps xmm9, xmm9
xorps xmm9, xmm10
xorps xmm9, xmm6
xorps xmm10, xmm10
xorps xmm10, xmm11
xorps xmm10, xmm5
xorps xmm11, xmm11
xorps xmm11, xmm12
xorps xmm11, xmm4
xorps xmm12, xmm12
xorps xmm12, xmm13
xorps xmm12, xmm3
xorps xmm13, xmm13
xorps xmm13, xmm14
xorps xmm13, xmm2
xorps xmm14, xmm14
xorps xmm14, xmm15
xorps xmm14, xmm1
xorps xmm15, xmm15
xorps xmm15, xmm0
pxor xmm0, xmm0
pxor xmm0, xmm1
pxor xmm0, xmm15
pxor xmm1, xmm1
pxor xmm1, xmm2
pxor xmm1, xmm14
pxor xmm2, xmm2
pxor xmm2, xmm3
pxor xmm2, xmm13
pxor xmm3, xmm3
pxor xmm3, xmm4
pxor xmm3, xmm12
pxor xmm4, xmm4
pxor xmm4, xmm5
pxor xmm4, xmm11
pxor xmm5, xmm5
pxor xmm5, xmm6
pxor xmm5, xmm10
pxor xmm6, xmm6
pxor xmm6, xmm7
pxor xmm6, xmm9
pxor xmm7, xmm7
pxor xmm7, xmm8
pxor xmm8, xmm8
pxor xmm8, xmm9
pxor xmm8, xmm7
pxor xmm9, xmm9
pxor xmm9, xmm10
pxor xmm9, xmm6
pxor xmm10, xmm10
pxor xmm10, xmm11
pxor xmm10, xmm5
pxor xmm11, xmm11
pxor xmm11, xmm12
pxor xmm11, xmm4
pxor xmm12, xmm12
pxor xmm12, xmm13
pxor xmm12, xmm3
pxor xmm13, xmm13
pxor xmm13, xmm14
pxor xmm13, xmm2
pxor xmm14, xmm14
pxor xmm14, xmm15
pxor xmm14, xmm1
pxor xmm15, xmm15
pxor xmm15, xmm0
pcmpeqb xmm0, xmm0
pcmpeqb xmm0, xmm1
pcmpeqb xmm0, xmm15
pcmpeqb xmm1, xmm1
pcmpeqb xmm1, xmm2
pcmpeqb xmm1, xmm14
pcmpeqb xmm2, xmm2
pcmpeqb xmm2, xmm3
pcmpeqb xmm2, xmm13
pcmpeqb xmm3, xmm3
pcmpeqb xmm3, xmm4
pcmpeqb xmm3, xmm12
pcmpeqb xmm4, xmm4
pcmpeqb xmm4, xmm5
pcmpeqb xmm4, xmm11
pcmpeqb xmm5, xmm5
pcmpeqb xmm5, xmm6
pcmpeqb xmm5, xmm10
pcmpeqb xmm6, xmm6
pcmpeqb xmm6, xmm7
pcmpeqb xmm6, xmm9
pcmpeqb xmm7, xmm7
pcmpeqb xmm7, xmm8
pcmpeqb xmm8, xmm8
pcmpeqb xmm8, xmm9
pcmpeqb xmm8, xmm7
pcmpeqb xmm9, xmm9
pcmpeqb xmm9, xmm10
pcmpeqb xmm9, xmm6
pcmpeqb xmm10, xmm10
pcmpeqb xmm10, xmm11
pcmpeqb xmm10, xmm5
pcmpeqb xmm11, xmm11
pcmpeqb xmm11, xmm12
pcmpeqb xmm11, xmm4
pcmpeqb xmm12, xmm12
pcmpeqb xmm12, xmm13
pcmpeqb xmm12, xmm3
pcmpeqb xmm13, xmm13
pcmpeqb xmm13, xmm14
pcmpeqb xmm13, xmm2
pcmpeqb xmm14, xmm14
pcmpeqb xmm14, xmm15
pcmpeqb xmm14, xmm1
pcmpeqb xmm15, xmm15
pcmpeqb xmm15, xmm0
pand xmm0, xmm0
pand xmm0, xmm1
pand xmm0, xmm15
pand xmm1, xmm1
pand xmm1, xmm2
pand xmm1, xmm14
pand xmm2, xmm2
pand xmm2, xmm3
pand xmm2, xmm13
pand xmm3, xmm3
pand xmm3, xmm4
pand xmm3, xmm12
pand xmm4, xmm4
pand xmm4, xmm5
pand xmm4, xmm11
pand xmm5, xmm5
pand xmm5, xmm6
pand xmm5, xmm10
pand xmm6, xmm6
pand xmm6, xmm7
pand xmm6, xmm9
pand xmm7, xmm7
pand xmm7, xmm8
pand xmm8, xmm8
pand xmm8, xmm9
pand xmm8, xmm7
pand xmm9, xmm9
pand xmm9, xmm10
pand xmm9, xmm6
pand xmm10, xmm10
pand xmm10, xmm11
pand xmm10, xmm5
pand xmm11, xmm11
pand xmm11, xmm12
pand xmm11, xmm4
pand xmm12, xmm12
pand xmm12, xmm13
pand xmm12, xmm3
pand xmm13, xmm13
pand xmm13, xmm14
pand xmm13, xmm2
pand xmm14, xmm14
pand xmm14, xmm15
pand xmm14, xmm1
pand xmm15, xmm15
pand xmm15, xmm0
por xmm0, xmm0
por xmm0, xmm1
por xmm0, xmm15
por xmm1, xmm1
por xmm1, xmm2
por xmm1, xmm14
por xmm2, xmm2
por xmm2, xmm3
por xmm2, xmm13
por xmm3, xmm3
por xmm3, xmm4
por xmm3, xmm12
por xmm4, xmm4
por xmm4, xmm5
por xmm4, xmm11
por xmm5, xmm5
por xmm5, xmm6
por xmm5, xmm10
por xmm6, xmm6
por xmm6, xmm7
por xmm6, xmm9
por xmm7, xmm7
por xmm7, xmm8
por xmm8, xmm8
por xmm8, xmm9
por xmm8, xmm7
por xmm9, xmm9
por xmm9, xmm10
por xmm9, xmm6
por xmm10, xmm10
por xmm10, xmm11
por xmm10, xmm5
por xmm11, xmm11
por xmm11, xmm12
por xmm11, xmm4
por xmm12, xmm12
por xmm12, xmm13
por xmm12, xmm3
por xmm13, xmm13
por xmm13, xmm14
por xmm13, xmm2
por xmm14, xmm14
por xmm14, xmm15
por xmm14, xmm1
por xmm15, xmm15
por xmm15, xmm0
punpcklqdq xmm0, xmm0
punpcklqdq xmm0, xmm1
punpcklqdq xmm0, xmm15
punpcklqdq xmm1, xmm1
punpcklqdq xmm1, xmm2
punpcklqdq xmm1, xmm14
punpcklqdq xmm2, xmm2
punpcklqdq xmm2, xmm3
punpcklqdq xmm2, xmm13
punpcklqdq xmm3, xmm3
punpcklqdq xmm3, xmm4
punpcklqdq xmm3, xmm12
punpcklqdq xmm4, xmm4
punpcklqdq xmm4, xmm5
punpcklqdq xmm4, xmm11
punpcklqdq xmm5, xmm5
punpcklqdq xmm5, xmm6
punpcklqdq xmm5, xmm10
punpcklqdq xmm6, xmm6
punpcklqdq xmm6, xmm7
punpcklqdq xmm6, xmm9
punpcklqdq xmm7, xmm7
punpcklqdq xmm7, xmm8
punpcklqdq xmm8, xmm8
punpcklqdq xmm8, xmm9
punpcklqdq xmm8, xmm7
punpcklqdq xmm9, xmm9
punpcklqdq xmm9, xmm10
punpcklqdq xmm9, xmm6
punpcklqdq xmm10, xmm10
punpcklqdq xmm10, xmm11
punpcklqdq xmm10, xmm5
punpcklqdq xmm11, xmm11
punpcklqdq xmm11, xmm12
punpcklqdq xmm11, xmm4
punpcklqdq xmm12, xmm12
punpcklqdq xmm12, xmm13
punpcklqdq xmm12, xmm3
punpcklqdq xmm13, xmm13
punpcklqdq xmm13, xmm14
punpcklqdq xmm13, xmm2
punpcklqdq xmm14, xmm14
punpcklqdq xmm14, xmm15
punpcklqdq xmm14, xmm1
punpcklqdq xmm15, xmm15
punpcklqdq xmm15, xmm0
movsd xmm15, qword ptr [rax]
movsd xmm14, qword ptr [rcx + 8]
movsd xmm13, qword ptr [rdx - 8]
movsd xmm12, qword ptr [rbx + 127]
movsd xmm11, qword ptr [rsp - 128]
movsd xmm10, qword ptr [rbp + 128]
movsd xmm9, qword ptr [rsi - 129]
movsd xmm8, qword ptr [rdi + 305419896]
movsd xmm7, qword ptr [r8 + 2147483647]
movsd xmm6, qword ptr [r9 - 2147483648]
movsd xmm5, qword ptr [r10]
movsd xmm4, qword ptr [r11 + 8]
movsd xmm3, qword ptr [r12 - 8]
movsd xmm2, qword ptr [r13 + 127]
movsd xmm1, qword ptr [r14 - 128]
movsd xmm0, qword ptr [r15 + 128]
movsd xmm9, qword ptr [r12 + r13*8 + 8]
movss xmm15, dword ptr [rax]
movss xmm14, dword ptr [rcx + 8]
movss xmm13, dword ptr [rdx - 8]
movss xmm12, dword ptr [rbx + 127]
movss xmm11, dword ptr [rsp - 128]
movss xmm10, dword ptr [rbp + 128]
movss xmm9, dword ptr [rsi - 129]
movss xmm8, dword ptr [rdi + 305419896]
movss xmm7, dword ptr [r8 + 2147483647]
movss xmm6, dword ptr [r9 - 2147483648]
movss xmm5, dword ptr [r10]
movss xmm4, dword ptr [r11 + 8]
movss xmm3, dword ptr [r12 - 8]
movss xmm2, dword ptr [r13 + 127]
movss xmm1, dword ptr [r14 - 128]
movss xmm0, dword ptr [r15 + 128]
movss xmm9, dword ptr [r12 + r13*8 + 8]
movsd qword ptr [rax], xmm15
movsd qword ptr [rcx + 8], xmm14
movsd qword ptr [rdx - 8], xmm13
movsd qword ptr [rbx + 127], xmm12
movsd qword ptr [rsp - 128], xmm11
movsd qword ptr [rbp + 128], xmm10
movsd qword ptr [rsi - 129], xmm9
movsd qword ptr [rdi + 305419896], xmm8
movsd qword ptr [r8 + 2147483647], xmm7
movsd qword ptr [r9 - 2147483648], xmm6
movsd qword ptr [r10], xmm5
movsd qword ptr [r11 + 8], xmm4
movsd qword ptr [r12 - 8], xmm3
movsd qword ptr [r13 + 127], xmm2
movsd qword ptr [r14 - 128], xmm1
movsd qword ptr [r15 + 128], xmm0
movsd qword ptr [r12 + r13*8 + 8], xmm9
movss dword ptr [rax], xmm15
movss dword ptr [rcx + 8], xmm14
movss dword ptr [rdx - 8], xmm13
movss dword ptr [rbx + 127], xmm12
movss dword ptr [rsp - 128], xmm11
movss dword ptr [rbp + 128], xmm10
movss dword ptr [rsi - 129], xmm9
movss dword ptr [rdi + 305419896], xmm8
movss dword ptr [r8 + 2147483647], xmm7
movss dword ptr [r9 - 2147483648], xmm6
movss dword ptr [r10], xmm5
movss dword ptr [r11 + 8], xmm4
movss dword ptr [r12 - 8], xmm3
movss dword ptr [r13 + 127], xmm2
movss dword ptr [r14 - 128], xmm1
movss dword ptr [r15 + 128], xmm0
movss dword ptr [r12 + r13*8 + 8], xmm9
addsd xmm15, qword ptr [rax]
addsd xmm14, qword ptr [rcx + 8]
addsd xmm13, qword ptr [rdx - 8]
addsd xmm12, qword ptr [rbx + 127]
addsd xmm11, qword ptr [rsp - 128]
addsd xmm10, qword ptr [rbp + 128]
addsd xmm9, qword ptr [rsi - 129]
addsd xmm8, qword ptr [rdi + 305419896]
addsd xmm7, qword ptr [r8 + 2147483647]
addsd xmm6, qword ptr [r9 - 2147483648]
addsd xmm5, qword ptr [r10]
addsd xmm4, qword ptr [r11 + 8]
addsd xmm3, qword ptr [r12 - 8]
addsd xmm2, qword ptr [r13 + 127]
addsd xmm1, qword ptr [r14 - 128]
addsd xmm0, qword ptr [r15 + 128]
addsd xmm9, qword ptr [r12 + r13*8 + 8]
mulsd xmm15, qword ptr [rax]
mulsd xmm14, qword ptr [rcx + 8]
mulsd xmm13, qword ptr [rdx - 8]
mulsd xmm12, qword ptr [rbx + 127]
mulsd xmm11, qword ptr [rsp - 128]
mulsd xmm10, qword ptr [rbp + 128]
mulsd xmm9, qword ptr [rsi - 129]
mulsd xmm8, qword ptr [rdi + 305419896]
mulsd xmm7, qword ptr [r8 + 2147483647]
mulsd xmm6, qword ptr [r9 - 2147483648]
mulsd xmm5, qword ptr [r10]
mulsd xmm4, qword ptr [r11 + 8]
mulsd xmm3, qword ptr [r12 - 8]
mulsd xmm2, qword ptr [r13 + 127]
mulsd xmm1, qword ptr [r14 - 128]
mulsd xmm0, qword ptr [r15 + 128]
mulsd xmm9, qword ptr [r12 + r13*8 + 8]
subsd xmm15, qword ptr [rax]
subsd xmm14, qword ptr [rcx + 8]
subsd xmm13, qword ptr [rdx - 8]
subsd xmm12, qword ptr [rbx + 127]
subsd xmm11, qword ptr [rsp - 128]
subsd xmm10, qword ptr [rbp + 128]
subsd xmm9, qword ptr [rsi - 129]
subsd xmm8, qword ptr [rdi + 305419896]
subsd xmm7, qword ptr [r8 + 2147483647]
subsd xmm6, qword ptr [r9 - 2147483648]
subsd xmm5, qword ptr [r10]
subsd xmm4, qword ptr [r11 + 8]
subsd xmm3, qword ptr [r12 - 8]
subsd xmm2, qword ptr [r13 + 127]
subsd xmm1, qword ptr [r14 - 128]
subsd xmm0, qword ptr [r15 + 128]
subsd xmm9, qword ptr [r12 + r13*8 + 8]
divsd xmm15, qword ptr [rax]
divsd xmm14, qword ptr [rcx + 8]
divsd xmm13, qword ptr [rdx - 8]
divsd xmm12, qword ptr [rbx + 127]
divsd xmm11, qword ptr [rsp - 128]
divsd xmm10, qword ptr [rbp + 128]
divsd xmm9, qword ptr [rsi - 129]
divsd xmm8, qword ptr [rdi + 305419896]
divsd xmm7, qword ptr [r8 + 2147483647]
divsd xmm6, qword ptr [r9 - 2147483648]
divsd xmm5, qword ptr [r10]
divsd xmm4, qword ptr [r11 + 8]
divsd xmm3, qword ptr [r12 - 8]
divsd xmm2, qword ptr [r13 + 127]
divsd xmm1, qword ptr [r14 - 128]
divsd xmm0, qword ptr [r15 + 128]
divsd xmm9, qword ptr [r12 + r13*8 + 8]
addss xmm15, dword ptr [rax]
addss xmm14, dword ptr [rcx + 8]
addss xmm13, dword ptr [rdx - 8]
addss xmm12, dword ptr [rbx + 127]
addss xmm11, dword ptr [rsp - 128]
addss xmm10, dword ptr [rbp + 128]
addss xmm9, dword ptr [rsi - 129]
addss xmm8, dword ptr [rdi + 305419896]
addss xmm7, dword ptr [r8 + 2147483647]
addss xmm6, dword ptr [r9 - 2147483648]
addss xmm5, dword ptr [r10]
addss xmm4, dword ptr [r11 + 8]
addss xmm3, dword ptr [r12 - 8]
addss xmm2, dword ptr [r13 + 127]
addss xmm1, dword ptr [r14 - 128]
addss xmm0, dword ptr [r15 + 128]
addss xmm9, dword ptr [r12 + r13*8 + 8]
mulss xmm15, dword ptr [rax]
mulss xmm14, dword ptr [rcx + 8]
mulss xmm13, dword ptr [rdx - 8]
mulss xmm12, dword ptr [rbx + 127]
mulss xmm11, dword ptr [rsp - 128]
mulss xmm10, dword ptr [rbp + 128]
mulss xmm9, dword ptr [rsi - 129]
mulss xmm8, dword ptr [rdi + 305419896]
mulss xmm7, dword ptr [r8 + 2147483647]
mulss xmm6, dword ptr [r9 - 2147483648]
mulss xmm5, dword ptr [r10]
mulss xmm4, dword ptr [r11 + 8]
mulss xmm3, dword ptr [r12 - 8]
mulss xmm2, dword ptr [r13 + 127]
mulss xmm1, dword ptr [r14 - 128]
mulss xmm0, dword ptr [r15 + 128]
mulss xmm9, dword ptr [r12 + r13*8 + 8]
subss xmm15, dword ptr [rax]
subss xmm14, dword ptr [rcx + 8]
subss xmm13, dword ptr [rdx - 8]
subss xmm12, dword ptr [rbx + 127]
subss xmm11, dword ptr [rsp - 128]
subss xmm10, dword ptr [rbp + 128]
subss xmm9, dword ptr [rsi - 129]
subss xmm8, dword ptr [rdi + 305419896]
subss xmm7, dword ptr [r8 + 2147483647]
subss xmm6, dword ptr [r9 - 2147483648]
subss xmm5, dword ptr [r10]
subss xmm4, dword ptr [r11 + 8]
subss xmm3, dword ptr [r12 - 8]
subss xmm2, dword ptr [r13 + 127]
subss xmm1, dword ptr [r14 - 128]
subss xmm0, dword ptr [r15 + 128]
subss xmm9, dword ptr [r12 + r13*8 + 8]
divss xmm15, dword ptr [rax]
divss xmm14, dword ptr [rcx + 8]
divss xmm13, dword ptr [rdx - 8]
divss xmm12, dword ptr [rbx + 127]
divss xmm11, dword ptr [rsp - 128]
divss xmm10, dword ptr [rbp + 128]
divss xmm9, dword ptr [rsi - 129]
divss xmm8, dword ptr [rdi + 305419896]
divss xmm7, dword ptr [r8 + 2147483647]
divss xmm6, dword ptr [r9 - 2147483648]
divss xmm5, dword ptr [r10]
divss xmm4, dword ptr [r11 + 8]
divss xmm3, dword ptr [r12 - 8]
divss xmm2, dword ptr [r13 + 127]
divss xmm1, dword ptr [r14 - 128]
divss xmm0, dword ptr [r15 + 128]
divss xmm9, dword ptr [r12 + r13*8 + 8]
ucomisd xmm15, qword ptr [rax]
ucomisd xmm14, qword ptr [rcx + 8]
ucomisd xmm13, qword ptr [rdx - 8]
ucomisd xmm12, qword ptr [rbx + 127]
ucomisd xmm11, qword ptr [rsp - 128]
ucomisd xmm10, qword ptr [rbp + 128]
ucomisd xmm9, qword ptr [rsi - 129]
ucomisd xmm8, qword ptr [rdi + 305419896]
ucomisd xmm7, qword ptr [r8 + 2147483647]
ucomisd xmm6, qword ptr [r9 - 2147483648]
ucomisd xmm5, qword ptr [r10]
ucomisd xmm4, qword ptr [r11 + 8]
ucomisd xmm3, qword ptr [r12 - 8]
ucomisd xmm2, qword ptr [r13 + 127]
ucomisd xmm1, qword ptr [r14 - 128]
ucomisd xmm0, qword ptr [r15 + 128]
ucomisd xmm9, qword ptr [r12 + r13*8 + 8]
ucomiss xmm15, dword ptr [rax]
ucomiss xmm14, dword ptr [rcx + 8]
ucomiss xmm13, dword ptr [rdx - 8]
ucomiss xmm12, dword ptr [rbx + 127]
ucomiss xmm11, dword ptr [rsp - 128]
ucomiss xmm10, dword ptr [rbp + 128]
ucomiss xmm9, dword ptr [rsi - 129]
ucomiss xmm8, dword ptr [rdi + 305419896]
ucomiss xmm7, dword ptr [r8 + 2147483647]
ucomiss xmm6, dword ptr [r9 - 2147483648]
ucomiss xmm5, dword ptr [r10]
ucomiss xmm4, dword ptr [r11 + 8]
ucomiss xmm3, dword ptr [r12 - 8]
ucomiss xmm2, dword ptr [r13 + 127]
ucomiss xmm1, dword ptr [r14 - 128]
ucomiss xmm0, dword ptr [r15 + 128]
ucomiss xmm9, dword ptr [r12 + r13*8 + 8]
movdqu xmm15, xmmword ptr [rax]
movdqu xmm14, xmmword ptr [rcx + 8]
movdqu xmm13, xmmword ptr [rdx - 8]
movdqu xmm12, xmmword ptr [rbx + 127]
movdqu xmm11, xmmword ptr [rsp - 128]
movdqu xmm10, xmmword ptr [rbp + 128]
movdqu xmm9, xmmword ptr [rsi - 129]
movdqu xmm8, xmmword ptr [rdi + 305419896]
movdqu xmm7, xmmword ptr [r8 + 2147483647]
movdqu xmm6, xmmword ptr [r9 - 2147483648]
movdqu xmm5, xmmword ptr [r10]
movdqu xmm4, xmmword ptr [r11 + 8]
movdqu xmm3, xmmword ptr [r12 - 8]
movdqu xmm2, xmmword ptr [r13 + 127]
movdqu xmm1, xmmword ptr [r14 - 128]
movdqu xmm0, xmmword ptr [r15 + 128]
movdqu xmm9, xmmword ptr [r12 + r13*8 + 8]
movdqu xmmword ptr [rax], xmm15
movdqu xmmword ptr [rcx + 8], xmm14
movdqu xmmword ptr [rdx - 8], xmm13
movdqu xmmword ptr [rbx + 127], xmm12
movdqu xmmword ptr [rsp - 128], xmm11
movdqu xmmword ptr [rbp + 128], xmm10
movdqu xmmword ptr [rsi - 129], xmm9
movdqu xmmword ptr [rdi + 305419896], xmm8
movdqu xmmword ptr [r8 + 2147483647], xmm7
movdqu xmmword ptr [r9 - 2147483648], xmm6
movdqu xmmword ptr [r10], xmm5
movdqu xmmword ptr [r11 + 8], xmm4
movdqu xmmword ptr [r12 - 8], xmm3
movdqu xmmword ptr [r13 + 127], xmm2
movdqu xmmword ptr [r14 - 128], xmm1
movdqu xmmword ptr [r15 + 128], xmm0
movdqu xmmword ptr [r12 + r13*8 + 8], xmm9
movq xmm0, rax
movq xmm0, rcx
movq xmm0, r15
movq xmm1, rcx
movq xmm1, rdx
movq xmm1, r14
movq xmm2, rdx
movq xmm2, rbx
movq xmm2, r13
movq xmm3, rbx
movq xmm3, rsp
movq xmm3, r12
movq xmm4, rsp
movq xmm4, rbp
movq xmm4, r11
movq xmm5, rbp
movq xmm5, rsi
movq xmm5, r10
movq xmm6, rsi
movq xmm6, rdi
movq xmm6, r9
movq xmm7, rdi
movq xmm7, r8
movq xmm8, r8
movq xmm8, r9
movq xmm8, rdi
movq xmm9, r9
movq xmm9, r10
movq xmm9, rsi
movq xmm10, r10
movq xmm10, r11
movq xmm10, rbp
movq xmm11, r11
movq xmm11, r12
movq xmm11, rsp
movq xmm12, r12
movq xmm12, r13
movq xmm12, rbx
movq xmm13, r13
movq xmm13, r14
movq xmm13, rdx
movq xmm14, r14
movq xmm14, r15
movq xmm14, rcx
movq xmm15, r15
movq xmm15, rax
movq rax, xmm0
movq rcx, xmm0
movq r15, xmm0
movq rcx, xmm1
movq rdx, xmm1
movq r14, xmm1
movq rdx, xmm2
movq rbx, xmm2
movq r13, xmm2
movq rbx, xmm3
movq rsp, xmm3
movq r12, xmm3
movq rsp, xmm4
movq rbp, xmm4
movq r11, xmm4
movq rbp, xmm5
movq rsi, xmm5
movq r10, xmm5
movq rsi, xmm6
movq rdi, xmm6
movq r9, xmm6
movq rdi, xmm7
movq r8, xmm7
movq r8, xmm8
movq r9, xmm8
movq rdi, xmm8
movq r9, xmm9
movq r10, xmm9
movq rsi, xmm9
movq r10, xmm10
movq r11, xmm10
movq rbp, xmm10
movq r11, xmm11
movq r12, xmm11
movq rsp, xmm11
movq r12, xmm12
movq r13, xmm12
movq rbx, xmm12
movq r13, xmm13
movq r14, xmm13
movq rdx, xmm13
movq r14, xmm14
movq r15, xmm14
movq rcx, xmm14
movq r15, xmm15
movq rax, xmm15
movd xmm0, eax
movd xmm0, ecx
movd xmm0, r15d
movd xmm1, ecx
movd xmm1, edx
movd xmm1, r14d
movd xmm2, edx
movd xmm2, ebx
movd xmm2, r13d
movd xmm3, ebx
movd xmm3, esp
movd xmm3, r12d
movd xmm4, esp
movd xmm4, ebp
movd xmm4, r11d
movd xmm5, ebp
movd xmm5, esi
movd xmm5, r10d
movd xmm6, esi
movd xmm6, edi
movd xmm6, r9d
movd xmm7, edi
movd xmm7, r8d
movd xmm8, r8d
movd xmm8, r9d
movd xmm8, edi
movd xmm9, r9d
movd xmm9, r10d
movd xmm9, esi
movd xmm10, r10d
movd xmm10, r11d
movd xmm10, ebp
movd xmm11, r11d
movd xmm11, r12d
movd xmm11, esp
movd xmm12, r12d
movd xmm12, r13d
movd xmm12, ebx
movd xmm13, r13d
movd xmm13, r14d
movd xmm13, edx
movd xmm14, r14d
movd xmm14, r15d
movd xmm14, ecx
movd xmm15, r15d
movd xmm15, eax
movd eax, xmm0
movd ecx, xmm0
movd r15d, xmm0
movd ecx, xmm1
movd edx, xmm1
movd r14d, xmm1
movd edx, xmm2
movd ebx, xmm2
movd r13d, xmm2
movd ebx, xmm3
movd esp, xmm3
movd r12d, xmm3
movd esp, xmm4
movd ebp, xmm4
movd r11d, xmm4
movd ebp, xmm5
movd esi, xmm5
movd r10d, xmm5
movd esi, xmm6
movd edi, xmm6
movd r9d, xmm6
movd edi, xmm7
movd r8d, xmm7
movd r8d, xmm8
movd r9d, xmm8
movd edi, xmm8
movd r9d, xmm9
movd r10d, xmm9
movd esi, xmm9
movd r10d, xmm10
movd r11d, xmm10
movd ebp, xmm10
movd r11d, xmm11
movd r12d, xmm11
movd esp, xmm11
movd r12d, xmm12
movd r13d, xmm12
movd ebx, xmm12
movd r13d, xmm13
movd r14d, xmm13
movd edx, xmm13
movd r14d, xmm14
movd r15d, xmm14
movd ecx, xmm14
movd r15d, xmm15
movd eax, xmm15
cvtsi2sd xmm0, rax
cvtsi2sd xmm0, rcx
cvtsi2sd xmm0, r15
cvtsi2sd xmm1, rcx
cvtsi2sd xmm1, rdx
cvtsi2sd xmm1, r14
cvtsi2sd xmm2, rdx
cvtsi2sd xmm2, rbx
cvtsi2sd xmm2, r13
cvtsi2sd xmm3, rbx
cvtsi2sd xmm3, rsp
cvtsi2sd xmm3, r12
cvtsi2sd xmm4, rsp
cvtsi2sd xmm4, rbp
cvtsi2sd xmm4, r11
cvtsi2sd xmm5, rbp
cvtsi2sd xmm5, rsi
cvtsi2sd xmm5, r10
cvtsi2sd xmm6, rsi
cvtsi2sd xmm6, rdi
cvtsi2sd xmm6, r9
cvtsi2sd xmm7, rdi
cvtsi2sd xmm7, r8
cvtsi2sd xmm8, r8
cvtsi2sd xmm8, r9
cvtsi2sd xmm8, rdi
cvtsi2sd xmm9, r9
cvtsi2sd xmm9, r10
cvtsi2sd xmm9, rsi
cvtsi2sd xmm10, r10
cvtsi2sd xmm10, r11
cvtsi2sd xmm10, rbp
cvtsi2sd xmm11, r11
cvtsi2sd xmm11, r12
cvtsi2sd xmm11, rsp
cvtsi2sd xmm12, r12
cvtsi2sd xmm12, r13
cvtsi2sd xmm12, rbx
cvtsi2sd xmm13, r13
cvtsi2sd xmm13, r14
cvtsi2sd xmm13, rdx
cvtsi2sd xmm14, r14
cvtsi2sd xmm14, r15
cvtsi2sd xmm14, rcx
cvtsi2sd xmm15, r15
cvtsi2sd xmm15, rax
cvttsd2si rax, xmm0
cvttsd2si rcx, xmm0
cvttsd2si r15, xmm0
cvttsd2si rcx, xmm1
cvttsd2si rdx, xmm1
cvttsd2si r14, xmm1
cvttsd2si rdx, xmm2
cvttsd2si rbx, xmm2
cvttsd2si r13, xmm2
cvttsd2si rbx, xmm3
cvttsd2si rsp, xmm3
cvttsd2si r12, xmm3
cvttsd2si rsp, xmm4
cvttsd2si rbp, xmm4
cvttsd2si r11, xmm4
cvttsd2si rbp, xmm5
cvttsd2si rsi, xmm5
cvttsd2si r10, xmm5
cvttsd2si rsi, xmm6
cvttsd2si rdi, xmm6
cvttsd2si r9, xmm6
cvttsd2si rdi, xmm7
cvttsd2si r8, xmm7
cvttsd2si r8, xmm8
cvttsd2si r9, xmm8
cvttsd2si rdi, xmm8
cvttsd2si r9, xmm9
cvttsd2si r10, xmm9
cvttsd2si rsi, xmm9
cvttsd2si r10, xmm10
cvttsd2si r11, xmm10
cvttsd2si rbp, xmm10
cvttsd2si r11, xmm11
cvttsd2si r12, xmm11
cvttsd2si rsp, xmm11
cvttsd2si r12, xmm12
cvttsd2si r13, xmm12
cvttsd2si rbx, xmm12
cvttsd2si r13, xmm13
cvttsd2si r14, xmm13
cvttsd2si rdx, xmm13
cvttsd2si r14, xmm14
cvttsd2si r15, xmm14
cvttsd2si rcx, xmm14
cvttsd2si r15, xmm15
cvttsd2si rax, xmm15
cvtsd2si rax, xmm0
cvtsd2si rcx, xmm0
cvtsd2si r15, xmm0
cvtsd2si rcx, xmm1
cvtsd2si rdx, xmm1
cvtsd2si r14, xmm1
cvtsd2si rdx, xmm2
cvtsd2si rbx, xmm2
cvtsd2si r13, xmm2
cvtsd2si rbx, xmm3
cvtsd2si rsp, xmm3
cvtsd2si r12, xmm3
cvtsd2si rsp, xmm4
cvtsd2si rbp, xmm4
cvtsd2si r11, xmm4
cvtsd2si rbp, xmm5
cvtsd2si rsi, xmm5
cvtsd2si r10, xmm5
cvtsd2si rsi, xmm6
cvtsd2si rdi, xmm6
cvtsd2si r9, xmm6
cvtsd2si rdi, xmm7
cvtsd2si r8, xmm7
cvtsd2si r8, xmm8
cvtsd2si r9, xmm8
cvtsd2si rdi, xmm8
cvtsd2si r9, xmm9
cvtsd2si r10, xmm9
cvtsd2si rsi, xmm9
cvtsd2si r10, xmm10
cvtsd2si r11, xmm10
cvtsd2si rbp, xmm10
cvtsd2si r11, xmm11
cvtsd2si r12, xmm11
cvtsd2si rsp, xmm11
cvtsd2si r12, xmm12
cvtsd2si r13, xmm12
cvtsd2si rbx, xmm12
cvtsd2si r13, xmm13
cvtsd2si r14, xmm13
cvtsd2si rdx, xmm13
cvtsd2si r14, xmm14
cvtsd2si r15, xmm14
cvtsd2si rcx, xmm14
cvtsd2si r15, xmm15
cvtsd2si rax, xmm15
cvtsi2ss xmm0, rax
cvtsi2ss xmm0, rcx
cvtsi2ss xmm0, r15
cvtsi2ss xmm1, rcx
cvtsi2ss xmm1, rdx
cvtsi2ss xmm1, r14
cvtsi2ss xmm2, rdx
cvtsi2ss xmm2, rbx
cvtsi2ss xmm2, r13
cvtsi2ss xmm3, rbx
cvtsi2ss xmm3, rsp
cvtsi2ss xmm3, r12
cvtsi2ss xmm4, rsp
cvtsi2ss xmm4, rbp
cvtsi2ss xmm4, r11
cvtsi2ss xmm5, rbp
cvtsi2ss xmm5, rsi
cvtsi2ss xmm5, r10
cvtsi2ss xmm6, rsi
cvtsi2ss xmm6, rdi
cvtsi2ss xmm6, r9
cvtsi2ss xmm7, rdi
cvtsi2ss xmm7, r8
cvtsi2ss xmm8, r8
cvtsi2ss xmm8, r9
cvtsi2ss xmm8, rdi
cvtsi2ss xmm9, r9
cvtsi2ss xmm9, r10
cvtsi2ss xmm9, rsi
cvtsi2ss xmm10, r10
cvtsi2ss xmm10, r11
cvtsi2ss xmm10, rbp
cvtsi2ss xmm11, r11
cvtsi2ss xmm11, r12
cvtsi2ss xmm11, rsp
cvtsi2ss xmm12, r12
cvtsi2ss xmm12, r13
cvtsi2ss xmm12, rbx
cvtsi2ss xmm13, r13
cvtsi2ss xmm13, r14
cvtsi2ss xmm13, rdx
cvtsi2ss xmm14, r14
cvtsi2ss xmm14, r15
cvtsi2ss xmm14, rcx
cvtsi2ss xmm15, r15
cvtsi2ss xmm15, rax
cvttss2si rax, xmm0
cvttss2si rcx, xmm0
cvttss2si r15, xmm0
cvttss2si rcx, xmm1
cvttss2si rdx, xmm1
cvttss2si r14, xmm1
cvttss2si rdx, xmm2
cvttss2si rbx, xmm2
cvttss2si r13, xmm2
cvttss2si rbx, xmm3
cvttss2si rsp, xmm3
cvttss2si r12, xmm3
cvttss2si rsp, xmm4
cvttss2si rbp, xmm4
cvttss2si r11, xmm4
cvttss2si rbp, xmm5
cvttss2si rsi, xmm5
cvttss2si r10, xmm5
cvttss2si rsi, xmm6
cvttss2si rdi, xmm6
cvttss2si r9, xmm6
cvttss2si rdi, xmm7
cvttss2si r8, xmm7
cvttss2si r8, xmm8
cvttss2si r9, xmm8
cvttss2si rdi, xmm8
cvttss2si r9, xmm9
cvttss2si r10, xmm9
cvttss2si rsi, xmm9
cvttss2si r10, xmm10
cvttss2si r11, xmm10
cvttss2si rbp, xmm10
cvttss2si r11, xmm11
cvttss2si r12, xmm11
cvttss2si rsp, xmm11
cvttss2si r12, xmm12
cvttss2si r13, xmm12
cvttss2si rbx, xmm12
cvttss2si r13, xmm13
cvttss2si r14, xmm13
cvttss2si rdx, xmm13
cvttss2si r14, xmm14
cvttss2si r15, xmm14
cvttss2si rcx, xmm14
cvttss2si r15, xmm15
cvttss2si rax, xmm15
cvtss2si rax, xmm0
cvtss2si rcx, xmm0
cvtss2si r15, xmm0
cvtss2si rcx, xmm1
cvtss2si rdx, xmm1
cvtss2si r14, xmm1
cvtss2si rdx, xmm2
cvtss2si rbx, xmm2
cvtss2si r13, xmm2
cvtss2si rbx, xmm3
cvtss2si rsp, xmm3
cvtss2si r12, xmm3
cvtss2si rsp, xmm4
cvtss2si rbp, xmm4
cvtss2si r11, xmm4
cvtss2si rbp, xmm5
cvtss2si rsi, xmm5
cvtss2si r10, xmm5
cvtss2si rsi, xmm6
cvtss2si rdi, xmm6
cvtss2si r9, xmm6
cvtss2si rdi, xmm7
cvtss2si r8, xmm7
cvtss2si r8, xmm8
cvtss2si r9, xmm8
cvtss2si rdi, xmm8
cvtss2si r9, xmm9
cvtss2si r10, xmm9
cvtss2si rsi, xmm9
cvtss2si r10, xmm10
cvtss2si r11, xmm10
cvtss2si rbp, xmm10
cvtss2si r11, xmm11
cvtss2si r12, xmm11
cvtss2si rsp, xmm11
cvtss2si r12, xmm12
cvtss2si r13, xmm12
cvtss2si rbx, xmm12
cvtss2si r13, xmm13
cvtss2si r14, xmm13
cvtss2si rdx, xmm13
cvtss2si r14, xmm14
cvtss2si r15, xmm14
cvtss2si rcx, xmm14
cvtss2si r15, xmm15
cvtss2si rax, xmm15
pmovmskb eax, xmm0
pmovmskb ecx, xmm0
pmovmskb r15d, xmm0
pmovmskb ecx, xmm1
pmovmskb edx, xmm1
pmovmskb r14d, xmm1
pmovmskb edx, xmm2
pmovmskb ebx, xmm2
pmovmskb r13d, xmm2
pmovmskb ebx, xmm3
pmovmskb esp, xmm3
pmovmskb r12d, xmm3
pmovmskb esp, xmm4
pmovmskb ebp, xmm4
pmovmskb r11d, xmm4
pmovmskb ebp, xmm5
pmovmskb esi, xmm5
pmovmskb r10d, xmm5
pmovmskb esi, xmm6
pmovmskb edi, xmm6
pmovmskb r9d, xmm6
pmovmskb edi, xmm7
pmovmskb r8d, xmm7
pmovmskb r8d, xmm8
pmovmskb r9d, xmm8
pmovmskb edi, xmm8
pmovmskb r9d, xmm9
pmovmskb r10d, xmm9
pmovmskb esi, xmm9
pmovmskb r10d, xmm10
pmovmskb r11d, xmm10
pmovmskb ebp, xmm10
pmovmskb r11d, xmm11
pmovmskb r12d, xmm11
pmovmskb esp, xmm11
pmovmskb r12d, xmm12
pmovmskb r13d, xmm12
pmovmskb ebx, xmm12
pmovmskb r13d, xmm13
pmovmskb r14d, xmm13
pmovmskb edx, xmm13
pmovmskb r14d, xmm14
pmovmskb r15d, xmm14
pmovmskb ecx, xmm14
pmovmskb r15d, xmm15
pmovmskb eax, xmm15
roundsd xmm0, xmm0, 8
roundsd xmm0, xmm1, 9
roundsd xmm0, xmm15, 2
roundsd xmm1, xmm1, 10
roundsd xmm1, xmm2, 11
roundsd xmm1, xmm14, 2
roundsd xmm2, xmm2, 0
roundsd xmm2, xmm3, 1
roundsd xmm2, xmm13, 2
roundsd xmm3, xmm3, 2
roundsd xmm3, xmm4, 3
roundsd xmm3, xmm12, 2
roundsd xmm4, xmm4, 4
roundsd xmm4, xmm5, 8
roundsd xmm4, xmm11, 2
roundsd xmm5, xmm5, 9
roundsd xmm5, xmm6, 10
roundsd xmm5, xmm10, 2
roundsd xmm6, xmm6, 11
roundsd xmm6, xmm7, 0
roundsd xmm6, xmm9, 2
roundsd xmm7, xmm7, 1
roundsd xmm7, xmm8, 2
roundsd xmm8, xmm8, 3
roundsd xmm8, xmm9, 4
roundsd xmm8, xmm7, 2
roundsd xmm9, xmm9, 8
roundsd xmm9, xmm10, 9
roundsd xmm9, xmm6, 2
roundsd xmm10, xmm10, 10
roundsd xmm10, xmm11, 11
roundsd xmm10, xmm5, 2
roundsd xmm11, xmm11, 0
roundsd xmm11, xmm12, 1
roundsd xmm11, xmm4, 2
roundsd xmm12, xmm12, 2
roundsd xmm12, xmm13, 3
roundsd xmm12, xmm3, 2
roundsd xmm13, xmm13, 4
roundsd xmm13, xmm14, 8
roundsd xmm13, xmm2, 2
roundsd xmm14, xmm14, 9
roundsd xmm14, xmm15, 10
roundsd xmm14, xmm1, 2
roundsd xmm15, xmm15, 11
roundsd xmm15, xmm0, 2
roundss xmm0, xmm0, 8
roundss xmm0, xmm1, 9
roundss xmm0, xmm15, 2
roundss xmm1, xmm1, 10
roundss xmm1, xmm2, 11
roundss xmm1, xmm14, 2
roundss xmm2, xmm2, 0
roundss xmm2, xmm3, 1
roundss xmm2, xmm13, 2
roundss xmm3, xmm3, 2
roundss xmm3, xmm4, 3
roundss xmm3, xmm12, 2
roundss xmm4, xmm4, 4
roundss xmm4, xmm5, 8
roundss xmm4, xmm11, 2
roundss xmm5, xmm5, 9
roundss xmm5, xmm6, 10
roundss xmm5, xmm10, 2
roundss xmm6, xmm6, 11
roundss xmm6, xmm7, 0
roundss xmm6, xmm9, 2
roundss xmm7, xmm7, 1
roundss xmm7, xmm8, 2
roundss xmm8, xmm8, 3
roundss xmm8, xmm9, 4
roundss xmm8, xmm7, 2
roundss xmm9, xmm9, 8
roundss xmm9, xmm10, 9
roundss xmm9, xmm6, 2
roundss xmm10, xmm10, 10
roundss xmm10, xmm11, 11
roundss xmm10, xmm5, 2
roundss xmm11, xmm11, 0
roundss xmm11, xmm12, 1
roundss xmm11, xmm4, 2
roundss xmm12, xmm12, 2
roundss xmm12, xmm13, 3
roundss xmm12, xmm3, 2
roundss xmm13, xmm13, 4
roundss xmm13, xmm14, 8
roundss xmm13, xmm2, 2
roundss xmm14, xmm14, 9
roundss xmm14, xmm15, 10
roundss xmm14, xmm1, 2
roundss xmm15, xmm15, 11
roundss xmm15, xmm0, 2
{disp32} jmp .+5
call .+5
{disp32} jmp .+6
call .+6
{disp32} jmp .+0
call .+0
{disp32} jmp .+132
call .+132
{disp32} jmp .+133
call .+133
{disp32} jmp .-123
call .-123
{disp32} jmp .-124
call .-124
{disp32} jmp .+2147483652
call .+2147483652
{disp32} jmp .-2147483643
call .-2147483643
jmp .+2
jmp .+3
jmp .+0
jmp .+129
jmp .-126
{disp32} jo .+6
jo .+2
{disp32} jno .+7
jno .+3
{disp32} jb .+1
jb .+0
{disp32} jae .+133
jae .+129
{disp32} je .+134
je .-126
{disp32} jne .-122
jne .+2
{disp32} jbe .-123
jbe .+3
{disp32} ja .+2147483653
ja .+0
{disp32} js .-2147483642
js .+129
{disp32} jns .+6
jns .-126
{disp32} jp .+7
jp .+2
{disp32} jnp .+1
jnp .+3
{disp32} jl .+133
jl .+0
{disp32} jge .+134
jge .+129
{disp32} jle .-122
jle .-126
{disp32} jg .-123
jg .+2
sha256rnds2 xmm0, xmm0, xmm0
sha256rnds2 xmm0, xmm1, xmm0
sha256rnds2 xmm0, xmm15, xmm0
sha256rnds2 xmm1, xmm1, xmm0
sha256rnds2 xmm1, xmm2, xmm0
sha256rnds2 xmm1, xmm14, xmm0
sha256rnds2 xmm2, xmm2, xmm0
sha256rnds2 xmm2, xmm3, xmm0
sha256rnds2 xmm2, xmm13, xmm0
sha256rnds2 xmm3, xmm3, xmm0
sha256rnds2 xmm3, xmm4, xmm0
sha256rnds2 xmm3, xmm12, xmm0
sha256rnds2 xmm4, xmm4, xmm0
sha256rnds2 xmm4, xmm5, xmm0
sha256rnds2 xmm4, xmm11, xmm0
sha256rnds2 xmm5, xmm5, xmm0
sha256rnds2 xmm5, xmm6, xmm0
sha256rnds2 xmm5, xmm10, xmm0
sha256rnds2 xmm6, xmm6, xmm0
sha256rnds2 xmm6, xmm7, xmm0
sha256rnds2 xmm6, xmm9, xmm0
sha256rnds2 xmm7, xmm7, xmm0
sha256rnds2 xmm7, xmm8, xmm0
sha256rnds2 xmm8, xmm8, xmm0
sha256rnds2 xmm8, xmm9, xmm0
sha256rnds2 xmm8, xmm7, xmm0
sha256rnds2 xmm9, xmm9, xmm0
sha256rnds2 xmm9, xmm10, xmm0
sha256rnds2 xmm9, xmm6, xmm0
sha256rnds2 xmm10, xmm10, xmm0
sha256rnds2 xmm10, xmm11, xmm0
sha256rnds2 xmm10, xmm5, xmm0
sha256rnds2 xmm11, xmm11, xmm0
sha256rnds2 xmm11, xmm12, xmm0
sha256rnds2 xmm11, xmm4, xmm0
sha256rnds2 xmm12, xmm12, xmm0
sha256rnds2 xmm12, xmm13, xmm0
sha256rnds2 xmm12, xmm3, xmm0
sha256rnds2 xmm13, xmm13, xmm0
sha256rnds2 xmm13, xmm14, xmm0
sha256rnds2 xmm13, xmm2, xmm0
sha256rnds2 xmm14, xmm14, xmm0
sha256rnds2 xmm14, xmm15, xmm0
sha256rnds2 xmm14, xmm1, xmm0
sha256rnds2 xmm15, xmm15, xmm0
sha256rnds2 xmm15, xmm0, xmm0
sha256msg1 xmm0, xmm0
sha256msg1 xmm0, xmm1
sha256msg1 xmm0, xmm15
sha256msg1 xmm1, xmm1
sha256msg1 xmm1, xmm2
sha256msg1 xmm1, xmm14
sha256msg1 xmm2, xmm2
sha256msg1 xmm2, xmm3
sha256msg1 xmm2, xmm13
sha256msg1 xmm3, xmm3
sha256msg1 xmm3, xmm4
sha256msg1 xmm3, xmm12
sha256msg1 xmm4, xmm4
sha256msg1 xmm4, xmm5
sha256msg1 xmm4, xmm11
sha256msg1 xmm5, xmm5
sha256msg1 xmm5, xmm6
sha256msg1 xmm5, xmm10
sha256msg1 xmm6, xmm6
sha256msg1 xmm6, xmm7
sha256msg1 xmm6, xmm9
sha256msg1 xmm7, xmm7
sha256msg1 xmm7, xmm8
sha256msg1 xmm8, xmm8
sha256msg1 xmm8, xmm9
sha256msg1 xmm8, xmm7
sha256msg1 xmm9, xmm9
sha256msg1 xmm9, xmm10
sha256msg1 xmm9, xmm6
sha256msg1 xmm10, xmm10
sha256msg1 xmm10, xmm11
sha256msg1 xmm10, xmm5
sha256msg1 xmm11, xmm11
sha256msg1 xmm11, xmm12
sha256msg1 xmm11, xmm4
sha256msg1 xmm12, xmm12
sha256msg1 xmm12, xmm13
sha256msg1 xmm12, xmm3
sha256msg1 xmm13, xmm13
sha256msg1 xmm13, xmm14
sha256msg1 xmm13, xmm2
sha256msg1 xmm14, xmm14
sha256msg1 xmm14, xmm15
sha256msg1 xmm14, xmm1
sha256msg1 xmm15, xmm15
sha256msg1 xmm15, xmm0
sha256msg2 xmm0, xmm0
sha256msg2 xmm0, xmm1
sha256msg2 xmm0, xmm15
sha256msg2 xmm1, xmm1
sha256msg2 xmm1, xmm2
sha256msg2 xmm1, xmm14
sha256msg2 xmm2, xmm2
sha256msg2 xmm2, xmm3
sha256msg2 xmm2, xmm13
sha256msg2 xmm3, xmm3
sha256msg2 xmm3, xmm4
sha256msg2 xmm3, xmm12
sha256msg2 xmm4, xmm4
sha256msg2 xmm4, xmm5
sha256msg2 xmm4, xmm11
sha256msg2 xmm5, xmm5
sha256msg2 xmm5, xmm6
sha256msg2 xmm5, xmm10
sha256msg2 xmm6, xmm6
sha256msg2 xmm6, xmm7
sha256msg2 xmm6, xmm9
sha256msg2 xmm7, xmm7
sha256msg2 xmm7, xmm8
sha256msg2 xmm8, xmm8
sha256msg2 xmm8, xmm9
sha256msg2 xmm8, xmm7
sha256msg2 xmm9, xmm9
sha256msg2 xmm9, xmm10
sha256msg2 xmm9, xmm6
sha256msg2 xmm10, xmm10
sha256msg2 xmm10, xmm11
sha256msg2 xmm10, xmm5
sha256msg2 xmm11, xmm11
sha256msg2 xmm11, xmm12
sha256msg2 xmm11, xmm4
sha256msg2 xmm12, xmm12
sha256msg2 xmm12, xmm13
sha256msg2 xmm12, xmm3
sha256msg2 xmm13, xmm13
sha256msg2 xmm13, xmm14
sha256msg2 xmm13, xmm2
sha256msg2 xmm14, xmm14
sha256msg2 xmm14, xmm15
sha256msg2 xmm14, xmm1
sha256msg2 xmm15, xmm15
sha256msg2 xmm15, xmm0
pshufb xmm0, xmm0
pshufb xmm0, xmm1
pshufb xmm0, xmm15
pshufb xmm1, xmm1
pshufb xmm1, xmm2
pshufb xmm1, xmm14
pshufb xmm2, xmm2
pshufb xmm2, xmm3
pshufb xmm2, xmm13
pshufb xmm3, xmm3
pshufb xmm3, xmm4
pshufb xmm3, xmm12
pshufb xmm4, xmm4
pshufb xmm4, xmm5
pshufb xmm4, xmm11
pshufb xmm5, xmm5
pshufb xmm5, xmm6
pshufb xmm5, xmm10
pshufb xmm6, xmm6
pshufb xmm6, xmm7
pshufb xmm6, xmm9
pshufb xmm7, xmm7
pshufb xmm7, xmm8
pshufb xmm8, xmm8
pshufb xmm8, xmm9
pshufb xmm8, xmm7
pshufb xmm9, xmm9
pshufb xmm9, xmm10
pshufb xmm9, xmm6
pshufb xmm10, xmm10
pshufb xmm10, xmm11
pshufb xmm10, xmm5
pshufb xmm11, xmm11
pshufb xmm11, xmm12
pshufb xmm11, xmm4
pshufb xmm12, xmm12
pshufb xmm12, xmm13
pshufb xmm12, xmm3
pshufb xmm13, xmm13
pshufb xmm13, xmm14
pshufb xmm13, xmm2
pshufb xmm14, xmm14
pshufb xmm14, xmm15
pshufb xmm14, xmm1
pshufb xmm15, xmm15
pshufb xmm15, xmm0
paddd xmm0, xmm0
paddd xmm0, xmm1
paddd xmm0, xmm15
paddd xmm1, xmm1
paddd xmm1, xmm2
paddd xmm1, xmm14
paddd xmm2, xmm2
paddd xmm2, xmm3
paddd xmm2, xmm13
paddd xmm3, xmm3
paddd xmm3, xmm4
paddd xmm3, xmm12
paddd xmm4, xmm4
paddd xmm4, xmm5
paddd xmm4, xmm11
paddd xmm5, xmm5
paddd xmm5, xmm6
paddd xmm5, xmm10
paddd xmm6, xmm6
paddd xmm6, xmm7
paddd xmm6, xmm9
paddd xmm7, xmm7
paddd xmm7, xmm8
paddd xmm8, xmm8
paddd xmm8, xmm9
paddd xmm8, xmm7
paddd xmm9, xmm9
paddd xmm9, xmm10
paddd xmm9, xmm6
paddd xmm10, xmm10
paddd xmm10, xmm11
paddd xmm10, xmm5
paddd xmm11, xmm11
paddd xmm11, xmm12
paddd xmm11, xmm4
paddd xmm12, xmm12
paddd xmm12, xmm13
paddd xmm12, xmm3
paddd xmm13, xmm13
paddd xmm13, xmm14
paddd xmm13, xmm2
paddd xmm14, xmm14
paddd xmm14, xmm15
paddd xmm14, xmm1
paddd xmm15, xmm15
paddd xmm15, xmm0
palignr xmm0, xmm0, 0
palignr xmm0, xmm1, 4
palignr xmm0, xmm15, 4
palignr xmm1, xmm1, 8
palignr xmm1, xmm2, 27
palignr xmm1, xmm14, 4
palignr xmm2, xmm2, 177
palignr xmm2, xmm3, 240
palignr xmm2, xmm13, 4
palignr xmm3, xmm3, 255
palignr xmm3, xmm4, 0
palignr xmm3, xmm12, 4
palignr xmm4, xmm4, 4
palignr xmm4, xmm5, 8
palignr xmm4, xmm11, 4
palignr xmm5, xmm5, 27
palignr xmm5, xmm6, 177
palignr xmm5, xmm10, 4
palignr xmm6, xmm6, 240
palignr xmm6, xmm7, 255
palignr xmm6, xmm9, 4
palignr xmm7, xmm7, 0
palignr xmm7, xmm8, 4
palignr xmm8, xmm8, 8
palignr xmm8, xmm9, 27
palignr xmm8, xmm7, 4
palignr xmm9, xmm9, 177
palignr xmm9, xmm10, 240
palignr xmm9, xmm6, 4
palignr xmm10, xmm10, 255
palignr xmm10, xmm11, 0
palignr xmm10, xmm5, 4
palignr xmm11, xmm11, 4
palignr xmm11, xmm12, 8
palignr xmm11, xmm4, 4
palignr xmm12, xmm12, 27
palignr xmm12, xmm13, 177
palignr xmm12, xmm3, 4
palignr xmm13, xmm13, 240
palignr xmm13, xmm14, 255
palignr xmm13, xmm2, 4
palignr xmm14, xmm14, 0
palignr xmm14, xmm15, 4
palignr xmm14, xmm1, 4
palignr xmm15, xmm15, 8
palignr xmm15, xmm0, 4
pshufd xmm0, xmm0, 0
pshufd xmm0, xmm1, 4
pshufd xmm0, xmm15, 4
pshufd xmm1, xmm1, 8
pshufd xmm1, xmm2, 27
pshufd xmm1, xmm14, 4
pshufd xmm2, xmm2, 177
pshufd xmm2, xmm3, 240
pshufd xmm2, xmm13, 4
pshufd xmm3, xmm3, 255
pshufd xmm3, xmm4, 0
pshufd xmm3, xmm12, 4
pshufd xmm4, xmm4, 4
pshufd xmm4, xmm5, 8
pshufd xmm4, xmm11, 4
pshufd xmm5, xmm5, 27
pshufd xmm5, xmm6, 177
pshufd xmm5, xmm10, 4
pshufd xmm6, xmm6, 240
pshufd xmm6, xmm7, 255
pshufd xmm6, xmm9, 4
pshufd xmm7, xmm7, 0
pshufd xmm7, xmm8, 4
pshufd xmm8, xmm8, 8
pshufd xmm8, xmm9, 27
pshufd xmm8, xmm7, 4
pshufd xmm9, xmm9, 177
pshufd xmm9, xmm10, 240
pshufd xmm9, xmm6, 4
pshufd xmm10, xmm10, 255
pshufd xmm10, xmm11, 0
pshufd xmm10, xmm5, 4
pshufd xmm11, xmm11, 4
pshufd xmm11, xmm12, 8
pshufd xmm11, xmm4, 4
pshufd xmm12, xmm12, 27
pshufd xmm12, xmm13, 177
pshufd xmm12, xmm3, 4
pshufd xmm13, xmm13, 240
pshufd xmm13, xmm14, 255
pshufd xmm13, xmm2, 4
pshufd xmm14, xmm14, 0
pshufd xmm14, xmm15, 4
pshufd xmm14, xmm1, 4
pshufd xmm15, xmm15, 8
pshufd xmm15, xmm0, 4
pblendw xmm0, xmm0, 0
pblendw xmm0, xmm1, 4
pblendw xmm0, xmm15, 4
pblendw xmm1, xmm1, 8
pblendw xmm1, xmm2, 27
pblendw xmm1, xmm14, 4
pblendw xmm2, xmm2, 177
pblendw xmm2, xmm3, 240
pblendw xmm2, xmm13, 4
pblendw xmm3, xmm3, 255
pblendw xmm3, xmm4, 0
pblendw xmm3, xmm12, 4
pblendw xmm4, xmm4, 4
pblendw xmm4, xmm5, 8
pblendw xmm4, xmm11, 4
pblendw xmm5, xmm5, 27
pblendw xmm5, xmm6, 177
pblendw xmm5, xmm10, 4
pblendw xmm6, xmm6, 240
pblendw xmm6, xmm7, 255
pblendw xmm6, xmm9, 4
pblendw xmm7, xmm7, 0
pblendw xmm7, xmm8, 4
pblendw xmm8, xmm8, 8
pblendw xmm8, xmm9, 27
pblendw xmm8, xmm7, 4
pblendw xmm9, xmm9, 177
pblendw xmm9, xmm10, 240
pblendw xmm9, xmm6, 4
pblendw xmm10, xmm10, 255
pblendw xmm10, xmm11, 0
pblendw xmm10, xmm5, 4
pblendw xmm11, xmm11, 4
pblendw xmm11, xmm12, 8
pblendw xmm11, xmm4, 4
pblendw xmm12, xmm12, 27
pblendw xmm12, xmm13, 177
pblendw xmm12, xmm3, 4
pblendw xmm13, xmm13, 240
pblendw xmm13, xmm14, 255
pblendw xmm13, xmm2, 4
pblendw xmm14, xmm14, 0
pblendw xmm14, xmm15, 4
pblendw xmm14, xmm1, 4
pblendw xmm15, xmm15, 8
pblendw xmm15, xmm0, 4
pshufb xmm15, xmmword ptr [rax]
pshufb xmm14, xmmword ptr [rcx + 8]
pshufb xmm13, xmmword ptr [rdx - 8]
pshufb xmm12, xmmword ptr [rbx + 127]
pshufb xmm11, xmmword ptr [rsp - 128]
pshufb xmm10, xmmword ptr [rbp + 128]
pshufb xmm9, xmmword ptr [rsi - 129]
pshufb xmm8, xmmword ptr [rdi + 305419896]
pshufb xmm7, xmmword ptr [r8 + 2147483647]
pshufb xmm6, xmmword ptr [r9 - 2147483648]
pshufb xmm5, xmmword ptr [r10]
pshufb xmm4, xmmword ptr [r11 + 8]
pshufb xmm3, xmmword ptr [r12 - 8]
pshufb xmm2, xmmword ptr [r13 + 127]
pshufb xmm1, xmmword ptr [r14 - 128]
pshufb xmm0, xmmword ptr [r15 + 128]
movdqa xmm15, xmmword ptr [rax]
movdqa xmm14, xmmword ptr [rcx + 8]
movdqa xmm13, xmmword ptr [rdx - 8]
movdqa xmm12, xmmword ptr [rbx + 127]
movdqa xmm11, xmmword ptr [rsp - 128]
movdqa xmm10, xmmword ptr [rbp + 128]
movdqa xmm9, xmmword ptr [rsi - 129]
movdqa xmm8, xmmword ptr [rdi + 305419896]
movdqa xmm7, xmmword ptr [r8 + 2147483647]
movdqa xmm6, xmmword ptr [r9 - 2147483648]
movdqa xmm5, xmmword ptr [r10]
movdqa xmm4, xmmword ptr [r11 + 8]
movdqa xmm3, xmmword ptr [r12 - 8]
movdqa xmm2, xmmword ptr [r13 + 127]
movdqa xmm1, xmmword ptr [r14 - 128]
movdqa xmm0, xmmword ptr [r15 + 128]
movdqa xmmword ptr [rax], xmm15
movdqa xmmword ptr [rcx + 8], xmm14
movdqa xmmword ptr [rdx - 8], xmm13
movdqa xmmword ptr [rbx + 127], xmm12
movdqa xmmword ptr [rsp - 128], xmm11
movdqa xmmword ptr [rbp + 128], xmm10
movdqa xmmword ptr [rsi - 129], xmm9
movdqa xmmword ptr [rdi + 305419896], xmm8
movdqa xmmword ptr [r8 + 2147483647], xmm7
movdqa xmmword ptr [r9 - 2147483648], xmm6
movdqa xmmword ptr [r10], xmm5
movdqa xmmword ptr [r11 + 8], xmm4
movdqa xmmword ptr [r12 - 8], xmm3
movdqa xmmword ptr [r13 + 127], xmm2
movdqa xmmword ptr [r14 - 128], xmm1
movdqa xmmword ptr [r15 + 128], xmm0
cpuid
