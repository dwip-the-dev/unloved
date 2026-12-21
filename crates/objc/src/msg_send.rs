//! Assembly trampolines for `objc_msgSend` and `objc_msgSendSuper2` on `x86_64`.

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_objc_msgSend
    .type unloved_objc_msgSend, @function
unloved_objc_msgSend:
    test rdi, rdi
    je .Lnil_receiver

    # Preserve caller argument registers + variadic %rax + xmm0..xmm7.
    # On entry, rsp % 16 == 8. Subtracting 200 bytes aligns rsp to 16 bytes.
    sub rsp, 200
    mov [rsp + 0], rdi
    mov [rsp + 8], rsi
    mov [rsp + 16], rdx
    mov [rsp + 24], rcx
    mov [rsp + 32], r8
    mov [rsp + 40], r9
    mov [rsp + 48], rax
    movups [rsp + 64], xmm0
    movups [rsp + 80], xmm1
    movups [rsp + 96], xmm2
    movups [rsp + 112], xmm3
    movups [rsp + 128], xmm4
    movups [rsp + 144], xmm5
    movups [rsp + 160], xmm6
    movups [rsp + 176], xmm7

    call unloved_objc_resolve_imp
    mov r11, rax

    movups xmm7, [rsp + 176]
    movups xmm6, [rsp + 160]
    movups xmm5, [rsp + 144]
    movups xmm4, [rsp + 128]
    movups xmm3, [rsp + 112]
    movups xmm2, [rsp + 96]
    movups xmm1, [rsp + 80]
    movups xmm0, [rsp + 64]
    mov rax, [rsp + 48]
    mov r9, [rsp + 40]
    mov r8, [rsp + 32]
    mov rcx, [rsp + 24]
    mov rdx, [rsp + 16]
    mov rsi, [rsp + 8]
    mov rdi, [rsp + 0]
    add rsp, 200

    test r11, r11
    je .Lnil_receiver
    jmp r11

.Lnil_receiver:
    xor eax, eax
    xor edx, edx
    xorps xmm0, xmm0
    xorps xmm1, xmm1
    ret

    .globl unloved_objc_msgSendSuper2
    .type unloved_objc_msgSendSuper2, @function
unloved_objc_msgSendSuper2:
    test rdi, rdi
    je .Lnil_receiver
    mov r10, [rdi]        # receiver
    test r10, r10
    je .Lnil_receiver

    sub rsp, 200
    mov [rsp + 0], r10    # store actual receiver as rdi for target IMP
    mov [rsp + 8], rsi
    mov [rsp + 16], rdx
    mov [rsp + 24], rcx
    mov [rsp + 32], r8
    mov [rsp + 40], r9
    mov [rsp + 48], rax
    movups [rsp + 64], xmm0
    movups [rsp + 80], xmm1
    movups [rsp + 96], xmm2
    movups [rsp + 112], xmm3
    movups [rsp + 128], xmm4
    movups [rsp + 144], xmm5
    movups [rsp + 160], xmm6
    movups [rsp + 176], xmm7

    # rdi still holds objc_super*, rsi holds SEL
    call unloved_objc_resolve_super2_imp
    mov r11, rax

    movups xmm7, [rsp + 176]
    movups xmm6, [rsp + 160]
    movups xmm5, [rsp + 144]
    movups xmm4, [rsp + 128]
    movups xmm3, [rsp + 112]
    movups xmm2, [rsp + 96]
    movups xmm1, [rsp + 80]
    movups xmm0, [rsp + 64]
    mov rax, [rsp + 48]
    mov r9, [rsp + 40]
    mov r8, [rsp + 32]
    mov rcx, [rsp + 24]
    mov rdx, [rsp + 16]
    mov rsi, [rsp + 8]
    mov rdi, [rsp + 0]
    add rsp, 200

    test r11, r11
    je .Lnil_receiver
    jmp r11

    .globl unloved_objc_msgSend_stret
    .type unloved_objc_msgSend_stret, @function
unloved_objc_msgSend_stret:
    test rsi, rsi
    je .Lnil_receiver_stret

    sub rsp, 200
    mov [rsp + 0], rdi
    mov [rsp + 8], rsi
    mov [rsp + 16], rdx
    mov [rsp + 24], rcx
    mov [rsp + 32], r8
    mov [rsp + 40], r9
    mov [rsp + 48], rax
    movups [rsp + 64], xmm0
    movups [rsp + 80], xmm1
    movups [rsp + 96], xmm2
    movups [rsp + 112], xmm3
    movups [rsp + 128], xmm4
    movups [rsp + 144], xmm5
    movups [rsp + 160], xmm6
    movups [rsp + 176], xmm7

    mov rdi, rsi
    mov rsi, rdx
    call unloved_objc_resolve_imp
    mov r11, rax

    movups xmm7, [rsp + 176]
    movups xmm6, [rsp + 160]
    movups xmm5, [rsp + 144]
    movups xmm4, [rsp + 128]
    movups xmm3, [rsp + 112]
    movups xmm2, [rsp + 96]
    movups xmm1, [rsp + 80]
    movups xmm0, [rsp + 64]
    mov rax, [rsp + 48]
    mov r9, [rsp + 40]
    mov r8, [rsp + 32]
    mov rcx, [rsp + 24]
    mov rdx, [rsp + 16]
    mov rsi, [rsp + 8]
    mov rdi, [rsp + 0]
    add rsp, 200

    test r11, r11
    je .Lnil_receiver_stret
    jmp r11

.Lnil_receiver_stret:
    ret
"#
);

extern "C" {
    pub fn unloved_objc_msgSend();
    pub fn unloved_objc_msgSendSuper2();
    pub fn unloved_objc_msgSend_stret();
}
