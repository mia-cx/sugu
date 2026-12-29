# How Sugu works with Rust, C, C++ and C#

> Status: research note, 2026-12-29, for [issue 15](https://github.com/mia-cx/sugu/issues/15)

Every language meets Sugu at the C ABI. What differs is who writes the adapter: the Sugu tool generates it for Rust and C++, C needs none, and C# uses its own standard tooling. No language in this study has a closer ABI that is stable enough to build on.

The [Ditherette](https://github.com/mia-cx/ditherette) image engine fits that model. One interface works natively and on the web, provided the engine allocates the pixels whenever Sugu compiles to JavaScript.

Claims are marked **tested** (run for this note), **sourced** (linked), or **inferred**. Ditherette references are to commit [`bccea972`][dth].

## Supported level

| Language | Level | Sugu calls it | It calls Sugu |
| --- | --- | --- | --- |
| C | Full | Direct call through a declared `extern "c"` module | Generated `.h` and a static or shared library |
| Rust | Full | Generated `extern "C"` wrapper around marked Rust functions | Embedding API for scripts; the C library plus a generated safe wrapper for compiled Sugu |
| C++ | Through wrappers | Generated `extern "C"` wrapper, compiled by the project's C++ compiler | The C header plus a small generated owning class |
| C# | Desktop, basic values | C# library published with Native AOT, exporting C functions | Generated `LibraryImport` declarations and a `SafeHandle` |

"Full" covers functions, plain structs, borrowed buffers, owned handles, callbacks, errors and cancellation. It never covers language features that exist only at compile time, such as generics and templates.

## What crosses

| | Crosses | Does not cross | What to do instead |
| --- | --- | --- | --- |
| All four | Fixed-width numbers, C-layout structs by pointer, pointer plus length, opaque handles, function pointer plus context | Sugu strings, arrays, closures and errors as they are | Views, handles and status codes |
| Rust | The above | Slices and trait objects ([no guaranteed layout][cbindgen]), generic functions ([no single symbol][cbindgen]), default-layout structs ([no guarantee][ref-layout]), futures | Export one concrete function per type; a handle per trait object |
| C | The above | Function-like macros and inline functions, which have no symbol | A small C file that wraps them |
| C++ | The above, and [concrete template instances][bindgen-cpp] behind handles | Uninstantiated templates, inheritance across languages, by-value objects with destructors or move constructors | Handles, and one wrapper per instance |
| C# | [Blittable][cs-best] values, pinned arrays | Generic methods ([forbidden in exports][cs-uco]), garbage-collected objects, `Task` | `GCHandle` for objects, start and finish calls for tasks |

Four rules follow for every boundary:

- **Failures become a status before the boundary.** A Rust panic that reaches an `extern "C"` function [aborts the process][ref-unwind]. A C++ exception entering Rust through that ABI is [undefined behaviour][ref-unwind]. .NET supports exceptions across native code [on Windows only][cs-exc]. Wrappers therefore catch panics and exceptions and return a code.
- **Destructors never run across a boundary.** Each owned handle has one `free` function, and Sugu registers it as the handle's finaliser.
- **Async does not cross.** A call either runs to the end on a Sugu worker, or starts a job and reports completion through a callback.
- **Allocators do not mix.** The side that allocated memory frees it.

## What existing tools teach

| Tool | Finding | Lesson for Sugu |
| --- | --- | --- |
| [cbindgen][cbindgen], [bindgen][bindgen-cpp] | cbindgen writes C headers from Rust. bindgen reads C well and C++ partly: no template functions, no automatic destructors, and an escaping exception is undefined behaviour | Good converters, no safety. Use them to write declarations, not to define the model |
| [cxx][cxx] | A shared declaration generates both sides, with "zero or negligible overhead". Errors [become exceptions; panics abort][cxx-result]. [Async is not implemented][cxx-async] | The bridge declaration is the right shape. Aborting on panic is wrong for an image editor |
| [UniFFI][uniffi] | Supports async and objects, but strings, optionals and records are [serialised through a byte buffer][uniffi-lift]. Pre-1.0. C# and C++ generators are third party | Unsuitable for pixels |
| [Diplomat][diplomat] | One Rust definition generates C, C++, C# and JavaScript, with [borrowed slices and opaque types][diplomat-types] | The closest match to Sugu's needs, and the best design to copy |
| crABI and stable Rust | The [crABI RFC][crabi] is still open, and its [tracking issue][crabi-track] has no completed steps. [`#[export]`][rust-export] is also an open RFC | Do not wait for these |
| [Swift and C++][swift] | Imports concrete template instances only. An uncaught C++ exception [terminates the program][swift], except on Windows, where the behaviour is unsafe. It needs a C++ compiler inside the Swift compiler (inferred), and [is still changing][swift-guide] | Too large for a tiny compiler |
| Zig | `@cImport` was deprecated in 0.16 and [removed in 0.17][zig]; C translation is now a separate package | Keep header parsing out of the Sugu compiler |
| [C#][cs-lib] | `LibraryImport` generates call code at compile time. Native AOT exports C functions, but its libraries [cannot be unloaded][cs-aot] and Android support is [experimental][cs-platforms] | Fine for desktop libraries, not for plugins |
| [Wasm component model][cm] | Components share no memory: interfaces carry "immutable copied values" and handles. It defines [cooperative cancellation][cm-async]. Browsers need [translation to JavaScript][jco] | Wrong for large pixel buffers. A candidate for downloaded plugins, where isolation matters |

## What an author does

**Use a C library.** Declare the functions, and name the header and library.

```sugu
extern "c" module "png.h" as png {
    fn version() -> UInt32
}
```

While Sugu emits C, the generated file can include the real header, so the C compiler rejects a declaration that disagrees with it (inferred, not tested). Another code generator needs a separate check.

**Use a Rust crate.** Mark the functions, list the crate in the Sugu project, and run `sugu build`. The build generates the wrapper with panic handling, runs Cargo, and links the result.

All Rust code in one program must be built as **one** static library. The Rust reference says several are ["likely to conflict"][ref-linkage]. An app that contains the Ditherette engine, a Rust GPU layer and the Sugu script runtime needs all three in one generated crate. `sugu build` must own that step.

**Use C++.** Write a list of the functions and concrete types wanted. The build generates a `.cpp` file with `extern "C"` functions that catch exceptions, and compiles it with the project's compiler.

**Use C#.** Mark static methods `UnmanagedCallersOnly`, publish with Native AOT, and declare the result as a C library.

**Be used by others.** `sugu build --lib` writes a library and a C header. Rust, C++ and C# wrappers are generated from the same exported signatures.

The syntax, attributes and commands above are proposals.

### Blocks on exporting compiled Sugu today

The [C emitter](../../host/src/emit_c.rs) cannot produce a library yet:

- Every function is `static`, and a `main` is always written.
- A Sugu panic calls `exit(101)`, which would end the host program.
- The call-depth counter is one unprotected global, so two threads calling Sugu would race.

## The engine interface

```c
typedef struct { const uint8_t *data; size_t len; uint32_t width, height; } dth_pixels;
typedef struct { uint8_t *data; size_t len; } dth_output;
typedef struct { void *ctx; uint32_t (*poll)(void *ctx, uint32_t done, uint32_t total); } dth_control;
typedef struct { uint32_t code, path; } dth_failure;

uint32_t dth_engine_new(uint64_t memory_limit, dth_engine **engine);
void     dth_engine_free(dth_engine *engine);

/* Runs to the end on the calling thread. `recipe` is the engine's existing JSON recipe. */
uint32_t dth_engine_run(dth_engine *engine, const uint8_t *recipe, size_t recipe_len,
                        const dth_pixels *input, const dth_output *output,
                        const dth_control *control, dth_failure *failure);

/* For callers that cannot lend their own memory. */
uint8_t *dth_alloc(size_t len);
void     dth_free(uint8_t *data, size_t len);
```

In Sugu this is one call that takes a borrowed image and returns a new one or an error. It runs on a worker task:

```sugu
let result = engine#run(recipe: recipe, input: &photo)
```

The recipe stays JSON because the engine already has a [versioned decoder][dth-request], and because it is tiny beside the pixels. Structs go by pointer, never by value. Ditherette's threaded Wasm build uses a [2024-08-02 nightly][dth-threads], from before Rust [1.89 corrected its Wasm C ABI][rust-189].

### Who owns what

| Thing | Owner | During the call | Success | Error or cancel | Panic |
| --- | --- | --- | --- | --- | --- |
| Input pixels | Sugu | Engine reads; nobody writes | Unchanged | Unchanged | Unchanged natively |
| Output pixels | Sugu | Engine has sole access | Complete image | Initialised, unspecified content; Sugu discards it | Same natively |
| Engine | Sugu, one job at a time | Busy | Reusable | Reusable | Must be freed and recreated |
| Control context | Sugu | Any thread may set its flag | Released after return | Released after return | Released after return |
| GPU device | Whoever opened it | Shared | Kept | Kept | Kept |

On the web, a panic ends the engine's whole Wasm module. Every buffer inside that module is lost, so Sugu must hold what it needs to reload the source image.

### Off the interface thread

`dth_engine_run` blocks, so Sugu calls it from a worker: a thread natively, a Web Worker on the web. The engine never needs to know which. GPU work is already asynchronous and may start from the interface thread.

### Cancellation

The engine calls `poll` between chunks of work, and a nonzero answer stops it. The engine's [progress callback][dth-progress] already has this shape, and so does its [GPU job check][dth-gpu-dither].

**Tested on the real engine.** Built natively and stopped through that callback, on an 8192 × 6144 image shrunk to 4096 × 3072:

| Job | Full run | Longest time between polls | Time to stop |
| --- | --- | --- | --- |
| Area resize | 133 ms | 64 ms | 31 ms |
| Lanczos3 resize | 721 ms | 89 ms | 21 ms |
| Trilinear resize | 763 ms | **369 ms** | **294 ms** |
| Area resize, then diffusion dither | 718 ms | 50 ms | 5 ms |

These come from one run on a busy machine, and a second run was similar. Read them as orders of magnitude. The [probe](native-interop/engine-probe.rs) is included. Trilinear needs more polls.

On the web, a worker inside a synchronous call cannot receive messages. That leaves two ways to cancel:

1. **A shared flag.** `poll` reads a small `SharedArrayBuffer`. It needs [cross-origin isolation][mdn-sab], a pair of HTTP headers. Ditherette's server sends them [only when threads are enabled][dth-hooks]. The engine itself can remain the ordinary single-threaded build (tested).
2. **Stop the worker.** This works everywhere, but loses the engine and its memory, and the image must be loaded again.

### Errors and panics

Statuses 1 to 13 stay as the engine [defines them today][dth-failure], with the same numeric path to the bad setting. Add 14 for cancelled. Natively, a caught panic returns 13 and the engine refuses further calls until it is recreated.

Rust on `wasm32-unknown-unknown` [aborts on panic by default][rust-wasm], and catching one needs a nightly compiler and a rebuilt standard library. On stable Rust a panic is a Wasm trap (tested). The Sugu binding catches the trap and reports the same status 13, so app code sees one behaviour. A stack overflow, or running out of memory in ordinary Rust code, still ends a native process.

### GPU textures

Textures only work with the device that created them ([WebGPU specification][webgpu-valid]). Sharing a texture therefore means sharing a device.

- **Natively,** the simplest route is one copy of the Rust GPU library `wgpu`, used by both the engine and Sugu's renderer in the same static library. A texture then passes as an opaque handle with no copy. Going through the standard C header `webgpu.h` is not ready: `wgpu-native` [does not implement its stable version][webgpu-h].
- **On the web,** the engine should open the device and lend it to Sugu. `wgpu` 30 can [expose its browser device and wrap a foreign texture][wgpu-changes], but its API has no way to adopt a device opened elsewhere (checked in the 30.0.2 source). Ditherette uses `wgpu` 29, which has neither.
- **Devices do not move between workers.** The specification marks neither `GPUDevice` nor `GPUTexture` as serialisable, so `postMessage` cannot send them. Drawing and GPU processing must share a thread. CPU results from another worker are uploaded.

None of the GPU route was built or run for this note.

## Do Sugu and the engine share memory?

| Sugu output | Shared? | How |
| --- | --- | --- |
| Native | Yes (tested) | One address space |
| Wasm, linked with the engine | Yes (tested) | Sugu's C and the Rust library link into one module with one memory |
| JavaScript beside the engine | Yes, if the engine allocates (tested) | JavaScript reads and writes engine memory through a typed array |
| Wasm in a separate module | Not directly | Each module has its own memory, and a Wasm pointer means nothing in another module |

**JavaScript.** An ordinary JavaScript buffer cannot be lent to Wasm, because Wasm can only address its own memory. So `dth_alloc` creates the buffer inside the engine, and the decoder writes into it. When engine memory grows, [old typed arrays are detached][wasm-js] (tested). Sugu must hold an address and length, and create the view again for each access. A garbage collector will not free this buffer, so it needs a Sugu finaliser.

**Separate Wasm modules.** This is the case for downloaded Wasm plugins. Three alternatives exist, and none suits the engine:

- A module can address several memories under a [finished Wasm feature][multimem]. Compiled C and Rust pointers do not carry a memory number, so ordinary code cannot use it (inferred).
- Modules can import one shared memory, using the [dynamic linking convention][wasm-dylink]. That document says "there is no stable ABI yet".
- The component model copies.

A plugin should receive tiles copied into its memory, or ask the host to run the engine.

**Linked Wasm limits.** Threaded engines need every linked object to [allow atomics][wasm-features], so Sugu's C must be compiled for threads too. The engine's GPU code relies on `wasm-bindgen`, which processes the finished module. Whether that works on a module containing Sugu's C is untested.

## What the engine must change

1. **Split the core from the JavaScript adapter,** and add a C ABI crate. The core already builds natively (tested).
2. **Borrow pixels.** `Processor` always [copies the input into its own snapshot][dth-processor] and the caller then copies the output. The resize above held 240 MiB inside the engine, 192 MiB of it the snapshot. The resize kernels already accept borrowed views, so the copy is in the layer above them. That snapshot also identifies the image for caching, so a borrowed input needs a caller-supplied version number instead.
3. **Separate `poll` from progress reports.** Turning progress on today disables some faster paths. Add polls to trilinear.
4. **Accept a borrowed GPU device.** The engine [opens its own and destroys it on drop][dth-device], which would destroy the app's device if shared. It also returns results as bytes read back to the CPU, so it needs a texture output.

## What Sugu's ownership model must provide

- **An exclusive borrow for one call,** at a stable address, with no hidden copy, growth or move.
- **A loan to a task.** The buffer leaves the interface thread and returns on success, error and cancellation. Its region cannot be released before the task has stopped.
- **Owned foreign handles** that cannot be copied, are freed exactly once, and are freed before the thing they depend on. Textures go before their device.
- **A thread rule per handle.** An engine may move between threads but serves one at a time. A browser GPU device may not move.
- **Callbacks that live as long as the foreign code can call them.**
- **A "lost" state.** After a panic or a stopped worker, using the handle is an error, not a crash.
- **Foreign calls count as unsafe.** A wrong declaration breaks memory safety in the whole process, so a downloaded plugin must not declare its own.

## The proof

[`native-interop/`](native-interop/) holds a small Rust stand-in for the engine and C written in the style of Sugu's emitter. Run it with [`run.sh`](native-interop/run.sh).

Natively, with undefined-behaviour checks on the C, it shows that Rust edits a C-owned pixel buffer in place, reports a wrong size and an unknown operation, stops mid-image when another thread cancels, turns a panic into a status, and works again afterwards.

On the web half, run in Node 24, it shows:

- The same C and Rust linked into one Wasm module, editing one buffer that JavaScript also sees.
- The main thread cancelling a worker in the middle of a synchronous call.
- A panic becoming a trap.
- JavaScript sharing memory with the engine as a separate module, and views detaching when it grows.

Not tested: browsers, macOS, Windows, mobile, any GPU path, any C++ or C# code, and the binding generators, which do not exist.

## Risks

1. **GPU sharing on the web** is the largest. It depends on a newer `wgpu`, on the engine lending its device, and on drawing and processing in one thread. Build a small test before designing the renderer around it.
2. **One Rust static library per program** puts Cargo, one Rust version and one `wgpu` version in every app that uses Rust.
3. **Web memory.** The engine's Wasm build is [capped at 2 GiB][dth-build]. Engine-owned images, layers and undo history all share that space.

## Decisions for Mia

1. **C++ and C# levels.** Recommended: C++ through generated wrappers, and C# for desktop only. Neither blocks Ditherette, so build them after Rust and C.
2. **Web output for the app.** Recommended: compile the interface to JavaScript and keep pixels in engine memory. Linked Wasm shares memory more simply, but its GPU path is unproven.
3. **Cross-origin isolation.** Recommended: turn it on, for quick cancellation and threads, and stop the worker where it is missing. It restricts embedding content from other sites.
4. **Engine changes.** The four changes above are work in the Ditherette repository. Borrowed pixels and the shared GPU device are both required to close this ticket's test case.

[dth]: https://github.com/mia-cx/ditherette/tree/bccea9729e2070c570d4a6716bcd6ee73f8ffedf
[dth-request]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/contract/request.rs#L272-L284
[dth-threads]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/rust-toolchain-threads.toml
[dth-progress]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/pipeline/progress.rs
[dth-gpu-dither]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/wasm/gpu_dither.rs
[dth-hooks]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/hooks.server.ts
[dth-failure]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/contract/failure.rs
[dth-processor]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/pipeline/processor.rs
[dth-device]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/gpu/device.rs
[dth-build]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/scripts/build.mjs
[cbindgen]: https://github.com/mozilla/cbindgen/blob/main/docs.md
[bindgen-cpp]: https://rust-lang.github.io/rust-bindgen/cpp.html
[ref-layout]: https://doc.rust-lang.org/reference/type-layout.html#the-rust-representation
[ref-unwind]: https://doc.rust-lang.org/reference/items/functions.html#unwinding
[ref-linkage]: https://doc.rust-lang.org/reference/linkage.html
[cxx]: https://github.com/dtolnay/cxx
[cxx-result]: https://cxx.rs/binding/result.html
[cxx-async]: https://cxx.rs/async.html
[uniffi]: https://github.com/mozilla/uniffi-rs
[uniffi-lift]: https://github.com/mozilla/uniffi-rs/blob/main/docs/manual/src/internals/lifting_and_lowering.md
[diplomat]: https://github.com/rust-diplomat/diplomat
[diplomat-types]: https://github.com/rust-diplomat/diplomat/blob/main/book/src/types.md
[crabi]: https://github.com/rust-lang/rfcs/pull/3470
[crabi-track]: https://github.com/rust-lang/rust/issues/111423
[rust-export]: https://github.com/rust-lang/rfcs/pull/3435
[rust-189]: https://doc.rust-lang.org/stable/releases.html#version-1890-2025-08-07
[rust-wasm]: https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html#unwinding
[swift]: https://www.swift.org/documentation/cxx-interop/status/
[swift-guide]: https://www.swift.org/documentation/cxx-interop/
[zig]: https://ziglang.org/download/0.17.0/release-notes.html
[cs-best]: https://learn.microsoft.com/dotnet/standard/native-interop/best-practices
[cs-uco]: https://learn.microsoft.com/dotnet/api/system.runtime.interopservices.unmanagedcallersonlyattribute
[cs-exc]: https://learn.microsoft.com/dotnet/standard/native-interop/exceptions-interoperability
[cs-lib]: https://learn.microsoft.com/dotnet/standard/native-interop/pinvoke-source-generation
[cs-aot]: https://learn.microsoft.com/dotnet/core/deploying/native-aot/libraries
[cs-platforms]: https://learn.microsoft.com/dotnet/core/deploying/native-aot/
[cm]: https://github.com/WebAssembly/component-model/blob/main/design/high-level/Choices.md
[cm-async]: https://github.com/WebAssembly/component-model/blob/main/design/mvp/Concurrency.md#cancellation
[jco]: https://github.com/bytecodealliance/jco
[mdn-sab]: https://developer.mozilla.org/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer#security_requirements
[webgpu-valid]: https://www.w3.org/TR/webgpu/#abstract-opdef-valid-to-use-with
[webgpu-h]: https://github.com/webgpu-native/webgpu-headers
[wgpu-changes]: https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md#v3000-2026-07-01
[wasm-js]: https://www.w3.org/TR/wasm-js-api-2/#refresh-the-memory-buffer
[multimem]: https://github.com/WebAssembly/proposals/blob/main/finished-proposals.md
[wasm-dylink]: https://github.com/WebAssembly/tool-conventions/blob/main/DynamicLinking.md
[wasm-features]: https://github.com/WebAssembly/tool-conventions/blob/main/Linking.md#target-features-section
