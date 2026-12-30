# Embedding Sugu

> **Status:** prototype on the `0.1.0-alpha.1` language. The API may
> change in any release. It runs trusted host code with untrusted-script
> limits on fuel, stack use and heap storage. It is not a sandbox.

The `sugu` crate in `host/` is a library as well as the CLI. A Rust
application compiles Sugu source in memory, registers host functions that
scripts may call, and calls script functions by name. Execution uses the
interpreter, so no C compiler is involved. The language is the one
[the alpha contract](alpha.md) describes.

```rust
use sugu::{CallError, Runtime, Value};

let mut runtime = Runtime::new();
runtime.register("double", |n: i32| -> Result<i32, String> {
    n.checked_mul(2).ok_or_else(|| "too large".into())
})?;

let script = runtime.compile("fn quadruple(n: Int) -> Int {\n return double(double(n))\n}")?;
assert_eq!(runtime.call(&script, "quadruple", &[5.into()])?, Some(Value::Int(20)));

match runtime.call(&script, "quadruple", &[i32::MAX.into()]) {
    Err(CallError::Host { function, message, span }) => { /* "double", "too large", 2:16 */ }
    other => { /* ... */ }
}
```

`host/examples/embed.rs` is a complete program with a stateful wallet
capability, a host error, an arithmetic panic, fuel exhaustion, and a
successful call afterwards. Run it from `host/` with
`cargo run --example embed`.

## API

| Item | Purpose |
| --- | --- |
| `Runtime::new()` | A runtime with no host functions, no input and the default fuel. |
| `runtime.set_input(reader)` | Offers input to later calls, which go on where the last one stopped reading. |
| `runtime.register(name, f)` | Lets scripts compiled afterwards call `f` as `name`. |
| `runtime.compile(source)` | Checks source into a `Script`, or returns `CompileError`. |
| `runtime.call(&script, name, &args)` | Calls a script function; returns `Option<Value>` or `CallError`. |
| `runtime.set_fuel(n)` | Sets the fuel each later call starts with. |
| `runtime.set_heap_limit(bytes)` | Sets the shared budget for arrays, maps and computed text for each later call. |
| `runtime.set_files(read)` | Offers files to later calls. `read` gets a name that follows the [rules](alpha.md#reading-a-file) and gives the text or a `FileError`. `sugu::Folder` reads in one folder on disk. |
| `runtime.take_output()` | Returns and clears the text `print` has written. |
| `runtime.take_errors()` | The same for `printError`. |

`Value` is `Int(i32)`, `Bool(bool)`, or `String(String)`, with `From`
conversions from `i32`, `bool`, `String`, and `&str`. A function without a
return type returns `None`. Returned strings are owned by the caller.

### Libraries

`compile` accepts a library of structs and functions with no required `main`.
Scripts can use structs, arrays, maps and borrows internally. The host can only pass and
receive scalar values. A direct call taking a borrow or returning a non-scalar value
fails with `CallError::Arguments` before the body runs.
`main` is an ordinary function name there. The CLI still requires
`fn main()`.

### Host functions

A host function's Rust signature sets its Sugu signature. Parameters are
`i32` (Int), `bool` (Bool), or `String`, up to four of them. The closure
returns `Result<R, String>`, where `R` is one of those types or `()` for no
value. The compiler checks every script call against that signature, so a
callback only ever receives arguments of its declared types, and its result
type is fixed by Rust.

- Scripts call host functions by bare name, positionally. Host parameters
  have no names; diagnostics call them `#1`, `#2`, and so on.
- `register` rejects names that are not identifiers or are keywords or
  reserved words (`RegisterError::InvalidName`), and `print`, `printError`, `replace`, `expect` or an already
  registered name (`RegisterError::Taken`).
- A script that defines a function with a host function's name does not
  compile.
- Registrations are permanent and append-only. A script's host calls are
  bound when it compiles, and it runs only on the runtime that compiled it
  (`CallError::ForeignScript` otherwise). A function registered later is
  visible only to scripts compiled later.
- An `Err(message)` from a callback stops the script with
  `CallError::Host { function, message, span }`, where `span` is the call site.

### Errors

`CompileError::Source` holds the diagnostics the CLI would print, each with a
[`code`](errors.md), a `span` (1-based line and column), a `message`, and a `fix`
when there is one certain edit. `CompileError::Internal` reports a compiler bug.

`CallError` variants:

| Variant | Meaning | Did anything run? |
| --- | --- | --- |
| `UnknownFunction` | The script has no function by that name. | No |
| `Arguments` | Wrong argument count or types, a string over 2,147,483,647 bytes, or a non-scalar result. | No |
| `ForeignScript` | Another runtime compiled the script. | No |
| `MissingService` | The function [needs input or files](alpha.md#what-a-function-needs), itself or through what it calls, and the host set none. | No |
| `Panic { message, span, module }` | `integer overflow`, `division by zero`, `index out of range`, `slice out of range`, `slice splits a character`, `call depth limit exceeded`, `out of memory`, `out of stack space` or `cannot read input`. | Yes |
| `OutOfFuel` | The call used up its fuel. | Yes |
| `Host { function, message, span }` | A host function returned `Err`. | Yes |

Errors are values: nothing is printed and the process does not exit. A
failed call's effects stay: host callbacks it already made and output it
already printed are not rolled back. The runtime keeps no other state
between calls, so the next call starts with fresh fuel and an empty call
stack. A rejected source leaves the runtime unchanged.

### Output

`print` appends to a buffer the runtime owns, never to the process's stdout
or stderr. `printError` has a buffer of its own. `take_output` and `take_errors`
return and clear them. The buffers grow until taken;
fuel bounds how many lines one call can print.

## Execution limits

| Limit | Default | Notes |
| --- | --- | --- |
| Fuel | 1,000,000 per call | One unit per IR statement executed and per loop iteration. Removing an element costs one extra unit for each group of up to 64 elements shifted. Copying an array costs one extra unit per element and per field, including nested fields. Copying a struct, enum, result or option of more than 8 values costs one extra unit per 8 further values, where a nested struct is one value plus its fields. So does a constructor, call or `print` with more than 8 of them. A `match` costs one extra unit for each arm skipped before the chosen one. Finding a key in a map costs one extra unit per key compared, and one more per started 64 bytes if both are texts of the same length. Configurable. |
| Call depth | 10,000 active calls | The language's limit, counting the entry call and host calls. Not configurable. |
| Call memory | 64 MB | What the variables of all active calls take together. Not configurable. |
| Heap storage | 64 MiB per call | Capacity of all live arrays and maps, and bytes of computed text. Configurable. |

- **Fuel** is deterministic: the same script, arguments, and host results use
  the same fuel and fail at the same point, including loops whose conditions
  call host functions. The unit depends on the compiler's IR, so counts may
  change between releases. Fuel is not a time limit: it does not run while a
  host callback runs. `set_fuel(0)` fails any call that executes a statement;
  `set_fuel(u64::MAX)` is effectively unlimited, so an infinite loop runs
  until it exhausts that budget or execution is terminated externally.
- **Text** costs one extra unit of fuel per started 64 bytes when created,
  printed, passed to a host function or returned to Rust. Comparing strings
  of equal length costs the same for one string. Joining a list also costs
  one unit per part, even for empty parts. Host callbacks that return a
  string over 2,147,483,647 bytes fail with `CallError::Host`.
- **Heap storage** counts each non-empty computed string, each line of input and the text of each file once
  until the last copy goes away. A line that is too long stops while it is read. It costs its UTF-8 length plus 96 bytes for the
  buffer and reference counts. Empty, literal and host-provided strings
  use no heap budget.
  Arrays and maps count capacity in interpreter bytes, including space for
  each element's fields and the map's keys and links. Removing an entry
  frees its contents and keeps the slot for reuse. Replacing a collection
  needs room for both versions until the new one is ready.
  Growth beyond the budget fails with `CallError::Panic` and `out of memory`.
  The interpreter frees the storage even if the call fails or runs out of fuel.
- **Call depth** past the limit is `CallError::Panic` with
  `call depth limit exceeded`, as in the CLI.
- **Host stack.** The interpreter keeps calls and nested blocks in heap
  vectors, so script recursion and nesting do not grow the Rust stack. The
  compiler passes and IR destruction still use the Rust stack. The
  200-level syntax limit bounds nesting, not stack usage in bytes. The
  integration suite compiles and runs a 120-block recursive function on
  a 2 MiB thread in debug and release; arbitrary small host stacks are
  unsupported.
- **Call memory** past the limit is `CallError::Panic` with `out of stack space`.
  Outside that limit are nesting inside a call, string sizes and the output
  buffer. Allocation failure behaves as it does elsewhere in Rust.

## Trust model

Host callbacks are trusted code. They run synchronously on the calling thread,
fuel cannot interrupt them, and they may block, loop, or panic. A callback
panic unwinds out of `Runtime::call`; the runtime holds no partial state, so
a host that catches the panic can keep using it. Callbacks cannot call back
into the runtime, since `call` holds it mutably.

Scripts can affect the world only through registered host functions, the output
buffers, the reader given to `set_input` and the function given to `set_files`. Both are
trusted like a callback: they run on the calling thread and may block, and fuel doesn't count the wait. A read that fails
costs hardly any fuel either, even if the reader went through a large file first. A failure to
read is a `Panic` with `cannot read input`. The runtime does not limit total process memory or wall-clock time and gives no
process isolation, so do not treat it as a security boundary.

`Runtime` and `Script` are not `Send`: callbacks may capture `Rc` state, and
scripts share string literals through `Rc`. Create and use them on one
thread.

## Not included

Imports outside the standard library, resources, typed call entry points (`call`
takes `&[Value]`), host functions with more than four parameters,
reentrant callbacks, async or suspended execution, hot reloading, a JIT, and
total process memory or wall-clock time budgets.
