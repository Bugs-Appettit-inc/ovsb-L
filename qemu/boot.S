.section .multiboot
.align 4
.long 0x1BADB002
.long 0x00000003
.long -(0x1BADB002 + 0x00000003)
.section .bss
.align 16
stack_bottom: .skip 65536
stack_top:
.section .text
.global _start
_start:
  mov $stack_top, %esp
  call kmain
1: cli
   hlt
   jmp 1b
