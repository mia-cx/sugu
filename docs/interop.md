# Sugu Design Notes: Interoperability

> **Status:** Draft
>
> Sugu should provide one typed module surface over Sugu, native, JavaScript, and Lua implementations. Module and invocation boundaries should feel lightweight while type, ownership, resource, and runtime boundaries remain explicit.

## Guiding Rule

> **Blur module and invocation boundaries, but keep type, ownership, and runtime boundaries honest.**

Interop should feel like ordinary Sugu code after a foreign interface has been declared. The declaration is responsible for describing conversions and boundary behavior.

## Interop Layers

Sugu should distinguish three external interfaces:

1. **C ABI** for native libraries and portable embedding.
2. **JavaScript host interface** for browsers, Node.js, workers, and npm.
3. **Lua host interface** for lightweight embedded scripting and plugins.

The internal Sugu native ABI and bytecode module ABI remain separate from these external interfaces.

## C ABI Foundation

The C ABI is the native interoperability baseline. It supports importing and exporting functions built from explicitly ABI-safe types:

- Fixed-width integers and floats
- Explicitly represented booleans
- Raw pointers
- Function pointers
- Opaque handles
- C-layout structs
- Pointer-and-length records

Ordinary Sugu strings, arrays, traits, closures, structural parameter objects, and errors do not cross the C boundary without an explicit representation.

C++, Rust, and other native languages should normally interoperate through C-compatible shims rather than unstable language-specific ABIs.

## Typed JavaScript and Lua Modules

Foreign modules may expose typed Sugu contracts.

Conceptually:

```sugu
extern "js" module npm::"sharp" as sharp {
    fn resize(args: {
        image: Bytes
        width: Int
        height: Int
    }) -> Promise<Bytes>
}
```

```sugu
extern "lua" module "./plugin.lua" as plugin {
    fn update(args: {
        world: &mut World
        delta: Float
    })
}
```

The exact declaration syntax remains undecided.

Once declared, calls use normal Sugu namespace and argument syntax:

```sugu
sharp#resize(
    image: image,
    width: 800,
    height: 600,
)

plugin#update(
    world: &mut world,
    delta: delta,
)
```

## Structural Argument Mapping

Sugu's conceptual single-argument model maps naturally to JavaScript objects and Lua tables:

```sugu
compiler#build(
    path: path,
    optimize: true,
)
```

```js
compiler.build({
  path,
  optimize: true,
});
```

```lua
compiler.build {
    path = path,
    optimize = true,
}
```

A JavaScript object or Lua table may satisfy a declared Sugu parameter shape when it contains compatible required fields. Extra fields are ignored by the structural projection.

Dynamic values entering typed Sugu code require validation or a trusted binding contract.

## Crossing Values

Interop distinguishes three categories of values.

### Portable Values

Values copied or converted between runtimes:

- Booleans
- Integers and floats
- Strings
- Byte buffers
- Arrays
- Plain records
- Options and results

### Borrowed Views

Storage shared temporarily without copying:

- Byte buffers
- Strings
- Numeric arrays
- Read-only records

A borrowed view normally expires when the foreign call returns unless a wider lifetime is explicit.

### Foreign Handles

Objects that retain their original runtime identity:

```sugu
JsValue
LuaValue
```

A `JsValue` is owned by the JavaScript garbage collector. A `LuaValue` may be represented by a rooted Lua registry reference. Sugu regions own the foreign roots or handles, not the underlying objects directly.

Destroying the Sugu region releases those roots and lets the foreign runtime reclaim the object according to its own rules.

## Callbacks

Plain foreign function pointers are the simplest callback form. Closures additionally contain captured environments and require explicit lifetime management.

A callback retained by foreign code must keep its Sugu code and captured environment alive. Unloading a plugin or destroying its region must invalidate or unregister callbacks before releasing their storage.

JavaScript's hidden `this` receiver and Lua's colon-call receiver become explicit in Sugu bindings rather than introducing hidden receiver semantics into Sugu itself.

## Errors

Foreign exceptions, rejected promises, Lua errors, and C status codes must be translated at the boundary. No native exception or panic may unwind through an incompatible ABI.

Bindings must define how failures become Sugu errors and how Sugu failures are reported when foreign code calls Sugu.

## JavaScript and npm

Node.js should be a first-class Sugu host for maximum npm compatibility:

```text
Node.js
    ├── Resolves and loads npm packages
    ├── Hosts the Sugu VM or generated JavaScript
    ├── Registers JavaScript modules with Sugu
    └── Calls exported Sugu functions
```

Sugu delegates npm package installation, lockfiles, export-condition resolution, and lifecycle behavior to established JavaScript tooling.

TypeScript declaration files may generate initial Sugu contracts. Complex TypeScript types require binding overrides or dynamic `JsValue` access.

Sugu modules should also be publishable as npm packages containing JavaScript or native/WASM glue, TypeScript declarations, and source maps.

## Lua

Lua interop should use the Lua C API and support both directions:

- Sugu applications embed Lua for plugins or scripting.
- Lua applications load Sugu modules.
- Sugu and Lua functions call each other through typed contracts.

Lua tables map naturally to structural parameter records. Metatables, coroutines, multiple return values, and `nil` require explicit binding rules.

## Plugin Model

A Sugu application may host plugins implemented in multiple languages:

```text
Sugu application
    ├── Sugu bytecode plugins
    ├── JavaScript plugins
    └── Lua plugins
```

Each plugin should receive an explicit capability-oriented host API and own a region or runtime context. Unloading a plugin should:

1. Prevent new calls into it.
2. Unregister its callbacks and quiesce calls already in progress. Code, captured environments, foreign context, and every root a finalizer may use stay alive.
3. Run Sugu resource finalizers, each while its dependencies are still alive.
4. Release foreign-runtime roots.
5. Reset the plugin region.
6. Destroy or recycle its foreign runtime context.

When active calls cannot be quiesced, or a finalizer's dependencies cannot be shown alive, the unload is refused. Preventing new calls does not establish quiescence, and reverse registration order alone does not prove a finalizer's dependencies are alive. The [compiler audit](compiler-audit.md#3-deterministic-cleanup-must-survive-transfer-failure-and-suspension) lists the cases.

Untrusted Node.js code is not sandboxed merely because it is loaded as a plugin. Untrusted plugins require process isolation, explicit capabilities, resource limits, and controlled filesystem, network, and environment access.

## Stable Embedding API

Runtime scripting and plugins are core requirements. The initial embedding
surface uses the typed-IR interpreter and precedes self-hosting. It must load and
check source at runtime without an external C compiler, and return script errors
and panics to the host without terminating it. A bytecode VM or JIT may later
implement the same operations with the same semantics.

The runtime should expose a stable C embedding API, after its lifecycle is
validated, that allows a host to:

- Create and destroy a runtime context
- Load and check source; load bytecode when a bytecode backend exists
- Register host functions
- Call Sugu exports
- Exchange explicitly represented values
- Create and destroy plugin regions
- Collect diagnostics
- Unload modules safely

Language-specific host bindings should be built over this stable embedding surface where practical.

## ABI Separation

Sugu distinguishes:

1. The stable external C ABI
2. The initially unstable Sugu native ABI
3. The versioned bytecode and VM ABI
4. The typed JavaScript and Lua host contracts

The native Sugu ABI should not be frozen until parameter lowering, result regions, errors, finalization, and async behavior are stable.
