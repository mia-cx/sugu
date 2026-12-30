# Sugu Design Notes: Modules

> **Status:** Draft
>
> Sugu derives its module hierarchy from the filesystem. Each source file defines one module, while explicit barrel modules control directory-level public APIs.

## One File, One Module

Every Sugu source file defines exactly one module. The filesystem determines the module hierarchy.

```text
src/
    math.sg            → math
    fs.sg              → fs
    json.sg            → json

    net/
        http.sg        → net::http
        websocket.sg   → net::websocket
```

Ordinary source files do not require a `module` declaration.

This keeps:

- Navigation obvious
- Imports predictable
- Hot module replacement granular
- Incremental compilation straightforward
- Tooling simple

## Imports

A top-level import binds a module's final path component throughout the importing file:

```sugu
import std::net::http
```

The name `http` then refers to `std::net::http`. Use `http#listen(...)` for a
callable, `http::Request` for a type, and `http::headers` for a nested namespace.
Importing a module does not import its members as bare names.

An explicit alias replaces the default local name:

```sugu
import std::net::http
import vendor::net::http as http2
```

Imports create immutable, file-local namespace bindings at compile time.
They preserve the imported module's identity and introduce no runtime variable
or initialization step. They do not re-export declarations; exports remain explicit.
Duplicate imported names are errors, and so are functions and types with the name of an
import. Parameters and variables may share it, because `http#` and `http::` always mean
the module.
Resolve a naming conflict with `as`; the compiler never silently replaces a binding.

The [alpha](alpha.md#packages) checks and runs packages with imports,
`export fn` and calls such as `http#listen(...)`. Paths written out in a
call, nested modules and barrel modules remain proposals.

## Nested Modules

A source file may optionally declare nested modules:

```sugu
module testing {
    ...
}
```

A nested module creates a nested namespace inside the source file's module. It does not define an additional top-level module.

## Barrel Modules

A directory may expose a curated public API through a dedicated `module.sg` barrel module.

```text
net/
    http.sg
    websocket.sg
    module.sg
```

Unlike an ordinary source filename, `module.sg` represents the enclosing directory's module. In this example, it defines the public surface of `net` rather than a `net::module` namespace.

```sugu
export http#request
export http::Client

export websocket#connect
```

Consumers can use the flattened public API:

```sugu
net#request(...)
net::Client

net#connect(...)
```

Without the barrel exports, consumers address the child modules directly:

```sugu
net::http#request(...)
net::http::Client

net::websocket#connect(...)
```

A barrel changes the directory module's public surface. It does not change where the exported declaration is implemented.

## Explicit Exports Only

Barrel modules support only explicit exports.

Allowed:

```sugu
export http#request
export http::Client
```

Not allowed:

```sugu
export *
```

Requiring explicit exports improves:

- Discoverability
- API stability
- Tooling
- Protection against accidental public APIs

## Guiding Philosophy

Filesystem layout should closely match module structure. Reading a project tree should immediately reveal the namespace hierarchy without requiring additional language syntax.
