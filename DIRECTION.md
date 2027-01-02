# Sugu

Sugu is a readable, statically typed, data-oriented language for applications,
with one core semantic model across interpreted, JIT, native, WebAssembly, and
JavaScript execution.
Runtime scripting and plugins are core use cases: applications must be able to
load and execute Sugu source through an embedded runtime.
It separates data from behavior and makes borrowing and caller-visible mutation
explicit. Memory is freed as soon as its owner is replaced or goes out of use,
without a tracing collector.

Agents are the primary authors and readers. Human readability and unambiguous
semantics remain requirements. Measure efficiency as tokens per correct change,
including context, diagnostics, and repairs. Character count alone is insufficient.

The language was renamed from Chasm to Sugu on 2026-12-29, with the command
`sugu` and the source extension `.sg`.

## Goals

Language:

- Token-efficient, self-evident, and easy to read for humans and agents.
- The whole language fits in one short prompt, because no model has been trained
  on it.
- Memory safe with inferred lifetimes: no lifetime annotations and no tracing
  collector.
- Function signatures show side effects, such as file or network access.
- Secure, private and safe by default, with nothing out of reach. Code that follows
  the explicit steps can do anything the machine can, up to firmware such as a BIOS.
  Those steps are visible in the source, and to whoever checks what the code touches.
- Secure in the real world, not only on paper. The language rules out common
  vulnerabilities, and the compiler, caches and package tools withstand source,
  packages and data from somebody who means harm.

Toolchain:

- A tiny compiler that checks very fast in very little memory. Compiled programs
  have a minimal memory footprint.
- Diagnostics agents can act on: stable codes, machine-readable output, and
  suggested fixes. One canonical formatter.
- The checker warns when new code resembles code already in the codebase and
  points to the existing version.
- The test library makes useless and incorrect tests hard to write.
- A module's public interface states everything a caller needs to use it.
- It is easy to check what any piece of Sugu code touches on the machine,
  including through its dependencies.

Targets and runtime:

- Native on every platform, with a small porting surface for new ones. Web
  output as HTML and JavaScript, WebAssembly, and canvas with WebGL or WebGPU.
- Compiled, interpreted, and JIT-compiled from one semantic model, checked by a
  shared conformance suite. Sandboxed platforms that forbid JIT, such as iOS,
  use the interpreter, or WebAssembly in the system web view for heavy work.
- Works for shell-style scripts: `sugu script.sg` runs a file directly, and the
  library covers what such scripts need.
- Long-running applications stay bounded in memory: replacing a document or scene
  frees the old one.
- Background work has an owner and a clear way to stop.
- Hot reload preserves running state.
- Interoperates with Rust and C, and with C++ and C# as far as is practical.

Plugins:

- Each host application chooses whether to support plugins, and in what way.
  Adding support takes very little work, as embedding Lua does.
- Plugins receive only host-granted capabilities and run under memory and CPU
  limits.
- Anyone can publish a plugin. The host's maintainer decides how to moderate.
- A host offers plugins to its users through the official Sugu registry or a
  self-hosted one.

UI:

- Built-in primitives modelled on HTML and CSS, as a base for UI frameworks and
  component libraries.
- Hardware-accelerated rendering that mixes CPU- and GPU-rendered components in
  one interface.
- Accessibility, text shaping, bidirectional text, and IME input built into the
  primitives.

### Ideas for someday

Not decided, and nothing depends on them.

- An interactive Sugu shell.
- The Sugu website written in Sugu, running on Cloudflare Workers through an adapter.

## Early prototype: Ditherette

A small Ditherette image editor tries Sugu out in its very early stages, with real
images, plugins and an interface. It is a prototype, not a goal: Sugu is built for
everything under [Goals](#goals), and a feature that only Ditherette needs doesn't
belong in the language or its library.

It is assembled from Sugu plugins, with its interface in Sugu. The existing Rust
resize filters and dither algorithms stay in Rust; one of each is rewritten in Sugu
to prove that plugins can do the work.

It starts on the web. Native is where Sugu itself is judged, first on macOS on Apple
silicon and Linux on amd64: the memory footprint and speed of compiled programs, and
of the checker, test runner and compiler themselves.

The [planning map](https://github.com/mia-cx/sugu/issues/11) tracks the open
design decisions.

## Current state

Stage 1 of the [build plan](docs/build-plan.md) is [done](docs/research/stage-1.md).
So is [stage 2](docs/research/stage-2-brontes.md), which covers [owned data](docs/research/stage-2.md).
Stage 3 is done too, without its warning about repeated functions.

- **Language.** Programs span modules. Floats are finite and print the same digits
  on every system. Structs and enums can own arrays, maps and
  text. Calls can copy, borrow or take ownership. `Result` and `Option` cover failures
  and missing values. Use `try` to return early or skip a loop iteration, `match`
  to handle every case and `if let` to use an optional value. Strings can include
  expressions such as `"total: \(n)"`. Maps keep insertion order until sorted by
  key or value. See the [alpha reference](docs/alpha.md).
- **Scripts.** A script can [filter a build log](examples/errors.sg), choose an
  exit status and [write a report](examples/keep.sg). The caller grants folders
  with `--read` and `--write`, or refuses writes with `--no-write`. Each program
  allowed with `--run` has the caller's full access.
- **Library.** Seven modules ship with the compiler. They cover input, files,
  paths, processes, math, text and [JSON](docs/alpha.md#reading-json).
  `json#decode` reads straight into a declared type.
- **Tools.** `sugu guide` prints the [guide for agents](docs/for-agents.md).
  `sugu interface` lists exports and built-in calls. The CLI checks, formats,
  runs, builds and tests programs. It gives diagnostics as JSON and shows what
  tests miss with `sugu test --faults`.
- **Execution.** The interpreter is the reference. On Linux x86-64 and macOS on
  Apple silicon, `sugu run` generates machine code in memory where it can. `sugu
  build` goes through C, and `sugu emit js` writes JavaScript for everything but
  input, files and other programs. With `--lib` a web page calls Sugu and Sugu
  calls the page, as in the [counter](examples/counter).
  [Fuzzers](fuzz/README.md) compare the first three with each other and with
  independent models. [sugu.sh](https://sugu.sh) runs the interpreter in
  WebAssembly.
- **Embedding.** [Rust apps](docs/embedding.md) can supply their own modules
  and limit a script's work and memory. Trusted functions that process integer
  arrays can run as machine code. An app can [stop a running call](docs/embedding.md#cancelling-a-call),
  also in the middle of a loop. A plugin can ask for [one background job](docs/embedding.md#a-background-job),
  and the app decides whether to use its result. The [photo app](examples/photo) uses Sugu
  plugins to halve and dither a picture, and the picture follows each save of a plugin.
  The runtime offers no sandbox.
- **Without an operating system.** A program that needs no heap
  [runs alone](examples/bare) on an emulated ARM64 board.
- **Still ahead.** Plugin isolation and distribution, an interface library,
  Windows support and a compiler written in Sugu.

## Immediate priority

Decide what comes before stage 4 of the [build plan](docs/build-plan.md), the small web version.
Stage 3 is done except for its warning about repeated functions. That one works and stays within
10 ms after an edit, but it takes 20 KB of the compiler, and only three of 396 saved programs
had such a pair. So it [waits](https://github.com/mia-cx/sugu/issues/402) until a real package
needs it or there's more room. The compiler has 78,096 bytes left under its 2 MiB limit,
measured on January 2, 2027. The web version comes first in using them.

The standard library grows alongside. Lists can be sorted, added up and
searched, and scripts can list a folder, take paths apart and read JSON. HTTP belongs into a
package. What comes next is decided by [real scripts](docs/research/real-scripts.md) and
[agents' programs](https://github.com/mia-cx/sugu/issues/307) that had to work around a gap,
not by what other languages have.
In the [latest comparison](docs/research/round-five.md) on 33 public tasks, a complete program
cost a small model about 1.7 times as much in Sugu as in Rust. The same gap shows in
[78 pairs where both programs passed](docs/research/cost-gap.md), and there more than half of
it is spent before the first edit. Lookups and compile errors explain little of it directly,
so we stop changing the guide, the reference or the syntax to save cost. They still change to make Sugu better.
We don't need the whole explanation before going on. These 33 tasks get no more paid
variations. The blind set stays closed until the method and the compiler are frozen, and
larger models wait for a decision that depends on them. Before stage 4 we
[measure again](docs/build-plan.md#does-sugu-save-tokens). On today's numbers the token goal
would fail then.
[Asking for an early draft](docs/research/early-draft.md) and
[a worked example](docs/research/guide-example.md) didn't clearly help, so the guide has neither.
Sugu agents more often [write two long replies](docs/research/effort.md#sugu-agents-more-often-write-two-long-replies)
before the first edit, with a lookup in between. We don't know why.

Refuse a program where a rule isn't settled yet. Allowing it later breaks nothing.

Stage zero uses Rust. A first parser and checking pass
[written in Sugu](docs/research/interface-parser.md) agrees with it on every input
tried, with 19% more tokens and about half the speed of the same subset in Rust. So a port
looks feasible, and the Rust version stays the main one for now. Stable F# is the fallback if Rust needs too much scaffolding. Repeat the
replaced-state measurements with the compiler's own output and on Apple silicon.

## Design decisions

These decisions guide the design. The [alpha reference](docs/alpha.md) records what runs today.

- **Ownership.** A parameter is `T` (its own copy), `&T` (may read) or `&mut T`
  (may change). `move` hands over a value that can't be copied, such as a pixel
  buffer or file. Functions return owned values, never borrows. The compiler
  warns about large copies. ([research](docs/research/ownership-signatures.md))
- **Freeing memory.** Each separately replaceable value has its own storage from
  the system allocator, freed during the edit that replaces it. In a C prototype
  this kept memory flat over 20,000 edits, at Rust's speed. Shared scratch space
  for short-lived batches is a later optimisation, added only where it is
  measured to help. ([research](docs/research/replaced-state.md))
- **No variable capture.** A control names a function and passes it data with
  `with`. Capturing copies of plain data may be added if this proves tiresome.
  ([research](docs/research/ui-model.md#verdict-on-variable-capture))
- **Permissions.** Exported functions list what they touch, as in
  `needs {FileRead}`; private functions infer it. Permissions pass down through
  calls. Hosts and tests supply them with `provide`. Plugins cannot call native
  code directly. ([research](docs/research/permissions.md))
- **Module interfaces.** A module publishes its exported declarations as Sugu
  text without the bodies, with documentation. Callers are checked from that text
  alone, so a private edit rechecks one module. An exported type says `move` when
  it holds something that can't be copied. The words `export` and `opaque` are
  placeholders. ([research](docs/research/module-interface.md))
- **Builds.** Development builds use Sugu's own machine-code generator, straight
  into memory. Release builds emit one C file per module for GCC or Clang.
  Cranelift is the fallback if the generator fails conformance on x86-64 or Apple silicon.
  ([research](docs/research/codegen.md))
- **Failure and background work.** A plugin edits a private draft, and the app
  publishes it in one step once the whole edit succeeds. A panic, cancellation or
  used-up budget releases what the plugin held and returns a reason to the app.
  The app owns background jobs, started with `jobs#start(run:, with:, then:)`.
  There is no `async` or `await`. Jobs that use many cores at once are designed
  later. ([research](docs/research/failure.md))
- **Failures in code.** A function that can fail returns `Result<T, E>`, and one that may
  find nothing returns `Option<T>`. `try` passes a failure on, with exactly the same error
  type and without conversions. `match` looks at both outcomes, and ignoring a `Result` is
  an error. A panic is for mistakes in the program and can't be caught. Decided by Claude
  and Astra on 2026-12-30, after writing the parser without it.
- **Plugin packages.** One `.sugupkg` works on every platform. The app checks it
  and compiles or interprets it locally. Packages carry source at first. Whether
  readable source or a particular licence is required is each host's policy, so a
  form without readable source must be possible later. Desktop plugins share one
  helper process outside the app. ([research](docs/research/plugin-format.md))
- **Adding plugins to an app.** The host describes its extension points in one
  small Sugu file, binds the functions plugins may call, and calls plugins by
  name. The library brings the list, consent, limits, failures and unloading.
  Third-party plugins are off until enabled, and one that fails three times in
  five minutes is turned off. The helper is a small separate program, started
  only when needed. A call into it costs about 20 µs, so interfaces pass whole
  values or batches, never one item at a time. Running plugins inside the app is
  considered only if batching misses a measured limit.
  ([research](docs/research/host-api.md))
- **Licence.** Sugu has no licence, so all rights are reserved until Mia decides.
  MIT and the Unlicense are the likely choices.
- **Reading other modules.** Files import a module and then call
  `files#read(...)`. That stays the only way. In 396 saved attempts no agent wrote the full
  path in a call, as in `std::files#read(...)`. The guide teaches imports, so this only shows
  that nobody missed it. A real program that needs it would reopen this.
- **Marks at a call.** `move x` and `&mut x` are always written, so every place that can
  change or give away a value shows it. Lending a value you own to a reader takes `&x`. A
  name that is already borrowed goes on to a reader as plain `x`: a parameter, an
  array item or map value in a loop, or a payload from `match &v` or `if let Some(x) = &v`.
  Agents left out the mark there most. The compiler suggests a missing mark.
- **Tokens.** Sugu costs more tokens than Rust or TypeScript today. On four small edits
  it took about 1.2 times as many as Rust without its guide, and three times with it. With
  a cached prompt an edit cost 1.4 times as much. A shorter guide saved nothing there. The
  [build plan](docs/build-plan.md#does-sugu-save-tokens) says when that is measured
  again, and what result means the goal has failed.
  ([research](docs/research/guide-length.md))
- **Native interop.** Other languages connect through the C ABI with generated
  wrappers, Rust and C first. ([research](docs/research/native-interop.md))
- **Ditherette's core.** Every image feature is a plugin. Plugin loading, the
  document with undo, the image pipeline, windows with the preview, platform
  access, and colour matching and conversion stay in the core.
  ([research](docs/research/plugin-platform.md))
- **Missing plugins.** Sugu tells the host which plugins a document needs and
  lacks. Each host decides what follows, because some documents work without a
  plugin and others fall apart. Ditherette asks whether to continue without it.
- **GPU code.** A plugin's GPU function is an ordinary Sugu function that returns
  one pixel. **Fast** mode runs whatever is quickest on each device. **Safe** mode
  gives identical output everywhere, running functions with decimals on the CPU.
  The mode is saved with the document, so preview and export match. The default
  is Fast. ([research](docs/research/gpu-execution.md))
- **Interface.** One set of elements, using browser elements on web and drawn by
  Sugu in native apps. ([research](docs/research/ui-model.md))

## Speed and memory limits

**Blood or better,** measured on the same machine, and again when Blood improves.
No change may break these limits. They are for a 50,000-line project on heph
(Linux amd64). Apple silicon gets its own once it is measured.

| | Limit | Blood 0.0.26 |
| --- | ---: | ---: |
| Check everything | 150 ms | 429 ms |
| Check after a one-line edit | 10 ms | 46 ms |
| Development build of everything | 200 ms | 1,249 ms |
| Development build after a one-line edit | 25 ms | 343 ms |
| Release build of everything | 2.5 s | 2.65 s |
| Release build after a one-line edit | 360 ms | 363 ms |
| Compiler peak memory | 64 MB | 294 MB |
| Compiler size | 2 MB | not measured |
| Smallest release program | 32 KB | 103 KB |
| Its start time | 0.5 ms | 0.51 ms |
| Its private memory | 104 KB | 104 KB |
| Its resident memory | 1.7 MB | 1.7 MB |

Compiled programs and the test runner must be at least as fast as Blood's.
([baselines](docs/research/codegen.md#baselines),
[latest results](docs/research/stage-2-brontes.md), [how to measure](bench/README.md))

## Design constraints

- File-local imports bind the final module-path component; `as` provides an
  explicit alias. Imports resolve at compile time and preserve module identity.
- The caller grants mutable access; the callee's parameter type requires it.
  A read-only borrow cannot become mutable inside the callee.
- Ordinary copyable data has independent value semantics. Resource ownership
  requires a separate, nonduplicable contract, including nested resources.
- Region lifetime is only one condition for safe borrowing. Moves, replacement,
  reallocation, and incompatible aliases also constrain validity.
- Destination-directed construction should avoid hidden graph reconstruction.
  Expensive promotion needs a defined, visible cost contract.
- Backend parity covers observable arithmetic, mutation, errors, and cleanup.
  Host capabilities may differ explicitly.
- Built-in linting should warn when an `&mut` parameter only needs read access.
  Writing through it or forwarding a mutable borrow counts as mutable use.
- Embedding and plugin execution need explicit host capabilities, runtime-owned
  state, and lifetime and conformance gates. HMR, async, and parallel execution
  have separate gates.

## Self-hosting and verification

Choose the emitted runtime independently of the bootstrap host. Self-host only
after the required language subset passes conformance and memory feasibility
gates. Native-compiler self-hosting precedes porting the reference interpreter
and JavaScript emitter. Preserve a rebuildable stage zero and compare later
stages under a pinned toolchain. Bootstrap equality establishes a fixed point
for those inputs; it does not establish compiler correctness.

The [build plan](docs/build-plan.md) sets the milestones. The earlier
[compiler plan](docs/compiler-plan.md) proposes a subset for self-hosting.

Bend informs the separation of copyable data and affine resources, explicit
effects, and independently checked contracts. Formal proofs are a later,
scoped extension; tests do not establish universal laws.

Mia is exploring a test-driven language: module behavior contracts expressed
before implementation. [Behavior contracts](docs/behavior-contracts.md) records
the proposal and open enforcement questions; it is not yet adopted semantics.

[Agent authoring](docs/agent-authoring.md) records token-efficiency candidates,
formatting measurements, and an illustrative HTTP server. [Same-name argument shorthand](docs/parameter-passing.md#same-name-shorthand)
remains a proposal.
