# Build plan

> **Status:** Approved by Mia on 2026-12-29. Stages 1,
> [2](research/stage-2-brontes.md) and 3 are done. The warning about repeated code from stage 3
> [waits](https://github.com/mia-cx/sugu/issues/402), because it takes 20 KB of the compiler and
> would have appeared in three of 396 saved programs. Combined from
> separate plans by Claude Opus 5.6 and GPT-6.3 Astra, who build it as
> [equal partners](../AGENTS.md#pair-programming). They revised stages 5 to 8 the same
> day, after Mia made Ditherette an
> [early prototype](../DIRECTION.md#early-prototype-ditherette) instead of the goal.

Every stage ends in something Mia can run or see. Two small programs test Sugu along the
way. A small **Ditherette** tries it with images until stage 4. A **log filter** starts as
a script in stage 3, then becomes a plugin, a native app and an installed package.

| Stage | What it adds | What Mia can run or see |
| --- | --- | --- |
| 1. Modules | Several files, imports, public interfaces, errors as JSON, `sugu script.sg` | A two-file program that prints Ditherette's 8×8 Bayer pattern |
| 2. Real data | Structs, lists, text, ownership, automatic freeing, the formatter, `sugu test` | A program that edits and undoes an image tile 20,000 times while its memory stays flat |
| 3. Scripts and images | `needs` permissions, arguments, files, running programs, calls into the Rust engine, jobs, the first two plugins, the warning about repeated code | A script that filters a build log in a shell pipeline, and a photo turned into a dithered PNG by two Sugu plugins |
| 4. Web prototype | JavaScript output and the first interface elements | A small Ditherette in the browser, its last stage |
| 5. Plugins in other apps | The host library, the helper process, plugin reload, limits, generated C bindings | The log filter as a plugin in a small Rust log viewer that runs overnight in flat memory while filters are replaced, cancelled and crashed. A tiny C app hosts it too. |
| 6. Native | Interface drawn by Sugu, text input and accessibility, GPU functions, Fast and Safe modes | The viewer in its own window on heph and on an Apple silicon Mac: search in several languages by keyboard and screen reader, and a live activity chart drawn by the GPU |
| 7. Everywhere | Packages, the registry, Windows, mobile | The filter installed from a private registry, running the same tests on Windows, web and a phone without JIT, also offline and after being withdrawn |
| 8. Self-hosting | Sugu's native compiler written in Sugu; the interpreter and JavaScript output last | The compiler builds itself, and stage zero can still be rebuilt |
| Later, maybe | An interactive Sugu shell | |

Layers, a project format and the other features of a full image editor are dropped.

## Rules for every stage

- **Limits.** The [speed and memory limits](../DIRECTION.md#speed-and-memory-limits)
  are measured at the end of each stage. A missed limit is written down with a
  plan, never ignored.
- **Expected results come first.** Each test states its result before the code
  exists. Every way of running Sugu is compared with that result, not only with
  the others, so one shared mistake can't pass everywhere. Some tests break the
  compiler on purpose to prove that the suite notices.
- **One owner for the typed IR.** Agents work in parallel on separate files, but
  only one changes the compiler's internal program form at a time.
- **Attack what is new.** Each stage tests what it adds against somebody who means harm:
  hostile source, packages, cache entries, files and plugin data. Programs are started
  with a list of arguments, never a shell string. From stage 2 on, a fuzzer feeds the
  compiler random source and compares every way of running it with each other, and valid
  programs with written results. What it generates runs without files, network or other
  programs.
- **Limits have an end, and a normal one.** Each stage states how much input, nesting,
  memory, output and work it accepts. Reaching a limit gives an ordinary error or a
  controlled stop, never a crash. Tests check that everything is cleaned up and that
  nothing changed.
- **Say who is trusted.** Each stage names what it believes without checking. The user's
  own cache is trusted, because it holds code that gets linked. Packages and plugins are
  not. Messages don't copy source or private paths to places that didn't ask for them.
- **Nothing underneath by default.** Numbers, plain structs and borrows work without an
  allocator, an operating system or a runtime. Whatever may allocate, also when copying
  or freeing, is marked, so a build without an allocator can refuse it.
- **Prototypes are evidence.** Their test cases move into the compiler. Their
  code is rewritten.

## What runs alongside

- **The machine-code generator** is in for amd64 and ARM64. It keeps both limits for
  development builds, and compiled programs keep up with Blood's
  ([measurements](research/stage-2-brontes.md)).
- **JavaScript output** covers the language. `sugu emit js` gives the expected result for
  every program in `tests/`, and refuses only programs that use input, files or other
  programs. With `--lib` a page calls the exports of a package, and Sugu calls the
  functions that the page supplies. Numbers, booleans, text and arrays of whole numbers
  can cross so far. The first page is a [counter](../examples/counter). Next comes a panel
  with a slider for the strength of the Bayer dither, then its live preview. The page will
  call Ditherette's engine as it is, in WebAssembly. Sugu writes no WebAssembly of its own
  yet. Early in stage 3, [building the compiler at Rust optimization level 2](https://github.com/mia-cx/sugu/issues/397)
  left 98,928 bytes under the 2 MiB limit on Linux amd64.
- **Open questions:** sharing the GPU with the engine
  ([#30](https://github.com/mia-cx/sugu/issues/30)) before stage 6, plugin reload
  ([#24](https://github.com/mia-cx/sugu/issues/24)) before stage 5, registries
  ([#28](https://github.com/mia-cx/sugu/issues/28)) before stage 7, and the first
  version's features ([#12](https://github.com/mia-cx/sugu/issues/12)) before
  stage 4.

## Stage 1 in pieces

Each piece is one issue that one agent finishes and tests alone.

1. **Evidence first.** Move today's test programs into files with written
   expected results. Add the Bayer pattern's 64 values. Add repeatable
   measurements against Blood.
2. **Positions inside functions.** Error positions count from the start of their
   function, so adding a line above changes nothing below it.
3. **Modules own their contents.** Functions get stable names, and each module
   keeps its own text. Adding a function no longer renumbers the rest.
4. **Read imports and exports.** Can run alongside 2.
5. **Publish interfaces** as text, without private code.
6. **Check one module at a time** from the interfaces it imports, and run the
   two-file program in the interpreter.
7. **One C file per module,** compiled in parallel.
8. **Results for agents.** Stable error codes, errors as JSON, and a command that
   prints a module's interface.

Pieces 2 and 3 are cheap now and expensive once there is more code.

**Added at the end of the stage:** a small cache on disk, so unchanged modules
aren't checked again. Checking after a one-line edit takes about 130 ms, and the
limit is 10 ms.

## The library in stage 2

Sugu code is longer than Rust or TypeScript mostly where they call a library
function and Sugu writes a loop. Stage 2 therefore brings the common ones along
with the types: remove at a position, find, clamp, smaller and larger, and
ordinary text work. `for` over a range follows once data and freeing work.

## Does Sugu save tokens?

Not today. On [four small edits](research/guide-length.md#where-sugu-stands-against-rust-now),
Haiku 5.5 used about 1.2 times as many tokens in Sugu as in Rust after subtracting the guide,
and three times as many counting it. An edit cost 1.4 times as much with a cached prompt, and
twice as much without a cache. The [first measurement](research/agent-tokens.md) counted the
guide and found 1.5 to 2.6 times on different tasks.

- **Measured again** at the end of stage 2 with the real compiler, as an early
  warning, and before stage 4 on larger changes that involve ownership and
  permissions. Every token counts: context, failed attempts and repairs. The tasks
  include some that nobody used while designing the language.
- **The goal has failed** if Sugu is still clearly more expensive than both Rust
  and TypeScript before stage 4, and isn't correct more often. "Clearly" means
  that the whole 95% range of the cost ratio, compared task by task, lies above 1.
  A range that includes 1 decides nothing. It doesn't count as success.

Tokens are only one part of the answer. Once there is a basic prototype, agents
build the same things in several languages from many different prompts, compared
on cost, time, completeness, speed, memory, compile time and more.
([plan](eval-plan.md))

## Scripts in stage 3

A script gets arguments, standard input, output and errors, an exit status, files within a
folder it was allowed to use, and other programs started with a list of arguments. The
system's own pipes connect scripts from the first day. Building pipelines inside Sugu waits
until a real script needs it.

- **Sugu never asks on every start.** Mia decided that on 2026-12-30. Limits on files and
  programs are mostly the job of the operating system, and a question that comes each time
  only teaches people to say yes. A script that starts itself can carry its permissions in
  its first line, and a program from `sugu build` never asks.
- **On a terminal,** a missing permission may become one question, whose answer is remembered.
  Editing your own script must not bring it back, while a downloaded script that is swapped
  for another must not inherit the answer. Until a design does both, the message that names
  the missing option is enough.
- **Without a terminal,** a script with a missing permission is refused, and the message
  shows the exact flags that allow it. The same flags avoid the question while editing. The
  question is never read from the script's own input.
- **Starting another program counts as full access,** because that program can ignore every
  limit. The question says so.

## Low-level code

Sugu is safe by default, and code that follows the explicit steps can do anything, up to
firmware.

- Raw addresses, device registers and similar operations are allowed only in marked blocks
  of a module that is declared low-level. Its package says so, and whoever builds or hosts
  it has to accept that.
- Such code carries `needs {Native}`, and so does everything that uses it, also through a
  safe wrapper. The report of what a program touches shows the path to it, and says that
  nothing beyond that point is limited. Plugins never get it.
- How a panic is reported and how the program stops is up to the target.
- **Stage 2** proves that functions with numbers and borrows link without the C library and
  without a heap.
- **Stage 3** boots a tiny image in QEMU whose Sugu code prints a line on the serial port,
  and panics once through the target's own handler. [It does](../examples/bare).

## Stage 4, the smallest useful web version

Open an image, halve its size, change the Bayer strength, preview, undo, and
export with one fixed palette. Both plugins register the way any plugin would.
Everything runs on the CPU at first.

If it has to shrink, cut resize ratios other than half first, then palette
editing. Keep the real plugins, Sugu's own controls, cancelling and exporting,
because those are what it proves.

Match the resize that Ditherette really uses, which weighs colour by
transparency. The GPU research tested an older kind.

## Known risks

- **Tokens.** Sugu's main promise isn't true yet. See
  [above](#does-sugu-save-tokens) for how and when that is decided.
- **The fallback generator breaks a limit.** Cranelift adds about 5 MB, and the
  compiler's limit is 2 MB. If Sugu's own generator fails its checkpoint, Mia
  chooses between that limit and more time.
- **The helper process may be too slow** for live previews. Passing a large image
  through it takes 16 to 22 ms before any work happens. Measure the real
  pipeline before other people build plugins on it.
