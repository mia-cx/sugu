# Embedding Sugu

For a web page or Node, see [JavaScript](#javascript).

The [`sugu` crate](../host) lets Rust apps compile [Sugu](alpha.md) in memory,
register host functions and call script functions by name. It interprets by
default and can generate [machine code](#machine-code) for trusted functions.
Neither path needs a C compiler.

The API is a prototype for `0.1.0-alpha.1` and may change. The runtime limits
work and memory, but provides [no sandbox](#trust-model).

```rust
use sugu::{CallError, Runtime, Value};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new();
    runtime.register("double", |n: i32| -> Result<i32, String> {
        n.checked_mul(2).ok_or_else(|| "too large".into())
    })?;

    let script = runtime.compile("fn quadruple(n: Int) -> Int { return double(double(n)) }")?;
    assert_eq!(runtime.call(&script, "quadruple", &[5.into()])?, Some(Value::Int(20)));

    let large = runtime.call(&script, "quadruple", &[i32::MAX.into()]);
    assert!(matches!(large, Err(CallError::Host { message, .. }) if message == "too large"));
    Ok(())
}
```

Run `cargo run --example embed` from the repository root to see a
[wallet](../host/examples/embed.rs) handle a failed withdrawal, a panic
and fuel exhaustion, then accept another payment.

## JavaScript

Run `node examples/counter/build.mjs` from the repository root and open
`target/counter.html` in a browser. Each click calls Sugu to add one. Sugu then
calls the page to show the new number. The page works offline.

For a live Bayer preview, run `node examples/strength/build.mjs` and open
`target/strength.html`. Drag the slider or choose **Open image** to try your own
picture. The page fits it within 480 × 320 pixels and keeps it on your device.

[Sugu](../examples/strength/app/main.sg) describes the controls. The
[page](../examples/strength/dom.mjs) keeps each element by key so a drag continues
across updates. Once per frame at most, the page sends rows of the original
pixels to the photo app's [Bayer plugin](../examples/photo/bayer.sg).
The [preview](../examples/strength/palette.sg) picks the nearest of the photo
app's 16 colours by squared distance in sRGB. The photo app uses Ditherette's
engine for that step, so the colours can differ.

The build puts the plugin and its [entry point](../examples/strength/preview.sg)
in one package. Run `sugu test --lib target/strength-preview` to test it.

To get just the module that the [counter](../examples/counter/index.html) imports,
run this from `examples/counter` with `sugu` on your path.

```sh
sugu emit js --lib --host view=view.sg app > counter.mjs
```

The [package](../examples/counter/app/main.sg) exports two functions. It imports
`host::view` under the name `page`. The [interface](../examples/counter/view.sg) says
`fn show(text: String)`, so the compiler knows what the call to `page#show` takes.

```js
import { create } from "./counter.mjs";

const counter = create({ view: { show(text) { console.log(text); } } });
const count = counter.update(0, 1);
counter.view(count); // prints 1
```

- Check and test the package with the same options, as in
  `sugu test --lib --host view=view.sg app`. A test has no page. It fails at a call into
  one, with the name of the function and the place of the call.
- `--lib` takes a package directory. Only the `export fn` declarations in `main.sg`
  are available to JavaScript. A function named `main` is optional and ordinary.
  Importing the module runs no Sugu code and leaves the process exit status alone.
- Give one `--host NAME=FILE` per [host module](#host-modules). The file uses
  the same interface syntax as Rust. `create` checks and binds the functions
  reachable from the exports once per instance. A method keeps its receiver,
  so `create({ view: new View() })` works too. With no host, use `create()`.
- In either direction, pass exactly the declared arguments by value. `Int` takes a
  whole number from −2,147,483,648 to 2,147,483,647, `Float` a finite number,
  `Bool` a boolean and `String` a string without unpaired surrogates. Both zeros
  become positive zero. `Array<Int>` takes an array or a typed array of whole
  numbers, such as `Uint8ClampedArray` for pixels, and gives an ordinary array.
  Whoever receives one gets a copy of their own. The compiler refuses other types
  and borrows at the declaration.
- A Sugu function without a result returns `undefined`. If a host function declares
  no result, Sugu ignores whatever it returns. Sugu never waits for a promise.
- Calls are synchronous. A callback can call another instance. Calling back into
  the same one throws. A missing function, a wrong argument or a wrong result
  throws a `TypeError`. A Sugu panic throws an error with its source location.
  A callback's exception reaches the caller unchanged. The next call can run
  even after a failure.

## API

| Item | Purpose |
| --- | --- |
| `Runtime::new()` | A runtime with no host functions, no input and the default fuel. |
| `runtime.set_input(reader)` | Offers input to later calls, which go on where the last one stopped reading. |
| `runtime.register(name, f)` | Lets scripts compiled afterwards call `f` as `name`. |
| `runtime.compile(source)` | Checks source into a `Script`, or returns `CompileError`. |
| `runtime.compile_entry(source, name)` | Requests [machine code](#machine-code) for calls of that function and for [jobs](#a-background-job) it submits. For scripts that you trust. |
| `runtime.call(&script, name, &args)` | Calls a script function and returns `Option<Value>` or `CallError`. |
| `runtime.call_as::<R>(&script, name, args)` | The same with Rust types, including `Vec<i32>` for `Array<Int>`. Pass up to four arguments as a tuple. `R` gives the result type. `()` stands for no result. |
| `runtime.submit(&script, name, args)` | Calls a function that can queue one [background job](#a-background-job). |
| `runtime.module(path, interface)` | Starts a [module of the host](#host-modules). `bind` adds a function, and `register` checks everything and adds the module. |
| `runtime.set_fuel(n)` | Sets the fuel each later call starts with. |
| `runtime.set_stop(Some(flag))` | Lets the host [cancel a running call](#cancelling-a-call). Pass `None` to remove the flag. |
| `runtime.set_heap_limit(bytes)` | Sets the budget for collections, computed text and host-owned values per call. |
| `runtime.set_files(read)` | Offers files to later calls. `read` gets a name that follows the [rules](alpha.md#reading-a-file) and gives the text or a `FileError`. `sugu::Folder` reads in one folder on disk. |
| `runtime.set_lister(list)` | Adds folder listings to `set_files` for `files#list` and `files#walk`. `list` gets `"."` or a name and gives each `Entry` with its name and kind, or a `ListError`. `Folder::list` does it for a real folder. Without it, `files#list` gives `Failed`. |
| `runtime.set_writer(write)` | Lets later calls write files. `write` gets a name that follows the same rules, the text and a `WriteMode`, and gives `Ok(())` or a `WriteError`. `Folder::write` is one for a folder on disk. |
| `runtime.set_programs(run)` | Lets later calls start programs. `run` gets a name and the arguments, and gives a `Ran` with the status and both outputs, or a `RunError`. `Programs` starts real ones, which can do everything that your app can. |
| `runtime.take_output()` | Returns and clears the text `print` has written. |
| `runtime.take_errors()` | The same for `printError`. |

`Value` is `Int(i32)`, `Float(f64)`, `Bool(bool)`, or `String(String)`, with `From`
conversions from `i32`, `f64`, `bool`, `String`, and `&str`. A function without a
return type returns `None`. Returned strings are owned by the caller.

### Libraries

`compile` checks a single file. It can import standard and [host modules](#host-modules).
No entry point is required. A function named `main` works like any other.

`call` takes and returns scalars. `call_as` also accepts host types, `Option`,
`Result` and whole integer arrays. Both pass arguments by value. A borrowed
parameter or an unsupported type gives `CallError::Arguments` before the body runs.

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
results of `call_as`, inputs to `submit` and results of `finish`. Host callbacks and values inside an `Option` or `Result`
still use the types described below.

### Cancelling a call

Give each job its own flag. Keep a copy with the button or thread that can stop it.
Only the flag needs to cross threads.

```rust
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

let stop = Arc::new(AtomicBool::new(false));
runtime.set_stop(Some(stop.clone()));
let script = runtime.compile("fn work() { while true {} }")?;

// The host can also do this while work is running.
stop.store(true, Ordering::Relaxed);
let result = runtime.call(&script, "work", &[]);
assert!(matches!(result, Err(sugu::CallError::Cancelled)));
runtime.set_stop(None);
```

The runtime reads the flag before starting, on entry to each function, at the
start of each loop iteration and before and after calling the host. A callback,
a blocking read or a single built-in operation such as sorting a large array
must finish before execution can stop. The script cannot
catch cancellation. Its values are released, but earlier changes to the outside
world remain. The runtime never clears the flag. A result already returned
stands, and the host decides whether to publish it.

### A background job

A plugin can ask its Rust host to run a calculation on another thread. This
keeps the host free to handle a button or a newer edit. For a short calculation
in [machine code](#machine-code), calling it directly can be much faster.

```sugu
import std::jobs

fn preview(row: Array<Int>) needs {Jobs} {
    jobs#start(run: halve, with: move row, then: ready)
}

fn halve(row: Array<Int>) -> Array<Int> {
    for n in &mut row { n /= 2 }
    return move row
}

fn ready(row: Array<Int>) -> Array<Int> {
    return move row
}
```

Only `Runtime::submit` offers `Jobs`. It takes the same arguments as `call_as`
and calls a function that returns nothing. If the function skips `jobs#start`,
the host gets `None`. A second start fails the submission. A failed submission
discards any queued input. Nothing runs in the background until the host
calls `start`.

```rust
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use sugu::{CallError, Runtime};

fn preview(runtime: &mut Runtime, script: &sugu::Script) -> Result<(), CallError> {
    let stop = Arc::new(AtomicBool::new(false));
    runtime.set_stop(Some(stop.clone()));
    let queued = runtime.submit(script, "preview", (vec![8, 6],));
    runtime.set_stop(None); // The job keeps its own copy.
    let Some(job) = queued? else {
        return Ok(());
    };
    let running = job.start()?;
    // A window can keep this handle and check is_finished() between events.
    // On a newer edit, call running.stop() or set the same flag directly.
    let done = match running.join() {
        Ok(done) => done,
        Err(CallError::Cancelled) => return Ok(()),
        Err(error) => return Err(error),
    };
    let draft: Vec<i32> = done.finish(runtime)?;
    // Claim this edit once. A stop that came first keeps the old picture.
    if stop.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        assert_eq!(draft, [4, 3]); // Put the draft in place here.
    }
    Ok(())
}
```

- **Worker.** Name two functions in the script. Each takes one value. The
  input and the result of `run` can each be an `Int` or an `Array<Int>`.
  The worker can compute, including through helpers. It can't print, call
  Rust, use services or start another job. The compiler checks this before
  submission.
- **Owner.** `join` waits for `run`. Drop a stale result or call `finish` once
  to run `then` on the original runtime. It can return a draft or ask Rust to
  change one. Its services count towards the submitter's `needs`. It can't
  start another job. Only the host knows whether the document is still
  current. Check that and publish in one step.
- **Cancellation.** Dropping a running job stops and joins it. The handles
  borrow the script, so join or drop them before replacing it. The whole job
  uses the flag in effect at submission, even if the runtime has since
  switched flags. Without one it makes its own. Give each new submission a
  fresh flag. A stop can also give `Cancelled` at submission, start or finish.
- **Limits.** Submission, worker and completion spend one fuel budget.
  Each transfer costs one unit per element going out and one coming in.
  The same heap limit applies throughout. A queued array still counts, and
  the runtime needs room for both versions while it packs an array for
  transfer. The host pays for the thread and for compiling the script again
  there with the same declarations, without the host callbacks.

**For trusted scripts**, use `runtime.compile_entry(source, "preview")`.
Name the function you pass to `submit`. The worker then tries to generate
[machine code](#machine-code) for the calculation it receives, here `halve`.
A calculation that returns an `Int` or otherwise falls outside the generator's
limits runs in the interpreter. So do jobs submitted through other functions
and all jobs in scripts compiled with `compile`.

After `join`, `done.generated()` tells you whether this calculation ran as
machine code. `script.generated()` describes only `preview` and returns
`false` here. Submission and completion both use the interpreter. A generated
worker always checks for cancellation, even if the script was compiled
before the host set a flag.

**When a job costs more.** These are whole calls in milliseconds on Linux
amd64, medians of 20 warm runs in a release build. The second example
averages each block of four pixels in a 1,000 × 1,000 grayscale image.

| Work | Interpreted job | Generated job | Interpreted `call_as` | Generated `call_as` |
| --- | ---: | ---: | ---: | ---: |
| Halve a million integers | 165 | 15.8 | 157 | 6.3 |
| Shrink the image to 500 × 500 | 116 | 9.9 | 111 | 4.0 |

For the generated jobs, the original thread spent about 4.4 ms submitting
each job. Finishing took 4.6 ms for halving and 0.9 ms for shrinking.
In a separate run, compiling on the worker took about 0.1 ms. The two
transfers together, including releasing the old arrays, took 5.15 ms for
halving and 3.75 ms for shrinking.

### Machine code

For a trusted script, `compile_entry` can generate machine code once, before the
first call. Check `script.generated()` to see whether it did.

```rust
let script = runtime.compile_entry("fn half(row: Array<Int>) -> Array<Int> {
    for x in &mut row { x /= 2 }
    return move row
}", "half")?;
let row: Vec<i32> = runtime.call_as(&script, "half", (vec![8, 6],))?;
assert_eq!(row, [4, 3]);
```

For cancellable machine code in `call_as`, give the runtime a flag **before** `compile_entry`.
Each call uses the current flag, so you can change jobs without recompiling.
If you compiled without a flag, calls with one use the slower interpreter.
Calls without one still use the original machine code.

Compiling without a flag leaves out the checks. On Linux amd64, adding them
took about 1–2% more time to halve image rows 1,000 pixels wide and about 40%
more for an empty `for` loop with two million iterations. The Bayer dither
changed by about 1% either way. Two counting loops ran faster with the checks.
These are whole-call times, including any effect of where the instructions
land in memory.

Machine code requires the default `direct` feature, Linux x86-64 or macOS on
Apple silicon, and permission to allocate executable memory.

- The entry takes up to four `Int` or `Array<Int>` arguments by value and returns
  an `Array<Int>`.
- It can call functions in the same file with up to eight parameters by value.
  Calls go at most 16 functions deep, including the entry. Recursion is excluded.
- The code can use `Int`, `Bool` and `Array<Int>`, arithmetic, comparisons, `if`
  and loops. It can create, read, change, append to and measure arrays. Copying
  an array, removing an element, using services or calling the host requires
  the interpreter.

Only the entry and the functions it calls need to qualify. If the entry is
missing, too large or otherwise ineligible, valid source still compiles.
The interpreter handles calls with the same results, fuel, limits and Sugu errors.
Calling a missing function gives `UnknownFunction`.

Generated functions use at most 64 KiB of the calling thread's stack, plus
what the runtime helpers need. `compile` never requests executable memory.

- A Rust panic inside a runtime helper called by generated code aborts the process,
  while a Sugu panic returns `CallError::Panic`.
- On Apple silicon, generating code leaves JIT write protection enabled on the
  calling thread, and an app with its own JIT must keep it enabled while running
  Sugu machine code.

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
  have no names. Diagnostics call them `#1`, `#2`, and so on.
- `register` rejects names that are not identifiers or are keywords or
  reserved words (`RegisterError::InvalidName`). A [built-in name](alpha.md#declarations-and-names)
  or an already registered name gives `RegisterError::Taken`.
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
| `Arguments` | Wrong count or type, nonfinite number, oversized string or integer array. | No |
| `ForeignScript` | Another runtime compiled the script. | No |
| `MissingService` | The host hasn't supplied a [required service](alpha.md#what-a-function-needs) for input, reading, writing, starting programs or [jobs](#a-background-job). | No |
| `Panic { message, span, module }` | A [Sugu panic](alpha.md#runtime-behavior). `module` is empty for the script itself. | Yes |
| `OutOfFuel` | The call used up its fuel. | Yes |
| `Cancelled` | The host asked the call to stop. | Only if the flag was still clear at the start |
| `Host { function, message, span }` | A host function returned `Err`, a second job was requested or a thread could not start. | Yes |

A failed call leaves earlier effects in place, including output, input
already read and changes made by callbacks. The next call starts with fresh
fuel and an empty call stack. A rejected source leaves the runtime unchanged.

### Output

`print` appends to a buffer the runtime owns, never to the process's stdout
or stderr. `printError` has a buffer of its own. `take_output` and `take_errors`
return and clear them. The buffers grow until taken.

## Execution limits

| Limit | Default | Notes |
| --- | --- | --- |
| Fuel | 1,000,000 per call | One unit per IR statement executed and per loop iteration. Removing an element costs one extra unit for each group of up to 64 elements shifted. Copying an array costs one extra unit per element and per field, including nested fields. Copying a struct, enum, result or option of more than 8 values costs one extra unit per 8 further values, where a nested struct is one value plus its fields. So does a constructor, call or `print` with more than 8 of them. A `match` costs one extra unit for each arm skipped before the chosen one. Finding a key in a map costs one extra unit per key compared, and one more per started 64 bytes if both are texts of the same length. Configurable. |
| Call depth | 10,000 active calls | The language's limit, counting the entry call and host calls. Not configurable. |
| Call memory | 64 MiB | What the variables of all active calls take together. Not configurable. |
| Heap storage | 64 MiB per call | Live array and map capacity, computed text and [host values](#what-it-costs). Configurable. |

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
host discards the picture.

Add `--watch` at the end, and the picture follows each time you save a plugin. When the app
sees a newer save, it cancels the run before it. A picture that was already being put in
place comes first, and the newer one follows. If the plugin has a mistake, the app shows it
and your last good picture stays. The photo itself is read once, at the start.

The app looks at the files every 50 ms and starts once their text is the same twice in a row.
An editor that takes longer to write a file can cause a run too early, and then another one.

```sh
target/release/photo photo.jpg bayer.png --plugin bayer.sg 700 --watch
```

Press Ctrl-C to cancel, or to stop watching. The app then prints `cancelled` and exits with 130. It checks
before every row and while the engine matches colours, so a row, opening the photo and
writing the PNG still finish first. Scripts like `poster.sg` run to their end before
the app notices.

The output changes in one step, at the very end. The app writes a hidden file beside it
and renames that. So after a cancel or a failure, an earlier picture is still there, and
there's no new file if there was none. A symbolic link stays and its file gets the new
picture, with the permissions it had. A hard link keeps the earlier picture under its other
name.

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
- Functions take up to four arguments and may return a value. Both directions
  support `Int`, `Float`, `Bool`, `String`, opaque host types, enums without payloads
  and `Option` or `Result` of these. `Result<(), E>` is `Result<Nothing, E>`.
  Only opaque host types can be borrowed with `&T` or `&mut T`. Host functions
  cannot declare `needs`.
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

## Trust model

Host callbacks run synchronously on the calling thread. They may block or
panic. In a Rust build that unwinds, a callback panic unwinds through the
call and drops the script's values. With `panic = "abort"` the process ends.
Callbacks cannot reenter the same runtime because the call borrows it mutably.

Scripts can use registered functions, output buffers and the services offered
through `set_input`, `set_files`, `set_lister`, `set_writer` and `set_programs`.
Fuel doesn't count time spent in host code. The runtime provides no process
isolation or limit on total process memory or elapsed time.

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
