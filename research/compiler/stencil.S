// AArch64 leaf, unsigned mask compare(uint64_t). The only patch sites
// are two aligned data words. All PC-relative references stay in this copy.
.text
.p2align 3
#ifdef __APPLE__
.globl _compare_template
_compare_template:
#else
.globl compare_template
.hidden compare_template
compare_template:
#endif
0:  ldr x1, 1f
    ldr x2, 2f
    cmp x0, x1
    cset w3, eq
    cmp x0, x2
    cset w0, eq
    orr w0, w3, w0, lsl #1
    ret
1:  .quad 0
2:  .quad 0
.if (. - 1b) != 16
.error "expected two data words"
.endif

.if (1b - 0b) != 32
.error "literal patch starts after eight instructions"
.endif
#ifndef __APPLE__
.section .note.GNU-stack,"",%progbits
#endif
