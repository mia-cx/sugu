# How functions declare and receive permissions

Proposal for [#21](https://github.com/mia-cx/sugu/issues/21), 2026-12-29.
The [alpha](../alpha.md#commands) implements neither this syntax nor this report.

**Make each effect a required capability.** A signature says `needs {FileRead}`.
The caller supplies a reader. The host decides which folder it can read.
A test can supply an in-memory reader through the same interface.

## The rule for the language prompt

> `needs {A, B}` lists the host services a function may use, including through
> callees. Calls forward just those services. Omission means none on exports
> and inference on private functions. A callback's `needs E` carries its
> requirements into the caller. Only host and test roots bind services with
> `provide`. Importing a name grants nothing. `Native` marks unchecked
> foreign access and disqualifies a plugin.

## One folder, one reader

These are proposed Sugu interfaces. Examples use the [draft call syntax](../language-design.md#function-calls)
and [proposed `try`](../agent-authoring.md#candidates). Treat the functions below
as exports unless marked private.

```sugu
fn isLight(value: Int) -> Bool {
    return value >= 128
}

fn loadPalette(name: String) -> Result<Bytes, FileError> needs {FileRead} {
    return files#read(name)
}

fn twice(value: Int, f: fn(Int) -> Int needs E) -> Int needs E {
    return f(f(value))
}
```

`isLight` is pure. Define each service as one typed operation in the host API.
For example, the `files` module declares
`fn read(name: String) -> Result<Bytes, FileError> needs {FileRead}`.
The compiler lowers `files#read` to a call on an implicit, borrowed provider.
The service identity comes from the resolved interface, so a package cannot
gain access by declaring a lookalike or renaming an import.

`E` stands for the callback's set of requirements. Pass a pure inversion
function and `twice` needs nothing. Pass a function that logs each value and
it needs `Log`. A wrapper that also draws declares `needs {Draw, E}`.
Inside the generic body, only the callback can use the unknown services in
`E`. Calling `files#read` directly still requires naming `FileRead`.

```sugu
// In the trusted host, at the entry to the importer plugin.
let selected = try dialog#pickReadDir()
provide {FileRead = files#reader(&selected)} {
    return importer#loadPalette("dusk.hex")
}
```

The host needs `PickReadDir` and retains the directory handle. The plugin
receives only a read operation rooted there, with no listing, writing, or
parent access. Resolve names against the open handle. At open time, reject
absolute paths and escapes through `..`, symlinks or concurrent renames
([WASI path rules][paths]). A string prefix check cannot enforce this.
When the target cannot enforce containment, pass selected bytes instead.

The host supplies **one binding per service per entry call**. Missing bindings
fail before plugin code runs. Extra bindings stay with the host. A denied
path returns a file error. There is no fallback to the process filesystem.
For two independent directories, use two calls or pass the data explicitly.
The loader selects the roots. A plugin cannot acquire root status by naming
a function `main` or packaging a test.

## Replace the network

```sugu
fn fetchPalette(id: String) -> Result<String, NetError> needs {HttpGet} {
    return http#get(id)
}

fn fixture(id: String) -> Result<String, NetError> {
    if id == "dusk" {
        return Ok("#392e52")
    }
    return Err(NetError::Missing)
}

test "fetches the requested palette" {
    provide {HttpGet = fixture} {
        assert(fetchPalette("dusk") == Ok("#392e52"))
        assert(fetchPalette("dawn") == Err(NetError::Missing))
    }
}
```

Here the live provider would resolve IDs against one catalog origin and enforce
that scope on redirects. The test binds a function of the same type with no
host access. At a root, replace the bound requirement with the provider's
own requirements. A replacement that logs requires a separate `Log` grant.
Report the logical request and the bound implementation separately so the
test shows **no live network**. This gives
[behavior contracts](../behavior-contracts.md#useful-enforcement) a way to
record the actual environment, including substitutions.

## What flows through a dependency

Infer a private function's smallest set by taking the union of its direct
operations and callee requirements until recursive groups stop changing.
Show the result in the editor and checker. Allow an explicit `needs {}` to
keep a helper pure. Check each declared set as an upper bound and warn on
unused entries. Publish it in module metadata, including on function-valued
fields. Reject conversion to a callback type that hides a requirement.
The same applies to captures. A closure over a file handle still needs
`FileRead` to read it. Returning a handle cannot erase the check either.

Adding `HttpGet` to an export breaks its interface. Reject existing callers
that cannot supply it, including old plugin bindings on reload. Recheck
dependents and require a grant for the added service at the root. Removing
a requirement is safe for callers that already supply it. A new use of an
existing grant can leave the signature unchanged. Review the dependency paths
on updates even when the top-level list stays the same.

**Cost.** An editor command that loads a palette, changes a layer and draws
a preview says `needs {FileRead, LayerWrite, Draw}`. Three public wrappers
around that command add nine service names. Private wrappers add
no annotations. Parsing, quantizing and rendering to an ordinary pixel buffer
can all take data and stay pure. The [agent authoring cost](../agent-authoring.md#what-to-measure)
remains unmeasured.

**Strongest objection.** An ordinary `&ReadDir` argument makes delegation
visible at each call and can distinguish two directories. Implicit forwarding
means a dependency that adds `FileRead` can inherit the whole folder from
a caller that already needs it. The dependency's interface changes, but
the caller's source can stay untouched.
Have the checker show *which dependency* gets each service. Give a decoder
bytes when it only needs bytes.

## What the checker would say

Ditherette's [Palette Fit][fit] reads the palette during automatic analysis.
An explicit curve list skips that step. Split those entry points so applying
saved curves needs no palette grant. Here is the proposed analysis plugin
with two dependencies. The package versions, bindings and output are examples.
The [Rust analysis][analysis] is real. A direct native shim is hypothetical.

```sugu
fn analyze(image: &Image) -> Result<Curves, FitError> needs {PaletteRead, Native} {
    let colors = palette#current()
    return fit#derive(&image, &colors)
}
```

`palette` asks the editor for a snapshot of the active document's palette.
`fit` calls Rust through a C shim. `Native` is a reserved marker for
unrestricted foreign execution. **No plugin grant satisfies it.** A trusted
application may link the shim itself and offer a narrow `AnalyzeCurves`
operation instead. The report must name that trusted provider and its
unchecked implementation. Its behavior is the host maintainer's responsibility.

```sh
sugu check palette-fit --permissions --target desktop --policy editor.json
```

```text
BLOCKED  palette-fit@1.0.0  desktop  analyze
Reads the active document's palette if allowed to run.
Native code could access anything the process can. No grants issued.

PaletteRead  offered for active document
  analyze -> palette@1.1.0#current -> editor#readPalette
Native       P001  forbidden in plugins
  analyze -> fit@2.0.0#derive -> C:fit_analyze (Rust) at fit/src/lib.sg:12:5
  Move fit_analyze behind a host service or use a checked implementation.
```

Add `--json` for the same result. Agents can branch on codes and navigate
to the call site without parsing prose.

```json
{
  "schema": 1,
  "package": "palette-fit@1.0.0",
  "target": "desktop",
  "entry": "analyze",
  "decision": "blocked",
  "granted": [],
  "requests": [
    {
      "service": "PaletteRead",
      "policy": "offered",
      "scope": "active-document",
      "path": ["analyze", "palette@1.1.0#current", "editor#readPalette"],
      "boundary": "trusted-host"
    },
    {
      "service": "Native",
      "policy": "forbidden",
      "path": ["analyze", "fit@2.0.0#derive", "C:fit_analyze"],
      "boundary": "unchecked",
      "implementation": "Rust",
      "machineAccess": "unknown",
      "code": "P001",
      "source": {"file": "fit/src/lib.sg", "line": 12, "column": 5},
      "fix": "Move fit_analyze behind a host service or use a checked implementation."
    }
  ]
}
```

### How to compute it

1. Resolve the locked graph for one target without executing package code.
   Accept a file, module, package or `--entry` function. Default to every
   export of a library and every loadable entry of a plugin. Include load
   hooks, teardown, defaults and finalizers. Reject plugin build scripts and
   bundled native libraries even if an entry appears unused.
2. Walk checked IR, retaining a witness path per service and consuming
   dependency, plus each foreign site. Include both sides of branches.
   Substitute callback sets at calls. Show unresolved `E` on an isolated
   generic function. Require a closed set at plugin entry. Recompute from
   source or validated artifacts. A publisher's manifest is a claim.
3. Compare requests to the host's offered operations and scopes. The
   example policy offers `PaletteRead` for the active document only. Without
   policy show requirements only, with scope unknown. Reject direct native
   access in a plugin even without a policy file. Return 0 for a complete
   report with no policy violation, 1 for denial and 2 for an incomplete
   check. Missing code, unresolved dispatch or unverifiable metadata cannot
   earn approval. The loader repeats the check on the actual artifact and
   bindings before execution. The CLI itself never issues a grant.

This shows **possible operations**. Runtime input can choose the filename,
branch or destination. A host log can record actual requests and decisions.
Neither tells whether a plugin encoded private pixels in an allowed request.
Never infer “no network” past a native call. Apply the same rule to raw
pointers, arbitrary JS or Lua and dynamic loaders.

## Enforcement and limits

The [Rust prototype](../embedding.md#host-functions) already binds typed
callbacks at compile time. Every later script on that runtime sees each
registration. Extend [host signatures and call targets](../../host/src/ir.rs)
with service identity, bind providers per plugin invocation, and check each
operation against that instance's live grants at the host boundary. Treat old
unclassified callbacks as unchecked. Count captured `print` output as `Log`.
Disallow ambient mutable globals and access to the host's general registry.

Require the [ownership design](../compiler-audit.md#1-independent-values-need-a-precise-boundary)
to prevent forging, duplicating restricted handles or retaining borrowed ones
through records, callbacks, tasks or results. Reject escaping providers until
that holds. Preserve grants through authorized cleanup, then invalidate them
as part of [unload](../interop.md#plugin-model). A callback must never inherit
another plugin's grants.

Explicit time, entropy and memory statistics require `Clock`, `Random` and
`MemoryStats`. Computing from a supplied seed needs none. Allocation, execution
time, traps and contention remain observable even without those services.
An empty set promises no host operations. It cannot promise termination,
bounded memory, absence of timing channels or absence of explicit `&mut`
changes. See [SES limitations][limits] for concrete examples.

For [third-party plugins][trust], require isolated execution with enforced
memory, CPU, output and host-call limits. Disable untrusted loading on targets
that cannot enforce them. The [current fuel counter](../embedding.md#execution-limits)
stops counting inside callbacks and leaves heap growth unbounded. A permission
check alone cannot make this runtime safe for hostile code.

## Evidence behind the choice

The mechanisms below come from primary sources. The Sugu rules and trade-offs
are proposals. No runtime comparison or sandbox test was performed.

| System | What it does | Consequence for Sugu |
| --- | --- | --- |
| [Koka][koka] | Infers effect rows. [Mapping a function][map] propagates its effects. | Keep that visible link for callbacks. Simple set union suffices without general handlers. |
| [Effekt][effekt] | A block can use effects handled at the call site even when the higher-order function itself has no further requirements. | Cheap to write, but an empty set would take two readings. Spell out `E`. |
| [Austral][austral] | Derives linear capabilities from a root. Its [FFI discussion][ffi] proposes listing unsafe modules transitively. | Trace foreign calls to their origin. Leave copy rules to ownership. |
| [Pony][pony] | Derives specific authority such as TCP connect from `AmbientAuth`. The constructor can check the token by type alone. | Give the least authority needed. A live folder restriction also needs an actual bound handle. |
| [Roc][roc] | One platform supplies application I/O, including foreign primitives. | Keep that host boundary and narrow the available subset per plugin. |
| [Blood][blood] | Functions list services in `needs`. Roots use `provide` to install layers, including fixed test clocks. | Closest syntax. Use a single provider per service without a layer graph or live defaults. |
| [Deno][deno] | Scopes reads and network access at runtime. Same-thread code shares privileges. Native FFI can bypass checks. | Keep scoped grants, separate instances and block direct FFI. |
| [WASI][wasi] and the [component model][wit] | WASI exposes preopened directory descriptors. WIT worlds list imports and exports, with [owned and borrowed handles][handles]. | Check the import surface, then bind a concrete resource. A world alone cannot identify the folder. |
| [Java Security Manager][java] | Stack checks made library permissions brittle. Scattered checks, cost and low adoption led to deprecation in Java 17 and [permanent disablement in 24][disable], which retained the API. | Enforce authority at a few host operations. Avoid stack inspection and separate policy for every helper. |
| [JavaScript SES][ses] | Lockdown protects shared intrinsics. Compartments start without ambient host APIs and accept explicit endowments. | Check what callbacks bring with them. Require separate resource isolation. |

**Decision for Mia.** Accept implicit forwarding with one provider per service
per call, or pay for explicit handle arguments wherever the caller must choose
which resource a dependency receives. I recommend implicit forwarding for the
first plugin slice. Revisit it if real plugins need two differently scoped
readers in the same call.

[trust]: https://github.com/mia-cx/sugu/issues/13#issuecomment-8197527803
[fit]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/effects/palette_fit.rs#L87-L127
[analysis]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/effects/palette_fit_analysis.rs#L74-L85
[koka]: https://arxiv.org/abs/1406.2061
[map]: https://koka-lang.github.io/koka/doc/book.html#sec-effect-types
[effekt]: https://effekt-lang.org/docs/concepts/effect-polymorphism
[austral]: https://austral-lang.org/spec/spec.html#rationale-cap
[ffi]: https://austral-lang.org/spec/spec.html#capabilities-ffi-boundary
[pony]: https://www.ponylang.io/learn/tutorial/object-capabilities/derived-authority/
[roc]: https://www.roc-lang.org/docs/stable/langref/platforms/
[blood]: https://github.com/anomalyco/blood/blob/87bb2d62f564a5ee3f1651244f6c8250bfc4014a/docs/guide/effects.md#services-and-provide
[deno]: https://docs.deno.com/runtime/fundamentals/security/
[wasi]: https://github.com/WebAssembly/wasi-filesystem/blob/943f04e9bb60e4d610a919729874ac342b97a35a/wit/preopens.wit
[paths]: https://github.com/WebAssembly/wasi-filesystem/blob/943f04e9bb60e4d610a919729874ac342b97a35a/path-resolution.md
[wit]: https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/WIT.md#wit-worlds
[handles]: https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/WIT.md#handles
[java]: https://openjdk.org/jeps/411
[disable]: https://openjdk.org/jeps/486
[ses]: https://github.com/endojs/endo/blob/566760cbdf86f032b9164bc5a3d06c26097d1f70/packages/ses/README.md#compartment
[limits]: https://github.com/endojs/endo/blob/566760cbdf86f032b9164bc5a3d06c26097d1f70/docs/lockdown.md#limitations
