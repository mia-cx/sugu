# Which code generator makes development builds fast?

> Status: research note, 2026-12-29, for [issue 20](https://github.com/mia-cx/sugu/issues/20)

**Development builds: Sugu writes machine code itself.** A 607-line trial turned the compiler's typed IR (its internal form of a checked program) into x86-64 code for 50,000 lines in 6 ms. Cranelift, the closest library, took 0.5 to 1.1 seconds and added 5 MB to the compiler. The code runs in memory, so there is no object file and no linker.

**Release builds: keep emitting C, one file per module, compiled by Clang.** That built the same program at `-O2` in 1.5 seconds. Today's single C file takes GCC 6.7 seconds.

**The development generator can also be the JIT** wherever the platform allows one, which excludes iOS. Downloaded plugins should stay on the interpreter until the generator has been fuzzed against it.

At these speeds the checker is the slow part: 99 ms, against 6 ms for generating code.

Claims are marked **tested** (run for this note), **sourced** (linked) or **inferred**.

## Baselines

All tested. AMD Ryzen 9 7950X virtual machine, 24 cores, Linux 6.12. The machine was shared, with a load average between 4 and 9. Times are medians, usually of five runs. Peak memory is the largest single process.

The large program is 50 modules of 50 functions of 20 lines, integers only, [generated](codegen/gen.py) in the same shape for each language. Every build prints the same answer.

| 50,000 lines | Check | Full build | Rebuild after a one-line edit | Peak memory | Output |
| --- | ---: | ---: | ---: | ---: | ---: |
| **Sugu today, GCC `-O2`** | 99 ms | 6,745 ms | 6,664 ms | 443 MB (check: 42 MB) | 115 KB |
| TCC | n/a | 21 ms | 11 ms | 14 MB | 837 KB |
| Clang `-O0` | 1,213 ms | 178 ms | 82 ms | 87 MB | 854 KB |
| Clang `-O2` | n/a | 976 ms | 316 ms | 97 MB | 1,558 KB |
| Zig debug | 294 ms | 518 ms | 524 ms | 201 MB | 28,679 KB |
| Go | n/a | 940 ms | 156 ms | 82 MB | 3,850 KB |
| Blood 0.0.26, dev | 429 ms, 46 ms after an edit | 1,249 ms | 343 ms | 294 MB | 5,162 KB |
| Blood 0.0.26, release | n/a | 2,652 ms | 578 ms | 372 MB | 1,077 KB |
| Rust debug | 1,204 ms, 271 ms after an edit | 1,887 ms | 454 ms | 344 MB | 10,442 KB |
| Rust release | n/a | 4,535 ms | 4,526 ms | 370 MB | 1,163 KB |

- The C rows are handwritten-style C in 51 files without overflow checks, built in parallel. The Clang check runs in one process.
- Zig has an incremental mode, but its compiler crashed on this program with a bus error, so its row is without it.
- Clang is far slower on Sugu's single C file: 5.6 s for 5,000 lines and 17 s for 15,000. Without `static` on the functions, 50,000 lines took 14 s. The likely cause is inlining: this program calls most functions from one place only.

| Hello world | Full build | Output | Start | Resident memory | Private memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| **Sugu today** | 31 ms | 16 KB | 0.52 ms | 1.4 MB | 104 KB |
| C, TCC | 8 ms | 4 KB | 0.48 ms | 1.4 MB | 104 KB |
| C, Clang `-O2` | 73 ms | 16 KB | 0.47 ms | 1.4 MB | 104 KB |
| Zig debug | 261 ms | 10,219 KB | 0.44 ms | 1.4 MB | 284 KB |
| Blood release | 582 ms | 103 KB | 0.51 ms | 1.7 MB | 104 KB |
| Rust release | 114 ms | 435 KB | 0.67 ms | 2.2 MB | 440 KB |
| Rust debug | 127 ms | 4,265 KB | 0.65 ms | 2.1 MB | 440 KB |
| Go | 34 ms | 2,341 KB | 1.25 ms | 3.7 MB | 2,312 KB |

Memory is what the kernel reports as the program exits. The Go build time reuses cached packages. The Sugu compiler is 731 KB, or 569 KB without symbols.

## Candidates

"Compile" is the 50,000-line Sugu program on one thread, after checking. "Output speed" is two small programs: a [diffusion loop](mobile-plugins/diffuse.sg), then a [call-heavy one](codegen/calls.sg).

| Generator | Compile | Output speed | Added to the compiler |
| --- | ---: | ---: | ---: |
| **Sugu's own, trial** | **6 ms** | 15 ms, 15 ms | Whole trial compiler: 532 KB |
| TCC, from Sugu's C | 50 ms | 63 ms, 48 ms | 347 KB program |
| Winch, from WebAssembly | 60 ms | 21 ms, 32 ms \* | 66 MB (whole wasmtime program) |
| Cranelift, fastest settings | 507 ms | 17 ms, 26 ms | 5 MB |
| Cranelift, default allocator | 750 ms | 15 ms, 14 ms | 5 MB |
| Cranelift, optimizing | 1,095 ms | 8 ms, 15 ms | 5 MB |
| QBE 1.3 plus assembler | 1,330 ms | 17 ms, 13 ms | 296 KB program |
| Clang `-O0` | 1,590 ms | 58 ms, 72 ms | 124 MB (LLVM library) |
| Clang `-O2` | 14,260 ms | 8 ms, 10 ms | 124 MB |
| GCC `-O2` | 25,620 ms | 7 ms, 13 ms | External |
| Sugu interpreter | 0 | 660 ms, 560 ms | Already present |

\* Includes starting the engine, and Clang had already optimized the WebAssembly. Unoptimized WebAssembly took 405 ms and 320 ms.

All rows are tested. The Clang and GCC compile times are for one C file without `static` functions. Every backend matched the interpreter's output. Cranelift can compile functions on several threads. Its WebAssembly path went from 530 ms to between 50 and 90 ms that way.

| Generator | Linux amd64 and Apple silicon | Debug information | Cleanup after a panic | Licence and upkeep |
| --- | --- | --- | --- | --- |
| Sugu's own | One encoder each; only amd64 was built | Sugu writes it | Sugu's own table | Sugu's |
| [Cranelift][cl] | Both, [fuzzed continuously][cl-tiers] | The library user writes it | Has a [`try_call`][cl-try] instruction, but [cannot write Mach-O `.eh_frame` tables][cl-macho] | Apache 2.0, active. Supports only the [latest three Rust releases][cl-msrv]; 0.139.1 already rejects the pinned Rust 1.97 |
| [TPDE][tpde] | **ELF files only.** [Preparation for macOS][tpde-mac] is an open pull request | Library user | Supported, C++ style | Apache 2.0 with LLVM exception, active. C++ |
| [QBE][qbe] | Both | File and line markers | None found | MIT, small project |
| Copy-and-patch | Any target Clang supports | Library user | Library user | A technique, not a library |
| LLVM | Both | Complete | Complete | Apache 2.0 with LLVM exception. The C API is ["best effort"][llvm] stable |
| [TCC][tcc] | Has an `arm64-osx` target, which compiled here but was not run | Yes | Writes frame tables. The cleanup test did not compile | LGPL 2.1, active |
| WebAssembly engine | [Both][cl-tiers] | Through the engine | Through the engine | Apache 2.0, active |

Why the others lose:

- **TPDE** reports compiling [8 to 24 times faster than LLVM `-O0`][tpde-paper], but it cannot target a Mac.
- **Copy-and-patch** glues together machine code fragments made in advance by Clang. Its authors report [compiling database queries about 100 times faster than LLVM `-O0`][cp-paper]. It would add a pinned LLVM to Sugu's own build, as it does [for CPython][cp-python], to save writing encoders that turned out small.
- **WebAssembly** puts Sugu's data in the module's own memory. The [Rust engine](native-interop.md#do-sugu-and-the-engine-share-memory) could then no longer borrow a pixel buffer without a copy.
- **TCC** is the strongest alternative. It needs almost no new code, but its output runs 3 to 4 times slower than the trial's. It also lacks the overflow builtins Sugu's C relies on, so the test used 64-bit checks instead. Those do not extend to 64-bit integers.

## The trial

Cranelift and the direct generator were the two finalists. Both consume the compiler's real typed IR, so the trial covered whole programs rather than one translated function. The code is in [`codegen/probe/`](codegen/probe/).

| | Cranelift, fastest | Cranelift, default | Direct |
| --- | ---: | ---: | ---: |
| Per function, 2,500 functions | 203 µs | 300 µs | **2.3 µs** |
| Machine code, 50,000 lines | 3.0 MB | 1.7 MB | 1.9 MB |
| Trial code for Sugu | 435 lines | same | 607 lines |

The direct generator makes one pass. Each function's five busiest variables stay in registers and the rest live on the stack. That alone makes its output four to five times faster than Clang `-O0`. Clang `-O2` is still 1.6 to 2 times faster.

It covers everything in today's alpha: checked arithmetic, calls, the call-depth limit, strings and panic locations. **It has no structs, memory access, decimals, or functions with more than six parameters.** Expect a complete version to be several times larger, plus a second encoder for ARM64 (inferred).

### What the direct route needs

- **Debug information.** The generator already knows the source position of every instruction it writes, so readable panic traces are cheap. Every variable keeps one location for its whole function, which suits a debugger. GDB can load such code through its [JIT interface][gdb]. None of this is built (inferred).
- **Cleanup after a panic.** Each function keeps a frame pointer, which [Apple requires on ARM64][apple-abi] anyway. A small table can map each return address to the cleanup for that call. No system unwinder is involved (inferred). For release builds, C's [cleanup attribute][gcc-cleanup] with `-fexceptions` works: [the test](codegen/unwind.c) released two values and returned to the host under both GCC and Clang (tested).
- **Rust and C libraries.** Build them once as a shared library and load it at start. Loading the example Rust engine took 0.7 ms, process start included. Linking it statically took 48 ms with the fastest linkers and 146 ms with the default (tested).
- **macOS.** JIT memory needs the [`MAP_JIT` flag][apple-jit] and a switch between writing and running. Apps under the hardened runtime also need an entitlement. Not tested.

### As the JIT

The same generator can serve embedded scripts. It is about 40 times faster than the interpreter on both test programs. Two limits apply:

- **iOS forbids it.** The interpreter or a [web view](mobile-plugins.md) stays necessary there.
- **For a plugin, a generator bug is a security hole.** The interpreter contains a mistake; native code does not. Plugin code also needs bounds, fuel and stack checks in the machine code. Fuzz it against the interpreter before trusting it.

## Making a one-line edit feel instant

**Cache by module, not by function.** Checking a 1,000-line file takes 2.5 ms including process start, and generating its code takes 0.07 ms (tested). Finer tracking would save almost nothing.

**Start without a cache.** Checking and generating all 50,000 lines takes about 90 ms (tested). Add the cache when a real project or a heavier checker passes the budget below.

The cached build then works like this (inferred):

1. Hash each source file. Reuse everything stored for files that did not change.
2. Check the changed module against the published interfaces of its imports.
3. Hash its own interface. If it is unchanged, stop: no importer needs checking.
4. Generate code for the changed module and load the stored machine code for the rest.

[Zig][zig-inc] and [rustc][rustc-inc] both rest on the same idea: when a recomputed result is unchanged, whatever depends on it stays valid.

### What this requires now

These are cheap today and expensive to add later.

| Requirement | Today |
| --- | --- |
| **Source positions relative to their function.** Otherwise adding a line changes the code of everything below it | [Absolute lines and columns](../../host/src/ir.rs) in every operation |
| **Stable names for functions**, such as module plus name | Numbered by position in the program, so adding one renumbers the rest |
| **Strings owned by their module** | One list for the whole program |
| **Checking and validation per module** | Whole program at once |
| **Generated code that refers to other functions by name** | C names already do; the trial patches addresses at the end |

A published interface must hold everything an importer can observe: signatures, ownership of each parameter, type layouts, the `needs` list, constant values, and the body of any generic function. Exported functions already have to list their permissions. That rule is what keeps a body edit from changing the interface, so **keep it**. Permissions inferred for private functions never leave the module.

## Release builds

Emit one C file per module and compile them in parallel (tested on 51 files, 12 jobs):

| | Full | One module, then link |
| --- | ---: | ---: |
| Clang `-O2` | 1.54 s | 322 ms |
| GCC `-O2` | 2.99 s | 595 ms |
| Clang `-O0` | 0.52 s | 128 ms |

This needs shared functions to stop being `static`, which [exporting libraries](native-interop.md#blocks-on-exporting-compiled-sugu-today) also needs. Clang can no longer inline across modules unless link-time optimization is on; that cost was not measured. Release builds keep needing a C compiler on the machine. Development builds would need one only to rebuild a native library.

## Proposed budgets

For 50,000 lines on this machine. Each allows room for ownership checking and a real runtime, which do not exist yet.

| | Budget | Measured baseline |
| --- | ---: | --- |
| Compiler size | 2 MB | 731 KB today; 532 KB for the trial, stripped |
| Compiler peak memory | 64 MB | 42 MB to check, 44 MB with code generation |
| Check, from nothing | 150 ms | 99 ms |
| Check after a one-line edit | 10 ms | 2.5 ms for one 1,000-line file; Blood 46 ms |
| Development build, from nothing | 200 ms | 90 ms in the trial |
| Development rebuild after a one-line edit, until it runs | 25 ms | TCC 11 ms, Clang `-O0` 82 ms, Go 156 ms |
| Release build, from nothing | 3 s | 1.54 s split by module, plus 0.12 s to check and emit |
| Release rebuild after a one-line edit | 500 ms | 322 ms |
| Hello world, release | 32 KB | 16 KB |
| Startup | 1 ms | 0.52 ms |
| Idle memory, private | 256 KB | 104 KB |
| Idle memory, resident | 2 MB | 1.4 MB |

The Mac needs its own baselines. Measure them there before setting its budgets.

## Strongest objection

Writing machine code means Sugu owns every mistake in it, on two processors. The trial is small because today's language is small. Structs, decimals, ownership cleanup and debug information are where such generators grow, and a wrong instruction corrupts memory silently. Cranelift has years of fuzzing behind it.

Three things limit the risk. Development output never ships. The interpreter gives a second answer to compare for every test. Cranelift consumed the same IR in 435 lines, so switching later stays affordable. **If the generator is not passing the full test suite on both processors by the time structs and cleanup work, switch to Cranelift** and accept about 5 MB and half a second of processor time per 50,000 lines.

## Not settled

- Nothing ran on a Mac. Cranelift wrote a valid ARM64 Mach-O file here, but it was not run.
- The large program is integers and calls. Real code with structs and strings will check and compile more slowly.
- The rebuild budget is a target, not a result. No cache exists yet.
- Hot reload probably needs calls between modules to go through a table. Not studied.

## Reproduce

Use [revision 718c6ff](https://github.com/mia-cx/sugu/tree/718c6ff39400849ad9d7209f4d8c91da546277d9) for both the probe and the compiler. The probe reads the compiler's internal IR directly, which has since changed.

Tools: GCC 14.2, Clang 19.1.7, TCC `ec246b3`, QBE 1.3, Cranelift 0.139.1, wasmtime 51.0.1, Zig 0.17.1, Go 1.26.5, Rust 1.97.0, Blood 0.0.26. The probe builds with Rust 1.100.1. Put them on `PATH` with `sugu`, `probe`, GNU `time`, hyperfine, and `footprint` built from [footprint.c](codegen/footprint.c).

```sh
cd docs/research/codegen
python3 gen.py WORK/big
python3 bench.py WORK big        # and: bench.py WORK hello
sh backends.sh WORK              # compile and output speed of each generator
sh link.sh WORK                  # linking with the Rust engine
sh wasm.sh WORK                  # the WebAssembly route
python3 split.py WORK            # release builds, one C file per module
```

[cl]: https://github.com/bytecodealliance/wasmtime/tree/main/cranelift
[cl-tiers]: https://github.com/bytecodealliance/wasmtime/blob/main/docs/stability-tiers.md
[cl-try]: https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/meta/src/shared/instructions.rs
[cl-macho]: https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/object/src/unwind.rs
[cl-msrv]: https://github.com/bytecodealliance/wasmtime/blob/main/docs/contributing-coding-guidelines.md
[tpde]: https://github.com/tpde2/tpde
[tpde-mac]: https://github.com/tpde2/tpde/pull/55
[tpde-paper]: https://arxiv.org/abs/2505.22610
[qbe]: https://c9x.me/compile/
[cp-paper]: https://arxiv.org/abs/2011.13127
[cp-python]: https://github.com/python/cpython/blob/main/Tools/jit/README.md
[llvm]: https://llvm.org/docs/DeveloperPolicy.html#c-api-changes
[tcc]: https://github.com/TinyCC/tinycc
[gdb]: https://sourceware.org/gdb/current/onlinedocs/gdb.html/JIT-Interface.html
[apple-abi]: https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms
[apple-jit]: https://developer.apple.com/documentation/apple-silicon/porting-just-in-time-compilers-to-apple-silicon
[gcc-cleanup]: https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html
[zig-inc]: https://mlugg.co.uk/posts/incremental-compilation-internals/
[rustc-inc]: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
