/* The board's memory starts at 1 GiB. */
ENTRY(start)
SECTIONS {
    . = 0x40100000;
    .text : { *(.text.start) *(.text*) }
    .rodata : { *(.rodata*) }
    .data : { *(.data*) }
    .bss : { *(.bss*) *(COMMON) }
    . = ALIGN(16);
    . += STACK_SIZE;
    stack_top = .;
}
