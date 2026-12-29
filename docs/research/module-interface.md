# What a compiled module publishes about itself

**Recommendation for [#26](https://github.com/mia-cx/sugu/issues/26).** Publish the
module's exported declarations as Sugu source without the bodies. Every fact a caller
depends on is written in the declaration and checked against the code, never inferred
from private code. One text file serves the agent, the person and the checker.

In a [throwaway checker](module-interface/), 51 hand-written programs got the same
verdict from these files as from the whole program. In a project of 57,000 lines, a
private edit rechecked one module of 500. Working out what to recheck and checking it
took about 1.5 ms.

This is a proposal. The [alpha](../alpha.md) has no modules, borrows or permissions.

## The text form

```sugu
module ditherette::palette_files

import ditherette::palette

/// What `load` could and could not read.
struct Loaded {
    palette: palette::Palette
    /// Line numbers, from 1, that are not colours.
    badLines: Array<Int>
}

/// Reads a palette file with one `#rrggbb` colour per line. Blank lines and lines starting with `;` are skipped.
fn load(name: String) -> Loaded needs {FileRead}

/// Reads several palette files in order and tells `progress` how many are finished.
fn loadAll(names: Array<String>, progress: fn(Int) needs E) -> Array<Loaded> needs {FileRead, E}

/// Writes a palette in the format `load` reads. Replaces an existing file.
fn save(palette: &palette::Palette, name: String) needs {FileWrite}

/// The same as `load`, for text that is already in memory.
fn parse(content: String, name: String = "Untitled") -> Loaded
```

This is generated from a [103-line module](module-interface/samples/src/ditherette/palette_files.sg).
A type with hidden fields is one line, such as `opaque move struct Pixels`.
Three new words are assumed here: `export` on a public declaration in the source,
`opaque` for a struct whose fields only its own module can touch, and `module` on the
first line of an interface.

## What it contains

I removed one fact at a time and checked the 51 programs again. Every removal changed
a verdict, so none of these can go.

| Fact | Example | Wrong verdicts without it |
| --- | --- | ---: |
| Parameter order | `adjust(buffer, amount, scale)` | 9 |
| `&` and `&mut` | `buffer: &mut Buffer` | 11 |
| Parameter types | `amount: Int` | 5 |
| `move` on types | `move struct Change` | 4 |
| Public fields, with types and defaults | `strength: Int = 100` | 4 |
| Parameter names | `math#scale(3, by: 4)` | 3 |
| Result type | `-> Loaded` | 3 |
| `opaque` on types | `opaque move struct Pixels` | 3 |
| Which parameters have a default | `scale: Int = 2` | 2 |
| `needs` on functions | `needs {FileRead}` | 2 |
| `needs` on callback types | `progress: fn(Int) needs E` | 1 |

The counts depend on which programs I wrote. They show that a fact is needed, not how
important it is.

The interface also holds three things the checker ignores and a reader needs: the
**default values**, the **documentation**, and the module's path with the imports
its declarations use.

**The language has to add**, once it has them: enum variants, bounds and
copyability conditions on generics, whether a type can move between threads, and
the version of the package each name comes from. The prototype has none of these.

## What it leaves out

| Left out | Why a caller does not have to guess |
| --- | --- |
| Private functions, types and fields | A caller cannot name them. |
| Bodies, including generic and inlinable ones | They go in a separate file for the code generator. |
| Facts inferred from a body, such as "only reads this `&mut`" | Otherwise a private edit could break a caller. |
| Anything that has the usual value: `export`, "copyable", "needs nothing" | Everything listed is exported. Types copy unless marked `move`. No `needs` means none. |
| What a type from another module looks like | The path says where to look, and the checker looks there. |
| Hashes, line numbers, sizes and memory layout | Kept in the checker's own files. Agents would pay tokens for them. |

## Four rules that make this work

1. **An interface depends on its own source file only.** The author writes `move`,
   `opaque` and `needs`, and the checker rejects a public declaration that leaves one
   out. So all interfaces can be written in parallel, modules can import each other,
   and no edit changes another module's interface.
2. **A public declaration names only public things.** This includes default values:
   a default is an expression the caller could have written. Swift has
   [the same rule][swift-default].
3. **Private permissions surface as an error, never silently.** The checker follows
   private calls until nothing new turns up, then compares with the declared list:
   ``P001 `open` needs {FileRead}: open -> outer -> inner -> files#read. Add it to `needs` ``.
4. **An exported struct that holds a move-only field must say `move`.** This narrows the
   [ownership proposal](ownership-signatures.md#the-entire-safe-interface), where
   containing one is enough. Without it, adding a private file handle would change what
   callers may do with the type, with nothing to see in the declaration.

## What gets rechecked

Each exported function and type has its own hash. It covers the checked facts, with
names resolved to full module paths. It excludes documentation and default values.
While checking a module, record every outside item it looked up, with that hash, or
"absent" if the lookup failed. Recheck a module when its own code changed or when one of
those records no longer matches. Ordinary comments and spacing count as no change,
unless the module has errors whose line numbers may have moved.

The edited module is imported by 99 others, and 25 of those call the edited function.

| Edit | Modules rechecked | Time, ms | If the whole interface had one hash | Time, ms |
| --- | ---: | ---: | ---: | ---: |
| Private body | 1 | 13.0 | 1 | 11.9 |
| Comment | 0 | 12.1 | 0 | 11.7 |
| New private function | 1 | 13.0 | 1 | 12.8 |
| Documentation | 1 | 12.3 | 1 | 12.1 |
| New exported function | 1 | 11.7 | 100 | 24.0 |
| Changed default value | 1 | 14.3 | 1 | 12.4 |
| New parameter with a default | 26 | 14.4 | 100 | 22.4 |
| Changed parameter type | 26, all with errors | 14.3 | 100 | 22.0 |
| New permission on an export | 26, 25 with errors | 17.5 | 100 | 23.0 |
| **Everything, 1 thread** | 500 | 94.0 | | |
| **Everything, 8 threads** | 500 | 40.0 | | |
| **Nothing changed** | 0 | 10.5 | | |

Peak memory was 30 MB for a full check and 6 MB with nothing changed.

These are medians of 9 runs of a whole process, on a 24-thread machine with a load of 2.9.
Differences of 1 to 3 ms are noise. About 7 ms of each small edit goes to reading and
hashing all 500 files again, and 2 ms to saving. After a private edit, the work itself is
0.2 ms to parse and publish, 1.2 ms to choose and 0.1 ms to check. A checker that stays
running and is told which file changed would skip most of the rest. I did not build one.

The project is [synthetic](module-interface/src/generate.rs): 114 lines per module and up to
three imports each. A second module, imported by three others, is in the
[raw results](module-interface/results.md).

**Use a hash per item.** I measured no extra cost on private edits, and adding an export
then rechecks no other module.

The prototype's 64-bit hash is too short for a real cache. Use at least 128 bits, and
include the checker's version.

## Compatible or breaking

A change is **compatible** when every use the old interface accepts is still accepted.
Changing what a caller gets without changing what it may write is a **behaviour change**.

| Class | Changes |
| --- | --- |
| Compatible | New export. New last field with a default. Permission removed. `move` or `opaque` removed from a type. A callback allowed more permissions. |
| Compatible for calls, breaking where the function is passed as a value | New last parameter with a default. |
| Behaviour | New default value. Changed documentation. |
| Breaking | Everything else, including renamed or reordered parameters, a removed default, a permission added, `&mut` turned into `&`, and a new field without a default. |

The class is for release notes and plugin updates. Rechecking uses only the hash,
which is simpler and cannot be wrong about a rule. The edit table confirms four rows: new
export, new last parameter, changed type and added permission. The others follow
from the checking rules and were not tested. The prototype does not classify changes.

A plugin compiled against an old interface must be checked again before it loads.

## Generics and inlining

**Checking never needs a body.** Check a generic function once, against its declared bounds.
Check each caller against the same bounds. An error inside a generic body then belongs to
its author and never appears at a caller.

**Code generation gets its own file.** Bodies that other modules may copy in go there,
with sizes and layouts, under a separate hash. `sugu interface` never prints it and
the checker never opens it. Development builds should ignore it too, so a private edit
rebuilds one module. OCaml offers this trade as a flag, [`-opaque`][ocaml-opaque].

This is a design, not a result. The prototype has only the built-in `Array<T>`,
whose rule is that it copies when `T` does. The compile speed research decides how builds
use the second file. It should also confirm that a default value is computed by the module
that owns it, so changing one recompiles no callers.

## Documentation and examples

- `///` comments are part of the text and outside the hash.
- A fenced example is checked as a caller. It sees the public interface and whatever
  the module imports, so it cannot use private code or go stale unnoticed. This caught a
  real mistake in one of my samples.
- Examples are type-checked here. Running them belongs to the test library.

## Tokens

Five modules written for this, 101 to 129 lines each, modelled on Ditherette:

| Module | Source | Interface | Without documentation |
| --- | ---: | ---: | ---: |
| `pixels` | 1,085 | 372 | 173 |
| `palette` | 824 | 188 | 106 |
| `dither` | 1,123 | 224 | 92 |
| `history` | 788 | 277 | 131 |
| `palette_files` | 916 | 210 | 110 |
| **All five, o200k** | **4,736** | **1,271 (27%)** | **612 (13%)** |
| **All five, Gemma 4** | **5,404** | **1,398 (26%)** | **672 (12%)** |

Neither is Claude's tokenizer, which is not available locally.

| Part of the interface | Share of its tokens (o200k) | Leave it out? |
| --- | ---: | --- |
| Documentation | 52% | Only in a listing, to find a function. Without it a caller guesses what `strength: 100` means. |
| Parameter names | 9% | No. They are part of the call. |
| Examples (part of documentation) | 7% | Yes, on request. |
| Imports | 2% | No. They say where a type comes from. |
| Default values | 1% | No. 17 tokens save opening the source. |
| `needs` | 1% | No. |

The facts are cheap and the prose is the cost, so shorter syntax would save
little. Offer the full text by default and `--no-docs` for browsing.

## What other languages do

| Language | What a caller sees | What Sugu takes from it |
| --- | --- | --- |
| Swift | An optional [textual summary][swift-text] of a module. [`@inlinable`][swift-inline] publishes a body on purpose, and that body may use only public declarations. | A text interface. Checked, explicit publishing. |
| OCaml | A hand-written `.mli`. Optimised builds also read `.cmx` files, so changing an implementation [may recompile dependents][ocaml-opaque]. | Keep the two files apart. Generate the interface, so nothing is written twice. |
| Rust | [Metadata][rust-meta] in a private binary format, readable only by the same compiler version. | The counterexample. After a private edit, `cargo check` 1.97 rechecked both crates above it in my test. A [2026 project goal][rust-rdr] is a hash of the public interface. |
| Go | [Export data][go-export] with types, and the bodies of generic and inlinable functions. | Keep bodies out. In my Go 1.26 test a private edit rebuilt the direct importer, and one added comment line rebuilt every package. Go describes "deep" and "shallow" export data. Sugu's is shallow: each type is described only by its own module. |
| Zig | No interface file. The compiler records [dependencies on single facts][zig-deps], such as a type, a value or a set of errors inferred from a body. | Record facts per item. Avoid the last kind, where a body edit reaches callers. |
| Roc | Compiled code keyed on [the interfaces of imported modules, "never their implementations"][roc-boxy]. It [warns][roc-surface] when a public type exposes a private one. | The same key. Sugu makes the warning an error. |
| Blood | The checker infers what each result borrows and what each call changes, so [a body edit can make a caller fail][blood]. | Declare it instead. |

## Strongest objection

**An interface can be correct while its documentation is wrong.** The checked facts are
half of the text. The other half is prose, and nothing tests it. Changing a default from
`2` to `3` rechecks nobody, yet every caller that relies on it now behaves differently.

The checker cannot fix this. A command that lists behaviour changes between two versions
would at least show them, and [behaviour contracts](../behavior-contracts.md) could test them.

The rules also cost edits. Adding a permission to one popular function broke 25 modules
at once, and each needs a declaration. The [permissions design](permissions.md#what-flows-through-a-dependency)
chose that visibility on purpose.

## What was verified

**Tested**

- 50 programs and their expected verdicts were [committed](https://github.com/mia-cx/sugu/commit/7a0d0df)
  before the checker existed. The 51st, about opaque types, was added before its first run.
- For every program, interface files and whole-program facts gave identical errors, down to
  the message. Both use the same checking code, so a shared mistake would show only
  against the expected verdicts.
- For each accepted program, permissions and move-only types were worked out again from the
  bodies of all modules. None exceeded what was declared.
- After each of 1,000 random edits, the incremental result matched a full check. With
  dependency tracking switched off, the same test failed 84 times.

**Not tested**

- Whether an agent uses a module correctly after reading only its interface. This is the
  goal itself, and it needs a trial with real tasks.
- Enums, `Result`, `match`, `for`, user generics, callable fields, nested modules and
  packages. Two packages with a service of the same name would be confused here.
- Modules that [re-export](../modules.md#barrel-modules) from others. They should publish a
  link to the original, so a caller depends on the original's hash.
- Real code, macOS, slow disks, and projects with far more imports per module.

## Decisions for Mia

1. **Must an exported type say `move` when a field already makes it move-only?** I recommend
   yes. It costs one word per type and stops a private edit from breaking callers.
2. **May a changed default value pass without rechecking or warning callers?** I recommend
   yes when checking, with the change listed when a new version is compared with the old one.
3. **Are `export` and `opaque` the right words?** Both are placeholders. `opaque` could be
   replaced by marking single fields private, at the cost of a second way to hide things.

## Run it

```sh
cd docs/research/module-interface
cargo build --release
target/release/module-interface verify          # 7 s
python3 bench.py 9                              # 10 s
target/release/module-interface check samples --fresh
target/release/module-interface show samples/src/ditherette/dither.sg ditherette::dither
```

[`tokens.py`](module-interface/tokens.py) describes how to count tokens. The checker adapts the
alpha's lexer. It is prototype code, not a start on the real checker.

[swift-default]: https://github.com/swiftlang/swift/blob/6228f6664b2322eb531f7f50b416650618600585/docs/LibraryEvolution.rst#L287-L297
[swift-text]: https://www.swift.org/blog/abi-stability-and-more/
[swift-inline]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0193-cross-module-inlining-and-specialization.md#inlinable-contexts
[ocaml-opaque]: https://github.com/ocaml/ocaml/blob/a90e4f531651f6e6c4b99003d410f522054f49a7/manual/src/cmds/unified-options.etex#L558-L583
[rust-meta]: https://github.com/rust-lang/rustc-dev-guide/blob/20b304cc79992f6533bfd0342d5555c6b4294afb/src/backend/libs-and-metadata.md#L51-L88
[rust-rdr]: https://goals.rust-lang.org/2026/relink-dont-rebuild.html
[go-export]: https://github.com/golang/go/blob/7e6bb52768a80e5a21fb3d2f7ec7d33cd06131a5/src/cmd/compile/README.md#7a-export
[zig-deps]: https://github.com/ziglang/zig/blob/18ce961fca33704095d3d09ddbc34703164812d0/src/InternPool.zig#L38-L78
[roc-boxy]: https://github.com/roc-lang/roc/blob/68f26e835588290ad3362f02cc304f0d39c8e280/src/compile/boxy_interface.zig#L1-L5
[roc-surface]: https://github.com/roc-lang/roc/blob/68f26e835588290ad3362f02cc304f0d39c8e280/design.md#exposed-type-surfaces
[blood]: https://github.com/anomalyco/blood/blob/a94cf6c6e59be143070ab16e879cdb098bc6f2b6/docs/features/ownership-spec.md#L6-L9
