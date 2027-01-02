# Sugu without an operating system

[`main.sg`](main.sg) is the only program on its machine, a small ARM64 board that
[QEMU](https://www.qemu.org) pretends to be. It prints on the serial port, then divides by
zero on purpose, so you see how the machine stops.

```sh
sh run.sh
```

This needs `sugu`, Clang, LLD and `qemu-system-aarch64`. On Ubuntu, run
`sudo apt install clang lld qemu-system-arm`.

To run your own program, give its path, as in `sh run.sh program.sg`. To leave a program that
never ends, press Ctrl-A and then X.

## What the machine gives Sugu

[`machine.c`](machine.c) has all of it, in about 120 lines.

- **A start.** It switches on the registers for decimal numbers, sets the stack and calls `main`.
- **A serial port** and the few functions of a C library behind `print`.
- **An end.** `sugu_stop` gets the message and place of every panic. Here it prints them and ends QEMU.
- **A stack.** [`run.sh`](run.sh) gives its size to the generated C as `SUGU_STACK_SIZE`. Then that C
  asks no operating system for it and leaves `sugu_stop` to the machine. A program that calls too
  deeply still stops with a panic.

The machine has no heap, so arrays, maps and text put together while running don't work.
`sugu check --no-alloc` names the line. Calculating with decimal numbers works, also square roots. Printing one
and the remainder `a % b` of two need more of a C library than there is here, so they fail when
the image is linked.

`sh test.sh` runs the program and those in [`tests`](tests), and compares everything they say.
