# How Sugu plugins run on the GPU

**Recommendation for [#16](https://github.com/mia-cx/sugu/issues/16)** · 2026-12-29 · Proposed

Start with ordinary Sugu functions that return **one output pixel**. A plugin names its entry functions in its manifest. The compiler checks everything those functions can call and emits WGSL, the shading language of WebGPU. The host chooses how to run each pass. It can dispatch that shader through Ditherette's existing wgpu runtime or evaluate the same function on CPU.

Keep the [Rust engine and its shaders](../../DIRECTION.md#proving-application). Prove the extension point with a Bayer dither and nearest-neighbour resize. Leave continuous error diffusion in the engine. A serpentine scan carries error from pixel to pixel and across row turns. Ditherette already offers [special GPU schedules and a faithful CPU recurrence][plan]. A parallel map cannot express that dependency.

## What a plugin author writes

`Pixel` gives the **global** output coordinate and full output dimensions. `Image` is an immutable view with full input dimensions. `readClamped` extends the nearest edge, returning `Rgba8` with four `Int` channels in 0…255. `rgba8` clamps its four arguments to that range. The compiler recognizes both operations on CPU and GPU. The [alpha](../alpha.md) can run the scalar helpers today. Manifest entries, image types and GPU emission are proposals.

### Ordered dither

Register `bayer2` as a same-size pass, then feed its RGBA8 output to the engine's existing palette quantizer. This implements the [separable ordered dither][perturb] for a 2×2 Bayer matrix, sRGB, normalized strength 1 and placement everywhere. The [existing shader][indexed] also reconstructs bytes before matching. The quantizer handles palette ties, matte and transparency. The pass preserves alpha and adjusts even hidden RGB.

```sugu
fn bayerOffset(x: Int, y: Int) -> Int {
    if y % 2 == 0 {
        if x % 2 == 0 { return -24 }
        return 8
    }
    if x % 2 == 0 { return 24 }
    return -8
}

fn bayer2(p: Pixel, src: &Image) -> Rgba8 {
    let c = readClamped(&src, p.x, p.y)
    let d = bayerOffset(p.x, p.y)
    return rgba8(c.r + d, c.g + d, c.b + d, c.a)
}
```

Ditherette's [ranks][bayer] are `[[0,2],[3,1]]`. The [sRGB range is one][placement], so the byte offset is `255 × 0.25 × ((rank + 0.5) / 4 − 0.5)`. [Rounding to the nearest byte][reconstruct] gives `[[-24,+8],[+24,-8]]`. This shortcut depends on the fixed settings. A flat grey of 128 becomes `[[104,136],[152,120]]` before quantization. With opaque black and white and nearest sRGB matching, that gives a checkerboard.

### Resize

Register `nearest` as a pass with a caller-selected output extent. Copy all four bytes using the [default centre anchor][nearest]. For 4 → 3 pixels this selects source columns 0, 2 and 3. Other anchors stay in Rust for the first proof.

```sugu
fn center(i: Int, source: Int, output: Int) -> Int {
    return (2 * i + 1) * source / (2 * output)
}

fn nearest(p: Pixel, src: &Image) -> Rgba8 {
    let x = center(p.x, src.width, p.width)
    let y = center(p.y, src.height, p.height)
    return readClamped(&src, x, y)
}
```

## Language contract

Use the [shared typed intermediate representation](../compiler-plan.md#typed-ir-and-the-reference-interpreter) after normal name, type, borrow and evaluation-order checks. Validate it again before emission. Start with `Bool`, checked 32-bit `Int`, fixed records of those values, literal constants, mutable locals, branches, returns and direct calls. The sole borrow is a read-only image parameter. An entry must return one `Rgba8` on every path. The host owns iteration and all writes. This makes invocation order unobservable.

Use interval arithmetic at each call site. The proposed first profile admits axes of 1…32,768 and coordinates of 0…32,767. The largest numerator in `center` is 65,535 × 32,768 = 2,147,450,880, below `Int.MAX`. The divisor is positive. Reject a larger dispatch under this profile even when the device can fit it. Check byte sizes separately in wide host arithmetic. Device limits can be smaller.

This restriction preserves [Sugu's arithmetic traps](../bootstrap-language.md#arithmetic). [WGSL integers][integers] can wrap at runtime. Reject an unproved operation before dispatch instead of changing its meaning. Permit division and remainder initially only on nonnegative dividends and positive divisors. Prove these ranges from **host-enforced** bounds, never plugin promises. Keep the checks in ordinary CPU calls.

Proposed diagnostics follow the [compiler format](../bootstrap-language.md#diagnostics). Report the offending expression, entry-to-helper call chain and a fix in text and JSON. Check defaults and nested fields too.

| Code | Rejected in this profile | Suggested repair |
| --- | --- | --- |
| GPU001 | Wrong entry parameters or result | Take `Pixel, &Image` and return `Rgba8` |
| GPU002 | Other numbers, floats, enums, optional or recursive data | Pass bounded `Int` fields or do the conversion on CPU |
| GPU003 | Heap allocation, strings, arrays, maps, resources or finalizers | Prepare data on the host and pass a fixed record or image |
| GPU004 | Pointers, stored borrows, `&mut`, mutable globals or arbitrary writes | Read immutable input and return this pixel |
| GPU005 | I/O, host callbacks, foreign calls, async or task creation | Run the effect outside the pass |
| GPU006 | Recursion, indirect calls or closures | Call a named, acyclic helper directly |
| GPU007 | Any loop, or a call graph whose expanded work exceeds the host budget | Use straight-line work, split the pass or stay on CPU |
| GPU008 | `panic`, `try`, unwrap, unchecked indexing or other fallible access | Resolve errors before dispatch or use `readClamped` |
| GPU009 | Possible overflow, narrowing trap or unsupported division or remainder | Narrow the inputs to the safe range shown in the diagnostic or move the expression to CPU |
| GPU010 | Atomics, barriers, shared scratch, derivatives or sampling across invocations' outputs | Read a completed input pass or use a host operation |

Apply these restrictions only to declared entries and their reachable code. For example, changing the first `2` in `center` to `3` yields `GPU009: product may reach 3221159936. Int allows at most 2147483647. Called from nearest.` An invalid kernel fails package checking even on a CPU-only machine. Failure to validate compiler-generated WGSL is a compiler defect. An unavailable device is a runtime capability decision.

## One source, four targets

Emit readable WGSL with a span map. Keep [Naga parsing and validation][naga] in packaging and the GPU host, outside the [dependency-free compiler](../compiler-plan.md#compiler-host). Tag the profile with its allowed operations and binding layout. Use the same [wgpu features as Ditherette][cargo]. No plugin needs four binaries.

| Host | Path from WGSL |
| --- | --- |
| Browser or worker | The [JavaScript host](../javascript-backend.md#target-and-platform) calls [WebGPU][module] directly, or Rust/Wasm uses [wgpu's browser backend][web]. The browser compiles WGSL. |
| macOS and iOS | wgpu uses Naga to [emit Metal Shading Language][msl] and Metal builds the pipeline. |
| Linux and supported Android devices | wgpu uses Naga to [emit SPIR-V for Vulkan][spv]. |
| Windows | wgpu uses Naga to [emit HLSL and invoke the Direct3D 12 shader compiler][dx]. Vulkan is another adapter choice. |

Select by actual capabilities. Where compute is unavailable, including WebGL-only browsers, offer CPU execution. A device shader compiler does not require a Sugu CPU JIT. Distribution policy remains a separate question.

## Ownership and dispatch

1. **Capture.** The host can grant permission to request an image pass. Declare that effect on the submitting function. The pixel function is pure. Keep device, queue, pipelines, textures and buffers with the host. A job takes ownership of an immutable image version or snapshots caller bytes before returning. A [Sugu borrow](../bootstrap-language.md#borrows-and-exclusivity) ends with its call. The job owns retained storage across suspension.
2. **Admit.** Check [device limits][limits], dimensions, format, binding extents, dispatch count and peak live bytes before allocation. Include captures, staging, cached inputs, output and readback. Two packed 4096² RGBA8 planes alone cost 128 MiB. Cap source size, call expansion, work per pixel, pixels and submissions per plugin. Account for repeated helper calls even with no loops. Shader validation alone gives no time budget.
3. **Bind.** Use explicit little-endian 32-bit words, R in the low byte, then G, B, A. Upload via typed views on the [JS host](../javascript-backend.md#layout-sensitive-operations). Bind immutable input, uniforms and a disjoint, fresh destination. The generated wrapper writes one word per pixel. A later packing pass can assign four palette indices to one writer. Never let four invocations update the same word. A texture-backed view uses integer texel loads with the same byte contract, a separate writable target and host-validated format and usage. Charge any conversion or copy. Ditherette's [resize shader][resize] already combines textures, plans and packed output.
4. **Schedule.** Keep eligible intermediates on one device. Use global coordinates across tiles. Bayer needs only the matching input tile. Nearest can bind the full source with tiled output, or a proved input footprint with a rebased origin. For arbitrary reads require the full input until such a proof exists. When crossing today's [byte-oriented facade][facade], budget readback and re-upload. Sharing a device alone does not expose resident engine buffers.
5. **Finish.** Check cancellation between bounded batches. Discard stale generations after reload. Keep in-flight allocations charged until [queue completion][queue] or device teardown. For [readback][map], copy mapped bytes into owned memory and unmap before reuse. Publish only after successful completion. On loss or memory rejection, release failed work before retrying from the snapshot within the same budget. Report the backend and reason. Honour strict GPU requests with an error. Cancellation never triggers fallback.

For the interface, let a component return a CPU-painted surface or a GPU texture to one host compositor. Upload dirty CPU regions, apply per-pixel effects offscreen and composite in paint order. Specify colour space and premultiplication at that boundary. Keep the editor's straight RGBA bytes separate from display conversion. A future fragment wrapper could call the same pure function. Host shaders handle geometry, blending and effects requiring derivatives. A CPU compositor can evaluate the same pixel function when the device is unavailable.

## What ships and what matches

Ship the entry's `.sg` source and all its dependencies, the profile version, entry name and output shape rule. Packaging emits WGSL, a binding description and a source map for inspection. Including these in the plugin is optional. At load, check the source under host limits and derive the shader and layout locally. Never execute publisher-supplied shader text or serialized compiler internals directly. Cache the compiled kernel by content, compiler and profile, and pipelines by device generation and layout. Unknown required profiles fail explicitly. This costs a check on cold load and avoids defining a stable executable IR format now. Follow the [compiler audit](../compiler-audit.md) before accepting untrusted modules.

Run the checked function over output coordinates in the embedded interpreter for tests and fallback. The [embedding prototype](../embedding.md) resets fuel per call and leaves memory unbounded. Charge the whole image job, including callbacks and retries, against one plugin budget. A fresh allowance per pixel defeats the limit.

An ahead-of-time build may use C or JavaScript after conformance. Require **byte equality** across these implementations and WGSL for this integer profile, including hidden RGB and alpha. Interpretation may be slow. Measure whole calls, including compilation and copies, before promising interactive fallback.

Keep floating-point effects outside this first contract. [WGSL permits differences in floating-point evaluation][float]. Even a small colour change can select a different palette index. Ditherette [measured this][plan]. Any later approximate profile needs explicit acceptance criteria for channel error, index changes, coverage and seams. It must leave the exact profile unchanged.

## Why this boundary

| Approach | What Sugu gains and pays |
| --- | --- |
| Checked Sugu → [WGSL through wgpu][wgpu] | One source, host-enforced work bounds, CPU reference and reuse of the existing device. Costs a range checker, emitter, diagnostics, binding adapter and conformance tests. |
| Embedded WGSL | Fastest route to arbitrary GPU algorithms, including workgroup memory. Public plugins would need a separate CPU path or shader interpreter and independent work restrictions. Keep this option for audited host shaders. |
| Fixed operation library | Cheapest to limit and reuse. A plugin can compose existing passes but cannot invent the next pixel rule without an engine release. Keep it for complex operations such as diffusion. |

The strongest objection is that even the small checker may cost more than exposing WGSL, yet still exclude most colour algorithms. The deciding test is whether a third party can change the Bayer rule, publish it and run it without a device or engine change. If only composition is required, the fixed library wins.

| Prior art | Lesson for Sugu |
| --- | --- |
| [Slang](https://shader-slang.org/) | Covers the target APIs and has capability checking. Its [CPU target is preliminary](https://docs.shader-slang.org/en/stable/external/slang/docs/cpu-target.html), and [WGSL has its own limits](https://docs.shader-slang.org/en/latest/external/slang/docs/user-guide/a2-03-wgsl-target-specific.html). Strong candidate for a separate shader language if the scope grows. |
| [rust-gpu](https://github.com/Rust-GPU/rust-gpu#readme) | A rustc backend emits SPIR-V. Requires Rust authoring or generation and another step for browser WGSL. |
| [CubeCL](https://github.com/tracel-ai/cubecl#readme) | A Rust kernel targets WebGPU, native GPUs and CPU through JIT compilation and multiple runtimes. Good precedent for a checked entry, extra runtime machinery for two maps. |
| [Mojo](https://github.com/modular/modular/blob/15ef3b795b69956f49c92370d7a7e15b89e12416/max/examples/gpu-intro/vector_addition.mojo) | Its example makes allocation, copies, grid size and synchronization explicit. Keep these decisions in the trusted host. |
| [Taichi](https://docs.taichi-lang.org/docs/master/hello_world) | Decorated functions distinguish parallel code from host code. Its [ahead-of-time modules](https://docs.taichi-lang.org/api/taichi/aot/) target a backend. Keep the distinction and defer device compilation. |
| [Futhark](https://futhark-lang.org/) | Pure array operations compile to CPU and GPU code. Borrow the independent map without adopting a full array optimizer. |
| [Metal shaders](https://developer.apple.com/documentation/metal/performing-calculations-on-a-gpu) | Direct control of compute pipelines and buffers on Apple devices. Use Metal as a target to avoid separate plugin implementations. |
| [Skia SkSL](https://skia.org/docs/user/sksl/) | Runtime effects supply a function inside Skia's shading, colour filtering or blending pipeline. This fits UI composition. Ditherette also needs general compute passes with explicit storage. |

## Validation evidence

I wrote this WGSL by hand for the Bayer function. Both buffers are tightly packed **tile-local** RGBA8. The 16-byte uniform holds the global origin and tile extent. Dispatch `ceil(width/8) × ceil(height/8)` groups.

```wgsl
struct Tile { origin: vec2<u32>, size: vec2<u32> }
@group(0) @binding(0) var<uniform> tile: Tile;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;

@compute @workgroup_size(8, 8)
fn bayer2(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.size) { return; }
    let i = id.y * tile.size.x + id.x;
    let p = tile.origin + id.xy;
    var delta = -24;
    if p.y % 2u == 0u {
        if p.x % 2u == 1u { delta = 8; }
    } else {
        delta = select(24, -8, p.x % 2u == 1u);
    }
    let c = src[i];
    let rgb = vec3<i32>(vec3<u32>(c, c >> 8u, c >> 16u) & vec3<u32>(255u));
    let outRGB = vec3<u32>(clamp(rgb + vec3<i32>(delta), vec3<i32>(0), vec3<i32>(255)));
    dst[i] = outRGB.r | (outRGB.g << 8u) | (outRGB.b << 16u) | (c & 0xff000000u);
}
```

Save the block as `bayer.wgsl` and run `naga --capabilities none bayer.wgsl`. Naga CLI 30.0.0 accepted this shader and a hand-written centre-nearest shader. It emitted SPIR-V, HLSL and MSL for both. The standalone MSL used placeholder bindings. Translation does not establish a working Metal or Direct3D pipeline.

I ran the two shaders with wgpu and Naga 29.0.4 on **software Vulkan** (Mesa 25.0.7 llvmpipe, LLVM 19.1.7). All six readbacks matched Ditherette `bccea972`'s frozen [perturb][oracle] and [resize][oracle-resize] functions byte for byte.

| Input and invocation | Bytes compared | Different |
| --- | ---: | ---: |
| 513×5 Bayer, every byte value at each matrix position | 10,260 | 0 |
| Same image cropped to a 511×4 tile at (1,1), compared with the full reference crop | 8,176 | 0 |
| Same source resized to 7×13, 1×1, 1027×3 and 513×5 | 22,952 | 0 |

To reproduce the input, use `k = floor(x / 2)` and RGBA `[k, 255 − (k mod 256), k + 17y, k + 31y]`, reducing each channel modulo 256. The resize shader read the full source and used the two integer centre formulas above.

At `70ce41e` I also called the two Sugu helpers through the Rust embedding API, with Rust handling pixel reads, clipping and writes. The full Bayer image and all four resizes matched the frozen reference. The CLI interpreter and native C backend both returned the four expected offsets, the 4 → 3 column sequence and 32,767 for the largest centre coordinate.

**Still unverified** are Sugu-to-WGSL emission, plugin loading, physical GPUs, the browser, device loss, budget enforcement and speed. Before shipping, repeat with generated output on each target, compare against independent expected bytes, and exercise denied capabilities, cancellation and CPU retry.

**Decision for Mia.** Is the fixed-strength Bayer pass followed by existing quantization, plus centre-nearest resize, enough for the first plugin proof? I recommend that scope. Requiring all colour spaces or adjustable strength immediately changes the arithmetic and conformance work.

[plan]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/docs/plans/gpu-dithering.md
[perturb]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/perturb.md
[bayer]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/ordered.md
[placement]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/placement.rs
[reconstruct]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/color/reconstruct.md
[nearest]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/common/alignment.rs#L61-L89
[integers]: https://www.w3.org/TR/WGSL/#integer-types
[naga]: https://github.com/gfx-rs/wgpu/blob/e99f5305ded96ff7006f0714d043a7f735bd45c2/naga/src/lib.rs#L1-L40
[cargo]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/Cargo.toml
[module]: https://www.w3.org/TR/webgpu/#dom-gpudevice-createshadermodule
[web]: https://github.com/gfx-rs/wgpu/blob/e99f5305ded96ff7006f0714d043a7f735bd45c2/wgpu/src/backend/webgpu.rs#L1846-L1905
[msl]: https://github.com/gfx-rs/wgpu/blob/e99f5305ded96ff7006f0714d043a7f735bd45c2/wgpu-hal/src/metal/device.rs#L212-L245
[spv]: https://github.com/gfx-rs/wgpu/blob/e99f5305ded96ff7006f0714d043a7f735bd45c2/wgpu-hal/src/vulkan/device.rs#L647-L715
[dx]: https://github.com/gfx-rs/wgpu/blob/e99f5305ded96ff7006f0714d043a7f735bd45c2/wgpu-hal/src/dx12/device.rs#L350-L415
[limits]: https://www.w3.org/TR/webgpu/#limits
[resize]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/gpu/resize/shader.rs
[facade]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/packages/ditherette/src/gpu-dither.ts#L367-L474
[queue]: https://www.w3.org/TR/webgpu/#dom-gpuqueue-onsubmittedworkdone
[map]: https://www.w3.org/TR/webgpu/#buffer-mapping
[float]: https://www.w3.org/TR/WGSL/#reassociation-and-fusion
[wgpu]: https://wgpu.rs/
[oracle]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/perturb.rs
[oracle-resize]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/scalar/nearest.rs
[indexed]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/gpu/area/indexed_shader.rs#L177-L257
