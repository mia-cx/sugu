# Embedding Sugu

> **Status:** prototype on the `0.1.0-alpha.1` language. The API may
> change in any release. It runs trusted host code with untrusted-script
> limits on fuel, stack use and heap storage. It is not a sandbox.

The `sugu` crate in `host/` is a library as well as the CLI. A Rust
application compiles Sugu source in memory, registers host functions that
scripts may call, and calls script functions by name. The interpreter runs them,
or [machine code](#machine-code) if the application asks for it. No C compiler is
involved. The language is the one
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
| `runtime.compile_entry(source, name)` | The same, and makes [machine code](#machine-code) for calls of that function where it can. `script.generated()` says whether it did. For scripts that you trust. |
| `runtime.call(&script, name, &args)` | Calls a script function; returns `Option<Value>` or `CallError`. |
| `runtime.call_as::<R>(&script, name, args)` | The same with Rust types, including `Vec<i32>` for `Array<Int>`. The arguments form a tuple and `R` gives the result type. `()` stands for no result. |
| `runtime.module(path, interface)` | Starts a [module of the host](#host-modules). `bind` adds a function, and `register` checks everything and adds the module. |
| `runtime.set_fuel(n)` | Sets the fuel each later call starts with. |
| `runtime.set_heap_limit(bytes)` | Sets the shared budget for arrays, maps and computed text for each later call. |
| `runtime.set_files(read)` | Offers files to later calls. `read` gets a name that follows the [rules](alpha.md#reading-a-file) and gives the text or a `FileError`. `sugu::Folder` reads in one folder on disk. |
| `runtime.set_lister(list)` | Lets later calls list folders, beside `set_files`. `list` gets `"."` or a name and gives each `Entry` with its name and kind, or a `ListError`. `Folder::list` does it for a real folder. Without it, `files#list` gives `Failed`. |
| `runtime.set_writer(write)` | Lets later calls write files. `write` gets a name that follows the same rules, the text and a `WriteMode`, and gives `Ok(())` or a `WriteError`. `Folder::write` is one for a folder on disk. |
| `runtime.set_programs(run)` | Lets later calls start programs. `run` gets a name and the arguments, and gives a `Ran` with the status and both outputs, or a `RunError`. `Programs` starts real ones, which can do everything that your app can. |
| `runtime.take_output()` | Returns and clears the text `print` has written. |
| `runtime.take_errors()` | The same for `printError`. |

`Value` is `Int(i32)`, `Float(f64)`, `Bool(bool)`, or `String(String)`, with `From`
conversions from `i32`, `f64`, `bool`, `String`, and `&str`. A function without a
return type returns `None`. Returned strings are owned by the caller.

### Libraries

`compile` accepts a library of structs and functions with no required `main`.
Scripts can use structs, arrays, maps and borrows internally. `call` passes and
receives scalar values. `call_as` also accepts [types of the host](#host-modules),
`Option`, `Result` and whole integer arrays. A call
taking a borrow, or with a type that the host can't pass or receive, fails with `CallError::Arguments` before the body runs.
`main` is an ordinary function name there. The CLI still requires
`fn main()`.

### Integer arrays

Pass a Rust `Vec<i32>` by value for an `Array<Int>` parameter of a script, or get
one back as the result. The script owns each list it receives and chooses how
many items to return. For example, it can combine two rows into one shorter row.

```rust
let script = runtime.compile("fn reverse(xs: Array<Int>) -> Array<Int> {
    Array#reverse(&mut xs)
    return move xs
}")?;
let row: Vec<i32> = runtime.call_as(&script, "reverse", (vec![1, 2, 3],))?;
assert_eq!(row, [3, 2, 1]);
```

Each direction costs one unit of fuel per item. The interpreter checks the heap
budget before it allocates its own slots for the incoming list. The Rust vectors
belong to the host and use its memory. This works only for whole arguments and
results of `call_as`. Host callbacks and values inside an `Option` or `Result`
still use the types described below.

### Machine code

`compile_entry` makes a function that works on whole rows of numbers much faster. It makes the
code while it compiles, before the first call, and never changes it later.

```rust
let script = runtime.compile_entry("fn half(row: Array<Int>) -> Array<Int> {
    for x in &mut row { x /= 2 }
    return move row
}", "half")?;
let row: Vec<i32> = runtime.call_as(&script, "half", (vec![8, 6],))?;
```

Only functions like these can get machine code:

- It takes up to four parameters, each an `Int` or an `Array<Int>`, and returns an
  `Array<Int>`. None of them is a borrow.
- Every function that it calls is in the same source, takes up to eight parameters that are
  not borrows, and works with the same rules. Calls go at most 16 functions deep, the first
  one included, with no recursion.
- They use only `Int`, `Bool` and `Array<Int>`, with arithmetic, comparisons, `if`, loops, and
  lists that they make, read, change, append to and measure. Copying a list or removing an
  item from one isn't included yet.
- They use no text, input, files or programs, and no functions or types of the host.
- The app builds the crate with its feature `direct`, which is on by default. It covers Linux
  on x86-64 and macOS on Apple silicon.
- The system allows new executable memory.

Functions that it never calls don't matter. A function with very many variables or a lot of
code can still be too large. In that and every other case, also if no function has that name,
the script compiles as usual and the interpreter runs it. Results, fuel, limits and errors
are the same both ways. The generated functions use at most 64 KiB of the calling thread's
stack, plus what the runtime's own helpers need.

`compile` never makes executable memory, also in a build that has the generator. The
[trust model](#trust-model) says when to prefer it.

### Host functions

A host function's Rust signature sets its Sugu signature. Parameters are
`i32` (Int), `f64` (Float), `bool` (Bool), or `String`, up to four of them. The closure
returns `Result<R, String>`, where `R` is one of those types or `()` for no
value. The compiler checks every script call against that signature, so a
callback only ever receives arguments of its declared types, and its result
type is fixed by Rust.

- An `f64` that is infinite or "not a number" is refused, as an argument and as the result of
  a host function. Every [`Float`](alpha.md#decimal-numbers) in a script is finite.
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
| `Arguments` | Wrong argument count, unsupported types, a string over 2,147,483,647 bytes, or an integer array over 2,147,483,647 items. | No |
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

## Host modules

A host can give scripts a module of its own, with types that only the host can look into.
A script gets a picture from the app, decides what happens to it and gives it back. The
picture never leaves Rust and is never copied.

```sugu
import host::image

/// Opens a picture and dithers it, more strongly if it is large.
fn poster(name: String) -> Result<image::Image, image::OpenError> {
    let photo = try image#open(name)
    let strength = 4
    if image#width(&photo) > 1000 {
        strength = 8
    }
    image#dither(&mut photo, strength)
    return Ok(move photo)
}
```

The host describes the module in the text that `sugu interface` prints. People
and agents who write scripts read the same file.

```sugu
/// A picture that the app keeps.
move struct Image

/// Why a picture can't be opened.
enum OpenError {
    Missing
    NotAnImage
}

fn open(name: String) -> Result<Image, OpenError>
fn width(image: &Image) -> Int
/// Reduces the picture to a few colors with a regular pattern.
fn dither(image: &mut Image, strength: Int)
```

Then it says which of its Rust types have those names, and binds its functions.

```rust
impl HostType for Photo {
    const KIND: HostKind<Self> = HostKind::owned("Image", |photo| photo.pixels.capacity());
}
impl HostType for OpenError {
    const KIND: HostKind<Self> = HostKind::cases(
        "OpenError",
        &[("Missing", Self::Missing), ("NotAnImage", Self::NotAnImage)],
    );
}

runtime
    .module("host::image", include_str!("image.sg"))
    .bind("open", |name: String| Photo::open(&name))
    .bind("width", |photo: &Photo| photo.width)
    .bind("dither", |photo: &mut Photo, strength: i32| photo.dither(strength))
    .register()?;

let script = runtime.compile(source)?;
let name = "cat.png".to_string();
let photo: Result<Photo, OpenError> = runtime.call_as(&script, "poster", (name,))?;
```

[`examples/photo`](../examples/photo) runs this kind of script with the Ditherette engine.

```sh
cd examples/photo
cargo run --release -- photo.jpg poster.png
```

### A plugin that changes the pixels

The same binary can load a [Bayer plugin](../examples/photo/bayer.sg) from disk.
From `examples/photo`, run the following command. Edit the plugin and run it
again to try a different pattern. The host needs no rebuild.

```sh
target/release/photo photo.jpg bayer.png --plugin bayer.sg 700
```

The host opens the photo at its original size. It calls
`apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int>` once per row.
Each pixel takes four integers in red, green, blue and alpha order. The first
row has `y = 0`. Strength runs from 0 to 1000. At zero, Bayer leaves the pixels
alone. Rust still matches them to the same 16 colours and writes the PNG.

The app runs a plugin as machine code where it can. `--interpret` at the end of the command
uses the interpreter, which gives the same picture.

The plugin has no host modules or services. Each row gets fuel for its width and
the default heap limit. This colour operation expects a row of the same width, with
every channel in 0 to 255. If the plugin fails or gives an invalid row, the
host discards the draft before opening the output file.

A second plugin makes the picture [half its size](../examples/photo/half.sg) first. It shows that
a plugin may return a row of another length.

```sh
target/release/photo photo.jpg small.png --half half.sg --plugin bayer.sg 700
```

The host calls `shrink(top: Array<Int>, bottom: Array<Int>) -> Array<Int>` once for every two
rows. The first result decides the new width, and all others must agree. An odd height gives
the last row twice. Each colour counts by its alpha, so a hidden colour never shows at a soft
edge. For even sides, the plugin gives the same bytes as Ditherette's `coverage` resize. Only
where a transparent picture has an average exactly between two bytes, it can be one higher. The engine in `poster.sg` uses the older one, which averages colour
and alpha apart.

Run `cargo test --release` in the same folder to compare all 524,288 bytes
of eight Bayer results with Ditherette before palette matching. The [row
benchmark](research/bayer-rows.md) separates the cost of passing pixels
from the cost of changing them.

### The interface

- The name is `host::` and one more name. A script imports it like any module, with `as` if
  it wants another name. Names that start with `host::` belong to hosts, so a package can't
  have modules in a folder called `host`.
- `move struct Image` without a body is a type that only the host can look into. It is
  allowed only in the interface of a host module. A script can't make one, read a field,
  print it or compare it.
- Everything else follows the rules for a [struct that can only be moved](alpha.md#move-only-structs). A
  script can lend it, move it, replace it and keep it in its own structs, lists, maps,
  options and results. It can't copy it.
- Functions can take and give `Int`, `Float`, `Bool`, `String`, these types, and enums whose cases
  carry nothing. They can take the types that belong to the host as `&T`, `&mut T` or a
  whole value, and everything else only as a whole value. They can give
  an `Option` or a `Result` of what they can give. `Result<(), E>` is `Result<Nothing, E>`. They have at most four parameters.
- Names, order and documentation of the parameters come from the interface. Calls may name
  them, as in `image#dither(&mut photo, strength: 4)`.
- A Rust type has one name in one module. A type from another crate needs a small struct
  around it. The cases of an enum stand in the order of the interface.
- `register` compares every name and type with what was bound. It fails with a message that
  names the function if something is missing, unknown or different. So a mistake shows when
  the app starts, not when a script runs.

### Who owns what

- A value that a function gives belongs to the script. Rust drops it when its last owner in
  the script goes away: at the end of a block, when it is replaced, or when the call ends
  with a panic, a host error or without fuel. It is dropped exactly once.
- `&T` and `&mut T` are borrowed for one call. The checker makes sure that nothing else uses
  the value during `&mut`, so the host's function can work on it in place.
- A value that moves into a function, or back out of `call_as`, belongs to the host again.
- Nothing stays behind in the runtime after a call.

### What it costs

- The function given to `HostKind::owned` says how many bytes a value stands for. They count toward the
  [memory limit](#execution-limits) while the script has it. When a value
  moves back to the host or is dropped, its bytes no longer count.
- After a call with `&mut` parameters, the runtime asks for their new sizes, also when the
  call gave an `Err` that the script can handle. It compares the sum with the limit once,
  before the script goes on. So two pictures can swap their pixels near the limit.
- The host has already used the memory when the runtime learns about it. If that is over the
  limit, the script ends with `out of memory` at that call, and everything it had is
  dropped. The limit stops a script that collects pictures, not one huge picture. A host
  that opens files should refuse those itself.
- A call costs fuel like any [host function](#host-functions). The work inside doesn't.

### Failures

- `Err` with an enum from `HostKind::cases` is an ordinary result. The script can
  handle it with `match` or pass it on with `try`.
- `Err(sugu::Stop(message))` ends the script with `CallError::Host`, as `Err(String)` does
  for `Runtime::register`. It is for what a script can't do anything about.
- A function that needs both gives `Result<Result<Photo, OpenError>, sugu::Stop>`. The
  script only sees the inner result, `Result<Image, OpenError>`.
- A panic in the host's function goes through to whoever called the script. The values that
  the script had are dropped on the way.

`Runtime::register` stays as it is, for single functions without a module.
Native programs can't use host modules.

## Trust model

Host callbacks are trusted code. They run synchronously on the calling thread,
fuel cannot interrupt them, and they may block, loop, or panic. A callback
panic unwinds out of `Runtime::call`; the runtime holds no partial state, so
a host that catches the panic can keep using it. Callbacks cannot call back
into the runtime, since `call` holds it mutably.

Scripts can affect the world only through registered host functions, the output
buffers, the reader given to `set_input` and the functions given to `set_files`, `set_writer` and `set_programs`. All are
trusted like a callback: they run on the calling thread and may block, and fuel doesn't count the wait. A read that fails
costs hardly any fuel either, even if the reader went through a large file first. A failure to
read is a `Panic` with `cannot read input`. The runtime does not limit total process memory or wall-clock time and gives no
process isolation, so do not treat it as a security boundary.

Prefer `compile` for scripts of people you don't know. A mistake in the interpreter gives a wrong
result or ends the script. `compile_entry` runs machine code inside your app, where a mistake
in its generator could damage the app's memory. The checks and limits are the same for both.

`Runtime` and `Script` are not `Send`: callbacks may capture `Rc` state, and
scripts share string literals through `Rc`. Create and use them on one
thread.

## Not included

Imports from other files, script-defined structs or arrays other than `Array<Int>`
as arguments or results, host functions with more than four parameters,
reentrant callbacks, async or suspended execution, hot reloading, machine code that is
made or improved while a script runs, and total process memory or wall-clock time budgets.
