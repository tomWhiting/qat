// u64 probe(const unsigned char *window, size_t len). Validated JSON.
// x0 and x1 stay put. GET bounds each byte, .Lwide bounds each vector.
// Installed code reads its constants from the copied literal pool.
// The static control instead takes four aligned words at x2. No stores.
// Zero means decline with no changes to the generator or the work budget.
.text
.p2align 3
#ifdef __APPLE__
.globl _direct_element
_direct_element:
#else
.globl direct_element
.hidden direct_element
direct_element:
#endif
    ldp x11, x12, [x2]
    ldp x13, x14, [x2,#16]
    b .Lopen

.p2align 3
#ifdef __APPLE__
.globl _element_template
_element_template:
#else
.globl element_template
.hidden element_template
element_template:
#endif
.macro GET
    cmp x2, x1
    b.hs .Lmiss
    ldrb w3, [x0,x2]
.endm

.Lbegin:
    ldr x11, .Lpredicate
    ldr x12, .Lproject
    ldr x13, .Llow
    ldr x14, .Lhigh
.Lopen:
    mov x2, #0
    GET
    cmp w3, #123                 // {
    b.ne .Lmiss
    mov x9, #0                   // last predicate result
    mov x10, #0                  // last projection span
.Lmember:
    add x2, x2, #1
    GET
    cmp w3, #34
    b.ne .Lmiss
    mov x4, #0
    mov x5, x2
.Lkey:
    add x2, x2, #1
    GET
    cmp w3, #34
    b.eq .Lcolon
    cmp w3, #92                  // escaped key
    b.eq .Lmiss
    sub x15, x2, x5
    cmp x15, #8
    b.hi .Lmiss
    orr x4, x3, x4, lsl #8
    b .Lkey
.Lcolon:
    add x2, x2, #1
    GET
    cmp w3, #58
    b.ne .Lmiss
    add x2, x2, #1
    GET
    mov x6, x2
    mov x16, #0
    cmp w3, #34
    b.eq .Lstring
    cmp w3, #123
    b.eq .Lmiss
    cmp w3, #91
    b.eq .Lmiss
.Lbare:
    cmp w3, #32
    b.ls .Lmiss
    cmp w3, #44
    b.eq .Lfield
    cmp w3, #125
    b.eq .Lfield
    add x2, x2, #1
    GET
    b .Lbare
.Lstring:
    mov x7, #0
    mov x8, #0
    cmp x4, x11
    b.eq .Ltext
    // A non-predicate string needs only its closing quote. Skip a
    // vector iff it contains neither a quote nor a backslash. Rejoin
    // scalar code at the byte before the first interesting vector.
    movi v1.16b, #34
    movi v2.16b, #92
.Lwide:
    add x15, x2, #17
    cmp x15, x1
    b.hi .Ltext
    add x15, x2, #1
    ldr q0, [x0,x15]
    cmeq v3.16b, v0.16b, v1.16b
    cmeq v4.16b, v0.16b, v2.16b
    orr v3.16b, v3.16b, v4.16b
    umaxv b3, v3.16b
    fmov w15, s3
    cbnz w15, .Ltext
    add x2, x2, #16
    b .Lwide
.Ltext:
    add x2, x2, #1
    GET
    cmp w3, #34
    b.eq .Ltest
    cmp w3, #92
    b.eq .Lmiss
    extr x8, x8, x7, #56
    orr x7, x3, x7, lsl #8
    b .Ltext
.Ltest:
    sub x15, x2, x6
    cmp x15, #17                // at most 16 bytes plus opening quote
    ccmp x7, x13, #0, ls
    ccmp x8, x14, #0, eq
    cset x16, eq
    add x2, x2, #1
    GET
.Lfield:
    cmp x4, x11
    csel x9, x16, x9, eq
    lsl x15, x6, #32
    orr x15, x15, x2, lsl #48
    cmp x4, x12
    csel x10, x15, x10, eq
    cmp w3, #44
    b.eq .Lmember
    cmp w3, #125
    b.ne .Lmiss
    add x2, x2, #1
    GET
    cmp w3, #44
    b.eq .Lsuccess
    cmp w3, #93
    b.ne .Lmiss
.Lsuccess:
    orr x0, x2, x9, lsl #16
    orr x0, x0, x10
    ret
.Lmiss:
    mov x0, #0
    ret

// Pad to a fixed data offset. Assembly fails if the body grows past it.
.space 512 - (. - .Lbegin)
.Lpredicate: .quad 0
.Lproject:   .quad 0
.Llow:       .quad 0
.Lhigh:      .quad 0
#ifndef __APPLE__
.section .note.GNU-stack,"",%progbits
#endif
