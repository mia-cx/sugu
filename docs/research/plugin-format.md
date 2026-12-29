# What a Sugu plugin ships

Proposal for [#25](https://github.com/mia-cx/sugu/issues/25) · 2026-12-29

**Publish one `.sugupkg` for every target.** It contains a manifest and either
plain data or Sugu source with its libraries and assets. The host checks the
source and chooses how to run it. Authors build once. Anyone who installs a
code plugin can read it.

**Run downloaded desktop code in a restricted helper process.** Interpret
small commands there. Compile image loops locally to WebAssembly (Wasm) and
run them in Wasmtime in that helper. Start with **32 rows per call**. Passing
a 4096 × 4096 RGBA8 image through the helper took 16–22 ms on Linux, versus
9–11 ms with Wasmtime in the app. A failed compiler or stuck execution can
then cost one worker instead of the editor and its unsaved document.

These are design choices for [Sugu](../../DIRECTION.md#design-decisions).
The [embedding prototype](../embedding.md#execution-limits) has neither a
sandbox nor a memory limit. Only the [boundary experiment](#what-a-row-costs)
below ran for this note.

## Why source

| What arrives | What the host still has to do | Verdict |
| --- | --- | --- |
| Source | Parse and check every bundled module. Keep language editions available. | Reuse the checker that embedding already needs. It can explain who needs access, show source locations and derive GPU code. |
| Serialized typed intermediate representation (IR) | Decode under limits. Prove types, moves, exclusivity, initialization, drop paths, effects and work bounds even if the producer lied. Keep old encodings working. | Saves parsing and hides the original text. Defer until cold starts justify a second verifier. |
| Core Wasm or a component | Validate the binary and restrict imports. Recover or separately supply the Sugu contracts and GPU algorithm. Provide an interpreter where Wasm is unavailable. | Useful execution format. Wasm validity alone says nothing about Sugu borrows, checked arithmetic or which helper requested a service. |
| Source plus publisher-built Wasm, IR or shaders | Either trust a second program or establish that it implements the checked source. Regeneration already yields the code to run. | Leave generated files out. A signature over both cannot establish equivalence. |
| Native binaries per target | Trust foreign code, maintain several builds and find another mobile format. | Reserve native compilation for code the app maintainer builds into the app. |

The strongest alternative is a **versioned, high-level IR** with a small
independent verifier. It could spare every device a front end on the plugin
path and let commercial authors omit source. A serialized “checked” flag
cannot distinguish a valid move from a [double drop](ownership-signatures.md#4-calls-and-separate-compilation).
We would freeze the representation while those rules are still changing.
Measure cold checking, download size and demand for private source before
taking on that contract. Even bytecode would expose the algorithm.

### Evidence from existing systems

| System | Primary evidence | Consequence for Sugu |
| --- | --- | --- |
| Zed | [Manifest and optional Rust](https://zed.dev/docs/extensions/developing-extensions) targeting `wasm32-wasip2`. The [host][zed] compiles a component in the background, sets up capabilities and yields on epochs. It carries [ten WIT bindings][zedapi] at this revision. | Discover contributions as data. Budget for old host interfaces. Yielding alone sets no end time. |
| Figma | [Manifest][figma] names JS, API version and allowed domains. Figma [replaced its shared JS sandbox][figsec] with a separate JS VM compiled to Wasm. Its review focused on user experience. | Separate moderation from enforcement. Keep the engine replaceable. |
| VS Code | [VSIX][vspack] can have [Node and web worker entries][vs]. The [extension host][vssec] has the editor's privileges. | A process can protect responsiveness while still granting too much. Restrict its services. |
| Obsidian | [Release files][obspack] are `main.js`, `manifest.json` and optional CSS. [Restricted mode][obs] blocks community code by default. Enabled plugins inherit app access. | Keep installation separate from activation. Scanning releases cannot enforce grants. |
| Blender | [ZIP manifest][blender] distinguishes themes and add-ons and lists permissions. Add-ons [bundle dependencies][blendlib], including Python wheels. [Python scripts][blendsec] have unrestricted execution. | Keep the data path and self-contained packages. Exclude native wheels and enforce requests at calls. |
| Lua | The [5.4 loader][luasrc] checks version and number formats. The [manual][lua] warns that inconsistent bytecode can still crash the interpreter. | A valid header is insufficient. |
| Luau | The [VM assumes compiler-produced bytecode][luau]. Its [format][luauver] drops old versions and expects recompilation from source. | Signing helps if the producer is trusted. Anyone can publish here. |
| Java | [Class files][java] carry versions, stack maps and optional line tables. The verifier checks instruction types against frames before [initialization][javaload]. | The model to follow if Sugu ever publishes IR. Sugu must also verify ownership and effects. |
| Wasm components | [WIT worlds][wit] describe imports and exports. The [component model][cm] exposes copied values and opaque handles across private memories. [Jco][jco] can translate components to browser ES modules. | Use typed interfaces. A list of pixels gives no zero-copy guarantee. One host-generated core module suffices for a band of rows. |
| Android | [DEX][dex] has a format version. In the [ART Pixel example][art], installation can compile profiled methods ahead of time or none at all. Interpretation, JIT and later profile compilation coexist. | Separate delivery from compilation. A rarely opened panel should cost no image compilation at install. |

## One package, two examples

Use a [ZIP][archive] with stored entries, sorted paths, fixed timestamps and
permissions. A small reader can index it without extraction or decompression.
Use UTF-8 JSON with unique keys. Permit only regular files in the declared
layout, portable lower-case relative paths and matching local and directory
entries. Reject aliases, traversal, duplicates, overlaps and unknown fields
for this format version. Limit download bytes, file count, path length,
JSON depth, source complexity and decoded asset sizes before allocating.
Use one immutable byte snapshot throughout.

These example manifests show the proposed format. Interface names are
absolute. Other IDs are relative, so `blend` becomes `acme/layers/blend`.
The registry supplies a detached signed release record for each archive.

### Diffusion pack

```text
diffusion-1.0.0.sugupkg
  data/atkinson.json
  data/floyd.json
  plugin.json
```

```json
{
  "format": 1, "id": "acme/diffusion", "version": "1.0.0", "kind": "data",
  "author": "Acme", "url": "https://example.org/plugins/diffusion", "age": 4,
  "host": "ditherette@1", "needs": [],
  "contributions": [
    {"point": "data", "id": "floyd", "schema": "diffusion@1", "file": "data/floyd.json"},
    {"point": "data", "id": "atkinson", "schema": "diffusion@1", "file": "data/atkinson.json"}
  ]
}
```

Each file follows [Ditherette's kernels][tap] with a positive divisor and
ordered `[dx, dy, weight]` triples relative to the current pixel.

`data/floyd.json`

```json
{"divisor":16,"taps":[[1,0,7],[-1,1,3],[0,1,5],[1,1,1]]}
```

`data/atkinson.json`

```json
{"divisor":8,"taps":[[1,0,1],[2,0,1],[-1,1,1],[0,1,1],[1,1,1],[0,2,1]]}
```

Accept bounded integers, positive weights totalling **at most** the divisor
(Atkinson distributes 6/8), and taps strictly ahead in scan order. Mirror
`dx` on reverse rows. Cap radius, tap count, products, error rows and total
work. The host's own diffusion loop applies them. [Today's engine](gpu-execution.md#what-can-a-diffusion-author-publish)
still needs that input. Palettes and threshold tiles use their own closed
schemas. Data packs cannot contain modules, evaluators, URLs to load, hooks
or services. No Sugu compiler or VM runs.

### Layers

```text
layers-1.0.0.sugupkg
  plugin.json
  src/blend.sg
  src/layers.sg
```

```json
{
  "format": 1, "id": "acme/layers", "version": "1.0.0", "kind": "code",
  "author": "Acme", "url": "https://example.org/plugins/layers", "age": 4,
  "host": "ditherette@1", "language": "sugu@1", "libraries": [],
  "needs": ["DocumentRead", "DocumentEdit", "ImportImage"],
  "contributions": [
    {"point": "panel", "id": "layers", "title": "Layers", "entry": "layers#panel"},
    {"point": "command", "id": "add", "title": "Add image layer", "entry": "layers#add"},
    {"point": "interface", "id": "acme/layers@1", "exports": {"addAbove": "layers#addAbove"}},
    {
      "point": "operation", "id": "blend", "entry": "blend#blendPixel",
      "profile": "pixel@1", "reads": "same-pixel",
      "inputs": [
        {"name": "below", "type": "Image", "main": true},
        {"name": "above", "type": "Image", "outside": "transparent"}
      ],
      "output": {"type": "Image", "size": "below"},
      "settings": {
        "version": 1,
        "mode": {"type": "Int", "choices": [0,1], "labels": ["Normal","Multiply"], "default": 0},
        "opacity": {"type": "Int", "min": 0, "max": 1000, "default": 1000}
      }
    }
  ]
}
```

```sugu
fn blendPixel(p: Pixel, below: &Image, above: &Image, s: &BlendSettings) -> Rgba8
```

The panel reads the graph and returns controls. The command asks the host
importer for an image and calls `addAbove`, which edits the graph in one
undo step. The interface lets a different plugin supply its own image.
[Layers](plugin-platform.md#a-layers-plugin-start-to-finish) needs no raw
file access. The checker shows the paths for each entry.

```text
layers#panel      DocumentRead → current graph and selection
layers#add        ImportImage → user selection via host importer
                  → layers#addAbove → DocumentRead, DocumentEdit → current edit
layers#addAbove   DocumentRead, DocumentEdit → current edit
blend#blendPixel  none → two supplied pixel views and settings only
```

An empty service set still permits reading supplied arguments. The kernel
receives no document handle. The runner must prove the advertised read
footprint, including helpers, before passing just those rows.

## The check every download must pass

1. **Authenticate the bytes.** Have the selected registry sign a detached
   release record containing registry origin, publisher ID, package ID,
   version, byte length and [SHA-256][sha] of the entire archive. Verify
   [Ed25519][rfc] over the exact record bytes with a host-configured key
   using a maintained library. Match the requested identity, length, digest
   and manifest before installing. Keep the digest outside the archive to
   avoid hashing itself. A registry signature attests to the release mapping.
   It grants no permissions and provides no independent author endorsement.
   Pin installed bytes by digest and verify again when reopening the archive.
   Refuse a changed digest at the same version from the same origin.
   Follow [TUF][tuf] for signed sizes and hashes. Key rotation, freshness,
   rollback and revocation policy belong to [#28](https://github.com/mia-cx/sugu/issues/28).
2. **Resolve without running anything.** Apply host moderation. Validate data
   schemas and every contribution against the host interface. Bundle the
   complete source of all library dependencies under `lib/<alias>/`. The manifest's
   `libraries` list locks each alias to an origin, name, version and content
   digest. Recheck the bundled tree against the lock. Resolve imports only
   there, in `src/`, or against the edition's standard library and approved
   interfaces. Reject build scripts, foreign declarations, executable assets,
   dynamic loaders and plugin-defined roots, even in unused modules.
3. **Check locally.** On install, the target's checker builds typed IR from
   those bytes. Check signatures, defaults, ownership, cleanup and GPU rules.
   Recompute [service paths](permissions.md#how-to-compute-it) for every
   possible entry, including callbacks, dependencies, initialization and
   teardown. Reject incomplete analysis, `Native` anywhere, or a mismatch
   between the union of entry requirements and the manifest's `needs`. Show each entry,
   consuming library, provider and scope in text or JSON. Count `print` as
   `Log`. A host-provided native service remains a named trust boundary.
4. **Bind just before use.** Only a successful local check can create the
   in-memory object accepted by the execution backend. Recheck on cold
   activation, update, reload or changed inputs. Generate Wasm only from
   that object. Apply [Wasm validation][wasm] and check the exact imports,
   memory maxima, exports and metering generated by the host. No start
   function, WASI, shared app memory or ambient JS. Recheck current policy,
   consent, provider identity and signature at entry. Supply only the
   scoped services that entry needs. A refusal leaves the entry inactive.
5. **Enforce at the app.** Validate each request against the live invocation,
   instance, generation, allowed operation, resource and remaining budget.
   Never trust a handle or caller ID in a message. The app owns the binding.
   Nested plugin calls require both the delegated scope and the callee's own
   grant. Copy bounded replies to private memory, validate the snapshot and
   commit only against the original document revision. A denied operation
   cannot fall back to another provider.

The local development command can skip registry provenance for a working
directory. It uses the same checker and runtime. An installed plugin cannot
select development mode. Never accept serialized compiler state, a native
[Wasmtime cache][wasmtdes] or a publisher's permission report as proof.
Keep checked modules in a bounded memory cache keyed by digest, language,
checker and backend build, target, resolved interfaces and profile. Discard
on invalidation. Do not persist executable caches in v1.

## Where each target runs it

Every row downloads the same archive and signed record. The app verifies the
record and digest. The checker below handles untrusted content under limits
at install and cold activation. Register contributions from checked declarations
without running plugin code. Data stops after schema checks and runs in the
host's existing operations. Interpret ordinary entries from typed IR.
Compile pure image work on first use. All rows apply the
[same limits](#limits-on-every-target).

| Target | Check and run | Isolation and stop |
| --- | --- | --- |
| Linux amd64 | Restricted helper checks source. Interpret commands. Compile image IR → core Wasm → [Cranelift][wasmtplat] x86-64. | Private [Wasmtime store][wasmt] per job. Restrict files and networking with [Landlock][linux] and [syscall filtering][seccomp], close inherited handles, add [memory.max][cgroups] where delegated. Parent can kill helper. |
| Windows amd64 | Same helper path and local x86-64 compilation. | [AppContainer][win] without network grants, [job memory limit][job], parent terminates the job on timeout. |
| macOS Apple silicon | Outside Mac App Store, check and interpret in a [sandboxed XPC service][macxpc]. Compile image IR → Wasm → ARM64 with the helper's [JIT entitlement][mac]. | Give the service no document or network entitlements. Stop work on timeout, discard late replies and retire the service. Interpret if executable memory is unavailable. For Mac App Store plan built-ins only. |
| iOS | Check all source in the app off the UI thread. Interpret small entries there. Emit metered core Wasm for heavy work in a dedicated worker inside a local [WKWebView][webkit]. | Private interpreter arena or worker memory. Only the host's fixed message bridge. Terminate worker at deadline. Fall back to the interpreter when [Lockdown Mode disables Wasm][lock]. |
| Android | Same app-side checker and interpreted commands. Emit metered Wasm for the system [WebView][webview] worker. No downloaded DEX, JAR or native libraries. | Same arena, restricted bridge, worker termination and interpreter fallback as iOS. |
| Web | App-supplied checker and interpreter in a [dedicated worker][workers]. Compile heavy entries via the [browser Wasm API][wasmjs]. | Private linear memory and typed messages. Terminate the worker on timeout. Use the JS-hosted Sugu interpreter if Wasm is disabled. |

These are proposed configurations. The checker, interpreter, code generators
and service adapters are trusted host code. Keep one interpreter context
per invocation with a separate allocation budget and no ambient callbacks.
Wasm sandboxes generated code within the worker.
A worker by itself still has web APIs. Only host code runs JS. Load a fixed
local page, disable navigation and network access, and pass verified modules
and bounded buffers. Never evaluate plugin strings or expose a general native
bridge. The web engine chooses its own machine-code strategy. A no-JIT desktop
uses the bounded interpreter inside the same helper. Use a smaller preview
when needed. Fail explicitly if a full render exceeds limits.

[Apple's agreement §3.3.1][agreement] restricts executable downloads and
Mac App Store distribution channels. [Review rules 2.5.2, 3.2.2(i) and
4.7][apple] leave catalogue approval uncertain. Support per-plugin consent,
age restrictions, universal links, reporting and blocking. Keep native APIs
private. [Google Play][play] makes an exception for indirect VM/interpreter
access. Neither is approval of this design. See [mobile research](mobile-plugins.md)
for the scope of the policy risk.

### Limits on every target

| Resource | Enforce before and during a job |
| --- | --- |
| Memory | Bound parsing, checking, IR expansion and generated code separately. Charge guest stack, heap, tables, retained state, host handles, drafts, shared buffers and GPU allocations against per-plugin and host totals. Reserve before allocating. Limit Wasm memory and table growth with [store limits][wasmtlim] or declared maxima. Cap simultaneous workers. |
| CPU and elapsed time | Charge one job across calls, bands, nested services and retries. Meter interpreter instructions, calls, loops and bulk work. Use [Wasmtime fuel and epoch interruption][wasmtcpu] on desktop. Emit fuel checks into browser Wasm at function entries and loop back edges, and charge variable-size operations by length. Poll cancellation during checking and interpretation. An independent host deadline stops new work and terminates unresponsive workers where supported. |
| Output | Reserve exact image dimensions, stride and byte count with checked arithmetic. Cap messages, bytes, logs, UI nodes, edits, service calls and outstanding requests before copying or queuing. Reject malformed or excess output. Bound host service duration and work separately. Guest fuel cannot interrupt a blocking native callback. |

Use fresh instances between unrelated calls, retaining scan state only for
the current job. Keep app-side resources under host ownership even if a
helper dies. On failure discard drafts, preserve the last good render and
release resources after in-flight users stop. File and network effects may
already have happened. Follow [unload order](../interop.md#plugin-model).

These limits bound guest work and owned bytes. Wasmtime's limiter excludes
runtime overhead. Browser heaps, driver allocations and an in-app interpreter
thread have no equivalent per-plugin hard process limit here. Do not promise
a hard wall-clock interrupt inside native code. Where the required bounds
cannot be enforced, disable downloaded code and keep the data path. The
[alpha's unbounded output and heap](../embedding.md#execution-limits) fail
this gate today.

### GPU functions

Ship the same ordinary pixel function for CPU and GPU. Check all reachable
helpers for purity, bounded loops, reads, arithmetic and total work, even
on a CPU-only device. The host generates and validates WGSL and owns the
bindings, queue and fresh output. No downloaded shader text or device handle.
For desktop use the host's [wgpu path](gpu-execution.md#one-source-four-targets)
to Vulkan, Direct3D 12 or Metal. For mobile use [WebGPU][wg] in the system
web view only where allowed and supported. Use WebGPU on web. Otherwise use
the same checked function on CPU. Keep GPU submissions small, cap in-flight
bytes until completion and discard cancelled results.

Follow [Mia's saved mode](../../DIRECTION.md#design-decisions) for preview
and export. Fast selects the quickest eligible backend. Safe requires
identical bytes and runs decimal functions on CPU. A sequential diffusion
recurrence stays on CPU with error rows carried between bands.

## What a row costs

[rows.c](plugin-format/rows.c) passes a 64 MiB image through an identity
operation. A row is 16 KiB. A band of 32 is 512 KiB. Timings are **milliseconds
per complete image**, the range of three run medians, rounded. Each run uses
one warm-up and nine timed passes per case on a shared Ryzen 9 7950X Linux
6.12 amd64 VM, GCC 14.2 `-O2`, Wasmtime C API 51.0.1 with fuel enabled.

| Boundary | 4,096 empty calls | 4,096 rows with pixels | 128 empty calls | 128 bands with pixels |
| --- | ---: | ---: | ---: | ---: |
| In-app C | 0.011 | 8.4–10.8 | <0.001 | 6.6–7.6 |
| In-app Wasmtime | 0.43–0.50 | 11.5–11.9 | 0.013–0.014 | 8.8–11.1 |
| Wasmtime helper | 62–94 | 93–114 | 2.28–2.40 | 15.6–22.1 |

The empty case makes the same call with zero bytes. Warm Wasm dispatch alone
cost about 104–123 ns per row, compared with 15–23 µs for a synchronous
process round trip. Scheduling varied enough that empty and full runs
overlap. Do not subtract independent timings to estimate copy bandwidth.

C copies input to a fresh destination. Wasm adds copies into and out of its
own fixed 1 MiB memory around `memory.copy`. The helper adds a 1 MiB shared
staging area and a Unix socket request and reply per band. That is one,
three or five full planes of copy traffic respectively. Each timed payload
is checked byte for byte outside the timer. The helper's [proportional
resident memory][proc] after the last run was 8.5–8.8 MiB across executions.
Both processes loaded Wasmtime, so shared pages count fractionally. This
snapshot excludes the app's two 64 MiB planes and says little about peak
compilation memory.

**The case against a helper is strongest for cheap effects.** Even an
identity pass can consume a whole 60 Hz frame (16.7 ms). Start a helper
on demand per active plugin, reuse it for that plugin's jobs and retire it
when idle. Reject nested calls beyond the worker cap. Batch messages,
run the pixel loop inside Wasm, and keep intermediate bands there across
compatible passes. Use dedicated input snapshots and output drafts.
Never hand the helper writable document pages. Try in-process Wasm next if
the helper misses [#12's eventual budgets](https://github.com/mia-cx/sugu/issues/12)
and the host accepts the larger impact of a runtime crash.

The probe uses `fork` for timing only. Production must start a clean restricted
process without the app's inherited address space. The probe excludes child
startup, sandbox setup, checking, compilation, rendering and actual service
traffic. It does not time two-input blending, phone bridges, Windows, Apple
silicon or a component ABI. The [earlier diffusion timings](mobile-plugins.md#speed)
cover computation separately. Repeat end to end on Linux and Apple silicon
before setting a performance guarantee.

To reproduce from the repository root, unpack the Linux x86-64 C API from
[Wasmtime 51.0.1](https://github.com/bytecodealliance/wasmtime/releases/tag/v51.0.1).
Point `api` at the directory containing `include` and `lib`. One run took
about three seconds.

```sh
api=/absolute/path/to/wasmtime-v51.0.1-x86_64-linux-c-api
out=$(mktemp -d)
gcc -O2 -Wall -Wextra -Werror -I"$api/include" docs/research/plugin-format/rows.c \
  -L"$api/lib" -Wl,-rpath,"$api/lib" -lwasmtime -o "$out/rows"
for run in 1 2 3; do "$out/rows" || exit 1; done
```

## Updates, debugging and cost when disabled

- **Compatibility.** Keep archive format, language edition (including standard
  library semantics), host interface major, pixel profile, plugin release and
  saved settings version independent. Support explicit editions with the
  current patched checker. Reject unsupported versions explicitly. Before
  dropping an edition, publish migration diagnostics and let authors rebuild.
  No downloaded legacy compiler. Data needs no edition.
- **Dependencies.** Install one version per plugin identity. Libraries are
  private to the archive. Other plugins supply [versioned interfaces](plugin-platform.md#how-two-plugins-cooperate)
  such as `acme/layers@1`. Resolve required providers before activation,
  reject cycles and disable only contributions needing absent optional
  providers. Preserve unknown settings. Report required, missing, disabled
  or incompatible plugins to the host. The host chooses how to open the
  document.
- **Debugging.** Preserve module, function and source spans through IR, Wasm
  instruction offsets and WGSL lines. Map stack traces to the exact package digest,
  entry, backend, source location, callers and band. Include library paths.
  For GPU or killed jobs report the last known dispatch or call when a stack
  is unavailable. Reproduce in the interpreter with the same input, grants
  and mode. Never include pixel contents or secrets in diagnostics by default.
- **Trusted speed.** Ship reviewed built-ins compiled with the app, using
  the same declarations, or expose a narrow native [host service](native-interop.md#the-engine-interface).
  Both require an app release to change native code. Even an approved
  registry download gets no direct FFI or “trusted” manifest switch.
- **Disabled.** A host that omits plugin support links no plugin loader,
  helper, Wasmtime, registry client or checker solely for plugins. Compiled
  built-ins still cost their code and declarations. A host with third-party plugins
  switched off can retain package bytes, settings and a small index on disk.
  Drain active work and drop instances, callbacks, caches and helper. No
  scanning, network polling, compilation or guest heap while off. Installed
  runtime binaries still take space.

## From an empty folder to publication

Proposed CLI for [the registry](https://github.com/mia-cx/sugu/issues/28)
and [host API](https://github.com/mia-cx/sugu/issues/29). None of these
plugin commands exists in the alpha.

1. Run `sugu plugin init acme/layers --host ditherette@1` in the folder.
   Use `--data` for a pack. Pick a registry and authenticate as the publisher.
2. Fill in the manifest and source or data. Add the public page, age rating
   and dependency pins. Run the host's local preview against a sample document.
3. Run **`sugu plugin build`** once. It resolves and bundles libraries, checks
   every contribution, prints the permission paths, validates pixel lowering
   and writes one archive and its digest. Review the report.
4. Run `sugu plugin publish dist/layers-1.0.0.sugupkg`. Upload those exact
   bytes. The registry checks name ownership and package contents, signs
   the release record and returns its immutable reference. Hosts decide
   whether to list or enable it.

**Decisions for Mia.** Require readable source in downloadable code plugins
for v1, and accept a separate desktop helper with the measured transfer cost?
I recommend both. The numerical preview and memory targets, real-device
results and store review remain open.

[zed]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host.rs#L606-L647
[zedapi]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host/wit.rs#L1-L69
[figma]: https://developers.figma.com/docs/plugins/manifest/
[figsec]: https://www.figma.com/blog/an-update-on-plugin-security/
[vspack]: https://code.visualstudio.com/api/working-with-extensions/publishing-extension
[vs]: https://code.visualstudio.com/api/advanced-topics/extension-host
[vssec]: https://code.visualstudio.com/docs/configure/extensions/extension-runtime-security
[obspack]: https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/main/en/Plugins/Releasing/Submit%20your%20plugin.md
[obs]: https://raw.githubusercontent.com/obsidianmd/obsidian-help/master/en/Extending%20Obsidian/Plugin%20security.md
[blender]: https://docs.blender.org/manual/en/latest/advanced/extensions/getting_started.html
[blendlib]: https://docs.blender.org/manual/en/latest/advanced/extensions/addons.html
[blendsec]: https://docs.blender.org/manual/en/latest/advanced/scripting/security.html
[luasrc]: https://www.lua.org/source/5.4/lundump.c.html
[lua]: https://www.lua.org/manual/5.4/manual.html#pdf-load
[luau]: https://luau.org/sandbox/
[luauver]: https://raw.githubusercontent.com/luau-lang/luau/master/Common/include/Luau/Bytecode.h
[java]: https://docs.oracle.com/javase/specs/jvms/se24/html/jvms-4.html#jvms-4.10.1
[javaload]: https://docs.oracle.com/javase/specs/jvms/se24/html/jvms-5.html#jvms-5.4.1
[wit]: https://raw.githubusercontent.com/WebAssembly/component-model/main/design/mvp/WIT.md
[cm]: https://raw.githubusercontent.com/WebAssembly/component-model/main/design/high-level/Choices.md
[jco]: https://raw.githubusercontent.com/bytecodealliance/jco/main/README.md
[dex]: https://source.android.com/docs/core/runtime/dex-format
[art]: https://source.android.com/docs/core/runtime/configure
[archive]: https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT
[tap]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/spec/dither/error_diffusion.md
[sha]: https://www.rfc-editor.org/rfc/rfc6234.txt
[rfc]: https://www.rfc-editor.org/rfc/rfc8032.txt
[tuf]: https://raw.githubusercontent.com/theupdateframework/specification/master/tuf-spec.md
[wasm]: https://www.w3.org/TR/wasm-core-2/
[wasmtdes]: https://docs.rs/wasmtime/51.0.1/wasmtime/struct.Module.html#method.deserialize
[wasmtplat]: https://docs.wasmtime.dev/stability-platform-support.html
[wasmt]: https://docs.wasmtime.dev/security.html
[linux]: https://docs.kernel.org/userspace-api/landlock.html
[seccomp]: https://docs.kernel.org/userspace-api/seccomp_filter.html
[cgroups]: https://docs.kernel.org/admin-guide/cgroup-v2.html
[win]: https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation
[job]: https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information
[macxpc]: https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingXPCServices.html
[mac]: https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-jit
[webkit]: https://developer.apple.com/documentation/webkit/wkwebview.md
[lock]: https://raw.githubusercontent.com/WebKit/WebKit/main/Source/JavaScriptCore/runtime/Options.cpp
[webview]: https://developer.android.com/develop/ui/views/layout/webapps/webview
[workers]: https://html.spec.whatwg.org/multipage/workers.html
[wasmjs]: https://www.w3.org/TR/wasm-js-api-2/
[agreement]: https://developer.apple.com/support/terms/apple-developer-program-license-agreement/
[apple]: https://developer.apple.com/app-store/review/guidelines/
[play]: https://support.google.com/googleplay/android-developer/answer/16559646?hl=en
[wasmtlim]: https://docs.rs/wasmtime/51.0.1/wasmtime/trait.ResourceLimiter.html
[wasmtcpu]: https://docs.rs/wasmtime/51.0.1/wasmtime/struct.Config.html#method.consume_fuel
[wg]: https://www.w3.org/TR/webgpu/
[proc]: https://docs.kernel.org/filesystems/proc.html
