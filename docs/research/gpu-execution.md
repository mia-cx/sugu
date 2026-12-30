# How Sugu plugins run on the GPU

**Recommendation for [#16](https://github.com/mia-cx/sugu/issues/16)** · 2026-12-29 · Proposed

Start with ordinary Sugu functions that return **one output pixel**. A plugin names its entries in its manifest. The compiler checks every reachable helper and emits WGSL, the shading language of WebGPU. The host can run that shader through Ditherette's existing wgpu runtime or evaluate the same function on CPU.

**Admit bounded loops, immutable tables, multiple images and typed settings from the start.** Require byte equality for ordinary kernels. Reserve floating-point filters for an optional display-only profile. In one downscale a difference of one byte changed the result of a threshold test at 3,850 of 10,147 pixels. That matters in a palette editor.

Keep the [Rust engine and its shaders](../../DIRECTION.md#early-prototype-ditherette). The smallest convincing proof is an independently installed plugin with adjustable Bayer and a weighted half-size resize. Add the masked curve to exercise a second image. No host edits between installs. Exercise each on GPU and with GPU permission denied. Compare the bytes before and after palette matching. Test a nonzero tile origin, an oversized request and cancellation. **Cut floating-point preview first** if implementation cost grows. All three passes can use checked integers.

## What a plugin author writes

`Pixel` gives the **global** output coordinate and full output dimensions. `Image` is an immutable view with full input dimensions. `readClamped` extends the nearest edge and returns four `Int` channels in 0…255. `rgba8` clamps its arguments to that range. The [alpha](../alpha.md) can run scalar helpers today. The following entries, intrinsics and manifest contracts are proposals.

### Ordered dither with adjustable strength

Register a same-size pass, then feed its RGBA8 output to the engine's palette quantizer. The [separable recipe][perturb] and [existing shader][indexed] reconstruct bytes before matching. Here the working space is sRGB, placement is everywhere and the host validates `strength` in thousandths from 0 to 1,000. The signature makes the units explicit.

```sugu
struct BayerSettings {
    strengthPermille: Int
}

fn bayerChannel(v: Int, shift: Int) -> Int {
    return max(0, v * 512000 + shift + 256000) / 512000
}

fn bayer8(p: Pixel, src: &Image, settings: BayerSettings) -> Rgba8 {
    let x = p.x
    let y = p.y
    let rank = 0
    for bit in 0..3 {
        let a = x % 2
        let b = y % 2
        rank = rank * 4 + 2 * ((a + b) % 2) + b
        x = x / 2
        y = y / 2
    }
    let shift = (2 * rank - 63) * 255 * settings.strengthPermille
    let c = readClamped(&src, p.x, p.y)
    return rgba8(bayerChannel(c.r, shift), bayerChannel(c.g, shift),
                 bayerChannel(c.b, shift), c.a)
}
```

The loop reads three pairs of coordinate bits in [Ditherette's order][ranks]. The maximum rank goes 3 → 15 → 63. Combine the [centred Bayer field][bayer], [unit sRGB range][placement], ¼ scale and slider denominator to get `255 × (2 × rank − 63) × strengthPermille / 512000`. Adding half the denominator implements [rounding][reconstruct]. Preserve alpha and perturb even hidden RGB.

### Brightness curve with an image mask

Use the same [sRGB remap][curves] on R, G and B. The second image's alpha controls the bend at each pixel. Zero leaves the source untouched and 255 applies the curve fully. Build the 256-entry table once per curve edit. Store each output in byte units multiplied by 16,384, rounded to the nearest integer. This postpones byte rounding until after blending.

```sugu
fn bend(v: Int, m: Int, curve: &Table<Int>) -> Int {
    let scaled = v * 16384 * (255 - m) + curve[v] * m
    return (scaled + 2088960) / 4177920
}

fn brighten(p: Pixel, src: &Image, mask: &Image, curve: &Table<Int>) -> Rgba8 {
    let c = readClamped(&src, p.x, p.y)
    let m = readClamped(&mask, p.x, p.y).a
    return rgba8(bend(c.r, m, &curve), bend(c.g, m, &curve),
                 bend(c.b, m, &curve), c.a)
}
```

The host requires matching extents and table entries in 0…4,177,920. Even independent upper bounds on both products plus the rounding bias fit in `Int`. This models one effect at an RGBA8 boundary. Ditherette keeps [continuous RGB][carrier] between effects, so inserting this pass mid-chain changes that contract.

### Bilinear resize with weighted taps

Ditherette [widens the triangle when shrinking][bilinear]. Limit this example to at most 2× shrink per axis. Four weighted source samples per axis then suffice, including edge extension. The plugin prepares two tables when dimensions change. Each output column or row has four consecutive `Tap` records with an in-bounds `coord` and an integer `weight` in 0…512. This leaves filter design with the plugin. The prototype prepared tables in Rust. The plugin proof must also run the setup code in ordinary CPU Sugu, which needs arrays and wide integers beyond the alpha.

```sugu
fn bilinear(p: Pixel, src: &Image, xs: &Table<Tap>, ys: &Table<Tap>) -> Rgba8 {
    let sum = Int4(0, 0, 0, 0)
    for j in 0..4 {
        let y = ys[4 * p.y + j]
        for k in 0..4 {
            let x = xs[4 * p.x + k]
            let c = readClamped(&src, x.coord, y.coord)
            sum = sum + channels(c) * (x.weight * y.weight)
        }
    }
    return packChannels((sum + 131072) / 262144)
}
```

`Int4`, `channels` and `packChannels` abbreviate four independent checked channel calculations, including alpha, with the same final clamping as `rgba8`. Even 16 maximal terms give only `16 × 255 × 512² = 1,069,547,520`. The output divides by 512² with a half-unit bias.

For input length `s`, output length `d` and output coordinate `i`, use the [centre anchor][coordinates]. Set `n = (2i + 1)s − d` and `h = 2d`. For four positions `j` starting at `floor(n/h) − 1`, the raw weight is `max(0, 2 × max(s,d) − abs(jh − n))`. Clamp the stored coordinate after computing its weight. Use wide CPU arithmetic and mathematical floor, including for negative positions. Normalize each group by its sum. For the integer version, floor each normalized weight times 512 and distribute remaining units by largest remainder, earlier tap first on ties. The weights now sum to 512.

The floating-point preview uses the same loops with binary32 normalized weights, `Sample4` accumulation and a final `previewRgba(sum)`. Pass identical table bits to both backends. The trials below show how closely each version follows the frozen filter. Neither qualifies as an exact replacement for it.

### What can a diffusion author publish?

**Today, neither a new scan written in Sugu nor a custom set of engine weights.** The [embedding prototype](../embedding.md) has scalar calls. The [public API][kernels] and [production request][diffusion] select named kernels. This pixel API only reads immutable inputs, so even its CPU fallback cannot carry an error into the next pixel.

Recommend a separate ordinary CPU Sugu plugin entry for a new recurrence once the host can lend a source, grant exclusive output and provide budgeted row storage. Charge and cancel by row while retaining the scan state across bands. The author controls feedback, tap order and serpentine direction as in the [reference][scan]. Keep the existing [engine schedules][plan] for built-ins. A future host operation accepting tap weights alone would cover new stencils but could not express a new feedback rule. Sequential interpreter speed still needs measuring.

## Language contract

Check the [shared typed intermediate representation](../compiler-plan.md#typed-ir-and-the-reference-interpreter) after normal type, borrow and evaluation-order checks. Validate it again before emission. Permit `Bool`, checked 32-bit `Int`, fixed records of those values, constants, mutable locals, branches, bounded ranges, returns and direct calls. Entries return one pixel on every path. The host owns the outer iteration and all writes. Invocation order is unobservable.

### Arguments and bindings

The signature names inputs. The manifest supplies shape relations and numeric bounds. Compile against these bounds and enforce them again at dispatch, before allocation or indexing.

| Argument | Contract |
| --- | --- |
| Settings record by value | Snapshot into a uniform block. Generate explicit aligned offsets. Encode booleans as 0 or 1 in 32-bit slots. A slider changes data without recompilation. |
| `&Image` | Read-only packed buffer or texture view per input. Validate dimensions, stride, format, origin and accessible extent. A mask cannot alias a writable destination. |
| `&Table<T>` | Read-only storage buffer of fixed-layout elements. Require a fixed length or checked relation such as `4 × outputWidth`. Validate every element against declared bounds. A palette may declare 1…256 entries and iterate to its actual length. |
| Result | The wrapper alone selects the fresh output address. Charge all bindings against host and device limits. |

Prove table indices from the loop variable, channel range or declared length relation. For example, `4 * p.x + k < 4 * p.width` follows from `p.x < p.width` and `0 ≤ k < 4`. Otherwise reject. Admit axes of 1…32,768 for these examples, subject to tighter device limits. Use wide host arithmetic for byte sizes. Snapshot or retain immutable versions of **all** inputs before validating their contents, so an asynchronous dispatch cannot observe a changed weight or coordinate.

### Bounded work

Allow half-open `for i in 0..n` with unit stride and an immutable index. Evaluate `n` once. Accept a nonnegative literal, a host-validated setting or a table length with a declared maximum. Reject data-dependent termination, recursion and `while`. For small fixed loops, propagate integer ranges one iteration at a time under a compiler work limit. Otherwise require a safe invariant for every iteration. Do not unroll merely to emit a shader.

Count scalar operations, calls, table reads and image reads separately in lowered code. Add sequential costs, take the componentwise maximum across branches, and charge each helper at every call. For bound `N`, charge setup, `N + 1` tests and `N × (body + increment)`. Nested bounds multiply. Bilinear uses at most 16 image reads and 20 tap reads per pixel. Multiply by the output area and add wrapper work, padding guards and all other passes. Reject overflow or an exceeded host quota before submission. A host may admit a smaller actual range within its checked maximum. Budget compilation separately and stop submitting when cancelled. This bounds admitted work, with no promise of a wall-clock deadline.

### Exact arithmetic and display-only floats

The default profile preserves [Sugu's arithmetic traps](../bootstrap-language.md#arithmetic). [WGSL integers][integers] can wrap at runtime. Reject an unproved operation. For division and remainder initially require nonnegative dividends and positive divisors. Use interval checks at each call site. Require **identical output bytes** on CPU and GPU, including hidden RGB and alpha. Equality here compares the same algorithm with the same inputs. A fixed-point approximation can still differ from the Rust algorithm it models.

For a later **preview profile**, use a distinct result type `PreviewRgba` and kernel-only `Sample` values. Declare the preview rendering capability on the caller. The host may display this surface. Sugu cannot read it back, branch on it, pass it to an exact kernel, pick a palette index from it, save it in project state or export it. Recompute from the original inputs on the exact path for those uses. A preview-only effect needs an exact companion for export. This keeps [observable language arithmetic](../../DIRECTION.md#design-constraints) identical. Any relaxation for editable pixels would require a product decision.

- Start with binary32 weighted sums. Per channel allow up to 16 terms, each a byte converted exactly to binary32 times at most two weights in [−1,1]. Allow addition, subtraction and final clamp to 0…255 with half-up rounding. No division, transcendentals, float comparisons, control flow on samples, integer casts or arbitrary float arithmetic. Precompute coefficients on CPU. This covers small convolutions and colour matrices. General hue conversion stays outside this profile.
- Reject NaN, infinity, subnormal weights and out-of-range values before upload. Canonicalize signed zero. The expression shape bounds the sum of absolute terms by 4,080 and forbids invalid operations. Do not depend on a shader catching a non-finite value. [WGSL permits reassociation, fusion and flushing][float-rules]. A device failing conformance loses this capability.
- The CPU reference multiplies weights first, then multiplies by the channel, and adds in loop order, rounding each operation to binary32, nearest-even. Round final bytes with `floor(clamp(sum, 0, 255) + 0.5)`. Require **at most one byte level per channel per pass**, including alpha, versus that CPU result on identical inputs. No accumulated error promise for a chain. Keep preview output terminal in the first version. This is a proposed acceptance gate, not evidence about every driver.

Ditherette [reported][plan] 406 index disagreements in 346,777,600 comparisons across 32 full-size cases, with reconstructed RGBA differences up to 81. Its Yliluoma trials found 4,424 disagreements in 43,347,200 indices with a maximum byte difference of 238. Small arithmetic errors can cross a palette boundary. A tolerance for preview channels says nothing about index equality.

### Diagnostics

Proposed diagnostics follow the [compiler format](../bootstrap-language.md#diagnostics). Report the offending expression, entry-to-helper call chain and a fix in text and JSON. Check defaults and nested fields too.

| Code | Rejected | Suggested repair |
| --- | --- | --- |
| GPU001 | Wrong entry parameters or result | Declare a pixel entry, its inputs and one output colour |
| GPU002 | Other numbers, ordinary floats, enums, optional or recursive data | Pass bounded `Int` fields or do the conversion on CPU |
| GPU003 | Heap allocation, strings, arrays, maps, resources or finalizers | Prepare data on the host and pass a fixed record, table or image |
| GPU004 | Pointers, stored borrows, `&mut`, mutable globals or arbitrary writes | Read immutable input and return this pixel |
| GPU005 | I/O, host callbacks, foreign calls, async or task creation | Run the effect outside the pass |
| GPU006 | Recursion, indirect calls or closures | Call a named, acyclic helper directly |
| GPU007 | Unproved loop bound or unsupported loop form | Replace `while` with a range and declare the maximum |
| GPU008 | `panic`, `try`, unwrap, unproved index or other fallible access | Resolve errors before dispatch, prove the length or use `readClamped` |
| GPU009 | Possible overflow, narrowing trap or unsupported division or remainder | Narrow the inputs to the safe range shown or move the expression to CPU |
| GPU010 | Atomics, barriers, shared scratch, derivatives or reading other invocations' outputs | Read a completed input pass or use a host operation |
| GPU011 | Work bound exceeds quota | Report the contributing loop bounds and totals. Reduce taps or dimensions |
| GPU012 | Unsupported sample operation or preview value escapes | Use a bounded weighted sum or compute the exact value on CPU |
| GPU013 | Dispatch input violates its shape or value contract | Name the argument, offending element and required range |

For example, `GPU007: radius has no upper bound in blur → gather. Declare a maximum for radius or use a fixed range.` Fail package checks even on CPU-only machines for invalid declared kernels. Keep host input errors, unavailable device capabilities and compiler-generated WGSL defects distinct.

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
4. **Schedule.** Keep eligible intermediates on one device. Use global coordinates across tiles. Bayer needs only the matching input tile. Bilinear can bind the full source with tiled output, or a proved input footprint with a rebased origin. For arbitrary reads require the full input until such a proof exists. When crossing today's [byte-oriented facade][facade], budget readback and re-upload. Sharing a device alone does not expose resident engine buffers.
5. **Finish.** Check cancellation between bounded batches. Discard stale generations after reload. Keep in-flight allocations charged until [queue completion][queue] or device teardown. For [readback][map], copy mapped bytes into owned memory and unmap before reuse. Publish only after successful completion. On loss or memory rejection, release failed work before retrying from the snapshot within the same budget. Report the backend and reason. Honour strict GPU requests with an error. Cancellation never triggers fallback.

For the interface, let a component return a CPU-painted surface or a GPU texture to one host compositor. Upload dirty CPU regions, apply per-pixel effects offscreen and composite in paint order. Specify colour space and premultiplication at that boundary. Keep the editor's straight RGBA bytes separate from display conversion. A future fragment wrapper could call the same pure function. Host shaders handle geometry, blending and effects requiring derivatives. A CPU compositor can evaluate the same pixel function when the device is unavailable.

## What ships

Ship the entry's `.sg` source and all its dependencies, the profile version, entry name and output shape rule. Packaging emits WGSL, a binding description and a source map for inspection. Including these in the plugin is optional. At load, check the source under host limits and derive the shader and layout locally. Never execute publisher-supplied shader text or serialized compiler internals directly. Cache the compiled kernel by content, compiler and profile, and pipelines by device generation and layout. Unknown required profiles fail explicitly. This costs a check on cold load and avoids defining a stable executable IR format now. Follow the [compiler audit](../compiler-audit.md) before accepting untrusted modules.

Run the checked function over output coordinates in the embedded interpreter for tests and fallback. The [embedding prototype](../embedding.md) resets fuel per call and leaves memory unbounded. Charge the whole image job, including callbacks and retries, against one plugin budget. A fresh allowance per pixel defeats the limit.

An ahead-of-time build may use C or JavaScript after conformance. Interpretation may be slow. Measure whole calls, including compilation and copies, before promising interactive fallback.

## Why this boundary

| Approach | What Sugu gains and pays |
| --- | --- |
| Checked Sugu → [WGSL through wgpu][wgpu] | One source, host-enforced work bounds, CPU reference and reuse of the existing device. Costs a range checker, emitter, diagnostics, binding adapter and conformance tests. |
| Embedded WGSL | Fastest route to arbitrary GPU algorithms, including workgroup memory. Public plugins would need a separate CPU path or shader interpreter and independent work restrictions. Keep this option for audited host shaders. |
| Fixed operation library | Cheapest to limit and reuse. A plugin can compose existing passes but cannot invent the next pixel rule without an engine release. Keep it for complex operations such as diffusion. |

The strongest objection is the cost of checking ranges, table shapes and expanded work while the profile still excludes many colour effects. Bounded maps still justify it. Embedded WGSL would also need a work policy for third-party code and a CPU implementation for denied devices. Revisit that choice if plugins need general shader control flow and the product can accept GPU-only plugins.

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

## What the prototypes measured

Naga CLI 30.0.0 accepted all four hand-written WGSL shaders with `--capabilities none`. I dispatched them through wgpu and Naga 29.0.4 on **software Vulkan** (Mesa 25.0.7 llvmpipe, LLVM 19.1.7). The comparisons use Ditherette's frozen Rust code at `bccea972`. Counts include all four channels. A difference of 1 means one level out of 255.

| Pass | Different bytes / total vs frozen Rust | Largest difference | Different alpha bytes |
| --- | ---: | ---: | ---: |
| [Bayer 8×8][oracle], eight strengths | 0 / 524,288 | 0 | 0 |
| [Masked brightness curve][curve-code] | 6 / 262,144 | 1 | 0 |
| [Bilinear][bilinear-code], integer weights | 31,275 / 682,564 | 1 | 2,375 |
| Bilinear, binary32 weights | 3,875 / 682,564 | 1 | 0 |

**The CPU algorithm matters.** Both resizers had zero byte differences against scalar Rust evaluating the same table and arithmetic as each shader. The curve also matched its scalar fixed-point calculation exactly. The frozen resize uses [binary64 accumulation][samples]. The frozen curve uses a continuous binary32 spline. The measured discrepancies are between algorithms. This experiment supplies no evidence of a hardware speedup or a general error bound.

For the 257×129 → 139×73 resize, every one of the 3,850 differences between binary32 and the frozen filter was in blue. All 3,850 crossed the `blue >= 128` threshold on the checkerboard. This is a deliberately sensitive synthetic test, separate from the editor's measured palette-index counts. Do not silently substitute either new filter for existing saved recipes.

**Why half-size is a good first port.** For exactly 2× shrink on both axes, each tap group has weights `[1,3,3,1]/8`. All are exactly representable in units of 1/512. Both shaders matched every one of the 32,768 reference bytes on the 256×128 → 128×64 case. This exercises the full 16-read loop without asking Mia to approve a different rendering.

### Reproducing the comparisons

Use packed RGBA8 and reduce channel expressions modulo 256. Bind full images at origin (0,0). Dispatch `ceil(width/8) × ceil(height/8)` workgroups and discard excess invocations.

- **Bayer.** At 2048×8, set `k = floor(x / 8)` and input `[k, 255−k, k+17y, x+31y]`. Test strengths 0, 1, 125, 300, 500, 733, 999 and 1,000. Divide by 1,000 as binary32 for `perturb`. Each matrix position sees every red byte. Compare before quantization.
- **Curve.** At 256×256, use `[x, 255−x, x+17y, x+31y]` and mask alpha `y`. Call `Curves::apply_masked` with `y/255` and three sRGB remaps through `(0,0), (0.5,0.75), (1,1)`, then `to_rgba8`. Supply the mask directly to the reference, which [normally derives masks from colour][masks]. Independently tabulate the cubic in binary64. For normalized input `t < 0.5` use `1.5t + 1.5t² − 3t³`. Otherwise use `0.75 + 0.75u − u² + u³` with `u = t − 0.5`. Multiply by 255 × 16,384 before rounding.
- **Resize.** Use `[73x+19y, 11x+101y, 255×((x+y) mod 2), 5x+17y]`. Compare `resize_bilinear_into` at centre alignment. Resize 257×129 to 401×193, 139×73, 173×241 and itself. Also resize 1×17 to 7×9 and 256×128 to 128×64. For preview weights divide the integer numerator by the sum in binary64, then round to binary32 once.

<details>
<summary>Hand-written WGSL for the four measurements</summary>

Prepend this common block to each entry below. Save each combination as a separate `.wgsl` file and run `naga --capabilities none file.wgsl`. The uniform contains output dimensions, source stride in pixels and the Bayer slider value (zero for other passes).

```wgsl
struct Params { width: u32, height: u32, stride: u32, strength: i32 }
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;
fn unpack(c: u32) -> vec4<i32> {
    return vec4<i32>(vec4<u32>(c, c >> 8u, c >> 16u, c >> 24u) & vec4<u32>(255u));
}
fn pack(c: vec4<i32>) -> u32 {
    let v = vec4<u32>(clamp(c, vec4<i32>(0), vec4<i32>(255)));
    return v.r | (v.g << 8u) | (v.b << 16u) | (v.a << 24u);
}
```

**Bayer 8×8**

```wgsl
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.width || id.y >= p.height { return; }
    let i = id.y * p.width + id.x;
    var rank = 0;
    var x = i32(id.x);
    var y = i32(id.y);
    for (var k = 0; k < 3; k++) {
        let a = x % 2;
        let b = y % 2;
        rank = rank * 4 + 2 * ((a + b) % 2) + b;
        x = x / 2;
        y = y / 2;
    }
    let shift = (2 * rank - 63) * 255 * p.strength;
    let c = unpack(src[i]);
    let rgb = max(vec3<i32>(0), c.rgb * 512000 + vec3<i32>(shift + 256000)) / 512000;
    dst[i] = pack(vec4<i32>(rgb, c.a));
}
```

**Masked brightness curve**

```wgsl
@group(0) @binding(3) var<storage, read> mask: array<u32>;
@group(0) @binding(4) var<storage, read> lut: array<i32>;
fn bend(v: i32, m: i32) -> i32 {
    return (v * 16384 * (255 - m) + lut[v] * m + 2088960) / 4177920;
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.width || id.y >= p.height { return; }
    let i = id.y * p.width + id.x;
    let c = unpack(src[i]);
    let m = unpack(mask[i]).a;
    dst[i] = pack(vec4<i32>(bend(c.r,m), bend(c.g,m), bend(c.b,m), c.a));
}
```

**Integer bilinear**

```wgsl
struct Tap { coord: u32, weight: i32 }
@group(0) @binding(3) var<storage, read> xs: array<Tap>;
@group(0) @binding(4) var<storage, read> ys: array<Tap>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.width || id.y >= p.height { return; }
    let i = id.y * p.width + id.x;
    var sum = vec4<i32>(0);
    for (var j = 0u; j < 4u; j++) {
        let y = ys[id.y * 4u + j];
        for (var k = 0u; k < 4u; k++) {
            let x = xs[id.x * 4u + k];
            let c = unpack(src[y.coord * p.stride + x.coord]);
            sum += c * (x.weight * y.weight);
        }
    }
    dst[i] = pack((sum + vec4<i32>(131072)) / 262144);
}
```

**Preview bilinear**

```wgsl
struct Tap { coord: u32, weight: f32 }
@group(0) @binding(3) var<storage, read> xs: array<Tap>;
@group(0) @binding(4) var<storage, read> ys: array<Tap>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.width || id.y >= p.height { return; }
    let i = id.y * p.width + id.x;
    var sum = vec4<f32>(0);
    for (var j = 0u; j < 4u; j++) {
        let y = ys[id.y * 4u + j];
        for (var k = 0u; k < 4u; k++) {
            let x = xs[id.x * 4u + k];
            let c = unpack(src[y.coord * p.stride + x.coord]);
            sum += vec4<f32>(c) * (x.weight * y.weight);
        }
    }
    dst[i] = pack(vec4<i32>(floor(clamp(sum, vec4<f32>(0), vec4<f32>(255)) + vec4<f32>(0.5))));
}
```

</details>

<details>
<summary>Smaller control cases and the Sugu alpha checks</summary>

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

Register `nearest` as a pass with a caller-selected output extent. Copy all four bytes using the [default centre anchor][nearest]. For 4 → 3 pixels this selects source columns 0, 2 and 3.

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

</details>

**Still unverified** are Sugu-to-WGSL emission, plugin loading, physical GPUs, the browser, device loss, budget enforcement and speed. Repeat the comparisons on generated shaders across all targets before shipping.

**Decision for Mia.** May a plugin publish a separately named filter with its own exact byte contract? I recommend yes. Keep existing recipes on Rust. If the proof must reproduce existing results byte for byte, restrict bilinear to half-size and keep the masked curve as a separate experiment. Arbitrary ratios and the tested curve fail that gate.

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
[wgpu]: https://wgpu.rs/
[oracle]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/perturb.rs
[oracle-resize]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/scalar/nearest.rs
[indexed]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/gpu/area/indexed_shader.rs#L177-L257
[ranks]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/ordered.rs#L66-L87
[curves]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/effects/curves.md
[carrier]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/effects/image.rs
[bilinear]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/scalar/bilinear.md
[coordinates]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/common/coordinates.rs
[diffusion]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/contract/request.rs#L204-L217
[scan]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/error_diffusion.md
[float-rules]: https://www.w3.org/TR/WGSL/#floating-point-evaluation
[curve-code]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/effects/curves.rs#L757-L797
[bilinear-code]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/scalar/bilinear.rs
[samples]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/resize/common/sample.rs
[masks]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/effects/mask.md
[kernels]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/packages/ditherette/src/types.ts#L146-L200
