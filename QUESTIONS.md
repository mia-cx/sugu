# Open questions for Mia

Answer with a number and yes or no, or "yes to all". Claire recommends yes to each.

## 1. Should Sugu write its own machine code for development builds?

A trial did this for 50,000 lines in about 6 ms. Cranelift, the closest library,
took at least 500 ms and adds 5 MB to the compiler. The trial's output runs four
to five times faster than C built without optimisation, and about half as fast as
fully optimised C. Release builds would still go through C and Clang, so
developers need Clang installed to make a release. People who use the app don't.

The catch: every bug in that generator is ours, on two kinds of processor, and
the trial has no structs, memory access or decimals yet. Every test would compare
it with the interpreter. If it isn't passing them all on both processors by the
time structs and cleanup work, we switch to Cranelift.

**Build our own generator, with Cranelift as the fallback?**
[Research](https://github.com/mia-cx/sugu/blob/research/codegen/docs/research/codegen.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/20)

## 2. Are these the right speed and memory targets?

For a 50,000-line project on heph. The Mac gets its own numbers once we measure
there.

| | Target | Sugu today | Others |
| --- | ---: | ---: | --- |
| Check everything | 150 ms | 99 ms | Blood 429 ms, Rust 1,204 ms |
| Check after a one-line edit | 10 ms | no cache yet | Blood 46 ms, Rust 271 ms |
| Development build after a one-line edit | 25 ms | no cache yet | Go 156 ms, Blood 343 ms, Rust 454 ms |
| Development build of everything | 200 ms | 90 ms in the trial | Go 940 ms, Blood 1,249 ms |
| Release build of everything | 3 s | 6.7 s, or 1.5 s split by module | Blood 2.7 s, Rust 4.5 s |
| Compiler size | 2 MB | 0.7 MB | |
| Compiler peak memory | 64 MB | 42 MB to check | Go 82 MB, Blood 294 MB |
| Smallest program | 32 KB | 16 KB | Blood 103 KB, Rust 435 KB, Go 2.3 MB |
| Its own memory while running | 256 KB | 104 KB | Rust 440 KB, Go 2.3 MB |

Today's Sugu only handles whole numbers and function calls, so its numbers will
get worse as the language grows. The targets leave room for that.

**Use these as limits that a change may not break?**
[Ticket](https://github.com/mia-cx/sugu/issues/20)

## 3. How does background work look?

`jobs#start(run: shrink, with: move image, then: install)` runs a named function
on data you hand it, then calls another when it is done. The app owns every job.
Slow calls inside a job simply wait, so there is no `async` or `await`. Each
command gets one job at a time, and jobs can't split into smaller ones. That is
enough for Ditherette. A server or the Sugu compiler needs more, designed later.

**Start with this simple version?**
[Research](https://github.com/mia-cx/sugu/blob/prototype/failure/docs/research/failure.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/23)

## 4. Must published plugins include readable source?

Anyone could then check what a plugin does, and the app checks it too before
running it. Nobody could publish a closed-source plugin in the registry for now.
A compiled format could allow that later.

**Require source for plugins that contain code?**
[Research](https://github.com/mia-cx/sugu/blob/research/plugin-format/docs/research/plugin-format.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/25)

## 5. Do desktop plugins run outside the app?

All plugins would share one helper process, each in its own sandbox. A crash
there can't take down the app or your document. Passing a 4096 × 4096 image
through takes 16 to 22 ms that way, against 9 to 11 ms inside the app.

**Use one shared helper process?**
[Ticket](https://github.com/mia-cx/sugu/issues/25)
